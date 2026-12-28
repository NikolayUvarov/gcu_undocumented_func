// Which hardware reports stay on the log volume (174-KRN-0038, 000-KRN-0423): the last KEEP boots', however many files
// the volume holds and in whatever order it lists them. Free of IPC, for tests/reports_host.rs.

pub const KEEP: u32 = 50; // as many reports as vfs_server keeps boot logs
pub const PAGE: usize = 16; // entries in one answer of vfs.wit's `list`

/// A directory listed a page at a time from an index among its live entries, as `vfs.wit` lists it.
pub trait Directory {
    /// Gives each name from entry `start` on, at most PAGE of them, and returns how many; None when it was not read.
    fn list(&mut self, start: u32, each: &mut dyn FnMut(&[u8])) -> Option<usize>;
    /// Removes hwNNNN.txt of boot `number`; false when it stays.
    fn remove(&mut self, number: u32) -> bool;
}

// The number in `prefix`NNNN`suffix`, any case.
fn number(name: &[u8], prefix: &[u8], suffix: &[u8]) -> Option<u32> {
    if name.len() != prefix.len() + 4 + suffix.len() || !name[..prefix.len()].eq_ignore_ascii_case(prefix) || !name[prefix.len() + 4..].eq_ignore_ascii_case(suffix) { return None; }
    let digits = &name[prefix.len()..prefix.len() + 4];
    digits.iter().all(u8::is_ascii_digit).then(|| digits.iter().fold(0, |n, d| n * 10 + (d - b'0') as u32))
}

/// This boot's log number, the highest bootNNNN.log (vfs_server made it before it served anyone), 0 with none; and
/// whether the whole directory was read.
pub fn this_boot(dir: &mut dyn Directory) -> (u32, bool) {
    let (mut this, mut start) = (0, 0);
    loop {
        let Some(count) = dir.list(start, &mut |name| if let Some(n) = number(name, b"boot", b".log") { this = this.max(n); }) else { return (this, false) };
        if count < PAGE { return (this, true); }
        start += count as u32;
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Swept { pub removed: u32, pub stayed: u32, pub whole: bool }

/// Removes the reports more than KEEP boots older than `this`, a page at a time: the entries after a removed one move
/// up, so the walk goes on past those that stay. A removal that fails leaves its file and the walk goes on.
pub fn sweep(dir: &mut dyn Directory, this: u32) -> Swept {
    let (mut swept, mut start) = (Swept::default(), 0);
    // 10,000 names at most are a report's: one more removal means that a removed file is still listed.
    while swept.removed <= 9999 {
        let (mut old, mut found) = ([0; PAGE], 0);
        let Some(count) = dir.list(start, &mut |name| if let Some(n) = number(name, b"hw", b".txt").filter(|n| n + KEEP <= this) { if found < PAGE { old[found] = n; found += 1; } }) else { return swept };
        let gone = old[..found].iter().filter(|&&n| dir.remove(n)).count();
        swept.removed += gone as u32;
        swept.stayed += (found - gone) as u32;
        if count < PAGE { swept.whole = true; return swept; }
        start += (count - gone) as u32;
    }
    swept
}
