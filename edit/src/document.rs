//! An open file of the editor (257-APP-0285): its text, its name and what that says of it, and the place of the pane that
//! shows it, with the movement and the changes made there, and its lines drawn into a part of the screen.
use crate::buffer::{decode, Buffer, Known, Refused, Spot};
use crate::cursors::{Block, Put};
use crate::forms::{Form, PLAIN};
use crate::hex::Hex;
use crate::kept::Keeping;
use crate::watch::{differs, Watched};
use crate::lines::blanks;
use crate::regex::{Regex, Replacement, Search};
use crate::rows::Row;
use crate::settings::{Indent, Settings};
use crate::spell::Speller;
use crate::spelling::{marked, prose};
use crate::tui::syntax::{self, Kind, Language, State};
use crate::tui::{Grid, Rect, Style, Theme};
use alloc::string::String;
use alloc::vec::Vec;

/// Whether a change was made, or why not.
pub type Changed = Result<(), Refused>;

pub struct Document {
    pub buffer: Buffer,
    pub cursor: usize,
    pub anchor: Option<usize>,
    pub(crate) goal: Option<usize>, // display column kept by up/down
    /// The other cursors (257-APP-0308), and the block of columns that they all were made as.
    pub more: Vec<Spot>,
    pub(crate) block: Option<Block>,
    /// The word whose places are looked for whole (`alike`).
    pub(crate) by_word: Vec<u8>,
    pub top: usize,
    pub left: usize,
    /// How many cells wide the rows are that long lines are shown in, as they were last drawn (257-APP-0318), and how far in the
    /// first line shown its first row begins.
    pub(crate) cells: Option<usize>,
    pub(crate) row: usize,
    /// Its bytes are shown in place of the text (257-APP-0310).
    pub hex: Option<Hex>,
    pub path: String,
    pub read_only: bool,
    /// The language the file's name gives.
    pub syntax: Option<&'static Language>,
    states: Vec<State>, // the highlighter's state at the start of each line, as far as it is known
    /// Whether leaving the editor was allowed to lose its changes.
    pub given_up: bool,
    /// What is kept of its changes for a crash (257-APP-0311).
    pub(crate) keeping: Keeping,
    /// How its file was when it was read, and as another program left it (257-APP-0312).
    pub(crate) watched: Watched,
    /// Whether it was put where it was left the last time (257-APP-0313).
    pub(crate) placed: bool,
    /// The time in milliseconds of its last save that kept what it wrote over (257-APP-0315).
    pub(crate) versioned: Option<usize>,
    called: String, // what a text without a path is called: a version of a file, the settings
    /// Whether it is the settings' text (257-APP-0316), and what a new text is indented with.
    pub(crate) settings: bool,
    pub(crate) indent: Indent,
    // The other pane's place while both show this file: the buffer's marks are its cursor, the other end of its selection and
    // the start of its first row; whether it has a selection, its first column, its bytes if it shows them, and its rows' width.
    other: Option<(bool, usize, Option<Hex>, Option<usize>)>,
    // This pane's other cursors, while the other pane is drawn.
    aside: Vec<Spot>,
}

pub(crate) fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
pub(crate) fn after_tab(column: usize, tab: usize) -> usize { (column / tab + 1) * tab }
/// Bytes of a line looked at together; in one that is longer the display column is kept from part to part.
const BLOCK: usize = 1 << 10;
/// What is longer than this without a break is not walked over as a word, nor kept as an indentation.
pub(crate) const FAR: usize = 64 << 10;

impl Document {
    pub fn new(text: impl Into<Buffer>, path: &str, read_only: bool) -> Self {
        let buffer = text.into();
        // The colours of a line go by all those before it: not known of a text that stays in its file.
        let syntax = syntax::for_path(path).filter(|_| !buffer.windowed());
        let mut file = Self { buffer, cursor: 0, anchor: None, goal: None, more: Vec::new(), block: None, by_word: Vec::new(), top: 0, left: 0, cells: None, row: 0, hex: None, path: String::from(path), read_only, syntax, states: alloc::vec![State::Normal], given_up: false, keeping: Keeping::default(), placed: false, versioned: None, called: String::new(), settings: false, indent: Indent::Language, watched: Watched::default(), other: None, aside: Vec::new() };
        if file.binary() { file.view_bytes(true); }
        file
    }

    /// For a text without a name: what it is called, and the colours of the file it is a version of.
    pub(crate) fn version_of(&mut self, path: &str, called: String) { self.syntax = syntax::for_path(path); self.called = called; }

    /// Puts the file's text as it is now in place of this one: only what differs, as one change for undo, so that the cursors and
    /// the first line shown stay where they are. Whether there was a difference.
    pub(crate) fn reread(&mut self, new: &Buffer) -> Result<bool, Refused> {
        // Bytes go in place of bytes.
        let bytes = self.hex.is_some() && !new.form().plain();
        let (text, form) = if bytes { (new.raw()?, Form { bytes, ..new.form() }) } else { (new.taken(0, new.len())?, new.form()) };
        let text = &text[..];
        let Some((start, end)) = differs(&self.buffer, text)? else {
            if form == self.buffer.form() { return Ok(false); }
            let spots = self.spots();
            self.buffer.turn(form, None, false)?;
            self.buffer.undone_at(spots.clone(), spots);
            self.fit_views();
            return Ok(true);
        };
        let new = &text[start..text.len() - (self.buffer.len() - end)];
        // A place in what differs goes along with its line, if that is still there.
        let moved = |at: usize| if at >= end { at - end + start + new.len() } else if at < start { at } else { self.line_in(at, text, start).unwrap_or(at).min(start + new.len()) };
        let first = self.hex.map_or_else(|| self.first(), |hex| hex.top);
        let (cursor, anchor, first) = (moved(self.cursor), self.anchor.map(moved), moved(first));
        self.alone();
        self.buffer.turn(form, Some((start, end, new)), false)?;
        self.buffer.undone_at(alloc::vec![Spot::at(self.cursor)], alloc::vec![Spot::at(cursor)]);
        (self.cursor, self.anchor, self.goal) = (cursor, anchor, None);
        self.fit_views();
        match &mut self.hex { Some(hex) => hex.top = first, None => { self.show_from(first); self.settle(); } }
        Ok(true)
    }
    // Where the line that `at` is in stands in `text`, which is the same up to `same`: the nearest one of those after it.
    fn line_in(&self, at: usize, text: &[u8], same: usize) -> Option<usize> {
        let line = self.buffer.line_of(at);
        let (from, to) = (self.buffer.line_start(line), self.buffer.line_end(line));
        if to == from || to - from > FAR { return None; }
        let (wanted, mut begin) = (self.buffer.bytes(from, to), text[..same].iter().rposition(|&byte| byte == b'\n').map_or(0, |end| end + 1));
        let (mut number, mut nearest) = (self.buffer.line_of(begin), None);
        while begin < text.len() {
            let end = text[begin..].iter().position(|&byte| byte == b'\n').map_or(text.len(), |len| begin + len);
            let far = number.abs_diff(line);
            // Further on they are only further away.
            if nearest.is_some_and(|(least, _)| number > line && far >= least) { break; }
            if text[begin..end].strip_suffix(b"\r").unwrap_or(&text[begin..end]) == &wanted[..] && nearest.is_none_or(|(least, _)| far < least) { nearest = Some((far, begin)); }
            (begin, number) = (end + 1, number + 1);
        }
        nearest.map(|(_, begin)| begin + at - from)
    }

    /// Its name without the directory.
    pub fn name(&self) -> &str { if self.path.is_empty() { self.whole_name() } else { self.path.rsplit(['/', ':']).next().unwrap_or("") } }
    /// Its name with the directory, or what a text without one is called.
    pub fn whole_name(&self) -> &str { if !self.path.is_empty() { &self.path } else if !self.called.is_empty() { &self.called } else { "(new)" } }
    /// A new text nobody has typed in.
    pub fn untouched(&self) -> bool { self.path.is_empty() && self.buffer.is_empty() && !self.buffer.modified() }

    /// The name it is saved under now; another ending may name another language.
    pub fn renamed(&mut self, path: &str) {
        (self.path, self.settings) = (String::from(path), false);
        let syntax = syntax::for_path(path).filter(|_| !self.buffer.windowed());
        if syntax.map(|l| l.name) != self.syntax.map(|l| l.name) { self.syntax = syntax; self.states.truncate(1); }
    }

    /// A second pane shows it from the same place, or no longer does.
    pub fn share(&mut self, shared: bool) {
        self.other = shared.then_some((self.anchor.is_some(), self.left, self.hex, self.cells));
        self.aside = Vec::new();
        self.buffer.marks = if shared { self.marks() } else { Vec::new() };
    }
    fn marks(&self) -> Vec<usize> { alloc::vec![self.cursor, self.anchor.unwrap_or(self.cursor), self.hex.map_or_else(|| self.first(), |hex| hex.top)] }
    /// The other pane's place in turn with this one's. That pane has one cursor.
    pub fn turn(&mut self) {
        let Some((selecting, left, hex, cells)) = self.other else { return };
        self.buffer.close_group();
        let own = (self.anchor.is_some(), self.left, self.hex, self.cells);
        let marks = self.marks();
        let theirs = core::mem::replace(&mut self.buffer.marks, marks);
        (self.cursor, self.anchor) = (theirs[0], selecting.then_some(theirs[1]));
        self.show_from(theirs[2]);
        (self.left, self.goal, self.other) = (left, None, Some(own));
        (self.hex, self.cells) = (hex, cells);
        if let Some(hex) = &mut self.hex { hex.top = theirs[2]; }
        core::mem::swap(&mut self.more, &mut self.aside);
    }

    /// Both panes show the bytes of a file in another encoding as bytes, and their text as a text.
    pub(crate) fn fit_views(&mut self) {
        let (form, len) = (self.buffer.form(), self.buffer.len());
        if form == PLAIN { return; }
        if form.bytes != self.hex.is_some() { self.view_bytes(form.bytes); }
        let top = self.buffer.marks.get(2).copied().unwrap_or(0);
        if let Some((_, left, hex, _)) = &mut self.other { if form.bytes != hex.is_some() { (*hex, *left) = (form.bytes.then(|| Hex::new(top, len)), 0); } }
    }

    pub fn line(&self) -> usize { self.buffer.line_of(self.cursor) }

    /// Display column of byte offset `at` on its line (tabs expanded).
    pub fn column_of(&self, at: usize, tab: usize) -> usize {
        self.walked(0, self.buffer.line_start(self.buffer.line_of(at)), at, usize::MAX, tab).1
    }
    // From the start of a line on to the byte `end`, or to the character that reaches past display column `column`: where that
    // is and in which column. Of a long line a place on the way is kept, one in each of two slots.
    pub(crate) fn walked(&self, slot: usize, start: usize, end: usize, column: usize, tab: usize) -> (usize, usize) {
        let known = self.buffer.known[slot].get();
        let (mut at, mut col) = if known.start == start && known.tab == tab && known.at <= end && known.column <= column { (known.at, known.column) } else { (start, 0) };
        let mut block = [0; BLOCK + 3];
        while at < end {
            let wanted = block.len().min(end - at);
            let got = self.buffer.read(at, &mut block[..wanted]);
            let (text, mut i) = (&block[..got], 0);
            // A character that the block may have cut is the next one's.
            while i < if got > BLOCK { BLOCK } else { got } {
                let (c, n) = decode(text, i);
                let next = if c == '\t' { after_tab(col, tab) } else { col + 1 };
                if next > column { return (at + i, col); }
                (col, i) = (next, i + n);
            }
            if i == 0 { break; }
            at += i;
            if at + 4 <= end { self.buffer.known[slot].set(Known { start, at, column: col, tab }); }
        }
        (at, col)
    }

    // The byte offset on `line` at display column `column` (or the line end).
    pub(crate) fn offset_at(&self, line: usize, column: usize, tab: usize) -> usize {
        self.walked(1, self.buffer.line_start(line), self.buffer.line_end(line), column, tab).0
    }
    /// The byte offset shown `x` cells across and `y` down.
    pub fn shown_at(&self, x: usize, y: usize, tab: usize) -> usize {
        let Some(cells) = self.cells else { return self.offset_at((self.top + y).min(self.buffer.line_count() - 1), self.left + x, tab) };
        self.in_row(&self.row_from(self.first(), y as isize, cells, tab), x, tab)
    }
    /// The line and the display column shown there, past the line's end too.
    pub(crate) fn place_at(&self, x: usize, y: usize, tab: usize) -> (usize, usize) {
        let Some(cells) = self.cells else { return ((self.top + y).min(self.buffer.line_count() - 1), self.left + x) };
        let row = self.row_from(self.first(), y as isize, cells, tab);
        let at = self.in_row(&row, x, tab);
        (row.line, self.column_of(at, tab) + if row.goes_on { 0 } else { x.saturating_sub(self.cell(&row, at, tab)) })
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        (anchor != self.cursor).then(|| (anchor.min(self.cursor), anchor.max(self.cursor)))
    }
    pub fn select(&mut self, from: usize, to: usize) { self.alone(); self.begin_byte(); (self.anchor, self.cursor, self.goal) = (Some(from), to, None); }
    /// Puts the cursor and the other end of the selection where a change left them.
    pub(crate) fn stand(&mut self, cursor: usize, anchor: Option<usize>) { (self.cursor, self.anchor, self.goal) = (cursor, anchor, None); }
    /// What a key puts in place of the selection, or at the cursor.
    fn own(&self, new: Vec<u8>) -> Put { Put { range: self.spot().range(), new, back: Some(0) } }

    pub fn move_to(&mut self, at: usize, select: bool) {
        if select { self.anchor.get_or_insert(self.cursor); } else { self.anchor = None; }
        self.goal = None;
        self.cursor = at.min(self.buffer.len());
        self.buffer.close_group();
        self.begin_byte();
    }

    pub fn word_left(&self) -> usize {
        let word = |at: usize| self.buffer.char_at(at).is_some_and(|(c, _)| is_word(c));
        let (mut at, far) = (self.cursor, self.cursor.saturating_sub(FAR));
        while at > far { let p = self.buffer.previous(at); if word(p) { break; } at = p; }
        while at > far { let p = self.buffer.previous(at); if !word(p) { break; } at = p; }
        at
    }

    pub fn word_right(&self) -> usize {
        let word = |at: usize| self.buffer.char_at(at).is_some_and(|(c, _)| is_word(c));
        let (mut at, far) = (self.cursor, self.buffer.len().min(self.cursor + FAR));
        while at < far && word(at) { at = self.buffer.next(at); }
        while at < far && !word(at) { at = self.buffer.next(at); }
        at
    }

    /// So many lines down, or up, or rows of the screen where long lines have several.
    pub fn vertical(&mut self, lines: isize, select: bool, tab: usize) {
        if let Some(cells) = self.cells {
            let goal = self.goal.unwrap_or_else(|| self.cell(&self.row_from(self.cursor, 0, cells, tab), self.cursor, tab));
            let at = self.in_row(&self.row_from(self.cursor, lines, cells, tab), goal, tab);
            self.move_to(at, select);
            self.goal = Some(goal);
            return;
        }
        let goal = self.goal.unwrap_or_else(|| self.column_of(self.cursor, tab));
        let line = (self.line() as isize + lines).clamp(0, self.buffer.line_count() as isize - 1) as usize;
        let at = self.offset_at(line, goal, tab);
        self.move_to(at, select);
        self.goal = Some(goal);
    }

    /// To the end of the line's indentation, or from there to its start.
    pub fn home(&self) -> usize {
        let start = self.buffer.line_start(self.line());
        let indent = blanks(&self.buffer, start, self.buffer.line_end(self.line()));
        if self.cursor == indent { start } else { indent }
    }

    // One step right or left; a CR LF is one step.
    pub fn right(&self, at: usize) -> usize {
        if self.buffer.byte(at) == Some(b'\r') && self.buffer.byte(at + 1) == Some(b'\n') { at + 2 } else { self.buffer.next(at) }
    }
    pub fn left(&self, at: usize) -> usize {
        let previous = self.buffer.previous(at);
        if self.buffer.byte(previous) == Some(b'\n') && previous > 0 && self.buffer.byte(previous - 1) == Some(b'\r') { previous - 1 } else { previous }
    }

    pub fn writable(&self) -> Changed { if self.read_only { Err(Refused::ReadOnly) } else if self.buffer.lost() { Err(Refused::Lost) } else { Ok(()) } }

    /// Deletes the selection; whether there was one.
    pub fn delete_selection(&mut self) -> Result<bool, Refused> {
        self.writable()?;
        if self.several() { return self.put_each(false, &mut |file, _| file.own(Vec::new())).map(|_| true); }
        let selection = self.selection();
        if let Some((start, end)) = selection { self.buffer.close_group(); self.buffer.delete(start, end, false)?; self.cursor = start; }
        self.anchor = None;
        Ok(selection.is_some())
    }

    // Puts `text` at the cursor, in place of the selection if there is one (one step for undo), and moves past it;
    // nothing happens if the text would grow over the limit.
    fn put(&mut self, text: &[u8], typing: bool) -> Changed {
        match self.selection() {
            Some((start, end)) => { self.buffer.replace(start, end, text)?; self.cursor = start + text.len(); }
            None => { self.buffer.insert(self.cursor, text, typing)?; self.cursor += text.len(); }
        }
        (self.anchor, self.goal) = (None, None);
        Ok(())
    }

    /// Types `text` at the cursor (replacing the selection; with `overwrite` the character under the cursor).
    pub fn type_text(&mut self, text: &str, overwrite: bool) -> Changed {
        self.writable()?;
        if self.several() {
            return self.put_each(true, &mut |file, _| {
                let mut put = file.own(Vec::from(text));
                if overwrite && put.range.0 == put.range.1 && file.cursor < file.buffer.line_end(file.line()) { put.range.1 = file.buffer.next(file.cursor); }
                put
            });
        }
        if text.len() == 1 && self.close_bracket(text.as_bytes()[0])? { return Ok(()); }
        if overwrite && self.selection().is_none() && self.cursor < self.buffer.line_end(self.line()) {
            let next = self.buffer.next(self.cursor);
            self.buffer.delete(self.cursor, next, true)?;
        }
        self.put(text.as_bytes(), true)
    }

    /// Several characters at once, one step for undo.
    pub fn paste(&mut self, text: &[u8]) -> Changed {
        self.writable()?;
        if text.is_empty() { return Ok(()); }
        if self.several() { return self.paste_each(text); }
        self.buffer.close_group();
        self.put(text, false)
    }

    /// The line ending the file uses.
    pub fn line_ending(&self) -> &'static str { if self.buffer.crlf() { "\r\n" } else { "\n" } }

    /// A tab, or in a text indented with spaces, as many as reach its next step (257-APP-0307).
    pub fn tab(&mut self, overwrite: bool, tab: usize) -> Changed {
        let unit = self.unit();
        if self.several() && unit != "\t" {
            return self.put_each(true, &mut |file, _| file.own(Vec::from(&unit[file.column_of(file.spot().range().0, tab) % unit.len()..])));
        }
        let at = self.selection().map_or(self.cursor, |(start, _)| start);
        self.type_text(if unit == "\t" { unit } else { &unit[self.column_of(at, tab) % unit.len()..] }, overwrite)
    }

    pub fn newline(&mut self) -> Changed {
        self.writable()?;
        if self.several() { return self.put_each(false, &mut |file, _| { let (text, back) = file.begun(); Put { back: Some(back), ..file.own(text) } }); }
        let (text, back) = self.begun();
        self.buffer.close_group();
        self.put(&text, false)?;
        self.cursor -= back;
        Ok(())
    }

    // What Enter puts in, and how far before its end the cursor stands then.
    fn begun(&mut self) -> (Vec<u8>, usize) {
        // The line ending of the file, and the indentation of the current line; one step more after an opening bracket, and
        // the bracket that closes it in a line of its own.
        let (at, end) = self.selection().unwrap_or((self.cursor, self.cursor));
        let (deeper, closed) = self.opened(at, end);
        let start = self.buffer.line_start(self.buffer.line_of(at));
        let mut text = Vec::from(self.line_ending());
        text.extend(self.buffer.bytes(start, blanks(&self.buffer, start, at.min(start + FAR))));
        let next = if closed { text.clone() } else { Vec::new() };
        if deeper { text.extend_from_slice(self.unit().as_bytes()); }
        text.extend_from_slice(&next);
        (text, next.len())
    }

    // At each of several cursors its selection goes, or else the character before it or after it.
    fn take_each(&mut self, back: bool) -> Changed {
        self.put_each(true, &mut |file, _| {
            let mut put = file.own(Vec::new());
            if put.range.0 == put.range.1 { if back { put.range.0 = file.left(file.cursor); } else { put.range.1 = file.right(file.cursor).min(file.buffer.len()); } }
            put
        })
    }

    pub fn backspace(&mut self) -> Changed {
        self.writable()?;
        if self.several() { return self.take_each(true); }
        if self.delete_selection()? || self.cursor == 0 { return Ok(()); }
        let start = self.left(self.cursor);
        self.buffer.delete(start, self.cursor, true)?;
        (self.cursor, self.goal) = (start, None);
        Ok(())
    }

    pub fn delete(&mut self) -> Changed {
        self.writable()?;
        if self.several() { return self.take_each(false); }
        if self.delete_selection()? || self.cursor >= self.buffer.len() { return Ok(()); }
        let end = self.right(self.cursor);
        self.buffer.delete(self.cursor, end, true)?;
        self.goal = None;
        Ok(())
    }

    /// Undoes the last change, or makes the last undone one again.
    pub fn undo(&mut self, forward: bool) -> Changed {
        if !self.buffer.undoable(forward) { return Ok(()); }
        let spots = if forward { self.buffer.redo() } else { self.buffer.undo() }.ok_or(Refused::NoMemory)?;
        self.buffer.close_group();
        self.fit_views();
        self.stand_all(&spots);
        // What was changed among the bytes may have been in the middle of a character, and the other way round.
        if self.hex.is_some() { self.alone(); self.begin_byte(); } else if !self.several() { self.settle(); }
        Ok(())
    }

    /// Puts `with` in place of every match of `regex` between `from` and the last `rest` bytes, as one step for undo; returns
    /// how many. The cursor stays where it is in the text.
    pub fn replace_all(&mut self, regex: &Regex, with: &Replacement, from: usize, rest: usize, stop: &mut dyn FnMut() -> bool) -> Result<usize, Refused> {
        self.writable()?;
        self.alone();
        let limit = self.buffer.len() - rest;
        // The start of the line after the last one selected is not in the selection.
        let past = limit > from && rest > 0 && self.buffer.byte(limit - 1) == Some(b'\n');
        let (mut search, mut end) = (Search::new(regex), None);
        self.buffer.marks.push(self.cursor);
        let replaced = self.buffer.replace_all(&mut |text, out| {
            let found = match end { None => search.find_in(text, from, stop), Some(end) => search.after_in(text, end, stop) }.map_err(|_| Refused::Stopped)?;
            if text.lost() { return Err(Refused::Lost); }
            let Some(found) = found.filter(|found| found.1 <= limit && !(past && found.0 == limit)) else { return Ok(None) };
            end = Some(found.1);
            if with.write(&search, text, out, crate::buffer::LIMIT) { Ok(Some(found)) } else { Err(Refused::TooLarge) }
        });
        self.cursor = self.buffer.marks.pop().unwrap_or(0);
        if replaced.is_ok() { (self.anchor, self.goal) = (None, None); }
        replaced
    }

    /// Puts `with` in place of the match that is selected and selects nothing; returns where the search goes on.
    pub fn replace_one(&mut self, regex: &Regex, with: &Replacement, stop: &mut dyn FnMut() -> bool) -> Result<usize, Refused> {
        self.writable()?;
        self.alone();
        let at = self.anchor.map_or(self.cursor, |anchor| anchor.min(self.cursor));
        let (mut search, mut new) = (Search::new(regex), Vec::new());
        let Some((start, end)) = search.find_in(&self.buffer, at, stop).map_err(|_| Refused::Stopped)? else { return Ok(self.buffer.len()) };
        if !with.write(&search, &self.buffer, &mut new, crate::buffer::LIMIT) { return Err(Refused::TooLarge); }
        self.buffer.replace(start, end, &new)?;
        (self.cursor, self.anchor, self.goal) = (start + new.len(), None, None);
        Ok(self.cursor)
    }

    // The highlighter's state at the start of `line`, from the lines before it (each line's state is kept until the
    // text before it changes).
    fn state_at(&mut self, language: &Language, line: usize) -> State {
        while self.states.len() <= line {
            let known = self.states.len() - 1;
            let bytes = self.buffer.bytes(self.buffer.line_start(known), self.buffer.line_end(known));
            let mut kinds = alloc::vec![Kind::Text; bytes.len()];
            let next = language.line(&bytes, self.states[known], &mut kinds);
            self.states.push(next);
        }
        self.states[line]
    }

    // What was known of the lines after a change is so no longer.
    fn refresh(&mut self) { if let Some(changed) = self.buffer.take_changed() { self.states.truncate(changed + 1); } }
    /// What each byte of `line` is in the file's language; plain text without one.
    pub(crate) fn kinds(&mut self, line: usize) -> Vec<Kind> {
        self.refresh();
        let bytes = self.buffer.bytes(self.buffer.line_start(line), self.buffer.line_end(line));
        let mut kinds = alloc::vec![Kind::Text; bytes.len()];
        if let Some(language) = self.syntax { let state = self.state_at(language, line); language.line(&bytes, state, &mut kinds); }
        kinds
    }
    /// Whether `line` begins inside a comment or a string.
    pub(crate) fn begins_quoted(&mut self, line: usize) -> bool {
        self.refresh();
        self.syntax.is_some_and(|language| self.state_at(language, line) != State::Normal)
    }

    // The rows around the cursor, which stays in sight, and the cell it is in.
    fn in_sight(&mut self, area: Rect, wrap: bool, tab: usize) -> (Vec<Row>, (usize, usize)) {
        let (width, height) = (area.w.max(1), area.h.max(1));
        // The last column says that a line goes on.
        self.cells = wrap.then(|| (width - 1).max(1));
        if let Some(cells) = self.cells {
            let own = self.row_from(self.cursor, 0, cells, tab);
            let first = self.row_from(self.first(), 0, cells, tab).start.min(own.start).max(self.row_from(self.cursor, 1 - height as isize, cells, tab).start);
            self.show_from(first);
            self.left = 0;
            let rows = self.rows_from(first, height, cells, tab);
            let y = rows.iter().position(|row| row.start == own.start).unwrap_or(0);
            return (rows, (self.cell(&own, self.cursor, tab).min(width - 1), y));
        }
        let line = self.line();
        (self.top, self.row) = (self.top.min(line).max((line + 1).saturating_sub(height)), 0);
        let column = self.column_of(self.cursor, tab);
        self.left = self.left.min(column).max((column + 1).saturating_sub(width));
        let rows = (self.top..self.buffer.line_count()).take(height).map(|line| {
            let (start, end) = (self.buffer.line_start(line), self.buffer.line_end(line));
            // From the first character in sight on, as many as the row can have.
            let (start, column) = self.walked(1, start, end, self.left, tab);
            Row { line, start, end, column, goes_on: false }
        }).collect();
        (rows, (column - self.left, line - self.top))
    }

    /// Draws the lines around the cursor in `area`, in the pane the keys go to (`active`) with the pair of the bracket at the
    /// cursor; returns the cell the cursor is in.
    pub fn draw(&mut self, grid: &mut Grid, area: Rect, settings: &Settings, speller: Option<&Speller>, active: bool, theme: &Theme) -> (usize, usize) {
        if self.hex.is_some() { return self.draw_bytes(grid, area, active, theme); }
        let tab = settings.tab;
        let (rows, cursor) = self.in_sight(area, settings.wrap, tab);
        let (spots, several) = (self.spots(), self.several());
        let language = self.syntax.filter(|_| settings.colours || speller.is_some());
        self.refresh();
        let bracket = self.bracket().filter(|_| active && !several && self.selection().is_none());
        let pair = bracket.and_then(|at| Some([at, self.pair(at, self.top, self.top + area.h.max(1))?]));
        let paired = Style::new(theme.panel.bg, theme.accent.fg);
        // The terminal shows one cursor: of several each is drawn.
        let standing = Style::new(theme.panel.bg, theme.panel.fg);
        let mut coloured: Option<(usize, Vec<Kind>)> = None; // the line whose colours are known
        for (y, row) in rows.iter().enumerate().take(area.h) {
            let (start, end, y) = (self.buffer.line_start(row.line), row.end, area.y + y);
            if let Some(l) = language.filter(|_| coloured.as_ref().is_none_or(|(line, _)| *line != row.line)) {
                let whole = self.buffer.bytes(start, self.buffer.line_end(row.line));
                let mut kinds = alloc::vec![Kind::Text; whole.len()];
                l.line(&whole, self.state_at(l, row.line), &mut kinds);
                coloured = Some((row.line, kinds));
            }
            let (begin, mut col) = (row.start, row.column);
            let bytes = self.buffer.bytes(begin, end.min(begin + 4 * (area.w + 1)));
            let mut i = 0;
            // The word being typed is not judged yet.
            let kind = |at: usize| coloured.as_ref().map_or(Kind::Text, |(_, kinds)| kinds.get(at - start).copied().unwrap_or(Kind::Text));
            let mut unknown = speller.map_or(Vec::new(), |speller| self.unknown(row.line, begin, begin + bytes.len(), speller));
            unknown.retain(|&(from, to)| prose(self.syntax, kind(from)) && !(active && self.buffer.typing() && from < self.cursor && self.cursor <= to));
            let own: Vec<(usize, usize)> = spots.iter().map(Spot::range).filter(|&(from, to)| from <= end && to >= begin).collect();
            let cursors: Vec<usize> = spots.iter().filter(|_| several).map(|spot| spot.cursor).filter(|&at| at >= begin && at <= end).collect();
            while i < bytes.len() && col < self.left + area.w {
                let ((c, n), at) = (decode(&bytes, i), begin + i);
                let next = if c == '\t' { after_tab(col, tab) } else { col + 1 };
                let selected = own.iter().any(|&(from, to)| at >= from && at < to);
                let style = if cursors.contains(&at) { standing } else if selected { theme.selected } else if pair.is_some_and(|pair| pair.contains(&at)) { paired } else if c == '\u{FFFD}' { theme.error }
                            else {
                                let style = if settings.colours { syntax::style(theme, kind(at)) } else { theme.panel };
                                if unknown.iter().any(|&(from, to)| at >= from && at < to) { marked(theme, style) } else { style }
                            };
                for x in col.max(self.left)..next.min(self.left + area.w) {
                    let ch = if c == '\t' || x > col { ' ' } else if c.is_control() { '\u{FFFD}' } else { c };
                    grid.put(area.x + x - self.left, y, ch, style);
                }
                (col, i) = (next, i + n);
            }
            if row.goes_on {
                // A blank that hangs there is seen when it is selected or a cursor stands at it.
                let x = area.x + area.w - 1;
                let hung = Some(grid.get(x, y).style).filter(|style| col >= area.w && (*style == theme.selected || *style == standing));
                if area.w > 1 { grid.put(x, y, '»', hung.unwrap_or(theme.dim)); }
                continue;
            }
            // A selected line ending shows as one selected cell, and a cursor there as one too.
            if begin + i < end { continue; }
            let style = if cursors.contains(&end) { Some(standing) } else { own.iter().any(|&(from, to)| end >= from && end < to).then_some(theme.selected) };
            if let Some(style) = style.filter(|_| col >= self.left && col < self.left + area.w) { grid.put(area.x + col - self.left, y, ' ', style); }
        }
        (area.x + cursor.0, area.y + cursor.1)
    }
}
