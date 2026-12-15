//! Sans-IO codec for the OSCAR protocol used by ICQ and AIM.
//!
//! This crate turns bytes into typed messages and back. It never touches a
//! socket, a clock or a thread, which makes it:
//!
//! * testable with plain byte arrays;
//! * reusable from any runtime (tokio, async-std, blocking, WASM);
//! * the single source of truth for the wire format.
//!
//! Layers, from the outside in:
//!
//! | Layer | Module | Role |
//! |---|---|---|
//! | FLAP | [`flap`] | framing: channel, sequence, length |
//! | SNAC | [`snac`] | message header: family, subtype, request id |
//! | TLV | [`tlv`] | tagged fields inside messages |
//! | Messages | [`messages`] | typed requests and replies |
//!
//! ```
//! use oscar_proto::messages::{icbm::SendMessage, Outgoing};
//!
//! let body = SendMessage {
//!     cookie: 1,
//!     to: "123456".into(),
//!     text: "Привет".into(),
//!     store_offline: true,
//! }
//! .to_body();
//! assert!(!body.is_empty());
//! ```

pub mod buf;
pub mod charset;
pub mod consts;
pub mod error;
pub mod flap;
pub mod identity;
pub mod messages;
pub mod snac;
pub mod status;
pub mod tlv;

pub use charset::LegacyCharset;
pub use error::{DecodeError, FrameTooLarge, Result};
pub use status::Status;
