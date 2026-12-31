//! Host tests of when vfs_server ends a scope (vfs_server/src/unused.rs, 000-KRN-0488): a program that is read for minutes
//! still finds the scope made for it, and scopes that nobody took up never keep a new one out.
#[path = "../vfs_server/src/unused.rs"]
mod unused;
use unused::{over, spare, SPARE_MS, UNUSED_MS};

const T0: u64 = 5_000;
fn lives(pid: u64) -> bool { pid == 7 }

#[test]
fn a_scope_waits_for_a_program_that_is_read_for_minutes() {
    for ms in [0, 60_001, 88_000, UNUSED_MS] { assert!(!over(None, T0, T0 + ms, lives)); }
    assert!(over(None, T0, T0 + UNUSED_MS + 1, lives));
}

#[test]
fn a_scope_in_use_lasts_as_long_as_its_task() {
    assert!(!over(Some(7), T0, T0 + 100 * UNUSED_MS, lives));
    assert!(over(Some(8), T0, T0, lives));
}

#[test]
fn the_oldest_that_nobody_took_up_for_a_minute_makes_room() {
    let now = T0 + 3 * SPARE_MS;
    let scopes = [(0, Some(7), T0), (1, None, T0 + 2000), (2, None, T0 + 1000), (3, None, now)];
    assert_eq!(spare(scopes.into_iter(), now), Some(2));
}

#[test]
fn a_scope_in_use_or_just_made_never_makes_room() {
    let now = T0 + SPARE_MS;
    assert_eq!(spare([(0, Some(7), 0), (1, None, T0), (2, None, now)].into_iter(), now), None);
    assert_eq!(spare([(1, None, T0)].into_iter(), now + 1), Some(1));
}
