//! Foreign-language bindings for `oscar-client`.
//!
//! `UniFFI` turns this crate into Kotlin (Android), Swift (iOS, macOS) and
//! Python packages. The API mirrors [`oscar_client::Client`] with types that
//! map cleanly to every target: numbers for UINs, records for data, an enum
//! for events and a callback interface to deliver them.
//!
//! ```kotlin
//! val client = JimmClient.connect(
//!     ConnectOptions(host = "jimm.online", port = 5190u, uin = 100001u, password = "secret"),
//!     object : EventListener {
//!         override fun onEvent(event: SdkEvent) {
//!             if (event is SdkEvent.MessageReceived) println(event.message.text)
//!         }
//!     },
//! )
//! client.sendMessage(100002u, "Привет")
//! ```

use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use oscar_client as sdk;

uniffi::setup_scaffolding!();

// ---- errors ----------------------------------------------------------------

/// Errors raised by every client method.
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[non_exhaustive]
pub enum SdkError {
    /// Network failure or server unreachable.
    #[error("network error: {message}")]
    Network {
        /// Details.
        message: String,
    },
    /// Wrong UIN or password, or the account is blocked.
    #[error("login refused: {reason}")]
    LoginRefused {
        /// Reason code, e.g. `InvalidCredentials`.
        reason: String,
    },
    /// The server refused the request.
    #[error("refused: {message}")]
    Rejected {
        /// Details.
        message: String,
    },
    /// The contact, group or user does not exist.
    #[error("not found: {what}")]
    NotFound {
        /// What was not found.
        what: String,
    },
    /// The contact, group or list entry already exists.
    #[error("already exists: {what}")]
    AlreadyExists {
        /// What already exists.
        what: String,
    },
    /// An argument is invalid.
    #[error("invalid argument: {message}")]
    InvalidArgument {
        /// Details.
        message: String,
    },
    /// The server did not answer in time.
    #[error("timeout")]
    Timeout,
    /// The client is reconnecting.
    #[error("not connected")]
    NotConnected,
    /// The client was shut down.
    #[error("closed")]
    Closed,
}

impl From<sdk::Error> for SdkError {
    fn from(e: sdk::Error) -> Self {
        use sdk::Error as E;
        match e {
            E::LoginRefused(code) => Self::LoginRefused {
                reason: format!("{code:?}"),
            },
            E::NotFound(what) => Self::NotFound { what: what.into() },
            E::AlreadyExists(what) => Self::AlreadyExists { what: what.into() },
            E::InvalidArgument(message) => Self::InvalidArgument {
                message: message.into(),
            },
            E::Timeout => Self::Timeout,
            E::NotConnected => Self::NotConnected,
            E::Closed => Self::Closed,
            e @ (E::Server { .. } | E::FeedbagRejected(_) | E::Rejected) => Self::Rejected {
                message: e.to_string(),
            },
            e => Self::Network {
                message: e.to_string(),
            },
        }
    }
}

type Result<T> = core::result::Result<T, SdkError>;

fn uin(value: u32) -> Result<sdk::Uin> {
    sdk::Uin::new(value).ok_or(SdkError::InvalidArgument {
        message: "UIN must not be 0".into(),
    })
}

// ---- plain data --------------------------------------------------------------

/// Online status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum OnlineStatus {
    /// Available.
    Online,
    /// Away.
    Away,
    /// Not available.
    NotAvailable,
    /// Occupied.
    Occupied,
    /// Do not disturb.
    DoNotDisturb,
    /// Free for chat.
    FreeForChat,
    /// Invisible.
    Invisible,
    /// Out to lunch. Older clients see it as away.
    Lunch,
    /// Evil.
    Evil,
    /// Depression.
    Depression,
    /// At home.
    AtHome,
    /// At work.
    AtWork,
}

impl From<sdk::Status> for OnlineStatus {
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

impl From<OnlineStatus> for sdk::Status {
    fn from(s: OnlineStatus) -> Self {
        match s {
            OnlineStatus::Online => Self::Online,
            OnlineStatus::Away => Self::Away,
            OnlineStatus::NotAvailable => Self::NotAvailable,
            OnlineStatus::Occupied => Self::Occupied,
            OnlineStatus::DoNotDisturb => Self::DoNotDisturb,
            OnlineStatus::FreeForChat => Self::FreeForChat,
            OnlineStatus::Invisible => Self::Invisible,
            OnlineStatus::Lunch => Self::Lunch,
            OnlineStatus::Evil => Self::Evil,
            OnlineStatus::Depression => Self::Depression,
            OnlineStatus::AtHome => Self::AtHome,
            OnlineStatus::AtWork => Self::AtWork,
        }
    }
}

/// Charset of old clients on the server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, uniffi::Enum)]
pub enum LegacyCharset {
    /// Windows-1251 (Cyrillic).
    #[default]
    Windows1251,
    /// Windows-1252 (Western).
    Latin1,
}

/// Connection settings. `Debug` does not print the password.
#[derive(Clone, uniffi::Record)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent on/off options of the foreign API"
)]
pub struct ConnectOptions {
    /// Login server host.
    pub host: String,
    /// Login server port.
    pub port: u16,
    /// Account.
    pub uin: u32,
    /// Password.
    pub password: String,
    /// Use TLS (the library must be built with the `tls` feature).
    #[uniffi(default = false)]
    pub tls: bool,
    /// Status after login.
    #[uniffi(default = None)]
    pub initial_status: Option<OnlineStatus>,
    /// Client name shown in logs on the server.
    #[uniffi(default = None)]
    pub client_name: Option<String>,
    /// Charset of old clients.
    #[uniffi(default = None)]
    pub legacy_charset: Option<LegacyCharset>,
    /// Reconnect after network failures.
    #[uniffi(default = true)]
    pub auto_reconnect: bool,
    /// Request timeout in milliseconds.
    #[uniffi(default = 20000)]
    pub request_timeout_ms: u64,
    /// Download offline messages after login.
    #[uniffi(default = true)]
    pub fetch_offline_messages: bool,
    /// Allow `change_password` without TLS: the new password is then sent
    /// in clear text.
    #[uniffi(default = false)]
    pub allow_password_change_without_tls: bool,
    /// Which client to present as, e.g. `qip_2005`; `None` means Jimm.
    /// See [`client_profiles`].
    #[uniffi(default = None)]
    pub client_profile: Option<String>,
    /// The application's own capabilities, 16 bytes each, announced on top
    /// of the profile's, at most 16: tells other clients what this one
    /// understands (see [`JimmClient::send_custom`]).
    #[uniffi(default = [])]
    pub capabilities: Vec<Vec<u8>>,
    /// Status text from sign-on on.
    #[uniffi(default = "")]
    pub status_text: String,
    /// Extended status (mood) id from sign-on on, 0 to 35.
    #[uniffi(default = None)]
    pub x_status: Option<u8>,
    /// Away message from sign-on on.
    #[uniffi(default = "")]
    pub away_message: String,
    /// X-status title from sign-on on.
    #[uniffi(default = "")]
    pub x_status_title: String,
    /// X-status description from sign-on on.
    #[uniffi(default = "")]
    pub x_status_description: String,
    /// Contact list saved by [`JimmClient::roster_cache`] in an earlier run.
    #[uniffi(default = None)]
    pub roster_cache: Option<Vec<u8>>,
}

impl std::fmt::Debug for ConnectOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectOptions")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("uin", &self.uin)
            .field("password", &"<redacted>")
            .field("tls", &self.tls)
            .field("initial_status", &self.initial_status)
            .field("client_name", &self.client_name)
            .field("legacy_charset", &self.legacy_charset)
            .field("auto_reconnect", &self.auto_reconnect)
            .field("request_timeout_ms", &self.request_timeout_ms)
            .field("fetch_offline_messages", &self.fetch_offline_messages)
            .field(
                "allow_password_change_without_tls",
                &self.allow_password_change_without_tls,
            )
            .field("client_profile", &self.client_profile)
            .field("capabilities", &self.capabilities.len())
            .field("status_text", &self.status_text)
            .field("x_status", &self.x_status)
            .field("away_message", &self.away_message)
            .field("x_status_title", &self.x_status_title)
            .field("x_status_description", &self.x_status_description)
            .field(
                "roster_cache",
                &self
                    .roster_cache
                    .as_ref()
                    .map(|c| format!("{} bytes", c.len())),
            )
            .finish()
    }
}

/// Avatar id: pass it to [`JimmClient::fetch_avatar`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AvatarRef {
    /// Asset type.
    pub kind: u16,
    /// Flags.
    pub flags: u8,
    /// MD5 hash.
    pub hash: Vec<u8>,
}

impl From<sdk::AvatarId> for AvatarRef {
    fn from(id: sdk::AvatarId) -> Self {
        Self {
            kind: id.kind,
            flags: id.flags,
            hash: id.hash,
        }
    }
}

impl From<AvatarRef> for sdk::AvatarId {
    fn from(a: AvatarRef) -> Self {
        Self {
            kind: a.kind,
            flags: a.flags,
            hash: a.hash,
        }
    }
}

/// Presence of a contact.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PresenceInfo {
    /// Online at all.
    pub online: bool,
    /// Status when online.
    pub status: Option<OnlineStatus>,
    /// Idle seconds.
    pub idle_seconds: Option<u64>,
    /// Online since, Unix seconds.
    pub online_since: Option<u64>,
    /// Current avatar.
    pub avatar: Option<AvatarRef>,
    /// Status text.
    pub status_text: Option<String>,
    /// Extended status (mood).
    pub x_status: Option<XStatusInfo>,
    /// The contact's client, when it can be told.
    pub client: Option<ClientInfo>,
    /// Capabilities the contact's client announced, 16 bytes each.
    pub capabilities: Vec<Vec<u8>>,
}

/// X-status title and description, from [`JimmClient::fetch_x_status_text`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct XStatusText {
    /// Title.
    pub title: String,
    /// Description.
    pub description: String,
}

/// What another client asked for, see [`SdkEvent::StatusRequested`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StatusRequest {
    /// The away message.
    AwayMessage,
    /// The x-status title and description.
    XStatus,
}

/// Extended status (mood).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct XStatusInfo {
    /// Id, 0 to 35.
    pub id: u8,
    /// English name.
    pub label: String,
}

impl From<sdk::XStatus> for XStatusInfo {
    fn from(x: sdk::XStatus) -> Self {
        Self {
            id: x.id(),
            label: x.label().to_owned(),
        }
    }
}

/// A contact's client.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ClientInfo {
    /// Name, e.g. `QIP`.
    pub name: String,
    /// Version, when known.
    pub version: Option<String>,
}

/// A client this one can present as.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ClientProfileInfo {
    /// Key for [`ConnectOptions::client_profile`].
    pub key: String,
    /// Name others see.
    pub name: String,
}

/// Clients this one can present as.
#[uniffi::export]
pub fn client_profiles() -> Vec<ClientProfileInfo> {
    sdk::KnownClient::ALL
        .into_iter()
        .map(|c| ClientProfileInfo {
            key: c.key().to_owned(),
            name: c.name().to_owned(),
        })
        .collect()
}

/// Every extended status (mood), by id.
#[uniffi::export]
pub fn x_statuses() -> Vec<XStatusInfo> {
    sdk::XStatus::all().map(Into::into).collect()
}

fn x_status(id: u8) -> Result<sdk::XStatus> {
    sdk::XStatus::new(id).ok_or_else(|| SdkError::InvalidArgument {
        message: "x_status id must be 0 to 35".into(),
    })
}

impl From<sdk::Presence> for PresenceInfo {
    fn from(p: sdk::Presence) -> Self {
        match p {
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
                capabilities: info.capabilities.iter().map(|c| c.to_vec()).collect(),
            },
        }
    }
}

/// A contact.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ContactInfo {
    /// UIN.
    pub uin: u32,
    /// Alias, if set.
    pub alias: Option<String>,
    /// Alias or UIN.
    pub display_name: String,
    /// Group id.
    pub group_id: u16,
    /// Waiting for the contact to authorize.
    pub awaiting_authorization: bool,
    /// Presence.
    pub presence: PresenceInfo,
}

/// A group.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupInfo {
    /// Id.
    pub id: u16,
    /// Title.
    pub name: String,
    /// Members in display order.
    pub contacts: Vec<u32>,
}

/// Who may see this user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PrivacyMode {
    /// Everyone.
    AllowAll,
    /// No one.
    BlockAll,
    /// Visible list only.
    AllowVisibleList,
    /// Everyone but the invisible list.
    BlockInvisibleList,
    /// Contacts only.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PrivacyList {
    /// Always see this user.
    Visible,
    /// Never see this user.
    Invisible,
    /// Messages dropped.
    Ignore,
}

impl From<PrivacyList> for sdk::ListKind {
    fn from(l: PrivacyList) -> Self {
        match l {
            PrivacyList::Visible => Self::Visible,
            PrivacyList::Invisible => Self::Invisible,
            PrivacyList::Ignore => Self::Ignore,
        }
    }
}

/// The contact list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RosterInfo {
    /// Groups in display order.
    pub groups: Vec<GroupInfo>,
    /// All contacts.
    pub contacts: Vec<ContactInfo>,
    /// Visible list.
    pub visible: Vec<u32>,
    /// Invisible list.
    pub invisible: Vec<u32>,
    /// Ignore list.
    pub ignored: Vec<u32>,
    /// Privacy mode.
    pub privacy_mode: PrivacyMode,
    /// Own avatar.
    pub own_avatar: Option<AvatarRef>,
}

impl From<&sdk::Roster> for RosterInfo {
    fn from(r: &sdk::Roster) -> Self {
        let uins = |kind| r.list(kind).into_iter().map(sdk::Uin::get).collect();
        Self {
            groups: r
                .groups()
                .into_iter()
                .map(|g| GroupInfo {
                    id: g.id,
                    name: g.name,
                    contacts: g.contacts.into_iter().map(sdk::Uin::get).collect(),
                })
                .collect(),
            contacts: r
                .contacts()
                .into_iter()
                .map(|c| ContactInfo {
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

/// Kind of message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MessageKind {
    /// Typed text.
    Text,
    /// Automatic reply.
    AutoReply,
    /// Link; description and URL separated by the character U+00FE.
    Url,
}

/// An incoming message.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MessageInfo {
    /// Sender.
    pub sender: u32,
    /// Text.
    pub text: String,
    /// Kind.
    pub kind: MessageKind,
    /// Send time, Unix seconds; `None` means now.
    pub sent_at: Option<u64>,
    /// Stored on the server while offline.
    pub offline: bool,
    /// The OSCAR cookie the sender chose, the id their `send_message`
    /// returned. `None` for messages from the ICQ offline store.
    pub id: Option<u64>,
}

impl From<sdk::Message> for MessageInfo {
    fn from(m: sdk::Message) -> Self {
        Self {
            sender: m.from.get(),
            text: m.text,
            kind: match m.kind {
                sdk::MessageKind::Text => MessageKind::Text,
                sdk::MessageKind::AutoReply => MessageKind::AutoReply,
                sdk::MessageKind::Url => MessageKind::Url,
            },
            sent_at: m.sent_at.and_then(unix_secs),
            offline: m.offline,
            id: m.id,
        }
    }
}

/// Typing state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TypingState {
    /// Stopped.
    Stopped,
    /// Paused.
    Paused,
    /// Typing.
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

/// Basic profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct BasicProfile {
    /// Nickname.
    pub nickname: String,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// E-mail.
    pub email: String,
    /// City.
    pub city: String,
    /// State or region.
    pub state: String,
    /// Phone.
    pub phone: String,
    /// Mobile phone.
    pub cell_phone: String,
    /// Street address.
    pub address: String,
    /// Postal code.
    pub zip: String,
    /// Telephone country code.
    pub country_code: u16,
    /// Show e-mail to others.
    pub publish_email: bool,
}

impl From<sdk::BasicInfo> for BasicProfile {
    fn from(b: sdk::BasicInfo) -> Self {
        Self {
            nickname: b.nickname,
            first_name: b.first_name,
            last_name: b.last_name,
            email: b.email,
            city: b.city,
            state: b.state,
            phone: b.phone,
            cell_phone: b.cell_phone,
            address: b.address,
            zip: b.zip,
            country_code: b.country_code,
            publish_email: b.publish_email,
        }
    }
}

impl From<BasicProfile> for sdk::BasicInfo {
    fn from(b: BasicProfile) -> Self {
        Self {
            nickname: b.nickname,
            first_name: b.first_name,
            last_name: b.last_name,
            email: b.email,
            city: b.city,
            state: b.state,
            phone: b.phone,
            cell_phone: b.cell_phone,
            address: b.address,
            zip: b.zip,
            country_code: b.country_code,
            publish_email: b.publish_email,
            ..Self::default()
        }
    }
}

/// Every profile section a client usually shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct Profile {
    /// Basic section.
    pub basic: BasicProfile,
    /// Age.
    pub age: u16,
    /// 0 unknown, 1 female, 2 male.
    pub gender: u8,
    /// Home page.
    pub homepage: String,
    /// Birth year, 0 if unset.
    pub birth_year: u16,
    /// Birth month.
    pub birth_month: u8,
    /// Birth day.
    pub birth_day: u8,
    /// Company.
    pub company: String,
    /// Position.
    pub position: String,
    /// "About me".
    pub notes: String,
}

/// Bytes a client sent and received.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct Traffic {
    /// Bytes sent.
    pub bytes_sent: u64,
    /// Bytes received.
    pub bytes_received: u64,
}

/// White Pages search criteria; empty strings are left out.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct WhitePagesQuery {
    /// Exact UIN.
    #[uniffi(default = None)]
    pub uin: Option<u32>,
    /// Nickname.
    #[uniffi(default = "")]
    pub nickname: String,
    /// First name.
    #[uniffi(default = "")]
    pub first_name: String,
    /// Last name.
    #[uniffi(default = "")]
    pub last_name: String,
    /// E-mail.
    #[uniffi(default = "")]
    pub email: String,
    /// Home city.
    #[uniffi(default = "")]
    pub city: String,
    /// A keyword; the server matches it against users' interests.
    #[uniffi(default = "")]
    pub keyword: String,
    /// Only users online now.
    #[uniffi(default = false)]
    pub online_only: bool,
    /// With no nickname, everyone.
    #[uniffi(default = false)]
    pub everyone: bool,
}

/// A directory search hit.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SearchResult {
    /// UIN.
    pub uin: u32,
    /// Nickname.
    pub nickname: String,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// E-mail.
    pub email: String,
    /// Adding needs authorization.
    pub auth_required: bool,
    /// Online now.
    pub online: bool,
    /// 0 unknown, 1 female, 2 male.
    pub gender: u8,
    /// Age.
    pub age: u16,
}

impl From<sdk::SearchHit> for SearchResult {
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

/// Why the connection ended.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum DisconnectReason {
    /// `disconnect()` was called.
    Requested,
    /// Signed on from another device.
    SignedOnElsewhere,
    /// Server closed the connection.
    ServerClosed,
    /// Network failure.
    Network {
        /// Details.
        message: String,
    },
    /// Password refused while reconnecting.
    LoginRefused,
    /// Reconnecting failed too many times.
    GaveUp,
}

impl From<sdk::DisconnectReason> for DisconnectReason {
    fn from(r: sdk::DisconnectReason) -> Self {
        use sdk::DisconnectReason as R;
        match r {
            R::SignedOnElsewhere => Self::SignedOnElsewhere,
            R::ServerClosed => Self::ServerClosed,
            R::Network(message) => Self::Network { message },
            R::LoginRefused => Self::LoginRefused,
            R::GaveUp => Self::GaveUp,
            _ => Self::Requested,
        }
    }
}

/// Everything the client reports.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SdkEvent {
    /// Signed on.
    Connected {
        /// Own UIN.
        uin: u32,
        /// Status in effect.
        status: OnlineStatus,
    },
    /// Whole contact list after sign-on.
    RosterLoaded {
        /// The list.
        roster: RosterInfo,
    },
    /// The contact list changed.
    RosterChanged {
        /// The list.
        roster: RosterInfo,
    },
    /// A contact's presence changed.
    PresenceChanged {
        /// Who.
        uin: u32,
        /// New presence.
        presence: PresenceInfo,
    },
    /// A message arrived.
    MessageReceived {
        /// The message.
        message: MessageInfo,
    },
    /// The server accepted a sent message.
    MessageAcked {
        /// Recipient.
        to: u32,
        /// The id `send_message` returned.
        id: u64,
    },
    /// Another client read this user's away message or x-status text.
    StatusRequested {
        /// Who asked.
        uin: u32,
        /// What.
        what: StatusRequest,
    },
    /// Another client sent its own data (see `send_custom`).
    CustomReceived {
        /// Sender.
        from: u32,
        /// The 16-byte capability the sender put on the data.
        capability: Vec<u8>,
        /// The data, as sent.
        payload: Vec<u8>,
        /// The message cookie, what `send_custom` returned to the sender.
        id: u64,
    },
    /// Typing notification.
    Typing {
        /// Who.
        uin: u32,
        /// State.
        state: TypingState,
    },
    /// Someone asks for authorization.
    AuthorizationRequested {
        /// Who.
        uin: u32,
        /// Their message.
        reason: String,
    },
    /// Answer to this user's authorization request.
    AuthorizationReplied {
        /// Who.
        uin: u32,
        /// Granted or denied.
        granted: bool,
        /// Their message.
        reason: String,
    },
    /// Someone added this user.
    AddedBy {
        /// Who.
        uin: u32,
    },
    /// Someone warned this user.
    Warned {
        /// New level.
        level: u16,
    },
    /// The server throttles this client.
    RateLimited,
    /// The connection ended.
    Disconnected {
        /// Why.
        reason: DisconnectReason,
    },
    /// Events were not read in time; the oldest `count` were dropped.
    /// Reload the state you keep.
    EventsDropped {
        /// How many were lost.
        count: u64,
    },
    /// Reconnecting after `delay_ms`.
    Reconnecting {
        /// Attempt number.
        attempt: u32,
        /// Delay in milliseconds.
        delay_ms: u64,
    },
}

impl SdkEvent {
    fn from_sdk(event: sdk::Event) -> Option<Self> {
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
            E::MessageReceived(m) => Self::MessageReceived { message: m.into() },
            E::MessageAcked { to, id } => Self::MessageAcked { to: to.get(), id },
            E::StatusRequested { uin, what } => Self::StatusRequested {
                uin: uin.get(),
                what: match what {
                    sdk::StatusRequest::XStatus => StatusRequest::XStatus,
                    // `AwayMessage` and kinds added later
                    _ => StatusRequest::AwayMessage,
                },
            },
            E::CustomReceived {
                from,
                capability,
                payload,
                id,
            } => Self::CustomReceived {
                from: from.get(),
                capability: capability.to_vec(),
                payload,
                id,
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
            E::Disconnected { reason } => Self::Disconnected {
                reason: reason.into(),
            },
            E::EventsDropped { count } => Self::EventsDropped { count },
            E::Reconnecting { attempt, delay } => Self::Reconnecting {
                attempt,
                delay_ms: u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
            },
            _ => return None,
        })
    }
}

fn unix_secs(t: std::time::SystemTime) -> Option<u64> {
    t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

// ---- client ------------------------------------------------------------------

/// Receives events. Called on a background thread: hop to the UI thread
/// before touching views.
#[uniffi::export(with_foreign)]
pub trait EventListener: Send + Sync {
    /// One event.
    fn on_event(&self, event: SdkEvent);
}

/// Result of [`JimmClient::add_contact`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AddContactResult {
    /// Added.
    Added,
    /// Added as "awaiting authorization"; a request was sent.
    AuthorizationRequested,
}

/// A connected account.
#[derive(uniffi::Object)]
pub struct JimmClient {
    inner: sdk::Client,
}

#[uniffi::export(async_runtime = "tokio")]
impl JimmClient {
    /// Signs on and starts delivering events to `listener`.
    #[uniffi::constructor]
    pub async fn connect(
        options: ConnectOptions,
        listener: Arc<dyn EventListener>,
    ) -> Result<Arc<Self>> {
        if options.request_timeout_ms < 100 {
            return Err(SdkError::InvalidArgument {
                message: "request_timeout_ms must be at least 100".into(),
            });
        }
        let mut config = sdk::Config::new(options.host, options.port)
            .with_tls(options.tls)
            .with_request_timeout(Duration::from_millis(options.request_timeout_ms))
            .with_offline_messages(options.fetch_offline_messages)
            .with_password_change_without_tls(options.allow_password_change_without_tls)
            .with_legacy_charset(match options.legacy_charset.unwrap_or_default() {
                LegacyCharset::Windows1251 => sdk::LegacyCharset::Windows1251,
                LegacyCharset::Latin1 => sdk::LegacyCharset::Latin1,
            });
        if let Some(status) = options.initial_status {
            config = config.with_initial_status(status.into());
        }
        if let Some(name) = options.client_name {
            config = config.with_client(sdk::ClientIdentity {
                name,
                ..sdk::ClientIdentity::default()
            });
        }
        if let Some(key) = options.client_profile {
            let preset =
                sdk::KnownClient::from_key(&key).ok_or_else(|| SdkError::InvalidArgument {
                    message: format!("unknown client_profile {key:?}"),
                })?;
            config = config.with_profile(preset.profile());
        }
        if options.capabilities.len() > sdk::MAX_OWN_CAPABILITIES {
            return Err(SdkError::InvalidArgument {
                message: "too many capabilities: at most 16".to_owned(),
            });
        }
        for capability in options.capabilities {
            let capability: [u8; 16] =
                capability
                    .try_into()
                    .map_err(|_| SdkError::InvalidArgument {
                        message: "a capability must be 16 bytes".to_owned(),
                    })?;
            config.profile.capabilities.push(capability);
        }
        config = config
            .with_status_text(options.status_text)
            .with_x_status(options.x_status.map(x_status).transpose()?)
            .with_away_message(options.away_message)
            .with_x_status_text(options.x_status_title, options.x_status_description);
        if let Some(cache) = options.roster_cache {
            config = config.with_roster_cache(&cache);
        }
        if !options.auto_reconnect {
            config = config.with_reconnect(sdk::ReconnectPolicy::disabled());
        }

        let credentials = sdk::Credentials::new(uin(options.uin)?, options.password);
        let (inner, mut events) = sdk::Client::connect(config, credentials).await?;
        // The listener is foreign code: it may be slow or throw. Its own
        // thread keeps it off the runtime, so it cannot stall the network.
        let spawned = std::thread::Builder::new()
            .name("jimm-oscar-events".into())
            .spawn(move || {
                while let Some(event) = events.blocking_recv() {
                    if let Some(event) = SdkEvent::from_sdk(event) {
                        // a failing listener loses this event, not the rest
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            listener.on_event(event);
                        }));
                    }
                }
            });
        if let Err(e) = spawned {
            let _ = inner.disconnect().await;
            return Err(SdkError::Network {
                message: format!("cannot start the event thread: {e}"),
            });
        }
        Ok(Arc::new(Self { inner }))
    }

    /// Own UIN.
    pub fn uin(&self) -> u32 {
        self.inner.uin().get()
    }

    /// Bytes sent and received since connect, over every connection and
    /// reconnect; TLS counted as it goes over the network.
    pub fn traffic(&self) -> Traffic {
        let t = self.inner.traffic();
        Traffic {
            bytes_sent: t.bytes_sent,
            bytes_received: t.bytes_received,
        }
    }

    /// Signs off.
    pub async fn disconnect(&self) -> Result<()> {
        Ok(self.inner.disconnect().await?)
    }

    /// Changes own status.
    pub async fn set_status(&self, status: OnlineStatus) -> Result<()> {
        Ok(self.inner.set_status(status.into()).await?)
    }

    /// Sets the status text; empty clears it. At most 251 bytes of UTF-8.
    pub async fn set_status_text(&self, text: String) -> Result<()> {
        Ok(self.inner.set_status_text(text).await?)
    }

    /// Sets the extended status (mood) by id, 0 to 35; `None` clears it.
    pub async fn set_x_status(&self, id: Option<u8>) -> Result<()> {
        let x = id.map(x_status).transpose()?;
        Ok(self.inner.set_x_status(x).await?)
    }

    /// Sets the away message others get while this user is away; empty
    /// clears it. At most 1024 bytes of UTF-8.
    pub async fn set_away_message(&self, text: String) -> Result<()> {
        Ok(self.inner.set_away_message(text).await?)
    }

    /// Sets the x-status title (at most 128 bytes) and description (at most
    /// 1024 bytes), given to clients that ask while an x-status is set.
    pub async fn set_x_status_text(&self, title: String, description: String) -> Result<()> {
        Ok(self.inner.set_x_status_text(title, description).await?)
    }

    /// Asks for a contact's away message; `None` if there is none or no
    /// answer came.
    pub async fn fetch_away_message(&self, uin: u32) -> Result<Option<String>> {
        Ok(self.inner.fetch_away_message(self::uin(uin)?).await?)
    }

    /// Asks a contact's client for its x-status title and description.
    pub async fn fetch_x_status_text(&self, uin: u32) -> Result<Option<XStatusText>> {
        let text = self.inner.fetch_x_status_text(self::uin(uin)?).await?;
        Ok(text.map(|t| XStatusText {
            title: t.title,
            description: t.description,
        }))
    }

    /// The contact list as bytes to keep for the next run; pass them as
    /// [`ConnectOptions::roster_cache`].
    pub async fn roster_cache(&self) -> Result<Vec<u8>> {
        Ok(self.inner.roster().await?.to_cache())
    }

    /// Reports idle time; 0 clears it.
    pub async fn set_idle(&self, seconds: u64) -> Result<()> {
        Ok(self.inner.set_idle(Duration::from_secs(seconds)).await?)
    }

    /// Reports the presence of users who are not contacts until the
    /// connection ends; call it again after a reconnect.
    pub async fn watch_presence(&self, uins: Vec<u32>) -> Result<()> {
        let uins = uins.into_iter().map(uin).collect::<Result<Vec<_>>>()?;
        Ok(self.inner.watch_presence(&uins).await?)
    }

    /// Sends a text message. Returns its id (the OSCAR cookie), which the
    /// recipient sees as `MessageInfo.id`.
    pub async fn send_message(&self, to: u32, text: String) -> Result<u64> {
        Ok(self.inner.send_message(uin(to)?, text).await?)
    }

    /// Sends a typing notification.
    pub async fn set_typing(&self, to: u32, state: TypingState) -> Result<()> {
        Ok(self.inner.set_typing(uin(to)?, state.into()).await?)
    }

    /// The contact list with presence.
    pub async fn roster(&self) -> Result<RosterInfo> {
        Ok((&self.inner.roster().await?).into())
    }

    /// Adds a contact; requests authorization if needed.
    pub async fn add_contact(
        &self,
        uin_value: u32,
        group_id: u16,
        alias: Option<String>,
        auth_message: String,
    ) -> Result<AddContactResult> {
        let outcome = self
            .inner
            .add_contact(uin(uin_value)?, group_id, alias.as_deref(), &auth_message)
            .await?;
        Ok(match outcome {
            sdk::AddContactOutcome::Added => AddContactResult::Added,
            sdk::AddContactOutcome::AuthorizationRequested => {
                AddContactResult::AuthorizationRequested
            }
        })
    }

    /// Removes a contact.
    pub async fn remove_contact(&self, uin_value: u32) -> Result<()> {
        Ok(self.inner.remove_contact(uin(uin_value)?).await?)
    }

    /// Sets or clears an alias.
    pub async fn rename_contact(&self, uin_value: u32, alias: Option<String>) -> Result<()> {
        Ok(self
            .inner
            .rename_contact(uin(uin_value)?, alias.as_deref())
            .await?)
    }

    /// Moves a contact to another group.
    pub async fn move_contact(&self, uin_value: u32, group_id: u16) -> Result<()> {
        Ok(self.inner.move_contact(uin(uin_value)?, group_id).await?)
    }

    /// Creates a group; returns its id.
    pub async fn add_group(&self, name: String) -> Result<u16> {
        Ok(self.inner.add_group(&name).await?)
    }

    /// Renames a group.
    pub async fn rename_group(&self, id: u16, name: String) -> Result<()> {
        Ok(self.inner.rename_group(id, &name).await?)
    }

    /// Deletes an empty group.
    pub async fn remove_group(&self, id: u16) -> Result<()> {
        Ok(self.inner.remove_group(id).await?)
    }

    /// Asks for authorization.
    pub async fn request_authorization(&self, uin_value: u32, message: String) -> Result<()> {
        Ok(self
            .inner
            .request_authorization(uin(uin_value)?, &message)
            .await?)
    }

    /// Answers an authorization request.
    pub async fn respond_authorization(
        &self,
        uin_value: u32,
        grant: bool,
        message: String,
    ) -> Result<()> {
        Ok(self
            .inner
            .respond_authorization(uin(uin_value)?, grant, &message)
            .await?)
    }

    /// Removes this user from someone's contact list.
    pub async fn remove_self_from(&self, uin_value: u32) -> Result<()> {
        Ok(self.inner.remove_self_from(uin(uin_value)?).await?)
    }

    /// Adds a user to a privacy list.
    pub async fn add_to_list(&self, list: PrivacyList, uin_value: u32) -> Result<()> {
        Ok(self.inner.add_to_list(list.into(), uin(uin_value)?).await?)
    }

    /// Removes a user from a privacy list.
    pub async fn remove_from_list(&self, list: PrivacyList, uin_value: u32) -> Result<()> {
        Ok(self
            .inner
            .remove_from_list(list.into(), uin(uin_value)?)
            .await?)
    }

    /// Sets the privacy mode.
    pub async fn set_privacy_mode(&self, mode: PrivacyMode) -> Result<()> {
        Ok(self.inner.set_privacy_mode(mode.into()).await?)
    }

    /// Sets whether others need authorization to add this user.
    pub async fn set_auth_required(&self, auth_required: bool, web_aware: bool) -> Result<()> {
        Ok(self
            .inner
            .set_auth_required(auth_required, web_aware)
            .await?)
    }

    /// Finds a user by UIN.
    pub async fn search_by_uin(&self, uin_value: u32) -> Result<Vec<SearchResult>> {
        self.search(sdk::SearchQuery::Uin(uin(uin_value)?)).await
    }

    /// Finds users by e-mail.
    pub async fn search_by_email(&self, email: String) -> Result<Vec<SearchResult>> {
        self.search(sdk::SearchQuery::Email(email)).await
    }

    /// Finds users by name; empty strings are ignored.
    pub async fn search_by_name(
        &self,
        first_name: String,
        last_name: String,
        nickname: String,
    ) -> Result<Vec<SearchResult>> {
        self.search(sdk::SearchQuery::Name {
            first_name,
            last_name,
            nickname,
        })
        .await
    }

    /// Searches by several criteria at once, as jimmapp does; at least one
    /// must be set, or `everyone`.
    pub async fn search_white_pages(&self, query: WhitePagesQuery) -> Result<Vec<SearchResult>> {
        let uin = query.uin.map(uin).transpose()?.map(sdk::Uin::get);
        self.search(sdk::SearchQuery::WhitePages(sdk::WhitePagesQuery {
            uin,
            nickname: query.nickname,
            first_name: query.first_name,
            last_name: query.last_name,
            email: query.email,
            city: query.city,
            keyword: query.keyword,
            online_only: query.online_only,
            everyone: query.everyone,
        }))
        .await
    }

    /// A user's profile.
    pub async fn profile(&self, uin_value: u32) -> Result<Profile> {
        let p = self.inner.full_profile(uin(uin_value)?).await?;
        Ok(Profile {
            basic: p.basic.into(),
            age: p.more.age,
            gender: p.more.gender,
            homepage: p.more.homepage,
            birth_year: p.more.birth_date.0,
            birth_month: p.more.birth_date.1,
            birth_day: p.more.birth_date.2,
            company: p.work.company,
            position: p.work.position,
            notes: p.notes,
        })
    }

    /// Updates the basic section of own profile.
    pub async fn update_basic_profile(&self, profile: BasicProfile) -> Result<()> {
        Ok(self.inner.update_basic_info(profile.into()).await?)
    }

    /// Updates own "about me".
    pub async fn update_notes(&self, notes: String) -> Result<()> {
        Ok(self.inner.update_notes(&notes).await?)
    }

    /// Changes the password.
    pub async fn change_password(&self, new_password: String) -> Result<()> {
        Ok(self.inner.change_password(&new_password).await?)
    }

    /// Uploads and sets the avatar (JPEG/GIF/PNG, up to 64 KiB).
    pub async fn set_avatar(&self, image: Vec<u8>) -> Result<AvatarRef> {
        Ok(self.inner.set_avatar(image).await?.into())
    }

    /// Sends the application's own data under a 16-byte `capability` (for
    /// example the bytes of `"JimmVoiceCalls01"`); the recipient gets
    /// `CustomReceived`. Returns the message id. Fails if the recipient is
    /// offline, the payload is over 8000 bytes or `capability` is not 16
    /// bytes.
    pub async fn send_custom(&self, to: u32, capability: Vec<u8>, payload: Vec<u8>) -> Result<u64> {
        let capability: [u8; 16] = capability
            .try_into()
            .map_err(|_| sdk::Error::InvalidArgument("capability must be 16 bytes"))?;
        Ok(self
            .inner
            .send_custom(uin(to)?, capability, payload)
            .await?)
    }

    /// Removes the avatar: contacts stop seeing it.
    pub async fn clear_avatar(&self) -> Result<()> {
        Ok(self.inner.clear_avatar().await?)
    }

    /// Downloads an avatar a contact advertises.
    pub async fn fetch_avatar(&self, uin_value: u32, avatar: AvatarRef) -> Result<Vec<u8>> {
        Ok(self
            .inner
            .fetch_avatar(uin(uin_value)?, &avatar.into())
            .await?)
    }
}

impl JimmClient {
    async fn search(&self, query: sdk::SearchQuery) -> Result<Vec<SearchResult>> {
        Ok(self
            .inner
            .search(query)
            .await?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}
