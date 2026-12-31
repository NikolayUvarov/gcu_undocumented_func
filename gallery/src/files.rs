//! The files gallery reads and changes (267-APP-0281): the pictures and videos there are, their bytes, the trash beside them, and the
//! one directory it may write in.
use crate::album::File;
use crate::{names, shelf};
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};
use mind::apart::Bytes;
use mind::abi::{CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_STOREFS, SLOT_VFS};
use mind::fs::{self, Dir};
use mind::ipc::Endpoint;

/// Where they are when no directory is named: what `camera` takes, and what `screenshot` and `record` write.
pub const PLACES: [&str; 3] = ["data/photos", "data/videos", "data/media"];
/// The directory all are in.
const PARENT: &str = "data";
/// The most pictures listed, and how deep directories are looked into.
const MOST: usize = 20_000;
pub const DEPTH: usize = 8;
/// The largest file read: it is held whole.
const LARGEST: usize = 48 << 20;

/// Every wider client of the files is given up for one of the directory `base` alone (MC-3.1). Where the user's client is
/// not lent or does not reach, the program reads as any other does and changes nothing. Returns whether it may write.
pub fn confine(base: &str) -> bool {
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT { return false; }
    fs::use_endpoint(Endpoint(SLOT_FILE));
    let Ok(dir) = Dir::open(base) else { fs::use_endpoint(Endpoint(SLOT_VFS)); return false };
    for slot in [SLOT_VFS, SLOT_STOREFS] { let _ = mind::ipc::drop_cap(slot); }
    let made = dir.scope(true, SLOT_VFS);
    drop(dir);
    let _ = mind::ipc::drop_cap(SLOT_FILE);
    if let Err(error) = made { mind::println!("[GALLERY] NO CLIENT OF {}: {:?}", base, error); return false; }
    fs::use_scope(Endpoint(SLOT_VFS), base);
    true
}

/// What the program is confined to when it is started with no directory.
pub fn parent() -> &'static str { PARENT }

/// The pictures found and those in the trash.
#[derive(Default)]
pub struct Found { pub pictures: Vec<File>, pub trash: Vec<File>, pub more: bool }

/// Looks for pictures in `dir` and the directories in it, `depth` of them above it, and in their trashes.
pub fn look(dir: &str, depth: usize, found: &mut Found) {
    let mut inside = Vec::new();
    let _ = fs::list(dir, |entry| {
        let name = entry.name_str();
        if name.starts_with('.') || entry.flags & (fs::ENTRY_HIDDEN | fs::ENTRY_SYSTEM) != 0 { return; }
        if entry.is_dir { inside.push(String::from(name)); return; }
        if names::split(name).is_none() { return; }
        if found.pictures.len() >= MOST { found.more = true; return; }
        found.pictures.push(File { path: names::join(dir, name), size: entry.size, modified: entry.modified });
    });
    for name in inside {
        let path = names::join(dir, &name);
        if name == shelf::TRASH { trash(&path, &mut found.trash); } else if depth < DEPTH { look(&path, depth + 1, found); }
    }
}

// What a trash holds; a picture whose days in it are over is removed.
fn trash(dir: &str, found: &mut Vec<File>) {
    let mut over = Vec::new();
    let _ = fs::list(dir, |entry| {
        let name = entry.name_str();
        if entry.is_dir || shelf::whence(name).is_none() || found.len() >= MOST { return; }
        if days(name) == Some(0) { over.push(names::join(dir, name)); return; }
        found.push(File { path: names::join(dir, name), size: entry.size, modified: entry.modified });
    });
    for path in over {
        match remove(&path) { Ok(()) => mind::println!("[GALLERY] {}: {} DAYS IN THE TRASH, REMOVED", path, shelf::DAYS), Err(why) => mind::println!("[GALLERY] {}: {}", path, why) }
    }
}

/// The days a picture of the trash still stays there, by its name in it.
pub fn days(name: &str) -> Option<u32> {
    let ((year, month, day), _) = shelf::whence(name)?;
    shelf::stays(mind::rtc::days_from_civil(year, month, day), mind::rtc::local_now().map(|(days, _)| days))
}

fn failed(error: fs::Error) -> String { match error { fs::Error::NotFound => String::from("no such file"), fs::Error::Denied | fs::Error::ReadOnly => String::from("this place is only read"), error => format!("{:?}", error) } }

/// A file to be read a piece at a time.
/// So much of a file is read before the keys are looked at again.
const PIECE: usize = 64 << 10;

pub fn open(path: &str) -> Result<fs::File, String> { fs::File::open(path).map_err(failed) }

/// A picture's file, and room for the whole of it, as a worker can be lent it.
pub fn whole(path: &str) -> Result<(fs::File, Bytes), String> {
    let file = open(path)?;
    if file.size() > LARGEST { return Err(format!("larger than {} MB", LARGEST >> 20)); }
    let bytes = Bytes::new(file.size()).ok_or("not enough memory for the file")?;
    Ok((file, bytes))
}

/// The next piece of a file comes after the `got` bytes of it that are there; how many are there now.
pub fn piece(file: &fs::File, bytes: &mut Bytes, got: usize) -> Result<usize, String> {
    let room = &mut bytes.as_mut_slice()[got..];
    let most = room.len().min(PIECE);
    if file.read_at(got, &mut room[..most]).map_err(failed)? < most { return Err(String::from("ends before its size")); }
    Ok(got + most)
}

fn there(path: &str) -> bool { fs::File::open(path).is_ok() }

// The file beside a picture in which `camera` says where it comes from; another program's file of that name is not one.
fn told(path: &str) -> Option<String> {
    let beside = format!("{}.json", path.rsplit_once('.')?.0);
    let mut begins = [0; 10];
    let got = fs::File::open(&beside).ok()?.read_at(0, &mut begins).ok()?;
    [&b"{\"photo\":\""[..], b"{\"video\":\""].contains(&&begins[..got]).then_some(beside)
}

// A picture went from `path` to `to`: what is told of it goes with it.
fn along(path: &str, to: &str) {
    if let (Some(told), Some((stem, _))) = (told(path), to.rsplit_once('.')) {
        if let Err(error) = fs::rename(&told, &format!("{}.json", stem)) { mind::println!("[GALLERY] {}: {:?}", told, error); }
    }
}

// Puts a picture into the directory `dir`, which is made if it is not there, under `name` or another like it if that is taken;
// returns its path. What is not needed is not looked for: with many pictures each question to the files is felt.
fn put(path: &str, dir: &str, name: &str) -> Result<String, String> {
    let to = names::join(dir, name);
    let root = dir.is_empty() || dir.ends_with(':');
    let done = match fs::rename(path, &to) { Err(fs::Error::NotFound) if !root && there(path) => fs::mkdir(dir).and_then(|()| fs::rename(path, &to)), done => done };
    let to = match done {
        Err(fs::Error::Exists) => { let to = names::join(dir, &shelf::free(name, |name| there(&names::join(dir, name)))); fs::rename(path, &to).map_err(failed)?; to }
        done => { done.map_err(failed)?; to }
    };
    along(path, &to);
    Ok(to)
}

/// Puts a picture into the trash beside it; returns its path there.
pub fn throw(path: &str) -> Result<String, String> {
    let (dir, name) = names::part(path);
    put(path, &names::join(dir, shelf::TRASH), &shelf::thrown(mind::rtc::local_date_time().map(|(date, _)| date), name))
}

/// Puts a picture of the trash back where it was, under another name if its own is taken; returns its path.
pub fn restore(path: &str) -> Result<String, String> {
    let (trash, name) = names::part(path);
    put(path, names::part(trash).0, shelf::whence(name).ok_or("not from this trash")?.1)
}

/// Puts a picture into the folder `dir`; returns its path.
pub fn shelve(path: &str, dir: &str) -> Result<String, String> { let (was, name) = names::part(path); if was == dir { Ok(String::from(path)) } else { put(path, dir, name) } }

/// Gives a picture the name typed; returns its path.
pub fn rename(path: &str, typed: &str) -> Result<String, String> {
    let (dir, name) = names::part(path);
    let new = shelf::title(typed, names::split(name).map_or("", |(_, kind)| kind))?;
    let to = names::join(dir, &new);
    if new == name { return Ok(to); }
    // On a disk whose names differ by case alone the file itself answers to the new name.
    if !new.eq_ignore_ascii_case(name) && there(&to) { return Err(format!("{} is there already", new)); }
    fs::rename(path, &to).map_err(failed)?;
    along(path, &to);
    Ok(to)
}

/// Removes a picture for good, and what is told of it.
pub fn remove(path: &str) -> Result<(), String> {
    let told = told(path);
    fs::remove(path).map_err(failed)?;
    if let Some(told) = told { let _ = fs::remove(&told); }
    Ok(())
}

/// When and how large a file is now.
pub fn one(path: &str) -> Result<File, String> {
    let there = fs::metadata(path).map_err(failed)?;
    Ok(File { path: String::from(path), size: there.size, modified: there.modified })
}

/// A file of the program's own directory, whole when it is no longer than `most`.
pub fn kept(name: &str, most: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0u8; most];
    let got = fs::own::read(name, &mut bytes).ok()?;
    bytes.truncate(got);
    Some(bytes)
}
