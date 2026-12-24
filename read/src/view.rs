//! read's screen (266-APP-0274) on mind::tui, on its own screen or in a wm window: a page of the text under its name, how
//! far it is, and over them, when they are asked for, the buttons, a question or a list; and the texts read before.
use crate::buttons::{self, lines, place, Buttons, Press};
use crate::book::Place;
use crate::charset;
use crate::find::Hit;
use crate::keep::Kept;
use crate::layout::Kind;
use crate::pages::{self, Pager, BETWEEN};
use crate::text::Text;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, POINTER_LEFT};
use mind::input::Pointer;
use mind::keys::{Code, Key};
use mind::tui::widgets::{dialog, input_dialog, Edit, InputLine, ListState};
use mind::tui::{Grid, Line, Rect, Style, Terminal, DARK};

/// What a key or a press on the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Next, Previous, Scroll(isize), Home, End,
    /// Words to find, a part of the way to go to: asked for, and typed.
    Find, Percent, Typed,
    Again, Before,
    Mark, Marks, Charsets, Lines, Back, Shelf, Quit,
    /// A row of the list shown is taken, or removed.
    Take(usize), Remove(usize),
    /// How far through the text to go, in thousandths.
    Go(usize),
}

const READING: Buttons<Act> = &[("/ find", Act::Find), ("N next found", Act::Again), ("P found before", Act::Before), ("G go to %", Act::Percent), ("B back", Act::Back), ("M mark here", Act::Mark), ("L marks", Act::Marks),
    ("E encoding", Act::Charsets), ("W lines of the file", Act::Lines), ("S texts read", Act::Shelf), ("Q close", Act::Quit)];
const SHELF: Buttons<Act> = &[("Enter read", Act::Take(0)), ("D forget", Act::Remove(0)), ("Q close", Act::Quit)];
const MENU: &str = " Menu ";
/// Cells of the bottom line's percentage.
const PERCENT: usize = 9;

/// What is shown over the page.
enum Over { Nothing, Menu, Asked(Act, InputLine), List(Act, Vec<String>, ListState) }

/// The text being read.
pub struct Reading { pub title: String, pub text: Text, pub pager: Pager, pub kept: Kept, pub hit: Option<Hit> }

pub struct View { term: Terminal, over: Over, /** What became of the last thing asked, until the next. */ pub said: String, shelf: ListState, button: Press }

impl View {
    pub fn open(info: &BootInfo) -> Option<Self> {
        let mut term = Terminal::open(info, "read")?;
        mind::input::pointer(true);
        term.show_pointer(true);
        Some(Self { term, over: Over::Nothing, said: String::new(), shelf: ListState::default(), button: Press::default() })
    }

    pub fn title(&mut self, title: &str) { self.term.set_title(title); }

    /// Asks for words or a number.
    pub fn ask(&mut self, what: Act, text: &str) {
        let mut line = InputLine::new();
        line.set(text);
        self.over = Over::Asked(what, line);
        wants_text(true);
    }
    pub fn list(&mut self, what: Act, rows: Vec<String>, selected: usize) { self.over = Over::List(what, rows, ListState { selected, top: 0 }); }
    /// What was asked for and typed, or the list's kind; the page alone is shown again.
    pub fn done(&mut self) -> Option<(Act, String)> {
        wants_text(false);
        match core::mem::replace(&mut self.over, Over::Nothing) { Over::Asked(what, line) => Some((what, String::from(line.as_str()))), Over::List(what, ..) => Some((what, String::new())), _ => None }
    }

    /// What a key asks for while a text is read.
    pub fn key(&mut self, key: Key) -> Option<Act> {
        let room = self.list_room();
        match &mut self.over {
            Over::Asked(_, line) => return match line.key(key) { Edit::Submit => Some(Act::Typed), Edit::Cancel => { self.done(); None } _ => None },
            Over::List(what, rows, state) => {
                if state.key(key, rows.len(), room) { return None; }
                let selected = state.selected;
                return match key.code() {
                    Code::Enter if !rows.is_empty() => Some(Act::Take(selected)),
                    Code::Esc => { self.done(); None }
                    _ if *what == Act::Marks && !rows.is_empty() && (key.code() == Code::Delete || letter(key) == Some('D')) => Some(Act::Remove(selected)),
                    _ => None,
                };
            }
            Over::Menu if key.code() == Code::Esc => { self.over = Over::Nothing; return None; }
            _ => {}
        }
        let act = match key.code() {
            Code::PageDown | Code::Right => Act::Next,
            Code::PageUp | Code::Left => Act::Previous,
            Code::Down => Act::Scroll(1),
            Code::Up => Act::Scroll(-1),
            Code::Home => Act::Home,
            Code::End => Act::End,
            Code::Backspace => Act::Back,
            Code::Esc => Act::Quit,
            Code::F(7) => if key.shift() { Act::Again } else { Act::Find },
            Code::F(1) | Code::Tab | Code::Menu | Code::Enter => { self.over = if matches!(self.over, Over::Menu) { Over::Nothing } else { Over::Menu }; return None; }
            _ if key.char() == Some(' ') => Act::Next,
            _ if key.is_ctrl('f') => Act::Find,
            _ => { let letter = letter(key)?; READING.iter().find(|(text, _)| text.starts_with(letter))?.1 }
        };
        self.over = Over::Nothing;
        Some(act)
    }

    /// A pointer event while a text is read: the wheel moves by lines; a press left of the middle goes a page back, right
    /// of it one on, in the middle shows the buttons, and on the bar at the bottom goes there.
    pub fn pointer(&mut self, p: Pointer) -> Option<Act> {
        let press = self.button.down(p.buttons & POINTER_LEFT != 0);
        let (cols, rows, room) = (self.term.cols(), self.term.rows(), self.list_room());
        if p.wheel != 0 {
            return match &mut self.over {
                Over::List(_, rows, state) => { state.select(state.selected.saturating_add_signed(p.wheel as isize), rows.len(), room); None }
                Over::Nothing => Some(Act::Scroll(p.wheel as isize * 3)),
                _ => None,
            };
        }
        if !press { return None; }
        let area = Rect::new(0, 0, cols, rows);
        match &mut self.over {
            Over::Menu => {
                let from = rows.saturating_sub(1 + lines(READING, cols));
                self.over = Over::Nothing;
                return if (from..rows.saturating_sub(1)).contains(&p.y) { buttons::at(READING, cols, p.x, p.y - from) } else { None };
            }
            Over::Asked(..) => { if !area.centered(ASKED.0, ASKED.1).contains(p.x, p.y) { self.done(); } return None; }
            Over::List(_, rows, state) => {
                let inner = list_area(area, rows).inner();
                if !inner.contains(p.x, p.y) { self.done(); return None; }
                let row = state.top + p.y - inner.y;
                if row >= rows.len() { return None; }
                state.select(row, rows.len(), room);
                return Some(Act::Take(row));
            }
            Over::Nothing => {}
        }
        if p.y + 1 == rows {
            let bar = bar(cols);
            if p.x >= cols.saturating_sub(MENU.len()) { self.over = Over::Menu; return None; }
            return bar.contains(&p.x).then(|| Act::Go((p.x - bar.start) * 1000 / (bar.len() - 1).max(1)));
        }
        if p.x < cols / 3 { Some(Act::Previous) } else if p.x >= cols - cols / 3 { Some(Act::Next) } else { self.over = Over::Menu; None }
    }

    // The rows a list over the page has.
    fn list_room(&self) -> usize { match &self.over { Over::List(_, rows, _) => list_area(Rect::new(0, 0, self.term.cols(), self.term.rows()), rows).inner().h, _ => 1 } }

    /// The page, and what is over it.
    pub fn draw(&mut self, reading: &mut Reading) {
        let theme = DARK;
        let mut cursor = None;
        let mut grid = self.term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        grid.clear(theme.panel);
        // The name above and the bar below have a line each, and on a high screen an empty one beside it.
        let beside = (rows >= 16) as usize;
        let (setting, margin) = pages::setting(cols, rows.saturating_sub(2 + 2 * beside), reading.text.as_is);
        if reading.pager.setting() != setting { reading.pager.set(&reading.text, setting); }
        let page = reading.pager.page(&reading.text);
        grid.fill(Rect::new(0, 0, cols, 1), ' ', theme.status);
        let how = if reading.text.charset == charset::Charset::Utf8 { "" } else { reading.text.charset.name() };
        let title = grid.text_max(1, 0, &reading.title, cols.saturating_sub(2), theme.status);
        if title + how.len() + 4 < cols { grid.text_right(cols - 1, 0, how, theme.status); }
        for (nth, column) in page.columns.iter().enumerate() {
            let x = margin + nth * (setting.width + BETWEEN);
            for (y, &spot) in column.iter().enumerate().map(|(y, spot)| (1 + beside + y, spot)) {
                let Some(line) = reading.pager.line(&reading.text, spot) else { continue };
                if line.kind == Kind::Blank { continue; }
                let next = Place { chapter: spot.chapter, at: line.at + (line.to - line.from) };
                if x > 0 && reading.kept.marks.iter().any(|mark| (Place { chapter: spot.chapter, at: line.at }..next).contains(&mark.place)) { grid.put(x - 1, y, '●', theme.accent); }
                let found = reading.hit.filter(|hit| hit.place.chapter == spot.chapter && hit.block == line.block);
                let mut at = x + line.indent;
                for (i, ch) in reading.pager.chapter(&reading.text, spot.chapter).shown(&line) {
                    grid.put(at, y, ch, if found.is_some_and(|hit| (hit.from..hit.to).contains(&i)) { theme.selected } else { theme.panel });
                    at += 1;
                }
                if line.hyphen { grid.put(at, y, '-', theme.panel); }
            }
        }
        if rows > 1 {
            let far = reading.pager.thousandths(&reading.text);
            let y = rows - 1;
            grid.text(1, y, &percent(far), theme.accent);
            if self.said.is_empty() { let bar = bar(cols); grid.bar(bar.start, y, bar.len(), far as u64, 1000, theme.accent, Style::new(theme.dim.fg, theme.dialog.bg)); }
            else { grid.text_max(PERCENT, y, &self.said, cols.saturating_sub(PERCENT + MENU.len() + 1), theme.accent); }
            grid.text_right(cols, y, MENU, theme.menu);
        }
        match &mut self.over {
            Over::Nothing => {}
            Over::Menu => {
                let high = lines(READING, cols);
                let from = rows.saturating_sub(1 + high);
                grid.fill(Rect::new(0, from, cols, high), ' ', theme.dialog);
                for (x, line, text, _) in place(READING, cols) { button(&mut grid, x, from + line, text, theme.dialog); }
            }
            Over::Asked(what, line) => {
                let (title, prompt) = if *what == Act::Find { ("Find", "Words to find, in any case:") } else { ("Go to", "How far through the text, in %:") };
                cursor = Some(input_dialog(&mut grid, title, prompt, line, ASKED.0, &theme));
            }
            Over::List(what, rows, state) => {
                let area = list_area(grid.area(), rows);
                let inner = dialog(&mut grid, if *what == Act::Marks { "Marks: Enter goes, D removes" } else { "Encoding" }, area.w, area.h, &theme);
                state.scroll(rows.len(), inner.h);
                for (y, (index, row)) in rows.iter().enumerate().skip(state.top).take(inner.h).enumerate() {
                    grid.text_padded(inner.x, inner.y + y, row, inner.w, if index == state.selected { theme.selected } else { theme.dialog });
                }
            }
        }
        self.term.set_cursor(cursor);
        self.term.present();
    }

    /// The texts read before, the last first.
    pub fn draw_shelf(&mut self, kept: &[Kept]) {
        let theme = DARK;
        let mut grid = self.term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        grid.clear(theme.panel);
        let foot = rows.saturating_sub(lines(SHELF, cols));
        grid.frame_titled(Rect::new(0, 0, cols, foot), Line::Double, "read", theme.frame, theme.header);
        let width = cols.saturating_sub(4);
        if !self.said.is_empty() { grid.text_max(2, 1, &self.said, width, theme.accent); }
        else { grid.text_max(2, 1, if kept.is_empty() { "No text has been read yet" } else { "Texts read, the last first" }, width, theme.dim); }
        if kept.is_empty() { grid.text_max(2, 3, "Enter on a text in fm opens it here, as read FILE does", width, theme.panel); }
        let room = foot.saturating_sub(SHELF_TOP + 1);
        self.shelf.scroll(kept.len(), room);
        for (y, (index, one)) in kept.iter().enumerate().skip(self.shelf.top).take(room).enumerate() {
            let style = if index == self.shelf.selected { theme.selected } else { theme.panel };
            grid.fill(Rect::new(1, SHELF_TOP + y, cols.saturating_sub(2), 1), ' ', style);
            let far = percent(one.thousandths);
            grid.text_max(2, SHELF_TOP + y, crate::title(&one.path), width.saturating_sub(far.len() + 2), style);
            grid.text_right(cols.saturating_sub(2), SHELF_TOP + y, &far, style);
        }
        for (x, line, text, _) in place(SHELF, cols) { button(&mut grid, x, foot + line, text, theme.panel); }
        self.term.set_cursor(None);
        self.term.present();
    }

    fn shelf_room(&self) -> usize { self.term.rows().saturating_sub(lines(SHELF, self.term.cols()) + SHELF_TOP + 1) }

    /// What a key asks for on the shelf of `count` texts.
    pub fn shelf_key(&mut self, key: Key, count: usize) -> Option<Act> {
        let room = self.shelf_room();
        if self.shelf.key(key, count, room) { return None; }
        let selected = self.shelf.selected;
        match key.code() {
            Code::Esc => Some(Act::Quit),
            Code::Enter if count > 0 => Some(Act::Take(selected)),
            Code::Delete if count > 0 => Some(Act::Remove(selected)),
            _ => match letter(key)? { 'Q' => Some(Act::Quit), 'D' if count > 0 => Some(Act::Remove(selected)), _ => None },
        }
    }
    pub fn shelf_pointer(&mut self, p: Pointer, count: usize) -> Option<Act> {
        let (press, room, cols) = (self.button.down(p.buttons & POINTER_LEFT != 0), self.shelf_room(), self.term.cols());
        if p.wheel != 0 { self.shelf.select(self.shelf.selected.saturating_add_signed(p.wheel as isize * 3), count, room); }
        if !press { return None; }
        let foot = self.term.rows().saturating_sub(lines(SHELF, cols));
        if p.y >= foot {
            return match buttons::at(SHELF, cols, p.x, p.y - foot)? { Act::Take(_) if count > 0 => Some(Act::Take(self.shelf.selected)), Act::Remove(_) if count > 0 => Some(Act::Remove(self.shelf.selected)), Act::Quit => Some(Act::Quit), _ => None };
        }
        let row = p.y.checked_sub(SHELF_TOP).filter(|&y| y < room)? + self.shelf.top;
        if row >= count { return None; }
        self.shelf.select(row, count, room);
        Some(Act::Take(row))
    }

    /// The pointer drawn where it is now (a window's manager draws its own).
    pub fn settle(&mut self) { if !mind::windowed::active() { self.term.present(); } }
}

/// The first row of the texts read.
const SHELF_TOP: usize = 3;
/// The size of a question.
const ASKED: (usize, usize) = (46, 5);

// In a window: its manager may show an on-screen keyboard.
fn wants_text(on: bool) { if let Some(surface) = mind::windowed::surface() { surface.set_wants_text(on); } }

// The letter of a button, in either layout.
fn letter(key: Key) -> Option<char> { key.latin().map(|ch| ch.to_ascii_uppercase()) }

fn percent(thousandths: usize) -> String { format!("{}.{} %", thousandths / 10, thousandths % 10) }

// The cells of the bottom line's bar.
fn bar(cols: usize) -> core::ops::Range<usize> { let end = cols.saturating_sub(MENU.len() + 1); PERCENT.min(end)..end }

fn list_area(area: Rect, rows: &[String]) -> Rect {
    let width = rows.iter().map(|row| row.chars().count()).max().unwrap_or(0).max(30);
    area.centered((width + 2).min(area.w), (rows.len().max(1) + 2).min(area.h.saturating_sub(2).max(3)))
}

fn button(grid: &mut Grid, x: usize, y: usize, text: &str, style: Style) {
    let key = text.split(' ').next().unwrap_or("").chars().count();
    grid.text(x, y, text, style);
    grid.restyle(Rect::new(x, y, key, 1), Style::new(DARK.header.fg, style.bg));
}
