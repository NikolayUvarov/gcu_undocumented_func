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

fn session_head(lines: &[&str]) -> Vec<u8> { format!("{}\r\n\r\n", lines.join("\r\n")).into_bytes() }

#[test]
fn a_session_requests_head_names_its_number_and_operation() {
    // 750-EFF-0050: POST /direct/{session}/{seq}, the key, the length, the operation and its own headers.
    let key = format!("X-Effector-Local-Key: {}", "ab".repeat(32));
    let sha = format!("X-Effector-Sha256: {}", "cd".repeat(32));
    let exec = session_head(&["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Direct-Op: exec", "X-Effector-Command: health"]);
    let h = parse_session_head(&exec, "s-1").unwrap();
    assert_eq!((h.seq, h.length, h.op.clone()), (1, 0, SessionOp::Exec { command: "health".into() }));
    assert_eq!(h.key, [0xab; 32]);
    let put = session_head(&["POST /direct/s-1/12 HTTP/1.1", &key, "Content-Length: 5", "X-Effector-Direct-Op: put", "X-Effector-Path: data/inbox/a b.bin", &sha, "X-Effector-Overwrite: 1"]);
    assert_eq!(parse_session_head(&put, "s-1").unwrap().op, SessionOp::Put { path: "data/inbox/a b.bin".into(), sha256: [0xcd; 32], overwrite: true });
    let get = session_head(&["POST /direct/s-1/13 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Direct-Op: get", "X-Effector-Path: data/inbox/a.bin"]);
    assert_eq!(parse_session_head(&get, "s-1").unwrap().op.bit(), OP_GET);
    // Another session, another path or method: not this one.
    for target in ["POST /direct/s-2/1 HTTP/1.1", "POST /direct/s-1 HTTP/1.1", "GET /direct/s-1/1 HTTP/1.1", "POST /direct/s-10/1 HTTP/1.1"] {
        let t = session_head(&[target, &key, "Content-Length: 0", "X-Effector-Direct-Op: exec", "X-Effector-Command: health"]);
        assert_eq!(parse_session_head(&t, "s-1").unwrap_err(), Bad::NotThis, "{target}");
    }
    // Malformed: a number from 1 without a leading zero, the operation's own headers, a body only for put.
    let refused: [&[&str]; 9] = [
        &["POST /direct/s-1/0 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Direct-Op: exec", "X-Effector-Command: health"],
        &["POST /direct/s-1/01 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Direct-Op: exec", "X-Effector-Command: health"],
        &["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 4", "X-Effector-Direct-Op: exec", "X-Effector-Command: health"],
        &["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Direct-Op: format", "X-Effector-Command: health"],
        &["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Command: health"],
        &["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 5", "X-Effector-Direct-Op: put", "X-Effector-Path: a"],
        &["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 5", "X-Effector-Direct-Op: put", "X-Effector-Path: a", &sha, "X-Effector-Overwrite: yes"],
        &["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Direct-Op: get", "X-Effector-Path: a", "X-Effector-Path: b"],
        &["POST /direct/s-1/1 HTTP/1.1", &key, "Content-Length: 0", "X-Effector-Direct-Op: get", "X-Effector-Path: a\u{1}b"],
    ];
    for lines in refused { assert_eq!(parse_session_head(&session_head(lines), "s-1").unwrap_err(), Bad::Malformed, "{lines:?}"); }
    let keyless = session_head(&["POST /direct/s-1/1 HTTP/1.1", "Content-Length: 0", "X-Effector-Direct-Op: exec", "X-Effector-Command: health"]);
    assert_eq!(parse_session_head(&keyless, "s-1").unwrap_err().status(), 403);
}

#[test]
fn a_sessions_minutes_are_the_servers_cut_to_the_owners() {
    // 750-EFF-0050: 180 when the server names none; never above the owner's word; none without it.
    assert_eq!(session_minutes(None, 720), Some(180));
    assert_eq!(session_minutes(Some(30), 720), Some(30));
    assert_eq!(session_minutes(Some(1000), 60), Some(60));
    assert_eq!(session_minutes(None, 0), None);
    assert_eq!(session_minutes(Some(0), 60), None);
    assert_eq!((op_bit("exec"), op_bit("put"), op_bit("get"), op_bit("rm")), (Some(OP_EXEC), Some(OP_PUT), Some(OP_GET), None));
}

