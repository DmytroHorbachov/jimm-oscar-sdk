//! Messages from [`crate::Client`] handles to the session actor.

use oscar_proto::Status;
use oscar_proto::identity::{ClientProfile, XStatus, caps};
use oscar_proto::messages::Outgoing;
use oscar_proto::messages::bart::{BartId, DownloadQuery};
use oscar_proto::messages::icbm::SendMessage;
use oscar_proto::messages::icq;
use oscar_proto::messages::locate::SetCapabilities;
use oscar_proto::messages::relay::CustomRequest;
use oscar_proto::messages::relay::{XStatusText, away_request_kind};
use tokio::sync::oneshot;

use crate::config::Config;
use crate::domain::{ListKind, PrivacyMode, Roster, Uin};
use crate::error::{Error, Result};

/// What others see of this user: kept across reconnects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Appearance {
    pub(crate) status: Status,
    pub(crate) status_text: String,
    pub(crate) x_status: Option<XStatus>,
    pub(crate) away_message: String,
    pub(crate) x_status_text: XStatusText,
}

impl Appearance {
    pub(crate) fn initial(config: &Config) -> Self {
        Self {
            status: config.initial_status,
            status_text: config.initial_status_text.clone(),
            x_status: config.initial_x_status,
            away_message: config.initial_away_message.clone(),
            x_status_text: config.initial_x_status_text.clone(),
        }
    }

    /// The away message the server should hold: only while away, because
    /// the server marks a user with one as unavailable.
    pub(crate) fn published_away_message(&self) -> &str {
        if away_request_kind(self.status).is_some() {
            &self.away_message
        } else {
            ""
        }
    }

    /// Capabilities to announce: UTF-8 (without it the server downgrades
    /// incoming text), server relay and Xtraz (so that other clients ask for
    /// the away message and x-status text), the profile's, and the mood.
    pub(crate) fn capabilities(&self, profile: &ClientProfile) -> SetCapabilities {
        let mut capabilities = vec![caps::UTF8_MESSAGES, caps::SERVER_RELAY, caps::XTRAZ];
        for c in profile
            .capabilities
            .iter()
            .chain(self.x_status.map(XStatus::capability).as_ref())
        {
            if !capabilities.contains(c) {
                capabilities.push(*c);
            }
        }
        SetCapabilities { capabilities }
    }
}

/// Where the actor sends the result of a command.
pub(crate) type Reply<T> = oneshot::Sender<Result<T>>;

/// A SNAC the actor sends without waiting for an answer.
#[derive(Debug, Clone)]
pub(crate) struct Outbound {
    pub(crate) family: u16,
    pub(crate) subtype: u16,
    pub(crate) body: Vec<u8>,
}

impl Outbound {
    pub(crate) fn new<M: Outgoing>(message: &M) -> Self {
        Self {
            family: M::FAMILY,
            subtype: M::SUBTYPE,
            body: message.to_body(),
        }
    }
}

/// A contact list change, planned when it reaches the front of the queue.
#[derive(Debug, Clone)]
pub(crate) enum FeedbagOp {
    AddContact {
        uin: Uin,
        group_id: u16,
        alias: Option<String>,
        pending: bool,
    },
    RemoveContact(Uin),
    RenameContact {
        uin: Uin,
        alias: Option<String>,
    },
    MoveContact {
        uin: Uin,
        group_id: u16,
    },
    AddGroup(String),
    RenameGroup {
        id: u16,
        name: String,
    },
    RemoveGroup(u16),
    AddToList(ListKind, Uin),
    RemoveFromList(ListKind, Uin),
    SetPrivacy(PrivacyMode),
    SetIcon(BartId),
}

/// Result of a contact list change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FeedbagOutcome {
    Applied { new_group_id: Option<u16> },
    AuthorizationRequired,
}

pub(crate) enum Command {
    Send(Outbound, Reply<()>),
    SendMessage(SendMessage, Reply<()>),
    SendCustom(CustomRequest, Reply<()>),
    SetStatus(Status, Reply<()>),
    SetStatusText(String, Reply<()>),
    SetXStatus(Option<XStatus>, Reply<()>),
    SetAwayMessage(String, Reply<()>),
    SetXStatusText(XStatusText, Reply<()>),
    FetchAwayMessage(Uin, Reply<Option<String>>),
    FetchXStatusText(Uin, Reply<Option<XStatusText>>),
    Feedbag(FeedbagOp, Reply<FeedbagOutcome>),
    Icq(Box<icq::Request>, Reply<Vec<icq::ReplyKind>>),
    BartUpload {
        kind: u16,
        data: Vec<u8>,
        reply: Reply<BartId>,
    },
    BartDownload(DownloadQuery, Reply<Vec<u8>>),
    Roster(Reply<Roster>),
    Disconnect(Reply<()>),
}

impl Command {
    /// Whether the caller stopped waiting for the result (it timed out).
    pub(crate) fn is_abandoned(&self) -> bool {
        match self {
            // a disconnect is carried out whether or not anyone waits
            Self::Disconnect(_) => false,
            Self::Send(_, r)
            | Self::SendMessage(_, r)
            | Self::SendCustom(_, r)
            | Self::SetStatus(_, r)
            | Self::SetStatusText(_, r)
            | Self::SetXStatus(_, r)
            | Self::SetAwayMessage(_, r)
            | Self::SetXStatusText(_, r) => r.is_closed(),
            Self::FetchAwayMessage(_, r) => r.is_closed(),
            Self::FetchXStatusText(_, r) => r.is_closed(),
            Self::Feedbag(_, r) => r.is_closed(),
            Self::Icq(_, r) => r.is_closed(),
            Self::BartUpload { reply, .. } => reply.is_closed(),
            Self::BartDownload(_, r) => r.is_closed(),
            Self::Roster(r) => r.is_closed(),
        }
    }

    /// Answers the command with an error without running it.
    pub(crate) fn fail(self, error: impl Fn() -> Error) {
        // a dropped receiver means the caller gave up; nothing to do
        match self {
            Self::Send(_, r)
            | Self::SendMessage(_, r)
            | Self::SendCustom(_, r)
            | Self::SetStatus(_, r)
            | Self::SetStatusText(_, r)
            | Self::SetXStatus(_, r)
            | Self::SetAwayMessage(_, r)
            | Self::SetXStatusText(_, r)
            | Self::Disconnect(r) => {
                let _ = r.send(Err(error()));
            }
            Self::FetchAwayMessage(_, r) => drop(r.send(Err(error()))),
            Self::FetchXStatusText(_, r) => drop(r.send(Err(error()))),
            Self::Feedbag(_, r) => drop(r.send(Err(error()))),
            Self::Icq(_, r) => drop(r.send(Err(error()))),
            Self::BartUpload { reply, .. } => drop(reply.send(Err(error()))),
            Self::BartDownload(_, r) => drop(r.send(Err(error()))),
            Self::Roster(r) => drop(r.send(Err(error()))),
        }
    }
}
