//! LOCATE: own profile and capabilities.

use super::Outgoing;
use crate::buf::Writer;
use crate::consts::{caps, family, locate};
use crate::tlv::Tlv;

/// `0x02/0x04`: advertises what the client supports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetCapabilities {
    /// Capability UUIDs.
    pub capabilities: Vec<[u8; 16]>,
}

impl Default for SetCapabilities {
    fn default() -> Self {
        Self {
            capabilities: vec![caps::UTF8_MESSAGES],
        }
    }
}

impl Outgoing for SetCapabilities {
    const FAMILY: u16 = family::LOCATE;
    const SUBTYPE: u16 = locate::SET_INFO;

    fn encode_body(&self, w: &mut Writer) {
        Tlv::new(locate::TLV_CAPABILITIES, self.capabilities.concat()).encode(w);
    }
}
