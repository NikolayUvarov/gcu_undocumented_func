//! Long lines shown in as many rows as they take (257-APP-0318): where the rows of a line begin, and the movement by rows. A
//! row ends after the last word that fits in it, or, without one, where it is full.
use crate::buffer::decode;
use crate::document::{after_tab, Document};
use alloc::vec::Vec;

/// A line is cut into rows piece by piece: what a row costs does not grow with its line.
const PIECE: usize = 16 << 10;

/// A row of the screen: the line it is of, what it shows of it from which display column on, and whether the line goes on in
/// the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row { pub line: usize, pub start: usize, pub end: usize, pub column: usize, pub goes_on: bool }

// The rows of a piece: where each begins, and where the piece and its line end.
struct Rows { line: usize, starts: Vec<usize>, end: usize, line_end: usize }

impl Rows {
    fn row(&self, index: usize) -> Row {
        let end = self.starts.get(index + 1).copied().unwrap_or(self.end);
        Row { line: self.line, start: self.starts[index], end, column: 0, goes_on: end < self.line_end }
    }
}

/// Where the rows of `text` begin, but for the first, in cells `width` wide. A blank that no longer fits stays in its row, past
/// the edge.
fn breaks(text: &[u8], width: usize, tab: usize) -> Vec<usize> {
    let (mut found, mut i, mut column) = (Vec::new(), 0, 0);
    // After the last blank of the row, and whether there is something else before it.
    let (mut blank, mut word) = (None, false);
    while i < text.len() {
        let (c, len) = decode(text, i);
        let gap = c == ' ' || c == '\t';
        let after = if c == '\t' { after_tab(column, tab) } else { column + 1 };
        if after > width.max(1) {
            i = if gap { i + len } else { blank.unwrap_or(i) };
            if i < text.len() { found.push(i); }
            (column, blank, word) = (0, None, false);
            continue;
        }
        if !gap { word = true; } else if word { blank = Some(i + len); }
        (i, column) = (i + len, after);
    }
    found
}

impl Document {
    // The rows of the piece of a line that `at` is in, and which of them it is in.
    fn piece(&self, at: usize, width: usize, tab: usize) -> (Rows, usize) {
        let line = self.buffer.line_of(at);
        let (start, line_end) = (self.buffer.line_start(line), self.buffer.line_end(line));
        let last = (line_end - start).saturating_sub(1) / PIECE;
        let edge = |piece: usize| if piece == 0 { start } else if piece > last { line_end } else { self.character(start + piece * PIECE) };
        let mut part = ((at - start) / PIECE).min(last);
        // The character that the edge fell into is the next piece's.
        if part < last && at >= edge(part + 1) { part += 1; }
        let (from, end) = (edge(part), edge(part + 1));
        let mut starts = breaks(&self.buffer.bytes(from, end), width, tab);
        for start in &mut starts { *start += from; }
        starts.insert(0, from);
        let index = starts.partition_point(|&start| start <= at).max(1) - 1;
        (Rows { line, starts, end, line_end }, index)
    }
    // The rows after those, if the text goes on.
    fn rows_after(&self, rows: &Rows, width: usize, tab: usize) -> Option<Rows> {
        let next = if rows.end < rows.line_end { rows.end } else if rows.line + 1 < self.buffer.line_count() { self.buffer.line_start(rows.line + 1) } else { return None };
        Some(self.piece(next, width, tab).0)
    }

    /// The row `count` rows below the one that `at` is in, or above it; the last one or the first if there are not as many.
    pub(crate) fn row_from(&self, at: usize, count: isize, width: usize, tab: usize) -> Row {
        let (mut rows, index) = self.piece(at, width, tab);
        let mut to = index as isize + count;
        loop {
            if to < 0 {
                if rows.starts[0] == 0 { return rows.row(0); }
                // Before a line is the end of the one above, before a piece the piece before.
                rows = self.piece(rows.starts[0] - 1, width, tab).0;
                to += rows.starts.len() as isize;
            } else if to as usize >= rows.starts.len() {
                let Some(next) = self.rows_after(&rows, width, tab) else { return rows.row(rows.starts.len() - 1) };
                to -= rows.starts.len() as isize;
                rows = next;
            } else { return rows.row(to as usize); }
        }
    }
    /// As many as `height` rows from the one that `at` is in on.
    pub(crate) fn rows_from(&self, at: usize, height: usize, width: usize, tab: usize) -> Vec<Row> {
        let (mut rows, mut index) = self.piece(at, width, tab);
        let mut found = Vec::new();
        while found.len() < height {
            if index == rows.starts.len() {
                let Some(next) = self.rows_after(&rows, width, tab) else { break };
                (rows, index) = (next, 0);
            }
            found.push(rows.row(index));
            index += 1;
        }
        found
    }

    /// The cell of a row that `at` is shown in.
    pub(crate) fn cell(&self, row: &Row, at: usize, tab: usize) -> usize { self.walked(0, row.start, at.max(row.start), usize::MAX, tab).1 }
    /// What a row shows in the cell `x`: past its end the end, or the last character if the line goes on.
    pub(crate) fn in_row(&self, row: &Row, x: usize, tab: usize) -> usize {
        let at = self.walked(1, row.start, row.end, x, tab).0;
        if at == row.end && row.goes_on { self.buffer.previous(at) } else { at }
    }

    /// Where the first row shown begins.
    pub(crate) fn first(&self) -> usize {
        let top = self.top.min(self.buffer.line_count() - 1);
        (self.buffer.line_start(top) + self.row).min(self.buffer.line_end(top))
    }
    /// Shows the text from the line of `at` on, and from the row that begins there.
    pub(crate) fn show_from(&mut self, at: usize) {
        self.top = self.buffer.line_of(at);
        self.row = at - self.buffer.line_start(self.top);
    }
    /// The rows in sight move; the cursor stays in sight all the same.
    pub fn scroll(&mut self, rows: isize, tab: usize) {
        match self.cells {
            Some(cells) => { let row = self.row_from(self.first(), rows, cells, tab); self.show_from(row.start); }
            None => self.top = self.top.saturating_add_signed(rows),
        }
    }
}
