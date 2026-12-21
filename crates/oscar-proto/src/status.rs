//! ICQ online status.
//!
//! On the wire the status is a `u32`: the high 16 bits are flags, the low 16
//! bits are the status. Clients set several bits at once for some statuses
//! (e.g. "N/A" is `0x0005`, away + out), so decoding checks bits in priority
//! order rather than comparing whole values.
//!
//! ICQ 6 and QIP added five more statuses as a number in bits 12-15 of the
//! low half: lunch, evil, depression, at home, at work. Lunch also carries the
//! away bit, so clients that predate it show it as away; the others look like
//! online to them.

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
    /// Out to lunch (ICQ 6 / QIP). Older clients see it as away.
    Lunch,
    /// Evil (ICQ 6 / QIP).
    Evil,
    /// Depression (ICQ 6 / QIP).
    Depression,
    /// At home (ICQ 6 / QIP).
    AtHome,
    /// At work (ICQ 6 / QIP).
    AtWork,
}

const AWAY: u16 = 0x0001;
const DND: u16 = 0x0002;
const OUT: u16 = 0x0004;
const BUSY: u16 = 0x0010;
const CHAT: u16 = 0x0020;
const INVISIBLE: u16 = 0x0100;
/// Bits 12-15 of the low half: the number of an extended status.
const EXTENDED: u16 = 0xF000;
const LUNCH: u16 = 0x2000;
const EVIL: u16 = 0x3000;
const DEPRESSION: u16 = 0x4000;
const AT_HOME: u16 = 0x5000;
const AT_WORK: u16 = 0x6000;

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
            Self::Lunch => LUNCH | AWAY,
            Self::Evil => EVIL,
            Self::Depression => DEPRESSION,
            Self::AtHome => AT_HOME,
            Self::AtWork => AT_WORK,
        }
    }

    /// Decodes the low 16 bits of a status value.
    pub const fn from_code(code: u16) -> Self {
        if code & INVISIBLE != 0 {
            return Self::Invisible;
        }
        match code & EXTENDED {
            LUNCH => return Self::Lunch,
            EVIL => return Self::Evil,
            DEPRESSION => return Self::Depression,
            AT_HOME => return Self::AtHome,
            AT_WORK => return Self::AtWork,
            _ => {}
        }
        if code & DND != 0 {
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
            Status::Lunch,
            Status::Evil,
            Status::Depression,
            Status::AtHome,
            Status::AtWork,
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

    #[test]
    fn decodes_extended_statuses_as_icq6_and_qip_send_them() {
        assert_eq!(Status::from_code(0x2001), Status::Lunch);
        assert_eq!(Status::from_code(0x3000), Status::Evil);
        assert_eq!(Status::from_code(0x4000), Status::Depression);
        assert_eq!(Status::from_code(0x5000), Status::AtHome);
        assert_eq!(Status::from_code(0x6000), Status::AtWork);
        // invisible wins, as it does for the basic statuses
        assert_eq!(Status::from_code(0x5100), Status::Invisible);
        // an unknown number falls back to the basic bits
        assert_eq!(Status::from_code(0x7001), Status::Away);
    }

    #[test]
    fn lunch_keeps_the_away_bit_for_older_clients() {
        assert_eq!(Status::Lunch.code() & AWAY, AWAY);
    }
}
