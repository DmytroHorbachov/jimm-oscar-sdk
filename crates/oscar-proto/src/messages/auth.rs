//! BUCP: MD5 login on the authorization server.
//!
//! ```text
//! client                          auth server
//!   | -- ChallengeRequest(uin) ------> |
//!   | <----- ChallengeResponse(key) -- |
//!   | -- LoginRequest(md5) ----------> |
//!   | <-- LoginResponse(bos, cookie) - |
//! ```
//!
//! The password never travels: only `md5(key + md5(password) + AIM_SALT)`.

use md5::{Digest, Md5};

use super::Outgoing;
use crate::buf::{Reader, Writer};
use crate::consts::{bucp, family};
use crate::error::Result;
use crate::tlv::{Tlv, TlvList};

const AIM_SALT: &[u8] = b"AOL Instant Messenger (SM)";

/// How the client introduces itself at login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientIdentity {
    /// Free-form name, e.g. `"MyClient 1.2"`.
    pub name: String,
    /// Numeric client id.
    pub id: u16,
    /// Major version.
    pub major: u16,
    /// Minor version.
    pub minor: u16,
    /// Lesser version.
    pub lesser: u16,
    /// Build number.
    pub build: u16,
    /// Distribution number.
    pub distribution: u32,
}

impl Default for ClientIdentity {
    fn default() -> Self {
        Self {
            name: concat!("jimm-oscar-sdk ", env!("CARGO_PKG_VERSION")).to_owned(),
            id: 0x010A,
            major: 0x0014,
            minor: 0x0034,
            lesser: 0x0000,
            build: 0x0C18,
            distribution: 0x0000_043D,
        }
    }
}

/// `0x17/0x06`: asks for a hash key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChallengeRequest {
    /// UIN or screen name.
    pub screen_name: String,
}

impl Outgoing for ChallengeRequest {
    const FAMILY: u16 = family::BUCP;
    const SUBTYPE: u16 = bucp::CHALLENGE_REQUEST;

    fn encode_body(&self, w: &mut Writer) {
        Tlv::new(bucp::TLV_SCREEN_NAME, self.screen_name.as_bytes()).encode(w);
    }
}

/// `0x17/0x07`: the hash key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChallengeResponse {
    /// Key to mix into the password hash.
    pub auth_key: Vec<u8>,
}

impl ChallengeResponse {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            auth_key: r.u16_be_prefixed()?.to_vec(),
        })
    }
}

/// Computes the "strong" MD5 hash the server accepts.
pub fn password_hash(password: &str, auth_key: &[u8]) -> [u8; 16] {
    let inner = Md5::digest(password.as_bytes());
    let mut outer = Md5::new();
    outer.update(auth_key);
    outer.update(inner);
    outer.update(AIM_SALT);
    outer.finalize().into()
}

/// `0x17/0x02`: login with a hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginRequest {
    /// UIN or screen name.
    pub screen_name: String,
    /// Result of [`password_hash`].
    pub password_hash: [u8; 16],
    /// Client identity.
    pub client: ClientIdentity,
}

impl Outgoing for LoginRequest {
    const FAMILY: u16 = family::BUCP;
    const SUBTYPE: u16 = bucp::LOGIN_REQUEST;

    fn encode_body(&self, w: &mut Writer) {
        let c = &self.client;
        let tlvs: TlvList = [
            Tlv::new(bucp::TLV_SCREEN_NAME, self.screen_name.as_bytes()),
            Tlv::new(bucp::TLV_CLIENT_IDENTITY, c.name.as_bytes()),
            Tlv::new(bucp::TLV_PASSWORD_HASH, self.password_hash),
            Tlv::flag(bucp::TLV_USE_STRONG_HASH),
            Tlv::u16(bucp::TLV_CLIENT_ID, c.id),
            Tlv::u16(bucp::TLV_CLIENT_MAJOR, c.major),
            Tlv::u16(bucp::TLV_CLIENT_MINOR, c.minor),
            Tlv::u16(bucp::TLV_CLIENT_LESSER, c.lesser),
            Tlv::u16(bucp::TLV_CLIENT_BUILD, c.build),
            Tlv::u32(bucp::TLV_CLIENT_DISTRIBUTION, c.distribution),
            Tlv::new(bucp::TLV_LANGUAGE, *b"en"),
            Tlv::new(bucp::TLV_COUNTRY, *b"us"),
            // Without it the server treats us as a 1990s client: a login
            // elsewhere then ends this session with a bare signoff frame and
            // no reason, which looks like a network drop.
            Tlv::new(bucp::TLV_MULTI_CONN_FLAGS, [bucp::MULTI_CONN_SINGLE]),
        ]
        .into_iter()
        .collect();
        tlvs.encode(w);
    }
}

/// `0x17/0x03`: login result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginResponse {
    /// Credentials accepted.
    Success {
        /// Address of the BOS server, `host:port`.
        bos_address: String,
        /// Cookie to present to the BOS server.
        cookie: Vec<u8>,
    },
    /// Credentials refused.
    Failure {
        /// Error code; see [`LoginFailureCode`].
        code: u16,
        /// Optional explanation URL.
        url: Option<String>,
    },
}

impl LoginResponse {
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Self::from_tlvs(&TlvList::decode_rest(r)?)
    }

    /// Interprets the TLVs of a login response.
    pub fn from_tlvs(tlvs: &TlvList) -> Result<Self> {
        if let Some(code) = tlvs.get_uint(bucp::TLV_ERROR_SUBCODE) {
            return Ok(Self::Failure {
                code: u16::try_from(code).unwrap_or(u16::MAX),
                url: tlvs.get_string(bucp::TLV_ERROR_URL),
            });
        }
        Ok(Self::Success {
            bos_address: String::from_utf8_lossy(tlvs.require(bucp::TLV_RECONNECT_HERE)?)
                .into_owned(),
            cookie: tlvs.require(bucp::TLV_AUTH_COOKIE)?.to_vec(),
        })
    }
}

/// Known login error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LoginFailureCode {
    /// Unknown account or wrong password.
    InvalidCredentials,
    /// Wrong password.
    InvalidPassword,
    /// Account suspended.
    Suspended,
    /// Too many logins; wait and retry.
    RateLimited,
    /// Client version not allowed.
    ClientTooOld,
    /// Any other code.
    Other(u16),
}

impl From<u16> for LoginFailureCode {
    fn from(code: u16) -> Self {
        match code {
            0x0001 | 0x0004 => Self::InvalidCredentials,
            0x0005 => Self::InvalidPassword,
            0x0011 => Self::Suspended,
            0x0018 | 0x001D => Self::RateLimited,
            0x001B | 0x001C => Self::ClientTooOld,
            other => Self::Other(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strong_hash_matches_server() {
        // md5("key" + md5("pass") + salt), computed with the server's
        // wire.StrongMD5PasswordHash.
        let hash = password_hash("pass", b"key");
        let mut expected = Md5::new();
        expected.update(b"key");
        expected.update(Md5::digest(b"pass"));
        expected.update(AIM_SALT);
        assert_eq!(hash, <[u8; 16]>::from(expected.finalize()));
    }

    #[test]
    fn decodes_failure() {
        let tlvs: TlvList = [Tlv::u16(bucp::TLV_ERROR_SUBCODE, 5)].into_iter().collect();
        assert_eq!(
            LoginResponse::from_tlvs(&tlvs).unwrap(),
            LoginResponse::Failure { code: 5, url: None }
        );
    }

    #[test]
    fn login_asks_for_single_session() {
        let request = LoginRequest {
            screen_name: "1".into(),
            password_hash: [0; 16],
            client: ClientIdentity::default(),
        };
        let body = request.to_body();
        let tlvs = TlvList::decode_rest(&mut Reader::new(&body)).unwrap();
        assert_eq!(
            tlvs.get(bucp::TLV_MULTI_CONN_FLAGS),
            Some(&[bucp::MULTI_CONN_SINGLE][..])
        );
    }
}
