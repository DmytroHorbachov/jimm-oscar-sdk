use oscar_proto::DecodeError;
use oscar_proto::messages::auth::LoginFailureCode;

/// Everything that can go wrong.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Network failure.
    #[error("network error: {0}")]
    Io(#[from] std::io::Error),
    /// The server sent data the SDK could not decode.
    #[error("protocol error: {0}")]
    Protocol(#[from] DecodeError),
    /// TLS setup or handshake failed.
    #[error("TLS error: {0}")]
    Tls(String),
    /// The server refused the credentials.
    #[error("login refused: {0:?}")]
    LoginRefused(LoginFailureCode),
    /// The server answered a request with an error SNAC.
    #[error("server error 0x{code:04x} (food group 0x{family:04x})")]
    Server {
        /// Food group.
        family: u16,
        /// Error code.
        code: u16,
    },
    /// The server refused a contact list change.
    #[error("contact list change refused (status 0x{0:04x})")]
    FeedbagRejected(u16),
    /// The server refused a profile or directory request.
    #[error("request refused by the server")]
    Rejected,
    /// The object does not exist.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The object already exists.
    #[error("{0} already exists")]
    AlreadyExists(&'static str),
    /// An argument is invalid.
    #[error("invalid argument: {0}")]
    InvalidArgument(&'static str),
    /// No reply within the configured timeout.
    #[error("request timed out")]
    Timeout,
    /// The client is reconnecting or disconnected.
    #[error("not connected")]
    NotConnected,
    /// The client was shut down.
    #[error("client is closed")]
    Closed,
}

impl Error {
    /// Whether retrying later could succeed.
    pub const fn is_transient(&self) -> bool {
        matches!(
            self,
            Self::Io(_)
                | Self::Timeout
                | Self::NotConnected
                | Self::LoginRefused(LoginFailureCode::RateLimited)
        )
    }
}

/// Result alias for the SDK.
pub type Result<T, E = Error> = core::result::Result<T, E>;
