//! Pure `no_std` command-line, configuration and display logic for `msg` (950-COM-0003; tested on the host by `tests/msg_host.rs`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const OK: i32 = 0;
pub const EXIT_USAGE: i32 = 2; // invalid options, non-HTTPS server, or message > 4096 bytes
pub const EXIT_STATE: i32 = 3; // missing own directory, keystore secret, or invite file
pub const EXIT_DENIED: i32 = 4; // host/port not granted by network policy (MC-11.6)
pub const EXIT_CERT: i32 = 5; // TLS server certificate or pin refused
pub const EXIT_NET: i32 = 6; // DNS, TCP, TLS transport or parse failure
pub const EXIT_TIMEOUT: i32 = 7; // wait or request timed out
pub const EXIT_SERVER: i32 = 8; // server protocol refusal (auth, invite, limit, not found, version MC-12.4)

pub const USAGE: &str = "msg — MIND Core micro-messenger client (mmp/1 over TLS 1.3, 950-COM-0003, 950-COM-0009)
NOTE: Stage 1 uses TLS 1.3 transport without end-to-end encryption; the server operator can read messages (MC-12.3).

usage: msg [--account NAME] [COMMAND]
  (no command)  open full-screen interactive TUI in wm (Ctrl+Alt+F5 shell window)
  register <server> <name> --invite-file <path> [--pin <spki-sha256>]
  send <to|#room> (<text|-> | --text-file <path>) [--client-id <id>]
  read [<peer|#room>] [--follow] [--before <seq>] [--limit <n>] [--max-events <n>] [--timeout <sec>] [--no-mark]
  contacts
  add <name>
  rooms
  rooms create <room> [<member>...]
  wait [--peer <peer|#room>] [--timeout <sec>]

Exit statuses: 0 ok, 2 usage/bounds (>4096 B or not https), 3 local state/file/keystore,
  4 network policy denied (MC-11.6), 5 certificate/pin refused, 6 connection/transport,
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
    Read {
        peer: Option<String>,
        follow: bool,
        before: Option<u64>,
        limit: Option<usize>,
        max_events: Option<usize>,
        timeout_s: Option<u64>,
        no_mark: bool,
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
    Wait {
        peer: Option<String>,
        timeout_s: Option<u64>,
    },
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

pub fn hex32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = text.get(i * 2..i * 2 + 2)?;
        if !pair.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return None;
        }
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

/// Parses `https://host[:port][/]` or `host[:port]` (refuses `http://` plain HTTP).
pub fn parse_server(raw: &str) -> Result<ServerEndpoint, String> {
    if raw.starts_with("http://") {
        return Err(String::from("plain http:// is refused: mmp/1 requires TLS 1.3 (https://)"));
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

pub fn parse_args(words: &[String]) -> Result<(Option<String>, Command), String> {
    if words.iter().any(|w| w == "--help" || w == "-h") {
        return Ok((None, Command::Help));
    }
    let mut account_override: Option<String> = None;
    let mut rest: Vec<String> = Vec::with_capacity(words.len());
    let mut i = 0;
    while i < words.len() {
        if words[i] == "--account" || words[i] == "-a" {
            let Some(val) = words.get(i + 1) else {
                return Err(String::from("--account requires an account name"));
            };
            account_override = Some(val.clone());
            i += 2;
        } else {
            rest.push(words[i].clone());
            i += 1;
        }
    }
    let Some(cmd) = rest.first().map(String::as_str) else {
        return Ok((account_override, Command::Tui));
    };
    match cmd {
        "help" => Ok((account_override, Command::Help)),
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
            } else if rest.get(1).map(String::as_str) == Some("create") {
                let Some(room) = rest.get(2) else {
                    return Err(String::from("usage: msg rooms create <room> [<member>...]"));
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
                Err(String::from("usage: msg rooms | msg rooms create <room> [<member>...]"))
            }
        }
        "room-create" => {
            let Some(room) = rest.get(1) else {
                return Err(String::from("usage: msg room-create <room> [<member>...]"));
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
    let mut out = format!("# msg account config (950-COM-0003)\naccount {}\nserver {} {} {}\n", c.account, c.host, addr, c.port);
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
