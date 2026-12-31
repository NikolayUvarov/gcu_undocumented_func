// Zero-`alloc` RFC 5322 / MIME (RFC 2045–2049, RFC 2047, RFC 2231, RFC 3676 `format=flowed`) and IMAP4rev2 (RFC 9051)
// session parser for `parse --session` (`parse.wit` 5.3.0, 261-NET-0119, MC-11.3, MC-11.5, MC-11.11).
// Runs strictly in caller-provided static `.bss` storage (`MailSessionState`) without `GlobalAlloc` or dynamic pages.

use crate::idl::codec::{List, Text};
use crate::idl::parse;

pub const MIME_RAW_MAX: usize = 384 * 1024;
pub const MIME_NESTED_SCRATCH_MAX: usize = 64 * 1024;
pub const MIME_DECODED_MAX: usize = 320 * 1024;
pub const MIME_PARTS_MAX: usize = 64;
pub const MIME_DEPTH_MAX: usize = 8;
pub const MIME_LEVEL_HDR_BYTES: usize = 8192;
pub const MIME_LEVEL_HDR_SLOTS: usize = 64;

pub const IMAP_BUF_MAX: usize = 448 * 1024;
pub const IMAP_BODY_MAX: usize = 384 * 1024;
pub const IMAP_SEARCH_MAX: usize = 16_384;
pub const PART_CHUNK_MAX: usize = 4000;

const CTE_IDENTITY: u8 = 0;
const CTE_BASE64: u8 = 1;
const CTE_QP: u8 = 2;

const CP1252_80_9F: [char; 32] = [
    '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž', '\u{FFFD}',
    '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{FFFD}', 'ž', 'Ÿ',
];

const CP1251_80_BF: [char; 64] = [
    'Ђ', 'Ѓ', '‚', 'ѓ', '„', '…', '†', '‡', '€', '‰', 'Љ', '‹', 'Њ', 'Ќ', 'Ћ', 'Џ',
    'ђ', '‘', '’', '“', '”', '•', '–', '—', '\u{FFFD}', '™', 'љ', '›', 'њ', 'ќ', 'ћ', 'џ',
    '\u{00A0}', 'Ў', 'ў', 'Ј', '¤', 'Ґ', '¦', '§', 'Ё', '©', 'Є', '«', '¬', '\u{00AD}', '®', 'Ї',
    '°', '±', 'І', 'і', 'ґ', 'µ', '¶', '·', 'ё', '№', 'є', '»', 'ј', 'Ѕ', 'ѕ', 'ї',
];

const KOI8R_C0_FF: [char; 64] = [
    'ю', 'а', 'б', 'ц', 'д', 'е', 'ф', 'г', 'х', 'и', 'й', 'к', 'л', 'м', 'н', 'о',
    'п', 'я', 'р', 'с', 'т', 'у', 'ж', 'в', 'ь', 'ы', 'з', 'ш', 'э', 'щ', 'ч', 'ъ',
    'Ю', 'А', 'Б', 'Ц', 'Д', 'Е', 'Ф', 'Г', 'Х', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О',
    'П', 'Я', 'Р', 'С', 'Т', 'У', 'Ж', 'В', 'Ь', 'Ы', 'З', 'Ш', 'Э', 'Щ', 'Ч', 'Ъ',
];

#[derive(Clone, Copy)]
pub struct HdrSpan {
    pub name_off: u16,
    pub name_len: u16,
    pub val_off: u16,
    pub val_len: u16,
}

#[derive(Clone, Copy)]
pub struct RawMimePart {
    pub kind: u8, // 0 = text-plain, 1 = text-html, 2 = attachment
    pub cte: u8,
    pub flowed: bool,
    pub delsp: bool,
    pub in_nested_scratch: bool,
    pub body_off: u32,
    pub body_len: u32,
    pub decoded_len: u32,
    pub media_type: [u8; 128],
    pub media_type_len: u8,
    pub charset: [u8; 40],
    pub charset_len: u8,
    pub disposition: [u8; 32],
    pub disposition_len: u8,
    pub filename: [u8; 128],
    pub filename_len: u8,
    pub content_id: [u8; 128],
    pub content_id_len: u8,
}

pub struct MailSessionState {
    // --- MIME session storage ---
    pub mime_ready: bool,
    pub mime_raw: [u8; MIME_RAW_MAX],
    pub mime_raw_len: usize,
    pub mime_nested: [u8; MIME_NESTED_SCRATCH_MAX],
    pub mime_nested_len: usize,
    pub mime_hdr_pool: [[u8; MIME_LEVEL_HDR_BYTES]; MIME_DEPTH_MAX + 1],
    pub mime_hdr_spans: [[HdrSpan; MIME_LEVEL_HDR_SLOTS]; MIME_DEPTH_MAX + 1],
    pub mime_hdr_counts: [usize; MIME_DEPTH_MAX + 1],
    pub mime_parts: [RawMimePart; MIME_PARTS_MAX],
    pub mime_part_count: u16,
    pub mime_parts_visited: usize,
    pub mime_cached_part: u16,
    pub mime_decoded: [u8; MIME_DECODED_MAX],
    pub mime_decoded_len: usize,
    pub mime_work: [u8; MIME_DECODED_MAX],
    pub mime_env_cache: parse::MimeEnvelope,

    // --- IMAP session storage ---
    pub imap_buf: [u8; IMAP_BUF_MAX],
    pub imap_len: usize,
    pub imap_seg_start: usize,
    pub imap_scan_pos: usize,
    pub imap_has_body: bool,
    pub imap_body: [u8; IMAP_BODY_MAX],
    pub imap_body_len: usize,
    pub imap_search_uids: [u32; IMAP_SEARCH_MAX],
    pub imap_search_count: usize,
    pub imap_str_scratch: [u8; 4096],
}

fn push_char_utf8(out: &mut [u8], pos: &mut usize, ch: char) -> bool {
    let mut tmp = [0u8; 4];
    let enc = ch.encode_utf8(&mut tmp).as_bytes();
    if *pos + enc.len() > out.len() {
        return false;
    }
    out[*pos..*pos + enc.len()].copy_from_slice(enc);
    *pos += enc.len();
    true
}

fn push_bytes(out: &mut [u8], pos: &mut usize, src: &[u8]) {
    let room = out.len().saturating_sub(*pos);
    let n = room.min(src.len());
    out[*pos..*pos + n].copy_from_slice(&src[..n]);
    *pos += n;
}

pub fn utf8_truncate(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn sanitize_char_filter(ch: char) -> Option<char> {
    match ch {
        '\n' => Some('\n'),
        '\r' => None,
        '\t' => Some(' '),
        '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}' => None,
        c if (c as u32) < 0x20 || ((0x7F..=0x9F).contains(&(c as u32))) => Some('?'),
        c => Some(c),
    }
}

/// Decodes arbitrary bytes as lossy UTF-8 and applies `html::sanitize_text` rules into `out`.
pub fn sanitize_text_lossy_into(input: &[u8], out: &mut [u8]) -> usize {
    let mut pos = 0usize;
    let mut rest = input;
    while !rest.is_empty() {
        match core::str::from_utf8(rest) {
            Ok(valid) => {
                for ch in valid.chars() {
                    if let Some(clean) = sanitize_char_filter(ch) {
                        if !push_char_utf8(out, &mut pos, clean) {
                            return pos;
                        }
                    }
                }
                break;
            }
            Err(e) => {
                let up_to = e.valid_up_to();
                if up_to > 0 {
                    if let Ok(valid) = core::str::from_utf8(&rest[..up_to]) {
                        for ch in valid.chars() {
                            if let Some(clean) = sanitize_char_filter(ch) {
                                if !push_char_utf8(out, &mut pos, clean) {
                                    return pos;
                                }
                            }
                        }
                    }
                }
                if !push_char_utf8(out, &mut pos, '\u{FFFD}') {
                    return pos;
                }
                let skip = e.error_len().unwrap_or(1).max(1);
                rest = &rest[(up_to + skip).min(rest.len())..];
            }
        }
    }
    pos
}

/// Decodes arbitrary bytes as lossy UTF-8 and applies `html::sanitize_inline` rules (single line, trimmed) into `out`.
pub fn sanitize_inline_lossy_into(input: &[u8], out: &mut [u8]) -> usize {
    let mut pos = 0usize;
    let mut emit = |ch: char| -> bool {
        let Some(clean) = sanitize_char_filter(ch) else { return true };
        if clean == '\n' {
            if pos > 0 && out[pos - 1] != b' ' {
                return push_char_utf8(out, &mut pos, ' ');
            }
            return true;
        }
        push_char_utf8(out, &mut pos, clean)
    };

    let mut rest = input;
    while !rest.is_empty() {
        match core::str::from_utf8(rest) {
            Ok(valid) => {
                for ch in valid.chars() {
                    if !emit(ch) {
                        break;
                    }
                }
                break;
            }
            Err(e) => {
                let up_to = e.valid_up_to();
                if up_to > 0 {
                    if let Ok(valid) = core::str::from_utf8(&rest[..up_to]) {
                        for ch in valid.chars() {
                            if !emit(ch) {
                                break;
                            }
                        }
                    }
                }
                let _ = emit('\u{FFFD}');
                let skip = e.error_len().unwrap_or(1).max(1);
                rest = &rest[(up_to + skip).min(rest.len())..];
            }
        }
    }

    let s = core::str::from_utf8(&out[..pos]).unwrap_or("");
    let trimmed = s.trim();
    if trimmed.len() == pos {
        return pos;
    }
    let start = trimmed.as_ptr() as usize - out.as_ptr() as usize;
    let len = trimmed.len();
    out.copy_within(start..start + len, 0);
    len
}

fn text_inline<const N: usize>(input: &[u8]) -> Text<N> {
    let mut buf = [0u8; N];
    let n = sanitize_inline_lossy_into(input, &mut buf);
    let s = core::str::from_utf8(&buf[..n]).unwrap_or("");
    Text::new(utf8_truncate(s, N)).unwrap_or_default()
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn base64_decode_strict_into(input: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut pos = 0usize;
    let mut quad = [0u8; 4];
    let mut pad = 0usize;
    let mut qlen = 0usize;
    let mut seen_pad = false;

    for &b in input {
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            continue;
        }
        if b == b'=' {
            seen_pad = true;
            quad[qlen] = 0;
            pad += 1;
            qlen += 1;
        } else if seen_pad {
            return None;
        } else if let Some(v) = b64_val(b) {
            quad[qlen] = v;
            qlen += 1;
        } else {
            return None;
        }
        if qlen == 4 {
            if pad >= 3 {
                return None;
            }
            let triple = ((quad[0] as u32) << 18)
                | ((quad[1] as u32) << 12)
                | ((quad[2] as u32) << 6)
                | (quad[3] as u32);
            if pos < out.len() {
                out[pos] = ((triple >> 16) & 0xFF) as u8;
                pos += 1;
            }
            if pad < 2 && pos < out.len() {
                out[pos] = ((triple >> 8) & 0xFF) as u8;
                pos += 1;
            }
            if pad < 1 && pos < out.len() {
                out[pos] = (triple & 0xFF) as u8;
                pos += 1;
            }
            qlen = 0;
            pad = 0;
        }
    }
    if qlen != 0 {
        if seen_pad || qlen == 1 {
            return None;
        }
        let triple = ((quad[0] as u32) << 18)
            | ((quad[1] as u32) << 12)
            | (if qlen > 2 { (quad[2] as u32) << 6 } else { 0 });
        if pos < out.len() {
            out[pos] = ((triple >> 16) & 0xFF) as u8;
            pos += 1;
        }
        if qlen == 3 && pos < out.len() {
            out[pos] = ((triple >> 8) & 0xFF) as u8;
            pos += 1;
        }
    }
    Some(pos)
}

fn base64_decode_tolerant_into(input: &[u8], out: &mut [u8]) -> usize {
    if let Some(n) = base64_decode_strict_into(input, out) {
        return n;
    }
    let mut pos = 0usize;
    let mut quad = [0u8; 4];
    let mut qlen = 0usize;
    for &b in input {
        if b == b'=' {
            break;
        }
        if let Some(v) = b64_val(b) {
            quad[qlen] = v;
            qlen += 1;
            if qlen == 4 {
                let triple = ((quad[0] as u32) << 18)
                    | ((quad[1] as u32) << 12)
                    | ((quad[2] as u32) << 6)
                    | (quad[3] as u32);
                if pos < out.len() {
                    out[pos] = ((triple >> 16) & 0xFF) as u8;
                    pos += 1;
                }
                if pos < out.len() {
                    out[pos] = ((triple >> 8) & 0xFF) as u8;
                    pos += 1;
                }
                if pos < out.len() {
                    out[pos] = (triple & 0xFF) as u8;
                    pos += 1;
                }
                qlen = 0;
            }
        }
    }
    if qlen >= 2 {
        let triple = ((quad[0] as u32) << 18)
            | ((quad[1] as u32) << 12)
            | (if qlen > 2 { (quad[2] as u32) << 6 } else { 0 });
        if pos < out.len() {
            out[pos] = ((triple >> 16) & 0xFF) as u8;
            pos += 1;
        }
        if qlen == 3 && pos < out.len() {
            out[pos] = ((triple >> 8) & 0xFF) as u8;
            pos += 1;
        }
    }
    pos
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

fn qp_decode_into(input: &[u8], underscore_as_space: bool, out: &mut [u8]) -> usize {
    let mut pos = 0usize;
    let mut i = 0usize;
    while i < input.len() && pos < out.len() {
        let b = input[i];
        if underscore_as_space && b == b'_' {
            out[pos] = b' ';
            pos += 1;
            i += 1;
        } else if b == b'=' {
            let mut j = i + 1;
            while j < input.len() && (input[j] == b' ' || input[j] == b'\t') {
                j += 1;
            }
            if j < input.len() && input[j] == b'\r' && j + 1 < input.len() && input[j + 1] == b'\n' {
                i = j + 2;
                continue;
            }
            if j < input.len() && input[j] == b'\n' {
                i = j + 1;
                continue;
            }
            if i + 2 < input.len() {
                if let (Some(hi), Some(lo)) = (hex_val(input[i + 1]), hex_val(input[i + 2])) {
                    out[pos] = (hi << 4) | lo;
                    pos += 1;
                    i += 3;
                    continue;
                }
            }
            out[pos] = b'=';
            pos += 1;
            i += 1;
        } else {
            out[pos] = b;
            pos += 1;
            i += 1;
        }
    }
    pos
}

fn charset_base_lower<'a>(charset: &[u8], buf: &'a mut [u8; 40]) -> &'a [u8] {
    let head = match charset.iter().position(|&b| b == b'*') {
        Some(idx) => &charset[..idx],
        None => charset,
    };
    let trimmed = trim_ascii(head);
    let n = trimmed.len().min(buf.len());
    for i in 0..n {
        buf[i] = trimmed[i].to_ascii_lowercase();
    }
    &buf[..n]
}

/// Converts decoded MIME bytes from `charset` to UTF-8 into `out`, returning written byte count.
pub fn decode_charset_into(bytes: &[u8], charset: &[u8], out: &mut [u8]) -> usize {
    let mut cs_buf = [0u8; 40];
    let cs = charset_base_lower(charset, &mut cs_buf);
    let mut pos = 0usize;

    match cs {
        b"iso-8859-1" | b"latin1" | b"latin-1" | b"iso_8859-1" => {
            for &b in bytes {
                if !push_char_utf8(out, &mut pos, b as char) {
                    break;
                }
            }
            pos
        }
        b"windows-1252" | b"cp1252" => {
            for &b in bytes {
                let ch = if (0x80..=0x9F).contains(&b) {
                    CP1252_80_9F[(b - 0x80) as usize]
                } else {
                    b as char
                };
                if !push_char_utf8(out, &mut pos, ch) {
                    break;
                }
            }
            pos
        }
        b"windows-1251" | b"cp1251" => {
            for &b in bytes {
                let ch = match b {
                    0x00..=0x7F => b as char,
                    0x80..=0xBF => CP1251_80_BF[(b - 0x80) as usize],
                    0xC0..=0xFF => char::from_u32(0x0410 + (b - 0xC0) as u32).unwrap_or('\u{FFFD}'),
                };
                if !push_char_utf8(out, &mut pos, ch) {
                    break;
                }
            }
            pos
        }
        b"koi8-r" | b"koi8r" => {
            for &b in bytes {
                let ch = match b {
                    0x00..=0x7F => b as char,
                    0xA3 => 'ё',
                    0xB3 => 'Ё',
                    0xC0..=0xFF => KOI8R_C0_FF[(b - 0xC0) as usize],
                    _ => '\u{FFFD}',
                };
                if !push_char_utf8(out, &mut pos, ch) {
                    break;
                }
            }
            pos
        }
        _ => {
            // UTF-8 / US-ASCII / unknown fallback: lossy UTF-8 without control stripping yet.
            let mut rest = bytes;
            while !rest.is_empty() {
                match core::str::from_utf8(rest) {
                    Ok(valid) => {
                        let sub = utf8_truncate(valid, out.len().saturating_sub(pos));
                        push_bytes(out, &mut pos, sub.as_bytes());
                        break;
                    }
                    Err(e) => {
                        let up_to = e.valid_up_to();
                        if up_to > 0 {
                            if let Ok(valid) = core::str::from_utf8(&rest[..up_to]) {
                                let sub = utf8_truncate(valid, out.len().saturating_sub(pos));
                                push_bytes(out, &mut pos, sub.as_bytes());
                            }
                        }
                        if !push_char_utf8(out, &mut pos, '\u{FFFD}') {
                            break;
                        }
                        let skip = e.error_len().unwrap_or(1).max(1);
                        rest = &rest[(up_to + skip).min(rest.len())..];
                    }
                }
            }
            pos
        }
    }
}

fn parse_encoded_word_at<'a>(s: &'a [u8], decoded_out: &mut [u8]) -> Option<(&'a [u8], usize, usize)> {
    if !s.starts_with(b"=?") {
        return None;
    }
    let rest = &s[2..];
    let q1 = rest.iter().position(|&b| b == b'?')?;
    let charset = &rest[..q1];
    if charset.is_empty() || charset.iter().any(u8::is_ascii_whitespace) {
        return None;
    }
    let after_cs = &rest[q1 + 1..];
    let q2 = after_cs.iter().position(|&b| b == b'?')?;
    if q2 != 1 {
        return None;
    }
    let enc_ch = after_cs[0].to_ascii_uppercase();
    if enc_ch != b'B' && enc_ch != b'Q' {
        return None;
    }
    let after_enc = &after_cs[2..];
    let mut end_q = None;
    let mut k = 0usize;
    while k + 1 < after_enc.len() {
        if after_enc[k] == b'?' && after_enc[k + 1] == b'=' {
            end_q = Some(k);
            break;
        }
        k += 1;
    }
    let end_q = end_q?;
    let payload = &after_enc[..end_q];
    if payload.iter().any(|&b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')) {
        return None;
    }
    let dec_len = if enc_ch == b'B' {
        base64_decode_strict_into(payload, decoded_out)?
    } else {
        qp_decode_into(payload, true, decoded_out)
    };
    let consumed = 2 + q1 + 1 + 1 + 1 + end_q + 2;
    Some((charset, dec_len, consumed))
}

/// Decodes RFC 2047 encoded-words (`=?charset?B|Q?...?=`) anywhere in `raw`, collapsing linear whitespace between
/// adjacent encoded-words and rejoining multi-byte sequences split across same-charset words, then sanitizes inline.
pub fn decode_rfc2047_into(raw: &[u8], out: &mut [u8]) -> usize {
    let mut raw_stage = [0u8; 2048];
    let mut stage_pos = 0usize;
    let mut pending_cs = [0u8; 40];
    let mut pending_cs_len = 0usize;
    let mut pending_bytes = [0u8; 1024];
    let mut pending_len = 0usize;
    let mut between_ws = [0u8; 128];
    let mut between_len = 0usize;
    let mut word_buf = [0u8; 512];
    let mut cs_conv = [0u8; 1536];

    let flush_pending = |stage: &mut [u8],
                         s_pos: &mut usize,
                         p_cs: &[u8],
                         p_cs_len: &mut usize,
                         p_bytes: &[u8],
                         p_len: &mut usize,
                         conv: &mut [u8]| {
        if *p_len > 0 {
            let n = decode_charset_into(&p_bytes[..*p_len], &p_cs[..*p_cs_len], conv);
            push_bytes(stage, s_pos, &conv[..n]);
            *p_len = 0;
            *p_cs_len = 0;
        }
    };

    let mut i = 0usize;
    while i < raw.len() && stage_pos < raw_stage.len() {
        if raw[i..].starts_with(b"=?") {
            if let Some((cs_raw, dec_len, consumed)) = parse_encoded_word_at(&raw[i..], &mut word_buf) {
                between_len = 0;
                let mut cs_low = [0u8; 40];
                let cs_n = cs_raw.len().min(40);
                for k in 0..cs_n {
                    cs_low[k] = cs_raw[k].to_ascii_lowercase();
                }
                if pending_len > 0
                    && (&pending_cs[..pending_cs_len] != &cs_low[..cs_n]
                        || pending_len + dec_len > pending_bytes.len())
                {
                    flush_pending(
                        &mut raw_stage,
                        &mut stage_pos,
                        &pending_cs,
                        &mut pending_cs_len,
                        &pending_bytes,
                        &mut pending_len,
                        &mut cs_conv,
                    );
                }
                pending_cs[..cs_n].copy_from_slice(&cs_low[..cs_n]);
                pending_cs_len = cs_n;
                let room = pending_bytes.len().saturating_sub(pending_len);
                let copy_n = room.min(dec_len);
                pending_bytes[pending_len..pending_len + copy_n].copy_from_slice(&word_buf[..copy_n]);
                pending_len += copy_n;
                i += consumed;
                while i < raw.len() && matches!(raw[i], b' ' | b'\t' | b'\r' | b'\n') {
                    if between_len < between_ws.len() {
                        between_ws[between_len] = raw[i];
                        between_len += 1;
                    }
                    i += 1;
                }
                continue;
            }
        }
        flush_pending(
            &mut raw_stage,
            &mut stage_pos,
            &pending_cs,
            &mut pending_cs_len,
            &pending_bytes,
            &mut pending_len,
            &mut cs_conv,
        );
        if between_len > 0 {
            push_bytes(&mut raw_stage, &mut stage_pos, &between_ws[..between_len]);
            between_len = 0;
        }
        if stage_pos < raw_stage.len() {
            raw_stage[stage_pos] = raw[i];
            stage_pos += 1;
        }
        i += 1;
    }
    flush_pending(
        &mut raw_stage,
        &mut stage_pos,
        &pending_cs,
        &mut pending_cs_len,
        &pending_bytes,
        &mut pending_len,
        &mut cs_conv,
    );
    if between_len > 0 {
        push_bytes(&mut raw_stage, &mut stage_pos, &between_ws[..between_len]);
    }
    sanitize_inline_lossy_into(&raw_stage[..stage_pos], out)
}

fn text_rfc2047<const N: usize>(raw: &[u8]) -> Text<N> {
    let mut buf = [0u8; N];
    let n = decode_rfc2047_into(raw, &mut buf);
    let s = core::str::from_utf8(&buf[..n]).unwrap_or("");
    Text::new(utf8_truncate(s, N)).unwrap_or_default()
}

fn trim_ascii_start(mut s: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = s.split_first() {
        if matches!(first, b' ' | b'\t' | b'\r' | b'\n') {
            s = rest;
        } else {
            break;
        }
    }
    s
}

fn trim_ascii_end(mut s: &[u8]) -> &[u8] {
    while let Some((&last, rest)) = s.split_last() {
        if matches!(last, b' ' | b'\t' | b'\r' | b'\n') {
            s = rest;
        } else {
            break;
        }
    }
    s
}

fn trim_ascii(s: &[u8]) -> &[u8] {
    trim_ascii_end(trim_ascii_start(s))
}

fn strip_outer_quotes(s: &[u8]) -> &[u8] {
    if s.len() >= 2 && s[0] == b'"' && s[s.len() - 1] == b'"' {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn extract_comments_bytes(s: &[u8], main_out: &mut [u8; 512], comment_out: &mut [u8; 512]) -> (usize, usize) {
    let mut m_len = 0usize;
    let mut c_len = 0usize;
    let mut depth = 0usize;
    let mut in_quote = false;
    let mut escaped = false;

    for &b in s {
        if escaped {
            if depth > 0 {
                if c_len < comment_out.len() {
                    comment_out[c_len] = b;
                    c_len += 1;
                }
            } else if m_len < main_out.len() {
                main_out[m_len] = b;
                m_len += 1;
            }
            escaped = false;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            continue;
        }
        if b == b'"' && depth == 0 {
            in_quote = !in_quote;
            if m_len < main_out.len() {
                main_out[m_len] = b;
                m_len += 1;
            }
            continue;
        }
        if !in_quote {
            if b == b'(' {
                if depth > 0 && c_len < comment_out.len() {
                    comment_out[c_len] = b;
                    c_len += 1;
                }
                depth += 1;
                continue;
            }
            if b == b')' && depth > 0 {
                depth -= 1;
                if depth > 0 && c_len < comment_out.len() {
                    comment_out[c_len] = b;
                    c_len += 1;
                }
                continue;
            }
        }
        if depth > 0 {
            if c_len < comment_out.len() {
                comment_out[c_len] = b;
                c_len += 1;
            }
        } else if m_len < main_out.len() {
            main_out[m_len] = b;
            m_len += 1;
        }
    }
    (m_len, c_len)
}

fn parse_single_address(token: &[u8]) -> Option<parse::MimeAddress> {
    let t = trim_ascii(token);
    if t.is_empty() {
        return None;
    }
    let lt = t.iter().rposition(|&b| b == b'<');
    let gt = t.iter().rposition(|&b| b == b'>');
    if let (Some(lt), Some(gt)) = (lt, gt) {
        if lt < gt {
            let email = text_inline(trim_ascii(&t[lt + 1..gt]));
            if email.as_str().is_empty() {
                return None;
            }
            let raw_name = strip_outer_quotes(trim_ascii(&t[..lt]));
            let name = text_rfc2047(raw_name);
            return Some(parse::MimeAddress { name, email });
        }
    }
    let mut main_buf = [0u8; 512];
    let mut comment_buf = [0u8; 512];
    let (m_len, c_len) = extract_comments_bytes(t, &mut main_buf, &mut comment_buf);
    let email = text_inline(strip_outer_quotes(trim_ascii(&main_buf[..m_len])));
    if email.as_str().is_empty() {
        return None;
    }
    let name = text_rfc2047(trim_ascii(&comment_buf[..c_len]));
    Some(parse::MimeAddress { name, email })
}

pub fn parse_address_list_into<const M: usize>(raw: &[u8], out: &mut List<parse::MimeAddress, M>) {
    let mut cur = [0u8; 768];
    let mut cur_len = 0usize;
    let mut in_quote = false;
    let mut escaped = false;
    let mut paren_depth = 0usize;
    let mut angle_depth = 0usize;

    for &b in raw {
        if escaped {
            if cur_len < cur.len() {
                cur[cur_len] = b;
                cur_len += 1;
            }
            escaped = false;
            continue;
        }
        if b == b'\\' && (in_quote || paren_depth > 0) {
            if cur_len < cur.len() {
                cur[cur_len] = b;
                cur_len += 1;
            }
            escaped = true;
            continue;
        }
        if b == b'"' && paren_depth == 0 {
            in_quote = !in_quote;
            if cur_len < cur.len() {
                cur[cur_len] = b;
                cur_len += 1;
            }
            continue;
        }
        if !in_quote {
            match b {
                b'(' => {
                    paren_depth += 1;
                    if cur_len < cur.len() {
                        cur[cur_len] = b;
                        cur_len += 1;
                    }
                    continue;
                }
                b')' if paren_depth > 0 => {
                    paren_depth -= 1;
                    if cur_len < cur.len() {
                        cur[cur_len] = b;
                        cur_len += 1;
                    }
                    continue;
                }
                b'<' if paren_depth == 0 => {
                    angle_depth += 1;
                    if cur_len < cur.len() {
                        cur[cur_len] = b;
                        cur_len += 1;
                    }
                    continue;
                }
                b'>' if paren_depth == 0 && angle_depth > 0 => {
                    angle_depth -= 1;
                    if cur_len < cur.len() {
                        cur[cur_len] = b;
                        cur_len += 1;
                    }
                    continue;
                }
                b':' if paren_depth == 0 && angle_depth == 0 => {
                    cur_len = 0;
                    continue;
                }
                b',' | b';' if paren_depth == 0 && angle_depth == 0 => {
                    if let Some(addr) = parse_single_address(&cur[..cur_len]) {
                        let _ = out.push(addr);
                    }
                    cur_len = 0;
                    continue;
                }
                _ => {}
            }
        }
        if cur_len < cur.len() {
            cur[cur_len] = b;
            cur_len += 1;
        }
    }
    if let Some(addr) = parse_single_address(&cur[..cur_len]) {
        let _ = out.push(addr);
    }
}

fn extract_msg_ids_into<const N: usize, const M: usize>(raw: &[u8], out: &mut List<Text<N>, M>) {
    let mut rest = raw;
    while let Some(lt) = rest.iter().position(|&b| b == b'<') {
        if let Some(gt_rel) = rest[lt + 1..].iter().position(|&b| b == b'>') {
            let id = text_inline::<N>(&rest[lt..=lt + 1 + gt_rel]);
            if !id.as_str().is_empty() {
                let _ = out.push(id);
            }
            rest = &rest[lt + 1 + gt_rel + 1..];
        } else {
            break;
        }
    }
}

/// Unfolds RFC 5322 / MIME headers into `pool` and `spans`, returning `(header_count, body_start_offset)`.
fn unfold_headers_into(
    raw: &[u8],
    pool: &mut [u8; MIME_LEVEL_HDR_BYTES],
    spans: &mut [HdrSpan; MIME_LEVEL_HDR_SLOTS],
) -> (usize, usize) {
    let mut head_end = raw.len();
    let mut body_start = raw.len();
    let mut i = 0usize;
    while i < raw.len() {
        if i + 3 < raw.len() && &raw[i..i + 4] == b"\r\n\r\n" {
            head_end = i;
            body_start = i + 4;
            break;
        }
        if i + 1 < raw.len() && &raw[i..i + 2] == b"\n\n" {
            head_end = i;
            body_start = i + 2;
            break;
        }
        if i == 0 && raw.starts_with(b"\r\n") {
            head_end = 0;
            body_start = 2;
            break;
        }
        if i == 0 && raw.starts_with(b"\n") {
            head_end = 0;
            body_start = 1;
            break;
        }
        i += 1;
    }

    // First unfold physical lines into `pool` as `[line0][line1]...` tracking `(line_off, line_len)`.
    let mut line_offs = [(0u16, 0u16); MIME_LEVEL_HDR_SLOTS];
    let mut line_cnt = 0usize;
    let mut pool_pos = 0usize;

    for raw_line in raw[..head_end].split(|&b| b == b'\n') {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        if line.is_empty() {
            continue;
        }
        if (line[0] == b' ' || line[0] == b'\t') && line_cnt > 0 {
            let trimmed = trim_ascii_start(line);
            if !trimmed.is_empty() && pool_pos + 1 < pool.len() {
                pool[pool_pos] = b' ';
                pool_pos += 1;
                let room = pool.len().saturating_sub(pool_pos);
                let copy_n = room.min(trimmed.len());
                pool[pool_pos..pool_pos + copy_n].copy_from_slice(&trimmed[..copy_n]);
                pool_pos += copy_n;
                line_offs[line_cnt - 1].1 = (pool_pos - line_offs[line_cnt - 1].0 as usize) as u16;
            }
        } else if line_cnt < MIME_LEVEL_HDR_SLOTS && pool_pos < pool.len() {
            let start = pool_pos;
            let room = pool.len() - pool_pos;
            let copy_n = room.min(line.len());
            pool[pool_pos..pool_pos + copy_n].copy_from_slice(&line[..copy_n]);
            pool_pos += copy_n;
            line_offs[line_cnt] = (start as u16, copy_n as u16);
            line_cnt += 1;
        }
    }

    let mut hdr_cnt = 0usize;
    for &(off, len) in &line_offs[..line_cnt] {
        let slice = &pool[off as usize..off as usize + len as usize];
        let Some(colon) = slice.iter().position(|&b| b == b':') else { continue };
        let name_raw = trim_ascii(&slice[..colon]);
        if name_raw.is_empty() {
            continue;
        }
        let val_raw = trim_ascii(&slice[colon + 1..]);
        let name_off = (name_raw.as_ptr() as usize - pool.as_ptr() as usize) as u16;
        let val_off = (val_raw.as_ptr() as usize - pool.as_ptr() as usize) as u16;
        spans[hdr_cnt] = HdrSpan {
            name_off,
            name_len: name_raw.len() as u16,
            val_off,
            val_len: val_raw.len() as u16,
        };
        hdr_cnt += 1;
    }
    (hdr_cnt, body_start)
}

fn find_header<'a>(pool: &'a [u8; MIME_LEVEL_HDR_BYTES], spans: &[HdrSpan], name: &[u8]) -> Option<&'a [u8]> {
    for sp in spans {
        let n = &pool[sp.name_off as usize..sp.name_off as usize + sp.name_len as usize];
        if n.eq_ignore_ascii_case(name) {
            return Some(&pool[sp.val_off as usize..sp.val_off as usize + sp.val_len as usize]);
        }
    }
    None
}

struct ParsedMedia {
    primary: [u8; 64],
    primary_len: usize,
    sub: [u8; 64],
    sub_len: usize,
    boundary: [u8; 128],
    boundary_len: usize,
    has_boundary: bool,
    charset: [u8; 40],
    charset_len: usize,
    has_charset: bool,
    filename: [u8; 256],
    filename_len: usize,
    has_filename: bool,
    name: [u8; 256],
    name_len: usize,
    has_name: bool,
    flowed: bool,
    delsp: bool,
}

#[derive(Clone, Copy)]
struct RawParamSlot {
    base: [u8; 32],
    base_len: u8,
    has_index: bool,
    index: u32,
    extended: bool,
    val_off: u16,
    val_len: u16,
}

fn unquote_mime_into(s: &[u8], out: &mut [u8]) -> usize {
    let mut pos = 0usize;
    if s.len() >= 2 && s[0] == b'"' && s[s.len() - 1] == b'"' {
        let inner = &s[1..s.len() - 1];
        let mut escaped = false;
        for &b in inner {
            if pos >= out.len() {
                break;
            }
            if escaped {
                out[pos] = b;
                pos += 1;
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else {
                out[pos] = b;
                pos += 1;
            }
        }
        pos
    } else {
        let n = s.len().min(out.len());
        out[..n].copy_from_slice(&s[..n]);
        n
    }
}

fn percent_decode_append(s: &[u8], out: &mut [u8], pos: &mut usize) {
    let mut i = 0usize;
    while i < s.len() && *pos < out.len() {
        if s[i] == b'%' && i + 2 < s.len() {
            if let (Some(hi), Some(lo)) = (hex_val(s[i + 1]), hex_val(s[i + 2])) {
                out[*pos] = (hi << 4) | lo;
                *pos += 1;
                i += 3;
                continue;
            }
        }
        out[*pos] = s[i];
        *pos += 1;
        i += 1;
    }
}

fn parse_media_header_bytes(raw: &[u8], default_primary: &[u8], default_sub: &[u8]) -> ParsedMedia {
    let mut out = ParsedMedia {
        primary: [0; 64],
        primary_len: 0,
        sub: [0; 64],
        sub_len: 0,
        boundary: [0; 128],
        boundary_len: 0,
        has_boundary: false,
        charset: [0; 40],
        charset_len: 0,
        has_charset: false,
        filename: [0; 256],
        filename_len: 0,
        has_filename: false,
        name: [0; 256],
        name_len: 0,
        has_name: false,
        flowed: false,
        delsp: false,
    };

    let mut stripped = [0u8; 512];
    let mut ignored_comment = [0u8; 512];
    let (s_len, _) = extract_comments_bytes(raw, &mut stripped, &mut ignored_comment);
    let s = &stripped[..s_len];

    // Split on `;` outside double quotes.
    let mut segs = [(0usize, 0usize); 24];
    let mut seg_cnt = 0usize;
    let mut start = 0usize;
    let mut in_quote = false;
    let mut escaped = false;
    for (idx, &b) in s.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if b == b'\\' && in_quote {
            escaped = true;
            continue;
        }
        if b == b'"' {
            in_quote = !in_quote;
            continue;
        }
        if b == b';' && !in_quote {
            if seg_cnt < segs.len() {
                segs[seg_cnt] = (start, idx);
                seg_cnt += 1;
            }
            start = idx + 1;
        }
    }
    if seg_cnt < segs.len() {
        segs[seg_cnt] = (start, s.len());
        seg_cnt += 1;
    }

    let head = if seg_cnt > 0 { trim_ascii(&s[segs[0].0..segs[0].1]) } else { &[] };
    if head.is_empty() {
        let p_n = default_primary.len().min(64);
        let s_n = default_sub.len().min(64);
        for k in 0..p_n {
            out.primary[k] = default_primary[k].to_ascii_lowercase();
        }
        for k in 0..s_n {
            out.sub[k] = default_sub[k].to_ascii_lowercase();
        }
        out.primary_len = p_n;
        out.sub_len = s_n;
    } else if let Some(slash) = head.iter().position(|&b| b == b'/') {
        let p = trim_ascii(&head[..slash]);
        let sb = trim_ascii(&head[slash + 1..]);
        let p_n = p.len().min(64);
        let s_n = sb.len().min(64);
        for k in 0..p_n {
            out.primary[k] = p[k].to_ascii_lowercase();
        }
        for k in 0..s_n {
            out.sub[k] = sb[k].to_ascii_lowercase();
        }
        out.primary_len = p_n;
        out.sub_len = s_n;
    } else {
        let p_n = head.len().min(64);
        for k in 0..p_n {
            out.primary[k] = head[k].to_ascii_lowercase();
        }
        out.primary_len = p_n;
    }

    let mut param_pool = [0u8; 1024];
    let mut pool_pos = 0usize;
    let mut params = [RawParamSlot {
        base: [0; 32],
        base_len: 0,
        has_index: false,
        index: 0,
        extended: false,
        val_off: 0,
        val_len: 0,
    }; 24];
    let mut param_cnt = 0usize;

    for &(a, b) in segs.iter().take(seg_cnt).skip(1) {
        let seg = &s[a..b];
        let Some(eq) = seg.iter().position(|&ch| ch == b'=') else { continue };
        let k_raw = trim_ascii(&seg[..eq]);
        if k_raw.is_empty() || param_cnt >= params.len() {
            continue;
        }
        let v_raw = trim_ascii(&seg[eq + 1..]);
        let (k_nostar, extended) = match k_raw.strip_suffix(b"*") {
            Some(p) => (p, true),
            None => (k_raw, false),
        };
        let mut base_slice = k_nostar;
        let mut has_index = false;
        let mut index = 0u32;
        if let Some(star_pos) = k_nostar.iter().rposition(|&ch| ch == b'*') {
            let b_cand = &k_nostar[..star_pos];
            let idx_cand = &k_nostar[star_pos + 1..];
            if !b_cand.is_empty() && !idx_cand.is_empty() && idx_cand.iter().all(u8::is_ascii_digit) {
                if let Ok(idx_str) = core::str::from_utf8(idx_cand) {
                    if let Ok(parsed_idx) = idx_str.parse::<u32>() {
                        base_slice = b_cand;
                        has_index = true;
                        index = parsed_idx;
                    }
                }
            }
        }
        if base_slice.is_empty() || base_slice.len() > 32 || pool_pos >= param_pool.len() {
            continue;
        }
        let val_off = pool_pos;
        let val_len = unquote_mime_into(v_raw, &mut param_pool[val_off..]);
        pool_pos += val_len;

        let mut base_low = [0u8; 32];
        for k in 0..base_slice.len() {
            base_low[k] = base_slice[k].to_ascii_lowercase();
        }
        params[param_cnt] = RawParamSlot {
            base: base_low,
            base_len: base_slice.len() as u8,
            has_index,
            index,
            extended,
            val_off: val_off as u16,
            val_len: val_len as u16,
        };
        param_cnt += 1;
    }

    // Resolve each parameter of interest under RFC 2231 rules.
    let resolve_param = |target: &[u8], out_buf: &mut [u8], preserve_raw_quotes: bool| -> Option<usize> {
        let mut idxs = [0usize; 24];
        let mut cnt = 0usize;
        let mut has_2231 = false;
        for i in 0..param_cnt {
            let p = &params[i];
            if &p.base[..p.base_len as usize] == target {
                idxs[cnt] = i;
                cnt += 1;
                if p.extended || p.has_index {
                    has_2231 = true;
                }
            }
        }
        if cnt == 0 {
            return None;
        }
        if has_2231 {
            let mut filtered = [0usize; 24];
            let mut f_cnt = 0usize;
            for &i in &idxs[..cnt] {
                if params[i].extended || params[i].has_index {
                    filtered[f_cnt] = i;
                    f_cnt += 1;
                }
            }
            idxs[..f_cnt].copy_from_slice(&filtered[..f_cnt]);
            cnt = f_cnt;
        }
        // Insertion sort by `index`.
        for a in 1..cnt {
            let key = idxs[a];
            let mut b = a;
            while b > 0 && params[idxs[b - 1]].index > params[key].index {
                idxs[b] = idxs[b - 1];
                b -= 1;
            }
            idxs[b] = key;
        }

        let any_ext = idxs[..cnt].iter().any(|&i| params[i].extended);
        if any_ext {
            let mut cs = [0u8; 40];
            cs[..5].copy_from_slice(b"utf-8");
            let mut cs_len = 5usize;
            let mut pct_bytes = [0u8; 512];
            let mut pct_pos = 0usize;
            for (ord, &i) in idxs[..cnt].iter().enumerate() {
                let p = &params[i];
                let mut slice = &param_pool[p.val_off as usize..p.val_off as usize + p.val_len as usize];
                if ord == 0 && p.extended {
                    if let Some(q1) = slice.iter().position(|&b| b == b'\'') {
                        if let Some(q2_rel) = slice[q1 + 1..].iter().position(|&b| b == b'\'') {
                            let c_raw = trim_ascii(&slice[..q1]);
                            if !c_raw.is_empty() {
                                cs_len = c_raw.len().min(40);
                                for k in 0..cs_len {
                                    cs[k] = c_raw[k].to_ascii_lowercase();
                                }
                            }
                            slice = &slice[q1 + 1 + q2_rel + 1..];
                        }
                    }
                }
                if p.extended {
                    percent_decode_append(slice, &mut pct_bytes, &mut pct_pos);
                } else {
                    push_bytes(&mut pct_bytes, &mut pct_pos, slice);
                }
            }
            let mut utf8_tmp = [0u8; 512];
            let u_n = decode_charset_into(&pct_bytes[..pct_pos], &cs[..cs_len], &mut utf8_tmp);
            Some(sanitize_inline_lossy_into(&utf8_tmp[..u_n], out_buf))
        } else {
            let mut joined = [0u8; 512];
            let mut j_pos = 0usize;
            for &i in &idxs[..cnt] {
                let p = &params[i];
                let slice = &param_pool[p.val_off as usize..p.val_off as usize + p.val_len as usize];
                push_bytes(&mut joined, &mut j_pos, slice);
            }
            if preserve_raw_quotes {
                let n = j_pos.min(out_buf.len());
                out_buf[..n].copy_from_slice(&joined[..n]);
                Some(n)
            } else {
                Some(decode_rfc2047_into(&joined[..j_pos], out_buf))
            }
        }
    };

    if let Some(n) = resolve_param(b"boundary", &mut out.boundary, true) {
        out.boundary_len = n;
        out.has_boundary = n > 0;
    }
    if let Some(n) = resolve_param(b"charset", &mut out.charset, false) {
        for b in &mut out.charset[..n] {
            *b = b.to_ascii_lowercase();
        }
        out.charset_len = n;
        out.has_charset = n > 0;
    }
    if let Some(n) = resolve_param(b"filename", &mut out.filename, false) {
        out.filename_len = n;
        out.has_filename = true;
    }
    if let Some(n) = resolve_param(b"name", &mut out.name, false) {
        out.name_len = n;
        out.has_name = true;
    }
    let mut fmt_buf = [0u8; 32];
    if let Some(n) = resolve_param(b"format", &mut fmt_buf, false) {
        out.flowed = fmt_buf[..n].eq_ignore_ascii_case(b"flowed");
    }
    let mut delsp_buf = [0u8; 16];
    if let Some(n) = resolve_param(b"delsp", &mut delsp_buf, false) {
        out.delsp = delsp_buf[..n].eq_ignore_ascii_case(b"yes");
    }
    out
}

pub fn sanitize_filename_into(raw: &[u8], out: &mut [u8; 128]) -> usize {
    let mut dec = [0u8; 256];
    let dec_n = decode_rfc2047_into(raw, &mut dec);
    let dec_str = core::str::from_utf8(&dec[..dec_n]).unwrap_or("");
    let basename = dec_str
        .rsplit(|c| c == '/' || c == '\\' || c == ':')
        .next()
        .unwrap_or("");
    let mut tmp = [0u8; 128];
    let mut pos = 0usize;
    for ch in basename.chars() {
        if pos + ch.len_utf8() > 120 {
            break;
        }
        match ch {
            '/' | '\\' | ':' | '\0' | '<' | '>' | '"' | '|' | '?' | '*' => {
                let _ = push_char_utf8(&mut tmp, &mut pos, '_');
            }
            c if (c as u32) < 0x20 || ((0x7F..=0x9F).contains(&(c as u32))) => {}
            c => {
                let _ = push_char_utf8(&mut tmp, &mut pos, c);
            }
        }
    }
    let s = core::str::from_utf8(&tmp[..pos]).unwrap_or("");
    let trimmed = s.trim().trim_start_matches('.').trim();
    if trimmed.is_empty() {
        let def = b"attachment.bin";
        out[..def.len()].copy_from_slice(def);
        def.len()
    } else {
        let bytes = trimmed.as_bytes();
        let n = bytes.len().min(out.len());
        out[..n].copy_from_slice(&bytes[..n]);
        n
    }
}

/// RFC 3676 §4 `text/plain; format=flowed` decoder into `out`.
pub fn decode_flowed_into(input: &str, delsp: bool, work: &mut [u8], out: &mut [u8]) -> usize {
    if input.is_empty() {
        return 0;
    }
    let has_trailing_nl = input.ends_with('\n');
    let trimmed_input = if has_trailing_nl {
        let s = &input[..input.len() - 1];
        s.strip_suffix('\r').unwrap_or(s)
    } else {
        input
    };
    let mut w_pos = 0usize;
    let mut open_flow = false;
    let mut prev_quotes = 0usize;

    for raw_line in trimmed_input.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let quotes = line.bytes().take_while(|&b| b == b'>').count();
        let after_quotes = &line[quotes..];
        let unstuffed = after_quotes.strip_prefix(' ').unwrap_or(after_quotes);

        let is_sig_sep = unstuffed == "-- ";
        let is_flowed = !is_sig_sep && !unstuffed.is_empty() && unstuffed.ends_with(' ');
        let content = if is_flowed && delsp {
            &unstuffed[..unstuffed.len() - 1]
        } else {
            unstuffed
        };

        if open_flow && quotes == prev_quotes && !is_sig_sep {
            push_bytes(work, &mut w_pos, content.as_bytes());
        } else {
            if open_flow {
                push_bytes(work, &mut w_pos, b"\n");
            }
            for _ in 0..quotes {
                push_bytes(work, &mut w_pos, b">");
            }
            if quotes > 0 && !content.is_empty() {
                push_bytes(work, &mut w_pos, b" ");
            }
            push_bytes(work, &mut w_pos, content.as_bytes());
        }

        if is_flowed {
            open_flow = true;
            prev_quotes = quotes;
        } else {
            push_bytes(work, &mut w_pos, b"\n");
            open_flow = false;
            prev_quotes = 0;
        }
    }
    if !has_trailing_nl && w_pos > 0 && work[w_pos - 1] == b'\n' {
        w_pos -= 1;
    }
    sanitize_text_lossy_into(&work[..w_pos], out)
}

/// Splits `body[body_off..body_end]` on `--boundary` lines, returning up to 64 `(start, end)` sub-ranges.
fn split_multipart_ranges(
    buf: &[u8],
    body_off: usize,
    body_end: usize,
    boundary: &[u8],
    parts_out: &mut [(usize, usize); MIME_PARTS_MAX],
) -> usize {
    let mut delim = [0u8; 132];
    let b_len = boundary.len().min(128);
    delim[0] = b'-';
    delim[1] = b'-';
    delim[2..2 + b_len].copy_from_slice(&boundary[..b_len]);
    let delim_slice = &delim[..2 + b_len];

    let body = &buf[body_off..body_end];
    let mut hits = [(0usize, 0usize, false); MIME_PARTS_MAX + 2];
    let mut hit_cnt = 0usize;
    let mut line_start = 0usize;

    while line_start <= body.len() && hit_cnt < hits.len() {
        let rel_nl = body[line_start..].iter().position(|&b| b == b'\n');
        let (line_end, next_start) = match rel_nl {
            Some(r) => (line_start + r, line_start + r + 1),
            None => (body.len(), body.len() + 1),
        };
        let mut line = &body[line_start..line_end];
        if let Some(stripped) = line.strip_suffix(b"\r") {
            line = stripped;
        }
        if line.starts_with(delim_slice) {
            let mut after = &line[delim_slice.len()..];
            while let Some((&last, rest)) = after.split_last() {
                if last == b' ' || last == b'\t' {
                    after = rest;
                } else {
                    break;
                }
            }
            if after.is_empty() {
                hits[hit_cnt] = (line_start, next_start.min(body.len()), false);
                hit_cnt += 1;
            } else if after == b"--" {
                hits[hit_cnt] = (line_start, next_start.min(body.len()), true);
                hit_cnt += 1;
                break;
            }
        }
        if rel_nl.is_none() {
            break;
        }
        line_start = next_start;
    }

    let mut out_cnt = 0usize;
    for i in 0..hit_cnt {
        let (_, part_start, is_close) = hits[i];
        if is_close || out_cnt >= MIME_PARTS_MAX {
            break;
        }
        let part_end = if i + 1 < hit_cnt {
            let mut end = hits[i + 1].0;
            if end >= 2 && &body[end - 2..end] == b"\r\n" {
                end -= 2;
            } else if end >= 1 && body[end - 1] == b'\n' {
                end -= 1;
            }
            end
        } else {
            body.len()
        };
        if part_start <= part_end && part_end <= body.len() {
            parts_out[out_cnt] = (body_off + part_start, body_off + part_end);
            out_cnt += 1;
        }
    }
    out_cnt
}

fn reset_mime_envelope(env: &mut parse::MimeEnvelope) {
    env.from = List::default();
    env.to = List::default();
    env.cc = List::default();
    env.reply_to = List::default();
    env.subject = Text::default();
    env.date = Text::default();
    env.message_id = Text::default();
    env.in_reply_to = Text::default();
    env.references = List::default();
    env.parts = 0;
}

fn reset_imap_event(ev: &mut parse::ImapEvent) {
    ev.kind = parse::ImapKind::NeedMore;
    ev.tag = Text::default();
    ev.status = parse::ImapStatus::Ok;
    ev.has_code = false;
    ev.code = Text::default();
    ev.text = Text::default();
    ev.has_delimiter = false;
    ev.delimiter = Text::default();
    ev.mailbox = Text::default();
    ev.items = List::default();
    ev.seq = 0;
    ev.has_uid = false;
    ev.uid = 0;
    ev.has_messages = false;
    ev.messages = 0;
    ev.has_unseen = false;
    ev.unseen = 0;
    ev.has_uidnext = false;
    ev.uidnext = 0;
    ev.has_uidvalidity = false;
    ev.uidvalidity = 0;
    ev.has_rfc822_size = false;
    ev.rfc822_size = 0;
    ev.has_body = false;
    ev.body_len = 0;
    ev.search_total = 0;
    ev.search_uids = List::default();
    ev.has_envelope = false;
    ev.env_date = Text::default();
    ev.env_subject = Text::default();
    ev.env_from = List::default();
    ev.env_sender = List::default();
    ev.env_reply_to = List::default();
    ev.env_to = List::default();
    ev.env_cc = List::default();
    ev.env_bcc = List::default();
    ev.env_in_reply_to = Text::default();
    ev.env_message_id = Text::default();
}

impl MailSessionState {
    // =========================================================================
    // MIME session methods (`parse.wit` 5.3.0)
    // =========================================================================

    pub fn mime_reset(&mut self) {
        self.mime_ready = false;
        self.mime_raw_len = 0;
        self.mime_nested_len = 0;
        self.mime_part_count = 0;
        self.mime_parts_visited = 0;
        self.mime_cached_part = u16::MAX;
        self.mime_decoded_len = 0;
        reset_mime_envelope(&mut self.mime_env_cache);
    }

    pub fn mime_load(&mut self, clear: bool, more: bool, chunk: &[u8]) -> Result<u32, ()> {
        if clear {
            self.mime_reset();
        }
        if self.mime_ready {
            // Loading after finish without `clear = true` is a protocol violation.
            return Err(());
        }
        let next_len = self.mime_raw_len.checked_add(chunk.len()).ok_or(())?;
        if next_len > MIME_RAW_MAX {
            self.mime_reset();
            return Err(());
        }
        self.mime_raw[self.mime_raw_len..next_len].copy_from_slice(chunk);
        self.mime_raw_len = next_len;
        if more {
            return Ok(0);
        }
        self.parse_loaded_mime()?;
        self.mime_ready = true;
        Ok(self.mime_part_count as u32)
    }

    fn parse_loaded_mime(&mut self) -> Result<(), ()> {
        self.mime_nested_len = 0;
        self.mime_part_count = 0;
        self.mime_parts_visited = 0;
        self.mime_cached_part = u16::MAX;
        self.mime_decoded_len = 0;

        let raw_len = self.mime_raw_len;
        let (hdr_cnt, body_start) = unfold_headers_into(
            &self.mime_raw[..raw_len],
            &mut self.mime_hdr_pool[0],
            &mut self.mime_hdr_spans[0],
        );
        self.mime_hdr_counts[0] = hdr_cnt;

        // Populate top-level RFC 5322 envelope headers directly in `.bss`.
        reset_mime_envelope(&mut self.mime_env_cache);
        let join_headers = |pool: &[u8; MIME_LEVEL_HDR_BYTES], spans: &[HdrSpan], target: &[u8], dst: &mut [u8; 2048]| -> usize {
            let mut pos = 0usize;
            for sp in spans {
                let n = &pool[sp.name_off as usize..sp.name_off as usize + sp.name_len as usize];
                if n.eq_ignore_ascii_case(target) {
                    if pos > 0 {
                        push_bytes(dst, &mut pos, b", ");
                    }
                    let v = &pool[sp.val_off as usize..sp.val_off as usize + sp.val_len as usize];
                    push_bytes(dst, &mut pos, v);
                }
            }
            pos
        };

        {
            let spans0 = &self.mime_hdr_spans[0][..hdr_cnt];
            let pool0 = &self.mime_hdr_pool[0];
            let env = &mut self.mime_env_cache;
            let mut joined = [0u8; 2048];
            let n = join_headers(pool0, spans0, b"from", &mut joined);
            parse_address_list_into(&joined[..n], &mut env.from);
            let n = join_headers(pool0, spans0, b"to", &mut joined);
            parse_address_list_into(&joined[..n], &mut env.to);
            let n = join_headers(pool0, spans0, b"cc", &mut joined);
            parse_address_list_into(&joined[..n], &mut env.cc);
            let n = join_headers(pool0, spans0, b"reply-to", &mut joined);
            parse_address_list_into(&joined[..n], &mut env.reply_to);

            if let Some(subj) = find_header(pool0, spans0, b"subject") {
                env.subject = text_rfc2047(subj);
            }
            if let Some(dt) = find_header(pool0, spans0, b"date") {
                env.date = text_inline(dt);
            }
            if let Some(mid) = find_header(pool0, spans0, b"message-id") {
                env.message_id = text_inline(mid);
            }
            if let Some(irt) = find_header(pool0, spans0, b"in-reply-to") {
                env.in_reply_to = text_inline(irt);
            }
            if let Some(refs) = find_header(pool0, spans0, b"references") {
                extract_msg_ids_into(refs, &mut env.references);
            }
        }

        // Walk MIME part tree starting at depth 0 (headers already unfolded in level 0).
        self.walk_mime_level(0, false, body_start, raw_len, false);

        // Precompute each leaf part's exact `decoded_len`.
        for idx in 0..self.mime_part_count {
            let len = self.decode_part_to_cache(idx)?;
            self.mime_parts[idx as usize].decoded_len = len as u32;
        }
        self.mime_env_cache.parts = self.mime_part_count;
        Ok(())
    }

    fn walk_mime_level(
        &mut self,
        depth: usize,
        in_nested_scratch: bool,
        body_off: usize,
        body_end: usize,
        default_message_rfc822: bool,
    ) {
        if self.mime_parts_visited >= MIME_PARTS_MAX || depth > MIME_DEPTH_MAX {
            return;
        }
        self.mime_parts_visited += 1;

        let hdr_cnt = self.mime_hdr_counts[depth];
        let (def_p, def_s): (&[u8], &[u8]) = if default_message_rfc822 {
            (b"message", b"rfc822")
        } else {
            (b"text", b"plain")
        };

        let ct = match find_header(&self.mime_hdr_pool[depth], &self.mime_hdr_spans[depth][..hdr_cnt], b"content-type")
        {
            Some(v) => parse_media_header_bytes(v, def_p, def_s),
            None => parse_media_header_bytes(b"", def_p, def_s),
        };
        let cd_opt = find_header(
            &self.mime_hdr_pool[depth],
            &self.mime_hdr_spans[depth][..hdr_cnt],
            b"content-disposition",
        )
        .map(|v| parse_media_header_bytes(v, b"inline", b""));
        let cte = match find_header(
            &self.mime_hdr_pool[depth],
            &self.mime_hdr_spans[depth][..hdr_cnt],
            b"content-transfer-encoding",
        ) {
            Some(v) => {
                let t = trim_ascii(v);
                if t.eq_ignore_ascii_case(b"base64") {
                    CTE_BASE64
                } else if t.eq_ignore_ascii_case(b"quoted-printable") {
                    CTE_QP
                } else {
                    CTE_IDENTITY
                }
            }
            None => CTE_IDENTITY,
        };
        let mut cid_buf = [0u8; 128];
        let mut cid_len = 0usize;
        if let Some(v) = find_header(&self.mime_hdr_pool[depth], &self.mime_hdr_spans[depth][..hdr_cnt], b"content-id")
        {
            let mut t = trim_ascii(v);
            if let Some(s) = t.strip_prefix(b"<") {
                t = s;
            }
            if let Some(s) = t.strip_suffix(b">") {
                t = s;
            }
            cid_len = sanitize_inline_lossy_into(t, &mut cid_buf);
        }

        let primary = &ct.primary[..ct.primary_len];
        let sub = &ct.sub[..ct.sub_len];

        if primary == b"multipart" {
            if ct.has_boundary && depth < MIME_DEPTH_MAX {
                let child_is_digest = sub == b"digest";
                let mut child_ranges = [(0usize, 0usize); MIME_PARTS_MAX];
                let child_cnt = if in_nested_scratch {
                    split_multipart_ranges(
                        &self.mime_nested,
                        body_off,
                        body_end,
                        &ct.boundary[..ct.boundary_len],
                        &mut child_ranges,
                    )
                } else {
                    split_multipart_ranges(
                        &self.mime_raw,
                        body_off,
                        body_end,
                        &ct.boundary[..ct.boundary_len],
                        &mut child_ranges,
                    )
                };
                for &(c_start, c_end) in &child_ranges[..child_cnt] {
                    if self.mime_parts_visited >= MIME_PARTS_MAX {
                        break;
                    }
                    let (c_hdrs, rel_body) = if in_nested_scratch {
                        unfold_headers_into(
                            &self.mime_nested[c_start..c_end],
                            &mut self.mime_hdr_pool[depth + 1],
                            &mut self.mime_hdr_spans[depth + 1],
                        )
                    } else {
                        unfold_headers_into(
                            &self.mime_raw[c_start..c_end],
                            &mut self.mime_hdr_pool[depth + 1],
                            &mut self.mime_hdr_spans[depth + 1],
                        )
                    };
                    self.mime_hdr_counts[depth + 1] = c_hdrs;
                    self.walk_mime_level(
                        depth + 1,
                        in_nested_scratch,
                        c_start + rel_body,
                        c_end,
                        child_is_digest,
                    );
                }
                return;
            }
            // Malformed multipart without boundary: salvage readable text if non-empty.
            let slice = if in_nested_scratch {
                &self.mime_nested[body_off..body_end]
            } else {
                &self.mime_raw[body_off..body_end]
            };
            if !trim_ascii(slice).is_empty() {
                self.push_leaf_part(
                    0,
                    CTE_IDENTITY,
                    false,
                    false,
                    in_nested_scratch,
                    body_off,
                    body_end - body_off,
                    b"text/plain",
                    b"utf-8",
                    b"inline",
                    b"",
                    b"",
                );
            }
            return;
        }

        let explicit_attachment = cd_opt
            .as_ref()
            .is_some_and(|d| &d.primary[..d.primary_len] == b"attachment");
        let disp_bytes: &[u8] = match cd_opt.as_ref() {
            Some(d) if d.primary_len > 0 => &d.primary[..d.primary_len],
            _ => b"inline",
        };
        let has_raw_filename = cd_opt.as_ref().is_some_and(|d| d.has_filename) || ct.has_name;

        if primary == b"message" && sub == b"rfc822" && !explicit_attachment && depth < MIME_DEPTH_MAX {
            if cte == CTE_IDENTITY {
                let (c_hdrs, rel_body) = if in_nested_scratch {
                    unfold_headers_into(
                        &self.mime_nested[body_off..body_end],
                        &mut self.mime_hdr_pool[depth + 1],
                        &mut self.mime_hdr_spans[depth + 1],
                    )
                } else {
                    unfold_headers_into(
                        &self.mime_raw[body_off..body_end],
                        &mut self.mime_hdr_pool[depth + 1],
                        &mut self.mime_hdr_spans[depth + 1],
                    )
                };
                self.mime_hdr_counts[depth + 1] = c_hdrs;
                self.walk_mime_level(depth + 1, in_nested_scratch, body_off + rel_body, body_end, false);
                return;
            } else if !in_nested_scratch {
                let src = &self.mime_raw[body_off..body_end];
                let n_start = self.mime_nested_len;
                let room = MIME_NESTED_SCRATCH_MAX.saturating_sub(n_start);
                if room > 64 {
                    let dec_n = if cte == CTE_BASE64 {
                        base64_decode_tolerant_into(src, &mut self.mime_nested[n_start..])
                    } else {
                        qp_decode_into(src, false, &mut self.mime_nested[n_start..])
                    };
                    let n_end = n_start + dec_n;
                    self.mime_nested_len = n_end;
                    let (c_hdrs, rel_body) = unfold_headers_into(
                        &self.mime_nested[n_start..n_end],
                        &mut self.mime_hdr_pool[depth + 1],
                        &mut self.mime_hdr_spans[depth + 1],
                    );
                    self.mime_hdr_counts[depth + 1] = c_hdrs;
                    self.walk_mime_level(depth + 1, true, n_start + rel_body, n_end, false);
                    return;
                }
            }
        }

        let mut full_mt = [0u8; 128];
        let mut mt_pos = 0usize;
        push_bytes(&mut full_mt, &mut mt_pos, primary);
        if !sub.is_empty() {
            push_bytes(&mut full_mt, &mut mt_pos, b"/");
            push_bytes(&mut full_mt, &mut mt_pos, sub);
        }
        let cs_bytes: &[u8] = if ct.has_charset {
            &ct.charset[..ct.charset_len]
        } else {
            b"utf-8"
        };

        if !explicit_attachment && !has_raw_filename && primary == b"text" && sub == b"plain" {
            self.push_leaf_part(
                0,
                cte,
                ct.flowed,
                ct.delsp,
                in_nested_scratch,
                body_off,
                body_end - body_off,
                &full_mt[..mt_pos],
                cs_bytes,
                disp_bytes,
                b"",
                &cid_buf[..cid_len],
            );
            return;
        }

        if !explicit_attachment && !has_raw_filename && primary == b"text" && sub == b"html" {
            self.push_leaf_part(
                1,
                cte,
                false,
                false,
                in_nested_scratch,
                body_off,
                body_end - body_off,
                &full_mt[..mt_pos],
                cs_bytes,
                disp_bytes,
                b"",
                &cid_buf[..cid_len],
            );
            return;
        }

        let raw_fname: &[u8] = if let Some(ref d) = cd_opt {
            if d.has_filename {
                &d.filename[..d.filename_len]
            } else if ct.has_name {
                &ct.name[..ct.name_len]
            } else {
                b"attachment.bin"
            }
        } else if ct.has_name {
            &ct.name[..ct.name_len]
        } else {
            b"attachment.bin"
        };
        let mut safe_fname = [0u8; 128];
        let safe_fname_len = sanitize_filename_into(raw_fname, &mut safe_fname);

        self.push_leaf_part(
            2,
            cte,
            false,
            false,
            in_nested_scratch,
            body_off,
            body_end - body_off,
            &full_mt[..mt_pos],
            cs_bytes,
            disp_bytes,
            &safe_fname[..safe_fname_len],
            &cid_buf[..cid_len],
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_leaf_part(
        &mut self,
        kind: u8,
        cte: u8,
        flowed: bool,
        delsp: bool,
        in_nested_scratch: bool,
        body_off: usize,
        body_len: usize,
        media_type: &[u8],
        charset: &[u8],
        disposition: &[u8],
        filename: &[u8],
        content_id: &[u8],
    ) {
        if (self.mime_part_count as usize) >= MIME_PARTS_MAX {
            return;
        }
        let slot = &mut self.mime_parts[self.mime_part_count as usize];
        slot.kind = kind;
        slot.cte = cte;
        slot.flowed = flowed;
        slot.delsp = delsp;
        slot.in_nested_scratch = in_nested_scratch;
        slot.body_off = body_off as u32;
        slot.body_len = body_len as u32;
        slot.decoded_len = 0;

        let mt_n = media_type.len().min(128);
        slot.media_type[..mt_n].copy_from_slice(&media_type[..mt_n]);
        slot.media_type_len = mt_n as u8;

        let cs_n = charset.len().min(40);
        slot.charset[..cs_n].copy_from_slice(&charset[..cs_n]);
        slot.charset_len = cs_n as u8;

        let dp_n = disposition.len().min(32);
        slot.disposition[..dp_n].copy_from_slice(&disposition[..dp_n]);
        slot.disposition_len = dp_n as u8;

        let fn_n = filename.len().min(128);
        slot.filename[..fn_n].copy_from_slice(&filename[..fn_n]);
        slot.filename_len = fn_n as u8;

        let cid_n = content_id.len().min(128);
        slot.content_id[..cid_n].copy_from_slice(&content_id[..cid_n]);
        slot.content_id_len = cid_n as u8;

        self.mime_part_count += 1;
    }

    fn decode_part_to_cache(&mut self, part_idx: u16) -> Result<usize, ()> {
        if part_idx >= self.mime_part_count {
            return Err(());
        }
        if self.mime_cached_part == part_idx {
            return Ok(self.mime_decoded_len);
        }
        let p = self.mime_parts[part_idx as usize];
        let off = p.body_off as usize;
        let end = off + p.body_len as usize;
        let raw_slice = if p.in_nested_scratch {
            &self.mime_nested[off..end]
        } else {
            &self.mime_raw[off..end]
        };

        if p.kind == 2 {
            // Binary attachment: decode transfer-encoding directly into `mime_decoded`.
            let n = match p.cte {
                CTE_BASE64 => base64_decode_tolerant_into(raw_slice, &mut self.mime_decoded),
                CTE_QP => qp_decode_into(raw_slice, false, &mut self.mime_decoded),
                _ => {
                    let cap = raw_slice.len().min(self.mime_decoded.len());
                    self.mime_decoded[..cap].copy_from_slice(&raw_slice[..cap]);
                    cap
                }
            };
            self.mime_cached_part = part_idx;
            self.mime_decoded_len = n;
            return Ok(n);
        }

        // Text part (`text/plain` or `text/html`): decode CTE into `mime_work`, then charset -> UTF-8.
        let cte_n = match p.cte {
            CTE_BASE64 => base64_decode_tolerant_into(raw_slice, &mut self.mime_work),
            CTE_QP => qp_decode_into(raw_slice, false, &mut self.mime_work),
            _ => {
                let cap = raw_slice.len().min(self.mime_work.len());
                self.mime_work[..cap].copy_from_slice(&raw_slice[..cap]);
                cap
            }
        };
        let cs = &p.charset[..p.charset_len as usize];

        if p.kind == 1 {
            // `text/html`: convert charset -> UTF-8 directly into `mime_decoded` (ready for `html-load`).
            let utf8_n = decode_charset_into(&self.mime_work[..cte_n], cs, &mut self.mime_decoded);
            self.mime_cached_part = part_idx;
            self.mime_decoded_len = utf8_n;
            return Ok(utf8_n);
        }

        // `text/plain`: charset -> UTF-8, then RFC 3676 `format=flowed` (if flowed) + `sanitize_text`.
        if p.flowed {
            let utf8_n = decode_charset_into(&self.mime_work[..cte_n], cs, &mut self.mime_decoded);
            // Copy UTF-8 into `mime_work` temporarily or run flowed from a temp view?
            // Notice `decode_flowed_into` writes intermediate flowed bytes to `work` and final sanitized text to `out`!
            // If we put UTF-8 in the second half or copy: wait — `mime_decoded` holds `utf8_n`, let's copy `utf8_n` to
            // `mime_work` only if we need, OR decode CTE into `mime_decoded`, charset into `mime_work`, and flowed!
            // Even cleaner: decode CTE into `mime_decoded[..cte_n]`, charset into `mime_work[..u_n]`? No, let's do:
            // 1. CTE is already in `mime_work[..cte_n]`, UTF-8 is now in `mime_decoded[..utf8_n]`.
            // 2. `decode_flowed_into` reads `&str` from `mime_decoded[..utf8_n]`, writes intermediate into `mime_work`,
            //    and then we `sanitize_text_lossy_into(&mime_work[..w_pos], &mut mime_decoded)`!
            let flowed_len = {
                let input_str = core::str::from_utf8(&self.mime_decoded[..utf8_n]).unwrap_or("");
                flowed_stage_only(input_str, p.delsp, &mut self.mime_work)
            };
            let final_n = sanitize_text_lossy_into(&self.mime_work[..flowed_len], &mut self.mime_decoded);
            self.mime_cached_part = part_idx;
            self.mime_decoded_len = final_n;
            Ok(final_n)
        } else {
            // Decode charset into `mime_decoded`, copy to `mime_work`, then `sanitize_text_lossy_into` into `mime_decoded`.
            let utf8_n = decode_charset_into(&self.mime_work[..cte_n], cs, &mut self.mime_decoded);
            self.mime_work[..utf8_n].copy_from_slice(&self.mime_decoded[..utf8_n]);
            let final_n = sanitize_text_lossy_into(&self.mime_work[..utf8_n], &mut self.mime_decoded);
            self.mime_cached_part = part_idx;
            self.mime_decoded_len = final_n;
            Ok(final_n)
        }
    }

    pub fn fill_mime_envelope(&self, out: &mut parse::MimeEnvelope) -> Result<(), ()> {
        if !self.mime_ready {
            return Err(());
        }
        *out = self.mime_env_cache;
        Ok(())
    }

    pub fn fill_mime_parts(&self, start: u16, out: &mut parse::MimePartPage) -> Result<(), ()> {
        if !self.mime_ready {
            return Err(());
        }
        *out = parse::MimePartPage::default();
        out.parts = self.mime_part_count;
        let from = (start as usize).min(self.mime_part_count as usize);
        let end = (from + 4).min(self.mime_part_count as usize);
        for idx in from..end {
            let p = &self.mime_parts[idx];
            let kind = match p.kind {
                0 => parse::MimePartKind::TextPlain,
                1 => parse::MimePartKind::TextHtml,
                _ => parse::MimePartKind::Attachment,
            };
            let mt_s = core::str::from_utf8(&p.media_type[..p.media_type_len as usize]).unwrap_or("");
            let cs_s = core::str::from_utf8(&p.charset[..p.charset_len as usize]).unwrap_or("");
            let dp_s = core::str::from_utf8(&p.disposition[..p.disposition_len as usize]).unwrap_or("");
            let fn_s = core::str::from_utf8(&p.filename[..p.filename_len as usize]).unwrap_or("");
            let cid_s = core::str::from_utf8(&p.content_id[..p.content_id_len as usize]).unwrap_or("");
            let _ = out.page.push(parse::MimePart {
                kind,
                flowed: p.flowed,
                delsp: p.delsp,
                media_type: Text::new(utf8_truncate(mt_s, 96)).unwrap_or_default(),
                charset: Text::new(utf8_truncate(cs_s, 32)).unwrap_or_default(),
                disposition: Text::new(utf8_truncate(dp_s, 24)).unwrap_or_default(),
                filename: Text::new(utf8_truncate(fn_s, 128)).unwrap_or_default(),
                content_id: Text::new(utf8_truncate(cid_s, 96)).unwrap_or_default(),
                decoded_len: p.decoded_len,
            });
        }
        Ok(())
    }

    pub fn mime_part_chunk(&mut self, part: u16, offset: u32) -> Result<&[u8], ()> {
        if !self.mime_ready {
            return Err(());
        }
        let total = self.decode_part_to_cache(part)?;
        let off = offset as usize;
        if off > total {
            return Err(());
        }
        let end = (off + PART_CHUNK_MAX).min(total);
        Ok(&self.mime_decoded[off..end])
    }

    // =========================================================================
    // IMAP4rev2 session methods (`parse.wit` 5.3.0)
    // =========================================================================

    pub fn imap_reset(&mut self) {
        self.imap_len = 0;
        self.imap_seg_start = 0;
        self.imap_scan_pos = 0;
        self.imap_has_body = false;
        self.imap_body_len = 0;
        self.imap_search_count = 0;
    }

    pub fn imap_feed(&mut self, clear: bool, chunk: &[u8]) -> Result<u32, ()> {
        if clear {
            self.imap_reset();
        }
        let next_len = self.imap_len.checked_add(chunk.len()).ok_or(())?;
        if next_len > IMAP_BUF_MAX {
            self.imap_reset();
            return Err(());
        }
        self.imap_buf[self.imap_len..next_len].copy_from_slice(chunk);
        self.imap_len = next_len;
        Ok(self.imap_len as u32)
    }

    pub fn imap_next(&mut self, out: &mut parse::ImapEvent) -> Result<(), ()> {
        reset_imap_event(out);
        loop {
            if self.imap_scan_pos >= self.imap_len {
                out.kind = parse::ImapKind::NeedMore;
                return Ok(());
            }
            let Some(rel_nl) = self.imap_buf[self.imap_scan_pos..self.imap_len]
                .iter()
                .position(|&b| b == b'\n')
            else {
                self.imap_scan_pos = self.imap_len;
                out.kind = parse::ImapKind::NeedMore;
                return Ok(());
            };
            let nl_idx = self.imap_scan_pos + rel_nl;
            let raw_seg = &self.imap_buf[self.imap_seg_start..nl_idx];
            let seg = raw_seg.strip_suffix(b"\r").unwrap_or(raw_seg);

            if is_structured_untagged(&self.imap_buf[..self.imap_len]) {
                if let Some(lit_len) = trailing_literal_count(seg)? {
                    let after_lit = (nl_idx + 1)
                        .checked_add(lit_len)
                        .filter(|&n| n <= IMAP_BUF_MAX)
                        .ok_or(())?;
                    self.imap_seg_start = after_lit;
                    self.imap_scan_pos = after_lit;
                    continue;
                }
            }

            let frame_end = nl_idx + 1;
            self.imap_has_body = false;
            self.imap_body_len = 0;
            self.imap_search_count = 0;

            let parse_res = parse_imap_frame_into(
                &self.imap_buf[..frame_end],
                &mut self.imap_has_body,
                &mut self.imap_body,
                &mut self.imap_body_len,
                &mut self.imap_search_uids,
                &mut self.imap_search_count,
                &mut self.imap_str_scratch,
                out,
            );
            // Drain consumed frame regardless of syntax error so the stream does not wedge.
            let rem = self.imap_len - frame_end;
            if rem > 0 {
                self.imap_buf.copy_within(frame_end..self.imap_len, 0);
            }
            self.imap_len = rem;
            self.imap_seg_start = 0;
            self.imap_scan_pos = 0;
            return parse_res;
        }
    }

    pub fn imap_body_chunk(&self, offset: u32) -> Result<&[u8], ()> {
        if !self.imap_has_body {
            return Err(());
        }
        let off = offset as usize;
        if off > self.imap_body_len {
            return Err(());
        }
        let end = (off + PART_CHUNK_MAX).min(self.imap_body_len);
        Ok(&self.imap_body[off..end])
    }

    pub fn fill_imap_search_page(&self, start: u16, out: &mut parse::ImapUidPage) {
        *out = parse::ImapUidPage::default();
        out.total = self.imap_search_count as u16;
        let from = (start as usize).min(self.imap_search_count);
        let end = (from + 128).min(self.imap_search_count);
        for &uid in &self.imap_search_uids[from..end] {
            let _ = out.uids.push(uid);
        }
    }
}

fn flowed_stage_only(input: &str, delsp: bool, work: &mut [u8]) -> usize {
    if input.is_empty() {
        return 0;
    }
    let has_trailing_nl = input.ends_with('\n');
    let trimmed_input = if has_trailing_nl {
        let s = &input[..input.len() - 1];
        s.strip_suffix('\r').unwrap_or(s)
    } else {
        input
    };
    let mut w_pos = 0usize;
    let mut open_flow = false;
    let mut prev_quotes = 0usize;

    for raw_line in trimmed_input.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let quotes = line.bytes().take_while(|&b| b == b'>').count();
        let after_quotes = &line[quotes..];
        let unstuffed = after_quotes.strip_prefix(' ').unwrap_or(after_quotes);

        let is_sig_sep = unstuffed == "-- ";
        let is_flowed = !is_sig_sep && !unstuffed.is_empty() && unstuffed.ends_with(' ');
        let content = if is_flowed && delsp {
            &unstuffed[..unstuffed.len() - 1]
        } else {
            unstuffed
        };

        if open_flow && quotes == prev_quotes && !is_sig_sep {
            push_bytes(work, &mut w_pos, content.as_bytes());
        } else {
            if open_flow {
                push_bytes(work, &mut w_pos, b"\n");
            }
            for _ in 0..quotes {
                push_bytes(work, &mut w_pos, b">");
            }
            if quotes > 0 && !content.is_empty() {
                push_bytes(work, &mut w_pos, b" ");
            }
            push_bytes(work, &mut w_pos, content.as_bytes());
        }

        if is_flowed {
            open_flow = true;
            prev_quotes = quotes;
        } else {
            push_bytes(work, &mut w_pos, b"\n");
            open_flow = false;
            prev_quotes = 0;
        }
    }
    if !has_trailing_nl && w_pos > 0 && work[w_pos - 1] == b'\n' {
        w_pos -= 1;
    }
    w_pos
}

// ============================================================================
// Zero-`alloc` IMAP4rev2 Frame Parser
// ============================================================================

fn is_structured_untagged(buf: &[u8]) -> bool {
    let Some(rest) = buf.strip_prefix(b"* ") else {
        return false;
    };
    let end = rest
        .iter()
        .position(|&b| matches!(b, b' ' | b'\r' | b'\n'))
        .unwrap_or(rest.len());
    let first = &rest[..end];
    !(first.eq_ignore_ascii_case(b"OK")
        || first.eq_ignore_ascii_case(b"NO")
        || first.eq_ignore_ascii_case(b"BAD")
        || first.eq_ignore_ascii_case(b"BYE")
        || first.eq_ignore_ascii_case(b"PREAUTH"))
}

fn trailing_literal_count(seg: &[u8]) -> Result<Option<usize>, ()> {
    let Some(without_close) = seg.strip_suffix(b"}") else {
        return Ok(None);
    };
    let search_from = without_close.len().saturating_sub(24);
    let Some(rel_open) = without_close[search_from..].iter().rposition(|&b| b == b'{') else {
        return Ok(None);
    };
    let inner = &without_close[search_from + rel_open + 1..];
    let digits = inner.strip_suffix(b"+").unwrap_or(inner);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Ok(None);
    }
    let s = core::str::from_utf8(digits).map_err(|_| ())?;
    let n = s.parse::<usize>().map_err(|_| ())?;
    Ok(Some(n))
}

fn parse_status_word(w: &[u8]) -> Option<parse::ImapStatus> {
    if w.eq_ignore_ascii_case(b"OK") {
        Some(parse::ImapStatus::Ok)
    } else if w.eq_ignore_ascii_case(b"NO") {
        Some(parse::ImapStatus::No)
    } else if w.eq_ignore_ascii_case(b"BAD") {
        Some(parse::ImapStatus::Bad)
    } else if w.eq_ignore_ascii_case(b"BYE") {
        Some(parse::ImapStatus::Bye)
    } else if w.eq_ignore_ascii_case(b"PREAUTH") {
        Some(parse::ImapStatus::Preauth)
    } else {
        None
    }
}

fn strip_line_end(mut frame: &[u8]) -> &[u8] {
    if let Some(s) = frame.strip_suffix(b"\n") {
        frame = s;
    }
    if let Some(s) = frame.strip_suffix(b"\r") {
        frame = s;
    }
    frame
}

fn trim_spaces(mut s: &[u8]) -> &[u8] {
    while let Some((&b' ', rest)) = s.split_first() {
        s = rest;
    }
    s
}

fn fill_status_code_and_text(tail: &[u8], out: &mut parse::ImapEvent) {
    let trimmed = trim_spaces(tail);
    if trimmed.starts_with(b"[") {
        let mut depth = 0usize;
        for (i, &b) in trimmed.iter().enumerate() {
            if b == b'[' {
                depth += 1;
            } else if b == b']' {
                depth -= 1;
                if depth == 0 {
                    out.has_code = true;
                    out.code = text_inline(&trimmed[1..i]);
                    out.text = text_inline(trim_spaces(&trimmed[i + 1..]));
                    return;
                }
            }
        }
    }
    out.has_code = false;
    out.text = text_inline(trimmed);
}

#[allow(clippy::too_many_arguments)]
fn parse_imap_frame_into(
    frame: &[u8],
    has_body: &mut bool,
    body_buf: &mut [u8; IMAP_BODY_MAX],
    body_len: &mut usize,
    search_uids: &mut [u32; IMAP_SEARCH_MAX],
    search_count: &mut usize,
    str_scratch: &mut [u8; 4096],
    out: &mut parse::ImapEvent,
) -> Result<(), ()> {
    let trimmed_eol = strip_line_end(frame);
    if trimmed_eol.starts_with(b"+") {
        let rest = trimmed_eol[1..].strip_prefix(b" ").unwrap_or(&trimmed_eol[1..]);
        out.kind = parse::ImapKind::Continuation;
        out.text = text_inline(rest);
        return Ok(());
    }
    if let Some(after_star) = frame.strip_prefix(b"* ") {
        return parse_untagged_into(
            after_star,
            has_body,
            body_buf,
            body_len,
            search_uids,
            search_count,
            str_scratch,
            out,
        );
    }
    let Some(sp1) = trimmed_eol.iter().position(|&b| b == b' ') else {
        return Err(());
    };
    out.kind = parse::ImapKind::Tagged;
    out.tag = text_inline(&trimmed_eol[..sp1]);
    let rest = trim_spaces(&trimmed_eol[sp1 + 1..]);
    let sp2 = rest.iter().position(|&b| b == b' ').unwrap_or(rest.len());
    out.status = parse_status_word(&rest[..sp2]).ok_or(())?;
    let tail = if sp2 < rest.len() { &rest[sp2 + 1..] } else { b"" };
    fill_status_code_and_text(tail, out);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn parse_untagged_into(
    after_star: &[u8],
    has_body: &mut bool,
    body_buf: &mut [u8; IMAP_BODY_MAX],
    body_len: &mut usize,
    search_uids: &mut [u32; IMAP_SEARCH_MAX],
    search_count: &mut usize,
    str_scratch: &mut [u8; 4096],
    out: &mut parse::ImapEvent,
) -> Result<(), ()> {
    let mut cur = ImapCursor { data: after_star, pos: 0 };
    let first = cur.read_atom_bytes().ok_or(())?;

    if let Some(status) = parse_status_word(first) {
        out.kind = parse::ImapKind::Status;
        out.status = status;
        let tail = strip_line_end(cur.remaining());
        fill_status_code_and_text(tail, out);
        return Ok(());
    }

    if first.eq_ignore_ascii_case(b"CAPABILITY") {
        out.kind = parse::ImapKind::Capability;
        while let Some(a) = cur.read_atom_bytes() {
            let _ = out.items.push(text_inline(a));
        }
        return Ok(());
    }

    if first.eq_ignore_ascii_case(b"FLAGS") {
        out.kind = parse::ImapKind::Flags;
        cur.read_atom_list_into(&mut out.items)?;
        return Ok(());
    }

    if first.eq_ignore_ascii_case(b"LIST") || first.eq_ignore_ascii_case(b"LSUB") {
        out.kind = parse::ImapKind::List;
        cur.read_atom_list_into(&mut out.items)?;
        if let Some(d_len) = cur.read_nstring_into(str_scratch)? {
            out.has_delimiter = true;
            out.delimiter = text_inline(&str_scratch[..d_len]);
        }
        let m_len = cur.read_astring_into(str_scratch)?;
        out.mailbox = text_inline(&str_scratch[..m_len]);
        return Ok(());
    }

    if first.eq_ignore_ascii_case(b"STATUS") {
        out.kind = parse::ImapKind::MailboxStatus;
        let m_len = cur.read_astring_into(str_scratch)?;
        out.mailbox = text_inline(&str_scratch[..m_len]);
        cur.skip_spaces();
        if cur.consume_byte(b'(') {
            loop {
                cur.skip_spaces();
                if cur.consume_byte(b')') || cur.is_eof() {
                    break;
                }
                let Some(k) = cur.read_atom_bytes() else { break };
                let v = cur.read_u32();
                if k.eq_ignore_ascii_case(b"MESSAGES") {
                    if let Some(n) = v {
                        out.has_messages = true;
                        out.messages = n;
                    }
                } else if k.eq_ignore_ascii_case(b"UNSEEN") {
                    if let Some(n) = v {
                        out.has_unseen = true;
                        out.unseen = n;
                    }
                } else if k.eq_ignore_ascii_case(b"UIDNEXT") {
                    if let Some(n) = v {
                        out.has_uidnext = true;
                        out.uidnext = n;
                    }
                } else if k.eq_ignore_ascii_case(b"UIDVALIDITY") {
                    if let Some(n) = v {
                        out.has_uidvalidity = true;
                        out.uidvalidity = n;
                    }
                }
            }
        }
        return Ok(());
    }

    if first.eq_ignore_ascii_case(b"SEARCH") {
        out.kind = parse::ImapKind::Search;
        while let Some(n) = cur.read_u32() {
            if *search_count < IMAP_SEARCH_MAX {
                search_uids[*search_count] = n;
                if *search_count < 32 {
                    let _ = out.search_uids.push(n);
                }
                *search_count += 1;
            }
        }
        out.search_total = *search_count as u16;
        return Ok(());
    }

    if first.eq_ignore_ascii_case(b"ESEARCH") {
        out.kind = parse::ImapKind::Search;
        cur.skip_spaces();
        if cur.peek() == Some(b'(') {
            cur.skip_sexp(0)?;
        }
        while let Some(tok) = cur.read_atom_bytes() {
            if tok.eq_ignore_ascii_case(b"UID") {
                continue;
            }
            if tok.eq_ignore_ascii_case(b"ALL") {
                if let Some(set_tok) = cur.read_atom_bytes() {
                    expand_sequence_set_into(set_tok, search_uids, search_count, &mut out.search_uids);
                }
            } else if tok.eq_ignore_ascii_case(b"MIN")
                || tok.eq_ignore_ascii_case(b"MAX")
                || tok.eq_ignore_ascii_case(b"COUNT")
            {
                let _ = cur.read_atom_bytes();
            }
        }
        out.search_total = *search_count as u16;
        return Ok(());
    }

    if first.iter().all(u8::is_ascii_digit) {
        if let Ok(seq) = core::str::from_utf8(first).unwrap_or("").parse::<u32>() {
            if let Some(verb) = cur.read_atom_bytes() {
                if verb.eq_ignore_ascii_case(b"EXISTS") {
                    out.kind = parse::ImapKind::Exists;
                    out.seq = seq;
                    return Ok(());
                }
                if verb.eq_ignore_ascii_case(b"RECENT") {
                    out.kind = parse::ImapKind::Recent;
                    out.seq = seq;
                    return Ok(());
                }
                if verb.eq_ignore_ascii_case(b"EXPUNGE") {
                    out.kind = parse::ImapKind::Expunge;
                    out.seq = seq;
                    return Ok(());
                }
                if verb.eq_ignore_ascii_case(b"FETCH") {
                    out.kind = parse::ImapKind::Fetch;
                    out.seq = seq;
                    return parse_fetch_items_into(&mut cur, has_body, body_buf, body_len, str_scratch, out);
                }
            }
        }
    }

    out.kind = parse::ImapKind::Other;
    out.text = text_inline(strip_line_end(after_star));
    Ok(())
}

fn expand_sequence_set_into<const K: usize>(
    set_tok: &[u8],
    all_uids: &mut [u32; IMAP_SEARCH_MAX],
    count: &mut usize,
    inline_uids: &mut List<u32, K>,
) {
    let Ok(s) = core::str::from_utf8(set_tok) else { return };
    for part in s.split(',') {
        if *count >= IMAP_SEARCH_MAX {
            break;
        }
        if let Some((a, b)) = part.split_once(':') {
            if let (Ok(start), Ok(end)) = (a.parse::<u32>(), b.parse::<u32>()) {
                let (lo, hi) = if start <= end { (start, end) } else { (end, start) };
                for id in lo..=hi {
                    if *count >= IMAP_SEARCH_MAX {
                        break;
                    }
                    all_uids[*count] = id;
                    if *count < K {
                        let _ = inline_uids.push(id);
                    }
                    *count += 1;
                }
            }
        } else if let Ok(id) = part.parse::<u32>() {
            all_uids[*count] = id;
            if *count < K {
                let _ = inline_uids.push(id);
            }
            *count += 1;
        }
    }
}

fn attr_starts_with_ci(attr: &[u8], prefix: &[u8]) -> bool {
    attr.len() >= prefix.len() && attr[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn parse_fetch_items_into(
    cur: &mut ImapCursor<'_>,
    has_body: &mut bool,
    body_buf: &mut [u8; IMAP_BODY_MAX],
    body_len: &mut usize,
    str_scratch: &mut [u8; 4096],
    out: &mut parse::ImapEvent,
) -> Result<(), ()> {
    cur.skip_spaces();
    if !cur.consume_byte(b'(') {
        return Err(());
    }
    loop {
        cur.skip_spaces();
        if cur.consume_byte(b')') || cur.is_eof() {
            break;
        }
        let attr = cur.read_fetch_attr_bytes().ok_or(())?;
        if attr.eq_ignore_ascii_case(b"UID") {
            if let Some(u) = cur.read_u32() {
                out.has_uid = true;
                out.uid = u;
            }
        } else if attr.eq_ignore_ascii_case(b"FLAGS") {
            out.items = List::default();
            cur.read_atom_list_into(&mut out.items)?;
        } else if attr.eq_ignore_ascii_case(b"RFC822.SIZE") {
            if let Some(sz) = cur.read_u64() {
                out.has_rfc822_size = true;
                out.rfc822_size = sz;
            }
        } else if attr.eq_ignore_ascii_case(b"ENVELOPE") {
            parse_envelope_into(cur, str_scratch, out)?;
        } else if attr.eq_ignore_ascii_case(b"RFC822")
            || attr_starts_with_ci(attr, b"BODY[")
            || attr_starts_with_ci(attr, b"BINARY[")
        {
            match cur.read_nstring_into(body_buf)? {
                Some(n) => {
                    *has_body = true;
                    *body_len = n;
                    out.has_body = true;
                    out.body_len = n as u32;
                }
                None => {
                    *has_body = false;
                    *body_len = 0;
                    out.has_body = false;
                    out.body_len = 0;
                }
            }
        } else {
            cur.skip_sexp(0)?;
        }
    }
    Ok(())
}

fn parse_envelope_into(
    cur: &mut ImapCursor<'_>,
    str_scratch: &mut [u8; 4096],
    out: &mut parse::ImapEvent,
) -> Result<(), ()> {
    cur.skip_spaces();
    if cur.consume_nil() || !cur.consume_byte(b'(') {
        return Err(());
    }
    out.has_envelope = true;
    if let Some(n) = cur.read_nstring_into(str_scratch)? {
        out.env_date = text_inline(&str_scratch[..n]);
    }
    if let Some(n) = cur.read_nstring_into(str_scratch)? {
        out.env_subject = text_rfc2047(&str_scratch[..n]);
    }
    parse_env_addr_list_into(cur, str_scratch, &mut out.env_from)?;
    parse_env_addr_list_into(cur, str_scratch, &mut out.env_sender)?;
    parse_env_addr_list_into(cur, str_scratch, &mut out.env_reply_to)?;
    parse_env_addr_list_into(cur, str_scratch, &mut out.env_to)?;
    parse_env_addr_list_into(cur, str_scratch, &mut out.env_cc)?;
    parse_env_addr_list_into(cur, str_scratch, &mut out.env_bcc)?;
    if let Some(n) = cur.read_nstring_into(str_scratch)? {
        out.env_in_reply_to = text_inline(&str_scratch[..n]);
    }
    if let Some(n) = cur.read_nstring_into(str_scratch)? {
        out.env_message_id = text_inline(&str_scratch[..n]);
    }
    cur.skip_spaces();
    let _ = cur.consume_byte(b')');
    Ok(())
}

fn parse_env_addr_list_into<const M: usize>(
    cur: &mut ImapCursor<'_>,
    str_scratch: &mut [u8; 4096],
    list: &mut List<parse::MimeAddress, M>,
) -> Result<(), ()> {
    cur.skip_spaces();
    if cur.consume_nil() {
        return Ok(());
    }
    if !cur.consume_byte(b'(') {
        return Err(());
    }
    loop {
        cur.skip_spaces();
        if cur.consume_byte(b')') || cur.is_eof() {
            break;
        }
        if !cur.consume_byte(b'(') {
            cur.skip_sexp(0)?;
            continue;
        }
        let name = match cur.read_nstring_into(str_scratch)? {
            Some(n) => text_rfc2047(&str_scratch[..n]),
            None => Text::default(),
        };
        let _adl = cur.read_nstring_into(str_scratch)?;
        let mut mbox_buf = [0u8; 192];
        let mbox_len = match cur.read_nstring_into(str_scratch)? {
            Some(n) => sanitize_inline_lossy_into(&str_scratch[..n], &mut mbox_buf),
            None => 0,
        };
        let mut host_buf = [0u8; 192];
        let host_len = match cur.read_nstring_into(str_scratch)? {
            Some(n) => sanitize_inline_lossy_into(&str_scratch[..n], &mut host_buf),
            None => 0,
        };
        cur.skip_spaces();
        let _ = cur.consume_byte(b')');

        if mbox_len > 0 {
            let mut email_buf = [0u8; 256];
            let mut e_pos = 0usize;
            push_bytes(&mut email_buf, &mut e_pos, &mbox_buf[..mbox_len]);
            if host_len > 0 {
                push_bytes(&mut email_buf, &mut e_pos, b"@");
                push_bytes(&mut email_buf, &mut e_pos, &host_buf[..host_len]);
            }
            let e_str = core::str::from_utf8(&email_buf[..e_pos]).unwrap_or("");
            let email = Text::new(utf8_truncate(e_str, 128)).unwrap_or_default();
            if !email.as_str().is_empty() {
                let _ = list.push(parse::MimeAddress { name, email });
            }
        }
    }
    Ok(())
}

struct ImapCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ImapCursor<'a> {
    fn remaining(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    fn is_eof(&self) -> bool {
        let mut p = self.pos;
        while p < self.data.len() && matches!(self.data[p], b' ' | b'\r' | b'\n') {
            p += 1;
        }
        p >= self.data.len()
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while self.pos < self.data.len() && self.data[self.pos] == b' ' {
            self.pos += 1;
        }
    }

    fn consume_byte(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn consume_nil(&mut self) -> bool {
        self.skip_spaces();
        if self.data[self.pos..].len() >= 3 && self.data[self.pos..self.pos + 3].eq_ignore_ascii_case(b"NIL") {
            let next = self.data.get(self.pos + 3).copied();
            if next.is_none() || matches!(next, Some(b' ' | b')' | b'\r' | b'\n')) {
                self.pos += 3;
                return true;
            }
        }
        false
    }

    fn read_atom_bytes(&mut self) -> Option<&'a [u8]> {
        self.skip_spaces();
        let start = self.pos;
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            if matches!(b, b' ' | b'(' | b')' | b'{' | b'"' | b'\r' | b'\n') {
                break;
            }
            self.pos += 1;
        }
        (self.pos > start).then(|| &self.data[start..self.pos])
    }

    fn read_fetch_attr_bytes(&mut self) -> Option<&'a [u8]> {
        self.skip_spaces();
        let start = self.pos;
        let mut bracket_depth = 0usize;
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            if b == b'[' {
                bracket_depth += 1;
                self.pos += 1;
                continue;
            }
            if b == b']' && bracket_depth > 0 {
                bracket_depth -= 1;
                self.pos += 1;
                continue;
            }
            if bracket_depth == 0 && matches!(b, b' ' | b'(' | b')' | b'{' | b'"' | b'\r' | b'\n') {
                break;
            }
            self.pos += 1;
        }
        (self.pos > start).then(|| &self.data[start..self.pos])
    }

    fn read_u32(&mut self) -> Option<u32> {
        let a = self.read_atom_bytes()?;
        core::str::from_utf8(a).ok()?.parse().ok()
    }

    fn read_u64(&mut self) -> Option<u64> {
        let a = self.read_atom_bytes()?;
        core::str::from_utf8(a).ok()?.parse().ok()
    }

    fn read_quoted_into(&mut self, dst: &mut [u8]) -> Result<usize, ()> {
        if !self.consume_byte(b'"') {
            return Err(());
        }
        let mut pos = 0usize;
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(pos);
            }
            let val = if b == b'\\' {
                if self.pos >= self.data.len() {
                    return Err(());
                }
                let esc = self.data[self.pos];
                self.pos += 1;
                esc
            } else {
                b
            };
            if pos >= dst.len() {
                return Err(());
            }
            dst[pos] = val;
            pos += 1;
        }
        Err(())
    }

    fn read_literal_slice(&mut self) -> Result<&'a [u8], ()> {
        if !self.consume_byte(b'{') {
            return Err(());
        }
        let start = self.pos;
        while self.pos < self.data.len() && self.data[self.pos] != b'}' {
            self.pos += 1;
        }
        if self.pos >= self.data.len() {
            return Err(());
        }
        let raw_digits = self.data[start..self.pos]
            .strip_suffix(b"+")
            .unwrap_or(&self.data[start..self.pos]);
        let len_s = core::str::from_utf8(raw_digits).map_err(|_| ())?;
        let n = len_s.parse::<usize>().map_err(|_| ())?;
        self.pos += 1; // '}'
        if self.peek() == Some(b'\r') {
            self.pos += 1;
        }
        if !self.consume_byte(b'\n') {
            return Err(());
        }
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or(())?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_nstring_into(&mut self, dst: &mut [u8]) -> Result<Option<usize>, ()> {
        self.skip_spaces();
        if self.consume_nil() {
            return Ok(None);
        }
        match self.peek() {
            Some(b'"') => self.read_quoted_into(dst).map(Some),
            Some(b'{') => {
                let slice = self.read_literal_slice()?;
                if slice.len() > dst.len() {
                    return Err(());
                }
                dst[..slice.len()].copy_from_slice(slice);
                Ok(Some(slice.len()))
            }
            _ => Err(()),
        }
    }

    fn read_astring_into(&mut self, dst: &mut [u8]) -> Result<usize, ()> {
        self.skip_spaces();
        match self.peek() {
            Some(b'"') => self.read_quoted_into(dst),
            Some(b'{') => {
                let slice = self.read_literal_slice()?;
                if slice.len() > dst.len() {
                    return Err(());
                }
                dst[..slice.len()].copy_from_slice(slice);
                Ok(slice.len())
            }
            _ => {
                let mut start = self.pos;
                while self.pos < self.data.len() {
                    let b = self.data[self.pos];
                    if matches!(b, b' ' | b'(' | b')' | b'{' | b'"' | b'\r' | b'\n') {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos <= start {
                    return Err(());
                }
                let slice = &self.data[start..self.pos];
                start = slice.len();
                if start > dst.len() {
                    return Err(());
                }
                dst[..start].copy_from_slice(slice);
                Ok(start)
            }
        }
    }

    fn read_atom_list_into<const N: usize, const M: usize>(&mut self, list: &mut List<Text<N>, M>) -> Result<(), ()> {
        self.skip_spaces();
        if !self.consume_byte(b'(') {
            return Err(());
        }
        let mut scratch = [0u8; 256];
        loop {
            self.skip_spaces();
            if self.consume_byte(b')') || self.is_eof() {
                break;
            }
            let n = self.read_astring_into(&mut scratch)?;
            let _ = list.push(text_inline::<N>(&scratch[..n]));
        }
        Ok(())
    }

    fn skip_sexp(&mut self, depth: usize) -> Result<(), ()> {
        if depth > 32 {
            return Err(());
        }
        self.skip_spaces();
        match self.peek() {
            Some(b'(') => {
                self.pos += 1;
                loop {
                    self.skip_spaces();
                    if self.consume_byte(b')') || self.is_eof() {
                        break;
                    }
                    self.skip_sexp(depth + 1)?;
                }
                Ok(())
            }
            Some(b'"') => {
                self.pos += 1;
                while self.pos < self.data.len() {
                    let b = self.data[self.pos];
                    self.pos += 1;
                    if b == b'"' {
                        return Ok(());
                    }
                    if b == b'\\' {
                        if self.pos >= self.data.len() {
                            return Err(());
                        }
                        self.pos += 1;
                    }
                }
                Err(())
            }
            Some(b'{') => self.read_literal_slice().map(|_| ()),
            // A line end inside parentheses is no atom: a caller that asks until `)` would ask forever (500-ASR-0019).
            _ if self.read_fetch_attr_bytes().is_none() && !matches!(self.peek(), None | Some(b')')) => Err(()),
            _ => Ok(()),
        }
    }
}
