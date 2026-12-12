//! HTTP/1.1 + TLS 1.3 listener and `mmp/2` dispatcher for `tools/msgd` (950-COM-0002, 950-COM-0014).
//! Logs sessions, invitations, limits and refusals — NEVER message text or bearer tokens (MC-10.2, MC-10.3).

use crate::http::{Conn, ReadError, Request, Response};
use crate::log::AuditLog;
use crate::store::{Refusal, Store};
use mmp::wire::*;
use mmp::{check_path, hex, parse_blob_route, Error as MmpError, Target, EVENTS_BATCH_MAX};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const BODY_MAX: usize = 32 * 1024;
const SSE_HEARTBEAT: Duration = Duration::from_secs(10);

pub struct Shared {
    pub store: Mutex<Store>,
    pub wake: Condvar,
    pub audit: AuditLog,
}

impl Shared {
    pub fn new(store: Store, audit: AuditLog) -> Arc<Self> {
        Arc::new(Self {
            store: Mutex::new(store),
            wake: Condvar::new(),
            audit,
        })
    }

    pub fn notify_all(&self) {
        self.wake.notify_all();
    }
}

#[derive(Clone)]
pub struct Options {
    pub connections: usize,
    pub per_client: usize,
    pub timeout: Duration,
    pub requests_per_connection: usize,
    pub tls: Option<Arc<httpd::tls::Reloading>>,
    pub clock: Arc<dyn Fn() -> u64 + Send + Sync>,
}

pub fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Options {
    pub fn new() -> Self {
        Self {
            connections: 128,
            per_client: 32,
            timeout: Duration::from_secs(35),
            requests_per_connection: 1000,
            tls: None,
            clock: Arc::new(now_s),
        }
    }
}

impl Default for Options {
    fn default() -> Self { Self::new() }
}

#[derive(Default)]
struct Counts {
    all: usize,
    by: HashMap<IpAddr, usize>,
}

pub fn serve(listener: TcpListener, shared: Arc<Shared>, options: Options) -> std::io::Result<()> {
    let counts = Arc::new(Mutex::new(Counts::default()));
    {
        let (shared_bg, clock) = (shared.clone(), options.clock.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(60));
            let now = clock();
            let res = shared_bg.store.lock().unwrap().sweep_retention(now);
            match res {
                Ok(n) if n > 0 => shared_bg.audit.record(now, "RETENTION", &format!("expired {n} delivered messages")),
                Ok(_) => {}
                Err(e) => shared_bg.audit.record(now, "RETENTION_ERROR", &e),
            }
        });
    }

    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        let Ok(peer) = stream.peer_addr() else { continue };
        let ip = peer.ip();
        let admitted = {
            let mut c = counts.lock().unwrap();
            let mine = c.by.get(&ip).copied().unwrap_or(0);
            if c.all >= options.connections || mine >= options.per_client {
                false
            } else {
                c.all += 1;
                *c.by.entry(ip).or_default() += 1;
                true
            }
        };
        if !admitted {
            let mut stream = stream;
            shared.audit.record((options.clock)(), "LIMIT", &format!("connection limit from {ip}"));
            let _ = stream.write_all(
                b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nRetry-After: 5\r\nConnection: close\r\n\r\n",
            );
            continue;
        }
        let (shared_conn, counts_conn, opts) = (shared.clone(), counts.clone(), options.clone());
        std::thread::spawn(move || {
            handle_connection(stream, ip, &shared_conn, &opts);
            let mut c = counts_conn.lock().unwrap();
            c.all -= 1;
            if let Some(n) = c.by.get_mut(&ip) {
                *n -= 1;
                if *n == 0 {
                    c.by.remove(&ip);
                }
            }
        });
    }
    Ok(())
}

fn handle_connection(stream: TcpStream, ip: IpAddr, shared: &Arc<Shared>, options: &Options) {
    let _ = stream.set_read_timeout(Some(options.timeout));
    let _ = stream.set_write_timeout(Some(options.timeout));
    let _ = stream.set_nodelay(true);
    match &options.tls {
        Some(tls) => {
            let Ok(session) = rustls::ServerConnection::new(tls.config()) else {
                shared.audit.record((options.clock)(), "TLS_ERROR", &format!("server connection init failed from {ip}"));
                return;
            };
            let mut tls_stream = rustls::StreamOwned::new(session, stream);
            // Drive the TLS handshake early so handshake refusals log and end cleanly.
            while tls_stream.conn.is_handshaking() {
                if tls_stream.conn.complete_io(&mut tls_stream.sock).is_err() {
                    shared.audit.record((options.clock)(), "TLS_REFUSED", &format!("handshake failed from {ip}"));
                    return;
                }
            }
            serve_http(Conn::new(tls_stream), ip, shared, options);
        }
        None => serve_http(Conn::new(stream), ip, shared, options),
    }
}

trait StreamFinish: Read + Write {
    fn finish(&mut self);
}

impl StreamFinish for TcpStream {
    fn finish(&mut self) {
        let _ = self.shutdown(std::net::Shutdown::Write);
    }
}

impl StreamFinish for rustls::StreamOwned<rustls::ServerConnection, TcpStream> {
    fn finish(&mut self) {
        self.conn.send_close_notify();
        let _ = self.flush();
        let _ = self.sock.shutdown(std::net::Shutdown::Write);
    }
}

fn refusal_response(r: &Refusal) -> Response {
    let mut resp = Response::json(r.status, r.to_wire().encode());
    if let Some(sec) = r.retry_after_s {
        resp = resp.with_retry_after(sec);
    }
    resp
}

fn mmp_error_refusal(err: MmpError) -> Refusal {
    match err {
        e @ MmpError::UnsupportedVersion(_) => Refusal {
            status: 400,
            code: "unsupported_version",
            detail: e.to_string(),
            retry_after_s: None,
        },
        MmpError::NotMmpPath => Refusal::not_found("not an /mmp/2/ endpoint"),
        MmpError::TextTooLong(n) => Refusal {
            status: 413,
            code: "too_large",
            detail: format!("encrypted message body is {n} bytes, over the 4096-byte limit"),
            retry_after_s: None,
        },
        MmpError::FileTooLarge(n) => Refusal {
            status: 413,
            code: "too_large",
            detail: format!(
                "file is {n} bytes, over the {}-byte (256 KiB) limit",
                mmp::MAX_FILE_PLAIN_BYTES
            ),
            retry_after_s: None,
        },
        other => Refusal::bad(other.to_string()),
    }
}

enum Dispatch {
    Immediate(Response),
    Sse {
        account: String,
        after: u64,
        max_events: Option<usize>,
        wait_ms: Option<u64>,
    },
    LongPoll {
        account: String,
        after: u64,
        wait_ms: u64,
        limit: usize,
    },
}

fn serve_http<S: StreamFinish>(mut conn: Conn<S>, ip: IpAddr, shared: &Arc<Shared>, options: &Options) {
    for _ in 0..options.requests_per_connection {
        let req = match conn.read(BODY_MAX) {
            Ok(r) => r,
            Err(ReadError::Closed) => return,
            Err(ReadError::Bad(status, why)) => {
                let now = (options.clock)();
                shared.audit.record(now, "REFUSED_HTTP", &format!("{ip} status={status} {why}"));
                let err = ErrorResponse {
                    error: if status == 413 { "too_large".into() } else { "bad_request".into() },
                    detail: why.into(),
                    retry_after_s: None,
                };
                let _ = conn.write_response(&Response::json(status, err.encode()), true);
                conn.stream.finish();
                return;
            }
            Err(ReadError::Io(_)) => return,
        };

        let now = (options.clock)();
        let action = match dispatch(shared, now, ip, &req) {
            Ok(a) => a,
            Err(refusal) => {
                shared.audit.record(
                    now,
                    "REFUSED",
                    &format!("{ip} {} {} -> {} {} ({})", req.method, req.path, refusal.status, refusal.code, refusal.detail),
                );
                Dispatch::Immediate(refusal_response(&refusal))
            }
        };

        match action {
            Dispatch::Immediate(resp) => {
                if conn.write_response(&resp, req.close).is_err() || req.close {
                    conn.stream.finish();
                    return;
                }
            }
            Dispatch::LongPoll { account, after, wait_ms, limit } => {
                let batch = wait_long_poll(shared, &account, after, wait_ms, limit);
                let resp = Response::json(200, batch.encode());
                if conn.write_response(&resp, req.close).is_err() || req.close {
                    conn.stream.finish();
                    return;
                }
            }
            Dispatch::Sse { account, after, max_events, wait_ms } => {
                stream_sse(&mut conn, shared, &options.clock, ip, &account, after, max_events, wait_ms);
                conn.stream.finish();
                return;
            }
        }
    }
}

fn decode_body<T>(req: &Request, f: impl FnOnce(&str) -> Result<T, MmpError>) -> Result<T, Refusal> {
    let text = std::str::from_utf8(&req.body).map_err(|_| Refusal::bad("request body is not valid UTF-8"))?;
    f(text).map_err(mmp_error_refusal)
}

fn dispatch(shared: &Arc<Shared>, now: u64, ip: IpAddr, req: &Request) -> Result<Dispatch, Refusal> {
    let route = check_path(&req.path).map_err(mmp_error_refusal)?;
    match (req.method.as_str(), route) {
        ("POST", "register") => {
            let parsed = decode_body(req, RegisterRequest::decode)?;
            let mut st = shared.store.lock().unwrap();
            let (resp, created) = st.register(now, &parsed)?;
            shared.audit.record(
                now,
                if created { "REGISTER" } else { "REGISTER_REPEAT" },
                &format!("{ip} account={}", resp.bundle.account),
            );
            Ok(Dispatch::Immediate(Response::json(if created { 201 } else { 200 }, resp.encode())))
        }
        ("GET", "keys") => {
            let target_raw = req
                .query_param("account")
                .ok_or_else(|| Refusal::bad("keys requires ?account=<name>"))?;
            let target_name =
                percent_decode(target_raw).ok_or_else(|| Refusal::bad("invalid account query encoding"))?;
            let mut st = shared.store.lock().unwrap();
            let _caller = st.authenticate(now, req.bearer_token())?;
            let resp = st.lookup_key(&target_name)?;
            Ok(Dispatch::Immediate(Response::json(200, resp.encode())))
        }
        ("POST", "session") => {
            let parsed = decode_body(req, SessionStartRequest::decode)?;
            let mut st = shared.store.lock().unwrap();
            let ch = st.start_session(now, &parsed)?;
            shared.audit.record(now, "SESSION_CHALLENGE", &format!("{ip} account={}", parsed.account));
            Ok(Dispatch::Immediate(Response::json(200, ch.encode())))
        }
        ("POST", "session/answer") => {
            let parsed = decode_body(req, SessionAnswerRequest::decode)?;
            let mut st = shared.store.lock().unwrap();
            let tok = st.answer_session(now, &parsed)?;
            shared.audit.record(
                now,
                "SESSION_OPEN",
                &format!("{ip} account={} lifetime_s={}", tok.account, tok.lifetime_s),
            );
            Ok(Dispatch::Immediate(Response::json(200, tok.encode())))
        }
        ("DELETE", "session") => {
            let mut st = shared.store.lock().unwrap();
            let account = st.close_session(now, req.bearer_token())?;
            shared.audit.record(now, "SESSION_CLOSE", &format!("{ip} account={account}"));
            let ok = ErrorResponse { error: "ok".into(), detail: "session closed".into(), retry_after_s: None };
            Ok(Dispatch::Immediate(Response::json(200, ok.encode())))
        }
        ("POST", "messages") => {
            let parsed = decode_body(req, SendMessageRequest::decode)?;
            let (account, resp) = {
                let mut st = shared.store.lock().unwrap();
                let account = st.authenticate(now, req.bearer_token())?;
                let resp = st.send_message(now, &account, &parsed)?;
                (account, resp)
            };
            // Audit log records metadata ONLY (`msgd` never receives plaintext in mmp/2, MC-10.2, MC-10.3).
            shared.audit.record(
                now,
                if resp.duplicate { "MESSAGE_DUPLICATE" } else { "MESSAGE" },
                &format!(
                    "{ip} from={account} conv={} seq={} kind={} bytes={}",
                    resp.conversation,
                    resp.seq,
                    parsed.envelope.kind_str(),
                    parsed.envelope.quota_bytes()
                ),
            );
            if !resp.duplicate {
                shared.notify_all();
            }
            Ok(Dispatch::Immediate(Response::json(
                if resp.duplicate { 200 } else { 201 },
                resp.encode(),
            )))
        }
        ("POST", "marks") => {
            let parsed = decode_body(req, MarkRequest::decode)?;
            let (account, resp) = {
                let mut st = shared.store.lock().unwrap();
                let account = st.authenticate(now, req.bearer_token())?;
                let resp = st.record_mark(now, &account, &parsed)?;
                (account, resp)
            };
            shared.audit.record(
                now,
                "MARK",
                &format!("{ip} by={account} conv={} kind={} up_to={}", resp.conversation, resp.kind.as_str(), resp.up_to_seq),
            );
            shared.notify_all();
            Ok(Dispatch::Immediate(Response::json(200, resp.encode())))
        }
        ("GET", "history") => {
            let peer_raw = req
                .query_param("peer")
                .ok_or_else(|| Refusal::bad("history requires ?peer=<account|#room>"))?;
            let peer_decoded = percent_decode(peer_raw).ok_or_else(|| Refusal::bad("invalid peer query encoding"))?;
            let peer = Target::parse(&peer_decoded).map_err(mmp_error_refusal)?;
            let before = match req.query_param("before") {
                None | Some("") => None,
                Some(s) => Some(s.parse::<u64>().map_err(|_| Refusal::bad("before must be u64"))?),
            };
            let limit = match req.query_param("limit") {
                None | Some("") => 50,
                Some(s) => s.parse::<usize>().map_err(|_| Refusal::bad("limit must be integer"))?,
            };
            let mut st = shared.store.lock().unwrap();
            let account = st.authenticate(now, req.bearer_token())?;
            let hist = st.history(&account, &peer, before, limit)?;
            Ok(Dispatch::Immediate(Response::json(200, hist.encode())))
        }
        ("GET", "events") => {
            let after = match req.query_param("after") {
                None | Some("") => 0,
                Some(s) => s.parse::<u64>().map_err(|_| Refusal::bad("after must be u64"))?,
            };
            let wait_ms = match req.query_param("wait_ms") {
                None | Some("") => None,
                Some(s) => Some(
                    s.parse::<u64>()
                        .map_err(|_| Refusal::bad("wait_ms must be u64"))?
                        .min(25_000),
                ),
            };
            let limit = match req.query_param("limit") {
                None | Some("") => EVENTS_BATCH_MAX,
                Some(s) => s.parse::<usize>().map_err(|_| Refusal::bad("limit must be integer"))?,
            };
            let max_events = match req.query_param("max_events") {
                None | Some("") => None,
                Some(s) => Some(s.parse::<usize>().map_err(|_| Refusal::bad("max_events must be integer"))?),
            };
            let mode = req.query_param("mode");
            let accept = req.header("accept").unwrap_or("");
            let want_poll = mode == Some("poll") || (mode.is_none() && accept.contains("application/json"));

            let account = {
                let mut st = shared.store.lock().unwrap();
                st.authenticate(now, req.bearer_token())?
            };
            if want_poll {
                Ok(Dispatch::LongPoll {
                    account,
                    after,
                    wait_ms: wait_ms.unwrap_or(15_000),
                    limit,
                })
            } else {
                Ok(Dispatch::Sse {
                    account,
                    after,
                    max_events,
                    wait_ms,
                })
            }
        }
        ("GET", "contacts") => {
            let mut st = shared.store.lock().unwrap();
            let account = st.authenticate(now, req.bearer_token())?;
            let resp = st.list_contacts(&account)?;
            Ok(Dispatch::Immediate(Response::json(200, resp.encode())))
        }
        ("POST", "contacts") => {
            let parsed = decode_body(req, ContactAddRequest::decode)?;
            let mut st = shared.store.lock().unwrap();
            let account = st.authenticate(now, req.bearer_token())?;
            let resp = st.add_contact(&account, &parsed)?;
            shared.audit.record(now, "CONTACT_ADD", &format!("{ip} account={account} contact={}", parsed.contact));
            Ok(Dispatch::Immediate(Response::json(200, resp.encode())))
        }
        ("GET", "rooms") => {
            let mut st = shared.store.lock().unwrap();
            let account = st.authenticate(now, req.bearer_token())?;
            let resp = st.list_rooms(&account);
            Ok(Dispatch::Immediate(Response::json(200, resp.encode())))
        }
        ("POST", "rooms") => {
            let parsed = decode_body(req, RoomCreateRequest::decode)?;
            let (account, info, created) = {
                let mut st = shared.store.lock().unwrap();
                let account = st.authenticate(now, req.bearer_token())?;
                let (info, created) = st.create_or_update_room(now, &account, &parsed)?;
                (account, info, created)
            };
            shared.audit.record(
                now,
                if created { "ROOM_CREATE" } else { "ROOM_UPDATE" },
                &format!("{ip} creator={account} room=#{} members={}", info.room, info.members.len()),
            );
            Ok(Dispatch::Immediate(Response::json(
                if created { 201 } else { 200 },
                info.encode(),
            )))
        }
        ("PUT", r) if r.starts_with("blobs/") => {
            let sha = parse_blob_route(r).map_err(mmp_error_refusal)?;
            let (account, resp) = {
                let mut st = shared.store.lock().unwrap();
                let account = st.authenticate(now, req.bearer_token())?;
                let resp = st.put_blob(now, &account, &sha, &req.body)?;
                (account, resp)
            };
            shared.audit.record(
                now,
                if resp.duplicate { "BLOB_PUT_DUPLICATE" } else { "BLOB_PUT" },
                &format!(
                    "{ip} from={account} sha256={} bytes={}",
                    &hex(&sha)[..16],
                    resp.size
                ),
            );
            Ok(Dispatch::Immediate(Response::json(
                if resp.duplicate { 200 } else { 201 },
                resp.encode(),
            )))
        }
        ("GET", r) if r.starts_with("blobs/") => {
            let sha = parse_blob_route(r).map_err(mmp_error_refusal)?;
            let (account, bytes) = {
                let mut st = shared.store.lock().unwrap();
                let account = st.authenticate(now, req.bearer_token())?;
                let bytes = st.get_blob(&sha)?;
                (account, bytes)
            };
            shared.audit.record(
                now,
                "BLOB_GET",
                &format!(
                    "{ip} by={account} sha256={} bytes={}",
                    &hex(&sha)[..16],
                    bytes.len()
                ),
            );
            Ok(Dispatch::Immediate(Response::binary(200, bytes)))
        }
        ("GET" | "POST" | "PUT" | "DELETE", _) => Err(Refusal::not_found(format!("unknown mmp/2 route '{route}'"))),
        _ => Err(Refusal {
            status: 405,
            code: "bad_request",
            detail: "unsupported HTTP method".into(),
            retry_after_s: None,
        }),
    }
}

fn wait_long_poll(shared: &Arc<Shared>, account: &str, after: u64, wait_ms: u64, limit: usize) -> EventsBatch {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    let mut guard = shared.store.lock().unwrap();
    loop {
        let batch = guard.events_after(account, after, limit);
        if !batch.events.is_empty() || wait_ms == 0 {
            return batch;
        }
        let now = Instant::now();
        if now >= deadline {
            return batch;
        }
        let (g, _) = shared.wake.wait_timeout(guard, deadline - now).unwrap();
        guard = g;
    }
}

#[allow(clippy::too_many_arguments)]
fn stream_sse<S: Read + Write>(
    conn: &mut Conn<S>,
    shared: &Arc<Shared>,
    clock: &Arc<dyn Fn() -> u64 + Send + Sync>,
    ip: IpAddr,
    account: &str,
    mut after: u64,
    max_events: Option<usize>,
    wait_ms: Option<u64>,
) {
    if conn.start_sse().is_err() {
        return;
    }
    shared.audit.record(clock(), "SSE_OPEN", &format!("{ip} account={account} after={after}"));
    let deadline = wait_ms.map(|ms| Instant::now() + Duration::from_millis(ms));
    let mut sent = 0usize;

    loop {
        let pending = {
            let guard = shared.store.lock().unwrap();
            guard.events_after(account, after, EVENTS_BATCH_MAX)
        };
        for ev in pending.events {
            after = ev.event_id();
            let frame = encode_sse_event(&ev);
            if conn.write_sse(&frame).is_err() {
                shared.audit.record(clock(), "SSE_CLOSE", &format!("{ip} account={account} sent={sent}"));
                return;
            }
            sent += 1;
            if max_events.is_some_and(|max| sent >= max) {
                shared.audit.record(clock(), "SSE_DONE", &format!("{ip} account={account} sent={sent}"));
                return;
            }
        }

        if let Some(d) = deadline {
            if Instant::now() >= d {
                shared.audit.record(clock(), "SSE_TIMEOUT", &format!("{ip} account={account} sent={sent}"));
                return;
            }
        }

        let wait_for = match deadline {
            Some(d) => d.saturating_duration_since(Instant::now()).min(SSE_HEARTBEAT),
            None => SSE_HEARTBEAT,
        };
        let timed_out = {
            let guard = shared.store.lock().unwrap();
            let check = guard.events_after(account, after, 1);
            if !check.events.is_empty() {
                continue;
            }
            let (_guard, res) = shared.wake.wait_timeout(guard, wait_for).unwrap();
            res.timed_out()
        };
        if timed_out && conn.write_sse(": keepalive\n\n").is_err() {
            shared.audit.record(clock(), "SSE_CLOSE", &format!("{ip} account={account} sent={sent}"));
            return;
        }
    }
}

fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let hex_val = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let h = hex_val(*bytes.get(i + 1)?)?;
            let l = hex_val(*bytes.get(i + 2)?)?;
            out.push((h << 4) | l);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
