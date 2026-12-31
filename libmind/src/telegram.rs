//! Telegram Bot API client protocol, JSON encoders/decoders, `multipart/form-data` document upload helpers, token
//! redaction, HTTP 429 `retry_after` backoff, and console text sanitization (`#![no_std]` + `alloc`, 253-COM-0006,
//! `issues/253-telegram-and-whatsapp-text-client.md` stage 1).
//!
//! Decoders operate over flat `TgJsonNode` tables produced either by an isolated `mind::parse::Session` helper process
//! (`parse.wit` `json` + `json-text`, MC-11.11) on MIND Core or by `mind::json::walk_with` in host tests.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use crate::font16;
use crate::http::{self, Error as HttpError, RetryAfter, Source};
use crate::json::{self, Kind};
use crate::multipart::{Multipart, Part};

/// Telegram Bot API maximum text length per message in Unicode scalar values.
pub const MAX_MESSAGE_CHARS: usize = 4096;
/// Telegram Bot API maximum caption length in Unicode scalar values.
pub const MAX_CAPTION_CHARS: usize = 1024;
/// Upper bound on automatic `retry_after` sleep in a single command (seconds).
pub const MAX_RETRY_AFTER_SECS: u64 = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TgError {
    InvalidToken(&'static str),
    InvalidTarget(&'static str),
    InvalidText(&'static str),
    InvalidPath(&'static str),
    Multipart,
}

impl TgError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidToken(s)
            | Self::InvalidTarget(s)
            | Self::InvalidText(s)
            | Self::InvalidPath(s) => s,
            Self::Multipart => "invalid multipart form field or file boundary collision",
        }
    }
}

/// Decoded error or refusal from a Telegram Bot API JSON response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotApiError {
    Api {
        error_code: i64,
        description: String,
        retry_after: Option<u64>,
    },
    Malformed(&'static str),
}

/// Destination chat identifier: numeric `i64` (negative for groups/supergroups/channels) or `@channelusername`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatTarget {
    Id(i64),
    Username(String),
}

impl ChatTarget {
    pub fn parse(raw: &str) -> Result<Self, TgError> {
        let s = raw.trim();
        if s.is_empty() {
            return Err(TgError::InvalidTarget("chat target cannot be empty"));
        }
        if let Ok(id) = s.parse::<i64>() {
            return Ok(Self::Id(id));
        }
        if s.starts_with('@')
            && s.len() >= 5
            && s.len() <= 64
            && s[1..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Ok(Self::Username(String::from(s)));
        }
        Err(TgError::InvalidTarget(
            "chat target must be an integer chat_id or @username",
        ))
    }

    pub fn display_string(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Username(u) => u.clone(),
        }
    }
}

/// Bot identity returned by `getMe`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotUser {
    pub id: i64,
    pub is_bot: bool,
    pub first_name: String,
    pub username: String,
}

/// Chat descriptor inside a message or update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TgChat {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
}

impl TgChat {
    pub fn display_name(&self) -> String {
        if !self.title.is_empty() {
            self.title.clone()
        } else if !self.first_name.is_empty() || !self.last_name.is_empty() {
            let full = format!("{} {}", self.first_name, self.last_name);
            String::from(full.trim())
        } else if !self.username.is_empty() {
            format!("@{}", self.username)
        } else {
            self.id.to_string()
        }
    }
}

/// Message author descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TgSender {
    pub id: i64,
    pub is_bot: bool,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
}

impl TgSender {
    pub fn display_name(&self) -> String {
        if !self.username.is_empty() {
            format!("@{}", self.username)
        } else if !self.first_name.is_empty() || !self.last_name.is_empty() {
            let full = format!("{} {}", self.first_name, self.last_name);
            String::from(full.trim())
        } else {
            self.id.to_string()
        }
    }
}

/// Media item attached to a Telegram message, rendered as a safe text placeholder (`issues/253` §0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TgMedia {
    Photo {
        file_id: String,
        width: u32,
        height: u32,
        file_size: Option<u64>,
    },
    Document {
        file_id: String,
        file_name: String,
        mime_type: String,
        file_size: Option<u64>,
    },
    Voice {
        file_id: String,
        duration_secs: u32,
        file_size: Option<u64>,
    },
    Video {
        file_id: String,
        width: u32,
        height: u32,
        duration_secs: u32,
        file_size: Option<u64>,
    },
    Audio {
        file_id: String,
        title: String,
        duration_secs: u32,
        file_size: Option<u64>,
    },
}

impl TgMedia {
    pub fn file_id(&self) -> &str {
        match self {
            Self::Photo { file_id, .. }
            | Self::Document { file_id, .. }
            | Self::Voice { file_id, .. }
            | Self::Video { file_id, .. }
            | Self::Audio { file_id, .. } => file_id.as_str(),
        }
    }

    pub fn default_filename(&self) -> String {
        let raw = match self {
            Self::Document { file_name, file_id, .. } if !file_name.is_empty() => file_name.clone(),
            Self::Photo { file_id, .. } => format!("{file_id}.jpg"),
            Self::Voice { file_id, .. } => format!("{file_id}.ogg"),
            Self::Video { file_id, .. } => format!("{file_id}.mp4"),
            Self::Audio { file_id, .. } => format!("{file_id}.mp3"),
            Self::Document { file_id, .. } => format!("{file_id}.bin"),
        };
        let clean: String = raw
            .rsplit(['/', '\\', ':'])
            .next()
            .unwrap_or("media.bin")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .take(48)
            .collect();
        if clean.is_empty() || clean == "." || clean == ".." {
            String::from("media.bin")
        } else {
            clean
        }
    }

    pub fn placeholder(&self) -> String {
        match self {
            Self::Photo {
                file_id,
                width,
                height,
                file_size,
            } => match file_size {
                Some(sz) => format!("[photo {width}x{height}, {}, id={file_id}]", human_bytes(*sz)),
                None => format!("[photo {width}x{height}, id={file_id}]"),
            },
            Self::Document {
                file_id,
                file_name,
                file_size,
                ..
            } => {
                let name = if file_name.is_empty() { "document" } else { file_name.as_str() };
                match file_size {
                    Some(sz) => format!("[file {name}, {}, id={file_id}]", human_bytes(*sz)),
                    None => format!("[file {name}, id={file_id}]"),
                }
            }
            Self::Voice {
                file_id,
                duration_secs,
                ..
            } => format!(
                "[voice {}:{:02}, id={file_id}]",
                duration_secs / 60,
                duration_secs % 60
            ),
            Self::Video {
                file_id,
                width,
                height,
                duration_secs,
                ..
            } => format!(
                "[video {width}x{height} {}:{:02}, id={file_id}]",
                duration_secs / 60,
                duration_secs % 60
            ),
            Self::Audio {
                file_id,
                title,
                duration_secs,
                ..
            } => {
                let label = if title.is_empty() { "audio" } else { title.as_str() };
                format!(
                    "[audio {label} {}:{:02}, id={file_id}]",
                    duration_secs / 60,
                    duration_secs % 60
                )
            }
        }
    }
}

fn human_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{} MB", bytes.saturating_add(512 * 1024) / (1024 * 1024))
    } else if bytes >= 1024 {
        format!("{} KB", bytes.saturating_add(512) / 1024)
    } else {
        format!("{bytes} B")
    }
}

/// Flattened numbered inline-keyboard button (`issues/253` §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TgInlineButton {
    pub number: usize,
    pub text: String,
    pub url: Option<String>,
    pub callback_data: Option<String>,
}

/// Decoded Telegram message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TgMessage {
    pub message_id: i64,
    pub date: u64,
    pub edit_date: Option<u64>,
    pub chat: TgChat,
    pub from: Option<TgSender>,
    pub reply_to_message_id: Option<i64>,
    pub text: String,
    pub media: Vec<TgMedia>,
    pub buttons: Vec<TgInlineButton>,
}

/// One update item returned by `getUpdates`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TgUpdate {
    pub update_id: i64,
    pub edited: bool,
    pub message: Option<TgMessage>,
    pub callback_query_id: Option<String>,
    pub callback_data: Option<String>,
}

/// Decoded `getUpdates` batch with the exact `next_offset` (`max(update_id) + 1`) to persist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdatesBatch {
    pub updates: Vec<TgUpdate>,
    pub next_offset: Option<i64>,
}

/// File descriptor returned by `getFile`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TgFile {
    pub file_id: String,
    pub file_unique_id: String,
    pub file_size: Option<u64>,
    pub file_path: Option<String>,
}

/// Validates a Telegram Bot API token (`<digits>:<secret>`) so malformed or multi-line values never enter URLs.
pub fn validate_bot_token(token: &str) -> Result<(), TgError> {
    let t = token.trim();
    if t.len() < 12 || t.len() > 160 {
        return Err(TgError::InvalidToken("bot token length must be 12..=160 characters"));
    }
    let Some((bot_id, secret)) = t.split_once(':') else {
        return Err(TgError::InvalidToken("bot token must have <bot_id>:<secret> form"));
    };
    if bot_id.is_empty() || bot_id.len() > 20 || !bot_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(TgError::InvalidToken("bot token prefix must be numeric bot ID"));
    }
    if secret.len() < 8
        || !secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(TgError::InvalidToken(
            "bot token secret contains disallowed characters",
        ));
    }
    Ok(())
}

/// Builds `/bot<token>/<method>` after validating both `token` and `method`.
pub fn api_path(token: &str, method: &str) -> Result<String, TgError> {
    validate_bot_token(token)?;
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(TgError::InvalidPath("invalid Bot API method name"));
    }
    Ok(format!("/bot{}/{method}", token.trim()))
}

/// Validates a server-supplied `file_path` against traversal or query injection and builds `/file/bot<token>/<path>`.
pub fn file_download_path(token: &str, file_path: &str) -> Result<String, TgError> {
    validate_bot_token(token)?;
    let p = file_path.trim_start_matches('/');
    if p.is_empty()
        || p.len() > 512
        || !p.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_')
        })
        || p.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(TgError::InvalidPath(
            "refusing unsafe or traversal file_path from server",
        ));
    }
    Ok(format!("/file/bot{}/{p}", token.trim()))
}

/// Redacts any explicit `token` and any `/bot<id>:<secret>` URL fragment so tokens never leak to logs (`MC-10.3`).
pub fn redact_token(text: &str, token: Option<&str>) -> String {
    let mut work = match token.map(str::trim).filter(|t| !t.is_empty()) {
        Some(tok) => text.replace(tok, "<REDACTED>"),
        None => String::from(text),
    };
    // Also scrub `/bot<digits>:<tokenchars>` patterns even if `token` was not passed.
    let mut out = String::with_capacity(work.len());
    let mut rest = work.as_str();
    while let Some(pos) = rest.find("/bot") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 4..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == ':' || c == '_' || c == '-'))
            .unwrap_or(after.len());
        let candidate = &after[..end];
        if candidate.contains(':') {
            out.push_str("/bot<REDACTED>");
            rest = &after[end..];
        } else {
            out.push_str("/bot");
            rest = after;
        }
    }
    out.push_str(rest);
    work.clear();
    out
}

/// Sanitizes untrusted UTF-8 text: strips bidi overrides, replaces C0/C1 control characters with `?` (`MC-11.5`), and
/// optionally formats glyphs absent from MIND Core's 8x16 bitmap font (`font16::CODES`, e.g. emoji/CJK) as `<U+XXXX>`
/// (`issues/253` §0).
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
    let s = sanitize_console_text(input, encode_unmapped_glyphs);
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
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

/// Formats one message for console output, including author, chat, reply link, text, media placeholders, and numbered
/// inline buttons.
pub fn format_message_display(msg: &TgMessage, encode_unmapped_glyphs: bool) -> String {
    let chat_label = sanitize_inline_field(&msg.chat.display_name(), encode_unmapped_glyphs);
    let author = msg
        .from
        .as_ref()
        .map(|f| sanitize_inline_field(&f.display_name(), encode_unmapped_glyphs))
        .unwrap_or_else(|| chat_label.clone());

    let mut head = format!("[chat {} {} #{id}] {author}", msg.chat.id, chat_label, id = msg.message_id);
    if let Some(reply_id) = msg.reply_to_message_id {
        head.push_str(&format!(" (reply to #{reply_id})"));
    }
    if msg.edit_date.is_some() {
        head.push_str(" [edited]");
    }
    head.push_str(": ");

    let mut parts: Vec<String> = Vec::new();
    let clean_text = sanitize_console_text(&msg.text, encode_unmapped_glyphs);
    if !clean_text.is_empty() {
        parts.push(clean_text);
    }
    for m in &msg.media {
        parts.push(sanitize_inline_field(&m.placeholder(), encode_unmapped_glyphs));
    }
    let mut out = head;
    if parts.is_empty() {
        out.push_str("[service message]");
    } else {
        out.push_str(&parts.join(" "));
    }
    for btn in &msg.buttons {
        let label = sanitize_inline_field(&btn.text, encode_unmapped_glyphs);
        match &btn.url {
            Some(url) => {
                let u = sanitize_inline_field(url, false);
                out.push_str(&format!("\n  [{}] {} <{}>", btn.number, label, u));
            }
            None => out.push_str(&format!("\n  [{}] {}", btn.number, label)),
        }
    }
    out
}

// ============================================================================
// JSON request builders
// ============================================================================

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

fn push_chat_id_field(out: &mut String, chat: &ChatTarget) {
    out.push_str("\"chat_id\":");
    match chat {
        ChatTarget::Id(id) => out.push_str(&id.to_string()),
        ChatTarget::Username(u) => push_json_escaped(out, u),
    }
}

pub fn encode_get_updates(offset: Option<i64>, timeout_secs: u32, limit: u8) -> String {
    let clamped_limit = limit.clamp(1, 100);
    let mut out = String::from("{");
    if let Some(off) = offset {
        out.push_str(&format!("\"offset\":{off},"));
    }
    out.push_str(&format!(
        "\"timeout\":{timeout_secs},\"limit\":{clamped_limit},\"allowed_updates\":[\"message\",\"edited_message\",\"channel_post\",\"edited_channel_post\",\"callback_query\"]}}"
    ));
    out
}

/// Encodes `sendMessage` with `parse_mode` omitted/off by default (`issues/253` §1).
pub fn encode_send_message(
    chat: &ChatTarget,
    text: &str,
    reply_to_message_id: Option<i64>,
) -> Result<String, TgError> {
    if text.is_empty() {
        return Err(TgError::InvalidText("message text cannot be empty"));
    }
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(TgError::InvalidText("message exceeds Telegram's 4096-character limit"));
    }
    let mut out = String::from("{");
    push_chat_id_field(&mut out, chat);
    out.push_str(",\"text\":");
    push_json_escaped(&mut out, text);
    if let Some(reply_id) = reply_to_message_id {
        out.push_str(&format!(",\"reply_to_message_id\":{reply_id}"));
    }
    out.push('}');
    Ok(out)
}

pub fn encode_edit_message_text(
    chat: &ChatTarget,
    message_id: i64,
    text: &str,
) -> Result<String, TgError> {
    if text.is_empty() {
        return Err(TgError::InvalidText("edited message text cannot be empty"));
    }
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(TgError::InvalidText("message exceeds Telegram's 4096-character limit"));
    }
    let mut out = String::from("{");
    push_chat_id_field(&mut out, chat);
    out.push_str(&format!(",\"message_id\":{message_id},\"text\":"));
    push_json_escaped(&mut out, text);
    out.push('}');
    Ok(out)
}

pub fn encode_delete_message(chat: &ChatTarget, message_id: i64) -> String {
    let mut out = String::from("{");
    push_chat_id_field(&mut out, chat);
    out.push_str(&format!(",\"message_id\":{message_id}}}"));
    out
}

pub fn encode_get_file(file_id: &str) -> Result<String, TgError> {
    let f = file_id.trim();
    if f.is_empty() || f.len() > 256 || f.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return Err(TgError::InvalidPath("invalid Telegram file_id"));
    }
    let mut out = String::from("{\"file_id\":");
    push_json_escaped(&mut out, f);
    out.push('}');
    Ok(out)
}

pub fn encode_answer_callback_query(callback_query_id: &str, text: Option<&str>) -> Result<String, TgError> {
    let id = callback_query_id.trim();
    if id.is_empty() || id.len() > 128 {
        return Err(TgError::InvalidPath("invalid callback_query_id"));
    }
    let mut out = String::from("{\"callback_query_id\":");
    push_json_escaped(&mut out, id);
    if let Some(t) = text {
        if t.chars().count() > 200 {
            return Err(TgError::InvalidText("callback answer exceeds 200 characters"));
        }
        out.push_str(",\"text\":");
        push_json_escaped(&mut out, t);
    }
    out.push('}');
    Ok(out)
}

/// Validates and builds `Content-Type` header value (`multipart/form-data; boundary=...`) for a `Multipart` body.
pub fn multipart_content_type(body: &Multipart<'_, '_>) -> String {
    format!("multipart/form-data; boundary={}", body.boundary())
}

/// Builds a `Multipart` `sendDocument` body over caller-owned part storage.
pub fn init_send_document_parts<'a>(
    chat_id_text: &'a str,
    filename: &'a str,
    media_type: &'a str,
    file_len: u64,
    source: &'a mut dyn Source,
    caption: Option<&'a str>,
) -> Result<Vec<Part<'a>>, TgError> {
    if chat_id_text.is_empty() {
        return Err(TgError::InvalidTarget("chat_id cannot be empty"));
    }
    if filename.is_empty()
        || filename.len() > 200
        || filename.bytes().any(|b| b < 0x20 || b == 0x7F || b == b'"' || b == b'\\' || b == b'/')
    {
        return Err(TgError::InvalidPath("document filename must be a clean basename"));
    }
    if let Some(cap) = caption {
        if cap.chars().count() > MAX_CAPTION_CHARS {
            return Err(TgError::InvalidText("caption exceeds Telegram's 1024-character limit"));
        }
    }
    let mut parts = Vec::with_capacity(3);
    parts.push(Part::Field {
        name: "chat_id",
        value: chat_id_text.as_bytes(),
    });
    if let Some(cap) = caption {
        if !cap.is_empty() {
            parts.push(Part::Field {
                name: "caption",
                value: cap.as_bytes(),
            });
        }
    }
    parts.push(Part::File {
        name: "document",
        filename,
        media: media_type,
        length: file_len,
        source,
    });
    Ok(parts)
}

pub fn new_multipart<'p, 'a>(parts: &'p mut [Part<'a>], random: [u8; 16]) -> Result<Multipart<'p, 'a>, TgError> {
    Multipart::new(parts, random).map_err(|_: HttpError| TgError::Multipart)
}

// ============================================================================
// Flat JSON node table (`parse.wit` & `mind::json::walk_with` compatible)
// ============================================================================

/// One node in document order from `parse::json` (+ `parse::json_text`) or `mind::json::walk_with`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TgJsonNode {
    pub kind: Kind,
    pub parent: Option<u16>,
    pub key: String,
    pub text: String,
}

/// Bounded indexed JSON document for zero-recursion typed Bot API extraction.
pub struct TgJson {
    nodes: Vec<TgJsonNode>,
}

impl TgJson {
    pub fn from_nodes(nodes: Vec<TgJsonNode>) -> Result<Self, BotApiError> {
        if nodes.is_empty() || nodes.len() > json::VALUES_MAX {
            return Err(BotApiError::Malformed("empty or oversized JSON token list"));
        }
        if nodes[0].parent.is_some() {
            return Err(BotApiError::Malformed("root JSON node cannot have parent"));
        }
        for (idx, n) in nodes.iter().enumerate().skip(1) {
            let Some(p) = n.parent else {
                return Err(BotApiError::Malformed("multiple root JSON nodes"));
            };
            if (p as usize) >= idx {
                return Err(BotApiError::Malformed("out-of-order JSON parent index"));
            }
        }
        Ok(Self { nodes })
    }

    /// Walks raw UTF-8 JSON bytes locally (for host tests; MIND Core programs use `mind::parse::Session`).
    pub fn from_bytes_local(bytes: &[u8]) -> Result<Self, BotApiError> {
        let mut scratch = vec![0u8; json::STRING_MAX];
        let mut nodes = Vec::new();
        json::walk_with(bytes, &mut scratch, &mut |_idx, v| {
            let key = core::str::from_utf8(v.key).map_err(|_| json::Malformed)?;
            let text = core::str::from_utf8(v.text).map_err(|_| json::Malformed)?;
            nodes.push(TgJsonNode {
                kind: v.kind,
                parent: v.parent,
                key: String::from(key),
                text: String::from(text),
            });
            Ok(())
        })
        .map_err(|_| BotApiError::Malformed("malformed JSON syntax"))?;
        Self::from_nodes(nodes)
    }

    fn node(&self, idx: u16) -> Result<&TgJsonNode, BotApiError> {
        self.nodes
            .get(idx as usize)
            .ok_or(BotApiError::Malformed("JSON node index out of bounds"))
    }

    fn children(&self, parent: u16) -> impl Iterator<Item = (u16, &TgJsonNode)> {
        self.nodes
            .iter()
            .enumerate()
            .skip(parent as usize + 1)
            .filter_map(move |(i, n)| (n.parent == Some(parent)).then_some((i as u16, n)))
    }

    fn field(&self, obj: u16, key: &str) -> Option<(u16, &TgJsonNode)> {
        self.children(obj).find(|(_, n)| n.key == key)
    }

    fn field_str(&self, obj: u16, key: &str) -> Option<&str> {
        let (_, n) = self.field(obj, key)?;
        (n.kind == Kind::String).then_some(n.text.as_str())
    }

    fn field_bool(&self, obj: u16, key: &str) -> Option<bool> {
        let (_, n) = self.field(obj, key)?;
        match n.kind {
            Kind::True => Some(true),
            Kind::False => Some(false),
            _ => None,
        }
    }

    fn field_i64(&self, obj: u16, key: &str) -> Option<i64> {
        let (_, n) = self.field(obj, key)?;
        (n.kind == Kind::Number).then(|| n.text.parse::<i64>().ok())?
    }

    fn field_u64(&self, obj: u16, key: &str) -> Option<u64> {
        let (_, n) = self.field(obj, key)?;
        (n.kind == Kind::Number).then(|| n.text.parse::<u64>().ok())?
    }

    fn field_u32(&self, obj: u16, key: &str) -> Option<u32> {
        self.field_u64(obj, key).and_then(|v| u32::try_from(v).ok())
    }
}

/// Checks the Bot API outer envelope `{"ok": bool, "result": ..., "error_code": ..., "description": ..., "parameters": {"retry_after": ...}}`
/// and returns the node index of `"result"`.
fn unwrap_result(doc: &TgJson, redact_tok: Option<&str>) -> Result<u16, BotApiError> {
    let root = doc.node(0)?;
    if root.kind != Kind::Object {
        return Err(BotApiError::Malformed("Bot API root must be a JSON object"));
    }
    let ok = doc
        .field_bool(0, "ok")
        .ok_or(BotApiError::Malformed("Bot API response missing boolean 'ok'"))?;
    if !ok {
        let error_code = doc.field_i64(0, "error_code").unwrap_or(0);
        let raw_desc = doc.field_str(0, "description").unwrap_or("Bot API error");
        let description = sanitize_inline_field(&redact_token(raw_desc, redact_tok), false);
        let retry_after = doc.field(0, "parameters").and_then(|(p_idx, p_node)| {
            if p_node.kind == Kind::Object {
                doc.field_u64(p_idx, "retry_after")
            } else {
                None
            }
        });
        return Err(BotApiError::Api {
            error_code,
            description,
            retry_after,
        });
    }
    let (res_idx, _) = doc
        .field(0, "result")
        .ok_or(BotApiError::Malformed("Bot API ok=true response missing 'result'"))?;
    Ok(res_idx)
}

/// Computes the HTTP 429 backoff delay in seconds (`1..=MAX_RETRY_AFTER_SECS`) from either Bot API JSON
/// `parameters.retry_after` or the HTTP `Retry-After` header.
pub fn backoff_seconds(
    api_err: Option<&BotApiError>,
    http_retry: Option<RetryAfter>,
    now_unix: Option<u64>,
) -> Option<u64> {
    if let Some(BotApiError::Api {
        retry_after: Some(secs),
        ..
    }) = api_err
    {
        return Some((*secs).clamp(1, MAX_RETRY_AFTER_SECS));
    }
    match http_retry {
        Some(RetryAfter::Seconds(s)) => Some(s.clamp(1, MAX_RETRY_AFTER_SECS)),
        Some(RetryAfter::Date(until)) => {
            let now = now_unix?;
            Some(until.saturating_sub(now).clamp(1, MAX_RETRY_AFTER_SECS))
        }
        None => None,
    }
}

pub fn decode_get_me(doc: &TgJson, token: Option<&str>) -> Result<BotUser, BotApiError> {
    let res = unwrap_result(doc, token)?;
    if doc.node(res)?.kind != Kind::Object {
        return Err(BotApiError::Malformed("getMe result must be an object"));
    }
    let id = doc
        .field_i64(res, "id")
        .ok_or(BotApiError::Malformed("getMe result missing 'id'"))?;
    let is_bot = doc.field_bool(res, "is_bot").unwrap_or(true);
    let first_name = String::from(doc.field_str(res, "first_name").unwrap_or(""));
    let username = String::from(doc.field_str(res, "username").unwrap_or(""));
    Ok(BotUser {
        id,
        is_bot,
        first_name,
        username,
    })
}

pub fn decode_bool_result(doc: &TgJson, token: Option<&str>) -> Result<bool, BotApiError> {
    let res = unwrap_result(doc, token)?;
    match doc.node(res)?.kind {
        Kind::True => Ok(true),
        Kind::False => Ok(false),
        _ => Err(BotApiError::Malformed("expected boolean result")),
    }
}

pub fn decode_get_file(doc: &TgJson, token: Option<&str>) -> Result<TgFile, BotApiError> {
    let res = unwrap_result(doc, token)?;
    if doc.node(res)?.kind != Kind::Object {
        return Err(BotApiError::Malformed("getFile result must be an object"));
    }
    let file_id = doc
        .field_str(res, "file_id")
        .ok_or(BotApiError::Malformed("getFile missing 'file_id'"))?;
    let file_unique_id = doc.field_str(res, "file_unique_id").unwrap_or("");
    let file_size = doc.field_u64(res, "file_size");
    let file_path = doc.field_str(res, "file_path").map(String::from);
    Ok(TgFile {
        file_id: String::from(file_id),
        file_unique_id: String::from(file_unique_id),
        file_size,
        file_path,
    })
}

pub fn decode_message_result(doc: &TgJson, token: Option<&str>) -> Result<TgMessage, BotApiError> {
    let res = unwrap_result(doc, token)?;
    decode_message_obj(doc, res)
}

pub fn decode_get_updates(doc: &TgJson, token: Option<&str>) -> Result<UpdatesBatch, BotApiError> {
    let res = unwrap_result(doc, token)?;
    if doc.node(res)?.kind != Kind::Array {
        return Err(BotApiError::Malformed("getUpdates result must be an array"));
    }
    let mut updates = Vec::new();
    let mut max_id: Option<i64> = None;

    for (u_idx, u_node) in doc.children(res) {
        if u_node.kind != Kind::Object {
            return Err(BotApiError::Malformed("update item must be an object"));
        }
        let update_id = doc
            .field_i64(u_idx, "update_id")
            .ok_or(BotApiError::Malformed("update missing integer 'update_id'"))?;
        max_id = Some(max_id.map_or(update_id, |m| m.max(update_id)));

        let (edited, msg_opt) = if let Some((m_idx, _)) = doc.field(u_idx, "message") {
            (false, Some(decode_message_obj(doc, m_idx)?))
        } else if let Some((m_idx, _)) = doc.field(u_idx, "edited_message") {
            (true, Some(decode_message_obj(doc, m_idx)?))
        } else if let Some((m_idx, _)) = doc.field(u_idx, "channel_post") {
            (false, Some(decode_message_obj(doc, m_idx)?))
        } else if let Some((m_idx, _)) = doc.field(u_idx, "edited_channel_post") {
            (true, Some(decode_message_obj(doc, m_idx)?))
        } else {
            (false, None)
        };

        let (mut cb_id, mut cb_data, mut cb_msg) = (None, None, None);
        if let Some((cb_idx, cb_node)) = doc.field(u_idx, "callback_query") {
            if cb_node.kind == Kind::Object {
                cb_id = doc.field_str(cb_idx, "id").map(String::from);
                cb_data = doc.field_str(cb_idx, "data").map(String::from);
                if msg_opt.is_none() {
                    if let Some((cm_idx, cm_node)) = doc.field(cb_idx, "message") {
                        if cm_node.kind == Kind::Object {
                            cb_msg = decode_message_obj(doc, cm_idx).ok();
                        }
                    }
                }
            }
        }

        updates.push(TgUpdate {
            update_id,
            edited,
            message: msg_opt.or(cb_msg),
            callback_query_id: cb_id,
            callback_data: cb_data,
        });
    }

    let next_offset = max_id.and_then(|id| id.checked_add(1));
    Ok(UpdatesBatch { updates, next_offset })
}

fn decode_message_obj(doc: &TgJson, m_idx: u16) -> Result<TgMessage, BotApiError> {
    if doc.node(m_idx)?.kind != Kind::Object {
        return Err(BotApiError::Malformed("Message must be an object"));
    }
    let message_id = doc
        .field_i64(m_idx, "message_id")
        .ok_or(BotApiError::Malformed("Message missing 'message_id'"))?;
    let date = doc.field_u64(m_idx, "date").unwrap_or(0);
    let edit_date = doc.field_u64(m_idx, "edit_date");

    let (chat_idx, chat_node) = doc
        .field(m_idx, "chat")
        .ok_or(BotApiError::Malformed("Message missing 'chat'"))?;
    if chat_node.kind != Kind::Object {
        return Err(BotApiError::Malformed("Message.chat must be an object"));
    }
    let chat = TgChat {
        id: doc
            .field_i64(chat_idx, "id")
            .ok_or(BotApiError::Malformed("Chat missing 'id'"))?,
        kind: String::from(doc.field_str(chat_idx, "type").unwrap_or("private")),
        title: String::from(doc.field_str(chat_idx, "title").unwrap_or("")),
        username: String::from(doc.field_str(chat_idx, "username").unwrap_or("")),
        first_name: String::from(doc.field_str(chat_idx, "first_name").unwrap_or("")),
        last_name: String::from(doc.field_str(chat_idx, "last_name").unwrap_or("")),
    };

    let from = doc.field(m_idx, "from").and_then(|(f_idx, f_node)| {
        if f_node.kind != Kind::Object {
            return None;
        }
        Some(TgSender {
            id: doc.field_i64(f_idx, "id")?,
            is_bot: doc.field_bool(f_idx, "is_bot").unwrap_or(false),
            username: String::from(doc.field_str(f_idx, "username").unwrap_or("")),
            first_name: String::from(doc.field_str(f_idx, "first_name").unwrap_or("")),
            last_name: String::from(doc.field_str(f_idx, "last_name").unwrap_or("")),
        })
    });

    let reply_to_message_id = doc.field(m_idx, "reply_to_message").and_then(|(r_idx, r_node)| {
        (r_node.kind == Kind::Object)
            .then(|| doc.field_i64(r_idx, "message_id"))
            .flatten()
    });

    let text = doc
        .field_str(m_idx, "text")
        .or_else(|| doc.field_str(m_idx, "caption"))
        .map(String::from)
        .unwrap_or_default();

    let mut media = Vec::new();
    // Photo sizes array: select largest area / file_size.
    if let Some((ph_idx, ph_node)) = doc.field(m_idx, "photo") {
        if ph_node.kind == Kind::Array {
            let mut best: Option<(u64, TgMedia)> = None;
            for (p_idx, p_item) in doc.children(ph_idx) {
                if p_item.kind != Kind::Object {
                    continue;
                }
                if let Some(fid) = doc.field_str(p_idx, "file_id") {
                    let w = doc.field_u32(p_idx, "width").unwrap_or(0);
                    let h = doc.field_u32(p_idx, "height").unwrap_or(0);
                    let sz = doc.field_u64(p_idx, "file_size");
                    let area = (w as u64).saturating_mul(h as u64);
                    let item = TgMedia::Photo {
                        file_id: String::from(fid),
                        width: w,
                        height: h,
                        file_size: sz,
                    };
                    if best.as_ref().is_none_or(|(b_area, _)| area >= *b_area) {
                        best = Some((area, item));
                    }
                }
            }
            if let Some((_, chosen)) = best {
                media.push(chosen);
            }
        }
    }

    if let Some((d_idx, d_node)) = doc.field(m_idx, "document") {
        if d_node.kind == Kind::Object {
            if let Some(fid) = doc.field_str(d_idx, "file_id") {
                media.push(TgMedia::Document {
                    file_id: String::from(fid),
                    file_name: String::from(doc.field_str(d_idx, "file_name").unwrap_or("document")),
                    mime_type: String::from(
                        doc.field_str(d_idx, "mime_type")
                            .unwrap_or("application/octet-stream"),
                    ),
                    file_size: doc.field_u64(d_idx, "file_size"),
                });
            }
        }
    }

    if let Some((v_idx, v_node)) = doc.field(m_idx, "voice") {
        if v_node.kind == Kind::Object {
            if let Some(fid) = doc.field_str(v_idx, "file_id") {
                media.push(TgMedia::Voice {
                    file_id: String::from(fid),
                    duration_secs: doc.field_u32(v_idx, "duration").unwrap_or(0),
                    file_size: doc.field_u64(v_idx, "file_size"),
                });
            }
        }
    }

    if let Some((vid_idx, vid_node)) = doc.field(m_idx, "video") {
        if vid_node.kind == Kind::Object {
            if let Some(fid) = doc.field_str(vid_idx, "file_id") {
                media.push(TgMedia::Video {
                    file_id: String::from(fid),
                    width: doc.field_u32(vid_idx, "width").unwrap_or(0),
                    height: doc.field_u32(vid_idx, "height").unwrap_or(0),
                    duration_secs: doc.field_u32(vid_idx, "duration").unwrap_or(0),
                    file_size: doc.field_u64(vid_idx, "file_size"),
                });
            }
        }
    }

    if let Some((a_idx, a_node)) = doc.field(m_idx, "audio") {
        if a_node.kind == Kind::Object {
            if let Some(fid) = doc.field_str(a_idx, "file_id") {
                media.push(TgMedia::Audio {
                    file_id: String::from(fid),
                    title: String::from(doc.field_str(a_idx, "title").unwrap_or("")),
                    duration_secs: doc.field_u32(a_idx, "duration").unwrap_or(0),
                    file_size: doc.field_u64(a_idx, "file_size"),
                });
            }
        }
    }

    let mut buttons = Vec::new();
    if let Some((rm_idx, rm_node)) = doc.field(m_idx, "reply_markup") {
        if rm_node.kind == Kind::Object {
            if let Some((kb_idx, kb_node)) = doc.field(rm_idx, "inline_keyboard") {
                if kb_node.kind == Kind::Array {
                    for (row_idx, row_node) in doc.children(kb_idx) {
                        if row_node.kind != Kind::Array {
                            continue;
                        }
                        for (btn_idx, btn_node) in doc.children(row_idx) {
                            if btn_node.kind != Kind::Object || buttons.len() >= 32 {
                                continue;
                            }
                            if let Some(label) = doc.field_str(btn_idx, "text") {
                                let num = buttons.len() + 1;
                                buttons.push(TgInlineButton {
                                    number: num,
                                    text: String::from(label),
                                    url: doc.field_str(btn_idx, "url").map(String::from),
                                    callback_data: doc.field_str(btn_idx, "callback_data").map(String::from),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(TgMessage {
        message_id,
        date,
        edit_date,
        chat,
        from,
        reply_to_message_id,
        text,
        media,
        buttons,
    })
}

/// Helper reading an HTTP response body into a bounded `Vec<u8>` (`max_bytes`) through `http::Response`.
pub fn read_bounded_body<T: http::Transport>(
    resp: &mut http::Response<'_, T>,
    max_bytes: usize,
) -> Result<Vec<u8>, HttpError> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let n = resp.read(&mut chunk)?;
        if n == 0 {
            return Ok(out);
        }
        if out.len().saturating_add(n) > max_bytes {
            return Err(HttpError::TooLarge);
        }
        out.extend_from_slice(&chunk[..n]);
    }
}
