//! Domain model: the concepts a messenger app works with, independent of the
//! wire format.

mod message;
mod presence;
mod profile;
mod roster;
mod uin;

pub use message::{Message, MessageKind};
pub use presence::{AvatarId, OnlineInfo, Presence};
pub use profile::{
    BasicInfo, FullProfile, MoreInfo, SearchHit, SearchQuery, ShortInfo, WhitePagesQuery, WorkInfo,
};
pub use roster::{Contact, FeedbagChange, Group, ListKind, PrivacyMode, Roster};
pub use uin::{InvalidUin, Uin};
