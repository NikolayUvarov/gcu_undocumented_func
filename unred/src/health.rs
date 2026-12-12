//! Passive health of a pool's members (104000-PRX-0002), `unred-rs`'s `balancerHealth.passive` (docs/balancer.md):
//! `maxFails` attempts in a row that got no response head (a refused or timed-out connection, a failed TLS handshake,
//! a close before the status) put a member down for `failTimeoutMs`; a response of any status, 5xx too, is a success
//! and clears its count. Without the section nothing is filtered. `active` probes are not ported yet.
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

#[derive(Debug)]
struct Entry { key: String, fails: u32, down_until: u64 }

/// The members' records.
#[derive(Debug, Default)]
pub struct Registry { policy: Option<Passive>, entries: Vec<Entry> }

impl Registry {
    pub fn new(policy: Option<Passive>) -> Registry { Registry { policy, entries: Vec::new() } }

    fn entry(&mut self, key: &str) -> &mut Entry {
        let i = match self.entries.iter().position(|e| e.key == key) {
            Some(i) => i,
            None => { self.entries.push(Entry { key: String::from(key), fails: 0, down_until: 0 }); self.entries.len() - 1 }
        };
        &mut self.entries[i]
    }

    /// Whether `key` may be chosen at `now_ms`: always without the section, else unless it is down.
    pub fn available(&self, key: &str, now_ms: u64) -> bool {
        self.policy.is_none() || self.entries.iter().find(|e| e.key == key).is_none_or(|e| now_ms >= e.down_until)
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
