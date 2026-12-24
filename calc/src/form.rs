//! A dialog of a few lines to type in and boxes to tick (259-APP-0289).
use crate::keys::{Code, Key};
use crate::tui::widgets::{dialog, Edit, InputLine};
use crate::tui::{Grid, Rect, Theme};
use alloc::string::String;
use alloc::vec::Vec;

pub enum Field { Text(InputLine), Tick(bool) }

pub struct Form { title: &'static str, fields: Vec<(&'static str, Field)>, focus: usize, pub wrong: Option<String>, rows: Rect }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told { Nothing, Cancel, Go }

impl Form {
    pub fn new(title: &'static str) -> Self { Self { title, fields: Vec::new(), focus: 0, wrong: None, rows: Rect::default() } }
    pub fn text(mut self, label: &'static str, text: &str) -> Self { let mut line = InputLine::new(); line.set(text); self.fields.push((label, Field::Text(line))); self }
    pub fn tick(mut self, label: &'static str, on: bool) -> Self { self.fields.push((label, Field::Tick(on))); self }

    pub fn typed(&self, index: usize) -> &str { match self.fields.get(index) { Some((_, Field::Text(line))) => line.as_str(), _ => "" } }
    pub fn ticked(&self, index: usize) -> bool { matches!(self.fields.get(index), Some((_, Field::Tick(true)))) }

    pub fn key(&mut self, key: Key) -> Told {
        let count = self.fields.len();
        match key.code() {
            Code::Esc | Code::F(10) => return Told::Cancel,
            Code::Enter => return Told::Go,
            Code::Up => self.focus = (self.focus + count - 1) % count,
            Code::Tab if key.shift() => self.focus = (self.focus + count - 1) % count,
            Code::Down | Code::Tab => self.focus = (self.focus + 1) % count,
            _ => match &mut self.fields[self.focus].1 {
                Field::Text(line) => if line.key(key) == Edit::Changed { self.wrong = None; },
                Field::Tick(on) => if key.text() == Some(' ') { *on = !*on; },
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
            let height = if matches!(field, Field::Text(_)) { 2 } else { 1 };
            if y < row + height { self.focus = index; if let Field::Tick(on) = field { *on = !*on; } return true; }
            row += height;
        }
        false
    }

    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let inner = dialog(grid, self.title, 58, self.height() + 3, theme);
        self.draw_in(grid, inner, theme)
    }
    // Its lines, without the one for what is wrong.
    fn height(&self) -> usize { self.fields.iter().map(|(_, field)| if matches!(field, Field::Text(_)) { 2 } else { 1 }).sum() }

    /// Draws it into a part of another dialog.
    pub fn draw_in(&mut self, grid: &mut Grid, inner: Rect, theme: &Theme) -> Option<(usize, usize)> {
        self.rows = Rect::new(inner.x, inner.y, inner.w, self.height().min(inner.h));
        let (mut y, mut cursor) = (inner.y, None);
        for (index, (label, field)) in self.fields.iter_mut().enumerate() {
            let focused = index == self.focus;
            match field {
                Field::Text(line) => {
                    grid.text_max(inner.x + 1, y, label, inner.w.saturating_sub(2), theme.dialog);
                    let column = line.draw(grid, inner.x + 1, y + 1, inner.w.saturating_sub(2), theme.input);
                    if focused { cursor = Some((column, y + 1)); }
                    y += 2;
                }
                Field::Tick(on) => {
                    let style = if focused { theme.selected } else { theme.dialog };
                    let used = grid.text(inner.x + 1, y, if *on { "[x] " } else { "[ ] " }, style);
                    grid.text_max(inner.x + 1 + used, y, label, inner.w.saturating_sub(used + 2), style);
                    y += 1;
                }
            }
        }
        if let Some(wrong) = &self.wrong { grid.text_max(inner.x + 1, y, wrong, inner.w.saturating_sub(2), theme.error); }
        cursor
    }
}
