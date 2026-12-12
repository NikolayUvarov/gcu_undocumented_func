//! A client's request head to the forward proxy (104000-PRX-0001): `CONNECT host:port` for a tunnel, or a plain HTTP
//! request in absolute form (`GET http://host[:port]/path`), whose head is rewritten for the host: the origin form,
//! its own `Host`, no hop-by-hop or proxy headers, `Connection: close`. Anything else is refused with its status.
use crate::rules::{address, name, port};
use alloc::string::String;
use alloc::vec::Vec;

/// A head's largest size, its blank line included.
pub const HEAD_MAX: usize = 8192;
/// Header lines in a head, at most.
pub const HEADERS_MAX: usize = 64;

/// Where the head ends: the index after its blank line.
pub fn end(buf: &[u8]) -> Option<usize> { buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4) }

#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// A tunnel to `host:port`, carried byte for byte.
    Tunnel { host: String, port: u16 },
    /// A plain request to `host:port`, with the head to send there.
    Forward { host: String, port: u16, head: Vec<u8> },
}

/// Why a head is refused: its status and a reason for the client and the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused { pub status: u16, pub why: &'static str }

const fn refused(status: u16, why: &'static str) -> Refused { Refused { status, why } }

fn token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

// `host:port` or `host` with `default`: a name or a dotted address, never userinfo or brackets.
fn authority(text: &str, default: Option<u16>) -> Result<(String, u16), Refused> {
    let bad = refused(400, "the host is not a name or an IPv4 address with a port");
    if text.contains('@') || text.contains('[') { return Err(bad); }
    let (host, p) = match text.rsplit_once(':') {
        Some((h, p)) => (h, port(p).ok_or(bad)?),
        None => (text, default.ok_or(bad)?),
    };
    let host = match address(host) { Some(_) => String::from(host), None => name(host).ok_or(bad)? };
    Ok((host, p))
}

// Headers a proxy does not pass on (RFC 9110 7.6.1), and those it sets itself. Transfer-Encoding stays: the body is
// carried as it comes.
fn dropped(header: &str) -> bool {
    ["connection", "proxy-connection", "keep-alive", "te", "trailer", "upgrade", "proxy-authorization", "proxy-authenticate", "host"]
        .iter().any(|h| header.eq_ignore_ascii_case(h))
}

/// A head's request line and header lines, checked: printable ASCII, a token method, HTTP/1.1 or 1.0, token names.
pub struct Lines<'h> { pub method: &'h str, pub target: &'h str, pub version: &'h str, pub headers: Vec<(&'h str, &'h str)> }

/// The head's lines, up to and with its blank line.
pub fn lines(head: &[u8]) -> Result<Lines<'_>, Refused> {
    if head.len() > HEAD_MAX { return Err(refused(431, "the request head is too large")); }
    // Printable ASCII, tabs and line ends only: no bytes a server or a log could take otherwise.
    if !head.iter().all(|&b| b == b'\t' || b == b'\r' || b == b'\n' || (0x20..0x7f).contains(&b)) {
        return Err(refused(400, "the request head holds a byte that is not printable ASCII"));
    }
    let text = core::str::from_utf8(head).map_err(|_| refused(400, "not text"))?;
    let text = text.strip_suffix("\r\n\r\n").ok_or(refused(400, "the head does not end in a blank line"))?;
    let mut lines = text.split("\r\n");
    let line = lines.next().unwrap_or("");
    let mut words = line.split(' ');
    let (method, target, version) = (words.next().unwrap_or(""), words.next().unwrap_or(""), words.next().unwrap_or(""));
    if words.next().is_some() || !token(method) || target.is_empty() { return Err(refused(400, "the request line is not METHOD TARGET VERSION")); }
    if version != "HTTP/1.1" && version != "HTTP/1.0" { return Err(refused(505, "only HTTP/1.1 and HTTP/1.0")); }
    let mut headers: Vec<(&str, &str)> = Vec::new();
    for l in lines {
        if l.contains('\r') || l.contains('\n') { return Err(refused(400, "a bare line end in the head")); }
        let (n, v) = l.split_once(':').ok_or(refused(400, "a header line without a colon"))?;
        if !token(n) { return Err(refused(400, "a header name that is not a token")); }
        if headers.len() == HEADERS_MAX { return Err(refused(431, "too many header lines")); }
        headers.push((n, v.trim_matches(|c| c == ' ' || c == '\t')));
    }
    // One length only, and never a length beside a coding: a second reading of the body is a smuggled request.
    let lengths: Vec<&str> = headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("content-length")).map(|(_, v)| *v).collect();
    if lengths.len() > 1 && lengths.iter().any(|l| *l != lengths[0]) { return Err(refused(400, "two different Content-Length headers")); }
    if !lengths.is_empty() && headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("transfer-encoding")) {
        return Err(refused(400, "Content-Length beside Transfer-Encoding"));
    }
    Ok(Lines { method, target, version, headers })
}

// The headers passed on: none that is the connection's own (RFC 9110 7.6.1) or the proxy's, nor those `Connection` names.
fn passed<'h>(headers: &[(&'h str, &'h str)], also: &[&str]) -> Vec<(&'h str, &'h str)> {
    let named: Vec<&str> = headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("connection")).flat_map(|(_, v)| v.split(',')).map(|s| s.trim()).collect();
    headers.iter().filter(|(n, _)| !dropped(n) && !named.iter().any(|c| c.eq_ignore_ascii_case(n)) && !also.iter().any(|a| a.eq_ignore_ascii_case(n))).copied().collect()
}

/// The client's head, up to and with its blank line.
pub fn parse(head: &[u8]) -> Result<Asked, Refused> {
    let Lines { method, target, version, headers } = lines(head)?;
    if method == "CONNECT" {
        let (host, port) = authority(target, None)?;
        return Ok(Asked::Tunnel { host, port });
    }
    let lower = target.get(..8).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    if lower.starts_with("https://") { return Err(refused(400, "an https URL goes through CONNECT")); }
    if !lower.starts_with("http://") { return Err(refused(400, "a proxy takes an absolute http URL or CONNECT")); }
    let rest = &target[7..];
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, port) = authority(&rest[..cut], Some(80))?;
    let path = &rest[cut..];
    if path.contains('#') { return Err(refused(400, "a fragment in the request target")); }
    let mut out = String::new();
    out.push_str(method); out.push(' ');
    if path.is_empty() || path.starts_with('?') { out.push('/'); }
    out.push_str(path); out.push(' '); out.push_str(version); out.push_str("\r\nHost: "); out.push_str(&host);
    if port != 80 { out.push(':'); out.push_str(&alloc::format!("{port}")); }
    out.push_str("\r\n");
    for (n, v) in passed(&headers, &[]) { out.push_str(n); out.push_str(": "); out.push_str(v); out.push_str("\r\n"); }
    out.push_str("Connection: close\r\n\r\n");
    Ok(Asked::Forward { host, port, head: out.into_bytes() })
}

/// Whether the request carries no body: no Transfer-Encoding and no Content-Length but 0. `host-retry` sends only
/// these again, as unred-rs does.
pub fn bodiless(head: &[u8]) -> bool {
    lines(head).is_ok_and(|l| !l.headers.iter().any(|(n, v)| n.eq_ignore_ascii_case("transfer-encoding") || (n.eq_ignore_ascii_case("content-length") && *v != "0")))
}

/// A request to the reverse proxy: its origin-form target and the Host it names, and the head for the upstream built
/// by `upstream`.
pub struct Routed<'h> { pub host: &'h str, pub target: &'h str, lines: Lines<'h> }

/// The client's head to the reverse proxy: an origin-form target (`/path?query`) and a `Host` header.
pub fn routed(head: &[u8]) -> Result<Routed<'_>, Refused> {
    let lines = lines(head)?;
    if !lines.target.starts_with('/') { return Err(refused(400, "the request target is not an origin-form path")); }
    let hosts: Vec<&str> = lines.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("host")).map(|(_, v)| *v).collect();
    if hosts.len() > 1 { return Err(refused(400, "more than one Host header")); }
    let host = hosts.first().copied().unwrap_or("");
    if host.is_empty() && lines.version == "HTTP/1.1" { return Err(refused(400, "an HTTP/1.1 request without Host")); }
    Ok(Routed { host, target: lines.target, lines })
}

impl Routed<'_> {
    /// The head for the upstream: the route's path and query, the upstream's own Host, the client and its Host in
    /// X-Forwarded-For, -Host and -Proto (as unred-rs's configuration mode forms them), and Connection: close.
    pub fn upstream(&self, path_and_query: &str, authority: &str, client: &str, proto: &str) -> Vec<u8> {
        let mut out = String::new();
        out.push_str(self.lines.method); out.push(' '); out.push_str(path_and_query); out.push(' '); out.push_str(self.lines.version);
        out.push_str("\r\nHost: "); out.push_str(authority); out.push_str("\r\n");
        for (n, v) in passed(&self.lines.headers, &["x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "forwarded"]) {
            out.push_str(n); out.push_str(": "); out.push_str(v); out.push_str("\r\n");
        }
        out.push_str("X-Forwarded-For: "); out.push_str(client);
        out.push_str("\r\nX-Forwarded-Host: "); out.push_str(self.host);
        out.push_str("\r\nX-Forwarded-Proto: "); out.push_str(proto); out.push_str("\r\nConnection: close\r\n\r\n");
        out.into_bytes()
    }
}

/// `listen-http`'s answer (unred-rs's redirect_location): the same host on the first HTTPS port, 443 left unsaid, with
/// the request's path and query. A request without Host is refused, as there is nowhere to send it.
pub fn redirect(head: &[u8], https_port: u16) -> Result<String, Refused> {
    let r = routed(head)?;
    if r.host.is_empty() { return Err(refused(400, "a redirect to HTTPS needs Host")); }
    let host = r.host.rsplit_once(':').filter(|(_, p)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).map_or(r.host, |(h, _)| h);
    if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') { return Err(refused(400, "a Host that is not a name or an address")); }
    Ok(if https_port == 443 { alloc::format!("https://{host}{}", r.target) } else { alloc::format!("https://{host}:{https_port}{}", r.target) })
}
