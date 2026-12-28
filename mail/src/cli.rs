//! Pure `no_std` command-line parser, account configuration codec, SPKI pin decoder, and save-path validator for
//! MIND Core's `mail` console client (`261-COM-0005`; `issues/261-mail-client.md`).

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

pub const DEFAULT_IMAP_PORT: u16 = 993;
pub const DEFAULT_SMTP_PORT: u16 = 465;

pub const STAGE1_DISCLAIMER: &str =
    "Stage 1 notice (MC-12.3): mail connects over implicit TLS 1.3 (IMAP 993, submission 465) without OpenPGP/S/MIME \
     end-to-end encryption; untrusted IMAP responses, MIME parts, and HTML bodies are parsed out-of-process in an \
     isolated parse --session helper (STAT CAPS=1, MC-11.11) after credentials are wiped in memory.";

pub const USAGE: &str = "\
mail — MIND Core electronic mail client over implicit-TLS IMAP4rev2 and RFC 6409 submission (261-COM-0005, 261-COM-0011).
Stage 1 notice (MC-12.3): mail connects over implicit TLS 1.3 (IMAP 993, submission 465) without OpenPGP/S/MIME
end-to-end encryption; untrusted IMAP responses, MIME parts, and HTML bodies are parsed out-of-process in an
isolated parse --session helper (STAT CAPS=1, MC-11.11) after credentials are wiped in memory.

Usage:
  mail [--account <name>]                      open full-screen interactive mutt-manner TUI in wm
  mail [--account <name>] setup <email> --imap <host[:port]> --smtp <host[:port]>
       [--user <login>] [--name <display>] [--auth plain|xoauth2|oauthbearer]
       [--password-file <path> | --token-file <path>] [--sent-folder <name>]
       [--imap-pin <spki-sha256>] [--smtp-pin <spki-sha256>]
  mail [--account <name>] folders
  mail [--account <name>] check [--folder <name>]
  mail [--account <name>] list [--folder <name>] [--limit <n>] [--search <text>]
  mail [--account <name>] read <uid> [--folder <name>] [--peek] [--save-attachments <dir>]
  mail [--account <name>] move <uid> <dest-folder> [--folder <name>]
  mail [--account <name>] flag <uid> <seen|unseen|flagged|unflagged> [--folder <name>]
  mail [--account <name>] send --to <addr> [--cc <addr>] [--bcc <addr>] --subject <subj>
       [<text|->] [--body-file <path>] [--attach <path>] [--no-sent]

Secrets (MC-10.3, MC-11.9): passwords and OAuth2 tokens are NEVER accepted on the command line; supply
--password-file/--token-file or type the secret interactively with no echo into keystore (SLOT_SECRETS).
Exit statuses: 0 ok, 2 usage/validation, 3 local config/keystore/file state, 4 network policy denied (MC-11.6),
5 TLS certificate or pin refused, 6 network/protocol error, 7 IMAP/SMTP server refusal.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliAuth {
    Plain,
    XOAuth2,
    OAuthBearer,
}

impl CliAuth {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "plain" | "password" => Ok(Self::Plain),
            "xoauth2" => Ok(Self::XOAuth2),
            "oauthbearer" | "bearer" => Ok(Self::OAuthBearer),
            other => Err(format!(
                "unsupported --auth '{other}': expected plain, xoauth2 or oauthbearer"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::XOAuth2 => "xoauth2",
            Self::OAuthBearer => "oauthbearer",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountConfig {
    pub account: String,
    pub email: String,
    pub display_name: String,
    pub login: String,
    pub auth: CliAuth,
    pub imap_host: String,
    pub imap_address: Option<u32>,
    pub imap_port: u16,
    pub imap_pin: Option<[u8; 32]>,
    pub smtp_host: String,
    pub smtp_address: Option<u32>,
    pub smtp_port: u16,
    pub smtp_pin: Option<[u8; 32]>,
    pub sent_folder: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagChange {
    Seen(bool),
    Flagged(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Tui,
    Setup {
        email: String,
        display_name: String,
        login: Option<String>,
        auth: CliAuth,
        imap: ServerEndpoint,
        smtp: ServerEndpoint,
        secret_file: Option<String>,
        sent_folder: String,
        imap_pin: Option<[u8; 32]>,
        smtp_pin: Option<[u8; 32]>,
    },
    Folders,
    Check {
        folder: String,
    },
    List {
        folder: String,
        limit: usize,
        search: Option<String>,
    },
    Read {
        uid: u32,
        folder: String,
        peek: bool,
        save_attachments: Option<String>,
    },
    Move {
        uid: u32,
        folder: String,
        dest_folder: String,
    },
    Flag {
        uid: u32,
        folder: String,
        change: FlagChange,
    },
    Send {
        to: Vec<String>,
        cc: Vec<String>,
        bcc: Vec<String>,
        subject: String,
        body: Option<String>,
        body_file: Option<String>,
        attachments: Vec<String>,
        save_sent: bool,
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

pub fn parse_endpoint(raw: &str, default_port: u16, label: &str) -> Result<ServerEndpoint, String> {
    let s = raw.trim();
    if s.starts_with("imap://") || s.starts_with("smtp://") || s.starts_with("http://") {
        return Err(format!(
            "{label}: plain unencrypted '{s}' is refused; mail uses implicit TLS 1.3 only"
        ));
    }
    let stripped = s
        .strip_prefix("imaps://")
        .or_else(|| s.strip_prefix("smtps://"))
        .or_else(|| s.strip_prefix("tls://"))
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s);
    let authority = stripped.trim_end_matches('/');
    if authority.contains('/') {
        return Err(format!("{label}: unexpected path in endpoint '{raw}'"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let port = p
                .parse::<u16>()
                .ok()
                .filter(|&n| n != 0)
                .ok_or_else(|| format!("{label}: invalid TCP port in '{raw}'"))?;
            (h, port)
        }
        None => (authority, default_port),
    };
    if host.is_empty()
        || host.len() > 253
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
    {
        return Err(format!("{label}: invalid hostname '{host}'"));
    }
    Ok(ServerEndpoint {
        host: String::from(host),
        address: parse_ipv4(host),
        port,
    })
}

pub fn validate_account_label(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 28
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(String::from(
            "account name must be 1..=28 ASCII [A-Za-z0-9._-] characters",
        ));
    }
    Ok(())
}

pub fn default_account_from_email(email: &str) -> String {
    let local = email.split('@').next().unwrap_or("default");
    let mut out = String::new();
    for b in local.bytes() {
        if out.len() >= 24 {
            break;
        }
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') {
            out.push(b as char);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        String::from("default")
    } else {
        out
    }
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

/// Validates that an attachment save directory stays inside `ram:` or `data/` without `..` traversal.
pub fn validate_save_dir(dir: &str) -> Result<String, String> {
    let d = dir.trim();
    if d.is_empty() || d.bytes().any(|b| b < 0x20 || b == 0x7F || b == b'\\') {
        return Err(String::from("invalid attachment directory path"));
    }
    let allowed = d == "ram:" || d.starts_with("ram:") || d == "data" || d.starts_with("data/");
    if !allowed {
        return Err(String::from(
            "--save-attachments directory must be on 'ram:' or under 'data/'",
        ));
    }
    let after_vol = d.strip_prefix("ram:").unwrap_or(d);
    if after_vol.split('/').any(|seg| seg == "..") {
        return Err(String::from("directory path cannot contain '..'"));
    }
    Ok(String::from(d))
}

/// Validates a full file path inside `ram:` or `data/` without `..` traversal.
pub fn validate_save_file(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.is_empty() || p.ends_with('/') || p == "ram:" || p.bytes().any(|b| b < 0x20 || b == 0x7F || b == b'\\') {
        return Err(String::from("save path must name a file on 'ram:' or under 'data/'"));
    }
    if !(p.starts_with("ram:") || p.starts_with("data/")) {
        return Err(String::from("save path must be on 'ram:' or under 'data/'"));
    }
    let rel = p.strip_prefix("ram:").unwrap_or(p);
    if rel.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return Err(String::from("save path cannot contain '..' or empty segments"));
    }
    Ok(String::from(p))
}

/// Splits a raw command-line string into shell-quoted words (`'...'` and `"..."` with `\n`, `\"`, `\\` escapes).
pub fn split(raw: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();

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

/// Parses split arguments into `(account_override, Command)`.
pub fn parse_args(words: &[String]) -> Result<(Option<String>, Command), String> {
    if words.is_empty() {
        return Ok((None, Command::Tui));
    }
    let mut account: Option<String> = None;
    let mut rest: Vec<&str> = Vec::with_capacity(words.len());
    let mut i = 0usize;
    while i < words.len() {
        let w = words[i].as_str();
        if w == "--password"
            || w.starts_with("--password=")
            || w == "--token"
            || w.starts_with("--token=")
        {
            return Err(String::from(
                "refusing secret on command line (MC-10.3, MC-11.9): use --password-file <path>, --token-file <path>, or interactive no-echo prompt",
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

    match rest[0] {
        "setup" | "account" => parse_setup(&rest[1..]).map(|c| (account, c)),
        "folders" => {
            if rest.len() > 1 {
                return Err(String::from("folders takes no positional arguments"));
            }
            Ok((account, Command::Folders))
        }
        "check" => {
            let mut folder = String::from("INBOX");
            let mut j = 1usize;
            while j < rest.len() {
                match rest[j] {
                    "--folder" | "-f" => {
                        folder = String::from(*rest.get(j + 1).ok_or("--folder requires a mailbox name")?);
                        j += 2;
                    }
                    other => return Err(format!("unknown check option '{other}'")),
                }
            }
            Ok((account, Command::Check { folder }))
        }
        "list" => {
            let mut folder = String::from("INBOX");
            let mut limit = 25usize;
            let mut search = None;
            let mut j = 1usize;
            while j < rest.len() {
                match rest[j] {
                    "--folder" | "-f" => {
                        folder = String::from(*rest.get(j + 1).ok_or("--folder requires a mailbox name")?);
                        j += 2;
                    }
                    "--limit" | "-n" => {
                        let s = *rest.get(j + 1).ok_or("--limit requires a positive count")?;
                        limit = s
                            .parse::<usize>()
                            .ok()
                            .filter(|&n| (1..=500).contains(&n))
                            .ok_or("--limit must be 1..=500")?;
                        j += 2;
                    }
                    "--search" | "-s" => {
                        search = Some(String::from(*rest.get(j + 1).ok_or("--search requires query text")?));
                        j += 2;
                    }
                    other => return Err(format!("unknown list option '{other}'")),
                }
            }
            Ok((
                account,
                Command::List {
                    folder,
                    limit,
                    search,
                },
            ))
        }
        "read" => {
            let uid_s = *rest.get(1).ok_or("read requires <uid>")?;
            let uid = uid_s
                .parse::<u32>()
                .ok()
                .filter(|&u| u > 0)
                .ok_or("UID must be a positive integer")?;
            let mut folder = String::from("INBOX");
            let mut peek = false;
            let mut save_attachments = None;
            let mut j = 2usize;
            while j < rest.len() {
                match rest[j] {
                    "--folder" | "-f" => {
                        folder = String::from(*rest.get(j + 1).ok_or("--folder requires a mailbox name")?);
                        j += 2;
                    }
                    "--peek" => {
                        peek = true;
                        j += 1;
                    }
                    "--save-attachments" => {
                        let d = *rest
                            .get(j + 1)
                            .ok_or("--save-attachments requires a directory (ram: or data/...)")?;
                        save_attachments = Some(validate_save_dir(d)?);
                        j += 2;
                    }
                    other => return Err(format!("unknown read option '{other}'")),
                }
            }
            Ok((
                account,
                Command::Read {
                    uid,
                    folder,
                    peek,
                    save_attachments,
                },
            ))
        }
        "move" => {
            let uid_s = *rest.get(1).ok_or("move requires <uid> <dest-folder>")?;
            let uid = uid_s
                .parse::<u32>()
                .ok()
                .filter(|&u| u > 0)
                .ok_or("UID must be a positive integer")?;
            let dest_folder = String::from(*rest.get(2).ok_or("move requires <dest-folder>")?);
            let mut folder = String::from("INBOX");
            let mut j = 3usize;
            while j < rest.len() {
                match rest[j] {
                    "--folder" | "-f" => {
                        folder = String::from(*rest.get(j + 1).ok_or("--folder requires a mailbox name")?);
                        j += 2;
                    }
                    other => return Err(format!("unknown move option '{other}'")),
                }
            }
            Ok((
                account,
                Command::Move {
                    uid,
                    folder,
                    dest_folder,
                },
            ))
        }
        "flag" => {
            let uid_s = *rest.get(1).ok_or("flag requires <uid> <seen|unseen|flagged|unflagged>")?;
            let uid = uid_s
                .parse::<u32>()
                .ok()
                .filter(|&u| u > 0)
                .ok_or("UID must be a positive integer")?;
            let kind_s = *rest.get(2).ok_or("flag requires <seen|unseen|flagged|unflagged>")?;
            let change = match kind_s {
                "seen" | "read" => FlagChange::Seen(true),
                "unseen" | "unread" => FlagChange::Seen(false),
                "flagged" | "star" => FlagChange::Flagged(true),
                "unflagged" | "unstar" => FlagChange::Flagged(false),
                other => return Err(format!("unknown flag '{other}': expected seen, unseen, flagged or unflagged")),
            };
            let mut folder = String::from("INBOX");
            let mut j = 3usize;
            while j < rest.len() {
                match rest[j] {
                    "--folder" | "-f" => {
                        folder = String::from(*rest.get(j + 1).ok_or("--folder requires a mailbox name")?);
                        j += 2;
                    }
                    other => return Err(format!("unknown flag option '{other}'")),
                }
            }
            Ok((account, Command::Flag { uid, folder, change }))
        }
        "send" => parse_send(&rest[1..]).map(|c| (account, c)),
        other => Err(format!("unknown mail command '{other}' (run 'mail --help')")),
    }
}

fn parse_setup(args: &[&str]) -> Result<Command, String> {
    let email = String::from(*args.first().ok_or("setup requires <email>")?);
    if !email.contains('@') || email.bytes().any(|b| b <= 0x20 || b >= 0x7F) {
        return Err(format!("invalid email address '{email}'"));
    }
    let mut imap_opt = None;
    let mut smtp_opt = None;
    let mut login = None;
    let mut display_name = String::new();
    let mut auth = CliAuth::Plain;
    let mut secret_file = None;
    let mut sent_folder = String::from("Sent");
    let mut imap_pin = None;
    let mut smtp_pin = None;

    let mut j = 1usize;
    while j < args.len() {
        match args[j] {
            "--imap" => {
                let v = *args.get(j + 1).ok_or("--imap requires <host[:port]>")?;
                imap_opt = Some(parse_endpoint(v, DEFAULT_IMAP_PORT, "--imap")?);
                j += 2;
            }
            "--smtp" => {
                let v = *args.get(j + 1).ok_or("--smtp requires <host[:port]>")?;
                smtp_opt = Some(parse_endpoint(v, DEFAULT_SMTP_PORT, "--smtp")?);
                j += 2;
            }
            "--user" => {
                login = Some(String::from(*args.get(j + 1).ok_or("--user requires a login name")?));
                j += 2;
            }
            "--name" => {
                display_name = String::from(*args.get(j + 1).ok_or("--name requires a display name")?);
                j += 2;
            }
            "--auth" => {
                auth = CliAuth::parse(args.get(j + 1).ok_or("--auth requires plain|xoauth2|oauthbearer")?)?;
                j += 2;
            }
            "--password-file" => {
                secret_file = Some(String::from(*args.get(j + 1).ok_or("--password-file requires <path>")?));
                j += 2;
            }
            "--token-file" => {
                secret_file = Some(String::from(*args.get(j + 1).ok_or("--token-file requires <path>")?));
                if auth == CliAuth::Plain {
                    auth = CliAuth::XOAuth2;
                }
                j += 2;
            }
            "--sent-folder" => {
                sent_folder = String::from(*args.get(j + 1).ok_or("--sent-folder requires <name>")?);
                j += 2;
            }
            "--pin" => {
                let p = parse_hex_32(args.get(j + 1).ok_or("--pin requires 64 hex digits")?)?;
                imap_pin = Some(p);
                smtp_pin = Some(p);
                j += 2;
            }
            "--imap-pin" => {
                imap_pin = Some(parse_hex_32(args.get(j + 1).ok_or("--imap-pin requires 64 hex digits")?)?);
                j += 2;
            }
            "--smtp-pin" => {
                smtp_pin = Some(parse_hex_32(args.get(j + 1).ok_or("--smtp-pin requires 64 hex digits")?)?);
                j += 2;
            }
            other => return Err(format!("unknown setup option '{other}'")),
        }
    }

    let imap = imap_opt.ok_or("setup requires --imap <host[:port]>")?;
    let smtp = smtp_opt.ok_or("setup requires --smtp <host[:port]>")?;
    Ok(Command::Setup {
        email,
        display_name,
        login,
        auth,
        imap,
        smtp,
        secret_file,
        sent_folder,
        imap_pin,
        smtp_pin,
    })
}

fn parse_send(args: &[&str]) -> Result<Command, String> {
    let mut to = Vec::new();
    let mut cc = Vec::new();
    let mut bcc = Vec::new();
    let mut subject = None;
    let mut body = None;
    let mut body_file = None;
    let mut attachments = Vec::new();
    let mut save_sent = true;

    let mut j = 0usize;
    while j < args.len() {
        match args[j] {
            "--to" | "-t" => {
                to.push(String::from(*args.get(j + 1).ok_or("--to requires <addr>")?));
                j += 2;
            }
            "--cc" => {
                cc.push(String::from(*args.get(j + 1).ok_or("--cc requires <addr>")?));
                j += 2;
            }
            "--bcc" => {
                bcc.push(String::from(*args.get(j + 1).ok_or("--bcc requires <addr>")?));
                j += 2;
            }
            "--subject" | "-s" => {
                subject = Some(String::from(*args.get(j + 1).ok_or("--subject requires <text>")?));
                j += 2;
            }
            "--body-file" => {
                body_file = Some(String::from(*args.get(j + 1).ok_or("--body-file requires <path>")?));
                j += 2;
            }
            "--attach" => {
                attachments.push(String::from(*args.get(j + 1).ok_or("--attach requires <path>")?));
                j += 2;
            }
            "--no-sent" => {
                save_sent = false;
                j += 1;
            }
            val if !val.starts_with('-') || val == "-" => {
                if body.is_some() {
                    return Err(format!("unexpected extra positional argument '{val}'"));
                }
                body = Some(String::from(val));
                j += 1;
            }
            other => return Err(format!("unknown send option '{other}'")),
        }
    }

    if to.is_empty() && cc.is_empty() && bcc.is_empty() {
        return Err(String::from("send requires at least one --to, --cc or --bcc recipient"));
    }
    if body.is_some() && body_file.is_some() {
        return Err(String::from("give either positional body/<-> or --body-file, not both"));
    }
    if body.is_none() && body_file.is_none() {
        return Err(String::from("send requires message body (<text>, '-', or --body-file <path>)"));
    }
    Ok(Command::Send {
        to,
        cc,
        bcc,
        subject: subject.unwrap_or_default(),
        body,
        body_file,
        attachments,
        save_sent,
    })
}

pub fn encode_account_config(cfg: &AccountConfig) -> String {
    let mut out = String::new();
    out.push_str(&format!("account={}\n", cfg.account));
    out.push_str(&format!("email={}\n", cfg.email));
    out.push_str(&format!("display_name={}\n", cfg.display_name));
    out.push_str(&format!("login={}\n", cfg.login));
    out.push_str(&format!("auth={}\n", cfg.auth.as_str()));
    out.push_str(&format!("imap_host={}\n", cfg.imap_host));
    out.push_str(&format!("imap_port={}\n", cfg.imap_port));
    if let Some(pin) = &cfg.imap_pin {
        out.push_str(&format!("imap_pin={}\n", hex_encode(pin)));
    }
    out.push_str(&format!("smtp_host={}\n", cfg.smtp_host));
    out.push_str(&format!("smtp_port={}\n", cfg.smtp_port));
    if let Some(pin) = &cfg.smtp_pin {
        out.push_str(&format!("smtp_pin={}\n", hex_encode(pin)));
    }
    out.push_str(&format!("sent_folder={}\n", cfg.sent_folder));
    out
}

pub fn decode_account_config(text: &str) -> Result<AccountConfig, String> {
    let mut account = None;
    let mut email = None;
    let mut display_name = String::new();
    let mut login = None;
    let mut auth = CliAuth::Plain;
    let mut imap_host = None;
    let mut imap_port = DEFAULT_IMAP_PORT;
    let mut imap_pin = None;
    let mut smtp_host = None;
    let mut smtp_port = DEFAULT_SMTP_PORT;
    let mut smtp_pin = None;
    let mut sent_folder = String::from("Sent");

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
            "email" => email = Some(String::from(v.trim())),
            "display_name" => display_name = String::from(v.trim()),
            "login" => login = Some(String::from(v.trim())),
            "auth" => auth = CliAuth::parse(v.trim())?,
            "imap_host" => imap_host = Some(String::from(v.trim())),
            "imap_port" => {
                imap_port = v
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p != 0)
                    .ok_or("corrupt imap_port in account config")?;
            }
            "imap_pin" => imap_pin = Some(parse_hex_32(v.trim())?),
            "smtp_host" => smtp_host = Some(String::from(v.trim())),
            "smtp_port" => {
                smtp_port = v
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|&p| p != 0)
                    .ok_or("corrupt smtp_port in account config")?;
            }
            "smtp_pin" => smtp_pin = Some(parse_hex_32(v.trim())?),
            "sent_folder" => sent_folder = String::from(v.trim()),
            _ => {}
        }
    }

    let account = account.ok_or("missing account in config")?;
    validate_account_label(&account)?;
    let email = email.ok_or("missing email in config")?;
    let login = login.unwrap_or_else(|| email.clone());
    let imap_host = imap_host.ok_or("missing imap_host in config")?;
    let smtp_host = smtp_host.ok_or("missing smtp_host in config")?;
    Ok(AccountConfig {
        account,
        email,
        display_name,
        login,
        auth,
        imap_address: parse_ipv4(&imap_host),
        imap_host,
        imap_port,
        imap_pin,
        smtp_address: parse_ipv4(&smtp_host),
        smtp_host,
        smtp_port,
        smtp_pin,
        sent_folder,
    })
}
