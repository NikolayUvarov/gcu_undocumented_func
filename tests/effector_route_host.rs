// POCO connection reuse at HTTP request boundaries (100005-MOB-0088).
#[path = "../effector/src/route.rs"] mod route;
use route::*;

#[test]
fn only_an_arm_phone_with_both_transports_and_no_scan_bench() {
    for usb in [None, Some("1"), Some("0"), Some("true")] {
        for station in [None, Some("1"), Some("0"), Some("true")] {
            for bench in [None, Some(""), Some("sd-power8")] {
                for arm in [false, true] {
                    assert_eq!(enabled(arm, usb, station, bench),
                        (arm, usb, station, bench) == (true, Some("1"), Some("1"), None));
                }
            }
        }
    }
}

#[test]
fn final_heartbeat_never_waits_for_a_route_query() {
    assert!(!sample(true, true));
    assert!(!sample(false, true));
    assert!(!sample(false, false));
    assert!(sample(true, false));
}

#[test]
fn unusable_or_ambiguous_defaults_do_not_retire_the_healthy_link() {
    for rows in [vec![], vec![(0, false)], vec![(0, true), (2, true)], vec![(0, true), (2, false)]] {
        let observed = selected(rows.into_iter());
        assert_eq!(observed, None);
        assert!(!renew(Some(2), observed));
    }
    assert_eq!(selected([(2, true)].into_iter()), Some(2));
    assert!(!renew(None, None));
}

#[test]
fn once_in_each_direction_and_once_after_an_unknown_open() {
    let mut opened = None;
    let mut changed = Vec::new();
    for (i, card) in [Some(0), None, Some(0), Some(2), Some(2), None, Some(0), Some(0)].into_iter().enumerate() {
        if renew(opened, card) { changed.push(i); opened = card; }
    }
    assert_eq!(changed, [0, 3, 6]);
}
