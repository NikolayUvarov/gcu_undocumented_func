//! rec's screen (269-APP-0270) on mind::tui, on its own screen or in a wm window: whether it records, for how long and
//! into which file, the level of each channel, the marks and what was lost, the recordings there are, and the buttons.
use crate::buttons::{self, lines, place, Buttons, Press};
use crate::level::FLOOR;
use crate::names;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::BootInfo;
use mind::input::Pointer;
use mind::keys::{Code, Key};
use mind::tui::{Line, Rect, Style, Terminal, DARK};

/// What a key or a press on the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act { Record, Pause, Mark, Stop, Quit }

/// What `rec` does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doing { #[default] Nothing, Recording, Paused }

impl Doing {
    fn buttons(self) -> Buttons<Act> {
        match self {
            Doing::Nothing => &[("R record", Act::Record), ("Q close", Act::Quit)],
            Doing::Recording => &[("Space pause", Act::Pause), ("M mark", Act::Mark), ("S stop", Act::Stop), ("Q stop and close", Act::Quit)],
            Doing::Paused => &[("Space go on", Act::Pause), ("M mark", Act::Mark), ("S stop", Act::Stop), ("Q stop and close", Act::Quit)],
        }
    }
}

/// A recording there is.
pub struct Kept { pub name: String, pub ms: u64, pub bytes: u64, pub channels: u16, pub marks: usize, pub lost: usize }

/// What the screen shows above the list.
#[derive(Default)]
pub struct Now { pub doing: Doing, pub name: String, pub ms: u64, pub detail: String, pub levels: [(i32, i32); 2], pub notes: String }

const RED: u32 = 0x00FF6060;
const GREEN: u32 = 0x0060E080;

pub struct View {
    term: Option<Terminal>, pub now: Now, pub kept: Vec<Kept>,
    /// What became of the last thing asked, until the next.
    pub said: String,
    first: usize, frame: usize, cols: usize, room: usize, button: Press, moved: bool,
}

impl View {
    pub fn open(info: &BootInfo) -> Self {
        let mut term = Terminal::open(info, "rec");
        if let Some(term) = term.as_mut() { mind::input::pointer(true); term.show_pointer(true); }
        Self { term, now: Now::default(), kept: Vec::new(), said: String::new(), first: 0, frame: 0, cols: 0, room: 0, button: Press::default(), moved: false }
    }

    /// Whether there is a screen, and so keys to be told by.
    pub fn shows(&self) -> bool { self.term.is_some() }

    /// What a key asks for: its button's first letter, Space, or Esc.
    pub fn key(&mut self, key: Key) -> Option<Act> {
        let buttons = self.now.doing.buttons();
        let letter = key.latin().map(|c| c.to_ascii_uppercase());
        match key.code() {
            Code::Esc => Some(Act::Quit),
            Code::Up => { self.scroll(-1); None }
            Code::Down => { self.scroll(1); None }
            _ if key.char() == Some(' ') => buttons.iter().map(|b| b.1).find(|&act| act == Act::Pause),
            _ => buttons.iter().find(|(text, _)| text.as_bytes()[1] == b' ' && letter == Some(text.as_bytes()[0] as char)).map(|&(_, act)| act),
        }
    }

    /// A pointer event: the wheel moves the list, a press asks for what the button under it says.
    pub fn pointer(&mut self, p: Pointer) -> Option<Act> {
        let press = self.button.down(p.buttons & mind::abi::POINTER_LEFT != 0);
        self.moved = true;
        if p.wheel != 0 { self.scroll(p.wheel as isize * 3); return None; }
        (press && p.y >= self.frame).then(|| buttons::at(self.now.doing.buttons(), self.cols, p.x, p.y - self.frame)).flatten()
    }

    fn scroll(&mut self, by: isize) {
        self.first = self.first.saturating_add_signed(by).min(self.kept.len().saturating_sub(self.room));
        self.draw();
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
        let (now, buttons) = (&self.now, self.now.doing.buttons());
        // The buttons give way to the frame on a screen too low for both.
        let frame = rows.saturating_sub(lines(buttons, cols)).max(rows.min(3));
        let area = Rect::new(0, 0, cols, frame);
        grid.frame_titled(area, Line::Double, "rec", theme.frame, theme.header);
        let (x, width, bottom) = (2, cols.saturating_sub(4), frame.saturating_sub(1));
        let tint = |fg: u32| Style::new(fg, theme.panel.bg);
        let (sign, style) = match now.doing { Doing::Nothing => ("ready", theme.panel), Doing::Recording => ("● recording", tint(RED)), Doing::Paused => ("|| paused", theme.accent) };
        let said = if self.said.is_empty() { &now.notes } else { &self.said };
        if 1 < bottom { grid.text_max(x, 1, &now.name, width, theme.accent); }
        if 2 < bottom {
            let time = if now.doing == Doing::Nothing { String::from(sign) } else { format!("{}  {}", sign, names::clock(now.ms)) };
            let end = x + grid.text_max(x, 2, &time, width, style);
            grid.text_max(end + 2, 2, &now.detail, (x + width).saturating_sub(end + 2), theme.dim);
        }
        for (row, (label, (level, hold))) in ["L", "R"].into_iter().zip(now.levels).enumerate() {
            let (y, bar) = (3 + row, width.saturating_sub(10));
            if y >= bottom || now.doing == Doing::Nothing { break; }
            grid.text(x, y, label, theme.dim);
            grid.bar(x + 2, y, bar, (level - FLOOR).max(0) as u64, -FLOOR as u64, if level > -3 { tint(RED) } else { tint(GREEN) }, Style::new(theme.dim.fg, theme.dialog.bg));
            grid.text_right(x + width, y, &if hold <= FLOOR { String::from("silent") } else { format!("{} dB", hold) }, theme.panel);
        }
        if 5 < bottom { grid.text_max(x, 5, said, width, if self.said.is_empty() { theme.panel } else { theme.accent }); }
        let top = 8;
        let room = bottom.saturating_sub(top);
        self.first = self.first.min(self.kept.len().saturating_sub(room));
        if top <= bottom {
            let bytes: u64 = self.kept.iter().map(|k| k.bytes).sum();
            grid.text_max(x, top - 1, &match self.kept.len() { 0 => String::from("No recordings yet"), n => format!("Recordings: {}, {}", n, names::size(bytes)) }, width, theme.dim);
        }
        for (row, k) in self.kept.iter().skip(self.first).take(room).enumerate() {
            let mut line = format!("{:<24} {:>8}  {}", k.name, names::clock(k.ms), if k.channels == 1 { "mono" } else { "stereo" });
            if k.marks > 0 { line += &format!(" · {}", names::count(k.marks, "mark")); }
            if k.lost > 0 { line += &format!(" · sound lost {}", names::count(k.lost, "time")); }
            grid.text_max(x, top + row, &line, width, theme.panel);
        }
        for line in frame..rows { grid.text_padded(0, line, "", cols, theme.status); }
        for (x, line, text, _) in place(buttons, cols) { if frame + line < rows { grid.text(x, frame + line, text, theme.status); } }
        (self.frame, self.cols, self.room) = (frame, cols, room);
        term.present();
    }
}
