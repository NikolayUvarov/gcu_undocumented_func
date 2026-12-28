//! What is typed and not saved is kept (257-APP-0311): a record of it in the program's own directory, which goes when the
//! file is saved or its changes are given up. One that is still there when the file is opened again is what a crash, a
//! power cut or a window closed in haste left, and is offered.
use crate::buffer::{Buffer, Moment, Refused, LIMIT};
use crate::chooser::same;
use crate::document::Document;
use crate::editor::{Dialog, Editor};
use crate::forms::{Form, PLAIN};
use crate::sha256::{Sha256, DIGEST};
use crate::watch::Stamp;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// A record is written this many milliseconds after the last change, and while changes go on so long after the first one.
const QUIET: usize = 2000;
const LONG: usize = 15_000;
/// A record that takes long to write is not written again for so many times as long.
const SHARE: usize = 20;
/// After a failure the next one is tried this much later.
const LATER: usize = 60_000;
/// Bytes written at once: between two such parts keys are answered.
const PART: usize = 64 << 10;
/// The largest record.
const MOST: usize = 2 * LIMIT;

const MAGIC: &[u8; 8] = b"EDITKEPT";
const VERSION: u32 = 1;
const HEAD: usize = 64;
/// What a record's name ends in.
const ENDING: &str = ".kept";
/// The longest path a record has.
const PATH: usize = 1 << 10;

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
pub(crate) fn saved(own: &mut dyn Own, name: &str, out: &mut [u8]) -> usize { match own.read(name, 0, out) { 0 => own.read(&format!("{}.new", name), 0, out), got => got } }

/// What a record says of its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head { pub path: String, stretches: usize, beside: usize, /** How the file was then. */ stamp: Stamp, cursor: usize, /** When it was written. */ pub at: u32, /** The length of the text. */ pub len: usize, writer: u64, turn: u32, /** How it is written in its file (257-APP-0322). */ form: u32 }

impl Head {
    fn bytes(&self) -> Vec<u8> {
        let (size, modified) = self.stamp.unwrap_or((u32::MAX, 0));
        let mut out = Vec::from(*MAGIC);
        for word in [VERSION, self.path.len() as u32, self.stretches as u32, self.beside as u32, size, modified, self.cursor as u32, self.at, self.form, self.len as u32, self.writer as u32, (self.writer >> 32) as u32, self.turn, 0] { out.extend_from_slice(&word.to_le_bytes()); }
        out.extend_from_slice(self.path.as_bytes());
        out
    }
    fn read(own: &mut dyn Own, name: &str) -> Option<Self> {
        let mut head = [0; HEAD];
        if own.read(name, 0, &mut head) < HEAD || head[..8] != *MAGIC { return None; }
        let word = |at: usize| u32::from_le_bytes(head[8 + 4 * at..][..4].try_into().unwrap_or_default());
        let (path, stretches, beside) = (word(1) as usize, word(2) as usize, word(3) as usize);
        if word(0) != VERSION || path > PATH || stretches.saturating_mul(8).saturating_add(beside) > MOST { return None; }
        let mut name_of = vec![0; path];
        if own.read(name, HEAD, &mut name_of) < path { return None; }
        Some(Self { path: String::from_utf8(name_of).ok()?, stretches, beside, stamp: (word(4) != u32::MAX).then(|| (word(4), word(5))), cursor: word(6) as usize, at: word(7), len: word(9) as usize, writer: word(10) as u64 | (word(11) as u64) << 32, turn: word(12), form: word(8) })
    }
    /// Whether its text can only be put together with the file as it was.
    fn needs_file(&self) -> bool { self.beside < self.len }
}

/// The date and the time of day of a FAT time.
pub fn when(at: u32) -> String {
    if at == 0 { return String::from("time not known"); }
    format!("{}-{:02}-{:02} {:02}:{:02}", 1980 + (at >> 25), at >> 21 & 15, at >> 16 & 31, at >> 11 & 31, at >> 5 & 63)
}

/// The stretches of a record and what lies beside its file, if it is whole.
fn contents(own: &mut dyn Own, name: &str, head: &Head) -> Option<(Vec<(u32, u32)>, Vec<u8>)> {
    let (begin, table) = (HEAD + head.path.len(), 8 * head.stretches);
    let mut all: Vec<u8> = Vec::new();
    let size = begin + table + head.beside + DIGEST;
    all.try_reserve_exact(size).ok()?;
    all.resize(size, 0);
    if own.read(name, 0, &mut all) < size { return None; }
    let mut hash = Sha256::new();
    hash.update(&all[..size - DIGEST]);
    if hash.finish() != all[size - DIGEST..] { return None; }
    let word = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap_or_default());
    let stretches = (begin..begin + table).step_by(8).map(|at| (word(at), word(at + 4))).collect();
    all.truncate(size - DIGEST);
    all.drain(..begin + table);
    Some((stretches, all))
}

// A record being written, a part at a time.
struct Writing { name: String, moment: Moment, head: Vec<u8>, index: usize, place: (usize, usize), at: usize, hash: Sha256, since: usize }

impl Writing {
    // The next part, or none when all of it is there; an error if the text can no longer be read as it was.
    fn part(&mut self, buffer: &Buffer) -> Result<Vec<u8>, ()> {
        let mut out = core::mem::take(&mut self.head);
        while out.len() + 8 <= PART && self.index < self.moment.count() {
            let (start, len) = self.moment.stretch(self.index);
            out.extend_from_slice(&start.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            self.index += 1;
        }
        if self.index == self.moment.count() && out.len() < PART {
            let begun = out.len();
            out.resize(PART, 0);
            let got = buffer.beside(&self.moment, &mut self.place, &mut out[begun..]).ok_or(())?;
            out.truncate(begun + got);
        }
        Ok(out)
    }
}

/// What is kept of an open file.
#[derive(Default)]
pub struct Keeping {
    name: Option<String>, // its record
    version: u64, // the text that has
    seen: u64, // the last text looked at, when that was, and when the first one after the record's was
    changed: usize,
    since: Option<usize>,
    rest: usize, // no record is written before this
    writing: Option<Writing>,
    failed: bool, // the last one could not be written, and that was said
    asked: bool, // a record of it was looked for since it was opened
}

/// What `Editor::keep` did: in how many milliseconds it has more to do, whether there is something new to show, and what is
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
    pub(crate) fn sooner(&mut self, ms: usize) { self.again = Some(self.again.map_or(ms, |again| again.min(ms))); }
}

/// A record that is offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer { name: String, pub head: Head, old: bool, /** The file is not as it was then. */ pub changed: bool }

impl Offer {
    /// Whether the text can be had.
    pub fn whole(&self) -> bool { !self.changed || !self.head.needs_file() }
}

/// What was answered to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer { Restore, Later, Drop }

/// The editor's part in it: who writes its records, and what is to be done when the program's directory is at hand.
#[derive(Default)]
pub struct Keeper { pub(crate) writer: u64, turn: u32, gone: Vec<String>, answers: Vec<(Offer, Answer)>, /** All the records are asked for. */ pub(crate) listing: bool }

impl Editor {
    /// Keeps what was typed and not saved, a part at a time: called whenever there is no key to answer.
    pub fn keep(&mut self, now: usize, own: &mut dyn Own) -> Kept {
        let mut kept = Kept::default();
        for name in core::mem::take(&mut self.keeper.gone) { own.remove(&name); }
        for (offer, answer) in core::mem::take(&mut self.keeper.answers) { kept.told.push(self.answered(offer, answer, own)); kept.shown = true; }
        if core::mem::take(&mut self.keeper.listing) { self.list_kept(own); kept.shown = true; }
        for file in self.files_mut() { if file.watched.known.is_none() && !file.path.is_empty() { file.watched.known = own.stamp(&file.path); } }
        self.keep_settings(own, &mut kept);
        self.keep_places(now, own, &mut kept);
        let versions = self.keep_versions(now, own, &mut kept);
        if self.asks_kept() { kept.shown |= self.look(own); }
        if versions { kept.sooner(0); return kept; }
        // The one that is being written goes first: a file is written to at a time.
        let first = self.files().iter().position(|file| file.keeping.writing.is_some()).unwrap_or(0);
        for index in (first..self.files().len()).chain(0..first) {
            let Err(why) = self.keep_one(index, now, own, &mut kept) else { if kept.again == Some(0) { break } else { continue } };
            let file = &mut self.files_mut()[index];
            if let Some(writing) = file.keeping.writing.take() { let _ = own.finish(); own.remove(&writing.name); }
            file.keeping.rest = now + LATER;
            kept.sooner(LATER);
            if core::mem::replace(&mut file.keeping.failed, true) { continue; }
            let said = format!("What is typed in {} is not kept for a crash: {}", file.name(), why);
            kept.told.push(format!("NOT KEPT: {}", why));
            kept.shown = true;
            self.say(false, said);
        }
        kept
    }

    fn keep_one(&mut self, index: usize, now: usize, own: &mut dyn Own, kept: &mut Kept) -> Result<(), String> {
        let (writer, turn) = (self.keeper.writer, self.keeper.turn);
        let texts = self.settings.texts;
        let file = &mut self.files_mut()[index];
        let (buffer, keeping) = (&file.buffer, &mut file.keeping);
        if !buffer.modified() || !texts || file.settings {
            // Saved, or undone, or not wanted: there is nothing to keep.
            if let Some(writing) = keeping.writing.take() { let _ = own.finish(); own.remove(&writing.name); }
            if let Some(name) = keeping.name.take() { own.remove(&name); kept.told.push(format!("NO LONGER KEPT: {}", name)); }
            (keeping.since, keeping.version) = (None, buffer.version());
            return Ok(());
        }
        if let Some(writing) = &mut keeping.writing {
            match writing.part(buffer) {
                // The text was laid out anew: from the start.
                Err(()) => { let _ = own.finish(); own.remove(&writing.name); keeping.writing = None; }
                Ok(part) if !part.is_empty() => { writing.hash.update(&part); own.write(writing.at, &part)?; writing.at += part.len(); }
                Ok(_) => {
                    let writing = keeping.writing.take().unwrap();
                    own.write(writing.at, &writing.hash.finish())?;
                    if let Err(why) = own.finish() { own.remove(&writing.name); return Err(why); }
                    keeping.version = writing.moment.version;
                    keeping.since = (keeping.version != buffer.version()).then_some(now);
                    (keeping.rest, keeping.failed) = (now + SHARE * (now - writing.since), false);
                    kept.told.push(format!("KEPT {} BYTES OF {} IN {}", writing.moment.len, if file.path.is_empty() { "A NEW TEXT" } else { &file.path }, writing.name));
                    // The one before it goes only now.
                    if let Some(before) = file.keeping.name.replace(writing.name) { own.remove(&before); }
                }
            }
            kept.sooner(0);
            return Ok(());
        }
        if keeping.version == buffer.version() { return Ok(()); }
        if keeping.seen != buffer.version() || keeping.since.is_none() { (keeping.seen, keeping.changed) = (buffer.version(), now); keeping.since.get_or_insert(now); }
        let due = (keeping.changed + QUIET).min(keeping.since.unwrap_or(now) + LONG).max(keeping.rest);
        if now < due { kept.sooner(due - now); return Ok(()); }
        let moment = buffer.moment().ok_or_else(|| String::from(Refused::NoMemory.text()))?;
        if file.path.len() > PATH || 8 * moment.count() + moment.beside > MOST { return Err(String::from("too many changes; F2 saves them")); }
        if buffer.lost() { return Err(String::from("its file is gone")); }
        let head = Head { path: file.path.clone(), stretches: moment.count(), beside: moment.beside, stamp: file.watched.known.flatten(), cursor: file.cursor, at: own.now(), len: moment.len, writer, turn, form: buffer.form().number() };
        let name = format!("{:X}-{}{}", writer, turn, ENDING);
        own.create(&name)?;
        keeping.writing = Some(Writing { name, moment, head: head.bytes(), index: 0, place: (0, 0), at: 0, hash: Sha256::new(), since: now });
        self.keeper.turn += 1;
        kept.sooner(0);
        Ok(())
    }

    /// Who writes the records: a number that another run of the program does not have.
    pub fn keeps_as(&mut self, writer: u64) { self.keeper.writer = writer; }

    /// Whether a record of the file shown is still to be looked for: before a key is answered.
    pub fn asks_kept(&self) -> bool { self.dialog.is_none() && !self.menu.open && !self.busy() && !self.file().keeping.asked }

    /// The editor is left: its changes are saved or given up.
    pub fn leave(&mut self, own: &mut dyn Own) {
        let mut gone = core::mem::take(&mut self.keeper.gone);
        for file in self.files_mut() { gone.extend(file.keeping.names()); }
        if !gone.is_empty() { let _ = own.finish(); }
        for name in gone { own.remove(&name); }
        self.finish_versions(own);
        self.write_places(own);
        self.keep_settings(own, &mut Kept::default());
    }
    /// A file is closed, its changes saved or given up.
    pub(crate) fn left(&mut self, mut file: Document) {
        self.place_of(&file);
        self.keeper.gone.extend(file.keeping.names());
    }

    // The records there are but for those of the files open here, the newest first. Of two that one run of the program left of
    // one file the older one counts only if the newer one was cut off; what is no record goes, unless it was just written to.
    fn records(&mut self, own: &mut dyn Own) -> Vec<Offer> {
        let names = own.names();
        let mut found: Vec<(String, Head, bool)> = Vec::new();
        for (name, old) in names {
            if !name.ends_with(ENDING) || self.files().iter().any(|file| file.keeping.has(&name)) { continue; }
            match Head::read(own, &name) { Some(head) => found.push((name, head, old)), None => if old { own.remove(&name); } }
        }
        found.sort_by(|a, b| (b.1.at, b.1.turn).cmp(&(a.1.at, a.1.turn)));
        let mut offers: Vec<Offer> = Vec::new();
        for (name, head, old) in found {
            if let Some(index) = offers.iter().position(|offer| offer.head.writer == head.writer && same(&offer.head.path, &head.path)) {
                if contents(own, &offers[index].name, &offers[index].head).is_some() { own.remove(&name); continue; }
                let cut = offers.remove(index);
                if cut.old { own.remove(&cut.name); }
            }
            let changed = !head.path.is_empty() && own.stamp(&head.path).flatten() != head.stamp;
            offers.push(Offer { name, head, old, changed });
        }
        offers
    }

    // Whether there is a record of the active file, which is offered; the newest one that is whole and has another text.
    fn look(&mut self, own: &mut dyn Own) -> bool {
        let file = self.file_mut();
        file.keeping.asked = true;
        // Not over what is typed already.
        if file.buffer.modified() { return false; }
        let path = file.path.clone();
        let offers = self.records(own);
        let others = offers.iter().filter(|offer| !same(&offer.head.path, &path)).count();
        for offer in offers.into_iter().filter(|offer| same(&offer.head.path, &path)) {
            // One that is not whole was cut off, unless another editor is at it.
            let Some((_, beside)) = contents(own, &offer.name, &offer.head) else { if offer.old { own.remove(&offer.name); } continue };
            if !offer.head.needs_file() && offer.head.form == self.file().buffer.form().number() && self.file().buffer.is(&beside) { own.remove(&offer.name); continue; }
            self.dialog = Some(Dialog::Kept(offer, 0));
            return true;
        }
        if !path.is_empty() || others == 0 { return false; }
        self.say(true, format!("{} not saved last time: Menu, File, Texts not saved", if others == 1 { String::from("A text was") } else { format!("{} texts were", others) }));
        true
    }

    fn answered(&mut self, offer: Offer, answer: Answer, own: &mut dyn Own) -> String {
        let done = |what: &str| format!("{} {}", what, offer.name);
        match answer {
            Answer::Later => done("LEFT"),
            // There may be another one.
            Answer::Drop => { own.remove(&offer.name); self.file_mut().keeping.asked = false; done("THROWN AWAY:") }
            Answer::Restore => {
                let Some((stretches, beside)) = contents(own, &offer.name, &offer.head) else { self.say(false, String::from("It can no longer be read")); return done("NOT READ:") };
                if let Err(why) = self.restored(&stretches, &beside, offer.head.cursor, Form::of(offer.head.form).unwrap_or(PLAIN)) { self.say(false, String::from(why.text())); return done("NOT RESTORED:"); }
                let said = done("RESTORED FROM");
                let file = self.file_mut();
                (file.keeping.version, file.keeping.since) = (file.buffer.version(), None);
                // Its record goes on being this file's.
                if let Some(before) = file.keeping.name.replace(offer.name) { own.remove(&before); }
                self.say(true, String::from("The text that was not saved is back; Ctrl+U shows the file as it is"));
                said
            }
        }
    }
    pub(crate) fn answer_kept(&mut self, offer: Offer, answer: Answer) { self.keeper.answers.push((offer, answer)); }

    fn list_kept(&mut self, own: &mut dyn Own) {
        let offers = self.records(own);
        if offers.is_empty() { return self.say(true, String::from("There is no text that was not saved")); }
        self.dialog = Some(Dialog::NotSaved(offers, Default::default()));
    }
}

impl Keeping {
    pub(crate) fn writes(&self) -> bool { self.writing.is_some() }
    fn names(&mut self) -> impl Iterator<Item = String> { self.name.take().into_iter().chain(self.writing.take().map(|writing| writing.name)) }
    fn has(&self, name: &str) -> bool { self.name.as_deref() == Some(name) || self.writing.as_ref().is_some_and(|writing| writing.name == name) }
}
