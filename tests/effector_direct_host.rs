//! Single-use LAN operations' decisions (750-EFF-0046): private and on-link addresses, the executor's request head,
//! its one-time key, and the refusals the Linux agent writes.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../effector/src/direct.rs"] mod direct;
use direct::*;

fn ip(a: u8, b: u8, c: u8, d: u8) -> u32 { u32::from_be_bytes([a, b, c, d]) }

#[test]
fn only_private_addresses_on_the_cards_subnet() {
    for good in [ip(10, 0, 0, 1), ip(172, 16, 0, 1), ip(172, 31, 255, 254), ip(192, 168, 2, 31)] { assert!(private(good)); }
    for bad in [ip(172, 15, 0, 1), ip(172, 32, 0, 1), ip(192, 169, 0, 1), ip(127, 0, 0, 1), ip(8, 8, 8, 8)] { assert!(!private(bad)); }
    let local = ip(192, 168, 2, 31);
    assert!(on_link(local, 0, local, 24, true), "the offer: the card alone");
    assert!(on_link(local, ip(192, 168, 2, 17), local, 24, true));
    assert!(!on_link(local, ip(192, 168, 3, 17), local, 24, true), "another subnet");
    assert!(!on_link(local, local, local, 24, true), "itself");
    assert!(!on_link(local, ip(192, 168, 2, 17), local, 24, false), "link down");
    assert!(!on_link(local, ip(192, 168, 2, 17), ip(192, 168, 2, 30), 24, true), "not this card's address");
    assert!(!on_link(local, ip(192, 168, 2, 17), local, 32, true) && !on_link(local, ip(192, 168, 2, 17), local, 7, true), "prefix 8..31 only");
    assert!(on_link(ip(10, 31, 1, 2), ip(10, 31, 1, 1), ip(10, 31, 1, 2), 24, true), "the server's own test subnet");
}

#[test]
fn the_executors_request_head() {
    let key = "aa".repeat(32);
    let head = format!("POST /direct/cmd-7 HTTP/1.1\r\nHost: 192.168.2.31:46171\r\nX-Effector-Local-Key: {key}\r\nContent-Length: 104857600\r\n\r\n");
    assert_eq!(parse_head(head.as_bytes(), "cmd-7"), Ok(Head { key: [0xaa; 32], length: 104_857_600 }));
    let ok = |extra: &str, target: &str| format!("POST {target} HTTP/1.1\r\nX-Effector-Local-Key: {key}\r\n{extra}\r\n");
    assert_eq!(parse_head(ok("Content-Length: 0\r\n", "/direct/cmd-8").as_bytes(), "cmd-7"), Err(Bad::NotThis), "another operation");
    assert_eq!(parse_head(ok("Content-Length: 0\r\n", "/direct/cmd-7/x").as_bytes(), "cmd-7"), Err(Bad::NotThis));
    assert_eq!(parse_head(format!("GET /direct/cmd-7 HTTP/1.1\r\nContent-Length: 0\r\n\r\n").as_bytes(), "cmd-7"), Err(Bad::NotThis), "not POST");
    assert_eq!(parse_head(ok("", "/direct/cmd-7").as_bytes(), "cmd-7"), Err(Bad::NoLength));
    assert_eq!(parse_head(ok("Transfer-Encoding: chunked\r\n", "/direct/cmd-7").as_bytes(), "cmd-7"), Err(Bad::Coded));
    assert_eq!(parse_head(ok("Content-Length: 1\r\nContent-Length: 1\r\n", "/direct/cmd-7").as_bytes(), "cmd-7"), Err(Bad::Malformed));
    assert_eq!(parse_head(ok("Content-Length: -1\r\n", "/direct/cmd-7").as_bytes(), "cmd-7"), Err(Bad::Malformed));
    let upper = format!("POST /direct/cmd-7 HTTP/1.1\r\nX-Effector-Local-Key: {}\r\nContent-Length: 0\r\n\r\n", "AA".repeat(32));
    assert_eq!(parse_head(upper.as_bytes(), "cmd-7"), Err(Bad::NoKey), "lowercase hex, as the client sends it");
    assert_eq!(parse_head(b"POST /direct/cmd-7 HTTP/1.1\r\nContent-Length: 0\r\n\r\n", "cmd-7"), Err(Bad::NoKey));
    assert_eq!(Bad::NotThis.status(), 403);
    assert_eq!(Bad::Coded.status(), 400);
}

#[test]
fn the_one_time_key_and_the_refusals() {
    let key = [7u8; 32];
    let mut hex = [0u8; 64];
    hex_sha256(&key, &mut hex);
    let digest = core::str::from_utf8(&hex).unwrap();
    assert!(proves(&key, digest));
    assert!(!proves(&[8u8; 32], digest), "another key");
    assert!(!proves(&key, &digest.to_uppercase()), "the server's digest is lowercase");
    assert!(!proves(&key, "00"), "not a digest");
    let mut out = [0u8; 128];
    let n = failure(&mut out, "direct_not_authorized").unwrap();
    assert_eq!(core::str::from_utf8(&out[..n]).unwrap(), r#"{"status":"failed","exit_code":-1,"error":"direct_not_authorized"}"#);
}
