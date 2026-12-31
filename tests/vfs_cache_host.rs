//! Retry real VFS cache writes with a failing block device, including the drive's own flush (100005-MOB-0094).
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../vfs_server/src/fat.rs"] mod fat;
#[path = "../vfs_server/src/disk.rs"] mod disk;
use disk::{Disk, Io};
use fat::{Sectors, SECTOR};
use std::{cell::RefCell, rc::Rc};

mod abi { pub const BLOCK_MAX_SECTORS: usize = 128; }
mod idl { pub mod codec { #[derive(Default)] pub struct Text<const N: usize>; } }
mod sys {
    #[derive(Debug, PartialEq)] pub enum Error { Invalid, NotFound, Peer }
    pub type Result<T> = core::result::Result<T, Error>;
}
mod mem {
    pub struct Pages(Vec<u8>);
    impl Pages {
        pub fn new(size: usize) -> Option<Self> { Some(Self(vec![0; size])) }
        pub fn as_slice(&self) -> &[u8] { &self.0 }
        pub fn as_mut_slice(&mut self) -> &mut [u8] { &mut self.0 }
    }
}
mod time {
    use std::cell::Cell;
    thread_local! { static NOW: Cell<usize> = const { Cell::new(1) }; }
    pub fn uptime_ms() -> usize { NOW.get() }
    pub fn sleep(ms: usize) { NOW.set(NOW.get() + ms); }
}
pub use std::println;
fn device_name(_: usize) -> &'static str { "test" }

#[derive(Default)]
struct Trace {
    writes: Vec<(u64, Vec<u8>)>,
    reads: usize,
    flushes: usize,
    fail_write: Option<u64>,
    slow: bool,
    fail_flush: bool,
    changed: bool,
    /// The driver is killed by its next write with this many sectors of it on the medium; init starts another.
    killed: Option<usize>,
    /// And the next drivers too, this many, each by the same request asked again.
    killed_again: usize,
    /// How long a driver takes over the write it is killed by, in ms.
    takes: usize,
    /// The next write puts this many sectors on the medium and fails; the driver lives.
    halfway: Option<usize>,
    returned: bool,
}

mod block {
    use super::{Rc, RefCell, Trace, SECTOR, sys::{Error, Result}, idl::codec::Text};
    pub const MODEL_MAX: usize = 40;
    pub struct Device(pub Rc<RefCell<Trace>>, pub Vec<u8>);
    impl Device {
        pub fn check_returns(&mut self) {}
        pub fn returned(&self) -> bool { self.0.borrow().returned }
        pub fn reattach(&mut self) -> Result<()> { self.0.borrow_mut().returned = false; Ok(()) }
        pub fn kind(&self) -> usize { 1 }
        pub fn model(&self) -> Text<MODEL_MAX> { Text }
        pub fn read_only(&self) -> bool { false }
        pub fn sectors(&self) -> u64 { (self.1.len() / SECTOR) as u64 }
        pub fn read(&mut self, at: u64, n: usize) -> Result<&[u8]> {
            self.0.borrow_mut().reads += 1;
            if self.0.borrow().changed { self.1[0] = 1; }
            self.1.get(at as usize * SECTOR..(at as usize + n) * SECTOR).ok_or(Error::Invalid)
        }
        pub fn write(&mut self, at: u64, data: &[u8]) -> Result<usize> {
            let mut trace = self.0.borrow_mut();
            if trace.fail_write == Some(at) {
                if trace.slow { crate::time::sleep(1_100); }
                return Err(Error::Peer);
            }
            let start = at as usize * SECTOR;
            let (killed, halfway) = (trace.killed.take(), trace.halfway.take());
            if let Some(done) = killed.or(halfway) {
                self.1[start..start + done * SECTOR].copy_from_slice(&data[..done * SECTOR]);
                trace.returned = killed.is_some();
                crate::mind::time::sleep(trace.takes);
                if trace.killed_again > 0 { trace.killed_again -= 1; trace.killed = killed; }
                return Err(Error::Peer);
            }
            let n = data.len().min(self.1.len().saturating_sub(start));
            if n == 0 { return Err(Error::Invalid); }
            self.1[start..start + n].copy_from_slice(&data[..n]);
            trace.writes.push((at, data[..n].to_vec()));
            Ok(n / SECTOR)
        }
        pub fn flush(&mut self) -> Result<()> {
            let mut trace = self.0.borrow_mut();
            trace.flushes += 1;
            if trace.fail_flush { Err(Error::Peer) } else { Ok(()) }
        }
    }
}

fn full() -> (Disk, Rc<RefCell<Trace>>) {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let mut dev = block::Device(trace.clone(), vec![0; 256 * SECTOR]);
    dev.1[100 * SECTOR..101 * SECTOR].fill(0x5a);
    let mut disk = Disk::new(Io::Whole(dev)).unwrap();
    disk.mounted();
    for n in 1..=64 { assert!(disk.write(n, &[n as u8; SECTOR])); }
    trace.borrow_mut().fail_write = Some(1);
    (disk, trace)
}

/// A disk of 256 sectors, each filled with 7.
fn sevens() -> (Disk, Rc<RefCell<Trace>>) {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let mut disk = Disk::new(Io::Whole(block::Device(trace.clone(), vec![7; 256 * SECTOR]))).unwrap();
    disk.mounted();
    (disk, trace)
}

#[test]
fn failed_eviction_keeps_the_old_line_and_the_first_good_flush_reaches_the_drive() {
    let (mut disk, trace) = full();
    let next = [65; SECTOR];
    assert!(!disk.write(65, &next));
    assert!(!disk.flush());
    assert_eq!(trace.borrow().flushes, 0);
    let mut old = [0; SECTOR];
    assert!(disk.read(1, &mut old));
    assert_eq!(old, [1; SECTOR]);
    trace.borrow_mut().fail_write = None;
    assert!(disk.flush());
    assert_eq!(trace.borrow().flushes, 1);
    let original: Vec<u8> = (1..=64).flat_map(|n| [n; SECTOR]).collect();
    assert_eq!(trace.borrow().writes, [(1, original)]);
    assert!(disk.write(65, &next));
    assert!(disk.flush());
    assert_eq!(trace.borrow().writes[1], (65, next.to_vec()));
}

#[test]
fn read_miss_does_not_poison_the_next_flush_after_a_quiet_interval() {
    let (mut disk, trace) = full();
    trace.borrow_mut().slow = true;
    let mut out = [0; SECTOR];
    assert!(disk.read(100, &mut out));
    assert_eq!(out, [0x5a; SECTOR]);
    trace.borrow_mut().fail_write = None;
    assert!(!disk.flush());
    assert!(trace.borrow().writes.is_empty());
    time::sleep(10_001);
    assert!(disk.flush());
    assert_eq!(trace.borrow().flushes, 1);
    assert_eq!(trace.borrow().writes[0].1.len(), 64 * SECTOR);
}

#[test]
fn a_new_medium_never_receives_retained_lines() {
    let (mut disk, trace) = full();
    trace.borrow_mut().slow = true;
    assert!(!disk.write(65, &[65; SECTOR]));
    trace.borrow_mut().fail_write = None;
    trace.borrow_mut().changed = true;
    time::sleep(10_001);
    assert!(!disk.flush());
    assert!(!disk.flush());
    assert!(trace.borrow().writes.is_empty());
    assert!(!disk.write(66, &[66; SECTOR]));
}

#[test]
fn a_new_device_flush_error_is_observed_without_rewriting_the_run() {
    let (mut disk, trace) = full();
    assert!(!disk.write(65, &[65; SECTOR]));
    trace.borrow_mut().fail_write = None;
    trace.borrow_mut().fail_flush = true;
    assert!(!disk.flush());
    assert_eq!(trace.borrow().flushes, 1);
    trace.borrow_mut().fail_flush = false;
    assert!(disk.flush());
    assert_eq!(trace.borrow().flushes, 2);
    assert_eq!(trace.borrow().writes.len(), 1);
}

#[test]
fn a_truly_lost_sector_still_fails_the_next_flush() {
    for lba in [256, 257] {
        let (mut disk, trace) = full();
        trace.borrow_mut().fail_write = None;
        assert!(disk.flush());
        assert!(disk.write(255, &[42; SECTOR]));
        assert!(disk.write(lba, &[43; SECTOR]));
        assert!(!disk.flush());
        assert_eq!(trace.borrow().flushes, 2);
        assert!(disk.flush());
        assert_eq!(trace.borrow().flushes, 3);
        assert_eq!(trace.borrow().writes.last(), Some(&(255, vec![42; SECTOR])));
    }
}

#[test]
fn one_transient_eviction_failure_does_not_need_a_second_flush() {
    let (mut disk, trace) = full();
    assert!(!disk.write(65, &[65; SECTOR]));
    trace.borrow_mut().fail_write = None;
    assert!(disk.flush());
    assert_eq!(trace.borrow().flushes, 1);
    let original: Vec<u8> = (1..=64).flat_map(|n| [n; SECTOR]).collect();
    assert_eq!(trace.borrow().writes, [(1, original)]);
}

#[test]
fn clipping_during_eviction_reports_the_loss_but_flushes_the_rest() {
    let (mut disk, trace) = full();
    trace.borrow_mut().fail_write = None;
    assert!(disk.flush());
    for n in 193..=256 { assert!(disk.write(n, &[9; SECTOR])); }
    assert!(disk.write(80, &[8; SECTOR]));
    assert!(!disk.flush());
    assert_eq!(trace.borrow().flushes, 2);
    assert!(disk.flush());
    assert_eq!(trace.borrow().flushes, 3);
    assert_eq!(trace.borrow().writes[1], (193, vec![9; 63 * SECTOR]));
    assert_eq!(trace.borrow().writes[2], (80, vec![8; SECTOR]));
}

#[test]
fn a_driver_killed_in_the_middle_of_a_run_over_cached_sectors_is_not_taken_for_another_medium() {
    let (mut disk, trace) = sevens();
    let mut sector = [0; SECTOR];
    assert!(disk.read(100, &mut sector)); // read-ahead: 100 to 131 are cached
    trace.borrow_mut().killed = Some(5);
    let data = vec![9; 16 * SECTOR];
    assert!(disk.write_run(104, &data));
    let mut back = vec![0; 16 * SECTOR];
    assert!(disk.read_run(104, &mut back));
    assert_eq!(back, data);
    assert!(disk.read(100, &mut sector) && sector == [7; SECTOR]);
}

#[test]
fn a_run_that_failed_halfway_leaves_no_older_copy_of_its_sectors() {
    let (mut disk, trace) = sevens();
    let mut sector = [0; SECTOR];
    assert!(disk.read(100, &mut sector));
    trace.borrow_mut().halfway = Some(5);
    assert!(!disk.write_run(104, &[9; 16 * SECTOR]));
    assert!(disk.read(104, &mut sector) && sector == [9; SECTOR]);
    assert!(disk.read(109, &mut sector) && sector == [7; SECTOR]);
}

#[test]
fn a_long_run_that_failed_keeps_the_copies_its_requests_had_not_reached() {
    let (mut disk, trace) = sevens();
    let mut sector = [0; SECTOR];
    assert!(disk.read(20, &mut sector) && disk.read(150, &mut sector)); // 20 to 51 and 150 to 181 are cached
    trace.borrow_mut().halfway = Some(15);
    assert!(!disk.write_run(10, &[9; 200 * SECTOR])); // two requests: 10 to 137, which fails, and 138 to 209
    let reads = trace.borrow().reads;
    assert!(disk.read(150, &mut sector) && sector == [7; SECTOR]);
    assert_eq!(trace.borrow().reads, reads, "the copy of a sector no request reached is still there");
    assert!(disk.read(24, &mut sector) && sector == [9; SECTOR]);
    assert_eq!(trace.borrow().reads, reads + 1, "the copy of a sector the failed request held is not");
}

#[test]
fn a_changed_copy_under_a_failed_run_stays_and_is_written_by_the_next_flush() {
    let (mut disk, trace) = sevens();
    assert!(disk.write(105, &[3; SECTOR]));
    trace.borrow_mut().fail_write = Some(104);
    assert!(!disk.write_run(104, &[9; 16 * SECTOR]));
    trace.borrow_mut().fail_write = None;
    let (mut sector, reads) = ([0; SECTOR], trace.borrow().reads);
    assert!(disk.read(105, &mut sector) && sector == [3; SECTOR]);
    assert_eq!(trace.borrow().reads, reads);
    assert!(disk.flush());
    assert_eq!(trace.borrow().writes, [(105, vec![3; SECTOR])]);
}

#[test]
fn a_changed_copy_under_a_run_whose_driver_was_killed_goes_once_the_run_is_written() {
    let (mut disk, trace) = sevens();
    assert!(disk.write(105, &[3; SECTOR]));
    trace.borrow_mut().killed = Some(5);
    assert!(disk.write_run(104, &[9; 16 * SECTOR]));
    let mut sector = [0; SECTOR];
    assert!(disk.read(105, &mut sector) && sector == [9; SECTOR]);
    assert!(disk.flush());
    assert_eq!(trace.borrow().writes, [(104, vec![9; 16 * SECTOR])]);
}

#[test]
fn a_driver_killed_while_the_changed_lines_are_written_is_not_taken_for_another_medium() {
    let (mut disk, trace) = sevens();
    let mut sector = [0; SECTOR];
    assert!(disk.read(100, &mut sector)); // unchanged copies of the same sectors first
    for n in 104..120 { assert!(disk.write(n, &[9; SECTOR])); }
    trace.borrow_mut().killed = Some(5);
    assert!(disk.flush());
    assert_eq!(trace.borrow().writes, [(104, vec![9; 16 * SECTOR])]);
    for (n, value) in [(103, 7), (104, 9), (119, 9), (120, 7)] { assert!(disk.read(n, &mut sector) && sector == [value; SECTOR]); }
}

#[test]
fn a_driver_killed_again_while_the_request_is_repeated_is_waited_for_again() {
    let data = [9; 16 * SECTOR];
    for more in 0..=2 {
        let (mut disk, trace) = sevens();
        (trace.borrow_mut().killed, trace.borrow_mut().killed_again) = (Some(5), more);
        assert!(disk.write_run(104, &data), "killed {} times", more + 1);
        let mut back = [0; 16 * SECTOR];
        assert!(disk.read_run(104, &mut back) && back == data);
    }
    // A request every driver dies of ends with an error, and the disk is there for the next one.
    let (mut disk, trace) = sevens();
    (trace.borrow_mut().killed, trace.borrow_mut().killed_again) = (Some(5), 3);
    assert!(!disk.write_run(104, &data));
    assert_eq!((trace.borrow().killed, trace.borrow().killed_again), (None, 0), "asked four times");
    assert_eq!(trace.borrow().writes, []);
    trace.borrow_mut().killed = None;
    let mut sector = [0; SECTOR];
    assert!(disk.read(200, &mut sector) && sector == [7; SECTOR]);
    // A driver that takes a second over the request before it ends: the next one is asked once, and no third.
    for (more, whole) in [(0, true), (1, false)] {
        let (mut disk, trace) = sevens();
        (trace.borrow_mut().killed, trace.borrow_mut().killed_again, trace.borrow_mut().takes) = (Some(5), more, 1000);
        assert_eq!(disk.write_run(104, &data), whole, "killed {} times, slowly", more + 1);
    }
}

#[test]
fn a_medium_that_was_changed_while_a_run_was_written_is_still_closed() {
    let (mut disk, trace) = sevens();
    let mut sector = [0; SECTOR];
    assert!(disk.read(100, &mut sector));
    trace.borrow_mut().killed = Some(5);
    trace.borrow_mut().changed = true;
    assert!(!disk.write_run(104, &[9; 16 * SECTOR]));
    assert!(!disk.read(100, &mut sector));
    assert!(trace.borrow().writes.is_empty());
}
