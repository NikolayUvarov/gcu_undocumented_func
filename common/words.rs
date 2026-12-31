// The request words of the boot disk's programs, kept by name and size with no heap (000-KRN-0433): the loader reads one
// program's note a turn and gives the words with its lists. Free of the loader, for tests/words_host.rs.

/// A file read through a window of 512 bytes, which hold an ELF header and eight program headers: a note is found in two
/// reads of the file instead of one for each field.
pub struct Window { bytes: [u8; 512], at: usize, len: usize }

impl Window {
    pub const fn new() -> Self { Self { bytes: [0; 512], at: 0, len: 0 } }
    /// Fills `out` from offset `at`, asking `file` (offset, buffer -> bytes read) only for what the window lacks.
    pub fn read(&mut self, at: usize, out: &mut [u8], mut file: impl FnMut(usize, &mut [u8]) -> usize) -> usize {
        if out.len() > self.bytes.len() { return file(at, out); }
        if at < self.at || at.saturating_add(out.len()) > self.at.saturating_add(self.len) { (self.at, self.len) = (at, 0); self.len = file(at, &mut self.bytes); }
        let from = at - self.at;
        let got = out.len().min(self.len.saturating_sub(from));
        out[..got].copy_from_slice(&self.bytes[from..from + got]);
        got
    }
}

/// What is known of a program's request word. `None`: it has none to give (its note is refused, or its name starts nothing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word { Unread, Read(u32), None }

#[derive(Clone, Copy)]
struct Kept { name: [u8; 16], len: u8, size: u64, word: Word, seen: bool, tried: bool }

/// The words of at most N programs; one past them stays `Unread`, and its client reads the note itself.
pub struct Words<const N: usize> { kept: [Option<Kept>; N], listed: bool }

impl<const N: usize> Words<N> {
    pub const fn new() -> Self { Self { kept: [const { None }; N], listed: false } }
    /// Whether a pass was made since the start.
    pub fn listed(&self) -> bool { self.listed }
    /// Before a pass over the directory: nothing is seen yet, and what could not be read is tried again.
    pub fn begin(&mut self) { for k in self.kept.iter_mut().flatten() { k.seen = false; k.tried = false; } }
    /// A program the pass met: its word; one not known is remembered, with `first` as what is known of it.
    pub fn meet(&mut self, name: &[u8], size: u64, first: Word) -> Word {
        if name.len() > 16 { return Word::Unread; }
        if let Some(k) = self.find(name, size) { k.seen = true; return k.word; }
        if let Some(free) = self.kept.iter_mut().find(|k| k.is_none()) {
            let mut kept = Kept { name: [0; 16], len: name.len() as u8, size, word: first, seen: true, tried: false };
            kept.name[..name.len()].copy_from_slice(name);
            *free = Some(kept);
        }
        first
    }
    /// After a pass: with the directory read `whole`, what it did not meet is gone, and forgotten.
    pub fn end(&mut self, whole: bool) {
        self.listed = true;
        if !whole { return; }
        for k in self.kept.iter_mut() { if k.is_some_and(|k| !k.seen) { *k = None; } }
    }
    /// The next program whose note is to be read: (name, its length, size).
    pub fn next(&self) -> Option<([u8; 16], usize, u64)> {
        self.kept.iter().flatten().find(|k| k.word == Word::Unread && !k.tried).map(|k| (k.name, k.len as usize, k.size))
    }
    /// What reading the note gave; `Unread` when the disk did not answer: tried again after the next pass, not before.
    pub fn put(&mut self, name: &[u8], size: u64, word: Word) { if let Some(k) = self.find(name, size) { k.word = word; k.tried = true; } }
    /// How many programs have a word, and how many have none to give.
    pub fn counts(&self) -> (usize, usize) {
        let of = |want: fn(&Word) -> bool| self.kept.iter().flatten().filter(|k| want(&k.word)).count();
        (of(|w| matches!(w, Word::Read(_))), of(|w| *w == Word::None))
    }
    fn find(&mut self, name: &[u8], size: u64) -> Option<&mut Kept> {
        self.kept.iter_mut().flatten().find(|k| k.size == size && &k.name[..k.len as usize] == name)
    }
}

/// When the loader reads the next program's note, beside the requests it serves (milliseconds of the uptime). A turn waits
/// for the rest the one before earned and for a pause in the requests, and never longer than OVERDUE past that rest: a
/// client that asks again and again would hold the reading off for good (000-KRN-0481).
pub struct Pace { due: usize, asked: Option<usize> }

impl Pace {
    /// Without a request for this long after the last one a turn may begin, so that a launch, which is several, waits for one.
    pub const QUIET: usize = 50;
    pub const OVERDUE: usize = 1000;
    pub const fn new(now: usize) -> Self { Self { due: now, asked: None } }
    /// How long to wait for a request before the next turn; 0: the turn is overdue and goes first.
    pub fn wait(&self, now: usize) -> u32 {
        let last = self.due.saturating_add(Self::OVERDUE);
        if self.asked.is_some() && now >= last { return 0; }
        let quiet = self.asked.map_or(0, |at| at.saturating_add(Self::QUIET).min(last));
        self.due.max(quiet).saturating_sub(now).max(1) as u32
    }
    /// A request was served and answered by `now`.
    pub fn asked(&mut self, now: usize) { self.asked = Some(now); }
    /// A turn from `began` to `now`: a rest as long as it took, so that the reading has at most half of a slow disk's time.
    pub fn turn(&mut self, began: usize, now: usize) { *self = Self { due: now + now.saturating_sub(began).clamp(1, 1000), asked: None }; }
}
