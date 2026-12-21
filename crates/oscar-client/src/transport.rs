//! FLAP connections over TCP or TLS.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use oscar_proto::flap::{self, Channel, Frame};
use oscar_proto::messages::Outgoing;
use oscar_proto::snac::{self, Header};
use oscar_proto::tlv::TlvList;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf, ReadHalf, WriteHalf};
use tokio::net::TcpStream;

use crate::error::{Error, Result};

/// A byte stream: plain TCP or TLS.
pub(crate) trait Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> Stream for T {}

pub(crate) type BoxStream = Box<dyn Stream>;

/// Bytes a client sent and received over TCP, TLS included, on every
/// connection it opened.
#[derive(Debug, Default)]
pub(crate) struct Traffic {
    sent: AtomicU64,
    received: AtomicU64,
}

impl Traffic {
    /// Bytes sent and received so far.
    pub(crate) fn get(&self) -> (u64, u64) {
        (
            self.sent.load(Ordering::Relaxed),
            self.received.load(Ordering::Relaxed),
        )
    }
}

/// A TCP stream that adds what passes through it to [`Traffic`].
struct Counted {
    tcp: TcpStream,
    traffic: Arc<Traffic>,
}

impl AsyncRead for Counted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let poll = Pin::new(&mut self.tcp).poll_read(cx, buf);
        let read = buf.filled().len() - before;
        if read > 0 {
            self.traffic
                .received
                .fetch_add(read as u64, Ordering::Relaxed);
        }
        poll
    }
}

impl AsyncWrite for Counted {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let poll = Pin::new(&mut self.tcp).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = poll {
            self.traffic.sent.fetch_add(n as u64, Ordering::Relaxed);
        }
        poll
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_shutdown(cx)
    }
}

/// Opens a TCP (and, if asked, TLS) connection whose bytes count in
/// `traffic`.
pub(crate) async fn connect(
    host: &str,
    port: u16,
    tls: bool,
    timeout: Duration,
    traffic: &Arc<Traffic>,
) -> Result<BoxStream> {
    let tcp = tokio::time::timeout(timeout, TcpStream::connect((host, port)))
        .await
        .map_err(|_| Error::Timeout)??;
    tcp.set_nodelay(true)?;
    enable_keepalive(&tcp);
    let tcp = Counted {
        tcp,
        traffic: Arc::clone(traffic),
    };
    if tls {
        return wrap_tls(host, tcp).await;
    }
    Ok(Box::new(tcp))
}

/// Lets the kernel notice a dead peer. The server sends nothing on an idle
/// connection, so without this a link cut by NAT or a mobile network looks
/// alive until a write times out. Best effort: failure is only logged.
fn enable_keepalive(tcp: &TcpStream) {
    let keepalive = socket2::TcpKeepalive::new().with_time(Duration::from_secs(60));
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    let keepalive = keepalive
        .with_interval(Duration::from_secs(10))
        .with_retries(3);
    if let Err(e) = socket2::SockRef::from(tcp).set_tcp_keepalive(&keepalive) {
        tracing::debug!(error = %e, "TCP keepalive not available");
    }
}

#[cfg(feature = "tls")]
async fn wrap_tls(host: &str, tcp: Counted) -> Result<BoxStream> {
    use tokio_rustls::TlsConnector;
    use tokio_rustls::rustls::{ClientConfig, RootCertStore, pki_types::ServerName};

    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    // ring cross-compiles to Android and iOS without cmake; aws-lc-rs (the
    // post-quantum default rustls nudges towards) does not. OSCAR traffic
    // gains nothing from post-quantum key exchange yet.
    #[allow(deprecated)]
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::Tls(e.to_string()))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_owned()).map_err(|e| Error::Tls(e.to_string()))?;
    let stream = TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .map_err(|e| Error::Tls(e.to_string()))?;
    Ok(Box::new(stream))
}

#[cfg(not(feature = "tls"))]
#[allow(clippy::unused_async)]
async fn wrap_tls(_: &str, _: Counted) -> Result<BoxStream> {
    Err(Error::Tls("built without the `tls` feature".into()))
}

/// Reads FLAP frames. Cancel-safe: partial frames stay in the buffer.
pub(crate) struct FrameReader<R> {
    reader: R,
    buf: BytesMut,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    pub(crate) fn new(reader: R, buf: BytesMut) -> Self {
        Self { reader, buf }
    }

    /// Next frame, or `None` on a clean end of stream.
    pub(crate) async fn next(&mut self) -> Result<Option<Frame>> {
        loop {
            if let Some(frame) = Frame::decode(&mut self.buf)? {
                return Ok(Some(frame));
            }
            if self.reader.read_buf(&mut self.buf).await? == 0 {
                let legacy = Frame::decode_legacy_signoff(&self.buf);
                self.buf.clear();
                return Ok(legacy);
            }
        }
    }
}

/// Writes FLAP frames and numbers them.
pub(crate) struct FrameWriter<W> {
    writer: W,
    sequence: u16,
    out: BytesMut,
    write_timeout: Duration,
}

/// What [`FrameWriter`] returns for a message too large for one frame. The
/// session tells it apart from network errors: nothing was sent, so only
/// the one request fails.
pub(crate) const TOO_LARGE: &str = "message too large: over 65535 bytes on the wire";

impl<W: AsyncWrite + Unpin> FrameWriter<W> {
    pub(crate) fn new(writer: W, write_timeout: Duration) -> Self {
        Self {
            writer,
            sequence: rand::random::<u16>() & 0x7FFF,
            out: BytesMut::with_capacity(1024),
            write_timeout,
        }
    }

    /// Sends one frame. A peer that stops reading makes the write block; the
    /// timeout turns that into an error instead of a hung session.
    pub(crate) async fn send(&mut self, channel: Channel, payload: &[u8]) -> Result<()> {
        self.out.clear();
        Frame::encode(channel, self.sequence, payload, &mut self.out)
            .map_err(|_| Error::InvalidArgument(TOO_LARGE))?;
        self.sequence = self.sequence.wrapping_add(1);
        let write = async {
            self.writer.write_all(&self.out).await?;
            self.writer.flush().await
        };
        tokio::time::timeout(self.write_timeout, write)
            .await
            .map_err(|_| Error::Timeout)??;
        Ok(())
    }

    pub(crate) async fn send_signon(&mut self, tlvs: &TlvList) -> Result<()> {
        self.send(Channel::Signon, &flap::signon_payload(tlvs))
            .await
    }

    pub(crate) async fn send_snac<M: Outgoing>(
        &mut self,
        message: &M,
        request_id: u32,
    ) -> Result<()> {
        self.send_raw_snac(M::FAMILY, M::SUBTYPE, &message.to_body(), request_id)
            .await
    }

    pub(crate) async fn send_raw_snac(
        &mut self,
        family: u16,
        subtype: u16,
        body: &[u8],
        request_id: u32,
    ) -> Result<()> {
        let payload = snac::encode(Header::new(family, subtype, request_id), body);
        self.send(Channel::Data, &payload).await
    }

    pub(crate) async fn send_keepalive(&mut self) -> Result<()> {
        self.send(Channel::KeepAlive, &[]).await
    }

    pub(crate) async fn send_signoff(&mut self) -> Result<()> {
        self.send(Channel::Signoff, &[]).await?;
        self.writer.shutdown().await?;
        Ok(())
    }
}

/// A SNAC taken off a data frame.
#[derive(Debug, Clone)]
pub(crate) struct RawSnac {
    pub(crate) header: Header,
    pub(crate) body: Bytes,
}

impl RawSnac {
    pub(crate) fn from_frame(frame: &Frame) -> Result<Self> {
        let (header, body) = snac::decode(&frame.payload)?;
        let offset = frame.payload.len() - body.len();
        Ok(Self {
            header,
            body: frame.payload.slice(offset..),
        })
    }
}

/// A connection used step by step during login, before it is split for the
/// session actor.
pub(crate) struct Connection {
    pub(crate) reader: FrameReader<ReadHalf<BoxStream>>,
    pub(crate) writer: FrameWriter<WriteHalf<BoxStream>>,
    next_request_id: u32,
}

impl Connection {
    pub(crate) fn new(stream: BoxStream, write_timeout: Duration) -> Self {
        let (r, w) = tokio::io::split(stream);
        Self {
            reader: FrameReader::new(r, BytesMut::with_capacity(4096)),
            writer: FrameWriter::new(w, write_timeout),
            next_request_id: 1,
        }
    }

    pub(crate) fn next_request_id(&mut self) -> u32 {
        let id = self.next_request_id;
        self.next_request_id = (id % 0x7FFF_FFFF) + 1;
        id
    }

    /// Reads the server hello (a signon frame).
    pub(crate) async fn expect_hello(&mut self) -> Result<()> {
        loop {
            let frame = self.reader.next().await?.ok_or(Error::NotConnected)?;
            match frame.channel {
                Channel::Signon => return Ok(()),
                Channel::KeepAlive => {}
                Channel::Signoff => return Err(signoff_error(&frame.payload)),
                _ => {
                    return Err(Error::Protocol(oscar_proto::DecodeError::Malformed(
                        "expected hello",
                    )));
                }
            }
        }
    }

    /// Sends `message` and waits for the SNAC that answers it. SNACs that
    /// arrive meanwhile are pushed to `stash`.
    pub(crate) async fn request<M: Outgoing>(
        &mut self,
        message: &M,
        stash: &mut Vec<RawSnac>,
    ) -> Result<RawSnac> {
        let id = self.next_request_id();
        self.writer.send_snac(message, id).await?;
        self.wait_for(|h| h.request_id == id, stash).await
    }

    /// Waits for the first SNAC that matches `pred`.
    pub(crate) async fn wait_for(
        &mut self,
        pred: impl Fn(&Header) -> bool,
        stash: &mut Vec<RawSnac>,
    ) -> Result<RawSnac> {
        loop {
            let frame = self.reader.next().await?.ok_or(Error::NotConnected)?;
            match frame.channel {
                Channel::Data => {
                    let snac = RawSnac::from_frame(&frame)?;
                    if pred(&snac.header) {
                        return Ok(snac);
                    }
                    stash.push(snac);
                }
                Channel::Signoff => return Err(signoff_error(&frame.payload)),
                _ => {}
            }
        }
    }
}

/// The error a signoff frame stands for during login. The server refuses a
/// login this way, with the code in TLV 8, when the client did not use BUCP
/// or when it rate-limits the address.
fn signoff_error(payload: &[u8]) -> Error {
    let code = TlvList::decode_rest(&mut oscar_proto::buf::Reader::new(payload))
        .ok()
        .and_then(|t| t.get_uint(oscar_proto::consts::bucp::TLV_ERROR_SUBCODE));
    match code {
        Some(code) => Error::LoginRefused(u16::try_from(code).unwrap_or(u16::MAX).into()),
        None => Error::NotConnected,
    }
}
