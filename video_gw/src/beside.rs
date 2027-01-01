// Frames made pictures by threads of the gateway's, beside its loop (158-DRV-0203): they decode Motion JPEG where no video
// engine does, while the loop takes the cameras' packets, answers the programs and serves the engine. A thread has all it
// works with in its job, so a stream that closes meanwhile takes nothing away from it. The loop looks for what is done: a
// read that waits has it look every millisecond. Host tests: tests/video_gw_beside_host.rs.
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering};
use mind::mem::Pages;
use mind::thread;

const STACK_BYTES: usize = 64 * 1024;

/// A frame's bytes and its size, and pages for its picture of `width` x `height`; once made, what came of it and the time it took.
pub struct Job { pub copy: Vec<u8>, pub size: (usize, usize), pub pixels: Pages, pub width: usize, pub height: usize, pub made: Result<(), &'static str>, pub took_ns: u64 }

// A thread's desk: whose turn it is, and the numbered job, which only that side touches. In the loop's turn a job is done.
struct Desk { turn: AtomicU32, job: UnsafeCell<Option<(u32, Job)>> }
const LOOPS: u32 = 0;
const THREADS: u32 = 1;
unsafe impl Sync for Desk {}

impl Desk {
    // The job's place, in the loop's turn. Only `Threads`, which the loop has alone, calls it.
    #[allow(clippy::mut_from_ref)]
    fn place(&self) -> Option<&mut Option<(u32, Job)>> { (self.turn.load(Ordering::Acquire) == LOOPS).then(|| unsafe { &mut *self.job.get() }) }
}

/// The threads, started as jobs come, `most` of them; `make` makes a job's picture.
pub struct Threads { desks: Vec<Arc<Desk>>, most: usize, number: u32, make: fn(&mut Job) }

impl Threads {
    pub fn new(most: usize, make: fn(&mut Job)) -> Self { Self { desks: Vec::new(), most, number: 0, make } }

    fn free(&self) -> Option<&Arc<Desk>> { self.desks.iter().find(|desk| matches!(desk.place(), Some(None))) }

    /// Whether a job has to wait for a thread.
    pub fn full(&self) -> bool { self.desks.len() >= self.most && self.free().is_none() }

    /// Gives `job` to a thread: its number, or the job back where there is none for it.
    pub fn give(&mut self, job: Job) -> Result<u32, Job> {
        if self.free().is_none() {
            if self.desks.len() >= self.most { return Err(job); }
            let desk = Arc::new(Desk { turn: AtomicU32::new(LOOPS), job: UnsafeCell::new(None) });
            let (own, make) = (Arc::clone(&desk), self.make);
            if thread::spawn_with_stack(STACK_BYTES, move || work(&own, make)).map(core::mem::forget).is_err() { return Err(job); }
            self.desks.push(desk);
        }
        let number = self.number.wrapping_add(1);
        let Some((desk, place)) = self.free().and_then(|desk| desk.place().map(|place| (desk, place))) else { return Err(job) };
        *place = Some((number, job));
        desk.turn.store(THREADS, Ordering::Release);
        let _ = thread::futex_wake(&desk.turn, 1);
        self.number = number;
        Ok(number)
    }

    /// Job `number`, once it is done.
    pub fn take(&mut self, number: u32) -> Option<Job> {
        self.desks.iter().filter_map(|desk| desk.place()).find(|place| matches!(place, Some((n, _)) if *n == number))?.take().map(|(_, job)| job)
    }

    /// Drops the jobs done that nobody waits for: their streams closed.
    pub fn sweep(&mut self, wanted: impl Fn(u32) -> bool) {
        for place in self.desks.iter().filter_map(|desk| desk.place()) { if matches!(place, Some((n, _)) if !wanted(*n)) { *place = None; } }
    }
}

fn work(desk: &Desk, make: fn(&mut Job)) {
    loop {
        while desk.turn.load(Ordering::Acquire) != THREADS { let _ = thread::futex_wait(&desk.turn, LOOPS, 0); }
        // In the thread's turn the loop does not look at the job.
        if let Some((_, job)) = unsafe { &mut *desk.job.get() } { make(job); }
        desk.turn.store(LOOPS, Ordering::Release);
    }
}
