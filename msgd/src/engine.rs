//! Pure `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` engine for MIND Core's native `msgd` service (`950-COM-0017`,
//! `issues/950-our-own-micro-messenger.md` §4): configuration parser (`data/msgd/config.json` & `msgd.conf`), crash-safe
//! framed `MMP2`/`IDX2` append-only conversation & E2EE blob store, HTTP/1.1 request head parser, and `mmp/2` route
//! dispatcher. Shared directly with `tests/msg_host.rs` for deterministic host crash-cut and protocol verification.

#![forbid(unsafe_code)]

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mmp::e2ee::{PublicBundle, AEAD_TAG_LEN};
use mmp::json::{self, Value, Writer};
use mmp::sign::verify_challenge;
use mmp::wire::*;
use mmp::{
    check_path, conversation_id, hex, parse_blob_route, parse_hex16, parse_hex32, validate_account_name,
    validate_client_id, validate_conversation_id, validate_invite_token, validate_room_name, Error as MmpError, Target,
    CONTACTS_MAX, EVENTS_BATCH_MAX, HISTORY_PAGE_MAX, MAX_FILE_CIPHER_BYTES, MAX_FILE_PLAIN_BYTES,
    MIN_FILE_CIPHER_BYTES, ROOM_MEMBERS_MAX,
};

pub const DEFAULT_CONFIG_PATH: &str = "data/msgd/config.json";
pub const DEFAULT_TLS_PORT: u16 = 443;
pub const NO_EXPIRY_S: u64 = i64::MAX as u64;

pub const HEAD_MAX: usize = 8192;
pub const HEADERS_MAX: usize = 64;
pub const TARGET_MAX: usize = 1024;
pub const JSON_BODY_MAX: usize = 16_384; // matches `parse.wit` `bytes<16384>`

const FRAME_MAGIC: &[u8; 4] = b"MMP2";
const LEGACY_FRAME_MAGIC: &[u8; 4] = b"MMP1";
const FRAME_OVERHEAD: usize = 17; // 4 magic + 4 len + 8 sha256 tag + 1 trailing '\n'
const FRAME_MAX_PAYLOAD: usize = 32 * 1024;
const IDX_MAGIC: &[u8; 4] = b"IDX2";
pub const IDX_ENTRY_LEN: usize = 24;

pub const USAGE: &str = "\
msgd — MIND Core native micro-messenger server over mmp/2 E2EE and TLS 1.3 (950-COM-0017).
Notice (MC-12.3, MC-12.4): serves /mmp/2/* only (superseded mmp/1 is refused by name); stores only opaque E2EE
ciphertexts and encrypted small-file blobs (<= 256 KiB / 262144 bytes plaintext); logs metadata only (MC-10.2, MC-10.3).
Usage:
  msgd [--config <path>] [--port <tls-port>]
  msgd [--config <path>] --test-plain-tcp <port>   (explicit test-harness TCP mode; plain TCP refused otherwise, MC-11.6)
  msgd [--config <path>] invite --out <file> [--uses <N>] [--ttl-hours <H>]
Exit statuses: 0 ok, 2 usage/config error, 3 store open failure, 4 listen policy denied or plain TCP refused (MC-11.6).";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerCommand {
    Help,
    Serve {
        config_path: String,
        port_override: Option<u16>,
        test_plain_tcp: Option<u16>,
    },
    Invite {
        config_path: String,
        out_path: String,
        uses: u64,
        ttl_hours: u64,
    },
}

/// Splits a command line into words, preserving single- and double-quoted strings.
pub fn split_args(line: &str) -> Result<Vec<String>, &'static str> {
    let mut words = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let Some(&first) = chars.peek() else { return Ok(words) };
        let mut word = String::new();
        if first == '\'' {
            chars.next();
            loop {
                match chars.next() {
                    None => return Err("unclosed single quote"),
                    Some('\'') => break,
                    Some(c) => word.push(c),
                }
            }
        } else if first == '"' {
            chars.next();
            loop {
                match chars.next() {
                    None => return Err("unclosed double quote"),
                    Some('"') => break,
                    Some(c) => word.push(c),
                }
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                word.push(c);
                chars.next();
            }
        }
        words.push(word);
    }
}

pub fn parse_cli_args(words: &[String]) -> Result<ServerCommand, String> {
    if words.iter().any(|w| w == "--help" || w == "-h" || w == "help") {
        return Ok(ServerCommand::Help);
    }
    let mut config_path = String::from(DEFAULT_CONFIG_PATH);
    let mut port_override = None;
    let mut test_plain_tcp = None;
    let mut i = 0;
    while i < words.len() {
        match words[i].as_str() {
            "--config" => {
                let Some(v) = words.get(i + 1) else {
                    return Err(String::from("--config requires a path"));
                };
                if v.is_empty() || v.contains("..") {
                    return Err(String::from("invalid --config path"));
                }
                config_path = v.clone();
                i += 2;
            }
            "--port" => {
                let Some(v) = words.get(i + 1) else {
                    return Err(String::from("--port requires a TCP port (1..=65535)"));
                };
                let p = v
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p > 0)
                    .ok_or_else(|| String::from("--port must be 1..=65535"))?;
                port_override = Some(p);
                i += 2;
            }
            "--test-plain-tcp" => {
                let Some(v) = words.get(i + 1) else {
                    return Err(String::from("--test-plain-tcp requires a TCP port (1..=65535)"));
                };
                let p = v
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p > 0)
                    .ok_or_else(|| String::from("--test-plain-tcp port must be 1..=65535"))?;
                test_plain_tcp = Some(p);
                i += 2;
            }
            "--plain-tcp" | "--http" | "--no-tls" => {
                return Err(String::from(
                    "plain TCP is refused in production (MC-11.6): msgd serves TLS 1.3 via SLOT_TLS (use --test-plain-tcp <port> only in isolated test harnesses)",
                ));
            }
            "invite" => {
                if port_override.is_some() || test_plain_tcp.is_some() {
                    return Err(String::from("invite cannot be combined with --port or --test-plain-tcp"));
                }
                i += 1;
                let mut out_path: Option<String> = None;
                let mut uses: u64 = 1;
                let mut ttl_hours: u64 = 72;
                while i < words.len() {
                    match words[i].as_str() {
                        "--out" => {
                            let Some(v) = words.get(i + 1) else {
                                return Err(String::from("--out requires a destination path"));
                            };
                            if v.is_empty() || v.contains("..") {
                                return Err(String::from("invalid --out path"));
                            }
                            out_path = Some(v.clone());
                            i += 2;
                        }
                        "--uses" => {
                            let Some(v) = words.get(i + 1) else {
                                return Err(String::from("--uses requires a positive integer"));
                            };
                            uses = v
                                .parse::<u64>()
                                .ok()
                                .filter(|&u| u >= 1 && u <= 1024)
                                .ok_or_else(|| String::from("--uses must be 1..=1024"))?;
                            i += 2;
                        }
                        "--ttl-hours" => {
                            let Some(v) = words.get(i + 1) else {
                                return Err(String::from("--ttl-hours requires a positive integer"));
                            };
                            ttl_hours = v
                                .parse::<u64>()
                                .ok()
                                .filter(|&h| h >= 1 && h <= 8760)
                                .ok_or_else(|| String::from("--ttl-hours must be 1..=8760"))?;
                            i += 2;
                        }
                        "--config" => {
                            let Some(v) = words.get(i + 1) else {
                                return Err(String::from("--config requires a path"));
                            };
                            if v.is_empty() || v.contains("..") {
                                return Err(String::from("invalid --config path"));
                            }
                            config_path = v.clone();
                            i += 2;
                        }
                        other => return Err(format!("unknown msgd invite argument '{other}'")),
                    }
                }
                let out_path = out_path.ok_or_else(|| {
                    String::from("msgd invite requires --out <file> (tokens are never printed to logs, MC-10.3)")
                })?;
                return Ok(ServerCommand::Invite {
                    config_path,
                    out_path,
                    uses,
                    ttl_hours,
                });
            }
            other => {
                return Err(format!("unknown msgd argument '{other}'"));
            }
        }
    }
    Ok(ServerCommand::Serve {
        config_path,
        port_override,
        test_plain_tcp,
    })
}

// ============================================================================
// Configuration (`data/msgd/config.json` and `msgd.conf`)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedInvite {
    pub token: String,
    pub max_uses: u64,
    pub expires_s: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub port: u16,
    pub messages_per_minute: u32,
    pub bytes_per_day: u64,
    pub sessions_per_account: usize,
    pub session_lifetime_s: u64,
    pub challenge_lifetime_s: u64,
    pub invites_max_active: usize,
    pub retention_s: u64,
    pub seed_invites: Vec<SeedInvite>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: DEFAULT_TLS_PORT,
            messages_per_minute: 30,
            bytes_per_day: 2 * 1024 * 1024,
            sessions_per_account: 4,
            session_lifetime_s: 3600,
            challenge_lifetime_s: 60,
            invites_max_active: 64,
            retention_s: 30 * 86_400,
            seed_invites: Vec::new(),
        }
    }
}

impl Config {
    pub fn from_json_value(v: &Value) -> Result<Self, String> {
        if v.as_object().is_none() {
            return Err(String::from("config.json root must be a JSON object"));
        }
        let mut cfg = Self::default();
        if let Some(p) = v.get("port") {
            let n = p.as_u64().ok_or("config.json 'port' must be integer")?;
            if n == 0 || n > 65535 {
                return Err(String::from("config.json 'port' must be 1..=65535"));
            }
            cfg.port = n as u16;
        }
        if let Some(mpm) = v.get("messages_per_minute") {
            let n = mpm
                .as_u64()
                .filter(|&n| n > 0 && n <= 100_000)
                .ok_or("config.json 'messages_per_minute' must be 1..=100000")?;
            cfg.messages_per_minute = n as u32;
        }
        if let Some(bpd) = v.get("bytes_per_day") {
            let n = bpd
                .as_u64()
                .filter(|&n| n > 0)
                .ok_or("config.json 'bytes_per_day' must be > 0")?;
            cfg.bytes_per_day = n;
        }
        if let Some(spa) = v.get("sessions_per_account") {
            let n = spa
                .as_u64()
                .filter(|&n| (1..=64).contains(&n))
                .ok_or("config.json 'sessions_per_account' must be 1..=64")?;
            cfg.sessions_per_account = n as usize;
        }
        if let Some(sls) = v.get("session_lifetime_s") {
            let n = sls
                .as_u64()
                .filter(|&n| (1..=30 * 86_400).contains(&n))
                .ok_or("config.json 'session_lifetime_s' must be 1..=2592000")?;
            cfg.session_lifetime_s = n;
        }
        if let Some(cls) = v.get("challenge_lifetime_s") {
            let n = cls
                .as_u64()
                .filter(|&n| (1..=3600).contains(&n))
                .ok_or("config.json 'challenge_lifetime_s' must be 1..=3600")?;
            cfg.challenge_lifetime_s = n;
        }
        if let Some(ima) = v.get("invites_max_active") {
            let n = ima
                .as_u64()
                .filter(|&n| (1..=4096).contains(&n))
                .ok_or("config.json 'invites_max_active' must be 1..=4096")?;
            cfg.invites_max_active = n as usize;
        }
        if let Some(rd) = v.get("retention_days") {
            let d = rd
                .as_u64()
                .filter(|&d| (1..=3650).contains(&d))
                .ok_or("config.json 'retention_days' must be 1..=3650")?;
            cfg.retention_s = d * 86_400;
        }
        if let Some(rs) = v.get("retention_s") {
            let s = rs
                .as_u64()
                .filter(|&s| s >= 1)
                .ok_or("config.json 'retention_s' must be >= 1")?;
            cfg.retention_s = s;
        }
        if let Some(invs) = v.get("invites") {
            let arr = invs.as_array().ok_or("config.json 'invites' must be an array")?;
            for item in arr {
                if let Some(token) = item.as_str() {
                    validate_invite_token(token).map_err(|e| format!("config.json invite: {e}"))?;
                    cfg.seed_invites.push(SeedInvite {
                        token: String::from(token),
                        max_uses: 1,
                        expires_s: NO_EXPIRY_S,
                    });
                    continue;
                }
                let token = item
                    .get("token")
                    .and_then(Value::as_str)
                    .ok_or("config.json invite entry missing 'token'")?;
                validate_invite_token(token).map_err(|e| format!("config.json invite: {e}"))?;
                let max_uses = match item.get("uses").or_else(|| item.get("max_uses")) {
                    None => 1,
                    Some(u) => u
                        .as_u64()
                        .filter(|&n| n > 0)
                        .ok_or("config.json invite 'uses' must be > 0")?,
                };
                let expires_s = match item.get("expires_s") {
                    None => NO_EXPIRY_S,
                    Some(e) => e
                        .as_u64()
                        .ok_or("config.json invite 'expires_s' must be integer")?
                        .min(NO_EXPIRY_S),
                };
                cfg.seed_invites.push(SeedInvite {
                    token: String::from(token),
                    max_uses,
                    expires_s,
                });
            }
        }
        Ok(cfg)
    }

    pub fn parse_conf_text(text: &str) -> Result<Self, String> {
        let trimmed = text.trim_start();
        if trimmed.starts_with('{') {
            let v = json::parse(trimmed).map_err(|e| format!("config.json parse error: {e:?}"))?;
            return Self::from_json_value(&v);
        }
        let mut cfg = Self::default();
        for (idx, raw) in text.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            let err = |m: &str| format!("msgd.conf line {line_no}: {m}");
            match words[0] {
                "port" => {
                    let [_, val] = words.as_slice() else { return Err(err("port takes 1..=65535")) };
                    cfg.port = val.parse().ok().filter(|&n| n > 0).ok_or_else(|| err("port 1..=65535"))?;
                }
                "messages_per_minute" => {
                    let [_, val] = words.as_slice() else { return Err(err("messages_per_minute > 0")) };
                    cfg.messages_per_minute = val.parse().ok().filter(|&n| n > 0).ok_or_else(|| err("messages_per_minute > 0"))?;
                }
                "bytes_per_day" => {
                    let [_, val] = words.as_slice() else { return Err(err("bytes_per_day > 0")) };
                    cfg.bytes_per_day = val.parse().ok().filter(|&n| n > 0).ok_or_else(|| err("bytes_per_day > 0"))?;
                }
                "sessions_per_account" => {
                    let [_, val] = words.as_slice() else { return Err(err("sessions_per_account 1..=64")) };
                    cfg.sessions_per_account = val.parse().ok().filter(|&n| (1..=64).contains(&n)).ok_or_else(|| err("sessions_per_account 1..=64"))?;
                }
                "session_lifetime_s" => {
                    let [_, val] = words.as_slice() else { return Err(err("session_lifetime_s > 0")) };
                    cfg.session_lifetime_s = val.parse().ok().filter(|&n| (1..=30 * 86_400).contains(&n)).ok_or_else(|| err("session_lifetime_s 1..=2592000"))?;
                }
                "challenge_lifetime_s" => {
                    let [_, val] = words.as_slice() else { return Err(err("challenge_lifetime_s > 0")) };
                    cfg.challenge_lifetime_s = val.parse().ok().filter(|&n| (1..=3600).contains(&n)).ok_or_else(|| err("challenge_lifetime_s 1..=3600"))?;
                }
                "invites_max_active" => {
                    let [_, val] = words.as_slice() else { return Err(err("invites_max_active > 0")) };
                    cfg.invites_max_active = val.parse().ok().filter(|&n| (1..=4096).contains(&n)).ok_or_else(|| err("invites_max_active 1..=4096"))?;
                }
                "retention_days" => {
                    let [_, val] = words.as_slice() else { return Err(err("retention_days >= 1")) };
                    let d: u64 = val.parse().ok().filter(|&d| (1..=3650).contains(&d)).ok_or_else(|| err("retention_days 1..=3650"))?;
                    cfg.retention_s = d * 86_400;
                }
                "retention_s" => {
                    let [_, val] = words.as_slice() else { return Err(err("retention_s >= 1")) };
                    cfg.retention_s = val.parse().ok().filter(|&s| s >= 1).ok_or_else(|| err("retention_s >= 1"))?;
                }
                "invite" => {
                    let Some(&token) = words.get(1) else { return Err(err("invite TOKEN [uses=N] [expires_s=EPOCH]")) };
                    validate_invite_token(token).map_err(|e| err(&e.to_string()))?;
                    let mut max_uses = 1u64;
                    let mut expires_s = NO_EXPIRY_S;
                    for opt in &words[2..] {
                        if let Some(v) = opt.strip_prefix("uses=") {
                            max_uses = v.parse().ok().filter(|&n| n > 0).ok_or_else(|| err("uses= > 0"))?;
                        } else if let Some(v) = opt.strip_prefix("expires_s=") {
                            let p: u64 = v.parse().map_err(|_| err("expires_s= integer"))?;
                            expires_s = p.min(NO_EXPIRY_S);
                        } else {
                            return Err(err(&format!("unknown invite option '{opt}'")));
                        }
                    }
                    cfg.seed_invites.push(SeedInvite {
                        token: String::from(token),
                        max_uses,
                        expires_s,
                    });
                }
                other => return Err(err(&format!("unknown setting '{other}'"))),
            }
        }
        Ok(cfg)
    }
}

// ============================================================================
// Crash-Safe `MMP2`/`IDX2` Store & Ciphertext Blob Store over `FsBackend`
// ============================================================================

pub trait FsBackend {
    fn ensure_dirs(&mut self) -> Result<(), String>;
    fn read_file(&mut self, rel_path: &str) -> Result<Option<Vec<u8>>, String>;
    fn write_atomic(&mut self, rel_path: &str, data: &[u8]) -> Result<(), String>;
    fn append_bytes(&mut self, rel_path: &str, data: &[u8]) -> Result<u64, String>;
    fn truncate_file(&mut self, rel_path: &str, new_len: u64) -> Result<(), String>;
    fn remove_file(&mut self, rel_path: &str) -> Result<(), String>;
    fn list_dir(&mut self, rel_dir: &str) -> Result<Vec<String>, String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: &'static str,
    pub detail: String,
    pub retry_after_s: Option<u64>,
}

impl Refusal {
    pub fn bad(detail: impl Into<String>) -> Self {
        Self { status: 400, code: "bad_request", detail: detail.into(), retry_after_s: None }
    }
    pub fn unauthorized(detail: impl Into<String>) -> Self {
        Self { status: 401, code: "unauthorized", detail: detail.into(), retry_after_s: None }
    }
    pub fn forbidden(code: &'static str, detail: impl Into<String>) -> Self {
        Self { status: 403, code, detail: detail.into(), retry_after_s: None }
    }
    pub fn not_found(detail: impl Into<String>) -> Self {
        Self { status: 404, code: "not_found", detail: detail.into(), retry_after_s: None }
    }
    pub fn conflict(detail: impl Into<String>) -> Self {
        Self { status: 409, code: "conflict", detail: detail.into(), retry_after_s: None }
    }
    pub fn limit(code: &'static str, detail: impl Into<String>, retry_after_s: u64) -> Self {
        Self { status: 429, code, detail: detail.into(), retry_after_s: Some(retry_after_s.max(1)) }
    }
    pub fn to_wire(&self) -> ErrorResponse {
        ErrorResponse {
            error: String::from(self.code),
            detail: self.detail.clone(),
            retry_after_s: self.retry_after_s,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InviteRecord {
    pub token: String,
    pub max_uses: u64,
    pub used: u64,
    pub expires_s: u64,
    pub created_s: u64,
}

#[derive(Clone, Debug)]
pub struct AccountRecord {
    pub bundle: PublicBundle,
    pub created_s: u64,
    pub contacts: BTreeSet<String>,
}

#[derive(Clone, Debug)]
struct WatermarkState {
    delivered_seq: u64,
    read_seq: u64,
    delivered_at_s: u64,
}

#[derive(Clone, Debug, Default)]
struct ConversationState {
    next_seq: u64,
    messages: Vec<StoredMessage>,
    by_client_id: BTreeMap<(String, String), usize>,
    marks: BTreeMap<String, WatermarkState>,
}

#[derive(Clone, Debug)]
struct PendingChallenge {
    account: String,
    challenge: [u8; 32],
    expires_s: u64,
}

#[derive(Clone, Debug)]
struct ActiveSession {
    account: String,
    expires_s: u64,
}

#[derive(Clone, Debug)]
struct BlobRecord {
    uploader: String,
    size: u64,
    created_s: u64,
}

#[derive(Default)]
struct AccountUsage {
    msg_times_s: VecDeque<u64>,
    byte_entries: VecDeque<(u64, u64)>,
}

pub fn frame_record(payload: &str, sha256: fn(&[u8]) -> [u8; 32]) -> Vec<u8> {
    let bytes = payload.as_bytes();
    let len = bytes.len() as u32;
    let digest = sha256(bytes);
    let mut out = Vec::with_capacity(FRAME_OVERHEAD + bytes.len());
    out.extend_from_slice(FRAME_MAGIC);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&digest[..8]);
    out.extend_from_slice(bytes);
    out.push(b'\n');
    out
}

pub fn encode_idx_entry(seq: u64, offset: u64, frame_len: u32) -> [u8; IDX_ENTRY_LEN] {
    let mut out = [0u8; IDX_ENTRY_LEN];
    out[..4].copy_from_slice(IDX_MAGIC);
    out[4..12].copy_from_slice(&seq.to_le_bytes());
    out[12..20].copy_from_slice(&offset.to_le_bytes());
    out[20..24].copy_from_slice(&frame_len.to_le_bytes());
    out
}

pub fn conversation_stem(conv: &str) -> Result<String, String> {
    validate_conversation_id(conv).map_err(|e| e.to_string())?;
    if let Some(room) = conv.strip_prefix('#') {
        Ok(format!("room.{room}"))
    } else if let Some(rest) = conv.strip_prefix("dm:") {
        let (a, b) = rest.split_once(':').ok_or_else(|| String::from("invalid dm conversation"))?;
        Ok(format!("dm.{a}.{b}"))
    } else {
        Err(String::from("invalid conversation"))
    }
}

pub struct NativeStore<F: FsBackend> {
    pub fs: F,
    pub sha256: fn(&[u8]) -> [u8; 32],
    pub config: Config,
    invites: BTreeMap<String, InviteRecord>,
    accounts: BTreeMap<String, AccountRecord>,
    rooms: BTreeMap<String, RoomInfo>,
    conversations: BTreeMap<String, ConversationState>,
    blobs: BTreeMap<[u8; 32], BlobRecord>,
    events: Vec<EventItem>,
    next_event_id: u64,
    challenges: BTreeMap<[u8; 16], PendingChallenge>,
    sessions: BTreeMap<[u8; 32], ActiveSession>,
    usage: BTreeMap<String, AccountUsage>,
    pub recovered_cuts: usize,
}

impl<F: FsBackend> NativeStore<F> {
    pub fn open(mut fs: F, config: Config, sha256: fn(&[u8]) -> [u8; 32]) -> Result<Self, String> {
        fs.ensure_dirs()?;
        let mut st = Self {
            fs,
            sha256,
            config,
            invites: BTreeMap::new(),
            accounts: BTreeMap::new(),
            rooms: BTreeMap::new(),
            conversations: BTreeMap::new(),
            blobs: BTreeMap::new(),
            events: Vec::new(),
            next_event_id: 1,
            challenges: BTreeMap::new(),
            sessions: BTreeMap::new(),
            usage: BTreeMap::new(),
            recovered_cuts: 0,
        };
        st.replay()?;
        Ok(st)
    }

    pub fn account_count(&self) -> usize { self.accounts.len() }
    pub fn conversation_count(&self) -> usize { self.conversations.len() }
    pub fn blob_count(&self) -> usize { self.blobs.len() }
    pub fn last_event_id(&self) -> u64 { self.next_event_id.saturating_sub(1) }

    fn recover_framed(&mut self, rel_path: &str) -> Result<(Vec<(u64, u32, String)>, bool), String> {
        let Some(bytes) = self.fs.read_file(rel_path)? else {
            return Ok((Vec::new(), false));
        };
        if bytes.len() >= 4 && &bytes[..4] == LEGACY_FRAME_MAGIC {
            return Err(format!("{rel_path}: MMP1 store format is superseded by MMP2 (MC-12.4)"));
        }
        let mut pos = 0usize;
        let mut out = Vec::new();
        let mut cut = false;
        while pos < bytes.len() {
            if pos + FRAME_OVERHEAD > bytes.len() || &bytes[pos..pos + 4] != FRAME_MAGIC {
                cut = true;
                break;
            }
            let len = u32::from_le_bytes([bytes[pos + 4], bytes[pos + 5], bytes[pos + 6], bytes[pos + 7]]) as usize;
            if len > FRAME_MAX_PAYLOAD || pos + FRAME_OVERHEAD + len > bytes.len() {
                cut = true;
                break;
            }
            let tag = &bytes[pos + 8..pos + 16];
            let payload_bytes = &bytes[pos + 16..pos + 16 + len];
            let trailer = bytes[pos + 16 + len];
            let digest = (self.sha256)(payload_bytes);
            let Ok(payload) = core::str::from_utf8(payload_bytes) else {
                cut = true;
                break;
            };
            if trailer != b'\n' || &digest[..8] != tag || json::parse(payload).is_err() {
                cut = true;
                break;
            }
            let frame_len = (FRAME_OVERHEAD + len) as u32;
            out.push((pos as u64, frame_len, String::from(payload)));
            pos += FRAME_OVERHEAD + len;
        }
        if cut {
            self.fs.truncate_file(rel_path, pos as u64)?;
        }
        Ok((out, cut))
    }

    fn append_frame(&mut self, rel_path: &str, payload: &str) -> Result<(u64, u32), String> {
        let frame = frame_record(payload, self.sha256);
        let offset = self.fs.append_bytes(rel_path, &frame)?;
        Ok((offset, frame.len() as u32))
    }

    fn blob_rel(sha256: &[u8; 32]) -> String {
        format!("blobs/{}.blob", hex(sha256))
    }

    fn replay(&mut self) -> Result<(), String> {
        let (meta_frames, meta_cut) = self.recover_framed("meta.log")?;
        if meta_cut {
            self.recovered_cuts += 1;
        }
        let mut all_events: Vec<EventItem> = Vec::new();
        let mut max_event_id = 0u64;

        for seed in &self.config.seed_invites {
            self.invites.insert(
                seed.token.clone(),
                InviteRecord {
                    token: seed.token.clone(),
                    max_uses: seed.max_uses,
                    used: 0,
                    expires_s: seed.expires_s,
                    created_s: 0,
                },
            );
        }

        for (_, _, payload) in meta_frames {
            let v = json::parse(&payload).map_err(|e| format!("meta.log JSON: {e:?}"))?;
            let op = v.get("op").and_then(Value::as_str).ok_or("meta.log missing op")?;
            match op {
                "invite_add" => {
                    let token = String::from(v.get("token").and_then(Value::as_str).ok_or("meta invite token")?);
                    let max_uses = v.get("max_uses").and_then(Value::as_u64).ok_or("meta invite max_uses")?;
                    let expires_s = v.get("expires_s").and_then(Value::as_u64).ok_or("meta invite expires_s")?;
                    let created_s = v.get("created_s").and_then(Value::as_u64).unwrap_or(0);
                    self.invites.insert(
                        token.clone(),
                        InviteRecord { token, max_uses, used: 0, expires_s, created_s },
                    );
                }
                "register" => {
                    let bundle = decode_public_bundle_fields(&v).map_err(|e| format!("meta register bundle: {e}"))?;
                    let invite = v.get("invite").and_then(Value::as_str).unwrap_or("");
                    let created_s = v.get("created_s").and_then(Value::as_u64).unwrap_or(0);
                    if let Some(inv) = self.invites.get_mut(invite) {
                        inv.used = inv.used.saturating_add(1);
                    }
                    self.accounts.insert(
                        bundle.account.clone(),
                        AccountRecord {
                            bundle,
                            created_s,
                            contacts: BTreeSet::new(),
                        },
                    );
                }
                "contact_add" => {
                    let account = v.get("account").and_then(Value::as_str).ok_or("meta contact account")?;
                    let contact = String::from(v.get("contact").and_then(Value::as_str).ok_or("meta contact")?);
                    if let Some(acc) = self.accounts.get_mut(account) {
                        acc.contacts.insert(contact);
                    }
                }
                "room_create" | "room_update" => {
                    let mut info = RoomInfo::from_item_value(&v).map_err(|e| format!("meta room: {e}"))?;
                    info.member_bundles = info
                        .members
                        .iter()
                        .filter_map(|m| self.accounts.get(m).map(|a| a.bundle.clone()))
                        .collect();
                    self.rooms.insert(info.room.clone(), info);
                }
                "mark" => {
                    let mark = MarkUpdate::from_value(&v).map_err(|e| format!("meta mark: {e}"))?;
                    max_event_id = max_event_id.max(mark.event_id);
                    let conv = self.conversations.entry(mark.conversation.clone()).or_default();
                    if conv.next_seq == 0 {
                        conv.next_seq = 1;
                    }
                    let wm = conv.marks.entry(mark.by.clone()).or_insert(WatermarkState {
                        delivered_seq: 0,
                        read_seq: 0,
                        delivered_at_s: 0,
                    });
                    if mark.up_to_seq > wm.delivered_seq {
                        wm.delivered_seq = mark.up_to_seq;
                        wm.delivered_at_s = mark.timestamp_s;
                    }
                    if mark.kind == MarkKind::Read && mark.up_to_seq > wm.read_seq {
                        wm.read_seq = mark.up_to_seq;
                    }
                    all_events.push(EventItem::Mark(mark));
                }
                "blob_put" => {
                    let sha_s = v.get("sha256").and_then(Value::as_str).ok_or("meta blob sha256")?;
                    let sha = parse_hex32(sha_s).ok_or("meta blob invalid sha256")?;
                    let size = v.get("size").and_then(Value::as_u64).ok_or("meta blob size")?;
                    let uploader = String::from(v.get("uploader").and_then(Value::as_str).unwrap_or(""));
                    let created_s = v.get("created_s").and_then(Value::as_u64).unwrap_or(0);
                    self.blobs.insert(sha, BlobRecord { uploader, size, created_s });
                }
                other => return Err(format!("meta.log unknown op '{other}'")),
            }
        }

        let mut conv_names = self.fs.list_dir("conversations")?;
        conv_names.sort();
        for name in &conv_names {
            if name.ends_with(".tmp") {
                let _ = self.fs.remove_file(&format!("conversations/{name}"));
                self.recovered_cuts += 1;
            }
        }
        for name in conv_names {
            let Some(stem) = name.strip_suffix(".log") else { continue };
            let log_rel = format!("conversations/{name}");
            let idx_rel = format!("conversations/{stem}.idx");
            let (frames, was_cut) = self.recover_framed(&log_rel)?;
            if was_cut {
                self.recovered_cuts += 1;
            }
            let mut expected_idx = Vec::with_capacity(frames.len() * IDX_ENTRY_LEN);
            let mut prev_seq = 0u64;
            let mut conv_name: Option<String> = None;
            for (offset, frame_len, payload) in frames {
                let v = json::parse(&payload).map_err(|e| format!("{log_rel}: {e:?}"))?;
                let msg = StoredMessage::from_value(&v).map_err(|e| format!("{log_rel}: {e}"))?;
                if let Some(existing) = &conv_name {
                    if existing != &msg.conversation {
                        return Err(format!("{log_rel}: mixed conversations in log"));
                    }
                } else {
                    conv_name = Some(msg.conversation.clone());
                }
                if msg.seq <= prev_seq {
                    return Err(format!("{log_rel}: non-monotonic seq {} after {}", msg.seq, prev_seq));
                }
                prev_seq = msg.seq;
                max_event_id = max_event_id.max(msg.event_id);
                expected_idx.extend_from_slice(&encode_idx_entry(msg.seq, offset, frame_len));

                let conv = self.conversations.entry(msg.conversation.clone()).or_default();
                let slot = conv.messages.len();
                conv.by_client_id.insert((msg.from.clone(), msg.client_id.clone()), slot);
                conv.next_seq = msg.seq + 1;
                conv.messages.push(msg.clone());
                all_events.push(EventItem::Message(msg));
            }
            let existing_idx = self.fs.read_file(&idx_rel)?.unwrap_or_default();
            if existing_idx != expected_idx {
                if !existing_idx.is_empty() && existing_idx.len() != expected_idx.len() {
                    self.recovered_cuts += 1;
                }
                self.fs.write_atomic(&idx_rel, &expected_idx)?;
            }
        }

        all_events.sort_by_key(|e| e.event_id());
        self.events = all_events;
        self.next_event_id = max_event_id + 1;

        let mut blob_names = self.fs.list_dir("blobs")?;
        blob_names.sort();
        let mut valid_disk_blobs = BTreeSet::new();
        for name in blob_names {
            let rel = format!("blobs/{name}");
            if name.ends_with(".tmp") {
                let _ = self.fs.remove_file(&rel);
                self.recovered_cuts += 1;
                continue;
            }
            let Some(stem) = name.strip_suffix(".blob") else { continue };
            let Some(expected_sha) = parse_hex32(stem) else {
                let _ = self.fs.remove_file(&rel);
                self.recovered_cuts += 1;
                continue;
            };
            let bytes = self.fs.read_file(&rel)?.unwrap_or_default();
            let actual_sha = (self.sha256)(&bytes);
            if !(MIN_FILE_CIPHER_BYTES..=MAX_FILE_CIPHER_BYTES).contains(&bytes.len())
                || actual_sha != expected_sha
            {
                let _ = self.fs.remove_file(&rel);
                self.blobs.remove(&expected_sha);
                self.recovered_cuts += 1;
                continue;
            }
            valid_disk_blobs.insert(expected_sha);
            self.blobs.entry(expected_sha).or_insert(BlobRecord {
                uploader: String::new(),
                size: bytes.len() as u64,
                created_s: 0,
            });
        }
        self.blobs.retain(|sha, _| valid_disk_blobs.contains(sha));
        Ok(())
    }

    pub fn add_invite_token(
        &mut self,
        now_s: u64,
        token: &str,
        max_uses: u64,
        expires_s: u64,
    ) -> Result<InviteRecord, Refusal> {
        let expires_s = expires_s.min(NO_EXPIRY_S);
        validate_invite_token(token).map_err(|e| Refusal::bad(e.to_string()))?;
        if self.invites.contains_key(token) {
            return Err(Refusal::conflict("invitation token already exists"));
        }
        let active = self
            .invites
            .values()
            .filter(|i| i.used < i.max_uses && now_s < i.expires_s)
            .count();
        if active >= self.config.invites_max_active {
            return Err(Refusal::limit(
                "invite_limit",
                format!("active invitation limit of {} reached", self.config.invites_max_active),
                60,
            ));
        }
        let mut w = Writer::new();
        w.begin_object()
            .field_str("op", "invite_add")
            .field_str("token", token)
            .field_u64("max_uses", max_uses)
            .field_u64("expires_s", expires_s)
            .field_u64("created_s", now_s)
            .end_object();
        self.append_frame("meta.log", &w.finish()).map_err(Refusal::bad)?;
        let rec = InviteRecord {
            token: String::from(token),
            max_uses,
            used: 0,
            expires_s,
            created_s: now_s,
        };
        self.invites.insert(rec.token.clone(), rec.clone());
        Ok(rec)
    }

    pub fn register(&mut self, now_s: u64, req: &RegisterRequest) -> Result<(RegisterResponse, bool), Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        let acct_name = &req.bundle.account;
        if let Some(existing) = self.accounts.get(acct_name) {
            if existing.bundle == req.bundle {
                return Ok((RegisterResponse { bundle: existing.bundle.clone() }, false));
            }
            return Err(Refusal::conflict(format!("account '{acct_name}' is already registered")));
        }
        let Some(inv) = self.invites.get(&req.invite) else {
            return Err(Refusal::forbidden("invite_limit", "unknown invitation token"));
        };
        if now_s >= inv.expires_s {
            return Err(Refusal::forbidden("invite_limit", "invitation token has expired"));
        }
        if inv.used >= inv.max_uses {
            return Err(Refusal::forbidden(
                "invite_limit",
                format!("invitation token use limit ({}) reached", inv.max_uses),
            ));
        }
        let mut w = Writer::new();
        w.begin_object().field_str("op", "register");
        write_public_bundle_fields(&mut w, &req.bundle);
        w.field_str("invite", &req.invite)
            .field_u64("created_s", now_s)
            .end_object();
        self.append_frame("meta.log", &w.finish()).map_err(Refusal::bad)?;
        if let Some(inv_mut) = self.invites.get_mut(&req.invite) {
            inv_mut.used += 1;
        }
        self.accounts.insert(
            acct_name.clone(),
            AccountRecord {
                bundle: req.bundle.clone(),
                created_s: now_s,
                contacts: BTreeSet::new(),
            },
        );
        Ok((RegisterResponse { bundle: req.bundle.clone() }, true))
    }

    pub fn lookup_key(&self, target_account: &str) -> Result<KeyBundleResponse, Refusal> {
        validate_account_name(target_account).map_err(|e| Refusal::bad(e.to_string()))?;
        let acc = self
            .accounts
            .get(target_account)
            .ok_or_else(|| Refusal::not_found(format!("account '{target_account}' does not exist")))?;
        Ok(KeyBundleResponse { bundle: acc.bundle.clone() })
    }

    fn prune_auth(&mut self, now_s: u64) {
        self.challenges.retain(|_, c| now_s < c.expires_s);
        self.sessions.retain(|_, s| now_s < s.expires_s);
    }

    pub fn start_session(
        &mut self,
        now_s: u64,
        req: &SessionStartRequest,
        rand_fill: &mut dyn FnMut(&mut [u8]) -> bool,
    ) -> Result<SessionChallenge, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        self.prune_auth(now_s);
        if !self.accounts.contains_key(&req.account) {
            return Err(Refusal::not_found(format!("unknown account '{}'", req.account)));
        }
        let active_sessions = self.sessions.values().filter(|s| s.account == req.account).count();
        if active_sessions >= self.config.sessions_per_account {
            let earliest_exp = self
                .sessions
                .values()
                .filter(|s| s.account == req.account)
                .map(|s| s.expires_s)
                .min()
                .unwrap_or(now_s + 60);
            return Err(Refusal::limit(
                "session_limit",
                format!(
                    "per-account limit of {} active sessions reached",
                    self.config.sessions_per_account
                ),
                earliest_exp.saturating_sub(now_s).max(1),
            ));
        }
        let pending = self.challenges.values().filter(|c| c.account == req.account).count();
        if pending >= self.config.sessions_per_account * 2 {
            return Err(Refusal::limit(
                "session_limit",
                format!("too many unanswered session challenges for '{}'", req.account),
                self.config.challenge_lifetime_s,
            ));
        }
        let mut challenge_id = [0u8; 16];
        let mut challenge = [0u8; 32];
        if !rand_fill(&mut challenge_id) || !rand_fill(&mut challenge) {
            return Err(Refusal::bad("no hardware entropy for session challenge"));
        }
        let expires_in_s = self.config.challenge_lifetime_s;
        self.challenges.insert(
            challenge_id,
            PendingChallenge {
                account: req.account.clone(),
                challenge,
                expires_s: now_s.saturating_add(expires_in_s),
            },
        );
        Ok(SessionChallenge { challenge_id, challenge, expires_in_s })
    }

    pub fn answer_session(
        &mut self,
        now_s: u64,
        req: &SessionAnswerRequest,
        rand_fill: &mut dyn FnMut(&mut [u8]) -> bool,
    ) -> Result<SessionToken, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        self.prune_auth(now_s);
        let Some(ch) = self.challenges.remove(&req.challenge_id) else {
            return Err(Refusal::unauthorized("unknown or expired session challenge"));
        };
        if ch.account != req.account || now_s >= ch.expires_s {
            return Err(Refusal::unauthorized("session challenge does not match account or expired"));
        }
        let Some(acc) = self.accounts.get(&req.account) else {
            return Err(Refusal::unauthorized("unknown account"));
        };
        verify_challenge(&acc.bundle.public_key, &req.account, &ch.challenge, &req.signature)
            .map_err(|_| Refusal::unauthorized("Ed25519 challenge signature refused"))?;

        let active_sessions = self.sessions.values().filter(|s| s.account == req.account).count();
        if active_sessions >= self.config.sessions_per_account {
            return Err(Refusal::limit(
                "session_limit",
                format!(
                    "per-account limit of {} active sessions reached",
                    self.config.sessions_per_account
                ),
                60,
            ));
        }
        let mut token = [0u8; 32];
        if !rand_fill(&mut token) {
            return Err(Refusal::bad("no hardware entropy for session token"));
        }
        let lifetime_s = self.config.session_lifetime_s;
        self.sessions.insert(
            token,
            ActiveSession {
                account: req.account.clone(),
                expires_s: now_s.saturating_add(lifetime_s),
            },
        );
        Ok(SessionToken { account: req.account.clone(), token, lifetime_s })
    }

    pub fn authenticate(&mut self, now_s: u64, bearer_hex: Option<&str>) -> Result<String, Refusal> {
        self.prune_auth(now_s);
        let Some(hex_str) = bearer_hex else {
            return Err(Refusal::unauthorized("missing Authorization: Bearer <token>"));
        };
        let Some(token) = parse_hex32(hex_str) else {
            return Err(Refusal::unauthorized("session token must be 64 lower-case hex digits"));
        };
        let Some(sess) = self.sessions.get(&token) else {
            return Err(Refusal::unauthorized("unknown or expired session token"));
        };
        Ok(sess.account.clone())
    }

    pub fn close_session(&mut self, now_s: u64, bearer_hex: Option<&str>) -> Result<String, Refusal> {
        self.prune_auth(now_s);
        let Some(hex_str) = bearer_hex else {
            return Err(Refusal::unauthorized("missing Authorization: Bearer <token>"));
        };
        let Some(token) = parse_hex32(hex_str) else {
            return Err(Refusal::unauthorized("session token must be 64 lower-case hex digits"));
        };
        let Some(sess) = self.sessions.remove(&token) else {
            return Err(Refusal::unauthorized("unknown or expired session token"));
        };
        Ok(sess.account)
    }

    fn conversation_members(&self, conv: &str) -> Result<Vec<String>, Refusal> {
        if let Some(room_name) = conv.strip_prefix('#') {
            let room = self
                .rooms
                .get(room_name)
                .ok_or_else(|| Refusal::not_found(format!("room '#{room_name}' does not exist")))?;
            Ok(room.members.clone())
        } else if let Some(rest) = conv.strip_prefix("dm:") {
            let (a, b) = rest.split_once(':').ok_or_else(|| Refusal::bad("invalid conversation"))?;
            if !self.accounts.contains_key(a) {
                return Err(Refusal::not_found(format!("account '{a}' does not exist")));
            }
            if !self.accounts.contains_key(b) {
                return Err(Refusal::not_found(format!("account '{b}' does not exist")));
            }
            if a == b {
                Ok(alloc::vec![String::from(a)])
            } else {
                Ok(alloc::vec![String::from(a), String::from(b)])
            }
        } else {
            Err(Refusal::bad("invalid conversation"))
        }
    }

    fn ensure_member(&self, account: &str, conv: &str) -> Result<Vec<String>, Refusal> {
        let members = self.conversation_members(conv)?;
        if !members.iter().any(|m| m == account) {
            return Err(Refusal::forbidden(
                "forbidden",
                format!("'{account}' is not a member of '{conv}'"),
            ));
        }
        Ok(members)
    }

    fn check_and_charge_rate(&mut self, now_s: u64, account: &str, bytes: u64) -> Result<(), Refusal> {
        let u = self.usage.entry(String::from(account)).or_default();
        while let Some(&front) = u.msg_times_s.front() {
            if now_s.saturating_sub(front) >= 60 {
                u.msg_times_s.pop_front();
            } else {
                break;
            }
        }
        while let Some(&(front_s, _)) = u.byte_entries.front() {
            if now_s.saturating_sub(front_s) >= 86_400 {
                u.byte_entries.pop_front();
            } else {
                break;
            }
        }
        if u.msg_times_s.len() as u32 >= self.config.messages_per_minute {
            let oldest = u.msg_times_s.front().copied().unwrap_or(now_s);
            let retry = 60u64.saturating_sub(now_s.saturating_sub(oldest)).max(1);
            return Err(Refusal::limit(
                "rate_limit",
                format!(
                    "per-account limit of {} messages per minute reached",
                    self.config.messages_per_minute
                ),
                retry,
            ));
        }
        let used_bytes: u64 = u.byte_entries.iter().map(|(_, b)| *b).sum();
        if used_bytes.saturating_add(bytes) > self.config.bytes_per_day {
            let oldest = u.byte_entries.front().map(|(t, _)| *t).unwrap_or(now_s);
            let retry = 86_400u64.saturating_sub(now_s.saturating_sub(oldest)).max(1);
            return Err(Refusal::limit(
                "byte_limit",
                format!("per-account limit of {} bytes per day reached", self.config.bytes_per_day),
                retry,
            ));
        }
        u.msg_times_s.push_back(now_s);
        u.byte_entries.push_back((now_s, bytes));
        Ok(())
    }

    pub fn send_message(
        &mut self,
        now_s: u64,
        sender: &str,
        req: &SendMessageRequest,
    ) -> Result<SendMessageResponse, Refusal> {
        validate_account_name(sender).map_err(|e| Refusal::bad(e.to_string()))?;
        validate_client_id(&req.client_id).map_err(|e| Refusal::bad(e.to_string()))?;
        req.envelope
            .validate_for_target(&req.to)
            .map_err(|e| Refusal::bad(e.to_string()))?;
        let conv_id = conversation_id(sender, &req.to).map_err(|e| Refusal::bad(e.to_string()))?;
        self.ensure_member(sender, &conv_id)?;

        if let Some(conv) = self.conversations.get(&conv_id) {
            if let Some(&slot) = conv.by_client_id.get(&(String::from(sender), req.client_id.clone())) {
                let existing = &conv.messages[slot];
                if existing.envelope == req.envelope && existing.to == req.to {
                    return Ok(SendMessageResponse {
                        conversation: conv_id,
                        seq: existing.seq,
                        event_id: existing.event_id,
                        timestamp_s: existing.timestamp_s,
                        duplicate: true,
                    });
                }
                return Err(Refusal::conflict(
                    "client_id already used by this sender for a different message",
                ));
            }
        }

        self.check_and_charge_rate(now_s, sender, req.envelope.quota_bytes())?;

        let seq = self.conversations.get(&conv_id).map_or(1, |c| c.next_seq.max(1));
        let event_id = self.next_event_id;
        let stored = StoredMessage {
            event_id,
            conversation: conv_id.clone(),
            seq,
            from: String::from(sender),
            to: req.to.clone(),
            client_id: req.client_id.clone(),
            envelope: req.envelope.clone(),
            timestamp_s: now_s,
        };

        let mut w = Writer::new();
        w.begin_object();
        stored.write_fields(&mut w);
        w.end_object();
        let stem = conversation_stem(&conv_id).map_err(Refusal::bad)?;
        let log_rel = format!("conversations/{stem}.log");
        let idx_rel = format!("conversations/{stem}.idx");
        let (offset, frame_len) = self.append_frame(&log_rel, &w.finish()).map_err(Refusal::bad)?;
        let _ = self
            .fs
            .append_bytes(&idx_rel, &encode_idx_entry(seq, offset, frame_len))
            .map_err(Refusal::bad)?;

        self.next_event_id += 1;
        let conv = self.conversations.entry(conv_id.clone()).or_default();
        let sender_wm = conv.marks.entry(String::from(sender)).or_insert(WatermarkState {
            delivered_seq: 0,
            read_seq: 0,
            delivered_at_s: 0,
        });
        if seq > sender_wm.delivered_seq {
            sender_wm.delivered_seq = seq;
            sender_wm.delivered_at_s = now_s;
        }
        if seq > sender_wm.read_seq {
            sender_wm.read_seq = seq;
        }
        let slot = conv.messages.len();
        conv.by_client_id.insert((String::from(sender), req.client_id.clone()), slot);
        conv.next_seq = seq + 1;
        conv.messages.push(stored.clone());
        self.events.push(EventItem::Message(stored));

        Ok(SendMessageResponse {
            conversation: conv_id,
            seq,
            event_id,
            timestamp_s: now_s,
            duplicate: false,
        })
    }

    pub fn put_blob(
        &mut self,
        now_s: u64,
        uploader: &str,
        expected_sha256: &[u8; 32],
        ciphertext: &[u8],
    ) -> Result<BlobPutResponse, Refusal> {
        validate_account_name(uploader).map_err(|e| Refusal::bad(e.to_string()))?;
        if !self.accounts.contains_key(uploader) {
            return Err(Refusal::unauthorized("unknown account"));
        }
        if ciphertext.len() < MIN_FILE_CIPHER_BYTES {
            return Err(Refusal::bad("encrypted blob is empty or shorter than AEAD tag"));
        }
        if ciphertext.len() > MAX_FILE_CIPHER_BYTES {
            let plain_len = ciphertext.len() - AEAD_TAG_LEN;
            return Err(Refusal {
                status: 413,
                code: "too_large",
                detail: format!(
                    "file is {plain_len} bytes, over the {MAX_FILE_PLAIN_BYTES}-byte (256 KiB) limit"
                ),
                retry_after_s: None,
            });
        }
        let actual = (self.sha256)(ciphertext);
        if &actual != expected_sha256 {
            return Err(Refusal::bad("encrypted blob SHA-256 does not match URL digest"));
        }
        let rel = Self::blob_rel(expected_sha256);
        if let Some(existing) = self.blobs.get(expected_sha256) {
            let size = existing.size;
            if self.fs.read_file(&rel).ok().flatten().is_some() {
                return Ok(BlobPutResponse {
                    blob_sha256: *expected_sha256,
                    size,
                    duplicate: true,
                });
            }
        }

        let plain_equiv = (ciphertext.len() - AEAD_TAG_LEN) as u64;
        self.check_and_charge_rate(now_s, uploader, plain_equiv)?;

        self.fs.write_atomic(&rel, ciphertext).map_err(Refusal::bad)?;
        let mut w = Writer::new();
        w.begin_object()
            .field_str("op", "blob_put")
            .field_str("sha256", &hex(expected_sha256))
            .field_u64("size", ciphertext.len() as u64)
            .field_str("uploader", uploader)
            .field_u64("created_s", now_s)
            .end_object();
        self.append_frame("meta.log", &w.finish()).map_err(Refusal::bad)?;
        self.blobs.insert(
            *expected_sha256,
            BlobRecord {
                uploader: String::from(uploader),
                size: ciphertext.len() as u64,
                created_s: now_s,
            },
        );
        Ok(BlobPutResponse {
            blob_sha256: *expected_sha256,
            size: ciphertext.len() as u64,
            duplicate: false,
        })
    }

    pub fn get_blob(&mut self, sha256: &[u8; 32]) -> Result<Vec<u8>, Refusal> {
        let rel = Self::blob_rel(sha256);
        let Some(bytes) = self.fs.read_file(&rel).map_err(Refusal::bad)? else {
            return Err(Refusal::not_found("encrypted blob not found"));
        };
        let actual = (self.sha256)(&bytes);
        if !(MIN_FILE_CIPHER_BYTES..=MAX_FILE_CIPHER_BYTES).contains(&bytes.len()) || &actual != sha256 {
            return Err(Refusal::not_found("encrypted blob failed integrity check"));
        }
        Ok(bytes)
    }

    pub fn record_mark(&mut self, now_s: u64, account: &str, req: &MarkRequest) -> Result<MarkResponse, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        let conv_id = conversation_id(account, &req.peer).map_err(|e| Refusal::bad(e.to_string()))?;
        self.ensure_member(account, &conv_id)?;
        let max_seq = self
            .conversations
            .get(&conv_id)
            .map_or(0, |c| c.next_seq.saturating_sub(1));
        if req.up_to_seq > max_seq {
            return Err(Refusal::bad(format!(
                "up_to_seq {} exceeds conversation sequence {}",
                req.up_to_seq, max_seq
            )));
        }

        let current = self
            .conversations
            .get(&conv_id)
            .and_then(|c| c.marks.get(account))
            .cloned()
            .unwrap_or(WatermarkState {
                delivered_seq: 0,
                read_seq: 0,
                delivered_at_s: 0,
            });
        let changed = match req.kind {
            MarkKind::Delivered => req.up_to_seq > current.delivered_seq,
            MarkKind::Read => req.up_to_seq > current.read_seq || req.up_to_seq > current.delivered_seq,
        };
        if !changed {
            return Ok(MarkResponse {
                conversation: conv_id,
                kind: req.kind,
                up_to_seq: req.up_to_seq,
                event_id: self.last_event_id(),
            });
        }

        let event_id = self.next_event_id;
        let mark = MarkUpdate {
            event_id,
            conversation: conv_id.clone(),
            by: String::from(account),
            kind: req.kind,
            up_to_seq: req.up_to_seq,
            timestamp_s: now_s,
        };
        let mut w = Writer::new();
        w.begin_object().field_str("op", "mark");
        mark.write_fields(&mut w);
        w.end_object();
        self.append_frame("meta.log", &w.finish()).map_err(Refusal::bad)?;

        self.next_event_id += 1;
        let conv = self.conversations.entry(conv_id.clone()).or_default();
        if conv.next_seq == 0 {
            conv.next_seq = 1;
        }
        let wm = conv.marks.entry(String::from(account)).or_insert(WatermarkState {
            delivered_seq: 0,
            read_seq: 0,
            delivered_at_s: 0,
        });
        if req.up_to_seq > wm.delivered_seq {
            wm.delivered_seq = req.up_to_seq;
            wm.delivered_at_s = now_s;
        }
        if req.kind == MarkKind::Read && req.up_to_seq > wm.read_seq {
            wm.read_seq = req.up_to_seq;
        }
        self.events.push(EventItem::Mark(mark));

        Ok(MarkResponse {
            conversation: conv_id,
            kind: req.kind,
            up_to_seq: req.up_to_seq,
            event_id,
        })
    }

    pub fn events_after(&self, account: &str, after: u64, limit: usize) -> EventsBatch {
        let cap = limit.clamp(1, EVENTS_BATCH_MAX);
        let mut out = Vec::new();
        let mut last = after;
        for ev in &self.events {
            if ev.event_id() <= after {
                continue;
            }
            let conv = match ev {
                EventItem::Message(m) => &m.conversation,
                EventItem::Mark(m) => &m.conversation,
            };
            let visible = self
                .conversation_members(conv)
                .map(|m| m.iter().any(|x| x == account))
                .unwrap_or(false);
            if !visible {
                continue;
            }
            last = ev.event_id();
            out.push(ev.clone());
            if out.len() >= cap {
                break;
            }
        }
        EventsBatch { events: out, last_event_id: last }
    }

    pub fn history(
        &self,
        account: &str,
        peer: &Target,
        before_seq: Option<u64>,
        limit: usize,
    ) -> Result<HistoryResponse, Refusal> {
        let conv_id = conversation_id(account, peer).map_err(|e| Refusal::bad(e.to_string()))?;
        let members = self.ensure_member(account, &conv_id)?;
        let cap = limit.clamp(1, HISTORY_PAGE_MAX);
        let Some(conv) = self.conversations.get(&conv_id) else {
            let marks = members
                .into_iter()
                .map(|m| MemberWatermark { account: m, delivered_seq: 0, read_seq: 0 })
                .collect();
            return Ok(HistoryResponse {
                conversation: conv_id,
                messages: Vec::new(),
                marks,
                has_more: false,
            });
        };
        let end = match before_seq {
            None | Some(0) => conv.messages.len(),
            Some(b) => conv.messages.partition_point(|m| m.seq < b),
        };
        let start = end.saturating_sub(cap);
        let messages = conv.messages[start..end].to_vec();
        let has_more = start > 0;
        let marks = members
            .into_iter()
            .map(|m| {
                let (d, r) = conv
                    .marks
                    .get(&m)
                    .map_or((0, 0), |wm| (wm.delivered_seq, wm.read_seq));
                MemberWatermark { account: m, delivered_seq: d, read_seq: r }
            })
            .collect();
        Ok(HistoryResponse { conversation: conv_id, messages, marks, has_more })
    }

    pub fn add_contact(&mut self, account: &str, req: &ContactAddRequest) -> Result<ContactsResponse, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        if !self.accounts.contains_key(&req.contact) {
            return Err(Refusal::not_found(format!("account '{}' does not exist", req.contact)));
        }
        let already = self
            .accounts
            .get(account)
            .ok_or_else(|| Refusal::unauthorized("unknown account"))?
            .contacts
            .clone();
        if !already.contains(&req.contact) {
            if already.len() >= CONTACTS_MAX {
                return Err(Refusal::bad(format!("contacts limit ({CONTACTS_MAX}) reached")));
            }
            let mut w = Writer::new();
            w.begin_object()
                .field_str("op", "contact_add")
                .field_str("account", account)
                .field_str("contact", &req.contact)
                .end_object();
            self.append_frame("meta.log", &w.finish()).map_err(Refusal::bad)?;
            if let Some(acc) = self.accounts.get_mut(account) {
                acc.contacts.insert(req.contact.clone());
            }
        }
        self.list_contacts(account)
    }

    pub fn list_contacts(&self, account: &str) -> Result<ContactsResponse, Refusal> {
        let acc = self
            .accounts
            .get(account)
            .ok_or_else(|| Refusal::unauthorized("unknown account"))?;
        let mut contacts = Vec::with_capacity(acc.contacts.len());
        for name in &acc.contacts {
            if let Some(peer) = self.accounts.get(name) {
                contacts.push(ContactEntry { bundle: peer.bundle.clone() });
            }
        }
        Ok(ContactsResponse { contacts })
    }

    pub fn create_or_update_room(
        &mut self,
        now_s: u64,
        caller: &str,
        req: &RoomCreateRequest,
    ) -> Result<(RoomInfo, bool), Refusal> {
        validate_room_name(&req.room).map_err(|e| Refusal::bad(e.to_string()))?;
        let is_update = if let Some(existing) = self.rooms.get(&req.room) {
            if existing.creator != caller {
                return Err(Refusal::forbidden(
                    "forbidden",
                    format!("only room creator '{}' may update '#{}'", existing.creator, req.room),
                ));
            }
            true
        } else {
            false
        };
        let mut members = Vec::new();
        members.push(String::from(caller));
        for m in &req.members {
            validate_account_name(m).map_err(|e| Refusal::bad(e.to_string()))?;
            if !members.iter().any(|x| x == m) {
                members.push(m.clone());
            }
        }
        if members.len() > ROOM_MEMBERS_MAX {
            return Err(Refusal::bad(format!("room exceeds maximum of {ROOM_MEMBERS_MAX} members")));
        }
        let mut member_bundles = Vec::with_capacity(members.len());
        for m in &members {
            let Some(acc) = self.accounts.get(m) else {
                return Err(Refusal::not_found(format!("member account '{m}' does not exist")));
            };
            member_bundles.push(acc.bundle.clone());
        }
        let info = RoomInfo {
            room: req.room.clone(),
            creator: String::from(caller),
            members,
            member_bundles,
        };
        info.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        let mut w = Writer::new();
        w.begin_object()
            .field_str("op", if is_update { "room_update" } else { "room_create" })
            .field_str("room", &info.room)
            .field_str("creator", &info.creator)
            .field_u64("created_s", now_s)
            .key("members")
            .begin_array();
        for m in &info.members {
            w.string(m);
        }
        w.end_array().end_object();
        self.append_frame("meta.log", &w.finish()).map_err(Refusal::bad)?;
        self.rooms.insert(info.room.clone(), info.clone());
        Ok((info, !is_update))
    }

    pub fn list_rooms(&self, account: &str) -> RoomsResponse {
        let rooms = self
            .rooms
            .values()
            .filter(|r| r.members.iter().any(|m| m == account))
            .map(|r| {
                let mut copy = r.clone();
                copy.member_bundles = copy
                    .members
                    .iter()
                    .filter_map(|m| self.accounts.get(m).map(|a| a.bundle.clone()))
                    .collect();
                copy
            })
            .collect();
        RoomsResponse { rooms }
    }

    pub fn sweep_retention(&mut self, now_s: u64) -> Result<usize, String> {
        let retention_s = self.config.retention_s;
        let sha_fn = self.sha256;
        let conv_ids: Vec<String> = self.conversations.keys().cloned().collect();
        let mut removed_total = 0usize;
        let mut removed_events = BTreeSet::new();

        for conv_id in conv_ids {
            let Ok(members) = self.conversation_members(&conv_id) else { continue };
            let (survivors, changed) = {
                let Some(conv) = self.conversations.get(&conv_id) else { continue };
                if conv.messages.is_empty() {
                    continue;
                }
                let mut surv = Vec::with_capacity(conv.messages.len());
                for msg in &conv.messages {
                    let mut all_have = true;
                    let mut completed_s = msg.timestamp_s;
                    for member in &members {
                        if member == &msg.from {
                            continue;
                        }
                        match conv.marks.get(member) {
                            Some(wm) if wm.delivered_seq >= msg.seq => {
                                completed_s = completed_s.max(wm.delivered_at_s);
                            }
                            _ => {
                                all_have = false;
                                break;
                            }
                        }
                    }
                    if all_have && now_s >= completed_s.saturating_add(retention_s) {
                        removed_total += 1;
                        removed_events.insert(msg.event_id);
                    } else {
                        surv.push(msg.clone());
                    }
                }
                let ch = surv.len() != conv.messages.len();
                (surv, ch)
            };
            if !changed {
                continue;
            }
            let stem = conversation_stem(&conv_id)?;
            let log_rel = format!("conversations/{stem}.log");
            let idx_rel = format!("conversations/{stem}.idx");
            let mut new_log = Vec::new();
            let mut new_idx = Vec::with_capacity(survivors.len() * IDX_ENTRY_LEN);
            for msg in &survivors {
                let mut w = Writer::new();
                w.begin_object();
                msg.write_fields(&mut w);
                w.end_object();
                let frame = frame_record(&w.finish(), sha_fn);
                let offset = new_log.len() as u64;
                let frame_len = frame.len() as u32;
                new_log.extend_from_slice(&frame);
                new_idx.extend_from_slice(&encode_idx_entry(msg.seq, offset, frame_len));
            }
            self.fs.write_atomic(&log_rel, &new_log)?;
            self.fs.write_atomic(&idx_rel, &new_idx)?;
            if let Some(conv) = self.conversations.get_mut(&conv_id) {
                conv.by_client_id.clear();
                for (slot, m) in survivors.iter().enumerate() {
                    conv.by_client_id.insert((m.from.clone(), m.client_id.clone()), slot);
                }
                conv.messages = survivors;
            }
        }
        if !removed_events.is_empty() {
            self.events.retain(|ev| !removed_events.contains(&ev.event_id()));
        }

        let blob_keys: Vec<[u8; 32]> = self.blobs.keys().copied().collect();
        for sha in blob_keys {
            let Some(rec) = self.blobs.get(&sha).cloned() else { continue };
            if now_s < rec.created_s.saturating_add(retention_s) {
                continue;
            }
            let still_referenced = !rec.uploader.is_empty()
                && self.conversations.values().any(|conv| {
                    conv.messages.iter().any(|m| {
                        m.from == rec.uploader
                            && m.timestamp_s <= rec.created_s.saturating_add(3600)
                    })
                });
            if !still_referenced {
                let _ = self.fs.remove_file(&Self::blob_rel(&sha));
                self.blobs.remove(&sha);
                removed_total += 1;
            }
        }

        let _ = parse_hex16;
        Ok(removed_total)
    }
}

// ============================================================================
// HTTP/1.1 Request Head Framing & `mmp/2` Dispatcher
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedHead {
    pub method: String,
    pub target: String,
    pub path: String,
    pub query: String,
    pub auth_bearer: Option<String>,
    pub accept: String,
    pub content_length: usize,
    pub close: bool,
}

impl ParsedHead {
    pub fn query_param<'a>(&'a self, key: &str) -> Option<&'a str> {
        for pair in self.query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if k == key {
                return Some(v);
            }
        }
        None
    }
}

pub fn find_head_end(buf: &[u8]) -> Option<(usize, usize)> {
    (0..buf.len()).find_map(|i| {
        if buf[i..].starts_with(b"\r\n\r\n") {
            Some((i, i + 4))
        } else if buf[i..].starts_with(b"\n\n") {
            Some((i, i + 2))
        } else {
            None
        }
    })
}

fn valid_http_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

pub fn parse_http_head(head_without_blank: &[u8]) -> Result<ParsedHead, (u16, &'static str)> {
    if head_without_blank.len() > HEAD_MAX {
        return Err((431, "request header exceeds 8192 bytes"));
    }
    let text = core::str::from_utf8(head_without_blank).map_err(|_| (400, "request header is not UTF-8"))?;
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let first = lines.next().ok_or((400, "empty request line"))?;
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err((400, "malformed request line"));
    };
    let http11 = match version {
        "HTTP/1.1" => true,
        "HTTP/1.0" => false,
        v if v.starts_with("HTTP/") => return Err((505, "HTTP/1.1 or HTTP/1.0 required")),
        _ => return Err((400, "malformed HTTP version")),
    };
    if !matches!(method, "GET" | "POST" | "PUT" | "DELETE") {
        return Err((405, "GET, POST, PUT or DELETE only"));
    }
    if !target.starts_with('/')
        || target.len() > TARGET_MAX
        || target.bytes().any(|b| !(0x21..0x7f).contains(&b))
    {
        return Err((400, "invalid request target"));
    }

    let mut has_host = false;
    let mut auth_bearer: Option<String> = None;
    let mut accept = String::new();
    let mut conn_hdr: Option<&str> = None;
    let mut content_len_hdr: Option<&str> = None;
    let mut count = 0usize;

    for line in lines {
        if line.is_empty() {
            break;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err((400, "folded headers are not supported"));
        }
        let (name, val_raw) = line.split_once(':').ok_or((400, "header missing ':'"))?;
        if !valid_http_token(name) {
            return Err((400, "invalid header name"));
        }
        count += 1;
        if count > HEADERS_MAX {
            return Err((431, "more than 64 headers"));
        }
        let val = val_raw.trim();
        if name.eq_ignore_ascii_case("host") {
            has_host = true;
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err((501, "request body requires Content-Length"));
        } else if name.eq_ignore_ascii_case("content-length") {
            if content_len_hdr.is_some() {
                return Err((400, "duplicate Content-Length"));
            }
            content_len_hdr = Some(val);
        } else if name.eq_ignore_ascii_case("authorization") && auth_bearer.is_none() {
            if let Some(rest) = val.strip_prefix("Bearer ").or_else(|| val.strip_prefix("bearer ")) {
                auth_bearer = Some(String::from(rest.trim()));
            }
        } else if name.eq_ignore_ascii_case("accept") && accept.is_empty() {
            accept = String::from(val);
        } else if name.eq_ignore_ascii_case("connection") && conn_hdr.is_none() {
            conn_hdr = Some(val);
        }
    }

    if http11 && !has_host {
        return Err((400, "HTTP/1.1 requires Host header"));
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let content_length = match content_len_hdr {
        None if matches!(method, "POST" | "PUT") => {
            return Err((411, "POST and PUT require Content-Length"))
        }
        None => 0,
        Some(s) if !s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit()) => {
            s.parse::<usize>().map_err(|_| (400, "invalid Content-Length"))?
        }
        _ => return Err((400, "invalid Content-Length")),
    };
    let is_blob_put = method == "PUT" && path.starts_with("/mmp/2/blobs/");
    let max_body = if is_blob_put {
        MAX_FILE_CIPHER_BYTES
    } else {
        JSON_BODY_MAX
    };
    if content_length > max_body {
        return Err(if is_blob_put {
            (413, "file exceeds 262144-byte (256 KiB) limit")
        } else {
            (413, "request JSON body exceeds 16384-byte limit")
        });
    }
    let conn_val = conn_hdr.unwrap_or("");
    let has_tok = |tok: &str| {
        conn_val
            .split(',')
            .any(|t| t.trim().eq_ignore_ascii_case(tok))
    };
    let close = if http11 { has_tok("close") } else { !has_tok("keep-alive") };

    Ok(ParsedHead {
        method: String::from(method),
        target: String::from(target),
        path: String::from(path),
        query: String::from(query),
        auth_bearer,
        accept,
        content_length,
        close,
    })
}

pub fn http_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        414 => "URI Too Long",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Error",
    }
}

pub fn format_http_response(
    status: u16,
    content_type: &str,
    retry_after_s: Option<u64>,
    close: bool,
    body: &[u8],
) -> Vec<u8> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nServer: mind-msgd\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n",
        status,
        http_reason(status),
        content_type,
        body.len()
    );
    if let Some(sec) = retry_after_s {
        head.push_str(&format!("Retry-After: {sec}\r\n"));
    }
    head.push_str(if close {
        "Connection: close\r\n\r\n"
    } else {
        "Connection: keep-alive\r\n\r\n"
    });
    let mut out = Vec::with_capacity(head.len() + body.len());
    out.extend_from_slice(head.as_bytes());
    out.extend_from_slice(body);
    out
}

pub fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let hex_digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let h = bytes.get(i + 1).copied().and_then(hex_digit)?;
            let l = bytes.get(i + 2).copied().and_then(hex_digit)?;
            out.push((h << 4) | l);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn mmp_error_refusal(err: MmpError) -> Refusal {
    match err {
        e @ MmpError::UnsupportedVersion(_) => Refusal {
            status: 400,
            code: "unsupported_version",
            detail: e.to_string(),
            retry_after_s: None,
        },
        MmpError::NotMmpPath => Refusal::not_found("not an /mmp/2/ endpoint"),
        MmpError::TextTooLong(n) => Refusal {
            status: 413,
            code: "too_large",
            detail: format!("encrypted message body is {n} bytes, over the 4096-byte limit"),
            retry_after_s: None,
        },
        MmpError::FileTooLarge(n) => Refusal {
            status: 413,
            code: "too_large",
            detail: format!("file is {n} bytes, over the {MAX_FILE_PLAIN_BYTES}-byte (256 KiB) limit"),
            retry_after_s: None,
        },
        other => Refusal::bad(other.to_string()),
    }
}

pub enum DispatchOutcome {
    Immediate {
        status: u16,
        content_type: &'static str,
        retry_after_s: Option<u64>,
        body: Vec<u8>,
        audit_tag: &'static str,
        audit_detail: String,
    },
    LongPoll {
        account: String,
        after: u64,
        wait_ms: u64,
        limit: usize,
    },
    Sse {
        account: String,
        after: u64,
        max_events: Option<usize>,
        wait_ms: Option<u64>,
    },
}

pub fn dispatch_request<F: FsBackend>(
    store: &mut NativeStore<F>,
    now_s: u64,
    peer_ip_str: &str,
    head: &ParsedHead,
    body: &[u8],
    parse_json: &mut dyn FnMut(&[u8]) -> Result<Value, MmpError>,
    rand_fill: &mut dyn FnMut(&mut [u8]) -> bool,
) -> DispatchOutcome {
    let res = (|| -> Result<DispatchOutcome, Refusal> {
        let route = check_path(&head.path).map_err(mmp_error_refusal)?;
        let bearer = head.auth_bearer.as_deref();
        match (head.method.as_str(), route) {
            ("POST", "register") => {
                let v = parse_json(body).map_err(mmp_error_refusal)?;
                let parsed = RegisterRequest::decode_value(&v).map_err(mmp_error_refusal)?;
                let (resp, created) = store.register(now_s, &parsed)?;
                Ok(DispatchOutcome::Immediate {
                    status: if created { 201 } else { 200 },
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: if created { "REGISTER" } else { "REGISTER_REPEAT" },
                    audit_detail: format!("{peer_ip_str} account={}", resp.bundle.account),
                })
            }
            ("GET", "keys") => {
                let raw = head
                    .query_param("account")
                    .ok_or_else(|| Refusal::bad("keys requires ?account=<name>"))?;
                let target_name =
                    percent_decode(raw).ok_or_else(|| Refusal::bad("invalid account query encoding"))?;
                let _caller = store.authenticate(now_s, bearer)?;
                let resp = store.lookup_key(&target_name)?;
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: "",
                    audit_detail: String::new(),
                })
            }
            ("POST", "session") => {
                let v = parse_json(body).map_err(mmp_error_refusal)?;
                let parsed = SessionStartRequest::decode_value(&v).map_err(mmp_error_refusal)?;
                let ch = store.start_session(now_s, &parsed, rand_fill)?;
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: ch.encode().into_bytes(),
                    audit_tag: "SESSION_CHALLENGE",
                    audit_detail: format!("{peer_ip_str} account={}", parsed.account),
                })
            }
            ("POST", "session/answer") => {
                let v = parse_json(body).map_err(mmp_error_refusal)?;
                let parsed = SessionAnswerRequest::decode_value(&v).map_err(mmp_error_refusal)?;
                let tok = store.answer_session(now_s, &parsed, rand_fill)?;
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: tok.encode().into_bytes(),
                    audit_tag: "SESSION_OPEN",
                    audit_detail: format!("{peer_ip_str} account={} lifetime_s={}", tok.account, tok.lifetime_s),
                })
            }
            ("DELETE", "session") => {
                let account = store.close_session(now_s, bearer)?;
                let ok = ErrorResponse {
                    error: String::from("ok"),
                    detail: String::from("session closed"),
                    retry_after_s: None,
                };
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: ok.encode().into_bytes(),
                    audit_tag: "SESSION_CLOSE",
                    audit_detail: format!("{peer_ip_str} account={account}"),
                })
            }
            ("POST", "messages") => {
                let v = parse_json(body).map_err(mmp_error_refusal)?;
                let parsed = SendMessageRequest::decode_value(&v).map_err(mmp_error_refusal)?;
                let account = store.authenticate(now_s, bearer)?;
                let resp = store.send_message(now_s, &account, &parsed)?;
                Ok(DispatchOutcome::Immediate {
                    status: if resp.duplicate { 200 } else { 201 },
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: if resp.duplicate { "MESSAGE_DUPLICATE" } else { "MESSAGE" },
                    audit_detail: format!(
                        "{peer_ip_str} from={account} conv={} seq={} kind={} bytes={}",
                        resp.conversation,
                        resp.seq,
                        parsed.envelope.kind_str(),
                        parsed.envelope.quota_bytes()
                    ),
                })
            }
            ("PUT", r) if r.starts_with("blobs/") => {
                let sha = parse_blob_route(r).map_err(mmp_error_refusal)?;
                let account = store.authenticate(now_s, bearer)?;
                let resp = store.put_blob(now_s, &account, &sha, body)?;
                Ok(DispatchOutcome::Immediate {
                    status: if resp.duplicate { 200 } else { 201 },
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: if resp.duplicate { "BLOB_PUT_DUPLICATE" } else { "BLOB_PUT" },
                    audit_detail: format!(
                        "{peer_ip_str} from={account} sha256={} bytes={}",
                        &hex(&sha)[..16],
                        resp.size
                    ),
                })
            }
            ("GET", r) if r.starts_with("blobs/") => {
                let sha = parse_blob_route(r).map_err(mmp_error_refusal)?;
                let account = store.authenticate(now_s, bearer)?;
                let bytes = store.get_blob(&sha)?;
                let blen = bytes.len();
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/octet-stream",
                    retry_after_s: None,
                    body: bytes,
                    audit_tag: "BLOB_GET",
                    audit_detail: format!("{peer_ip_str} by={account} sha256={} bytes={blen}", &hex(&sha)[..16]),
                })
            }
            ("POST", "marks") => {
                let v = parse_json(body).map_err(mmp_error_refusal)?;
                let parsed = MarkRequest::decode_value(&v).map_err(mmp_error_refusal)?;
                let account = store.authenticate(now_s, bearer)?;
                let resp = store.record_mark(now_s, &account, &parsed)?;
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: "MARK",
                    audit_detail: format!(
                        "{peer_ip_str} by={account} conv={} kind={} up_to={}",
                        resp.conversation,
                        resp.kind.as_str(),
                        resp.up_to_seq
                    ),
                })
            }
            ("GET", "history") => {
                let peer_raw = head
                    .query_param("peer")
                    .ok_or_else(|| Refusal::bad("history requires ?peer=<account|#room>"))?;
                let peer_decoded =
                    percent_decode(peer_raw).ok_or_else(|| Refusal::bad("invalid peer query encoding"))?;
                let peer = Target::parse(&peer_decoded).map_err(mmp_error_refusal)?;
                let before = match head.query_param("before") {
                    None | Some("") => None,
                    Some(s) => Some(s.parse::<u64>().map_err(|_| Refusal::bad("before must be u64"))?),
                };
                let limit = match head.query_param("limit") {
                    None | Some("") => 50,
                    Some(s) => s.parse::<usize>().map_err(|_| Refusal::bad("limit must be integer"))?,
                };
                let account = store.authenticate(now_s, bearer)?;
                let hist = store.history(&account, &peer, before, limit)?;
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: hist.encode().into_bytes(),
                    audit_tag: "",
                    audit_detail: String::new(),
                })
            }
            ("GET", "events") => {
                let after = match head.query_param("after") {
                    None | Some("") => 0,
                    Some(s) => s.parse::<u64>().map_err(|_| Refusal::bad("after must be u64"))?,
                };
                let wait_ms = match head.query_param("wait_ms") {
                    None | Some("") => None,
                    Some(s) => Some(
                        s.parse::<u64>()
                            .map_err(|_| Refusal::bad("wait_ms must be u64"))?
                            .min(25_000),
                    ),
                };
                let limit = match head.query_param("limit") {
                    None | Some("") => EVENTS_BATCH_MAX,
                    Some(s) => s.parse::<usize>().map_err(|_| Refusal::bad("limit must be integer"))?,
                };
                let max_events = match head.query_param("max_events") {
                    None | Some("") => None,
                    Some(s) => Some(s.parse::<usize>().map_err(|_| Refusal::bad("max_events must be integer"))?),
                };
                let mode = head.query_param("mode");
                let want_poll = mode == Some("poll") || (mode.is_none() && head.accept.contains("application/json"));
                let account = store.authenticate(now_s, bearer)?;
                if want_poll {
                    Ok(DispatchOutcome::LongPoll {
                        account,
                        after,
                        wait_ms: wait_ms.unwrap_or(15_000),
                        limit,
                    })
                } else {
                    Ok(DispatchOutcome::Sse {
                        account,
                        after,
                        max_events,
                        wait_ms,
                    })
                }
            }
            ("GET", "contacts") => {
                let account = store.authenticate(now_s, bearer)?;
                let resp = store.list_contacts(&account)?;
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: "",
                    audit_detail: String::new(),
                })
            }
            ("POST", "contacts") => {
                let v = parse_json(body).map_err(mmp_error_refusal)?;
                let parsed = ContactAddRequest::decode_value(&v).map_err(mmp_error_refusal)?;
                let account = store.authenticate(now_s, bearer)?;
                let resp = store.add_contact(&account, &parsed)?;
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: "CONTACT_ADD",
                    audit_detail: format!("{peer_ip_str} account={account} contact={}", parsed.contact),
                })
            }
            ("GET", "rooms") => {
                let account = store.authenticate(now_s, bearer)?;
                let resp = store.list_rooms(&account);
                Ok(DispatchOutcome::Immediate {
                    status: 200,
                    content_type: "application/json",
                    retry_after_s: None,
                    body: resp.encode().into_bytes(),
                    audit_tag: "",
                    audit_detail: String::new(),
                })
            }
            ("POST", "rooms") => {
                let v = parse_json(body).map_err(mmp_error_refusal)?;
                let parsed = RoomCreateRequest::decode_value(&v).map_err(mmp_error_refusal)?;
                let account = store.authenticate(now_s, bearer)?;
                let (info, created) = store.create_or_update_room(now_s, &account, &parsed)?;
                Ok(DispatchOutcome::Immediate {
                    status: if created { 201 } else { 200 },
                    content_type: "application/json",
                    retry_after_s: None,
                    body: info.encode().into_bytes(),
                    audit_tag: if created { "ROOM_CREATE" } else { "ROOM_UPDATE" },
                    audit_detail: format!(
                        "{peer_ip_str} creator={account} room=#{} members={}",
                        info.room,
                        info.members.len()
                    ),
                })
            }
            ("GET" | "POST" | "PUT" | "DELETE", _) => Err(Refusal::not_found(format!("unknown mmp/2 route '{route}'"))),
            _ => Err(Refusal {
                status: 405,
                code: "bad_request",
                detail: String::from("unsupported HTTP method"),
                retry_after_s: None,
            }),
        }
    })();

    match res {
        Ok(outcome) => outcome,
        Err(refusal) => DispatchOutcome::Immediate {
            status: refusal.status,
            content_type: "application/json",
            retry_after_s: refusal.retry_after_s,
            body: refusal.to_wire().encode().into_bytes(),
            audit_tag: "REFUSED",
            audit_detail: format!(
                "{peer_ip_str} {} {} -> {} {} ({})",
                head.method, head.path, refusal.status, refusal.code, refusal.detail
            ),
        },
    }
}
