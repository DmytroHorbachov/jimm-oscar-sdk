//! Async ICQ client for OSCAR servers such as open-oscar-server.
//!
//! ```no_run
//! use oscar_client::{Client, Config, Credentials, Event, Uin};
//!
//! # async fn run() -> oscar_client::Result<()> {
//! let uin: Uin = "100001".parse().expect("valid UIN");
//! let (client, mut events) = Client::connect(
//!     Config::new("jimm.online", 5190),
//!     Credentials::new(uin, "password"),
//! )
//! .await?;
//!
//! while let Some(event) = events.recv().await {
//!     match event {
//!         Event::MessageReceived(msg) => {
//!             client.send_message(msg.from, format!("echo: {}", msg.text)).await?;
//!         }
//!         Event::Disconnected { reason } => println!("disconnected: {reason:?}"),
//!         _ => {}
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Architecture
//!
//! * [`Client`] is a cheap, cloneable handle. Its methods send commands to a
//!   session actor and await the result.
//! * The session actor is one task that owns the socket and the contact list.
//!   It turns server messages into [`Event`]s.
//! * A supervisor restarts the actor after network failures.
//! * The wire format lives in the separate, I/O-free `oscar-proto` crate.
//!
//! See `docs/en/ARCHITECTURE.md` in the repository for the full picture.

mod client;
mod config;
mod domain;
mod error;
mod event;
mod login;
mod session;
mod transport;

pub use client::{
    AddContactOutcome, Client, MAX_AWAY_MESSAGE_BYTES, MAX_CUSTOM_BYTES, MAX_MESSAGE_BYTES,
    MAX_OWN_CAPABILITIES, MAX_STATUS_TEXT_BYTES, MAX_X_STATUS_DESCRIPTION_BYTES,
    MAX_X_STATUS_TITLE_BYTES, Traffic,
};
pub use config::{Config, Credentials, ReconnectPolicy};
pub use domain::{
    AvatarId, BasicInfo, Contact, FullProfile, Group, InvalidUin, ListKind, Message, MessageKind,
    MoreInfo, OnlineInfo, Presence, PrivacyMode, Roster, SearchHit, SearchQuery, ShortInfo, Uin,
    WhitePagesQuery, WorkInfo,
};
pub use error::{Error, Result};
pub use event::{DisconnectReason, EVENT_QUEUE_LIMIT, Event, Events, StatusRequest, TypingState};
pub use oscar_proto::identity::{ClientInfo, ClientProfile, DcInfo, KnownClient, XStatus};
pub use oscar_proto::messages::auth::{ClientIdentity, LoginFailureCode};
pub use oscar_proto::messages::relay::XStatusText;
pub use oscar_proto::{LegacyCharset, Status};
