#![no_std]
#![no_main]
// tgtxt (253-COM-0007; issues/253-telegram-and-whatsapp-text-client.md stage 1): MIND Core console Telegram Bot API
// client over HTTPS / TLS 1.3.
//
// Authority (MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11):
// - flow grant only for the configured Bot API host and port (SLOT_NETWORK; default api.telegram.org:443);
// - launcher's TLS 1.3 client badged BADGE_TLS_NO_DEVICE (SLOT_TLS), verified against tlsroots.pem or SPKI pin;
// - own directory (SLOT_OWN, 000-KRN-0170) for non-secret config, persisted update_offset, and known chats;
// - keystore secrets (SLOT_SECRETS, 000-NET-0045) for the bot token, never accepted on argv and redacted everywhere;
// - isolated per-session `parse` helper (SLOT_PARSE / Endpoint::LOADER, 109-NET-0010) for all HTTP response heads and
//   Bot API JSON payloads (MC-11.11);
// - user file write capability (SLOT_FILE) activated only during `get-file` downloads into ram: or data/.
extern crate alloc;

mod cli;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cli::{
    BotConfig, Command, KnownChat, ServerEndpoint, EXIT_CERT, EXIT_DENIED, EXIT_NET, EXIT_SERVER, EXIT_STATE,
    EXIT_TIMEOUT, EXIT_USAGE, OK, STAGE1_DISCLAIMER, USAGE,
};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK, SLOT_PARSE, SLOT_SECRETS, SLOT_SHELL, SLOT_TLS,
};
use mind::fs::File;
use mind::http::{self, Connection, Method, Source, Transport, Url};
use mind::idl::codec::List;
use mind::idl::{keystore, parse, shell, socket};
use mind::ipc::Endpoint;
use mind::json::Kind;
use mind::telegram::{
    self, BotApiError, BotUser, ChatTarget, TgJson, TgJsonNode, TgMedia, TgMessage, UpdatesBatch,
};
use mind::tls;

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_NETWORK
        | REQUEST_PARSE
        | REQUEST_TLS
        | REQUEST_SECRETS
        | REQUEST_OWN
        | REQUEST_FILES
        | REQUEST_SECRET_LINE
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SHARED_PARSE: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);

const CONNECT_MS: u32 = 10_000;
const CALL_IDLE_MS: usize = 20_000;
const PARSED_JSON_MAX: usize = 16_384; // parse.wit `json` input limit
const MAX_STDIN_TEXT: usize = 32_768;
const MAX_DOWNLOAD_BYTES: u64 = 32 * 1024 * 1024;

struct Fail(i32, String);

fn now_ms() -> usize {
    mind::time::uptime_ms()
}

fn unix_now_utc() -> Option<u64> {
    mind::rtc::local_now_in(mind::rtc::Zone::UTC)
        .map(|(days, secs)| 946_684_800u64 + days as u64 * 86_400 + secs as u64)
}

fn wipe_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe { core::ptr::write_volatile(b, 0) };
    }
}

fn wipe_string(mut s: String) {
    unsafe {
        wipe_bytes(s.as_bytes_mut());
    }
    drop(s);
}

fn token_slot_name(account: &str) -> String {
    format!("tg.{account}")
}

struct TlsLink {
    session: u32,
    idle_ms: usize,
    interruptible: bool,
    interrupted: bool,
}

impl TlsLink {
    fn new(session: u32, idle_ms: usize, interruptible: bool) -> Self {
        Self {
            session,
            idle_ms,
            interruptible,
            interrupted: false,
        }
    }
}

impl Transport for TlsLink {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0usize, now_ms() + self.idle_ms);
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
        let (until, cap) = (now_ms() + self.idle_ms, buffer.len().min(4096));
        loop {
            match tls::receive(TLS, self.session, cap as u32, &mut buffer[..cap]) {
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
            }
            if now_ms() >= until {
                return Err(http::Error::Transport);
            }
            mind::time::sleep(10);
        }
    }
}

impl Drop for TlsLink {
    fn drop(&mut self) {
        let _ = tls::close(TLS, self.session);
    }
}

fn resolve_host(host: &str, address: Option<u32>, port: u16) -> Result<u32, Fail> {
    if let Some(ip) = address {
        return Ok(ip);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(ip)) => Ok(ip),
        Ok(Err(socket::Error::Denied)) => Err(Fail(
            EXIT_DENIED,
            format!("{host}:{port}: refused by the network policy (no flow grant for tgtxt, MC-11.6)"),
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
                format!("{host}:{port}: refused by the network policy (no flow grant for tgtxt, MC-11.6)"),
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
            pins.push(tls::Pin {
                kind: tls::PinKind::Spki,
                digest,
            });
            tls::connect_pins(TLS, session, host, address, port, pins.as_slice(), CONNECT_MS)
        }
        None => tls::connect(TLS, session, host, address, port, false, CONNECT_MS),
    };
    match outcome {
        Ok(Ok(_)) => Ok(session),
        other => {
            let _ = tls::close(TLS, session);
            match other {
                Ok(Err(tls::Error::Denied)) => Err(Fail(
                    EXIT_DENIED,
                    format!("{host}:{port}: refused by the network policy (no flow grant for tgtxt, MC-11.6)"),
                )),
                Ok(Err(tls::Error::Certificate)) => Err(Fail(
                    EXIT_CERT,
                    format!("{host}:{port}: server TLS certificate or SPKI pin refused"),
                )),
                Ok(Err(tls::Error::Timeout)) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS connect timed out"))),
                Ok(Err(e)) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS failed ({e:?})"))),
                Err(e) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS IPC failed ({e:?})"))),
                Ok(Ok(_)) => unreachable!(),
            }
        }
    }
}

// ============================================================================
// Isolated `parse` helper session (`109-NET-0010`, `MC-11.11`)
// ============================================================================

struct IsolatedParser {
    session: mind::parse::Session,
}

enum ParseIpcErr {
    Ipc,
    Malformed,
}

impl IsolatedParser {
    fn new() -> Self {
        Self {
            session: mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE),
        }
    }

    fn endpoint(&self) -> Endpoint {
        self.session.endpoint()
    }

    fn restart_if_own(&mut self) {
        if self.session.pid().is_some() {
            self.session = mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE);
        }
    }

    #[inline(never)]
    fn parse_json(&mut self, body: &[u8]) -> Result<TgJson, Fail> {
        if body.len() > PARSED_JSON_MAX {
            return Err(Fail(
                EXIT_NET,
                format!(
                    "server JSON is {} bytes, over parse service's {PARSED_JSON_MAX}-byte bound",
                    body.len()
                ),
            ));
        }
        for attempt in 0..2 {
            match parse_json_nodes(self.session.endpoint(), body) {
                Ok(nodes) => {
                    return TgJson::from_nodes(nodes)
                        .map_err(|e| Fail(EXIT_NET, format!("malformed Bot API JSON ({e:?})")))
                }
                Err(ParseIpcErr::Ipc) if attempt == 0 => {
                    self.restart_if_own();
                    continue;
                }
                Err(ParseIpcErr::Ipc) => return Err(Fail(EXIT_NET, String::from("parse service unreachable"))),
                Err(ParseIpcErr::Malformed) => {
                    return Err(Fail(EXIT_NET, String::from("parse service refused malformed JSON")))
                }
            }
        }
        Err(Fail(EXIT_NET, String::from("parse service unreachable")))
    }
}

#[inline(never)]
fn parse_json_nodes(ep: Endpoint, body: &[u8]) -> Result<Vec<TgJsonNode>, ParseIpcErr> {
    let mut nodes = Vec::new();
    let mut start = 0u32;
    loop {
        let (total, got) = parse_json_page(ep, body, start, &mut nodes)?;
        start += got;
        if start >= total || got == 0 {
            break;
        }
    }
    Ok(nodes)
}

#[inline(never)]
fn parse_json_page(
    ep: Endpoint,
    body: &[u8],
    start: u32,
    nodes: &mut Vec<TgJsonNode>,
) -> Result<(u32, u32), ParseIpcErr> {
    let page = match parse::json(ep, body, start) {
        Ok(Ok(p)) => p,
        Ok(Err(_)) => return Err(ParseIpcErr::Malformed),
        Err(_) => return Err(ParseIpcErr::Ipc),
    };
    for (i, v) in page.page.as_slice().iter().enumerate() {
        let kind = match v.kind {
            parse::JsonKind::Object => Kind::Object,
            parse::JsonKind::Array => Kind::Array,
            parse::JsonKind::String => Kind::String,
            parse::JsonKind::Number => Kind::Number,
            parse::JsonKind::True => Kind::True,
            parse::JsonKind::False => Kind::False,
            parse::JsonKind::Null => Kind::Null,
        };
        let text = if kind == Kind::String && v.text.as_str().len() > 508 {
            fetch_full_json_string(ep, body, start + i as u32, v.text.as_str())?
        } else {
            String::from(v.text.as_str())
        };
        nodes.push(TgJsonNode {
            kind,
            parent: (v.parent != u16::MAX).then_some(v.parent),
            key: String::from(v.key.as_str()),
            text,
        });
    }
    Ok((page.values, page.page.as_slice().len() as u32))
}

#[inline(never)]
fn fetch_full_json_string(ep: Endpoint, body: &[u8], index: u32, first: &str) -> Result<String, ParseIpcErr> {
    let mut text = String::from(first);
    loop {
        let piece = match parse::json_text(ep, body, index, text.len() as u32) {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(ParseIpcErr::Malformed),
            Err(_) => return Err(ParseIpcErr::Ipc),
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

// ============================================================================
// State & secret persistence (`SLOT_OWN` + `SLOT_SECRETS`)
// ============================================================================

fn ensure_own() -> Result<(), Fail> {
    if mind::fs::own::given() {
        Ok(())
    } else {
        Err(Fail(
            EXIT_STATE,
            String::from("no own data directory: run tgtxt by its program name"),
        ))
    }
}

fn resolve_active_account(override_name: Option<&str>) -> Result<String, Fail> {
    ensure_own()?;
    if let Some(name) = override_name {
        cli::validate_account_label(name).map_err(|e| Fail(EXIT_USAGE, e))?;
        return Ok(String::from(name));
    }
    let mut buf = [0u8; 64];
    let n = mind::fs::own::read("active", &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            String::from("no bot configured: run 'tgtxt setup [--token-file <path>]' first"),
        )
    })?;
    let name = core::str::from_utf8(&buf[..n])
        .map_err(|_| Fail(EXIT_STATE, String::from("corrupt active bot file")))?
        .trim();
    cli::validate_account_label(name).map_err(|e| Fail(EXIT_STATE, e))?;
    Ok(String::from(name))
}

fn load_bot_config(account: &str) -> Result<BotConfig, Fail> {
    ensure_own()?;
    let path = format!("{account}.conf");
    let mut buf = [0u8; 1024];
    let n = mind::fs::own::read(&path, &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            format!("bot profile '{account}' is not configured: run 'tgtxt setup' first"),
        )
    })?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_STATE, format!("{path} is not UTF-8")))?;
    cli::decode_bot_config(text).map_err(|e| Fail(EXIT_STATE, e))
}

fn save_bot_config(cfg: &BotConfig) -> Result<(), Fail> {
    ensure_own()?;
    let path = format!("{}.conf", cfg.account);
    mind::fs::own::write(&path, cli::encode_bot_config(cfg).as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    mind::fs::own::write("active", cfg.account.as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("active: {e:?}")))
}

fn read_update_offset(account: &str) -> Option<i64> {
    let path = format!("{account}.off");
    let mut buf = [0u8; 32];
    mind::fs::own::read(&path, &mut buf)
        .ok()
        .and_then(|n| core::str::from_utf8(&buf[..n]).ok()?.trim().parse::<i64>().ok())
}

fn write_update_offset(account: &str, offset: i64) -> Result<(), Fail> {
    let path = format!("{account}.off");
    mind::fs::own::write(&path, format!("{offset}\n").as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("failed persisting update_offset ({e:?})")))
}

fn load_known_chats(account: &str) -> Vec<KnownChat> {
    let path = format!("{account}.chats");
    let mut buf = alloc::vec![0u8; 8192];
    match mind::fs::own::read(&path, &mut buf) {
        Ok(n) => core::str::from_utf8(&buf[..n]).map(cli::decode_known_chats).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn save_known_chats(account: &str, chats: &[KnownChat]) {
    let path = format!("{account}.chats");
    let _ = mind::fs::own::write(&path, cli::encode_known_chats(chats).as_bytes());
}

fn record_message_chat(account: &str, msg: &TgMessage) {
    let mut chats = load_known_chats(account);
    let label = telegram::sanitize_inline_field(&msg.chat.display_name(), true);
    cli::upsert_known_chat(&mut chats, msg.chat.id, &msg.chat.kind, &label);
    save_known_chats(account, &chats);
}

fn acquire_token_input(token_file: Option<&str>, host: &str, out: &mut [u8]) -> Result<usize, Fail> {
    if let Some(path) = token_file {
        let f = File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
        let n = f
            .read_at(0, out)
            .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
        let mut len = n;
        while len > 0 && matches!(out[len - 1], b'\r' | b'\n' | b' ' | b'\t') {
            out[len - 1] = 0;
            len -= 1;
        }
        if len == 0 {
            return Err(Fail(EXIT_USAGE, format!("{path}: token file is empty")));
        }
        return Ok(len);
    }

    if mind::dev::cap_info(SLOT_SHELL).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_USAGE,
            String::from("no console secret line available (running in a script): supply --token-file <path>"),
        ));
    }
    let mut prompt = format!("TELEGRAM BOT TOKEN FOR {host}");
    let mut cut = prompt.len().min(80);
    while !prompt.is_char_boundary(cut) {
        cut -= 1;
    }
    prompt.truncate(cut);
    match shell::secret_line(Endpoint(SLOT_SHELL), &prompt, out) {
        Ok(Ok(n)) if n > 0 => Ok(n),
        Ok(Ok(_)) => Err(Fail(EXIT_USAGE, String::from("empty token entered"))),
        Ok(Err(shell::Error::Declined)) => Err(Fail(EXIT_USAGE, String::from("token prompt declined (Esc)"))),
        Ok(Err(e)) => Err(Fail(EXIT_STATE, format!("shell secret prompt failed ({e:?})"))),
        Err(e) => Err(Fail(EXIT_STATE, format!("shell secret IPC failed ({e:?})"))),
    }
}

fn load_token_string(account: &str) -> Result<String, Fail> {
    let slot = token_slot_name(account);
    let mut raw = [0u8; 256];
    let n = match keystore::secret_get(SECRETS, &slot, &mut raw) {
        Ok(Ok(n)) if n > 0 => n as usize,
        Ok(Err(keystore::Error::Missing)) => {
            return Err(Fail(
                EXIT_STATE,
                format!("no bot token for '{account}' in keystore: run 'tgtxt setup' first"),
            ))
        }
        other => {
            wipe_bytes(&mut raw);
            return Err(Fail(
                EXIT_STATE,
                format!("keystore refused token read ({:?})", other.map_err(|_| ())),
            ));
        }
    };
    let res = match core::str::from_utf8(&raw[..n]) {
        Ok(s) => {
            let tok = String::from(s.trim());
            match telegram::validate_bot_token(&tok) {
                Ok(()) => Ok(tok),
                Err(e) => {
                    wipe_string(tok);
                    Err(Fail(EXIT_STATE, format!("corrupt bot token in keystore: {}", e.as_str())))
                }
            }
        }
        Err(_) => Err(Fail(EXIT_STATE, String::from("bot token in keystore is not UTF-8"))),
    };
    wipe_bytes(&mut raw);
    res
}

// ============================================================================
// Bot API HTTPS Client with 429 `retry_after` handling & isolated `parse`
// ============================================================================

struct BotClient {
    ep: ServerEndpoint,
    pin: Option<[u8; 32]>,
    parser: IsolatedParser,
}

struct RawApiAnswer {
    status: u16,
    retry_after: Option<http::RetryAfter>,
    doc: TgJson,
}

impl BotClient {
    fn new(ep: ServerEndpoint, pin: Option<[u8; 32]>) -> Self {
        Self {
            ep,
            pin,
            parser: IsolatedParser::new(),
        }
    }

    fn from_config(cfg: &BotConfig) -> Self {
        Self::new(
            ServerEndpoint {
                host: cfg.host.clone(),
                address: cfg.address,
                port: cfg.port,
            },
            cfg.pin,
        )
    }

    fn connect_box(&self, idle_ms: usize, interruptible: bool) -> Result<Box<Connection<TlsLink>>, Fail> {
        let ip = resolve_host(&self.ep.host, self.ep.address, self.ep.port)?;
        let session = open_tls_session(&self.ep.host, ip, self.ep.port, self.pin.as_ref())?;
        Ok(Box::new(Connection::new(TlsLink::new(session, idle_ms, interruptible))))
    }

    fn authority_string(&self) -> String {
        if self.ep.port == 443 {
            self.ep.host.clone()
        } else {
            format!("{}:{}", self.ep.host, self.ep.port)
        }
    }

    /// Calls a JSON Bot API method once and parses both the HTTP head and JSON body in `IsolatedParser` (`MC-11.11`).
    #[inline(never)]
    fn call_json_once(
        &mut self,
        token: &str,
        method_name: &str,
        json_body: Option<&str>,
        idle_ms: usize,
        interruptible: bool,
    ) -> Result<Option<RawApiAnswer>, Fail> {
        let path = telegram::api_path(token, method_name)
            .map_err(|e| Fail(EXIT_USAGE, String::from(e.as_str())))?;
        let full_url = format!("https://{}{path}", self.authority_string());
        let mut conn = match self.connect_box(idle_ms, interruptible) {
            Ok(c) => c,
            Err(e) => {
                wipe_string(full_url);
                wipe_string(path);
                return Err(e);
            }
        };

        let parse_res = {
            let url = match Url::parse(&full_url) {
                Ok(u) => u,
                Err(_) => {
                    wipe_string(full_url);
                    wipe_string(path);
                    return Err(Fail(EXIT_USAGE, String::from("malformed Bot API URL")));
                }
            };
            let mut svc = mind::parse::Service(self.parser.endpoint());
            let (http_method, headers, mut slice_src);
            let resp_res = if let Some(b) = json_body {
                http_method = Method::Post;
                headers = [("Content-Type", "application/json")];
                slice_src = b.as_bytes();
                conn.request(
                    http_method,
                    &url,
                    &headers,
                    Some((slice_src.len() as u64, &mut slice_src)),
                    &mut svc,
                    false,
                )
            } else {
                conn.request(Method::Get, &url, &[], None, &mut svc, false)
            };
            match resp_res {
                Ok(mut resp) => {
                    let status = resp.status;
                    let retry_after = resp.head.retry_after;
                    match telegram::read_bounded_body(&mut resp, PARSED_JSON_MAX) {
                        Ok(bytes) => Ok(Some((status, retry_after, bytes))),
                        Err(http::Error::Closed) | Err(http::Error::Transport) if interruptible => Ok(None),
                        Err(http::Error::TooLarge) => Err(Fail(
                            EXIT_NET,
                            format!("Bot API response exceeded {PARSED_JSON_MAX}-byte bound"),
                        )),
                        Err(e) => Err(Fail(EXIT_NET, format!("Bot API body read failed ({e:?})"))),
                    }
                }
                Err(http::Error::Closed) | Err(http::Error::Transport) if interruptible => Ok(None),
                Err(e) => Err(Fail(
                    EXIT_NET,
                    telegram::redact_token(&format!("Bot API {method_name} HTTP error ({e:?})"), Some(token)),
                )),
            }
        };
        wipe_string(full_url);
        wipe_string(path);

        let Some((status, retry_after, bytes)) = parse_res? else {
            return Ok(None);
        };
        let doc = self.parser.parse_json(&bytes)?;
        Ok(Some(RawApiAnswer {
            status,
            retry_after,
            doc,
        }))
    }

    /// Calls a JSON Bot API method, automatically obeying one HTTP 429 `retry_after` backoff (`issues/253` §1).
    #[inline(never)]
    fn call_json_with_429<T>(
        &mut self,
        token: &str,
        method_name: &str,
        json_body: Option<&str>,
        decode: impl Fn(&TgJson, Option<&str>) -> Result<T, BotApiError>,
    ) -> Result<T, Fail> {
        for attempt in 0..2 {
            let ans = self
                .call_json_once(token, method_name, json_body, CALL_IDLE_MS, false)?
                .ok_or_else(|| Fail(EXIT_NET, String::from("connection closed")))?;
            match decode(&ans.doc, Some(token)) {
                Ok(val) => return Ok(val),
                Err(err) => {
                    if attempt == 0 && (ans.status == 429 || matches!(err, BotApiError::Api { error_code: 429, .. })) {
                        if let Some(secs) = telegram::backoff_seconds(Some(&err), ans.retry_after, unix_now_utc()) {
                            mind::println!("tgtxt: rate-limited (HTTP 429), waiting {secs} s before retry");
                            mind::time::sleep((secs as usize).saturating_mul(1000));
                            continue;
                        }
                    }
                    return Err(bot_api_fail(method_name, err, token));
                }
            }
        }
        Err(Fail(EXIT_SERVER, format!("{method_name}: rate limit persisted after retry")))
    }
}

fn bot_api_fail(method: &str, err: BotApiError, token: &str) -> Fail {
    match err {
        BotApiError::Api {
            error_code,
            description,
            ..
        } => Fail(
            EXIT_SERVER,
            telegram::redact_token(
                &format!("Bot API {method} refused ({error_code}): {description}"),
                Some(token),
            ),
        ),
        BotApiError::Malformed(why) => Fail(EXIT_NET, format!("malformed Bot API {method} response ({why})")),
    }
}

// ============================================================================
// Subcommands
// ============================================================================

#[inline(never)]
fn cmd_setup(
    account_override: Option<&str>,
    server: ServerEndpoint,
    token_file: Option<String>,
    pin: Option<[u8; 32]>,
) -> Result<(), Fail> {
    ensure_own()?;
    let mut tok_buf = [0u8; 256];
    let tok_len = acquire_token_input(token_file.as_deref(), &server.host, &mut tok_buf)?;
    let token = match core::str::from_utf8(&tok_buf[..tok_len]) {
        Ok(s) => String::from(s.trim()),
        Err(_) => {
            wipe_bytes(&mut tok_buf);
            return Err(Fail(EXIT_USAGE, String::from("bot token is not UTF-8")));
        }
    };
    if let Err(e) = telegram::validate_bot_token(&token) {
        wipe_bytes(&mut tok_buf);
        wipe_string(token);
        return Err(Fail(EXIT_USAGE, String::from(e.as_str())));
    }

    let mut client = BotClient::new(server.clone(), pin);
    let me: BotUser = match client.call_json_with_429(&token, "getMe", None, telegram::decode_get_me) {
        Ok(u) => u,
        Err(e) => {
            wipe_bytes(&mut tok_buf);
            wipe_string(token);
            return Err(e);
        }
    };

    let account = match account_override {
        Some(a) => {
            cli::validate_account_label(a).map_err(|e| Fail(EXIT_USAGE, e))?;
            String::from(a)
        }
        None => {
            let derived: String = me
                .username
                .bytes()
                .filter(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
                .take(20)
                .map(|b| b as char)
                .collect();
            if derived.is_empty() {
                String::from("bot")
            } else {
                derived
            }
        }
    };

    let slot = token_slot_name(&account);
    let put_res = keystore::secret_put(SECRETS, &slot, token.as_bytes());
    wipe_bytes(&mut tok_buf);
    wipe_string(token);
    match put_res {
        Ok(Ok(())) => {}
        other => {
            return Err(Fail(
                EXIT_STATE,
                format!("keystore refused token store ({:?})", other.map_err(|_| ())),
            ))
        }
    }

    let cfg = BotConfig {
        account: account.clone(),
        bot_id: me.id,
        bot_username: me.username.clone(),
        host: server.host,
        address: server.address,
        port: server.port,
        pin,
    };
    save_bot_config(&cfg)?;
    mind::println!(
        "tgtxt: configured bot @{} (id={}, profile '{}') on {}:{}",
        telegram::sanitize_inline_field(&me.username, true),
        me.id,
        cfg.account,
        cfg.host,
        cfg.port
    );
    mind::println!("tgtxt: {STAGE1_DISCLAIMER}");
    Ok(())
}

#[inline(never)]
fn cmd_me(account_override: Option<&str>) -> Result<(), Fail> {
    let account = resolve_active_account(account_override)?;
    let cfg = load_bot_config(&account)?;
    let token = load_token_string(&account)?;
    let mut client = BotClient::from_config(&cfg);
    let res = client.call_json_with_429(&token, "getMe", None, telegram::decode_get_me);
    wipe_string(token);
    let me = res?;
    mind::println!(
        "@{} (id={}, name=\"{}\", profile='{}')",
        telegram::sanitize_inline_field(&me.username, true),
        me.id,
        telegram::sanitize_inline_field(&me.first_name, true),
        cfg.account
    );
    Ok(())
}

#[inline(never)]
fn cmd_chats(account_override: Option<&str>) -> Result<(), Fail> {
    let account = resolve_active_account(account_override)?;
    let _cfg = load_bot_config(&account)?;
    let chats = load_known_chats(&account);
    if chats.is_empty() {
        mind::println!("(no known chats yet — run 'tgtxt read' after messaging the bot)");
        return Ok(());
    }
    for c in chats {
        mind::println!("{}\t{}\t{}", c.id, c.kind, c.label);
    }
    Ok(())
}

fn read_stdin_text() -> Result<String, Fail> {
    if !mind::io::has_input() {
        return Err(Fail(
            EXIT_USAGE,
            String::from("'-' given for message text, but no piped standard input was provided"),
        ));
    }
    let mut data = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        let n = mind::io::read(&mut chunk).map_err(|e| Fail(EXIT_STATE, format!("stdin: {e:?}")))?;
        if n == 0 {
            break;
        }
        if data.len() + n > MAX_STDIN_TEXT {
            return Err(Fail(EXIT_USAGE, String::from("piped message exceeds 32 KiB bound")));
        }
        data.extend_from_slice(&chunk[..n]);
    }
    let s = core::str::from_utf8(&data).map_err(|_| Fail(EXIT_USAGE, String::from("piped input is not UTF-8")))?;
    Ok(String::from(s.trim_end_matches(&['\r', '\n'][..])))
}

fn read_text_file(path: &str) -> Result<String, Fail> {
    let f = File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let sz = f.size();
    if sz > MAX_STDIN_TEXT {
        return Err(Fail(EXIT_USAGE, format!("{path}: exceeds 32 KiB text limit")));
    }
    let mut buf = alloc::vec![0u8; sz];
    let n = f
        .read_at(0, &mut buf)
        .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let s = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_USAGE, format!("{path} is not UTF-8")))?;
    Ok(String::from(s.trim_end_matches(&['\r', '\n'][..])))
}

#[inline(never)]
fn cmd_send(
    account_override: Option<&str>,
    chat_raw: &str,
    text_opt: Option<&str>,
    text_file: Option<&str>,
    reply_to: Option<i64>,
) -> Result<(), Fail> {
    let target = ChatTarget::parse(chat_raw).map_err(|e| Fail(EXIT_USAGE, String::from(e.as_str())))?;
    let text = match (text_opt, text_file) {
        (Some("-"), None) => read_stdin_text()?,
        (Some(t), None) => String::from(t),
        (None, Some(path)) => read_text_file(path)?,
        _ => return Err(Fail(EXIT_USAGE, String::from("missing message text"))),
    };
    let req_json = telegram::encode_send_message(&target, &text, reply_to)
        .map_err(|e| Fail(EXIT_USAGE, String::from(e.as_str())))?;

    let account = resolve_active_account(account_override)?;
    let cfg = load_bot_config(&account)?;
    let token = load_token_string(&account)?;
    let mut client = BotClient::from_config(&cfg);
    let res = client.call_json_with_429(&token, "sendMessage", Some(&req_json), telegram::decode_message_result);
    wipe_string(token);
    let msg = res?;
    record_message_chat(&account, &msg);
    mind::println!("tgtxt: sent #{} to chat {}", msg.message_id, msg.chat.id);
    Ok(())
}

#[inline(never)]
fn cmd_edit(account_override: Option<&str>, chat_raw: &str, message_id: i64, text: &str) -> Result<(), Fail> {
    let target = ChatTarget::parse(chat_raw).map_err(|e| Fail(EXIT_USAGE, String::from(e.as_str())))?;
    let req_json = telegram::encode_edit_message_text(&target, message_id, text)
        .map_err(|e| Fail(EXIT_USAGE, String::from(e.as_str())))?;

    let account = resolve_active_account(account_override)?;
    let cfg = load_bot_config(&account)?;
    let token = load_token_string(&account)?;
    let mut client = BotClient::from_config(&cfg);
    let res = client.call_json_with_429(&token, "editMessageText", Some(&req_json), telegram::decode_message_result);
    wipe_string(token);
    let msg = res?;
    record_message_chat(&account, &msg);
    mind::println!("tgtxt: edited #{} in chat {}", msg.message_id, msg.chat.id);
    Ok(())
}

struct VfsFileSource {
    file: File,
    at: usize,
}

impl Source for VfsFileSource {
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let n = self.file.read_at(self.at, buffer).map_err(|_| http::Error::Body)?;
        self.at += n;
        Ok(n)
    }
}

fn guess_media_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "txt" | "log" | "md" => "text/plain",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

#[inline(never)]
fn cmd_doc(
    account_override: Option<&str>,
    chat_raw: &str,
    file_path: &str,
    caption: Option<&str>,
) -> Result<(), Fail> {
    let target = ChatTarget::parse(chat_raw).map_err(|e| Fail(EXIT_USAGE, String::from(e.as_str())))?;
    let chat_str = target.display_string();
    let basename = file_path.rsplit(['/', ':']).next().unwrap_or(file_path);

    let account = resolve_active_account(account_override)?;
    let cfg = load_bot_config(&account)?;
    let token = load_token_string(&account)?;
    let mut client = BotClient::from_config(&cfg);

    for attempt in 0..2 {
        let file = File::open(file_path).map_err(|e| {
            Fail(EXIT_STATE, format!("{file_path}: {e:?}"))
        })?;
        let file_len = file.size() as u64;
        let mut src = VfsFileSource { file, at: 0 };
        let mut rand_seed = [0u8; 16];
        if !mind::random::fill(&mut rand_seed) {
            wipe_string(token);
            return Err(Fail(EXIT_STATE, String::from("no hardware entropy for multipart boundary")));
        }

        let path = match telegram::api_path(&token, "sendDocument") {
            Ok(p) => p,
            Err(e) => {
                wipe_string(token);
                return Err(Fail(EXIT_USAGE, String::from(e.as_str())));
            }
        };
        let full_url = format!("https://{}{path}", client.authority_string());
        let mut conn = match client.connect_box(CALL_IDLE_MS, false) {
            Ok(c) => c,
            Err(e) => {
                wipe_string(full_url);
                wipe_string(path);
                wipe_string(token);
                return Err(e);
            }
        };

        let call_res = {
            let mut parts = match telegram::init_send_document_parts(
                &chat_str,
                basename,
                guess_media_type(basename),
                file_len,
                &mut src,
                caption,
            ) {
                Ok(p) => p,
                Err(e) => {
                    wipe_string(full_url);
                    wipe_string(path);
                    wipe_string(token);
                    return Err(Fail(EXIT_USAGE, String::from(e.as_str())));
                }
            };
            let mut mp = match telegram::new_multipart(&mut parts, rand_seed) {
                Ok(m) => m,
                Err(e) => {
                    wipe_string(full_url);
                    wipe_string(path);
                    wipe_string(token);
                    return Err(Fail(EXIT_USAGE, String::from(e.as_str())));
                }
            };
            let ct = telegram::multipart_content_type(&mp);
            let mp_len = mp.length();
            let url = Url::parse(&full_url).map_err(|_| Fail(EXIT_USAGE, String::from("malformed URL")))?;
            let mut svc = mind::parse::Service(client.parser.endpoint());
            match conn.request(
                Method::Post,
                &url,
                &[("Content-Type", ct.as_str())],
                Some((mp_len, &mut mp)),
                &mut svc,
                false,
            ) {
                Ok(mut resp) => {
                    let status = resp.status;
                    let retry_after = resp.head.retry_after;
                    telegram::read_bounded_body(&mut resp, PARSED_JSON_MAX)
                        .map(|b| (status, retry_after, b))
                        .map_err(|e| Fail(EXIT_NET, format!("sendDocument body read failed ({e:?})")))
                }
                Err(e) => Err(Fail(
                    EXIT_NET,
                    telegram::redact_token(&format!("sendDocument HTTP error ({e:?})"), Some(&token)),
                )),
            }
        };
        wipe_string(full_url);
        wipe_string(path);

        let (status, retry_after, bytes) = match call_res {
            Ok(v) => v,
            Err(e) => {
                wipe_string(token);
                return Err(e);
            }
        };
        let doc = match client.parser.parse_json(&bytes) {
            Ok(d) => d,
            Err(e) => {
                wipe_string(token);
                return Err(e);
            }
        };
        match telegram::decode_message_result(&doc, Some(&token)) {
            Ok(msg) => {
                wipe_string(token);
                record_message_chat(&account, &msg);
                let doc_id = msg
                    .media
                    .iter()
                    .find_map(|m| match m {
                        TgMedia::Document { file_id, .. } => Some(file_id.as_str()),
                        _ => None,
                    })
                    .unwrap_or("unknown");
                mind::println!(
                    "tgtxt: sent document '{}' as #{} to chat {} (file_id={})",
                    telegram::sanitize_inline_field(basename, true),
                    msg.message_id,
                    msg.chat.id,
                    telegram::sanitize_inline_field(doc_id, false)
                );
                return Ok(());
            }
            Err(err) => {
                if attempt == 0 && (status == 429 || matches!(err, BotApiError::Api { error_code: 429, .. })) {
                    if let Some(secs) = telegram::backoff_seconds(Some(&err), retry_after, unix_now_utc()) {
                        mind::println!("tgtxt: rate-limited (HTTP 429), waiting {secs} s before retry");
                        mind::time::sleep((secs as usize).saturating_mul(1000));
                        continue;
                    }
                }
                let fail = bot_api_fail("sendDocument", err, &token);
                wipe_string(token);
                return Err(fail);
            }
        }
    }
    wipe_string(token);
    Err(Fail(EXIT_SERVER, String::from("sendDocument rate limit persisted")))
}

#[inline(never)]
fn cmd_get_file(account_override: Option<&str>, file_id: &str, dest_path: &str) -> Result<(), Fail> {
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_STATE,
            String::from("no writable user file capability granted by launcher"),
        ));
    }
    let req_json = telegram::encode_get_file(file_id).map_err(|e| Fail(EXIT_USAGE, String::from(e.as_str())))?;

    let account = resolve_active_account(account_override)?;
    let cfg = load_bot_config(&account)?;
    let token = load_token_string(&account)?;
    let mut client = BotClient::from_config(&cfg);

    let tg_file = match client.call_json_with_429(&token, "getFile", Some(&req_json), telegram::decode_get_file) {
        Ok(f) => f,
        Err(e) => {
            wipe_string(token);
            return Err(e);
        }
    };
    let Some(remote_path) = tg_file.file_path.as_deref() else {
        wipe_string(token);
        return Err(Fail(EXIT_SERVER, String::from("Bot API getFile returned no file_path")));
    };
    let dl_path = match telegram::file_download_path(&token, remote_path) {
        Ok(p) => p,
        Err(e) => {
            wipe_string(token);
            return Err(Fail(EXIT_SERVER, String::from(e.as_str())));
        }
    };
    let full_url = format!("https://{}{dl_path}", client.authority_string());
    wipe_string(dl_path);

    let mut conn = match client.connect_box(CALL_IDLE_MS, false) {
        Ok(c) => c,
        Err(e) => {
            wipe_string(full_url);
            wipe_string(token);
            return Err(e);
        }
    };

    mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    let dl_res = (|| -> Result<u64, Fail> {
        let url = Url::parse(&full_url).map_err(|_| Fail(EXIT_USAGE, String::from("malformed download URL")))?;
        let mut svc = mind::parse::Service(client.parser.endpoint());
        let mut resp = conn
            .request(Method::Get, &url, &[], None, &mut svc, false)
            .map_err(|e| {
                Fail(
                    EXIT_NET,
                    telegram::redact_token(&format!("file download failed ({e:?})"), Some(&token)),
                )
            })?;
        if resp.status != 200 {
            return Err(Fail(EXIT_SERVER, format!("file download HTTP {}", resp.status)));
        }
        let mut out_file = File::create(dest_path).map_err(|e| Fail(EXIT_STATE, format!("{dest_path}: {e:?}")))?;
        let mut written = 0u64;
        let mut chunk = [0u8; 4096];
        loop {
            let n = resp
                .read(&mut chunk)
                .map_err(|e| Fail(EXIT_NET, format!("file stream read failed ({e:?})")))?;
            if n == 0 {
                break;
            }
            if written + n as u64 > MAX_DOWNLOAD_BYTES {
                return Err(Fail(EXIT_NET, String::from("downloaded file exceeds 32 MiB limit")));
            }
            out_file
                .write_at(written as usize, &chunk[..n])
                .map_err(|e| Fail(EXIT_STATE, format!("{dest_path}: {e:?}")))?;
            written += n as u64;
        }
        let _ = out_file.flush();
        Ok(written)
    })();

    wipe_string(full_url);
    wipe_string(token);
    let written = dl_res?;
    mind::println!("tgtxt: saved {written} bytes to {dest_path}");
    Ok(())
}

/// Polls one batch of updates starting at `offset`, persisting `next_offset` and discovered chats immediately.
#[inline(never)]
fn poll_updates_batch(
    client: &mut BotClient,
    account: &str,
    token: &str,
    offset: Option<i64>,
    poll_secs: u32,
    limit: u8,
    interruptible: bool,
) -> Result<Option<UpdatesBatch>, Fail> {
    let req_json = telegram::encode_get_updates(offset, poll_secs, limit);
    let idle_ms = ((poll_secs as usize) + 15) * 1000;
    let Some(ans) = client.call_json_once(token, "getUpdates", Some(&req_json), idle_ms, interruptible)? else {
        return Ok(None);
    };
    let batch = match telegram::decode_get_updates(&ans.doc, Some(token)) {
        Ok(b) => b,
        Err(err) => {
            if ans.status == 429 || matches!(err, BotApiError::Api { error_code: 429, .. }) {
                if let Some(secs) = telegram::backoff_seconds(Some(&err), ans.retry_after, unix_now_utc()) {
                    mind::time::sleep((secs as usize).saturating_mul(1000));
                    return Ok(Some(UpdatesBatch {
                        updates: Vec::new(),
                        next_offset: offset,
                    }));
                }
            }
            return Err(bot_api_fail("getUpdates", err, token));
        }
    };

    if !batch.updates.is_empty() {
        let mut chats = load_known_chats(account);
        for u in &batch.updates {
            if let Some(m) = &u.message {
                let label = telegram::sanitize_inline_field(&m.chat.display_name(), true);
                cli::upsert_known_chat(&mut chats, m.chat.id, &m.chat.kind, &label);
            }
        }
        save_known_chats(account, &chats);
    }
    if let Some(next) = batch.next_offset {
        write_update_offset(account, next)?;
    }
    Ok(Some(batch))
}

#[inline(never)]
fn cmd_read(
    account_override: Option<&str>,
    chat_filter: Option<i64>,
    follow: bool,
    max_updates: Option<usize>,
    timeout_s: Option<u64>,
) -> Result<(), Fail> {
    let account = resolve_active_account(account_override)?;
    let cfg = load_bot_config(&account)?;
    let token = load_token_string(&account)?;
    let mut client = BotClient::from_config(&cfg);

    let deadline_ms = timeout_s.map(|s| now_ms() + (s as usize) * 1000);
    let mut printed = 0usize;
    let mut offset = read_update_offset(&account);

    let res = (|| -> Result<(), Fail> {
        loop {
            let poll_secs = if !follow {
                0
            } else if let Some(dl) = deadline_ms {
                let rem_ms = dl.saturating_sub(now_ms());
                if rem_ms == 0 {
                    break;
                }
                ((rem_ms / 1000).clamp(1, 20)) as u32
            } else {
                15
            };

            let Some(batch) = poll_updates_batch(&mut client, &account, &token, offset, poll_secs, 8, follow)? else {
                break;
            };
            if let Some(next) = batch.next_offset {
                offset = Some(next);
            }

            for u in &batch.updates {
                if let Some(msg) = &u.message {
                    if chat_filter.is_some_and(|cid| msg.chat.id != cid) {
                        continue;
                    }
                    mind::println!("{}", telegram::format_message_display(msg, true));
                    printed += 1;
                    if let Some(max_n) = max_updates {
                        if printed >= max_n {
                            return Ok(());
                        }
                    }
                }
            }

            if !follow {
                if printed == 0 {
                    mind::println!("(no new updates)");
                }
                break;
            }
            if let Some(dl) = deadline_ms {
                if now_ms() >= dl {
                    break;
                }
            }
            if let Some(key) = mind::input::read_key() {
                if mind::input::is_escape(key) {
                    break;
                }
            }
        }
        Ok(())
    })();

    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_wait(account_override: Option<&str>, chat_filter: Option<i64>, timeout_s: u64) -> Result<(), Fail> {
    let account = resolve_active_account(account_override)?;
    let cfg = load_bot_config(&account)?;
    let token = load_token_string(&account)?;
    let mut client = BotClient::from_config(&cfg);

    let deadline_ms = now_ms() + (timeout_s as usize) * 1000;
    let mut offset = read_update_offset(&account);

    let res = (|| -> Result<(), Fail> {
        loop {
            let rem_ms = deadline_ms.saturating_sub(now_ms());
            if rem_ms == 0 {
                return Err(Fail(EXIT_TIMEOUT, format!("timed out after {timeout_s} s waiting for update")));
            }
            let poll_secs = ((rem_ms / 1000).clamp(1, 20)) as u32;
            // Use limit=1 so `tgtxt wait` consumes and acknowledges one update at a time for scripts!
            let Some(batch) = poll_updates_batch(&mut client, &account, &token, offset, poll_secs, 1, true)? else {
                return Err(Fail(EXIT_TIMEOUT, String::from("wait interrupted")));
            };
            if let Some(next) = batch.next_offset {
                offset = Some(next);
            }
            for u in &batch.updates {
                if let Some(msg) = &u.message {
                    if chat_filter.is_some_and(|cid| msg.chat.id != cid) {
                        continue;
                    }
                    mind::println!("{}", telegram::format_message_display(msg, true));
                    return Ok(());
                }
            }
        }
    })();

    wipe_string(token);
    res
}

fn dispatch(account: Option<String>, cmd: Command) -> Result<(), Fail> {
    let acc = account.as_deref();
    match cmd {
        Command::Help => {
            mind::println!("{USAGE}");
            Ok(())
        }
        Command::Setup {
            server,
            token_file,
            pin,
        } => cmd_setup(acc, server, token_file, pin),
        Command::Me => cmd_me(acc),
        Command::Chats => cmd_chats(acc),
        Command::Send {
            chat,
            text,
            text_file,
            reply_to,
        } => cmd_send(acc, &chat, text.as_deref(), text_file.as_deref(), reply_to),
        Command::Edit {
            chat,
            message_id,
            text,
        } => cmd_edit(acc, &chat, message_id, &text),
        Command::Doc {
            chat,
            file_path,
            caption,
        } => cmd_doc(acc, &chat, &file_path, caption.as_deref()),
        Command::GetFile { file_id, dest_path } => cmd_get_file(acc, &file_id, &dest_path),
        Command::Read {
            chat_filter,
            follow,
            max_updates,
            timeout_s,
        } => cmd_read(acc, chat_filter, follow, max_updates, timeout_s),
        Command::Wait {
            chat_filter,
            timeout_s,
        } => cmd_wait(acc, chat_filter, timeout_s),
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!(
        "tgtxt — MIND Core console Telegram Bot API client over TLS 1.3 (253-COM-0007).\n\
Stage 1 notice (MC-12.3): tgtxt speaks the Telegram Bot API over TLS 1.3 without end-to-end encryption (MTProto\n\
user accounts and Secret Chats are not part of Stage 1).\n\
\n\
Usage:\n\
  tgtxt [--account <name>] setup [--server <https://host[:port]>] [--token-file <path>] [--pin <spki-sha256>]\n\
  tgtxt [--account <name>] me\n\
  tgtxt [--account <name>] chats\n\
  tgtxt [--account <name>] send <chat_id|@channel> [<text|->] [--text-file <path>] [--reply <msg_id>]\n\
  tgtxt [--account <name>] edit <chat_id|@channel> <msg_id> <text>\n\
  tgtxt [--account <name>] doc <chat_id|@channel> <file_path> [--caption <text>]\n\
  tgtxt [--account <name>] get-file <file_id> <dest_path>\n\
  tgtxt [--account <name>] read [<chat_id>] [--follow] [--max-updates <n>] [--timeout <sec>]\n\
  tgtxt [--account <name>] wait [<chat_id>] [--timeout <sec>]\n\
\n\
Secrets (MC-10.3, MC-11.9): bot tokens are NEVER accepted on the command line and are redacted from all output;\n\
supply --token-file <path> or type the token interactively with no echo into keystore (SLOT_SECRETS).\n\
Untrusted HTTP heads and JSON bodies are parsed in an isolated parse helper session (MC-11.11).\n\
Exit statuses: 0 ok, 2 usage/validation, 3 local config/keystore/file state, 4 network policy denied (MC-11.6),\n\
5 TLS certificate or pin refused, 6 network/protocol/parser error, 7 Bot API refusal, 8 wait timeout."
    );

    let code = match cli::split(mind::process::args_str()).and_then(|w| cli::parse_args(&w)) {
        Err(why) => {
            mind::println!("tgtxt: {why}");
            EXIT_USAGE
        }
        Ok((account, cmd)) => match dispatch(account, cmd) {
            Ok(()) => OK,
            Err(Fail(code, why)) => {
                mind::println!("tgtxt: {}", telegram::redact_token(&why, None));
                code
            }
        },
    };
    if code != OK {
        mind::process::exit_with(code as u32);
    }
}
