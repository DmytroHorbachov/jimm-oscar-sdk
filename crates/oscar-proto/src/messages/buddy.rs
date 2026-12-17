//! Family `0x03`: who is online.

use super::Outgoing;
use crate::buf::Writer;
use crate::consts::{buddy, family};

/// `0x03/0x04`: reports the presence of these users until the connection
/// ends, without putting them on the server-side contact list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddBuddies {
    /// The users to watch.
    pub screen_names: Vec<String>,
}

impl Outgoing for AddBuddies {
    const FAMILY: u16 = family::BUDDY;
    const SUBTYPE: u16 = buddy::ADD_BUDDIES;

    fn encode_body(&self, w: &mut Writer) {
        for name in &self.screen_names {
            w.u8_prefixed(name.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_every_name_with_its_length() {
        let message = AddBuddies {
            screen_names: vec!["123".into(), "45".into()],
        };
        assert_eq!(message.to_body(), b"\x03123\x0245");
    }
}
