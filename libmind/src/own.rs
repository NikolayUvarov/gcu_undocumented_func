//! A program's own directory (`system/own/<name>/`, `REQUEST_OWN`) as `mind::unsaved` uses it, for `edit`, `fm`, `write` and `calc`.
use crate::abi::SLOT_OWN;
use crate::fs::{self, Error};
use crate::idl::vfs;
use crate::ipc::Endpoint;
use crate::staged::describe;
use crate::unsaved::{Own, Stamp};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How a file is on the disk (257-APP-0312); none if the system does not say.
pub fn stamp(path: &str) -> Option<Stamp> { match fs::metadata(path) { Ok(file) => Some(Some((file.size, file.modified))), Err(Error::NotFound) => Some(None), Err(_) => None } }

/// The program's own directory, where what is typed and not saved is kept (257-APP-0311).
pub struct Directory { root: Option<u32>, file: Option<u32> }

const OWN: Endpoint = Endpoint(SLOT_OWN);

fn said<T>(result: crate::Result<Result<T, vfs::Error>>) -> Result<T, String> { result.map_err(Error::from).and_then(|result| result.map_err(Error::from)).map_err(describe) }

impl Directory {
    /// None when the program was given no directory: nothing is kept then.
    pub fn open() -> Option<Self> { fs::own::given().then_some(Self { root: None, file: None }) }
    /// A number that no other run of the program has: the time and the milliseconds since the start of the system.
    pub fn writer() -> u64 { (crate::rtc::unix_time().unwrap_or(0) << 32) ^ crate::time::monotonic_ns() }
    fn root(&mut self) -> Result<u32, String> {
        if let Some(root) = self.root { return Ok(root); }
        let root = said(vfs::root(OWN, ""))?;
        self.root = Some(root);
        Ok(root)
    }
}

impl Own for Directory {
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
        let Some(((year, month, day), seconds)) = crate::rtc::local_date_time() else { return 0 };
        (year.saturating_sub(1980) << 9 | month << 5 | day) << 16 | (seconds / 3600) << 11 | (seconds / 60 % 60) << 5 | seconds % 60 / 2
    }
}
