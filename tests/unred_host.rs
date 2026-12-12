//! Host tests of the forward proxy's rules, request heads and configuration (104000-PRX-0001).
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/json.rs"] mod json;
#[path = "../unred/src/rules.rs"] mod rules;
#[path = "../unred/src/head.rs"] mod head;
#[path = "../unred/src/health.rs"] mod health;
#[path = "../unred/src/routing.rs"] mod routing;
#[path = "../unred/src/config.rs"] mod config;
use head::{parse, Asked};
use rules::{Pattern, Rules, Verdict};

fn rules(allow: &[&str], deny: &[&str]) -> Rules {
    Rules { allow: allow.iter().map(|p| Pattern::parse(p).unwrap()).collect(), deny: deny.iter().map(|p| Pattern::parse(p).unwrap()).collect() }
}

#[test]
fn patterns_name_hosts_below_and_ports() {
    let r = rules(&["example.com:443", "*.example.org", "10.0.0.5:80"], &["bad.example.org"]);
    assert_eq!(r.decide("example.com", 443), Verdict::Allowed);
    assert_eq!(r.decide("example.com", 80), Verdict::NotAllowed, "the port is the pattern's");
    assert_eq!(r.decide("a.example.org", 8443), Verdict::Allowed);
    assert_eq!(r.decide("x.y.example.org", 443), Verdict::Allowed);
    assert_eq!(r.decide("example.org", 443), Verdict::NotAllowed, "*.suffix is below the suffix only");
    assert_eq!(r.decide("badexample.org", 443), Verdict::NotAllowed, "a label's edge, not a string's");
    assert_eq!(r.decide("bad.example.org", 443), Verdict::Denied, "deny wins");
    assert_eq!(r.decide("10.0.0.5", 80), Verdict::Allowed);
    assert_eq!(Rules::default().decide("example.com", 443), Verdict::NotAllowed, "nothing without an allow");
    assert_eq!(rules(&["*:443"], &[]).decide("anything.test", 443), Verdict::Allowed);
    for bad in ["", "-a.test", "a..test", "a_b.test", "host:0", "host:65536", "host:x", "*."] {
        assert!(Pattern::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn a_private_address_only_when_a_pattern_names_it() {
    let r = rules(&["*.example.com", "192.168.1.9:8080"], &[]);
    assert!(r.admits(0x5DB8_D822, 443, true), "a public address");
    assert!(!r.admits(0x0A00_0001, 443, false), "a name that resolves inside is not followed");
    assert!(r.admits(0xC0A8_0109, 8080, false), "an address the rules name");
    assert!(!r.admits(0xC0A8_0109, 80, false), "on its own port only");
}

#[test]
fn connect_asks_a_tunnel() {
    assert_eq!(parse(b"CONNECT Example.COM:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n"),
               Ok(Asked::Tunnel { host: "example.com".into(), port: 443 }));
    assert_eq!(parse(b"CONNECT 10.0.0.5:22 HTTP/1.1\r\n\r\n"), Ok(Asked::Tunnel { host: "10.0.0.5".into(), port: 22 }));
    for bad in [&b"CONNECT example.com HTTP/1.1\r\n\r\n"[..], b"CONNECT user@example.com:443 HTTP/1.1\r\n\r\n",
                b"CONNECT [::1]:443 HTTP/1.1\r\n\r\n", b"CONNECT example.com:0 HTTP/1.1\r\n\r\n"] {
        assert_eq!(parse(bad).unwrap_err().status, 400, "{}", String::from_utf8_lossy(bad));
    }
}

#[test]
fn an_absolute_request_is_rewritten_for_its_host() {
    let asked = parse(b"GET http://Example.com:8080/a/b?q=1 HTTP/1.1\r\nHost: wrong\r\nUser-Agent: t\r\nProxy-Connection: keep-alive\r\n\
Proxy-Authorization: Basic x\r\nConnection: X-Secret, keep-alive\r\nX-Secret: s\r\nKeep-Alive: 5\r\nContent-Length: 0\r\n\r\n").unwrap();
    let Asked::Forward { host, port, head } = asked else { panic!() };
    assert_eq!((host.as_str(), port), ("example.com", 8080));
    assert_eq!(String::from_utf8(head).unwrap(),
               "GET /a/b?q=1 HTTP/1.1\r\nHost: example.com:8080\r\nUser-Agent: t\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let Ok(Asked::Forward { head, port, .. }) = parse(b"GET http://a.test HTTP/1.0\r\n\r\n") else { panic!() };
    assert_eq!((port, String::from_utf8(head).unwrap().as_str()), (80, "GET / HTTP/1.0\r\nHost: a.test\r\nConnection: close\r\n\r\n"));
    let Ok(Asked::Forward { head, .. }) = parse(b"GET http://a.test?x HTTP/1.1\r\n\r\n") else { panic!() };
    assert!(head.starts_with(b"GET /?x HTTP/1.1\r\n"));
}

#[test]
fn heads_refused_with_their_status() {
    let status = |h: &[u8]| parse(h).unwrap_err().status;
    assert_eq!(status(b"GET https://a.test/ HTTP/1.1\r\n\r\n"), 400, "https through CONNECT");
    assert_eq!(status(b"GET /local HTTP/1.1\r\nHost: a\r\n\r\n"), 400, "not a proxy request");
    assert_eq!(status(b"GET http://a.test/ HTTP/2.0\r\n\r\n"), 505);
    assert_eq!(status(b"GET http://a.test/ HTTP/1.1\r\nBad Name: x\r\n\r\n"), 400);
    assert_eq!(status(b"GET http://a.test/ HTTP/1.1\r\nX: \x01\r\n\r\n"), 400, "a control byte");
    assert_eq!(status(b"GET http://a.test/ HTTP/1.1\r\nX: \xc3\xa9\r\n\r\n"), 400, "not ASCII");
    assert_eq!(status(b"POST http://a.test/ HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\n"), 400, "two lengths");
    assert_eq!(status(b"POST http://a.test/ HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n"), 400, "a length and a coding");
    assert_eq!(status(b"GET http://a.test/#f HTTP/1.1\r\n\r\n"), 400);
    assert_eq!(status(b"GET  http://a.test/ HTTP/1.1\r\n\r\n"), 400, "two spaces");
    let many: Vec<u8> = [&b"GET http://a.test/ HTTP/1.1\r\n"[..], &b"X: y\r\n".repeat(65), b"\r\n"].concat();
    assert_eq!(status(&many), 431);
    assert_eq!(status(&vec![b'a'; head::HEAD_MAX + 1]), 431);
    assert_eq!(head::end(b"GET x HTTP/1.1\r\n\r\nbody"), Some(18));
    assert_eq!(head::end(b"GET x HTTP/1.1\r\n"), None);
}

#[test]
fn the_configuration_in_unred_rs_format() {
    let c = config::Config::parse(br#"{"comment":"the bench","forwardProxy":{"listen":"127.0.0.1:3128","allow":["*.example.com:443","updates.test"],
        "deny":["bad.example.com"],"connections":2,"idleSeconds":60,"note-OFF":[1,{"x":2}]},"cache-OFF":{"a":1}}"#).unwrap();
    let f = c.forward.unwrap();
    assert_eq!((f.port, f.connections, f.idle_s, f.rules.allow.len(), f.rules.deny.len()), (3128, 2, 60, 2, 1));
    assert_eq!(f.rules.decide("bad.example.com", 443), Verdict::Denied);
    assert_eq!(config::Config::parse(br#"{"forwardProxy":{"listen":":3128"}}"#).unwrap().forward.unwrap().connections, 3);
    let why = |t: &[u8]| { let e = config::Config::parse(t).unwrap_err(); (e.key, e.why) };
    let why = |t: &[u8]| { let (k, w) = why(t); (k, w.leak() as &str) };
    assert_eq!(why(br#"{"regExpRules":{}}"#), ("regExpRules".into(), "not ported to MIND Core yet"));
    assert_eq!(why(b"{}"), ("".into(), "no listener: forwardProxy or listen-proxy-http"));
    assert_eq!(why(br#"{"nonsense":1}"#), ("nonsense".into(), "an unknown key"));
    assert_eq!(why(br#"{"forwardProxy":{"listen":"a.test:3128"}}"#).1, "not :PORT or A.B.C.D:PORT");
    assert_eq!(why(br#"{"forwardProxy":{"listen":":3128","connections":4}}"#).1, "not 1 to 3");
    assert_eq!(why(br#"{"forwardProxy":{"listen":":3128","allow":["a b"]}}"#), ("allow: a b".into(), "not a host[:port] pattern"));
    assert_eq!(why(br#"{"forwardProxy":{"allow":[]}}"#), ("forwardProxy".into(), "has no listen"));
    assert_eq!(why(br#"{"forwardProxy":{"listen":":3128","extra":1}}"#).1, "an unknown key of forwardProxy");
    assert_eq!(why(b"[1]").1, "the file is not a JSON object");
    assert_eq!(why(b"{").1, "not JSON within the reader's bounds");
}

#[test]
fn the_reverse_proxys_keys_in_unred_rs_format() {
    let c = config::Config::parse(br#"{"listen-proxy-http":[":19080","127.0.0.1:19081"],"rules":{"host.test/app":"!http://pool","":"http://fallback","comment":"x"},
        "rulesURL":{"/exact":"http://exact"},"balancer-weight":{"http://pool":{"primary":{"http://a:7443":100,"http://b:7443":50},"backup":{"http://c:7443":100}},
        "comment-OFF":{"x":1}}}"#).unwrap();
    let mut r = c.reverse.unwrap();
    assert_eq!(r.ports, [19080, 19081]);
    let route = r.router.resolve("host.test", 19080, "/app/x", &|_| true).unwrap().unwrap();
    assert_eq!((route.target.host.as_str(), route.target.port, route.path_and_query.as_str()), ("a", 7443, "/x"));
    assert_eq!(r.router.resolve("other", 19080, "/exact", &|_| true).unwrap().unwrap().target.host, "exact");
    let flat = config::Config::parse(br#"{"listen-proxy-http":":19080","rules":{"":"http://front"},"balancer-weight":{"http://front":{"http://a":3,"http://b":1}}}"#).unwrap();
    assert!(flat.reverse.is_some() && flat.forward.is_none());
    let why = |t: &[u8]| { let e = config::Config::parse(t).unwrap_err(); (e.key, e.why) };
    assert_eq!(why(br#"{"rules":{"":"http://x"}}"#).1, "the routes have no listener (listen-proxy-http)");
    assert_eq!(why(br#"{"listen-proxy-http":":1","rules":{"":"file://x"}}"#).1, "rules \"\": file:// targets are not ported to MIND Core yet");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancer-weight":{"http://f":{"http://a":-1}}}"#).1, "balancer weights must be nonnegative signed-64-bit integers");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancer-weight":{"http://f":{"http://a":1.5}}}"#).1, "balancer weights must be nonnegative signed-64-bit integers");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancer-weight":{"http://f":{"http://a":1,"primary":{"http://b":1}}}}"#).1, "a pool is flat or in tiers (primary, backup), not both");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancer-weight":{"http://f":{"primary":{"http://a":1},"backup":{"http://a":1}}}}"#).1, "balancer target cannot be in both primary and backup tiers");
    assert_eq!(why(br#"{"listen-proxy-http":[":1",":2",":3"]}"#).1, "more than 2 listeners");
    assert_eq!(why(br#"{"listen-proxy-http":":3128","forwardProxy":{"listen":":3128"}}"#).1, "a port named twice");
    assert_eq!(why(br#"{"listen-proxy-http":":1","rules":{"host/a":"http://x","HOST./a":"http://y"}}"#).1, "ambiguous rules share host/port/path: \"HOST./a\"");
    let h = config::Config::parse(br#"{"listen-proxy-http":":1","rules":{"":"http://p"},"balancer-weight":{"http://p":{"http://a":1}},
        "balancerHealth":{"passive":{"maxFails":2,"failTimeoutMs":5000,"recoveryProbe":false},"active":{"enabled":false,"path":"/health"}}}"#).unwrap();
    assert_eq!(h.reverse.unwrap().health, Some(health::Passive { max_fails: 2, fail_timeout_ms: 5000 }));
    let a = config::Config::parse(br#"{"listen-proxy-http":":1","rules":{"":"http://p"},"balancer-weight":{"http://p":{"http://a":1}},
        "balancerHealth":{"active":{"enabled":true,"path":"/ready","intervalMs":750,"timeoutMs":300,"expectStatus":[200,503],"expectBody":"ok","comment":"x"}}}"#).unwrap();
    let active = a.reverse.unwrap().active.unwrap();
    assert_eq!((active.path.as_str(), active.interval_ms, active.timeout_ms, active.expect_status.clone(), active.expect_body.clone()), ("/ready", 750, 300, vec![200, 503], b"ok".to_vec()));
    let off = config::Config::parse(br#"{"listen-proxy-http":":1","rules":{"":"http://p"},"balancerHealth":{"active":{"enabled":false,"path":"bad"}}}"#).unwrap();
    assert!(off.reverse.unwrap().active.is_none(), "not enabled: not checked, as unred-rs does not probe");
    let long = format!(r#"{{"listen-proxy-http":":1","rules":{{"":"http://p"}},"balancerHealth":{{"active":{{"enabled":true,"expectBody":"{}"}}}}}}"#, "x".repeat(4096));
    assert_eq!(config::Config::parse(long.as_bytes()).unwrap().reverse.unwrap().active.unwrap().expect_body.len(), 4096);
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancerHealth":{"active":{"enabled":true,"path":"x"}}}"#), ("balancerHealth.active".into(), "path must be an absolute path without query".into()));
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancerHealth":{"active":{"enabled":true,"expectStatus":["200"]}}}"#).0, "expectStatus");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancerHealth":{"active":{"enabled":true,"probes":1}}}"#).1, "an unknown key of balancerHealth.active");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancerHealth":{"active":{"enabled":"yes"}}}"#).1, "of the wrong type");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancerHealth":{"passive":{"recoveryProbe":true}}}"#).1, "is not implemented in unred-rs either");
    assert_eq!(why(br#"{"listen-proxy-http":":1","balancerHealth":{"passive":{"failTimeoutMs":86400001}}}"#).1, "failTimeoutMs must be at most 86400000");
    assert_eq!(why(br#"{"listen-proxy-http":":1","regExpRules":{}}"#), ("regExpRules".into(), "not ported to MIND Core yet".into()));
}

#[test]
fn host_retry_as_unred_rs_reads_it_and_only_requests_with_no_body() {
    // Absent or 0: 3; -1: none; 1..=100 as written (unred-rs's config.rs).
    let retry = |v: &str| config::Config::parse(format!(r#"{{"listen-proxy-http":":1","rules":{{"":"http://x"}}{v}}}"#).as_bytes()).map(|c| c.reverse.unwrap().host_retry);
    assert_eq!(retry(""), Ok(3));
    assert_eq!(retry(r#","host-retry":0"#), Ok(3));
    assert_eq!(retry(r#","host-retry":-1"#), Ok(0));
    assert_eq!(retry(r#","host-retry":1"#), Ok(1));
    assert_eq!(retry(r#","host-retry":100"#), Ok(100));
    for bad in ["101", "-2", "1.5", "\"3\"", "{}"] {
        let e = retry(&format!(r#","host-retry":{bad}"#)).unwrap_err();
        assert_eq!(e.key, "host-retry", "{bad}");
    }
    // Sent again only with no body: no Transfer-Encoding, no Content-Length but 0.
    assert!(head::bodiless(b"GET / HTTP/1.1\r\nHost: a\r\n\r\n"));
    assert!(head::bodiless(b"POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 0\r\n\r\n"));
    assert!(!head::bodiless(b"POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\n"));
    assert!(!head::bodiless(b"POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n"));
}

#[test]
fn a_reverse_proxys_request_goes_on_with_its_route() {
    let r = head::routed(b"POST /app/x?q=1 HTTP/1.1\r\nHost: Site.test:8080\r\nX-Forwarded-For: 6.6.6.6\r\nConnection: keep-alive, X-Hop\r\nX-Hop: 1\r\nContent-Length: 3\r\n\r\n").unwrap();
    assert_eq!((r.host, r.target), ("Site.test:8080", "/app/x?q=1"));
    assert_eq!(String::from_utf8(r.upstream("/x?q=1", "backend.test:7443", "10.0.2.2", "http")).unwrap(),
               "POST /x?q=1 HTTP/1.1\r\nHost: backend.test:7443\r\nContent-Length: 3\r\nX-Forwarded-For: 10.0.2.2\r\nX-Forwarded-Host: Site.test:8080\r\n\
X-Forwarded-Proto: http\r\nConnection: close\r\n\r\n", "the client's own X-Forwarded-For is not passed on");
    let status = |h: &[u8]| head::routed(h).err().map(|e| e.status);
    assert_eq!(status(b"GET http://a.test/ HTTP/1.1\r\nHost: a.test\r\n\r\n"), Some(400), "not the origin form");
    assert_eq!(status(b"GET / HTTP/1.1\r\n\r\n"), Some(400), "HTTP/1.1 without Host");
    assert_eq!(status(b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n"), Some(400), "two Hosts");
    assert_eq!(status(b"GET / HTTP/1.0\r\n\r\n"), None, "HTTP/1.0 may name no Host");
    let tls = head::routed(b"GET / HTTP/1.1\r\nHost: a\r\n\r\n").unwrap().upstream("/", "b", "10.0.2.2", "https");
    assert!(String::from_utf8(tls).unwrap().contains("\r\nX-Forwarded-Proto: https\r\n"), "behind the TLS frontend");
}

#[test]
fn listen_http_redirects_to_the_first_https_port() {
    // unred-rs's redirect_location: the same host, 443 left unsaid, the path and query kept.
    assert_eq!(head::redirect(b"GET /a/b?x=1 HTTP/1.1\r\nHost: site.test:8080\r\n\r\n", 8443).unwrap(), "https://site.test:8443/a/b?x=1");
    assert_eq!(head::redirect(b"GET / HTTP/1.1\r\nHost: site.test\r\n\r\n", 443).unwrap(), "https://site.test/");
    assert_eq!(head::redirect(b"GET / HTTP/1.1\r\nHost: 10.0.2.15\r\n\r\n", 443).unwrap(), "https://10.0.2.15/");
    let status = |h: &[u8]| head::redirect(h, 443).err().map(|e| e.status);
    assert_eq!(status(b"GET / HTTP/1.0\r\n\r\n"), Some(400), "nowhere to send it without Host");
    assert_eq!(status(b"GET / HTTP/1.1\r\nHost: a/b\r\n\r\n"), Some(400), "not a name");
    assert_eq!(status(b"GET / HTTP/1.1\r\nHost: evil.test@x\r\n\r\n"), Some(400), "not a name");
}

#[test]
fn the_tls_frontend_keys_and_the_sockets_they_take() {
    let c = config::Config::parse(br#"{"listen-proxy-http":":8080","listen-https":[":8443"],"listen-http":":8081","rules":{"":"http://a"}}"#).unwrap();
    let r = c.reverse.unwrap();
    assert_eq!((r.ports.clone(), r.https.clone(), r.redirect.clone()), (vec![8080], vec![8443], vec![8081]));
    let https_only = config::Config::parse(br#"{"listen-https":":8443","rules":{"":"http://a"}}"#).unwrap();
    assert!(https_only.reverse.is_some(), "listen-https alone serves the routes");
    let why = |t: &[u8]| { let e = config::Config::parse(t).unwrap_err(); (e.key, e.why) };
    assert_eq!(why(br#"{"listen-https":":8443","certs":{"_":{"cert":"c.pem","key":"k.pem"}}}"#).0, "certs", "a key in a file is not taken");
    assert_eq!(why(br#"{"listen-proxy-http":":1","listen-http":":8081"}"#), ("listen-http".into(), "is an HTTPS redirect and requires listen-https".into()));
    assert_eq!(why(br#"{"listen-proxy-http":":8443","listen-https":":8443"}"#), ("listen-https".into(), "a port named twice".into()));
    assert_eq!(why(br#"{"listen-https":[":1",":2",":3"]}"#), ("listen-https".into(), "more than 2 listeners".into()));
    assert_eq!(why(br#"{"listen-https":7}"#).1, "of the wrong type");
    // 6 listeners take 6 of the 8 sockets: one connection; with the probes' socket too, none.
    let six = br#"{"forwardProxy":{"listen":":3128"},"listen-proxy-http":[":1",":2"],"listen-https":":3","listen-http":[":4",":5"],"rules":{"":"http://p"}"#;
    assert!(config::Config::parse(&[&six[..], b"}"].concat()).is_ok());
    let probed = [&six[..], br#","balancerHealth":{"active":{"enabled":true}}}"#].concat();
    assert_eq!(why(&probed).1, "the listeners leave no socket for a connection (8 a client)");
}
