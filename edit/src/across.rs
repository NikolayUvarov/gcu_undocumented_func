//! A search across the files of a directory (257-APP-0287), a step at a time, so that keys are answered between them.
use crate::buffer::LIMIT;
use crate::chooser::{join, same, Entry};
use crate::document::Document;
use crate::find::Query;
use crate::pattern::matches;
use crate::regex::{Error, Regex, Search};
use crate::tui::viewer::Source;
use crate::tui::widgets::ListState;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The most lines found; the search ends there.
pub const PLACES: usize = 5000;
/// Directories deeper in one another than this are not entered.
const DEPTH: usize = 32;
/// What one step reads.
const PART: usize = 256 << 10;
/// The characters of a found line that are kept, and those of them before what was found.
const SHOWN: usize = 200;
const BEFORE: usize = 40;

/// Where the search reads: the program gives its files and directories.
pub trait Files {
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, String>;
    fn open(&mut self, path: &str) -> Result<Box<dyn Source>, String>;
}

/// A line that has what was searched for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place { /** Its file, in `paths`. */ pub file: usize, pub line: usize, /** The line, or the part of it around what was found. */ pub text: String, /** The characters of `text` that were found. */ pub found: (usize, usize) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Running, Done, Stopped, /** `PLACES` were found. */ Full }

struct Reading { path: String, source: Box<dyn Source>, text: Vec<u8>, len: usize }

pub struct Across {
    pub query: Query,
    pub regex: Regex,
    pub masks: String,
    pub root: String,
    pub state: State,
    pub paths: Vec<String>,
    pub places: Vec<Place>,
    /// Files searched, those the editor would not open for their size, those that are not text, and what could not be read.
    pub searched: usize,
    pub large: usize,
    pub binary: usize,
    pub unread: usize,
    /// Why the first of the unread was not read.
    pub why: Option<String>,
    /// The place chosen in the list of them.
    pub list: ListState,
    // What is still to be done, the next one last.
    dirs: Vec<(String, usize)>,
    files: Vec<String>,
    reading: Option<Reading>,
}

impl Across {
    /// Searches the files under `root` whose names match one of `masks`; every file without a mask.
    pub fn new(query: Query, masks: &str, root: &str) -> Result<Self, Error> {
        Ok(Self { regex: query.compile()?, query, masks: String::from(masks), root: String::from(root), state: State::Running, paths: Vec::new(), places: Vec::new(), searched: 0, large: 0, binary: 0, unread: 0, why: None, list: ListState::default(),
                  dirs: vec![(String::from(root), 0)], files: Vec::new(), reading: None })
    }

    /// The file or directory looked at now.
    pub fn at(&self) -> &str { self.reading.as_ref().map(|reading| &reading.path).or(self.files.last()).or(self.dirs.last().map(|(dir, _)| dir)).map_or("", |path| path) }

    /// What was looked at and found, in a line.
    pub fn told(&self) -> String {
        let count = |n: usize, one: &str| format!("{} {}{}", n, one, if n == 1 { "" } else { "s" });
        let mut told = format!("{} in {} of {}", count(self.places.len(), "line"), self.paths.len(), count(self.searched, "file"));
        match self.state { State::Running => {} State::Done => {} State::Stopped => told += "; stopped", State::Full => told += "; more were not looked for" }
        for (n, what) in [(self.large, "too large"), (self.binary, "not text"), (self.unread, "not read")] { if n > 0 { told += &format!("; {} {}", n, what); } }
        if let Some(why) = &self.why { told += &format!(" ({})", why); }
        told
    }

    fn failed(&mut self, path: &str, why: String) { self.unread += 1; self.why.get_or_insert_with(|| if why.starts_with(path) { why } else { format!("{}: {}", path, why) }); }

    /// Lists a directory, or reads or searches a part of a file. The texts in `open` are searched as they are in the editor.
    pub fn step(&mut self, disk: &mut dyn Files, open: &[Document], stop: &mut dyn FnMut() -> bool) {
        if self.state != State::Running { return; }
        if let Some(reading) = &mut self.reading {
            let end = reading.text.len().min(reading.len + PART);
            let got = if reading.len < end { reading.source.read(reading.len as u64, &mut reading.text[reading.len..end]) } else { 0 };
            // What is not text shows it at its start.
            if reading.len < 4096 && reading.text[..reading.len + got].iter().take(4096).any(|&byte| byte == 0) { (self.reading, self.binary) = (None, self.binary + 1); return; }
            reading.len += got;
            if got > 0 && reading.len < reading.text.len() { return; }
            let Some(mut reading) = self.reading.take() else { return };
            if reading.len < reading.text.len() { self.failed(&reading.path, String::from("not read to its end")); }
            reading.text.truncate(reading.len);
            return self.scan(reading.path, &reading.text, stop);
        }
        if let Some(path) = self.files.pop() {
            if let Some(file) = open.iter().find(|file| !file.path.is_empty() && same(&file.path, &path)) {
                return match file.buffer.copied() { Some(text) => self.scan(path, &text, stop), None => self.failed(&path, String::from("no memory")) };
            }
            return match disk.open(&path) {
                Ok(source) if source.size() > LIMIT as u64 => self.large += 1,
                Ok(source) => {
                    let (size, mut text) = (source.size() as usize, Vec::new());
                    if text.try_reserve_exact(size).is_err() { return self.failed(&path, String::from("no memory")); }
                    text.resize(size, 0);
                    self.reading = Some(Reading { path, source, text, len: 0 });
                }
                Err(why) => self.failed(&path, why),
            };
        }
        let Some((dir, depth)) = self.dirs.pop() else { self.state = State::Done; return };
        let mut entries = match disk.list(&dir) { Ok(entries) => entries, Err(why) => return self.failed(&dir, why) };
        entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
        // The last one put on a list is the first taken: a directory's files come before the directories in it.
        for entry in entries.into_iter().rev().filter(|entry| entry.name != "." && entry.name != "..") {
            if entry.dir { if depth < DEPTH { self.dirs.push((join(&dir, &entry.name), depth + 1)); } else { self.failed(&join(&dir, &entry.name), String::from("too deep")); } }
            else if self.masks.trim().is_empty() || matches(&self.masks, &entry.name) { self.files.push(join(&dir, &entry.name)); }
        }
    }

    // The lines of a text that have a match.
    fn scan(&mut self, path: String, text: &[u8], stop: &mut dyn FnMut() -> bool) {
        self.searched += 1;
        let mut search = Search::new(&self.regex);
        // `start` is where line `line` begins.
        let (mut line, mut start, mut from, mut any) = (0, 0, 0, false);
        while from <= text.len() {
            let (at, to) = match search.find(text, from, stop) { Ok(Some(found)) => found, Ok(None) => return, Err(_) => { self.state = State::Stopped; return; } };
            while let Some(len) = text[start..at].iter().position(|&byte| byte == b'\n') { line += 1; start += len + 1; }
            // After the last line's end there is no line.
            if start == text.len() { return; }
            let end = text[at..].iter().position(|&byte| byte == b'\n').map_or(text.len(), |len| at + len);
            if self.places.len() == PLACES { self.state = State::Full; return; }
            if !any { self.paths.push(path.clone()); any = true; }
            let (shown, found) = shown(&text[start..end], at - start, to.min(end) - start);
            self.places.push(Place { file: self.paths.len() - 1, line, text: shown, found });
            // On from the next line, or from where a match of several lines ends.
            from = (end + 1).max(to);
        }
    }
}

// A line as the list shows it: without what it is indented by, a long one from shortly before what was found.
fn shown(line: &[u8], from: usize, to: usize) -> (String, (usize, usize)) {
    let characters = |bytes: &[u8]| -> Vec<char> { String::from_utf8_lossy(bytes).chars().filter(|&c| c != '\r').map(|c| if c.is_control() { ' ' } else { c }).collect() };
    let indent = line[..from].iter().take_while(|byte| byte.is_ascii_whitespace()).count();
    let (before, found) = (characters(&line[indent..from]), characters(&line[from..to]));
    let cut = if before.len() > 2 * BEFORE { before.len() - BEFORE } else { 0 };
    let mut text = String::new();
    if cut > 0 { text.push('…'); }
    let start = before.len() - cut + (cut > 0) as usize;
    // Only so much of the rest as is shown is decoded.
    let rest = &line[to..line.len().min(to + 4 * SHOWN)];
    text.extend(before[cut..].iter().chain(&found).chain(&characters(rest)).take(SHOWN));
    let end = (start + found.len()).min(text.chars().count());
    (text, (start.min(end), end))
}
