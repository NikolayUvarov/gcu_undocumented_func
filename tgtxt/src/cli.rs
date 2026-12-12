//! Pure `no_std` command-line parser, bot profile configuration codec, known-chats persistence codec, and destination
//! path validator for MIND Core's `tgtxt` console Telegram Bot API client (`253-COM-0007`;
//! `issues/253-telegram-and-whatsapp-text-client.md` stage 1).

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

pub const DEFAULT_BOT_HOST: &str = "api.telegram.org";
pub const DEFAULT_BOT_PORT: u16 = 443;

pub const STAGE1_DISCLAIMER: &str =
    "Stage 1 notice (MC-12.3): tgtxt speaks the Telegram Bot API over TLS 1.3 without end-to-end encryption (MTProto \
     user accounts and Secret Chats are not part of Stage 1).";

pub const USAGE: &str = "\
tgtxt — MIND Core Telegram Bot API client over TLS 1.3 (253-COM-0007, 253-COM-0010).
Stage 1 notice (MC-12.3): tgtxt speaks the Telegram Bot API over TLS 1.3 without end-to-end encryption (MTProto
user accounts and Secret Chats are not part of Stage 1).

Usage:
  tgtxt [--account <name>]                     open full-screen interactive TUI in wm (Ctrl+Alt+F5 shell window)
  tgtxt [--account <name>] setup [--server <https://host[:port]>] [--token-file <path>] [--pin <spki-sha256>]
  tgtxt [--account <name>] me
  tgtxt [--account <name>] chats
  tgtxt [--account <name>] send <chat_id|@channel> [<text|->] [--text-file <path>] [--reply <msg_id>]
  tgtxt [--account <name>] edit <chat_id|@channel> <msg_id> <text>
  tgtxt [--account <name>] doc <chat_id|@channel> <file_path> [--caption <text>]
  tgtxt [--account <name>] get-file <file_id> <dest_path>
  tgtxt [--account <name>] read [<chat_id>] [--follow] [--max-updates <n>] [--timeout <sec>]
  tgtxt [--account <name>] wait [<chat_id>] [--timeout <sec>]

Secrets (MC-10.3, MC-11.9): bot tokens are NEVER accepted on the command line and are redacted from all output;
supply --token-file <path> or type the token interactively with no echo into keystore (SLOT_SECRETS).
Untrusted HTTP heads and JSON bodies are parsed in an isolated parse helper session (MC-11.11).
Exit statuses: 0 ok, 2 usage/validation, 3 local config/keystore/file state, 4 network policy denied (MC-11.6),
5 TLS certificate or pin refused, 6 network/protocol/parser error, 7 Bot API refusal, 8 wait timeout.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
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
pub struct KnownChat {
    pub id: i64,
    pub kind: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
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
            "plain http:// is refused: tgtxt requires HTTPS over TLS 1.3",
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

pub fn parse_args(words: &[String]) -> Result<(Option<String>, Command), String> {
    if words.is_empty() {
        return Ok((None, Command::Tui));
    }
    let mut account: Option<String> = None;
    let mut rest: Vec<&str> = Vec::with_capacity(words.len());
    let mut i = 0usize;
    while i < words.len() {
        let w = words[i].as_str();
        if w == "--token" || w.starts_with("--token=") {
            return Err(String::from(
                "refusing raw bot token on command line (MC-10.3, MC-11.9): use --token-file <path> or interactive no-echo prompt",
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
                        reply_to = Some(s.parse::<i64>().map_err(|_| String::from("--reply must be an integer message_id"))?);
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
                return Err(String::from("send requires message text (<text>, '-', or --text-file <path>)"));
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
                    val if chat_filter.is_none() && (val.parse::<i64>().is_ok()) => {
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
                        chat_filter = Some(s.parse::<i64>().map_err(|_| String::from("--chat must be integer chat_id"))?);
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

pub fn encode_bot_config(cfg: &BotConfig) -> String {
    let mut out = String::new();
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
            .map(|md| format!("{}|{}|{}", esc_field(&md.file_id), esc_field(&md.default_name), esc_field(&md.tag)))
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

pub fn upsert_stored_msg(list: &mut Vec<StoredTgMsg>, item: StoredTgMsg) {
    if let Some(existing) = list.iter_mut().find(|m| m.message_id == item.message_id) {
        *existing = item;
        return;
    }
    if list.len() >= 48 {
        list.remove(0);
    }
    list.push(item);
}
