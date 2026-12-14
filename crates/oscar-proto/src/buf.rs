//! Zero-copy byte reader and a growable writer.
//!
//! OSCAR is big-endian, except for the ICQ meta envelope inside SNAC `0x15`,
//! which is little-endian. Both orders are provided, with explicit names, so
//! that the byte order is visible at every call site.

use crate::error::{DecodeError, Result};

/// Reads values from a borrowed byte slice without copying.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Creates a reader over `buf`.
    pub const fn new(buf: &'a [u8]) -> Self {
        Self { buf }
    }

    /// Number of bytes left.
    pub const fn remaining(&self) -> usize {
        self.buf.len()
    }

    /// Whether every byte has been read.
    pub const fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Reads exactly `n` bytes.
    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.buf.len() < n {
            return Err(DecodeError::UnexpectedEof {
                needed: n - self.buf.len(),
            });
        }
        let (head, tail) = self.buf.split_at(n);
        self.buf = tail;
        Ok(head)
    }

    /// Reads a fixed-size array.
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let bytes = self.bytes(N)?;
        let mut out = [0; N];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    /// Skips `n` bytes.
    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.bytes(n).map(drop)
    }

    /// Takes every remaining byte.
    pub fn rest(&mut self) -> &'a [u8] {
        core::mem::take(&mut self.buf)
    }

    /// Reads one byte.
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    /// Reads a big-endian `u16`.
    pub fn u16_be(&mut self) -> Result<u16> {
        self.array().map(u16::from_be_bytes)
    }

    /// Reads a big-endian `u32`.
    pub fn u32_be(&mut self) -> Result<u32> {
        self.array().map(u32::from_be_bytes)
    }

    /// Reads a big-endian `u64`.
    pub fn u64_be(&mut self) -> Result<u64> {
        self.array().map(u64::from_be_bytes)
    }

    /// Reads a little-endian `u16`.
    pub fn u16_le(&mut self) -> Result<u16> {
        self.array().map(u16::from_le_bytes)
    }

    /// Reads a little-endian `u32`.
    pub fn u32_le(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    /// Reads a blob prefixed by a one-byte length.
    pub fn u8_prefixed(&mut self) -> Result<&'a [u8]> {
        let len = self.u8()?;
        self.bytes(usize::from(len))
    }

    /// Reads a blob prefixed by a big-endian two-byte length.
    pub fn u16_be_prefixed(&mut self) -> Result<&'a [u8]> {
        let len = self.u16_be()?;
        self.bytes(usize::from(len))
    }

    /// Reads a blob prefixed by a little-endian two-byte length.
    pub fn u16_le_prefixed(&mut self) -> Result<&'a [u8]> {
        let len = self.u16_le()?;
        self.bytes(usize::from(len))
    }

    /// Reads an ICQ string: little-endian length that counts a trailing NUL,
    /// which is stripped from the result.
    pub fn icq_string(&mut self) -> Result<&'a [u8]> {
        let raw = self.u16_le_prefixed()?;
        Ok(raw.strip_suffix(&[0]).unwrap_or(raw))
    }
}

/// Builds a byte buffer. Methods chain, and length prefixes are written by
/// closures so that a prefix can never disagree with its content.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    /// Creates an empty writer.
    pub const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Creates an empty writer with room for `capacity` bytes.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    /// Returns the written bytes.
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    /// Number of bytes written so far.
    pub const fn len(&self) -> usize {
        self.buf.len()
    }

    /// Whether nothing has been written yet.
    pub const fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Appends raw bytes.
    pub fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(bytes);
        self
    }

    /// Appends one byte.
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }

    /// Appends a big-endian `u16`.
    pub fn u16_be(&mut self, v: u16) -> &mut Self {
        self.bytes(&v.to_be_bytes())
    }

    /// Appends a big-endian `u32`.
    pub fn u32_be(&mut self, v: u32) -> &mut Self {
        self.bytes(&v.to_be_bytes())
    }

    /// Appends a big-endian `u64`.
    pub fn u64_be(&mut self, v: u64) -> &mut Self {
        self.bytes(&v.to_be_bytes())
    }

    /// Appends a little-endian `u16`.
    pub fn u16_le(&mut self, v: u16) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }

    /// Appends a little-endian `u32`.
    pub fn u32_le(&mut self, v: u32) -> &mut Self {
        self.bytes(&v.to_le_bytes())
    }

    /// Appends `bytes` after a one-byte length. Longer input is truncated to
    /// 255 bytes, the most the prefix can express.
    pub fn u8_prefixed(&mut self, bytes: &[u8]) -> &mut Self {
        let bytes = &bytes[..bytes.len().min(usize::from(u8::MAX))];
        self.u8(u8::try_from(bytes.len()).unwrap_or(u8::MAX))
            .bytes(bytes)
    }

    /// Appends `bytes` after a big-endian two-byte length, truncated to fit.
    pub fn u16_be_prefixed(&mut self, bytes: &[u8]) -> &mut Self {
        let bytes = &bytes[..bytes.len().min(usize::from(u16::MAX))];
        self.u16_be(u16::try_from(bytes.len()).unwrap_or(u16::MAX))
            .bytes(bytes)
    }

    /// Appends an ICQ string: little-endian length, bytes, trailing NUL.
    pub fn icq_string(&mut self, bytes: &[u8]) -> &mut Self {
        let bytes = &bytes[..bytes.len().min(usize::from(u16::MAX) - 1)];
        self.u16_le(u16::try_from(bytes.len() + 1).unwrap_or(u16::MAX))
            .bytes(bytes)
            .u8(0)
    }

    /// Writes whatever `f` produces after a big-endian two-byte length.
    pub fn with_u16_be_len(&mut self, f: impl FnOnce(&mut Self)) -> &mut Self {
        self.with_len(f, |w, len| {
            w[..2].copy_from_slice(&len.to_be_bytes());
        })
    }

    /// Writes whatever `f` produces after a little-endian two-byte length.
    pub fn with_u16_le_len(&mut self, f: impl FnOnce(&mut Self)) -> &mut Self {
        self.with_len(f, |w, len| {
            w[..2].copy_from_slice(&len.to_le_bytes());
        })
    }

    fn with_len(
        &mut self,
        f: impl FnOnce(&mut Self),
        patch: impl FnOnce(&mut [u8], u16),
    ) -> &mut Self {
        let start = self.buf.len();
        self.buf.extend_from_slice(&[0, 0]);
        f(self);
        let len = u16::try_from(self.buf.len() - start - 2).unwrap_or(u16::MAX);
        patch(&mut self.buf[start..], len);
        self
    }
}

impl AsRef<[u8]> for Writer {
    fn as_ref(&self) -> &[u8] {
        &self.buf
    }
}

impl From<Writer> for Vec<u8> {
    fn from(w: Writer) -> Self {
        w.buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_byte_orders() {
        let mut r = Reader::new(&[0x01, 0x02, 0x01, 0x02]);
        assert_eq!(r.u16_be().unwrap(), 0x0102);
        assert_eq!(r.u16_le().unwrap(), 0x0201);
        assert!(r.is_empty());
    }

    #[test]
    fn reports_missing_bytes() {
        let mut r = Reader::new(&[0x00]);
        assert_eq!(r.u32_be(), Err(DecodeError::UnexpectedEof { needed: 3 }));
    }

    #[test]
    fn length_prefix_matches_content() {
        let mut w = Writer::new();
        w.with_u16_be_len(|w| {
            w.u32_be(7).u8(1);
        });
        assert_eq!(w.into_vec(), [0, 5, 0, 0, 0, 7, 1]);
    }

    #[test]
    fn icq_string_round_trip() {
        let mut w = Writer::new();
        w.icq_string(b"hi");
        let bytes = w.into_vec();
        assert_eq!(bytes, [3, 0, b'h', b'i', 0]);
        assert_eq!(Reader::new(&bytes).icq_string().unwrap(), b"hi");
    }
}
