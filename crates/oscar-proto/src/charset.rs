//! Text encodings.
//!
//! OSCAR predates UTF-8. Text arrives in one of three forms:
//!
//! * UTF-16 big-endian, tagged as Unicode;
//! * bytes tagged ASCII or "Latin-1", which in practice hold either UTF-8 (from
//!   modern clients) or a regional 8-bit charset such as Windows-1251;
//! * ICQ directory strings, untagged, with the same two possibilities.
//!
//! The rule used throughout: bytes that are valid UTF-8 are UTF-8, anything
//! else is decoded with the configured [`LegacyCharset`]. This matches what
//! open-oscar-server does.

use encoding_rs::{Encoding, WINDOWS_1251, WINDOWS_1252};

use crate::consts::icbm::{ENCODING_ASCII, ENCODING_UNICODE};

/// The 8-bit charset that old clients on the server use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LegacyCharset {
    /// Windows-1251, Cyrillic. The default for jimm.online.
    #[default]
    Windows1251,
    /// Windows-1252, a superset of ISO-8859-1.
    Latin1,
}

impl LegacyCharset {
    const fn encoding(self) -> &'static Encoding {
        match self {
            Self::Windows1251 => WINDOWS_1251,
            Self::Latin1 => WINDOWS_1252,
        }
    }

    /// Decodes `bytes`: UTF-8 if valid, otherwise this charset.
    pub fn decode(self, bytes: &[u8]) -> String {
        let bytes = trim_nul(bytes);
        match core::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => self
                .encoding()
                .decode_without_bom_handling(bytes)
                .0
                .into_owned(),
        }
    }
}

/// Decodes message text given its ICBM charset tag.
pub fn decode_message(charset: u16, bytes: &[u8], legacy: LegacyCharset) -> String {
    if charset == ENCODING_UNICODE {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_be_bytes(c))
            .collect();
        let text = String::from_utf16_lossy(&units);
        return text.trim_end_matches('\0').to_owned();
    }
    legacy.decode(bytes)
}

/// Encodes message text: plain ASCII stays ASCII, anything else becomes
/// UTF-16BE, which every ICQ client since 2003 can display.
///
/// Returns the charset tag and the bytes.
pub fn encode_message(text: &str) -> (u16, Vec<u8>) {
    if text.is_ascii() {
        return (ENCODING_ASCII, text.as_bytes().to_vec());
    }
    let bytes = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
    (ENCODING_UNICODE, bytes)
}

fn trim_nul(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    &bytes[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_is_kept() {
        assert_eq!(
            LegacyCharset::Windows1251.decode("привет".as_bytes()),
            "привет"
        );
    }

    #[test]
    fn cp1251_is_decoded() {
        // "Да" in Windows-1251
        assert_eq!(LegacyCharset::Windows1251.decode(&[0xC4, 0xE0]), "Да");
    }

    #[test]
    fn unicode_round_trip() {
        let (charset, bytes) = encode_message("Привет 👋");
        assert_eq!(charset, ENCODING_UNICODE);
        assert_eq!(
            decode_message(charset, &bytes, LegacyCharset::default()),
            "Привет 👋"
        );
    }

    #[test]
    fn ascii_stays_ascii() {
        assert_eq!(encode_message("hi"), (ENCODING_ASCII, b"hi".to_vec()));
    }
}
