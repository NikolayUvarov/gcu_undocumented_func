//! The text of a shell console (shell/src/console.rs): a ring of `LINES` lines of characters, each `stride` wide,
//! written and shown `cols` wide on `rows` rows. A console in the shell's window takes the window's size as it changes
//! (211-APP-0040): a line that went on because it was full is laid out anew at the new width (000-APP-0379).
//! Host-tested in tests/shell_host.rs.
use alloc::vec::Vec;
use core::ops::DerefMut;

pub const LINES: usize = 400; // lines kept for Shift+PgUp

/// A position in the console: an absolute line number (it keeps counting as old lines drop out) and a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position { pub line: u64, pub col: usize }

/// `cells`: LINES × `stride` characters (u32), or fewer when there was no memory for them (nothing is kept then).
pub struct Ring<S> {
    cells: S, stride: usize, pub cols: usize, pub rows: usize,
    first: u64, total: u64, // absolute numbers: oldest kept line, lines so far (the last one is being written)
    cx: usize, back: usize, // the column written next; how many lines the view is scrolled back
    on: [bool; LINES], // lines that were full and go on in the next one
    /// Where the input line begins: it stays with its text when the lines are laid out anew.
    pub mark: Position,
}

impl<S: DerefMut<Target = [u32]>> Ring<S> {
    pub fn new(cells: S, stride: usize, cols: usize, rows: usize) -> Self {
        let mut ring = Self { cells, stride, cols: cols.clamp(1, stride.max(1)), rows: rows.max(1), first: 0, total: 1, cx: 0, back: 0, on: [false; LINES], mark: Position { line: 0, col: 0 } };
        ring.clear_line(0);
        ring
    }

    /// Line `line`'s characters, `stride` of them.
    pub fn row(&mut self, line: u64) -> &mut [u32] {
        let start = (line as usize % LINES) * self.stride;
        self.cells.get_mut(start..start + self.stride).unwrap_or(&mut [])
    }
    fn clear_line(&mut self, line: u64) { self.on[line as usize % LINES] = false; for ch in self.row(line).iter_mut() { *ch = ' ' as u32; } }
    fn last(&self) -> u64 { self.total - 1 }
    pub fn position(&self) -> Position { Position { line: self.last(), col: self.cx } }

    fn newline(&mut self) {
        self.total += 1;
        if self.total - self.first > LINES as u64 { self.first += 1; }
        let last = self.last();
        self.clear_line(last);
        self.cx = 0;
    }

    /// A character: a new line, the start of the line again (`\r`), a step back, or one written (a full line wraps).
    pub fn put(&mut self, ch: char) {
        match ch {
            '\n' => self.newline(),
            '\r' => self.cx = 0,
            '\x08' => if self.cx > 0 { self.cx -= 1; let (last, cx) = (self.last(), self.cx); if let Some(c) = self.row(last).get_mut(cx) { *c = ' ' as u32; } },
            _ => {
                if self.cx >= self.cols { let last = self.last(); self.on[last as usize % LINES] = true; self.newline(); }
                let (last, cx) = (self.last(), self.cx);
                if let Some(c) = self.row(last).get_mut(cx) { *c = if ch.is_control() { 0xFFFD } else { ch as u32 }; }
                self.cx += 1;
            }
        }
    }

    /// Drops everything after `at` (the input line is redrawn from there).
    pub fn truncate(&mut self, at: Position) {
        if at.line < self.first || at.line > self.last() { return; }
        while self.total - 1 > at.line { let last = self.last(); self.clear_line(last); self.total -= 1; }
        let row = self.row(at.line);
        let from = at.col.min(row.len());
        for ch in row[from..].iter_mut() { *ch = ' ' as u32; }
        self.on[at.line as usize % LINES] = false;
        self.cx = at.col;
    }

    /// Where the character `index` of text written from `start` lands.
    pub fn offset(&self, start: Position, index: usize) -> Position {
        let col = start.col + index;
        // A full line wraps only when the next character is written, so the cursor may sit on column `cols`.
        let (extra, col) = if col > 0 && col % self.cols == 0 && col >= self.cols { (col / self.cols - 1, self.cols) } else { (col / self.cols, col % self.cols) };
        Position { line: start.line + extra as u64, col }
    }

    pub fn clear(&mut self) {
        self.first = self.total - 1;
        let last = self.last();
        self.clear_line(last);
        self.cx = 0; self.back = 0;
    }

    /// Shift+PgUp / Shift+PgDn: moves the view by a page.
    pub fn scroll(&mut self, up: bool) {
        let kept = (self.total - self.first) as usize;
        let page = self.rows.saturating_sub(1).max(1);
        let limit = kept.saturating_sub(self.rows);
        self.back = if up { (self.back + page).min(limit) } else { self.back.saturating_sub(page) };
    }
    /// Back to the newest lines; true if the view moved.
    pub fn unscroll(&mut self) -> bool { core::mem::replace(&mut self.back, 0) != 0 }
    /// What was written goes to the newest lines.
    pub fn follow(&mut self) { self.back = 0; }
    pub fn back(&self) -> usize { self.back }

    /// The lines on view, top and bottom (absolute numbers).
    pub fn view(&self) -> (u64, u64) {
        let bottom = self.last().saturating_sub(self.back as u64);
        let top = (bottom + 1).saturating_sub(self.rows as u64).max(self.first);
        (top, bottom)
    }

    /// A new size: lines wrap at `cols` (at most `stride`), those written before too; `rows` show; the view goes to the
    /// newest lines.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.rows = rows.max(1);
        self.back = 0;
        let cols = cols.clamp(1, self.stride.max(1));
        if cols != self.cols { self.lay_out(cols); }
    }

    // Writes the lines kept once more at another width, with `mark` and the column written next at the same characters.
    // Without memory for a copy they stay as they are, and only what comes wraps there.
    fn lay_out(&mut self, cols: usize) {
        let (was, end, cx, mark) = (core::mem::replace(&mut self.cols, cols), self.last(), self.cx, self.mark);
        let (mut text, mut marked, mut pen) = (Vec::new(), None, 0);
        for line in self.first..=end {
            let on = line < end && self.on[line as usize % LINES];
            let row = self.row(line);
            let mut used = if on { was } else { row.iter().rposition(|&ch| ch != ' ' as u32).map_or(0, |at| at + 1) };
            if line == end { used = used.max(cx); pen = text.len() + cx; }
            if line == mark.line { used = used.max(mark.col); marked = Some(text.len() + mark.col); }
            let used = used.min(row.len());
            if text.try_reserve(used + 1).is_err() { return; }
            text.extend_from_slice(&row[..used]);
            if line < end && !on { text.push('\n' as u32); }
        }
        let first = self.first;
        self.total = first + 1;
        self.clear_line(first);
        self.cx = 0;
        let mut next = self.position();
        for (at, ch) in text.iter().copied().map(Some).chain([None]).enumerate() {
            if marked == Some(at) { self.mark = self.position(); }
            if at == pen { next = self.position(); }
            if let Some(ch) = ch { self.put(char::from_u32(ch).unwrap_or(' ')); }
        }
        // `\r` went back to a line's start: what comes overwrites the last of the lines it is now.
        self.cx = if next.line == self.last() { next.col } else { 0 };
    }
}
