//! MIND Core's micro-messenger protocol, `mmp/2` (950-COM-0001, 950-COM-0014;
//! `issues/950-our-own-micro-messenger.md`).
//! Shared by `msg` on MIND Core (`no_std` + `alloc`), `tools/msgd` on Linux, host tests and decoder fuzzers.
//!
//! `mmp/2` supersedes `mmp/1` (`MC-12.4`): `/mmp/1/*` paths and `"version":"mmp/1"` payloads are refused explicitly by
//! name (`"mmp/1 is superseded by mmp/2 (MC-12.4)"`). Every message on the wire carries an opaque `e2ee::CipherEnvelope`
//! (`X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305` for two-account messages and up-to-32-member room sender keys), so
//! `msgd` stores and relays only ciphertext it cannot decrypt (`950` §4).
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod e2ee;
pub mod json;
pub mod sign;
pub mod wire;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

/// The protocol name and version, carried in paths (`/mmp/2/...`) and every JSON payload (`"version":"mmp/2"`).
pub const VERSION: &str = "mmp/2";
/// The URL path prefix for `mmp/2`.
pub const PREFIX: &str = "/mmp/2/";
/// Longest account or room name in bytes.
pub const NAME_MAX: usize = 32;
/// Shortest and longest invitation token in bytes.
pub const INVITE_MIN: usize = 16;
pub const INVITE_MAX: usize = 128;
/// Longest client message identifier for idempotent sends (`MC-6.6`).
pub const CLIENT_ID_MAX: usize = 64;
/// Longest decrypted UTF-8 message body in bytes.
pub const TEXT_MAX: usize = 4096;
/// Shortest and longest AEAD ciphertext body (`plaintext + 16-byte Poly1305 tag`).
pub const CIPHERTEXT_MIN: usize = 1 + e2ee::AEAD_TAG_LEN;
pub const CIPHERTEXT_MAX: usize = TEXT_MAX + e2ee::AEAD_TAG_LEN;
/// Stated size bounds for end-to-end encrypted small files through the `msgd` blob store (`950-COM-0016`, `950` §4):
/// `1..=262_144` bytes (256 KiB) plaintext, `17..=262_160` bytes `ChaCha20-Poly1305` ciphertext.
pub const MIN_FILE_PLAIN_BYTES: usize = 1;
pub const MAX_FILE_PLAIN_BYTES: usize = 262_144;
pub const MIN_FILE_CIPHER_BYTES: usize = MIN_FILE_PLAIN_BYTES + e2ee::AEAD_TAG_LEN;
pub const MAX_FILE_CIPHER_BYTES: usize = MAX_FILE_PLAIN_BYTES + e2ee::AEAD_TAG_LEN;
/// Maximum sanitized UTF-8 filename length and ASCII MIME type length inside an E2EE file descriptor (`MC-11.5`).
pub const FILE_NAME_MAX: usize = 128;
pub const FILE_MIME_MAX: usize = 64;
/// Maximum number of members in a room.
pub const ROOM_MEMBERS_MAX: usize = 32;
/// Maximum contacts returned or held per account.
pub const CONTACTS_MAX: usize = 256;
/// Maximum messages returned in one history page.
pub const HISTORY_PAGE_MAX: usize = 100;
/// Maximum events returned in one long-poll batch.
pub const EVENTS_BATCH_MAX: usize = 100;
/// Bound on one Server-Sent Event line or data payload.
pub const SSE_EVENT_MAX: usize = 16 * 1024;
/// Explicit `mmp/2` end-to-end encryption & metadata statement (`MC-12.3`).
pub const E2EE_STATEMENT: &str =
    "mmp/2 uses X25519 + ChaCha20-Poly1305 end-to-end encryption over TLS 1.3 (msgd stores only opaque ciphertext; verify peer keys via `msg safety` / `msg verify`; server sees routing metadata, MC-12.3).";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Any version other than `mmp/2`, refused explicitly by name (`MC-12.4`).
    UnsupportedVersion(String),
    NotMmpPath,
    InvalidAccountName,
    InvalidRoomName,
    InvalidTarget,
    InvalidInviteToken,
    InvalidClientId,
    EmptyText,
    TextTooLong(usize),
    TextControlChar,
    EmptyFile,
    FileTooLarge(usize),
    InvalidFilename,
    InvalidMimeType,
    BlobHashMismatch,
    EmptyRoomMembers,
    TooManyRoomMembers(usize),
    DuplicateRoomMember,
    InvalidHex(&'static str),
    InvalidSignature,
    InvalidPrekeySignature,
    DecryptionFailed,
    MissingField(&'static str),
    InvalidField(&'static str),
    InvalidSse,
    Json(json::Error),
}

impl From<json::Error> for Error {
    fn from(e: json::Error) -> Self {
        Error::Json(e)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnsupportedVersion(v) if v == "mmp/1" => {
                write!(f, "mmp/1 is superseded by mmp/2 (MC-12.4)")
            }
            Error::UnsupportedVersion(v) => write!(
                f,
                "unsupported protocol version {}: mmp/1 is superseded by mmp/2; only {} is supported (MC-12.4)",
                v, VERSION
            ),
            Error::NotMmpPath => write!(f, "path is outside /mmp/"),
            Error::InvalidAccountName => write!(
                f,
                "account name must be 1..={} lower-case ASCII letters, digits, '_' or '-', starting with a letter",
                NAME_MAX
            ),
            Error::InvalidRoomName => write!(
                f,
                "room name must be 1..={} lower-case ASCII letters, digits, '_' or '-', starting with a letter",
                NAME_MAX
            ),
            Error::InvalidTarget => write!(f, "target must be an account name or #<room>"),
            Error::InvalidInviteToken => write!(
                f,
                "invitation token must be {}..={} printable ASCII bytes without spaces",
                INVITE_MIN, INVITE_MAX
            ),
            Error::InvalidClientId => write!(
                f,
                "client_id must be 1..={} ASCII letters, digits, '_', '-' or '.'",
                CLIENT_ID_MAX
            ),
            Error::EmptyText => write!(f, "message text must not be empty"),
            Error::TextTooLong(n) => {
                write!(f, "message text is {} bytes, over the {}-byte limit", n, TEXT_MAX)
            }
            Error::TextControlChar => {
                write!(f, "message text contains a forbidden control character (MC-11.5)")
            }
            Error::EmptyFile => write!(f, "file attachment must not be empty"),
            Error::FileTooLarge(n) => write!(
                f,
                "file is {} bytes, over the {}-byte (256 KiB) limit",
                n, MAX_FILE_PLAIN_BYTES
            ),
            Error::InvalidFilename => write!(
                f,
                "filename must be 1..={} sanitized UTF-8 basename bytes without path separators or controls (MC-11.5)",
                FILE_NAME_MAX
            ),
            Error::InvalidMimeType => write!(
                f,
                "MIME type must be 1..={} ASCII type/subtype characters",
                FILE_MIME_MAX
            ),
            Error::BlobHashMismatch => {
                write!(f, "encrypted blob SHA-256 does not match expected digest")
            }
            Error::EmptyRoomMembers => write!(f, "room must have at least 1 member"),
            Error::TooManyRoomMembers(n) => write!(
                f,
                "room lists {} members, over the {}-member limit",
                n, ROOM_MEMBERS_MAX
            ),
            Error::DuplicateRoomMember => write!(f, "room member listed more than once"),
            Error::InvalidHex(field) => {
                write!(f, "{} is not canonical lower-case hex of the required length", field)
            }
            Error::InvalidSignature => write!(f, "Ed25519 challenge signature verification failed"),
            Error::InvalidPrekeySignature => {
                write!(f, "Ed25519 signature over X25519 prekey failed verification")
            }
            Error::DecryptionFailed => {
                write!(f, "E2EE ChaCha20-Poly1305 authentication or X25519 unwrap failed")
            }
            Error::MissingField(field) => write!(f, "missing required field '{}'", field),
            Error::InvalidField(field) => write!(f, "invalid value for field '{}'", field),
            Error::InvalidSse => write!(f, "malformed Server-Sent Event frame"),
            Error::Json(e) => write!(f, "invalid JSON ({:?})", e),
        }
    }
}

/// Checks a request URL path against `mmp/2` and returns the route after `/mmp/2/` (without any query string).
/// Any `/mmp/1/...` or other `/mmp/<version>/...` path is refused with `Error::UnsupportedVersion` naming it (`MC-12.4`).
pub fn check_path(path_or_target: &str) -> Result<&str, Error> {
    let path = path_or_target.split('?').next().unwrap_or(path_or_target);
    let Some(rest) = path.strip_prefix("/mmp/") else {
        return Err(Error::NotMmpPath);
    };
    let (seg, tail) = match rest.split_once('/') {
        Some((s, t)) => (s, Some(t)),
        None => (rest, None),
    };
    if seg.is_empty() {
        return Err(Error::UnsupportedVersion(String::from("mmp/")));
    }
    if seg != "2" {
        let mut named = String::from("mmp/");
        for ch in seg.chars().take(32) {
            if ch.is_ascii_graphic() {
                named.push(ch);
            }
        }
        return Err(Error::UnsupportedVersion(named));
    }
    match tail {
        Some(route) if !route.is_empty() => Ok(route),
        _ => Err(Error::InvalidField("route")),
    }
}

/// Refuses any protocol version string other than `"mmp/2"` by name (`MC-12.4`).
pub fn check_version(version: &str) -> Result<(), Error> {
    if version == VERSION {
        return Ok(());
    }
    let clean: String = version
        .chars()
        .filter(|c| c.is_ascii_graphic() || *c == ' ')
        .take(48)
        .collect();
    Err(Error::UnsupportedVersion(if clean.is_empty() {
        String::from("<empty>")
    } else {
        clean
    }))
}

fn valid_ident(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty()
        && b.len() <= NAME_MAX
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

/// Checks an account name: `1..=32` bytes, `[a-z][a-z0-9_-]*`.
pub fn validate_account_name(name: &str) -> Result<(), Error> {
    if valid_ident(name) {
        Ok(())
    } else {
        Err(Error::InvalidAccountName)
    }
}

/// Checks a room name (without leading `#`): `1..=32` bytes, `[a-z][a-z0-9_-]*`.
pub fn validate_room_name(name: &str) -> Result<(), Error> {
    if valid_ident(name) {
        Ok(())
    } else {
        Err(Error::InvalidRoomName)
    }
}

/// Checks an invitation token: `16..=128` printable ASCII bytes (`0x21..=0x7e`).
pub fn validate_invite_token(token: &str) -> Result<(), Error> {
    let b = token.as_bytes();
    if (INVITE_MIN..=INVITE_MAX).contains(&b.len()) && b.iter().all(|c| (0x21..=0x7e).contains(c)) {
        Ok(())
    } else {
        Err(Error::InvalidInviteToken)
    }
}

/// Checks a client message identifier (`MC-6.6`): `1..=64` ASCII `[A-Za-z0-9_.-]`.
pub fn validate_client_id(id: &str) -> Result<(), Error> {
    let b = id.as_bytes();
    if !b.is_empty()
        && b.len() <= CLIENT_ID_MAX
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(*c, b'_' | b'-' | b'.'))
    {
        Ok(())
    } else {
        Err(Error::InvalidClientId)
    }
}

/// Checks a UTF-8 message body: `1..=4096` bytes, no C0/DEL/C1 control characters other than `\n` and `\t` (`MC-11.5`).
pub fn validate_text(text: &str) -> Result<(), Error> {
    if text.is_empty() {
        return Err(Error::EmptyText);
    }
    if text.len() > TEXT_MAX {
        return Err(Error::TextTooLong(text.len()));
    }
    for ch in text.chars() {
        let code = ch as u32;
        if (code < 0x20 && ch != '\n' && ch != '\t') || (0x7f..=0x9f).contains(&code) {
            return Err(Error::TextControlChar);
        }
    }
    Ok(())
}

/// An addressee or conversation peer: a direct account (`"bob"`) or a room (`"#ops"`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Account(String),
    Room(String),
}

impl Target {
    pub fn parse(wire: &str) -> Result<Self, Error> {
        if let Some(room) = wire.strip_prefix('#') {
            validate_room_name(room)?;
            Ok(Target::Room(String::from(room)))
        } else {
            validate_account_name(wire).map_err(|_| Error::InvalidTarget)?;
            Ok(Target::Account(String::from(wire)))
        }
    }

    pub fn to_wire(&self) -> String {
        match self {
            Target::Account(a) => a.clone(),
            Target::Room(r) => format!("#{}", r),
        }
    }
}

/// Canonical server conversation identifier for `me` talking with `target`:
/// `"dm:<a>:<b>"` (with `a <= b`) for two accounts, or `"#<room>"` for a room.
pub fn conversation_id(me: &str, target: &Target) -> Result<String, Error> {
    validate_account_name(me)?;
    match target {
        Target::Account(peer) => {
            validate_account_name(peer)?;
            if me <= peer.as_str() {
                Ok(format!("dm:{}:{}", me, peer))
            } else {
                Ok(format!("dm:{}:{}", peer, me))
            }
        }
        Target::Room(room) => {
            validate_room_name(room)?;
            Ok(format!("#{}", room))
        }
    }
}

/// Validates a canonical conversation ID (`"dm:<a>:<b>"` with `a <= b`, or `"#<room>"`).
pub fn validate_conversation_id(conv: &str) -> Result<(), Error> {
    if let Some(room) = conv.strip_prefix('#') {
        return validate_room_name(room);
    }
    let Some(rest) = conv.strip_prefix("dm:") else {
        return Err(Error::InvalidField("conversation"));
    };
    let Some((a, b)) = rest.split_once(':') else {
        return Err(Error::InvalidField("conversation"));
    };
    validate_account_name(a).map_err(|_| Error::InvalidField("conversation"))?;
    validate_account_name(b).map_err(|_| Error::InvalidField("conversation"))?;
    if a <= b {
        Ok(())
    } else {
        Err(Error::InvalidField("conversation"))
    }
}

/// Parses a `/mmp/2/blobs/<sha256_hex>` route suffix (`"blobs/<64-lower-hex>"`) into a 32-byte SHA-256 digest.
pub fn parse_blob_route(route: &str) -> Result<[u8; 32], Error> {
    let Some(hex_part) = route.strip_prefix("blobs/") else {
        return Err(Error::InvalidField("route"));
    };
    if hex_part.contains('/') {
        return Err(Error::InvalidField("blob_sha256"));
    }
    parse_hex32(hex_part).ok_or(Error::InvalidHex("blob_sha256"))
}

/// Returns true for Unicode bidirectional override/isolate/mark characters (`MC-11.5`).
pub fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFEFF
    )
}

/// Sanitizes an untrusted path or filename into a safe basename (`1..=128` UTF-8 bytes, stripping directory prefixes,
/// leading dots, `/`, `\`, `..`, NUL, C0/DEL/C1 controls, and Unicode bidi controls, `MC-11.5`).
pub fn sanitize_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .trim();
    let mut cleaned = String::with_capacity(base.len().min(FILE_NAME_MAX));
    for ch in base.chars() {
        let code = ch as u32;
        if ch == '/' || ch == '\\' || code <= 0x1f || (0x7f..=0x9f).contains(&code) || is_bidi_control(ch) {
            continue;
        }
        cleaned.push(ch);
    }
    let trimmed_dots = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed_dots.is_empty() {
        return String::from("attachment.bin");
    }
    let mut collapsed = String::from(trimmed_dots);
    while collapsed.contains("..") {
        collapsed = collapsed.replace("..", "_");
    }
    let trimmed = collapsed.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() {
        return String::from("attachment.bin");
    }
    let mut out = String::with_capacity(trimmed.len().min(FILE_NAME_MAX));
    for ch in trimmed.chars() {
        if out.len() + ch.len_utf8() > FILE_NAME_MAX {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() || out == "." || out == ".." {
        String::from("attachment.bin")
    } else {
        out
    }
}

/// Validates an already-sanitized attachment filename (`1..=128` UTF-8 bytes, no path traversal, leading `.`, or controls).
pub fn validate_sanitized_filename(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name.len() > FILE_NAME_MAX
        || name.starts_with('.')
        || name.contains("..")
    {
        return Err(Error::InvalidFilename);
    }
    for ch in name.chars() {
        let code = ch as u32;
        if ch == '/' || ch == '\\' || code <= 0x1f || (0x7f..=0x9f).contains(&code) || is_bidi_control(ch) {
            return Err(Error::InvalidFilename);
        }
    }
    Ok(())
}

/// Validates a simple ASCII `type/subtype` MIME string (`1..=64` bytes).
pub fn validate_mime_type(mime: &str) -> Result<(), Error> {
    let Some((ty, sub)) = mime.split_once('/') else {
        return Err(Error::InvalidMimeType);
    };
    let ok_tok = |s: &str| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'-' | b'.' | b'+' | b'_')
            })
    };
    if mime.len() <= FILE_MIME_MAX && !sub.contains('/') && ok_tok(ty) && ok_tok(sub) {
        Ok(())
    } else {
        Err(Error::InvalidMimeType)
    }
}

/// Maps common file extensions to canonical lowercase MIME types without inspecting content.
pub fn guess_mime_type(filename: &str) -> &'static str {
    let ext = filename.rsplit('.').next().unwrap_or("");
    if ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("log") || ext.eq_ignore_ascii_case("md") {
        "text/plain"
    } else if ext.eq_ignore_ascii_case("json") {
        "application/json"
    } else if ext.eq_ignore_ascii_case("pdf") {
        "application/pdf"
    } else if ext.eq_ignore_ascii_case("png") {
        "image/png"
    } else if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        "image/jpeg"
    } else if ext.eq_ignore_ascii_case("tar") {
        "application/x-tar"
    } else if ext.eq_ignore_ascii_case("gz") {
        "application/gzip"
    } else {
        "application/octet-stream"
    }
}

/// Human-readable byte size (`"512 B"`, `"14.2 KB"`, `"256.0 KB"`).
pub fn format_byte_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        let tenths = (bytes * 10 + 512) / 1024;
        format!("{}.{} KB", tenths / 10, tenths % 10)
    }
}

/// Lower-case hex encoding.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 15) as usize] as char);
    }
    out
}

/// Strict lower-case hex decoding into fixed-size buffer `out`.
pub fn parse_hex(text: &str, out: &mut [u8]) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != out.len() * 2 {
        return false;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    for (i, pair) in bytes.chunks_exact(2).enumerate() {
        let (Some(h), Some(l)) = (digit(pair[0]), digit(pair[1])) else {
            return false;
        };
        out[i] = (h << 4) | l;
    }
    true
}

pub fn parse_hex_fixed<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = [0u8; N];
    parse_hex(text, &mut out).then_some(out)
}

pub fn parse_hex_vec(text: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 || bytes.len() / 2 > max_bytes {
        return None;
    }
    let mut out = alloc::vec![0u8; bytes.len() / 2];
    parse_hex(text, &mut out).then_some(out)
}

pub fn parse_hex8(text: &str) -> Option<[u8; 8]> {
    parse_hex_fixed::<8>(text)
}

pub fn parse_hex12(text: &str) -> Option<[u8; 12]> {
    parse_hex_fixed::<12>(text)
}

pub fn parse_hex16(text: &str) -> Option<[u8; 16]> {
    parse_hex_fixed::<16>(text)
}

pub fn parse_hex32(text: &str) -> Option<[u8; 32]> {
    parse_hex_fixed::<32>(text)
}

pub fn parse_hex48(text: &str) -> Option<[u8; 48]> {
    parse_hex_fixed::<48>(text)
}

pub fn parse_hex64(text: &str) -> Option<[u8; 64]> {
    parse_hex_fixed::<64>(text)
}

pub fn parse_hex72(text: &str) -> Option<[u8; 72]> {
    parse_hex_fixed::<72>(text)
}
