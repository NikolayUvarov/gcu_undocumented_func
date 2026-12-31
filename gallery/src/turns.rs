//! The turns a user gave pictures and videos by hand (267-APP-0396), kept in the program's own directory, so that the files stay as
//! they are: a line for each, the one turned last at the end. No system calls: tested on the host by tests/gallery_host.rs.
use crate::album::File;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The file they are in, and how it begins.
pub const NAME: &str = "turns";
const MARK: &str = "MIND GALLERY TURNS 1";
/// The most kept, and the most bytes of them; past either those turned first go.
pub const MOST: usize = 4000;
pub const LARGEST: usize = 512 << 10;

/// A file turned by so many quarters, clockwise, from how it says that it lies. One written again since is another picture.
struct Turned { quarters: u8, size: u32, modified: u32, path: String }

#[derive(Default)]
pub struct Turns { list: Vec<Turned>, changed: bool }

impl Turns {
    /// Those of a file; a line that says nothing is passed over.
    pub fn read(data: &[u8]) -> Self {
        let text = core::str::from_utf8(data).unwrap_or("");
        let Some(lines) = text.strip_prefix(MARK).and_then(|rest| rest.strip_prefix('\n')) else { return Self::default() };
        let line = |line: &str| {
            let mut words = line.splitn(4, ' ');
            let quarters = words.next()?.parse().ok().filter(|quarters| (1..4).contains(quarters))?;
            let (size, modified) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
            Some(Turned { quarters, size, modified, path: words.next().filter(|path| !path.is_empty())?.into() })
        };
        Self { list: lines.lines().filter_map(line).collect(), changed: false }
    }

    /// What is to be kept of them, if it is another than before.
    pub fn write(&mut self) -> Option<Vec<u8>> {
        if !core::mem::take(&mut self.changed) { return None; }
        let lines: Vec<String> = self.list.iter().map(|one| format!("{} {} {} {}\n", one.quarters, one.size, one.modified, one.path)).collect();
        let mut room = LARGEST - MARK.len() - 1;
        let kept = lines.iter().rev().take(MOST).take_while(|line| { let fits = line.len() <= room; room = room.saturating_sub(line.len()); fits }).count();
        Some(format!("{}\n{}", MARK, lines[lines.len() - kept..].concat()).into_bytes())
    }

    fn at(&self, file: &File) -> Option<usize> { self.list.iter().rposition(|one| one.path == file.path && (one.size, one.modified) == (file.size, file.modified)) }

    /// The quarters a file is turned by.
    pub fn of(&self, file: &File) -> u8 { self.at(file).map_or(0, |at| self.list[at].quarters) }

    /// Turns it on by a quarter.
    pub fn turn(&mut self, file: &File) {
        let quarters = (self.of(file) + 1) & 3;
        self.list.retain(|one| one.path != file.path);
        if quarters > 0 && !file.path.contains('\n') { self.list.push(Turned { quarters, size: file.size, modified: file.modified, path: file.path.clone() }); }
        self.changed = true;
    }

    /// A file has another path, or none any more.
    pub fn moved(&mut self, from: &str, to: Option<&str>) {
        if !self.list.iter().any(|one| one.path == from) { return; }
        self.changed = true;
        match to {
            Some(to) if to != from => { self.list.retain(|one| one.path != to); for one in &mut self.list { if one.path == from { one.path = String::from(to); } } }
            Some(_) => {}
            None => self.list.retain(|one| one.path != from),
        }
    }
}
