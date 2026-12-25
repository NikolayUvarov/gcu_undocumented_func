//! Host tests of which hardware reports stay on the log volume (init/src/reports.rs, 000-KRN-0423), over a FAT volume of
//! the system's own writer: the names come in the directory's order, 16 at a time, as vfs_server gives them.
#![allow(dead_code)]
extern crate alloc;
#[path = "../vfs_server/src/fat.rs"]
mod fat;
#[path = "../init/src/reports.rs"]
mod reports;

use fat::{Sectors, Volume, SECTOR};
use reports::{sweep, this_boot, Directory, Swept, KEEP, PAGE};

struct Disk(Vec<u8>);
impl Sectors for Disk {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        let at = lba as usize * SECTOR;
        self.0.get(at..at + SECTOR).map(|s| out.copy_from_slice(s)).is_some()
    }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool {
        let at = lba as usize * SECTOR;
        self.0.get_mut(at..at + SECTOR).map(|s| s.copy_from_slice(data)).is_some()
    }
    fn flush(&mut self) -> bool { true }
    fn sectors(&self) -> u64 { (self.0.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { true }
}

// The volume, the reports it does not let go, and the listing's index from which reading fails.
struct Log { volume: Volume<Disk>, held: Vec<u32>, breaks_at: Option<u32>, asked: Vec<u32> }
impl Log {
    fn with(names: impl IntoIterator<Item = String>) -> Self {
        let mut disk = Disk(vec![0; 8 << 20]);
        fat::format(&mut disk, "MIND LOG", 0).unwrap();
        let mut volume = Volume::mount(disk).ok().unwrap();
        let root = volume.root();
        for name in names { volume.create(&root, &name, false, 0).unwrap(); }
        Log { volume, held: Vec::new(), breaks_at: None, asked: Vec::new() }
    }
    fn names(&mut self) -> Vec<String> { let root = self.volume.root(); self.volume.list(&root).unwrap().into_iter().map(|e| e.name).collect() }
}
impl Directory for Log {
    fn list(&mut self, start: u32, each: &mut dyn FnMut(&[u8])) -> Option<usize> {
        if self.breaks_at.is_some_and(|at| start >= at) { return None; }
        let names = self.names();
        let page: Vec<_> = names.iter().skip(start as usize).take(PAGE).collect();
        for name in &page { each(name.as_bytes()); }
        Some(page.len())
    }
    fn remove(&mut self, number: u32) -> bool {
        self.asked.push(number);
        let root = self.volume.root();
        !self.held.contains(&number) && self.volume.remove(&root, &format!("hw{number:04}.txt")).is_ok()
    }
}

fn boot(n: u32) -> String { format!("boot{n:04}.log") }
fn hw(n: u32) -> String { format!("hw{n:04}.txt") }
// The Ryzen's volume at boot 154: 50 logs, 118 reports, the recent ones first (the audit of 2026-12-14).
fn ryzen() -> Vec<String> {
    let mut names: Vec<String> = (105..=154).flat_map(|n| [boot(n), hw(n)]).collect();
    names.extend((37..=104).map(hw));
    names.extend(["note.txt", "hw12.txt", "hw00x1.txt", "hw0001.txt.bak", "hw0001.log", "boot9999.txt", "hardware.txt"].map(String::from));
    names
}

#[test]
fn every_expired_report_goes_whatever_page_it_is_on() {
    let mut log = Log::with(ryzen());
    assert_eq!(this_boot(&mut log), (154, true));
    assert_eq!(sweep(&mut log, 154), Swept { removed: 68, stayed: 0, whole: true });
    let left = log.names();
    let kept: Vec<String> = ryzen().into_iter().filter(|n| !(37..=104).any(|k| *n == hw(k))).collect();
    assert_eq!(left, kept, "the current reports and every other file stay, in their order");
    assert!(log.asked.iter().all(|n| n + KEEP <= 154));
    // The next boot finds one more.
    let root = log.volume.root();
    log.volume.create(&root, &boot(155), false, 0).unwrap();
    assert_eq!(this_boot(&mut log), (155, true));
    assert_eq!(sweep(&mut log, 155), Swept { removed: 1, stayed: 0, whole: true });
}

#[test]
fn any_order_and_any_count_around_a_page() {
    for count in [1, 15, 16, 17, 31, 32, 33, 48, 200] {
        let mut names: Vec<String> = (1..=count).map(hw).chain([boot(count + 30)]).collect();
        // A fixed shuffle for each count.
        let mut x = count as u64;
        for i in (1..names.len()).rev() { x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1); names.swap(i, (x >> 33) as usize % (i + 1)); }
        let mut log = Log::with(names);
        let this = this_boot(&mut log).0;
        assert_eq!(this, count + 30);
        let expired = (1..=count).filter(|n| n + KEEP <= this).count() as u32;
        assert_eq!(sweep(&mut log, this), Swept { removed: expired, stayed: 0, whole: true }, "{count}");
        assert_eq!(log.names().len() as u32, count + 1 - expired);
    }
}

#[test]
fn a_report_that_does_not_go_stops_none_of_the_others() {
    let mut log = Log::with(ryzen());
    log.held = vec![37, 60, 104];
    assert_eq!(sweep(&mut log, 154), Swept { removed: 65, stayed: 3, whole: true });
    assert!([37, 60, 104].iter().all(|&n| log.names().contains(&hw(n))));
    assert_eq!(log.asked.len(), 68, "each is asked for once");
}

#[test]
fn a_list_that_breaks_off_is_said() {
    let mut log = Log::with(ryzen());
    log.breaks_at = Some(120);
    assert_eq!(this_boot(&mut log), (154, false));
    // The page at 96 holds the first 12 expired ones; the next is not read.
    log.breaks_at = Some(97);
    assert_eq!(sweep(&mut log, 154), Swept { removed: 12, stayed: 0, whole: false });
    log.breaks_at = Some(0);
    assert_eq!(this_boot(&mut log), (0, false));
    assert_eq!(sweep(&mut log, 0), Swept::default());
}

#[test]
fn a_volume_that_lists_what_it_removed_does_not_hold_the_boot() {
    struct Liar;
    impl Directory for Liar {
        fn list(&mut self, _: u32, each: &mut dyn FnMut(&[u8])) -> Option<usize> { for n in 0..PAGE { each(hw(n as u32).as_bytes()); } Some(PAGE) }
        fn remove(&mut self, _: u32) -> bool { true }
    }
    let swept = sweep(&mut Liar, 9999);
    assert!(!swept.whole && swept.removed <= 10_016, "{swept:?}");
}
