//! The firmware's scan, `escan` (100004-MOB-0015 phase 2a): its parameters (version 1, the start action, a sync id, the
//! scan's parameters: any SSID, any BSSID, any BSS type, active or passive, the firmware's own probes and dwell times,
//! every channel it allows); its results, ESCAN_RESULT events of one BSS each (a 12-byte header, then the firmware's
//! bss_info version 109, its information elements after its 128 fixed bytes) until one whose status is not PARTIAL ends
//! it; a scan stopped by the scan command with channel -1. From a BSS: its BSSID, SSID, control channel (bss_info's,
//! else its chanspec's in the firmware's encoding, D11N or D11AC), RSSI, and its security from the RSN and WPA elements
//! and the capability's privacy bit. Little-endian, as the firmware has them. Written from what is publicly known of
//! Broadcom's FullMAC structures and IEEE 802.11's elements; Linux's brcmfmac (cfg80211.c, fwil_types.h, brcmu_d11.c)
//! was read as a check only, no code taken.
use core::fmt;

/// `escan`'s parameters: version 1, the start action.
pub const VERSION: u32 = 1;
pub const START: u16 = 1;
pub const PARAMS: usize = 72;
/// The scan command (WLC_SCAN) whose one channel of -1 stops a scan.
pub const ABORT: usize = 68;
/// The scan types: active sends probe requests, passive only listens.
pub const ACTIVE: u8 = 0;
pub const PASSIVE: u8 = 1;
/// Any BSS type.
pub const BSS_TYPE_ANY: u8 = 2;
/// An escan result's header: its buffer's length, version, sync id, BSS count; then one bss_info.
pub const RESULT_HEADER: usize = 12;
pub const BSS_INFO_VERSION: u32 = 109;
pub const BSS_INFO_FIXED: usize = 128;
/// The chanspec encodings the firmware says it uses (WLC_GET_VERSION).
pub const IO_D11N: u32 = 1;
pub const IO_D11AC: u32 = 2;
/// The capability's privacy bit.
pub const PRIVACY: u16 = 1 << 4;
/// The networks kept from one scan.
pub const TABLE: usize = 48;

fn u16_at(bytes: &[u8], at: usize) -> u16 { u16::from_le_bytes([bytes[at], bytes[at + 1]]) }
fn u32_at(bytes: &[u8], at: usize) -> u32 { u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) }

/// `escan`'s value: a scan of `sync_id`, of any network on every channel, active unless `passive`.
pub fn params(sync_id: u16, passive: bool) -> [u8; PARAMS] {
    let mut out = [0u8; PARAMS];
    params_on(sync_id, passive, &[], &mut out);
    out
}

/// The chanspecs one scan takes at most (2.4 GHz's 14 and more).
pub const CHANNELS_MAX: usize = 64;

/// `escan`'s value into out[..]: a scan of `sync_id`, of any network on `chanspecs` (none: every channel; past
/// CHANNELS_MAX left out), active unless `passive`; its length, PARAMS and two bytes a chanspec.
pub fn params_on(sync_id: u16, passive: bool, chanspecs: &[u16], out: &mut [u8]) -> usize {
    let chanspecs = &chanspecs[..chanspecs.len().min(CHANNELS_MAX)];
    let length = PARAMS + 2 * chanspecs.len();
    out[..length].fill(0);
    out[0..4].copy_from_slice(&VERSION.to_le_bytes());
    out[4..6].copy_from_slice(&START.to_le_bytes());
    out[6..8].copy_from_slice(&sync_id.to_le_bytes());
    // The scan's parameters from 8: no SSID (8..44), the broadcast BSSID, any BSS type, the scan type.
    out[44..50].fill(0xFF);
    out[50] = BSS_TYPE_ANY;
    out[51] = if passive { PASSIVE } else { ACTIVE };
    // The probes and the active, passive and home dwell times the firmware's own (-1); the channels' count (0: every
    // channel; no SSIDs in its upper half), then the chanspecs.
    for at in [52, 56, 60, 64] { out[at..at + 4].copy_from_slice(&(-1i32).to_le_bytes()); }
    out[68..72].copy_from_slice(&(chanspecs.len() as u32).to_le_bytes());
    for (k, chanspec) in chanspecs.iter().enumerate() { out[PARAMS + 2 * k..PARAMS + 2 * k + 2].copy_from_slice(&chanspec.to_le_bytes()); }
    length
}

/// WLC_SCAN's value that stops a scan: one channel, -1.
pub fn abort() -> [u8; ABORT] {
    let mut out = [0u8; ABORT];
    out[36..42].fill(0xFF);
    out[42] = BSS_TYPE_ANY;
    out[44..48].copy_from_slice(&1u32.to_le_bytes());
    for at in [48, 52, 56] { out[at..at + 4].copy_from_slice(&(-1i32).to_le_bytes()); }
    out[60..64].copy_from_slice(&1u32.to_le_bytes());
    out[64..66].copy_from_slice(&0xFFFFu16.to_le_bytes());
    out
}

/// A network's security as its elements say: RSN, WPA, the AKMs and pairwise ciphers they name, the privacy bit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Security { pub privacy: bool, pub rsn: bool, pub wpa: bool, pub akm: u8, pub ciphers: u8, pub cut: bool }

// AKM bits.
pub const AKM_8021X: u8 = 1 << 0;
pub const AKM_PSK: u8 = 1 << 1;
pub const AKM_SAE: u8 = 1 << 2;
pub const AKM_OWE: u8 = 1 << 3;
pub const AKM_FT: u8 = 1 << 4;
pub const AKM_OTHER: u8 = 1 << 7;
// Cipher bits.
pub const CIPHER_TKIP: u8 = 1 << 0;
pub const CIPHER_CCMP: u8 = 1 << 1;
pub const CIPHER_GCMP: u8 = 1 << 2;
pub const CIPHER_WEP: u8 = 1 << 3;
pub const CIPHER_OTHER: u8 = 1 << 7;

const RSN_OUI: [u8; 3] = [0x00, 0x0F, 0xAC];
const WPA_OUI: [u8; 3] = [0x00, 0x50, 0xF2];
const ELEMENT_RSN: u8 = 48;
const ELEMENT_VENDOR: u8 = 221;

fn cipher(suite: &[u8], oui: [u8; 3]) -> u8 {
    if suite[..3] != oui { return CIPHER_OTHER; }
    match suite[3] { 1 | 5 => CIPHER_WEP, 2 => CIPHER_TKIP, 4 | 10 => CIPHER_CCMP, 8 | 9 => CIPHER_GCMP, _ => CIPHER_OTHER }
}

fn akm(suite: &[u8], oui: [u8; 3]) -> u8 {
    if suite[..3] != oui { return AKM_OTHER; }
    match suite[3] {
        1 | 5 | 11 | 12 | 13 => AKM_8021X, 3 => AKM_8021X | AKM_FT, 2 | 6 => AKM_PSK, 4 => AKM_PSK | AKM_FT,
        8 | 24 => AKM_SAE, 9 | 25 => AKM_SAE | AKM_FT, 18 => AKM_OWE, _ => AKM_OTHER,
    }
}

// An RSN or WPA element's body from its version: the group cipher, the pairwise ciphers, the AKMs; a list its count
// says is longer than the element is cut.
fn suites(body: &[u8], oui: [u8; 3], security: &mut Security) {
    let mut at = 6; // the version and the group cipher
    for list in 0..2 {
        if body.len() < at + 2 { return; }
        let count = u16_at(body, at) as usize;
        at += 2;
        if body.len() < at + 4 * count { security.cut = true; return; }
        for suite in body[at..at + 4 * count].chunks(4) {
            if list == 0 { security.ciphers |= cipher(suite, oui); } else { security.akm |= akm(suite, oui); }
        }
        at += 4 * count;
    }
}

/// A network's security from its capability and its information elements.
pub fn security(capability: u16, elements: &[u8]) -> Security {
    let mut security = Security { privacy: capability & PRIVACY != 0, ..Security::default() };
    let mut at = 0;
    while at + 2 <= elements.len() {
        let (id, length) = (elements[at], elements[at + 1] as usize);
        if at + 2 + length > elements.len() { security.cut = true; break; }
        let body = &elements[at + 2..at + 2 + length];
        if id == ELEMENT_RSN { security.rsn = true; suites(body, RSN_OUI, &mut security); }
        if id == ELEMENT_VENDOR && body.len() >= 4 && body[..3] == WPA_OUI && body[3] == 1 { security.wpa = true; suites(&body[4..], WPA_OUI, &mut security); }
        at += 2 + length;
    }
    security
}

impl fmt::Display for Security {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if !self.rsn && !self.wpa { f.write_str(if self.privacy { "WEP" } else { "OPEN" })?; }
        else {
            let sae = self.akm & AKM_SAE != 0;
            let others = self.akm & !(AKM_SAE | AKM_FT) != 0;
            f.write_str(match (self.wpa, self.rsn) {
                (true, true) => "WPA/WPA2",
                (true, false) => "WPA",
                _ if sae && others && self.akm & AKM_PSK != 0 => "WPA2/WPA3",
                _ if sae && !others => "WPA3",
                _ if self.akm == AKM_OWE => "OWE",
                _ => "WPA2",
            })?;
            let mut first = true;
            for (bit, name) in [(AKM_PSK, "PSK"), (AKM_SAE, "SAE"), (AKM_8021X, "802.1X"), (AKM_OWE, "OWE"), (AKM_FT, "FT"), (AKM_OTHER, "OTHER AKM")] {
                if self.akm & bit != 0 { f.write_str(if first { " " } else { "+" })?; f.write_str(name)?; first = false; }
            }
            first = true;
            for (bit, name) in [(CIPHER_TKIP, "TKIP"), (CIPHER_CCMP, "CCMP"), (CIPHER_GCMP, "GCMP"), (CIPHER_WEP, "WEP"), (CIPHER_OTHER, "OTHER CIPHER")] {
                if self.ciphers & bit != 0 { f.write_str(if first { " " } else { "+" })?; f.write_str(name)?; first = false; }
            }
        }
        if self.cut { f.write_str(" (AN ELEMENT CUT SHORT)")?; }
        Ok(())
    }
}

/// A chanspec's control channel, its width in MHz and its band in GHz (0 where the encoding does not say).
pub fn channel(chanspec: u16, io_type: u32) -> (u8, u16, u8) {
    let centre = chanspec as u8;
    if io_type == IO_D11AC {
        let band = match chanspec & 0xC000 { 0x0000 => 2, 0xC000 => 5, _ => 0 };
        let side = (chanspec >> 8 & 7) as i16;
        let (width, offset) = match chanspec & 0x3800 {
            0x0800 => (10, 0), 0x1000 => (20, 0),
            0x1800 => (40, [-2, 2][side as usize & 1]),
            0x2000 => (80, [-6, -2, 2, 6][side as usize & 3]),
            0x2800 => (160, -14 + 4 * side),
            _ => (0, 0),
        };
        return ((centre as i16 + offset) as u8, width, band);
    }
    let band = match chanspec & 0x3000 { 0x2000 => 2, 0x1000 => 5, _ => 0 };
    let (width, offset) = match chanspec & 0x0C00 {
        0x0400 => (10, 0), 0x0800 => (20, 0),
        0x0C00 => (40, match chanspec & 0x0300 { 0x0100 => -2, 0x0200 => 2, _ => 0 }),
        _ => (0, 0),
    };
    ((centre as i16 + offset) as u8, width, band)
}

/// Of an RSN or WPA element, the bytes kept as sent (its ID and length too): wlanfm.wit 1.0's bound, a whole element.
pub const ELEMENT_KEPT: usize = 257;

/// One element as sent, its first ELEMENT_KEPT bytes; `whole` its whole length (its ID and length included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Element { pub bytes: [u8; ELEMENT_KEPT], pub kept: u16, pub whole: u16 }

impl Default for Element { fn default() -> Self { Element { bytes: [0; ELEMENT_KEPT], kept: 0, whole: 0 } } }

impl Element {
    pub fn as_slice(&self) -> &[u8] { &self.bytes[..self.kept as usize] }
    /// Longer than the bytes kept.
    pub fn cut(&self) -> bool { self.whole as usize > self.kept as usize }
    fn from(element: &[u8]) -> Self {
        let mut kept = Element { whole: element.len() as u16, kept: element.len().min(ELEMENT_KEPT) as u16, ..Element::default() };
        kept.bytes[..kept.kept as usize].copy_from_slice(&element[..kept.kept as usize]);
        kept
    }
}

/// A network seen: from one bss_info, its strongest where it came more than once; its first RSN and WPA elements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bss {
    pub bssid: [u8; 6],
    pub ssid: [u8; 32],
    pub ssid_length: u8,
    pub channel: u8,
    pub width: u16,
    pub band: u8,
    pub chanspec: u16,
    pub rssi: i16,
    pub noise: i8,
    pub capability: u16,
    pub beacon: u16,
    pub security: Security,
    pub rsn: Element,
    pub wpa: Element,
}

impl Bss {
    pub fn ssid(&self) -> &[u8] { &self.ssid[..self.ssid_length as usize] }
    /// No SSID, or one of zeros only: a hidden network.
    pub fn hidden(&self) -> bool { self.ssid().iter().all(|&b| b == 0) }
    /// Its capability's Privacy bit: set by a WEP network and an RSN or WPA one, clear on an open one.
    pub fn privacy(&self) -> bool { self.capability & PRIVACY != 0 }
}

/// The first RSN element and the first WPA element (vendor 00:50:F2, type 1) of `elements`, each as sent; an element
/// past the rest ends the walk.
pub fn rsn_and_wpa(elements: &[u8]) -> (Element, Element) {
    let (mut rsn, mut wpa) = (Element::default(), Element::default());
    let mut at = 0;
    while at + 2 <= elements.len() {
        let (id, length) = (elements[at], elements[at + 1] as usize);
        if at + 2 + length > elements.len() { break; }
        let element = &elements[at..at + 2 + length];
        if id == ELEMENT_RSN && rsn.whole == 0 { rsn = Element::from(element); }
        if id == ELEMENT_VENDOR && length >= 4 && element[2..5] == WPA_OUI && element[5] == 1 && wpa.whole == 0 { wpa = Element::from(element); }
        at += 2 + length;
    }
    (rsn, wpa)
}

/// An escan result that is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// Shorter than its headers.
    Short(usize),
    /// The buffer's length, shorter than its header or past the event's data.
    Buffer(u32),
    /// A BSS count other than 0 or 1.
    Count(u16),
    /// bss_info's length, which is not the buffer's less its header.
    Length(u32),
    /// bss_info's version, not 109.
    Version(u32),
    /// The elements' offset and length, past the bss_info.
    Elements(u16, u32),
}

/// An ESCAN_RESULT event's data: its sync id and its BSS (none in a result that ends the scan).
pub fn result(data: &[u8], io_type: u32) -> Result<(u16, Option<Bss>), Bad> {
    if data.len() < RESULT_HEADER { return Err(Bad::Short(data.len())); }
    let buffer = u32_at(data, 0);
    let (sync, count) = (u16_at(data, 8), u16_at(data, 10));
    if count == 0 { return Ok((sync, None)); }
    if (buffer as usize) < RESULT_HEADER + BSS_INFO_FIXED || buffer as usize > data.len() { return Err(Bad::Buffer(buffer)); }
    if count != 1 { return Err(Bad::Count(count)); }
    let info = &data[RESULT_HEADER..buffer as usize];
    let length = u32_at(info, 4);
    if length as usize != info.len() { return Err(Bad::Length(length)); }
    let version = u32_at(info, 0);
    if version != BSS_INFO_VERSION { return Err(Bad::Version(version)); }
    let (offset, elements) = (u16_at(info, 116), u32_at(info, 120));
    if (offset as usize) < BSS_INFO_FIXED || offset as usize + elements as usize > info.len() { return Err(Bad::Elements(offset, elements)); }
    let mut bss = Bss { capability: u16_at(info, 16), beacon: u16_at(info, 14), chanspec: u16_at(info, 72), rssi: u16_at(info, 78) as i16, noise: info[80] as i8, ..Bss::default() };
    bss.bssid.copy_from_slice(&info[8..14]);
    bss.ssid_length = info[18].min(32);
    bss.ssid[..bss.ssid_length as usize].copy_from_slice(&info[19..19 + bss.ssid_length as usize]);
    let (control, width, band) = channel(bss.chanspec, io_type);
    // bss_info's own control channel where it gives one (an 802.11n network's), else the chanspec's.
    bss.channel = if info[88] != 0 { info[88] } else { control };
    (bss.width, bss.band) = (width, band);
    let elements = &info[offset as usize..offset as usize + elements as usize];
    bss.security = security(bss.capability, elements);
    (bss.rsn, bss.wpa) = rsn_and_wpa(elements);
    Ok((sync, Some(bss)))
}

/// The networks of one scan, each BSSID once, strongest first.
#[derive(Clone, Copy, Debug)]
pub struct Table { list: [Bss; TABLE], count: usize, pub repeats: u32, pub beyond: u32 }

impl Default for Table { fn default() -> Self { Table { list: [Bss::default(); TABLE], count: 0, repeats: 0, beyond: 0 } } }

impl Table {
    pub fn all(&self) -> &[Bss] { &self.list[..self.count] }

    /// A BSS seen: a BSSID already kept keeps its strongest sighting; past TABLE, counted only.
    pub fn add(&mut self, bss: Bss) {
        if let Some(kept) = self.list[..self.count].iter_mut().find(|kept| kept.bssid == bss.bssid) {
            self.repeats += 1;
            if bss.rssi > kept.rssi { *kept = bss; }
        } else if self.count < TABLE {
            self.list[self.count] = bss;
            self.count += 1;
        } else {
            self.beyond += 1;
            return;
        }
        // Strongest first: the changed entry moved up to its place.
        let mut k = self.list[..self.count].iter().position(|kept| kept.bssid == bss.bssid).unwrap_or(0);
        while k > 0 && self.list[k - 1].rssi < self.list[k].rssi { self.list.swap(k - 1, k); k -= 1; }
    }
}

/// An SSID as text: printable ASCII as it is, anything else as \xNN, quoted.
pub struct Ssid<'a>(pub &'a [u8]);

impl fmt::Display for Ssid<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("\"")?;
        for &b in self.0 {
            match b { b'"' | b'\\' => write!(f, "\\{}", b as char)?, 0x20..=0x7E => write!(f, "{}", b as char)?, _ => write!(f, "\\x{:02x}", b)? }
        }
        f.write_str("\"")
    }
}

/// A MAC address as six hex pairs.
pub struct Mac(pub [u8; 6]);

impl fmt::Display for Mac {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let m = self.0;
        write!(f, "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])
    }
}
