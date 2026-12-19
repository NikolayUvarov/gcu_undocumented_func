//! Heartbeats while the session is held in a long action (801-EFF-0039): a worker with its own TLS session on a copy of
//! the session's flow sends the session's last heartbeat body every `HEARTBEAT_MS`, so a download, a gateway write or
//! an update's staging never silences the agent. It sends only while the session says it is in such an action and its
//! progress is fresh (`STALL_MS`), so a hung session is not shown alive; never after the session's stop; and it holds no
//! journal, gateway, update or file client. A request of its still on the way when the session stops is ended with the
//! worker (`workers::Pool::end_beat`), so none follows the session's `shutting_down`.
//!
//! The session and the worker share `PAGE_BYTES`: words at the start, then the connection's settings, then the body.
use alloc::vec::Vec;
use core::sync::atomic::{fence, AtomicUsize, Ordering::{Relaxed, SeqCst}};
use mind::mem::Mapping;

pub const PAGE_BYTES: usize = 8192;
/// The worker's slot for the shared page.
pub const PAGE_SLOT: usize = 11;
/// With no progress for this long the session is taken as held, and the worker sends no more.
pub const STALL_MS: u64 = 60_000;

const ACTIVE: usize = 0; // 1 while the session is in a long action
const STOP: usize = 1; // 1 once the session stops: the worker sends nothing more and ends
const FLIGHT: usize = 2; // 1 while the worker's request is on the way
const SEQ: usize = 3; // the body's version, odd while the session writes it
const LEN: usize = 4; // the body's length
const PROGRESS: usize = 5; // the session's last progress, ms of uptime
const SENT: usize = 6; // the worker's last attempt, ms of uptime
const OK: usize = 7; // the worker's last accepted heartbeat, ms of uptime
const COUNT: usize = 8; // the worker's accepted heartbeats
const STATUS: usize = 9; // the worker's last HTTP status (0: no answer)
const CONF_AT: usize = 128;
use effector::beat_settings::CONF_MAX;
pub use effector::beat_settings::Settings;
const BODY_AT: usize = CONF_AT + CONF_MAX;
pub const BODY_MAX: usize = PAGE_BYTES - BODY_AT;

// The page as the session maps it; 0 until the worker starts.
static AT: AtomicUsize = AtomicUsize::new(0);

fn word_at(base: usize, i: usize) -> *mut u64 { (base as *mut u64).wrapping_add(i) }
fn read(base: usize, i: usize) -> u64 { unsafe { word_at(base, i).read_volatile() } }
fn write(base: usize, i: usize, v: u64) { unsafe { word_at(base, i).write_volatile(v) } }

/// What the worker last did, for the session's log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report { pub accepted: u64, pub status: u16 }

/// The session's side.
pub mod session {
    use super::*;

    /// A fresh page: its words zero, the settings in place. The caller shares it with the worker.
    pub fn prepare(base: usize, settings: &[u8]) {
        for i in 0..CONF_AT / 8 { write(base, i, 0); }
        let n = settings.len().min(CONF_MAX);
        unsafe { core::ptr::copy_nonoverlapping(settings.as_ptr(), (base + CONF_AT) as *mut u8, n); }
    }

    /// The worker runs: the page is the session's to write from now on.
    pub fn started(base: usize) { AT.store(base, Relaxed); }

    fn base() -> Option<usize> { match AT.load(Relaxed) { 0 => None, b => Some(b) } }

    /// The body the worker sends while the session is held, replaced whole (a reader retries a torn copy).
    pub fn body(json: &[u8]) {
        let Some(b) = base() else { return };
        if json.len() > BODY_MAX { return; }
        let seq = read(b, SEQ);
        write(b, SEQ, seq | 1);
        unsafe { core::ptr::copy_nonoverlapping(json.as_ptr(), (b + BODY_AT) as *mut u8, json.len()); }
        write(b, LEN, json.len() as u64);
        write(b, SEQ, (seq | 1) + 1);
    }

    /// The session goes into a long action (`true`) or comes out of it; whether it was in one.
    pub fn active(on: bool) -> bool {
        let Some(b) = base() else { return false };
        if on { write(b, PROGRESS, crate::now() as u64); }
        let was = read(b, ACTIVE) != 0;
        write(b, ACTIVE, on as u64);
        was
    }

    /// The session moved: bytes came or went, or a gateway call answered.
    pub fn progress() { if let Some(b) = base() { write(b, PROGRESS, crate::now() as u64); } }

    /// The session's `shutting_down` before a restart it knows of: the worker starts no request in this action.
    /// Whether none is on the way; if one is, the caller ends the worker before its own heartbeat.
    pub fn quiet() -> bool {
        let Some(b) = base() else { return true };
        write(b, ACTIVE, 0);
        // Paired with the worker's: either it sees the word, or this sees its request on the way.
        fence(SeqCst);
        read(b, FLIGHT) == 0
    }

    /// The session stops: the worker starts no request after this. Whether none is on the way; if one is, the caller
    /// ends the worker before its own last heartbeat.
    pub fn stop() -> bool {
        let Some(b) = base() else { return true };
        write(b, STOP, 1);
        write(b, ACTIVE, 0);
        fence(SeqCst);
        read(b, FLIGHT) == 0
    }

    pub fn report() -> Report {
        let Some(b) = base() else { return Report::default() };
        Report { accepted: read(b, COUNT), status: read(b, STATUS) as u16 }
    }
}

/// The worker: until the session stops, sends the body every `HEARTBEAT_MS` while the session is held and moving.
pub fn worker() {
    let Ok(page) = Mapping::new(PAGE_SLOT) else { return };
    let b = page.as_ptr::<u8>() as usize;
    let conf = unsafe { core::slice::from_raw_parts((b + CONF_AT) as *const u8, CONF_MAX) };
    let Some(settings) = Settings::decode(conf) else { return };
    let mut link: Option<crate::beat_link::Open> = None;
    let mut retry_at = 0u64;
    loop {
        if read(b, STOP) != 0 { return; }
        let now = crate::now() as u64;
        let held = read(b, ACTIVE) != 0 && now.saturating_sub(read(b, PROGRESS)) < STALL_MS;
        if !held { link = None; mind::time::sleep(200); continue; }
        if now.saturating_sub(read(b, SENT)) < effector::session::HEARTBEAT_MS || now < retry_at { mind::time::sleep(50); continue; }
        // On the way from here: the session's stop reads this word and ends the worker, so none follows its last.
        write(b, FLIGHT, 1);
        fence(SeqCst);
        if read(b, STOP) != 0 { write(b, FLIGHT, 0); return; }
        if read(b, ACTIVE) == 0 { write(b, FLIGHT, 0); continue; }
        let Some(body) = copy_body(b) else { write(b, FLIGHT, 0); mind::time::sleep(20); continue; };
        write(b, SENT, now);
        let status = crate::beat_link::send(&mut link, &settings, &body);
        write(b, STATUS, status.unwrap_or(0) as u64);
        if status == Some(200) { write(b, OK, crate::now() as u64); write(b, COUNT, read(b, COUNT) + 1); }
        else { link = None; retry_at = crate::now() as u64 + 2000; }
        write(b, FLIGHT, 0);
    }
}

// The body as the session last wrote it whole; None while it writes.
fn copy_body(b: usize) -> Option<Vec<u8>> {
    let seq = read(b, SEQ);
    if seq & 1 == 1 || seq == 0 { return None; }
    let n = (read(b, LEN) as usize).min(BODY_MAX);
    let mut out = alloc::vec![0u8; n];
    unsafe { core::ptr::copy_nonoverlapping((b + BODY_AT) as *const u8, out.as_mut_ptr(), n); }
    (read(b, SEQ) == seq).then_some(out)
}
