//! An open file of the editor (257-APP-0285): its text, its name and what that says of it, and the place of the pane that
//! shows it, with the movement and the changes made there, and its lines drawn into a part of the screen.
use crate::buffer::{decode, Buffer};
use crate::tui::syntax::{self, Kind, Language, State};
use crate::tui::{Grid, Rect, Theme};
use crate::volumes::on_vfs;
use alloc::string::String;
use alloc::vec::Vec;

/// What a read-only file says when it opens and when a key would change its text.
pub const READ_ONLY: &str = "READ-ONLY: this file cannot be changed here (Shift+F2 saves a copy where you may write)";
/// What a change says that would make the text too large.
pub const TOO_LARGE: &str = "The text would be larger than 8 MiB";

/// Whether a change was made, or why not.
pub type Changed = Result<(), &'static str>;

pub struct Document {
    pub buffer: Buffer,
    pub cursor: usize,
    pub anchor: Option<usize>,
    goal: Option<usize>, // display column kept by up/down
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
}

fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
fn after_tab(column: usize, tab: usize) -> usize { (column / tab + 1) * tab }

/// The directory a path lies in, as the path names it: `ram:` of `ram:a`, `data` of `data/a`, nothing of `a`.
pub fn parent(path: &str) -> &str { path.rfind('/').map_or_else(|| path.find(':').map_or("", |colon| &path[..=colon]), |slash| &path[..slash]) }
/// The path of `name` in the directory `dir`.
pub fn join(dir: &str, name: &str) -> String { let mut path = String::from(dir); if !dir.is_empty() && !dir.ends_with(':') { path.push('/'); } path.push_str(name); path }
/// Whether two paths name one file: the FAT volumes do not tell letters' cases apart, the store's do.
pub fn same(a: &str, b: &str) -> bool {
    let volume = |path: &str| path.find(':').map_or(0, |colon| colon + 1);
    let ((first, a), (second, b)) = (a.split_at(volume(a)), b.split_at(volume(b)));
    let (a, b) = (a.trim_start_matches('/'), b.trim_start_matches('/'));
    first.eq_ignore_ascii_case(second) && (a == b || on_vfs(first.trim_end_matches(':')) && a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase)))
}

impl Document {
    pub fn new(text: Vec<u8>, path: &str, read_only: bool) -> Self {
        Self { buffer: Buffer::new(text), cursor: 0, anchor: None, goal: None, top: 0, left: 0, path: String::from(path), read_only, syntax: syntax::for_path(path), states: alloc::vec![State::Normal], given_up: false, other: None }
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
        self.buffer.marks = if shared { self.marks() } else { Vec::new() };
    }
    fn marks(&self) -> Vec<usize> { alloc::vec![self.cursor, self.anchor.unwrap_or(self.cursor), self.buffer.line_start(self.top)] }
    /// The other pane's place in turn with this one's.
    pub fn turn(&mut self) {
        let Some((selecting, left)) = self.other else { return };
        self.buffer.close_group();
        let own = (self.anchor.is_some(), self.left);
        let marks = self.marks();
        let theirs = core::mem::replace(&mut self.buffer.marks, marks);
        (self.cursor, self.anchor, self.top) = (theirs[0], selecting.then_some(theirs[1]), self.buffer.line_of(theirs[2]));
        (self.left, self.goal, self.other) = (left, None, Some(own));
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
    fn offset_at(&self, line: usize, column: usize, tab: usize) -> usize {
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
    pub fn select(&mut self, from: usize, to: usize) { (self.anchor, self.cursor, self.goal) = (Some(from), to, None); }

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

    pub fn writable(&self) -> Changed { if self.read_only { Err(READ_ONLY) } else { Ok(()) } }

    pub fn delete_selection(&mut self) -> bool {
        match self.selection() {
            Some((start, end)) => { self.buffer.close_group(); self.buffer.delete(start, end, false); self.cursor = start; self.anchor = None; true }
            None => { self.anchor = None; false }
        }
    }

    // Puts `text` at the cursor, in place of the selection if there is one (one step for undo), and moves past it;
    // nothing happens if the text would grow over the limit.
    fn put(&mut self, text: &[u8], typing: bool) -> Changed {
        let before = self.buffer.len();
        match self.selection() {
            Some((start, end)) => { self.buffer.replace(start, end, text); if self.buffer.len() + (end - start) != before + text.len() { return Err(TOO_LARGE); } self.cursor = start + text.len(); }
            None => { self.buffer.insert(self.cursor, text, typing); if self.buffer.len() == before { return Err(TOO_LARGE); } self.cursor += text.len(); }
        }
        (self.anchor, self.goal) = (None, None);
        Ok(())
    }

    /// Types `text` at the cursor (replacing the selection; with `overwrite` the character under the cursor).
    pub fn type_text(&mut self, text: &str, overwrite: bool) -> Changed {
        self.writable()?;
        if overwrite && self.selection().is_none() && self.cursor < self.buffer.line_end(self.line()) {
            let next = self.buffer.next(self.cursor);
            self.buffer.delete(self.cursor, next, true);
        }
        self.put(text.as_bytes(), true)
    }

    /// Several characters at once, one step for undo.
    pub fn paste(&mut self, text: &[u8]) -> Changed {
        self.writable()?;
        if text.is_empty() { return Ok(()); }
        self.buffer.close_group();
        self.put(text, false)
    }

    pub fn newline(&mut self) -> Changed {
        self.writable()?;
        // The line ending of the file, and the indentation of the current line.
        let at = self.selection().map_or(self.cursor, |(start, _)| start);
        let start = self.buffer.line_start(self.buffer.line_of(at));
        let indent = self.buffer.bytes(start, at).into_iter().take_while(|&b| b == b' ' || b == b'\t');
        let mut text = Vec::from(if self.buffer.crlf() { &b"\r\n"[..] } else { &b"\n"[..] });
        text.extend(indent);
        self.buffer.close_group();
        self.put(&text, false)
    }

    pub fn backspace(&mut self) -> Changed {
        self.writable()?;
        if self.delete_selection() || self.cursor == 0 { return Ok(()); }
        let start = self.left(self.cursor);
        self.buffer.delete(start, self.cursor, true);
        (self.cursor, self.goal) = (start, None);
        Ok(())
    }

    pub fn delete(&mut self) -> Changed {
        self.writable()?;
        if self.delete_selection() || self.cursor >= self.buffer.len() { return Ok(()); }
        let end = self.right(self.cursor);
        self.buffer.delete(self.cursor, end, true);
        self.goal = None;
        Ok(())
    }

    /// Undoes the last change, or makes the last undone one again.
    pub fn undo(&mut self, forward: bool) {
        let at = if forward { self.buffer.redo() } else { self.buffer.undo() };
        if let Some(at) = at { self.move_to(at, false); }
    }

    /// The next place of `text` after the cursor or the selection; whether there is one.
    pub fn find_next(&mut self, text: &str) -> bool {
        let from = self.selection().map_or(self.cursor, |(_, end)| end);
        let found = self.buffer.find(text, from);
        if let Some((start, end)) = found { self.select(start, end); }
        found.is_some()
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

    /// Draws the lines around the cursor in `area`; returns the cell the cursor is in.
    pub fn draw(&mut self, grid: &mut Grid, area: Rect, tab: usize, colours: bool, theme: &Theme) -> (usize, usize) {
        let (width, height) = (area.w.max(1), area.h.max(1));
        // The cursor stays in sight.
        let line = self.line();
        self.top = self.top.min(line).max((line + 1).saturating_sub(height));
        let column = self.column_of(self.cursor, tab);
        self.left = self.left.min(column).max((column + 1).saturating_sub(width));
        let selection = self.selection();
        let language = self.syntax.filter(|_| colours);
        if let Some(changed) = self.buffer.take_changed() { self.states.truncate(changed + 1); }
        for row in 0..area.h {
            let line = self.top + row;
            if line >= self.buffer.line_count() { break; }
            let start = self.buffer.line_start(line);
            let bytes = self.buffer.bytes(start, self.buffer.line_end(line));
            let kinds = language.map(|l| { let mut kinds = alloc::vec![Kind::Text; bytes.len()]; l.line(&bytes, self.state_at(l, line), &mut kinds); kinds });
            let (mut at, mut col) = (0usize, 0usize);
            while at < bytes.len() && col < self.left + area.w {
                let (c, n) = decode(&bytes, at);
                let next = if c == '\t' { after_tab(col, tab) } else { col + 1 };
                let selected = selection.is_some_and(|(s, e)| start + at >= s && start + at < e);
                let style = if selected { theme.selected } else if c == '\u{FFFD}' { theme.error }
                            else { kinds.as_ref().map_or(theme.panel, |k| syntax::style(theme, k.get(at).copied().unwrap_or(Kind::Text))) };
                for x in col.max(self.left)..next.min(self.left + area.w) {
                    let ch = if c == '\t' || x > col { ' ' } else if c.is_control() { '\u{FFFD}' } else { c };
                    grid.put(area.x + x - self.left, area.y + row, ch, style);
                }
                (col, at) = (next, at + n);
            }
            // A selected line ending shows as one selected cell.
            if selection.is_some_and(|(s, e)| start + bytes.len() >= s && start + bytes.len() < e) && col >= self.left && col < self.left + area.w {
                grid.put(area.x + col - self.left, area.y + row, ' ', theme.selected);
            }
        }
        (area.x + column - self.left, area.y + line - self.top)
    }
}
