// Host tests of the TLS service's way through a proxy (104000-NET-0123, tls/src/tunnel.rs): the CONNECT request, and the
// answers a proxy may give: whole, a byte at a time, cut short, refused, too long, or none of HTTP's.
extern crate alloc;
#[path = "../tls/src/tunnel.rs"]
mod tunnel;
use tunnel::{request, Answer, Tunnel, HEAD_MAX};

fn whole(text: &[u8]) -> Answer { Tunnel::default().take(text) }

// The same answer whether it comes at once or a byte at a time; bytes past the head stay with what gave them.
fn split(text: &[u8]) -> Answer {
    let mut tunnel = Tunnel::default();
    for (i, b) in text.iter().enumerate() {
        match tunnel.take(&[*b]) {
            Answer::More => {}
            Answer::Open(rest) => { assert!(rest.is_empty()); return Answer::Open(text[i + 1..].to_vec()) }
            other => return other,
        }
    }
    Answer::More
}

fn both(text: &[u8]) -> Answer { let a = whole(text); assert_eq!(a, split(text), "{}", String::from_utf8_lossy(text)); a }

#[test]
fn the_request_names_the_server() {
    assert_eq!(request("updates.example", 443), "CONNECT updates.example:443 HTTP/1.1\r\nHost: updates.example:443\r\nUser-Agent: MIND-Core\r\n\r\n");
    assert_eq!(request("10.0.2.2", 8443), "CONNECT 10.0.2.2:8443 HTTP/1.1\r\nHost: 10.0.2.2:8443\r\nUser-Agent: MIND-Core\r\n\r\n");
}

#[test]
fn an_open_tunnel_leaves_the_servers_bytes() {
    assert_eq!(both(b"HTTP/1.1 200 Connection Established\r\n\r\n"), Answer::Open(vec![]));
    assert_eq!(both(b"HTTP/1.0 200\r\n\r\n"), Answer::Open(vec![]));
    assert_eq!(both(b"HTTP/1.1 299 Odd\r\nVia: 1.1 a\r\n\r\n\x16\x03\x03"), Answer::Open(vec![0x16, 3, 3]));
    // A length or a coding says nothing here: a tunnel's answer has no body.
    assert_eq!(both(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nTransfer-Encoding: chunked\r\n\r\nabcde"), Answer::Open(b"abcde".to_vec()));
    // An interim answer comes first.
    assert_eq!(both(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\n\r\nx"), Answer::Open(b"x".to_vec()));
}

#[test]
fn a_refusal_gives_its_status_line() {
    assert_eq!(both(b"HTTP/1.1 403 Forbidden\r\n\r\n"), Answer::Refused("HTTP/1.1 403 Forbidden".into()));
    assert_eq!(both(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic\r\n\r\n"), Answer::Refused("HTTP/1.1 407 Proxy Authentication Required".into()));
    assert_eq!(both(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 11\r\n\r\nno such name"), Answer::Refused("HTTP/1.1 502 Bad Gateway".into()));
    assert_eq!(both(b"HTTP/1.1 302 Found\r\nLocation: http://elsewhere/\r\n\r\n"), Answer::Refused("HTTP/1.1 302 Found".into()));
    // The log shows no control or non-ASCII byte of it, and no more than a line.
    assert_eq!(both(b"HTTP/1.1 403 \x1b[2J\xff\r\n\r\n"), Answer::Refused("HTTP/1.1 403 ?[2J?".into()));
    let long = [b"HTTP/1.1 403 ".as_slice(), &[b'a'; 500], b"\r\n\r\n"].concat();
    assert!(matches!(both(&long), Answer::Refused(line) if line.len() == 80));
}

#[test]
fn an_answer_cut_short_is_waited_for() {
    let answer = b"HTTP/1.1 200 OK\r\nVia: 1.1 a\r\n\r\n";
    for n in 0..answer.len() { assert_eq!(both(&answer[..n]), Answer::More, "{} bytes", n); }
}

#[test]
fn what_is_no_answer_is_refused() {
    for text in [&b"\x15\x03\x03\x00\x02\x02\x28"[..], b"SSH-2.0-x\r\n", b"HTTP/2 200\r\n\r\n", b" HTTP/1.1 200 OK\r\n\r\n"] { assert_eq!(both(text), Answer::Bad("NOT HTTP/1"), "{:?}", text); }
    for text in [&b"HTTP/1.1 abc\r\n\r\n"[..], b"HTTP/1.1 20\r\n\r\n", b"HTTP/1.1 2000\r\n\r\n", b"HTTP/1.1  200 OK\r\n\r\n", b"HTTP/1.1\r\n\r\n", b"HTTP/1.x 200 OK\r\n\r\n", b"HTTP/1.1 600 Odd\r\n\r\n"] { assert_eq!(both(text), Answer::Bad("NO STATUS"), "{:?}", text); }
}

#[test]
fn a_head_too_long_is_refused_and_not_kept() {
    let endless = [b"HTTP/1.1 200 OK\r\nX: ".as_slice(), &[b'a'; HEAD_MAX]].concat();
    assert_eq!(both(&endless), Answer::Bad("A HEAD TOO LONG"));
    let fits = |n: usize| [b"HTTP/1.1 200 OK\r\nX: ".as_slice(), &vec![b'a'; n - 24], b"\r\n\r\n"].concat();
    assert_eq!(fits(HEAD_MAX).len(), HEAD_MAX);
    assert_eq!(both(&fits(HEAD_MAX)), Answer::Open(vec![]));
    assert_eq!(whole(&fits(HEAD_MAX + 1)), Answer::Bad("A HEAD TOO LONG"));
    // Interim answers do not add up.
    let mut tunnel = Tunnel::default();
    for _ in 0..1000 { assert_eq!(tunnel.take(b"HTTP/1.1 100 Continue\r\n\r\n"), Answer::More); }
}
