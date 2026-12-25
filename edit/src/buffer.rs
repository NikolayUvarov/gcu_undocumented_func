//! The text of the editor: a piece table over the original file (never changed) and an append buffer, with the start
//! of every line kept up to date, and undo/redo of grouped changes. Bytes are kept as they are: line endings (LF or
//! CRLF) and invalid UTF-8 survive a save byte for byte. A change that memory does not allow is refused (257-APP-0286).
use alloc::vec;
use alloc::vec::Vec;

/// The largest text the editor opens.
pub const LIMIT: usize = 8 << 20;
// With more places than this a replacement of them all is written as one new stretch of text.
const PLACES: usize = 512;

/// Why a change was not made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { ReadOnly, TooLarge, NoMemory, Stopped }

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Refused::ReadOnly => "READ-ONLY: this file cannot be changed here (Shift+F2 saves a copy where you may write)",
            Refused::TooLarge => "The text would be larger than 8 MiB",
            Refused::NoMemory => "There is no memory for this change (F8 closes a file)",
            Refused::Stopped => "Stopped: nothing was changed",
        }
    }
}

// A stretch of bytes of the original (`start` below ADDED) or of the append buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece { start: u32, len: u32 }
const ADDED: u32 = 1 << 31;

/// One change: the pieces that were at a position, and those that are there after it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Change { at: usize, old: Vec<Piece>, new: Vec<Piece> }

/// A group of changes undone together, with the cursor before and after.
#[derive(Clone, Debug, Default)]
struct Group { changes: Vec<Change>, before: Vec<Spot>, after: Vec<Spot>, typing: bool }

/// A cursor: its place, the other end of its selection, the display column that going up and down keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spot { pub cursor: usize, pub anchor: Option<usize>, pub goal: Option<usize> }

impl Spot {
    pub fn at(cursor: usize) -> Self { Self { cursor, anchor: None, goal: None } }
    /// What is selected at it, from where to where.
    pub fn range(&self) -> (usize, usize) { let anchor = self.anchor.unwrap_or(self.cursor); (anchor.min(self.cursor), anchor.max(self.cursor)) }
}

pub struct Buffer {
    original: Vec<u8>,
    added: Vec<u8>,
    pieces: Vec<Piece>,
    len: usize,
    lines: Vec<u32>, // byte offset where each line starts; lines[0] == 0
    undo: Vec<Group>,
    redo: Vec<Group>,
    saved: usize, // undo depth at the last save (usize::MAX: never matches)
    open_group: bool,
    changed: usize, // the first line changed since `take_changed` (usize::MAX: none)
    /// Places in the text that stay where they are in it while it changes before and after them (257-APP-0285).
    pub marks: Vec<usize>,
}

fn length(pieces: &[Piece]) -> usize { pieces.iter().map(|piece| piece.len as usize).sum() }
fn newlines(bytes: &[u8]) -> usize { bytes.iter().filter(|&&b| b == b'\n').count() }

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

// Two changes made one after the other as one, if their places meet.
fn merged(one: &Change, two: &Change) -> Option<Change> {
    let (end, gone) = (one.at + length(&one.new), two.at + length(&two.old));
    if two.at > end || gone < one.at { return None; }
    let (mut old, mut new) = (Vec::new(), Vec::new());
    part(&two.old, 0, one.at.saturating_sub(two.at)).chain(one.old.iter().copied()).chain(part(&two.old, end - two.at, usize::MAX)).for_each(|piece| push(&mut old, piece));
    part(&one.new, 0, two.at.saturating_sub(one.at)).chain(two.new.iter().copied()).chain(part(&one.new, gone - one.at, usize::MAX)).for_each(|piece| push(&mut new, piece));
    Some(Change { at: one.at.min(two.at), old, new })
}

// Room for `more` in `list`, and some to spare; false when there is none.
fn room<T>(list: &mut Vec<T>, more: usize) -> bool {
    list.capacity() - list.len() >= more || list.try_reserve_exact(more.max(list.len() / 8).max(64)).is_ok() || list.try_reserve_exact(more).is_ok()
}

impl Buffer {
    pub fn new(original: Vec<u8>) -> Self {
        let len = original.len();
        let pieces = if len > 0 { vec![Piece { start: 0, len: len as u32 }] } else { Vec::new() };
        // Counted first: a table that grows by doubling could take twice the room.
        let mut lines = Vec::with_capacity(1 + newlines(&original));
        lines.push(0);
        lines.extend(original.iter().enumerate().filter(|(_, &b)| b == b'\n').map(|(i, _)| i as u32 + 1));
        Self { original, added: Vec::new(), pieces, len, lines, undo: Vec::new(), redo: Vec::new(), saved: 0, open_group: false, changed: usize::MAX, marks: Vec::new() }
    }

    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn line_count(&self) -> usize { self.lines.len() }
    /// Byte offset of the start of line `line` (0-based; clamped).
    pub fn line_start(&self, line: usize) -> usize { self.lines[line.min(self.lines.len() - 1)] as usize }
    /// Byte offset of the end of line `line`, before its line ending.
    pub fn line_end(&self, line: usize) -> usize {
        let next = if line + 1 < self.lines.len() { self.lines[line + 1] as usize - 1 } else { return self.len };
        if next > self.line_start(line) && self.byte(next - 1) == Some(b'\r') { next - 1 } else { next }
    }
    /// The first line changed since the last call, if any (the highlighter's states after it are stale).
    pub fn take_changed(&mut self) -> Option<usize> {
        let line = core::mem::replace(&mut self.changed, usize::MAX);
        (line != usize::MAX).then_some(line)
    }

    /// The line that holds byte offset `at`.
    pub fn line_of(&self, at: usize) -> usize { self.lines.partition_point(|&start| start as usize <= at) - 1 }

    fn slice(&self, piece: Piece) -> &[u8] {
        let (data, start) = if piece.start & ADDED == 0 { (&self.original, piece.start) } else { (&self.added, piece.start & !ADDED) };
        &data[start as usize..start as usize + piece.len as usize]
    }

    pub fn byte(&self, at: usize) -> Option<u8> {
        let mut offset = 0;
        for &piece in &self.pieces {
            if at < offset + piece.len as usize { return Some(self.slice(piece)[at - offset]); }
            offset += piece.len as usize;
        }
        None
    }

    // The pieces of `start..end`, each with its place in the text.
    fn between(&self, start: usize, end: usize) -> impl Iterator<Item = Piece> + '_ { part(&self.pieces, start, end) }

    /// Bytes `start..end` copied out.
    pub fn bytes(&self, start: usize, end: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(end.min(self.len).saturating_sub(start));
        for piece in self.between(start, end) { out.extend_from_slice(self.slice(piece)); }
        out
    }

    /// Bytes of memory it takes: its text, what is known of its lines and what can be undone.
    pub fn memory(&self) -> usize { self.original.len() + self.added.capacity() + (self.lines.capacity() + 2 * self.pieces.capacity()) * 4 }
    /// Bytes the text itself takes, with the table of its lines.
    pub fn size(&self) -> usize { self.len + self.lines.len() * 4 }
    /// Bytes `forget` would free.
    pub fn history(&self) -> usize { (self.original.len() + self.added.capacity()).saturating_sub(self.len) }

    /// Bytes `start..end`; none when there is no memory for a copy.
    pub fn taken(&self, start: usize, end: usize) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        out.try_reserve_exact(end.min(self.len).saturating_sub(start)).ok()?;
        for piece in self.between(start, end) { out.extend_from_slice(self.slice(piece)); }
        Some(out)
    }
    /// The whole text; none when there is no memory for a copy.
    pub fn copied(&self) -> Option<Vec<u8>> { self.taken(0, self.len) }
    /// The whole text.
    pub fn text(&self) -> Vec<u8> { self.bytes(0, self.len) }

    /// Copies bytes from `at` into `out`; returns how many.
    pub fn read(&self, at: usize, out: &mut [u8]) -> usize {
        let mut done = 0;
        for piece in self.between(at, at + out.len()) { out[done..done + piece.len as usize].copy_from_slice(self.slice(piece)); done += piece.len as usize; }
        done
    }

    // Index of the piece that begins at `at`, splitting one so that a boundary falls there.
    fn split(&mut self, at: usize) -> usize {
        let mut offset = 0;
        for i in 0..self.pieces.len() {
            let piece = self.pieces[i];
            if at == offset { return i; }
            if at < offset + piece.len as usize {
                let inside = (at - offset) as u32;
                self.pieces[i].len = inside;
                self.pieces.insert(i + 1, Piece { start: piece.start + inside, len: piece.len - inside });
                return i + 1;
            }
            offset += piece.len as usize;
        }
        self.pieces.len()
    }

    // Two pieces that lie one after the other in their store become one: typing at the end of the last added piece extends it.
    fn join(&mut self, index: usize) {
        if index == 0 || index >= self.pieces.len() { return; }
        let (left, right) = (self.pieces[index - 1], self.pieces[index]);
        if left.start + left.len == right.start { self.pieces[index - 1].len += right.len; self.pieces.remove(index); }
    }

    // Room in the tables for `pieces` more pieces that hold `lines` line ends.
    fn prepared(&mut self, pieces: usize, lines: usize) -> bool { room(&mut self.pieces, pieces + 2) && room(&mut self.lines, lines) }

    // `new` in place of the bytes `at..end`; returns the pieces that were there. The room for it is `prepared`.
    fn swap(&mut self, at: usize, end: usize, new: &[Piece]) -> Vec<Piece> {
        let (first, last) = (self.split(at), self.split(end));
        let old: Vec<Piece> = self.pieces.splice(first..last, new.iter().copied()).collect();
        self.join(first + new.len());
        self.join(first);
        let len = length(new);
        self.len = self.len - (end - at) + len;
        // The lines that began in what went make way for those that begin in what came; the later ones move.
        let line = self.line_of(at);
        self.changed = self.changed.min(line);
        let (from, to) = (line + 1, self.lines.partition_point(|&start| start as usize <= end));
        let count: usize = new.iter().map(|&piece| newlines(self.slice(piece))).sum();
        let mut lines = core::mem::take(&mut self.lines);
        let before = lines.len();
        let tail = before - to;
        if from + count + tail > before { lines.resize(from + count + tail, 0); }
        lines.copy_within(to..before, from + count);
        lines.truncate(from + count + tail);
        for start in &mut lines[from + count..] { *start = (*start as usize + len - (end - at)) as u32; }
        let (mut offset, mut index) = (at, from);
        for &piece in new {
            for (i, _) in self.slice(piece).iter().enumerate().filter(|(_, &b)| b == b'\n') { lines[index] = (offset + i + 1) as u32; index += 1; }
            offset += piece.len as usize;
        }
        self.lines = lines;
        let mut marks = core::mem::take(&mut self.marks);
        for mark in &mut marks {
            if *mark > end { *mark = *mark - (end - at) + len; continue; }
            *mark = (*mark).min(at + len);
            while *mark > at && self.byte(*mark).is_some_and(|b| b & 0xC0 == 0x80) { *mark -= 1; }
        }
        self.marks = marks;
        old
    }

    // `data` at the end of the append buffer; none when there is no memory for it.
    fn append(&mut self, data: &[u8]) -> Option<Piece> {
        if self.added.len() + data.len() >= ADDED as usize || !room(&mut self.added, data.len()) { return None; }
        let start = self.added.len() as u32 | ADDED;
        self.added.extend_from_slice(data);
        Some(Piece { start, len: data.len() as u32 })
    }

    // Puts `data` in place of `start..end` as one change; with `typing` it joins the changes of the keys before it.
    fn change(&mut self, start: usize, end: usize, data: &[u8], cursor: [usize; 2], typing: bool) -> Result<(), Refused> {
        if self.len - (end - start) + data.len() > LIMIT { return Err(Refused::TooLarge); }
        if !self.prepared(1, newlines(data)) { return Err(Refused::NoMemory); }
        let new = if data.is_empty() { Vec::new() } else { vec![self.append(data).ok_or(Refused::NoMemory)?] };
        let old = self.swap(start, end, &new);
        self.record(Change { at: start, old, new }, cursor.map(|at| vec![Spot::at(at)]), typing);
        Ok(())
    }

    fn record(&mut self, change: Change, [before, after]: [Vec<Spot>; 2], typing: bool) {
        self.redo.clear();
        match self.undo.last_mut().filter(|group| typing && self.open_group && group.typing) {
            Some(group) => {
                group.after = after;
                // A letter after a letter, at one cursor or at several: one longer change.
                match group.changes.last_mut() { Some(last) => match merged(last, &change) { Some(one) => *last = one, None => group.changes.push(change) }, None => group.changes.push(change) }
            }
            None => {
                if self.saved > self.undo.len() { self.saved = usize::MAX; }
                self.undo.push(Group { changes: vec![change], before, after, typing });
            }
        }
        self.open_group = typing;
    }

    /// Where the cursors go when the last change is undone, and when it is made again.
    pub fn undone_at(&mut self, before: Vec<Spot>, after: Vec<Spot>) { if let Some(group) = self.undo.last_mut() { (group.before, group.after) = (before, after); } }

    /// Ends the current typing group: the next change is undone separately.
    pub fn close_group(&mut self) { self.open_group = false; }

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

    /// Replaces every place that `next` gives as one change for undo; returns how many. `text` is the part of the text from
    /// `base` that holds them all; `next` gives the bytes of one place after another, in increasing order, and appends to its
    /// argument what comes there instead.
    pub fn replace_all(&mut self, text: &[u8], base: usize, next: &mut dyn FnMut(&mut Vec<u8>) -> Result<Option<(usize, usize)>, Refused>) -> Result<usize, Refused> {
        self.replace_places(text, base, next, [Vec::new(), Vec::new()], false)
    }

    /// The same, with where the cursors stand before and after (at the first place if that is not said); with `typing` it
    /// joins the changes of the keys before it (257-APP-0308).
    pub fn replace_places(&mut self, text: &[u8], base: usize, next: &mut dyn FnMut(&mut Vec<u8>) -> Result<Option<(usize, usize)>, Refused>, spots: [Vec<Spot>; 2], typing: bool) -> Result<usize, Refused> {
        let begun = self.added.len();
        let result = self.replaced(text, base, next, spots, typing);
        if result.is_err() { self.added.truncate(begun); }
        result
    }

    fn replaced(&mut self, text: &[u8], base: usize, next: &mut dyn FnMut(&mut Vec<u8>) -> Result<Option<(usize, usize)>, Refused>, spots: [Vec<Spot>; 2], typing: bool) -> Result<usize, Refused> {
        let mut places: Vec<(usize, usize, Piece)> = Vec::new(); // the first ones, and what came to each
        let mut whole: Option<u32> = None; // where the new stretch begins, once there are too many places for a piece each
        let (mut count, mut first, mut last, mut len) = (0, 0, 0, self.len);
        let mut marks: Vec<(usize, Option<usize>)> = self.marks.iter().map(|&mark| (mark, None)).collect();
        let mut new = Vec::new();
        loop {
            new.clear();
            let Some((start, end)) = next(&mut new)? else { break };
            if count == 0 { (first, last) = (start, start); }
            // How far the places before this one moved what follows them.
            let moved = len as isize - self.len as isize;
            let began = (start as isize + moved) as usize;
            for (mark, now) in marks.iter_mut().filter(|(_, now)| now.is_none()) {
                if *mark <= start { *now = Some((*mark as isize + moved) as usize); } else if *mark < end { *now = Some(began); }
            }
            len = len - (end - start) + new.len();
            // Those to come may still make it shorter, but not by more than there is.
            if len > LIMIT + (self.len - end) { return Err(Refused::TooLarge); }
            count += 1;
            if whole.is_none() && places.len() == PLACES {
                let begin = self.added.len() as u32 | ADDED;
                let mut done = first;
                for &(start, end, piece) in &places {
                    self.append(&text[done - base..start - base]).ok_or(Refused::NoMemory)?;
                    let from = (piece.start & !ADDED) as usize;
                    if !room(&mut self.added, piece.len as usize) { return Err(Refused::NoMemory); }
                    self.added.extend_from_within(from..from + piece.len as usize);
                    done = end;
                }
                whole = Some(begin);
            }
            if whole.is_some() {
                self.append(&text[last - base..start - base]).and_then(|_| self.append(&new)).ok_or(Refused::NoMemory)?;
            } else {
                // The same as the place before got: kept once.
                let piece = match places.last() { Some(&(_, _, piece)) if self.slice(piece) == &new[..] => piece, _ => self.append(&new).ok_or(Refused::NoMemory)? };
                places.push((start, end, piece));
            }
            last = end;
        }
        if count == 0 { return Ok(0); }
        if len > LIMIT { return Err(Refused::TooLarge); }
        let mut pieces = Vec::new();
        match whole {
            Some(begin) => pieces.extend(Some(Piece { start: begin, len: (self.added.len() as u32 | ADDED) - begin }).filter(|piece| piece.len > 0)),
            None => {
                let mut done = first;
                for &(start, end, piece) in &places {
                    self.between(done, start).chain([piece]).for_each(|piece| push(&mut pieces, piece));
                    done = end;
                }
            }
        }
        let lines = pieces.iter().map(|&piece| newlines(self.slice(piece))).sum::<usize>().saturating_sub(self.line_of(last) - self.line_of(first));
        if !self.prepared(pieces.len(), lines) { return Err(Refused::NoMemory); }
        if !typing { self.close_group(); }
        let moved = len as isize - self.len as isize;
        let old = self.swap(first, last, &pieces);
        for (mark, (was, now)) in self.marks.iter_mut().zip(marks) { *mark = now.unwrap_or((was as isize + moved) as usize); }
        self.record(Change { at: first, old, new: pieces }, spots.map(|spots| if spots.is_empty() { vec![Spot::at(first)] } else { spots }), typing);
        Ok(count)
    }

    // Makes the changes of `group` again, or takes them back; whether there was memory for it.
    fn apply(&mut self, group: &Group, forward: bool) -> bool {
        let coming = |change: &Change| if forward { change.new.clone() } else { change.old.clone() };
        let (pieces, lines) = group.changes.iter().map(coming).fold((0, 0), |(pieces, lines), new| (pieces + new.len() + 2, lines + new.iter().map(|&piece| newlines(self.slice(piece))).sum::<usize>()));
        if !self.prepared(pieces, lines) { return false; }
        let mut one = |change: &Change| if forward { self.swap(change.at, change.at + length(&change.old), &change.new) } else { self.swap(change.at, change.at + length(&change.new), &change.old) };
        if forward { for change in &group.changes { one(change); } } else { for change in group.changes.iter().rev() { one(change); } }
        true
    }

    /// Whether there is a group to undo, or with `forward` to make again.
    pub fn undoable(&self, forward: bool) -> bool { !if forward { &self.redo } else { &self.undo }.is_empty() }

    /// Undoes the last group; returns where the cursors go.
    pub fn undo(&mut self) -> Option<Vec<Spot>> {
        self.close_group();
        let group = self.undo.pop()?;
        if !self.apply(&group, false) { self.undo.push(group); return None; }
        let cursors = group.before.clone();
        self.redo.push(group);
        Some(cursors)
    }

    /// Redoes the last undone group; returns where the cursors go.
    pub fn redo(&mut self) -> Option<Vec<Spot>> {
        let group = self.redo.pop()?;
        if !self.apply(&group, true) { self.redo.push(group); return None; }
        let cursors = group.after.clone();
        self.undo.push(group);
        Some(cursors)
    }

    /// Gives up what could be undone, for its memory; false when there is none even for that.
    pub fn forget(&mut self) -> bool {
        let Some(text) = self.copied() else { return false };
        self.saved = if self.modified() { usize::MAX } else { 0 };
        (self.undo, self.redo, self.open_group) = (Vec::new(), Vec::new(), false);
        self.pieces = if text.is_empty() { Vec::new() } else { vec![Piece { start: 0, len: text.len() as u32 }] };
        (self.original, self.added) = (text, Vec::new());
        true
    }

    /// The text differs from what was last saved (or loaded).
    pub fn modified(&self) -> bool { self.saved != self.undo.len() }
    pub fn mark_saved(&mut self) { self.close_group(); self.saved = self.undo.len(); }

    /// The line ending the text uses: CRLF if its first line ends so.
    pub fn crlf(&self) -> bool { self.lines.len() > 1 && self.lines[1] >= 2 && self.byte(self.lines[1] as usize - 2) == Some(b'\r') }

    /// The character at `at` and its length; an invalid byte is U+FFFD of length 1.
    pub fn char_at(&self, at: usize) -> Option<(char, usize)> {
        if at >= self.len { return None; }
        let bytes = self.bytes(at, at + 4);
        Some(decode(&bytes, 0))
    }

    /// The start of the character before `at` (an invalid byte is a character of its own).
    pub fn previous(&self, at: usize) -> usize {
        if at == 0 { return 0; }
        for back in (2..=4.min(at)).rev() {
            let bytes = self.bytes(at - back, at);
            if core::str::from_utf8(&bytes).is_ok_and(|s| s.chars().count() == 1) { return at - back; }
        }
        at - 1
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
