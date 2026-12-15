//! FEEDBAG: the server-stored contact list ("SSI").
//!
//! The list is a flat set of items. An item is identified by `(group_id,
//! item_id)` and has a class: buddy, group, visible/invisible/ignore entry,
//! privacy settings, icon, and so on. Groups list their children in the
//! `ORDER` attribute; the root group (`group_id = 0`) lists the groups.

use super::{Outgoing, empty_outgoing};
use crate::buf::{Reader, Writer};
use crate::charset::LegacyCharset;
use crate::consts::{family, feedbag as fb};
use crate::error::Result;
use crate::tlv::TlvList;

/// One contact list item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// UIN for buddies, title for groups, type number for icons.
    pub name: String,
    /// Group the item belongs to; 0 for groups themselves.
    pub group_id: u16,
    /// Id within the group; 0 for groups.
    pub item_id: u16,
    /// Class, see `feedbag::CLASS_*`.
    pub class: u16,
    /// Attributes, e.g. alias or order.
    pub attrs: TlvList,
}

impl Item {
    /// Decodes one item.
    ///
    /// The server stores names and aliases as the client sent them: UTF-8
    /// from modern clients, an 8-bit charset from old ones. Both are decoded
    /// with `legacy` as the fallback, and the alias is kept as UTF-8, so an
    /// item written back carries readable text instead of the bytes of
    /// replacement characters.
    pub fn decode(r: &mut Reader<'_>, legacy: LegacyCharset) -> Result<Self> {
        let name = legacy.decode(r.u16_be_prefixed()?);
        let group_id = r.u16_be()?;
        let item_id = r.u16_be()?;
        let class = r.u16_be()?;
        let mut attrs = TlvList::decode_len_prefixed(r)?;
        if let Some(alias) = attrs.get(fb::ATTR_ALIAS)
            && core::str::from_utf8(alias).is_err()
        {
            let alias = legacy.decode(alias);
            attrs.set(crate::tlv::Tlv::new(fb::ATTR_ALIAS, alias));
        }
        Ok(Self {
            name,
            group_id,
            item_id,
            class,
            attrs,
        })
    }

    /// Decodes items until the input ends.
    pub fn decode_all(r: &mut Reader<'_>, legacy: LegacyCharset) -> Result<Vec<Self>> {
        let mut items = Vec::new();
        while !r.is_empty() {
            items.push(Self::decode(r, legacy)?);
        }
        Ok(items)
    }

    /// Encodes the item.
    pub fn encode(&self, w: &mut Writer) {
        w.u16_be_prefixed(self.name.as_bytes())
            .u16_be(self.group_id)
            .u16_be(self.item_id)
            .u16_be(self.class);
        self.attrs.encode_len_prefixed(w);
    }

    /// The `ORDER` attribute as ids.
    pub fn order(&self) -> Vec<u16> {
        self.attrs
            .get(fb::ATTR_ORDER)
            .map(|b| {
                b.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&c| u16::from_be_bytes(c))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Replaces the `ORDER` attribute.
    pub fn set_order(&mut self, ids: &[u16]) {
        let bytes: Vec<u8> = ids.iter().flat_map(|id| id.to_be_bytes()).collect();
        self.attrs.set(crate::tlv::Tlv::new(fb::ATTR_ORDER, bytes));
    }

    /// The alias, if set.
    pub fn alias(&self) -> Option<String> {
        self.attrs
            .get_string(fb::ATTR_ALIAS)
            .filter(|a| !a.is_empty())
    }

    /// Whether the buddy has not authorized this user yet.
    pub fn is_pending(&self) -> bool {
        self.attrs.contains(fb::ATTR_PENDING)
    }
}

/// `0x13/0x05`: asks for the list only if it changed after `last_update`.
/// The answer is a [`FeedbagReply`] or "not modified" (`0x13/0x0F`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryIfModified {
    /// `last_update` of the copy the client has, Unix seconds.
    pub last_update: u32,
    /// Number of items in that copy.
    pub count: u8,
}

impl Outgoing for QueryIfModified {
    const FAMILY: u16 = family::FEEDBAG;
    const SUBTYPE: u16 = fb::QUERY_IF_MODIFIED;

    fn encode_body(&self, w: &mut Writer) {
        w.u32_be(self.last_update).u8(self.count);
    }
}

empty_outgoing!(
    /// `0x13/0x04`: asks for the whole list.
    Query,
    family::FEEDBAG,
    fb::QUERY
);

empty_outgoing!(
    /// `0x13/0x07`: activates the list; presence starts flowing.
    Use,
    family::FEEDBAG,
    fb::USE
);

empty_outgoing!(
    /// `0x13/0x11`: begins a batch of changes.
    StartCluster,
    family::FEEDBAG,
    fb::START_CLUSTER
);

empty_outgoing!(
    /// `0x13/0x12`: ends a batch of changes.
    EndCluster,
    family::FEEDBAG,
    fb::END_CLUSTER
);

/// `0x13/0x06`: the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbagReply {
    /// Format version.
    pub version: u8,
    /// Items.
    pub items: Vec<Item>,
    /// Last change, Unix seconds.
    pub last_update: u32,
}

impl FeedbagReply {
    pub(crate) fn decode(r: &mut Reader<'_>, legacy: LegacyCharset) -> Result<Self> {
        let version = r.u8()?;
        let count = r.u16_be()?;
        let items = (0..count)
            .map(|_| Item::decode(r, legacy))
            .collect::<Result<_>>()?;
        Ok(Self {
            version,
            items,
            last_update: r.u32_be().unwrap_or(0),
        })
    }
}

macro_rules! item_change {
    ($(#[$doc:meta])* $name:ident, $subtype:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub struct $name(pub Vec<Item>);

        impl Outgoing for $name {
            const FAMILY: u16 = family::FEEDBAG;
            const SUBTYPE: u16 = $subtype;

            fn encode_body(&self, w: &mut Writer) {
                for item in &self.0 {
                    item.encode(w);
                }
            }
        }
    };
}

item_change!(
    /// `0x13/0x08`: inserts items.
    Insert,
    fb::INSERT_ITEM
);
item_change!(
    /// `0x13/0x09`: updates items.
    Update,
    fb::UPDATE_ITEM
);
item_change!(
    /// `0x13/0x0A`: deletes items.
    Delete,
    fb::DELETE_ITEM
);

/// Decodes `0x13/0x0E`: one result code per changed item.
pub fn decode_status(r: &mut Reader<'_>) -> Result<Vec<u16>> {
    let mut codes = Vec::with_capacity(r.remaining() / 2);
    while !r.is_empty() {
        codes.push(r.u16_be()?);
    }
    Ok(codes)
}

/// `0x13/0x18`: asks `screen_name` to authorize this user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestAuthorization {
    /// The user to ask.
    pub screen_name: String,
    /// Message shown with the request.
    pub reason: String,
}

impl Outgoing for RequestAuthorization {
    const FAMILY: u16 = family::FEEDBAG;
    const SUBTYPE: u16 = fb::REQUEST_AUTHORIZE_TO_HOST;

    fn encode_body(&self, w: &mut Writer) {
        w.u8_prefixed(self.screen_name.as_bytes())
            .u16_be_prefixed(self.reason.as_bytes())
            .u16_be(0);
    }
}

/// `0x13/0x1A`: answers an authorization request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespondAuthorization {
    /// The user who asked.
    pub screen_name: String,
    /// Grant or deny.
    pub granted: bool,
    /// Message shown with the answer.
    pub reason: String,
}

impl Outgoing for RespondAuthorization {
    const FAMILY: u16 = family::FEEDBAG;
    const SUBTYPE: u16 = fb::RESPOND_AUTHORIZE_TO_HOST;

    fn encode_body(&self, w: &mut Writer) {
        w.u8_prefixed(self.screen_name.as_bytes())
            .u8(u8::from(self.granted))
            .u16_be_prefixed(self.reason.as_bytes());
    }
}

/// `0x13/0x14`: authorizes `screen_name` before they ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreAuthorize {
    /// The user to authorize.
    pub screen_name: String,
    /// Optional message.
    pub message: String,
}

impl Outgoing for PreAuthorize {
    const FAMILY: u16 = family::FEEDBAG;
    const SUBTYPE: u16 = fb::PRE_AUTHORIZE_BUDDY;

    fn encode_body(&self, w: &mut Writer) {
        w.u8_prefixed(self.screen_name.as_bytes())
            .u16_be_prefixed(self.message.as_bytes())
            .u16_be(0);
    }
}

/// `0x13/0x16`: removes this user from `screen_name`'s list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveMe {
    /// Whose list to leave.
    pub screen_name: String,
}

impl Outgoing for RemoveMe {
    const FAMILY: u16 = family::FEEDBAG;
    const SUBTYPE: u16 = fb::REMOVE_ME;

    fn encode_body(&self, w: &mut Writer) {
        w.u8_prefixed(self.screen_name.as_bytes());
    }
}

// `0x19`, `0x1B` and `0x1C` start with a length-prefixed TLV block flagged as
// SNAC extended info; `snac::decode` already strips it.

/// `0x13/0x19`: someone asks this user for authorization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthRequest {
    /// Who asks.
    pub screen_name: String,
    /// Their message.
    pub reason: String,
}

impl AuthRequest {
    pub(crate) fn decode(r: &mut Reader<'_>, legacy: LegacyCharset) -> Result<Self> {
        Ok(Self {
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
            reason: legacy.decode(r.u16_be_prefixed()?),
        })
    }
}

/// `0x13/0x1B`: the answer to this user's authorization request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthReply {
    /// Who answered.
    pub screen_name: String,
    /// Granted or denied.
    pub granted: bool,
    /// Their message.
    pub reason: String,
}

impl AuthReply {
    pub(crate) fn decode(r: &mut Reader<'_>, legacy: LegacyCharset) -> Result<Self> {
        Ok(Self {
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
            granted: r.u8()? != 0,
            reason: legacy.decode(r.u16_be_prefixed()?),
        })
    }
}

/// `0x13/0x1C`: someone added this user to their list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuddyAdded {
    /// Who added.
    pub screen_name: String,
}

impl BuddyAdded {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tlv::Tlv;

    #[test]
    fn item_round_trip() {
        let mut item = Item {
            name: "12345".into(),
            group_id: 3,
            item_id: 9,
            class: fb::CLASS_BUDDY,
            attrs: [Tlv::new(fb::ATTR_ALIAS, "Bob")].into_iter().collect(),
        };
        item.set_order(&[1, 2]);
        let mut w = Writer::new();
        item.encode(&mut w);
        let bytes = w.into_vec();
        let decoded = Item::decode(&mut Reader::new(&bytes), LegacyCharset::default()).unwrap();
        assert_eq!(decoded, item);
        assert_eq!(decoded.alias().as_deref(), Some("Bob"));
        assert_eq!(decoded.order(), [1, 2]);
    }

    #[test]
    fn decodes_legacy_names() {
        // "Друзья" and "Петя" in Windows-1251, as an old client stores them
        let group = b"\xC4\xF0\xF3\xE7\xFC\xFF";
        let alias = b"\xCF\xE5\xF2\xFF";
        let mut w = Writer::new();
        w.u16_be_prefixed(group)
            .u16_be(1)
            .u16_be(0)
            .u16_be(fb::CLASS_GROUP);
        [Tlv::new(fb::ATTR_ALIAS, alias.to_vec())]
            .into_iter()
            .collect::<TlvList>()
            .encode_len_prefixed(&mut w);
        let item = Item::decode(&mut Reader::new(w.as_ref()), LegacyCharset::Windows1251).unwrap();
        assert_eq!(item.name, "Друзья");
        assert_eq!(item.alias().as_deref(), Some("Петя"));
    }
}
