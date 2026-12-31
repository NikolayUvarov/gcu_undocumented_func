//! IMAP4rev2 (RFC 9051, with the IMAP4rev1 common subset) and message submission over implicit TLS (RFC 6409 /
//! RFC 8314) wire framing, streaming cut-at-every-byte response parsers, SASL `PLAIN` / `XOAUTH2` / `OAUTHBEARER`
//! encoders, and injection-safe command builders (`#![no_std]` + `alloc`, 261-COM-0004).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use crate::html;
use crate::mime::{self, Address};

/// Default upper bound on one logical IMAP frame (including synchronization literals): 16 MiB.
pub const DEFAULT_MAX_IMAP_FRAME: usize = 16 * 1024 * 1024;
/// Default upper bound on buffered SMTP reply lines: 64 KiB.
pub const DEFAULT_MAX_SMTP_FRAME: usize = 64 * 1024;
/// Bound on UIDs expanded from a single `ESEARCH` sequence set.
const MAX_SEARCH_UIDS: usize = 16_384;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailError {
    TooLarge,
    Protocol(&'static str),
    InvalidArgument(&'static str),
}

/// SASL authentication method shared by IMAP and RFC 6409 submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthMethod {
    Plain,
    XOAuth2,
    OAuthBearer,
}

impl AuthMethod {
    pub fn sasl_name(self) -> &'static str {
        match self {
            Self::Plain => "PLAIN",
            Self::XOAuth2 => "XOAUTH2",
            Self::OAuthBearer => "OAUTHBEARER",
        }
    }
}

/// Encodes SASL `PLAIN` (`base64("\0user\0secret")`, RFC 4616); rejects embedded NUL/CR/LF.
pub fn sasl_plain(user: &str, secret: &[u8]) -> Result<String, MailError> {
    if user.is_empty() || user.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n') {
        return Err(MailError::InvalidArgument("invalid SASL PLAIN user"));
    }
    if secret.is_empty() || secret.iter().any(|&b| b == 0 || b == b'\r' || b == b'\n') {
        return Err(MailError::InvalidArgument("invalid SASL PLAIN secret"));
    }
    let mut raw = Vec::with_capacity(2 + user.len() + secret.len());
    raw.push(0);
    raw.extend_from_slice(user.as_bytes());
    raw.push(0);
    raw.extend_from_slice(secret);
    let encoded = mime::base64_encode(&raw);
    for b in raw.iter_mut() {
        *b = 0;
    }
    Ok(encoded)
}

/// Encodes SASL `XOAUTH2` (`base64("user=<user>\x01auth=Bearer <token>\x01\x01")`).
pub fn sasl_xoauth2(user: &str, token: &str) -> Result<String, MailError> {
    if user.is_empty() || user.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return Err(MailError::InvalidArgument("invalid XOAUTH2 user"));
    }
    let tok = token.trim();
    if tok.is_empty() || tok.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
        return Err(MailError::InvalidArgument("invalid OAuth2 bearer token"));
    }
    let payload = format!("user={user}\x01auth=Bearer {tok}\x01\x01");
    Ok(mime::base64_encode(payload.as_bytes()))
}

/// Encodes SASL `OAUTHBEARER` (RFC 7628).
pub fn sasl_oauthbearer(user: &str, host: &str, port: u16, token: &str) -> Result<String, MailError> {
    if user.is_empty() || user.bytes().any(|b| b <= 0x20 || b >= 0x7F || b == b',') {
        return Err(MailError::InvalidArgument("invalid OAUTHBEARER user"));
    }
    if host.is_empty() || host.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
        return Err(MailError::InvalidArgument("invalid OAUTHBEARER host"));
    }
    let tok = token.trim();
    if tok.is_empty() || tok.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
        return Err(MailError::InvalidArgument("invalid OAuth2 bearer token"));
    }
    let payload = format!("n,a={user},\x01host={host}\x01port={port}\x01auth=Bearer {tok}\x01\x01");
    Ok(mime::base64_encode(payload.as_bytes()))
}

// ============================================================================
// IMAP4rev2 / IMAP4rev1 streaming framing, response types, and command builders
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImapStatus {
    Ok,
    No,
    Bad,
    Bye,
    PreAuth,
}

/// Decoded IMAP `ENVELOPE` fields (RFC 9051 §7.5.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImapEnvelope {
    pub date: String,
    pub subject: String,
    pub from: Vec<Address>,
    pub sender: Vec<Address>,
    pub reply_to: Vec<Address>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub in_reply_to: String,
    pub message_id: String,
}

/// Untagged IMAP server data and status items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImapUntagged {
    Status {
        status: ImapStatus,
        code: Option<String>,
        text: String,
    },
    Capability(Vec<String>),
    Exists(u32),
    Recent(u32),
    Expunge(u32),
    Flags(Vec<String>),
    List {
        flags: Vec<String>,
        delimiter: Option<String>,
        mailbox: String,
    },
    MailboxStatus {
        mailbox: String,
        messages: Option<u32>,
        unseen: Option<u32>,
        uidnext: Option<u32>,
        uidvalidity: Option<u32>,
    },
    Search(Vec<u32>),
    Fetch {
        seq: u32,
        uid: Option<u32>,
        flags: Vec<String>,
        rfc822_size: Option<u64>,
        envelope: Option<ImapEnvelope>,
        body: Option<Vec<u8>>,
    },
    Other(String),
}

/// One complete logical response from an IMAP server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImapResponse {
    Continuation(String),
    Untagged(ImapUntagged),
    Tagged {
        tag: String,
        status: ImapStatus,
        code: Option<String>,
        text: String,
    },
}

/// Streaming IMAP4rev2 response framer and parser, safe when split across any byte boundary (including inside `{N}\r\n`
/// literals).
pub struct ImapStream {
    buf: Vec<u8>,
    max_frame: usize,
    seg_start: usize,
    scan_pos: usize,
}

impl ImapStream {
    pub fn new(max_frame: usize) -> Self {
        Self {
            buf: Vec::new(),
            max_frame: max_frame.max(1024),
            seg_start: 0,
            scan_pos: 0,
        }
    }

    pub fn buffered_len(&self) -> usize {
        self.buf.len()
    }

    /// Appends `chunk` and parses every complete logical IMAP response now available.
    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<ImapResponse>, MailError> {
        if self.buf.len().saturating_add(chunk.len()) > self.max_frame {
            return Err(MailError::TooLarge);
        }
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(resp) = self.next_frame()? {
            out.push(resp);
        }
        Ok(out)
    }

    fn next_frame(&mut self) -> Result<Option<ImapResponse>, MailError> {
        loop {
            if self.scan_pos >= self.buf.len() {
                return Ok(None);
            }
            let Some(rel_nl) = self.buf[self.scan_pos..].iter().position(|&b| b == b'\n') else {
                self.scan_pos = self.buf.len();
                return Ok(None);
            };
            let nl_idx = self.scan_pos + rel_nl;
            let raw_seg = &self.buf[self.seg_start..nl_idx];
            let seg = raw_seg.strip_suffix(b"\r").unwrap_or(raw_seg);

            // Structured untagged data responses (`* FETCH`, `* LIST`, `* STATUS`, ...) may end a physical line with a
            // synchronizing literal count `{N}` (or `{N+}`). Status/tagged/continuation lines are always single-line.
            if is_structured_untagged(&self.buf) {
                if let Some(lit_len) = trailing_literal_count(seg)? {
                    let after_lit = (nl_idx + 1)
                        .checked_add(lit_len)
                        .filter(|&n| n <= self.max_frame)
                        .ok_or(MailError::TooLarge)?;
                    self.seg_start = after_lit;
                    self.scan_pos = after_lit;
                    continue;
                }
            }

            let frame_end = nl_idx + 1;
            let parsed = parse_imap_frame(&self.buf[..frame_end])?;
            self.buf.drain(..frame_end);
            self.seg_start = 0;
            self.scan_pos = 0;
            return Ok(Some(parsed));
        }
    }
}

fn is_structured_untagged(buf: &[u8]) -> bool {
    let Some(rest) = buf.strip_prefix(b"* ") else {
        return false;
    };
    let end = rest
        .iter()
        .position(|&b| b == b' ' || b == b'\r' || b == b'\n')
        .unwrap_or(rest.len());
    let first = &rest[..end];
    !(first.eq_ignore_ascii_case(b"OK")
        || first.eq_ignore_ascii_case(b"NO")
        || first.eq_ignore_ascii_case(b"BAD")
        || first.eq_ignore_ascii_case(b"BYE")
        || first.eq_ignore_ascii_case(b"PREAUTH"))
}

fn trailing_literal_count(seg: &[u8]) -> Result<Option<usize>, MailError> {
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
    let s = core::str::from_utf8(digits).map_err(|_| MailError::Protocol("invalid literal digits"))?;
    let n = s.parse::<usize>().map_err(|_| MailError::TooLarge)?;
    Ok(Some(n))
}

fn parse_status_word(w: &[u8]) -> Option<ImapStatus> {
    if w.eq_ignore_ascii_case(b"OK") {
        Some(ImapStatus::Ok)
    } else if w.eq_ignore_ascii_case(b"NO") {
        Some(ImapStatus::No)
    } else if w.eq_ignore_ascii_case(b"BAD") {
        Some(ImapStatus::Bad)
    } else if w.eq_ignore_ascii_case(b"BYE") {
        Some(ImapStatus::Bye)
    } else if w.eq_ignore_ascii_case(b"PREAUTH") {
        Some(ImapStatus::PreAuth)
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

///Splits `[RESP-CODE ...] human text` from a status tail.
fn split_status_code_and_text(tail: &[u8]) -> (Option<String>, String) {
    let trimmed = trim_spaces(tail);
    if trimmed.starts_with(b"[") {
        let mut depth = 0usize;
        for (i, &b) in trimmed.iter().enumerate() {
            if b == b'[' {
                depth += 1;
            } else if b == b']' {
                depth -= 1;
                if depth == 0 {
                    let code = html::sanitize_inline(&String::from_utf8_lossy(&trimmed[1..i]));
                    let rest = html::sanitize_inline(&String::from_utf8_lossy(trim_spaces(&trimmed[i + 1..])));
                    return (Some(code), rest);
                }
            }
        }
    }
    (None, html::sanitize_inline(&String::from_utf8_lossy(trimmed)))
}

fn trim_spaces(mut s: &[u8]) -> &[u8] {
    while let Some((&b' ', rest)) = s.split_first() {
        s = rest;
    }
    s
}

fn parse_imap_frame(frame: &[u8]) -> Result<ImapResponse, MailError> {
    let trimmed_eol = strip_line_end(frame);
    if trimmed_eol.starts_with(b"+") {
        let rest = trimmed_eol[1..].strip_prefix(b" ").unwrap_or(&trimmed_eol[1..]);
        return Ok(ImapResponse::Continuation(html::sanitize_inline(
            &String::from_utf8_lossy(rest),
        )));
    }
    if let Some(after_star) = frame.strip_prefix(b"* ") {
        return Ok(ImapResponse::Untagged(parse_untagged(after_star)?));
    }
    // Tagged response: `<tag> <OK|NO|BAD> ...`
    let line = trimmed_eol;
    let Some(sp1) = line.iter().position(|&b| b == b' ') else {
        return Err(MailError::Protocol("malformed IMAP line without space"));
    };
    let tag = html::sanitize_inline(&String::from_utf8_lossy(&line[..sp1]));
    let rest = trim_spaces(&line[sp1 + 1..]);
    let sp2 = rest.iter().position(|&b| b == b' ').unwrap_or(rest.len());
    let status = parse_status_word(&rest[..sp2]).ok_or(MailError::Protocol("unknown tagged IMAP status"))?;
    let tail = if sp2 < rest.len() { &rest[sp2 + 1..] } else { b"" };
    let (code, text) = split_status_code_and_text(tail);
    Ok(ImapResponse::Tagged { tag, status, code, text })
}

fn parse_untagged(after_star: &[u8]) -> Result<ImapUntagged, MailError> {
    let mut cur = ImapCursor::new(after_star);
    let first = cur.read_atom_bytes().ok_or(MailError::Protocol("empty untagged IMAP line"))?;
    if let Some(status) = parse_status_word(first) {
        let tail = strip_line_end(cur.remaining());
        let (code, text) = split_status_code_and_text(tail);
        if let Some(c) = &code {
            if let Some(caps) = c.strip_prefix("CAPABILITY ").or_else(|| c.strip_prefix("capability ")) {
                let _ = caps;
            }
        }
        return Ok(ImapUntagged::Status { status, code, text });
    }

    if first.eq_ignore_ascii_case(b"CAPABILITY") {
        let mut caps = Vec::new();
        while let Some(a) = cur.read_atom_bytes() {
            caps.push(html::sanitize_inline(&String::from_utf8_lossy(a)));
        }
        return Ok(ImapUntagged::Capability(caps));
    }
    if first.eq_ignore_ascii_case(b"FLAGS") {
        let flags = cur.read_atom_list()?;
        return Ok(ImapUntagged::Flags(flags));
    }
    if first.eq_ignore_ascii_case(b"LIST") || first.eq_ignore_ascii_case(b"LSUB") {
        let flags = cur.read_atom_list()?;
        let delim = cur.read_nstring()?.map(|b| html::sanitize_inline(&String::from_utf8_lossy(&b)));
        let mbox_bytes = cur.read_astring()?;
        let mailbox = html::sanitize_inline(&String::from_utf8_lossy(&mbox_bytes));
        return Ok(ImapUntagged::List { flags, delimiter: delim, mailbox });
    }
    if first.eq_ignore_ascii_case(b"STATUS") {
        let mbox_bytes = cur.read_astring()?;
        let mailbox = html::sanitize_inline(&String::from_utf8_lossy(&mbox_bytes));
        cur.skip_spaces();
        let (mut messages, mut unseen, mut uidnext, mut uidvalidity) = (None, None, None, None);
        if cur.consume_byte(b'(') {
            loop {
                cur.skip_spaces();
                if cur.consume_byte(b')') || cur.is_eof() {
                    break;
                }
                let Some(k) = cur.read_atom_bytes() else { break };
                let v = cur.read_u32();
                if k.eq_ignore_ascii_case(b"MESSAGES") {
                    messages = v;
                } else if k.eq_ignore_ascii_case(b"UNSEEN") {
                    unseen = v;
                } else if k.eq_ignore_ascii_case(b"UIDNEXT") {
                    uidnext = v;
                } else if k.eq_ignore_ascii_case(b"UIDVALIDITY") {
                    uidvalidity = v;
                }
            }
        }
        return Ok(ImapUntagged::MailboxStatus {
            mailbox,
            messages,
            unseen,
            uidnext,
            uidvalidity,
        });
    }
    if first.eq_ignore_ascii_case(b"SEARCH") {
        let mut ids = Vec::new();
        while let Some(n) = cur.read_u32() {
            if ids.len() < MAX_SEARCH_UIDS {
                ids.push(n);
            }
        }
        return Ok(ImapUntagged::Search(ids));
    }
    if first.eq_ignore_ascii_case(b"ESEARCH") {
        cur.skip_spaces();
        if cur.peek() == Some(b'(') {
            cur.skip_sexp(0)?;
        }
        let mut ids = Vec::new();
        while let Some(tok) = cur.read_atom_bytes() {
            if tok.eq_ignore_ascii_case(b"UID") {
                continue;
            }
            if tok.eq_ignore_ascii_case(b"ALL") {
                if let Some(set_tok) = cur.read_atom_bytes() {
                    expand_sequence_set(set_tok, &mut ids);
                }
            } else if tok.eq_ignore_ascii_case(b"MIN") || tok.eq_ignore_ascii_case(b"MAX") || tok.eq_ignore_ascii_case(b"COUNT") {
                let _ = cur.read_atom_bytes();
            }
        }
        return Ok(ImapUntagged::Search(ids));
    }

    // Numeric prefix: `* <seq> EXISTS | RECENT | EXPUNGE | FETCH (...)`
    if first.iter().all(u8::is_ascii_digit) {
        if let Ok(seq) = core::str::from_utf8(first).unwrap_or("").parse::<u32>() {
            if let Some(verb) = cur.read_atom_bytes() {
                if verb.eq_ignore_ascii_case(b"EXISTS") {
                    return Ok(ImapUntagged::Exists(seq));
                }
                if verb.eq_ignore_ascii_case(b"RECENT") {
                    return Ok(ImapUntagged::Recent(seq));
                }
                if verb.eq_ignore_ascii_case(b"EXPUNGE") {
                    return Ok(ImapUntagged::Expunge(seq));
                }
                if verb.eq_ignore_ascii_case(b"FETCH") {
                    return parse_fetch_items(seq, &mut cur);
                }
            }
        }
    }

    Ok(ImapUntagged::Other(html::sanitize_inline(
        &String::from_utf8_lossy(strip_line_end(after_star)),
    )))
}

fn expand_sequence_set(set_tok: &[u8], out: &mut Vec<u32>) {
    let Ok(s) = core::str::from_utf8(set_tok) else {
        return;
    };
    for part in s.split(',') {
        if out.len() >= MAX_SEARCH_UIDS {
            break;
        }
        if let Some((a, b)) = part.split_once(':') {
            if let (Ok(start), Ok(end)) = (a.parse::<u32>(), b.parse::<u32>()) {
                let (lo, hi) = if start <= end { (start, end) } else { (end, start) };
                for id in lo..=hi {
                    if out.len() >= MAX_SEARCH_UIDS {
                        break;
                    }
                    out.push(id);
                }
            }
        } else if let Ok(id) = part.parse::<u32>() {
            out.push(id);
        }
    }
}

fn parse_fetch_items(seq: u32, cur: &mut ImapCursor<'_>) -> Result<ImapUntagged, MailError> {
    cur.skip_spaces();
    if !cur.consume_byte(b'(') {
        return Err(MailError::Protocol("FETCH missing opening parenthesis"));
    }
    let mut uid = None;
    let mut flags = Vec::new();
    let mut rfc822_size = None;
    let mut envelope = None;
    let mut body = None;

    loop {
        cur.skip_spaces();
        if cur.consume_byte(b')') || cur.is_eof() {
            break;
        }
        let attr = cur.read_fetch_attr_name().ok_or(MailError::Protocol("malformed FETCH attribute"))?;
        let upper = attr.to_ascii_uppercase();
        if upper == "UID" {
            uid = cur.read_u32();
        } else if upper == "FLAGS" {
            flags = cur.read_atom_list()?;
        } else if upper == "RFC822.SIZE" {
            rfc822_size = cur.read_u64();
        } else if upper == "ENVELOPE" {
            envelope = Some(parse_envelope(cur)?);
        } else if upper == "RFC822" || upper.starts_with("BODY[") || upper.starts_with("BINARY[") {
            body = cur.read_nstring()?;
        } else {
            cur.skip_sexp(0)?;
        }
    }

    Ok(ImapUntagged::Fetch {
        seq,
        uid,
        flags,
        rfc822_size,
        envelope,
        body,
    })
}

fn parse_envelope(cur: &mut ImapCursor<'_>) -> Result<ImapEnvelope, MailError> {
    cur.skip_spaces();
    if cur.consume_nil() {
        return Err(MailError::Protocol("NIL ENVELOPE"));
    }
    if !cur.consume_byte(b'(') {
        return Err(MailError::Protocol("ENVELOPE missing '('"));
    }
    let date = cur
        .read_nstring()?
        .map(|b| html::sanitize_inline(&String::from_utf8_lossy(&b)))
        .unwrap_or_default();
    let subject = cur
        .read_nstring()?
        .map(|b| mime::decode_rfc2047(&String::from_utf8_lossy(&b)))
        .unwrap_or_default();
    let from = parse_env_addr_list(cur)?;
    let sender = parse_env_addr_list(cur)?;
    let reply_to = parse_env_addr_list(cur)?;
    let to = parse_env_addr_list(cur)?;
    let cc = parse_env_addr_list(cur)?;
    let bcc = parse_env_addr_list(cur)?;
    let in_reply_to = cur
        .read_nstring()?
        .map(|b| html::sanitize_inline(&String::from_utf8_lossy(&b)))
        .unwrap_or_default();
    let message_id = cur
        .read_nstring()?
        .map(|b| html::sanitize_inline(&String::from_utf8_lossy(&b)))
        .unwrap_or_default();
    cur.skip_spaces();
    let _ = cur.consume_byte(b')');
    Ok(ImapEnvelope {
        date,
        subject,
        from,
        sender,
        reply_to,
        to,
        cc,
        bcc,
        in_reply_to,
        message_id,
    })
}

fn parse_env_addr_list(cur: &mut ImapCursor<'_>) -> Result<Vec<Address>, MailError> {
    cur.skip_spaces();
    if cur.consume_nil() {
        return Ok(Vec::new());
    }
    if !cur.consume_byte(b'(') {
        return Err(MailError::Protocol("ENVELOPE address list expected '(' or NIL"));
    }
    let mut list = Vec::new();
    loop {
        cur.skip_spaces();
        if cur.consume_byte(b')') || cur.is_eof() {
            break;
        }
        if !cur.consume_byte(b'(') {
            cur.skip_sexp(0)?;
            continue;
        }
        let name = cur
            .read_nstring()?
            .map(|b| mime::decode_rfc2047(&String::from_utf8_lossy(&b)))
            .unwrap_or_default();
        let _adl = cur.read_nstring()?;
        let mailbox = cur
            .read_nstring()?
            .map(|b| html::sanitize_inline(&String::from_utf8_lossy(&b)))
            .unwrap_or_default();
        let host = cur
            .read_nstring()?
            .map(|b| html::sanitize_inline(&String::from_utf8_lossy(&b)))
            .unwrap_or_default();
        cur.skip_spaces();
        let _ = cur.consume_byte(b')');
        if !mailbox.is_empty() {
            let email = if host.is_empty() {
                mailbox
            } else {
                format!("{mailbox}@{host}")
            };
            list.push(Address { name, email });
        }
    }
    Ok(list)
}

struct ImapCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ImapCursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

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

    /// Reads a FETCH attribute token including `BODY[HEADER.FIELDS (FROM TO)]<0>` bracketed sections.
    fn read_fetch_attr_name(&mut self) -> Option<String> {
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
        (self.pos > start).then(|| String::from_utf8_lossy(&self.data[start..self.pos]).into_owned())
    }

    fn read_u32(&mut self) -> Option<u32> {
        let a = self.read_atom_bytes()?;
        core::str::from_utf8(a).ok()?.parse().ok()
    }

    fn read_u64(&mut self) -> Option<u64> {
        let a = self.read_atom_bytes()?;
        core::str::from_utf8(a).ok()?.parse().ok()
    }

    fn read_quoted(&mut self) -> Result<Vec<u8>, MailError> {
        if !self.consume_byte(b'"') {
            return Err(MailError::Protocol("expected '\"'"));
        }
        let mut out = Vec::new();
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                if self.pos >= self.data.len() {
                    return Err(MailError::Protocol("unterminated quote escape"));
                }
                out.push(self.data[self.pos]);
                self.pos += 1;
            } else {
                out.push(b);
            }
        }
        Err(MailError::Protocol("unterminated quoted string"))
    }

    fn read_literal(&mut self) -> Result<Vec<u8>, MailError> {
        if !self.consume_byte(b'{') {
            return Err(MailError::Protocol("expected '{'"));
        }
        let start = self.pos;
        while self.pos < self.data.len() && self.data[self.pos] != b'}' {
            self.pos += 1;
        }
        if self.pos >= self.data.len() {
            return Err(MailError::Protocol("unterminated literal length"));
        }
        let raw_digits = self.data[start..self.pos].strip_suffix(b"+").unwrap_or(&self.data[start..self.pos]);
        let len_s = core::str::from_utf8(raw_digits).map_err(|_| MailError::Protocol("bad literal count"))?;
        let n = len_s.parse::<usize>().map_err(|_| MailError::Protocol("bad literal count"))?;
        self.pos += 1; // '}'
        if self.peek() == Some(b'\r') {
            self.pos += 1;
        }
        if !self.consume_byte(b'\n') {
            return Err(MailError::Protocol("literal count not followed by LF"));
        }
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or(MailError::Protocol("truncated literal payload"))?;
        let bytes = self.data[self.pos..end].to_vec();
        self.pos = end;
        Ok(bytes)
    }

    /// Reads IMAP `nstring` (`NIL` | quoted | literal).
    fn read_nstring(&mut self) -> Result<Option<Vec<u8>>, MailError> {
        self.skip_spaces();
        if self.consume_nil() {
            return Ok(None);
        }
        match self.peek() {
            Some(b'"') => self.read_quoted().map(Some),
            Some(b'{') => self.read_literal().map(Some),
            _ => Err(MailError::Protocol("expected NIL, quoted string or literal")),
        }
    }

    /// Reads IMAP `astring` (quoted | literal | atom).
    fn read_astring(&mut self) -> Result<Vec<u8>, MailError> {
        self.skip_spaces();
        match self.peek() {
            Some(b'"') => self.read_quoted(),
            Some(b'{') => self.read_literal(),
            _ => self
                .read_atom_bytes()
                .map(|b| b.to_vec())
                .ok_or(MailError::Protocol("expected astring")),
        }
    }

    fn read_atom_list(&mut self) -> Result<Vec<String>, MailError> {
        self.skip_spaces();
        if !self.consume_byte(b'(') {
            return Err(MailError::Protocol("expected '(' for flag/attribute list"));
        }
        let mut items = Vec::new();
        loop {
            self.skip_spaces();
            if self.consume_byte(b')') || self.is_eof() {
                break;
            }
            if let Some(a) = self.read_atom_bytes() {
                items.push(html::sanitize_inline(&String::from_utf8_lossy(a)));
            } else {
                break;
            }
        }
        Ok(items)
    }

    fn skip_sexp(&mut self, depth: usize) -> Result<(), MailError> {
        if depth > 32 {
            return Err(MailError::Protocol("excessive parenthesized depth in IMAP response"));
        }
        self.skip_spaces();
        match self.peek() {
            Some(b'"') => {
                let _ = self.read_quoted()?;
            }
            Some(b'{') => {
                let _ = self.read_literal()?;
            }
            Some(b'(') => {
                self.pos += 1;
                loop {
                    self.skip_spaces();
                    if self.consume_byte(b')') || self.is_eof() {
                        break;
                    }
                    self.skip_sexp(depth + 1)?;
                }
            }
            // A line end inside parentheses is no atom: a caller that asks until `)` would ask forever (500-ASR-0019).
            _ => {
                if self.read_atom_bytes().is_none() && !matches!(self.peek(), None | Some(b')')) {
                    return Err(MailError::Protocol("a line end inside a parenthesized list"));
                }
            }
        }
        Ok(())
    }
}

fn validate_tag(tag: &str) -> Result<(), MailError> {
    if tag.is_empty() || tag.len() > 16 || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return Err(MailError::InvalidArgument("invalid IMAP tag"));
    }
    Ok(())
}

/// Quotes an IMAP string (`"..."`), rejecting embedded CR, LF, NUL, or non-ASCII bytes that would require a literal.
pub fn imap_quote(s: &str) -> Result<String, MailError> {
    if s.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n' || b >= 0x80) {
        return Err(MailError::InvalidArgument("IMAP quoted string must be 7-bit without CR/LF/NUL"));
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        if ch == '\\' || ch == '"' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    Ok(out)
}

pub fn imap_capability(tag: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    Ok(format!("{tag} CAPABILITY\r\n"))
}

pub fn imap_authenticate(tag: &str, method: AuthMethod, initial_b64: Option<&str>) -> Result<String, MailError> {
    validate_tag(tag)?;
    if let Some(ir) = initial_b64 {
        if ir.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
            return Err(MailError::InvalidArgument("invalid SASL initial response"));
        }
        Ok(format!("{tag} AUTHENTICATE {} {ir}\r\n", method.sasl_name()))
    } else {
        Ok(format!("{tag} AUTHENTICATE {}\r\n", method.sasl_name()))
    }
}

pub fn imap_list(tag: &str, reference: &str, pattern: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    Ok(format!("{tag} LIST {} {}\r\n", imap_quote(reference)?, imap_quote(pattern)?))
}

pub fn imap_select(tag: &str, mailbox: &str, read_only: bool) -> Result<String, MailError> {
    validate_tag(tag)?;
    let verb = if read_only { "EXAMINE" } else { "SELECT" };
    Ok(format!("{tag} {verb} {}\r\n", imap_quote(mailbox)?))
}

pub fn imap_status(tag: &str, mailbox: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    Ok(format!(
        "{tag} STATUS {} (MESSAGES UNSEEN UIDNEXT UIDVALIDITY)\r\n",
        imap_quote(mailbox)?
    ))
}

pub fn imap_uid_search_all(tag: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    Ok(format!("{tag} UID SEARCH ALL\r\n"))
}

pub fn imap_uid_search_text(tag: &str, query: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    Ok(format!("{tag} UID SEARCH TEXT {}\r\n", imap_quote(query)?))
}

fn validate_uid_set(uid_set: &str) -> Result<(), MailError> {
    if uid_set.is_empty()
        || !uid_set
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b',' | b':' | b'*'))
    {
        return Err(MailError::InvalidArgument("invalid IMAP UID sequence set"));
    }
    Ok(())
}

pub fn imap_uid_fetch_envelopes(tag: &str, uid_set: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    validate_uid_set(uid_set)?;
    Ok(format!(
        "{tag} UID FETCH {uid_set} (UID FLAGS RFC822.SIZE ENVELOPE)\r\n"
    ))
}

pub fn imap_uid_fetch_body(tag: &str, uid: u32, peek: bool) -> Result<String, MailError> {
    validate_tag(tag)?;
    let attr = if peek { "BODY.PEEK[]" } else { "BODY[]" };
    Ok(format!("{tag} UID FETCH {uid} (UID FLAGS RFC822.SIZE ENVELOPE {attr})\r\n"))
}

pub fn imap_uid_store_flags(tag: &str, uid_set: &str, add: bool, flag: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    validate_uid_set(uid_set)?;
    if flag.is_empty() || !flag.bytes().all(|b| (0x21..=0x7E).contains(&b) && !matches!(b, b'(' | b')' | b'"' | b'{')) {
        return Err(MailError::InvalidArgument("invalid IMAP flag"));
    }
    let op = if add { "+FLAGS.SILENT" } else { "-FLAGS.SILENT" };
    Ok(format!("{tag} UID STORE {uid_set} {op} ({flag})\r\n"))
}

pub fn imap_uid_move(tag: &str, uid_set: &str, dest_mailbox: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    validate_uid_set(uid_set)?;
    Ok(format!("{tag} UID MOVE {uid_set} {}\r\n", imap_quote(dest_mailbox)?))
}

pub fn imap_append_start(tag: &str, mailbox: &str, flags: &[&str], literal_len: usize) -> Result<String, MailError> {
    validate_tag(tag)?;
    let mut flag_list = String::new();
    for (idx, f) in flags.iter().enumerate() {
        if f.is_empty() || !f.bytes().all(|b| (0x21..=0x7E).contains(&b) && !matches!(b, b'(' | b')' | b'"' | b'{')) {
            return Err(MailError::InvalidArgument("invalid APPEND flag"));
        }
        if idx > 0 {
            flag_list.push(' ');
        }
        flag_list.push_str(f);
    }
    if flag_list.is_empty() {
        Ok(format!("{tag} APPEND {} {{{literal_len}}}\r\n", imap_quote(mailbox)?))
    } else {
        Ok(format!(
            "{tag} APPEND {} ({flag_list}) {{{literal_len}}}\r\n",
            imap_quote(mailbox)?
        ))
    }
}

pub fn imap_logout(tag: &str) -> Result<String, MailError> {
    validate_tag(tag)?;
    Ok(format!("{tag} LOGOUT\r\n"))
}

// ============================================================================
// RFC 6409 SMTP Submission over Implicit TLS (port 465) framing & builders
// ============================================================================

/// One complete single- or multi-line SMTP reply (`250-...` followed by `250 ...`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmtpReply {
    pub code: u16,
    pub lines: Vec<String>,
}

impl SmtpReply {
    pub fn is_positive_completion(&self) -> bool {
        (200..300).contains(&self.code)
    }

    pub fn is_positive_intermediate(&self) -> bool {
        (300..400).contains(&self.code)
    }

    pub fn summary(&self) -> String {
        if self.lines.is_empty() {
            format!("SMTP {}", self.code)
        } else {
            format!("SMTP {} {}", self.code, self.lines.join("; "))
        }
    }
}

/// Parsed `EHLO` extensions advertised by an RFC 6409 submission server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SmtpCapabilities {
    pub auth_mechanisms: Vec<String>,
    pub max_size: Option<u64>,
    pub eight_bit_mime: bool,
}

impl SmtpCapabilities {
    pub fn from_ehlo(reply: &SmtpReply) -> Self {
        let mut caps = Self::default();
        for line in reply.lines.iter().skip(1) {
            let trimmed = line.trim();
            let upper = trimmed.to_ascii_uppercase();
            if let Some(rest) = upper.strip_prefix("AUTH ").or_else(|| upper.strip_prefix("AUTH=")) {
                for mech in rest.split_ascii_whitespace() {
                    if !caps.auth_mechanisms.iter().any(|m| m == mech) {
                        caps.auth_mechanisms.push(mech.to_string());
                    }
                }
            } else if let Some(rest) = upper.strip_prefix("SIZE") {
                let s = rest.trim();
                if let Ok(sz) = s.parse::<u64>() {
                    caps.max_size = Some(sz);
                }
            } else if upper == "8BITMIME" {
                caps.eight_bit_mime = true;
            }
        }
        caps
    }
}

/// Streaming multi-line SMTP reply parser, safe when split at any byte boundary.
pub struct SmtpStream {
    buf: Vec<u8>,
    max_frame: usize,
    pending_code: Option<u16>,
    pending_lines: Vec<String>,
}

impl SmtpStream {
    pub fn new(max_frame: usize) -> Self {
        Self {
            buf: Vec::new(),
            max_frame: max_frame.max(1024),
            pending_code: None,
            pending_lines: Vec::new(),
        }
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<SmtpReply>, MailError> {
        if self.buf.len().saturating_add(chunk.len()) > self.max_frame {
            return Err(MailError::TooLarge);
        }
        self.buf.extend_from_slice(chunk);
        let mut replies = Vec::new();

        while let Some(nl_idx) = self.buf.iter().position(|&b| b == b'\n') {
            let raw_line = &self.buf[..nl_idx];
            let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
            if line.len() < 3 || !line[..3].iter().all(u8::is_ascii_digit) {
                return Err(MailError::Protocol("malformed SMTP reply code"));
            }
            let code = core::str::from_utf8(&line[..3])
                .ok()
                .and_then(|s| s.parse::<u16>().ok())
                .ok_or(MailError::Protocol("malformed SMTP reply code"))?;
            let sep = line.get(3).copied().unwrap_or(b' ');
            if sep != b' ' && sep != b'-' {
                return Err(MailError::Protocol("malformed SMTP reply separator"));
            }
            if let Some(prev) = self.pending_code {
                if prev != code {
                    return Err(MailError::Protocol("mismatched code in multi-line SMTP reply"));
                }
            } else {
                self.pending_code = Some(code);
            }
            let text = if line.len() > 4 {
                html::sanitize_inline(&String::from_utf8_lossy(&line[4..]))
            } else {
                String::new()
            };
            self.pending_lines.push(text);
            self.buf.drain(..nl_idx + 1);

            if sep == b' ' {
                let finished = SmtpReply {
                    code,
                    lines: core::mem::take(&mut self.pending_lines),
                };
                self.pending_code = None;
                replies.push(finished);
            } else if self.pending_lines.len() > 64 {
                return Err(MailError::TooLarge);
            }
        }
        Ok(replies)
    }
}

pub fn smtp_ehlo(client_domain: &str) -> Result<String, MailError> {
    if client_domain.is_empty()
        || client_domain.len() > 253
        || !client_domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'[' | b']'))
    {
        return Err(MailError::InvalidArgument("invalid EHLO domain"));
    }
    Ok(format!("EHLO {client_domain}\r\n"))
}

pub fn smtp_auth(method: AuthMethod, initial_b64: Option<&str>) -> Result<String, MailError> {
    if let Some(ir) = initial_b64 {
        if ir.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
            return Err(MailError::InvalidArgument("invalid SMTP AUTH initial response"));
        }
        Ok(format!("AUTH {} {ir}\r\n", method.sasl_name()))
    } else {
        Ok(format!("AUTH {}\r\n", method.sasl_name()))
    }
}

pub fn smtp_mail_from(addr: &str, size: Option<usize>) -> Result<String, MailError> {
    if !mime::is_valid_email_addr(addr) {
        return Err(MailError::InvalidArgument("invalid MAIL FROM address"));
    }
    match size {
        Some(sz) => Ok(format!("MAIL FROM:<{addr}> SIZE={sz}\r\n")),
        None => Ok(format!("MAIL FROM:<{addr}>\r\n")),
    }
}

pub fn smtp_rcpt_to(addr: &str) -> Result<String, MailError> {
    if !mime::is_valid_email_addr(addr) {
        return Err(MailError::InvalidArgument("invalid RCPT TO address"));
    }
    Ok(format!("RCPT TO:<{addr}>\r\n"))
}

pub fn smtp_data() -> &'static str {
    "DATA\r\n"
}

pub fn smtp_quit() -> &'static str {
    "QUIT\r\n"
}

/// Applies RFC 5321 §4.5.2 leading-dot transparency (`..`) and appends the terminating `\r\n.\r\n` sequence.
pub fn smtp_dot_stuff(raw_message: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw_message.len() + 32);
    for (idx, raw_line) in raw_message.split(|&b| b == b'\n').enumerate() {
        // Ignore the empty slice after a trailing `\n`.
        if idx > 0 && raw_line.is_empty() && raw_message.ends_with(b"\n") {
            break;
        }
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        if line.starts_with(b".") {
            out.push(b'.');
        }
        out.extend_from_slice(line);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b".\r\n");
    out
}
