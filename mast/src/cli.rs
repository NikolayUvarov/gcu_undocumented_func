//! Command-line parser, non-secret `SLOT_OWN` configuration & `Link` cursor store codecs, and plain-text CLI
//! formatters for `mast` (`254-COM-0013`, `issues/254-mastodon-text-client.md`).
//! Pure `no_std` + `alloc` with no system calls so `tests/mastodon_host.rs` verifies it directly.

use crate::mastodon::{
    self, is_valid_cursor_id, normalize_instance_base, Notification, SearchResults, Status, StatusContext,
    StreamTopic, TimelineFeed, Visibility, DEFAULT_MAX_CHARS,
};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Exit statuses (`issues/254` §4, matching `wifi join`):
/// - `0`: command succeeded;
/// - `1`: refused by network policy (`MC-11.6`), TLS certificate/SPKI pin, OAuth/API error, or post limit/validation;
/// - `2`: wrong command line, missing setup, or network timeout / no answer.
pub const EXIT_OK: i32 = 0;
pub const EXIT_REFUSED: i32 = 1;
pub const EXIT_NO_ANSWER: i32 = 2;

pub const STAGE_DISCLAIMER: &str =
    "Transport: HTTPS / TLS 1.3 (NO end-to-end encryption — instance operators can read all posts, including direct/mentioned-only posts, MC-12.3).";

pub const USAGE: &str = "\
mast — MIND Core Mastodon / Fediverse client over HTTPS / TLS 1.3 (254-COM-0013)
Transport: TLS 1.3 without end-to-end encryption; instance operators (yours and recipients') can read posts, including 'direct' (mentioned-only) messages (MC-12.3).

Usage:
  mast [--account <name>]
      Open the full-screen mind::tui Mastodon interface in wm.
  mast [--account <name>] login <https://instance> [--prepare-pkce | --code-file <path> | --token-file <path>] [--pin <spki-sha256-hex>]
      Register OAuth 2.0 + PKCE (S256) client and store token in keystore (never pass raw tokens on argv, MC-10.3).
  mast [--account <name>] logout
      Revoke OAuth token on the instance and delete local keystore secrets.
  mast [--account <name>] me
      Verify account credentials and instance character limit.
  mast [--account <name>] timeline [home|local|federated|bookmarks|favourites|tag:<name>|list:<id>] [--limit <n>] [--max-id <id>] [--min-id <id>] [--next]
      Fetch a timeline page; --next advances using the server's HTTP Link cursor (never guessing IDs).
  mast [--account <name>] thread <status_id>
      Display ancestor, focal, and descendant posts of a conversation thread.
  mast [--account <name>] post [<text|->] [--file <path>] [--cw <spoiler>] [--visibility public|unlisted|private|direct] [--lang <iso>] [--reply <id>] [--media <path> [--alt <text>]] [--idempotency-key <key>]
      Publish a status with a unique Idempotency-Key (MC-6.6), enforcing instance max_characters.
  mast [--account <name>] edit <status_id> [<text>] [--file <path>] [--cw <spoiler>]
  mast [--account <name>] delete <status_id>
  mast [--account <name>] boost [--undo] <status_id>
  mast [--account <name>] fav [--undo] <status_id>
  mast [--account <name>] bookmark [--undo] <status_id>
  mast [--account <name>] follow|unfollow|mute|block <acct_or_id>
  mast [--account <name>] notifications [--since <id>] [--limit <n>]
  mast [--account <name>] stream [user|local|public|tag:<name>] [--max-events <n>] [--timeout <sec>]
  mast [--account <name>] media-get <status_id_or_https_url> <dest_path>
  mast [--account <name>] search <query> [--limit <n>]

Exit statuses: 0 ok, 1 refused (policy MC-11.6, TLS certificate, OAuth/API or limit error), 2 usage or timeout/no answer.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationOp {
    Follow,
    Unfollow,
    Mute,
    Block,
}

impl RelationOp {
    pub fn action_segment(self) -> &'static str {
        match self {
            Self::Follow => "follow",
            Self::Unfollow => "unfollow",
            Self::Mute => "mute",
            Self::Block => "block",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Tui,
    Login {
        instance: String,
        token_file: Option<String>,
        code_file: Option<String>,
        prepare_pkce: bool,
        pin: Option<[u8; 32]>,
    },
    Logout,
    Me,
    Timeline {
        feed: TimelineFeed,
        limit: usize,
        max_id: Option<String>,
        min_id: Option<String>,
        next_page: bool,
    },
    Thread {
        status_id: String,
    },
    Post {
        text: Option<String>,
        file: Option<String>,
        cw: Option<String>,
        visibility: Visibility,
        lang: Option<String>,
        reply_to: Option<String>,
        media: Vec<(String, Option<String>)>,
        poll_options: Vec<String>,
        poll_expires: Option<u32>,
        idempotency_key: Option<String>,
    },
    Edit {
        status_id: String,
        text: Option<String>,
        file: Option<String>,
        cw: Option<String>,
    },
    Delete {
        status_id: String,
    },
    Boost {
        status_id: String,
        undo: bool,
    },
    Fav {
        status_id: String,
        undo: bool,
    },
    Bookmark {
        status_id: String,
        undo: bool,
    },
    AccountAction {
        op: RelationOp,
        target: String,
    },
    Notifications {
        since_id: Option<String>,
        limit: usize,
    },
    Stream {
        topic: StreamTopic,
        max_events: usize,
        timeout_secs: u32,
    },
    MediaGet {
        target: String,
        dest_path: String,
    },
    Search {
        query: String,
        limit: usize,
    },
}

/// Parsed HTTPS endpoint (`host`, optional literal IPv4 `address`, `port`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    pub instance_base: String,
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
}

pub fn parse_ipv4(text: &str) -> Option<u32> {
    let mut octets = [0u8; 4];
    let mut parts = text.split('.');
    for slot in &mut octets {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(octets))
}

pub fn parse_instance_endpoint(raw: &str) -> Result<ServerEndpoint, &'static str> {
    let base = normalize_instance_base(raw).map_err(|e| e.as_str())?;
    let host_port = base.strip_prefix("https://").ok_or("expected https:// instance")?;
    let (host_str, port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        let port_num: u16 = p.parse().map_err(|_| "invalid instance TCP port")?;
        if port_num == 0 {
            return Err("instance TCP port cannot be 0");
        }
        (h, port_num)
    } else {
        (host_port, 443)
    };
    if host_str.is_empty() || host_str.len() > 253 {
        return Err("invalid instance hostname");
    }
    Ok(ServerEndpoint {
        instance_base: base.clone(),
        host: String::from(host_str),
        address: parse_ipv4(host_str),
        port,
    })
}

pub fn parse_hex_32(hex: &str) -> Result<[u8; 32], &'static str> {
    let h = hex.trim();
    if h.len() != 64 {
        return Err("SPKI pin must be 64 hex digits (SHA-256)");
    }
    let mut out = [0u8; 32];
    let bytes = h.as_bytes();
    for i in 0..32 {
        let hi = hex_val(bytes[i * 2]).ok_or("SPKI pin contains non-hex character")?;
        let lo = hex_val(bytes[i * 2 + 1]).ok_or("SPKI pin contains non-hex character")?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn hex_encode_32(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn validate_account_alias(name: &str) -> Result<String, &'static str> {
    let s = name.trim();
    if s.is_empty() || s.len() > 32 {
        return Err("account alias must be 1..=32 ASCII characters");
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("account alias may contain only [A-Za-z0-9_-]");
    }
    Ok(String::from(s))
}

/// Non-secret account configuration persisted in `SLOT_OWN` (`account-<alias>.cfg`).
/// OAuth `access_token` and `client_secret` live strictly in `keystore` (`SLOT_SECRETS`, `000-NET-0045`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountConfig {
    pub alias: String,
    pub instance_base: String,
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
    pub pin: Option<[u8; 32]>,
    pub client_id: String,
    pub acct: String,
    pub display_name: String,
    pub max_characters: usize,
}

impl AccountConfig {
    pub fn encode(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("alias={}\n", self.alias));
        out.push_str(&format!("instance_base={}\n", self.instance_base));
        out.push_str(&format!("host={}\n", self.host));
        out.push_str(&format!("port={}\n", self.port));
        if let Some(pin) = &self.pin {
            out.push_str(&format!("pin={}\n", hex_encode_32(pin)));
        }
        if !self.client_id.is_empty() {
            out.push_str(&format!("client_id={}\n", self.client_id));
        }
        out.push_str(&format!("acct={}\n", self.acct));
        out.push_str(&format!("display_name={}\n", self.display_name));
        out.push_str(&format!("max_characters={}\n", self.max_characters));
        out
    }

    pub fn decode(raw: &str) -> Result<Self, &'static str> {
        let mut alias = String::from("default");
        let mut instance_base = String::new();
        let mut host = String::new();
        let mut port: u16 = 443;
        let mut pin = None;
        let mut client_id = String::new();
        let mut acct = String::new();
        let mut display_name = String::new();
        let mut max_characters = DEFAULT_MAX_CHARS;

        for line in raw.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let Some((k, v)) = l.split_once('=') else {
                continue;
            };
            match k.trim() {
                "alias" => alias = validate_account_alias(v)?,
                "instance_base" => instance_base = String::from(v.trim()),
                "host" => host = String::from(v.trim()),
                "port" => port = v.trim().parse().map_err(|_| "corrupt port in account config")?,
                "pin" => pin = Some(parse_hex_32(v)?),
                "client_id" => client_id = String::from(v.trim()),
                "acct" => acct = mastodon::sanitize_inline_field(v, false),
                "display_name" => display_name = mastodon::sanitize_inline_field(v, false),
                "max_characters" => {
                    max_characters = v
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .filter(|&n| n > 0)
                        .unwrap_or(DEFAULT_MAX_CHARS);
                }
                _ => {}
            }
        }
        if instance_base.is_empty() || host.is_empty() {
            return Err("incomplete Mastodon account configuration; run `mast login <https://instance>`");
        }
        Ok(Self {
            alias,
            instance_base,
            host: host.clone(),
            address: parse_ipv4(&host),
            port,
            pin,
            client_id,
            acct,
            display_name,
            max_characters,
        })
    }
}

/// Pending OAuth PKCE client registration metadata persisted in `SLOT_OWN` between `--prepare-pkce` and `--code-file`.
/// (`client_secret` + `code_verifier` are stored in `keystore`!).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPkce {
    pub instance_base: String,
    pub client_id: String,
    pub authorize_url: String,
    pub pin: Option<[u8; 32]>,
}

impl PendingPkce {
    pub fn encode(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("instance_base={}\n", self.instance_base));
        out.push_str(&format!("client_id={}\n", self.client_id));
        out.push_str(&format!("authorize_url={}\n", self.authorize_url));
        if let Some(p) = &self.pin {
            out.push_str(&format!("pin={}\n", hex_encode_32(p)));
        }
        out
    }

    pub fn decode(raw: &str) -> Result<Self, &'static str> {
        let mut instance_base = String::new();
        let mut client_id = String::new();
        let mut authorize_url = String::new();
        let mut pin = None;
        for line in raw.lines() {
            let Some((k, v)) = line.trim().split_once('=') else {
                continue;
            };
            match k.trim() {
                "instance_base" => instance_base = String::from(v.trim()),
                "client_id" => client_id = String::from(v.trim()),
                "authorize_url" => authorize_url = String::from(v.trim()),
                "pin" => pin = Some(parse_hex_32(v)?),
                _ => {}
            }
        }
        if instance_base.is_empty() || client_id.is_empty() {
            return Err("no pending PKCE flow found");
        }
        Ok(Self {
            instance_base,
            client_id,
            authorize_url,
            pin,
        })
    }
}

/// Persisted `Link` header pagination cursors (`feed\tmax_id\tmin_id`) in `SLOT_OWN`.
pub fn encode_cursors(entries: &[(String, Option<String>, Option<String>)]) -> String {
    let mut out = String::new();
    for (feed, max_id, min_id) in entries {
        out.push_str(feed);
        out.push('\t');
        if let Some(m) = max_id {
            out.push_str(m);
        }
        out.push('\t');
        if let Some(m) = min_id {
            out.push_str(m);
        }
        out.push('\n');
    }
    out
}

pub fn decode_cursors(raw: &str) -> Vec<(String, Option<String>, Option<String>)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split('\t');
        let Some(feed) = parts.next().filter(|s| !s.is_empty()) else {
            continue;
        };
        let max_id = parts
            .next()
            .filter(|s| is_valid_cursor_id(s))
            .map(String::from);
        let min_id = parts
            .next()
            .filter(|s| is_valid_cursor_id(s))
            .map(String::from);
        out.push((String::from(feed), max_id, min_id));
    }
    out
}

// ============================================================================
// Shell-like Tokenizer & CLI Argument Parser
// ============================================================================

pub fn split_shell_words(raw: &str) -> Result<Vec<String>, &'static str> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut token_started = false;

    for ch in raw.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            token_started = true;
            continue;
        }
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                cur.push(ch);
            }
            continue;
        }
        if in_double {
            match ch {
                '"' => in_double = false,
                '\\' => escaped = true,
                _ => cur.push(ch),
            }
            continue;
        }
        match ch {
            '\\' => {
                escaped = true;
                token_started = true;
            }
            '\'' => {
                in_single = true;
                token_started = true;
            }
            '"' => {
                in_double = true;
                token_started = true;
            }
            c if c.is_whitespace() => {
                if token_started {
                    words.push(core::mem::take(&mut cur));
                    token_started = false;
                }
            }
            c => {
                cur.push(c);
                token_started = true;
            }
        }
    }
    if in_single || in_double || escaped {
        return Err("unterminated quote or escape in command line");
    }
    if token_started {
        words.push(cur);
    }
    Ok(words)
}

/// Parses `mast` command-line arguments (excluding program name).
pub fn parse_args(raw: &str) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let words = split_shell_words(raw).map_err(|e| (EXIT_NO_ANSWER, e))?;
    // Strictly refuse raw OAuth secrets on argv anywhere (`MC-10.3`, `MC-11.9`).
    for w in &words {
        if w == "--token"
            || w.starts_with("--token=")
            || w == "--access-token"
            || w.starts_with("--access-token=")
            || w == "--client-secret"
            || w.starts_with("--client-secret=")
        {
            return Err((
                EXIT_REFUSED,
                "refusing raw OAuth token on command line (MC-10.3); use `mast login` PKCE or `--token-file <path>`",
            ));
        }
    }

    let mut idx = 0usize;
    let mut account: Option<String> = None;
    while idx < words.len() {
        match words[idx].as_str() {
            "--account" | "-a" => {
                idx += 1;
                let Some(val) = words.get(idx) else {
                    return Err((EXIT_NO_ANSWER, "--account requires an alias"));
                };
                account = Some(validate_account_alias(val).map_err(|e| (EXIT_NO_ANSWER, e))?);
                idx += 1;
            }
            "--help" | "-h" | "help" => return Ok((account, Command::Help)),
            _ => break,
        }
    }

    if idx >= words.len() {
        return Ok((account, Command::Tui));
    }

    let sub = words[idx].as_str();
    let rest = &words[idx + 1..];

    match sub {
        "tui" => {
            if !rest.is_empty() {
                return Err((EXIT_NO_ANSWER, "`mast tui` takes no extra positional arguments"));
            }
            Ok((account, Command::Tui))
        }
        "login" | "setup" => parse_login(account, rest),
        "logout" => {
            if !rest.is_empty() {
                return Err((EXIT_NO_ANSWER, "`mast logout` takes no arguments"));
            }
            Ok((account, Command::Logout))
        }
        "me" | "whoami" => {
            if !rest.is_empty() {
                return Err((EXIT_NO_ANSWER, "`mast me` takes no arguments"));
            }
            Ok((account, Command::Me))
        }
        "timeline" | "tl" => parse_timeline(account, rest),
        "thread" | "context" => {
            if rest.len() != 1 || !is_valid_cursor_id(&rest[0]) {
                return Err((EXIT_NO_ANSWER, "usage: mast thread <status_id>"));
            }
            Ok((
                account,
                Command::Thread {
                    status_id: rest[0].clone(),
                },
            ))
        }
        "post" | "toot" => parse_post(account, rest),
        "edit" => parse_edit(account, rest),
        "delete" | "rm" => {
            if rest.len() != 1 || !is_valid_cursor_id(&rest[0]) {
                return Err((EXIT_NO_ANSWER, "usage: mast delete <status_id>"));
            }
            Ok((
                account,
                Command::Delete {
                    status_id: rest[0].clone(),
                },
            ))
        }
        "boost" | "reblog" => parse_toggle_status(account, rest, "boost", |status_id, undo| {
            Command::Boost { status_id, undo }
        }),
        "unboost" | "unreblog" => parse_toggle_status(account, rest, "unboost", |status_id, _| {
            Command::Boost {
                status_id,
                undo: true,
            }
        }),
        "fav" | "favourite" | "favorite" => parse_toggle_status(account, rest, "fav", |status_id, undo| {
            Command::Fav { status_id, undo }
        }),
        "unfav" | "unfavourite" => parse_toggle_status(account, rest, "unfav", |status_id, _| {
            Command::Fav {
                status_id,
                undo: true,
            }
        }),
        "bookmark" => parse_toggle_status(account, rest, "bookmark", |status_id, undo| {
            Command::Bookmark { status_id, undo }
        }),
        "unbookmark" => parse_toggle_status(account, rest, "unbookmark", |status_id, _| {
            Command::Bookmark {
                status_id,
                undo: true,
            }
        }),
        "follow" => parse_relation(account, rest, RelationOp::Follow),
        "unfollow" => parse_relation(account, rest, RelationOp::Unfollow),
        "mute" => parse_relation(account, rest, RelationOp::Mute),
        "block" => parse_relation(account, rest, RelationOp::Block),
        "notifications" | "notifs" => parse_notifications(account, rest),
        "stream" => parse_stream(account, rest),
        "media-get" | "download" => {
            if rest.len() != 2 || rest[0].trim().is_empty() || rest[1].trim().is_empty() {
                return Err((
                    EXIT_NO_ANSWER,
                    "usage: mast media-get <status_id_or_https_url> <dest_path>",
                ));
            }
            Ok((
                account,
                Command::MediaGet {
                    target: rest[0].clone(),
                    dest_path: rest[1].clone(),
                },
            ))
        }
        "search" => parse_search(account, rest),
        _ => Err((EXIT_NO_ANSWER, "unknown subcommand (run `mast --help`)")),
    }
}

fn parse_login(
    account: Option<String>,
    args: &[String],
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let mut instance: Option<String> = None;
    let mut token_file: Option<String> = None;
    let mut code_file: Option<String> = None;
    let mut prepare_pkce = false;
    let mut pin: Option<[u8; 32]> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--token-file" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--token-file requires a file path"));
                };
                token_file = Some(p.clone());
            }
            "--code-file" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--code-file requires a file path"));
                };
                code_file = Some(p.clone());
            }
            "--code" => {
                return Err((
                    EXIT_REFUSED,
                    "refusing raw OAuth code on command line (MC-10.3); paste without echo or pass --code-file <path>",
                ));
            }
            "--prepare-pkce" => prepare_pkce = true,
            "--pin" => {
                i += 1;
                let Some(h) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--pin requires 64-char SHA-256 hex"));
                };
                pin = Some(parse_hex_32(h).map_err(|e| (EXIT_NO_ANSWER, e))?);
            }
            s if s.starts_with('-') => {
                return Err((EXIT_NO_ANSWER, "unknown flag for `mast login`"));
            }
            s => {
                if instance.is_some() {
                    return Err((EXIT_NO_ANSWER, "unexpected extra argument for `mast login`"));
                }
                let _ = parse_instance_endpoint(s).map_err(|e| {
                    let code = if s.starts_with("http://") {
                        EXIT_REFUSED
                    } else {
                        EXIT_NO_ANSWER
                    };
                    (code, e)
                })?;
                instance = Some(String::from(s));
            }
        }
        i += 1;
    }
    let Some(inst) = instance else {
        return Err((
            EXIT_NO_ANSWER,
            "usage: mast login <https://instance> [--prepare-pkce | --code-file <path> | --token-file <path>] [--pin <hex>]",
        ));
    };
    if token_file.is_some() && (code_file.is_some() || prepare_pkce) {
        return Err((
            EXIT_NO_ANSWER,
            "--token-file cannot be combined with --prepare-pkce or --code-file",
        ));
    }
    Ok((
        account,
        Command::Login {
            instance: inst,
            token_file,
            code_file,
            prepare_pkce,
            pin,
        },
    ))
}

fn parse_timeline(
    account: Option<String>,
    args: &[String],
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let mut feed = TimelineFeed::Home;
    let mut feed_set = false;
    let mut limit = 20usize;
    let mut max_id = None;
    let mut min_id = None;
    let mut next_page = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--limit" | "-n" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) else {
                    return Err((EXIT_NO_ANSWER, "--limit requires an integer 1..=40"));
                };
                limit = v.clamp(1, 40);
            }
            "--max-id" => {
                i += 1;
                let Some(v) = args.get(i).filter(|s| is_valid_cursor_id(s)) else {
                    return Err((EXIT_NO_ANSWER, "--max-id requires a valid cursor ID"));
                };
                max_id = Some(v.clone());
            }
            "--min-id" => {
                i += 1;
                let Some(v) = args.get(i).filter(|s| is_valid_cursor_id(s)) else {
                    return Err((EXIT_NO_ANSWER, "--min-id requires a valid cursor ID"));
                };
                min_id = Some(v.clone());
            }
            "--next" => next_page = true,
            s if s.starts_with('-') => {
                return Err((EXIT_NO_ANSWER, "unknown flag for `mast timeline`"));
            }
            s => {
                if feed_set {
                    return Err((EXIT_NO_ANSWER, "only one timeline feed name may be given"));
                }
                feed = TimelineFeed::parse(s).map_err(|e| (EXIT_NO_ANSWER, e.as_str()))?;
                feed_set = true;
            }
        }
        i += 1;
    }
    Ok((
        account,
        Command::Timeline {
            feed,
            limit,
            max_id,
            min_id,
            next_page,
        },
    ))
}

fn parse_post(
    account: Option<String>,
    args: &[String],
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let mut text: Option<String> = None;
    let mut file: Option<String> = None;
    let mut cw: Option<String> = None;
    let mut visibility = Visibility::Public;
    let mut lang: Option<String> = None;
    let mut reply_to: Option<String> = None;
    let mut media: Vec<(String, Option<String>)> = Vec::new();
    let mut poll_options: Vec<String> = Vec::new();
    let mut poll_expires: Option<u32> = None;
    let mut idempotency_key: Option<String> = None;
    let mut i = 0usize;

    while i < args.len() {
        match args[i].as_str() {
            "--file" | "-f" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--file requires a file path"));
                };
                file = Some(p.clone());
            }
            "--cw" | "--spoiler" => {
                i += 1;
                let Some(s) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--cw requires Content Warning text"));
                };
                cw = Some(s.clone());
            }
            "--visibility" | "-v" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| Visibility::parse(s)) else {
                    return Err((
                        EXIT_NO_ANSWER,
                        "--visibility must be public, unlisted, private, or direct",
                    ));
                };
                visibility = v;
            }
            "--lang" => {
                i += 1;
                let Some(l) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--lang requires an ISO 639 tag"));
                };
                lang = Some(l.clone());
            }
            "--reply" | "--in-reply-to" => {
                i += 1;
                let Some(r) = args.get(i).filter(|s| is_valid_cursor_id(s)) else {
                    return Err((EXIT_NO_ANSWER, "--reply requires a valid status ID"));
                };
                reply_to = Some(r.clone());
            }
            "--media" => {
                i += 1;
                let Some(path) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--media requires a file path"));
                };
                let mut alt = None;
                if i + 2 < args.len() && args[i + 1] == "--alt" {
                    alt = Some(args[i + 2].clone());
                    i += 2;
                }
                media.push((path.clone(), alt));
            }
            "--alt" => {
                i += 1;
                let Some(alt_text) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--alt requires alt text after --media"));
                };
                let Some(last) = media.last_mut() else {
                    return Err((EXIT_NO_ANSWER, "--alt must follow --media <path>"));
                };
                last.1 = Some(alt_text.clone());
            }
            "--poll-option" => {
                i += 1;
                let Some(opt) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--poll-option requires choice text"));
                };
                poll_options.push(opt.clone());
            }
            "--poll-expires" => {
                i += 1;
                let Some(secs) = args.get(i).and_then(|s| s.parse::<u32>().ok()) else {
                    return Err((EXIT_NO_ANSWER, "--poll-expires requires seconds"));
                };
                poll_expires = Some(secs);
            }
            "--idempotency-key" => {
                i += 1;
                let Some(k) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--idempotency-key requires a value"));
                };
                let _ = mastodon::validate_idempotency_key(k).map_err(|e| (EXIT_NO_ANSWER, e.as_str()))?;
                idempotency_key = Some(String::from(k.trim()));
            }
            "-" => {
                if text.is_some() {
                    return Err((EXIT_NO_ANSWER, "unexpected extra positional text argument"));
                }
                text = Some(String::from("-"));
            }
            s if s.starts_with('-') => {
                return Err((EXIT_NO_ANSWER, "unknown flag for `mast post`"));
            }
            s => {
                if text.is_some() {
                    return Err((EXIT_NO_ANSWER, "unexpected extra positional text argument"));
                }
                text = Some(String::from(s));
            }
        }
        i += 1;
    }

    if text.is_none() && file.is_none() && media.is_empty() && poll_options.is_empty() {
        return Err((
            EXIT_NO_ANSWER,
            "usage: mast post <text|-> | --file <path> [--cw ...] [--visibility ...] [--media <path> --alt <text>]",
        ));
    }
    Ok((
        account,
        Command::Post {
            text,
            file,
            cw,
            visibility,
            lang,
            reply_to,
            media,
            poll_options,
            poll_expires,
            idempotency_key,
        },
    ))
}

fn parse_edit(
    account: Option<String>,
    args: &[String],
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let mut status_id: Option<String> = None;
    let mut text: Option<String> = None;
    let mut file: Option<String> = None;
    let mut cw: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--file" | "-f" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--file requires a file path"));
                };
                file = Some(p.clone());
            }
            "--cw" | "--spoiler" => {
                i += 1;
                let Some(s) = args.get(i) else {
                    return Err((EXIT_NO_ANSWER, "--cw requires Content Warning text"));
                };
                cw = Some(s.clone());
            }
            s if s.starts_with('-') && s != "-" => {
                return Err((EXIT_NO_ANSWER, "unknown flag for `mast edit`"));
            }
            s => {
                if status_id.is_none() {
                    if !is_valid_cursor_id(s) {
                        return Err((EXIT_NO_ANSWER, "invalid status_id for `mast edit`"));
                    }
                    status_id = Some(String::from(s));
                } else if text.is_none() {
                    text = Some(String::from(s));
                } else {
                    return Err((EXIT_NO_ANSWER, "unexpected extra argument for `mast edit`"));
                }
            }
        }
        i += 1;
    }
    let Some(sid) = status_id else {
        return Err((EXIT_NO_ANSWER, "usage: mast edit <status_id> <text> [--cw <spoiler>]"));
    };
    if text.is_none() && file.is_none() {
        return Err((EXIT_NO_ANSWER, "`mast edit` requires replacement text or --file <path>"));
    }
    Ok((
        account,
        Command::Edit {
            status_id: sid,
            text,
            file,
            cw,
        },
    ))
}

fn parse_toggle_status<F>(
    account: Option<String>,
    args: &[String],
    _name: &'static str,
    build: F,
) -> Result<(Option<String>, Command), (i32, &'static str)>
where
    F: FnOnce(String, bool) -> Command,
{
    let mut undo = false;
    let mut id: Option<String> = None;
    for a in args {
        if a == "--undo" {
            undo = true;
        } else if id.is_none() && is_valid_cursor_id(a) {
            id = Some(a.clone());
        } else {
            return Err((EXIT_NO_ANSWER, "expected [--undo] <status_id>"));
        }
    }
    let Some(sid) = id else {
        return Err((EXIT_NO_ANSWER, "missing <status_id>"));
    };
    Ok((account, build(sid, undo)))
}

fn parse_relation(
    account: Option<String>,
    args: &[String],
    op: RelationOp,
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    if args.len() != 1 || args[0].trim().is_empty() {
        return Err((EXIT_NO_ANSWER, "expected <account_id_or_@user@host>"));
    }
    Ok((
        account,
        Command::AccountAction {
            op,
            target: String::from(args[0].trim()),
        },
    ))
}

fn parse_notifications(
    account: Option<String>,
    args: &[String],
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let mut since_id = None;
    let mut limit = 20usize;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--since" | "--since-id" => {
                i += 1;
                let Some(s) = args.get(i).filter(|v| is_valid_cursor_id(v)) else {
                    return Err((EXIT_NO_ANSWER, "--since requires a valid notification ID"));
                };
                since_id = Some(s.clone());
            }
            "--limit" | "-n" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) else {
                    return Err((EXIT_NO_ANSWER, "--limit requires an integer"));
                };
                limit = v.clamp(1, 40);
            }
            _ => return Err((EXIT_NO_ANSWER, "unknown flag for `mast notifications`")),
        }
        i += 1;
    }
    Ok((account, Command::Notifications { since_id, limit }))
}

fn parse_stream(
    account: Option<String>,
    args: &[String],
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let mut topic = StreamTopic::User;
    let mut topic_set = false;
    let mut max_events = 1usize;
    let mut timeout_secs = 20u32;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--max-events" | "-n" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) else {
                    return Err((EXIT_NO_ANSWER, "--max-events requires an integer"));
                };
                max_events = v.max(1);
            }
            "--timeout" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<u32>().ok()) else {
                    return Err((EXIT_NO_ANSWER, "--timeout requires seconds"));
                };
                timeout_secs = v.clamp(1, 300);
            }
            s if s.starts_with('-') => {
                return Err((EXIT_NO_ANSWER, "unknown flag for `mast stream`"));
            }
            s => {
                if topic_set {
                    return Err((EXIT_NO_ANSWER, "only one stream topic may be given"));
                }
                topic = StreamTopic::parse(s).map_err(|e| (EXIT_NO_ANSWER, e.as_str()))?;
                topic_set = true;
            }
        }
        i += 1;
    }
    Ok((
        account,
        Command::Stream {
            topic,
            max_events,
            timeout_secs,
        },
    ))
}

fn parse_search(
    account: Option<String>,
    args: &[String],
) -> Result<(Option<String>, Command), (i32, &'static str)> {
    let mut query: Option<String> = None;
    let mut limit = 10usize;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--limit" | "-n" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) else {
                    return Err((EXIT_NO_ANSWER, "--limit requires an integer"));
                };
                limit = v.clamp(1, 40);
            }
            s if s.starts_with('-') => {
                return Err((EXIT_NO_ANSWER, "unknown flag for `mast search`"));
            }
            s => {
                if let Some(q) = &mut query {
                    q.push(' ');
                    q.push_str(s);
                } else {
                    query = Some(String::from(s));
                }
            }
        }
        i += 1;
    }
    let Some(q) = query.filter(|s| !s.trim().is_empty()) else {
        return Err((EXIT_NO_ANSWER, "usage: mast search <query> [--limit <n>]"));
    };
    Ok((account, Command::Search { query: q, limit }))
}

// ============================================================================
// Plain-text CLI Output Formatters
// ============================================================================

pub fn format_status_cli(st: &Status) -> String {
    let mut out = String::new();
    if st.reblog.is_some() {
        out.push_str(&format!("  [boosted by {}]\n", st.account.header_label()));
    }
    let target = st.display_target();
    let edited = if target.edited_at.is_some() { " (edited)" } else { "" };
    out.push_str(&format!(
        "[{}] {} · {}{} [{}]\n",
        target.id,
        target.account.header_label(),
        target.short_timestamp(),
        edited,
        target.visibility.short_badge(),
    ));
    if !target.spoiler_text.is_empty() {
        out.push_str(&format!("  CW: {}\n", target.spoiler_text));
    }
    for line in target.content_text.lines() {
        out.push_str("  ");
        out.push_str(line);
        out.push('\n');
    }
    for media in &target.media_attachments {
        out.push_str("  ");
        out.push_str(&media.placeholder());
        if let Some(u) = media.download_url() {
            out.push_str(&format!(" ({u})"));
        }
        out.push('\n');
    }
    if let Some(poll) = &target.poll {
        for pl in poll.format_lines() {
            out.push_str(&pl);
            out.push('\n');
        }
    }
    let b_mark = if target.reblogged { "*" } else { "" };
    let f_mark = if target.favourited { "*" } else { "" };
    let k_mark = if target.bookmarked { " [bookmarked]" } else { "" };
    out.push_str(&format!(
        "  replies:{} boosts:{}{} favs:{}{}{}\n",
        target.replies_count,
        target.reblogs_count,
        b_mark,
        target.favourites_count,
        f_mark,
        k_mark
    ));
    out
}

pub fn format_thread_cli(focal: &Status, ctx: &StatusContext) -> String {
    let mut out = String::new();
    for anc in &ctx.ancestors {
        out.push_str(&format_status_cli(anc));
    }
    out.push_str("=== FOCAL POST ===\n");
    out.push_str(&format_status_cli(focal));
    if !ctx.descendants.is_empty() {
        out.push_str("=== REPLIES ===\n");
        for desc in &ctx.descendants {
            out.push_str(&format_status_cli(desc));
        }
    }
    out
}

pub fn format_notification_cli(n: &Notification) -> String {
    let mult = if n.notifications_count > 1 {
        format!(" (+{} more)", n.notifications_count - 1)
    } else {
        String::new()
    };
    let mut out = format!(
        "[{}] {} · {}{} ({})\n",
        n.id,
        n.kind,
        n.account.header_label(),
        mult,
        mastodon::short_iso_timestamp(&n.created_at),
    );
    if let Some(st) = &n.status {
        let preview = if !st.spoiler_text.is_empty() {
            format!("CW: {}", st.spoiler_text)
        } else {
            String::from(st.content_text.lines().next().unwrap_or(""))
        };
        if !preview.is_empty() {
            out.push_str(&format!("  > [{}] {preview}\n", st.id));
        }
    }
    out
}

pub fn format_search_cli(res: &SearchResults) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Search results: {} accounts, {} hashtags, {} statuses\n",
        res.accounts.len(),
        res.hashtags.len(),
        res.statuses.len()
    ));
    for a in &res.accounts {
        out.push_str(&format!(
            "  account [{}] {} (followers:{})\n",
            a.id,
            a.header_label(),
            a.followers_count
        ));
    }
    for tag in &res.hashtags {
        out.push_str(&format!("  hashtag #{tag}\n"));
    }
    for st in &res.statuses {
        out.push_str(&format_status_cli(st));
    }
    out
}
