//! Errors produced while decoding protocol data.

/// A decoding failure. Encoding never fails: every value the crate builds fits
/// the wire format by construction.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    /// The input ended before a field could be read.
    #[error("unexpected end of data: {needed} more byte(s) needed")]
    UnexpectedEof {
        /// How many more bytes the field needed.
        needed: usize,
    },
    /// A FLAP frame did not start with `0x2A`.
    #[error("invalid FLAP start marker 0x{0:02x}")]
    BadStartMarker(u8),
    /// A FLAP frame used a channel this crate does not know.
    #[error("unknown FLAP channel {0}")]
    UnknownChannel(u8),
    /// A message lacked a TLV that it must carry.
    #[error("missing required TLV 0x{0:04x}")]
    MissingTlv(u16),
    /// The data was structurally wrong in some other way.
    #[error("malformed {0}")]
    Malformed(&'static str),
}

/// Result alias for decoding.
pub type Result<T, E = DecodeError> = core::result::Result<T, E>;
