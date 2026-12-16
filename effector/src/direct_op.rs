//! Single-use LAN operations (direct_v1, 750-EFF-0046), the session's side: the heartbeat's offer, and one admitted
//! operation served to the executor over one TLS 1.3 connection on the private network. The decisions without the
//! network are `effector::direct`'s. As the Linux agent does it (the server's `agent/linux/direct.go`):
//! - **The offer**, only with the owner's `direct` address and `direct on`, the address a card's with its link up, and
//!   the device certificate readable: its SHA-256 is the pin.
//! - **Before listening**, the peer on that card's subnet, the pin the server passed ours, and the server's authority
//!   (`direct_check`); again at the request, every `RECHECK_MS`, and before a delivery is committed.
//! - **One connection from the peer alone, one request**, its key proving the digest the server passed; the listener
//!   closes then, or after `FIRST_REQUEST_MS` without one.
//! - **The bytes go through the gateway** as `deliver_file` and `collect_file` do, under the owner's policy; `exec` runs
//!   only what the agent runs (`health`). The outcome is the command's answer, acknowledged as usual.
use super::*;
use effector::direct::{self, Head};
use mind::sha256;

/// The offer is looked at again this often (interfaces and the policy's word, not every heartbeat).
const OFFER_LOOK_MS: usize = 10_000;
/// A peer's handshake and head must come within this long of its connection.
const HEAD_MS: u64 = 4000;

/// A `direct_v1` command's `direct` object, kept from its poll until it runs.
#[derive(Clone, Debug)]
pub struct Pending { pub id: String, pub operation: String, pub peer: String, pub key_sha256: String, pub certificate_sha256: String }

/// The offer as last looked at: the address as text, the port, the certificate's SHA-256.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer { pub address: String, pub port: u16, pub certificate: String, pub local: u32, pub prefix: u8 }

impl Agent {
    /// The offer for the heartbeat, looked at again every `OFFER_LOOK_MS`.
    pub(crate) fn direct_offer(&mut self) -> Option<&Offer> {
        if now() >= self.direct_look_at {
            self.direct_look_at = now() + OFFER_LOOK_MS;
            let fresh = self.direct_offer_now();
            if fresh.as_ref().map(|o| &o.address) != self.direct_cached.as_ref().map(|o| &o.address) {
                match &fresh {
                    Some(o) => mind::println!("EFFECTOR: SINGLE-USE LAN OPERATIONS OFFERED ON {}:{}, CERTIFICATE SHA-256 {}", o.address, o.port, o.certificate),
                    None if self.direct_cached.is_some() => mind::println!("EFFECTOR: SINGLE-USE LAN OPERATIONS NO LONGER OFFERED"),
                    None => {}
                }
            }
            self.direct_cached = fresh;
        }
        self.direct_cached.as_ref()
    }

    /// The offer now: the owner's address and word, a card with that address and its link up, the device certificate.
    fn direct_offer_now(&self) -> Option<Offer> {
        let (local, port) = self.config.direct()?;
        if !matches!(gateway::direct_allowed(GATEWAY), Ok(true)) { return None; }
        let (_, prefix) = card_of(local)?;
        let mut der = [0u8; 512];
        let n = match tls::certificate(TLS, &mut der) { Ok(Ok(n)) if n > 0 && n <= der.len() => n, _ => return None };
        let mut hex = [0u8; 64];
        direct::hex_sha256(&der[..n], &mut hex);
        let [a, b, c, d] = local.to_be_bytes();
        Some(Offer { address: alloc::format!("{a}.{b}.{c}.{d}"), port, certificate: String::from(core::str::from_utf8(&hex).ok()?), local, prefix })
    }

    /// The server's authority over the operation now: `direct_check`, answered `direct_active` equal to `id`.
    fn direct_check(&mut self, id: &str) -> bool {
        let mut buf = [0u8; 256];
        let Ok(body) = wire::direct_check(&mut buf, id) else { return false };
        let body = body.to_vec();
        let mut status = self.request(Method::Post, "/api/commands/ack", "", Some(&body));
        // A kept connection the server had closed meanwhile answers nothing: once more, on a new one.
        if status.is_none() { status = self.request(Method::Post, "/api/commands/ack", "", Some(&body)); }
        let active = status == Some(200) && self.answer(|v| wire::direct_active(v, id)).unwrap_or(false);
        if !active { mind::println!("EFFECTOR: {}: direct_check ANSWERED {:?}, {} BYTES: NOT ACTIVE", id, status, self.body.len()); }
        active
    }

    /// An admitted `direct_v1` command: its outcome kept as its answer.
    #[inline(never)]
    pub(crate) fn direct_operation(&mut self, id: &str, payload: &str, o: &gateway::Origin) -> session::Final {
        let outcome = self.direct_serve(id, payload, o);
        let kept = self.keep_result(id, outcome.as_bytes());
        mind::println!("EFFECTOR: {}: direct_v1 {}", id, outcome);
        if kept { session::Final::Reported } else { session::Final::Failed(session::Failure::Io) }
    }

    fn direct_serve(&mut self, id: &str, payload: &str, o: &gateway::Origin) -> String {
        let fail = |code: &str| { let mut b = [0u8; 160]; direct::failure(&mut b, code).map_or_else(String::new, |n| String::from(core::str::from_utf8(&b[..n]).unwrap_or(""))) };
        let Some(p) = self.direct_pending.take().filter(|p| p.id == id) else { return fail("invalid_direct_request") };
        let timeout_s = self.parsed(payload.as_bytes(), wire::timeout_seconds).ok().flatten().unwrap_or(0);
        if !matches!(p.operation.as_str(), "exec" | "collect_file" | "deliver_file") || !(1..=3600).contains(&timeout_s) { return fail("invalid_direct_request"); }
        let deadline = now() as u64 + timeout_s * 1000;
        let Some(offer) = self.direct_offer_now() else { return fail("direct_not_authorized") };
        let peer = config::ipv4(&p.peer).unwrap_or(0);
        let on_link = card_of(offer.local).is_some_and(|(up, prefix)| direct::on_link(offer.local, peer, offer.local, prefix, up));
        if peer == 0 || !on_link || p.certificate_sha256 != offer.certificate || !self.direct_check(id) { return fail("direct_not_authorized"); }
        // The listener: the device certificate, through tls's server role on the flow's listening grant for the port.
        let listener = match tls::attach(TLS, SLOT_NETWORK) { Ok(Ok(s)) => s, _ => return fail("direct_bind_failed") };
        if !matches!(tls::listen(TLS, listener, offer.port, 1), Ok(Ok(()))) {
            mind::println!("EFFECTOR: {}: NO LISTENER ON TCP {} (tls REFUSED IT: THE LISTENING GRANT, OR A CLIENT THAT MAY NOT PRESENT THE DEVICE)", id, offer.port);
            let _ = tls::close(TLS, listener);
            return fail("direct_bind_failed");
        }
        mind::println!("EFFECTOR: {}: LISTENING ON {}:{} FOR {} ALONE, {} S AT MOST", id, offer.address, offer.port, p.peer, direct::FIRST_REQUEST_MS / 1000);
        let (first_by, mut next_check) = (now() as u64 + direct::FIRST_REQUEST_MS, now() as u64 + direct::RECHECK_MS);
        let served = loop {
            let t = now() as u64;
            if t >= deadline { break Err("direct_cancelled_or_expired"); }
            if t >= first_by { break Err("direct_unreachable_or_firewall"); }
            if t >= next_check { next_check = t + direct::RECHECK_MS; if !self.direct_check(id) { break Err("direct_cancelled_or_expired"); } }
            match tls::accept(TLS, listener) {
                Ok(Ok(a)) if a.address != peer => { let _ = tls::close(TLS, a.session); }
                Ok(Ok(a)) => match request(a.session, id, &p.key_sha256) {
                    Ok((head, rest)) => break Ok((a.session, head, rest)),
                    Err(status) => { if status != 0 { respond(a.session, status, "text/plain", b"refused\n", &[]); } let _ = tls::close(TLS, a.session); }
                },
                _ => { mind::time::sleep(20); }
            }
        };
        // Claimed, or over: the listener goes either way.
        let _ = tls::close(TLS, listener);
        let (conn, head, rest) = match served { Ok(c) => c, Err(code) => return fail(code) };
        if !self.direct_check(id) { respond(conn, 403, "text/plain", b"refused\n", &[]); let _ = tls::close(TLS, conn); return fail("direct_not_authorized"); }
        let outcome = match p.operation.as_str() {
            "exec" => self.direct_exec(conn, payload, head),
            "deliver_file" => self.direct_deliver(id, conn, payload, head, rest, deadline, o),
            _ => self.direct_collect(id, conn, payload, head, deadline, o),
        };
        let _ = tls::close(TLS, conn);
        outcome.unwrap_or_else(|code| fail(code))
    }

    /// `exec` of what the agent runs: `health` alone; its result is the response's body and the command's answer.
    fn direct_exec(&mut self, conn: u32, payload: &str, head: Head) -> Result<String, &'static str> {
        if head.length != 0 { respond(conn, 400, "text/plain", b"no body\n", &[]); return Err("invalid_direct_request"); }
        let command = self.parsed(payload.as_bytes(), |v| wire::exec_command(v).map(String::from)).map_err(|_| "invalid_direct_request")?;
        let mut buf = [0u8; 1024];
        let json = if command.trim() == "health" {
            let (healthy, line) = health_line().ok_or("direct_not_authorized")?;
            wire::exec_result(&mut buf, if healthy { 0 } else { 1 }, &line, "exit status 1").map_err(|_| "invalid_direct_request")?
        } else {
            wire::exec_result(&mut buf, 1, "", "action_not_allowed").map_err(|_| "invalid_direct_request")?
        };
        let json = String::from(core::str::from_utf8(json).unwrap_or(""));
        respond(conn, 200, "application/json", json.as_bytes(), &[]);
        Ok(json)
    }

    /// `deliver_file`: the request's body, of the announced size, into the gateway's delivery, checked and committed there.
    #[allow(clippy::too_many_arguments)]
    fn direct_deliver(&mut self, id: &str, conn: u32, payload: &str, head: Head, rest: Vec<u8>, deadline: u64, o: &gateway::Origin) -> Result<String, &'static str> {
        let (path, size, sha256, overwrite) = self.parsed(payload.as_bytes(), |v| wire::deliver(v).map(|d| (String::from(d.path), d.size, String::from(d.sha256), d.overwrite)))
            .map_err(|_| "invalid_direct_request")?;
        if head.length != size || size > direct::BYTES_MAX { respond(conn, 400, "text/plain", b"size\n", &[]); return Err("invalid_direct_request"); }
        let handle = match gateway::deliver_begin(GATEWAY, o, &path, size, &sha256, overwrite) {
            Ok(Ok(h)) => h,
            _ => { respond(conn, 409, "text/plain", b"refused\n", &[]); return Err("direct_not_authorized"); }
        };
        let (mut offset, mut piece, mut next_check) = (0u64, rest, now() as u64 + direct::RECHECK_MS);
        let mut chunk = [0u8; 4096];
        let moved = loop {
            while piece.len() >= 32768 || (offset + piece.len() as u64 == size && !piece.is_empty()) {
                let n = piece.len().min(32768);
                if !matches!(gateway::write(GATEWAY, handle, offset, &piece[..n]), Ok(Ok(()))) { break; }
                offset += n as u64;
                piece.drain(..n);
                beat::session::progress();
            }
            if offset == size { break Ok(()); }
            let t = now() as u64;
            if t >= deadline { break Err("direct_cancelled_or_expired"); }
            if t >= next_check { next_check = t + direct::RECHECK_MS; if !self.direct_check(id) { break Err("direct_cancelled_or_expired"); } }
            match tls::receive(TLS, conn, chunk.len() as u32, &mut chunk) {
                Ok(Ok(n)) if n > 0 => { if offset + (piece.len() + n) as u64 > size { break Err("invalid_direct_request"); } piece.extend_from_slice(&chunk[..n]); }
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => { mind::time::sleep(2); }
                _ => break Err("direct_cancelled_or_expired"),
            }
        };
        if let Err(code) = moved { mind::println!("EFFECTOR: {}: deliver_file STOPPED AT {}/{}: {}", id, offset, size, code); let _ = gateway::close(GATEWAY, handle); return Err(code); }
        // The authority once more before the file takes its name (the server's direct-lan.md).
        if !self.direct_check(id) { let _ = gateway::close(GATEWAY, handle); respond(conn, 403, "text/plain", b"refused\n", &[]); return Err("direct_not_authorized"); }
        let d = match gateway::deliver_commit(GATEWAY, handle) {
            Ok(Ok(d)) => d,
            _ => { respond(conn, 409, "text/plain", b"not committed\n", &[]); return Err("direct_source_changed"); }
        };
        let receipt = alloc::format!(r#"{{"path":"{}","status":"completed","exit_code":0,"direct":true,"size":{},"sha256":"{}"}}"#, json_text(d.path.as_str()), d.size, d.sha256.as_str());
        respond(conn, 200, "application/json", receipt.as_bytes(), &[]);
        Ok(receipt)
    }

    /// `collect_file`: the file the gateway opens, sent as the response's body with its SHA-256, checked as it goes.
    fn direct_collect(&mut self, id: &str, conn: u32, payload: &str, head: Head, deadline: u64, o: &gateway::Origin) -> Result<String, &'static str> {
        let (path, max) = self.parsed(payload.as_bytes(), |v| wire::collect(v).map(|c| (String::from(c.path), c.max_bytes))).map_err(|_| "invalid_direct_request")?;
        if head.length != 0 { respond(conn, 400, "text/plain", b"no body\n", &[]); return Err("invalid_direct_request"); }
        let t = match gateway::open_file(GATEWAY, o, &path) {
            Ok(Ok(t)) if !t.truncated && t.size <= max.unwrap_or(direct::BYTES_MAX).min(direct::BYTES_MAX) => t,
            Ok(Ok(t)) => { let _ = gateway::close(GATEWAY, t.handle); respond(conn, 409, "text/plain", b"too large\n", &[]); return Err("invalid_direct_request"); }
            _ => { respond(conn, 409, "text/plain", b"refused\n", &[]); return Err("direct_not_authorized"); }
        };
        let length = alloc::format!("{}", t.size);
        let sha = String::from(t.sha256.as_str());
        let headers = [("Content-Length", length.as_str()), ("X-Content-Sha256", sha.as_str())];
        let started = respond_head(conn, 200, "application/octet-stream", &headers);
        let mut hash = sha256::Sha256::new();
        let (mut offset, mut piece, mut next_check) = (0u64, alloc::vec![0u8; 32768], now() as u64 + direct::RECHECK_MS);
        let stopped: Option<&str> = if !started { Some("THE RESPONSE HEAD WAS NOT SENT") } else { loop {
            if offset == t.size { break None; }
            let now_ms = now() as u64;
            if now_ms >= deadline { break Some("THE OPERATION'S TIME ENDED"); }
            if now_ms >= next_check { next_check = now_ms + direct::RECHECK_MS; if !self.direct_check(id) { break Some("THE SERVER'S AUTHORITY ENDED"); } }
            let n = match gateway::read(GATEWAY, t.handle, offset, &mut piece) { Ok(Ok(n)) if n > 0 => n, _ => break Some("THE GATEWAY'S READ FAILED") };
            hash.update(&piece[..n]);
            if !send_all(conn, &piece[..n]) { break Some("THE PEER TOOK NO MORE"); }
            offset += n as u64;
            beat::session::progress();
        } };
        let _ = gateway::close(GATEWAY, t.handle);
        if let Some(why) = stopped { mind::println!("EFFECTOR: {}: collect_file STOPPED AT {}/{}: {}", id, offset, t.size, why); return Err("direct_cancelled_or_expired"); }
        let mut hex = [0u8; 64];
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for (i, b) in hash.finish().iter().enumerate() { hex[2 * i] = HEX[(b >> 4) as usize]; hex[2 * i + 1] = HEX[(b & 15) as usize]; }
        if core::str::from_utf8(&hex).ok() != Some(sha.as_str()) { return Err("direct_source_changed"); }
        Ok(alloc::format!(r#"{{"path":"{}","status":"completed","exit_code":0,"direct":true,"size":{},"sha256":"{}"}}"#, json_text(&path), t.size, sha))
    }
}

/// The card with `address`, its link's state and its prefix, as the stack tells a flow's client.
fn card_of(address: u32) -> Option<(bool, u8)> {
    let stack = Endpoint(SLOT_NETWORK);
    let interfaces = socket::interfaces(stack).ok()?.ok()?;
    let i = interfaces.as_slice().iter().find(|i| i.address == address)?;
    let up = socket::cards(stack).ok().and_then(|r| r.ok()).is_some_and(|cards| cards.as_slice().iter().any(|c| c.card == i.card && c.up));
    Some((up, i.prefix))
}

/// A peer's connection until its request head: the handshake as the server, the head within `HEAD_MS`, then its key.
/// Err(status) to answer (0: nothing, the connection just closes).
fn request(session: u32, id: &str, key_sha256: &str) -> Result<(Head, Vec<u8>), u16> {
    let until = now() as u64 + HEAD_MS;
    loop {
        match tls::served(TLS, session) {
            Ok(Ok(_)) => break,
            Ok(Err(tls::Error::Again)) if (now() as u64) < until => { mind::time::sleep(5); }
            _ => return Err(0),
        }
    }
    let mut got: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(e) = http_end(&got) { break e; }
        if got.len() > direct::HEAD_MAX || now() as u64 >= until { return Err(400); }
        match tls::receive(TLS, session, chunk.len() as u32, &mut chunk) {
            Ok(Ok(n)) if n > 0 => got.extend_from_slice(&chunk[..n]),
            Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => { mind::time::sleep(2); }
            _ => return Err(0),
        }
    };
    let head = direct::parse_head(&got[..end], id).map_err(|b| b.status())?;
    if !direct::proves(&head.key, key_sha256) { return Err(403); }
    Ok((head, got.split_off(end)))
}

fn http_end(buf: &[u8]) -> Option<usize> { buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4) }

fn send_all(session: u32, mut data: &[u8]) -> bool {
    let until = now() as u64 + 10_000;
    while !data.is_empty() {
        match tls::send(TLS, session, &data[..data.len().min(4096)]) {
            Ok(Ok(n)) if n > 0 => data = &data[n as usize..],
            Ok(Ok(_)) | Ok(Err(tls::Error::Again)) if (now() as u64) < until => { mind::time::sleep(2); }
            _ => return false,
        }
    }
    true
}

fn respond_head(session: u32, status: u16, content_type: &str, headers: &[(&str, &str)]) -> bool {
    let reason = match status { 200 => "OK", 400 => "Bad Request", 403 => "Forbidden", 409 => "Conflict", _ => "Error" };
    let mut text = alloc::format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nConnection: close\r\n");
    for (n, v) in headers { text.push_str(n); text.push_str(": "); text.push_str(v); text.push_str("\r\n"); }
    text.push_str("\r\n");
    send_all(session, text.as_bytes())
}

fn respond(session: u32, status: u16, content_type: &str, body: &[u8], headers: &[(&str, &str)]) {
    let length = alloc::format!("{}", body.len());
    let mut all: Vec<(&str, &str)> = Vec::from(headers);
    all.push(("Content-Length", length.as_str()));
    if respond_head(session, status, content_type, &all) { let _ = send_all(session, body); }
}

// A path as JSON text: the gateway's paths are printable ASCII; a quote or a backslash is escaped.
fn json_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() { if c == '"' || c == '\\' { out.push('\\'); } out.push(c); }
    out
}
