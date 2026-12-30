//! Host tests of storefs/src/fs.rs (issue 311-STO-0032; MC-4.1, 4.7, 4.9): `vfs.wit`'s files and directories over the
//! store's names `fs/<volume>`, through the block store's own logic (blockstore/src/store.rs on a simulated medium).
//! Open, read, write, truncate, list page by page, remove, rename, stat and volume, each change of a directory one
//! publication; a file written, flushed and read back by SHA-256, and random writes against a model; the flush of a
//! directory publishes what is under it at once; a reader's open tree follows other writers' publications; of two
//! writers from one version each publishes its own file, and of two writers of one file the second is told of the
//! conflict, nothing of it is published, and it writes again and publishes (311-STO-0069), as a model of four clients
//! writing at random has it; a publication stopped at each write of the medium leaves the old root or the new one; a client's handles
//! refused to another, a read-only volume refused a change, and a handle allowing no more than its parent; each bound,
//! and each client's share, refused with nothing changed; the errors as `vfs.wit` 2.6 has them. Scopes (311-STO-0037;
//! MC-3.1, 3.4): a scope's root is its directory on its volume alone, and no path leaves it; a read-only scope, or one
//! made through a handle that may not write, refuses every change, and so does each handle opened from it; its first
//! task is its only user, and only its maker names another (`adopt`); it ends with its task, or after a minute unused,
//! and its handles are then invalid; its directory is a path; the table, each client's share and the badges' turn.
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
#[path = "../storefs/src/fs.rs"]
mod fs;

/// `vfs.wit` 2.6's errors, as fs.rs maps to them: checked against the generated libmind/src/idl/vfs.rs below.
mod vfs {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Error { NotFound = 0, Exists = 1, NotEmpty = 2, Invalid = 3, Denied = 4, NoSpace = 5, ReadOnly = 6, Io = 7, Handles = 8, Name = 9, NotDirectory = 10, IsDirectory = 11, Conflict = 12 }
}

use cid::Cid;
use dag::{Builder, CHUNK};
use fs::{Client, Error, Fs, Scoped, CHUNKS, CHUNKS_EACH, CREATE, FILES, FILES_EACH, FILE_MAX, HANDLES, HANDLES_EACH, NEW, PAGE, PATH, SCOPES, SCOPES_EACH, SCOPE_BADGE_FIRST, SCOPE_UNUSED_MS, TREES, TREES_EACH, TRUNCATE, WRITE};
use std::cell::Cell;
use std::collections::BTreeMap;
use store::{hmac_sha256, Crypto, Device, Entry, Extent, Head, Pin, Store, BUFFER, SECTOR};
use tree::Kind::{self, Directory, File};

const SECTORS: usize = 8192;

/// A medium in memory. From write `stop` on (counted from the first), no write is made and no flush done; with `torn`,
/// that write makes its first sector alone.
struct Memory { data: Vec<u8>, writes: usize, stop: Option<usize>, torn: bool }
impl Memory {
    fn new() -> Self { Memory { data: vec![0; SECTORS * SECTOR], writes: 0, stop: None, torn: false } }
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

/// Records sealed by a tag alone (their bytes left plain): storefs needs the store's logic, not its cipher, which
/// tests/blockstore_host.rs covers.
struct Tagged;
impl Crypto for Tagged {
    fn seal(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16] { hmac_sha256(key, &[nonce, aad, data])[..16].try_into().unwrap() }
    fn open(&self, key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], data: &mut [u8], tag: &[u8; 16]) -> bool { hmac_sha256(key, &[nonce, aad, data])[..16] == *tag }
    fn random(&self, _: &mut [u8]) -> bool { false }
}

struct Room { index: Vec<Entry>, heads: Vec<Head>, pins: Vec<Pin>, holes: Vec<Extent>, buffer: Box<[u8; BUFFER]>, scratch: Box<[u8; CHUNK]> }
impl Room {
    fn new() -> Self {
        Room { index: vec![Entry::EMPTY; store::slots_for(SECTORS as u64)], heads: vec![Head::EMPTY; 16], pins: vec![Pin::EMPTY; 4], holes: vec![Extent::EMPTY; 64], buffer: Box::new([0; BUFFER]), scratch: Box::new([0; CHUNK]) }
    }
}

type Local<'a> = Store<'a, &'a mut Memory>;

fn mount<'a>(medium: &'a mut Memory, room: &'a mut Room) -> Local<'a> {
    Store::mount(medium, &Tagged, None, &mut room.index, &mut room.heads, &mut room.pins, &mut room.holes, &mut room.buffer, &mut room.scratch, 0).unwrap()
}

/// The badge storefs publishes with.
const OWNER: u16 = 9;

/// The store's names as a publication sees them.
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

/// A name's current root, as `root` reads it.
impl<D: Device> fs::Roots for Store<'_, D> {
    fn current(&mut self, name: &str) -> Result<(u64, Option<Cid>), dag::Error> { self.snapshot(name.as_bytes()).map_err(|_| dag::Error::Store) }
}

/// The shell's client, which may write; another client with the same badge; an application, which may not.
const USER: Client = Client { pid: 10, badge: 1 };
const OTHER: Client = Client { pid: 11, badge: 1 };
const APP: Client = Client { pid: 12, badge: 0 };

/// The service's predicate: the user's badge writes every volume, others none.
fn writable(badge: u16, _: &str) -> bool { badge == 1 }

/// Runs a test on a thread whose stack holds the service's state while it is made (1400 KiB).
fn run(test: impl FnOnce() + Send + 'static) {
    if let Err(panic) = std::thread::Builder::new().stack_size(64 << 20).spawn(test).unwrap().join() { std::panic::resume_unwind(panic); }
}

/// An entry as `listed` gives it.
fn entry(name: &str, kind: Kind, size: u64) -> (String, Kind, u64) { (name.to_string(), kind, size) }

fn pattern(seed: usize, len: usize) -> Vec<u8> { (0..len).map(|i| ((i * 31 + seed * 7 + 1) % 251) as u8).collect() }

/// The current version of `name`.
fn version(store: &mut Local, name: &str) -> u64 { store.snapshot(name.as_bytes()).unwrap().0 }

/// Writes `data` at `offset` as a client of `vfs.wit` does: 16 KiB a call at most.
fn write_all(fs: &mut Fs, store: &mut Local, client: Client, file: u32, offset: u64, data: &[u8]) {
    for (k, part) in data.chunks(16384).enumerate() { assert_eq!(fs.write(store, client, file, offset + (k * 16384) as u64, part), Ok(part.len())); }
}

/// A file made at `path` below `dir` with `data`, closed: two publications.
fn make(fs: &mut Fs, store: &mut Local, client: Client, dir: u32, path: &str, data: &[u8]) {
    let f = fs.open(store, client, dir, path, WRITE | CREATE | TRUNCATE).unwrap();
    write_all(fs, store, client, f, 0, data);
    fs.close(store, client, f).unwrap();
}

/// A file's bytes, read as a client of `vfs.wit` does, to the size `stat` gives.
fn read_all(fs: &mut Fs, store: &mut Local, client: Client, file: u32) -> Vec<u8> {
    let size = fs.stat(store, client, file).unwrap().size as usize;
    let mut out = vec![0; size];
    let mut done = 0;
    while done < size {
        let n = fs.read(store, client, file, done as u64, &mut out[done..(done + 16384).min(size)]).unwrap();
        assert!(n > 0);
        done += n;
    }
    assert_eq!(fs.read(store, client, file, size as u64, &mut [0; 1]), Ok(0));
    out
}

/// Every entry of a directory, page by page: name, kind, size.
fn listed(fs: &mut Fs, store: &mut Local, client: Client, dir: u32) -> Vec<(String, Kind, u64)> {
    let mut out = Vec::new();
    loop {
        let start = out.len() as u32;
        let n = fs.list(store, client, dir, start, |name, kind, size| out.push((String::from_utf8(name.to_vec()).unwrap(), kind, size))).unwrap();
        assert!(n <= PAGE);
        if n == 0 { return out; }
    }
}

/// Every path under a directory as its tree reads it, the handles opened on the way closed again.
fn seen(fs: &mut Fs, store: &mut Local, client: Client, dir: u32) -> BTreeMap<String, (Kind, u64)> {
    let mut out = BTreeMap::new();
    for (name, kind, size) in listed(fs, store, client, dir) {
        if kind == Directory {
            let sub = fs.open_dir(store, client, dir, &name, false).unwrap();
            for (path, entry) in seen(fs, store, client, sub) { out.insert(format!("{name}/{path}"), entry); }
            fs.close(store, client, sub).unwrap();
        }
        out.insert(name, (kind, size));
    }
    out
}

/// A file's bytes read from the store alone, every block checked.
fn bytes(store: &mut Local, cid: &Cid) -> Vec<u8> {
    let (mut buffer, mut chunk, mut out) = (Box::new([0u8; CHUNK]), Box::new([0u8; CHUNK]), Vec::new());
    dag::each_chunk(store, cid, &mut buffer, &mut chunk, |_, data| { out.extend_from_slice(data); Ok(()) }).unwrap();
    out
}

/// The name's current version, and every path under its root read from the store alone: a directory's entries, or a
/// file's bytes.
fn published(store: &mut Local, name: &str) -> (u64, BTreeMap<String, Result<u64, Vec<u8>>>) {
    let (version, root) = store.snapshot(name.as_bytes()).unwrap();
    let (mut out, mut todo, mut node) = (BTreeMap::new(), root.into_iter().map(|r| (String::new(), r)).collect::<Vec<_>>(), vec![0u8; CHUNK]);
    while let Some((path, cid)) = todo.pop() {
        let len = store.get(&cid, &mut node).unwrap();
        let dir = tree::decode(&node[..len]).unwrap();
        let entries: Vec<_> = (0..dir.len()).map(|i| { let e = dir.entry(i); (String::from_utf8(e.name.to_vec()).unwrap(), e.kind, e.size, e.cid) }).collect();
        for (name, kind, size, cid) in entries {
            let at = if path.is_empty() { name } else { format!("{path}/{name}") };
            match kind {
                Directory => { out.insert(at.clone(), Ok(size)); todo.push((at, cid)); }
                File => { let data = bytes(store, &cid); assert_eq!(data.len() as u64, size); out.insert(at, Err(data)); }
            }
        }
    }
    (version, out)
}

/// Whether every block under `root` is stored, by `tree::walk`.
fn complete(store: &mut Local, root: &Cid) -> u64 {
    let mut buffer = Box::new([0u8; CHUNK]);
    tree::walk(store, root, &mut buffer, 100_000, |s, cid| if Store::has(s, cid) { Ok(()) } else { Err(dag::Error::NotFound) }).unwrap()
}

#[test]
fn each_call_does_what_vfs_wit_says() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        // A volume no name holds yet: the empty tree, its case ignored.
        let r = fs.root(s, USER, "Home", writable).unwrap();
        let v = fs.volume(s, USER, r).unwrap();
        assert_eq!((v.name(), v.writable, v.version, v.root), ("home", true, 0, None));
        let e = fs.stat(s, USER, r).unwrap();
        assert_eq!((e.name(), e.kind, e.size), (&b""[..], Directory, 0));
        for bad in ["", "a/b", "seventeen-bytes-x", "a b"] { assert_eq!(fs.root(s, USER, bad, writable), Err(Error::NotFound), "{bad:?}"); }
        // vfs_server's volumes are not storefs's, whatever their case: a files client asks vfs_server first.
        for theirs in ["ram", "log", "models", "RAM", "Models"] { assert_eq!(fs.root(s, USER, theirs, writable), Err(Error::NotFound), "{theirs}"); }
        assert_eq!(fs::VFS_VOLUMES, ["ram", "log", "models", "apps"]);
        assert_eq!(fs.held(), (1, 1, 0, 0));

        // Directories: those made on the way with `create` are one publication; a path without names is the directory.
        let deep = fs.open_dir(s, USER, r, "/docs//deep/", true).unwrap();
        assert_eq!(published(s, "fs/home"), (1, BTreeMap::from([("docs".into(), Ok(1)), ("docs/deep".into(), Ok(0))])));
        assert_eq!(fs.stat(s, USER, deep).map(|e| (e.name().to_vec(), e.kind, e.size)), Ok((b"deep".to_vec(), Directory, 0)));
        let docs = fs.open_dir(s, USER, r, "docs", true).unwrap();
        let same = fs.open_dir(s, USER, docs, "", false).unwrap();
        assert_eq!(fs.stat(s, USER, same).unwrap().name(), b"docs");
        assert_eq!(version(s, "fs/home"), 1);
        assert_eq!(fs.open_dir(s, USER, r, "none", false), Err(Error::NotFound));
        assert_eq!(fs.open_dir(s, USER, r, "docs/..", false), Err(Error::Invalid));
        assert_eq!(fs.open_dir(s, USER, r, "./docs", false), Err(Error::Invalid));

        // A file made by `open` is one publication; written, read, grown with a gap of zeros, cut and grown again.
        let f = fs.open(s, USER, docs, "a.txt", WRITE | CREATE).unwrap();
        assert_eq!(published(s, "fs/home").1.get("docs/a.txt"), Some(&Err(Vec::new())));
        assert_eq!(fs.write(s, USER, f, 0, b"hello world"), Ok(11));
        let mut out = [0u8; 32];
        assert_eq!(fs.read(s, USER, f, 6, &mut out), Ok(5));
        assert_eq!(&out[..5], b"world");
        assert_eq!(fs.write(s, USER, f, 20, b"!"), Ok(1));
        assert_eq!(read_all(&mut fs, s, USER, f), b"hello world\0\0\0\0\0\0\0\0\0!");
        fs.truncate(s, USER, f, 5).unwrap();
        fs.truncate(s, USER, f, 8).unwrap();
        assert_eq!(read_all(&mut fs, s, USER, f), b"hello\0\0\0");
        let e = fs.stat(s, USER, f).unwrap();
        assert_eq!((e.name(), e.kind, e.size), (&b"a.txt"[..], File, 8));
        // Another handle of the file reads what was written, before it is stored; so does a listing.
        let g = fs.open(s, USER, r, "docs/a.txt", 0).unwrap();
        assert_eq!(read_all(&mut fs, s, USER, g), b"hello\0\0\0");
        assert_eq!(listed(&mut fs, s, USER, docs), [entry("a.txt", File, 8), entry("deep", Directory, 0)]);
        // Refusals.
        assert_eq!(fs.open(s, USER, docs, "a.txt", WRITE | CREATE | NEW), Err(Error::Exists));
        assert_eq!(fs.open(s, USER, r, "docs", 0), Err(Error::IsDirectory));
        assert_eq!(fs.open(s, USER, r, "docs", NEW), Err(Error::Exists));
        assert_eq!(fs.open_dir(s, USER, r, "docs/a.txt", false), Err(Error::NotDirectory));
        assert_eq!(fs.open(s, USER, r, "docs/a.txt/x", 0), Err(Error::NotDirectory));
        assert_eq!(fs.open(s, USER, r, "none/x", WRITE | CREATE), Err(Error::NotFound));
        assert_eq!(fs.open(s, USER, r, "x", NEW), Err(Error::NotFound));
        assert_eq!(fs.open(s, USER, r, "docs/../x", 0), Err(Error::Invalid));
        assert_eq!(fs.open(s, USER, r, "/", 0), Err(Error::Invalid));
        assert_eq!(fs.open(s, USER, r, "a\0b", 0), Err(Error::Name));
        assert_eq!(fs.open(s, USER, f, "x", 0), Err(Error::NotDirectory));
        assert_eq!(fs.read(s, USER, docs, 0, &mut out), Err(Error::IsDirectory));
        assert_eq!(fs.write(s, USER, docs, 0, b"x"), Err(Error::IsDirectory));
        assert_eq!(fs.truncate(s, USER, docs, 0), Err(Error::IsDirectory));
        assert_eq!(fs.list(s, USER, f, 0, |_, _, _| {}), Err(Error::NotDirectory));
        // A file's data waits for a flush or a close of what was written.
        assert_eq!(version(s, "fs/home"), 2);
        fs.close(s, USER, f).unwrap();
        let (version_now, tree) = published(s, "fs/home");
        assert_eq!(version_now, 3);
        assert_eq!(tree.get("docs/a.txt"), Some(&Err(b"hello\0\0\0".to_vec())));
        assert_eq!(tree.get("docs/deep"), Some(&Ok(0)));
        assert_eq!(fs.volume(s, USER, g).map(|v| v.version), Ok(3));

        // Forty files made by `open` alone (handles that may not write), each one publication.
        let p = fs.open_dir(s, USER, r, "p", true).unwrap();
        for k in 0..40 {
            let h = fs.open(s, USER, p, &format!("{k:02}"), CREATE).unwrap();
            assert_eq!(fs.write(s, USER, h, 0, b"x"), Err(Error::Denied));
            fs.close(s, USER, h).unwrap();
        }
        assert_eq!(version(s, "fs/home"), 44);
        // Listed sixteen at a time, in the order of the names; an empty page is the end.
        let mut names = Vec::new();
        for (start, n) in [(0, 16), (16, 16), (32, 8), (40, 0), (99, 0)] {
            assert_eq!(fs.list(s, USER, p, start, |name, kind, size| names.push((String::from_utf8(name.to_vec()).unwrap(), kind, size))), Ok(n), "from {start}");
        }
        assert_eq!(names, (0..40).map(|k| (format!("{k:02}"), File, 0)).collect::<Vec<_>>());

        // Removals, each one publication: a file, whose handles are closed; a directory with entries refused.
        fs.remove(s, USER, r, "docs/a.txt").unwrap();
        assert_eq!((fs.stat(s, USER, g), version(s, "fs/home")), (Err(Error::Invalid), 45));
        assert_eq!(fs.remove(s, USER, r, "docs/a.txt"), Err(Error::NotFound));
        assert_eq!(fs.remove(s, USER, r, "p"), Err(Error::NotEmpty));
        assert_eq!(fs.remove(s, USER, r, ""), Err(Error::Invalid));
        fs.remove(s, USER, p, "00").unwrap();
        assert_eq!((listed(&mut fs, s, USER, p).len(), version(s, "fs/home")), (39, 46));

        // Renames across directory handles, each one publication; the handles of what moves follow it, and a file's
        // data still waits for its close.
        let f = fs.open(s, USER, docs, "b.txt", WRITE | CREATE).unwrap();
        write_all(&mut fs, s, USER, f, 0, b"bravo");
        fs.rename(s, USER, docs, "b.txt", deep, "c.txt").unwrap();
        assert_eq!(fs.stat(s, USER, f).unwrap().name(), b"c.txt");
        fs.rename(s, USER, r, "docs/deep", p, "moved").unwrap();
        assert_eq!((fs.stat(s, USER, deep).unwrap().name(), fs.stat(s, USER, f).unwrap().name()), (&b"moved"[..], &b"c.txt"[..]));
        assert_eq!(listed(&mut fs, s, USER, deep), [entry("c.txt", File, 5)]);
        let (version_now, tree) = published(s, "fs/home");
        assert_eq!((version_now, tree.get("p/moved/c.txt")), (49, Some(&Err(Vec::new()))));
        assert_eq!(fs.rename(s, USER, r, "p", deep, "p"), Err(Error::Invalid));
        assert_eq!(fs.rename(s, USER, r, "p/01", r, "docs"), Err(Error::Exists));
        assert_eq!(fs.rename(s, USER, r, "none", r, "x"), Err(Error::NotFound));
        assert_eq!(fs.rename(s, USER, docs, "", r, "x"), Err(Error::Invalid));
        assert_eq!(version(s, "fs/home"), 49);
        // Its close stores it where it is now.
        fs.close(s, USER, f).unwrap();
        let (version_now, tree) = published(s, "fs/home");
        assert_eq!(version_now, 50);
        assert_eq!(tree.get("p/moved/c.txt"), Some(&Err(b"bravo".to_vec())));
        assert_eq!((tree.get("docs"), tree.get("p"), tree.contains_key("p/00")), (Some(&Ok(0)), Some(&Ok(40)), false));
        // A later root of the volume reads it as published.
        let other = fs.root(s, OTHER, "home", writable).unwrap();
        let read = seen(&mut fs, s, OTHER, other);
        assert_eq!(read.len(), tree.len());
        assert!(tree.iter().all(|(path, entry)| read[path] == match entry { Ok(n) => (Directory, *n), Err(data) => (File, data.len() as u64) }));
        for h in [r, deep, docs, same, p] { fs.close(s, USER, h).unwrap(); }
        fs.close(s, OTHER, other).unwrap();
        assert_eq!(fs.held(), (0, 0, 0, 0));
    });
}

#[test]
fn a_file_written_flushed_and_read_back_matches_by_sha256() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        // Three chunks and some, in pieces that do not fall on chunks.
        let data = pattern(1, 3 * CHUNK + 4321);
        let f = fs.open(s, USER, r, "big.bin", WRITE | CREATE | TRUNCATE).unwrap();
        for (k, piece) in data.chunks(5000).enumerate() { assert_eq!(fs.write(s, USER, f, (k * 5000) as u64, piece), Ok(piece.len())); }
        fs.flush(s, USER, f).unwrap();
        assert_eq!(fs.held().3, 0);
        let digest = sha256::digest(&data);
        assert_eq!(sha256::digest(&read_all(&mut fs, s, USER, f)), digest);
        // From the store alone, and through another client's root.
        let (version_now, tree) = published(s, "fs/home");
        assert_eq!(version_now, 2);
        match &tree["big.bin"] { Err(stored) => assert_eq!(sha256::digest(stored), digest), other => panic!("{other:?}") }
        let app = fs.root(s, APP, "home", writable).unwrap();
        let g = fs.open(s, APP, app, "big.bin", 0).unwrap();
        assert_eq!(sha256::digest(&read_all(&mut fs, s, APP, g)), digest);
        // Changed in place across a chunk's end: the rest is read from the object it was.
        let mut model = data.clone();
        let patch = pattern(9, 100);
        write_all(&mut fs, s, USER, f, CHUNK as u64 - 50, &patch);
        model[CHUNK - 50..CHUNK + 50].copy_from_slice(&patch);
        assert_eq!(fs.held().3, 2);
        fs.close(s, USER, f).unwrap();
        let (version_now, tree) = published(s, "fs/home");
        assert_eq!((version_now, &tree["big.bin"]), (3, &Err(model.clone())));
        // The reader's open file follows the name: it reads the new version.
        assert_eq!(sha256::digest(&read_all(&mut fs, s, APP, g)), sha256::digest(&model));
        fs.close(s, APP, g).unwrap();
        fs.close(s, APP, app).unwrap();

        // Random writes, cuts and growths of one file against a model, stored now and then.
        let f = fs.open(s, USER, r, "big.bin", WRITE).unwrap();
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |n: u64| { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; rng % n };
        for step in 0..400 {
            match next(4) {
                0 | 1 => {
                    let (offset, len) = (next(model.len() as u64 + 3000), 1 + next(20000) as usize);
                    let piece = pattern(step, len);
                    match fs.write(s, USER, f, offset, &piece[..len.min(16384)]) {
                        Ok(n) => {
                            let end = offset as usize + n;
                            if model.len() < end { model.resize(end, 0); }
                            model[offset as usize..end].copy_from_slice(&piece[..n]);
                        }
                        Err(Error::Full) => fs.flush(s, USER, f).unwrap(),
                        Err(e) => panic!("step {step}: {e:?}"),
                    }
                }
                2 => {
                    let size = next(5 * CHUNK as u64);
                    fs.truncate(s, USER, f, size).unwrap();
                    model.resize(size as usize, 0);
                }
                _ => fs.flush(s, USER, f).unwrap(),
            }
            assert_eq!(read_all(&mut fs, s, USER, f), model, "step {step}");
        }
        fs.close(s, USER, f).unwrap();
        assert_eq!(published(s, "fs/home").1["big.bin"], Err(model));
    });
}

#[test]
fn a_flush_of_a_directory_publishes_every_file_written_under_it_at_once() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        let a = fs.open_dir(s, USER, r, "a", true).unwrap();
        let x = fs.open(s, USER, a, "x", WRITE | CREATE).unwrap();
        assert_eq!(fs.open(s, USER, r, "b/y", WRITE | CREATE), Err(Error::NotFound));
        fs.open_dir(s, USER, r, "b", true).and_then(|b| fs.close(s, USER, b)).unwrap();
        let y = fs.open(s, USER, r, "b/y", WRITE | CREATE).unwrap();
        assert_eq!(version(s, "fs/home"), 4);
        write_all(&mut fs, s, USER, x, 0, &pattern(1, CHUNK + 1));
        write_all(&mut fs, s, USER, y, 0, b"yankee");
        // The flush of `a` stores what was written below it, one publication; `b/y` stays as it was made, empty.
        fs.flush(s, USER, a).unwrap();
        let (version_now, tree) = published(s, "fs/home");
        assert_eq!(version_now, 5);
        assert_eq!((&tree["a/x"], &tree["b/y"]), (&Err(pattern(1, CHUNK + 1)), &Err(Vec::new())));
        // The root's flush takes the rest; a flush with nothing changed publishes nothing.
        fs.flush(s, USER, r).unwrap();
        assert_eq!(published(s, "fs/home"), (6, BTreeMap::from([("a".into(), Ok(1)), ("a/x".into(), Err(pattern(1, CHUNK + 1))), ("b".into(), Ok(1)), ("b/y".into(), Err(b"yankee".to_vec()))])));
        fs.flush(s, USER, r).unwrap();
        for h in [x, y, a, r] { fs.close(s, USER, h).unwrap(); }
        assert_eq!(version(s, "fs/home"), 6);
        // A directory's edits are published at once: nothing waits for the tree's last handle.
        let r = fs.root(s, USER, "home", writable).unwrap();
        fs.open_dir(s, USER, r, "c", true).and_then(|c| fs.close(s, USER, c)).unwrap();
        fs.remove(s, USER, r, "b/y").unwrap();
        fs.close(s, USER, r).unwrap();
        assert_eq!(version(s, "fs/home"), 8);
        let r = fs.root(s, USER, "home", writable).unwrap();
        assert_eq!(listed(&mut fs, s, USER, r), [entry("a", Directory, 1), entry("b", Directory, 0), entry("c", Directory, 0)]);
    });
}

/// 311-STO-0067: a removal closes the handles of what it removes and the client is not told. The number it still holds
/// names nothing, also once its slot is given to another file.
#[test]
fn a_number_whose_file_was_removed_names_no_other_file() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        // The same removal by the client itself and by another program, whose version the tree follows.
        let other = fs.root(s, OTHER, "home", writable).unwrap();
        for (by, dir) in [(USER, r), (OTHER, other)] {
            let old = fs.open(s, USER, r, "old", WRITE | CREATE).unwrap();
            fs.remove(s, by, dir, "old").unwrap();
            assert_eq!(listed(&mut fs, s, USER, r), []);
            let next = fs.open(s, USER, r, "next", WRITE | CREATE).unwrap();
            assert_eq!(old & 0xFF, next & 0xFF, "the lowest free slot is given");
            write_all(&mut fs, s, USER, next, 0, b"next's");
            assert_eq!(fs.write(s, USER, old, 0, b"old's"), Err(Error::Invalid));
            assert_eq!(fs.read(s, USER, old, 0, &mut [0; 8]), Err(Error::Invalid));
            assert_eq!(fs.truncate(s, USER, old, 0), Err(Error::Invalid));
            assert_eq!((fs.stat(s, USER, old), fs.flush(s, USER, old), fs.close(s, USER, old)), (Err(Error::Invalid), Err(Error::Invalid), Err(Error::Invalid)));
            assert_eq!(read_all(&mut fs, s, USER, next), b"next's");
            fs.close(s, USER, next).unwrap();
            fs.remove(s, USER, r, "next").unwrap();
        }
        // A number closed by its own client, and numbers no handle was given.
        let f = fs.open(s, USER, r, "f", CREATE).unwrap();
        fs.close(s, USER, f).unwrap();
        let g = fs.open(s, USER, r, "f", 0).unwrap();
        for id in [f, g & 0xFF, g + 1, g | 0xFF, g + 0x100, u32::MAX] { assert_eq!(fs.stat(s, USER, id), Err(Error::Invalid), "{id:#x}"); }
        assert!(fs.stat(s, USER, g).is_ok());
    });
}

#[test]
fn a_tree_that_holds_nothing_unpublished_follows_the_name() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let w = fs.root(s, USER, "home", writable).unwrap();
        make(&mut fs, s, USER, w, "notes", b"one");
        // A reader keeps its root, a file and a directory open.
        let rd = fs.root(s, APP, "home", writable).unwrap();
        let f = fs.open(s, APP, rd, "notes", 0).unwrap();
        assert_eq!(read_all(&mut fs, s, APP, f), b"one");
        // Each publication of the writer is read through them.
        make(&mut fs, s, USER, w, "notes", b"two!");
        assert_eq!(read_all(&mut fs, s, APP, f), b"two!");
        fs.open_dir(s, USER, w, "new", true).and_then(|d| fs.close(s, USER, d)).unwrap();
        assert_eq!(listed(&mut fs, s, APP, rd), [entry("new", Directory, 0), entry("notes", File, 4)]);
        let dir = fs.open_dir(s, APP, rd, "new", false).unwrap();
        assert_eq!(fs.volume(s, APP, rd).map(|v| v.version), Ok(version(s, "fs/home")));
        // What the writer removes, the reader's handles of it are closed, as a removal closes them.
        fs.remove(s, USER, w, "notes").unwrap();
        fs.remove(s, USER, w, "new").unwrap();
        assert_eq!((fs.stat(s, APP, f), fs.stat(s, APP, dir)), (Err(Error::Invalid), Err(Error::Invalid)));
        assert_eq!(listed(&mut fs, s, APP, rd), []);
        assert_eq!(fs.held_by(APP), (1, 1, 0, 0));
        // A tree that holds unpublished data stays at the version it read.
        let other = fs.root(s, OTHER, "home", writable).unwrap();
        let g = fs.open(s, OTHER, other, "mine", WRITE | CREATE).unwrap();
        write_all(&mut fs, s, OTHER, g, 0, b"draft");
        let before = version(s, "fs/home");
        make(&mut fs, s, USER, w, "later", b"x");
        assert_eq!(fs.volume(s, OTHER, other).map(|v| v.version), Ok(before));
        assert_eq!(listed(&mut fs, s, OTHER, other), [entry("mine", File, 5)]);
        assert_eq!(listed(&mut fs, s, APP, rd), [entry("later", File, 1), entry("mine", File, 0)]);
    });
}

/// A change of `path` on volume `name` by a writer that is not a client of storefs, as `blocks` makes one.
fn by_blocks(store: &mut Local, name: &str, path: &str, data: &[u8]) {
    let mut builder = Box::new(Builder::new());
    builder.write(store, data).unwrap();
    let (file, size) = builder.finish(store).unwrap();
    let mut tree = Box::new(worktree::Worktree::new());
    let (version, root) = store.snapshot(name.as_bytes()).unwrap();
    tree.start(root, version);
    tree.replace(store, path, &file, size).unwrap();
    tree.publish(store, name).unwrap();
}

/// The store with another writer's change made before each of the next `left` publications, after storefs looked at the name.
struct Raced<'a, 'b> { store: &'a mut Local<'b>, left: usize, path: &'static str }
impl dag::Blocks for Raced<'_, '_> {
    fn put(&mut self, codec: cid::Codec, data: &[u8]) -> Result<Cid, dag::Error> { dag::Blocks::put(self.store, codec, data) }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> { dag::Blocks::get(self.store, cid, out) }
    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> { dag::Blocks::has(self.store, cid) }
}
impl worktree::Names for Raced<'_, '_> {
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<Option<u64>, dag::Error> {
        if self.left > 0 {
            self.left -= 1;
            by_blocks(self.store, name, self.path, &pattern(self.left + 100, 20));
        }
        worktree::Names::publish(self.store, name, expected, root)
    }
    fn version(&mut self, name: &str) -> Result<u64, dag::Error> { worktree::Names::version(self.store, name) }
}
impl fs::Roots for Raced<'_, '_> {
    fn current(&mut self, name: &str) -> Result<(u64, Option<Cid>), dag::Error> { fs::Roots::current(self.store, name) }
}

#[test]
fn of_two_writers_from_one_version_each_publishes_its_file_and_one_file_is_the_firsts() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let first = fs.root(s, USER, "home", writable).unwrap();
        for (name, data) in [("a", &b"a0"[..]), ("b", b"b0"), ("shared", b"one")] { make(&mut fs, s, USER, first, name, data); }
        let read = version(s, "fs/home");
        // Both write from that version, one file of each and one both write.
        let second = fs.root(s, OTHER, "home", writable).unwrap();
        let open = |fs: &mut Fs, s: &mut Local, client, dir, name: &str, data: &[u8]| {
            let f = fs.open(s, client, dir, name, WRITE).unwrap();
            write_all(fs, s, client, f, 0, data);
            f
        };
        let (f, i) = (open(&mut fs, s, USER, first, "a", b"alpha"), open(&mut fs, s, USER, first, "shared", b"the first's"));
        let (g, h) = (open(&mut fs, s, OTHER, second, "b", b"bravo"), open(&mut fs, s, OTHER, second, "shared", b"the second's"));
        fs.close(s, USER, f).unwrap();
        // The second's tree holds unpublished data: it reads the version it read until it publishes.
        assert_eq!(listed(&mut fs, s, OTHER, second)[0], entry("a", File, 2));
        // Its own file goes on the first's version, which stays; what it wrote to the other is still held.
        fs.close(s, OTHER, g).unwrap();
        assert_eq!(listed(&mut fs, s, OTHER, second), [entry("a", File, 5), entry("b", File, 5), entry("shared", File, 12)]);
        fs.close(s, USER, i).unwrap();
        let (now, tree) = published(s, "fs/home");
        assert_eq!((now, &tree["a"], &tree["b"], &tree["shared"]), (read + 3, &Err(b"alpha".to_vec()), &Err(b"bravo".to_vec()), &Err(b"the first's".to_vec())));
        // The file both wrote is the first's: the second is told, nothing of it is published, and its handle answers the
        // conflict to every call until it is closed.
        let refused = Err(Error::Conflict { read: read + 2, current: read + 3 });
        assert_eq!(fs.flush(s, OTHER, h), refused);
        assert_eq!(refused.unwrap_err().wire(), vfs::Error::Conflict);
        assert_eq!(published(s, "fs/home"), (now, tree));
        assert_eq!(fs.held_by(OTHER).3, 0);
        assert_eq!(fs.write(s, OTHER, h, 0, b"x"), refused.map(|()| 1));
        assert_eq!(fs.truncate(s, OTHER, h, 0), refused);
        assert_eq!(fs.flush(s, OTHER, h), refused);
        assert_eq!(fs.read(s, OTHER, h, 0, &mut [0; 4]), refused.map(|()| 0));
        assert_eq!(fs.stat(s, OTHER, h).map(|e| e.size), refused.map(|()| 0));
        assert_eq!(fs.close(s, OTHER, h), refused);
        assert_eq!(fs.stat(s, OTHER, h), Err(Error::Invalid));
        // It reads what the first wrote, writes again and publishes.
        let h = fs.open(s, OTHER, second, "shared", WRITE).unwrap();
        assert_eq!(read_all(&mut fs, s, OTHER, h), b"the first's");
        write_all(&mut fs, s, OTHER, h, 0, b"the second's");
        fs.close(s, OTHER, h).unwrap();
        let (now, tree) = published(s, "fs/home");
        assert_eq!((now, &tree["shared"]), (read + 4, &Err(b"the second's".to_vec())));
        // A file emptied, removed, moved or put in a directory's place by the first meanwhile is a conflict too; one it
        // wrote the same bytes to is not, being the same object.
        for (k, told) in [(0, true), (1, true), (2, true), (3, true), (4, false)] {
            make(&mut fs, s, USER, first, "x", b"x0");
            let h = open(&mut fs, s, OTHER, second, "x", b"x1");
            match k {
                0 => fs.open(s, USER, first, "x", WRITE | TRUNCATE).and_then(|f| fs.close(s, USER, f)).unwrap(),
                1 => fs.remove(s, USER, first, "x").unwrap(),
                2 => fs.rename(s, USER, first, "x", first, "y").unwrap(),
                3 => { fs.remove(s, USER, first, "x").unwrap(); mkdir(&mut fs, s, USER, first, "x"); }
                _ => make(&mut fs, s, USER, first, "x", b"x0"),
            }
            let before = published(s, "fs/home");
            let closed = fs.close(s, OTHER, h);
            assert_eq!(matches!(closed, Err(Error::Conflict { .. })), told, "{k}: {closed:?}");
            assert_eq!(fs.held_by(OTHER), (1, 1, 0, 0), "{k}");
            if told { assert_eq!(published(s, "fs/home"), before, "{k}"); } else { assert_eq!(published(s, "fs/home").1["x"], Err(b"x1".to_vec())); }
            fs.remove(s, USER, first, if k == 2 { "y" } else { "x" }).or_else(|e| if k == 1 { Ok(()) } else { Err(e) }).unwrap();
        }
    });
}

#[test]
fn a_directorys_flush_publishes_none_of_its_files_when_another_wrote_one_and_keeps_the_others() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let first = fs.root(s, USER, "home", writable).unwrap();
        for name in ["d/x", "d/y", "z"] { mkdir(&mut fs, s, USER, first, "d"); make(&mut fs, s, USER, first, name, b"old"); }
        let second = fs.root(s, OTHER, "home", writable).unwrap();
        let d = fs.open_dir(s, OTHER, second, "d", false).unwrap();
        let files = ["d/x", "d/y", "z"].map(|name| { let f = fs.open(s, OTHER, second, name, WRITE).unwrap(); write_all(&mut fs, s, OTHER, f, 0, b"second"); f });
        make(&mut fs, s, USER, first, "d/x", b"first");
        let before = published(s, "fs/home");
        assert!(matches!(fs.flush(s, OTHER, d), Err(Error::Conflict { .. })));
        assert_eq!(published(s, "fs/home"), before);
        // What it wrote to the others is held yet, and goes in one version once the file in conflict is closed.
        assert!(matches!(fs.close(s, OTHER, files[0]), Err(Error::Conflict { .. })));
        fs.flush(s, OTHER, second).unwrap();
        let (now, tree) = published(s, "fs/home");
        assert_eq!((now, &tree["d/x"], &tree["d/y"], &tree["z"]), (before.0 + 1, &Err(b"first".to_vec()), &Err(b"second".to_vec()), &Err(b"second".to_vec())));
        // The directory gone with its files: told, and only its handle and theirs end.
        write_all(&mut fs, s, OTHER, files[1], 0, b"SECOND");
        write_all(&mut fs, s, OTHER, files[2], 0, b"SECOND");
        for path in ["d/x", "d/y", "d"] { fs.remove(s, USER, first, path).unwrap(); }
        assert!(matches!(fs.flush(s, OTHER, d), Err(Error::Conflict { .. })));
        assert_eq!(fs.flush(s, OTHER, d), Err(Error::Invalid));
        assert!(matches!(fs.close(s, OTHER, files[1]), Err(Error::Conflict { .. })));
        fs.close(s, OTHER, files[2]).unwrap();
        assert_eq!(published(s, "fs/home").1, BTreeMap::from([("z".to_string(), Err(b"SECOND".to_vec()))]));
        fs.close(s, OTHER, second).unwrap();
        assert_eq!(fs.held_by(OTHER), (0, 0, 0, 0));
    });
}

#[test]
fn a_change_of_a_directory_is_one_publication_on_the_names_current_version() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let first = fs.root(s, USER, "home", writable).unwrap();
        make(&mut fs, s, USER, first, "x", b"x0");
        // The second holds unpublished data, so its tree stays where it was; the first publishes.
        let second = fs.root(s, OTHER, "home", writable).unwrap();
        let g = fs.open(s, OTHER, second, "x", WRITE).unwrap();
        write_all(&mut fs, s, OTHER, g, 0, b"draft");
        mkdir(&mut fs, s, USER, first, "m");
        let read = version(s, "fs/home");
        // Each change of the second's is made on the first's version, one publication each, and what it wrote is held.
        let n = fs.open_dir(s, OTHER, second, "n", true).unwrap();
        fs.rename(s, OTHER, second, "m", n, "m").unwrap();
        fs.open(s, OTHER, n, "new", CREATE).and_then(|f| fs.close(s, OTHER, f)).unwrap();
        fs.remove(s, OTHER, n, "new").unwrap();
        assert_eq!(version(s, "fs/home"), read + 4);
        assert_eq!(published(s, "fs/home").1, BTreeMap::from([("n".into(), Ok(1)), ("n/m".into(), Ok(0)), ("x".into(), Err(b"x0".to_vec()))]));
        assert_eq!(fs.held_by(OTHER).3, 1);
        fs.flush(s, OTHER, g).unwrap();
        assert_eq!(published(s, "fs/home").1["x"], Err(b"draft".to_vec()));
        // A handle that may not write drops nothing of its tree by a change it is refused.
        let r = fs.root(s, APP, "home", writable).unwrap();
        assert_eq!((fs.open_dir(s, APP, r, "q", true), fs.remove(s, APP, r, "x")), (Err(Error::Denied), Err(Error::Denied)));
    });
}

#[test]
fn a_writer_that_is_no_client_between_the_look_and_the_publication_loses_nobodys_file() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        for name in ["a", "b"] { make(&mut fs, s, USER, r, name, b"old"); }
        let f = fs.open(s, USER, r, "a", WRITE).unwrap();
        // Another file changed under it three times: the flush is made again on each version and both are there.
        write_all(&mut fs, s, USER, f, 0, b"new");
        let at = version(s, "fs/home");
        fs.flush(&mut Raced { store: s, left: 3, path: "b" }, USER, f).unwrap();
        let (now, tree) = published(s, "fs/home");
        assert_eq!((now, &tree["a"], &tree["b"]), (at + 4, &Err(b"new".to_vec()), &Err(pattern(100, 20))));
        // More often than it tries: told, nothing published, and what was written is held for another flush.
        write_all(&mut fs, s, USER, f, 0, b"NEW");
        assert!(matches!(fs.flush(&mut Raced { store: s, left: 9, path: "b" }, USER, f), Err(Error::Conflict { .. })));
        assert_eq!((published(s, "fs/home").1["a"].clone(), fs.held_by(USER).3), (Err(b"new".to_vec()), 1));
        fs.flush(s, USER, f).unwrap();
        assert_eq!(published(s, "fs/home").1["a"], Err(b"NEW".to_vec()));
        // The very file changed: told, and the other's stays.
        write_all(&mut fs, s, USER, f, 0, b"mine");
        assert!(matches!(fs.close(&mut Raced { store: s, left: 1, path: "a" }, USER, f), Err(Error::Conflict { .. })));
        assert_eq!(published(s, "fs/home").1["a"], Err(pattern(100, 20)));
        // A change of a directory is told, with nothing changed, and made when asked again.
        let before = published(s, "fs/home").1.len();
        assert!(matches!(fs.open_dir(&mut Raced { store: s, left: 1, path: "b" }, USER, r, "d", true), Err(Error::Conflict { .. })));
        assert_eq!(published(s, "fs/home").1.len(), before);
        fs.open_dir(s, USER, r, "d", true).unwrap();
    });
}

/// The store with the chunks read and put through it counted, and one chunk it says is damaged.
struct Counted<'a, 'b> { store: &'a mut Local<'b>, read: usize, put: usize, damaged: Option<Cid> }
impl dag::Blocks for Counted<'_, '_> {
    fn put(&mut self, codec: cid::Codec, data: &[u8]) -> Result<Cid, dag::Error> { self.put += (codec == cid::Codec::Raw) as usize; dag::Blocks::put(self.store, codec, data) }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        self.read += (cid.codec() == cid::Codec::Raw) as usize;
        if self.damaged == Some(*cid) { return Err(dag::Error::Corrupt); }
        dag::Blocks::get(self.store, cid, out)
    }
    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> { dag::Blocks::has(self.store, cid) }
}
impl worktree::Names for Counted<'_, '_> {
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<Option<u64>, dag::Error> { worktree::Names::publish(self.store, name, expected, root) }
    fn version(&mut self, name: &str) -> Result<u64, dag::Error> { worktree::Names::version(self.store, name) }
}
impl fs::Roots for Counted<'_, '_> {
    fn current(&mut self, name: &str) -> Result<(u64, Option<Cid>), dag::Error> { fs::Roots::current(self.store, name) }
}

#[test]
fn a_flush_stores_the_chunks_that_changed_and_reads_none_of_the_others() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let r = fs.root(&mut store, USER, "home", writable).unwrap();
        // A file of 20 chunks and a short one, written as `mind::fs` writes a long one: a flush when its share is held.
        let mut data = pattern(1, 20 * CHUNK + 100);
        for (k, chunk) in data.chunks_mut(CHUNK).enumerate() { chunk[0] = k as u8; }
        let f = fs.open(&mut store, USER, r, "long", WRITE | CREATE).unwrap();
        let mut s = Counted { store: &mut store, read: 0, put: 0, damaged: None };
        for (k, part) in data.chunks(4096).enumerate() {
            let at = (k * 4096) as u64;
            if fs.write(&mut s, USER, f, at, part) == Err(Error::Full) {
                fs.flush(&mut s, USER, f).unwrap();
                assert_eq!(fs.write(&mut s, USER, f, at, part), Ok(part.len()));
            }
        }
        fs.flush(&mut s, USER, f).unwrap();
        // Each chunk put once, none read.
        assert_eq!((s.put, s.read), (21, 0));
        let same = |s: &mut Counted, data: &[u8]| {
            let mut builder = Box::new(Builder::new());
            let (version, tree) = published(s.store, "fs/home");
            assert!(version > 2 && tree["long"] == Err(data.to_vec()));
            // The object is the one the same bytes give written at once.
            builder.write(s.store, data).unwrap();
            let (root, _) = builder.finish(s.store).unwrap();
            let mut tree = Box::new(worktree::Worktree::new());
            let (version, at) = s.store.snapshot(b"fs/home").unwrap();
            tree.start(at, version);
            assert_eq!(tree.lookup(s.store, "long").unwrap().cid, Some(root));
        };
        same(&mut s, &data);
        // Some bytes across the end of one chunk: those two read to be changed, and stored.
        (s.put, s.read) = (0, 0);
        fs.write(&mut s, USER, f, (10 * CHUNK - 2) as u64, b"abcd").unwrap();
        fs.flush(&mut s, USER, f).unwrap();
        assert_eq!((s.put, s.read), (2, 2));
        data[10 * CHUNK - 2..10 * CHUNK + 2].copy_from_slice(b"abcd");
        same(&mut s, &data);
        // A damaged chunk that no write touches does not refuse a flush of the file, and a read of it says so.
        s.damaged = Some(Cid::of(cid::Codec::Raw, &data[2 * CHUNK..3 * CHUNK]));
        fs.write(&mut s, USER, f, 0, b"new").unwrap();
        fs.flush(&mut s, USER, f).unwrap();
        assert_eq!(fs.read(&mut s, USER, f, (2 * CHUNK) as u64, &mut [0; 9]), Err(Error::Store(dag::Error::Corrupt)));
        s.damaged = None;
        data[..3].copy_from_slice(b"new");
        same(&mut s, &data);
        // Cut within a chunk: that one read and stored. Made longer: the short last one, and the zeros after it once.
        (s.put, s.read) = (0, 0);
        fs.truncate(&mut s, USER, f, (14 * CHUNK + 9) as u64).unwrap();
        fs.flush(&mut s, USER, f).unwrap();
        assert_eq!((s.put, s.read), (1, 1));
        data.truncate(14 * CHUNK + 9);
        same(&mut s, &data);
        (s.put, s.read) = (0, 0);
        fs.truncate(&mut s, USER, f, (16 * CHUNK) as u64).unwrap();
        fs.flush(&mut s, USER, f).unwrap();
        assert_eq!((s.put, s.read), (2, 1));
        data.resize(16 * CHUNK, 0);
        same(&mut s, &data);
        // Cut at a chunk's end: nothing to read or store but the node.
        (s.put, s.read) = (0, 0);
        fs.truncate(&mut s, USER, f, (9 * CHUNK) as u64).unwrap();
        fs.flush(&mut s, USER, f).unwrap();
        assert_eq!((s.put, s.read), (0, 0));
        data.truncate(9 * CHUNK);
        same(&mut s, &data);
        // Cut and made longer with no flush between: what was past the cut is zeros, not the old bytes.
        fs.truncate(&mut s, USER, f, (3 * CHUNK + 5) as u64).unwrap();
        fs.truncate(&mut s, USER, f, (6 * CHUNK + 1) as u64).unwrap();
        fs.close(&mut s, USER, f).unwrap();
        data.truncate(3 * CHUNK + 5);
        data.resize(6 * CHUNK + 1, 0);
        same(&mut s, &data);
        // A file of one chunk written again: its flush stores the chunk and reads it once, for the size the entry gets.
        for bytes in [b"first", b"again"] {
            let small = fs.open(&mut s, USER, r, "small", WRITE | CREATE).unwrap();
            fs.write(&mut s, USER, small, 0, bytes).unwrap();
            (s.put, s.read) = (0, 0);
            fs.close(&mut s, USER, small).unwrap();
            assert_eq!((s.put, s.read), (1, 1));
        }
        assert_eq!(published(s.store, "fs/home").1["small"], Err(b"again".to_vec()));
    });
}

/// The loader's client (`mind::fs::BADGE_OWNERS`) and a program's own directory `own:<name>/` it makes for task `pid`.
const LOADER: Client = Client { pid: 5, badge: 8 };
fn own(fs: &mut Fs, store: &mut Local, name: &str, pid: u64) -> Client {
    let r = fs.root(store, LOADER, "own", every).unwrap();
    let d = fs.open_dir(store, LOADER, r, name, true).unwrap();
    let (badge, _) = fs.scope(store, LOADER, d, true, 0, mint).unwrap();
    for h in [d, r] { fs.close(store, LOADER, h).unwrap(); }
    fs.adopt(LOADER, badge, pid).unwrap();
    Client { pid, badge }
}

#[test]
fn programs_with_directories_of_their_own_on_one_volume_lose_nothing_to_each_other() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        // As many programs as the loader may give a directory; each writes its file as `mind::fs::own::write` does, the
        // file emptied, written and flushed, all of them that fit between one's writes and its flush.
        let programs: Vec<Client> = (0..SCOPES_EACH as u64).map(|n| own(&mut fs, s, &format!("p{n:02}"), 100 + n)).collect();
        for round in 0..3usize {
            for group in programs.chunks(TREES) {
                let open: Vec<(u32, u32)> = group.iter().map(|&p| {
                    let r = fs.root(s, p, "own", every).unwrap();
                    (r, fs.open(s, p, r, "state", WRITE | CREATE | TRUNCATE).unwrap())
                }).collect();
                for (&p, &(_, f)) in group.iter().zip(&open) { write_all(&mut fs, s, p, f, 0, &pattern(round * 100 + p.pid as usize, 3000)); }
                for (&p, &(r, f)) in group.iter().zip(&open) { fs.flush(s, p, f).unwrap(); for h in [f, r] { fs.close(s, p, h).unwrap(); } }
            }
            let tree = published(s, "fs/own").1;
            for (n, p) in programs.iter().enumerate() { assert_eq!(tree[&format!("p{n:02}/state")], Err(pattern(round * 100 + p.pid as usize, 3000)), "{round} {n}"); }
        }
        // A directory made for a program that starts, while one holds what it wrote, loses nothing either.
        let p = programs[0];
        let r = fs.root(s, p, "own", every).unwrap();
        let f = fs.open(s, p, r, "state", WRITE | TRUNCATE).unwrap();
        write_all(&mut fs, s, p, f, 0, b"held");
        fs.sweep_scopes(1, |pid| pid != programs[1].pid, |_, _| {});
        own(&mut fs, s, "late", 99);
        fs.close(s, p, f).unwrap();
        let tree = published(s, "fs/own").1;
        assert_eq!((&tree["p00/state"], &tree["late"]), (&Err(b"held".to_vec()), &Ok(0)));
    });
}

#[test]
fn files_written_at_random_by_four_clients_are_as_a_model_has_them() {
    run(|| {
        let (mut published_ok, mut told, mut gone) = (0, 0, 0);
        for seed in 1..=60u64 {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut random = move |n: usize| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 20) as usize % n };
            let mut medium = Memory::new();
            let mut room = Room::new();
            let mut store = mount(&mut medium, &mut room);
            let mut fs = Box::new(Fs::new());
            let s = &mut store;
            // Two tasks of one program and one of another in their own directories, and a client of the whole volume.
            let clients = [own(&mut fs, s, "a", 30), own(&mut fs, s, "a", 31), own(&mut fs, s, "b", 32), USER];
            let at = ["a/", "a/", "b/", ""];
            let roots = clients.map(|c| fs.root(s, c, "own", every).unwrap());
            // The files as published, and what each client holds: a path, its handle and, once written, the bytes it wrote
            // from, the bytes it wrote and whether its tree met another's change of the file since.
            let mut model: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            type Open = (String, u32, Option<(Vec<u8>, Vec<u8>, bool)>);
            let mut held: [Vec<Open>; 4] = Default::default();
            // A client's tree follows the name: what it wrote to a file another changed is dropped.
            let follow = |held: &mut Vec<Open>, model: &BTreeMap<String, Vec<u8>>| for (path, _, written) in held.iter_mut() {
                if let Some((from, _, dropped)) = written { *dropped |= model.get(path) != Some(from); }
            };
            for step in 0..220 {
                let c = random(4);
                let name = ["f", "g"][random(2)];
                let own = if c == 3 { format!("{}{name}", ["a/", "b/"][random(2)]) } else { name.to_string() };
                let path = format!("{}{own}", at[c]);
                let k = held[c].iter().position(|(p, ..)| *p == path);
                match (random(8), k) {
                    (0 | 1, None) => {
                        let mode = [WRITE | CREATE, WRITE | CREATE | TRUNCATE][random(2)];
                        follow(&mut held[c], &model);
                        let f = fs.open(s, clients[c], roots[c], &own, mode).unwrap();
                        let now = model.entry(path.clone()).or_default();
                        if mode & TRUNCATE != 0 { now.clear(); }
                        held[c].push((path, f, None));
                    }
                    (2 | 3, Some(k)) => {
                        let (_, f, written) = &mut held[c][k];
                        if written.is_none() {
                            // Its tree may have followed a removal, which closed the handle.
                            if fs.stat(s, clients[c], *f) == Err(Error::Invalid) { gone += 1; held[c].remove(k); continue; }
                            let from = read_all(&mut fs, s, clients[c], *f);
                            *written = Some((from.clone(), from, false));
                        }
                        let data = pattern(random(200), 1 + random(40));
                        let (_, w, dropped) = written.as_mut().unwrap();
                        let wrote = fs.write(s, clients[c], *f, 0, &data);
                        assert_eq!(matches!(wrote, Err(Error::Conflict { .. })), *dropped, "{seed} {step}: {wrote:?}");
                        if let Ok(n) = wrote { if w.len() < n { w.resize(n, 0); } w[..n].copy_from_slice(&data); }
                    }
                    (4 | 5, Some(k)) => {
                        if held[c][k].2.as_ref().is_some_and(|(.., dropped)| !dropped) { follow(&mut held[c], &model); }
                        let (path, f, written) = held[c].remove(k);
                        let closed = fs.close(s, clients[c], f);
                        // Told exactly when another changed the file since.
                        match written {
                            None => assert!(matches!(closed, Ok(()) | Err(Error::Invalid)), "{seed} {step}: {closed:?}"),
                            Some((.., true)) => { told += 1; assert!(matches!(closed, Err(Error::Conflict { .. })), "{seed} {step}: {closed:?}"); }
                            Some((_, bytes, false)) => { published_ok += 1; assert_eq!(closed, Ok(()), "{seed} {step}"); model.insert(path, bytes); }
                        }
                    }
                    (6, None) if model.contains_key(&path) => { follow(&mut held[c], &model); fs.remove(s, clients[c], roots[c], &own).unwrap(); model.remove(&path); }
                    _ => {}
                }
                let files: BTreeMap<String, Vec<u8>> = published(s, "fs/own").1.into_iter().filter_map(|(p, e)| e.err().map(|b| (p, b))).collect();
                assert_eq!(files, model, "{seed} {step}");
            }
        }
        assert!(published_ok > 400 && told > 100 && gone > 10, "{published_ok} {told} {gone}");
    });
}

#[test]
fn a_publication_stopped_at_any_write_leaves_the_old_root_or_the_new_never_a_mix() {
    // Two files written, in `a/b` (two chunks) and `c`, while a move and the files' making were published; the root then
    // flushed on a medium that stops at write `k` of that flush (not made, or `torn`: its first sector alone). Names of
    // 200 bytes make each node changed more than a sector. Returns the writes of the flush, what it answered, and the
    // medium.
    let long = |k: usize| format!("{}{k}", "f".repeat(200));
    let flush = move |stop: Option<(usize, bool)>| -> (usize, Result<(), Error>, Memory) {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let (answer, writes);
        {
            let mut store = mount(&mut medium, &mut room);
            let s = &mut store;
            let mut fs = Box::new(Fs::new());
            let r = fs.root(s, USER, "home", writable).unwrap();
            for dir in ["a/b", "c"] { fs.open_dir(s, USER, r, dir, true).and_then(|d| fs.close(s, USER, d)).unwrap(); }
            make(&mut fs, s, USER, r, &format!("a/b/{}", long(0)), &pattern(0, 100));
            let f = fs.open(s, USER, r, &format!("a/b/{}", long(1)), WRITE | CREATE).unwrap();
            write_all(&mut fs, s, USER, f, 0, &pattern(1, 2 * CHUNK));
            let g = fs.open(s, USER, r, &format!("c/{}", long(2)), WRITE | CREATE).unwrap();
            write_all(&mut fs, s, USER, g, 0, &pattern(2, 300));
            fs.rename(s, USER, r, &format!("a/b/{}", long(0)), r, &long(0)).unwrap();
            let start = s.device().writes;
            if let Some((k, torn)) = stop {
                s.device().stop = Some(start + k);
                s.device().torn = torn;
            }
            answer = fs.flush(s, USER, r);
            writes = s.device().writes - start;
        }
        medium.stop = None;
        (writes, answer, medium)
    };
    // A new store on the medium: the name's version and root, its tree whole.
    let mounted = |mut medium: Memory| {
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let (version, root) = store.resolve(b"fs/home").unwrap();
        complete(&mut store, &root);
        (version, root, published(&mut store, "fs/home").1)
    };
    run(move || {
        // Not stopped: three chunks, a node over two, four directories (a/b, a, c, the root) and the name's record.
        let (writes, answer, medium) = flush(None);
        let (version_new, new, new_tree) = mounted(medium);
        assert_eq!((writes, answer), (9, Ok(())));
        let (_, answer, medium) = flush(Some((1, false)));
        let (version_old, old, old_tree) = mounted(medium);
        assert_eq!(version_new, version_old + 1);
        assert!(answer.is_err() && old != new);
        assert!(old_tree.keys().eq(new_tree.keys()) && old_tree[&format!("c/{}", long(2))] == Err(Vec::new()) && new_tree[&format!("c/{}", long(2))] == Err(pattern(2, 300)));
        let mut newer = 0;
        for k in 1..=writes {
            for torn in [false, true] {
                let (_, answer, medium) = flush(Some((k, torn)));
                match mounted(medium) {
                    (v, root, tree) if v == version_old => assert_eq!((root, tree, answer.is_ok()), (old, old_tree.clone(), false), "write {k}, torn {torn}"),
                    (v, root, tree) if v == version_new => { assert_eq!((root, tree), (new, new_tree.clone()), "write {k}, torn {torn}"); newer += 1; }
                    (v, ..) => panic!("version {v} at write {k}, torn {torn}"),
                }
            }
        }
        // Only the name's record, written whole in its one sector before the medium stopped, publishes the new root.
        assert_eq!(newer, 1);
    });
}

#[test]
fn a_clients_handles_are_its_own_and_none_allows_more_than_the_one_it_came_from() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        let f = fs.open(s, USER, r, "notes", WRITE | CREATE).unwrap();
        write_all(&mut fs, s, USER, f, 0, b"mine");
        fs.flush(s, USER, f).unwrap();
        // Another PID, or the same PID with another badge, holds none of them.
        for stranger in [OTHER, Client { pid: USER.pid, badge: 0 }, APP] {
            for h in [r, f, 63, 64, u32::MAX] {
                assert_eq!(fs.stat(s, stranger, h), Err(Error::Invalid));
                assert_eq!(fs.open(s, stranger, h, "notes", 0), Err(Error::Invalid));
                assert_eq!(fs.open_dir(s, stranger, h, "", false), Err(Error::Invalid));
                assert_eq!(fs.read(s, stranger, h, 0, &mut [0; 4]), Err(Error::Invalid));
                assert_eq!(fs.write(s, stranger, h, 0, b"theirs"), Err(Error::Invalid));
                assert_eq!(fs.truncate(s, stranger, h, 0), Err(Error::Invalid));
                assert_eq!(fs.list(s, stranger, h, 0, |_, _, _| {}), Err(Error::Invalid));
                assert_eq!(fs.remove(s, stranger, h, "notes"), Err(Error::Invalid));
                assert_eq!(fs.rename(s, stranger, h, "notes", h, "x"), Err(Error::Invalid));
                assert_eq!(fs.volume(s, stranger, h), Err(Error::Invalid));
                assert_eq!(fs.flush(s, stranger, h), Err(Error::Invalid));
                assert_eq!(fs.close(s, stranger, h), Err(Error::Invalid));
            }
        }
        assert_eq!(read_all(&mut fs, s, USER, f), b"mine");
        // Two handles of one client from two trees are not one tree.
        let r2 = fs.root(s, USER, "home", writable).unwrap();
        assert_eq!(fs.rename(s, USER, r, "notes", r2, "x"), Err(Error::Invalid));

        // A volume the badge may not write: read, never changed.
        let app = fs.root(s, APP, "home", writable).unwrap();
        assert_eq!(fs.volume(s, APP, app).map(|v| v.writable), Ok(false));
        for mode in [WRITE, CREATE, TRUNCATE, WRITE | CREATE | TRUNCATE] {
            assert_eq!(fs.open(s, APP, app, "notes", mode), Err(Error::Denied));
            assert_eq!(fs.open(s, APP, app, "new", mode), Err(Error::Denied));
        }
        assert_eq!(fs.open_dir(s, APP, app, "dir", true), Err(Error::Denied));
        assert_eq!(fs.remove(s, APP, app, "notes"), Err(Error::Denied));
        assert_eq!(fs.rename(s, APP, app, "notes", app, "x"), Err(Error::Denied));
        let g = fs.open(s, APP, app, "notes", 0).unwrap();
        assert_eq!(read_all(&mut fs, s, APP, g), b"mine");
        assert_eq!((fs.write(s, APP, g, 0, b"x"), fs.truncate(s, APP, g, 0)), (Err(Error::Denied), Err(Error::Denied)));
        let d = fs.open_dir(s, APP, app, "", true).unwrap();
        assert_eq!(fs.open(s, APP, d, "notes", WRITE), Err(Error::Denied));
        // Its flush has nothing to publish.
        fs.flush(s, APP, app).unwrap();
        fs.flush(s, APP, g).unwrap();
        assert_eq!(version(s, "fs/home"), 2);

        // A writer's handle opened to read allows no write, and one below a directory no more than it.
        let read = fs.open(s, USER, r, "notes", 0).unwrap();
        assert_eq!((fs.write(s, USER, read, 0, b"x"), fs.truncate(s, USER, read, 0)), (Err(Error::Denied), Err(Error::Denied)));
        let below = fs.open_dir(s, USER, r, "below", true).unwrap();
        assert_eq!(fs.volume(s, USER, below).map(|v| v.writable), Ok(true));
        let below_app = fs.open_dir(s, APP, d, "", false).unwrap();
        assert_eq!(fs.volume(s, APP, below_app).map(|v| v.writable), Ok(false));

        // A client that ended: its handles are closed, and what it did not publish is dropped.
        write_all(&mut fs, s, USER, f, 0, b"lost");
        let before = fs.held();
        assert_eq!(fs.forget(|pid| pid == USER.pid), 5);
        assert_eq!(fs.held(), (before.0 - 5, before.1 - 2, before.2 - 1, 0));
        assert_eq!(fs.stat(s, USER, r), Err(Error::Invalid));
        assert_eq!(published(s, "fs/home"), (3, BTreeMap::from([("below".into(), Ok(0)), ("notes".into(), Err(b"mine".to_vec()))])));
    });
}

#[test]
fn each_bound_is_refused_with_nothing_changed() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;

        // TREES: two roots a client, eight in all.
        let mine: Vec<u32> = (0..TREES_EACH).map(|k| fs.root(s, USER, &format!("v{k}"), writable).unwrap()).collect();
        let before = fs.held();
        assert_eq!(fs.root(s, USER, "more", writable), Err(Error::Handles));
        let others = |k: usize| Client { pid: 50 + (k / TREES_EACH) as u64, badge: 1 };
        let theirs: Vec<u32> = (0..TREES - TREES_EACH).map(|k| fs.root(s, others(k), &format!("w{k}"), writable).unwrap()).collect();
        assert_eq!(fs.held().1, TREES);
        assert_eq!(fs.root(s, APP, "v0", writable), Err(Error::Handles));
        assert_eq!(fs.held(), (before.0 + TREES - TREES_EACH, TREES, 0, 0));
        for &h in &mine[1..] { fs.close(s, USER, h).unwrap(); }
        for (k, &h) in theirs.iter().enumerate() { fs.close(s, others(k), h).unwrap(); }
        let r = mine[0];

        // FILES: sixteen a client, each made by its open; the one refused is not made.
        let files: Vec<u32> = (0..FILES_EACH).map(|k| fs.open(s, USER, r, &format!("f{k:02}"), CREATE).unwrap()).collect();
        let (before, tree, at) = (fs.held(), seen(&mut fs, s, USER, r), version(s, "fs/v0"));
        assert_eq!(fs.open(s, USER, r, "one-more", WRITE | CREATE), Err(Error::Handles));
        assert_eq!((fs.held(), seen(&mut fs, s, USER, r), version(s, "fs/v0")), (before, tree, at));
        // A file open already is shared, not another.
        let again = fs.open(s, USER, r, "f00", 0).unwrap();
        assert_eq!(fs.held_by(USER).2, FILES_EACH);

        // HANDLES: thirty-two a client.
        let mut dirs = Vec::new();
        while let Ok(h) = fs.open_dir(s, USER, r, "", false) { dirs.push(h); }
        let before = fs.held();
        assert_eq!(fs.held_by(USER).0, HANDLES_EACH);
        assert_eq!(fs.open_dir(s, USER, r, "", false), Err(Error::Handles));
        assert_eq!(fs.open(s, USER, r, "f00", 0), Err(Error::Handles));
        assert_eq!(fs.root(s, USER, "v1", writable), Err(Error::Handles));
        assert_eq!(fs.held(), before);
        for h in dirs.into_iter().chain(files).chain([again]) { fs.close(s, USER, h).unwrap(); }
        assert_eq!(fs.held(), (1, 1, 0, 0));

        // CHUNKS: eight a client, one for each chunk a write changed; a write that needs more than are left takes none.
        let f = fs.open(s, USER, r, "chunks", WRITE | CREATE).unwrap();
        for k in 0..CHUNKS_EACH - 1 { fs.write(s, USER, f, (k * CHUNK) as u64, &[k as u8 + 1]).unwrap(); }
        let model = read_all(&mut fs, s, USER, f);
        let before = fs.held();
        assert_eq!(before.3, CHUNKS_EACH - 1);
        assert_eq!(fs.write(s, USER, f, (CHUNKS_EACH * CHUNK - 10) as u64, &[7; 20]), Err(Error::Full));
        assert_eq!(fs.held(), before);
        assert_eq!(read_all(&mut fs, s, USER, f), model);
        // One more fits; then a flush lets them go, and the write is made.
        fs.write(s, USER, f, ((CHUNKS_EACH - 1) * CHUNK) as u64, &[1]).unwrap();
        assert_eq!(fs.write(s, USER, f, (CHUNKS_EACH * CHUNK) as u64, &[1]), Err(Error::Full));
        fs.flush(s, USER, f).unwrap();
        assert_eq!(fs.held().3, 0);
        fs.write(s, USER, f, (CHUNKS_EACH * CHUNK - 10) as u64, &[7; 20]).unwrap();
        fs.close(s, USER, f).unwrap();
        assert_eq!(published(s, "fs/v0").1["chunks"].as_ref().map_err(Vec::len), Err(CHUNKS_EACH * CHUNK + 10));

        // FILE_MAX: a write or a truncation that would make a file larger is refused, nothing changed.
        let f = fs.open(s, USER, r, "max", WRITE | CREATE).unwrap();
        fs.write(s, USER, f, FILE_MAX - 1, &[7]).unwrap();
        let before = fs.held();
        assert_eq!(fs.write(s, USER, f, FILE_MAX - 1, &[7, 7]), Err(Error::TooLarge));
        assert_eq!(fs.write(s, USER, f, FILE_MAX, &[7]), Err(Error::TooLarge));
        assert_eq!(fs.truncate(s, USER, f, FILE_MAX + 1), Err(Error::TooLarge));
        assert_eq!(Error::TooLarge.wire(), vfs::Error::NoSpace);
        assert_eq!((fs.held(), fs.stat(s, USER, f).map(|e| e.size)), (before, Ok(FILE_MAX)));
        let mut last = [0; 2];
        assert_eq!((fs.read(s, USER, f, FILE_MAX - 1, &mut last), last), (Ok(1), [7, 0]));
        fs.truncate(s, USER, f, 10).unwrap();
        fs.close(s, USER, f).unwrap();
        assert_eq!(published(s, "fs/v0").1["max"], Err(vec![0; 10]));
        assert_eq!(FILE_MAX, 64 << 20);

        // PATH: two names of 255 bytes fit a handle's path, a third does not; nothing is made.
        let name = "n".repeat(255);
        let two = fs.open_dir(s, USER, r, &format!("{name}/{name}"), true).unwrap();
        let (tree, at) = (seen(&mut fs, s, USER, r), version(s, "fs/v0"));
        assert_eq!(fs.open_dir(s, USER, two, &name, true), Err(Error::TooLarge));
        assert_eq!(fs.open_dir(s, USER, r, &format!("x/{name}/{name}"), true), Err(Error::TooLarge));
        assert_eq!((seen(&mut fs, s, USER, r), version(s, "fs/v0")), (tree.clone(), at));
        assert!(2 * 255 + 1 <= PATH && 3 * 255 + 2 > PATH);
        // A move whose handles' paths would not fit is refused before it is made.
        fs.open_dir(s, USER, r, "x", true).and_then(|x| fs.close(s, USER, x)).unwrap();
        assert_eq!(fs.rename(s, USER, r, &name, r, &format!("x/{}", "m".repeat(255))), Err(Error::TooLarge));
        assert_eq!(seen(&mut fs, s, USER, r), tree.into_iter().chain([("x".into(), (Directory, 0))]).collect());
        fs.close(s, USER, two).unwrap();

        // tree::DEPTH: a path of 32 directories is refused at the last, and none of it is made.
        let (tree, at) = (seen(&mut fs, s, USER, r), version(s, "fs/v0"));
        assert_eq!(fs.open_dir(s, USER, r, &vec!["d"; tree::DEPTH].join("/"), true), Err(Error::TooLarge));
        assert_eq!((seen(&mut fs, s, USER, r), version(s, "fs/v0")), (tree, at));

        // The working tree's DIRS: three files 31 directories down in three branches, flushed at once. The first two
        // take 63 directories; the third is put after they are published, so the flush publishes twice.
        let branches: Vec<String> = (0..3).map(|k| format!("b{k}/{}", vec!["n"; tree::DEPTH - 2].join("/"))).collect();
        let written: Vec<u32> = branches.iter().enumerate().map(|(k, branch)| {
            fs.open_dir(s, USER, r, branch, true).and_then(|d| fs.close(s, USER, d)).unwrap();
            let f = fs.open(s, USER, r, &format!("{branch}/f"), WRITE | CREATE).unwrap();
            write_all(&mut fs, s, USER, f, 0, &pattern(k, 10));
            f
        }).collect();
        let at = version(s, "fs/v0");
        fs.flush(s, USER, r).unwrap();
        let (now, tree) = published(s, "fs/v0");
        assert_eq!(now, at + 2);
        for (k, branch) in branches.iter().enumerate() { assert_eq!(tree[&format!("{branch}/f")], Err(pattern(k, 10)), "{branch}"); }
        for f in written { fs.close(s, USER, f).unwrap(); }
        fs.close(s, USER, r).unwrap();
        assert_eq!(fs.held(), (0, 0, 0, 0));
    });
}

#[test]
fn a_client_holds_at_most_its_share_of_each_table_and_another_still_gets_its_own() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        // A client takes its share of each: trees, files, chunks, then handles.
        fn take(fs: &mut Fs, s: &mut Local, client: Client, volumes: [&str; 2]) -> ([u32; 2], u32) {
            let roots = volumes.map(|v| fs.root(s, client, v, writable).unwrap());
            let f = fs.open(s, client, roots[0], "data", WRITE | CREATE).unwrap();
            for k in 1..FILES_EACH { fs.open(s, client, roots[0], &format!("f{k:02}"), CREATE).unwrap(); }
            for k in 0..CHUNKS_EACH { fs.write(s, client, f, (k * CHUNK) as u64, &[1]).unwrap(); }
            while fs.open_dir(s, client, roots[1], "", false).is_ok() {}
            assert_eq!(fs.held_by(client), (HANDLES_EACH, TREES_EACH, FILES_EACH, CHUNKS_EACH));
            // Past it, each is refused with nothing changed.
            let before = fs.held();
            assert_eq!(fs.root(s, client, "more", writable), Err(Error::Handles));
            assert_eq!(fs.open_dir(s, client, roots[0], "", false), Err(Error::Handles));
            assert_eq!(fs.open(s, client, roots[0], "data", 0), Err(Error::Handles));
            assert_eq!(fs.write(s, client, f, (CHUNKS_EACH * CHUNK) as u64, &[1]), Err(Error::Full));
            assert_eq!(fs.held(), before);
            (roots, f)
        }
        let (_, f) = take(&mut fs, s, USER, ["v0", "v1"]);
        assert_eq!(fs.held(), (HANDLES_EACH, TREES_EACH, FILES_EACH, CHUNKS_EACH));
        // Another client still gets a root, handles, a file and chunks: as many as the first.
        let (_, theirs) = take(&mut fs, s, OTHER, ["w0", "w1"]);
        assert_eq!(fs.held(), (HANDLES, 2 * TREES_EACH, FILES, 2 * CHUNKS_EACH));
        assert_eq!((HANDLES, 4 * TREES_EACH, FILES, 4 * CHUNKS_EACH), (2 * HANDLES_EACH, TREES, 2 * FILES_EACH, CHUNKS));
        assert_eq!(fs.root(s, APP, "v0", writable), Err(Error::Handles));
        // Chunks one client gives back are not another's past its share; what an ended client held, a third may take.
        fs.flush(s, USER, f).unwrap();
        assert_eq!(fs.held_by(USER).3, 0);
        assert_eq!(fs.write(s, OTHER, theirs, (CHUNKS_EACH * CHUNK) as u64, &[1]), Err(Error::Full));
        assert_eq!(fs.forget(|pid| pid == USER.pid), HANDLES_EACH);
        assert_eq!(fs.root(s, APP, "v0", writable).map(|_| fs.held_by(APP)), Ok((1, 1, 0, 0)));
    });
}

#[test]
fn the_errors_are_vfs_wits() {
    // The stand-in above is vfs.wit 2.6's enum as generated, `conflict` among it (311-KRN-0189).
    let generated = include_str!("../libmind/src/idl/vfs.rs");
    assert!(generated.contains("pub const VERSION: (u8, u8, u8) = (2, 6, 0);"));
    assert!(generated.contains("pub enum Error { #[default] NotFound = 0, Exists = 1, NotEmpty = 2, Invalid = 3, Denied = 4, NoSpace = 5, ReadOnly = 6, Io = 7, Handles = 8, Name = 9, NotDirectory = 10, IsDirectory = 11, Conflict = 12 }"));
    let modes = include_str!("../libmind/src/fs.rs");
    for (name, value) in [("MODE_WRITE", WRITE), ("MODE_CREATE", CREATE), ("MODE_TRUNCATE", TRUNCATE), ("MODE_NEW", NEW)] {
        assert!(modes.contains(&format!("pub const {name}: u8 = {value};")), "{name}");
    }
    use vfs::Error as V;
    for (error, wire) in [
        (Error::NotFound, V::NotFound), (Error::Exists, V::Exists), (Error::NotEmpty, V::NotEmpty), (Error::Invalid, V::Invalid),
        (Error::Denied, V::Denied), (Error::Name, V::Name), (Error::NotDirectory, V::NotDirectory), (Error::IsDirectory, V::IsDirectory),
        (Error::Handles, V::Handles), (Error::Full, V::NoSpace), (Error::TooLarge, V::NoSpace), (Error::Store(dag::Error::Full), V::NoSpace),
        (Error::Conflict { read: 1, current: 2 }, V::Conflict), (Error::Store(dag::Error::Corrupt), V::Io), (Error::Store(dag::Error::NotFound), V::Io),
    ] {
        assert_eq!(error.wire(), wire, "{error:?}");
    }
    // The working tree's errors, as storefs reports them.
    for (inner, outer) in [
        (worktree::Error::Inside, Error::Invalid), (worktree::Error::Full, Error::Full), (worktree::Error::TooLarge, Error::TooLarge),
        (worktree::Error::Conflict { read: 3, current: 4 }, Error::Conflict { read: 3, current: 4 }), (worktree::Error::Store(dag::Error::Shape), Error::Store(dag::Error::Shape)),
    ] {
        assert_eq!(Error::from(inner), outer);
    }
}

#[test]
fn a_volume_whose_root_is_no_directory_is_refused() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let mut builder = Box::new(Builder::new());
        builder.write(s, b"not a directory").unwrap();
        let (file, _) = builder.finish(s).unwrap();
        s.publish(b"fs/odd", 0, &file, OWNER).unwrap();
        assert_eq!(fs.root(s, USER, "odd", writable), Err(Error::NotDirectory));
        assert_eq!(fs.held(), (0, 0, 0, 0));
    });
}

/// The capability the service's `mint` makes for a scope's badge, in these tests.
fn mint(badge: u16) -> Option<usize> { Some(1000 + badge as usize) }

/// A predicate that lets every badge write: a scope's client writes only as its scope says, whatever it answers.
fn every(_: u16, _: &str) -> bool { true }

/// The tasks scopes are lent to.
const P: u64 = 20;
const Q: u64 = 21;

/// A directory made at `path` below `dir`.
fn mkdir(fs: &mut Fs, store: &mut Local, client: Client, dir: u32, path: &str) { fs.open_dir(store, client, dir, path, true).and_then(|d| fs.close(store, client, d)).unwrap(); }

#[test]
fn a_scopes_root_is_its_directory_on_its_volume_alone_and_no_path_leaves_it() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        make(&mut fs, s, USER, r, "top.txt", b"top");
        mkdir(&mut fs, s, USER, r, "docs/sub");
        make(&mut fs, s, USER, r, "docs/a.txt", b"alpha");
        make(&mut fs, s, USER, r, "docs/sub/b.txt", b"bravo");
        let w = fs.root(s, USER, "work", writable).unwrap();
        make(&mut fs, s, USER, w, "w.txt", b"work");
        let docs = fs.open_dir(s, USER, r, "docs", false).unwrap();
        let (badge, cap) = fs.scope(s, USER, docs, false, 0, mint).unwrap();
        assert_eq!((badge, cap), (SCOPE_BADGE_FIRST, 1000 + SCOPE_BADGE_FIRST as usize));
        assert_eq!(fs.scoped(badge), Some(Scoped { writable: false, maker: USER, user: None, volume: "home", path: "docs" }));
        let p = Client { pid: P, badge };
        // Its root of the volume, in any case, is the directory, at the name's current version.
        let root = fs.root(s, p, "HOME", every).unwrap();
        assert_eq!(fs.stat(s, p, root).map(|e| (e.name().to_vec(), e.kind)), Ok((b"docs".to_vec(), Directory)));
        assert_eq!(listed(&mut fs, s, p, root), [entry("a.txt", File, 5), entry("sub", Directory, 1)]);
        let v = fs.volume(s, p, root).unwrap();
        assert_eq!((v.name(), v.writable, v.version), ("home", false, version(s, "fs/home")));
        let a = fs.open(s, p, root, "a.txt", 0).unwrap();
        assert_eq!(read_all(&mut fs, s, p, a), b"alpha");
        let sub = fs.open_dir(s, p, root, "/sub/", false).unwrap();
        assert_eq!(listed(&mut fs, s, p, sub), [entry("b.txt", File, 5)]);
        // No path leaves it: `.` and `..` are refused, and a path from `/` is below it all the same.
        for path in ["..", "../docs", "sub/../..", "./sub", "sub/../../top.txt", "../work"] {
            assert_eq!(fs.open_dir(s, p, root, path, false), Err(Error::Invalid), "{path}");
            assert_eq!(fs.open(s, p, root, path, 0), Err(Error::Invalid), "{path}");
        }
        assert_eq!(fs.open(s, p, sub, "../a.txt", 0), Err(Error::Invalid));
        assert_eq!((fs.open(s, p, root, "/top.txt", 0), fs.open(s, p, root, "top.txt", 0)), (Err(Error::NotFound), Err(Error::NotFound)));
        assert_eq!((fs.remove(s, p, root, ""), fs.rename(s, p, root, "", sub, "x")), (Err(Error::Invalid), Err(Error::Invalid)));
        // Every other volume is refused, a store volume, vfs_server's, the boot disk's or no volume.
        for other in ["work", "homes", "ram", "models", "", "a/b"] { assert_eq!(fs.root(s, p, other, every), Err(Error::Denied), "{other:?}"); }
        assert_eq!(fs.held_by(p), (3, 1, 1, 0));
        // A scope of a volume's root reads all of it, and does not write.
        let (whole, _) = fs.scope(s, USER, r, false, 0, mint).unwrap();
        let q = Client { pid: Q, badge: whole };
        let all = fs.root(s, q, "home", every).unwrap();
        assert_eq!(listed(&mut fs, s, q, all), [entry("docs", Directory, 2), entry("top.txt", File, 3)]);
        assert_eq!((fs.open(s, q, all, "top.txt", WRITE), fs.root(s, q, "work", every)), (Err(Error::Denied), Err(Error::Denied)));
        // A scope's directory is its handle's path from the volume's root, a scope's own handle's too.
        let user_sub = fs.open_dir(s, USER, docs, "sub", false).unwrap();
        let (below, _) = fs.scope(s, USER, user_sub, true, 0, mint).unwrap();
        assert_eq!(fs.scoped(below), Some(Scoped { writable: true, maker: USER, user: None, volume: "home", path: "docs/sub" }));
        let (theirs, _) = fs.scope(s, p, sub, true, 0, mint).unwrap();
        assert_eq!(fs.scoped(theirs), Some(Scoped { writable: false, maker: p, user: None, volume: "home", path: "docs/sub" }));
        assert_eq!(fs.scoped(whole).map(|x| x.path), Some(""));
        // A scope is made of a directory handle of the caller's alone, nothing made otherwise.
        let made = fs.scopes_held();
        assert_eq!(fs.scope(s, p, a, false, 0, mint), Err(Error::NotDirectory));
        assert_eq!(fs.scope(s, USER, a, false, 0, mint), Err(Error::Invalid));
        assert_eq!(fs.scope(s, OTHER, docs, false, 0, mint), Err(Error::Invalid));
        assert_eq!(fs.scope(s, USER, 99, false, 0, mint), Err(Error::Invalid));
        assert_eq!(fs.scopes_held(), made);
    });
}

#[test]
fn a_read_only_scope_and_each_handle_from_it_refuse_every_change_and_a_writable_one_writes_there_alone() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        make(&mut fs, s, USER, r, "top.txt", b"top");
        mkdir(&mut fs, s, USER, r, "docs/sub");
        make(&mut fs, s, USER, r, "docs/a.txt", b"alpha");
        let docs = fs.open_dir(s, USER, r, "docs", false).unwrap();
        let app = fs.root(s, APP, "home", writable).unwrap();
        let app_docs = fs.open_dir(s, APP, app, "docs", false).unwrap();
        // Asked read-only through a handle that may write, and asked writable through one that may not.
        let (asked, _) = fs.scope(s, USER, docs, false, 0, mint).unwrap();
        let (narrow, _) = fs.scope(s, APP, app_docs, true, 0, mint).unwrap();
        // A scope keeps its directory's path, not the handle it was made of.
        for h in [app_docs, app] { fs.close(s, APP, h).unwrap(); }
        let before = published(s, "fs/home");
        for (k, badge) in [asked, narrow].into_iter().enumerate() {
            assert_eq!(fs.scoped(badge).map(|x| x.writable), Some(false));
            let p = Client { pid: P + k as u64, badge };
            // The service's predicate is not asked: the scope says.
            let root = fs.root(s, p, "home", every).unwrap();
            assert_eq!(fs.volume(s, p, root).map(|v| v.writable), Ok(false));
            let sub = fs.open_dir(s, p, root, "sub", false).unwrap();
            let same = fs.open_dir(s, p, root, "", true).unwrap();
            for dir in [root, sub, same] {
                assert_eq!(fs.volume(s, p, dir).map(|v| v.writable), Ok(false));
                for mode in [WRITE, CREATE, TRUNCATE, WRITE | CREATE | TRUNCATE, CREATE | NEW] {
                    assert_eq!(fs.open(s, p, dir, "new", mode), Err(Error::Denied), "{mode}");
                }
                assert_eq!(fs.open_dir(s, p, dir, "made", true), Err(Error::Denied));
                fs.flush(s, p, dir).unwrap();
            }
            for mode in [WRITE, TRUNCATE, WRITE | TRUNCATE] { assert_eq!(fs.open(s, p, root, "a.txt", mode), Err(Error::Denied), "{mode}"); }
            assert_eq!((fs.remove(s, p, root, "a.txt"), fs.remove(s, p, root, "sub")), (Err(Error::Denied), Err(Error::Denied)));
            assert_eq!(fs.rename(s, p, root, "a.txt", sub, "a.txt"), Err(Error::Denied));
            let file = fs.open(s, p, root, "a.txt", 0).unwrap();
            assert_eq!((fs.write(s, p, file, 0, b"x"), fs.truncate(s, p, file, 0)), (Err(Error::Denied), Err(Error::Denied)));
            fs.flush(s, p, file).unwrap();
            fs.close(s, p, file).unwrap();
            // A scope made of its handle, asked writable, does not write either.
            let (deeper, _) = fs.scope(s, p, sub, true, 0, mint).unwrap();
            let d = Client { pid: 30 + k as u64, badge: deeper };
            let below = fs.root(s, d, "home", every).unwrap();
            assert_eq!(fs.open(s, d, below, "new", WRITE | CREATE), Err(Error::Denied));
            for h in [root, sub, same] { fs.close(s, p, h).unwrap(); }
            fs.close(s, d, below).unwrap();
        }
        assert_eq!(published(s, "fs/home"), before);

        // A writable scope writes in its directory, the predicate saying no, and nowhere else.
        let (rw, _) = fs.scope(s, USER, docs, true, 0, mint).unwrap();
        let w = Client { pid: 40, badge: rw };
        let root = fs.root(s, w, "home", |_, _| false).unwrap();
        assert_eq!(fs.volume(s, w, root).map(|v| v.writable), Ok(true));
        make(&mut fs, s, w, root, "b.txt", b"bravo");
        mkdir(&mut fs, s, w, root, "sub/deeper");
        fs.remove(s, w, root, "a.txt").unwrap();
        let (_, tree) = published(s, "fs/home");
        assert_eq!(tree.keys().map(String::as_str).collect::<Vec<_>>(), ["docs", "docs/b.txt", "docs/sub", "docs/sub/deeper", "top.txt"]);
        assert_eq!((&tree["docs/b.txt"], &tree["top.txt"]), (&Err(b"bravo".to_vec()), &Err(b"top".to_vec())));
        // A handle of it opened to read does not write; a scope of its handle writes in that directory alone.
        let f = fs.open(s, w, root, "b.txt", 0).unwrap();
        assert_eq!(fs.write(s, w, f, 0, b"x"), Err(Error::Denied));
        let sub = fs.open_dir(s, w, root, "sub", false).unwrap();
        let (deeper, _) = fs.scope(s, w, sub, true, 0, mint).unwrap();
        let d = Client { pid: 41, badge: deeper };
        let below = fs.root(s, d, "home", every).unwrap();
        make(&mut fs, s, d, below, "x.txt", b"x");
        assert_eq!(listed(&mut fs, s, d, below), [entry("deeper", Directory, 0), entry("x.txt", File, 1)]);
        assert_eq!(published(s, "fs/home").1.keys().filter(|k| !tree.contains_key(*k)).collect::<Vec<_>>(), ["docs/sub/x.txt"]);
    });
}

#[test]
fn a_scopes_first_task_is_its_only_user_and_only_its_maker_names_another() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        let docs = fs.open_dir(s, USER, r, "docs", true).unwrap();
        let (one, _) = fs.scope(s, USER, docs, false, 0, mint).unwrap();
        let (p, q) = (Client { pid: P, badge: one }, Client { pid: Q, badge: one });
        let root = fs.root(s, p, "home", every).unwrap();
        assert_eq!(fs.scoped(one).unwrap().user, Some(P));
        // Another task holding a copy is refused, and the first task's handles are not its own.
        assert_eq!(fs.root(s, q, "home", every), Err(Error::Denied));
        assert_eq!(fs.list(s, q, root, 0, |_, _, _| {}), Err(Error::Invalid));
        assert_eq!(fs.held_by(q), (0, 0, 0, 0));
        // The first task to ask a root takes it up, whatever the root answers.
        let (two, _) = fs.scope(s, USER, docs, false, 0, mint).unwrap();
        assert_eq!(fs.root(s, Client { pid: Q, badge: two }, "work", every), Err(Error::Denied));
        assert_eq!(fs.scoped(two).unwrap().user, Some(Q));
        assert_eq!(fs.root(s, Client { pid: P, badge: two }, "home", every), Err(Error::Denied));
        // `adopt`: only the task that made a scope names its user, and the scope is then that task's alone.
        let (three, _) = fs.scope(s, USER, docs, false, 0, mint).unwrap();
        for stranger in [OTHER, APP, p] { assert_eq!(fs.adopt(stranger, three, 40), Err(Error::Denied), "{stranger:?}"); }
        assert_eq!(fs.scoped(three).unwrap().user, None);
        fs.adopt(USER, three, 40).unwrap();
        assert_eq!(fs.scoped(three).unwrap().user, Some(40));
        assert_eq!(fs.root(s, Client { pid: P, badge: three }, "home", every), Err(Error::Denied));
        assert!(fs.root(s, Client { pid: 40, badge: three }, "home", every).is_ok());
        // The same task again changes nothing; a scope another task uses is refused, whoever its maker names.
        fs.adopt(USER, three, 40).unwrap();
        assert_eq!(fs.adopt(USER, three, 41), Err(Error::Denied));
        assert_eq!(fs.adopt(USER, one, Q), Err(Error::Denied));
        fs.adopt(USER, one, P).unwrap();
        assert_eq!((fs.scoped(one).unwrap().user, fs.scoped(three).unwrap().user), (Some(P), Some(40)));
        // The maker is a task: its PID asks, by any badge.
        let (four, _) = fs.scope(s, USER, docs, false, 0, mint).unwrap();
        fs.adopt(Client { pid: USER.pid, badge: 0 }, four, 42).unwrap();
        assert_eq!(fs.scoped(four).unwrap().user, Some(42));
        // No scope of that badge: `adopt` is not-found, a root denied.
        for badge in [0, 1, SCOPE_BADGE_FIRST - 1, SCOPE_BADGE_FIRST + 4, u16::MAX] {
            assert_eq!(fs.adopt(USER, badge, 40), Err(Error::NotFound), "{badge}");
        }
        assert_eq!(fs.root(s, Client { pid: P, badge: u16::MAX }, "home", every), Err(Error::Denied));
    });
}

#[test]
fn a_scope_ends_with_its_task_or_after_a_minute_unused_and_its_handles_are_then_invalid() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        mkdir(&mut fs, s, USER, r, "docs");
        make(&mut fs, s, USER, r, "docs/a.txt", b"alpha");
        let docs = fs.open_dir(s, USER, r, "docs", false).unwrap();
        let t0 = 5_000;
        let (used, cap) = fs.scope(s, USER, docs, true, t0, mint).unwrap();
        let (unused, unused_cap) = fs.scope(s, USER, docs, false, t0, mint).unwrap();
        let (adopted, adopted_cap) = fs.scope(s, USER, docs, false, t0, mint).unwrap();
        fs.adopt(USER, adopted, 40).unwrap();
        let p = Client { pid: P, badge: used };
        let root = fs.root(s, p, "home", every).unwrap();
        let same = fs.open_dir(s, p, root, "", false).unwrap();
        let f = fs.open(s, p, root, "a.txt", WRITE).unwrap();
        write_all(&mut fs, s, p, f, 0, b"unsaved");
        let (at, before) = (version(s, "fs/home"), fs.held());
        let mut ended = Vec::new();
        // While their tasks live, the used and the adopted scope last however long; one nobody took up, a minute.
        assert_eq!(fs.sweep_scopes(t0 + SCOPE_UNUSED_MS, |_| true, |b, c| ended.push((b, c))), 0);
        assert_eq!(fs.sweep_scopes(t0 + SCOPE_UNUSED_MS + 1, |_| true, |b, c| ended.push((b, c))), 1);
        assert_eq!((&ended[..], fs.scoped(unused), fs.scopes_held()), (&[(unused, unused_cap)][..], None, 2));
        assert_eq!(fs.root(s, Client { pid: Q, badge: unused }, "home", every), Err(Error::Denied));
        assert_eq!(fs.sweep_scopes(t0 + 3_600_000, |_| true, |b, c| ended.push((b, c))), 0);
        // The adopted one ends with the task it names, though that task never opened it.
        assert_eq!(fs.sweep_scopes(t0 + 3_600_000, |pid| pid != 40, |b, c| ended.push((b, c))), 1);
        assert_eq!(ended[1], (adopted, adopted_cap));
        // The used one ends with its task: its handles are closed, what they held unpublished dropped, its tree freed.
        assert_eq!(fs.sweep_scopes(t0, |pid| pid != P, |b, c| ended.push((b, c))), 1);
        assert_eq!((ended.len(), ended[2]), (3, (used, cap)));
        for h in [root, same, f] {
            assert_eq!(fs.stat(s, p, h), Err(Error::Invalid));
            assert_eq!(fs.read(s, p, h, 0, &mut [0; 4]), Err(Error::Invalid));
            assert_eq!(fs.write(s, p, h, 0, b"x"), Err(Error::Invalid));
            assert_eq!(fs.list(s, p, h, 0, |_, _, _| {}), Err(Error::Invalid));
            assert_eq!(fs.open(s, p, h, "a.txt", 0), Err(Error::Invalid));
            assert_eq!(fs.flush(s, p, h), Err(Error::Invalid));
            assert_eq!(fs.close(s, p, h), Err(Error::Invalid));
        }
        assert_eq!((fs.held(), fs.held_by(p)), ((before.0 - 3, before.1 - 1, before.2 - 1, 0), (0, 0, 0, 0)));
        assert_eq!((version(s, "fs/home"), fs.root(s, p, "home", every), fs.scopes_held()), (at, Err(Error::Denied), 0));
        // Its maker's handles are its own still.
        assert_eq!(listed(&mut fs, s, USER, docs), [entry("a.txt", File, 5)]);
        assert_eq!(fs.sweep_scopes(u64::MAX, |_| false, |b, c| ended.push((b, c))), 0);
    });
}

#[test]
fn a_scopes_directory_is_a_path_gone_when_removed_or_moved_and_reached_again_when_made() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        mkdir(&mut fs, s, USER, r, "docs");
        make(&mut fs, s, USER, r, "docs/a.txt", b"alpha");
        let docs = fs.open_dir(s, USER, r, "docs", false).unwrap();
        let (badge, _) = fs.scope(s, USER, docs, false, 0, mint).unwrap();
        fs.close(s, USER, docs).unwrap();
        let p = Client { pid: P, badge };
        let root = fs.root(s, p, "home", every).unwrap();
        assert_eq!(listed(&mut fs, s, p, root), [entry("a.txt", File, 5)]);
        // Removed by another writer: the open root is closed as its tree follows the name, and a new one is not found.
        fs.remove(s, USER, r, "docs/a.txt").unwrap();
        fs.remove(s, USER, r, "docs").unwrap();
        assert_eq!(fs.stat(s, p, root), Err(Error::Invalid));
        assert_eq!(fs.root(s, p, "home", every), Err(Error::NotFound));
        assert_eq!(fs.held_by(p), (0, 0, 0, 0));
        // Made again at its path, it is the scope's.
        mkdir(&mut fs, s, USER, r, "docs");
        make(&mut fs, s, USER, r, "docs/b.txt", b"bravo");
        let root = fs.root(s, p, "home", every).unwrap();
        assert_eq!(listed(&mut fs, s, p, root), [entry("b.txt", File, 5)]);
        // Moved, it is not followed; a file at its path is no directory.
        fs.rename(s, USER, r, "docs", r, "moved").unwrap();
        assert_eq!((fs.stat(s, p, root), fs.root(s, p, "home", every)), (Err(Error::Invalid), Err(Error::NotFound)));
        make(&mut fs, s, USER, r, "docs", b"a file");
        assert_eq!(fs.root(s, p, "home", every), Err(Error::NotDirectory));
        assert_eq!((fs.held_by(p), fs.scoped(badge).map(|x| x.user)), ((0, 0, 0, 0), Some(Some(P))));
    });
}

#[test]
fn the_scopes_table_and_each_clients_share_are_refused_past_them_with_nothing_changed() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        assert_eq!((SCOPES, SCOPES_EACH, SCOPE_BADGE_FIRST, SCOPE_UNUSED_MS), (32, 16, 0x100, 60_000));
        let (r, o, a) = (fs.root(s, USER, "home", writable).unwrap(), fs.root(s, OTHER, "home", writable).unwrap(), fs.root(s, APP, "home", writable).unwrap());
        let minted = Cell::new(0);
        let counted = |badge| { minted.set(minted.get() + 1); mint(badge) };
        // A client makes its share; past it, Handles, nothing changed: no capability minted, no badge taken.
        let mine: Vec<u16> = (0..SCOPES_EACH).map(|_| fs.scope(s, USER, r, false, 0, counted).unwrap().0).collect();
        assert_eq!(mine, (0..SCOPES_EACH as u16).map(|k| SCOPE_BADGE_FIRST + k).collect::<Vec<_>>());
        assert_eq!(fs.scopes_held_by(USER), SCOPES_EACH);
        let before = (fs.scopes_held(), fs.held(), minted.get());
        assert_eq!(fs.scope(s, USER, r, true, 0, counted), Err(Error::Handles));
        assert_eq!(Error::Handles.wire(), vfs::Error::Handles);
        assert_eq!((fs.scopes_held(), fs.held(), minted.get()), before);
        // Another client still gets its share, from the next badge; then the table is full for a third.
        let theirs: Vec<u16> = (0..SCOPES - SCOPES_EACH).map(|_| fs.scope(s, OTHER, o, false, 0, counted).unwrap().0).collect();
        assert_eq!(theirs[0], SCOPE_BADGE_FIRST + SCOPES_EACH as u16);
        assert_eq!((fs.scopes_held(), fs.scopes_held_by(OTHER)), (SCOPES, SCOPES - SCOPES_EACH));
        let before = (fs.scopes_held(), fs.held(), minted.get());
        assert_eq!(fs.scope(s, APP, a, false, 0, counted), Err(Error::Handles));
        assert_eq!((fs.scopes_held(), fs.held(), minted.get()), before);
        // Ended, they give their places back. A capability the service cannot make is Handles, and no scope.
        assert_eq!(fs.sweep_scopes(SCOPE_UNUSED_MS + 1, |_| true, |_, _| {}), SCOPES);
        assert_eq!(fs.scope(s, APP, a, false, 0, |_| None), Err(Error::Handles));
        assert_eq!(fs.scopes_held(), 0);
        assert_eq!(fs.scope(s, APP, a, false, 0, mint).map(|(badge, _)| badge), Ok(SCOPE_BADGE_FIRST + SCOPES as u16));
        assert_eq!(fs.scopes_held_by(APP), 1);
    });
}

#[test]
fn a_scopes_badge_is_the_next_that_no_scope_holds_wrapping_past_u16_max() {
    run(|| {
        let mut medium = Memory::new();
        let mut room = Room::new();
        let mut store = mount(&mut medium, &mut room);
        let mut fs = Box::new(Fs::new());
        let s = &mut store;
        let r = fs.root(s, USER, "home", writable).unwrap();
        // One scope lasts, its task alive.
        let (kept, _) = fs.scope(s, USER, r, false, 0, mint).unwrap();
        fs.adopt(USER, kept, 40).unwrap();
        // The others are made and end unused, a round each minute, until every badge was given.
        let (mut now, mut next) = (0, SCOPE_BADGE_FIRST as u32 + 1);
        while next <= u16::MAX as u32 {
            for _ in 1..SCOPES_EACH {
                if next > u16::MAX as u32 { break; }
                let (badge, cap) = fs.scope(s, USER, r, false, now, mint).unwrap();
                assert_eq!((badge as u32, cap), (next, 1000 + next as usize));
                next += 1;
            }
            now += SCOPE_UNUSED_MS + 1;
            fs.sweep_scopes(now, |pid| pid == 40, |_, _| {});
        }
        assert_eq!(fs.scopes_held(), 1);
        // Past u16::MAX the turn starts again from SCOPE_BADGE_FIRST, which the kept scope holds: it is skipped.
        assert_eq!(fs.scope(s, USER, r, false, now, mint).map(|(badge, _)| badge), Ok(SCOPE_BADGE_FIRST + 1));
        assert_eq!(fs.scope(s, USER, r, false, now, mint).map(|(badge, _)| badge), Ok(SCOPE_BADGE_FIRST + 2));
        assert_eq!(fs.scoped(kept).map(|x| x.user), Some(Some(40)));
    });
}
