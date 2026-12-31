//! What is typed and not saved is kept (257-APP-0311, 258-APP-0340, 000-APP-0390): a record of it in the program's own
//! directory, which goes when the file is saved or its changes are given up. One that is still there later is what a crash,
//! a power cut or a window closed in haste left, and is offered. Here is what these programs have in common, and the records
//! of one that has one document open and writes it whole (`write`, `calc`); `edit` has records of its own, as its files are
//! larger. No system calls: tested on the host by tests/edit_host.rs, tests/write_screen_host.rs and tests/calc_screen_host.rs.
use crate::chooser::same;
use crate::sha256::{Sha256, DIGEST};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// A record is written this many milliseconds after the last change, and while changes go on so long after the first one.
pub const QUIET: usize = 2000;
pub const LONG: usize = 15_000;
/// A record that takes long to write is not written again for so many times as long.
pub const SHARE: usize = 20;
/// After a failure the next one is tried this much later.
pub const LATER: usize = 60_000;
/// Bytes written at once: between two such parts keys are answered.
pub const PART: usize = 64 << 10;
/// The largest record.
pub const MOST: usize = 16 << 20;
/// What a record's name ends in.
pub const ENDING: &str = ".kept";
/// The longest path a record has.
pub const PATH: usize = 1 << 10;

/// A file's size and time; none if there is no file.
pub type Stamp = Option<(u32, u32)>;

/// What the program gives for it: its own directory, and what the system says of a file and of the time.
pub trait Own {
    /// The names there; of each, whether it was not written to for the last ten minutes.
    fn names(&mut self) -> Vec<(String, bool)>;
    fn read(&mut self, name: &str, at: usize, out: &mut [u8]) -> usize;
    /// Makes a file, the one that `write` and `finish` go to; fails if there is one of this name.
    fn create(&mut self, name: &str) -> Result<(), String>;
    fn write(&mut self, at: usize, part: &[u8]) -> Result<(), String>;
    /// All of it is on the disk after this.
    fn finish(&mut self) -> Result<(), String>;
    fn remove(&mut self, name: &str);
    /// A whole file in place of the one before: the files' places (257-APP-0313), the settings (257-APP-0316). It is written
    /// as `name.new` first, so one of the two is whole whenever the power goes.
    fn put(&mut self, name: &str, text: &[u8]) -> Result<(), String>;
    /// How a file is on the disk, or none if that is not known.
    fn stamp(&mut self, path: &str) -> Option<Stamp>;
    /// The local time as a file's is told: a FAT date and time; 0 if it is not known.
    fn now(&mut self) -> u32;
}

/// Reads what `put` wrote; a power cut between the old one's going and the new one's getting its name leaves the new one.
pub fn saved(own: &mut dyn Own, name: &str, out: &mut [u8]) -> usize { match own.read(name, 0, out) { 0 => own.read(&format!("{}.new", name), 0, out), got => got } }

/// The date and the time of day of a FAT time.
pub fn when(at: u32) -> String {
    if at == 0 { return String::from("time not known"); }
    format!("{}-{:02}-{:02} {:02}:{:02}", 1980 + (at >> 25), at >> 21 & 15, at >> 16 & 31, at >> 11 & 31, at >> 5 & 63)
}

/// What a look at it did: in how many milliseconds there is more to do, whether there is something new to show, and what is
/// said of it in the log.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Kept { pub again: Option<usize>, pub shown: bool, pub told: Vec<String> }

impl Kept {
    /// This and what `other` says.
    pub fn and(mut self, other: Self) -> Self {
        if let Some(ms) = other.again { self.sooner(ms); }
        self.shown |= other.shown;
        self.told.extend(other.told);
        self
    }
    pub fn sooner(&mut self, ms: usize) { self.again = Some(self.again.map_or(ms, |again| again.min(ms))); }
}

/// What was answered to a record that was offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer { Restore, Later, Drop }

// --- One document, written whole ---

const MAGIC: &[u8; 8] = b"MINDKEPT";
const VERSION: u32 = 1;
const HEAD: usize = 52;

/// What a record says of its document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head { pub path: String, /** How the file was then. */ stamp: Stamp, /** When it was written. */ pub at: u32, len: usize, writer: u64, turn: u32, /** Which edition of the program's own form it has. */ form: u32 }

impl Head {
    fn bytes(&self) -> Vec<u8> {
        let (size, modified) = self.stamp.unwrap_or((u32::MAX, 0));
        let mut out = Vec::from(*MAGIC);
        for word in [VERSION, self.form, self.path.len() as u32, self.len as u32, size, modified, self.at, self.writer as u32, (self.writer >> 32) as u32, self.turn, 0] { out.extend_from_slice(&word.to_le_bytes()); }
        out.extend_from_slice(self.path.as_bytes());
        out
    }
    fn read(own: &mut dyn Own, name: &str) -> Option<Self> {
        let mut head = [0; HEAD];
        if own.read(name, 0, &mut head) < HEAD || head[..8] != *MAGIC { return None; }
        let word = |at: usize| u32::from_le_bytes(head[8 + 4 * at..][..4].try_into().unwrap_or_default());
        let (path, len) = (word(2) as usize, word(3) as usize);
        if word(0) != VERSION || path > PATH || len > MOST { return None; }
        let mut name_of = vec![0; path];
        if own.read(name, HEAD, &mut name_of) < path { return None; }
        Some(Self { path: String::from_utf8(name_of).ok()?, stamp: (word(4) != u32::MAX).then(|| (word(4), word(5))), at: word(6), len, writer: word(7) as u64 | (word(8) as u64) << 32, turn: word(9), form: word(1) })
    }
}

/// A record that is offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer { name: String, pub head: Head, old: bool, /** The file is not as it was then. */ pub changed: bool }

/// What the document is at this moment; `version`: none if it has no changes that are to be kept.
pub struct Now<'a> { pub path: &'a str, pub stamp: Stamp, pub version: Option<u64>, /** All of it, in the program's own form; none if that has more than [`MOST`] bytes. */ pub whole: &'a dyn Fn() -> Option<Vec<u8>> }

// A record being written, a part at a time.
struct Writing { name: String, bytes: Vec<u8>, at: usize, version: u64, since: usize }

/// The records of a program that has one document open.
#[derive(Default)]
pub struct Keeper {
    writer: u64,
    turn: u32,
    form: u32,
    gone: Vec<String>,  // records of documents that are no longer open
    left: bool,         // one of them was being written
    name: Option<String>, // the document's record, and which version of it that has
    version: Option<u64>,
    seen: Option<u64>, // the last version looked at, when that was, and when the first one after the record's was
    changed: usize,
    since: Option<usize>,
    rest: usize, // no record is written before this
    writing: Option<Writing>,
    failed: bool, // the last one could not be written, and that was said
}

impl Keeper {
    /// `form`: the edition of what the program writes; records of another one are not read.
    pub fn new(form: u32) -> Self { Self { form, ..Self::default() } }
    /// Who writes the records: a number that another run of the program does not have.
    pub fn by(&mut self, writer: u64) { self.writer = writer; }

    /// Writes a part of what is to be written; called whenever there is no key to answer. What it gives is why nothing is
    /// kept, once.
    pub fn keep(&mut self, now: usize, own: &mut dyn Own, document: &Now, kept: &mut Kept) -> Option<String> {
        if core::mem::take(&mut self.left) { let _ = own.finish(); }
        for name in core::mem::take(&mut self.gone) { own.remove(&name); }
        let why = self.step(now, own, document, kept).err()?;
        if let Some(writing) = self.writing.take() { let _ = own.finish(); own.remove(&writing.name); }
        self.rest = now + LATER;
        kept.sooner(LATER);
        if core::mem::replace(&mut self.failed, true) { return None; }
        kept.told.push(format!("NOT KEPT: {}", why));
        kept.shown = true;
        Some(why)
    }

    fn step(&mut self, now: usize, own: &mut dyn Own, document: &Now, kept: &mut Kept) -> Result<(), String> {
        let Some(version) = document.version else {
            // Saved, or undone, or not wanted: there is nothing to keep.
            if let Some(writing) = self.writing.take() { let _ = own.finish(); own.remove(&writing.name); }
            if let Some(name) = self.name.take() { own.remove(&name); kept.told.push(format!("NO LONGER KEPT: {}", name)); }
            (self.since, self.version) = (None, None);
            return Ok(());
        };
        if let Some(writing) = &mut self.writing {
            let end = writing.bytes.len().min(writing.at + PART);
            own.write(writing.at, &writing.bytes[writing.at..end])?;
            writing.at = end;
            kept.sooner(0);
            if end < writing.bytes.len() { return Ok(()); }
            let Some(writing) = self.writing.take() else { return Ok(()) };
            if let Err(why) = own.finish() { own.remove(&writing.name); return Err(why); }
            self.version = Some(writing.version);
            self.since = (writing.version != version).then_some(now);
            (self.rest, self.failed) = (now + SHARE * (now - writing.since), false);
            kept.told.push(format!("KEPT {} BYTES OF {} IN {}", writing.bytes.len(), if document.path.is_empty() { "A NEW DOCUMENT" } else { document.path }, writing.name));
            // The one before it goes only now.
            if let Some(before) = self.name.replace(writing.name) { own.remove(&before); }
            return Ok(());
        }
        if self.version == Some(version) { return Ok(()); }
        if self.seen != Some(version) || self.since.is_none() { (self.seen, self.changed) = (Some(version), now); self.since.get_or_insert(now); }
        let due = (self.changed + QUIET).min(self.since.unwrap_or(now) + LONG).max(self.rest);
        if now < due { kept.sooner(due - now); return Ok(()); }
        let Some(whole) = (document.whole)().filter(|whole| document.path.len() <= PATH && whole.len() <= MOST) else { return Err(String::from("it is too large for that")) };
        let mut bytes = Head { path: String::from(document.path), stamp: document.stamp, at: own.now(), len: whole.len(), writer: self.writer, turn: self.turn, form: self.form }.bytes();
        bytes.extend_from_slice(&whole);
        let mut hash = Sha256::new();
        hash.update(&bytes);
        bytes.extend_from_slice(&hash.finish());
        let name = format!("{:X}-{}{}", self.writer, self.turn, ENDING);
        self.turn += 1;
        own.create(&name)?;
        self.writing = Some(Writing { name, bytes, at: 0, version, since: now });
        kept.sooner(0);
        Ok(())
    }

    /// The document is no longer open, its changes saved or given up.
    pub fn close(&mut self) {
        self.left |= self.writing.is_some();
        self.gone.extend(self.name.take().into_iter().chain(self.writing.take().map(|writing| writing.name)));
        (self.version, self.seen, self.since, self.rest, self.failed) = (None, None, None, 0, false);
    }
    /// The program ends: as `close`, and at once.
    pub fn leave(&mut self, own: &mut dyn Own) {
        self.close();
        if core::mem::take(&mut self.left) { let _ = own.finish(); }
        for name in core::mem::take(&mut self.gone) { own.remove(&name); }
    }

    /// The records there are but for the document's own, the newest first. Of two that one run of the program left of one file
    /// the older one counts only if the newer one was cut off; what is no record goes, unless it was just written to.
    pub fn records(&self, own: &mut dyn Own, kept: &mut Kept) -> Vec<Offer> {
        let mut found: Vec<(String, Head, bool)> = Vec::new();
        for (name, old) in own.names() {
            if !name.ends_with(ENDING) || self.name.as_ref() == Some(&name) || self.writing.as_ref().is_some_and(|writing| writing.name == name) || self.gone.contains(&name) { continue; }
            match Head::read(own, &name) {
                Some(head) if head.form == self.form => found.push((name, head, old)),
                Some(head) => kept.told.push(format!("NOT READ: {} IS OF EDITION {}, NOT {}", name, head.form, self.form)),
                None => if old { own.remove(&name); }
            }
        }
        found.sort_by(|a, b| (b.1.at, b.1.turn).cmp(&(a.1.at, a.1.turn)));
        let mut offers: Vec<Offer> = Vec::new();
        for (name, head, old) in found {
            if let Some(index) = offers.iter().position(|offer| offer.head.writer == head.writer && same(&offer.head.path, &head.path)) {
                if contents(own, &offers[index]).is_some() { own.remove(&name); continue; }
                let cut = offers.remove(index);
                if cut.old { own.remove(&cut.name); }
            }
            let changed = !head.path.is_empty() && own.stamp(&head.path).flatten() != head.stamp;
            offers.push(Offer { name, head, old, changed });
        }
        offers
    }

    /// The record's document is the one shown now, in this version: the record goes on being its own.
    pub fn taken(&mut self, offer: &Offer, version: u64, own: &mut dyn Own) {
        (self.version, self.since) = (Some(version), None);
        if let Some(before) = self.name.replace(offer.name.clone()) { own.remove(&before); }
    }
}

/// What a record has of its document, if it is whole.
pub fn contents(own: &mut dyn Own, offer: &Offer) -> Option<Vec<u8>> {
    let begin = HEAD + offer.head.path.len();
    let size = begin + offer.head.len + DIGEST;
    let mut all: Vec<u8> = Vec::new();
    all.try_reserve_exact(size).ok()?;
    all.resize(size, 0);
    if own.read(&offer.name, 0, &mut all) < size { return None; }
    let mut hash = Sha256::new();
    hash.update(&all[..size - DIGEST]);
    if hash.finish() != all[size - DIGEST..] { return None; }
    all.truncate(size - DIGEST);
    all.drain(..begin);
    Some(all)
}

impl Offer {
    /// The record's file, for the log.
    pub fn name(&self) -> &str { &self.name }
    /// It is thrown away.
    pub fn drop(self, own: &mut dyn Own) { own.remove(&self.name); }
    /// It was cut off: it goes, unless another run of the program is at it.
    pub fn cut(self, own: &mut dyn Own) { if self.old { own.remove(&self.name); } }
}
