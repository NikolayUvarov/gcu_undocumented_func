//! Host tests of libmind/src/archive.rs (307-STO-0062; MC-4.4, 4.5, 4.8, 4.11): a recorder's archive on the block
//! store's own logic (blockstore/src/store.rs on a simulated medium). Segments written in pieces, committed and read
//! back by SHA-256 after the store is mounted again, numbering going on there; an info's encoding strict; generations
//! rotated by count into a fixed set of slots, so the store's names stay bounded however long the recording, a removed
//! generation no longer counted by the quota and what it held freed by a collection the writer leaves for room;
//! generations removed for room, and a segment that meets a full store dropped and reported begun, not committed; a
//! medium stopped at each write of a recording, whole or torn, leaves every segment whose commit returned committed and
//! readable, the one being written begun or absent, and a writer that goes on after it; calendar times going back,
//! without a clock or after a reboot, kept as data and ordering nothing; three cameras written in turn while a reader
//! checks them, and two writers of one camera told of the conflict; a reader following a generation its writer moves,
//! and counting one removed, under it; a domain's limit taken as room; shapes not of the archive refused.
#![allow(dead_code)]
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../libmind/src/cid.rs"]
mod cid;
#[path = "../libmind/src/dag.rs"]
mod dag;
#[path = "../libmind/src/tree.rs"]
mod tree;
#[path = "../libmind/src/journal.rs"]
mod journal;
#[path = "../blockstore/src/store.rs"]
mod store;
#[path = "../libmind/src/archive.rs"]
mod archive;

use archive::{Error, Info, Seen, Store as _, Writer};
use cid::{Cid, Codec};
use dag::{Builder, CHUNK};
use journal::{Clock, Reading};
use std::cell::Cell;
use store::{hmac_sha256, Crypto, Device, Entry, Extent, Head, Pin, Store, Update, BUFFER, LEASE_NS, SECTOR};

/// A medium in memory. From write `stop` on (counted from the first), no write is made and no flush done; with `torn`,
/// that write makes its first sector alone.
struct Memory { data: Vec<u8>, writes: usize, stop: Option<usize>, torn: bool }
impl Memory {
    fn new(sectors: usize) -> Self { Memory { data: vec![0; sectors * SECTOR], writes: 0, stop: None, torn: false } }
    fn stopped(&self) -> bool { self.stop.is_some_and(|s| self.writes >= s) }
}
impl Device for &mut Memory {
    fn sectors(&self) -> u64 { (self.data.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { true }
    fn read(&mut self, lba: u64, out: &mut [u8]) -> bool { let at = lba as usize * SECTOR; out.copy_from_slice(&self.data[at..at + out.len()]); true }
    fn write(&mut self, lba: u64, data: &[u8]) -> bool {
        self.writes += 1;
        let at = lba as usize * SECTOR;
        if self.stopped() {
            if self.torn && self.stop == Some(self.writes) { self.data[at..at + SECTOR].copy_from_slice(&data[..SECTOR]); }
            return false;
        }
        self.data[at..at + data.len()].copy_from_slice(data);
        true
    }
    fn flush(&mut self) -> bool { !self.stopped() }
}

/// Records sealed by a tag alone (their bytes left plain), and a counter for random bytes (a domain's key): the archive
/// needs the store's logic, not its cipher, which tests/blockstore_host.rs covers.
struct Tagged(Cell<u64>);
impl Crypto for Tagged {
    fn seal(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16] { hmac_sha256(key, &[nonce, aad, data])[..16].try_into().unwrap() }
    fn open(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8], tag: &[u8; 16]) -> bool { hmac_sha256(key, &[nonce, aad, data])[..16] == *tag }
    fn random(&self, out: &mut [u8]) -> bool {
        for b in out.iter_mut() { self.0.set(self.0.get() + 1); *b = (self.0.get() * 0x9e37_79b9) as u8; }
        true
    }
}

/// The store's names a test gives it: few, so a leak of them shows.
const HEADS: usize = 12;

struct Room { index: Vec<Entry>, heads: Vec<Head>, pins: Vec<Pin>, holes: Vec<Extent>, buffer: Box<[u8; BUFFER]>, scratch: Box<[u8; CHUNK]> }
impl Room {
    fn new(sectors: usize) -> Self {
        Room { index: vec![Entry::EMPTY; store::slots_for(sectors as u64)], heads: vec![Head::EMPTY; HEADS], pins: vec![Pin::EMPTY; 4], holes: vec![Extent::EMPTY; 256], buffer: Box::new([0; BUFFER]), scratch: Box::new([0; CHUNK]) }
    }
}

type Local<'a> = Store<'a, &'a mut Memory>;

/// The badge the recorder publishes with.
const OWNER: u16 = 9;

/// The store as the archive needs it, in its volume or in a domain whose limit is the room.
struct Arch<'s, 'a> { s: &'s mut Local<'a>, domain: Option<u16> }

fn error(e: store::Error) -> Error {
    match e {
        store::Error::Conflict => Error::Conflict,
        store::Error::Full => Error::Full,
        store::Error::Quota => Error::Quota,
        store::Error::Incomplete => Error::Missing,
        store::Error::Corrupt => Error::Corrupt,
        _ => Error::Store,
    }
}

fn moved_error(e: store::Error) -> Error { if e == store::Error::NotFound { Error::Conflict } else { error(e) } }

impl dag::Blocks for Arch<'_, '_> {
    fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, dag::Error> { dag::Blocks::put(self.s, codec, data) }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> { dag::Blocks::get(self.s, cid, out) }
    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> { dag::Blocks::has(self.s, cid) }
}

impl archive::Store for Arch<'_, '_> {
    fn head(&mut self, name: &str) -> Result<(u64, Option<Cid>), Error> { self.s.snapshot(name.as_bytes()).map_err(error) }
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<u64, Error> { self.s.publish(name.as_bytes(), expected, root, OWNER).map_err(error) }
    // A name removed since is not at the version expected.
    fn unpublish(&mut self, name: &str, expected: u64) -> Result<u64, Error> { self.s.unpublish(name.as_bytes(), expected, OWNER).map_err(moved_error) }
    fn publish_with(&mut self, name: &str, expected: u64, root: &Cid, other: &str, other_expected: u64, other_root: Option<&Cid>) -> Result<u64, Error> {
        let updates = [Update { name: name.as_bytes(), expected, root: Some(*root) }, Update { name: other.as_bytes(), expected: other_expected, root: other_root.copied() }];
        self.s.commit(&updates, OWNER).map(|v| v[0]).map_err(moved_error)
    }
    fn collect(&mut self) -> Result<(), Error> { self.s.collect().map(|_| ()).map_err(error) }
    fn names(&mut self, prefix: &str, after: &str, each: &mut dyn FnMut(&str, u64, &Cid)) -> Result<usize, Error> {
        // Pages of 16, as the service answers.
        let mut n = 0;
        for (name, version, root) in self.s.names(prefix.as_bytes(), after.as_bytes()).map_err(error)?.take(16) { each(std::str::from_utf8(name).unwrap(), version, &root); n += 1; }
        Ok(n)
    }
    // As `blocks archive` reads it: the owner's account, the index's slots, and the domain's limit where it may be read.
    fn room(&mut self) -> Result<u64, Error> {
        let (s, u) = (self.s.stats(), self.s.usage(OWNER));
        let mut room = u.quota.saturating_sub(u.retained).min((s.capacity - s.blocks) as u64 * CHUNK as u64);
        if let Some(id) = self.domain {
            let u = self.s.domain_usage(id, OWNER).map_err(error)?;
            room = room.min(u.quota.saturating_sub(u.retained));
        }
        Ok(room)
    }
}

fn mount<'a>(medium: &'a mut Memory, room: &'a mut Room, crypto: &'a Tagged, now: u64) -> Local<'a> {
    Store::mount(medium, crypto, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, now).unwrap()
}

/// Runs a test on a thread with room for the store's state and the builder.
fn run(test: impl FnOnce() + Send + 'static) {
    if let Err(panic) = std::thread::Builder::new().stack_size(64 << 20).spawn(test).unwrap().join() { std::panic::resume_unwind(panic); }
}

fn pattern(seed: u64, len: usize) -> Vec<u8> { (0..len).map(|i| ((i as u64 * 31 + seed * 7 + 1) % 251) as u8).collect() }

fn sha(data: &[u8]) -> [u8; 32] { let mut h = sha256::Sha256::new(); h.update(data); h.finish() }

/// The buffers a writer and a reader use, and the builder.
struct Tools { b: Box<Builder>, buffer: Box<[u8; CHUNK]>, scratch: Box<[u8; CHUNK]>, nodes: Box<[u8; CHUNK]>, chunk: Box<[u8; CHUNK]> }
impl Tools {
    fn new() -> Self { Tools { b: Box::new(Builder::new()), buffer: Box::new([0; CHUNK]), scratch: Box::new([0; CHUNK]), nodes: Box::new([0; CHUNK]), chunk: Box::new([0; CHUNK]) } }
}

fn at(ns: u64) -> Reading { Reading { monotonic: ns, calendar: 1_700_000_000 + ns / 1_000_000_000, clock: Clock::Network } }

fn pre() -> archive::Prefix { archive::prefix("rec").unwrap() }
fn cam(name: &str) -> archive::Camera { archive::camera(name).unwrap() }

/// Records one segment of `data` in pieces of `piece` bytes from `now`: begun, written, committed.
fn record(a: &mut Arch, w: &mut Writer, t: &mut Tools, now: u64, data: &[u8], piece: usize) -> Result<archive::Committed, Error> {
    w.begin(a, &mut t.b, at(now), &mut t.buffer, &mut t.scratch)?;
    for part in data.chunks(piece) { w.write(a, &mut t.b, part)?; }
    w.commit(a, &mut t.b, at(now + 1_000_000), &mut t.buffer, &mut t.scratch)
}

/// Every segment of a camera the store holds, oldest first: its number, and its bytes if committed.
fn listed(a: &mut Arch, camera: &archive::Camera, t: &mut Tools) -> Vec<(u64, Option<Vec<u8>>)> {
    let held = archive::generations(a, &pre(), camera, &mut t.buffer, &mut t.scratch).unwrap();
    let mut found = Vec::new();
    for k in 0..held.len() {
        let g = held.get(k).unwrap();
        archive::segments(a, camera, &g, &mut t.buffer, &mut t.scratch, |_, seen| { found.push(seen); Ok(()) }).unwrap();
    }
    found.into_iter().map(|seen| match seen {
        Seen::Begun(i) => (i.segment, None),
        Seen::Committed(i, data) => {
            let mut bytes = Vec::new();
            archive::read(a, &i, &data, &mut t.nodes, &mut t.chunk, |off, part| { assert_eq!(off as usize, bytes.len()); bytes.extend_from_slice(part) }).unwrap();
            (i.segment, Some(bytes))
        }
    }).collect()
}

fn check(a: &mut Arch, camera: &archive::Camera, t: &mut Tools) -> archive::Checked {
    archive::check(a, &pre(), camera, [&mut t.buffer, &mut t.scratch, &mut t.nodes, &mut t.chunk]).unwrap()
}

#[test]
fn infos_are_strict() {
    let info = Info { camera: cam("front"), segment: 42, start: 7, calendar: 1_700_000_000, clock: Clock::Chip, done: Some(archive::Done { end: 9, bytes: 3, sha256: sha(b"abc") }) };
    let mut out = [0u8; archive::INFO];
    let len = archive::encode(&info, &mut out);
    let text = std::str::from_utf8(&out[..len]).unwrap().to_string();
    assert!(text.starts_with("MIND-SEGMENT 1\ncamera front\nsegment 42\nstart 7\ncalendar 1700000000 chip\nend 9\nbytes 3\nsha256 ba7816bf"));
    assert_eq!(archive::decode(text.as_bytes()), Ok(info));
    let begun = Info { done: None, ..info };
    let len = archive::encode(&begun, &mut out);
    assert_eq!(archive::decode(&out[..len]), Ok(begun));
    // Another schema, another form of a number or of the hash, a line more or less, another clock, a camera not one.
    for bad in [text.replace("SEGMENT 1", "SEGMENT 2"), text.replace("segment 42", "segment 042"), text.replace("ba7816bf", "BA7816BF"), format!("{text}\n"),
                text.replace("\nbytes 3", ""), text.replace("chip", "gps"), text.replace("front", "Front"), text.replace("segment 42", "segment 0"), text.replace(" 7\n", "  7\n")] {
        assert_eq!(archive::decode(bad.as_bytes()), Err(Error::Format), "{bad}");
    }
    assert!(archive::camera("a-b_9").is_some() && archive::camera("").is_none() && archive::camera("x".repeat(17).as_str()).is_none() && archive::camera("a/b").is_none());
    assert!(archive::prefix("cam/rec.1").is_some() && archive::prefix("/rec").is_none() && archive::prefix("rec/").is_none() && archive::prefix("r e").is_none());
    assert!(archive::prefix(&"p".repeat(archive::PREFIX)).is_some() && archive::prefix(&"p".repeat(archive::PREFIX + 1)).is_none());
    let longest = archive::slot_name(&archive::prefix(&"p".repeat(archive::PREFIX)).unwrap(), &cam(&"c".repeat(archive::CAMERA)), 31);
    assert_eq!(longest.as_str().len(), archive::NAME);
    assert!(longest.as_str().ends_with("c.31"));
}

#[test]
fn recorded_segments_read_back_after_a_mount() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(16384), Tagged(Cell::new(0)), Tools::new());
        let sizes = [0usize, 1, CHUNK, 100_000, 300_001];
        {
            let mut room = Room::new(16384);
            let mut s = mount(&mut medium, &mut room, &crypto, 0);
            let mut a = Arch { s: &mut s, domain: None };
            let (mut w, opened) = Writer::open(&mut a, &pre(), &cam("front"), 3, 4, 0, &mut t.buffer, &mut t.scratch).unwrap();
            assert_eq!(opened, archive::Opened { generations: 0, next: 1, incomplete: None });
            for (k, &size) in sizes.iter().enumerate() {
                let data = pattern(k as u64, size);
                let c = record(&mut a, &mut w, &mut t, k as u64 * 10_000_000_000, &data, 4000).unwrap();
                assert_eq!((c.info.segment, c.info.done.unwrap().bytes, c.info.done.unwrap().sha256), (k as u64 + 1, size as u64, sha(&data)));
                assert_eq!(c.generation, 1 + k as u32 / 3);
            }
            // A segment begun and not committed when the writer stops.
            w.begin(&mut a, &mut t.b, at(60_000_000_000), &mut t.buffer, &mut t.scratch).unwrap();
            w.write(&mut a, &mut t.b, &pattern(9, 5000)).unwrap();
        }
        let mut room = Room::new(16384);
        let mut s = mount(&mut medium, &mut room, &crypto, 70_000_000_000);
        let mut a = Arch { s: &mut s, domain: None };
        let found = listed(&mut a, &cam("front"), &mut t);
        let mut expected: Vec<(u64, Option<Vec<u8>>)> = sizes.iter().enumerate().map(|(k, &size)| (k as u64 + 1, Some(pattern(k as u64, size)))).collect();
        expected.push((6, None));
        assert_eq!(found, expected);
        assert_eq!(check(&mut a, &cam("front"), &mut t), archive::Checked { generations: 2, committed: 5, begun: 1, bytes: sizes.iter().sum::<usize>() as u64, removed: 0 });
        assert_eq!(archive::find(&mut a, &pre(), &cam("front"), 6, &mut t.buffer, &mut t.scratch), Err(Error::NotCommitted(6)));
        assert_eq!(archive::find(&mut a, &pre(), &cam("front"), 7, &mut t.buffer, &mut t.scratch), Err(Error::NotFound));
        let (info, _) = archive::find(&mut a, &pre(), &cam("front"), 4, &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!(info.done.unwrap().sha256, sha(&pattern(3, 100_000)));
        // Another camera has nothing.
        assert!(listed(&mut a, &cam("back"), &mut t).is_empty());
        // A writer opened again is told of the segment cut, and goes on after it.
        let (mut w, opened) = Writer::open(&mut a, &pre(), &cam("front"), 3, 4, 0, &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!((opened.generations, opened.next, opened.incomplete.map(|i| i.segment)), (2, 7, Some(6)));
        let c = record(&mut a, &mut w, &mut t, 80_000_000_000, &pattern(7, 20_000), 20_000).unwrap();
        assert_eq!((c.info.segment, c.generation), (7, 3));
        assert_eq!(listed(&mut a, &cam("front"), &mut t).iter().map(|(n, d)| (*n, d.is_some())).collect::<Vec<_>>(), [(1, true), (2, true), (3, true), (4, true), (5, true), (6, false), (7, true)]);
        // Calls out of order.
        assert_eq!(w.write(&mut a, &mut t.b, b"x"), Err(Error::Invalid));
        assert_eq!(w.commit(&mut a, &mut t.b, at(90_000_000_000), &mut t.buffer, &mut t.scratch).map(|_| ()), Err(Error::Invalid));
        w.begin(&mut a, &mut t.b, at(90_000_000_000), &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!(w.begin(&mut a, &mut t.b, at(90_000_000_000), &mut t.buffer, &mut t.scratch).map(|_| ()), Err(Error::Invalid));
        assert!(Writer::open(&mut a, &pre(), &cam("front"), 0, 4, 0, &mut t.buffer, &mut t.scratch).is_err());
        assert!(Writer::open(&mut a, &pre(), &cam("front"), 3, 1, 0, &mut t.buffer, &mut t.scratch).is_err());
        assert!(Writer::open(&mut a, &pre(), &cam("front"), archive::SEGMENTS + 1, 4, 0, &mut t.buffer, &mut t.scratch).is_err());
    });
}

#[test]
fn generations_rotate_through_bounded_slots() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(16384), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(16384);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let mut a = Arch { s: &mut s, domain: None };
        // 2 segments a generation, 3 slots: 120 segments are 60 generations, far more than the store's names.
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("side"), 2, 3, 0, &mut t.buffer, &mut t.scratch).unwrap();
        let mut now = 0;
        for n in 1..=120u64 {
            now += LEASE_NS / 4;
            a.s.set_time(now);
            let data = pattern(n, 20_000 + n as usize);
            let c = record(&mut a, &mut w, &mut t, now, &data, 7000).unwrap();
            assert_eq!((c.info.segment, c.generation), (n, (n as u32 + 1) / 2));
            // Never more than 3 generations' slots and one free among the store's names.
            assert!(a.s.stats().names <= 4, "names {}", a.s.stats().names);
        }
        let found = listed(&mut a, &cam("side"), &mut t);
        assert_eq!(found.iter().map(|(n, _)| *n).collect::<Vec<_>>(), (115..=120).collect::<Vec<_>>());
        for (n, data) in found { assert_eq!(data, Some(pattern(n, 20_000 + n as usize))); }
        assert_eq!(archive::find(&mut a, &pre(), &cam("side"), 114, &mut t.buffer, &mut t.scratch), Err(Error::NotFound));
        // The owner's account counts each generation once, one version of it kept, and no removed one, collected or not.
        let kept: u64 = (115..=120u64).map(|n| 20_000 + n).sum();
        let retained = a.s.usage(OWNER).retained;
        assert!(retained >= kept && retained < kept + 4096, "{retained} retained for {kept}");
        // The writer collected nothing, as it had room: the removed generations' blocks are still on the medium.
        assert!(a.s.stats().bytes > 10 * kept, "{} held", a.s.stats().bytes);
        // What they held is freed by a collection once their leases end: the store holds about what is kept.
        a.s.set_time(now + 2 * LEASE_NS);
        a.s.collect().unwrap();
        let bytes = a.s.stats().bytes;
        assert!(bytes >= kept && bytes < kept + 64 * 1024, "{bytes} held for {kept}");
        let held = archive::generations(&mut a, &pre(), &cam("side"), &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!((held.len(), held.oldest().unwrap().number, held.newest().unwrap().number), (3, 58, 60));
    });
}

#[test]
fn room_is_made_by_removing_old_generations_and_a_full_store_drops_the_segment() {
    run(|| {
        // 2 MiB of medium; 400 KB segments, 2 a generation.
        let (mut medium, crypto, mut t) = (Memory::new(4096), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(4096);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let mut a = Arch { s: &mut s, domain: None };
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("door"), 2, 8, 500_000, &mut t.buffer, &mut t.scratch).unwrap();
        let mut now = 0;
        let mut removed = 0;
        for n in 1..=12u64 {
            now += 2 * LEASE_NS;
            a.s.set_time(now);
            w.begin(&mut a, &mut t.b, at(now), &mut t.buffer, &mut t.scratch).map(|b| removed += b.removed).unwrap();
            for part in pattern(n, 400_000).chunks(16384) { w.write(&mut a, &mut t.b, part).unwrap(); }
            w.commit(&mut a, &mut t.b, at(now + 1), &mut t.buffer, &mut t.scratch).unwrap();
        }
        assert!(removed >= 4, "removed {removed}");
        let found = listed(&mut a, &cam("door"), &mut t);
        assert!(found.len() >= 2 && found.iter().all(|(n, d)| d.as_deref() == Some(&pattern(*n, 400_000)[..])));
        assert_eq!(found.last().unwrap().0, 12);
        // A segment larger than the medium: refused on the way, dropped, and reported begun; the next one goes on.
        now += 2 * LEASE_NS;
        a.s.set_time(now);
        w.reserve = 0;
        w.begin(&mut a, &mut t.b, at(now), &mut t.buffer, &mut t.scratch).unwrap();
        let mut refused = None;
        for part in pattern(13, 4 << 20).chunks(16384) {
            if let Err(e) = w.write(&mut a, &mut t.b, part) { refused = Some(e); break; }
        }
        assert_eq!(refused, Some(Error::Full));
        assert_eq!(w.writing(), None);
        assert_eq!(archive::find(&mut a, &pre(), &cam("door"), 13, &mut t.buffer, &mut t.scratch), Err(Error::NotCommitted(13)));
        now += 2 * LEASE_NS;
        a.s.set_time(now);
        w.reserve = 500_000;
        let c = record(&mut a, &mut w, &mut t, now, &pattern(14, 100_000), 16384).unwrap();
        assert_eq!(c.info.segment, 14);
        let checked = check(&mut a, &cam("door"), &mut t);
        assert!(checked.committed >= 1 && checked.begun == 1, "{checked:?}");
        // Room no generation but the current one can make.
        w.reserve = u64::MAX;
        assert_eq!(w.begin(&mut a, &mut t.b, at(now + 5), &mut t.buffer, &mut t.scratch).map(|_| ()), Err(Error::NoOlder));
        assert_eq!(archive::generations(&mut a, &pre(), &cam("door"), &mut t.buffer, &mut t.scratch).unwrap().len(), 1);
    });
}

/// The recording a cut test makes: three segments of two cameras' worth of writes, and a fourth begun.
fn cut_recording(a: &mut Arch, t: &mut Tools, done: &mut Vec<u64>) -> Result<(), Error> {
    let (mut w, _) = Writer::open(a, &pre(), &cam("cut"), 2, 3, 0, &mut t.buffer, &mut t.scratch)?;
    for n in 1..=3u64 {
        let c = record(a, &mut w, t, n * 1_000_000_000, &pattern(n, 20_000 * n as usize), 9000)?;
        done.push(c.info.segment);
    }
    w.begin(a, &mut t.b, at(9_000_000_000), &mut t.buffer, &mut t.scratch)?;
    w.write(a, &mut t.b, &pattern(4, 30_000))?;
    Ok(())
}

#[test]
fn a_medium_stopped_at_each_write_leaves_committed_segments_whole() {
    run(|| {
        let crypto = Tagged(Cell::new(0));
        let mut t = Tools::new();
        // The recording's writes, not stopped.
        let mut medium = Memory::new(4096);
        let total = {
            let mut room = Room::new(4096);
            let mut s = mount(&mut medium, &mut room, &crypto, 0);
            let start = s.device().writes;
            let mut a = Arch { s: &mut s, domain: None };
            cut_recording(&mut a, &mut t, &mut Vec::new()).unwrap();
            a.s.device().writes - start
        };
        assert!(total > 20, "{total} writes");
        for k in 1..=total {
            for torn in [false, true] {
                let mut medium = Memory::new(4096);
                let mut done = Vec::new();
                {
                    let mut room = Room::new(4096);
                    let mut s = mount(&mut medium, &mut room, &crypto, 0);
                    let start = s.device().writes;
                    (s.device().stop, s.device().torn) = (Some(start + k), torn);
                    let mut a = Arch { s: &mut s, domain: None };
                    assert!(cut_recording(&mut a, &mut t, &mut done).is_err(), "write {k} stopped nothing");
                }
                medium.stop = None;
                let mut room = Room::new(4096);
                let mut s = mount(&mut medium, &mut room, &crypto, LEASE_NS);
                let mut a = Arch { s: &mut s, domain: None };
                let found = listed(&mut a, &cam("cut"), &mut t);
                // Every segment whose commit returned is committed, whole; past them, at most the one being written, begun
                // or committed.
                for &n in &done { assert!(found.contains(&(n, Some(pattern(n, 20_000 * n as usize)))), "write {k} torn {torn}: {n} lost"); }
                assert!(found.len() <= done.len() + 1, "write {k}: {:?}", found.iter().map(|(n, _)| *n).collect::<Vec<_>>());
                for (n, data) in &found { if let Some(d) = data { assert_eq!(d, &pattern(*n, 20_000 * *n as usize)); } }
                check(&mut a, &cam("cut"), &mut t);
                // A writer goes on after it, never reusing a number.
                let (mut w, opened) = Writer::open(&mut a, &pre(), &cam("cut"), 2, 3, 0, &mut t.buffer, &mut t.scratch).unwrap();
                assert_eq!(opened.next, found.last().map_or(1, |(n, _)| n + 1));
                // The cut segment's orphans: once their lease from the mount has passed, a collection frees them, and
                // every block left is one a name retains.
                a.s.set_time(2 * LEASE_NS);
                a.s.collect().unwrap();
                let roots: Vec<Cid> = a.s.names(b"", b"").unwrap().map(|(_, _, root)| root).collect();
                let mut retained = std::collections::BTreeSet::new();
                for root in roots { a.s.walk(&root, |_, cid| { retained.insert(cid.to_bytes()); Ok(()) }).unwrap(); }
                assert_eq!(a.s.stats().blocks as usize, retained.len(), "write {k} torn {torn}");
                let c = record(&mut a, &mut w, &mut t, 2 * LEASE_NS, &pattern(99, 5000), 5000).unwrap();
                assert_eq!(c.info.segment, opened.next);
                check(&mut a, &cam("cut"), &mut t);
            }
        }
    });
}

#[test]
fn calendar_times_are_data_and_order_nothing() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(4096), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(4096);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let mut a = Arch { s: &mut s, domain: None };
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("clock"), 4, 3, 0, &mut t.buffer, &mut t.scratch).unwrap();
        // A network time, the chip's going back, none at all, and the monotonic time starting again after a reboot.
        let readings = [Reading { monotonic: 5_000, calendar: 1_800_000_000, clock: Clock::Network }, Reading { monotonic: 9_000, calendar: 1_600_000_000, clock: Clock::Chip },
                        Reading { monotonic: 12_000, calendar: 0, clock: Clock::None }, Reading { monotonic: 3, calendar: 1_800_000_100, clock: Clock::Network }];
        for (k, r) in readings.iter().enumerate() {
            w.begin(&mut a, &mut t.b, *r, &mut t.buffer, &mut t.scratch).unwrap();
            w.write(&mut a, &mut t.b, &pattern(k as u64, 100)).unwrap();
            let c = w.commit(&mut a, &mut t.b, Reading { monotonic: r.monotonic + 1, ..*r }, &mut t.buffer, &mut t.scratch).unwrap();
            assert_eq!(c.info.segment, k as u64 + 1);
        }
        let held = archive::generations(&mut a, &pre(), &cam("clock"), &mut t.buffer, &mut t.scratch).unwrap();
        let mut seen = Vec::new();
        archive::segments(&mut a, &cam("clock"), &held.get(0).unwrap(), &mut t.buffer, &mut t.scratch, |_, s| { seen.push(s); Ok(()) }).unwrap();
        let infos: Vec<_> = seen.iter().map(|s| match s { Seen::Committed(i, _) => *i, Seen::Begun(i) => *i }).collect();
        assert_eq!(infos.iter().map(|i| (i.segment, i.start, i.calendar, i.clock)).collect::<Vec<_>>(),
                   readings.iter().enumerate().map(|(k, r)| (k as u64 + 1, r.monotonic, r.calendar, r.clock)).collect::<Vec<_>>());
    });
}

#[test]
fn three_cameras_in_turn_a_reader_and_two_writers_of_one() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(32768), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(32768);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let mut a = Arch { s: &mut s, domain: None };
        let cams = [cam("a"), cam("b"), cam("c")];
        let (mut builders, mut writers) = (Vec::new(), Vec::new());
        for c in &cams {
            writers.push(Writer::open(&mut a, &pre(), c, 3, 2, 0, &mut t.buffer, &mut t.scratch).unwrap().0);
            builders.push(Box::new(Builder::new()));
        }
        let mut now = 0;
        for n in 1..=8u64 {
            for k in 0..3 { now += 1_000; writers[k].begin(&mut a, &mut builders[k], at(now), &mut t.buffer, &mut t.scratch).unwrap(); }
            // The three write in turn, a piece each, while a reader checks every camera.
            for piece in 0..4 {
                for k in 0..3 { writers[k].write(&mut a, &mut builders[k], &pattern(n * 10 + k as u64, 40_000)[piece * 10_000..(piece + 1) * 10_000]).unwrap(); }
                for c in &cams { check(&mut a, c, &mut t); }
            }
            for k in 0..3 { now += 1_000; writers[k].commit(&mut a, &mut builders[k], at(now), &mut t.buffer, &mut t.scratch).unwrap(); }
            if n % 3 == 0 { a.s.set_time(now + LEASE_NS * n); }
        }
        for (k, c) in cams.iter().enumerate() {
            let found = listed(&mut a, c, &mut t);
            assert_eq!(found.iter().map(|(n, _)| *n).collect::<Vec<_>>(), (4..=8).collect::<Vec<_>>());
            for (n, data) in found { assert_eq!(data, Some(pattern(n * 10 + k as u64, 40_000))); }
        }
        // A second writer of camera a: whichever publishes second is told of the conflict, and nothing of it is kept.
        let (mut other, _) = Writer::open(&mut a, &pre(), &cams[0], 3, 3, 0, &mut t.buffer, &mut t.scratch).unwrap();
        let (mut ob, first) = (Box::new(Builder::new()), &mut writers[0]);
        first.begin(&mut a, &mut builders[0], at(now + 1), &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!(other.begin(&mut a, &mut ob, at(now + 2), &mut t.buffer, &mut t.scratch).map(|_| ()), Err(Error::Conflict));
        first.write(&mut a, &mut builders[0], b"first").unwrap();
        assert_eq!(first.commit(&mut a, &mut builders[0], at(now + 3), &mut t.buffer, &mut t.scratch).unwrap().info.segment, 9);
        let (mut other, opened) = Writer::open(&mut a, &pre(), &cams[0], 3, 3, 0, &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!(opened.next, 10);
        other.begin(&mut a, &mut ob, at(now + 4), &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!(first.begin(&mut a, &mut builders[0], at(now + 5), &mut t.buffer, &mut t.scratch).map(|_| ()), Err(Error::Conflict));
        other.write(&mut a, &mut ob, b"other").unwrap();
        other.commit(&mut a, &mut ob, at(now + 6), &mut t.buffer, &mut t.scratch).unwrap();
        let found = listed(&mut a, &cams[0], &mut t);
        assert_eq!(&found[found.len() - 2..], [(9, Some(b"first".to_vec())), (10, Some(b"other".to_vec()))]);
        check(&mut a, &cams[0], &mut t);
        // Two writers of a new camera: one begins its first generation, the other is told of the conflict.
        let (mut one, _) = Writer::open(&mut a, &pre(), &cam("d"), 3, 2, 0, &mut t.buffer, &mut t.scratch).unwrap();
        let (mut two, _) = Writer::open(&mut a, &pre(), &cam("d"), 3, 2, 0, &mut t.buffer, &mut t.scratch).unwrap();
        one.begin(&mut a, &mut builders[1], at(now + 7), &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!(two.begin(&mut a, &mut ob, at(now + 8), &mut t.buffer, &mut t.scratch).map(|_| ()), Err(Error::Conflict));
        one.commit(&mut a, &mut builders[1], at(now + 9), &mut t.buffer, &mut t.scratch).unwrap();
        assert_eq!(listed(&mut a, &cam("d"), &mut t), [(1, Some(Vec::new()))]);
    });
}

/// A reader's store on which, at its `at`-th block read, the camera's writer goes on: `then` runs once, as a writer
/// running beside the reader would between two of its calls.
struct Racing<'r, 's, 'a> { a: &'r mut Arch<'s, 'a>, gets: usize, at: usize, w: Writer, t: Tools, then: fn(&mut Arch<'_, '_>, &mut Writer, &mut Tools) }
impl dag::Blocks for Racing<'_, '_, '_> {
    fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, dag::Error> { dag::Blocks::put(self.a, codec, data) }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        self.gets += 1;
        if self.gets == self.at { (self.then)(self.a, &mut self.w, &mut self.t); }
        dag::Blocks::get(self.a, cid, out)
    }
    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> { dag::Blocks::has(self.a, cid) }
}
impl archive::Store for Racing<'_, '_, '_> {
    fn head(&mut self, name: &str) -> Result<(u64, Option<Cid>), Error> { self.a.head(name) }
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<u64, Error> { self.a.publish(name, expected, root) }
    fn unpublish(&mut self, name: &str, expected: u64) -> Result<u64, Error> { self.a.unpublish(name, expected) }
    fn publish_with(&mut self, name: &str, expected: u64, root: &Cid, other: &str, other_expected: u64, other_root: Option<&Cid>) -> Result<u64, Error> {
        self.a.publish_with(name, expected, root, other, other_expected, other_root)
    }
    fn collect(&mut self) -> Result<(), Error> { self.a.collect() }
    fn names(&mut self, prefix: &str, after: &str, each: &mut dyn FnMut(&str, u64, &Cid)) -> Result<usize, Error> { self.a.names(prefix, after, each) }
    fn room(&mut self) -> Result<u64, Error> { self.a.room() }
}

#[test]
fn a_reader_follows_generations_its_writer_moves_or_removes() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(16384), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(16384);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let mut a = Arch { s: &mut s, domain: None };
        // Moved: segments 1 and 2 committed, 3 being written. While a check reads segment 1, the writer commits 3 (its
        // generation moved to another slot) and a collection frees the directory and the info it had.
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("move"), 4, 3, 0, &mut t.buffer, &mut t.scratch).unwrap();
        for n in 1..=2 { record(&mut a, &mut w, &mut t, n * 1_000, &pattern(n, 20_000), 5000).unwrap(); }
        let mut wt = Tools::new();
        w.begin(&mut a, &mut wt.b, at(3_000), &mut wt.buffer, &mut wt.scratch).unwrap();
        w.write(&mut a, &mut wt.b, &pattern(3, 20_000)).unwrap();
        let then: fn(&mut Arch<'_, '_>, &mut Writer, &mut Tools) = |a, w, t| {
            w.commit(a, &mut t.b, at(4_000), &mut t.buffer, &mut t.scratch).unwrap();
            a.s.set_time(2 * LEASE_NS);
            a.collect().unwrap();
        };
        let mut r = Racing { a: &mut a, gets: 0, at: 6, w, t: wt, then };
        let checked = archive::check(&mut r, &pre(), &cam("move"), [&mut t.buffer, &mut t.scratch, &mut t.nodes, &mut t.chunk]).unwrap();
        assert!(r.gets >= r.at);
        assert_eq!(checked, archive::Checked { generations: 1, committed: 3, begun: 0, bytes: 60_000, removed: 0 });
        // Removed: two generations of two segments. While a check reads the first, the writer records two more, the
        // first generation removed for the third, and a collection runs.
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("gone"), 2, 2, 0, &mut t.buffer, &mut t.scratch).unwrap();
        a.s.set_time(3 * LEASE_NS);
        for n in 1..=4 { record(&mut a, &mut w, &mut t, 3 * LEASE_NS + n * 1_000, &pattern(n, 20_000), 5000).unwrap(); }
        let then: fn(&mut Arch<'_, '_>, &mut Writer, &mut Tools) = |a, w, t| {
            a.s.set_time(6 * LEASE_NS);
            for n in 5..=6 { record(a, w, t, 6 * LEASE_NS + n * 1_000, &pattern(n, 20_000), 5000).unwrap(); }
            a.collect().unwrap();
        };
        let mut r = Racing { a: &mut a, gets: 0, at: 7, w, t: Tools::new(), then };
        let checked = archive::check(&mut r, &pre(), &cam("gone"), [&mut t.buffer, &mut t.scratch, &mut t.nodes, &mut t.chunk]).unwrap();
        assert!(r.gets >= r.at);
        assert_eq!(checked, archive::Checked { generations: 1, committed: 2, begun: 0, bytes: 40_000, removed: 1 });
        assert_eq!(listed(&mut a, &cam("gone"), &mut t).iter().map(|(n, _)| *n).collect::<Vec<_>>(), [3, 4, 5, 6]);
    });
}

#[test]
fn a_domains_limit_is_the_room() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(16384), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(16384);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let id = s.domain_create_limited(OWNER, 1024).unwrap();
        s.set_domain(id).unwrap();
        let mut a = Arch { s: &mut s, domain: Some(id) };
        assert!(archive::Store::room(&mut a).unwrap() <= 1024 * 1024);
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("dom"), 2, 8, 300_000, &mut t.buffer, &mut t.scratch).unwrap();
        let mut now = 0;
        for n in 1..=20u64 {
            now += 2 * LEASE_NS;
            a.s.set_time(now);
            record(&mut a, &mut w, &mut t, now, &pattern(n, 200_000), 16384).unwrap();
            let u = a.s.domain_usage(id, OWNER).unwrap();
            assert!(u.retained <= u.quota, "{u:?}");
        }
        let found = listed(&mut a, &cam("dom"), &mut t);
        assert!(found.len() >= 2 && found[0].0 > 1 && found.last().unwrap().0 == 20, "{:?}", found.iter().map(|(n, _)| *n).collect::<Vec<_>>());
        for (n, data) in found { assert_eq!(data, Some(pattern(n, 200_000))); }
    });
}

#[test]
fn a_domains_limit_unread_is_met_by_removing_generations() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(16384), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(16384);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let id = s.domain_create_limited(OWNER, 1024).unwrap();
        s.set_domain(id).unwrap();
        // A domain's own client reads the owner's account, not the domain's limit: the room it sees is larger.
        let mut a = Arch { s: &mut s, domain: None };
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("blind"), 2, 8, 0, &mut t.buffer, &mut t.scratch).unwrap();
        let mut now = 0;
        for n in 1..=20u64 {
            now += 2 * LEASE_NS;
            a.s.set_time(now);
            record(&mut a, &mut w, &mut t, now, &pattern(n, 200_000), 16384).unwrap();
            let u = a.s.domain_usage(id, OWNER).unwrap();
            assert!(u.retained <= u.quota, "{u:?}");
        }
        let found = listed(&mut a, &cam("blind"), &mut t);
        assert!(found.len() >= 2 && found[0].0 > 1 && found.last().unwrap().0 == 20, "{:?}", found.iter().map(|(n, _)| *n).collect::<Vec<_>>());
        for (n, data) in found { assert_eq!(data, Some(pattern(n, 200_000))); }
    });
}

#[test]
fn shapes_not_of_the_archive_are_refused() {
    run(|| {
        let (mut medium, crypto, mut t) = (Memory::new(4096), Tagged(Cell::new(0)), Tools::new());
        let mut room = Room::new(4096);
        let mut s = mount(&mut medium, &mut room, &crypto, 0);
        let mut a = Arch { s: &mut s, domain: None };
        let (mut w, _) = Writer::open(&mut a, &pre(), &cam("odd"), 2, 3, 0, &mut t.buffer, &mut t.scratch).unwrap();
        record(&mut a, &mut w, &mut t, 1, b"segment", 7).unwrap();
        let file = dag::Blocks::put(&mut a, Codec::Raw, b"not a generation").unwrap();
        let mut dir = [0u8; CHUNK];
        // A name under the camera's that is no slot; a slot whose directory has no `generation`; one of another camera.
        let bare = tree::encode(&[tree::Entry { name: b"x", kind: tree::Kind::File, size: 16, cid: file }], &mut dir).unwrap();
        let bare = dag::Blocks::put(&mut a, Codec::DagCbor, &dir[..bare]).unwrap();
        for (name, root, expected) in [("rec/odd.x1", bare, Error::Format), ("rec/odd.05", bare, Error::Format)] {
            a.s.publish(name.as_bytes(), 0, &root, OWNER).unwrap();
            assert_eq!(archive::generations(&mut a, &pre(), &cam("odd"), &mut t.buffer, &mut t.scratch).map(|h| h.len()), Err(expected), "{name}");
            assert_eq!(Writer::open(&mut a, &pre(), &cam("odd"), 2, 3, 0, &mut t.buffer, &mut t.scratch).map(|_| ()), Err(expected));
            a.s.unpublish(name.as_bytes(), 1, OWNER).unwrap();
        }
        let other = archive::generations(&mut a, &pre(), &cam("odd"), &mut t.buffer, &mut t.scratch).unwrap().get(0).unwrap();
        a.s.publish(b"rec/other.00", 0, &other.root, OWNER).unwrap();
        assert_eq!(archive::generations(&mut a, &pre(), &cam("other"), &mut t.buffer, &mut t.scratch).map(|h| h.len()), Err(Error::Format));
        // The archive is unchanged by them.
        assert_eq!(listed(&mut a, &cam("odd"), &mut t), [(1, Some(b"segment".to_vec()))]);
    });
}
