#![no_std]
#![no_main]
// msg (950-COM-0003; issues/950-our-own-micro-messenger.md): MIND Core's micro-messenger console client over mmp/1 and
// TLS 1.3. Stage 1 provides transport encryption (TLS 1.3) without end-to-end encryption (MC-12.3).
//
// Authority (MC-3.1, MC-11.6, MC-11.9, MC-11.11):
// - a flow grant for its server's host and port alone (SLOT_NETWORK; ungranted hosts are refused naming MC-11.6);
// - the launcher's TLS 1.3 client badged BADGE_TLS_NO_DEVICE (SLOT_TLS), verified against tlsroots.pem or a pinned SPKI;
// - its own directory (SLOT_OWN, 000-KRN-0170) for non-secret settings, last event ID and recent history cache;
// - its own secrets in keystore (SLOT_SECRETS, 000-NET-0045) for its Ed25519 private key and session token;
// - an isolated per-session `parse` helper (SLOT_PARSE / Endpoint::LOADER, 109-NET-0010) for all HTTP heads, JSON bodies
//   and SSE payloads from the server (MC-11.11). No user-file write capability is requested.
extern crate alloc;

mod cli;
#[allow(dead_code)]
#[path = "tui.rs"]
mod ui;

pub use mind::{font16, keys, tui};

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cli::{
    AccountConfig, Command, ServerEndpoint, EXIT_CERT, EXIT_DENIED, EXIT_NET, EXIT_SERVER, EXIT_STATE, EXIT_TIMEOUT,
    EXIT_USAGE, OK, USAGE,
};
use ed25519_dalek::SigningKey;
use mind::abi::{BootInfo, SLOT_NETWORK, SLOT_PARSE, SLOT_SECRETS, SLOT_TLS, SLOT_WINDOW, SYSCALL_EXIT};
use mind::http::{self, Connection, Method, Transport, Url};
use mind::idl::codec::List;
use mind::idl::{keystore, parse, socket};
use mind::ipc::Endpoint;
use mind::sse;
use mind::tls;
use mmp::json::{self, Flat, FlatKind, Value};
use mmp::sign::sign_challenge;
use mmp::wire::*;
use mmp::{conversation_id, hex, Target, SSE_EVENT_MAX, STAGE1_DISCLAIMER, TEXT_MAX};

mind::request!(
    REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_SECRETS | REQUEST_OWN | REQUEST_WINDOW
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SHARED_PARSE: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);

const CONNECT_MS: u32 = 10_000;
const CALL_IDLE_MS: usize = 15_000;
const SSE_IDLE_MS: usize = 25_000; // msgd sends SSE `: keepalive` every 10 s
const PARSED_MAX: usize = 16_384; // parse.wit `json` input bound
const HIST_CACHE_MAX: usize = 16_384;

struct Fail(i32, String);

fn now_ms() -> usize { mind::time::uptime_ms() }

/// TLS 1.3 transport over the program's flow grant. When `interruptible` is true (SSE follow/wait), `receive` also stops
/// cleanly at `deadline_ms` or when the user presses `Esc`.
struct Link {
    session: u32,
    idle_ms: usize,
    deadline_ms: Option<usize>,
    interruptible: bool,
    interrupted: bool,
    timed_out: bool,
}

impl Link {
    fn api(session: u32) -> Self {
        Self {
            session,
            idle_ms: CALL_IDLE_MS,
            deadline_ms: None,
            interruptible: false,
            interrupted: false,
            timed_out: false,
        }
    }

    fn stream(session: u32, deadline_ms: Option<usize>) -> Self {
        Self {
            session,
            idle_ms: SSE_IDLE_MS,
            deadline_ms,
            interruptible: true,
            interrupted: false,
            timed_out: false,
        }
    }
}

impl Transport for Link {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0, now_ms() + self.idle_ms);
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            let n = match tls::send(TLS, self.session, &data[sent..end]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(tls::Error::Again)) => 0,
                _ => return Err(http::Error::Transport),
            };
            if n == 0 {
                if now_ms() >= until {
                    return Err(http::Error::Transport);
                }
                mind::time::sleep(5);
            }
            sent += n;
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let (until, length) = (now_ms() + self.idle_ms, buffer.len().min(4096));
        loop {
            match tls::receive(TLS, self.session, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) if n > 0 => return Ok(n as usize),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {}
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                _ => return Err(http::Error::Transport),
            }
            if self.interruptible {
                if let Some(key) = mind::input::read_key() {
                    if mind::input::is_escape(key) {
                        self.interrupted = true;
                        return Ok(0);
                    }
                }
                if let Some(d) = self.deadline_ms {
                    if now_ms() >= d {
                        self.timed_out = true;
                        return Ok(0);
                    }
                }
            }
            if now_ms() >= until {
                return Err(http::Error::Transport);
            }
            mind::time::sleep(10);
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = tls::close(TLS, self.session);
    }
}

/// keystore secret names must fit `string<32>` (`keystore.wit` 1.4).
fn key_secret_name(account: &str) -> String {
    if account.len() <= 30 {
        format!("k.{account}")
    } else {
        let h = mind::sha256::digest(account.as_bytes());
        format!("kh.{}", &hex(&h)[..28])
    }
}

fn token_secret_name(account: &str) -> String {
    if account.len() <= 30 {
        format!("t.{account}")
    } else {
        let h = mind::sha256::digest(account.as_bytes());
        format!("th.{}", &hex(&h)[..28])
    }
}

fn ensure_own() -> Result<(), Fail> {
    if mind::fs::own::given() {
        Ok(())
    } else {
        Err(Fail(
            EXIT_STATE,
            String::from("no own data directory: run msg by its program name"),
        ))
    }
}

fn active_account(override_name: Option<&str>) -> Result<String, Fail> {
    ensure_own()?;
    if let Some(name) = override_name {
        mmp::validate_account_name(name).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
        return Ok(String::from(name));
    }
    let mut buf = [0u8; 64];
    let n = mind::fs::own::read("active", &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            String::from("no registered account yet: msg register <server> <name> --invite-file <path>"),
        )
    })?;
    let name = core::str::from_utf8(&buf[..n])
        .map_err(|_| Fail(EXIT_STATE, String::from("corrupt active account file")))?
        .trim();
    mmp::validate_account_name(name).map_err(|e| Fail(EXIT_STATE, e.to_string()))?;
    Ok(String::from(name))
}

fn load_account_config(account: &str) -> Result<AccountConfig, Fail> {
    ensure_own()?;
    let file = format!("{account}.conf");
    let mut buf = [0u8; 1024];
    let n = mind::fs::own::read(&file, &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            format!("account '{account}' is not configured: msg register <server> {account} --invite-file <path>"),
        )
    })?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_STATE, format!("{file} is not UTF-8")))?;
    cli::decode_account_config(text).map_err(|e| Fail(EXIT_STATE, e))
}

fn save_account_config(cfg: &AccountConfig) -> Result<(), Fail> {
    ensure_own()?;
    let file = format!("{}.conf", cfg.account);
    mind::fs::own::write(&file, cli::encode_account_config(cfg).as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("{file}: {e:?}")))?;
    mind::fs::own::write("active", cfg.account.as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("active: {e:?}")))
}

fn read_after(account: &str) -> u64 {
    let file = format!("{account}.seen");
    let mut buf = [0u8; 32];
    mind::fs::own::read(&file, &mut buf)
        .ok()
        .and_then(|n| core::str::from_utf8(&buf[..n]).ok()?.trim().parse().ok())
        .unwrap_or(0)
}

fn write_after(account: &str, after: u64) {
    let file = format!("{account}.seen");
    let _ = mind::fs::own::write(&file, format!("{after}\n").as_bytes());
}

fn append_history_cache(account: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let file = format!("{account}.hist");
    let mut buf = alloc::vec![0u8; HIST_CACHE_MAX];
    let existing = match mind::fs::own::read(&file, &mut buf) {
        Ok(n) => core::str::from_utf8(&buf[..n]).unwrap_or(""),
        Err(_) => "",
    };
    let mut combined = String::from(existing);
    for line in lines {
        combined.push_str(line);
        combined.push('\n');
    }
    if combined.len() > HIST_CACHE_MAX {
        let mut cut = combined.len() - HIST_CACHE_MAX;
        while !combined.is_char_boundary(cut) {
            cut += 1;
        }
        if let Some(nl) = combined[cut..].find('\n') {
            cut += nl + 1;
        }
        combined.drain(..cut);
    }
    let _ = mind::fs::own::write(&file, combined.as_bytes());
}

fn load_or_create_key(account: &str) -> Result<SigningKey, Fail> {
    let secret = key_secret_name(account);
    let mut seed = [0u8; 32];
    match keystore::secret_get(SECRETS, &secret, &mut seed) {
        Ok(Ok(32)) => return Ok(SigningKey::from_bytes(&seed)),
        Ok(Ok(_)) => return Err(Fail(EXIT_STATE, String::from("corrupt key length in keystore"))),
        Ok(Err(keystore::Error::Missing)) => {}
        Ok(Err(e)) => return Err(Fail(EXIT_STATE, format!("keystore refused key read: {e:?}"))),
        Err(_) => return Err(Fail(EXIT_STATE, String::from("no keystore secrets client (run msg by its name)"))),
    }
    if !mind::random::fill(&mut seed) {
        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for Ed25519 key")));
    }
    match keystore::secret_put(SECRETS, &secret, &seed) {
        Ok(Ok(())) => Ok(SigningKey::from_bytes(&seed)),
        other => Err(Fail(EXIT_STATE, format!("keystore refused key store: {:?}", other.map_err(|_| ())))),
    }
}

fn load_key(account: &str) -> Result<SigningKey, Fail> {
    let secret = key_secret_name(account);
    let mut seed = [0u8; 32];
    match keystore::secret_get(SECRETS, &secret, &mut seed) {
        Ok(Ok(32)) => Ok(SigningKey::from_bytes(&seed)),
        Ok(Err(keystore::Error::Missing)) => Err(Fail(
            EXIT_STATE,
            format!("no Ed25519 key for '{account}' in keystore: msg register first"),
        )),
        Ok(Ok(_)) => Err(Fail(EXIT_STATE, String::from("corrupt key length in keystore"))),
        Ok(Err(e)) => Err(Fail(EXIT_STATE, format!("keystore refused key read: {e:?}"))),
        Err(_) => Err(Fail(EXIT_STATE, String::from("no keystore secrets client"))),
    }
}

fn load_cached_token(account: &str) -> Option<[u8; 32]> {
    let secret = token_secret_name(account);
    let mut raw = [0u8; 32];
    match keystore::secret_get(SECRETS, &secret, &mut raw) {
        Ok(Ok(32)) => Some(raw),
        _ => None,
    }
}

fn save_cached_token(account: &str, token: &[u8; 32]) {
    let secret = token_secret_name(account);
    let _ = keystore::secret_put(SECRETS, &secret, token);
}

/// Isolated `parse` helper session (`109-NET-0010`, `MC-11.11`) for HTTP heads, JSON answers and SSE JSON payloads.
struct IsolatedParser {
    session: mind::parse::Session,
}

impl IsolatedParser {
    fn new() -> Self {
        Self {
            session: mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE),
        }
    }

    fn restart_if_own(&mut self) {
        if self.session.pid().is_some() {
            self.session = mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE);
        }
    }

    #[inline(never)]
    fn parse_json(&mut self, body: &[u8]) -> Result<Value, Fail> {
        if body.len() > PARSED_MAX {
            return Err(Fail(
                EXIT_NET,
                format!("server JSON is {} bytes, over parse service's {PARSED_MAX}-byte bound", body.len()),
            ));
        }
        for attempt in 0..2 {
            match parse_json_with(self.session.endpoint(), body) {
                Ok(v) => return Ok(v),
                Err( JsonParseErr::Ipc ) if attempt == 0 => {
                    self.restart_if_own();
                    continue;
                }
                Err(JsonParseErr::Ipc) => return Err(Fail(EXIT_NET, String::from("parse service unreachable"))),
                Err(JsonParseErr::Refused) => return Err(Fail(EXIT_NET, String::from("parse service refused malformed JSON"))),
                Err(JsonParseErr::Tree(e)) => return Err(Fail(EXIT_NET, format!("malformed JSON tree ({e:?})"))),
            }
        }
        Err(Fail(EXIT_NET, String::from("parse service unreachable")))
    }
}

enum JsonParseErr {
    Ipc,
    Refused,
    Tree(json::Error),
}

#[inline(never)]
fn parse_json_with(ep: Endpoint, body: &[u8]) -> Result<Value, JsonParseErr> {
    let mut owned: Vec<(FlatKind, Option<u16>, String, String)> = Vec::new();
    let mut start = 0u32;
    loop {
        let (total, got) = json_page(ep, body, start, &mut owned)?;
        start += got;
        if start >= total || got == 0 {
            break;
        }
    }
    let flat: Vec<Flat> = owned
        .iter()
        .map(|(kind, parent, key, text)| Flat { kind: *kind, parent: *parent, key, text })
        .collect();
    json::tree(&flat).map_err(JsonParseErr::Tree)
}

#[inline(never)]
fn json_page(
    ep: Endpoint,
    body: &[u8],
    start: u32,
    owned: &mut Vec<(FlatKind, Option<u16>, String, String)>,
) -> Result<(u32, u32), JsonParseErr> {
    let page = match parse::json(ep, body, start) {
        Ok(Ok(p)) => p,
        Ok(Err(_)) => return Err(JsonParseErr::Refused),
        Err(_) => return Err(JsonParseErr::Ipc),
    };
    for (i, v) in page.page.as_slice().iter().enumerate() {
        let kind = match v.kind {
            parse::JsonKind::Object => FlatKind::Object,
            parse::JsonKind::Array => FlatKind::Array,
            parse::JsonKind::String => FlatKind::String,
            parse::JsonKind::Number => FlatKind::Number,
            parse::JsonKind::True => FlatKind::True,
            parse::JsonKind::False => FlatKind::False,
            parse::JsonKind::Null => FlatKind::Null,
        };
        let text = if kind == FlatKind::String && v.text.as_str().len() > 508 {
            json_whole_string(ep, body, start + i as u32, v.text.as_str())?
        } else {
            String::from(v.text.as_str())
        };
        owned.push((
            kind,
            (v.parent != u16::MAX).then_some(v.parent),
            String::from(v.key.as_str()),
            text,
        ));
    }
    Ok((page.values, page.page.as_slice().len() as u32))
}

#[inline(never)]
fn json_whole_string(ep: Endpoint, body: &[u8], index: u32, first: &str) -> Result<String, JsonParseErr> {
    let mut text = String::from(first);
    loop {
        let piece = match parse::json_text(ep, body, index, text.len() as u32) {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(JsonParseErr::Refused),
            Err(_) => return Err(JsonParseErr::Ipc),
        };
        if piece.piece.as_str().is_empty() || text.len() as u32 >= piece.length {
            return Ok(text);
        }
        text.push_str(piece.piece.as_str());
        if text.len() as u32 >= piece.length {
            return Ok(text);
        }
    }
}

fn resolve_server(host: &str, address: Option<u32>, port: u16) -> Result<u32, Fail> {
    if let Some(ip) = address {
        return Ok(ip);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(ip)) => Ok(ip),
        Ok(Err(socket::Error::Denied)) => Err(Fail(
            EXIT_DENIED,
            format!("{host}:{port}: refused by the network policy (no flow grant for msg, MC-11.6)"),
        )),
        Ok(Err(e)) => Err(Fail(EXIT_NET, format!("{host}: DNS resolution failed ({e:?})"))),
        Err(_) => Err(Fail(
            EXIT_DENIED,
            format!("{host}:{port}: no network capability granted (MC-11.6)"),
        )),
    }
}

fn open_tls_session(host: &str, address: u32, port: u16, pin: Option<&[u8; 32]>) -> Result<u32, Fail> {
    let session = match tls::attach(TLS, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(tls::Error::Denied)) => {
            return Err(Fail(
                EXIT_DENIED,
                format!("{host}:{port}: refused by the network policy (MC-11.6)"),
            ))
        }
        Ok(Err(e)) => return Err(Fail(EXIT_NET, format!("TLS attach failed ({e:?})"))),
        Err(_) => return Err(Fail(EXIT_NET, String::from("no TLS client lent by launcher"))),
    };
    let outcome = match pin {
        Some(spki) => {
            let mut pins = List::<tls::Pin, 2>::default();
            let mut digest = List::default();
            for &b in spki {
                digest.push(b);
            }
            pins.push(tls::Pin { kind: tls::PinKind::Spki, digest });
            tls::connect_pins(TLS, session, host, address, port, pins.as_slice(), CONNECT_MS)
        }
        // BADGE_TLS_NO_DEVICE: client_certificate is always false; verified against tlsroots.pem.
        None => tls::connect(TLS, session, host, address, port, false, CONNECT_MS),
    };
    match outcome {
        Ok(Ok(_)) => Ok(session),
        other => {
            let _ = tls::close(TLS, session);
            match other {
                Ok(Err(tls::Error::Denied)) => Err(Fail(
                    EXIT_DENIED,
                    format!("{host}:{port}: refused by the network policy (no flow grant for msg, MC-11.6)"),
                )),
                Ok(Err(tls::Error::Certificate)) => Err(Fail(
                    EXIT_CERT,
                    format!("{host}:{port}: server TLS certificate or pin refused"),
                )),
                Ok(Err(tls::Error::Timeout)) => Err(Fail(EXIT_TIMEOUT, format!("{host}:{port}: TLS connect timed out"))),
                Ok(Err(e)) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS failed ({e:?})"))),
                Err(e) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS IPC failed ({e:?})"))),
                Ok(Ok(_)) => unreachable!(),
            }
        }
    }
}

struct Client {
    cfg: AccountConfig,
    key: SigningKey,
    token: Option<[u8; 32]>,
    conn: Option<Box<Connection<Link>>>,
    parser: IsolatedParser,
}

impl Client {
    fn open(account: &str) -> Result<Self, Fail> {
        let cfg = load_account_config(account)?;
        let key = load_key(&cfg.account)?;
        let token = load_cached_token(&cfg.account);
        Ok(Self {
            cfg,
            key,
            token,
            conn: None,
            parser: IsolatedParser::new(),
        })
    }

    #[inline(never)]
    fn ensure_conn(&mut self) -> Result<&mut Connection<Link>, Fail> {
        if self.conn.as_ref().is_none_or(|c| !c.open()) {
            let addr = resolve_server(&self.cfg.host, self.cfg.address, self.cfg.port)?;
            let session = open_tls_session(&self.cfg.host, addr, self.cfg.port, self.cfg.pin.as_ref())?;
            self.conn = Some(Box::new(Connection::new(Link::api(session))));
        }
        Ok(self.conn.as_deref_mut().unwrap())
    }

    #[inline(never)]
    fn raw_call(
        &mut self,
        method: Method,
        path_and_query: &str,
        bearer: Option<&[u8; 32]>,
        body: &[u8],
    ) -> Result<(u16, Value), Fail> {
        let url_text = format!("https://{}:{}{}", self.cfg.host, self.cfg.port, path_and_query);
        let url = Url::parse(&url_text).map_err(|_| Fail(EXIT_USAGE, format!("invalid path '{path_and_query}'")))?;
        let auth_header = bearer.map(|t| format!("Bearer {}", hex(t)));
        let result = (|| -> Result<(u16, Vec<u8>), Fail> {
            let addr = resolve_server(&self.cfg.host, self.cfg.address, self.cfg.port)?;
            if self.conn.as_ref().is_none_or(|c| !c.open()) {
                let session = open_tls_session(&self.cfg.host, addr, self.cfg.port, self.cfg.pin.as_ref())?;
                self.conn = Some(Box::new(Connection::new(Link::api(session))));
            }
            let conn = self.conn.as_deref_mut().unwrap();
            let mut headers: Vec<(&str, &str)> = Vec::with_capacity(3);
            if matches!(method, Method::Post) {
                headers.push(("Content-Type", "application/json"));
            }
            if matches!(method, Method::Get) {
                headers.push(("Accept", "application/json"));
            }
            if let Some(a) = auth_header.as_deref() {
                headers.push(("Authorization", a));
            }
            let mut src: &[u8] = body;
            let with_body = matches!(method, Method::Post).then(|| (body.len() as u64, &mut src as &mut dyn http::Source));
            let mut resp = conn
                .request(method, &url, &headers, with_body, &mut self.parser.session, false)
                .map_err(|e| Fail(EXIT_NET, format!("{path_and_query}: HTTP {e:?}")))?;
            let status = resp.status;
            let mut out = Vec::new();
            let mut chunk = [0u8; 2048];
            loop {
                match resp.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) if out.len() + n <= PARSED_MAX => out.extend_from_slice(&chunk[..n]),
                    Ok(_) => return Err(Fail(EXIT_NET, format!("{path_and_query}: response exceeds {PARSED_MAX} bytes"))),
                    Err(e) => return Err(Fail(EXIT_NET, format!("{path_and_query}: read {e:?}"))),
                }
            }
            Ok((status, out))
        })();
        let (status, bytes) = match result {
            Ok(pair) => pair,
            Err(f) => {
                self.conn = None;
                return Err(f);
            }
        };
        let val = self.parser.parse_json(&bytes)?;
        Ok((status, val))
    }

    fn login(&mut self) -> Result<[u8; 32], Fail> {
        let start = SessionStartRequest { account: self.cfg.account.clone() }.encode();
        let (st, ch_val) = self.raw_call(Method::Post, "/mmp/1/session", None, start.as_bytes())?;
        if st != 200 {
            return Err(server_refusal(st, &ch_val));
        }
        let ch = SessionChallenge::decode_value(&ch_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
        let sig = sign_challenge(&self.key, &self.cfg.account, &ch.challenge)
            .map_err(|e| Fail(EXIT_STATE, e.to_string()))?;
        let ans = SessionAnswerRequest {
            account: self.cfg.account.clone(),
            challenge_id: ch.challenge_id,
            signature: sig,
        }
        .encode();
        let (st2, tok_val) = self.raw_call(Method::Post, "/mmp/1/session/answer", None, ans.as_bytes())?;
        if st2 != 200 {
            return Err(server_refusal(st2, &tok_val));
        }
        let tok = SessionToken::decode_value(&tok_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
        save_cached_token(&self.cfg.account, &tok.token);
        self.token = Some(tok.token);
        Ok(tok.token)
    }

    /// Authenticated call: uses cached session token from `keystore`, transparently signing a new Ed25519 challenge on 401.
    fn authed_call(&mut self, method: Method, path_and_query: &str, body: &[u8], ok: &[u16]) -> Result<(u16, Value), Fail> {
        let mut tok = match self.token {
            Some(t) => t,
            None => self.login()?,
        };
        for attempt in 0..2 {
            let res = self.raw_call(method, path_and_query, Some(&tok), body);
            match res {
                Ok((401, _)) if attempt == 0 => {
                    tok = self.login()?;
                    continue;
                }
                // Keep-alive socket closed by server between calls: reconnect once.
                Err(Fail(EXIT_NET, _)) if attempt == 0 => {
                    self.conn = None;
                    continue;
                }
                Ok((status, val)) => {
                    if ok.contains(&status) {
                        return Ok((status, val));
                    }
                    return Err(server_refusal(status, &val));
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    /// Streams `GET /mmp/1/events?after=<after>` over Server-Sent Events (`mind::sse::Stream`), parsing every event's
    /// JSON payload inside `self.parser` (`MC-11.11`), and handing each `EventItem` to `on_event` (return `false` to stop).
    #[inline(never)]
    fn stream_events(
        &mut self,
        after: u64,
        timeout_s: Option<u64>,
        on_event: &mut dyn FnMut(&mut Self, EventItem) -> Result<bool, Fail>,
    ) -> Result<StreamEnd, Fail> {
        let deadline_ms = timeout_s.map(|s| now_ms() + (s as usize).saturating_mul(1000));
        let mut tok = match self.token {
            Some(t) => t,
            None => self.login()?,
        };

        for attempt in 0..2 {
            let addr = resolve_server(&self.cfg.host, self.cfg.address, self.cfg.port)?;
            let mut path = format!("/mmp/1/events?after={after}&mode=sse");
            if let Some(sec) = timeout_s {
                let wait_ms = sec.saturating_mul(1000).min(25_000);
                path.push_str(&format!("&wait_ms={wait_ms}"));
            }
            let url_text = format!("https://{}:{}{}", self.cfg.host, self.cfg.port, path);
            let url = Url::parse(&url_text).map_err(|_| Fail(EXIT_USAGE, String::from("invalid events URL")))?;
            let auth = format!("Bearer {}", hex(&tok));
            match self.read_open_sse(addr, &url, &auth, deadline_ms, on_event) {
                Err(Fail(EXIT_SERVER, msg)) if attempt == 0 && msg.contains("(401 ") => {
                    tok = self.login()?;
                    continue;
                }
                other => return other,
            }
        }
        unreachable!()
    }

    #[inline(never)]
    fn read_open_sse(
        &mut self,
        addr: u32,
        url: &Url,
        auth: &str,
        deadline_ms: Option<usize>,
        on_event: &mut dyn FnMut(&mut Self, EventItem) -> Result<bool, Fail>,
    ) -> Result<StreamEnd, Fail> {
        let session = open_tls_session(&self.cfg.host, addr, self.cfg.port, self.cfg.pin.as_ref())?;
        let mut stream_conn = Box::new(Connection::new(Link::stream(session, deadline_ms)));
        let headers = [("Accept", "text/event-stream"), ("Authorization", auth)];
        let mut sse_stream = sse::Stream::new(SSE_EVENT_MAX);
        let mut chunk = [0u8; 1024];
        let mut pending_events: Vec<sse::Event> = Vec::new();

        let (interrupted, timed_out, stopped) = {
            let mut resp = stream_conn
                .request(Method::Get, url, &headers, None, &mut self.parser.session, true)
                .map_err(|e| Fail(EXIT_NET, format!("SSE request: {e:?}")))?;
            if resp.status != 200 {
                let mut err_bytes = Vec::new();
                while let Ok(n) = resp.read(&mut chunk) {
                    if n == 0 || err_bytes.len() + n > PARSED_MAX {
                        break;
                    }
                    err_bytes.extend_from_slice(&chunk[..n]);
                }
                let val = self.parser.parse_json(&err_bytes).unwrap_or(Value::Null);
                return Err(server_refusal(resp.status, &val));
            }
            let mut stop_now = false;
            loop {
                let n = match resp.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) => return Err(Fail(EXIT_NET, format!("SSE read: {e:?}"))),
                };
                sse_stream
                    .feed(&chunk[..n], &mut |ev| {
                        pending_events.push(ev);
                        true
                    })
                    .map_err(|_| Fail(EXIT_NET, String::from("SSE event exceeded size limit")))?;

                for raw_ev in pending_events.drain(..) {
                    let val = self.parser.parse_json(raw_ev.data.as_bytes())?;
                    let item = decode_sse_value(&raw_ev.kind, &raw_ev.id, &val)
                        .map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
                    if !on_event(self, item)? {
                        stop_now = true;
                        break;
                    }
                }
                if stop_now {
                    break;
                }
            }
            drop(resp);
            let link = stream_conn.transport();
            (link.interrupted, link.timed_out, stop_now)
        };

        if stopped {
            Ok(StreamEnd::Completed)
        } else if interrupted {
            Ok(StreamEnd::Interrupted)
        } else if timed_out || deadline_ms.is_some_and(|d| now_ms() >= d) {
            Ok(StreamEnd::TimedOut)
        } else {
            Ok(StreamEnd::Closed)
        }
    }
}

enum StreamEnd {
    Completed,
    Interrupted,
    TimedOut,
    Closed,
}

fn server_refusal(status: u16, v: &Value) -> Fail {
    if let Ok(err) = ErrorResponse::decode_value(v) {
        let mut msg = format!("refused ({status} {}): {}", err.error, cli::sanitize_display(&err.detail));
        if let Some(sec) = err.retry_after_s {
            msg.push_str(&format!(" (retry after {sec} s)"));
        }
        return Fail(EXIT_SERVER, msg);
    }
    Fail(EXIT_SERVER, format!("server refused request with HTTP {status}"))
}

fn read_invite_file(path: &str) -> Result<String, Fail> {
    let file = mind::fs::File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    if file.size() == 0 || file.size() > 1024 {
        return Err(Fail(
            EXIT_USAGE,
            format!("{path}: invite file must be 1..=1024 bytes"),
        ));
    }
    let mut buf = alloc::vec![0u8; file.size()];
    let n = file.read_at(0, &mut buf).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let text = core::str::from_utf8(&buf[..n])
        .map_err(|_| Fail(EXIT_USAGE, format!("{path}: invite file is not UTF-8")))?
        .trim();
    mmp::validate_invite_token(text).map_err(|e| Fail(EXIT_USAGE, format!("{path}: {e}")))?;
    Ok(String::from(text))
}

fn read_message_stdin() -> Result<String, Fail> {
    if mind::io::has_input() {
        let mut raw = Vec::new();
        mind::io::read_to_end(&mut raw).map_err(|e| Fail(EXIT_STATE, format!("stdin: {e:?}")))?;
        let text = core::str::from_utf8(&raw).map_err(|_| Fail(EXIT_USAGE, String::from("input is not valid UTF-8")))?;
        return Ok(cli::normalize_input_text(text));
    }
    // Interactive console line fallback when not piped: Enter sends, Esc cancels.
    let mut line = String::new();
    loop {
        let Some(key) = mind::input::wait_key(60_000) else {
            return Err(Fail(EXIT_TIMEOUT, String::from("timed out waiting for console text")));
        };
        if mind::input::is_escape(key) {
            return Err(Fail(EXIT_USAGE, String::from("cancelled at console")));
        }
        match key.code() {
            mind::keys::Code::Enter => {
                mind::println!("");
                return Ok(line);
            }
            mind::keys::Code::Backspace => {
                if line.pop().is_some() {
                    mind::print!("\u{8} \u{8}");
                }
            }
            _ => {
                if let Some(ch) = key.char() {
                    if (ch as u32) >= 0x20 || ch == '\t' {
                        line.push(ch);
                        mind::print!("{ch}");
                    }
                }
            }
        }
    }
}

fn do_register(
    server: ServerEndpoint,
    account: String,
    invite_file: String,
    pin: Option<[u8; 32]>,
) -> Result<(), Fail> {
    mmp::validate_account_name(&account).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    ensure_own()?;
    let invite = read_invite_file(&invite_file)?;
    let key = load_or_create_key(&account)?;
    let cfg = AccountConfig {
        account: account.clone(),
        host: server.host,
        address: server.address,
        port: server.port,
        pin,
    };
    let mut client = Client {
        cfg: cfg.clone(),
        key,
        token: None,
        conn: None,
        parser: IsolatedParser::new(),
    };
    let req = RegisterRequest {
        account: account.clone(),
        public_key: client.key.verifying_key().to_bytes(),
        invite,
    };
    let (status, val) = client.raw_call(Method::Post, "/mmp/1/register", None, req.encode().as_bytes())?;
    if !matches!(status, 200 | 201) {
        return Err(server_refusal(status, &val));
    }
    let resp = RegisterResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    save_account_config(&cfg)?;
    let _ = client.login()?;
    mind::println!(
        "registered {} on {}:{} (key {})\nNOTE: {}",
        resp.account,
        cfg.host,
        cfg.port,
        &hex(&resp.public_key)[..16],
        STAGE1_DISCLAIMER
    );
    Ok(())
}

fn read_text_file(path: &str) -> Result<String, Fail> {
    let file = mind::fs::File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    if file.size() > TEXT_MAX {
        return Err(Fail(
            EXIT_USAGE,
            format!("message is {} bytes, over the {TEXT_MAX}-byte limit", file.size()),
        ));
    }
    let mut buf = alloc::vec![0u8; file.size()];
    let n = file.read_at(0, &mut buf).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_USAGE, format!("{path}: file is not valid UTF-8")))?;
    Ok(cli::normalize_input_text(text))
}

fn do_send(
    account: &str,
    to_raw: &str,
    text_opt: Option<&str>,
    text_file: Option<&str>,
    client_id_opt: Option<String>,
) -> Result<(), Fail> {
    let to = Target::parse(to_raw).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let body_text = match (text_opt, text_file) {
        (_, Some(path)) => read_text_file(path)?,
        (Some("-"), None) => read_message_stdin()?,
        (Some(t), None) => cli::normalize_input_text(t),
        (None, None) => return Err(Fail(EXIT_USAGE, String::from("missing message text"))),
    };
    if body_text.is_empty() {
        return Err(Fail(EXIT_USAGE, String::from("message text must not be empty")));
    }
    if body_text.len() > TEXT_MAX {
        return Err(Fail(
            EXIT_USAGE,
            format!("message is {} bytes, over the {TEXT_MAX}-byte limit", body_text.len()),
        ));
    }
    mmp::validate_text(&body_text).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;

    let client_id = match client_id_opt {
        Some(id) => {
            mmp::validate_client_id(&id).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
            id
        }
        None => {
            let mut rnd = [0u8; 16];
            if !mind::random::fill(&mut rnd) {
                return Err(Fail(EXIT_STATE, String::from("no random bytes for client_id")));
            }
            hex(&rnd)
        }
    };

    let mut client = Client::open(account)?;
    let _ = client.ensure_conn()?;
    let req = SendMessageRequest {
        to: to.clone(),
        client_id,
        text: body_text,
    };
    let (_, val) = client.authed_call(Method::Post, "/mmp/1/messages", req.encode().as_bytes(), &[200, 201])?;
    let resp = SendMessageResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    let dup = if resp.duplicate { " (duplicate stored once, MC-6.6)" } else { "" };
    mind::println!("sent #{} to {}{}", resp.seq, to.to_wire(), dup);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn do_read(
    account: &str,
    peer_raw: Option<String>,
    follow: bool,
    before: Option<u64>,
    limit: Option<usize>,
    max_events: Option<usize>,
    timeout_s: Option<u64>,
    no_mark: bool,
) -> Result<(), Fail> {
    let target_filter = match peer_raw.as_deref() {
        Some(p) => Some(Target::parse(p).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?),
        None => None,
    };
    let mut client = Client::open(account)?;

    if !follow {
        if let Some(peer) = &target_filter {
            let mut query = format!("/mmp/1/history?peer={}", cli::percent_encode_query(&peer.to_wire()));
            if let Some(b) = before {
                query.push_str(&format!("&before={b}"));
            }
            if let Some(l) = limit {
                query.push_str(&format!("&limit={l}"));
            }
            let (_, val) = client.authed_call(Method::Get, &query, b"", &[200])?;
            let hist = HistoryResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
            if hist.messages.is_empty() {
                mind::println!("(no messages)");
                return Ok(());
            }
            let mut cached_lines = Vec::with_capacity(hist.messages.len());
            let mut max_other_seq = 0u64;
            let mut max_event = read_after(account);
            for m in &hist.messages {
                max_event = max_event.max(m.event_id);
                if m.from != account {
                    max_other_seq = max_other_seq.max(m.seq);
                }
                let others: Vec<(u64, u64)> = hist
                    .marks
                    .iter()
                    .filter(|wm| wm.account != m.from)
                    .map(|wm| (wm.delivered_seq, wm.read_seq))
                    .collect();
                let line = cli::format_message_line(m.seq, &m.from, &m.text, &others);
                mind::println!("{line}");
                cached_lines.push(line);
            }
            append_history_cache(account, &cached_lines);
            write_after(account, max_event);

            if !no_mark && max_other_seq > 0 {
                let my_read = hist
                    .marks
                    .iter()
                    .find(|wm| wm.account == account)
                    .map_or(0, |wm| wm.read_seq);
                if max_other_seq > my_read {
                    let mk = MarkRequest {
                        peer: peer.clone(),
                        kind: MarkKind::Read,
                        up_to_seq: max_other_seq,
                    };
                    let _ = client.authed_call(Method::Post, "/mmp/1/marks", mk.encode().as_bytes(), &[200]);
                }
            }
            return Ok(());
        } else {
            // Pull pending events once via immediate poll (`wait_ms=0`), advance `seen`, and acknowledge `read`.
            let after = read_after(account);
            let path = format!("/mmp/1/events?after={after}&mode=poll&wait_ms=0");
            let (_, val) = client.authed_call(Method::Get, &path, b"", &[200])?;
            let batch = EventsBatch::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
            if batch.events.is_empty() {
                mind::println!("(no new events)");
                return Ok(());
            }
            let mut cached = Vec::new();
            let mut to_mark: Vec<(Target, u64)> = Vec::new();
            for ev in &batch.events {
                match ev {
                    EventItem::Message(m) => {
                        let line = cli::format_message_line(m.seq, &m.from, &m.text, &[]);
                        mind::println!("{} {line}", m.conversation);
                        cached.push(format!("{} {line}", m.conversation));
                        if !no_mark && m.from != account {
                            let peer = peer_target_from_message(account, m);
                            if let Some((_, seq)) = to_mark.iter_mut().find(|(p, _)| *p == peer) {
                                *seq = (*seq).max(m.seq);
                            } else {
                                to_mark.push((peer, m.seq));
                            }
                        }
                    }
                    EventItem::Mark(mk) => {
                        mind::println!(
                            "[mark] {} {} up to #{} in {}",
                            mk.by,
                            mk.kind.as_str(),
                            mk.up_to_seq,
                            mk.conversation
                        );
                    }
                }
            }
            append_history_cache(account, &cached);
            write_after(account, batch.last_event_id);
            for (peer, seq) in to_mark {
                let mk = MarkRequest { peer, kind: MarkKind::Read, up_to_seq: seq };
                let _ = client.authed_call(Method::Post, "/mmp/1/marks", mk.encode().as_bytes(), &[200]);
            }
            return Ok(());
        }
    }

    // `--follow`: stream live Server-Sent Events (`text/event-stream`).
    let filter_conv = match &target_filter {
        Some(t) => Some(conversation_id(account, t).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?),
        None => None,
    };
    let after = read_after(account);
    let mut seen_count = 0usize;
    let _ = client.stream_events(after, timeout_s, &mut |cl, item| {
        let ev_id = item.event_id();
        write_after(account, ev_id);
        match item {
            EventItem::Message(m) => {
                if filter_conv.as_ref().is_none_or(|c| c == &m.conversation) {
                    let line = cli::format_message_line(m.seq, &m.from, &m.text, &[]);
                    mind::println!("{line}");
                    append_history_cache(account, &[line]);
                    if !no_mark && m.from != account {
                        let peer = peer_target_from_message(account, &m);
                        let mk = MarkRequest {
                            peer,
                            kind: MarkKind::Read,
                            up_to_seq: m.seq,
                        };
                        let _ = cl.authed_call(Method::Post, "/mmp/1/marks", mk.encode().as_bytes(), &[200]);
                    }
                    seen_count += 1;
                }
            }
            EventItem::Mark(mk) => {
                if filter_conv.as_ref().is_none_or(|c| c == &mk.conversation) {
                    mind::println!("[mark] {} {} up to #{}", mk.by, mk.kind.as_str(), mk.up_to_seq);
                    seen_count += 1;
                }
            }
        }
        Ok(!max_events.is_some_and(|max| seen_count >= max))
    })?;
    Ok(())
}

fn peer_target_from_message(me: &str, m: &StoredMessage) -> Target {
    match &m.to {
        Target::Room(r) => Target::Room(r.clone()),
        Target::Account(a) => {
            if m.from != me {
                Target::Account(m.from.clone())
            } else {
                Target::Account(a.clone())
            }
        }
    }
}

fn do_wait(account: &str, peer_raw: Option<String>, timeout_s: Option<u64>) -> Result<(), Fail> {
    let mut client = Client::open(account)?;
    let filter_conv = match peer_raw.as_deref() {
        Some(p) => {
            let t = Target::parse(p).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
            Some(conversation_id(account, &t).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?)
        }
        None => None,
    };
    let after = read_after(account);
    let mut arrived: Option<StoredMessage> = None;

    let end = client.stream_events(after, timeout_s, &mut |_cl, item| {
        write_after(account, item.event_id());
        if let EventItem::Message(m) = item {
            if m.from != account && filter_conv.as_ref().is_none_or(|c| c == &m.conversation) {
                arrived = Some(m);
                return Ok(false);
            }
        }
        Ok(true)
    })?;

    if let Some(m) = arrived {
        let peer = peer_target_from_message(account, &m);
        let mk = MarkRequest {
            peer,
            kind: MarkKind::Delivered,
            up_to_seq: m.seq,
        };
        let _ = client.authed_call(Method::Post, "/mmp/1/marks", mk.encode().as_bytes(), &[200]);
        let line = cli::format_message_line(m.seq, &m.from, &m.text, &[]);
        append_history_cache(account, &[line.clone()]);
        mind::println!("{line}");
        return Ok(());
    }

    match end {
        StreamEnd::TimedOut => Err(Fail(EXIT_TIMEOUT, String::from("timed out waiting for a message"))),
        StreamEnd::Interrupted => Err(Fail(EXIT_TIMEOUT, String::from("wait interrupted"))),
        _ => Err(Fail(EXIT_NET, String::from("event stream closed before a message arrived"))),
    }
}

fn do_contacts(account: &str) -> Result<(), Fail> {
    let mut client = Client::open(account)?;
    let (_, val) = client.authed_call(Method::Get, "/mmp/1/contacts", b"", &[200])?;
    let resp = ContactsResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    if resp.contacts.is_empty() {
        mind::println!("(no contacts)");
    }
    for c in &resp.contacts {
        mind::println!("{:<16} {}", c.account, &hex(&c.public_key)[..16]);
    }
    Ok(())
}

fn do_add_contact(account: &str, contact: &str) -> Result<(), Fail> {
    mmp::validate_account_name(contact).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let mut client = Client::open(account)?;
    let req = ContactAddRequest { contact: String::from(contact) };
    let (_, val) = client.authed_call(Method::Post, "/mmp/1/contacts", req.encode().as_bytes(), &[200])?;
    let _ = ContactsResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    mind::println!("added contact {contact}");
    Ok(())
}

fn do_rooms(account: &str) -> Result<(), Fail> {
    let mut client = Client::open(account)?;
    let (_, val) = client.authed_call(Method::Get, "/mmp/1/rooms", b"", &[200])?;
    let resp = RoomsResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    if resp.rooms.is_empty() {
        mind::println!("(no rooms)");
    }
    for r in &resp.rooms {
        mind::println!("#{:<15} ({} members: {})", r.room, r.members.len(), r.members.join(", "));
    }
    Ok(())
}

fn do_room_create(account: &str, room: String, mut members: Vec<String>) -> Result<(), Fail> {
    mmp::validate_room_name(&room).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    if !members.iter().any(|m| m == account) {
        members.insert(0, String::from(account));
    }
    validate_members(&members).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let mut client = Client::open(account)?;
    let req = RoomCreateRequest { room, members };
    let (_, val) = client.authed_call(Method::Post, "/mmp/1/rooms", req.encode().as_bytes(), &[201])?;
    let info = RoomInfo::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    mind::println!("created room #{} ({} members: {})", info.room, info.members.len(), info.members.join(", "));
    Ok(())
}

fn tui_push_target(known: &mut Vec<String>, target_wire: &str) {
    if !target_wire.is_empty() && !known.iter().any(|k| k == target_wire) {
        known.push(String::from(target_wire));
    }
}

fn tui_unread_get(unread: &[(String, usize)], target: &str) -> usize {
    unread
        .iter()
        .find(|(t, _)| t == target)
        .map_or(0, |(_, n)| *n)
}

fn tui_unread_add(unread: &mut Vec<(String, usize)>, target: &str, delta: usize) {
    if let Some((_, n)) = unread.iter_mut().find(|(t, _)| t == target) {
        *n = n.saturating_add(delta);
    } else if delta > 0 {
        unread.push((String::from(target), delta));
    }
}

fn tui_unread_clear(unread: &mut Vec<(String, usize)>, target: &str) {
    unread.retain(|(t, _)| t != target);
}

fn tui_build_entries(known: &[String], unread: &[(String, usize)]) -> Vec<ui::ConvEntry> {
    known
        .iter()
        .map(|t| ui::ConvEntry {
            target: t.clone(),
            label: None,
            unread: tui_unread_get(unread, t),
        })
        .collect()
}

fn tui_sync_directory(client: &mut Client, known: &mut Vec<String>) -> Result<(), Fail> {
    let (_, c_val) = client.authed_call(Method::Get, "/mmp/1/contacts", b"", &[200])?;
    let contacts = ContactsResponse::decode_value(&c_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    for c in &contacts.contacts {
        tui_push_target(known, &c.account);
    }
    let (_, r_val) = client.authed_call(Method::Get, "/mmp/1/rooms", b"", &[200])?;
    let rooms = RoomsResponse::decode_value(&r_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    for r in &rooms.rooms {
        tui_push_target(known, &format!("#{}", r.room));
    }
    Ok(())
}

fn tui_poll_events(
    client: &mut Client,
    account: &str,
    known: &mut Vec<String>,
    unread: &mut Vec<(String, usize)>,
    active_target: Option<&str>,
) -> Result<(bool, usize), Fail> {
    let after = read_after(account);
    let path = format!("/mmp/1/events?after={after}&mode=poll&wait_ms=0");
    let (_, val) = client.authed_call(Method::Get, &path, b"", &[200])?;
    let batch = EventsBatch::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    if batch.events.is_empty() {
        return Ok((false, 0));
    }
    let active_conv = active_target
        .and_then(|w| Target::parse(w).ok())
        .and_then(|t| conversation_id(account, &t).ok());
    let mut active_dirty = false;
    let mut to_deliver: Vec<(Target, u64)> = Vec::new();
    for ev in &batch.events {
        match ev {
            EventItem::Message(m) => {
                let peer = peer_target_from_message(account, m);
                let peer_wire = peer.to_wire();
                tui_push_target(known, &peer_wire);
                if active_conv.as_deref() == Some(m.conversation.as_str()) {
                    active_dirty = true;
                } else if m.from != account {
                    tui_unread_add(unread, &peer_wire, 1);
                    if let Some((_, seq)) = to_deliver.iter_mut().find(|(p, _)| *p == peer) {
                        *seq = (*seq).max(m.seq);
                    } else {
                        to_deliver.push((peer, m.seq));
                    }
                }
            }
            EventItem::Mark(mk) => {
                if active_conv.as_deref() == Some(mk.conversation.as_str()) {
                    active_dirty = true;
                }
            }
        }
    }
    write_after(account, batch.last_event_id);
    for (peer, seq) in to_deliver {
        let mk = MarkRequest {
            peer,
            kind: MarkKind::Delivered,
            up_to_seq: seq,
        };
        let _ = client.authed_call(Method::Post, "/mmp/1/marks", mk.encode().as_bytes(), &[200]);
    }
    Ok((active_dirty, batch.events.len()))
}

fn tui_load_conversation(
    client: &mut Client,
    account: &str,
    target_wire: &str,
    unread: &mut Vec<(String, usize)>,
) -> Result<Vec<ui::ChatMessage>, Fail> {
    let peer = Target::parse(target_wire).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let query = format!("/mmp/1/history?peer={}&limit=100", cli::percent_encode_query(&peer.to_wire()));
    let (_, val) = client.authed_call(Method::Get, &query, b"", &[200])?;
    let hist = HistoryResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;

    let mut max_other_seq = 0u64;
    let mut max_event = read_after(account);
    let mut rows = Vec::with_capacity(hist.messages.len());
    for m in &hist.messages {
        max_event = max_event.max(m.event_id);
        if m.from != account {
            max_other_seq = max_other_seq.max(m.seq);
        }
        let others: Vec<(u64, u64)> = hist
            .marks
            .iter()
            .filter(|wm| wm.account != m.from)
            .map(|wm| (wm.delivered_seq, wm.read_seq))
            .collect();
        let mark = if others.is_empty() {
            ui::DeliveryMark::None
        } else if others.iter().all(|&(_, r)| r >= m.seq) {
            ui::DeliveryMark::Read
        } else if others.iter().all(|&(d, _)| d >= m.seq) {
            ui::DeliveryMark::Delivered
        } else {
            ui::DeliveryMark::None
        };
        rows.push(ui::ChatMessage::simple(
            m.seq,
            m.from.clone(),
            ui::format_utc_hm(m.timestamp_s),
            m.text.clone(),
            mark,
        ));
    }
    write_after(account, max_event);
    tui_unread_clear(unread, target_wire);

    if max_other_seq > 0 {
        let my_read = hist
            .marks
            .iter()
            .find(|wm| wm.account == account)
            .map_or(0, |wm| wm.read_seq);
        if max_other_seq > my_read {
            let mk = MarkRequest {
                peer,
                kind: MarkKind::Read,
                up_to_seq: max_other_seq,
            };
            let _ = client.authed_call(Method::Post, "/mmp/1/marks", mk.encode().as_bytes(), &[200]);
        }
    }
    Ok(rows)
}

fn do_tui(info: &'static BootInfo, account: &str) -> Result<(), Fail> {
    if !mind::windowed::requested() {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(
            EXIT_USAGE,
            String::from("msg (TUI) opens a window in wm: start wm, open the shell window (Ctrl+Alt+F5), and run msg there"),
        ));
    }
    let Some(mut term) = tui::Terminal::open(info, "msg") else {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(EXIT_STATE, String::from("window broker gave no window")));
    };
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        mind::println!("msg: no window manager shows its window: start wm, then run msg in the shell's window there (Ctrl+Alt+F5)");
        mind::sys::call(SYSCALL_EXIT, 1, 0);
        unreachable!();
    }

    let mut client = Client::open(account)?;
    let label = format!("{}@{}:{}", client.cfg.account, client.cfg.host, client.cfg.port);
    let badge = String::from("TLS 1.3 | Stage 1: NO E2EE (MC-12.3)");
    let mut screen = ui::ChatScreen::new(label, badge);

    let draw = |term: &mut tui::Terminal, screen: &mut ui::ChatScreen| {
        let cursor = {
            let mut grid = term.grid();
            screen.draw(&mut grid, &tui::DARK)
        };
        term.set_cursor(cursor);
        term.present();
    };

    screen.status = String::from("Connecting and syncing conversations…");
    draw(&mut term, &mut screen);

    let mut known_targets: Vec<String> = Vec::new();
    let mut unread: Vec<(String, usize)> = Vec::new();

    if let Err(Fail(_, why)) = tui_sync_directory(&mut client, &mut known_targets) {
        screen.status = why;
    }
    if let Err(Fail(_, why)) = tui_poll_events(&mut client, account, &mut known_targets, &mut unread, None) {
        screen.status = why;
    }
    screen.set_conversations(tui_build_entries(&known_targets, &unread), None);
    if let Some(active) = screen.active_target().map(String::from) {
        match tui_load_conversation(&mut client, account, &active, &mut unread) {
            Ok(msgs) => {
                screen.set_messages(msgs, true);
                screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&active));
                screen.status = format!("Connected as {account} ({} chats)", screen.conversations.len());
            }
            Err(Fail(_, why)) => screen.status = why,
        }
    } else if screen.status.starts_with("Connecting") {
        screen.status = format!("Connected as {account} (no chats yet — press 'o' to open peer or #room)");
    }
    draw(&mut term, &mut screen);

    let mut last_poll = now_ms();
    loop {
        if let Some(key) = mind::input::wait_key(250) {
            let action = screen.key(key);
            match action {
                ui::ChatAction::None => {}
                ui::ChatAction::Quit => return Ok(()),
                ui::ChatAction::SelectConversation(_) => {
                    if let Some(active) = screen.active_target().map(String::from) {
                        screen.status = format!("Loading {active}…");
                        draw(&mut term, &mut screen);
                        match tui_load_conversation(&mut client, account, &active, &mut unread) {
                            Ok(msgs) => {
                                screen.set_messages(msgs, true);
                                screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&active));
                                screen.status = format!("Viewing {active} ({} messages)", screen.messages.len());
                            }
                            Err(Fail(_, why)) => screen.status = why,
                        }
                    }
                }
                ui::ChatAction::OpenConversation(raw_target) => match Target::parse(&raw_target) {
                    Ok(t) => {
                        let wire = t.to_wire();
                        if let Target::Account(ref peer_acc) = t {
                            let req = ContactAddRequest { contact: peer_acc.clone() };
                            let _ = client.authed_call(Method::Post, "/mmp/1/contacts", req.encode().as_bytes(), &[200]);
                        }
                        tui_push_target(&mut known_targets, &wire);
                        screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&wire));
                        match tui_load_conversation(&mut client, account, &wire, &mut unread) {
                            Ok(msgs) => {
                                screen.set_messages(msgs, true);
                                screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&wire));
                                screen.focus = ui::ChatFocus::Compose;
                                screen.status = format!("Opened {wire}");
                            }
                            Err(Fail(_, why)) => screen.status = why,
                        }
                    }
                    Err(e) => {
                        screen.status = format!("Invalid target '{raw_target}': {e}");
                    }
                },
                ui::ChatAction::Send(body_text) => {
                    let Some(active) = screen.active_target().map(String::from) else {
                        screen.status = String::from("Open or select a conversation first ('o')");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    if let Err(e) = mmp::validate_text(&body_text) {
                        screen.status = format!("Invalid message: {e}");
                        draw(&mut term, &mut screen);
                        continue;
                    }
                    let Ok(to) = Target::parse(&active) else {
                        screen.status = format!("Invalid target '{active}'");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    let mut rnd = [0u8; 16];
                    if !mind::random::fill(&mut rnd) {
                        screen.status = String::from("No random bytes for client_id");
                        draw(&mut term, &mut screen);
                        continue;
                    }
                    screen.status = format!("Sending to {active}…");
                    draw(&mut term, &mut screen);
                    let req = SendMessageRequest {
                        to,
                        client_id: hex(&rnd),
                        text: body_text,
                    };
                    match client.authed_call(Method::Post, "/mmp/1/messages", req.encode().as_bytes(), &[200, 201]) {
                        Ok((_, val)) => match SendMessageResponse::decode_value(&val) {
                            Ok(resp) => {
                                if let Ok(msgs) = tui_load_conversation(&mut client, account, &active, &mut unread) {
                                    screen.set_messages(msgs, true);
                                }
                                screen.status = format!("Sent #{} to {active}", resp.seq);
                            }
                            Err(e) => screen.status = format!("Server response error: {e}"),
                        },
                        Err(Fail(_, why)) => screen.status = why,
                    }
                }
                ui::ChatAction::Refresh => {
                    screen.status = String::from("Refreshing…");
                    draw(&mut term, &mut screen);
                    let keep = screen.active_target().map(String::from);
                    let _ = tui_sync_directory(&mut client, &mut known_targets);
                    let _ = tui_poll_events(&mut client, account, &mut known_targets, &mut unread, keep.as_deref());
                    screen.set_conversations(tui_build_entries(&known_targets, &unread), keep.as_deref());
                    if let Some(active) = screen.active_target().map(String::from) {
                        if let Ok(msgs) = tui_load_conversation(&mut client, account, &active, &mut unread) {
                            screen.set_messages(msgs, false);
                            screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&active));
                        }
                    }
                    screen.status = String::from("Refreshed");
                }
                ui::ChatAction::SendDocument { .. }
                | ui::ChatAction::DownloadFile { .. }
                | ui::ChatAction::ActivateButton { .. } => {}
            }
            last_poll = now_ms();
            draw(&mut term, &mut screen);
        } else {
            let mut need_draw = mind::windowed::resize_pending();
            if now_ms().saturating_sub(last_poll) >= 1500 {
                last_poll = now_ms();
                let keep = screen.active_target().map(String::from);
                if let Ok((active_dirty, count)) =
                    tui_poll_events(&mut client, account, &mut known_targets, &mut unread, keep.as_deref())
                {
                    if count > 0 {
                        screen.set_conversations(tui_build_entries(&known_targets, &unread), keep.as_deref());
                        if active_dirty {
                            if let Some(ref active) = keep {
                                let at_bottom = screen.scroll_from_bottom == 0;
                                if let Ok(msgs) = tui_load_conversation(&mut client, account, active, &mut unread) {
                                    screen.set_messages(msgs, at_bottom);
                                    screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(active));
                                }
                            }
                        }
                        need_draw = true;
                    }
                }
            }
            if need_draw {
                draw(&mut term, &mut screen);
            }
        }
    }
}

fn execute(info: &'static BootInfo) -> Result<(), Fail> {
    let words = match cli::split(mind::process::args_str()) {
        Ok(w) => w,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(Fail(EXIT_USAGE, String::from(e)));
        }
    };
    let (acc_override, cmd) = match cli::parse_args(&words) {
        Ok(parsed) => parsed,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(Fail(EXIT_USAGE, e));
        }
    };
    if !matches!(cmd, Command::Tui) {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
    }
    match cmd {
        Command::Help => {
            mind::println!("{USAGE}");
            Ok(())
        }
        Command::Tui => {
            let acc = match active_account(acc_override.as_deref()) {
                Ok(a) => a,
                Err(f) => {
                    let _ = mind::ipc::drop_cap(SLOT_WINDOW);
                    return Err(f);
                }
            };
            do_tui(info, &acc)
        }
        Command::Register {
            server,
            account,
            invite_file,
            pin,
        } => do_register(server, account, invite_file, pin),
        Command::Send {
            to,
            text,
            text_file,
            client_id,
        } => {
            let acc = active_account(acc_override.as_deref())?;
            do_send(&acc, &to, text.as_deref(), text_file.as_deref(), client_id)
        }
        Command::Read {
            peer,
            follow,
            before,
            limit,
            max_events,
            timeout_s,
            no_mark,
        } => {
            let acc = active_account(acc_override.as_deref())?;
            do_read(&acc, peer, follow, before, limit, max_events, timeout_s, no_mark)
        }
        Command::Contacts => {
            let acc = active_account(acc_override.as_deref())?;
            do_contacts(&acc)
        }
        Command::Add { contact } => {
            let acc = active_account(acc_override.as_deref())?;
            do_add_contact(&acc, &contact)
        }
        Command::Rooms => {
            let acc = active_account(acc_override.as_deref())?;
            do_rooms(&acc)
        }
        Command::RoomCreate { room, members } => {
            let acc = active_account(acc_override.as_deref())?;
            do_room_create(&acc, room, members)
        }
        Command::Wait { peer, timeout_s } => {
            let acc = active_account(acc_override.as_deref())?;
            do_wait(&acc, peer, timeout_s)
        }
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("msg — MIND Core's micro-messenger client over mmp/1 and TLS 1.3 (950-COM-0003, 950-COM-0009).\nNOTE: Stage 1 uses TLS 1.3 transport without end-to-end encryption; the server operator can read messages (MC-12.3).\nUsage: msg [--account NAME] [register | send | read [--follow] | contacts | add | rooms [create] | wait]\nExit statuses: 0 ok, 2 usage/bounds, 3 local state/file/keystore, 4 network policy denied (MC-11.6), 5 certificate/pin refused, 6 transport, 7 timeout, 8 server refusal.");
    let code = match execute(info) {
        Ok(()) => OK,
        Err(Fail(code, why)) => {
            mind::println!("msg: {why}");
            code
        }
    };
    mind::process::exit_with(code as u32);
}
