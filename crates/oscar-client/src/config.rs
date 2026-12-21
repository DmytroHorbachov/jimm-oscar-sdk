use core::fmt;
use std::time::Duration;

#[cfg(doc)]
use oscar_proto::identity::KnownClient;
use oscar_proto::identity::{ClientProfile, XStatus};
use oscar_proto::messages::auth::ClientIdentity;
use oscar_proto::messages::relay::XStatusText;
use oscar_proto::{LegacyCharset, Status};

use crate::domain::{Roster, Uin};

/// Connection settings. Start from [`Config::new`] and adjust with the
/// `with_*` methods.
///
/// ```
/// use std::time::Duration;
/// use oscar_client::Config;
///
/// let config = Config::new("jimm.online", 5190)
///     .with_request_timeout(Duration::from_secs(15));
/// assert_eq!(config.port, 5190);
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Config {
    /// Login server host.
    pub host: String,
    /// Login server port: usually 5190, or 5193 with TLS.
    pub port: u16,
    /// Use TLS (needs the `tls` feature).
    pub tls: bool,
    /// How the client introduces itself.
    pub client: ClientIdentity,
    /// Charset of old clients on the server, for decoding their text.
    pub legacy_charset: LegacyCharset,
    /// Status set right after login.
    pub initial_status: Status,
    /// Status flags, e.g. [`oscar_proto::status::FLAG_DC_AUTH`].
    pub status_flags: u16,
    /// How long to wait for a TCP connection.
    pub connect_timeout: Duration,
    /// How long to wait for a reply to a request.
    pub request_timeout: Duration,
    /// How often to send keep-alive frames.
    pub keepalive_interval: Duration,
    /// Download and delete offline messages after login.
    pub fetch_offline_messages: bool,
    /// What to do when the connection drops.
    pub reconnect: ReconnectPolicy,
    /// Allow [`crate::Client::change_password`] without TLS. The new
    /// password then crosses the network in clear text.
    pub allow_password_change_without_tls: bool,
    /// What the client tells others about itself; [`KnownClient::Jimm`]
    /// by default.
    pub profile: ClientProfile,
    /// Status text set at sign-on.
    pub initial_status_text: String,
    /// Extended status (mood) set at sign-on.
    pub initial_x_status: Option<XStatus>,
    /// Away message set at sign-on, see [`crate::Client::set_away_message`].
    pub initial_away_message: String,
    /// X-status title and description set at sign-on.
    pub initial_x_status_text: XStatusText,
    /// Contact list kept from an earlier run, see [`Roster::to_cache`].
    pub roster_cache: Option<Roster>,
    /// Byte counters of the client's connections; a client gets fresh ones.
    pub(crate) traffic: std::sync::Arc<crate::transport::Traffic>,
}

impl Config {
    /// Settings with sensible defaults for `host:port`.
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            tls: false,
            client: ClientIdentity::default(),
            legacy_charset: LegacyCharset::default(),
            initial_status: Status::Online,
            status_flags: 0,
            connect_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(20),
            keepalive_interval: Duration::from_secs(60),
            fetch_offline_messages: true,
            reconnect: ReconnectPolicy::default(),
            allow_password_change_without_tls: false,
            profile: ClientProfile::default(),
            initial_status_text: String::new(),
            initial_x_status: None,
            initial_away_message: String::new(),
            initial_x_status_text: XStatusText::default(),
            roster_cache: None,
            traffic: std::sync::Arc::default(),
        }
    }

    /// Presents this client as `profile`: others see its capabilities
    /// and fingerprints. See [`KnownClient::profile`] for presets.
    #[must_use]
    pub fn with_profile(mut self, profile: ClientProfile) -> Self {
        self.profile = profile;
        self
    }

    /// Sets the status text shown from sign-on on.
    #[must_use]
    pub fn with_status_text(mut self, text: impl Into<String>) -> Self {
        self.initial_status_text = text.into();
        self
    }

    /// Sets the extended status (mood) shown from sign-on on.
    #[must_use]
    pub const fn with_x_status(mut self, x_status: Option<XStatus>) -> Self {
        self.initial_x_status = x_status;
        self
    }

    /// Sets the away message from sign-on on.
    #[must_use]
    pub fn with_away_message(mut self, text: impl Into<String>) -> Self {
        self.initial_away_message = text.into();
        self
    }

    /// Sets the x-status title and description from sign-on on.
    #[must_use]
    pub fn with_x_status_text(
        mut self,
        title: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        self.initial_x_status_text = XStatusText {
            title: title.into(),
            description: description.into(),
        };
        self
    }

    /// Gives the contact list saved by [`Roster::to_cache`] in an earlier
    /// run. If the server says the list has not changed since, sign-on uses
    /// it instead of downloading the list again. A damaged cache is
    /// ignored.
    #[must_use]
    pub fn with_roster_cache(mut self, cache: &[u8]) -> Self {
        self.roster_cache = Roster::from_cache(cache);
        self
    }

    /// Enables or disables TLS.
    #[must_use]
    pub const fn with_tls(mut self, tls: bool) -> Self {
        self.tls = tls;
        self
    }

    /// Sets the client identity.
    #[must_use]
    pub fn with_client(mut self, client: ClientIdentity) -> Self {
        self.client = client;
        self
    }

    /// Sets the legacy charset.
    #[must_use]
    pub const fn with_legacy_charset(mut self, charset: LegacyCharset) -> Self {
        self.legacy_charset = charset;
        self
    }

    /// Sets the status used right after login.
    #[must_use]
    pub const fn with_initial_status(mut self, status: Status) -> Self {
        self.initial_status = status;
        self
    }

    /// Sets the request timeout.
    #[must_use]
    pub const fn with_request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    /// Sets the keep-alive interval.
    #[must_use]
    pub const fn with_keepalive_interval(mut self, interval: Duration) -> Self {
        self.keepalive_interval = interval;
        self
    }

    /// Enables or disables automatic offline message delivery.
    #[must_use]
    pub const fn with_offline_messages(mut self, fetch: bool) -> Self {
        self.fetch_offline_messages = fetch;
        self
    }

    /// Sets the reconnect policy.
    #[must_use]
    pub const fn with_reconnect(mut self, policy: ReconnectPolicy) -> Self {
        self.reconnect = policy;
        self
    }

    /// Allows [`crate::Client::change_password`] on a connection without
    /// TLS, where the new password is sent in clear text. Off by default.
    #[must_use]
    pub const fn with_password_change_without_tls(mut self, allow: bool) -> Self {
        self.allow_password_change_without_tls = allow;
        self
    }
}

/// When and how often to reconnect after the connection drops.
///
/// The delay doubles after each failed attempt, from `initial_delay` up to
/// `max_delay`. The SDK never reconnects after the password was refused or
/// after the same account signed on elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    /// Reconnect at all.
    pub enabled: bool,
    /// Delay before the first attempt.
    pub initial_delay: Duration,
    /// Upper bound for the delay.
    pub max_delay: Duration,
    /// Give up after this many attempts; `None` retries forever.
    pub max_attempts: Option<u32>,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            initial_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(60),
            max_attempts: None,
        }
    }
}

impl ReconnectPolicy {
    /// Never reconnect.
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            initial_delay: Duration::ZERO,
            max_delay: Duration::ZERO,
            max_attempts: Some(0),
        }
    }

    pub(crate) fn delay(&self, attempt: u32) -> Duration {
        let factor = 2u32.saturating_pow(attempt.saturating_sub(1).min(16));
        self.initial_delay
            .saturating_mul(factor)
            .min(self.max_delay)
    }
}

/// Account and password.
#[derive(Clone)]
pub struct Credentials {
    /// Account.
    pub uin: Uin,
    password: String,
    /// A new password whose change was not confirmed (the reply timed out
    /// or the connection dropped): the server may already use it.
    unconfirmed: Option<String>,
}

impl Credentials {
    /// Creates credentials.
    pub fn new(uin: Uin, password: impl Into<String>) -> Self {
        Self {
            uin,
            password: password.into(),
            unconfirmed: None,
        }
    }

    pub(crate) fn password(&self) -> &str {
        &self.password
    }

    /// Remembers a password change that is being sent.
    pub(crate) fn begin_password_change(&mut self, password: String) {
        self.unconfirmed = Some(password);
    }

    /// The server confirmed the change.
    pub(crate) fn confirm_password_change(&mut self) {
        if let Some(password) = self.unconfirmed.take() {
            self.password = password;
        }
    }

    /// The current password worked, so an unconfirmed change did not
    /// happen.
    pub(crate) fn forget_unconfirmed(&mut self) {
        self.unconfirmed = None;
    }

    /// The current password was refused: switch to the unconfirmed one, if
    /// any. Returns whether there was one.
    pub(crate) fn try_unconfirmed(&mut self) -> bool {
        match self.unconfirmed.take() {
            Some(password) => {
                self.password = password;
                true
            }
            None => false,
        }
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("uin", &self.uin)
            .field("password", &"<redacted>")
            .field(
                "unconfirmed",
                &self.unconfirmed.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_and_caps() {
        let p = ReconnectPolicy::default();
        assert_eq!(p.delay(1), Duration::from_secs(1));
        assert_eq!(p.delay(3), Duration::from_secs(4));
        assert_eq!(p.delay(30), Duration::from_secs(60));
    }

    #[test]
    fn password_is_not_printed() {
        let c = Credentials::new(Uin::new(1).unwrap(), "secret");
        assert!(!format!("{c:?}").contains("secret"));
    }
}
