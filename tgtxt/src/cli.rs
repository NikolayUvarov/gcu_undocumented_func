//! Pure `no_std` command-line parser, Bot API & MTProto 2.0 User API profile codecs, multi-account registry codec,
//! known-chats / message history persistence codecs, and destination path validator for MIND Core's `tgtxt` Telegram
//! client (`253-COM-0007`, `253-COM-0010`, `253-COM-0015`; `issues/253-telegram-and-whatsapp-text-client.md` stages 1–3).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const OK: i32 = 0;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_STATE: i32 = 3;
pub const EXIT_DENIED: i32 = 4;
pub const EXIT_CERT: i32 = 5;
pub const EXIT_NET: i32 = 6;
pub const EXIT_SERVER: i32 = 7;
pub const EXIT_TIMEOUT: i32 = 8;

/// Named MTProto 2.0 TL schema layer (checked at compile time against `mtproto::LAYER` in `main.rs`, `253` §2).
pub const MTPROTO_LAYER: u32 = 195;

pub const DEFAULT_BOT_HOST: &str = "api.telegram.org";
pub const DEFAULT_BOT_PORT: u16 = 443;

pub const VERSION_BANNER: &str =
    "tgtxt 0.2.0 (MTProto 2.0 TL layer 195; Telegram Bot API HTTPS/TLS 1.3)";

pub const STAGE1_DISCLAIMER: &str =
    "Notice (MC-12.3): Bot API (HTTPS/TLS 1.3) and User API (MTProto 2.0 TCP, TL layer 195) are cloud chats without \
     end-to-end encryption. Left out in Stage 2: secret chats, calls, stories, and channel administration.";

pub const USAGE: &str = "\
tgtxt — MIND Core Telegram Bot API & MTProto 2.0 User API client (253-COM-0007, 253-COM-0010, 253-COM-0015).
TL schema layer: 195 (`tgtxt --version`).
Notice (MC-12.3): Bot API (HTTPS/TLS 1.3) and User API (MTProto 2.0 TCP) are cloud-stored chats without end-to-end
encryption. Left out in Stage 2: secret chats (end-to-end MTProto layer), calls, stories, and channel administration.

Usage:
  tgtxt [--account <name>]                     open full-screen TUI in wm (Ctrl+N switches accounts live!)
  tgtxt --version                              print tgtxt version and MTProto TL schema layer
  tgtxt accounts                               list configured Bot API and MTProto User accounts
  tgtxt [--account <name>] setup [--server <https://host[:port]>] [--token-file <path>] [--pin <spki-sha256>]
  tgtxt [--account <name>] me | chats | send | edit | doc | get-file | read | wait
  tgtxt [--account <name>] user login --dc <host:port> [--dc-id <n>] [--padded] --rsa-key-file <path> --creds-file <path>
  tgtxt [--account <name>] user qr --dc <host:port> [--dc-id <n>] [--padded] --rsa-key-file <path> --creds-file <path>
  tgtxt [--account <name>] user dialogs
  tgtxt [--account <name>] user history <peer_id> [--limit <n>]
  tgtxt [--account <name>] user send <peer_id> [<text|->] [--text-file <path>] [--reply <msg_id>]
  tgtxt [--account <name>] user edit <peer_id> <msg_id> <text>
  tgtxt [--account <name>] user delete <msg_id>...
  tgtxt [--account <name>] user upload <peer_id> <file_path> [--caption <text>]
  tgtxt [--account <name>] user download <doc_spec> <dest_path>
  tgtxt [--account <name>] user read [--timeout <sec>]
  tgtxt [--account <name>] user wait [<peer_id>] [--timeout <sec>]

Secrets (MC-10.3, MC-11.9): bot tokens, api_hash, login codes, cloud passwords, and MTProto auth_keys are NEVER accepted
raw on the command line and are kept sealed per-account in keystore (SLOT_SECRETS). Each account keeps its non-secret
state isolated under accounts/<name>/ in SLOT_OWN. Untrusted HTTP heads and JSON bodies run in parse (MC-11.11).
Exit statuses: 0 ok, 2 usage/validation, 3 local config/keystore/file state, 4 network policy denied (MC-11.6),
5 TLS/RSA/DH verification refused, 6 network/protocol/parser error, 7 Telegram API refusal, 8 wait timeout.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountKind {
    Bot,
    User,
}

impl AccountKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bot => "bot",
            Self::User => "user",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "bot" => Some(Self::Bot),
            "user" => Some(Self::User),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountEntry {
    pub account: String,
    pub kind: AccountKind,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotConfig {
    pub account: String,
    pub bot_id: i64,
    pub bot_username: String,
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
    pub pin: Option<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserConfig {
    pub account: String,
    pub user_id: i64,
    pub username: String,
    pub phone: String,
    pub api_id: i32,
    pub dc_id: i32,
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
    pub padded: bool,
    pub server_salt: i64,
    pub time_offset_s: i64,
    pub pts: i32,
    pub qts: i32,
    pub date: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserCredsInput {
    pub api_id: i32,
    pub api_hash: String,
    pub phone: Option<String>,
    pub code: Option<String>,
    pub password: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerAccessRecord {
    pub peer_id: i64,
    pub kind: String, // "user" | "chat" | "channel"
    pub access_hash: i64,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DcEndpointRecord {
    pub dc_id: i32,
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownChat {
    pub id: i64,
    pub kind: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UserCommand {
    Login {
        dc: ServerEndpoint,
        dc_id: i32,
        padded: bool,
        rsa_key_file: String,
        creds_file: String,
    },
    Qr {
        dc: ServerEndpoint,
        dc_id: i32,
        padded: bool,
        rsa_key_file: String,
        creds_file: String,
    },
    Dialogs,
    History {
        peer_id: i64,
        limit: i32,
    },
    Send {
        peer_id: i64,
        text: Option<String>,
        text_file: Option<String>,
        reply_to: Option<i32>,
    },
    Edit {
        peer_id: i64,
        message_id: i32,
        text: String,
    },
    Delete {
        message_ids: Vec<i32>,
    },
    Upload {
        peer_id: i64,
        file_path: String,
        caption: Option<String>,
    },
    Download {
        doc_spec: String,
        dest_path: String,
    },
    Read,
    Wait {
        peer_filter: Option<i64>,
        timeout_s: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    Accounts,
    Tui,
    Setup {
        server: ServerEndpoint,
        token_file: Option<String>,
        pin: Option<[u8; 32]>,
    },
    Me,
    Chats,
    Send {
        chat: String,
        text: Option<String>,
        text_file: Option<String>,
        reply_to: Option<i64>,
    },
    Edit {
        chat: String,
        message_id: i64,
        text: String,
    },
    Doc {
        chat: String,
        file_path: String,
        caption: Option<String>,
    },
    GetFile {
        file_id: String,
        dest_path: String,
    },
    Read {
        chat_filter: Option<i64>,
        follow: bool,
        max_updates: Option<usize>,
        timeout_s: Option<u64>,
    },
    Wait {
        chat_filter: Option<i64>,
        timeout_s: u64,
    },
    User(UserCommand),
}

pub fn parse_ipv4(text: &str) -> Option<u32> {
    let mut octets = [0u8; 4];
    let mut parts = text.split('.');
    for slot in &mut octets {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(octets))
}

pub fn parse_server(raw: &str) -> Result<ServerEndpoint, String> {
    let s = raw.trim();
    if s.starts_with("http://") {
        return Err(String::from(
            "plain http:// is refused: tgtxt Bot API requires HTTPS over TLS 1.3",
        ));
    }
    let stripped = s.strip_prefix("https://").unwrap_or(s).trim_end_matches('/');
    if stripped.contains('/') {
        return Err(format!("unexpected URL path in --server '{raw}'"));
    }
    let (host, port) = match stripped.rsplit_once(':') {
        Some((h, p)) => {
            let port = p
                .parse::<u16>()
                .ok()
                .filter(|&n| n != 0)
                .ok_or_else(|| format!("invalid TCP port in '{raw}'"))?;
            (h, port)
        }
        None => (stripped, DEFAULT_BOT_PORT),
    };
    if host.is_empty()
        || host.len() > 253
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return Err(format!("invalid server hostname '{host}'"));
    }
    Ok(ServerEndpoint {
        host: String::from(host),
        address: parse_ipv4(host),
        port,
    })
}

/// Parses `<host:port>` or `tcp://<host:port>` for an MTProto 2.0 TCP data-centre endpoint.
pub fn parse_dc_endpoint(raw: &str) -> Result<ServerEndpoint, String> {
    let s = raw.trim().strip_prefix("tcp://").unwrap_or(raw.trim());
    let Some((host, port_s)) = s.rsplit_once(':') else {
        return Err(format!("invalid MTProto DC '{raw}': expected <host:port>"));
    };
    let port = port_s
        .parse::<u16>()
        .ok()
        .filter(|&p| p > 0)
        .ok_or_else(|| format!("invalid TCP port in '{raw}'"))?;
    if host.is_empty()
        || host.len() > 253
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return Err(format!("invalid DC hostname '{host}'"));
    }
    Ok(ServerEndpoint {
        host: String::from(host),
        address: parse_ipv4(host),
        port,
    })
}

pub fn validate_account_label(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 24
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(String::from(
            "account name must be 1..=24 ASCII [A-Za-z0-9._-] characters",
        ));
    }
    Ok(())
}

pub fn parse_hex_32(hex_s: &str) -> Result<[u8; 32], String> {
    let t = hex_s.trim();
    if t.len() != 64 {
        return Err(String::from("SPKI pin must be 64 hexadecimal digits (SHA-256)"));
    }
    let mut out = [0u8; 32];
    let nib = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let bytes = t.as_bytes();
    for i in 0..32 {
        let hi = nib(bytes[2 * i]).ok_or_else(|| String::from("SPKI pin contains non-hex digit"))?;
        let lo = nib(bytes[2 * i + 1]).ok_or_else(|| String::from("SPKI pin contains non-hex digit"))?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

pub fn parse_hex_vec(hex_s: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = hex_s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() || clean.len() % 2 != 0 {
        return Err(String::from("hex value must have an even number of digits"));
    }
    let nib = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.chunks_exact(2) {
        let h = nib(pair[0]).ok_or_else(|| String::from("non-hex digit"))?;
        let l = nib(pair[1]).ok_or_else(|| String::from("non-hex digit"))?;
        out.push((h << 4) | l);
    }
    Ok(out)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let digits = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(digits[(b >> 4) as usize] as char);
        s.push(digits[(b & 0x0F) as usize] as char);
    }
    s
}

/// Validates that a downloaded file destination stays inside `ram:` or `data/` without `..` traversal.
pub fn validate_dest_path(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.is_empty() || p.ends_with('/') || p == "ram:" || p.bytes().any(|b| b < 0x20 || b == 0x7F || b == b'\\') {
        return Err(String::from("destination must name a file under 'ram:' or 'data/'"));
    }
    let allowed = p.starts_with("ram:") || p.starts_with("data/");
    if !allowed {
        return Err(String::from("destination path must be on 'ram:' or under 'data/'"));
    }
    let after_vol = p.strip_prefix("ram:").unwrap_or(p);
    if after_vol.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return Err(String::from("destination path cannot contain '..' or empty segments"));
    }
    Ok(String::from(p))
}

pub fn split(raw: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars();

    while let Some(ch) = chars.next() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    cur.push(ch);
                }
            }
            Some('"') => {
                if ch == '"' {
                    quote = None;
                } else if ch == '\\' {
                    match chars.next() {
                        Some('n') => cur.push('\n'),
                        Some('r') => cur.push('\r'),
                        Some('t') => cur.push('\t'),
                        Some('"') => cur.push('"'),
                        Some('\\') => cur.push('\\'),
                        Some(other) => {
                            cur.push('\\');
                            cur.push(other);
                        }
                        None => return Err(String::from("unterminated escape in double quotes")),
                    }
                } else {
                    cur.push(ch);
                }
            }
            Some(_) => unreachable!(),
            None => {
                if ch.is_ascii_whitespace() {
                    if in_word {
                        words.push(core::mem::take(&mut cur));
                        in_word = false;
                    }
                } else if ch == '\'' || ch == '"' {
                    in_word = true;
                    quote = Some(ch);
                } else {
                    in_word = true;
                    cur.push(ch);
                }
            }
        }
    }
    if quote.is_some() {
        return Err(String::from("unterminated quote on command line"));
    }
    if in_word {
        words.push(cur);
    }
    Ok(words)
}

fn parse_user_subcommand(sub: &[&str]) -> Result<UserCommand, String> {
    let Some(&action) = sub.first() else {
        return Err(String::from(
            "usage: tgtxt [--account <name>] user <login|qr|dialogs|history|send|edit|delete|upload|download|read|wait>",
        ));
    };
    match action {
        "login" | "qr" => {
            let mut dc = None;
            let mut dc_id = 2i32;
            let mut padded = false;
            let mut rsa_key_file = None;
            let mut creds_file = None;
            let mut j = 1usize;
            while j < sub.len() {
                match sub[j] {
                    "--dc" => {
                        dc = Some(parse_dc_endpoint(sub.get(j + 1).ok_or("--dc requires <host:port>")?)?);
                        j += 2;
                    }
                    "--dc-id" => {
                        dc_id = sub
                            .get(j + 1)
                            .ok_or("--dc-id requires an integer")?
                            .parse::<i32>()
                            .ok()
                            .filter(|&n| (1..=10).contains(&n))
                            .ok_or("--dc-id must be 1..=10")?;
                        j += 2;
                    }
                    "--padded" => {
                        padded = true;
                        j += 1;
                    }
                    "--rsa-key-file" => {
                        rsa_key_file = Some(String::from(
                            *sub.get(j + 1).ok_or("--rsa-key-file requires <path>")?,
                        ));
                        j += 2;
                    }
                    "--creds-file" => {
                        creds_file = Some(String::from(
                            *sub.get(j + 1).ok_or("--creds-file requires <path>")?,
                        ));
                        j += 2;
                    }
                    bad if bad == "--api-hash"
                        || bad.starts_with("--api-hash=")
                        || bad == "--password"
                        || bad.starts_with("--password=")
                        || bad == "--code"
                        || bad.starts_with("--code=") =>
                    {
                        return Err(String::from(
                            "refusing raw secret/code on command line (MC-10.3, MC-11.9): supply --creds-file <path>",
                        ));
                    }
                    other => return Err(format!("unknown user {action} option '{other}'")),
                }
            }
            let dc = dc.ok_or_else(|| format!("user {action} requires --dc <host:port>"))?;
            let rsa_key_file =
                rsa_key_file.ok_or_else(|| format!("user {action} requires --rsa-key-file <path>"))?;
            let creds_file =
                creds_file.ok_or_else(|| format!("user {action} requires --creds-file <path>"))?;
            if action == "qr" {
                Ok(UserCommand::Qr {
                    dc,
                    dc_id,
                    padded,
                    rsa_key_file,
                    creds_file,
                })
            } else {
                Ok(UserCommand::Login {
                    dc,
                    dc_id,
                    padded,
                    rsa_key_file,
                    creds_file,
                })
            }
        }
        "dialogs" | "chats" => {
            if sub.len() > 1 {
                return Err(String::from("user dialogs takes no arguments"));
            }
            Ok(UserCommand::Dialogs)
        }
        "history" => {
            let peer_s = *sub.get(1).ok_or("user history requires <peer_id>")?;
            let peer_id = peer_s
                .parse::<i64>()
                .map_err(|_| String::from("<peer_id> must be an integer"))?;
            let mut limit = 20i32;
            let mut j = 2usize;
            while j < sub.len() {
                match sub[j] {
                    "--limit" => {
                        limit = sub
                            .get(j + 1)
                            .ok_or("--limit requires <count>")?
                            .parse::<i32>()
                            .ok()
                            .filter(|&n| (1..=100).contains(&n))
                            .ok_or("--limit must be 1..=100")?;
                        j += 2;
                    }
                    other => return Err(format!("unknown user history option '{other}'")),
                }
            }
            Ok(UserCommand::History { peer_id, limit })
        }
        "send" => {
            let peer_s = *sub.get(1).ok_or("user send requires <peer_id>")?;
            let peer_id = peer_s
                .parse::<i64>()
                .map_err(|_| String::from("<peer_id> must be an integer"))?;
            let mut text = None;
            let mut text_file = None;
            let mut reply_to = None;
            let mut j = 2usize;
            while j < sub.len() {
                match sub[j] {
                    "--text-file" => {
                        text_file = Some(String::from(*sub.get(j + 1).ok_or("--text-file requires <path>")?));
                        j += 2;
                    }
                    "--reply" => {
                        reply_to = Some(
                            sub.get(j + 1)
                                .ok_or("--reply requires <msg_id>")?
                                .parse::<i32>()
                                .map_err(|_| String::from("--reply must be integer msg_id"))?,
                        );
                        j += 2;
                    }
                    val if !val.starts_with('-') || val == "-" => {
                        if text.is_some() {
                            return Err(format!("unexpected extra argument '{val}'"));
                        }
                        text = Some(String::from(val));
                        j += 1;
                    }
                    other => return Err(format!("unknown user send option '{other}'")),
                }
            }
            if text.is_some() && text_file.is_some() {
                return Err(String::from("give either positional text/<-> or --text-file, not both"));
            }
            if text.is_none() && text_file.is_none() {
                return Err(String::from("user send requires text (<text>, '-', or --text-file <path>)"));
            }
            Ok(UserCommand::Send {
                peer_id,
                text,
                text_file,
                reply_to,
            })
        }
        "edit" => {
            let peer_id = sub
                .get(1)
                .ok_or("user edit requires <peer_id> <msg_id> <text>")?
                .parse::<i64>()
                .map_err(|_| String::from("<peer_id> must be integer"))?;
            let message_id = sub
                .get(2)
                .ok_or("user edit requires <msg_id> <text>")?
                .parse::<i32>()
                .map_err(|_| String::from("<msg_id> must be integer"))?;
            let text = String::from(*sub.get(3).ok_or("user edit requires <text>")?);
            if sub.len() > 4 {
                return Err(String::from("unexpected extra arguments to user edit"));
            }
            Ok(UserCommand::Edit {
                peer_id,
                message_id,
                text,
            })
        }
        "delete" => {
            if sub.len() < 2 {
                return Err(String::from("user delete requires at least one <msg_id>"));
            }
            let mut ids = Vec::with_capacity(sub.len() - 1);
            for s in &sub[1..] {
                ids.push(
                    s.parse::<i32>()
                        .map_err(|_| format!("invalid integer message_id '{s}'"))?,
                );
            }
            Ok(UserCommand::Delete { message_ids: ids })
        }
        "upload" | "doc" => {
            let peer_id = sub
                .get(1)
                .ok_or("user upload requires <peer_id> <file_path>")?
                .parse::<i64>()
                .map_err(|_| String::from("<peer_id> must be integer"))?;
            let file_path = String::from(*sub.get(2).ok_or("user upload requires <file_path>")?);
            let mut caption = None;
            let mut j = 3usize;
            while j < sub.len() {
                match sub[j] {
                    "--caption" | "-c" => {
                        caption = Some(String::from(*sub.get(j + 1).ok_or("--caption requires <text>")?));
                        j += 2;
                    }
                    other => return Err(format!("unknown user upload option '{other}'")),
                }
            }
            Ok(UserCommand::Upload {
                peer_id,
                file_path,
                caption,
            })
        }
        "download" | "get-file" => {
            let doc_spec = String::from(*sub.get(1).ok_or("user download requires <doc_spec> <dest_path>")?);
            let dest_raw = *sub.get(2).ok_or("user download requires <dest_path>")?;
            if sub.len() > 3 {
                return Err(String::from("unexpected extra arguments to user download"));
            }
            let dest_path = validate_dest_path(dest_raw)?;
            Ok(UserCommand::Download { doc_spec, dest_path })
        }
        "read" => {
            if sub.len() > 1 {
                return Err(String::from("user read takes no arguments"));
            }
            Ok(UserCommand::Read)
        }
        "wait" => {
            let mut peer_filter = None;
            let mut timeout_s = 30u64;
            let mut j = 1usize;
            while j < sub.len() {
                match sub[j] {
                    "--timeout" => {
                        timeout_s = sub
                            .get(j + 1)
                            .ok_or("--timeout requires seconds")?
                            .parse::<u64>()
                            .ok()
                            .filter(|&n| (1..=600).contains(&n))
                            .ok_or("--timeout must be 1..=600 seconds")?;
                        j += 2;
                    }
                    val if peer_filter.is_none() && val.parse::<i64>().is_ok() => {
                        peer_filter = Some(val.parse::<i64>().unwrap());
                        j += 1;
                    }
                    other => return Err(format!("unknown user wait option '{other}'")),
                }
            }
            Ok(UserCommand::Wait {
                peer_filter,
                timeout_s,
            })
        }
        other => Err(format!("unknown tgtxt user subcommand '{other}'")),
    }
}

pub fn parse_args(words: &[String]) -> Result<(Option<String>, Command), String> {
    if words.is_empty() {
        return Ok((None, Command::Tui));
    }
    let mut account: Option<String> = None;
    let mut rest: Vec<&str> = Vec::with_capacity(words.len());
    let mut i = 0usize;
    while i < words.len() {
        let w = words[i].as_str();
        if w == "--token"
            || w.starts_with("--token=")
            || w == "--api-hash"
            || w.starts_with("--api-hash=")
            || w == "--password"
            || w.starts_with("--password=")
        {
            return Err(String::from(
                "refusing raw secret/token on command line (MC-10.3, MC-11.9): use --token-file / --creds-file or interactive no-echo prompt",
            ));
        }
        if w == "--account" || w == "-a" {
            let val = words
                .get(i + 1)
                .ok_or_else(|| String::from("--account requires a name"))?;
            validate_account_label(val)?;
            account = Some(val.clone());
            i += 2;
        } else {
            rest.push(w);
            i += 1;
        }
    }

    if rest.is_empty() {
        return Ok((account, Command::Tui));
    }
    if matches!(rest[0], "help" | "--help" | "-h") {
        return Ok((account, Command::Help));
    }
    if matches!(rest[0], "version" | "--version" | "-V") {
        return Ok((account, Command::Version));
    }
    if rest[0] == "accounts" {
        if rest.len() > 1 {
            return Err(String::from("accounts takes no arguments"));
        }
        return Ok((account, Command::Accounts));
    }
    if rest[0] == "user" {
        return Ok((account, Command::User(parse_user_subcommand(&rest[1..])?)));
    }

    // Optional `tgtxt bot ...` compatibility prefix from issues/253 §1.
    let sub = if rest[0] == "bot" && rest.len() > 1 {
        &rest[1..]
    } else {
        &rest[..]
    };

    match sub[0] {
        "setup" | "login" => {
            let mut server = ServerEndpoint {
                host: String::from(DEFAULT_BOT_HOST),
                address: None,
                port: DEFAULT_BOT_PORT,
            };
            let mut token_file = None;
            let mut pin = None;
            let mut j = 1usize;
            while j < sub.len() {
                match sub[j] {
                    "--server" => {
                        server = parse_server(sub.get(j + 1).ok_or("--server requires <https://host[:port]>")?)?;
                        j += 2;
                    }
                    "--token-file" => {
                        token_file = Some(String::from(*sub.get(j + 1).ok_or("--token-file requires <path>")?));
                        j += 2;
                    }
                    "--pin" => {
                        pin = Some(parse_hex_32(sub.get(j + 1).ok_or("--pin requires 64 hex digits")?)?);
                        j += 2;
                    }
                    other => return Err(format!("unknown setup option '{other}'")),
                }
            }
            Ok((
                account,
                Command::Setup {
                    server,
                    token_file,
                    pin,
                },
            ))
        }
        "me" | "whoami" => {
            if sub.len() > 1 {
                return Err(String::from("me takes no arguments"));
            }
            Ok((account, Command::Me))
        }
        "chats" => {
            if sub.len() > 1 {
                return Err(String::from("chats takes no arguments"));
            }
            Ok((account, Command::Chats))
        }
        "send" => {
            let chat = String::from(*sub.get(1).ok_or("send requires <chat_id|@channel>")?);
            let mut text = None;
            let mut text_file = None;
            let mut reply_to = None;
            let mut j = 2usize;
            while j < sub.len() {
                match sub[j] {
                    "--text-file" => {
                        text_file = Some(String::from(*sub.get(j + 1).ok_or("--text-file requires <path>")?));
                        j += 2;
                    }
                    "--reply" => {
                        let s = *sub.get(j + 1).ok_or("--reply requires <msg_id>")?;
                        reply_to = Some(
                            s.parse::<i64>()
                                .map_err(|_| String::from("--reply must be an integer message_id"))?,
                        );
                        j += 2;
                    }
                    val if !val.starts_with('-') || val == "-" => {
                        if text.is_some() {
                            return Err(format!("unexpected extra argument '{val}'"));
                        }
                        text = Some(String::from(val));
                        j += 1;
                    }
                    other => return Err(format!("unknown send option '{other}'")),
                }
            }
            if text.is_some() && text_file.is_some() {
                return Err(String::from("give either positional text/<-> or --text-file, not both"));
            }
            if text.is_none() && text_file.is_none() {
                return Err(String::from(
                    "send requires message text (<text>, '-', or --text-file <path>)",
                ));
            }
            Ok((
                account,
                Command::Send {
                    chat,
                    text,
                    text_file,
                    reply_to,
                },
            ))
        }
        "edit" => {
            let chat = String::from(*sub.get(1).ok_or("edit requires <chat_id|@channel> <msg_id> <text>")?);
            let mid_s = *sub.get(2).ok_or("edit requires <msg_id> <text>")?;
            let message_id = mid_s
                .parse::<i64>()
                .map_err(|_| String::from("<msg_id> must be an integer"))?;
            let text = String::from(*sub.get(3).ok_or("edit requires <text>")?);
            if sub.len() > 4 {
                return Err(String::from("unexpected extra arguments to edit"));
            }
            Ok((
                account,
                Command::Edit {
                    chat,
                    message_id,
                    text,
                },
            ))
        }
        "doc" | "send-file" | "upload" => {
            let chat = String::from(*sub.get(1).ok_or("doc requires <chat_id|@channel> <file_path>")?);
            let file_path = String::from(*sub.get(2).ok_or("doc requires <file_path>")?);
            let mut caption = None;
            let mut j = 3usize;
            while j < sub.len() {
                match sub[j] {
                    "--caption" | "-c" => {
                        caption = Some(String::from(*sub.get(j + 1).ok_or("--caption requires <text>")?));
                        j += 2;
                    }
                    other => return Err(format!("unknown doc option '{other}'")),
                }
            }
            Ok((
                account,
                Command::Doc {
                    chat,
                    file_path,
                    caption,
                },
            ))
        }
        "get-file" | "download" => {
            let file_id = String::from(*sub.get(1).ok_or("get-file requires <file_id> <dest_path>")?);
            let dest_raw = *sub.get(2).ok_or("get-file requires <dest_path> (ram:... or data/...)")?;
            if sub.len() > 3 {
                return Err(String::from("unexpected extra arguments to get-file"));
            }
            let dest_path = validate_dest_path(dest_raw)?;
            Ok((account, Command::GetFile { file_id, dest_path }))
        }
        "read" => {
            let mut chat_filter = None;
            let mut follow = false;
            let mut max_updates = None;
            let mut timeout_s = None;
            let mut j = 1usize;
            while j < sub.len() {
                match sub[j] {
                    "--follow" | "-f" => {
                        follow = true;
                        j += 1;
                    }
                    "--max-updates" => {
                        let s = *sub.get(j + 1).ok_or("--max-updates requires a count")?;
                        max_updates = Some(
                            s.parse::<usize>()
                                .ok()
                                .filter(|&n| n > 0)
                                .ok_or("--max-updates must be >= 1")?,
                        );
                        j += 2;
                    }
                    "--timeout" => {
                        let s = *sub.get(j + 1).ok_or("--timeout requires seconds")?;
                        timeout_s = Some(
                            s.parse::<u64>()
                                .ok()
                                .filter(|&n| (1..=600).contains(&n))
                                .ok_or("--timeout must be 1..=600 seconds")?,
                        );
                        j += 2;
                    }
                    val if chat_filter.is_none() && val.parse::<i64>().is_ok() => {
                        chat_filter = Some(val.parse::<i64>().unwrap());
                        j += 1;
                    }
                    other => return Err(format!("unknown read argument '{other}'")),
                }
            }
            Ok((
                account,
                Command::Read {
                    chat_filter,
                    follow,
                    max_updates,
                    timeout_s,
                },
            ))
        }
        "wait" => {
            let mut chat_filter = None;
            let mut timeout_s = 30u64;
            let mut j = 1usize;
            while j < sub.len() {
                match sub[j] {
                    "--chat" => {
                        let s = *sub.get(j + 1).ok_or("--chat requires <chat_id>")?;
                        chat_filter =
                            Some(s.parse::<i64>().map_err(|_| String::from("--chat must be integer chat_id"))?);
                        j += 2;
                    }
                    "--timeout" => {
                        let s = *sub.get(j + 1).ok_or("--timeout requires seconds")?;
                        timeout_s = s
                            .parse::<u64>()
                            .ok()
                            .filter(|&n| (1..=600).contains(&n))
                            .ok_or("--timeout must be 1..=600 seconds")?;
                        j += 2;
                    }
                    val if chat_filter.is_none() && val.parse::<i64>().is_ok() => {
                        chat_filter = Some(val.parse::<i64>().unwrap());
                        j += 1;
                    }
                    other => return Err(format!("unknown wait argument '{other}'")),
                }
            }
            Ok((
                account,
                Command::Wait {
                    chat_filter,
                    timeout_s,
                },
            ))
        }
        other => Err(format!("unknown tgtxt command '{other}' (run 'tgtxt --help')")),
    }
}

// ============================================================================
// Bot, MTProto User & Multi-Account Persistence Codecs
// ============================================================================

pub fn encode_accounts_registry(entries: &[AccountEntry]) -> String {
    let mut out = String::new();
    for e in entries {
        let clean_lbl: String = e.label.chars().filter(|&c| c != '\t' && c != '\n' && c != '\r').collect();
        out.push_str(&format!("{}\t{}\t{}\n", e.account, e.kind.as_str(), clean_lbl));
    }
    out
}

pub fn decode_accounts_registry(text: &str) -> Vec<AccountEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(acc), Some(kind_s), Some(lbl)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let acc = acc.trim();
        let Some(kind) = AccountKind::parse(kind_s.trim()) else {
            continue;
        };
        if validate_account_label(acc).is_err() {
            continue;
        }
        if let Some(existing) = out.iter_mut().find(|e: &&mut AccountEntry| e.account == acc) {
            existing.kind = kind;
            existing.label = String::from(lbl.trim());
        } else {
            out.push(AccountEntry {
                account: String::from(acc),
                kind,
                label: String::from(lbl.trim()),
            });
        }
    }
    out
}

pub fn upsert_account_entry(entries: &mut Vec<AccountEntry>, account: &str, kind: AccountKind, label: &str) {
    if let Some(existing) = entries.iter_mut().find(|e| e.account == account) {
        existing.kind = kind;
        existing.label = String::from(label);
    } else {
        entries.push(AccountEntry {
            account: String::from(account),
            kind,
            label: String::from(label),
        });
    }
}

pub fn encode_bot_config(cfg: &BotConfig) -> String {
    let mut out = String::new();
    out.push_str("mode=bot\n");
    out.push_str(&format!("account={}\n", cfg.account));
    out.push_str(&format!("bot_id={}\n", cfg.bot_id));
    out.push_str(&format!("bot_username={}\n", cfg.bot_username));
    out.push_str(&format!("host={}\n", cfg.host));
    out.push_str(&format!("port={}\n", cfg.port));
    if let Some(pin) = &cfg.pin {
        out.push_str(&format!("pin={}\n", hex_encode(pin)));
    }
    out
}

pub fn decode_bot_config(text: &str) -> Result<BotConfig, String> {
    let mut account = None;
    let mut bot_id = 0i64;
    let mut bot_username = String::new();
    let mut host = None;
    let mut port = DEFAULT_BOT_PORT;
    let mut pin = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "mode" if v.trim() != "bot" => return Err(String::from("profile is not a Bot API account")),
            "account" => account = Some(String::from(v.trim())),
            "bot_id" => bot_id = v.trim().parse::<i64>().map_err(|_| String::from("corrupt bot_id"))?,
            "bot_username" => bot_username = String::from(v.trim()),
            "host" => host = Some(String::from(v.trim())),
            "port" => {
                port = v
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p != 0)
                    .ok_or("corrupt port in bot config")?;
            }
            "pin" => pin = Some(parse_hex_32(v.trim())?),
            _ => {}
        }
    }

    let account = account.ok_or("missing account in bot config")?;
    validate_account_label(&account)?;
    let host = host.ok_or("missing host in bot config")?;
    Ok(BotConfig {
        account,
        bot_id,
        bot_username,
        address: parse_ipv4(&host),
        host,
        port,
        pin,
    })
}

pub fn encode_user_config(cfg: &UserConfig) -> String {
    let mut out = String::new();
    out.push_str("mode=user\n");
    out.push_str(&format!("account={}\n", cfg.account));
    out.push_str(&format!("user_id={}\n", cfg.user_id));
    out.push_str(&format!("username={}\n", cfg.username));
    out.push_str(&format!("phone={}\n", cfg.phone));
    out.push_str(&format!("api_id={}\n", cfg.api_id));
    out.push_str(&format!("dc_id={}\n", cfg.dc_id));
    out.push_str(&format!("host={}\n", cfg.host));
    out.push_str(&format!("port={}\n", cfg.port));
    out.push_str(&format!("padded={}\n", cfg.padded as u8));
    out.push_str(&format!("server_salt={}\n", cfg.server_salt));
    out.push_str(&format!("time_offset_s={}\n", cfg.time_offset_s));
    out.push_str(&format!("pts={}\n", cfg.pts));
    out.push_str(&format!("qts={}\n", cfg.qts));
    out.push_str(&format!("date={}\n", cfg.date));
    out
}

pub fn decode_user_config(text: &str) -> Result<UserConfig, String> {
    let mut account = None;
    let mut user_id = 0i64;
    let mut username = String::new();
    let mut phone = String::new();
    let mut api_id = 0i32;
    let mut dc_id = 2i32;
    let mut host = None;
    let mut port = 443u16;
    let mut padded = false;
    let mut server_salt = 0i64;
    let mut time_offset_s = 0i64;
    let mut pts = 0i32;
    let mut qts = 0i32;
    let mut date = 0i32;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let val = v.trim();
        match k.trim() {
            "mode" if val != "user" => return Err(String::from("profile is not an MTProto user account")),
            "account" => account = Some(String::from(val)),
            "user_id" => user_id = val.parse().map_err(|_| String::from("corrupt user_id"))?,
            "username" => username = String::from(val),
            "phone" => phone = String::from(val),
            "api_id" => api_id = val.parse().map_err(|_| String::from("corrupt api_id"))?,
            "dc_id" => dc_id = val.parse().map_err(|_| String::from("corrupt dc_id"))?,
            "host" => host = Some(String::from(val)),
            "port" => {
                port = val
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p > 0)
                    .ok_or("corrupt port in user config")?
            }
            "padded" => padded = val == "1" || val == "true",
            "server_salt" => server_salt = val.parse().map_err(|_| String::from("corrupt server_salt"))?,
            "time_offset_s" => time_offset_s = val.parse().map_err(|_| String::from("corrupt time_offset_s"))?,
            "pts" => pts = val.parse().unwrap_or(0),
            "qts" => qts = val.parse().unwrap_or(0),
            "date" => date = val.parse().unwrap_or(0),
            _ => {}
        }
    }
    let account = account.ok_or("missing account in user config")?;
    validate_account_label(&account)?;
    let host = host.ok_or("missing host in user config")?;
    Ok(UserConfig {
        account,
        user_id,
        username,
        phone,
        api_id,
        dc_id,
        address: parse_ipv4(&host),
        host,
        port,
        padded,
        server_salt,
        time_offset_s,
        pts,
        qts,
        date,
    })
}

pub fn decode_user_creds_file(text: &str) -> Result<UserCredsInput, String> {
    let mut api_id = None;
    let mut api_hash = None;
    let mut phone = None;
    let mut code = None;
    let mut password = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let val = v.trim();
        match k.trim() {
            "api_id" => {
                api_id = Some(
                    val.parse::<i32>()
                        .ok()
                        .filter(|&n| n > 0)
                        .ok_or("api_id must be a positive integer")?,
                );
            }
            "api_hash" => {
                if val.is_empty() || val.len() > 128 {
                    return Err(String::from("api_hash must be 1..=128 ASCII chars"));
                }
                api_hash = Some(String::from(val));
            }
            "phone" if !val.is_empty() => phone = Some(String::from(val)),
            "code" if !val.is_empty() => code = Some(String::from(val)),
            "password" if !val.is_empty() => password = Some(String::from(val)),
            _ => {}
        }
    }
    Ok(UserCredsInput {
        api_id: api_id.ok_or("creds file missing api_id=<int>")?,
        api_hash: api_hash.ok_or("creds file missing api_hash=<hex>")?,
        phone,
        code,
        password,
    })
}

/// Parses a DC RSA public-key file (`n=<512-hex>\ne=<int>\n`).
pub fn decode_rsa_public_key_file(text: &str) -> Result<(Vec<u8>, u32), String> {
    let mut n_be = None;
    let mut e = 65537u32;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "n" => {
                let bytes = parse_hex_vec(v.trim())?;
                if bytes.len() != 256 {
                    return Err(format!("RSA modulus n must be 256 bytes (2048 bits), got {}", bytes.len()));
                }
                n_be = Some(bytes);
            }
            "e" => {
                e = v
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|&x| x >= 3 && (x & 1) == 1)
                    .ok_or("RSA exponent e must be an odd integer >= 3")?;
            }
            _ => {}
        }
    }
    Ok((n_be.ok_or("RSA key file missing n=<512-hex>")?, e))
}

pub fn encode_peer_access(peers: &[PeerAccessRecord]) -> String {
    let mut out = String::new();
    for p in peers.iter().take(256) {
        let clean: String = p.title.chars().filter(|&c| c != '\t' && c != '\n' && c != '\r').collect();
        out.push_str(&format!("{}\t{}\t{}\t{}\n", p.peer_id, p.kind, p.access_hash, clean));
    }
    out
}

pub fn decode_peer_access(text: &str) -> Vec<PeerAccessRecord> {
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.splitn(4, '\t').collect();
        if parts.len() < 4 {
            continue;
        }
        let (Ok(peer_id), Ok(access_hash)) = (parts[0].parse::<i64>(), parts[2].parse::<i64>()) else {
            continue;
        };
        out.push(PeerAccessRecord {
            peer_id,
            kind: String::from(parts[1]),
            access_hash,
            title: String::from(parts[3]),
        });
    }
    out
}

pub fn upsert_peer_access(
    peers: &mut Vec<PeerAccessRecord>,
    peer_id: i64,
    kind: &str,
    access_hash: i64,
    title: &str,
) {
    if let Some(existing) = peers.iter_mut().find(|p| p.peer_id == peer_id) {
        existing.kind = String::from(kind);
        if access_hash != 0 || existing.access_hash == 0 {
            existing.access_hash = access_hash;
        }
        if !title.is_empty() {
            existing.title = String::from(title);
        }
        return;
    }
    if peers.len() >= 256 {
        peers.remove(0);
    }
    peers.push(PeerAccessRecord {
        peer_id,
        kind: String::from(kind),
        access_hash,
        title: String::from(title),
    });
}

pub fn encode_dc_endpoints(dcs: &[DcEndpointRecord]) -> String {
    let mut out = String::new();
    for d in dcs {
        out.push_str(&format!("{}\t{}\t{}\n", d.dc_id, d.host, d.port));
    }
    out
}

pub fn decode_dc_endpoints(text: &str) -> Vec<DcEndpointRecord> {
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 3 {
            continue;
        }
        let (Ok(dc_id), Ok(port)) = (parts[0].parse::<i32>(), parts[2].parse::<u16>()) else {
            continue;
        };
        out.push(DcEndpointRecord {
            dc_id,
            host: String::from(parts[1]),
            port,
        });
    }
    out
}

pub fn encode_known_chats(chats: &[KnownChat]) -> String {
    let mut out = String::new();
    for c in chats.iter().take(128) {
        let clean_kind: String = c.kind.chars().filter(|&ch| ch != '\t' && ch != '\n' && ch != '\r').collect();
        let clean_label: String = c.label.chars().filter(|&ch| ch != '\t' && ch != '\n' && ch != '\r').collect();
        out.push_str(&format!("{}\t{}\t{}\n", c.id, clean_kind, clean_label));
    }
    out
}

pub fn decode_known_chats(text: &str) -> Vec<KnownChat> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(id_s), Some(kind), Some(label)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if let Ok(id) = id_s.trim().parse::<i64>() {
            out.push(KnownChat {
                id,
                kind: String::from(kind.trim()),
                label: String::from(label.trim()),
            });
        }
    }
    out
}

pub fn upsert_known_chat(chats: &mut Vec<KnownChat>, id: i64, kind: &str, label: &str) {
    if let Some(existing) = chats.iter_mut().find(|c| c.id == id) {
        if !kind.is_empty() {
            existing.kind = String::from(kind);
        }
        if !label.is_empty() {
            existing.label = String::from(label);
        }
        return;
    }
    if chats.len() >= 128 {
        chats.remove(0);
    }
    chats.push(KnownChat {
        id,
        kind: String::from(kind),
        label: String::from(label),
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredMedia {
    pub file_id: String,
    pub default_name: String,
    pub tag: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredButton {
    pub number: usize,
    pub label: String,
    pub action: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredTgMsg {
    pub message_id: i64,
    pub date: u64,
    pub edited: bool,
    pub reply_to: Option<i64>,
    pub sender: String,
    pub text: String,
    pub media: Vec<StoredMedia>,
    pub buttons: Vec<StoredButton>,
}

fn esc_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '|' => out.push_str("\\p"),
            ';' => out.push_str("\\s"),
            c => out.push(c),
        }
    }
    out
}

fn unesc_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('p') => out.push('|'),
                Some('s') => out.push(';'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn encode_stored_history(msgs: &[StoredTgMsg]) -> String {
    let start = msgs.len().saturating_sub(48);
    let mut out = String::new();
    for m in &msgs[start..] {
        let rep = m.reply_to.map(|r| format!("{r}")).unwrap_or_default();
        let med_str: String = m
            .media
            .iter()
            .map(|md| {
                format!(
                    "{}|{}|{}",
                    esc_field(&md.file_id),
                    esc_field(&md.default_name),
                    esc_field(&md.tag)
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        let btn_str: String = m
            .buttons
            .iter()
            .map(|b| format!("{}|{}|{}", b.number, esc_field(&b.label), esc_field(&b.action)))
            .collect::<Vec<_>>()
            .join(";");
        let line = format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            m.message_id,
            m.date,
            m.edited as u8,
            rep,
            esc_field(&m.sender),
            esc_field(&m.text),
            med_str,
            btn_str,
        );
        if out.len() + line.len() > 15_000 {
            continue;
        }
        out.push_str(&line);
    }
    out
}

pub fn decode_stored_history(raw: &str) -> Vec<StoredTgMsg> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 8 {
            continue;
        }
        let Ok(message_id) = parts[0].parse::<i64>() else { continue };
        let Ok(date) = parts[1].parse::<u64>() else { continue };
        let edited = parts[2] == "1";
        let reply_to = if parts[3].is_empty() {
            None
        } else {
            parts[3].parse::<i64>().ok()
        };
        let sender = unesc_field(parts[4]);
        let text = unesc_field(parts[5]);
        let mut media = Vec::new();
        if !parts[6].is_empty() {
            for item in parts[6].split(';') {
                let mp: Vec<&str> = item.split('|').collect();
                if mp.len() == 3 {
                    media.push(StoredMedia {
                        file_id: unesc_field(mp[0]),
                        default_name: unesc_field(mp[1]),
                        tag: unesc_field(mp[2]),
                    });
                }
            }
        }
        let mut buttons = Vec::new();
        if !parts[7].is_empty() {
            for item in parts[7].split(';') {
                let bp: Vec<&str> = item.split('|').collect();
                if bp.len() == 3 {
                    if let Ok(number) = bp[0].parse::<usize>() {
                        buttons.push(StoredButton {
                            number,
                            label: unesc_field(bp[1]),
                            action: unesc_field(bp[2]),
                        });
                    }
                }
            }
        }
        out.push(StoredTgMsg {
            message_id,
            date,
            edited,
            reply_to,
            sender,
            text,
            media,
            buttons,
        });
    }
    out
}

pub fn upsert_stored_msg(msgs: &mut Vec<StoredTgMsg>, msg: StoredTgMsg) {
    if let Some(existing) = msgs.iter_mut().find(|m| m.message_id == msg.message_id) {
        *existing = msg;
        return;
    }
    if let Err(pos) = msgs.binary_search_by_key(&msg.message_id, |m| m.message_id) {
        msgs.insert(pos, msg);
    }
    if msgs.len() > 64 {
        let drop_n = msgs.len() - 64;
        msgs.drain(..drop_n);
    }
}
