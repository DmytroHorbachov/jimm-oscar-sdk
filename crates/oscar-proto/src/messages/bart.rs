//! BART: buddy icons and other server-stored assets, addressed by MD5 hash.

use super::Outgoing;
use crate::buf::{Reader, Writer};
use crate::consts::{bart, family};
use crate::error::Result;

/// The well-known hash that means "no icon". The server needs no stored
/// asset for it.
const CLEAR_ICON: [u8; 5] = [0x02, 0x01, 0xD2, 0x04, 0x72];

/// Identifies an asset: its type and MD5 hash.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BartId {
    /// Asset type, e.g. [`bart::TYPE_BUDDY_ICON`].
    pub kind: u16,
    /// Flags, e.g. [`bart::FLAG_CUSTOM`].
    pub flags: u8,
    /// MD5 of the asset; for status text, the text itself.
    pub hash: Vec<u8>,
}

impl BartId {
    /// Whether this is one of the buddy icon types.
    pub const fn is_buddy_icon(&self) -> bool {
        matches!(
            self.kind,
            bart::TYPE_BUDDY_ICON | bart::TYPE_BUDDY_ICON_SMALL | bart::TYPE_BUDDY_ICON_BIG
        )
    }

    /// Whether this id means "no icon": an empty hash or the well-known
    /// placeholder `02 01 d2 04 72`.
    pub fn is_cleared(&self) -> bool {
        self.hash.is_empty() || self.hash == CLEAR_ICON
    }

    /// The buddy icon id that removes the icon: what AIM and ICQ clients
    /// store in the feedbag when the user deletes their avatar.
    pub fn cleared_icon() -> Self {
        Self {
            kind: bart::TYPE_BUDDY_ICON,
            flags: 0,
            hash: CLEAR_ICON.to_vec(),
        }
    }

    /// Hash as lowercase hex.
    pub fn hash_hex(&self) -> String {
        use core::fmt::Write;
        self.hash
            .iter()
            .fold(String::with_capacity(32), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            })
    }

    /// Decodes one id.
    pub fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            kind: r.u16_be()?,
            flags: r.u8()?,
            hash: r.u8_prefixed()?.to_vec(),
        })
    }

    /// Decodes ids until the input ends.
    pub fn decode_all(r: &mut Reader<'_>) -> Result<Vec<Self>> {
        let mut ids = Vec::new();
        while !r.is_empty() {
            ids.push(Self::decode(r)?);
        }
        Ok(ids)
    }

    /// Encodes the id.
    pub fn encode(&self, w: &mut Writer) {
        w.u16_be(self.kind).u8(self.flags).u8_prefixed(&self.hash);
    }

    /// Encodes only flags and hash, the form a feedbag BART item stores.
    pub fn encode_info(&self, w: &mut Writer) {
        w.u8(self.flags).u8_prefixed(&self.hash);
    }
}

/// `0x10/0x02`: uploads an asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadQuery {
    /// Asset type.
    pub kind: u16,
    /// Asset bytes; at most 65535.
    pub data: Vec<u8>,
}

impl Outgoing for UploadQuery {
    const FAMILY: u16 = family::BART;
    const SUBTYPE: u16 = bart::UPLOAD_QUERY;

    fn encode_body(&self, w: &mut Writer) {
        w.u16_be(self.kind).u16_be_prefixed(&self.data);
    }
}

/// `0x10/0x03`: upload result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadReply {
    /// 0 on success.
    pub code: u8,
    /// Id under which the server stored the asset.
    pub id: BartId,
}

impl UploadReply {
    /// Upload succeeded.
    pub const SUCCESS: u8 = 0;

    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            code: r.u8()?,
            id: BartId::decode(r)?,
        })
    }
}

/// `0x10/0x04`: downloads an asset that `screen_name` advertises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadQuery {
    /// Owner of the asset.
    pub screen_name: String,
    /// The asset.
    pub id: BartId,
}

impl Outgoing for DownloadQuery {
    const FAMILY: u16 = family::BART;
    const SUBTYPE: u16 = bart::DOWNLOAD_QUERY;

    fn encode_body(&self, w: &mut Writer) {
        const COMMAND_DOWNLOAD: u8 = 1;
        w.u8_prefixed(self.screen_name.as_bytes())
            .u8(COMMAND_DOWNLOAD);
        self.id.encode(w);
    }
}

/// `0x10/0x05`: downloaded asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadReply {
    /// Owner of the asset.
    pub screen_name: String,
    /// The asset.
    pub id: BartId,
    /// Asset bytes.
    pub data: Vec<u8>,
}

impl DownloadReply {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            screen_name: String::from_utf8_lossy(r.u8_prefixed()?).into_owned(),
            id: BartId::decode(r)?,
            data: r.u16_be_prefixed()?.to_vec(),
        })
    }
}
