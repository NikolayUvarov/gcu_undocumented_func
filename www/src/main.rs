#![no_std]
#![no_main]
// www (255-COM-0008; issues/255-text-web-browser.md): MIND Core's Lynx-manner text web browser over HTTPS / TLS 1.3.
//
// Authority & boundaries (MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.11, MC-12.3):
// - flow grants for `www` in `netpolicy.txt` (including `www browse ...`, 000-NET-0049) or runtime `socket::ask` user
//   consent (`MC-11.6`);
// - launcher's TLS 1.3 client badged `BADGE_TLS_NO_DEVICE` (`SLOT_TLS`), verified against `tlsroots.pem`; plain
//   `http://` refused by default unless `--insecure-http` or interactive confirmation is given, and shown as PLAIN HTTP;
// - isolated per-session `parse` helper (`SLOT_PARSE` / `Endpoint::LOADER`, `MC-11.11`) for BOTH HTTP response heads
//   and WHATWG HTML5 tokenization & tree construction (`parse.wit` 5.2), so `www` holds cookies and credentials without
//   parsing raw HTTP headers or raw HTML in its own process (`MC-11.5`, `MC-11.11`);
// - cookies (`RFC 6265`) off by default, kept in `SLOT_OWN` only for hosts the user explicitly allows, never third-party;
// - `SLOT_WINDOW` dropped on `--dump` / `-o` CLI runs so console runs open no window; `SLOT_FILE` used only when saving
//   into `ram:` or `data/`.
extern crate alloc;

#[allow(dead_code)]
mod cli;
#[allow(dead_code)]
mod cookie;
#[allow(dead_code)]
mod view;

pub use mind::{font16, html, keys, tui};

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use cli::{
    HeadExtras, Options, EXIT_CERT, EXIT_DENIED, EXIT_HTTP_PLAIN, EXIT_HTTP_STATUS, EXIT_NET, EXIT_REDIRECTS,
    EXIT_STATE, EXIT_USAGE,
};
use cookie::{CookieJar, CookieOutcome};
use html::{FormEnctype, FormFieldKind, FormMethod, HtmlForm};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK, SLOT_PARSE, SLOT_SHELL, SLOT_TLS, SLOT_WINDOW, SYSCALL_EXIT,
};
use mind::fs::File;
use mind::http::{self, Connection, Method, Parser, Transport, Url};
use mind::http_coding;
use mind::idl::{shell, socket};
use mind::ipc::Endpoint;
use mind::multipart::{Multipart, Part};
use mind::tls;
use view::{BrowserAction, BrowserView, LoadedDoc};

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_NETWORK
        | REQUEST_PARSE
        | REQUEST_TLS
        | REQUEST_OWN
        | REQUEST_FILES
        | REQUEST_SECRET_LINE
        | REQUEST_WINDOW
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SHARED_PARSE: Endpoint = Endpoint(SLOT_PARSE);

const CONNECT_MS: u32 = 15_000;
const IDLE_MS: usize = 20_000;
const ANSWER_MS: usize = 90_000;
const MAX_BODY_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB decoded page/download cap
const REDIRECTS_MAX: usize = 10;
const COOKIES_FILE: &str = "cookies";
const BOOKMARKS_FILE: &str = "bookmarks.html";

struct Fail(i32, String);

fn now_ms() -> usize {
    mind::time::uptime_ms()
}

fn unix_now_utc() -> u64 {
    mind::rtc::local_now_in(mind::rtc::Zone::UTC)
        .map(|(days, secs)| 946_684_800u64 + days as u64 * 86_400 + secs as u64)
        .unwrap_or(1_767_225_600)
}

fn use_user_vfs() -> Result<(), Fail> {
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_STATE,
            String::from("no user file capability granted by launcher"),
        ));
    }
    mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    Ok(())
}

enum RawLink {
    Tcp(u32),
    Tls { session: u32, peer: tls::Peer },
}

struct NetTransport {
    link: RawLink,
}

impl NetTransport {
    fn tls_peer(&self) -> Option<tls::Peer> {
        match self.link {
            RawLink::Tls { peer, .. } => Some(peer),
            RawLink::Tcp(_) => None,
        }
    }
}

impl Transport for NetTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0usize, now_ms() + IDLE_MS);
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            let n = match self.link {
                RawLink::Tcp(s) => match socket::tcp_send(STACK, s, &data[sent..end]) {
                    Ok(Ok(n)) => n as usize,
                    _ => return Err(http::Error::Transport),
                },
                RawLink::Tls { session: s, .. } => match tls::send(TLS, s, &data[sent..end]) {
                    Ok(Ok(n)) => n as usize,
                    Ok(Err(tls::Error::Again)) => 0,
                    _ => return Err(http::Error::Transport),
                },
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
        let (until, cap) = (now_ms() + IDLE_MS, buffer.len().min(4096));
        loop {
            let got = match self.link {
                RawLink::Tcp(s) => match socket::tcp_receive(STACK, s, cap as u32, &mut buffer[..cap]) {
                    Ok(Ok(n)) => n as usize,
                    Ok(Err(socket::Error::Closed)) => return Ok(0),
                    Ok(Err(socket::Error::Again)) => 0,
                    _ => return Err(http::Error::Transport),
                },
                RawLink::Tls { session: s, .. } => match tls::receive(TLS, s, cap as u32, &mut buffer[..cap]) {
                    Ok(Ok(n)) => n as usize,
                    Ok(Err(tls::Error::Closed)) => return Ok(0),
                    Ok(Err(tls::Error::Again)) => 0,
                    _ => return Err(http::Error::Transport),
                },
            };
            if got > 0 {
                return Ok(got);
            }
            if now_ms() >= until {
                return Err(http::Error::Transport);
            }
            mind::time::sleep(5);
        }
    }
}

impl Drop for NetTransport {
    fn drop(&mut self) {
        match self.link {
            RawLink::Tcp(s) => {
                let _ = socket::close(STACK, s);
            }
            RawLink::Tls { session: s, .. } => {
                let _ = tls::close(TLS, s);
            }
        }
    }
}

const BROWSER_HEAD_MAX: usize = 32_768;

struct PrefetchedHeadState<'s> {
    session: &'s mut mind::parse::Session,
    parsed: Option<http::Head>,
    extras: HeadExtras,
}

struct HeadPrefetchTransport<'s, 'r> {
    inner: NetTransport,
    state: &'r core::cell::RefCell<PrefetchedHeadState<'s>>,
    head_done: bool,
    preface: Vec<u8>,
    preface_pos: usize,
}

impl<'s, 'r> HeadPrefetchTransport<'s, 'r> {
    fn new(inner: NetTransport, state: &'r core::cell::RefCell<PrefetchedHeadState<'s>>) -> Self {
        Self {
            inner,
            state,
            head_done: false,
            preface: Vec::new(),
            preface_pos: 0,
        }
    }

    fn prefetch_response_head(&mut self) -> Result<(), http::Error> {
        let mut raw = Vec::new();
        let mut scan_from = 0usize;
        let mut chunk = [0u8; 4096];
        loop {
            if raw.len() >= 4 {
                if let Some(rel) = raw[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
                    let head_end = scan_from + rel;
                    if head_end > BROWSER_HEAD_MAX {
                        return Err(http::Error::Head);
                    }
                    let (parsed, charset, set_cookies) = {
                        let mut st = self.state.borrow_mut();
                        st.session.head_with_extras(&raw[..head_end])?
                    };
                    if (100..200).contains(&parsed.status) {
                        raw.drain(..head_end + 4);
                        scan_from = 0;
                        continue;
                    }
                    {
                        let mut st = self.state.borrow_mut();
                        st.parsed = Some(parsed);
                        st.extras = HeadExtras { set_cookies, charset };
                    }
                    let leftover = &raw[head_end + 4..];
                    let stub = b"HTTP/1.1 200 OK\r\n\r\n";
                    self.preface = Vec::with_capacity(stub.len() + leftover.len());
                    self.preface.extend_from_slice(stub);
                    self.preface.extend_from_slice(leftover);
                    self.preface_pos = 0;
                    self.head_done = true;
                    return Ok(());
                }
                scan_from = raw.len().saturating_sub(3);
            }
            if raw.len() > BROWSER_HEAD_MAX + 4 {
                return Err(http::Error::Head);
            }
            let got = self.inner.receive(&mut chunk)?;
            if got == 0 {
                return Err(http::Error::Closed);
            }
            raw.extend_from_slice(&chunk[..got]);
        }
    }
}

impl Transport for HeadPrefetchTransport<'_, '_> {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        self.inner.send(data)
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        if !self.head_done {
            self.prefetch_response_head()?;
        }
        if self.preface_pos < self.preface.len() {
            let n = (self.preface.len() - self.preface_pos).min(buffer.len());
            buffer[..n].copy_from_slice(&self.preface[self.preface_pos..self.preface_pos + n]);
            self.preface_pos += n;
            if self.preface_pos >= self.preface.len() {
                self.preface = Vec::new();
                self.preface_pos = 0;
            }
            return Ok(n);
        }
        self.inner.receive(buffer)
    }
}

/// Hands the HTTP response head already validated inside the isolated `parse` session (`parse.wit` 5.2, `MC-11.11`,
/// up to 32 KiB) back to `mind::http::Connection`.
struct BrowserHeadParser<'s, 'r> {
    state: &'r core::cell::RefCell<PrefetchedHeadState<'s>>,
}

impl Parser for BrowserHeadParser<'_, '_> {
    fn head(&mut self, _stub_head: &[u8]) -> Result<http::Head, http::Error> {
        self.state.borrow_mut().parsed.take().ok_or(http::Error::Head)
    }
}

fn parse_ipv4(text: &str) -> Option<u32> {
    let mut octets = [0u8; 4];
    let mut parts = text.split('.');
    for slot in &mut octets {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(octets))
}

enum ConnectDenied {
    Policy,
    Fail(Fail),
}

fn resolve_address(host: &str) -> Result<u32, ConnectDenied> {
    if let Some(ip) = parse_ipv4(host) {
        return Ok(ip);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(ip)) => Ok(ip),
        Ok(Err(socket::Error::Denied)) => Err(ConnectDenied::Policy),
        Ok(Err(e)) => Err(ConnectDenied::Fail(Fail(
            EXIT_NET,
            format!("{host}: DNS resolution failed ({e:?})"),
        ))),
        Err(_) => Err(ConnectDenied::Fail(Fail(
            EXIT_DENIED,
            format!("{host}: no network grant (MC-11.6)"),
        ))),
    }
}

fn ask_runtime_grant(url: &Url<'_>, redirected: bool) -> Result<u32, Fail> {
    let why = if redirected {
        "a redirect while browsing in www"
    } else {
        "the URL opened in www"
    };
    let id = match socket::ask(STACK, url.host, url.port, why) {
        Ok(Ok(id)) => id,
        Ok(Err(e)) => {
            return Err(Fail(
                EXIT_DENIED,
                format!(
                    "{}:{}: refused by the network policy (no flow grant for www, MC-11.6: {e:?})",
                    url.host, url.port
                ),
            ))
        }
        Err(_) => {
            return Err(Fail(
                EXIT_DENIED,
                format!("{}:{}: no network grant (MC-11.6)", url.host, url.port),
            ))
        }
    };
    let asked_at = now_ms();
    loop {
        match socket::asked(STACK, id) {
            Ok(Ok(r)) if r.state == socket::QuestionState::Allowed => {
                return Ok(parse_ipv4(url.host).unwrap_or(r.address))
            }
            Ok(Ok(r)) if r.state == socket::QuestionState::Refused => {
                return Err(Fail(
                    EXIT_DENIED,
                    format!("{}:{}: network access refused by user (MC-11.6)", url.host, url.port),
                ))
            }
            Ok(Ok(_)) if now_ms() - asked_at < ANSWER_MS => {
                let _ = mind::time::sleep(250);
            }
            _ => {
                return Err(Fail(
                    EXIT_DENIED,
                    format!("{}:{}: runtime grant question timed out (MC-11.6)", url.host, url.port),
                ))
            }
        }
    }
}

fn open_raw_link(url: &Url<'_>, address: u32) -> Result<RawLink, ConnectDenied> {
    if url.https {
        let session = match tls::attach(TLS, SLOT_NETWORK) {
            Ok(Ok(s)) => s,
            Ok(Err(tls::Error::Denied)) => return Err(ConnectDenied::Policy),
            Ok(Err(e)) => return Err(ConnectDenied::Fail(Fail(EXIT_NET, format!("TLS attach failed ({e:?})")))),
            Err(_) => {
                return Err(ConnectDenied::Fail(Fail(
                    EXIT_NET,
                    String::from("no TLS client lent by launcher"),
                )))
            }
        };
        match tls::connect(TLS, session, url.host, address, url.port, false, CONNECT_MS) {
            Ok(Ok(peer)) => Ok(RawLink::Tls { session, peer }),
            other => {
                let _ = tls::close(TLS, session);
                match other {
                    Ok(Err(tls::Error::Denied)) => Err(ConnectDenied::Policy),
                    Ok(Err(tls::Error::Certificate)) => Err(ConnectDenied::Fail(Fail(
                        EXIT_CERT,
                        format!("{}:{}: server TLS certificate refused", url.host, url.port),
                    ))),
                    Ok(Err(e)) => Err(ConnectDenied::Fail(Fail(
                        EXIT_NET,
                        format!("{}:{}: TLS failed ({e:?})", url.host, url.port),
                    ))),
                    Err(e) => Err(ConnectDenied::Fail(Fail(
                        EXIT_NET,
                        format!("{}:{}: TLS IPC failed ({e:?})", url.host, url.port),
                    ))),
                    Ok(Ok(_)) => unreachable!(),
                }
            }
        }
    } else {
        match socket::tcp_connect(STACK, address, url.port, CONNECT_MS) {
            Ok(Ok(sock)) => Ok(RawLink::Tcp(sock)),
            Ok(Err(socket::Error::Denied)) => Err(ConnectDenied::Policy),
            Ok(Err(e)) => Err(ConnectDenied::Fail(Fail(
                EXIT_NET,
                format!("{}:{}: TCP connect failed ({e:?})", url.host, url.port),
            ))),
            Err(_) => Err(ConnectDenied::Fail(Fail(
                EXIT_DENIED,
                format!("{}:{}: no network grant (MC-11.6)", url.host, url.port),
            ))),
        }
    }
}

fn open_transport(url: &Url<'_>, no_ask: bool, redirected: bool) -> Result<(NetTransport, Option<tls::Peer>), Fail> {
    let link = match resolve_address(url.host).and_then(|ip| open_raw_link(url, ip)) {
        Ok(l) => l,
        Err(ConnectDenied::Fail(f)) => return Err(f),
        Err(ConnectDenied::Policy) if no_ask => {
            return Err(Fail(
                EXIT_DENIED,
                format!(
                    "{}:{}: refused by the network policy (no flow grant for www, MC-11.6)",
                    url.host, url.port
                ),
            ))
        }
        Err(ConnectDenied::Policy) => {
            let allowed_ip = ask_runtime_grant(url, redirected)?;
            match open_raw_link(url, allowed_ip) {
                Ok(l) => l,
                Err(ConnectDenied::Fail(f)) => return Err(f),
                Err(ConnectDenied::Policy) => {
                    return Err(Fail(
                        EXIT_DENIED,
                        format!("{}:{}: denied by network policy (MC-11.6)", url.host, url.port),
                    ))
                }
            }
        }
    };
    let transport = NetTransport { link };
    let peer = transport.tls_peer();
    Ok((transport, peer))
}

enum RequestPayload {
    None,
    UrlEncoded(Vec<u8>),
    MultipartForm {
        fields: Vec<(String, String)>,
        files: Vec<(String, String, String, Vec<u8>)>, // (field_name, filename, media_type, bytes)
    },
}

struct Fetched {
    final_url: String,
    status: u16,
    content_type: String,
    charset: Option<String>,
    body: Vec<u8>,
    is_https: bool,
    tls_peer: Option<tls::Peer>,
    redirect_hops: usize,
    redirect_chain: Vec<(u16, String)>,
    pending_set_cookies: Vec<(String, String, bool, String)>, // (host, path, is_https, raw_line)
}

struct BrowserRuntime {
    parse_session: mind::parse::Session,
    jar: CookieJar,
    no_cookies: bool,
    no_ask: bool,
    insecure_http: bool,
    basic_auth: Option<String>,
}

impl BrowserRuntime {
    fn new(opts: &Options) -> Result<Self, Fail> {
        let now = unix_now_utc();
        let mut jar = load_cookie_jar(now)?;
        if let (true, Some(u)) = (opts.allow_cookies, opts.url.as_deref()) {
            if let Ok(parsed) = Url::parse(u) {
                jar.allow_host(parsed.host);
                save_cookie_jar(&jar, now);
            }
        }
        let basic_auth = match &opts.basic_user {
            None => None,
            Some((user, Some(pass))) => Some(cli::basic_auth_header(user, pass.as_bytes())),
            Some((user, None)) => {
                let mut secret = [0u8; 256];
                let n = prompt_secret_console(user, opts.url.as_deref().unwrap_or(""), &mut secret)?;
                let hdr = cli::basic_auth_header(user, &secret[..n]);
                for b in secret.iter_mut() {
                    unsafe { core::ptr::write_volatile(b, 0) };
                }
                Some(hdr)
            }
        };
        Ok(Self {
            parse_session: mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE),
            jar,
            no_cookies: opts.no_cookies,
            no_ask: opts.no_ask,
            insecure_http: opts.insecure_http,
            basic_auth,
        })
    }

    #[inline(never)]
    fn fetch_url(
        &mut self,
        target_url: &str,
        mut method: Method,
        mut payload: RequestPayload,
        initiator_host: Option<&str>,
        allow_plain_once: bool,
    ) -> Result<Fetched, Fail> {
        if let Some(local_path) = target_url.strip_prefix("file:") {
            return fetch_local_file(target_url, local_path);
        }

        let first = Url::parse(target_url).map_err(|_| Fail(EXIT_USAGE, format!("invalid URL '{target_url}'")))?;
        let (orig_https, orig_host, orig_port) = (first.https, String::from(first.host), first.port);

        let mut current = String::from(target_url);
        let mut hops = 0usize;
        let mut redirect_chain: Vec<(u16, String)> = Vec::new();
        let mut pending_cookies: Vec<(String, String, bool, String)> = Vec::new();

        loop {
            let url = Url::parse(&current).map_err(|_| Fail(EXIT_USAGE, format!("invalid URL '{current}'")))?;
            if !url.https && !self.insecure_http && !allow_plain_once {
                return Err(Fail(
                    EXIT_HTTP_PLAIN,
                    format!("{current}: plain HTTP is not encrypted (pass --insecure-http to allow)"),
                ));
            }

            let (net_transport, tls_peer) = open_transport(&url, self.no_ask, hops > 0)?;
            let head_state = core::cell::RefCell::new(PrefetchedHeadState {
                session: &mut self.parse_session,
                parsed: None,
                extras: HeadExtras::default(),
            });
            let mut conn = Box::new(Connection::new(HeadPrefetchTransport::new(net_transport, &head_state)));
            let mut parser = BrowserHeadParser { state: &head_state };

            let same_orig = cli::same_origin(orig_https, &orig_host, orig_port, url.https, url.host, url.port);
            let now = unix_now_utc();
            let cookie_hdr = if self.no_cookies {
                None
            } else {
                let eff_init = if hops > 0 { Some(orig_host.as_str()) } else { initiator_host };
                self.jar
                    .cookie_header_for(url.host, url.path, url.https, eff_init, method == Method::Get, now)
            };

            let mut headers: Vec<(&str, &str)> = Vec::new();
            headers.push(("Accept-Encoding", "gzip, deflate"));
            headers.push(("Accept", "text/html, text/plain;q=0.9, */*;q=0.5"));
            if same_orig && url.https {
                if let Some(ref auth) = self.basic_auth {
                    headers.push(("Authorization", auth.as_str()));
                }
            }
            if let Some(ref ch) = cookie_hdr {
                headers.push(("Cookie", ch.as_str()));
            }

            let (status, media_str, location_str, body_bytes) = match &payload {
                RequestPayload::None => {
                    let mut resp = conn
                        .request(method, &url, &headers, None, &mut parser, true)
                        .map_err(|e| Fail(EXIT_NET, format!("{current}: HTTP failed ({e:?})")))?;
                    let body = decode_response_body(&mut resp)?;
                    (
                        resp.status,
                        String::from(resp.head.media.as_str()),
                        String::from(resp.head.location.as_str()),
                        body,
                    )
                }
                RequestPayload::UrlEncoded(bytes) => {
                    headers.push(("Content-Type", "application/x-www-form-urlencoded"));
                    let mut src: &[u8] = bytes.as_slice();
                    let mut resp = conn
                        .request(method, &url, &headers, Some((bytes.len() as u64, &mut src)), &mut parser, true)
                        .map_err(|e| Fail(EXIT_NET, format!("{current}: HTTP POST failed ({e:?})")))?;
                    let body = decode_response_body(&mut resp)?;
                    (
                        resp.status,
                        String::from(resp.head.media.as_str()),
                        String::from(resp.head.location.as_str()),
                        body,
                    )
                }
                RequestPayload::MultipartForm { fields, files } => {
                    let mut rand_seed = [0u8; 16];
                    let _ = mind::random::fill(&mut rand_seed);
                    let mut slice_sources: Vec<&[u8]> = files.iter().map(|(_, _, _, b)| b.as_slice()).collect();
                    let mut parts: Vec<Part<'_>> = Vec::with_capacity(fields.len() + files.len());
                    for (k, v) in fields {
                        parts.push(Part::Field {
                            name: k.as_str(),
                            value: v.as_bytes(),
                        });
                    }
                    for ((fname, filename, media, data), src) in files.iter().zip(slice_sources.iter_mut()) {
                        parts.push(Part::File {
                            name: fname.as_str(),
                            filename: filename.as_str(),
                            media: media.as_str(),
                            length: data.len() as u64,
                            source: src,
                        });
                    }
                    let mut mp = Multipart::new(&mut parts, rand_seed)
                        .map_err(|_| Fail(EXIT_USAGE, String::from("invalid multipart form field")))?;
                    let ct = format!("multipart/form-data; boundary={}", mp.boundary());
                    headers.push(("Content-Type", ct.as_str()));
                    let mp_len = mp.length();
                    let mut resp = conn
                        .request(method, &url, &headers, Some((mp_len, &mut mp)), &mut parser, true)
                        .map_err(|e| Fail(EXIT_NET, format!("{current}: multipart POST failed ({e:?})")))?;
                    let body = decode_response_body(&mut resp)?;
                    (
                        resp.status,
                        String::from(resp.head.media.as_str()),
                        String::from(resp.head.location.as_str()),
                        body,
                    )
                }
            };

            let head_extras = {
                let mut st = head_state.borrow_mut();
                core::mem::take(&mut st.extras)
            };

            if !self.no_cookies {
                let mut persisted_change = false;
                for sc in &head_extras.set_cookies {
                    match self.jar.ingest_set_cookie(url.host, url.path, url.https, sc, now) {
                        CookieOutcome::Stored(_) | CookieOutcome::Deleted(_) => persisted_change = true,
                        CookieOutcome::NeedsConsent { .. } => {
                            pending_cookies.push((
                                String::from(url.host),
                                String::from(url.path),
                                url.https,
                                sc.clone(),
                            ));
                        }
                        CookieOutcome::Rejected(_) => {}
                    }
                }
                if persisted_change {
                    save_cookie_jar(&self.jar, now);
                }
            }

            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                if hops >= REDIRECTS_MAX {
                    return Err(Fail(
                        EXIT_REDIRECTS,
                        format!("{current}: exceeded {REDIRECTS_MAX} redirects"),
                    ));
                }
                if location_str.is_empty() {
                    return Err(Fail(EXIT_REDIRECTS, format!("{current}: HTTP {status} without Location")));
                }
                let next_url = html::resolve_url(&current, &location_str)
                    .map_err(|why| Fail(EXIT_REDIRECTS, format!("bad redirect Location '{location_str}': {why}")))?;
                if url.https && next_url.starts_with("http://") {
                    return Err(Fail(
                        EXIT_REDIRECTS,
                        format!("refusing HTTPS -> HTTP downgrade redirect to '{next_url}'"),
                    ));
                }
                if status == 303 || ((status == 301 || status == 302) && method == Method::Post) {
                    method = Method::Get;
                    payload = RequestPayload::None;
                }
                redirect_chain.push((status, next_url.clone()));
                current = next_url;
                hops += 1;
                continue;
            }

            let content_type = if media_str.is_empty() {
                String::from("text/html")
            } else {
                media_str
            };
            let is_https = url.https;
            return Ok(Fetched {
                final_url: current,
                status,
                content_type,
                charset: head_extras.charset,
                body: body_bytes,
                is_https,
                tls_peer,
                redirect_hops: hops,
                redirect_chain,
                pending_set_cookies: pending_cookies,
            });
        }
    }

    fn parse_html_isolated(&mut self, raw: &[u8]) -> Result<html::ParsedDom, Fail> {
        self.parse_session
            .parse_html(raw)
            .map_err(|e| Fail(EXIT_NET, format!("isolated parse service failed ({e:?}, MC-11.11)")))
    }

    fn parser_summary(&self) -> String {
        match self.parse_session.pid() {
            Some(pid) => format!("isolated parse --session helper (PID {pid}, STAT CAPS=1, MC-11.11)"),
            None => String::from("shared parse service (SLOT_PARSE, MC-11.11)"),
        }
    }

    fn fetched_to_doc(&mut self, f: &Fetched) -> Result<LoadedDoc, Fail> {
        let text_utf8 = String::from_utf8_lossy(&f.body).into_owned();
        let (raw_html, dom) = if f.content_type.starts_with("text/plain") {
            let escaped = text_utf8
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let wrapped = format!("<pre>{escaped}</pre>");
            let dom = self.parse_html_isolated(wrapped.as_bytes())?;
            (wrapped, dom)
        } else {
            let dom = self.parse_html_isolated(&f.body)?;
            (text_utf8, dom)
        };
        let eff_charset = f.charset.clone().or_else(|| dom.detected_charset());
        let charset_warning = (!cli::is_utf8_compatible_charset(eff_charset.as_deref())).then(|| {
            format!(
                "page declared non-UTF-8 charset '{}'; non-UTF-8 bytes shown as replacement glyphs",
                eff_charset.as_deref().unwrap_or("unknown")
            )
        });
        let cert_note = if f.is_https {
            let host = Url::parse(&f.final_url).map(|u| u.host).unwrap_or("server");
            match f.tls_peer {
                Some(peer) => cli::format_tls_peer(peer.suite, peer.group, host),
                None => String::from("TLS 1.3 verified against tlsroots.pem (BADGE_TLS_NO_DEVICE)"),
            }
        } else if f.final_url.starts_with("http://") {
            String::from("PLAIN HTTP (UNENCRYPTED)")
        } else {
            String::from("Local file within VFS scope")
        };
        Ok(LoadedDoc {
            url: f.final_url.clone(),
            dom,
            raw_html,
            status_code: f.status,
            content_type: f.content_type.clone(),
            charset_warning,
            byte_size: f.body.len(),
            is_https: f.is_https,
            cert_note,
        })
    }

    fn bookmarks_doc(&mut self, bookmarks: &[(String, String)]) -> Result<LoadedDoc, Fail> {
        let raw_html = cli::encode_bookmarks_html(bookmarks);
        let dom = self.parse_html_isolated(raw_html.as_bytes())?;
        Ok(LoadedDoc {
            url: String::from("about:bookmarks"),
            dom,
            raw_html,
            status_code: 200,
            content_type: String::from("text/html"),
            charset_warning: None,
            byte_size: 0,
            is_https: false,
            cert_note: String::from("Local bookmarks page (data/apps/www/bookmarks.html)"),
        })
    }

    fn build_form_request(
        &self,
        base_url: &str,
        form: &HtmlForm,
        submit: Option<(&str, &str)>,
    ) -> Result<(String, Method, RequestPayload), Fail> {
        let action_url = if form.action.is_empty() {
            String::from(base_url)
        } else {
            html::resolve_url(base_url, &form.action)
                .map_err(|e| Fail(EXIT_USAGE, format!("invalid form action '{}': {e}", form.action)))?
        };
        let pairs = html::collect_form_pairs(form, submit);
        match form.method {
            FormMethod::Get => {
                let encoded = html::encode_form_urlencoded(&pairs);
                let base_no_q = action_url.split('?').next().unwrap_or(&action_url);
                let target = if encoded.is_empty() {
                    String::from(base_no_q)
                } else {
                    format!("{base_no_q}?{encoded}")
                };
                Ok((target, Method::Get, RequestPayload::None))
            }
            FormMethod::Post => match form.enctype {
                FormEnctype::UrlEncoded => {
                    let encoded = html::encode_form_urlencoded(&pairs);
                    Ok((action_url, Method::Post, RequestPayload::UrlEncoded(encoded.into_bytes())))
                }
                FormEnctype::Multipart => {
                    let mut files = Vec::new();
                    for fld in &form.fields {
                        if matches!(fld.kind, FormFieldKind::File) && !fld.name.is_empty() && !fld.value.is_empty() {
                            let path = cli::validate_save_path(fld.value.trim())
                                .map_err(|e| Fail(EXIT_DENIED, format!("upload file outside VFS scope: {e}")))?;
                            use_user_vfs()?;
                            let f = File::open(&path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
                            if f.size() as u64 > MAX_BODY_BYTES {
                                return Err(Fail(EXIT_USAGE, format!("{path}: file exceeds 2 MiB upload limit")));
                            }
                            let mut data = alloc::vec![0u8; f.size()];
                            let n = f.read_at(0, &mut data).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
                            data.truncate(n);
                            let fname = path.rsplit(['/', ':']).next().unwrap_or("upload.bin");
                            files.push((
                                fld.name.clone(),
                                String::from(fname),
                                String::from("application/octet-stream"),
                                data,
                            ));
                        }
                    }
                    Ok((
                        action_url,
                        Method::Post,
                        RequestPayload::MultipartForm { fields: pairs, files },
                    ))
                }
            },
        }
    }
}

fn decode_response_body<T: Transport>(resp: &mut http::Response<'_, T>) -> Result<Vec<u8>, Fail> {
    let mut out = Vec::new();
    http_coding::decode(resp, MAX_BODY_BYTES, &mut |piece| {
        out.extend_from_slice(piece);
        true
    })
    .map_err(|e| match e {
        http::Error::TooLarge => Fail(EXIT_NET, format!("page body exceeds {MAX_BODY_BYTES}-byte limit")),
        http::Error::Encoding => Fail(EXIT_NET, String::from("unsupported or corrupt Content-Encoding")),
        other => Fail(EXIT_NET, format!("body read failed ({other:?})")),
    })?;
    Ok(out)
}

fn fetch_local_file(full_url: &str, path: &str) -> Result<Fetched, Fail> {
    let p = path.trim_start_matches("//");
    if !(p.starts_with("ram:") || p.starts_with("data/")) || p.split('/').any(|s| s == "..") {
        return Err(Fail(
            EXIT_DENIED,
            String::from("file: URLs are restricted to 'ram:' and 'data/' without '..'"),
        ));
    }
    use_user_vfs()?;
    let f = File::open(p).map_err(|e| Fail(EXIT_STATE, format!("{p}: {e:?}")))?;
    if f.size() as u64 > MAX_BODY_BYTES {
        return Err(Fail(EXIT_USAGE, format!("{p}: exceeds 2 MiB browser limit")));
    }
    let mut body = alloc::vec![0u8; f.size()];
    let n = f.read_at(0, &mut body).map_err(|e| Fail(EXIT_STATE, format!("{p}: {e:?}")))?;
    body.truncate(n);
    let ct = if p.ends_with(".html") || p.ends_with(".htm") {
        "text/html"
    } else {
        "text/plain"
    };
    Ok(Fetched {
        final_url: String::from(full_url),
        status: 200,
        content_type: String::from(ct),
        charset: Some(String::from("utf-8")),
        body,
        is_https: false,
        tls_peer: None,
        redirect_hops: 0,
        redirect_chain: Vec::new(),
        pending_set_cookies: Vec::new(),
    })
}

fn prompt_secret_console(user: &str, url: &str, out: &mut [u8]) -> Result<usize, Fail> {
    if mind::dev::cap_info(SLOT_SHELL).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_USAGE,
            format!("-u {user}: no console secret line in script; give -u {user}:PASSWORD"),
        ));
    }
    let host = Url::parse(url).map(|u| u.host).unwrap_or("server");
    let mut prompt = format!("PASSWORD FOR {user} AT {host}");
    let mut cut = prompt.len().min(80);
    while !prompt.is_char_boundary(cut) {
        cut -= 1;
    }
    prompt.truncate(cut);
    match shell::secret_line(Endpoint(SLOT_SHELL), &prompt, out) {
        Ok(Ok(n)) => Ok(n),
        Ok(Err(shell::Error::Declined)) => Err(Fail(EXIT_USAGE, String::from("password prompt declined"))),
        other => Err(Fail(
            EXIT_STATE,
            format!("secret line failed ({:?})", other.map_err(|_| ())),
        )),
    }
}

fn load_cookie_jar(now_unix: u64) -> Result<CookieJar, Fail> {
    if !mind::fs::own::given() {
        return Ok(CookieJar::new());
    }
    let mut buf = alloc::vec![0u8; 16_384];
    match mind::fs::own::read(COOKIES_FILE, &mut buf) {
        Ok(n) => {
            let text = core::str::from_utf8(&buf[..n])
                .map_err(|_| Fail(EXIT_STATE, String::from("corrupt UTF-8 in data/apps/www/cookies")))?;
            CookieJar::decode_persistent_checked(text, now_unix)
                .map_err(|why| Fail(EXIT_STATE, String::from(why)))
        }
        Err(_) => Ok(CookieJar::new()),
    }
}

fn save_cookie_jar(jar: &CookieJar, now_unix: u64) {
    if mind::fs::own::given() {
        let encoded = jar.encode_persistent(now_unix);
        let _ = mind::fs::own::write(COOKIES_FILE, encoded.as_bytes());
    }
}

fn load_bookmarks(rt: &mut BrowserRuntime) -> Vec<(String, String)> {
    if !mind::fs::own::given() {
        return Vec::new();
    }
    let mut buf = alloc::vec![0u8; 16_384];
    let Ok(n) = mind::fs::own::read(BOOKMARKS_FILE, &mut buf) else {
        return Vec::new();
    };
    rt.parse_html_isolated(&buf[..n])
        .map(|dom| dom.extract_bookmarks())
        .unwrap_or_default()
}

fn save_bookmarks(bookmarks: &[(String, String)]) {
    if mind::fs::own::given() {
        let html_bytes = cli::encode_bookmarks_html(&bookmarks[..bookmarks.len().min(128)]);
        let _ = mind::fs::own::write(BOOKMARKS_FILE, html_bytes.as_bytes());
    }
}

fn save_bytes_to_user_file(dest_path: &str, data: &[u8]) -> Result<(), Fail> {
    let valid = cli::validate_save_path(dest_path).map_err(|e| Fail(EXIT_USAGE, e))?;
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_STATE,
            String::from("no writable user file capability granted by launcher"),
        ));
    }
    mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    let mut f = File::create(&valid).map_err(|e| Fail(EXIT_STATE, format!("{valid}: {e:?}")))?;
    f.write_at(0, data)
        .map_err(|e| Fail(EXIT_STATE, format!("{valid}: {e:?}")))?;
    let _ = f.flush();
    Ok(())
}

// ============================================================================
// CLI `--dump` / `-o` mode
// ============================================================================

#[inline(never)]
fn run_cli(opts: &Options) -> Result<(), Fail> {
    let url = opts
        .url
        .as_deref()
        .ok_or_else(|| Fail(EXIT_USAGE, String::from("URL required")))?;
    if url.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("mailto:")) {
        mind::println!("mailto address (shown, not followed): {}", view::font_clean(url));
        return Ok(());
    }
    let mut rt = BrowserRuntime::new(opts)?;
    let mut fetched = rt.fetch_url(url, Method::Get, RequestPayload::None, None, false)?;

    // Optional scripted form submission (`--form <1-based> [--field k=v]...`).
    if let Some(f_idx) = opts.form_index {
        let doc = rt.fetched_to_doc(&fetched)?;
        let mut page = html::layout_dom(&doc.dom, None, opts.width);
        let form = page
            .forms
            .get_mut(f_idx)
            .ok_or_else(|| Fail(EXIT_USAGE, format!("page has no form #{}", f_idx + 1)))?;
        for (k, v) in &opts.form_fields {
            let mut matched = false;
            for fld in &mut form.fields {
                if fld.name == *k {
                    match &mut fld.kind {
                        FormFieldKind::Checkbox { checked } => {
                            *checked = !matches!(v.as_str(), "0" | "false" | "off" | "");
                        }
                        FormFieldKind::Radio { checked } => {
                            *checked = fld.value == *v;
                        }
                        FormFieldKind::Select { options, selected } => {
                            if let Some(pos) = options.iter().position(|(ov, ol)| ov == v || ol == v) {
                                *selected = pos;
                                fld.value = options[pos].0.clone();
                            }
                        }
                        _ => fld.value = v.clone(),
                    }
                    matched = true;
                }
            }
            if !matched {
                return Err(Fail(EXIT_USAGE, format!("form #{} has no field '{k}'", f_idx + 1)));
            }
        }
        let init_host = Url::parse(&fetched.final_url).ok().map(|u| String::from(u.host));
        let (act_url, m, payload) = rt.build_form_request(&fetched.final_url, form, None)?;
        fetched = rt.fetch_url(&act_url, m, payload, init_host.as_deref(), false)?;
    }

    if let Some(ref out_path) = opts.output_file {
        save_bytes_to_user_file(out_path, &fetched.body)?;
        mind::println!("www: saved {} bytes to {}", fetched.body.len(), out_path);
        if !opts.dump {
            if opts.fail_on_http_error && fetched.status >= 400 {
                return Err(Fail(EXIT_HTTP_STATUS, format!("HTTP {}", fetched.status)));
            }
            return Ok(());
        }
    }

    if opts.dump_source {
        mind::println!("{}", html::sanitize_text(&String::from_utf8_lossy(&fetched.body)));
    } else {
        let doc = rt.fetched_to_doc(&fetched)?;
        let page = html::layout_dom(&doc.dom, None, opts.width);
        if opts.dump_info {
            mind::println!("URL:          {}", view::font_clean(&doc.url));
            for (hop_idx, (code, loc)) in fetched.redirect_chain.iter().enumerate() {
                mind::println!("Redirect #{}:  HTTP {} -> {}", hop_idx + 1, code, view::font_clean(loc));
            }
            mind::println!("HTTP Status:  {}", doc.status_code);
            mind::println!("Content-Type: {}", view::font_clean(&doc.content_type));
            mind::println!("Size:         {} bytes", doc.byte_size);
            mind::println!("Security:     {}", view::font_clean(&doc.cert_note));
            mind::println!("Parser:       {}", rt.parser_summary());
            mind::println!();
        }
        if !doc.is_https && doc.url.starts_with("http://") {
            mind::println!("[WARNING: PLAIN HTTP TO {} — NOT ENCRYPTED]", doc.url);
        }
        if fetched.status >= 400 {
            mind::println!("[HTTP {}]", fetched.status);
        }
        if let Some(ref warn) = doc.charset_warning {
            mind::println!("[{warn}]");
        }
        if !page.title.is_empty() {
            mind::println!("Title: {}", view::font_clean(&page.title));
            mind::println!();
        }
        mind::println!("{}", view::font_clean(&page.text));
        if opts.dump_links && !page.links.is_empty() {
            mind::println!("\nReferences:");
            for l in &page.links {
                let resolved = html::resolve_url(&doc.url, &l.href).unwrap_or_else(|_| l.href.clone());
                mind::println!("  [{}] {}", l.index, view::font_clean(&resolved));
            }
        }
    }

    if opts.fail_on_http_error && fetched.status >= 400 {
        return Err(Fail(EXIT_HTTP_STATUS, format!("HTTP {}", fetched.status)));
    }
    Ok(())
}

// ============================================================================
// Interactive Full-Screen `mind::tui` Browser
// ============================================================================

#[inline(never)]
fn run_tui(info: &'static BootInfo, opts: &Options) -> Result<(), Fail> {
    let Some(mut term) = tui::Terminal::open(info, "www") else {
        return Err(Fail(
            EXIT_USAGE,
            String::from(
                "www opens a window in wm (type 'www <url>' in wm's shell window, Ctrl+Alt+F5), or pass --dump <url>",
            ),
        ));
    };
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        mind::println!(
            "www: no window manager shows its window: start wm (Ctrl+Alt+F5 for the shell's window), or pass --dump <url>"
        );
        mind::sys::call(SYSCALL_EXIT, EXIT_USAGE as usize, 0);
        unreachable!();
    }

    let mut rt = BrowserRuntime::new(opts)?;
    let mut bookmarks = load_bookmarks(&mut rt);
    let start_doc = rt.bookmarks_doc(&bookmarks)?;

    let init_w = term.cols().saturating_sub(2).max(24);
    let mut ui = BrowserView::new(start_doc, init_w);
    let mut history: Vec<LoadedDoc> = Vec::new();
    let mut history_pos: usize = 0;
    let mut pending_cookies: Vec<(String, String, bool, String)> = Vec::new();

    let draw = |term: &mut tui::Terminal, ui: &mut BrowserView| {
        let cursor = {
            let mut grid = term.grid();
            ui.draw(&mut grid, &tui::CLASSIC)
        };
        term.set_cursor(cursor);
        term.present();
    };

    let mut next_action = match &opts.url {
        Some(u) => BrowserAction::Navigate(u.clone()),
        None => BrowserAction::None,
    };

    loop {
        if next_action != BrowserAction::None && next_action != BrowserAction::Quit {
            ui.status = String::from("Loading…");
            draw(&mut term, &mut ui);
        }

        match next_action {
            BrowserAction::None => {}
            BrowserAction::Quit => return Ok(()),
            BrowserAction::Navigate(target) => {
                if target.starts_with("http://") && !rt.insecure_http {
                    ui.ask_plain_http(target);
                } else {
                    let init_host = Url::parse(&ui.doc.url).ok().map(|u| String::from(u.host));
                    match rt.fetch_url(&target, Method::Get, RequestPayload::None, init_host.as_deref(), false) {
                        Ok(fetched) => apply_fetched(&mut ui, &mut rt, &mut history, &mut history_pos, &mut pending_cookies, fetched, true),
                        Err(Fail(_, why)) => ui.status = why,
                    }
                }
            }
            BrowserAction::ConfirmPlainHttp(target) => {
                let init_host = Url::parse(&ui.doc.url).ok().map(|u| String::from(u.host));
                match rt.fetch_url(&target, Method::Get, RequestPayload::None, init_host.as_deref(), true) {
                    Ok(fetched) => apply_fetched(&mut ui, &mut rt, &mut history, &mut history_pos, &mut pending_cookies, fetched, true),
                    Err(Fail(_, why)) => ui.status = why,
                }
            }
            BrowserAction::SubmitForm { form_index, submit } => {
                if let Some(form) = ui.page.forms.get(form_index).cloned() {
                    let sub_ref = submit.as_ref().map(|(k, v)| (k.as_str(), v.as_str()));
                    let init_host = Url::parse(&ui.doc.url).ok().map(|u| String::from(u.host));
                    match rt
                        .build_form_request(&ui.doc.url, &form, sub_ref)
                        .and_then(|(u, m, p)| rt.fetch_url(&u, m, p, init_host.as_deref(), ui.doc.url.starts_with("http://")))
                    {
                        Ok(fetched) => apply_fetched(&mut ui, &mut rt, &mut history, &mut history_pos, &mut pending_cookies, fetched, true),
                        Err(Fail(_, why)) => ui.status = why,
                    }
                }
            }
            BrowserAction::Reload => {
                if ui.doc.url == "about:bookmarks" {
                    bookmarks = load_bookmarks(&mut rt);
                    match rt.bookmarks_doc(&bookmarks) {
                        Ok(doc) => ui.set_document(doc),
                        Err(Fail(_, why)) => ui.status = why,
                    }
                } else {
                    let u = ui.doc.url.clone();
                    let allow_plain = u.starts_with("http://");
                    match rt.fetch_url(&u, Method::Get, RequestPayload::None, None, allow_plain) {
                        Ok(fetched) => apply_fetched(&mut ui, &mut rt, &mut history, &mut history_pos, &mut pending_cookies, fetched, false),
                        Err(Fail(_, why)) => ui.status = why,
                    }
                }
            }
            BrowserAction::Back => {
                if history_pos > 0 {
                    history_pos -= 1;
                    let doc = history[history_pos].clone();
                    sync_cookie_badge(&mut ui, &rt, &doc.url, 0);
                    ui.set_document(doc);
                    ui.can_back = history_pos > 0;
                    ui.can_forward = history_pos + 1 < history.len();
                } else {
                    ui.status = String::from("At start of history");
                }
            }
            BrowserAction::Forward => {
                if history_pos + 1 < history.len() {
                    history_pos += 1;
                    let doc = history[history_pos].clone();
                    sync_cookie_badge(&mut ui, &rt, &doc.url, 0);
                    ui.set_document(doc);
                    ui.can_back = history_pos > 0;
                    ui.can_forward = history_pos + 1 < history.len();
                } else {
                    ui.status = String::from("At newest page in history");
                }
            }
            BrowserAction::ToggleCookies => {
                if let Ok(u) = Url::parse(&ui.doc.url) {
                    let host = String::from(u.host);
                    let now = unix_now_utc();
                    if rt.jar.is_host_allowed(&host) {
                        rt.jar.disallow_host(&host);
                        save_cookie_jar(&rt.jar, now);
                        ui.cookies_allowed = false;
                        ui.status = format!("Cookies disabled and cleared for {host}");
                    } else {
                        rt.jar.allow_host(&host);
                        let mut stored = 0usize;
                        for (ch, cp, c_https, raw_sc) in pending_cookies.drain(..) {
                            if ch.eq_ignore_ascii_case(&host) {
                                if matches!(rt.jar.ingest_set_cookie(&ch, &cp, c_https, &raw_sc, now), CookieOutcome::Stored(_)) {
                                    stored += 1;
                                }
                            }
                        }
                        save_cookie_jar(&rt.jar, now);
                        ui.cookies_allowed = true;
                        ui.pending_cookies = 0;
                        ui.status = format!("Cookies allowed for {host} ({stored} pending cookie(s) stored)");
                    }
                } else {
                    ui.status = String::from("Current page has no remote host for cookies");
                }
            }
            BrowserAction::AddBookmark => {
                if !ui.doc.url.starts_with("about:") {
                    let title = if ui.page.title.is_empty() {
                        ui.doc.url.clone()
                    } else {
                        ui.page.title.clone()
                    };
                    if !bookmarks.iter().any(|(_, u)| u == &ui.doc.url) {
                        bookmarks.push((title, ui.doc.url.clone()));
                        save_bookmarks(&bookmarks);
                    }
                    ui.status = format!("Bookmarked {}", ui.doc.url);
                }
            }
            BrowserAction::OpenBookmarks => {
                bookmarks = load_bookmarks(&mut rt);
                match rt.bookmarks_doc(&bookmarks) {
                    Ok(doc) => ui.set_document(doc),
                    Err(Fail(_, why)) => ui.status = why,
                }
            }
            BrowserAction::Save { url, dest_path } => {
                let save_res = if url == ui.doc.url {
                    save_bytes_to_user_file(&dest_path, ui.doc.raw_html.as_bytes()).map(|()| ui.doc.raw_html.len())
                } else {
                    let allow_plain = url.starts_with("http://");
                    rt.fetch_url(&url, Method::Get, RequestPayload::None, None, allow_plain)
                        .and_then(|f| {
                            let len = f.body.len();
                            save_bytes_to_user_file(&dest_path, &f.body).map(|()| len)
                        })
                };
                match save_res {
                    Ok(n) => ui.status = format!("Saved {n} bytes to {dest_path}"),
                    Err(Fail(_, why)) => ui.status = format!("Save failed: {why}"),
                }
            }
        }

        draw(&mut term, &mut ui);
        next_action = BrowserAction::None;
        let Some(key) = mind::input::wait_key(500) else {
            continue;
        };
        next_action = ui.key(key);
    }
}

fn sync_cookie_badge(ui: &mut BrowserView, rt: &BrowserRuntime, url: &str, pending: usize) {
    ui.cookies_allowed = Url::parse(url)
        .ok()
        .is_some_and(|u| rt.jar.is_host_allowed(u.host));
    ui.pending_cookies = pending;
}

fn apply_fetched(
    ui: &mut BrowserView,
    rt: &mut BrowserRuntime,
    history: &mut Vec<LoadedDoc>,
    history_pos: &mut usize,
    pending_cookies: &mut Vec<(String, String, bool, String)>,
    fetched: Fetched,
    push_history: bool,
) {
    let doc = match rt.fetched_to_doc(&fetched) {
        Ok(d) => d,
        Err(Fail(_, why)) => {
            ui.status = why;
            return;
        }
    };
    *pending_cookies = fetched.pending_set_cookies;
    sync_cookie_badge(ui, rt, &doc.url, pending_cookies.len());
    if push_history {
        if !history.is_empty() && *history_pos + 1 < history.len() {
            history.truncate(*history_pos + 1);
        }
        history.push(doc.clone());
        *history_pos = history.len() - 1;
    } else if let Some(slot) = history.get_mut(*history_pos) {
        *slot = doc.clone();
    }
    ui.can_back = *history_pos > 0;
    ui.can_forward = *history_pos + 1 < history.len();
    let hops = fetched.redirect_hops;
    ui.set_document(doc);
    if hops > 0 {
        let mut chain_summary = String::new();
        for (idx, (code, loc)) in fetched.redirect_chain.iter().enumerate() {
            if idx > 0 {
                chain_summary.push_str(" -> ");
            }
            chain_summary.push_str(&format!("{code} {loc}"));
        }
        ui.status = format!("Followed {hops} redirect(s): {chain_summary}");
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!(
        "www — MIND Core Lynx-manner text web browser over HTTPS / TLS 1.3 (255-COM-0008).\n\
Static-HTML scope (MC-12.3): lays out HTML as plain text without running scripts or fetching images/CSS/frames;\n\
HTTP response heads and WHATWG HTML5 parsing run in an isolated parse session (MC-11.11). Cookies default off.\n\
\n\
Usage:\n\
  www [options] [<https://url|file:path|mailto:addr>]\n\
  www --dump [--links] [--info] [--width <cols>] [--form <n> [--field <k=v>]...] [options] <url>\n\
\n\
Options:\n\
  --dump             render page to stdout and exit (drops window capability)\n\
  --links            append numbered [1]..[N] reference URLs (--dump)\n\
  --info             print HTTP status, Content-Type, size and TLS 1.3 cipher/group (--dump)\n\
  --source           print raw HTML source (--dump)\n\
  --width <cols>     wrap width in --dump mode (default 78, 24..=240)\n\
  --form <n>         submit 1-based form <n> (--dump)\n\
  --field <k=v>      set form field <k> to <v> before submitting --form <n>\n\
  --allow-cookies    allow and persist cookies for target host\n\
  --no-cookies       ignore all Set-Cookie headers without prompting\n\
  --insecure-http    allow unencrypted http:// (marked PLAIN HTTP)\n\
  --no-ask           refuse ungranted hosts immediately (exit 4, MC-11.6)\n\
  -u <user[:pass]>   HTTP Basic authentication (HTTPS only; never sent across hosts)\n\
  -o <path>          save fetched body into ram:... or data/...\n\
  -f, --fail         exit 22 on HTTP status >= 400 (--dump)\n\
\n\
Interactive TUI keys (in wm's shell window, Ctrl+Alt+F5):\n\
  ↑/↓/Tab  move [N] links/fields   0..9+Enter  jump [N]   Enter  open / edit / submit\n\
  ← / →    back / forward          PgUp/PgDn   scroll     g      open URL\n\
  /        search (n/N next/prev)  u or =      page/TLS   \\      HTML source\n\
  c        host cookies toggle     b / B       bookmarks  d save  r reload  q quit\n\
\n\
Exit statuses: 0 ok, 1 plain HTTP refused, 2 usage/URL error, 3 file/own-dir error, 4 network policy denied (MC-11.6),\n\
5 TLS certificate refused, 6 transport/protocol error, 22 HTTP >= 400 (--fail), 47 redirect limit or downgrade."
    );

    let raw_args = mind::process::args_str();
    if cli::is_cli_only_invocation(raw_args) {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
    }

    let opts = match cli::split(raw_args).and_then(|w| cli::parse_args(&w)) {
        Ok(o) => o,
        Err(why) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            mind::println!("www: {why}");
            mind::process::exit_with(EXIT_USAGE as u32);
        }
    };

    let res = if opts.dump || opts.output_file.is_some() {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        run_cli(&opts)
    } else {
        run_tui(info, &opts)
    };

    if let Err(Fail(code, why)) = res {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        mind::println!("www: {why}");
        mind::process::exit_with(code as u32);
    }
}
