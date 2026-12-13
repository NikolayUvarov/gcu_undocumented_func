//! Host tests of the pools' passive health (104000-PRX-0002), as unred-rs's docs/balancer.md states it.
#![allow(dead_code)]
extern crate alloc;
#[path = "../unred/src/health.rs"] mod health;
use health::{Active, Passive, Registry};

#[test]
fn max_fails_in_a_row_put_a_member_down_for_the_timeout() {
    let mut r = Registry::new(Some(Passive::new(2, 1000).unwrap()), false);
    assert!(r.available("http://a", 0));
    assert!(!r.failure("http://a", 10));
    assert!(r.available("http://a", 10), "one failure of two");
    assert!(r.failure("http://a", 20), "the second puts it down");
    assert!(!r.available("http://a", 500) && !r.available("http://a", 1019));
    assert!(r.available("http://a", 1020), "back after failTimeoutMs");
    r.failure("http://a", 1100);
    r.success("http://a");
    assert!(!r.failure("http://a", 1200), "a success clears the count");
    r.failure("http://b", 0); r.failure("http://b", 0);
    r.success("http://b");
    assert!(r.available("http://b", 1), "a success clears the mark");
}

#[test]
fn defaults_bounds_and_no_section() {
    assert_eq!(Passive::new(0, 0).unwrap(), Passive { max_fails: 3, fail_timeout_ms: 30_000 });
    assert!(Passive::new(1, 86_400_001).is_err());
    let mut none = Registry::new(None, false);
    for t in 0..10 { none.failure("http://a", t); }
    assert!(none.available("http://a", 10), "without balancerHealth nothing is filtered");
}

#[test]
fn active_settings_as_unred_rs_takes_them() {
    let a = Active::new("", 0, 0, &[], b"").unwrap();
    assert_eq!((a.path.as_str(), a.interval_ms, a.timeout_ms, a.expect_status.clone()), ("/health", 5000, 2000, vec![200, 204]));
    let a = Active::new("/ready", 750, 300, &[200, 200, 503], b"ok").unwrap();
    assert_eq!((a.interval_ms, a.timeout_ms, a.expect_status.clone()), (750, 300, vec![200, 503]));
    assert_eq!(a.target("/base/"), "/base/ready");
    assert_eq!(a.target(""), "/ready");
    for (path, why) in [("ready", "path must be an absolute path without query"), ("/r?x=1", "path must be an absolute path without query"), ("/r#f", "path must be an absolute path without query")] {
        assert_eq!(Active::new(path, 0, 0, &[], b""), Err(why));
    }
    assert_eq!(Active::new("/", 86_400_001, 0, &[], b""), Err("intervalMs must not exceed 86400000"));
    assert_eq!(Active::new("/", 0, 86_400_001, &[], b""), Err("timeoutMs must not exceed 86400000"));
    assert_eq!(Active::new("/", 0, 0, &[99], b""), Err("expectStatus entries must be HTTP status codes"));
    assert_eq!(Active::new("/", 0, 0, &[], &[b'x'; 4097]), Err("expectBody exceeds 4096 bytes"));
}

#[test]
fn the_body_is_searched_in_its_first_bytes_only() {
    let a = Active::new("/", 0, 0, &[], b"ok").unwrap();
    assert!(a.healthy(200, b"all ok") && a.healthy(204, b"ok"));
    assert!(!a.healthy(500, b"ok"), "a status not expected");
    assert!(!a.healthy(200, b"not here"));
    let far = [vec![b'.'; 257], b"ok".to_vec()].concat();
    assert!(!a.healthy(200, &far), "past len + 256 bytes");
    assert!(a.healthy(200, &far[1..]), "within them");
    assert!(Active::new("/", 0, 0, &[], b"").unwrap().healthy(200, b""), "no expectBody: the status alone");
}

#[test]
fn a_probe_verdict_is_independent_of_the_passive_one() {
    // Without passive: a failed probe keeps the member out until a probe passes; requests' successes do not let it back.
    let mut r = Registry::new(None, true);
    assert!(!r.probed("http://a", true, 0), "healthy from the start: no change to log");
    assert!(r.probed("http://a", false, 10), "down: a change");
    assert!(!r.available("http://a", 20));
    r.success("http://a");
    assert!(!r.available("http://a", 30), "only a passed probe lets it back");
    assert!(!r.probed("http://a", false, 40), "still down: no change");
    assert!(r.probed("http://a", true, 50));
    assert!(r.available("http://a", 50));
    // With passive too: a failed probe counts as a failure.
    let mut r = Registry::new(Some(Passive::new(2, 1000).unwrap()), true);
    r.failure("http://b", 0);
    r.probed("http://b", false, 10);
    r.probed("http://b", true, 20);
    assert!(r.available("http://b", 20), "a passed probe is a success: it clears the passive mark too (note_success)");
    r.failure("http://b", 30);
    r.probed("http://b", false, 40);
    r.probed("http://b", false, 50);
    assert!(r.probed("http://b", true, 60) && r.available("http://b", 60));
    // Probes off: their marks are not looked at.
    let mut r = Registry::new(None, false);
    r.probed("http://c", false, 0);
    assert!(r.available("http://c", 0));
}

#[test]
fn a_new_configuration_keeps_the_members_it_keeps() {
    let mut r = Registry::new(None, true);
    r.probed("http://a", false, 0);
    r.probed("http://b", false, 0);
    r.renew(None, true, ["http://a"].into_iter());
    assert!(!r.available("http://a", 1), "kept: still down");
    assert!(r.available("http://b", 1), "forgotten");
    r.renew(None, false, ["http://a"].into_iter());
    assert!(r.available("http://a", 1), "probes off");
}
