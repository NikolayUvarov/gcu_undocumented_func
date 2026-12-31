//! The editor's large files on the system's disks, and what it shows while it reads and writes them (257-APP-0309): for `edit`
//! and for the editor in `fm`.
use crate::kept::Kept;
use crate::origin::Origin;
use alloc::string::String;
use mind::fs::{self, File};
use mind::input::{Input, KeyOrPointer};
use mind::keys::Key;
use mind::time::uptime_ms;
use mind::tui::{Terminal, CLASSIC};

/// For how many milliseconds a file is taken to be the one that was opened before that is looked at again.
const TRUSTED: usize = 500;
/// The milliseconds between two looks of the last row.
const SHOWN: usize = 100;

/// A file that is read while it is edited. The handle alone does not say that the file is gone: once another program replaced
/// it, its place on the disk may hold anything, so the name is asked for its size and time.
pub struct Lying { file: Option<File>, path: String, size: usize, modified: u32, looked: usize }

impl Lying {
    pub fn open(path: &str) -> fs::Result<Self> {
        let (file, now) = (File::open(path)?, fs::metadata(path)?);
        Ok(Self { size: file.size(), file: Some(file), path: String::from(path), modified: now.modified, looked: uptime_ms() })
    }
}
impl Origin for Lying {
    fn size(&self) -> u64 { self.size as u64 }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize {
        if (self.file.is_none() || uptime_ms() - self.looked >= TRUSTED) && !self.same() { return 0; }
        if self.file.is_none() { self.file = File::open(&self.path).ok(); }
        self.file.as_ref().map_or(0, |file| file.read_at(offset as usize, out).unwrap_or(0))
    }
    fn same(&mut self) -> bool {
        self.looked = uptime_ms();
        fs::metadata(&self.path).is_ok_and(|now| now.size as usize == self.size && now.modified == self.modified)
    }
    // The file service closes the handles of a file that is removed, and gives their numbers to files opened later: closed
    // here too, such a handle would take one of those with it.
    fn rest(&mut self) { if let Some(file) = self.file.take() { if !self.same() { core::mem::forget(file); } } }
}
impl Drop for Lying { fn drop(&mut self) { self.rest(); } }

/// How far long work is, on the last row of the screen.
#[derive(Default)]
pub struct Progress { since: Option<usize> }
impl Progress {
    pub fn show(&mut self, term: &mut Terminal, text: &str) {
        let now = uptime_ms();
        if self.since.is_some_and(|since| now - since < SHOWN) { return; }
        self.since = Some(now);
        let mut grid = term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        grid.text_padded(0, rows - 1, text, cols, CLASSIC.status);
        term.set_cursor(None);
        term.present();
    }
}

/// What came from outside: a key or the mouse, or the window was closed (000-APP-0323).
pub enum Came { Input(KeyOrPointer), Close }

/// Waits for one of them while what was typed is kept: `None` once there is something else to draw, a modifier went down or
/// up, or the window is to have another size.
pub fn waited(shown: u8, mut keep: impl FnMut() -> Kept) -> Option<Came> {
    loop {
        // The keys come first.
        match mind::input::read_input() {
            Some(Input::Key(event)) => match Key::from_event(event.to_word()) { Some(key) => return Some(Came::Input(KeyOrPointer::Key(key))), None => continue },
            Some(Input::Pointer(pointer)) => return Some(Came::Input(KeyOrPointer::Pointer(pointer))),
            None => {}
        }
        if mind::windowed::closing() { return Some(Came::Close); }
        if mind::input::modifiers() != shown || mind::windowed::resize_pending() { return None; }
        let kept = keep();
        if kept.shown { return None; }
        match kept.again { Some(0) => {} again => { mind::time::sleep(again.map_or(1000, |ms| ms.min(1000))); } }
    }
}
