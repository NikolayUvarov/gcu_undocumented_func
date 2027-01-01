//! Host tests of the threads that make the cameras' frames pictures beside the gateway's loop (video_gw's beside, 158-DRV-0203),
//! over pages, threads and a word wait of the host's own.
extern crate alloc;
extern crate self as mind;
#[path = "../video_gw/src/beside.rs"]
mod beside;
use beside::{Job, Threads};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub mod mem {
    /// A job's pages: a picture's value, and how many of them there are.
    pub struct Pages(pub u32, pub std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl Drop for Pages { fn drop(&mut self) { self.1.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); } }
}
pub mod thread {
    use std::sync::atomic::{AtomicU32, Ordering};
    thread_local! { pub static NONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; pub static STARTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
    pub fn spawn_with_stack<F: FnOnce() + Send + 'static>(_: usize, f: F) -> Result<std::thread::JoinHandle<()>, ()> {
        if NONE.get() { return Err(()); }
        STARTED.set(STARTED.get() + 1);
        Ok(std::thread::spawn(f))
    }
    pub fn futex_wait(word: &AtomicU32, expected: u32, _: u64) -> Result<(), ()> { while word.load(Ordering::Acquire) == expected { std::thread::sleep(std::time::Duration::from_micros(200)); } Ok(()) }
    pub fn futex_wake(_: &AtomicU32, _: usize) -> Result<usize, ()> { Ok(1) }
}

// The gates of the jobs, by their first byte: a picture is made once its gate is open. The frame's second byte is the picture.
static GATES: [AtomicU32; 16] = [const { AtomicU32::new(0) }; 16];
fn make(job: &mut Job) {
    let gate = &GATES[job.copy[0] as usize];
    while gate.load(Ordering::Acquire) == 0 { std::thread::sleep(Duration::from_micros(200)); }
    job.pixels.0 = job.copy[1] as u32;
    (job.made, job.took_ns) = (if job.copy[1] == 0 { Err("not a picture") } else { Ok(()) }, 1);
}
fn job(gate: u8, picture: u8, pages: &std::sync::Arc<AtomicUsize>) -> Job {
    pages.fetch_add(1, Ordering::SeqCst);
    Job { copy: vec![gate, picture], size: (2, 1), pixels: mem::Pages(0, pages.clone()), width: 2, height: 1, made: Ok(()), took_ns: 0 }
}
fn open(gate: u8) { GATES[gate as usize].store(1, Ordering::Release); }
fn taken(threads: &mut Threads, number: u32) -> Job {
    let began = Instant::now();
    loop {
        if let Some(job) = threads.take(number) { return job; }
        assert!(began.elapsed() < Duration::from_secs(20), "job {number} is not done");
        std::thread::sleep(Duration::from_micros(200));
    }
}

#[test]
fn two_at_once_and_the_later_one_done_first() {
    let pages = Default::default();
    let mut threads = Threads::new(2, make);
    let (Ok(a), Ok(b)) = (threads.give(job(0, 7, &pages)), threads.give(job(1, 9, &pages))) else { panic!("a thread was missing") };
    assert!(a != b && threads.full() && thread::STARTED.get() == 2);
    assert!(threads.take(a).is_none() && threads.take(b).is_none(), "a picture not made yet was given");
    open(1);
    let second = taken(&mut threads, b);
    assert_eq!((second.pixels.0, second.made, second.copy), (9, Ok(()), vec![1, 9]));
    assert!(!threads.full() && threads.take(a).is_none() && threads.take(b).is_none(), "a picture was given twice, or the other's");
    open(0);
    assert_eq!(taken(&mut threads, a).pixels.0, 7);
}

#[test]
fn a_job_waits_for_a_thread_and_the_threads_are_kept() {
    let pages = Default::default();
    let mut threads = Threads::new(1, make);
    assert!(!threads.full());
    let Ok(first) = threads.give(job(2, 1, &pages)) else { panic!("no thread") };
    let back = threads.give(job(3, 2, &pages)).err().expect("two jobs on one thread");
    assert_eq!(back.copy, [3, 2], "the job came back changed");
    open(2); open(3);
    taken(&mut threads, first);
    for picture in 1..50 { let Ok(number) = threads.give(job(3, picture, &pages)) else { panic!("the thread is not free") }; assert_eq!(taken(&mut threads, number).pixels.0, picture as u32); }
    assert_eq!(thread::STARTED.get(), 1, "a thread was started for each job");
}

#[test]
fn a_frame_that_is_no_picture_is_told() {
    let pages = Default::default();
    let mut threads = Threads::new(1, make);
    open(4);
    let Ok(number) = threads.give(job(4, 0, &pages)) else { panic!("no thread") };
    assert_eq!(taken(&mut threads, number).made, Err("not a picture"));
    let Ok(number) = threads.give(job(4, 5, &pages)) else { panic!("the thread did not outlive it") };
    assert_eq!(taken(&mut threads, number).made, Ok(()));
}

// The stream of a job in work closes: its pages go once the thread is done, and the thread takes the next job.
#[test]
fn a_closed_streams_job_is_dropped_when_done() {
    let pages: std::sync::Arc<AtomicUsize> = Default::default();
    let mut threads = Threads::new(1, make);
    let Ok(closed) = threads.give(job(5, 1, &pages)) else { panic!("no thread") };
    threads.sweep(|_| false);
    assert!(pages.load(Ordering::SeqCst) == 1 && threads.full(), "the pages were taken from under the thread");
    open(5);
    let began = Instant::now();
    while threads.full() { assert!(began.elapsed() < Duration::from_secs(20)); threads.sweep(|_| false); }
    assert!(pages.load(Ordering::SeqCst) == 0 && threads.take(closed).is_none());
    let Ok(next) = threads.give(job(5, 2, &pages)) else { panic!("the thread is not free") };
    let began = Instant::now();
    while began.elapsed() < Duration::from_millis(20) { threads.sweep(|number| number == next); }
    assert_eq!(taken(&mut threads, next).pixels.0, 2, "a job that was waited for was dropped");
}

#[test]
fn no_thread_gives_the_job_back() {
    let pages = Default::default();
    let mut threads = Threads::new(2, make);
    open(6);
    thread::NONE.set(true);
    assert_eq!(threads.give(job(6, 3, &pages)).err().expect("a thread that could not be started").copy, [6, 3]);
    assert!(!threads.full(), "the next frame does not ask again");
    thread::NONE.set(false);
    let Ok(number) = threads.give(job(6, 3, &pages)) else { panic!("no thread") };
    assert_eq!(taken(&mut threads, number).pixels.0, 3);
}
