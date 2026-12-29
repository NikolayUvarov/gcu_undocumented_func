//! Where the files were left (257-APP-0313): the place in each and which were open together, in the program's own directory.
//! A file opened again is shown from there, and `Files of last time` lists them.
use crate::chooser::same;
use crate::document::Document;
use crate::editor::{Dialog, Editor};
use crate::kept::{saved, when, Kept, Own};
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The file they are in, how many are remembered, and the most bytes read of it.
pub const NAME: &str = "places";
const MOST: usize = 200;
const READ: usize = 128 << 10;
/// The milliseconds between two looks at the cursors, and from a move to its being written.
const LOOK: usize = 1000;
const REST: usize = 30_000;

/// A file's place: the line counted from 0 and the byte in it, or the byte of the file when its bytes are shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place { pub path: String, pub line: usize, pub byte: usize, pub bytes: bool, /** When it was written, as a FAT time. */ pub at: u32,
                   /** The run of an editor that had it open when it wrote this; 0 for a file closed before that. */ pub run: u64 }

impl Place {
    fn of(file: &Document, run: u64) -> Self {
        let bytes = file.hex.is_some();
        let line = if bytes { 0 } else { file.line() };
        Self { path: file.path.clone(), line, byte: file.cursor - if bytes { 0 } else { file.buffer.line_start(line) }, bytes, at: 0, run }
    }
    fn text(&self) -> String { format!("{:08X}\t{:X}\t{}\t{}\t{}\t{}\n", self.at, self.run, self.line + 1, self.byte, if self.bytes { 'B' } else { 'T' }, self.path) }
    fn read(line: &str) -> Option<Self> {
        let mut parts = line.splitn(6, '\t');
        let mut next = || parts.next();
        Some(Self { at: u32::from_str_radix(next()?, 16).ok()?, run: u64::from_str_radix(next()?, 16).ok()?, line: next()?.parse::<usize>().ok()?.checked_sub(1)?, byte: next()?.parse().ok()?, bytes: next()? == "B",
                    path: String::from(next().filter(|path| !path.is_empty())?) })
    }
    /// What the list says of it.
    pub fn told(&self) -> String { format!("{}  {}{}", when(self.at), self.path, if self.bytes { format!(" at {:X}", self.byte) } else { format!(":{}", self.line + 1) }) }
}

// Files on these are gone with the next start.
pub(crate) fn lasts(path: &str) -> bool { !path.is_empty() && !["ram:", "log:"].iter().any(|volume| path.get(..volume.len()).is_some_and(|head| same(head, volume))) }

/// Whether the file `path` is below the directory `root`, as `parent` names one.
pub fn within(root: &str, path: &str) -> bool {
    if root.is_empty() { return !path.contains(':'); }
    let slash = !root.ends_with(':') as usize;
    path.get(..root.len()).is_some_and(|head| same(head, root)) && path.len() > root.len() + slash && (slash == 0 || path[root.len()..].starts_with('/'))
}

fn put(list: &mut Vec<Place>, place: Place) {
    list.retain(|one| !same(&one.path, &place.path));
    list.insert(0, place);
    list.truncate(MOST);
}

fn load(own: &mut dyn Own) -> Vec<Place> {
    let mut text = vec![0; READ];
    let got = saved(own, NAME, &mut text);
    text.truncate(got);
    // The last line may have been cut off.
    text.split_inclusive(|&byte| byte == b'\n').filter_map(|line| Place::read(core::str::from_utf8(line).ok()?.strip_suffix('\n')?)).take(MOST).collect()
}

/// The editor's part: what was written last, what is to be, and what the list was asked for.
#[derive(Default)]
pub struct Placer { next: usize, due: Option<usize>, written: Vec<Place>, closed: Vec<Place>, forgotten: Vec<String>, /** The list is asked for. */ pub(crate) listing: bool, /** Files to be opened one after another. */ pub(crate) opening: Vec<String> }

impl Placer { pub(crate) fn waits(&self) -> bool { !self.opening.is_empty() } }

impl Editor {
    // Where the cursors are; the file shown comes last.
    fn here(&self) -> Vec<Place> {
        if !self.settings.places { return Vec::new(); }
        let shown = self.file();
        let run = self.keeper.writer.max(1);
        self.files().iter().filter(|file| !core::ptr::eq(*file, shown)).chain([shown]).filter(|file| lasts(&file.path)).map(|file| Place::of(file, run)).collect()
    }

    /// Shows files just opened where they were left, and writes down now and then where the cursors are.
    pub(crate) fn keep_places(&mut self, now: usize, own: &mut dyn Own, kept: &mut Kept) {
        if self.settings.places && self.files().iter().any(|file| !file.placed) { let list = load(own); kept.shown |= self.to_places(&list); }
        if core::mem::take(&mut self.placer.listing) { self.list_places(own); kept.shown = true; }
        if !self.placer.forgotten.is_empty() || !self.placer.closed.is_empty() { self.placer.due = Some(now); }
        else if now < self.placer.next { return; }
        self.placer.next = now + LOOK;
        if self.placer.due.is_none() && self.here() != self.placer.written { self.placer.due = Some(now + REST); }
        if self.placer.due.is_some_and(|due| now >= due) { self.write_places(own); }
    }

    fn to_places(&mut self, list: &[Place]) -> bool {
        let (mut moved, height) = (None, self.area().h);
        let shown = self.file().path.clone();
        for file in self.files_mut() {
            if core::mem::replace(&mut file.placed, true) || file.cursor != 0 || file.anchor.is_some() || file.buffer.modified() { continue; }
            let Some(place) = list.iter().find(|place| same(&place.path, &file.path)) else { continue };
            if place.bytes != file.hex.is_some() && file.show_bytes(place.bytes).is_err() { continue; }
            if place.bytes { file.go(place.byte.min(file.buffer.len())); continue; }
            let line = place.line.min(file.buffer.line_count() - 1);
            let start = file.buffer.line_start(line);
            file.go((start + place.byte).min(file.buffer.line_end(line)));
            file.settle();
            (file.top, file.row) = (line.saturating_sub(height / 2), 0);
            if line > 0 && file.path == shown { moved = Some(line); }
        }
        let Some(line) = moved else { return false };
        // What is said of the file itself comes first.
        if self.notice.is_none() { self.say(true, format!("Line {}, where it was left; Ctrl+Home: the start", line + 1)); }
        true
    }

    /// Written when the editor is left, and when a file is closed.
    pub(crate) fn write_places(&mut self, own: &mut dyn Own) {
        let (here, closed, at) = (self.here(), core::mem::take(&mut self.placer.closed), own.now());
        let forgotten = core::mem::take(&mut self.placer.forgotten);
        (self.placer.due, self.placer.written) = (None, here.clone());
        if here.is_empty() && closed.is_empty() && forgotten.is_empty() { return; }
        // Another editor may have written its own meanwhile.
        let (mut list, run) = (load(own), self.keeper.writer.max(1));
        for place in &mut list { if place.run == run { place.run = 0; } }
        list.retain(|place| !forgotten.iter().any(|path| same(path, &place.path)));
        for place in closed.into_iter().chain(here) { put(&mut list, Place { at, ..place }); }
        let mut text = String::new();
        for place in &list { text += &place.text(); }
        let _ = own.put(NAME, text.as_bytes());
    }

    // A file is closed: its place stays.
    pub(crate) fn place_of(&mut self, file: &Document) { if self.settings.places && lasts(&file.path) { self.placer.closed.push(Place::of(file, 0)); } }

    fn list_places(&mut self, own: &mut dyn Own) {
        let list = load(own);
        if list.is_empty() { return self.say(true, String::from("None yet: files are remembered once they were open here, but not those on ram:")); }
        self.dialog = Some(Dialog::Places(list, Default::default()));
    }

    /// The chosen one opened, or with `all` those that were open together last time; only from the program's directory.
    pub(crate) fn open_places(&mut self, list: &[Place], chosen: usize, all: bool) {
        let run = last_run(list);
        let wanted = list.iter().enumerate().filter(|(index, place)| if all { place.run == run } else { *index == chosen }).map(|(_, place)| &place.path);
        let (here, away): (Vec<&String>, Vec<&String>) = wanted.partition(|path| within(&self.root, path));
        self.placer.opening = here.into_iter().cloned().collect();
        if let Some(path) = away.first() { self.say(false, format!("{} is not in {}: `edit {}` opens it", path, if self.root.is_empty() { "the directory opened here" } else { &self.root }, path)); }
    }
    pub(crate) fn forget_place(&mut self, path: String) { self.placer.forgotten.push(path); }
    /// A file of the list is no longer there.
    pub fn missing(&mut self, path: String) { self.say(false, format!("{} is no longer on the disk", path)); self.forget_place(path); }

    /// The next file to be read and given to `open`, or named to `forget_place` if there is none; the last one is the one shown.
    pub fn opens(&mut self) -> Option<String> {
        while let Some(path) = self.placer.opening.pop() { if !self.shown(&path) { return Some(path); } }
        None
    }
}

/// The run of the editor that wrote last and had files open then.
pub fn last_run(list: &[Place]) -> u64 { list.iter().map(|place| place.run).find(|&run| run != 0).unwrap_or(u64::MAX) }
