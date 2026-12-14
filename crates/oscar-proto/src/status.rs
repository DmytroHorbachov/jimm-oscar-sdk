//! ICQ online status.
//!
//! On the wire the status is a `u32`: the high 16 bits are flags, the low 16
//! bits are the status. Clients set several bits at once for some statuses
//! (e.g. "N/A" is `0x0005`, away + out), so decoding checks bits in priority
//! order rather than comparing whole values.

/// What a user shows to others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Status {
    /// Online and available.
    #[default]
    Online,
    /// Away.
    Away,
    /// Not available (extended away).
    NotAvailable,
    /// Occupied.
    Occupied,
    /// Do not disturb.
    DoNotDisturb,
    /// Free for chat.
    FreeForChat,
    /// Invisible: shown as offline to others.
    Invisible,
}

const AWAY: u16 = 0x0001;
const DND: u16 = 0x0002;
const OUT: u16 = 0x0004;
const BUSY: u16 = 0x0010;
const CHAT: u16 = 0x0020;
const INVISIBLE: u16 = 0x0100;

/// Flag: show web presence.
pub const FLAG_WEB_AWARE: u16 = 0x0001;
/// Flag: hide IP address.
pub const FLAG_HIDE_IP: u16 = 0x0002;
/// Flag: birthday today.
pub const FLAG_BIRTHDAY: u16 = 0x0008;
/// Flag: direct connections need authorization.
pub const FLAG_DC_AUTH: u16 = 0x1000;

impl Status {
    /// The low 16 bits for this status, as ICQ clients send them.
    pub const fn code(self) -> u16 {
        match self {
            Self::Online => 0,
            Self::Away => AWAY,
            Self::NotAvailable => AWAY | OUT,
            Self::Occupied => AWAY | BUSY,
            Self::DoNotDisturb => AWAY | DND | BUSY,
            Self::FreeForChat => CHAT,
            Self::Invisible => INVISIBLE,
        }
    }

    /// Decodes the low 16 bits of a status value.
    pub const fn from_code(code: u16) -> Self {
        if code & INVISIBLE != 0 {
            Self::Invisible
        } else if code & DND != 0 {
            Self::DoNotDisturb
        } else if code & BUSY != 0 {
            Self::Occupied
        } else if code & OUT != 0 {
            Self::NotAvailable
        } else if code & AWAY != 0 {
            Self::Away
        } else if code & CHAT != 0 {
            Self::FreeForChat
        } else {
            Self::Online
        }
    }

    /// Full wire value with `flags` in the high half.
    pub const fn to_wire(self, flags: u16) -> u32 {
        ((flags as u32) << 16) | self.code() as u32
    }

    /// Splits a wire value into status and flags.
    #[allow(clippy::cast_possible_truncation)] // splitting into halves
    pub const fn from_wire(value: u32) -> (Self, u16) {
        (Self::from_code(value as u16), (value >> 16) as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_status_round_trips() {
        for s in [
            Status::Online,
            Status::Away,
            Status::NotAvailable,
            Status::Occupied,
            Status::DoNotDisturb,
            Status::FreeForChat,
            Status::Invisible,
        ] {
            assert_eq!(
                Status::from_wire(s.to_wire(FLAG_DC_AUTH)),
                (s, FLAG_DC_AUTH)
            );
        }
    }

    #[test]
    fn decodes_client_variants() {
        // some clients send DND as 0x0013 and occupied as 0x0011
        assert_eq!(Status::from_code(0x0013), Status::DoNotDisturb);
        assert_eq!(Status::from_code(0x0011), Status::Occupied);
        assert_eq!(Status::from_code(0x0005), Status::NotAvailable);
    }
}
