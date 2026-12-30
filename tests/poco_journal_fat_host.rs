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

struct Card {
    v: Volume<Image>,
    dir: Node,
    opened: bool,
}

impl Card {
    fn mount(image: Image) -> Self {
        let mut v = Volume::mount(image).ok().unwrap();
        assert_eq!(v.bits(), 16);
        let dir = v.lookup(&v.root(), "effector").unwrap();
        Self { v, dir, opened: false }
    }

    fn create_new(&mut self) -> fat::Result<Node> {
        match self.v.find(&self.dir, "journal.new") {
            Ok(entry) => {
                let mut node = entry.node;
                self.v.truncate(&mut node, 0, 0)?;
                Ok(node)
            }
            Err(fat::Error::NotFound) => self.v.create(&self.dir, "journal.new", false, 0),
            Err(e) => Err(e),
        }
    }
}

impl Files for Card {
    fn read(&mut self, name: Name, max: usize) -> Result<Option<Vec<u8>>, Error> {
        let node = match self.v.find(&self.dir, name.as_str()) {
            Ok(entry) => entry.node,
            Err(fat::Error::NotFound) => return Ok(None),
            Err(_) => return Err(Error::Io),
        };
        if node.size as usize > max { return Err(Error::Bounds); }
        let mut data = vec![0; node.size as usize];
        if self.v.read(&node, 0, &mut data) != Ok(data.len()) { return Err(Error::Io); }
        Ok(Some(data))
    }

    fn write_new(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.opened = false;
        let mut node = self.create_new().map_err(|e| Error::Replace(trial_journal::Step::OpenNew, e.into()))?;
        self.opened = true;
        if self.v.write(&mut node, 0, bytes, 0) != Ok(bytes.len()) { return Err(Error::Io); }
        self.v.flush().map_err(|_| Error::Io)
    }

    fn remove_journal(&mut self) -> Result<(), Error> {
        self.v.remove(&self.dir, "journal").map_err(|_| Error::Io)?;
        self.v.flush().map_err(|_| Error::Io)
    }

    fn promote(&mut self) -> Result<(), Error> {
        self.v.rename(&self.dir, "journal.new", &self.dir, "journal").map_err(|_| Error::Io)?;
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
    let dir_lba = card.v.find(&card.dir, "journal").unwrap().node.entry.unwrap().lba;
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
    let dir = card.v.find(&card.dir, "journal").unwrap().node.entry.unwrap().lba;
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
