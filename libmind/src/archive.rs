//! A recorder's archive in the store (307-STO-0062, docs/storage/recorder.md; MC-4.4, 4.5, 4.8, 4.11). A camera's
//! segments are objects streamed into the store once, as their bytes come, and kept in generations. A generation is a
//! directory published under one of the camera's slots, the name `<prefix>/<camera>.<slot>` with the slot in 2 digits:
//! a file `generation` names it, and each segment has an entry named by its number in 16 digits, a file, its info,
//! while it is begun, and once committed a directory of two files, `data`, its bytes, and `info`. Each begin and each
//! commit moves the generation, changed, to a free slot and removes the slot it was in, in one commit of the store
//! (MC-4.10): a cut leaves it as it was or as it is after, and the store keeps one version of each generation, which
//! its owner's account counts once. A segment begun and never committed stays a file, and is reported so, never read as
//! a segment. A rotation removes the oldest generation's slot, which ends every version the store keeps of it: a quota
//! stops counting it at once, and the next collection frees what only it retained. The writer collects only for room,
//! as a collection holds every client of the store. The slots are reused, since a removed name keeps its place among
//! the store's names. The calendar time is the writer's claim, kept as data: no name, number or order comes from it. No
//! heap and no system calls: tests/archive_host.rs.
use crate::cid::{Cid, Codec};
use crate::dag::{self, Blocks, Builder, CHUNK};
use crate::journal::{Clock, Reading};
use crate::sha256::Sha256;
use crate::tree::{self, Kind};

/// Bytes of a camera's name at most: `a-z 0-9 _ -`.
pub const CAMERA: usize = 16;
/// Slots of a camera: the generations it keeps, and one free for the next move; a page of the service's names.
pub const SLOTS: usize = 16;
const SLOT_DIGITS: usize = 2;
/// Bytes of a store's name at most.
pub const NAME: usize = 64;
/// Bytes of a prefix at most, so that `<prefix>/<camera>.<slot>` is a name.
pub const PREFIX: usize = NAME - 1 - CAMERA - 1 - SLOT_DIGITS;
/// Bytes of an info at most.
pub const INFO: usize = 320;
/// Segments of a generation at most: their entries fit its directory's block.
pub const SEGMENTS: usize = 200;
const DIGITS: usize = 16;
/// The highest segment number: 16 digits.
pub const SEGMENT_MAX: u64 = 9_999_999_999_999_999;
/// The infos' first lines, with their schemas' versions; another is refused (MC-4.13).
const SEGMENT_MAGIC: &str = "MIND-SEGMENT 1";
const GENERATION_MAGIC: &str = "MIND-GENERATION 1";
const GENERATION: &[u8] = b"generation";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The store refused or failed; its own reason is the caller's to keep.
    Store,
    /// No room on the store's medium.
    Full,
    /// A limit refused a publication: the owner's quota, or its domain's limit.
    Quota,
    /// Another writer published since: two writers of one camera.
    Conflict,
    /// A block the store does not hold.
    Missing,
    /// A block whose bytes do not match its CID.
    Corrupt,
    /// A directory or info not of this archive's shape.
    Format,
    /// A prefix, camera or bound the archive does not take, or a call out of order.
    Invalid,
    /// No room for a segment, and no generation but the current one to remove.
    NoOlder,
    /// The segment was begun and not committed: its bytes are not in the archive.
    NotCommitted(u64),
    /// No such segment: never begun, or in a generation removed.
    NotFound,
    /// A segment's bytes that are not what its info says: another size or SHA-256.
    Mismatch,
    /// More than the archive counts.
    TooLarge,
}

impl From<dag::Error> for Error {
    fn from(e: dag::Error) -> Self {
        match e { dag::Error::NotFound => Error::Missing, dag::Error::Corrupt => Error::Corrupt, dag::Error::Full => Error::Full, dag::Error::Store => Error::Store, dag::Error::TooLarge => Error::TooLarge, _ => Error::Format }
    }
}

/// The store as the archive needs it: blocks, names read, published and removed by compare-and-swap, a collection,
/// the names under a prefix, and the room left.
pub trait Store: Blocks {
    /// The name's current version and root: 0 and none for no such name, a version and none for a removed one.
    fn head(&mut self, name: &str) -> Result<(u64, Option<Cid>), Error>;
    /// Makes `root` the name's next version if it is at `expected`: Conflict, nothing published, if it is not.
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<u64, Error>;
    /// Removes the name if it is at `expected`.
    fn unpublish(&mut self, name: &str, expected: u64) -> Result<u64, Error>;
    /// Publishes `root` under `name` at `expected` and, in the same commit (MC-4.10), `other_root` under `other` at
    /// `other_expected`, or removes `other` for none: all or none, Conflict, nothing changed, if either is not at its
    /// version. Returns `name`'s new version.
    fn publish_with(&mut self, name: &str, expected: u64, root: &Cid, other: &str, other_expected: u64, other_root: Option<&Cid>) -> Result<u64, Error>;
    /// Frees what nothing retains.
    fn collect(&mut self) -> Result<(), Error>;
    /// Hears up to a page of the names that start with `prefix`, sort after `after` (empty: from the first) and are not
    /// removed, in byte order, each with its version and root; returns how many, 0 at the end.
    fn names(&mut self, prefix: &str, after: &str, each: &mut dyn FnMut(&str, u64, &Cid)) -> Result<usize, Error>;
    /// Bytes the archive may still add before the store or its domain refuses.
    fn room(&mut self) -> Result<u64, Error>;
}

/// A short ASCII text of at most N bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text<const N: usize> { len: u8, bytes: [u8; N] }
impl<const N: usize> Text<N> {
    fn of(text: &str, valid: impl Fn(u8) -> bool) -> Option<Self> {
        let b = text.as_bytes();
        if b.is_empty() || b.len() > N || !b.iter().all(|&c| valid(c)) { return None; }
        let mut t = Text { len: b.len() as u8, bytes: [0; N] };
        t.bytes[..b.len()].copy_from_slice(b);
        Some(t)
    }
    pub fn as_str(&self) -> &str { core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("") }
}
impl<const N: usize> core::fmt::Display for Text<N> { fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { f.write_str(self.as_str()) } }

/// A camera's name: 1 to CAMERA bytes of `a-z 0-9 _ -`.
pub type Camera = Text<CAMERA>;
pub fn camera(text: &str) -> Option<Camera> { Text::of(text, |c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-') }

/// A prefix: 1 to PREFIX bytes of a store name's `A-Z a-z 0-9 . _ / -`, neither starting nor ending with `/`.
pub type Prefix = Text<PREFIX>;
pub fn prefix(text: &str) -> Option<Prefix> {
    if text.starts_with('/') || text.ends_with('/') { return None; }
    Text::of(text, |c| c.is_ascii_alphanumeric() || b"._/-".contains(&c))
}

/// A name of the store.
pub type Name = Text<NAME>;

// Writes into a fixed buffer.
struct Out<'a> { bytes: &'a mut [u8], at: usize }
impl core::fmt::Write for Out<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.at.checked_add(s.len()).filter(|&e| e <= self.bytes.len()).ok_or(core::fmt::Error)?;
        self.bytes[self.at..end].copy_from_slice(s.as_bytes());
        self.at = end;
        Ok(())
    }
}

/// The name of a camera's slot: `<prefix>/<camera>.<slot>`, the slot in 2 digits.
pub fn slot_name(prefix: &Prefix, camera: &Camera, slot: usize) -> Name {
    let mut name = Name { len: 0, bytes: [0; NAME] };
    let mut o = Out { bytes: &mut name.bytes, at: 0 };
    // PREFIX leaves room for the rest, so it never fails.
    let _ = core::fmt::write(&mut o, format_args!("{}/{}.{:02}", prefix, camera, slot % 100));
    name.len = o.at as u8;
    name
}

// The start of every slot's name of a camera: `<prefix>/<camera>.`.
fn slots_prefix(prefix: &Prefix, camera: &Camera) -> Name {
    let mut name = slot_name(prefix, camera, 0);
    name.len -= SLOT_DIGITS as u8;
    name
}

// A segment's entry name: its number in 16 digits.
fn digits(mut n: u64) -> [u8; DIGITS] {
    let mut d = [b'0'; DIGITS];
    for b in d.iter_mut().rev() { *b = b'0' + (n % 10) as u8; n /= 10; }
    d
}

fn numbered(name: &[u8]) -> Option<u64> {
    (name.len() == DIGITS && name.iter().all(u8::is_ascii_digit)).then(|| name.iter().fold(0, |n, &c| n * 10 + (c - b'0') as u64))
}

/// What a segment's info says: its camera, number, monotonic start, and the calendar time at its start with its clock;
/// once committed, its monotonic end, its bytes and their SHA-256.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info { pub camera: Camera, pub segment: u64, pub start: u64, pub calendar: u64, pub clock: Clock, pub done: Option<Done> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done { pub end: u64, pub bytes: u64, pub sha256: [u8; 32] }

fn clock_word(clock: Clock) -> &'static str { match clock { Clock::None => "none", Clock::Chip => "chip", Clock::Network => "network" } }

/// Encodes an info into `out` (INFO bytes): lines `MIND-SEGMENT 1`, `camera`, `segment`, `start`, `calendar <s>
/// <clock>`, and once committed `end`, `bytes`, `sha256` in hex; returns its length.
pub fn encode(info: &Info, out: &mut [u8; INFO]) -> usize {
    let mut o = Out { bytes: out, at: 0 };
    let _ = core::fmt::write(&mut o, format_args!("{}\ncamera {}\nsegment {}\nstart {}\ncalendar {} {}\n", SEGMENT_MAGIC, info.camera, info.segment, info.start, info.calendar, clock_word(info.clock)));
    if let Some(d) = info.done {
        let _ = core::fmt::write(&mut o, format_args!("end {}\nbytes {}\nsha256 ", d.end, d.bytes));
        for b in d.sha256 { let _ = core::fmt::write(&mut o, format_args!("{:02x}", b)); }
        let _ = core::fmt::write(&mut o, format_args!("\n"));
    }
    o.at
}

// The next line's value after `key` and a space.
fn field<'t>(lines: &mut core::str::Split<'t, char>, key: &str) -> Result<&'t str, Error> {
    lines.next().and_then(|l| l.strip_prefix(key)).and_then(|l| l.strip_prefix(' ')).ok_or(Error::Format)
}

fn number(text: &str) -> Result<u64, Error> { text.parse::<u64>().map_err(|_| Error::Format) }

/// Decodes an info, only if it is exactly the encoding of what it says.
pub fn decode(bytes: &[u8]) -> Result<Info, Error> {
    let text = core::str::from_utf8(bytes).map_err(|_| Error::Format)?;
    let lines = &mut text.split('\n');
    if field(lines, "MIND-SEGMENT")? != "1" { return Err(Error::Format); }
    let camera = camera(field(lines, "camera")?).ok_or(Error::Format)?;
    let segment = number(field(lines, "segment")?)?;
    let start = number(field(lines, "start")?)?;
    let (calendar, clock) = field(lines, "calendar")?.split_once(' ').ok_or(Error::Format)?;
    let clock = match clock { "none" => Clock::None, "chip" => Clock::Chip, "network" => Clock::Network, _ => return Err(Error::Format) };
    let calendar = number(calendar)?;
    let done = match field(lines, "end") {
        Err(_) => None,
        Ok(end) => {
            let (end, bytes) = (number(end)?, number(field(lines, "bytes")?)?);
            let hex = field(lines, "sha256")?.as_bytes();
            if hex.len() != 64 { return Err(Error::Format); }
            let mut sha256 = [0u8; 32];
            for (k, b) in sha256.iter_mut().enumerate() {
                let pair = core::str::from_utf8(&hex[2 * k..2 * k + 2]).map_err(|_| Error::Format)?;
                *b = u8::from_str_radix(pair, 16).map_err(|_| Error::Format)?;
            }
            Some(Done { end, bytes, sha256 })
        }
    };
    let info = Info { camera, segment, start, calendar, clock, done };
    // The shortest forms alone, lower-case hex, nothing after the last line: what was read must encode to itself.
    let mut again = [0u8; INFO];
    let len = encode(&info, &mut again);
    if again[..len] != *bytes || !(1..=SEGMENT_MAX).contains(&segment) { return Err(Error::Format); }
    Ok(info)
}

fn encode_generation(camera: &Camera, number: u32, out: &mut [u8; INFO]) -> usize {
    let mut o = Out { bytes: out, at: 0 };
    let _ = core::fmt::write(&mut o, format_args!("{}\ncamera {}\ngeneration {}\n", GENERATION_MAGIC, camera, number));
    o.at
}

// A generation's file: `MIND-GENERATION 1`, its camera and number, only if exactly the encoding of what it says.
fn decode_generation(bytes: &[u8]) -> Result<(Camera, u32), Error> {
    let text = core::str::from_utf8(bytes).map_err(|_| Error::Format)?;
    let lines = &mut text.split('\n');
    if field(lines, "MIND-GENERATION")? != "1" { return Err(Error::Format); }
    let camera = camera(field(lines, "camera")?).ok_or(Error::Format)?;
    let n = u32::try_from(number(field(lines, "generation")?)?).map_err(|_| Error::Format)?;
    let mut again = [0u8; INFO];
    let len = encode_generation(&camera, n, &mut again);
    if again[..len] != *bytes || n == 0 { return Err(Error::Format); }
    Ok((camera, n))
}

// Reads a raw block of at most INFO bytes, checked against its CID.
fn small<'b, S: Store>(store: &mut S, cid: &Cid, buffer: &'b mut [u8; CHUNK]) -> Result<&'b [u8], Error> {
    if cid.codec() != Codec::Raw { return Err(Error::Format); }
    let len = dag::fetch(store, cid, buffer)?;
    if len > INFO { return Err(Error::Format); }
    Ok(&buffer[..len])
}

// A begun segment's info, of `camera` and number `n`, its length the entry's.
fn begun_at<S: Store>(store: &mut S, entry: &tree::Entry, camera: &Camera, n: u64, scratch: &mut [u8; CHUNK]) -> Result<Info, Error> {
    let bytes = small(store, &entry.cid, scratch)?;
    let info = decode(bytes)?;
    if info.camera != *camera || info.segment != n || info.done.is_some() || bytes.len() as u64 != entry.size { return Err(Error::Format); }
    Ok(info)
}

// A committed segment's directory, of `camera` and number `n`: its info, and its `data` file's root.
fn committed_at<S: Store>(store: &mut S, entry: &tree::Entry, camera: &Camera, n: u64, scratch: &mut [u8; CHUNK]) -> Result<(Info, Cid), Error> {
    if entry.size != 2 { return Err(Error::Format); }
    let len = dag::fetch(store, &entry.cid, scratch)?;
    let dir = tree::decode(&scratch[..len]).map_err(|_| Error::Format)?;
    let (Some(data), Some(info), 2) = (dir.find(b"data"), dir.find(b"info"), dir.len()) else { return Err(Error::Format) };
    if data.kind != Kind::File || info.kind != Kind::File { return Err(Error::Format); }
    let (data, size, info, info_size) = (data.cid, data.size, info.cid, info.size);
    let bytes = small(store, &info, scratch)?;
    let i = decode(bytes)?;
    if i.camera != *camera || i.segment != n || i.done.is_none_or(|d| d.bytes != size) || bytes.len() as u64 != info_size { return Err(Error::Format); }
    Ok((i, data))
}

/// A camera's generation: its slot and number, and the version and root of its slot's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generation { pub slot: u8, pub number: u32, pub version: u64, pub root: Cid }

/// The generations of a camera the store holds, oldest first.
#[derive(Clone, Copy, Debug)]
pub struct Held { list: [Option<Generation>; SLOTS], count: usize }
impl Held {
    pub fn len(&self) -> usize { self.count }
    pub fn is_empty(&self) -> bool { self.count == 0 }
    pub fn get(&self, k: usize) -> Option<Generation> { self.list[..self.count].get(k).copied().flatten() }
    pub fn oldest(&self) -> Option<Generation> { self.get(0) }
    pub fn newest(&self) -> Option<Generation> { self.count.checked_sub(1).and_then(|k| self.get(k)) }
}

// The slots of `camera` in use, a bit each, from its names alone: a name under them that is no slot is refused.
fn used_slots<S: Store>(store: &mut S, prefix: &Prefix, camera: &Camera, mut each: impl FnMut(u8, u64, &Cid)) -> Result<u32, Error> {
    let start = slots_prefix(prefix, camera);
    let (mut after, mut used, mut bad) = (Name { len: 0, bytes: [0; NAME] }, 0u32, false);
    loop {
        let mut last = after;
        let n = store.names(start.as_str(), after.as_str(), &mut |name, version, root| {
            let slot = name.strip_prefix(start.as_str()).filter(|s| s.len() == SLOT_DIGITS && s.bytes().all(|c| c.is_ascii_digit())).and_then(|s| s.parse::<usize>().ok()).filter(|&s| s < SLOTS);
            match slot {
                Some(s) => { used |= 1 << s; each(s as u8, version, root); }
                None => bad = true,
            }
            last = Text::of(name, |_| true).unwrap_or(last);
        })?;
        if bad { return Err(Error::Format); }
        // A page short of SLOTS is the last: one reply, so a move between two pages is not seen twice.
        if n < SLOTS || last == after { return Ok(used); }
        after = last;
    }
}

// A generation's directory, read into `buffer` and its shape checked: its `generation` file last, of `camera`.
fn generation_dir<'b, S: Store>(store: &mut S, root: &Cid, camera: &Camera, buffer: &'b mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<(tree::Dir<'b>, u32), Error> {
    if root.codec() != Codec::DagCbor { return Err(Error::Format); }
    let len = dag::fetch(store, root, buffer)?;
    let dir = tree::decode(&buffer[..len]).map_err(|_| Error::Format)?;
    let Some(last) = dir.len().checked_sub(1).map(|k| dir.entry(k)) else { return Err(Error::Format) };
    if last.name != GENERATION || last.kind != Kind::File || dir.len() - 1 > SEGMENTS { return Err(Error::Format); }
    let bytes = small(store, &last.cid, scratch)?;
    let (of, number) = decode_generation(bytes)?;
    if of != *camera || bytes.len() as u64 != last.size { return Err(Error::Format); }
    Ok((dir, number))
}

/// The generations of `camera` under `prefix`, oldest first: each slot's name read, and its directory's `generation`.
/// A name under them that is no slot, or two of one number, is refused (Format).
pub fn generations<S: Store>(store: &mut S, prefix: &Prefix, camera: &Camera, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<Held, Error> {
    let mut named = [None::<(u8, u64, Cid)>; SLOTS];
    used_slots(store, prefix, camera, |slot, version, root| named[slot as usize] = Some((slot, version, *root)))?;
    let mut held = Held { list: [None; SLOTS], count: 0 };
    for &(slot, version, root) in named.iter().flatten() {
        let (_, number) = generation_dir(store, &root, camera, buffer, scratch)?;
        // Oldest first: each put in its place by number.
        let at = held.list[..held.count].iter().flatten().position(|g| g.number >= number).unwrap_or(held.count);
        if held.get(at).is_some_and(|g| g.number == number) { return Err(Error::Format); }
        held.list.copy_within(at..held.count, at + 1);
        held.list[at] = Some(Generation { slot, number, version, root });
        held.count += 1;
    }
    Ok(held)
}

/// What a generation holds for one segment, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// Committed: its info and its data's root.
    Committed(Info, Cid),
    /// Begun and not committed: cut, dropped, or still being written.
    Begun(Info),
}

/// The segments of a generation in order, each checked: an info of the camera and the entry's number, a committed one's
/// `data` of the size its info says (its bytes are `read`'s). `each` hears the store and each segment. Returns how many.
pub fn segments<S: Store>(store: &mut S, camera: &Camera, generation: &Generation, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK], mut each: impl FnMut(&mut S, Seen) -> Result<(), Error>) -> Result<usize, Error> {
    let (dir, _) = generation_dir(store, &generation.root, camera, buffer, scratch)?;
    for k in 0..dir.len() - 1 {
        let entry = dir.entry(k);
        let n = numbered(entry.name).filter(|&n| n > 0).ok_or(Error::Format)?;
        let seen = match entry.kind {
            Kind::File => Seen::Begun(begun_at(store, &entry, camera, n, scratch)?),
            Kind::Directory => { let (info, data) = committed_at(store, &entry, camera, n, scratch)?; Seen::Committed(info, data) }
        };
        each(store, seen)?;
    }
    Ok(dir.len() - 1)
}

/// Reads a committed segment's bytes in order into `each`, every block checked against its CID, and their size and
/// SHA-256 against its info (Mismatch).
pub fn read<S: Store>(store: &mut S, info: &Info, data: &Cid, buffer: &mut [u8; CHUNK], chunk: &mut [u8; CHUNK], mut each: impl FnMut(u64, &[u8])) -> Result<(), Error> {
    let done = info.done.ok_or(Error::NotCommitted(info.segment))?;
    let mut hasher = Sha256::new();
    let size = dag::each_chunk(store, data, buffer, chunk, |at, bytes| { hasher.update(bytes); each(at, bytes); Ok(()) })?;
    if size != done.bytes || hasher.finish() != done.sha256 { return Err(Error::Mismatch); }
    Ok(())
}

/// Finds segment `n` of `camera`: its info and data's root; NotCommitted if it was begun and not committed, NotFound if
/// no generation the store holds has it.
pub fn find<S: Store>(store: &mut S, prefix: &Prefix, camera: &Camera, n: u64, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<(Info, Cid), Error> {
    let mut tries = 0;
    loop {
        match find_once(store, prefix, camera, n, buffer, scratch) {
            // A generation moved or removed by its writer while it was read: looked for again.
            Err(Error::Missing) if tries < MOVES => tries += 1,
            found => return found,
        }
    }
}

fn find_once<S: Store>(store: &mut S, prefix: &Prefix, camera: &Camera, n: u64, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<(Info, Cid), Error> {
    let held = generations(store, prefix, camera, buffer, scratch)?;
    let name = digits(n);
    for k in (0..held.len()).rev() {
        let Some(g) = held.get(k) else { continue };
        let (dir, _) = generation_dir(store, &g.root, camera, buffer, scratch)?;
        let Some(entry) = dir.find(&name) else { continue };
        return match entry.kind {
            Kind::File => { begun_at(store, &entry, camera, n, scratch)?; Err(Error::NotCommitted(n)) }
            Kind::Directory => committed_at(store, &entry, camera, n, scratch),
        };
    }
    Err(Error::NotFound)
}

/// Times a reader follows a generation its writer moved or removed under it (each begin and commit moves one) before
/// it takes a block missing as the archive's.
const MOVES: usize = 8;

// The generations, read again while a writer moves or removes one between its name and its directory (Missing).
fn held_now<S: Store>(store: &mut S, prefix: &Prefix, camera: &Camera, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<Held, Error> {
    let mut tries = 0;
    loop {
        match generations(store, prefix, camera, buffer, scratch) {
            Err(Error::Missing) if tries < MOVES => tries += 1,
            held => return held,
        }
    }
}

/// What a check found: generations, segments committed and begun, the committed segments' bytes, and the generations
/// a writer removed while the check read them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Checked { pub generations: usize, pub committed: u64, pub begun: u64, pub bytes: u64, pub removed: usize }

/// Checks a camera's archive whole: each generation's shape, the segments' numbers going up across generations, and
/// every committed segment read, its blocks checked against their CIDs and its bytes against its info. A generation
/// its writer moves while it is read is read again where it went; one removed is counted in `removed`.
pub fn check<S: Store>(store: &mut S, prefix: &Prefix, camera: &Camera, buffers: [&mut [u8; CHUNK]; 4]) -> Result<Checked, Error> {
    let [buffer, scratch, nodes, chunk] = buffers;
    let held = held_now(store, prefix, camera, buffer, scratch)?;
    let (mut done, mut last) = (Checked::default(), 0u64);
    for k in 0..held.len() {
        let Some(mut g) = held.get(k) else { continue };
        let mut tries = 0;
        loop {
            let (mut part, mut at) = (Checked { generations: 1, ..Checked::default() }, last);
            let read_all = segments(store, camera, &g, buffer, scratch, |s, seen| {
                let info = match seen { Seen::Committed(i, _) | Seen::Begun(i) => i };
                if info.segment <= at { return Err(Error::Format); }
                at = info.segment;
                match seen {
                    Seen::Begun(_) => part.begun += 1,
                    Seen::Committed(i, data) => { read(s, &i, &data, nodes, chunk, |_, _| {})?; (part.committed, part.bytes) = (part.committed + 1, part.bytes + i.done.map_or(0, |d| d.bytes)); }
                }
                Ok(())
            });
            match read_all {
                Ok(_) => {
                    (done.generations, done.committed, done.begun, done.bytes) = (done.generations + 1, done.committed + part.committed, done.begun + part.begun, done.bytes + part.bytes);
                    last = at;
                    break;
                }
                Err(Error::Missing) if tries < MOVES => {
                    tries += 1;
                    let now = held_now(store, prefix, camera, buffer, scratch)?;
                    match (0..now.len()).filter_map(|j| now.get(j)).find(|n| n.number == g.number) {
                        Some(n) if n.root != g.root => g = n,
                        Some(_) => return Err(Error::Missing),
                        None => { done.removed += 1; break; }
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
    Ok(done)
}

/// The segment a writer is writing.
#[derive(Clone)]
struct Open { info: Info, hasher: Sha256, bytes: u64 }

/// What a writer found when it opened: the camera's generations, the next segment's number, and the segment its last
/// run begun and did not commit, if the newest generation ends with one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened { pub generations: usize, pub next: u64, pub incomplete: Option<Info> }

/// What a begin did: the segment's number, its generation and slot, and the generations it removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Begun { pub segment: u64, pub generation: u32, pub slot: u8, pub removed: u32 }

/// What a commit published: the segment's info, its data's root, its generation, the slot name's version, and the
/// generations it removed for room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Committed { pub info: Info, pub data: Cid, pub generation: u32, pub version: u64, pub removed: u32 }

/// One camera's writer. A segment is begun, written and committed; a refusal while it is written drops it, and it
/// stays begun, so a reader is told it was not committed.
pub struct Writer {
    prefix: Prefix,
    camera: Camera,
    per_generation: usize,
    kept: usize,
    /// Bytes of room a begin wants: below them it removes the oldest generations first.
    pub reserve: u64,
    current: Option<Generation>,
    segments: usize,
    next: u64,
    open: Option<Open>,
}

impl Writer {
    /// Opens `camera`'s writer under `prefix`, keeping at most `kept` generations (2 to SLOTS - 1) of at most
    /// `per_generation` segments (1 to SEGMENTS): its newest generation read, so numbering goes on after it.
    pub fn open<S: Store>(store: &mut S, prefix: &Prefix, camera: &Camera, per_generation: usize, kept: usize, reserve: u64, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<(Writer, Opened), Error> {
        if !(1..=SEGMENTS).contains(&per_generation) || !(2..SLOTS).contains(&kept) { return Err(Error::Invalid); }
        let held = generations(store, prefix, camera, buffer, scratch)?;
        let mut w = Writer { prefix: *prefix, camera: *camera, per_generation, kept, reserve, current: held.newest(), segments: 0, next: 1, open: None };
        let mut last = None;
        if let Some(g) = w.current {
            w.segments = segments(store, camera, &g, buffer, scratch, |_, seen| { last = Some(seen); Ok(()) })?;
        }
        let incomplete = match last { Some(Seen::Begun(info)) => Some(info), _ => None };
        if let Some(Seen::Committed(info, _) | Seen::Begun(info)) = last { w.next = info.segment + 1; }
        // A generation is published with its first segment begun.
        if w.current.is_some() && last.is_none() { return Err(Error::Format); }
        let opened = Opened { generations: held.len(), next: w.next, incomplete };
        Ok((w, opened))
    }

    pub fn camera(&self) -> &Camera { &self.camera }
    pub fn generation(&self) -> Option<Generation> { self.current }
    /// The number the next segment begun takes.
    pub fn next(&self) -> u64 { self.next }
    /// The segment being written, and its bytes so far.
    pub fn writing(&self) -> Option<(u64, u64)> { self.open.as_ref().map(|o| (o.info.segment, o.bytes)) }

    /// Removes the camera's oldest generation, never the current one: NoOlder if there is none. A quota stops counting
    /// it at once; its blocks are freed by the next collection, which walks every root the store retains and holds
    /// every client of the store meanwhile, so it is run only for room. Returns the generation removed.
    pub fn remove_oldest<S: Store>(&mut self, store: &mut S, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<Generation, Error> {
        let held = generations(store, &self.prefix, &self.camera, buffer, scratch)?;
        let Some(oldest) = held.oldest().filter(|g| held.len() > 1 && self.current.is_none_or(|c| c.number != g.number)) else { return Err(Error::NoOlder) };
        store.unpublish(slot_name(&self.prefix, &self.camera, oldest.slot as usize).as_str(), oldest.version)?;
        Ok(oldest)
    }

    /// Begins the next segment at `now`: below the reserve, a collection, then the oldest generations removed and
    /// collected while it stays below; a new generation once the current holds `per_generation` segments (the oldest
    /// removed if `kept` are held); and the generation placed with the segment's info.
    pub fn begin<S: Store>(&mut self, store: &mut S, builder: &mut Builder, now: Reading, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<Begun, Error> {
        if self.open.is_some() { return Err(Error::Invalid); }
        if self.next > SEGMENT_MAX { return Err(Error::TooLarge); }
        let mut removed = 0;
        if store.room()? < self.reserve {
            store.collect()?;
            while store.room()? < self.reserve {
                self.remove_oldest(store, buffer, scratch)?;
                store.collect()?;
                removed += 1;
            }
        }
        let info = Info { camera: self.camera, segment: self.next, start: now.monotonic, calendar: now.calendar, clock: now.clock, done: None };
        let (begun, begun_len) = put_info(store, &info)?;
        let name = digits(info.segment);
        let entry = tree::Entry { name: &name, kind: Kind::File, size: begun_len, cid: begun };
        let (number, dir) = match self.current.filter(|_| self.segments < self.per_generation) {
            Some(g) => {
                let (old, _) = generation_dir(store, &g.root, &self.camera, buffer, scratch)?;
                // The new entry goes after every segment's, before `generation`.
                let last = old.len() - 1;
                let len = tree::encode_each(old.len() + 1, |k| if k < last { old.entry(k) } else if k == last { entry } else { old.entry(last) }, scratch)?;
                (g.number, store.put(Codec::DagCbor, &scratch[..len])?)
            }
            None => {
                let number = self.current.map_or(Ok(1), |g| g.number.checked_add(1).ok_or(Error::TooLarge))?;
                if generations(store, &self.prefix, &self.camera, buffer, scratch)?.len() >= self.kept {
                    self.remove_oldest(store, buffer, scratch)?;
                    removed += 1;
                }
                let mut bytes = [0u8; INFO];
                let len = encode_generation(&self.camera, number, &mut bytes);
                let file = store.put(Codec::Raw, &bytes[..len])?;
                let entries = [entry, tree::Entry { name: GENERATION, kind: Kind::File, size: len as u64, cid: file }];
                let len = tree::encode(&entries, scratch)?;
                (number, store.put(Codec::DagCbor, &scratch[..len])?)
            }
        };
        let fresh = self.current.is_none_or(|g| g.number != number);
        let (placed, more) = self.place_in_room(store, number, dir, buffer, scratch)?;
        removed += more;
        self.segments = if fresh { 1 } else { self.segments + 1 };
        builder.reset();
        self.open = Some(Open { info, hasher: Sha256::new(), bytes: 0 });
        Ok(Begun { segment: info.segment, generation: number, slot: placed.slot, removed })
    }

    /// Writes the segment's next bytes. A refusal drops the segment: it stays begun, not committed, and its blocks are
    /// retained by their leases alone until a collection frees them.
    pub fn write<S: Store>(&mut self, store: &mut S, builder: &mut Builder, data: &[u8]) -> Result<(), Error> {
        let Some(open) = self.open.as_mut() else { return Err(Error::Invalid) };
        if let Err(e) = builder.write(store, data) { return Err(self.drop_segment(builder, e.into())); }
        open.hasher.update(data);
        open.bytes += data.len() as u64;
        Ok(())
    }

    /// Commits the segment at `now`: its object finished, its info and directory stored, and its generation placed
    /// with them. A refusal drops it as `write` does.
    pub fn commit<S: Store>(&mut self, store: &mut S, builder: &mut Builder, now: Reading, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<Committed, Error> {
        let Some(open) = self.open.take() else { return Err(Error::Invalid) };
        match self.publish_commit(store, builder, open, now, buffer, scratch) {
            Ok(c) => { self.next += 1; Ok(c) }
            Err(e) => Err(self.drop_segment(builder, e)),
        }
    }

    fn publish_commit<S: Store>(&mut self, store: &mut S, builder: &mut Builder, open: Open, now: Reading, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<Committed, Error> {
        let g = self.current.ok_or(Error::Invalid)?;
        let (data, size) = builder.finish(store)?;
        if size != open.bytes { return Err(Error::Format); }
        let info = Info { done: Some(Done { end: now.monotonic, bytes: size, sha256: open.hasher.finish() }), ..open.info };
        let (file, len) = put_info(store, &info)?;
        let entries = [tree::Entry { name: b"data", kind: Kind::File, size, cid: data }, tree::Entry { name: b"info", kind: Kind::File, size: len, cid: file }];
        let len = tree::encode(&entries, scratch)?;
        let segment = store.put(Codec::DagCbor, &scratch[..len])?;
        let (old, _) = generation_dir(store, &g.root, &self.camera, buffer, scratch)?;
        // The segment's entry is the last before `generation`, a file while begun.
        let at = old.len() - 2;
        let name = digits(info.segment);
        if old.entry(at).name != name || old.entry(at).kind != Kind::File { return Err(Error::Format); }
        let entry = tree::Entry { name: &name, kind: Kind::Directory, size: 2, cid: segment };
        let len = tree::encode_each(old.len(), |k| if k == at { entry } else { old.entry(k) }, scratch)?;
        let dir = store.put(Codec::DagCbor, &scratch[..len])?;
        let (placed, removed) = self.place_in_room(store, g.number, dir, buffer, scratch)?;
        Ok(Committed { info, data, generation: g.number, version: placed.version, removed })
    }

    // Places as `place` does. Refused by a limit, the owner's quota or a domain's (which a domain's own client cannot
    // read), it removes the oldest generation and tries again; refused for the medium's room or a free slot, it
    // collects once, then removes the oldest and collects. Returns the generations removed.
    fn place_in_room<S: Store>(&mut self, store: &mut S, number: u32, dir: Cid, buffer: &mut [u8; CHUNK], scratch: &mut [u8; CHUNK]) -> Result<(Generation, u32), Error> {
        let (mut removed, mut collected) = (0, false);
        loop {
            match self.place(store, number, dir) {
                Err(Error::Full) if !collected => { store.collect()?; collected = true; }
                Err(e @ (Error::Quota | Error::Full)) => match self.remove_oldest(store, buffer, scratch) {
                    Ok(_) => { removed += 1; if e == Error::Full { store.collect()?; } }
                    Err(Error::NoOlder) => return Err(e),
                    Err(other) => return Err(other),
                },
                placed => return placed.map(|g| (g, removed)),
            }
        }
    }

    // Places generation `number` at `dir` in the lowest free slot: moved there from the slot it was in, removed in the
    // same commit; or, a new one, published there with the generation before it published again as it is, so that of
    // two writers only one begins it.
    fn place<S: Store>(&mut self, store: &mut S, number: u32, dir: Cid) -> Result<Generation, Error> {
        let used = used_slots(store, &self.prefix, &self.camera, |_, _, _| {})?;
        let moving = self.current.filter(|g| g.number == number);
        // The slot it is in, free: another writer moved or removed it.
        if moving.is_some_and(|g| used & 1 << g.slot == 0) { return Err(Error::Conflict); }
        let slot = (0..SLOTS).find(|&s| used & 1 << s == 0).ok_or(Error::Full)?;
        let to = slot_name(&self.prefix, &self.camera, slot);
        let (expected, root) = store.head(to.as_str())?;
        if root.is_some() { return Err(Error::Conflict); }
        let version = match (moving, self.current) {
            (Some(g), _) => store.publish_with(to.as_str(), expected, &dir, slot_name(&self.prefix, &self.camera, g.slot as usize).as_str(), g.version, None)?,
            (None, Some(g)) => store.publish_with(to.as_str(), expected, &dir, slot_name(&self.prefix, &self.camera, g.slot as usize).as_str(), g.version, Some(&g.root))?,
            // The first: no other generation may be there.
            (None, None) if used == 0 => store.publish(to.as_str(), expected, &dir)?,
            (None, None) => return Err(Error::Conflict),
        };
        let placed = Generation { slot: slot as u8, number, version, root: dir };
        self.current = Some(placed);
        Ok(placed)
    }

    // Drops the segment being written: it stays begun, and the next begin takes the next number, so none is reused.
    fn drop_segment(&mut self, builder: &mut Builder, e: Error) -> Error {
        builder.reset();
        (self.open, self.next) = (None, self.next + 1);
        e
    }
}

// Stores an info as a raw block; returns its CID and length.
fn put_info<S: Store>(store: &mut S, info: &Info) -> Result<(Cid, u64), Error> {
    let mut bytes = [0u8; INFO];
    let len = encode(info, &mut bytes);
    Ok((store.put(Codec::Raw, &bytes[..len])?, len as u64))
}
