//! Which client a contact uses, how to present as a known client, and the
//! ICQ "extended status" (x-status, mood).
//!
//! Clients reveal themselves through capability UUIDs and, older ones,
//! through the "fingerprint" numbers of their direct-connection info. The
//! detection follows the rules of the J2ME Jimm client and jimmapp.

/// A 16-byte capability UUID.
pub type Capability = [u8; 16];

/// Parses 32 hex digits at compile time.
const fn cap(hex: &str) -> Capability {
    let b = hex.as_bytes();
    assert!(b.len() == 32, "a capability is 32 hex digits");
    let mut out = [0u8; 16];
    let mut i = 0;
    while i < 16 {
        out[i] = (nibble(b[2 * i]) << 4) | nibble(b[2 * i + 1]);
        i += 1;
    }
    out
}

const fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => panic!("not a hex digit"),
    }
}

/// Well-known capabilities.
pub mod caps {
    use super::{Capability, cap};

    /// The client reads UTF-16 messages.
    pub const UTF8_MESSAGES: Capability = cap("0946134E4C7F11D18222444553540000");
    /// ICQ server relay (channel 2 messages).
    pub const SERVER_RELAY: Capability = cap("094613494C7F11D18222444553540000");
    /// Typing notifications.
    pub const TYPING: Capability = cap("563FC8090B6F41BD9F79422609DFA2F3");
    /// Buddy icons.
    pub const AVATAR: Capability = cap("0946134C4C7F11D18222444553540000");
    /// Xtraz (x-status text by request).
    pub const XTRAZ: Capability = cap("1A093C6CD7FD4EC59D51A6474E34F5A0");
    /// Direct connections.
    pub const DIRECT: Capability = cap("094613444C7F11D18222444553540000");
    /// Rich text.
    pub const RICH_TEXT: Capability = cap("97B12751243C4334AD22D6ABF73F1492");
    /// AIM file transfer.
    pub const AIM_FILE: Capability = cap("094613434C7F11D18222444553540000");
    /// "Is ICQ Lite".
    pub const ICQ_LITE: Capability = cap("178C2D9BDAA545BB8DDBF3BDBD53A10A");
    /// ICQ 6.
    pub const ICQ6: Capability = cap("0138CA7B769A491588F213FC00979EA8");
}

// Client-specific capabilities. Some are matched by a prefix only, the
// rest of the UUID carries a version.
const MIRANDA: Capability = cap("4D6972616E64614D0006030000030807");
const QIP: Capability = cap("563FC8090B6F41514950203230303561");
const QIP_PRIVATE: Capability = cap("D3D453198B32403BACC7D1A9E2B5813E");
const QIP_PDA_WINDOWS: Capability = cap("563FC8090B6F41514950202020202021");
const QIP_PDA_SYMBIAN: Capability = cap("51ADD1907204473DA1A149F4A397A41F");
const QIP_INFIUM: Capability = cap("7C737502C3BE4F3EA69F015313431E1A");
const JIMM: Capability = cap("4A696D6D200000000000000000000000");
const KOPETE: Capability = cap("4B6F70657465204943512020000C0002");
const MAC_ICQ: Capability = cap("DD16F20284E611D490DB00104B9B4B7D");
const MCHAT: Capability = cap("6D436861742069637120322E332E306D");
const AND_RQ: Capability = cap("265251696E7369646508080900000000");
const VMICQ: Capability = cap("566D4943512076302E312E3962000000");
const TRILLIAN: Capability = cap("97B12751243C4334AD22D6ABF73F1409");
const TRILLIAN_CRYPT: Capability = cap("F2E7C7F4FEAD4DFBB23536798BDF0000");
const SIM: Capability = cap("53494D20636C69656E74202000000000");
const SIM_OLD: Capability = cap("97B12751243C4334AD22D6ABF73F1400");
const LICQ: Capability = cap("4C69637120636C69656E742000000000");
const IM2: Capability = cap("74EDC33644DF485B8B1C671A1F86099F");
const IS_2001: Capability = cap("2E7A6475FADF4DC8886FEA3595FDB6DF");
const STR_2001_2: Capability = cap("A0E93F374FE9D311BCD20004AC96DD96");
const AIM_ICON: Capability = cap("094613464C7F11D18222444553540000");
const AIM_IM_IMAGE: Capability = cap("094613454C7F11D18222444553540000");
const AIM_CHAT: Capability = cap("748F2420628711D18222444553540000");
const UIM: Capability = cap("A7E40A96B3A0479AB845C9E467C56B1F");
const IM_PLUS: Capability = cap("8ECD90E74F1828F802ECD618A4E9DE68");
const SMAPER: &[u8] = b"Smaper ";
const DI_CHAT: &[u8] = b"D[i]Chat ";
const QUTIM: &[u8] = b"qutim";
/// The 12 bytes that follow a 2-byte short capability.
const SHORT_TAIL: [u8; 12] = [
    0x4C, 0x7F, 0x11, 0xD1, 0x82, 0x22, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00,
];

/// Expands short (2-byte) capabilities, TLV `0x19`, to full UUIDs.
pub fn expand_short_caps(short: &[u8]) -> Vec<Capability> {
    short
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| {
            let mut c = [0u8; 16];
            c[0] = 0x09;
            c[1] = 0x46;
            c[2] = a;
            c[3] = b;
            c[4..].copy_from_slice(&SHORT_TAIL);
            c
        })
        .collect()
}

/// Direct-connection info (user info TLV `0x0C`). Clients put
/// "fingerprint" numbers in it that identify older ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DcInfo {
    /// DC protocol version.
    pub protocol_version: u16,
    /// Fingerprint 1 (the "last info update" field).
    pub fp1: u32,
    /// Fingerprint 2 (the "last ext info update" field).
    pub fp2: u32,
    /// Fingerprint 3 (the "last ext status update" field).
    pub fp3: u32,
}

impl DcInfo {
    /// Length of the encoded block.
    pub const LEN: usize = 37;

    /// Reads the block; `None` if it is too short.
    pub fn decode(b: &[u8]) -> Option<Self> {
        let u32_at = |i: usize| -> Option<u32> {
            Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
        };
        Some(Self {
            protocol_version: u16::from_be_bytes(b.get(9..11)?.try_into().ok()?),
            fp1: u32_at(23)?,
            fp2: u32_at(27)?,
            fp3: u32_at(31)?,
        })
    }

    /// The block as sent in `0x01/0x1E`: no direct connections, so the
    /// address and port are placeholders.
    pub fn encode(&self) -> [u8; Self::LEN] {
        let mut b = [0u8; Self::LEN];
        b[0..4].copy_from_slice(&[0xC0, 0xA8, 0x00, 0x01]); // internal IP
        b[4..8].copy_from_slice(&0xABCD_u32.to_be_bytes()); // port
        b[8] = 0x00; // DC type: none
        b[9..11].copy_from_slice(&self.protocol_version.to_be_bytes());
        b[11..15].copy_from_slice(&0_u32.to_be_bytes()); // cookie
        b[15..19].copy_from_slice(&0x50_u32.to_be_bytes()); // web front port
        b[19..23].copy_from_slice(&3_u32.to_be_bytes()); // client features
        b[23..27].copy_from_slice(&self.fp1.to_be_bytes());
        b[27..31].copy_from_slice(&self.fp2.to_be_bytes());
        b[31..35].copy_from_slice(&self.fp3.to_be_bytes());
        b
    }
}

/// A detected client.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientInfo {
    /// Name, e.g. `QIP` or `Miranda`.
    pub name: String,
    /// Version, when the client tells it.
    pub version: Option<String>,
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the detection returns these directly"
)]
impl ClientInfo {
    fn new(name: &str) -> Option<Self> {
        Some(Self {
            name: name.to_owned(),
            version: None,
        })
    }

    fn with(name: &str, version: Option<String>) -> Option<Self> {
        Some(Self {
            name: name.to_owned(),
            version,
        })
    }
}

/// Finds a capability whose first `len` bytes equal `prefix`.
fn find<'a>(caps: &'a [Capability], prefix: &[u8]) -> Option<&'a Capability> {
    caps.iter().find(|c| c.starts_with(prefix))
}

/// Printable ASCII of `bytes[start..]`, trimmed; `None` if empty.
fn text(bytes: &[u8], start: usize) -> Option<String> {
    let s: String = bytes
        .get(start..)?
        .iter()
        .filter(|b| (0x20..0x7F).contains(*b))
        .map(|&b| char::from(b))
        .collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

/// Guesses the client from its capabilities and direct-connection info.
/// `None` when nothing matches; official clients often say too little.
#[allow(clippy::too_many_lines, reason = "one ordered list of rules")]
pub fn detect(caps: &[Capability], dc: Option<&DcInfo>) -> Option<ClientInfo> {
    if caps.is_empty() && dc.is_none() {
        return None;
    }
    let has = |c: &[u8]| find(caps, c).is_some();
    let block = |c: &[u8]| find(caps, c).copied().unwrap_or_default();
    let (fp1, fp2, fp3, version) =
        dc.map_or((0, 0, 0, 0), |d| (d.fp1, d.fp2, d.fp3, d.protocol_version));
    let fp_zero = fp1 == 0 && fp2 == 0 && fp3 == 0;

    let server_relay = has(&caps::SERVER_RELAY);
    let utf8 = has(&caps::UTF8_MESSAGES);
    let direct = has(&caps::DIRECT);
    let rich_text = has(&caps::RICH_TEXT);
    let typing = has(&caps::TYPING);
    let avatar = has(&caps::AVATAR);
    let xtraz = has(&caps::XTRAZ);
    let aim_file = has(&caps::AIM_FILE);
    let icq_lite = has(&caps::ICQ_LITE);
    let miranda = has(&MIRANDA[..8]);

    if has(&IM_PLUS) {
        return ClientInfo::new("IM+");
    }
    if has(QUTIM) {
        return ClientInfo::new("qutIM");
    }
    if has(SMAPER) {
        return ClientInfo::with("Smaper", text(&block(SMAPER), SMAPER.len()));
    }
    if has(DI_CHAT) {
        return ClientInfo::with("D[i]Chat", text(&block(DI_CHAT), DI_CHAT.len()));
    }
    if has(&QIP_INFIUM) {
        let version =
            (fp1 != 0).then(|| format!("({fp1}){}", if fp2 == 0x0B { " Beta" } else { "" }));
        return ClientInfo::with("QIP Infium", version);
    }
    if has(&QIP_PDA_SYMBIAN) {
        return ClientInfo::new("QIP PDA (Symbian)");
    }
    if has(&QIP_PDA_WINDOWS) {
        return ClientInfo::new("QIP PDA (Windows)");
    }
    if has(&MCHAT[..9]) {
        return ClientInfo::with("mChat", text(&block(&MCHAT[..9]), 0));
    }
    if has(&JIMM[..5]) {
        return ClientInfo::with("Jimm", text(&block(&JIMM[..5]), 5));
    }
    if has(&QIP[..11]) {
        return ClientInfo::with("QIP", text(&block(&QIP[..11]), 11));
    }
    if has(&VMICQ[..5]) {
        return ClientInfo::new("VmICQ");
    }
    if has(&AND_RQ[..9]) {
        return ClientInfo::new("&RQ");
    }
    if (has(&TRILLIAN) || has(&TRILLIAN_CRYPT)) && fp1 == 0x3B75_AC09 {
        return ClientInfo::new("Trillian");
    }
    if has(&IM2) && fp1 == 0x3FF1_9BEB {
        return ClientInfo::new("IM2");
    }
    if has(&SIM[..12]) || has(&SIM_OLD) {
        return ClientInfo::new("SIM");
    }
    if has(&KOPETE[..12]) {
        let b = block(&KOPETE[..12]);
        return ClientInfo::with(
            "Kopete",
            Some(format!("{}.{}.{}.{}", b[12], b[13], b[14], b[15])),
        );
    }
    if has(&LICQ[..12]) {
        let b = block(&LICQ[..12]);
        return ClientInfo::with("Licq", Some(format!("{}.{}.{}", b[12], b[13] % 100, b[14])));
    }
    if has(&AIM_ICON) && aim_file && has(&AIM_IM_IMAGE) {
        return ClientInfo::new("Gaim");
    }
    // Before the UTF-8 rules: those would take a Mac ICQ that also sends
    // the UTF-8 capability for ICQ2GO!.
    if has(&MAC_ICQ) {
        return ClientInfo::new("Mac ICQ");
    }
    if utf8 {
        let mut client = None;
        if dc.is_some() && version == 10 && typing && rich_text {
            client = ClientInfo::new("ICQ 2003b");
        }
        if dc.is_some() && (version == 10 || version == 7) {
            if !server_relay && !direct && fp_zero {
                client = ClientInfo::new("ICQ2GO!");
            }
        } else if fp_zero {
            if rich_text {
                client = ClientInfo::new("ICQ Lite");
                if avatar && xtraz {
                    client = ClientInfo::new(if aim_file {
                        "ICQ Lite v5"
                    } else {
                        "ICQ Lite v4"
                    });
                }
            } else if icq_lite && has(&caps::ICQ6) {
                client = ClientInfo::new("ICQ 6");
            } else if has(&UIM) {
                client = ClientInfo::new("UIM");
            } else if dc.is_some() && !miranda {
                client = ClientInfo::new("Agile Messenger");
            }
        }
        if client.is_some() {
            return client;
        }
    }
    if has(&AIM_CHAT) && !icq_lite {
        return ClientInfo::new("AIM");
    }
    if let Some(dc) = dc {
        let found = by_fingerprint(
            dc,
            &Flags {
                has_caps: !caps.is_empty(),
                miranda,
                server_relay,
                direct,
                utf8,
                rich_text,
                is_2001: has(&IS_2001),
                str_2001_2: has(&STR_2001_2),
            },
        );
        if found.is_some() {
            return found;
        }
    }
    if miranda {
        let b = block(&MIRANDA[..8]);
        return ClientInfo::with(
            "Miranda",
            Some(format!("{}.{}.{}.{}", b[8] & 0x7F, b[9], b[10], b[11])),
        );
    }
    None
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "independent capability checks"
)]
struct Flags {
    has_caps: bool,
    miranda: bool,
    server_relay: bool,
    direct: bool,
    utf8: bool,
    rich_text: bool,
    is_2001: bool,
    str_2001_2: bool,
}

fn dotted(v: u32, top_mask: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        (v >> 24) & top_mask,
        (v >> 16) & 0xFF,
        (v >> 8) & 0xFF,
        v & 0xFF
    )
}

#[allow(clippy::too_many_lines, reason = "one table of fingerprints")]
fn by_fingerprint(dc: &DcInfo, f: &Flags) -> Option<ClientInfo> {
    let DcInfo {
        protocol_version: version,
        fp1,
        fp2,
        fp3,
    } = *dc;
    if fp1 & 0xFF7F_0000 == 0x7D00_0000 {
        let v = fp1 & 0xFFFF;
        let version = if v % 10 == 0 {
            format!("{}.{}", v / 1000, (v / 10) % 100)
        } else {
            format!("{}.{}.{}", v / 1000, (v / 10) % 100, v % 10)
        };
        return ClientInfo::with("Licq", Some(version));
    }
    let found = match fp1 {
        0x7FFF_FFFF if f.miranda => ClientInfo::with("Miranda", Some(dotted(fp2, 0x7F))),
        0xFFFF_FFFF => {
            if fp3 == 0xFFFF_FFFF && fp2 == 0xFFFF_FFFF {
                ClientInfo::new("Gaim")
            } else if fp2 == 0 && fp3 != 0xFFFF_FFFF && version == 7 {
                ClientInfo::new("WebICQ")
            } else if fp2 == 0 && fp3 == 0x3B72_48ED && !f.utf8 && !f.rich_text {
                ClientInfo::new("SPAM:)")
            } else {
                ClientInfo::with("Miranda", Some(dotted(fp2, 0x7F)))
            }
        }
        0xFFFF_FFFE if fp3 == fp1 => ClientInfo::new("Jimm"),
        0xFFFF_FF8F => ClientInfo::new("StrICQ"),
        0xFFFF_FF42 => ClientInfo::new("MICQ"),
        0xFFFF_FFBE => ClientInfo::new("Alicq"),
        0xFFFF_FF7F => ClientInfo::with("&RQ", Some(dotted(fp2, 0xFF))),
        0xFFFF_FFAB => ClientInfo::new("YSM"),
        0x0403_1980 => ClientInfo::new("vICQ"),
        0x3AA7_73EE if fp2 == 0x3AA6_6380 && fp3 == 0x3A87_7A42 => ClientInfo::new("Libicq2000"),
        0x3B75_AC09 => ClientInfo::new("Trillian"),
        0x3BA8_DBAF if version == 2 => ClientInfo::new("StICQ"),
        0x3FF1_9BEB if version == 8 && fp1 == fp3 => ClientInfo::new("IM2"),
        0x4201_F414 if (fp2 & fp3) == fp1 && version == 8 => ClientInfo::new("SPAM:)"),
        0xFFFF_F666 => ClientInfo::with("R&Q", Some(fp2.to_string())),
        _ => None,
    };
    if found.is_some() {
        return found;
    }
    if fp1 != 0 && fp1 == fp3 && fp3 == fp2 && !f.has_caps {
        return ClientInfo::new("vICQ");
    }
    if f.server_relay && f.direct && f.utf8 && f.rich_text {
        return (fp1 != 0 && fp2 != 0 && fp3 != 0)
            .then(|| ClientInfo::new("ICQ 2002a/2003a"))
            .flatten();
    }
    if (f.str_2001_2 || f.server_relay) && f.is_2001 {
        return if fp1 == 0 && fp2 == 0 && fp3 == 0 && version == 0 {
            ClientInfo::new("ICQ for Pocket PC")
        } else {
            ClientInfo::new("ICQ 2001b")
        };
    }
    if version == 7 {
        if f.server_relay && f.direct {
            return if fp1 == 0 && fp2 == 0 && fp3 == 0 {
                ClientInfo::new("&RQ")
            } else {
                ClientInfo::new("ICQ 2000")
            };
        }
        if f.rich_text {
            return ClientInfo::new("Gnome ICQ");
        }
    }
    if fp1 > 0x3500_0000 && fp1 < 0x4000_0000 {
        return match version {
            6 => ClientInfo::new("ICQ 99"),
            7 => ClientInfo::new("ICQ 2000"),
            8 => ClientInfo::new("ICQ 2001b"),
            9 => ClientInfo::new("ICQ Lite"),
            10 => ClientInfo::new("ICQ 2003b"),
            _ => None,
        };
    }
    None
}

/// A client this one can present itself as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum KnownClient {
    /// Jimm.
    Jimm,
    /// Miranda IM.
    Miranda,
    /// QIP 2005.
    Qip2005,
    /// QIP Infium.
    QipInfium,
    /// QIP PDA for Symbian.
    QipPdaSymbian,
    /// QIP PDA for Windows Mobile.
    QipPdaWindows,
    /// ICQ 5.1.
    Icq5,
    /// ICQ 6.
    Icq6,
    /// &RQ.
    AndRq,
    /// R&Q.
    RnQ,
    /// Kopete.
    Kopete,
    /// ICQ for Mac.
    MacIcq,
    /// `StICQ`.
    StIcq,
    /// `VmICQ`.
    VmIcq,
    /// mChat.
    MChat,
}

impl KnownClient {
    /// Every preset.
    pub const ALL: [Self; 15] = [
        Self::Jimm,
        Self::Miranda,
        Self::Qip2005,
        Self::QipInfium,
        Self::QipPdaSymbian,
        Self::QipPdaWindows,
        Self::Icq5,
        Self::Icq6,
        Self::AndRq,
        Self::RnQ,
        Self::Kopete,
        Self::MacIcq,
        Self::StIcq,
        Self::VmIcq,
        Self::MChat,
    ];

    /// Short key for configuration files and the JSON API, e.g. `qip_2005`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Jimm => "jimm",
            Self::Miranda => "miranda",
            Self::Qip2005 => "qip_2005",
            Self::QipInfium => "qip_infium",
            Self::QipPdaSymbian => "qip_pda_symbian",
            Self::QipPdaWindows => "qip_pda_windows",
            Self::Icq5 => "icq_5",
            Self::Icq6 => "icq_6",
            Self::AndRq => "and_rq",
            Self::RnQ => "rnq",
            Self::Kopete => "kopete",
            Self::MacIcq => "mac_icq",
            Self::StIcq => "sticq",
            Self::VmIcq => "vmicq",
            Self::MChat => "mchat",
        }
    }

    /// The preset with this [`Self::key`].
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    /// Name as other clients show it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Jimm => "Jimm",
            Self::Miranda => "Miranda",
            Self::Qip2005 => "QIP 2005a",
            Self::QipInfium => "QIP Infium",
            Self::QipPdaSymbian => "QIP PDA (Symbian)",
            Self::QipPdaWindows => "QIP PDA (Windows)",
            Self::Icq5 => "ICQ 5.1",
            Self::Icq6 => "ICQ 6",
            Self::AndRq => "&RQ",
            Self::RnQ => "R&Q",
            Self::Kopete => "Kopete",
            Self::MacIcq => "Mac ICQ",
            Self::StIcq => "StICQ",
            Self::VmIcq => "VmICQ",
            Self::MChat => "mChat",
        }
    }

    /// The capabilities and fingerprint this client sends.
    pub fn profile(self) -> ClientProfile {
        let dc = |protocol_version, fp1, fp2, fp3| DcInfo {
            protocol_version,
            fp1,
            fp2,
            fp3,
        };
        let (capabilities, dc_info) = match self {
            Self::Jimm => (vec![JIMM], dc(8, 0xFFFF_FFFE, 0x0001_0000, 0xFFFF_FFFE)),
            Self::Miranda => (
                vec![MIRANDA, caps::AVATAR],
                dc(8, 0xFFFF_FFFF, 0x0003_0807, 0),
            ),
            Self::Qip2005 => (vec![QIP, QIP_PRIVATE, caps::AVATAR], dc(11, 0, 0x0E, 0x0F)),
            Self::QipInfium => (vec![QIP_INFIUM, caps::AVATAR], dc(11, 0, 0, 0)),
            Self::QipPdaSymbian => (vec![QIP_PDA_SYMBIAN], dc(8, 0, 0, 0)),
            Self::QipPdaWindows => (vec![QIP_PDA_WINDOWS], dc(8, 0, 0, 0)),
            Self::Icq5 => (
                vec![caps::RICH_TEXT, caps::AVATAR, caps::XTRAZ, caps::AIM_FILE],
                dc(9, 0, 0, 0),
            ),
            Self::Icq6 => (vec![caps::ICQ6, caps::ICQ_LITE], dc(9, 0, 0, 0)),
            Self::AndRq => (vec![AND_RQ], dc(8, 0xFFFF_FF7F, 0x0009_0408, 0)),
            Self::RnQ => (vec![], dc(8, 0xFFFF_F666, 1100, 0)),
            Self::Kopete => (vec![KOPETE], dc(8, 0, 0, 0)),
            Self::MacIcq => (vec![MAC_ICQ], dc(7, 0, 0, 0)),
            Self::StIcq => (vec![], dc(2, 0x3BA8_DBAF, 0x3BEB_5373, 0x3BEB_5262)),
            Self::VmIcq => (vec![VMICQ], dc(8, 0, 0, 0)),
            Self::MChat => (vec![MCHAT], dc(8, 0, 0, 0)),
        };
        ClientProfile {
            capabilities,
            dc_info,
        }
    }
}

/// What this client tells others about itself: capabilities beyond the ones
/// the SDK always sends, and direct-connection fingerprints.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientProfile {
    /// Extra capabilities.
    pub capabilities: Vec<Capability>,
    /// Direct-connection info with fingerprints.
    pub dc_info: DcInfo,
}

impl Default for ClientProfile {
    fn default() -> Self {
        KnownClient::Jimm.profile()
    }
}

/// ICQ extended status ("x-status", mood): an icon with a meaning, sent as
/// a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct XStatus(u8);

const X_STATUS_CAPS: [Capability; 36] = [
    cap("63627337A03F49FF80E5F709CDE0A4EE"),
    cap("5A581EA1E580430CA06F612298B7E4C7"),
    cap("83C9B78E77E74378B2C5FB6CFCC35BEC"),
    cap("E601E41C33734BD1BC06811D6C323D81"),
    cap("8C50DBAE81ED4786ACCA16CC3213C7B7"),
    cap("3FB0BD36AF3B4A609EEFCF190F6A5A7F"),
    cap("F8E8D7B282C4414290F810C6CE0A89A6"),
    cap("80537DE2A4674A76B3546DFD075F5EC6"),
    cap("F18AB52EDC57491D99DC6444502457AF"),
    cap("1B78AE31FA0B4D3893D1997EEEAFB218"),
    cap("61BEE0DD8BDD475D8DEE5F4BAACF19A7"),
    cap("488E14898ACA4A0882AA77CE7A165208"),
    cap("107A9A1812324DA4B6CD0879DB780F09"),
    cap("6F4930984F7C4AFFA27634A03BCEAEA7"),
    cap("1292E5501B644F66B206B29AF378E48D"),
    cap("D4A611D08F014EC09223C5B6BEC6CCF0"),
    cap("609D52F8A29A49A6B2A02524C5E9D260"),
    cap("1F7A4071BF3B4E60BC324C5787B04CF1"),
    cap("785E8C4840D34C65886F04CF3F3F43DF"),
    cap("A6ED557E6BF744D4A5D4D2E7D95CE81F"),
    cap("12D07E3EF885489E8E97A72A6551E58D"),
    cap("BA74DB3E9E24434B87B62F6B8DFEE50F"),
    cap("634F6BD8ADD24AA1AAB9115BC26D05A1"),
    cap("01D8D7EEAC3B492AA58DD3D877E66B92"),
    cap("2CE0E4E57C6443709C3A7A1CE878A7DC"),
    cap("101117C9A3B040F981AC49E159FBD5D4"),
    cap("160C60BBDD4443F39140050F00E6C009"),
    cap("6443C6AF22604517B58CD7DF8E290352"),
    cap("16F5B76FA9D240358CC5C084703C98FA"),
    cap("631436FF3F8A40D0A5CB7B66E051B364"),
    cap("B70867F538254327A1FFCF4CC1939797"),
    cap("DDCF0EA971954048A9C6413206D6F280"),
    cap("3FB0BD36AF3B4A609EEFCF190F6A5A7E"),
    cap("E601E41C33734BD1BC06811D6C323D82"),
    cap("D4E2B0BA334E4FA598D0117DBF4D3CC8"),
    cap("0072D9084AD143DD91996F026966026F"),
];

const X_STATUS_LABELS: [&str; 36] = [
    "Shopping",
    "Taking a bath",
    "Tired",
    "Party",
    "Drinking beer",
    "Thinking",
    "Eating",
    "Watching TV",
    "Friends",
    "Coffee",
    "Listening to music",
    "Business",
    "Shooting",
    "Having fun",
    "Phone",
    "Gaming",
    "Studying",
    "Feeling sick",
    "Sleeping",
    "Surfing",
    "Browsing",
    "Working",
    "Typing",
    "Angry",
    "Picnic",
    "PPC",
    "Mobile",
    "Falling asleep",
    "On WC",
    "Question",
    "On the way",
    "Love",
    "Smoking",
    "Sex",
    "Searching",
    "Journal",
];

impl XStatus {
    /// Number of x-statuses.
    pub const COUNT: u8 = 36;

    /// The x-status with this id (0 to 35).
    pub const fn new(id: u8) -> Option<Self> {
        if id < Self::COUNT {
            Some(Self(id))
        } else {
            None
        }
    }

    /// Every x-status, by id.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..Self::COUNT).map(Self)
    }

    /// The id, 0 to 35. Matches the icon order of Jimm, QIP and Miranda.
    pub const fn id(self) -> u8 {
        self.0
    }

    /// English name, e.g. "Listening to music".
    pub const fn label(self) -> &'static str {
        X_STATUS_LABELS[self.0 as usize]
    }

    /// The capability that carries it.
    pub const fn capability(self) -> Capability {
        X_STATUS_CAPS[self.0 as usize]
    }

    /// Finds an x-status among capabilities.
    pub fn detect(caps: &[Capability]) -> Option<Self> {
        caps.iter().find_map(|c| {
            X_STATUS_CAPS
                .iter()
                .position(|x| x == c)
                .and_then(|i| u8::try_from(i).ok())
                .map(Self)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_detected_as_itself() {
        for client in KnownClient::ALL {
            let p = client.profile();
            let mut caps = vec![caps::UTF8_MESSAGES, caps::TYPING];
            caps.extend(&p.capabilities);
            let found = detect(&caps, Some(&p.dc_info)).map(|c| c.name);
            // QIP names the version in the capability; others see ICQ 5.1
            // as the ICQ Lite it is built on.
            let expected = match client {
                KnownClient::Qip2005 => "QIP",
                KnownClient::Icq5 => "ICQ Lite v5",
                other => other.name(),
            };
            assert_eq!(found.as_deref(), Some(expected), "{client:?}");
        }
    }

    #[test]
    fn keys_are_unique() {
        for client in KnownClient::ALL {
            assert_eq!(KnownClient::from_key(client.key()), Some(client));
        }
        assert_eq!(KnownClient::from_key("nope"), None);
    }

    #[test]
    fn reads_versions_from_capabilities() {
        let mut jimm = JIMM;
        jimm[5..10].copy_from_slice(b"0.6.0");
        let found = detect(&[jimm], None).unwrap();
        assert_eq!(
            (found.name.as_str(), found.version.as_deref()),
            ("Jimm", Some("0.6.0"))
        );

        let found = detect(&[MIRANDA], None).unwrap();
        assert_eq!(found.version.as_deref(), Some("0.6.3.0"));
    }

    #[test]
    fn unknown_without_hints() {
        assert_eq!(detect(&[], None), None);
        assert_eq!(detect(&[caps::UTF8_MESSAGES], None), None);
    }

    #[test]
    fn dc_info_round_trip() {
        let dc = DcInfo {
            protocol_version: 8,
            fp1: 0xFFFF_FFFE,
            fp2: 0x0001_0000,
            fp3: 0xFFFF_FFFE,
        };
        assert_eq!(DcInfo::decode(&dc.encode()), Some(dc));
        assert_eq!(DcInfo::decode(&[0; 10]), None);
    }

    #[test]
    fn short_caps_expand() {
        assert_eq!(expand_short_caps(&[0x13, 0x4E]), vec![caps::UTF8_MESSAGES]);
    }

    #[test]
    fn x_status_by_capability() {
        let music = XStatus::new(10).unwrap();
        assert_eq!(music.label(), "Listening to music");
        assert_eq!(
            XStatus::detect(&[caps::TYPING, music.capability()]),
            Some(music)
        );
        assert_eq!(XStatus::new(36), None);
        assert_eq!(XStatus::all().count(), 36);
    }
}
