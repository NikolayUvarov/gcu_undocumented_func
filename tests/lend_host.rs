// lend's parts that need no system (205-APP-0195): its roles, the pages' counter and pattern, and the READ call's word.
extern crate alloc;
#[path = "../lend/src/lease.rs"]
mod lease;

use lease::*;

#[test]
fn the_roles_and_their_bounds() {
    assert!(USAGE.starts_with("lend — ") && USAGE.contains("Usage: lend [--hold SECONDS]"), "{}", USAGE);
    assert_eq!(role(""), Ok(Role::Owner { hold_s: DEFAULT_HOLD_S }));
    assert_eq!(role(" --borrow "), Ok(Role::Borrower));
    assert_eq!(role("--hold 1"), Ok(Role::Owner { hold_s: 1 }));
    assert_eq!(role("--hold 600"), Ok(Role::Owner { hold_s: 600 }));
    for wrong in ["--hold", "--hold 0", "--hold 601", "--hold x", "--hold 5 6", "--borrow x", "-b", "5"] {
        assert!(role(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn the_pages_counter_and_pattern() {
    let mut pages = vec![0u8; BYTES];
    assert!(zeros(&pages) && !pattern_ok(&pages));
    assert_eq!(reads(&pages), "ZEROS");
    fill(&mut pages, 1);
    assert_eq!(counter(&pages), 1);
    assert!(pattern_ok(&pages) && !zeros(&pages));
    assert_eq!(reads(&pages), "THE OWNER'S BYTES");
    // The counter changes alone; the pattern stays.
    set_counter(&mut pages, 0x1_0000_0002);
    assert_eq!(counter(&pages), 0x1_0000_0002);
    assert!(pattern_ok(&pages));
    // One byte of the pattern changed is seen, whichever page it is on.
    for at in [COUNTER, 4095, 4096, BYTES - 1] {
        let mut changed = pages.clone();
        changed[at] ^= 1;
        assert!(!pattern_ok(&changed), "{}", at);
        assert_eq!(reads(&changed), "OTHER BYTES");
    }
    // The pattern differs from page to page, so a page mapped twice in place of another is seen too.
    assert_ne!(&pages[COUNTER..4096], &pages[4096 + COUNTER..8192]);
    let mut shifted = pages.clone();
    shifted.copy_within(0..4096, 4096);
    assert!(!pattern_ok(&shifted));
}

#[test]
fn the_read_calls_word() {
    assert_eq!(reported(report(1, true)), (1, true));
    assert_eq!(reported(report(2, false)), (2, false));
    assert_eq!(reported(report(u32::MAX as u64, true)), (u32::MAX as u64, true));
    assert_eq!(report(0, false), 0);
}

#[test]
fn the_messages_are_distinct() {
    let codes = [ASK, READ, SAW, HOLDING, ALIVE, LENT, WRITTEN, TAKEN, HELD, HERE];
    for (i, a) in codes.iter().enumerate() {
        assert_ne!(*a, 0, "0 answers a call the owner does not know");
        assert!(codes[i + 1..].iter().all(|b| b != a), "{} twice", a);
    }
    // The borrower outlives its owner long enough for a check to read its log, and waits longer than the owner holds.
    assert!(LINGER_S >= 30 && MAX_HOLD_S >= DEFAULT_HOLD_S);
}
