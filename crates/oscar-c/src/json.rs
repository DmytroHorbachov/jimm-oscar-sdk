//! JSON shapes exchanged with the host language.
//!
//! Every name is `snake_case`, UINs are numbers, times are Unix seconds,
//! binary data is base64. `docs/en/PHP.md` lists the same shapes for PHP
//! developers; keep the two in sync.

use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use oscar_client as sdk;
use serde::{Deserialize, Serialize};

use crate::error::ApiError;

// ---- enums -------------------------------------------------------------------

/// Online status.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Online,
    Away,
    NotAvailable,
    Occupied,
    DoNotDisturb,
    FreeForChat,
    Invisible,
    Lunch,
    Evil,
    Depression,
    AtHome,
    AtWork,
}

impl From<sdk::Status> for Status {
    fn from(s: sdk::Status) -> Self {
        match s {
            sdk::Status::Online => Self::Online,
            sdk::Status::Away => Self::Away,
            sdk::Status::NotAvailable => Self::NotAvailable,
            sdk::Status::Occupied => Self::Occupied,
            sdk::Status::DoNotDisturb => Self::DoNotDisturb,
            sdk::Status::FreeForChat => Self::FreeForChat,
            sdk::Status::Invisible => Self::Invisible,
            sdk::Status::Lunch => Self::Lunch,
            sdk::Status::Evil => Self::Evil,
            sdk::Status::Depression => Self::Depression,
            sdk::Status::AtHome => Self::AtHome,
            sdk::Status::AtWork => Self::AtWork,
        }
    }
}

impl From<Status> for sdk::Status {
    fn from(s: Status) -> Self {
        match s {
            Status::Online => Self::Online,
            Status::Away => Self::Away,
            Status::NotAvailable => Self::NotAvailable,
            Status::Occupied => Self::Occupied,
            Status::DoNotDisturb => Self::DoNotDisturb,
            Status::FreeForChat => Self::FreeForChat,
            Status::Invisible => Self::Invisible,
            Status::Lunch => Self::Lunch,
            Status::Evil => Self::Evil,
            Status::Depression => Self::Depression,
            Status::AtHome => Self::AtHome,
            Status::AtWork => Self::AtWork,
        }
    }
}

/// Charset of old clients on the server.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyCharset {
    #[default]
    Windows1251,
    Latin1,
}

/// Typing state.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypingState {
    Stopped,
    Paused,
    Typing,
}

impl From<sdk::TypingState> for TypingState {
    fn from(t: sdk::TypingState) -> Self {
        match t {
            sdk::TypingState::Stopped => Self::Stopped,
            sdk::TypingState::Paused => Self::Paused,
            sdk::TypingState::Typing => Self::Typing,
        }
    }
}

impl From<TypingState> for sdk::TypingState {
    fn from(t: TypingState) -> Self {
        match t {
            TypingState::Stopped => Self::Stopped,
            TypingState::Paused => Self::Paused,
            TypingState::Typing => Self::Typing,
        }
    }
}

/// Who may see this user.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivacyMode {
    AllowAll,
    BlockAll,
    AllowVisibleList,
    BlockInvisibleList,
    AllowContactList,
}

impl From<sdk::PrivacyMode> for PrivacyMode {
    fn from(m: sdk::PrivacyMode) -> Self {
        match m {
            sdk::PrivacyMode::AllowAll => Self::AllowAll,
            sdk::PrivacyMode::BlockAll => Self::BlockAll,
            sdk::PrivacyMode::AllowVisibleList => Self::AllowVisibleList,
            sdk::PrivacyMode::BlockInvisibleList => Self::BlockInvisibleList,
            sdk::PrivacyMode::AllowContactList => Self::AllowContactList,
        }
    }
}

impl From<PrivacyMode> for sdk::PrivacyMode {
    fn from(m: PrivacyMode) -> Self {
        match m {
            PrivacyMode::AllowAll => Self::AllowAll,
            PrivacyMode::BlockAll => Self::BlockAll,
            PrivacyMode::AllowVisibleList => Self::AllowVisibleList,
            PrivacyMode::BlockInvisibleList => Self::BlockInvisibleList,
            PrivacyMode::AllowContactList => Self::AllowContactList,
        }
    }
}

/// A privacy list.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum List {
    Visible,
    Invisible,
    Ignore,
}

impl From<List> for sdk::ListKind {
    fn from(l: List) -> Self {
        match l {
            List::Visible => Self::Visible,
            List::Invisible => Self::Invisible,
            List::Ignore => Self::Ignore,
        }
    }
}

// ---- data --------------------------------------------------------------------

/// Avatar id: what `fetch_avatar` needs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Avatar {
    pub kind: u16,
    pub flags: u8,
    /// MD5 hash as lowercase hex.
    pub hash: String,
}

impl From<sdk::AvatarId> for Avatar {
    fn from(id: sdk::AvatarId) -> Self {
        Self {
            kind: id.kind,
            flags: id.flags,
            hash: id.hash.iter().fold(String::new(), |mut hex, b| {
                let _ = write!(hex, "{b:02x}");
                hex
            }),
        }
    }
}

impl TryFrom<Avatar> for sdk::AvatarId {
    type Error = ApiError;

    fn try_from(a: Avatar) -> Result<Self, ApiError> {
        let bad = || ApiError::invalid("avatar.hash must be hex");
        if !a.hash.len().is_multiple_of(2) {
            return Err(bad());
        }
        let hash = (0..a.hash.len())
            .step_by(2)
            .map(|i| {
                u8::from_str_radix(a.hash.get(i..i + 2).ok_or_else(bad)?, 16).map_err(|_| bad())
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            kind: a.kind,
            flags: a.flags,
            hash,
        })
    }
}

/// Presence of a contact.
#[derive(Debug, Serialize)]
pub struct Presence {
    pub online: bool,
    pub status: Option<Status>,
    pub idle_seconds: Option<u64>,
    pub online_since: Option<u64>,
    pub avatar: Option<Avatar>,
    pub status_text: Option<String>,
    pub x_status: Option<XStatus>,
    pub client: Option<ClientInfo>,
    /// Capabilities the contact's client announced, 32 hex digits each.
    pub capabilities: Vec<String>,
}

/// Extended status (mood).
#[derive(Debug, Serialize)]
pub struct XStatus {
    pub id: u8,
    pub label: &'static str,
}

impl From<sdk::XStatus> for XStatus {
    fn from(x: sdk::XStatus) -> Self {
        Self {
            id: x.id(),
            label: x.label(),
        }
    }
}

/// The client a contact uses.
#[derive(Debug, Serialize)]
pub struct ClientInfo {
    pub name: String,
    pub version: Option<String>,
}

impl From<sdk::Presence> for Presence {
    fn from(p: sdk::Presence) -> Self {
        match p {
            sdk::Presence::Online(info) => Self {
                online: true,
                status: Some(info.status.into()),
                idle_seconds: info.idle.map(|d| d.as_secs()),
                online_since: info.online_since.and_then(unix_secs),
                avatar: info.avatar.map(Into::into),
                status_text: info.status_text,
                x_status: info.x_status.map(Into::into),
                client: info.client.map(|c| ClientInfo {
                    name: c.name,
                    version: c.version,
                }),
                capabilities: info.capabilities.iter().map(|c| hex(c)).collect(),
            },
            sdk::Presence::Offline => Self {
                online: false,
                status: None,
                idle_seconds: None,
                online_since: None,
                avatar: None,
                status_text: None,
                x_status: None,
                client: None,
                capabilities: Vec::new(),
            },
        }
    }
}

/// A contact.
#[derive(Debug, Serialize)]
pub struct Contact {
    pub uin: u32,
    pub alias: Option<String>,
    pub display_name: String,
    pub group_id: u16,
    pub awaiting_authorization: bool,
    pub presence: Presence,
}

/// A group.
#[derive(Debug, Serialize)]
pub struct Group {
    pub id: u16,
    pub name: String,
    pub contacts: Vec<u32>,
}

/// The contact list.
#[derive(Debug, Serialize)]
pub struct Roster {
    pub groups: Vec<Group>,
    pub contacts: Vec<Contact>,
    pub visible: Vec<u32>,
    pub invisible: Vec<u32>,
    pub ignored: Vec<u32>,
    pub privacy_mode: PrivacyMode,
    pub own_avatar: Option<Avatar>,
}

impl From<&sdk::Roster> for Roster {
    fn from(r: &sdk::Roster) -> Self {
        let uins = |kind| r.list(kind).into_iter().map(sdk::Uin::get).collect();
        Self {
            groups: r
                .groups()
                .into_iter()
                .map(|g| Group {
                    id: g.id,
                    name: g.name,
                    contacts: g.contacts.into_iter().map(sdk::Uin::get).collect(),
                })
                .collect(),
            contacts: r
                .contacts()
                .into_iter()
                .map(|c| Contact {
                    uin: c.uin.get(),
                    display_name: c.display_name(),
                    alias: c.alias,
                    group_id: c.group_id,
                    awaiting_authorization: c.awaiting_authorization,
                    presence: c.presence.into(),
                })
                .collect(),
            visible: uins(sdk::ListKind::Visible),
            invisible: uins(sdk::ListKind::Invisible),
            ignored: uins(sdk::ListKind::Ignore),
            privacy_mode: r.privacy_mode().into(),
            own_avatar: r.own_avatar().map(Into::into),
        }
    }
}

/// A directory search hit.
#[derive(Debug, Serialize)]
pub struct SearchHit {
    pub uin: u32,
    pub nickname: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub auth_required: bool,
    pub online: bool,
    pub gender: u8,
    pub age: u16,
}

impl From<sdk::SearchHit> for SearchHit {
    fn from(h: sdk::SearchHit) -> Self {
        Self {
            uin: h.uin,
            nickname: h.nickname,
            first_name: h.first_name,
            last_name: h.last_name,
            email: h.email,
            auth_required: h.auth_required,
            online: h.online,
            gender: h.gender,
            age: h.age,
        }
    }
}

/// Basic section of a profile. Missing fields read as empty.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BasicInfo {
    pub nickname: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub city: String,
    pub state: String,
    pub phone: String,
    pub fax: String,
    pub address: String,
    pub cell_phone: String,
    pub zip: String,
    pub country_code: u16,
    pub gmt_offset: i8,
    pub publish_email: bool,
}

impl From<sdk::BasicInfo> for BasicInfo {
    fn from(b: sdk::BasicInfo) -> Self {
        Self {
            nickname: b.nickname,
            first_name: b.first_name,
            last_name: b.last_name,
            email: b.email,
            city: b.city,
            state: b.state,
            phone: b.phone,
            fax: b.fax,
            address: b.address,
            cell_phone: b.cell_phone,
            zip: b.zip,
            country_code: b.country_code,
            gmt_offset: b.gmt_offset,
            publish_email: b.publish_email,
        }
    }
}

impl From<BasicInfo> for sdk::BasicInfo {
    fn from(b: BasicInfo) -> Self {
        Self {
            nickname: b.nickname,
            first_name: b.first_name,
            last_name: b.last_name,
            email: b.email,
            city: b.city,
            state: b.state,
            phone: b.phone,
            fax: b.fax,
            address: b.address,
            cell_phone: b.cell_phone,
            zip: b.zip,
            country_code: b.country_code,
            gmt_offset: b.gmt_offset,
            publish_email: b.publish_email,
        }
    }
}

/// Personal section of a profile.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MoreInfo {
    pub age: u16,
    /// 0 unknown, 1 female, 2 male.
    pub gender: u8,
    pub homepage: String,
    pub birth_year: u16,
    pub birth_month: u8,
    pub birth_day: u8,
    /// Up to three ICQ language codes.
    pub languages: [u8; 3],
}

impl From<sdk::MoreInfo> for MoreInfo {
    fn from(m: sdk::MoreInfo) -> Self {
        Self {
            age: m.age,
            gender: m.gender,
            homepage: m.homepage,
            birth_year: m.birth_date.0,
            birth_month: m.birth_date.1,
            birth_day: m.birth_date.2,
            languages: m.languages,
        }
    }
}

impl From<MoreInfo> for sdk::MoreInfo {
    fn from(m: MoreInfo) -> Self {
        Self {
            age: m.age,
            gender: m.gender,
            homepage: m.homepage,
            birth_date: (m.birth_year, m.birth_month, m.birth_day),
            languages: m.languages,
        }
    }
}

/// Work section of a profile.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkInfo {
    pub company: String,
    pub department: String,
    pub position: String,
    pub occupation_code: u16,
    pub web_page: String,
    pub city: String,
    pub state: String,
    pub phone: String,
    pub fax: String,
    pub address: String,
    pub zip: String,
    pub country_code: u16,
}

impl From<sdk::WorkInfo> for WorkInfo {
    fn from(w: sdk::WorkInfo) -> Self {
        Self {
            company: w.company,
            department: w.department,
            position: w.position,
            occupation_code: w.occupation_code,
            web_page: w.web_page,
            city: w.city,
            state: w.state,
            phone: w.phone,
            fax: w.fax,
            address: w.address,
            zip: w.zip,
            country_code: w.country_code,
        }
    }
}

impl From<WorkInfo> for sdk::WorkInfo {
    fn from(w: WorkInfo) -> Self {
        Self {
            company: w.company,
            department: w.department,
            position: w.position,
            occupation_code: w.occupation_code,
            web_page: w.web_page,
            city: w.city,
            state: w.state,
            phone: w.phone,
            fax: w.fax,
            address: w.address,
            zip: w.zip,
            country_code: w.country_code,
        }
    }
}

/// Every profile section.
#[derive(Debug, Serialize)]
pub struct Profile {
    pub basic: BasicInfo,
    pub more: MoreInfo,
    pub work: WorkInfo,
    pub notes: String,
}

impl From<sdk::FullProfile> for Profile {
    fn from(p: sdk::FullProfile) -> Self {
        Self {
            basic: p.basic.into(),
            more: p.more.into(),
            work: p.work.into(),
            notes: p.notes,
        }
    }
}

// ---- events ------------------------------------------------------------------

/// Everything `poll` returns. Tagged by `"type"`.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Connected {
        uin: u32,
        status: Status,
    },
    RosterLoaded {
        roster: Roster,
    },
    RosterChanged {
        roster: Roster,
    },
    PresenceChanged {
        uin: u32,
        presence: Presence,
    },
    Message {
        sender: u32,
        text: String,
        /// `text`, `auto_reply` or `url`.
        kind: &'static str,
        sent_at: Option<u64>,
        offline: bool,
        /// See [`message_id`].
        id: Option<String>,
    },
    MessageAcked {
        to: u32,
        id: String,
    },
    /// Another client read this user's away message or x-status text.
    StatusRequested {
        uin: u32,
        /// `away_message` or `x_status`.
        what: &'static str,
    },
    /// An application's own data, `type` `custom`.
    Custom {
        sender: u32,
        /// 32 hex digits.
        capability: String,
        /// Base64.
        payload: String,
        /// See [`message_id`].
        id: String,
    },
    Typing {
        uin: u32,
        state: TypingState,
    },
    AuthorizationRequested {
        uin: u32,
        reason: String,
    },
    AuthorizationReplied {
        uin: u32,
        granted: bool,
        reason: String,
    },
    AddedBy {
        uin: u32,
    },
    Warned {
        level: u16,
    },
    RateLimited,
    Disconnected {
        /// `requested`, `signed_on_elsewhere`, `server_closed`, `network`,
        /// `login_refused` or `gave_up`.
        reason: &'static str,
        message: Option<String>,
    },
    EventsDropped {
        count: u64,
    },
    Reconnecting {
        attempt: u32,
        delay_ms: u64,
    },
}

impl Event {
    /// Converts an SDK event; `None` for kinds this layer does not know yet.
    pub fn from_sdk(event: sdk::Event) -> Option<Self> {
        use sdk::Event as E;
        Some(match event {
            E::Connected { uin, status } => Self::Connected {
                uin: uin.get(),
                status: status.into(),
            },
            E::RosterLoaded(r) => Self::RosterLoaded {
                roster: (&r).into(),
            },
            E::RosterChanged(r) => Self::RosterChanged {
                roster: (&r).into(),
            },
            E::PresenceChanged { uin, presence } => Self::PresenceChanged {
                uin: uin.get(),
                presence: presence.into(),
            },
            E::MessageReceived(m) => Self::Message {
                sender: m.from.get(),
                text: m.text,
                kind: match m.kind {
                    sdk::MessageKind::AutoReply => "auto_reply",
                    sdk::MessageKind::Url => "url",
                    sdk::MessageKind::Text => "text",
                },
                sent_at: m.sent_at.and_then(unix_secs),
                offline: m.offline,
                id: m.id.map(message_id),
            },
            E::MessageAcked { to, id } => Self::MessageAcked {
                to: to.get(),
                id: message_id(id),
            },
            E::StatusRequested { uin, what } => Self::StatusRequested {
                uin: uin.get(),
                what: match what {
                    sdk::StatusRequest::XStatus => "x_status",
                    // `AwayMessage` and kinds added later
                    _ => "away_message",
                },
            },
            E::CustomReceived {
                from,
                capability,
                payload,
                id,
            } => Self::Custom {
                sender: from.get(),
                capability: hex(&capability),
                payload: encode_bytes(&payload),
                id: message_id(id),
            },
            E::Typing { uin, state } => Self::Typing {
                uin: uin.get(),
                state: state.into(),
            },
            E::AuthorizationRequested { uin, reason } => Self::AuthorizationRequested {
                uin: uin.get(),
                reason,
            },
            E::AuthorizationReplied {
                uin,
                granted,
                reason,
            } => Self::AuthorizationReplied {
                uin: uin.get(),
                granted,
                reason,
            },
            E::AddedBy { uin } => Self::AddedBy { uin: uin.get() },
            E::Warned { level } => Self::Warned { level },
            E::RateLimited => Self::RateLimited,
            E::Disconnected { reason } => {
                use sdk::DisconnectReason as R;
                let (reason, message) = match reason {
                    R::SignedOnElsewhere => ("signed_on_elsewhere", None),
                    R::ServerClosed => ("server_closed", None),
                    R::Network(message) => ("network", Some(message)),
                    R::LoginRefused => ("login_refused", None),
                    R::GaveUp => ("gave_up", None),
                    // `Requested` and kinds added later.
                    _ => ("requested", None),
                };
                Self::Disconnected { reason, message }
            }
            E::EventsDropped { count } => Self::EventsDropped { count },
            E::Reconnecting { attempt, delay } => Self::Reconnecting {
                attempt,
                delay_ms: u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
            },
            _ => return None,
        })
    }
}

// ---- helpers -----------------------------------------------------------------

/// A message id (the 8-byte OSCAR cookie) as 16 lowercase hex digits. A
/// JSON number would lose digits in PHP, Dart and JavaScript, whose integers
/// stop at 2^63 or 2^53.
pub fn message_id(id: u64) -> String {
    format!("{id:016x}")
}

fn unix_secs(t: SystemTime) -> Option<u64> {
    t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Encodes bytes for JSON.
pub fn encode_bytes(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}

/// Bytes as lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Decodes a 16-byte capability from 32 hex digits.
pub fn decode_capability(text: &str) -> Result<[u8; 16], ApiError> {
    let invalid = || ApiError::invalid("capability: expected 32 hex digits");
    if text.len() != 32 || !text.is_ascii() {
        return Err(invalid());
    }
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(|_| invalid())?;
    }
    Ok(out)
}

/// Decodes bytes from JSON.
pub fn decode_bytes(text: &str) -> Result<Vec<u8>, ApiError> {
    BASE64
        .decode(text)
        .map_err(|_| ApiError::invalid("expected base64"))
}
