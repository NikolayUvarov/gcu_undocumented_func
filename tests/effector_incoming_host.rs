//! The production incoming HTTP path against cuts, wrong ranges, gateway acknowledgements and absolute time.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/http.rs"] mod http;
#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../effector/src/session.rs"] mod session;
#[path = "../effector/src/incoming.rs"] mod incoming;
use incoming::*;
use std::{cell::Cell, collections::VecDeque, rc::Rc};

#[derive(Clone, Default)]
struct Time { now: Rc<Cell<u64>>, stop: Rc<Cell<bool>> }
impl Clock for Time {
    fn now_ms(&self) -> u64 { self.now.get() }
    fn interrupted(&self) -> bool { self.stop.get() }
}
struct Response { head: Vec<u8>, body: Vec<u8>, cut: usize, delay: u64, head_delay: u64, stop_body: bool }
fn response(status: u16, size: usize, from: usize, data: &[u8]) -> Response {
    let range = if status == 206 { format!("Content-Range: bytes {}-{}/{}\r\n", from, size - 1, size) } else { String::new() };
    Response { head: format!("HTTP/1.1 {status} Test\r\nContent-Length: {}\r\n{}\r\n", size - from, range).into_bytes(),
        body: data[from..].to_vec(), cut: usize::MAX, delay: 0, head_delay: 0, stop_body: false }
}
struct Transport { reply: Response, at: usize, head: bool, sent: Vec<u8>, time: Time, limits: Rc<Cell<Limits>> }
impl http::Transport for Transport {
    fn send(&mut self, bytes: &[u8]) -> Result<(), http::Error> { self.sent.extend_from_slice(bytes); Ok(()) }
    fn receive(&mut self, bytes: &mut [u8]) -> Result<usize, http::Error> {
        if !self.head {
            let now = self.time.now.get();
            let until = self.limits.get().until(now);
            let arrived = now + self.reply.head_delay;
            self.time.now.set(arrived.min(until));
            if arrived >= until { return Err(http::Error::Transport); }
            self.head = true;
            bytes[..self.reply.head.len()].copy_from_slice(&self.reply.head);
            return Ok(self.reply.head.len());
        }
        if self.reply.delay != 0 {
            let now = self.time.now.get();
            let until = self.limits.get().until(now);
            let arrived = now + self.reply.delay;
            self.reply.delay = 0;
            self.time.now.set(arrived.min(until));
            if arrived >= until { return Err(http::Error::Transport); }
        }
        if self.reply.stop_body { self.time.stop.set(true); }
        let end = self.reply.body.len().min(self.reply.cut);
        let n = bytes.len().min(1237).min(end - self.at);
        bytes[..n].copy_from_slice(&self.reply.body[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}
#[derive(Default)]
struct Gateway { data: Vec<u8>, writes: Vec<u64>, fail_at: Option<u64>, ambiguous: bool, after: Option<(Time, u64, bool)> }
impl Target for Gateway {
    fn write(&mut self, offset: u64, bytes: &[u8]) -> Result<(), session::Failure> {
        assert_eq!(offset as usize, self.data.len(), "no repeated/unknown gateway offset");
        self.writes.push(offset);
        if self.fail_at == Some(offset) {
            if self.ambiguous { self.data.extend_from_slice(bytes); }
            return Err(session::Failure::Io);
        }
        self.data.extend_from_slice(bytes);
        if let Some((time, at, stop)) = &self.after { time.now.set(*at); time.stop.set(*stop); }
        Ok(())
    }
}
struct Peer { time: Time, replies: VecDeque<Response>, target: Gateway, offsets: Vec<u64>, requests: Vec<String>, waits: Vec<u64> }
impl Clock for Peer {
    fn now_ms(&self) -> u64 { self.time.now.get() }
    fn interrupted(&self) -> bool { self.time.stop.get() }
}
impl incoming::Peer for Peer {
    fn attempt(&mut self, transfer: &mut Transfer) -> Result<(), Error> {
        self.offsets.push(transfer.offset());
        let reply = self.replies.pop_front().expect("no extra request allowed");
        let limits = Rc::new(Cell::new(Limits::REQUEST));
        let mut c = http::Connection::new(Transport { reply, at: 0, head: false, sent: Vec::new(), time: self.time.clone(), limits: limits.clone() });
        let result = receive(&mut c, &http::Url::parse("https://server/api/commands/file").unwrap(), &[("Authorization", "Bearer fixture")],
            &mut http::Local, transfer, &mut self.target, &self.time, &limits);
        self.requests.push(String::from_utf8(c.transport().sent.clone()).unwrap());
        result
    }
    fn pause(&mut self, ms: u64) { self.waits.push(ms); self.time.now.set(self.time.now.get() + ms); }
    fn retry(&mut self, _attempt: u8, offset: u64, _error: Error) { assert_eq!(offset as usize, self.target.data.len()); }
}
fn peer(replies: Vec<Response>) -> Peer {
    Peer { time: Time::default(), replies: replies.into(), target: Gateway::default(), offsets: vec![], requests: vec![], waits: vec![] }
}
fn data() -> Vec<u8> { (0..PIECE * 3 + 123).map(|n| (n % 251) as u8).collect() }
fn digest(bytes: &[u8]) -> [u8; 32] { let mut h = sha256::Sha256::new(); h.update(bytes); h.finish() }

#[test]
fn cut_mid_piece_resumes_only_confirmed_bytes_and_preserves_whole_digest() {
    let data = data();
    let mut first = response(200, data.len(), 0, &data); first.cut = PIECE + 777;
    let mut p = peer(vec![first, response(206, data.len(), PIECE, &data)]);
    assert_eq!(run(&mut p, data.len() as u64, 100_000), Ok(()));
    assert_eq!(p.offsets, [0, PIECE as u64]);
    assert!(!p.requests[0].contains("Range:"));
    assert!(p.requests[1].contains("Range: bytes=32768-\r\n"));
    assert_eq!(p.target.data, data);
    assert_eq!(digest(&p.target.data), digest(&data));
    assert_eq!(p.target.writes, [0, 32768, 65536, 98304]);
}
#[test]
fn cut_before_first_ack_retries_from_zero() {
    let data = data(); let mut first = response(200, data.len(), 0, &data); first.cut = 777;
    let mut p = peer(vec![first, response(200, data.len(), 0, &data)]);
    assert_eq!(run(&mut p, data.len() as u64, 100_000), Ok(()));
    assert_eq!(p.offsets, [0, 0]); assert_eq!(p.target.data, data);
}
#[test]
fn resume_refuses_status_range_total_end_length_and_coding_without_a_write() {
    let data = data();
    for head in [
        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", data.len() - PIECE),
        "HTTP/1.1 416 Nope\r\nContent-Length: 0\r\nContent-Range: bytes */98427\r\n\r\n".into(),
        "HTTP/1.1 206 OK\r\nContent-Length: 65659\r\nContent-Range: bytes 32767-98425/98427\r\n\r\n".into(),
        "HTTP/1.1 206 OK\r\nContent-Length: 65659\r\nContent-Range: bytes 32768-98426/98428\r\n\r\n".into(),
        "HTTP/1.1 206 OK\r\nContent-Length: 65658\r\nContent-Range: bytes 32768-98425/98427\r\n\r\n".into(),
        "HTTP/1.1 206 OK\r\nContent-Length: 65659\r\n\r\n".into(),
        "HTTP/1.1 206 OK\r\nTransfer-Encoding: chunked\r\n\r\n".into(),
        "HTTP/1.1 206 OK\r\nContent-Length: 65659\r\nContent-Range: bytes 32768-98426/98427\r\nContent-Encoding: gzip\r\n\r\n".into(),
    ] {
        let mut first = response(200, data.len(), 0, &data); first.cut = PIECE + 1;
        let mut second = response(206, data.len(), PIECE, &data); second.head = head.into_bytes();
        let mut p = peer(vec![first, second]);
        let failed = run(&mut p, data.len() as u64, 100_000).unwrap_err();
        assert_eq!(failed.error.phase, Phase::Head); assert_eq!(failed.attempts, 2);
        assert_eq!(p.target.data, data[..PIECE]); assert_eq!(p.target.writes, [0]);
    }
}
#[test]
fn changed_archive_cannot_pass_the_original_whole_digest() {
    let data = data(); let mut changed = data.clone(); changed[PIECE + 3] ^= 1;
    let mut first = response(200, data.len(), 0, &data); first.cut = PIECE + 1;
    let mut p = peer(vec![first, response(206, data.len(), PIECE, &changed)]);
    assert_eq!(run(&mut p, data.len() as u64, 100_000), Ok(()));
    assert_ne!(digest(&p.target.data), digest(&data), "gateway commit still must check the original digest");
}
#[test]
fn failed_or_ambiguous_gateway_write_never_retries_or_counts_unconfirmed_bytes() {
    for ambiguous in [false, true] {
        let data = data(); let mut p = peer(vec![response(200, data.len(), 0, &data)]);
        p.target.fail_at = Some(PIECE as u64); p.target.ambiguous = ambiguous;
        let failed = run(&mut p, data.len() as u64, 100_000).unwrap_err();
        assert_eq!(failed.offset, PIECE as u64); assert_eq!(failed.attempts, 1);
        assert_eq!(failed.error.cause, Cause::Gateway(session::Failure::Io)); assert!(p.waits.is_empty());
    }
}
#[test]
fn five_transport_attempts_are_the_limit_even_with_no_progress() {
    let data = data();
    let mut p = peer((0..ATTEMPTS).map(|_| { let mut r = response(200, data.len(), 0, &data); r.cut = 1; r }).collect());
    let failed = run(&mut p, data.len() as u64, 100_000).unwrap_err();
    assert_eq!(failed.attempts, 5); assert_eq!(failed.offset, 0);
    assert_eq!(p.time.now.get(), 15_000); assert_eq!(p.offsets.len(), 5);
}
#[test]
fn fifteen_second_body_pause_is_allowed_but_deadline_is_not_reset() {
    let data = data(); let mut r = response(200, data.len(), 0, &data); r.delay = 15_000;
    let mut p = peer(vec![r]); assert_eq!(run(&mut p, data.len() as u64, 20_000), Ok(()));
    let mut r = response(200, data.len(), 0, &data); r.delay = 15_000;
    let mut p = peer(vec![r]); let f = run(&mut p, data.len() as u64, 12_000).unwrap_err();
    assert_eq!(f.error.cause, Cause::Deadline); assert_eq!(p.time.now.get(), 12_000); assert_eq!(f.offset, 0);
}
#[test]
fn body_idle_timeout_is_sixty_seconds_then_new_connection_resumes() {
    let data = data(); let mut r = response(200, data.len(), 0, &data); r.delay = 60_001;
    let mut p = peer(vec![r, response(200, data.len(), 0, &data)]);
    assert_eq!(run(&mut p, data.len() as u64, 70_000), Ok(())); assert_eq!(p.time.now.get(), 61_000);
}
#[test]
fn backoff_cannot_extend_command_term() {
    let data = data(); let mut r = response(200, data.len(), 0, &data); r.cut = 1;
    let mut p = peer(vec![r]); let f = run(&mut p, data.len() as u64, 500).unwrap_err();
    assert_eq!(f.error.cause, Cause::Deadline); assert_eq!(p.time.now.get(), 500); assert_eq!(p.offsets.len(), 1);
}
#[test]
fn stop_notice_prevents_any_request() {
    let mut p = peer(vec![]); p.time.stop.set(true);
    assert_eq!(run(&mut p, 10, 1000).unwrap_err().error.cause, Cause::Interrupted); assert!(p.offsets.is_empty());
}
#[test]
fn headers_keep_short_idle_and_original_deadline() {
    let l = Limits { idle_ms: REQUEST_MS, deadline_ms: 30_000 };
    assert_eq!(l.until(1), 10_001); assert_eq!(l.until(29_999), 30_000);
    assert_eq!(Limits { idle_ms: BODY_MS, deadline_ms: 30_000 }.until(1), 30_000);
}

#[test]
fn empty_file_still_validates_a_200_zero_length_response() {
    let mut p = peer(vec![response(200, 0, 0, &[])]);
    assert_eq!(run(&mut p, 0, 1000), Ok(()));
    assert_eq!(p.offsets, [0]); assert!(p.target.writes.is_empty());
}
#[test]
fn expired_or_cancelled_blocking_gateway_write_stops_after_its_ack() {
    for stop in [false, true] {
        let data = data(); let mut p = peer(vec![response(200, data.len(), 0, &data)]);
        p.target.after = Some((p.time.clone(), if stop { 1 } else { 1000 }, stop));
        let f = run(&mut p, data.len() as u64, 1000).unwrap_err();
        assert_eq!(f.error.phase, Phase::Write);
        assert_eq!(f.error.cause, if stop { Cause::Interrupted } else { Cause::Deadline });
        assert_eq!(f.offset, PIECE as u64); assert_eq!(p.target.writes, [0]); assert!(p.waits.is_empty());
    }
}
#[test]
fn cancelled_receive_cannot_publish_its_bytes() {
    let data = data(); let mut r = response(200, data.len(), 0, &data); r.stop_body = true;
    let mut p = peer(vec![r]); let f = run(&mut p, data.len() as u64, 1000).unwrap_err();
    assert_eq!(f.error.cause, Cause::Interrupted); assert_eq!(f.offset, 0); assert!(p.target.writes.is_empty());
}
#[test]
fn blocking_head_obeys_short_idle_and_the_original_command_deadline() {
    let data = data(); let mut r = response(200, data.len(), 0, &data); r.head_delay = 15_000;
    let mut p = peer(vec![r, response(200, data.len(), 0, &data)]);
    assert_eq!(run(&mut p, data.len() as u64, 20_000), Ok(())); assert_eq!(p.time.now.get(), 11_000);
    let mut r = response(200, data.len(), 0, &data); r.head_delay = 15_000;
    let mut p = peer(vec![r]); let f = run(&mut p, data.len() as u64, 5000).unwrap_err();
    assert_eq!((f.error.phase, f.error.cause), (Phase::Head, Cause::Deadline)); assert_eq!(p.offsets, [0]);
}
#[test]
fn a_clock_that_moves_backwards_after_a_write_is_terminal() {
    let data = data(); let mut p = peer(vec![response(200, data.len(), 0, &data)]); p.time.now.set(50);
    p.target.after = Some((p.time.clone(), 49, false));
    assert_eq!(run(&mut p, data.len() as u64, 1000).unwrap_err().error.cause, Cause::Clock);
    assert_eq!(p.target.writes, [0]);
}
#[test]
fn connection_outages_cannot_renew_the_execution_budget() {
    struct Offline { time: Time, connects: Vec<u64> }
    impl Clock for Offline {
        fn now_ms(&self) -> u64 { self.time.now.get() }
        fn interrupted(&self) -> bool { false }
    }
    impl incoming::Peer for Offline {
        fn attempt(&mut self, t: &mut Transfer) -> Result<(), Error> {
            self.connects.push(self.now_ms());
            self.time.now.set((self.now_ms() + REQUEST_MS).min(t.deadline()));
            t.check(self, Phase::Connect)?;
            Err(Error::http(Phase::Connect, http::Error::Transport))
        }
        fn pause(&mut self, ms: u64) { self.time.now.set(self.now_ms() + ms); }
        fn retry(&mut self, _: u8, _: u64, _: Error) {}
    }
    let mut p = Offline { time: Time::default(), connects: vec![] };
    let f = run(&mut p, 1, 15_000).unwrap_err();
    assert_eq!(p.connects, [0, 11_000]); assert_eq!(p.now_ms(), 15_000);
    assert_eq!(f.error.cause, Cause::Deadline); assert_eq!(f.offset, 0);
}
