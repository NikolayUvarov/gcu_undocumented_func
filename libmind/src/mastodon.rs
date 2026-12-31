//! Mastodon / Fediverse client protocol (`#![no_std]` + `alloc`, 254-COM-0012,
//! `issues/254-mastodon-text-client.md`):
//! - OAuth 2.0 + RFC 7636 PKCE (`S256` `code_challenge`, `/api/v1/apps`, `/oauth/authorize`, `/oauth/token`,
//!   `/oauth/revoke`) and strict bearer-token redaction (`MC-10.3`, `MC-11.9`);
//! - `parse.wit`-compatible flat JSON decoders (`MC-11.11`) for `Instance` (`/api/v2/instance` & `/api/v1/instance`),
//!   `Account`, `Relationship`, `Status` (with `spoiler_text` CW, boosted `reblog`, `MediaAttachment` placeholders,
//!   `Poll`, `:shortcode:` custom emoji, and safe `libmind::html` reduction `MC-11.5`), `StatusContext`,
//!   `Notification` (`/api/v2/notifications` grouped & `/api/v1/notifications` array), and `SearchResults`;
//! - HTTP `Link` header cursor extraction (`rel="next"` `max_id` / `rel="prev"` `min_id`, never guessing IDs);
//! - `POST /api/v1/statuses` with `Idempotency-Key` (`MC-6.6`), `PUT` edit, and `POST /api/v2/media` multipart upload;
//! - Server-Sent Events (`/api/v1/streaming`) framer over `mind::sse::Stream` (`update`, `status.update`,
//!   `notification`, `delete`).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use crate::font16;
use crate::html::{self, HtmlLink, LinkStyle};
use crate::http::{Error as HttpError, Source};
use crate::json::{self, Kind};
use crate::multipart::{Multipart, Part};
use crate::sha256;
use crate::sse;

/// Default Mastodon post character limit when an instance does not advertise `max_characters`.
pub const DEFAULT_MAX_CHARS: usize = 500;
/// Default maximum media attachments per status.
pub const MAX_MEDIA_IDS: usize = 4;
/// Maximum poll choices per status.
pub const MAX_POLL_OPTIONS: usize = 4;
/// Out-of-band redirect URI for console OAuth 2.0 PKCE authorization (`issues/254` §1).
pub const OOB_REDIRECT_URI: &str = "urn:ietf:wg:oauth:2.0:oob";
/// Least-privilege scopes requested when registering `mast` as an OAuth client.
pub const DEFAULT_SCOPES: &str = "read write follow push";
/// Upper bound on one SSE event payload from `/api/v1/streaming` (`parse.wit` JSON input ceiling).
pub const STREAM_EVENT_MAX: usize = 16_384;

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MastError {
    InvalidToken(&'static str),
    InvalidInstance(&'static str),
    InvalidText(&'static str),
    InvalidParam(&'static str),
    Multipart,
}

impl MastError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidToken(s)
            | Self::InvalidInstance(s)
            | Self::InvalidText(s)
            | Self::InvalidParam(s) => s,
            Self::Multipart => "invalid multipart form field or file boundary collision",
        }
    }
}

/// Decoded error or refusal from a Mastodon HTTP/JSON response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    Api {
        error: String,
        description: String,
    },
    Malformed(&'static str),
}

// ============================================================================
// Token validation, redaction (`MC-10.3`), PKCE S256, and text sanitization
// ============================================================================

/// Validates an OAuth bearer token or authorization code before storing in `keystore` or sending in headers.
pub fn validate_token(raw: &str) -> Result<String, MastError> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(MastError::InvalidToken("OAuth token cannot be empty"));
    }
    if t.len() > 512 {
        return Err(MastError::InvalidToken("OAuth token exceeds 512 bytes"));
    }
    if t.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
        return Err(MastError::InvalidToken(
            "OAuth token contains whitespace or control characters",
        ));
    }
    Ok(String::from(t))
}

/// Scrubs any explicit `token`, `Bearer <secret>` header fragment, or `access_token=<secret>` query parameter so
/// OAuth secrets never appear in logs, error lines or UI notices (`MC-10.3`).
pub fn redact_token(text: &str, token: Option<&str>) -> String {
    let mut work = match token.map(str::trim).filter(|t| !t.is_empty()) {
        Some(tok) => text.replace(tok, "<REDACTED>"),
        None => String::from(text),
    };
    work = scrub_after_prefix(&work, "Bearer ", "Bearer <REDACTED>");
    work = scrub_after_prefix(&work, "bearer ", "Bearer <REDACTED>");
    work = scrub_after_prefix(&work, "access_token=", "access_token=<REDACTED>");
    work
}

fn scrub_after_prefix(input: &str, prefix: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(prefix) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + prefix.len()..];
        if after.starts_with("<REDACTED>") {
            out.push_str(prefix);
            rest = after;
            continue;
        }
        let end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ',' | ';' | ')' | ']' | '>')
            })
            .unwrap_or(after.len());
        if end > 0 {
            out.push_str(replacement);
            rest = &after[end..];
        } else {
            out.push_str(prefix);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Encodes raw bytes as RFC 4648 §5 URL-safe Base64 without `=` padding.
pub fn base64url_nopad(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() * 4 + 2) / 3);
    let mut i = 0usize;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(B64URL[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64URL[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64URL[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64URL[(n & 0x3F) as usize] as char);
        i += 3;
    }
    let rem = bytes.len() - i;
    if rem == 1 {
        let n = (bytes[i] as u32) << 16;
        out.push(B64URL[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64URL[((n >> 12) & 0x3F) as usize] as char);
    } else if rem == 2 {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
        out.push(B64URL[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64URL[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64URL[((n >> 6) & 0x3F) as usize] as char);
    }
    out
}

/// Generates a 43-character RFC 7636 PKCE `code_verifier` from 32 CSPRNG bytes.
pub fn pkce_code_verifier(random_32: &[u8; 32]) -> String {
    base64url_nopad(random_32)
}

/// Computes RFC 7636 PKCE `S256` `code_challenge = BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))`.
pub fn pkce_code_challenge_s256(verifier: &str) -> Result<String, MastError> {
    if verifier.len() < 43 || verifier.len() > 128 {
        return Err(MastError::InvalidParam(
            "PKCE code_verifier length must be 43..=128 characters",
        ));
    }
    if !verifier
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
    {
        return Err(MastError::InvalidParam(
            "PKCE code_verifier contains disallowed characters",
        ));
    }
    let digest = sha256::digest(verifier.as_bytes());
    Ok(base64url_nopad(&digest))
}

/// Normalizes and validates an HTTPS instance base URL (`https://host[:port]`, refusing plain `http://`).
pub fn normalize_instance_base(raw: &str) -> Result<String, MastError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(MastError::InvalidInstance("instance URL cannot be empty"));
    }
    if trimmed.starts_with("http://") {
        return Err(MastError::InvalidInstance(
            "plain http:// instance refused; Mastodon requires https:// (TLS 1.3)",
        ));
    }
    let host_port = if let Some(rest) = trimmed.strip_prefix("https://") {
        rest
    } else if !trimmed.contains("://") {
        trimmed
    } else {
        return Err(MastError::InvalidInstance(
            "unsupported URL scheme; expected https://<instance>",
        ));
    };
    if host_port.is_empty()
        || host_port.contains('/')
        || host_port.contains('?')
        || host_port.contains('#')
        || host_port.contains('@')
        || host_port.bytes().any(|b| b <= 0x20 || b >= 0x7F)
    {
        return Err(MastError::InvalidInstance(
            "instance must be a bare host[:port] without path or credentials",
        ));
    }
    Ok(format!("https://{}", host_port.to_ascii_lowercase()))
}

pub fn url_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Builds the OAuth 2.0 + PKCE (`S256`) browser authorization URL (`issues/254` §1).
pub fn build_authorize_url(
    instance_base: &str,
    client_id: &str,
    scopes: &str,
    code_challenge: &str,
) -> Result<String, MastError> {
    let base = normalize_instance_base(instance_base)?;
    let cid = client_id.trim();
    let sc = if scopes.trim().is_empty() {
        DEFAULT_SCOPES
    } else {
        scopes.trim()
    };
    let cc = code_challenge.trim();
    if cid.is_empty() || cc.is_empty() {
        return Err(MastError::InvalidParam(
            "client_id and code_challenge cannot be empty",
        ));
    }
    Ok(format!(
        "{base}/oauth/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&code_challenge={}&code_challenge_method=S256",
        url_encode_component(cid),
        url_encode_component(OOB_REDIRECT_URI),
        url_encode_component(sc),
        url_encode_component(cc),
    ))
}

/// Sanitizes untrusted UTF-8 text: strips bidi overrides, replaces C0/C1 control characters with `?` (`MC-11.5`), and
/// optionally encodes glyphs absent from MIND Mono 16 (`font16::CODES`) as `<U+XXXX>`.
pub fn sanitize_console_text(input: &str, encode_unmapped_glyphs: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\n' => out.push('\n'),
            '\r' => {}
            '\t' => out.push(' '),
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}' => {}
            c if (c as u32) < 0x20 || ((0x7F..=0x9F).contains(&(c as u32))) => out.push('?'),
            c if encode_unmapped_glyphs => {
                let code = c as u32;
                let in_font = u16::try_from(code)
                    .ok()
                    .is_some_and(|u| font16::CODES.binary_search(&u).is_ok());
                if in_font {
                    out.push(c);
                } else {
                    out.push_str(&format!("<U+{code:04X}>"));
                }
            }
            c => out.push(c),
        }
    }
    out
}

pub fn sanitize_inline_field(input: &str, encode_unmapped_glyphs: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in sanitize_console_text(input, encode_unmapped_glyphs).chars() {
        if ch == '\n' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
    String::from(out.trim())
}

// ============================================================================
// HTTP `Link` header pagination (`issues/254` §2 — never guessing IDs!)
// ============================================================================

/// Extracted pagination links and verified cursor parameters from a Mastodon HTTP `Link` header.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkPage {
    pub next_url: Option<String>,
    pub prev_url: Option<String>,
    pub max_id: Option<String>,
    pub min_id: Option<String>,
}

/// Validates a Mastodon pagination cursor / entity ID (`A-Za-z0-9._:-`, 1..=128 bytes).
pub fn is_valid_cursor_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':'))
}

/// Parses one HTTP `Link:` header value (`<...>; rel="next", <...>; rel="prev"`).
pub fn parse_link_header(header_value: &str) -> LinkPage {
    let mut page = LinkPage::default();
    merge_link_header(&mut page, header_value);
    page
}

/// Scans validated raw HTTP response headers for `Link:` lines and extracts `next`/`prev` pagination cursors.
pub fn scan_raw_head_link(raw_head: &[u8]) -> LinkPage {
    let mut page = LinkPage::default();
    let text = core::str::from_utf8(raw_head).unwrap_or("");
    for raw_line in text.split('\n').skip(1) {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("link") {
                merge_link_header(&mut page, val.trim());
            }
        }
    }
    page
}

fn merge_link_header(page: &mut LinkPage, header_value: &str) {
    for entry in split_link_entries(header_value) {
        let entry = entry.trim();
        let Some(open) = entry.find('<') else {
            continue;
        };
        let after_open = &entry[open + 1..];
        let Some(close) = after_open.find('>') else {
            continue;
        };
        let url = after_open[..close].trim();
        if url.is_empty() || url.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
            continue;
        }
        let params = &after_open[close + 1..];
        let mut rel: Option<String> = None;
        for part in params.split(';') {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            if let Some((k, v)) = p.split_once('=') {
                if k.trim().eq_ignore_ascii_case("rel") {
                    let unquoted = v.trim().trim_matches('"').trim_matches('\'');
                    rel = Some(unquoted.to_ascii_lowercase());
                }
            }
        }
        match rel.as_deref() {
            Some(r) if r.split_whitespace().any(|w| w == "next") => {
                page.next_url = Some(String::from(url));
                if let Some(m) = extract_query_param(url, "max_id").filter(|s| is_valid_cursor_id(s)) {
                    page.max_id = Some(m);
                }
            }
            Some(r) if r.split_whitespace().any(|w| w == "prev" || w == "previous") => {
                page.prev_url = Some(String::from(url));
                if let Some(m) = extract_query_param(url, "min_id")
                    .or_else(|| extract_query_param(url, "since_id"))
                    .filter(|s| is_valid_cursor_id(s))
                {
                    page.min_id = Some(m);
                }
            }
            _ => {}
        }
    }
}

fn split_link_entries(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut start = 0usize;
    let mut in_angles = false;
    let mut in_quotes = false;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'<' if !in_quotes => in_angles = true,
            b'>' if !in_quotes => in_angles = false,
            b'"' if !in_angles => in_quotes = !in_quotes,
            b',' if !in_angles && !in_quotes => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start <= bytes.len() {
        out.push(&s[start..]);
    }
    out
}

fn extract_query_param(url: &str, key: &str) -> Option<String> {
    let (_, query_and_frag) = url.split_once('?')?;
    let query = query_and_frag.split('#').next().unwrap_or(query_and_frag);
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(percent_decode_ascii(v));
        }
    }
    None
}

fn percent_decode_ascii(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ============================================================================
// Safe Status HTML & Custom Emoji Reduction (`MC-11.5`, `issues/254` §1)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomEmoji {
    pub shortcode: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReducedStatusHtml {
    pub text: String,
    pub links: Vec<HtmlLink>,
    pub remote_images_blocked: usize,
}

/// Reduces untrusted Mastodon post HTML to safe plain text (`MC-11.5`):
/// - paragraphs, line breaks, lists, blockquotes, `<code>`, `@mentions`, `#hashtags`, and inline links showing real
///   destinations whenever they differ from the visible label;
/// - strips `<script>`, `<style>`, hidden elements, C0/C1/ANSI CSI and Unicode bidi overrides;
/// - never fetches remote images or link previews; renders custom emoji (`:shortcode:`) as `:shortcode:`.
pub fn reduce_status_html(
    raw_html: &str,
    emojis: &[CustomEmoji],
    encode_unmapped_glyphs: bool,
) -> ReducedStatusHtml {
    let reduced = html::render(raw_html, LinkStyle::Inline);
    let mut text = reduced.text;
    for em in emojis {
        if !em.shortcode.is_empty() {
            let img_tag = format!("[image: :{}:]", em.shortcode);
            let bare_tag = format!("[image: {}]", em.shortcode);
            let code = format!(":{}:", em.shortcode);
            if text.contains(&img_tag) {
                text = text.replace(&img_tag, &code);
            }
            if text.contains(&bare_tag) {
                text = text.replace(&bare_tag, &code);
            }
        }
    }
    let text = sanitize_console_text(&text, encode_unmapped_glyphs);
    ReducedStatusHtml {
        text,
        links: reduced.links,
        remote_images_blocked: reduced.remote_images_blocked,
    }
}

// ============================================================================
// Mastodon Entities
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthApp {
    pub id: String,
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthToken {
    pub access_token: String,
    pub token_type: String,
    pub scope: String,
    pub created_at: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    pub domain: String,
    pub title: String,
    pub version: String,
    pub max_characters: usize,
    pub max_media_attachments: usize,
    pub streaming_url: Option<String>,
}

impl Default for Instance {
    fn default() -> Self {
        Self {
            domain: String::new(),
            title: String::new(),
            version: String::new(),
            max_characters: DEFAULT_MAX_CHARS,
            max_media_attachments: MAX_MEDIA_IDS,
            streaming_url: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub username: String,
    pub acct: String,
    pub display_name: String,
    pub note_text: String,
    pub bot: bool,
    pub locked: bool,
    pub followers_count: u64,
    pub following_count: u64,
    pub statuses_count: u64,
    pub url: String,
}

impl Account {
    pub fn handle(&self) -> String {
        if !self.acct.is_empty() {
            format!("@{}", self.acct)
        } else if !self.username.is_empty() {
            format!("@{}", self.username)
        } else {
            self.id.clone()
        }
    }

    pub fn header_label(&self) -> String {
        let h = self.handle();
        if self.display_name.is_empty() || self.display_name == self.username || self.display_name == self.acct {
            h
        } else {
            format!("{} ({h})", self.display_name)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relationship {
    pub id: String,
    pub following: bool,
    pub requested: bool,
    pub muting: bool,
    pub blocking: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaAttachment {
    pub id: String,
    pub kind: String,
    pub url: Option<String>,
    pub preview_url: Option<String>,
    pub remote_url: Option<String>,
    pub description: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_secs: Option<u32>,
}

impl MediaAttachment {
    pub fn download_url(&self) -> Option<&str> {
        self.url
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| self.remote_url.as_deref().filter(|s| !s.is_empty()))
            .or_else(|| self.preview_url.as_deref().filter(|s| !s.is_empty()))
    }

    pub fn default_filename(&self) -> String {
        if let Some(u) = self.download_url() {
            let path = u.split('?').next().unwrap_or(u);
            if let Some(base) = path.rsplit('/').next() {
                let clean: String = base
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                    .take(48)
                    .collect();
                if !clean.is_empty() && clean != "." && clean != ".." && clean.contains('.') {
                    return clean;
                }
            }
        }
        let ext = match self.kind.as_str() {
            "image" => "jpg",
            "video" | "gifv" => "mp4",
            "audio" => "mp3",
            _ => "bin",
        };
        let id_clean: String = self
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(32)
            .collect();
        let stem = if id_clean.is_empty() { "media" } else { id_clean.as_str() };
        format!("{stem}.{ext}")
    }

    /// Formats a safe text placeholder (`[image 1200x800: alt]`, `[video 0:42]`, `[audio]`, `issues/254` §1).
    pub fn placeholder(&self) -> String {
        let tag = match self.kind.as_str() {
            "image" => "image",
            "video" => "video",
            "gifv" => "gifv",
            "audio" => "audio",
            _ => "media",
        };
        let meta = match (self.width, self.height, self.duration_secs) {
            (Some(w), Some(h), Some(d)) if w > 0 && h > 0 && d > 0 => {
                format!(" {w}x{h} {}:{:02}", d / 60, d % 60)
            }
            (Some(w), Some(h), _) if w > 0 && h > 0 => format!(" {w}x{h}"),
            (_, _, Some(d)) if d > 0 => format!(" {}:{:02}", d / 60, d % 60),
            _ => String::new(),
        };
        if self.description.is_empty() {
            format!("[{tag}{meta}]")
        } else {
            format!("[{tag}{meta}: {}]", self.description)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PollOption {
    pub title: String,
    pub votes_count: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poll {
    pub id: String,
    pub expired: bool,
    pub multiple: bool,
    pub votes_count: u64,
    pub voters_count: Option<u64>,
    pub voted: bool,
    pub own_votes: Vec<usize>,
    pub options: Vec<PollOption>,
}

impl Poll {
    pub fn format_lines(&self) -> Vec<String> {
        let mut lines = Vec::with_capacity(self.options.len() + 1);
        for (idx, opt) in self.options.iter().enumerate() {
            let mark = if self.own_votes.contains(&idx) { "*" } else { " " };
            let pct = match opt.votes_count {
                Some(v) if self.votes_count > 0 => format!(" ({v}, {}%)", u128::from(v) * 100 / u128::from(self.votes_count)),
                Some(v) => format!(" ({v})"),
                None => String::new(),
            };
            lines.push(format!("  [{mark}{}] {}{pct}", idx + 1, opt.title));
        }
        let state = if self.expired { "closed" } else { "open" };
        lines.push(format!("  [poll {state}: {} votes]", self.votes_count));
        lines
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Unlisted,
    Private,
    Direct,
}

impl Visibility {
    pub fn parse(raw: &str) -> Option<Self> {
        if raw.eq_ignore_ascii_case("public") {
            Some(Self::Public)
        } else if raw.eq_ignore_ascii_case("unlisted") {
            Some(Self::Unlisted)
        } else if raw.eq_ignore_ascii_case("private") || raw.eq_ignore_ascii_case("followers") {
            Some(Self::Private)
        } else if raw.eq_ignore_ascii_case("direct") {
            Some(Self::Direct)
        } else {
            None
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Unlisted => "unlisted",
            Self::Private => "private",
            Self::Direct => "direct",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::Public => "pub",
            Self::Unlisted => "unl",
            Self::Private => "fol",
            Self::Direct => "dm",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Public => Self::Unlisted,
            Self::Unlisted => Self::Private,
            Self::Private => Self::Direct,
            Self::Direct => Self::Public,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub id: String,
    pub created_at: String,
    pub account: Account,
    pub spoiler_text: String,
    pub sensitive: bool,
    pub visibility: Visibility,
    pub language: Option<String>,
    pub in_reply_to_id: Option<String>,
    pub url: Option<String>,
    pub content_text: String,
    pub links: Vec<HtmlLink>,
    pub remote_images_blocked: usize,
    pub emojis: Vec<CustomEmoji>,
    pub media_attachments: Vec<MediaAttachment>,
    pub poll: Option<Poll>,
    pub replies_count: u64,
    pub reblogs_count: u64,
    pub favourites_count: u64,
    pub reblogged: bool,
    pub favourited: bool,
    pub bookmarked: bool,
    pub edited_at: Option<String>,
    pub reblog: Option<Box<Status>>,
}

impl Status {
    /// Returns the inner boosted post when `self.reblog` is present, or `self` otherwise.
    pub fn display_target(&self) -> &Status {
        self.reblog.as_deref().unwrap_or(self)
    }

    pub fn has_cw(&self) -> bool {
        !self.display_target().spoiler_text.is_empty()
    }

    /// Formats ISO-8601 `2026-12-12T02:15:30.000Z` concisely as `2026-12-12 02:15`.
    pub fn short_timestamp(&self) -> String {
        short_iso_timestamp(&self.display_target().created_at)
    }
}

pub fn short_iso_timestamp(iso: &str) -> String {
    let s = iso.trim();
    match (s.get(..10), s.get(10..11), s.get(11..16)) {
        (Some(day), Some("T"), Some(minute)) => format!("{day} {minute}"),
        _ => String::from(s),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusContext {
    pub ancestors: Vec<Status>,
    pub descendants: Vec<Status>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: String,
    pub kind: String,
    pub created_at: String,
    pub account: Account,
    pub notifications_count: u64,
    pub status: Option<Status>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResults {
    pub accounts: Vec<Account>,
    pub hashtags: Vec<String>,
    pub statuses: Vec<Status>,
}

// ============================================================================
// Request Builders, Character Counting, Idempotency-Key (`MC-6.6`), Multipart
// ============================================================================

/// Mastodon counts both post body characters and `spoiler_text` (Content Warning) characters toward `max_characters`.
pub fn effective_char_count(status: &str, spoiler_text: Option<&str>) -> usize {
    status.chars().count() + spoiler_text.map_or(0, |cw| cw.chars().count())
}

/// Formats 16 random bytes as a 32-hex-digit `Idempotency-Key` header (`MC-6.6`).
pub fn format_idempotency_key(random_16: &[u8; 16]) -> String {
    let mut out = String::with_capacity(32);
    for &b in random_16 {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn validate_idempotency_key(key: &str) -> Result<&str, MastError> {
    let k = key.trim();
    if k.len() < 4
        || k.len() > 128
        || !k
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err(MastError::InvalidParam(
            "Idempotency-Key must be 4..=128 ASCII [A-Za-z0-9._:-] characters",
        ));
    }
    Ok(k)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostStatus {
    pub status: String,
    pub spoiler_text: Option<String>,
    pub sensitive: bool,
    pub visibility: Visibility,
    pub in_reply_to_id: Option<String>,
    pub media_ids: Vec<String>,
    pub language: Option<String>,
    pub poll_options: Vec<String>,
    pub poll_expires_in: Option<u32>,
    pub poll_multiple: bool,
}

impl Default for PostStatus {
    fn default() -> Self {
        Self {
            status: String::new(),
            spoiler_text: None,
            sensitive: false,
            visibility: Visibility::Public,
            in_reply_to_id: None,
            media_ids: Vec::new(),
            language: None,
            poll_options: Vec::new(),
            poll_expires_in: None,
            poll_multiple: false,
        }
    }
}

fn push_json_escaped(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn encode_register_app(
    client_name: &str,
    scopes: &str,
    website: Option<&str>,
) -> Result<String, MastError> {
    let name = client_name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(MastError::InvalidParam("OAuth client_name must be 1..=80 bytes"));
    }
    let sc = if scopes.trim().is_empty() {
        DEFAULT_SCOPES
    } else {
        scopes.trim()
    };
    let mut out = String::from("{\"client_name\":");
    push_json_escaped(&mut out, name);
    out.push_str(",\"redirect_uris\":");
    push_json_escaped(&mut out, OOB_REDIRECT_URI);
    out.push_str(",\"scopes\":");
    push_json_escaped(&mut out, sc);
    if let Some(w) = website.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(",\"website\":");
        push_json_escaped(&mut out, w);
    }
    out.push('}');
    Ok(out)
}

pub fn encode_token_exchange(
    client_id: &str,
    client_secret: &str,
    code: &str,
    code_verifier: &str,
) -> Result<String, MastError> {
    let cid = validate_token(client_id)?;
    let csec = validate_token(client_secret)?;
    let auth_code = validate_token(code)?;
    let _ = pkce_code_challenge_s256(code_verifier)?;
    let mut out = String::from("{\"grant_type\":\"authorization_code\",\"client_id\":");
    push_json_escaped(&mut out, &cid);
    out.push_str(",\"client_secret\":");
    push_json_escaped(&mut out, &csec);
    out.push_str(",\"redirect_uri\":");
    push_json_escaped(&mut out, OOB_REDIRECT_URI);
    out.push_str(",\"code\":");
    push_json_escaped(&mut out, &auth_code);
    out.push_str(",\"code_verifier\":");
    push_json_escaped(&mut out, code_verifier);
    out.push('}');
    Ok(out)
}

pub fn encode_token_revoke(
    client_id: &str,
    client_secret: &str,
    token: &str,
) -> Result<String, MastError> {
    let cid = validate_token(client_id)?;
    let csec = validate_token(client_secret)?;
    let tok = validate_token(token)?;
    let mut out = String::from("{\"client_id\":");
    push_json_escaped(&mut out, &cid);
    out.push_str(",\"client_secret\":");
    push_json_escaped(&mut out, &csec);
    out.push_str(",\"token\":");
    push_json_escaped(&mut out, &tok);
    out.push('}');
    Ok(out)
}

pub fn encode_post_status(req: &PostStatus, max_chars: usize) -> Result<String, MastError> {
    let limit = if max_chars == 0 { DEFAULT_MAX_CHARS } else { max_chars };
    let cw = req.spoiler_text.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if req.status.trim().is_empty() && req.media_ids.is_empty() && req.poll_options.is_empty() {
        return Err(MastError::InvalidText(
            "post must contain status text, media attachment, or poll",
        ));
    }
    if effective_char_count(&req.status, cw) > limit {
        return Err(MastError::InvalidText(
            "post text + spoiler_text exceeds instance character limit",
        ));
    }
    if req.media_ids.len() > MAX_MEDIA_IDS {
        return Err(MastError::InvalidParam("too many media_ids attached to status"));
    }
    if !req.media_ids.is_empty() && !req.poll_options.is_empty() {
        return Err(MastError::InvalidParam(
            "a status cannot carry both media attachments and a poll",
        ));
    }
    if !req.poll_options.is_empty()
        && (req.poll_options.len() < 2 || req.poll_options.len() > MAX_POLL_OPTIONS)
    {
        return Err(MastError::InvalidParam("poll requires 2..=4 choices"));
    }
    let mut out = String::from("{\"status\":");
    push_json_escaped(&mut out, &req.status);
    out.push_str(",\"visibility\":");
    push_json_escaped(&mut out, req.visibility.as_str());
    if let Some(spoiler) = cw {
        out.push_str(",\"spoiler_text\":");
        push_json_escaped(&mut out, spoiler);
        out.push_str(",\"sensitive\":true");
    } else if req.sensitive {
        out.push_str(",\"sensitive\":true");
    }
    if let Some(reply_id) = req.in_reply_to_id.as_deref().filter(|s| !s.is_empty()) {
        if !is_valid_cursor_id(reply_id) {
            return Err(MastError::InvalidParam("invalid in_reply_to_id"));
        }
        out.push_str(",\"in_reply_to_id\":");
        push_json_escaped(&mut out, reply_id);
    }
    if let Some(lang) = req.language.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if lang.len() > 16 || !lang.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
            return Err(MastError::InvalidParam("invalid ISO 639 language tag"));
        }
        out.push_str(",\"language\":");
        push_json_escaped(&mut out, lang);
    }
    if !req.media_ids.is_empty() {
        out.push_str(",\"media_ids\":[");
        for (idx, mid) in req.media_ids.iter().enumerate() {
            if !is_valid_cursor_id(mid) {
                return Err(MastError::InvalidParam("invalid media_id"));
            }
            if idx > 0 {
                out.push(',');
            }
            push_json_escaped(&mut out, mid);
        }
        out.push(']');
    }
    if !req.poll_options.is_empty() {
        let expires = req.poll_expires_in.unwrap_or(86_400).max(300);
        out.push_str(",\"poll\":{\"options\":[");
        for (idx, opt) in req.poll_options.iter().enumerate() {
            let t = opt.trim();
            if t.is_empty() || t.chars().count() > 50 {
                return Err(MastError::InvalidText("poll choice must be 1..=50 characters"));
            }
            if idx > 0 {
                out.push(',');
            }
            push_json_escaped(&mut out, t);
        }
        out.push_str(&format!(
            "],\"expires_in\":{expires},\"multiple\":{}}}",
            if req.poll_multiple { "true" } else { "false" }
        ));
    }
    out.push('}');
    Ok(out)
}

pub fn encode_edit_status(
    status: &str,
    spoiler_text: Option<&str>,
    media_ids: &[String],
    max_chars: usize,
) -> Result<String, MastError> {
    let limit = if max_chars == 0 { DEFAULT_MAX_CHARS } else { max_chars };
    let cw = spoiler_text.map(str::trim).filter(|s| !s.is_empty());
    if status.trim().is_empty() && media_ids.is_empty() {
        return Err(MastError::InvalidText("edited status cannot be empty"));
    }
    if effective_char_count(status, cw) > limit {
        return Err(MastError::InvalidText(
            "edited status + spoiler_text exceeds instance character limit",
        ));
    }
    let mut out = String::from("{\"status\":");
    push_json_escaped(&mut out, status);
    if let Some(spoiler) = cw {
        out.push_str(",\"spoiler_text\":");
        push_json_escaped(&mut out, spoiler);
        out.push_str(",\"sensitive\":true");
    }
    if !media_ids.is_empty() {
        out.push_str(",\"media_ids\":[");
        for (idx, mid) in media_ids.iter().enumerate() {
            if !is_valid_cursor_id(mid) {
                return Err(MastError::InvalidParam("invalid media_id"));
            }
            if idx > 0 {
                out.push(',');
            }
            push_json_escaped(&mut out, mid);
        }
        out.push(']');
    }
    out.push('}');
    Ok(out)
}

/// Builds `multipart/form-data` parts (`file` + optional `description` alt text) for `POST /api/v2/media`.
pub fn init_media_upload_parts<'a>(
    filename: &'a str,
    media_type: &'a str,
    file_len: u64,
    source: &'a mut dyn Source,
    description: Option<&'a str>,
) -> Result<Vec<Part<'a>>, MastError> {
    if filename.is_empty()
        || filename.len() > 200
        || filename
            .bytes()
            .any(|b| b < 0x20 || b == 0x7F || b == b'"' || b == b'\\' || b == b'/')
    {
        return Err(MastError::InvalidParam(
            "media filename must be a clean basename",
        ));
    }
    if let Some(desc) = description {
        if desc.chars().count() > 1500 {
            return Err(MastError::InvalidText(
                "media alt text exceeds 1500 characters",
            ));
        }
    }
    let mut parts = Vec::with_capacity(2);
    if let Some(desc) = description.filter(|d| !d.is_empty()) {
        parts.push(Part::Field {
            name: "description",
            value: desc.as_bytes(),
        });
    }
    parts.push(Part::File {
        name: "file",
        filename,
        media: media_type,
        length: file_len,
        source,
    });
    Ok(parts)
}

pub fn multipart_content_type(body: &Multipart<'_, '_>) -> String {
    format!("multipart/form-data; boundary={}", body.boundary())
}

pub fn new_multipart<'p, 'a>(
    parts: &'p mut [Part<'a>],
    random: [u8; 16],
) -> Result<Multipart<'p, 'a>, MastError> {
    Multipart::new(parts, random).map_err(|_: HttpError| MastError::Multipart)
}

// ============================================================================
// Timeline, Notification, Search, and Streaming Path Builders
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimelineFeed {
    Home,
    Local,
    Federated,
    Bookmarks,
    Favourites,
    Tag(String),
    List(String),
    Account(String),
}

impl TimelineFeed {
    pub fn parse(spec: &str) -> Result<Self, MastError> {
        let s = spec.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("home") {
            Ok(Self::Home)
        } else if s.eq_ignore_ascii_case("local") {
            Ok(Self::Local)
        } else if s.eq_ignore_ascii_case("federated") || s.eq_ignore_ascii_case("public") {
            Ok(Self::Federated)
        } else if s.eq_ignore_ascii_case("bookmarks") {
            Ok(Self::Bookmarks)
        } else if s.eq_ignore_ascii_case("favourites") || s.eq_ignore_ascii_case("favorites") {
            Ok(Self::Favourites)
        } else if let Some(tag) = s.strip_prefix("tag:").or_else(|| s.strip_prefix('#')) {
            if tag.is_empty()
                || tag.len() > 64
                || tag.bytes().any(|b| b <= 0x20 || matches!(b, b'/' | b'?' | b'&' | b'#'))
            {
                return Err(MastError::InvalidParam("invalid hashtag name"));
            }
            Ok(Self::Tag(String::from(tag)))
        } else if let Some(list_id) = s.strip_prefix("list:") {
            if !is_valid_cursor_id(list_id) {
                return Err(MastError::InvalidParam("invalid list id"));
            }
            Ok(Self::List(String::from(list_id)))
        } else if let Some(acct_id) = s.strip_prefix("account:") {
            if !is_valid_cursor_id(acct_id) {
                return Err(MastError::InvalidParam("invalid account id"));
            }
            Ok(Self::Account(String::from(acct_id)))
        } else {
            Err(MastError::InvalidParam(
                "unknown timeline feed (expected home, local, federated, bookmarks, favourites, tag:<name>, list:<id>)",
            ))
        }
    }

    pub fn cursor_key(&self) -> String {
        match self {
            Self::Home => String::from("home"),
            Self::Local => String::from("local"),
            Self::Federated => String::from("federated"),
            Self::Bookmarks => String::from("bookmarks"),
            Self::Favourites => String::from("favourites"),
            Self::Tag(t) => format!("tag:{t}"),
            Self::List(id) => format!("list:{id}"),
            Self::Account(id) => format!("account:{id}"),
        }
    }
}

pub fn timeline_path(
    feed: &TimelineFeed,
    limit: usize,
    max_id: Option<&str>,
    min_id: Option<&str>,
    since_id: Option<&str>,
) -> Result<String, MastError> {
    let lim = limit.clamp(1, 40);
    let (base, mut sep) = match feed {
        TimelineFeed::Home => (String::from("/api/v1/timelines/home"), '?'),
        TimelineFeed::Local => (String::from("/api/v1/timelines/public?local=true"), '&'),
        TimelineFeed::Federated => (String::from("/api/v1/timelines/public"), '?'),
        TimelineFeed::Bookmarks => (String::from("/api/v1/bookmarks"), '?'),
        TimelineFeed::Favourites => (String::from("/api/v1/favourites"), '?'),
        TimelineFeed::Tag(t) => (
            format!("/api/v1/timelines/tag/{}", url_encode_component(t)),
            '?',
        ),
        TimelineFeed::List(id) => (
            format!("/api/v1/timelines/list/{}", url_encode_component(id)),
            '?',
        ),
        TimelineFeed::Account(id) => (
            format!("/api/v1/accounts/{}/statuses", url_encode_component(id)),
            '?',
        ),
    };
    let mut path = format!("{base}{sep}limit={lim}");
    sep = '&';
    for (param, opt_val) in [("max_id", max_id), ("min_id", min_id), ("since_id", since_id)] {
        if let Some(val) = opt_val.filter(|s| !s.is_empty()) {
            if !is_valid_cursor_id(val) {
                return Err(MastError::InvalidParam("invalid pagination cursor ID"));
            }
            path.push(sep);
            path.push_str(param);
            path.push('=');
            path.push_str(&url_encode_component(val));
        }
    }
    Ok(path)
}

pub fn notifications_path(
    use_v2: bool,
    limit: usize,
    since_id: Option<&str>,
    max_id: Option<&str>,
) -> Result<String, MastError> {
    let lim = limit.clamp(1, 40);
    let base = if use_v2 {
        "/api/v2/notifications"
    } else {
        "/api/v1/notifications"
    };
    let mut path = format!("{base}?limit={lim}");
    for (param, opt_val) in [("since_id", since_id), ("max_id", max_id)] {
        if let Some(val) = opt_val.filter(|s| !s.is_empty()) {
            if !is_valid_cursor_id(val) {
                return Err(MastError::InvalidParam("invalid notification cursor ID"));
            }
            path.push('&');
            path.push_str(param);
            path.push('=');
            path.push_str(&url_encode_component(val));
        }
    }
    Ok(path)
}

pub fn search_path(query: &str, limit: usize, resolve: bool) -> Result<String, MastError> {
    let q = query.trim();
    if q.is_empty() || q.len() > 256 {
        return Err(MastError::InvalidParam("search query must be 1..=256 bytes"));
    }
    let lim = limit.clamp(1, 40);
    Ok(format!(
        "/api/v2/search?q={}&limit={lim}&resolve={}",
        url_encode_component(q),
        if resolve { "true" } else { "false" }
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamTopic {
    User,
    Public,
    PublicLocal,
    Hashtag(String),
}

impl StreamTopic {
    pub fn parse(spec: &str) -> Result<Self, MastError> {
        let s = spec.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("user") || s.eq_ignore_ascii_case("home") {
            Ok(Self::User)
        } else if s.eq_ignore_ascii_case("public") || s.eq_ignore_ascii_case("federated") {
            Ok(Self::Public)
        } else if s.eq_ignore_ascii_case("local") || s.eq_ignore_ascii_case("public:local") {
            Ok(Self::PublicLocal)
        } else if let Some(tag) = s.strip_prefix("tag:").or_else(|| s.strip_prefix('#')) {
            if tag.is_empty() || tag.len() > 64 {
                return Err(MastError::InvalidParam("invalid stream hashtag"));
            }
            Ok(Self::Hashtag(String::from(tag)))
        } else {
            Err(MastError::InvalidParam(
                "unknown stream topic (expected user, local, public, or tag:<name>)",
            ))
        }
    }
}

pub fn streaming_path(topic: &StreamTopic) -> String {
    match topic {
        StreamTopic::User => String::from("/api/v1/streaming?stream=user"),
        StreamTopic::Public => String::from("/api/v1/streaming?stream=public"),
        StreamTopic::PublicLocal => String::from("/api/v1/streaming?stream=public:local"),
        StreamTopic::Hashtag(tag) => format!(
            "/api/v1/streaming?stream=hashtag&tag={}",
            url_encode_component(tag)
        ),
    }
}

// ============================================================================
// Flat JSON Node Table (`parse.wit` & `mind::json::walk_with` compatible)
// ============================================================================

/// One node in document order from `parse::json` (+ `parse::json_text`) or `mind::json::walk_with`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MastJsonNode {
    pub kind: Kind,
    pub parent: Option<u16>,
    pub key: String,
    pub text: String,
}

/// Bounded indexed JSON document for zero-recursion typed Mastodon extraction (`MC-11.11`).
pub struct MastJson {
    nodes: Vec<MastJsonNode>,
}

impl MastJson {
    pub fn from_nodes(nodes: Vec<MastJsonNode>) -> Result<Self, ApiError> {
        if nodes.is_empty() || nodes.len() > json::VALUES_MAX {
            return Err(ApiError::Malformed("empty or oversized JSON token list"));
        }
        if nodes[0].parent.is_some() {
            return Err(ApiError::Malformed("root JSON node cannot have parent"));
        }
        for (idx, n) in nodes.iter().enumerate().skip(1) {
            let Some(p) = n.parent else {
                return Err(ApiError::Malformed("multiple root JSON nodes"));
            };
            if (p as usize) >= idx {
                return Err(ApiError::Malformed("out-of-order JSON parent index"));
            }
        }
        Ok(Self { nodes })
    }

    /// Walks raw UTF-8 JSON bytes locally (for host tests; MIND Core programs use `mind::parse::Session`).
    pub fn from_bytes_local(bytes: &[u8]) -> Result<Self, ApiError> {
        let mut scratch = vec![0u8; json::STRING_MAX];
        let mut nodes = Vec::new();
        json::walk_with(bytes, &mut scratch, &mut |_idx, v| {
            let key = core::str::from_utf8(v.key).map_err(|_| json::Malformed)?;
            let text = core::str::from_utf8(v.text).map_err(|_| json::Malformed)?;
            nodes.push(MastJsonNode {
                kind: v.kind,
                parent: v.parent,
                key: String::from(key),
                text: String::from(text),
            });
            Ok(())
        })
        .map_err(|_| ApiError::Malformed("malformed JSON syntax"))?;
        Self::from_nodes(nodes)
    }

    fn node(&self, idx: u16) -> Result<&MastJsonNode, ApiError> {
        self.nodes
            .get(idx as usize)
            .ok_or(ApiError::Malformed("JSON node index out of bounds"))
    }

    fn children(&self, parent: u16) -> impl Iterator<Item = (u16, &MastJsonNode)> {
        self.nodes
            .iter()
            .enumerate()
            .skip(parent as usize + 1)
            .filter_map(move |(i, n)| (n.parent == Some(parent)).then_some((i as u16, n)))
    }

    fn field(&self, obj: u16, key: &str) -> Option<(u16, &MastJsonNode)> {
        self.children(obj).find(|(_, n)| n.key == key)
    }

    fn field_str(&self, obj: u16, key: &str) -> Option<&str> {
        let (_, n) = self.field(obj, key)?;
        (n.kind == Kind::String).then_some(n.text.as_str())
    }

    fn field_id_str(&self, obj: u16, key: &str) -> Option<&str> {
        let (_, n) = self.field(obj, key)?;
        matches!(n.kind, Kind::String | Kind::Number).then_some(n.text.as_str())
    }

    fn field_bool(&self, obj: u16, key: &str) -> Option<bool> {
        let (_, n) = self.field(obj, key)?;
        match n.kind {
            Kind::True => Some(true),
            Kind::False => Some(false),
            _ => None,
        }
    }

    fn field_u64(&self, obj: u16, key: &str) -> Option<u64> {
        let (_, n) = self.field(obj, key)?;
        (n.kind == Kind::Number).then(|| n.text.parse::<u64>().ok())?
    }

    fn field_u32(&self, obj: u16, key: &str) -> Option<u32> {
        self.field_u64(obj, key).and_then(|v| u32::try_from(v).ok())
    }
}

/// Checks whether a root JSON object carries `{"error": "...", "error_description": "..."}`.
pub fn check_api_error(doc: &MastJson, redact_tok: Option<&str>) -> Result<(), ApiError> {
    let root = doc.node(0)?;
    if root.kind == Kind::Object {
        if let Some(err) = doc.field_str(0, "error") {
            let desc = doc.field_str(0, "error_description").unwrap_or("");
            return Err(ApiError::Api {
                error: sanitize_inline_field(&redact_token(err, redact_tok), false),
                description: sanitize_inline_field(&redact_token(desc, redact_tok), false),
            });
        }
    }
    Ok(())
}

pub fn decode_oauth_app(doc: &MastJson, redact_tok: Option<&str>) -> Result<OAuthApp, ApiError> {
    check_api_error(doc, redact_tok)?;
    if doc.node(0)?.kind != Kind::Object {
        return Err(ApiError::Malformed("OAuth app response must be an object"));
    }
    let client_id = doc
        .field_str(0, "client_id")
        .filter(|s| !s.is_empty())
        .ok_or(ApiError::Malformed("OAuth app missing client_id"))?;
    let client_secret = doc
        .field_str(0, "client_secret")
        .filter(|s| !s.is_empty())
        .ok_or(ApiError::Malformed("OAuth app missing client_secret"))?;
    let id = doc.field_id_str(0, "id").unwrap_or("0");
    Ok(OAuthApp {
        id: sanitize_inline_field(id, false),
        client_id: String::from(client_id.trim()),
        client_secret: String::from(client_secret.trim()),
    })
}

pub fn decode_oauth_token(doc: &MastJson, redact_tok: Option<&str>) -> Result<OAuthToken, ApiError> {
    check_api_error(doc, redact_tok)?;
    if doc.node(0)?.kind != Kind::Object {
        return Err(ApiError::Malformed("OAuth token response must be an object"));
    }
    let raw_token = doc
        .field_str(0, "access_token")
        .ok_or(ApiError::Malformed("OAuth token missing access_token"))?;
    let access_token =
        validate_token(raw_token).map_err(|_| ApiError::Malformed("invalid OAuth access_token"))?;
    let token_type = sanitize_inline_field(doc.field_str(0, "token_type").unwrap_or("Bearer"), false);
    let scope = sanitize_inline_field(doc.field_str(0, "scope").unwrap_or(""), false);
    let created_at = doc.field_u64(0, "created_at");
    Ok(OAuthToken {
        access_token,
        token_type,
        scope,
        created_at,
    })
}

pub fn decode_instance(doc: &MastJson, redact_tok: Option<&str>) -> Result<Instance, ApiError> {
    check_api_error(doc, redact_tok)?;
    if doc.node(0)?.kind != Kind::Object {
        return Err(ApiError::Malformed("instance response must be an object"));
    }
    let domain = doc
        .field_str(0, "domain")
        .or_else(|| doc.field_str(0, "uri"))
        .unwrap_or("");
    let title = doc.field_str(0, "title").unwrap_or(domain);
    let version = doc.field_str(0, "version").unwrap_or("");

    let mut max_characters = doc
        .field_u64(0, "max_toot_chars")
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(DEFAULT_MAX_CHARS);
    let mut max_media_attachments = MAX_MEDIA_IDS;
    let mut streaming_url = None;

    if let Some((cfg_idx, cfg_node)) = doc.field(0, "configuration") {
        if cfg_node.kind == Kind::Object {
            if let Some((st_idx, st_node)) = doc.field(cfg_idx, "statuses") {
                if st_node.kind == Kind::Object {
                    if let Some(mc) = doc
                        .field_u64(st_idx, "max_characters")
                        .and_then(|v| usize::try_from(v).ok())
                        .filter(|&v| v > 0)
                    {
                        max_characters = mc;
                    }
                    if let Some(mm) = doc
                        .field_u64(st_idx, "max_media_attachments")
                        .and_then(|v| usize::try_from(v).ok())
                        .filter(|&v| v > 0)
                    {
                        max_media_attachments = mm;
                    }
                }
            }
            if let Some((urls_idx, urls_node)) = doc.field(cfg_idx, "urls") {
                if urls_node.kind == Kind::Object {
                    if let Some(su) = doc.field_str(urls_idx, "streaming").filter(|s| !s.is_empty()) {
                        streaming_url = Some(sanitize_inline_field(su, false));
                    }
                }
            }
        }
    }
    if streaming_url.is_none() {
        if let Some((urls_idx, urls_node)) = doc.field(0, "urls") {
            if urls_node.kind == Kind::Object {
                if let Some(su) = doc
                    .field_str(urls_idx, "streaming_api")
                    .filter(|s| !s.is_empty())
                {
                    streaming_url = Some(sanitize_inline_field(su, false));
                }
            }
        }
    }

    Ok(Instance {
        domain: sanitize_inline_field(domain, false),
        title: sanitize_inline_field(title, false),
        version: sanitize_inline_field(version, false),
        max_characters: max_characters.clamp(1, 100_000),
        max_media_attachments: max_media_attachments.clamp(1, 16),
        streaming_url,
    })
}

pub fn decode_account(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<Account, ApiError> {
    check_api_error(doc, redact_tok)?;
    decode_account_at(doc, 0, encode_unmapped_glyphs)
}

fn decode_account_at(
    doc: &MastJson,
    obj: u16,
    encode_unmapped_glyphs: bool,
) -> Result<Account, ApiError> {
    if doc.node(obj)?.kind != Kind::Object {
        return Err(ApiError::Malformed("account must be a JSON object"));
    }
    let id = doc
        .field_id_str(obj, "id")
        .filter(|s| !s.is_empty())
        .ok_or(ApiError::Malformed("account missing id"))?;
    let username = doc.field_str(obj, "username").unwrap_or("");
    let acct = doc.field_str(obj, "acct").filter(|s| !s.is_empty()).unwrap_or(username);
    let display_name = doc.field_str(obj, "display_name").unwrap_or("");
    let emojis = decode_emojis_field(doc, obj);
    let note_html = doc.field_str(obj, "note").unwrap_or("");
    let note_text = if note_html.is_empty() {
        String::new()
    } else {
        reduce_status_html(note_html, &emojis, encode_unmapped_glyphs).text
    };
    Ok(Account {
        id: sanitize_inline_field(id, false),
        username: sanitize_inline_field(username, encode_unmapped_glyphs),
        acct: sanitize_inline_field(acct, encode_unmapped_glyphs),
        display_name: sanitize_inline_field(display_name, encode_unmapped_glyphs),
        note_text,
        bot: doc.field_bool(obj, "bot").unwrap_or(false),
        locked: doc.field_bool(obj, "locked").unwrap_or(false),
        followers_count: doc.field_u64(obj, "followers_count").unwrap_or(0),
        following_count: doc.field_u64(obj, "following_count").unwrap_or(0),
        statuses_count: doc.field_u64(obj, "statuses_count").unwrap_or(0),
        url: sanitize_inline_field(doc.field_str(obj, "url").unwrap_or(""), false),
    })
}

pub fn decode_relationship(doc: &MastJson, redact_tok: Option<&str>) -> Result<Relationship, ApiError> {
    check_api_error(doc, redact_tok)?;
    let root = doc.node(0)?;
    let obj = if root.kind == Kind::Array {
        doc.children(0)
            .next()
            .map(|(idx, _)| idx)
            .ok_or(ApiError::Malformed("empty relationships array"))?
    } else if root.kind == Kind::Object {
        0
    } else {
        return Err(ApiError::Malformed("relationship must be an object or array"));
    };
    let id = doc
        .field_id_str(obj, "id")
        .ok_or(ApiError::Malformed("relationship missing id"))?;
    Ok(Relationship {
        id: sanitize_inline_field(id, false),
        following: doc.field_bool(obj, "following").unwrap_or(false),
        requested: doc.field_bool(obj, "requested").unwrap_or(false),
        muting: doc.field_bool(obj, "muting").unwrap_or(false),
        blocking: doc.field_bool(obj, "blocking").unwrap_or(false),
    })
}

fn decode_emojis_field(doc: &MastJson, obj: u16) -> Vec<CustomEmoji> {
    let mut out = Vec::new();
    let Some((arr_idx, arr_node)) = doc.field(obj, "emojis") else {
        return out;
    };
    if arr_node.kind != Kind::Array {
        return out;
    }
    for (em_idx, em_node) in doc.children(arr_idx) {
        if em_node.kind != Kind::Object {
            continue;
        }
        let sc = doc.field_str(em_idx, "shortcode").unwrap_or("").trim();
        if sc.is_empty()
            || sc.len() > 64
            || !sc
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            continue;
        }
        let url = doc
            .field_str(em_idx, "static_url")
            .or_else(|| doc.field_str(em_idx, "url"))
            .unwrap_or("");
        out.push(CustomEmoji {
            shortcode: String::from(sc),
            url: sanitize_inline_field(url, false),
        });
    }
    out
}

pub fn decode_media_attachment(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<MediaAttachment, ApiError> {
    check_api_error(doc, redact_tok)?;
    decode_media_at(doc, 0, encode_unmapped_glyphs)
}

fn decode_media_at(
    doc: &MastJson,
    obj: u16,
    encode_unmapped_glyphs: bool,
) -> Result<MediaAttachment, ApiError> {
    if doc.node(obj)?.kind != Kind::Object {
        return Err(ApiError::Malformed("media attachment must be a JSON object"));
    }
    let id = doc
        .field_id_str(obj, "id")
        .filter(|s| !s.is_empty())
        .ok_or(ApiError::Malformed("media attachment missing id"))?;
    let kind = sanitize_inline_field(doc.field_str(obj, "type").unwrap_or("unknown"), false);
    let url = doc
        .field_str(obj, "url")
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_inline_field(s, false));
    let preview_url = doc
        .field_str(obj, "preview_url")
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_inline_field(s, false));
    let remote_url = doc
        .field_str(obj, "remote_url")
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_inline_field(s, false));
    let description = sanitize_inline_field(
        doc.field_str(obj, "description").unwrap_or(""),
        encode_unmapped_glyphs,
    );

    let mut width = None;
    let mut height = None;
    let mut duration_secs = None;
    if let Some((meta_idx, meta_node)) = doc.field(obj, "meta") {
        if meta_node.kind == Kind::Object {
            if let Some((orig_idx, orig_node)) = doc.field(meta_idx, "original") {
                if orig_node.kind == Kind::Object {
                    width = doc.field_u32(orig_idx, "width");
                    height = doc.field_u32(orig_idx, "height");
                    duration_secs = parse_duration_field(doc, orig_idx, "duration");
                }
            }
            if duration_secs.is_none() {
                duration_secs = parse_duration_field(doc, meta_idx, "length");
            }
        }
    }

    Ok(MediaAttachment {
        id: sanitize_inline_field(id, false),
        kind,
        url,
        preview_url,
        remote_url,
        description,
        width,
        height,
        duration_secs,
    })
}

fn parse_duration_field(doc: &MastJson, obj: u16, key: &str) -> Option<u32> {
    let (_, n) = doc.field(obj, key)?;
    match n.kind {
        Kind::Number => {
            let whole = n.text.split('.').next().unwrap_or(&n.text);
            whole.parse::<u32>().ok()
        }
        Kind::String => {
            let whole = n.text.split('.').next().unwrap_or(&n.text);
            whole.parse::<u32>().ok()
        }
        _ => None,
    }
}

fn decode_poll_at(
    doc: &MastJson,
    obj: u16,
    encode_unmapped_glyphs: bool,
) -> Result<Poll, ApiError> {
    if doc.node(obj)?.kind != Kind::Object {
        return Err(ApiError::Malformed("poll must be a JSON object"));
    }
    let id = sanitize_inline_field(doc.field_id_str(obj, "id").unwrap_or(""), false);
    let expired = doc.field_bool(obj, "expired").unwrap_or(false);
    let multiple = doc.field_bool(obj, "multiple").unwrap_or(false);
    let votes_count = doc.field_u64(obj, "votes_count").unwrap_or(0);
    let voters_count = doc.field_u64(obj, "voters_count");
    let voted = doc.field_bool(obj, "voted").unwrap_or(false);

    let mut own_votes = Vec::new();
    if let Some((ov_idx, ov_node)) = doc.field(obj, "own_votes") {
        if ov_node.kind == Kind::Array {
            for (_, v_node) in doc.children(ov_idx) {
                if v_node.kind == Kind::Number {
                    if let Ok(i) = v_node.text.parse::<usize>() {
                        own_votes.push(i);
                    }
                }
            }
        }
    }

    let mut options = Vec::new();
    if let Some((opts_idx, opts_node)) = doc.field(obj, "options") {
        if opts_node.kind == Kind::Array {
            for (opt_idx, opt_node) in doc.children(opts_idx) {
                if opt_node.kind == Kind::Object {
                    let title = sanitize_inline_field(
                        doc.field_str(opt_idx, "title").unwrap_or(""),
                        encode_unmapped_glyphs,
                    );
                    let vc = doc.field_u64(opt_idx, "votes_count");
                    options.push(PollOption {
                        title,
                        votes_count: vc,
                    });
                }
            }
        }
    }

    Ok(Poll {
        id,
        expired,
        multiple,
        votes_count,
        voters_count,
        voted,
        own_votes,
        options,
    })
}

pub fn decode_status(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<Status, ApiError> {
    check_api_error(doc, redact_tok)?;
    decode_status_at(doc, 0, encode_unmapped_glyphs, true)
}

pub fn decode_statuses(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<Vec<Status>, ApiError> {
    check_api_error(doc, redact_tok)?;
    if doc.node(0)?.kind != Kind::Array {
        return Err(ApiError::Malformed("timeline response must be a JSON array"));
    }
    let mut out = Vec::new();
    for (idx, _) in doc.children(0) {
        out.push(decode_status_at(doc, idx, encode_unmapped_glyphs, true)?);
    }
    Ok(out)
}

fn decode_status_at(
    doc: &MastJson,
    obj: u16,
    encode_unmapped_glyphs: bool,
    allow_reblog: bool,
) -> Result<Status, ApiError> {
    if doc.node(obj)?.kind != Kind::Object {
        return Err(ApiError::Malformed("status must be a JSON object"));
    }
    let id = doc
        .field_id_str(obj, "id")
        .filter(|s| !s.is_empty())
        .ok_or(ApiError::Malformed("status missing id"))?;
    let created_at = sanitize_inline_field(doc.field_str(obj, "created_at").unwrap_or(""), false);
    let account = match doc.field(obj, "account") {
        Some((acct_idx, _)) => decode_account_at(doc, acct_idx, encode_unmapped_glyphs)?,
        None => Account::default(),
    };
    let spoiler_text = sanitize_inline_field(
        doc.field_str(obj, "spoiler_text").unwrap_or(""),
        encode_unmapped_glyphs,
    );
    let sensitive = doc.field_bool(obj, "sensitive").unwrap_or(!spoiler_text.is_empty());
    let visibility = doc
        .field_str(obj, "visibility")
        .and_then(Visibility::parse)
        .unwrap_or(Visibility::Public);
    let language = doc
        .field_str(obj, "language")
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_inline_field(s, false));
    let in_reply_to_id = doc
        .field_id_str(obj, "in_reply_to_id")
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_inline_field(s, false));
    let url = doc
        .field_str(obj, "url")
        .or_else(|| doc.field_str(obj, "uri"))
        .filter(|s| !s.is_empty())
        .map(|s| sanitize_inline_field(s, false));

    let emojis = decode_emojis_field(doc, obj);
    let raw_html = doc.field_str(obj, "content").unwrap_or("");
    let reduced = if raw_html.is_empty() {
        let fallback_text = doc.field_str(obj, "text").unwrap_or("");
        ReducedStatusHtml {
            text: sanitize_console_text(fallback_text, encode_unmapped_glyphs),
            links: Vec::new(),
            remote_images_blocked: 0,
        }
    } else {
        reduce_status_html(raw_html, &emojis, encode_unmapped_glyphs)
    };

    let mut media_attachments = Vec::new();
    if let Some((ma_idx, ma_node)) = doc.field(obj, "media_attachments") {
        if ma_node.kind == Kind::Array {
            for (m_idx, _) in doc.children(ma_idx) {
                if let Ok(m) = decode_media_at(doc, m_idx, encode_unmapped_glyphs) {
                    media_attachments.push(m);
                }
            }
        }
    }

    let poll = match doc.field(obj, "poll") {
        Some((p_idx, p_node)) if p_node.kind == Kind::Object => {
            decode_poll_at(doc, p_idx, encode_unmapped_glyphs).ok()
        }
        _ => None,
    };

    let reblog = if allow_reblog {
        match doc.field(obj, "reblog") {
            Some((rb_idx, rb_node)) if rb_node.kind == Kind::Object => {
                Some(Box::new(decode_status_at(doc, rb_idx, encode_unmapped_glyphs, false)?))
            }
            _ => None,
        }
    } else {
        None
    };

    Ok(Status {
        id: sanitize_inline_field(id, false),
        created_at,
        account,
        spoiler_text,
        sensitive,
        visibility,
        language,
        in_reply_to_id,
        url,
        content_text: reduced.text,
        links: reduced.links,
        remote_images_blocked: reduced.remote_images_blocked,
        emojis,
        media_attachments,
        poll,
        replies_count: doc.field_u64(obj, "replies_count").unwrap_or(0),
        reblogs_count: doc.field_u64(obj, "reblogs_count").unwrap_or(0),
        favourites_count: doc.field_u64(obj, "favourites_count").unwrap_or(0),
        reblogged: doc.field_bool(obj, "reblogged").unwrap_or(false),
        favourited: doc.field_bool(obj, "favourited").unwrap_or(false),
        bookmarked: doc.field_bool(obj, "bookmarked").unwrap_or(false),
        edited_at: doc
            .field_str(obj, "edited_at")
            .filter(|s| !s.is_empty())
            .map(|s| sanitize_inline_field(s, false)),
        reblog,
    })
}

pub fn decode_status_context(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<StatusContext, ApiError> {
    check_api_error(doc, redact_tok)?;
    if doc.node(0)?.kind != Kind::Object {
        return Err(ApiError::Malformed("status context must be a JSON object"));
    }
    let mut ancestors = Vec::new();
    if let Some((a_idx, a_node)) = doc.field(0, "ancestors") {
        if a_node.kind == Kind::Array {
            for (idx, _) in doc.children(a_idx) {
                ancestors.push(decode_status_at(doc, idx, encode_unmapped_glyphs, true)?);
            }
        }
    }
    let mut descendants = Vec::new();
    if let Some((d_idx, d_node)) = doc.field(0, "descendants") {
        if d_node.kind == Kind::Array {
            for (idx, _) in doc.children(d_idx) {
                descendants.push(decode_status_at(doc, idx, encode_unmapped_glyphs, true)?);
            }
        }
    }
    Ok(StatusContext {
        ancestors,
        descendants,
    })
}

pub fn decode_notification(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<Notification, ApiError> {
    check_api_error(doc, redact_tok)?;
    decode_notification_v1_at(doc, 0, encode_unmapped_glyphs)
}

/// Decodes either `/api/v2/notifications` grouped notifications (`{"notification_groups":[...],"accounts":[...],"statuses":[...]}`)
/// or `/api/v1/notifications` top-level JSON array.
pub fn decode_notifications(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<Vec<Notification>, ApiError> {
    check_api_error(doc, redact_tok)?;
    let root = doc.node(0)?;
    if root.kind == Kind::Array {
        let mut out = Vec::new();
        for (idx, _) in doc.children(0) {
            out.push(decode_notification_v1_at(doc, idx, encode_unmapped_glyphs)?);
        }
        return Ok(out);
    }
    if root.kind == Kind::Object {
        if let Some((groups_idx, groups_node)) = doc.field(0, "notification_groups") {
            if groups_node.kind == Kind::Array {
                let mut accounts = Vec::new();
                if let Some((accts_idx, accts_node)) = doc.field(0, "accounts") {
                    if accts_node.kind == Kind::Array {
                        for (a_idx, _) in doc.children(accts_idx) {
                            if let Ok(a) = decode_account_at(doc, a_idx, encode_unmapped_glyphs) {
                                accounts.push(a);
                            }
                        }
                    }
                }
                let mut statuses = Vec::new();
                if let Some((sts_idx, sts_node)) = doc.field(0, "statuses") {
                    if sts_node.kind == Kind::Array {
                        for (s_idx, _) in doc.children(sts_idx) {
                            if let Ok(s) = decode_status_at(doc, s_idx, encode_unmapped_glyphs, true) {
                                statuses.push(s);
                            }
                        }
                    }
                }
                let mut out = Vec::new();
                for (g_idx, g_node) in doc.children(groups_idx) {
                    if g_node.kind != Kind::Object {
                        continue;
                    }
                    let id = doc
                        .field_id_str(g_idx, "most_recent_notification_id")
                        .or_else(|| doc.field_str(g_idx, "group_key"))
                        .unwrap_or("0");
                    let kind = sanitize_inline_field(doc.field_str(g_idx, "type").unwrap_or("notification"), false);
                    let created_at = sanitize_inline_field(
                        doc.field_str(g_idx, "latest_page_notification_at")
                            .or_else(|| doc.field_str(g_idx, "created_at"))
                            .unwrap_or(""),
                        false,
                    );
                    let count = doc.field_u64(g_idx, "notifications_count").unwrap_or(1);
                    let sample_acct_id = doc
                        .field(g_idx, "sample_account_ids")
                        .and_then(|(sa_idx, sa_node)| {
                            (sa_node.kind == Kind::Array)
                                .then(|| {
                                    doc.children(sa_idx)
                                        .next()
                                        .map(|(_, n)| n.text.as_str())
                                })
                                .flatten()
                        });
                    let account = sample_acct_id
                        .and_then(|aid| accounts.iter().find(|a| a.id == aid).cloned())
                        .unwrap_or_default();
                    let status = doc
                        .field_id_str(g_idx, "status_id")
                        .and_then(|sid| statuses.iter().find(|s| s.id == sid).cloned());
                    out.push(Notification {
                        id: sanitize_inline_field(id, false),
                        kind,
                        created_at,
                        account,
                        notifications_count: count,
                        status,
                    });
                }
                return Ok(out);
            }
        }
    }
    Err(ApiError::Malformed(
        "notifications response must be a v1 array or v2 notification_groups object",
    ))
}

fn decode_notification_v1_at(
    doc: &MastJson,
    obj: u16,
    encode_unmapped_glyphs: bool,
) -> Result<Notification, ApiError> {
    if doc.node(obj)?.kind != Kind::Object {
        return Err(ApiError::Malformed("notification must be a JSON object"));
    }
    let id = doc
        .field_id_str(obj, "id")
        .filter(|s| !s.is_empty())
        .ok_or(ApiError::Malformed("notification missing id"))?;
    let kind = sanitize_inline_field(doc.field_str(obj, "type").unwrap_or("notification"), false);
    let created_at = sanitize_inline_field(doc.field_str(obj, "created_at").unwrap_or(""), false);
    let account = match doc.field(obj, "account") {
        Some((a_idx, _)) => decode_account_at(doc, a_idx, encode_unmapped_glyphs)?,
        None => Account::default(),
    };
    let status = match doc.field(obj, "status") {
        Some((s_idx, s_node)) if s_node.kind == Kind::Object => {
            Some(decode_status_at(doc, s_idx, encode_unmapped_glyphs, true)?)
        }
        _ => None,
    };
    Ok(Notification {
        id: sanitize_inline_field(id, false),
        kind,
        created_at,
        account,
        notifications_count: 1,
        status,
    })
}

pub fn decode_search_results(
    doc: &MastJson,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
) -> Result<SearchResults, ApiError> {
    check_api_error(doc, redact_tok)?;
    if doc.node(0)?.kind != Kind::Object {
        return Err(ApiError::Malformed("search response must be a JSON object"));
    }
    let mut accounts = Vec::new();
    if let Some((a_idx, a_node)) = doc.field(0, "accounts") {
        if a_node.kind == Kind::Array {
            for (idx, _) in doc.children(a_idx) {
                if let Ok(a) = decode_account_at(doc, idx, encode_unmapped_glyphs) {
                    accounts.push(a);
                }
            }
        }
    }
    let mut hashtags = Vec::new();
    if let Some((h_idx, h_node)) = doc.field(0, "hashtags") {
        if h_node.kind == Kind::Array {
            for (idx, node) in doc.children(h_idx) {
                if node.kind == Kind::Object {
                    if let Some(name) = doc.field_str(idx, "name").filter(|s| !s.is_empty()) {
                        hashtags.push(sanitize_inline_field(name, encode_unmapped_glyphs));
                    }
                }
            }
        }
    }
    let mut statuses = Vec::new();
    if let Some((s_idx, s_node)) = doc.field(0, "statuses") {
        if s_node.kind == Kind::Array {
            for (idx, _) in doc.children(s_idx) {
                if let Ok(st) = decode_status_at(doc, idx, encode_unmapped_glyphs, true) {
                    statuses.push(st);
                }
            }
        }
    }
    Ok(SearchResults {
        accounts,
        hashtags,
        statuses,
    })
}

// ============================================================================
// Server-Sent Events (`/api/v1/streaming`) Framer (`mind::sse::Stream`)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamEvent {
    Update(Status),
    StatusUpdate(Status),
    Notification(Notification),
    Delete(String),
    Unknown { kind: String, data: String },
}

/// Stateful byte-chunk SSE framer for `/api/v1/streaming` (`issues/254` §2).
pub struct StreamFramer {
    inner: sse::Stream,
}

impl StreamFramer {
    pub fn new() -> Self {
        Self {
            inner: sse::Stream::new(STREAM_EVENT_MAX),
        }
    }

    pub fn last_id(&self) -> &str {
        self.inner.last_id()
    }

    /// Feeds arbitrary incoming bytes (safe across every single-byte cut) and appends complete raw SSE events.
    pub fn push(&mut self, bytes: &[u8], out: &mut Vec<sse::Event>) -> Result<(), sse::Error> {
        let _ = self.inner.feed(bytes, &mut |ev| {
            out.push(ev);
            true
        })?;
        Ok(())
    }
}

impl Default for StreamFramer {
    fn default() -> Self {
        Self::new()
    }
}

/// Decodes a framed `sse::Event` using a caller-supplied JSON parser (`IsolatedParser` on MIND Core, `MC-11.11`).
pub fn decode_stream_event_with<F>(
    ev: &sse::Event,
    redact_tok: Option<&str>,
    encode_unmapped_glyphs: bool,
    mut parse_json: F,
) -> Result<StreamEvent, ApiError>
where
    F: FnMut(&[u8]) -> Result<MastJson, ApiError>,
{
    let payload = ev.data.trim();
    match ev.kind.as_str() {
        "update" => {
            let doc = parse_json(payload.as_bytes())?;
            Ok(StreamEvent::Update(decode_status(
                &doc,
                redact_tok,
                encode_unmapped_glyphs,
            )?))
        }
        "status.update" => {
            let doc = parse_json(payload.as_bytes())?;
            Ok(StreamEvent::StatusUpdate(decode_status(
                &doc,
                redact_tok,
                encode_unmapped_glyphs,
            )?))
        }
        "notification" => {
            let doc = parse_json(payload.as_bytes())?;
            Ok(StreamEvent::Notification(decode_notification(
                &doc,
                redact_tok,
                encode_unmapped_glyphs,
            )?))
        }
        "delete" => {
            let clean = payload.trim().trim_matches('"');
            if !is_valid_cursor_id(clean) {
                return Err(ApiError::Malformed("invalid status ID in delete SSE event"));
            }
            Ok(StreamEvent::Delete(String::from(clean)))
        }
        other => Ok(StreamEvent::Unknown {
            kind: sanitize_inline_field(other, false),
            data: sanitize_inline_field(payload, encode_unmapped_glyphs),
        }),
    }
}

/// Host-test convenience wrapper using `MastJson::from_bytes_local`.
pub fn decode_stream_event_local(
    ev: &sse::Event,
    encode_unmapped_glyphs: bool,
) -> Result<StreamEvent, ApiError> {
    decode_stream_event_with(ev, None, encode_unmapped_glyphs, MastJson::from_bytes_local)
}
