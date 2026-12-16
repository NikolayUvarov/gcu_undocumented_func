//! Host tests of libmind/src/peer.rs (315-STO-0061; MC-4.5, 4.8, 4.12, 6.11, 7.2): a peer's names pulled from a copy,
//! through the block store's own logic (blockstore/src/store.rs on a simulated medium). An offer is a copy whose roots
//! are statements, made without putting anything; a pull keeps each statement apart under `peer/`, changes no local name
//! without `adopt`, and with it moves a journal one entry after another so that it checks whole where it was pulled; two
//! stores that write, offer and pull each other's journal and tree in every order of a bounded model lose and overwrite
//! nothing, and report every divergence; a statement older than the one held, or another root at its version, is
//! refused; a copy cut at any byte publishes nothing; a forgotten peer's objects are freed by the next collection and a
//! peer not forgotten keeps its own; a removal is followed; an offer is not imported and an export's copy is not pulled.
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
#[path = "../libmind/src/worktree.rs"]
mod worktree;
#[path = "../libmind/src/car.rs"]
mod car;
#[path = "../libmind/src/peer.rs"]
mod peer;

use car::Refused;
use cid::{Cid, Codec};
use dag::{Blocks, CHUNK};
use journal::{Clock, Found, Reading, Record, Statement};
use peer::{Outcome, Why};
use std::sync::atomic::{AtomicU64, Ordering};
use store::{hmac_sha256, Crypto, Device, Entry, Extent, Head, Pin, Store, BUFFER, LEASE_NS, SECTOR};

/// A medium in memory.
struct Memory { data: Vec<u8> }
impl Memory {
    fn new(sectors: usize) -> Self { Memory { data: vec![0; sectors * SECTOR] } }
}
impl Device for &mut Memory {
    fn sectors(&self) -> u64 { (self.data.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { true }
    fn read(&mut self, lba: u64, out: &mut [u8]) -> bool { let at = lba as usize * SECTOR; out.copy_from_slice(&self.data[at..at + out.len()]); true }
    fn write(&mut self, lba: u64, data: &[u8]) -> bool { let at = lba as usize * SECTOR; self.data[at..at + data.len()].copy_from_slice(data); true }
    fn flush(&mut self) -> bool { true }
}

/// Records sealed by a tag alone: a pull needs the store's logic, not its cipher, which tests/blockstore_host.rs covers.
struct Tagged;
impl Crypto for Tagged {
    fn seal(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16] { hmac_sha256(key, &[nonce, aad, data])[..16].try_into().unwrap() }
    fn open(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8], tag: &[u8; 16]) -> bool { hmac_sha256(key, &[nonce, aad, data])[..16] == *tag }
    fn random(&self, _: &mut [u8]) -> bool { false }
}

struct Room { index: Vec<Entry>, heads: Vec<Head>, pins: Vec<Pin>, holes: Vec<Extent>, buffer: Box<[u8; BUFFER]>, scratch: Box<[u8; CHUNK]> }
impl Room {
    fn new(sectors: usize) -> Self {
        Room { index: vec![Entry::EMPTY; store::slots_for(sectors as u64)], heads: vec![Head::EMPTY; 24], pins: vec![Pin::EMPTY; 4], holes: vec![Extent::EMPTY; 64], buffer: Box::new([0; BUFFER]), scratch: Box::new([0; CHUNK]) }
    }
}

type Local<'a> = Store<'a, &'a mut Memory>;

fn mount<'a>(medium: &'a mut Memory, room: &'a mut Room) -> Local<'a> {
    Store::mount(medium, &Tagged, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0).unwrap()
}

/// The badge the tests publish with.
const OWNER: u16 = 7;
/// Steps a walk may take.
const STEPS: u64 = 1 << 20;

impl<D: Device> worktree::Names for Store<'_, D> {
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<Option<u64>, dag::Error> {
        match Store::publish(self, name.as_bytes(), expected, root, OWNER) {
            Ok(version) => Ok(Some(version)),
            Err(store::Error::Conflict) => Ok(None),
            Err(store::Error::Incomplete) => Err(dag::Error::NotFound),
            Err(store::Error::Invalid) => Err(dag::Error::Shape),
            Err(_) => Err(dag::Error::Store),
        }
    }
    fn version(&mut self, name: &str) -> Result<u64, dag::Error> { self.snapshot(name.as_bytes()).map(|(v, _)| v).map_err(|_| dag::Error::Store) }
}

impl<D: Device> car::Store for Store<'_, D> {
    fn snapshot(&mut self, names: &[&str], heads: &mut [(u64, Option<Cid>)]) -> Result<(), dag::Error> {
        for (name, head) in names.iter().zip(heads.iter_mut()) { *head = Store::snapshot(self, name.as_bytes()).map_err(|_| dag::Error::Store)?; }
        Ok(())
    }
    fn collect(&mut self) -> Result<u64, dag::Error> { Store::collect(self).map(|c| c.blocks as u64).map_err(|_| dag::Error::Store) }
}

impl<D: Device> peer::Store for Store<'_, D> {
    fn remove(&mut self, name: &str, expected: u64) -> Result<Option<u64>, dag::Error> {
        match Store::unpublish(self, name.as_bytes(), expected, OWNER) {
            Ok(v) => Ok(Some(v)),
            Err(store::Error::Conflict | store::Error::NotFound) => Ok(None),
            Err(_) => Err(dag::Error::Store),
        }
    }
    fn names(&mut self, prefix: &str, after: &str, each: &mut dyn FnMut(&str, u64, &Cid)) -> Result<usize, dag::Error> {
        let mut n = 0;
        // Pages as the service gives them.
        for (name, version, root) in Store::names(self, prefix.as_bytes(), after.as_bytes()).map_err(|_| dag::Error::Store)?.take(peer::PAGE) {
            each(std::str::from_utf8(name).unwrap(), version, &root);
            n += 1;
        }
        Ok(n)
    }
}

impl<D: Device> journal::Store for Store<'_, D> {
    fn put(&mut self, entry: &[u8]) -> Result<Cid, journal::Error> { Store::put(self, Codec::DagCbor, entry).map_err(|_| journal::Error::Store) }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, journal::Error> {
        Store::get(self, cid, out).map_err(|e| match e { store::Error::NotFound => journal::Error::Missing, store::Error::Corrupt => journal::Error::Corrupt, _ => journal::Error::Store })
    }
    fn head(&mut self, name: &str) -> Result<(u64, Option<Cid>), journal::Error> { Store::snapshot(self, name.as_bytes()).map_err(|_| journal::Error::Store) }
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<u64, journal::Error> {
        Store::publish(self, name.as_bytes(), expected, root, OWNER).map_err(|e| match e { store::Error::Conflict => journal::Error::Conflict, _ => journal::Error::Store })
    }
}

impl car::Target for Vec<u8> {
    fn write(&mut self, data: &[u8]) -> Result<(), car::Error> { self.extend_from_slice(data); Ok(()) }
}

fn buffers() -> (Box<[u8; CHUNK]>, Box<[u8; CHUNK]>) { (Box::new([0; CHUNK]), Box::new([0; CHUNK])) }

/// The clocks: later at each reading, as on one machine that never restarts.
static TIME: AtomicU64 = AtomicU64::new(0);
fn now() -> Reading {
    let t = TIME.fetch_add(1, Ordering::Relaxed) + 1;
    Reading { monotonic: t * 1_000_000, calendar: 1_800_000_000 + t, clock: Clock::Chip }
}

/// Appends an entry whose content is `text`: its CID.
fn append(s: &mut Local, name: &str, text: &str) -> Cid {
    let content = Blocks::put(s, Codec::Raw, text.as_bytes()).unwrap();
    journal::append(s, name, now(), "test", "note", &content, &mut Box::new([0; CHUNK])).unwrap().cid
}

/// Publishes `text` as the root of `name`, a root that is not a journal: its version.
fn set(s: &mut Local, name: &str, text: &str) -> u64 {
    let root = Blocks::put(s, Codec::Raw, text.as_bytes()).unwrap();
    let (version, _) = Store::snapshot(s, name.as_bytes()).unwrap();
    Store::publish(s, name.as_bytes(), version, &root, OWNER).unwrap()
}

fn head(s: &Local, name: &str) -> (u64, Option<Cid>) { Store::snapshot(s, name.as_bytes()).unwrap() }

/// The journal `name` checked whole from its head: its entries, which are its version.
fn checks(s: &mut Local, name: &str) -> u64 {
    let c = journal::check(s, name, STEPS, &mut Box::new([0; CHUNK])).unwrap_or_else(|r| panic!("{name}: {r:?}"));
    assert_eq!((c.entries, c.first), (c.version, 1));
    c.entries
}

fn label(text: &str) -> journal::Peer { peer::label(text).unwrap() }

fn offer(s: &mut Local, from: &str, names: &[&str]) -> Vec<u8> {
    let (mut b, mut c) = buffers();
    peer::offer(s, &label(from), names, now(), Vec::new(), STEPS, &mut b, &mut c, |_, _, _| {}).unwrap().0
}

/// Each statement's name and what became of it.
fn pull(s: &mut Local, copy: &[u8], adopt: bool) -> Result<Vec<(String, Outcome)>, Refused> {
    let (mut b, mut c) = buffers();
    let mut got = Vec::new();
    peer::pull(s, copy, now(), adopt, STEPS, &mut b, &mut c, |p| got.push((p.statement.name.as_str().to_string(), p.outcome))).map(|_| got)
}

fn outcome(got: &[(String, Outcome)], name: &str) -> Outcome { got.iter().find(|g| g.0 == name).unwrap_or_else(|| panic!("{name} not pulled")).1 }

fn found(got: &[(String, Outcome)], name: &str) -> Found {
    match outcome(got, name) { Outcome::Kept { found, .. } => found, o => panic!("{name}: {o:?}") }
}

/// Every name the store holds, with its version and root.
fn all(s: &Local) -> Vec<(String, u64, Cid)> { Store::names(s, b"", b"").unwrap().map(|(n, v, r)| (String::from_utf8(n.to_vec()).unwrap(), v, r)).collect() }

/// The record and the statement kept at `name`.
fn record(s: &mut Local, name: &str) -> (Record, Statement) {
    let (_, root) = head(s, name);
    let mut b = vec![0u8; CHUNK];
    let n = Store::get(s, &root.unwrap(), &mut b).unwrap();
    let r = journal::decode_record(&b[..n]).unwrap();
    let n = Store::get(s, &r.statement, &mut b).unwrap();
    (r, journal::decode_statement(&b[..n]).unwrap())
}

/// Every block a walk visits under `name`'s root.
fn under(s: &mut Local, name: &str) -> Vec<Cid> {
    let (_, root) = head(s, name);
    let mut visited = Vec::new();
    journal::walk(s, &root.unwrap(), &mut Box::new([0; CHUNK]), STEPS, |_, cid| { visited.push(*cid); Ok(()) }).unwrap();
    visited
}

const SECTORS: usize = 4096;

#[test]
fn an_offer_is_kept_apart_and_a_journal_follows_one_entry_after_another() {
    let (mut ma, mut ra, mut mb, mut rb) = (Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS));
    let (mut a, mut b) = (mount(&mut ma, &mut ra), mount(&mut mb, &mut rb));
    for k in 0..5 { append(&mut a, "diary", &format!("alpha {k}")); }
    set(&mut a, "notes", "the first notes");
    set(&mut a, "gone", "soon gone");
    Store::unpublish(&mut a, b"gone", 1, OWNER).unwrap();
    let blocks = a.stats().blocks;
    let copy = offer(&mut a, "alpha", &["diary", "notes", "gone"]);
    // Nothing was put into the offering store.
    assert_eq!(a.stats().blocks, blocks);
    // A copy of 309's format: each name at its version there, its root a statement of it.
    let (mut x, mut y) = buffers();
    let mut named = Vec::new();
    car::check(&copy[..], &mut x, &mut y, |n| named.push((n.name.to_string(), n.version, n.root))).unwrap();
    assert_eq!(named.iter().map(|n| (n.0.as_str(), n.1)).collect::<Vec<_>>(), [("diary", 5), ("gone", 2), ("notes", 1)]);
    // Pulled, not imported: an import publishes nothing.
    let (mut b1, mut b2) = buffers();
    assert!(matches!(car::import(&mut b, &copy[..], &mut b1, &mut b2, |_, _| {}), Err(Refused { error: car::Error::Block, .. })));
    assert!(all(&b).is_empty());

    // Kept apart; no local name changes without adopt.
    let got = pull(&mut b, &copy, false).unwrap();
    assert_eq!((found(&got, "diary"), found(&got, "notes"), found(&got, "gone")), (Found::Ahead, Found::Ahead, Found::Same));
    assert_eq!((head(&b, "diary"), head(&b, "notes"), head(&b, "gone")), ((0, None), (0, None), (0, None)));
    let names: Vec<String> = all(&b).into_iter().map(|n| n.0).collect();
    assert_eq!(names, ["peer/alpha/diary", "peer/alpha/gone", "peer/alpha/notes"]);
    let (r, s) = record(&mut b, "peer/alpha/diary");
    assert_eq!((s.peer.as_str(), s.name.as_str(), s.version, s.root), ("alpha", "diary", 5, head(&a, "diary").1));
    assert_eq!((r.found, r.there, r.here, r.statement), (Found::Ahead, 0, 0, named[0].2));
    assert_eq!(record(&mut b, "peer/alpha/gone").1.root, None);
    let mut listed = 0;
    peer::list(&mut b, &label("alpha"), &mut buffers().0, |_, _, kept| { assert!(kept.is_some()); listed += 1; }).unwrap();
    assert_eq!(listed, 3);
    // Pulled again: nothing new is published.
    let versions: Vec<u64> = all(&b).into_iter().map(|n| n.1).collect();
    for (name, o) in pull(&mut b, &copy, false).unwrap() { assert!(matches!(o, Outcome::Kept { record: None, .. }), "{name}: {o:?}"); }
    assert_eq!(all(&b).into_iter().map(|n| n.1).collect::<Vec<_>>(), versions);

    // With adopt: the journal goes on one entry after another and checks whole here, at its version there.
    let got = pull(&mut b, &copy, true).unwrap();
    assert_eq!(outcome(&got, "diary"), Outcome::Kept { record: Some(2), found: Found::Followed, here: 5, stuck: false });
    assert_eq!((found(&got, "notes"), found(&got, "gone")), (Found::Followed, Found::Same));
    assert_eq!((head(&b, "diary"), head(&b, "notes").1), (head(&a, "diary"), head(&a, "notes").1));
    assert_eq!(checks(&mut b, "diary"), 5);
    let (r, _) = record(&mut b, "peer/alpha/diary");
    assert_eq!((r.found, r.there, r.here), (Found::Followed, 5, 5));
    // Pulled again: the same now, as it was kept; nothing published.
    let versions: Vec<u64> = all(&b).into_iter().map(|n| n.1).collect();
    let got = pull(&mut b, &copy, true).unwrap();
    assert_eq!(outcome(&got, "diary"), Outcome::Kept { record: None, found: Found::Same, here: 5, stuck: false });
    assert_eq!(all(&b).into_iter().map(|n| n.1).collect::<Vec<_>>(), versions);
    // The peer goes on, past one pass of the follower: 2, then 150 more.
    for k in 5..7 { append(&mut a, "diary", &format!("alpha {k}")); }
    let got = pull(&mut b, &offer(&mut a, "alpha", &["diary"]), true).unwrap();
    assert_eq!(found(&got, "diary"), Found::Followed);
    assert_eq!(checks(&mut b, "diary"), 7);
    for k in 7..157 { append(&mut a, "diary", &format!("alpha {k}")); }
    let got = pull(&mut b, &offer(&mut a, "alpha", &["diary"]), true).unwrap();
    assert_eq!(outcome(&got, "diary"), Outcome::Kept { record: Some(4), found: Found::Followed, here: 157, stuck: false });
    assert_eq!((checks(&mut b, "diary"), head(&b, "diary")), (157, head(&a, "diary")));
}

#[test]
fn a_divergence_is_reported_and_both_are_kept() {
    let (mut ma, mut ra, mut mb, mut rb) = (Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS));
    let (mut a, mut b) = (mount(&mut ma, &mut ra), mount(&mut mb, &mut rb));
    for k in 0..3 { append(&mut a, "diary", &format!("alpha {k}")); append(&mut a, "log", &format!("log {k}")); }
    set(&mut a, "notes", "notes 1");
    set(&mut a, "plan", "plan 1");
    pull(&mut b, &offer(&mut a, "alpha", &["diary", "log", "notes", "plan"]), true).unwrap();
    // Both append: neither head reaches the other, and both stay as written.
    append(&mut a, "diary", "alpha 3");
    append(&mut b, "diary", "beta 3");
    let (ha, hb) = (head(&a, "diary"), head(&b, "diary"));
    assert_eq!(found(&pull(&mut b, &offer(&mut a, "alpha", &["diary"]), true).unwrap(), "diary"), Found::Conflict);
    assert_eq!(found(&pull(&mut a, &offer(&mut b, "beta", &["diary"]), true).unwrap(), "diary"), Found::Conflict);
    assert_eq!((head(&a, "diary"), head(&b, "diary")), (ha, hb));
    assert_eq!((checks(&mut a, "diary"), checks(&mut b, "diary")), (4, 4));
    let (r, s) = record(&mut b, "peer/alpha/diary");
    assert_eq!((r.found, r.there, r.here, s.root), (Found::Conflict, 3, 3, ha.1));
    // Only the puller appended: the peer's head is reached from its own.
    append(&mut b, "log", "beta 3");
    let hb = head(&b, "log");
    assert_eq!(found(&pull(&mut b, &offer(&mut a, "alpha", &["log"]), true).unwrap(), "log"), Found::Behind);
    assert_eq!(head(&b, "log"), hb);
    // Not journals: by who moved since the record last found them the same.
    set(&mut b, "notes", "notes 2 beta");
    let hb = head(&b, "notes");
    assert_eq!(found(&pull(&mut b, &offer(&mut a, "alpha", &["notes"]), true).unwrap(), "notes"), Found::Behind);
    set(&mut a, "notes", "notes 2 alpha");
    assert_eq!(found(&pull(&mut b, &offer(&mut a, "alpha", &["notes"]), true).unwrap(), "notes"), Found::Conflict);
    assert_eq!(head(&b, "notes"), hb);
    set(&mut a, "plan", "plan 2");
    let got = pull(&mut b, &offer(&mut a, "alpha", &["plan"]), true).unwrap();
    assert_eq!(outcome(&got, "plan"), Outcome::Kept { record: Some(2), found: Found::Followed, here: 2, stuck: false });
    assert_eq!(head(&b, "plan").1, head(&a, "plan").1);
}

#[test]
fn an_older_statement_and_another_root_at_its_version_are_refused() {
    let (mut ma, mut ra, mut mb, mut rb, mut mc, mut rc) = (Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS));
    let (mut a, mut b, mut c) = (mount(&mut ma, &mut ra), mount(&mut mb, &mut rb), mount(&mut mc, &mut rc));
    for k in 0..3 { append(&mut a, "diary", &format!("alpha {k}")); }
    let three = offer(&mut a, "alpha", &["diary"]);
    for k in 3..5 { append(&mut a, "diary", &format!("alpha {k}")); }
    let five = offer(&mut a, "alpha", &["diary"]);
    assert_eq!(found(&pull(&mut b, &five, false).unwrap(), "diary"), Found::Ahead);
    let kept = head(&b, "peer/alpha/diary");
    // An old copy takes nothing back (MC-6.11).
    assert_eq!(outcome(&pull(&mut b, &three, true).unwrap(), "diary"), Outcome::Refused(Why::Older(5)));
    assert_eq!((head(&b, "peer/alpha/diary"), head(&b, "diary")), (kept, (0, None)));
    // Another store that says it is alpha, at the same version with another root.
    for k in 0..5 { append(&mut c, "diary", &format!("another {k}")); }
    let other = offer(&mut c, "alpha", &["diary"]);
    assert_eq!(outcome(&pull(&mut b, &other, true).unwrap(), "diary"), Outcome::Refused(Why::Another(5)));
    assert_eq!(head(&b, "peer/alpha/diary"), kept);
    // Once forgotten, it is taken as new.
    assert_eq!(peer::forget(&mut b, &label("alpha"), |_, _| {}).unwrap(), 1);
    assert_eq!(found(&pull(&mut b, &other, true).unwrap(), "diary"), Found::Followed);
    assert_eq!(checks(&mut b, "diary"), 5);
}

#[test]
fn a_copy_cut_at_any_byte_publishes_nothing() {
    let (mut ma, mut ra, mut mb, mut rb) = (Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS));
    let (mut a, mut b) = (mount(&mut ma, &mut ra), mount(&mut mb, &mut rb));
    for k in 0..4 { append(&mut a, "diary", &format!("alpha {k}")); }
    set(&mut a, "notes", "notes");
    let copy = offer(&mut a, "alpha", &["diary", "notes"]);
    for len in 0..copy.len() {
        assert!(pull(&mut b, &copy[..len], true).is_err(), "{len}");
        assert!(all(&b).is_empty(), "{len}");
        assert_eq!(b.stats().blocks, 0, "{len}");
    }
    assert_eq!(found(&pull(&mut b, &copy, true).unwrap(), "diary"), Found::Followed);
}

#[test]
fn a_forgotten_peers_objects_are_freed_and_a_kept_peers_are_not() {
    let (mut ma, mut ra, mut mb, mut rb, mut mc, mut rc) = (Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS));
    let (mut a, mut b, mut c) = (mount(&mut ma, &mut ra), mount(&mut mb, &mut rb), mount(&mut mc, &mut rc));
    for k in 0..3 { append(&mut a, "diary", &format!("alpha {k}")); }
    set(&mut c, "notes", "beta's notes");
    pull(&mut b, &offer(&mut a, "alpha", &["diary"]), false).unwrap();
    pull(&mut b, &offer(&mut c, "beta", &["notes"]), false).unwrap();
    let (alpha, beta) = (under(&mut b, "peer/alpha/diary"), under(&mut b, "peer/beta/notes"));
    // Record, statement, three entries and their contents; record, statement and the object.
    assert_eq!((alpha.len(), beta.len()), (8, 3));
    // A link lost proves nothing: the leases pass, a collection runs, and what each peer stated stays.
    b.set_time(2 * LEASE_NS);
    Store::collect(&mut b).unwrap();
    assert!(alpha.iter().chain(&beta).all(|cid| b.has(cid)));
    assert_eq!(b.stats().blocks as usize, alpha.len() + beta.len());
    // Forgotten: its names go, and the next collection frees what they alone retained.
    let mut removed = Vec::new();
    assert_eq!(peer::forget(&mut b, &label("alpha"), |name, v| removed.push((name.as_str().to_string(), v))).unwrap(), 1);
    assert_eq!(removed, [("peer/alpha/diary".to_string(), 2)]);
    Store::collect(&mut b).unwrap();
    assert!(alpha.iter().all(|cid| !b.has(cid)) && beta.iter().all(|cid| b.has(cid)));
    assert_eq!(b.stats().blocks as usize, beta.len());
    assert_eq!(record(&mut b, "peer/beta/notes").1.name.as_str(), "notes");
}

#[test]
fn a_removal_is_followed_and_a_name_made_again_after_it() {
    let (mut ma, mut ra, mut mb, mut rb) = (Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS));
    let (mut a, mut b) = (mount(&mut ma, &mut ra), mount(&mut mb, &mut rb));
    set(&mut a, "notes", "notes 1");
    for k in 0..2 { append(&mut a, "diary", &format!("alpha {k}")); }
    pull(&mut b, &offer(&mut a, "alpha", &["diary", "notes"]), true).unwrap();
    Store::unpublish(&mut a, b"notes", 1, OWNER).unwrap();
    Store::unpublish(&mut a, b"diary", 2, OWNER).unwrap();
    let got = pull(&mut b, &offer(&mut a, "alpha", &["diary", "notes"]), true).unwrap();
    assert_eq!((found(&got, "diary"), found(&got, "notes")), (Found::Followed, Found::Followed));
    assert_eq!((head(&b, "diary"), head(&b, "notes")), ((3, None), (2, None)));
    // Made again there after its removal: followed here too.
    set(&mut a, "notes", "notes 2");
    let got = pull(&mut b, &offer(&mut a, "alpha", &["notes"]), true).unwrap();
    assert_eq!(found(&got, "notes"), Found::Followed);
    assert_eq!(head(&b, "notes").1, head(&a, "notes").1);
    // Removed here meanwhile, changed there: a conflict.
    let (v, _) = head(&b, "notes");
    Store::unpublish(&mut b, b"notes", v, OWNER).unwrap();
    set(&mut a, "notes", "notes 3");
    assert_eq!(found(&pull(&mut b, &offer(&mut a, "alpha", &["notes"]), true).unwrap(), "notes"), Found::Conflict);
    assert_eq!(head(&b, "notes").1, None);
}

#[test]
fn names_and_shapes_not_of_a_peer_are_refused() {
    let (mut ma, mut ra, mut mb, mut rb) = (Memory::new(SECTORS), Room::new(SECTORS), Memory::new(SECTORS), Room::new(SECTORS));
    let (mut a, mut b) = (mount(&mut ma, &mut ra), mount(&mut mb, &mut rb));
    // A label of 24 bytes leaves a name 34 of the store's 64.
    let long = "abcdefghijklmnopqrstuvwx";
    assert_eq!(long.len(), peer::PEER_MAX);
    let (fits, over) = ("n".repeat(34), "n".repeat(35));
    set(&mut a, &fits, "fits");
    set(&mut a, &over, "over");
    let got = pull(&mut b, &offer(&mut a, long, &[&fits, &over]), false).unwrap();
    assert_eq!((found(&got, &fits), outcome(&got, &over)), (Found::Ahead, Outcome::Refused(Why::TooLong)));
    assert!(peer::label("Alpha").is_none() && peer::label("-a").is_none() && peer::label(&format!("{long}y")).is_none());
    // A peer's names are not offered on, and a name that never was is not offered.
    fn offer_of(s: &mut Local, names: &[&str]) -> Result<(), car::Error> {
        let (mut x, mut y) = buffers();
        peer::offer(s, &label("alpha"), names, now(), Vec::new(), STEPS, &mut x, &mut y, |_, _, _| {}).map(|_| ())
    }
    assert_eq!(offer_of(&mut b, &["peer/abcdefghijklmnopqrstuvwx/n"]), Err(car::Error::Name));
    assert_eq!(offer_of(&mut a, &["never"]), Err(car::Error::Missing));
    // An export's copy is not an offer: nothing is published.
    let names = all(&b);
    let (mut x, mut y) = buffers();
    let (export, _) = car::export(&mut a, &[&fits], Vec::new(), STEPS, &mut x, &mut y, |_, _, _| {}).unwrap();
    assert!(matches!(pull(&mut b, &export, true), Err(Refused { error: car::Error::Block, .. })));
    assert_eq!(all(&b), names);
    // Statements and records: exactly their encodings, each field checked.
    let root = Some(Cid::of(Codec::Raw, b"x"));
    let s = Statement { peer: label("alpha"), name: journal::own_name("diary").unwrap(), version: 3, root, stated: 7, clock: Clock::Chip };
    let mut out = [0u8; journal::STATEMENT_MAX];
    let n = s.encode(&mut out).unwrap();
    assert_eq!(journal::decode_statement(&out[..n]), Ok(s));
    assert_eq!(Statement { clock: Clock::None, ..s }.encode(&mut out), Err(dag::Error::Format));
    assert_eq!(Statement { version: 0, ..s }.encode(&mut out), Err(dag::Error::Format));
    let n = Statement { root: None, ..s }.encode(&mut out).unwrap();
    assert_eq!(journal::decode_statement(&out[..n]).unwrap().root, None);
    out[3] = 2;
    assert_eq!(journal::decode_statement(&out[..n]), Err(dag::Error::Version));
    out[3] = 1;
    // Every byte changed to every other value, and every cut: refused, or read as exactly what it encodes.
    for at in 0..n {
        for value in 0..=255u8 {
            let mut changed = out;
            changed[at] = value;
            if let Ok(d) = journal::decode_statement(&changed[..n]) {
                let mut again = [0u8; journal::STATEMENT_MAX];
                let len = d.encode(&mut again).unwrap();
                assert_eq!(&again[..len], &changed[..n], "{at} {value}");
            }
        }
        assert!(journal::decode_statement(&out[..at]).is_err(), "{at}");
    }
    let r = Record { statement: Cid::of(Codec::DagCbor, &out[..n]), copy: [5; 32], found: Found::Behind, here: 4, there: 3, pulled: 9, clock: Clock::Network };
    let mut out = [0u8; journal::RECORD_MAX];
    let n = r.encode(&mut out).unwrap();
    assert_eq!(journal::decode_record(&out[..n]), Ok(r));
    for at in 0..n {
        for value in 0..=255u8 {
            let mut changed = out;
            changed[at] = value;
            if let Ok(d) = journal::decode_record(&changed[..n]) {
                let mut again = [0u8; journal::RECORD_MAX];
                let len = d.encode(&mut again).unwrap();
                assert_eq!(&again[..len], &changed[..n], "{at} {value}");
            }
        }
        assert!(journal::decode_record(&out[..at]).is_err(), "{at}");
    }
    assert_eq!(Record { there: 0, ..r }.encode(&mut out), Err(dag::Error::Format));
    assert_eq!(Record { statement: Cid::of(Codec::Raw, b"x"), ..r }.encode(&mut out), Err(dag::Error::Format));
    // The store takes a record, but publishes none whose statement is not one: here, the empty directory.
    let empty = Blocks::put(&mut b, Codec::DagCbor, b"\xa2\x61v\x01\x67entries\x80").unwrap();
    let n = Record { statement: empty, ..r }.encode(&mut out).unwrap();
    let wrong = Blocks::put(&mut b, Codec::DagCbor, &out[..n]).unwrap();
    assert_eq!(Store::publish(&mut b, b"peer/alpha/wrong", 0, &wrong, OWNER), Err(store::Error::Invalid));
    // Not provided in this step: names under peer/ held to one client. Any client that may publish may publish there.
    let raw = Blocks::put(&mut b, Codec::Raw, b"not a record").unwrap();
    assert!(Store::publish(&mut b, b"peer/alpha/raw", 0, &raw, OWNER).is_ok());
}

/// A store's history of a name in a model: each write's id in order (a journal's entries, or a root's publications).
type History = Vec<String>;

/// What a pull should find, from two histories: the same, the local one before the peer's, after it, or neither.
fn truth(local: &History, there: &History) -> Found {
    if local == there { Found::Same }
    else if there.starts_with(local) { Found::Ahead }
    else if local.starts_with(there) { Found::Behind }
    else { Found::Conflict }
}

#[test]
fn two_stores_in_every_order_of_a_bounded_model() {
    // Each step: 0 and 1 append to `j` in A and B, 2 and 3 publish `t` there; 4 and 5 pull the other's offer into A
    // and into B with adopt, 6 and 7 without.
    const STEPS_IN_A_RUN: u32 = 4;
    const KINDS: u32 = 8;
    let small = 1024;
    let (mut runs, mut conflicts, mut followed) = (0, 0, 0);
    for run in 0..KINDS.pow(STEPS_IN_A_RUN) {
        let (mut ma, mut ra, mut mb, mut rb) = (Memory::new(small), Room::new(small), Memory::new(small), Room::new(small));
        let mut stores = [mount(&mut ma, &mut ra), mount(&mut mb, &mut rb)];
        let mut model: [[History; 2]; 2] = Default::default();
        let mut code = run;
        for step in 0..STEPS_IN_A_RUN {
            let kind = code % KINDS;
            code /= KINDS;
            let side = (kind % 2) as usize;
            let id = format!("{run}.{step}.{side}");
            match kind {
                0 | 1 => { append(&mut stores[side], "j", &id); model[side][0].push(id); }
                2 | 3 => { set(&mut stores[side], "t", &id); model[side][1].push(id); }
                _ => {
                    let (to, from, adopt) = (side, 1 - side, kind < 6);
                    let names: Vec<&str> = ["j", "t"].into_iter().filter(|n| head(&stores[from], n).0 > 0).collect();
                    if names.is_empty() { continue; }
                    let copy = offer(&mut stores[from], ["a", "b"][from], &names);
                    let before = [head(&stores[to], "j"), head(&stores[to], "t")];
                    let got = pull(&mut stores[to], &copy, adopt).unwrap();
                    for (k, name) in ["j", "t"].into_iter().enumerate() {
                        if !names.contains(&name) { continue; }
                        let (expected, found) = (truth(&model[to][k], &model[from][k]), found(&got, name));
                        let said = if found == Found::Followed { Found::Ahead } else { found };
                        // A journal by its links, exactly; anything else never ahead or behind but where it is, and every
                        // divergence a conflict.
                        if k == 0 { assert_eq!(said, expected, "run {run} step {step} {name}"); }
                        else { assert!(said == expected || said == Found::Conflict && expected != Found::Same, "run {run} step {step} {name}: {said:?}, {expected:?}"); }
                        assert_eq!(found == Found::Followed, adopt && said == Found::Ahead, "run {run} step {step} {name}");
                        if found == Found::Followed {
                            model[to][k] = model[from][k].clone();
                            assert_eq!(head(&stores[to], name).1, head(&stores[from], name).1);
                            followed += 1;
                        } else {
                            assert_eq!(head(&stores[to], name), before[k], "run {run} step {step} {name}: moved");
                        }
                        conflicts += (found == Found::Conflict) as usize;
                    }
                }
            }
            for (s, m) in stores.iter_mut().zip(&model) {
                if !m[0].is_empty() { assert_eq!(checks(s, "j"), m[0].len() as u64); }
            }
        }
        runs += 1;
    }
    assert_eq!(runs, 4096);
    // The model reached both.
    assert!(conflicts > 0 && followed > 0, "{conflicts} {followed}");
}
