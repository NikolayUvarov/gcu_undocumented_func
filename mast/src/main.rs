#![no_std]
#![no_main]
// mast (254-COM-0013; issues/254-mastodon-text-client.md): MIND Core Mastodon / Fediverse console and full-screen TUI
// client over HTTPS / TLS 1.3.
//
// Authority & boundaries (MC-3.1, MC-6.6, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.3):
// - flow grant only for the configured Mastodon instance host:port (SLOT_NETWORK), plus runtime `socket::ask` consent if
//   a user-requested media download points to a separate CDN host (`MC-11.6`);
// - launcher's TLS 1.3 client badged `BADGE_TLS_NO_DEVICE` (`SLOT_TLS`), verified against `tlsroots.pem` or SPKI pin;
//   plain `http://` instances are refused;
// - own data directory (`SLOT_OWN`, 000-KRN-0170) for non-secret account config and server `Link` pagination cursors;
// - `keystore` secrets (`SLOT_SECRETS`, 000-NET-0045) for OAuth bearer tokens, client secrets and PKCE verifiers, never
//   accepted raw on argv and redacted everywhere (`MC-10.3`);
// - isolated per-session `parse` helper (`SLOT_PARSE` / `Endpoint::LOADER`, 109-NET-0010) for all HTTP response heads
//   and Mastodon JSON payloads (`MC-11.11`); post HTML reduced safely in `libmind::html` with zero script execution and
//   zero remote image/preview fetches (`MC-11.5`);
// - `SLOT_WINDOW` dropped immediately on all non-TUI CLI invocations; `SLOT_FILE` used only for user-named `--file`,
//   `--token-file`, `--code-file`, `--media`, and `media-get` / `d` media downloads.
extern crate alloc;

#[allow(dead_code)]
mod cli;
#[allow(dead_code)]
#[path = "tui.rs"]
mod screen;

pub use mind::{font16, keys, mastodon, tui};

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cli::{
    AccountConfig, Command, PendingPkce, RelationOp, ServerEndpoint, EXIT_NO_ANSWER, EXIT_OK, EXIT_REFUSED,
    STAGE_DISCLAIMER, USAGE,
};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK, SLOT_PARSE, SLOT_SECRETS, SLOT_SHELL, SLOT_TLS, SLOT_WINDOW,
    SYSCALL_EXIT,
};
use mind::fs::File;
use mind::http::{self, Connection, Method, Parser, Source, Transport, Url};
use mind::idl::codec::List;
use mind::idl::{keystore, parse, shell, socket};
use mind::ipc::Endpoint;
use mind::json::Kind;
use mind::mastodon::{
    ApiError, Instance, LinkPage, MastJson, MastJsonNode, MediaAttachment, Notification, PostStatus, Status,
    StreamEvent, StreamFramer, StreamTopic, TimelineFeed, DEFAULT_MAX_CHARS, DEFAULT_SCOPES,
};
use mind::tls;
use screen::{ComposeDraft, FeedTab, MastAction, MastScreen};

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_NETWORK
        | REQUEST_PARSE
        | REQUEST_TLS
        | REQUEST_SECRETS
        | REQUEST_OWN
        | REQUEST_FILES
        | REQUEST_SECRET_LINE
        | REQUEST_WINDOW
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SHARED_PARSE: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);

const CONNECT_MS: u32 = 10_000;
const CALL_IDLE_MS: usize = 20_000;
const ANSWER_MS: usize = 60_000;
const PARSED_JSON_MAX: usize = 16_384;
const MAX_STDIN_TEXT: usize = 32_768;
const MAX_MEDIA_UPLOAD_BYTES: u64 = 16 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 32 * 1024 * 1024;

struct Fail(i32, String);

fn now_ms() -> usize {
    mind::time::uptime_ms()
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

fn token_slot_name(alias: &str) -> String {
    format!("mast.tok.{alias}")
}

fn csec_slot_name(alias: &str) -> String {
    format!("mast.cs.{alias}")
}

fn pkce_slot_name(alias: &str) -> String {
    format!("mast.pk.{alias}")
}

fn random_16() -> Result<[u8; 16], Fail> {
    let mut out = [0u8; 16];
    if !mind::random::fill(&mut out) {
        return Err(Fail(
            EXIT_REFUSED,
            String::from("no hardware or kernel CSPRNG entropy available"),
        ));
    }
    Ok(out)
}

fn random_32() -> Result<[u8; 32], Fail> {
    let mut out = [0u8; 32];
    if !mind::random::fill(&mut out) {
        return Err(Fail(
            EXIT_REFUSED,
            String::from("no hardware or kernel CSPRNG entropy available"),
        ));
    }
    Ok(out)
}

// ============================================================================
// TLS 1.3 Transport & Isolated `parse` Helper (`MC-11.6`, `MC-11.11`)
// ============================================================================

struct TlsLink {
    session: u32,
    idle_ms: usize,
    interruptible: bool,
}

impl TlsLink {
    fn new(session: u32, idle_ms: usize, interruptible: bool) -> Self {
        Self {
            session,
            idle_ms,
            interruptible,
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
                let _ = mind::time::sleep(5);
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
                        return Ok(0);
                    }
                }
            }
            if now_ms() >= until {
                return Err(http::Error::Transport);
            }
            let _ = mind::time::sleep(10);
        }
    }
}

impl Drop for TlsLink {
    fn drop(&mut self) {
        let _ = tls::close(TLS, self.session);
    }
}

fn resolve_host(host: &str, address: Option<u32>, port: u16, allow_ask: bool) -> Result<u32, Fail> {
    if let Some(ip) = address.or_else(|| cli::parse_ipv4(host)) {
        return Ok(ip);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(ip)) => Ok(ip),
        Ok(Err(socket::Error::Denied)) if allow_ask => ask_runtime_grant(host, port),
        Ok(Err(socket::Error::Denied)) => Err(Fail(
            EXIT_REFUSED,
            format!("{host}:{port}: refused by the network policy (no flow grant for mast, MC-11.6)"),
        )),
        Ok(Err(e)) => Err(Fail(EXIT_NO_ANSWER, format!("{host}: DNS resolution failed ({e:?})"))),
        Err(_) => Err(Fail(
            EXIT_REFUSED,
            format!("{host}:{port}: no network capability granted (MC-11.6)"),
        )),
    }
}

fn ask_runtime_grant(host: &str, port: u16) -> Result<u32, Fail> {
    let id = match socket::ask(STACK, host, port, "media host requested in mast") {
        Ok(Ok(id)) => id,
        Ok(Err(e)) => {
            return Err(Fail(
                EXIT_REFUSED,
                format!("{host}:{port}: refused by the network policy (no flow grant for mast, MC-11.6: {e:?})"),
            ))
        }
        Err(_) => {
            return Err(Fail(
                EXIT_REFUSED,
                format!("{host}:{port}: no network capability granted (MC-11.6)"),
            ))
        }
    };
    let asked_at = now_ms();
    loop {
        match socket::asked(STACK, id) {
            Ok(Ok(r)) if r.state == socket::QuestionState::Allowed => {
                return Ok(cli::parse_ipv4(host).unwrap_or(r.address));
            }
            Ok(Ok(r)) if r.state == socket::QuestionState::Refused => {
                return Err(Fail(
                    EXIT_REFUSED,
                    format!("{host}:{port}: network access refused by user (MC-11.6)"),
                ))
            }
            Ok(Ok(_)) if now_ms() - asked_at < ANSWER_MS => {
                let _ = mind::time::sleep(200);
            }
            _ => {
                return Err(Fail(
                    EXIT_NO_ANSWER,
                    format!("{host}:{port}: runtime network grant timed out (MC-11.6)"),
                ))
            }
        }
    }
}

fn open_tls_session(host: &str, address: u32, port: u16, pin: Option<&[u8; 32]>) -> Result<u32, Fail> {
    let session = match tls::attach(TLS, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(tls::Error::Denied)) => {
            return Err(Fail(
                EXIT_REFUSED,
                format!("{host}:{port}: refused by the network policy (no flow grant for mast, MC-11.6)"),
            ))
        }
        Ok(Err(e)) => return Err(Fail(EXIT_NO_ANSWER, format!("TLS attach failed ({e:?})"))),
        Err(_) => return Err(Fail(EXIT_NO_ANSWER, String::from("no TLS client lent by launcher"))),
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
                    EXIT_REFUSED,
                    format!("{host}:{port}: refused by the network policy (no flow grant for mast, MC-11.6)"),
                )),
                Ok(Err(tls::Error::Certificate)) => Err(Fail(
                    EXIT_REFUSED,
                    format!("{host}:{port}: server TLS certificate or SPKI pin refused"),
                )),
                Ok(Err(tls::Error::Timeout)) => Err(Fail(
                    EXIT_NO_ANSWER,
                    format!("{host}:{port}: TLS connect timed out"),
                )),
                Ok(Err(e)) => Err(Fail(EXIT_NO_ANSWER, format!("{host}:{port}: TLS failed ({e:?})"))),
                Err(e) => Err(Fail(EXIT_NO_ANSWER, format!("{host}:{port}: TLS IPC failed ({e:?})"))),
                Ok(Ok(_)) => unreachable!(),
            }
        }
    }
}

/// Validates HTTP response heads via `mind::parse::Service` (`MC-11.11`) and extracts `Link:` pagination cursors.
struct MastHeadParser {
    endpoint: Endpoint,
    link: LinkPage,
}

impl Parser for MastHeadParser {
    fn head(&mut self, raw_head: &[u8]) -> Result<http::Head, http::Error> {
        let mut svc = mind::parse::Service(self.endpoint);
        let parsed = svc.head(raw_head)?;
        self.link = mastodon::scan_raw_head_link(raw_head);
        Ok(parsed)
    }
}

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
    fn parse_json(&mut self, body: &[u8]) -> Result<MastJson, Fail> {
        if body.len() > PARSED_JSON_MAX {
            return Err(Fail(
                EXIT_REFUSED,
                format!(
                    "server JSON is {} bytes, over parse service's {PARSED_JSON_MAX}-byte bound",
                    body.len()
                ),
            ));
        }
        for attempt in 0..2 {
            match parse_json_nodes(self.session.endpoint(), body) {
                Ok(nodes) => {
                    return MastJson::from_nodes(nodes)
                        .map_err(|e| Fail(EXIT_REFUSED, format!("malformed Mastodon JSON ({e:?})")))
                }
                Err(ParseIpcErr::Ipc) if attempt == 0 => {
                    self.restart_if_own();
                    continue;
                }
                Err(ParseIpcErr::Ipc) => {
                    return Err(Fail(EXIT_NO_ANSWER, String::from("parse service unreachable")))
                }
                Err(ParseIpcErr::Malformed) => {
                    return Err(Fail(
                        EXIT_REFUSED,
                        String::from("parse service refused malformed JSON"),
                    ))
                }
            }
        }
        Err(Fail(EXIT_NO_ANSWER, String::from("parse service unreachable")))
    }
}

#[inline(never)]
fn parse_json_nodes(ep: Endpoint, body: &[u8]) -> Result<Vec<MastJsonNode>, ParseIpcErr> {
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
    nodes: &mut Vec<MastJsonNode>,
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
        nodes.push(MastJsonNode {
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
// `SLOT_OWN` & `keystore` Persistence
// ============================================================================

fn ensure_own() -> Result<(), Fail> {
    if mind::fs::own::given() {
        Ok(())
    } else {
        Err(Fail(
            EXIT_NO_ANSWER,
            String::from("no own data directory: run mast by its program name"),
        ))
    }
}

fn resolve_active_alias(override_alias: Option<&str>) -> Result<String, Fail> {
    ensure_own()?;
    if let Some(a) = override_alias {
        return cli::validate_account_alias(a).map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e)));
    }
    let mut buf = [0u8; 64];
    let n = mind::fs::own::read("active", &mut buf).map_err(|_| {
        Fail(
            EXIT_NO_ANSWER,
            String::from("no Mastodon account configured: run `mast login <https://instance>` first"),
        )
    })?;
    let name = core::str::from_utf8(&buf[..n])
        .map_err(|_| Fail(EXIT_NO_ANSWER, String::from("corrupt active account file")))?
        .trim();
    cli::validate_account_alias(name).map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e)))
}

fn load_account_config(alias: &str) -> Result<AccountConfig, Fail> {
    ensure_own()?;
    let path = format!("{alias}.cfg");
    let mut buf = [0u8; 2048];
    let n = mind::fs::own::read(&path, &mut buf).map_err(|_| {
        Fail(
            EXIT_NO_ANSWER,
            format!("account '{alias}' is not configured: run `mast login <https://instance>`"),
        )
    })?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_NO_ANSWER, format!("{path} is not UTF-8")))?;
    AccountConfig::decode(text).map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e)))
}

fn save_account_config(cfg: &AccountConfig) -> Result<(), Fail> {
    ensure_own()?;
    let path = format!("{}.cfg", cfg.alias);
    mind::fs::own::write(&path, cfg.encode().as_bytes())
        .map_err(|e| Fail(EXIT_NO_ANSWER, format!("{path}: {e:?}")))?;
    mind::fs::own::write("active", cfg.alias.as_bytes())
        .map_err(|e| Fail(EXIT_NO_ANSWER, format!("active: {e:?}")))
}

fn load_cursor_max_id(alias: &str, feed_key: &str) -> Option<String> {
    let path = format!("{alias}.cur");
    let mut buf = [0u8; 2048];
    let n = mind::fs::own::read(&path, &mut buf).ok()?;
    let text = core::str::from_utf8(&buf[..n]).ok()?;
    cli::decode_cursors(text)
        .into_iter()
        .find(|(k, _, _)| k == feed_key)
        .and_then(|(_, max_id, _)| max_id)
}

fn save_cursor_link(alias: &str, feed_key: &str, link: &LinkPage) {
    let path = format!("{alias}.cur");
    let mut buf = [0u8; 2048];
    let mut list = match mind::fs::own::read(&path, &mut buf)
        .ok()
        .and_then(|n| core::str::from_utf8(&buf[..n]).ok())
    {
        Some(t) => cli::decode_cursors(t),
        None => Vec::new(),
    };
    if let Some(entry) = list.iter_mut().find(|(k, _, _)| k == feed_key) {
        entry.1 = link.max_id.clone();
        entry.2 = link.min_id.clone();
    } else {
        list.push((String::from(feed_key), link.max_id.clone(), link.min_id.clone()));
    }
    let _ = mind::fs::own::write(&path, cli::encode_cursors(&list).as_bytes());
}

fn put_secret(slot: &str, val: &[u8]) -> Result<(), Fail> {
    match keystore::secret_put(SECRETS, slot, val) {
        Ok(Ok(())) => Ok(()),
        other => Err(Fail(
            EXIT_REFUSED,
            format!("keystore refused secret write ({:?})", other.map_err(|_| ())),
        )),
    }
}

fn get_secret_string(slot: &str) -> Result<Option<String>, Fail> {
    let mut raw = [0u8; 1024];
    let n = match keystore::secret_get(SECRETS, slot, &mut raw) {
        Ok(Ok(n)) if n > 0 => n as usize,
        Ok(Err(keystore::Error::Missing)) => return Ok(None),
        other => {
            wipe_bytes(&mut raw);
            return Err(Fail(
                EXIT_REFUSED,
                format!("keystore refused secret read ({:?})", other.map_err(|_| ())),
            ));
        }
    };
    let out = core::str::from_utf8(&raw[..n]).ok().map(|s| String::from(s.trim()));
    wipe_bytes(&mut raw);
    out.map(Some)
        .ok_or_else(|| Fail(EXIT_REFUSED, String::from("corrupt non-UTF-8 secret in keystore")))
}

fn load_bearer_token(alias: &str) -> Result<String, Fail> {
    let slot = token_slot_name(alias);
    let Some(tok) = get_secret_string(&slot)? else {
        return Err(Fail(
            EXIT_NO_ANSWER,
            format!("no OAuth token for '{alias}' in keystore: run `mast login <https://instance>`"),
        ));
    };
    mastodon::validate_token(&tok).map_err(|e| {
        wipe_string(tok);
        Fail(EXIT_REFUSED, String::from(e.as_str()))
    })
}

fn acquire_secret_input(file_opt: Option<&str>, prompt_title: &str) -> Result<String, Fail> {
    mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    let mut raw = [0u8; 512];
    let n = if let Some(path) = file_opt {
        let f = File::open(path).map_err(|e| Fail(EXIT_NO_ANSWER, format!("{path}: {e:?}")))?;
        f.read_at(0, &mut raw)
            .map_err(|e| Fail(EXIT_NO_ANSWER, format!("{path}: {e:?}")))?
    } else {
        if mind::dev::cap_info(SLOT_SHELL).0 != CAP_KIND_ENDPOINT {
            return Err(Fail(
                EXIT_NO_ANSWER,
                String::from("no console secret prompt available (script run): pass --token-file or --code-file"),
            ));
        }
        let mut p = String::from(prompt_title);
        if p.len() > 80 {
            p.truncate(80);
        }
        match shell::secret_line(Endpoint(SLOT_SHELL), &p, &mut raw) {
            Ok(Ok(len)) if len > 0 => len as usize,
            Ok(Ok(_)) => return Err(Fail(EXIT_NO_ANSWER, String::from("empty secret entered"))),
            Ok(Err(shell::Error::Declined)) => {
                return Err(Fail(EXIT_NO_ANSWER, String::from("secret prompt declined (Esc)")))
            }
            other => {
                return Err(Fail(
                    EXIT_NO_ANSWER,
                    format!("secret prompt failed ({:?})", other.map_err(|_| ())),
                ))
            }
        }
    };
    let parsed = core::str::from_utf8(&raw[..n]).ok().map(|s| String::from(s.trim()));
    wipe_bytes(&mut raw);
    let Some(trimmed) = parsed else {
        return Err(Fail(EXIT_NO_ANSWER, String::from("secret input is not valid UTF-8")));
    };
    if trimmed.is_empty() {
        return Err(Fail(EXIT_NO_ANSWER, String::from("secret input is empty")));
    }
    Ok(trimmed)
}

// ============================================================================
// Mastodon HTTPS Client
// ============================================================================

struct ApiResponse {
    status: u16,
    link: LinkPage,
    body: Vec<u8>,
}

struct MastClient {
    ep: ServerEndpoint,
    pin: Option<[u8; 32]>,
    parser: IsolatedParser,
}

impl MastClient {
    fn new(ep: ServerEndpoint, pin: Option<[u8; 32]>) -> Self {
        Self {
            ep,
            pin,
            parser: IsolatedParser::new(),
        }
    }

    fn from_config(cfg: &AccountConfig) -> Self {
        Self::new(
            ServerEndpoint {
                instance_base: cfg.instance_base.clone(),
                host: cfg.host.clone(),
                address: cfg.address,
                port: cfg.port,
            },
            cfg.pin,
        )
    }

    fn authority(&self) -> String {
        if self.ep.port == 443 {
            self.ep.host.clone()
        } else {
            format!("{}:{}", self.ep.host, self.ep.port)
        }
    }

    fn connect_box(&self, idle_ms: usize, interruptible: bool) -> Result<Box<Connection<TlsLink>>, Fail> {
        let ip = resolve_host(&self.ep.host, self.ep.address, self.ep.port, false)?;
        let session = open_tls_session(&self.ep.host, ip, self.ep.port, self.pin.as_ref())?;
        Ok(Box::new(Connection::new(TlsLink::new(
            session,
            idle_ms,
            interruptible,
        ))))
    }

    #[inline(never)]
    fn request_raw(
        &mut self,
        method: Method,
        path_and_query: &str,
        bearer: Option<&str>,
        json_body: Option<&str>,
        idempotency_key: Option<&str>,
        max_bytes: usize,
    ) -> Result<ApiResponse, Fail> {
        let full_url = format!("https://{}{path_and_query}", self.authority());
        let url = Url::parse(&full_url).map_err(|_| Fail(EXIT_NO_ANSWER, String::from("malformed API URL")))?;
        let mut conn = self.connect_box(CALL_IDLE_MS, false)?;
        let mut head_parser = MastHeadParser {
            endpoint: self.parser.endpoint(),
            link: LinkPage::default(),
        };

        let auth_hdr = bearer.map(|t| format!("Bearer {t}"));
        let mut hdrs: Vec<(&str, &str)> = Vec::with_capacity(4);
        hdrs.push(("Accept", "application/json"));
        if let Some(ref ah) = auth_hdr {
            hdrs.push(("Authorization", ah.as_str()));
        }
        if json_body.is_some() {
            hdrs.push(("Content-Type", "application/json"));
        }
        if let Some(idem) = idempotency_key {
            hdrs.push(("Idempotency-Key", idem));
        }

        let mut slice_src: &[u8];
        let resp_res = if let Some(b) = json_body {
            slice_src = b.as_bytes();
            conn.request(
                method,
                &url,
                &hdrs,
                Some((slice_src.len() as u64, &mut slice_src)),
                &mut head_parser,
                false,
            )
        } else {
            conn.request(method, &url, &hdrs, None, &mut head_parser, false)
        };

        let res = match resp_res {
            Ok(mut resp) => {
                let status = resp.status;
                let bytes = read_bounded_body(&mut resp, max_bytes, bearer)?;
                Ok(ApiResponse {
                    status,
                    link: head_parser.link,
                    body: bytes,
                })
            }
            Err(e) => Err(Fail(
                EXIT_NO_ANSWER,
                mastodon::redact_token(&format!("HTTPS request failed ({e:?})"), bearer),
            )),
        };
        if let Some(ah) = auth_hdr {
            wipe_string(ah);
        }
        res
    }

    #[inline(never)]
    fn request_json(
        &mut self,
        method: Method,
        path_and_query: &str,
        bearer: Option<&str>,
        json_body: Option<&str>,
        idempotency_key: Option<&str>,
    ) -> Result<(u16, LinkPage, MastJson), Fail> {
        let ans = self.request_raw(
            method,
            path_and_query,
            bearer,
            json_body,
            idempotency_key,
            PARSED_JSON_MAX,
        )?;
        if ans.body.is_empty() || ans.body == b"{}" {
            if ans.status >= 400 {
                return Err(Fail(EXIT_REFUSED, format!("HTTP {} from instance", ans.status)));
            }
            let empty_doc = self.parser.parse_json(b"{}")?;
            return Ok((ans.status, ans.link, empty_doc));
        }
        let doc = match self.parser.parse_json(&ans.body) {
            Ok(d) => d,
            Err(e) => {
                if ans.status >= 400 {
                    return Err(Fail(
                        EXIT_REFUSED,
                        format!("HTTP {} from instance", ans.status),
                    ));
                }
                return Err(e);
            }
        };
        if let Err(err) = mastodon::check_api_error(&doc, bearer) {
            return Err(api_error_to_fail(ans.status, err, bearer));
        }
        if ans.status >= 400 {
            return Err(Fail(
                EXIT_REFUSED,
                format!("HTTP {} refusal from instance", ans.status),
            ));
        }
        Ok((ans.status, ans.link, doc))
    }

    fn fetch_instance(&mut self, bearer: Option<&str>) -> Instance {
        if let Ok((_, _, doc)) = self.request_json(Method::Get, "/api/v2/instance", bearer, None, None) {
            if let Ok(inst) = mastodon::decode_instance(&doc, bearer) {
                return inst;
            }
        }
        if let Ok((_, _, doc)) = self.request_json(Method::Get, "/api/v1/instance", bearer, None, None) {
            if let Ok(inst) = mastodon::decode_instance(&doc, bearer) {
                return inst;
            }
        }
        Instance::default()
    }

    #[inline(never)]
    fn upload_media_file(
        &mut self,
        bearer: &str,
        path: &str,
        alt_text: Option<&str>,
    ) -> Result<MediaAttachment, Fail> {
        mind::fs::use_endpoint(Endpoint(SLOT_FILE));
        let file = File::open(path).map_err(|e| Fail(EXIT_NO_ANSWER, format!("{path}: {e:?}")))?;
        let file_len = file.size() as u64;
        if file_len == 0 {
            return Err(Fail(EXIT_REFUSED, format!("{path}: cannot upload empty media file")));
        }
        if file_len > MAX_MEDIA_UPLOAD_BYTES {
            return Err(Fail(EXIT_REFUSED, format!("{path}: media exceeds 16 MiB upload cap")));
        }
        let basename = path.rsplit(['/', ':']).next().unwrap_or("upload.bin");
        let clean_name: String = basename
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .take(64)
            .collect();
        let filename = if clean_name.is_empty() {
            "upload.bin"
        } else {
            clean_name.as_str()
        };
        let mime_type = guess_media_mime(filename);

        struct VfsSource {
            file: File,
            offset: usize,
        }
        impl Source for VfsSource {
            fn read(&mut self, buf: &mut [u8]) -> Result<usize, http::Error> {
                let n = self.file.read_at(self.offset, buf).map_err(|_| http::Error::Transport)?;
                self.offset += n;
                Ok(n)
            }
        }

        let rnd = random_16()?;
        let mut vfs_src = VfsSource { file, offset: 0 };
        let mut parts = mastodon::init_media_upload_parts(
            filename,
            mime_type,
            file_len,
            &mut vfs_src,
            alt_text,
        )
        .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
        let mut mp = mastodon::new_multipart(&mut parts, rnd)
            .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
        let content_type = mastodon::multipart_content_type(&mp);
        let total_len = mp.length();

        let full_url = format!("https://{}/api/v2/media", self.authority());
        let url = Url::parse(&full_url).map_err(|_| Fail(EXIT_NO_ANSWER, String::from("malformed media URL")))?;
        let mut conn = self.connect_box(CALL_IDLE_MS, false)?;
        let mut head_parser = MastHeadParser {
            endpoint: self.parser.endpoint(),
            link: LinkPage::default(),
        };
        let auth_hdr = format!("Bearer {bearer}");
        let hdrs = [
            ("Authorization", auth_hdr.as_str()),
            ("Content-Type", content_type.as_str()),
            ("Accept", "application/json"),
        ];
        let resp_res = conn.request(
            Method::Post,
            &url,
            &hdrs,
            Some((total_len, &mut mp)),
            &mut head_parser,
            false,
        );
        wipe_string(auth_hdr);

        let mut resp = resp_res.map_err(|e| {
            Fail(
                EXIT_NO_ANSWER,
                mastodon::redact_token(&format!("media upload failed ({e:?})"), Some(bearer)),
            )
        })?;
        let status = resp.status;
        let bytes = read_bounded_body(&mut resp, PARSED_JSON_MAX, Some(bearer))?;
        let doc = self.parser.parse_json(&bytes)?;
        if status >= 400 {
            if let Err(err) = mastodon::check_api_error(&doc, Some(bearer)) {
                return Err(api_error_to_fail(status, err, Some(bearer)));
            }
            return Err(Fail(EXIT_REFUSED, format!("media upload HTTP {status}")));
        }
        let mut media = mastodon::decode_media_attachment(&doc, Some(bearer), true)
            .map_err(|e| api_error_to_fail(status, e, Some(bearer)))?;

        // If 202 Accepted (async processing), poll GET /api/v1/media/:id briefly until ready (`url` populated).
        if status == 202 && media.url.is_none() {
            for _ in 0..10 {
                let _ = mind::time::sleep(300);
                let check_path = format!("/api/v1/media/{}", mastodon::url_encode_component(&media.id));
                if let Ok((st_code, _, check_doc)) =
                    self.request_json(Method::Get, &check_path, Some(bearer), None, None)
                {
                    if st_code == 200 {
                        if let Ok(done) = mastodon::decode_media_attachment(&check_doc, Some(bearer), true) {
                            media = done;
                            if media.url.is_some() {
                                break;
                            }
                        }
                    }
                }
            }
        }
        Ok(media)
    }
}

fn guess_media_mime(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".mp4") {
        "video/mp4"
    } else if lower.ends_with(".mp3") {
        "audio/mpeg"
    } else if lower.ends_with(".ogg") {
        "audio/ogg"
    } else {
        "application/octet-stream"
    }
}

fn read_bounded_body<T: Transport>(
    resp: &mut http::Response<'_, T>,
    limit: usize,
    bearer: Option<&str>,
) -> Result<Vec<u8>, Fail> {
    let mut out = Vec::new();
    let mut buf = [0u8; 2048];
    loop {
        let n = resp.read(&mut buf).map_err(|e| {
            Fail(
                EXIT_NO_ANSWER,
                mastodon::redact_token(&format!("HTTP body read failed ({e:?})"), bearer),
            )
        })?;
        if n == 0 {
            break;
        }
        if out.len() + n > limit {
            return Err(Fail(
                EXIT_REFUSED,
                format!("HTTP response body exceeded {limit}-byte bound"),
            ));
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

fn api_error_to_fail(status: u16, err: ApiError, bearer: Option<&str>) -> Fail {
    match err {
        ApiError::Api { error, description } => {
            let msg = if description.is_empty() {
                format!("Mastodon API error (HTTP {status}): {error}")
            } else {
                format!("Mastodon API error (HTTP {status}): {error} — {description}")
            };
            Fail(EXIT_REFUSED, mastodon::redact_token(&msg, bearer))
        }
        ApiError::Malformed(why) => Fail(EXIT_REFUSED, format!("malformed Mastodon JSON: {why}")),
    }
}

// ============================================================================
// Persistent Non-Blocking SSE Stream Connection for CLI & TUI
// ============================================================================

struct LiveSseConnection {
    tls_session: u32,
    framer: StreamFramer,
    buffered: Vec<mind::sse::Event>,
    dead: bool,
}

impl LiveSseConnection {
    fn open(cfg: &AccountConfig, bearer: &str, topic: &StreamTopic) -> Result<Self, Fail> {
        let ip = resolve_host(&cfg.host, cfg.address, cfg.port, false)?;
        let session = open_tls_session(&cfg.host, ip, cfg.port, cfg.pin.as_ref())?;
        let authority = if cfg.port == 443 {
            cfg.host.clone()
        } else {
            format!("{}:{}", cfg.host, cfg.port)
        };
        let path = mastodon::streaming_path(topic);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {authority}\r\nAuthorization: Bearer {bearer}\r\nAccept: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\n"
        );
        let mut link = TlsLink::new(session, CALL_IDLE_MS, false);
        let send_res = link.send(req.as_bytes());
        wipe_string(req);
        if send_res.is_err() {
            return Err(Fail(EXIT_NO_ANSWER, String::from("SSE request send failed")));
        }

        // Read and validate HTTP response head through `parse` (`MC-11.11`), feeding any trailing body bytes into SSE.
        let mut head_buf = Vec::with_capacity(1024);
        let mut tmp = [0u8; 512];
        let body_start = loop {
            let n = link
                .receive(&mut tmp)
                .map_err(|_| Fail(EXIT_NO_ANSWER, String::from("SSE stream head read failed")))?;
            if n == 0 {
                return Err(Fail(EXIT_NO_ANSWER, String::from("SSE stream closed before head")));
            }
            head_buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = find_double_crlf(&head_buf) {
                break pos;
            }
            if head_buf.len() > 8192 {
                return Err(Fail(EXIT_REFUSED, String::from("SSE HTTP head exceeded 8 KiB")));
            }
        };

        let parse_ep = mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE);
        let mut svc = mind::parse::Service(parse_ep.endpoint());
        let parsed = svc
            .head(&head_buf[..body_start - 4])
            .map_err(|_| Fail(EXIT_REFUSED, String::from("parse service refused SSE HTTP head")))?;
        if parsed.status != 200 {
            return Err(Fail(
                EXIT_REFUSED,
                format!("SSE /api/v1/streaming refused with HTTP {}", parsed.status),
            ));
        }

        let mut framer = StreamFramer::new();
        let mut buffered = Vec::new();
        let remainder = &head_buf[body_start..];
        if !remainder.is_empty() {
            let _ = framer.push(remainder, &mut buffered);
        }

        let kept_session = link.session;
        core::mem::forget(link);

        Ok(Self {
            tls_session: kept_session,
            framer,
            buffered,
            dead: false,
        })
    }

    /// Non-blocking poll for any SSE events currently buffered on the TLS socket.
    fn poll_raw_events(&mut self, out: &mut Vec<mind::sse::Event>) {
        if !self.buffered.is_empty() {
            out.append(&mut self.buffered);
        }
        if self.dead {
            return;
        }
        let mut buf = [0u8; 2048];
        for _ in 0..8 {
            match tls::receive(TLS, self.tls_session, buf.len() as u32, &mut buf) {
                Ok(Ok(n)) if n > 0 => {
                    if self.framer.push(&buf[..n as usize], out).is_err() {
                        self.dead = true;
                        return;
                    }
                }
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => break,
                _ => {
                    self.dead = true;
                    break;
                }
            }
        }
    }
}

impl Drop for LiveSseConnection {
    fn drop(&mut self) {
        let _ = tls::close(TLS, self.tls_session);
    }
}

fn find_double_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
}

fn strip_simple_http_chunks(raw: &[u8]) -> Vec<u8> {
    raw.to_vec()
}

// ============================================================================
// CLI Subcommand Implementations
// ============================================================================

#[inline(never)]
fn cmd_login(
    alias_override: Option<&str>,
    instance_raw: &str,
    token_file: Option<&str>,
    code_file: Option<&str>,
    prepare_pkce: bool,
    pin: Option<[u8; 32]>,
) -> Result<(), Fail> {
    ensure_own()?;
    let ep = cli::parse_instance_endpoint(instance_raw).map_err(|e| {
        let code = if instance_raw.trim().starts_with("http://") {
            EXIT_REFUSED
        } else {
            EXIT_NO_ANSWER
        };
        Fail(code, String::from(e))
    })?;
    let alias = match alias_override {
        Some(a) => cli::validate_account_alias(a).map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e)))?,
        None => String::from("default"),
    };

    let mut client = MastClient::new(ep.clone(), pin);

    // Mode 1: Direct token import from `--token-file <path>` into `keystore` (`000-NET-0045`).
    if let Some(tf) = token_file {
        let raw_tok = acquire_secret_input(Some(tf), "MASTODON TOKEN")?;
        let token = mastodon::validate_token(&raw_tok).map_err(|e| {
            wipe_string(raw_tok);
            Fail(EXIT_REFUSED, String::from(e.as_str()))
        })?;
        return finish_login_with_token(&mut client, &alias, &ep, pin, String::new(), None, token);
    }

    // Mode 2: Exchange authorization code from `--code-file <path>` against prepared PKCE state.
    if let Some(cf) = code_file {
        let pkce_cfg_path = format!("{alias}.pkce");
        let mut pbuf = [0u8; 2048];
        let pn = mind::fs::own::read(&pkce_cfg_path, &mut pbuf).map_err(|_| {
            Fail(
                EXIT_NO_ANSWER,
                String::from("no prepared PKCE flow found: run `mast login <https://instance> --prepare-pkce` first"),
            )
        })?;
        let ptext = core::str::from_utf8(&pbuf[..pn])
            .map_err(|_| Fail(EXIT_NO_ANSWER, String::from("corrupt pending PKCE file")))?;
        let pending = PendingPkce::decode(ptext).map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e)))?;
        if pending.instance_base != ep.instance_base {
            return Err(Fail(
                EXIT_REFUSED,
                format!(
                    "pending PKCE instance {} does not match {}",
                    pending.instance_base, ep.instance_base
                ),
            ));
        }
        let pk_slot = pkce_slot_name(&alias);
        let Some(secret_pair) = get_secret_string(&pk_slot)? else {
            return Err(Fail(
                EXIT_NO_ANSWER,
                String::from("missing PKCE verifier in keystore; re-run --prepare-pkce"),
            ));
        };
        let Some((csec_part, verifier_part)) = secret_pair.split_once('\n') else {
            wipe_string(secret_pair);
            return Err(Fail(EXIT_REFUSED, String::from("corrupt PKCE secret in keystore")));
        };
        let client_secret = String::from(csec_part.trim());
        let code_verifier = String::from(verifier_part.trim());
        wipe_string(secret_pair);

        let auth_code = acquire_secret_input(Some(cf), "MASTODON OAUTH CODE")?;
        let req_json = mastodon::encode_token_exchange(
            &pending.client_id,
            &client_secret,
            &auth_code,
            &code_verifier,
        )
        .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
        wipe_string(auth_code);
        wipe_string(code_verifier);

        let (_, _, tok_doc) =
            client.request_json(Method::Post, "/oauth/token", None, Some(&req_json), None)?;
        wipe_string(req_json);
        let oauth_tok = mastodon::decode_oauth_token(&tok_doc, None)
            .map_err(|e| api_error_to_fail(200, e, None))?;
        let _ = keystore::secret_delete(SECRETS, &pk_slot);
        let _ = mind::fs::own::write(&pkce_cfg_path, b"");

        return finish_login_with_token(
            &mut client,
            &alias,
            &ep,
            pin.or(pending.pin),
            pending.client_id,
            Some(client_secret),
            oauth_tok.access_token,
        );
    }

    // Mode 3 & 4: Register OAuth app (`POST /api/v1/apps`) + RFC 7636 PKCE (`S256`).
    let reg_json = mastodon::encode_register_app("MIND Core mast", DEFAULT_SCOPES, None)
        .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
    let (_, _, app_doc) =
        client.request_json(Method::Post, "/api/v1/apps", None, Some(&reg_json), None)?;
    let app =
        mastodon::decode_oauth_app(&app_doc, None).map_err(|e| api_error_to_fail(200, e, None))?;

    let rnd = random_32()?;
    let code_verifier = mastodon::pkce_code_verifier(&rnd);
    let code_challenge = mastodon::pkce_code_challenge_s256(&code_verifier)
        .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
    let authorize_url = mastodon::build_authorize_url(
        &ep.instance_base,
        &app.client_id,
        DEFAULT_SCOPES,
        &code_challenge,
    )
    .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;

    if prepare_pkce {
        let pk_slot = pkce_slot_name(&alias);
        let pair = format!("{}\n{}", app.client_secret, code_verifier);
        let put_res = put_secret(&pk_slot, pair.as_bytes());
        wipe_string(pair);
        wipe_string(code_verifier);
        put_res?;
        let pending = PendingPkce {
            instance_base: ep.instance_base.clone(),
            client_id: app.client_id,
            authorize_url: authorize_url.clone(),
            pin,
        };
        let pkce_cfg_path = format!("{alias}.pkce");
        mind::fs::own::write(&pkce_cfg_path, pending.encode().as_bytes())
            .map_err(|e| Fail(EXIT_NO_ANSWER, format!("{pkce_cfg_path}: {e:?}")))?;
        mind::println!("mast: OAuth 2.0 + PKCE (S256) client registered on {}", ep.instance_base);
        mind::println!("Authorize URL: {authorize_url}");
        mind::println!(
            "Complete login with: mast login {} --code-file <path>",
            ep.instance_base
        );
        return Ok(());
    }

    mind::println!("mast: open this URL in a browser to authorize (OAuth 2.0 + PKCE S256):");
    mind::println!("  {authorize_url}");
    let auth_code = acquire_secret_input(None, &format!("OAUTH CODE FOR {}", ep.host))?;
    let req_json = mastodon::encode_token_exchange(
        &app.client_id,
        &app.client_secret,
        &auth_code,
        &code_verifier,
    )
    .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
    wipe_string(auth_code);
    wipe_string(code_verifier);

    let (_, _, tok_doc) =
        client.request_json(Method::Post, "/oauth/token", None, Some(&req_json), None)?;
    wipe_string(req_json);
    let oauth_tok =
        mastodon::decode_oauth_token(&tok_doc, None).map_err(|e| api_error_to_fail(200, e, None))?;

    finish_login_with_token(
        &mut client,
        &alias,
        &ep,
        pin,
        app.client_id,
        Some(app.client_secret),
        oauth_tok.access_token,
    )
}

fn finish_login_with_token(
    client: &mut MastClient,
    alias: &str,
    ep: &ServerEndpoint,
    pin: Option<[u8; 32]>,
    client_id: String,
    client_secret: Option<String>,
    token: String,
) -> Result<(), Fail> {
    let me_res = client
        .request_json(
            Method::Get,
            "/api/v1/accounts/verify_credentials",
            Some(&token),
            None,
            None,
        )
        .and_then(|(st, _, doc)| {
            mastodon::decode_account(&doc, Some(&token), true)
                .map_err(|e| api_error_to_fail(st, e, Some(&token)))
        });
    let me = match me_res {
        Ok(m) => m,
        Err(e) => {
            wipe_string(token);
            if let Some(cs) = client_secret {
                wipe_string(cs);
            }
            return Err(e);
        }
    };
    let inst = client.fetch_instance(Some(&token));

    let tok_slot = token_slot_name(alias);
    let put_tok = put_secret(&tok_slot, token.as_bytes());
    wipe_string(token);
    put_tok?;

    if let Some(cs) = client_secret {
        let cs_slot = csec_slot_name(alias);
        let _ = put_secret(&cs_slot, cs.as_bytes());
        wipe_string(cs);
    }

    let cfg = AccountConfig {
        alias: String::from(alias),
        instance_base: ep.instance_base.clone(),
        host: ep.host.clone(),
        address: ep.address,
        port: ep.port,
        pin,
        client_id,
        acct: me.acct.clone(),
        display_name: me.display_name.clone(),
        max_characters: inst.max_characters,
    };
    save_account_config(&cfg)?;
    mind::println!(
        "mast: logged in as @{} ({}) on {} (max_characters={}, profile='{}')",
        cfg.acct,
        if cfg.display_name.is_empty() {
            cfg.acct.as_str()
        } else {
            cfg.display_name.as_str()
        },
        cfg.instance_base,
        cfg.max_characters,
        cfg.alias
    );
    mind::println!("mast: {STAGE_DISCLAIMER}");
    Ok(())
}

#[inline(never)]
fn cmd_logout(alias_override: Option<&str>) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let mut revoked_remote = false;

    if let Ok(Some(token)) = get_secret_string(&token_slot_name(&alias)) {
        if !cfg.client_id.is_empty() {
            if let Ok(Some(csec)) = get_secret_string(&csec_slot_name(&alias)) {
                if let Ok(rev_json) = mastodon::encode_token_revoke(&cfg.client_id, &csec, &token) {
                    let mut client = MastClient::from_config(&cfg);
                    if client
                        .request_raw(
                            Method::Post,
                            "/oauth/revoke",
                            Some(&token),
                            Some(&rev_json),
                            None,
                            PARSED_JSON_MAX,
                        )
                        .is_ok()
                    {
                        revoked_remote = true;
                    }
                    wipe_string(rev_json);
                }
                wipe_string(csec);
            }
        }
        wipe_string(token);
    }

    let _ = keystore::secret_delete(SECRETS, &token_slot_name(&alias));
    let _ = keystore::secret_delete(SECRETS, &csec_slot_name(&alias));
    let _ = keystore::secret_delete(SECRETS, &pkce_slot_name(&alias));
    let _ = mind::fs::own::write(&format!("{alias}.cfg"), b"");
    mind::println!(
        "mast: logged out '{}' (remote token revoked: {})",
        alias,
        if revoked_remote { "yes" } else { "local secrets cleared" }
    );
    Ok(())
}

#[inline(never)]
fn cmd_me(alias_override: Option<&str>) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let mut cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let (st, _, doc) = client.request_json(
            Method::Get,
            "/api/v1/accounts/verify_credentials",
            Some(&token),
            None,
            None,
        )?;
        let me = mastodon::decode_account(&doc, Some(&token), true)
            .map_err(|e| api_error_to_fail(st, e, Some(&token)))?;
        let inst = client.fetch_instance(Some(&token));
        cfg.acct = me.acct.clone();
        cfg.display_name = me.display_name.clone();
        cfg.max_characters = inst.max_characters;
        let _ = save_account_config(&cfg);
        mind::println!(
            "{} (id={}, instance={}, max_characters={}, followers={}, following={}, statuses={})",
            me.header_label(),
            me.id,
            cfg.instance_base,
            cfg.max_characters,
            me.followers_count,
            me.following_count,
            me.statuses_count
        );
        Ok(())
    })();
    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_timeline(
    alias_override: Option<&str>,
    feed: TimelineFeed,
    limit: usize,
    max_id: Option<String>,
    min_id: Option<String>,
    next_page: bool,
) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let feed_key = feed.cursor_key();
    let effective_max_id = if max_id.is_some() {
        max_id
    } else if next_page {
        let Some(saved) = load_cursor_max_id(&alias, &feed_key) else {
            wipe_string(token);
            return Err(Fail(
                EXIT_NO_ANSWER,
                format!("no saved Link next-page cursor for '{feed_key}' (fetch the first page first)"),
            ));
        };
        Some(saved)
    } else {
        None
    };

    let path = mastodon::timeline_path(
        &feed,
        limit,
        effective_max_id.as_deref(),
        min_id.as_deref(),
        None,
    )
    .map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e.as_str())))?;

    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let (st_code, link, doc) =
            client.request_json(Method::Get, &path, Some(&token), None, None)?;
        let statuses = mastodon::decode_statuses(&doc, Some(&token), true)
            .map_err(|e| api_error_to_fail(st_code, e, Some(&token)))?;
        save_cursor_link(&alias, &feed_key, &link);
        if statuses.is_empty() {
            mind::println!("(no posts)");
            return Ok(());
        }
        for st in &statuses {
            mind::print!("{}", cli::format_status_cli(st));
        }
        if let Some(ref next_cursor) = link.max_id {
            mind::println!("-- Link next max_id={next_cursor} (`mast timeline {feed_key} --next`) --");
        }
        Ok(())
    })();
    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_thread(alias_override: Option<&str>, status_id: &str) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let enc_id = mastodon::url_encode_component(status_id);
        let (st1, _, doc_focal) = client.request_json(
            Method::Get,
            &format!("/api/v1/statuses/{enc_id}"),
            Some(&token),
            None,
            None,
        )?;
        let focal = mastodon::decode_status(&doc_focal, Some(&token), true)
            .map_err(|e| api_error_to_fail(st1, e, Some(&token)))?;
        let (st2, _, doc_ctx) = client.request_json(
            Method::Get,
            &format!("/api/v1/statuses/{enc_id}/context"),
            Some(&token),
            None,
            None,
        )?;
        let ctx = mastodon::decode_status_context(&doc_ctx, Some(&token), true)
            .map_err(|e| api_error_to_fail(st2, e, Some(&token)))?;
        mind::print!("{}", cli::format_thread_cli(&focal, &ctx));
        Ok(())
    })();
    wipe_string(token);
    res
}

fn read_stdin_or_file(text_opt: Option<&str>, file_opt: Option<&str>) -> Result<String, Fail> {
    if let Some(path) = file_opt {
        mind::fs::use_endpoint(Endpoint(SLOT_FILE));
        let f = File::open(path).map_err(|e| Fail(EXIT_NO_ANSWER, format!("{path}: {e:?}")))?;
        let sz = f.size();
        if sz > MAX_STDIN_TEXT {
            return Err(Fail(EXIT_REFUSED, format!("{path}: exceeds 32 KiB text limit")));
        }
        let mut buf = alloc::vec![0u8; sz];
        let n = f
            .read_at(0, &mut buf)
            .map_err(|e| Fail(EXIT_NO_ANSWER, format!("{path}: {e:?}")))?;
        let s = core::str::from_utf8(&buf[..n])
            .map_err(|_| Fail(EXIT_REFUSED, format!("{path}: not valid UTF-8")))?;
        return Ok(String::from(s.trim_end_matches(&['\r', '\n'][..])));
    }
    match text_opt {
        Some("-") => {
            if !mind::io::has_input() {
                return Err(Fail(
                    EXIT_NO_ANSWER,
                    String::from("'-' specified, but no piped standard input was provided"),
                ));
            }
            let mut data = Vec::new();
            let mut chunk = [0u8; 2048];
            loop {
                let n = mind::io::read(&mut chunk)
                    .map_err(|e| Fail(EXIT_NO_ANSWER, format!("stdin: {e:?}")))?;
                if n == 0 {
                    break;
                }
                if data.len() + n > MAX_STDIN_TEXT {
                    return Err(Fail(EXIT_REFUSED, String::from("piped input exceeds 32 KiB")));
                }
                data.extend_from_slice(&chunk[..n]);
            }
            let s = core::str::from_utf8(&data)
                .map_err(|_| Fail(EXIT_REFUSED, String::from("piped input is not UTF-8")))?;
            Ok(String::from(s.trim_end_matches(&['\r', '\n'][..])))
        }
        Some(t) => Ok(String::from(t)),
        None => Ok(String::new()),
    }
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn cmd_post(
    alias_override: Option<&str>,
    text_opt: Option<&str>,
    file_opt: Option<&str>,
    cw: Option<String>,
    visibility: mastodon::Visibility,
    lang: Option<String>,
    reply_to: Option<String>,
    media_files: Vec<(String, Option<String>)>,
    poll_options: Vec<String>,
    poll_expires: Option<u32>,
    idempotency_key: Option<String>,
) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let body_text = read_stdin_or_file(text_opt, file_opt)?;
    let max_chars = if cfg.max_characters == 0 {
        DEFAULT_MAX_CHARS
    } else {
        cfg.max_characters
    };

    // Pre-validate character limit before uploading media (`issues/254` §1).
    let cw_trimmed = cw.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if mastodon::effective_char_count(&body_text, cw_trimmed) > max_chars {
        return Err(Fail(
            EXIT_REFUSED,
            format!(
                "post exceeds instance character limit ({} > {max_chars})",
                mastodon::effective_char_count(&body_text, cw_trimmed)
            ),
        ));
    }

    let idem = match idempotency_key {
        Some(k) => k,
        None => mastodon::format_idempotency_key(&random_16()?),
    };

    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let mut media_ids = Vec::with_capacity(media_files.len());
        for (mpath, malt) in &media_files {
            let uploaded = client.upload_media_file(&token, mpath, malt.as_deref())?;
            media_ids.push(uploaded.id);
        }

        let req = PostStatus {
            status: body_text,
            spoiler_text: cw,
            sensitive: false,
            visibility,
            in_reply_to_id: reply_to,
            media_ids,
            language: lang,
            poll_options,
            poll_expires_in: poll_expires,
            poll_multiple: false,
        };
        let req_json = mastodon::encode_post_status(&req, max_chars)
            .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;

        let (st_code, _, doc) = client.request_json(
            Method::Post,
            "/api/v1/statuses",
            Some(&token),
            Some(&req_json),
            Some(&idem),
        )?;
        let created = mastodon::decode_status(&doc, Some(&token), true)
            .map_err(|e| api_error_to_fail(st_code, e, Some(&token)))?;
        mind::println!(
            "mast: posted [{}] ({}, idempotency-key={})",
            created.id,
            created.visibility.as_str(),
            idem
        );
        mind::print!("{}", cli::format_status_cli(&created));
        Ok(())
    })();
    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_edit(
    alias_override: Option<&str>,
    status_id: &str,
    text_opt: Option<&str>,
    file_opt: Option<&str>,
    cw: Option<String>,
) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let body_text = read_stdin_or_file(text_opt, file_opt)?;
    let req_json =
        mastodon::encode_edit_status(&body_text, cw.as_deref(), &[], cfg.max_characters)
            .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let path = format!("/api/v1/statuses/{}", mastodon::url_encode_component(status_id));
        let (st_code, _, doc) =
            client.request_json(Method::Put, &path, Some(&token), Some(&req_json), None)?;
        let edited = mastodon::decode_status(&doc, Some(&token), true)
            .map_err(|e| api_error_to_fail(st_code, e, Some(&token)))?;
        mind::println!("mast: edited [{}]", edited.id);
        mind::print!("{}", cli::format_status_cli(&edited));
        Ok(())
    })();
    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_delete(alias_override: Option<&str>, status_id: &str) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let path = format!("/api/v1/statuses/{}", mastodon::url_encode_component(status_id));
    let res = client.request_json(Method::Delete, &path, Some(&token), None, None);
    wipe_string(token);
    let _ = res?;
    mind::println!("mast: deleted [{status_id}]");
    Ok(())
}

#[inline(never)]
fn cmd_toggle_status(
    alias_override: Option<&str>,
    status_id: &str,
    verb_on: &'static str,
    verb_off: &'static str,
    undo: bool,
) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let action = if undo { verb_off } else { verb_on };
    let path = format!(
        "/api/v1/statuses/{}/{action}",
        mastodon::url_encode_component(status_id)
    );
    let res = (|| -> Result<(), Fail> {
        let (st_code, _, doc) =
            client.request_json(Method::Post, &path, Some(&token), Some("{}"), None)?;
        let st = mastodon::decode_status(&doc, Some(&token), true)
            .map_err(|e| api_error_to_fail(st_code, e, Some(&token)))?;
        mind::println!("mast: {action} [{}]", st.id);
        Ok(())
    })();
    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_account_action(
    alias_override: Option<&str>,
    op: RelationOp,
    target: &str,
) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let account_id = if target.bytes().all(|b| b.is_ascii_digit()) {
            String::from(target)
        } else {
            let sp = mastodon::search_path(target, 5, true)
                .map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e.as_str())))?;
            let (sc, _, sdoc) = client.request_json(Method::Get, &sp, Some(&token), None, None)?;
            let sr = mastodon::decode_search_results(&sdoc, Some(&token), true)
                .map_err(|e| api_error_to_fail(sc, e, Some(&token)))?;
            let clean_q = target.trim_start_matches('@');
            sr.accounts
                .iter()
                .find(|a| a.acct.eq_ignore_ascii_case(clean_q) || a.username.eq_ignore_ascii_case(clean_q))
                .or_else(|| sr.accounts.first())
                .map(|a| a.id.clone())
                .ok_or_else(|| Fail(EXIT_REFUSED, format!("account '{target}' not found")))?
        };
        let path = format!(
            "/api/v1/accounts/{}/{}",
            mastodon::url_encode_component(&account_id),
            op.action_segment()
        );
        let (rc, _, rdoc) =
            client.request_json(Method::Post, &path, Some(&token), Some("{}"), None)?;
        let rel = mastodon::decode_relationship(&rdoc, Some(&token))
            .map_err(|e| api_error_to_fail(rc, e, Some(&token)))?;
        mind::println!(
            "mast: {} account [{}] (following={}, muting={}, blocking={})",
            op.action_segment(),
            rel.id,
            rel.following,
            rel.muting,
            rel.blocking
        );
        Ok(())
    })();
    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_notifications(
    alias_override: Option<&str>,
    since_id: Option<&str>,
    limit: usize,
) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let notifs = fetch_notifications_auto(&mut client, &token, limit, since_id, None)?.0;
        if notifs.is_empty() {
            mind::println!("(no notifications)");
            return Ok(());
        }
        for n in &notifs {
            mind::print!("{}", cli::format_notification_cli(n));
        }
        Ok(())
    })();
    wipe_string(token);
    res
}

fn fetch_notifications_auto(
    client: &mut MastClient,
    token: &str,
    limit: usize,
    since_id: Option<&str>,
    max_id: Option<&str>,
) -> Result<(Vec<Notification>, LinkPage), Fail> {
    let p_v2 = mastodon::notifications_path(true, limit, since_id, max_id)
        .map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e.as_str())))?;
    if let Ok((st, link, doc)) = client.request_json(Method::Get, &p_v2, Some(token), None, None) {
        if let Ok(items) = mastodon::decode_notifications(&doc, Some(token), true) {
            return Ok((items, link));
        }
        let _ = st;
    }
    let p_v1 = mastodon::notifications_path(false, limit, since_id, max_id)
        .map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e.as_str())))?;
    let (st, link, doc) = client.request_json(Method::Get, &p_v1, Some(token), None, None)?;
    let items = mastodon::decode_notifications(&doc, Some(token), true)
        .map_err(|e| api_error_to_fail(st, e, Some(token)))?;
    Ok((items, link))
}

#[inline(never)]
fn cmd_stream(
    alias_override: Option<&str>,
    topic: StreamTopic,
    max_events: usize,
    timeout_secs: u32,
) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut parser = IsolatedParser::new();

    let res = (|| -> Result<(), Fail> {
        let ip = resolve_host(&cfg.host, cfg.address, cfg.port, false)?;
        let session = open_tls_session(&cfg.host, ip, cfg.port, cfg.pin.as_ref())?;
        let authority = if cfg.port == 443 {
            cfg.host.clone()
        } else {
            format!("{}:{}", cfg.host, cfg.port)
        };
        let path = mastodon::streaming_path(&topic);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {authority}\r\nAuthorization: Bearer {token}\r\nAccept: text/event-stream\r\nCache-Control: no-cache\r\n\r\n"
        );
        let mut link = TlsLink::new(session, 2000, true);
        let send_res = link.send(req.as_bytes());
        wipe_string(req);
        send_res.map_err(|_| Fail(EXIT_NO_ANSWER, String::from("SSE stream send failed")))?;

        let deadline = now_ms() + (timeout_secs as usize) * 1000;
        let mut head_done = false;
        let mut head_buf = Vec::with_capacity(1024);
        let mut framer = StreamFramer::new();
        let mut raw_events = Vec::new();
        let mut count = 0usize;
        let mut chunk = [0u8; 1024];

        while count < max_events && now_ms() < deadline {
            match tls::receive(TLS, link.session, chunk.len() as u32, &mut chunk) {
                Ok(Ok(n)) if n > 0 => {
                    let slice = &chunk[..n as usize];
                    if !head_done {
                        head_buf.extend_from_slice(slice);
                        if let Some(pos) = find_double_crlf(&head_buf) {
                            let mut svc = mind::parse::Service(parser.endpoint());
                            let parsed = svc.head(&head_buf[..pos - 4]).map_err(|_| {
                                Fail(EXIT_REFUSED, String::from("parse service refused SSE HTTP head"))
                            })?;
                            if parsed.status != 200 {
                                return Err(Fail(
                                    EXIT_REFUSED,
                                    format!("SSE stream HTTP {}", parsed.status),
                                ));
                            }
                            head_done = true;
                            if pos < head_buf.len() {
                                framer
                                    .push(&head_buf[pos..], &mut raw_events)
                                    .map_err(|_| Fail(EXIT_REFUSED, String::from("SSE event exceeded 16 KiB")))?;
                            }
                        }
                    } else {
                        framer
                            .push(slice, &mut raw_events)
                            .map_err(|_| Fail(EXIT_REFUSED, String::from("SSE event exceeded 16 KiB")))?;
                    }

                    for ev in raw_events.drain(..) {
                        let decoded = mastodon::decode_stream_event_with(
                            &ev,
                            Some(&token),
                            true,
                            |b| {
                                parser
                                    .parse_json(b)
                                    .map_err(|_| ApiError::Malformed("SSE JSON parse failed"))
                            },
                        )
                        .map_err(|e| api_error_to_fail(200, e, Some(&token)))?;
                        match decoded {
                            StreamEvent::Update(st) => {
                                mind::println!("EVENT update [{}]", st.id);
                                mind::print!("{}", cli::format_status_cli(&st));
                                count += 1;
                            }
                            StreamEvent::StatusUpdate(st) => {
                                mind::println!("EVENT status.update [{}]", st.id);
                                mind::print!("{}", cli::format_status_cli(&st));
                                count += 1;
                            }
                            StreamEvent::Notification(notif) => {
                                mind::println!("EVENT notification [{}]", notif.id);
                                mind::print!("{}", cli::format_notification_cli(&notif));
                                count += 1;
                            }
                            StreamEvent::Delete(del_id) => {
                                mind::println!("EVENT delete [{del_id}]");
                                count += 1;
                            }
                            StreamEvent::Unknown { kind, data } => {
                                mind::println!("EVENT {kind}: {data}");
                                count += 1;
                            }
                        }
                        if count >= max_events {
                            break;
                        }
                    }
                }
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {
                    let _ = mind::time::sleep(25);
                }
                Ok(Err(tls::Error::Closed)) => break,
                _ => return Err(Fail(EXIT_NO_ANSWER, String::from("SSE TLS stream error"))),
            }
        }
        if count == 0 {
            return Err(Fail(
                EXIT_NO_ANSWER,
                format!("no SSE events received within {timeout_secs} s"),
            ));
        }
        Ok(())
    })();
    wipe_string(token);
    res
}

#[inline(never)]
fn cmd_media_get(alias_override: Option<&str>, target: &str, dest_path: &str) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let media_url = if target.starts_with("https://") {
            String::from(target)
        } else if target.starts_with("http://") {
            return Err(Fail(
                EXIT_REFUSED,
                String::from("plain http:// media URL refused; HTTPS required"),
            ));
        } else {
            let path = format!("/api/v1/statuses/{}", mastodon::url_encode_component(target));
            let (st_code, _, doc) =
                client.request_json(Method::Get, &path, Some(&token), None, None)?;
            let st = mastodon::decode_status(&doc, Some(&token), true)
                .map_err(|e| api_error_to_fail(st_code, e, Some(&token)))?;
            let t = st.display_target();
            let Some(m) = t.media_attachments.first() else {
                return Err(Fail(
                    EXIT_REFUSED,
                    format!("status [{}] has no media attachments", t.id),
                ));
            };
            let Some(u) = m.download_url() else {
                return Err(Fail(
                    EXIT_NO_ANSWER,
                    String::from("media attachment has no download URL yet (still processing)"),
                ));
            };
            if u.starts_with('/') {
                format!("{}{u}", cfg.instance_base)
            } else {
                String::from(u)
            }
        };
        let written = download_https_to_file(&cfg, &mut client.parser, &media_url, dest_path)?;
        mind::println!("mast: saved {written} bytes to {dest_path}");
        Ok(())
    })();
    wipe_string(token);
    res
}

fn download_https_to_file(
    cfg: &AccountConfig,
    parser: &mut IsolatedParser,
    media_url: &str,
    dest_path: &str,
) -> Result<u64, Fail> {
    let full = if media_url.starts_with('/') {
        format!("{}{media_url}", cfg.instance_base)
    } else {
        String::from(media_url)
    };
    let url = Url::parse(&full).map_err(|_| Fail(EXIT_NO_ANSWER, String::from("malformed media HTTPS URL")))?;
    if !url.https {
        return Err(Fail(
            EXIT_REFUSED,
            String::from("refusing plain HTTP media URL; TLS 1.3 required"),
        ));
    }
    let same_instance = url.host.eq_ignore_ascii_case(&cfg.host) && url.port == cfg.port;
    let ip = resolve_host(
        url.host,
        same_instance.then_some(cfg.address).flatten(),
        url.port,
        !same_instance,
    )?;
    let pin = if same_instance { cfg.pin.as_ref() } else { None };
    let session = open_tls_session(url.host, ip, url.port, pin)?;
    let mut conn = Box::new(Connection::new(TlsLink::new(session, CALL_IDLE_MS, false)));
    let mut svc = mind::parse::Service(parser.endpoint());
    let mut resp = conn
        .request(Method::Get, &url, &[], None, &mut svc, false)
        .map_err(|e| Fail(EXIT_NO_ANSWER, format!("media HTTPS download failed ({e:?})")))?;
    if resp.status != 200 {
        return Err(Fail(EXIT_REFUSED, format!("media download HTTP {}", resp.status)));
    }

    mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    let mut out_file = File::create(dest_path).map_err(|e| Fail(EXIT_NO_ANSWER, format!("{dest_path}: {e:?}")))?;
    let mut written = 0u64;
    let mut chunk = [0u8; 4096];
    loop {
        let n = resp
            .read(&mut chunk)
            .map_err(|e| Fail(EXIT_NO_ANSWER, format!("media stream read failed ({e:?})")))?;
        if n == 0 {
            break;
        }
        if written + n as u64 > MAX_DOWNLOAD_BYTES {
            return Err(Fail(EXIT_REFUSED, String::from("media download exceeds 32 MiB cap")));
        }
        out_file
            .write_at(written as usize, &chunk[..n])
            .map_err(|e| Fail(EXIT_NO_ANSWER, format!("{dest_path}: {e:?}")))?;
        written += n as u64;
    }
    let _ = out_file.flush();
    Ok(written)
}

#[inline(never)]
fn cmd_search(alias_override: Option<&str>, query: &str, limit: usize) -> Result<(), Fail> {
    let alias = resolve_active_alias(alias_override)?;
    let cfg = load_account_config(&alias)?;
    let token = load_bearer_token(&alias)?;
    let mut client = MastClient::from_config(&cfg);
    let res = (|| -> Result<(), Fail> {
        let path = mastodon::search_path(query, limit, true)
            .map_err(|e| Fail(EXIT_NO_ANSWER, String::from(e.as_str())))?;
        let (st_code, _, doc) =
            client.request_json(Method::Get, &path, Some(&token), None, None)?;
        let sr = mastodon::decode_search_results(&doc, Some(&token), true)
            .map_err(|e| api_error_to_fail(st_code, e, Some(&token)))?;
        mind::print!("{}", cli::format_search_cli(&sr));
        Ok(())
    })();
    wipe_string(token);
    res
}

// ============================================================================
// Full-Screen `mind::tui` Mode (`mast` invoked with no subcommand)
// ============================================================================

#[inline(never)]
fn cmd_tui(info: &'static BootInfo, alias_override: Option<&str>) -> Result<(), Fail> {
    let alias = match resolve_active_alias(alias_override) {
        Ok(a) => a,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(e);
        }
    };
    let cfg = match load_account_config(&alias) {
        Ok(c) => c,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(e);
        }
    };
    let token = match load_bearer_token(&alias) {
        Ok(t) => t,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(e);
        }
    };

    if !mind::windowed::requested() {
        wipe_string(token);
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(
            EXIT_NO_ANSWER,
            String::from("mast (TUI) opens a window in wm: start wm, open the shell window (Ctrl+Alt+F5), and run mast there"),
        ));
    }
    let Some(mut term) = tui::Terminal::open(info, "mast") else {
        wipe_string(token);
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(EXIT_NO_ANSWER, String::from("window broker gave no window")));
    };
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        wipe_string(token);
        mind::println!(
            "mast: no window manager shows its window: start wm, then run mast in the shell's window there (Ctrl+Alt+F5)"
        );
        mind::sys::call(SYSCALL_EXIT, EXIT_NO_ANSWER as usize, 0);
        unreachable!();
    }

    let mut client = MastClient::from_config(&cfg);
    let label = format!("@{} ({})", cfg.acct, cfg.instance_base);
    let mut screen = MastScreen::new(label, cfg.max_characters);

    let draw = |term: &mut tui::Terminal, screen: &mut MastScreen| {
        let cursor = {
            let mut grid = term.grid();
            screen.draw(&mut grid, &tui::DARK)
        };
        term.set_cursor(cursor);
        term.present();
    };

    screen.status_line = format!("Loading Home timeline from {}…", cfg.instance_base);
    draw(&mut term, &mut screen);

    let res = (|| -> Result<(), Fail> {
        load_tab_into_screen(&mut client, &alias, &token, FeedTab::Home, None, false, &mut screen);
        let mut sse_live = LiveSseConnection::open(&cfg, &token, &StreamTopic::User).ok();
        draw(&mut term, &mut screen);

        let mut last_sse_poll = now_ms();
        loop {
            if let Some(key) = mind::input::wait_key(250) {
                let seed = mind::random::u64().unwrap_or_else(|| now_ms() as u64);
                let action = screen.key(key, seed);
                match action {
                    MastAction::None => {}
                    MastAction::Quit => return Ok(()),
                    MastAction::SwitchTab(tab) => {
                        screen.status_line = format!("Loading {}…", tab.title());
                        draw(&mut term, &mut screen);
                        load_tab_into_screen(&mut client, &alias, &token, tab, None, false, &mut screen);
                    }
                    MastAction::Refresh => {
                        screen.status_line = format!("Refreshing {}…", screen.tab.title());
                        draw(&mut term, &mut screen);
                        let tab = screen.tab;
                        load_tab_into_screen(&mut client, &alias, &token, tab, None, true, &mut screen);
                    }
                    MastAction::NextPage => {
                        if let Some(max_id) = screen.next_max_id.clone() {
                            let tab = screen.tab;
                            screen.status_line = format!("Loading next page (max_id={max_id})…");
                            draw(&mut term, &mut screen);
                            load_tab_into_screen(
                                &mut client,
                                &alias,
                                &token,
                                tab,
                                Some(&max_id),
                                false,
                                &mut screen,
                            );
                        } else {
                            screen.status_line = String::from("No Link rel=\"next\" cursor on this page");
                        }
                    }
                    MastAction::OpenThread(status_id) => {
                        screen.status_line = format!("Loading thread context for [{status_id}]…");
                        draw(&mut term, &mut screen);
                        let enc = mastodon::url_encode_component(&status_id);
                        let focal_res = client
                            .request_json(
                                Method::Get,
                                &format!("/api/v1/statuses/{enc}"),
                                Some(&token),
                                None,
                                None,
                            )
                            .and_then(|(sc, _, doc)| {
                                mastodon::decode_status(&doc, Some(&token), true)
                                    .map_err(|e| api_error_to_fail(sc, e, Some(&token)))
                            });
                        let ctx_res = client
                            .request_json(
                                Method::Get,
                                &format!("/api/v1/statuses/{enc}/context"),
                                Some(&token),
                                None,
                                None,
                            )
                            .and_then(|(sc, _, doc)| {
                                mastodon::decode_status_context(&doc, Some(&token), true)
                                    .map_err(|e| api_error_to_fail(sc, e, Some(&token)))
                            });
                        match (focal_res, ctx_res) {
                            (Ok(focal), Ok(ctx)) => {
                                let total = ctx.ancestors.len() + 1 + ctx.descendants.len();
                                screen.open_thread_view(focal, ctx);
                                screen.status_line =
                                    format!("Thread [{status_id}] ({total} posts)");
                            }
                            (Err(Fail(_, why)), _) | (_, Err(Fail(_, why))) => {
                                screen.status_line = mastodon::redact_token(&why, Some(&token));
                            }
                        }
                    }
                    MastAction::ToggleBoost { status_id, undo } => {
                        tui_toggle_action(
                            &mut client,
                            &token,
                            &status_id,
                            if undo { "unreblog" } else { "reblog" },
                            &mut screen,
                        );
                    }
                    MastAction::ToggleFav { status_id, undo } => {
                        tui_toggle_action(
                            &mut client,
                            &token,
                            &status_id,
                            if undo { "unfavourite" } else { "favourite" },
                            &mut screen,
                        );
                    }
                    MastAction::ToggleBookmark { status_id, undo } => {
                        tui_toggle_action(
                            &mut client,
                            &token,
                            &status_id,
                            if undo { "unbookmark" } else { "bookmark" },
                            &mut screen,
                        );
                    }
                    MastAction::Search(query) => {
                        screen.status_line = format!("Searching \"{query}\"…");
                        draw(&mut term, &mut screen);
                        match mastodon::search_path(&query, 20, true).map_err(|e| {
                            Fail(EXIT_NO_ANSWER, String::from(e.as_str()))
                        }) {
                            Ok(path) => {
                                match client.request_json(
                                    Method::Get,
                                    &path,
                                    Some(&token),
                                    None,
                                    None,
                                ) {
                                    Ok((sc, _, doc)) => {
                                        match mastodon::decode_search_results(&doc, Some(&token), true) {
                                            Ok(sr) => {
                                                screen.status_line = format!(
                                                    "Search complete ({} posts)",
                                                    sr.statuses.len()
                                                );
                                                screen.set_search_results(&query, sr);
                                            }
                                            Err(e) => {
                                                screen.status_line =
                                                    api_error_to_fail(sc, e, Some(&token)).1;
                                            }
                                        }
                                    }
                                    Err(Fail(_, why)) => {
                                        screen.status_line =
                                            mastodon::redact_token(&why, Some(&token));
                                    }
                                }
                            }
                            Err(Fail(_, why)) => screen.status_line = why,
                        }
                    }
                    MastAction::DownloadMedia { url, dest_path } => {
                        screen.status_line = format!("Downloading media to {dest_path}…");
                        draw(&mut term, &mut screen);
                        match download_https_to_file(&cfg, &mut client.parser, &url, &dest_path) {
                            Ok(bytes) => {
                                screen.status_line =
                                    format!("Saved {bytes} bytes to {dest_path}");
                            }
                            Err(Fail(_, why)) => {
                                screen.status_line = mastodon::redact_token(&why, Some(&token));
                            }
                        }
                    }
                    MastAction::SubmitPost(draft) => {
                        screen.status_line = format!(
                            "Publishing post (Idempotency-Key={})…",
                            draft.idempotency_key
                        );
                        draw(&mut term, &mut screen);
                        match submit_tui_draft(&mut client, &token, &draft, screen.max_characters) {
                            Ok(created) => {
                                let cid = created.id.clone();
                                if matches!(screen.tab, FeedTab::Home | FeedTab::Local | FeedTab::Federated) {
                                    screen.prepend_live_status(created);
                                }
                                screen.close_compose();
                                screen.status_line = format!("Published post [{cid}]");
                            }
                            Err(Fail(_, why)) => {
                                screen.release_compose_lock();
                                screen.status_line = mastodon::redact_token(&why, Some(&token));
                            }
                        }
                    }
                }
                draw(&mut term, &mut screen);
            } else {
                let mut dirty = mind::windowed::resize_pending();
                if now_ms().saturating_sub(last_sse_poll) >= 500 {
                    last_sse_poll = now_ms();
                    if let Some(live) = &mut sse_live {
                        let mut raw_evs = Vec::new();
                        live.poll_raw_events(&mut raw_evs);
                        for ev in &raw_evs {
                            if let Ok(sev) = mastodon::decode_stream_event_with(
                                ev,
                                Some(&token),
                                true,
                                |b| {
                                    client
                                        .parser
                                        .parse_json(b)
                                        .map_err(|_| ApiError::Malformed("SSE JSON parse failed"))
                                },
                            ) {
                                match sev {
                                    StreamEvent::Update(st) => {
                                        if matches!(
                                            screen.tab,
                                            FeedTab::Home | FeedTab::Local | FeedTab::Federated
                                        ) {
                                            screen.prepend_live_status(st);
                                            dirty = true;
                                        }
                                    }
                                    StreamEvent::StatusUpdate(st) => {
                                        screen.apply_updated_status(st);
                                        dirty = true;
                                    }
                                    StreamEvent::Notification(notif) => {
                                        if screen.tab == FeedTab::Notifications {
                                            screen.notifications.insert(0, notif);
                                        } else {
                                            screen.unread_notifs += 1;
                                        }
                                        dirty = true;
                                    }
                                    StreamEvent::Delete(del_id) => {
                                        screen.remove_deleted_status(&del_id);
                                        dirty = true;
                                    }
                                    StreamEvent::Unknown { .. } => {}
                                }
                            }
                        }
                    }
                }
                if dirty {
                    draw(&mut term, &mut screen);
                }
            }
        }
    })();

    wipe_string(token);
    res
}

fn load_tab_into_screen(
    client: &mut MastClient,
    alias: &str,
    token: &str,
    tab: FeedTab,
    max_id: Option<&str>,
    keep_selection: bool,
    screen: &mut MastScreen,
) {
    screen.tab = tab;
    if tab == FeedTab::Notifications {
        match fetch_notifications_auto(client, token, 20, None, max_id) {
            Ok((items, link)) => {
                let count = items.len();
                screen.set_notifications(items, link.max_id);
                screen.status_line = format!("Loaded {count} notifications");
            }
            Err(Fail(_, why)) => {
                screen.status_line = mastodon::redact_token(&why, Some(token));
            }
        }
        return;
    }
    let Some(feed) = tab.timeline_feed() else {
        return;
    };
    let Ok(path) = mastodon::timeline_path(&feed, 20, max_id, None, None) else {
        return;
    };
    match client.request_json(Method::Get, &path, Some(token), None, None) {
        Ok((sc, link, doc)) => match mastodon::decode_statuses(&doc, Some(token), true) {
            Ok(items) => {
                let count = items.len();
                save_cursor_link(alias, &feed.cursor_key(), &link);
                screen.set_statuses(items, link.max_id, keep_selection);
                screen.status_line = format!("{} ({count} posts)", tab.title());
            }
            Err(e) => screen.status_line = api_error_to_fail(sc, e, Some(token)).1,
        },
        Err(Fail(_, why)) => screen.status_line = mastodon::redact_token(&why, Some(token)),
    }
}

fn tui_toggle_action(
    client: &mut MastClient,
    token: &str,
    status_id: &str,
    endpoint_verb: &str,
    screen: &mut MastScreen,
) {
    let path = format!(
        "/api/v1/statuses/{}/{endpoint_verb}",
        mastodon::url_encode_component(status_id)
    );
    match client.request_json(Method::Post, &path, Some(token), Some("{}"), None) {
        Ok((sc, _, doc)) => match mastodon::decode_status(&doc, Some(token), true) {
            Ok(updated) => {
                screen.apply_updated_status(updated);
                screen.status_line = format!("{endpoint_verb} [{status_id}]");
            }
            Err(e) => screen.status_line = api_error_to_fail(sc, e, Some(token)).1,
        },
        Err(Fail(_, why)) => screen.status_line = mastodon::redact_token(&why, Some(token)),
    }
}

fn submit_tui_draft(
    client: &mut MastClient,
    token: &str,
    draft: &ComposeDraft,
    max_chars: usize,
) -> Result<Status, Fail> {
    let mut media_ids = Vec::new();
    let mp = draft.media_path.trim();
    if !mp.is_empty() {
        let alt = (!draft.alt_text.trim().is_empty()).then_some(draft.alt_text.trim());
        let uploaded = client.upload_media_file(token, mp, alt)?;
        media_ids.push(uploaded.id);
    }
    let cw = (!draft.cw.trim().is_empty()).then(|| String::from(draft.cw.trim()));
    let req = PostStatus {
        status: draft.body.clone(),
        spoiler_text: cw,
        sensitive: false,
        visibility: draft.visibility,
        in_reply_to_id: draft.in_reply_to_id.clone(),
        media_ids,
        language: None,
        poll_options: Vec::new(),
        poll_expires_in: None,
        poll_multiple: false,
    };
    let req_json = mastodon::encode_post_status(&req, max_chars)
        .map_err(|e| Fail(EXIT_REFUSED, String::from(e.as_str())))?;
    let (sc, _, doc) = client.request_json(
        Method::Post,
        "/api/v1/statuses",
        Some(token),
        Some(&req_json),
        Some(&draft.idempotency_key),
    )?;
    mastodon::decode_status(&doc, Some(token), true)
        .map_err(|e| api_error_to_fail(sc, e, Some(token)))
}

// ============================================================================
// Entry Point & Dispatch
// ============================================================================

fn dispatch(info: &'static BootInfo, alias: Option<String>, cmd: Command) -> Result<(), Fail> {
    if !matches!(cmd, Command::Tui) {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
    }
    let acc = alias.as_deref();
    match cmd {
        Command::Help => {
            mind::println!("{USAGE}");
            Ok(())
        }
        Command::Tui => cmd_tui(info, acc),
        Command::Login {
            instance,
            token_file,
            code_file,
            prepare_pkce,
            pin,
        } => cmd_login(
            acc,
            &instance,
            token_file.as_deref(),
            code_file.as_deref(),
            prepare_pkce,
            pin,
        ),
        Command::Logout => cmd_logout(acc),
        Command::Me => cmd_me(acc),
        Command::Timeline {
            feed,
            limit,
            max_id,
            min_id,
            next_page,
        } => cmd_timeline(acc, feed, limit, max_id, min_id, next_page),
        Command::Thread { status_id } => cmd_thread(acc, &status_id),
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
        } => cmd_post(
            acc,
            text.as_deref(),
            file.as_deref(),
            cw,
            visibility,
            lang,
            reply_to,
            media,
            poll_options,
            poll_expires,
            idempotency_key,
        ),
        Command::Edit {
            status_id,
            text,
            file,
            cw,
        } => cmd_edit(acc, &status_id, text.as_deref(), file.as_deref(), cw),
        Command::Delete { status_id } => cmd_delete(acc, &status_id),
        Command::Boost { status_id, undo } => {
            cmd_toggle_status(acc, &status_id, "reblog", "unreblog", undo)
        }
        Command::Fav { status_id, undo } => {
            cmd_toggle_status(acc, &status_id, "favourite", "unfavourite", undo)
        }
        Command::Bookmark { status_id, undo } => {
            cmd_toggle_status(acc, &status_id, "bookmark", "unbookmark", undo)
        }
        Command::AccountAction { op, target } => cmd_account_action(acc, op, &target),
        Command::Notifications { since_id, limit } => {
            cmd_notifications(acc, since_id.as_deref(), limit)
        }
        Command::Stream {
            topic,
            max_events,
            timeout_secs,
        } => cmd_stream(acc, topic, max_events, timeout_secs),
        Command::MediaGet { target, dest_path } => cmd_media_get(acc, &target, &dest_path),
        Command::Search { query, limit } => cmd_search(acc, &query, limit),
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!(
        "mast — Mastodon / Fediverse console and full-screen TUI client over HTTPS / TLS 1.3 (254-COM-0013).\n\
         Transport: TLS 1.3 without end-to-end encryption — instance operators can read posts, including direct/mentioned-only posts (MC-12.3).\n\
         Authority: OAuth 2.0 + PKCE secrets in keystore (never raw on argv, MC-10.3), isolated `parse` session (MC-11.11).\n\
         Usage: mast | mast login <https://instance> | mast timeline [home|local|federated] [--next] | mast post <text> | mast stream | mast help\n\
         Exit statuses: 0 ok, 1 refused (policy MC-11.6, TLS certificate, OAuth/API or limit error), 2 usage or timeout/no answer."
    );
    let raw_args = mind::process::args_str();
    let (alias, cmd) = match cli::parse_args(raw_args) {
        Ok(parsed) => parsed,
        Err((code, msg)) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            mind::println!("mast: {msg}");
            mind::process::exit_with(code as u32);
        }
    };
    match dispatch(info, alias, cmd) {
        Ok(()) => mind::process::exit_with(EXIT_OK as u32),
        Err(Fail(code, msg)) => {
            mind::println!("mast: {}", mastodon::redact_token(&msg, None));
            mind::process::exit_with(code as u32);
        }
    }
}
