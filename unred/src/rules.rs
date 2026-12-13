//! The forward proxy's rules (104000-PRX-0001): which host and port a client may reach. A pattern is `host[:port]`:
//! `*` any host, `*.suffix` any name below the suffix (not the suffix itself), a name, or a dotted IPv4 address; no
//! port is any port. A deny pattern wins over an allow pattern, and with no allow pattern nothing is allowed.
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Host { Any, Name(String), Below(String), Address(u32) }

/// One `host[:port]` pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern { host: Host, port: Option<u16> }

/// A dotted IPv4 address, four decimal parts of at most three digits.
pub fn address(text: &str) -> Option<u32> {
    let mut parts = text.split('.');
    let mut value = 0u32;
    for _ in 0..4 {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) { return None; }
        value = value << 8 | part.parse::<u8>().ok()? as u32;
    }
    parts.next().is_none().then_some(value)
}

/// A host name as DNS keeps it (RFC 1035 labels, letters, digits and hyphens), lowercased, without a final dot.
pub fn name(text: &str) -> Option<String> {
    let text = text.strip_suffix('.').unwrap_or(text);
    if text.is_empty() || text.len() > 253 { return None; }
    for label in text.split('.') {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') { return None; }
        if !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') { return None; }
    }
    Some(text.to_ascii_lowercase())
}

/// A port of 1 to 65535.
pub fn port(text: &str) -> Option<u16> {
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) { return None; }
    text.parse::<u16>().ok().filter(|p| *p != 0)
}

impl Pattern {
    pub fn parse(text: &str) -> Option<Pattern> {
        let (host, port) = match text.rsplit_once(':') { Some((h, p)) => (h, Some(self::port(p)?)), None => (text, None) };
        let host = if host == "*" { Host::Any }
            else if let Some(suffix) = host.strip_prefix("*.") { Host::Below(name(suffix)?) }
            else if let Some(a) = address(host) { Host::Address(a) }
            else { Host::Name(name(host)?) };
        Some(Pattern { host, port })
    }

    /// Whether the pattern names `host` (a name as `name` returns it, or a dotted address) and `port`.
    pub fn matches(&self, host: &str, port: u16) -> bool {
        if self.port.is_some_and(|p| p != port) { return false; }
        match &self.host {
            Host::Any => true,
            Host::Name(n) => n == host,
            Host::Below(suffix) => host.len() > suffix.len() + 1 && host.ends_with(suffix.as_str()) && host.as_bytes()[host.len() - suffix.len() - 1] == b'.',
            Host::Address(a) => address(host) == Some(*a),
        }
    }

    /// Whether the pattern names this address itself, which lets a private address be reached.
    pub fn names_address(&self, address: u32, port: u16) -> bool {
        self.host == Host::Address(address) && self.port.is_none_or(|p| p == port)
    }
}

/// What the rules say of a host and port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict { Allowed, Denied, NotAllowed }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules { pub allow: Vec<Pattern>, pub deny: Vec<Pattern> }

impl Rules {
    pub fn decide(&self, host: &str, port: u16) -> Verdict {
        if self.deny.iter().any(|p| p.matches(host, port)) { Verdict::Denied }
        else if self.allow.iter().any(|p| p.matches(host, port)) { Verdict::Allowed }
        else { Verdict::NotAllowed }
    }

    /// Whether the address a name resolved to may be reached: a public one always, a private one (this network,
    /// loopback, link-local and the like) only when an allow pattern names it, so a name cannot lead inside.
    pub fn admits(&self, address: u32, port: u16, public: bool) -> bool {
        public || self.allow.iter().any(|p| p.names_address(address, port))
    }
}
