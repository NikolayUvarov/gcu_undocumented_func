//! Host tests of the Effector services' `state=` word on a live boot (205-EFF-0042, with 205-KRN-0353).
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/effector/state.rs"] mod state;
use state::{state_word, LIVE_GATEWAY_DIR, LIVE_SESSION_DIR};

#[test]
fn only_the_live_boots_own_directory_is_taken() {
    assert_eq!(state_word("state=ram:system/effector", LIVE_SESSION_DIR), Some(Ok("ram:system/effector")));
    assert_eq!(state_word("state=ram:system/effector_gw", LIVE_GATEWAY_DIR), Some(Ok("ram:system/effector_gw")));
    // Another service's directory, the disk's, or anything else is refused by name; other words are not this one's.
    for other in ["state=ram:system/effector_gw", "state=system/effector", "state=ram:", "state=ram:system/effector/..", "state="] {
        assert_eq!(state_word(other, LIVE_SESSION_DIR), Some(Err(other)), "{other}");
    }
    assert_eq!(state_word("--service", LIVE_SESSION_DIR), None);
    assert_eq!(state_word("files=ram:link", LIVE_SESSION_DIR), None);
    assert_eq!((LIVE_SESSION_DIR, LIVE_GATEWAY_DIR), ("ram:system/effector", "ram:system/effector_gw"), "as init names them");
}
