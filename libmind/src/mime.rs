//! RFC 5322 electronic mail messages, MIME (RFC 2045–2049), encoded-words (RFC 2047), parameter continuations and
//! charsets (RFC 2231), and `text/plain; format=flowed` (RFC 3676) (`#![no_std]` + `alloc`, 261-COM-0004).
//! All inputs are treated as untrusted bounded data (MC-11.5); HTML alternatives are reduced to safe plain text via
//! `crate::html` without ever fetching external URLs or remote images.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::html::{self, HtmlLink, ReducedHtml};

/// Maximum raw RFC 5322 message size accepted by `parse_message` (8 MiB).
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;
/// Maximum header lines unfolded from a single message or MIME part.
pub const MAX_HEADERS: usize = 256;
/// Maximum length of a single unfolded header line.
pub const MAX_HEADER_LEN: usize = 16 * 1024;
/// Maximum recursion depth of nested `multipart/*` bodies.
pub const MAX_MIME_DEPTH: usize = 8;
/// Maximum total MIME parts visited in one message.
pub const MAX_MIME_PARTS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MimeError {
    TooLarge,
    InvalidBase64,
    InvalidAddress(&'static str),
    InvalidHeader(&'static str),
}

/// One unfolded RFC 5322 / MIME header field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// A parsed RFC 5322 mailbox address (`Display Name <local@domain>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub name: String,
    pub email: String,
}

impl Address {
    pub fn display(&self) -> String {
        if self.name.is_empty() {
            self.email.clone()
        } else {
            format!("{} <{}>", self.name, self.email)
        }
    }
}

/// Parsed `Content-Type` or `Content-Disposition` value with RFC 2231 decoded parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaHeader {
    pub primary: String,
    pub sub: String,
    pub params: Vec<(String, String)>,
}

impl MediaHeader {
    pub fn full_type(&self) -> String {
        if self.sub.is_empty() {
            self.primary.clone()
        } else {
            format!("{}/{}", self.primary, self.sub)
        }
    }

    pub fn param(&self, key: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }
}

/// One extracted non-inline or non-text attachment part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub filename: String,
    pub media_type: String,
    pub content_id: Option<String>,
    pub data: Vec<u8>,
}

/// Result of parsing an RFC 5322 + MIME message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedMessage {
    pub headers: Vec<Header>,
    pub from: Vec<Address>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub reply_to: Vec<Address>,
    pub subject: String,
    pub date: String,
    pub message_id: String,
    pub in_reply_to: String,
    pub references: Vec<String>,
    /// Primary display text (`text/plain` if present, otherwise reduced `text/html`).
    pub body_text: String,
    /// Whether `body_text` was produced by reducing an HTML part rather than a `text/plain` part.
    pub body_from_html: bool,
    /// Reduced `text/html` part if the message carried one.
    pub html_reduced: Option<String>,
    /// Hyperlinks extracted from any `text/html` part.
    pub links: Vec<HtmlLink>,
    /// Count of remote `http://` / `https://` `<img>` tags suppressed without network access.
    pub remote_images_blocked: usize,
    pub attachments: Vec<Attachment>,
}

/// Outbound attachment supplied to `compose_message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingAttachment {
    pub filename: String,
    pub media_type: String,
    pub data: Vec<u8>,
}

/// Outbound message specification for `compose_message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingMail {
    pub from: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub subject: String,
    pub date: String,
    pub message_id: String,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub body_text: String,
    pub attachments: Vec<OutgoingAttachment>,
    pub boundary_seed: [u8; 16],
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard RFC 4648 / RFC 2045 Base64 encoding on a single line.
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(((data.len() + 2) / 3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Base64 encoding wrapped with `\r\n` at `line_len` (76 for MIME bodies).
pub fn base64_encode_mime(data: &[u8]) -> String {
    let raw = base64_encode(data);
    if raw.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(raw.len() + (raw.len() / 76) * 2 + 2);
    for (idx, chunk) in raw.as_bytes().chunks(76).enumerate() {
        if idx > 0 {
            out.push_str("\r\n");
        }
        out.push_str(core::str::from_utf8(chunk).unwrap_or(""));
    }
    out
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

/// Strict Base64 decoder (ignores ASCII whitespace; rejects invalid non-alphabet bytes).
pub fn base64_decode(input: &[u8]) -> Result<Vec<u8>, MimeError> {
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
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
            return Err(MimeError::InvalidBase64);
        } else if let Some(v) = b64_val(b) {
            quad[qlen] = v;
            qlen += 1;
        } else {
            return Err(MimeError::InvalidBase64);
        }

        if qlen == 4 {
            if pad >= 3 {
                return Err(MimeError::InvalidBase64);
            }
            let triple = ((quad[0] as u32) << 18)
                | ((quad[1] as u32) << 12)
                | ((quad[2] as u32) << 6)
                | (quad[3] as u32);
            out.push(((triple >> 16) & 0xFF) as u8);
            if pad < 2 {
                out.push(((triple >> 8) & 0xFF) as u8);
            }
            if pad < 1 {
                out.push((triple & 0xFF) as u8);
            }
            qlen = 0;
            pad = 0;
        }
    }
    if qlen != 0 {
        if seen_pad || qlen == 1 {
            return Err(MimeError::InvalidBase64);
        }
        let triple = ((quad[0] as u32) << 18)
            | ((quad[1] as u32) << 12)
            | (if qlen > 2 { (quad[2] as u32) << 6 } else { 0 });
        out.push(((triple >> 16) & 0xFF) as u8);
        if qlen == 3 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Tolerant Base64 decoder for broken MIME bodies in the wild (skips stray characters and stops at padding).
pub fn base64_decode_tolerant(input: &[u8]) -> Vec<u8> {
    if let Ok(v) = base64_decode(input) {
        return v;
    }
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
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
                out.push(((triple >> 16) & 0xFF) as u8);
                out.push(((triple >> 8) & 0xFF) as u8);
                out.push((triple & 0xFF) as u8);
                qlen = 0;
            }
        }
    }
    if qlen >= 2 {
        let triple = ((quad[0] as u32) << 18)
            | ((quad[1] as u32) << 12)
            | (if qlen > 2 { (quad[2] as u32) << 6 } else { 0 });
        out.push(((triple >> 16) & 0xFF) as u8);
        if qlen == 3 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

/// Quoted-Printable decoder (RFC 2045 §6.7; when `underscore_as_space` is true, implements RFC 2047 §4.2 `Q` mode).
pub fn qp_decode(input: &[u8], underscore_as_space: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b = input[i];
        if underscore_as_space && b == b'_' {
            out.push(b' ');
            i += 1;
        } else if b == b'=' {
            // Soft line break: `=` followed by optional horizontal whitespace then `\r\n` or `\n`.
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
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
            }
            out.push(b'=');
            i += 1;
        } else {
            out.push(b);
            i += 1;
        }
    }
    out
}

/// Quoted-Printable encoder (RFC 2045 §6.7) emitting 76-char `\r\n` lines.
pub fn qp_encode(input: &[u8]) -> String {
    let hex = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len() + input.len() / 8);
    let mut col = 0usize;
    let mut i = 0usize;

    while i < input.len() {
        if input[i] == b'\r' && i + 1 < input.len() && input[i + 1] == b'\n' {
            out.push_str("\r\n");
            col = 0;
            i += 2;
            continue;
        }
        if input[i] == b'\n' {
            out.push_str("\r\n");
            col = 0;
            i += 1;
            continue;
        }
        let b = input[i];
        let next_is_eol = i + 1 == input.len()
            || input[i + 1] == b'\n'
            || (input[i + 1] == b'\r' && i + 2 < input.len() && input[i + 2] == b'\n');
        let literal_ok = (b == b' ' || b == b'\t') && !next_is_eol
            || ((0x21..=0x7E).contains(&b) && b != b'=' && !(col == 0 && b == b'.'));

        let need = if literal_ok { 1 } else { 3 };
        if col + need > 75 {
            out.push_str("=\r\n");
            col = 0;
        }
        if literal_ok && !(col == 0 && b == b'.') {
            out.push(b as char);
            col += 1;
        } else {
            out.push('=');
            out.push(hex[(b >> 4) as usize] as char);
            out.push(hex[(b & 0x0F) as usize] as char);
            col += 3;
        }
        i += 1;
    }
    out
}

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

/// Converts decoded MIME byte payload from `charset` to UTF-8.
pub fn decode_charset(bytes: &[u8], charset: &str) -> String {
    let base = charset.split('*').next().unwrap_or(charset).trim().to_ascii_lowercase();
    match base.as_str() {
        "" | "utf-8" | "utf8" | "us-ascii" | "ascii" => String::from_utf8_lossy(bytes).into_owned(),
        "iso-8859-1" | "latin1" | "latin-1" | "iso_8859-1" => bytes.iter().map(|&b| b as char).collect(),
        "windows-1252" | "cp1252" => bytes
            .iter()
            .map(|&b| {
                if (0x80..=0x9F).contains(&b) {
                    CP1252_80_9F[(b - 0x80) as usize]
                } else {
                    b as char
                }
            })
            .collect(),
        "windows-1251" | "cp1251" => bytes
            .iter()
            .map(|&b| match b {
                0x00..=0x7F => b as char,
                0x80..=0xBF => CP1251_80_BF[(b - 0x80) as usize],
                0xC0..=0xFF => char::from_u32(0x0410 + (b - 0xC0) as u32).unwrap_or('\u{FFFD}'),
            })
            .collect(),
        "koi8-r" | "koi8r" => bytes
            .iter()
            .map(|&b| match b {
                0x00..=0x7F => b as char,
                0xA3 => 'ё',
                0xB3 => 'Ё',
                0xC0..=0xFF => KOI8R_C0_FF[(b - 0xC0) as usize],
                _ => '\u{FFFD}',
            })
            .collect(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn parse_encoded_word_at(s: &str) -> Option<(String, Vec<u8>, usize)> {
    let rest = s.strip_prefix("=?")?;
    let q1 = rest.find('?')?;
    let charset = &rest[..q1];
    if charset.is_empty() || charset.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let after_cs = &rest[q1 + 1..];
    let q2 = after_cs.find('?')?;
    let enc = &after_cs[..q2];
    if enc.len() != 1 {
        return None;
    }
    let enc_ch = enc.as_bytes()[0].to_ascii_uppercase();
    if enc_ch != b'B' && enc_ch != b'Q' {
        return None;
    }
    let after_enc = &after_cs[q2 + 1..];
    let end_q = after_enc.find("?=")?;
    let payload = &after_enc[..end_q];
    if payload.bytes().any(|b| b == b' ' || b == b'\t' || b == b'\r' || b == b'\n') {
        return None;
    }
    let decoded = if enc_ch == b'B' {
        base64_decode(payload.as_bytes()).ok()?
    } else {
        qp_decode(payload.as_bytes(), true)
    };
    let consumed = 2 + q1 + 1 + q2 + 1 + end_q + 2;
    Some((charset.to_ascii_lowercase(), decoded, consumed))
}

/// Decodes RFC 2047 encoded-words (`=?charset?B|Q?...?=`) anywhere in a header field, collapsing linear whitespace
/// between adjacent encoded-words and rejoining multi-byte sequences split across same-charset words.
pub fn decode_rfc2047(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_charset = String::new();
    let mut pending_bytes: Vec<u8> = Vec::new();
    let mut between_ws = String::new();

    let flush = |out: &mut String, cs: &mut String, bytes: &mut Vec<u8>| {
        if !bytes.is_empty() {
            out.push_str(&decode_charset(bytes, cs));
            bytes.clear();
            cs.clear();
        }
    };

    let mut i = 0usize;
    while i < raw.len() {
        if raw[i..].starts_with("=?") {
            if let Some((cs, decoded, consumed)) = parse_encoded_word_at(&raw[i..]) {
                // RFC 2047 §6.2: whitespace between two encoded-words is discarded.
                between_ws.clear();
                if !pending_bytes.is_empty() && pending_charset != cs {
                    flush(&mut out, &mut pending_charset, &mut pending_bytes);
                }
                pending_charset = cs;
                pending_bytes.extend_from_slice(&decoded);
                i += consumed;
                // Look ahead across linear whitespace for another encoded-word.
                let ws_start = i;
                while i < raw.len() && matches!(raw.as_bytes()[i], b' ' | b'\t' | b'\r' | b'\n') {
                    i += 1;
                }
                if i > ws_start {
                    between_ws.push_str(&raw[ws_start..i]);
                }
                continue;
            }
        }
        flush(&mut out, &mut pending_charset, &mut pending_bytes);
        if !between_ws.is_empty() {
            out.push_str(&between_ws);
            between_ws.clear();
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut out, &mut pending_charset, &mut pending_bytes);
    if !between_ws.is_empty() {
        out.push_str(&between_ws);
    }
    html::sanitize_inline(&out)
}

/// Encodes non-ASCII header text as UTF-8 Base64 RFC 2047 encoded-words (`=?UTF-8?B?...?=`).
pub fn encode_rfc2047_if_needed(text: &str) -> String {
    let clean = html::sanitize_inline(text);
    if clean.bytes().all(|b| (0x20..=0x7E).contains(&b)) && !clean.contains("=?") {
        return clean;
    }
    // Chunk on UTF-8 character boundaries into <= 42-byte slices (<= 56 Base64 chars, <= 70 total per word).
    let mut out = String::new();
    let mut chunk_start = 0usize;
    let mut chunk_len = 0usize;
    for (idx, ch) in clean.char_indices() {
        let clen = ch.len_utf8();
        if chunk_len + clen > 42 && chunk_len > 0 {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str("=?UTF-8?B?");
            out.push_str(&base64_encode(clean[chunk_start..idx].as_bytes()));
            out.push_str("?=");
            chunk_start = idx;
            chunk_len = 0;
        }
        chunk_len += clen;
    }
    if chunk_start < clean.len() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str("=?UTF-8?B?");
        out.push_str(&base64_encode(clean[chunk_start..].as_bytes()));
        out.push_str("?=");
    }
    out
}

/// Splits raw message bytes into unfolded headers and body slice.
pub fn unfold_headers(raw: &[u8]) -> (Vec<Header>, &[u8]) {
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
        // Leading blank line (empty header section).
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

    let head_bytes = &raw[..head_end];
    let mut unfolded_lines: Vec<Vec<u8>> = Vec::new();
    for raw_line in head_bytes.split(|&b| b == b'\n') {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        if line.is_empty() {
            continue;
        }
        if (line[0] == b' ' || line[0] == b'\t') && !unfolded_lines.is_empty() {
            if let Some(last) = unfolded_lines.last_mut() {
                if last.len() + 1 + line.len() <= MAX_HEADER_LEN {
                    last.push(b' ');
                    let trimmed = trim_ascii_start(line);
                    last.extend_from_slice(trimmed);
                }
            }
        } else if unfolded_lines.len() < MAX_HEADERS {
            let cap = line.len().min(MAX_HEADER_LEN);
            unfolded_lines.push(line[..cap].to_vec());
        }
    }

    let mut headers = Vec::with_capacity(unfolded_lines.len());
    for line in unfolded_lines {
        if let Some(colon) = line.iter().position(|&b| b == b':') {
            let name = String::from_utf8_lossy(&line[..colon]).trim().to_string();
            let val = String::from_utf8_lossy(&line[colon + 1..]).trim().to_string();
            if !name.is_empty() {
                headers.push(Header { name, value: val });
            }
        }
    }
    (headers, &raw[body_start..])
}

fn trim_ascii_start(mut s: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = s.split_first() {
        if first == b' ' || first == b'\t' {
            s = rest;
        } else {
            break;
        }
    }
    s
}

/// Validates a bare `local@domain` email address for safe SMTP/MIME header emission (rejects CR/LF/spaces/angles).
pub fn is_valid_email_addr(addr: &str) -> bool {
    if addr.is_empty() || addr.len() > 254 {
        return false;
    }
    if addr.bytes().any(|b| {
        b <= 0x20 || b >= 0x7F || matches!(b, b'<' | b'>' | b'"' | b'\\' | b',' | b';' | b':')
    }) {
        return false;
    }
    let Some((local, domain)) = addr.rsplit_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !local.contains('@')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..")
}

/// Parses an RFC 5322 address-list header (`From`, `To`, `Cc`, `Reply-To`), handling quoted display names, RFC 2047
/// encoded-words, parenthesized comments, and `Group: a@b, c@d;` syntax.
pub fn parse_address_list(raw: &str) -> Vec<Address> {
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut escaped = false;
    let mut paren_depth = 0usize;
    let mut angle_depth = 0usize;

    for ch in raw.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && (in_quote || paren_depth > 0) {
            cur.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' && paren_depth == 0 {
            in_quote = !in_quote;
            cur.push(ch);
            continue;
        }
        if !in_quote {
            match ch {
                '(' => {
                    paren_depth += 1;
                    cur.push(ch);
                    continue;
                }
                ')' if paren_depth > 0 => {
                    paren_depth -= 1;
                    cur.push(ch);
                    continue;
                }
                '<' if paren_depth == 0 => {
                    angle_depth += 1;
                    cur.push(ch);
                    continue;
                }
                '>' if paren_depth == 0 && angle_depth > 0 => {
                    angle_depth -= 1;
                    cur.push(ch);
                    continue;
                }
                ':' if paren_depth == 0 && angle_depth == 0 => {
                    // RFC 5322 group prefix `Group Name: member1, member2;` — discard group label and parse members.
                    cur.clear();
                    continue;
                }
                ',' | ';' if paren_depth == 0 && angle_depth == 0 => {
                    if let Some(addr) = parse_single_address(&cur) {
                        items.push(addr);
                    }
                    cur.clear();
                    continue;
                }
                _ => {}
            }
        }
        cur.push(ch);
    }
    if let Some(addr) = parse_single_address(&cur) {
        items.push(addr);
    }
    items
}

fn parse_single_address(token: &str) -> Option<Address> {
    let t = token.trim();
    if t.is_empty() {
        return None;
    }
    if let (Some(lt), Some(gt)) = (t.rfind('<'), t.rfind('>')) {
        if lt < gt {
            let email = html::sanitize_inline(t[lt + 1..gt].trim());
            if email.is_empty() {
                return None;
            }
            let raw_name = strip_outer_quotes(t[..lt].trim());
            let name = decode_rfc2047(raw_name);
            return Some(Address { name, email });
        }
    }
    // Check `user@domain (Comment Name)` form.
    let (without_comment, comment) = extract_comments(t);
    let email = html::sanitize_inline(strip_outer_quotes(without_comment.trim()));
    if email.is_empty() {
        return None;
    }
    let name = decode_rfc2047(comment.trim());
    Some(Address { name, email })
}

fn strip_outer_quotes(s: &str) -> &str {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn extract_comments(s: &str) -> (String, String) {
    let mut main = String::new();
    let mut comment = String::new();
    let mut depth = 0usize;
    let mut in_quote = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            if depth > 0 {
                comment.push(ch);
            } else {
                main.push(ch);
            }
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' && depth == 0 {
            in_quote = !in_quote;
            main.push(ch);
            continue;
        }
        if !in_quote {
            if ch == '(' {
                if depth > 0 {
                    comment.push(ch);
                }
                depth += 1;
                continue;
            }
            if ch == ')' && depth > 0 {
                depth -= 1;
                if depth > 0 {
                    comment.push(ch);
                }
                continue;
            }
        }
        if depth > 0 {
            comment.push(ch);
        } else {
            main.push(ch);
        }
    }
    (main, comment)
}

/// Parses `Content-Type` or `Content-Disposition` including RFC 2231 continuations (`*0`, `*1`) and extended charsets
/// (`name*=UTF-8''%D0%9E...`), as well as RFC 2047 encoded-words inside parameter quotes.
pub fn parse_media_header(raw: &str, default_primary: &str, default_sub: &str) -> MediaHeader {
    let stripped = extract_comments(raw).0;
    let parts = split_semicolons(&stripped);
    let head = parts.first().map(|s| s.trim()).unwrap_or("");
    let (primary, sub) = if head.is_empty() {
        (default_primary.to_ascii_lowercase(), default_sub.to_ascii_lowercase())
    } else if let Some((p, s)) = head.split_once('/') {
        (p.trim().to_ascii_lowercase(), s.trim().to_ascii_lowercase())
    } else {
        (head.to_ascii_lowercase(), String::new())
    };

    #[derive(Clone)]
    struct RawParam {
        base: String,
        index: Option<u32>,
        extended: bool,
        value: String,
    }

    let mut raw_params: Vec<RawParam> = Vec::new();
    for seg in parts.iter().skip(1) {
        let Some((k, v)) = seg.split_once('=') else {
            continue;
        };
        let key_raw = k.trim().to_ascii_lowercase();
        if key_raw.is_empty() {
            continue;
        }
        let val_trimmed = v.trim();
        let unquoted = unquote_mime_string(val_trimmed);
        let (key_no_star, extended) = match key_raw.strip_suffix('*') {
            Some(prefix) => (prefix, true),
            None => (key_raw.as_str(), false),
        };
        let (base, index) = match key_no_star.rsplit_once('*') {
            Some((b, idx_s)) if !b.is_empty() && idx_s.bytes().all(|c| c.is_ascii_digit()) => {
                (String::from(b), idx_s.parse::<u32>().ok())
            }
            _ => (String::from(key_no_star), None),
        };
        raw_params.push(RawParam {
            base,
            index,
            extended,
            value: unquoted,
        });
    }

    // Group by base parameter name preserving first appearance order; RFC 2231 `*` parameters override plain ones.
    let mut bases: Vec<String> = Vec::new();
    for rp in &raw_params {
        if !bases.iter().any(|b| b == &rp.base) {
            bases.push(rp.base.clone());
        }
    }

    let mut params = Vec::with_capacity(bases.len());
    for base in bases {
        let mut group: Vec<&RawParam> = raw_params.iter().filter(|p| p.base == base).collect();
        // Prefer extended or indexed RFC 2231 entries if both plain `filename` and `filename*` were supplied.
        let has_2231 = group.iter().any(|p| p.extended || p.index.is_some());
        if has_2231 {
            group.retain(|p| p.extended || p.index.is_some());
        }
        group.sort_by_key(|p| p.index.unwrap_or(0));

        let any_extended = group.iter().any(|p| p.extended);
        let decoded_val = if any_extended {
            let mut charset = String::from("utf-8");
            let mut raw_bytes = Vec::new();
            for (idx, p) in group.iter().enumerate() {
                let mut slice = p.value.as_str();
                if idx == 0 && p.extended {
                    // Format: `charset'language'percent-encoded`
                    if let Some(q1) = slice.find('\'') {
                        if let Some(q2_rel) = slice[q1 + 1..].find('\'') {
                            let cs = slice[..q1].trim();
                            if !cs.is_empty() {
                                charset = cs.to_ascii_lowercase();
                            }
                            slice = &slice[q1 + 1 + q2_rel + 1..];
                        }
                    }
                }
                if p.extended {
                    percent_decode_into(slice, &mut raw_bytes);
                } else {
                    raw_bytes.extend_from_slice(slice.as_bytes());
                }
            }
            html::sanitize_inline(&decode_charset(&raw_bytes, &charset))
        } else {
            let mut joined = String::new();
            for p in group {
                joined.push_str(&p.value);
            }
            decode_rfc2047(&joined)
        };
        params.push((base, decoded_val));
    }

    MediaHeader { primary, sub, params }
}

fn split_semicolons(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quote = false;
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quote {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quote = !in_quote;
            continue;
        }
        if ch == ';' && !in_quote {
            out.push(&s[start..i]);
            start = i + 1;
        }
    }
    out.push(&s[start..]);
    out
}

fn unquote_mime_string(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut escaped = false;
        for ch in inner.chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        String::from(s)
    }
}

fn percent_decode_into(s: &str, out: &mut Vec<u8>) {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
}

/// Sanitizes an untrusted attachment file name so it cannot traverse directories or inject control/bidi characters.
pub fn sanitize_filename(raw: &str) -> String {
    let decoded = decode_rfc2047(raw);
    let basename = decoded
        .rsplit(|c| c == '/' || c == '\\' || c == ':')
        .next()
        .unwrap_or("");
    let mut out = String::new();
    for ch in basename.chars() {
        if out.len() + ch.len_utf8() > 120 {
            break;
        }
        match ch {
            '/' | '\\' | ':' | '\0' | '<' | '>' | '"' | '|' | '?' | '*' => out.push('_'),
            c if (c as u32) < 0x20 || ((0x7F..=0x9F).contains(&(c as u32))) => {}
            c => out.push(c),
        }
    }
    let trimmed = out.trim().trim_start_matches('.').trim();
    if trimmed.is_empty() {
        String::from("attachment.bin")
    } else {
        String::from(trimmed)
    }
}

/// Decodes `text/plain; format=flowed` (RFC 3676 §4), respecting quote depth, space-stuffing, `-- ` signatures, and
/// `DelSp=yes|no`.
pub fn decode_flowed(input: &str, delsp: bool) -> String {
    if input.is_empty() {
        return String::new();
    }
    let has_trailing_nl = input.ends_with('\n');
    let trimmed_input = if has_trailing_nl {
        let s = &input[..input.len() - 1];
        s.strip_suffix('\r').unwrap_or(s)
    } else {
        input
    };
    let mut out = String::with_capacity(input.len());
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
            out.push_str(content);
        } else {
            if open_flow {
                out.push('\n');
            }
            for _ in 0..quotes {
                out.push('>');
            }
            if quotes > 0 && !content.is_empty() {
                out.push(' ');
            }
            out.push_str(content);
        }

        if is_flowed {
            open_flow = true;
            prev_quotes = quotes;
        } else {
            out.push('\n');
            open_flow = false;
            prev_quotes = 0;
        }
    }
    if !has_trailing_nl && out.ends_with('\n') {
        out.pop();
    }
    html::sanitize_text(&out)
}

/// Encodes plain UTF-8 text into `text/plain; format=flowed` (RFC 3676) with `\r\n` line endings and space-stuffing.
pub fn encode_flowed(input: &str, max_cols: usize) -> String {
    let width = max_cols.clamp(40, 78);
    let mut out = String::with_capacity(input.len() + 32);

    for raw_line in input.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line == "-- " {
            out.push_str("-- \r\n");
            continue;
        }
        if line.is_empty() {
            out.push_str("\r\n");
            continue;
        }
        // Quoted lines stay fixed with their existing quote prefix.
        if line.starts_with('>') {
            out.push_str(line);
            out.push_str("\r\n");
            continue;
        }

        let words: Vec<&str> = line.split(' ').collect();
        let mut cur = String::new();
        for (idx, w) in words.iter().enumerate() {
            let last = idx + 1 == words.len();
            let sep = if cur.is_empty() { 0 } else { 1 };
            if !cur.is_empty() && cur.chars().count() + sep + w.chars().count() + 1 > width {
                push_stuffed_flowed_line(&mut out, &cur, true);
                cur.clear();
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(w);
            if last {
                push_stuffed_flowed_line(&mut out, &cur, false);
            }
        }
    }
    if out.ends_with("\r\n") && !input.ends_with('\n') {
        out.truncate(out.len() - 2);
    }
    out
}

fn push_stuffed_flowed_line(out: &mut String, line: &str, flowed: bool) {
    if line.starts_with(' ') || line.starts_with('>') || line.starts_with("From ") {
        out.push(' ');
    }
    out.push_str(line);
    if flowed && !line.ends_with(' ') {
        out.push(' ');
    } else if !flowed && line != "-- " {
        while out.ends_with(' ') {
            out.pop();
        }
    }
    out.push_str("\r\n");
}

struct WalkState {
    parts_visited: usize,
    plain_parts: Vec<String>,
    html_parts: Vec<ReducedHtml>,
    attachments: Vec<Attachment>,
}

/// Parses an RFC 5322 + MIME message into decoded headers, text/reduced-HTML body, links, and attachments.
pub fn parse_message(raw: &[u8]) -> ParsedMessage {
    let slice = if raw.len() > MAX_MESSAGE_BYTES {
        &raw[..MAX_MESSAGE_BYTES]
    } else {
        raw
    };
    let (headers, body) = unfold_headers(slice);

    let header_val = |name: &str| -> Option<&str> {
        headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str())
    };
    let header_vals_joined = |name: &str| -> String {
        let mut s = String::new();
        for h in headers.iter().filter(|h| h.name.eq_ignore_ascii_case(name)) {
            if !s.is_empty() {
                s.push_str(", ");
            }
            s.push_str(&h.value);
        }
        s
    };

    let from = parse_address_list(&header_vals_joined("from"));
    let to = parse_address_list(&header_vals_joined("to"));
    let cc = parse_address_list(&header_vals_joined("cc"));
    let reply_to = parse_address_list(&header_vals_joined("reply-to"));
    let subject = header_val("subject").map(decode_rfc2047).unwrap_or_default();
    let date = header_val("date").map(html::sanitize_inline).unwrap_or_default();
    let message_id = header_val("message-id").map(html::sanitize_inline).unwrap_or_default();
    let in_reply_to = header_val("in-reply-to").map(html::sanitize_inline).unwrap_or_default();
    let references = header_val("references")
        .map(extract_msg_ids)
        .unwrap_or_default();

    let mut state = WalkState {
        parts_visited: 0,
        plain_parts: Vec::new(),
        html_parts: Vec::new(),
        attachments: Vec::new(),
    };
    walk_mime_part(&headers, body, 0, false, &mut state);

    let mut links = Vec::new();
    let mut remote_images_blocked = 0usize;
    let mut html_joined = String::new();
    for h in &state.html_parts {
        remote_images_blocked += h.remote_images_blocked;
        for l in &h.links {
            let next_idx = links.len() + 1;
            links.push(HtmlLink {
                index: next_idx,
                label: l.label.clone(),
                href: l.href.clone(),
            });
        }
        if !h.text.is_empty() {
            if !html_joined.is_empty() {
                html_joined.push_str("\n\n");
            }
            html_joined.push_str(&h.text);
        }
    }

    let mut plain_joined = String::new();
    for p in &state.plain_parts {
        if !p.trim().is_empty() {
            if !plain_joined.is_empty() {
                plain_joined.push_str("\n\n");
            }
            plain_joined.push_str(p);
        }
    }

    let html_reduced = (!html_joined.is_empty() || !state.html_parts.is_empty()).then_some(html_joined.clone());
    let (body_text, body_from_html) = if !plain_joined.is_empty() {
        (plain_joined, false)
    } else if !html_joined.is_empty() {
        (html_joined, true)
    } else {
        (String::new(), !state.html_parts.is_empty())
    };

    ParsedMessage {
        headers,
        from,
        to,
        cc,
        reply_to,
        subject,
        date,
        message_id,
        in_reply_to,
        references,
        body_text,
        body_from_html,
        html_reduced,
        links,
        remote_images_blocked,
        attachments: state.attachments,
    }
}

fn extract_msg_ids(s: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = s;
    while let Some(lt) = rest.find('<') {
        if let Some(gt_rel) = rest[lt + 1..].find('>') {
            let id = html::sanitize_inline(&rest[lt..=lt + 1 + gt_rel]);
            if !id.is_empty() {
                ids.push(id);
            }
            rest = &rest[lt + 1 + gt_rel + 1..];
        } else {
            break;
        }
    }
    ids
}

fn walk_mime_part(
    headers: &[Header],
    body: &[u8],
    depth: usize,
    default_message_rfc822: bool,
    state: &mut WalkState,
) {
    if state.parts_visited >= MAX_MIME_PARTS || depth > MAX_MIME_DEPTH {
        return;
    }
    state.parts_visited += 1;

    let find_hdr = |name: &str| -> Option<&str> {
        headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str())
    };

    let (def_p, def_s) = if default_message_rfc822 {
        ("message", "rfc822")
    } else {
        ("text", "plain")
    };
    let ct = match find_hdr("content-type") {
        Some(v) => parse_media_header(v, def_p, def_s),
        None => MediaHeader {
            primary: String::from(def_p),
            sub: String::from(def_s),
            params: Vec::new(),
        },
    };
    let cd = find_hdr("content-disposition").map(|v| parse_media_header(v, "inline", ""));
    let cte = find_hdr("content-transfer-encoding")
        .unwrap_or("7bit")
        .trim()
        .to_ascii_lowercase();
    let content_id = find_hdr("content-id").map(|v| {
        html::sanitize_inline(v.trim().trim_start_matches('<').trim_end_matches('>'))
    });

    if ct.primary == "multipart" {
        if let Some(boundary) = ct.param("boundary") {
            if !boundary.is_empty() {
                let child_is_digest = ct.sub == "digest";
                for part_raw in split_multipart_body(body, boundary.as_bytes()) {
                    if state.parts_visited >= MAX_MIME_PARTS {
                        break;
                    }
                    let (child_headers, child_body) = unfold_headers(part_raw);
                    walk_mime_part(&child_headers, child_body, depth + 1, child_is_digest, state);
                }
                return;
            }
        }
        // Malformed multipart with missing boundary: salvage readable text rather than dropping silently.
        let salvaged = html::sanitize_text(&String::from_utf8_lossy(body));
        if !salvaged.trim().is_empty() {
            state.plain_parts.push(salvaged);
        }
        return;
    }

    let decoded_bytes = match cte.as_str() {
        "base64" => base64_decode_tolerant(body),
        "quoted-printable" => qp_decode(body, false),
        _ => body.to_vec(),
    };

    let explicit_attachment = cd.as_ref().is_some_and(|d| d.primary == "attachment");
    let raw_filename = cd
        .as_ref()
        .and_then(|d| d.param("filename"))
        .or_else(|| ct.param("name"));

    if ct.primary == "message" && ct.sub == "rfc822" && !explicit_attachment && depth < MAX_MIME_DEPTH {
        let (inner_headers, inner_body) = unfold_headers(&decoded_bytes);
        walk_mime_part(&inner_headers, inner_body, depth + 1, false, state);
        return;
    }

    if !explicit_attachment && raw_filename.is_none() && ct.primary == "text" && ct.sub == "plain" {
        let charset = ct.param("charset").unwrap_or("utf-8");
        let text = decode_charset(&decoded_bytes, charset);
        let flowed = ct
            .param("format")
            .is_some_and(|f| f.eq_ignore_ascii_case("flowed"));
        let delsp = ct
            .param("delsp")
            .is_some_and(|d| d.eq_ignore_ascii_case("yes"));
        let rendered = if flowed {
            decode_flowed(&text, delsp)
        } else {
            html::sanitize_text(&text)
        };
        state.plain_parts.push(rendered);
        return;
    }

    if !explicit_attachment && raw_filename.is_none() && ct.primary == "text" && ct.sub == "html" {
        let charset = ct.param("charset").unwrap_or("utf-8");
        let html_str = decode_charset(&decoded_bytes, charset);
        state.html_parts.push(html::reduce_to_text(&html_str));
        return;
    }

    let filename = sanitize_filename(raw_filename.unwrap_or("attachment.bin"));
    state.attachments.push(Attachment {
        filename,
        media_type: ct.full_type(),
        content_id,
        data: decoded_bytes,
    });
}

/// Splits a `multipart/*` body at `--boundary` delimiter lines (RFC 2046 §5.1.1), handling both `\r\n` and `\n` and
/// tolerating missing closing `--boundary--` lines on truncated messages.
pub fn split_multipart_body<'a>(body: &'a [u8], boundary: &[u8]) -> Vec<&'a [u8]> {
    let mut delim = Vec::with_capacity(2 + boundary.len());
    delim.extend_from_slice(b"--");
    delim.extend_from_slice(boundary);

    // Collect `(line_start, next_line_start, is_closing)` for every boundary delimiter line.
    let mut hits: Vec<(usize, usize, bool)> = Vec::new();
    let mut line_start = 0usize;
    while line_start <= body.len() {
        let rel_nl = body[line_start..].iter().position(|&b| b == b'\n');
        let (line_end, next_start) = match rel_nl {
            Some(r) => (line_start + r, line_start + r + 1),
            None => (body.len(), body.len() + 1),
        };
        let mut line = &body[line_start..line_end];
        if let Some(stripped) = line.strip_suffix(b"\r") {
            line = stripped;
        }
        if line.starts_with(&delim) {
            let after = &line[delim.len()..];
            let trimmed_after = trim_ascii_end(after);
            if trimmed_after.is_empty() {
                hits.push((line_start, next_start.min(body.len()), false));
            } else if trimmed_after == b"--" {
                hits.push((line_start, next_start.min(body.len()), true));
                break;
            }
        }
        if rel_nl.is_none() {
            break;
        }
        line_start = next_start;
    }

    let mut parts = Vec::new();
    for i in 0..hits.len() {
        let (_, part_start, is_close) = hits[i];
        if is_close {
            break;
        }
        let part_end = if i + 1 < hits.len() {
            let mut end = hits[i + 1].0;
            // RFC 2046: the CRLF preceding the boundary delimiter belongs to the boundary, not the part body.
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
            parts.push(&body[part_start..part_end]);
        }
    }
    parts
}

fn trim_ascii_end(mut s: &[u8]) -> &[u8] {
    while let Some((&last, rest)) = s.split_last() {
        if last == b' ' || last == b'\t' {
            s = rest;
        } else {
            break;
        }
    }
    s
}

/// Formats Unix timestamp `unix_secs` as an RFC 5322 UTC `Date` header (`Fri, 12 Dec 2026 02:15:00 +0000`).
pub fn format_rfc5322_date(unix_secs: u64) -> String {
    const WDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let days = unix_secs / 86_400;
    let rem = unix_secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let wday = WDAYS[(days % 7) as usize];

    // Howard Hinnant's civil-from-days algorithm.
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    let mon = MONTHS[(m as usize).saturating_sub(1).min(11)];
    format!("{wday}, {d:02} {mon} {year:04} {hour:02}:{min:02}:{sec:02} +0000")
}

/// Generates a client `Message-ID` (`<32hex@domain>`) from 16 random bytes and the sender's address/domain (`MC-6.6`).
pub fn generate_message_id(random: &[u8; 16], sender_email: &str) -> String {
    let hex_digits = b"0123456789abcdef";
    let mut id_hex = String::with_capacity(32);
    for &b in random {
        id_hex.push(hex_digits[(b >> 4) as usize] as char);
        id_hex.push(hex_digits[(b & 0x0F) as usize] as char);
    }
    let domain = sender_email
        .rsplit_once('@')
        .map(|(_, d)| d)
        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
        .unwrap_or("mind.local");
    format!("<{id_hex}@{domain}>")
}

fn format_mailbox(addr: &Address) -> Result<String, MimeError> {
    if !is_valid_email_addr(&addr.email) {
        return Err(MimeError::InvalidAddress("malformed email address"));
    }
    if addr.name.trim().is_empty() {
        Ok(addr.email.clone())
    } else {
        let enc_name = encode_rfc2047_if_needed(&addr.name);
        if enc_name.starts_with("=?") {
            Ok(format!("{enc_name} <{}>", addr.email))
        } else {
            let escaped = enc_name.replace('\\', "\\\\").replace('"', "\\\"");
            Ok(format!("\"{escaped}\" <{}>", addr.email))
        }
    }
}

fn format_mailbox_list(list: &[Address]) -> Result<String, MimeError> {
    let mut out = String::new();
    for (idx, a) in list.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&format_mailbox(a)?);
    }
    Ok(out)
}

fn encode_rfc2231_utf8(value: &str) -> String {
    let hex = b"0123456789ABCDEF";
    let mut out = String::from("UTF-8''");
    for &b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(hex[(b >> 4) as usize] as char);
            out.push(hex[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Composes an RFC 5322 + MIME message (`text/plain; charset=utf-8; format=flowed`, with optional `multipart/mixed`
/// attachments) ready for RFC 6409 SMTP `DATA` and IMAP `APPEND`.
pub fn compose_message(msg: &OutgoingMail) -> Result<Vec<u8>, MimeError> {
    if msg.to.is_empty() && msg.cc.is_empty() && msg.bcc.is_empty() {
        return Err(MimeError::InvalidAddress("at least one recipient is required"));
    }
    for bcc in &msg.bcc {
        if !is_valid_email_addr(&bcc.email) {
            return Err(MimeError::InvalidAddress("malformed Bcc email address"));
        }
    }
    if msg.message_id.is_empty()
        || !msg.message_id.starts_with('<')
        || !msg.message_id.ends_with('>')
        || msg.message_id.bytes().any(|b| b <= 0x20 || b >= 0x7F)
    {
        return Err(MimeError::InvalidHeader("Message-ID must be <id@domain> without whitespace"));
    }
    if msg.date.is_empty() || msg.date.bytes().any(|b| b < 0x20 || b >= 0x7F) {
        return Err(MimeError::InvalidHeader("Date must be printable ASCII"));
    }

    let mut wire = String::new();
    wire.push_str(&format!("From: {}\r\n", format_mailbox(&msg.from)?));
    if !msg.to.is_empty() {
        wire.push_str(&format!("To: {}\r\n", format_mailbox_list(&msg.to)?));
    }
    if !msg.cc.is_empty() {
        wire.push_str(&format!("Cc: {}\r\n", format_mailbox_list(&msg.cc)?));
    }
    wire.push_str(&format!("Subject: {}\r\n", encode_rfc2047_if_needed(&msg.subject)));
    wire.push_str(&format!("Date: {}\r\n", msg.date));
    wire.push_str(&format!("Message-ID: {}\r\n", msg.message_id));
    if let Some(irt) = &msg.in_reply_to {
        let clean = html::sanitize_inline(irt);
        if !clean.is_empty() {
            wire.push_str(&format!("In-Reply-To: {clean}\r\n"));
        }
    }
    if !msg.references.is_empty() {
        let refs: Vec<String> = msg
            .references
            .iter()
            .map(|r| html::sanitize_inline(r))
            .filter(|r| !r.is_empty())
            .collect();
        if !refs.is_empty() {
            wire.push_str(&format!("References: {}\r\n", refs.join(" ")));
        }
    }
    wire.push_str("MIME-Version: 1.0\r\n");

    let flowed = encode_flowed(&msg.body_text, 72);
    let ascii_clean = flowed.bytes().all(|b| b == b'\r' || b == b'\n' || (0x20..=0x7E).contains(&b));
    let (text_cte, text_encoded) = if ascii_clean {
        ("7bit", flowed)
    } else {
        ("quoted-printable", qp_encode(flowed.as_bytes()))
    };

    if msg.attachments.is_empty() {
        wire.push_str("Content-Type: text/plain; charset=utf-8; format=flowed\r\n");
        wire.push_str(&format!("Content-Transfer-Encoding: {text_cte}\r\n\r\n"));
        wire.push_str(&text_encoded);
        if !wire.ends_with("\r\n") {
            wire.push_str("\r\n");
        }
        return Ok(wire.into_bytes());
    }

    let hex = b"0123456789abcdef";
    let mut boundary = String::from("MIND-MIME-");
    for &b in &msg.boundary_seed {
        boundary.push(hex[(b >> 4) as usize] as char);
        boundary.push(hex[(b & 0x0F) as usize] as char);
    }
    wire.push_str(&format!("Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n"));
    wire.push_str(&format!("--{boundary}\r\n"));
    wire.push_str("Content-Type: text/plain; charset=utf-8; format=flowed\r\n");
    wire.push_str(&format!("Content-Transfer-Encoding: {text_cte}\r\n\r\n"));
    wire.push_str(&text_encoded);
    if !wire.ends_with("\r\n") {
        wire.push_str("\r\n");
    }

    for att in &msg.attachments {
        let safe_name = sanitize_filename(&att.filename);
        let media = if att.media_type.contains('/')
            && att.media_type.bytes().all(|b| (0x21..=0x7E).contains(&b) && b != b';')
        {
            att.media_type.as_str()
        } else {
            "application/octet-stream"
        };
        wire.push_str(&format!("--{boundary}\r\n"));
        wire.push_str(&format!("Content-Type: {media}\r\n"));
        if safe_name.bytes().all(|b| (0x20..=0x7E).contains(&b) && b != b'"' && b != b'\\') {
            wire.push_str(&format!("Content-Disposition: attachment; filename=\"{safe_name}\"\r\n"));
        } else {
            let ascii_fallback: String = safe_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
                .collect();
            let ext2231 = encode_rfc2231_utf8(&safe_name);
            wire.push_str(&format!(
                "Content-Disposition: attachment; filename=\"{ascii_fallback}\"; filename*={ext2231}\r\n"
            ));
        }
        wire.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
        let b64 = base64_encode_mime(&att.data);
        wire.push_str(&b64);
        if !b64.is_empty() {
            wire.push_str("\r\n");
        }
    }
    wire.push_str(&format!("--{boundary}--\r\n"));
    Ok(wire.into_bytes())
}
