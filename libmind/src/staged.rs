//! A file written whole or not at all, for `edit` and `calc`: into a staging file of its own beside it, flushed, then put in
//! its place. FAT has no atomic replace: if the rename fails after the old file is gone, what was written is in the staging
//! file, and the answer says so.
use alloc::format;
use alloc::string::String;
use crate::fs::{self, Dir, Error, File};

pub fn describe(error: Error) -> String {
    match error {
        Error::Denied | Error::ReadOnly => String::from("denied: only the file's directory may be changed, where you may"),
        Error::NoSpace => String::from("the disk is full"),
        Error::NotFound => String::from("no such directory"),
        Error::Name | Error::Invalid => String::from("invalid name"),
        other => format!("{:?}", other),
    }
}

/// `fill` writes the new file, which then becomes `path`.
pub fn write(path: &str, fill: impl FnOnce(&mut File) -> Result<(), Error>) -> Result<(), String> {
    // A staging file of its own: name.tmp, else name.tmp1, …, never one that exists (175-APP-0035).
    let mut staged = None;
    for n in 0..100 {
        let name = if n == 0 { format!("{}.tmp", path) } else { format!("{}.tmp{}", path, n) };
        match File::open_mode(&name, fs::MODE_WRITE | fs::MODE_CREATE | fs::MODE_NEW) {
            Ok(file) => { staged = Some((file, name)); break; }
            Err(Error::Exists) => continue,
            Err(error) => return Err(describe(error)),
        }
    }
    let Some((mut file, temporary)) = staged else { return Err(format!("{}.tmp to {}.tmp99 all exist", path, path)) };
    let written = fill(&mut file).and_then(|()| file.flush());
    drop(file);
    if let Err(error) = written { let _ = fs::remove(&temporary); return Err(describe(error)); }
    match fs::remove(path) {
        Ok(()) | Err(Error::NotFound) => {}
        Err(error) => { let _ = fs::remove(&temporary); return Err(describe(error)); }
    }
    fs::rename(&temporary, path).map_err(|error| format!("{} (it is in {})", describe(error), temporary))?;
    Dir::root(fs::split(path).0).and_then(|root| root.flush()).map_err(describe)
}
