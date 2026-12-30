//! Host tests of the block store's layout and logic (blockstore/src/store.rs, issue 300-STO-0002; MC-4.2, 4.8):
//! put and get by CID, blocks found again after a remount, a flipped byte detected and never returned, no sector
//! written twice, defined refusals for a full medium, a full index, a foreign or unknown medium and a read-only one;
//! the clients' rights by badge (libmind/src/blockstore.rs, issue 300-STO-0004); nodes stored only if they decode
//! (issue 301-STO-0002); names published by compare-and-swap once their root's object is complete (302-STO-0001);
//! collection by reachability with leases (303-STO-0001); pins with an owner and a quota, a name's history with explicit
//! links, removing a name (303-STO-0002..0004); the current names listed by prefix, page by page (300-STO-0018); sealed
//! records: nothing of a block, a CID or a name in the clear, a changed or moved record refused, a wrong key refused at
//! mount (308-STO-0021); memory domains, each under its own key, and a domain forgotten by destroying its key, its
//! records then refused and collected (308-STO-0023); directory nodes stored, and the files of a directory tree retained
//! by the name that holds it (311-STO-0027); a recovery key that opens a medium whose keeper lacks its volume key, its
//! text form, its rotation, a rotation cut anywhere, and its refusals (308-STO-0028).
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
#[path = "../blockstore/src/copies.rs"]
mod copies;
#[path = "../blockstore/src/ahead.rs"]
mod ahead;
#[path = "../libmind/src/blockstore.rs"]
mod rights;

use cid::{Cid, Codec};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use store::{hmac_sha256, kept_id, recover, record_sectors, sealed_sectors, superblock, Collected, Crypto, Damage, Device, Entry, Error, Extent, Head, Holder, Keeper, Mounted, Pin, Scrubbed, Stats, Store, Update, Usage, BLOCK_MAX, BUFFER, COMMIT_MAX, FIRST, FRAME, HEADER, HISTORY, KEY_CLEAR, KEY_KEPT, KEY_NONE, LAYOUT, LEASE_NS, NAME_MAX, PLACES, RECOVERIES, SECTOR, VOLUME};

/// A stand-in for ChaCha20-Poly1305, since the host tests build without crates: a keystream of splitmix64 seeded by
/// SHA-256(key, nonce), and a tag of two sums in the manner of FNV-1a, seeded by the key, over the nonce, the associated
/// data and the ciphertext, which any one changed byte changes. Not a cipher: enough to show what is sealed and what is
/// refused. The platform's cipher is the RustCrypto crate, tested by its own project.
struct Sealer { random: bool }
static SEALER: Sealer = Sealer { random: true };
static NO_RANDOM: Sealer = Sealer { random: false };
static RANDOM: AtomicU64 = AtomicU64::new(1);
fn keystream(key: &[u8; 32], nonce: &[u8; 12], data: &mut [u8]) {
    let mut h = sha256::Sha256::new();
    h.update(key);
    h.update(nonce);
    let mut x = u64::from_le_bytes(h.finish()[..8].try_into().unwrap());
    for chunk in data.chunks_mut(8) {
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        for (b, k) in chunk.iter_mut().zip((z ^ (z >> 31)).to_le_bytes()) { *b ^= k; }
    }
}
fn tag(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &[u8]) -> [u8; 16] {
    let (mut a, mut b) = (u64::from_le_bytes(key[..8].try_into().unwrap()), u64::from_le_bytes(key[8..16].try_into().unwrap()));
    for &byte in nonce.iter().chain(aad).chain(data) {
        a = (a ^ byte as u64).wrapping_mul(0x100_0000_01b3);
        b = (b.rotate_left(7) ^ byte as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    let mut t = [0u8; 16];
    t[..8].copy_from_slice(&a.to_le_bytes());
    t[8..].copy_from_slice(&b.to_le_bytes());
    t
}
impl Crypto for Sealer {
    fn seal(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16] {
        keystream(key, nonce, data);
        tag(key, nonce, aad, data)
    }
    fn open(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8], t: &[u8; 16]) -> bool {
        if tag(key, nonce, aad, data) != *t { return false; }
        keystream(key, nonce, data);
        true
    }
    fn random(&self, out: &mut [u8]) -> bool {
        if !self.random { return false; }
        for chunk in out.chunks_mut(32) { chunk.copy_from_slice(&sha256::digest(&RANDOM.fetch_add(1, Ordering::Relaxed).to_le_bytes())[..chunk.len()]); }
        true
    }
}

// The format again, written here from docs/storage rather than taken from store.rs: the keys a volume key (or a
// recovery record's key) gives, and a record's associated data.
fn keys(volume: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    (hmac_sha256(volume, &[b"MIND-STO seal"]), hmac_sha256(volume, &[b"MIND-STO nonce"]))
}
fn aad(frame: &[u8], lba: u64) -> Vec<u8> { [&frame[..16], &lba.to_le_bytes()[..]].concat() }

/// The first 32 bytes of HKDF-SHA-256 (RFC 5869) with a salt of up to 32 bytes, written here from the RFC.
fn hkdf(salt: &[u8], ikm: &[u8], info: &[u8]) -> [u8; 32] {
    let mut padded = [0u8; 32];
    padded[..salt.len()].copy_from_slice(salt);
    hmac_sha256(&hmac_sha256(&padded, &[ikm]), &[info, &[1]])
}

/// The record sealed in `bytes` (from its frame on) for sector `lba`, opened under keys from `volume`: the bytes of its
/// sectors after the frame, or none if no frame starts there or it does not open.
fn unseal(volume: &[u8; 32], lba: u64, bytes: &[u8]) -> Option<Vec<u8>> {
    if &bytes[..8] != b"MIND-SLD" || bytes[8..10] != LAYOUT.to_le_bytes() { return None; }
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let mut data = bytes.get(FRAME..n * SECTOR)?.to_vec();
    SEALER.open(&keys(volume).0, bytes[16..28].try_into().unwrap(), &aad(bytes, lba), &mut data, bytes[28..44].try_into().unwrap()).then_some(data)
}

/// Every record on the medium that opens, by its first sector, and every frame that does not (none).
fn records(medium: &Memory) -> Vec<(u64, Option<Vec<u8>>)> {
    let mut found = Vec::new();
    let mut lba = FIRST as usize;
    while lba < medium.writes.len() {
        let at = lba * SECTOR;
        let n = u32::from_le_bytes(medium.data[at + 12..at + 16].try_into().unwrap()) as usize;
        if medium.data[at..at + 8] == *b"MIND-SLD" && n >= 1 && lba + n <= medium.writes.len() {
            found.push((lba as u64, unseal(&medium.volume(), lba as u64, &medium.data[at..])));
            lba += n;
        } else {
            lba += 1;
        }
    }
    found
}

/// The first sector of each record that opens and starts with `magic`.
fn find(medium: &Memory, magic: &[u8; 8]) -> Vec<u64> {
    records(medium).into_iter().filter(|(_, r)| r.as_ref().is_some_and(|r| r.starts_with(magic))).map(|(lba, _)| lba).collect()
}

/// Seals `record` at `lba` as the store does, under the medium's key: how a test forges a record.
fn plant(medium: &mut Memory, lba: u64, record: &[u8]) { plant_in(medium, lba, record, VOLUME) }

/// The same with the frame's domain `domain`; still under the volume key, as the domains' key records are (0xFFFF).
fn plant_in(medium: &mut Memory, lba: u64, record: &[u8], domain: u16) { let volume = medium.volume(); plant_under(medium, lba, record, domain, &volume) }

/// The same under keys from `volume`.
fn plant_under(medium: &mut Memory, lba: u64, record: &[u8], domain: u16, volume: &[u8; 32]) {
    let n = sealed_sectors(record.len());
    let mut b = vec![0u8; n * SECTOR];
    b[..8].copy_from_slice(b"MIND-SLD");
    b[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    b[10..12].copy_from_slice(&domain.to_le_bytes());
    b[12..16].copy_from_slice(&(n as u32).to_le_bytes());
    b[FRAME..FRAME + record.len()].copy_from_slice(record);
    let nonce = [lba as u8; 12];
    let t = SEALER.seal(&keys(volume).0, &nonce, &aad(&b, lba), &mut b[FRAME..]);
    b[16..28].copy_from_slice(&nonce);
    b[28..44].copy_from_slice(&t);
    let at = lba as usize * SECTOR;
    medium.data[at..at + n * SECTOR].copy_from_slice(&b);
}

/// A medium in memory that counts how often each sector was written. `kept` is the volume key a test gives it when a
/// keeper keeps it, so that it knows a free marker; `stop_after` stops it, as a cut does, after that many writes and
/// flushes (`ops`): every later one fails and changes nothing, but that the first `torn` sectors of the write it came in
/// are on the medium. `lose` names a write by its number and the sectors of it that reach the medium, though the device
/// answers that all did (100005-STO-0066). `fail_flush` refuses every flush (309-STO-0040). With `cache` the device keeps
/// its writes in a cache until a flush: where each went, the bytes before it and its own (310-STO-0064).
#[derive(Clone)]
struct Memory { data: Vec<u8>, writes: Vec<u32>, writable: bool, fail_write: bool, flushes: usize, reads: usize, fail_read_at: Option<usize>, written: usize, fail_write_at: Option<usize>, kept: Option<[u8; 32]>, ops: usize, stop_after: Option<usize>, torn: usize, lose: Option<(usize, usize)>, fail_flush: bool, refuse_flush: bool, order: Vec<(u64, char)>, cache: Option<Vec<(usize, Vec<u8>, Vec<u8>)>> }
impl Memory {
    fn new(sectors: usize) -> Self { Self { data: vec![0; sectors * SECTOR], writes: vec![0; sectors], writable: true, fail_write: false, flushes: 0, reads: 0, fail_read_at: None, written: 0, fail_write_at: None, kept: None, ops: 0, stop_after: None, torn: 0, lose: None, fail_flush: false, refuse_flush: false, order: Vec::new(), cache: None } }
    fn flip(&mut self, sector: u64, byte: usize) { self.data[sector as usize * SECTOR + byte] ^= 0x10; }
    // The volume key: in the superblock, or the one the test gave for a key kept off the medium.
    fn volume(&self) -> [u8; 32] { self.kept.unwrap_or_else(|| self.data[48..80].try_into().unwrap()) }
    // A power cut: of the writes since the last flush, in whatever order the drive took them, only those `keeps` names
    // by their number are on the medium.
    fn cut_cache(&mut self, mut keeps: impl FnMut(usize) -> bool) {
        let Some(cache) = self.cache.as_mut().map(std::mem::take) else { return };
        for (at, before, _) in cache.iter().rev() { self.data[*at..at + before.len()].copy_from_slice(before); }
        for (_, (at, _, data)) in cache.iter().enumerate().filter(|(k, _)| keeps(*k)) { self.data[*at..at + data.len()].copy_from_slice(data); }
    }
    // Counts a write or a flush; whether the device has stopped before it.
    fn stopped(&mut self) -> bool { self.ops += 1; self.stop_after.is_some_and(|n| self.ops > n) }
}
impl Device for &mut Memory {
    fn sectors(&self) -> u64 { self.writes.len() as u64 }
    fn writable(&self) -> bool { self.writable }
    fn read(&mut self, lba: u64, out: &mut [u8]) -> bool {
        assert!(out.len() % SECTOR == 0 && out.len() <= BUFFER, "reads are whole sectors, at most a record");
        self.reads += 1;
        if self.fail_read_at == Some(self.reads) { return false; }
        let at = lba as usize * SECTOR;
        out.copy_from_slice(&self.data[at..at + out.len()]);
        true
    }
    fn write(&mut self, lba: u64, data: &[u8]) -> bool {
        assert!(self.writable && data.len() % SECTOR == 0 && data.len() <= BUFFER);
        let at = lba as usize * SECTOR;
        if self.fail_write { return false; }
        if self.stopped() {
            let torn = if self.stop_after == Some(self.ops - 1) { self.torn.min(data.len() / SECTOR) * SECTOR } else { 0 };
            self.data[at..at + torn].copy_from_slice(&data[..torn]);
            return false;
        }
        self.written += 1;
        if self.fail_write_at == Some(self.written) { return false; }
        // A record goes only into blank sectors, so nothing stored is overwritten; only a free marker goes over the
        // record it frees, and a kept index's root over the one before it (sectors before FIRST).
        let marker = data.starts_with(b"MIND-SLD") && unseal(&self.volume(), lba, data).is_some_and(|r| r.starts_with(b"MIND-DEL"));
        if lba >= FIRST && data.starts_with(b"MIND-SLD") {
            // After a write the device lost, the store takes for blank what is not.
            assert!(marker || self.lose.is_some() || self.data[at..at + data.len()].iter().all(|&b| b == 0), "a record written over sectors that are not blank at {lba}");
        }
        if let Some((_, kept)) = self.lose.filter(|&(n, _)| n == self.written) {
            let kept = data.len().min(kept * SECTOR);
            self.data[at..at + kept].copy_from_slice(&data[..kept]);
            return true;
        }
        if let Some(cache) = self.cache.as_mut() { cache.push((at, self.data[at..at + data.len()].to_vec(), data.to_vec())); }
        self.data[at..at + data.len()].copy_from_slice(data);
        // Each write's first sector and what it is: a root (r), an erase (e: a free marker or zeros), or a record (w).
        self.order.push((lba, if lba > 0 && lba < FIRST { 'r' } else if marker || data.iter().all(|&b| b == 0) { 'e' } else { 'w' }));
        for s in 0..data.len() / SECTOR { self.writes[lba as usize + s] += 1; }
        true
    }
    fn flush(&mut self) -> bool { if self.stopped() || self.fail_flush { return false; } self.flushes += 1; if let Some(cache) = self.cache.as_mut() { cache.clear(); } true }
    // A drive that refuses every flush (307-STO-0055): its flushes fail, and it says so when asked.
    fn refuses_flush(&mut self) -> bool { self.fail_flush && self.refuse_flush }
}

struct Room { index: Vec<Entry>, heads: Vec<Head>, pins: Vec<Pin>, holes: Vec<Extent>, buffer: Box<[u8; BUFFER]>, scratch: Box<[u8; dag::CHUNK]>, now: u64 }
impl Room {
    fn new(capacity: usize) -> Self { Self::with_names(capacity, 8) }
    fn with_names(capacity: usize, names: usize) -> Self {
        Self { index: vec![Entry::EMPTY; capacity], heads: vec![Head::EMPTY; names], pins: vec![Pin::EMPTY; 8], holes: vec![Extent::EMPTY; 64], buffer: Box::new([0; BUFFER]), scratch: Box::new([0; dag::CHUNK]), now: 0 }
    }
    fn at(mut self, now: u64) -> Self { self.now = now; self }
}

fn mount<'a>(medium: &'a mut Memory, room: &'a mut Room) -> Result<Store<'a, &'a mut Memory>, Error> {
    mount_with(medium, room, &SEALER)
}

fn mount_with<'a>(medium: &'a mut Memory, room: &'a mut Room, crypto: &'a dyn Crypto) -> Result<Store<'a, &'a mut Memory>, Error> {
    Store::mount(medium, crypto, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, room.now)
}

/// The badge the tests' publications and pins are made with (the shell's on the platform).
const OWNER: u16 = 7;

fn block(seed: usize, len: usize) -> Vec<u8> { (0..len).map(|i| (i * 31 + seed * 7 + 1) as u8).collect() }

fn get<D: Device>(store: &mut Store<D>, cid: &Cid) -> Result<Vec<u8>, Error> {
    let mut out = vec![0u8; BLOCK_MAX];
    let len = store.get(cid, &mut out)?;
    out.truncate(len);
    Ok(out)
}

#[test]
fn put_and_get_by_content() {
    let mut medium = Memory::new(256);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let a = store.put(Codec::Raw, b"hello world").unwrap();
    assert_eq!(a.to_string(), "bafkreifzjut3te2nhyekklss27nh3k72ysco7y32koao5eei66wof36n5e");
    let empty = store.put(Codec::Raw, b"").unwrap();
    let big = block(1, BLOCK_MAX);
    let b = store.put(Codec::Raw, &big).unwrap();
    assert_eq!(get(&mut store, &a).unwrap(), b"hello world");
    assert_eq!(get(&mut store, &empty).unwrap(), b"");
    assert_eq!(get(&mut store, &b).unwrap(), big);
    assert!(store.has(&a) && store.has(&b) && !store.has(&Cid::raw(b"absent")));
    assert_eq!(get(&mut store, &Cid::raw(b"absent")), Err(Error::NotFound));
    assert_eq!(store.put(Codec::Raw, &block(2, BLOCK_MAX + 1)), Err(Error::TooLarge));
    let mut small = [0u8; 4];
    assert_eq!(store.get(&a, &mut small), Err(Error::TooLarge));
    let used = FIRST as usize + record_sectors(11) + record_sectors(0) + record_sectors(BLOCK_MAX);
    assert_eq!(store.stats(), Stats { blocks: 3, bytes: 11 + BLOCK_MAX as u64, used: used as u64, sectors: 256, corrupt: 0, damaged: 0, capacity: 64, names: 0, free: 256 - used as u64, pins: 0 });
}

#[test]
fn the_same_bytes_are_stored_once() {
    let mut medium = Memory::new(64);
    let mut room = Room::new(8);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let first = store.put(Codec::Raw, &block(3, 1000)).unwrap();
    let used = store.stats().used;
    assert_eq!(store.put(Codec::Raw, &block(3, 1000)), Ok(first));
    assert_eq!((store.stats().blocks, store.stats().used), (1, used));
}

#[test]
fn a_put_returns_after_the_flush() {
    let mut medium = Memory::new(64);
    let mut room = Room::new(8);
    {
        let mut store = mount(&mut medium, &mut room).unwrap();
        store.put(Codec::Raw, b"durable").unwrap();
    }
    // The format and the put each flushed.
    assert_eq!(medium.flushes, 2);
}

#[test]
fn blocks_are_found_again_after_a_remount() {
    let mut medium = Memory::new(512);
    let mut cids = Vec::new();
    let stats;
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        for i in 0..20 { cids.push((store.put(Codec::Raw, &block(i, i * 700)).unwrap(), block(i, i * 700))); }
        stats = store.stats();
    }
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.stats(), stats);
    for (cid, data) in &cids { assert_eq!(&get(&mut store, cid).unwrap(), data); }
}

#[test]
fn a_flipped_byte_is_reported_and_never_returned() {
    let mut medium = Memory::new(128);
    let (a, b);
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.put(Codec::Raw, &block(1, 2000)).unwrap();
        b = store.put(Codec::Raw, &block(2, 2000)).unwrap();
    }
    // A byte in the middle of a's data.
    medium.flip(FIRST + 2, 100);
    let mut room = Room::new(16);
    {
        let mut store = mount(&mut medium, &mut room).unwrap();
        // Found when mounting: a is not offered, b is.
        assert_eq!(get(&mut store, &a), Err(Error::NotFound));
        assert!(!store.has(&a));
        assert_eq!(get(&mut store, &b).unwrap(), block(2, 2000));
        assert_eq!((store.stats().blocks, store.stats().corrupt), (1, 1));
        // A put of the same bytes stores them again, after the log, without touching the damaged record.
        assert_eq!(store.put(Codec::Raw, &block(1, 2000)), Ok(a));
        assert_eq!(get(&mut store, &a).unwrap(), block(1, 2000));
    }
    assert!(medium.writes.iter().all(|&w| w <= 1), "no sector is written twice");
}

#[test]
fn a_block_damaged_after_mounting_is_refused_when_read() {
    let mut medium = Memory::new(128);
    let mut room = Room::new(16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let a = store.put(Codec::Raw, &block(5, 600)).unwrap();
    // The last byte of the block, in its second sector.
    let last = FRAME + HEADER + 600 - 1;
    store.device().flip(FIRST + (last / SECTOR) as u64, last % SECTOR);
    assert_eq!(get(&mut store, &a), Err(Error::Corrupt));
    assert!(!store.has(&a));
    assert_eq!(store.stats().corrupt, 1);
    assert_eq!(get(&mut store, &a), Err(Error::NotFound));
}

#[test]
fn a_damaged_frame_loses_its_record_only() {
    let mut medium = Memory::new(128);
    let mut cids = Vec::new();
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        for i in 0..4 { cids.push(store.put(Codec::Raw, &block(i, 1500)).unwrap()); }
    }
    // The second record's magic: no frame starts there, so its sectors are damaged; the third's nonce: its seal does
    // not open, so it is corrupt.
    medium.flip(FIRST + record_sectors(1500) as u64, 2);
    medium.flip(FIRST + 2 * record_sectors(1500) as u64, 20);
    let mut room = Room::new(16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(get(&mut store, &cids[1]), Err(Error::NotFound));
    assert_eq!(get(&mut store, &cids[2]), Err(Error::NotFound));
    for i in [0, 3] { assert_eq!(get(&mut store, &cids[i]).unwrap(), block(i, 1500)); }
    let stats = store.stats();
    assert_eq!((stats.blocks, stats.damaged, stats.corrupt), (2, record_sectors(1500) as u64, 1));
    // New blocks go after the whole log.
    assert_eq!(stats.used, FIRST + 4 * record_sectors(1500) as u64);
    store.put(Codec::Raw, b"after").unwrap();
    assert!(store.device().writes.iter().all(|&w| w <= 1));
}

#[test]
fn a_torn_write_is_a_corrupt_record_and_the_log_goes_on() {
    let mut medium = Memory::new(128);
    let a;
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        store.put(Codec::Raw, &block(1, 3000)).unwrap();
        a = store.put(Codec::Raw, &block(2, 3000)).unwrap();
    }
    // Power lost after the header and the first sector of a's record: its other sectors are blank.
    let start = FIRST as usize + record_sectors(3000);
    for s in start + 1..start + record_sectors(3000) { medium.data[s * SECTOR..(s + 1) * SECTOR].fill(0); }
    let mut room = Room::new(16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(get(&mut store, &a), Err(Error::NotFound));
    assert_eq!((store.stats().blocks, store.stats().corrupt), (1, 1));
    assert_eq!(store.stats().used, FIRST + 2 * record_sectors(3000) as u64);
    assert_eq!(store.put(Codec::Raw, &block(2, 3000)), Ok(a));
    assert_eq!(get(&mut store, &a).unwrap(), block(2, 3000));
}

#[test]
fn a_full_medium_or_index_refuses_a_put() {
    let mut medium = Memory::new(FIRST as usize + 2 * record_sectors(4000) + 3);
    let mut room = Room::new(8);
    let mut store = mount(&mut medium, &mut room).unwrap();
    store.put(Codec::Raw, &block(1, 4000)).unwrap();
    store.put(Codec::Raw, &block(2, 4000)).unwrap();
    let before = store.stats();
    assert_eq!(store.put(Codec::Raw, &block(3, 4000)), Err(Error::Full));
    assert_eq!(store.stats(), before);
    // What still fits is taken.
    store.put(Codec::Raw, &block(4, SECTOR * 3 - FRAME - HEADER)).unwrap();
    assert_eq!(store.put(Codec::Raw, b"x"), Err(Error::Full));
    assert_eq!(get(&mut store, &Cid::raw(&block(1, 4000))).unwrap(), block(1, 4000));

    let mut medium = Memory::new(64);
    let mut room = Room::new(2);
    let mut store = mount(&mut medium, &mut room).unwrap();
    store.put(Codec::Raw, b"a").unwrap();
    store.put(Codec::Raw, b"b").unwrap();
    assert_eq!(store.put(Codec::Raw, b"c"), Err(Error::Full));
    assert_eq!(store.put(Codec::Raw, b"a").map(|c| c == Cid::raw(b"a")), Ok(true));
    drop(store);
    // A store with more blocks than the index holds is not mounted with some of them missing.
    let mut room = Room::new(1);
    assert_eq!(mount(&mut medium, &mut room).err(), Some(Error::Full));
}

#[test]
fn a_foreign_or_unknown_medium_is_left_alone() {
    // A FAT boot sector in sector 0.
    let mut medium = Memory::new(64);
    medium.data[..3].copy_from_slice(&[0xeb, 0x3c, 0x90]);
    medium.data[510..512].copy_from_slice(&[0x55, 0xaa]);
    let before = medium.data.clone();
    let mut room = Room::new(4);
    assert_eq!(mount(&mut medium, &mut room).err(), Some(Error::Foreign));
    assert_eq!(medium.data, before);

    // Sector 0 blank, a file system's superblock further on (ext4 keeps its first 1024 bytes zero).
    let mut medium = Memory::new(64);
    medium.data[1024 + 56..1024 + 58].copy_from_slice(&[0x53, 0xef]);
    let before = medium.data.clone();
    assert_eq!(mount(&mut medium, &mut Room::new(4)).err(), Some(Error::Foreign));
    assert_eq!(medium.data, before);

    // A store whose superblock is damaged, or of another layout version.
    let mut medium = Memory::new(64);
    drop(mount(&mut medium, &mut Room::new(4)).unwrap());
    let mut damaged = medium.clone();
    damaged.flip(0, 30);
    assert_eq!(mount(&mut damaged, &mut Room::new(4)).err(), Some(Error::Foreign));
    // A store of layout 2, before records were sealed: refused by its version, never converted.
    let mut other = medium.clone();
    other.data[8] = 2;
    let check = sha256::digest(&other.data[..16]);
    other.data[16..48].copy_from_slice(&check);
    let before = other.data.clone();
    assert_eq!(mount(&mut other, &mut Room::new(4)).err(), Some(Error::Layout(2)));
    assert_eq!(other.data, before);
}

#[test]
fn a_read_only_medium_is_read_but_not_written() {
    let mut medium = Memory::new(64);
    medium.writable = false;
    assert_eq!(mount(&mut medium, &mut Room::new(4)).err(), Some(Error::ReadOnly));
    medium.writable = true;
    let a;
    {
        let mut room = Room::new(4);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.put(Codec::Raw, b"kept").unwrap();
    }
    medium.writable = false;
    let mut room = Room::new(4);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(get(&mut store, &a).unwrap(), b"kept");
    assert_eq!(store.put(Codec::Raw, b"new"), Err(Error::ReadOnly));
    assert_eq!(store.put(Codec::Raw, b"kept"), Ok(a));
}

#[test]
fn a_failed_write_is_not_offered_and_its_sectors_are_not_reused() {
    let mut medium = Memory::new(64);
    let mut room = Room::new(4);
    let mut store = mount(&mut medium, &mut room).unwrap();
    store.device().fail_write = true;
    assert_eq!(store.put(Codec::Raw, &block(1, 700)), Err(Error::Device));
    assert!(!store.has(&Cid::raw(&block(1, 700))));
    store.device().fail_write = false;
    let used = store.stats().used;
    assert_eq!(used, FIRST + record_sectors(700) as u64);
    let a = store.put(Codec::Raw, &block(1, 700)).unwrap();
    assert_eq!(store.stats().used, used + record_sectors(700) as u64);
    assert_eq!(get(&mut store, &a).unwrap(), block(1, 700));
}

#[test]
fn random_puts_gets_and_remounts_match_a_model() {
    let mut medium = Memory::new(2048);
    let mut model: HashMap<Cid, Vec<u8>> = HashMap::new();
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut next = |bound: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % bound as u64) as usize };
    for round in 0..8 {
        let mut room = Room::new(256);
        let mut store = mount(&mut medium, &mut room).unwrap();
        assert_eq!(store.stats().blocks as usize, model.len(), "round {round}");
        for _ in 0..30 {
            match next(4) {
                0 | 1 => {
                    let data = block(next(60), [0, 1, 511, 512, HEADER, 4096, BLOCK_MAX][next(7)].min(next(BLOCK_MAX + 1)));
                    match store.put(Codec::Raw, &data) {
                        Ok(cid) => { assert!(cid.matches(&data)); model.insert(cid, data); }
                        Err(e) => assert_eq!(e, Error::Full),
                    }
                }
                2 if !model.is_empty() => {
                    let cid = *model.keys().nth(next(model.len())).unwrap();
                    assert_eq!(get(&mut store, &cid).unwrap(), model[&cid]);
                }
                _ => {
                    let cid = Cid::raw(&block(1000 + next(10), 10));
                    assert_eq!(store.has(&cid), model.contains_key(&cid));
                }
            }
        }
        assert_eq!(store.stats().bytes, model.values().map(|d| d.len() as u64).sum::<u64>());
    }
    assert!(medium.writes.iter().all(|&w| w <= 1), "no sector is written twice");
}

#[test]
fn rights_come_from_the_badge() {
    use rights::{allowed, Operation::*, BADGE_GET, BADGE_PUBLISH, BADGE_PUT, BADGE_RECOVER};
    // (badge, put, get, has, stat, publish, resolve)
    for (badge, put, get, has, stat, publish, resolve) in [
        (0, false, false, false, false, false, false),
        (BADGE_GET, false, true, true, true, false, true),
        (BADGE_PUT, true, false, false, true, false, false),
        (BADGE_PUBLISH, false, false, false, true, true, false),
        (BADGE_GET | BADGE_PUT, true, true, true, true, false, true),
        (BADGE_GET | BADGE_PUT | BADGE_PUBLISH, true, true, true, true, true, true),
        // The recovery right grants nothing else (308-STO-0028).
        (BADGE_RECOVER, false, false, false, false, false, false),
        (BADGE_GET | BADGE_PUT | BADGE_PUBLISH | BADGE_RECOVER, true, true, true, true, true, true),
        // Bits of rights this version does not know grant nothing, nor do an owner's (351-STO-0006).
        (16, false, false, false, false, false, false),
        (rights::OWNER_UPDATER | BADGE_GET | BADGE_PUT | BADGE_PUBLISH, true, true, true, true, true, true),
        (0xfff0, false, false, false, false, false, false),
        (0xffff, true, true, true, true, true, true),
    ] {
        let got = [allowed(badge, Put), allowed(badge, Get), allowed(badge, Has), allowed(badge, Stat), allowed(badge, Publish), allowed(badge, Resolve)];
        assert_eq!(got, [put, get, has, stat, publish, resolve], "badge {badge:#x}");
        // A collection frees only what nothing retains, as a put that finds no room does: the put right. A whole scrub
        // reads the medium on the caller's behalf, as a collection does; its last report is any client's.
        assert_eq!([allowed(badge, Collect), allowed(badge, Scrub)], [put; 2], "badge {badge:#x}");
        assert_eq!(allowed(badge, Scrubbed), stat, "badge {badge:#x}");
        // Removing a name and pins are retention, as publishing is; history is reading; pins and usage are any client's.
        assert_eq!([allowed(badge, Unpublish), allowed(badge, Pin), allowed(badge, Unpin), allowed(badge, Commit)], [publish; 4], "badge {badge:#x}");
        assert_eq!([allowed(badge, History), allowed(badge, Snapshot), allowed(badge, Names)], [get; 3], "badge {badge:#x}");
        assert_eq!([allowed(badge, Pins), allowed(badge, Usage)], [stat; 2], "badge {badge:#x}");
        // A name's copy on a second medium is retention; what the copy holds is any client's (309-STO-0040).
        assert_eq!([allowed(badge, Copy), allowed(badge, CopyStat)], [publish, stat], "badge {badge:#x}");
        // The copy's names are reading; a name brought back from it is a publication (309-STO-0041).
        assert_eq!([allowed(badge, CopyNames), allowed(badge, Rebuild)], [get, publish], "badge {badge:#x}");
        // A recovery key opens the medium on any machine: only the recovery right makes, keeps, forgets or uses one, and
        // no other right gives it; how many there are is any client's (308-STO-0028).
        let recover = badge & BADGE_RECOVER != 0;
        assert_eq!([allowed(badge, RecoveryNew), allowed(badge, RecoveryKeep), allowed(badge, RecoveryForget), allowed(badge, Recover)], [recover; 4], "badge {badge:#x}");
        // Emptying a store of another layout destroys it: the same right, and no other gives it (310-STO-0068).
        assert_eq!(allowed(badge, Renew), recover, "badge {badge:#x}");
        assert_eq!(allowed(badge, Recoveries), stat || recover, "badge {badge:#x}");
    }
    // An owner's bits change no right, for every request (351-STO-0006).
    let every = [Put, Get, Has, Stat, Publish, Resolve, Collect, Unpublish, History, Pin, Unpin, Pins, Usage, Commit, Snapshot, Names, DomainCreate, DomainClient,
        DomainForget, Domains, Scrub, Scrubbed, RecoveryNew, RecoveryKeep, RecoveryForget, Recoveries, Recover, Copy, CopyStat, CopyNames, Rebuild, Renew];
    for owner in (0..16u16).map(|o| o << 4) {
        assert_eq!(owner & !rights::OWNER_BITS, 0);
        for granted in 0..16u16 {
            for operation in every { assert_eq!(allowed(owner | granted, operation), allowed(granted, operation), "{owner:#x} {granted:#x} {operation:?}"); }
        }
    }
}

#[test]
fn a_domains_client_with_fewer_rights_gets_only_those_its_caller_holds() {
    // 312-STO-0049: domain-client-with's rights, for every caller's badge and every rights asked, against the rule
    // written here: those asked of get, put and publish that the caller holds; none, or a bit of no such right, none.
    use rights::{allowed, narrowed, Operation::*, BADGE_GET, BADGE_PUBLISH, BADGE_PUT, BADGE_RECOVER};
    let domain = BADGE_GET | BADGE_PUT | BADGE_PUBLISH;
    for held in 0..0x200u16 {
        for wanted in 0..0x20u16 {
            let expected = if wanted & !domain != 0 || held & wanted == 0 { None } else { Some(held & wanted) };
            let got = narrowed(held, wanted);
            assert_eq!(got, expected, "held {held:#x} wanted {wanted:#x}");
            // Never a right the caller lacks, never the recovery right, never an owner's bits.
            if let Some(r) = got {
                assert_eq!(r & !held, 0);
                assert_eq!(r & (BADGE_RECOVER | rights::OWNER_BITS), 0);
                for operation in [Put, Get, Publish, Pin] { assert!(!allowed(r, operation) || allowed(held, operation), "{held:#x} {wanted:#x} {operation:?}"); }
            }
        }
    }
    // The shell's writing client (the owner's bits 0, get, put and publish) lends one that only reads.
    let shell = BADGE_GET | BADGE_PUT | BADGE_PUBLISH;
    let reading = narrowed(shell, BADGE_GET).unwrap();
    assert!(allowed(reading, Get) && allowed(reading, Resolve) && !allowed(reading, Put) && !allowed(reading, Publish) && !allowed(reading, Pin));
    // The read-only client asks for put: none in common.
    assert_eq!(narrowed(BADGE_GET, BADGE_PUT), None);
}

// 312-STO-0050: calendar times of the tests, seconds since 1970 UTC.
const TERM: u64 = 1_800_000_000;
const BEFORE: u64 = TERM - 60;
const AFTER: u64 = TERM + 60;

/// The term records on the medium, read here from their layout (312-STO-0050): domain, mode, counter, term.
fn terms_on(medium: &Memory) -> Vec<(u16, u16, u32, u64)> {
    records(medium).into_iter().filter_map(|(_, r)| r.filter(|r| r.starts_with(b"MIND-TRM"))).map(|r| {
        (u16::from_le_bytes([r[10], r[11]]), u16::from_le_bytes([r[12], r[13]]), u32::from_le_bytes(r[16..20].try_into().unwrap()), u64::from_le_bytes(r[20..28].try_into().unwrap()))
    }).collect()
}

/// A domain of OWNER holding a block named `a` and pinned, put at the store's time; the block's CID.
fn domain_with_a_block(store: &mut Store<&mut Memory>, id: u16, seed: usize) -> Cid {
    store.set_domain(id).unwrap();
    let cid = store.put(Codec::Raw, &block(seed, 3000)).unwrap();
    assert_eq!(store.publish(b"a", 0, &cid, OWNER), Ok(1));
    assert!(store.pin(&cid, OWNER).is_ok());
    store.set_domain(VOLUME).unwrap();
    cid
}

#[test]
fn a_domains_term_and_mode_are_its_owners_and_found_again_after_a_remount() {
    use store::{Term, TermMode::*};
    let mut medium = Memory::new(512);
    let (one, two);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        (one, two) = (store.domain_create(OWNER).unwrap(), store.domain_create(OWNER).unwrap());
        // No term, report, until one is set; no clock until one is heard.
        assert_eq!(store.domain_term(one, OWNER), Ok(Term { until: 0, mode: Report, clock: false, passed: false }));
        assert_eq!(store.domain_set_term(one, OWNER, TERM, Forget), Ok(()));
        assert_eq!(store.domain_set_term(one, OWNER, TERM + 1, Release), Ok(()));
        assert_eq!(store.domain_set_term(two, OWNER, TERM, Forget), Ok(()));
        assert_eq!(store.domain_term(one, OWNER), Ok(Term { until: TERM + 1, mode: Release, clock: false, passed: false }));
        // Another owner's, the volume, a domain not there: refused.
        assert_eq!(store.domain_set_term(one, OWNER + 1, TERM, Report), Err(Error::Rights));
        assert_eq!(store.domain_term(one, OWNER + 1), Err(Error::Rights));
        assert_eq!(store.domain_set_term(VOLUME, OWNER, TERM, Report), Err(Error::NotFound));
        assert_eq!(store.domain_term(99, OWNER), Err(Error::NotFound));
        // The calendar time heard: the terms are told passed or not.
        store.set_calendar(Some(BEFORE));
        assert_eq!(store.domain_term(one, OWNER).map(|t| (t.clock, t.passed)), Ok((true, false)));
        store.set_calendar(Some(TERM + 1));
        assert_eq!(store.domain_term(one, OWNER).map(|t| (t.clock, t.passed)), Ok((true, true)));
    }
    // On the medium, one term record a domain, the latest: forget is 1, release 2, report 3.
    let mut on = terms_on(&medium);
    on.sort();
    assert_eq!(on, [(one, 2, 2, TERM + 1), (two, 1, 1, TERM)]);
    // A mount finds the latest of each, and no clock until one is heard again.
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.domain_term(one, OWNER), Ok(Term { until: TERM + 1, mode: Release, clock: false, passed: false }));
    assert_eq!(store.domain_term(two, OWNER).map(|t| (t.until, t.mode)), Ok((TERM, Forget)));
    assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0));
    // Set back to none: no term acts on it.
    assert_eq!(store.domain_set_term(two, OWNER, 0, Forget), Ok(()));
    store.set_calendar(Some(AFTER));
    assert_eq!(store.domain_term(two, OWNER).map(|t| t.passed), Ok(false));
    assert_eq!(store.expire(), Ok(None));
}

#[test]
fn a_domains_records_between_its_term_record_and_its_key_record_are_opened_at_a_mount() {
    // 312-STO-0065: a term record met before its domain's key record made the domain known without a key, so its
    // records met in between did not open, were counted corrupt, and the next collection freed them.
    let mut medium = Memory::new(128);
    let (id, cid);
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        let (p, q) = (store.put(Codec::Raw, b"p").unwrap(), store.put(Codec::Raw, b"q").unwrap());
        let r = store.put(Codec::Raw, b"r").unwrap();
        store.publish(b"r", 0, &r, OWNER).unwrap();
        assert_eq!(find(store.device(), b"MIND-BLK"), [FIRST, FIRST + 1, FIRST + 2]);
        id = store.domain_create(OWNER).unwrap();
        store.set_time(LEASE_NS + 1);
        store.collect().unwrap();
        assert!(!store.has(&p) && !store.has(&q));
        // The freed sectors before the key record take the term record, then a block of the domain.
        store.domain_set_term(id, OWNER, 2_000_000_000, store::TermMode::Report).unwrap();
        store.set_domain(id).unwrap();
        cid = store.put(Codec::Raw, b"between").unwrap();
    }
    assert_eq!(terms_on(&medium).iter().map(|t| t.0).collect::<Vec<_>>(), [id]);
    assert!(find(&medium, b"MIND-KEY")[0] > FIRST + 1, "the key record lies after the block");
    let mut room = Room::new(16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    store.set_domain(id).unwrap();
    assert_eq!((get(&mut store, &cid), store.stats().corrupt), (Ok(b"between".to_vec()), 0));
    store.set_time(LEASE_NS * 3);
    store.publish(b"kept", 0, &cid, OWNER).unwrap();
    store.collect().unwrap();
    assert_eq!(get(&mut store, &cid), Ok(b"between".to_vec()));
}

#[test]
fn without_a_calendar_time_no_term_acts_and_report_only_says_so() {
    use store::TermMode::*;
    let mut medium = Memory::new(512);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let (forget, report) = (store.domain_create(OWNER).unwrap(), store.domain_create(OWNER).unwrap());
    let kept = [domain_with_a_block(&mut store, forget, 1), domain_with_a_block(&mut store, report, 2)];
    store.domain_set_term(forget, OWNER, TERM, Forget).unwrap();
    store.domain_set_term(report, OWNER, TERM, Report).unwrap();
    // No clock: nothing acts, nothing is told passed, even a term long past.
    assert_eq!(store.expire(), Ok(None));
    assert_eq!(store.past_terms().count(), 0);
    // Report past its term: told, and nothing else changes, also after a collection once the leases ended.
    store.set_calendar(Some(AFTER));
    assert_eq!(store.past_terms().map(|d| d.id).collect::<Vec<_>>(), [report]);
    store.set_domain(report).unwrap();
    assert!(store.put(Codec::Raw, &block(3, 100)).is_ok());
    assert_eq!(store.publish(b"b", 0, &kept[1], OWNER), Ok(1));
    store.set_time(LEASE_NS + 1);
    store.collect().unwrap();
    store.set_domain(report).unwrap();
    assert_eq!(get(&mut store, &kept[1]), Ok(block(2, 3000)));
    assert_eq!(store.resolve(b"a").map(|(v, _)| v), Ok(1));
    // Forget past its term, once heard: forgotten, its number given once.
    store.set_domain(VOLUME).unwrap();
    assert_eq!(store.expire(), Ok(Some(forget)));
    assert_eq!(store.expire(), Ok(None));
    assert!(store.domains().any(|d| d.id == forget && d.forgotten));
}

#[test]
fn release_past_its_term_refuses_writes_and_a_collection_frees_its_records_while_its_key_stays() {
    use store::TermMode::*;
    let mut medium = Memory::new(512);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let (released, other) = (store.domain_create(OWNER).unwrap(), store.domain_create(OWNER).unwrap());
    let ours = domain_with_a_block(&mut store, released, 4);
    let theirs = domain_with_a_block(&mut store, other, 5);
    let volume = store.put(Codec::Raw, &block(6, 2000)).unwrap();
    assert_eq!(store.publish(b"v", 0, &volume, OWNER), Ok(1));
    store.domain_set_term(released, OWNER, TERM, Release).unwrap();
    // Before its term: as any domain.
    store.set_calendar(Some(BEFORE));
    store.set_domain(released).unwrap();
    assert!(store.put(Codec::Raw, &block(7, 100)).is_ok());
    // Past it: writes refused, reading goes on, and nothing is freed while the leases hold.
    store.set_calendar(Some(AFTER));
    assert_eq!(store.put(Codec::Raw, &block(8, 100)), Err(Error::ReadOnly));
    assert_eq!(store.publish(b"b", 0, &ours, OWNER), Err(Error::ReadOnly));
    assert_eq!(store.pin(&ours, OWNER), Err(Error::ReadOnly));
    assert_eq!(store.commit(&[Update { name: b"b", expected: 0, root: Some(ours) }], OWNER), Err(Error::ReadOnly));
    assert_eq!(get(&mut store, &ours), Ok(block(4, 3000)));
    assert_eq!(store.expire(), Ok(None));
    assert_eq!(store.past_terms().map(|d| d.id).collect::<Vec<_>>(), [released]);
    // Released, then set back to report before a collection: retained again, nothing lost.
    store.domain_set_term(released, OWNER, TERM, Report).unwrap();
    store.set_time(LEASE_NS + 1);
    store.collect().unwrap();
    store.set_domain(released).unwrap();
    assert_eq!(get(&mut store, &ours), Ok(block(4, 3000)));
    // Released again: a collection frees its names, pins and blocks; the key stays, the domain is live and empty.
    store.domain_set_term(released, OWNER, TERM, Release).unwrap();
    store.set_time(2 * LEASE_NS + 2);
    let collected = store.collect().unwrap();
    assert!(collected.blocks >= 1 && collected.names >= 1, "{collected:?}");
    store.set_domain(released).unwrap();
    assert_eq!(store.resolve(b"a"), Err(Error::NotFound));
    assert_eq!(get(&mut store, &ours), Err(Error::NotFound));
    assert!(store.domains().any(|d| d.id == released && !d.forgotten));
    assert_eq!(store.domain_usage(released, OWNER).map(|u| (u.retained, u.names, u.pins)), Ok((0, 0, 0)));
    // The other domain and the volume keep theirs.
    store.set_domain(other).unwrap();
    assert_eq!(get(&mut store, &theirs), Ok(block(5, 3000)));
    store.set_domain(VOLUME).unwrap();
    assert_eq!(store.resolve(b"v").map(|(v, _)| v), Ok(1));
    // Its term lifted, it takes writes again; a mount finds it so.
    store.domain_set_term(released, OWNER, 0, Release).unwrap();
    store.set_domain(released).unwrap();
    assert!(store.put(Codec::Raw, &block(9, 100)).is_ok());
    drop(store);
    let mut room = Room::new(64).at(2 * LEASE_NS + 2);
    let mut store = mount(&mut medium, &mut room).unwrap();
    store.set_calendar(Some(AFTER));
    store.set_domain(released).unwrap();
    assert!(store.put(Codec::Raw, &block(10, 100)).is_ok());
    assert_eq!(store.resolve(b"a"), Err(Error::NotFound));
}

#[test]
fn forget_past_its_term_forgets_the_domain_and_its_term_reaches_no_new_one() {
    use store::TermMode::*;
    let mut medium = Memory::new(512);
    let (gone, cid);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        gone = store.domain_create(OWNER).unwrap();
        cid = domain_with_a_block(&mut store, gone, 11);
        store.domain_set_term(gone, OWNER, TERM, Forget).unwrap();
        store.set_calendar(Some(AFTER));
        assert_eq!(store.expire(), Ok(Some(gone)));
        assert_eq!(store.set_domain(gone), Err(Error::NotFound));
        assert_eq!(store.domain_term(gone, OWNER), Err(Error::NotFound));
        store.set_time(LEASE_NS + 1);
        store.collect().unwrap();
        assert!(!store.domains().any(|d| d.id == gone));
    }
    // Its term record went with it.
    assert_eq!(terms_on(&medium), []);
    // A mount finds neither the domain nor its term; a new domain has no term, and no clock forgets it.
    let mut room = Room::new(64).at(LEASE_NS + 1);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert!(!store.domains().any(|d| d.id == gone));
    let fresh = store.domain_create(OWNER).unwrap();
    assert_eq!(store.domain_term(fresh, OWNER).map(|t| (t.until, t.mode)), Ok((0, Report)));
    store.set_calendar(Some(AFTER));
    assert_eq!(store.expire(), Ok(None));
    store.set_domain(fresh).unwrap();
    assert_eq!(get(&mut store, &cid), Err(Error::NotFound));
    assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0));
}

#[test]
fn a_change_of_term_cut_after_any_write_leaves_the_old_term_or_the_new_one() {
    use store::TermMode::*;
    let mut base = Memory::new(512);
    let id;
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut base, &mut room).unwrap();
        // A hole before the key record: the term records land there, and a mount meets them before the key.
        let early = store.domain_create(OWNER).unwrap();
        id = store.domain_create(OWNER).unwrap();
        store.domain_forget(early, OWNER).unwrap();
        store.set_time(LEASE_NS + 1);
        store.collect().unwrap();
        store.domain_set_term(id, OWNER, TERM, Report).unwrap();
    }
    let (mut olds, mut news, mut both) = (0, 0, 0);
    for n in 0..12 {
        let mut cut = base.clone();
        {
            let mut room = Room::new(64).at(LEASE_NS + 1);
            let mut store = mount(&mut cut, &mut room).unwrap();
            let device = store.device();
            (device.ops, device.stop_after) = (0, Some(n));
            let _ = store.domain_set_term(id, OWNER, TERM + 100, Forget);
        }
        cut.stop_after = None;
        // The cut left the old record, the new one, or both: a mount takes the higher counter, and erases the other.
        let on = terms_on(&cut);
        assert!((1..=2).contains(&on.len()), "{n}: {on:?}");
        let latest = on.iter().max_by_key(|t| t.2).unwrap();
        let mut room = Room::new(64).at(LEASE_NS + 1);
        let store = mount(&mut cut, &mut room).unwrap();
        let term = store.domain_term(id, OWNER).map(|t| (t.until, t.mode as u16));
        assert_eq!(term, Ok((latest.3, latest.1)), "{n}: {on:?}");
        assert!(term == Ok((TERM, Report as u16)) || term == Ok((TERM + 100, Forget as u16)), "{n}: {term:?}");
        if on.len() == 2 { both += 1; }
        if term == Ok((TERM, Report as u16)) { olds += 1 } else { news += 1 }
        assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0), "{n}");
        drop(store);
        assert_eq!(terms_on(&cut).len(), 1, "{n}");
        let mut room = Room::new(64).at(LEASE_NS + 1);
        let mut store = mount(&mut cut, &mut room).unwrap();
        // The mount erased the older record of a cut between the two writes: one change more and a mount agree.
        store.domain_set_term(id, OWNER, TERM + 200, Release).unwrap();
        drop(store);
        let mut room = Room::new(64).at(LEASE_NS + 1);
        let store = mount(&mut cut, &mut room).unwrap();
        assert_eq!(store.domain_term(id, OWNER).map(|t| (t.until, t.mode)), Ok((TERM + 200, Release)), "{n}");
    }
    assert!(olds >= 1 && news >= 1 && both >= 1, "{olds} {news} {both}");
}

#[test]
fn nodes_are_stored_only_if_they_decode() {
    let mut medium = Memory::new(128);
    let node_cid;
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        let chunk = store.put(Codec::Raw, b"abc").unwrap();
        let mut node = [0u8; dag::NODE_MAX];
        let len = dag::encode(3, &[chunk], &mut node);
        node_cid = store.put(Codec::DagCbor, &node[..len]).unwrap();
        assert_eq!(node_cid, Cid::of(Codec::DagCbor, &node[..len]));
        assert_eq!(get(&mut store, &node_cid).unwrap(), &node[..len]);
        // The same bytes as raw content are another block.
        let raw = store.put(Codec::Raw, &node[..len]).unwrap();
        assert_ne!(raw, node_cid);
        // Bytes that are not a node of the schema, or not its canonical encoding, are not stored as one.
        let used = store.stats().used;
        assert_eq!(store.put(Codec::DagCbor, b"abc"), Err(Error::Invalid));
        let mut longer = node[..len].to_vec();
        longer.push(0);
        assert_eq!(store.put(Codec::DagCbor, &longer), Err(Error::Invalid));
        assert_eq!(store.stats().used, used);
    }
    let mut room = Room::new(16);
    let store = mount(&mut medium, &mut room).unwrap();
    assert!(store.has(&node_cid));
}

#[test]
fn a_record_typed_as_a_node_that_does_not_decode_is_corrupt() {
    // A forged medium: a record whose CID says dag-cbor over bytes that match the digest but are no node.
    let mut medium = Memory::new(64);
    {
        let mut room = Room::new(4);
        let mut store = mount(&mut medium, &mut room).unwrap();
        store.put(Codec::Raw, b"not a node").unwrap();
    }
    let mut record = records(&medium)[0].1.clone().unwrap();
    record[17] = 0x71;
    let check = sha256::digest(&record[..52]);
    record[52..84].copy_from_slice(&check);
    plant(&mut medium, FIRST, &record);
    let mut room = Room::new(4);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.stats().blocks, store.stats().corrupt), (0, 1));
    assert!(!store.has(&Cid::of(Codec::DagCbor, b"not a node")));
}

// A directory of `entries` (311-STO-0027), encoded; and stored, its CID.
fn node(entries: &[tree::Entry]) -> Vec<u8> {
    let mut out = Box::new([0u8; dag::CHUNK]);
    let len = tree::encode(entries, &mut out).unwrap();
    out[..len].to_vec()
}
fn directory(store: &mut Store<&mut Memory>, entries: &[tree::Entry]) -> Cid { store.put(Codec::DagCbor, &node(entries)).unwrap() }

fn entry(name: &str, kind: tree::Kind, size: u64, cid: Cid) -> tree::Entry<'_> { tree::Entry { name: name.as_bytes(), kind, size, cid } }

#[test]
fn a_directory_node_is_stored_and_a_node_of_neither_schema_refused() {
    let mut medium = Memory::new(128);
    let dir;
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        let a = store.put(Codec::Raw, b"a").unwrap();
        let (first, second) = (node(&[entry("a", tree::Kind::File, 1, a)]), node(&[entry("b", tree::Kind::File, 1, a)]));
        dir = store.put(Codec::DagCbor, &first).unwrap();
        assert_eq!(get(&mut store, &dir).unwrap(), first);
        // The map, "v", 1 and "entries" are 12 bytes; the array's head and the entries follow.
        let header = &first[..12];
        let used = store.stats().used;
        for (case, bytes) in [
            ("v alone", vec![0xa1, 0x61, b'v', 1]),
            ("an empty directory and a byte", [header, &[0x80, 0]].concat()),
            ("another version", [&first[..3], &[2], &first[4..]].concat()),
            ("b before a", [header, &[0x82], &second[13..], &first[13..]].concat()),
        ] {
            assert_eq!(store.put(Codec::DagCbor, &bytes), Err(Error::Invalid), "{case}");
        }
        assert_eq!(store.stats().used, used);
        // In their order, the two entries are a directory.
        assert!(store.put(Codec::DagCbor, &[header, &[0x82], &first[13..], &second[13..]].concat()).is_ok());
    }
    // A mount checks it against its type again, and finds it whole.
    let mut room = Room::new(16);
    let store = mount(&mut medium, &mut room).unwrap();
    assert!(store.has(&dir));
    assert_eq!(store.stats().corrupt, 0);
}

#[test]
fn a_name_changes_only_from_the_version_expected() {
    let mut medium = Memory::new(256);
    let mut room = Room::new(16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let (a, b) = (store.put(Codec::Raw, b"first").unwrap(), store.put(Codec::Raw, b"second").unwrap());
    assert_eq!(store.resolve(b"notes"), Err(Error::NotFound));
    assert_eq!(store.publish(b"notes", 0, &a, OWNER), Ok(1));
    assert_eq!(store.resolve(b"notes"), Ok((1, a)));
    // Two writers that both read version 1: the first wins, the second learns it and nothing of it is published.
    assert_eq!(store.publish(b"notes", 1, &b, OWNER), Ok(2));
    let used = store.stats().used;
    assert_eq!(store.publish(b"notes", 1, &a, OWNER), Err(Error::Conflict));
    assert_eq!(store.publish(b"notes", 0, &a, OWNER), Err(Error::Conflict));
    assert_eq!((store.resolve(b"notes"), store.stats().used), (Ok((2, b)), used));
    // Another name is independent; the same root may be named twice.
    assert_eq!(store.publish(b"docs/a.txt", 0, &b, OWNER), Ok(1));
    assert_eq!(store.stats().names, 2);
}

#[test]
fn a_drive_that_refuses_every_flush_takes_the_store_and_one_whose_flush_failed_does_not() {
    // 307-STO-0055: every flush fails on both media; one says its drive refuses every flush.
    let (mut refusing, mut failing) = (Memory::new(4096), Memory::new(4096));
    for (m, refuses) in [(&mut refusing, true), (&mut failing, false)] { m.fail_flush = true; m.refuse_flush = refuses; }
    // A blank medium is formatted, a block put and a name published on the drive that refuses: no error, no flush.
    let mut room = Room::new(128);
    let mut store = mount(&mut refusing, &mut room).unwrap();
    let cid = object_of(&mut store, &noise(1, 9000));
    assert_eq!(store.publish(b"a", 0, &cid, OWNER), Ok(1));
    assert_eq!(store.publish(b"a", 1, &cid, OWNER), Ok(2));
    drop(store);
    assert_eq!(refusing.flushes, 0);
    // Found again at the next mount: the writes reached the medium here, as nothing was cut.
    let mut room = Room::new(128);
    let mut again = mount(&mut refusing, &mut room).unwrap();
    assert_eq!(again.resolve(b"a"), Ok((2, cid)));
    assert_eq!(read_object(&mut again, &cid), noise(1, 9000));
    drop(again);
    // A flush that failed on a drive that does not refuse it: the format fails, and on a medium formatted before, the
    // publish fails with the device's error, as before.
    let mut room = Room::new(128);
    assert_eq!(mount(&mut failing, &mut room).err(), Some(Error::Device));
    failing.fail_flush = false;
    let mut room = Room::new(128);
    let mut store = mount(&mut failing, &mut room).unwrap();
    let cid = object_of(&mut store, &noise(2, 9000));
    store.device().fail_flush = true;
    assert_eq!(store.publish(b"b", 0, &cid, OWNER), Err(Error::Device));
    assert_eq!(store.resolve(b"b"), Err(Error::NotFound));
}

#[test]
fn a_root_is_published_only_with_every_block_stored() {
    let mut medium = Memory::new(4096);
    let mut room = Room::new(1024);
    let mut store = mount(&mut medium, &mut room).unwrap();
    // An object of 40 KiB written through the store as dag's blocks, then read back through it.
    let data: Vec<u8> = (0..40_000).map(|i| (i % 241) as u8).collect();
    let mut builder = Box::new(dag::Builder::new());
    builder.write(&mut store, &data).unwrap();
    let (root, size) = builder.finish(&mut store).unwrap();
    assert_eq!((root.codec(), size), (Codec::DagCbor, 40_000));
    assert_eq!(store.publish(b"object", 0, &root, OWNER), Ok(1));
    let (_, named) = store.resolve(b"object").unwrap();
    let mut out = vec![0u8; data.len()];
    let mut done = 0;
    while done < data.len() { done += dag::read_at(&mut store, &named, done as u64, &mut out[done..], &mut Box::new([0u8; dag::CHUNK])).unwrap(); }
    assert_eq!(out, data);
    // A root whose blocks are not all stored: here a node over a chunk never put.
    let mut node = [0u8; dag::NODE_MAX];
    let missing = Cid::raw(&[7u8; dag::CHUNK]);
    let len = dag::encode(dag::CHUNK as u64 + 1, &[missing, Cid::raw(b"x")], &mut node);
    let partial = store.put(Codec::DagCbor, &node[..len]).unwrap();
    let used = store.stats().used;
    assert_eq!(store.publish(b"partial", 0, &partial, OWNER), Err(Error::Incomplete));
    assert_eq!(store.publish(b"partial", 0, &Cid::raw(b"never stored"), OWNER), Err(Error::Incomplete));
    // A node out of shape is no root.
    let len = dag::encode(5, &[Cid::raw(b"x")], &mut node);
    let small = store.put(Codec::DagCbor, &node[..len]).unwrap();
    assert_eq!(store.publish(b"partial", 0, &small, OWNER), Err(Error::Invalid));
    assert_eq!((store.stats().used, store.resolve(b"partial")), (used + record_sectors(len) as u64, Err(Error::NotFound)));
}

#[test]
fn names_are_found_again_after_a_remount() {
    let mut medium = Memory::new(256);
    let (a, b);
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.put(Codec::Raw, b"a").unwrap();
        b = store.put(Codec::Raw, b"b").unwrap();
        for (i, root) in [a, b, a, b, a].iter().enumerate() { assert_eq!(store.publish(b"head", i as u64, root, OWNER), Ok(i as u64 + 1)); }
        store.publish(b"other", 0, &b, OWNER).unwrap();
    }
    let mut room = Room::new(16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.resolve(b"head"), store.resolve(b"other")), (Ok((5, a)), Ok((1, b))));
    assert_eq!(store.publish(b"head", 5, &b, OWNER), Ok(6));
    assert!(store.device().writes.iter().all(|&w| w <= 1), "no sector is written twice");
}

#[test]
fn a_damaged_name_record_is_reported_and_the_version_before_stands() {
    let mut medium = Memory::new(64);
    let (a, b);
    {
        let mut room = Room::new(8);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.put(Codec::Raw, b"a").unwrap();
        b = store.put(Codec::Raw, b"b").unwrap();
        store.publish(b"head", 0, &a, OWNER).unwrap();
        store.publish(b"head", 1, &b, OWNER).unwrap();
    }
    // The last record is version 2's: two block records of one sector each, then versions 1 and 2.
    assert_eq!(find(&medium, b"MIND-REF"), vec![FIRST + 2, FIRST + 3]);
    medium.flip(FIRST + 3, 300);
    let mut room = Room::new(8);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.resolve(b"head"), Ok((1, a)));
    assert_eq!((store.stats().corrupt, store.stats().damaged), (1, 0));
    // The next publication still goes after the damaged sector and takes the next version of what is current.
    assert_eq!(store.publish(b"head", 1, &b, OWNER), Ok(2));
}

#[test]
fn names_are_checked_and_bounded() {
    let mut medium = Memory::new(64);
    let mut room = Room::with_names(8, 2);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let a = store.put(Codec::Raw, b"a").unwrap();
    let long = [b'n'; NAME_MAX + 1];
    for name in [&b""[..], &long[..], b"with space", b"a\\b", "имя".as_bytes(), b"a:b"] {
        assert_eq!(store.publish(name, 0, &a, OWNER), Err(Error::Invalid), "{name:?}");
        assert_eq!(store.resolve(name), Err(Error::Invalid));
    }
    assert_eq!(store.publish(&long[..NAME_MAX], 0, &a, OWNER), Ok(1));
    assert_eq!(store.publish(b"A-z_0.9/x", 0, &a, OWNER), Ok(1));
    assert_eq!(store.publish(b"third", 0, &a, OWNER), Err(Error::Full));
    assert_eq!(store.publish(b"A-z_0.9/x", 1, &a, OWNER), Ok(2));
    drop(store);
    medium.writable = false;
    let mut room = Room::with_names(8, 2);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.publish(b"A-z_0.9/x", 2, &a, OWNER), Err(Error::ReadOnly));
    // A medium with more names than the table holds is not mounted with some missing.
    medium.writable = true;
    assert_eq!(mount(&mut medium, &mut Room::with_names(8, 1)).err(), Some(Error::Full));
}

#[test]
fn a_block_cannot_plant_a_record_for_a_scan_after_damage() {
    // A record's second sector starts SECTOR - FRAME - HEADER bytes into the block's data: a client puts there the
    // frame of a record it would like a scan to find once the record's own frame is damaged.
    let at = SECTOR - FRAME - HEADER;
    let mut medium = Memory::new(128);
    let a;
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        let mut data = vec![0u8; at + 2 * SECTOR];
        for offset in [at, at + SECTOR] {
            data[offset..offset + 8].copy_from_slice(b"MIND-SLD");
            data[offset + 8..offset + 10].copy_from_slice(&LAYOUT.to_le_bytes());
            data[offset + 12] = 1;
        }
        a = store.put(Codec::Raw, &data).unwrap();
        store.publish(b"after", 0, &a, OWNER).unwrap();
    }
    // The bytes are sealed: on the medium nothing of them starts a sector.
    let n = record_sectors(at + 2 * SECTOR);
    assert!((FIRST as usize + 1..FIRST as usize + n).all(|s| medium.data[s * SECTOR..s * SECTOR + 8] != *b"MIND-SLD"));
    medium.flip(FIRST, 0);
    let mut room = Room::new(16);
    let store = mount(&mut medium, &mut room).unwrap();
    let stats = store.stats();
    assert_eq!((stats.blocks, stats.names, stats.corrupt, stats.damaged), (0, 1, 0, n as u64));
}

// An object of `len` bytes written into the store; its root.
fn object(store: &mut Store<&mut Memory>, seed: usize, len: usize) -> Cid {
    let mut builder = Box::new(dag::Builder::new());
    builder.write(store, &block(seed, len)).unwrap();
    builder.finish(store).unwrap().0
}

fn read_object<D: Device>(store: &mut Store<D>, root: &Cid) -> Vec<u8> {
    let mut buffer = Box::new([0u8; dag::CHUNK]);
    let size = dag::size(store, root, &mut buffer).unwrap() as usize;
    let mut out = vec![0u8; size];
    let mut done = 0;
    while done < size { done += dag::read_at(store, root, done as u64, &mut out[done..], &mut buffer).unwrap(); }
    out
}

#[test]
fn a_collection_frees_what_no_name_retains_once_its_lease_ends() {
    let mut medium = Memory::new(1024);
    let mut room = Room::new(256);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let (a, b) = (store.put(Codec::Raw, &block(1, 3000)).unwrap(), store.put(Codec::Raw, b"b").unwrap());
    let kept = object(&mut store, 2, 40_000);
    assert_eq!(store.publish(b"keep", 0, &kept, OWNER), Ok(1));
    let before = store.stats();
    // Leases still run: nothing goes.
    store.set_time(LEASE_NS - 1);
    assert_eq!(store.collect(), Ok(Collected { blocks: 0, names: 0, sectors: 0, free: before.free }));
    // They have ended: what no name retains goes, the object stays whole.
    store.set_time(LEASE_NS);
    let freed = (record_sectors(3000) + record_sectors(1)) as u64;
    assert_eq!(store.collect(), Ok(Collected { blocks: 2, names: 0, sectors: freed, free: before.free + freed }));
    assert!(!store.has(&a) && !store.has(&b));
    assert_eq!(read_object(&mut store, &kept), block(2, 40_000));
    assert_eq!(store.stats().blocks, before.blocks - 2);
    // A new version keeps the first in the name's history: nothing goes.
    let next = object(&mut store, 3, 20_000);
    assert_eq!(store.publish(b"keep", 1, &next, OWNER), Ok(2));
    store.set_time(2 * LEASE_NS);
    assert_eq!((store.collect().unwrap().names, store.collect().unwrap().blocks), (0, 0));
    assert_eq!(read_object(&mut store, &kept), block(2, 40_000));
    // HISTORY versions later the first falls out: its record and the blocks only it held go.
    let mut last = next;
    for v in 2..=HISTORY as u64 {
        last = store.put(Codec::Raw, &block(10 + v as usize, 100)).unwrap();
        assert_eq!(store.publish(b"keep", v, &last, OWNER), Ok(v + 1));
    }
    store.set_time(4 * LEASE_NS);
    let collected = store.collect().unwrap();
    // The 40 KB object's node and its chunks: its first two chunks are the same bytes (block() repeats every 256), one block.
    assert_eq!((collected.names, collected.blocks), (1, 3));
    assert_eq!(store.resolve(b"keep"), Ok((HISTORY as u64 + 1, last)));
    assert_eq!(store.history(b"keep").unwrap().iter().map(|v| v.version).collect::<Vec<_>>(), (2..=HISTORY as u64 + 1).rev().collect::<Vec<_>>());
    assert_eq!(read_object(&mut store, &next), block(3, 20_000));
    assert!(!store.has(&kept));
    drop(store);
    // A mount finds the same.
    let mut room = Room::new(256).at(4 * LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.resolve(b"keep"), Ok((HISTORY as u64 + 1, last)));
    assert_eq!(store.history(b"keep").unwrap().len(), HISTORY);
    assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0));
    assert_eq!(read_object(&mut store, &next), block(3, 20_000));
}

#[test]
fn a_put_starts_the_lease_again() {
    let mut medium = Memory::new(64);
    let mut room = Room::new(16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let a = store.put(Codec::Raw, b"a").unwrap();
    store.set_time(LEASE_NS - 1);
    assert_eq!(store.put(Codec::Raw, b"a"), Ok(a));
    store.set_time(LEASE_NS + 5);
    assert_eq!(store.collect().unwrap().blocks, 0);
    store.set_time(2 * LEASE_NS - 1);
    assert_eq!(store.collect().unwrap().blocks, 1);
    assert!(!store.has(&a));
}

#[test]
fn freed_room_is_written_again_when_the_medium_is_full() {
    let mut medium = Memory::new(FIRST as usize + 6 * record_sectors(4000));
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let kept = store.put(Codec::Raw, &block(0, 4000)).unwrap();
    store.publish(b"kept", 0, &kept, OWNER).unwrap();
    for i in 1..5 { store.put(Codec::Raw, &block(i, 4000)).unwrap(); }
    // Full while every lease runs: a collection frees nothing, the put is refused.
    assert_eq!(store.put(Codec::Raw, &block(9, 4000)), Err(Error::Full));
    // Later the put finds the room a collection frees, between records that stay.
    store.set_time(LEASE_NS);
    let fresh = store.put(Codec::Raw, &block(9, 4000)).unwrap();
    assert_eq!(store.stats().blocks, 2);
    for i in 10..13 { store.put(Codec::Raw, &block(i, 4000)).unwrap(); }
    drop(store);
    let mut room = Room::new(64).at(LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(get(&mut store, &kept).unwrap(), block(0, 4000));
    assert_eq!(get(&mut store, &fresh).unwrap(), block(9, 4000));
    assert_eq!((store.stats().blocks, store.stats().corrupt, store.stats().damaged), (5, 0, 0));
}

#[test]
fn nothing_is_collected_while_a_name_lacks_a_block() {
    let mut medium = Memory::new(512);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let loose = store.put(Codec::Raw, b"loose").unwrap();
    let root = object(&mut store, 4, 40_000);
    store.publish(b"obj", 0, &root, OWNER).unwrap();
    // A chunk of the object found corrupt leaves the index.
    let chunk = Cid::raw(&block(4, 40_000)[16384..32768]);
    let lba = records(store.device()).into_iter().find(|(_, r)| r.as_ref().is_some_and(|r| r.starts_with(b"MIND-BLK") && r[16..52] == chunk.to_bytes())).unwrap().0;
    store.device().flip(lba + 3, 7);
    assert_eq!(get(&mut store, &chunk), Err(Error::Corrupt));
    store.set_time(LEASE_NS);
    let before = store.stats();
    assert_eq!(store.collect(), Err(Error::Incomplete));
    assert!(store.has(&loose));
    assert_eq!(store.stats(), before);
    // The chunk put again: the collection goes ahead, and frees the corrupt copy too.
    store.put(Codec::Raw, &block(4, 40_000)[16384..32768]).unwrap();
    let collected = store.collect().unwrap();
    assert_eq!(collected.blocks, 2);
    assert_eq!((store.has(&loose), store.stats().corrupt), (false, 0));
    assert_eq!(read_object(&mut store, &root), block(4, 40_000));
}

#[test]
fn a_published_directory_tree_keeps_its_files_across_a_collection() {
    use tree::Kind::{Directory, File};
    let mut medium = Memory::new(2048);
    let (root, small, big, inner, alone, unretained);
    {
        let mut room = Room::new(256);
        let mut store = mount(&mut medium, &mut room).unwrap();
        // A file of one block, one over several, a subdirectory with a file of its own, an empty directory.
        small = store.put(Codec::Raw, &block(1, 3000)).unwrap();
        big = object(&mut store, 2, 40_000);
        inner = store.put(Codec::Raw, b"inner").unwrap();
        let sub = directory(&mut store, &[entry("inner.txt", File, 5, inner)]);
        let empty = directory(&mut store, &[]);
        root = directory(&mut store, &[entry("a.txt", File, 3000, small), entry("big.bin", File, 40_000, big), entry("empty", Directory, 0, empty), entry("sub", Directory, 1, sub)]);
        // Another tree, which no name retains.
        alone = store.put(Codec::Raw, &block(3, 2000)).unwrap();
        unretained = directory(&mut store, &[entry("alone", File, 2000, alone)]);
        assert_eq!(store.publish(b"home", 0, &root, OWNER), Ok(1));
        // The owner is charged the bytes of the files under the root.
        assert_eq!(store.usage(OWNER).retained, 3000 + 40_000 + 5);
        store.set_time(LEASE_NS);
        assert_eq!(store.collect().unwrap().blocks, 2);
        assert!(!store.has(&unretained) && !store.has(&alone));
        for cid in [root, sub, empty, small, inner] { assert!(store.has(&cid)); }
        assert_eq!(read_object(&mut store, &big), block(2, 40_000));
    }
    // A mount reads the tree's bytes for the account again, and a collection after it keeps the tree.
    let mut room = Room::new(256).at(LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.usage(OWNER).retained, 3000 + 40_000 + 5);
    store.set_time(2 * LEASE_NS);
    assert_eq!(store.collect().unwrap().blocks, 0);
    assert_eq!(get(&mut store, &inner).unwrap(), b"inner");
    assert_eq!(read_object(&mut store, &big), block(2, 40_000));
    // Removed, the name retains nothing: the whole tree goes.
    assert_eq!(store.unpublish(b"home", 1, OWNER), Ok(2));
    store.collect().unwrap();
    assert_eq!(store.stats().blocks, 0);
    assert!(!store.has(&root) && !store.has(&small));
}

#[test]
fn a_tree_missing_a_files_block_is_incomplete() {
    use tree::Kind::{Directory, File};
    let mut medium = Memory::new(512);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    // A file whose first chunk was never put, in a subdirectory.
    let chunk = [7u8; dag::CHUNK];
    let x = store.put(Codec::Raw, b"x").unwrap();
    let mut node = [0u8; dag::NODE_MAX];
    let len = dag::encode(dag::CHUNK as u64 + 1, &[Cid::raw(&chunk), x], &mut node);
    let partial = store.put(Codec::DagCbor, &node[..len]).unwrap();
    let sub = directory(&mut store, &[entry("partial", File, dag::CHUNK as u64 + 1, partial)]);
    let root = directory(&mut store, &[entry("sub", Directory, 1, sub)]);
    assert_eq!(store.publish(b"tree", 0, &root, OWNER), Err(Error::Incomplete));
    assert_eq!(store.pin(&root, OWNER), Err(Error::Incomplete));
    assert_eq!(store.commit(&[Update { name: b"tree", expected: 0, root: Some(root) }], OWNER), Err(Error::Incomplete));
    // A subdirectory never put.
    let dangling = directory(&mut store, &[entry("gone", Directory, 0, Cid::of(Codec::DagCbor, b"never stored"))]);
    assert_eq!(store.publish(b"tree", 0, &dangling, OWNER), Err(Error::Incomplete));
    assert_eq!((store.resolve(b"tree"), store.stats().pins), (Err(Error::NotFound), 0));
    // With the chunk put, the tree is published; a tree whose entry disagrees with its file is not one.
    store.put(Codec::Raw, &chunk).unwrap();
    assert_eq!(store.publish(b"tree", 0, &root, OWNER), Ok(1));
    assert_eq!(store.usage(OWNER).retained, dag::CHUNK as u64 + 1);
    let wrong = directory(&mut store, &[entry("x", File, 2, x)]);
    assert_eq!(store.publish(b"wrong", 0, &wrong, OWNER), Err(Error::Invalid));
}

#[test]
fn a_tree_that_needs_more_steps_than_the_store_gives_is_refused() {
    use tree::Kind::{Directory, File};
    // A walk takes at most four steps for each block the index holds, and 64 more: 320 for 64 slots. A directory whose
    // entries all name one subdirectory of one file takes 1 + 4 per entry.
    let mut medium = Memory::new(512);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let x = store.put(Codec::Raw, b"x").unwrap();
    let sub = directory(&mut store, &[entry("f", File, 1, x)]);
    let names: Vec<String> = (0..100).map(|k| format!("e{k:03}")).collect();
    let wide = |n: usize| names[..n].iter().map(|name| entry(name, Directory, 1, sub)).collect::<Vec<_>>();
    let (within, past) = (directory(&mut store, &wide(79)), directory(&mut store, &wide(80)));
    assert_eq!(store.publish(b"within", 0, &within, OWNER), Ok(1));
    assert_eq!(store.usage(OWNER).retained, 79);
    // Refused as a tree out of shape, with nothing written; so are a pin and a commit of it.
    assert_eq!(store.publish(b"past", 0, &past, OWNER), Err(Error::Invalid));
    assert_eq!(store.pin(&past, OWNER), Err(Error::Invalid));
    assert_eq!(store.commit(&[Update { name: b"past", expected: 0, root: Some(past) }], OWNER), Err(Error::Invalid));
    assert_eq!(store.resolve(b"past"), Err(Error::NotFound));
}

#[test]
fn a_store_with_more_gaps_than_its_list_of_runs_keeps_the_longest() {
    // 310-STO-0048: a list of 8 runs, and 20 gaps of a sector between blocks, then the rest of the medium.
    let mut medium = Memory::new(1024);
    let mut room = Room::new(256);
    room.holes = vec![Extent::EMPTY; 8];
    let mut store = mount(&mut medium, &mut room).unwrap();
    let small: Vec<Cid> = (0..40).map(|i| store.put(Codec::Raw, &block(100 + i, 64)).unwrap()).collect();
    assert_eq!(record_sectors(64), 1);
    // The odd ones put again later, so their leases run on when the even ones' have ended.
    store.set_time(LEASE_NS);
    for (i, cid) in small.iter().enumerate().skip(1).step_by(2) { assert_eq!(store.put(Codec::Raw, &block(100 + i, 64)), Ok(*cid)); }
    assert_eq!(store.collect().unwrap().blocks, 20);
    let tail = 1024 - store.stats().used;
    assert!(tail > 900, "{tail}");
    // The list keeps the rest of the medium, not only the first gaps: a block of many sectors finds room.
    assert_eq!(store.stats().free, tail + 7);
    let big = store.put(Codec::Raw, &block(1, 4000)).unwrap();
    assert!(record_sectors(4000) > 1);
    // A block of one sector goes into the first gap.
    let one = store.put(Codec::Raw, &block(2, 64)).unwrap();
    drop(store);
    // A mount scans the same and keeps the same.
    let mut room = Room::new(256).at(LEASE_NS);
    room.holes = vec![Extent::EMPTY; 8];
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((get(&mut store, &big), get(&mut store, &one)), (Ok(block(1, 4000)), Ok(block(2, 64))));
    assert!(store.stats().free >= 1024 - store.stats().used, "{:?}", store.stats());
    assert!(store.put(Codec::Raw, &block(3, 8000)).is_ok());
    for cid in small.iter().skip(1).step_by(2) { assert_eq!(get(&mut store, cid).map(|_| ()), Ok(()), "{cid:?}"); }
}

#[test]
fn a_collection_stopped_in_the_middle_is_finished_by_the_next_mount() {
    let mut medium = Memory::new(64);
    let x;
    {
        let mut room = Room::new(8);
        let mut store = mount(&mut medium, &mut room).unwrap();
        store.put(Codec::Raw, b"first").unwrap();
        x = store.put(Codec::Raw, &block(5, 2000)).unwrap();
        store.put(Codec::Raw, b"last").unwrap();
    }
    // Stopped after the marker over x's record: its data is still there.
    let n = record_sectors(2000) as u32;
    let at = (FIRST as usize + 1) * SECTOR;
    let mut marker = [0u8; 48];
    marker[..8].copy_from_slice(b"MIND-DEL");
    marker[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    marker[12..16].copy_from_slice(&n.to_le_bytes());
    let check = sha256::digest(&marker[..16]);
    marker[16..48].copy_from_slice(&check);
    plant(&mut medium, FIRST + 1, &marker);
    let mut room = Room::new(8);
    let store = mount(&mut medium, &mut room).unwrap();
    assert!(!store.has(&x));
    assert_eq!((store.stats().blocks, store.stats().corrupt, store.stats().damaged), (2, 0, 0));
    drop(store);
    assert!(medium.data[at..at + n as usize * SECTOR].iter().all(|&b| b == 0), "the freed sectors are blank");
}

#[test]
fn random_puts_names_collections_and_remounts_match_a_model() {
    let mut medium = Memory::new(768);
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut next = |bound: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % bound };
    // Every block put: its bytes and when its lease began; names and the block each points at.
    let mut blocks: HashMap<Cid, (Vec<u8>, u64)> = HashMap::new();
    // Each name's kept versions, newest first.
    let mut names: HashMap<Vec<u8>, Vec<(u64, Cid)>> = HashMap::new();
    let mut now = 0u64;
    for round in 0..6 {
        let mut room = Room::new(128).at(now);
        let mut store = mount(&mut medium, &mut room).unwrap();
        for (_, lease) in blocks.values_mut() { *lease = now; }
        for _ in 0..60 {
            now += next(LEASE_NS / 8);
            store.set_time(now);
            let retained = |blocks: &HashMap<Cid, (Vec<u8>, u64)>, names: &HashMap<Vec<u8>, Vec<(u64, Cid)>>, cid: &Cid| {
                names.values().flatten().any(|(_, r)| r == cid) || now < blocks[cid].1 + LEASE_NS
            };
            match next(6) {
                0 | 1 => {
                    let data = block(next(40) as usize, [1, 600, 3000, 9000][next(4) as usize]);
                    match store.put(Codec::Raw, &data) {
                        Ok(cid) => { blocks.insert(cid, (data, now)); }
                        Err(e) => assert_eq!(e, Error::Full, "round {round}"),
                    }
                }
                2 if !blocks.is_empty() => {
                    let cid = *blocks.keys().nth(next(blocks.len() as u64) as usize).unwrap();
                    let name = vec![b'n', b'0' + next(3) as u8];
                    let version = names.get(&name).map_or(0, |h| h[0].0);
                    match store.publish(&name, version, &cid, OWNER) {
                        Ok(v) => {
                            assert_eq!(v, version + 1);
                            let kept = names.entry(name).or_default();
                            kept.insert(0, (v, cid));
                            kept.truncate(HISTORY);
                        }
                        Err(Error::Incomplete) => assert!(!store.has(&cid)),
                        Err(e) => assert_eq!(e, Error::Full),
                    }
                }
                3 => {
                    store.collect().unwrap();
                    for cid in blocks.keys() { assert_eq!(store.has(cid), retained(&blocks, &names, cid), "round {round}"); }
                }
                // Two names at once (304-STO-0007): both change or neither; sometimes from a stale version.
                4 if blocks.len() >= 2 => {
                    let first = next(3) as u8;
                    let pair = [vec![b'n', b'0' + first], vec![b'n', b'0' + (first + 1 + next(2) as u8) % 3]];
                    let roots = [0, 1].map(|_| *blocks.keys().nth(next(blocks.len() as u64) as usize).unwrap());
                    let current = [0, 1].map(|k| names.get(&pair[k]).map_or(0, |h| h[0].0));
                    let stale = next(4) == 0;
                    let updates = [0, 1].map(|k| Update { name: &pair[k], expected: current[k] + (stale && k == 0) as u64, root: Some(roots[k]) });
                    match store.commit(&updates, OWNER) {
                        Ok(v) => {
                            assert!(!stale);
                            assert_eq!(v[..2], [current[0] + 1, current[1] + 1]);
                            for k in 0..2 {
                                let kept = names.entry(pair[k].clone()).or_default();
                                kept.insert(0, (v[k], roots[k]));
                                kept.truncate(HISTORY);
                            }
                        }
                        Err(Error::Conflict) => assert!(stale),
                        Err(Error::Incomplete) => assert!(!store.has(&roots[0]) || !store.has(&roots[1])),
                        Err(e) => assert_eq!(e, Error::Full),
                    }
                }
                _ => {}
            }
            // What is retained is always there and whole, whatever collections the puts started.
            let keys: Vec<Cid> = blocks.keys().copied().collect();
            for cid in keys.iter().filter(|c| retained(&blocks, &names, c)) {
                assert_eq!(get(&mut store, cid).unwrap(), blocks[cid].0, "round {round}");
            }
            blocks.retain(|cid, _| store.has(cid));
            for (name, kept) in &names {
                assert_eq!(store.resolve(name), Ok(kept[0]));
                assert_eq!(store.history(name).unwrap().iter().map(|v| (v.version, v.root().unwrap())).collect::<Vec<_>>(), *kept);
            }
        }
        assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0));
    }
}

#[test]
fn leases_start_again_when_a_mount_is_done() {
    let mut medium = Memory::new(64);
    let a;
    {
        let mut room = Room::new(8);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.put(Codec::Raw, b"a").unwrap();
    }
    // The mount began at 0 and took longer than a lease: the leases run from when it is done.
    let mut room = Room::new(8);
    let mut store = mount(&mut medium, &mut room).unwrap();
    store.renew(3 * LEASE_NS);
    store.set_time(4 * LEASE_NS - 1);
    assert_eq!(store.collect().unwrap().blocks, 0);
    store.set_time(4 * LEASE_NS);
    assert_eq!(store.collect().unwrap().blocks, 1);
    assert!(!store.has(&a));
}

#[test]
fn a_removed_name_retains_nothing_and_keeps_its_version() {
    let mut medium = Memory::new(512);
    let (a, b);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = object(&mut store, 6, 30_000);
        assert_eq!(store.publish(b"doc", 0, &a, OWNER), Ok(1));
        assert_eq!(store.unpublish(b"doc", 0, OWNER), Err(Error::Conflict));
        assert_eq!(store.unpublish(b"doc", 1, OWNER), Ok(2));
        assert_eq!(store.resolve(b"doc"), Err(Error::NotFound));
        assert_eq!(store.unpublish(b"doc", 2, OWNER), Err(Error::NotFound));
        assert_eq!(store.unpublish(b"none", 0, OWNER), Err(Error::NotFound));
        let history = store.history(b"doc").unwrap();
        assert_eq!((history.len(), history[0].version, history[0].root()), (1, 2, None));
        // The data goes only when a collection finds nothing else retains it (deleting a reference is not deleting data).
        assert!(store.has(&a));
        store.set_time(LEASE_NS);
        let collected = store.collect().unwrap();
        assert_eq!(collected.names, 1);
        assert!(!store.has(&a));
        // Publishing from the removal's version creates the name again; a stale version cannot.
        b = store.put(Codec::Raw, b"again").unwrap();
        assert_eq!(store.publish(b"doc", 0, &b, OWNER), Err(Error::Conflict));
        assert_eq!(store.publish(b"doc", 2, &b, OWNER), Ok(3));
        assert_eq!(store.usage(OWNER).names, 1);
    }
    let mut room = Room::new(64).at(LEASE_NS);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.resolve(b"doc"), Ok((3, b)));
    assert_eq!(store.history(b"doc").unwrap().iter().map(|v| (v.version, v.root())).collect::<Vec<_>>(), vec![(3, Some(b)), (2, None)]);
}

#[test]
fn a_pin_retains_its_object_until_its_owner_unpins_it() {
    let mut medium = Memory::new(512);
    let (root, id);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        root = object(&mut store, 7, 30_000);
        assert_eq!(store.pin(&Cid::raw(b"never stored"), OWNER), Err(Error::Incomplete));
        id = store.pin(&root, OWNER).unwrap();
        assert_eq!(store.usage(OWNER), Usage { retained: 30_000, quota: 512 * 512 / 4 * 3, names: 0, pins: 1 });
        assert_eq!(store.usage(OWNER + 1).retained, 0);
        store.set_time(LEASE_NS);
        assert_eq!(store.collect().unwrap().blocks, 0);
        assert_eq!(store.unpin(id, OWNER + 1), Err(Error::Rights));
        assert_eq!(store.unpin(id + 1, OWNER), Err(Error::NotFound));
    }
    // A pin survives a mount, and its ids go on.
    let mut room = Room::new(64).at(LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.pins(OWNER).map(|p| (p.id, p.root(), p.size)).collect::<Vec<_>>(), vec![(id, root, 30_000)]);
    let second = store.pin(&root, OWNER).unwrap();
    assert!(second > id);
    // Two pins of one object count it once.
    assert_eq!(store.usage(OWNER).retained, 30_000);
    assert_eq!(store.unpin(id, OWNER), Ok(()));
    assert_eq!(store.unpin(second, OWNER), Ok(()));
    assert_eq!(store.stats().pins, 0);
    store.set_time(2 * LEASE_NS);
    assert!(store.collect().unwrap().blocks > 0);
    assert!(!store.has(&root));
    drop(store);
    let mut room = Room::new(64).at(2 * LEASE_NS);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.stats().pins, store.stats().damaged), (0, 0));
}

// The files `tree::files` lists under `root`, each read back through the store: its path and bytes.
fn read_tree<D: Device>(store: &mut Store<D>, root: &Cid) -> Vec<(String, Vec<u8>)> {
    let mut buffer = Box::new([0u8; dag::CHUNK]);
    let mut path = vec![0u8; tree::PATH_MAX];
    let mut left = u64::MAX;
    let mut out = Vec::new();
    tree::files(store, root, &mut buffer, &mut path, &mut left, |store, path, size, cid| {
        let mut bytes = vec![0u8; size as usize];
        let mut chunk = Box::new([0u8; dag::CHUNK]);
        let mut done = 0;
        while done < bytes.len() { done += dag::read_at(store, cid, done as u64, &mut bytes[done..], &mut chunk)?; }
        out.push((String::from_utf8(path.to_vec()).unwrap(), bytes));
        Ok(())
    }).unwrap();
    out
}

#[test]
fn the_updaters_releases_outlive_another_owners_names_and_a_collection() {
    use tree::Kind::{Directory, File};
    // The updater's client and the shell's: the same rights, two owners (351-STO-0006).
    let updater = rights::OWNER_UPDATER | OWNER;
    let mut medium = Memory::new(2048);
    let (first, second, loader, kernel_one, kernel_two, kept);
    {
        let mut room = Room::new(256);
        let mut store = mount(&mut medium, &mut room).unwrap();
        // Two releases as trees of their files: the loader the same in both, the kernel and the manifest not.
        loader = object(&mut store, 1, 40_000);
        let release = |store: &mut Store<&mut Memory>, kernel: Cid, manifest: &[u8]| {
            let manifest = store.put(Codec::Raw, manifest).unwrap();
            let boot = directory(store, &[entry("BOOTX64.EFI", File, 40_000, loader)]);
            let efi = directory(store, &[entry("BOOT", Directory, 1, boot)]);
            directory(store, &[entry("EFI", Directory, 1, efi), entry("MANIFEST", File, 9, manifest), entry("kernel", File, 60_000, kernel)])
        };
        kernel_one = object(&mut store, 2, 60_000);
        first = release(&mut store, kernel_one, b"version 1");
        kernel_two = object(&mut store, 3, 60_000);
        second = release(&mut store, kernel_two, b"version 2");
        let one = store.pin(&first, updater).unwrap();
        kept = store.pin(&second, updater).unwrap();
        // Names are anyone's: the shell names a release, points the name elsewhere and removes it. It cannot end the
        // updater's pins, and its account holds nothing of them.
        assert_eq!(store.publish(b"release/2", 0, &second, OWNER), Ok(1));
        assert_eq!(store.publish(b"release/2", 1, &first, OWNER), Ok(2));
        assert_eq!(store.unpublish(b"release/2", 2, OWNER), Ok(3));
        for id in [one, kept] { assert_eq!(store.unpin(id, OWNER), Err(Error::Rights)); }
        assert_eq!(store.pins(OWNER).count(), 0);
        assert_eq!(store.usage(updater).retained, 2 * (40_000 + 9 + 60_000));
        // Once every name is gone and the leases have run out, a collection keeps both releases whole.
        store.set_time(LEASE_NS);
        assert_eq!(store.unpublish(b"release/2", 3, OWNER), Err(Error::NotFound));
        store.collect().unwrap();
        store.collect().unwrap();
        for (root, kernel, manifest) in [(first, 2, "version 1"), (second, 3, "version 2")] {
            assert_eq!(read_tree(&mut store, &root), vec![
                ("EFI/BOOT/BOOTX64.EFI".to_string(), block(1, 40_000)),
                ("MANIFEST".to_string(), manifest.as_bytes().to_vec()),
                ("kernel".to_string(), block(kernel, 60_000)),
            ]);
        }
        // The updater ends the older release's pin: what only it held goes, what both share stays.
        assert_eq!(store.unpin(one, updater), Ok(()));
        store.set_time(2 * LEASE_NS);
        store.collect().unwrap();
        assert!(!store.has(&first) && !store.has(&kernel_one));
        assert!(store.has(&loader) && store.has(&kernel_two));
        assert_eq!(store.usage(updater).retained, 40_000 + 9 + 60_000);
    }
    // After a mount the updater finds its release by its own pins, whole.
    let mut room = Room::new(256).at(2 * LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.pins(updater).map(|p| (p.id, p.root())).collect::<Vec<_>>(), vec![(kept, second)]);
    assert_eq!(store.pins(OWNER).count(), 0);
    store.set_time(3 * LEASE_NS);
    store.collect().unwrap();
    assert_eq!(read_tree(&mut store, &second).iter().map(|(p, b)| (p.as_str(), b.len())).collect::<Vec<_>>(), [("EFI/BOOT/BOOTX64.EFI", 40_000), ("MANIFEST", 9), ("kernel", 60_000)]);
}

#[test]
fn an_owner_retains_no_more_than_its_quota() {
    // A medium of 128 sectors: each owner may retain 48 KiB.
    let mut medium = Memory::new(128);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let quota = 128 * 512 / 4 * 3;
    let big = object(&mut store, 8, 30_000);
    let other = object(&mut store, 9, 20_000);
    assert_eq!(store.publish(b"big", 0, &big, OWNER), Ok(1));
    // The same object under a second name and a pin costs nothing more.
    assert_eq!(store.publish(b"same", 0, &big, OWNER), Ok(1));
    store.pin(&big, OWNER).unwrap();
    assert_eq!(store.usage(OWNER).retained, 30_000);
    // Another 20 000 bytes would pass 49 152.
    assert!(30_000 + 20_000 > quota);
    assert_eq!(store.publish(b"other", 0, &other, OWNER), Err(Error::Quota));
    assert_eq!(store.pin(&other, OWNER), Err(Error::Quota));
    assert_eq!(store.resolve(b"other"), Err(Error::NotFound));
    // Another owner has a quota of its own.
    assert_eq!(store.publish(b"other", 0, &other, OWNER + 1), Ok(1));
    assert_eq!(store.usage(OWNER + 1).retained, 20_000);
}

// The updater's owner, as blockstore/src/main.rs keeps a reserve for it (351-STO-0043).
fn updater_owner(owner: u16) -> bool { owner < rights::FIRST_DOMAIN_CLIENT && owner & rights::OWNER_BITS == rights::OWNER_UPDATER }

#[test]
fn a_quarter_of_the_medium_is_kept_for_the_updater() {
    // A medium of 1024 sectors, 512 KiB: each owner may retain 393 216 bytes, and every owner but the updater together
    // as much, so a quarter stays for the updater.
    let mut medium = Memory::new(1024);
    let mut room = Room::new(256);
    let mut store = mount(&mut medium, &mut room).unwrap();
    store.reserve_for(Some(updater_owner));
    let quota = 1024 * 512 / 4 * 3;
    let (shell, other, updater) = (OWNER, 3, rights::OWNER_UPDATER | OWNER);
    let (shells, others, more, release) = (object(&mut store, 1, 250_000), object(&mut store, 2, 140_000), object(&mut store, 3, 10_000), object(&mut store, 4, 60_000));
    assert_eq!(store.publish(b"shell", 0, &shells, shell), Ok(1));
    assert_eq!(store.publish(b"other", 0, &others, other), Ok(1));
    // Another owner's quota is what the others together leave it.
    assert_eq!(store.usage(other).quota, quota - 250_000);
    assert_eq!(store.usage(shell).quota, quota - 140_000);
    // 400 000 together would pass the quota, though each owner is within its own: refused, nothing written.
    assert!(140_000 + 10_000 < quota && 250_000 + 140_000 + 10_000 > quota);
    assert_eq!(store.publish(b"more", 0, &more, other), Err(Error::Quota));
    assert_eq!(store.pin(&more, shell), Err(Error::Quota));
    assert_eq!(store.commit(&[Update { name: b"more", expected: 0, root: Some(more) }], other).map(drop), Err(Error::Quota));
    assert_eq!(store.resolve(b"more"), Err(Error::NotFound));
    // A root another owner retains already is counted once across them: it costs the others nothing more.
    assert_eq!(store.publish(b"shell-too", 0, &shells, other), Ok(1));
    // The updater pins its release in the quarter kept for it, and its own quota is the whole three quarters.
    assert!(store.pin(&release, updater).is_ok());
    assert_eq!(store.usage(updater).quota, quota);
    assert_eq!(store.usage(updater).retained, 60_000);
    // A domain's client is another owner, whatever its low bits.
    assert!(!updater_owner(rights::FIRST_DOMAIN_CLIENT | rights::OWNER_UPDATER));
    assert_eq!(store.publish(b"domain", 0, &more, rights::FIRST_DOMAIN_CLIENT | rights::OWNER_UPDATER), Err(Error::Quota));
    // A new owner, 10 000 bytes of its own: past the others' bound under the reserve; without one (a RAM disk) each owner
    // is bounded by its own quota alone, as before.
    assert_eq!(store.publish(b"more", 0, &more, 5), Err(Error::Quota));
    store.reserve_for(None);
    assert_eq!(store.usage(other).quota, quota);
    assert_eq!(store.publish(b"more", 0, &more, 5), Ok(1));
}

#[test]
fn each_version_links_the_one_before() {
    // MC-4.5: the history's links are explicit on the medium, from each version's record to the root before it.
    let mut medium = Memory::new(256);
    let (a, b);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.put(Codec::Raw, b"first").unwrap();
        b = store.put(Codec::Raw, b"second").unwrap();
        assert_eq!(store.publish(b"doc", 0, &a, OWNER), Ok(1));
        assert_eq!(store.publish(b"doc", 1, &b, OWNER + 1), Ok(2));
        assert_eq!(store.unpublish(b"doc", 2, OWNER), Ok(3));
    }
    // Each name record: version, root (none for the removal), the root before it (none for the first), owner.
    let mut records: Vec<(u64, Vec<u8>, Vec<u8>, u16)> = records(&medium).into_iter().filter_map(|(_, r)| r).filter(|s| s.starts_with(b"MIND-REF"))
        .map(|s| (u64::from_le_bytes(s[12..20].try_into().unwrap()), s[20..56].to_vec(), s[56..92].to_vec(), u16::from_le_bytes([s[158], s[159]])))
        .collect();
    records.sort();
    let none = vec![0u8; 36];
    assert_eq!(records, vec![
        (1, a.to_bytes().to_vec(), none.clone(), OWNER),
        (2, b.to_bytes().to_vec(), a.to_bytes().to_vec(), OWNER + 1),
        (3, none, b.to_bytes().to_vec(), OWNER),
    ]);
    let mut room = Room::new(64);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.history(b"doc").unwrap().iter().map(|v| (v.version, v.owner)).collect::<Vec<_>>(), vec![(3, OWNER)]);
}

// Two names and a third, each with a stored object; the store after `commit(a, b)` from their first versions.
#[test]
fn a_removal_ends_the_versions_before_it_at_a_mount_too() {
    let mut medium = Memory::new(512);
    let (x, y, z);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        // A block nothing retains first, so that its sectors are free again before the commit record.
        store.put(Codec::Raw, &block(1, 3000)).unwrap();
        (x, y) = (store.put(Codec::Raw, b"x").unwrap(), store.put(Codec::Raw, b"y").unwrap());
        // Both names in one commit record, which stays while `b` keeps its version from it.
        store.commit(&[Update { name: b"a", expected: 0, root: Some(x) }, Update { name: b"b", expected: 0, root: Some(y) }], OWNER).unwrap();
        store.set_time(LEASE_NS);
        assert_eq!(store.collect().map(|c| c.blocks), Ok(1));
        // The removal and the next version go before the commit record on the medium.
        z = store.put(Codec::Raw, b"z").unwrap();
        assert_eq!(store.unpublish(b"a", 1, OWNER), Ok(2));
        assert_eq!(store.publish(b"a", 2, &z, OWNER), Ok(3));
        assert!(find(store.device(), b"MIND-REF").iter().all(|&lba| lba < find(store.device(), b"MIND-TXN")[0]));
        // The removal ended version 1: its root goes at the next collection.
        assert_eq!(store.collect().map(|c| c.blocks), Ok(1));
        assert!(!store.has(&x));
        assert_eq!(store.history(b"a").unwrap().iter().map(|v| v.version).collect::<Vec<_>>(), [3, 2]);
    }
    // A mount that meets version 1 in the commit record after them keeps it no more than the store did (309-STO-0040's
    // model found it).
    let mut room = Room::new(64).at(LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.history(b"a").unwrap().iter().map(|v| v.version).collect::<Vec<_>>(), [3, 2]);
    assert_eq!(store.collect().map(|c| c.blocks), Ok(0));
    assert_eq!((store.resolve(b"a"), store.resolve(b"b")), (Ok((3, z)), Ok((1, y))));
}

fn two_names(store: &mut Store<&mut Memory>) -> [Cid; 4] {
    let roots = [object(store, 21, 20_000), object(store, 22, 100), object(store, 23, 30_000), object(store, 24, 50)];
    assert_eq!(store.publish(b"a", 0, &roots[0], OWNER), Ok(1));
    assert_eq!(store.publish(b"b", 0, &roots[1], OWNER), Ok(1));
    roots
}

#[test]
fn a_commit_changes_every_name_or_none() {
    let mut medium = Memory::new(512);
    let mut room = Room::with_names(64, 16);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let [a1, b1, a2, b2] = two_names(&mut store);
    let free = store.stats().free;
    // Refusals write nothing and change no name: a stale version, a root not stored, the same name twice, too many.
    let refused: [(&[Update], Error); 6] = [
        (&[Update { name: b"a", expected: 1, root: Some(a2) }, Update { name: b"b", expected: 2, root: Some(b2) }], Error::Conflict),
        (&[Update { name: b"a", expected: 1, root: Some(a2) }, Update { name: b"c", expected: 0, root: Some(Cid::raw(b"never stored")) }], Error::Incomplete),
        (&[Update { name: b"a", expected: 1, root: Some(a2) }, Update { name: b"a", expected: 1, root: Some(b2) }], Error::Invalid),
        (&[Update { name: b"a", expected: 1, root: Some(a2) }, Update { name: b"gone", expected: 0, root: None }], Error::NotFound),
        (&[Update { name: b"a:b", expected: 0, root: Some(a2) }], Error::Invalid),
        (&[], Error::Invalid),
    ];
    for (updates, error) in refused {
        assert_eq!(store.commit(updates, OWNER).map(|_| ()), Err(error));
        assert_eq!((store.resolve(b"a"), store.resolve(b"b"), store.resolve(b"c")), (Ok((1, a1)), Ok((1, b1)), Err(Error::NotFound)));
        assert_eq!(store.stats().free, free);
    }
    let many: Vec<Vec<u8>> = (0..=COMMIT_MAX).map(|k| format!("n{k}").into_bytes()).collect();
    let many: Vec<Update> = many.iter().map(|name| Update { name, expected: 0, root: Some(b2) }).collect();
    assert_eq!(store.commit(&many, OWNER).map(|_| ()), Err(Error::Invalid));
    assert_eq!(store.commit(&many[..COMMIT_MAX], OWNER).map(|v| v[COMMIT_MAX - 1]), Ok(1));
    // Both from their current versions, one name new and one removed: every change at once.
    let updates = [Update { name: b"a", expected: 1, root: Some(a2) }, Update { name: b"b", expected: 1, root: None }, Update { name: b"c", expected: 0, root: Some(b2) }];
    assert_eq!(store.commit(&updates, OWNER).map(|v| v[..3].to_vec()), Ok(vec![2, 2, 1]));
    assert_eq!((store.resolve(b"a"), store.resolve(b"b"), store.resolve(b"c")), (Ok((2, a2)), Err(Error::NotFound), Ok((1, b2))));
    assert_eq!([b"a", b"b", b"c", b"z"].map(|n| store.snapshot(n).unwrap()), [(2, Some(a2)), (2, None), (1, Some(b2)), (0, None)]);
    // Its versions link the roots before them, as a publication's do.
    assert_eq!(store.history(b"a").unwrap().iter().map(|v| (v.version, v.root())).collect::<Vec<_>>(), vec![(2, Some(a2)), (1, Some(a1))]);
    drop(store);
    // A mount finds the commit whole.
    let mut room = Room::with_names(64, 16);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!([b"a", b"b", b"c"].map(|n| store.snapshot(n).unwrap()), [(2, Some(a2)), (2, None), (1, Some(b2))]);
    assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0));
}

// Every current name with `prefix`, asked for 16 at a time after the last one, as a client pages through them.
fn paged(store: &Store<&mut Memory>, prefix: &[u8]) -> Result<(Vec<(String, u64)>, usize), Error> {
    let (mut all, mut calls) = (Vec::<(String, u64)>::new(), 0);
    loop {
        let after = all.last().map(|(n, _)| n.clone().into_bytes()).unwrap_or_default();
        let page: Vec<(String, u64)> = store.names(prefix, &after)?.take(16).map(|(n, v, _)| (String::from_utf8(n.to_vec()).unwrap(), v)).collect();
        calls += 1;
        let last = page.len() < 16;
        all.extend(page);
        if last { return Ok((all, calls)); }
    }
}

#[test]
fn names_are_listed_by_prefix_in_pages() {
    let mut medium = Memory::new(512);
    let mut room = Room::with_names(64, 64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let root = object(&mut store, 31, 100);
    // Published out of order: the list comes in byte order whatever the order of publishing.
    let names: Vec<String> = (0..20).rev().map(|k| format!("list/n{k:02}")).chain(["copy", "list", "lists", "list/n05/x", "z"].map(String::from)).collect();
    for name in &names { assert_eq!(store.publish(name.as_bytes(), 0, &root, OWNER), Ok(1)); }
    assert_eq!(store.publish(b"copy", 1, &root, OWNER), Ok(2));
    assert_eq!(store.unpublish(b"z", 1, OWNER), Ok(2));
    let mut listed: Vec<String> = (0..20).map(|k| format!("list/n{k:02}")).collect();
    listed.insert(6, "list/n05/x".into());
    let (all, calls) = paged(&store, b"list/").unwrap();
    assert_eq!(all.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(), listed);
    assert_eq!(calls, 2);
    // Everything: the removed name is not listed, a name's current version is.
    let (all, calls) = paged(&store, b"").unwrap();
    assert_eq!(all.len(), 24);
    assert_eq!((all[0].clone(), all[1].0.as_str(), all[23].0.as_str(), calls), (("copy".into(), 2), "list", "lists", 2));
    // A page after a name that is not stored starts at the next one; one past the run of the prefix is empty.
    let after: Vec<&[u8]> = store.names(b"list/n1", b"list/n12a").unwrap().map(|(n, _, _)| n).collect();
    assert_eq!(after, [&b"list/n13"[..], b"list/n14", b"list/n15", b"list/n16", b"list/n17", b"list/n18", b"list/n19"]);
    assert_eq!(store.names(b"list/n1", b"list/n19").unwrap().count(), 0);
    assert_eq!(store.names(b"list/n1", b"a").unwrap().count(), 10);
    assert_eq!(store.names(b"q", b"").unwrap().count(), 0);
    // Fewer than 16 come in one call.
    assert_eq!(paged(&store, b"list/n0").map(|(a, c)| (a.len(), c)), Ok((11, 1)));
    // A prefix or a start with a byte no name has; one of 64 bytes is a name's whole length.
    assert_eq!(store.names(b"a:b", b"").map(|n| n.count()).err(), Some(Error::Invalid));
    assert_eq!(store.names(b"", b"a b").map(|n| n.count()).err(), Some(Error::Invalid));
    assert_eq!(store.names(&[b'a'; NAME_MAX], b"").map(|n| n.count()), Ok(0));
    assert_eq!(store.names(&[b'a'; NAME_MAX + 1], b"").map(|n| n.count()).err(), Some(Error::Invalid));
    drop(store);
    // A mount lists the same names.
    let mut room = Room::with_names(64, 64);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(paged(&store, b"list/").unwrap().0.into_iter().map(|(n, _)| n).collect::<Vec<_>>(), listed);
}

#[test]
fn a_commit_past_the_quota_changes_nothing() {
    let mut medium = Memory::new(128);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let (big, other) = (object(&mut store, 8, 30_000), object(&mut store, 9, 20_000));
    let updates = [Update { name: b"big", expected: 0, root: Some(big) }, Update { name: b"other", expected: 0, root: Some(other) }];
    assert_eq!(store.commit(&updates, OWNER).map(|_| ()), Err(Error::Quota));
    assert_eq!((store.resolve(b"big"), store.resolve(b"other")), (Err(Error::NotFound), Err(Error::NotFound)));
    // The same object under two names counts once.
    let updates = [Update { name: b"big", expected: 0, root: Some(big) }, Update { name: b"same", expected: 0, root: Some(big) }];
    assert!(store.commit(&updates, OWNER).is_ok());
    assert_eq!(store.usage(OWNER).retained, 30_000);
}

#[test]
fn a_damaged_or_torn_commit_changes_no_name() {
    // A byte of any sector of the record, or a write that stopped before its last sector: a mount applies none of it.
    for case in 0..5 {
        let mut medium = Memory::new(512);
        let (a1, b1, at);
        {
            let mut room = Room::new(64);
            let mut store = mount(&mut medium, &mut room).unwrap();
            let [x1, y1, a2, b2] = two_names(&mut store);
            (a1, b1) = (x1, y1);
            let updates = [Update { name: b"a", expected: 1, root: Some(a2) }, Update { name: b"b", expected: 1, root: Some(b2) }];
            store.commit(&updates, OWNER).unwrap();
        }
        at = find(&medium, b"MIND-TXN")[0];
        // Two entries: a header and two entry sectors, sealed in four.
        let n = sealed_sectors(3 * SECTOR) as u64;
        match case {
            0 => medium.flip(at, 20),
            1 => medium.flip(at + 1, 30),
            2 => medium.flip(at + 2, 100),
            3 => medium.data[(at + 3) as usize * SECTOR..(at + 4) as usize * SECTOR].fill(0),
            _ => medium.flip(at, 0),
        }
        let mut room = Room::new(64);
        let store = mount(&mut medium, &mut room).unwrap();
        assert_eq!((store.resolve(b"a"), store.resolve(b"b")), (Ok((1, a1)), Ok((1, b1))), "case {case}");
        // A record that does not open is corrupt; one whose frame is damaged leaves its sectors damaged.
        assert_eq!((store.stats().corrupt, store.stats().damaged), if case == 4 { (0, n) } else { (1, 0) }, "case {case}");
    }
}

#[test]
fn a_commit_record_goes_once_no_name_keeps_its_versions() {
    let mut medium = Memory::new(512);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let [_, _, a2, b2] = two_names(&mut store);
    let updates = [Update { name: b"a", expected: 1, root: Some(a2) }, Update { name: b"b", expected: 1, root: Some(b2) }];
    store.commit(&updates, OWNER).unwrap();
    let txn = |m: &Memory| find(m, b"MIND-TXN").len();
    // a moves on HISTORY versions; b still keeps version 2: the record stays.
    for v in 2..2 + HISTORY as u64 { assert_eq!(store.publish(b"a", v, &a2, OWNER), Ok(v + 1)); }
    store.set_time(LEASE_NS);
    store.collect().unwrap();
    assert_eq!(store.history(b"b").unwrap()[0].version, 2);
    drop(store);
    assert_eq!(txn(&medium), 1);
    let mut room = Room::new(64).at(LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.snapshot(b"a").unwrap().0, store.snapshot(b"b").unwrap()), (2 + HISTORY as u64, (2, Some(b2))));
    // Once b moves on too, the record goes with the versions no name keeps.
    for v in 2..2 + HISTORY as u64 { assert_eq!(store.publish(b"b", v, &b2, OWNER), Ok(v + 1)); }
    store.set_time(2 * LEASE_NS);
    assert!(store.collect().unwrap().names >= 2);
    drop(store);
    assert_eq!(txn(&medium), 0);
    let mut room = Room::new(64).at(2 * LEASE_NS);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.snapshot(b"a").unwrap().0, store.snapshot(b"b").unwrap().0, store.stats().damaged), (2 + HISTORY as u64, 2 + HISTORY as u64, 0));
}


#[test]
fn a_collection_cut_by_a_failure_leaves_no_erased_block_acknowledged() {
    // Audit A05 (175-STO-0012): a sweep that fails after erasing a record must not leave it indexed, or a put of the
    // same bytes is acknowledged without a write. Each read and each write of a collection fails in turn; then every
    // block is put again on the same instance, and each must read back whole.
    let blocks: Vec<Vec<u8>> = (0..5).map(|i| block(i, 300 + 2000 * i)).collect();
    // Three blocks whose leases run out, then two put later whose leases still run at the collection; `fail` sets the
    // device's failing read or write for the collection and gives back how many reads and writes it made.
    let run = |fail: (Option<usize>, Option<usize>)| -> (bool, usize, usize) {
        let mut medium = Memory::new(160);
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        let mut cids: Vec<Cid> = blocks[..3].iter().map(|b| store.put(Codec::Raw, b).unwrap()).collect();
        store.set_time(LEASE_NS / 2);
        cids.extend(blocks[3..].iter().map(|b| store.put(Codec::Raw, b).unwrap()));
        store.set_time(LEASE_NS + 1);
        let device = store.device();
        (device.reads, device.written, device.fail_read_at, device.fail_write_at) = (0, 0, fail.0, fail.1);
        let cut = store.collect().is_err();
        let device = store.device();
        let counts = (device.reads, device.written);
        (device.fail_read_at, device.fail_write_at) = (None, None);
        for (b, cid) in blocks.iter().zip(&cids) {
            assert_eq!(store.put(Codec::Raw, b), Ok(*cid), "{:?}", fail);
            assert_eq!(get(&mut store, cid).as_deref(), Ok(&b[..]), "{:?}: a put acknowledged what is not there", fail);
        }
        (cut, counts.0, counts.1)
    };
    let (cut, reads, writes) = run((None, None));
    assert!(!cut && reads > 1 && writes > 3, "{} reads, {} writes", reads, writes);
    for k in 1..=reads { assert!(run((Some(k), None)).0, "read {} of {}", k, reads); }
    for k in 1..=writes { assert!(run((None, Some(k))).0, "write {} of {}", k, writes); }
}

#[test]
fn the_index_grows_with_the_medium() {
    // 251-STO-0013: a hash table of 56-byte slots; inserts and lookups do not shift the index, so 100 000 blocks go in,
    // are found again after a remount, and a collection that frees half of them leaves the rest found.
    assert_eq!(std::mem::size_of::<Entry>(), 56);
    assert_eq!((store::slots_for(1_000), store::slots_for(80_000), store::slots_for(1 << 40)), (4681, 11_428, 1 << 20));
    // The least is 4096 blocks, as the static index held before.
    let mut medium = Memory::new(64);
    let mut room = Room::new(store::slots_for(64));
    assert_eq!(mount(&mut medium, &mut room).unwrap().stats().capacity, 4096);
    let count = 100_000;
    let mut medium = Memory::new(count + 64);
    let mut room = Room::new(store::slots_for(count as u64 * 10));
    let blocks: Vec<Vec<u8>> = (0..count).map(|i| (i as u32).to_le_bytes().to_vec()).collect();
    let started = std::time::Instant::now();
    let cids: Vec<Cid> = {
        let mut store = mount(&mut medium, &mut room).unwrap();
        let cids: Vec<Cid> = blocks.iter().map(|b| store.put(Codec::Raw, b).unwrap()).collect();
        assert_eq!(store.stats().blocks as usize, count);
        cids
    };
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.stats().blocks as usize, count);
    assert!(cids.iter().all(|c| store.has(c)));
    assert!(!store.has(&Cid::raw(b"never stored")));
    // Half are put again later, so their leases still run at the collection.
    store.set_time(LEASE_NS / 2);
    for b in blocks.iter().step_by(2) { store.put(Codec::Raw, b).unwrap(); }
    store.set_time(LEASE_NS + 1);
    assert_eq!(store.collect().unwrap().blocks as usize, count / 2);
    for (i, (b, c)) in blocks.iter().zip(&cids).enumerate() {
        assert_eq!(store.has(c), i % 2 == 0, "block {}", i);
        if i % 2 == 0 && i % 997 == 0 { assert_eq!(get(&mut store, c).unwrap(), *b); }
    }
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

#[test]
fn a_medium_past_two_tebibytes_is_refused() {
    // An index entry names a sector below 2^32.
    struct Huge;
    impl Device for Huge {
        fn sectors(&self) -> u64 { (1 << 32) + 1 }
        fn writable(&self) -> bool { true }
        fn read(&mut self, _: u64, _: &mut [u8]) -> bool { panic!("read before the size is checked") }
        fn write(&mut self, _: u64, _: &[u8]) -> bool { false }
        fn flush(&mut self) -> bool { true }
    }
    let mut room = Room::new(4);
    let mounted = Store::mount(Huge, &SEALER, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0);
    assert_eq!(mounted.err(), Some(Error::TooLarge));
}

#[test]
fn removals_keep_every_other_block_found() {
    // Deletion without tombstones moves later entries back; a small index and many rounds of puts and collections make
    // runs that wrap around its end. A model says what must be found after each round.
    let mut rng = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; rng };
    let mut medium = Memory::new(4096);
    let mut room = Room::new(48);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let mut held: HashMap<Cid, (Vec<u8>, u64)> = HashMap::new();
    let mut now = 0;
    for round in 0..200 {
        for _ in 0..(next() % 12) {
            let data = (next() % 300).to_le_bytes().repeat(1 + (next() % 3) as usize);
            match store.put(Codec::Raw, &data) {
                Ok(cid) => { held.insert(cid, (data, now)); }
                Err(Error::Full) => {}
                Err(e) => panic!("round {}: {:?}", round, e),
            }
        }
        now += LEASE_NS / 3;
        store.set_time(now);
        if round % 3 == 0 {
            store.collect().unwrap();
            held.retain(|_, (_, at)| now < *at + LEASE_NS);
        }
        for (cid, (data, _)) in &held { assert_eq!(get(&mut store, cid).as_ref(), Ok(data), "round {}", round); }
        assert_eq!(store.stats().blocks as usize, held.len(), "round {}", round);
    }
}

/// A medium in a file, for objects larger than memory.
struct FileMedium { file: std::fs::File, sectors: u64 }
impl Device for FileMedium {
    fn sectors(&self) -> u64 { self.sectors }
    fn writable(&self) -> bool { true }
    fn read(&mut self, lba: u64, out: &mut [u8]) -> bool { use std::os::unix::fs::FileExt; self.file.read_exact_at(out, lba * SECTOR as u64).is_ok() }
    fn write(&mut self, lba: u64, data: &[u8]) -> bool { use std::os::unix::fs::FileExt; self.file.write_all_at(data, lba * SECTOR as u64).is_ok() }
    fn flush(&mut self) -> bool { true }
}

// The resident set's peak of this process (Linux), in KiB.
fn peak_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok())).unwrap_or(0)
}

#[test]
#[ignore = "writes a 3 GiB file and takes minutes: run with --ignored, built with -O (MIND_STORE_FILE names the file)"]
fn a_three_gibibyte_object_fits() {
    // 251-STO-0010: an object of 3 GiB goes into a store on a file through dag::Builder, a chunk at a time, is found
    // whole after a remount and reads back in pieces; neither the writer nor the store holds it. The index is sized
    // for the object's blocks; the peak resident set is printed with it.
    const SIZE: u64 = 3 << 30;
    let path = std::env::var("MIND_STORE_FILE").unwrap_or_else(|_| std::env::temp_dir().join("mind-store-3g.img").to_string_lossy().into_owned());
    // An owner may retain three quarters of the medium (MC-4.11), so the medium is half again the object (a sparse file).
    let sectors = (SIZE + SIZE / 2) / SECTOR as u64;
    // No two chunks alike (splitmix64 of each 8-byte word), as a model's files are, so every block is stored once.
    let piece = |at: u64| -> u8 {
        let mut z = (at / 8).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> (at % 8 * 8)) as u8
    };
    let blocks = SIZE.div_ceil(dag::CHUNK as u64) + SIZE.div_ceil(dag::CHUNK as u64 * 256) + 16;
    let mut room = Room::new((blocks as usize) * 8 / 7 + 64);
    let (root, written) = {
        let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).unwrap();
        file.set_len(sectors * SECTOR as u64).unwrap();
        let mut store = Store::mount(FileMedium { file, sectors }, &SEALER, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0).unwrap();
        let mut builder = Box::new(dag::Builder::new());
        let mut buffer = vec![0u8; 1 << 20];
        let mut at = 0u64;
        while at < SIZE {
            for (i, b) in buffer.iter_mut().enumerate() { *b = piece(at + i as u64); }
            builder.write(&mut store, &buffer).unwrap();
            at += buffer.len() as u64;
        }
        let (root, size) = builder.finish(&mut store).unwrap();
        assert_eq!(size, SIZE);
        store.publish(b"models/three-gib", 0, &root, OWNER).unwrap();
        (root, store.stats())
    };
    let file = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    let mut store = Store::mount(FileMedium { file, sectors }, &SEALER, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0).unwrap();
    assert_eq!(store.resolve(b"models/three-gib").map(|(_, cid)| cid), Ok(root));
    let mut chunk = [0u8; dag::CHUNK];
    let mut out = vec![0u8; 100_000];
    for at in [0, 1 << 20, SIZE / 2 + 12345, SIZE - out.len() as u64] {
        assert_eq!(dag::read_at(&mut store, &root, at, &mut out, &mut chunk), Ok(out.len()));
        assert!(out.iter().enumerate().all(|(i, &b)| b == piece(at + i as u64)), "at {}", at);
    }
    let index_kib = room.index.len() * std::mem::size_of::<Entry>() / 1024;
    println!("3 GiB object: {} blocks, {} sectors of {}; index {} slots, {} KiB; peak resident set {} KiB", written.blocks, written.used, sectors, room.index.len(), index_kib, peak_kib());
    assert!(written.blocks as u64 >= SIZE / dag::CHUNK as u64, "the chunks were not all distinct");
    assert!(peak_kib() < (SIZE >> 10) / 8, "the process held {} KiB", peak_kib());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_partition_holding_only_the_superblock_mounts_and_gets_a_key() {
    // 307-STO-0020, 308-STO-0021: what scripts/make_usb_image.py writes first in the store's partition (store_superblock):
    // the magic, the layout, the sector size, key source 0 (none yet), the SHA-256 of those 16 bytes, zeros where the key
    // and its check go, and the SHA-256 of the 140 bytes before it.
    let mut first = Vec::from(&b"MIND-STO"[..]);
    first.extend_from_slice(&LAYOUT.to_le_bytes());
    first.extend_from_slice(&(SECTOR as u16).to_le_bytes());
    first.extend_from_slice(&[KEY_NONE, 0, 0, 0]);
    first.extend_from_slice(&sha256::digest(&first[..16]));
    first.resize(140, 0);
    first.extend_from_slice(&sha256::digest(&first[..140]));
    first.resize(SECTOR, 0);
    assert_eq!(&superblock(None, None)[..], &first[..]);
    // Read-only, it cannot get its key, and is not mounted.
    let mut medium = Memory::new(256);
    medium.data[..SECTOR].copy_from_slice(&first);
    medium.writable = false;
    assert_eq!(mount(&mut medium, &mut Room::new(64)).err(), Some(Error::ReadOnly));
    medium.writable = true;
    let mut room = Room::new(64);
    let store = mount(&mut medium, &mut room).unwrap();
    let stats = store.stats();
    assert_eq!((stats.blocks, stats.names, stats.used, stats.corrupt, stats.damaged), (0, 0, FIRST, 0, 0));
    assert_eq!(store.made(), Some(true));
    drop(store);
    // The superblock alone was written: it now holds the key, and the next mount makes none.
    assert_eq!((medium.written, medium.writes[0], medium.data[12]), (1, 1, KEY_CLEAR));
    let mut room = Room::new(64);
    assert_eq!(mount(&mut medium, &mut room).unwrap().made(), None);
}

#[test]
fn nothing_of_a_block_a_cid_or_a_name_is_in_the_clear() {
    let mut medium = Memory::new(256);
    let secret: Vec<u8> = b"a sentence nobody should read off the disk ".repeat(20);
    let (raw, root);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        raw = store.put(Codec::Raw, &secret).unwrap();
        root = object(&mut store, 9, 20_000);
        store.publish(b"diary/2026-10-28", 0, &raw, OWNER).unwrap();
        store.pin(&root, OWNER).unwrap();
        let updates = [Update { name: b"diary/today", expected: 0, root: Some(root) }, Update { name: b"diary/2026-10-28", expected: 1, root: None }];
        store.commit(&updates, OWNER).unwrap();
    }
    let medium_has = |needle: &[u8]| medium.data.windows(needle.len()).any(|w| w == needle);
    for needle in [&secret[..16], &raw.to_bytes()[..], &root.to_bytes()[..], &raw.to_bytes()[4..20], b"diary", b"MIND-BLK", b"MIND-REF", b"MIND-PIN", b"MIND-TXN", b"MIND-DEL"] {
        assert!(!medium_has(needle), "{:?} is on the medium in the clear", String::from_utf8_lossy(needle));
    }
    assert!(medium_has(&block(9, 20_000)[..16]) == false);
    // Every record opens, and the store reads them all back.
    assert!(records(&medium).iter().all(|(_, r)| r.is_some()));
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((get(&mut store, &raw).unwrap(), store.resolve(b"diary/today")), (secret, Ok((1, root))));
    assert_eq!(read_object(&mut store, &root), block(9, 20_000));
    assert_eq!((store.stats().corrupt, store.stats().damaged, store.stats().pins), (0, 0, 1));
}

#[test]
fn a_changed_or_moved_record_does_not_open() {
    let mut medium = Memory::new(128);
    let (a, b);
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.put(Codec::Raw, b"first").unwrap();
        b = store.put(Codec::Raw, b"second").unwrap();
    }
    assert_eq!(find(&medium, b"MIND-BLK"), vec![FIRST, FIRST + 1]);
    // One byte of each part of a frame or of the sealed bytes: the record no longer opens.
    for byte in [8, 10, 13, 16, 30, FRAME, FRAME + 100, SECTOR - 1] {
        let mut changed = medium.clone();
        changed.flip(FIRST, byte);
        let at = FIRST as usize * SECTOR;
        assert_eq!(unseal(&changed.volume(), FIRST, &changed.data[at..]), None, "byte {byte}");
        let mut room = Room::new(16);
        let mut store = mount(&mut changed, &mut room).unwrap();
        assert_eq!((get(&mut store, &a), get(&mut store, &b).is_ok()), (Err(Error::NotFound), true), "byte {byte}");
        assert_eq!(store.stats().corrupt + store.stats().damaged as u32, 1, "byte {byte}");
    }
    // A's record copied over b's place, whole and unchanged: it does not open there, and neither block is offered twice.
    let mut moved = medium.clone();
    let at = FIRST as usize * SECTOR;
    moved.data.copy_within(at..at + SECTOR, at + SECTOR);
    let mut room = Room::new(16);
    let mut store = mount(&mut moved, &mut room).unwrap();
    assert_eq!((get(&mut store, &a).unwrap(), get(&mut store, &b)), (b"first".to_vec(), Err(Error::NotFound)));
    assert_eq!(store.stats().corrupt, 1);
}

#[test]
fn a_wrong_key_is_refused_at_mount() {
    let mut medium = Memory::new(64);
    {
        let mut room = Room::new(8);
        let mut store = mount(&mut medium, &mut room).unwrap();
        store.put(Codec::Raw, b"kept").unwrap();
    }
    // Another key in the superblock, its digests made whole: it does not open the check, and nothing is read or written.
    let mut other = medium.clone();
    other.flip(0, 50);
    let check = sha256::digest(&other.data[..140]);
    other.data[140..172].copy_from_slice(&check);
    let before = other.data.clone();
    assert_eq!(mount(&mut other, &mut Room::new(8)).err(), Some(Error::Key));
    assert_eq!(other.data, before);
    // The check changed instead, or a key source this build does not know.
    let mut other = medium.clone();
    other.flip(0, 100);
    let check = sha256::digest(&other.data[..140]);
    other.data[140..172].copy_from_slice(&check);
    assert_eq!(mount(&mut other, &mut Room::new(8)).err(), Some(Error::Key));
    let mut other = medium.clone();
    other.data[12] = 7;
    let check = sha256::digest(&other.data[..16]);
    other.data[16..48].copy_from_slice(&check);
    let check = sha256::digest(&other.data[..140]);
    other.data[140..172].copy_from_slice(&check);
    assert_eq!(mount(&mut other, &mut Room::new(8)).err(), Some(Error::Key));
    // The key changed without its digest: a damaged superblock, left alone.
    let mut other = medium.clone();
    other.flip(0, 50);
    assert_eq!(mount(&mut other, &mut Room::new(8)).err(), Some(Error::Foreign));
}

#[test]
fn without_a_random_source_the_key_is_derived_and_said_so() {
    let mut medium = Memory::new(64);
    let mut room = Room::new(8);
    let mut store = mount_with(&mut medium, &mut room, &NO_RANDOM).unwrap();
    assert_eq!(store.made(), Some(false));
    let a = store.put(Codec::Raw, b"kept").unwrap();
    drop(store);
    let mut room = Room::new(8);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.made(), get(&mut store, &a).unwrap()), (None, b"kept".to_vec()));
}

#[test]
fn hmac_sha256_matches_rfc_4231() {
    // Test cases 1 and 2: a key shorter than the block is padded with zeros, so padding it to 32 bytes changes nothing.
    let mut key = [0u8; 32];
    key[..20].fill(0x0b);
    let hex = |d: [u8; 32]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(hex(hmac_sha256(&key, &[b"Hi ", b"There"])), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    let mut key = [0u8; 32];
    key[..4].copy_from_slice(b"Jefe");
    assert_eq!(hex(hmac_sha256(&key, &[b"what do ya want for nothing?"])), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
}

// The frame's domain of the record at `lba`.
fn frame_domain(medium: &Memory, lba: u64) -> u16 { let at = lba as usize * SECTOR; u16::from_le_bytes([medium.data[at + 10], medium.data[at + 11]]) }

// Every frame on the medium, by its first sector, with its domain.
fn frames(medium: &Memory) -> Vec<(u64, u16)> { records(medium).into_iter().map(|(lba, _)| (lba, frame_domain(medium, lba))).collect() }

#[test]
fn two_domains_open_only_under_their_own_keys() {
    let mut medium = Memory::new(512);
    let data = block(4, 3000);
    let (a, b, cid);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        (a, b) = (store.domain_create(OWNER).unwrap(), store.domain_create(OWNER).unwrap());
        assert!(a != VOLUME && b != VOLUME && a != b);
        // The same bytes in the volume and in each domain are three records; a name in one is not in the others.
        cid = store.put(Codec::Raw, &data).unwrap();
        for (domain, version) in [(a, 1), (b, 1)] {
            store.set_domain(domain).unwrap();
            assert!(!store.has(&cid), "a domain sees no other domain's block");
            assert_eq!(store.put(Codec::Raw, &data), Ok(cid));
            assert_eq!(store.publish(b"x", 0, &cid, OWNER), Ok(version));
        }
        store.set_domain(b).unwrap();
        assert_eq!(store.publish(b"only-b", 0, &cid, OWNER), Ok(1));
        store.set_domain(a).unwrap();
        assert_eq!(store.resolve(b"only-b"), Err(Error::NotFound));
        store.set_domain(VOLUME).unwrap();
        assert_eq!(store.resolve(b"x"), Err(Error::NotFound));
        assert_eq!(store.stats().blocks, 3);
    }
    // Each domain's records are framed as its own, and none of them opens under the volume key.
    let domains: Vec<u16> = frames(&medium).iter().map(|f| f.1).collect();
    assert_eq!((domains.iter().filter(|&&d| d == a).count(), domains.iter().filter(|&&d| d == b).count()), (2, 3));
    assert!(records(&medium).iter().all(|(lba, r)| r.is_some() == [VOLUME, 0xFFFF].contains(&frame_domain(&medium, *lba))));
    // A remount opens every one of them under its own key.
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.stats().blocks, store.stats().names, store.stats().corrupt), (3, 3, 0));
    assert_eq!(store.domains().map(|d| (d.id, d.owner, d.forgotten)).collect::<Vec<_>>(), vec![(a, OWNER, false), (b, OWNER, false)]);
    for domain in [VOLUME, a, b] {
        store.set_domain(domain).unwrap();
        assert_eq!(get(&mut store, &cid).unwrap(), data);
    }
    assert_eq!(store.resolve(b"only-b"), Ok((1, cid)));
}

#[test]
fn a_domains_limit_bounds_what_it_retains() {
    // 312-STO-0046: a domain made with a limit of 8 KiB retains at most that through its names and pins, each root
    // counted once; the volume and another domain of the same owner are not bound by it; 0 sets none; the limit is
    // found again after a remount.
    let mut medium = Memory::new(512);
    let (small, free, first, second, third);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        small = store.domain_create_limited(OWNER, 8).unwrap();
        free = store.domain_create_limited(OWNER, 0).unwrap();
        assert_eq!(store.domain_usage(small, OWNER).map(|u| (u.retained, u.quota, u.names, u.pins)), Ok((0, 8 * 1024, 0, 0)));
        assert_eq!(store.domain_usage(free, OWNER).map(|u| u.quota), Ok(0));
        assert_eq!(store.domain_usage(small, OWNER + 1).map(|u| u.quota), Err(Error::Rights));
        assert_eq!(store.domain_usage(VOLUME, OWNER).map(|u| u.quota), Err(Error::NotFound));
        store.set_domain(small).unwrap();
        (first, second, third) = (store.put(Codec::Raw, &block(5, 5000)).unwrap(), store.put(Codec::Raw, &block(6, 4000)).unwrap(),
                                  store.put(Codec::Raw, &block(7, 3000)).unwrap());
        assert_eq!(store.publish(b"a", 0, &first, OWNER), Ok(1));
        // The same root under a second name, and pinned, counts once.
        assert_eq!(store.publish(b"b", 0, &first, OWNER), Ok(1));
        assert!(store.pin(&first, OWNER).is_ok());
        // 5000 and 4000 pass 8192 bytes: a publish, a pin and a commit of the second are each refused, nothing changed.
        assert_eq!(store.publish(b"c", 0, &second, OWNER), Err(Error::Quota));
        assert_eq!(store.pin(&second, OWNER), Err(Error::Quota));
        assert_eq!(store.commit(&[Update { name: b"c", expected: 0, root: Some(second) }], OWNER), Err(Error::Quota));
        assert_eq!(store.resolve(b"c"), Err(Error::NotFound));
        // 5000 and 3000 fit.
        assert_eq!(store.publish(b"d", 0, &third, OWNER), Ok(1));
        assert_eq!(store.domain_usage(small, OWNER).map(|u| (u.retained, u.names, u.pins)), Ok((8000, 3, 1)));
        // The volume and the other domain are not bound by it, and their roots are not counted in it.
        for domain in [VOLUME, free] {
            store.set_domain(domain).unwrap();
            assert_eq!(store.put(Codec::Raw, &block(6, 4000)), Ok(second));
            assert_eq!(store.publish(b"c", 0, &second, OWNER), Ok(1));
        }
        assert_eq!(store.domain_usage(small, OWNER).map(|u| u.retained), Ok(8000));
    }
    // Found again after a remount, and still refusing.
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.domains().map(|d| (d.id, d.limit)).collect::<Vec<_>>(), vec![(small, 8 * 1024), (free, 0)]);
    assert_eq!(store.domain_usage(small, OWNER).map(|u| (u.retained, u.names, u.pins)), Ok((8000, 3, 1)));
    store.set_domain(small).unwrap();
    assert_eq!(store.put(Codec::Raw, &block(6, 4000)), Ok(second));
    assert_eq!(store.publish(b"c", 0, &second, OWNER), Err(Error::Quota));
    // Its key record holds the limit, and a forget leaves a tombstone with none.
    store.set_domain(VOLUME).unwrap();
    assert_eq!(store.domain_forget(small, OWNER), Ok(()));
    assert_eq!(store.domain_usage(small, OWNER).map(|u| u.quota), Err(Error::NotFound));
}

#[test]
fn a_forgotten_domain_is_refused_then_collected() {
    let mut medium = Memory::new(512);
    let (a, b, kept);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        (a, b) = (store.domain_create(OWNER).unwrap(), store.domain_create(OWNER).unwrap());
        store.set_domain(a).unwrap();
        let root = object(&mut store, 5, 40_000);
        store.publish(b"diary", 0, &root, OWNER).unwrap();
        store.pin(&root, OWNER).unwrap();
        store.set_domain(b).unwrap();
        kept = object(&mut store, 6, 20_000);
        store.publish(b"diary", 0, &kept, OWNER).unwrap();
        assert_eq!(store.domain_forget(a, OWNER + 1), Err(Error::Rights));
        let before = store.stats();
        store.domain_forget(a, OWNER).unwrap();
        // Gone at once: its names, pins and blocks, and any call in it.
        assert_eq!(store.set_domain(a), Err(Error::NotFound));
        assert_eq!(store.domain_forget(a, OWNER), Err(Error::NotFound));
        assert!(store.stats().blocks < before.blocks && store.stats().names == before.names - 1 && store.stats().pins == 0);
        assert_eq!(store.resolve(b"diary").map(|(_, r)| r), Ok(kept));
        assert_eq!(store.domains().map(|d| (d.id, d.forgotten)).collect::<Vec<_>>(), vec![(a, true), (b, false)]);
    }
    // On the medium its key record is gone; its tombstone and its records stay until a collection.
    let keys: Vec<u64> = frames(&medium).iter().filter(|f| f.1 == 0xFFFF).map(|f| f.0).collect();
    let opened: Vec<Vec<u8>> = keys.iter().map(|&lba| records(&medium).into_iter().find(|r| r.0 == lba).unwrap().1.unwrap()).collect();
    assert_eq!(opened.iter().filter(|r| r[10..12] == a.to_le_bytes()).map(|r| u16::from_le_bytes([r[12], r[13]])).collect::<Vec<_>>(), vec![2], "the tombstone alone");
    let a_records = frames(&medium).iter().filter(|f| f.1 == a).count();
    assert!(a_records > 3);
    let mut room = Room::new(64).at(LEASE_NS);
    {
        let mut store = mount(&mut medium, &mut room).unwrap();
        let forgotten = store.domains().find(|d| d.id == a).copied().unwrap();
        assert!(forgotten.forgotten && forgotten.records as usize == a_records);
        assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0), "a forgotten domain's records are neither corrupt nor damaged");
        assert_eq!(store.set_domain(a), Err(Error::NotFound));
        // The next collection frees them and the tombstone; the other domain is whole.
        let collected = store.collect().unwrap();
        assert!(collected.blocks as usize >= a_records);
        assert_eq!(store.domains().map(|d| d.id).collect::<Vec<_>>(), vec![b]);
        store.set_domain(b).unwrap();
        assert_eq!(read_object(&mut store, &kept), block(6, 20_000));
    }
    assert!(frames(&medium).iter().all(|f| f.1 != a), "nothing of the forgotten domain is left");
    let mut room = Room::new(64).at(LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.stats().corrupt, store.stats().damaged, store.domains().count()), (0, 0, 1));
    store.set_domain(b).unwrap();
    assert_eq!(store.resolve(b"diary").map(|(_, r)| r), Ok(kept));
}

#[test]
fn a_forget_stopped_before_its_key_record_was_erased_is_finished_by_the_next_mount() {
    let mut medium = Memory::new(256);
    let (a, end);
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.domain_create(OWNER).unwrap();
        store.set_domain(a).unwrap();
        store.put(Codec::Raw, b"in a").unwrap();
        end = store.stats().used;
    }
    // A tombstone written, and the stop before the key record was erased.
    let mut tomb = vec![0u8; 84];
    tomb[..8].copy_from_slice(b"MIND-KEY");
    tomb[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    tomb[10..12].copy_from_slice(&a.to_le_bytes());
    tomb[12..14].copy_from_slice(&2u16.to_le_bytes());
    tomb[14..16].copy_from_slice(&OWNER.to_le_bytes());
    let check = sha256::digest(&tomb[..52]);
    tomb[52..].copy_from_slice(&check);
    plant_in(&mut medium, end, &tomb, 0xFFFF);
    let mut room = Room::new(16);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.domains().map(|d| (d.id, d.forgotten)).collect::<Vec<_>>(), vec![(a, true)]);
    drop(store);
    let live = records(&medium).into_iter().filter_map(|(_, r)| r).filter(|r| r.starts_with(b"MIND-KEY") && r[12..14] == 1u16.to_le_bytes()).count();
    assert_eq!(live, 0, "the mount erased the key record");
}

#[test]
fn a_domain_needs_a_random_key_and_an_owner() {
    let mut medium = Memory::new(128);
    {
        let mut room = Room::new(8);
        let mut store = mount_with(&mut medium, &mut room, &NO_RANDOM).unwrap();
        assert_eq!(store.domain_create(OWNER), Err(Error::NoRandom));
        assert_eq!(store.domains().count(), 0);
    }
    let mut room = Room::new(8);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let a = store.domain_create(OWNER).unwrap();
    assert_eq!(store.set_domain(a + 1), Err(Error::NotFound));
    assert_eq!(store.set_domain(0xFFFF), Err(Error::NotFound), "the key records' own frame domain is no domain");
    assert_eq!(store.domain_forget(a, OWNER + 1), Err(Error::Rights));
    drop(store);
    medium.writable = false;
    let mut room = Room::new(8);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!((store.domain_create(OWNER), store.domain_forget(a, OWNER)), (Err(Error::ReadOnly), Err(Error::ReadOnly)));
}

#[test]
fn a_damaged_key_record_keeps_its_domains_records() {
    let mut medium = Memory::new(256);
    let a;
    {
        let mut room = Room::new(16);
        let mut store = mount(&mut medium, &mut room).unwrap();
        a = store.domain_create(OWNER).unwrap();
        store.set_domain(a).unwrap();
        let cid = store.put(Codec::Raw, &block(2, 1000)).unwrap();
        store.publish(b"kept", 0, &cid, OWNER).unwrap();
    }
    let key = frames(&medium).iter().find(|f| f.1 == 0xFFFF).unwrap().0;
    medium.flip(key, 200);
    let records_of_a = frames(&medium).iter().filter(|f| f.1 == a).count();
    let mut room = Room::new(16).at(2 * LEASE_NS);
    let mut store = mount(&mut medium, &mut room).unwrap();
    // Without its key the domain is unknown: its records are counted corrupt, and no collection frees them, as the
    // key record may only be damaged.
    assert_eq!(store.stats().corrupt as usize, 1 + records_of_a);
    assert_eq!(store.set_domain(a), Err(Error::NotFound));
    store.collect().unwrap();
    drop(store);
    assert_eq!(frames(&medium).iter().filter(|f| f.1 == a).count(), records_of_a);
}


#[test]
fn a_domains_records_before_its_key_record_are_found() {
    // Volume blocks fill the first sectors and go at a collection; the domain's key record comes after them, and its
    // blocks then go into the room before it. 10 wait for the key record at a mount; 70 are more than wait, so the
    // mount scans once more.
    for count in [10usize, 70] {
        let mut medium = Memory::new(512);
        let (a, cids, end);
        {
            let mut room = Room::new(256);
            let mut store = mount(&mut medium, &mut room).unwrap();
            for i in 0..count { store.put(Codec::Raw, &(i as u32).to_le_bytes()).unwrap(); }
            a = store.domain_create(OWNER).unwrap();
            store.set_time(LEASE_NS);
            store.collect().unwrap();
            store.set_domain(a).unwrap();
            cids = (0..count).map(|i| store.put(Codec::Raw, &(1000 + i as u32).to_le_bytes()).unwrap()).collect::<Vec<_>>();
            store.publish(b"last", 0, &cids[count - 1], OWNER).unwrap();
            end = store.stats().used;
        }
        let key = frames(&medium).iter().find(|f| f.1 == 0xFFFF).unwrap().0;
        assert!(frames(&medium).iter().filter(|f| f.1 == a && f.0 < key).count() >= count, "{count}: the domain's blocks lie before its key record");
        // A recovery record's frame after them (308-STO-0028): a second scan counts it once, not twice.
        plant_in(&mut medium, end, &[0; 80], 0xFFFE);
        let mut room = Room::new(256);
        let mut store = mount(&mut medium, &mut room).unwrap();
        assert_eq!((store.stats().blocks as usize, store.stats().corrupt, store.recovery()), (count, 0, 1), "{count}");
        store.set_domain(a).unwrap();
        assert!(cids.iter().all(|c| store.has(c)), "{count}");
        assert_eq!(store.resolve(b"last"), Ok((1, cids[count - 1])));
    }
}

// What a scrub of `store`'s medium finds in steps of `budget` sectors: its report, the records it reported (sector and
// block) and the calls it took.
fn scrub_all(store: &mut Store<&mut Memory>, budget: u64) -> (Scrubbed, Vec<(u64, Option<Cid>)>, usize) {
    let (mut found, mut calls) = (Vec::new(), 0);
    loop {
        calls += 1;
        if let Some(report) = store.scrub(budget, &mut |lba, cid| found.push((lba, cid))).unwrap() { return (report, found, calls); }
    }
}

// The domains' key records on `medium`: the sector of each and the domain its record names.
fn key_records(medium: &Memory) -> Vec<(u64, u16)> {
    records(medium).into_iter().filter(|(lba, r)| frame_domain(medium, *lba) == 0xFFFF && r.is_some()).map(|(lba, r)| (lba, u16::from_le_bytes([r.as_ref().unwrap()[10], r.as_ref().unwrap()[11]]))).collect()
}

#[test]
fn a_scrub_finds_damage_after_mounting_and_writes_nothing() {
    let mut medium = Memory::new(512);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let cids: Vec<Cid> = (0..4).map(|i| store.put(Codec::Raw, &block(i, 1500)).unwrap()).collect();
    store.publish(b"kept", 0, &cids[3], OWNER).unwrap();
    let a = store.domain_create(OWNER).unwrap();
    store.set_domain(a).unwrap();
    store.put(Codec::Raw, &block(9, 700)).unwrap();
    store.set_domain(VOLUME).unwrap();
    let all = records(store.device()).len() as u32;
    assert_eq!(scrub_all(&mut store, u64::MAX), (Scrubbed { records: all, corrupt: 0, damaged: 0 }, vec![], 1));
    // After mounting: a byte of the second block's data, of the name record and of the key record changes, and a
    // sector after the log is no longer blank.
    let (name, key) = (find(store.device(), b"MIND-REF")[0], key_records(store.device())[0].0);
    let (second, used) = (FIRST + record_sectors(1500) as u64, store.stats().used);
    let m = store.device();
    m.flip(second + 1, 100);
    m.flip(name, 100);
    m.flip(key, 100);
    m.data[(used as usize + 3) * SECTOR] = 0xAB;
    let (writes, flushes) = (m.writes.clone(), m.flushes);
    let (report, mut found, _) = scrub_all(&mut store, u64::MAX);
    assert_eq!(report, Scrubbed { records: all, corrupt: 3, damaged: 1 });
    found.sort();
    let mut expected = vec![(second, Some(cids[1])), (name, None), (key, None)];
    expected.sort();
    assert_eq!(found, expected, "each reported with its sector, a block with its CID");
    // In steps of a sector it takes many calls, and finds the same.
    let (stepped, mut again, calls) = scrub_all(&mut store, 1);
    again.sort();
    assert_eq!((stepped, again), (report, expected));
    assert!(calls > 10);
    let m = store.device();
    assert_eq!((&m.writes, m.flushes), (&writes, flushes), "a scrub writes nothing");
}

#[test]
fn a_scrub_counts_a_domains_records_as_a_mount_does() {
    let mut medium = Memory::new(512);
    let (a, b);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        (a, b) = (store.domain_create(OWNER).unwrap(), store.domain_create(OWNER).unwrap());
        for d in [a, b] { store.set_domain(d).unwrap(); object(&mut store, d as usize, 20_000); }
        store.domain_forget(a, OWNER).unwrap();
        // A forgotten domain's records no longer open, and are not corrupt: the next collection frees them.
        let all = records(store.device()).len() as u32;
        assert!(frames(store.device()).iter().filter(|f| f.1 == a).count() > 1);
        assert_eq!(scrub_all(&mut store, 64).0, Scrubbed { records: all, corrupt: 0, damaged: 0 });
    }
    // Without b's key record its domain is unknown: a mount and a scrub count its records corrupt, and the key record.
    let key = key_records(&medium).into_iter().find(|k| k.1 == b).unwrap().0;
    medium.flip(key, 200);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let corrupt = store.stats().corrupt;
    assert_eq!(corrupt as usize, 1 + frames(store.device()).iter().filter(|f| f.1 == b).count());
    assert_eq!(scrub_all(&mut store, u64::MAX).0.corrupt, corrupt);
}

#[test]
fn a_record_written_around_the_scrub_is_not_read_as_damaged() {
    let mut medium = Memory::new(256);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    // The first step reads a window of blank sectors and stops after it, inside the run the next puts go into.
    assert_eq!(store.scrub(1, &mut |_, _| panic!("nothing is corrupt")).unwrap(), None);
    assert!(store.scrubbing());
    for i in 0..6 { store.put(Codec::Raw, &block(i, 3000)).unwrap(); }
    // One record covers the scrub's place: the scrub goes on after it, reading none of it as damaged.
    let (report, found, _) = scrub_all(&mut store, u64::MAX);
    assert_eq!((report.corrupt, report.damaged, found), (0, 0, vec![]));
    assert!(report.records < 6);
    assert!(!store.scrubbing());
    // A pass dropped in the middle: the next starts at the first record.
    assert_eq!(store.scrub(1, &mut |_, _| panic!("nothing is corrupt")).unwrap(), None);
    store.restart_scrub();
    assert_eq!(scrub_all(&mut store, u64::MAX).0, Scrubbed { records: 6, corrupt: 0, damaged: 0 });
}

// A keeper of volume keys in memory, as `keystore` keeps the store's secrets on the platform (308-STO-0022); one that
// refuses keeps nothing.
#[derive(Default)]
struct Vault { keys: HashMap<[u8; 8], [u8; 32]>, refuse: bool }
impl Keeper for Vault {
    fn put(&mut self, id: &[u8; 8], key: &[u8; 32]) -> bool { if !self.refuse { self.keys.insert(*id, *key); } !self.refuse }
    fn get(&mut self, id: &[u8; 8]) -> Option<[u8; 32]> { self.keys.get(id).copied() }
    fn forget(&mut self, id: &[u8; 8]) -> bool { self.keys.remove(id).is_some() }
}

fn mount_kept<'a>(medium: &'a mut Memory, room: &'a mut Room, crypto: &'a dyn Crypto, vault: Option<&'a mut Vault>) -> Result<Store<'a, &'a mut Memory>, Error> {
    Store::mount(medium, crypto, vault.map(|v| v as &mut dyn Keeper), &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, room.now)
}

#[test]
fn a_kept_volume_key_is_nowhere_on_the_medium() {
    let mut medium = Memory::new(256);
    let mut vault = Vault::default();
    let cid;
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
        assert_eq!((store.made(), store.key_source()), (Some(true), KEY_KEPT));
        cid = store.put(Codec::Raw, &block(3, 2000)).unwrap();
        store.publish(b"kept", 0, &cid, OWNER).unwrap();
    }
    // The superblock holds the id it is kept under and the check; the key is in no sector.
    let (&id, &key) = vault.keys.iter().next().unwrap();
    assert_eq!((medium.data[12], kept_id(&medium.data[..SECTOR])), (KEY_KEPT, Some(id)));
    assert!(medium.data.windows(32).all(|w| w != key), "the key is not on the medium");
    // With its keeper the store mounts and finds what it holds; the key is not made again.
    let mut room = Room::new(64);
    let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
    assert_eq!((store.made(), store.key_source()), (None, KEY_KEPT));
    assert_eq!(get(&mut store, &cid).unwrap(), block(3, 2000));
    assert_eq!(store.resolve(b"kept"), Ok((1, cid)));
}

#[test]
fn a_medium_whose_keeper_has_not_its_key_is_not_mounted() {
    let mut medium = Memory::new(256);
    let mut vault = Vault::default();
    drop(mount_kept(&mut medium, &mut Room::new(64), &SEALER, Some(&mut vault)).unwrap());
    let before = (medium.data.clone(), medium.written);
    // No keeper to ask, or another machine's that keeps nothing under its id: `kept`; another key under the id: `key`.
    let id = *vault.keys.keys().next().unwrap();
    assert_eq!(mount_kept(&mut medium, &mut Room::new(64), &SEALER, None).err(), Some(Error::Kept(id)));
    assert_eq!(mount_kept(&mut medium, &mut Room::new(64), &SEALER, Some(&mut Vault::default())).err(), Some(Error::Kept(id)));
    let mut other = Vault::default();
    other.keys.insert(id, [7; 32]);
    assert_eq!(mount_kept(&mut medium, &mut Room::new(64), &SEALER, Some(&mut other)).err(), Some(Error::Key));
    assert_eq!((medium.data.clone(), medium.written), before, "nothing is written");
}

#[test]
fn only_a_random_key_is_kept_and_only_by_a_keeper_that_keeps_it() {
    // Without a random source the key is derived from the medium and the time: it stays in the superblock, in the clear,
    // as one kept elsewhere could be found again without its keeper.
    let mut medium = Memory::new(256);
    let mut vault = Vault::default();
    let mut room = Room::new(64);
    let store = mount_kept(&mut medium, &mut room, &NO_RANDOM, Some(&mut vault)).unwrap();
    assert_eq!((store.made(), store.key_source()), (Some(false), KEY_CLEAR));
    drop(store);
    assert!(vault.keys.is_empty());
    // A keeper that refuses: the key goes in the clear, and the medium mounts without the keeper.
    let mut medium = Memory::new(256);
    let mut refusing = Vault { refuse: true, ..Vault::default() };
    assert_eq!(mount_kept(&mut medium, &mut Room::new(64), &SEALER, Some(&mut refusing)).unwrap().key_source(), KEY_CLEAR);
    assert_eq!(medium.data[12], KEY_CLEAR);
    assert_eq!(mount_kept(&mut medium, &mut Room::new(64), &SEALER, None).unwrap().key_source(), KEY_CLEAR);
}

#[test]
fn a_kept_superblock_with_bytes_where_the_key_would_be_is_refused() {
    let mut medium = Memory::new(256);
    let mut vault = Vault::default();
    drop(mount_kept(&mut medium, &mut Room::new(64), &SEALER, Some(&mut vault)).unwrap());
    // A byte after the id, its digests made whole again: not a superblock this build writes.
    medium.data[60] = 1;
    let digest = sha256::digest(&medium.data[..140]);
    medium.data[140..172].copy_from_slice(&digest);
    assert_eq!(mount_kept(&mut medium, &mut Room::new(64), &SEALER, Some(&mut vault)).err(), Some(Error::Key));
}

// The stand-in cipher, which remembers the random bytes it gave last: the recovery key a cut `recovery_new` made.
#[derive(Default)]
struct Witness { last: RefCell<Vec<u8>> }
impl Witness { fn key(&self) -> [u8; 16] { self.last.borrow()[..].try_into().unwrap() } }
impl Crypto for Witness {
    fn seal(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16] { SEALER.seal(key, nonce, aad, data) }
    fn open(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8], t: &[u8; 16]) -> bool { SEALER.open(key, nonce, aad, data, t) }
    fn random(&self, out: &mut [u8]) -> bool { let given = SEALER.random(out); *self.last.borrow_mut() = out.to_vec(); given }
}

// A store disk whose volume key a keeper keeps, with an object named `kept`: the keeper and the object's root. The
// medium is told the key, so that it knows a free marker.
fn kept_store(medium: &mut Memory) -> (Vault, Cid) {
    let mut vault = Vault::default();
    let mut room = Room::new(64);
    let mut store = mount_kept(medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
    let root = object(&mut store, 8, 20_000);
    store.publish(b"kept", 0, &root, OWNER).unwrap();
    drop(store);
    medium.kept = Some(*vault.keys.values().next().unwrap());
    (vault, root)
}

// A recovery key made on the store whose key `vault` keeps.
fn recovery_new(medium: &mut Memory, vault: &mut Vault) -> Result<[u8; 16], Error> {
    let mut room = Room::new(64);
    mount_kept(medium, &mut room, &SEALER, Some(vault))?.recovery_new()
}

// The owner typing `key` back on the store whose key `vault` keeps.
fn recovery_keep(medium: &mut Memory, vault: &mut Vault, key: &[u8; 16]) -> Result<usize, Error> {
    let mut room = Room::new(64);
    mount_kept(medium, &mut room, &SEALER, Some(vault))?.recovery_keep(key)
}

// `recover` on `medium` with `key`, into `vault`.
fn recover_into(medium: &mut Memory, vault: &mut Vault, key: &[u8; 16]) -> Result<(), Error> {
    recover(&mut &mut *medium, &SEALER, vault, key, &mut Box::new([0u8; BUFFER]))
}

// Mounts `medium` with `vault` and checks it whole: nothing corrupt or damaged, the object read back under its name.
// Returns its recovery records.
fn mounts_whole(medium: &mut Memory, vault: &mut Vault, root: &Cid) -> usize {
    let mut room = Room::new(64);
    let mut store = mount_kept(medium, &mut room, &SEALER, Some(vault)).unwrap();
    assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0));
    assert_eq!(store.resolve(b"kept"), Ok((1, *root)));
    assert_eq!(read_object(&mut store, root), block(8, 20_000));
    store.recovery()
}

// The recovery records' frames on `medium`.
fn recovery_frames(medium: &Memory) -> usize { frames(medium).iter().filter(|f| f.1 == 0xFFFE).count() }

#[test]
fn a_recovery_key_opens_a_medium_whose_keeper_lacks_its_key() {
    let mut medium = Memory::new(256);
    let (mut vault, root) = kept_store(&mut medium);
    let recovery = recovery_new(&mut medium, &mut vault).unwrap();
    let (&id, &volume) = vault.keys.iter().next().unwrap();
    // Another machine's keeper has nothing under the id: not mounted.
    let mut other = Vault::default();
    assert_eq!(mount_kept(&mut medium, &mut Room::new(64), &SEALER, Some(&mut other)).err(), Some(Error::Kept(id)));
    // The recovery key gives that keeper the volume key, writing nothing; the medium then mounts as its own.
    let before = (medium.data.clone(), medium.written, medium.flushes);
    assert_eq!(recover_into(&mut medium, &mut other, &recovery), Ok(()));
    assert_eq!((medium.data.clone(), medium.written, medium.flushes), before, "recovering writes nothing");
    assert_eq!(other.keys, HashMap::from([(id, volume)]));
    assert_eq!(mounts_whole(&mut medium, &mut other, &root), 1);
    // The record as docs/storage describes it: the volume key sealed, in frame domain 0xFFFE, under the keys of
    // HKDF-SHA-256 of the recovery key with the kept id as salt.
    let hex = |d: [u8; 32]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let (salt, info): (Vec<u8>, Vec<u8>) = ((0..13).collect(), (0xf0..0xfa).collect());
    assert_eq!(hex(hkdf(&salt, &[0x0b; 22], &info)), "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf", "RFC 5869, test case 1");
    let at = frames(&medium).into_iter().find(|f| f.1 == 0xFFFE).unwrap().0;
    let record = unseal(&hkdf(&id, &recovery, b"MIND-STO recovery"), at, &medium.data[at as usize * SECTOR..]).unwrap();
    assert_eq!((&record[..8], &record[8..10], &record[10..16], &record[16..48]), (&b"MIND-RCV"[..], &LAYOUT.to_le_bytes()[..], &[0u8; 6][..], &volume[..]));
    assert_eq!(record[48..80], sha256::digest(&record[..48]));
    assert!(record[80..].iter().all(|&b| b == 0));
}

#[test]
fn a_wrong_recovery_key_opens_nothing_and_writes_nothing() {
    let mut medium = Memory::new(256);
    let (mut vault, _) = kept_store(&mut medium);
    let recovery = recovery_new(&mut medium, &mut vault).unwrap();
    let id = kept_id(&medium.data[..SECTOR]).unwrap();
    let before = (medium.data.clone(), medium.written, medium.flushes);
    let mut other = Vault::default();
    let mut wrong = recovery;
    wrong[15] ^= 1;
    assert_eq!(recover_into(&mut medium, &mut other, &wrong), Err(Error::Key));
    // A record that opens under the key but holds another volume key, which does not open the superblock's check.
    let mut forged = medium.clone();
    let mut record = [0u8; 80];
    record[..8].copy_from_slice(b"MIND-RCV");
    record[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    record[16..48].fill(9);
    let digest = sha256::digest(&record[..48]);
    record[48..].copy_from_slice(&digest);
    plant_under(&mut forged, 255, &record, 0xFFFE, &hkdf(&id, &wrong, b"MIND-STO recovery"));
    assert_eq!(recover_into(&mut forged, &mut other, &wrong), Err(Error::Key));
    // A keeper that does not keep it: `kept`, and nothing kept.
    let mut refusing = Vault { refuse: true, ..Vault::default() };
    assert_eq!(recover_into(&mut medium, &mut refusing, &recovery), Err(Error::Kept(id)));
    assert!(other.keys.is_empty() && refusing.keys.is_empty(), "nothing is kept");
    assert_eq!((medium.data.clone(), medium.written, medium.flushes), before, "nothing is written");
    // A medium whose key is in the clear has nothing to recover, and a blank one is no store.
    let mut clear = Memory::new(64);
    drop(mount(&mut clear, &mut Room::new(8)).unwrap());
    assert_eq!(recover_into(&mut clear, &mut other, &recovery), Err(Error::Invalid));
    assert_eq!(recover_into(&mut Memory::new(64), &mut other, &recovery), Err(Error::Foreign));
}

#[test]
fn a_recovery_key_is_written_down_in_groups_and_typed_back_with_a_check() {
    use rights::{recovery_parse, recovery_text, Typo};
    // Worked out from Crockford's alphabet and SHA-256, not from the code: 16 zero bytes, and the bytes 0 to 15.
    assert_eq!(&recovery_text(&[0; 16]), b"0000-0000-0000-0000-0000-0000-00VM-E27Z");
    let counting: [u8; 16] = std::array::from_fn(|i| i as u8);
    let text = recovery_text(&counting);
    assert_eq!(&text, b"000G-40R4-0M30-E209-185G-R38E-1YZ4-BJS6");
    for seed in 0..256u64 {
        let key: [u8; 16] = sha256::digest(&seed.to_le_bytes())[..16].try_into().unwrap();
        assert_eq!(recovery_parse(&recovery_text(&key)), Ok(key));
    }
    // Lower case, spaces for the dashes or none at all, and I, L and O for 1, 1 and 0.
    assert!(text.contains(&b'0') && text.contains(&b'1'));
    let typed = |f: fn(u8) -> Option<u8>| text.iter().filter_map(|&c| f(c)).collect::<Vec<u8>>();
    for variant in [
        typed(|c| Some(if c == b'-' { b' ' } else { c.to_ascii_lowercase() })),
        typed(|c| match c { b'-' => None, b'0' => Some(b'O'), b'1' => Some(b'I'), c => Some(c) }),
        typed(|c| Some(match c { b'0' => b'o', b'1' => b'l', c => c })),
    ] {
        assert_eq!(recovery_parse(&variant), Ok(counting), "{}", String::from_utf8_lossy(&variant));
    }
    // Each character changed to each other one is a typo the check finds, never a key tried and found wrong.
    for at in (0..text.len()).filter(|&i| text[i] != b'-') {
        for &c in b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".iter().filter(|&&c| c != text[at]) {
            let mut changed = text;
            changed[at] = c;
            assert_eq!(recovery_parse(&changed), Err(Typo::Check), "{}", String::from_utf8_lossy(&changed));
        }
    }
    // A character left out or one too many; a U, which no key has, or anything else.
    assert_eq!(recovery_parse(&text[..38]), Err(Typo::Length));
    assert_eq!(recovery_parse(&[&text[..], b"0"].concat()), Err(Typo::Length));
    assert_eq!(recovery_parse(b""), Err(Typo::Length));
    for bad in [b'U', b'u', b'*', b'\t'] {
        let mut changed = text;
        changed[0] = bad;
        assert_eq!(recovery_parse(&changed), Err(Typo::Character), "{}", bad as char);
    }
}

#[test]
fn a_new_recovery_key_replaces_the_old_once_it_is_typed_back() {
    let mut medium = Memory::new(256);
    let (mut vault, root) = kept_store(&mut medium);
    let first = recovery_new(&mut medium, &mut vault).unwrap();
    let second = {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
        assert_eq!(store.recovery(), 1);
        let second = store.recovery_new().unwrap();
        assert_eq!(store.recovery(), 2);
        second
    };
    assert_ne!(first, second);
    // Until the owner types the new key back, both open the medium.
    assert_eq!(recovery_frames(&medium), 2);
    for key in [&first, &second] { assert_eq!(recover_into(&mut medium, &mut Vault::default(), key), Ok(())); }
    // A key typed back wrong opens none of them: `key`, and nothing is erased.
    let mut wrong = second;
    wrong[0] ^= 1;
    let before = (medium.data.clone(), medium.written, medium.flushes);
    assert_eq!(recovery_keep(&mut medium, &mut vault, &wrong), Err(Error::Key));
    assert_eq!((medium.data.clone(), medium.written, medium.flushes), before, "nothing is erased");
    // Typed back right: the older record is erased, and only the new key opens the medium, also after a remount.
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
        assert_eq!((store.recovery_keep(&second), store.recovery()), (Ok(1), 1));
        assert_eq!((store.recovery_keep(&second), store.recovery_keep(&first)), (Ok(0), Err(Error::Key)));
    }
    assert_eq!(recovery_frames(&medium), 1);
    assert_eq!(recover_into(&mut medium, &mut Vault::default(), &first), Err(Error::Key), "the first key opens nothing");
    let mut other = Vault::default();
    assert_eq!(recover_into(&mut medium, &mut other, &second), Ok(()));
    assert_eq!(mounts_whole(&mut medium, &mut other, &root), 1);
}

#[test]
fn a_rotation_cut_anywhere_leaves_the_owner_a_key_that_opens_the_medium() {
    let mut medium = Memory::new(256);
    let (mut vault, root) = kept_store(&mut medium);
    let old = recovery_new(&mut medium, &mut vault).unwrap();
    let opens = |medium: &mut Memory, key: &[u8; 16]| recover_into(medium, &mut Vault::default(), key).is_ok();
    let mut outcomes = Vec::new();
    // A new key, shown, then typed back; the device stops after n of their writes and flushes, for each n until a
    // rotation that ends before it.
    for n in 0.. {
        let mut cut = medium.clone();
        let witness = Witness::default();
        let (shown, finished) = {
            let mut room = Room::new(64);
            let mut store = mount_kept(&mut cut, &mut room, &witness, Some(&mut vault)).unwrap();
            let device = store.device();
            (device.ops, device.stop_after) = (0, Some(n));
            let shown = store.recovery_new().ok();
            let kept = shown.map(|key| store.recovery_keep(&key));
            let reached = store.device().ops > n;
            assert_eq!(kept.is_some_and(|k| k.is_ok()), !reached, "{n}");
            (shown.is_some(), !reached)
        };
        cut.stop_after = None;
        let both = (opens(&mut cut, &old), opens(&mut cut, &witness.key()));
        // The owner holds the old key, and the new one once it was shown.
        assert!(both.0 || (shown && both.1), "a cut after {n} writes and flushes: no key the owner holds opens the medium");
        outcomes.push(both);
        // With its own keeper it mounts whole, and a rotation then leaves one record.
        assert!((1..=2).contains(&mounts_whole(&mut cut, &mut vault, &root)), "{n}");
        let key = recovery_new(&mut cut, &mut vault).unwrap();
        recovery_keep(&mut cut, &mut vault, &key).unwrap();
        assert_eq!(recovery_frames(&cut), 1, "{n}");
        if finished { break; }
    }
    // The old key alone while the new record is not written, both until the old one is erased, then the new one alone.
    assert_eq!(outcomes.last(), Some(&(false, true)));
    for outcome in [(true, false), (true, true), (false, true)] { assert!(outcomes.contains(&outcome), "{outcomes:?}"); }
}

#[test]
fn a_recovery_record_is_sealed_kept_by_a_collection_and_not_reported_by_a_scrub() {
    let mut medium = Memory::new(256);
    let (mut vault, root) = kept_store(&mut medium);
    // A block no name retains, which the collection below frees.
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
        store.put(Codec::Raw, &block(9, 3000)).unwrap();
    }
    let recovery = recovery_new(&mut medium, &mut vault).unwrap();
    let volume = medium.kept.unwrap();
    assert!(medium.data.windows(16).all(|w| w != recovery), "the recovery key is not on the medium");
    assert!(medium.data.windows(32).all(|w| w != volume), "the volume key is not on the medium");
    let records = frames(&medium).len() as u32;
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
        // A mount counts it neither corrupt nor damaged, and a whole scrub reports nothing.
        assert_eq!((store.stats().corrupt, store.stats().damaged, store.recovery()), (0, 0, 1));
        assert_eq!(scrub_all(&mut store, u64::MAX), (Scrubbed { records, corrupt: 0, damaged: 0 }, vec![], 1));
        // A collection once the block's lease has ended frees it, and keeps the recovery record.
        store.set_time(LEASE_NS);
        assert!(store.collect().unwrap().blocks >= 1);
        assert_eq!(store.recovery(), 1);
    }
    assert_eq!(recovery_frames(&medium), 1);
    assert_eq!(recover_into(&mut medium, &mut Vault::default(), &recovery), Ok(()));
    assert_eq!(mounts_whole(&mut medium, &mut vault, &root), 1);
}

#[test]
fn a_recovery_key_needs_a_kept_key_and_a_random_source_and_is_forgotten_whole() {
    // A key in the clear has no recovery key: nothing written.
    let mut clear = Memory::new(64);
    {
        let mut room = Room::new(8);
        let mut store = mount(&mut clear, &mut room).unwrap();
        let written = store.device().written;
        assert_eq!((store.recovery_new(), store.recovery_keep(&[0; 16])), (Err(Error::Invalid), Err(Error::Invalid)));
        assert_eq!(store.device().written, written);
    }
    // Without a random source none is made, and nothing is written; nor on a read-only medium.
    let mut medium = Memory::new(256);
    let (mut vault, root) = kept_store(&mut medium);
    let before = (medium.data.clone(), medium.written, medium.flushes);
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &NO_RANDOM, Some(&mut vault)).unwrap();
        assert_eq!(store.recovery_new(), Err(Error::NoRandom));
    }
    medium.writable = false;
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
        assert_eq!((store.recovery_new(), store.recovery_forget()), (Err(Error::ReadOnly), Err(Error::ReadOnly)));
        assert_eq!(store.recovery_keep(&[0; 16]), Err(Error::ReadOnly));
    }
    medium.writable = true;
    assert_eq!((medium.data.clone(), medium.written, medium.flushes), before, "nothing is written");
    // Two records, the second not typed back yet, each opening the medium; forgetting erases both.
    let keys = [recovery_new(&mut medium, &mut vault).unwrap(), recovery_new(&mut medium, &mut vault).unwrap()];
    for key in &keys { assert_eq!(recover_into(&mut medium, &mut Vault::default(), key), Ok(())); }
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, Some(&mut vault)).unwrap();
        assert_eq!(store.recovery(), 2);
        assert_eq!(store.recovery_forget(), Ok(2));
        assert_eq!((store.recovery(), store.recovery_forget()), (0, Ok(0)));
    }
    assert_eq!(recovery_frames(&medium), 0);
    for key in &keys { assert_eq!(recover_into(&mut medium, &mut Vault::default(), key), Err(Error::Key)); }
    assert_eq!(mounts_whole(&mut medium, &mut vault, &root), 0);
}

#[test]
fn recovery_records_past_those_a_mount_remembers_are_found_and_erased() {
    let mut medium = Memory::new(256);
    let (mut vault, root) = kept_store(&mut medium);
    // New keys, none typed back: each mount makes one more, and the last two lie past what a mount remembers.
    let keys: Vec<[u8; 16]> = (0..RECOVERIES + 2).map(|_| recovery_new(&mut medium, &mut vault).unwrap()).collect();
    for key in &keys { assert_eq!(recover_into(&mut medium, &mut Vault::default(), key), Ok(())); }
    assert_eq!(mounts_whole(&mut medium, &mut vault, &root), RECOVERIES + 2);
    // Forgetting erases every one, those the mount did not remember too.
    let mut forgotten = medium.clone();
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut forgotten, &mut room, &SEALER, Some(&mut vault)).unwrap();
        assert_eq!((store.recovery_forget(), store.recovery()), (Ok(RECOVERIES + 2), 0));
    }
    assert_eq!(recovery_frames(&forgotten), 0);
    // So does the last key typed back, a record the mount did not remember, but its own.
    let last = keys[RECOVERIES + 1];
    assert_eq!(recovery_keep(&mut medium, &mut vault, &last), Ok(RECOVERIES + 1));
    assert_eq!(recovery_frames(&medium), 1);
    for key in &keys[..RECOVERIES + 1] { assert_eq!(recover_into(&mut medium, &mut Vault::default(), key), Err(Error::Key)); }
    assert_eq!(recover_into(&mut medium, &mut Vault::default(), &last), Ok(()));
    assert_eq!(mounts_whole(&mut medium, &mut vault, &root), 1);
}

// Copies of chosen names on a second medium (309-STO-0040): a store and its copy, each a whole store on a medium of
// its own.

use copies::{Copies, Event, Gate, Held, Medium as Side, Rebuilt, Standing, Step};
use std::collections::HashSet;

/// What the copy told the log, a line each.
#[derive(Default)]
struct Heard(RefCell<Vec<String>>);
impl Heard {
    fn log(&self) -> impl FnMut(Event) + '_ { move |e| self.0.borrow_mut().push(said(&e)) }
    fn take(&self) -> Vec<String> { std::mem::take(&mut *self.0.borrow_mut()) }
}
fn said(e: &Event) -> String {
    let text = |n: &[u8]| String::from_utf8(n.to_vec()).unwrap();
    match *e {
        Event::Copied { name, version, blocks } => format!("copied {} {version} {blocks}", text(name)),
        Event::Removed { name, version } => format!("removed {} {version}", text(name)),
        Event::Behind { name, step, error } => format!("behind {} {step:?} {error:?}", text(name)),
        Event::NotCopied { name, step, error } => format!("not copied {} {step:?} {error:?}", text(name)),
        Event::OnlyOnCopy { name, version, root } => format!("only on copy {} {version} {root}", text(name)),
        Event::Repaired { cid, into } => format!("repaired {cid} {into:?}"),
        Event::NotRepaired { cid, on, error } => format!("not repaired {cid} {on:?} {error:?}"),
        Event::Collected { on, freed } => format!("collected {on:?} {freed:?}"),
        Event::Rebuilt { name, version, root, put } => format!("rebuilt {} {version} {root} {put}", text(name)),
        Event::NotRebuilt { name, error, at: Some(at) } => format!("not rebuilt {} {error:?} {at}", text(name)),
        Event::NotRebuilt { name, error, at: None } => format!("not rebuilt {} {error:?}", text(name)),
    }
}
const NOTHING: Vec<String> = Vec::new();

/// The copy on `medium`, mounted beside `main`.
fn copy_of<'a>(medium: &'a mut Memory, room: &'a mut Room, block: &'a mut [u8; BLOCK_MAX], main: &mut Store<&mut Memory>, heard: &Heard) -> Copies<'a, &'a mut Memory> {
    let copy = mount_gated(medium, room, true).unwrap();
    Copies::new(copy, block, Some(main), &mut heard.log())
}

/// The copy's store on `medium`, mounted through its gate, open or shut.
fn mount_gated<'a>(medium: &'a mut Memory, room: &'a mut Room, open: bool) -> Result<Store<'a, Gate<&'a mut Memory>>, Error> {
    Store::mount(Gate::new(medium, open), &SEALER, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, room.now)
}

/// Bytes no two seeds share: SHA-256 of the seed and the place, 32 at a time.
fn noise(seed: usize, len: usize) -> Vec<u8> { (0..len.div_ceil(32)).flat_map(|k| sha256::digest(&[seed.to_le_bytes(), k.to_le_bytes()].concat())).take(len).collect() }

/// An object of `data`, written into the store; its root.
fn object_of(store: &mut Store<&mut Memory>, data: &[u8]) -> Cid {
    let mut builder = Box::new(dag::Builder::new());
    builder.write(store, data).unwrap();
    builder.finish(store).unwrap().0
}

/// The blocks under `root`, as the store's walk visits them.
fn under(store: &mut Store<&mut Memory>, root: &Cid) -> HashSet<Cid> {
    let mut all = HashSet::new();
    store.walk(root, |_, c| { all.insert(*c); Ok(()) }).unwrap();
    all
}

/// The first sector of the record of the block `cid` on `medium`, one that opens.
fn block_record(medium: &Memory, cid: &Cid) -> u64 {
    records(medium).into_iter().find(|(_, r)| r.as_ref().is_some_and(|r| r.starts_with(b"MIND-BLK") && r[16..52] == cid.to_bytes())).unwrap().0
}

/// A whole scrub of both media in steps of `budget` sectors: what each pass found, and what was reported on each.
fn scrub_both(copies: &mut Copies<&mut Memory>, main: &mut Store<&mut Memory>, budget: u64, heard: &Heard) -> (Scrubbed, Scrubbed, Vec<(Side, u64, Option<Cid>)>) {
    let mut found = Vec::new();
    let (mine, theirs) = copies.scrub_whole(main, budget, &mut |side, lba, cid| found.push((side, lba, cid)), &mut heard.log()).unwrap();
    (mine, theirs.unwrap(), found)
}

fn findings(s: Scrubbed) -> (u32, u64) { (s.corrupt, s.damaged) }
fn findings_of(store: &Store<&mut Memory>) -> (u32, u64) { (store.stats().corrupt, store.stats().damaged) }

#[test]
fn a_copied_names_blocks_and_name_reach_the_copy_and_its_publication_replies_copied() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let data = [noise(1, 40_000), noise(2, 20_000)];
    let (first, second);
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        first = object_of(&mut main, &data[0]);
        // Without a copy a publication reaches the store alone.
        assert_eq!(copies.publish(&mut main, b"home", 0, &first, OWNER, &mut heard.log()), Ok((1, false)));
        assert!(!copies.holds(b"home"));
        assert_eq!(copies.copy_store().stats().blocks, 0);
        // On: the node and its three chunks, then the name; the copy's version is its own first.
        assert_eq!(copies.copy(&mut main, b"home", true, OWNER, &mut heard.log()), Ok(true));
        assert_eq!(heard.take(), ["copied home 1 4"]);
        assert_eq!(copies.copy_store().resolve(b"home"), Ok((1, first)));
        assert_eq!(read_object(copies.copy_store(), &first), data[0]);
        assert_eq!(copies.copy_store().history(b"home").unwrap()[0].owner, OWNER);
        // A copied name's publication goes on to the copy, and replies copied; another name stays the store's alone.
        second = object_of(&mut main, &data[1]);
        assert_eq!(copies.publish(&mut main, b"home", 1, &second, OWNER, &mut heard.log()), Ok((2, true)));
        assert_eq!(heard.take(), ["copied home 2 3"]);
        assert_eq!(copies.copy_store().resolve(b"home"), Ok((2, second)));
        assert_eq!(read_object(copies.copy_store(), &second), data[1]);
        assert_eq!(copies.publish(&mut main, b"plain", 0, &first, OWNER, &mut heard.log()), Ok((1, false)));
        assert_eq!(copies.copy_store().resolve(b"plain"), Err(Error::NotFound));
        // Copied again while in step: nothing is written on the copy.
        let written = copies.copy_store().device().written;
        assert_eq!(copies.copy(&mut main, b"home", true, OWNER, &mut heard.log()), Ok(true));
        assert_eq!((copies.copy_store().device().written, heard.take()), (written, NOTHING));
        let s = copies.stats();
        assert_eq!((s.names, s.behind, s.blocks, s.from_copy, s.from_store, s.sectors), (1, 0, 7, 0, 0, 1024));
        assert_eq!(s.used, copies.copy_store().stats().used);
    }
    // Both found again after a remount, in step.
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    assert_eq!((copies.behind(), heard.take()), (0, NOTHING));
    assert_eq!((main.resolve(b"home"), copies.copy_store().resolve(b"home")), (Ok((2, second)), Ok((2, second))));
    assert_eq!(read_object(copies.copy_store(), &first), data[0]);
}

#[test]
fn a_copy_that_does_not_take_a_step_leaves_the_change_flushed_and_the_name_behind_until_caught_up() {
    // The copy's medium refuses writes, or flushes: its blocks are not put. Or every block is there already and its name
    // record is refused.
    for (kind, step) in [("write", Step::Blocks), ("flush", Step::Blocks), ("write", Step::Name)] {
        let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        let (x, y) = (object_of(&mut main, &noise(3, 20_000)), object_of(&mut main, &noise(4, 20_000)));
        for (name, root) in [(&b"home"[..], x), (b"other", y)] {
            copies.publish(&mut main, name, 0, &root, OWNER, &mut heard.log()).unwrap();
            assert_eq!(copies.copy(&mut main, name, true, OWNER, &mut heard.log()), Ok(true));
        }
        heard.take();
        // The new root: a new object, or one the copy holds under the other name.
        let next = if step == Step::Name { y } else { object_of(&mut main, &noise(5, 20_000)) };
        let fail = |copies: &mut Copies<&mut Memory>, on: bool| {
            let m = copies.copy_store().device();
            if kind == "write" { m.fail_write = on } else { m.fail_flush = on }
        };
        fail(&mut copies, true);
        assert_eq!(copies.publish(&mut main, b"home", 1, &next, OWNER, &mut heard.log()), Ok((2, false)), "{kind} {step:?}");
        assert_eq!(heard.take(), [format!("behind home {step:?} Device")]);
        // The store's change stands; the copy keeps its version before; the name is behind.
        assert_eq!(main.resolve(b"home"), Ok((2, next)));
        assert_eq!(copies.copy_store().resolve(b"home"), Ok((1, x)));
        assert_eq!((copies.behind(), copies.stats().behind), (1, 1));
        // Caught up while the copy still refuses: still behind; once it takes writes, in step.
        assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(false));
        assert_eq!(copies.behind(), 1);
        fail(&mut copies, false);
        heard.take();
        assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(true));
        assert_eq!(copies.copy_store().resolve(b"home"), Ok((2, next)));
        assert_eq!(read_object(copies.copy_store(), &next), read_object(&mut main, &next));
        assert_eq!((copies.behind(), copies.catch_up(&mut main, &mut heard.log())), (0, None));
        // A removal the copy does not take: behind, and the catch-up removes the name on the copy.
        fail(&mut copies, true);
        assert_eq!(copies.unpublish(&mut main, b"home", 2, OWNER, &mut heard.log()), Ok((3, false)));
        assert!(copies.holds(b"home"));
        fail(&mut copies, false);
        assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(true));
        assert_eq!((copies.holds(b"home"), copies.copy_store().snapshot(b"home")), (false, Ok((3, None))));
        heard.take();
        // On for a name the copy never held, refused by its medium: the copy's error, and not behind.
        let z = object_of(&mut main, &noise(6, 3000));
        copies.publish(&mut main, b"new", 0, &z, OWNER, &mut heard.log()).unwrap();
        fail(&mut copies, true);
        assert_eq!(copies.copy(&mut main, b"new", true, OWNER, &mut heard.log()), Err(Error::Device));
        assert_eq!((heard.take(), copies.behind()), (vec!["not copied new Blocks Device".to_string()], 0));
        // On for a name it holds behind: in step once it can be, else behind still.
        copies.publish(&mut main, b"other", 1, &z, OWNER, &mut heard.log()).unwrap();
        assert_eq!(copies.copy(&mut main, b"other", true, OWNER, &mut heard.log()), Ok(false));
        fail(&mut copies, false);
        assert_eq!(copies.copy(&mut main, b"other", true, OWNER, &mut heard.log()), Ok(true));
        assert_eq!((copies.behind(), copies.copy_store().resolve(b"other")), (0, Ok((2, z))));
        // Off for a name behind: no longer behind, so no catch-up copies it again.
        fail(&mut copies, true);
        assert_eq!(copies.publish(&mut main, b"other", 2, &x, OWNER, &mut heard.log()), Ok((3, false)));
        assert_eq!(copies.behind(), 1);
        fail(&mut copies, false);
        assert_eq!(copies.copy(&mut main, b"other", false, OWNER, &mut heard.log()), Ok(false));
        assert_eq!((copies.behind(), copies.catch_up(&mut main, &mut heard.log()), copies.holds(b"other")), (0, None, false));
    }
}

#[test]
fn a_commits_copied_names_change_in_one_commit_on_the_copy() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    let r: Vec<Cid> = (0..5).map(|k| object_of(&mut main, &noise(10 + k, 5000))).collect();
    for (name, root) in [(&b"a"[..], r[0]), (b"b", r[1]), (b"c", r[2])] { copies.publish(&mut main, name, 0, &root, OWNER, &mut heard.log()).unwrap(); }
    for name in [&b"a"[..], b"b"] { copies.copy(&mut main, name, true, OWNER, &mut heard.log()).unwrap(); }
    heard.take();
    let txns = |copies: &mut Copies<&mut Memory>| find(copies.copy_store().device(), b"MIND-TXN").len();
    // Two copied names, one moved and one removed: one commit on the copy, and the reply copied.
    let both = [Update { name: b"a", expected: 1, root: Some(r[3]) }, Update { name: b"b", expected: 1, root: None }];
    let (versions, copied) = copies.commit(&mut main, &both, OWNER, &mut heard.log()).unwrap();
    assert_eq!((versions[..2].to_vec(), copied), (vec![2, 2], true));
    assert_eq!(heard.take(), ["copied a 2 1", "removed b 2"]);
    assert_eq!((txns(&mut copies), copies.copy_store().resolve(b"a"), copies.copy_store().snapshot(b"b")), (1, Ok((2, r[3])), Ok((2, None))));
    // A copied name with one that has none: the copied one follows, the reply says flushed.
    let mixed = [Update { name: b"a", expected: 2, root: Some(r[4]) }, Update { name: b"c", expected: 1, root: Some(r[0]) }];
    assert_eq!(copies.commit(&mut main, &mixed, OWNER, &mut heard.log()).map(|(_, c)| c), Ok(false));
    assert_eq!((txns(&mut copies), copies.copy_store().resolve(b"a"), copies.holds(b"c")), (2, Ok((3, r[4])), false));
    // The copy refusing: the store's commit stands, its copied names behind, caught up later.
    copies.copy(&mut main, b"c", true, OWNER, &mut heard.log()).unwrap();
    heard.take();
    copies.copy_store().device().fail_write = true;
    let two = [Update { name: b"a", expected: 3, root: Some(r[1]) }, Update { name: b"c", expected: 2, root: Some(r[2]) }];
    assert_eq!(copies.commit(&mut main, &two, OWNER, &mut heard.log()).map(|(v, c)| (v[..2].to_vec(), c)), Ok((vec![4, 3], false)));
    assert_eq!(heard.take(), ["behind a Blocks Device", "behind c Blocks Device"]);
    assert_eq!((main.resolve(b"a"), main.resolve(b"c")), (Ok((4, r[1])), Ok((3, r[2]))));
    copies.copy_store().device().fail_write = false;
    assert_eq!((copies.catch_up(&mut main, &mut heard.log()), copies.catch_up(&mut main, &mut heard.log()), copies.behind()), (Some(true), Some(true), 0));
    assert_eq!((copies.copy_store().resolve(b"a"), copies.copy_store().resolve(b"c")), (Ok((4, r[1])), Ok((2, r[2]))));
}

#[test]
fn a_block_the_store_finds_damaged_is_read_from_the_copy_and_put_back() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let data = noise(20, 40_000);
    let root;
    let chunks: Vec<Cid> = data.chunks(dag::CHUNK).map(Cid::raw).collect();
    let mut out = vec![0u8; BLOCK_MAX];
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        root = object_of(&mut main, &data);
        copies.publish(&mut main, b"obj", 0, &root, OWNER, &mut heard.log()).unwrap();
        copies.copy(&mut main, b"obj", true, OWNER, &mut heard.log()).unwrap();
        heard.take();
        // Damaged on the store's medium after the mount: the read finds it, the copy gives it, the store holds it again.
        let lba = block_record(main.device(), &chunks[1]);
        main.device().flip(lba + 2, 9);
        assert_eq!(copies.get(&mut main, &chunks[1], &mut out, &mut heard.log()), Ok(dag::CHUNK));
        assert_eq!(&out[..dag::CHUNK], &data[dag::CHUNK..2 * dag::CHUNK]);
        assert_eq!(heard.take(), [format!("repaired {} Store", chunks[1])]);
        assert_ne!(block_record(main.device(), &chunks[1]), lba);
        assert_eq!((get(&mut main, &chunks[1]).unwrap(), copies.stats().from_copy), (data[dag::CHUNK..2 * dag::CHUNK].to_vec(), 1));
        // Damaged on both: not returned.
        let (on_store, on_copy) = (block_record(main.device(), &chunks[2]), block_record(copies.copy_store().device(), &chunks[2]));
        main.device().flip(on_store, 300);
        copies.copy_store().device().flip(on_copy, 300);
        assert_eq!(copies.get(&mut main, &chunks[2], &mut out, &mut heard.log()), Err(Error::Corrupt));
        assert_eq!(heard.take(), [format!("not repaired {} Store Corrupt", chunks[2])]);
        // Put back from the object's bytes, as before copies; and on the copy by a catch-up, which looks at every block.
        main.put(Codec::Raw, &data[2 * dag::CHUNK..]).unwrap();
        assert_eq!(copies.copy(&mut main, b"obj", true, OWNER, &mut heard.log()), Ok(true));
        assert_eq!(heard.take(), ["copied obj 1 1"]);
    }
    // Damaged before a mount: the mount leaves it out of the index; a read takes it from the copy as well.
    let lba = block_record(&a, &chunks[0]);
    a.flip(lba + 1, 3);
    let lba = block_record(&b, &chunks[1]);
    b.flip(lba, 300);
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    assert!(!main.has(&chunks[0]));
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    // The copy's mount met its damaged chunk: every name is looked at again, and the catch-up puts what it lacks.
    assert_eq!(copies.behind(), 1);
    assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(true));
    assert_eq!(heard.take(), ["copied obj 1 1"]);
    assert_eq!(read_object(copies.copy_store(), &root), data);
    assert_eq!(copies.get(&mut main, &chunks[0], &mut out, &mut heard.log()), Ok(dag::CHUNK));
    assert_eq!(heard.take(), [format!("repaired {} Store", chunks[0])]);
    assert_eq!(read_object(&mut main, &root), data);
    // A whole scrub reports the damaged records the repairs left, collects them, and the next one is clean.
    let (mine, theirs, found) = scrub_both(&mut copies, &mut main, 64, &heard);
    assert_eq!((findings(mine).0 >= 1, findings(theirs).0 >= 1), (true, true));
    assert!(found.iter().all(|f| f.2.is_none()), "no block named at a damaged record: none repaired by the scrub");
    let collected = heard.take();
    assert!(collected.len() == 2 && collected[0].starts_with("collected Store Ok(") && collected[1].starts_with("collected Copy Ok("), "{collected:?}");
    let (mine, theirs, found) = scrub_both(&mut copies, &mut main, 64, &heard);
    assert_eq!((findings(mine), findings(theirs), found, heard.take()), ((0, 0), (0, 0), vec![], NOTHING));
    // In another domain the copy is not read.
    let d = main.domain_create(OWNER).unwrap();
    main.set_domain(d).unwrap();
    assert_eq!(copies.get(&mut main, &chunks[0], &mut out, &mut heard.log()), Err(Error::NotFound));
    assert_eq!(heard.take(), NOTHING);
}

#[test]
fn the_scrub_repairs_a_block_damaged_on_either_medium_from_the_other_and_the_next_scrub_is_clean() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let data = noise(30, 50_000);
    let chunks: Vec<Cid> = data.chunks(dag::CHUNK).map(Cid::raw).collect();
    let root;
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        root = object_of(&mut main, &data);
        copies.publish(&mut main, b"obj", 0, &root, OWNER, &mut heard.log()).unwrap();
        copies.copy(&mut main, b"obj", true, OWNER, &mut heard.log()).unwrap();
        heard.take();
        let (x, y) = (block_record(main.device(), &chunks[0]), block_record(copies.copy_store().device(), &chunks[2]));
        main.device().flip(x + 1, 40);
        copies.copy_store().device().flip(y, 300);
        // Between requests: the store's pass in steps, then the copy's, each found record repaired from the other.
        let mut found = Vec::new();
        let mut passes = Vec::new();
        assert!(!copies.scrubbing(&main));
        for _ in 0..1000 {
            match copies.scrub(&mut main, 16, &mut |side, lba, cid| found.push((side, lba, cid)), &mut heard.log()).unwrap() {
                Some((side, f)) => { passes.push((side, findings(f))); if side == Side::Copy { break; } assert!(copies.scrubbing(&main), "the copy's pass is due"); }
                None => assert!(copies.scrubbing(&main)),
            }
        }
        assert!(!copies.scrubbing(&main));
        assert_eq!(passes, [(Side::Store, (1, 0)), (Side::Copy, (1, 0))]);
        assert_eq!(found, [(Side::Store, x, Some(chunks[0])), (Side::Copy, y, Some(chunks[2]))]);
        assert_eq!(heard.take(), [format!("repaired {} Store", chunks[0]), "collected Store Ok(1)".to_string(), format!("repaired {} Copy", chunks[2]), "collected Copy Ok(1)".to_string()]);
        let s = copies.stats();
        assert_eq!((s.from_copy, s.from_store), (1, 1));
        assert_eq!((read_object(&mut main, &root), read_object(copies.copy_store(), &root)), (data.clone(), data.clone()));
        // The next whole scrub of both is clean.
        let (mine, theirs, found) = scrub_both(&mut copies, &mut main, 64, &heard);
        assert_eq!((findings(mine), findings(theirs), found), ((0, 0), (0, 0), vec![]));
        assert!(mine.records > 0 && theirs.records > 0);
    }
    // And so is each medium's next mount.
    let (mut ra, mut rb) = (Room::new(128), Room::new(128));
    let main = mount(&mut a, &mut ra).unwrap();
    let copy = mount(&mut b, &mut rb).unwrap();
    assert_eq!([findings_of(&main), findings_of(&copy)], [(0, 0), (0, 0)]);
}

#[test]
fn a_block_only_one_medium_holds_is_reported_and_not_repaired() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    // A name without a copy: its block on the store alone.
    let plain = main.put(Codec::Raw, &noise(40, 3000)).unwrap();
    copies.publish(&mut main, b"plain", 0, &plain, OWNER, &mut heard.log()).unwrap();
    // A block on the copy alone: put there, retained there by its lease.
    let only = copies.copy_store().put(Codec::Raw, &noise(41, 2000)).unwrap();
    let (x, y) = (block_record(main.device(), &plain), block_record(copies.copy_store().device(), &only));
    main.device().flip(x, 300);
    copies.copy_store().device().flip(y, 300);
    let (mine, theirs, found) = scrub_both(&mut copies, &mut main, 256, &heard);
    assert_eq!((findings(mine), findings(theirs)), ((1, 0), (1, 0)));
    assert_eq!(found, [(Side::Store, x, Some(plain)), (Side::Copy, y, Some(only))]);
    assert_eq!(heard.take(), [format!("not repaired {plain} Store NotFound"), format!("not repaired {only} Copy NotFound")]);
    // Nothing was repaired, so nothing collected: the next scrub reports them again; a read still refuses it.
    let (mine, theirs, _) = scrub_both(&mut copies, &mut main, 256, &heard);
    assert_eq!((findings(mine), findings(theirs)), ((1, 0), (1, 0)));
    let mut out = vec![0u8; BLOCK_MAX];
    heard.take();
    assert_eq!(copies.get(&mut main, &plain, &mut out, &mut heard.log()), Err(Error::Corrupt));
    assert_eq!((heard.take(), copies.stats().from_copy, copies.stats().from_store), (NOTHING, 0, 0));
}

#[test]
fn a_mount_compares_the_copys_names_and_leaves_one_only_the_copy_holds() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let r: Vec<Cid>;
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        r = (0..4).map(|k| object_of(&mut main, &noise(50 + k, 4000))).collect();
        for (name, root) in [(&b"keep"[..], r[0]), (b"moved", r[1]), (b"gone", r[2])] {
            copies.publish(&mut main, name, 0, &root, OWNER, &mut heard.log()).unwrap();
            copies.copy(&mut main, name, true, OWNER, &mut heard.log()).unwrap();
        }
        // Changed while the copy refused; the next mount has only the media to go by.
        copies.copy_store().device().fail_write = true;
        copies.publish(&mut main, b"moved", 1, &r[3], OWNER, &mut heard.log()).unwrap();
        copies.unpublish(&mut main, b"gone", 1, OWNER, &mut heard.log()).unwrap();
        copies.copy_store().device().fail_write = false;
    }
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        // Another root and a removal in the store are behind, in the order of their bytes; the same root is in step.
        assert_eq!((copies.behind(), heard.take()), (2, NOTHING));
        assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(true));
        assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(true));
        assert_eq!(heard.take(), ["removed gone 2", "copied moved 2 1"]);
        assert_eq!((copies.copy_store().snapshot(b"gone"), copies.copy_store().resolve(b"moved")), (Ok((2, None)), Ok((2, r[3]))));
    }
    // The store came back blank: the copy's names are left as they are, and logged; nothing is behind.
    let mut blank = Memory::new(1024);
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut blank, &mut ra).unwrap();
    let written = b.written;
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    assert_eq!(heard.take(), [format!("only on copy keep 1 {}", r[0]), format!("only on copy moved 2 {}", r[3])]);
    assert_eq!((copies.behind(), copies.catch_up(&mut main, &mut heard.log())), (0, None));
    assert_eq!(copies.copy_store().device().written, written, "nothing written on the copy");
    assert_eq!((copies.copy_store().resolve(b"keep"), copies.stats().names), (Ok((1, r[0])), 2));
    // Its blocks still read back from it; off removes one of them there, by the copy's own version.
    assert_eq!(read_object(copies.copy_store(), &r[0]), noise(50, 4000));
    assert_eq!(copies.copy(&mut main, b"moved", false, OWNER, &mut heard.log()), Ok(false));
    assert_eq!((heard.take(), copies.holds(b"moved")), (vec!["removed moved 3".to_string()], false));
    // No pairing check: a name both hold moves on the copy to this store's root.
    let fresh = object_of(&mut main, &noise(60, 100));
    assert_eq!(copies.publish(&mut main, b"keep", 0, &fresh, OWNER, &mut heard.log()), Ok((1, true)));
    assert_eq!(copies.copy_store().resolve(b"keep"), Ok((2, fresh)));
}

#[test]
fn a_removal_in_the_store_is_followed_on_the_copy_and_leaves_the_name_without_one() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    let (x, y) = (object_of(&mut main, &noise(70, 30_000)), object_of(&mut main, &noise(71, 30_000)));
    copies.publish(&mut main, b"a", 0, &x, OWNER, &mut heard.log()).unwrap();
    copies.copy(&mut main, b"a", true, OWNER, &mut heard.log()).unwrap();
    heard.take();
    assert_eq!(copies.unpublish(&mut main, b"a", 1, OWNER, &mut heard.log()), Ok((2, true)));
    assert_eq!(heard.take(), ["removed a 2"]);
    assert_eq!((copies.holds(b"a"), copies.copy_store().snapshot(b"a")), (false, Ok((2, None))));
    // Published again, it has no copy until asked.
    assert_eq!(copies.publish(&mut main, b"a", 2, &y, OWNER, &mut heard.log()), Ok((3, false)));
    assert_eq!(copies.copy_store().snapshot(b"a"), Ok((2, None)));
    assert_eq!(copies.copy(&mut main, b"a", true, OWNER, &mut heard.log()), Ok(true));
    assert_eq!(copies.copy_store().resolve(b"a"), Ok((3, y)));
    // Off: removed on the copy, whose next collection frees what only it retained; the store keeps it.
    assert_eq!(copies.copy(&mut main, b"a", false, OWNER, &mut heard.log()), Ok(false));
    assert_eq!(copies.publish(&mut main, b"a", 3, &x, OWNER, &mut heard.log()), Ok((4, false)));
    copies.set_time(LEASE_NS);
    let freed = copies.copy_store().collect().unwrap();
    assert_eq!((freed.blocks, copies.copy_store().stats().blocks), (6, 0));
    assert_eq!(read_object(&mut main, &x), noise(70, 30_000));
    // Off for a name without a copy, on for one the store holds no live version of, and a name no store takes.
    assert_eq!(copies.copy(&mut main, b"a", false, OWNER, &mut heard.log()), Err(Error::NotFound));
    assert_eq!(copies.copy(&mut main, b"never", true, OWNER, &mut heard.log()), Err(Error::NotFound));
    main.unpublish(b"a", 4, OWNER).unwrap();
    assert_eq!(copies.copy(&mut main, b"a", true, OWNER, &mut heard.log()), Err(Error::NotFound));
    assert_eq!(copies.copy(&mut main, b"no space", true, OWNER, &mut heard.log()), Err(Error::Invalid));
}

#[test]
fn a_memory_domains_name_is_refused_and_its_changes_stay_off_the_copy() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    let x = object_of(&mut main, &noise(80, 3000));
    copies.publish(&mut main, b"a", 0, &x, OWNER, &mut heard.log()).unwrap();
    copies.copy(&mut main, b"a", true, OWNER, &mut heard.log()).unwrap();
    heard.take();
    let d = main.domain_create(OWNER).unwrap();
    main.set_domain(d).unwrap();
    let y = object_of(&mut main, &noise(81, 3000));
    // The domain's own `a`: refused a copy, and its changes are not followed, though the volume's `a` has one.
    assert_eq!(copies.copy(&mut main, b"a", true, OWNER, &mut heard.log()), Err(Error::Invalid));
    assert_eq!(copies.copy(&mut main, b"a", false, OWNER, &mut heard.log()), Err(Error::Invalid));
    assert_eq!(copies.publish(&mut main, b"a", 0, &y, OWNER, &mut heard.log()), Ok((1, false)));
    assert_eq!(copies.commit(&mut main, &[Update { name: b"a", expected: 1, root: Some(y) }], OWNER, &mut heard.log()).map(|(_, c)| c), Ok(false));
    assert_eq!(copies.unpublish(&mut main, b"a", 2, OWNER, &mut heard.log()), Ok((3, false)));
    assert_eq!(heard.take(), NOTHING);
    assert!(!copies.copy_store().has(&y));
    // Catching up and scrubbing work in the volume's domain, and leave the store in the domain the requests are in.
    assert_eq!(copies.catch_up(&mut main, &mut heard.log()), None);
    scrub_both(&mut copies, &mut main, 64, &heard);
    assert_eq!(main.domain(), d);
    main.set_domain(VOLUME).unwrap();
    assert_eq!((main.resolve(b"a"), copies.copy_store().resolve(b"a")), (Ok((1, x)), Ok((1, x))));
}

#[test]
fn the_blocks_read_and_put_for_a_copy_follow_the_change() {
    use tree::Kind::{Directory, File};
    let (mut a, mut b) = (Memory::new(2048), Memory::new(2048));
    let (mut ra, mut rb, mut block) = (Room::new(256), Room::new(256), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    // A tree: three files of a block each, and a subdirectory with a file of a node and three chunks.
    let files: Vec<Vec<u8>> = (0..3).map(|k| noise(90 + k, 3000)).collect();
    let small: Vec<Cid> = files.iter().map(|f| main.put(Codec::Raw, f).unwrap()).collect();
    let big = object_of(&mut main, &noise(99, 40_000));
    let tree = |main: &mut Store<&mut Memory>, small: &[Cid], inner: &str| {
        let sub = directory(main, &[entry(inner, File, 40_000, big)]);
        directory(main, &[entry("a", File, 3000, small[0]), entry("b", File, 3000, small[1]), entry("c", File, 3000, small[2]), entry("sub", Directory, 1, sub)])
    };
    let first = tree(&mut main, &small, "big.bin");
    let all = under(&mut main, &first);
    assert_eq!(all.len(), 3 + 1 + 4 + 1);
    copies.publish(&mut main, b"home", 0, &first, OWNER, &mut heard.log()).unwrap();
    let count = |copies: &mut Copies<&mut Memory>, main: &mut Store<&mut Memory>| (copies.copy_store().device().written, main.device().reads);
    let before = count(&mut copies, &mut main);
    assert_eq!(copies.copy(&mut main, b"home", true, OWNER, &mut heard.log()), Ok(true));
    assert_eq!(heard.take(), ["copied home 1 9"]);
    let after = count(&mut copies, &mut main);
    // Each block put is one write, and the name one more.
    assert_eq!(after.0 - before.0, 9 + 1);
    // One file changed: its block and the root's node are put on the copy, nothing else.
    let mut changed = small.clone();
    changed[1] = main.put(Codec::Raw, &noise(95, 3000)).unwrap();
    let second = tree(&mut main, &changed, "big.bin");
    let new: HashSet<Cid> = under(&mut main, &second).difference(&all).copied().collect();
    assert_eq!(new, HashSet::from([changed[1], second]));
    // What the store's own walk of the new root reads: its directories, each again after the entry it goes into, each
    // file's root, the big file's node.
    let before = count(&mut copies, &mut main);
    under(&mut main, &second);
    let walk = count(&mut copies, &mut main).1 - before.1;
    let before = count(&mut copies, &mut main);
    assert_eq!(copies.publish(&mut main, b"home", 1, &second, OWNER, &mut heard.log()), Ok((2, true)));
    assert_eq!(heard.take(), ["copied home 2 2"]);
    let after = count(&mut copies, &mut main);
    assert_eq!(after.0 - before.0, 2 + 1);
    // The store reads that walk twice, the publication's check and the copy's, and the two new blocks once more for the
    // copy: no other block is read for it, and none of the big file's chunks at all.
    assert_eq!(after.1 - before.1, 2 * walk + 2);
    // A file renamed in the subdirectory: its node and the root's, two blocks.
    let third = tree(&mut main, &changed, "renamed.bin");
    assert_eq!(copies.publish(&mut main, b"home", 2, &third, OWNER, &mut heard.log()), Ok((3, true)));
    assert_eq!(heard.take(), ["copied home 3 2"]);
    let held: HashSet<Cid> = [first, second, third].iter().flat_map(|r| under(&mut main, r)).collect();
    assert_eq!(copies.copy_store().stats().blocks as usize, held.len());
}

// A store rebuilt from its copy (309-STO-0041): the copy's names listed with how each stands, a name only the copy holds
// brought back into the store, and the copy read beside a store that does not mount.

/// The copy's names after `after`, as `names` lists them beside `main`, or beside none.
fn copy_names(copies: &Copies<&mut Memory>, main: Option<&Store<&mut Memory>>, after: &[u8]) -> Result<Vec<(String, Held)>, Error> {
    Ok(copies.names(main, after)?.map(|(n, h)| (String::from_utf8(n.to_vec()).unwrap(), h)).collect())
}

/// No store beside the copy: one that did not mount.
fn no_store<'s, 'm>() -> Option<&'s mut Store<'m, &'m mut Memory>> { None }

fn held(name: &str, version: u64, root: Cid, standing: Standing) -> (String, Held) { (name.to_string(), Held { version, root, standing }) }

fn whole(root: Cid, version: u64, visited: u32, lacked: u32, put: u32, copied: bool) -> Rebuilt { Rebuilt { root, version, visited, lacked, put, stopped: None, copied } }

/// A journal entry of `seq` whose content is `content`, after `prev`, put in `store`.
fn journal_entry(store: &mut Store<&mut Memory>, seq: u64, content: Cid, prev: Option<Cid>) -> Cid {
    let time = journal::Time { boot: 1, monotonic: seq, calendar: 0, clock: journal::Clock::None };
    let label = |s: &str| journal::Label::new(s).unwrap();
    let mut out = vec![0u8; 512];
    let len = journal::Entry { seq, time, source: label("test"), kind: label("note"), content, prev }.encode(&mut out).unwrap();
    store.put(Codec::DagCbor, &out[..len]).unwrap()
}

#[test]
fn a_store_whose_medium_is_replaced_by_a_blank_one_is_rebuilt_from_its_copy_and_found_again_after_a_remount_of_both() {
    use tree::Kind::File;
    let (mut a, mut b) = (Memory::new(2048), Memory::new(2048));
    let data = [noise(100, 40_000), noise(101, 3000), noise(102, 5000), noise(103, 2000)];
    let (object, dir, x, y, first);
    let mut blocks = Vec::new();
    {
        let (mut ra, mut rb, mut block) = (Room::new(256), Room::new(256), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        // An object of a node and three chunks, moved to once copied; a directory of two files; one of its files alone.
        first = object_of(&mut main, &data[3]);
        object = object_of(&mut main, &data[0]);
        (x, y) = (main.put(Codec::Raw, &data[1]).unwrap(), main.put(Codec::Raw, &data[2]).unwrap());
        dir = directory(&mut main, &[entry("x", File, 3000, x), entry("y", File, 5000, y)]);
        for (name, root) in [(&b"obj"[..], first), (b"dir", dir), (b"one", x)] {
            copies.publish(&mut main, name, 0, &root, OWNER, &mut heard.log()).unwrap();
            assert_eq!(copies.copy(&mut main, name, true, OWNER, &mut heard.log()), Ok(true));
        }
        assert_eq!(copies.publish(&mut main, b"obj", 1, &object, OWNER, &mut heard.log()), Ok((2, true)));
        // A name without a copy.
        copies.publish(&mut main, b"plain", 0, &y, OWNER, &mut heard.log()).unwrap();
        for root in [object, dir, x] { blocks.push(under(&mut main, &root)); }
    }
    assert_eq!(blocks.iter().map(|b| b.len()).collect::<Vec<_>>(), [4, 3, 1]);
    // The store's medium replaced by a blank one: it mounts empty, and the copy's names are left as they are.
    a = Memory::new(2048);
    {
        let (mut ra, mut rb, mut block) = (Room::new(256), Room::new(256), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        assert_eq!(heard.take(), [format!("only on copy dir 1 {dir}"), format!("only on copy obj 2 {object}"), format!("only on copy one 1 {x}")]);
        assert_eq!(copy_names(&copies, Some(&main), b""), Ok(vec![held("dir", 1, dir, Standing::OnlyOnCopy), held("obj", 2, object, Standing::OnlyOnCopy), held("one", 1, x, Standing::OnlyOnCopy)]));
        let written = copies.copy_store().device().written;
        // Each brought back, its blocks the store lacks put, at version 1; the file both names hold is put once.
        assert_eq!(copies.rebuild(Some(&mut main), b"obj", false, &mut heard.log()), Ok(whole(object, 1, 4, 4, 4, true)));
        assert_eq!(copies.rebuild(Some(&mut main), b"dir", false, &mut heard.log()), Ok(whole(dir, 1, 3, 3, 3, true)));
        assert_eq!(copies.rebuild(Some(&mut main), b"one", false, &mut heard.log()), Ok(whole(x, 1, 1, 0, 0, true)));
        assert_eq!(heard.take(), [format!("rebuilt obj 1 {object} 4"), format!("rebuilt dir 1 {dir} 3"), format!("rebuilt one 1 {x} 0")]);
        assert_eq!(copies.copy_store().device().written, written, "nothing written on the copy");
        // Names and roots, charged to the copy's owner; every block whole in the store; the older version is not.
        for (name, root, under) in [(&b"obj"[..], object, &blocks[0]), (b"dir", dir, &blocks[1]), (b"one", x, &blocks[2])] {
            assert_eq!((main.resolve(name), main.history(name).unwrap().len(), main.history(name).unwrap()[0].owner), (Ok((1, root)), 1, OWNER));
            for c in under { assert_eq!(get(&mut main, c), get(copies.copy_store(), c)); }
        }
        assert_eq!((read_object(&mut main, &object), main.stats().blocks), (data[0].clone(), 7));
        assert!(!main.has(&first) && copies.copy_store().has(&first));
        assert_eq!(main.resolve(b"plain"), Err(Error::NotFound));
        assert_eq!(copy_names(&copies, Some(&main), b"").unwrap().iter().map(|n| n.1.standing).collect::<Vec<_>>(), [Standing::InStep; 3]);
        assert_eq!(copies.behind(), 0);
        // A rebuilt name has its copy: its next publication reaches the copy, at the copy's next version.
        let z = object_of(&mut main, &noise(104, 1000));
        assert_eq!(copies.publish(&mut main, b"obj", 1, &z, OWNER, &mut heard.log()), Ok((2, true)));
        assert_eq!(copies.copy_store().resolve(b"obj"), Ok((3, z)));
        assert_eq!(copies.publish(&mut main, b"obj", 2, &object, OWNER, &mut heard.log()), Ok((3, true)));
    }
    // Both found again after a remount: in step, nothing behind or logged, every block whole on both.
    let (mut ra, mut rb, mut block) = (Room::new(256), Room::new(256), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    assert_eq!((copies.behind(), heard.take()), (0, NOTHING));
    for (name, root) in [(&b"obj"[..], object), (b"dir", dir), (b"one", x)] {
        assert_eq!(main.resolve(name).map(|r| r.1), Ok(root));
        assert_eq!(copies.copy_store().resolve(name).map(|r| r.1), Ok(root));
    }
    assert_eq!((read_object(&mut main, &object), read_object(copies.copy_store(), &object)), (data[0].clone(), data[0].clone()));
    for c in blocks.iter().flatten() { assert_eq!(get(&mut main, c), get(copies.copy_store(), c)); }
}

#[test]
fn a_check_puts_nothing_and_counts_what_the_rebuild_then_puts() {
    use tree::Kind::File;
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let data = noise(110, 60_000);
    let (root, twice);
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        root = object_of(&mut main, &data);
        // A directory that holds the same file twice.
        let f = main.put(Codec::Raw, &noise(111, 700)).unwrap();
        twice = directory(&mut main, &[entry("a", File, 700, f), entry("b", File, 700, f)]);
        for (name, r) in [(&b"big"[..], root), (b"twice", twice)] {
            copies.publish(&mut main, name, 0, &r, OWNER, &mut heard.log()).unwrap();
            copies.copy(&mut main, name, true, OWNER, &mut heard.log()).unwrap();
        }
    }
    let mut blank = Memory::new(1024);
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut blank, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    heard.take();
    // One chunk is in the store already, put by another writer.
    main.put(Codec::Raw, &data[dag::CHUNK..2 * dag::CHUNK]).unwrap();
    let before = (main.stats(), main.device().written, copies.copy_store().device().written);
    // The node and four chunks visited, four of them lacking; nothing put, published, written or logged, twice.
    for _ in 0..2 {
        assert_eq!(copies.rebuild(Some(&mut main), b"big", true, &mut heard.log()), Ok(whole(root, 0, 5, 4, 0, false)));
        assert_eq!((main.stats(), main.device().written, copies.copy_store().device().written), before);
        assert_eq!((main.snapshot(b"big"), heard.take()), (Ok((0, None)), NOTHING));
    }
    // The rebuild puts the four the check counted.
    assert_eq!(copies.rebuild(Some(&mut main), b"big", false, &mut heard.log()), Ok(whole(root, 1, 5, 4, 4, true)));
    assert_eq!(main.stats().blocks, before.0.blocks + 4);
    assert_eq!(read_object(&mut main, &root), data);
    // A block the object holds twice: a check counts each visit; the rebuild puts it once.
    assert_eq!(copies.rebuild(Some(&mut main), b"twice", true, &mut heard.log()), Ok(whole(twice, 0, 3, 3, 0, false)));
    assert_eq!(copies.rebuild(Some(&mut main), b"twice", false, &mut heard.log()), Ok(whole(twice, 1, 3, 2, 2, true)));
    // Now in step: neither is checked again.
    assert_eq!(copies.rebuild(Some(&mut main), b"big", true, &mut heard.log()), Err(Error::Conflict));
}

#[test]
fn a_name_the_copy_holds_incomplete_or_damaged_is_reported_with_its_cid_and_not_published_and_its_blocks_are_freed_by_the_next_collection() {
    let (mut a, mut b) = (Memory::new(2048), Memory::new(2048));
    let data = noise(120, 60_000);
    let chunks: Vec<Cid> = data.chunks(dag::CHUNK).map(Cid::raw).collect();
    let (big, node, older, newer, content, solo);
    {
        let (mut ra, mut rb, mut block) = (Room::new(256), Room::new(256), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        big = object_of(&mut main, &data);
        // A journal of two entries, and a directory of one file.
        let first = main.put(Codec::Raw, &noise(121, 900)).unwrap();
        content = main.put(Codec::Raw, &noise(122, 900)).unwrap();
        older = journal_entry(&mut main, 1, first, None);
        newer = journal_entry(&mut main, 2, content, Some(older));
        solo = main.put(Codec::Raw, &noise(123, 600)).unwrap();
        node = directory(&mut main, &[entry("f", tree::Kind::File, 600, solo)]);
        for (name, root) in [(&b"big"[..], big), (b"log", newer), (b"dir", node)] {
            copies.publish(&mut main, name, 0, &root, OWNER, &mut heard.log()).unwrap();
            copies.copy(&mut main, name, true, OWNER, &mut heard.log()).unwrap();
        }
    }
    // A chunk of `big` damaged on the copy before its mount, which leaves it out of its index; the store's medium lost.
    let lba = block_record(&b, &chunks[2]);
    b.flip(lba + 1, 7);
    let mut blank = Memory::new(2048);
    let (mut ra, mut rb, mut block) = (Room::new(256), Room::new(256), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut blank, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    assert_eq!((copies.copy_store().stats().corrupt, copies.behind()), (1, 0));
    heard.take();
    let stopped = |at: Cid, why: Error, version: u64, visited: u32, lacked: u32, put: u32, root: Cid| Rebuilt { root, version, visited, lacked, put, stopped: Some((at, why)), copied: false };
    // The walk visits the node and three chunks and stops at the one the copy lacks: nothing put by the check.
    assert_eq!(copies.rebuild(Some(&mut main), b"big", true, &mut heard.log()), Ok(stopped(chunks[2], Error::Incomplete, 0, 4, 4, 0, big)));
    assert_eq!((main.stats().blocks, heard.take()), (0, NOTHING));
    // The rebuild puts the node and two chunks, stops there, and publishes nothing.
    assert_eq!(copies.rebuild(Some(&mut main), b"big", false, &mut heard.log()), Ok(stopped(chunks[2], Error::Incomplete, 0, 4, 4, 3, big)));
    assert_eq!(heard.take(), [format!("not rebuilt big Incomplete {}", chunks[2])]);
    assert_eq!((main.snapshot(b"big"), main.stats().blocks), (Ok((0, None)), 3));
    // Damaged on the copy while it is mounted: the journal's older entry, read by the walk before it visits it, and the
    // directory's root, read before anything. Found corrupt at first; the read takes it out of the copy's index, so the
    // next walk finds it lacking.
    for (name, root, at, visited) in [(&b"log"[..], newer, older, 2), (b"dir", node, node, 0)] {
        let lba = block_record(copies.copy_store().device(), &at);
        copies.copy_store().device().flip(lba, 300);
        assert_eq!(copies.rebuild(Some(&mut main), name, true, &mut heard.log()), Ok(stopped(at, Error::Corrupt, 0, visited, visited, 0, root)));
        assert_eq!(copies.rebuild(Some(&mut main), name, false, &mut heard.log()), Ok(stopped(at, Error::Incomplete, 0, visited, visited, visited, root)));
        assert_eq!(heard.take(), [format!("not rebuilt {} Incomplete {at}", String::from_utf8(name.to_vec()).unwrap())]);
        assert_eq!(main.snapshot(name), Ok((0, None)));
    }
    assert_eq!(main.stats().blocks, 3 + 2);
    // Each name stays on the copy as it was.
    assert_eq!(copy_names(&copies, Some(&main), b"").unwrap(), [held("big", 1, big, Standing::OnlyOnCopy), held("dir", 1, node, Standing::OnlyOnCopy), held("log", 1, newer, Standing::OnlyOnCopy)]);
    // What the walks put is retained by nothing: kept for its lease, then freed by the next collection.
    assert_eq!(main.collect().map(|c| c.blocks), Ok(0));
    main.set_time(LEASE_NS);
    assert_eq!(main.collect().map(|c| c.blocks), Ok(5));
    assert_eq!(main.stats().blocks, 0);
}

#[test]
fn a_block_the_copy_lacks_that_the_store_holds_leaves_the_rebuilt_name_behind_until_caught_up() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let data = noise(125, 40_000);
    let chunks: Vec<Cid> = data.chunks(dag::CHUNK).map(Cid::raw).collect();
    let root;
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        root = object_of(&mut main, &data);
        copies.publish(&mut main, b"obj", 0, &root, OWNER, &mut heard.log()).unwrap();
        copies.copy(&mut main, b"obj", true, OWNER, &mut heard.log()).unwrap();
    }
    let lba = block_record(&b, &chunks[0]);
    b.flip(lba, 300);
    let mut blank = Memory::new(1024);
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut blank, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    heard.take();
    // The store holds the chunk the copy lacks, put by another writer: the name is brought back whole into the store,
    // and is behind, so the copy is not said to hold it whole.
    main.put(Codec::Raw, &data[..dag::CHUNK]).unwrap();
    assert_eq!(copies.rebuild(Some(&mut main), b"obj", false, &mut heard.log()), Ok(whole(root, 1, 4, 3, 3, false)));
    assert_eq!(heard.take(), [format!("rebuilt obj 1 {root} 3")]);
    assert_eq!((read_object(&mut main, &root), copies.behind()), (data.clone(), 1));
    // In step by its root; the catch-up puts the chunk on the copy.
    assert_eq!(copy_names(&copies, Some(&main), b"").unwrap(), [held("obj", 1, root, Standing::InStep)]);
    assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(true));
    assert_eq!((heard.take(), copies.behind()), (vec!["copied obj 1 1".to_string()], 0));
    assert_eq!(read_object(copies.copy_store(), &root), data);
}

#[test]
fn a_name_in_step_behind_or_held_by_the_store_is_refused_with_conflict_and_nothing_is_written() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    let (x, y) = (object_of(&mut main, &noise(115, 20_000)), object_of(&mut main, &noise(116, 3000)));
    for name in [&b"same"[..], b"moved", b"gone"] {
        copies.publish(&mut main, name, 0, &x, OWNER, &mut heard.log()).unwrap();
        copies.copy(&mut main, name, true, OWNER, &mut heard.log()).unwrap();
    }
    copies.publish(&mut main, b"plain", 0, &y, OWNER, &mut heard.log()).unwrap();
    // Another root, and a removal, in the store while the copy refused them: both behind.
    copies.copy_store().device().fail_write = true;
    copies.publish(&mut main, b"moved", 1, &y, OWNER, &mut heard.log()).unwrap();
    copies.unpublish(&mut main, b"gone", 1, OWNER, &mut heard.log()).unwrap();
    copies.copy_store().device().fail_write = false;
    heard.take();
    assert_eq!(copy_names(&copies, Some(&main), b"").unwrap(), [held("gone", 1, x, Standing::Behind), held("moved", 1, x, Standing::Behind), held("same", 1, x, Standing::InStep)]);
    let written = (main.device().written, copies.copy_store().device().written);
    // A name the store holds is never overwritten, and a removal never undone: a conflict, checked or not. A name the
    // copy holds no root of is not found; one no store takes is invalid.
    for (name, error) in [("same", Error::Conflict), ("moved", Error::Conflict), ("gone", Error::Conflict), ("plain", Error::NotFound), ("never", Error::NotFound), ("no space", Error::Invalid)] {
        assert_eq!(copies.rebuild(Some(&mut main), name.as_bytes(), true, &mut heard.log()), Err(error), "{name}");
        assert_eq!(heard.take(), NOTHING, "a check is not logged");
        assert_eq!(copies.rebuild(Some(&mut main), name.as_bytes(), false, &mut heard.log()), Err(error), "{name}");
        assert_eq!(heard.take(), [format!("not rebuilt {name} {error:?}")]);
    }
    assert_eq!((main.device().written, copies.copy_store().device().written), written);
    assert_eq!((main.resolve(b"moved"), main.snapshot(b"gone")), (Ok((2, y)), Ok((2, None))));
}

#[test]
fn a_memory_domain_gets_neither_the_copys_names_nor_a_rebuild() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let mut blank = Memory::new(1024);
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        let x = object_of(&mut main, &noise(117, 3000));
        copies.publish(&mut main, b"a", 0, &x, OWNER, &mut heard.log()).unwrap();
        copies.copy(&mut main, b"a", true, OWNER, &mut heard.log()).unwrap();
    }
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut blank, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    heard.take();
    // The copy holds the volume's names alone: in a domain, its names and its rebuild are invalid, as `copy` is.
    let d = main.domain_create(OWNER).unwrap();
    main.set_domain(d).unwrap();
    assert_eq!(copy_names(&copies, Some(&main), b""), Err(Error::Invalid));
    for check in [true, false] { assert_eq!(copies.rebuild(Some(&mut main), b"a", check, &mut heard.log()), Err(Error::Invalid)); }
    assert_eq!((main.snapshot(b"a"), main.stats().names), (Ok((0, None)), 0));
    main.set_domain(VOLUME).unwrap();
    assert_eq!(copies.rebuild(Some(&mut main), b"a", false, &mut heard.log()).map(|r| r.version), Ok(1));
}

#[test]
fn beside_a_store_that_cannot_be_mounted_the_copy_is_read_its_names_listed_a_check_answered_and_a_rebuild_refused_with_device() {
    let (mut a, mut b) = (Memory::new(1024), Memory::new(1024));
    let mut vault = Vault::default();
    let data = [noise(130, 20_000), noise(131, 3000)];
    let (one, two);
    {
        let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount_kept(&mut a, &mut ra, &SEALER, Some(&mut vault)).unwrap();
        assert_eq!(main.key_source(), KEY_KEPT);
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        (one, two) = (object_of(&mut main, &data[0]), object_of(&mut main, &data[1]));
        for (name, root) in [(&b"one"[..], one), (b"two", two)] {
            copies.publish(&mut main, name, 0, &root, OWNER, &mut heard.log()).unwrap();
            copies.copy(&mut main, name, true, OWNER, &mut heard.log()).unwrap();
        }
        // A change the copy did not take: behind once the store mounts again.
        copies.copy_store().device().fail_write = true;
        assert_eq!(copies.publish(&mut main, b"two", 1, &one, OWNER, &mut heard.log()), Ok((2, false)));
        copies.copy_store().device().fail_write = false;
    }
    // Keystore lost the store's key: the store is not mounted, and its medium is never formatted.
    let (mut ra, mut rb, mut block) = (Room::new(128), Room::new(128), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let store_image = a.data.clone();
    assert!(matches!(mount_kept(&mut a, &mut ra, &SEALER, Some(&mut Vault::default())), Err(Error::Kept(_))));
    assert_eq!(a.data, store_image);
    // The copy beside it is read through its gate, shut beside no store even if it was left open: compared with nothing,
    // nothing behind.
    let copy_image = (b.data.clone(), b.written, b.flushes);
    let copy = mount_gated(&mut b, &mut rb, true).unwrap();
    let mut copies = Copies::new(copy, &mut block, no_store(), &mut heard.log());
    assert_eq!((heard.take(), copies.behind()), (NOTHING, 0));
    // Its names listed, each unknown against a store not mounted.
    assert_eq!(copy_names(&copies, None, b""), Ok(vec![held("one", 1, one, Standing::Unknown), held("two", 1, two, Standing::Unknown)]));
    assert_eq!(copy_names(&copies, None, b"one"), Ok(vec![held("two", 1, two, Standing::Unknown)]));
    // A check answered, the store lacking every block: a node and two chunks; a block alone.
    assert_eq!(copies.rebuild(no_store(), b"one", true, &mut heard.log()), Ok(whole(one, 0, 3, 3, 0, false)));
    assert_eq!(copies.rebuild(no_store(), b"two", true, &mut heard.log()), Ok(whole(two, 0, 1, 1, 0, false)));
    assert_eq!(copies.rebuild(no_store(), b"never", true, &mut heard.log()), Err(Error::NotFound));
    // The rebuild waits for a store that mounts.
    assert_eq!(copies.rebuild(no_store(), b"one", false, &mut heard.log()), Err(Error::Device));
    assert_eq!(heard.take(), ["not rebuilt one Device"]);
    // Nothing is written on the copy: its own collection, puts and publications are refused as on a read-only medium.
    assert_eq!(copies.copy_store().collect(), Err(Error::ReadOnly));
    assert_eq!(copies.copy_store().put(Codec::Raw, b"new"), Err(Error::ReadOnly));
    assert_eq!(copies.copy_store().publish(b"three", 0, &one, OWNER), Err(Error::ReadOnly));
    let medium = copies.copy_store().device();
    assert_eq!((&medium.data, medium.written, medium.flushes), (&copy_image.0, copy_image.1, copy_image.2));
    // A blank medium beside it is no copy to read, and is not formatted.
    let mut empty = Memory::new(64);
    assert!(matches!(mount_gated(&mut empty, &mut Room::new(16), false), Err(Error::ReadOnly)));
    assert!(empty.written == 0 && empty.data.iter().all(|&x| x == 0));
    // The store made mountable, its key given back to keystore: the copy is kept in step from now on, its names compared
    // as a mount compares them: the change it did not take is behind, and caught up.
    let mut rc = Room::new(128);
    let mut main = mount_kept(&mut a, &mut rc, &SEALER, Some(&mut vault)).unwrap();
    copies.attach(&mut main, &mut heard.log());
    assert_eq!((copies.behind(), heard.take()), (1, NOTHING));
    assert_eq!(copy_names(&copies, Some(&main), b""), Ok(vec![held("one", 1, one, Standing::InStep), held("two", 1, two, Standing::Behind)]));
    assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(true));
    assert_eq!((heard.take(), copies.copy_store().resolve(b"two")), (vec!["copied two 2 0".to_string()], Ok((2, one))));
    let three = object_of(&mut main, &noise(132, 5000));
    assert_eq!(copies.publish(&mut main, b"one", 1, &three, OWNER, &mut heard.log()), Ok((2, true)));
    assert_eq!(read_object(copies.copy_store(), &three), noise(132, 5000));
}

#[test]
fn the_copys_names_are_listed_16_at_a_time_each_page_after_the_last_name_of_the_one_before() {
    let (mut a, mut b) = (Memory::new(4096), Memory::new(4096));
    let (mut ra, mut rb, mut block) = (Room::with_names(256, 64), Room::with_names(256, 64), Box::new([0u8; BLOCK_MAX]));
    let heard = Heard::default();
    let mut main = mount(&mut a, &mut ra).unwrap();
    let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
    let (x, y) = (main.put(Codec::Raw, &noise(140, 100)).unwrap(), main.put(Codec::Raw, &noise(141, 100)).unwrap());
    let names: Vec<String> = (0..40).map(|k| format!("n{k:02}")).collect();
    for name in &names {
        copies.publish(&mut main, name.as_bytes(), 0, &x, OWNER, &mut heard.log()).unwrap();
        copies.copy(&mut main, name.as_bytes(), true, OWNER, &mut heard.log()).unwrap();
    }
    // Three moved while the copy refused, and three the copy alone holds.
    copies.copy_store().device().fail_write = true;
    for k in [3, 17, 33] { copies.publish(&mut main, names[k].as_bytes(), 1, &y, OWNER, &mut heard.log()).unwrap(); }
    copies.copy_store().device().fail_write = false;
    for k in 0..3 { copies.copy_store().publish(format!("only{k}").as_bytes(), 0, &x, OWNER).unwrap(); }
    let (mut listed, mut pages, mut after) = (Vec::new(), Vec::new(), String::new());
    loop {
        let page = copy_names(&copies, Some(&main), after.as_bytes()).unwrap();
        pages.push(page.len());
        listed.extend(page.iter().cloned());
        match page.last() { Some(last) if page.len() == 16 => after = last.0.clone(), _ => break }
    }
    assert_eq!(pages, [16, 16, 11]);
    let mut expected: Vec<(String, Held)> = names.iter().enumerate().map(|(k, n)| held(n, 1, x, if [3, 17, 33].contains(&k) { Standing::Behind } else { Standing::InStep })).collect();
    expected.extend((0..3).map(|k| held(&format!("only{k}"), 1, x, Standing::OnlyOnCopy)));
    assert_eq!(listed, expected);
    // After a name the copy does not hold: from the next one; past the last: none; a byte no name has: invalid.
    assert_eq!(copy_names(&copies, Some(&main), b"n05x").unwrap()[0].0, "n06");
    assert_eq!(copy_names(&copies, Some(&main), b"only2"), Ok(vec![]));
    assert_eq!(copy_names(&copies, Some(&main), b"n 1"), Err(Error::Invalid));
}

// What the random model holds of the two media: the store's names (version, root; none: removed), the copy's root of
// each name it holds one of, the names behind in order, the blocks the copy lacks since its mount found them damaged;
// and every object made, the blocks under its root as its walk visits them, and every block's bytes. A name the copy
// holds that the store does not hold at all (after its medium was lost, 309-STO-0041) is only on the copy.
#[derive(Default)]
struct Model { names: HashMap<Vec<u8>, (u64, Option<Cid>)>, copied: HashMap<Vec<u8>, Cid>, behind: Vec<Vec<u8>>, lacks: HashSet<Cid>, objects: HashMap<Cid, Vec<Cid>>, data: HashMap<Cid, Vec<u8>> }
impl Model {
    // Whether following `name` to the store's `root` writes on the copy: a new root, a removal, or a block it lacks.
    fn writes(&self, name: &[u8], root: Option<Cid>) -> bool {
        match root {
            None => self.copied.contains_key(name),
            Some(r) => self.copied.get(name) != Some(&r) || self.objects[&r].iter().any(|c| self.lacks.contains(c)),
        }
    }
    fn push(&mut self, name: &[u8]) { if !self.behind.iter().any(|n| n == name) { self.behind.push(name.to_vec()); } }
    // The copy following `name` to `root`, its medium refusing writes or not: whether it took every step.
    fn follow(&mut self, name: &[u8], root: Option<Cid>, fail: bool) -> bool {
        if fail && self.writes(name, root) { self.push(name); return false; }
        match root {
            None => { self.copied.remove(name); }
            Some(r) => { self.copied.insert(name.to_vec(), r); for c in &self.objects[&r] { self.lacks.remove(c); } }
        }
        self.behind.retain(|n| n != name);
        true
    }
    // The names the copy holds in step, in the order of their bytes.
    fn in_step(&self) -> Vec<Vec<u8>> {
        let mut n: Vec<Vec<u8>> = self.copied.iter().filter(|(n, r)| self.names.get(*n).is_some_and(|v| v.1 == Some(**r)) && !self.behind.contains(n)).map(|(n, _)| n.clone()).collect();
        n.sort();
        n
    }
    // How a name the copy holds stands against the store, by their roots.
    fn standing(&self, name: &[u8]) -> Standing {
        match self.names.get(name) {
            None => Standing::OnlyOnCopy,
            Some(v) if v.1 == self.copied.get(name).copied() => Standing::InStep,
            Some(_) => Standing::Behind,
        }
    }
}

// What each medium holds against the model: the names, the names behind, and every block under each live root on the
// store and each copied root on the copy read back whole.
fn matches(main: &mut Store<&mut Memory>, copies: &mut Copies<&mut Memory>, m: &Model, at: &str) {
    for (name, &(v, root)) in &m.names { assert_eq!(main.snapshot(name), Ok((v, root)), "{at}"); }
    for k in 0..4u8 {
        let name = [b'n', b'0' + k];
        assert_eq!(copies.copy_store().snapshot(&name).unwrap().1, m.copied.get(&name[..]).copied(), "{at} n{k}");
        assert_eq!(copies.holds(&name), m.copied.contains_key(&name[..]), "{at}");
    }
    assert_eq!(copies.behind(), m.behind.len(), "{at}");
    // A name not behind is in step, or only on the copy.
    for (n, r) in &m.copied { if !m.behind.contains(n) { assert!(m.names.get(n).is_none_or(|v| v.1 == Some(*r)), "{at}"); } }
    // The copy's names listed, in the order of their bytes, each standing as its roots say (309-STO-0041).
    let listed: Vec<(String, Cid, Standing)> = copy_names(copies, Some(main), b"").unwrap().into_iter().map(|(n, h)| (n, h.root, h.standing)).collect();
    let mut expected: Vec<(String, Cid, Standing)> = m.copied.iter().map(|(n, r)| (String::from_utf8(n.clone()).unwrap(), *r, m.standing(n))).collect();
    expected.sort_by(|x, y| x.0.cmp(&y.0));
    assert_eq!(listed, expected, "{at}");
    for root in m.names.values().filter_map(|v| v.1) {
        for c in &m.objects[&root] { assert_eq!(get(main, c).as_ref(), Ok(&m.data[c]), "{at}"); }
    }
    for root in m.copied.values() {
        for c in m.objects[root].iter().filter(|c| !m.lacks.contains(c)) { assert_eq!(get(copies.copy_store(), c).as_ref(), Ok(&m.data[c]), "{at}"); }
    }
}

// A rebuild of `name`, or a check, against the model: refused unless only the copy holds it; else the walk of the copy's
// root visits each block of it, those the store lacks counted at each visit by a check and once by a rebuild, which puts
// them; the model then holds the name brought back, at version 1. No room in the store publishes nothing.
fn rebuild_against(main: &mut Store<&mut Memory>, copies: &mut Copies<&mut Memory>, m: &mut Model, name: &[u8], check: bool, heard: &Heard, at: &str) -> Result<Rebuilt, Error> {
    let expected = match (m.copied.get(name).copied(), m.names.contains_key(name)) {
        (None, _) => Err(Error::NotFound),
        (Some(_), true) => Err(Error::Conflict),
        (Some(root), false) => {
            let visits = &m.objects[&root];
            let mut lacking: Vec<Cid> = visits.iter().copied().filter(|c| !main.has(c)).collect();
            let each = lacking.len() as u32;
            lacking.sort_by_key(|c| c.to_bytes());
            lacking.dedup();
            let (n, distinct) = (visits.len() as u32, lacking.len() as u32);
            Ok(if check { whole(root, 0, n, each, 0, false) } else { whole(root, 1, n, distinct, distinct, !visits.iter().any(|c| m.lacks.contains(c))) })
        }
    };
    let got = copies.rebuild(Some(main), name, check, &mut heard.log());
    match got {
        Err(Error::Full) if expected.is_ok() => assert_eq!(main.snapshot(name).unwrap().0, 0, "{at}"),
        _ => assert_eq!(got, expected, "{at}"),
    }
    if let (Ok(r), false) = (got, check) { m.names.insert(name.to_vec(), (1, Some(r.root))); }
    got
}

#[test]
fn random_changes_copies_damage_and_remounts_match_a_model_of_both_media() {
    use tree::Kind::File;
    let (mut a, mut b) = (Memory::new(1536), Memory::new(1536));
    let mut seed = 0x51ed_270b_27a4_3c19u64;
    let mut next = |bound: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % bound };
    let mut m = Model::default();
    let mut now = 0u64;
    // What the rounds did, so that the model is known to have gone through each case.
    let (mut copied, mut refused, mut caught, mut repaired, mut at_mount) = (0, 0, 0, 0, 0);
    // The store's medium lost, names brought back from the copy, checks of them, and rebuilds refused (309-STO-0041).
    let (mut lost, mut rebuilt, mut checked, mut conflicts) = (0, 0, 0, 0);
    // A block damaged before the next mount, and on which medium; whether the store's medium was lost before it.
    let mut pending: Option<(Side, Cid)> = None;
    let mut blank = false;
    for round in 0..32 {
        let (mut ra, mut rb, mut block) = (Room::with_names(256, 16).at(now), Room::with_names(256, 16).at(now), Box::new([0u8; BLOCK_MAX]));
        let heard = Heard::default();
        let mut main = mount(&mut a, &mut ra).unwrap();
        let mut copies = copy_of(&mut b, &mut rb, &mut block, &mut main, &heard);
        // The mount's comparison, in the order of the names' bytes; all of them if the copy's mount found damage. A name
        // only the copy holds is left as it is.
        let suspect = matches!(pending, Some((Side::Copy, _)));
        let mut held: Vec<Vec<u8>> = m.copied.keys().cloned().collect();
        held.sort();
        m.behind = held.into_iter().filter(|n| m.names.contains_key(n) && (suspect || m.names[n].1 != Some(m.copied[n]))).collect();
        assert_eq!(copies.behind(), m.behind.len(), "round {round}");
        match pending.take() {
            // The store's mount left the block out of its index: a read takes it from the copy.
            Some((Side::Store, c)) => {
                assert!(!main.has(&c));
                let mut out = vec![0u8; BLOCK_MAX];
                let len = copies.get(&mut main, &c, &mut out, &mut heard.log()).unwrap();
                assert_eq!(out[..len], m.data[&c]);
                assert!(heard.take().contains(&format!("repaired {c} Store")));
                at_mount += 1;
            }
            // The copy's did: each name is caught up, and the one whose root holds it puts it back.
            Some((Side::Copy, c)) => {
                assert!(!copies.copy_store().has(&c));
                while let Some(name) = m.behind.first().cloned() {
                    m.behind.remove(0);
                    let root = m.names[&name].1;
                    assert_eq!(copies.catch_up(&mut main, &mut heard.log()), Some(m.follow(&name, root, false)), "round {round}");
                }
                assert_eq!(copies.catch_up(&mut main, &mut heard.log()), None);
                assert!(m.lacks.is_empty() && copies.copy_store().has(&c));
                at_mount += 1;
            }
            None => {}
        }
        matches(&mut main, &mut copies, &m, &format!("round {round} mounted"));
        heard.take();
        // After a loss, most of the names only the copy holds are checked, or not, and brought back; the others later.
        if std::mem::take(&mut blank) {
            let mut only: Vec<Vec<u8>> = m.copied.keys().filter(|n| !m.names.contains_key(*n)).cloned().collect();
            only.sort();
            for name in &only {
                if next(4) == 0 { continue; }
                let at = format!("round {round} rebuilt {:?}", String::from_utf8_lossy(name));
                if next(2) == 0 && rebuild_against(&mut main, &mut copies, &mut m, name, true, &heard, &at).is_ok() { checked += 1; }
                if rebuild_against(&mut main, &mut copies, &mut m, name, false, &heard, &at).is_ok() { rebuilt += 1; }
                matches(&mut main, &mut copies, &m, &at);
            }
            heard.take();
        }
        for step in 0..100 {
            let at = format!("round {round} step {step}");
            now += next(LEASE_NS / 6);
            main.set_time(now);
            copies.set_time(now);
            // The copy's medium refuses every write for this step.
            let fail = next(4) == 0;
            let name = vec![b'n', b'0' + next(4) as u8];
            let mut pool: Vec<Cid> = m.objects.keys().copied().filter(|r| m.objects[r].iter().all(|c| main.has(c))).collect();
            pool.sort_by_key(|c| c.to_bytes());
            copies.copy_store().device().fail_write = fail;
            let mut repairing = false;
            match next(11) {
                // An object: a block of its own, or a directory of two files that other objects may share.
                0 | 1 => {
                    let mut file = || { let (s, len) = (next(24) as usize, [10, 700, 3000][next(3) as usize]); (noise(s, len), len) };
                    let (one, two) = (file(), file());
                    let made = (|| -> Result<(Cid, Vec<Cid>, Vec<u8>), Error> {
                        let x = main.put(Codec::Raw, &one.0)?;
                        if next(2) == 0 { return Ok((x, vec![x], one.0.clone())); }
                        let y = main.put(Codec::Raw, &two.0)?;
                        m.data.insert(y, two.0.clone());
                        let dir = node(&[entry("x", File, one.1 as u64, x), entry("y", File, two.1 as u64, y)]);
                        Ok((main.put(Codec::DagCbor, &dir)?, vec![x, y], dir))
                    })();
                    match made {
                        Ok((root, mut blocks, bytes)) => {
                            m.data.insert(blocks[0], one.0.clone());
                            m.data.insert(root, bytes);
                            if !blocks.contains(&root) { blocks.push(root); }
                            m.objects.insert(root, blocks);
                        }
                        Err(e) => assert_eq!(e, Error::Full, "{at}"),
                    }
                }
                2 if !pool.is_empty() => {
                    let root = pool[next(pool.len() as u64) as usize];
                    let version = m.names.get(&name).map_or(0, |v| v.0);
                    let follows = m.copied.contains_key(&name);
                    match copies.publish(&mut main, &name, version, &root, OWNER, &mut heard.log()) {
                        Ok((v, reached)) => {
                            assert_eq!(v, version + 1, "{at}");
                            m.names.insert(name.clone(), (v, Some(root)));
                            assert_eq!(reached, follows && m.follow(&name, Some(root), fail), "{at}");
                            copied += reached as usize;
                        }
                        Err(e) => assert!(e == Error::Full || e == Error::Incomplete && !m.objects[&root].iter().all(|c| main.has(c)), "{at}: {e:?}"),
                    }
                }
                3 => if let Some(&(version, Some(_))) = m.names.get(&name) {
                    let follows = m.copied.contains_key(&name);
                    match copies.unpublish(&mut main, &name, version, OWNER, &mut heard.log()) {
                        Ok((v, reached)) => {
                            m.names.insert(name.clone(), (v, None));
                            assert_eq!(reached, follows && m.follow(&name, None, fail), "{at}");
                        }
                        Err(e) => assert_eq!(e, Error::Full, "{at}"),
                    }
                },
                // Two names at once, one of them sometimes removed.
                4 if !pool.is_empty() => {
                    let other = vec![b'n', b'0' + (name[1] - b'0' + 1 + next(3) as u8) % 4];
                    let pair = [name.clone(), other];
                    let roots: Vec<Option<Cid>> = pair.iter().map(|n| {
                        let live = m.names.get(n).is_some_and(|v| v.1.is_some());
                        if live && next(3) == 0 { None } else { Some(pool[next(pool.len() as u64) as usize]) }
                    }).collect();
                    let expected: Vec<u64> = pair.iter().map(|n| m.names.get(n).map_or(0, |v| v.0)).collect();
                    let updates = [0, 1].map(|k| Update { name: &pair[k], expected: expected[k], root: roots[k] });
                    let follows = [0, 1].map(|k| m.copied.contains_key(&pair[k]));
                    let ok = !(fail && (0..2).any(|k| follows[k] && m.writes(&pair[k], roots[k])));
                    match copies.commit(&mut main, &updates, OWNER, &mut heard.log()) {
                        Ok((v, reached)) => {
                            for k in 0..2 {
                                assert_eq!(v[k], expected[k] + 1, "{at}");
                                m.names.insert(pair[k].clone(), (v[k], roots[k]));
                            }
                            for k in (0..2).filter(|&k| follows[k]) { if ok { m.follow(&pair[k], roots[k], false); } else { m.push(&pair[k]); } }
                            assert_eq!(reached, ok && follows.iter().all(|&f| f), "{at}");
                            copied += reached as usize;
                        }
                        Err(e) => assert!(e == Error::Full || e == Error::Incomplete && roots.iter().flatten().any(|r| !m.objects[r].iter().all(|c| main.has(c))), "{at}: {e:?}"),
                    }
                }
                5 => if next(4) != 0 {
                    let got = copies.copy(&mut main, &name, true, OWNER, &mut heard.log());
                    match m.names.get(&name).and_then(|v| v.1) {
                        None => assert_eq!(got, Err(Error::NotFound), "{at}"),
                        Some(root) => {
                            let held = m.copied.contains_key(&name);
                            let ok = m.follow(&name, Some(root), fail);
                            // A name the copy did not hold is not behind for a refused copy.
                            if !ok && !held { m.behind.retain(|n| n != &name); }
                            assert_eq!(got, if ok { Ok(true) } else if held { Ok(false) } else { Err(Error::Device) }, "{at}");
                        }
                    }
                } else {
                    let got = copies.copy(&mut main, &name, false, OWNER, &mut heard.log());
                    if !m.copied.contains_key(&name) { assert_eq!(got, Err(Error::NotFound), "{at}"); }
                    else if fail { assert_eq!(got, Err(Error::Device), "{at}"); }
                    else { assert_eq!(got, Ok(false), "{at}"); m.copied.remove(&name); m.behind.retain(|n| n != &name); }
                },
                6 => {
                    let got = copies.catch_up(&mut main, &mut heard.log());
                    match m.behind.first().cloned() {
                        None => assert_eq!(got, None, "{at}"),
                        Some(n) => {
                            m.behind.remove(0);
                            let root = m.names[&n].1;
                            let ok = m.follow(&n, root, fail);
                            assert_eq!(got, Some(ok), "{at}");
                            caught += ok as usize;
                        }
                    }
                }
                // A block of a name in step damaged on either medium, then repaired from the other: by a read, or by a scrub.
                7 => {
                    copies.copy_store().device().fail_write = false;
                    let names = m.in_step();
                    if !names.is_empty() {
                        let blocks = &m.objects[&m.copied[&names[next(names.len() as u64) as usize]]];
                        let c = blocks[next(blocks.len() as u64) as usize];
                        let side = if next(2) == 0 { Side::Store } else { Side::Copy };
                        let lba = match side {
                            Side::Store => { let lba = block_record(main.device(), &c); main.device().flip(lba, 300); lba }
                            Side::Copy => { let lba = block_record(copies.copy_store().device(), &c); copies.copy_store().device().flip(lba, 300); lba }
                        };
                        if side == Side::Store && next(2) == 0 {
                            let mut out = vec![0u8; BLOCK_MAX];
                            let len = copies.get(&mut main, &c, &mut out, &mut heard.log()).unwrap();
                            assert_eq!(out[..len], m.data[&c], "{at}");
                        } else {
                            let (_, _, found) = scrub_both(&mut copies, &mut main, 1 + next(300), &heard);
                            assert!(found.contains(&(side, lba, Some(c))), "{at}: {found:?}");
                        }
                        let said = heard.0.borrow().clone();
                        assert!(said.contains(&format!("repaired {c} {side:?}")), "{at}: {said:?}");
                        repairing = true;
                        repaired += 1;
                    }
                }
                // Two whole scrubs of both media: what repairs left is collected by the first, the second finds nothing.
                8 => {
                    copies.copy_store().device().fail_write = false;
                    scrub_both(&mut copies, &mut main, 64, &heard);
                    let (mine, theirs, found) = scrub_both(&mut copies, &mut main, 1 + next(500), &heard);
                    assert_eq!((findings(mine), findings(theirs), found), ((0, 0), (0, 0), vec![]), "{at}: {:?}", heard.0.borrow());
                }
                // A name brought back from the copy, or checked: one only the copy holds half the time, else any.
                9 => {
                    let check = next(3) == 0;
                    let mut only: Vec<Vec<u8>> = m.copied.keys().filter(|n| !m.names.contains_key(*n)).cloned().collect();
                    only.sort();
                    let target = if !only.is_empty() && next(2) == 0 { only[next(only.len() as u64) as usize].clone() } else { name.clone() };
                    match rebuild_against(&mut main, &mut copies, &mut m, &target, check, &heard, &at) {
                        Ok(_) if check => checked += 1,
                        Ok(_) => rebuilt += 1,
                        Err(Error::Conflict) => conflicts += 1,
                        Err(_) => {}
                    }
                }
                // A read of any object's block the store holds, through the copies.
                _ => if let Some(&root) = pool.get(next(pool.len().max(1) as u64) as usize) {
                    let mut out = vec![0u8; BLOCK_MAX];
                    for c in &m.objects[&root] { assert_eq!(copies.get(&mut main, c, &mut out, &mut heard.log()).map(|n| out[..n].to_vec()), Ok(m.data[c].clone()), "{at}"); }
                },
            }
            copies.copy_store().device().fail_write = false;
            let said = heard.take();
            refused += said.iter().filter(|l| l.starts_with("behind")).count();
            if !repairing { assert!(!said.iter().any(|l| l.starts_with("repaired") || l.starts_with("not repaired")), "{at}: {said:?}"); }
            matches(&mut main, &mut copies, &m, &at);
        }
        // Before the next mount: what repairs left collected, so the next scrub finds nothing.
        scrub_both(&mut copies, &mut main, 64, &heard);
        let (mine, theirs, _) = scrub_both(&mut copies, &mut main, 64, &heard);
        assert_eq!((findings(mine), findings(theirs)), ((0, 0), (0, 0)), "round {round}");
        // The store's medium lost before the next mount every fourth round, replaced by a blank
        // one: its names go, and the copy keeps its own (309-STO-0041). Else sometimes a block of a name in step damaged
        // before it, on either medium.
        let names = m.in_step();
        if round % 4 == 2 {
            a = Memory::new(1536);
            m.names.clear();
            (lost, blank) = (lost + 1, true);
        } else if !names.is_empty() && next(2) == 0 {
            let blocks = &m.objects[&m.copied[&names[next(names.len() as u64) as usize]]];
            let c = blocks[next(blocks.len() as u64) as usize];
            if next(2) == 0 {
                let lba = block_record(main.device(), &c);
                main.device().flip(lba, 300);
                pending = Some((Side::Store, c));
            } else {
                let lba = block_record(copies.copy_store().device(), &c);
                copies.copy_store().device().flip(lba, 300);
                m.lacks.insert(c);
                pending = Some((Side::Copy, c));
            }
        }
        now += next(2 * LEASE_NS);
    }
    assert!(copied > 15 && refused > 20 && caught > 4 && repaired > 50 && at_mount > 3, "{copied} {refused} {caught} {repaired} {at_mount}");
    assert!(lost >= 2 && rebuilt >= 4 && checked >= 2 && conflicts >= 10, "{lost} {rebuilt} {checked} {conflicts}");
}

/// The medium as the service reads it (blockstore/src/main.rs, `Medium`): up to 128 sectors held, each read planned by
/// `ahead::plan`, its calls to the driver counted (310-STO-0056).
struct Ahead<'m> { medium: &'m mut Memory, held: Vec<u8>, at: u64, count: usize, calls: usize, fetched: usize }
impl<'m> Ahead<'m> {
    const MOST: usize = 128;
    const ROOM: usize = Self::MOST + store::RECORD_SECTORS;
    fn new(medium: &'m mut Memory) -> Self { Ahead { medium, held: vec![0; Self::ROOM * SECTOR], at: 0, count: 0, calls: 0, fetched: 0 } }
    fn fetch(&mut self, lba: u64, take: usize, after: usize) {
        (self.calls, self.fetched) = (self.calls + 1, self.fetched + take);
        let at = lba as usize * SECTOR;
        self.held[after * SECTOR..(after + take) * SECTOR].copy_from_slice(&self.medium.data[at..at + take * SECTOR]);
        (self.at, self.count) = (lba, take);
    }
}
impl Device for Ahead<'_> {
    fn sectors(&self) -> u64 { self.medium.writes.len() as u64 }
    fn writable(&self) -> bool { self.medium.writable }
    fn read(&mut self, lba: u64, out: &mut [u8]) -> bool {
        let n = out.len() / SECTOR;
        match ahead::plan(lba, n, self.at, self.count, self.sectors(), Self::MOST, Self::ROOM) {
            ahead::Plan::Held => {}
            ahead::Plan::Onward { kept, from, take } => {
                let start = (lba - self.at) as usize * SECTOR;
                self.held.copy_within(start..start + kept * SECTOR, 0);
                self.fetch(from, take, kept);
                (self.at, self.count) = (lba, kept + take);
            }
            ahead::Plan::Fresh { take } => self.fetch(lba, take, 0),
            ahead::Plan::Direct => {
                (self.calls, self.fetched, self.count) = (self.calls + 1, self.fetched + n, 0);
                let at = lba as usize * SECTOR;
                out.copy_from_slice(&self.medium.data[at..at + out.len()]);
                return true;
            }
        }
        let start = (lba - self.at) as usize * SECTOR;
        out.copy_from_slice(&self.held[start..start + out.len()]);
        true
    }
    fn write(&mut self, lba: u64, data: &[u8]) -> bool {
        if lba < self.at + self.count as u64 && lba + (data.len() / SECTOR) as u64 > self.at { self.count = 0; }
        Device::write(&mut &mut *self.medium, lba, data)
    }
    fn flush(&mut self) -> bool { Device::flush(&mut &mut *self.medium) }
    fn forget(&mut self) { self.count = 0; }
}

#[test]
fn a_read_is_answered_from_what_is_held_or_reads_on_from_where_it_ends() {
    use ahead::{plan, Plan};
    let plan = |lba, count, at, held, sectors| plan(lba, count, at, held, sectors, 128, 161);
    // 128 sectors held from 100, on a medium of 1000.
    assert_eq!(plan(100, 33, 100, 128, 1000), Plan::Held);
    assert_eq!(plan(195, 33, 100, 128, 1000), Plan::Held, "the last 33 held");
    assert_eq!(plan(199, 33, 100, 128, 1000), Plan::Onward { kept: 29, from: 228, take: 128 });
    assert_eq!(plan(228, 33, 100, 128, 1000), Plan::Fresh { take: 128 }, "where they end: a read ahead from there");
    // Out of sequence a read takes only what it asks; with none held (a pass starting) it reads ahead.
    assert_eq!(plan(99, 33, 100, 128, 1000), Plan::Fresh { take: 33 }, "before them");
    assert_eq!(plan(500, 1, 100, 128, 1000), Plan::Fresh { take: 1 }, "past them");
    assert_eq!(plan(500, 1, 100, 0, 1000), Plan::Fresh { take: 128 }, "nothing held");
    // What is kept and what is read fit the buffer: 40 kept leave room for 121.
    assert_eq!(plan(188, 41, 100, 128, 1000), Plan::Onward { kept: 40, from: 228, take: 121 });
    assert_eq!(ahead::plan(188, 41, 100, 128, 1000, 128, 41), Plan::Onward { kept: 40, from: 228, take: 1 }, "room for one past those kept");
    // Near the medium's end a read ahead holds what is left; a read past the end is read as asked.
    assert_eq!(plan(950, 33, 900, 64, 1000), Plan::Onward { kept: 14, from: 964, take: 36 });
    assert_eq!(plan(980, 33, 0, 0, 1000), Plan::Direct);
    assert_eq!(plan(990, 33, 900, 100, 1000), Plan::Direct, "held to the end, and still short");
}

#[test]
fn a_pass_calls_the_driver_once_per_128_sectors() {
    // 310-STO-0056: a mount used to read again the sectors a window ran past, one call per 99 sectors.
    let sectors = 16384usize;
    let per_pass = (sectors - FIRST as usize).div_ceil(128);
    let mut medium = Memory::new(sectors);
    {
        let mut room = Room::new(4096);
        let mut store = Store::mount(Ahead::new(&mut medium), &SEALER, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0).unwrap();
        // The blank check reads from sector 0, the format writes the superblock, and the pass reads from FIRST.
        assert_eq!(store.device().calls, sectors.div_ceil(128) + per_pass, "a blank medium formatted");
    }
    let mut room = Room::new(4096);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let cids: Vec<Cid> = (0..300usize).map(|k| store.put(Codec::Raw, &block(k, 1 + k * 97 % BLOCK_MAX)).unwrap()).collect();
    drop(store);
    // Mounted again with records across the medium: the superblock's and the roots' read, then each sector once.
    let mut room = Room::new(4096);
    let mut store = Store::mount(Ahead::new(&mut medium), &SEALER, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0).unwrap();
    assert_eq!(store.device().calls, 1 + per_pass, "a store holding 300 blocks mounted");
    assert_eq!(store.device().fetched, 128 + sectors - FIRST as usize);
    assert_eq!(store.stats().blocks, 300);
    for cid in &cids { assert!(store.has(cid)); }
    drop(store);
    // A published tree of 20 files: the mount sizes it from its directory and the files' roots, each read alone.
    let mut room = Room::new(4096);
    let mut store = mount(&mut medium, &mut room).unwrap();
    let files: Vec<Cid> = (0..20).map(|k| object(&mut store, 400 + k, 40_000)).collect();
    let names: Vec<String> = (0..20).map(|k| format!("f{k:02}")).collect();
    let entries: Vec<tree::Entry> = files.iter().zip(&names).map(|(cid, name)| entry(name, tree::Kind::File, 40_000, *cid)).collect();
    let dir = directory(&mut store, &entries);
    assert_eq!(store.publish(b"tree", 0, &dir, OWNER), Ok(1));
    drop(store);
    let mut room = Room::new(4096);
    let mut store = Store::mount(Ahead::new(&mut medium), &SEALER, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0).unwrap();
    let (calls, fetched) = (store.device().calls, store.device().fetched);
    assert_eq!(store.usage(OWNER).retained, 20 * 40_000, "the tree sized at the mount");
    // The directory is read again for each entry (tree.rs's `tour`), and each file's root once: 41 reads.
    assert_eq!(calls, 1 + per_pass + 41, "{calls} calls");
    // Read ahead, they would have taken 41 times 128 sectors more than the pass; alone each takes its record's: the
    // directory's 21 times, and each root, of three links, within a sector's bytes. One, the directory read right after
    // the last file's root, which it follows on the medium, reads on in sequence.
    let most = 21 * record_sectors(node(&entries).len()) + 20 * record_sectors(SECTOR) + 128;
    assert!(fetched - (128 + sectors - 1) <= most, "{fetched} sectors, at most {most} past the pass");
}

#[test]
fn a_sector_with_one_byte_set_anywhere_is_not_blank() {
    for len in [0, 1, 7, 8, 9, 15, 16, SECTOR, 3 * SECTOR + 5] {
        let mut bytes = vec![0u8; len];
        assert!(store::zeros(&bytes), "{len} zeros");
        for at in 0..len {
            for bit in [0x01, 0x80] {
                bytes[at] = bit;
                assert!(!store::zeros(&bytes), "{len} bytes, {bit:#x} at {at}");
                bytes[at] = 0;
            }
        }
    }
}

// The kept index (310-STO-0064): a mount reads it and the records written after it, not the whole medium.

/// What a mount found, as the store's clients see it: its counts and domains, and in each live domain the blocks of
/// `cids` it gives back, its names with their histories, its pins and the owner's usage.
fn snapshot(store: &mut Store<&mut Memory>, cids: &[(u16, Cid)]) -> String {
    let s = store.stats();
    let mut out = format!("{:?}\n", (s.blocks, s.bytes, s.names, s.pins, s.corrupt, s.damaged, s.free, s.capacity));
    let mut domains: Vec<(u16, u16, bool, u64, u16, u64)> = store.domains().map(|d| (d.id, d.owner, d.forgotten, d.until, d.mode as u16, d.limit)).collect();
    domains.sort();
    out += &format!("{domains:?} {:?}\n", store.usage(OWNER));
    let current = store.domain();
    for id in [VOLUME].into_iter().chain(domains.iter().filter(|d| !d.2).map(|d| d.0)) {
        store.set_domain(id).unwrap();
        for (_, cid) in cids.iter().filter(|(d, _)| *d == id) { out += &format!("{id} {cid} {:?}\n", get(store, cid).map(|b| sha256::digest(&b))); }
        let names: Vec<Vec<u8>> = store.names(b"", b"").unwrap().map(|(n, _, _)| n.to_vec()).collect();
        for n in names { out += &format!("{id} {n:?} {:?}\n", store.history(&n).unwrap()); }
        let mut pins: Vec<(u32, Cid, u64)> = store.pins(OWNER).map(|p| (p.id, p.root(), p.size)).collect();
        pins.sort_by_key(|p| p.0);
        out += &format!("{id} {pins:?} {:?}\n", (id != VOLUME).then(|| store.domain_usage(id, OWNER)));
    }
    store.set_domain(current).unwrap();
    out
}

/// The same medium mounted by a full pass: a copy with its roots blank, so no kept index is read.
fn full_snapshot(medium: &Memory, cids: &[(u16, Cid)], room: &dyn Fn() -> Room) -> String {
    let mut full = medium.clone();
    full.data[SECTOR..FIRST as usize * SECTOR].fill(0);
    let mut room = room();
    let mut store = mount(&mut full, &mut room).unwrap();
    assert_eq!(store.mounted(), Mounted::Pass);
    snapshot(&mut store, cids)
}

fn kept_room() -> Room { Room { holes: vec![Extent::EMPTY; 512], ..Room::with_names(96, 32) } }

#[test]
fn a_mount_from_the_kept_index_equals_a_full_mount() {
    let mut medium = Memory::new(2048);
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |bound: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % bound };
    let mut cids: Vec<(u16, Cid)> = Vec::new();
    let (mut now, mut from_index, mut tails, mut keeps) = (0u64, 0, 0, 0);
    for round in 0..24 {
        let at = now;
        let expected = full_snapshot(&medium, &cids, &|| kept_room().at(at));
        let mut room = kept_room().at(now);
        let mut store = mount(&mut medium, &mut room).unwrap();
        match store.mounted() {
            Mounted::Index { tail, .. } => { from_index += 1; tails += tail; }
            Mounted::Pass => {}
            m => panic!("round {round}: {m:?}"),
        }
        assert_eq!(snapshot(&mut store, &cids), expected, "round {round}");
        for step in 0..50 {
            now += next(LEASE_NS / 6);
            store.set_time(now);
            let domain = store.domain();
            let mine: Vec<Cid> = cids.iter().filter(|(d, _)| *d == domain).map(|c| c.1).collect();
            let live: Vec<u16> = store.domains().filter(|d| !d.forgotten).map(|d| d.id).collect();
            match next(16) {
                0..=4 => {
                    let data = block(next(60) as usize, [1, 500, 2500, 7000][next(4) as usize]);
                    match store.put(Codec::Raw, &data) {
                        Ok(cid) => if !cids.contains(&(domain, cid)) { cids.push((domain, cid)) },
                        Err(e) => assert_eq!(e, Error::Full, "round {round} step {step}"),
                    }
                }
                5 | 6 if !mine.is_empty() => {
                    let (cid, name) = (mine[next(mine.len() as u64) as usize], [b'n', b'0' + next(4) as u8]);
                    let (version, _) = store.snapshot(&name).unwrap();
                    match store.publish(&name, version, &cid, OWNER) {
                        Ok(_) | Err(Error::Incomplete | Error::Full | Error::Quota) => {}
                        Err(e) => panic!("round {round} step {step}: {e:?}"),
                    }
                }
                7 if !mine.is_empty() => match store.pin(&mine[next(mine.len() as u64) as usize], OWNER) {
                    Ok(_) | Err(Error::Incomplete | Error::Full | Error::Quota) => {}
                    Err(e) => panic!("round {round} step {step}: {e:?}"),
                },
                8 => { let pin = store.pins(OWNER).map(|p| p.id).next(); if let Some(id) = pin { store.unpin(id, OWNER).unwrap(); } }
                9 if store.domains().count() < 5 => if let Ok(id) = store.domain_create(OWNER) { store.set_domain(id).unwrap(); },
                10 => { let ids = [&[VOLUME][..], &live].concat(); store.set_domain(ids[next(ids.len() as u64) as usize]).unwrap(); }
                11 if !live.is_empty() && next(3) == 0 => {
                    let id = live[next(live.len() as u64) as usize];
                    store.domain_forget(id, OWNER).unwrap();
                    cids.retain(|(d, _)| *d != id);
                }
                12 if !live.is_empty() => store.domain_set_term(live[next(live.len() as u64) as usize], OWNER, 2_000_000_000 + next(1000), store::TermMode::Report).unwrap(),
                13 => match store.collect() { Ok(_) | Err(Error::Incomplete) => {}, Err(e) => panic!("round {round} step {step}: {e:?}") },
                14 | 15 => match store.keep_index() {
                    Ok(kept) => { keeps += 1; assert!(store.index_kept() && kept.parts >= 2, "{kept:?}"); }
                    Err(e) => assert_eq!(e, Error::Full, "round {round} step {step}"),
                },
                _ => {}
            }
        }
        // Most rounds end with a kept index and a few records after it, which the next mount reads after it.
        if next(5) != 0 && store.keep_index().is_ok() {
            for k in 0..next(4) as usize {
                let domain = store.domain();
                if let Ok(cid) = store.put(Codec::Raw, &block(1000 + round * 10 + k, 300 + 900 * k)) { if !cids.contains(&(domain, cid)) { cids.push((domain, cid)); } }
            }
        }
    }
    assert!(from_index >= 12 && tails > 0 && keeps > 20, "{from_index} mounts from the index, {tails} records after it, {keeps} kept");
}

#[test]
fn a_mount_from_the_kept_index_reads_the_index_and_the_records_after_it() {
    let room = || Room { holes: vec![Extent::EMPTY; 512], ..Room::with_names(4096, 64) };
    let mut medium = Memory::new(16384);
    let mut cids = Vec::new();
    let kept;
    {
        let mut room = room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        for k in 0..600 { cids.push((VOLUME, store.put(Codec::Raw, &block(k, 1 + k * 97 % 3000)).unwrap())); }
        for k in 0..20 { store.publish(format!("n{k:02}").as_bytes(), 0, &cids[k].1, OWNER).unwrap(); }
        store.pin(&cids[30].1, OWNER).unwrap();
        kept = store.keep_index().unwrap();
        assert_eq!((kept.blocks, kept.names, kept.pins, kept.generation), (600, 20, 1, 2));
        assert_eq!(store.index_sectors(), (kept.sectors, 0));
        for k in 600..610 { cids.push((VOLUME, store.put(Codec::Raw, &block(k, 2000)).unwrap())); }
        assert_eq!(store.index_sectors(), (kept.sectors, 10 * record_sectors(2000) as u64));
    }
    let mut full = medium.clone();
    full.data[SECTOR..FIRST as usize * SECTOR].fill(0);
    full.reads = 0;
    drop(mount(&mut full, &mut room()).unwrap());
    let expected = full_snapshot(&medium, &cids, &room);
    medium.reads = 0;
    let mut room = room();
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.mounted(), Mounted::Index { generation: 2, parts: kept.parts, tail: 10 });
    // The superblock, both roots at once, each part, and each record after it (a window, then the record): the last
    // window shows the rest of the only run blank. No block is read, and no object walked for its size.
    let reads = store.device().reads;
    assert_eq!(reads, 2 + kept.parts as usize + 2 * 10 + 1);
    assert!(reads * 4 < full.reads, "{reads} reads, a full pass {}", full.reads);
    assert_eq!(store.index_sectors().1, 10 * record_sectors(2000) as u64);
    assert_eq!(snapshot(&mut store, &cids), expected);
}

// Where the record whose write came last begins.
fn last_record(medium: &Memory) -> u64 { medium.order.iter().rev().find(|(_, k)| *k == 'w').unwrap().0 }

#[test]
fn a_record_after_the_index_torn_or_freed_makes_it_a_full_pass() {
    let mut base = Memory::new(512);
    let mut cids = Vec::new();
    {
        let mut room = kept_room();
        let mut store = mount(&mut base, &mut room).unwrap();
        for k in 0..4 { cids.push((VOLUME, store.put(Codec::Raw, &block(k, 1500)).unwrap())); }
        store.keep_index().unwrap();
        cids.push((VOLUME, store.put(Codec::Raw, &block(9, 3000)).unwrap()));
    }
    let after = last_record(&base);
    // A power cut tore it: its first sector blank, the others written. A free marker there instead: freed after it.
    let mut torn = base.clone();
    torn.data[after as usize * SECTOR..(after as usize + 1) * SECTOR].fill(0);
    let mut freed = base.clone();
    let n = record_sectors(3000) as u32;
    let mut marker = [0u8; 48];
    marker[..8].copy_from_slice(b"MIND-DEL");
    marker[8..10].copy_from_slice(&LAYOUT.to_le_bytes());
    marker[12..16].copy_from_slice(&n.to_le_bytes());
    let check = sha256::digest(&marker[..16]);
    marker[16..48].copy_from_slice(&check);
    plant(&mut freed, after, &marker);
    for (mut medium, what) in [(torn, "torn"), (freed, "freed")] {
        let expected = full_snapshot(&medium, &cids, &kept_room);
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        assert_eq!(store.mounted(), Mounted::Refused("A RECORD AFTER IT SAYS IT IS STALE"), "{what}");
        // The full pass after it has finished freeing what the marker covers.
        if what == "torn" { assert_eq!(snapshot(&mut store, &cids), expected, "{what}"); }
        assert!(!store.index_kept());
        drop(store);
        assert_eq!(mount(&mut medium, &mut kept_room()).unwrap().mounted(), Mounted::Pass, "{what}: the root says none");
    }
}

#[test]
fn the_root_says_none_before_anything_is_freed_and_after_a_write_failed() {
    use store::TermMode::Report;
    let cases: [(&str, fn(&mut Store<&mut Memory>)); 6] = [
        ("unpin", |s| { let id = s.pins(OWNER).next().unwrap().id; s.unpin(id, OWNER).unwrap(); }),
        ("collect", |s| { s.collect().unwrap(); }),
        ("forget", |s| { let id = s.domains().next().unwrap().id; s.domain_forget(id, OWNER).unwrap(); }),
        ("term", |s| { let id = s.domains().next().unwrap().id; s.domain_set_term(id, OWNER, 2_000_000_100, Report).unwrap(); }),
        ("failed write", |s| {
            let at = s.device().written + 1;
            s.device().fail_write_at = Some(at);
            assert_eq!(s.put(Codec::Raw, b"lost"), Err(Error::Device));
        }),
        ("failed flush", |s| {
            s.device().fail_flush = true;
            assert_eq!(s.put(Codec::Raw, b"lost"), Err(Error::Device));
            s.device().fail_flush = false;
            s.put(Codec::Raw, b"after").unwrap();
        }),
    ];
    for (what, op) in cases {
        let mut medium = Memory::new(512);
        {
            let mut room = kept_room();
            let mut store = mount(&mut medium, &mut room).unwrap();
            let a = store.put(Codec::Raw, &block(1, 900)).unwrap();
            store.pin(&a, OWNER).unwrap();
            store.publish(b"a", 0, &a, OWNER).unwrap();
            let id = store.domain_create(OWNER).unwrap();
            store.domain_set_term(id, OWNER, 2_000_000_000, Report).unwrap();
            store.keep_index().unwrap();
            store.put(Codec::Raw, b"after the index").unwrap();
            let before = store.device().order.len();
            op(&mut store);
            assert!(!store.index_kept(), "{what}");
            let order = store.device().order[before..].to_vec();
            let root = order.iter().position(|w| w.1 == 'r').unwrap_or_else(|| panic!("{what}: {order:?}"));
            assert!(order[..root].iter().all(|w| w.1 == 'w'), "{what}: nothing freed before the root says none: {order:?}");
            // Right after the write that failed, or after the record whose flush failed.
            if what.starts_with("failed") { assert_eq!(root, (what == "failed flush") as usize, "{what}: {order:?}"); }
        }
        let mut room = kept_room();
        assert_eq!(mount(&mut medium, &mut room).unwrap().mounted(), Mounted::Pass, "{what}");
    }
}

#[test]
fn a_damaged_root_or_part_makes_it_a_full_pass() {
    let mut base = Memory::new(512);
    let mut cids = Vec::new();
    {
        let mut room = kept_room();
        let mut store = mount(&mut base, &mut room).unwrap();
        for k in 0..5 { cids.push((VOLUME, store.put(Codec::Raw, &block(k, 700)).unwrap())); }
        store.publish(b"n", 0, &cids[0].1, OWNER).unwrap();
        let id = store.domain_create(OWNER).unwrap();
        store.set_domain(id).unwrap();
        cids.push((id, store.put(Codec::Raw, &block(7, 700)).unwrap()));
        assert_eq!(store.keep_index().map(|k| k.generation), Ok(2));
        store.put(Codec::Raw, b"between").unwrap();
        assert_eq!(store.keep_index().map(|k| k.generation), Ok(4));
    }
    // The roots: generation 4 names the index in sector 1, generation 3 says none in sector 2.
    let state = |m: &Memory| full_snapshot(m, &cids, &kept_room);
    let parts = find(&base, b"MIND-IDX");
    let damage: [(&str, fn(&mut Memory, &[u64]), Mounted); 4] = [
        ("the newer root", |m, _| m.flip(1, 100), Mounted::Pass),
        ("the root before it", |m, _| m.flip(2, 100), Mounted::Refused("THE ROOT BEFORE IT IS LOST OR DAMAGED")),
        ("the root before it, lost", |m, _| m.data[2 * SECTOR..3 * SECTOR].fill(0), Mounted::Refused("THE ROOT BEFORE IT IS LOST OR DAMAGED")),
        ("every part", |m, parts| for &p in parts { m.flip(p, FRAME + 3) }, Mounted::Refused("A PART DOES NOT OPEN")),
    ];
    for (what, damage, mounted) in damage {
        let mut medium = base.clone();
        damage(&mut medium, &parts);
        let expected = state(&medium);
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        assert_eq!(store.mounted(), mounted, "{what}");
        assert_eq!(snapshot(&mut store, &cids), expected, "{what}");
        drop(store);
        // The next mount reads every record too, and a kept index then goes over the damaged root.
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        assert_eq!(store.mounted(), Mounted::Pass, "{what}");
        store.keep_index().unwrap();
        drop(store);
        let mut room = kept_room();
        assert!(matches!(mount(&mut medium, &mut room).unwrap().mounted(), Mounted::Index { .. }), "{what}");
    }
}

#[test]
fn a_drive_that_refuses_flushes_keeps_no_index() {
    let mut medium = Memory::new(256);
    {
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        store.put(Codec::Raw, b"kept").unwrap();
        store.keep_index().unwrap();
    }
    (medium.fail_flush, medium.refuse_flush) = (true, true);
    let mut room = kept_room();
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.mounted(), Mounted::Refused("ITS DRIVE REFUSES FLUSHES"));
    assert_eq!(store.keep_index(), Err(Error::Invalid));
    store.put(Codec::Raw, b"written").unwrap();
    drop(store);
    (medium.fail_flush, medium.refuse_flush) = (false, false);
    assert_eq!(mount(&mut medium, &mut kept_room()).unwrap().mounted(), Mounted::Pass);
}

#[test]
fn a_block_put_again_after_its_kept_copy_was_found_damaged_is_read_from_its_new_place() {
    let mut medium = Memory::new(256);
    let a = block(3, 2000);
    let cid;
    {
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        cid = store.put(Codec::Raw, &a).unwrap();
        store.keep_index().unwrap();
        let at = FIRST + 1;
        store.device().flip(at, 100);
        assert_eq!(get(&mut store, &cid), Err(Error::Corrupt));
        assert_eq!(store.put(Codec::Raw, &a), Ok(cid));
    }
    let mut room = kept_room();
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert!(matches!(store.mounted(), Mounted::Index { tail: 1, .. }));
    assert_eq!(get(&mut store, &cid), Ok(a));
}

// The work after the medium of the cut test is set up: each record it writes acknowledged in `acked`.
fn cut_script(store: &mut Store<&mut Memory>, acked: &mut Vec<(u16, Cid)>) {
    fn put(store: &mut Store<&mut Memory>, acked: &mut Vec<(u16, Cid)>, k: usize) {
        if let Ok(cid) = store.put(Codec::Raw, &block(k, 600 + 700 * (k % 3))) { acked.push((store.domain(), cid)); }
    }
    put(store, acked, 20);
    put(store, acked, 21);
    let _ = store.publish(b"n1", 0, &acked[0].1, OWNER);
    let _ = store.keep_index();
    put(store, acked, 22);
    let pin = store.pins(OWNER).map(|p| p.id).next();
    if let Some(id) = pin { let _ = store.unpin(id, OWNER); }
    put(store, acked, 23);
    let _ = store.keep_index();
    let _ = store.collect();
    put(store, acked, 24);
    let _ = store.keep_index();
    let live = store.domains().find(|d| !d.forgotten).map(|d| d.id);
    if let Some(id) = live {
        if store.domain_forget(id, OWNER).is_ok() { acked.retain(|(d, _)| *d != id); }
    }
    put(store, acked, 25);
    let _ = store.keep_index();
}

#[test]
fn a_cut_at_any_write_while_an_index_is_kept_or_read_loses_nothing_acknowledged() {
    let mut base = Memory::new(768);
    base.cache = Some(Vec::new());
    let mut setup = Vec::new();
    {
        let mut room = kept_room();
        let mut store = mount(&mut base, &mut room).unwrap();
        for k in 0..6 { setup.push((VOLUME, store.put(Codec::Raw, &block(k, 1200)).unwrap())); }
        store.publish(b"n0", 0, &setup[0].1, OWNER).unwrap();
        store.pin(&setup[1].1, OWNER).unwrap();
        let id = store.domain_create(OWNER).unwrap();
        store.set_domain(id).unwrap();
        setup.push((id, store.put(Codec::Raw, &block(10, 900)).unwrap()));
        store.set_domain(VOLUME).unwrap();
        store.keep_index().unwrap();
    }
    let mut all = setup.clone();
    let total = {
        let mut medium = base.clone();
        let before = medium.ops;
        let mut acked = Vec::new();
        {
            let mut room = kept_room();
            let mut store = mount(&mut medium, &mut room).unwrap();
            cut_script(&mut store, &mut acked);
        }
        all.extend(acked.iter().filter(|c| !all.contains(c)).copied().collect::<Vec<_>>());
        medium.ops - before
    };
    assert!(total > 40, "{total} writes and flushes");
    let mut from_index = 0;
    // Every write before the cut is on the medium, or of those since the last flush none, only the first, all but the
    // first, or some at random.
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut coin = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % 2 == 0 };
    for (n, lost) in (0..=total).flat_map(|n| (0..8).map(move |lost| (n, lost))) {
        let mut medium = base.clone();
        medium.stop_after = Some(medium.ops + n);
        let mut acked = setup.clone();
        {
            let mut room = kept_room();
            let mut store = mount(&mut medium, &mut room).unwrap();
            cut_script(&mut store, &mut acked);
        }
        medium.stop_after = None;
        medium.cut_cache(|k| match lost { 0 => true, 1 => false, 2 => k == 0, 3 => k > 0, _ => coin() });
        let expected = full_snapshot(&medium, &all, &kept_room);
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        if matches!(store.mounted(), Mounted::Index { .. }) { from_index += 1; }
        assert!(!matches!(store.mounted(), Mounted::Refused(_)), "cut after {n}, {lost}: {:?}", store.mounted());
        assert_eq!(snapshot(&mut store, &all), expected, "cut after {n}, {lost}");
        for (domain, cid) in &acked {
            // A forget the cut answered with an error may have written its tombstone: forgotten from there on.
            if store.set_domain(*domain).is_err() { assert_ne!(*domain, VOLUME); continue; }
            assert!(get(&mut store, cid).is_ok(), "cut after {n}, {lost}: {cid} acknowledged and lost");
        }
    }
    assert!(from_index >= 80, "{from_index} of {} mounts from the index", 8 * (total + 1));
}

#[test]
fn a_list_of_runs_that_left_one_out_says_so_until_a_pass_finds_every_run() {
    let mut medium = Memory::new(256);
    let mut room = Room { holes: vec![Extent::EMPTY; 2], ..kept_room() };
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert!(store.runs_whole());
    // Kept and loose blocks in turn: once the loose ones go, three runs lie between and after the kept ones.
    for k in 0..3u8 {
        let kept = store.put(Codec::Raw, &[b'k', k]).unwrap();
        store.publish(&[b'n', b'0' + k], 0, &kept, OWNER).unwrap();
        store.put(Codec::Raw, &[b'l', k]).unwrap();
    }
    store.set_time(LEASE_NS + 1);
    store.collect().unwrap();
    assert!(!store.runs_whole());
    drop(store);
    // A list long enough again: the mount's full pass finds every run.
    let mut room = kept_room().at(LEASE_NS + 1);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.mounted(), Mounted::Pass);
    assert!(store.runs_whole());
}

extern crate alloc;
#[path = "../updater/src/kept.rs"]
mod kept;

// A directory can still name a blob after the store has rejected its damaged record (100005-UPD-0064).
#[test]
fn retained_payload_missing_after_a_mount() {
    fn payload(store: &mut impl dag::Blocks, data: &[u8]) -> kept::Blob {
        let mut builder = Box::new(dag::Builder::new());
        builder.write(store, data).unwrap();
        let (cid, size) = builder.finish(store).unwrap();
        kept::Blob { cid, size, digest: sha256::digest(data) }
    }
    let release = |version| kept::Release {
        keys_file: b"keys", channel: "stable", channel_file: b"channel", version,
        arch: "aarch64", manifest: b"fixture", signature: &[7; 64],
    };
    for len in [100, dag::CHUNK * 3 + 123] {
        for lost_again in [false, true] {
            let mut medium = Memory::new(4096);
            let mut buffer = Box::new([0u8; dag::CHUNK]);
            let mut builder = Box::new(dag::Builder::new());
            let input: Vec<_> = (0..len).map(|i| ((i * 17 + i / dag::CHUNK) % 251) as u8).collect();
            let (at, damaged, good, previous, old, old_pin, new);
            {
                let mut room = Room::new(256);
                let mut s = mount(&mut medium, &mut room).unwrap();
                at = s.stats().used;
                damaged = payload(&mut s, &input);
                good = payload(&mut s, b"surviving");
                let healthy = kept::put(&mut s, &mut builder, &release(127), &[good], &mut buffer).unwrap();
                old = kept::put(&mut s, &mut builder, &release(128), &[damaged], &mut buffer).unwrap();
                previous = s.pin(&healthy, OWNER).unwrap();
                old_pin = s.pin(&old, OWNER).unwrap();
            }
            medium.flip(at, 100);
            {
                let mut room = Room::new(256);
                let mut s = mount(&mut medium, &mut room).unwrap();
                assert_eq!(s.stats().corrupt, 1);
                let mut listed = Vec::new();
                kept::blobs(&mut s, &old, &mut buffer, &mut 1000, |b| listed.push(b)).unwrap();
                assert_eq!(listed, [damaged]);
                listed.push(good);
                let (mut attempts, mut reads) = (0, Vec::new());
                new = kept::pin_with_retry(&mut s, &mut listed, true, |s, blobs| {
                    attempts += 1;
                    assert_eq!(s.pins(OWNER).count(), 2);
                    let root = kept::put(s, &mut builder, &release(129), blobs, &mut buffer).unwrap();
                    s.pin(&root, OWNER).map(|_| root)
                }, |e| *e == Error::Incomplete, |s, i| {
                    reads.push(i);
                    // Model a second loss by returning the CID while its record remains absent.
                    Ok(match i {
                        0 if lost_again => damaged,
                        0 => payload(s, &input),
                        1 => payload(s, b"surviving"),
                        _ => unreachable!(),
                    })
                });
                assert_eq!(attempts, 2);
                assert_eq!(reads, [0, 1]);
                assert_eq!(listed, [damaged, good]);
            }
            let mut room = Room::new(256);
            let mut s = mount(&mut medium, &mut room).unwrap();
            assert!(s.pins(OWNER).any(|p| p.id == old_pin && p.root() == old));
            let healthy = s.pins(OWNER).find(|p| p.id == previous).unwrap().root();
            assert_eq!(s.pins(OWNER).count(), if lost_again { 2 } else { 3 });
            for (root, version) in [(healthy, 127), (old, 128)].into_iter().chain(new.map(|root| (root, 129))) {
                assert!(s.pins(OWNER).any(|p| p.root() == root));
                assert_eq!(kept::version(&mut s, &root, "aarch64", &mut buffer), Ok(version));
                let walk = s.walk(&root, |s, c| if s.has(c) { Ok(()) } else { Err(dag::Error::NotFound) });
                if lost_again && root == old {
                    assert_eq!(walk, Err(Error::Incomplete));
                    continue;
                }
                walk.unwrap();
                let mut found = Vec::new();
                kept::blobs(&mut s, &root, &mut buffer, &mut 1000, |b| found.push(b)).unwrap();
                assert_eq!(found.contains(&damaged), version != 127);
                assert_eq!(found.contains(&good), version != 128);
                for blob in found {
                    let mut bytes = vec![0; blob.size as usize];
                    let mut offset = 0;
                    while offset < bytes.len() {
                        let n = dag::read_at(&mut s, &blob.cid, offset as u64, &mut bytes[offset..], &mut buffer).unwrap();
                        assert_ne!(n, 0);
                        offset += n;
                    }
                    assert_eq!(sha256::digest(&bytes), blob.digest);
                }
            }
            if lost_again { assert_eq!(new, Err(Error::Incomplete)); } else { new.unwrap(); }
        }
    }
}

// The POCO's store at the medium's end (100005-STO-0066): a release retained, a second one, then the first let go and a
// third put where a collection made room, each pinned.
fn release(seed: usize) -> Vec<u8> { (0..40000).map(|i| (i * 31 + i / BLOCK_MAX * 5 + seed * 7 + 1) as u8).collect() }

// Release `seed` put, three chunks and a root: 82 sectors.
fn put_release(store: &mut Store<&mut Memory>, seed: usize) -> Option<Cid> {
    let mut builder = Box::new(dag::Builder::new());
    builder.write(store, &release(seed)).ok()?;
    builder.finish(store).ok().map(|(root, _)| root)
}

// A medium nearly full of releases 1 and 2, pinned as 1 and 2, their leases over.
fn nearly_full() -> Memory {
    let mut medium = Memory::new(209 + FIRST as usize);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    for seed in 1..=2 {
        let root = put_release(&mut store, seed).unwrap();
        assert_eq!(store.pin(&root, OWNER), Ok(seed as u32));
    }
    medium
}

// Lets release 1 go and puts and pins release 3: its first chunk goes to the medium's end, the next finds no room there
// and a collection frees release 1 for it. Its root, once the pin is answered.
fn reuse(medium: &mut Memory) -> Option<Cid> {
    let mut room = Room::new(64);
    let mut store = mount(medium, &mut room).unwrap();
    store.set_time(2 * LEASE_NS);
    store.unpin(1, OWNER).ok()?;
    let root = put_release(&mut store, 3)?;
    assert_eq!(store.pin(&root, OWNER).ok()?, 3);
    Some(root)
}

// What a mount of `medium` finds: its counts, its places, and the pins that are not whole, each with the block it lacks.
fn found(medium: &mut Memory) -> (u32, u64, Vec<Damage>, Vec<(u32, Cid)>) {
    let mut room = Room::new(64);
    let mut store = mount(medium, &mut room).unwrap();
    let mut lacking = Vec::new();
    let count = store.incomplete(&mut |holder, cid| match holder { Holder::Pin { id, .. } => lacking.push((*id, cid.unwrap())), other => panic!("{other:?}") }).unwrap();
    assert_eq!(count, lacking.len());
    let stats = store.stats();
    (stats.corrupt, stats.damaged, store.places().to_vec(), lacking)
}

#[test]
fn a_stop_at_any_write_torn_anywhere_leaves_one_record_at_most_and_no_damaged_sector() {
    let (full, mut steps) = (nearly_full(), nearly_full());
    // The mount writes nothing, so the counts are the reuse's own.
    let mut whole = full.clone();
    whole.ops = 0;
    reuse(&mut whole).unwrap();
    let ops = whole.ops;
    let (mut stops, mut partial) = (0, 0);
    for n in 0..ops {
        for torn in [0, 1, 2, 16, 32] {
            let mut cut = full.clone();
            (cut.ops, cut.stop_after, cut.torn) = (0, Some(n), torn);
            let pinned = reuse(&mut cut);
            cut.stop_after = None;
            let (corrupt, damaged, places, lacking) = found(&mut cut);
            assert!(corrupt <= 1 && damaged == 0, "stop after {n}, {torn} sectors: {places:?}");
            assert_eq!(places.len(), corrupt as usize);
            assert!(places.iter().all(|d| d.record && d.blank as usize == d.sectors as usize - torn), "{places:?}");
            assert_eq!((pinned, lacking), (None, vec![]), "stop after {n}: what was acknowledged is whole");
            stops += 1;
            partial += corrupt;
        }
    }
    println!("{stops} stops over {ops} writes and flushes: {partial} left one record its write had not finished");
    assert!(partial > 0);
    steps.ops = 0;
    assert_eq!(found(&mut steps), (0, 0, vec![], vec![]));
}

#[test]
fn a_write_the_drive_lost_though_it_answered_done_is_placed_and_the_pin_that_lacks_it_named() {
    let full = nearly_full();
    let mut whole = full.clone();
    whole.written = 0;
    let root = reuse(&mut whole).unwrap();
    let writes = whole.written;
    let (mut refused, mut silent, mut records, mut sectors) = (0, 0, 0, 0);
    for n in 1..=writes {
        for kept in [0, 1, 2, 14, 31, 32] {
            let mut lossy = full.clone();
            (lossy.written, lossy.lose) = (0, Some((n, kept)));
            // The root is read when it is pinned, so a loss there refuses the pin; the store cannot tell another.
            let pinned = reuse(&mut lossy);
            assert!(pinned.is_none_or(|r| r == root));
            refused += pinned.is_none() as u32;
            lossy.lose = None;
            let (corrupt, damaged, places, lacking) = found(&mut lossy);
            // One write lost is one place at most.
            assert!(places.len() <= 1, "write {n}, {kept} sectors: {places:?}");
            assert_eq!(places.iter().filter(|d| d.record).count(), corrupt as usize);
            assert_eq!(places.iter().filter(|d| !d.record).map(|d| d.sectors as u64).sum::<u64>(), damaged);
            records += corrupt;
            sectors += (damaged > 0) as u32;
            if pinned.is_none() { assert_eq!(lacking, [], "write {n}, {kept} sectors: the pin was refused"); }
            if lacking.is_empty() { continue; }
            // Release 3 lacks a block though its pin was acknowledged; the medium says where, unless nothing of the write
            // reached it.
            assert_eq!(lacking.len(), 1);
            assert_eq!(lacking[0].0, 3);
            if places.is_empty() { silent += 1; assert_eq!(kept, 0, "write {n}"); }
            // The same bytes put again make it whole, and the next collection frees the damaged record.
            let mut room = Room::new(64);
            let mut store = mount(&mut lossy, &mut room).unwrap();
            store.set_time(4 * LEASE_NS);
            assert_eq!(store.collect(), Err(Error::Incomplete));
            store.unpin(2, OWNER).unwrap();
            assert_eq!(put_release(&mut store, 3), Some(root));
            assert_eq!(read_object(&mut store, &root), release(3));
            assert_eq!(store.incomplete(&mut |_, _| ()), Ok(0));
            store.collect().unwrap();
            assert_eq!(store.stats().corrupt, 0);
        }
    }
    println!("{writes} writes, each lost after 0 to 32 sectors: {refused} refused the pin, {records} left a record not whole, {sectors} left sectors of no record, {silent} left no trace but the pin");
    assert!(refused > 0 && silent > 0 && records > 0 && sectors > 0);
}

#[test]
fn a_mount_places_the_damage_it_meets_and_names_the_versions_that_lack_a_block() {
    let mut medium = Memory::new(1024);
    let (root, lone);
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        root = put_release(&mut store, 5).unwrap();
        store.publish(b"obj", 0, &root, OWNER).unwrap();
        lone = store.put(Codec::Raw, &block(6, 700)).unwrap();
        store.publish(b"lone", 0, &lone, OWNER).unwrap();
        assert_eq!(store.places(), []);
        assert_eq!(store.incomplete(&mut |_, _| panic!("whole")), Ok(0));
    }
    // A byte changed in the second chunk's record: whole as it lies, so no blank sector ends it. The frame of the first
    // chunk's: 33 sectors of no record, one place.
    medium.flip(FIRST + 33, 100);
    medium.flip(FIRST, 2);
    let mut room = Room::new(64);
    let mut store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.places(), [Damage { lba: FIRST, sectors: 33, blank: 0, record: false }, Damage { lba: FIRST + 33, sectors: 33, blank: 0, record: true }]);
    assert_eq!((store.stats().corrupt, store.stats().damaged), (1, 33));
    let mut told = Vec::new();
    assert_eq!(store.incomplete(&mut |holder, cid| told.push((*holder, cid))), Ok(1));
    let Holder::Name { name, len, version, domain } = told[0].0 else { panic!("{told:?}") };
    assert_eq!((&name[..len], version, domain), (&b"obj"[..], 1, VOLUME));
    assert_eq!(told[0].1, Some(Cid::raw(&release(5)[..BLOCK_MAX])), "the first block its walk misses");
    assert_eq!(get(&mut store, &lone).unwrap(), block(6, 700));
}

#[test]
fn a_mount_remembers_the_first_places_only_and_counts_them_all() {
    let mut medium = Memory::new(1024);
    let count = PLACES + 4;
    {
        let mut room = Room::new(64);
        let mut store = mount(&mut medium, &mut room).unwrap();
        for k in 0..count { store.put(Codec::Raw, &block(k, 700)).unwrap(); }
    }
    let n = record_sectors(700) as u64;
    for k in 0..count as u64 { medium.flip(FIRST + k * n, 100); }
    let mut room = Room::new(64);
    let store = mount(&mut medium, &mut room).unwrap();
    assert_eq!(store.stats().corrupt as usize, count);
    let first: Vec<Damage> = (0..PLACES as u64).map(|k| Damage { lba: FIRST + k * n, sectors: n as u32, blank: 0, record: true }).collect();
    assert_eq!(store.places(), first);
}

// What a mount of `medium` says of its damage: its counts, its places in order, and what lacks a block.
fn damage(medium: &mut Memory, wanted: fn(Mounted) -> bool) -> (u32, u64, Vec<(u64, u32, u32, bool)>, Vec<(Holder, Option<Cid>)>) {
    let mut room = kept_room();
    let mut store = mount(medium, &mut room).unwrap();
    assert!(wanted(store.mounted()), "{:?}", store.mounted());
    let (stats, mut places, mut told) = (store.stats(), store.places().iter().map(|d| (d.lba, d.sectors, d.blank, d.record)).collect::<Vec<_>>(), Vec::new());
    places.sort();
    store.incomplete(&mut |holder, cid| told.push((*holder, cid))).unwrap();
    (stats.corrupt, stats.damaged, places, told)
}

// 310-STO-0064 with 100005-STO-0066: a mount from the kept index says of the damage what a full pass says.
#[test]
fn a_mount_from_the_kept_index_names_the_damage_met_before_it_after_it_and_by_a_read() {
    let index = |m| matches!(m, Mounted::Index { .. });
    // The mount from the index, and one of the same medium by a full pass.
    let both = |medium: &mut Memory| {
        let mut full = medium.clone();
        full.data[SECTOR..FIRST as usize * SECTOR].fill(0);
        let named = damage(medium, index);
        assert_eq!(named, damage(&mut full, |m| m == Mounted::Pass));
        named
    };
    let mut medium = Memory::new(1024);
    let lone_at;
    {
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        let root = put_release(&mut store, 5).unwrap();
        store.publish(b"obj", 0, &root, OWNER).unwrap();
        lone_at = store.stats().used;
        let lone = store.put(Codec::Raw, &block(6, 700)).unwrap();
        store.publish(b"lone", 0, &lone, OWNER).unwrap();
    }
    medium.flip(FIRST, 2);
    medium.flip(FIRST + 33, 100);
    let frame = (FIRST, 33, 0, false);
    let chunk = (FIRST + 33, 33, 0, true);
    // Kept with the damage met by a full pass.
    {
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        store.keep_index().unwrap();
    }
    let (corrupt, damaged, places, told) = both(&mut medium);
    assert_eq!((corrupt, damaged, &places[..]), (1, 33, &[frame, chunk][..]));
    assert_eq!(told.len(), 1);
    // A write after the index cut after two of its sectors.
    let torn_at;
    {
        let mut cut = medium.clone();
        let mut room = kept_room();
        let mut store = mount(&mut cut, &mut room).unwrap();
        torn_at = store.stats().used;
        store.device().stop_after = Some(store.device().ops);
        store.device().torn = 2;
        assert_eq!(store.put(Codec::Raw, &block(7, 3000)), Err(Error::Device));
        drop(store);
        (medium.data, medium.writes) = (cut.data, cut.writes);
    }
    let n = record_sectors(3000) as u32;
    let (corrupt, damaged, places, _) = both(&mut medium);
    let torn = places.iter().copied().find(|d| *d != frame && *d != chunk).unwrap();
    assert_eq!((corrupt, damaged, places.len(), torn.1, torn.2, torn.3), (2, 33, 3, n, n - 2, true), "past {torn_at}: {places:?}");
    // One the index holds as whole, found by a read, then kept.
    medium.flip(lone_at, 100);
    {
        let mut room = kept_room();
        let mut store = mount(&mut medium, &mut room).unwrap();
        assert!(index(store.mounted()));
        assert_eq!(store.places().len(), 3);
        assert_eq!(get(&mut store, &Cid::raw(&block(6, 700))), Err(Error::Corrupt));
        assert_eq!(store.places().last(), Some(&Damage { lba: lone_at, sectors: record_sectors(700) as u32, blank: 0, record: true }));
        store.keep_index().unwrap();
    }
    let (corrupt, damaged, places, told) = both(&mut medium);
    assert_eq!((corrupt, damaged, places.len(), told.len()), (3, 33, 4, 2));
    // What was lost put again: a collection frees the damaged records, and only the sectors of no record stay.
    {
        let mut room = kept_room().at(LEASE_NS + 1);
        let mut store = mount(&mut medium, &mut room).unwrap();
        put_release(&mut store, 5).unwrap();
        store.put(Codec::Raw, &block(6, 700)).unwrap();
        store.collect().unwrap();
        assert_eq!(store.places(), [Damage { lba: FIRST, sectors: 33, blank: 0, record: false }]);
        store.keep_index().unwrap();
    }
    assert_eq!(both(&mut medium), (0, 33, vec![frame], vec![]));
}

/// What the store's clients hold in it: the live domains with their terms, and in each the names with their histories
/// and the pins, every block of them read.
fn holds(store: &mut Store<&mut Memory>) -> String {
    let mut domains: Vec<(u16, u64, u16)> = store.domains().filter(|d| !d.forgotten).map(|d| (d.id, d.until, d.mode as u16)).collect();
    domains.sort();
    let mut out = format!("{domains:?}\n");
    let current = store.domain();
    for id in [VOLUME].into_iter().chain(domains.iter().map(|d| d.0)) {
        store.set_domain(id).unwrap();
        let mut roots = Vec::new();
        let names: Vec<Vec<u8>> = store.names(b"", b"").unwrap().map(|(n, _, _)| n.to_vec()).collect();
        for n in names {
            let history = store.history(&n).unwrap().to_vec();
            roots.extend(history.iter().filter_map(|v| v.root()));
            out += &format!("{id} {n:?} {history:?}\n");
        }
        let mut pins: Vec<(u32, Cid)> = store.pins(OWNER).map(|p| (p.id, p.root())).collect();
        pins.sort_by_key(|p| p.0);
        roots.extend(pins.iter().map(|p| p.1));
        out += &format!("{id} {pins:?}\n");
        for root in roots { assert!(get(store, &root).is_ok(), "{id} {root} is held and does not read"); }
    }
    store.set_domain(current).unwrap();
    out
}

/// A few operations of each kind on `medium` after a mount, the same for the same `seed`, until the device stops. What the
/// clients hold after the mount and after each one that ended, with the device's writes and flushes by then.
fn holds_after_each(medium: &mut Memory, seed: u64, now: u64) -> Vec<(usize, String)> {
    let mut seed = seed;
    let mut next = |bound: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % bound };
    let mut room = kept_room().at(now);
    let Ok(mut store) = mount(medium, &mut room) else { return Vec::new() };
    let mut after = vec![(store.device().ops, holds(&mut store))];
    let mut cids: Vec<(u16, Cid)> = Vec::new();
    for _ in 0..16 {
        let domain = store.domain();
        let mine: Vec<Cid> = cids.iter().filter(|(d, _)| *d == domain).map(|c| c.1).collect();
        let live: Vec<u16> = store.domains().filter(|d| !d.forgotten).map(|d| d.id).collect();
        let (kind, pick, name) = (next(18), next(1 << 20) as usize, [b'n', b'0' + next(4) as u8]);
        let done = match kind {
            0..=3 => store.put(Codec::Raw, &block(pick % 60, [1, 500, 2500, 7000][pick / 60 % 4])).map(|cid| cids.push((domain, cid))),
            4..=6 if !mine.is_empty() => { let (version, _) = store.snapshot(&name).unwrap(); store.publish(&name, version, &mine[pick % mine.len()], OWNER).map(|_| ()) }
            7 => { let (version, root) = store.snapshot(&name).unwrap(); if root.is_some() { store.unpublish(&name, version, OWNER).map(|_| ()) } else { Ok(()) } }
            8 if !mine.is_empty() => {
                let versions = [b"n0", b"n1"].map(|n| store.snapshot(n).unwrap().0);
                let root = mine[pick % mine.len()];
                store.commit(&[Update { name: b"n0", expected: versions[0], root: Some(root) }, Update { name: b"n1", expected: versions[1], root: Some(root) }], OWNER).map(|_| ())
            }
            9 | 10 if !mine.is_empty() => store.pin(&mine[pick % mine.len()], OWNER).map(|_| ()),
            11 => { let pin = store.pins(OWNER).map(|p| p.id).next(); pin.map_or(Ok(()), |id| store.unpin(id, OWNER)) }
            12 if store.domains().count() < 5 => store.domain_create(OWNER).map(|id| store.set_domain(id).unwrap()),
            13 if !live.is_empty() && pick % 3 == 0 => store.domain_forget(live[pick / 3 % live.len()], OWNER).map(|()| if store.domain() != domain { cids.retain(|c| c.0 != domain) }),
            14 if !live.is_empty() => store.domain_set_term(live[pick % live.len()], OWNER, 2_000_000_000 + (pick % 1000) as u64, store::TermMode::Report),
            15 => { store.set_time(now + LEASE_NS + 1); store.collect().map(|_| ()) }
            16 | 17 => store.keep_index().map(|_| ()),
            _ => Ok(()),
        };
        match done {
            Ok(()) | Err(Error::Full | Error::Quota | Error::Incomplete) => {}
            Err(e) if store.device().stop_after.is_some() => { assert_eq!(e, Error::Device, "kind {kind}"); break }
            Err(e) => panic!("kind {kind}: {e:?}"),
        }
        // An operation the store answers though the device has stopped wrote nothing: what it holds is what is there.
        if store.device().stop_after.is_some_and(|n| store.device().ops > n) { break; }
        after.push((store.device().ops, holds(&mut store)));
    }
    after
}

// A drive with a write cache (310-STO-0064): it answers a write before the medium has it, and a power cut keeps any of
// the writes since the last flush. What was acknowledged holds, the operation cut happened whole or not at all, and
// nothing is damaged; also with the mount after it cut.
#[test]
fn a_power_cut_of_a_drive_with_a_cache_leaves_what_was_acknowledged_and_nothing_half_done() {
    let mut medium = Memory::new(1024);
    medium.cache = Some(Vec::new());
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    let mut next = |bound: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % bound };
    let (mut cuts, mut from_index, mut happened) = (0, 0, 0);
    for round in 0..40u64 {
        let (script, now) = (next(u64::MAX) | 1, round * 2 * LEASE_NS);
        let start = medium.clone();
        medium.ops = 0;
        let views = holds_after_each(&mut medium, script, now);
        let total = views.last().unwrap().0;
        for _ in 0..30 {
            let mut cut = start.clone();
            let n = next(total as u64 + 1) as usize;
            (cut.ops, cut.stop_after) = (0, Some(n));
            let done = holds_after_each(&mut cut, script, now).len();
            let keep = next(4);
            cut.cut_cache(|k| match keep { 0 => false, 1 => k > 0, _ => next(2) == 0 });
            // The mount after it cut too, at one of its first writes.
            (cut.ops, cut.stop_after) = (0, Some(next(6) as usize));
            drop(mount(&mut cut, &mut kept_room().at(now + 3 * LEASE_NS / 2)));
            cut.cut_cache(|_| next(2) == 0);
            cut.stop_after = None;
            let full = full_snapshot(&cut, &[], &|| kept_room().at(now + 3 * LEASE_NS / 2));
            let mut room = kept_room().at(now + 3 * LEASE_NS / 2);
            let mut store = mount(&mut cut, &mut room).unwrap();
            assert!(!matches!(store.mounted(), Mounted::Refused(_)), "round {round}, cut after {n}: {:?}", store.mounted());
            from_index += matches!(store.mounted(), Mounted::Index { .. }) as u32;
            assert_eq!(snapshot(&mut store, &[]), full, "round {round}, cut after {n}");
            let found = holds(&mut store);
            let last = done.saturating_sub(1);
            let at = views[last..].iter().take(2).position(|v| v.1 == found);
            let other = |v: &str| { let v: Vec<&str> = v.lines().collect(); found.lines().filter(|l| !v.contains(l)).map(|l| format!("+{l}")).chain(v.iter().filter(|l| !found.lines().any(|f| f == **l)).map(|l| format!("-{l}"))).collect::<Vec<_>>() };
            assert!(at.is_some(), "round {round}, cut after {n} of {total}, after {done} views, is neither the one before:\n{:#?}\nnor the one after:\n{:#?}", other(&views[last].1), views.get(last + 1).map(|v| other(&v.1)));
            assert_eq!((store.stats().corrupt, store.stats().damaged), (0, 0), "round {round}, cut after {n}");
            cuts += 1;
            happened += (at == Some(1)) as u32;
        }
    }
    println!("{cuts} cuts, {from_index} mounts from the index after them, {happened} whose operation had happened");
    assert!(from_index > 100 && happened > 10);
}

// Updates as the updater makes them, one after another on a medium that fills (100005-STO-0066): every pin but the newest
// let go, a release's files put, its tree, its pin. Two thirds of the files change in each, so what a collection frees
// lies in pieces between files still used. `holes` is how many free runs a mount can remember. With `stops` every third
// update is cut at a write of its own, on a drive that keeps some of the writes since its last flush and not others, and
// made again after a mount. Every pinned release is read whole at every mount.
// Returns the collections, the most blank runs a mount met, the records the cuts left unfinished, and the mounts from a
// kept index.
fn updates(holes: usize, stops: bool) -> (u32, usize, u32, u32) {
    const UPDATER: u16 = rights::OWNER_UPDATER | 1;
    // Each file's bytes and their SHA-256.
    type Files = Vec<std::rc::Rc<(Vec<u8>, [u8; 32])>>;
    fn file(seed: usize, len: usize) -> std::rc::Rc<(Vec<u8>, [u8; 32])> { let data = noise(seed, len); let digest = sha256::digest(&data); std::rc::Rc::new((data, digest)) }
    fn update(store: &mut Store<&mut Memory>, version: u64, files: &Files, made: &mut HashMap<Cid, (u64, Files)>, collections: &mut u32) -> Result<Cid, Error> {
        let mut ids: Vec<u32> = store.pins(UPDATER).map(|p| p.id).collect();
        ids.sort();
        for &id in &ids[..ids.len().saturating_sub(1)] { store.unpin(id, UPDATER)?; }
        let (mut builder, mut buffer) = (Box::new(dag::Builder::new()), Box::new([0u8; dag::CHUNK]));
        let mut blobs = Vec::new();
        for f in files {
            let before = store.stats().blocks;
            builder.reset();
            let put = builder.write(store, &f.0).and_then(|_| builder.finish(store));
            *collections += (store.stats().blocks < before) as u32;
            let (cid, size) = put.map_err(|_| Error::Device)?;
            blobs.push(kept::Blob { cid, size, digest: f.1 });
        }
        let release = kept::Release { keys_file: b"keys", channel: "stable", channel_file: b"channel", version, arch: "aarch64", manifest: &version.to_le_bytes(), signature: &[7; 64] };
        let root = kept::put(store, &mut builder, &release, &blobs, &mut buffer).map_err(|_| Error::Device)?;
        made.insert(root, (version, files.clone()));
        store.pin(&root, UPDATER)?;
        // Every second one ends in a pause in which the service keeps the index, if there is room (310-STO-0064).
        if version % 2 == 0 { match store.keep_index() { Ok(_) | Err(Error::Full) => {} Err(e) => return Err(e) } }
        Ok(root)
    }
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut next = |bound: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % bound as u64) as usize };
    let mut medium = Memory::new(6144);
    medium.cache = stops.then(Vec::new);
    let mut files: Files = (0..40).map(|k| file(k, 1 + next(3 * dag::CHUNK))).collect();
    let mut made: HashMap<Cid, (u64, Files)> = HashMap::new();
    let (mut collections, mut runs, mut unfinished, mut indexed, mut last) = (0, 0, 0, 0, None);
    for version in 1..=60u64 {
        for f in files.iter_mut() { if next(3) > 0 { *f = file(1000 * version as usize + next(1000), 1 + next(3 * dag::CHUNK)); } }
        let cut = stops && version % 3 == 0;
        for attempt in 0..1 + cut as u64 {
            let mut room = Room::new(1024);
            room.holes = vec![Extent::EMPTY; holes];
            let mut blank = false;
            runs = runs.max((1..medium.writes.len()).filter(|s| {
                let was = std::mem::replace(&mut blank, medium.data[s * SECTOR..(s + 1) * SECTOR].iter().all(|&b| b == 0));
                blank && !was
            }).count());
            if cut && attempt == 0 { (medium.ops, medium.stop_after, medium.torn) = (0, Some(next(120)), next(34)); }
            let mut store = mount(&mut medium, &mut room).unwrap();
            let stats = store.stats();
            assert!(stats.corrupt <= stops as u32 && stats.damaged == 0, "version {version}: {:?}", store.places());
            unfinished += (attempt == 1) as u32 * stats.corrupt;
            indexed += matches!(store.mounted(), Mounted::Index { .. }) as u32;
            assert_eq!(store.incomplete(&mut |holder, cid| panic!("version {version}: {holder:?} lacks {cid:?}")), Ok(0));
            let roots: Vec<Cid> = store.pins(UPDATER).map(|p| p.root()).collect();
            assert!(last.is_none_or(|root| roots.contains(&root)), "version {version}: the last one acknowledged is pinned");
            let mut buffer = Box::new([0u8; dag::CHUNK]);
            for root in roots {
                let (n, wanted) = &made[&root];
                assert_eq!(kept::version(&mut store, &root, "aarch64", &mut buffer), Ok(*n));
                let mut blobs = HashMap::new();
                kept::blobs(&mut store, &root, &mut buffer, &mut 1000, |b| { blobs.insert(b.digest, b.cid); }).unwrap();
                assert_eq!(blobs.len(), wanted.len());
                for f in wanted { assert!(read_object(&mut store, &blobs[&f.1]) == f.0, "version {version}: a file of {n}"); }
            }
            store.set_time(2 * LEASE_NS);
            let done = update(&mut store, version, &files, &mut made, &mut collections);
            drop(store);
            if medium.stop_after.take().is_some() { medium.cut_cache(|_| next(2) == 0); }
            match done {
                Ok(root) => last = Some(root),
                Err(e) => assert!(cut && attempt == 0, "version {version}: {e:?}"),
            }
        }
    }
    (collections, runs, unfinished, indexed)
}

#[test]
fn many_updates_on_a_fragmented_medium_leave_no_damage_and_both_pinned_releases_whole() {
    for holes in [8, 512] {
        let (collections, runs, _, indexed) = updates(holes, false);
        println!("{holes} runs remembered: {collections} collections, up to {runs} blank runs, {indexed} mounts from the index");
        assert!(collections >= 20 && runs > 8 && indexed > 0);
    }
}

#[test]
fn updates_cut_at_a_write_leave_one_unfinished_record_at_most_and_the_acknowledged_releases_whole() {
    let (collections, runs, unfinished, indexed) = updates(512, true);
    println!("{collections} collections, up to {runs} blank runs, {unfinished} records unfinished by 20 cuts, {indexed} mounts from the index");
    assert!(collections >= 20 && unfinished > 0 && indexed > 0);
}

// A store of layout 4 as this build meets one: a store with blocks and a pinned object, its superblock saying 4 (310-STO-0068).
fn of_layout_4(sectors: usize, vault: Option<&mut Vault>) -> Memory {
    let mut medium = Memory::new(sectors);
    {
        let mut room = Room::new(64);
        let mut store = mount_kept(&mut medium, &mut room, &SEALER, vault).unwrap();
        for k in 0..6u8 { store.put(Codec::Raw, &vec![k + 1; 5000]).unwrap(); }
        let root = store.put(Codec::Raw, b"kept").unwrap();
        store.publish(b"a/name", 0, &root, 1).unwrap();
    }
    medium.data[8] = 4;
    let check = sha256::digest(&medium.data[..16]);
    medium.data[16..48].copy_from_slice(&check);
    let check = sha256::digest(&medium.data[..140]);
    medium.data[140..172].copy_from_slice(&check);
    medium
}

fn renew_on(medium: &mut Memory, layout: u16) -> Result<store::Renewed, Error> {
    let mut buffer = Box::new([0; BUFFER]);
    store::renew(&mut &mut *medium, layout, &mut buffer, &mut |_| {})
}

// The medium mounts as a new store that holds nothing and finds nothing damaged, and keeps what is put in it.
fn is_a_new_store(medium: &mut Memory, vault: Option<&mut Vault>) {
    let mut room = Room::new(64);
    let mut store = mount_kept(medium, &mut room, &SEALER, vault).unwrap();
    assert_eq!(store.made(), Some(true), "its volume key is a new one");
    let s = store.stats();
    assert_eq!((s.blocks, s.names, s.used, s.corrupt, s.damaged), (0, 0, FIRST, 0, 0));
    let cid = store.put(Codec::Raw, b"first of the new store").unwrap();
    let mut out = vec![0; BLOCK_MAX];
    assert_eq!(store.get(&cid, &mut out), Ok(22));
}

#[test]
fn a_store_of_another_layout_is_emptied_and_mounts_as_a_new_one() {
    for kept in [false, true] {
        let mut vault = Vault::default();
        let mut medium = of_layout_4(300, kept.then_some(&mut vault));
        let old = medium.data.clone();
        assert_eq!(mount(&mut medium, &mut Room::new(64)).err(), Some(Error::Layout(4)));
        let id = store::kept_id(&medium.data[..SECTOR]);
        assert_eq!(id.is_some(), kept);

        let mut last = 0;
        let mut buffer = Box::new([0; BUFFER]);
        let done = store::renew(&mut &mut medium, 4, &mut buffer, &mut |at| { assert!(at > last); last = at; }).unwrap();
        assert_eq!((last, done.key), (300, id));
        // Only runs of 16 KiB that held something were written, each once; the superblock last.
        let runs: Vec<_> = (0..300usize).step_by(32).map(|at| (at.max(1), (at + 32).min(300))).filter(|&(a, b)| old[a * SECTOR..b * SECTOR].iter().any(|&x| x != 0)).collect();
        assert_eq!(done.blanked, runs.iter().map(|(a, b)| (b - a) as u64).sum::<u64>());
        assert!(runs.len() < 10 && medium.writes[1..].iter().zip(&of_layout_4(300, None).writes[1..]).all(|(now, before)| now - before <= 1), "blank runs stay unwritten, the others are written once");
        assert!(medium.data[SECTOR..].iter().all(|&b| b == 0) && medium.data[..SECTOR] == superblock(None, None));
        // Its key is this keeper's to forget, and the new store's is another.
        if let Some(id) = done.key { assert!(vault.forget(&id) && !vault.forget(&id)); }
        is_a_new_store(&mut medium, kept.then_some(&mut vault));
        assert_eq!(store::kept_id(&medium.data[..SECTOR]).is_some(), kept);
        assert_ne!(medium.data[48..80], old[48..80]);
    }
}

#[test]
fn nothing_but_a_store_of_the_layout_named_is_emptied() {
    let four = of_layout_4(300, None);
    let mut five = Memory::new(300);
    { let mut room = Room::new(64); let mut store = mount(&mut five, &mut room).unwrap(); store.put(Codec::Raw, b"of this layout").unwrap(); }
    let mut ext4 = Memory::new(300);
    ext4.data[1024 + 56..1024 + 58].copy_from_slice(&[0x53, 0xef]);
    let mut damaged = four.clone();
    damaged.flip(0, 30);
    let mut locked = four.clone();
    locked.writable = false;
    // A store of this layout whose volume key no keeper here holds: `recover`'s, not this one's.
    let mut elsewhere = Memory::new(300);
    { let (mut room, mut vault) = (Room::new(64), Vault::default()); drop(mount_kept(&mut elsewhere, &mut room, &SEALER, Some(&mut vault)).unwrap()); }
    for (what, medium, layout, expected) in [
        ("another layout than the one named", &four, 3, Error::Layout(4)), ("this build's layout named", &four, LAYOUT, Error::Layout(4)),
        ("a store of this layout", &five, 4, Error::Invalid), ("a store of this layout, named", &five, LAYOUT, Error::Invalid),
        ("a key kept elsewhere", &elsewhere, 4, Error::Invalid), ("a blank medium", &Memory::new(300), 4, Error::Foreign),
        ("another file system", &ext4, 4, Error::Foreign), ("a damaged superblock", &damaged, 4, Error::Foreign), ("a locked medium", &locked, 4, Error::ReadOnly),
    ] {
        let mut medium = medium.clone();
        let (before, writes, flushes) = (medium.data.clone(), medium.writes.clone(), medium.flushes);
        assert_eq!(renew_on(&mut medium, layout), Err(expected), "{what}");
        assert!(medium.data == before && medium.writes == writes && medium.flushes == flushes, "{what}: nothing is written");
    }
}

// Stopped at any write or flush, with any part of the last write on the medium, or on a drive with a cache any of the
// writes since the last flush: the old store, refused by its layout and emptied when asked again, or the new one whole.
#[test]
fn an_emptying_cut_anywhere_leaves_the_old_store_or_the_new_one_whole() {
    let whole = of_layout_4(300, None);
    let mut finished = whole.clone();
    finished.ops = 0;
    renew_on(&mut finished, 4).unwrap();
    let stops = finished.ops;
    let (mut old, mut new, mut seed) = (0, 0, 0x9e37_79b9_7f4a_7c15u64);
    for stop in 0..=stops {
        for torn in [0, 1, 7, 31, 32] {
            for cached in [false, true] {
                let mut medium = whole.clone();
                (medium.ops, medium.stop_after, medium.torn) = (0, Some(stop), torn);
                medium.cache = cached.then(Vec::new);
                let done = renew_on(&mut medium, 4).is_ok();
                assert_eq!(done, stop == stops);
                medium.cut_cache(|_| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed & 1 == 0 });
                (medium.stop_after, medium.cache) = (None, None);
                match mount(&mut medium.clone(), &mut Room::new(64)).err() {
                    // Once answered it is done: the old store's key is deleted then.
                    Some(e) => { assert!(!done, "answered, and undone by a cut"); assert_eq!(e, Error::Layout(4), "stop {stop} torn {torn} cached {cached}"); old += 1; renew_on(&mut medium, 4).unwrap(); }
                    None => new += 1,
                }
                is_a_new_store(&mut medium, None);
            }
        }
    }
    assert!(old > 20 && new > 5, "{old} {new}");
}

#[test]
fn a_full_store_and_one_on_a_drive_that_refuses_flushes_are_emptied_and_not_on_one_that_fails() {
    let whole = of_layout_4(300, None);
    let mut medium = whole.clone();
    (medium.fail_flush, medium.refuse_flush) = (true, true);
    renew_on(&mut medium, 4).unwrap();
    is_a_new_store(&mut medium, None);
    // A full medium, to its last sectors, wherever they end.
    for sectors in [256, 257, 267, 288, 300] {
        let mut medium = of_layout_4(sectors, None);
        medium.data[SECTOR..].iter_mut().enumerate().for_each(|(k, b)| *b = (k % 251) as u8 + 1);
        assert_eq!(renew_on(&mut medium, 4).map(|r| r.blanked), Ok(sectors as u64 - 1));
        is_a_new_store(&mut medium, None);
    }
    // A drive that fails a flush, a read or a write says so, and the medium is still the old store's.
    let mut flush = whole.clone();
    flush.fail_flush = true;
    let (mut read, mut write) = (whole.clone(), whole.clone());
    (read.reads, read.fail_read_at) = (0, Some(3));
    (write.written, write.fail_write_at) = (0, Some(2));
    for (what, mut medium) in [("flush", flush), ("read", read), ("write", write)] {
        assert_eq!(renew_on(&mut medium, 4), Err(Error::Device), "{what}");
        (medium.fail_flush, medium.fail_read_at, medium.fail_write_at) = (false, None, None);
        assert_eq!(mount(&mut medium, &mut Room::new(64)).err(), Some(Error::Layout(4)), "{what}");
    }
}
