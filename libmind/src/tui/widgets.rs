//! Widgets over a `Grid`: scrollable list state, input line with history, menu bar, F-key bar, dialogs, progress.
//! They hold state and draw; the program owns the event loop and passes keys in.
use super::{Grid, Line, Rect, Style, Theme};
use crate::abi::{KEY_ENTER, KEY_ESC};
use crate::keys::{Code, Key};

/// Selection and scroll position of a list of `len` items shown in `height` rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListState { pub selected: usize, pub top: usize }

impl ListState {
    /// Moves the selection for navigation keys; returns true if the key was one of them.
    pub fn key(&mut self, key: Key, len: usize, height: usize) -> bool {
        if len == 0 { *self = Self::default(); return matches!(key.code(), Code::Up | Code::Down | Code::PageUp | Code::PageDown | Code::Home | Code::End); }
        let page = height.max(1);
        let last = len - 1;
        self.selected = match key.code() {
            Code::Up => self.selected.saturating_sub(1),
            Code::Down => (self.selected + 1).min(last),
            Code::PageUp => self.selected.saturating_sub(page - 1),
            Code::PageDown => (self.selected + page - 1).min(last),
            Code::Home => 0,
            Code::End => last,
            _ => return false,
        };
        self.scroll(len, height);
        true
    }
    /// Keeps the selection inside `len` and visible in `height` rows.
    pub fn scroll(&mut self, len: usize, height: usize) {
        if len == 0 { *self = Self::default(); return; }
        self.selected = self.selected.min(len - 1);
        let height = height.max(1);
        if self.selected < self.top { self.top = self.selected; }
        if self.selected >= self.top + height { self.top = self.selected + 1 - height; }
        if self.top + height > len { self.top = len.saturating_sub(height); }
    }
    pub fn select(&mut self, index: usize, len: usize, height: usize) { self.selected = index; self.scroll(len, height); }
}

/// What a key did to an input line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit { Unchanged, Changed, Moved, Submit, Cancel, Ignored }

pub const LINE_MAX: usize = 256;

/// One line of UTF-8 text with a cursor: insertion, deletion and movement by character and word.
#[derive(Clone)]
pub struct InputLine { bytes: [u8; LINE_MAX], len: usize, cursor: usize, scroll: usize }

impl Default for InputLine { fn default() -> Self { Self::new() } }

impl InputLine {
    pub const fn new() -> Self { Self { bytes: [0; LINE_MAX], len: 0, cursor: 0, scroll: 0 } }
    pub fn as_str(&self) -> &str { core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("") }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    /// Cursor position in characters.
    pub fn cursor_chars(&self) -> usize { self.as_str()[..self.cursor].chars().count() }
    pub fn clear(&mut self) { self.len = 0; self.cursor = 0; self.scroll = 0; }
    pub fn set(&mut self, text: &str) {
        let mut len = text.len().min(LINE_MAX);
        while !text.is_char_boundary(len) { len -= 1; }
        self.bytes[..len].copy_from_slice(&text.as_bytes()[..len]); self.len = len; self.cursor = len;
    }
    pub fn insert(&mut self, ch: char) -> bool {
        let mut buffer = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buffer).as_bytes();
        if self.len + encoded.len() > LINE_MAX { return false; }
        self.bytes.copy_within(self.cursor..self.len, self.cursor + encoded.len());
        self.bytes[self.cursor..self.cursor + encoded.len()].copy_from_slice(encoded);
        self.len += encoded.len(); self.cursor += encoded.len();
        true
    }
    fn prev(&self, at: usize) -> usize { self.as_str()[..at].char_indices().next_back().map_or(0, |(i, _)| i) }
    fn next(&self, at: usize) -> usize { self.as_str()[at..].chars().next().map_or(at, |c| at + c.len_utf8()) }
    fn word_left(&self) -> usize {
        let text = self.as_str(); let mut at = self.cursor;
        while at > 0 && text[..at].ends_with(' ') { at = self.prev(at); }
        while at > 0 && !text[..at].ends_with(' ') { at = self.prev(at); }
        at
    }
    fn word_right(&self) -> usize {
        let text = self.as_str(); let mut at = self.cursor;
        while at < self.len && !text[at..].starts_with(' ') { at = self.next(at); }
        while at < self.len && text[at..].starts_with(' ') { at = self.next(at); }
        at
    }
    fn remove(&mut self, from: usize, to: usize) {
        self.bytes.copy_within(to..self.len, from); self.len -= to - from; self.cursor = from;
    }
    pub fn key(&mut self, key: Key) -> Edit {
        let before = self.cursor;
        match key.code() {
            Code::Enter => return Edit::Submit,
            Code::Esc => return Edit::Cancel,
            Code::Left if key.ctrl() => self.cursor = self.word_left(),
            Code::Right if key.ctrl() => self.cursor = self.word_right(),
            Code::Left => self.cursor = self.prev(self.cursor),
            Code::Right => self.cursor = self.next(self.cursor),
            Code::Home => self.cursor = 0,
            Code::End => self.cursor = self.len,
            Code::Backspace if key.ctrl() || key.alt() => { let to = self.cursor; let from = self.word_left(); if from == to { return Edit::Unchanged; } self.remove(from, to); return Edit::Changed; }
            Code::Backspace => { if self.cursor == 0 { return Edit::Unchanged; } let from = self.prev(self.cursor); self.remove(from, self.cursor); return Edit::Changed; }
            Code::Delete => { if self.cursor == self.len { return Edit::Unchanged; } let to = self.next(self.cursor); self.remove(self.cursor, to); return Edit::Changed; }
            _ if key.is_ctrl('y') => { if self.len == 0 { return Edit::Unchanged; } self.clear(); return Edit::Changed; }
            _ => return match key.text() { Some(ch) => if self.insert(ch) { Edit::Changed } else { Edit::Unchanged }, None => Edit::Ignored },
        }
        if self.cursor == before { Edit::Unchanged } else { Edit::Moved }
    }
    /// Draws the line in `width` cells, scrolled so the cursor is visible; returns the cursor column.
    pub fn draw(&mut self, grid: &mut Grid, x: usize, y: usize, width: usize, style: Style) -> usize {
        let width = width.max(1);
        let cursor = self.cursor_chars();
        if cursor < self.scroll { self.scroll = cursor; }
        if cursor >= self.scroll + width { self.scroll = cursor + 1 - width; }
        let start = self.as_str().char_indices().nth(self.scroll).map_or(self.len, |(i, _)| i);
        let text = core::str::from_utf8(&self.bytes[start..self.len]).unwrap_or("");
        grid.text_padded(x, y, text, width, style);
        x + cursor - self.scroll
    }
}

/// The last `N` submitted lines, newest last; ↑/↓ walk through them.
pub struct History<const N: usize> { lines: [[u8; LINE_MAX]; N], lens: [usize; N], count: usize, next: usize, browse: Option<usize>, draft: InputLine }

impl<const N: usize> Default for History<N> { fn default() -> Self { Self::new() } }

impl<const N: usize> History<N> {
    pub const fn new() -> Self { Self { lines: [[0; LINE_MAX]; N], lens: [0; N], count: 0, next: 0, browse: None, draft: InputLine::new() } }
    pub fn len(&self) -> usize { self.count }
    pub fn is_empty(&self) -> bool { self.count == 0 }
    /// Line `age` steps back (0 = the newest).
    pub fn get(&self, age: usize) -> Option<&str> {
        if age >= self.count { return None; }
        let index = (self.next + N - 1 - age) % N;
        core::str::from_utf8(&self.lines[index][..self.lens[index]]).ok()
    }
    /// Remembers a submitted line (not empty, not a repeat of the newest).
    pub fn push(&mut self, line: &str) {
        self.browse = None;
        if line.trim().is_empty() || self.get(0) == Some(line) { return; }
        let len = line.len().min(LINE_MAX);
        self.lines[self.next][..len].copy_from_slice(&line.as_bytes()[..len]); self.lens[self.next] = len;
        self.next = (self.next + 1) % N; self.count = (self.count + 1).min(N);
    }
    /// ↑ (older) or ↓ (newer) replaces `line`; the line being typed is kept and comes back after the newest.
    pub fn key(&mut self, key: Key, line: &mut InputLine) -> bool {
        match key.code() {
            Code::Up => {
                let age = self.browse.map_or(0, |a| a + 1);
                if age >= self.count { return true; }
                if self.browse.is_none() { self.draft = line.clone(); }
                let text = self.get(age).unwrap_or("");
                let mut copy = [0u8; LINE_MAX]; let len = text.len(); copy[..len].copy_from_slice(text.as_bytes());
                line.set(core::str::from_utf8(&copy[..len]).unwrap_or(""));
                self.browse = Some(age);
                true
            }
            Code::Down => {
                match self.browse {
                    None => {}
                    Some(0) => { *line = self.draft.clone(); line.cursor = line.len; self.browse = None; }
                    Some(age) => {
                        let text = self.get(age - 1).unwrap_or("");
                        let mut copy = [0u8; LINE_MAX]; let len = text.len(); copy[..len].copy_from_slice(text.as_bytes());
                        line.set(core::str::from_utf8(&copy[..len]).unwrap_or(""));
                        self.browse = Some(age - 1);
                    }
                }
                true
            }
            _ => false,
        }
    }
    /// Stops browsing (after the line was edited).
    pub fn reset(&mut self) { self.browse = None; }
}

/// What the menu bar did with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction { None, Closed, Chosen(usize, usize) }

/// What an item of a menu says in place of its text, if it does: its keys may be the user's.
pub type Says<'s, 't> = &'s dyn Fn(usize, usize) -> Option<&'t str>;

/// A menu bar with drop-down menus (F9 opens it in the tools).
pub struct MenuBar<'a> { pub titles: &'a [&'a str], pub items: &'a [&'a [&'a str]], pub open: bool, pub menu: usize, pub item: usize }

impl<'a> MenuBar<'a> {
    pub const fn new(titles: &'a [&'a str], items: &'a [&'a [&'a str]]) -> Self { Self { titles, items, open: false, menu: 0, item: 0 } }
    pub fn key(&mut self, key: Key) -> MenuAction {
        if !self.open { return MenuAction::None; }
        let count = self.titles.len();
        let items = self.items.get(self.menu).map_or(0, |i| i.len());
        match key.code() {
            Code::Esc | Code::F(9) | Code::F(10) => { self.open = false; return MenuAction::Closed; }
            Code::Left => { self.menu = (self.menu + count - 1) % count; self.item = 0; }
            Code::Right => { self.menu = (self.menu + 1) % count; self.item = 0; }
            Code::Up if items > 0 => self.item = (self.item + items - 1) % items,
            Code::Down if items > 0 => self.item = (self.item + 1) % items,
            Code::Enter if items > 0 => { self.open = false; return MenuAction::Chosen(self.menu, self.item); }
            _ => {}
        }
        MenuAction::None
    }
    // Where each title is on the bar: its first column and width, the spaces around it included.
    fn places(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let mut x = 2;
        self.titles.iter().map(move |title| { let len = title.chars().count(); let place = (x, len + 2); x += len + 3; place })
    }

    // The frame of menu `index` when the bar is on row `y`.
    fn frame(&self, index: usize, y: usize, says: Says) -> Rect {
        let items = self.items.get(index).copied().unwrap_or(&[]);
        let x = self.places().nth(index).map_or(2, |(x, _)| x);
        Rect::new(x, y + 1, items.iter().enumerate().map(|(item, text)| says(index, item).unwrap_or(text).chars().count()).max().unwrap_or(0) + 4, items.len() + 2)
    }

    /// The mouse at cell (x, y), the bar on row `y`; `pressed`: a button went down, else it moved (issue u013). A title
    /// opens its menu (the open one again closes it); an item is chosen; a press elsewhere closes the menu; moving
    /// over an item highlights it. None: the menu is closed and the press was not on a title, so it is not the menu's.
    pub fn pointer(&mut self, x: usize, y: usize, bar: usize, pressed: bool) -> Option<MenuAction> { self.pointer_as(x, y, bar, pressed, &|_, _| None) }
    /// The same with other texts.
    pub fn pointer_as(&mut self, x: usize, y: usize, bar: usize, pressed: bool, says: Says) -> Option<MenuAction> {
        let title = if y == bar { self.places().position(|(at, w)| x >= at && x < at + w) } else { None };
        if !self.open {
            let index = title.filter(|_| pressed)?;
            (self.open, self.menu, self.item) = (true, index, 0);
            return Some(MenuAction::None);
        }
        let frame = self.frame(self.menu, bar, says);
        let item = (frame.contains(x, y) && y > frame.y && y + 1 < frame.bottom()).then(|| y - frame.y - 1);
        match (title, item) {
            (Some(index), _) if pressed && index == self.menu => { self.open = false; Some(MenuAction::Closed) }
            (Some(index), _) if pressed => { (self.menu, self.item) = (index, 0); Some(MenuAction::None) }
            (_, Some(item)) => {
                self.item = item;
                if pressed { self.open = false; Some(MenuAction::Chosen(self.menu, item)) } else { Some(MenuAction::None) }
            }
            _ if pressed => { self.open = false; Some(MenuAction::Closed) }
            _ => Some(MenuAction::None),
        }
    }

    /// Draws the bar on row `y` (always) and the open menu below it.
    pub fn draw(&self, grid: &mut Grid, y: usize, theme: &Theme) { self.draw_as(grid, y, theme, &|_, _| None); }
    /// The same with other texts.
    pub fn draw_as(&self, grid: &mut Grid, y: usize, theme: &Theme, says: Says) {
        grid.fill(Rect::new(0, y, grid.cols, 1), ' ', theme.menu);
        for (index, ((x, _), title)) in self.places().zip(self.titles.iter()).enumerate() {
            let style = if self.open && index == self.menu { theme.menu_selected } else { theme.menu };
            let len = title.chars().count();
            grid.put(x, y, ' ', style); grid.text(x + 1, y, title, style); grid.put(x + 1 + len, y, ' ', style);
            if self.open && index == self.menu {
                let items = self.items.get(index).copied().unwrap_or(&[]);
                let area = self.frame(index, y, says);
                grid.frame(area, Line::Single, theme.menu);
                for (row, item) in items.iter().enumerate() {
                    let style = if row == self.item { theme.menu_selected } else { theme.menu };
                    grid.text_padded(area.x + 1, area.y + 1 + row, "", area.w - 2, style);
                    grid.text(area.x + 2, area.y + 1 + row, says(index, row).unwrap_or(item), style);
                }
            }
        }
    }
}

/// The F-key (1-10) of the button of a ten-slot `fkey_bar` at column `x` on a screen `cols` wide (issue u013).
pub fn fkey_at(cols: usize, x: usize) -> u16 { (x / (cols / 10).max(1)).min(9) as u16 + 1 }

/// The Norton Commander key bar on row `y`: `1Help 2Save ...`; empty labels leave their slot blank.
pub fn fkey_bar(grid: &mut Grid, y: usize, labels: &[&str], theme: &Theme) {
    let slots = labels.len().max(1);
    let width = grid.cols / slots;
    for (index, label) in labels.iter().enumerate() {
        let x = index * width;
        let number = index + 1;
        let digits = if number >= 10 { 2 } else { 1 };
        if digits == 2 { grid.put(x, y, '1', theme.fkey_number); grid.put(x + 1, y, char::from_digit((number % 10) as u32, 10).unwrap_or('0'), theme.fkey_number); }
        else { grid.put(x, y, char::from_digit(number as u32, 10).unwrap_or('0'), theme.fkey_number); }
        let w = if index + 1 == slots { grid.cols - x } else { width }.saturating_sub(digits); // nothing on a grid too narrow for the numbers
        grid.text_padded(x + digits, y, label, w, theme.fkey_label);
    }
}

/// What F1–F10 do alone and with Shift, Ctrl or Alt held (empty labels leave their slot blank).
pub struct KeyBars<'a> { pub plain: [&'a str; 10], pub shift: [&'a str; 10], pub ctrl: [&'a str; 10], pub alt: [&'a str; 10] }

impl<'a> KeyBars<'a> {
    /// The labels for the modifiers held (MOD_*): while Shift, Ctrl or Alt alone is held the bar shows what the
    /// keys do with it, as Norton Commander does; otherwise the plain labels.
    pub fn labels(&self, modifiers: u8) -> &[&'a str; 10] {
        use crate::abi::{MOD_ALT, MOD_CTRL, MOD_SHIFT};
        match modifiers & (MOD_SHIFT | MOD_CTRL | MOD_ALT) { MOD_SHIFT => &self.shift, MOD_CTRL => &self.ctrl, MOD_ALT => &self.alt, _ => &self.plain }
    }
}

/// A dialog frame centred on the grid; returns the area inside the frame.
pub fn dialog(grid: &mut Grid, title: &str, w: usize, h: usize, theme: &Theme) -> Rect {
    let area = grid.area().centered(w, h);
    grid.frame_titled(area, Line::Double, title, theme.dialog_frame, theme.dialog_frame);
    grid.restyle(area.inner(), theme.dialog);
    area.inner()
}

/// The key press a button stands for.
const fn pressed(code: u16, mods: u8) -> Key { Key(crate::keys::event(code, 0, mods)) }

/// Where the buttons of a row were drawn last: a press of the mouse or a finger finds its one here (000-APP-0304).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons { y: usize, places: [(usize, usize); Self::MOST], count: usize }

impl Buttons {
    const MOST: usize = 6;
    fn wide(names: &[&str]) -> usize { names.iter().map(|name| name.chars().count() + 4).sum::<usize>() + names.len().saturating_sub(1) }
    /// `[ Name ]` after `[ Name ]` from the cell (x, y) on; the `selected` one highlighted.
    pub fn draw(grid: &mut Grid, x: usize, y: usize, names: &[&str], selected: Option<usize>, style: Style, highlight: Style) -> Self {
        let mut buttons = Self { y, ..Self::default() };
        let mut from = x;
        for (index, name) in names.iter().enumerate().take(Self::MOST) {
            let style = if selected == Some(index) { highlight } else { style };
            let mut to = from + grid.text(from, y, "[ ", style);
            to += grid.text(to, y, name, style);
            to += grid.text(to, y, " ]", style);
            (buttons.places[index], buttons.count) = ((from, to), index + 1);
            from = to + 1;
        }
        buttons
    }
    /// A row of them in the middle of a dialog's last line, for the keys that work wherever the cursor is.
    pub fn foot(grid: &mut Grid, inner: Rect, names: &[&str], theme: &Theme) -> Self {
        let y = inner.bottom().saturating_sub(1);
        Self::draw(grid, inner.x + inner.w.saturating_sub(Self::wide(names)) / 2, y, names, None, theme.dialog, theme.selected)
    }
    /// What the keys do, in words that can be pressed as well: `Enter: go to   Esc: close`.
    pub fn words(grid: &mut Grid, x: usize, y: usize, width: usize, words: &[&str], style: Style) -> Self {
        let mut buttons = Self { y, ..Self::default() };
        let mut from = x;
        for (index, word) in words.iter().enumerate().take(Self::MOST) {
            let to = from + grid.text_max(from, y, word, (x + width).saturating_sub(from), style);
            (buttons.places[index], buttons.count) = ((from, to), index + 1);
            from = to + 3;
        }
        buttons
    }
    /// The button at a cell.
    pub fn at(&self, x: usize, y: usize) -> Option<usize> { self.places[..self.count].iter().position(|&(from, to)| y == self.y && (from..to).contains(&x)) }
    /// A press at a cell chooses the button there; the key that takes it.
    pub fn choose(&self, x: usize, y: usize, selected: &mut usize) -> Option<Key> { self.at(x, y).map(|index| { *selected = index; pressed(KEY_ENTER, 0) }) }
    /// The key the button at a cell stands for: Enter for the first, Esc for the others.
    pub fn answer(&self, x: usize, y: usize) -> Option<Key> { self.keyed(x, y, &[(KEY_ENTER, 0)]) }
    /// The same with the keys and modifiers of each, Esc for those after them.
    pub fn keyed(&self, x: usize, y: usize, keys: &[(u16, u8)]) -> Option<Key> { self.at(x, y).map(|index| keys.get(index).map_or(pressed(KEY_ESC, 0), |&(code, mods)| pressed(code, mods))) }
}

/// A message box: lines of text and a row of buttons, the `selected` one highlighted; returns where the buttons are.
pub fn message(grid: &mut Grid, title: &str, lines: &[&str], buttons: &[&str], selected: usize, theme: &Theme) -> Buttons {
    let text_w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let w = text_w.max(Buttons::wide(buttons)).max(title.chars().count() + 4) + 6;
    let inner = dialog(grid, title, w, lines.len() + 4, theme);
    for (row, line) in lines.iter().enumerate() { grid.text_centered(inner, inner.y + row, line, theme.dialog); }
    let x = inner.x + inner.w.saturating_sub(Buttons::wide(buttons)) / 2;
    Buttons::draw(grid, x, inner.bottom().saturating_sub(1), buttons, Some(selected), theme.dialog, theme.selected)
}

/// Left/Right/Tab move between `count` buttons; Enter picks, Esc cancels.
pub fn buttons_key(key: Key, selected: &mut usize, count: usize) -> Option<Option<usize>> {
    match key.code() {
        Code::Left => { *selected = (*selected + count - 1) % count; None }
        Code::Right | Code::Tab => { *selected = (*selected + 1) % count; None }
        Code::Enter => Some(Some(*selected)),
        Code::Esc => Some(None),
        _ => None,
    }
}

/// A dialog with a prompt, an input line and the buttons OK and Cancel (`Buttons::answer`); returns the cursor's place
/// for the terminal and the buttons'.
pub fn input_dialog(grid: &mut Grid, title: &str, prompt: &str, line: &mut InputLine, width: usize, theme: &Theme) -> ((usize, usize), Buttons) {
    let inner = dialog(grid, title, width, 5, theme);
    grid.text(inner.x + 1, inner.y, prompt, theme.dialog);
    let column = line.draw(grid, inner.x + 1, inner.y + 1, inner.w - 2, theme.input);
    ((column, inner.y + 1), Buttons::foot(grid, inner, &["OK", "Cancel"], theme))
}

/// Progress bar with a percentage at its right.
pub fn progress(grid: &mut Grid, x: usize, y: usize, width: usize, done: u64, total: u64, fill: Style, empty: Style) {
    let percent = if total == 0 { 100 } else { (done.min(total) * 100 / total) as usize };
    let bar = width.saturating_sub(5);
    grid.bar(x, y, bar, done, total.max(1), fill, empty);
    let mut text = crate::util::FixedBuf::<8>::new();
    let _ = core::fmt::Write::write_fmt(&mut text, format_args!("{:>4}%", percent));
    grid.text(x + bar, y, core::str::from_utf8(text.as_bytes()).unwrap_or(""), empty);
}
