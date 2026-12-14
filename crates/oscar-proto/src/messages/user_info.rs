//! The user info block that travels with presence and own-info updates.

use crate::buf::Reader;
use crate::consts::user_info as ui;
use crate::error::Result;
use crate::messages::bart::BartId;
use crate::status::Status;
use crate::tlv::TlvList;

/// A user's public state: screen name, warning level and attribute TLVs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInfo {
    /// UIN or screen name.
    pub screen_name: String,
    /// Warning level in tenths of a percent.
    pub warning_level: u16,
    /// Attributes; use the accessor methods.
    pub tlvs: TlvList,
}

impl UserInfo {
    /// Decodes one block.
    pub fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
            warning_level: r.u16_be()?,
            tlvs: TlvList::decode_counted(r)?,
        })
    }

    /// User class flags.
    pub fn user_flags(&self) -> u16 {
        self.tlvs.get_u16(ui::USER_FLAGS).unwrap_or(0)
    }

    /// ICQ status and status flags. AIM users have none; for them the away
    /// flag decides between [`Status::Online`] and [`Status::Away`].
    pub fn status(&self) -> (Status, u16) {
        match self.tlvs.get_u32(ui::STATUS) {
            Some(raw) => Status::from_wire(raw),
            None if self.user_flags() & ui::FLAG_UNAVAILABLE != 0 => (Status::Away, 0),
            None => (Status::Online, 0),
        }
    }

    /// Minutes since the user was last active, if idle.
    pub fn idle_minutes(&self) -> Option<u16> {
        self.tlvs.get_u16(ui::IDLE_TIME).filter(|&m| m > 0)
    }

    /// Signon time, Unix seconds.
    pub fn signon_time(&self) -> Option<u32> {
        self.tlvs.get_u32(ui::SIGNON_TOD)
    }

    /// Registration time, Unix seconds.
    pub fn member_since(&self) -> Option<u32> {
        self.tlvs.get_u32(ui::MEMBER_SINCE)
    }

    /// Icons and other assets the user advertises.
    pub fn bart_ids(&self) -> Vec<BartId> {
        self.tlvs
            .get(ui::BART_INFO)
            .and_then(|b| BartId::decode_all(&mut Reader::new(b)).ok())
            .unwrap_or_default()
    }

    /// Capability UUIDs.
    pub fn capabilities(&self) -> Vec<[u8; 16]> {
        self.tlvs
            .get(ui::OSCAR_CAPS)
            .map(|b| {
                b.chunks_exact(16)
                    .map(|c| c.try_into().unwrap_or([0; 16]))
                    .collect()
            })
            .unwrap_or_default()
    }
}
