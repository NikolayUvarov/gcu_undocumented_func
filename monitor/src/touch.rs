//! What a press of the mouse or a finger on a monitor's screen stands for (000-APP-0305). Each place is noted as it is
//! drawn, with its key, so that a press does what that key does and nothing is written twice.
use crate::keys::{event, Key};
use crate::tui::widgets::Buttons;
use crate::tui::{Grid, Rect, Theme};
use alloc::vec::Vec;

/// The key a word names: none, a character or a KEY_* code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does { Nothing, Types(char), Key(u16) }

/// A word at the foot of the screen and what a press on it does.
pub type Word = (&'static str, Does);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place { Nothing, Key(Key), /** A line of the list. */ Row(usize), /** A button of a question. */ Button(usize) }

/// A press that has not ended: where it was, the line it is on now, whether it has moved, and whether it was on the
/// line chosen already.
#[derive(Clone, Copy, Debug)]
struct Held { on: Place, y: usize, moved: bool, again: bool }

/// What the pointer did, for a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did { Nothing, Press(Place), /** The line chosen was pressed again and let go. */ Take, /** So many lines down, or up below 0. */ Scroll(isize) }

/// Lines a step of the wheel moves.
const WHEEL: isize = 3;

/// Where the screen can be pressed, as it was drawn last.
#[derive(Default)]
pub struct Places { keys: Vec<(Rect, Key)>, rows: Rect, first: usize, buttons: Buttons, over: bool, any: Option<Key>, held: Option<Held> }

pub fn key(does: Does) -> Option<Key> {
    match does { Does::Nothing => None, Does::Types(ch) => Some(Key(event(0, ch as u32, 0))), Does::Key(code) => Some(Key(event(code, 0, 0))) }
}

// Where each word goes: (column, line, index). Two cells apart, on a further line where there is no room, up to `most`.
fn layout(words: &[Word], width: usize, most: usize) -> (Vec<(usize, usize, usize)>, usize) {
    let (mut out, mut x, mut y) = (Vec::with_capacity(words.len()), 1, 0);
    for (index, (word, _)) in words.iter().enumerate() {
        let wide = word.chars().count();
        if x > 1 && x + wide > width { if y + 1 == most { break; } (x, y) = (1, y + 1); }
        out.push((x, y, index));
        x += wide + 2;
    }
    (out, y + 1)
}

fn most(grid: &Grid) -> usize { (grid.rows / 6).clamp(1, 4) }

impl Places {
    /// The screen is drawn anew.
    pub fn begin(&mut self) { *self = Self { held: self.held.take(), keys: core::mem::take(&mut self.keys), ..Self::default() }; self.keys.clear(); }

    pub fn note(&mut self, area: Rect, does: Does) { if let Some(key) = key(does) { self.keys.push((area, key)); } }

    /// The list's lines are in `area`, the first of them `first`.
    pub fn list(&mut self, area: Rect, first: usize) { (self.rows, self.first) = (area, first); }

    /// A window was drawn over everything: nothing under it is pressed. A press anywhere gives `any`.
    pub fn over(&mut self, any: Does) { self.keys.clear(); (self.rows, self.over, self.any) = (Rect::default(), true, key(any)); }

    /// As `over`, for a question with buttons.
    pub fn ask(&mut self, buttons: Buttons) { self.over(Does::Nothing); self.buttons = buttons; }

    /// Lines the words at the foot take.
    pub fn foot_lines(grid: &Grid, words: &[Word]) -> usize { layout(words, grid.cols, most(grid)).1 }

    /// The words at the foot of the screen; a notice stands there instead of them until the next key or press.
    pub fn foot(&mut self, grid: &mut Grid, words: &[Word], notice: Option<&str>, theme: &Theme) {
        let (places, lines) = layout(words, grid.cols, most(grid));
        let top = grid.rows.saturating_sub(lines);
        let whole = Rect::new(0, top, grid.cols, lines);
        grid.fill(whole, ' ', theme.status);
        if let Some(notice) = notice {
            grid.text_max(1, top, notice, grid.cols.saturating_sub(2), theme.status);
            self.keys.push((whole, Key(event(0, 0, 0)))); // no key a tool knows: it only takes the notice away
            return;
        }
        for (x, y, index) in places {
            let (word, does) = words[index];
            grid.text(x, top + y, word, theme.status);
            self.note(Rect::new(x, top + y, word.chars().count(), 1), does);
        }
    }

    /// The first line: the tool's name and its views, each with the digit that shows it. Where they do not fit, the name
    /// is left out and a title keeps its first word.
    pub fn tabs(&mut self, grid: &mut Grid, name: &str, titles: &[&str], selected: usize, theme: &Theme) {
        let short = |title: &str| title.match_indices(' ').nth(1).map_or(title.len(), |(at, _)| at);
        let wide = |cut: bool| titles.iter().map(|title| (if cut { &title[..short(title)] } else { *title }).chars().count() + 3).sum::<usize>();
        let from = name.chars().count() + 3;
        let (mut x, cut) = if from + wide(false) <= grid.cols + 1 { (from, false) } else { (0, wide(false) > grid.cols + 1) };
        grid.fill(Rect::new(0, 0, grid.cols, 1), ' ', theme.status);
        if x > 0 { grid.text(1, 0, name, theme.status); }
        for (index, title) in titles.iter().enumerate() {
            let title = if cut { &title[..short(title)] } else { *title };
            let wide = title.chars().count();
            let style = if index == selected { theme.menu_selected } else { theme.status };
            grid.fill(Rect::new(x, 0, wide + 2, 1), ' ', style);
            grid.text(x + 1, 0, title, style);
            self.note(Rect::new(x, 0, wide + 2, 1), Does::Types((b'1' + index as u8) as char));
            x += wide + 3;
        }
    }

    pub fn at(&self, x: usize, y: usize) -> Place {
        if let Some(index) = self.buttons.at(x, y) { return Place::Button(index); }
        if let Some(key) = self.any { return Place::Key(key); }
        if let Some((_, key)) = self.keys.iter().rev().find(|(area, _)| area.contains(x, y)) { return Place::Key(*key); }
        if self.rows.contains(x, y) { Place::Row(self.first + y - self.rows.y) } else { Place::Nothing }
    }

    /// The line under the press was the chosen one.
    pub fn again(&mut self) { if let Some(held) = &mut self.held { held.again = true; } }

    /// The pointer at a cell, its button held or not, and the wheel's steps. A press answers at once; the line chosen is
    /// taken when it is let go, since a drag moves the list.
    pub fn pointer(&mut self, x: usize, y: usize, held: bool, wheel: i32) -> Did {
        if wheel != 0 { return if self.over { Did::Nothing } else { Did::Scroll(wheel as isize * WHEEL) }; }
        match (held, self.held) {
            (true, None) => {
                let on = self.at(x, y);
                self.held = Some(Held { on, y, moved: false, again: false });
                if on == Place::Nothing { Did::Nothing } else { Did::Press(on) }
            }
            (true, Some(press)) => {
                if self.over || y == press.y || matches!(press.on, Place::Key(_) | Place::Button(_)) { return Did::Nothing; }
                self.held = Some(Held { y, moved: true, ..press });
                Did::Scroll(press.y as isize - y as isize)
            }
            (false, Some(press)) => {
                self.held = None;
                if press.again && !press.moved { Did::Take } else { Did::Nothing }
            }
            (false, None) => Did::Nothing,
        }
    }
}
