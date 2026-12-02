//! The firmware's events (100004-MOB-0015 phase 2a). On SDPCM's event channel (and at times its data channel) a frame's
//! payload is a BDC header (its protocol version, the interface, the data's offset in words) and then an Ethernet frame
//! of Broadcom's type 0x886C: a vendor header (subtype 0x8001, OUI 00:10:18, user subtype 1, big-endian) and the event
//! message, big-endian too: version, flags, type, status, reason, authentication type, the data's length, an address,
//! the interface's name, index and BSS configuration; then the event's own data, in the firmware's (little) order.
//! The firmware sends only the events whose bits the host set in `event_msgs`. Written from what is publicly known of
//! Broadcom's FullMAC protocol; Linux's brcmfmac (fweh.c, fweh.h, bcdc.c) was read as a check only, no code taken.

/// The BDC header before every event and data frame; its protocol version in bits 7:4 of its first byte.
pub const BDC_HEADER: usize = 4;
pub const BDC_VERSION: u8 = 2;
/// The Ethernet header, Broadcom's vendor header, the event message: 72 bytes before the event's data.
pub const ETHERNET_HEADER: usize = 14;
pub const VENDOR_HEADER: usize = 10;
pub const MESSAGE: usize = 48;
pub const EVENT_HEADER: usize = ETHERNET_HEADER + VENDOR_HEADER + MESSAGE;
pub const ETHER_TYPE: u16 = 0x886C;
pub const SUBTYPE: u16 = 0x8001;
pub const OUI: [u8; 3] = [0x00, 0x10, 0x18];
pub const USER_SUBTYPE: u16 = 1;

// The events this driver asks for (their numbers in Broadcom's list).
pub const SET_SSID: u32 = 0;
pub const JOIN: u32 = 1;
pub const AUTH: u32 = 3;
pub const DEAUTH: u32 = 5;
pub const DEAUTH_IND: u32 = 6;
pub const ASSOC: u32 = 7;
pub const REASSOC: u32 = 9;
pub const DISASSOC: u32 = 11;
pub const DISASSOC_IND: u32 = 12;
pub const LINK: u32 = 16;
pub const MIC_ERROR: u32 = 17;
pub const ROAM: u32 = 19;
pub const PSK_SUP: u32 = 46;
pub const IF: u32 = 54;
pub const ESCAN_RESULT: u32 = 69;
/// What a scan and a later join need: the scan's results, the join's steps, the link, the firmware's supplicant.
pub const WANTED: [u32; 15] = [SET_SSID, JOIN, AUTH, DEAUTH, DEAUTH_IND, ASSOC, REASSOC, DISASSOC, DISASSOC_IND, LINK, MIC_ERROR, ROAM, PSK_SUP, IF, ESCAN_RESULT];

// An event's status: done, failed (an AUTH's or ASSOC's refusal, its 802.11 status in `reason`), the scan stopped.
pub const SUCCESS: u32 = 0;
pub const FAIL: u32 = 1;
pub const ABORT: u32 = 4;
/// An escan result that carries one BSS, more to come.
pub const PARTIAL: u32 = 8;

/// `event_msgs`: a bit for each of events 0 to 127.
pub const MASK_BYTES: usize = 16;

/// An event, its fields host-ordered; its data at `data` bytes from the payload's start, `length` of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Event {
    pub kind: u32,
    pub status: u32,
    pub reason: u32,
    pub auth: u32,
    pub version: u16,
    pub flags: u16,
    pub address: [u8; 6],
    /// The BDC header's interface, and the message's interface index and BSS configuration.
    pub interface: u8,
    pub index: u8,
    pub bsscfg: u8,
    pub data: usize,
    pub length: usize,
}

/// A frame that should be an event and is not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// The BDC header's first byte, whose version is not 2.
    Bdc(u8),
    /// Shorter than its headers: the payload's bytes.
    Short(usize),
    /// The data's length the message gives, past the payload.
    Length(u32),
}

fn be16(bytes: &[u8], at: usize) -> u16 { u16::from_be_bytes([bytes[at], bytes[at + 1]]) }
fn be32(bytes: &[u8], at: usize) -> u32 { u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) }

/// Where the Ethernet frame starts in a payload after its BDC header, and the BDC header's interface.
pub fn bdc(payload: &[u8]) -> Result<(usize, u8), Bad> {
    if payload.len() < BDC_HEADER { return Err(Bad::Short(payload.len())); }
    if payload[0] >> 4 != BDC_VERSION { return Err(Bad::Bdc(payload[0])); }
    let start = BDC_HEADER + 4 * payload[3] as usize;
    if start > payload.len() { return Err(Bad::Short(payload.len())); }
    Ok((start, payload[2] & 0xF))
}

/// The event in an SDPCM payload; None for an Ethernet frame that is not one of Broadcom's events (a data frame).
pub fn parse(payload: &[u8]) -> Result<Option<Event>, Bad> {
    let (at, interface) = bdc(payload)?;
    let frame = &payload[at..];
    if frame.len() < ETHERNET_HEADER { return Err(Bad::Short(payload.len())); }
    if be16(frame, 12) != ETHER_TYPE { return Ok(None); }
    if frame.len() < EVENT_HEADER { return Err(Bad::Short(payload.len())); }
    if be16(frame, 14) != SUBTYPE || frame[19..22] != OUI || be16(frame, 22) != USER_SUBTYPE { return Ok(None); }
    let m = ETHERNET_HEADER + VENDOR_HEADER;
    let length = be32(frame, m + 20);
    if length as usize > frame.len() - EVENT_HEADER { return Err(Bad::Length(length)); }
    let mut address = [0u8; 6];
    address.copy_from_slice(&frame[m + 24..m + 30]);
    Ok(Some(Event {
        version: be16(frame, m), flags: be16(frame, m + 2), kind: be32(frame, m + 4), status: be32(frame, m + 8), reason: be32(frame, m + 12),
        auth: be32(frame, m + 16), address, interface, index: frame[m + 46], bsscfg: frame[m + 47], data: at + EVENT_HEADER, length: length as usize,
    }))
}

/// `event_msgs`'s value with the bits of `kinds` set.
pub fn mask(kinds: &[u32]) -> [u8; MASK_BYTES] {
    let mut bits = [0u8; MASK_BYTES];
    for &kind in kinds { if (kind as usize) < 8 * MASK_BYTES { bits[kind as usize / 8] |= 1 << (kind % 8); } }
    bits
}

/// The events a mask's bits name.
pub fn kinds(bits: &[u8]) -> impl Iterator<Item = u32> + '_ { (0..8 * bits.len() as u32).filter(|&k| bits[k as usize / 8] & 1 << (k % 8) != 0) }

/// An event's name as Broadcom's list has it.
pub fn name(kind: u32) -> &'static str {
    match kind {
        0 => "SET_SSID", 1 => "JOIN", 2 => "START", 3 => "AUTH", 4 => "AUTH_IND", 5 => "DEAUTH", 6 => "DEAUTH_IND", 7 => "ASSOC",
        8 => "ASSOC_IND", 9 => "REASSOC", 10 => "REASSOC_IND", 11 => "DISASSOC", 12 => "DISASSOC_IND", 15 => "BEACON_RX", 16 => "LINK",
        17 => "MIC_ERROR", 18 => "NDIS_LINK", 19 => "ROAM", 20 => "TXFAIL", 21 => "PMKID_CACHE", 23 => "PRUNE", 24 => "AUTOAUTH",
        25 => "EAPOL_MSG", 26 => "SCAN_COMPLETE", 36 => "JOIN_START", 37 => "ROAM_START", 38 => "ASSOC_START", 40 => "RADIO",
        44 => "PROBREQ_MSG", 46 => "PSK_SUP", 47 => "COUNTRY_CODE_CHANGED", 52 => "TRACE", 54 => "IF", 56 => "RSSI", 59 => "ACTION_FRAME",
        69 => "ESCAN_RESULT", 74 => "FIFO_CREDIT_MAP", 127 => "BCMC_CREDIT_SUPPORT",
        _ => "?",
    }
}

/// An event's status as Broadcom's list has it.
pub fn status_name(status: u32) -> &'static str {
    match status {
        0 => "SUCCESS", 1 => "FAIL", 2 => "TIMEOUT", 3 => "NO_NETWORKS", 4 => "ABORT", 5 => "NO_ACK", 6 => "UNSOLICITED", 7 => "ATTEMPT",
        8 => "PARTIAL", 9 => "NEWSCAN", 10 => "NEWASSOC",
        _ => "?",
    }
}
