//! A card that goes silent while the updater writes a file (100005-UPD-0070): the tries of updater/src/plan.rs over the
//! real FAT code and disk layer of vfs_server, which does not ask a silent drive for 10 s, and a card that stops at a
//! chosen command, some of its sectors written, and may come back as another one. The clock is the test's own.
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../vfs_server/src/fat.rs"] mod fat;
#[path = "../vfs_server/src/disk.rs"] mod disk;
#[path = "../bootloader/src/slots.rs"] mod slots;
#[path = "../updater/src/plan.rs"] mod plan;
use disk::{Disk, Io};
use fat::{Error, Volume, SECTOR};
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
#[macro_export] macro_rules! println { ($($t:tt)*) => { { let _ = format!($($t)*); } } }
fn device_name(_: usize) -> &'static str { "test" }

const TIMEOUT: usize = 2320; // the driver's limit for a write on the POCO, boot 206
const CARD: usize = 24 * 1024; // sectors: a FAT16 volume of 12 MiB

/// The card: its sectors, what it was asked, and when it goes silent.
#[derive(Default)]
struct Card {
    sectors: Vec<u8>,
    commands: usize,
    /// The command from which on it does not answer, for how long, and how many sectors of that write it takes.
    silent: Vec<(usize, usize, usize)>,
    until: usize,
    /// Another card put in while this one is silent, and the writes that one was sent.
    other: Option<Vec<u8>>,
    other_writes: usize,
    replaced: bool,
    buffer: Vec<u8>,
}

impl Card {
    // Whether the command is answered; the first of a silence takes `k` sectors of its data.
    fn answers(&mut self, write: Option<(u64, &[u8])>) -> bool {
        self.commands += 1;
        if time::uptime_ms() >= self.until {
            let Some(i) = self.silent.iter().position(|s| s.0 <= self.commands) else { return true };
            let (_, ms, k) = self.silent.remove(i);
            self.until = time::uptime_ms() + ms;
            if let Some((at, data)) = write { let n = (k * SECTOR).min(data.len()); self.sectors[at as usize * SECTOR..][..n].copy_from_slice(&data[..n]); }
            if let Some(other) = self.other.take() { self.sectors = other; self.replaced = true; }
        }
        time::sleep(TIMEOUT);
        false
    }
}

mod block {
    use super::{idl::codec::Text, sys::{Error, Result}, Card, Rc, RefCell, SECTOR};
    pub const MODEL_MAX: usize = 40;
    pub struct Device(pub Rc<RefCell<Card>>, pub Vec<u8>);
    impl Device {
        pub fn check_returns(&mut self) {}
        pub fn returned(&self) -> bool { false }
        pub fn reattach(&mut self) -> Result<()> { Ok(()) }
        pub fn kind(&self) -> usize { 1 }
        pub fn model(&self) -> Text<MODEL_MAX> { Text }
        pub fn read_only(&self) -> bool { false }
        pub fn sectors(&self) -> u64 { super::CARD as u64 }
        pub fn read(&mut self, at: u64, n: usize) -> Result<&[u8]> {
            let mut card = self.0.borrow_mut();
            if !card.answers(None) { return Err(Error::Peer); }
            self.1 = card.sectors[at as usize * SECTOR..(at as usize + n) * SECTOR].to_vec();
            Ok(&self.1)
        }
        pub fn write(&mut self, at: u64, data: &[u8]) -> Result<usize> {
            let mut card = self.0.borrow_mut();
            if !card.answers(Some((at, data))) { return Err(Error::Peer); }
            if card.replaced { card.other_writes += 1; }
            card.sectors[at as usize * SECTOR..][..data.len()].copy_from_slice(data);
            Ok(data.len() / SECTOR)
        }
        pub fn flush(&mut self) -> Result<()> { if self.0.borrow_mut().answers(None) { Ok(()) } else { Err(Error::Peer) } }
    }
}

struct Image<'a>(&'a mut Vec<u8>);
impl fat::Sectors for Image<'_> {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool { out.copy_from_slice(&self.0[lba as usize * SECTOR..][..SECTOR]); true }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool { self.0[lba as usize * SECTOR..][..SECTOR].copy_from_slice(data); true }
    fn flush(&mut self) -> bool { true }
    fn sectors(&self) -> u64 { CARD as u64 }
    fn writable(&self) -> bool { true }
}

const RECORD: [u8; SECTOR] = [0xc5; SECTOR]; // the confirmed boot record, which nothing here may touch

fn formatted(label: &str) -> Vec<u8> {
    let mut sectors = vec![0u8; CARD * SECTOR];
    fat::format(&mut Image(&mut sectors), label, 0).ok().unwrap();
    let mut v = Volume::mount(Image(&mut sectors)).ok().unwrap();
    let root = v.root();
    let mut node = v.create(&root, "BOOT0", false, 0).unwrap();
    v.write(&mut node, 0, &RECORD, 0).unwrap();
    v.flush().unwrap();
    drop(v);
    sectors
}

fn mounted(silent: Vec<(usize, usize, usize)>) -> (Volume<Disk>, Rc<RefCell<Card>>) {
    let card = Rc::new(RefCell::new(Card { sectors: formatted("CARD"), ..Card::default() }));
    let mut volume = Volume::mount(Disk::new(Io::Whole(block::Device(card.clone(), Vec::new()))).unwrap()).ok().unwrap();
    volume.disk.mounted();
    let mut c = card.borrow_mut();
    (c.commands, c.silent) = (0, silent);
    drop(c);
    (volume, card)
}

/// A step of staging as updater/src/source.rs `patient` does it; `limit`: at most that many of its pauses.
fn patient<T>(limit: usize, quick: usize, step: impl FnMut() -> fat::Result<T>) -> fat::Result<T> {
    plan::tried(step, |e| plan::pauses(*e == Error::Io, quick).min(limit), |_, _, pause| time::sleep(pause as usize))
}

fn body() -> Vec<u8> { (0..175_208u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect() }

/// A file staged: made, written in pieces, flushed, read back; whether it is whole.
fn stage(v: &mut Volume<Disk>, limit: usize) -> fat::Result<bool> {
    let (root, body) = (v.root(), body());
    let mut node = patient(limit, 0, || match v.create(&root, "sunxi_mmc.elf", false, 0) { Err(Error::Exists) => v.lookup(&root, "sunxi_mmc.elf"), made => made })?;
    for (i, piece) in body.chunks(64 * 1024).enumerate() {
        patient(limit, plan::WRITE_AGAIN, || {
            for (k, part) in piece.chunks(16 * 1024).enumerate() { v.write(&mut node, (i * 64 * 1024 + k * 16 * 1024) as u32, part, 0)?; }
            Ok(())
        })?;
    }
    patient(limit, 0, || v.flush())?;
    let mut back = vec![0u8; body.len()];
    let n = patient(limit, 0, || v.read(&node, 0, &mut back))?;
    Ok(n == body.len() && back == body)
}

/// The card taken out and read elsewhere: the file whole, the boot record as it was, the volume in order.
fn in_a_reader(card: &Rc<RefCell<Card>>) {
    let mut sectors = card.borrow().sectors.clone();
    let mut v = Volume::mount(Image(&mut sectors)).ok().unwrap();
    let root = v.root();
    let (node, record) = (v.lookup(&root, "sunxi_mmc.elf").unwrap(), v.lookup(&root, "BOOT0").unwrap());
    let (mut file, mut kept) = (vec![0u8; body().len()], [0u8; SECTOR]);
    assert_eq!((v.read(&node, 0, &mut file), v.read(&record, 0, &mut kept)), (Ok(body().len()), Ok(SECTOR)));
    assert!(file == body() && kept == RECORD);
    let report = v.check().unwrap();
    assert_eq!((report.lost, report.cross_linked, report.bad_chains, report.sizes, report.bad_entries), (0, 0, 0, 0, 0));
}

fn commands() -> usize {
    let (mut v, card) = mounted(vec![]);
    assert_eq!(stage(&mut v, 5), Ok(true));
    in_a_reader(&card);
    let n = card.borrow().commands;
    n
}

#[test]
fn a_card_silent_at_any_command_is_waited_for() {
    let n = commands();
    assert!(n > 8, "{} commands", n);
    for at in 1..=n {
        for (ms, written) in [(3_000, 16), (9_000, 0), (9_000, 128)] {
            let (mut v, card) = mounted(vec![(at, ms, written)]);
            assert_eq!(stage(&mut v, 5), Ok(true), "silent at command {} of {} for {} ms", at, n, ms);
            in_a_reader(&card);
        }
    }
}

#[test]
fn a_card_silent_twice_is_waited_for() {
    // As on the POCO's boot 206: back 11 s after its limit, silent again at the first command, back 26 s after it.
    let n = commands();
    for at in 1..=n {
        let (mut v, card) = mounted(vec![(at, 9_000, 16), (at + 1, 3_000, 0)]);
        assert_eq!(stage(&mut v, 5), Ok(true), "silent at command {} of {} and again", at, n);
        in_a_reader(&card);
    }
}

#[test]
fn the_short_pauses_alone_never_reach_the_card_again() {
    // What the updater did before: every try after the first inside the 10 s in which the card is not asked.
    let (mut v, card) = mounted(vec![(4, 3_000, 16)]);
    assert_eq!(stage(&mut v, plan::WRITE_AGAIN), Err(Error::Io));
    assert_eq!(card.borrow().commands, 4);
    // So the longer pauses are longer than that silence, and there are two.
    assert!(plan::AGAIN_MS[plan::WRITE_AGAIN..].iter().all(|&ms| ms as u64 > disk::QUIET_MS) && plan::AGAIN_MS.len() - plan::WRITE_AGAIN == 2);
    assert!(plan::CONFIRM_AGAIN_MS as u64 > disk::QUIET_MS);
}

#[test]
fn another_card_put_in_meanwhile_gets_no_write() {
    for at in 1..=commands() {
        let (mut v, card) = mounted(vec![(at, 3_000, 16)]);
        let other = formatted("OTHER");
        card.borrow_mut().other = Some(other.clone());
        let staged = stage(&mut v, 5);
        assert!(staged.is_err(), "command {}: {:?}", at, staged);
        let card = card.borrow();
        assert!(card.replaced && card.other_writes == 0 && card.sectors == other, "command {}: the other card was written", at);
    }
}

#[test]
fn a_card_that_never_answers_ends_the_step_in_time() {
    let (mut v, card) = mounted(vec![(4, usize::MAX / 2, 16)]);
    let start = time::uptime_ms();
    assert_eq!(stage(&mut v, 5), Err(Error::Io));
    let took = time::uptime_ms() - start;
    // The first try and the two past the silence reach it; each ends at the driver's limit.
    assert_eq!((took, card.borrow().commands), (23_700 + 3 * TIMEOUT, 6));
}
