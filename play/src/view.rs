//! play's screen (268-APP-0255) on mind::tui, on its own screen or in a wm window: the file playing, its format and
//! tags, where it is in it, the list with each refused file's reason, and the buttons. A press on them, on the bar or on
//! a file does what its key does (268-APP-0259). In the list's place the kept lists show, or the name to keep this one
//! under is typed (268-APP-0260); the file plays on meanwhile. The cover in the file's tags shows beside them (268-APP-0264).

use crate::buttons::{place, Press};
use crate::keep::Keep;
use crate::layout::{Act, Buttons, Layout, LISTS, NAMING, PLAYING};
use crate::level::Levels;
use crate::queue::{Kept, Queue, Repeat};
use crate::source::clock;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use mind::abi::BootInfo;
use mind::input::Pointer;
use mind::keys::{Code, Key};
use mind::own::Directory;
use mind::picture::Picture;
use mind::tui::widgets::{Edit, InputLine, ListState};
use mind::tui::{Line, Rect, Style, Terminal, DARK};

/// The most dots of a cover kept across and down: twice what the largest on the screen has.
pub const COVER: (usize, usize) = (128, 128);

/// What is playing, as the screen shows it.
#[derive(Default)]
pub struct Now { pub index: usize, pub format: String, pub level: String, pub tags: String, pub position: u64, pub total: u64, pub rate: u32, pub paused: bool }

/// What the list's place shows: the files, the name being typed, or the kept lists.
enum Pane { Files, Name(InputLine), Lists(Vec<String>, ListState) }

pub struct View {
    term: Option<Terminal>, pub files: Vec<String>, pub notes: Vec<String>, pub now: Now, pub queue: Queue, pub levels: Levels, /** In per cent of its own. */ pub speed: u32, pane: Pane, cover: Option<Picture>,
    /// What is still to be written to its own directory, and that directory; none for a program run by its path.
    pub keep: Keep, pub own: Option<Directory>,
    /// With no file to play: why, and what the window then offers (268-APP-0269).
    pub nothing: (String, Buttons),
    // A line under the tags until the next key or press: what became of a list.
    said: String,
    /// The name of a list already kept that Enter was pressed on once: a second time replaces it.
    pub replaces: String,
    // As the last frame was drawn; the first row once the wheel moved it; the button; the pointer moved.
    layout: Layout, scroll: Option<usize>, button: Press, moved: bool,
}

impl View {
    pub fn open(info: &BootInfo, kept: Kept, index: usize) -> Self {
        let mut term = Terminal::open(info, "play");
        if let Some(term) = term.as_mut() { mind::input::pointer(true); term.show_pointer(true); }
        let mut view = Self {
            term, keep: Keep::default(), own: Directory::open(), files: Vec::new(), notes: Vec::new(), now: Now::default(), queue: Queue::new(0), levels: Levels::Off, speed: 100, pane: Pane::Files, cover: None, nothing: (String::new(), PLAYING), said: String::new(), replaces: String::new(),
            layout: Layout::default(), scroll: None, button: Press::default(), moved: false,
        };
        view.take(kept, index);
        view
    }

    /// The list to play from now on, at file `index`.
    pub fn take(&mut self, kept: Kept, index: usize) {
        self.queue = Queue::kept(&kept, index);
        self.notes = kept.files.iter().map(|_| String::new()).collect();
        self.files = kept.files;
        (self.pane, self.scroll) = (Pane::Files, None);
    }

    /// File `index` begins.
    pub fn begin(&mut self, index: usize) {
        self.now.index = index;
        if let Pane::Files = self.pane { self.scroll = None; }
    }

    /// Whether there is a screen to show anything on.
    pub fn shows(&self) -> bool { self.term.is_some() }

    /// The cover of the file playing, or that it has none.
    pub fn set_cover(&mut self, cover: Option<Picture>) {
        if cover.is_none() && self.cover.is_none() { return; }
        self.cover = cover;
        self.draw();
    }

    /// Asks for the name to keep the list under, `offered` typed already.
    pub fn ask_name(&mut self, offered: &str) {
        let mut line = InputLine::new();
        line.set(offered);
        (self.pane, self.scroll) = (Pane::Name(line), None);
        self.replaces.clear();
        self.draw();
    }

    /// Shows the kept lists.
    pub fn show_lists(&mut self, names: Vec<String>) {
        let selected = if let Pane::Lists(_, state) = &self.pane { state.selected.min(names.len().saturating_sub(1)) } else { 0 };
        (self.pane, self.scroll) = (Pane::Lists(names, ListState { selected, top: 0 }), None);
        self.draw();
    }

    /// Back to the files, saying what became of a list.
    pub fn leave(&mut self, said: String) { (self.pane, self.scroll, self.said) = (Pane::Files, None, said); self.draw(); }

    /// Says it with the pane as it is.
    pub fn say(&mut self, said: String) { self.said = said; self.draw(); }

    /// The name typed, or the kept list picked.
    pub fn name(&self) -> Option<String> {
        match &self.pane { Pane::Files => None, Pane::Name(line) => Some(String::from(line.as_str())), Pane::Lists(names, state) => names.get(state.selected).cloned() }
    }

    /// What a key asks for.
    pub fn key(&mut self, key: Key) -> Option<Act> {
        self.said.clear();
        let letter = key.latin().map(|c| c.to_ascii_lowercase());
        match &mut self.pane {
            Pane::Files => match key.code() {
                Code::Esc => Some(Act::Quit),
                Code::Enter => Some(Act::Next),
                Code::Left => Some(Act::Back),
                Code::Right => Some(Act::On),
                _ if key.char() == Some(' ') => Some(Act::Pause),
                _ => PLAYING.iter().find(|(text, _)| text.as_bytes()[1] == b' ' && letter == Some(text.as_bytes()[0].to_ascii_lowercase() as char)).map(|&(_, act)| act),
            },
            Pane::Name(line) => match line.key(key) { Edit::Submit => Some(Act::Keep), Edit::Cancel => Some(Act::Leave), Edit::Ignored => None, _ => { self.draw(); None } },
            Pane::Lists(names, state) => match key.code() {
                Code::Esc => Some(Act::Leave),
                Code::Enter => Some(Act::Load),
                Code::Delete => Some(Act::Remove),
                _ if letter == Some('l') || letter == Some('q') => Some(Act::Leave),
                _ => { if state.key(key, names.len(), self.layout.room) { self.scroll = None; self.draw(); } None }
            },
        }
    }

    /// A pointer event: the wheel moves the list, a press asks for what is under it.
    pub fn pointer(&mut self, p: Pointer) -> Option<Act> {
        let press = self.button.down(p.buttons & mind::abi::POINTER_LEFT != 0);
        self.moved = true;
        if p.wheel != 0 { self.scroll = Some(self.layout.scrolled(p.wheel)); self.draw(); return None; }
        if !press { return None; }
        self.said.clear();
        match (self.layout.at(p.x, p.y)?, &mut self.pane) {
            // The first press picks a list, so that it can be removed too; one on the list picked plays it.
            (Act::Row(row), Pane::Lists(_, state)) => { if state.selected == row { return Some(Act::Load); } state.selected = row; self.draw(); None }
            (act, _) => Some(act),
        }
    }

    /// After the events are read: the pointer drawn where it is now, or the frame at the window's new size.
    pub fn settle(&mut self) {
        let moved = core::mem::replace(&mut self.moved, false);
        if mind::windowed::resize_pending() { self.draw(); }
        else if moved && !mind::windowed::active() { if let Some(term) = self.term.as_mut() { term.present(); } }
    }

    pub fn draw(&mut self) {
        let Some(term) = self.term.as_mut() else { return };
        let theme = DARK;
        let mut grid = term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        grid.clear(theme.panel);
        if rows < 3 { return; }
        let now = &self.now;
        let ((m, s), (tm, ts)) = (clock(now.position, now.rate), clock(now.total, now.rate));
        let (mut left, mut right, mut title) = (String::new(), String::new(), String::new());
        let _ = write!(left, "{} {}:{:02} ", if now.paused { "||" } else { "> " }, m, s);
        let _ = write!(right, " {}:{:02}", tm, ts);
        let idle = self.files.is_empty();
        if idle { title.push_str("play"); } else { let _ = write!(title, "play — {}/{}{}{}{}{}", now.index + 1, self.files.len(),
                       match self.queue.repeat { Repeat::Off => "", Repeat::All => " · repeat all", Repeat::One => " · repeat one" }, if self.queue.shuffled() { " · shuffled" } else { "" },
                       match self.levels { Levels::Off => "", Levels::Track => " · levels by track", Levels::Album => " · levels by album" }, if self.speed == 100 { String::new() } else { alloc::format!(" · {}x", mind::stretch::times(self.speed)) }); }
        let format = if now.level.is_empty() { now.format.clone() } else { alloc::format!("{} · {}", now.format, now.level) };
        let (buttons, count, current) = match &self.pane {
            Pane::Files => (if idle { self.nothing.1 } else { PLAYING }, self.files.len(), now.index),
            Pane::Name(_) => (NAMING, 0, 0),
            Pane::Lists(names, state) => (LISTS, names.len(), state.selected),
        };
        let fit = self.cover.as_ref().map(|cover| |cols, rows| cover.fit(cols, rows));
        let layout = Layout::new(cols, rows, buttons, left.chars().count(), right.chars().count(), count, current, self.scroll, fit.as_ref().map(|fit| fit as &dyn Fn(usize, usize) -> (usize, usize)));
        let (x, width) = (layout.x, layout.width);
        let area = Rect::new(0, 0, cols, layout.frame);
        grid.frame_titled(area, Line::Double, &title, theme.frame, theme.header);
        let inner = area.inner();
        let name = self.files.get(now.index).unwrap_or(&self.nothing.0).as_str();
        let lines = [(name, theme.accent), (format.as_str(), theme.dim), (now.tags.as_str(), theme.panel), (self.said.as_str(), theme.accent)];
        for (row, (text, style)) in lines.into_iter().enumerate().take(inner.h) { grid.text_max(x, inner.y + row, text, width, style); }
        if layout.has_line() && !idle {
            grid.text(x, layout.line, &left, theme.panel);
            // The track on a lighter ground, so that what is left of the file shows too.
            grid.bar(layout.bar, layout.line, layout.bar_width, now.position.min(now.total), now.total.max(1), theme.accent, Style::new(theme.dim.fg, theme.dialog.bg));
            grid.text(layout.bar + layout.bar_width, layout.line, &right, theme.panel);
        }
        if let (Some(cover), Some((x, y, w, h))) = (&self.cover, layout.cover) {
            for (column, row, ch, fg, bg) in cover.cells(w, h) { grid.put(x + column, y + row, ch, Style::new(fg, bg)); }
        }
        let mut cursor = None;
        match &mut self.pane {
            Pane::Files => for (row, i) in (layout.first..count).take(layout.room).enumerate() {
                let mut line = String::new();
                let _ = write!(line, "{}{:>3} {}", if i == now.index { "> " } else { "  " }, i + 1, self.files[i]);
                if !self.notes[i].is_empty() { let _ = write!(line, " — {}", self.notes[i]); }
                let style = if i == now.index { theme.accent } else if self.notes[i].is_empty() { theme.panel } else { theme.dim };
                grid.text_max(x, layout.top + row, &line, width, style);
            },
            Pane::Name(line) => if layout.room > 1 {
                grid.text_max(x, layout.top, "Keep this list under the name:", width, theme.panel);
                cursor = Some((line.draw(&mut grid, x, layout.top + 1, width.min(42), theme.input), layout.top + 1));
            },
            Pane::Lists(names, state) => {
                if names.is_empty() && layout.room > 0 { grid.text_max(x, layout.top, "No list is kept: K keeps the one that plays.", width, theme.dim); }
                for (row, i) in (layout.first..count).take(layout.room).enumerate() {
                    grid.text_padded(x, layout.top + row, &names[i], width, if i == state.selected { theme.selected } else { theme.panel });
                }
            }
        }
        for line in layout.frame..rows { grid.text_padded(0, line, "", cols, theme.status); }
        for (x, line, text, _) in place(buttons, cols) { if layout.frame + line < rows { grid.text(x, layout.frame + line, text, theme.status); } }
        self.layout = layout;
        term.set_cursor(cursor);
        term.present();
    }
}
