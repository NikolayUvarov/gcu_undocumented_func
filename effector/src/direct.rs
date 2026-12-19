//! Single-use LAN operations (direct_v1, 750-EFF-0046; the Effector server's task 115, `docs/direct-lan.md`): what can be
//! decided without the network. The owner's address must be private and on a card, and the executor on that card's
//! subnet. The executor's one request is `POST /direct/{id}` with its one-time key, whose SHA-256 the server passed.
//! Its outcome and refusals are written as the Linux agent writes them, so the server and `build/direct_lan.py` see
//! the same answers from every platform.
use crate::sha256;

/// The executor's first valid request must come within this long of the listener's opening.
pub const FIRST_REQUEST_MS: u64 = 20_000;
/// The server's authority is asked again this often while the operation lasts.
pub const RECHECK_MS: u64 = 3000;
/// The longest request head read.
pub const HEAD_MAX: usize = 8192;
/// The largest file a single-use operation moves (the gateway's `max-bytes` bounds it further).
pub const BYTES_MAX: u64 = 1 << 30;

/// 10/8, 172.16/12 and 192.168/16: the only addresses direct_v1 uses.
pub fn private(address: u32) -> bool {
    let [a, b, _, _] = address.to_be_bytes();
    a == 10 || (a == 172 && (16..32).contains(&b)) || (a == 192 && b == 168)
}

/// Whether `local` is a card's address (`card_address`, `prefix` bits, its link up) and `peer` another private address
/// on its subnet, as the Linux agent's `localPeer` decides it. `peer` 0: only the card is checked (the heartbeat's offer).
pub fn on_link(local: u32, peer: u32, card_address: u32, prefix: u8, up: bool) -> bool {
    if !up || card_address != local || !private(local) || !(8..32).contains(&prefix) { return false; }
    if peer == 0 { return true; }
    let mask = u32::MAX << (32 - prefix as u32);
    private(peer) && peer != local && peer & mask == local & mask
}

/// The executor's request head, once it is whole: the key it proves with, and the body's length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head { pub key: [u8; 32], pub length: u64 }

/// Why a request head is refused (answered 403 or 400, and the listener closes only on a valid one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad { Malformed, NotThis, NoKey, NoLength, Coded }

impl Bad {
    pub fn status(self) -> u16 { match self { Bad::NotThis | Bad::NoKey => 403, _ => 400 } }
}

fn hex_digit(c: u8) -> Option<u8> { match c { b'0'..=b'9' => Some(c - b'0'), b'a'..=b'f' => Some(c - b'a' + 10), _ => None } }

/// 64 lowercase hex digits as 32 bytes.
pub fn hex32(text: &str) -> Option<[u8; 32]> {
    let b = text.as_bytes();
    if b.len() != 64 { return None; }
    let mut out = [0u8; 32];
    for (i, pair) in b.chunks(2).enumerate() { out[i] = hex_digit(pair[0])? << 4 | hex_digit(pair[1])?; }
    Some(out)
}

/// The head of `POST /direct/{id}` (up to its blank line): `X-Effector-Local-Key` as 64 lowercase hex digits, a
/// `Content-Length`, no `Transfer-Encoding`.
pub fn parse_head(head: &[u8], id: &str) -> Result<Head, Bad> {
    let text = core::str::from_utf8(head).map_err(|_| Bad::Malformed)?;
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let first = lines.next().ok_or(Bad::Malformed)?;
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return Err(Bad::Malformed) };
    if version != "HTTP/1.1" && version != "HTTP/1.0" { return Err(Bad::Malformed); }
    if method != "POST" || target.strip_prefix("/direct/") != Some(id) { return Err(Bad::NotThis); }
    let (mut key, mut length, mut count) = (None, None, 0);
    for line in lines {
        if line.is_empty() { break; }
        if line.starts_with(' ') || line.starts_with('\t') { return Err(Bad::Malformed); }
        count += 1;
        if count > 64 { return Err(Bad::Malformed); }
        let (name, value) = line.split_once(':').ok_or(Bad::Malformed)?;
        let value = value.trim_matches(|c| c == ' ' || c == '\t');
        let is = |n: &str| name.eq_ignore_ascii_case(n);
        if is("transfer-encoding") { return Err(Bad::Coded); }
        if is("x-effector-local-key") { if key.is_some() { return Err(Bad::Malformed); } key = Some(hex32(value).ok_or(Bad::NoKey)?); }
        if is("content-length") {
            if length.is_some() || value.is_empty() || value.len() > 19 || !value.bytes().all(|c| c.is_ascii_digit()) { return Err(Bad::Malformed); }
            length = Some(value.parse::<u64>().map_err(|_| Bad::Malformed)?);
        }
    }
    Ok(Head { key: key.ok_or(Bad::NoKey)?, length: length.ok_or(Bad::NoLength)? })
}

/// Whether the key's SHA-256 is the digest the server passed, compared in constant time.
pub fn proves(key: &[u8; 32], key_sha256: &str) -> bool {
    let Some(wanted) = hex32(key_sha256) else { return false };
    let got = sha256::digest(key);
    got.iter().zip(wanted.iter()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// The SHA-256 of `bytes` as 64 lowercase hex digits.
pub fn hex_sha256(bytes: &[u8], out: &mut [u8; 64]) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for (i, b) in sha256::digest(bytes).iter().enumerate() { out[2 * i] = HEX[(b >> 4) as usize]; out[2 * i + 1] = HEX[(b & 15) as usize]; }
}

/// The Linux agent's failures, which the server and the client read: `direct_not_authorized`, `direct_bind_failed`,
/// `direct_unreachable_or_firewall`, `direct_cancelled_or_expired`, `invalid_direct_request`, `direct_source_changed`.
pub fn failure(buf: &mut [u8], code: &str) -> Option<usize> {
    let text = alloc::format!(r#"{{"status":"failed","exit_code":-1,"error":"{}"}}"#, code);
    let n = text.len();
    buf.get_mut(..n)?.copy_from_slice(text.as_bytes());
    Some(n)
}

// LAN sessions (direct_session_v1, 750-EFF-0050): one admitted operation, then any number of requests for N minutes.

/// A session's minutes when the server names none.
pub const SESSION_MINUTES_DEFAULT: u64 = 180;
/// The server's authority over a session is asked again this often.
pub const SESSION_RECHECK_MS: u64 = 30_000;
/// Without an answer from the server this long, a session ends; a refusal ends it at once (the server's task 121).
pub const SESSION_SILENCE_MS: u64 = 90_000;
/// The operations done in a session are reported at most this often.
pub const EVENTS_MS: u64 = 5000;
/// At most this many operations in one report; the rest wait for the next.
pub const EVENTS_MAX: usize = 16;
/// The operations a session may carry, as bits.
pub const OP_EXEC: u8 = 1;
pub const OP_PUT: u8 = 2;
pub const OP_GET: u8 = 4;

/// An operation's name as its bit.
pub fn op_bit(name: &str) -> Option<u8> { match name { "exec" => Some(OP_EXEC), "put" => Some(OP_PUT), "get" => Some(OP_GET), _ => None } }

/// A session's length: the server's `minutes` (180 if it names none), cut to the owner's `direct-session`. None when
/// the owner allows none, or the server asked for none.
pub fn session_minutes(asked: Option<u64>, owner: u16) -> Option<u64> {
    let asked = asked.unwrap_or(SESSION_MINUTES_DEFAULT);
    if owner == 0 || asked == 0 { return None; }
    Some(asked.min(owner as u64))
}

/// What one request of a session asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionOp {
    Exec { command: alloc::string::String },
    Put { path: alloc::string::String, sha256: [u8; 32], overwrite: bool },
    Get { path: alloc::string::String },
}

impl SessionOp {
    pub fn bit(&self) -> u8 { match self { SessionOp::Exec { .. } => OP_EXEC, SessionOp::Put { .. } => OP_PUT, SessionOp::Get { .. } => OP_GET } }
    pub fn name(&self) -> &'static str { match self { SessionOp::Exec { .. } => "exec", SessionOp::Put { .. } => "put", SessionOp::Get { .. } => "get" } }
}

/// A session request's head: the key, the body's length, its number in the session, and what it asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionHead { pub key: [u8; 32], pub length: u64, pub seq: u64, pub op: SessionOp }

/// The longest command or path a session request names.
pub const SESSION_TEXT_MAX: usize = 255;

// A named header, once.
fn set_once<'a>(slot: &mut Option<&'a str>, value: &'a str) -> Result<(), Bad> { if slot.replace(value).is_some() { Err(Bad::Malformed) } else { Ok(()) } }

// Printable ASCII, not empty, within the bound.
fn printable(text: &str) -> bool { !text.is_empty() && text.len() <= SESSION_TEXT_MAX && text.bytes().all(|b| (0x20..0x7f).contains(&b)) }

/// The head of `POST /direct/{session}/{seq}`: `X-Effector-Local-Key` (64 lowercase hex), `Content-Length`,
/// `X-Effector-Direct-Op` (`exec`, `put` or `get`) and the operation's own headers: `X-Effector-Command` for `exec`;
/// `X-Effector-Path` for `put` and `get`, with `X-Effector-Sha256` and `X-Effector-Overwrite` (`0` or `1`) for `put`.
/// `seq` is a decimal from 1, no leading zero. Only a `put` has a body.
pub fn parse_session_head(head: &[u8], session: &str) -> Result<SessionHead, Bad> {
    let text = core::str::from_utf8(head).map_err(|_| Bad::Malformed)?;
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let first = lines.next().ok_or(Bad::Malformed)?;
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return Err(Bad::Malformed) };
    if version != "HTTP/1.1" && version != "HTTP/1.0" { return Err(Bad::Malformed); }
    let rest = target.strip_prefix("/direct/").and_then(|t| t.strip_prefix(session)).and_then(|t| t.strip_prefix('/'));
    let Some(seq) = rest.filter(|_| method == "POST" && !session.is_empty()) else { return Err(Bad::NotThis) };
    if seq.is_empty() || seq.len() > 19 || seq.starts_with('0') || !seq.bytes().all(|c| c.is_ascii_digit()) { return Err(Bad::Malformed); }
    let seq = seq.parse::<u64>().map_err(|_| Bad::Malformed)?;
    let (mut key, mut length, mut op, mut command, mut path, mut sha, mut overwrite, mut count) = (None, None, None, None, None, None, None, 0);
    for line in lines {
        if line.is_empty() { break; }
        if line.starts_with(' ') || line.starts_with('\t') { return Err(Bad::Malformed); }
        count += 1;
        if count > 64 { return Err(Bad::Malformed); }
        let (name, value) = line.split_once(':').ok_or(Bad::Malformed)?;
        let value = value.trim_matches(|c| c == ' ' || c == '\t');
        let is = |n: &str| name.eq_ignore_ascii_case(n);
        if is("transfer-encoding") { return Err(Bad::Coded); }
        if is("x-effector-local-key") { if key.is_some() { return Err(Bad::Malformed); } key = Some(hex32(value).ok_or(Bad::NoKey)?); }
        if is("content-length") {
            if length.is_some() || value.is_empty() || value.len() > 19 || !value.bytes().all(|c| c.is_ascii_digit()) { return Err(Bad::Malformed); }
            length = Some(value.parse::<u64>().map_err(|_| Bad::Malformed)?);
        }
        if is("x-effector-direct-op") { set_once(&mut op, value)?; }
        if is("x-effector-command") { set_once(&mut command, value)?; }
        if is("x-effector-path") { set_once(&mut path, value)?; }
        if is("x-effector-sha256") { set_once(&mut sha, value)?; }
        if is("x-effector-overwrite") { set_once(&mut overwrite, value)?; }
    }
    let key = key.ok_or(Bad::NoKey)?;
    let length = length.ok_or(Bad::NoLength)?;
    let text = |v: Option<&str>| v.filter(|t| printable(t)).map(alloc::string::String::from).ok_or(Bad::Malformed);
    let op = match op.ok_or(Bad::Malformed)? {
        "exec" if length == 0 && path.is_none() && sha.is_none() && overwrite.is_none() => SessionOp::Exec { command: text(command)? },
        "get" if length == 0 && command.is_none() && sha.is_none() && overwrite.is_none() => SessionOp::Get { path: text(path)? },
        "put" if command.is_none() => SessionOp::Put {
            path: text(path)?,
            sha256: hex32(sha.ok_or(Bad::Malformed)?).ok_or(Bad::Malformed)?,
            overwrite: match overwrite { None | Some("0") => false, Some("1") => true, _ => return Err(Bad::Malformed) },
        },
        _ => return Err(Bad::Malformed),
    };
    Ok(SessionHead { key, length, seq, op })
}
