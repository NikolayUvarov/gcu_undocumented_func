//! Earlier versions of a file (257-APP-0315): what a save writes over is kept in the program's own directory, a part at a time,
//! and is put back or shown beside the text from the menu.
use crate::buffer::Buffer;
use crate::chooser::same;
use crate::editor::{Dialog, Editor};
use crate::kept::{when, Kept, Own};
use crate::places::lasts;
use crate::sha256::Sha256;
use crate::watch::Stamp;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How the names of their files end, the largest text kept, and the most of all files together and of one.
const ENDING: &str = ".was";
pub const LARGEST: usize = 2 << 20;
pub const MOST: usize = 16 << 20;
pub const EACH: usize = 20;
/// The milliseconds between two kept of an open file: what lies between them undo has.
const APART: usize = 10 * 60_000;
/// What is written between two looks for a key, and what may wait for that.
const PART: usize = 64 << 10;
const WAITING: usize = 4 * LARGEST;
const MAGIC: &[u8; 8] = b"EDITWAS1";
const HEAD: usize = 16;
const DIGEST: usize = 32;
const PATH: usize = 1 << 10;

/// A version there is, as its file's name says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version { name: String, file: u32, /** When the text was written, as a FAT time. */ pub at: u32, pub len: usize }

impl Version {
    fn of(path: &str, at: u32, len: usize) -> Self { let file = number(path); Self { name: format!("{:08X}-{:08X}-{:X}{}", file, at, len, ENDING), file, at, len } }
    fn read(name: String) -> Option<Self> {
        let mut parts = name.strip_suffix(ENDING)?.split('-').map(|part| u32::from_str_radix(part, 16));
        let (Some(Ok(file)), Some(Ok(at)), Some(Ok(len)), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return None };
        Some(Self { name, file, at, len: len as usize })
    }
    pub fn told(&self) -> String { format!("{}  {} bytes", when(self.at), self.len) }
}

// The number a path has in the names: one for all ways of writing it that are the same file (FNV-1a).
fn number(path: &str) -> u32 {
    let (volume, rest) = path.split_at(path.find(':').map_or(0, |colon| colon + 1));
    let mut hash = 0x811C_9DC5u32;
    for c in volume.chars().chain(rest.trim_start_matches('/').chars()).flat_map(char::to_lowercase) { hash = (hash ^ c as u32).wrapping_mul(0x0100_0193); }
    hash
}

// Its text, if it is whole and of this file.
fn contents(own: &mut dyn Own, version: &Version, path: &str) -> Option<Vec<u8>> {
    let mut head = [0; HEAD];
    if own.read(&version.name, 0, &mut head) < HEAD || head[..8] != *MAGIC { return None; }
    let word = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap_or_default()) as usize;
    let (named, len) = (word(8), word(12));
    if named > PATH || len > LARGEST { return None; }
    let size = HEAD + named + len + DIGEST;
    let mut all: Vec<u8> = Vec::new();
    all.try_reserve_exact(size).ok()?;
    all.resize(size, 0);
    if own.read(&version.name, 0, &mut all) < size { return None; }
    let mut hash = Sha256::new();
    hash.update(&all[..size - DIGEST]);
    if hash.finish() != all[size - DIGEST..] || !core::str::from_utf8(&all[HEAD..HEAD + named]).is_ok_and(|name| same(name, path)) { return None; }
    all.truncate(size - DIGEST);
    all.drain(..HEAD + named);
    Some(all)
}

// All there are, the newest first.
fn list(own: &mut dyn Own) -> Vec<Version> {
    let mut all: Vec<Version> = own.names().into_iter().filter_map(|(name, _)| Version::read(name)).collect();
    all.sort_by(|a, b| b.at.cmp(&a.at));
    all
}

// Those that go when `new` is kept: the oldest ones of its file, then the oldest of all.
fn surplus(all: &[Version], new: &Version) -> Vec<String> {
    let (mut of_it, mut bytes) = (1, new.len);
    all.iter().filter(|one| {
        if one.file == new.file { of_it += 1; if of_it > EACH { return true; } }
        bytes += one.len;
        bytes > MOST
    }).map(|one| one.name.clone()).collect()
}

/// What is to be done with a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish { PutBack, Beside, Drop }

// A text a save wrote over: the file, when that was written, and the text.
struct Was { path: String, at: u32, text: Vec<u8> }
struct Writing { name: String, bytes: Vec<u8>, at: usize }

/// The editor's part: what waits to be kept, the version being written, and what the user asked for.
#[derive(Default)]
pub struct Versions { now: usize, before: Option<Was>, waiting: Vec<Was>, writing: Option<Writing>, failed: bool, asked: Vec<(Version, Wish)>, /** The list is asked for. */ pub(crate) listing: bool }

impl Versions { pub(crate) fn waits(&self) -> bool { self.listing || !self.asked.is_empty() } }

impl Editor {
    /// Whether the file `path`, which is as `stamp` says, is to be read and given to `writes_over` before the text shown is saved
    /// there. The first save since the text was opened, one after ten minutes, and one over another program's text.
    pub fn keeps_version(&self, path: &str, stamp: Option<Stamp>) -> bool {
        let Some(Some((size, at))) = stamp else { return false };
        if size == 0 || size as usize > LARGEST || !lasts(path) || self.keeper.writer == 0 || !self.settings.versions { return false; }
        let file = self.file();
        if !same(&file.path, path) || file.watched.known.is_some_and(|known| known != Some((size, at))) { return true; }
        file.buffer.modified() && file.versioned.is_none_or(|last| self.versions.now >= last + APART)
    }
    /// What the file `path` has before the save, and when it was written.
    pub fn writes_over(&mut self, path: &str, at: u32, text: Vec<u8>) {
        if text.is_empty() || text.len() > LARGEST || path.len() > PATH { return; }
        if self.versions.waiting.iter().map(|was| was.text.len()).sum::<usize>() + text.len() > WAITING { return; }
        self.versions.before = Some(Was { path: String::from(path), at, text });
    }
    // The save was made, or not: then there is nothing to keep.
    pub(crate) fn wrote_over(&mut self, saved: bool) {
        let Some(was) = self.versions.before.take().filter(|_| saved) else { return };
        self.versions.waiting.push(was);
        let now = self.versions.now;
        self.file_mut().versioned = Some(now);
    }

    /// Does what the user asked for, and writes a part of what is to be kept; whether that goes on.
    pub(crate) fn keep_versions(&mut self, now: usize, own: &mut dyn Own, kept: &mut Kept) -> bool {
        self.versions.now = now;
        for (version, wish) in core::mem::take(&mut self.versions.asked) { kept.told.push(self.wished(version, wish, own)); kept.shown = true; }
        if core::mem::take(&mut self.versions.listing) { self.list_versions(own); kept.shown = true; }
        // A file is written to at a time.
        if self.files().iter().any(|file| file.keeping.writes()) { return false; }
        match self.write_version(own, kept) {
            Ok(more) => more,
            Err(why) => {
                if let Some(writing) = self.versions.writing.take() { let _ = own.finish(); own.remove(&writing.name); }
                self.versions.waiting.clear();
                if !core::mem::replace(&mut self.versions.failed, true) {
                    kept.told.push(format!("VERSION NOT KEPT: {}", why));
                    kept.shown = true;
                    self.say(false, format!("Saved, but the version before it is not kept: {}", why));
                }
                false
            }
        }
    }

    fn write_version(&mut self, own: &mut dyn Own, kept: &mut Kept) -> Result<bool, String> {
        if let Some(writing) = &mut self.versions.writing {
            let end = writing.bytes.len().min(writing.at + PART);
            own.write(writing.at, &writing.bytes[writing.at..end])?;
            writing.at = end;
            if end < writing.bytes.len() { return Ok(true); }
            own.finish()?;
            kept.told.push(format!("VERSION KEPT IN {}", writing.name));
            (self.versions.writing, self.versions.failed) = (None, false);
            return Ok(!self.versions.waiting.is_empty());
        }
        if self.versions.waiting.is_empty() { return Ok(false); }
        let was = self.versions.waiting.remove(0);
        let new = Version::of(&was.path, was.at, was.text.len());
        let mut all = list(own);
        if let Some(there) = all.iter().position(|one| one.name == new.name) {
            if contents(own, &new, &was.path).as_ref() == Some(&was.text) { return Ok(true); }
            own.remove(&all.remove(there).name);
        }
        for name in surplus(&all, &new) { own.remove(&name); }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(HEAD + was.path.len() + was.text.len() + DIGEST).map_err(|_| String::from("out of memory"))?;
        bytes.extend_from_slice(MAGIC);
        for len in [was.path.len(), was.text.len()] { bytes.extend_from_slice(&(len as u32).to_le_bytes()); }
        bytes.extend_from_slice(was.path.as_bytes());
        bytes.extend_from_slice(&was.text);
        let mut hash = Sha256::new();
        hash.update(&bytes);
        bytes.extend_from_slice(&hash.finish());
        own.create(&new.name)?;
        self.versions.writing = Some(Writing { name: new.name, bytes, at: 0 });
        Ok(true)
    }

    // The editor is left: what waits is written now.
    pub(crate) fn finish_versions(&mut self, own: &mut dyn Own) {
        let mut kept = Kept::default();
        let now = self.versions.now;
        while self.keep_versions(now, own, &mut kept) {}
    }

    fn list_versions(&mut self, own: &mut dyn Own) {
        let path = self.file().path.clone();
        if path.is_empty() { return self.say(true, String::from("It has no file yet")); }
        let wanted = number(&path);
        let versions: Vec<Version> = list(own).into_iter().filter(|one| one.file == wanted).collect();
        if versions.is_empty() { return self.say(true, String::from("None yet: a save keeps what it writes over, up to 2 MiB, but not on ram:")); }
        self.dialog = Some(Dialog::Versions(versions, Default::default()));
    }
    /// Done when the program's directory is at hand.
    pub(crate) fn wish(&mut self, version: Version, wish: Wish) { self.versions.asked.push((version, wish)); }

    fn wished(&mut self, version: Version, wish: Wish, own: &mut dyn Own) -> String {
        let path = self.file().path.clone();
        if wish == Wish::Drop { own.remove(&version.name); return format!("VERSION THROWN AWAY: {}", version.name); }
        let Some(text) = contents(own, &version, &path) else {
            self.say(false, String::from("This version can no longer be read"));
            return format!("VERSION NOT READ: {}", version.name);
        };
        if wish == Wish::Beside { self.beside(text, &path, &version); return format!("VERSION OPENED: {}", version.name); }
        let text = Buffer::from(text);
        match self.changed(text.len(), |file| file.reread(&text)) {
            Ok(true) => self.say(true, format!("The text of {}; Ctrl+U takes it back, F2 saves it", when(version.at))),
            Ok(false) => self.say(true, format!("The text is the same as that of {}", when(version.at))),
            Err(why) => { self.say(false, String::from(why.text())); return format!("VERSION NOT PUT BACK: {}", version.name); }
        }
        format!("VERSION PUT BACK: {}", version.name)
    }
}
