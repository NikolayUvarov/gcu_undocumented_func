//! When a scope ends (000-KRN-0488): with the task that uses it; one that nobody took up after UNUSED_MS. A program is read
//! between the making of its scope and its first call, and a slow disk or a loaded machine takes minutes for that. Where a
//! new scope finds no room, the oldest that nobody took up for SPARE_MS makes it.

pub const UNUSED_MS: u64 = 600_000;
pub const SPARE_MS: u64 = 60_000;

/// Whether a scope made at `made_ms` for `user` (None: nobody took it up yet) is over.
pub fn over(user: Option<u64>, made_ms: u64, now: u64, alive: impl Fn(u64) -> bool) -> bool {
    match user { Some(pid) => !alive(pid), None => now.saturating_sub(made_ms) > UNUSED_MS }
}

/// The scope that makes room for a new one, of `scopes`' places, users and times; None when every one is in use or new.
pub fn spare(scopes: impl Iterator<Item = (usize, Option<u64>, u64)>, now: u64) -> Option<usize> {
    scopes.filter(|&(_, user, made_ms)| user.is_none() && now.saturating_sub(made_ms) > SPARE_MS).min_by_key(|&(_, _, made_ms)| made_ms).map(|(index, ..)| index)
}
