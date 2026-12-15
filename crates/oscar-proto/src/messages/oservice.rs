//! OSERVICE: connection setup, rate limits and own status.

use super::{Outgoing, empty_outgoing};
use crate::buf::{Reader, Writer};
use crate::consts::{bart, family, oservice as os, user_info};
use crate::error::Result;
use crate::identity::DcInfo;
use crate::messages::bart::BartId;
use crate::messages::user_info::UserInfo;
use crate::tlv::{Tlv, TlvList};

/// `0x01/0x03`: food groups the connection serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostOnline {
    /// Food group numbers.
    pub families: Vec<u16>,
}

impl HostOnline {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let mut families = Vec::with_capacity(r.remaining() / 2);
        while !r.is_empty() {
            families.push(r.u16_be()?);
        }
        Ok(Self { families })
    }
}

/// Food group versions an ICQ 6 client reports, which the server expects.
pub const ICQ_GROUP_VERSIONS: &[(u16, u16)] = &[
    (family::OSERVICE, 4),
    (family::LOCATE, 1),
    (family::BUDDY, 1),
    (family::ICBM, 1),
    (family::PERMIT_DENY, 1),
    (family::BART, 1),
    (family::FEEDBAG, 4),
    (family::ICQ, 1),
];

/// `0x01/0x17`: versions of the food groups the client speaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientVersions {
    /// `(family, version)` pairs.
    pub versions: Vec<(u16, u16)>,
}

impl Default for ClientVersions {
    fn default() -> Self {
        Self {
            versions: ICQ_GROUP_VERSIONS.to_vec(),
        }
    }
}

impl Outgoing for ClientVersions {
    const FAMILY: u16 = family::OSERVICE;
    const SUBTYPE: u16 = os::CLIENT_VERSIONS;

    fn encode_body(&self, w: &mut Writer) {
        for &(fam, ver) in &self.versions {
            w.u16_be(fam).u16_be(ver);
        }
    }
}

empty_outgoing!(
    /// `0x01/0x06`: asks for rate limits.
    RateParamsQuery,
    family::OSERVICE,
    os::RATE_PARAMS_QUERY
);

empty_outgoing!(
    /// `0x01/0x0E`: asks for own user info.
    UserInfoQuery,
    family::OSERVICE,
    os::USER_INFO_QUERY
);

/// `0x01/0x07`: rate limit classes.
///
/// Only the class ids matter to a client: the server enforces the limits and
/// the client subscribes to changes. Classes are numbered `1..=count`, and
/// the per-class layout differs between protocol versions, so the ids are
/// derived from the count instead of parsing every record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateParams {
    /// Rate class ids.
    pub class_ids: Vec<u16>,
}

impl RateParams {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let count = r.u16_be()?;
        Ok(Self {
            class_ids: (1..=count).collect(),
        })
    }
}

/// `0x01/0x08`: subscribes to rate limit changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateParamsSubAdd {
    /// Rate class ids.
    pub class_ids: Vec<u16>,
}

impl Outgoing for RateParamsSubAdd {
    const FAMILY: u16 = family::OSERVICE;
    const SUBTYPE: u16 = os::RATE_PARAMS_SUB_ADD;

    fn encode_body(&self, w: &mut Writer) {
        for &id in &self.class_ids {
            w.u16_be(id);
        }
    }
}

/// `0x01/0x0A`: a rate limit changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateChange {
    /// 1 changed, 2 warning, 3 limited, 4 limit cleared.
    pub code: u16,
    /// Affected class.
    pub class_id: u16,
}

impl RateChange {
    /// The client is being throttled.
    pub const LIMITED: u16 = 3;

    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            code: r.u16_be()?,
            class_id: r.u16_be()?,
        })
    }
}

/// `0x01/0x02`: the client is ready; presence starts flowing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientOnline {
    /// `(family, version)` pairs, as in [`ClientVersions`].
    pub versions: Vec<(u16, u16)>,
}

impl Default for ClientOnline {
    fn default() -> Self {
        Self {
            versions: ICQ_GROUP_VERSIONS.to_vec(),
        }
    }
}

impl Outgoing for ClientOnline {
    const FAMILY: u16 = family::OSERVICE;
    const SUBTYPE: u16 = os::CLIENT_ONLINE;

    fn encode_body(&self, w: &mut Writer) {
        const TOOL_ID: u16 = 0x0110;
        const TOOL_VERSION: u16 = 0x164F;
        for &(fam, ver) in &self.versions {
            w.u16_be(fam)
                .u16_be(ver)
                .u16_be(TOOL_ID)
                .u16_be(TOOL_VERSION);
        }
    }
}

/// `0x01/0x1E`: sets own status and, optionally, the direct-connection
/// info whose fingerprints tell others which client this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetStatus {
    /// Wire status value, see [`crate::status::Status::to_wire`].
    pub status: u32,
    /// Direct-connection info to publish.
    pub dc_info: Option<DcInfo>,
}

impl Outgoing for SetStatus {
    const FAMILY: u16 = family::OSERVICE;
    const SUBTYPE: u16 = os::SET_USER_INFO_FIELDS;

    fn encode_body(&self, w: &mut Writer) {
        Tlv::u32(user_info::STATUS, self.status).encode(w);
        if let Some(dc) = self.dc_info {
            Tlv::new(user_info::DC_INFO, dc.encode()).encode(w);
        }
    }
}

/// `0x01/0x1E`: sets the status text others see next to the status. An
/// empty text clears it. The server keeps up to
/// [`bart::MAX_STATUS_TEXT`] bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetStatusText {
    /// UTF-8 text.
    pub text: String,
}

impl Outgoing for SetStatusText {
    const FAMILY: u16 = family::OSERVICE;
    const SUBTYPE: u16 = os::SET_USER_INFO_FIELDS;

    fn encode_body(&self, w: &mut Writer) {
        // BART id of type "status string" whose data is the text and an
        // empty list of encodings
        let mut data = Writer::new();
        data.u16_be_prefixed(self.text.as_bytes()).u16_be(0);
        let mut id = Writer::new();
        BartId {
            kind: bart::TYPE_STATUS_STR,
            flags: bart::FLAG_DATA,
            hash: data.into_vec(),
        }
        .encode(&mut id);
        Tlv::new(user_info::BART_INFO, id.into_vec()).encode(w);
    }
}

/// `0x01/0x11`: reports how long the user has been idle; 0 clears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleNotification {
    /// Idle seconds.
    pub seconds: u32,
}

impl Outgoing for IdleNotification {
    const FAMILY: u16 = family::OSERVICE;
    const SUBTYPE: u16 = os::IDLE_NOTIFICATION;

    fn encode_body(&self, w: &mut Writer) {
        w.u32_be(self.seconds);
    }
}

/// `0x01/0x10`: someone warned this user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warned {
    /// New warning level, in tenths of a percent.
    pub level: u16,
    /// Who warned, unless anonymous.
    pub by: Option<UserInfo>,
}

impl Warned {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let level = r.u16_be()?;
        let by = if r.is_empty() {
            None
        } else {
            Some(UserInfo::decode(r)?)
        };
        Ok(Self { level, by })
    }
}

/// Parses `0x01/0x05` service responses (`TLVs`) — kept for completeness.
pub fn decode_tlvs(r: &mut Reader<'_>) -> Result<TlvList> {
    TlvList::decode_rest(r)
}
