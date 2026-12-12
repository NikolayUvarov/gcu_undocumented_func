//! The proxy's configuration (104000-PRX-0001, 0004), `data/unred/config.json` in `unred-rs`'s format: an object
//! whose keys are its settings. Keys starting `comment` or ending `-OFF` are notes and ignored, as in `unred-rs`; any
//! other key the port does not take refuses the file by name, so no setting is silently lost. Ported so far:
//! `forwardProxy`, the forward proxy of the proxy-only mode:
//! `{"listen": ":3128", "allow": ["host[:port]", …], "deny": […], "connections": 3, "idleSeconds": 300}`.
use crate::json::{walk, Kind};
use crate::rules::{Pattern, Rules};
use alloc::string::String;
use alloc::vec::Vec;

/// Patterns in `allow` and `deny`, each at most.
pub const PATTERNS_MAX: usize = 256;
/// Connections the forward proxy holds at once, at most: each takes two of the 8 sockets `netstack` gives a client,
/// beside its listener.
pub const CONNECTIONS_MAX: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forward { pub port: u16, pub rules: Rules, pub connections: usize, pub idle_s: u32 }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config { pub forward: Option<Forward> }

/// Why the file is refused: the key (or value) and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused { pub key: String, pub why: &'static str }

fn refused(key: &[u8], why: &'static str) -> Refused { Refused { key: String::from_utf8_lossy(key).into_owned(), why } }

fn note(key: &[u8]) -> bool { key.starts_with(b"comment") || key.ends_with(b"-OFF") }

// `unred-rs`'s keys this port does not take yet (README.md, MIGRATION.md): named apart from unknown keys.
const NOT_YET: [&str; 28] = ["rules", "rulesURL", "regExpRules", "balancer-weight", "balancerHealth", "host-retry", "cache",
    "websocketMaxMessageBytes", "passthroughDAV", "webdavResponseMode", "clientTLS", "backendTLS", "certExpiry", "rateLimit",
    "abuse", "trafficBudget", "alerts", "unRedAdmin", "selfUpdate", "fsAuth", "http3", "listen-https", "listen-http",
    "listen-proxy-http", "certs", "disable-http2", "configs", "workers"];

fn number(text: &[u8]) -> Option<u64> {
    if text.is_empty() || text.len() > 10 || !text.iter().all(u8::is_ascii_digit) { return None; }
    core::str::from_utf8(text).ok()?.parse().ok()
}

// `":PORT"`, `"PORT"` or `"A.B.C.D:PORT"`: the port the proxy listens on (who may connect is the listening grant's).
fn listen(text: &[u8]) -> Option<u16> {
    let text = core::str::from_utf8(text).ok()?;
    let port = text.rsplit_once(':').map_or(text, |(host, p)| if host.is_empty() || crate::rules::address(host).is_some() { p } else { "" });
    crate::rules::port(port)
}

impl Config {
    pub fn parse(text: &[u8]) -> Result<Config, Refused> {
        // What each value is to us, by its index: the object of `forwardProxy`, its lists, or a note's inside.
        #[derive(Clone, Copy, PartialEq)]
        enum Role { Root, Forward, Allow, Deny, Ignored, Other }
        let mut roles: Vec<Role> = Vec::new();
        let (mut forward, mut port, mut connections, mut idle) = (false, None, CONNECTIONS_MAX, 300u32);
        let mut rules = Rules::default();
        let mut error: Option<Refused> = None;
        let walked = walk(text, &mut |_index, v| {
            let role = match v.parent.map(|p| roles[p as usize]) {
                None if v.kind == Kind::Object => Role::Root,
                None => { error = Some(refused(b"", "the file is not a JSON object")); return Err(crate::json::Malformed) }
                Some(Role::Ignored) => Role::Ignored,
                Some(Role::Root) if note(v.key) => Role::Ignored,
                Some(Role::Root) => match v.key {
                    b"forwardProxy" if v.kind == Kind::Object => { forward = true; Role::Forward }
                    b"forwardProxy" => { error = Some(refused(v.key, "must be an object")); return Err(crate::json::Malformed) }
                    k if NOT_YET.iter().any(|n| n.as_bytes() == k) => { error = Some(refused(k, "not ported to MIND Core yet")); return Err(crate::json::Malformed) }
                    k => { error = Some(refused(k, "an unknown key")); return Err(crate::json::Malformed) }
                },
                Some(Role::Forward) if note(v.key) => Role::Ignored,
                Some(Role::Forward) => {
                    let bad = |why| Some(refused(v.key, why));
                    match (v.key, v.kind) {
                        (b"listen", Kind::String) => { port = listen(v.text); if port.is_none() { error = bad("not :PORT or A.B.C.D:PORT"); } Role::Other }
                        (b"allow", Kind::Array) => Role::Allow,
                        (b"deny", Kind::Array) => Role::Deny,
                        (b"connections", Kind::Number) => match number(v.text) {
                            Some(n) if (1..=CONNECTIONS_MAX as u64).contains(&n) => { connections = n as usize; Role::Other }
                            _ => { error = bad("not 1 to 3"); Role::Other }
                        },
                        (b"idleSeconds", Kind::Number) => match number(v.text) {
                            Some(n) if (1..=86_400).contains(&n) => { idle = n as u32; Role::Other }
                            _ => { error = bad("not 1 to 86400"); Role::Other }
                        },
                        (b"listen" | b"allow" | b"deny" | b"connections" | b"idleSeconds", _) => { error = bad("of the wrong type"); Role::Other }
                        _ => { error = bad("an unknown key of forwardProxy"); Role::Other }
                    }
                }
                Some(list @ (Role::Allow | Role::Deny)) => {
                    let into = if list == Role::Allow { &mut rules.allow } else { &mut rules.deny };
                    let name = if list == Role::Allow { b"allow" as &[u8] } else { b"deny" };
                    let pattern = (v.kind == Kind::String).then(|| core::str::from_utf8(v.text).ok().and_then(Pattern::parse)).flatten();
                    match pattern {
                        Some(_) if into.len() == PATTERNS_MAX => error = Some(refused(name, "more than 256 patterns")),
                        Some(p) => into.push(p),
                        None => error = Some(Refused { key: alloc::format!("{}: {}", String::from_utf8_lossy(name), String::from_utf8_lossy(v.text)), why: "not a host[:port] pattern" }),
                    }
                    Role::Other
                }
                Some(Role::Other) => Role::Other,
            };
            roles.push(role);
            if error.is_some() { return Err(crate::json::Malformed); }
            Ok(())
        });
        if let Some(e) = error { return Err(e); }
        if walked.is_err() { return Err(refused(b"", "not JSON within the reader's bounds")); }
        if !forward { return Ok(Config { forward: None }); }
        let port = port.ok_or(refused(b"forwardProxy", "has no listen"))?;
        Ok(Config { forward: Some(Forward { port, rules, connections, idle_s: idle }) })
    }
}
