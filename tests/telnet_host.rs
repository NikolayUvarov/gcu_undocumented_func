//! Host tests of telnet's protocol (telnet/src/proto.rs, 265-APP-0168): its options against a session recorded with
//! inetutils' telnetd and against the forms a switch and BusyBox's telnetd send, IAC doubled both ways, CR LF and CR NUL,
//! NAWS again on a resize, and a refused option never answered twice. `record_inetutils_telnetd` (ignored; root, for
//! the namespace) records the session again: TELNET_RECORD=1 tests/telnet-tests --ignored record_inetutils_telnetd.
#![allow(dead_code)]
extern crate alloc;
#[path = "../telnet/src/proto.rs"]
mod proto;
use proto::*;

fn telnet(raw: bool) -> Telnet { Telnet::new(raw, 80, 24) }
fn screen(t: &mut Telnet, bytes: &[u8]) -> Vec<u8> { let mut data = Vec::new(); t.receive(bytes, &mut data); data }
fn hex(text: &str) -> Vec<u8> { text.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect() }

#[test]
fn the_offers_at_the_start() {
    let mut t = telnet(false);
    t.start();
    assert_eq!(t.take_out(), [IAC, WILL, BINARY, IAC, WILL, SGA, IAC, WILL, NAWS, IAC, WILL, TTYPE, IAC, DO, BINARY, IAC, DO, SGA]);
    let mut raw = telnet(true);
    raw.start();
    assert!(raw.take_out().is_empty(), "raw mode offers nothing");
}

/// What an IOS switch sends on a vty line: WILL ECHO, WILL SGA, DO TTYPE, DO NAWS, then asks the type and the login.
#[test]
fn a_switchs_login() {
    let mut t = telnet(false);
    let data = screen(&mut t, &[IAC, WILL, ECHO, IAC, WILL, SGA, IAC, DO, TTYPE, IAC, DO, NAWS]);
    assert!(data.is_empty());
    let mut answer = vec![IAC, DO, ECHO, IAC, DO, SGA, IAC, WILL, TTYPE, IAC, WILL, NAWS, IAC, SB, NAWS, 0, 80, 0, 24, IAC, SE];
    assert_eq!(t.take_out(), answer, "each taken, and the size sent at once");
    assert!(t.echoes());
    let enter = t.enter();
    t.send_data(enter);
    assert_eq!(t.take_out(), b"\r\0", "a server that echoes gets CR NUL");
    let data = screen(&mut t, &[IAC, SB, TTYPE, 1, IAC, SE, b'\r', b'\n', b'U', b's', b'e', b'r', b':', b' ', IAC, SB, TTYPE, 1, IAC, SE, IAC, SB, TTYPE, 1, IAC, SE]);
    assert_eq!(data, b"\r\nUser: ");
    answer = [&[IAC, SB, TTYPE, 0][..], b"XTERM", &[IAC, SE, IAC, SB, TTYPE, 0], b"VT100", &[IAC, SE, IAC, SB, TTYPE, 0], b"VT100", &[IAC, SE]].concat();
    assert_eq!(t.take_out(), answer, "XTERM, then VT100, and VT100 again for the list's end");
    assert!(t.take_refused().is_empty());
}

/// BusyBox's telnetd (networking/telnetd.c, 1.36.1, `iacs_to_send`): DO ECHO, DO NAWS, WILL ECHO, WILL SGA.
#[test]
fn busybox_telnetd() {
    let mut t = telnet(false);
    t.start();
    let _ = t.take_out();
    let data = screen(&mut t, &[IAC, DO, ECHO, IAC, DO, NAWS, IAC, WILL, ECHO, IAC, WILL, SGA]);
    assert!(data.is_empty());
    // ECHO on our side is refused; NAWS was offered, so its DO is the answer and the size follows; SGA was asked.
    assert_eq!(t.take_out(), [IAC, WONT, ECHO, IAC, SB, NAWS, 0, 80, 0, 24, IAC, SE, IAC, DO, ECHO]);
    assert_eq!(t.take_refused(), [ECHO]);
    assert_eq!((t.us(NAWS), t.him(ECHO), t.him(SGA), t.us(ECHO)), (Q::Yes, Q::Yes, Q::Yes, Q::No));
}

/// A server that asks for every option, twice: each is refused or taken once, and the second time nothing is answered.
#[test]
fn every_option_asked_twice() {
    let mut t = telnet(false);
    let mut asked = Vec::new();
    for option in 0..=255u8 { asked.extend_from_slice(&[IAC, WILL, option, IAC, DO, option]); }
    screen(&mut t, &asked);
    let first = t.take_out();
    let refused = t.take_refused();
    assert_eq!(refused.len(), 2 * 256 - 3 - 4, "all but ECHO, SGA, BINARY from it and BINARY, SGA, TTYPE, NAWS from us");
    assert_eq!(first.len(), 512 * 3 + 9, "an answer to each, three bytes, and NAWS's nine");
    screen(&mut t, &asked);
    assert!(t.take_out().is_empty(), "asked again, no answer: no loop");
    assert!(t.take_refused().is_empty(), "each refusal is logged once");
    let (his, ours) = t.in_force();
    assert_eq!((his, ours), (vec![BINARY, ECHO, SGA], vec![BINARY, SGA, TTYPE, NAWS]));
}

#[test]
fn refusals_and_withdrawals_follow_the_q_method() {
    let mut t = telnet(false);
    t.start();
    let _ = t.take_out();
    screen(&mut t, &[IAC, WONT, BINARY, IAC, DONT, TTYPE]);
    assert!(t.take_out().is_empty(), "a refusal of what we asked is not answered");
    assert_eq!((t.him(BINARY), t.us(TTYPE)), (Q::No, Q::No));
    screen(&mut t, &[IAC, WILL, SGA, IAC, WILL, SGA, IAC, DO, SGA]);
    assert!(t.take_out().is_empty(), "agreement to what we asked is not answered, nor a repeat");
    screen(&mut t, &[IAC, WONT, SGA, IAC, DONT, SGA]);
    assert_eq!(t.take_out(), [IAC, DONT, SGA, IAC, WONT, SGA], "a withdrawal is acknowledged");
    screen(&mut t, &[IAC, WONT, SGA]);
    assert!(t.take_out().is_empty(), "and only once");
    screen(&mut t, &[IAC, WILL, ECHO]);
    assert_eq!(t.take_out(), [IAC, DO, ECHO]);
    screen(&mut t, &[IAC, WONT, ECHO]);
    assert_eq!(t.take_out(), [IAC, DONT, ECHO]);
    assert!(!t.echoes() && t.enter() == b"\r\n", "without the server's echo a line goes with CR LF");
}

#[test]
fn iac_doubled_both_ways() {
    let mut t = telnet(false);
    assert_eq!(screen(&mut t, &[b'a', IAC, IAC, b'b', IAC, GA, b'c', IAC, 241, b'd']), [b'a', IAC, b'b', b'c', b'd']);
    t.send_data(&[b'x', IAC, b'y']);
    assert_eq!(t.take_out(), [b'x', IAC, IAC, b'y']);
    let mut raw = telnet(true);
    assert_eq!(screen(&mut raw, &[IAC, WILL, ECHO, b'z']), [IAC, WILL, ECHO, b'z'], "raw mode passes everything");
    raw.send_data(&[IAC, b'\r']);
    assert_eq!(raw.take_out(), [IAC, b'\r']);
    assert_eq!(raw.enter(), b"\r\n");
}

#[test]
fn iac_in_pieces_and_subnegotiations_bounded() {
    let mut t = telnet(false);
    t.start();
    let _ = t.take_out();
    screen(&mut t, &[IAC, DO, TTYPE]);
    let mut data = Vec::new();
    for &b in &[b'a', IAC, IAC, IAC, SB, TTYPE, 1, IAC, SE, b'b'] { t.receive(&[b], &mut data); }
    assert_eq!(data, [b'a', IAC, b'b']);
    assert_eq!(t.take_out(), [&[IAC, SB, TTYPE, 0][..], b"XTERM", &[IAC, SE]].concat());
    // A subnegotiation of 10 000 bytes, with doubled IACs in it, then data.
    let mut long = vec![IAC, SB, 99];
    for i in 0..10_000 { long.push(if i % 100 == 0 { IAC } else { b'q' }); if i % 100 == 0 { long.push(IAC); } }
    long.extend_from_slice(&[IAC, SE, b'k']);
    assert_eq!(screen(&mut t, &long), b"k");
    // An unterminated one: IAC then a command ends it.
    assert_eq!(screen(&mut t, &[IAC, SB, 99, b'x', IAC, WILL, ECHO, b'm']), b"m");
    assert_eq!(t.take_out(), [IAC, DO, ECHO]);
}

#[test]
fn cr_lf_and_cr_nul() {
    let mut t = telnet(false);
    assert_eq!(screen(&mut t, b"a\r\0b\r\nc\r"), b"a\rb\r\nc\r", "CR NUL is a CR alone");
    assert_eq!(screen(&mut t, b"\0d"), b"d", "across two reads too");
    t.send_data(b"x\ry\r\nz\r");
    assert_eq!(t.take_out(), b"x\r\0y\r\nz\r\0", "a CR alone goes with NUL");
    // Enter to a server that echoes, outside BINARY: CR NUL, one NUL.
    screen(&mut t, &[IAC, WILL, ECHO]);
    let _ = t.take_out();
    let enter = t.enter();
    t.send_data(enter);
    assert_eq!(t.take_out(), b"\r\0");
    // In BINARY both ways, CR is a byte like another.
    screen(&mut t, &[IAC, DO, BINARY, IAC, WILL, BINARY]);
    let _ = t.take_out();
    assert_eq!(screen(&mut t, b"a\r\0b"), b"a\r\0b");
    t.send_data(b"x\ry");
    assert_eq!(t.take_out(), b"x\ry");
    let enter = t.enter();
    t.send_data(enter);
    assert_eq!(t.take_out(), b"\r", "Enter in BINARY: CR alone");
}

#[test]
fn naws_again_on_a_resize() {
    let mut t = telnet(false);
    t.resize(100, 30);
    assert!(t.take_out().is_empty(), "not before the server takes it");
    screen(&mut t, &[IAC, DO, NAWS]);
    assert_eq!(t.take_out(), [IAC, WILL, NAWS, IAC, SB, NAWS, 0, 100, 0, 30, IAC, SE]);
    t.resize(100, 30);
    assert!(t.take_out().is_empty(), "the same size is not sent again");
    t.resize(255, 511);
    assert_eq!(t.take_out(), [IAC, SB, NAWS, 0, IAC, IAC, 1, IAC, IAC, IAC, SE], "255 doubled in the size");
    screen(&mut t, &[IAC, DONT, NAWS]);
    assert_eq!(t.take_out(), [IAC, WONT, NAWS]);
    t.resize(80, 24);
    assert!(t.take_out().is_empty(), "nor after the server withdrew it");
}

#[test]
fn commands_from_the_prompt() {
    let mut t = telnet(false);
    for (word, code) in [("brk", BRK), ("ip", IP), ("ao", AO), ("ayt", AYT), ("ec", EC)] {
        t.command(Command::parse(word).unwrap());
        assert_eq!(t.take_out(), [IAC, code]);
    }
    assert!(Command::parse("xyz").is_none());
}

/// A session with inetutils' telnetd recorded by `record_inetutils_telnetd`: lines `C` (what this client sent) and `S`
/// (what the server sent then), in hex. Replayed, the client sends the same bytes after each of the server's.
#[test]
fn replayed_inetutils_telnetd() {
    let text = include_str!("data/telnet/inetutils-telnetd.txt");
    let mut t = telnet(false);
    t.start();
    let mut screen_text = Vec::new();
    let mut turns = 0;
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let (side, bytes) = line.split_at(1);
        let bytes = hex(bytes);
        match side {
            "C" => { assert_eq!(t.take_out(), bytes, "turn {turns}: what the client sent"); turns += 1; }
            "S" => t.receive(&bytes, &mut screen_text),
            _ => panic!("{line}"),
        }
    }
    assert!(turns >= 3, "{turns}");
    let shown = String::from_utf8_lossy(&screen_text);
    assert!(shown.contains("login: "), "{shown}");
    let refused = t.take_refused();
    for option in [37, 38, 32, 35, 39, 36] { assert!(refused.contains(&option), "{option} refused: {refused:?}"); }
    assert_eq!((t.him(ECHO), t.him(SGA), t.us(NAWS), t.us(TTYPE)), (Q::Yes, Q::Yes, Q::Yes, Q::Yes));
}

/// Records the session above with /usr/sbin/telnetd (inetutils, --no-hostinfo) on a loopback port, in a uts namespace named `vt`.
#[test]
#[ignore]
fn record_inetutils_telnetd() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::os::fd::OwnedFd;
    use std::process::{Command as Run, Stdio};
    use std::time::{Duration, Instant};
    if std::env::var("TELNET_RECORD").is_err() { return; }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepting = std::thread::spawn(move || {
        let (server, _) = listener.accept().unwrap();
        let fd = |s: &TcpStream| Stdio::from(OwnedFd::from(s.try_clone().unwrap()));
        Run::new("unshare").args(["-u", "sh", "-c", "hostname vt && exec /usr/sbin/telnetd --no-hostinfo"])
            .stdin(fd(&server)).stdout(fd(&server)).stderr(fd(&server)).spawn().unwrap()
    });
    let mut link = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut server = accepting.join().unwrap();
    link.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    let mut t = telnet(false);
    t.start();
    let mut lines = String::from("# A session of tests/telnet_host.rs's client with inetutils' telnetd 2.5 (Ubuntu 24.04), recorded by\n# record_inetutils_telnetd: C what the client sent, S what the server sent next, in hex.\n");
    let (mut seen, mut prompted) = (Vec::new(), false);
    for _ in 0..12 {
        let out = t.take_out();
        lines += &format!("C{}\n", out.iter().map(|b| format!(" {b:02x}")).collect::<String>());
        link.write_all(&out).unwrap();
        if prompted { break; }
        let (mut got, quiet) = (Vec::new(), Instant::now() + Duration::from_millis(1500));
        let mut buffer = [0u8; 4096];
        while Instant::now() < quiet {
            match link.read(&mut buffer) { Ok(0) => break, Ok(n) => got.extend_from_slice(&buffer[..n]), Err(_) => if !got.is_empty() { break } }
        }
        if got.is_empty() { break; }
        lines += &format!("S{}\n", got.iter().map(|b| format!(" {b:02x}")).collect::<String>());
        t.receive(&got, &mut seen);
        prompted = String::from_utf8_lossy(&seen).contains("login: ");
    }
    let _ = server.kill();
    std::fs::write("tests/data/telnet/inetutils-telnetd.txt", lines).unwrap();
}
