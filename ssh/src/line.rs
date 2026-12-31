//! A console's line, edited in the client's terminal (265-NET-0113): UTF-8 in, the shell console's keys (056) by their
//! VT100 and xterm sequences, and the lines typed before. `feed` takes the client's bytes one at a time and gives what
//! the terminal draws. The client is not trusted: a line holds LINE_MAX characters, the history HISTORY lines, a
//! sequence is read in a fixed state, and nothing but characters without a control meaning reaches a line.
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

/// The longest line, in characters.
pub const LINE_MAX: usize = 1024;
/// The lines kept.
pub const HISTORY: usize = 32;
/// A terminal's columns when its client names none.
const COLUMNS: usize = 80;

/// What a byte brought about.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// The line is edited, or the byte was a part of something.
    Edited,
    /// A line is entered.
    Line(String),
    /// Ctrl+C: the line dropped, a prompt due.
    Dropped,
    /// Ctrl+D on an empty line: the console's end.
    End,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Escape {
    None,
    /// After ESC.
    Start,
    /// After ESC [: the first two parameters, and which of them is being read.
    Csi([u16; 2], usize),
    /// One byte more: after ESC O, or a Linux console's ESC [ [.
    One(bool),
}

/// A console's line and the lines before it.
pub struct Editor {
    // Whether there is a terminal to draw in; without one the bytes give lines and nothing is drawn.
    terminal: bool,
    columns: usize,
    prompt: String,
    line: Vec<char>,
    at: usize,
    history: VecDeque<String>,
    // The line of the history shown (0: the newest), and the line that was typed before it.
    shown: Option<usize>,
    draft: Vec<char>,
    character: ([u8; 4], usize, usize),
    escape: Escape,
    after_cr: bool,
}

/// Cells a character takes in a terminal, as `libmind`'s `vt::width`: 0 for a combining mark, 2 for a wide one.
fn width(c: char) -> usize {
    match c as u32 {
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200B..=0x200F | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F => 0,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

fn number(out: &mut Vec<u8>, n: usize) { if n >= 10 { number(out, n / 10); } out.push(b'0' + (n % 10) as u8); }

fn control(out: &mut Vec<u8>, n: usize, end: u8) { if n > 0 { out.extend_from_slice(b"\x1b["); number(out, n); out.push(end); } }

fn put(out: &mut Vec<u8>, c: char) { out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()); }

impl Default for Editor { fn default() -> Self { Self::new() } }

impl Editor {
    pub fn new() -> Self {
        Editor { terminal: false, columns: COLUMNS, prompt: String::new(), line: Vec::new(), at: 0, history: VecDeque::new(), shown: None, draft: Vec::new(),
                 character: ([0; 4], 0, 0), escape: Escape::None, after_cr: false }
    }

    /// The client has a terminal of `columns` columns, or its terminal has them now; 0: it does not say.
    pub fn terminal(&mut self, columns: u32) { self.terminal = true; self.columns = if columns == 0 { COLUMNS } else { columns.clamp(2, 4096) as usize }; }

    pub fn has_terminal(&self) -> bool { self.terminal }

    /// A prompt before the next line.
    pub fn prompt(&mut self, text: &str, out: &mut Vec<u8>) { self.prompt.clear(); self.prompt.push_str(text); out.extend_from_slice(text.as_bytes()); }

    // Where the terminal's cursor stands before character `at` of the line, in cells from the prompt's start. A wide
    // character that does not fit a row's last cell goes to the next row.
    fn cell(&self, at: usize) -> usize {
        self.prompt.chars().chain(self.line[..at].iter().copied()).fold(0, |cell, c| {
            let w = width(c);
            cell + w + (w == 2 && cell % self.columns == self.columns - 1) as usize
        })
    }

    // The cursor from one cell to another.
    fn go(&self, from: usize, to: usize, out: &mut Vec<u8>) {
        if !self.terminal || from == to { return; }
        let (row, to_row) = (from / self.columns, to / self.columns);
        if row == to_row && to + 1 == from { out.push(8); return; }
        control(out, row.saturating_sub(to_row), b'A');
        control(out, to_row.saturating_sub(row), b'B');
        out.push(b'\r');
        control(out, to % self.columns, b'C');
    }

    // The line from character `from` on is drawn again, the cursor standing at cell `cursor`; `rest`: something else
    // stood there before.
    fn draw(&self, cursor: usize, mut from: usize, rest: bool, out: &mut Vec<u8>) {
        if !self.terminal { return; }
        // A combining mark is drawn with the character it stands on.
        while from > 0 && self.line.get(from).is_some_and(|&c| width(c) == 0) { from -= 1; }
        let mut end = self.cell(from);
        self.go(cursor, end, out);
        for &c in &self.line[from..] {
            // The cell a wide character leaves at a row's end is cleared, not left as it was.
            if width(c) == 2 && end % self.columns == self.columns - 1 { out.push(b' '); end += 1; }
            put(out, c);
            end += width(c);
        }
        // A terminal keeps its cursor in a full row's last cell until the next character: a space takes it on.
        if from < self.line.len() && end % self.columns == 0 { out.extend_from_slice(b" \r"); }
        if rest { out.extend_from_slice(b"\x1b[J"); }
        self.go(end, self.cell(self.at), out);
    }

    fn move_to(&mut self, at: usize, out: &mut Vec<u8>) { let from = self.cell(self.at); self.at = at; self.go(from, self.cell(at), out); }

    // The places before and after the cursor's character, its combining marks included, and those of its word.
    fn left(&self) -> usize { let mut at = self.at.saturating_sub(1); while at > 0 && width(self.line[at]) == 0 { at -= 1; } at }
    fn right(&self) -> usize { let mut at = (self.at + 1).min(self.line.len()); while at < self.line.len() && width(self.line[at]) == 0 { at += 1; } at }
    fn word_left(&self) -> usize {
        let mut at = self.at;
        while at > 0 && self.line[at - 1] == ' ' { at -= 1; }
        while at > 0 && self.line[at - 1] != ' ' { at -= 1; }
        at
    }
    fn word_right(&self) -> usize {
        let mut at = self.at;
        while at < self.line.len() && self.line[at] != ' ' { at += 1; }
        while at < self.line.len() && self.line[at] == ' ' { at += 1; }
        at
    }

    fn remove(&mut self, from: usize, to: usize, out: &mut Vec<u8>) {
        if from == to { return; }
        let cursor = self.cell(self.at);
        self.line.drain(from..to);
        self.at = from;
        self.shown = None;
        self.draw(cursor, from, true, out);
    }

    fn insert(&mut self, c: char, out: &mut Vec<u8>) {
        if c.is_control() || self.line.len() >= LINE_MAX { return; }
        let (cursor, last) = (self.cell(self.at), self.at == self.line.len());
        self.line.insert(self.at, c);
        self.at += 1;
        self.shown = None;
        self.draw(cursor, self.at - 1, !last, out);
    }

    fn replace(&mut self, line: Vec<char>, out: &mut Vec<u8>) {
        let cursor = self.cell(self.at);
        self.line = line;
        self.at = self.line.len();
        self.draw(cursor, 0, true, out);
    }

    // ↑ and ↓ through the lines before; the line being typed comes back after the newest.
    fn older(&mut self, out: &mut Vec<u8>) {
        let age = self.shown.map_or(0, |a| a + 1);
        let Some(line) = self.history.get(age).map(|l| l.chars().collect()) else { return };
        if self.shown.is_none() { self.draft = self.line.clone(); }
        self.replace(line, out);
        self.shown = Some(age);
    }
    fn newer(&mut self, out: &mut Vec<u8>) {
        let Some(age) = self.shown else { return };
        let line = if age == 0 { core::mem::take(&mut self.draft) } else { self.history[age - 1].chars().collect() };
        self.replace(line, out);
        self.shown = age.checked_sub(1);
    }

    // The keys that only move or edit, by a sequence's last byte and its parameters.
    fn key(&mut self, end: u8, [first, modifier]: [u16; 2], out: &mut Vec<u8>) {
        // Ctrl or Alt with an arrow: xterm's second parameter, less one, is their bits; older ones give 5 alone.
        let word = modifier.saturating_sub(1) & 6 != 0 || first == 5;
        match (end, first) {
            (b'A', _) => self.older(out),
            (b'B', _) => self.newer(out),
            (b'C', _) => { let to = if word { self.word_right() } else { self.right() }; self.move_to(to, out) }
            (b'D', _) => { let to = if word { self.word_left() } else { self.left() }; self.move_to(to, out) }
            (b'H', _) | (b'~', 1 | 7) => self.move_to(0, out),
            (b'F', _) | (b'~', 4 | 8) => self.move_to(self.line.len(), out),
            (b'~', 3) => { let to = self.right(); self.remove(self.at, to, out) }
            _ => {}
        }
    }

    // The part of a sequence `b` is; false: it is none, and is read as any byte.
    fn sequence(&mut self, b: u8, out: &mut Vec<u8>) -> bool {
        let escape = core::mem::replace(&mut self.escape, Escape::None);
        match (escape, b) {
            (Escape::None, _) | (_, 0..=0x1F | 0x80..) => return false,
            (Escape::Start, b'[') => self.escape = Escape::Csi([0; 2], 0),
            (Escape::Start, b'O') => self.escape = Escape::One(true),
            (Escape::Start, b'b') => { let to = self.word_left(); self.move_to(to, out) }
            (Escape::Start, b'f') => { let to = self.word_right(); self.move_to(to, out) }
            (Escape::Start, 0x7F) => { let from = self.word_left(); self.remove(from, self.at, out) }
            (Escape::Start, _) => {}
            (Escape::One(true), b'c' | b'd') => self.key(b.to_ascii_uppercase(), [5, 0], out), // rxvt's Ctrl with an arrow
            (Escape::One(true), _) => self.key(b, [0; 2], out),
            (Escape::One(false), _) => {}
            (Escape::Csi(..), b'[') => self.escape = Escape::One(false),
            (Escape::Csi(mut p, i), b'0'..=b'9') => {
                if let Some(n) = p.get_mut(i) { *n = n.saturating_mul(10).saturating_add((b - b'0') as u16); }
                self.escape = Escape::Csi(p, i);
            }
            (Escape::Csi(p, i), b';') => self.escape = Escape::Csi(p, (i + 1).min(2)),
            (Escape::Csi(p, i), 0x20..=0x3F) => self.escape = Escape::Csi(p, i),
            (Escape::Csi(..), 0x7F) => {}
            (Escape::Csi(p, _), _) => self.key(b, p, out),
        }
        true
    }

    // A byte of a character past ASCII. A sequence that is no character is dropped whole.
    fn part(&mut self, b: u8, out: &mut Vec<u8>) {
        let (bytes, have, need) = &mut self.character;
        if *have > 0 && b & 0xC0 == 0x80 {
            bytes[*have] = b;
            *have += 1;
            if have < need { return; }
            let c = core::str::from_utf8(&bytes[..*need]).ok().and_then(|s| s.chars().next());
            *have = 0;
            if let Some(c) = c { self.insert(c, out); }
            return;
        }
        *have = 0;
        *need = match b { 0xC2..=0xDF => 2, 0xE0..=0xEF => 3, 0xF0..=0xF4 => 4, _ => return };
        (bytes[0], *have) = (b, 1);
    }

    /// One byte from the client; what the terminal draws goes to `out`. `last`: no byte came after it in its message,
    /// so an ESC there is the key itself, not a sequence's start.
    pub fn feed(&mut self, b: u8, last: bool, out: &mut Vec<u8>) -> Step {
        let after_cr = core::mem::replace(&mut self.after_cr, b == b'\r');
        if self.sequence(b, out) { return Step::Edited; }
        if b >= 0x80 { self.part(b, out); return Step::Edited; }
        self.character.1 = 0;
        match b {
            // A terminal's Enter is CR, or CR LF: the LF after a CR ends no second line.
            b'\n' if after_cr => {}
            b'\r' | b'\n' => {
                let end = self.cell(self.line.len());
                self.move_to(self.line.len(), out);
                // After a full last row the cursor is on the next one already.
                if self.terminal && (end % self.columns != 0 || end == 0) { out.extend_from_slice(b"\r\n"); }
                let line = self.take();
                if !line.is_empty() && self.history.front() != Some(&line) {
                    self.history.truncate(HISTORY - 1);
                    self.history.push_front(line.clone());
                }
                return Step::Line(line);
            }
            0x03 => {
                self.move_to(self.line.len(), out);
                if self.terminal { out.extend_from_slice(b"^C\r\n"); }
                self.take();
                return Step::Dropped;
            }
            0x04 if self.line.is_empty() => return Step::End,
            0x1B if last => self.remove(0, self.line.len(), out),
            0x1B => self.escape = Escape::Start,
            0x7F | 0x08 => { let from = self.left(); self.remove(from, self.at, out) }
            0x01 => self.move_to(0, out),
            0x05 => self.move_to(self.line.len(), out),
            0x0B => self.remove(self.at, self.line.len(), out),
            0x15 => self.remove(0, self.at, out),
            0x17 => { let from = self.word_left(); self.remove(from, self.at, out) }
            // Ctrl+L: the screen cleared and the line drawn anew, as after a change of the terminal's size.
            0x0C if self.terminal => {
                out.extend_from_slice(b"\x1b[H\x1b[2J");
                out.extend_from_slice(self.prompt.as_bytes());
                self.draw(self.prompt.chars().map(width).sum(), 0, false, out);
            }
            _ => self.insert(b as char, out),
        }
        Step::Edited
    }

    // The line's text without the spaces around it, and an empty line after it.
    fn take(&mut self) -> String {
        let line: String = core::mem::take(&mut self.line).into_iter().collect();
        (self.at, self.shown) = (0, None);
        self.draft.clear();
        String::from(line.trim())
    }
}
