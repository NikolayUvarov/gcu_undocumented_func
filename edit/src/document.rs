//! An open file of the editor (257-APP-0285): its text, its name and what that says of it, and the place of the pane that
//! shows it, with the movement and the changes made there, and its lines drawn into a part of the screen.
use crate::buffer::{decode, Buffer, Refused, Spot};
use crate::cursors::{Block, Put};
use crate::regex::{Regex, Replacement, Search};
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
    pub path: String,
    pub read_only: bool,
    /// The language the file's name gives.
    pub syntax: Option<&'static Language>,
    states: Vec<State>, // the highlighter's state at the start of each line, as far as it is known
    /// Whether leaving the editor was allowed to lose its changes.
    pub given_up: bool,
    // The other pane's place while both show this file: the buffer's marks are its cursor, the other end of its selection and
    // the start of its first line; whether it has a selection, and its first column.
    other: Option<(bool, usize)>,
    // This pane's other cursors, while the other pane is drawn.
    aside: Vec<Spot>,
}

pub(crate) fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
fn after_tab(column: usize, tab: usize) -> usize { (column / tab + 1) * tab }

impl Document {
    pub fn new(text: Vec<u8>, path: &str, read_only: bool) -> Self {
        Self { buffer: Buffer::new(text), cursor: 0, anchor: None, goal: None, more: Vec::new(), block: None, by_word: Vec::new(), top: 0, left: 0, path: String::from(path), read_only, syntax: syntax::for_path(path), states: alloc::vec![State::Normal], given_up: false, other: None, aside: Vec::new() }
    }

    /// Its name without the directory.
    pub fn name(&self) -> &str { if self.path.is_empty() { "(new)" } else { self.path.rsplit(['/', ':']).next().unwrap_or("") } }
    /// A new text nobody has typed in.
    pub fn untouched(&self) -> bool { self.path.is_empty() && self.buffer.is_empty() && !self.buffer.modified() }

    /// The name it is saved under now; another ending may name another language.
    pub fn renamed(&mut self, path: &str) {
        self.path = String::from(path);
        let syntax = syntax::for_path(path);
        if syntax.map(|l| l.name) != self.syntax.map(|l| l.name) { self.syntax = syntax; self.states.truncate(1); }
    }

    /// A second pane shows it from the same place, or no longer does.
    pub fn share(&mut self, shared: bool) {
        self.other = shared.then_some((self.anchor.is_some(), self.left));
        self.aside = Vec::new();
        self.buffer.marks = if shared { self.marks() } else { Vec::new() };
    }
    fn marks(&self) -> Vec<usize> { alloc::vec![self.cursor, self.anchor.unwrap_or(self.cursor), self.buffer.line_start(self.top)] }
    /// The other pane's place in turn with this one's. That pane has one cursor.
    pub fn turn(&mut self) {
        let Some((selecting, left)) = self.other else { return };
        self.buffer.close_group();
        let own = (self.anchor.is_some(), self.left);
        let marks = self.marks();
        let theirs = core::mem::replace(&mut self.buffer.marks, marks);
        (self.cursor, self.anchor, self.top) = (theirs[0], selecting.then_some(theirs[1]), self.buffer.line_of(theirs[2]));
        (self.left, self.goal, self.other) = (left, None, Some(own));
        core::mem::swap(&mut self.more, &mut self.aside);
    }

    pub fn line(&self) -> usize { self.buffer.line_of(self.cursor) }

    /// Display column of byte offset `at` on its line (tabs expanded).
    pub fn column_of(&self, at: usize, tab: usize) -> usize {
        let start = self.buffer.line_start(self.buffer.line_of(at));
        let bytes = self.buffer.bytes(start, at);
        let mut column = 0; let mut i = 0;
        while i < bytes.len() { let (c, n) = decode(&bytes, i); column = if c == '\t' { after_tab(column, tab) } else { column + 1 }; i += n; }
        column
    }

    // The byte offset on `line` at display column `column` (or the line end).
    pub(crate) fn offset_at(&self, line: usize, column: usize, tab: usize) -> usize {
        let (start, end) = (self.buffer.line_start(line), self.buffer.line_end(line));
        let bytes = self.buffer.bytes(start, end);
        let mut at = 0; let mut col = 0;
        while at < bytes.len() {
            let (c, n) = decode(&bytes, at);
            let next = if c == '\t' { after_tab(col, tab) } else { col + 1 };
            if next > column { break; }
            col = next; at += n;
        }
        start + at
    }
    /// The byte offset shown `x` cells across and `y` down.
    pub fn shown_at(&self, x: usize, y: usize, tab: usize) -> usize { self.offset_at((self.top + y).min(self.buffer.line_count() - 1), self.left + x, tab) }

    pub fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        (anchor != self.cursor).then(|| (anchor.min(self.cursor), anchor.max(self.cursor)))
    }
    pub fn select(&mut self, from: usize, to: usize) { self.alone(); (self.anchor, self.cursor, self.goal) = (Some(from), to, None); }
    /// Puts the cursor and the other end of the selection where a change left them.
    pub(crate) fn stand(&mut self, cursor: usize, anchor: Option<usize>) { (self.cursor, self.anchor, self.goal) = (cursor, anchor, None); }
    /// What a key puts in place of the selection, or at the cursor.
    fn own(&self, new: Vec<u8>) -> Put { Put { range: self.spot().range(), new, back: Some(0) } }

    pub fn move_to(&mut self, at: usize, select: bool) {
        if select { self.anchor.get_or_insert(self.cursor); } else { self.anchor = None; }
        self.goal = None;
        self.cursor = at.min(self.buffer.len());
        self.buffer.close_group();
    }

    pub fn word_left(&self) -> usize {
        let word = |at: usize| self.buffer.char_at(at).is_some_and(|(c, _)| is_word(c));
        let mut at = self.cursor;
        while at > 0 { let p = self.buffer.previous(at); if word(p) { break; } at = p; }
        while at > 0 { let p = self.buffer.previous(at); if !word(p) { break; } at = p; }
        at
    }

    pub fn word_right(&self) -> usize {
        let word = |at: usize| self.buffer.char_at(at).is_some_and(|(c, _)| is_word(c));
        let (mut at, len) = (self.cursor, self.buffer.len());
        while at < len && word(at) { at = self.buffer.next(at); }
        while at < len && !word(at) { at = self.buffer.next(at); }
        at
    }

    pub fn vertical(&mut self, lines: isize, select: bool, tab: usize) {
        let goal = self.goal.unwrap_or_else(|| self.column_of(self.cursor, tab));
        let line = (self.line() as isize + lines).clamp(0, self.buffer.line_count() as isize - 1) as usize;
        let at = self.offset_at(line, goal, tab);
        self.move_to(at, select);
        self.goal = Some(goal);
    }

    /// To the end of the line's indentation, or from there to its start.
    pub fn home(&self) -> usize {
        let start = self.buffer.line_start(self.line());
        let bytes = self.buffer.bytes(start, self.buffer.line_end(self.line()));
        let indent = start + bytes.iter().take_while(|&&b| b == b' ' || b == b'\t').count();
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

    pub fn writable(&self) -> Changed { if self.read_only { Err(Refused::ReadOnly) } else { Ok(()) } }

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
        text.extend(self.buffer.bytes(start, at).into_iter().take_while(|&b| b == b' ' || b == b'\t'));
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
        self.stand_all(&spots);
        Ok(())
    }

    /// Puts `with` in place of every match of `regex` between `from` and the last `rest` bytes, as one step for undo; returns
    /// how many. The cursor stays where it is in the text.
    pub fn replace_all(&mut self, regex: &Regex, with: &Replacement, from: usize, rest: usize, stop: &mut dyn FnMut() -> bool) -> Result<usize, Refused> {
        self.writable()?;
        self.alone();
        let text = self.buffer.copied().ok_or(Refused::NoMemory)?;
        let limit = text.len() - rest;
        let (mut search, mut end) = (Search::new(regex), None);
        self.buffer.marks.push(self.cursor);
        let replaced = self.buffer.replace_all(&text, 0, &mut |out| {
            let found = match end { None => search.find(&text, from, stop), Some(end) => search.after(&text, end, stop) }.map_err(|_| Refused::Stopped)?;
            // The start of the line after the last one selected is not in the selection.
            let past = limit > from && limit < text.len() && text[limit - 1] == b'\n';
            let Some(found) = found.filter(|found| found.1 <= limit && !(past && found.0 == limit)) else { return Ok(None) };
            end = Some(found.1);
            if with.write(&search, &text, out, crate::buffer::LIMIT) { Ok(Some(found)) } else { Err(Refused::TooLarge) }
        });
        self.cursor = self.buffer.marks.pop().unwrap_or(0);
        if replaced.is_ok() { (self.anchor, self.goal) = (None, None); }
        replaced
    }

    /// Puts `with` in place of the match that is selected and selects nothing; returns where the search goes on.
    pub fn replace_one(&mut self, regex: &Regex, with: &Replacement, stop: &mut dyn FnMut() -> bool) -> Result<usize, Refused> {
        self.writable()?;
        self.alone();
        let text = self.buffer.copied().ok_or(Refused::NoMemory)?;
        let at = self.anchor.map_or(self.cursor, |anchor| anchor.min(self.cursor));
        let (mut search, mut new) = (Search::new(regex), Vec::new());
        let Some((start, end)) = search.find(&text, at, stop).map_err(|_| Refused::Stopped)? else { return Ok(text.len()) };
        if !with.write(&search, &text, &mut new, crate::buffer::LIMIT) { return Err(Refused::TooLarge); }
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

    /// Draws the lines around the cursor in `area`, in the pane the keys go to (`active`) with the pair of the bracket at the
    /// cursor; returns the cell the cursor is in.
    pub fn draw(&mut self, grid: &mut Grid, area: Rect, tab: usize, colours: bool, active: bool, theme: &Theme) -> (usize, usize) {
        let (width, height) = (area.w.max(1), area.h.max(1));
        // The cursor stays in sight.
        let line = self.line();
        self.top = self.top.min(line).max((line + 1).saturating_sub(height));
        let column = self.column_of(self.cursor, tab);
        self.left = self.left.min(column).max((column + 1).saturating_sub(width));
        let (spots, several) = (self.spots(), self.several());
        let language = self.syntax.filter(|_| colours);
        self.refresh();
        let bracket = self.bracket().filter(|_| active && !several && self.selection().is_none());
        let pair = bracket.and_then(|at| Some([at, self.pair(at, self.top, self.top + height)?]));
        let paired = Style::new(theme.panel.bg, theme.accent.fg);
        // The terminal shows one cursor: of several each is drawn.
        let standing = Style::new(theme.panel.bg, theme.panel.fg);
        for row in 0..area.h {
            let line = self.top + row;
            if line >= self.buffer.line_count() { break; }
            let start = self.buffer.line_start(line);
            let bytes = self.buffer.bytes(start, self.buffer.line_end(line));
            let kinds = language.map(|l| { let mut kinds = alloc::vec![Kind::Text; bytes.len()]; l.line(&bytes, self.state_at(l, line), &mut kinds); kinds });
            let (mut at, mut col) = (0usize, 0usize);
            let own: Vec<(usize, usize)> = spots.iter().map(Spot::range).filter(|&(from, to)| from <= start + bytes.len() && to >= start).collect();
            let cursors: Vec<usize> = spots.iter().filter(|_| several).map(|spot| spot.cursor).filter(|&at| at >= start && at <= start + bytes.len()).collect();
            while at < bytes.len() && col < self.left + area.w {
                let (c, n) = decode(&bytes, at);
                let next = if c == '\t' { after_tab(col, tab) } else { col + 1 };
                let selected = own.iter().any(|&(from, to)| start + at >= from && start + at < to);
                let style = if cursors.contains(&(start + at)) { standing } else if selected { theme.selected } else if pair.is_some_and(|pair| pair.contains(&(start + at))) { paired } else if c == '\u{FFFD}' { theme.error }
                            else { kinds.as_ref().map_or(theme.panel, |k| syntax::style(theme, k.get(at).copied().unwrap_or(Kind::Text))) };
                for x in col.max(self.left)..next.min(self.left + area.w) {
                    let ch = if c == '\t' || x > col { ' ' } else if c.is_control() { '\u{FFFD}' } else { c };
                    grid.put(area.x + x - self.left, area.y + row, ch, style);
                }
                (col, at) = (next, at + n);
            }
            // A selected line ending shows as one selected cell, and a cursor there as one too.
            let end = start + bytes.len();
            let style = if cursors.contains(&end) { Some(standing) } else { own.iter().any(|&(from, to)| end >= from && end < to).then_some(theme.selected) };
            if let Some(style) = style.filter(|_| col >= self.left && col < self.left + area.w) { grid.put(area.x + col - self.left, area.y + row, ' ', style); }
        }
        (area.x + column - self.left, area.y + line - self.top)
    }
}
