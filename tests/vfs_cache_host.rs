//! Retry real VFS cache writes with a failing block device, including the drive's own flush (100005-MOB-0094).
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../vfs_server/src/fat.rs"] mod fat;
#[path = "../vfs_server/src/disk.rs"] mod disk;
use disk::{Disk, Io};
use fat::{Sectors, SECTOR};
include!("vfs_test_device.rs");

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
