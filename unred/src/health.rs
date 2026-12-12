//! Passive health of a pool's members (104000-PRX-0002), `unred-rs`'s `balancerHealth.passive` (docs/balancer.md):
//! `maxFails` attempts in a row that got no response head (a refused or timed-out connection, a failed TLS handshake,
//! a close before the status) put a member down for `failTimeoutMs`; a response of any status, 5xx too, is a success
//! and clears its count. Without the section nothing is filtered.
//! `active` (enabled: true): a `GET` of each member's base plus `path` every `intervalMs`, healthy when its status is
//! one of `expectStatus` and `expectBody` is in the body's first `len + 256` bytes. Its verdict is independent of the
//! passive one: a failed probe keeps the member out even without `passive`, and only a passed probe lets it back.
use alloc::string::String;
use alloc::vec::Vec;

/// `maxFails` (0 is 3) and `failTimeoutMs` (0 is 30000, at most 86400000), as `unred-rs` takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passive { pub max_fails: u32, pub fail_timeout_ms: u64 }

impl Passive {
    pub fn new(max_fails: u64, fail_timeout_ms: u64) -> Result<Passive, &'static str> {
        if max_fails > 1_000_000 { return Err("maxFails must be at most 1000000"); }
        if fail_timeout_ms > 86_400_000 { return Err("failTimeoutMs must be at most 86400000"); }
        Ok(Passive { max_fails: if max_fails == 0 { 3 } else { max_fails as u32 }, fail_timeout_ms: if fail_timeout_ms == 0 { 30_000 } else { fail_timeout_ms } })
    }
}

/// `balancerHealth.active` as `unred-rs` takes it: `path` (empty is /health; absolute, no query), `intervalMs` (0 is
/// 5000) and `timeoutMs` (0 is 2000), each at most 86400000, `expectStatus` (none is 200 and 204), `expectBody` (at
/// most 4096 bytes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active { pub path: String, pub interval_ms: u64, pub timeout_ms: u64, pub expect_status: Vec<u16>, pub expect_body: Vec<u8> }

pub const EXPECT_BODY_MAX: usize = 4096;
/// Bytes of the body read past `expectBody`'s length (unred-rs's PROBE_PREFIX_SLACK).
pub const PREFIX_SLACK: usize = 256;

impl Active {
    pub fn new(path: &str, interval_ms: u64, timeout_ms: u64, statuses: &[u64], body: &[u8]) -> Result<Active, &'static str> {
        let path = if path.is_empty() { "/health" } else { path };
        if !path.starts_with('/') || path.contains(['?', '#']) || !path.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("path must be an absolute path without query");
        }
        if interval_ms > 86_400_000 { return Err("intervalMs must not exceed 86400000"); }
        if timeout_ms > 86_400_000 { return Err("timeoutMs must not exceed 86400000"); }
        let mut expect_status: Vec<u16> = Vec::new();
        for &code in statuses {
            if !(100..=999).contains(&code) { return Err("expectStatus entries must be HTTP status codes"); }
            if !expect_status.contains(&(code as u16)) { expect_status.push(code as u16); }
        }
        if expect_status.is_empty() { expect_status = alloc::vec![200, 204]; }
        if body.len() > EXPECT_BODY_MAX { return Err("expectBody exceeds 4096 bytes"); }
        Ok(Active { path: String::from(path), interval_ms: if interval_ms == 0 { 5000 } else { interval_ms },
                    timeout_ms: if timeout_ms == 0 { 2000 } else { timeout_ms }, expect_status, expect_body: body.to_vec() })
    }

    /// The probe's request target: the member's base path, its trailing slashes trimmed, then `path`.
    pub fn target(&self, base_path: &str) -> String { alloc::format!("{}{}", base_path.trim_end_matches('/'), self.path) }

    /// The verdict on a response: its status, and the body's first bytes (at most `expectBody`'s length + 256).
    pub fn healthy(&self, status: u16, body: &[u8]) -> bool {
        let prefix = &body[..body.len().min(self.expect_body.len() + PREFIX_SLACK)];
        self.expect_status.contains(&status) && (self.expect_body.is_empty() || prefix.windows(self.expect_body.len()).any(|w| w == &self.expect_body[..]))
    }
}

#[derive(Debug)]
struct Entry { key: String, fails: u32, down_until: u64, probe_down: bool }

/// The members' records.
#[derive(Debug, Default)]
pub struct Registry { policy: Option<Passive>, active: bool, entries: Vec<Entry> }

impl Registry {
    /// `policy`: the passive part; `active`: whether probes run.
    pub fn new(policy: Option<Passive>, active: bool) -> Registry { Registry { policy, active, entries: Vec::new() } }

    /// A new configuration's policy; the records of the members it keeps stay, the others are forgotten (unred-rs).
    pub fn renew<'a>(&mut self, policy: Option<Passive>, active: bool, members: impl Iterator<Item = &'a str>) {
        let keep: Vec<&str> = members.collect();
        self.entries.retain(|e| keep.contains(&e.key.as_str()));
        (self.policy, self.active) = (policy, active);
    }

    fn entry(&mut self, key: &str) -> &mut Entry {
        let i = match self.entries.iter().position(|e| e.key == key) {
            Some(i) => i,
            None => { self.entries.push(Entry { key: String::from(key), fails: 0, down_until: 0, probe_down: false }); self.entries.len() - 1 }
        };
        &mut self.entries[i]
    }

    /// Whether `key` may be chosen at `now_ms`: always without the section, else unless its last probe failed or
    /// the passive count put it down.
    pub fn available(&self, key: &str, now_ms: u64) -> bool {
        let Some(e) = self.entries.iter().find(|e| e.key == key) else { return true };
        !(self.active && e.probe_down) && (self.policy.is_none() || now_ms >= e.down_until)
    }

    /// A probe's verdict; whether it changed the member's probe mark (for the log). A passed one also counts as a
    /// success, a failed one as a failure, as unred-rs's note_probe does.
    pub fn probed(&mut self, key: &str, healthy: bool, now_ms: u64) -> bool {
        let e = self.entry(key);
        let changed = e.probe_down == healthy;
        e.probe_down = !healthy;
        if healthy { self.success(key); } else { self.failure(key, now_ms); }
        changed
    }

    /// An attempt that got no response head; whether it put the member down now.
    pub fn failure(&mut self, key: &str, now_ms: u64) -> bool {
        let Some(policy) = self.policy else { return false };
        let e = self.entry(key);
        e.fails = e.fails.saturating_add(1);
        if e.fails >= policy.max_fails && now_ms >= e.down_until { e.down_until = now_ms + policy.fail_timeout_ms; e.fails = 0; return true; }
        false
    }

    /// A response head: the count and the mark cleared.
    pub fn success(&mut self, key: &str) {
        if self.policy.is_none() { return; }
        let e = self.entry(key);
        e.fails = 0;
        e.down_until = 0;
    }
}
