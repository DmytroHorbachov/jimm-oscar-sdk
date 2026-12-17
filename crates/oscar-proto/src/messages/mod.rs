//! Typed OSCAR messages.
//!
//! Outgoing messages implement [`Outgoing`]. Incoming SNACs are decoded in one
//! place, [`decode`], into the [`Incoming`] enum, so a client handles the whole
//! protocol with a single `match`.

pub mod auth;
pub mod bart;
pub mod buddy;
pub mod feedbag;
pub mod icbm;
pub mod icq;
pub mod locate;
pub mod oservice;
pub mod relay;
pub mod user_info;

use crate::buf::{Reader, Writer};
use crate::charset::LegacyCharset;
use crate::consts::{
    bart as bart_c, bucp, buddy as buddy_c, family, feedbag as fb, icbm as icbm_c, icq as icq_c,
    locate as loc, oservice as os,
};
use crate::error::Result;
use crate::snac::Header;
use crate::tlv::TlvList;

/// A message the client sends.
pub trait Outgoing {
    /// Food group.
    const FAMILY: u16;
    /// Subtype.
    const SUBTYPE: u16;

    /// Writes the SNAC body.
    fn encode_body(&self, w: &mut Writer);

    /// The SNAC body as bytes.
    fn to_body(&self) -> Vec<u8> {
        let mut w = Writer::new();
        self.encode_body(&mut w);
        w.into_vec()
    }
}

/// Declares an outgoing message with an empty body.
macro_rules! empty_outgoing {
    ($(#[$doc:meta])* $name:ident, $family:expr, $subtype:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
        pub struct $name;

        impl $crate::messages::Outgoing for $name {
            const FAMILY: u16 = $family;
            const SUBTYPE: u16 = $subtype;

            fn encode_body(&self, _: &mut $crate::buf::Writer) {}
        }
    };
}
pub(crate) use empty_outgoing;

/// An error SNAC (subtype `0x0001` of any food group).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnacError {
    /// Food group that reported the error.
    pub family: u16,
    /// Error code.
    pub code: u16,
    /// Extra TLVs, e.g. a sub-code.
    pub tlvs: TlvList,
}

impl SnacError {
    fn decode(family: u16, body: &[u8]) -> Result<Self> {
        let mut r = Reader::new(body);
        let code = r.u16_be()?;
        let tlvs = TlvList::decode_rest(&mut r).unwrap_or_default();
        Ok(Self { family, code, tlvs })
    }
}

/// Every server message the SDK understands.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Incoming {
    /// `0x17/0x07`: hash key for MD5 login.
    ChallengeResponse(auth::ChallengeResponse),
    /// `0x17/0x03`: login result.
    LoginResponse(auth::LoginResponse),
    /// `0x01/0x03`: services this connection supports.
    HostOnline(oservice::HostOnline),
    /// `0x01/0x18`: server versions.
    HostVersions,
    /// `0x01/0x07`: rate limit classes.
    RateParams(oservice::RateParams),
    /// `0x01/0x0A`: a rate limit changed.
    RateChange(oservice::RateChange),
    /// `0x01/0x0F`: own user info.
    SelfInfo(user_info::UserInfo),
    /// `0x01/0x10`: someone warned this user.
    Warned(oservice::Warned),
    /// `0x01/0x13`: message of the day.
    Motd,
    /// `0x01/0x21`: own icon or status text changed.
    SelfBart(Vec<bart::BartId>),
    /// `0x02/0x06`: information about another user.
    UserInfo(locate::UserInfoReply),
    /// `0x03/0x0B`: buddy online or changed.
    BuddyArrived(user_info::UserInfo),
    /// `0x03/0x0C`: buddy offline.
    BuddyDeparted(user_info::UserInfo),
    /// `0x04/0x05`: message parameters.
    IcbmParams,
    /// `0x04/0x07`: incoming message.
    Message(icbm::IncomingMessage),
    /// `0x04/0x0C`: server accepted a message.
    HostAck(icbm::HostAck),
    /// `0x04/0x0B`: recipient's client rejected a message.
    ClientError(icbm::ClientError),
    /// `0x04/0x14`: typing notification.
    Typing(icbm::Typing),
    /// `0x10/0x03`: upload result.
    BartUploaded(bart::UploadReply),
    /// `0x10/0x05`: downloaded asset.
    BartDownloaded(bart::DownloadReply),
    /// `0x13/0x06`: contact list.
    Feedbag(feedbag::FeedbagReply),
    /// `0x13/0x0F`: contact list unchanged.
    FeedbagNotModified {
        /// When the server last changed the list, Unix seconds.
        last_update: u32,
        /// Number of items on the server (modulo 256).
        count: u8,
    },
    /// `0x13/0x0E`: result codes of a change.
    FeedbagStatus(Vec<u16>),
    /// `0x13/0x08`: an item was added from another session or by the server.
    FeedbagInserted(Vec<feedbag::Item>),
    /// `0x13/0x09`: an item was changed from another session or by the server.
    FeedbagUpdated(Vec<feedbag::Item>),
    /// `0x13/0x0A`: an item was removed from another session or by the server.
    FeedbagDeleted(Vec<feedbag::Item>),
    /// `0x13/0x11`: batch of changes begins.
    FeedbagClusterStart,
    /// `0x13/0x12`: batch of changes ends.
    FeedbagClusterEnd,
    /// `0x13/0x19`: someone asks for authorization.
    AuthRequest(feedbag::AuthRequest),
    /// `0x13/0x1B`: answer to an authorization request.
    AuthReply(feedbag::AuthReply),
    /// `0x13/0x1C`: someone added this user.
    BuddyAdded(feedbag::BuddyAdded),
    /// `0x15/0x03`: ICQ directory or offline message reply.
    Icq(icq::Reply),
    /// `xx/0x01`: error.
    Error(SnacError),
    /// Anything else; kept for logging.
    Unknown {
        /// Header of the unknown SNAC.
        header: Header,
    },
}

/// Decodes a server SNAC into [`Incoming`].
pub fn decode(header: &Header, body: &[u8], legacy: LegacyCharset) -> Result<Incoming> {
    use Incoming as I;

    if header.subtype == 0x0001 {
        return SnacError::decode(header.family, body).map(I::Error);
    }

    let mut r = Reader::new(body);
    Ok(match header.kind() {
        (family::BUCP, bucp::CHALLENGE_RESPONSE) => {
            I::ChallengeResponse(auth::ChallengeResponse::decode(&mut r)?)
        }
        (family::BUCP, bucp::LOGIN_RESPONSE) => {
            I::LoginResponse(auth::LoginResponse::decode(&mut r)?)
        }

        (family::OSERVICE, os::HOST_ONLINE) => I::HostOnline(oservice::HostOnline::decode(&mut r)?),
        (family::OSERVICE, os::HOST_VERSIONS) => I::HostVersions,
        (family::OSERVICE, os::RATE_PARAMS_REPLY) => {
            I::RateParams(oservice::RateParams::decode(&mut r)?)
        }
        (family::OSERVICE, os::RATE_PARAM_CHANGE) => {
            I::RateChange(oservice::RateChange::decode(&mut r)?)
        }
        (family::OSERVICE, os::USER_INFO_UPDATE) => {
            I::SelfInfo(user_info::UserInfo::decode(&mut r)?)
        }
        (family::OSERVICE, os::EVIL_NOTIFICATION) => I::Warned(oservice::Warned::decode(&mut r)?),
        (family::OSERVICE, os::MOTD) => I::Motd,
        (family::OSERVICE, os::BART_REPLY) => I::SelfBart(bart::BartId::decode_all(&mut r)?),

        (family::LOCATE, loc::USER_INFO_REPLY) => {
            I::UserInfo(locate::UserInfoReply::decode(&mut r)?)
        }
        (family::BUDDY, buddy_c::ARRIVED) => I::BuddyArrived(user_info::UserInfo::decode(&mut r)?),
        (family::BUDDY, buddy_c::DEPARTED) => {
            I::BuddyDeparted(user_info::UserInfo::decode(&mut r)?)
        }

        (family::ICBM, icbm_c::PARAMETER_REPLY) => I::IcbmParams,
        (family::ICBM, icbm_c::CHANNEL_MSG_TO_CLIENT) => {
            I::Message(icbm::IncomingMessage::decode(&mut r, legacy)?)
        }
        (family::ICBM, icbm_c::HOST_ACK) => I::HostAck(icbm::HostAck::decode(&mut r)?),
        (family::ICBM, icbm_c::CLIENT_ERR) => I::ClientError(icbm::ClientError::decode(&mut r)?),
        (family::ICBM, icbm_c::CLIENT_EVENT) => I::Typing(icbm::Typing::decode(&mut r)?),

        (family::BART, bart_c::UPLOAD_REPLY) => I::BartUploaded(bart::UploadReply::decode(&mut r)?),
        (family::BART, bart_c::DOWNLOAD_REPLY) => {
            I::BartDownloaded(bart::DownloadReply::decode(&mut r)?)
        }

        (family::FEEDBAG, fb::REPLY) => I::Feedbag(feedbag::FeedbagReply::decode(&mut r, legacy)?),
        (family::FEEDBAG, fb::REPLY_NOT_MODIFIED) => I::FeedbagNotModified {
            last_update: r.u32_be().unwrap_or(0),
            count: r.u8().unwrap_or(0),
        },
        (family::FEEDBAG, fb::STATUS) => I::FeedbagStatus(feedbag::decode_status(&mut r)?),
        (family::FEEDBAG, fb::INSERT_ITEM) => {
            I::FeedbagInserted(feedbag::Item::decode_all(&mut r, legacy)?)
        }
        (family::FEEDBAG, fb::UPDATE_ITEM) => {
            I::FeedbagUpdated(feedbag::Item::decode_all(&mut r, legacy)?)
        }
        (family::FEEDBAG, fb::DELETE_ITEM) => {
            I::FeedbagDeleted(feedbag::Item::decode_all(&mut r, legacy)?)
        }
        (family::FEEDBAG, fb::START_CLUSTER) => I::FeedbagClusterStart,
        (family::FEEDBAG, fb::END_CLUSTER) => I::FeedbagClusterEnd,
        (family::FEEDBAG, fb::REQUEST_AUTHORIZE_TO_CLIENT) => {
            I::AuthRequest(feedbag::AuthRequest::decode(&mut r, legacy)?)
        }
        (family::FEEDBAG, fb::RESPOND_AUTHORIZE_TO_CLIENT) => {
            I::AuthReply(feedbag::AuthReply::decode(&mut r, legacy)?)
        }
        (family::FEEDBAG, fb::BUDDY_ADDED) => I::BuddyAdded(feedbag::BuddyAdded::decode(&mut r)?),

        (family::ICQ, icq_c::DB_REPLY) => I::Icq(icq::Reply::decode(&mut r)?),

        _ => I::Unknown { header: *header },
    })
}
