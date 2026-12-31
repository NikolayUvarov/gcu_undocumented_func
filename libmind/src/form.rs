//! A dialog of a few lines to type in, boxes to tick and choices (259-APP-0289, 259-APP-0292), for `calc` and `write`, and of
//! longer texts (258-APP-0346).
use crate::keys::{Code, Key};
use crate::tui::widgets::{dialog, Buttons, Edit, InputLine};
use crate::tui::{Grid, Rect, Style, Theme};
use alloc::string::String;
use alloc::vec::Vec;

/// The rows of a text in so many cells: the bytes of each. A word goes on the next row as a whole, unless it is longer than one;
/// the spaces after it stay, over the edge.
pub fn wrapped(text: &str, width: usize) -> Vec<(usize, usize)> {
    let width = width.max(1);
    let (mut rows, mut from, mut count, mut space) = (Vec::new(), 0, 0, None);
    for (at, c) in text.char_indices() {
        if c == '\n' { rows.push((from, at)); (from, count, space) = (at + 1, 0, None); continue; }
        if count >= width && c != ' ' {
            let to = space.unwrap_or(at);
            rows.push((from, to));
            (from, count, space) = (to, text[to..at].chars().count(), None);
        }
        count += 1;
        if c == ' ' { space = Some(at + 1); }
    }
    rows.push((from, text.len()));
    rows
}

/// A text of several lines that is typed: Enter ends the dialog, with Shift, Ctrl or Alt it begins a line.
pub struct Lines { text: String, at: usize, /** How many rows are seen, in how many cells, and the first of them. */ rows: usize, width: usize, top: usize }

impl Lines {
    /// The most bytes that are typed.
    const MOST: usize = 16 << 10;
    fn before(&self) -> usize { self.text[..self.at].char_indices().next_back().map_or(0, |(at, _)| at) }
    fn after(&self) -> usize { self.text[self.at..].chars().next().map_or(self.at, |c| self.at + c.len_utf8()) }
    // The row the cursor is on, and how far along it.
    fn place(&self, rows: &[(usize, usize)]) -> (usize, usize) {
        let row = rows.iter().rposition(|row| row.0 <= self.at).unwrap_or(0);
        (row, self.text[rows[row].0..self.at].chars().count().min(self.width))
    }
    fn go(&mut self, (from, to): (usize, usize), column: usize, last: bool) {
        // The end of a row that goes on is the beginning of the next one.
        let row = &self.text[from..to];
        let end = if last || self.text[to..].starts_with('\n') { to } else { from + row.char_indices().next_back().map_or(0, |(at, _)| at) };
        self.at = row.char_indices().nth(column).map_or(end, |(at, _)| from + at);
    }
    /// Whether the key is one of its own.
    fn key(&mut self, key: Key) -> bool {
        let rows = wrapped(&self.text, self.width);
        let (row, column) = self.place(&rows);
        let to = match key.code() {
            Code::Up if row > 0 => row - 1,
            Code::Down if row + 1 < rows.len() => row + 1,
            Code::Left => { self.at = self.before(); if key.ctrl() { while self.at > 0 && !(self.text[self.at..].starts_with(char::is_alphanumeric) && !self.text[..self.at].ends_with(char::is_alphanumeric)) { self.at = self.before(); } } return true; }
            Code::Right => { self.at = self.after(); if key.ctrl() { while self.at < self.text.len() && !(self.text[self.at..].starts_with(char::is_alphanumeric) && !self.text[..self.at].ends_with(char::is_alphanumeric)) { self.at = self.after(); } } return true; }
            Code::Home => { self.at = if key.ctrl() { 0 } else { rows[row].0 }; return true; }
            Code::End => { if key.ctrl() { self.at = self.text.len(); } else { self.go(rows[row], usize::MAX, row + 1 == rows.len()); } return true; }
            Code::Backspace => { let from = self.before(); self.text.replace_range(from..self.at, ""); self.at = from; return true; }
            Code::Delete => { let to = self.after(); self.text.replace_range(self.at..to, ""); return true; }
            Code::Enter if key.shift() || key.ctrl() || key.alt() => { self.put('\n'); return true; }
            _ => { let Some(c) = key.text() else { return false }; self.put(c); return true; }
        };
        self.go(rows[to], column, to + 1 == rows.len());
        true
    }
    fn put(&mut self, c: char) { if self.text.len() < Self::MOST { self.text.insert(self.at, c); self.at += c.len_utf8(); } }
    // A press on one of its rows.
    fn press(&mut self, x: usize, y: usize) {
        let rows = wrapped(&self.text, self.width);
        let row = (self.top + y).min(rows.len() - 1);
        self.go(rows[row], x, row + 1 == rows.len());
    }
    // Draws it into so many cells; where the cursor is.
    fn draw(&mut self, grid: &mut Grid, x: usize, y: usize, width: usize, style: Style) -> (usize, usize) {
        // The cursor stands after a full row too.
        self.width = width.saturating_sub(1).max(1);
        let rows = wrapped(&self.text, self.width);
        let (row, column) = self.place(&rows);
        self.top = self.top.min(row).max((row + 1).saturating_sub(self.rows)).min(rows.len().saturating_sub(self.rows));
        for nth in 0..self.rows { grid.text_padded(x, y + nth, rows.get(self.top + nth).map_or("", |&(from, to)| &self.text[from..to]), width, style); }
        (x + column, y + row - self.top)
    }
}

pub enum Field { Text(InputLine), Lines(Lines), Tick(bool), /** One of these. */ Pick(Vec<String>, usize) }

pub struct Form { title: String, /** A line above the fields. */ note: String, fields: Vec<(&'static str, Field)>, focus: usize, pub wrong: Option<String>, /** A line under the fields while nothing is wrong: how what is chosen looks. */ pub sample: Option<(String, Style)>, rows: Rect }

// Where a choice begins after its label.
const PICK: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told { Nothing, Cancel, Go }

impl Field { fn high(&self) -> usize { match self { Field::Text(_) => 2, Field::Lines(lines) => lines.rows + 1, _ => 1 } } }

impl Form {
    pub fn new(title: impl Into<String>) -> Self { Self { title: title.into(), note: String::new(), fields: Vec::new(), focus: 0, wrong: None, sample: None, rows: Rect::default() } }
    pub fn text(mut self, label: &'static str, text: &str) -> Self { let mut line = InputLine::new(); line.set(text); self.fields.push((label, Field::Text(line))); self }
    /// A longer text, of which so many rows are seen.
    pub fn lines(mut self, label: &'static str, text: &str, rows: usize) -> Self { self.fields.push((label, Field::Lines(Lines { text: String::from(text), at: text.len(), rows: rows.max(1), width: 40, top: 0 }))); self }
    pub fn note(mut self, note: String) -> Self { self.note = note; self }
    pub fn pick(mut self, label: &'static str, options: Vec<String>, selected: usize) -> Self { self.fields.push((label, Field::Pick(options, selected))); self }
    pub fn tick(mut self, label: &'static str, on: bool) -> Self { self.fields.push((label, Field::Tick(on))); self }

    pub fn typed(&self, index: usize) -> &str { match self.fields.get(index) { Some((_, Field::Text(line))) => line.as_str(), Some((_, Field::Lines(lines))) => &lines.text, _ => "" } }
    pub fn picked(&self, index: usize) -> usize { match self.fields.get(index) { Some((_, Field::Pick(_, selected))) => *selected, _ => 0 } }
    pub fn ticked(&self, index: usize) -> bool { matches!(self.fields.get(index), Some((_, Field::Tick(true)))) }

    /// Another choice is made without a key.
    pub fn choose(&mut self, index: usize, to: usize) { if let Some((_, Field::Pick(options, selected))) = self.fields.get_mut(index) { *selected = to.min(options.len() - 1); } }

    /// Whether the first or the last field has the keys, and to give them to one.
    pub fn first(&self) -> bool { self.focus == 0 }
    pub fn last(&self) -> bool { self.focus + 1 == self.fields.len() }
    pub fn go(&mut self, focus: usize) { self.focus = focus; }

    pub fn key(&mut self, key: Key) -> Told {
        let count = self.fields.len();
        if let Some((_, Field::Lines(lines))) = self.fields.get_mut(self.focus) { if lines.key(key) { self.wrong = None; return Told::Nothing; } }
        match key.code() {
            Code::Esc | Code::F(10) => return Told::Cancel,
            Code::Enter => return Told::Go,
            Code::Up => self.focus = (self.focus + count - 1) % count,
            Code::Tab if key.shift() => self.focus = (self.focus + count - 1) % count,
            Code::Down | Code::Tab => self.focus = (self.focus + 1) % count,
            _ => match &mut self.fields[self.focus].1 {
                Field::Text(line) => if line.key(key) == Edit::Changed { self.wrong = None; },
                Field::Lines(_) => {}
                Field::Tick(on) => if key.text() == Some(' ') { *on = !*on; },
                Field::Pick(options, selected) => match key.code() {
                    Code::Left => *selected = selected.saturating_sub(1),
                    Code::Right => *selected = (*selected + 1).min(options.len() - 1),
                    Code::Home => *selected = 0,
                    Code::End => *selected = options.len() - 1,
                    // The next one that begins so.
                    _ => if let Some(c) = key.text() { *selected = (1..=options.len()).map(|on| (*selected + on) % options.len()).find(|&at| c == ' ' || options[at].to_lowercase().starts_with(c.to_ascii_lowercase())).unwrap_or(*selected); },
                },
            },
        }
        Told::Nothing
    }

    /// A press on a line goes to it, on a box ticks it.
    pub fn press(&mut self, x: usize, y: usize) -> bool {
        if !self.rows.contains(x, y) { return false; }
        // A line to type in has its label above it.
        let mut row = self.rows.y;
        for (index, (_, field)) in self.fields.iter_mut().enumerate() {
            let height = field.high();
            if y < row + height {
                self.focus = index;
                match field {
                    Field::Tick(on) => *on = !*on,
                    // Its left arrow goes back, the rest of the line on.
                    Field::Pick(options, selected) => *selected = if x < self.rows.x + 3 + PICK { selected.saturating_sub((x >= self.rows.x + PICK) as usize) } else { (*selected + 1).min(options.len() - 1) },
                    Field::Lines(lines) => if y > row { lines.press(x.saturating_sub(self.rows.x + 1), y - row - 1); },
                    Field::Text(_) => {}
                }
                return true;
            }
            row += height;
        }
        false
    }

    /// Draws it as a dialog; returns where the cursor is, and the buttons.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> (Option<(usize, usize)>, Buttons) {
        let noted = if self.note.is_empty() { 0 } else { 2 };
        let inner = dialog(grid, &self.title, 58, self.height() + 4 + noted, theme);
        grid.text_max(inner.x + 1, inner.y, &self.note, inner.w.saturating_sub(2), theme.dialog);
        let foot = Buttons::foot(grid, inner, &["OK", "Cancel"], theme);
        (self.draw_in(grid, Rect::new(inner.x, inner.y + noted, inner.w, inner.h.saturating_sub(noted + 1)), true, theme), foot)
    }
    /// Its lines, without the one for what is wrong.
    pub fn height(&self) -> usize { self.fields.iter().map(|(_, field)| field.high()).sum() }

    /// Draws it into a part of another dialog; `active`: it has the keys.
    pub fn draw_in(&mut self, grid: &mut Grid, inner: Rect, active: bool, theme: &Theme) -> Option<(usize, usize)> {
        self.rows = Rect::new(inner.x, inner.y, inner.w, self.height().min(inner.h));
        let (mut y, mut cursor) = (inner.y, None);
        for (index, (label, field)) in self.fields.iter_mut().enumerate() {
            let focused = active && index == self.focus;
            match field {
                Field::Text(line) => {
                    grid.text_max(inner.x + 1, y, label, inner.w.saturating_sub(2), theme.dialog);
                    let column = line.draw(grid, inner.x + 1, y + 1, inner.w.saturating_sub(2), theme.input);
                    if focused { cursor = Some((column, y + 1)); }
                    y += 2;
                }
                Field::Lines(lines) => {
                    grid.text_max(inner.x + 1, y, label, inner.w.saturating_sub(2), theme.dialog);
                    let at = lines.draw(grid, inner.x + 1, y + 1, inner.w.saturating_sub(2), theme.input);
                    if focused { cursor = Some(at); }
                    y += lines.rows + 1;
                }
                Field::Pick(options, selected) => {
                    let style = if focused { theme.selected } else { theme.dialog };
                    grid.text_max(inner.x + 1, y, label, PICK - 2, theme.dialog);
                    grid.text_padded(inner.x + PICK, y, "", inner.w.saturating_sub(PICK + 1), style);
                    if *selected > 0 { grid.put(inner.x + PICK, y, '◄', style); }
                    if *selected + 1 < options.len() { grid.put((inner.x + inner.w).saturating_sub(2), y, '►', style); }
                    grid.text_max(inner.x + PICK + 2, y, &options[*selected], inner.w.saturating_sub(PICK + 5), style);
                    y += 1;
                }
                Field::Tick(on) => {
                    let style = if focused { theme.selected } else { theme.dialog };
                    let used = grid.text(inner.x + 1, y, if *on { "[x] " } else { "[ ] " }, style);
                    grid.text_max(inner.x + 1 + used, y, label, inner.w.saturating_sub(used + 2), style);
                    y += 1;
                }
            }
        }
        if let Some((text, style)) = self.sample.as_ref().filter(|_| self.wrong.is_none()) { grid.text_centered(Rect::new(inner.x + 1, y, inner.w.saturating_sub(2), 1), y, text, *style); }
        if let Some(wrong) = &self.wrong { grid.text_max(inner.x + 1, y, wrong, inner.w.saturating_sub(2), theme.error); }
        cursor
    }
}
