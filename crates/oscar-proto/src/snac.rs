//! SNAC: the message header inside every data (channel 2) FLAP frame.
//!
//! ```text
//! +--------+---------+--------+------------+------+
//! | family | subtype | flags  | request id | body |
//! | u16 BE | u16 BE  | u16 BE | u32 BE     | ...  |
//! +--------+---------+--------+------------+------+
//! ```

use crate::buf::{Reader, Writer};
use crate::error::Result;

/// Size of the SNAC header.
pub const HEADER_LEN: usize = 10;

/// Flag: more SNACs answer the same request.
pub const FLAG_MORE_TO_COME: u16 = 0x0001;

/// Flag: an extra length-prefixed block precedes the body.
pub const FLAG_EXTENDED_INFO: u16 = 0x8000;

/// SNAC header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Header {
    /// Food group (service), e.g. ICBM.
    pub family: u16,
    /// Message within the food group.
    pub subtype: u16,
    /// Flags; see the `FLAG_*` constants.
    pub flags: u16,
    /// Request id. Replies echo the id of the request they answer.
    pub request_id: u32,
}

impl Header {
    /// Creates a header with no flags.
    pub const fn new(family: u16, subtype: u16, request_id: u32) -> Self {
        Self {
            family,
            subtype,
            flags: 0,
            request_id,
        }
    }

    /// Whether more replies to the same request follow.
    pub const fn more_to_come(&self) -> bool {
        self.flags & FLAG_MORE_TO_COME != 0
    }

    /// `(family, subtype)`, handy for matching.
    pub const fn kind(&self) -> (u16, u16) {
        (self.family, self.subtype)
    }

    /// Encodes the header.
    pub fn encode(&self, w: &mut Writer) {
        w.u16_be(self.family)
            .u16_be(self.subtype)
            .u16_be(self.flags)
            .u32_be(self.request_id);
    }
}

/// Splits a FLAP data payload into its SNAC header and body. The extended
/// info block, when flagged, is skipped.
pub fn decode(payload: &[u8]) -> Result<(Header, &[u8])> {
    let mut r = Reader::new(payload);
    let header = Header {
        family: r.u16_be()?,
        subtype: r.u16_be()?,
        flags: r.u16_be()?,
        request_id: r.u32_be()?,
    };
    if header.flags & FLAG_EXTENDED_INFO != 0 {
        r.u16_be_prefixed()?;
    }
    Ok((header, r.rest()))
}

/// Builds a FLAP data payload from a header and body.
pub fn encode(header: Header, body: &[u8]) -> Vec<u8> {
    let mut w = Writer::with_capacity(HEADER_LEN + body.len());
    header.encode(&mut w);
    w.bytes(body);
    w.into_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let header = Header::new(4, 6, 42);
        let bytes = encode(header, b"body");
        let (decoded, body) = decode(&bytes).unwrap();
        assert_eq!(decoded, header);
        assert_eq!(body, b"body");
    }

    #[test]
    fn skips_extended_info() {
        let mut header = Header::new(1, 3, 0);
        header.flags = FLAG_EXTENDED_INFO;
        let mut w = Writer::new();
        header.encode(&mut w);
        w.u16_be(2).bytes(&[9, 9]).bytes(b"x");
        let bytes = w.into_vec();
        assert_eq!(decode(&bytes).unwrap().1, b"x");
    }
}
