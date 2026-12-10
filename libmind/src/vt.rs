//! A VT100/xterm terminal emulator for `telnet` and `sshc` (265-APP-0167). `Vt::feed` takes the remote side's bytes:
//! UTF-8 text, C0 controls, and ESC, CSI, OSC and DCS sequences read by the DEC ANSI state machine. It keeps the
//! screen as `tui::Cell`s, the main screen's scrollback and an alternate screen. `Vt::key` and `Vt::paste` give the
//! bytes a key or pasted text sends, and answers to the remote's questions (DSR, DA) wait in `take_replies`.
//! The remote side is untrusted, so every buffer has a bound: MAX_COLS × MAX_ROWS cells, SCROLLBACK lines, PARAMS
//! parameters of at most PARAM_MAX, OSC_MAX bytes of a string, REPLY_MAX bytes of replies. Nothing is ever reported
//! back but the cursor's place and the terminal's kind: no title, no screen contents.
//! Not drawn: italic, underline, blink and strike (the cells hold colours only), double-width or double-height
//! lines, 132 columns (DECCOLM), the reverse screen (DECSCNM), left and right margins, mouse reports and DCS strings
//! (sixel, DECRQSS). Wide characters take two cells; combining marks are dropped. This file builds on the host.
use crate::keys::{Code, Key};
use crate::tui::{Cell, Grid, Style};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub const MAX_COLS: usize = 300;
pub const MAX_ROWS: usize = 120;
/// Lines of the main screen kept after they scroll off its top.
pub const SCROLLBACK: usize = 1000;
/// Parameters of one CSI sequence; more are read and dropped.
pub const PARAMS: usize = 16;
pub const PARAM_MAX: u16 = 9999;
/// Bytes of one OSC string; more are dropped.
pub const OSC_MAX: usize = 512;
/// Bytes of replies waiting for `take_replies`; more are dropped.
pub const REPLY_MAX: usize = 256;
/// The second cell of a wide character.
pub const TAIL: char = '\0';
/// xterm's 16 colours, the default palette.
pub const XTERM: [u32; 16] = [
    0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x0000ee, 0xcd00cd, 0x00cdcd, 0xe5e5e5,
    0x7f7f7f, 0xff0000, 0x00ff00, 0xffff00, 0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff,
];
/// What DA1 answers: a VT220 with ANSI colour.
const DA1: &[u8] = b"\x1b[?62;22c";
/// What DA2 answers: a VT220, version 10.
const DA2: &[u8] = b"\x1b[>1;10;0c";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Color { Default, Index(u8), Rgb(u32) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pen { fg: Color, bg: Color, bold: bool, dim: bool, reverse: bool, conceal: bool }

impl Pen {
    const PLAIN: Pen = Pen { fg: Color::Default, bg: Color::Default, bold: false, dim: false, reverse: false, conceal: false };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Charset { Ascii, Uk, Lines }

#[derive(Clone, Copy, Debug)]
struct Saved { x: usize, y: usize, pen: Pen, origin: bool, wrap: bool, g: [Charset; 2], gl: usize }

impl Saved {
    const HOME: Saved = Saved { x: 0, y: 0, pen: Pen::PLAIN, origin: false, wrap: false, g: [Charset::Ascii; 2], gl: 0 };
}

#[derive(Clone, Copy, Debug)]
struct Modes { cursor_keys: bool, keypad: bool, origin: bool, autowrap: bool, cursor: bool, paste: bool, insert: bool, newline: bool }

impl Modes {
    const START: Modes = Modes { cursor_keys: false, keypad: false, origin: false, autowrap: true, cursor: true, paste: false, insert: false, newline: false };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State { Ground, Escape, EscInter, CsiEntry, CsiParam, CsiInter, CsiIgnore, Osc, Ignore }

/// A UTF-8 character being read: its bits so far, the bytes it still needs, and the range the next one must be in.
#[derive(Clone, Copy, Debug, Default)]
struct Utf { code: u32, need: u8, lo: u8, hi: u8 }

/// The bytes one key sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bytes { data: [u8; 16], len: usize }

impl Bytes {
    const fn new() -> Self { Self { data: [0; 16], len: 0 } }
    pub fn as_slice(&self) -> &[u8] { &self.data[..self.len] }
    fn push(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(self.data.len() - self.len);
        self.data[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
    }
    fn number(&mut self, n: usize) { let mut digits = [0u8; 20]; let k = decimal(n, &mut digits); self.push(&digits[..k]); }
}

/// The terminal: its screens, cursor, modes and the parser's state.
pub struct Vt {
    cols: usize,
    rows: usize,
    main: Vec<Cell>,
    alt: Vec<Cell>,
    on_alt: bool,
    history: VecDeque<Vec<Cell>>,
    x: usize,
    y: usize,
    wrap: bool,
    pen: Pen,
    top: usize,
    bottom: usize,
    tabs: Vec<bool>,
    saved: [Saved; 2],
    g: [Charset; 2],
    gl: usize,
    modes: Modes,
    state: State,
    params: [u16; PARAMS],
    count: usize,
    sub: u16,
    private: u8,
    inter: u8,
    osc: Vec<u8>,
    utf: Utf,
    last: Option<char>,
    title: String,
    replies: Vec<u8>,
    bells: u32,
    palette: [u32; 16],
    default: Style,
}

impl Vt {
    /// A terminal of `cols` × `rows` cells (clamped to 1..=MAX), light grey on black, xterm's colours.
    pub fn new(cols: usize, rows: usize) -> Self { Self::with_colors(cols, rows, Style::new(XTERM[7], XTERM[0]), XTERM) }

    /// A terminal with its own default colours and 16-colour palette.
    pub fn with_colors(cols: usize, rows: usize, default: Style, palette: [u32; 16]) -> Self {
        let (cols, rows) = clamp(cols, rows);
        let blank = Cell { ch: ' ', style: default };
        Self {
            cols, rows, main: vec![blank; cols * rows], alt: vec![blank; cols * rows], on_alt: false, history: VecDeque::new(),
            x: 0, y: 0, wrap: false, pen: Pen::PLAIN, top: 0, bottom: rows, tabs: tabs(cols), saved: [Saved::HOME; 2],
            g: [Charset::Ascii; 2], gl: 0, modes: Modes::START, state: State::Ground, params: [0; PARAMS], count: 0, sub: 0,
            private: 0, inter: 0, osc: Vec::new(), utf: Utf::default(), last: None, title: String::new(), replies: Vec::new(),
            bells: 0, palette, default,
        }
    }

    pub fn cols(&self) -> usize { self.cols }
    pub fn rows(&self) -> usize { self.rows }
    /// A cell of the screen in use.
    pub fn cell(&self, x: usize, y: usize) -> Cell { if x < self.cols && y < self.rows { self.get(x, y) } else { self.blank_default() } }
    /// The cursor, unless the remote hid it (DECTCEM).
    pub fn cursor(&self) -> Option<(usize, usize)> { self.modes.cursor.then_some((self.x, self.y)) }
    /// The title the remote set (OSC 0 or 2).
    pub fn title(&self) -> &str { &self.title }
    /// Whether the alternate screen is in use (it has no scrollback).
    pub fn alternate(&self) -> bool { self.on_alt }
    /// Lines in the scrollback.
    pub fn history_len(&self) -> usize { self.history.len() }
    /// Bells (BEL) since the last call.
    pub fn take_bells(&mut self) -> u32 { core::mem::take(&mut self.bells) }
    /// Answers to the remote's questions, to send to it.
    pub fn take_replies(&mut self) -> Vec<u8> { core::mem::take(&mut self.replies) }

    /// Row `y` of the view `back` lines into the scrollback (0: the screen itself; the alternate screen has none). A
    /// scrollback line may be shorter than the screen: the rest is blank.
    pub fn row(&self, back: usize, y: usize) -> &[Cell] {
        let back = if self.on_alt { 0 } else { back.min(self.history.len()) };
        if y < back { return &self.history[self.history.len() - back + y]; }
        let r = (y - back).min(self.rows - 1);
        &self.screen()[r * self.cols..(r + 1) * self.cols]
    }

    /// Draws the view `back` lines into the scrollback into `grid` from its top left corner.
    pub fn draw(&self, grid: &mut Grid, back: usize) {
        let blank = self.blank_default();
        for y in 0..grid.rows.min(self.rows) {
            let row = self.row(back, y);
            for x in 0..grid.cols.min(self.cols) {
                let cell = row.get(x).copied().unwrap_or(blank);
                grid.put(x, y, if cell.ch == TAIL { ' ' } else { cell.ch }, cell.style);
            }
        }
    }

    /// Row `y` of the screen as text, wide characters' second cells left out.
    pub fn text(&self, y: usize) -> String { self.row(0, y).iter().filter(|c| c.ch != TAIL).map(|c| c.ch).collect() }

    /// Takes the remote side's bytes.
    pub fn feed(&mut self, bytes: &[u8]) { for &b in bytes { self.byte(b); } }

    /// A new size, clamped to 1..=MAX. Lines of the main screen above the cursor that no longer fit go to the scrollback;
    /// lines are cut or padded, not re-wrapped. The scroll region becomes the whole screen.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = clamp(cols, rows);
        if (cols, rows) == (self.cols, self.rows) { return; }
        let main_y = if self.on_alt { self.saved[0].y } else { self.y };
        let push = if rows < self.rows { (self.rows - rows).min(main_y) } else { 0 };
        for r in 0..push { let line = self.main[r * self.cols..(r + 1) * self.cols].to_vec(); self.keep(line); }
        let blank = self.blank_default();
        self.main = refit(&self.main, self.cols, push, cols, rows, blank);
        self.alt = refit(&self.alt, self.cols, 0, cols, rows, blank);
        if !self.on_alt { self.y = self.y.saturating_sub(push); }
        self.saved[0].y = self.saved[0].y.saturating_sub(push);
        let old = core::mem::replace(&mut self.tabs, tabs(cols));
        for (x, &stop) in old.iter().enumerate().take(cols) { self.tabs[x] = stop; }
        self.cols = cols;
        self.rows = rows;
        self.x = self.x.min(cols - 1);
        self.y = self.y.min(rows - 1);
        for s in &mut self.saved { s.x = s.x.min(cols - 1); s.y = s.y.min(rows - 1); }
        self.top = 0;
        self.bottom = rows;
        self.wrap = false;
    }

    /// The bytes `key` sends, by the cursor keys' mode (DECCKM) and xterm's codes for modifiers.
    pub fn key(&self, key: Key) -> Bytes {
        let mut out = Bytes::new();
        let m = 1 + key.shift() as usize + 2 * key.alt() as usize + 4 * key.ctrl() as usize;
        match key.code() {
            Code::Char => {
                let Some(c) = key.char() else { return out };
                if key.ctrl() {
                    if let Some(b) = control_byte(key) {
                        if key.alt() { out.push(b"\x1b"); }
                        out.push(&[b]);
                        return out;
                    }
                }
                if key.alt() { out.push(b"\x1b"); }
                let mut buf = [0u8; 4];
                out.push(c.encode_utf8(&mut buf).as_bytes());
            }
            Code::Enter => { if key.alt() { out.push(b"\x1b"); } out.push(if self.modes.newline { b"\r\n" } else { b"\r" }); }
            Code::Esc => out.push(b"\x1b"),
            Code::Backspace => { if key.alt() { out.push(b"\x1b"); } out.push(if key.ctrl() { b"\x08" } else { b"\x7f" }); }
            Code::Tab => out.push(if key.shift() { b"\x1b[Z" } else { b"\t" }),
            Code::Up => self.cursor_key(&mut out, b'A', m),
            Code::Down => self.cursor_key(&mut out, b'B', m),
            Code::Right => self.cursor_key(&mut out, b'C', m),
            Code::Left => self.cursor_key(&mut out, b'D', m),
            Code::Home => self.cursor_key(&mut out, b'H', m),
            Code::End => self.cursor_key(&mut out, b'F', m),
            Code::Insert => tilde(&mut out, 2, m),
            Code::Delete => tilde(&mut out, 3, m),
            Code::PageUp => tilde(&mut out, 5, m),
            Code::PageDown => tilde(&mut out, 6, m),
            Code::F(n @ 1..=4) => {
                if m > 1 { out.push(b"\x1b[1;"); out.number(m); } else { out.push(b"\x1bO"); }
                out.push(&[b'P' + n - 1]);
            }
            Code::F(n @ 5..=12) => tilde(&mut out, [15, 17, 18, 19, 20, 21, 23, 24][n as usize - 5], m),
            _ => {}
        }
        out
    }

    /// The bytes pasted text sends: line ends as CR, other controls and ESC left out, between the bracketed-paste
    /// markers when the remote asked for them (mode 2004).
    pub fn paste(&self, text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len() + 12);
        if self.modes.paste { out.extend_from_slice(b"\x1b[200~"); }
        let mut after_cr = false;
        for c in text.chars() {
            match c {
                '\r' => out.push(b'\r'),
                '\n' if after_cr => {}
                '\n' => out.push(b'\r'),
                '\t' => out.push(b'\t'),
                c if c.is_control() => {}
                c => { let mut buf = [0u8; 4]; out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes()); }
            }
            after_cr = c == '\r';
        }
        if self.modes.paste { out.extend_from_slice(b"\x1b[201~"); }
        out
    }

    fn cursor_key(&self, out: &mut Bytes, f: u8, m: usize) {
        if m > 1 { out.push(b"\x1b[1;"); out.number(m); } else if self.modes.cursor_keys { out.push(b"\x1bO"); } else { out.push(b"\x1b["); }
        out.push(&[f]);
    }

    fn byte(&mut self, b: u8) {
        if self.utf.need > 0 {
            if self.state == State::Ground && (self.utf.lo..=self.utf.hi).contains(&b) {
                self.utf.code = self.utf.code << 6 | (b & 0x3F) as u32;
                self.utf.need -= 1;
                self.utf.lo = 0x80;
                self.utf.hi = 0xBF;
                if self.utf.need == 0 { self.print(char::from_u32(self.utf.code).unwrap_or('\u{FFFD}')); }
                return;
            }
            self.utf.need = 0;
            self.print('\u{FFFD}');
        }
        match b {
            // CAN and SUB end any sequence; ESC starts one from anywhere, ending a string.
            0x18 | 0x1A => { self.osc.clear(); self.state = State::Ground; return; }
            0x1B => { if self.state == State::Osc { self.osc_dispatch(); } self.inter = 0; self.state = State::Escape; return; }
            _ => {}
        }
        match self.state {
            State::Ground => match b {
                0x00..=0x1F => self.control(b),
                0x20..=0x7E => self.print(b as char),
                0x7F => {}
                0xC2..=0xDF => self.utf = Utf { code: (b & 0x1F) as u32, need: 1, lo: 0x80, hi: 0xBF },
                0xE0 => self.utf = Utf { code: 0, need: 2, lo: 0xA0, hi: 0xBF },
                0xED => self.utf = Utf { code: 0x0D, need: 2, lo: 0x80, hi: 0x9F },
                0xE1..=0xEF => self.utf = Utf { code: (b & 0x0F) as u32, need: 2, lo: 0x80, hi: 0xBF },
                0xF0 => self.utf = Utf { code: 0, need: 3, lo: 0x90, hi: 0xBF },
                0xF1..=0xF3 => self.utf = Utf { code: (b & 0x07) as u32, need: 3, lo: 0x80, hi: 0xBF },
                0xF4 => self.utf = Utf { code: 4, need: 3, lo: 0x80, hi: 0x8F },
                _ => self.print('\u{FFFD}'),
            },
            State::Escape => match b {
                0x00..=0x1F => self.control(b),
                0x20..=0x2F => { self.inter = b; self.state = State::EscInter; }
                b'[' => { self.params = [0; PARAMS]; self.count = 0; self.sub = 0; self.private = 0; self.inter = 0; self.state = State::CsiEntry; }
                b']' => { self.osc.clear(); self.state = State::Osc; }
                b'P' | b'X' | b'^' | b'_' => self.state = State::Ignore,
                0x30..=0x7E => { self.state = State::Ground; self.esc_dispatch(0, b); }
                _ => {}
            },
            State::EscInter => match b {
                0x00..=0x1F => self.control(b),
                0x20..=0x2F => self.inter = 0xFF,
                0x30..=0x7E => { self.state = State::Ground; let inter = self.inter; self.esc_dispatch(inter, b); }
                _ => {}
            },
            State::CsiEntry | State::CsiParam => match b {
                0x00..=0x1F => self.control(b),
                b'0'..=b'9' => { self.digit(b - b'0'); self.state = State::CsiParam; }
                b';' | b':' => { self.separator(b == b':'); self.state = State::CsiParam; }
                0x3C..=0x3F if self.state == State::CsiEntry => { self.private = b; self.state = State::CsiParam; }
                0x3C..=0x3F => self.state = State::CsiIgnore,
                0x20..=0x2F => { self.inter = b; self.state = State::CsiInter; }
                0x40..=0x7E => { self.state = State::Ground; self.csi_dispatch(b); }
                _ => {}
            },
            State::CsiInter => match b {
                0x00..=0x1F => self.control(b),
                0x20..=0x2F => self.inter = 0xFF,
                0x30..=0x3F => self.state = State::CsiIgnore,
                0x40..=0x7E => { self.state = State::Ground; self.csi_dispatch(b); }
                _ => {}
            },
            State::CsiIgnore => match b {
                0x00..=0x1F => self.control(b),
                0x40..=0x7E => self.state = State::Ground,
                _ => {}
            },
            State::Osc => match b {
                0x07 => { self.osc_dispatch(); self.state = State::Ground; }
                0x00..=0x1F => {}
                _ => if self.osc.len() < OSC_MAX { self.osc.push(b) },
            },
            State::Ignore => {}
        }
    }

    fn digit(&mut self, d: u8) {
        if self.count == 0 { self.count = 1; }
        if let Some(p) = self.params.get_mut(self.count - 1) { *p = (*p as u32 * 10 + d as u32).min(PARAM_MAX as u32) as u16; }
    }

    fn separator(&mut self, colon: bool) {
        if self.count == 0 { self.count = 1; }
        self.count = self.count.saturating_add(1);
        let i = self.count - 1;
        if i < PARAMS && colon { self.sub |= 1 << i; }
    }

    /// Parameter `i`, or `default` when it is missing or 0.
    fn param(&self, i: usize, default: usize) -> usize {
        if i < self.count.min(PARAMS) && self.params[i] != 0 { self.params[i] as usize } else { default }
    }

    fn control(&mut self, b: u8) {
        match b {
            0x07 => self.bells = self.bells.saturating_add(1),
            0x08 => { self.wrap = false; self.x = self.x.saturating_sub(1); }
            0x09 => self.tab(1),
            0x0A..=0x0C => { self.index(); if self.modes.newline { self.x = 0; } }
            0x0D => { self.x = 0; self.wrap = false; }
            0x0E => self.gl = 1,
            0x0F => self.gl = 0,
            _ => {}
        }
    }

    fn print(&mut self, c: char) {
        let c = match self.g[self.gl] {
            Charset::Ascii => c,
            Charset::Uk => if c == '#' { '£' } else { c },
            Charset::Lines => lines(c),
        };
        self.put(c);
    }

    /// Writes a character at the cursor and moves past it, wrapping first if the last column was written.
    fn put(&mut self, c: char) {
        let w = width(c);
        if w == 0 { return; }
        if self.wrap { self.x = 0; self.index(); }
        self.wrap = false;
        if w == 2 && self.x + 1 >= self.cols {
            if self.cols < 2 { return; }
            if self.modes.autowrap { let (x, y) = (self.x, self.y); self.erase_cells(y, x, self.cols); self.x = 0; self.index(); } else { self.x = self.cols - 2; }
        }
        if self.modes.insert { self.insert_cells(w); }
        let (x, y, style) = (self.x, self.y, self.style());
        self.split_at(x, y);
        self.split_at(x + w, y);
        self.set(x, y, Cell { ch: c, style });
        if w == 2 { self.set(x + 1, y, Cell { ch: TAIL, style }); }
        if x + w >= self.cols { self.x = self.cols - 1; self.wrap = self.modes.autowrap; } else { self.x = x + w; }
        self.last = Some(c);
    }

    /// Blanks a wide character that a change starting or ending at cell (x, y) would cut in two.
    fn split_at(&mut self, x: usize, y: usize) {
        if x == 0 || x >= self.cols || self.get(x, y).ch != TAIL { return; }
        for c in [x - 1, x] { let s = self.get(c, y).style; self.set(c, y, Cell { ch: ' ', style: s }); }
    }

    fn esc_dispatch(&mut self, inter: u8, b: u8) {
        match (inter, b) {
            (0, b'7') => self.save_cursor(),
            (0, b'8') => self.restore_cursor(),
            (0, b'D') => self.index(),
            (0, b'E') => { self.x = 0; self.index(); }
            (0, b'H') => self.tabs[self.x] = true,
            (0, b'M') => self.reverse_index(),
            (0, b'c') => self.reset(),
            (0, b'=') => self.modes.keypad = true,
            (0, b'>') => self.modes.keypad = false,
            (b'(' | b')', set) => self.g[(inter == b')') as usize] = match set { b'0' => Charset::Lines, b'A' => Charset::Uk, _ => Charset::Ascii },
            (b'#', b'8') => {
                let e = Cell { ch: 'E', style: self.default };
                for c in self.screen_mut() { *c = e; }
                self.top = 0;
                self.bottom = self.rows;
                self.goto(0, 0);
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, f: u8) {
        if self.inter == 0xFF { return; }
        let n = self.param(0, 1);
        match (self.private, self.inter, f) {
            (0, 0, b'@') => self.insert_cells(n),
            (0, 0, b'A') => self.up(n),
            (0, 0, b'B' | b'e') => self.down(n),
            (0, 0, b'C' | b'a') => self.right(n),
            (0, 0, b'D') => self.left(n),
            (0, 0, b'E') => { self.down(n); self.x = 0; }
            (0, 0, b'F') => { self.up(n); self.x = 0; }
            (0, 0, b'G' | b'`') => self.goto_x(n - 1),
            (0, 0, b'H' | b'f') => self.goto(self.param(1, 1) - 1, n - 1),
            (0, 0, b'I') => self.tab(n),
            (0 | b'?', 0, b'J') => self.erase_display(self.param(0, 0)),
            (0 | b'?', 0, b'K') => self.erase_line(self.param(0, 0)),
            (0, 0, b'L') => self.insert_lines(n),
            (0, 0, b'M') => self.delete_lines(n),
            (0, 0, b'P') => self.delete_cells(n),
            (0, 0, b'S') => { let (t, b) = (self.top, self.bottom); self.scroll_up(t, b, n, t == 0); }
            (0, 0, b'T') if self.count <= 1 => { let (t, b) = (self.top, self.bottom); self.scroll_down(t, b, n); }
            (0, 0, b'X') => { let (x, y) = (self.x, self.y); self.erase_cells(y, x, x.saturating_add(n)); self.wrap = false; }
            (0, 0, b'Z') => self.back_tab(n),
            (0, 0, b'b') => if let Some(c) = self.last { for _ in 0..n.min(self.cols * self.rows) { self.put(c); } },
            (0, 0, b'c') => if self.param(0, 0) == 0 { self.reply(DA1) },
            (b'>', 0, b'c') => if self.param(0, 0) == 0 { self.reply(DA2) },
            (0, 0, b'd') => self.goto_y(n - 1),
            (0, 0, b'g') => match self.param(0, 0) { 0 => self.tabs[self.x] = false, 3 => self.tabs.iter_mut().for_each(|t| *t = false), _ => {} },
            (0, 0, b'h') => self.ansi_modes(true),
            (0, 0, b'l') => self.ansi_modes(false),
            (b'?', 0, b'h') => self.dec_modes(true),
            (b'?', 0, b'l') => self.dec_modes(false),
            (0, 0, b'm') => self.sgr(),
            (0, 0, b'n') => match self.param(0, 0) {
                5 => self.reply(b"\x1b[0n"),
                6 => {
                    let row = self.y + 1 - if self.modes.origin { self.top } else { 0 };
                    let mut out = Bytes::new();
                    out.push(b"\x1b[");
                    out.number(row);
                    out.push(b";");
                    out.number(self.x + 1);
                    out.push(b"R");
                    self.reply(out.as_slice());
                }
                _ => {}
            },
            (0, 0, b'r') => {
                let (top, bottom) = (self.param(0, 1), self.param(1, self.rows));
                if top < bottom && bottom <= self.rows { self.top = top - 1; self.bottom = bottom; self.goto(0, 0); }
            }
            (0, 0, b's') if self.count == 0 => self.save_cursor(),
            (0, 0, b'u') => self.restore_cursor(),
            (0, b'!', b'p') => self.soft_reset(),
            _ => {}
        }
    }

    fn ansi_modes(&mut self, on: bool) {
        for i in 0..self.count.min(PARAMS) {
            match self.params[i] { 4 => self.modes.insert = on, 20 => self.modes.newline = on, _ => {} }
        }
    }

    fn dec_modes(&mut self, on: bool) {
        for i in 0..self.count.min(PARAMS) {
            match self.params[i] {
                1 => self.modes.cursor_keys = on,
                6 => { self.modes.origin = on; self.goto(0, 0); }
                7 => { self.modes.autowrap = on; if !on { self.wrap = false; } }
                25 => self.modes.cursor = on,
                47 => self.on_alt = on,
                1047 => {
                    if !on && self.on_alt { self.clear_screen(); }
                    self.on_alt = on;
                }
                1048 => if on { self.save_cursor() } else { self.restore_cursor() },
                1049 => {
                    if on && !self.on_alt { self.save_cursor(); self.on_alt = true; self.clear_screen(); }
                    if !on && self.on_alt { self.on_alt = false; self.restore_cursor(); }
                }
                2004 => self.modes.paste = on,
                _ => {}
            }
        }
    }

    fn sgr(&mut self) {
        let n = self.count.min(PARAMS);
        if n == 0 { self.pen = Pen::PLAIN; return; }
        let mut i = 0;
        while i < n {
            let v = self.params[i];
            match v {
                0 => self.pen = Pen::PLAIN,
                1 => self.pen.bold = true,
                2 => self.pen.dim = true,
                7 => self.pen.reverse = true,
                8 => self.pen.conceal = true,
                21 | 22 => { self.pen.bold = false; self.pen.dim = false; }
                27 => self.pen.reverse = false,
                28 => self.pen.conceal = false,
                30..=37 => self.pen.fg = Color::Index((v - 30) as u8),
                39 => self.pen.fg = Color::Default,
                40..=47 => self.pen.bg = Color::Index((v - 40) as u8),
                49 => self.pen.bg = Color::Default,
                90..=97 => self.pen.fg = Color::Index((v - 90 + 8) as u8),
                100..=107 => self.pen.bg = Color::Index((v - 100 + 8) as u8),
                38 | 48 => {
                    let (color, used) = self.extended(i + 1, n);
                    if let Some(c) = color { if v == 38 { self.pen.fg = c; } else { self.pen.bg = c; } }
                    i += used;
                }
                _ => {}
            }
            i += 1;
        }
    }

    /// A colour of 38 or 48 from parameter `i` on: 5;n or 2;r;g;b, or the same with colons (2:cs:r:g:b too). Returns
    /// the colour and how many parameters it took.
    fn extended(&self, i: usize, n: usize) -> (Option<Color>, usize) {
        let rgb = |r: u16, g: u16, b: u16| Color::Rgb((r.min(255) as u32) << 16 | (g.min(255) as u32) << 8 | b.min(255) as u32);
        if i < n && self.sub & (1 << i) != 0 {
            let mut j = i;
            while j < n && self.sub & (1 << j) != 0 { j += 1; }
            let color = match self.params[i..j] {
                [5, index, ..] => Some(Color::Index(index.min(255) as u8)),
                [2, _, r, g, b, ..] => Some(rgb(r, g, b)),
                [2, r, g, b] => Some(rgb(r, g, b)),
                _ => None,
            };
            return (color, j - i);
        }
        match self.params.get(i) {
            Some(5) if i + 1 < n => (Some(Color::Index(self.params[i + 1].min(255) as u8)), 2),
            Some(2) if i + 3 < n => (Some(rgb(self.params[i + 1], self.params[i + 2], self.params[i + 3])), 4),
            _ => (None, n.saturating_sub(i)),
        }
    }

    fn osc_dispatch(&mut self) {
        let osc = core::mem::take(&mut self.osc);
        let (number, text) = match osc.iter().position(|&b| b == b';') { Some(p) => (&osc[..p], &osc[p + 1..]), None => (&osc[..], &[][..]) };
        if number == b"0" || number == b"2" { self.title = String::from_utf8_lossy(text).chars().filter(|c| !c.is_control()).collect(); }
        self.osc = osc;
        self.osc.clear();
    }

    fn reply(&mut self, bytes: &[u8]) { if self.replies.len() + bytes.len() <= REPLY_MAX { self.replies.extend_from_slice(bytes); } }

    fn save_cursor(&mut self) {
        self.saved[self.on_alt as usize] = Saved { x: self.x, y: self.y, pen: self.pen, origin: self.modes.origin, wrap: self.wrap, g: self.g, gl: self.gl };
    }

    fn restore_cursor(&mut self) {
        let s = self.saved[self.on_alt as usize];
        self.x = s.x.min(self.cols - 1);
        self.y = s.y.min(self.rows - 1);
        self.pen = s.pen;
        self.modes.origin = s.origin;
        self.wrap = s.wrap && self.modes.autowrap;
        self.g = s.g;
        self.gl = s.gl;
    }

    /// RIS: everything but the size, the colours, the title and the scrollback back to the start.
    fn reset(&mut self) {
        self.on_alt = false;
        let blank = self.blank_default();
        for c in self.main.iter_mut().chain(self.alt.iter_mut()) { *c = blank; }
        self.x = 0;
        self.y = 0;
        self.wrap = false;
        self.pen = Pen::PLAIN;
        self.top = 0;
        self.bottom = self.rows;
        self.tabs = tabs(self.cols);
        self.saved = [Saved::HOME; 2];
        self.g = [Charset::Ascii; 2];
        self.gl = 0;
        self.modes = Modes::START;
        self.last = None;
    }

    /// DECSTR: the modes, the pen, the region and the charsets back to the start; the screen stays.
    fn soft_reset(&mut self) {
        self.modes = Modes { newline: self.modes.newline, ..Modes::START };
        self.pen = Pen::PLAIN;
        self.top = 0;
        self.bottom = self.rows;
        self.g = [Charset::Ascii; 2];
        self.gl = 0;
        self.saved = [Saved::HOME; 2];
    }

    fn screen(&self) -> &[Cell] { if self.on_alt { &self.alt } else { &self.main } }
    fn screen_mut(&mut self) -> &mut [Cell] { if self.on_alt { &mut self.alt } else { &mut self.main } }
    fn get(&self, x: usize, y: usize) -> Cell { self.screen()[y * self.cols + x] }
    fn set(&mut self, x: usize, y: usize, c: Cell) { let cols = self.cols; self.screen_mut()[y * cols + x] = c; }
    fn blank_default(&self) -> Cell { Cell { ch: ' ', style: self.default } }
    /// An erased cell: the pen's background (as xterm's erasing does), the default foreground.
    fn blank(&self) -> Cell { Cell { ch: ' ', style: Style::new(self.default.fg, self.color(self.pen.bg, false)) } }

    fn color(&self, c: Color, fg: bool) -> u32 {
        match c {
            Color::Default => if fg { self.default.fg } else { self.default.bg },
            Color::Index(i) => indexed(&self.palette, i),
            Color::Rgb(v) => v,
        }
    }

    fn style(&self) -> Style {
        let p = self.pen;
        let fg = match p.fg { Color::Index(i) if p.bold && i < 8 => Color::Index(i + 8), other => other };
        let (mut fg, mut bg) = (self.color(fg, true), self.color(p.bg, false));
        if p.dim { fg = mix(fg, bg); }
        if p.reverse { core::mem::swap(&mut fg, &mut bg); }
        if p.conceal { fg = bg; }
        Style::new(fg, bg)
    }

    fn index(&mut self) {
        self.wrap = false;
        if self.y + 1 == self.bottom { let (t, b) = (self.top, self.bottom); self.scroll_up(t, b, 1, t == 0); } else if self.y + 1 < self.rows { self.y += 1; }
    }

    fn reverse_index(&mut self) {
        self.wrap = false;
        if self.y == self.top { let (t, b) = (self.top, self.bottom); self.scroll_down(t, b, 1); } else if self.y > 0 { self.y -= 1; }
    }

    /// Moves lines `from..to` up by `n`, blank lines coming in at the bottom; the main screen's lines leaving its top go
    /// to the scrollback when `keep`.
    fn scroll_up(&mut self, from: usize, to: usize, n: usize, keep: bool) {
        let (cols, n) = (self.cols, n.min(to - from));
        if n == 0 { return; }
        if keep && from == 0 && !self.on_alt {
            for r in 0..n { let line = self.main[r * cols..(r + 1) * cols].to_vec(); self.keep(line); }
        }
        let blank = self.blank();
        let s = self.screen_mut();
        s.copy_within((from + n) * cols..to * cols, from * cols);
        s[(to - n) * cols..to * cols].fill(blank);
    }

    /// Moves lines `from..to` down by `n`, blank lines coming in at the top.
    fn scroll_down(&mut self, from: usize, to: usize, n: usize) {
        let (cols, n) = (self.cols, n.min(to - from));
        if n == 0 { return; }
        let blank = self.blank();
        let s = self.screen_mut();
        s.copy_within(from * cols..(to - n) * cols, (from + n) * cols);
        s[from * cols..(from + n) * cols].fill(blank);
    }

    fn keep(&mut self, mut line: Vec<Cell>) {
        let blank = self.blank_default();
        while line.last() == Some(&blank) { line.pop(); }
        line.shrink_to_fit();
        if self.history.len() >= SCROLLBACK { self.history.pop_front(); }
        self.history.push_back(line);
    }

    fn insert_lines(&mut self, n: usize) {
        if self.y < self.top || self.y >= self.bottom { return; }
        let (y, b) = (self.y, self.bottom);
        self.scroll_down(y, b, n);
        self.x = 0;
        self.wrap = false;
    }

    fn delete_lines(&mut self, n: usize) {
        if self.y < self.top || self.y >= self.bottom { return; }
        let (y, b) = (self.y, self.bottom);
        self.scroll_up(y, b, n, false);
        self.x = 0;
        self.wrap = false;
    }

    fn insert_cells(&mut self, n: usize) {
        let (x, y, cols) = (self.x, self.y, self.cols);
        let n = n.min(cols - x);
        self.split_at(x, y);
        let blank = self.blank();
        let line = &mut self.screen_mut()[y * cols..(y + 1) * cols];
        line.copy_within(x..cols - n, x + n);
        line[x..x + n].fill(blank);
        if line[cols - 1].ch != TAIL && width(line[cols - 1].ch) == 2 { line[cols - 1] = blank; }
        self.wrap = false;
    }

    fn delete_cells(&mut self, n: usize) {
        let (x, y, cols) = (self.x, self.y, self.cols);
        let n = n.min(cols - x);
        self.split_at(x, y);
        self.split_at(x + n, y);
        let blank = self.blank();
        let line = &mut self.screen_mut()[y * cols..(y + 1) * cols];
        line.copy_within(x + n..cols, x);
        line[cols - n..].fill(blank);
        self.wrap = false;
    }

    /// Erases cells `from..to` of line `y`.
    fn erase_cells(&mut self, y: usize, from: usize, to: usize) {
        let to = to.min(self.cols);
        if from >= to { return; }
        self.split_at(from, y);
        self.split_at(to, y);
        let (cols, blank) = (self.cols, self.blank());
        self.screen_mut()[y * cols + from..y * cols + to].fill(blank);
    }

    fn erase_display(&mut self, mode: usize) {
        let (x, y, rows, cols) = (self.x, self.y, self.rows, self.cols);
        match mode {
            0 => { self.erase_cells(y, x, cols); for r in y + 1..rows { self.erase_cells(r, 0, cols); } }
            1 => { for r in 0..y { self.erase_cells(r, 0, cols); } self.erase_cells(y, 0, x + 1); }
            2 => for r in 0..rows { self.erase_cells(r, 0, cols); },
            3 => self.history.clear(),
            _ => {}
        }
        self.wrap = false;
    }

    fn erase_line(&mut self, mode: usize) {
        let (x, y, cols) = (self.x, self.y, self.cols);
        match mode { 0 => self.erase_cells(y, x, cols), 1 => self.erase_cells(y, 0, x + 1), 2 => self.erase_cells(y, 0, cols), _ => {} }
        self.wrap = false;
    }

    fn clear_screen(&mut self) { let blank = self.blank(); self.screen_mut().fill(blank); }

    fn tab(&mut self, n: usize) {
        self.wrap = false;
        for _ in 0..n.min(self.cols) {
            let mut x = self.x + 1;
            while x < self.cols && !self.tabs[x] { x += 1; }
            self.x = x.min(self.cols - 1);
            if self.x == self.cols - 1 { break; }
        }
    }

    fn back_tab(&mut self, n: usize) {
        self.wrap = false;
        for _ in 0..n.min(self.cols) {
            if self.x == 0 { break; }
            let mut x = self.x - 1;
            while x > 0 && !self.tabs[x] { x -= 1; }
            self.x = x;
        }
    }

    fn up(&mut self, n: usize) { let top = if self.y >= self.top { self.top } else { 0 }; self.y = self.y.saturating_sub(n).max(top); self.wrap = false; }
    fn down(&mut self, n: usize) { let bottom = if self.y < self.bottom { self.bottom } else { self.rows }; self.y = self.y.saturating_add(n).min(bottom - 1); self.wrap = false; }
    fn right(&mut self, n: usize) { self.x = self.x.saturating_add(n).min(self.cols - 1); self.wrap = false; }
    fn left(&mut self, n: usize) { self.x = self.x.saturating_sub(n); self.wrap = false; }
    fn goto_x(&mut self, x: usize) { self.x = x.min(self.cols - 1); self.wrap = false; }
    fn goto_y(&mut self, y: usize) {
        self.y = if self.modes.origin { (self.top + y).min(self.bottom - 1) } else { y.min(self.rows - 1) };
        self.wrap = false;
    }
    fn goto(&mut self, x: usize, y: usize) { self.goto_y(y); self.goto_x(x); }
}

fn clamp(cols: usize, rows: usize) -> (usize, usize) { (cols.clamp(1, MAX_COLS), rows.clamp(1, MAX_ROWS)) }

fn tabs(cols: usize) -> Vec<bool> { (0..cols).map(|x| x > 0 && x % 8 == 0).collect() }

/// A screen of `cols` columns copied into `new_cols` × `new_rows`, from its line `skip` on, cut or padded with `blank`.
fn refit(old: &[Cell], cols: usize, skip: usize, new_cols: usize, new_rows: usize, blank: Cell) -> Vec<Cell> {
    let mut out = vec![blank; new_cols * new_rows];
    let old_rows = old.len() / cols;
    for r in 0..new_rows.min(old_rows.saturating_sub(skip)) {
        let w = cols.min(new_cols);
        out[r * new_cols..r * new_cols + w].copy_from_slice(&old[(r + skip) * cols..(r + skip) * cols + w]);
        let last = &mut out[r * new_cols + new_cols - 1];
        if new_cols < cols && last.ch != TAIL && width(last.ch) == 2 { *last = Cell { ch: ' ', style: last.style }; }
    }
    out
}

/// Colour `i` of the 256: the palette's 16, the 6×6×6 cube, then 24 greys.
fn indexed(palette: &[u32; 16], i: u8) -> u32 {
    match i {
        0..=15 => palette[i as usize],
        16..=231 => {
            let i = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v as u32 };
            level(i / 36) << 16 | level(i / 6 % 6) << 8 | level(i % 6)
        }
        _ => { let g = 8 + 10 * (i - 232) as u32; g << 16 | g << 8 | g }
    }
}

/// Halfway between two colours (dim text).
fn mix(a: u32, b: u32) -> u32 {
    let ch = |s: u32| ((a >> s & 0xFF) + (b >> s & 0xFF)) / 2;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

/// Cells a character takes: 0 for combining marks and zero-width characters, 2 for East Asian wide ones.
pub fn width(c: char) -> usize {
    match c as u32 {
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200B..=0x200F | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F => 0,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// The DEC special graphics set: line drawing for `` ` `` to `~`.
fn lines(c: char) -> char {
    const SET: [char; 31] = ['◆', '▒', '␉', '␌', '␍', '␊', '°', '±', '␤', '␋', '┘', '┐', '┌', '└', '┼', '⎺', '⎻', '─', '⎼', '⎽',
                             '├', '┤', '┴', '┬', '│', '≤', '≥', 'π', '≠', '£', '·'];
    match c { '`'..='~' => SET[c as usize - '`' as usize], _ => c }
}

/// The control code Ctrl with a key sends (Ctrl+A is 1, Ctrl+[ is ESC, Ctrl+? is DEL), by the key's US-layout letter.
fn control_byte(key: Key) -> Option<u8> {
    match key.letter()? {
        c @ 'a'..='z' => Some(c as u8 - b'a' + 1),
        '@' | ' ' | '2' => Some(0),
        '[' | '3' => Some(0x1B),
        '\\' | '4' => Some(0x1C),
        ']' | '5' => Some(0x1D),
        '^' | '6' => Some(0x1E),
        '_' | '7' | '/' => Some(0x1F),
        '8' | '?' => Some(0x7F),
        _ => None,
    }
}

fn tilde(out: &mut Bytes, n: usize, m: usize) {
    out.push(b"\x1b[");
    out.number(n);
    if m > 1 { out.push(b";"); out.number(m); }
    out.push(b"~");
}

/// `n` in decimal into `out`; returns the length.
fn decimal(mut n: usize, out: &mut [u8; 20]) -> usize {
    let mut tmp = [0u8; 20];
    let mut k = 0;
    loop { tmp[k] = b'0' + (n % 10) as u8; k += 1; n /= 10; if n == 0 { break; } }
    for i in 0..k { out[i] = tmp[k - 1 - i]; }
    k
}
