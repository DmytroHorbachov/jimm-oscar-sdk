use std::time::SystemTime;

use super::Uin;

/// What kind of message arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageKind {
    /// Text typed by a person.
    Text,
    /// An automatic reply, e.g. an away message.
    AutoReply,
    /// A link. The text holds the description and URL separated by `\u{FE}`.
    Url,
}

/// An incoming message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Sender.
    pub from: Uin,
    /// Text.
    pub text: String,
    /// Kind.
    pub kind: MessageKind,
    /// When it was sent. `None` means just now.
    pub sent_at: Option<SystemTime>,
    /// It was stored on the server while this user was offline.
    pub offline: bool,
    /// The message's OSCAR cookie: the 8-byte number its sender chose, the
    /// same one [`Client::send_message`](crate::Client::send_message)
    /// returned to them. Use it to refer to this message in your own
    /// protocol (read receipts, edits, deletes). `None` for messages from the
    /// ICQ offline store, which keeps no cookie.
    pub id: Option<u64>,
}
