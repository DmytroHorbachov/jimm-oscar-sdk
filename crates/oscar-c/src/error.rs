//! Errors as the host language sees them.

use oscar_client as sdk;
use serde::Serialize;

/// Error category. The PHP package maps each one to an exception class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// Network failure or server unreachable.
    Network,
    /// Wrong UIN or password, or the account is blocked.
    LoginRefused,
    /// The server refused the request.
    Rejected,
    /// The contact, group or user does not exist.
    NotFound,
    /// The contact, group or list entry already exists.
    AlreadyExists,
    /// Bad arguments: unknown method, wrong JSON, invalid value.
    InvalidArgument,
    /// The server did not answer in time.
    Timeout,
    /// The client is reconnecting.
    NotConnected,
    /// The client was closed, or the handle is unknown.
    Closed,
    /// A bug in the library; please report it.
    Internal,
}

/// An error with a human-readable message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiError {
    /// Category.
    pub kind: ErrorKind,
    /// Details, in English.
    pub message: String,
}

impl ApiError {
    /// Creates an error.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// An `invalid_argument` error.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidArgument, message)
    }

    /// The error for an unknown or closed client handle.
    pub fn closed() -> Self {
        Self::new(ErrorKind::Closed, "client is closed")
    }
}

impl From<sdk::Error> for ApiError {
    fn from(e: sdk::Error) -> Self {
        use sdk::Error as E;
        let kind = match &e {
            E::LoginRefused(_) => ErrorKind::LoginRefused,
            E::NotFound(_) => ErrorKind::NotFound,
            E::AlreadyExists(_) => ErrorKind::AlreadyExists,
            E::InvalidArgument(_) => ErrorKind::InvalidArgument,
            E::Timeout => ErrorKind::Timeout,
            E::NotConnected => ErrorKind::NotConnected,
            E::Closed => ErrorKind::Closed,
            E::Server { .. } | E::FeedbagRejected(_) | E::Rejected => ErrorKind::Rejected,
            _ => ErrorKind::Network,
        };
        let message = match &e {
            E::LoginRefused(sdk::LoginFailureCode::RateLimited) => {
                "login refused: too many logins from this address, retry in a minute".to_owned()
            }
            _ => e.to_string(),
        };
        Self::new(kind, message)
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        Self::invalid(format!("bad arguments: {e}"))
    }
}
