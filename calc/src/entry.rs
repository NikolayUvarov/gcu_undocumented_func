//! What is typed into a cell (259-APP-0289): the text with a cursor in it, the references the arrows and the mouse put
//! there, and the `$` that F4 goes round.
use crate::formula::{column_name, Area, At, LENGTH};
use crate::functions;
use crate::keys::{Code, Key};
use crate::work::area_name;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A cell or a range being pointed at, and where its name is in the text, in characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointed { pub from: At, pub to: At, start: usize, end: usize }

#[derive(Clone, Debug, Default)]
pub struct Entry { text: Vec<char>, pub cursor: usize, /** The arrows go along the text, not to other cells. */ pub inside: bool, pub pointed: Option<Pointed>, /** The first character shown. */ scroll: usize }

impl Entry {
    pub fn new(text: &str, inside: bool) -> Self { let text: Vec<char> = text.chars().collect(); Self { cursor: text.len(), text, inside, pointed: None, scroll: 0 } }
    pub fn text(&self) -> String { self.text.iter().collect() }
    pub fn is_formula(&self) -> bool { self.text.first() == Some(&'=') && self.text.len() > 1 || self.text == ['='] }

    pub fn insert(&mut self, text: &str) {
        self.pointed = None;
        for c in text.chars().filter(|c| !c.is_control()) { if self.text.len() <= 4 * LENGTH { self.text.insert(self.cursor, c); self.cursor += 1; } }
    }

    /// A key that changes the text or goes along it; false for the others.
    pub fn key(&mut self, key: Key) -> bool {
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
        let left = |text: &[char], mut at: usize| { while at > 0 && !word(text[at - 1]) { at -= 1; } while at > 0 && word(text[at - 1]) { at -= 1; } at };
        match key.code() {
            Code::Backspace if key.ctrl() => { let to = left(&self.text, self.cursor); self.text.drain(to..self.cursor); self.cursor = to; }
            Code::Backspace => { if self.cursor > 0 { self.cursor -= 1; self.text.remove(self.cursor); } }
            Code::Delete => { if self.cursor < self.text.len() { self.text.remove(self.cursor); } }
            Code::Left if self.inside && key.ctrl() => self.cursor = left(&self.text, self.cursor),
            Code::Right if self.inside && key.ctrl() => { let mut at = self.cursor; while at < self.text.len() && !word(self.text[at]) { at += 1; } while at < self.text.len() && word(self.text[at]) { at += 1; } self.cursor = at; }
            Code::Left if self.inside => self.cursor = self.cursor.saturating_sub(1),
            Code::Right if self.inside => self.cursor = (self.cursor + 1).min(self.text.len()),
            Code::Home if self.inside => self.cursor = 0,
            Code::End if self.inside => self.cursor = self.text.len(),
            Code::Char => match key.text() { Some(c) => self.insert(c.encode_utf8(&mut [0; 4])), None => return false },
            _ => return false,
        }
        self.pointed = None;
        true
    }

    /// Whether a cell can be pointed at here: in a formula, after a sign that wants a value; `comma`: numbers have a
    /// decimal comma, so it is none.
    pub fn may_point(&self, comma: bool) -> bool {
        if self.pointed.is_some() { return true; }
        if !self.is_formula() { return false; }
        // Not in a text in quotes.
        if self.text[..self.cursor].iter().filter(|&&c| c == '"').count() % 2 == 1 { return false; }
        let before = self.text[..self.cursor].iter().rev().find(|c| !c.is_whitespace());
        let after = self.text.get(self.cursor);
        before.is_some_and(|c| "=+-\u{2212}*/^&<>(;:".contains(*c) || *c == ',' && !comma) && !after.is_some_and(|c| c.is_alphanumeric() || *c == '$')
    }

    /// The name of these cells goes in where the cursor is, or takes the place of the last ones pointed at; `sheet` is
    /// put before it.
    pub fn point(&mut self, from: At, to: At, sheet: &str) {
        let (start, end) = self.pointed.map_or((self.cursor, self.cursor), |pointed| (pointed.start, pointed.end));
        let area = Area { sheet: from.sheet, columns: (from.column.min(to.column), from.column.max(to.column)), rows: (from.row.min(to.row), from.row.max(to.row)) };
        let name: Vec<char> = format!("{}{}", sheet, area_name(area)).chars().collect();
        let length = name.len();
        self.text.splice(start..end, name);
        self.cursor = start + length;
        self.pointed = Some(Pointed { from, to, start, end: start + length });
    }

    /// F4: the reference at the cursor goes from A1 to $A$1, A$1, $A1 and A1 again.
    pub fn fix(&mut self) -> bool {
        let part = |c: &char| c.is_ascii_alphanumeric() || *c == '$';
        let start = self.text[..self.cursor].iter().rposition(|c| !part(c)).map_or(0, |at| at + 1);
        let end = self.text[self.cursor..].iter().position(|c| !part(c)).map_or(self.text.len(), |at| self.cursor + at);
        let word: String = self.text[start..end].iter().collect();
        let Some((column, row, fixed_column, fixed_row)) = cell_in(&word) else { return false };
        let (fixed_column, fixed_row) = match (fixed_column, fixed_row) { (false, false) => (true, true), (true, true) => (false, true), (false, true) => (true, false), (true, false) => (false, false) };
        let new: Vec<char> = format!("{}{}{}{}", if fixed_column { "$" } else { "" }, column_name(column), if fixed_row { "$" } else { "" }, row + 1).chars().collect();
        self.cursor = start + new.len();
        self.text.splice(start..end, new);
        self.pointed = None;
        true
    }

    /// The functions whose names begin as the word at the cursor.
    pub fn offered(&self) -> impl Iterator<Item = &'static str> {
        let start = self.text[..self.cursor].iter().rposition(|c| !c.is_ascii_alphanumeric() && *c != '.').map_or(0, |at| at + 1);
        let word: String = self.text[start..self.cursor].iter().collect::<String>().to_ascii_uppercase();
        let good = self.is_formula() && word.len() >= 2 && word.starts_with(|c: char| c.is_ascii_alphabetic()) && self.text[..start].iter().filter(|&&c| c == '"').count() % 2 == 0 && !self.text.get(self.cursor).is_some_and(|c| c.is_alphanumeric() || *c == '(') && (start == 0 || self.text[start - 1] != '$');
        functions::ALL.iter().map(|function| function.name).filter(move |name| good && name.starts_with(&*word))
    }
    /// The first of them goes in, with its (.
    pub fn complete(&mut self) -> bool {
        let Some(name) = self.offered().next() else { return false };
        while self.cursor > 0 && (self.text[self.cursor - 1].is_ascii_alphanumeric() || self.text[self.cursor - 1] == '.') { self.cursor -= 1; self.text.remove(self.cursor); }
        self.insert(name);
        self.insert("(");
        true
    }

    /// The part of the text that is seen in `width` columns, and the cursor's column in it.
    pub fn seen(&mut self, width: usize) -> (String, usize) {
        let width = width.max(1);
        if self.cursor < self.scroll { self.scroll = self.cursor; }
        if self.cursor >= self.scroll + width { self.scroll = self.cursor + 1 - width; }
        self.scroll = self.scroll.min((self.text.len() + 1).saturating_sub(width));
        (self.text[self.scroll..].iter().take(width).collect(), self.cursor - self.scroll)
    }
}

// `$B$7`: its column and row, and which of them are fixed.
fn cell_in(word: &str) -> Option<(u32, u32, bool, bool)> {
    let fixed_column = word.starts_with('$');
    let rest = word.strip_prefix('$').unwrap_or(word);
    let digits = rest.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, row) = rest.split_at(digits);
    let fixed_row = row.starts_with('$');
    let row: u32 = row.strip_prefix('$').unwrap_or(row).parse().ok()?;
    if letters.is_empty() || letters.len() > 3 || !(1..=crate::formula::ROWS).contains(&row) { return None; }
    let column = letters.bytes().fold(0, |column, c| column * 26 + (c.to_ascii_uppercase() - b'A') as u32 + 1);
    (column <= crate::formula::COLUMNS).then(|| (column - 1, row - 1, fixed_column, fixed_row))
}
