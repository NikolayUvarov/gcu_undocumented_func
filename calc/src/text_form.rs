//! The dialog that says how a text file is read (259-APP-0303): what parts its cells, its encoding, its decimal sign and
//! the order of its dates; under them its first rows as they come out.
use crate::charset::{self, Charset};
use crate::csv::{self, Reading, SEPARATORS};
use crate::files::Parsed;
use crate::form::{Form, Told};
use crate::formula::At;
use crate::keys::Key;
use crate::tui::widgets::{dialog, Buttons};
use crate::tui::{Grid, Rect, Theme};
use crate::value::{Locale, Value};
use alloc::string::String;
use alloc::vec::Vec;

/// The rows that are shown.
pub const SHOWN: usize = 10;
const WIDE: usize = 76;
/// The widest a column is shown.
const COLUMN: usize = 24;

pub struct TextForm { form: Form, /** The first rows as they are read so. */ first: Option<Parsed>, /** The way they were asked for. */ tried: Option<Reading> }

impl TextForm {
    /// `reading`: how the file was read, and `first` its first rows; what it does not say was looked for in them.
    pub fn new(first: Result<Parsed, String>, reading: Reading, locale: Locale) -> Self {
        let first = first.ok();
        let found = first.as_ref().map_or(reading, |first| first.reading);
        let (separator, charset, comma) = (found.separator.unwrap_or(','), found.charset.unwrap_or(Charset::Utf8), found.comma.unwrap_or(locale.comma));
        let known = SEPARATORS.iter().position(|&sign| sign == separator);
        let mut typed = String::new();
        if known.is_none() { typed.push(separator); }
        let form = Form::new("")
            .pick("Parted by", SEPARATORS.iter().map(|&sign| csv::parted_by(sign)).chain([String::from("the sign below")]).collect(), known.unwrap_or(SEPARATORS.len()))
            .text("Another sign:", &typed)
            .pick("Encoding", charset::ALL.iter().map(|charset| String::from(charset.name())).collect(), charset::ALL.iter().position(|&one| one == charset).unwrap_or(0))
            .pick("Numbers", ["1.5", "1,5"].map(String::from).to_vec(), comma as usize)
            .pick("Dates", ["12/24/2026", "24/12/2026"].map(String::from).to_vec(), reading.day_first.unwrap_or(locale.russian) as usize);
        let mut form = Self { form, first, tried: None };
        form.tried = form.reading().ok();
        form
    }

    /// The way the dialog says.
    pub fn reading(&self) -> Result<Reading, &'static str> {
        let separator = match SEPARATORS.get(self.form.picked(0)) {
            Some(&sign) => sign,
            None => match self.form.typed(1).chars().next() { None => return Err("type the sign between the cells"), Some('"') => return Err("quotes are around a cell, not between two"), Some(sign) => sign },
        };
        Ok(Reading { separator: Some(separator), charset: Some(charset::ALL[self.form.picked(2)]), comma: Some(self.form.picked(3) == 1), day_first: Some(self.form.picked(4) == 1) })
    }
    /// The file cannot be read so.
    pub fn refuse(&mut self, why: String) { self.form.wrong = Some(why); }

    /// The way to read it that is asked for now, if it is another one than that of the rows shown.
    pub fn next(&mut self) -> Option<Reading> {
        match self.reading() {
            Ok(reading) => { let new = self.tried != Some(reading); self.tried = Some(reading); new.then_some(reading) }
            Err(why) => { (self.first, self.tried) = (None, None); self.refuse(String::from(why)); None }
        }
    }
    /// The rows read that way.
    pub fn show(&mut self, first: Result<Parsed, String>) { (self.first, self.form.wrong) = match first { Ok(first) => (Some(first), None), Err(why) => (None, Some(why)) }; }

    pub fn key(&mut self, key: Key) -> Told {
        let typed = String::from(self.form.typed(1));
        let told = self.form.key(key);
        // A sign that is typed is the one.
        if self.form.typed(1) != typed { self.form.choose(0, SEPARATORS.len()); }
        told
    }
    /// A press of the mouse; false: nothing came of it.
    pub fn press(&mut self, x: usize, y: usize) -> bool { self.form.press(x, y) }

    /// Draws it; returns where the cursor is, and the buttons.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> (Option<(usize, usize)>, Buttons) {
        let fields = self.form.height();
        let rows = SHOWN.min(grid.rows.saturating_sub(fields + 6)).max(1);
        let inner = dialog(grid, "How the text is read", WIDE.min(grid.cols.saturating_sub(2)), fields + rows + 4, theme);
        let cursor = self.form.draw_in(grid, Rect::new(inner.x, inner.y, inner.w, fields + 1), true, theme);
        let sheet = Rect::new(inner.x + 1, inner.y + fields + 1, inner.w.saturating_sub(2), rows);
        for y in sheet.y..sheet.bottom() { grid.text_padded(sheet.x, y, "", sheet.w, theme.panel); }
        if let Some(first) = &self.first { table(first, grid, sheet, theme); }
        (cursor, Buttons::foot(grid, inner, &["Read it so", "Leave it as it is"], theme))
    }
}

// The cells as the sheet has them: numbers and dates at the right, texts at the left.
fn table(first: &Parsed, grid: &mut Grid, area: Rect, theme: &Theme) {
    let book = &first.book;
    let sheet = book.sheets()[0];
    let (columns, rows) = book.sheet(sheet).map_or((0, 0), |held| held.used());
    let (mut x, right) = (area.x, area.x + area.w);
    for column in 0..columns {
        if x >= right { break; }
        let cells: Vec<(String, bool)> = (0..rows.min(area.h as u32)).map(|row| { let at = At { sheet, column, row }; (book.shown(at).0.chars().take(COLUMN).map(|c| if c.is_control() { ' ' } else { c }).collect(), matches!(book.value(at), Value::Number(_))) }).collect();
        let wide = cells.iter().map(|(text, _)| text.chars().count()).max().unwrap_or(0).max(1).min(right - x);
        for (row, (text, is_number)) in cells.iter().enumerate() {
            let y = area.y + row;
            if *is_number { grid.text_right(x + wide, y, text, theme.panel); } else { grid.text_max(x, y, text, wide, theme.panel); }
            if x + wide < right { grid.put(x + wide, y, '│', theme.panel); }
        }
        x += wide + 1;
    }
}
