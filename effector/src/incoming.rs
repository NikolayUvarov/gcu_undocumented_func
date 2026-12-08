//! Bounded incoming transfers; only a gateway-confirmed write advances a resumed request (801-EFF-0037).
use alloc::{format, vec::Vec};
use core::cell::Cell;
use crate::{http, session};

pub const PIECE: usize = 32768;
pub const REQUEST_MS: u64 = 10_000;
pub const BODY_MS: u64 = 60_000;
pub const ATTEMPTS: u8 = 5;

#[derive(Clone, Copy, Debug)]
pub struct Limits { pub idle_ms: u64, pub deadline_ms: u64 }
impl Limits {
    pub const REQUEST: Self = Self { idle_ms: REQUEST_MS, deadline_ms: u64::MAX };
    pub fn until(self, now: u64) -> u64 { now.saturating_add(self.idle_ms).min(self.deadline_ms) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Connect, Head, Body, Write, Wait }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause { Http(http::Error), Gateway(session::Failure), Deadline, Interrupted, Clock }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error { pub phase: Phase, pub cause: Cause }
impl Error {
    pub fn http(phase: Phase, error: http::Error) -> Self { Self { phase, cause: Cause::Http(error) } }
    fn retryable(self) -> bool { matches!(self.cause, Cause::Http(http::Error::Transport | http::Error::Closed)) }
    pub fn failure(self) -> session::Failure {
        match self.cause {
            Cause::Gateway(f) => f,
            Cause::Deadline | Cause::Interrupted => session::Failure::Expired,
            Cause::Http(http::Error::Length | http::Error::Range | http::Error::TooLarge) => session::Failure::Digest,
            _ => session::Failure::Io,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failed { pub error: Error, pub offset: u64, pub attempts: u8 }

pub trait Clock {
    fn now_ms(&self) -> u64;
    fn interrupted(&self) -> bool;
    fn response(&self, _head: &http::Head) {}
}
pub trait Target { fn write(&mut self, offset: u64, bytes: &[u8]) -> Result<(), session::Failure>; }
pub trait Peer: Clock {
    fn attempt(&mut self, transfer: &mut Transfer) -> Result<(), Error>;
    fn pause(&mut self, milliseconds: u64);
    fn retry(&mut self, attempt: u8, offset: u64, error: Error);
}

pub struct Transfer { size: u64, offset: u64, deadline: u64, last: u64 }
impl Transfer {
    pub fn offset(&self) -> u64 { self.offset }
    pub fn deadline(&self) -> u64 { self.deadline }
    pub fn check(&mut self, clock: &impl Clock, phase: Phase) -> Result<(), Error> {
        let now = clock.now_ms();
        let cause = if clock.interrupted() { Some(Cause::Interrupted) }
            else if now < self.last { Some(Cause::Clock) }
            else if now >= self.deadline { Some(Cause::Deadline) } else { None };
        self.last = now;
        cause.map_or(Ok(()), |cause| Err(Error { phase, cause }))
    }
    fn head(&self, head: &http::Head) -> Result<(), Error> {
        use http::{Encoding, Error as H, Range};
        let fail = |e| Error::http(Phase::Head, e);
        if head.chunked { return Err(fail(H::Chunked)); }
        if head.encoding != Encoding::Identity { return Err(fail(H::Encoding)); }
        if head.length != Some(self.size - self.offset) { return Err(fail(H::Length)); }
        if self.offset == 0 {
            if head.status != 200 { return Err(fail(H::Status(head.status))); }
            if head.range.is_some() { return Err(fail(H::Range)); }
        } else {
            if head.status != 206 { return Err(fail(H::Status(head.status))); }
            if head.range != Some(Range::Bytes { start: self.offset, end: self.size - 1, total: self.size }) {
                return Err(fail(H::Range));
            }
        }
        Ok(())
    }
    fn write(&mut self, bytes: &[u8], target: &mut impl Target, clock: &impl Clock) -> Result<(), Error> {
        self.check(clock, Phase::Write)?;
        target.write(self.offset, bytes).map_err(|f| Error { phase: Phase::Write, cause: Cause::Gateway(f) })?;
        self.offset += bytes.len() as u64;
        self.check(clock, Phase::Write)
    }
}

/// Retries transport loss, with 1/2/4/8-second pauses, inside the original command deadline.
pub fn run(peer: &mut impl Peer, size: u64, deadline: u64) -> Result<(), Failed> {
    let mut transfer = Transfer { size, offset: 0, deadline, last: peer.now_ms() };
    for attempt in 1..=ATTEMPTS {
        let result = transfer.check(peer, Phase::Connect).and_then(|()| peer.attempt(&mut transfer));
        match result {
            Ok(()) => return Ok(()),
            Err(error) => {
                if !error.retryable() || attempt == ATTEMPTS {
                    return Err(Failed { error, offset: transfer.offset, attempts: attempt });
                }
                peer.retry(attempt + 1, transfer.offset, error);
                let until = peer.now_ms().saturating_add(1000 << (attempt - 1)).min(deadline);
                while peer.now_ms() < until {
                    transfer.check(peer, Phase::Wait).map_err(|error| Failed { error, offset: transfer.offset, attempts: attempt })?;
                    peer.pause(until.saturating_sub(peer.now_ms()).min(10));
                }
            }
        }
    }
    unreachable!()
}

/// The production HTTP path; incomplete local pieces are discarded, never counted as gateway acknowledgements.
pub fn receive<T: http::Transport>(connection: &mut http::Connection<T>, url: &http::Url, headers: &[(&str, &str)],
    parser: &mut impl http::Parser, transfer: &mut Transfer, target: &mut impl Target,
    clock: &impl Clock, limits: &Cell<Limits>) -> Result<(), Error> {
    transfer.check(clock, Phase::Head)?;
    limits.set(Limits { idle_ms: REQUEST_MS, deadline_ms: transfer.deadline });
    let range = format!("bytes={}-", transfer.offset);
    let mut headers = headers.to_vec();
    if transfer.offset != 0 { headers.push(("Range", range.as_str())); }
    let response = connection.request(http::Method::Get, url, &headers, None, parser, false);
    transfer.check(clock, Phase::Head)?;
    let mut response = response.map_err(|e| Error::http(Phase::Head, e))?;
    clock.response(&response.head);
    transfer.head(&response.head)?;
    limits.set(Limits { idle_ms: BODY_MS, deadline_ms: transfer.deadline });
    let mut piece = Vec::with_capacity(PIECE);
    let mut buffer = [0u8; 4096];
    loop {
        transfer.check(clock, Phase::Body)?;
        let read = response.read(&mut buffer);
        transfer.check(clock, Phase::Body)?;
        let n = read.map_err(|e| Error::http(Phase::Body, e))?;
        if n == 0 { break; }
        if (piece.len() + n) as u64 > transfer.size - transfer.offset {
            return Err(Error::http(Phase::Body, http::Error::TooLarge));
        }
        let mut data = &buffer[..n];
        while !data.is_empty() {
            let n = data.len().min(PIECE - piece.len());
            piece.extend_from_slice(&data[..n]);
            data = &data[n..];
            if piece.len() == PIECE { transfer.write(&piece, target, clock)?; piece.clear(); }
        }
    }
    if !piece.is_empty() { transfer.write(&piece, target, clock)?; }
    if transfer.offset != transfer.size { return Err(Error::http(Phase::Body, http::Error::Length)); }
    transfer.check(clock, Phase::Body)
}
