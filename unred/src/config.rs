//! The proxy's configuration (104000-PRX-0001, 0002, 0004), `data/unred/config.json` in `unred-rs`'s format: an object
//! whose keys are its settings. Keys starting `comment` or ending `-OFF` are notes and ignored, as in `unred-rs`; any
//! other key the port does not take refuses the file by name, so no setting is silently lost. Ported so far:
//! - `forwardProxy` (MIND's own key), the forward proxy of the proxy-only mode:
//!   `{"listen": ":3128", "allow": ["host[:port]", …], "deny": […], "connections": 3, "idleSeconds": 300}`;
//! - `listen-proxy-http`, `rules`, `rulesURL` and `balancer-weight`, the reverse proxy over plain HTTP, as `unred-rs`
//!   reads them (its README and docs/balancer.md);
//! - `balancerHealth` (passive and active) and `host-retry`, as `unred-rs` reads them;
//! - `listen-https`, the reverse proxy's TLS frontend through `tls`'s server role, and `listen-http`, its redirect to
//!   HTTPS. `certs` is refused: the frontend presents the device certificate (or `tlsserver.pem`'s chain for the device
//!   key), whose key never leaves the key service; a key in a file, as `unred-rs` reads one, is not taken.
use crate::json::{walk_with, Kind};
use crate::routing::{PoolSpec, Router};
use crate::rules::{Pattern, Rules};
use alloc::string::String;
use alloc::vec::Vec;

/// Patterns in `allow` and `deny`, each at most.
pub const PATTERNS_MAX: usize = 256;
/// Connections the forward proxy holds at once, at most: each takes two of the 8 sockets `netstack` gives a client,
/// beside its listener.
pub const CONNECTIONS_MAX: usize = 3;
/// Listeners of each kind of the reverse proxy (`listen-proxy-http`, `listen-https`, `listen-http`), at most: each is a
/// socket of the 8.
pub const LISTENERS_MAX: usize = 2;
/// Sockets `netstack` gives a client.
pub const SOCKETS: usize = 8;
/// Rules, `rulesURL` paths and pools, each at most.
pub const ROUTES_MAX: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forward { pub port: u16, pub rules: Rules, pub connections: usize, pub idle_s: u32 }

/// The reverse proxy: the ports `listen-proxy-http`, `listen-https` and `listen-http` name, the route table, and
/// `balancerHealth`'s passive part.
#[derive(Debug)]
/// `host-retry`: how many times a request with no body is sent again after its upstream could not be reached;
/// `active`: `balancerHealth.active` when enabled.
pub struct Reverse { pub ports: Vec<u16>, pub https: Vec<u16>, pub redirect: Vec<u16>, pub router: Router, pub health: Option<crate::health::Passive>, pub active: Option<crate::health::Active>, pub host_retry: u32 }

#[derive(Debug, Default)]
pub struct Config { pub forward: Option<Forward>, pub reverse: Option<Reverse> }

/// Why the file is refused: the key (or value) and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused { pub key: String, pub why: String }

fn refused(key: &[u8], why: &str) -> Refused { Refused { key: String::from_utf8_lossy(key).into_owned(), why: String::from(why) } }

fn note(key: &[u8]) -> bool { key.starts_with(b"comment") || key.ends_with(b"-OFF") }

// `unred-rs`'s keys this port does not take yet (README.md, MIGRATION.md): named apart from unknown keys.
const NOT_YET: [&str; 18] = ["regExpRules", "cache", "websocketMaxMessageBytes", "passthroughDAV",
    "webdavResponseMode", "clientTLS", "backendTLS", "certExpiry", "rateLimit", "abuse", "trafficBudget", "alerts", "unRedAdmin",
    "selfUpdate", "fsAuth", "http3", "disable-http2", "configs"];
/// The listener keys, in the order of `Role::Listen`'s index.
const LISTEN_KEYS: [&[u8]; 3] = [b"listen-proxy-http", b"listen-https", b"listen-http"];

fn number(text: &[u8]) -> Option<u64> {
    if text.is_empty() || text.len() > 10 || !text.iter().all(u8::is_ascii_digit) { return None; }
    core::str::from_utf8(text).ok()?.parse().ok()
}

// A weight as `unred-rs` takes it: an integer, a sign allowed, so that a negative one is refused by name.
fn integer(text: &[u8]) -> Option<i128> {
    let digits = text.strip_prefix(b"-").unwrap_or(text);
    if digits.is_empty() || digits.len() > 20 || !digits.iter().all(u8::is_ascii_digit) { return None; }
    core::str::from_utf8(text).ok()?.parse().ok()
}

// `":PORT"`, `"PORT"` or `"A.B.C.D:PORT"`: the port the proxy listens on (who may connect is the listening grant's).
fn listen(text: &[u8]) -> Option<u16> {
    let text = core::str::from_utf8(text).ok()?;
    let port = text.rsplit_once(':').map_or(text, |(host, p)| if host.is_empty() || crate::rules::address(host).is_some() { p } else { "" });
    crate::rules::port(port)
}

fn text(bytes: &[u8]) -> String { String::from_utf8_lossy(bytes).into_owned() }

// A pool as read: its front, its members, whether it is in tiers.
struct PoolRead { front: String, primary: Vec<(String, i128)>, backup: Option<Vec<(String, i128)>>, flat: bool, tiered: bool }

impl Config {
    pub fn parse(source: &[u8]) -> Result<Config, Refused> {
        // What each value is to us, by its index.
        #[derive(Clone, Copy, PartialEq)]
        enum Role { Root, Forward, Allow, Deny, Ignored, Other, Listen(usize), Rules, Urls, Weights, Front(usize), Tier(usize, bool), Health, Passive, Active, Expect }
        let mut roles: Vec<Role> = Vec::new();
        let (mut forward, mut port, mut connections, mut idle) = (false, None, CONNECTIONS_MAX, 300u32);
        let mut rules = Rules::default();
        let (mut routes, mut urls, mut pools): (Vec<(String, String)>, Vec<(String, String)>, Vec<PoolRead>) = Default::default();
        let mut listening: [Vec<u16>; 3] = Default::default(); // by LISTEN_KEYS
        let mut listen_seen = [false; 3];
        let (mut health, mut max_fails, mut fail_timeout) = (false, 0u64, 0u64);
        let (mut active, mut probe_path, mut interval, mut timeout) = (false, String::new(), 0u64, 0u64);
        let (mut statuses, mut expect_body): (Vec<u64>, Vec<u8>) = Default::default();
        let mut host_retry = 3u32; // absent or 0: 3; -1: none (unred-rs)
        let mut error: Option<Refused> = None;
        // Strings up to expectBody's 4096 bytes (unred-rs's bound); json's own walk stops at 512.
        let mut string = alloc::vec![0u8; crate::health::EXPECT_BODY_MAX];
        let walked = walk_with(source, &mut string, &mut |_index, v| {
            let fail = |key: &[u8], why: &str| Some(refused(key, why));
            let role = match v.parent.map(|p| roles[p as usize]) {
                None if v.kind == Kind::Object => Role::Root,
                None => { error = fail(b"", "the file is not a JSON object"); Role::Other }
                Some(Role::Ignored) => Role::Ignored,
                Some(Role::Root) if note(v.key) => Role::Ignored,
                Some(Role::Root) => match (v.key, v.kind) {
                    (b"forwardProxy", Kind::Object) => { forward = true; Role::Forward }
                    (k, kind @ (Kind::String | Kind::Array)) if LISTEN_KEYS.contains(&k) => {
                        let i = LISTEN_KEYS.iter().position(|l| *l == k).unwrap_or(0);
                        listen_seen[i] = true;
                        if kind == Kind::Array { Role::Listen(i) } else {
                            match listen(v.text) { Some(p) => listening[i].push(p), None => error = fail(v.key, "not :PORT or A.B.C.D:PORT") }
                            Role::Other
                        }
                    }
                    (b"certs", _) => { error = fail(v.key, "not ported: the https listeners present the device certificate, or tlsserver.pem's chain for the device key, which never leaves the key service"); Role::Other }
                    (b"rules", Kind::Object) => Role::Rules,
                    (b"rulesURL", Kind::Object) => Role::Urls,
                    (b"balancer-weight", Kind::Object) => Role::Weights,
                    (b"balancerHealth", Kind::Object) => { health = true; Role::Health }
                    (b"host-retry", Kind::Number) => {
                        match v.text { b"-1" => host_retry = 0, b"0" => host_retry = 3, t => match number(t) { Some(n @ 1..=100) => host_retry = n as u32, _ => error = fail(v.key, "must be -1 (no retry), 0 (default 3) or 1..=100") } }
                        Role::Other
                    }
                    (b"forwardProxy" | b"listen-proxy-http" | b"listen-https" | b"listen-http" | b"rules" | b"rulesURL" | b"balancer-weight" | b"balancerHealth" | b"host-retry", _) => { error = fail(v.key, "of the wrong type"); Role::Other }
                    (k, _) if NOT_YET.iter().any(|n| n.as_bytes() == k) => { error = fail(k, "not ported to MIND Core yet"); Role::Other }
                    (k, _) => { error = fail(k, "an unknown key"); Role::Other }
                },
                Some(Role::Listen(i)) => {
                    match (v.kind, listen(v.text)) { (Kind::String, Some(p)) => listening[i].push(p), _ => error = fail(LISTEN_KEYS[i], "not :PORT or A.B.C.D:PORT") }
                    Role::Other
                }
                Some(table @ (Role::Rules | Role::Urls)) => {
                    let into = if table == Role::Rules { &mut routes } else { &mut urls };
                    match v.kind {
                        _ if note(v.key) => Role::Ignored,
                        Kind::String if into.len() < ROUTES_MAX => { into.push((text(v.key), text(v.text))); Role::Other }
                        Kind::String => { error = fail(if table == Role::Rules { b"rules" } else { b"rulesURL" }, "more than 256 entries"); Role::Other }
                        _ => { error = fail(v.key, "targets must be strings"); Role::Other }
                    }
                }
                Some(Role::Weights) if note(v.key) => Role::Ignored,
                Some(Role::Weights) => match v.kind {
                    Kind::Object if pools.len() < ROUTES_MAX => { pools.push(PoolRead { front: text(v.key), primary: Vec::new(), backup: None, flat: false, tiered: false }); Role::Front(pools.len() - 1) }
                    Kind::Object => { error = fail(b"balancer-weight", "more than 256 pools"); Role::Other }
                    _ => { error = fail(v.key, "a balancer-weight entry must be an object"); Role::Other }
                },
                Some(Role::Front(_)) if note(v.key) => Role::Ignored,
                Some(Role::Front(i)) => match (v.key, v.kind) {
                    (b"primary", Kind::Object) => { pools[i].tiered = true; Role::Tier(i, true) }
                    (b"backup", Kind::Object) => { pools[i].tiered = true; pools[i].backup = Some(Vec::new()); Role::Tier(i, false) }
                    (b"backup", Kind::Null) => { pools[i].tiered = true; Role::Other }
                    (b"primary" | b"backup", _) => { error = fail(v.key, "a tier must be an object"); Role::Other }
                    (k, Kind::Number) => {
                        pools[i].flat = true;
                        match integer(v.text) { Some(w) => pools[i].primary.push((text(k), w)), None => error = fail(k, "balancer weights must be nonnegative signed-64-bit integers") }
                        Role::Other
                    }
                    (k, _) => { error = fail(k, "balancer weights must be nonnegative signed-64-bit integers"); Role::Other }
                },
                Some(Role::Tier(..)) if note(v.key) => Role::Ignored,
                Some(Role::Tier(i, primary)) => {
                    match (v.kind, integer(v.text)) {
                        (Kind::Number, Some(w)) => { let into = if primary { &mut pools[i].primary } else { pools[i].backup.get_or_insert_with(Vec::new) }; into.push((text(v.key), w)); }
                        _ => error = fail(v.key, "balancer weights must be nonnegative signed-64-bit integers"),
                    }
                    Role::Other
                }
                Some(Role::Health) if note(v.key) => Role::Ignored,
                Some(Role::Health) => match (v.key, v.kind) {
                    (b"passive", Kind::Object) => Role::Passive,
                    (b"active", Kind::Object) => Role::Active,
                    (k, _) => { error = fail(k, "an unknown key of balancerHealth"); Role::Other }
                },
                Some(Role::Passive) if note(v.key) => Role::Ignored,
                Some(Role::Passive) => {
                    match (v.key, v.kind, number(v.text)) {
                        (b"maxFails", Kind::Number, Some(n)) => max_fails = n,
                        (b"failTimeoutMs", Kind::Number, Some(n)) => fail_timeout = n,
                        (b"recoveryProbe", Kind::True, _) => error = fail(v.key, "is not implemented in unred-rs either"),
                        (b"recoveryProbe", Kind::False, _) => {}
                        (k @ (b"maxFails" | b"failTimeoutMs"), _, _) => error = fail(k, "must be a nonnegative integer"),
                        (k, _, _) => error = fail(k, "an unknown key of balancerHealth.passive"),
                    }
                    Role::Other
                }
                Some(Role::Active) if note(v.key) => Role::Ignored,
                Some(Role::Active) => {
                    let bad = |why| Some(refused(v.key, why));
                    let mut role = Role::Other;
                    match (v.key, v.kind) {
                        (b"enabled", Kind::True) => active = true,
                        (b"enabled", Kind::False) => active = false,
                        (b"path", Kind::String) => probe_path = text(v.text),
                        (b"intervalMs", Kind::Number) => match number(v.text) { Some(n) => interval = n, None => error = bad("must be a nonnegative integer") },
                        (b"timeoutMs", Kind::Number) => match number(v.text) { Some(n) => timeout = n, None => error = bad("must be a nonnegative integer") },
                        (b"expectStatus", Kind::Array) => role = Role::Expect,
                        (b"expectBody", Kind::String) => expect_body = v.text.to_vec(),
                        (b"enabled" | b"path" | b"intervalMs" | b"timeoutMs" | b"expectStatus" | b"expectBody", _) => error = bad("of the wrong type"),
                        (k, _) => error = fail(k, "an unknown key of balancerHealth.active"),
                    }
                    role
                }
                Some(Role::Expect) => {
                    match (v.kind, number(v.text)) { (Kind::Number, Some(n)) => statuses.push(n), _ => error = fail(b"expectStatus", "entries must be HTTP status codes") }
                    Role::Other
                }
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
                        None => error = Some(Refused { key: alloc::format!("{}: {}", text(name), text(v.text)), why: String::from("not a host[:port] pattern") }),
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
        let forward = if forward {
            let port = port.ok_or(refused(b"forwardProxy", "has no listen"))?;
            Some(Forward { port, rules, connections, idle_s: idle })
        } else { None };
        if let Some(p) = pools.iter().find(|p| p.flat && p.tiered) { return Err(refused(p.front.as_bytes(), "a pool is flat or in tiers (primary, backup), not both")); }
        let routed = !routes.is_empty() || !urls.is_empty() || !pools.is_empty();
        for i in 0..3 {
            if listen_seen[i] && listening[i].is_empty() { return Err(refused(LISTEN_KEYS[i], "names no port")); }
            if listening[i].len() > LISTENERS_MAX { return Err(refused(LISTEN_KEYS[i], "more than 2 listeners")); }
        }
        let [ports, https, redirect] = listening;
        let all: Vec<u16> = forward.iter().map(|f| f.port).chain(ports.iter().chain(&https).chain(&redirect).copied()).collect();
        if let Some(i) = (0..all.len()).find(|&i| all[..i].contains(&all[i])) {
            // The key that names it the second time, by its place in `all`.
            let at = i - forward.is_some() as usize;
            let key = if at < ports.len() { LISTEN_KEYS[0] } else if at < ports.len() + https.len() { LISTEN_KEYS[1] } else { LISTEN_KEYS[2] };
            return Err(refused(key, "a port named twice"));
        }
        if !redirect.is_empty() && https.is_empty() { return Err(refused(b"listen-http", "is an HTTPS redirect and requires listen-https")); }
        // Each listener is a socket of the 8, a connection two, the active probes one: at least one connection is left.
        if all.len() + active as usize + 2 > SOCKETS { return Err(refused(b"", "the listeners leave no socket for a connection (8 a client)")); }
        let reverse = if routed || !ports.is_empty() || !https.is_empty() {
            if ports.is_empty() && https.is_empty() { return Err(refused(b"rules", "the routes have no listener (listen-proxy-http)")); }
            let rule_refs: Vec<(&str, &str)> = routes.iter().map(|(k, t)| (k.as_str(), t.as_str())).collect();
            let url_refs: Vec<(&str, &str)> = urls.iter().map(|(k, t)| (k.as_str(), t.as_str())).collect();
            let specs = pools.iter().map(|p| PoolSpec {
                front: p.front.as_str(),
                primary: p.primary.iter().map(|(u, w)| (u.as_str(), *w)).collect(),
                backup: p.backup.as_ref().map(|b| b.iter().map(|(u, w)| (u.as_str(), *w)).collect()),
            }).collect();
            let router = Router::new(&rule_refs, &url_refs, specs).map_err(|e| Refused { key: String::from("rules"), why: e })?;
            let health = if health { Some(crate::health::Passive::new(max_fails, fail_timeout).map_err(|e| refused(b"balancerHealth.passive", e))?) } else { None };
            let active = if active {
                Some(crate::health::Active::new(&probe_path, interval, timeout, &statuses, &expect_body).map_err(|e| refused(b"balancerHealth.active", e))?)
            } else { None };
            Some(Reverse { ports, https, redirect, router, health, active, host_retry })
        } else { None };
        if forward.is_none() && reverse.is_none() { return Err(refused(b"", "no listener: forwardProxy or listen-proxy-http")); }
        Ok(Config { forward, reverse })
    }
}
