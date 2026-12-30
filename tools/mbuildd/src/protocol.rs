//! Wire protocol (`mbuild/1`), strict JSON parser/encoder, version checks (`MC-12.4`),
//! and path/size/control-character confinement (`MC-11.5`) for `tools/mbuildd` (`650-DEV-0014`).

use crate::auth::{hex_decode_32, hex_encode};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const PROTOCOL_VERSION: &str = "mbuild/1";
pub const SUBMIT_PATH: &str = "/mbuild/1/submit";
pub const JOBS_PREFIX: &str = "/mbuild/1/jobs/";

/// Maximum total decoded bytes across all added/modified files in one build submission (1 MiB).
pub const MAX_PATCH_BYTES: usize = 1024 * 1024;
/// Maximum HTTP JSON request body size (2 MiB hex + 64 KiB JSON framing).
pub const MAX_BODY_BYTES: usize = 2 * 1024 * 1024 + 65536;
/// Maximum number of file changes in one submission.
pub const MAX_CHANGES: usize = 256;
/// Maximum relative path length in bytes.
pub const MAX_PATH_LEN: usize = 240;
/// Maximum build log summary returned in job status JSON (well within `parse.json`'s 16 KiB bound).
pub const MAX_LOG_SUMMARY: usize = 2048;

pub const KEY_ROLE_NOTICE: &str =
    "trial/release signing key role follows 351-UPD-0009 (MC-9.4, MC-9.6, MC-12.3): test keys never sign official releases";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeOp {
    Add,
    Modify,
    Delete,
}

impl ChangeOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Modify => "modify",
            Self::Delete => "delete",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "add" => Some(Self::Add),
            "modify" => Some(Self::Modify),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    pub op: ChangeOp,
    pub path: String,
    pub sha256: Option<[u8; 32]>,
    pub content: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmitRequest {
    pub base_commit: String,
    pub arch: String,
    pub changes: Vec<FileChange>,
    pub total_patch_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Queued,
    Building,
    Ready,
    Failed,
}

impl JobState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Building => "building",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobStatus {
    pub job_id: String,
    pub state: JobState,
    pub arch: String,
    pub base_commit: String,
    pub patch_files: usize,
    pub patch_bytes: usize,
    pub toolchain: String,
    pub channel: String,
    pub release_version: u64,
    pub manifest_sha256: String,
    pub log_summary: String,
}

impl JobStatus {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"protocol\":\"{}\",\"job_id\":\"{}\",\"status\":\"{}\",\"arch\":\"{}\",\"base_commit\":\"{}\",\
             \"patch_files\":{},\"patch_bytes\":{},\"toolchain\":\"{}\",\"channel\":\"{}\",\"release_version\":{},\
             \"manifest_sha256\":\"{}\",\"key_role_notice\":\"{}\",\"log_summary\":\"{}\"}}\n",
            PROTOCOL_VERSION,
            json_escape(&self.job_id),
            self.state.as_str(),
            json_escape(&self.arch),
            json_escape(&self.base_commit),
            self.patch_files,
            self.patch_bytes,
            json_escape(&self.toolchain),
            json_escape(&self.channel),
            self.release_version,
            json_escape(&self.manifest_sha256),
            json_escape(KEY_ROLE_NOTICE),
            json_escape(&sanitize_log_summary(&self.log_summary)),
        )
    }
}

pub fn error_json(code: &str, detail: &str) -> String {
    format!(
        "{{\"protocol\":\"{}\",\"error\":\"{}\",\"detail\":\"{}\"}}\n",
        PROTOCOL_VERSION,
        json_escape(code),
        json_escape(&sanitize_log_summary(detail)),
    )
}

/// Checks `/mbuild/<version>/...` URL paths for explicit protocol transition refusal (`MC-12.4`).
/// Returns `Some((status, error_code, detail))` if `path` names a non-`1` `/mbuild/` version.
pub fn check_route_version(path: &str) -> Option<(u16, &'static str, String)> {
    let rest = path.strip_prefix("/mbuild/")?;
    let ver = rest.split('/').next().unwrap_or("");
    if ver != "1" {
        let named = if ver.is_empty() {
            "mbuild/(missing)".to_string()
        } else {
            format!("mbuild/{ver}")
        };
        return Some((
            400,
            "unsupported_version",
            format!("protocol version {named} is refused: this server speaks {PROTOCOL_VERSION} only (MC-12.4)"),
        ));
    }
    None
}

/// Validates a relative repository file path (`MC-11.5`): rejects absolute paths, `..`, `.`, `.git`/`.mgit` (including
/// case-folded and FAT 8.3 aliases), drive/volume prefixes (`:`), backslashes, and non-printable control bytes.
pub fn validate_rel_path(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > MAX_PATH_LEN {
        return Err(format!("invalid path length ({} bytes, max {MAX_PATH_LEN}) (MC-11.5)", path.len()));
    }
    if path.starts_with('/') || path.ends_with('/') {
        return Err(format!("path '{path}' must be relative without leading or trailing '/' (MC-11.5)"));
    }
    if path.bytes().any(|b| !(0x20..=0x7e).contains(&b) || b"\\:*?\"<>|".contains(&b)) {
        return Err(format!("path '{path}' contains non-printable or forbidden characters (MC-11.5)"));
    }
    let mut depth = 0usize;
    for seg in path.split('/') {
        depth += 1;
        if depth > 32 {
            return Err(format!("path '{path}' exceeds 32 directory levels (MC-11.5)"));
        }
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(format!("path '{path}' contains forbidden traversal segment '{seg}' (MC-11.5)"));
        }
        if seg.starts_with(' ') || seg.ends_with(' ') || seg.ends_with('.') {
            return Err(format!("path '{path}' segment '{seg}' has invalid leading/trailing space or dot (MC-11.5)"));
        }
        let trimmed = seg.trim_end_matches(['.', ' ']);
        if trimmed.eq_ignore_ascii_case(".git")
            || trimmed.eq_ignore_ascii_case(".mgit")
            || trimmed.eq_ignore_ascii_case("git~1")
            || trimmed.eq_ignore_ascii_case("mgit~1")
        {
            return Err(format!("path '{path}' targets reserved Git metadata segment '{seg}' (MC-11.5)"));
        }
    }
    Ok(())
}

pub fn validate_job_id(job_id: &str) -> bool {
    !job_id.is_empty()
        && job_id.len() <= 32
        && job_id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn sanitize_log_summary(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if out.len() + ch.len_utf8() > MAX_LOG_SUMMARY {
            break;
        }
        if ch == '\n' || ch == '\t' || (!ch.is_control() && (ch as u32) < 0x10_0000) {
            out.push(ch);
        } else if ch != '\r' {
            out.push('?');
        }
    }
    out
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn decode_hex_bytes(hex_str: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    if hex_str.len() % 2 != 0 {
        return Err("content_hex must have an even number of hex digits (MC-11.5)".into());
    }
    let byte_len = hex_str.len() / 2;
    if byte_len > max_bytes {
        return Err(format!(
            "patch size exceeds {MAX_PATCH_BYTES} bytes (1 MiB limit) (MC-11.5)"
        ));
    }
    let mut out = Vec::with_capacity(byte_len);
    for pair in hex_str.as_bytes().chunks_exact(2) {
        let hi = match pair[0] {
            b'0'..=b'9' => pair[0] - b'0',
            b'a'..=b'f' => pair[0] - b'a' + 10,
            _ => return Err("content_hex must contain lowercase hex digits 0-9a-f only (MC-11.5)".into()),
        };
        let lo = match pair[1] {
            b'0'..=b'9' => pair[1] - b'0',
            b'a'..=b'f' => pair[1] - b'a' + 10,
            _ => return Err("content_hex must contain lowercase hex digits 0-9a-f only (MC-11.5)".into()),
        };
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

/// Parses and validates a `POST /mbuild/1/submit` JSON request body.
pub fn parse_submit_request(body: &[u8]) -> Result<SubmitRequest, (u16, &'static str, String)> {
    if body.len() > MAX_BODY_BYTES {
        return Err((
            413,
            "patch_too_large",
            format!("request body ({} bytes) exceeds {} bytes (1 MiB patch limit, MC-11.5)", body.len(), MAX_BODY_BYTES),
        ));
    }
    let text = std::str::from_utf8(body).map_err(|_| {
        (400, "malformed_json", "request body is not valid UTF-8 (MC-11.5)".to_string())
    })?;
    // Reject any raw ASCII control characters outside JSON whitespace (\t, \n, \r).
    if text.bytes().any(|b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) {
        return Err((
            400,
            "control_injection",
            "request body contains raw control bytes (MC-11.5)".to_string(),
        ));
    }

    let val = JsonParser::new(text).parse_root().map_err(|why| {
        (400, "malformed_json", format!("malformed JSON: {why} (MC-11.5)"))
    })?;
    let JVal::Object(obj) = val else {
        return Err((400, "malformed_json", "top-level JSON value must be an object (MC-11.5)".into()));
    };

    if let Some(proto_val) = obj.get("protocol") {
        let Some(proto) = proto_val.as_str() else {
            return Err((400, "malformed_json", "'protocol' must be a string".into()));
        };
        if proto != PROTOCOL_VERSION {
            return Err((
                400,
                "unsupported_version",
                format!("protocol version {proto} is refused: this server speaks {PROTOCOL_VERSION} only (MC-12.4)"),
            ));
        }
    }

    let base_commit = obj
        .get("base_commit")
        .and_then(JVal::as_str)
        .ok_or_else(|| (400, "invalid_commit", "missing string field 'base_commit'".to_string()))?;
    if base_commit.len() != 40 || !base_commit.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err((
            400,
            "invalid_commit",
            "base_commit must be 40 lowercase hex digits (MC-11.5)".into(),
        ));
    }

    let arch = obj
        .get("arch")
        .and_then(JVal::as_str)
        .ok_or_else(|| (400, "invalid_arch", "missing string field 'arch'".to_string()))?;
    if !matches!(arch, "x86_64" | "aarch64") {
        return Err((
            400,
            "invalid_arch",
            format!("arch '{arch}' is not supported: expected 'x86_64' or 'aarch64' (MC-11.5)"),
        ));
    }

    let changes_arr = obj
        .get("changes")
        .and_then(JVal::as_array)
        .ok_or_else(|| (400, "malformed_changes", "missing array field 'changes'".to_string()))?;
    if changes_arr.len() > MAX_CHANGES {
        return Err((
            413,
            "too_many_changes",
            format!("changes count ({}) exceeds limit of {MAX_CHANGES} files (MC-11.5)", changes_arr.len()),
        ));
    }

    let mut total_patch_bytes = 0usize;
    let mut seen_lower = std::collections::BTreeSet::new();
    let mut changes = Vec::with_capacity(changes_arr.len());

    for (idx, item) in changes_arr.iter().enumerate() {
        let JVal::Object(cobj) = item else {
            return Err((400, "malformed_changes", format!("changes[{idx}] must be an object")));
        };
        let op_str = cobj
            .get("op")
            .and_then(JVal::as_str)
            .ok_or_else(|| (400, "malformed_changes", format!("changes[{idx}] missing 'op'")))?;
        let op = ChangeOp::parse(op_str).ok_or_else(|| {
            (400, "malformed_changes", format!("changes[{idx}] unknown op '{op_str}' (expected add|modify|delete)"))
        })?;
        let path = cobj
            .get("path")
            .and_then(JVal::as_str)
            .ok_or_else(|| (400, "invalid_path", format!("changes[{idx}] missing 'path'")))?;
        validate_rel_path(path).map_err(|why| (400, "invalid_path", why))?;
        let lower_key = path.to_ascii_lowercase();
        if !seen_lower.insert(lower_key) {
            return Err((
                400,
                "duplicate_path",
                format!("duplicate or case-colliding change path '{path}' (MC-11.5)"),
            ));
        }

        match op {
            ChangeOp::Delete => {
                let hex_field = cobj.get("content_hex").and_then(JVal::as_str).unwrap_or("");
                if !hex_field.is_empty() {
                    return Err((400, "malformed_changes", format!("delete change '{path}' must not carry content_hex")));
                }
                changes.push(FileChange {
                    op,
                    path: path.to_string(),
                    sha256: None,
                    content: Vec::new(),
                });
            }
            ChangeOp::Add | ChangeOp::Modify => {
                let sha_str = cobj
                    .get("sha256")
                    .and_then(JVal::as_str)
                    .ok_or_else(|| (400, "invalid_digest", format!("change '{path}' missing 'sha256'")))?;
                let expected_sha = hex_decode_32(sha_str).ok_or_else(|| {
                    (400, "invalid_digest", format!("change '{path}' sha256 must be 64 lowercase hex digits"))
                })?;
                let content_hex = cobj
                    .get("content_hex")
                    .and_then(JVal::as_str)
                    .ok_or_else(|| (400, "malformed_changes", format!("change '{path}' missing 'content_hex'")))?;
                let remaining = MAX_PATCH_BYTES.saturating_sub(total_patch_bytes);
                if content_hex.len() / 2 > remaining {
                    return Err((
                        413,
                        "patch_too_large",
                        format!("cumulative patch size exceeds {MAX_PATCH_BYTES} bytes (1 MiB limit, MC-11.5)"),
                    ));
                }
                let content = decode_hex_bytes(content_hex, remaining)
                    .map_err(|why| (400, "malformed_changes", format!("change '{path}': {why}")))?;
                let actual_sha = Sha256::digest(&content);
                if actual_sha.as_slice() != expected_sha {
                    return Err((
                        400,
                        "digest_mismatch",
                        format!(
                            "change '{path}' sha256 mismatch: expected {sha_str}, got {} (MC-11.5)",
                            hex_encode(&actual_sha)
                        ),
                    ));
                }
                total_patch_bytes += content.len();
                changes.push(FileChange {
                    op,
                    path: path.to_string(),
                    sha256: Some(expected_sha),
                    content,
                });
            }
        }
    }

    Ok(SubmitRequest {
        base_commit: base_commit.to_string(),
        arch: arch.to_string(),
        changes,
        total_patch_bytes,
    })
}

// --- Minimal bounded recursive-descent JSON parser (max nesting depth 8) ---

#[derive(Clone, Debug)]
#[allow(dead_code)]
enum JVal {
    Object(BTreeMap<String, JVal>),
    Array(Vec<JVal>),
    Str(String),
    Int(u64),
    Bool(bool),
    Null,
}

impl JVal {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JVal]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r') {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_root(&mut self) -> Result<JVal, &'static str> {
        let v = self.parse_value(0)?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err("trailing characters after JSON root");
        }
        Ok(v)
    }

    fn parse_value(&mut self, depth: usize) -> Result<JVal, &'static str> {
        if depth > 8 {
            return Err("JSON nesting depth exceeds 8");
        }
        let b = self.peek().ok_or("unexpected end of JSON")?;
        match b {
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b'"' => self.parse_string().map(JVal::Str),
            b't' => self.consume_literal(b"true", JVal::Bool(true)),
            b'f' => self.consume_literal(b"false", JVal::Bool(false)),
            b'n' => self.consume_literal(b"null", JVal::Null),
            b'0'..=b'9' => self.parse_uint().map(JVal::Int),
            _ => Err("unexpected token"),
        }
    }

    fn consume_literal(&mut self, lit: &[u8], val: JVal) -> Result<JVal, &'static str> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err("invalid JSON literal")
        }
    }

    fn parse_uint(&mut self) -> Result<u64, &'static str> {
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "bad number")?;
        s.parse::<u64>().map_err(|_| "integer out of u64 range")
    }

    fn parse_string(&mut self) -> Result<String, &'static str> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err("expected '\"'");
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let run_start = self.pos;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'"' || b == b'\\' || b < 0x20 {
                    break;
                }
                self.pos += 1;
            }
            if self.pos > run_start {
                let chunk = std::str::from_utf8(&self.bytes[run_start..self.pos]).map_err(|_| "invalid UTF-8")?;
                out.push_str(chunk);
            }
            let b = *self.bytes.get(self.pos).ok_or("unterminated JSON string")?;
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = *self.bytes.get(self.pos).ok_or("unterminated escape")?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self.bytes.get(self.pos..self.pos + 4).ok_or("short \\u escape")?;
                            self.pos += 4;
                            let s = std::str::from_utf8(hex).map_err(|_| "bad \\u hex")?;
                            let code = u32::from_str_radix(s, 16).map_err(|_| "bad \\u hex")?;
                            // Reject control characters injected via \u0000..\u001f (except \t, \n, \r).
                            if code < 0x20 && !matches!(code, 0x09 | 0x0a | 0x0d) {
                                return Err("control character escape refused (MC-11.5)");
                            }
                            let ch = char::from_u32(code).ok_or("surrogate \\u escape refused")?;
                            out.push(ch);
                        }
                        _ => return Err("unsupported JSON escape"),
                    }
                }
                0x00..=0x1f => return Err("raw control character in string"),
                _ => unreachable!(),
            }
        }
        Err("unterminated JSON string")
    }

    fn parse_object(&mut self, depth: usize) -> Result<JVal, &'static str> {
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JVal::Object(map));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err("expected object key string");
            }
            let key = self.parse_string()?;
            if self.peek() != Some(b':') {
                return Err("expected ':' after object key");
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            if map.insert(key, val).is_some() {
                return Err("duplicate object key refused");
            }
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JVal::Object(map));
                }
                _ => return Err("expected ',' or '}' in object"),
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JVal, &'static str> {
        self.pos += 1; // '['
        let mut arr = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JVal::Array(arr));
        }
        loop {
            arr.push(self.parse_value(depth)?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JVal::Array(arr));
                }
                _ => return Err("expected ',' or ']' in array"),
            }
        }
    }
}
