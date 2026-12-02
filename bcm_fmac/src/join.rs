//! The join's values (100004-MOB-0015 phase 2b): the security the firmware is told (`wsec`, `wpa_auth`, `auth`, the
//! firmware's supplicant `sup_wpa`), the PMK for that supplicant (WLC_SET_WSEC_PMK), the join's parameters (`join`, and
//! WLC_SET_SSID's where the firmware has no `join`), the leave (WLC_DISASSOC), a 20 MHz chanspec on 2.4 GHz. Little-
//! endian and naturally aligned, as the firmware's structures are. Written from what is publicly known of Broadcom's
//! FullMAC structures; Linux's brcmfmac (cfg80211.c, fwil_types.h) and Infineon's wifi-host-driver were read as a
//! check of the values only, no code taken.

/// `wsec`: no cipher, TKIP, AES (CCMP); a TKIP group with a CCMP pairwise is both.
pub const WSEC_NONE: u32 = 0;
pub const WSEC_TKIP: u32 = 2;
pub const WSEC_AES: u32 = 4;
/// `wpa_auth`: none, or WPA2 with a pre-shared key.
pub const WPA_AUTH_NONE: u32 = 0;
pub const WPA2_AUTH_PSK: u32 = 0x80;
/// `auth`: open system.
pub const AUTH_OPEN: u32 = 0;
/// WLC_SET_INFRA: a station of an infrastructure network.
pub const INFRA: u32 = 1;

/// The PMK's bytes; WLC_SET_WSEC_PMK's value: the key's length, its flags, room for 64 bytes of key.
pub const PMK: usize = 32;
pub const PMK_VALUE: usize = 68;
/// The key is a passphrase, which at 64 characters the firmware takes as the PMK in hex.
pub const PASSPHRASE: u16 = 1;

/// WLC_SET_WSEC_PMK's value: the PMK as 64 hex digits, flagged as a passphrase.
pub fn pmk_hex(pmk: &[u8; PMK]) -> [u8; PMK_VALUE] {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = [0u8; PMK_VALUE];
    out[0..2].copy_from_slice(&(2 * PMK as u16).to_le_bytes());
    out[2..4].copy_from_slice(&PASSPHRASE.to_le_bytes());
    for (k, byte) in pmk.iter().enumerate() { out[4 + 2 * k] = DIGITS[(byte >> 4) as usize]; out[5 + 2 * k] = DIGITS[(byte & 15) as usize]; }
    out
}

/// WLC_SET_WSEC_PMK's value: the PMK's 32 bytes as they are, no flags.
pub fn pmk_raw(pmk: &[u8; PMK]) -> [u8; PMK_VALUE] {
    let mut out = [0u8; PMK_VALUE];
    out[0..2].copy_from_slice(&(PMK as u16).to_le_bytes());
    out[4..4 + PMK].copy_from_slice(pmk);
    out
}

/// A 20 MHz chanspec on 2.4 GHz `channel` in the firmware's encoding (D11AC, else D11N).
pub fn chanspec(channel: u8, io_type: u32) -> u16 {
    if io_type == crate::scan::IO_D11AC { 0x1000 | channel as u16 } else { 0x2B00 | channel as u16 }
}

/// The SSID as the firmware's structures hold it: its length (32 bits), then 32 bytes.
pub const SSID_VALUE: usize = 36;
/// `join`'s value: the SSID, the join's scan (its type, probes and dwell times), the BSSID and one chanspec.
pub const JOIN_VALUE: usize = SSID_VALUE + 20 + 14;
/// WLC_SET_SSID's value: the SSID, the BSSID and one chanspec, padded.
pub const SSID_JOIN_VALUE: usize = SSID_VALUE + 16;
/// The join's scan on its one channel: 320 ms active, 400 ms passive, a probe every 20 ms (as Linux's brcmfmac).
pub const JOIN_ACTIVE_MS: u32 = 320;
pub const JOIN_PASSIVE_MS: u32 = 400;
pub const JOIN_PROBES: u32 = JOIN_ACTIVE_MS / 20;

fn ssid_into(out: &mut [u8], ssid: &[u8]) {
    let length = ssid.len().min(32);
    out[0..4].copy_from_slice(&(length as u32).to_le_bytes());
    out[4..4 + length].copy_from_slice(&ssid[..length]);
}

// The assoc parameters at out[0..14]: the BSSID, two bytes of padding, one chanspec's count, the chanspec.
fn assoc_into(out: &mut [u8], bssid: [u8; 6], chanspec: u16) {
    out[0..6].copy_from_slice(&bssid);
    out[8..12].copy_from_slice(&1u32.to_le_bytes());
    out[12..14].copy_from_slice(&chanspec.to_le_bytes());
}

/// The join's scan types: the firmware's own choice, or passive (no probe request) on a channel the station may only
/// listen on.
pub const SCAN_DEFAULT: u8 = 0xFF;
pub const SCAN_PASSIVE: u8 = 1;

/// `join`'s value: `ssid` at `bssid` on `chanspec`, the firmware's scan type unless `passive`, its home time.
pub fn join_params(ssid: &[u8], bssid: [u8; 6], chanspec: u16, passive: bool) -> [u8; JOIN_VALUE] {
    let mut out = [0u8; JOIN_VALUE];
    ssid_into(&mut out, ssid);
    let scan = &mut out[SSID_VALUE..SSID_VALUE + 20];
    scan[0] = if passive { SCAN_PASSIVE } else { SCAN_DEFAULT };
    scan[4..8].copy_from_slice(&JOIN_PROBES.to_le_bytes());
    scan[8..12].copy_from_slice(&JOIN_ACTIVE_MS.to_le_bytes());
    scan[12..16].copy_from_slice(&JOIN_PASSIVE_MS.to_le_bytes());
    scan[16..20].copy_from_slice(&(-1i32).to_le_bytes());
    assoc_into(&mut out[SSID_VALUE + 20..], bssid, chanspec);
    out
}

/// WLC_SET_SSID's value: `ssid` at `bssid` on `chanspec`.
pub fn ssid_params(ssid: &[u8], bssid: [u8; 6], chanspec: u16) -> [u8; SSID_JOIN_VALUE] {
    let mut out = [0u8; SSID_JOIN_VALUE];
    ssid_into(&mut out, ssid);
    assoc_into(&mut out[SSID_VALUE..], bssid, chanspec);
    out
}

/// WLC_DISASSOC's value: the 802.11 reason (32 bits), the BSSID, padded to a word.
pub const DISASSOC_VALUE: usize = 12;
/// The reason the station gives when it leaves: it left the network (802.11's 3).
pub const REASON_LEAVING: u32 = 3;

pub fn disassoc(reason: u32, bssid: [u8; 6]) -> [u8; DISASSOC_VALUE] {
    let mut out = [0u8; DISASSOC_VALUE];
    out[0..4].copy_from_slice(&reason.to_le_bytes());
    out[4..10].copy_from_slice(&bssid);
    out
}

/// `country`'s value: the code as its abbreviation, revision 0, the code again (as Linux's brcmfmac sets an ISO 3166
/// code when it has no table of its own).
pub const COUNTRY_VALUE: usize = 12;

pub fn country(code: [u8; 2]) -> [u8; COUNTRY_VALUE] {
    let mut out = [0u8; COUNTRY_VALUE];
    out[0..2].copy_from_slice(&code);
    out[8..10].copy_from_slice(&code);
    out
}

/// Bytes that held a key, zeroed so that the zeros are written.
pub fn wipe(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() { unsafe { core::ptr::write_volatile(byte, 0) }; }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}
