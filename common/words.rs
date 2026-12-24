// The request words of the boot disk's programs, kept by name and size with no heap (000-KRN-0433): the loader reads one
// program's note a turn and gives the words with its lists. Free of the loader, for tests/words_host.rs.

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
