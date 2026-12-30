//! The on-screen keyboard of `wm` (100005-APP-0197 item 5, MOB's request of 2026-12-16): rows of keys over the foot of
//! the first screen that make the event words a keyboard's keys make, for whatever has the keys (the window in front, or
//! wm's own Run line). Its icon beside the launcher's opens it and its own ▼ hides it, so a finger alone types into any
//! window. English, Russian, digits and signs; a key counts when the finger lifts on the key it pressed, and a hold
//! gives a letter's other form (е → ё, ь → ъ). Four arrow keys in every layer move through a menu, the launcher or a
//! window's text (100005-APP-0212). No system calls: tests/wm_host.rs.
use crate::abi::{KEY_BACKSPACE, KEY_DOWN, KEY_ENTER, KEY_LEFT, KEY_RIGHT, KEY_UP, MOD_CAPS, MOD_SHIFT};
use crate::keys;
use crate::launcher::{target, HOLD_MS};
use crate::tui::{Grid, Rect, Style};
use alloc::vec::Vec;

/// Rows of keys.
pub const ROWS: usize = 5;
/// What the keys show: English or Russian letters, digits, or signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer { Latin, Cyrillic, Digits, Signs }

/// What a key is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap { Char(char), Esc, Tab, Shift, Backspace, Enter, Space, Letters, Digits, Signs, Language, Hide, Left, Up, Down, Right }

/// Shift: off, for the next letter, or held for every letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift { Off, Once, Lock }

/// A key on the panel: where a press counts (its row's band, its edge keys to the panel's sides), the part drawn, and
/// what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot { pub hit: Rect, pub face: Rect, pub cap: Cap }

/// What a finger's lift did: nothing to send, a key's event word for whatever has the keys, or Hide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome { Stay, Type(usize), Hide }

/// A finger down: where and when, the key it pressed, and whether it is still on that key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Press { at: usize, slot: Option<usize>, over: bool }

/// The keyboard: shown or not, the layer, the letters it goes back to, the shift and the finger down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keyboard { pub open: bool, pub layer: Layer, pub letters: Layer, pub shift: Shift, press: Option<Press> }

impl Default for Keyboard {
    fn default() -> Self { Self { open: false, layer: Layer::Latin, letters: Layer::Latin, shift: Shift::Off, press: None } }
}

/// The keys' rows over the first screen `first` with cells of `cell` pixels: a target high each (`launcher::TARGET_PX`,
/// whatever the text's scale), about half the room between the bars together, just above the status line.
pub fn panel(first: Rect, cell: (usize, usize)) -> Rect {
    let room = first.h.saturating_sub(2);
    let h = (target(cell).1 * ROWS).min((room / 2).max(ROWS)).min(room);
    Rect::new(first.x, first.bottom().saturating_sub(1 + h).max(first.y), first.w, h)
}

/// The keyboard's icon right of the launcher's `launcher` icon on the desk `area`, as large.
pub fn icon(area: Rect, launcher: Rect) -> Rect {
    let x = (launcher.right() + 1).min(area.right().saturating_sub(launcher.w));
    Rect::new(x, launcher.y, launcher.w, launcher.h)
}

/// Draws the icon: a row of keys over a space bar in a lit square.
pub fn draw_icon(grid: &mut Grid, r: Rect) {
    let style = Style::new(0xFFFFFF, 0x2F6FA0);
    grid.fill(r, ' ', style);
    let (x, y) = (r.x + r.w.saturating_sub(3) / 2, r.y + r.h / 2);
    grid.text_max(x, y.saturating_sub((r.h >= 3) as usize), "•••", r.w, style);
    if r.h >= 3 { grid.text_max(x, y, "▬▬▬", r.w, style); }
}

// A row's letters, each a key wide (two halves).
fn letters(text: &str, out: &mut Vec<(Cap, usize)>) { out.extend(text.chars().map(|c| (Cap::Char(c), 2))); }

/// Row `n` of `layer`: keys and their relative widths.
pub fn row(layer: Layer, n: usize) -> Vec<(Cap, usize)> {
    let mut out = Vec::new();
    if n == 0 {
        return alloc::vec![(Cap::Esc, 3), (Cap::Tab, 3), (Cap::Left, 3), (Cap::Up, 3), (Cap::Down, 3), (Cap::Right, 3), (Cap::Hide, 4)];
    }
    match (layer, n - 1) {
        (Layer::Latin, 0) => letters("qwertyuiop", &mut out),
        (Layer::Latin, 1) => letters("asdfghjkl", &mut out),
        (Layer::Latin, 2) => { out.push((Cap::Shift, 4)); letters("zxcvbnm", &mut out); out.push((Cap::Backspace, 4)); }
        (Layer::Cyrillic, 0) => letters("йцукенгшщзх", &mut out),
        (Layer::Cyrillic, 1) => letters("фывапролджэ", &mut out),
        (Layer::Cyrillic, 2) => { out.push((Cap::Shift, 2)); letters("ячсмитьбю", &mut out); out.push((Cap::Backspace, 2)); }
        (Layer::Digits, 0) => letters("1234567890", &mut out),
        (Layer::Digits, 1) => letters("-/:;()$&@\"", &mut out),
        (Layer::Digits, 2) => { out.push((Cap::Signs, 4)); letters("+_?!'", &mut out); out.push((Cap::Backspace, 4)); }
        (Layer::Signs, 0) => letters("[]{}#%^*+=", &mut out),
        (Layer::Signs, 1) => letters("_\\|~<>`№", &mut out),
        (Layer::Signs, 2) => { out.push((Cap::Digits, 4)); letters("«»€£°", &mut out); out.push((Cap::Backspace, 4)); }
        _ => {
            let first = if matches!(layer, Layer::Latin | Layer::Cyrillic) { Cap::Digits } else { Cap::Letters };
            out.extend([(first, 3), (Cap::Language, 3), (Cap::Char(','), 2), (Cap::Space, 8), (Cap::Char('.'), 2), (Cap::Enter, 4)]);
        }
    }
    out
}

/// A letter's other form, which a hold types.
pub fn other(c: char) -> Option<char> {
    Some(match c { 'е' => 'ё', 'Е' => 'Ё', 'ь' => 'ъ', 'Ь' => 'Ъ', _ => return None })
}

impl Keyboard {
    pub fn new() -> Self { Self::default() }

    /// The keys of the layer shown over `panel`: each row a band of the panel, centred with full-width hit areas.
    pub fn slots(&self, panel: Rect) -> Vec<Slot> {
        let mut out = Vec::new();
        let letters = (panel.h + 2) / ROWS;
        let strip = panel.h.saturating_sub(3 * letters) / 2;
        let edge = |r: usize| match r {
            0 => panel.y,
            ROWS => panel.bottom(),
            _ if panel.h < 10 => panel.y + panel.h * r / ROWS,
            _ => panel.y + strip + (r - 1) * letters,
        };
        for n in 0..ROWS {
            let y = edge(n);
            let h = edge(n + 1) - y;
            if h == 0 { continue; }
            let keys = row(self.layer, n);
            let total: usize = keys.iter().map(|k| k.1).sum();
            let pad = if n == 2 && self.layer == Layer::Latin { 1 } else { 0 };
            let width = total + 2 * pad;
            let col = |a| panel.x + (panel.w * a + width / 2) / width;
            let mut at = pad;
            for (i, &(cap, units)) in keys.iter().enumerate() {
                let x0 = col(at);
                at += units;
                let x1 = col(at);
                let from = if i == 0 { panel.x } else { x0 };
                let to = if i + 1 == keys.len() { panel.right() } else { x1 };
                out.push(Slot { hit: Rect::new(from, y, to - from, h), face: Rect::new(x0, y, x1 - x0, h), cap });
            }
        }
        out
    }

    // The key at cell (x, y).
    fn at(&self, panel: Rect, x: usize, y: usize) -> Option<usize> { self.slots(panel).iter().position(|s| s.hit.contains(x, y)) }

    /// A finger down at (x, y) at `now` ms.
    pub fn press(&mut self, panel: Rect, x: usize, y: usize, now: usize) {
        let slot = self.at(panel, x, y);
        self.press = Some(Press { at: now, slot, over: slot.is_some() });
    }

    /// The finger at (x, y): the key it pressed is lit while the finger stays on it.
    pub fn drag(&mut self, panel: Rect, x: usize, y: usize) {
        let now = self.at(panel, x, y);
        if let Some(p) = self.press.as_mut() { p.over = p.slot.is_some() && now == p.slot; }
    }

    /// The keys shown and the shift, for the log: `EN`, `RU`, `123` or `SIGNS`, `+SHIFT` or `+CAPS`.
    pub fn name(&self) -> alloc::string::String {
        let layer = match self.layer { Layer::Latin => "EN", Layer::Cyrillic => "RU", Layer::Digits => "123", Layer::Signs => "SIGNS" };
        alloc::format!("{}{}", layer, match self.shift { Shift::Off => "", Shift::Once => "+SHIFT", Shift::Lock => "+CAPS" })
    }

    /// Whether a finger is down on the keyboard.
    pub fn pressing(&self) -> bool { self.press.is_some() }

    /// The key the finger is on, lit.
    pub fn pressed(&self) -> Option<usize> { self.press.filter(|p| p.over).and_then(|p| p.slot) }

    /// The finger's press is forgotten: the screen turned, or the keyboard was laid out again or hidden.
    pub fn cancel(&mut self) { self.press = None; }

    /// The finger lifted at (x, y) at `now`: on the key it pressed, that key does what it is (a hold typing a letter's
    /// other form); anywhere else, nothing.
    pub fn release(&mut self, panel: Rect, x: usize, y: usize, now: usize) -> Outcome {
        let Some(p) = self.press.take() else { return Outcome::Stay };
        let slots = self.slots(panel);
        let Some(index) = p.slot.filter(|&i| slots[i].hit.contains(x, y)) else { return Outcome::Stay };
        self.tap(slots[index].cap, now.saturating_sub(p.at) >= HOLD_MS)
    }

    /// What a key does: a character, Space, Backspace, Enter or an arrow is typed; the others change the keys shown.
    pub fn tap(&mut self, cap: Cap, held: bool) -> Outcome {
        match cap {
            Cap::Char(c) => {
                let c = if held { other(c).unwrap_or(c) } else { c };
                let upper = self.shift != Shift::Off && c.is_alphabetic();
                let mods = match self.shift { Shift::Once if upper => MOD_SHIFT, Shift::Lock if upper => MOD_CAPS, _ => 0 };
                let c = if upper { c.to_uppercase().next().unwrap_or(c) } else { c };
                if self.shift == Shift::Once && upper { self.shift = Shift::Off; }
                Outcome::Type(keys::event(0, c as u32, mods))
            }
            Cap::Esc => Outcome::Type(keys::event(crate::abi::KEY_ESC, 27, 0)),
            Cap::Tab => Outcome::Type(keys::event(crate::abi::KEY_TAB, 9, 0)),
            Cap::Space => Outcome::Type(keys::event(0, ' ' as u32, 0)),
            Cap::Backspace => Outcome::Type(keys::event(KEY_BACKSPACE, 0x08, 0)),
            Cap::Enter => Outcome::Type(keys::event(KEY_ENTER, '\n' as u32, 0)),
            // An arrow is a keyboard's arrow: no text, no Shift.
            Cap::Left => Outcome::Type(keys::event(KEY_LEFT, 0, 0)),
            Cap::Up => Outcome::Type(keys::event(KEY_UP, 0, 0)),
            Cap::Down => Outcome::Type(keys::event(KEY_DOWN, 0, 0)),
            Cap::Right => Outcome::Type(keys::event(KEY_RIGHT, 0, 0)),
            Cap::Shift => { self.shift = match self.shift { Shift::Off => Shift::Once, Shift::Once => Shift::Lock, Shift::Lock => Shift::Off }; Outcome::Stay }
            Cap::Digits => { self.layer = Layer::Digits; Outcome::Stay }
            Cap::Signs => { self.layer = Layer::Signs; Outcome::Stay }
            Cap::Letters => { self.layer = self.letters; Outcome::Stay }
            Cap::Language => {
                self.letters = if self.letters == Layer::Latin { Layer::Cyrillic } else { Layer::Latin };
                self.layer = self.letters;
                Outcome::Stay
            }
            Cap::Hide => { self.press = None; Outcome::Hide }
        }
    }

    /// A key's label as it is now, in `room` cells: a letter in the shift's case, the language a key switches to.
    /// Shift, Backspace, Enter and Hide add their names where they fit, so that only the arrows are single arrows.
    pub fn label(&self, cap: Cap, room: usize) -> Vec<char> {
        let upper = self.shift != Shift::Off;
        let named = |long: &str, short: &str| -> Vec<char> { (if long.chars().count() <= room { long } else { short }).chars().collect() };
        match cap {
            Cap::Esc => "Esc".chars().collect(),
            Cap::Tab => "Tab".chars().collect(),
            Cap::Char(c) if upper && c.is_alphabetic() => c.to_uppercase().collect(),
            Cap::Char(c) => alloc::vec![c],
            Cap::Shift if self.shift == Shift::Lock => named("⇑ Caps", "⇑⇑"),
            Cap::Shift => named("⇑ Shift", "⇑"),
            Cap::Backspace => named("⇐ Bksp", "⇐"),
            Cap::Enter => named("↵ Enter", "↵"),
            Cap::Left => alloc::vec!['←'],
            Cap::Up => alloc::vec!['↑'],
            Cap::Down => alloc::vec!['↓'],
            Cap::Right => alloc::vec!['→'],
            Cap::Space => (if self.letters == Layer::Cyrillic { "Русский" } else { "English" }).chars().collect(),
            Cap::Letters => (if self.letters == Layer::Cyrillic { "АБВ" } else { "ABC" }).chars().collect(),
            Cap::Digits => "123".chars().collect(),
            Cap::Signs => "#+=".chars().collect(),
            Cap::Language => (if self.letters == Layer::Cyrillic { "EN" } else { "RU" }).chars().collect(),
            Cap::Hide => named("▼ Hide", "▼"),
        }
    }

    /// Draws the keys over `panel`: the key pressed lit, Shift lit while it holds.
    pub fn draw(&self, grid: &mut Grid, panel: Rect) {
        let ground = Style::new(0xE8EEF4, 0x101820);
        let key = Style::new(0xFFFFFF, 0x34485C);
        let special = Style::new(0xE8EEF4, 0x24323F);
        let lit = Style::new(0x000000, 0xE0C040);
        let dim = Style::new(0x8FA3B6, 0x34485C);
        grid.fill(panel, ' ', ground);
        let pressed = self.pressed();
        for (index, slot) in self.slots(panel).iter().enumerate() {
            let on = pressed == Some(index) || (slot.cap == Cap::Shift && self.shift != Shift::Off);
            let style = if on { lit } else if matches!(slot.cap, Cap::Char(_) | Cap::Space) { key } else { special };
            let f = slot.face;
            grid.fill(f, ' ', style);
            let label = self.label(slot.cap, f.w);
            let (y, room) = (f.y + f.h.saturating_sub(1) / 2, f.w);
            let shown = label.len().min(room);
            let x = f.x + (room - shown) / 2;
            let text: alloc::string::String = label.iter().take(shown).collect();
            grid.text_max(x, y, &text, room, if slot.cap == Cap::Space && !on { dim } else { style });
            // A letter with another form shows it small in the corner, where the key is tall enough for it.
            if let (Cap::Char(c), true) = (slot.cap, f.h >= 3 && f.w >= 3) {
                if let Some(o) = other(c) { grid.put(f.right() - 1, f.y, if self.shift != Shift::Off { o.to_uppercase().next().unwrap_or(o) } else { o }, if on { lit } else { dim }); }
            }
        }
    }
}
