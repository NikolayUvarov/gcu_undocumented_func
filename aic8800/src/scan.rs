//! The AIC8800 firmware's scan (205-DRV-0141): SCANU_START_REQ names the channels (at most 42), up to three SSIDs (none:
//! any network), the broadcast BSSID and the interface; its confirm is SCANU_START_CFM_ADDTIONAL, each network heard
//! comes as SCANU_RESULT_IND (the beacon or probe response whole, with the frequency, band and RSSI in dBm), and
//! SCANU_START_CFM ends the scan. From a result: the BSSID, SSID, control channel (the DS element's where it has one,
//! else the frequency's), the signal, the capability's privacy bit, and the RSN and WPA elements whole, as
//! idl/wlanfm.wit's `heard` takes them. Layouts from lmac_msg.h (orangepi-xunlong/linux-orangepi 3de7a14a) and IEEE
//! 802.11's frames, read for the interface only; no code taken.
use crate::bus::Bad;
use crate::msg::{self, Channel};

pub const START_PARAM: usize = 376;
pub const CHANNELS_MAX: usize = 42;
pub const SSIDS_MAX: usize = 3;
/// SCANU_RESULT_IND's header before the frame.
pub const RESULT_HEADER: usize = 12;
/// A management frame's header and a beacon's fixed fields (timestamp, interval, capability).
pub const MAC_HEADER: usize = 24;
pub const FIXED: usize = 12;
pub const PRIVACY: u16 = 1 << 4;
const ELEMENT_SSID: u8 = 0;
const ELEMENT_DS: u8 = 3;
const ELEMENT_RSN: u8 = 48;
const ELEMENT_VENDOR: u8 = 221;
const WPA_OUI_TYPE: [u8; 4] = [0x00, 0x50, 0xF2, 0x01];

/// SCANU_START_REQ for interface `vif` on `channels`, for `ssids` (none: any); CCK rates left out where `no_cck`.
pub fn start(vif: u8, channels: &[Channel], ssids: &[&[u8]], no_cck: bool) -> Result<[u8; START_PARAM], Bad> {
    if channels.is_empty() || channels.len() > CHANNELS_MAX { return Err(Bad::Field("scan channels", channels.len() as u32)); }
    if ssids.len() > SSIDS_MAX { return Err(Bad::Field("scan SSIDs", ssids.len() as u32)); }
    let mut out = [0u8; START_PARAM];
    for (k, channel) in channels.iter().enumerate() { channel.put(&mut out[msg::CHANNEL_BYTES * k..]); }
    for (k, ssid) in ssids.iter().enumerate() {
        if ssid.len() > 32 { return Err(Bad::Field("SSID length", ssid.len() as u32)); }
        let at = 252 + 33 * k;
        out[at] = ssid.len() as u8;
        out[at + 1..at + 1 + ssid.len()].copy_from_slice(ssid);
    }
    out[352..358].fill(0xFF);
    // No extra elements (add_ies, add_ie_len), then the interface, the counts, CCK, a duration of 0 (the firmware's).
    out[366] = vif;
    out[367] = channels.len() as u8;
    out[368] = ssids.len() as u8;
    out[369] = no_cck as u8;
    Ok(out)
}

/// SCANU_START_CFM, the scan's end: the interface, its status (0 done), the results it counted.
pub fn done(param: &[u8]) -> Result<(u8, u8, u8), Bad> {
    if param.len() < 3 { return Err(Bad::Param(param.len(), 3)); }
    Ok((param[0], param[1], param[2]))
}

/// One network heard, its elements borrowed from the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard<'a> {
    pub bssid: [u8; 6],
    pub ssid: &'a [u8],
    pub channel: u8,
    pub freq: u16,
    pub band: u8,
    /// dBm, as the firmware measured it.
    pub rssi: i8,
    pub capability: u16,
    pub beacon_interval: u16,
    /// Element ID and length bytes included; empty when absent.
    pub rsn: &'a [u8],
    pub wpa: &'a [u8],
    /// A probe response rather than a beacon.
    pub probe: bool,
}

impl Heard<'_> {
    pub fn privacy(&self) -> bool { self.capability & PRIVACY != 0 }
    /// idl/wlanfm.wit's signal: minus dBm (60 is -60 dBm), 0 not measured.
    pub fn signal(&self) -> u8 { if self.rssi < 0 { self.rssi.unsigned_abs() } else { 0 } }
    pub fn bssid64(&self) -> u64 { self.bssid.iter().fold(0, |v, &b| v << 8 | b as u64) }
}

/// SCANU_RESULT_IND's parameters as a network: the frame bounded by the parameters, a beacon or probe response, every
/// element inside the frame; an element that runs past the frame ends the walk (the ones before it kept).
pub fn result(param: &[u8]) -> Result<Heard<'_>, Bad> {
    if param.len() < RESULT_HEADER { return Err(Bad::Param(param.len(), RESULT_HEADER)); }
    let length = msg::u16_at(param, 0) as usize;
    if RESULT_HEADER + length > param.len() { return Err(Bad::Param(param.len(), RESULT_HEADER + length)); }
    let frame = &param[RESULT_HEADER..RESULT_HEADER + length];
    if frame.len() < MAC_HEADER + FIXED { return Err(Bad::Field("scan frame length", frame.len() as u32)); }
    let control = msg::u16_at(frame, 0);
    // A management frame (type 0) of subtype 8 (beacon) or 5 (probe response).
    let probe = match (control >> 2 & 3, control >> 4 & 0xF) {
        (0, 8) => false,
        (0, 5) => true,
        _ => return Err(Bad::Field("scan frame control", control as u32)),
    };
    let freq = msg::u16_at(param, 4);
    let mut heard = Heard {
        bssid: frame[16..22].try_into().unwrap(), ssid: &[], channel: msg::number(freq), freq, band: param[6],
        rssi: param[9] as i8, capability: msg::u16_at(frame, MAC_HEADER + 10), beacon_interval: msg::u16_at(frame, MAC_HEADER + 8),
        rsn: &[], wpa: &[], probe,
    };
    let mut at = MAC_HEADER + FIXED;
    while at + 2 <= frame.len() {
        let (id, size) = (frame[at], frame[at + 1] as usize);
        if at + 2 + size > frame.len() { break; }
        let body = &frame[at + 2..at + 2 + size];
        match id {
            ELEMENT_SSID if size <= 32 && heard.ssid.is_empty() => heard.ssid = body,
            ELEMENT_DS if size == 1 && body[0] != 0 && heard.band == msg::BAND_2G4 => heard.channel = body[0],
            ELEMENT_RSN if heard.rsn.is_empty() => heard.rsn = &frame[at..at + 2 + size],
            ELEMENT_VENDOR if size >= 4 && body[..4] == WPA_OUI_TYPE && heard.wpa.is_empty() => heard.wpa = &frame[at..at + 2 + size],
            _ => {}
        }
        at += 2 + size;
    }
    Ok(heard)
}
