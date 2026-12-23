//! play's screen (268-APP-0255) on mind::tui, on its own screen or in a wm window: the file playing, its format and
//! tags, where it is in it, and the list with each refused file's reason.
use crate::source::clock;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use mind::abi::BootInfo;
use mind::tui::{Line, Rect, Style, Terminal, DARK};

/// What is playing, as the screen shows it.
#[derive(Default)]
pub struct Now { pub index: usize, pub format: String, pub tags: String, pub position: u64, pub total: u64, pub rate: u32, pub paused: bool }

pub struct View { term: Option<Terminal>, pub files: Vec<String>, pub notes: Vec<String>, pub now: Now }

impl View {
    pub fn open(info: &BootInfo, files: Vec<String>) -> Self {
        let notes = files.iter().map(|_| String::new()).collect();
        Self { term: Terminal::open(info, "play"), files, notes, now: Now::default() }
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
        let _ = write!(title, "play — {}/{}", now.index + 1, self.files.len());
        let area = Rect::new(0, 0, cols, rows - 1);
        grid.frame_titled(area, Line::Double, &title, theme.frame, theme.header);
        let inner = area.inner();
        let (x, width) = (inner.x + 1, inner.w.saturating_sub(2));
        let name = self.files.get(now.index).map_or("", String::as_str);
        let lines = [(name, theme.accent), (now.format.as_str(), theme.dim), (now.tags.as_str(), theme.panel)];
        for (row, (text, style)) in lines.into_iter().enumerate().take(inner.h) { grid.text_max(x, inner.y + row, text, width, style); }
        if inner.h > 4 {
            let ((m, s), (tm, ts)) = (clock(now.position, now.rate), clock(now.total, now.rate));
            let (mut left, mut right) = (String::new(), String::new());
            let _ = write!(left, "{} {}:{:02} ", if now.paused { "||" } else { "> " }, m, s);
            let _ = write!(right, " {}:{:02}", tm, ts);
            let y = inner.y + 4;
            let bar = width.saturating_sub(left.chars().count() + right.chars().count());
            let at = x + grid.text(x, y, &left, theme.panel);
            // The track on a lighter ground, so that what is left of the file shows too.
            grid.bar(at, y, bar, now.position.min(now.total), now.total.max(1), theme.accent, Style::new(theme.dim.fg, theme.dialog.bg));
            grid.text(at + bar, y, &right, theme.panel);
        }
        // The list, the file playing kept in view.
        let top = inner.y + 6;
        let room = inner.bottom().saturating_sub(top);
        let first = now.index.saturating_sub(room / 2).min(self.files.len().saturating_sub(room));
        for (row, i) in (first..self.files.len()).take(room).enumerate() {
            let mut line = String::new();
            let _ = write!(line, "{}{:>3} {}", if i == now.index { "> " } else { "  " }, i + 1, self.files[i]);
            if !self.notes[i].is_empty() { let _ = write!(line, " — {}", self.notes[i]); }
            let style = if i == now.index { theme.accent } else if self.notes[i].is_empty() { theme.panel } else { theme.dim };
            grid.text_max(x, top + row, &line, width, style);
        }
        grid.text_padded(0, rows - 1, " Space pause  ←/→ 10 s  N next  P previous  Q stop", cols, theme.status);
        term.present();
    }
}
