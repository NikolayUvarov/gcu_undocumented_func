//! Host tests of the pools' passive health (104000-PRX-0002), as unred-rs's docs/balancer.md states it.
#![allow(dead_code)]
extern crate alloc;
#[path = "../unred/src/health.rs"] mod health;
use health::{Passive, Registry};

#[test]
fn max_fails_in_a_row_put_a_member_down_for_the_timeout() {
    let mut r = Registry::new(Some(Passive::new(2, 1000).unwrap()));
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
    let mut none = Registry::new(None);
    for t in 0..10 { none.failure("http://a", t); }
    assert!(none.available("http://a", 10), "without balancerHealth nothing is filtered");
}
