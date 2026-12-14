//! Type-length-value records, the building block of most OSCAR messages.

use crate::buf::{Reader, Writer};
use crate::error::{DecodeError, Result};

/// One TLV: a 16-bit tag and a value of up to 65535 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tlv {
    /// The tag that says what the value means.
    pub tag: u16,
    /// The raw value.
    pub value: Vec<u8>,
}

impl Tlv {
    /// Creates a TLV.
    pub fn new(tag: u16, value: impl Into<Vec<u8>>) -> Self {
        Self {
            tag,
            value: value.into(),
        }
    }

    /// Creates a TLV with no value, used as a flag.
    pub const fn flag(tag: u16) -> Self {
        Self {
            tag,
            value: Vec::new(),
        }
    }

    /// Creates a TLV holding a big-endian `u16`.
    pub fn u16(tag: u16, v: u16) -> Self {
        Self::new(tag, v.to_be_bytes())
    }

    /// Creates a TLV holding a big-endian `u32`.
    pub fn u32(tag: u16, v: u32) -> Self {
        Self::new(tag, v.to_be_bytes())
    }

    /// Decodes one TLV.
    pub fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let tag = r.u16_be()?;
        let value = r.u16_be_prefixed()?.to_vec();
        Ok(Self { tag, value })
    }

    /// Encodes this TLV.
    pub fn encode(&self, w: &mut Writer) {
        w.u16_be(self.tag).u16_be_prefixed(&self.value);
    }
}

/// An ordered list of TLVs. Tags may repeat; lookups return the first match.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TlvList(Vec<Tlv>);

impl TlvList {
    /// Creates an empty list.
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Value of the first TLV with `tag`.
    pub fn get(&self, tag: u16) -> Option<&[u8]> {
        self.0
            .iter()
            .find(|t| t.tag == tag)
            .map(|t| t.value.as_slice())
    }

    /// Whether a TLV with `tag` is present.
    pub fn contains(&self, tag: u16) -> bool {
        self.0.iter().any(|t| t.tag == tag)
    }

    /// First byte of the value with `tag`.
    pub fn get_u8(&self, tag: u16) -> Option<u8> {
        self.get(tag)?.first().copied()
    }

    /// Big-endian `u16` value with `tag`.
    pub fn get_u16(&self, tag: u16) -> Option<u16> {
        Reader::new(self.get(tag)?).u16_be().ok()
    }

    /// Big-endian `u32` value with `tag`.
    pub fn get_u32(&self, tag: u16) -> Option<u32> {
        Reader::new(self.get(tag)?).u32_be().ok()
    }

    /// Big-endian unsigned value with `tag`, whatever its width: servers send
    /// some codes as one byte and others as two or four.
    pub fn get_uint(&self, tag: u16) -> Option<u32> {
        match *self.get(tag)? {
            [b] => Some(u32::from(b)),
            [a, b] => Some(u32::from(u16::from_be_bytes([a, b]))),
            [a, b, c, d] => Some(u32::from_be_bytes([a, b, c, d])),
            _ => None,
        }
    }

    /// Value with `tag` as text, replacing invalid UTF-8.
    pub fn get_string(&self, tag: u16) -> Option<String> {
        self.get(tag)
            .map(|v| String::from_utf8_lossy(v).into_owned())
    }

    /// Value with `tag`, or [`DecodeError::MissingTlv`].
    pub fn require(&self, tag: u16) -> Result<&[u8]> {
        self.get(tag).ok_or(DecodeError::MissingTlv(tag))
    }

    /// Appends a TLV.
    pub fn push(&mut self, tlv: Tlv) -> &mut Self {
        self.0.push(tlv);
        self
    }

    /// Replaces every TLV with `tlv.tag` by `tlv`, or appends it.
    pub fn set(&mut self, tlv: Tlv) -> &mut Self {
        self.remove(tlv.tag);
        self.push(tlv)
    }

    /// Removes every TLV with `tag`.
    pub fn remove(&mut self, tag: u16) -> &mut Self {
        self.0.retain(|t| t.tag != tag);
        self
    }

    /// Iterates over the TLVs in order.
    pub fn iter(&self) -> core::slice::Iter<'_, Tlv> {
        self.0.iter()
    }

    /// Number of TLVs.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Decodes TLVs until the input ends.
    pub fn decode_rest(r: &mut Reader<'_>) -> Result<Self> {
        let mut list = Vec::new();
        while !r.is_empty() {
            list.push(Tlv::decode(r)?);
        }
        Ok(Self(list))
    }

    /// Decodes a list that starts with a big-endian `u16` count of TLVs.
    pub fn decode_counted(r: &mut Reader<'_>) -> Result<Self> {
        let count = r.u16_be()?;
        (0..count)
            .map(|_| Tlv::decode(r))
            .collect::<Result<_>>()
            .map(Self)
    }

    /// Decodes a list that starts with a big-endian `u16` byte length.
    pub fn decode_len_prefixed(r: &mut Reader<'_>) -> Result<Self> {
        let block = r.u16_be_prefixed()?;
        Self::decode_rest(&mut Reader::new(block))
    }

    /// Encodes the TLVs with no prefix.
    pub fn encode(&self, w: &mut Writer) {
        for tlv in &self.0 {
            tlv.encode(w);
        }
    }

    /// Encodes the TLVs after a `u16` count.
    pub fn encode_counted(&self, w: &mut Writer) {
        w.u16_be(u16::try_from(self.0.len()).unwrap_or(u16::MAX));
        self.encode(w);
    }

    /// Encodes the TLVs after a `u16` byte length.
    pub fn encode_len_prefixed(&self, w: &mut Writer) {
        w.with_u16_be_len(|w| self.encode(w));
    }
}

impl FromIterator<Tlv> for TlvList {
    fn from_iter<I: IntoIterator<Item = Tlv>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl From<Vec<Tlv>> for TlvList {
    fn from(v: Vec<Tlv>) -> Self {
        Self(v)
    }
}

impl<'a> IntoIterator for &'a TlvList {
    type Item = &'a Tlv;
    type IntoIter = core::slice::Iter<'a, Tlv>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_counted_list() {
        let list: TlvList = [Tlv::u16(1, 7), Tlv::flag(2)].into_iter().collect();
        let mut w = Writer::new();
        list.encode_counted(&mut w);
        let bytes = w.into_vec();
        let decoded = TlvList::decode_counted(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(decoded, list);
        assert_eq!(decoded.get_u16(1), Some(7));
        assert!(decoded.contains(2));
    }

    #[test]
    fn set_replaces_existing_tag() {
        let mut list = TlvList::new();
        list.push(Tlv::u16(1, 1))
            .push(Tlv::u16(1, 2))
            .set(Tlv::u16(1, 3));
        assert_eq!(list.len(), 1);
        assert_eq!(list.get_u16(1), Some(3));
    }
}
