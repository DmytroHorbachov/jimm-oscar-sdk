//! The contact list aggregate.
//!
//! The server stores the list as a flat set of feedbag items. [`Roster`] keeps
//! those items as the single source of truth and derives groups, contacts and
//! privacy lists from them. Every change goes through a [`FeedbagChange`]
//! plan: the roster computes which items to delete, insert and update, the
//! session sends them, and only after the server confirms does the roster
//! apply the plan. The local copy therefore never diverges from the server.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use oscar_proto::LegacyCharset;
use oscar_proto::buf::{Reader, Writer};
use oscar_proto::consts::feedbag as fb;
use oscar_proto::messages::bart::BartId;
use oscar_proto::messages::feedbag::Item;
use oscar_proto::tlv::Tlv;

use super::{Presence, Uin};
use crate::error::{Error, Result};

const ROOT: (u16, u16) = (0, 0);
const ICON_ITEM_NAME: &str = "1";

/// A contact group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Group id.
    pub id: u16,
    /// Title.
    pub name: String,
    /// Members in display order.
    pub contacts: Vec<Uin>,
}

/// A contact in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    /// UIN.
    pub uin: Uin,
    /// Name chosen by this user, if any.
    pub alias: Option<String>,
    /// Group the contact is in.
    pub group_id: u16,
    /// The contact has not authorized this user yet; their presence is
    /// hidden until they do.
    pub awaiting_authorization: bool,
    /// Online state.
    pub presence: Presence,
}

impl Contact {
    /// Alias if set, otherwise the UIN.
    pub fn display_name(&self) -> String {
        self.alias.clone().unwrap_or_else(|| self.uin.to_string())
    }
}

/// Who may see this user and send messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PrivacyMode {
    /// Everyone.
    #[default]
    AllowAll,
    /// No one.
    BlockAll,
    /// Only users on the visible list.
    AllowVisibleList,
    /// Everyone except users on the invisible list.
    BlockInvisibleList,
    /// Only users in the contact list.
    AllowContactList,
}

impl PrivacyMode {
    const fn code(self) -> u8 {
        match self {
            Self::AllowAll => 1,
            Self::BlockAll => 2,
            Self::AllowVisibleList => 3,
            Self::BlockInvisibleList => 4,
            Self::AllowContactList => 5,
        }
    }

    const fn from_code(code: u8) -> Self {
        match code {
            2 => Self::BlockAll,
            3 => Self::AllowVisibleList,
            4 => Self::BlockInvisibleList,
            5 => Self::AllowContactList,
            _ => Self::AllowAll,
        }
    }
}

/// A server-side list of users.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListKind {
    /// Users who always see this user, even when invisible.
    Visible,
    /// Users who never see this user.
    Invisible,
    /// Users whose messages are dropped.
    Ignore,
}

impl ListKind {
    const fn class(self) -> u16 {
        match self {
            Self::Visible => fb::CLASS_PERMIT,
            Self::Invisible => fb::CLASS_DENY,
            Self::Ignore => fb::CLASS_IGNORE_LIST,
        }
    }
}

/// Items to delete, insert and update, in that order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedbagChange {
    /// Items to delete.
    pub deletes: Vec<Item>,
    /// Items to insert.
    pub inserts: Vec<Item>,
    /// Items to update.
    pub updates: Vec<Item>,
}

impl FeedbagChange {
    /// Number of SNACs the change needs, hence of status replies to expect.
    pub fn operation_count(&self) -> usize {
        [&self.deletes, &self.inserts, &self.updates]
            .iter()
            .filter(|v| !v.is_empty())
            .count()
    }
}

/// The contact list.
#[derive(Debug, Clone, Default)]
pub struct Roster {
    items: BTreeMap<(u16, u16), Item>,
    presence: HashMap<Uin, Presence>,
    next_id: u16,
    last_update: u32,
}

/// Start of a roster cache, see [`Roster::to_cache`].
const CACHE_MAGIC: &[u8; 4] = b"JRC1";

impl Roster {
    /// Builds the roster from the server's items.
    pub fn from_items(items: impl IntoIterator<Item = Item>) -> Self {
        let mut roster = Self::default();
        roster.replace_items(items);
        roster
    }

    /// When the server last changed the list, Unix seconds, as of the
    /// last full download; 0 if unknown.
    pub const fn last_update(&self) -> u32 {
        self.last_update
    }

    pub(crate) const fn set_last_update(&mut self, last_update: u32) {
        self.last_update = last_update;
    }

    /// Number of items, as the server counts them.
    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// The list as bytes to keep between runs. Pass them to
    /// [`crate::Config::with_roster_cache`] next time: if the list has not
    /// changed, sign-on skips downloading it. Keep one cache per account.
    pub fn to_cache(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.bytes(CACHE_MAGIC).u32_be(self.last_update);
        w.u32_be(u32::try_from(self.items.len()).unwrap_or(u32::MAX));
        for item in self.items.values() {
            item.encode(&mut w);
        }
        w.into_vec()
    }

    /// Reads a cache written by [`Self::to_cache`]; `None` if it is damaged
    /// or from another version.
    pub fn from_cache(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        if r.bytes(CACHE_MAGIC.len()).ok()? != CACHE_MAGIC {
            return None;
        }
        let last_update = r.u32_be().ok()?;
        let count = r.u32_be().ok()?;
        let items = (0..count)
            .map(|_| Item::decode(&mut r, LegacyCharset::default()).ok())
            .collect::<Option<Vec<_>>>()?;
        if !r.is_empty() {
            return None;
        }
        let mut roster = Self::from_items(items);
        roster.last_update = last_update;
        Some(roster)
    }

    pub(crate) fn replace_items(&mut self, items: impl IntoIterator<Item = Item>) {
        self.items = items
            .into_iter()
            .map(|i| ((i.group_id, i.item_id), i))
            .collect();
        let max_id = self
            .items
            .keys()
            .flat_map(|&(g, i)| [g, i])
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(max_id.saturating_add(1)).max(1);
    }

    /// Groups in display order.
    pub fn groups(&self) -> Vec<Group> {
        let mut seen = BTreeSet::new();
        let ordered = self
            .order_of(ROOT)
            .into_iter()
            .filter_map(|id| self.group_item(id));
        let rest = self.group_items();
        ordered
            .chain(rest)
            .filter(|item| seen.insert(item.group_id))
            .map(|item| Group {
                id: item.group_id,
                name: item.name.clone(),
                contacts: self.contacts_in(item.group_id),
            })
            .collect()
    }

    /// One group by id.
    pub fn group(&self, id: u16) -> Option<Group> {
        self.groups().into_iter().find(|g| g.id == id)
    }

    /// Every contact.
    pub fn contacts(&self) -> Vec<Contact> {
        self.buddy_items()
            .filter_map(|item| self.to_contact(item))
            .collect()
    }

    /// One contact.
    pub fn contact(&self, uin: Uin) -> Option<Contact> {
        self.buddy_item(uin).and_then(|item| self.to_contact(item))
    }

    /// Members of a privacy list.
    pub fn list(&self, kind: ListKind) -> Vec<Uin> {
        self.items
            .values()
            .filter(|i| i.class == kind.class())
            .filter_map(|i| i.name.parse().ok())
            .collect()
    }

    /// Current privacy mode.
    pub fn privacy_mode(&self) -> PrivacyMode {
        self.pdinfo_item()
            .and_then(|i| i.attrs.get_u8(fb::ATTR_PD_MODE))
            .map_or(PrivacyMode::AllowAll, PrivacyMode::from_code)
    }

    /// Own avatar as stored in the list.
    pub fn own_avatar(&self) -> Option<BartId> {
        let item = self.icon_item()?;
        let info = item.attrs.get(fb::ATTR_BART_INFO)?;
        let (&flags, rest) = info.split_first()?;
        let (&len, hash) = rest.split_first()?;
        let hash = hash.get(..usize::from(len))?.to_vec();
        Some(BartId {
            kind: item
                .name
                .parse()
                .unwrap_or(oscar_proto::consts::bart::TYPE_BUDDY_ICON),
            flags,
            hash,
        })
    }

    /// Presence of `uin`, whether or not they are in the list.
    pub fn presence(&self, uin: Uin) -> Presence {
        self.presence.get(&uin).cloned().unwrap_or_default()
    }

    pub(crate) fn set_presence(&mut self, uin: Uin, presence: Presence) {
        match presence {
            Presence::Offline => self.presence.remove(&uin),
            online @ Presence::Online(_) => self.presence.insert(uin, online),
        };
    }

    pub(crate) fn clear_presence(&mut self) {
        self.presence.clear();
    }

    /// Raw items, for debugging and advanced use.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    // ---- change planning -------------------------------------------------

    pub(crate) fn plan_add_contact(
        &mut self,
        uin: Uin,
        group_id: u16,
        alias: Option<&str>,
        pending: bool,
    ) -> Result<FeedbagChange> {
        if self.buddy_item(uin).is_some() {
            return Err(Error::AlreadyExists("contact"));
        }
        let group = self
            .group_item(group_id)
            .ok_or(Error::NotFound("group"))?
            .clone();
        let mut buddy = Item {
            name: uin.to_string(),
            group_id,
            item_id: self.alloc_id(),
            class: fb::CLASS_BUDDY,
            attrs: oscar_proto::tlv::TlvList::new(),
        };
        if let Some(alias) = alias.map(str::trim).filter(|a| !a.is_empty()) {
            buddy.attrs.push(Tlv::new(fb::ATTR_ALIAS, alias));
        }
        if pending {
            buddy.attrs.push(Tlv::flag(fb::ATTR_PENDING));
        }
        let group = with_order(group, |ids| ids.push(buddy.item_id));
        Ok(FeedbagChange {
            inserts: vec![buddy],
            updates: vec![group],
            ..FeedbagChange::default()
        })
    }

    pub(crate) fn plan_remove_contact(&self, uin: Uin) -> Result<FeedbagChange> {
        let buddy = self
            .buddy_item(uin)
            .ok_or(Error::NotFound("contact"))?
            .clone();
        let updates = self
            .group_item(buddy.group_id)
            .cloned()
            .map(|g| with_order(g, |ids| ids.retain(|&id| id != buddy.item_id)))
            .into_iter()
            .collect();
        Ok(FeedbagChange {
            deletes: vec![buddy],
            updates,
            ..FeedbagChange::default()
        })
    }

    pub(crate) fn plan_rename_contact(
        &self,
        uin: Uin,
        alias: Option<&str>,
    ) -> Result<FeedbagChange> {
        let mut buddy = self
            .buddy_item(uin)
            .ok_or(Error::NotFound("contact"))?
            .clone();
        match alias.map(str::trim).filter(|a| !a.is_empty()) {
            Some(alias) => buddy.attrs.set(Tlv::new(fb::ATTR_ALIAS, alias)),
            None => buddy.attrs.remove(fb::ATTR_ALIAS),
        };
        Ok(FeedbagChange {
            updates: vec![buddy],
            ..FeedbagChange::default()
        })
    }

    pub(crate) fn plan_move_contact(&mut self, uin: Uin, group_id: u16) -> Result<FeedbagChange> {
        let old = self
            .buddy_item(uin)
            .ok_or(Error::NotFound("contact"))?
            .clone();
        if old.group_id == group_id {
            return Ok(FeedbagChange::default());
        }
        let target = self
            .group_item(group_id)
            .ok_or(Error::NotFound("group"))?
            .clone();
        // An item cannot change groups: delete it and insert a copy.
        let moved = Item {
            group_id,
            item_id: self.alloc_id(),
            ..old.clone()
        };
        let mut updates = vec![with_order(target, |ids| ids.push(moved.item_id))];
        if let Some(source) = self.group_item(old.group_id).cloned() {
            updates.push(with_order(source, |ids| {
                ids.retain(|&id| id != old.item_id);
            }));
        }
        Ok(FeedbagChange {
            deletes: vec![old],
            inserts: vec![moved],
            updates,
        })
    }

    pub(crate) fn plan_add_group(&mut self, name: &str) -> Result<(FeedbagChange, u16)> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidArgument("group name is empty"));
        }
        if self.group_items().any(|g| g.name == name) {
            return Err(Error::AlreadyExists("group"));
        }
        let id = self.alloc_id();
        let group = Item {
            name: name.to_owned(),
            group_id: id,
            item_id: 0,
            class: fb::CLASS_GROUP,
            attrs: oscar_proto::tlv::TlvList::new(),
        };
        let mut change = FeedbagChange {
            inserts: vec![group],
            ..FeedbagChange::default()
        };
        match self.items.get(&ROOT).cloned() {
            Some(root) => change.updates.push(with_order(root, |ids| ids.push(id))),
            None => change.inserts.insert(0, root_item(&[id])),
        }
        Ok((change, id))
    }

    pub(crate) fn plan_rename_group(&self, id: u16, name: &str) -> Result<FeedbagChange> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidArgument("group name is empty"));
        }
        let mut group = self.group_item(id).ok_or(Error::NotFound("group"))?.clone();
        name.clone_into(&mut group.name);
        Ok(FeedbagChange {
            updates: vec![group],
            ..FeedbagChange::default()
        })
    }

    pub(crate) fn plan_remove_group(&self, id: u16) -> Result<FeedbagChange> {
        let group = self.group_item(id).ok_or(Error::NotFound("group"))?.clone();
        if !self.contacts_in(id).is_empty() {
            return Err(Error::InvalidArgument("group is not empty"));
        }
        let updates = self
            .items
            .get(&ROOT)
            .cloned()
            .map(|root| with_order(root, |ids| ids.retain(|&g| g != id)))
            .into_iter()
            .collect();
        Ok(FeedbagChange {
            deletes: vec![group],
            updates,
            ..FeedbagChange::default()
        })
    }

    pub(crate) fn plan_add_to_list(&mut self, kind: ListKind, uin: Uin) -> Result<FeedbagChange> {
        if self.list_item(kind, uin).is_some() {
            return Err(Error::AlreadyExists("list entry"));
        }
        let item = Item {
            name: uin.to_string(),
            group_id: 0,
            item_id: self.alloc_id(),
            class: kind.class(),
            attrs: oscar_proto::tlv::TlvList::new(),
        };
        Ok(FeedbagChange {
            inserts: vec![item],
            ..FeedbagChange::default()
        })
    }

    pub(crate) fn plan_remove_from_list(&self, kind: ListKind, uin: Uin) -> Result<FeedbagChange> {
        let item = self
            .list_item(kind, uin)
            .ok_or(Error::NotFound("list entry"))?
            .clone();
        Ok(FeedbagChange {
            deletes: vec![item],
            ..FeedbagChange::default()
        })
    }

    pub(crate) fn plan_set_privacy(&mut self, mode: PrivacyMode) -> FeedbagChange {
        let existing = self.pdinfo_item().cloned();
        let is_new = existing.is_none();
        let mut item = existing.unwrap_or_else(|| Item {
            name: String::new(),
            group_id: 0,
            item_id: self.alloc_id(),
            class: fb::CLASS_PDINFO,
            attrs: oscar_proto::tlv::TlvList::new(),
        });
        item.attrs
            .set(Tlv::new(fb::ATTR_PD_MODE, [mode.code()]))
            .set(Tlv::u32(fb::ATTR_PD_MASK, u32::MAX));
        if is_new {
            FeedbagChange {
                inserts: vec![item],
                ..FeedbagChange::default()
            }
        } else {
            FeedbagChange {
                updates: vec![item],
                ..FeedbagChange::default()
            }
        }
    }

    pub(crate) fn plan_set_icon(&mut self, id: &BartId) -> FeedbagChange {
        let existing = self.icon_item().cloned();
        let is_new = existing.is_none();
        let mut item = existing.unwrap_or_else(|| Item {
            name: ICON_ITEM_NAME.to_owned(),
            group_id: 0,
            item_id: self.alloc_id(),
            class: fb::CLASS_BART,
            attrs: oscar_proto::tlv::TlvList::new(),
        });
        let mut info = oscar_proto::buf::Writer::new();
        id.encode_info(&mut info);
        item.attrs
            .set(Tlv::new(fb::ATTR_BART_INFO, info.into_vec()));
        if is_new {
            FeedbagChange {
                inserts: vec![item],
                ..FeedbagChange::default()
            }
        } else {
            FeedbagChange {
                updates: vec![item],
                ..FeedbagChange::default()
            }
        }
    }

    /// Applies a confirmed change, or a change pushed by the server.
    pub(crate) fn apply(&mut self, change: &FeedbagChange) {
        for item in &change.deletes {
            self.items.remove(&(item.group_id, item.item_id));
        }
        for item in change.inserts.iter().chain(&change.updates) {
            self.items
                .insert((item.group_id, item.item_id), item.clone());
            self.next_id = self
                .next_id
                .max(item.item_id.max(item.group_id).saturating_add(1));
        }
    }

    // ---- lookups -----------------------------------------------------------

    fn alloc_id(&mut self) -> u16 {
        loop {
            let id = self.next_id.max(1);
            self.next_id = id.checked_add(1).unwrap_or(1);
            let used = self.items.keys().any(|&(g, i)| g == id || i == id);
            if !used {
                return id;
            }
        }
    }

    fn group_items(&self) -> impl Iterator<Item = &Item> {
        self.items
            .values()
            .filter(|i| i.class == fb::CLASS_GROUP && i.group_id != 0)
    }

    fn group_item(&self, id: u16) -> Option<&Item> {
        self.items
            .get(&(id, 0))
            .filter(|i| i.class == fb::CLASS_GROUP && id != 0)
    }

    fn buddy_items(&self) -> impl Iterator<Item = &Item> {
        self.items.values().filter(|i| i.class == fb::CLASS_BUDDY)
    }

    fn buddy_item(&self, uin: Uin) -> Option<&Item> {
        let name = uin.to_string();
        self.buddy_items().find(|i| i.name == name)
    }

    fn list_item(&self, kind: ListKind, uin: Uin) -> Option<&Item> {
        let name = uin.to_string();
        self.items
            .values()
            .find(|i| i.class == kind.class() && i.name == name)
    }

    fn pdinfo_item(&self) -> Option<&Item> {
        self.items.values().find(|i| i.class == fb::CLASS_PDINFO)
    }

    fn icon_item(&self) -> Option<&Item> {
        self.items
            .values()
            .find(|i| i.class == fb::CLASS_BART && i.name == ICON_ITEM_NAME)
    }

    fn order_of(&self, key: (u16, u16)) -> Vec<u16> {
        self.items.get(&key).map(Item::order).unwrap_or_default()
    }

    fn contacts_in(&self, group_id: u16) -> Vec<Uin> {
        let members: Vec<&Item> = self
            .buddy_items()
            .filter(|i| i.group_id == group_id)
            .collect();
        let order = self.order_of((group_id, 0));
        let position = |item: &Item| {
            order
                .iter()
                .position(|&id| id == item.item_id)
                .unwrap_or(usize::MAX)
        };
        let mut sorted = members;
        sorted.sort_by_key(|item| (position(item), item.item_id));
        sorted
            .into_iter()
            .filter_map(|i| i.name.parse().ok())
            .collect()
    }

    fn to_contact(&self, item: &Item) -> Option<Contact> {
        let uin: Uin = item.name.parse().ok()?;
        Some(Contact {
            uin,
            alias: item.alias(),
            group_id: item.group_id,
            awaiting_authorization: item.is_pending(),
            presence: self.presence(uin),
        })
    }
}

fn with_order(mut item: Item, f: impl FnOnce(&mut Vec<u16>)) -> Item {
    let mut ids = item.order();
    f(&mut ids);
    item.set_order(&ids);
    item
}

fn root_item(groups: &[u16]) -> Item {
    let mut root = Item {
        name: String::new(),
        group_id: 0,
        item_id: 0,
        class: fb::CLASS_GROUP,
        attrs: oscar_proto::tlv::TlvList::new(),
    };
    root.set_order(groups);
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_round_trip() {
        let items = vec![
            Item {
                name: String::new(),
                group_id: 0,
                item_id: 0,
                class: fb::CLASS_GROUP,
                attrs: oscar_proto::tlv::TlvList::new(),
            },
            Item {
                name: "Друзья".into(),
                group_id: 7,
                item_id: 0,
                class: fb::CLASS_GROUP,
                attrs: oscar_proto::tlv::TlvList::new(),
            },
        ];
        let mut roster = Roster::from_items(items);
        roster.set_last_update(1_700_000_000);
        let back = Roster::from_cache(&roster.to_cache()).expect("cache");
        assert_eq!(back.last_update(), 1_700_000_000);
        assert_eq!(
            back.items().collect::<Vec<_>>(),
            roster.items().collect::<Vec<_>>()
        );
        assert!(Roster::from_cache(b"junk").is_none());
        let mut cut = roster.to_cache();
        cut.pop();
        assert!(Roster::from_cache(&cut).is_none());
    }

    fn uin(n: u32) -> Uin {
        Uin::new(n).unwrap()
    }

    fn sample() -> Roster {
        let mut group = Item {
            name: "Friends".into(),
            group_id: 1,
            item_id: 0,
            class: fb::CLASS_GROUP,
            attrs: oscar_proto::tlv::TlvList::new(),
        };
        group.set_order(&[5]);
        let buddy = Item {
            name: "1001".into(),
            group_id: 1,
            item_id: 5,
            class: fb::CLASS_BUDDY,
            attrs: [Tlv::new(fb::ATTR_ALIAS, "Bob")].into_iter().collect(),
        };
        Roster::from_items([root_item(&[1]), group, buddy])
    }

    #[test]
    fn derives_groups_and_contacts() {
        let roster = sample();
        let groups = roster.groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].contacts, [uin(1001)]);
        assert_eq!(roster.contact(uin(1001)).unwrap().display_name(), "Bob");
    }

    #[test]
    fn add_contact_updates_group_order() {
        let mut roster = sample();
        let change = roster
            .plan_add_contact(uin(2002), 1, Some(" Ann "), false)
            .unwrap();
        assert_eq!(change.operation_count(), 2);
        let new_id = change.inserts[0].item_id;
        assert_ne!(new_id, 5);
        assert_eq!(change.updates[0].order(), [5, new_id]);
        roster.apply(&change);
        assert_eq!(roster.group(1).unwrap().contacts, [uin(1001), uin(2002)]);
        assert_eq!(
            roster.contact(uin(2002)).unwrap().alias.as_deref(),
            Some("Ann")
        );
    }

    #[test]
    fn rejects_duplicates_and_unknown_groups() {
        let mut roster = sample();
        assert!(matches!(
            roster.plan_add_contact(uin(1001), 1, None, false),
            Err(Error::AlreadyExists(_))
        ));
        assert!(matches!(
            roster.plan_add_contact(uin(3003), 99, None, false),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn move_contact_replaces_item() {
        let mut roster = sample();
        let (change, gid) = roster.plan_add_group("Work").unwrap();
        roster.apply(&change);
        let change = roster.plan_move_contact(uin(1001), gid).unwrap();
        assert_eq!(change.operation_count(), 3);
        roster.apply(&change);
        assert_eq!(roster.contact(uin(1001)).unwrap().group_id, gid);
        assert_eq!(roster.group(1).unwrap().contacts, Vec::<crate::Uin>::new());
        assert_eq!(
            roster.contact(uin(1001)).unwrap().alias.as_deref(),
            Some("Bob")
        );
    }

    #[test]
    fn remove_group_requires_empty() {
        let roster = sample();
        assert!(roster.plan_remove_group(1).is_err());
    }

    #[test]
    fn privacy_lists() {
        let mut roster = sample();
        let change = roster.plan_add_to_list(ListKind::Ignore, uin(666)).unwrap();
        roster.apply(&change);
        assert_eq!(roster.list(ListKind::Ignore), [uin(666)]);
        let change = roster.plan_set_privacy(PrivacyMode::AllowContactList);
        roster.apply(&change);
        assert_eq!(roster.privacy_mode(), PrivacyMode::AllowContactList);
    }

    #[test]
    fn icon_item_round_trip() {
        let mut roster = sample();
        let id = BartId {
            kind: 1,
            flags: 1,
            hash: vec![0xAB; 16],
        };
        let change = roster.plan_set_icon(&id);
        roster.apply(&change);
        assert_eq!(roster.own_avatar(), Some(id));
    }
}
