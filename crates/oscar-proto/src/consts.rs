//! Protocol numbers. Names follow the open-oscar-server `wire` package so
//! that the two code bases can be read side by side.

/// Food groups (SNAC families).
pub mod family {
    /// Connection-level service.
    pub const OSERVICE: u16 = 0x0001;
    /// User profiles and capabilities.
    pub const LOCATE: u16 = 0x0002;
    /// Presence of buddies.
    pub const BUDDY: u16 = 0x0003;
    /// Instant messages.
    pub const ICBM: u16 = 0x0004;
    /// Permit and deny lists (pre-feedbag).
    pub const PERMIT_DENY: u16 = 0x0009;
    /// Buddy icons and other assets.
    pub const BART: u16 = 0x0010;
    /// Server-stored contact list.
    pub const FEEDBAG: u16 = 0x0013;
    /// ICQ directory and offline messages.
    pub const ICQ: u16 = 0x0015;
    /// MD5 login.
    pub const BUCP: u16 = 0x0017;
}

/// Subtypes of [`family::OSERVICE`].
pub mod oservice {
    /// Error.
    pub const ERR: u16 = 0x0001;
    /// Client finished signing on.
    pub const CLIENT_ONLINE: u16 = 0x0002;
    /// Server lists its food groups.
    pub const HOST_ONLINE: u16 = 0x0003;
    /// Ask for rate limits.
    pub const RATE_PARAMS_QUERY: u16 = 0x0006;
    /// Rate limits.
    pub const RATE_PARAMS_REPLY: u16 = 0x0007;
    /// Subscribe to rate limit changes.
    pub const RATE_PARAMS_SUB_ADD: u16 = 0x0008;
    /// Rate limit changed.
    pub const RATE_PARAM_CHANGE: u16 = 0x000A;
    /// Ask for own user info.
    pub const USER_INFO_QUERY: u16 = 0x000E;
    /// Own user info.
    pub const USER_INFO_UPDATE: u16 = 0x000F;
    /// Someone warned this user.
    pub const EVIL_NOTIFICATION: u16 = 0x0010;
    /// Report idle time.
    pub const IDLE_NOTIFICATION: u16 = 0x0011;
    /// Message of the day.
    pub const MOTD: u16 = 0x0013;
    /// Client food group versions.
    pub const CLIENT_VERSIONS: u16 = 0x0017;
    /// Server food group versions.
    pub const HOST_VERSIONS: u16 = 0x0018;
    /// Set status and other own fields.
    pub const SET_USER_INFO_FIELDS: u16 = 0x001E;
    /// Own BART (icon) info changed.
    pub const BART_REPLY: u16 = 0x0021;
}

/// Subtypes of [`family::BUDDY`].
pub mod buddy {
    /// Watch users until the connection ends.
    pub const ADD_BUDDIES: u16 = 0x0004;
    /// Buddy came online or changed status.
    pub const ARRIVED: u16 = 0x000B;
    /// Buddy went offline.
    pub const DEPARTED: u16 = 0x000C;
}

/// Subtypes of [`family::ICBM`].
pub mod icbm {
    /// Error.
    pub const ERR: u16 = 0x0001;
    /// Set message parameters.
    pub const ADD_PARAMETERS: u16 = 0x0002;
    /// Ask for message parameters.
    pub const PARAMETER_QUERY: u16 = 0x0004;
    /// Message parameters.
    pub const PARAMETER_REPLY: u16 = 0x0005;
    /// Outgoing message.
    pub const CHANNEL_MSG_TO_HOST: u16 = 0x0006;
    /// Incoming message.
    pub const CHANNEL_MSG_TO_CLIENT: u16 = 0x0007;
    /// The recipient's client rejected a message.
    pub const CLIENT_ERR: u16 = 0x000B;
    /// Server accepted a message.
    pub const HOST_ACK: u16 = 0x000C;
    /// Typing notification.
    pub const CLIENT_EVENT: u16 = 0x0014;

    /// Channel of plain instant messages.
    pub const CHANNEL_IM: u16 = 0x0001;
    /// Channel of rendezvous (file transfer, x-status queries).
    pub const CHANNEL_RENDEZVOUS: u16 = 0x0002;
    /// Channel of ICQ-specific messages (auth, URL, contacts).
    pub const CHANNEL_ICQ: u16 = 0x0004;

    /// TLV: message data (fragments).
    pub const TLV_AOL_IM_DATA: u16 = 0x0002;
    /// TLV: ask the server to acknowledge.
    pub const TLV_REQUEST_HOST_ACK: u16 = 0x0003;
    /// TLV: automatic reply.
    pub const TLV_AUTO_RESPONSE: u16 = 0x0004;
    /// TLV: channel 2 and 4 data.
    pub const TLV_DATA: u16 = 0x0005;
    /// TLV: store for offline delivery.
    pub const TLV_STORE: u16 = 0x0006;
    /// TLV: original send time for offline messages.
    pub const TLV_SEND_TIME: u16 = 0x0016;

    /// Text encoding: US-ASCII.
    pub const ENCODING_ASCII: u16 = 0x0000;
    /// Text encoding: UTF-16 big-endian.
    pub const ENCODING_UNICODE: u16 = 0x0002;
    /// Text encoding: legacy 8-bit charset.
    pub const ENCODING_LATIN1: u16 = 0x0003;

    /// Channel 4 message type: plain text.
    pub const MSG_TYPE_PLAIN: u8 = 0x01;
    /// Channel 4 message type: URL.
    pub const MSG_TYPE_URL: u8 = 0x04;
    /// Channel 4 message type: authorization request.
    pub const MSG_TYPE_AUTH_REQ: u8 = 0x06;
    /// Channel 4 message type: authorization denied.
    pub const MSG_TYPE_AUTH_DENY: u8 = 0x07;
    /// Channel 4 message type: authorization granted.
    pub const MSG_TYPE_AUTH_OK: u8 = 0x08;
    /// Channel 4 message type: "you were added".
    pub const MSG_TYPE_ADDED: u8 = 0x0C;
}

/// Subtypes of [`family::BART`].
pub mod bart {
    /// Upload an asset.
    pub const UPLOAD_QUERY: u16 = 0x0002;
    /// Upload result.
    pub const UPLOAD_REPLY: u16 = 0x0003;
    /// Download an asset.
    pub const DOWNLOAD_QUERY: u16 = 0x0004;
    /// Downloaded asset.
    pub const DOWNLOAD_REPLY: u16 = 0x0005;

    /// Asset type: small buddy icon.
    pub const TYPE_BUDDY_ICON_SMALL: u16 = 0x0000;
    /// Asset type: buddy icon.
    pub const TYPE_BUDDY_ICON: u16 = 0x0001;
    /// Asset type: status text.
    pub const TYPE_STATUS_STR: u16 = 0x0002;
    /// Asset type: big buddy icon.
    pub const TYPE_BUDDY_ICON_BIG: u16 = 0x000C;

    /// Flag: the asset was uploaded by a user.
    pub const FLAG_CUSTOM: u8 = 0x01;
    /// Flag: the id carries the data itself (status text).
    pub const FLAG_DATA: u8 = 0x04;
    /// Longest status text the server keeps, in bytes.
    pub const MAX_STATUS_TEXT: usize = 251;
}

/// Subtypes of [`family::FEEDBAG`].
pub mod feedbag {
    /// Error.
    pub const ERR: u16 = 0x0001;
    /// Ask for the whole list.
    pub const QUERY: u16 = 0x0004;
    /// Ask for the list only if it changed since a given time.
    pub const QUERY_IF_MODIFIED: u16 = 0x0005;
    /// The list.
    pub const REPLY: u16 = 0x0006;
    /// Start using the list (activates presence).
    pub const USE: u16 = 0x0007;
    /// Insert items.
    pub const INSERT_ITEM: u16 = 0x0008;
    /// Update items.
    pub const UPDATE_ITEM: u16 = 0x0009;
    /// Delete items.
    pub const DELETE_ITEM: u16 = 0x000A;
    /// Result codes of an insert, update or delete.
    pub const STATUS: u16 = 0x000E;
    /// The list did not change since the given time.
    pub const REPLY_NOT_MODIFIED: u16 = 0x000F;
    /// Begin a batch of changes.
    pub const START_CLUSTER: u16 = 0x0011;
    /// End a batch of changes.
    pub const END_CLUSTER: u16 = 0x0012;
    /// Grant authorization in advance.
    pub const PRE_AUTHORIZE_BUDDY: u16 = 0x0014;
    /// Remove self from someone's list.
    pub const REMOVE_ME: u16 = 0x0016;
    /// Ask a user for authorization.
    pub const REQUEST_AUTHORIZE_TO_HOST: u16 = 0x0018;
    /// Someone asks this user for authorization.
    pub const REQUEST_AUTHORIZE_TO_CLIENT: u16 = 0x0019;
    /// Answer an authorization request.
    pub const RESPOND_AUTHORIZE_TO_HOST: u16 = 0x001A;
    /// Answer to this user's authorization request.
    pub const RESPOND_AUTHORIZE_TO_CLIENT: u16 = 0x001B;
    /// Someone added this user.
    pub const BUDDY_ADDED: u16 = 0x001C;

    /// Item class: buddy.
    pub const CLASS_BUDDY: u16 = 0x0000;
    /// Item class: group.
    pub const CLASS_GROUP: u16 = 0x0001;
    /// Item class: visible-list entry.
    pub const CLASS_PERMIT: u16 = 0x0002;
    /// Item class: invisible-list entry.
    pub const CLASS_DENY: u16 = 0x0003;
    /// Item class: privacy settings.
    pub const CLASS_PDINFO: u16 = 0x0004;
    /// Item class: ignore-list entry.
    pub const CLASS_IGNORE_LIST: u16 = 0x000E;
    /// Item class: own BART asset (icon).
    pub const CLASS_BART: u16 = 0x0014;

    /// Attribute: order of children (`u16` ids).
    pub const ATTR_ORDER: u16 = 0x00C8;
    /// Attribute: privacy mode (`u8`).
    pub const ATTR_PD_MODE: u16 = 0x00CA;
    /// Attribute: privacy mask (`u32`).
    pub const ATTR_PD_MASK: u16 = 0x00CB;
    /// Attribute: BART info.
    pub const ATTR_BART_INFO: u16 = 0x00D5;
    /// Attribute: awaiting authorization.
    pub const ATTR_PENDING: u16 = 0x0066;
    /// Attribute: display name chosen by the owner.
    pub const ATTR_ALIAS: u16 = 0x0131;
    /// Attribute: free-form note.
    pub const ATTR_NOTE: u16 = 0x013C;

    /// Status: success.
    pub const STATUS_OK: u16 = 0x0000;
    /// Status: item not found.
    pub const STATUS_NOT_FOUND: u16 = 0x0002;
    /// Status: item already exists.
    pub const STATUS_ALREADY_EXISTS: u16 = 0x0003;
    /// Status: rejected (e.g. unknown asset).
    pub const STATUS_INVALID: u16 = 0x000A;
    /// Status: list is full.
    pub const STATUS_LIMIT_EXCEEDED: u16 = 0x000C;
    /// Status: the buddy requires authorization.
    pub const STATUS_AUTH_REQUIRED: u16 = 0x000E;
}

/// Subtypes of [`family::ICQ`] and the ICQ meta envelope numbers.
pub mod icq {
    /// Error.
    pub const ERR: u16 = 0x0001;
    /// Request.
    pub const DB_QUERY: u16 = 0x0002;
    /// Reply.
    pub const DB_REPLY: u16 = 0x0003;
    /// TLV carrying the little-endian envelope.
    pub const TLV_METADATA: u16 = 0x0001;

    /// Request: deliver offline messages.
    pub const REQ_OFFLINE_MSGS: u16 = 0x003C;
    /// Request: delete delivered offline messages.
    pub const REQ_DELETE_OFFLINE_MSGS: u16 = 0x003E;
    /// Reply: one offline message.
    pub const REPLY_OFFLINE_MSG: u16 = 0x0041;
    /// Reply: end of offline messages.
    pub const REPLY_OFFLINE_DONE: u16 = 0x0042;
    /// Request: meta (directory) query.
    pub const REQ_META: u16 = 0x07D0;
    /// Reply: meta (directory) reply.
    pub const REPLY_META: u16 = 0x07DA;

    /// Meta request: set basic info.
    pub const META_SET_BASIC_INFO: u16 = 0x03EA;
    /// Meta request: set work info.
    pub const META_SET_WORK_INFO: u16 = 0x03F3;
    /// Meta request: set more info.
    pub const META_SET_MORE_INFO: u16 = 0x03FD;
    /// Meta request: set notes.
    pub const META_SET_NOTES: u16 = 0x0406;
    /// Meta request: set privacy permissions.
    pub const META_SET_PERMISSIONS: u16 = 0x0424;
    /// Meta request: change password.
    pub const META_SET_PASSWORD: u16 = 0x042E;
    /// Meta request: full user info.
    pub const META_FULL_INFO: u16 = 0x04B2;
    /// Meta request: short user info.
    pub const META_SHORT_INFO: u16 = 0x04BA;
    /// Meta request: search by name.
    pub const META_SEARCH_BY_DETAILS: u16 = 0x0515;
    /// Meta request: search by UIN.
    pub const META_SEARCH_BY_UIN: u16 = 0x051F;
    /// Meta request: search by e-mail.
    pub const META_SEARCH_BY_EMAIL: u16 = 0x0529;
    /// Meta request: White Pages search, criteria as TLVs.
    pub const META_SEARCH_WHITE_PAGES2: u16 = 0x055F;
    /// White Pages TLV: UIN, `u32` little-endian.
    pub const WP_TLV_UIN: u16 = 0x0136;
    /// White Pages TLV: first name.
    pub const WP_TLV_FIRST_NAME: u16 = 0x0140;
    /// White Pages TLV: last name.
    pub const WP_TLV_LAST_NAME: u16 = 0x014A;
    /// White Pages TLV: nickname.
    pub const WP_TLV_NICKNAME: u16 = 0x0154;
    /// White Pages TLV: e-mail.
    pub const WP_TLV_EMAIL: u16 = 0x015E;
    /// White Pages TLV: home city.
    pub const WP_TLV_CITY: u16 = 0x0190;
    /// White Pages TLV: a keyword matched against every profile text.
    pub const WP_TLV_KEYWORD: u16 = 0x0226;
    /// White Pages TLV: only users online now, `u8`.
    pub const WP_TLV_ONLINE_ONLY: u16 = 0x0230;

    /// Meta reply: set basic info done.
    pub const META_REPLY_SET_BASIC_INFO: u16 = 0x0064;
    /// Meta reply: set work info done.
    pub const META_REPLY_SET_WORK_INFO: u16 = 0x006E;
    /// Meta reply: set more info done.
    pub const META_REPLY_SET_MORE_INFO: u16 = 0x0078;
    /// Meta reply: set notes done.
    pub const META_REPLY_SET_NOTES: u16 = 0x0082;
    /// Meta reply: set permissions done.
    pub const META_REPLY_SET_PERMISSIONS: u16 = 0x00A0;
    /// Meta reply: change password done.
    pub const META_REPLY_SET_PASSWORD: u16 = 0x00AA;
    /// Meta reply: basic info.
    pub const META_REPLY_BASIC_INFO: u16 = 0x00C8;
    /// Meta reply: work info.
    pub const META_REPLY_WORK_INFO: u16 = 0x00D2;
    /// Meta reply: more info.
    pub const META_REPLY_MORE_INFO: u16 = 0x00DC;
    /// Meta reply: notes.
    pub const META_REPLY_NOTES: u16 = 0x00E6;
    /// Meta reply: extra e-mails.
    pub const META_REPLY_EXT_EMAIL_INFO: u16 = 0x00EB;
    /// Meta reply: interests.
    pub const META_REPLY_INTERESTS: u16 = 0x00F0;
    /// Meta reply: affiliations.
    pub const META_REPLY_AFFILIATIONS: u16 = 0x00FA;
    /// Meta reply: short info.
    pub const META_REPLY_SHORT_INFO: u16 = 0x0104;
    /// Meta reply: homepage category.
    pub const META_REPLY_HOMEPAGE_CAT: u16 = 0x010E;
    /// Meta reply: one search hit, more follow.
    pub const META_REPLY_USER_FOUND: u16 = 0x01A4;
    /// Meta reply: last search hit.
    pub const META_REPLY_LAST_USER_FOUND: u16 = 0x01AE;

    /// Status byte: success.
    pub const STATUS_OK: u8 = 0x0A;
    /// Status byte: refused or nothing found.
    pub const STATUS_FAIL: u8 = 0x32;
    /// Status byte: server error.
    pub const STATUS_ERR: u8 = 0x14;
}

/// Subtypes of [`family::BUCP`] and login TLV tags.
pub mod bucp {
    /// Error.
    pub const ERR: u16 = 0x0001;
    /// Login with an MD5 hash.
    pub const LOGIN_REQUEST: u16 = 0x0002;
    /// Login result.
    pub const LOGIN_RESPONSE: u16 = 0x0003;
    /// Ask for a hash key.
    pub const CHALLENGE_REQUEST: u16 = 0x0006;
    /// Hash key.
    pub const CHALLENGE_RESPONSE: u16 = 0x0007;

    /// TLV: screen name or UIN.
    pub const TLV_SCREEN_NAME: u16 = 0x0001;
    /// TLV: client identity string.
    pub const TLV_CLIENT_IDENTITY: u16 = 0x0003;
    /// TLV: BOS server address (`host:port`).
    pub const TLV_RECONNECT_HERE: u16 = 0x0005;
    /// TLV: cookie for the BOS server.
    pub const TLV_AUTH_COOKIE: u16 = 0x0006;
    /// TLV: error code.
    pub const TLV_ERROR_SUBCODE: u16 = 0x0008;
    /// TLV: error description URL.
    pub const TLV_ERROR_URL: u16 = 0x0004;
    /// TLV: MD5 password hash.
    pub const TLV_PASSWORD_HASH: u16 = 0x0025;
    /// TLV: the hash uses the "strong" scheme (`md5(password)`).
    pub const TLV_USE_STRONG_HASH: u16 = 0x004C;
    /// TLV: client id number.
    pub const TLV_CLIENT_ID: u16 = 0x0016;
    /// TLV: client major version.
    pub const TLV_CLIENT_MAJOR: u16 = 0x0017;
    /// TLV: client minor version.
    pub const TLV_CLIENT_MINOR: u16 = 0x0018;
    /// TLV: client lesser version.
    pub const TLV_CLIENT_LESSER: u16 = 0x0019;
    /// TLV: client build.
    pub const TLV_CLIENT_BUILD: u16 = 0x001A;
    /// TLV: client distribution number.
    pub const TLV_CLIENT_DISTRIBUTION: u16 = 0x0014;
    /// TLV: language.
    pub const TLV_LANGUAGE: u16 = 0x000F;
    /// TLV: country.
    pub const TLV_COUNTRY: u16 = 0x000E;
    /// TLV: multi-connection support (`u8`).
    pub const TLV_MULTI_CONN_FLAGS: u16 = 0x004A;
    /// Multi-connection flag: one session per account; a new login replaces
    /// the old one, which gets a signoff with a reason.
    pub const MULTI_CONN_SINGLE: u8 = 0x03;
}

/// TLV tags of the user info block sent with presence.
pub mod user_info {
    /// User class flags (`u16`).
    pub const USER_FLAGS: u16 = 0x0001;
    /// Signon time (`u32`, Unix seconds).
    pub const SIGNON_TOD: u16 = 0x0003;
    /// Idle minutes (`u16`).
    pub const IDLE_TIME: u16 = 0x0004;
    /// Member since (`u32`, Unix seconds).
    pub const MEMBER_SINCE: u16 = 0x0005;
    /// ICQ status (`u32`: flags << 16 | status).
    pub const STATUS: u16 = 0x0006;
    /// External IP (`u32`).
    pub const EXTERNAL_IP: u16 = 0x000A;
    /// Direct-connection info, with client fingerprints.
    pub const DC_INFO: u16 = 0x000C;
    /// Capabilities (16-byte UUIDs).
    pub const OSCAR_CAPS: u16 = 0x000D;
    /// Online time (`u32` seconds).
    pub const ONLINE_TIME: u16 = 0x000F;
    /// Short (2-byte) capabilities.
    pub const SHORT_CAPS: u16 = 0x0019;
    /// BART ids (icons, status text).
    pub const BART_INFO: u16 = 0x001D;

    /// User flag: away.
    pub const FLAG_UNAVAILABLE: u16 = 0x0020;
    /// User flag: ICQ user.
    pub const FLAG_ICQ: u16 = 0x0040;
    /// User flag: bot.
    pub const FLAG_BOT: u16 = 0x0400;
}

/// Subtypes of [`family::LOCATE`].
pub mod locate {
    /// Set own profile and capabilities.
    pub const SET_INFO: u16 = 0x0004;
    /// Information about another user.
    pub const USER_INFO_REPLY: u16 = 0x0006;
    /// Ask for information about another user.
    pub const USER_INFO_QUERY2: u16 = 0x0015;
    /// TLV: MIME type of the away message.
    pub const TLV_AWAY_MIME: u16 = 0x0003;
    /// TLV: away message.
    pub const TLV_AWAY_MESSAGE: u16 = 0x0004;
    /// TLV: capability UUIDs.
    pub const TLV_CAPABILITIES: u16 = 0x0005;
    /// Query flag: the away message.
    pub const QUERY_AWAY_MESSAGE: u32 = 0x0000_0002;
}

/// Capability UUIDs a client advertises.
pub mod caps {
    /// The client reads UTF-16 messages. Without it the server converts
    /// incoming text to the legacy charset and drops what does not fit.
    pub const UTF8_MESSAGES: [u8; 16] = [
        0x09, 0x46, 0x13, 0x4E, 0x4C, 0x7F, 0x11, 0xD1, 0x82, 0x22, 0x44, 0x45, 0x53, 0x54, 0x00,
        0x00,
    ];
    /// ICQ server relay (rendezvous over the server).
    pub const ICQ_SERVER_RELAY: [u8; 16] = [
        0x09, 0x46, 0x13, 0x49, 0x4C, 0x7F, 0x11, 0xD1, 0x82, 0x22, 0x44, 0x45, 0x53, 0x54, 0x00,
        0x00,
    ];
}
