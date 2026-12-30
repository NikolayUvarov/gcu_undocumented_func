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
pub fn write(path: &str, fill: impl FnOnce(&mut File) -> Result<(), Error>) -> Result<(), String> { replace(path, |file| fill(file).map_err(describe)).map_err(|(why, _)| why) }

/// The same for what is read from the old file while it is written: an error also names the file that has the new text, if
/// the old one is gone (257-APP-0309).
pub fn replace(path: &str, fill: impl FnOnce(&mut File) -> Result<(), String>) -> Result<(), (String, Option<String>)> {
    // A staging file of its own: name.tmp, else name.tmp1, …, never one that exists (175-APP-0035).
    let mut staged = None;
    for n in 0..100 {
        let name = if n == 0 { format!("{}.tmp", path) } else { format!("{}.tmp{}", path, n) };
        match File::open_mode(&name, fs::MODE_WRITE | fs::MODE_CREATE | fs::MODE_NEW) {
            Ok(file) => { staged = Some((file, name)); break; }
            Err(Error::Exists) => continue,
            Err(error) => return Err((describe(error), None)),
        }
    }
    let Some((mut file, temporary)) = staged else { return Err((format!("{}.tmp to {}.tmp99 all exist", path, path), None)) };
    let written = fill(&mut file).and_then(|()| file.flush().map_err(describe));
    drop(file);
    if let Err(why) = written { let _ = fs::remove(&temporary); return Err((why, None)); }
    match fs::remove(path) {
        Ok(()) | Err(Error::NotFound) => {}
        Err(error) => { let _ = fs::remove(&temporary); return Err((describe(error), None)); }
    }
    if let Err(error) = fs::rename(&temporary, path) { return Err((format!("{} (it is in {})", describe(error), temporary), Some(temporary))); }
    Dir::root(fs::split(path).0).and_then(|root| root.flush()).map_err(|error| (describe(error), Some(String::from(path))))
}
