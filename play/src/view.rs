//! play's screen (268-APP-0255) on mind::tui, on its own screen or in a wm window: the file playing, its format and
//! tags, where it is in it, the list with each refused file's reason, and the buttons. A press on them, on the bar or on
//! a file does what its key does (268-APP-0259).
use crate::layout::{buttons, Act, Layout, Press};
use crate::queue::{Queue, Repeat};
use crate::source::clock;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use mind::abi::BootInfo;
use mind::input::Pointer;
use mind::tui::{Line, Rect, Style, Terminal, DARK};

/// What is playing, as the screen shows it.
#[derive(Default)]
pub struct Now { pub index: usize, pub format: String, pub tags: String, pub position: u64, pub total: u64, pub rate: u32, pub paused: bool }

pub struct View {
    term: Option<Terminal>, pub files: Vec<String>, pub notes: Vec<String>, pub now: Now, pub queue: Queue,
    // As the last frame was drawn; the list's first row once the wheel moved it; the button; the pointer moved.
    layout: Layout, pub scroll: Option<usize>, button: Press, moved: bool,
}

impl View {
    pub fn open(info: &BootInfo, files: Vec<String>) -> Self {
        let notes = files.iter().map(|_| String::new()).collect();
        let queue = Queue::new(files.len());
        let mut term = Terminal::open(info, "play");
        if let Some(term) = term.as_mut() { mind::input::pointer(true); term.show_pointer(true); }
        Self { term, files, notes, now: Now::default(), queue, layout: Layout::default(), scroll: None, button: Press::default(), moved: false }
    }

    /// A pointer event: the wheel moves the list, a press asks for what is under it.
    pub fn pointer(&mut self, p: Pointer) -> Option<Act> {
        let press = self.button.down(p.buttons & mind::abi::POINTER_LEFT != 0);
        self.moved = true;
        if p.wheel != 0 { self.scroll = Some(self.layout.scrolled(p.wheel)); self.draw(); return None; }
        if press { self.layout.at(p.x, p.y) } else { None }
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
        let mut title = String::new();
        let _ = write!(title, "play — {}/{}{}{}", now.index + 1, self.files.len(),
                       match self.queue.repeat { Repeat::Off => "", Repeat::All => " · repeat all", Repeat::One => " · repeat one" }, if self.queue.shuffled() { " · shuffled" } else { "" });
        let area = Rect::new(0, 0, cols, rows - 1);
        grid.frame_titled(area, Line::Double, &title, theme.frame, theme.header);
        let inner = area.inner();
        let ((m, s), (tm, ts)) = (clock(now.position, now.rate), clock(now.total, now.rate));
        let (mut left, mut right) = (String::new(), String::new());
        let _ = write!(left, "{} {}:{:02} ", if now.paused { "||" } else { "> " }, m, s);
        let _ = write!(right, " {}:{:02}", tm, ts);
        let layout = Layout::new(cols, rows, left.chars().count(), right.chars().count(), self.files.len(), now.index, self.scroll);
        let (x, width) = (layout.x, layout.width);
        let name = self.files.get(now.index).map_or("", String::as_str);
        let lines = [(name, theme.accent), (now.format.as_str(), theme.dim), (now.tags.as_str(), theme.panel)];
        for (row, (text, style)) in lines.into_iter().enumerate().take(inner.h) { grid.text_max(x, inner.y + row, text, width, style); }
        if layout.has_line() {
            grid.text(x, layout.line, &left, theme.panel);
            // The track on a lighter ground, so that what is left of the file shows too.
            grid.bar(layout.bar, layout.line, layout.bar_width, now.position.min(now.total), now.total.max(1), theme.accent, Style::new(theme.dim.fg, theme.dialog.bg));
            grid.text(layout.bar + layout.bar_width, layout.line, &right, theme.panel);
        }
        for (row, i) in (layout.first..self.files.len()).take(layout.room).enumerate() {
            let mut line = String::new();
            let _ = write!(line, "{}{:>3} {}", if i == now.index { "> " } else { "  " }, i + 1, self.files[i]);
            if !self.notes[i].is_empty() { let _ = write!(line, " — {}", self.notes[i]); }
            let style = if i == now.index { theme.accent } else if self.notes[i].is_empty() { theme.panel } else { theme.dim };
            grid.text_max(x, layout.top + row, &line, width, style);
        }
        grid.text_padded(0, rows - 1, "", cols, theme.status);
        for (x, text, _) in buttons(cols) { grid.text(x, rows - 1, text, theme.status); }
        self.layout = layout;
        term.present();
    }
}
