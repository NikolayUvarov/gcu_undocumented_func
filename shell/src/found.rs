//! What the updater has found, as the shell last saw it (351-APP-0201): `data/update/found`, which the shell writes when
//! it changes and `wm` reads for its mark (both include this file). It says only that there is something to look at: what
//! is offered, fetched and installed is asked of the updater anew at each step (`consent.rs`).
use alloc::format;
use alloc::string::String;

/// The file, in the user's files, and its directory, made when it is first written.
pub const FILE: &str = "data/update/found";
pub const DIR: &str = "data/update";
/// The most bytes read of it.
pub const BYTES: usize = 256;

/// The version offered above the running one and the one staged in the other slot (0: none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found { pub offered: u64, pub staged: u64 }

impl Found {
    /// By the updater's word: the channel's version counts once it was read from the source and holds, above the running
    /// one; the staged one above the running one. Without a slot there is nothing to install into.
    pub fn new(slot: u8, running: u64, version: u64, current: bool, staged: u64) -> Found {
        if slot == 0 { return Found::default(); }
        Found { offered: if current && version > running { version } else { 0 }, staged: if staged > running { staged } else { 0 } }
    }
    pub fn any(&self) -> bool { self.offered != 0 || self.staged != 0 }
    /// The version staged is the newest there is to install.
    pub fn ready(&self) -> bool { self.staged != 0 && self.staged >= self.offered }
}

/// The file read; None when it is not of its format.
pub fn read(text: &str) -> Option<Found> {
    let mut found = Found::default();
    for line in text.lines().map(|line| line.split('#').next().unwrap_or("").trim()).filter(|line| !line.is_empty()) {
        let (name, version) = line.split_once(' ')?;
        let version = version.trim().parse().ok()?;
        match name { "offered" => found.offered = version, "staged" => found.staged = version, _ => return None }
    }
    Some(found)
}

/// The file's text, which `read` gives back.
pub fn text(found: &Found) -> String {
    format!("# What the updater has found, as the shell last saw it: update install shows it and asks\noffered {}\nstaged {}\n", found.offered, found.staged)
}

/// The shell's line above its prompt; None when there is nothing.
pub fn notice(found: &Found) -> Option<String> {
    if found.ready() { return Some(format!("UPDATE: VERSION {} IS DOWNLOADED AND NOT INSTALLED (update install ASKS FIRST)", found.staged)); }
    found.any().then(|| format!("UPDATE: VERSION {} CAN BE DOWNLOADED (update install SHOWS IT AND ASKS FIRST)", found.offered))
}

/// `wm`'s mark in its top bar; None when there is nothing.
pub fn mark(found: &Found) -> Option<&'static str> { found.any().then_some(" UPDATE ") }

/// What `wm` says when its mark cannot open the shell's window.
pub fn said(found: &Found) -> String {
    let (version, how) = if found.ready() { (found.staged, "is downloaded") } else { (found.offered, "can be downloaded") };
    format!("Version {version} {how}: update install in the shell's window")
}
