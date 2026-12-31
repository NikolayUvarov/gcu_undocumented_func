//! Host tests of the threads that hold a driver's `wait` for a service's loop (libmind's held_wait, 205-NET-0146), over a small
//! endpoint, reply and word wait of the host's own.
extern crate alloc;
#[path = "../libmind/src/held_wait.rs"]
#[allow(dead_code)]
mod held_wait;

mod abi { pub const CAP_WRITE: u8 = 2; }
mod sys { #[derive(Clone, Copy, Debug, PartialEq)] pub enum Error { Peer } pub type Result<T> = core::result::Result<T, Error>; }
mod time {
    thread_local! { pub static NOW: std::cell::Cell<u64> = const { std::cell::Cell::new(1) }; }
    /// The loop's clock, which each test turns itself.
    pub fn monotonic_ns() -> u64 { NOW.get() }
    pub fn sleep(ms: usize) -> usize { std::thread::sleep(std::time::Duration::from_millis(ms as u64)); 0 }
}
mod thread {
    use std::sync::atomic::{AtomicU32, Ordering};
    pub fn spawn_with_stack<F: FnOnce() + Send + 'static>(_: usize, f: F) -> crate::sys::Result<std::thread::JoinHandle<()>> { Ok(std::thread::spawn(f)) }
    pub fn futex_wait(word: &AtomicU32, expected: u32, _: u64) -> crate::sys::Result<()> { while word.load(Ordering::Acquire) == expected { crate::time::sleep(1); } Ok(()) }
    pub fn futex_wake(_: &AtomicU32, _: usize) -> crate::sys::Result<usize> { Ok(1) }
}
mod ipc {
    use crate::sys::Result;
    use std::sync::{mpsc, Mutex};
    use std::time::Duration;
    #[derive(Clone, Copy)] pub struct Message { pub data: [usize; 2] }
    impl Message { pub fn new(a: usize, b: usize) -> Self { Self { data: [a, b] } } }
    #[derive(Clone, Copy, Debug)] pub struct Received { pub data: [usize; 2], pub badge: u16 }
    type Call = (Received, mpsc::Sender<[usize; 2]>);
    // Endpoints by number: each test has its own; the replies a loop saved, by slot (1 onwards).
    static CALLS: Mutex<Vec<(usize, Call)>> = Mutex::new(Vec::new());
    static SAVED: Mutex<Vec<Option<mpsc::Sender<[usize; 2]>>>> = Mutex::new(Vec::new());
    thread_local! { static LAST: std::cell::RefCell<Option<mpsc::Sender<[usize; 2]>>> = const { std::cell::RefCell::new(None) }; }
    // A handle's low 16 bits name the endpoint, the next its badge.
    #[derive(Clone, Copy)] pub struct Endpoint(pub usize);
    pub fn mint_badged(handle: usize, _: u8, badge: u16) -> Result<usize> { if handle == crate::NO_RIGHT { Err(crate::sys::Error::Peer) } else { Ok(handle | (badge as usize) << 16) } }
    impl Endpoint {
        pub fn call(&self, message: &Message, _: usize) -> Result<Received> {
            let (answer, answered) = mpsc::channel();
            CALLS.lock().unwrap().push((self.0 & 0xFFFF, (Received { data: message.data, badge: (self.0 >> 16) as u16 }, answer)));
            answered.recv().map(|data| Received { data, badge: 0 }).map_err(|_| crate::sys::Error::Peer)
        }
        // The loop's receive: a call that comes within `ms`.
        pub fn recv(&self, ms: u64) -> Option<Received> {
            for _ in 0..ms {
                let mut calls = CALLS.lock().unwrap();
                if let Some(at) = calls.iter().position(|(endpoint, _)| *endpoint == self.0) {
                    let (_, (request, answer)) = calls.remove(at);
                    LAST.with(|last| *last.borrow_mut() = Some(answer));
                    return Some(request);
                }
                drop(calls);
                std::thread::sleep(Duration::from_millis(1));
            }
            None
        }
    }
    pub fn save_reply() -> Result<usize> { let mut saved = SAVED.lock().unwrap(); saved.push(LAST.with(|last| last.borrow_mut().take())); Ok(saved.len()) }
    pub fn reply_saved(slot: usize, message: &Message) -> Result<()> { SAVED.lock().unwrap()[slot - 1].take().unwrap().send(message.data).map_err(|_| crate::sys::Error::Peer) }
}

use held_wait::{after, HeldWaits, Rate, ALONE_MS, BUSY, EMPTY_RUN, LOOK_MS, PAUSE_MS, STAYS, STREAM, WINDOW_MS};
use ipc::{Endpoint, Received};
use std::sync::atomic::{AtomicUsize, Ordering};
const LOOP: u16 = 0xFFFD;
const NO_RIGHT: usize = 9;
const CLIENT: Received = Received { data: [2, 0], badge: 0 };

#[test]
fn only_a_call_with_the_loops_own_badge_is_a_wake() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(1);
    let mut waits = HeldWaits::<3>::new(service, LOOP, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true });
    waits.want(2, true).unwrap();
    let wake = service.recv(2000).unwrap();
    assert_eq!((wake.badge, wake.data[0]), (LOOP, 2));
    // A client that says the same words has another badge, or none.
    for badge in [0, 1, LOOP - 1, LOOP + 1] { assert!(!waits.take(&Received { badge, ..wake })); }
    assert!(!waits.held(2));
    assert!(waits.take(&wake) && waits.held(2) && !waits.held(0));
    assert_eq!(waits.wakes, [0, 0, 1]);
}

#[test]
fn a_service_that_may_not_badge_its_endpoint_is_told_so_once() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(NO_RIGHT);
    let mut waits = HeldWaits::<1>::new(service, LOOP, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true });
    assert_eq!((waits.want(0, true), waits.want(0, true)), (Err(sys::Error::Peer), Ok(())));
    assert!(service.recv(40).is_none() && !waits.held(0));
    assert_eq!(WAITS.load(Ordering::SeqCst), 0);
}

#[test]
fn a_driver_passed_over_is_not_waited_for_again_until_it_is_read() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(2);
    let mut waits = HeldWaits::<1>::new(service, LOOP, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true });
    waits.want(0, true).unwrap();
    assert!(waits.take(&service.recv(2000).unwrap()));
    // The driver still says that a frame waits, and the loop has no budget for it: nothing comes meanwhile.
    assert!(service.recv(60).is_none());
    assert_eq!(WAITS.load(Ordering::SeqCst), 1);
    waits.read(0, true);
    assert!(!waits.held(0));
    assert!(waits.take(&service.recv(2000).unwrap()));
    assert_eq!(WAITS.load(Ordering::SeqCst), 2);
    // Read without a wake to answer: nothing to do.
    waits.read(0, true); waits.read(0, true);
}

#[test]
fn a_driver_out_of_use_is_not_waited_for() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(3);
    let mut waits = HeldWaits::<2>::new(service, LOOP, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true });
    waits.want(1, false).unwrap();
    assert!(service.recv(40).is_none());
    waits.want(1, true).unwrap(); waits.want(1, true).unwrap();
    assert!(waits.take(&service.recv(2000).unwrap()));
    waits.want(1, false).unwrap();
    waits.read(1, true);
    assert!(service.recv(60).is_none(), "its thread waits for nothing once the card is gone");
    assert_eq!(WAITS.load(Ordering::SeqCst), 1);
    waits.want(1, true).unwrap();
    assert!(service.recv(2000).is_some(), "and waits again when it is back");
}

#[test]
fn a_wait_that_fails_is_tried_at_the_loops_own_period() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(4);
    let mut waits = HeldWaits::<1>::new(service, LOOP, |_| { WAITS.fetch_add(1, Ordering::SeqCst); false });
    waits.want(0, true).unwrap();
    assert!(service.recv(200).is_none());
    let tries = WAITS.load(Ordering::SeqCst);
    assert!(tries >= 2 && tries <= 1 + 400 / PAUSE_MS, "{tries} tries");
}

#[test]
fn wakes_that_bring_nothing_end_in_a_pause() {
    let mut empty = 0;
    for n in 1..=EMPTY_RUN { let (pause, next) = after(false, empty); assert_eq!(pause, n == EMPTY_RUN); empty = next; }
    assert_eq!(empty, 0);
    assert_eq!(after(false, 1), (false, 2));
    assert_eq!(after(true, 3), (false, 0), "one that brought something starts the count anew");
}

#[test]
fn a_loop_busy_with_its_clients_keeps_the_thread_until_they_stop() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(8);
    let mut waits = HeldWaits::<1>::new(service, LOOP, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true }).keeping();
    waits.want(0, true).unwrap();
    let waited = |ns: u64| time::NOW.set(time::NOW.get() + ns);
    // One request between two wakes, however soon; or many, and a loop that then waited a millisecond: the thread is let go.
    for (requests, ns) in [(BUSY - 1, 10), (9, LOOK_MS as u64 * 1_000_000)] {
        for _ in 0..requests { assert!(!waits.take(&CLIENT)); }
        assert_eq!(waits.period(10, time::NOW.get()), 10);
        waited(ns);
        assert!(waits.take(&service.recv(2000).unwrap()));
        assert_eq!(waits.period(10, time::NOW.get()), 10);
        waits.read(0, true);
        assert!(!waits.held(0));
    }
    // Two, and the wake finds the loop waiting for less: the thread stays, though the driver is read again and again, and the loop
    // looks by itself after a millisecond.
    for _ in 0..BUSY { assert!(!waits.take(&CLIENT)); }
    waits.period(10, time::NOW.get());
    waited(999_999);
    assert!(waits.take(&service.recv(2000).unwrap()));
    for brought in [true, false, false] { waits.read(0, brought); assert!(waits.held(0)); assert!(!waits.take(&CLIENT)); assert_eq!(waits.period(10, time::NOW.get()), LOOK_MS); }
    let held = WAITS.load(Ordering::SeqCst);
    assert!(service.recv(40).is_none());
    assert_eq!(WAITS.load(Ordering::SeqCst), held);
    // A period without a request: the next read lets it go, whatever that one brought.
    waits.quiet();
    assert_eq!(waits.period(10, time::NOW.get()), 10);
    waits.read(0, false);
    assert!(!waits.held(0) && waits.take(&service.recv(2000).unwrap()));
}

#[test]
fn a_loop_that_does_not_keep_answers_every_wake_it_has_read() {
    let service = Endpoint(5);
    let mut waits = HeldWaits::<1>::new(service, LOOP, |_| true);
    waits.want(0, true).unwrap();
    for _ in 0..9 { assert!(!waits.take(&CLIENT)); }
    assert!(waits.take(&service.recv(2000).unwrap()));
    waits.read(0, true);
    assert!(!waits.held(0));
}

/// Frames come every `apart` us, and the loop reads them at once, or a millisecond after its last look while it keeps the thread; the share
/// of a second it kept it, in percent, and how many frames it read.
fn kept(apart: u64, talk: bool) -> (u64, u64) {
    let (mut rate, mut now, mut next, mut kept, mut frames) = (Rate::default(), 1_000_000_000u64, 1_000_000_000u64, 0, 0);
    while now < 2_000_000_000 {
        let before = now;
        now = if rate.streams { now + LOOK_MS as u64 * 1_000_000 } else { next.max(now + 1_000) };
        let mut got = 0;
        // In a talk the next frame comes only so long after the last one was read, and each is answered; in a stream they come by themselves.
        if talk { if next <= now { got = 2; next = now + apart * 1_000; } } else { while next <= now { got += 1; next += apart * 1_000; } }
        if rate.streams { kept += now - before; }
        frames += got as u64;
        rate.add(now, got);
    }
    (kept / 10_000_000, frames)
}

#[test]
fn a_stream_keeps_the_thread_and_a_talk_does_not() {
    // Full frames at 100 Mbit/s and at 1 Gbit/s, and a slow machine's 2600 a second.
    for apart in [123, 12, 385] { let (share, frames) = kept(apart, false); assert!(share >= 95, "{apart} us apart: {share} %"); assert!(frames >= 990_000 / apart); }
    // A frame every 600 us or more is none.
    for apart in [600, 5_000] { assert_eq!(kept(apart, false).0, 0, "{apart} us apart"); }
    // Question and answer, however quick the peer: found out within a window, tried again every ALONE_MS at most.
    for apart in [50, 350, 900] {
        let (share, frames) = kept(apart, true);
        assert!(share <= 100 * 2 * WINDOW_MS / ALONE_MS, "{apart} us: {share} %");
        assert!(frames / 2 >= 850_000 / (apart + 1), "{apart} us: {} exchanges", frames / 2);
    }
}

#[test]
fn frames_of_a_long_wait_are_no_stream() {
    let mut rate = Rate::default();
    for n in 1..100u64 { rate.add(n * 100_000_000, 100); assert!(!rate.streams, "{n}"); }
}

#[test]
fn the_loop_looks_by_itself_through_a_stream_and_lets_the_thread_go_after_it() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(10);
    let mut waits = HeldWaits::<1>::new(service, LOOP, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true }).keeping();
    waits.want(0, true).unwrap();
    let mut now = 1_000_000_000;
    waits.moved(0, 0, now);
    now += WINDOW_MS * 1_000_000;
    waits.moved(0, STREAM, now);
    // No thread waits in the loop's call yet: nothing is kept, and the loop waits its own period.
    assert_eq!(waits.period(10, now), 10);
    assert!(waits.take(&service.recv(2000).unwrap()));
    for _ in 0..20 {
        now += LOOK_MS as u64 * 1_000_000;
        waits.moved(0, STAYS.div_ceil(WINDOW_MS as u32), now); waits.read(0, true);
        assert!(waits.held(0));
        assert_eq!(waits.period(10, now), LOOK_MS);
        waits.quiet();
    }
    assert_eq!(WAITS.load(Ordering::SeqCst), 1);
    now += WINDOW_MS * 1_000_000;
    waits.moved(0, 1, now); waits.read(0, true);
    assert!(!waits.held(0));
    assert_eq!(waits.period(10, now), 10);
    assert!(service.recv(2000).is_some(), "and its thread waits in the driver again");
}
