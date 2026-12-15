//! LOCATE: own profile, capabilities and away message; other users' info.

use super::Outgoing;
use crate::buf::{Reader, Writer};
use crate::consts::{caps, family, locate};
use crate::error::Result;
use crate::messages::user_info::UserInfo;
use crate::tlv::{Tlv, TlvList};

/// `0x02/0x04`: advertises what the client supports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetCapabilities {
    /// Capability UUIDs.
    pub capabilities: Vec<[u8; 16]>,
}

impl Default for SetCapabilities {
    fn default() -> Self {
        Self {
            capabilities: vec![caps::UTF8_MESSAGES],
        }
    }
}

impl Outgoing for SetCapabilities {
    const FAMILY: u16 = family::LOCATE;
    const SUBTYPE: u16 = locate::SET_INFO;

    fn encode_body(&self, w: &mut Writer) {
        Tlv::new(locate::TLV_CAPABILITIES, self.capabilities.concat()).encode(w);
    }
}

/// `0x02/0x04`: sets the away message others can ask for; an empty text
/// clears it. The server marks the user unavailable while one is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAwayMessage {
    /// Text, UTF-8.
    pub text: String,
}

impl Outgoing for SetAwayMessage {
    const FAMILY: u16 = family::LOCATE;
    const SUBTYPE: u16 = locate::SET_INFO;

    fn encode_body(&self, w: &mut Writer) {
        Tlv::new(locate::TLV_AWAY_MIME, r#"text/plain; charset="utf-8""#).encode(w);
        Tlv::new(locate::TLV_AWAY_MESSAGE, self.text.as_bytes()).encode(w);
    }
}

/// `0x02/0x15`: asks for another user's away message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwayMessageQuery {
    /// UIN or screen name.
    pub screen_name: String,
}

impl Outgoing for AwayMessageQuery {
    const FAMILY: u16 = family::LOCATE;
    const SUBTYPE: u16 = locate::USER_INFO_QUERY2;

    fn encode_body(&self, w: &mut Writer) {
        w.u32_be(locate::QUERY_AWAY_MESSAGE)
            .u8_prefixed(self.screen_name.as_bytes());
    }
}

/// `0x02/0x06`: information about another user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInfoReply {
    /// Presence block.
    pub user: UserInfo,
    /// Away message bytes, if asked for and set.
    pub away_message: Option<Vec<u8>>,
}

impl UserInfoReply {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let user = UserInfo::decode(r)?;
        let tlvs = TlvList::decode_rest(r).unwrap_or_default();
        Ok(Self {
            user,
            away_message: tlvs.get(locate::TLV_AWAY_MESSAGE).map(<[u8]>::to_vec),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_user_info_reply() {
        let mut w = Writer::new();
        w.u8_prefixed(b"100002").u16_be(0).u16_be(0);
        Tlv::new(locate::TLV_AWAY_MIME, "text/plain").encode(&mut w);
        Tlv::new(locate::TLV_AWAY_MESSAGE, "ушёл").encode(&mut w);
        let reply = UserInfoReply::decode(&mut Reader::new(w.as_ref())).unwrap();
        assert_eq!(reply.user.screen_name, "100002");
        assert_eq!(reply.away_message.as_deref(), Some("ушёл".as_bytes()));
    }
}
