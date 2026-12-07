//! Which key a remote's code is: the codes a protocol's own command set fixes (RC-5's TV commands, the MCE remotes'
//! RC-6 codes), then the owner's lines in data/input/ir.conf, which come first; no table of a particular remote. A held
//! key repeats as a keyboard's does. Keys go on as PS/2 set 1 scan codes for the shared decoder (mind::keys); volume up,
//! volume down and mute, which it has no scan code for, as event words of ABI 44's key codes (100004-KRN-0322). No
//! `mind` here: tests/sunxi_ir_host.rs.
#![allow(dead_code)]
use crate::abi::{input_event, KEY_MUTE, KEY_VOLUME_DOWN, KEY_VOLUME_UP};
use crate::decode::{Code, Decoded, Protocol};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Up, Down, Left, Right, Enter, Esc, Backspace, Tab, Home, End, PageUp, PageDown, Insert, Delete, Space, Digit(u8), F(u8), VolumeUp, VolumeDown, Mute }

const NAMED: [(&str, Key); 23] = [
    ("up", Key::Up), ("down", Key::Down), ("left", Key::Left), ("right", Key::Right), ("enter", Key::Enter), ("ok", Key::Enter),
    ("esc", Key::Esc), ("back", Key::Esc), ("backspace", Key::Backspace), ("tab", Key::Tab), ("home", Key::Home), ("end", Key::End),
    ("pageup", Key::PageUp), ("pagedown", Key::PageDown), ("insert", Key::Insert), ("delete", Key::Delete), ("space", Key::Space),
    ("volumeup", Key::VolumeUp), ("volumedown", Key::VolumeDown), ("mute", Key::Mute), ("escape", Key::Esc), ("return", Key::Enter), ("select", Key::Enter),
];

impl Key {
    /// A key by its name in data/input/ir.conf: those of NAMED, a digit 0-9, f1-f12.
    pub fn by_name(name: &str) -> Option<Key> {
        if let Some(&(_, key)) = NAMED.iter().find(|(n, _)| *n == name) { return Some(key); }
        if let [digit @ b'0'..=b'9'] = name.as_bytes() { return Some(Key::Digit(digit - b'0')); }
        let n: u8 = name.strip_prefix('f')?.parse().ok()?;
        (1..=12).contains(&n).then_some(Key::F(n))
    }

    /// Its PS/2 set 1 make code, with the E0 prefix or not; None for a key the shared decoder has none for (`code`).
    pub fn scancode(self) -> Option<(bool, u8)> {
        Some(match self {
            Key::Esc => (false, 0x01), Key::Digit(0) => (false, 0x0B), Key::Digit(d @ 1..=9) => (false, 0x01 + d),
            Key::Backspace => (false, 0x0E), Key::Tab => (false, 0x0F), Key::Enter => (false, 0x1C), Key::Space => (false, 0x39),
            Key::F(n @ 1..=10) => (false, 0x3A + n), Key::F(11) => (false, 0x57), Key::F(12) => (false, 0x58),
            Key::Up => (true, 0x48), Key::Down => (true, 0x50), Key::Left => (true, 0x4B), Key::Right => (true, 0x4D),
            Key::Home => (true, 0x47), Key::End => (true, 0x4F), Key::PageUp => (true, 0x49), Key::PageDown => (true, 0x51),
            Key::Insert => (true, 0x52), Key::Delete => (true, 0x53),
            Key::Digit(_) | Key::F(_) | Key::VolumeUp | Key::VolumeDown | Key::Mute => return None,
        })
    }

    /// Its key code in the event word, for the keys the shared decoder has no scan code for: volume and mute.
    pub fn code(self) -> Option<u16> {
        match self { Key::VolumeUp => Some(KEY_VOLUME_UP), Key::VolumeDown => Some(KEY_VOLUME_DOWN), Key::Mute => Some(KEY_MUTE), _ => None }
    }
}

/// The event word of a press of key code `code` with modifiers `mods`: no legacy byte, as no scan code made it.
pub fn press(code: u16, mods: u8) -> usize { input_event(0, code, mods, true, 0) }

// RC-5's commands for system 0 (TV 1), from Philips' command tables: digits 0-9, mute 13, volume 16 and 17, the cursor
// 80, 81, 85, 86 and its acknowledge 87. Scancode: address << 8 | the 7-bit command.
// The MCE remotes' RC-6 6A codes (customer 0x800F, Microsoft's eHome remote): digits 0x00-0x09, Enter 0x0B, mute 0x0E,
// volume 0x10 and 0x11, the arrows 0x1E-0x21, OK 0x22, Back 0x23; the values checked against Linux's rc-rc6-mce keymap.
const BUILT_IN: [(Protocol, u32, Key); 18] = [
    (Protocol::Rc5, 0x0D, Key::Mute), (Protocol::Rc5, 0x10, Key::VolumeUp), (Protocol::Rc5, 0x11, Key::VolumeDown), (Protocol::Rc5, 0x50, Key::Up),
    (Protocol::Rc5, 0x51, Key::Down), (Protocol::Rc5, 0x55, Key::Left), (Protocol::Rc5, 0x56, Key::Right), (Protocol::Rc5, 0x57, Key::Enter),
    (Protocol::Rc6Mce, 0x800F_040B, Key::Enter), (Protocol::Rc6Mce, 0x800F_040E, Key::Mute), (Protocol::Rc6Mce, 0x800F_0410, Key::VolumeUp),
    (Protocol::Rc6Mce, 0x800F_0411, Key::VolumeDown), (Protocol::Rc6Mce, 0x800F_041E, Key::Up), (Protocol::Rc6Mce, 0x800F_041F, Key::Down),
    (Protocol::Rc6Mce, 0x800F_0420, Key::Left), (Protocol::Rc6Mce, 0x800F_0421, Key::Right), (Protocol::Rc6Mce, 0x800F_0422, Key::Enter),
    (Protocol::Rc6Mce, 0x800F_0423, Key::Esc),
];
const MCE_DIGITS: u32 = 0x800F_0400;

/// The file's name in the scope of data/input/ init lends, and the bytes of it read.
pub const FILE: &str = "ir.conf";
pub const FILE_MAX: usize = 4096;
pub const ENTRIES: usize = 96;

/// The owner's keys from data/input/ir.conf: lines `<protocol> <scancode> <key>`, `#` a comment.
pub struct Keymap { entries: [(Protocol, u32, Key); ENTRIES], count: usize }

/// What reading the file found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Read { pub keys: usize, pub bad: usize, pub first_bad: usize, pub over: usize }

impl Default for Keymap { fn default() -> Self { Self::new() } }

impl Keymap {
    pub const fn new() -> Self { Keymap { entries: [(Protocol::Nec, 0, Key::Esc); ENTRIES], count: 0 } }

    /// The file's lines in place of the last ones: how many were keys, not read (the first by its number) or past ENTRIES.
    pub fn read(&mut self, text: &[u8]) -> Read {
        self.count = 0;
        let mut read = Read::default();
        for (number, line) in text.split(|&b| b == b'\n').enumerate() {
            let line = core::str::from_utf8(line).unwrap_or("\u{0}");
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() { continue; }
            let mut words = line.split_whitespace();
            let entry = (|| {
                let protocol = Protocol::by_name(words.next()?)?;
                let scancode = number_of(words.next()?)?;
                let key = Key::by_name(words.next()?)?;
                (words.next().is_none() && protocol.holds(scancode)).then_some((protocol, scancode, key))
            })();
            match entry {
                Some(entry) if self.count < ENTRIES => { self.entries[self.count] = entry; self.count += 1; read.keys += 1; }
                Some(_) => read.over += 1,
                None => { if read.bad == 0 { read.first_bad = number + 1; } read.bad += 1; }
            }
        }
        read
    }

    /// The key of a code: the file's line for it, else the protocol's own command set's.
    pub fn key(&self, code: Code) -> Option<Key> {
        let file = self.entries[..self.count].iter().rev().find(|e| e.0 == code.protocol && e.1 == code.scancode).map(|e| e.2);
        file.or_else(|| built_in(code.protocol, code.scancode))
    }

    /// What a decoded frame at `now` sends: None for a held key not due to repeat, or a repeat code with nothing held.
    pub fn out(&self, presses: &mut Presses, decoded: Decoded, now: u64) -> Option<Out> {
        let (code, act) = match decoded {
            Decoded::Code(code) => (code, presses.code(code, now)),
            Decoded::Repeat => presses.repeat(now)?,
        };
        if act == Act::Held { return None; }
        let Some(key) = self.key(code) else { return Some(Out::Unmapped(code)) };
        key.code().map(Out::Code).or_else(|| key.scancode().map(|(extended, make)| Out::Scan { extended, make }))
    }
}

/// What a frame comes to for the input path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// A key's PS/2 set 1 make code, after E0 or not, for the shared decoder.
    Scan { extended: bool, make: u8 },
    /// A key code the shared decoder has no scan code for (volume, mute), sent as a press of its own.
    Code(u16),
    /// A code no key is mapped to.
    Unmapped(Code),
}

/// The key a protocol's own command set gives a scancode.
pub fn built_in(protocol: Protocol, scancode: u32) -> Option<Key> {
    match protocol {
        Protocol::Rc5 if scancode <= 9 => Some(Key::Digit(scancode as u8)),
        Protocol::Rc6Mce if (MCE_DIGITS..=MCE_DIGITS + 9).contains(&scancode) => Some(Key::Digit((scancode - MCE_DIGITS) as u8)),
        _ => BUILT_IN.iter().find(|e| e.0 == protocol && e.1 == scancode).map(|e| e.2),
    }
}

// A scancode: hexadecimal after 0x, else decimal.
fn number_of(word: &str) -> Option<u32> {
    match word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) { Some(hex) => u32::from_str_radix(hex, 16).ok(), None => word.parse().ok() }
}

/// A held key repeats after this long, as a USB keyboard's (mind::hid), then once each frame the remote sends.
pub const REPEAT_DELAY_MS: u64 = 500;
/// The same code again within this long is the key still held: a remote repeats each 108 ms (NEC) to 114 ms (RC-5).
pub const HELD_MS: u64 = 200;

/// What a code is to the key it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// A new press.
    Press,
    /// The held key, due to repeat.
    Repeat,
    /// The held key, not due yet.
    Held,
}

/// Which codes are presses and which a held key's repeats.
#[derive(Default)]
pub struct Presses { held: Option<(Code, u64, u64)> }

impl Presses {
    pub const fn new() -> Self { Presses { held: None } }

    /// A frame's code at `now`. A code of a protocol with a toggle is a new press when its toggle flipped; without one,
    /// when more than HELD_MS passed since the last.
    pub fn code(&mut self, code: Code, now: u64) -> Act {
        if let Some((held, since, last)) = &mut self.held {
            let same = held.protocol == code.protocol && held.scancode == code.scancode && held.toggle == code.toggle;
            if same && now.saturating_sub(*last) <= HELD_MS {
                *last = now;
                return if now.saturating_sub(*since) >= REPEAT_DELAY_MS { Act::Repeat } else { Act::Held };
            }
        }
        self.held = Some((code, now, now));
        Act::Press
    }

    /// NEC's repeat code at `now`: the held key and whether it is due to repeat; None when no NEC key is held.
    pub fn repeat(&mut self, now: u64) -> Option<(Code, Act)> {
        let (held, since, last) = self.held.as_mut()?;
        if !matches!(held.protocol, Protocol::Nec | Protocol::NecX | Protocol::Nec32) || now.saturating_sub(*last) > HELD_MS { self.held = None; return None; }
        *last = now;
        Some((*held, if now.saturating_sub(*since) >= REPEAT_DELAY_MS { Act::Repeat } else { Act::Held }))
    }
}

/// Codes already said to have no key, each said once.
pub struct Said { codes: [(Protocol, u32); 64], count: usize, pub full: bool }

impl Default for Said { fn default() -> Self { Self::new() } }

impl Said {
    pub const fn new() -> Self { Said { codes: [(Protocol::Nec, 0); 64], count: 0, full: false } }
    /// Whether this code is to be said now: the first time it is seen, while there is room to remember it.
    pub fn first(&mut self, protocol: Protocol, scancode: u32) -> bool {
        if self.codes[..self.count].contains(&(protocol, scancode)) { return false; }
        if self.count == self.codes.len() { self.full = true; return false; }
        self.codes[self.count] = (protocol, scancode);
        self.count += 1;
        true
    }
    /// Forgotten, so codes the file left unmapped are said again.
    pub fn clear(&mut self) { self.count = 0; self.full = false; }
}
