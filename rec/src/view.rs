//! rec's screen (269-APP-0270) on mind::tui, on its own screen or in a wm window: whether it records, for how long and
//! into which file, the level of each channel, the marks and what was lost, the recordings there are, and the buttons;
//! a recording played back with its bar and marks, the trash and a new name typed (269-APP-0271).
use crate::buttons::{self, lines, place, Buttons, Press};
use crate::level::FLOOR;
use crate::names;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::BootInfo;
use mind::input::Pointer;
use mind::keys::{Code, Key};
use mind::tui::widgets::{input_dialog, Buttons as Foot, Edit, InputLine, ListState};
use mind::tui::{Line, Rect, Style, Terminal, DARK};

/// What a key or a press on the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Record, Pause, Mark, Stop, Quit,
    /// The recording under the cursor is played; from a place of the bar.
    Play, Seek { cell: usize, of: usize },
    Back, On, Slower, Faster, MarkBefore, MarkAfter,
    /// A new name is asked for, taken, or not.
    Rename, Named, Leave,
    /// The other kind of files for the next recordings.
    Format,
    /// The trash instead of the recordings, and back; the one under the cursor into it, out of it, or gone for good.
    Trash, Delete, Restore,
}

/// What `rec` does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doing { #[default] Nothing, Recording, Paused, Playing, Held, Trash }

const NAMING: Buttons<Act> = &[("Enter rename", Act::Named), ("Esc cancel", Act::Leave)];

impl Doing {
    // `any`: there is something in the list.
    fn buttons(self, any: bool) -> Buttons<Act> {
        match self {
            Doing::Nothing if any => &[("R record", Act::Record), ("Enter play", Act::Play), ("N rename", Act::Rename), ("D delete", Act::Delete), ("T trash", Act::Trash), ("F format", Act::Format), ("Q close", Act::Quit)],
            Doing::Nothing => &[("R record", Act::Record), ("T trash", Act::Trash), ("F format", Act::Format), ("Q close", Act::Quit)],
            Doing::Recording => &[("Space pause", Act::Pause), ("M mark", Act::Mark), ("S stop", Act::Stop), ("Q stop and close", Act::Quit)],
            Doing::Paused => &[("Space go on", Act::Pause), ("M mark", Act::Mark), ("S stop", Act::Stop), ("Q stop and close", Act::Quit)],
            Doing::Playing => &[("Space pause", Act::Pause), ("← 10 s", Act::Back), ("→ 10 s", Act::On), ("- slower", Act::Slower), ("+ faster", Act::Faster), ("B mark before", Act::MarkBefore), ("N next mark", Act::MarkAfter), ("S stop", Act::Stop), ("Q close", Act::Quit)],
            Doing::Held => &[("Space go on", Act::Pause), ("← 10 s", Act::Back), ("→ 10 s", Act::On), ("- slower", Act::Slower), ("+ faster", Act::Faster), ("B mark before", Act::MarkBefore), ("N next mark", Act::MarkAfter), ("S stop", Act::Stop), ("Q close", Act::Quit)],
            Doing::Trash if any => &[("R restore", Act::Restore), ("D delete for good", Act::Delete), ("T recordings", Act::Trash), ("Q close", Act::Quit)],
            Doing::Trash => &[("T recordings", Act::Trash), ("Q close", Act::Quit)],
        }
    }
    fn plays(self) -> bool { matches!(self, Doing::Playing | Doing::Held) }
}

/// A recording there is: its file in the directory shown, the name it is shown by, and what else is said of it.
pub struct Kept { pub name: String, pub title: String, pub ms: u64, pub bytes: u64, pub channels: u16, pub more: String }

/// What the screen shows above the list; `bar`: the length of what is played and its marks, in milliseconds.
#[derive(Default)]
pub struct Now { pub doing: Doing, pub name: String, pub ms: u64, pub detail: String, pub levels: [(i32, i32); 2], pub notes: String, pub bar: (u64, Vec<u64>) }

const RED: u32 = 0x00FF6060;
const GREEN: u32 = 0x0060E080;
/// The row of a recording's bar, its first column and what the row keeps beside it.
const BAR: (usize, usize, usize) = (3, 2, 4);
/// The first row of the list.
const TOP: usize = 8;

pub struct View {
    term: Option<Terminal>, pub now: Now, pub kept: Vec<Kept>,
    /// What became of the last thing asked, until the next.
    pub said: String,
    /// The kind of files the next recordings are.
    pub records: String,
    /// The new name being typed.
    pub naming: Option<InputLine>,
    list: ListState, frame: usize, cols: usize, room: usize, button: Press, moved: bool,
    /// The buttons under the new name.
    foot: Foot,
}

impl View {
    pub fn open(info: &BootInfo) -> Self {
        let mut term = Terminal::open(info, "rec");
        if let Some(term) = term.as_mut() { mind::input::pointer(true); term.show_pointer(true); }
        Self { term, now: Now::default(), kept: Vec::new(), said: String::new(), records: String::new(), naming: None, list: ListState::default(), frame: 0, cols: 0, room: 0, button: Press::default(), moved: false, foot: Foot::default() }
    }

    /// Whether there is a screen, and so keys to be told by.
    pub fn shows(&self) -> bool { self.term.is_some() }

    fn buttons(&self) -> Buttons<Act> { if self.naming.is_some() { NAMING } else { self.now.doing.buttons(!self.kept.is_empty()) } }

    /// The recording under the cursor.
    pub fn chosen(&self) -> Option<&Kept> { self.kept.get(self.list.selected) }

    /// Another list, the cursor on `name` if it is there, else about where it was.
    pub fn take(&mut self, kept: Vec<Kept>, name: Option<&str>) {
        self.kept = kept;
        let at = name.and_then(|name| self.kept.iter().position(|k| k.name == name)).unwrap_or(self.list.selected);
        self.list.select(at, self.kept.len(), self.room);
    }

    /// Asks for a new name, `name` to begin with.
    pub fn name(&mut self, name: &str) { let mut line = InputLine::new(); line.set(name); self.naming = Some(line); self.wants_text(true); }
    /// The name typed; the question is over.
    pub fn named(&mut self) -> Option<String> { self.wants_text(false); self.naming.take().map(|line| String::from(line.as_str())) }
    // In a window: the manager may show its on-screen keyboard.
    fn wants_text(&self, on: bool) { if let Some(surface) = mind::windowed::surface() { surface.set_wants_text(on); } }

    /// What a key asks for: its button's first letter, Space, Enter, an arrow, or Esc.
    pub fn key(&mut self, key: Key) -> Option<Act> {
        if let Some(line) = self.naming.as_mut() {
            match line.key(key) { Edit::Submit => return Some(Act::Named), Edit::Cancel => return Some(Act::Leave), _ => { self.draw(); return None; } }
        }
        let doing = self.now.doing;
        if self.list.key(key, self.kept.len(), self.room) { self.draw(); return None; }
        let has = |act: Act| doing.buttons(true).iter().any(|b| b.1 == act).then_some(act);
        match key.code() {
            Code::Esc if doing.plays() => Some(Act::Stop),
            Code::Esc if doing == Doing::Trash => Some(Act::Trash),
            Code::Esc => Some(Act::Quit),
            Code::Enter if doing == Doing::Nothing || doing.plays() => Some(Act::Play),
            Code::Delete => has(Act::Delete),
            Code::Left => has(Act::Back),
            Code::Right => has(Act::On),
            _ if key.char() == Some(' ') => has(Act::Pause),
            _ => {
                let letter = match key.latin()?.to_ascii_uppercase() { '=' => '+', '_' => '-', letter => letter };
                self.buttons().iter().find(|(text, _)| text.as_bytes()[1] == b' ' && letter == text.as_bytes()[0] as char).map(|&(_, act)| act)
            }
        }
    }

    /// A pointer event: the wheel moves the cursor; a press asks for what the button under it says, for the place of the
    /// bar it is on, or puts the cursor on a recording, and on the one it is on plays it.
    pub fn pointer(&mut self, p: Pointer) -> Option<Act> {
        let press = self.button.down(p.buttons & mind::abi::POINTER_LEFT != 0);
        self.moved = true;
        if p.wheel != 0 && self.naming.is_none() {
            let to = self.list.selected.saturating_add_signed(p.wheel as isize * 3);
            self.list.select(to, self.kept.len(), self.room);
            self.draw();
            return None;
        }
        if !press { return None; }
        if p.y >= self.frame { return buttons::at(self.buttons(), self.cols, p.x, p.y - self.frame); }
        if self.naming.is_some() { return self.foot.answer(p.x, p.y).and_then(|key| self.key(key)); }
        let (row, x, beside) = BAR;
        let of = self.cols.saturating_sub(beside);
        if self.now.doing.plays() && p.y == row && (x..x + of).contains(&p.x) { return Some(Act::Seek { cell: p.x - x, of }); }
        let index = self.list.top + p.y.checked_sub(TOP).filter(|&row| row < self.room)?;
        if index >= self.kept.len() { return None; }
        if index == self.list.selected && (self.now.doing == Doing::Nothing || self.now.doing.plays()) { return Some(Act::Play); }
        self.list.select(index, self.kept.len(), self.room);
        self.draw();
        None
    }

    /// After the events are read: the pointer drawn where it is now, or the frame at the window's new size.
    pub fn settle(&mut self) {
        let moved = core::mem::replace(&mut self.moved, false);
        if mind::windowed::resize_pending() { self.draw(); }
        else if moved && !mind::windowed::active() { if let Some(term) = self.term.as_mut() { term.present(); } }
    }

    pub fn draw(&mut self) {
        let buttons = self.buttons();
        let Some(term) = self.term.as_mut() else { return };
        let theme = DARK;
        let mut grid = term.grid();
        let (cols, rows) = (grid.cols, grid.rows);
        grid.clear(theme.panel);
        if rows < 3 { return; }
        let now = &self.now;
        // The buttons give way to the frame on a screen too low for both.
        let frame = rows.saturating_sub(lines(buttons, cols)).max(rows.min(3));
        let area = Rect::new(0, 0, cols, frame);
        grid.frame_titled(area, Line::Double, "rec", theme.frame, theme.header);
        let (x, width, bottom) = (2, cols.saturating_sub(4), frame.saturating_sub(1));
        let tint = |fg: u32| Style::new(fg, theme.panel.bg);
        let (sign, style) = match now.doing {
            Doing::Nothing | Doing::Trash => ("ready", theme.panel), Doing::Recording => ("● recording", tint(RED)), Doing::Paused | Doing::Held => ("|| paused", theme.accent), Doing::Playing => ("► playing", tint(GREEN)),
        };
        let said = if self.said.is_empty() { &now.notes } else { &self.said };
        if 1 < bottom { grid.text_max(x, 1, &now.name, width, theme.accent); }
        if 2 < bottom {
            let time = match now.doing { Doing::Nothing | Doing::Trash => String::from(sign), _ => format!("{}  {}", sign, names::clock(now.ms)) };
            let end = x + grid.text_max(x, 2, &time, width, style);
            let detail = if now.doing == Doing::Nothing && !self.records.is_empty() { format!("records {}", self.records) } else { now.detail.clone() };
            grid.text_max(end + 2, 2, &detail, (x + width).saturating_sub(end + 2), theme.dim);
        }
        if now.doing.plays() {
            let (length, marks) = &now.bar;
            let cell = |ms: u64| (ms.min(*length) * width.saturating_sub(1) as u64 / (*length).max(1)) as usize;
            if BAR.0 < bottom { grid.bar(x, BAR.0, width, now.ms, (*length).max(1), theme.accent, Style::new(theme.dim.fg, theme.dialog.bg)); }
            if BAR.0 + 1 < bottom { for &mark in marks { grid.put(x + cell(mark), BAR.0 + 1, '▲', theme.dim); } }
        }
        for (row, (label, (level, hold))) in ["L", "R"].into_iter().zip(now.levels).enumerate() {
            let (y, bar) = (3 + row, width.saturating_sub(10));
            if y >= bottom || !matches!(now.doing, Doing::Recording | Doing::Paused) { break; }
            grid.text(x, y, label, theme.dim);
            grid.bar(x + 2, y, bar, (level - FLOOR).max(0) as u64, -FLOOR as u64, if level > -3 { tint(RED) } else { tint(GREEN) }, Style::new(theme.dim.fg, theme.dialog.bg));
            grid.text_right(x + width, y, &if hold <= FLOOR { String::from("silent") } else { format!("{} dB", hold) }, theme.panel);
        }
        if 5 < bottom { grid.text_max(x, 5, said, width, if self.said.is_empty() { theme.panel } else { theme.accent }); }
        let room = bottom.saturating_sub(TOP);
        self.list.scroll(self.kept.len(), room);
        if TOP <= bottom {
            let bytes: u64 = self.kept.iter().map(|k| k.bytes).sum();
            let title = match (now.doing, self.kept.len()) {
                (Doing::Trash, 0) => String::from("The trash is empty"),
                (Doing::Trash, n) => format!("In the trash: {}, {}", n, names::size(bytes)),
                (_, 0) => String::from("No recordings yet"),
                (_, n) => format!("Recordings: {}, {}", n, names::size(bytes)),
            };
            grid.text_max(x, TOP - 1, &title, width, theme.dim);
        }
        // The names' column: as wide as the longest, and no more than leaves the length and the channels beside it.
        let longest = self.kept.iter().map(|k| k.title.chars().count()).max().unwrap_or(0);
        let column = longest.min(width.saturating_sub(20)).max(24.min(width));
        for (row, k) in self.kept.iter().skip(self.list.top).take(room).enumerate() {
            let style = if self.list.top + row == self.list.selected { theme.selected } else { theme.panel };
            let line = format!(" {:>8}  {}{}", names::clock(k.ms), if k.channels == 1 { "mono" } else { "stereo" }, k.more);
            grid.text_padded(x, TOP + row, &k.title, column, style);
            grid.text_padded(x + column, TOP + row, &line, width.saturating_sub(column), style);
        }
        for line in frame..rows { grid.text_padded(0, line, "", cols, theme.status); }
        for (x, line, text, _) in place(buttons, cols) { if frame + line < rows { grid.text(x, frame + line, text, theme.status); } }
        let cursor = self.naming.as_mut().map(|line| { let (at, foot) = input_dialog(&mut grid, "rename", "A new name:", line, cols.min(64), &theme); self.foot = foot; at });
        (self.frame, self.cols, self.room) = (frame, cols, room);
        term.set_cursor(cursor);
        term.present();
    }
}
