//! 3GPP TS 23.040 / TS 23.038 SMS PDU codec: GSM 7-bit (+ extension table), UCS-2 (UTF-16BE),
//! BCD and alphanumeric addresses, SMS-SUBMIT / SMS-DELIVER, and 8-bit/16-bit UDH multipart
//! splitting and out-of-order reassembly (100005-MOB-0047).
//! Untrusted input is strictly bounds-checked and treated purely as data (MC-11.5, MC-11.11).
#![allow(dead_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Maximum single SMS user data payload in octets (3GPP TS 23.040).
pub const MAX_UD_OCTETS: usize = 140;
/// Maximum single-part GSM 7-bit payload in septets.
pub const MAX_GSM7_SINGLE: usize = 160;
/// Maximum per-part GSM 7-bit payload with a 6-byte 8-bit-ref UDH (48 bits + 1 fill bit = 7 septets).
pub const MAX_GSM7_MULTI: usize = 153;
/// Maximum per-part UCS-2 payload in bytes with a 6-byte 8-bit-ref UDH (140 - 6 = 134 bytes = 67 code units).
pub const MAX_UCS2_MULTI_BYTES: usize = 134;
/// Maximum parts accepted per concatenated SMS to bound memory usage.
pub const MAX_CONCAT_PARTS: u8 = 10;

/// GSM 7-bit default alphabet (3GPP TS 23.038 section 6.2.1). Index 0x1B is ESC.
const GSM7_BASIC: [char; 128] = [
    '@', '£', '$', '¥', 'è', 'é', 'ù', 'ì', 'ò', 'Ç', '\n', 'Ø', 'ø', '\r', 'Å', 'å',
    'Δ', '_', 'Φ', 'Γ', 'Λ', 'Ω', 'Π', 'Ψ', 'Σ', 'Θ', 'Ξ', '\x1B', 'Æ', 'æ', 'ß', 'É',
    ' ', '!', '"', '#', '¤', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    '¡', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O',
    'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', 'Ä', 'Ö', 'Ñ', 'Ü', '§',
    '¿', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', 'ä', 'ö', 'ñ', 'ü', 'à',
];

/// GSM 7-bit extension table (3GPP TS 23.038 section 6.2.1.1, preceded by 0x1B).
const GSM7_EXT: &[(u8, char)] = &[
    (0x0A, '\x0C'),
    (0x14, '^'),
    (0x28, '{'),
    (0x29, '}'),
    (0x2F, '\\'),
    (0x3C, '['),
    (0x3D, '~'),
    (0x3E, ']'),
    (0x40, '|'),
    (0x65, '€'),
];

/// Errors returned while encoding or decoding SMS PDUs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PduError {
    Truncated,
    InvalidAddress,
    InvalidMti,
    InvalidDcs,
    InvalidUdh,
    InvalidLength,
    TooManyParts,
    EmptyMessage,
}

/// SMS Data Coding Scheme classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coding {
    Gsm7,
    Data8Bit,
    Ucs2,
}

/// Concatenation metadata from a User Data Header (IEI 0x00 or 0x08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConcatInfo {
    pub reference: u16,
    pub total: u8,
    pub seq: u8,
}

/// Decoded SMS-DELIVER PDU (network -> mobile).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliverPdu {
    pub smsc: String,
    pub sender: String,
    pub timestamp: String,
    pub coding: Coding,
    pub concat: Option<ConcatInfo>,
    pub text: String,
    pub raw_data: Vec<u8>,
}

/// Decoded SMS-SUBMIT PDU (mobile -> network).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmitPdu {
    pub smsc: String,
    pub msg_ref: u8,
    pub recipient: String,
    pub coding: Coding,
    pub concat: Option<ConcatInfo>,
    pub text: String,
}

/// Maps one Unicode scalar to GSM 7-bit basic septet or (0x1B, ext_septet).
fn char_to_gsm7(c: char) -> Option<(Option<u8>, u8)> {
    if c == '\x1B' {
        return None;
    }
    for (i, &g) in GSM7_BASIC.iter().enumerate() {
        if g == c {
            return Some((None, i as u8));
        }
    }
    for &(code, g) in GSM7_EXT {
        if g == c {
            return Some((Some(0x1B), code));
        }
    }
    None
}

/// Returns true when every character of `text` fits in the GSM 7-bit alphabet + extension table.
pub fn is_gsm7(text: &str) -> bool {
    text.chars().all(|c| char_to_gsm7(c).is_some())
}

/// Encodes `text` into GSM 7-bit septets (not yet bit-packed).
pub fn text_to_gsm7_septets(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        let (esc, code) = char_to_gsm7(c)?;
        if let Some(e) = esc {
            out.push(e);
        }
        out.push(code);
    }
    Some(out)
}

/// Decodes unpacked GSM 7-bit septets into a UTF-8 string.
pub fn gsm7_septets_to_text(septets: &[u8]) -> String {
    let mut out = String::with_capacity(septets.len());
    let mut i = 0;
    while i < septets.len() {
        let s = septets[i] & 0x7F;
        if s == 0x1B {
            i += 1;
            if i < septets.len() {
                let ext = septets[i] & 0x7F;
                if let Some(&(_, ch)) = GSM7_EXT.iter().find(|&&(k, _)| k == ext) {
                    out.push(ch);
                } else {
                    out.push(' ');
                }
            }
        } else {
            out.push(GSM7_BASIC[s as usize]);
        }
        i += 1;
    }
    out
}

/// Bit-packs GSM 7-bit septets with `fill_bits` leading zero bits (0..7) into octets.
pub fn pack_gsm7(septets: &[u8], fill_bits: usize) -> Vec<u8> {
    let total_bits = fill_bits + septets.len() * 7;
    let out_len = (total_bits + 7) / 8;
    let mut out = vec![0u8; out_len];
    let mut bit_pos = fill_bits;
    for &s in septets {
        let v = (s & 0x7F) as u16;
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        let shifted = v << bit_off;
        out[byte_idx] |= (shifted & 0xFF) as u8;
        if byte_idx + 1 < out.len() {
            out[byte_idx + 1] |= (shifted >> 8) as u8;
        }
        bit_pos += 7;
    }
    // 3GPP TS 23.038: if 7 trailing spare bits remain in the last octet, pad with CR (0x0D)
    // so the decoder does not mistake padding for a trailing '@' (0x00).
    if total_bits % 8 == 1 && !out.is_empty() {
        let last = out.len() - 1;
        out[last] |= 0x0D << 1;
    }
    out
}

/// Unpacks `count` GSM 7-bit septets from `bytes`, skipping `fill_bits` leading bits (0..7).
pub fn unpack_gsm7(bytes: &[u8], fill_bits: usize, count: usize) -> Result<Vec<u8>, PduError> {
    let needed_bits = fill_bits + count * 7;
    let needed_bytes = (needed_bits + 7) / 8;
    if bytes.len() < needed_bytes {
        return Err(PduError::Truncated);
    }
    let mut out = Vec::with_capacity(count);
    let mut bit_pos = fill_bits;
    for _ in 0..count {
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        let lo = bytes[byte_idx] as u16;
        let hi = if byte_idx + 1 < bytes.len() { bytes[byte_idx + 1] as u16 } else { 0 };
        let val = ((lo | (hi << 8)) >> bit_off) & 0x7F;
        out.push(val as u8);
        bit_pos += 7;
    }
    Ok(out)
}

/// Encodes `text` as big-endian UTF-16 (UCS-2 / 3GPP DCS 0x08).
pub fn encode_ucs2(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 2);
    let mut buf = [0u16; 2];
    for c in text.chars() {
        for &u in c.encode_utf16(&mut buf).iter() {
            out.extend_from_slice(&u.to_be_bytes());
        }
    }
    out
}

/// Decodes big-endian UTF-16 bytes into UTF-8 (replacing unpaired surrogates with U+FFFD).
pub fn decode_ucs2(bytes: &[u8]) -> Result<String, PduError> {
    if bytes.len() % 2 != 0 {
        return Err(PduError::InvalidLength);
    }
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        units.push(u16::from_be_bytes([chunk[0], chunk[1]]));
    }
    let mut out = String::new();
    for r in core::char::decode_utf16(units) {
        out.push(r.unwrap_or('\u{FFFD}'));
    }
    Ok(out)
}

fn bcd_char_to_nibble(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some((c as u8) - b'0'),
        '*' => Some(0xA),
        '#' => Some(0xB),
        'a' => Some(0xC),
        'b' => Some(0xD),
        'c' => Some(0xE),
        _ => None,
    }
}

fn nibble_to_bcd_char(n: u8) -> Option<char> {
    match n & 0x0F {
        0..=9 => Some((b'0' + (n & 0x0F)) as char),
        0xA => Some('*'),
        0xB => Some('#'),
        0xC => Some('a'),
        0xD => Some('b'),
        0xE => Some('c'),
        _ => None,
    }
}

/// Encodes an SMSC (SCA) prefix: empty -> `[0x00]`, otherwise `[len_octets, ton_npi, bcd...]`.
pub fn encode_smsc(smsc: Option<&str>) -> Result<Vec<u8>, PduError> {
    let Some(raw) = smsc else { return Ok(vec![0x00]); };
    if raw.is_empty() {
        return Ok(vec![0x00]);
    }
    let (ton_npi, digits) = if let Some(rest) = raw.strip_prefix('+') {
        (0x91u8, rest)
    } else {
        (0x81u8, raw)
    };
    let nibbles = encode_bcd_digits(digits)?;
    if nibbles.len() + 1 > 12 {
        return Err(PduError::InvalidAddress);
    }
    let mut out = Vec::with_capacity(2 + nibbles.len());
    out.push((1 + nibbles.len()) as u8);
    out.push(ton_npi);
    out.extend_from_slice(&nibbles);
    Ok(out)
}

fn encode_bcd_digits(digits: &str) -> Result<Vec<u8>, PduError> {
    if digits.is_empty() {
        return Err(PduError::InvalidAddress);
    }
    let mut nibs = Vec::with_capacity(digits.len());
    for c in digits.chars() {
        nibs.push(bcd_char_to_nibble(c).ok_or(PduError::InvalidAddress)?);
    }
    let mut out = Vec::with_capacity((nibs.len() + 1) / 2);
    let mut i = 0;
    while i < nibs.len() {
        let lo = nibs[i];
        let hi = if i + 1 < nibs.len() { nibs[i + 1] } else { 0x0F };
        out.push(lo | (hi << 4));
        i += 2;
    }
    Ok(out)
}

/// Encodes TP-DA / TP-OA (`[num_digits, ton_npi, bcd...]`).
pub fn encode_tp_address(addr: &str) -> Result<Vec<u8>, PduError> {
    let (ton_npi, digits) = if let Some(rest) = addr.strip_prefix('+') {
        (0x91u8, rest)
    } else {
        (0x81u8, addr)
    };
    let digit_count = digits.chars().count();
    if digit_count == 0 || digit_count > 20 {
        return Err(PduError::InvalidAddress);
    }
    let bcd = encode_bcd_digits(digits)?;
    let mut out = Vec::with_capacity(2 + bcd.len());
    out.push(digit_count as u8);
    out.push(ton_npi);
    out.extend_from_slice(&bcd);
    Ok(out)
}

/// Decodes SMSC prefix from `pdu`, returning `(smsc_string, bytes_consumed)`.
fn decode_smsc(pdu: &[u8]) -> Result<(String, usize), PduError> {
    if pdu.is_empty() {
        return Err(PduError::Truncated);
    }
    let len = pdu[0] as usize;
    if len == 0 {
        return Ok((String::new(), 1));
    }
    if pdu.len() < 1 + len {
        return Err(PduError::Truncated);
    }
    let ton_npi = pdu[1];
    let mut s = String::new();
    if (ton_npi & 0x70) == 0x10 {
        s.push('+');
    }
    for &b in &pdu[2..1 + len] {
        if let Some(c) = nibble_to_bcd_char(b & 0x0F) {
            s.push(c);
        }
        let hi = (b >> 4) & 0x0F;
        if hi != 0x0F {
            if let Some(c) = nibble_to_bcd_char(hi) {
                s.push(c);
            }
        }
    }
    Ok((s, 1 + len))
}

/// Decodes TP-OA / TP-DA from `pdu`, supporting BCD and alphanumeric (TON=5) addresses.
fn decode_tp_address(pdu: &[u8]) -> Result<(String, usize), PduError> {
    if pdu.len() < 2 {
        return Err(PduError::Truncated);
    }
    let semi_octets = pdu[0] as usize;
    let ton_npi = pdu[1];
    let byte_len = (semi_octets + 1) / 2;
    if pdu.len() < 2 + byte_len {
        return Err(PduError::Truncated);
    }
    let payload = &pdu[2..2 + byte_len];
    let ton = (ton_npi >> 4) & 0x07;
    if ton == 5 {
        // Alphanumeric sender ID: GSM 7-bit packed into `semi_octets * 4` bits.
        let septet_count = (semi_octets * 4) / 7;
        let septets = unpack_gsm7(payload, 0, septet_count)?;
        return Ok((gsm7_septets_to_text(&septets), 2 + byte_len));
    }
    let mut s = String::new();
    if ton == 1 {
        s.push('+');
    }
    let mut remaining = semi_octets;
    for &b in payload {
        if remaining == 0 {
            break;
        }
        if let Some(c) = nibble_to_bcd_char(b & 0x0F) {
            s.push(c);
        }
        remaining -= 1;
        if remaining == 0 {
            break;
        }
        let hi = (b >> 4) & 0x0F;
        if hi != 0x0F {
            if let Some(c) = nibble_to_bcd_char(hi) {
                s.push(c);
            }
        }
        remaining -= 1;
    }
    Ok((s, 2 + byte_len))
}

fn swapped_bcd(b: u8) -> u8 {
    (b & 0x0F).saturating_mul(10).saturating_add((b >> 4) & 0x0F)
}

fn push_two_digits(s: &mut String, v: u8) {
    s.push((b'0' + (v / 10) % 10) as char);
    s.push((b'0' + (v % 10)) as char);
}

/// Decodes a 7-byte 3GPP TP-SCTS timestamp into `"20YY-MM-DD HH:MM:SS+HH:MM"`.
pub fn decode_scts(bytes: &[u8]) -> Result<String, PduError> {
    if bytes.len() < 7 {
        return Err(PduError::Truncated);
    }
    let year = swapped_bcd(bytes[0]);
    let month = swapped_bcd(bytes[1]);
    let day = swapped_bcd(bytes[2]);
    let hour = swapped_bcd(bytes[3]);
    let min = swapped_bcd(bytes[4]);
    let sec = swapped_bcd(bytes[5]);
    let tz_raw = bytes[6];
    let negative = (tz_raw & 0x08) != 0;
    let tz_quarters = ((tz_raw & 0x07) * 10) + ((tz_raw >> 4) & 0x0F);
    let tz_h = tz_quarters / 4;
    let tz_m = (tz_quarters % 4) * 15;
    let mut s = String::with_capacity(25);
    s.push_str("20");
    push_two_digits(&mut s, year);
    s.push('-');
    push_two_digits(&mut s, month);
    s.push('-');
    push_two_digits(&mut s, day);
    s.push(' ');
    push_two_digits(&mut s, hour);
    s.push(':');
    push_two_digits(&mut s, min);
    s.push(':');
    push_two_digits(&mut s, sec);
    s.push(if negative { '-' } else { '+' });
    push_two_digits(&mut s, tz_h);
    s.push(':');
    push_two_digits(&mut s, tz_m);
    Ok(s)
}

fn classify_dcs(dcs: u8) -> Coding {
    // 3GPP TS 23.038 section 4: general data coding (bits 7..6 == 00) and message waiting groups.
    let group = dcs >> 4;
    if (dcs & 0xC0) == 0x00 {
        match (dcs >> 2) & 0x03 {
            0 => Coding::Gsm7,
            1 => Coding::Data8Bit,
            2 => Coding::Ucs2,
            _ => Coding::Gsm7,
        }
    } else if group == 0x0F {
        if (dcs & 0x04) != 0 { Coding::Data8Bit } else { Coding::Gsm7 }
    } else if group == 0x0E {
        Coding::Ucs2
    } else {
        Coding::Gsm7
    }
}

/// Parses UDH IEs and extracts concatenated SMS metadata (IEI 0x00 or 0x08) if present.
fn parse_udh_concat(udh: &[u8]) -> Result<Option<ConcatInfo>, PduError> {
    let mut i = 0;
    let mut concat = None;
    while i < udh.len() {
        if i + 2 > udh.len() {
            return Err(PduError::InvalidUdh);
        }
        let iei = udh[i];
        let iedl = udh[i + 1] as usize;
        i += 2;
        if i + iedl > udh.len() {
            return Err(PduError::InvalidUdh);
        }
        let data = &udh[i..i + iedl];
        match iei {
            0x00 if iedl == 3 => {
                let (reference, total, seq) = (data[0] as u16, data[1], data[2]);
                if total == 0 || seq == 0 || seq > total {
                    return Err(PduError::InvalidUdh);
                }
                concat = Some(ConcatInfo { reference, total, seq });
            }
            0x08 if iedl == 4 => {
                let reference = u16::from_be_bytes([data[0], data[1]]);
                let (total, seq) = (data[2], data[3]);
                if total == 0 || seq == 0 || seq > total {
                    return Err(PduError::InvalidUdh);
                }
                concat = Some(ConcatInfo { reference, total, seq });
            }
            _ => {}
        }
        i += iedl;
    }
    Ok(concat)
}

/// Splits GSM 7-bit septets into segments of at most `max_septets`, never splitting a 0x1B escape pair.
fn split_gsm7_segments(septets: &[u8], max_septets: usize) -> Vec<Vec<u8>> {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < septets.len() {
        let mut end = (i + max_septets).min(septets.len());
        if end < septets.len() && septets[end - 1] == 0x1B {
            end -= 1;
        }
        parts.push(septets[i..end].to_vec());
        i = end;
    }
    if parts.is_empty() {
        parts.push(Vec::new());
    }
    parts
}

/// Splits UTF-8 text into UCS-2 (UTF-16BE) byte segments of at most `max_bytes`, never splitting a character.
fn split_ucs2_segments(text: &str, max_bytes: usize) -> Vec<Vec<u8>> {
    let mut parts = Vec::new();
    let mut cur = Vec::new();
    let mut buf = [0u16; 2];
    for c in text.chars() {
        let encoded = c.encode_utf16(&mut buf);
        let need = encoded.len() * 2;
        if !cur.is_empty() && cur.len() + need > max_bytes {
            parts.push(cur);
            cur = Vec::new();
        }
        for &u in encoded.iter() {
            cur.extend_from_slice(&u.to_be_bytes());
        }
    }
    if !cur.is_empty() || parts.is_empty() {
        parts.push(cur);
    }
    parts
}

/// Encodes an outgoing SMS into one or more SMS-SUBMIT PDUs (with SMSC prefix).
/// Automatically selects GSM 7-bit when representable, otherwise UCS-2 (UTF-16BE),
/// and adds 8-bit UDH concatenation headers when the text requires multiple segments.
pub fn encode_submit(
    to: &str,
    text: &str,
    msg_ref_base: u8,
    concat_ref: u8,
    smsc: Option<&str>,
) -> Result<Vec<Vec<u8>>, PduError> {
    if text.is_empty() {
        return Err(PduError::EmptyMessage);
    }
    let smsc_bytes = encode_smsc(smsc)?;
    let da_bytes = encode_tp_address(to)?;

    if let Some(septets) = text_to_gsm7_septets(text) {
        if septets.len() <= MAX_GSM7_SINGLE {
            let packed = pack_gsm7(&septets, 0);
            let mut pdu = Vec::with_capacity(smsc_bytes.len() + da_bytes.len() + packed.len() + 6);
            pdu.extend_from_slice(&smsc_bytes);
            pdu.push(0x01); // MTI=SMS-SUBMIT, no UDH, no VP
            pdu.push(msg_ref_base);
            pdu.extend_from_slice(&da_bytes);
            pdu.push(0x00); // TP-PID
            pdu.push(0x00); // TP-DCS: GSM 7-bit
            pdu.push(septets.len() as u8);
            pdu.extend_from_slice(&packed);
            return Ok(vec![pdu]);
        }
        let segments = split_gsm7_segments(&septets, MAX_GSM7_MULTI);
        if segments.len() > MAX_CONCAT_PARTS as usize {
            return Err(PduError::TooManyParts);
        }
        let total = segments.len() as u8;
        let mut pdus = Vec::with_capacity(segments.len());
        for (idx, seg) in segments.iter().enumerate() {
            let udh = [0x05u8, 0x00, 0x03, concat_ref, total, (idx + 1) as u8];
            // 6 UDH bytes = 48 bits -> 1 fill bit -> 7 septets header.
            let fill_bits = (7 - (udh.len() * 8) % 7) % 7;
            let udh_septets = (udh.len() * 8 + fill_bits) / 7;
            let packed = pack_gsm7(seg, fill_bits);
            let mut pdu = Vec::with_capacity(smsc_bytes.len() + da_bytes.len() + udh.len() + packed.len() + 6);
            pdu.extend_from_slice(&smsc_bytes);
            pdu.push(0x41); // MTI=SMS-SUBMIT | UDHI (0x40)
            pdu.push(msg_ref_base.wrapping_add(idx as u8));
            pdu.extend_from_slice(&da_bytes);
            pdu.push(0x00); // TP-PID
            pdu.push(0x00); // TP-DCS: GSM 7-bit
            pdu.push((udh_septets + seg.len()) as u8);
            pdu.extend_from_slice(&udh);
            pdu.extend_from_slice(&packed);
            pdus.push(pdu);
        }
        return Ok(pdus);
    }

    let ucs2 = encode_ucs2(text);
    if ucs2.len() <= MAX_UD_OCTETS {
        let mut pdu = Vec::with_capacity(smsc_bytes.len() + da_bytes.len() + ucs2.len() + 6);
        pdu.extend_from_slice(&smsc_bytes);
        pdu.push(0x01); // MTI=SMS-SUBMIT
        pdu.push(msg_ref_base);
        pdu.extend_from_slice(&da_bytes);
        pdu.push(0x00); // TP-PID
        pdu.push(0x08); // TP-DCS: UCS-2
        pdu.push(ucs2.len() as u8);
        pdu.extend_from_slice(&ucs2);
        return Ok(vec![pdu]);
    }
    let segments = split_ucs2_segments(text, MAX_UCS2_MULTI_BYTES);
    if segments.len() > MAX_CONCAT_PARTS as usize {
        return Err(PduError::TooManyParts);
    }
    let total = segments.len() as u8;
    let mut pdus = Vec::with_capacity(segments.len());
    for (idx, seg) in segments.iter().enumerate() {
        let udh = [0x05u8, 0x00, 0x03, concat_ref, total, (idx + 1) as u8];
        let mut pdu = Vec::with_capacity(smsc_bytes.len() + da_bytes.len() + udh.len() + seg.len() + 6);
        pdu.extend_from_slice(&smsc_bytes);
        pdu.push(0x41); // MTI=SMS-SUBMIT | UDHI
        pdu.push(msg_ref_base.wrapping_add(idx as u8));
        pdu.extend_from_slice(&da_bytes);
        pdu.push(0x00); // TP-PID
        pdu.push(0x08); // TP-DCS: UCS-2
        pdu.push((udh.len() + seg.len()) as u8);
        pdu.extend_from_slice(&udh);
        pdu.extend_from_slice(seg);
        pdus.push(pdu);
    }
    Ok(pdus)
}

/// Decodes user data (handling optional UDH, GSM 7-bit fill bits, UCS-2, and 8-bit binary).
fn decode_user_data(
    ud: &[u8],
    udl: usize,
    udhi: bool,
    coding: Coding,
) -> Result<(Option<ConcatInfo>, String, Vec<u8>), PduError> {
    match coding {
        Coding::Gsm7 => {
            if udl > MAX_GSM7_SINGLE {
                return Err(PduError::InvalidLength);
            }
            if udhi {
                if ud.is_empty() {
                    return Err(PduError::InvalidUdh);
                }
                let udhl = ud[0] as usize;
                let header_bytes = 1 + udhl;
                if ud.len() < header_bytes {
                    return Err(PduError::InvalidUdh);
                }
                let concat = parse_udh_concat(&ud[1..header_bytes])?;
                let fill_bits = (7 - (header_bytes * 8) % 7) % 7;
                let header_septets = (header_bytes * 8 + fill_bits) / 7;
                if udl < header_septets {
                    return Err(PduError::InvalidLength);
                }
                let text_septets = udl - header_septets;
                let septets = unpack_gsm7(&ud[header_bytes..], fill_bits, text_septets)?;
                Ok((concat, gsm7_septets_to_text(&septets), Vec::new()))
            } else {
                let septets = unpack_gsm7(ud, 0, udl)?;
                Ok((None, gsm7_septets_to_text(&septets), Vec::new()))
            }
        }
        Coding::Ucs2 => {
            if udl > MAX_UD_OCTETS || ud.len() < udl {
                return Err(PduError::InvalidLength);
            }
            let body = &ud[..udl];
            if udhi {
                if body.is_empty() {
                    return Err(PduError::InvalidUdh);
                }
                let header_bytes = 1 + body[0] as usize;
                if body.len() < header_bytes {
                    return Err(PduError::InvalidUdh);
                }
                let concat = parse_udh_concat(&body[1..header_bytes])?;
                let text = decode_ucs2(&body[header_bytes..])?;
                Ok((concat, text, Vec::new()))
            } else {
                let text = decode_ucs2(body)?;
                Ok((None, text, Vec::new()))
            }
        }
        Coding::Data8Bit => {
            if udl > MAX_UD_OCTETS || ud.len() < udl {
                return Err(PduError::InvalidLength);
            }
            let body = &ud[..udl];
            if udhi {
                if body.is_empty() {
                    return Err(PduError::InvalidUdh);
                }
                let header_bytes = 1 + body[0] as usize;
                if body.len() < header_bytes {
                    return Err(PduError::InvalidUdh);
                }
                let concat = parse_udh_concat(&body[1..header_bytes])?;
                Ok((concat, String::new(), body[header_bytes..].to_vec()))
            } else {
                Ok((None, String::new(), body.to_vec()))
            }
        }
    }
}

/// Decodes an incoming SMS-DELIVER PDU.
pub fn decode_deliver(pdu: &[u8], has_smsc_prefix: bool) -> Result<DeliverPdu, PduError> {
    let mut pos = 0;
    let smsc = if has_smsc_prefix {
        let (s, used) = decode_smsc(pdu)?;
        pos += used;
        s
    } else {
        String::new()
    };
    if pos >= pdu.len() {
        return Err(PduError::Truncated);
    }
    let first = pdu[pos];
    pos += 1;
    if (first & 0x03) != 0x00 {
        return Err(PduError::InvalidMti);
    }
    let udhi = (first & 0x40) != 0;
    let (sender, used) = decode_tp_address(&pdu[pos..])?;
    pos += used;
    if pos + 2 + 7 + 1 > pdu.len() {
        return Err(PduError::Truncated);
    }
    let _pid = pdu[pos];
    let dcs = pdu[pos + 1];
    pos += 2;
    let timestamp = decode_scts(&pdu[pos..pos + 7])?;
    pos += 7;
    let udl = pdu[pos] as usize;
    pos += 1;
    let coding = classify_dcs(dcs);
    let (concat, text, raw_data) = decode_user_data(&pdu[pos..], udl, udhi, coding)?;
    Ok(DeliverPdu { smsc, sender, timestamp, coding, concat, text, raw_data })
}

/// Decodes an outgoing SMS-SUBMIT PDU (useful for storage readback and modem-model tests).
pub fn decode_submit(pdu: &[u8], has_smsc_prefix: bool) -> Result<SubmitPdu, PduError> {
    let mut pos = 0;
    let smsc = if has_smsc_prefix {
        let (s, used) = decode_smsc(pdu)?;
        pos += used;
        s
    } else {
        String::new()
    };
    if pos + 2 > pdu.len() {
        return Err(PduError::Truncated);
    }
    let first = pdu[pos];
    let msg_ref = pdu[pos + 1];
    pos += 2;
    if (first & 0x03) != 0x01 {
        return Err(PduError::InvalidMti);
    }
    let udhi = (first & 0x40) != 0;
    let vpf = (first >> 3) & 0x03;
    let (recipient, used) = decode_tp_address(&pdu[pos..])?;
    pos += used;
    let vp_len = match vpf {
        0 => 0,
        2 => 1,
        1 | 3 => 7,
        _ => 0,
    };
    if pos + 2 + vp_len + 1 > pdu.len() {
        return Err(PduError::Truncated);
    }
    let _pid = pdu[pos];
    let dcs = pdu[pos + 1];
    pos += 2 + vp_len;
    let udl = pdu[pos] as usize;
    pos += 1;
    let coding = classify_dcs(dcs);
    let (concat, text, _) = decode_user_data(&pdu[pos..], udl, udhi, coding)?;
    Ok(SubmitPdu { smsc, msg_ref, recipient, coding, concat, text })
}

/// A reassembled incoming SMS message (either single-part or concatenated multipart).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReassembledSms {
    pub sender: String,
    pub timestamp: String,
    pub parts: u8,
    pub body: String,
}

struct PendingConcat {
    sender: String,
    timestamp: String,
    reference: u16,
    total: u8,
    slots: Vec<Option<String>>,
}

/// Bounded in-memory reassembler for concatenated incoming SMS parts (out-of-order safe).
pub struct MultipartAssembler {
    max_pending: usize,
    pending: Vec<PendingConcat>,
}

impl MultipartAssembler {
    pub fn new(max_pending: usize) -> Self {
        Self { max_pending: max_pending.max(1), pending: Vec::new() }
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Feeds one decoded SMS-DELIVER PDU. Returns `Some(ReassembledSms)` once all parts arrive.
    pub fn push(&mut self, msg: DeliverPdu) -> Result<Option<ReassembledSms>, PduError> {
        let Some(concat) = msg.concat else {
            return Ok(Some(ReassembledSms {
                sender: msg.sender,
                timestamp: msg.timestamp,
                parts: 1,
                body: msg.text,
            }));
        };
        if concat.total == 0 || concat.total > MAX_CONCAT_PARTS || concat.seq == 0 || concat.seq > concat.total {
            return Err(PduError::InvalidUdh);
        }
        let idx = if let Some(pos) = self.pending.iter().position(|p| {
            p.sender == msg.sender && p.reference == concat.reference && p.total == concat.total
        }) {
            pos
        } else {
            if self.pending.len() >= self.max_pending {
                self.pending.remove(0);
            }
            self.pending.push(PendingConcat {
                sender: msg.sender.clone(),
                timestamp: msg.timestamp.clone(),
                reference: concat.reference,
                total: concat.total,
                slots: vec![None; concat.total as usize],
            });
            self.pending.len() - 1
        };
        let slot_idx = (concat.seq - 1) as usize;
        if self.pending[idx].slots[slot_idx].is_none() {
            self.pending[idx].slots[slot_idx] = Some(msg.text);
        }
        if self.pending[idx].slots.iter().all(|s| s.is_some()) {
            let done = self.pending.remove(idx);
            let mut body = String::new();
            for part in done.slots {
                if let Some(t) = part {
                    body.push_str(&t);
                }
            }
            return Ok(Some(ReassembledSms {
                sender: done.sender,
                timestamp: done.timestamp,
                parts: done.total,
                body,
            }));
        }
        Ok(None)
    }
}
