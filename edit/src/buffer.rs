//! The text of the editor: a piece table over the original (never changed) and an append buffer, with what is known of the
//! line ends before every piece, and undo/redo of grouped changes. Bytes are kept as they are: line endings (LF or CRLF)
//! and invalid UTF-8 survive a save byte for byte. A change that memory does not allow is refused (257-APP-0286). The
//! original is in memory, or a large one stays in its file, read a part at a time (257-APP-0309). A file in another encoding
//! is a text in UTF-8 here (257-APP-0322).
use crate::forms::{understood, Form, PLAIN};
use crate::origin::{counted, room, Ends, Origin, Store, CHUNK};
use crate::regex::Text;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

/// The largest text the editor keeps in memory, and the most of a larger one it takes there at once.
pub const LIMIT: usize = 8 << 20;
/// The largest text it opens: what a place in a store can say.
pub const LARGEST: usize = ADDED as usize - 1;
// With more places than this a replacement of them all is written as one stretch where they lie within GAP bytes of each other:
// a piece for each and for what is between them would take more memory.
const PLACES: usize = 512;
const GAP: usize = 48;
// The most memory that parts of a file cut out of its text take when the file goes, for what can be undone.
const KEPT: usize = 16 << 20;

/// Why a change was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { ReadOnly, TooLarge, TooVast, TooMuch, NoMemory, Stopped, Lost, NotBytes, Lacking }

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Refused::ReadOnly => "READ-ONLY: this file cannot be changed here (Shift+F2 saves a copy where you may write)",
            Refused::TooLarge => "The text would be larger than 8 MiB",
            Refused::TooVast => "The text would be larger than 2 GiB",
            Refused::TooMuch => "Too much at once: in a large file this is done with up to 8 MiB",
            Refused::NoMemory => "There is no memory for this change (F8 closes a file)",
            Refused::Stopped => "Stopped: nothing was changed",
            Refused::NotBytes => "Not bytes in hex (4D 5A 90): among the characters, by Tab, any text goes in",
            Refused::Lacking => "The text has characters that its encoding lacks: File, Encoding",
            Refused::Lost => "The file was changed by another program or cannot be read: File, Read again",
        }
    }
}

// A stretch of bytes of the original (`start` below ADDED) or of the append buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece { start: u32, len: u32 }
const ADDED: u32 = 1 << 31;
impl Piece {
    fn added(self) -> bool { self.start & ADDED != 0 }
    fn from(self) -> usize { (self.start & !ADDED) as usize }
    fn to(self) -> usize { self.from() + self.len as usize }
}
/// Where a piece begins in the text, and how many line ends there are before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Start { at: u32, ends: u32 }

/// A place in a long line whose display column is known, so that it is not counted from the line's start at every key.
#[derive(Clone, Copy, Debug)]
pub struct Known { pub start: usize, pub at: usize, pub column: usize, pub tab: usize }
const UNKNOWN: Known = Known { start: usize::MAX, at: 0, column: 0, tab: 0 };

/// One change: the pieces that were at a position, and those that are there after it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Change { at: usize, old: Vec<Piece>, new: Vec<Piece> }

/// A group of changes undone together, with the cursor before and after.
#[derive(Clone, Debug, Default)]
struct Group { changes: Vec<Change>, before: Vec<Spot>, after: Vec<Spot>, typing: bool, /** How it was written before and is after. */ form: Option<[Form; 2]>, /** The bytes of its file are the same after it. */ same: bool }

// How it was before changes that are to be one: the pieces, the cursors, the depth of undo and the least one since.
struct Together { pieces: Vec<Piece>, before: Vec<Spot>, depth: usize, low: usize, stores: u32, form: Form }

/// How a text is put together at one moment (257-APP-0311), to be written out while it goes on changing.
pub struct Moment { pieces: Vec<Piece>, stores: u32, /** What `version` was. */ pub version: u64, /** The length of the text. */ pub len: usize, /** Bytes of it that do not lie in its file. */ pub beside: usize, whole: bool }

impl Moment {
    /// How many stretches it is of. A text in memory is one, beside its file.
    pub fn count(&self) -> usize { if self.whole { 1 } else { self.pieces.len() } }
    /// One of them: where it begins in the file, or with the highest bit set among what lies beside it, all in order; and how
    /// long it is.
    pub fn stretch(&self, index: usize) -> (u32, u32) { if self.whole { (ADDED, self.len as u32) } else { (self.pieces[index].start, self.pieces[index].len) } }
    fn lies(&self, piece: &Piece) -> bool { self.whole || piece.added() }
}

/// A cursor: its place, the other end of its selection, the display column that going up and down keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot { pub cursor: usize, pub anchor: Option<usize>, pub goal: Option<usize> }

impl Spot {
    pub fn at(cursor: usize) -> Self { Self { cursor, anchor: None, goal: None } }
    /// What is selected at it, from where to where.
    pub fn range(&self) -> (usize, usize) { let anchor = self.anchor.unwrap_or(self.cursor); (anchor.min(self.cursor), anchor.max(self.cursor)) }
}

pub struct Buffer {
    original: Store,
    added: Store,
    pieces: Vec<Piece>,
    starts: Vec<Start>, // one of each piece
    len: usize,
    ends: usize, // line ends in the text
    undo: Vec<Group>,
    redo: Vec<Group>,
    saved: usize, // undo depth at the last save (usize::MAX: never matches)
    form: Form,
    open_group: bool,
    together: Option<Together>,
    version: u64, // how many changes were made to the text, undone ones too
    stores: u32, // how many times what its pieces lie in was made anew
    changed: usize, // the first line changed since `take_changed` (usize::MAX: none)
    /// Places in the text that stay where they are in it while it changes before and after them (257-APP-0285).
    pub marks: Vec<usize>,
    /// The most memory a change may take.
    pub spare: usize,
    /// Two places in long lines (`Known`), forgotten once something before them changes.
    pub known: [Cell<Known>; 2],
}

/// What a replacement asks for its places, given the text (`Buffer::replace_all`).
pub type Next<'n> = &'n mut dyn FnMut(&Buffer, &mut Vec<u8>) -> Result<Option<(usize, usize)>, Refused>;

// Bytes a piece takes in the tables.
const PIECE: usize = size_of::<Piece>() + size_of::<Start>();

fn length(pieces: &[Piece]) -> usize { length_of(pieces.iter()) }
fn length_of<'p>(pieces: impl Iterator<Item = &'p Piece>) -> usize { pieces.map(|piece| piece.len as usize).sum() }

// The pieces of `start..end` of the text that `pieces` make.
fn part(pieces: &[Piece], start: usize, end: usize) -> impl Iterator<Item = Piece> + '_ {
    let mut offset = 0;
    pieces.iter().map_while(move |&piece| {
        let (a, b) = (offset, offset + piece.len as usize);
        offset = b;
        if a >= end { return None; }
        let (from, to) = (start.clamp(a, b), end.min(b));
        Some(Piece { start: piece.start + (from - a) as u32, len: to.saturating_sub(from) as u32 })
    }).filter(|piece| piece.len > 0)
}
// One more piece at the end; what follows the last one in its store lengthens it, as a letter typed after another does.
fn push(pieces: &mut Vec<Piece>, piece: Piece) {
    match pieces.last_mut() { Some(last) if last.start + last.len == piece.start => last.len += piece.len, _ => if piece.len > 0 { pieces.push(piece); } }
}

// The stretch `from..to` of a file cut where the `known` ones, in order and apart from each other, begin and end: from where to
// where, and in a known one the place it stands for.
fn shared(known: &[(usize, usize, usize)], from: usize, to: usize) -> impl Iterator<Item = (usize, usize, Option<usize>)> + '_ {
    let (mut at, mut index) = (from, known.partition_point(|&(_, end, _)| end <= from));
    core::iter::from_fn(move || {
        if at >= to { return None; }
        let begin = at;
        let inside = match known.get(index) {
            Some(&(start, end, place)) if start <= at => { at = end.min(to); index += 1; Some(place + begin - start) }
            Some(&(start, ..)) => { at = start.min(to); None }
            None => { at = to; None }
        };
        Some((begin, at, inside))
    })
}

// Two changes made one after the other as one, if their places meet.
fn merged(one: &Change, two: &Change) -> Option<Change> {
    let (end, gone) = (one.at + length(&one.new), two.at + length(&two.old));
    if two.at > end || gone < one.at { return None; }
    let (mut old, mut new) = (Vec::new(), Vec::new());
    part(&two.old, 0, one.at.saturating_sub(two.at)).chain(one.old.iter().copied()).chain(part(&two.old, end - two.at, usize::MAX)).for_each(|piece| push(&mut old, piece));
    part(&one.new, 0, two.at.saturating_sub(one.at)).chain(two.new.iter().copied()).chain(part(&one.new, gone - one.at, usize::MAX)).for_each(|piece| push(&mut new, piece));
    Some(Change { at: one.at.min(two.at), old, new })
}

// The bytes of a file.
impl From<Vec<u8>> for Buffer { fn from(bytes: Vec<u8>) -> Self { let (text, form) = understood(bytes); Self { form, ..Self::new(text) } } }

// The text searched where it lies.
impl Text for Buffer {
    fn len(&self) -> usize { self.len }
    fn read(&self, at: usize, out: &mut [u8]) -> usize { Buffer::read(self, at, out) }
}

impl Buffer {
    /// A text in memory, as it is.
    pub fn new(original: Vec<u8>) -> Self { Self::of(Store::memory(original)) }
    /// A text that stays in its file, read once through for its line ends; `told` hears how far that is and says whether to
    /// go on.
    pub fn window(mut file: Box<dyn Origin>, told: &mut dyn FnMut(usize, usize) -> bool) -> Result<Self, Refused> {
        if file.size() > LARGEST as u64 { return Err(Refused::TooVast); }
        let ends = counted(&mut *file, told)?;
        Ok(Self::of(Store::file(file, ends).ok_or(Refused::NoMemory)?))
    }
    fn of(original: Store) -> Self {
        let (len, ends) = (original.len(), original.total());
        let mut buffer = Self { original, added: Store::memory(Vec::new()), pieces: Vec::new(), starts: Vec::new(), len, ends, undo: Vec::new(), redo: Vec::new(), saved: 0, form: PLAIN, open_group: false, together: None, version: 0, stores: 0, changed: usize::MAX, marks: Vec::new(), spare: usize::MAX, known: [Cell::new(UNKNOWN), Cell::new(UNKNOWN)] };
        buffer.begin();
        buffer
    }
    // The original as it is, all of it.
    fn begin(&mut self) {
        (self.pieces, self.starts) = if self.len > 0 { (vec![Piece { start: 0, len: self.len as u32 }], vec![Start { at: 0, ends: 0 }]) } else { (Vec::new(), Vec::new()) };
    }

    /// Whether the text stays in its file.
    pub fn windowed(&self) -> bool { self.original.is_file() }
    /// Whether the file it stays in could not be read, so that some of the text is not known.
    pub fn lost(&self) -> bool { self.original.lost() }
    /// The largest it may become, and what is said of a change that would make it larger.
    /// A Russian letter of one byte in the file is two here.
    fn most(&self) -> (usize, Refused) { if self.windowed() { (LARGEST, Refused::TooVast) } else { (if self.form.same() { LIMIT } else { 2 * LIMIT }, Refused::TooLarge) } }
    /// How it is written in its file.
    pub fn form(&self) -> Form { self.form }

    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn line_count(&self) -> usize { self.ends + 1 }
    /// Byte offset of the start of line `line` (0-based; clamped).
    pub fn line_start(&self, line: usize) -> usize {
        let line = line.min(self.ends);
        if line == 0 { return 0; }
        // In the last piece before which there are fewer line ends than that.
        let index = self.starts.partition_point(|start| (start.ends as usize) < line) - 1;
        let (piece, start) = (self.pieces[index], self.starts[index]);
        let from = piece.from();
        start.at as usize + (self.store(piece).after(from, line - start.ends as usize).min(piece.to()) - from)
    }
    /// Byte offset of the end of line `line`, before its line ending.
    pub fn line_end(&self, line: usize) -> usize {
        if line >= self.ends { return self.len; }
        let next = self.line_start(line + 1).max(1) - 1;
        if next > 0 && self.byte(next - 1) == Some(b'\r') && next > self.line_start(line) { next - 1 } else { next }
    }
    /// The first line changed since the last call, if any (the highlighter's states after it are stale).
    pub fn take_changed(&mut self) -> Option<usize> {
        let line = core::mem::replace(&mut self.changed, usize::MAX);
        (line != usize::MAX).then_some(line)
    }

    /// The line that holds byte offset `at`.
    pub fn line_of(&self, at: usize) -> usize {
        if at >= self.len { return self.ends; }
        let index = self.holding(at);
        let (piece, start) = (self.pieces[index], self.starts[index]);
        start.ends as usize + self.store(piece).count(piece.from(), piece.from() + at - start.at as usize)
    }

    fn store(&self, piece: Piece) -> &Store { if piece.added() { &self.added } else { &self.original } }
    // The piece with the byte `at` of the text.
    fn holding(&self, at: usize) -> usize { self.starts.partition_point(|start| start.at as usize <= at).max(1) - 1 }

    pub fn byte(&self, at: usize) -> Option<u8> {
        if at >= self.len { return None; }
        let index = self.holding(at);
        Some(self.store(self.pieces[index]).byte(self.pieces[index].from() + at - self.starts[index].at as usize))
    }

    // The pieces of `start..end`.
    fn between(&self, start: usize, end: usize) -> impl Iterator<Item = Piece> + '_ {
        let index = self.holding(start);
        let base = self.starts.get(index).map_or(0, |start| start.at as usize);
        part(&self.pieces[index.min(self.pieces.len())..], start.max(base) - base, end.max(base) - base)
    }

    /// Copies bytes from `at` into `out`; returns how many.
    pub fn read(&self, at: usize, out: &mut [u8]) -> usize {
        let mut done = 0;
        for piece in self.between(at, at + out.len()) { self.store(piece).read(piece.from(), &mut out[done..done + piece.len as usize]); done += piece.len as usize; }
        done
    }
    /// Bytes `start..end` copied out: a part whose length is bounded.
    pub fn bytes(&self, start: usize, end: usize) -> Vec<u8> {
        let mut out = vec![0; end.min(self.len).saturating_sub(start)];
        self.read(start, &mut out);
        out
    }
    /// Bytes `start..end` however many; none of a large text's that are more than may be taken at once, or when there is no
    /// memory for them.
    pub fn taken(&self, start: usize, end: usize) -> Result<Vec<u8>, Refused> {
        let (mut out, len) = (Vec::new(), end.min(self.len).saturating_sub(start));
        if len > LIMIT && self.windowed() { return Err(Refused::TooMuch); }
        out.try_reserve_exact(len).map_err(|_| Refused::NoMemory)?;
        out.resize(len, 0);
        self.read(start, &mut out);
        Ok(out)
    }
    /// How many times the text was changed since it was opened.
    pub fn version(&self) -> u64 { self.version }
    /// The text as it is now, for `beside`; none without memory for that.
    pub fn moment(&self) -> Option<Moment> {
        let mut pieces = Vec::new();
        pieces.try_reserve_exact(self.pieces.len()).ok()?;
        pieces.extend_from_slice(&self.pieces);
        let whole = !self.windowed();
        Some(Moment { pieces, stores: self.stores, version: self.version, len: self.len, beside: if whole { self.len } else { self.shown() }, whole })
    }
    /// Copies the next bytes of that text which do not lie in its file into `out`, from the piece and the place in it that `at`
    /// says; returns how many, or none once they are no longer there.
    pub fn beside(&self, moment: &Moment, at: &mut (usize, usize), out: &mut [u8]) -> Option<usize> {
        if moment.stores != self.stores { return None; }
        let mut done = 0;
        while let Some(piece) = moment.pieces.get(at.0).filter(|_| done < out.len()) {
            let now = if moment.lies(piece) { (piece.len as usize - at.1).min(out.len() - done) } else { 0 };
            if now > 0 { self.store(*piece).read(piece.from() + at.1, &mut out[done..done + now]); }
            done += now;
            *at = if now == 0 || at.1 + now == piece.len as usize { (at.0 + 1, 0) } else { (at.0, at.1 + now) };
        }
        Some(done)
    }
    /// Puts a text together from `stretch`es of the file and of `beside` in place of this one, as one change for undo; it is
    /// written as `form` says.
    pub fn restore(&mut self, stretches: &[(u32, u32)], beside: &[u8], form: Form) -> Result<(), Refused> {
        let (most, why) = if self.windowed() { self.most() } else { (2 * LIMIT, Refused::TooLarge) };
        let begun = self.added.len();
        let (mut pieces, mut next, mut len) = (Vec::new(), 0, 0);
        if !room(&mut pieces, stretches.len()) || !self.prepared(stretches.len()) { return Err(Refused::NoMemory); }
        for &(start, size) in stretches {
            let (piece, end) = (Piece { start, len: size }, (start & !ADDED) as usize + size as usize);
            if piece.added() { if piece.from() != next || end > beside.len() { return Err(Refused::Lost); } next = end; } else if !self.windowed() || end > self.original.len() { return Err(Refused::Lost); }
            len += size as usize;
            if len > most { return Err(why); }
            push(&mut pieces, if piece.added() { Piece { start: (piece.from() + begun) as u32 | ADDED, len: size } } else { piece });
        }
        self.append(beside).ok_or(Refused::NoMemory)?;
        self.close_group();
        let old = self.swap(0, self.len, &pieces).ok_or(Refused::NoMemory)?;
        self.record(Change { at: 0, old, new: pieces }, [vec![Spot::at(0)], vec![Spot::at(0)]], false);
        self.formed(form, false);
        Ok(())
    }
    /// The whole text.
    pub fn text(&self) -> Vec<u8> { self.bytes(0, self.len) }

    /// Bytes of memory it takes: its text, what is known of its lines and what can be undone.
    pub fn memory(&self) -> usize { self.original.taken() + self.added.taken() + self.pieces.capacity() * PIECE + self.past() }
    /// Bytes of it that do not go when what can be undone is given up.
    pub fn size(&self) -> usize { self.memory() - self.history() }
    // What the changes that can be undone take, but for the bytes they put in or took out.
    fn past(&self) -> usize { self.undo.iter().chain(&self.redo).flat_map(|group| &group.changes).map(|change| (change.old.len() + change.new.len()) * size_of::<Piece>()).sum() }
    /// Bytes `forget` would free: those in no piece of the text, and the changes.
    pub fn history(&self) -> usize {
        self.past() + if self.windowed() { self.added.len().saturating_sub(self.shown()) } else { (self.original.len() + self.added.len()).saturating_sub(self.len) }
    }
    // Bytes of the text that lie in what was added.
    fn shown(&self) -> usize { length_of(self.pieces.iter().filter(|piece| piece.added())) }

    // Index of the piece that begins at `at`, splitting one so that a boundary falls there. The room for one more is `prepared`.
    fn split(&mut self, at: usize) -> usize {
        if at >= self.len { return self.pieces.len(); }
        let index = self.holding(at);
        let (piece, start) = (self.pieces[index], self.starts[index]);
        let inside = at as u32 - start.at;
        if inside == 0 { return index; }
        let ends = start.ends + self.store(piece).count(piece.from(), piece.from() + inside as usize) as u32;
        self.pieces[index].len = inside;
        self.pieces.insert(index + 1, Piece { start: piece.start + inside, len: piece.len - inside });
        self.starts.insert(index + 1, Start { at: at as u32, ends });
        index + 1
    }

    // Two pieces that lie one after the other in their store become one: typing at the end of the last added piece extends it.
    fn join(&mut self, index: usize) {
        if index == 0 || index >= self.pieces.len() { return; }
        let (left, right) = (self.pieces[index - 1], self.pieces[index]);
        if left.start + left.len == right.start { self.pieces[index - 1].len += right.len; self.pieces.remove(index); self.starts.remove(index); }
    }

    // Room in the tables for `pieces` more pieces.
    fn prepared(&mut self, pieces: usize) -> bool { room(&mut self.pieces, pieces + 2) && room(&mut self.starts, pieces + 2) }

    // `new` in place of the bytes `at..end`; returns the pieces that were there. The room for it is `prepared`; without memory
    // for what is returned nothing changes.
    fn swap(&mut self, at: usize, end: usize, new: &[Piece]) -> Option<Vec<Piece>> {
        let line = self.line_of(at);
        let (first, last) = (self.split(at), self.split(end));
        let mut old: Vec<Piece> = Vec::new();
        old.try_reserve_exact(last - first).ok()?;
        old.extend_from_slice(&self.pieces[first..last]);
        let start = |index: usize| self.starts.get(index).map_or(Start { at: self.len as u32, ends: self.ends as u32 }, |&start| start);
        let (from, to) = (start(first), start(last));
        let len = length(new);
        // Those that come after the change move with it.
        let mut next = from;
        let ends = |piece: Piece, added: &Store, original: &Store| (if piece.added() { added } else { original }).count(piece.from(), piece.to()) as u32;
        self.pieces.splice(first..last, new.iter().copied());
        let (added, original) = (&self.added, &self.original);
        self.starts.splice(first..last, new.iter().map(|&piece| { let start = next; next = Start { at: start.at + piece.len, ends: start.ends + ends(piece, added, original) }; start }));
        for start in &mut self.starts[first + new.len()..] { *start = Start { at: start.at - to.at + next.at, ends: start.ends - to.ends + next.ends }; }
        self.len = self.len - (end - at) + len;
        self.ends = self.ends - (to.ends - from.ends) as usize + (next.ends - from.ends) as usize;
        self.join(first + new.len());
        self.join(first);
        self.version += 1;
        self.changed = self.changed.min(line);
        // A character that ended just before such a place may now be another.
        for known in &self.known { if at < known.get().at + 4 { known.set(UNKNOWN); } }
        let mut marks = core::mem::take(&mut self.marks);
        for mark in &mut marks {
            if *mark > end { *mark = *mark - (end - at) + len; continue; }
            *mark = (*mark).min(at + len);
            while *mark > at && self.byte(*mark).is_some_and(|b| b & 0xC0 == 0x80) { *mark -= 1; }
        }
        self.marks = marks;
        Some(old)
    }

    // `data` at the end of the append buffer; none when there is no memory for it.
    fn append(&mut self, data: &[u8]) -> Option<Piece> {
        let start = self.added.len();
        if start + data.len() >= ADDED as usize || !self.added.append(data) { return None; }
        Some(Piece { start: start as u32 | ADDED, len: data.len() as u32 })
    }

    // Puts `data` in place of `start..end` as one change; with `typing` it joins the changes of the keys before it.
    fn change(&mut self, start: usize, end: usize, data: &[u8], cursor: [usize; 2], typing: bool) -> Result<(), Refused> {
        let (most, why) = self.most();
        if self.len - (end - start) + data.len() > most { return Err(why); }
        if !self.prepared(1) { return Err(Refused::NoMemory); }
        let new = if data.is_empty() { Vec::new() } else { vec![self.append(data).ok_or(Refused::NoMemory)?] };
        let old = self.swap(start, end, &new).ok_or(Refused::NoMemory)?;
        self.record(Change { at: start, old, new }, cursor.map(|at| vec![Spot::at(at)]), typing);
        Ok(())
    }

    // What was undone can no longer be made again; if that is where it was saved, no undo leads back there.
    fn onward(&mut self) {
        if self.saved > self.undo.len() { self.saved = if self.modified() { usize::MAX } else { self.undo.len() }; }
        self.redo.clear();
    }
    fn record(&mut self, change: Change, [before, after]: [Vec<Spot>; 2], typing: bool) {
        self.onward();
        match self.undo.last_mut().filter(|group| typing && self.open_group && group.typing) {
            Some(group) => {
                group.after = after;
                // A letter after a letter, at one cursor or at several: one longer change.
                match group.changes.last_mut() { Some(last) => match merged(last, &change) { Some(one) => *last = one, None => group.changes.push(change) }, None => group.changes.push(change) }
            }
            None => self.undo.push(Group { changes: vec![change], before, after, typing, form: None, same: false }),
        }
        self.open_group = typing;
    }

    // The last change made it one that is written so; `same` as `turn` has it.
    fn formed(&mut self, form: Form, same: bool) {
        let Some(group) = self.undo.last_mut() else { return };
        group.same = same;
        if form != self.form { group.form = Some([self.form, form]); (self.form, self.version) = (form, self.version + 1); }
    }
    /// The text is written in another way from now on, with `data` in place of `start..end` as one change with that; `same` if its
    /// file has the same bytes after that, only read in another way: then it is not modified by it.
    pub fn turn(&mut self, form: Form, change: Option<(usize, usize, &[u8])>, same: bool) -> Result<(), Refused> {
        self.close_group();
        match change {
            Some((start, end, data)) => {
                let before = core::mem::replace(&mut self.form, form);
                let changed = self.change(start, end, data, [end, start + data.len()], false);
                self.form = before;
                changed?;
            }
            None => { self.onward(); self.undo.push(Group::default()); }
        }
        self.formed(form, same);
        Ok(())
    }
    /// Undoes the last change for good if it is one that turned a text in `form` into the bytes of its file.
    pub fn take_back(&mut self, form: Form) -> bool {
        if !self.undo.last().is_some_and(|group| group.same && group.form == Some([form, Form { bytes: true, ..form }])) || self.undo().is_none() { return false; }
        self.onward();
        true
    }

    /// Where the cursors go when the last change is undone, and when it is made again.
    pub fn undone_at(&mut self, before: Vec<Spot>, after: Vec<Spot>) { if let Some(group) = self.undo.last_mut() { (group.before, group.after) = (before, after); } }

    /// Ends the current typing group: the next change is undone separately.
    pub fn close_group(&mut self) { self.open_group = false; }
    /// Whether a key that types was the last one.
    pub fn typing(&self) -> bool { self.open_group }

    /// Inserts `data` at `at`; `typing` groups consecutive keys for undo.
    pub fn insert(&mut self, at: usize, data: &[u8], typing: bool) -> Result<(), Refused> {
        if data.is_empty() { return Ok(()); }
        let at = at.min(self.len);
        self.change(at, at, data, [at, at + data.len()], typing)
    }

    /// Deletes `start..end`.
    pub fn delete(&mut self, start: usize, end: usize, typing: bool) -> Result<(), Refused> {
        let end = end.min(self.len);
        if start >= end { return Ok(()); }
        self.change(start, end, &[], [end, start], typing)
    }

    /// Replaces `start..end` with `data` as one change for undo.
    pub fn replace(&mut self, start: usize, end: usize, data: &[u8]) -> Result<(), Refused> {
        let end = end.min(self.len);
        self.close_group();
        self.change(start.min(end), end, data, [end, start + data.len()], false)
    }

    /// Puts `data` in place of `start..end`, the cursor going from the one place to the other; `typing` as for `insert`.
    pub fn put(&mut self, start: usize, end: usize, data: &[u8], cursor: [usize; 2], typing: bool) -> Result<(), Refused> { self.change(start, end, data, cursor, typing) }

    /// Replaces every place that `next` gives as one change for undo; returns how many. Given the text as it is, `next` says one
    /// place after another, in increasing order, and appends to its argument what comes there instead.
    pub fn replace_all(&mut self, next: Next) -> Result<usize, Refused> { self.replace_places(next, [Vec::new(), Vec::new()], false) }

    /// The same, with where the cursors stand before and after (at the first place if that is not said); with `typing` it
    /// joins the changes of the keys before it (257-APP-0308).
    pub fn replace_places(&mut self, next: Next, spots: [Vec<Spot>; 2], typing: bool) -> Result<usize, Refused> {
        let begun = self.added.len();
        let result = self.replaced(next, spots, typing);
        if result.is_err() { self.added.truncate(begun); }
        result
    }

    fn replaced(&mut self, next: Next, spots: [Vec<Spot>; 2], typing: bool) -> Result<usize, Refused> {
        let (begun, (most, why)) = (self.added.len(), self.most());
        let mut pieces: Vec<Piece> = Vec::new(); // from the first place to the end of the last one
        let mut alike: Option<Piece> = None; // what came to the place before
        let (mut count, mut first, mut last, mut len) = (0, 0, 0, self.len);
        let mut marks: Vec<(usize, Option<usize>)> = self.marks.iter().map(|&mark| (mark, None)).collect();
        let mut new = Vec::new();
        loop {
            new.clear();
            let Some((start, end)) = next(self, &mut new)? else { break };
            if count == 0 { (first, last) = (start, start); }
            // How far the places before this one moved what follows them.
            let moved = len as isize - self.len as isize;
            let began = (start as isize + moved) as usize;
            for (mark, now) in marks.iter_mut().filter(|(_, now)| now.is_none()) {
                if *mark <= start { *now = Some((*mark as isize + moved) as usize); } else if *mark < end { *now = Some(began); }
            }
            len = len - (end - start) + new.len();
            // Those to come may still make it shorter, but not by more than there is.
            if len > most + (self.len - end) { return Err(why); }
            count += 1;
            if count > PLACES && start - last <= GAP {
                let mut gap = [0; GAP];
                let gap = &mut gap[..start - last];
                self.read(last, gap);
                for part in [&*gap, &new[..]] { let piece = self.append(part).ok_or(Refused::NoMemory)?; if !room(&mut pieces, 1) { return Err(Refused::NoMemory); } push(&mut pieces, piece); }
                alike = None;
            } else {
                // The same as the place before got: kept once.
                let same = alike.filter(|piece| piece.len as usize == new.len() && self.added.part(piece.from(), piece.to(), &mut []) == &new[..]);
                let piece = match same { Some(piece) => piece, None => self.append(&new).ok_or(Refused::NoMemory)? };
                let between = if start > last { self.holding(start - 1) + 1 - self.holding(last) } else { 0 };
                if !room(&mut pieces, between + 1) { return Err(Refused::NoMemory); }
                self.between(last, start).chain([piece]).for_each(|piece| push(&mut pieces, piece));
                alike = Some(piece);
            }
            if self.added.len() - begun + pieces.len() * (PIECE + size_of::<Piece>()) > self.spare { return Err(Refused::NoMemory); }
            last = end;
        }
        if count == 0 { return Ok(0); }
        if len > most { return Err(why); }
        if !self.prepared(pieces.len()) { return Err(Refused::NoMemory); }
        let moved = len as isize - self.len as isize;
        let old = self.swap(first, last, &pieces).ok_or(Refused::NoMemory)?;
        if !typing { self.close_group(); }
        for (mark, (was, now)) in self.marks.iter_mut().zip(marks) { *mark = now.unwrap_or((was as isize + moved) as usize); }
        self.record(Change { at: first, old, new: pieces }, spots.map(|spots| if spots.is_empty() { vec![Spot::at(first)] } else { spots }), typing);
        Ok(count)
    }

    // Makes the changes of `group` again, or takes them back; whether there was memory for it.
    fn apply(&mut self, group: &Group, forward: bool) -> bool {
        let coming = |change: &Change| (if forward { &change.new } else { &change.old }).len() + 2;
        if !self.prepared(group.changes.iter().map(coming).sum()) { return false; }
        let mut one = |change: &Change, forward: bool| {
            let (gone, new) = if forward { (&change.old, &change.new) } else { (&change.new, &change.old) };
            self.swap(change.at, change.at + length(gone), new).is_some()
        };
        let count = group.changes.len();
        let turn = |done: usize, forward: bool| if forward { done } else { count - 1 - done };
        for done in 0..count {
            if one(&group.changes[turn(done, forward)], forward) { continue; }
            // Those made are taken back.
            for done in (0..done).rev() { one(&group.changes[turn(done, forward)], !forward); }
            return false;
        }
        true
    }

    /// The changes from here on, until it is called with false, are undone as one (257-APP-0317), if there is memory for that;
    /// `spots` are the cursors now.
    pub fn together(&mut self, on: bool, spots: Vec<Spot>) {
        self.close_group();
        if !on { self.gather(spots); self.together = None; return; }
        let mut pieces = Vec::new();
        self.together = pieces.try_reserve_exact(self.pieces.len()).is_ok().then(|| {
            pieces.extend_from_slice(&self.pieces);
            Together { pieces, before: spots, depth: self.undo.len(), low: self.undo.len(), stores: self.stores, form: self.form }
        });
    }
    /// How many changes there are that `gather` makes one of.
    pub fn apart(&self) -> usize { self.together.as_ref().map_or(0, |mark| self.undo.len().saturating_sub(mark.depth)) }
    /// Makes one change of those since `together`: the memory of each is free then.
    pub fn gather(&mut self, spots: Vec<Spot>) {
        self.close_group();
        let Some(mark) = &self.together else { return };
        // Undone further back, or laid out anew: those before stay as they are.
        if mark.low < mark.depth || mark.stores != self.stores { return self.together(true, spots); }
        let depth = mark.depth;
        if self.undo.len() <= depth + 1 { if self.undo.len() > depth { let before = mark.before.clone(); self.undone_at(before, spots); } return; }
        let same = mark.pieces.iter().zip(&self.pieces).take_while(|(one, two)| one == two).count();
        let tail = mark.pieces[same..].iter().rev().zip(self.pieces[same..].iter().rev()).take_while(|(one, two)| one == two).count();
        let at = length(&self.pieces[..same]);
        let (old, new) = (&mark.pieces[same..mark.pieces.len() - tail], &self.pieces[same..self.pieces.len() - tail]);
        let mut change = Change { at, old: Vec::new(), new: Vec::new() };
        if change.old.try_reserve_exact(old.len()).is_err() || change.new.try_reserve_exact(new.len()).is_err() { return; }
        change.old.extend_from_slice(old);
        change.new.extend_from_slice(new);
        let (before, form) = (mark.before.clone(), (mark.form != self.form).then_some([mark.form, self.form]));
        let same = self.undo[depth..].iter().all(|group| group.same);
        if self.saved > depth { self.saved = if self.saved == self.undo.len() { depth + 1 } else { usize::MAX }; }
        self.undo.truncate(depth);
        self.undo.push(Group { changes: vec![change], before, after: spots, typing: false, form, same });
    }

    /// Whether there is a group to undo, or with `forward` to make again.
    pub fn undoable(&self, forward: bool) -> bool { !if forward { &self.redo } else { &self.undo }.is_empty() }

    /// Undoes the last group; returns where the cursors go.
    pub fn undo(&mut self) -> Option<Vec<Spot>> {
        self.close_group();
        let group = self.undo.pop()?;
        if !self.apply(&group, false) { self.undo.push(group); return None; }
        if let Some([before, _]) = group.form { (self.form, self.version) = (before, self.version + 1); }
        let cursors = group.before.clone();
        self.redo.push(group);
        if let Some(together) = &mut self.together { together.low = together.low.min(self.undo.len()); }
        Some(cursors)
    }

    /// Redoes the last undone group; returns where the cursors go.
    pub fn redo(&mut self) -> Option<Vec<Spot>> {
        let group = self.redo.pop()?;
        if !self.apply(&group, true) { self.redo.push(group); return None; }
        if let Some([_, after]) = group.form { (self.form, self.version) = (after, self.version + 1); }
        let cursors = group.after.clone();
        self.undo.push(group);
        Some(cursors)
    }

    /// Gives up what could be undone, for its memory; false when there is none even for that.
    pub fn forget(&mut self) -> bool {
        self.stores += 1;
        if self.windowed() {
            // Of what was added only that which is in the text stays, unless the text has some of it many times.
            let shown = self.shown();
            if shown < self.added.len() {
                let mut kept = Vec::new();
                if kept.try_reserve_exact(shown).is_err() { return false; }
                for piece in self.pieces.iter_mut().filter(|piece| piece.added()) {
                    let start = kept.len() as u32 | ADDED;
                    kept.extend_from_slice(self.added.part(piece.from(), piece.to(), &mut []));
                    piece.start = start;
                }
                self.added = Store::memory(kept);
            }
        } else {
            let Ok(text) = self.taken(0, self.len) else { return false };
            (self.original, self.added) = (Store::memory(text), Store::memory(Vec::new()));
            self.begin();
        }
        self.saved = if self.modified() { usize::MAX } else { 0 };
        (self.undo, self.redo, self.open_group) = (Vec::new(), Vec::new(), false);
        true
    }

    /// Before a new file takes the place of the one that the text stays in: what can be undone and is not in the text is read
    /// from it. False when that is more than memory has, or than may be taken: then it must be forgotten.
    pub fn keep(&mut self) -> bool {
        if !self.windowed() { return true; }
        let own = self.lying();
        // What lies in the file and not in the text, each stretch once.
        let mut apart: Vec<(usize, usize)> = Vec::new();
        for piece in self.undo.iter().chain(&self.redo).flat_map(|group| &group.changes).flat_map(|change| change.old.iter().chain(&change.new)).filter(|piece| !piece.added()) {
            for (from, to, inside) in shared(&own, piece.from(), piece.to()) { if inside.is_none() { if !room(&mut apart, 1) { return false; } apart.push((from, to)); } }
        }
        if apart.is_empty() { return true; }
        apart.sort_unstable();
        apart.dedup_by(|next, last| { let over = next.0 <= last.1; if over { last.1 = last.1.max(next.1); } over });
        if apart.iter().map(|(from, to)| to - from).sum::<usize>() > KEPT.min(self.spare) { return false; }
        let (begun, mut copies, mut block) = (self.added.len(), Vec::with_capacity(apart.len()), vec![0; 16 << 10]);
        for (from, to) in apart {
            copies.push((from, to, self.added.len()));
            for at in (from..to).step_by(block.len()) {
                let part = &mut block[..(to - at).min(16 << 10)];
                self.original.read(at, part);
                if !self.added.append(part) { self.added.truncate(begun); return false; }
            }
        }
        for change in self.undo.iter_mut().chain(&mut self.redo).flat_map(|group| &mut group.changes) {
            for pieces in [&mut change.old, &mut change.new] {
                if !pieces.iter().any(|piece| !piece.added() && shared(&copies, piece.from(), piece.to()).any(|(.., inside)| inside.is_some())) { continue; }
                let mut now = Vec::new();
                for piece in pieces.drain(..) {
                    if piece.added() { push(&mut now, piece); continue; }
                    for (from, to, inside) in shared(&copies, piece.from(), piece.to()) { push(&mut now, Piece { start: inside.map_or(from as u32, |at| at as u32 | ADDED), len: (to - from) as u32 }); }
                }
                *pieces = now;
            }
        }
        true
    }
    // Which stretches of its file are in the text: from where to where, and where in the text they begin.
    fn lying(&self) -> Vec<(usize, usize, usize)> {
        let mut own: Vec<(usize, usize, usize)> = self.pieces.iter().zip(&self.starts).filter(|(piece, _)| !piece.added()).map(|(piece, start)| (piece.from(), piece.to(), start.at as usize)).collect();
        own.sort_unstable();
        own
    }

    /// Gives the bytes of its file to `put` a part at a time, to be written; returns what `written` needs of them. An error is
    /// what `put` could not do, or that `told` stopped it, or that the text is `lost`.
    pub fn write(&self, put: &mut dyn FnMut(usize, &[u8]) -> Result<(), String>, told: &mut dyn FnMut(usize, usize) -> bool) -> Result<Ends, String> {
        const PART: usize = 1 << 20;
        let because = |why: Refused| String::from(why.text());
        if !self.form.same() {
            let mut at = 0;
            self.encoded(&mut |part| { put(at, part)?; at += part.len(); Ok(()) }, &mut |done| self.len <= PART || told(done, self.len))?;
            return Ok(Ends::new());
        }
        let (mut ends, mut part) = (Ends::new(), Vec::new());
        part.try_reserve_exact(PART.min(self.len)).map_err(|_| because(Refused::NoMemory))?;
        part.resize(PART.min(self.len), 0);
        for at in (0..self.len).step_by(PART) {
            // What is done at once is not told of: the keys pressed meanwhile are the text's.
            if self.len > PART && !told(at, self.len) { return Err(String::from("stopped")); }
            let got = self.read(at, &mut part);
            if self.lost() { return Err(because(Refused::Lost)); }
            if !ends.add(&part[..got]) { return Err(because(Refused::NoMemory)); }
            put(at, &part[..got])?;
        }
        if self.len > PART { told(self.len, self.len); }
        // What was read is worth something only if the file was the same all the time.
        if self.original.gone() { return Err(because(Refused::Lost)); }
        self.original.rest();
        Ok(ends)
    }
    /// Its file is gone, and what stayed in it.
    pub fn lose(&mut self) { self.original.lose(); }
    /// The text is now in `file`, written with `write` after a `keep`; what stayed in the old one is there.
    pub fn written(&mut self, file: Box<dyn Origin>, ends: Ends) {
        let own = self.lying();
        for change in self.undo.iter_mut().chain(&mut self.redo).flat_map(|group| &mut group.changes) {
            for pieces in [&mut change.old, &mut change.new] {
                if pieces.iter().all(|piece| piece.added()) { continue; }
                let mut now = Vec::new();
                for piece in pieces.drain(..) {
                    if piece.added() { push(&mut now, piece); continue; }
                    for (from, to, inside) in shared(&own, piece.from(), piece.to()) { push(&mut now, Piece { start: inside.unwrap_or(from) as u32, len: (to - from) as u32 }); }
                }
                *pieces = now;
            }
        }
        self.original.moved(file, ends);
        self.stores += 1;
        self.begin();
    }

    /// The text differs from what was last saved (or loaded).
    pub fn modified(&self) -> bool {
        if self.saved == usize::MAX { return true; }
        let depth = self.undo.len();
        let since = if self.saved <= depth { &self.undo[self.saved..] } else { &self.redo[(self.redo.len() + depth).saturating_sub(self.saved)..] };
        since.iter().any(|group| !group.same)
    }
    pub fn mark_saved(&mut self) { self.close_group(); self.saved = self.undo.len(); }
    /// Its file is gone: no undo leads back to what is saved.
    pub fn unsaved(&mut self) { self.saved = usize::MAX; }

    /// The line ending the text uses: CRLF if its first line ends so.
    pub fn crlf(&self) -> bool { self.ends > 0 && self.line_start(1) >= 2 && self.byte(self.line_start(1) - 2) == Some(b'\r') }

    /// The character at `at` and its length; an invalid byte is U+FFFD of length 1.
    pub fn char_at(&self, at: usize) -> Option<(char, usize)> {
        if at >= self.len { return None; }
        let mut bytes = [0; 4];
        let got = self.read(at, &mut bytes);
        Some(decode(&bytes[..got], 0))
    }

    /// The start of the character before `at` (an invalid byte is a character of its own).
    pub fn previous(&self, at: usize) -> usize {
        if at == 0 { return 0; }
        for back in (2..=4.min(at)).rev() {
            let mut bytes = [0; 4];
            self.read(at - back, &mut bytes[..back]);
            if core::str::from_utf8(&bytes[..back]).is_ok_and(|s| s.chars().count() == 1) { return at - back; }
        }
        at - 1
    }

    /// The first place from `at` on that has the bytes `wanted`.
    pub fn find(&self, wanted: &[u8], mut at: usize) -> Option<usize> {
        let &first = wanted.first()?;
        let mut block = [0; CHUNK];
        while at + wanted.len() <= self.len {
            let got = self.read(at, &mut block);
            let part = &block[..got];
            for (ahead, _) in part.iter().enumerate().filter(|(_, &b)| b == first) {
                let (seen, rest) = wanted.split_at(wanted.len().min(got - ahead));
                if part[ahead..].starts_with(seen) && self.has(at + ahead + seen.len(), rest) { return Some(at + ahead); }
            }
            at += got.max(1);
        }
        None
    }
    /// Whether these bytes are the whole text.
    pub fn is(&self, text: &[u8]) -> bool { self.len == text.len() && self.has(0, text) }
    // Whether the bytes at `at` are these.
    fn has(&self, mut at: usize, mut wanted: &[u8]) -> bool {
        let mut block = [0; CHUNK];
        while !wanted.is_empty() {
            let (now, rest) = wanted.split_at(wanted.len().min(CHUNK));
            if self.read(at, &mut block[..now.len()]) < now.len() || block[..now.len()] != *now { return false; }
            at += now.len();
            wanted = rest;
        }
        true
    }

    /// The start of the character after the one at `at`.
    pub fn next(&self, at: usize) -> usize { self.char_at(at).map_or(self.len, |(_, len)| at + len) }
}

/// A character of `text` at `at` and its length; an invalid byte is U+FFFD of length 1.
pub fn decode(text: &[u8], at: usize) -> (char, usize) {
    let lead = text[at];
    let need = match lead { 0x00..=0x7F => return (lead as char, 1), 0xC2..=0xDF => 1, 0xE0..=0xEF => 2, 0xF0..=0xF4 => 3, _ => return ('\u{FFFD}', 1) };
    match text.get(at..at + need + 1).and_then(|s| core::str::from_utf8(s).ok()).and_then(|s| s.chars().next()) { Some(c) => (c, need + 1), None => ('\u{FFFD}', 1) }
}
