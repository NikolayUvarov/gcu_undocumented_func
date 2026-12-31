//! The pictures marked in the grid (267-APP-0395), by their paths, and the folders they are put into. No system calls: tested on
//! the host by tests/gallery_host.rs.
use crate::album::File;
use crate::{names, shelf};
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Default)]
pub struct Marks { paths: BTreeSet<String> }

impl Marks {
    pub fn count(&self) -> usize { self.paths.len() }
    pub fn has(&self, path: &str) -> bool { self.paths.contains(path) }
    pub fn clear(&mut self) { self.paths.clear(); }
    /// Marks a picture, or takes its mark away.
    pub fn turn(&mut self, path: &str) { if !self.paths.remove(path) { self.paths.insert(String::from(path)); } }
    /// All are marked, or none when all were.
    pub fn all(&mut self, files: &[File]) { if files.iter().all(|file| self.has(&file.path)) { self.clear(); } else { self.paths = files.iter().map(|file| file.path.clone()).collect(); } }
    /// Those that are still there.
    pub fn keep(&mut self, files: &[File]) { if self.count() > 0 { let there: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect(); self.paths.retain(|path| there.contains(path.as_str())); } }
    /// The marked ones, in the order of the list.
    pub fn of(&self, files: &[File]) -> Vec<String> { files.iter().filter(|file| self.has(&file.path)).map(|file| file.path.clone()).collect() }
    pub fn size(&self, files: &[File]) -> u64 { files.iter().filter(|file| self.has(&file.path)).map(|file| u64::from(file.size)).sum() }
}

/// The one to choose when those of `gone` leave the list: the chosen one if it stays, else the next that does, or the last.
pub fn after<'a>(files: &'a [File], chosen: usize, gone: impl Fn(&str) -> bool) -> Option<&'a str> {
    let stays = |file: &&'a File| !gone(&file.path);
    files.get(chosen..)?.iter().find(stays).or_else(|| files[..chosen].iter().rev().find(stays)).map(|file| file.path.as_str())
}

/// The one of the places looked in that a picture is in: the innermost of them.
pub fn place<'a>(dirs: &'a [String], path: &str) -> &'a str {
    let inside = |dir: &str| path.strip_prefix(dir).is_some_and(|rest| dir.is_empty() || dir.ends_with([':', '/']) || rest.starts_with('/'));
    dirs.iter().map(String::as_str).filter(|dir| inside(dir)).max_by_key(|dir| dir.len()).unwrap_or("")
}

/// The folder of a place for the name typed, or the place itself for none; or why there can be none of that name.
pub fn folder(place: &str, typed: &str) -> Result<String, &'static str> {
    if typed.trim().is_empty() { return Ok(String::from(place)); }
    let name = shelf::title(typed, "")?;
    if name.eq_ignore_ascii_case(shelf::TRASH) { return Err("that is the trash; D puts a picture there"); }
    Ok(names::join(place, &name))
}

/// The names of the folders in the places that pictures are in, without those further in.
pub fn folders<'a>(dirs: &[String], files: &'a [File]) -> BTreeSet<&'a str> {
    files.iter().filter_map(|file| {
        let rest = file.path[place(dirs, &file.path).len()..].trim_start_matches('/');
        rest.split_once('/').map(|(folder, _)| folder)
    }).collect()
}
