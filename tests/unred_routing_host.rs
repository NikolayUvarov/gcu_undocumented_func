//! Host tests of the reverse proxy's route table (104000-PRX-0002), ported from `unred-rs`'s `routing.rs` tests.
#![allow(dead_code)]
extern crate alloc;
#[path = "../unred/src/rules.rs"] mod rules;
#[path = "../unred/src/routing.rs"] mod routing;
use routing::{PoolSpec, Router};

fn dest(r: &mut Router, host: &str, port: u16, target: &str, available: &dyn Fn(&str) -> bool) -> Option<String> {
    r.resolve(host, port, target, available).unwrap().map(|r| {
        let scheme = if r.target.tls { "https" } else { "http" };
        let default = if r.target.tls { 443 } else { 80 };
        let port = if r.target.port == default { String::new() } else { format!(":{}", r.target.port) };
        format!("{scheme}://{}{port}{}", r.target.host, r.path_and_query)
    })
}
fn all(_: &str) -> bool { true }

#[test]
fn exact_urls_port_hosts_longest_prefix_and_fallback() {
    let mut r = Router::new(&[("host.test/app", "http://plain"), ("host.test/app/long", "http://long"), ("https://host.test:19443/app", "http://port"),
                              ("http://:19080/any", "http://any"), ("", "http://fallback")], &[("/app/exact", "http://exact")], vec![]).unwrap();
    assert_eq!(dest(&mut r, "host.test:9", 19443, "/app/exact?x=1", &all).unwrap(), "http://exact/app/exact?x=1");
    assert_eq!(dest(&mut r, "host.test", 19443, "/app/long/x", &all).unwrap(), "http://port/app/long/x");
    assert_eq!(dest(&mut r, "host.test", 19080, "/app/long/x", &all).unwrap(), "http://long/app/long/x");
    assert_eq!(dest(&mut r, "other", 19080, "/any/x", &all).unwrap(), "http://any/any/x");
    assert_eq!(dest(&mut r, "other", 19443, "/other", &all).unwrap(), "http://fallback/other");
    assert_eq!(dest(&mut r, "HOST.TEST.", 19080, "/app/z", &all).unwrap(), "http://plain/app/z", "the host canonical");
}

#[test]
fn strip_exact_target_and_encoded_paths_keep_query_bytes() {
    let mut r = Router::new(&[("host/app", "!http://upstream/base"), ("host/a/b", "!https://upstream/encoded/")], &[], vec![]).unwrap();
    assert_eq!(dest(&mut r, "host", 19080, "/app?q=a%2Bb&x=1;2", &all).unwrap(), "http://upstream/base?q=a%2Bb&x=1;2");
    assert_eq!(dest(&mut r, "host", 19080, "/app/x%2Fy?", &all).unwrap(), "http://upstream/base/x%2Fy?");
    assert_eq!(dest(&mut r, "host", 19080, "/a%2Fb/c%2Fd?x=%25", &all).unwrap(), "https://upstream/encoded/c%2Fd?x=%25");
    assert_eq!(r.resolve("host", 19080, "/app/x", &all).unwrap().unwrap().strip_prefix, "/app");
    assert!(dest(&mut r, "missing", 19080, "/", &all).is_none());
}

#[test]
fn weighted_cycles_disable_zero_and_reject_invalid_tiers() {
    let pool = |p: Vec<(&'static str, i128)>, b: Option<Vec<(&'static str, i128)>>| vec![PoolSpec { front: "http://front", primary: p, backup: b }];
    let mut r = Router::new(&[("", "http://front")], &[], pool(vec![("http://a", 3), ("http://b", 1), ("http://disabled", 0)], None)).unwrap();
    let outputs: Vec<String> = (0..8).map(|_| dest(&mut r, "h", 19080, "/", &all).unwrap()).collect();
    assert_eq!(outputs.iter().filter(|s| s.starts_with("http://a/")).count(), 6);
    assert_eq!(outputs.iter().filter(|s| s.starts_with("http://b/")).count(), 2);
    assert_eq!(&outputs[..4], &outputs[4..]);
    for (p, b) in [(vec![("http://a", 0)], None), (vec![("http://a", -1)], None), (vec![("http://a", i64::MAX as i128), ("http://b", 1)], None),
                   (vec![("http://a", 1)], Some(vec![("http://b", i64::MAX as i128)])), (vec![("http://a", 1)], Some(vec![("http://a", 1)])),
                   (vec![("http://a", 0)], Some(vec![("http://b", 1)]))] {
        assert!(Router::new(&[], &[], pool(p, b)).is_err());
    }
    assert!(Router::new(&[], &[], pool(vec![("https://a", 1)], Some(vec![]))).is_ok());
}

#[test]
fn tiers_fail_over_to_healthy_backup_and_fall_back_to_the_union() {
    let mut r = Router::new(&[("", "http://front")], &[], vec![PoolSpec { front: "http://front", primary: vec![("http://a", 1), ("http://b", 1)], backup: Some(vec![("http://c", 1)]) }]).unwrap();
    let mut members: Vec<&str> = r.members().collect();
    members.sort();
    assert_eq!(members, ["http://a", "http://b", "http://c"]);
    let healthy: Vec<String> = (0..4).map(|_| dest(&mut r, "h", 19080, "/x", &all).unwrap()).collect();
    assert_eq!(healthy, ["http://a/x", "http://b/x", "http://a/x", "http://b/x"], "backup never used while a primary is healthy");
    let pick = |r: &mut Router, down: &[&str]| { let d: Vec<String> = down.iter().map(|s| s.to_string()).collect(); let route = r.resolve("h", 19080, "/x", &|k| !d.iter().any(|x| x == k)).unwrap().unwrap(); route.member.unwrap() };
    assert_eq!(pick(&mut r, &["http://a"]), "http://b");
    assert_eq!(pick(&mut r, &["http://a", "http://b"]), "http://c");
    let union: Vec<String> = (0..3).map(|_| pick(&mut r, &["http://a", "http://b", "http://c"])).collect();
    assert!(union.contains(&"http://a".to_string()) && union.contains(&"http://c".to_string()));
    let mut plain = Router::new(&[("", "http://single")], &[], vec![]).unwrap();
    assert!(plain.resolve("h", 19080, "/", &all).unwrap().unwrap().member.is_none(), "a route outside a pool has no health key");
}

#[test]
fn keys_and_targets_refused() {
    for (k, t) in [("host/a", "ftp://x"), ("host/a", "http://u@x"), ("host/a", "http://x?q"), ("host/a", "file://x"), ("http://host/a", "http://x"),
                   ("host:0/a", "http://x"), ("host?x", "http://x"), ("host/a", "http://x:0")] {
        assert!(Router::new(&[(k, t)], &[], vec![]).is_err(), "{k} -> {t}");
    }
    assert!(Router::new(&[("a/x", "http://x"), ("A./x", "http://y")], &[], vec![]).is_err(), "the same host and path twice");
    assert!(Router::new(&[], &[("app", "http://x")], vec![]).is_err(), "rulesURL needs a leading /");
    assert!(Router::new(&[("comment", "anything"), ("x-OFF", "nothing")], &[], vec![]).is_ok(), "notes");
}
