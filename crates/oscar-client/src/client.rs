//! The public handle.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use oscar_proto::Status;
use oscar_proto::consts::{bart as bart_c, icq as icq_c};
use oscar_proto::identity::XStatus;
use oscar_proto::messages::bart::DownloadQuery;
use oscar_proto::messages::buddy::AddBuddies;
use oscar_proto::messages::feedbag::{
    PreAuthorize, RemoveMe, RequestAuthorization, RespondAuthorization,
};
use oscar_proto::messages::icbm::{SendMessage, Typing, TypingState};
use oscar_proto::messages::icq::{self, ReplyKind};
use oscar_proto::messages::oservice::IdleNotification;
use oscar_proto::messages::relay::XStatusText;
use oscar_proto::messages::relay::{self, CustomRequest};
use tokio::sync::{mpsc, oneshot};

/// Longest message [`Client::send_message`] sends, in bytes as encoded on
/// the wire: ASCII takes one byte a character, anything else is UTF-16
/// (two bytes, four for emoji). The SDK announces the same limit for
/// messages it receives.
pub const MAX_MESSAGE_BYTES: usize = 8000;

/// Largest payload [`Client::send_custom`] sends. A message has to fit in
/// one FLAP frame, and other clients and servers expect no more than a text
/// message carries; split larger data yourself.
pub const MAX_CUSTOM_BYTES: usize = 8000;

/// Most capabilities of its own an application may announce on top of its
/// client profile (the `capabilities` connect option of the C library and
/// the wrappers). Clients send a few dozen at most; more only bloats every
/// presence update.
pub const MAX_OWN_CAPABILITIES: usize = 16;

/// Longest status text, in bytes of UTF-8. The server keeps no more.
pub const MAX_STATUS_TEXT_BYTES: usize = oscar_proto::consts::bart::MAX_STATUS_TEXT;

/// Longest away message, in bytes of UTF-8.
pub const MAX_AWAY_MESSAGE_BYTES: usize = 1024;

/// Longest x-status title, in bytes of UTF-8.
pub const MAX_X_STATUS_TITLE_BYTES: usize = 128;

/// Longest x-status description, in bytes of UTF-8.
pub const MAX_X_STATUS_DESCRIPTION_BYTES: usize = 1024;

use crate::config::{Config, Credentials};
use crate::domain::{
    AvatarId, BasicInfo, FullProfile, ListKind, MoreInfo, PrivacyMode, Roster, SearchHit,
    SearchQuery, ShortInfo, Uin, WorkInfo,
};
use crate::error::{Error, Result};
use crate::event::Events;
use crate::session::command::{Command, FeedbagOp, FeedbagOutcome, Outbound, Reply};
use crate::session::{self, supervisor_lock};

/// Result of [`Client::add_contact`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddContactOutcome {
    /// The contact was added and needs no authorization.
    Added,
    /// The contact was added as "awaiting authorization" and a request was
    /// sent. Their presence stays hidden until they grant it; watch for
    /// [`crate::Event::AuthorizationReplied`].
    AuthorizationRequested,
}

/// A connected ICQ account.
///
/// `Client` is a cheap handle: clone it freely and use it from any task. All
/// methods are `async` and return once the server confirmed the action, or
/// with an [`Error`]. Server-initiated changes arrive as
/// [`crate::Event`]s on the [`Events`] stream returned by [`Client::connect`].
///
/// The connection closes when [`Client::disconnect`] is called or the last
/// handle is dropped.
#[derive(Clone, Debug)]
pub struct Client {
    commands: mpsc::Sender<Command>,
    credentials: Arc<Mutex<Credentials>>,
    uin: Uin,
    timeout: Duration,
    legacy: oscar_proto::LegacyCharset,
    password_change_allowed: bool,
    traffic: Arc<crate::transport::Traffic>,
}

/// Bytes a client sent and received, see [`Client::traffic`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Traffic {
    /// Bytes sent.
    pub bytes_sent: u64,
    /// Bytes received.
    pub bytes_received: u64,
}

impl Client {
    /// Signs on and returns the client with its event stream.
    ///
    /// Fails if the server is unreachable or refuses the password; after this
    /// returns, network failures are handled by reconnecting in the
    /// background (see [`crate::ReconnectPolicy`]).
    pub async fn connect(mut config: Config, credentials: Credentials) -> Result<(Self, Events)> {
        // a config cloned for another client must not share its counters
        config.traffic = Arc::default();
        let traffic = Arc::clone(&config.traffic);
        let (command_tx, command_rx) = mpsc::channel(256);
        let (event_tx, events) = crate::event::queue(crate::event::EVENT_QUEUE_LIMIT);
        let uin = credentials.uin;
        let timeout = config.request_timeout;
        let legacy = config.legacy_charset;
        let password_change_allowed = config.tls || config.allow_password_change_without_tls;
        let credentials = Arc::new(Mutex::new(credentials));
        session::spawn(
            Arc::new(config),
            Arc::clone(&credentials),
            command_rx,
            event_tx,
        )
        .await?;
        let client = Self {
            commands: command_tx,
            credentials,
            uin,
            timeout,
            legacy,
            password_change_allowed,
            traffic,
        };
        Ok((client, events))
    }

    /// Own UIN.
    pub const fn uin(&self) -> Uin {
        self.uin
    }

    /// Bytes this client sent and received since [`Client::connect`], over
    /// every connection: the login server, the main connection and each
    /// reconnect. TLS is counted as it goes over the network; TCP/IP
    /// headers are not. Storing and showing the numbers is up to the app:
    /// for a per-session figure, subtract the value read at sign-on.
    pub fn traffic(&self) -> Traffic {
        let (bytes_sent, bytes_received) = self.traffic.get();
        Traffic {
            bytes_sent,
            bytes_received,
        }
    }

    /// Sends a command and waits for its result.
    async fn call<T>(&self, make: impl FnOnce(Reply<T>) -> Command) -> Result<T> {
        let (tx, rx) = oneshot::channel();
        // the queue fills up only if the session is stuck; do not wait for
        // it longer than for the answer itself
        match tokio::time::timeout(self.timeout, self.commands.send(make(tx))).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return Err(Error::Closed),
            Err(_) => return Err(Error::Timeout),
        }
        match tokio::time::timeout(self.timeout, rx).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(Error::Closed),
            Err(_) => Err(Error::Timeout),
        }
    }

    async fn send<M: oscar_proto::messages::Outgoing>(&self, message: &M) -> Result<()> {
        let out = Outbound::new(message);
        self.call(|r| Command::Send(out, r)).await
    }

    async fn feedbag(&self, op: FeedbagOp) -> Result<FeedbagOutcome> {
        self.call(|r| Command::Feedbag(op, r)).await
    }

    async fn feedbag_applied(&self, op: FeedbagOp) -> Result<()> {
        match self.feedbag(op).await? {
            FeedbagOutcome::Applied { .. } => Ok(()),
            FeedbagOutcome::AuthorizationRequired => Err(Error::FeedbagRejected(
                oscar_proto::consts::feedbag::STATUS_AUTH_REQUIRED,
            )),
        }
    }

    async fn icq(&self, request: icq::Request) -> Result<Vec<ReplyKind>> {
        self.call(|r| Command::Icq(Box::new(request), r)).await
    }

    // ---- session ----------------------------------------------------------

    /// Signs off. Pending requests fail with [`Error::NotConnected`].
    pub async fn disconnect(&self) -> Result<()> {
        match self.call(Command::Disconnect).await {
            Err(Error::Closed) | Ok(()) => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Changes own status.
    pub async fn set_status(&self, status: Status) -> Result<()> {
        self.call(|r| Command::SetStatus(status, r)).await
    }

    /// Sets the status text others see next to the status; an empty text
    /// clears it. It survives reconnects.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidArgument`] if the text is longer than
    /// [`MAX_STATUS_TEXT_BYTES`] bytes of UTF-8.
    pub async fn set_status_text(&self, text: impl Into<String>) -> Result<()> {
        let text = text.into();
        if text.len() > MAX_STATUS_TEXT_BYTES {
            return Err(Error::InvalidArgument("status text is too long"));
        }
        self.call(|r| Command::SetStatusText(text, r)).await
    }

    /// Sets the extended status (mood icon); `None` clears it. It survives
    /// reconnects.
    pub async fn set_x_status(&self, x_status: Option<XStatus>) -> Result<()> {
        self.call(|r| Command::SetXStatus(x_status, r)).await
    }

    /// Sets the away message: the text others get when they ask while this
    /// user is away, not available, occupied or in do-not-disturb mode.
    /// Empty clears it. It survives reconnects.
    ///
    /// The server keeps it for AIM-style queries; old ICQ clients ask this
    /// client directly, and the SDK answers them.
    ///
    /// # Errors
    /// [`Error::InvalidArgument`] if longer than [`MAX_AWAY_MESSAGE_BYTES`].
    pub async fn set_away_message(&self, text: impl Into<String>) -> Result<()> {
        let text = text.into();
        if text.len() > MAX_AWAY_MESSAGE_BYTES {
            return Err(Error::InvalidArgument("away message is too long"));
        }
        self.call(|r| Command::SetAwayMessage(text, r)).await
    }

    /// Sets the x-status title and description that other clients get when
    /// they ask (QIP, Miranda and ICQ 5 show them under the mood icon). They
    /// are given only while an x-status is set ([`Self::set_x_status`]).
    ///
    /// # Errors
    /// [`Error::InvalidArgument`] if the title is longer than
    /// [`MAX_X_STATUS_TITLE_BYTES`] or the description than
    /// [`MAX_X_STATUS_DESCRIPTION_BYTES`].
    pub async fn set_x_status_text(
        &self,
        title: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<()> {
        let text = XStatusText {
            title: title.into(),
            description: description.into(),
        };
        if text.title.len() > MAX_X_STATUS_TITLE_BYTES {
            return Err(Error::InvalidArgument("x-status title is too long"));
        }
        if text.description.len() > MAX_X_STATUS_DESCRIPTION_BYTES {
            return Err(Error::InvalidArgument("x-status description is too long"));
        }
        self.call(|r| Command::SetXStatusText(text, r)).await
    }

    /// Asks for `uin`'s away message: first the server, then, for an ICQ
    /// client that keeps it to itself, that client. `None` if there is
    /// none, the user is offline, or their client did not answer within a
    /// few seconds.
    pub async fn fetch_away_message(&self, uin: Uin) -> Result<Option<String>> {
        self.call(|r| Command::FetchAwayMessage(uin, r)).await
    }

    /// Asks `uin`'s client for its x-status title and description. `None`
    /// if it has none, is offline or did not answer within a few seconds.
    pub async fn fetch_x_status_text(&self, uin: Uin) -> Result<Option<XStatusText>> {
        self.call(|r| Command::FetchXStatusText(uin, r)).await
    }

    /// Reports how long the user has been inactive; `Duration::ZERO` clears it.
    pub async fn set_idle(&self, idle: Duration) -> Result<()> {
        let seconds = u32::try_from(idle.as_secs()).unwrap_or(u32::MAX);
        self.send(&IdleNotification { seconds }).await
    }

    /// Reports the presence of users who are not contacts, as
    /// [`crate::Event::PresenceChanged`]: at once for those online, then on
    /// every change. The contact list does not change and the users are not
    /// told.
    ///
    /// Lasts until the connection ends: after a reconnect call it again on
    /// [`crate::Event::Connected`]. The server ignores users who require
    /// authorization and have not granted it. An invisible user is reported
    /// only as [`Presence::Offline`](crate::Presence::Offline) when they leave.
    pub async fn watch_presence(&self, uins: &[Uin]) -> Result<()> {
        // about 1 KB each: well under the size limit of one packet
        for part in uins.chunks(100) {
            self.send(&AddBuddies {
                screen_names: part.iter().map(ToString::to_string).collect(),
            })
            .await?;
        }
        Ok(())
    }

    // ---- messages ---------------------------------------------------------

    /// Sends a text message. If the recipient is offline the server stores
    /// it. Returns when the server accepted it, with the message's id: its
    /// OSCAR cookie, which the recipient sees as [`Message::id`](crate::Message::id). The SDK
    /// gives it no meaning of its own; use it to tie your own data to the
    /// message (read receipts, edits, deletes).
    ///
    /// Fails with [`Error::InvalidArgument`] for an empty text or one over
    /// [`MAX_MESSAGE_BYTES`]: about 8000 ASCII characters or 4000 Cyrillic.
    pub async fn send_message(&self, to: Uin, text: impl Into<String>) -> Result<u64> {
        let text = text.into();
        if text.is_empty() {
            return Err(Error::InvalidArgument("message is empty"));
        }
        if oscar_proto::charset::encode_message(&text).1.len() > MAX_MESSAGE_BYTES {
            return Err(Error::InvalidArgument(
                "message too long: over 8000 bytes when encoded",
            ));
        }
        let cookie = rand::random();
        let message = SendMessage {
            cookie,
            to: to.to_string(),
            text,
            store_offline: true,
        };
        self.call(|r| Command::SendMessage(message, r)).await?;
        Ok(cookie)
    }

    /// Sends the application's own data to `to`: a call signal, a read
    /// receipt, anything the application defines. It goes in a channel 2
    /// (rendezvous) message under `capability`, a 16-byte tag of the
    /// application's choosing such as `*b"JimmVoiceCalls01"`, with `payload`
    /// in TLV `0x2711`: the form jimmapp uses, byte for byte. The recipient
    /// gets [`Event::CustomReceived`](crate::Event::CustomReceived). The SDK
    /// gives the data no meaning and does not split it.
    ///
    /// Returns the message's id (its cookie) once the server has accepted
    /// it. The server does not store such messages: if `to` is offline it
    /// fails with [`Error::Server`]. Announce `capability` in
    /// [`ClientProfile::capabilities`](crate::ClientProfile) so others can
    /// see that this client understands it.
    ///
    /// Fails with [`Error::InvalidArgument`] for a payload over
    /// [`MAX_CUSTOM_BYTES`] or a capability the SDK itself uses (ICQ server
    /// relay, Xtraz).
    pub async fn send_custom(
        &self,
        to: Uin,
        capability: [u8; 16],
        payload: Vec<u8>,
    ) -> Result<u64> {
        if payload.len() > MAX_CUSTOM_BYTES {
            return Err(Error::InvalidArgument(
                "custom payload too long: over 8000 bytes",
            ));
        }
        if relay::is_reserved(&capability) {
            return Err(Error::InvalidArgument(
                "capability is used by the SDK itself",
            ));
        }
        let cookie = rand::random();
        let request = CustomRequest {
            cookie,
            to: to.to_string(),
            capability,
            payload,
        };
        self.call(|r| Command::SendCustom(request, r)).await?;
        Ok(cookie)
    }

    /// Tells `to` that this user is typing, paused, or stopped.
    pub async fn set_typing(&self, to: Uin, state: TypingState) -> Result<()> {
        self.send(&Typing {
            screen_name: to.to_string(),
            state,
        })
        .await
    }

    // ---- contact list -----------------------------------------------------

    /// A snapshot of the contact list with current presence.
    pub async fn roster(&self) -> Result<Roster> {
        self.call(Command::Roster).await
    }

    /// Adds a contact to a group.
    ///
    /// If the contact requires authorization, the SDK adds them as "awaiting
    /// authorization" and sends `auth_message` with the request.
    pub async fn add_contact(
        &self,
        uin: Uin,
        group_id: u16,
        alias: Option<&str>,
        auth_message: &str,
    ) -> Result<AddContactOutcome> {
        let op = |pending| FeedbagOp::AddContact {
            uin,
            group_id,
            alias: alias.map(str::to_owned),
            pending,
        };
        match self.feedbag(op(false)).await? {
            FeedbagOutcome::Applied { .. } => Ok(AddContactOutcome::Added),
            FeedbagOutcome::AuthorizationRequired => {
                self.feedbag_applied(op(true)).await?;
                self.request_authorization(uin, auth_message).await?;
                Ok(AddContactOutcome::AuthorizationRequested)
            }
        }
    }

    /// Removes a contact.
    pub async fn remove_contact(&self, uin: Uin) -> Result<()> {
        self.feedbag_applied(FeedbagOp::RemoveContact(uin)).await
    }

    /// Sets or clears (`None`) a contact's alias.
    pub async fn rename_contact(&self, uin: Uin, alias: Option<&str>) -> Result<()> {
        self.feedbag_applied(FeedbagOp::RenameContact {
            uin,
            alias: alias.map(str::to_owned),
        })
        .await
    }

    /// Moves a contact to another group.
    pub async fn move_contact(&self, uin: Uin, group_id: u16) -> Result<()> {
        self.feedbag_applied(FeedbagOp::MoveContact { uin, group_id })
            .await
    }

    /// Creates a group and returns its id.
    pub async fn add_group(&self, name: &str) -> Result<u16> {
        match self.feedbag(FeedbagOp::AddGroup(name.to_owned())).await? {
            FeedbagOutcome::Applied {
                new_group_id: Some(id),
            } => Ok(id),
            _ => Err(Error::Rejected),
        }
    }

    /// Renames a group.
    pub async fn rename_group(&self, id: u16, name: &str) -> Result<()> {
        self.feedbag_applied(FeedbagOp::RenameGroup {
            id,
            name: name.to_owned(),
        })
        .await
    }

    /// Deletes an empty group.
    pub async fn remove_group(&self, id: u16) -> Result<()> {
        self.feedbag_applied(FeedbagOp::RemoveGroup(id)).await
    }

    // ---- authorization ----------------------------------------------------

    /// Asks `uin` to authorize this user.
    pub async fn request_authorization(&self, uin: Uin, message: &str) -> Result<()> {
        self.send(&RequestAuthorization {
            screen_name: uin.to_string(),
            reason: message.to_owned(),
        })
        .await
    }

    /// Answers an [`crate::Event::AuthorizationRequested`].
    pub async fn respond_authorization(&self, uin: Uin, grant: bool, message: &str) -> Result<()> {
        self.send(&RespondAuthorization {
            screen_name: uin.to_string(),
            granted: grant,
            reason: message.to_owned(),
        })
        .await
    }

    /// Authorizes `uin` before they ask.
    pub async fn pre_authorize(&self, uin: Uin) -> Result<()> {
        self.send(&PreAuthorize {
            screen_name: uin.to_string(),
            message: String::new(),
        })
        .await
    }

    /// Removes this user from `uin`'s contact list.
    pub async fn remove_self_from(&self, uin: Uin) -> Result<()> {
        self.send(&RemoveMe {
            screen_name: uin.to_string(),
        })
        .await
    }

    // ---- privacy ----------------------------------------------------------

    /// Adds `uin` to a privacy list.
    pub async fn add_to_list(&self, list: ListKind, uin: Uin) -> Result<()> {
        self.feedbag_applied(FeedbagOp::AddToList(list, uin)).await
    }

    /// Removes `uin` from a privacy list.
    pub async fn remove_from_list(&self, list: ListKind, uin: Uin) -> Result<()> {
        self.feedbag_applied(FeedbagOp::RemoveFromList(list, uin))
            .await
    }

    /// Drops all messages from `uin`.
    pub async fn ignore(&self, uin: Uin) -> Result<()> {
        self.add_to_list(ListKind::Ignore, uin).await
    }

    /// Accepts messages from `uin` again.
    pub async fn unignore(&self, uin: Uin) -> Result<()> {
        self.remove_from_list(ListKind::Ignore, uin).await
    }

    /// Sets who may see this user and send messages.
    pub async fn set_privacy_mode(&self, mode: PrivacyMode) -> Result<()> {
        self.feedbag_applied(FeedbagOp::SetPrivacy(mode)).await
    }

    /// Sets whether others need authorization to add this user, and whether
    /// the status is shown on the web.
    pub async fn set_auth_required(&self, auth_required: bool, web_aware: bool) -> Result<()> {
        let replies = self
            .icq(icq::Request::SetPermissions {
                auth_required,
                web_aware,
            })
            .await?;
        expect_ack(&replies, icq_c::META_REPLY_SET_PERMISSIONS)
    }

    // ---- directory and profile --------------------------------------------

    /// Searches the user directory.
    pub async fn search(&self, query: SearchQuery) -> Result<Vec<SearchHit>> {
        let request = match query {
            SearchQuery::Uin(uin) => icq::Request::SearchByUin { uin: uin.get() },
            SearchQuery::Email(email) => icq::Request::SearchByEmail { email },
            SearchQuery::Name {
                first_name,
                last_name,
                nickname,
            } => {
                if first_name.is_empty() && last_name.is_empty() && nickname.is_empty() {
                    return Err(Error::InvalidArgument("search needs at least one name"));
                }
                icq::Request::SearchByName {
                    first_name,
                    last_name,
                    nickname,
                }
            }
            SearchQuery::WhitePages(query) => {
                if query.is_empty() {
                    return Err(Error::InvalidArgument(
                        "search needs at least one criterion or everyone",
                    ));
                }
                icq::Request::SearchWhitePages(query)
            }
        };
        let legacy = self.legacy;
        let mut hits = Vec::new();
        for reply in self.icq(request).await? {
            if let ReplyKind::Meta {
                subtype,
                status,
                data,
            } = reply
            {
                if subtype != icq_c::META_REPLY_USER_FOUND
                    && subtype != icq_c::META_REPLY_LAST_USER_FOUND
                {
                    continue;
                }
                match status {
                    icq_c::STATUS_OK => hits.extend(icq::SearchHit::decode(&data, legacy)?),
                    icq_c::STATUS_FAIL => {}
                    _ => return Err(Error::Rejected),
                }
            }
        }
        Ok(hits)
    }

    /// Nickname, names, e-mail and gender of `uin`.
    pub async fn short_info(&self, uin: Uin) -> Result<ShortInfo> {
        let legacy = self.legacy;
        let replies = self.icq(icq::Request::ShortInfo { uin: uin.get() }).await?;
        let data = find_meta(&replies, icq_c::META_REPLY_SHORT_INFO)?;
        Ok(ShortInfo::decode(data, legacy)?)
    }

    /// Every profile section of `uin`.
    pub async fn full_profile(&self, uin: Uin) -> Result<FullProfile> {
        let legacy = self.legacy;
        let replies = self.icq(icq::Request::FullInfo { uin: uin.get() }).await?;
        let mut profile = FullProfile::default();
        let mut found = false;
        for reply in &replies {
            let ReplyKind::Meta {
                subtype,
                status,
                data,
            } = reply
            else {
                continue;
            };
            if *status != icq_c::STATUS_OK {
                continue;
            }
            match *subtype {
                icq_c::META_REPLY_BASIC_INFO => {
                    profile.basic = BasicInfo::decode(data, legacy)?;
                    found = true;
                }
                icq_c::META_REPLY_MORE_INFO => profile.more = MoreInfo::decode(data, legacy)?,
                icq_c::META_REPLY_WORK_INFO => profile.work = WorkInfo::decode(data, legacy)?,
                icq_c::META_REPLY_NOTES => profile.notes = icq::decode_notes(data, legacy)?,
                _ => {}
            }
        }
        if found {
            Ok(profile)
        } else {
            Err(Error::NotFound("user"))
        }
    }

    /// Updates the basic section of own profile.
    pub async fn update_basic_info(&self, info: BasicInfo) -> Result<()> {
        let replies = self.icq(icq::Request::SetBasicInfo(info)).await?;
        expect_ack(&replies, icq_c::META_REPLY_SET_BASIC_INFO)
    }

    /// Updates the "more" section of own profile.
    pub async fn update_more_info(&self, info: MoreInfo) -> Result<()> {
        let replies = self.icq(icq::Request::SetMoreInfo(info)).await?;
        expect_ack(&replies, icq_c::META_REPLY_SET_MORE_INFO)
    }

    /// Updates the work section of own profile.
    pub async fn update_work_info(&self, info: WorkInfo) -> Result<()> {
        let replies = self.icq(icq::Request::SetWorkInfo(info)).await?;
        expect_ack(&replies, icq_c::META_REPLY_SET_WORK_INFO)
    }

    /// Updates own "about" notes.
    pub async fn update_notes(&self, notes: &str) -> Result<()> {
        let replies = self
            .icq(icq::Request::SetNotes {
                notes: notes.to_owned(),
            })
            .await?;
        expect_ack(&replies, icq_c::META_REPLY_SET_NOTES)
    }

    /// Changes the password. Reconnects afterwards use the new one.
    ///
    /// The server accepts 6 to 8 ASCII characters; anything else fails with
    /// [`Error::InvalidArgument`]. The new password is sent in clear text,
    /// so without TLS this fails with [`Error::InvalidArgument`] unless
    /// [`crate::Config::with_password_change_without_tls`] allows it.
    ///
    /// If the reply does not come (an error such as [`Error::Timeout`]), the
    /// server may have changed the password anyway. The SDK then keeps both:
    /// when the old one is refused on a reconnect, it signs on with the new
    /// one.
    pub async fn change_password(&self, new_password: &str) -> Result<()> {
        if !self.password_change_allowed {
            return Err(Error::InvalidArgument(
                "changing the password needs TLS: the new password is sent in clear text \
                 (allow it with the password-change-without-TLS option)",
            ));
        }
        if !(6..=8).contains(&new_password.len()) || !new_password.is_ascii() {
            return Err(Error::InvalidArgument(
                "password must be 6 to 8 ASCII characters",
            ));
        }
        supervisor_lock(&self.credentials).begin_password_change(new_password.to_owned());
        let result = self
            .icq(icq::Request::SetPassword {
                password: new_password.into(),
            })
            .await
            .and_then(|replies| expect_ack(&replies, icq_c::META_REPLY_SET_PASSWORD));
        let mut credentials = supervisor_lock(&self.credentials);
        match &result {
            Ok(()) => credentials.confirm_password_change(),
            // the server said no: the new password is certainly not in use
            Err(Error::Rejected | Error::Server { .. }) => credentials.forget_unconfirmed(),
            // no answer: it may be in use; reconnects try it if needed
            Err(_) => {}
        }
        result
    }

    // ---- avatars ----------------------------------------------------------

    /// Uploads `image` (JPEG, GIF or PNG, up to 64 KiB) and makes it the
    /// avatar. Returns its id.
    pub async fn set_avatar(&self, image: Vec<u8>) -> Result<AvatarId> {
        let id = self
            .call(|reply| Command::BartUpload {
                kind: bart_c::TYPE_BUDDY_ICON,
                data: image,
                reply,
            })
            .await?;
        self.feedbag_applied(FeedbagOp::SetIcon(id.clone())).await?;
        Ok(id)
    }

    /// Removes the avatar: contacts stop seeing it. Uploads nothing; it
    /// stores the well-known "no icon" id, as AIM and ICQ clients do.
    pub async fn clear_avatar(&self) -> Result<()> {
        self.feedbag_applied(FeedbagOp::SetIcon(AvatarId::cleared_icon()))
            .await
    }

    /// Downloads the avatar `id` that `uin` advertises (see
    /// [`crate::OnlineInfo::avatar`]).
    pub async fn fetch_avatar(&self, uin: Uin, id: &AvatarId) -> Result<Vec<u8>> {
        let query = DownloadQuery {
            screen_name: uin.to_string(),
            id: id.clone(),
        };
        self.call(|r| Command::BartDownload(query, r)).await
    }
}

fn find_meta(replies: &[ReplyKind], wanted: u16) -> Result<&[u8]> {
    replies
        .iter()
        .find_map(|r| match r {
            ReplyKind::Meta {
                subtype,
                status,
                data,
            } if *subtype == wanted => Some((status, data)),
            _ => None,
        })
        .ok_or(Error::NotFound("user"))
        .and_then(|(&status, data)| {
            if status == icq_c::STATUS_OK {
                Ok(data.as_slice())
            } else {
                Err(Error::NotFound("user"))
            }
        })
}

fn expect_ack(replies: &[ReplyKind], wanted: u16) -> Result<()> {
    let status = replies.iter().find_map(|r| match r {
        ReplyKind::Meta {
            subtype, status, ..
        } if *subtype == wanted => Some(*status),
        _ => None,
    });
    match status {
        Some(icq_c::STATUS_OK) => Ok(()),
        Some(_) | None => Err(Error::Rejected),
    }
}
