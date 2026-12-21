//! ICQ messages relayed through the server on channel 2, between clients:
//! status (away) message requests, Xtraz requests for the x-status title and
//! description, and text messages that want a delivery receipt.
//!
//! These messages are opaque to the server. Their layout follows ICQ 2001+
//! and is what Jimm, QIP, Miranda and &RQ send:
//!
//! ```text
//! rendezvous (TLV 0x05 of an ICBM): u16 type, u64 cookie, capability, TLVs
//!   TLV 0x2711, little-endian:
//!     u16 27, protocol version, 16 zero bytes, u16 0, u32 features, u8 0, u16 seq
//!     u16 14, u16 seq, 12 zero bytes
//!     u8 message type, u8 flags, u16 status, u16 priority, u16 len, text, 0
//!     [plugin data for type 0x1A]
//! ```
//!
//! The answer goes back as a client error SNAC (`0x04/0x0B`) with code 3,
//! carrying the same layout. jimmapp uses a shorter form for Xtraz: the
//! rendezvous names the Xtraz plugin and TLV 0x2711 holds only the XML; the
//! answer is a new message of the same form. Both are read and answered.

use super::Outgoing;
use crate::buf::{Reader, Writer};
use crate::charset::LegacyCharset;
use crate::consts::{family, icbm};
use crate::identity::{Capability, caps};
use crate::tlv::{Tlv, TlvList};

/// Message type: text.
pub const TYPE_PLAIN: u8 = 0x01;
/// Message type: plugin message (Xtraz).
pub const TYPE_PLUGIN: u8 = 0x1A;
/// Message type: request for the away message.
pub const TYPE_AWAY: u8 = 0xE8;
/// Message type: request for the "occupied" message.
pub const TYPE_OCCUPIED: u8 = 0xE9;
/// Message type: request for the "not available" message.
pub const TYPE_NOT_AVAILABLE: u8 = 0xEA;
/// Message type: request for the "do not disturb" message.
pub const TYPE_DND: u8 = 0xEB;
/// Message type: request for the "free for chat" message.
pub const TYPE_FREE_FOR_CHAT: u8 = 0xEC;
/// Message flag: an automatic message.
const FLAG_AUTO: u8 = 0x03;

/// Client error code of an answer (as opposed to a rejection).
pub const ACK_CODE: u16 = 0x0003;

/// The Xtraz script plugin, named in Xtraz requests.
pub const XTRAZ_PLUGIN: Capability = [
    0x3B, 0x60, 0xB3, 0xEF, 0xD8, 0x2A, 0x6C, 0x45, 0xA4, 0xE0, 0x9C, 0x5A, 0x5E, 0x67, 0xE8, 0x65,
];
const XTRAZ_FUNCTION: u16 = 0x0008;
const XTRAZ_NAME: &[u8] = b"Script Plug-in: Remote Notification Arrive";

const TLV_ACK_TYPE: u16 = 0x000A;
const TLV_UNKNOWN_F: u16 = 0x000F;
const TLV_EXTENDED: u16 = 0x2711;
const RDV_PROPOSE: u16 = 0x0000;
const PROTOCOL_VERSION: u16 = 8;
const FEATURES: u32 = 3;
const HEADER1_LEN: u16 = 27;
const HEADER2_LEN: u16 = 14;
/// The GUID that marks text as UTF-8, sent after a plain text message.
const UTF8_GUID: &[u8] = b"{0946134E-4C7F-11D1-8222-444553540000}";

/// What a relayed message holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// Text that wants a receipt.
    Text(String),
    /// A request for the status message; the type says which status
    /// (`TYPE_AWAY` .. `TYPE_FREE_FOR_CHAT`).
    AwayRequest(u8),
}

/// `0x04/0x06`: a relayed message to another client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Random id; the answer echoes it.
    pub cookie: u64,
    /// Recipient.
    pub to: String,
    /// Sequence number; the answer echoes it.
    pub seq: u16,
    /// Sender's status code (low 16 bits).
    pub status: u16,
    /// What to send.
    pub payload: Payload,
}

impl Outgoing for Request {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::CHANNEL_MSG_TO_HOST;

    fn encode_body(&self, w: &mut Writer) {
        let mut body = Writer::new();
        match &self.payload {
            Payload::Text(text) => {
                encode_headers(&mut body, self.seq);
                encode_message(&mut body, TYPE_PLAIN, 0, self.status, 1, text.as_bytes());
                body.u32_le(0x0000_0000) // foreground
                    .u32_le(0x00FF_FFFF) // background
                    .u32_le(u32::try_from(UTF8_GUID.len()).unwrap_or(0))
                    .bytes(UTF8_GUID);
            }
            Payload::AwayRequest(kind) => {
                encode_headers(&mut body, self.seq);
                encode_message(&mut body, *kind, FLAG_AUTO, self.status, 1, &[]);
            }
        }
        encode_rendezvous(
            w,
            self.cookie,
            &self.to,
            &caps::SERVER_RELAY,
            |tlvs| {
                tlvs.push(Tlv::u16(TLV_ACK_TYPE, 1))
                    .push(Tlv::flag(TLV_UNKNOWN_F));
            },
            body.into_vec(),
        );
    }
}

/// `0x04/0x06`: an Xtraz request with the sender's UIN, as ICQ clients send it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XtrazQuery {
    /// Random id; the answer echoes it.
    pub cookie: u64,
    /// Recipient.
    pub to: String,
    /// Own UIN, written into the request.
    pub from: String,
    /// Sequence number.
    pub seq: u16,
    /// Sender's status code.
    pub status: u16,
}

impl Outgoing for XtrazQuery {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::CHANNEL_MSG_TO_HOST;

    fn encode_body(&self, w: &mut Writer) {
        let mut body = Writer::new();
        encode_headers(&mut body, self.seq);
        encode_message(&mut body, TYPE_PLUGIN, 0, self.status, 1, &[]);
        encode_xtraz(&mut body, &xtraz_query_xml(&self.from));
        encode_rendezvous(
            w,
            self.cookie,
            &self.to,
            &caps::SERVER_RELAY,
            |tlvs| {
                tlvs.push(Tlv::u16(TLV_ACK_TYPE, 1))
                    .push(Tlv::flag(TLV_UNKNOWN_F));
            },
            body.into_vec(),
        );
    }
}

/// What an answer carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Receipt for a text message.
    Received,
    /// The status message, already encoded for the requester.
    AwayMessage(Vec<u8>),
    /// The x-status title and description.
    XStatus {
        /// Own UIN.
        uin: String,
        /// X-status number, written as the index.
        index: u8,
        /// Title.
        title: String,
        /// Description.
        description: String,
    },
}

/// `0x04/0x0B`: the answer to a relayed request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ack {
    /// Cookie of the request.
    pub cookie: u64,
    /// Who asked.
    pub to: String,
    /// Sequence number of the request.
    pub seq: u16,
    /// Message type of the request.
    pub kind: u8,
    /// Own status code.
    pub status: u16,
    /// What to answer.
    pub answer: Answer,
}

impl Outgoing for Ack {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::CLIENT_ERR;

    fn encode_body(&self, w: &mut Writer) {
        w.u64_be(self.cookie)
            .u16_be(icbm::CHANNEL_RENDEZVOUS)
            .u8_prefixed(self.to.as_bytes())
            .u16_be(ACK_CODE);
        encode_headers(w, self.seq);
        match &self.answer {
            Answer::Received => {
                encode_message(w, self.kind, 0, self.status, 0, &[]);
                w.u32_le(0).u32_le(0x00FF_FFFF);
            }
            Answer::AwayMessage(text) => {
                encode_message(w, self.kind, FLAG_AUTO, self.status, 0, text);
            }
            Answer::XStatus {
                uin,
                index,
                title,
                description,
            } => {
                encode_message(w, TYPE_PLUGIN, 0, self.status, 0, &[]);
                encode_xtraz(w, &xtraz_reply_xml(uin, *index, title, description));
            }
        }
    }
}

/// `0x04/0x06`: an Xtraz answer in jimmapp's short form, sent as a new
/// message to clients that asked in that form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortXtrazReply {
    /// Random id.
    pub cookie: u64,
    /// Who asked.
    pub to: String,
    /// Own UIN.
    pub uin: String,
    /// X-status number.
    pub index: u8,
    /// Title.
    pub title: String,
    /// Description.
    pub description: String,
}

impl Outgoing for ShortXtrazReply {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::CHANNEL_MSG_TO_HOST;

    fn encode_body(&self, w: &mut Writer) {
        let xml = short_reply_xml(&self.uin, self.index, &self.title, &self.description);
        encode_rendezvous(
            w,
            self.cookie,
            &self.to,
            &XTRAZ_PLUGIN,
            |_| {},
            mangle(&xml).into_bytes(),
        );
    }
}

/// `0x04/0x06`: an application's own data in a channel 2 message: a
/// rendezvous proposal with the application's capability and the data in TLV
/// `0x2711`, the form jimmapp uses for calls and read receipts. Asks the
/// server for a host ack, so the sender learns whether it was delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomRequest {
    /// Random id; the recipient sees it as the message cookie.
    pub cookie: u64,
    /// Recipient.
    pub to: String,
    /// The application's capability: tells its data apart from others'.
    pub capability: Capability,
    /// The data, carried as is.
    pub payload: Vec<u8>,
}

impl Outgoing for CustomRequest {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::CHANNEL_MSG_TO_HOST;

    fn encode_body(&self, w: &mut Writer) {
        encode_rendezvous(
            w,
            self.cookie,
            &self.to,
            &self.capability,
            |tlvs| {
                tlvs.push(Tlv::u16(TLV_ACK_TYPE, 1));
            },
            self.payload.clone(),
        );
        Tlv::flag(icbm::TLV_REQUEST_HOST_ACK).encode(w);
    }
}

/// Whether the SDK itself speaks `capability` over channel 2, so an
/// application may not send its own data under it.
pub fn is_reserved(capability: &Capability) -> bool {
    *capability == caps::SERVER_RELAY || *capability == XTRAZ_PLUGIN
}

/// Reads an application's own data from the rendezvous data (TLV 0x05) of a
/// channel 2 message: its capability and the content of TLV `0x2711`. `None`
/// for what the SDK handles itself (see [`decode_incoming`]), for answers and
/// cancels, and for proposals without TLV `0x2711`.
pub fn decode_custom(data: &[u8]) -> Option<(Capability, Vec<u8>)> {
    let mut r = Reader::new(data);
    if r.u16_be().ok()? != RDV_PROPOSE {
        return None;
    }
    let _cookie = r.u64_be().ok()?;
    let capability: Capability = r.array().ok()?;
    if is_reserved(&capability) {
        return None;
    }
    let tlvs = TlvList::decode_rest(&mut r).ok()?;
    Some((capability, tlvs.get(TLV_EXTENDED)?.to_vec()))
}

/// A relayed message from another client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// Text that wants a receipt.
    Text {
        /// Sequence number, for the receipt.
        seq: u16,
        /// Decoded text.
        text: String,
    },
    /// A request for the status message.
    AwayRequest {
        /// Sequence number, for the answer.
        seq: u16,
        /// Message type, for the answer.
        kind: u8,
    },
    /// An Xtraz request.
    XtrazQuery {
        /// Sequence number for an answer by client error; `None` when the
        /// request came in jimmapp's short form, answered by a new message.
        seq: Option<u16>,
    },
    /// An Xtraz answer in jimmapp's short form.
    XtrazReply(XStatusText),
}

/// The x-status title and description.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct XStatusText {
    /// Title.
    pub title: String,
    /// Description.
    pub description: String,
}

/// Reads the rendezvous data (TLV 0x05) of a channel 2 message. `None` for
/// anything else, such as file transfers.
pub fn decode_incoming(data: &[u8], legacy: LegacyCharset) -> Option<Incoming> {
    let mut r = Reader::new(data);
    if r.u16_be().ok()? != RDV_PROPOSE {
        return None;
    }
    let _cookie = r.u64_be().ok()?;
    let capability: Capability = r.array().ok()?;
    let tlvs = TlvList::decode_rest(&mut r).ok()?;
    let extended = tlvs.get(TLV_EXTENDED)?;

    if capability == XTRAZ_PLUGIN {
        // the short form escapes the whole XML once more
        let xml = find_xml(unmangle(&String::from_utf8_lossy(extended)).as_bytes())?;
        return match xml {
            Xml::Query => Some(Incoming::XtrazQuery { seq: None }),
            Xml::Reply(text) => Some(Incoming::XtrazReply(text)),
        };
    }
    if capability != caps::SERVER_RELAY {
        return None;
    }
    let body = Body::decode(extended)?;
    match body.kind {
        TYPE_PLAIN => Some(Incoming::Text {
            seq: body.seq,
            text: body.text(legacy),
        }),
        TYPE_AWAY..=TYPE_FREE_FOR_CHAT => Some(Incoming::AwayRequest {
            seq: body.seq,
            kind: body.kind,
        }),
        TYPE_PLUGIN => match find_xml(body.rest)? {
            Xml::Query => Some(Incoming::XtrazQuery {
                seq: Some(body.seq),
            }),
            Xml::Reply(text) => Some(Incoming::XtrazReply(text)),
        },
        _ => None,
    }
}

/// What an answer from another client says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// A status message (may be empty).
    AwayMessage(String),
    /// An x-status title and description.
    XStatus(XStatusText),
    /// Anything else, such as a receipt.
    Other,
}

/// Reads the data of a client error with code [`ACK_CODE`].
pub fn decode_reply(data: &[u8], legacy: LegacyCharset) -> Reply {
    let Some(body) = Body::decode(data) else {
        return Reply::Other;
    };
    match body.kind {
        TYPE_AWAY..=TYPE_FREE_FOR_CHAT => Reply::AwayMessage(body.text(legacy)),
        TYPE_PLUGIN => match find_xml(body.rest) {
            Some(Xml::Reply(text)) => Reply::XStatus(text),
            _ => Reply::Other,
        },
        _ => Reply::Other,
    }
}

/// The message type that asks for the status message of `status`.
pub const fn away_request_kind(status: crate::Status) -> Option<u8> {
    use crate::Status as S;
    match status {
        // lunch carries the away bit, so older clients ask for it as away
        S::Away | S::Lunch => Some(TYPE_AWAY),
        S::Occupied => Some(TYPE_OCCUPIED),
        S::NotAvailable => Some(TYPE_NOT_AVAILABLE),
        S::DoNotDisturb => Some(TYPE_DND),
        S::Online
        | S::FreeForChat
        | S::Invisible
        | S::Evil
        | S::Depression
        | S::AtHome
        | S::AtWork => None,
    }
}

struct Body<'a> {
    seq: u16,
    kind: u8,
    text: &'a [u8],
    rest: &'a [u8],
}

impl<'a> Body<'a> {
    fn decode(bytes: &'a [u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        let header1 = r.u16_le_prefixed().ok()?;
        let seq = header1
            .len()
            .checked_sub(2)
            .and_then(|at| header1.get(at..))
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let _header2 = r.u16_le_prefixed().ok()?;
        let kind = r.u8().ok()?;
        let _flags = r.u8().ok()?;
        let _status = r.u16_le().ok()?;
        let _priority = r.u16_le().ok()?;
        let text = r.u16_le_prefixed().ok()?;
        Some(Self {
            seq,
            kind,
            text,
            rest: r.rest(),
        })
    }

    fn text(&self, legacy: LegacyCharset) -> String {
        let text = legacy.decode(self.text);
        // ICQ separates lines with CR LF
        text.replace("\r\n", "\n")
    }
}

fn encode_headers(w: &mut Writer, seq: u16) {
    w.u16_le(HEADER1_LEN)
        .u16_le(PROTOCOL_VERSION)
        .bytes(&[0; 16])
        .u16_le(0)
        .u32_le(FEATURES)
        .u8(0)
        .u16_le(seq);
    w.u16_le(HEADER2_LEN).u16_le(seq).bytes(&[0; 12]);
}

fn encode_message(w: &mut Writer, kind: u8, flags: u8, status: u16, priority: u16, text: &[u8]) {
    let len = u16::try_from(text.len() + 1).unwrap_or(u16::MAX);
    let text = &text[..usize::from(len) - 1];
    w.u8(kind)
        .u8(flags)
        .u16_le(status)
        .u16_le(priority)
        .u16_le(len)
        .bytes(text)
        .u8(0);
}

fn encode_xtraz(w: &mut Writer, xml: &str) {
    let name_len = u32::try_from(XTRAZ_NAME.len()).unwrap_or(0);
    let header_len = u16::try_from(16 + 2 + 4 + XTRAZ_NAME.len() + 15).unwrap_or(0);
    let xml_len = u32::try_from(xml.len()).unwrap_or(u32::MAX);
    w.u16_le(header_len)
        .bytes(&XTRAZ_PLUGIN)
        .u16_le(XTRAZ_FUNCTION)
        .u32_le(name_len)
        .bytes(XTRAZ_NAME)
        .u32_be(0x0000_0100)
        .bytes(&[0; 11])
        .u32_le(xml_len.saturating_add(4))
        .u32_le(xml_len)
        .bytes(xml.as_bytes());
}

fn encode_rendezvous(
    w: &mut Writer,
    cookie: u64,
    to: &str,
    capability: &Capability,
    extra: impl FnOnce(&mut TlvList),
    extended: Vec<u8>,
) {
    let mut inner = TlvList::new();
    extra(&mut inner);
    inner.push(Tlv::new(TLV_EXTENDED, extended));
    let mut rdv = Writer::new();
    rdv.u16_be(RDV_PROPOSE).u64_be(cookie).bytes(capability);
    inner.encode(&mut rdv);

    w.u64_be(cookie)
        .u16_be(icbm::CHANNEL_RENDEZVOUS)
        .u8_prefixed(to.as_bytes());
    Tlv::new(icbm::TLV_DATA, rdv.into_vec()).encode(w);
}

fn xtraz_query_xml(uin: &str) -> String {
    let query = mangle("<Q><PluginID>srvMng</PluginID></Q>");
    let notify = mangle(&format!(
        "<srv><id>cAwaySrv</id><req><id>AwayStat</id><trans>1</trans>\
         <senderId>{uin}</senderId></req></srv>"
    ));
    format!("<N><QUERY>{query}</QUERY><NOTIFY>{notify}</NOTIFY></N>")
}

fn xtraz_reply_xml(uin: &str, index: u8, title: &str, description: &str) -> String {
    let inner = format!(
        "<ret event='OnRemoteNotification'><srv><id>cAwaySrv</id>\
         <val srv_id='cAwaySrv'><Root><CASXtraSetAwayMessage></CASXtraSetAwayMessage>\
         <uin>{uin}</uin><index>{index}</index><title>{}</title><desc>{}</desc></Root>\
         </val></srv></ret>",
        mangle(title),
        mangle(description)
    );
    format!("<NR><RES>{}</RES></NR>", mangle(&inner))
}

/// jimmapp's answer: the inner part is not escaped separately.
fn short_reply_xml(uin: &str, index: u8, title: &str, description: &str) -> String {
    format!(
        "<NR><RES><ret event=\"OnRemoteNotification\"><srv><id>cAwaySrv</id>\
         <val srv_id=\"cAwaySrv\"><Root><CASXtraSetAwayMessage></CASXtraSetAwayMessage>\
         <uin>{uin}</uin><index>{index}</index><title>{}</title><desc>{}</desc></Root>\
         </val></srv></ret></RES></NR>",
        mangle(title),
        mangle(description)
    )
}

enum Xml {
    Query,
    Reply(XStatusText),
}

/// Finds the Xtraz XML in plugin data. The XML sits after a binary header
/// whose layout differs between clients, so it is searched for.
fn find_xml(bytes: &[u8]) -> Option<Xml> {
    if let Some(start) = find(bytes, b"<NR>") {
        let text = String::from_utf8_lossy(&bytes[start..]);
        let text = unmangle(&text);
        let tag = |name: &str| {
            let open = format!("<{name}>");
            let close = format!("</{name}>");
            let from = text.find(&open)? + open.len();
            let to = from + text[from..].find(&close)?;
            Some(unmangle(text[from..to].trim()))
        };
        return Some(Xml::Reply(XStatusText {
            title: tag("title").unwrap_or_default(),
            description: tag("desc").unwrap_or_default(),
        }));
    }
    find(bytes, b"<N>").map(|_| Xml::Query)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Escapes XML special characters, as Xtraz does at every nesting level.
fn mangle(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn unmangle(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY: LegacyCharset = LegacyCharset::Windows1251;

    /// The rendezvous data of an encoded `0x04/0x06` body.
    fn rendezvous(body: &[u8]) -> Vec<u8> {
        let mut r = Reader::new(body);
        r.u64_be().unwrap();
        r.u16_be().unwrap();
        r.u8_prefixed().unwrap();
        TlvList::decode_rest(&mut r)
            .unwrap()
            .get(icbm::TLV_DATA)
            .unwrap()
            .to_vec()
    }

    /// The data after the code of an encoded `0x04/0x0B` body.
    fn ack_data(body: &[u8]) -> Vec<u8> {
        let mut r = Reader::new(body);
        r.u64_be().unwrap();
        r.u16_be().unwrap();
        r.u8_prefixed().unwrap();
        assert_eq!(r.u16_be().unwrap(), ACK_CODE);
        r.rest().to_vec()
    }

    /// What jimmapp's `buildReadReceipt` sends (`read_receipt_codec.dart`),
    /// written out by hand: the SDK must produce the same bytes so that both
    /// understand each other.
    fn jimmapp_read_receipt(cookie: u32, kind: u32, to: &str, payload: &[u8]) -> Vec<u8> {
        let mut rdv = Writer::new();
        rdv.u16_be(0)
            .u32_be(cookie)
            .u32_be(kind)
            .bytes(b"JimmReadReceipt1");
        Tlv::new(0x000A, vec![0, 1]).encode(&mut rdv);
        Tlv::new(0x2711, payload.to_vec()).encode(&mut rdv);
        let mut w = Writer::new();
        w.u32_be(cookie)
            .u32_be(kind)
            .u16_be(2)
            .u8_prefixed(to.as_bytes());
        Tlv::new(0x0005, rdv.into_vec()).encode(&mut w);
        w.into_vec()
    }

    #[test]
    fn custom_request_matches_jimmapp_byte_for_byte() {
        let payload = [0x52, 0xDE, 0xAD, 0xBE, 0xEF];
        let body = CustomRequest {
            cookie: (0x1234_5678 << 32) | 2,
            to: "100002".into(),
            capability: *b"JimmReadReceipt1",
            payload: payload.to_vec(),
        }
        .to_body();
        let jimmapp = jimmapp_read_receipt(0x1234_5678, 2, "100002", &payload);
        // the same, plus the host ack request jimmapp does not send
        let (same, host_ack) = body.split_at(jimmapp.len());
        assert_eq!(same, jimmapp.as_slice());
        assert_eq!(host_ack, [0x00, 0x03, 0x00, 0x00]);
    }

    #[test]
    fn custom_data_round_trip() {
        let body = CustomRequest {
            cookie: 9,
            to: "100002".into(),
            capability: *b"JimmVoiceCalls01",
            payload: b"{\"sdp\":1}".to_vec(),
        }
        .to_body();
        assert_eq!(
            decode_custom(&rendezvous(&body)),
            Some((*b"JimmVoiceCalls01", b"{\"sdp\":1}".to_vec()))
        );
        // jimmapp's own packets read the same way
        let jimmapp = jimmapp_read_receipt(1, 2, "100002", &[0x52, 0, 0, 0, 1]);
        assert_eq!(
            decode_custom(&rendezvous(&jimmapp)),
            Some((*b"JimmReadReceipt1", vec![0x52, 0, 0, 0, 1]))
        );
    }

    #[test]
    fn custom_data_leaves_the_sdks_own_capabilities_alone() {
        let relayed = rendezvous(&request(Payload::Text("hi".into())));
        assert_eq!(decode_custom(&relayed), None);
        assert!(is_reserved(&caps::SERVER_RELAY));
        assert!(is_reserved(&XTRAZ_PLUGIN));
        assert!(!is_reserved(b"JimmVoiceCalls01"));
    }

    fn request(payload: Payload) -> Vec<u8> {
        Request {
            cookie: 7,
            to: "100002".into(),
            seq: 0xFFF0,
            status: 1,
            payload,
        }
        .to_body()
    }

    #[test]
    fn away_request_round_trip() {
        let data = rendezvous(&request(Payload::AwayRequest(TYPE_NOT_AVAILABLE)));
        assert_eq!(
            decode_incoming(&data, LEGACY),
            Some(Incoming::AwayRequest {
                seq: 0xFFF0,
                kind: TYPE_NOT_AVAILABLE
            })
        );
        let ack = Ack {
            cookie: 7,
            to: "100001".into(),
            seq: 0xFFF0,
            kind: TYPE_NOT_AVAILABLE,
            status: 5,
            answer: Answer::AwayMessage("ушёл\r\nскоро".as_bytes().to_vec()),
        };
        assert_eq!(
            decode_reply(&ack_data(&ack.to_body()), LEGACY),
            Reply::AwayMessage("ушёл\nскоро".into())
        );
    }

    #[test]
    fn reads_away_message_in_legacy_charset() {
        let ack = Ack {
            cookie: 7,
            to: "1".into(),
            seq: 1,
            kind: TYPE_AWAY,
            status: 1,
            // "нет" in Windows-1251
            answer: Answer::AwayMessage(vec![0xED, 0xE5, 0xF2]),
        };
        assert_eq!(
            decode_reply(&ack_data(&ack.to_body()), LEGACY),
            Reply::AwayMessage("нет".into())
        );
    }

    #[test]
    fn text_round_trip() {
        let data = rendezvous(&request(Payload::Text("привет".into())));
        assert_eq!(
            decode_incoming(&data, LEGACY),
            Some(Incoming::Text {
                seq: 0xFFF0,
                text: "привет".into()
            })
        );
    }

    #[test]
    fn xtraz_round_trip() {
        let query = XtrazQuery {
            cookie: 9,
            to: "100002".into(),
            from: "100001".into(),
            seq: 3,
            status: 0,
        };
        let data = rendezvous(&query.to_body());
        assert_eq!(
            decode_incoming(&data, LEGACY),
            Some(Incoming::XtrazQuery { seq: Some(3) })
        );
        let ack = Ack {
            cookie: 9,
            to: "100001".into(),
            seq: 3,
            kind: TYPE_PLUGIN,
            status: 0,
            answer: Answer::XStatus {
                uin: "100002".into(),
                index: 11,
                title: "<музыка> & \"рок\"".into(),
                description: "слушаю 'Кино'".into(),
            },
        };
        assert_eq!(
            decode_reply(&ack_data(&ack.to_body()), LEGACY),
            Reply::XStatus(XStatusText {
                title: "<музыка> & \"рок\"".into(),
                description: "слушаю 'Кино'".into(),
            })
        );
    }

    #[test]
    fn short_xtraz_form() {
        // jimmapp's query: the plugin GUID as capability, mangled XML only
        let xml = mangle(&xtraz_query_xml("100001"));
        let mut rdv = Writer::new();
        rdv.u16_be(0).u64_be(1).bytes(&XTRAZ_PLUGIN);
        Tlv::new(TLV_EXTENDED, xml.into_bytes()).encode(&mut rdv);
        assert_eq!(
            decode_incoming(rdv.as_ref(), LEGACY),
            Some(Incoming::XtrazQuery { seq: None })
        );

        let reply = ShortXtrazReply {
            cookie: 2,
            to: "100001".into(),
            uin: "100002".into(),
            index: 1,
            title: "дома".into(),
            description: "a < b".into(),
        };
        assert_eq!(
            decode_incoming(&rendezvous(&reply.to_body()), LEGACY),
            Some(Incoming::XtrazReply(XStatusText {
                title: "дома".into(),
                description: "a < b".into(),
            }))
        );
    }

    #[test]
    fn reads_jimmapp_reply() {
        // what jimmapp's XtrazCodec.buildStatusReplyXml + mangleXml produce
        let inner = "<NR><RES><ret event=\"OnRemoteNotification\"><srv><id>cAwaySrv</id>\
            <val srv_id=\"cAwaySrv\"><Root><CASXtraSetAwayMessage></CASXtraSetAwayMessage>\
            <uin>1</uin><index>1</index><title>Tom &amp; Jerry</title><desc>x</desc></Root>\
            </val></srv></ret></RES></NR>";
        let mut rdv = Writer::new();
        rdv.u16_be(0).u64_be(1).bytes(&XTRAZ_PLUGIN);
        Tlv::new(TLV_EXTENDED, mangle(inner).into_bytes()).encode(&mut rdv);
        assert_eq!(
            decode_incoming(rdv.as_ref(), LEGACY),
            Some(Incoming::XtrazReply(XStatusText {
                title: "Tom & Jerry".into(),
                description: "x".into(),
            }))
        );
    }

    #[test]
    fn ignores_other_rendezvous() {
        let mut rdv = Writer::new();
        rdv.u16_be(0).u64_be(1).bytes(&caps::AIM_FILE);
        Tlv::new(TLV_EXTENDED, vec![1, 2, 3]).encode(&mut rdv);
        assert_eq!(decode_incoming(rdv.as_ref(), LEGACY), None);
        assert_eq!(decode_incoming(&[], LEGACY), None);
        assert_eq!(decode_reply(&[1, 2], LEGACY), Reply::Other);
    }
}
