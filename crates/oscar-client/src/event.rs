use std::time::Duration;

use oscar_proto::Status;
pub use oscar_proto::messages::icbm::TypingState;
use tokio::sync::mpsc;

use crate::domain::{Message, Presence, Roster, Uin};

/// Something that happened. Read them with [`Events::recv`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    /// Signed on (first time or after a reconnect).
    Connected {
        /// Own UIN.
        uin: Uin,
        /// Status in effect.
        status: Status,
    },
    /// The whole contact list, sent after every sign-on.
    RosterLoaded(Roster),
    /// The contact list changed, by this client or another session.
    RosterChanged(Roster),
    /// A contact came online, went offline or changed status.
    PresenceChanged {
        /// Who.
        uin: Uin,
        /// New presence.
        presence: Presence,
    },
    /// A message arrived.
    MessageReceived(Message),
    /// A message this client sent was delivered to the server.
    MessageAcked {
        /// Recipient.
        to: Uin,
    },
    /// Someone started or stopped typing.
    Typing {
        /// Who.
        uin: Uin,
        /// State.
        state: TypingState,
    },
    /// Someone asks to add this user to their list.
    AuthorizationRequested {
        /// Who asks.
        uin: Uin,
        /// Their message.
        reason: String,
    },
    /// Someone answered this user's authorization request.
    AuthorizationReplied {
        /// Who answered.
        uin: Uin,
        /// Granted or denied.
        granted: bool,
        /// Their message.
        reason: String,
    },
    /// Someone added this user to their list.
    AddedBy {
        /// Who.
        uin: Uin,
    },
    /// Someone warned this user.
    Warned {
        /// New warning level, in tenths of a percent.
        level: u16,
    },
    /// The server throttles this client; slow down.
    RateLimited,
    /// The connection ended.
    Disconnected {
        /// Why.
        reason: DisconnectReason,
    },
    /// The SDK will try to reconnect after `delay`.
    Reconnecting {
        /// Attempt number, from 1.
        attempt: u32,
        /// Wait before the attempt.
        delay: Duration,
    },
}

/// Why a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DisconnectReason {
    /// [`crate::Client::disconnect`] was called or every handle was dropped.
    Requested,
    /// The same account signed on somewhere else.
    SignedOnElsewhere,
    /// The server closed the connection.
    ServerClosed,
    /// Network failure.
    Network(String),
    /// The password was refused while reconnecting.
    LoginRefused,
    /// Reconnecting failed too many times.
    GaveUp,
}

impl DisconnectReason {
    pub(crate) const fn allows_reconnect(&self) -> bool {
        matches!(self, Self::ServerClosed | Self::Network(_))
    }
}

/// Stream of [`Event`]s for one client.
#[derive(Debug)]
pub struct Events(pub(crate) mpsc::UnboundedReceiver<Event>);

impl Events {
    /// Waits for the next event. `None` means the client shut down for good.
    pub async fn recv(&mut self) -> Option<Event> {
        self.0.recv().await
    }

    /// Waits for the next event, blocking the thread. For a dedicated thread
    /// outside the async runtime; panics if called inside it.
    pub fn blocking_recv(&mut self) -> Option<Event> {
        self.0.blocking_recv()
    }

    /// Takes an event if one is waiting.
    pub fn try_recv(&mut self) -> Option<Event> {
        self.0.try_recv().ok()
    }
}
