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
use mind::abi::{BootInfo, SLOT_NETWORK, SLOT_TLS};
use mind::idl::socket::{self, Error};
use mind::idl::tls;
use mind::ipc::Endpoint;
use mind::json;

mind::request!(mind::process::REQUEST_NETWORK | mind::process::REQUEST_TLS);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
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
enum Phase { Head, Opening, Relay, Closing }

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

struct Conn {
    client: u32, from: (u32, u16), upstream: Option<Upstream>, phase: Phase,
    local: u16, // the reverse proxy's listening port this client came in on; 0 for the forward proxy
    member: Option<String>, // the pool member it goes to, for its passive health; cleared once it answered
    up: Vec<u8>, down: Vec<u8>, // waiting for the upstream, waiting for the client
    target: String, kind: &'static str, status: u16, why: &'static str,
    since: u64, moved: u64, sent_up: u64, sent_down: u64, client_done: bool, upstream_done: bool,
}

impl Conn {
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

    // A reverse proxy's head, once whole: its route, the upstream resolved and opened, or refused (104000-PRX-0002).
    fn routed(&mut self, router: &mut routing::Router, health: &health::Registry) {
        let Some(end) = head::end(&self.up) else {
            if self.up.len() > head::HEAD_MAX { self.refuse(Refused { status: 431, why: "the request head is too large" }); }
            return;
        };
        let rest = self.up.split_off(end);
        let head = core::mem::take(&mut self.up);
        let asked = match head::routed(&head) { Ok(a) => a, Err(r) => return self.refuse(r) };
        self.kind = "ROUTE";
        self.target = format!("{}{}", asked.host, asked.target);
        let at = now();
        let route = match router.resolve(asked.host, self.local, asked.target, &|key| health.available(key, at)) {
            Ok(Some(r)) => r,
            Ok(None) => return self.refuse(Refused { status: 404, why: "no rule names this request" }),
            Err(why) => return self.refuse(Refused { status: 400, why }),
        };
        let host = route.target.host.clone();
        self.member = route.member.clone();
        let address = match rules::address(&host) {
            Some(a) => a,
            None => match socket::resolve(STACK, &host, 0, 0, RESOLVE_MS) { Ok(Ok(a)) => a, _ => return self.refuse(Refused { status: 502, why: "the upstream's name does not resolve" }) },
        };
        let authority = if route.target.port == 80 { host.clone() } else { format!("{}:{}", host, route.target.port) };
        self.target = format!("{} -> {}{} ({})", self.target, authority, route.path_and_query, dotted(address));
        let mut first = asked.upstream(&route.path_and_query, &authority, &dotted(self.from.0));
        first.extend_from_slice(&rest);
        let opened = if route.target.tls {
            // TLS on the proxy's own flow, the upstream's certificate checked for its name against the roots.
            match tls::attach(TLS, SLOT_NETWORK) {
                Ok(Ok(session)) => match tls::start(TLS, session, &host, address, route.target.port, false, OPEN_MS as u32) {
                    Ok(Ok(())) => Some(Upstream::Tls(session)),
                    other => { mind::println!("[UNRED] TLS START {}: {:?}", host, other.map_err(|_| ())); let _ = tls::close(TLS, session); None }
                },
                other => { mind::println!("[UNRED] TLS ATTACH: {:?}", other.map_err(|_| ())); None }
            }
        } else {
            match socket::tcp_open(STACK, address, route.target.port) { Ok(Ok(s)) => Some(Upstream::Tcp(s)), _ => None }
        };
        match opened {
            Some(u) => { self.upstream = Some(u); self.up = first; self.phase = Phase::Opening; self.moved = now(); }
            None => self.refuse(Refused { status: 502, why: "the proxy may not open this upstream" }),
        }
    }

    fn opening(&mut self) {
        let Some(u) = self.upstream else { return };
        let answer = match u {
            Upstream::Tcp(s) => socket::tcp_opened(STACK, s).map(|r| r.map_err(|e| e == Error::Again)),
            Upstream::Tls(s) => tls::connected(TLS, s).map(|r| r.map(|_| ()).map_err(|e| e == tls::Error::Again)),
        };
        match answer.map_err(|_| ()) {
            Ok(Ok(())) => {
                if self.kind == "TUNNEL" { self.down.extend_from_slice(b"HTTP/1.1 200 Connection established\r\n\r\n"); }
                (self.phase, self.status, self.moved) = (Phase::Relay, 200, now());
            }
            Ok(Err(true)) if now() - self.moved < OPEN_MS => {}
            Ok(Err(true)) => self.refuse(Refused { status: 504, why: "the host did not answer in time" }),
            _ => self.refuse(Refused { status: 502, why: "the host refused the connection, or its certificate" }),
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

fn step(c: &mut Conn, rules: &rules::Rules, router: &mut routing::Router, health: &mut health::Registry, idle_ms: u64) -> bool {
    match c.phase {
        Phase::Head => {
            match take(c.client, &mut c.up) { Ok(_) => {} Err(()) => { c.why = "the client left before its head"; return false; } }
            if now() - c.since > HEAD_MS { c.refuse(Refused { status: 408, why: "no whole request head in time" }); }
            else if c.local == 0 { c.asked(rules); } else { c.routed(router, health); }
        }
        Phase::Opening => {
            c.opening();
            // Refused, timed out, or its TLS failed: no response head, a failure of its pool member.
            if c.phase == Phase::Closing { if let Some(m) = c.member.take() { if health.failure(&m, now()) { mind::println!("[UNRED] {} DOWN: NO ANSWER", m); } } }
        }
        Phase::Relay => {
            let Some(up) = c.upstream else { return false };
            let mut moved = 0;
            if !c.client_done { match take(c.client, &mut c.up) { Ok(n) => moved += n, Err(()) => c.client_done = true } }
            match up.give(&mut c.up) { Ok(n) => { moved += n; c.sent_up += n as u64 } Err(()) => c.upstream_done = true }
            if !c.upstream_done { match up.take(&mut c.down) { Ok(n) => moved += n, Err(()) => c.upstream_done = true } }
            // The response head's first bytes: the member answered, whatever the status.
            if let Some(m) = c.member.take_if(|_| !c.down.is_empty()) { health.success(&m); }
            if c.upstream_done && c.down.is_empty() && c.sent_down == 0 { if let Some(m) = c.member.take() { health.failure(&m, now()); } }
            match give(c.client, &mut c.down) { Ok(n) => { moved += n; c.sent_down += n as u64 } Err(()) => c.client_done = true }
            if moved > 0 { c.moved = now(); }
            // Either side gone with nothing left for the other ends the connection; so does a long silence.
            if (c.client_done && c.up.is_empty()) || (c.upstream_done && c.down.is_empty()) { return false; }
            if now() - c.moved > idle_ms { c.why = "idle"; return false; }
        }
        Phase::Closing => {
            if give(c.client, &mut c.down).is_err() || c.down.is_empty() { return false; }
            if now() - c.moved > 5000 { return false; }
        }
    }
    true
}

fn end(c: Conn) {
    if let Some(u) = c.upstream { u.close(); }
    let _ = socket::close(STACK, c.client);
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
fn ports_of(c: &config::Config) -> Vec<(u16, bool)> {
    let mut ports: Vec<(u16, bool)> = Vec::new();
    if let Some(f) = &c.forward { ports.push((f.port, false)); }
    if let Some(r) = &c.reverse { ports.extend(r.ports.iter().map(|p| (*p, true))); }
    ports
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("unred — unRedirector on MIND Core (104000): the forward proxy of the proxy-only mode, and a reverse proxy over plain HTTP.\nUsage: unred [--check-config]\nReads data/unred/config.json (unred-rs's format, its ported keys).");
    let check = mind::process::args_str().split_whitespace().any(|a| a == "--check-config");
    let mut text = match read_text() { Ok(t) => t, Err(e) => { mind::println!("[UNRED] {}", e); return; } };
    let config = match parse_config(&text) { Ok(c) => c, Err(e) => { mind::println!("[UNRED] {}", e); return; } };
    // Each listener is a socket of the 8 netstack gives a client; each connection takes two of the rest.
    let mut ports: Vec<(u16, bool)> = Vec::new(); // (port, reverse)
    if let Some(f) = &config.forward {
        mind::println!("[UNRED] FORWARD PROXY: TCP {}, {} ALLOW AND {} DENY PATTERNS, {} CONNECTIONS, IDLE {} S",
                       f.port, f.rules.allow.len(), f.rules.deny.len(), f.connections, f.idle_s);
        ports.push((f.port, false));
    }
    if let Some(r) = &config.reverse {
        mind::println!("[UNRED] REVERSE PROXY: TCP {:?}, {} POOL MEMBERS", r.ports, r.router.members().count());
        ports.extend(r.ports.iter().map(|p| (*p, true)));
    }
    if check { mind::println!("[UNRED] THE CONFIGURATION IS GOOD"); return; }
    let mut connections = config.forward.as_ref().map_or(config::CONNECTIONS_MAX, |f| f.connections).min((8 - ports.len()) / 2);
    let mut idle_ms = config.forward.as_ref().map_or(300, |f| f.idle_s) as u64 * 1000;
    let mut rules = config.forward.as_ref().map(|f| f.rules.clone()).unwrap_or_default();
    let mut health = health::Registry::new(config.reverse.as_ref().and_then(|r| r.health));
    let mut router = config.reverse.map(|r| r.router).unwrap_or_default();
    let mut listeners: Vec<(u32, u16, bool)> = Vec::new();
    for (port, reverse) in ports {
        let listener = loop {
            match socket::tcp_listen(STACK, port, BACKLOG) {
                Ok(Ok(l)) => break l,
                other => { mind::println!("[UNRED] NOT LISTENING ON TCP {}: {:?}; AGAIN IN {} S", port, other, AGAIN_MS / 1000); mind::time::sleep(AGAIN_MS); }
            }
        };
        mind::println!("[UNRED] LISTENING ON TCP {}", port);
        listeners.push((listener, port, reverse));
    }
    let mut conns: Vec<Conn> = Vec::new();
    let (mut looked, ports_now): (u64, Vec<(u16, bool)>) = (now(), listeners.iter().map(|&(_, p, r)| (p, r)).collect());
    let mut said = String::new(); // the last refusal or read error logged, so that one is not logged every 2 s
    loop {
        for &(listener, port, reverse) in &listeners {
            if conns.len() >= connections { break; }
            if let Ok(Ok(a)) = socket::tcp_accept(STACK, listener) {
                conns.push(Conn { client: a.socket, from: (a.address, a.port), upstream: None, phase: Phase::Head, local: if reverse { port } else { 0 }, member: None,
                                  up: Vec::new(), down: Vec::new(), target: String::new(), kind: "REQUEST", status: 0, why: "", since: now(), moved: now(),
                                  sent_up: 0, sent_down: 0, client_done: false, upstream_done: false });
            }
        }
        let mut i = 0;
        while i < conns.len() {
            if step(&mut conns[i], &rules, &mut router, &mut health, idle_ms) { i += 1; } else { end(conns.swap_remove(i)); }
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
                            connections = c.forward.as_ref().map_or(config::CONNECTIONS_MAX, |f| f.connections).min((8 - ports_now.len()) / 2);
                            idle_ms = c.forward.as_ref().map_or(300, |f| f.idle_s) as u64 * 1000;
                            health = health::Registry::new(c.reverse.as_ref().and_then(|r| r.health));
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
