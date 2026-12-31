//! Pure `no_std` command-line, configuration, E2EE peer-trust / room-keyring codecs, checkpoint state schema,
//! and display logic for `msg` (`950-COM-0003`, `950-COM-0009`, `950-COM-0014`; tested on the host by `tests/msg_host.rs`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const OK: i32 = 0;
pub const EXIT_USAGE: i32 = 2; // invalid options, non-HTTPS server, or message > 4096 bytes
pub const EXIT_STATE: i32 = 3; // missing own directory, keystore secret, invite file, or fenced/released checkpoint (MC-6.12)
pub const EXIT_DENIED: i32 = 4; // host/port not granted by network policy (MC-11.6)
pub const EXIT_CERT: i32 = 5; // TLS server certificate, SPKI pin, E2EE signature, or safety-number verification refused
pub const EXIT_NET: i32 = 6; // DNS, TCP, TLS transport or parse failure
pub const EXIT_TIMEOUT: i32 = 7; // wait or request timed out
pub const EXIT_SERVER: i32 = 8; // server protocol refusal (auth, invite, limit, not found, version MC-12.4)

pub const USAGE: &str = "msg — MIND Core micro-messenger client (mmp/2 E2EE over TLS 1.3, 950-COM-0003, 950-COM-0009, 950-COM-0014, 950-COM-0016, 950-COM-0019)
NOTE: mmp/2 uses X25519 + ChaCha20-Poly1305 end-to-end encryption over TLS 1.3 (msgd stores only opaque ciphertext
messages and E2EE file blobs <= 256 KiB / 262144 bytes; filenames, MIME types and file keys travel inside E2EE message
ciphertexts; verify peer keys out-of-band via `msg safety` / `msg verify`; server sees routing metadata, MC-12.3).
Superseded mmp/1 is refused explicitly by name (MC-12.4).

usage: msg [--account NAME] [COMMAND]
  (no command)  open full-screen interactive TUI in wm (`/send <path>` attaches, `d` saves into own downloads/)
  --gui [--size WxH]  open graphical pixel-window UI in wm (pointer clicks, bubbles, E2EE badges, attachment cards)
  register <server> <name> --invite-file <path> [--pin <spki-sha256>]
  send <to|#room> (<text|-> | --text-file <path>) [--client-id <id>]
  send-file <to|#room> <path> [--caption <text>] [--client-id <id>]
  save-file <peer|#room> <seq> <dest_path>
  read [<peer|#room>] [--follow] [--before <seq>] [--limit <n>] [--max-events <n>] [--timeout <sec>] [--no-mark]
  safety <peer>
  verify <peer> <60-digit-safety-number>
  contacts
  add <name>
  rooms
  rooms create <room> [<member>...]
  rooms update <room> [<member>...]
  checkpoint [show | hold <ms>]
  wait [--peer <peer|#room>] [--timeout <sec>]

Exit statuses: 0 ok, 2 usage/bounds (>4096 B text, >262144 B / 256 KiB file, or not https),
  3 local state/file/keystore/checkpoint fenced (MC-6.12), 4 network policy denied (MC-11.6),
  5 certificate/pin/E2EE safety-number/blob AEAD refused, 6 connection/transport,
  7 timeout, 8 server refusal (auth, invite, rate/session limit, unsupported version MC-12.4).";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerEndpoint {
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountConfig {
    pub account: String,
    pub host: String,
    pub address: Option<u32>,
    pub port: u16,
    pub pin: Option<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Tui,
    Gui {
        size: Option<(usize, usize)>,
    },
    Register {
        server: ServerEndpoint,
        account: String,
        invite_file: String,
        pin: Option<[u8; 32]>,
    },
    Send {
        to: String,
        text: Option<String>,
        text_file: Option<String>,
        client_id: Option<String>,
    },
    SendFile {
        to: String,
        path: String,
        caption: Option<String>,
        client_id: Option<String>,
    },
    SaveFile {
        peer: String,
        seq: u64,
        dest_path: String,
    },
    Read {
        peer: Option<String>,
        follow: bool,
        before: Option<u64>,
        limit: Option<usize>,
        max_events: Option<usize>,
        timeout_s: Option<u64>,
        no_mark: bool,
    },
    Safety {
        peer: String,
    },
    Verify {
        peer: String,
        safety_number: String,
    },
    Contacts,
    Add {
        contact: String,
    },
    Rooms,
    RoomCreate {
        room: String,
        members: Vec<String>,
    },
    Checkpoint {
        hold_ms: Option<u64>,
    },
    Wait {
        peer: Option<String>,
        timeout_s: Option<u64>,
    },
}

pub fn validate_save_dest(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 240 {
        return Err(String::from("destination path must be 1..=240 bytes"));
    }
    if trimmed.contains('\\') || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err(String::from("destination path contains forbidden control or backslash characters"));
    }
    let rel = if let Some(r) = trimmed.strip_prefix("ram:") {
        let r = r.trim_start_matches('/');
        if r.is_empty() {
            return Ok(String::from("ram:"));
        }
        if r.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
            return Err(String::from("invalid ram: destination path"));
        }
        return Ok(format!("ram:{r}"));
    } else if let Some(r) = trimmed.strip_prefix("own:") {
        let r = r.trim_start_matches('/');
        if r.is_empty() {
            return Ok(String::from("own:"));
        }
        if r.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
            return Err(String::from("invalid own: destination path"));
        }
        return Ok(format!("own:{r}"));
    } else {
        trimmed
    };
    if rel.starts_with('/') || rel.contains(':') || rel.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return Err(String::from(
            "destination path must be under ram:<file>, data/<file>, or own:<file> without '..'",
        ));
    }
    if !rel.starts_with("data/") && !rel.starts_with("downloads/") {
        return Err(String::from(
            "destination path must start with ram:, data/, own:, or downloads/",
        ));
    }
    Ok(String::from(rel))
}

/// Formats a byte count (`1..=262_144` bytes) cleanly for CLI and TUI attachment badges (`512 B`, `2.0 KiB`).
pub fn format_file_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        let tenths = (bytes * 10 + 512) / 1024;
        format!("{}.{} KiB", tenths / 10, tenths % 10)
    }
}

/// Splits a command line into words, preserving single- and double-quoted strings.
pub fn split(line: &str) -> Result<Vec<String>, &'static str> {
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
            if chars.peek().is_some_and(|c| !c.is_whitespace()) {
                return Err("quoted argument must be followed by whitespace");
            }
        } else if first == '"' {
            chars.next();
            loop {
                match chars.next() {
                    None => return Err("unclosed double quote"),
                    Some('"') => break,
                    Some('\\') => match chars.next() {
                        Some(c @ ('"' | '\\')) => word.push(c),
                        Some('n') => word.push('\n'),
                        Some('t') => word.push('\t'),
                        Some(c) => {
                            word.push('\\');
                            word.push(c);
                        }
                        None => return Err("unclosed escape in double quote"),
                    },
                    Some(c) => word.push(c),
                }
            }
            if chars.peek().is_some_and(|c| !c.is_whitespace()) {
                return Err("quoted argument must be followed by whitespace");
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

pub fn ipv4(text: &str) -> Option<u32> {
    let mut octets = [0u8; 4];
    let mut parts = text.split('.');
    for slot in octets.iter_mut() {
        let p = parts.next()?;
        if p.is_empty() || (p.len() > 1 && p.starts_with('0')) {
            return None;
        }
        *slot = p.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(octets))
}

pub fn ipv4_text(addr: u32) -> String {
    let b = addr.to_be_bytes();
    format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(D[(b >> 4) as usize] as char);
        s.push(D[(b & 15) as usize] as char);
    }
    s
}

pub fn hex_fixed<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = text.get(i * 2..i * 2 + 2)?;
        if !pair.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return None;
        }
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

pub fn hex32(text: &str) -> Option<[u8; 32]> {
    hex_fixed::<32>(text)
}

pub fn hex64(text: &str) -> Option<[u8; 64]> {
    hex_fixed::<64>(text)
}

/// Parses `https://host[:port][/]` or `host[:port]` (refuses `http://` plain HTTP).
pub fn parse_server(raw: &str) -> Result<ServerEndpoint, String> {
    if raw.starts_with("http://") {
        return Err(String::from("plain http:// is refused: mmp/2 requires TLS 1.3 (https://)"));
    }
    let stripped = raw.strip_prefix("https://").unwrap_or(raw);
    let authority = stripped.trim_end_matches('/');
    if authority.contains('/') || authority.is_empty() {
        return Err(format!("invalid server '{raw}': expected https://host[:port]"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let port = p
                .parse::<u16>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| format!("invalid port '{p}' in '{raw}'"))?;
            (h, port)
        }
        None => (authority, 443u16),
    };
    if host.is_empty()
        || host.len() > 253
        || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return Err(format!("invalid server host '{host}'"));
    }
    Ok(ServerEndpoint {
        host: String::from(host),
        address: ipv4(host),
        port,
    })
}

pub const GUI_DEFAULT_SIZE: (usize, usize) = (704, 432);
pub const GUI_MIN_SIZE: (usize, usize) = (200, 200);
pub const GUI_MAX_SIZE: (usize, usize) = (1920, 1200);

pub fn parse_gui_size(raw: &str) -> Result<(usize, usize), String> {
    let Some((w_raw, h_raw)) = raw.split_once('x').or_else(|| raw.split_once('X')) else {
        return Err(format!("invalid window size '{raw}': expected WxH (e.g. 704x432)"));
    };
    let w: usize = w_raw
        .parse()
        .map_err(|_| format!("invalid window width '{w_raw}' in '{raw}'"))?;
    let h: usize = h_raw
        .parse()
        .map_err(|_| format!("invalid window height '{h_raw}' in '{raw}'"))?;
    if !(GUI_MIN_SIZE.0..=GUI_MAX_SIZE.0).contains(&w)
        || !(GUI_MIN_SIZE.1..=GUI_MAX_SIZE.1).contains(&h)
        || w * h > GUI_MAX_SIZE.0 * GUI_MAX_SIZE.1
    {
        return Err(format!(
            "window size {w}x{h} out of bounds ({}..={} x {}..={})",
            GUI_MIN_SIZE.0, GUI_MAX_SIZE.0, GUI_MIN_SIZE.1, GUI_MAX_SIZE.1
        ));
    }
    Ok((w, h))
}

pub fn parse_args(words: &[String]) -> Result<(Option<String>, Command), String> {
    if words.iter().any(|w| w == "--help" || w == "-h") {
        return Ok((None, Command::Help));
    }
    let mut account_override: Option<String> = None;
    let mut gui_flag = false;
    let mut gui_size: Option<(usize, usize)> = None;
    let mut tui_flag = false;
    let mut rest: Vec<String> = Vec::with_capacity(words.len());
    let mut i = 0;
    while i < words.len() {
        if words[i] == "--account" || words[i] == "-a" {
            let Some(val) = words.get(i + 1) else {
                return Err(String::from("--account requires an account name"));
            };
            account_override = Some(val.clone());
            i += 2;
        } else if words[i] == "--gui" || words[i] == "--pixels" {
            gui_flag = true;
            i += 1;
        } else if words[i] == "--tui" {
            tui_flag = true;
            i += 1;
        } else if words[i] == "--size" || words[i] == "-z" {
            let Some(val) = words.get(i + 1) else {
                return Err(String::from("--size requires WxH (e.g. 704x432)"));
            };
            gui_size = Some(parse_gui_size(val)?);
            i += 2;
        } else {
            rest.push(words[i].clone());
            i += 1;
        }
    }
    if gui_flag && tui_flag {
        return Err(String::from("--gui and --tui cannot be combined"));
    }
    if gui_size.is_some() && !gui_flag && rest.first().map(String::as_str) != Some("gui") {
        return Err(String::from("--size / -z is valid only with --gui"));
    }
    if gui_flag {
        if !rest.is_empty() {
            return Err(String::from("usage: msg [--account NAME] --gui [--size WxH]"));
        }
        return Ok((account_override, Command::Gui { size: gui_size }));
    }
    let Some(cmd) = rest.first().map(String::as_str) else {
        return Ok((account_override, Command::Tui));
    };
    if tui_flag {
        return Err(String::from("--tui cannot be combined with a subcommand"));
    }
    match cmd {
        "help" => Ok((account_override, Command::Help)),
        "gui" => {
            if rest.len() != 1 {
                return Err(String::from("usage: msg [--account NAME] --gui [--size WxH]"));
            }
            Ok((account_override, Command::Gui { size: gui_size }))
        }
        "register" => {
            let mut pos = Vec::new();
            let mut invite_file = None;
            let mut pin = None;
            let mut j = 1;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--invite-file" => {
                        let v = rest.get(j + 1).ok_or("--invite-file requires a path")?;
                        invite_file = Some(v.clone());
                        j += 2;
                    }
                    "--pin" => {
                        let v = rest.get(j + 1).ok_or("--pin requires 64 lower-case hex digits")?;
                        pin = Some(hex32(v).ok_or("--pin must be 64 lower-case hex digits (SPKI SHA-256)")?);
                        j += 2;
                    }
                    flag if flag.starts_with('-') => {
                        return Err(format!("unknown register option '{flag}'"));
                    }
                    word => {
                        pos.push(String::from(word));
                        j += 1;
                    }
                }
            }
            let [server_raw, account] = pos.as_slice() else {
                return Err(String::from(
                    "usage: msg register <server> <name> --invite-file <path> [--pin <spki-sha256>]",
                ));
            };
            let invite_file = invite_file.ok_or("register requires --invite-file <path>")?;
            let server = parse_server(server_raw)?;
            Ok((
                account_override,
                Command::Register {
                    server,
                    account: account.clone(),
                    invite_file,
                    pin,
                },
            ))
        }
        "send" => {
            let mut pos = Vec::new();
            let mut client_id = None;
            let mut text_file = None;
            let mut j = 1;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--client-id" => {
                        let v = rest.get(j + 1).ok_or("--client-id requires a value")?;
                        client_id = Some(v.clone());
                        j += 2;
                    }
                    "--text-file" => {
                        let v = rest.get(j + 1).ok_or("--text-file requires a path")?;
                        text_file = Some(v.clone());
                        j += 2;
                    }
                    flag if flag.starts_with("--") => {
                        return Err(format!("unknown send option '{flag}'"));
                    }
                    word => {
                        pos.push(String::from(word));
                        j += 1;
                    }
                }
            }
            let (to, text) = match (pos.as_slice(), text_file.is_some()) {
                ([to], true) => (to.clone(), None),
                ([to, text], false) => (to.clone(), Some(text.clone())),
                _ => {
                    return Err(String::from(
                        "usage: msg send <to|#room> (<text|-> | --text-file <path>) [--client-id <id>]",
                    ))
                }
            };
            Ok((
                account_override,
                Command::Send {
                    to,
                    text,
                    text_file,
                    client_id,
                },
            ))
        }
        "send-file" => {
            let mut pos = Vec::new();
            let mut caption = None;
            let mut client_id = None;
            let mut j = 1;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--caption" => {
                        let v = rest.get(j + 1).ok_or("--caption requires text")?;
                        caption = Some(v.clone());
                        j += 2;
                    }
                    "--client-id" => {
                        let v = rest.get(j + 1).ok_or("--client-id requires a value")?;
                        client_id = Some(v.clone());
                        j += 2;
                    }
                    flag if flag.starts_with('-') => {
                        return Err(format!("unknown send-file option '{flag}'"));
                    }
                    word => {
                        pos.push(String::from(word));
                        j += 1;
                    }
                }
            }
            let [to, path] = pos.as_slice() else {
                return Err(String::from(
                    "usage: msg send-file <to|#room> <path> [--caption <text>] [--client-id <id>]",
                ));
            };
            Ok((
                account_override,
                Command::SendFile {
                    to: to.clone(),
                    path: path.clone(),
                    caption,
                    client_id,
                },
            ))
        }
        "save-file" => {
            let [_, peer, seq_raw, dest_raw] = rest.as_slice() else {
                return Err(String::from(
                    "usage: msg save-file <peer|#room> <seq> <dest_path>",
                ));
            };
            let seq = seq_raw
                .parse::<u64>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| String::from("<seq> must be a positive message sequence number"))?;
            let dest_path = validate_save_dest(dest_raw)?;
            Ok((
                account_override,
                Command::SaveFile {
                    peer: peer.clone(),
                    seq,
                    dest_path,
                },
            ))
        }
        "read" => {
            let mut peer = None;
            let mut follow = false;
            let mut before = None;
            let mut limit = None;
            let mut max_events = None;
            let mut timeout_s = None;
            let mut no_mark = false;
            let mut j = 1;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--follow" | "-f" => {
                        follow = true;
                        j += 1;
                    }
                    "--no-mark" => {
                        no_mark = true;
                        j += 1;
                    }
                    "--before" => {
                        let v = rest.get(j + 1).ok_or("--before requires a sequence number")?;
                        before = Some(v.parse::<u64>().map_err(|_| "--before must be a positive integer")?);
                        j += 2;
                    }
                    "--limit" => {
                        let v = rest.get(j + 1).ok_or("--limit requires a count")?;
                        limit = Some(v.parse::<usize>().map_err(|_| "--limit must be an integer")?);
                        j += 2;
                    }
                    "--max-events" => {
                        let v = rest.get(j + 1).ok_or("--max-events requires a count")?;
                        max_events = Some(v.parse::<usize>().map_err(|_| "--max-events must be an integer")?);
                        j += 2;
                    }
                    "--timeout" => {
                        let v = rest.get(j + 1).ok_or("--timeout requires seconds")?;
                        timeout_s = Some(v.parse::<u64>().map_err(|_| "--timeout must be seconds")?);
                        j += 2;
                    }
                    flag if flag.starts_with('-') => {
                        return Err(format!("unknown read option '{flag}'"));
                    }
                    word => {
                        if peer.is_some() {
                            return Err(String::from("read takes at most one <peer|#room>"));
                        }
                        peer = Some(String::from(word));
                        j += 1;
                    }
                }
            }
            Ok((
                account_override,
                Command::Read {
                    peer,
                    follow,
                    before,
                    limit,
                    max_events,
                    timeout_s,
                    no_mark,
                },
            ))
        }
        "safety" => {
            let [_, peer] = rest.as_slice() else {
                return Err(String::from("usage: msg safety <peer>"));
            };
            Ok((account_override, Command::Safety { peer: peer.clone() }))
        }
        "verify" => {
            if rest.len() < 3 {
                return Err(String::from("usage: msg verify <peer> <60-digit-safety-number>"));
            }
            let peer = rest[1].clone();
            let joined = rest[2..].join("-");
            Ok((
                account_override,
                Command::Verify {
                    peer,
                    safety_number: joined,
                },
            ))
        }
        "contacts" => {
            if rest.len() != 1 {
                return Err(String::from("usage: msg contacts"));
            }
            Ok((account_override, Command::Contacts))
        }
        "add" => {
            let [_, contact] = rest.as_slice() else {
                return Err(String::from("usage: msg add <name>"));
            };
            Ok((account_override, Command::Add { contact: contact.clone() }))
        }
        "rooms" => {
            if rest.len() == 1 {
                Ok((account_override, Command::Rooms))
            } else if matches!(rest.get(1).map(String::as_str), Some("create" | "update")) {
                let sub = rest[1].as_str();
                let Some(room) = rest.get(2) else {
                    return Err(format!("usage: msg rooms {sub} <room> [<member>...]"));
                };
                let room_clean = room.strip_prefix('#').unwrap_or(room);
                let members = rest[3..].to_vec();
                Ok((
                    account_override,
                    Command::RoomCreate {
                        room: String::from(room_clean),
                        members,
                    },
                ))
            } else {
                Err(String::from(
                    "usage: msg rooms | msg rooms create <room> [<member>...] | msg rooms update <room> [<member>...]",
                ))
            }
        }
        "room-create" | "room-update" => {
            let Some(room) = rest.get(1) else {
                return Err(format!("usage: msg {cmd} <room> [<member>...]"));
            };
            let room_clean = room.strip_prefix('#').unwrap_or(room);
            let members = rest[2..].to_vec();
            Ok((
                account_override,
                Command::RoomCreate {
                    room: String::from(room_clean),
                    members,
                },
            ))
        }
        "checkpoint" => match rest.len() {
            1 => Ok((account_override, Command::Checkpoint { hold_ms: None })),
            2 if rest[1] == "show" => Ok((account_override, Command::Checkpoint { hold_ms: None })),
            3 if rest[1] == "hold" => {
                let ms = rest[2]
                    .parse::<u64>()
                    .map_err(|_| String::from("checkpoint hold requires milliseconds"))?;
                Ok((account_override, Command::Checkpoint { hold_ms: Some(ms) }))
            }
            _ => Err(String::from("usage: msg checkpoint [show | hold <ms>]")),
        },
        "wait" => {
            let mut peer = None;
            let mut timeout_s = None;
            let mut j = 1;
            while j < rest.len() {
                match rest[j].as_str() {
                    "--peer" => {
                        let v = rest.get(j + 1).ok_or("--peer requires <peer|#room>")?;
                        peer = Some(v.clone());
                        j += 2;
                    }
                    "--timeout" => {
                        let v = rest.get(j + 1).ok_or("--timeout requires seconds")?;
                        timeout_s = Some(v.parse::<u64>().map_err(|_| "--timeout must be seconds")?);
                        j += 2;
                    }
                    flag if flag.starts_with('-') => {
                        return Err(format!("unknown wait option '{flag}'"));
                    }
                    word => {
                        if peer.is_some() {
                            return Err(String::from("wait takes at most one peer"));
                        }
                        peer = Some(String::from(word));
                        j += 1;
                    }
                }
            }
            Ok((account_override, Command::Wait { peer, timeout_s }))
        }
        other => Err(format!("unknown command '{other}'\n{USAGE}")),
    }
}

pub fn encode_account_config(c: &AccountConfig) -> String {
    let addr = c.address.map(ipv4_text).unwrap_or_else(|| String::from("dns"));
    let mut out = format!(
        "# msg account config (950-COM-0003, 950-COM-0014)\naccount {}\nserver {} {} {}\n",
        c.account, c.host, addr, c.port
    );
    if let Some(pin) = &c.pin {
        out.push_str(&format!("pin {}\n", hex_encode(pin)));
    }
    out
}

pub fn decode_account_config(text: &str) -> Result<AccountConfig, String> {
    let mut account = None;
    let mut server = None;
    let mut pin = None;
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["account", name] => account = Some(String::from(*name)),
            ["server", host, addr_word, port_word] => {
                let address = if *addr_word == "dns" {
                    None
                } else {
                    Some(ipv4(addr_word).ok_or_else(|| format!("config line {}: invalid IPv4", idx + 1))?)
                };
                let port: u16 = port_word
                    .parse()
                    .ok()
                    .filter(|&p| p > 0)
                    .ok_or_else(|| format!("config line {}: invalid port", idx + 1))?;
                server = Some((String::from(*host), address, port));
            }
            ["pin", hex_word] => {
                pin = Some(hex32(hex_word).ok_or_else(|| format!("config line {}: invalid 64-hex pin", idx + 1))?);
            }
            _ => return Err(format!("config line {}: unexpected directive", idx + 1)),
        }
    }
    let account = account.ok_or("account config missing 'account'")?;
    let (host, address, port) = server.ok_or("account config missing 'server'")?;
    Ok(AccountConfig {
        account,
        host,
        address,
        port,
        pin,
    })
}

// ============================================================================
// Peer E2EE Trust Table, Safety-Number Badges & Checkpoint Schema 1
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerKeyState {
    Tofu,
    Verified,
    KeyChanged,
}

impl PeerKeyState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tofu => "UNVERIFIED (TOFU)",
            Self::Verified => "VERIFIED",
            Self::KeyChanged => "KEY CHANGED!",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerTrustEntry {
    pub account: String,
    pub public_key: [u8; 32],
    pub x25519_public: [u8; 32],
    pub x25519_sig: [u8; 64],
    pub verified: bool,
    pub key_changed: bool,
}

pub fn encode_peer_trust(entries: &[PeerTrustEntry]) -> String {
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| a.account.cmp(&b.account));
    let mut out = String::from("# msg mmp/2 peer key trust table (950-COM-0014)\n");
    for e in &sorted {
        let state = if e.key_changed {
            "changed"
        } else if e.verified {
            "verified"
        } else {
            "tofu"
        };
        out.push_str(&format!(
            "peer {} {} {} {} {}\n",
            e.account,
            hex_encode(&e.public_key),
            hex_encode(&e.x25519_public),
            hex_encode(&e.x25519_sig),
            state
        ));
    }
    out
}

pub fn decode_peer_trust(text: &str) -> Vec<PeerTrustEntry> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let ["peer", account, ed_hex, x_hex, sig_hex, state] = words.as_slice() else {
            continue;
        };
        let (Some(public_key), Some(x25519_public), Some(x25519_sig)) =
            (hex32(ed_hex), hex32(x_hex), hex64(sig_hex))
        else {
            continue;
        };
        let (verified, key_changed) = match *state {
            "verified" => (true, false),
            "changed" => (false, true),
            _ => (false, false),
        };
        if let Some(existing) = out.iter_mut().find(|e: &&mut PeerTrustEntry| e.account == *account) {
            existing.public_key = public_key;
            existing.x25519_public = x25519_public;
            existing.x25519_sig = x25519_sig;
            existing.verified = verified;
            existing.key_changed = key_changed;
        } else {
            out.push(PeerTrustEntry {
                account: String::from(*account),
                public_key,
                x25519_public,
                x25519_sig,
                verified,
                key_changed,
            });
        }
    }
    out
}

/// Records an observed (already signature-verified) peer key bundle and detects any key substitution or rotation.
/// Returns `(PeerKeyState, changed_table_on_disk)`.
pub fn observe_peer_keys(
    entries: &mut Vec<PeerTrustEntry>,
    account: &str,
    public_key: &[u8; 32],
    x25519_public: &[u8; 32],
    x25519_sig: &[u8; 64],
) -> (PeerKeyState, bool) {
    if let Some(existing) = entries.iter_mut().find(|e| e.account == account) {
        if &existing.public_key == public_key && &existing.x25519_public == x25519_public {
            let state = if existing.key_changed {
                PeerKeyState::KeyChanged
            } else if existing.verified {
                PeerKeyState::Verified
            } else {
                PeerKeyState::Tofu
            };
            return (state, false);
        }
        existing.public_key = *public_key;
        existing.x25519_public = *x25519_public;
        existing.x25519_sig = *x25519_sig;
        existing.verified = false;
        existing.key_changed = true;
        return (PeerKeyState::KeyChanged, true);
    }
    entries.push(PeerTrustEntry {
        account: String::from(account),
        public_key: *public_key,
        x25519_public: *x25519_public,
        x25519_sig: *x25519_sig,
        verified: false,
        key_changed: false,
    });
    (PeerKeyState::Tofu, true)
}

pub fn mark_peer_verified(entries: &mut [PeerTrustEntry], account: &str) -> bool {
    if let Some(e) = entries.iter_mut().find(|e| e.account == account) {
        let dirty = !e.verified || e.key_changed;
        e.verified = true;
        e.key_changed = false;
        dirty
    } else {
        false
    }
}

/// Computes the TUI top-bar E2EE badge (`TLS 1.3 | E2EE`, `TLS 1.3 | E2EE verified`, or `TLS 1.3 | E2EE KEY CHANGED!`).
pub fn format_e2ee_badge(
    entries: &[PeerTrustEntry],
    self_account: &str,
    active_target: Option<&str>,
    room_members: Option<&[String]>,
) -> String {
    if let Some(target) = active_target {
        if target.starts_with('#') {
            if let Some(members) = room_members {
                let mut others = 0usize;
                let mut all_verified = true;
                for m in members {
                    if m == self_account {
                        continue;
                    }
                    others += 1;
                    match entries.iter().find(|e| e.account == *m) {
                        Some(e) if e.key_changed => {
                            return String::from("TLS 1.3 | E2EE KEY CHANGED!");
                        }
                        Some(e) if e.verified => {}
                        _ => all_verified = false,
                    }
                }
                if others > 0 && all_verified {
                    return String::from("TLS 1.3 | E2EE verified");
                }
            }
            return String::from("TLS 1.3 | E2EE");
        }
        if let Some(e) = entries.iter().find(|e| e.account == target) {
            if e.key_changed {
                return String::from("TLS 1.3 | E2EE KEY CHANGED!");
            }
            if e.verified {
                return String::from("TLS 1.3 | E2EE verified");
            }
        }
    }
    if entries.iter().any(|e| e.key_changed) {
        return String::from("TLS 1.3 | E2EE KEY CHANGED!");
    }
    String::from("TLS 1.3 | E2EE")
}

/// Encodes `msg` checkpoint state block (contract `"msg"`, version `1`, schema `1`, `313` / `950-COM-0014`).
pub fn encode_checkpoint_state(account: &str, peers_sha256: &[u8; 32]) -> String {
    format!("account={account}\npeers_sha256={}\n", hex_encode(peers_sha256))
}

/// Decodes `msg` checkpoint state block (`(account, peers_sha256)`).
pub fn decode_checkpoint_state(bytes: &[u8]) -> Option<(String, [u8; 32])> {
    let text = core::str::from_utf8(bytes).ok()?;
    let mut account = None;
    let mut peers = None;
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let (k, v) = line.split_once('=')?;
        match k {
            "account" => account = Some(String::from(v)),
            "peers_sha256" => peers = Some(hex32(v)?),
            _ => return None,
        }
    }
    Some((account?, peers?))
}

// ============================================================================
// Compact Binary Room-Key Ring Codec (1 keystore secret per account <= 16 KiB)
// ============================================================================

const ROOM_RING_MAGIC: &[u8; 4] = b"MRK2";
const MAX_OUTBOUND_ROOMS: usize = 32;
const MAX_INBOUND_KEYS: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutboundRoomKey {
    pub room: String,
    pub key_id: [u8; 8],
    pub roster_hash: [u8; 16],
    pub room_key: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboundRoomKey {
    pub room: String,
    pub sender: String,
    pub key_id: [u8; 8],
    pub room_key: [u8; 32],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomKeyRing {
    pub outbound: Vec<OutboundRoomKey>,
    pub inbound: Vec<InboundRoomKey>,
}

impl RoomKeyRing {
    pub fn get_outbound(&self, room: &str, roster_hash: &[u8; 16]) -> Option<&OutboundRoomKey> {
        self.outbound
            .iter()
            .find(|o| o.room == room && &o.roster_hash == roster_hash)
    }

    pub fn set_outbound(&mut self, entry: OutboundRoomKey) {
        self.outbound.retain(|o| o.room != entry.room);
        if self.outbound.len() >= MAX_OUTBOUND_ROOMS {
            self.outbound.remove(0);
        }
        self.outbound.push(entry);
    }

    pub fn get_inbound(&self, room: &str, sender: &str, key_id: &[u8; 8]) -> Option<&[u8; 32]> {
        self.inbound
            .iter()
            .rev()
            .find(|i| i.room == room && i.sender == sender && &i.key_id == key_id)
            .map(|i| &i.room_key)
    }

    pub fn put_inbound(&mut self, entry: InboundRoomKey) -> bool {
        if self
            .get_inbound(&entry.room, &entry.sender, &entry.key_id)
            .is_some_and(|k| k == &entry.room_key)
        {
            return false;
        }
        self.inbound.retain(|i| {
            !(i.room == entry.room && i.sender == entry.sender && i.key_id == entry.key_id)
        });
        if self.inbound.len() >= MAX_INBOUND_KEYS {
            self.inbound.remove(0);
        }
        self.inbound.push(entry);
        true
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + self.outbound.len() * 64 + self.inbound.len() * 64);
        out.extend_from_slice(ROOM_RING_MAGIC);
        out.extend_from_slice(&(self.outbound.len() as u16).to_le_bytes());
        out.extend_from_slice(&(self.inbound.len() as u16).to_le_bytes());
        for o in &self.outbound {
            let rb = o.room.as_bytes();
            out.push(rb.len() as u8);
            out.extend_from_slice(rb);
            out.extend_from_slice(&o.key_id);
            out.extend_from_slice(&o.roster_hash);
            out.extend_from_slice(&o.room_key);
        }
        for i in &self.inbound {
            let rb = i.room.as_bytes();
            let sb = i.sender.as_bytes();
            out.push(rb.len() as u8);
            out.extend_from_slice(rb);
            out.push(sb.len() as u8);
            out.extend_from_slice(sb);
            out.extend_from_slice(&i.key_id);
            out.extend_from_slice(&i.room_key);
        }
        out
    }

    pub fn decode_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 8 || &bytes[..4] != ROOM_RING_MAGIC {
            return None;
        }
        let n_out = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
        let n_in = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
        if n_out > MAX_OUTBOUND_ROOMS || n_in > MAX_INBOUND_KEYS {
            return None;
        }
        let mut at = 8usize;
        let mut outbound = Vec::with_capacity(n_out);
        for _ in 0..n_out {
            let rlen = *bytes.get(at)? as usize;
            at += 1;
            if rlen == 0 || rlen > 32 || at + rlen + 56 > bytes.len() {
                return None;
            }
            let room = String::from(core::str::from_utf8(&bytes[at..at + rlen]).ok()?);
            at += rlen;
            let mut key_id = [0u8; 8];
            let mut roster_hash = [0u8; 16];
            let mut room_key = [0u8; 32];
            key_id.copy_from_slice(&bytes[at..at + 8]);
            roster_hash.copy_from_slice(&bytes[at + 8..at + 24]);
            room_key.copy_from_slice(&bytes[at + 24..at + 56]);
            at += 56;
            outbound.push(OutboundRoomKey {
                room,
                key_id,
                roster_hash,
                room_key,
            });
        }
        let mut inbound = Vec::with_capacity(n_in);
        for _ in 0..n_in {
            let rlen = *bytes.get(at)? as usize;
            at += 1;
            if rlen == 0 || rlen > 32 || at + rlen + 1 > bytes.len() {
                return None;
            }
            let room = String::from(core::str::from_utf8(&bytes[at..at + rlen]).ok()?);
            at += rlen;
            let slen = *bytes.get(at)? as usize;
            at += 1;
            if slen == 0 || slen > 32 || at + slen + 40 > bytes.len() {
                return None;
            }
            let sender = String::from(core::str::from_utf8(&bytes[at..at + slen]).ok()?);
            at += slen;
            let mut key_id = [0u8; 8];
            let mut room_key = [0u8; 32];
            key_id.copy_from_slice(&bytes[at..at + 8]);
            room_key.copy_from_slice(&bytes[at + 8..at + 40]);
            at += 40;
            inbound.push(InboundRoomKey {
                room,
                sender,
                key_id,
                room_key,
            });
        }
        (at == bytes.len()).then_some(Self { outbound, inbound })
    }
}

/// Replaces any C0/DEL/C1 control character (except `\n` and `\t`) with `?` before display (MC-11.5).
pub fn sanitize_display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let code = ch as u32;
        if (code < 0x20 && ch != '\n' && ch != '\t') || (0x7f..=0x9f).contains(&code) {
            out.push('?');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Percent-encodes a query parameter value (`#ops` -> `%23ops`).
pub fn percent_encode_query(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len() + 4);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 15) as usize] as char);
        }
    }
    out
}

/// Normalizes piped/console input: `\r\n` -> `\n`, and trims a single trailing `\n` added by `echo` / editors.
pub fn normalize_input_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    if out.ends_with('\n') {
        out.pop();
    }
    out
}

/// Formats one message line with its server sequence number and delivery/read mark across other members.
pub fn format_message_line(
    seq: u64,
    from: &str,
    text: &str,
    other_marks: &[(u64, u64)], // (delivered_seq, read_seq) of recipients other than `from`
) -> String {
    let clean = sanitize_display(text);
    let badge = if other_marks.is_empty() {
        ""
    } else if other_marks.iter().all(|&(_, r)| r >= seq) {
        " [read]"
    } else if other_marks.iter().all(|&(d, _)| d >= seq) {
        " [delivered]"
    } else {
        ""
    };
    format!("[#{seq}] {from}: {clean}{badge}")
}
