//! FLAP: the outer framing of every OSCAR connection.
//!
//! ```text
//! +------+---------+----------+--------+-----------+
//! | 0x2A | channel | sequence | length | payload   |
//! | u8   | u8      | u16 BE   | u16 BE | length B  |
//! +------+---------+----------+--------+-----------+
//! ```

use bytes::{Buf, BufMut, Bytes, BytesMut};

use crate::buf::Writer;
use crate::error::{DecodeError, FrameTooLarge, Result};
use crate::tlv::TlvList;

/// Byte that starts every FLAP frame (`*`).
pub const START_MARKER: u8 = 0x2A;

/// Size of the FLAP header.
pub const HEADER_LEN: usize = 6;

/// Largest payload one frame can carry.
pub const MAX_PAYLOAD: usize = u16::MAX as usize;

/// FLAP channel: what kind of payload the frame carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Channel {
    /// Connection hello, sent by both sides first.
    Signon = 1,
    /// A SNAC: every regular message.
    Data = 2,
    /// Protocol error.
    Error = 3,
    /// Disconnect notice.
    Signoff = 4,
    /// Keep-alive with no payload.
    KeepAlive = 5,
}

impl TryFrom<u8> for Channel {
    type Error = DecodeError;

    fn try_from(v: u8) -> Result<Self> {
        Ok(match v {
            1 => Self::Signon,
            2 => Self::Data,
            3 => Self::Error,
            4 => Self::Signoff,
            5 => Self::KeepAlive,
            other => return Err(DecodeError::UnknownChannel(other)),
        })
    }
}

/// One decoded FLAP frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The channel.
    pub channel: Channel,
    /// The sender's sequence number.
    pub sequence: u16,
    /// The payload.
    pub payload: Bytes,
}

impl Frame {
    /// Takes one complete frame off the front of `buf`.
    ///
    /// Returns `Ok(None)` when `buf` does not hold a whole frame yet; nothing
    /// is consumed in that case, so the caller reads more and tries again.
    pub fn decode(buf: &mut BytesMut) -> Result<Option<Self>> {
        if buf.len() < HEADER_LEN {
            return Ok(None);
        }
        if buf[0] != START_MARKER {
            return Err(DecodeError::BadStartMarker(buf[0]));
        }
        let channel = Channel::try_from(buf[1])?;
        let sequence = u16::from_be_bytes([buf[2], buf[3]]);
        let len = usize::from(u16::from_be_bytes([buf[4], buf[5]]));
        if buf.len() < HEADER_LEN + len {
            buf.reserve(HEADER_LEN + len - buf.len());
            return Ok(None);
        }
        buf.advance(HEADER_LEN);
        let payload = buf.split_to(len).freeze();
        Ok(Some(Self {
            channel,
            sequence,
            payload,
        }))
    }

    /// Writes a frame into `dst`, or leaves `dst` untouched if `payload` is
    /// longer than [`MAX_PAYLOAD`].
    pub fn encode(
        channel: Channel,
        sequence: u16,
        payload: &[u8],
        dst: &mut BytesMut,
    ) -> Result<(), FrameTooLarge> {
        let len = u16::try_from(payload.len()).map_err(|_| FrameTooLarge {
            len: payload.len(),
            max: MAX_PAYLOAD,
        })?;
        dst.reserve(HEADER_LEN + payload.len());
        dst.put_u8(START_MARKER);
        dst.put_u8(channel as u8);
        dst.put_u16(sequence);
        dst.put_u16(len);
        dst.put_slice(payload);
        Ok(())
    }

    /// Recognises the short signoff that servers send to clients without
    /// multi-connection support: header without a length field, then the
    /// connection closes. Call it with what is left in the buffer at end of
    /// stream.
    pub fn decode_legacy_signoff(rest: &[u8]) -> Option<Self> {
        match *rest {
            [START_MARKER, 4, a, b] => Some(Self {
                channel: Channel::Signoff,
                sequence: u16::from_be_bytes([a, b]),
                payload: Bytes::new(),
            }),
            _ => None,
        }
    }
}

/// Payload of a signon (channel 1) frame: protocol version 1 and `tlvs`.
pub fn signon_payload(tlvs: &TlvList) -> Vec<u8> {
    let mut w = Writer::new();
    w.u32_be(1);
    tlvs.encode(&mut w);
    w.into_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_a_whole_frame() {
        let mut out = BytesMut::new();
        Frame::encode(Channel::Data, 7, b"abc", &mut out).unwrap();
        let mut partial = BytesMut::from(&out[..5]);
        assert_eq!(Frame::decode(&mut partial).unwrap(), None);
        assert_eq!(partial.len(), 5);

        let frame = Frame::decode(&mut out).unwrap().unwrap();
        assert_eq!(frame.channel, Channel::Data);
        assert_eq!(frame.sequence, 7);
        assert_eq!(&frame.payload[..], b"abc");
        assert!(out.is_empty());
    }

    #[test]
    fn refuses_oversized_payload() {
        let mut out = BytesMut::new();
        let big = vec![0; MAX_PAYLOAD + 1];
        assert_eq!(
            Frame::encode(Channel::Data, 0, &big, &mut out),
            Err(FrameTooLarge {
                len: MAX_PAYLOAD + 1,
                max: MAX_PAYLOAD
            })
        );
        assert!(out.is_empty());
        Frame::encode(Channel::Data, 0, &big[1..], &mut out).unwrap();
    }

    #[test]
    fn reads_legacy_signoff() {
        let frame = Frame::decode_legacy_signoff(&[0x2A, 4, 0, 9]).unwrap();
        assert_eq!(frame.channel, Channel::Signoff);
        assert_eq!(frame.sequence, 9);
        assert!(Frame::decode_legacy_signoff(&[0x2A, 2, 0, 9]).is_none());
    }

    #[test]
    fn rejects_bad_marker() {
        let mut buf = BytesMut::from(&[0u8, 2, 0, 0, 0, 0][..]);
        assert_eq!(Frame::decode(&mut buf), Err(DecodeError::BadStartMarker(0)));
    }
}
