//! ICBM: instant messages and typing notifications.

use super::Outgoing;
use crate::buf::{Reader, Writer};
use crate::charset::{self, LegacyCharset};
use crate::consts::{family, icbm};
use crate::error::Result;
use crate::messages::user_info::UserInfo;
use crate::tlv::{Tlv, TlvList};

/// `0x04/0x02`: message parameters; enables typing notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddParameters {
    /// Feature flags.
    pub flags: u32,
    /// Largest message accepted, in bytes.
    pub max_message_len: u16,
}

impl Default for AddParameters {
    fn default() -> Self {
        // 0x01 channel messages, 0x02 missed calls, 0x08 typing events
        Self {
            flags: 0x0000_000B,
            max_message_len: 8000,
        }
    }
}

impl Outgoing for AddParameters {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::ADD_PARAMETERS;

    fn encode_body(&self, w: &mut Writer) {
        const ALL_CHANNELS: u16 = 0;
        const MAX_EVIL: u16 = 999;
        w.u16_be(ALL_CHANNELS)
            .u32_be(self.flags)
            .u16_be(self.max_message_len)
            .u16_be(MAX_EVIL)
            .u16_be(MAX_EVIL)
            .u32_be(0);
    }
}

/// `0x04/0x06`: sends a text message on channel 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendMessage {
    /// Random id; acks and errors echo it.
    pub cookie: u64,
    /// Recipient UIN or screen name.
    pub to: String,
    /// Text.
    pub text: String,
    /// Ask the server to store it if the recipient is offline.
    pub store_offline: bool,
}

impl Outgoing for SendMessage {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::CHANNEL_MSG_TO_HOST;

    fn encode_body(&self, w: &mut Writer) {
        w.u64_be(self.cookie)
            .u16_be(icbm::CHANNEL_IM)
            .u8_prefixed(self.to.as_bytes());

        let (charset, text) = charset::encode_message(&self.text);
        let mut tlvs = TlvList::new();
        tlvs.push(Tlv::new(
            icbm::TLV_AOL_IM_DATA,
            encode_fragments(charset, &text),
        ))
        .push(Tlv::flag(icbm::TLV_REQUEST_HOST_ACK));
        if self.store_offline {
            tlvs.push(Tlv::flag(icbm::TLV_STORE));
        }
        tlvs.encode(w);
    }
}

const FRAGMENT_CAPS: u8 = 0x05;
const FRAGMENT_TEXT: u8 = 0x01;

/// Builds the fragment list of a channel 1 message, the same way the server
/// does for its own messages.
fn encode_fragments(charset: u16, text: &[u8]) -> Vec<u8> {
    let caps: &[u8] = if charset == icbm::ENCODING_UNICODE {
        &[0x01, 0x06]
    } else {
        &[0x01, 0x01, 0x02]
    };
    let mut w = Writer::with_capacity(text.len() + 16);
    w.u8(FRAGMENT_CAPS).u8(1).u16_be_prefixed(caps);
    w.u8(FRAGMENT_TEXT).u8(1).with_u16_be_len(|w| {
        w.u16_be(charset).u16_be(0).bytes(text);
    });
    w.into_vec()
}

/// Extracts and decodes the text fragment of a channel 1 message.
fn decode_fragments(bytes: &[u8], legacy: LegacyCharset) -> Result<String> {
    let mut r = Reader::new(bytes);
    let mut text = String::new();
    while !r.is_empty() {
        let id = r.u8()?;
        let _version = r.u8()?;
        let payload = r.u16_be_prefixed()?;
        if id == FRAGMENT_TEXT {
            let mut p = Reader::new(payload);
            let charset = p.u16_be()?;
            let _language = p.u16_be()?;
            text.push_str(&charset::decode_message(charset, p.rest(), legacy));
        }
    }
    Ok(text)
}

/// What an incoming message carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Channel 1 text.
    Text {
        /// Decoded text.
        text: String,
        /// The sender's client answered automatically (away message).
        auto_response: bool,
    },
    /// Channel 4 ICQ message: plain text, URL, or an authorization notice.
    Icq {
        /// Message type, see `icbm::MSG_TYPE_*`.
        kind: u8,
        /// Decoded text. URL and authorization messages keep their fields
        /// separated by [`charset::FIELD_SEPARATOR`] (`U+00FE`).
        text: String,
    },
    /// Channel 2 rendezvous (file transfer, x-status request, ...).
    Rendezvous {
        /// Raw rendezvous data.
        data: Vec<u8>,
    },
    /// A channel the SDK does not interpret.
    Other {
        /// Channel number.
        channel: u16,
    },
}

/// `0x04/0x07`: an incoming message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingMessage {
    /// Sender-chosen id.
    pub cookie: u64,
    /// Sender.
    pub sender: UserInfo,
    /// When the message was originally sent, for messages delivered late.
    pub sent_at: Option<u32>,
    /// Content.
    pub content: Content,
}

impl IncomingMessage {
    pub(crate) fn decode(r: &mut Reader<'_>, legacy: LegacyCharset) -> Result<Self> {
        let cookie = r.u64_be()?;
        let channel = r.u16_be()?;
        let sender = UserInfo::decode(r)?;
        let tlvs = TlvList::decode_rest(r)?;

        let content = match channel {
            icbm::CHANNEL_IM => Content::Text {
                text: decode_fragments(tlvs.require(icbm::TLV_AOL_IM_DATA)?, legacy)?,
                auto_response: tlvs.contains(icbm::TLV_AUTO_RESPONSE),
            },
            icbm::CHANNEL_ICQ => {
                let mut p = Reader::new(tlvs.require(icbm::TLV_DATA)?);
                let _uin = p.u32_le()?;
                let kind = p.u8()?;
                let _flags = p.u8()?;
                let text = charset::decode_icq_text(kind, p.icq_string()?, legacy);
                Content::Icq { kind, text }
            }
            icbm::CHANNEL_RENDEZVOUS => Content::Rendezvous {
                data: tlvs.get(icbm::TLV_DATA).unwrap_or_default().to_vec(),
            },
            channel => Content::Other { channel },
        };

        Ok(Self {
            cookie,
            sender,
            sent_at: tlvs.get_u32(icbm::TLV_SEND_TIME),
            content,
        })
    }
}

/// `0x04/0x0C`: the server accepted a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAck {
    /// Cookie of the accepted message.
    pub cookie: u64,
    /// Recipient.
    pub screen_name: String,
}

impl HostAck {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let cookie = r.u64_be()?;
        let _channel = r.u16_be()?;
        Ok(Self {
            cookie,
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
        })
    }
}

/// `0x04/0x0B`: the recipient's client rejected a message, or, with code
/// [`crate::messages::relay::ACK_CODE`], answered a relayed request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientError {
    /// Cookie of the message.
    pub cookie: u64,
    /// Channel of the message.
    pub channel: u16,
    /// The other client.
    pub screen_name: String,
    /// Reason code.
    pub code: u16,
    /// Channel-specific data, such as the answer.
    pub data: Vec<u8>,
}

impl ClientError {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let cookie = r.u64_be()?;
        let channel = r.u16_be()?;
        Ok(Self {
            cookie,
            channel,
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
            code: r.u16_be()?,
            data: r.rest().to_vec(),
        })
    }
}

/// Typing state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypingState {
    /// Stopped typing and cleared the input.
    Stopped,
    /// Typed something, then paused.
    Paused,
    /// Typing.
    Typing,
}

impl TypingState {
    const fn code(self) -> u16 {
        match self {
            Self::Stopped => 0,
            Self::Paused => 1,
            Self::Typing => 2,
        }
    }

    const fn from_code(code: u16) -> Self {
        match code {
            2 => Self::Typing,
            1 => Self::Paused,
            _ => Self::Stopped,
        }
    }
}

/// `0x04/0x14`: typing notification, both directions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typing {
    /// The other side.
    pub screen_name: String,
    /// State.
    pub state: TypingState,
}

impl Typing {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let _cookie = r.u64_be()?;
        let _channel = r.u16_be()?;
        Ok(Self {
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
            state: TypingState::from_code(r.u16_be()?),
        })
    }
}

impl Outgoing for Typing {
    const FAMILY: u16 = family::ICBM;
    const SUBTYPE: u16 = icbm::CLIENT_EVENT;

    fn encode_body(&self, w: &mut Writer) {
        w.u64_be(0)
            .u16_be(icbm::CHANNEL_IM)
            .u8_prefixed(self.screen_name.as_bytes())
            .u16_be(self.state.code());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snac::Header;

    #[test]
    fn sent_text_decodes_back() {
        let out = SendMessage {
            cookie: 1,
            to: "100".into(),
            text: "Привет".into(),
            store_offline: true,
        };
        let body = out.to_body();

        // Re-shape the outgoing body into the incoming layout: replace the
        // recipient with a user info block.
        let mut r = Reader::new(&body);
        let cookie = r.u64_be().unwrap();
        r.u16_be().unwrap();
        r.u8_prefixed().unwrap();
        let mut w = Writer::new();
        w.u64_be(cookie)
            .u16_be(1)
            .u8_prefixed(b"200")
            .u16_be(0)
            .u16_be(0)
            .bytes(r.rest());
        let incoming = w.into_vec();

        let header = Header::new(family::ICBM, icbm::CHANNEL_MSG_TO_CLIENT, 0);
        let msg =
            match crate::messages::decode(&header, &incoming, LegacyCharset::default()).unwrap() {
                crate::messages::Incoming::Message(m) => m,
                other => panic!("unexpected {other:?}"),
            };
        assert_eq!(msg.sender.screen_name, "200");
        assert_eq!(
            msg.content,
            Content::Text {
                text: "Привет".into(),
                auto_response: false
            }
        );
    }
}
