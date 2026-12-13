//! The reverse proxy's route table (104000-PRX-0002), `unred-rs`'s `routing.rs` ported: exact `rulesURL` paths first,
//! then `rules` with a local port (the host's, then the port's own), then the longest literal host + path prefix, the
//! empty key the last resort. A target `!http(s)://…` strips the matched prefix. A target named in `balancer-weight`
//! is a pool: deterministic weighted round robin over its healthy primary members, then its healthy backup, then all
//! of them, so a pool fully down still gets a try. Not ported yet: `file://` targets, `regExpRules`, `configs`.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A target `http(s)://HOST[:PORT][/path]`: no credentials, query or fragment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target { pub tls: bool, pub host: String, pub port: u16, pub path: String, pub strip: bool, spelling: String }

impl Target {
    pub fn parse(value: &str) -> Result<Target, &'static str> {
        let bad = "target must be http(s)://HOST[:PORT][/path] without credentials, query or fragment";
        let (strip, text) = value.strip_prefix('!').map_or((false, value), |v| (true, v));
        if text.starts_with("file://") { return Err("file:// targets are not ported to MIND Core yet"); }
        let (tls, rest) = if let Some(r) = text.strip_prefix("https://") { (true, r) } else if let Some(r) = text.strip_prefix("http://") { (false, r) } else { return Err(bad) };
        if rest.contains(['?', '#', '@', '\\']) { return Err(bad); }
        let (authority, path) = rest.split_once('/').map_or((rest, String::new()), |(a, p)| (a, format!("/{p}")));
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, crate::rules::port(p).ok_or(bad)?),
            None => (authority, if tls { 443 } else { 80 }),
        };
        if host.is_empty() { return Err(bad); }
        let host = match crate::rules::address(host) { Some(_) => String::from(host), None => crate::rules::name(host).ok_or(bad)? };
        decoded(&path).ok_or("invalid percent-encoded target path")?;
        Ok(Target { tls, host, port, path, strip, spelling: String::from(value) })
    }
}

/// A route chosen: where the request goes, the prefix stripped, and its pool member (for the health record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route { pub target: Target, pub path_and_query: String, pub strip_prefix: String, pub member: Option<String>, pub rule: String }

#[derive(Debug)]
struct Rule { key: String, host: String, port: Option<u16>, path: Vec<u8>, target: Target }

#[derive(Debug)]
struct Member { weight: u64, key: String, target: Target }

#[derive(Debug)]
struct Pool { front: String, primary: Vec<Member>, backup: Vec<Member>, cursor: u64 }

/// A pool as the configuration gives it: its members and weights, flat (primary only) or in two tiers.
pub struct PoolSpec<'a> { pub front: &'a str, pub primary: Vec<(&'a str, i128)>, pub backup: Option<Vec<(&'a str, i128)>> }

#[derive(Debug, Default)]
pub struct Router { urls: Vec<(String, Target)>, qualified: Vec<Rule>, plain: Vec<Rule>, pools: Vec<Pool> }

fn annotation(key: &str) -> bool { key.starts_with("comment") || key.ends_with("-OFF") }

fn port_text(text: &str) -> Result<u16, &'static str> {
    if !text.bytes().all(|b| b.is_ascii_digit()) { return Err("rule port must be numeric"); }
    text.parse::<u16>().ok().filter(|n| *n > 0).ok_or("rule port must be in 1..=65535")
}

// A rule key: `host/path`, `:PORT/path`, `host:PORT/path`, optionally `http(s)://` with an explicit port, or "".
fn rule_key(key: &str) -> Result<(String, Option<u16>, String), &'static str> {
    let (scheme, rest) = key.strip_prefix("http://").map(|r| (true, r)).or_else(|| key.strip_prefix("https://").map(|r| (true, r))).unwrap_or((false, key));
    if rest.contains(['?', '#', '@']) || rest.contains("://") { return Err("unsupported literal rule key"); }
    let (authority, path) = rest.split_once('/').map_or((rest, String::new()), |(a, p)| (a, format!("/{p}")));
    if authority.is_empty() {
        if scheme { return Err("schemed rule keys require an explicit host:port or :port"); }
        return Ok((String::new(), None, path));
    }
    if let Some(port) = authority.strip_prefix(':') { return Ok((String::new(), Some(port_text(port)?), path)); }
    let (host, port) = match authority.rsplit_once(':') { Some((h, p)) => (h, Some(port_text(p)?)), None => (authority, None) };
    if scheme && port.is_none() { return Err("schemed rule keys require an explicit port"); }
    if host.is_empty() { return Err("invalid rule authority"); }
    Ok((host.trim().trim_end_matches('.').to_ascii_lowercase(), port, path))
}

/// A path with its percent escapes decoded; None for a broken escape.
pub fn decoded(raw: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let pair = core::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            i += 3;
        } else { out.push(bytes[i]); i += 1; }
    }
    Some(out)
}

// The raw path after `decoded_len` decoded bytes.
fn strip_decoded(raw: &str, decoded_len: usize) -> Option<&str> {
    let mut index = 0;
    for _ in 0..decoded_len {
        if index >= raw.len() { return None; }
        index += if raw.as_bytes()[index] == b'%' { 3 } else { 1 };
    }
    raw.get(index..)
}

impl Router {
    /// The table from the configuration's `rules`, `rulesURL` and `balancer-weight`, notes left out.
    pub fn new(rules: &[(&str, &str)], urls: &[(&str, &str)], pools: Vec<PoolSpec>) -> Result<Router, String> {
        let mut router = Router::default();
        for (key, target) in urls.iter().filter(|(k, _)| !annotation(k)) {
            if !key.starts_with('/') || key.contains(['?', '#']) { return Err(format!("rulesURL key {key:?} must be an exact path beginning with /")); }
            router.urls.push((String::from(*key), Target::parse(target).map_err(String::from)?));
        }
        let mut seen: Vec<(String, Option<u16>, String)> = Vec::new();
        for (key, target) in rules.iter().filter(|(k, _)| !annotation(k)) {
            let (host, port, path) = rule_key(key).map_err(|e| format!("rules {key:?}: {e}"))?;
            if seen.contains(&(host.clone(), port, path.clone())) { return Err(format!("ambiguous rules share host/port/path: {key:?}")); }
            seen.push((host.clone(), port, path.clone()));
            let canonical = if port.is_none() { format!("{host}{path}") } else { String::from(*key) };
            let rule = Rule { key: canonical, host, port, path: path.into_bytes(), target: Target::parse(target).map_err(|e| format!("rules {key:?}: {e}"))? };
            if rule.port.is_some() { router.qualified.push(rule) } else { router.plain.push(rule) }
        }
        // Longest literal prefix wins; ties by key, never by the file's order.
        router.qualified.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then(a.key.cmp(&b.key)));
        router.plain.sort_by(|a, b| b.key.len().cmp(&a.key.len()).then(a.key.cmp(&b.key)));
        for spec in pools.into_iter().filter(|p| !annotation(p.front)) {
            Target::parse(spec.front).map_err(|e| format!("balancer-weight {:?}: {e}", spec.front))?;
            let mut total: u64 = 0;
            let mut members = |list: &[(&str, i128)]| -> Result<Vec<Member>, String> {
                let mut sorted: Vec<(&str, u64)> = Vec::new();
                for (url, weight) in list.iter().filter(|(u, _)| !annotation(u)) {
                    if *weight < 0 || *weight > i64::MAX as i128 { return Err(String::from("balancer weights must be nonnegative signed-64-bit integers")); }
                    if *weight != 0 { sorted.push((url, *weight as u64)); }
                }
                sorted.sort();
                let mut out = Vec::new();
                for (url, weight) in sorted {
                    total = total.checked_add(weight).filter(|n| *n <= i64::MAX as u64).ok_or("balancer total weight overflows signed 64-bit range")?;
                    out.push(Member { weight, key: String::from(url), target: Target::parse(url).map_err(String::from)? });
                }
                Ok(out)
            };
            let primary = members(&spec.primary)?;
            let backup = match &spec.backup { Some(b) => members(b)?, None => Vec::new() };
            if primary.is_empty() { return Err(String::from("balancer must have at least one positive primary weight")); }
            if backup.iter().any(|m| primary.iter().any(|p| p.key == m.key)) { return Err(String::from("balancer target cannot be in both primary and backup tiers")); }
            router.pools.push(Pool { front: String::from(spec.front), primary, backup, cursor: 0 });
        }
        Ok(router)
    }

    /// Every pool member's key, for the health record.
    pub fn members(&self) -> impl Iterator<Item = &str> { self.pools.iter().flat_map(|p| p.primary.iter().chain(&p.backup)).map(|m| m.key.as_str()) }

    /// Every pool member's key and target, for the active probes; a member in two pools once.
    pub fn targets(&self) -> Vec<(&str, &Target)> {
        let mut out: Vec<(&str, &Target)> = Vec::new();
        for m in self.pools.iter().flat_map(|p| p.primary.iter().chain(&p.backup)) {
            if !out.iter().any(|(k, _)| *k == m.key) { out.push((m.key.as_str(), &m.target)); }
        }
        out
    }

    /// The route for a request to `host` (its Host header, a port allowed) on local `port`, `target` its origin form
    /// (`/path?query`); `available` says whether a pool member is healthy. None: no rule names it.
    pub fn resolve(&mut self, host: &str, port: u16, target: &str, available: &dyn Fn(&str) -> bool) -> Result<Option<Route>, &'static str> {
        let (raw_path, query) = target.split_once('?').map_or((target, None), |(p, q)| (p, Some(q)));
        let decoded = decoded(raw_path).ok_or("invalid percent-encoded request path")?;
        let host = host.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(host, |(h, _)| h);
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let chosen: Option<(Target, Vec<u8>, String)> = if let Some((_, t)) = core::str::from_utf8(&decoded).ok().and_then(|p| self.urls.iter().find(|(k, _)| k == p)) {
            Some((t.clone(), decoded.clone(), String::from_utf8_lossy(&decoded).into_owned()))
        } else if let Some(r) = self.qualified.iter().find(|r| r.port == Some(port) && r.host == host && decoded.starts_with(&r.path))
            .or_else(|| self.qualified.iter().find(|r| r.port == Some(port) && r.host.is_empty() && decoded.starts_with(&r.path))) {
            Some((r.target.clone(), r.path.clone(), r.key.clone()))
        } else {
            let full = [host.as_bytes(), &decoded].concat();
            self.plain.iter().find(|r| full.starts_with(r.key.as_bytes())).map(|r| (r.target.clone(), r.path.clone(), r.key.clone()))
        };
        let Some((front, matched, rule)) = chosen else { return Ok(None) };
        // A pool is named by its front without the rule's `!`; the stripping is the rule's, the member only the host.
        let (target, member) = match self.pools.iter_mut().find(|p| p.front == front.spelling.trim_start_matches('!')) {
            Some(pool) => { let m = pool.choose(available); (Target { strip: front.strip, ..m.target.clone() }, Some(m.key.clone())) }
            None => (front, None),
        };
        let strip_prefix = if target.strip { String::from_utf8_lossy(&matched).into_owned() } else { String::new() };
        let rest = if target.strip && !matched.is_empty() { strip_decoded(raw_path, matched.len()).ok_or("prefix ends inside an encoded character")? } else { raw_path };
        let exact = target.strip && !matched.is_empty() && rest.is_empty();
        let base = if target.path.is_empty() { "/" } else { target.path.as_str() };
        let rest = if rest.is_empty() { "/" } else { rest };
        let joined = if exact && base != "/" && !base.ends_with('/') { String::from(base) }
            else if base.ends_with('/') && rest.starts_with('/') { format!("{base}{}", &rest[1..]) }
            else { format!("{base}{rest}") };
        let path_and_query = match query { Some(q) => format!("{joined}?{q}"), None => joined };
        Ok(Some(Route { target, path_and_query, strip_prefix, member, rule }))
    }
}

impl Pool {
    /// Healthy primary first, then healthy backup, then the whole union, so a pool fully down still gets a try.
    fn choose(&mut self, available: &dyn Fn(&str) -> bool) -> &Member {
        let (n, all) = (self.primary.len(), self.primary.len() + self.backup.len());
        let member = |i: usize| if i < n { &self.primary[i] } else { &self.backup[i - n] };
        let tiers: [Vec<usize>; 3] = [
            (0..n).filter(|&i| available(&member(i).key)).collect(),
            (n..all).filter(|&i| available(&member(i).key)).collect(),
            (0..all).collect(),
        ];
        // The cursor moves once a pick, as unred-rs's free-running cursor does, so one tier's cycle stays exact.
        let mut chosen = 0;
        for tier in &tiers {
            let total: u64 = tier.iter().map(|&i| member(i).weight).sum();
            if total == 0 { continue; }
            let mut slot = self.cursor % total;
            self.cursor = self.cursor.wrapping_add(1);
            chosen = *tier.iter().find(|&&i| { if slot < member(i).weight { return true; } slot -= member(i).weight; false }).expect("within the total");
            break;
        }
        if chosen < n { &self.primary[chosen] } else { &self.backup[chosen - n] }
    }
}
