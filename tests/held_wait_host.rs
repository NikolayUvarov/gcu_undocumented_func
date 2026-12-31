//! Host tests of the threads that hold a driver's `wait` for a service's loop (libmind's held_wait, 205-NET-0146), over a small
//! endpoint, reply and word wait of the host's own.
extern crate alloc;
#[path = "../libmind/src/held_wait.rs"]
#[allow(dead_code)]
mod held_wait;

mod sys { #[derive(Debug, PartialEq)] pub enum Error { Peer } pub type Result<T> = core::result::Result<T, Error>; }
mod process { pub fn own_pid() -> crate::sys::Result<u64> { Ok(crate::OWN) } }
mod time { pub fn sleep(ms: usize) -> usize { std::thread::sleep(std::time::Duration::from_millis(ms as u64)); 0 } }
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
    #[derive(Clone, Copy, Debug)] pub struct Received { pub data: [usize; 2], pub sender: u64, pub is_call: bool, pub irq: Option<usize> }
    type Call = (Received, mpsc::Sender<[usize; 2]>);
    // Endpoints by number: each test has its own; the replies a loop saved, by slot (1 onwards).
    static CALLS: Mutex<Vec<(usize, Call)>> = Mutex::new(Vec::new());
    static SAVED: Mutex<Vec<Option<mpsc::Sender<[usize; 2]>>>> = Mutex::new(Vec::new());
    thread_local! { static LAST: std::cell::RefCell<Option<mpsc::Sender<[usize; 2]>>> = const { std::cell::RefCell::new(None) }; }
    #[derive(Clone, Copy)] pub struct Endpoint(pub usize);
    impl Endpoint {
        pub fn call(&self, message: &Message, _: usize) -> Result<Received> {
            let (answer, answered) = mpsc::channel();
            CALLS.lock().unwrap().push((self.0, (Received { data: message.data, sender: crate::OWN, is_call: true, irq: None }, answer)));
            answered.recv().map(|data| Received { data, sender: crate::OWN, is_call: false, irq: None }).map_err(|_| crate::sys::Error::Peer)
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

use held_wait::{after, source, HeldWaits, EMPTY_RUN, PAUSE_MS};
use ipc::{Endpoint, Received};
use std::sync::atomic::{AtomicUsize, Ordering};
const OWN: u64 = 77;

#[test]
fn only_a_call_of_the_service_itself_is_a_wake() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let mut waits = HeldWaits::<3>::new(Endpoint(1), |_| { WAITS.fetch_add(1, Ordering::SeqCst); true });
    waits.want(2, true).unwrap();
    let wake = Endpoint(1).recv(2000).unwrap();
    assert_eq!(source(&wake, OWN, 3), Some(2));
    // The same words from a client, whatever they say, are its request.
    assert_eq!(source(&Received { sender: 78, ..wake }, OWN, 3), None);
    assert_eq!(source(&Received { is_call: false, ..wake }, OWN, 3), None);
    assert_eq!(source(&Received { irq: Some(5), ..wake }, OWN, 3), None);
    assert_eq!(source(&Received { data: [wake.data[0] + 1, 2], ..wake }, OWN, 3), None);
    assert_eq!(source(&Received { data: [wake.data[0], 3], ..wake }, OWN, 3), None);
    // A service that could not learn its own PID takes none.
    assert_eq!(source(&Received { sender: 0, ..wake }, 0, 3), None);
    assert!(waits.take(&wake) && waits.held(2) && !waits.held(0));
    assert_eq!(waits.wakes, [0, 0, 1]);
}

#[test]
fn a_driver_passed_over_is_not_waited_for_again_until_it_is_read() {
    static WAITS: AtomicUsize = AtomicUsize::new(0);
    let service = Endpoint(2);
    let mut waits = HeldWaits::<1>::new(service, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true });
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
    let mut waits = HeldWaits::<2>::new(service, |_| { WAITS.fetch_add(1, Ordering::SeqCst); true });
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
    let mut waits = HeldWaits::<1>::new(service, |_| { WAITS.fetch_add(1, Ordering::SeqCst); false });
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
