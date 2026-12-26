//! The editor's large files on the system's disks, and what it shows while it reads and writes them (257-APP-0309): for `edit`
//! and for the editor in `fm`.
use crate::kept::{Kept as Keeps, Own};
use crate::origin::Origin;
use crate::watch::Stamp;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::SLOT_OWN;
use mind::fs::{self, Error, File};
use mind::idl::vfs;
use mind::input::{Input, KeyOrPointer};
use mind::ipc::Endpoint;
use mind::keys::Key;
use mind::staged::describe;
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

/// How a file is on the disk (257-APP-0312); none if the system does not say.
pub fn stamp(path: &str) -> Option<Stamp> { match fs::metadata(path) { Ok(file) => Some(Some((file.size, file.modified))), Err(Error::NotFound) => Some(None), Err(_) => None } }

/// The program's own directory (`system/own/<name>/`, `REQUEST_OWN`), where what is typed and not saved is kept (257-APP-0311).
pub struct Kept { root: Option<u32>, file: Option<u32> }

const OWN: Endpoint = Endpoint(SLOT_OWN);

fn said<T>(result: mind::Result<Result<T, vfs::Error>>) -> Result<T, String> { result.map_err(Error::from).and_then(|result| result.map_err(Error::from)).map_err(describe) }

impl Kept {
    /// None when the program was given no directory: nothing is kept then.
    pub fn open() -> Option<Self> { fs::own::given().then_some(Self { root: None, file: None }) }
    /// A number that no other run of the program has: the time and the milliseconds since the start of the system.
    pub fn writer() -> u64 { (mind::rtc::unix_time().unwrap_or(0) << 32) ^ mind::time::monotonic_ns() }
    fn root(&mut self) -> Result<u32, String> {
        if let Some(root) = self.root { return Ok(root); }
        let root = said(vfs::root(OWN, ""))?;
        self.root = Some(root);
        Ok(root)
    }
}

impl Own for Kept {
    fn names(&mut self) -> Vec<(String, bool)> {
        let (mut names, now) = (Vec::new(), self.now());
        // Not written to on this day or for ten minutes of it; a time that is not known says nothing.
        let old = |modified: u32| now != 0 && (modified >> 16 != now >> 16 || (modified & 0xFFFF) + (10 << 5) < now & 0xFFFF);
        let _ = fs::own::list(|entry| if !entry.is_dir { if let Ok(name) = core::str::from_utf8(entry.name) { names.push((String::from(name), old(entry.modified))); } });
        names
    }
    fn read(&mut self, name: &str, at: usize, out: &mut [u8]) -> usize {
        let Ok(root) = self.root() else { return 0 };
        let Ok(file) = said(vfs::open(OWN, root, name, 0)) else { return 0 };
        let mut done = 0;
        while done < out.len() {
            let wanted = (out.len() - done).min(fs::CHUNK);
            match said(vfs::read(OWN, file, (at + done) as u32, wanted as u32, &mut out[done..done + wanted])) { Ok(got) if got > 0 => done += got, _ => break }
        }
        let _ = vfs::close(OWN, file);
        done
    }
    fn create(&mut self, name: &str) -> Result<(), String> {
        let root = self.root()?;
        self.file = Some(said(vfs::open(OWN, root, name, fs::MODE_WRITE | fs::MODE_CREATE | fs::MODE_NEW))?);
        Ok(())
    }
    fn write(&mut self, at: usize, part: &[u8]) -> Result<(), String> {
        let file = self.file.ok_or_else(|| describe(Error::NotFound))?;
        let mut done = 0;
        while done < part.len() {
            let end = part.len().min(done + fs::CHUNK);
            match said(vfs::write(OWN, file, (at + done) as u32, &part[done..end]))? { 0 => return Err(describe(Error::NoSpace)), wrote => done += wrote as usize }
        }
        Ok(())
    }
    fn finish(&mut self) -> Result<(), String> {
        let Some(file) = self.file.take() else { return Ok(()) };
        let done = said(vfs::flush(OWN, file));
        let _ = vfs::close(OWN, file);
        done
    }
    fn remove(&mut self, name: &str) { if let Ok(root) = self.root() { let _ = vfs::remove(OWN, root, name); } }
    fn put(&mut self, name: &str, text: &[u8]) -> Result<(), String> {
        let (root, new) = (self.root()?, format!("{}.new", name));
        if let Err(why) = fs::own::write(&new, text) { let _ = vfs::remove(OWN, root, &new); return Err(describe(why)); }
        let _ = vfs::remove(OWN, root, name);
        let _ = vfs::rename(OWN, root, &new, root, name);
        let _ = vfs::flush(OWN, root);
        Ok(())
    }
    fn stamp(&mut self, path: &str) -> Option<Stamp> { stamp(path) }
    fn now(&mut self) -> u32 {
        let Some(((year, month, day), seconds)) = mind::rtc::local_date_time() else { return 0 };
        (year.saturating_sub(1980) << 9 | month << 5 | day) << 16 | (seconds / 3600) << 11 | (seconds / 60 % 60) << 5 | seconds % 60 / 2
    }
}

/// What came from outside: a key or the mouse, or the window was closed (000-APP-0323).
pub enum Came { Input(KeyOrPointer), Close }

/// Waits for one of them while what was typed is kept: `None` once there is something else to draw, a modifier went down or
/// up, or the window is to have another size.
pub fn waited(shown: u8, mut keep: impl FnMut() -> Keeps) -> Option<Came> {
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
