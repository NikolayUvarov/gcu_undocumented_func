//! What the station hears of the networks around: a BSS from each beacon or probe response, its protection read from
//! the RSN element (9.4.2.24), and a bounded list of the strongest.
use crate::frame::{self, Elements, Header, Mac, BEACON, PROBE_RESPONSE, TYPE_MANAGEMENT};

pub const RSNE_MAX: usize = 64;
pub const LIST: usize = 32;

/// How a network is protected, as far as the station can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Open,
    /// The privacy bit without an RSN element: WEP or WPA (version 1), which the station does not join.
    Wep,
    /// RSN with PSK (AKM 2) and CCMP-128 as pairwise and group cipher: what the station joins.
    Wpa2,
    /// RSN with SAE (AKM 8) and no PSK.
    Wpa3,
    /// RSN with 802.1X (AKM 1) and no PSK.
    Enterprise,
    /// Any other RSN: TKIP, a required management frame protection, another AKM.
    Other,
}

/// A network an access point announced.
#[derive(Clone, Copy, Debug)]
pub struct Bss {
    pub bssid: Mac,
    pub ssid: [u8; 32],
    pub ssid_len: usize,
    pub channel: u8,
    /// The signal as minus dBm (60: -60 dBm; 0 unknown).
    pub weakness: u8,
    pub capability: u16,
    pub security: Security,
    pub rsne: [u8; RSNE_MAX],
    pub rsne_len: usize,
    /// When it was last heard (the station's clock, ms).
    pub seen: u64,
    /// The country its Country element names (two capital letters), or none (550-NET-0035).
    pub country: Option<[u8; 2]>,
}

impl Bss {
    pub fn ssid(&self) -> &[u8] { &self.ssid[..self.ssid_len] }
    pub fn rsne(&self) -> Option<&[u8]> { (self.rsne_len > 0).then(|| &self.rsne[..self.rsne_len]) }
    // The name another entry of the same access point has.
    pub(crate) fn name_from(&mut self, other: &Bss) { (self.ssid, self.ssid_len) = (other.ssid, other.ssid_len); }
}

/// A scan names at most this many networks in its probe requests (550-NET-0125).
pub const NAMES: usize = 3;
/// The names of the networks a scan asks for: what is past NAMES, empty or longer than 32 bytes is not one.
#[derive(Clone, Copy, Default)]
pub struct Names { names: [([u8; 32], usize); NAMES], count: usize }

impl Names {
    /// `ssid` added; false when it is no name, is there already, or there is no room.
    pub fn add(&mut self, ssid: &[u8]) -> bool {
        if ssid.is_empty() || ssid.len() > 32 || self.count == NAMES || self.iter().any(|n| n == ssid) { return false; }
        self.names[self.count].0[..ssid.len()].copy_from_slice(ssid);
        self.names[self.count].1 = ssid.len();
        self.count += 1;
        true
    }
    pub fn iter(&self) -> impl Iterator<Item = &[u8]> { self.names[..self.count].iter().map(|(n, len)| &n[..*len]) }
    pub fn get(&self, index: usize) -> Option<&[u8]> { self.iter().nth(index) }
    pub fn len(&self) -> usize { self.count }
    pub fn is_empty(&self) -> bool { self.count == 0 }
}

const OUI: [u8; 3] = [0x00, 0x0F, 0xAC];
const CCMP: u8 = 4;
const AKM_8021X: u8 = 1;
const AKM_PSK: u8 = 2;
const AKM_SAE: u8 = 8;
/// RSN capabilities: management frame protection required.
const MFPR: u16 = 1 << 6;

/// The protection an RSN element (header included) describes.
pub fn security(rsne: &[u8]) -> Security {
    let suites = |data: &[u8], at: usize| -> Option<(usize, usize)> {
        let count = u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]) as usize;
        (data.len() >= at + 2 + 4 * count).then_some((at + 2, count))
    };
    let parse = || -> Option<Security> {
        let body = rsne.get(2..)?;
        if u16::from_le_bytes([*body.first()?, *body.get(1)?]) != 1 { return None; }
        let group = body.get(2..6)?;
        let (pairwise, count) = suites(body, 6)?;
        let ccmp = (0..count).any(|i| body[pairwise + 4 * i..pairwise + 4 * i + 4] == [OUI[0], OUI[1], OUI[2], CCMP]);
        let (akms, akm_count) = suites(body, pairwise + 4 * count)?;
        let has = |akm: u8| (0..akm_count).any(|i| body[akms + 4 * i..akms + 4 * i + 4] == [OUI[0], OUI[1], OUI[2], akm]);
        let at = akms + 4 * akm_count;
        let capabilities = body.get(at..at + 2).map_or(0, |c| u16::from_le_bytes([c[0], c[1]]));
        Some(if has(AKM_PSK) && ccmp && group == [OUI[0], OUI[1], OUI[2], CCMP] && capabilities & MFPR == 0 { Security::Wpa2 }
             else if has(AKM_SAE) { Security::Wpa3 }
             else if has(AKM_8021X) { Security::Enterprise }
             else { Security::Other })
    };
    parse().unwrap_or(Security::Other)
}

/// The RSN element the station sends for a WPA2-PSK network: version 1, the network's group cipher (CCMP), CCMP
/// pairwise, PSK, no capabilities. Returns it and its length.
pub fn own_rsne() -> [u8; 22] {
    [0x30, 20, 1, 0, 0x00, 0x0F, 0xAC, CCMP, 1, 0, 0x00, 0x0F, 0xAC, CCMP, 1, 0, 0x00, 0x0F, 0xAC, AKM_PSK, 0, 0]
}

/// The BSS a beacon or probe response describes. `channel` is the one the radio was on; the DS parameter element,
/// where present, names the access point's own.
pub fn describe(frame: &[u8], h: &Header, channel: u8, weakness: u8, now: u64) -> Option<Bss> {
    if h.kind != TYPE_MANAGEMENT || (h.subtype != BEACON && h.subtype != PROBE_RESPONSE) || frame::group(&h.a3) { return None; }
    let fixed = frame.get(h.len..h.len + 12)?;
    let capability = u16::from_le_bytes([fixed[10], fixed[11]]);
    if capability & frame::CAPABILITY_ESS == 0 { return None; }
    let elements = &frame[h.len + 12..];
    let ssid = Elements::find(elements, frame::SSID).filter(|s| s.len() <= 32)?;
    let mut bss = Bss { bssid: h.a3, ssid: [0; 32], ssid_len: ssid.len(), channel, weakness, capability, security: Security::Open,
                        rsne: [0; RSNE_MAX], rsne_len: 0, seen: now, country: None };
    bss.ssid[..ssid.len()].copy_from_slice(ssid);
    if let Some(&[own]) = Elements::find(elements, frame::DS_PARAMETER) { bss.channel = own; }
    // Its country: two capital letters, then the environment and the channel triplets, which the catalogue's rules replace.
    bss.country = Elements::find(elements, frame::COUNTRY).filter(|c| c.len() >= 3).map(|c| [c[0], c[1]]).filter(|c| c.iter().all(u8::is_ascii_uppercase) && c != b"XX");
    match Elements::find_whole(elements, frame::RSN) {
        Some(rsne) if rsne.len() <= RSNE_MAX => {
            bss.rsne[..rsne.len()].copy_from_slice(rsne);
            bss.rsne_len = rsne.len();
            bss.security = security(rsne);
        }
        Some(_) => bss.security = Security::Other,
        None if capability & frame::CAPABILITY_PRIVACY != 0 => bss.security = Security::Wep,
        None => {}
    }
    // An all-zero SSID is a hidden network's: it is listed with an empty name.
    if ssid.iter().all(|&b| b == 0) { bss.ssid_len = 0; }
    Some(bss)
}

/// A 5 GHz access point at least this strong (minus dBm) is joined before a 2.4 GHz one of the same network (550-NET-0090):
/// 5 GHz is less crowded and shares no antenna with Bluetooth. A floor to be set from the Ryzen's runs (213-DRV-0087).
pub const FIVE_GHZ_FLOOR: u8 = 70;

// The order access points of one network are joined in: 5 GHz ones above FIVE_GHZ_FLOOR first, then by signal.
fn preference(b: &&Bss) -> (bool, u8) {
    let weakness = if b.weakness == 0 { u8::MAX } else { b.weakness };
    (!(b.channel > 14 && weakness <= FIVE_GHZ_FLOOR), weakness)
}

/// The networks heard, one entry per BSSID; when full, the weakest gives way to a stronger one.
pub struct List { entries: [Option<Bss>; LIST] }

impl Default for List { fn default() -> Self { List { entries: [None; LIST] } } }

impl List {
    pub fn clear(&mut self) { self.entries = [None; LIST]; }
    pub fn insert(&mut self, mut bss: Bss) {
        if let Some(same) = self.entries.iter_mut().flatten().find(|e| e.bssid == bss.bssid) {
            // A hidden network answered a probe by its name, and its beacons hide it still: the name stays (550-NET-0125).
            if bss.ssid_len == 0 { bss.name_from(same); }
            *same = bss;
            return;
        }
        if let Some(free) = self.entries.iter_mut().find(|e| e.is_none()) { *free = Some(bss); return; }
        // Larger weakness is a weaker signal (0, unknown, counts as weakest).
        let rank = |b: &Bss| if b.weakness == 0 { u8::MAX } else { b.weakness };
        if let Some(weakest) = self.entries.iter_mut().max_by_key(|e| e.as_ref().map_or(0, rank)) {
            if weakest.as_ref().is_some_and(|w| rank(w) > rank(&bss)) { *weakest = Some(bss); }
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = &Bss> { self.entries.iter().flatten() }
    /// The country the access points heard announce (550-NET-0035, the maintainer's decision of 2026-11-04): the code
    /// most of them name, with how many named it and how many named any. None when none names one, or when two codes are
    /// named by as many: a border, where the station does not choose for the user.
    pub fn announced(&self) -> Option<([u8; 2], usize, usize)> {
        let mut counts: [([u8; 2], usize); LIST] = [([0; 2], 0); LIST];
        let mut named = 0;
        for code in self.iter().filter_map(|b| b.country) {
            named += 1;
            match counts.iter_mut().find(|(c, n)| *n > 0 && *c == code) {
                Some(entry) => entry.1 += 1,
                None => if let Some(free) = counts.iter_mut().find(|(_, n)| *n == 0) { *free = (code, 1); },
            }
        }
        let most = counts.iter().map(|&(_, n)| n).max().unwrap_or(0);
        if most == 0 || counts.iter().filter(|&&(_, n)| n == most).count() > 1 { return None; }
        counts.iter().find(|&&(_, n)| n == most).map(|&(code, n)| (code, n, named))
    }
    /// The access point of the network named `ssid` that the station can join and joins first: a 5 GHz one above
    /// FIVE_GHZ_FLOOR, else the strongest.
    pub fn best(&self, ssid: &[u8]) -> Option<&Bss> {
        self.iter().filter(|b| b.ssid() == ssid && matches!(b.security, Security::Open | Security::Wpa2)).min_by_key(preference)
    }
    /// The same among the network's access points with `security` (801-NET-0084).
    pub fn best_of(&self, ssid: &[u8], security: Security) -> Option<&Bss> { self.best_avoiding(ssid, security, &[]) }
    /// As `best_of`, but one of the network's other access points before any in `avoid`; one in `avoid` only when the
    /// network has no other (550-NET-0097).
    pub fn best_avoiding(&self, ssid: &[u8], security: Security, avoid: &[Mac]) -> Option<&Bss> {
        self.iter().filter(|b| b.ssid() == ssid && b.security == security).min_by_key(|b| (avoid.contains(&b.bssid), preference(b)))
    }
}
