//! Errors produced while decoding or framing protocol data.

/// A decoding failure.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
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

/// A message too large for one FLAP frame. Nothing was written.
///
/// Length fields inside a message are at most as long as the frame, so the
/// frame check is the one that matters: a message that fits a frame has no
/// truncated inner length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("payload of {len} bytes exceeds the FLAP limit of {max} bytes")]
pub struct FrameTooLarge {
    /// Payload size.
    pub len: usize,
    /// Largest payload a frame can carry.
    pub max: usize,
}

/// Result alias for decoding.
pub type Result<T, E = DecodeError> = core::result::Result<T, E>;
