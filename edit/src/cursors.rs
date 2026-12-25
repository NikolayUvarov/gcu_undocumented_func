//! More than one cursor in a file (257-APP-0308): a block of columns, and cursors at any places. A key moves them all, and
//! what is typed or deleted is done at each, as one change for undo.
use crate::buffer::{decode, Refused, Spot, LIMIT};
use crate::document::{is_word, Changed, Document};
use alloc::vec::Vec;

/// The most cursors a file has at once: more places are changed by a replacement.
pub const MOST: usize = 512;

/// A block of columns: the line and the display column where it was begun, and those it goes to. It is there for as long as
/// nothing else moves the cursors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block { pub from: (usize, usize), pub to: (usize, usize), left: Left }
// The cursors and the text it left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Left { spot: Spot, count: usize, len: usize }

/// What one cursor puts in place of a part of the text: from where to where, what, and how far before its end the cursor
/// stands then, or that it is selected.
pub struct Put { pub range: (usize, usize), pub new: Vec<u8>, pub back: Option<usize> }

impl Document {
    /// This cursor with the other end of its selection.
    pub fn spot(&self) -> Spot { Spot { cursor: self.cursor, anchor: self.anchor, goal: self.goal } }
    pub fn stand_at(&mut self, spot: Spot) { (self.cursor, self.anchor, self.goal) = (spot.cursor, spot.anchor, spot.goal); }
    /// All of them, the one that the screen follows first.
    pub fn spots(&self) -> Vec<Spot> { core::iter::once(self.spot()).chain(self.more.iter().copied()).collect() }
    pub fn stand_all(&mut self, spots: &[Spot]) {
        if let Some((&own, more)) = spots.split_first() { self.stand_at(own); self.more = more.to_vec(); }
    }
    pub fn several(&self) -> bool { !self.more.is_empty() }
    /// One cursor again, the one that the screen follows, with what is selected at it.
    pub fn alone(&mut self) { self.more = Vec::new(); self.block = None; self.buffer.close_group(); }
    /// The one cursor goes to `at`.
    pub fn go(&mut self, at: usize) { self.alone(); self.move_to(at, false); }

    /// Moves every cursor as `step` moves one.
    pub fn each(&mut self, step: &mut dyn FnMut(&mut Document)) {
        step(self);
        if self.more.is_empty() { return; }
        let (own, mut more) = (self.spot(), core::mem::take(&mut self.more));
        for spot in &mut more { self.stand_at(*spot); step(self); *spot = self.spot(); }
        self.stand_at(own);
        self.more = more;
        self.stand_all(&settled(self.spots()));
    }

    /// One more cursor, or a selection, at which the screen stays; one that is there already goes, unless it is the only one.
    /// False when there are as many as there may be.
    pub fn add(&mut self, spot: Spot) -> bool {
        self.buffer.close_group();
        if let Some(index) = self.more.iter().position(|other| other.range() == spot.range()) { self.more.remove(index); return true; }
        if self.spot().range() == spot.range() {
            if let Some(last) = self.more.pop() { self.stand_at(last); }
            return true;
        }
        if self.more.len() + 1 >= MOST { return false; }
        self.more.push(self.spot());
        self.stand_at(spot);
        self.stand_all(&settled(self.spots()));
        true
    }

    /// The block of columns the cursors are, if nothing else moved them.
    pub fn block(&self) -> Option<Block> { self.block.filter(|block| block.left == self.traces()) }
    fn traces(&self) -> Left { Left { spot: self.spot(), count: self.more.len(), len: self.buffer.len() } }

    /// Selects the columns between `from` and `to`, each a line and a display column, in the lines from the one to the other;
    /// lines that end before the block are passed over. False when it is cut at as many lines as there may be cursors.
    pub fn select_block(&mut self, from: (usize, usize), mut to: (usize, usize), tab: usize) -> bool {
        let last = self.buffer.line_count() - 1;
        let from = (from.0.min(last), from.1);
        let whole = to.0.min(last);
        to.0 = whole.clamp(from.0.saturating_sub(MOST - 1), from.0 + MOST - 1);
        let near = from.1.min(to.1);
        let spot = |line: usize| { let (anchor, cursor) = (self.offset_at(line, from.1, tab), self.offset_at(line, to.1, tab)); Spot { cursor, anchor: (anchor != cursor).then_some(anchor), goal: None } };
        // From the line it goes to back to the one it was begun in: the screen follows the first.
        let count = from.0.abs_diff(to.0) + 1;
        let lines = (0..count).map(|back| if to.0 < from.0 { to.0 + back } else { to.0 - back });
        let mut spots: Vec<Spot> = lines.filter(|&line| self.column_of(self.buffer.line_end(line), tab) >= near).map(spot).collect();
        if spots.is_empty() { spots.push(spot(to.0)); }
        self.buffer.close_group();
        self.stand_all(&spots);
        self.block = Some(Block { from, to, left: self.traces() });
        to.0 == whole
    }
    /// The display column the longest line of a block ends at.
    fn widest(&self, block: &Block, tab: usize) -> usize {
        (block.from.0.min(block.to.0)..=block.from.0.max(block.to.0)).map(|line| self.column_of(self.buffer.line_end(line), tab)).max().unwrap_or(0)
    }
    /// The block, or one begun at the cursor, `lines` further down or up and `columns` further right or left; `end` puts its
    /// edge at the start of the lines or at their ends.
    pub fn stretch(&mut self, lines: isize, columns: isize, end: Option<bool>, tab: usize) -> bool {
        let block = self.block().unwrap_or_else(|| {
            let at = |at: usize| (self.buffer.line_of(at), self.column_of(at, tab));
            Block { from: at(self.anchor.unwrap_or(self.cursor)), to: at(self.cursor), left: Left::default() }
        });
        let last = self.buffer.line_count() as isize - 1;
        let line = (block.to.0 as isize + lines).clamp(0, last) as usize;
        let column = match end {
            Some(false) => 0,
            Some(true) => usize::MAX,
            // Not past the longest line: one step there would show nothing.
            None if columns != 0 => { let widest = self.widest(&block, tab).max(block.from.1.min(block.to.1)); (block.to.1.min(widest) as isize + columns).clamp(0, widest as isize) as usize }
            None => block.to.1,
        };
        self.select_block(block.from, (line, column), tab)
    }

    /// Each line of the selections as a selection of its own; false when there are more than there may be.
    pub fn by_lines(&mut self) -> bool {
        self.buffer.close_group();
        let mut spots: Vec<Spot> = Vec::new();
        let mut all = self.spots();
        all.sort_by_key(Spot::range);
        for spot in all {
            let (start, end) = spot.range();
            for line in self.buffer.line_of(start)..=self.buffer.line_of(end) {
                let (from, to) = (self.buffer.line_start(line).max(start), self.buffer.line_end(line).min(end));
                // The line at whose start the selection ends has nothing of it.
                if start < end && from >= end { continue; }
                if spots.len() == MOST { self.stand_all(&spots); return false; }
                spots.push(Spot { cursor: to, anchor: (from < to).then_some(from), goal: None });
            }
        }
        self.stand_all(&spots);
        true
    }

    /// Selects the word at the cursor, or with something selected also the next place in the text that has the same, with
    /// `all` every one of them. Returns how many places were added, or none when there are more than there may be.
    pub fn alike(&mut self, all: bool) -> Result<Option<usize>, Refused> {
        if self.selection().is_none() {
            let Some((start, end)) = self.word() else { return Ok(Some(0)) };
            self.select(start, end);
            self.by_word = self.buffer.bytes(start, end);
            if !all { return Ok(Some(1)); }
        }
        let Some((start, end)) = self.selection() else { return Ok(Some(0)) };
        let text = self.buffer.copied().ok_or(Refused::NoMemory)?;
        let wanted = &text[start..end];
        // A word taken by this command is looked for whole.
        let within = |start: usize, end: usize| (start > 0 && is_word(decode(&text, previous(&text, start)).0)) || (end < text.len() && is_word(decode(&text, end).0));
        let whole = self.by_word == wanted && !within(start, end);
        let mut taken: Vec<(usize, usize)> = self.spots().iter().map(Spot::range).collect();
        taken.sort_unstable();
        let (mut at, mut round, mut added) = (end, false, 0);
        // Once round the text from the selection, without the places that are selected.
        loop {
            let Some(found) = find(&text, wanted, at).filter(|&found| !round || found < start) else {
                if round { return Ok(Some(added)); }
                (at, round) = (0, true);
                continue;
            };
            at = found + wanted.len();
            // Taken together the selections lie apart, so the one before the place and the one at it are all that can be in it.
            let index = taken.partition_point(|&(_, end)| end <= found);
            if taken.get(index).is_some_and(|&(from, _)| from < at) { continue; }
            if whole && within(found, at) { continue; }
            if self.more.len() + 1 >= MOST { return Ok(None); }
            taken.insert(index, (found, at));
            let own = self.spot();
            self.more.push(if all { Spot { cursor: at, anchor: Some(found), goal: None } } else { own });
            added += 1;
            if !all { self.buffer.close_group(); self.stand_at(Spot { cursor: at, anchor: Some(found), goal: None }); return Ok(Some(added)); }
        }
    }

    /// Does at every cursor what `put` says of one, given their number in the order of the text, as one change for undo;
    /// with `typing` it joins the keys before it.
    pub fn put_each(&mut self, typing: bool, put: &mut dyn FnMut(&mut Document, usize) -> Put) -> Changed {
        self.writable()?;
        let before = self.spots();
        let mut order: Vec<usize> = (0..before.len()).collect();
        order.sort_by_key(|&index| before[index].range());
        let more = core::mem::take(&mut self.more);
        let puts: Vec<Put> = order.iter().enumerate().map(|(place, &index)| { self.stand_at(before[index]); put(self, place) }).collect();
        self.stand_at(before[0]);
        self.more = more;
        if puts.iter().all(|put| put.range.0 == put.range.1 && put.new.is_empty()) { return Ok(()); }
        // Where they stand then: each moved by what the ones before it put in and took out.
        let (mut after, mut moved) = (before.clone(), 0);
        for (put, &index) in puts.iter().zip(&order) {
            let start = (put.range.0 as isize + moved) as usize;
            let end = start + put.new.len();
            after[index] = Spot { cursor: end - put.back.unwrap_or(0), anchor: if put.back.is_none() && start < end { Some(start) } else { None }, goal: None };
            moved += put.new.len() as isize - (put.range.1 - put.range.0) as isize;
        }
        let after = settled(after);
        let (from, to) = (puts[0].range.0, puts.iter().map(|put| put.range.1).max().unwrap_or(0));
        let text = self.buffer.taken(from, to).ok_or(Refused::NoMemory)?;
        let mut next = puts.iter();
        self.buffer.replace_places(&text, from, &mut |out| Ok(next.next().map(|put| { out.extend_from_slice(&put.new); put.range })), [before, after.clone()], typing)?;
        self.stand_all(&after);
        Ok(())
    }
    /// Puts the cursors where a change left them, and says so for undo.
    pub(crate) fn stood(&mut self, before: Vec<Spot>, after: Vec<Spot>) {
        let after = settled(after);
        self.stand_all(&after);
        self.buffer.undone_at(before, after);
    }

    /// The selections one after another, each in a line of its own; of a block every line has its part, an empty one too.
    pub fn selected(&self, tab: usize) -> Vec<u8> {
        let mut parts: Vec<(usize, usize)> = match self.block() {
            Some(block) => (block.from.0.min(block.to.0)..=block.from.0.max(block.to.0)).map(|line| {
                let (one, two) = (self.offset_at(line, block.from.1, tab), self.offset_at(line, block.to.1, tab));
                (one.min(two), one.max(two))
            }).collect(),
            None => self.spots().iter().map(Spot::range).filter(|(start, end)| start < end).collect(),
        };
        if parts.iter().all(|(start, end)| start == end) { return Vec::new(); }
        parts.sort_unstable();
        let mut out = Vec::new();
        for (index, (start, end)) in parts.into_iter().enumerate() {
            if index > 0 { out.push(b'\n'); }
            out.extend_from_slice(&self.buffer.bytes(start, end));
        }
        out
    }

    /// Pastes at every cursor: a line of `text` at each when it has as many, else all of it.
    pub fn paste_each(&mut self, text: &[u8]) -> Changed {
        let lines = lines(text);
        let count = self.more.len() + 1;
        let each = lines.len() == count;
        if !each && text.len().saturating_mul(count) > LIMIT { return Err(Refused::TooLarge); }
        self.buffer.close_group();
        self.put_each(false, &mut |file, place| Put { range: file.spot().range(), new: if each { lines[place].to_vec() } else { text.to_vec() }, back: Some(0) })
    }

    /// Pastes the lines of a block of columns under one another at the cursor's column: short lines get spaces up to it, and
    /// what stands after it moves by the block's width.
    pub fn paste_block(&mut self, text: &[u8], tab: usize) -> Changed {
        self.writable()?;
        let before = self.spots();
        self.buffer.close_group();
        let selected = self.selection();
        if let Some((start, end)) = selected { self.buffer.delete(start, end, true)?; self.stand(start, None); }
        let put = self.put_block(text, tab);
        self.buffer.close_group();
        match put {
            Ok(()) => self.buffer.undone_at(before, self.spots()),
            // What was selected comes back.
            Err(_) => { if selected.is_some() { self.buffer.undo(); } self.stand_all(&before); }
        }
        put
    }
    fn put_block(&mut self, text: &[u8], tab: usize) -> Changed {
        let lines = lines(text);
        let wide = |line: &[u8]| core::str::from_utf8(line).map_or(line.len(), |line| line.chars().count());
        let width = lines.iter().map(|line| wide(line)).max().unwrap_or(0);
        let (first, column) = (self.line(), self.column_of(self.cursor, tab));
        let count = self.buffer.line_count();
        let mut puts: Vec<((usize, usize), Vec<u8>)> = Vec::new();
        for (line, own) in (first..).zip(&lines) {
            let mut new = Vec::new();
            if line >= count {
                // Below the text's last line.
                new.extend_from_slice(self.line_ending().as_bytes());
                if !own.is_empty() { new.resize(new.len() + column, b' '); new.extend_from_slice(own); }
                match puts.last_mut().filter(|put| put.0.0 == self.buffer.len()) { Some(put) => put.1.extend_from_slice(&new), None => puts.push(((self.buffer.len(), self.buffer.len()), new)) }
                continue;
            }
            let end = self.buffer.line_end(line);
            let at = self.offset_at(line, column, tab);
            if at == end {
                if own.is_empty() { continue; }
                new.resize(column - self.column_of(end, tab), b' ');
                new.extend_from_slice(own);
            } else {
                new.extend_from_slice(own);
                new.resize(new.len() + width - wide(own), b' ');
            }
            puts.push(((at, at), new));
        }
        let Some(&(from, _)) = puts.first().map(|put| &put.0) else { return Ok(()) };
        let to = puts.last().map_or(from, |put| put.0.1);
        let at = self.cursor + lines.first().map_or(0, |line| line.len());
        let text = self.buffer.taken(from, to).ok_or(Refused::NoMemory)?;
        let mut next = puts.iter();
        self.buffer.replace_places(&text, from, &mut |out| Ok(next.next().map(|(place, new)| { out.extend_from_slice(new); *place })), [Vec::new(), Vec::new()], true)?;
        self.stand(at, None);
        Ok(())
    }
}

/// Those that came to one place as one, and selections that lie over each other as one; the one that the screen follows stays
/// the first.
fn settled(mut spots: Vec<Spot>) -> Vec<Spot> {
    if spots.len() < 2 { return spots; }
    let own = spots[0];
    spots.sort_by_key(Spot::range);
    let mut kept: Vec<Spot> = Vec::with_capacity(spots.len());
    let mut main = 0;
    let mut found = false;
    for spot in spots {
        let (start, end) = spot.range();
        match kept.last_mut().filter(|last| { let (from, to) = last.range(); start < to || (start == to && (start == end || from == to)) }) {
            Some(last) => {
                let (from, to) = (last.range().0, last.range().1.max(end));
                // It goes the way the one with a selection goes, or the first of two.
                let back = if last.range().0 == last.range().1 { spot.cursor < end } else { last.cursor < last.range().1 };
                *last = Spot { cursor: if back { from } else { to }, anchor: (from < to).then_some(if back { to } else { from }), goal: last.goal };
            }
            None => kept.push(spot),
        }
        if !found && spot == own { (main, found) = (kept.len() - 1, true); }
    }
    let own = kept.remove(main);
    kept.insert(0, own);
    kept
}

// The lines of a text to paste; an end after the last one begins no other.
fn lines(text: &[u8]) -> Vec<&[u8]> {
    let text = text.strip_suffix(b"\n").unwrap_or(text);
    text.split(|&b| b == b'\n').map(|line| line.strip_suffix(b"\r").unwrap_or(line)).collect()
}

// Where the character before `at` begins.
fn previous(text: &[u8], at: usize) -> usize { (1..=4.min(at)).map(|back| at - back).find(|&start| text[start] & 0xC0 != 0x80).unwrap_or(at - 1) }

// The first place from `at` that has `wanted`.
fn find(text: &[u8], wanted: &[u8], mut at: usize) -> Option<usize> {
    let first = *wanted.first()?;
    loop {
        at += text.get(at..)?.iter().position(|&b| b == first)?;
        if text[at..].starts_with(wanted) { return Some(at); }
        at += 1;
    }
}
