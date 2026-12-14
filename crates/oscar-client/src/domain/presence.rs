use std::time::{Duration, SystemTime, UNIX_EPOCH};

use oscar_proto::Status;
use oscar_proto::messages::bart::BartId;
use oscar_proto::messages::user_info::UserInfo;

/// Identifies an avatar on the server: its type and MD5 hash.
pub type AvatarId = BartId;

/// Whether and how a contact is online.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Presence {
    /// Offline, or invisible to this user.
    #[default]
    Offline,
    /// Online.
    Online(OnlineInfo),
}

/// Details of an online contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlineInfo {
    /// Status the contact chose.
    pub status: Status,
    /// How long the contact has been idle.
    pub idle: Option<Duration>,
    /// When the contact signed on.
    pub online_since: Option<SystemTime>,
    /// The contact's current avatar, if any.
    pub avatar: Option<AvatarId>,
}

impl Presence {
    /// Whether the contact is online.
    pub const fn is_online(&self) -> bool {
        matches!(self, Self::Online(_))
    }

    /// The status, or `None` when offline.
    pub const fn status(&self) -> Option<Status> {
        match self {
            Self::Online(info) => Some(info.status),
            Self::Offline => None,
        }
    }

    pub(crate) fn from_user_info(info: &UserInfo) -> Self {
        let avatar = preferred_icon(&info.bart_ids());
        Self::Online(OnlineInfo {
            status: info.status().0,
            idle: info
                .idle_minutes()
                .map(|m| Duration::from_secs(u64::from(m) * 60)),
            online_since: info
                .signon_time()
                .map(|s| UNIX_EPOCH + Duration::from_secs(u64::from(s))),
            avatar,
        })
    }
}

/// Picks the icon a client should show, preferring the larger sizes.
fn preferred_icon(ids: &[BartId]) -> Option<BartId> {
    use oscar_proto::consts::bart::{TYPE_BUDDY_ICON, TYPE_BUDDY_ICON_BIG, TYPE_BUDDY_ICON_SMALL};
    [TYPE_BUDDY_ICON_BIG, TYPE_BUDDY_ICON, TYPE_BUDDY_ICON_SMALL]
        .into_iter()
        .find_map(|kind| ids.iter().find(|id| id.kind == kind && !id.is_cleared()))
        .cloned()
}
