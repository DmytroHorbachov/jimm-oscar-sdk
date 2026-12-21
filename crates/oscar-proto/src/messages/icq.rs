//! ICQ food group (`0x15`): directory, profile and offline messages.
//!
//! Requests and replies wrap a little-endian envelope in TLV `0x0001`:
//!
//! ```text
//! TLV 0x0001 {
//!   u16 LE length
//!   u32 LE owner UIN
//!   u16 LE request type    (0x003C offline, 0x07D0 meta, ...)
//!   u16 LE sequence        (echoed in the reply)
//!   [u16 LE meta subtype]  (meta requests only)
//!   body ...
//! }
//! ```
//!
//! A reply can span several SNACs: the SNAC "more to come" flag is set on all
//! but the last, and the envelope sequence ties them to the request.

use crate::buf::{Reader, Writer};
use crate::charset::LegacyCharset;
use crate::consts::{family, icq};
use crate::error::{DecodeError, Result};
use crate::tlv::{Tlv, TlvList};

/// A password that `Debug` does not print.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(pub String);

impl core::fmt::Debug for Password {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("<redacted>")
    }
}

impl From<String> for Password {
    fn from(password: String) -> Self {
        Self(password)
    }
}

impl From<&str> for Password {
    fn from(password: &str) -> Self {
        Self(password.to_owned())
    }
}

/// A request in the ICQ envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Request {
    /// Deliver stored offline messages.
    OfflineMessages,
    /// Delete offline messages that were delivered.
    DeleteOfflineMessages,
    /// Nickname, name, e-mail of `uin`.
    ShortInfo {
        /// Whose info.
        uin: u32,
    },
    /// Every profile section of `uin`.
    FullInfo {
        /// Whose info.
        uin: u32,
    },
    /// Find a user by UIN.
    SearchByUin {
        /// UIN to find.
        uin: u32,
    },
    /// Find users by e-mail.
    SearchByEmail {
        /// E-mail.
        email: String,
    },
    /// White Pages search: every set criterion must match.
    SearchWhitePages(WhitePagesQuery),
    /// Find users by name; empty fields are ignored.
    SearchByName {
        /// First name.
        first_name: String,
        /// Last name.
        last_name: String,
        /// Nickname.
        nickname: String,
    },
    /// Change own password.
    SetPassword {
        /// New password.
        password: Password,
    },
    /// Change privacy settings.
    SetPermissions {
        /// Others need authorization to add this user.
        auth_required: bool,
        /// Show online status on the web.
        web_aware: bool,
    },
    /// Change the basic section of the profile.
    SetBasicInfo(BasicInfo),
    /// Change the "more" section of the profile.
    SetMoreInfo(MoreInfo),
    /// Change the work section of the profile.
    SetWorkInfo(WorkInfo),
    /// Change the "about" notes.
    SetNotes {
        /// Notes text.
        notes: String,
    },
}

impl Request {
    /// Encodes the SNAC `0x15/0x02` body.
    pub fn to_body(&self, owner_uin: u32, seq: u16) -> Vec<u8> {
        let (req_type, subtype) = self.kinds();
        let mut envelope = Writer::new();
        envelope.with_u16_le_len(|w| {
            w.u32_le(owner_uin).u16_le(req_type).u16_le(seq);
            if let Some(subtype) = subtype {
                w.u16_le(subtype);
            }
            self.encode_payload(w);
        });
        let mut body = Writer::new();
        Tlv::new(icq::TLV_METADATA, envelope.into_vec()).encode(&mut body);
        body.into_vec()
    }

    /// SNAC food group of every ICQ request.
    pub const FAMILY: u16 = family::ICQ;
    /// SNAC subtype of every ICQ request.
    pub const SUBTYPE: u16 = icq::DB_QUERY;

    fn kinds(&self) -> (u16, Option<u16>) {
        let meta = |sub| (icq::REQ_META, Some(sub));
        match self {
            Self::OfflineMessages => (icq::REQ_OFFLINE_MSGS, None),
            Self::DeleteOfflineMessages => (icq::REQ_DELETE_OFFLINE_MSGS, None),
            Self::ShortInfo { .. } => meta(icq::META_SHORT_INFO),
            Self::FullInfo { .. } => meta(icq::META_FULL_INFO),
            Self::SearchByUin { .. } => meta(icq::META_SEARCH_BY_UIN),
            Self::SearchByEmail { .. } => meta(icq::META_SEARCH_BY_EMAIL),
            Self::SearchByName { .. } => meta(icq::META_SEARCH_BY_DETAILS),
            Self::SearchWhitePages(_) => meta(icq::META_SEARCH_WHITE_PAGES2),
            Self::SetPassword { .. } => meta(icq::META_SET_PASSWORD),
            Self::SetPermissions { .. } => meta(icq::META_SET_PERMISSIONS),
            Self::SetBasicInfo(_) => meta(icq::META_SET_BASIC_INFO),
            Self::SetMoreInfo(_) => meta(icq::META_SET_MORE_INFO),
            Self::SetWorkInfo(_) => meta(icq::META_SET_WORK_INFO),
            Self::SetNotes { .. } => meta(icq::META_SET_NOTES),
        }
    }

    fn encode_payload(&self, w: &mut Writer) {
        match self {
            Self::OfflineMessages | Self::DeleteOfflineMessages => {}
            Self::ShortInfo { uin } | Self::FullInfo { uin } | Self::SearchByUin { uin } => {
                w.u32_le(*uin);
            }
            Self::SearchByEmail { email } => {
                w.icq_string(email.as_bytes());
            }
            Self::SearchByName {
                first_name,
                last_name,
                nickname,
            } => {
                w.icq_string(first_name.as_bytes())
                    .icq_string(last_name.as_bytes())
                    .icq_string(nickname.as_bytes());
            }
            Self::SearchWhitePages(query) => query.encode(w),
            Self::SetPassword { password } => {
                w.icq_string(password.0.as_bytes());
            }
            Self::SetPermissions {
                auth_required,
                web_aware,
            } => {
                // auth (0 = required), web aware, direct-connection perms, unused
                w.u8(u8::from(!auth_required))
                    .u8(u8::from(*web_aware))
                    .u8(0)
                    .u8(0);
            }
            Self::SetBasicInfo(info) => info.encode(w),
            Self::SetMoreInfo(info) => info.encode(w),
            Self::SetWorkInfo(info) => info.encode(w),
            Self::SetNotes { notes } => {
                w.icq_string(notes.as_bytes());
            }
        }
    }
}

/// White Pages search criteria; empty strings are left out. The fields and
/// their encoding are the ones jimmapp sends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WhitePagesQuery {
    /// Exact UIN.
    pub uin: Option<u32>,
    /// Nickname.
    pub nickname: String,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// E-mail.
    pub email: String,
    /// Home city.
    pub city: String,
    /// A keyword; the server matches it against users' interests.
    pub keyword: String,
    /// Only users online now.
    pub online_only: bool,
    /// With no nickname set, ask for everyone: an empty nickname criterion.
    pub everyone: bool,
}

impl WhitePagesQuery {
    /// True when no criterion is set: no UIN, every text empty and not
    /// `everyone`. `online_only` alone is not a criterion.
    pub fn is_empty(&self) -> bool {
        !self.everyone
            && self.uin.is_none()
            && [
                &self.nickname,
                &self.first_name,
                &self.last_name,
                &self.email,
                &self.city,
                &self.keyword,
            ]
            .iter()
            .all(|s| s.is_empty())
    }

    fn encode(&self, w: &mut Writer) {
        fn text(w: &mut Writer, kind: u16, value: &str, keep_empty: bool) {
            if value.is_empty() && !keep_empty {
                return;
            }
            let mut inner = Writer::new();
            inner.icq_string(value.as_bytes());
            let inner = inner.into_vec();
            w.u16_le(kind)
                .u16_le(u16::try_from(inner.len()).unwrap_or(u16::MAX))
                .bytes(&inner);
        }
        if let Some(uin) = self.uin {
            w.u16_le(icq::WP_TLV_UIN).u16_le(4).u32_le(uin);
        }
        text(w, icq::WP_TLV_NICKNAME, &self.nickname, self.everyone);
        text(w, icq::WP_TLV_FIRST_NAME, &self.first_name, false);
        text(w, icq::WP_TLV_LAST_NAME, &self.last_name, false);
        text(w, icq::WP_TLV_EMAIL, &self.email, false);
        text(w, icq::WP_TLV_CITY, &self.city, false);
        text(w, icq::WP_TLV_KEYWORD, &self.keyword, false);
        w.u16_le(icq::WP_TLV_ONLINE_ONLY)
            .u16_le(1)
            .u8(u8::from(self.online_only));
    }
}

/// A decoded `0x15/0x03` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// UIN the reply is for.
    pub owner_uin: u32,
    /// Sequence of the request.
    pub seq: u16,
    /// Content.
    pub kind: ReplyKind,
}

/// Content of a reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyKind {
    /// One offline message.
    OfflineMessage(OfflineMessage),
    /// No more offline messages.
    OfflineMessagesDone,
    /// A meta reply; decode `data` according to `subtype`.
    Meta {
        /// Meta subtype, see `icq::META_REPLY_*`.
        subtype: u16,
        /// Status byte: `icq::STATUS_OK`, `STATUS_FAIL` or `STATUS_ERR`.
        status: u8,
        /// Everything after the status byte.
        data: Vec<u8>,
    },
    /// A reply type the SDK does not know.
    Other {
        /// Request type.
        req_type: u16,
    },
}

impl Reply {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let tlvs = TlvList::decode_rest(r)?;
        let mut env = Reader::new(tlvs.require(icq::TLV_METADATA)?);
        let mut p = Reader::new(env.u16_le_prefixed()?);
        let owner_uin = p.u32_le()?;
        let req_type = p.u16_le()?;
        let seq = p.u16_le()?;

        let kind = match req_type {
            icq::REPLY_OFFLINE_MSG => ReplyKind::OfflineMessage(OfflineMessage::decode(&mut p)?),
            icq::REPLY_OFFLINE_DONE => ReplyKind::OfflineMessagesDone,
            icq::REPLY_META => ReplyKind::Meta {
                subtype: p.u16_le()?,
                status: p.u8()?,
                data: p.rest().to_vec(),
            },
            req_type => ReplyKind::Other { req_type },
        };
        Ok(Self {
            owner_uin,
            seq,
            kind,
        })
    }
}

/// An offline message, with the text still encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineMessage {
    /// Sender.
    pub sender_uin: u32,
    /// Send time in UTC: year, month, day, hour, minute.
    pub sent: (u16, u8, u8, u8, u8),
    /// Message type, see `icbm::MSG_TYPE_*`.
    pub kind: u8,
    /// Raw text.
    pub text: Vec<u8>,
}

impl OfflineMessage {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let sender_uin = r.u32_le()?;
        let sent = (r.u16_le()?, r.u8()?, r.u8()?, r.u8()?, r.u8()?);
        let kind = r.u8()?;
        let _flags = r.u8()?;
        Ok(Self {
            sender_uin,
            sent,
            kind,
            text: r.icq_string()?.to_vec(),
        })
    }

    /// Text decoded with `legacy` as the fallback charset.
    pub fn text(&self, legacy: LegacyCharset) -> String {
        crate::charset::decode_icq_text(self.kind, &self.text, legacy)
    }
}

fn string(r: &mut Reader<'_>, legacy: LegacyCharset) -> Result<String> {
    Ok(legacy.decode(r.icq_string()?))
}

/// `META_REPLY_SHORT_INFO`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortInfo {
    /// Nickname.
    pub nickname: String,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// E-mail.
    pub email: String,
    /// Adding this user needs authorization.
    pub auth_required: bool,
    /// 0 unknown, 1 female, 2 male.
    pub gender: u8,
}

impl ShortInfo {
    /// Decodes the reply data.
    pub fn decode(data: &[u8], legacy: LegacyCharset) -> Result<Self> {
        let mut r = Reader::new(data);
        let nickname = string(&mut r, legacy)?;
        let first_name = string(&mut r, legacy)?;
        let last_name = string(&mut r, legacy)?;
        let email = string(&mut r, legacy)?;
        // the auth byte is 0 when authorization is required
        let auth_required = r.u8().is_ok_and(|b| b == 0);
        let _unknown = r.u8().unwrap_or(0);
        let gender = r.u8().unwrap_or(0);
        Ok(Self {
            nickname,
            first_name,
            last_name,
            email,
            auth_required,
            gender,
        })
    }
}

/// Basic profile section; `META_REPLY_BASIC_INFO` and `META_SET_BASIC_INFO`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BasicInfo {
    /// Nickname.
    pub nickname: String,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// E-mail.
    pub email: String,
    /// City.
    pub city: String,
    /// State or region.
    pub state: String,
    /// Phone.
    pub phone: String,
    /// Fax.
    pub fax: String,
    /// Street address.
    pub address: String,
    /// Mobile phone.
    pub cell_phone: String,
    /// Postal code.
    pub zip: String,
    /// Telephone country code (e.g. 380, 7).
    pub country_code: u16,
    /// Offset from GMT in half hours, signed.
    pub gmt_offset: i8,
    /// Show e-mail to others.
    pub publish_email: bool,
}

impl BasicInfo {
    /// Decodes the reply data.
    pub fn decode(data: &[u8], legacy: LegacyCharset) -> Result<Self> {
        let mut r = Reader::new(data);
        let mut s = || string(&mut r, legacy);
        let mut info = Self {
            nickname: s()?,
            first_name: s()?,
            last_name: s()?,
            email: s()?,
            city: s()?,
            state: s()?,
            phone: s()?,
            fax: s()?,
            address: s()?,
            cell_phone: s()?,
            zip: s()?,
            ..Self::default()
        };
        info.country_code = r.u16_le()?;
        info.gmt_offset = i8::from_le_bytes([r.u8()?]);
        // auth, web aware, dc perms, then publish e-mail (0 = yes)
        r.skip(3)?;
        info.publish_email = r.u8().is_ok_and(|b| b == 0);
        Ok(info)
    }

    fn encode(&self, w: &mut Writer) {
        for s in [
            &self.nickname,
            &self.first_name,
            &self.last_name,
            &self.email,
            &self.city,
            &self.state,
            &self.phone,
            &self.fax,
            &self.address,
            &self.cell_phone,
            &self.zip,
        ] {
            w.icq_string(s.as_bytes());
        }
        w.u16_le(self.country_code)
            .bytes(&self.gmt_offset.to_le_bytes())
            .u8(u8::from(!self.publish_email));
    }
}

/// "More" profile section; `META_REPLY_MORE_INFO` and `META_SET_MORE_INFO`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MoreInfo {
    /// Age; computed by the server from the birth date.
    pub age: u16,
    /// 0 unknown, 1 female, 2 male.
    pub gender: u8,
    /// Home page URL.
    pub homepage: String,
    /// Birth date: year, month, day; zeros when unset.
    pub birth_date: (u16, u8, u8),
    /// Spoken language codes.
    pub languages: [u8; 3],
}

impl MoreInfo {
    /// Decodes the reply data.
    pub fn decode(data: &[u8], legacy: LegacyCharset) -> Result<Self> {
        let mut r = Reader::new(data);
        Ok(Self {
            age: r.u16_le()?,
            gender: r.u8()?,
            homepage: string(&mut r, legacy)?,
            birth_date: (r.u16_le()?, r.u8()?, r.u8()?),
            languages: r.array()?,
        })
    }

    fn encode(&self, w: &mut Writer) {
        // the request has a one-byte age and a two-byte gender
        w.u8(0)
            .u16_le(u16::from(self.gender))
            .icq_string(self.homepage.as_bytes())
            .u16_le(self.birth_date.0)
            .u8(self.birth_date.1)
            .u8(self.birth_date.2)
            .bytes(&self.languages);
    }
}

/// Work profile section; `META_REPLY_WORK_INFO` and `META_SET_WORK_INFO`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkInfo {
    /// City.
    pub city: String,
    /// State.
    pub state: String,
    /// Phone.
    pub phone: String,
    /// Fax.
    pub fax: String,
    /// Street address.
    pub address: String,
    /// Postal code.
    pub zip: String,
    /// Country code.
    pub country_code: u16,
    /// Company.
    pub company: String,
    /// Department.
    pub department: String,
    /// Position.
    pub position: String,
    /// Occupation code.
    pub occupation_code: u16,
    /// Web page.
    pub web_page: String,
}

impl WorkInfo {
    /// Decodes the reply data.
    pub fn decode(data: &[u8], legacy: LegacyCharset) -> Result<Self> {
        let mut r = Reader::new(data);
        let s = |r: &mut Reader<'_>| string(r, legacy);
        Ok(Self {
            city: s(&mut r)?,
            state: s(&mut r)?,
            phone: s(&mut r)?,
            fax: s(&mut r)?,
            address: s(&mut r)?,
            zip: s(&mut r)?,
            country_code: r.u16_le()?,
            company: s(&mut r)?,
            department: s(&mut r)?,
            position: s(&mut r)?,
            occupation_code: r.u16_le()?,
            web_page: s(&mut r)?,
        })
    }

    fn encode(&self, w: &mut Writer) {
        for s in [
            &self.city,
            &self.state,
            &self.phone,
            &self.fax,
            &self.address,
            &self.zip,
        ] {
            w.icq_string(s.as_bytes());
        }
        w.u16_le(self.country_code);
        for s in [&self.company, &self.department, &self.position] {
            w.icq_string(s.as_bytes());
        }
        w.u16_le(self.occupation_code)
            .icq_string(self.web_page.as_bytes());
    }
}

/// Decodes `META_REPLY_NOTES`.
pub fn decode_notes(data: &[u8], legacy: LegacyCharset) -> Result<String> {
    string(&mut Reader::new(data), legacy)
}

/// A search hit; `META_REPLY_USER_FOUND` and `META_REPLY_LAST_USER_FOUND`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchHit {
    /// UIN.
    pub uin: u32,
    /// Nickname.
    pub nickname: String,
    /// First name.
    pub first_name: String,
    /// Last name.
    pub last_name: String,
    /// E-mail.
    pub email: String,
    /// Adding this user needs authorization.
    pub auth_required: bool,
    /// Online right now.
    pub online: bool,
    /// 0 unknown, 1 female, 2 male.
    pub gender: u8,
    /// Age, 0 when unknown.
    pub age: u16,
}

impl SearchHit {
    /// Decodes a hit. Returns `None` for the empty record the server sends
    /// when nothing was found.
    pub fn decode(data: &[u8], legacy: LegacyCharset) -> Result<Option<Self>> {
        let mut outer = Reader::new(data);
        if outer.remaining() < 2 {
            return Ok(None);
        }
        let record = outer.u16_le_prefixed()?;
        if record.is_empty() {
            return Ok(None);
        }
        let mut r = Reader::new(record);
        let uin = r.u32_le()?;
        let s = |r: &mut Reader<'_>| string(r, legacy);
        let hit = Self {
            uin,
            nickname: s(&mut r)?,
            first_name: s(&mut r)?,
            last_name: s(&mut r)?,
            email: s(&mut r)?,
            auth_required: r.u8()? == 0,
            online: r.u16_le()? == 1,
            gender: r.u8()?,
            age: r.u16_le()?,
        };
        Ok(Some(hit))
    }
}

/// Fails with [`DecodeError::Malformed`] unless `status` is `STATUS_OK`.
pub fn ensure_ok(status: u8) -> Result<()> {
    if status == icq::STATUS_OK {
        Ok(())
    } else {
        Err(DecodeError::Malformed("ICQ reply status"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_is_not_printed() {
        let r = Request::SetPassword {
            password: "secret1".into(),
        };
        assert!(!format!("{r:?}").contains("secret1"));
    }

    #[test]
    fn envelope_layout() {
        let body = Request::ShortInfo { uin: 0x0102_0304 }.to_body(7, 9);
        let tlvs = TlvList::decode_rest(&mut Reader::new(&body)).unwrap();
        let mut env = Reader::new(tlvs.get(icq::TLV_METADATA).unwrap());
        let mut p = Reader::new(env.u16_le_prefixed().unwrap());
        assert_eq!(p.u32_le().unwrap(), 7);
        assert_eq!(p.u16_le().unwrap(), icq::REQ_META);
        assert_eq!(p.u16_le().unwrap(), 9);
        assert_eq!(p.u16_le().unwrap(), icq::META_SHORT_INFO);
        assert_eq!(p.u32_le().unwrap(), 0x0102_0304);
        assert!(p.is_empty());
    }

    /// The same bytes jimmapp's `IcqMetaCodec.buildSearchPayload` writes.
    #[test]
    fn encodes_white_pages_like_jimmapp() {
        let encode = |q: &WhitePagesQuery| {
            let mut w = Writer::new();
            q.encode(&mut w);
            w.into_vec()
        };
        let everyone_in_kyiv = WhitePagesQuery {
            city: "Kyiv".into(),
            online_only: true,
            everyone: true,
            ..WhitePagesQuery::default()
        };
        assert_eq!(
            encode(&everyone_in_kyiv),
            [
                &[0x54, 0x01, 3, 0, 1, 0, 0][..],
                &[0x90, 0x01, 7, 0, 5, 0, b'K', b'y', b'i', b'v', 0],
                &[0x30, 0x02, 1, 0, 1],
            ]
            .concat()
        );
        let by_uin_and_keyword = WhitePagesQuery {
            uin: Some(100_002),
            keyword: "go".into(),
            ..WhitePagesQuery::default()
        };
        assert_eq!(
            encode(&by_uin_and_keyword),
            [
                &[0x36, 0x01, 4, 0][..],
                &100_002u32.to_le_bytes(),
                &[0x26, 0x02, 5, 0, 3, 0, b'g', b'o', 0],
                &[0x30, 0x02, 1, 0, 0],
            ]
            .concat()
        );
        assert!(
            WhitePagesQuery {
                online_only: true,
                ..WhitePagesQuery::default()
            }
            .is_empty()
        );
        assert!(!everyone_in_kyiv.is_empty());
    }

    #[test]
    fn decodes_search_hit() {
        let mut rec = Writer::new();
        rec.u32_le(42)
            .icq_string(b"nick")
            .icq_string(b"")
            .icq_string(b"")
            .icq_string(b"")
            .u8(1)
            .u16_le(1)
            .u8(2)
            .u16_le(30);
        let mut data = Writer::new();
        data.u16_le(u16::try_from(rec.len()).unwrap())
            .bytes(rec.as_ref());
        let hit = SearchHit::decode(data.as_ref(), LegacyCharset::default())
            .unwrap()
            .unwrap();
        assert_eq!(hit.uin, 42);
        assert_eq!(hit.nickname, "nick");
        assert!(hit.online);
        assert!(!hit.auth_required);
    }
}
