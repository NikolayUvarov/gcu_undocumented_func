#![no_std]
#![no_main]
// unred (104000-PRX-0001, 0002): unRedirector on MIND Core, its forward proxy and its reverse proxy over plain HTTP. It reads data/unred/config.json in
// unred-rs's format, listens on its `forwardProxy.listen` port, and for each client takes one request head:
// `CONNECT host:port` opens a tunnel carried byte for byte, an absolute `http://` request is sent on with its head
// rewritten. Its rules decide the host and port before anything is opened; a name that resolves to a private address
// is not followed unless a rule names that address. It holds only its flow grant and the configuration it reads (no
// keys, no devices, no other files), so it parses the heads itself (MC-11.11, docs/network/airlock.md). One loop
// serves every connection and no call waits for a client; each connection's end is one line in the system log.
extern crate alloc;
mod config;
mod head;
mod health;
mod routing;
mod rules;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use head::{Asked, Refused};
use mind::abi::{BootInfo, SLOT_NETWORK, SLOT_TLS, SLOT_VFS};
use mind::idl::socket::{self, Error};
use mind::idl::tls;
use mind::ipc::Endpoint;
use mind::json;

// A console too, so that wm starts it inside console with a window, its log seen there (KRN, round 231).
mind::request!(mind::process::REQUEST_CONSOLE | mind::process::REQUEST_NETWORK | mind::process::REQUEST_TLS);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const CONFIG_DIR: &str = "data/unred";
const CONFIG: &str = "data/unred/config.json";
const CONFIG_MAX: usize = 65536;
const BACKLOG: u8 = 4;
const CHUNK: usize = 4096; // socket.wit's largest send and receive
const BUFFER: usize = 16384; // bytes held each way for a peer that does not take them yet
const HEAD_MS: u64 = 10_000; // a request head's deadline, from the connection
const OPEN_MS: u64 = 10_000; // an upstream connection's deadline
const RESOLVE_MS: u32 = 3000;
const AGAIN_MS: usize = 10_000; // between tries to listen
const RELOAD_MS: u64 = 2000; // between looks at the configuration file

fn now() -> u64 { mind::time::uptime_ms() as u64 }

fn dotted(address: u32) -> String { let [a, b, c, d] = address.to_be_bytes(); format!("{a}.{b}.{c}.{d}") }

fn reason(status: u16) -> &'static str {
    match status { 400 => "Bad Request", 403 => "Forbidden", 404 => "Not Found", 408 => "Request Timeout", 431 => "Request Header Fields Too Large",
                   502 => "Bad Gateway", 504 => "Gateway Timeout", 505 => "HTTP Version Not Supported", _ => "Error" }
}

// A refusal's whole response; the connection closes after it.
fn answer(status: u16, why: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status} {}\r\nServer: mind-unred\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{why}\n",
            reason(status), why.len() + 1).into_bytes()
}

#[derive(Clone, Copy, PartialEq)]
enum Phase { Handshake, Head, Opening, Relay, Closing, Again }

/// The far side of a connection: a TCP socket, or a TLS session through `tls` for an https upstream (104000-PRX-0002),
/// its certificate checked against the roots for the upstream's name.
#[derive(Clone, Copy)]
enum Upstream { Tcp(u32), Tls(u32) }

impl Upstream {
    fn take(self, into: &mut Vec<u8>) -> Result<usize, ()> {
        match self { Upstream::Tcp(s) => take(s, into), Upstream::Tls(s) => tls_take(s, into) }
    }
    fn give(self, from: &mut Vec<u8>) -> Result<usize, ()> {
        match self { Upstream::Tcp(s) => give(s, from), Upstream::Tls(s) => tls_give(s, from) }
    }
    fn close(self) {
        match self { Upstream::Tcp(s) => { let _ = socket::close(STACK, s); } Upstream::Tls(s) => { let _ = tls::close(TLS, s); } }
    }
}

/// What a listener serves: the forward proxy, the reverse proxy in plain HTTP or behind TLS, or the redirect to HTTPS.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Serves { Forward, Plain, Https, Redirect }

struct Conn {
    client: Upstream, from: (u32, u16), upstream: Option<Upstream>, phase: Phase,
    local: u16, // the reverse proxy's listening port this client came in on; 0 for the forward proxy
    serves: Serves,
    member: Option<String>, // the pool member it goes to, for its passive health; cleared once it answered
    up: Vec<u8>, down: Vec<u8>, // waiting for the upstream, waiting for the client
    target: String, kind: &'static str, status: u16, why: &'static str,
    since: u64, moved: u64, sent_up: u64, sent_down: u64, client_done: bool, upstream_done: bool,
    retry: Option<Retry>, // a reverse request with no body, while host-retry allows sending it again
    plan: Option<Plan>,   // what is being opened, or waits in Again to be
}

/// A request `host-retry` may send again after its upstream could not be reached (unred-rs: a DNS or TCP connect
/// failure only, never TLS's, never once the upstream took bytes): its head, the tries left, the last target and when.
struct Retry { head: Vec<u8>, left: u32, last: String, at: u64 }

/// An upstream to open: TLS or not, its name, address and port, the bytes it gets first, and its key, the pool member
/// or host:port, which tells the same target tried again.
struct Plan { tls: bool, host: String, address: u32, port: u16, first: Vec<u8>, key: String }

const SAME_TARGET_MS: u64 = 1000; // unred-rs's pause before the same target is tried again

impl Conn {
    // listen-http's 301 to the same host on the first HTTPS port (unred-rs).
    fn redirected(&mut self, https_port: u16) {
        let Some(end) = head::end(&self.up) else {
            if self.up.len() > head::HEAD_MAX { self.refuse(Refused { status: 431, why: "the request head is too large" }); }
            return;
        };
        self.kind = "REDIRECT";
        match head::redirect(&self.up[..end], https_port) {
            Ok(location) => {
                let why = "redirecting to HTTPS";
                self.down = format!("HTTP/1.1 301 Moved Permanently\r\nServer: mind-unred\r\nLocation: {location}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{why}\n", why.len() + 1).into_bytes();
                self.target = location;
                (self.status, self.why, self.phase) = (301, why, Phase::Closing);
            }
            Err(r) => self.refuse(r),
        }
    }

    fn refuse(&mut self, r: Refused) {
        self.down = answer(r.status, r.why);
        (self.status, self.why, self.phase) = (r.status, r.why, Phase::Closing);
    }

    // The head, once whole: decided, resolved and opened, or refused.
    fn asked(&mut self, rules: &rules::Rules) {
        let Some(end) = head::end(&self.up) else {
            if self.up.len() > head::HEAD_MAX { self.refuse(Refused { status: 431, why: "the request head is too large" }); }
            return;
        };
        let rest = self.up.split_off(end);
        let asked = match head::parse(&self.up) { Ok(a) => a, Err(r) => return self.refuse(r) };
        let (host, port, first, kind) = match asked {
            Asked::Tunnel { host, port } => (host, port, rest, "TUNNEL"),
            Asked::Forward { host, port, mut head } => { head.extend_from_slice(&rest); (host, port, head, "HTTP") }
        };
        self.target = format!("{host}:{port}");
        self.kind = kind;
        match rules.decide(&host, port) {
            rules::Verdict::Allowed => {}
            rules::Verdict::Denied => return self.refuse(Refused { status: 403, why: "the proxy's rules deny this host" }),
            rules::Verdict::NotAllowed => return self.refuse(Refused { status: 403, why: "the proxy's rules do not allow this host" }),
        }
        let address = match rules::address(&host) {
            Some(a) => a,
            None => match socket::resolve(STACK, &host, 0, 0, RESOLVE_MS) {
                Ok(Ok(a)) => a,
                _ => return self.refuse(Refused { status: 502, why: "the host's name does not resolve" }),
            },
        };
        self.target = format!("{host}:{port} ({})", dotted(address));
        if !rules.admits(address, port, mind::network::public(address)) {
            return self.refuse(Refused { status: 403, why: "the name resolves to a private address no rule names" });
        }
        match socket::tcp_open(STACK, address, port) {
            Ok(Ok(s)) => { self.upstream = Some(Upstream::Tcp(s)); self.up = first; self.phase = Phase::Opening; self.moved = now(); }
            _ => self.refuse(Refused { status: 502, why: "the proxy may not open this connection" }),
        }
    }

    // A reverse proxy's head, once whole: routed and opened, or refused (104000-PRX-0002).
    fn routed(&mut self, router: &mut routing::Router, health: &mut health::Registry, host_retry: u32) {
        let Some(end) = head::end(&self.up) else {
            if self.up.len() > head::HEAD_MAX { self.refuse(Refused { status: 431, why: "the request head is too large" }); }
            return;
        };
        let rest = self.up.split_off(end);
        let head = core::mem::take(&mut self.up);
        if rest.is_empty() && host_retry > 0 && head::bodiless(&head) {
            self.retry = Some(Retry { head: head.clone(), left: host_retry, last: String::new(), at: 0 });
        }
        self.route(&head, rest, router, health);
    }

    // The head's route, chosen by the members' health now, and its upstream opened; or a 1 s wait first when the
    // route is the target that just failed.
    fn route(&mut self, head: &[u8], rest: Vec<u8>, router: &mut routing::Router, health: &mut health::Registry) {
        let asked = match head::routed(head) { Ok(a) => a, Err(r) => return self.refuse(r) };
        self.kind = "ROUTE";
        self.target = format!("{}{}", asked.host, asked.target);
        let at = now();
        let route = match router.resolve(asked.host, self.local, asked.target, &|key| health.available(key, at)) {
            Ok(Some(r)) => r,
            Ok(None) => return self.refuse(Refused { status: 404, why: "no rule names this request" }),
            Err(why) => return self.refuse(Refused { status: 400, why }),
        };
        let host = route.target.host.clone();
        let port = route.target.port;
        self.member = route.member.clone();
        let key = route.member.clone().unwrap_or_else(|| format!("{host}:{port}"));
        let address = match rules::address(&host) {
            Some(a) => a,
            None => match socket::resolve(STACK, &host, 0, 0, RESOLVE_MS) {
                Ok(Ok(a)) => a,
                _ => { self.plan = Some(Plan { tls: route.target.tls, host, address: 0, port, first: Vec::new(), key }); return self.unreached(router, health, 502, "the upstream's name does not resolve"); }
            },
        };
        let authority = if port == 80 { host.clone() } else { format!("{}:{}", host, port) };
        self.target = format!("{} -> {}{} ({})", self.target, authority, route.path_and_query, dotted(address));
        let mut first = asked.upstream(&route.path_and_query, &authority, &dotted(self.from.0), if self.serves == Serves::Https { "https" } else { "http" });
        first.extend_from_slice(&rest);
        self.plan = Some(Plan { tls: route.target.tls, host, address, port, first, key });
        if self.retry.as_ref().is_some_and(|r| r.at != 0 && self.plan.as_ref().is_some_and(|p| p.key == r.last) && now() < r.at + SAME_TARGET_MS) {
            self.phase = Phase::Again;
            return;
        }
        self.open(router, health);
    }

    // The plan's upstream opened; TLS on the proxy's own flow, its certificate checked for its name against the roots.
    fn open(&mut self, router: &mut routing::Router, health: &mut health::Registry) {
        let Some(plan) = self.plan.as_mut() else { return };
        let first = core::mem::take(&mut plan.first);
        if plan.tls {
            let opened = match tls::attach(TLS, SLOT_NETWORK) {
                Ok(Ok(session)) => match tls::start(TLS, session, &plan.host, plan.address, plan.port, false, OPEN_MS as u32) {
                    Ok(Ok(())) => Some(Upstream::Tls(session)),
                    other => { mind::println!("[UNRED] TLS START {}: {:?}", plan.host, other.map_err(|_| ())); let _ = tls::close(TLS, session); None }
                },
                other => { mind::println!("[UNRED] TLS ATTACH: {:?}", other.map_err(|_| ())); None }
            };
            match opened {
                Some(u) => { self.upstream = Some(u); self.up = first; self.phase = Phase::Opening; self.moved = now(); }
                None => self.refuse(Refused { status: 502, why: "the proxy may not open this upstream" }),
            }
            return;
        }
        match socket::tcp_open(STACK, plan.address, plan.port) {
            Ok(Ok(s)) => { self.upstream = Some(Upstream::Tcp(s)); self.up = first; self.phase = Phase::Opening; self.moved = now(); }
            _ => { plan.first = first; self.unreached(router, health, 502, "the proxy may not open this upstream") }
        }
    }

    // A pool member that gave no response head counts as a failure for its passive health.
    fn failed_member(&mut self, health: &mut health::Registry) {
        if let Some(m) = self.member.take() { if health.failure(&m, now()) { mind::println!("[UNRED] {} DOWN: NO ANSWER", m); } }
    }

    // The upstream could not be reached (a name or a TCP connect, before it took a byte): sent again while host-retry
    // allows, else refused with `status`.
    fn unreached(&mut self, router: &mut routing::Router, health: &mut health::Registry, status: u16, why: &'static str) {
        self.failed_member(health);
        if let Some(u) = self.upstream.take() { u.close(); }
        let key = self.plan.take().map(|p| p.key).unwrap_or_default();
        match self.retry.as_mut() {
            Some(r) if r.left > 0 => {
                r.left -= 1;
                (r.last, r.at) = (key, now());
                mind::println!("[UNRED] {} {}:{} -> {}: {}, SENT AGAIN ({} LEFT)", self.kind, dotted(self.from.0), self.from.1, self.target, why, r.left);
                let head = r.head.clone();
                self.route(&head, Vec::new(), router, health);
            }
            _ => self.refuse(Refused { status, why }),
        }
    }

    fn opening(&mut self, router: &mut routing::Router, health: &mut health::Registry) {
        let Some(u) = self.upstream else { return };
        let answer = match u {
            Upstream::Tcp(s) => socket::tcp_opened(STACK, s).map(|r| r.map_err(|e| e == Error::Again)),
            Upstream::Tls(s) => tls::connected(TLS, s).map(|r| r.map(|_| ()).map_err(|e| e == tls::Error::Again)),
        };
        let tcp = matches!(u, Upstream::Tcp(_));
        match answer.map_err(|_| ()) {
            Ok(Ok(())) => {
                if self.kind == "TUNNEL" { self.down.extend_from_slice(b"HTTP/1.1 200 Connection established\r\n\r\n"); }
                (self.phase, self.status, self.moved) = (Phase::Relay, 200, now());
                self.plan = None;
            }
            Ok(Err(true)) if now() - self.moved < OPEN_MS => {}
            // A TCP connect that failed or timed out may be sent again; TLS's failures are not (unred-rs).
            Ok(Err(true)) if tcp => self.unreached(router, health, 504, "the host did not answer in time"),
            Ok(Err(true)) => { self.failed_member(health); self.refuse(Refused { status: 504, why: "the host did not answer in time" }) }
            _ if tcp => self.unreached(router, health, 502, "the host refused the connection"),
            _ => { self.failed_member(health); self.refuse(Refused { status: 502, why: "the host refused the connection, or its certificate" }) }
        }
    }
}

// Up to `room` bytes from `socket` onto `into`; whether the peer closed.
fn take(socket: u32, into: &mut Vec<u8>) -> Result<usize, ()> {
    let room = BUFFER.saturating_sub(into.len()).min(CHUNK);
    if room == 0 { return Ok(0); }
    let mut chunk = [0u8; CHUNK];
    match socket::tcp_receive(STACK, socket, room as u32, &mut chunk[..room]) {
        Ok(Ok(n)) => { into.extend_from_slice(&chunk[..n]); Ok(n) }
        Ok(Err(Error::Again)) => Ok(0),
        _ => Err(()),
    }
}

// As much of `from` as `socket` takes now.
fn give(socket: u32, from: &mut Vec<u8>) -> Result<usize, ()> {
    if from.is_empty() { return Ok(0); }
    let n = from.len().min(CHUNK);
    match socket::tcp_send(STACK, socket, &from[..n]) {
        Ok(Ok(sent)) => { from.drain(..sent as usize); Ok(sent as usize) }
        Ok(Err(Error::Again)) => Ok(0),
        _ => Err(()),
    }
}

// As `take` and `give`, through a TLS session.
fn tls_take(session: u32, into: &mut Vec<u8>) -> Result<usize, ()> {
    let room = BUFFER.saturating_sub(into.len()).min(CHUNK);
    if room == 0 { return Ok(0); }
    let mut chunk = [0u8; CHUNK];
    match tls::receive(TLS, session, room as u32, &mut chunk[..room]) {
        Ok(Ok(n)) => { into.extend_from_slice(&chunk[..n]); Ok(n) }
        Ok(Err(tls::Error::Again)) => Ok(0),
        _ => Err(()),
    }
}

fn tls_give(session: u32, from: &mut Vec<u8>) -> Result<usize, ()> {
    if from.is_empty() { return Ok(0); }
    let n = from.len().min(CHUNK);
    match tls::send(TLS, session, &from[..n]) {
        Ok(Ok(sent)) => { from.drain(..sent as usize); Ok(sent as usize) }
        Ok(Err(tls::Error::Again)) => Ok(0),
        _ => Err(()),
    }
}

fn step(c: &mut Conn, rules: &rules::Rules, router: &mut routing::Router, health: &mut health::Registry, idle_ms: u64, host_retry: u32, https_port: u16) -> bool {
    match c.phase {
        Phase::Handshake => {
            // An accepted TLS session: the handshake as the server, which tls ends itself after 10 s.
            let Upstream::Tls(s) = c.client else { return false };
            match tls::served(TLS, s) {
                Ok(Ok(_)) => { c.phase = Phase::Head; c.since = now(); }
                Ok(Err(tls::Error::Again)) => {}
                other => { mind::println!("[UNRED] TLS SERVED {}:{}: {:?}", dotted(c.from.0), c.from.1, other.map_err(|_| ())); c.why = "the TLS handshake failed"; return false; }
            }
        }
        Phase::Head => {
            match c.client.take(&mut c.up) { Ok(_) => {} Err(()) => { c.why = "the client left before its head"; return false; } }
            if now() - c.since > HEAD_MS { c.refuse(Refused { status: 408, why: "no whole request head in time" }); }
            else {
                match c.serves {
                    Serves::Forward => c.asked(rules),
                    Serves::Redirect => c.redirected(https_port),
                    Serves::Plain | Serves::Https => c.routed(router, health, host_retry),
                }
            }
        }
        Phase::Opening => c.opening(router, health),
        Phase::Again => {
            if c.retry.as_ref().is_none_or(|r| now() >= r.at + SAME_TARGET_MS) { c.open(router, health); }
        }
        Phase::Relay => {
            let Some(up) = c.upstream else { return false };
            let mut moved = 0;
            if !c.client_done { match c.client.take(&mut c.up) { Ok(n) => moved += n, Err(()) => c.client_done = true } }
            match up.give(&mut c.up) { Ok(n) => { moved += n; c.sent_up += n as u64 } Err(()) => c.upstream_done = true }
            if !c.upstream_done { match up.take(&mut c.down) { Ok(n) => moved += n, Err(()) => c.upstream_done = true } }
            // The response head's first bytes: the member answered, whatever the status.
            if let Some(m) = c.member.take_if(|_| !c.down.is_empty()) { health.success(&m); }
            if c.upstream_done && c.down.is_empty() && c.sent_down == 0 { if let Some(m) = c.member.take() { health.failure(&m, now()); } }
            match c.client.give(&mut c.down) { Ok(n) => { moved += n; c.sent_down += n as u64 } Err(()) => c.client_done = true }
            if moved > 0 { c.moved = now(); }
            // Either side gone with nothing left for the other ends the connection; so does a long silence.
            if (c.client_done && c.up.is_empty()) || (c.upstream_done && c.down.is_empty()) { return false; }
            if now() - c.moved > idle_ms { c.why = "idle"; return false; }
        }
        Phase::Closing => {
            if c.client.give(&mut c.down).is_err() || c.down.is_empty() { return false; }
            if now() - c.moved > 5000 { return false; }
        }
    }
    true
}

/// The active probes (104000-PRX-0002, `balancerHealth.active`): every `intervalMs` each pool member's base plus
/// `path` is fetched, one probe at a time, as a socket of the 8 is kept for it; no redirect is followed, and an https
/// member's certificate is checked against the roots, as for requests.
struct Prober { active: health::Active, queue: Vec<(String, routing::Target)>, next_round: u64, current: Option<Probe> }

/// A probe in flight: its member, its upstream, the request still to send, what came back, and since when.
struct Probe { key: String, upstream: Upstream, request: Vec<u8>, got: Vec<u8>, opened: bool, closed: bool, since: u64 }

impl Prober {
    fn new(active: health::Active) -> Prober { Prober { active, queue: Vec::new(), next_round: now(), current: None } }

    fn stop(&mut self) { if let Some(p) = self.current.take() { p.upstream.close(); } }

    fn step(&mut self, router: &routing::Router, health: &mut health::Registry) {
        let Some(p) = self.current.as_mut() else {
            if self.queue.is_empty() {
                if now() < self.next_round { return; }
                self.next_round = now() + self.active.interval_ms;
                self.queue = router.targets().into_iter().rev().map(|(k, t)| (String::from(k), t.clone())).collect();
            }
            let Some((key, target)) = self.queue.pop() else { return };
            match self.start(&key, &target) {
                Ok(probe) => self.current = Some(probe),
                Err(why) => verdict(health, &key, false, why),
            }
            return;
        };
        let outcome = p.progress(&self.active);
        if let Some((healthy, why)) = outcome {
            let p = self.current.take().unwrap();
            p.upstream.close();
            verdict(health, &p.key, healthy, why);
        }
    }

    fn start(&self, key: &str, target: &routing::Target) -> Result<Probe, &'static str> {
        let address = match rules::address(&target.host) {
            Some(a) => a,
            None => match socket::resolve(STACK, &target.host, 0, 0, RESOLVE_MS.min(self.active.timeout_ms as u32)) { Ok(Ok(a)) => a, _ => return Err("THE NAME DOES NOT RESOLVE") },
        };
        let upstream = if target.tls {
            match tls::attach(TLS, SLOT_NETWORK) {
                Ok(Ok(session)) => match tls::start(TLS, session, &target.host, address, target.port, false, self.active.timeout_ms as u32) {
                    Ok(Ok(())) => Upstream::Tls(session),
                    _ => { let _ = tls::close(TLS, session); return Err("NO TLS SESSION"); }
                },
                _ => return Err("NO TLS SESSION"),
            }
        } else {
            match socket::tcp_open(STACK, address, target.port) { Ok(Ok(s)) => Upstream::Tcp(s), _ => return Err("NOT OPENED") }
        };
        let default = if target.tls { 443 } else { 80 };
        let authority = if target.port == default { target.host.clone() } else { format!("{}:{}", target.host, target.port) };
        let request = format!("GET {} HTTP/1.1\r\nHost: {authority}\r\nUser-Agent: mind-unred/health-probe\r\nConnection: close\r\n\r\n",
                              self.active.target(&target.path)).into_bytes();
        Ok(Probe { key: String::from(key), upstream, request, got: Vec::new(), opened: false, closed: false, since: now() })
    }
}

impl Probe {
    // The verdict once there is one: its status in expectStatus and expectBody in the body's first bytes.
    fn progress(&mut self, active: &health::Active) -> Option<(bool, &'static str)> {
        if now() - self.since > active.timeout_ms { return Some((false, "TIMED OUT")); }
        if !self.opened {
            let answer = match self.upstream {
                Upstream::Tcp(s) => socket::tcp_opened(STACK, s).map(|r| r.map_err(|e| e == Error::Again)),
                Upstream::Tls(s) => tls::connected(TLS, s).map(|r| r.map(|_| ()).map_err(|e| e == tls::Error::Again)),
            };
            match answer { Ok(Ok(())) => self.opened = true, Ok(Err(true)) => return None, _ => return Some((false, "REFUSED")) }
        }
        if self.upstream.give(&mut self.request).is_err() { return Some((false, "CLOSED BEFORE THE REQUEST")); }
        if !self.closed && self.upstream.take(&mut self.got).is_err() { self.closed = true; }
        let Some(end) = head::end(&self.got) else {
            return if self.closed || self.got.len() >= BUFFER { Some((false, "NO RESPONSE HEAD")) } else { None };
        };
        let status = self.got.strip_prefix(b"HTTP/1.").and_then(|r| r.get(2..5)).and_then(|d| core::str::from_utf8(d).ok()).and_then(|d| d.parse::<u16>().ok());
        let Some(status) = status else { return Some((false, "NO STATUS")) };
        let body = &self.got[end..];
        let enough = active.expect_body.is_empty() || body.len() >= active.expect_body.len() + health::PREFIX_SLACK || self.closed || self.got.len() >= BUFFER;
        if !enough { return None; }
        Some(if active.healthy(status, body) { (true, "PASSED") } else { (false, "STATUS OR BODY NOT EXPECTED") })
    }
}

// A probe's verdict recorded, and logged when it changed the member's state.
fn verdict(health: &mut health::Registry, key: &str, healthy: bool, why: &str) {
    if health.probed(key, healthy, now()) {
        mind::println!("[UNRED] {} {}: THE PROBE {}", key, if healthy { "UP" } else { "DOWN" }, if healthy { "PASSED" } else { why });
    }
}

fn end(c: Conn) {
    if let Some(u) = c.upstream { u.close(); }
    c.client.close();
    let why = if c.why.is_empty() { "done" } else { c.why };
    mind::println!("[UNRED] {} {}:{} -> {}: {} {}, UP {} DOWN {} BYTES, {} MS", c.kind, dotted(c.from.0), c.from.1,
                   if c.target.is_empty() { "-" } else { &c.target }, c.status, why, c.sent_up, c.sent_down, now() - c.since);
}

// The file's bytes, at most CONFIG_MAX.
fn read_text() -> Result<Vec<u8>, String> {
    let file = mind::fs::File::open(CONFIG).map_err(|e| format!("{CONFIG} NOT READ: {e:?}"))?;
    let mut text = alloc::vec![0u8; CONFIG_MAX + 1];
    let mut n = 0;
    while n < text.len() {
        match file.read_at(n, &mut text[n..]) { Ok(0) => break, Ok(k) => n += k, Err(e) => return Err(format!("{CONFIG} NOT READ: {e:?}")) }
    }
    if n > CONFIG_MAX { return Err(format!("{CONFIG} OVER {CONFIG_MAX} BYTES")); }
    text.truncate(n);
    Ok(text)
}

fn parse_config(text: &[u8]) -> Result<config::Config, String> {
    config::Config::parse(text).map_err(|r| format!("{CONFIG} REFUSED: {} {}", if r.key.is_empty() { "THE FILE" } else { &r.key }, r.why))
}

// What a configuration's listeners are, to tell a change that waits for a restart.
fn ports_of(c: &config::Config) -> Vec<(u16, Serves)> {
    let mut ports: Vec<(u16, Serves)> = Vec::new();
    if let Some(f) = &c.forward { ports.push((f.port, Serves::Forward)); }
    if let Some(r) = &c.reverse {
        ports.extend(r.ports.iter().map(|p| (*p, Serves::Plain)));
        ports.extend(r.https.iter().map(|p| (*p, Serves::Https)));
        ports.extend(r.redirect.iter().map(|p| (*p, Serves::Redirect)));
    }
    ports
}

// A listener: a TCP socket, or for HTTPS a TLS session listening through tls's server role, which presents the device
// certificate (tls.wit 1.3). Err: why, and whether trying again may help.
fn listen(port: u16, serves: Serves) -> Result<u32, (String, bool)> {
    if serves != Serves::Https {
        return match socket::tcp_listen(STACK, port, BACKLOG) { Ok(Ok(l)) => Ok(l), other => Err((format!("{:?}", other.map_err(|_| ())), true)) };
    }
    let session = match tls::attach(TLS, SLOT_NETWORK) { Ok(Ok(s)) => s, other => return Err((format!("TLS ATTACH {:?}", other.map_err(|_| ())), true)) };
    match tls::listen(TLS, session, port, BACKLOG) {
        Ok(Ok(())) => Ok(session),
        // The TLS client a shell lends a program may not present the device (BADGE_TLS_NO_DEVICE): init's may.
        Ok(Err(tls::Error::Denied)) => {
            let _ = tls::close(TLS, session);
            Err((String::from("TLS LISTEN DENIED: NO LISTENING GRANT FOR THE PORT, NO DEVICE KEY, OR A TLS CLIENT THAT MAY NOT PRESENT THE DEVICE (A PROGRAM RUN FROM THE SHELL)"), false))
        }
        other => { let _ = tls::close(TLS, session); Err((format!("TLS LISTEN {:?}", other.map_err(|_| ())), true)) }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("unred — unRedirector on MIND Core (104000): the forward proxy of the proxy-only mode, and a reverse proxy over plain HTTP.\nUsage: unred [--check-config]\nReads data/unred/config.json (unred-rs's format, its ported keys).");
    let check = mind::process::args_str().split_whitespace().any(|a| a == "--check-config");
    // A boot service holds in SLOT_VFS a read-only scope of data/unred/ (104000-KRN-0359), the shell's program the whole
    // volume: the file is tried as named, and through the scope when that does not find it (104000-PRX-0005).
    if mind::fs::File::open(CONFIG).is_err() {
        mind::fs::use_scope(Endpoint(SLOT_VFS), CONFIG_DIR);
        if mind::fs::File::open(CONFIG).is_ok() { mind::println!("[UNRED] {} READ THROUGH THE SCOPE OF {}/", CONFIG, CONFIG_DIR); }
    }
    let mut text = match read_text() { Ok(t) => t, Err(e) => { mind::println!("[UNRED] {}", e); return; } };
    let config = match parse_config(&text) { Ok(c) => c, Err(e) => { mind::println!("[UNRED] {}", e); return; } };
    // Each listener is a socket of the 8 netstack gives a client; each connection takes two of the rest.
    let ports = ports_of(&config);
    let ports_now = ports.clone(); // as configured, a listener skipped included, to tell a change at a reload
    if let Some(f) = &config.forward {
        mind::println!("[UNRED] FORWARD PROXY: TCP {}, {} ALLOW AND {} DENY PATTERNS, {} CONNECTIONS, IDLE {} S",
                       f.port, f.rules.allow.len(), f.rules.deny.len(), f.connections, f.idle_s);
    }
    if let Some(r) = &config.reverse {
        mind::println!("[UNRED] REVERSE PROXY: TCP {:?}, HTTPS {:?}, REDIRECT {:?}, {} POOL MEMBERS", r.ports, r.https, r.redirect, r.router.members().count());
    }
    let https_port = config.reverse.as_ref().and_then(|r| r.https.first().copied()).unwrap_or(443);
    if check { mind::println!("[UNRED] THE CONFIGURATION IS GOOD"); return; }
    // A socket is kept for the active probes while they are on.
    let probing = |c: &config::Config| c.reverse.as_ref().is_some_and(|r| r.active.is_some()) as usize;
    let mut connections = config.forward.as_ref().map_or(config::CONNECTIONS_MAX, |f| f.connections).min((8 - ports.len() - probing(&config)) / 2);
    let mut idle_ms = config.forward.as_ref().map_or(300, |f| f.idle_s) as u64 * 1000;
    let mut rules = config.forward.as_ref().map(|f| f.rules.clone()).unwrap_or_default();
    let mut health = health::Registry::new(config.reverse.as_ref().and_then(|r| r.health), config.reverse.as_ref().is_some_and(|r| r.active.is_some()));
    let mut prober = config.reverse.as_ref().and_then(|r| r.active.clone()).map(Prober::new);
    let mut host_retry = config.reverse.as_ref().map_or(0, |r| r.host_retry);
    let mut router = config.reverse.map(|r| r.router).unwrap_or_default();
    let mut listeners: Vec<(u32, u16, Serves)> = Vec::new();
    for (port, serves) in ports {
        let listener = loop {
            match listen(port, serves) {
                Ok(l) => break Some(l),
                Err((e, true)) => { mind::println!("[UNRED] NOT LISTENING ON TCP {}: {}; AGAIN IN {} S", port, e, AGAIN_MS / 1000); mind::time::sleep(AGAIN_MS); }
                Err((e, false)) => { mind::println!("[UNRED] NOT LISTENING ON TCP {}: {}", port, e); break None; }
            }
        };
        let Some(listener) = listener else { continue };
        mind::println!("[UNRED] LISTENING ON TCP {}{}", port, match serves { Serves::Https => " (HTTPS)", Serves::Redirect => " (REDIRECT TO HTTPS)", _ => "" });
        listeners.push((listener, port, serves));
    }
    let mut conns: Vec<Conn> = Vec::new();
    let mut looked = now();
    let mut said = String::new(); // the last refusal or read error logged, so that one is not logged every 2 s
    loop {
        for &(listener, port, serves) in &listeners {
            if conns.len() >= connections { break; }
            let accepted = if serves == Serves::Https {
                match tls::accept(TLS, listener) { Ok(Ok(a)) => Some((Upstream::Tls(a.session), a.address, a.port, Phase::Handshake)), _ => None }
            } else {
                match socket::tcp_accept(STACK, listener) { Ok(Ok(a)) => Some((Upstream::Tcp(a.socket), a.address, a.port, Phase::Head)), _ => None }
            };
            if let Some((client, address, from_port, phase)) = accepted {
                conns.push(Conn { client, from: (address, from_port), upstream: None, phase, local: if serves == Serves::Forward { 0 } else { port }, serves, member: None,
                                  up: Vec::new(), down: Vec::new(), target: String::new(), kind: "REQUEST", status: 0, why: "", since: now(), moved: now(),
                                  sent_up: 0, sent_down: 0, client_done: false, upstream_done: false, retry: None, plan: None });
            }
        }
        if let Some(p) = prober.as_mut() { p.step(&router, &mut health); }
        let mut i = 0;
        while i < conns.len() {
            if step(&mut conns[i], &rules, &mut router, &mut health, idle_ms, host_retry, https_port) { i += 1; } else { end(conns.swap_remove(i)); }
        }
        // The file read again when it changed (unred-rs's SIGHUP; MIND has no signals): a good one takes effect for the
        // next connections, a refused one leaves the last good one in force; the listeners change at the next start.
        if now() - looked >= RELOAD_MS {
            looked = now();
            match read_text() {
                Ok(t) if t != text => {
                    text = t;
                    match parse_config(&text) {
                        Ok(c) => {
                            if ports_of(&c) != ports_now { mind::println!("[UNRED] THE LISTENERS CHANGED IN {}: THEY TAKE EFFECT AT THE NEXT START", CONFIG); }
                            rules = c.forward.as_ref().map(|f| f.rules.clone()).unwrap_or_default();
                            connections = c.forward.as_ref().map_or(config::CONNECTIONS_MAX, |f| f.connections).min((8 - ports_now.len() - probing(&c)) / 2);
                            idle_ms = c.forward.as_ref().map_or(300, |f| f.idle_s) as u64 * 1000;
                            let active = c.reverse.as_ref().and_then(|r| r.active.clone());
                            health.renew(c.reverse.as_ref().and_then(|r| r.health), active.is_some(), c.reverse.as_ref().into_iter().flat_map(|r| r.router.members()));
                            if prober.as_ref().map(|p| &p.active) != active.as_ref() {
                                if let Some(p) = prober.as_mut() { p.stop(); }
                                prober = active.map(Prober::new);
                            }
                            host_retry = c.reverse.as_ref().map_or(0, |r| r.host_retry);
                            router = c.reverse.map(|r| r.router).unwrap_or_default();
                            mind::println!("[UNRED] {} READ AGAIN: {} ALLOW AND {} DENY PATTERNS, {} POOL MEMBERS", CONFIG, rules.allow.len(), rules.deny.len(), router.members().count());
                        }
                        Err(e) => { mind::println!("[UNRED] {}; THE LAST GOOD ONE STAYS", e); said = e; }
                    }
                }
                Ok(_) => {}
                Err(e) if e != said => { mind::println!("[UNRED] {}; THE LAST GOOD ONE STAYS", e); said = e; }
                Err(_) => {}
            }
        }
        mind::time::sleep(2);
    }
}
