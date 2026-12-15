//! The user info block that travels with presence and own-info updates.

use crate::buf::Reader;
use crate::consts::bart;
use crate::consts::user_info as ui;
use crate::error::Result;
use crate::identity::{self, Capability, ClientInfo, DcInfo, XStatus};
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

    /// Capability UUIDs, full ones and expanded short ones.
    pub fn capabilities(&self) -> Vec<Capability> {
        let mut caps = self
            .tlvs
            .get(ui::OSCAR_CAPS)
            .map(|b| b.as_chunks::<16>().0.to_vec())
            .unwrap_or_default();
        if let Some(short) = self.tlvs.get(ui::SHORT_CAPS) {
            caps.extend(identity::expand_short_caps(short));
        }
        caps
    }

    /// Direct-connection info, if sent.
    pub fn dc_info(&self) -> Option<DcInfo> {
        self.tlvs.get(ui::DC_INFO).and_then(DcInfo::decode)
    }

    /// The client, guessed from capabilities and direct-connection info.
    pub fn client(&self) -> Option<ClientInfo> {
        identity::detect(&self.capabilities(), self.dc_info().as_ref())
    }

    /// The extended status (mood), if any.
    pub fn x_status(&self) -> Option<XStatus> {
        XStatus::detect(&self.capabilities())
    }

    /// The status text: `None` if not set or empty.
    pub fn status_text(&self) -> Option<String> {
        self.bart_ids()
            .iter()
            .find(|id| id.kind == bart::TYPE_STATUS_STR && id.flags & bart::FLAG_DATA != 0)
            .and_then(|id| {
                let mut r = Reader::new(&id.hash);
                r.u16_be_prefixed()
                    .ok()
                    .map(|t| String::from_utf8_lossy(t).into_owned())
            })
            .filter(|t| !t.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buf::Writer;
    use crate::identity::{KnownClient, caps};
    use crate::tlv::Tlv;

    #[test]
    fn reads_status_text_client_and_mood() {
        let qip = KnownClient::Qip2005.profile();
        let music = XStatus::new(10).unwrap();
        let mut all_caps = vec![caps::UTF8_MESSAGES, music.capability()];
        all_caps.extend(&qip.capabilities);

        let mut status = Writer::new();
        status.u16_be_prefixed("на море 🌊".as_bytes()).u16_be(0);
        let mut bart = Writer::new();
        BartId {
            kind: bart::TYPE_STATUS_STR,
            flags: bart::FLAG_DATA,
            hash: status.into_vec(),
        }
        .encode(&mut bart);

        let mut tlvs = TlvList::new();
        tlvs.push(Tlv::new(ui::OSCAR_CAPS, all_caps.concat()))
            .push(Tlv::new(ui::DC_INFO, qip.dc_info.encode()))
            .push(Tlv::new(ui::BART_INFO, bart.into_vec()));
        let info = UserInfo {
            screen_name: "100002".into(),
            warning_level: 0,
            tlvs,
        };
        assert_eq!(info.status_text().as_deref(), Some("на море 🌊"));
        assert_eq!(info.x_status(), Some(music));
        assert_eq!(info.client().map(|c| c.name).as_deref(), Some("QIP"));
    }
}
