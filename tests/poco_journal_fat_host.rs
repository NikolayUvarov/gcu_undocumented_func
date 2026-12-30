//! 100005-MOB-0079: run the POCO command journal replacement against an in-memory FAT16 volume.
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;
pub mod fs {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Error { NotFound, Io, Conflict, Other(crate::fat::Error) }
    impl From<crate::fat::Error> for Error {
        fn from(e: crate::fat::Error) -> Self {
            match e {
                crate::fat::Error::NotFound => Self::NotFound,
                crate::fat::Error::Io => Self::Io,
                other => Self::Other(other),
            }
        }
    }
}
#[path = "../vfs_server/src/fat.rs"] mod fat;
#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../effector/src/session.rs"] mod session;
#[path = "../effector/src/journal.rs"] mod journal;
#[path = "../effector/src/update.rs"] mod update;
#[path = "../effector/src/trial_journal.rs"] mod trial_journal;

#[path = "../vfs_server/src/disk.rs"] mod disk;
include!("vfs_test_device.rs");

use disk::{Disk, Io};
use fat::{Node, Sectors, Volume, SECTOR};
use session::{Accepted, Command, Final, Id, Record, Session, Time, RECORDS_MAX};
use trial_journal::{Error, Files, Gate, Name};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Fault { Read(u32), Write(u32), Flush }

struct Image {
    sectors: Vec<[u8; SECTOR]>,
    fault: Option<Fault>,
}

impl Image {
    fn fails(&mut self, op: Fault) -> bool {
        if self.fault != Some(op) { return false; }
        self.fault = None;
        true
    }

    fn copies(&self) -> (u32, u32) {
        let b = &self.sectors[0];
        assert_eq!(b[16], 2);
        let first = u16::from_le_bytes([b[14], b[15]]) as u32;
        (first, first + u16::from_le_bytes([b[22], b[23]]) as u32)
    }

    fn differences(&self) -> Vec<(usize, usize)> {
        let (first, second) = self.copies();
        let mut diff = vec![];
        for sector in 0..second - first {
            let a = &self.sectors[(first + sector) as usize];
            let b = &self.sectors[(second + sector) as usize];
            for byte in 0..SECTOR {
                if a[byte] != b[byte] { diff.push((sector as usize, byte)); }
            }
        }
        diff
    }
}

impl Sectors for Image {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        if self.fails(Fault::Read(lba)) { return false; }
        *out = self.sectors[lba as usize];
        true
    }

    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool {
        if self.fails(Fault::Write(lba)) { return false; }
        self.sectors[lba as usize] = *data;
        true
    }

    fn flush(&mut self) -> bool { !self.fails(Fault::Flush) }
    fn sectors(&self) -> u64 { self.sectors.len() as u64 }
    fn writable(&self) -> bool { true }
}

struct Card<T: Sectors = Image> {
    v: Volume<T>,
    opened: bool,
}

impl Card {
    fn mount(image: Image) -> Self {
        let v = Volume::mount(image).ok().unwrap();
        assert_eq!(v.bits(), 16);
        Self { v, opened: false }
    }
}

impl<T: Sectors> Card<T> {
    // File::open_mode resolves the parent anew. MODE_CREATE covers only the last component.
    fn parent(&mut self) -> fat::Result<Node> { self.v.lookup(&self.v.root(), "effector") }

    fn create_new(&mut self) -> fat::Result<Node> {
        let dir = self.parent()?;
        match self.v.find(&dir, "journal.new") {
            Ok(entry) => {
                let mut node = entry.node;
                self.v.truncate(&mut node, 0, 0)?;
                Ok(node)
            }
            Err(fat::Error::NotFound) => self.v.create(&dir, "journal.new", false, 0),
            Err(e) => Err(e),
        }
    }
}

impl<T: Sectors> Files for Card<T> {
    fn read(&mut self, name: Name, max: usize) -> Result<Option<Vec<u8>>, Error> {
        let node = match self.parent().and_then(|dir| self.v.find(&dir, name.as_str())) {
            Ok(entry) => entry.node,
            Err(fat::Error::NotFound) => return Ok(None),
            Err(_) => return Err(Error::Io),
        };
        if node.size as usize > max { return Err(Error::Bounds); }
        let mut data = vec![0; node.size as usize];
        if self.v.read(&node, 0, &mut data) != Ok(data.len()) { return Err(Error::Io); }
        Ok(Some(data))
    }

    fn write_new(&mut self, bytes: &[u8], mode: trial_journal::WriteMode) -> Result<(), Error> {
        use trial_journal::{Step, WriteMode};
        self.opened = false;
        let mut node = if mode == WriteMode::Reuse {
            let n = self.parent().and_then(|d| self.v.find(&d, "journal.new")).map_err(|e| Error::Replace(Step::ReadNew, e.into()))?.node;
            if n.size != 0 { return Err(Error::Replace(Step::CheckNew, fs::Error::Conflict)); }
            self.v.flush().map_err(|e| Error::Replace(Step::FlushNew, e.into()))?;
            n
        } else {
            self.create_new().map_err(|e| Error::Replace(Step::OpenNew, e.into()))?
        };
        self.opened = true;
        for (i, chunk) in bytes.chunks(16 * 1024).enumerate() {
            let n = self.v.write(&mut node, (i * 16 * 1024) as u32, chunk, 0).map_err(|e| {
                let empty = mode == WriteMode::Recover && e == fat::Error::Io && node.size == 0;
                Error::Replace(if empty { Step::WriteEmpty } else { Step::WriteNew }, e.into())
            })?;
            if n != chunk.len() { return Err(Error::Replace(Step::ShortWrite, fs::Error::Io)); }
        }
        self.v.flush().map_err(|e| Error::Replace(Step::FlushNew, e.into()))
    }

    fn remove_journal(&mut self) -> Result<(), Error> {
        let dir = self.parent().map_err(|_| Error::Io)?;
        self.v.remove(&dir, "journal").map_err(|_| Error::Io)?;
        self.v.flush().map_err(|_| Error::Io)
    }

    fn promote(&mut self) -> Result<(), Error> {
        let dir = self.parent().map_err(|_| Error::Io)?;
        self.v.rename(&dir, "journal.new", &dir, "journal").map_err(|_| Error::Io)?;
        self.v.flush().map_err(|_| Error::Io)
    }
}

fn encoded(s: &Session) -> Vec<u8> {
    let mut bytes = vec![];
    assert!(journal::write_all(s.journal(), &mut |b| { bytes.extend_from_slice(b); true }));
    bytes
}

fn full() -> Card {
    let records: Vec<_> = (0..RECORDS_MAX).map(|i| Record {
        agent: Id::new("bench").unwrap(), id: Id::command(&format!("cmd-{i}")).unwrap(),
        identity: [i as u8; 32], result: Final::Completed, expires_unix: Some(100),
    }).collect();
    let session = Session::restore("bench", &records, &[true; RECORDS_MAX], 0).unwrap();
    let mut image = Image { sectors: vec![[0; SECTOR]; 4400], fault: None };
    fat::format(&mut image, "BENCH", 0).unwrap();
    let mut v = Volume::mount(image).ok().unwrap();
    let dir = v.create(&v.root(), "effector", true, 0).unwrap();
    let mut file = v.create(&dir, "journal", false, 0).unwrap();
    let data = encoded(&session);
    assert_eq!(v.write(&mut file, 0, &data, 0), Ok(data.len()));
    v.flush().unwrap();
    assert!(v.disk.differences().is_empty());
    Card::mount(v.disk)
}

fn next(s: &mut Session) -> session::Store {
    let c = Command { id: "next", agent_id: "bench", action: "health", program: "", payload: "{}", expires_unix: Some(200) };
    let now = Time { monotonic_ms: 1, unix_seconds: Some(101) };
    let Accepted::Store(store) = s.receive_with(c, now, Final::Completed).unwrap() else { panic!() };
    assert!(store.rewrite);
    store
}

#[test]
fn new_result_and_old_acks_survive_replacement() {
    let mut card = full();
    let mut gate = Gate::new(false);
    let mut s = gate.restore(&mut card, "bench", 0).unwrap();
    let store = next(&mut s);
    gate.rewrite(&mut card, &s).unwrap();
    s.stored(store, true).unwrap();
    assert!(card.v.disk.differences().is_empty());
    let mut card = Card::mount(card.v.disk);
    assert!(card.v.check().unwrap().clean());
    assert_eq!(card.read(Name::New, usize::MAX).unwrap(), None);
    let read = Gate::new(true).restore(&mut card, "bench", 0).unwrap();
    assert_eq!(encoded(&read), encoded(&s));
    assert_eq!(read.journal().filter(|(_, done)| *done).count(), RECORDS_MAX - 1);
    assert_eq!(read.journal().last(), Some((store.record, false)));
}

#[test]
fn open_new_io_preserves_the_confirmed_history() {
    let mut card = full();
    let (first, second) = card.v.disk.copies();
    let parent = card.parent().unwrap();
    let dir_lba = card.v.find(&parent, "journal").unwrap().node.entry.unwrap().lba;
    for fault in [Fault::Read(dir_lba), Fault::Write(dir_lba), Fault::Write(first), Fault::Write(second), Fault::Flush] {
        let mut card = full();
        let mut gate = Gate::new(false);
        let mut s = gate.restore(&mut card, "bench", 0).unwrap();
        let before = encoded(&s);
        let store = next(&mut s);
        card.v.disk.fault = Some(fault);
        assert_eq!(gate.rewrite(&mut card, &s), Err(Error::Replace(trial_journal::Step::OpenNew, fs::Error::Io)), "{fault:?}");
        assert_eq!(card.v.disk.fault, None);
        assert!(!card.opened && !gate.writable());
        assert_eq!(s.stored(store, false), Err(session::Error::Journal));
        assert!(s.journal_failed());
        let differences = card.v.disk.differences();
        eprintln!("{fault:?}: differing (FAT sector, byte) {differences:?}");
        if fault == Fault::Write(second) {
            assert_eq!(differences, [(0, 3)]);
            assert_eq!(card.v.disk.sectors[first as usize][3] ^ card.v.disk.sectors[second as usize][3], 0x80);
        } else {
            assert!(differences.is_empty());
        }
        let mut card = Card::mount(card.v.disk);
        let read = Gate::new(true).restore(&mut card, "bench", 0).unwrap();
        assert_eq!(encoded(&read), before);
        assert!(read.journal().all(|(_, done)| done));
        assert!(card.v.check().unwrap().clean());
    }
}

#[test]
fn same_boot_recovers_all_five_temporary_open_faults() {
    let mut card = full();
    let (first, second) = card.v.disk.copies();
    let parent = card.parent().unwrap();
    let dir = card.v.find(&parent, "journal").unwrap().node.entry.unwrap().lba;
    for fault in [Fault::Read(dir), Fault::Write(dir), Fault::Write(first), Fault::Write(second), Fault::Flush] {
        let mut card = full();
        let mut gate = Gate::new(false);
        let mut s = gate.restore(&mut card, "bench", 0).unwrap();
        let store = next(&mut s);
        card.v.disk.fault = Some(fault);
        assert_eq!(gate.rewrite(&mut card, &s), Err(Error::Replace(trial_journal::Step::OpenNew, fs::Error::Io)));
        assert_eq!(s.stored(store, false), Err(session::Error::Journal));
        assert_eq!(gate.recover_open(&mut card, &mut s, 8, 8), Ok(true), "{fault:?}");
        assert!(card.v.disk.differences().is_empty());
        let mut remount = Card::mount(card.v.disk);
        assert!(remount.v.check().unwrap().clean());
        let recovered = Gate::new(true).restore(&mut remount, "bench", 0).unwrap();
        assert_eq!(encoded(&recovered), encoded(&s));
        assert_eq!(recovered.journal().filter(|(_, done)| *done).count(), 63);
        assert_eq!(recovered.journal().last(), Some((store.record, false)));
    }
}

// Cross the FAT16 and sector cache boundary with the agent still running (100005-MOB-0092).
fn cached_open(fault: Fault, slow: bool, swapped: bool, acknowledged: bool) {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let device = block::Device(trace.clone(), full().v.disk.sectors.into_flattened());
    let disk = Disk::new(Io::Whole(device)).unwrap();
    let mut v = Volume::mount(disk).ok().unwrap();
    v.disk.mounted();
    let mut card = Card { v, opened: false };
    let mut gate = Gate::new(false);
    let mut s = gate.restore(&mut card, "bench", 0).unwrap();
    let heartbeat = s.heartbeat(0).unwrap().unwrap();
    s.heartbeat_done(heartbeat, session::Outcome::Accepted, 0, 0).unwrap();
    let store = next(&mut s);
    {
        let mut t = trace.borrow_mut();
        *t = Trace::default();
        match fault {
            Fault::Write(lba) => t.fail_write = Some(lba as u64),
            Fault::Flush => t.fail_flush = true,
            Fault::Read(_) => unreachable!(),
        }
        t.slow = slow;
    }
    assert_eq!(gate.rewrite(&mut card, &s), Err(Error::Replace(trial_journal::Step::OpenNew, fs::Error::Io)));
    assert_eq!(s.stored(store, false), Err(session::Error::Journal));
    assert!(!gate.writable());
    if acknowledged {
        let ack = s.next_ack(Time { monotonic_ms: 2, unix_seconds: Some(101) }).unwrap().unwrap();
        assert_eq!(ack.record, store.record);
        s.ack_done(ack, session::Outcome::Accepted, 3, 0).unwrap();
    }
    *trace.borrow_mut() = Trace { changed: swapped, ..Trace::default() };
    if slow {
        assert!(gate.recover_open(&mut card, &mut s, 8, 8).is_err());
        assert!(trace.borrow().writes.is_empty() && !gate.writable() && s.journal_failed());
        time::sleep(10_001);
    }
    let recovered = gate.recover_open(&mut card, &mut s, 8, 8);
    if swapped {
        assert!(recovered.is_err() && trace.borrow().writes.is_empty() && s.journal_failed() && !gate.writable());
        return;
    }
    assert_eq!(recovered, Ok(true));
    assert!(trace.borrow().flushes > 0);
    check_recovered(card, gate, &mut s, store, acknowledged);
}

fn check_recovered(mut card: Card<Disk>, gate: Gate, s: &mut Session, store: session::Store, acknowledged: bool) {
    assert!(!s.journal_failed() && gate.writable());
    let now = Time { monotonic_ms: 20_000, unix_seconds: Some(121) };
    let pending = s.next_ack(now).unwrap().map(|a| a.record);
    assert_eq!(pending, (!acknowledged).then_some(store.record));
    // Discard every cache line before checking the committed bytes.
    card.v.disk.discard();
    let mut v = Volume::mount(card.v.disk).ok().unwrap();
    assert!(!v.left_dirty() && v.check().unwrap().clean());
    let mut remount = Card { v, opened: false };
    let mut restored = Gate::new(false).restore(&mut remount, "bench", 0).unwrap();
    assert_eq!(encoded(&restored), encoded(s));
    assert_eq!(restored.journal().filter(|(_, done)| *done).count(), RECORDS_MAX - usize::from(!acknowledged));
    assert_eq!(restored.journal().last(), Some((store.record, acknowledged)));
    let redelivery = Command { id: "next", agent_id: "bench", action: "health", program: "", payload: "{}", expires_unix: Some(200) };
    assert_eq!(restored.dispatch(redelivery, now, |_| panic!("executed twice")), Ok(Accepted::Replay));
}

#[test]
fn cached_journal_recovers_a_failed_fat_copy_before_or_after_ack() {
    let (first, second) = full().v.disk.copies();
    for lba in [first, second] {
        for slow in [false, true] {
            for ack in [false, true] { cached_open(Fault::Write(lba), slow, false, ack); }
        }
    }
}

#[test]
fn cached_journal_recovers_a_failed_drive_flush() {
    for ack in [false, true] { cached_open(Fault::Flush, false, false, ack); }
}

#[test]
fn cached_journal_keeps_another_medium_closed() {
    let (first, _) = full().v.disk.copies();
    for ack in [false, true] { cached_open(Fault::Write(first), true, true, ack); }
}

#[test]
fn cached_journal_waits_for_the_original_parent_and_history() {
    for acknowledged in [false, true] {
        let trace = Rc::new(RefCell::new(Trace::default()));
        let device = block::Device(trace.clone(), full().v.disk.sectors.into_flattened());
        let disk = Disk::new(Io::Whole(device)).unwrap();
        let mut v = Volume::mount(disk).ok().unwrap();
        v.disk.mounted();
        let mut card = Card { v, opened: false };
        let mut gate = Gate::new(false);
        let mut s = gate.restore(&mut card, "bench", 0).unwrap();
        let heartbeat = s.heartbeat(0).unwrap().unwrap();
        s.heartbeat_done(heartbeat, session::Outcome::Accepted, 0, 0).unwrap();
        let mut other: Vec<_> = s.journal().map(|(record, _)| record).collect();
        other[0].identity[0] ^= 1;
        let substitute = encoded(&Session::restore("bench", &other, &[true; RECORDS_MAX], 0).unwrap());
        let store = next(&mut s);
        // Hide the directory only on the test volume. The gate must not recreate it.
        let root = card.v.root();
        card.v.rename(&root, "effector", &root, "saved").unwrap();
        card.v.flush().unwrap();
        trace.borrow_mut().writes.clear();
        assert_eq!(gate.rewrite(&mut card, &s), Err(Error::Replace(trial_journal::Step::OpenNew, fs::Error::NotFound)));
        assert_eq!(s.stored(store, false), Err(session::Error::Journal));
        if acknowledged {
            let ack = s.next_ack(Time { monotonic_ms: 2, unix_seconds: Some(101) }).unwrap().unwrap();
            assert_eq!(ack.record, store.record);
            s.ack_done(ack, session::Outcome::Accepted, 3, 0).unwrap();
        }
        assert_eq!(gate.recover_open(&mut card, &mut s, 8, 8), Err(Error::Replace(trial_journal::Step::ReadOld, fs::Error::NotFound)));
        assert_eq!(card.parent(), Err(fat::Error::NotFound));
        assert!(!card.opened && !gate.writable() && s.journal_failed() && trace.borrow().writes.is_empty());
        // Only the displaced record differs. Comparing the 63 retained results alone would miss this.
        let dir = card.v.create(&root, "effector", true, 0).unwrap();
        let mut file = card.v.create(&dir, "journal", false, 0).unwrap();
        assert_eq!(card.v.write(&mut file, 0, &substitute, 0), Ok(substitute.len()));
        card.v.flush().unwrap();
        trace.borrow_mut().writes.clear();
        assert_eq!(gate.recover_open(&mut card, &mut s, 8, 8), Err(Error::Journal(session::Error::Conflict)));
        assert!(!card.opened && !gate.writable() && s.journal_failed() && trace.borrow().writes.is_empty());
        assert_eq!(card.read(Name::Journal, trial_journal::MAX_BYTES), Ok(Some(substitute)));
        card.v.rename(&root, "effector", &root, "other").unwrap();
        card.v.rename(&root, "saved", &root, "effector").unwrap();
        card.v.flush().unwrap();
        assert_eq!(gate.recover_open(&mut card, &mut s, 8, 8), Ok(true));
        check_recovered(card, gate, &mut s, store, acknowledged);
    }
}

#[test]
fn boot_206_slow_fat_then_slow_data_write_flushed_empty_before_reuse() {
    use trial_journal::Step;
    for acknowledged in [false, true] {
        for swapped in [false, true] {
            let trace = Rc::new(RefCell::new(Trace::default()));
            let image = full().v.disk;
            let first = image.copies().0;
            let disk = Disk::new(Io::Whole(block::Device(trace.clone(), image.sectors.into_flattened()))).unwrap();
            let mut v = Volume::mount(disk).ok().unwrap();
            v.disk.mounted();
            let mut card = Card { v, opened: false };
            let mut gate = Gate::new(false);
            let mut s = gate.restore(&mut card, "bench", 0).unwrap();
            let heartbeat = s.heartbeat(0).unwrap().unwrap();
            s.heartbeat_done(heartbeat, session::Outcome::Accepted, 0, 0).unwrap();
            let original = encoded(&s);
            let store = next(&mut s);
            *trace.borrow_mut() = Trace { fail_write: Some(first as u64), slow: true, ..Trace::default() };
            assert_eq!(gate.rewrite(&mut card, &s), Err(Error::Replace(Step::OpenNew, fs::Error::Io)));
            assert_eq!(s.stored(store, false), Err(session::Error::Journal));
            time::sleep(10_001);
            *trace.borrow_mut() = Trace { fail_journal_data: true, slow: true, ..Trace::default() };
            assert_eq!(gate.recover_open(&mut card, &mut s, 8, 8), Err(Error::Replace(Step::WriteEmpty, fs::Error::Io)));
            assert!(s.journal_failed() && !gate.writable());
            if acknowledged {
                let ack = s.next_ack(Time { monotonic_ms: 12_000, unix_seconds: Some(111) }).unwrap().unwrap();
                s.ack_done(ack, session::Outcome::Accepted, 12_001, 0).unwrap();
            }
            time::sleep(10_001);
            *trace.borrow_mut() = Trace { changed: swapped, ..Trace::default() };
            let result = gate.recover_open(&mut card, &mut s, 8, 8);
            if swapped {
                assert!(result.is_err() && trace.borrow().writes.is_empty() && s.journal_failed() && !gate.writable());
                continue;
            }
            assert_eq!(result, Ok(true));
            assert_ne!(original, encoded(&s));
            check_recovered(card, gate, &mut s, store, acknowledged);
        }
    }
}
