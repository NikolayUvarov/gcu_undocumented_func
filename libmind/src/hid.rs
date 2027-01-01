//! USB HID reports (issue 164): a boot-protocol keyboard's reports become PS/2 set 1 scan codes for the shared decoder
//! (mind::keys), as virtio_input does for VirtIO keyboards, and the decoder's locks its lights' output report
//! (000-DRV-0070); a mouse's or tablet's reports, laid out by its report descriptor, become pointer events (relative,
//! or absolute as a share of the screen); a trackpad's fingers, the MacBook's (211-DRV-0018) or a Magic Trackpad's
//! over Bluetooth (700-BLT-0013), become gestures, by the user's settings in data/input/trackpad.conf (700-BLT-0014).
//! No system calls: tests/hid_host.rs, tests/lock_lights_host.rs, tests/magic_trackpad_host.rs,
//! tests/trackpad_settings_host.rs, tests/trackpad_conf_fuzz_host.rs.
use crate::abi::{pointer_absolute, pointer_event, pointer_scroll, POINTER_LEFT, POINTER_RIGHT, POINTER_SCALE};
use crate::keys::Locks;

/// PS/2 set 1 code of a keyboard-page usage (press; a release adds 0x80): (E0 prefix, code). None for keys without one.
pub fn scancode(usage: u8) -> Option<(bool, u8)> {
    const LETTERS: [u8; 26] = [0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C];
    const KEYPAD: [u8; 10] = [0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49, 0x52]; // 1-9, 0
    Some(match usage {
        0x04..=0x1D => (false, LETTERS[(usage - 0x04) as usize]),
        0x1E..=0x27 => (false, usage - 0x1E + 0x02), // 1-9, 0
        0x28 => (false, 0x1C), 0x29 => (false, 0x01), 0x2A => (false, 0x0E), 0x2B => (false, 0x0F), 0x2C => (false, 0x39),
        0x2D => (false, 0x0C), 0x2E => (false, 0x0D), 0x2F => (false, 0x1A), 0x30 => (false, 0x1B), 0x31 | 0x32 => (false, 0x2B),
        0x33 => (false, 0x27), 0x34 => (false, 0x28), 0x35 => (false, 0x29), 0x36 => (false, 0x33), 0x37 => (false, 0x34),
        0x38 => (false, 0x35), 0x39 => (false, 0x3A),
        0x3A..=0x43 => (false, usage - 0x3A + 0x3B), // F1-F10
        0x44 => (false, 0x57), 0x45 => (false, 0x58), // F11, F12
        0x46 => (true, 0x37), 0x47 => (false, 0x46), // Print Screen, Scroll Lock
        0x49 => (true, 0x52), 0x4A => (true, 0x47), 0x4B => (true, 0x49), 0x4C => (true, 0x53), 0x4D => (true, 0x4F), 0x4E => (true, 0x51),
        0x4F => (true, 0x4D), 0x50 => (true, 0x4B), 0x51 => (true, 0x50), 0x52 => (true, 0x48), // arrows
        0x53 => (false, 0x45), 0x54 => (true, 0x35), 0x55 => (false, 0x37), 0x56 => (false, 0x4A), 0x57 => (false, 0x4E), 0x58 => (true, 0x1C),
        0x59..=0x62 => (false, KEYPAD[(usage - 0x59) as usize]),
        0x63 => (false, 0x53), 0x64 => (false, 0x56), 0x65 => (true, 0x5D), // KP ., the non-US backslash, Menu
        _ => return None,
    })
}

// The modifier byte of a boot report, bit by bit: left Ctrl, Shift, Alt, GUI, then the right ones.
const MODIFIERS: [(bool, u8); 8] = [(false, 0x1D), (false, 0x2A), (false, 0x38), (true, 0x5B), (true, 0x1D), (false, 0x36), (true, 0x38), (true, 0x5C)];

/// Key repeat, which a USB keyboard leaves to the host: after `REPEAT_DELAY_MS`, every `REPEAT_MS`.
pub const REPEAT_DELAY_MS: u64 = 500;
pub const REPEAT_MS: u64 = 33;
// Caps, Scroll and Num Lock: a press toggles its lock once, so they do not repeat (held, one toggled 30 times a second).
const LOCK_KEYS: [u8; 3] = [0x39, 0x47, 0x53];

/// The boot protocol's output report (HID 1.11, appendix B.1): one byte, a light a bit in the LED page's order (Num
/// Lock 1, Caps Lock 2, Scroll Lock 3; Compose and Kana stay off).
pub fn lights(locks: Locks) -> u8 { locks.num as u8 | (locks.caps as u8) << 1 | (locks.scroll as u8) << 2 }
/// SET_REPORT of it to the keyboard's interface: a class request, report type 2 (output), report ID 0.
pub const LIGHTS_REQUEST: (u8, u8, u16) = (0x21, 0x09, 0x0200);

/// A boot-protocol keyboard (8-byte reports: modifiers, reserved, six key usages) between reports; `lit`: the output
/// report it was last sent.
#[derive(Default)]
pub struct Keyboard { modifiers: u8, keys: [u8; 6], held: Option<u8>, since: u64, lit: Option<u8> }

impl Keyboard {
    pub fn new() -> Self { Self::default() }

    /// One report at `now` (ms); `out` gets the scan code bytes of what changed: releases first, then presses.
    pub fn feed(&mut self, report: &[u8], now: u64, out: &mut impl FnMut(u8)) {
        if report.len() < 8 { return; }
        let keys: [u8; 6] = report[2..8].try_into().unwrap();
        if keys.iter().all(|&k| k == 1) { return; } // rollover error: the state is unknown, keep the last one
        let modifiers = report[0];
        for (bit, &(extended, code)) in MODIFIERS.iter().enumerate() {
            let (was, is) = (self.modifiers >> bit & 1 != 0, modifiers >> bit & 1 != 0);
            if was != is { emit(extended, if is { code } else { code | 0x80 }, out); }
        }
        for &key in self.keys.iter().filter(|&&k| k > 3 && !keys.contains(&k)) {
            if let Some((extended, code)) = scancode(key) { emit(extended, code | 0x80, out); }
            if self.held == Some(key) { self.held = None; }
        }
        for &key in keys.iter().filter(|&&k| k > 3 && !self.keys.contains(&k)) {
            if let Some((extended, code)) = scancode(key) { emit(extended, code, out); self.held = (!LOCK_KEYS.contains(&key)).then_some(key); self.since = now; }
        }
        (self.modifiers, self.keys) = (modifiers, keys);
    }

    /// The make code of the last pressed key again when it is due to repeat at `now` (ms).
    pub fn repeat(&mut self, now: u64, out: &mut impl FnMut(u8)) {
        let Some(key) = self.held else { return };
        if now < self.since + REPEAT_DELAY_MS { return; }
        self.since = now - REPEAT_DELAY_MS + REPEAT_MS;
        if let Some((extended, code)) = scancode(key) { emit(extended, code, out); }
    }

    /// Releases of everything held (the keyboard went away).
    pub fn release_all(&mut self, out: &mut impl FnMut(u8)) { self.feed(&[0; 8], 0, out); self.held = None; }

    /// The output report that makes its lights show `locks`, taken as sent; None when it was sent them already (a
    /// keyboard just set up gets them at once).
    pub fn show(&mut self, locks: Locks) -> Option<u8> {
        let report = lights(locks);
        (self.lit != Some(report)).then(|| { self.lit = Some(report); report })
    }
}

fn emit(extended: bool, code: u8, out: &mut impl FnMut(u8)) { if extended { out(0xE0); } out(code); }

/// Where one value is in a report: bit offset (after the report ID), size in bits, signed, its logical range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Field { pub offset: u16, pub size: u8, pub signed: bool, pub min: i32, pub max: i32 }

impl Field {
    fn read(self, report: &[u8]) -> Option<i32> {
        if self.size == 0 || self.size > 32 { return None; }
        let mut value: u64 = 0;
        for bit in 0..self.size as usize {
            let at = self.offset as usize + bit;
            if *report.get(at / 8)? >> (at % 8) & 1 != 0 { value |= 1 << bit; }
        }
        Some(if self.signed && value >> (self.size - 1) & 1 != 0 { (value as i64 - (1i64 << self.size)) as i32 } else { value as i32 })
    }
}

/// A pointing device's report layout: up to three buttons, X and Y (relative or absolute), the wheel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pointer { pub id: u8, pub buttons: [Option<Field>; 3], pub x: Field, pub y: Field, pub wheel: Option<Field>, pub absolute: bool }

impl Pointer {
    /// The boot protocol's mouse report: three buttons, then X, Y and the wheel as signed bytes.
    pub fn boot() -> Self {
        let byte = |at: u16| Field { offset: at, size: 8, signed: true, min: -127, max: 127 };
        let button = |bit: u16| Some(Field { offset: bit, size: 1, signed: false, min: 0, max: 1 });
        Self { id: 0, buttons: [button(0), button(1), button(2)], x: byte(8), y: byte(16), wheel: Some(byte(24)), absolute: false }
    }

    /// The layout of the first report with X and Y in a report descriptor; None if it has none. An item cut short ends
    /// the descriptor.
    pub fn parse(descriptor: &[u8]) -> Option<Self> {
        let (mut page, mut min, mut max, mut size, mut count, mut id) = (0u32, 0i32, 0i32, 0u32, 0u32, 0u8);
        // Local usages, with those given with their page (4 bytes) marked; the range's page given or not.
        let (mut usages, mut extended) = ([0u32; 16], 0u16);
        let (mut used, mut range, mut range_extended) = (0usize, None::<(u32, u32)>, false);
        let mut offsets = [0u32; 256]; // per report ID
        let mut found: [Option<Pointer>; 8] = [None; 8]; // by report ID, in order of appearance
        let mut at = 0;
        while at < descriptor.len() {
            let prefix = descriptor[at];
            if prefix == 0xFE { at += 3 + *descriptor.get(at + 1)? as usize; continue; } // a long item
            let length = [0, 1, 2, 4][(prefix & 3) as usize];
            let Some(bytes) = descriptor.get(at + 1..at + 1 + length) else { break };
            let data = bytes.iter().rev().fold(0u32, |v, &b| v << 8 | b as u32);
            let signed = match length { 1 => data as u8 as i8 as i32, 2 => data as u16 as i16 as i32, _ => data as i32 };
            at += 1 + length;
            match (prefix >> 2) & 3 {
                1 => match prefix >> 4 { // global
                    0 => page = data, 1 => min = signed, 2 => max = if min < 0 { signed } else { data as i32 },
                    7 => size = data, 8 => id = data as u8, 9 => count = data, _ => {}
                },
                2 => match prefix >> 4 { // local
                    0 => { if used < usages.len() { usages[used] = if length == 4 { data } else { page << 16 | data }; extended |= ((length == 4) as u16) << used; used += 1; } }
                    1 => { range = Some((if length == 4 { data } else { page << 16 | data }, range.map_or(0, |r| r.1))); range_extended = length == 4; }
                    2 => range = Some((range.map_or(0, |r| r.0), if length == 4 { data } else { page << 16 | data })),
                    _ => {}
                },
                0 => {
                    // A Usage Page after the usages it is for (some mice give X and Y, then the page): the usages given
                    // without a page take the current one, back to the first already on it, as Linux's hid-core does.
                    let mut walked = true;
                    for n in (0..used).rev().filter(|n| extended >> n & 1 == 0) {
                        if usages[n] >> 16 == page { walked = false; break; }
                        usages[n] = page << 16 | usages[n] & 0xFFFF;
                    }
                    if let Some((low, high)) = range.filter(|r| walked && !range_extended && r.0 >> 16 != page) { range = Some((page << 16 | low & 0xFFFF, page << 16 | high & 0xFFFF)); }
                    if prefix >> 4 == 8 { // Input
                        let offset = &mut offsets[id as usize];
                        let constant = data & 1 != 0; let variable = data & 2 != 0; let relative = data & 4 != 0;
                        for n in 0..count {
                            let usage = if constant || !variable { 0 } else if used > 0 { usages[(n as usize).min(used - 1)] } else { range.map_or(0, |(low, high)| (low + n).min(high)) };
                            let field = Field { offset: *offset as u16, size: size as u8, signed: min < 0, min, max };
                            if let Some(at) = found.iter().position(|p| p.is_none_or(|p| p.id == id)) {
                                let pointer = found[at].get_or_insert(Pointer { id, ..Default::default() });
                                match usage {
                                    0x0001_0030 => { pointer.x = field; pointer.absolute = !relative; }
                                    0x0001_0031 => pointer.y = field,
                                    0x0001_0038 => pointer.wheel = Some(field),
                                    0x0009_0001..=0x0009_0003 => pointer.buttons[(usage & 0xFF) as usize - 1] = Some(field),
                                    _ => {}
                                }
                            }
                            *offset += size;
                        }
                    }
                    used = 0; extended = 0; range = None; // local items end at every main item
                }
                _ => {}
            }
        }
        found.into_iter().flatten().find(|p| p.x.size > 0 && p.y.size > 0)
    }

    /// Pointer events of one report; nothing for a report with another ID.
    pub fn events(&self, report: &[u8], out: &mut impl FnMut(usize)) {
        let report = if self.id != 0 { match report.split_first() { Some((&id, rest)) if id == self.id => rest, _ => return } } else { report };
        let mut buttons = 0u8;
        for (bit, field) in self.buttons.iter().enumerate() { if field.and_then(|f| f.read(report)).is_some_and(|v| v != 0) { buttons |= 1 << bit; } }
        let (Some(x), Some(y)) = (self.x.read(report), self.y.read(report)) else { return };
        // HID counts the wheel away from the user as positive; pointer events the other way.
        let wheel = -self.wheel.and_then(|f| f.read(report)).unwrap_or(0);
        if self.absolute {
            let scale = |f: Field, v: i32| { let span = (f.max as i64 - f.min as i64).max(1); ((v as i64 - f.min as i64).clamp(0, span) * (POINTER_SCALE as i64 - 1) / span) as usize };
            out(pointer_absolute(buttons, scale(self.x, x), scale(self.y, y), wheel.clamp(-8, 7)));
            return;
        }
        let (mut dx, mut dy, mut wheel) = (x, y, wheel);
        loop {
            let (sx, sy, sw) = (dx.clamp(-256, 255), dy.clamp(-256, 255), wheel.clamp(-8, 7));
            out(pointer_event(buttons, sx, sy, sw));
            (dx, dy, wheel) = (dx - sx, dy - sy, wheel - sw);
            if dx == 0 && dy == 0 && wheel == 0 { break; }
        }
    }
}

/// The most contacts a touch screen's layout keeps (ten fingers).
pub const CONTACTS: usize = 10;

/// One contact as a touch screen's report gives it (HID Usage Tables, Digitizers page 0x0D): whether its tip touches,
/// its identifier, and where it is in the layout's logical range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contact { pub tip: bool, pub id: u32, pub x: i32, pub y: i32 }

/// Where one contact's values are in a report: tip switch (0x0D:0x42), contact identifier (0x0D:0x51), X and Y.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContactFields { pub tip: Option<Field>, pub id: Option<Field>, pub x: Field, pub y: Field }

/// An axis's physical extent as the descriptor states it: physical minimum and maximum, unit exponent (signed nibble)
/// and unit; all zero when it states none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent { pub min: i32, pub max: i32, pub exponent: i8, pub unit: u32 }

/// A feature report's field: the report's ID, the field, and the report's length in bytes after its ID.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Feature { pub id: u8, pub field: Field, pub bytes: u16 }

/// A touch screen's input report: the first Touch Screen application collection (0x0D:0x04) of a report descriptor,
/// each Finger logical collection (0x0D:0x22) in it a contact, the contact count (0x0D:0x54) beside them; and the Device
/// Mode feature (0x0D:0x52), where a host asks for multi-touch reports (2) rather than a mouse's. Push and Pop are not
/// followed. Only the usages' facts are taken from the HID Usage Tables 1.4 and Microsoft's touch screen descriptor guide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touch {
    pub id: u8,
    pub contacts: [ContactFields; CONTACTS],
    pub count: usize,
    pub contact_count: Option<Field>,
    pub x_extent: Extent,
    pub y_extent: Extent,
    pub mode: Option<Feature>,
}

const PAGE_DIGITIZER: u32 = 0x000D_0000;
const TOUCH_SCREEN: u32 = PAGE_DIGITIZER | 0x04;
const FINGER: u32 = PAGE_DIGITIZER | 0x22;
const TIP_SWITCH: u32 = PAGE_DIGITIZER | 0x42;
const CONTACT_ID: u32 = PAGE_DIGITIZER | 0x51;
const CONTACT_COUNT: u32 = PAGE_DIGITIZER | 0x54;
const DEVICE_MODE: u32 = PAGE_DIGITIZER | 0x52;
const DESKTOP_X: u32 = 0x0001_0030;
const DESKTOP_Y: u32 = 0x0001_0031;
const NESTING: usize = 8;

impl Touch {
    /// The touch screen in a report descriptor; None if it has no Touch Screen collection with a contact's X and Y.
    /// An item cut short ends the descriptor.
    pub fn parse(descriptor: &[u8]) -> Option<Self> {
        let (mut page, mut min, mut max, mut size, mut count, mut id) = (0u32, 0i32, 0i32, 0u32, 0u32, 0u8);
        let (mut physical_min, mut physical_max, mut exponent, mut unit) = (0i32, 0i32, 0i8, 0u32);
        let (mut usages, mut used, mut range) = ([0u32; 16], 0usize, None::<(u32, u32)>);
        let (mut inputs, mut features) = ([0u32; 256], [0u32; 256]); // bit offsets per report ID
        let (mut stack, mut depth) = ([0u32; NESTING], 0usize);
        let mut touch = Touch::default();
        let (mut found, mut finger, mut mode, mut touch_id) = (false, None::<usize>, None::<(u8, Field)>, None::<u8>);
        let mut at = 0;
        while at < descriptor.len() {
            let prefix = descriptor[at];
            if prefix == 0xFE { at += 3 + *descriptor.get(at + 1)? as usize; continue; } // a long item
            let length = [0, 1, 2, 4][(prefix & 3) as usize];
            let Some(bytes) = descriptor.get(at + 1..at + 1 + length) else { break };
            let data = bytes.iter().rev().fold(0u32, |v, &b| v << 8 | b as u32);
            let signed = match length { 1 => data as u8 as i8 as i32, 2 => data as u16 as i16 as i32, _ => data as i32 };
            at += 1 + length;
            let full = |usage: u32| if length == 4 { usage } else { page << 16 | usage };
            match (prefix >> 2) & 3 {
                1 => match prefix >> 4 { // global
                    0 => page = data, 1 => min = signed, 2 => max = if min < 0 { signed } else { data as i32 },
                    3 => physical_min = signed, 4 => physical_max = if physical_min < 0 { signed } else { data as i32 },
                    5 => exponent = ((data as u8) << 4) as i8 >> 4, 6 => unit = data,
                    7 => size = data, 8 => id = data as u8, 9 => count = data, _ => {}
                },
                2 => match prefix >> 4 { // local
                    0 => if used < usages.len() { usages[used] = full(data); used += 1; },
                    1 => range = Some((full(data), range.map_or(0, |r| r.1))),
                    2 => range = Some((range.map_or(0, |r| r.0), full(data))),
                    _ => {}
                },
                0 => {
                    let in_touch = stack[..depth.min(NESTING)].contains(&TOUCH_SCREEN);
                    match prefix >> 4 {
                        0xA => { // Collection
                            let usage = if used > 0 { usages[0] } else { 0 };
                            if depth < NESTING { stack[depth] = usage; }
                            depth += 1;
                            if usage == FINGER && !found && in_touch && touch.count < CONTACTS { touch.contacts[touch.count] = ContactFields::default(); finger = Some(touch.count); }
                        }
                        0xC => { // End Collection
                            depth = depth.saturating_sub(1);
                            if depth < NESTING && stack[depth] == FINGER {
                                if let Some(n) = finger.take() { if touch.contacts[n].x.size > 0 && touch.contacts[n].y.size > 0 { touch.count = n + 1; } }
                            }
                            if depth < NESTING && stack[depth] == TOUCH_SCREEN && touch.count > 0 { found = true; }
                        }
                        0x8 | 0xB => { // Input, Feature
                            let input = prefix >> 4 == 0x8;
                            let constant = data & 1 != 0; let variable = data & 2 != 0;
                            let offsets = if input { &mut inputs } else { &mut features };
                            for n in 0..count {
                                let usage = if constant || !variable { 0 } else if used > 0 { usages[(n as usize).min(used - 1)] } else { range.map_or(0, |(low, high)| (low + n).min(high)) };
                                let field = Field { offset: offsets[id as usize] as u16, size: size as u8, signed: min < 0, min, max };
                                offsets[id as usize] += size;
                                if !input { if usage == DEVICE_MODE && mode.is_none() { mode = Some((id, field)); } continue; }
                                if found || !in_touch || *touch_id.get_or_insert(id) != id { continue; }
                                touch.id = id;
                                let extent = Extent { min: physical_min, max: physical_max, exponent, unit };
                                match (finger, usage) {
                                    (Some(f), TIP_SWITCH) => touch.contacts[f].tip = Some(field),
                                    (Some(f), CONTACT_ID) => touch.contacts[f].id = Some(field),
                                    (Some(f), DESKTOP_X) => { touch.contacts[f].x = field; if f == 0 { touch.x_extent = extent; } }
                                    (Some(f), DESKTOP_Y) => { touch.contacts[f].y = field; if f == 0 { touch.y_extent = extent; } }
                                    (None, CONTACT_COUNT) => touch.contact_count = Some(field),
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                    used = 0; range = None; // local items end at every main item
                }
                _ => {}
            }
        }
        if touch.count == 0 { return None; }
        touch.mode = mode.map(|(id, field)| Feature { id, field, bytes: features[id as usize].div_ceil(8) as u16 });
        Some(touch)
    }

    /// The contacts of one report (its ID first when the layout has one) into `out`, and the report's contact count
    /// (None without the field); None for a report with another ID. A contact whose X or Y is cut off is not given.
    pub fn contacts(&self, report: &[u8], out: &mut [Contact; CONTACTS]) -> Option<(usize, Option<u32>)> {
        let report = if self.id != 0 { match report.split_first() { Some((&id, rest)) if id == self.id => rest, _ => return None } } else { report };
        let mut n = 0;
        for fields in &self.contacts[..self.count] {
            let (Some(x), Some(y)) = (fields.x.read(report), fields.y.read(report)) else { continue };
            let tip = fields.tip.and_then(|f| f.read(report)).is_some_and(|v| v != 0);
            let id = fields.id.and_then(|f| f.read(report)).map_or(n as u32, |v| v as u32);
            out[n] = Contact { tip, id, x, y };
            n += 1;
        }
        Some((n, self.contact_count.and_then(|f| f.read(report)).map(|v| v as u32)))
    }

    /// The Device Mode feature report with the mode set to `value` and every other bit zero: its ID and its bytes in `out`.
    pub fn mode_report(&self, value: u32, out: &mut [u8]) -> Option<(u8, usize)> {
        let mode = self.mode?;
        let bytes = mode.bytes as usize;
        if bytes > out.len() || mode.field.size == 0 || mode.field.size > 32 { return None; }
        out[..bytes].fill(0);
        for bit in 0..mode.field.size as usize {
            let at = mode.field.offset as usize + bit;
            if value >> bit & 1 != 0 { *out.get_mut(at / 8)? |= 1 << (at % 8); }
        }
        Some((mode.id, bytes))
    }
}

/// How a touch screen's axes lie on the screen: X and Y swapped first, then each of the screen's axes mirrored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orientation { pub swap: bool, pub flip_x: bool, pub flip_y: bool }

/// A touch screen as the pointer (100006-DRV-0159): the first contact down moves it as a tablet's absolute pointer
/// does, with the left button held, and lets go where its tip left the screen. A contact a report does not carry (a
/// hybrid report's other part) is neither moved nor lifted.
#[derive(Clone, Copy, Debug)]
pub struct TouchPointer { x: (i32, i32), y: (i32, i32), orientation: Orientation, held: Option<u32>, at: (usize, usize) }

impl TouchPointer {
    /// The pointer over `touch`'s first contact's logical ranges.
    pub fn new(touch: &Touch, orientation: Orientation) -> Self {
        let c = touch.contacts[0];
        TouchPointer { x: (c.x.min, c.x.max), y: (c.y.min, c.y.max), orientation, held: None, at: (0, 0) }
    }

    /// Whether a contact holds the pointer.
    pub fn down(&self) -> bool { self.held.is_some() }

    /// Where a contact is, as a share of the screen (0 to POINTER_SCALE - 1 on each axis).
    pub fn share(&self, contact: &Contact) -> (usize, usize) {
        let scale = |v: i32, (low, high): (i32, i32)| { let span = (high as i64 - low as i64).max(1); ((v as i64 - low as i64).clamp(0, span) * (POINTER_SCALE as i64 - 1) / span) as usize };
        let (mut x, mut y) = (scale(contact.x, self.x), scale(contact.y, self.y));
        if self.orientation.swap { core::mem::swap(&mut x, &mut y); }
        if self.orientation.flip_x { x = POINTER_SCALE - 1 - x; }
        if self.orientation.flip_y { y = POINTER_SCALE - 1 - y; }
        (x, y)
    }

    /// One report's contacts; `out` gets a pointer event when the followed contact came down, moved or was lifted.
    pub fn feed(&mut self, contacts: &[Contact], out: &mut impl FnMut(usize)) {
        match self.held {
            Some(id) => {
                let Some(c) = contacts.iter().find(|c| c.id == id) else { return };
                if !c.tip { self.release(out); return; }
                let at = self.share(c);
                if at != self.at { self.at = at; out(pointer_absolute(POINTER_LEFT, at.0, at.1, 0)); }
            }
            None => if let Some(c) = contacts.iter().find(|c| c.tip) {
                self.held = Some(c.id);
                self.at = self.share(c);
                out(pointer_absolute(POINTER_LEFT, self.at.0, self.at.1, 0));
            }
        }
    }

    /// The followed contact let go where it last was (its lift report lost, or the device gone quiet).
    pub fn release(&mut self, out: &mut impl FnMut(usize)) {
        if self.held.take().is_some() { out(pointer_absolute(0, self.at.0, self.at.1, 0)); }
    }
}

/// The length of interface `number`'s report descriptor: the HID descriptor (type 0x21) after its interface descriptor
/// (alternate setting 0) in a configuration descriptor names it. Windows and Linux ask for that many bytes, and a
/// mouse whose firmware reads only wLength's low byte answered a request for 1024 (0x400) with nothing (211-DRV-0008).
pub fn report_descriptor_length(config: &[u8], number: u8) -> Option<u16> {
    let (mut at, mut ours) = (0, false);
    while at + 2 <= config.len() {
        let (length, kind) = (config[at] as usize, config[at + 1]);
        if length < 2 { break; }
        match kind {
            4 => ours = config.get(at + 2) == Some(&number) && config.get(at + 3) == Some(&0),
            0x21 if ours => {
                // bNumDescriptors at 5, then a type and a length for each.
                for k in 0..*config.get(at + 5)? as usize {
                    let entry = config.get(at + 6 + 3 * k..at + 9 + 3 * k)?;
                    if entry[0] == 0x22 { return Some(u16::from_le_bytes([entry[1], entry[2]])); }
                }
            }
            _ => {}
        }
        at += length;
    }
    None
}

/// Apple's trackpads of 2011-2013 (Wellspring 5 to 7A: MacBook Pro 8 to 10, MacBook Air 4 to 5) in their multitouch
/// mode (211-DRV-0018). After their mode switch (`WELLSPRING_MODE`, a feature report to interface 0) they send each
/// touch's fingers on the vendor interface: a 30-byte header with the built-in button at byte 15, then 28 bytes a
/// finger (X at 2, Y at 4, growing upwards, signed; the touch's major axis at 16, zero for a finger lifted). Only the
/// facts of the protocol are taken from Linux's bcm5974 driver.
pub fn wellspring(vendor: u16, product: u16) -> bool {
    vendor == 0x05AC && matches!(product, 0x0245..=0x0247 | 0x0249..=0x024E | 0x0252..=0x0254 | 0x0259..=0x025B | 0x0262..=0x0264)
}
/// The mode switch: read feature report 0 of interface 0 (GET_REPORT, value 0x300, 8 bytes), set byte 0 to 1 (0x08: the
/// mouse mode again) and write it back (SET_REPORT). The device answers on the vendor interface with a 2-byte packet.
pub const WELLSPRING_MODE: (u16, u16, u8) = (0x300, 8, 0x01);
/// The longest packet: the header and 16 fingers.
pub const WELLSPRING_LONGEST: u16 = (TRACKPAD_HEADER + 16 * TRACKPAD_FINGER) as u16;
const TRACKPAD_HEADER: usize = 30;
const TRACKPAD_FINGER: usize = 28;
const TRACKPAD_BUTTON: usize = 15;
// Raw units a screen pixel and a scroll step; a tap's limits and the speed are the user's (`GestureSettings`).
const MOTION_DIVISOR: i32 = 8;
const SCROLL_STEP: i32 = 160;
const AXIS_LOCK: i32 = 60;

/// One finger as a trackpad's parser gives it to `Gestures`: the device's tracking ID, where it is in about the
/// Wellspring's units (some 95 a millimetre, Y growing upwards), whether it touches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Finger { pub id: u8, pub x: i32, pub y: i32, pub touching: bool }
/// The most fingers taken from one packet or report: the longest Wellspring packet's.
pub const FINGERS: usize = 16;

/// A Wellspring packet's fingers into `out` (those touching, numbered in their order) and its button; None when it is
/// not a packet of fingers.
pub fn wellspring_fingers(packet: &[u8], out: &mut [Finger; FINGERS]) -> Option<(usize, bool)> {
    if !fingers(packet) { return None; }
    let mut n = 0;
    for finger in packet[TRACKPAD_HEADER..].chunks_exact(TRACKPAD_FINGER) {
        if u16::from_le_bytes([finger[16], finger[17]]) == 0 || n == FINGERS { continue; }
        out[n] = Finger { id: n as u8, x: i16::from_le_bytes([finger[2], finger[3]]) as i32, y: i16::from_le_bytes([finger[4], finger[5]]) as i32, touching: true };
        n += 1;
    }
    Some((n, packet[TRACKPAD_BUTTON] & 1 != 0))
}

/// The MacBook's trackpad: Wellspring packets through the gestures.
#[derive(Default)]
pub struct Trackpad { gestures: Gestures }

impl Trackpad {
    pub fn new() -> Self { Self::default() }

    /// One packet at `now` (ms); `out` gets pointer events. False: not a packet of fingers (the mode switch's answer,
    /// or the device still in its mouse mode), and nothing done.
    pub fn feed(&mut self, packet: &[u8], now: u64, out: &mut impl FnMut(usize)) -> bool {
        let mut fingers = [Finger::default(); FINGERS];
        let Some((n, pressed)) = wellspring_fingers(packet, &mut fingers) else { return false };
        self.gestures.feed(&fingers[..n], pressed, now, out);
        true
    }

    /// The time passing with no packet: a one-finger tap's click goes out when no touch followed it.
    pub fn tick(&mut self, now: u64, out: &mut impl FnMut(usize)) { self.gestures.tick(now, out); }

    /// The user's settings from now on (700-BLT-0014), and those in force.
    pub fn configure(&mut self, settings: GestureSettings) { self.gestures.configure(settings); }
    pub fn settings(&self) -> GestureSettings { self.gestures.settings() }
}

/// Apple's Magic Trackpads over Bluetooth in their multitouch mode (700-BLT-0013): the first (05AC:030E) sends report
/// 0x28, at times two of them in one report 0xF7 (the first's length, then both); the second (004C:0265) report 0x31.
/// After the report ID: the button at bit 0 of byte 1, a timestamp, then 9 bytes a touch. A touch's X is 13 signed
/// bits from bit 0 of its byte 0, Y (growing upwards) the 13 from bit 5 of byte 1. The first trackpad's tracking ID is
/// in bits 6-7 of byte 6 and 0-1 of byte 7, and a finger touches while byte 8's high four bits are not zero; the
/// second's ID is byte 8's low four bits, and a finger touches while byte 3's top two bits are 10. Only the facts of the
/// format are taken from Linux's hid-magicmouse (v6.12).
pub const MAGIC_TRACKPAD: u8 = 0x28;
pub const MAGIC_TRACKPAD_DOUBLE: u8 = 0xF7;
pub const MAGIC_TRACKPAD_2: u8 = 0x31;
const TOUCH_PREFIX: usize = 4;
const TOUCH: usize = 9;
// About 47 units a millimetre (Linux's ranges over its dimensions), the Wellspring 7's about 95: doubled.
const MAGIC_SCALE: i32 = 2;

/// A Magic Trackpad touch report's fingers into `out` and its button; None when it is not one.
pub fn magic_trackpad_fingers(report: &[u8], out: &mut [Finger; FINGERS]) -> Option<(usize, bool)> {
    let id = *report.first()?;
    if !matches!(id, MAGIC_TRACKPAD | MAGIC_TRACKPAD_2) || report.len() < TOUCH_PREFIX || (report.len() - TOUCH_PREFIX) % TOUCH != 0 { return None; }
    let n = (report.len() - TOUCH_PREFIX) / TOUCH;
    if n >= FINGERS { return None; } // more than 15 is no report of theirs
    let signed = |v: i32| (v << 19) >> 19; // 13 bits
    for (i, t) in report[TOUCH_PREFIX..].chunks_exact(TOUCH).enumerate() {
        let x = signed(t[0] as i32 | (t[1] as i32 & 0x1F) << 8);
        let y = signed((t[1] >> 5) as i32 | (t[2] as i32) << 3 | (t[3] as i32 & 0x03) << 11);
        let (tracking, touching) = if id == MAGIC_TRACKPAD { ((t[7] << 2 | t[6] >> 6) & 0x0F, t[8] & 0xF0 != 0) } else { (t[8] & 0x0F, t[3] & 0xC0 == 0x80) };
        out[i] = Finger { id: tracking, x: x * MAGIC_SCALE, y: y * MAGIC_SCALE, touching };
    }
    Some((n, report[1] & 1 != 0))
}

/// A Magic Trackpad over Bluetooth: its touch reports through the gestures.
#[derive(Default)]
pub struct MagicTrackpad { gestures: Gestures }

impl MagicTrackpad {
    pub fn new() -> Self { Self::default() }

    /// One input report (its ID first) at `now` (ms); `out` gets pointer events. False: not a touch report, nothing done.
    pub fn feed(&mut self, report: &[u8], now: u64, out: &mut impl FnMut(usize)) -> bool {
        if report.first() != Some(&MAGIC_TRACKPAD_DOUBLE) { return self.one(report, now, out); }
        let Some((first, second)) = report.get(1).and_then(|&n| report.get(2..).filter(|r| r.len() >= n as usize).map(|r| r.split_at(n as usize))) else { return false };
        let one = self.one(first, now, out);
        self.one(second, now, out) | one
    }

    /// The time passing with no report: a one-finger tap's click goes out when no touch followed it.
    pub fn tick(&mut self, now: u64, out: &mut impl FnMut(usize)) { self.gestures.tick(now, out); }

    /// What the last touch's start or end was taken for, once (for the driver's log).
    pub fn take_note(&mut self) -> Option<Note> { self.gestures.take_note() }

    /// The user's settings from now on (700-BLT-0014), and those in force.
    pub fn configure(&mut self, settings: GestureSettings) { self.gestures.configure(settings); }
    pub fn settings(&self) -> GestureSettings { self.gestures.settings() }

    fn one(&mut self, report: &[u8], now: u64, out: &mut impl FnMut(usize)) -> bool {
        let mut fingers = [Finger::default(); FINGERS];
        let Some((n, pressed)) = magic_trackpad_fingers(report, &mut fingers) else { return false };
        self.gestures.feed(&fingers[..n], pressed, now, out);
        true
    }

    /// The trackpad gone: a button it held let go, its touches forgotten, the settings kept.
    pub fn reset(&mut self, out: &mut impl FnMut(usize)) {
        if self.gestures.button() != 0 { out(pointer_event(0, 0, 0, 0)); }
        let settings = self.gestures.settings();
        *self = Self::new();
        self.configure(settings);
    }
}

/// What a trackpad's touches mean (211-DRV-0018), whichever trackpad gives them: one finger moves the pointer;
/// pressing the pad is the left button, with two fingers on it the right one; a quick tap of one finger is a left
/// click, of two fingers a right click; three fingers scroll, vertically or horizontally by the way they first move, in the content's direction
/// (macOS's natural scrolling). A touch soon after a one-finger tap holds the left button down, whether that touch moves
/// or taps, until a later tap or a press of the pad (the drag lock): one finger drags a window by its title, lifted and
/// put down again as often as needed. Those are the defaults; `GestureSettings` changes the limits of a tap and a drag,
/// turns tap clicks and the drag lock off, scrolls with two fingers, against the content, and sets the speed (700-BLT-0014).
#[derive(Default)]
pub struct Gestures {
    settings: GestureSettings,
    fingers: usize, ids: u16, last: Option<(i32, i32)>, carry: (i32, i32), scroll: (i32, i32), axis: u8, held: u8, touch: Option<(u64, usize, i32, bool)>,
    // The end of the last one-finger tap; the drag lock, and whether the current touch set it; the button last sent.
    tapped: Option<u64>, locked: bool, locking: bool, sent: u8,
    // A one-finger tap's click, held back for double-tap-ms: a touch within it is a drag instead (as libinput and macOS).
    click_at: Option<u64>,
    // What the last touch's start or end was taken for, for a driver's log (700-BLT-0013).
    note: Option<Note>,
}

/// A touch's start or end as `Gestures` took it, for a driver to log: how long it lasted, the most fingers, how far
/// it went, whether the pad was pressed, and what it was; or a touch's start so many ms after a tap's end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Ended { ms: u64, fingers: usize, travel: i32, pressed: bool, taken: Taken },
    Began { fingers: usize, after_tap_ms: Option<u64>, drag: bool },
}

/// What an ended touch was taken for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken { Click, RightClick, LockKept, LockLetGo, Nothing }

impl Gestures {
    pub fn new() -> Self { Self::default() }

    /// The button last sent (pointer event bits).
    pub fn button(&self) -> u8 { self.sent }

    /// What the last touch's start or end was taken for, once.
    pub fn take_note(&mut self) -> Option<Note> { self.note.take() }

    /// The settings in force.
    pub fn settings(&self) -> GestureSettings { self.settings }

    /// The user's settings from now on: the next touch, stroke and tick go by them, nothing else forgotten.
    pub fn configure(&mut self, settings: GestureSettings) { self.settings = settings; }

    /// The time passing with no frame (a driver calls it often, a trackpad untouched sends nothing): a held-back click
    /// goes out once no touch followed its tap.
    pub fn tick(&mut self, now: u64, out: &mut impl FnMut(usize)) {
        if self.click_at.is_some_and(|t| now.saturating_sub(t) > self.settings.double_tap_ms()) {
            self.click_at = None;
            out(pointer_event(POINTER_LEFT, 0, 0, 0));
            out(pointer_event(0, 0, 0, 0));
        }
    }

    /// One frame of `fingers` and the pad's button at `now` (ms); `out` gets pointer events.
    pub fn feed(&mut self, fingers: &[Finger], pressed: bool, now: u64, out: &mut impl FnMut(usize)) {
        self.tick(now, out);
        let (mut count, mut sum, mut ids) = (0usize, (0i32, 0i32), 0u16);
        for f in fingers.iter().filter(|f| f.touching) {
            count += 1;
            sum = (sum.0 + f.x, sum.1 + f.y);
            ids |= 1 << (f.id & 15);
        }
        let centre = if count > 0 { Some((sum.0 / count as i32, sum.1 / count as i32)) } else { None };
        // Movement since the last packet, only while the same fingers touch: a finger put down or lifted moves the centre.
        let same = count == self.fingers && ids == self.ids;
        let delta = match (centre, self.last) { (Some(c), Some(l)) if same => (c.0 - l.0, c.1 - l.1), _ => (0, 0) };
        if !same { self.scroll = (0, 0); self.axis = 0; }
        self.last = centre;
        (self.fingers, self.ids) = (count, ids);
        // A touch, for taps: when it began, the most fingers, how far they went, whether the pad was pressed.
        match (&mut self.touch, count) {
            (None, n) if n > 0 => {
                self.touch = Some((now, n, 0, pressed));
                // One finger soon after a one-finger tap: the left button down, and it stays (the drag lock).
                let after_tap_ms = self.tapped.map(|t| now.saturating_sub(t));
                let drag = n == 1 && !self.locked && self.settings.tap_drag() && after_tap_ms.is_some_and(|ms| ms <= self.settings.double_tap_ms());
                if drag { (self.locked, self.locking) = (true, true); self.click_at = None; }
                self.note = Some(Note::Began { fingers: n, after_tap_ms, drag });
                self.tapped = None;
            }
            (Some(t), n) if n > 0 => { t.1 = t.1.max(n); t.2 += delta.0.abs() + delta.1.abs(); t.3 |= pressed; }
            (Some(t), _) => {
                let (start, most, travel, was_pressed) = *t;
                self.touch = None;
                let s = self.settings;
                let tap = !was_pressed && now.saturating_sub(start) <= s.tap_ms() && travel <= s.tap_travel() && self.held == 0;
                // Tap clicks off: a tap clicks nothing and sets no drag lock; one set before still ends with a tap.
                let click = tap && s.tap_to_click();
                let taken = if self.locking { self.locking = false; Taken::LockKept } // the touch that set the lock keeps it
                else if self.locked { if tap { self.locked = false; Taken::LockLetGo } else { Taken::LockKept } } // a later tap lets it go
                else if click && most == 2 {
                    out(pointer_event(POINTER_RIGHT, 0, 0, 0));
                    out(pointer_event(0, 0, 0, 0));
                    Taken::RightClick
                } else if click && most == 1 && s.tap_drag() {
                    // A quick tap of one finger is a left click (the maintainer, 2026-11-29), sent by `tick` once no touch
                    // follows within double-tap-ms; a touch within it is the drag lock instead, with no click before it.
                    (self.tapped, self.click_at) = (Some(now), Some(now));
                    Taken::Click
                } else if click && most == 1 {
                    // No drag lock to wait for: the click at once.
                    out(pointer_event(POINTER_LEFT, 0, 0, 0));
                    out(pointer_event(0, 0, 0, 0));
                    Taken::Click
                } else { Taken::Nothing };
                self.note = Some(Note::Ended { ms: now.saturating_sub(start), fingers: most, travel, pressed: was_pressed, taken });
            }
            _ => {}
        }
        // The button: left, or right with two fingers or more on the pad when it went down; it stays so until it is up.
        // Pressing the pad ends a drag lock: the press holds the button from then on.
        if pressed { (self.locked, self.locking) = (false, false); if self.click_at.take().is_some() { out(pointer_event(POINTER_LEFT, 0, 0, 0)); out(pointer_event(0, 0, 0, 0)); } }
        let held = if pressed { if self.held != 0 { self.held } else if count >= 2 { POINTER_RIGHT } else { POINTER_LEFT } } else { 0 };
        self.held = held;
        let held = if self.locked { POINTER_LEFT } else { held };
        let changed = held != self.sent;
        self.sent = held;
        // Three fingers scroll; two as well where the settings say so, unless the pad or the drag lock holds a button
        // (one finger presses, another drags).
        if count >= 3 || (count == 2 && self.settings.scroll_fingers() == 2 && held == 0) {
            self.scroll = (self.scroll.0 + delta.0, self.scroll.1 + delta.1);
            if self.axis == 0 && self.scroll.0.abs().max(self.scroll.1.abs()) >= AXIS_LOCK { self.axis = if self.scroll.1.abs() >= self.scroll.0.abs() { 1 } else { 2 }; }
            let (mut wheel, mut across) = (0, 0);
            if self.axis == 1 { wheel = self.scroll.1 / SCROLL_STEP; self.scroll.1 -= wheel * SCROLL_STEP; }
            if self.axis == 2 { across = -(self.scroll.0 / SCROLL_STEP); self.scroll.0 += across * SCROLL_STEP; }
            // Natural scrolling off: the wheel's way, against the content.
            if !self.settings.natural_scroll() { (wheel, across) = (-wheel, -across); }
            if wheel != 0 || across != 0 || changed { out(pointer_scroll(held, 0, 0, wheel.clamp(-8, 7), across.clamp(-8, 7))); }
            return;
        }
        // One finger moves the pointer, and any number while the pad is held (a drag); faster strokes go further, and
        // the speed setting scales it all (per cent: the carry is kept in hundredths of the divisor).
        let (dx, dy) = if count == 1 || held != 0 {
            let stroke = delta.0.abs().max(delta.1.abs());
            let gain = (if stroke > 80 { 3 } else if stroke > 30 { 2 } else { 1 }) * self.settings.speed();
            let x = delta.0 * gain + self.carry.0; let y = -delta.1 * gain + self.carry.1;
            const DIVISOR: i32 = MOTION_DIVISOR * 100;
            self.carry = (x % DIVISOR, y % DIVISOR);
            (x / DIVISOR, y / DIVISOR)
        } else { (0, 0) };
        if dx == 0 && dy == 0 && !changed { return; }
        let (mut dx, mut dy) = (dx, dy);
        loop {
            let (sx, sy) = (dx.clamp(-256, 255), dy.clamp(-256, 255));
            out(pointer_event(held, sx, sy, 0));
            (dx, dy) = (dx - sx, dy - sy);
            if dx == 0 && dy == 0 { break; }
        }
    }
}

/// The trackpad's settings' file (700-BLT-0014): `data/input/trackpad.conf`, read by `usb_hid` and `bt_hci` through
/// the read-only scope of `data/input/` (700-KRN-0300), written by the user's tools. Its first line, blank and `#` lines
/// aside, is `trackpad-config 1`; then a setting a line, `key value`, `#` starting a comment. A key not given keeps its
/// default, a later line of the same key wins, a line not understood is passed over and named, and a file of another
/// version is refused whole: the defaults hold.
pub const SETTINGS_FILE: &str = "trackpad.conf";
pub const SETTINGS_PATH: &str = "data/input/trackpad.conf";
pub const SETTINGS_FORMAT: &str = "trackpad-config";
pub const SETTINGS_VERSION: u32 = 1;
// Raw units a millimetre for a tap's travel: the Wellspring 7 gives some 95 (and a Magic Trackpad, doubled, 94); 100
// keeps 2.0 mm at the 200 units 700-BLT-0013's bench found suit.
const UNITS_A_MM: i32 = 100;

/// What a setting takes: whole numbers, tenths written with one decimal, or `on` and `off` (1 and 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Number { min: u16, max: u16 }, Tenths { min: u16, max: u16 }, Switch }

/// A setting's key in the file, what it takes, its default, and the step a menu moves it by (in its own units: tenths
/// for `Tenths`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key { pub name: &'static str, pub kind: Kind, pub default: u16, pub step: u16 }

/// The settings, in the file's order: `KEYS[setting as usize]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting { TapMs, TapTravelMm, DoubleTapMs, TapToClick, TapDrag, ScrollFingers, NaturalScroll, Speed }

pub const SETTINGS: [Setting; 8] = [Setting::TapMs, Setting::TapTravelMm, Setting::DoubleTapMs, Setting::TapToClick, Setting::TapDrag,
                                    Setting::ScrollFingers, Setting::NaturalScroll, Setting::Speed];

/// Every key with its values and default, in the file's order. The timings and the travel are those 700-BLT-0013's
/// bench showed suit the maintainer's hand (his taps 36-117 ms and at most 1.3 mm; a touch 102-161 ms after a tap).
pub const KEYS: [Key; 8] = [
    Key { name: "tap-ms", kind: Kind::Number { min: 50, max: 1000 }, default: 250, step: 10 },
    Key { name: "tap-travel-mm", kind: Kind::Tenths { min: 5, max: 100 }, default: 20, step: 5 },
    Key { name: "double-tap-ms", kind: Kind::Number { min: 100, max: 1000 }, default: 300, step: 10 },
    Key { name: "tap-to-click", kind: Kind::Switch, default: 1, step: 1 },
    Key { name: "tap-drag", kind: Kind::Switch, default: 1, step: 1 },
    Key { name: "scroll-fingers", kind: Kind::Number { min: 2, max: 3 }, default: 3, step: 1 },
    Key { name: "natural-scroll", kind: Kind::Switch, default: 1, step: 1 },
    Key { name: "speed", kind: Kind::Number { min: 25, max: 400 }, default: 100, step: 25 },
];

impl Setting {
    pub fn key(self) -> &'static Key { &KEYS[self as usize] }
    /// The setting a key names (ASCII case aside).
    pub fn named(name: &[u8]) -> Option<Setting> { SETTINGS.iter().copied().find(|s| s.key().name.as_bytes().eq_ignore_ascii_case(name)) }
}

impl Key {
    /// The least and the most it takes, in its own units.
    pub fn range(&self) -> (u16, u16) { match self.kind { Kind::Number { min, max } | Kind::Tenths { min, max } => (min, max), Kind::Switch => (0, 1) } }

    /// A value as the file writes it; None out of form or range. `on` and `off` in any case.
    pub fn read(&self, text: &[u8]) -> Option<u16> {
        // Checked: nine digits times ten wrap a u32, and a wrapped value could fall in range (the fuzzer's find).
        let tenths = |whole: &[u8], tenth: u32| number(whole)?.checked_mul(10)?.checked_add(tenth);
        let value = match self.kind {
            Kind::Number { .. } => number(text)?,
            Kind::Tenths { .. } => match text.iter().position(|&b| b == b'.') {
                Some(at) if text.len() == at + 2 => tenths(&text[..at], number(&text[at + 1..])?)?,
                Some(_) => return None,
                None => tenths(text, 0)?,
            },
            Kind::Switch if text.eq_ignore_ascii_case(b"on") => 1,
            Kind::Switch if text.eq_ignore_ascii_case(b"off") => 0,
            Kind::Switch => return None,
        };
        let (min, max) = self.range();
        (min as u32..=max as u32).contains(&value).then_some(value as u16)
    }

    /// A value as the file writes it.
    pub fn shown(&'static self, value: u16) -> Value { Value(self, value) }
}

// Decimal digits alone, at most nine of them.
fn number(text: &[u8]) -> Option<u32> {
    (!text.is_empty() && text.len() <= 9 && text.iter().all(u8::is_ascii_digit)).then(|| text.iter().fold(0, |n, &d| n * 10 + (d - b'0') as u32))
}

/// A setting's value as the file writes it: `300`, `2.0`, `on`.
#[derive(Clone, Copy)]
pub struct Value(&'static Key, u16);

impl core::fmt::Display for Value {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0.kind {
            Kind::Number { .. } => write!(f, "{}", self.1),
            Kind::Tenths { .. } => write!(f, "{}.{}", self.1 / 10, self.1 % 10),
            Kind::Switch => f.write_str(if self.1 != 0 { "on" } else { "off" }),
        }
    }
}

/// Why a line or a `set` was not taken; said as the command and the log show it (`tap-ms takes 50 to 1000`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { NoSuchKey, NotKeyAndValue, Value(Setting) }

impl core::fmt::Display for Refusal {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match *self {
            Refusal::NoSuchKey => f.write_str("no such key"),
            Refusal::NotKeyAndValue => f.write_str("a setting is a key and its value"),
            Refusal::Value(setting) => {
                let key = setting.key();
                let (min, max) = key.range();
                match key.kind {
                    Kind::Switch => write!(f, "{} takes on or off", key.name),
                    Kind::Number { .. } => write!(f, "{} takes {} to {}", key.name, min, max),
                    Kind::Tenths { .. } => write!(f, "{} takes {} to {}, one decimal", key.name, key.shown(min), key.shown(max)),
                }
            }
        }
    }
}

/// Why a whole file was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { Empty, NotTheFormat, Version(u32) }

impl core::fmt::Display for Refused {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match *self {
            Refused::Empty => f.write_str("it holds only blank lines and comments"),
            Refused::NotTheFormat => write!(f, "its first line is not \"{} {}\"", SETTINGS_FORMAT, SETTINGS_VERSION),
            Refused::Version(v) => write!(f, "it is version {}, and only version {} is read", v, SETTINGS_VERSION),
        }
    }
}

/// The trackpad's settings: every key's value, the defaults where the file says nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GestureSettings { values: [u16; 8] }

impl Default for GestureSettings { fn default() -> Self { Self::DEFAULTS } }

/// The file's whole text for a writer: the format's line, then every key in order.
pub struct SettingsText { bytes: [u8; 256], len: usize }

impl SettingsText {
    pub fn as_bytes(&self) -> &[u8] { &self.bytes[..self.len] }
    pub fn as_str(&self) -> &str { core::str::from_utf8(self.as_bytes()).unwrap_or("") }
}

impl core::fmt::Write for SettingsText {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let end = self.len + text.len();
        if end > self.bytes.len() { return Err(core::fmt::Error); }
        self.bytes[self.len..end].copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

impl GestureSettings {
    pub const DEFAULTS: Self = {
        let mut values = [0u16; 8];
        let mut i = 0;
        while i < KEYS.len() { values[i] = KEYS[i].default; i += 1; }
        Self { values }
    };

    pub fn get(&self, setting: Setting) -> u16 { self.values[setting as usize] }

    /// A value in the setting's own units (tenths, 1 for on), refused out of its range.
    pub fn set_value(&mut self, setting: Setting, value: u16) -> Result<(), Refusal> {
        let (min, max) = setting.key().range();
        if !(min..=max).contains(&value) { return Err(Refusal::Value(setting)); }
        self.values[setting as usize] = value;
        Ok(())
    }

    /// A key and a value as the file writes them (`tap-ms`, `300`).
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), Refusal> { self.set_bytes(key.as_bytes(), value.as_bytes()) }

    fn set_bytes(&mut self, key: &[u8], value: &[u8]) -> Result<(), Refusal> {
        let setting = Setting::named(key).ok_or(Refusal::NoSuchKey)?;
        let value = setting.key().read(value).ok_or(Refusal::Value(setting))?;
        self.set_value(setting, value)
    }

    /// The file's settings over the defaults; `skipped` gets each line passed over (its number from 1, its bytes, why).
    pub fn parse(text: &[u8], mut skipped: impl FnMut(usize, &[u8], Refusal)) -> Result<Self, Refused> {
        let mut settings = Self::DEFAULTS;
        let mut format = false;
        for (index, line) in text.split(|&b| b == b'\n').enumerate() {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let said = line.split(|&b| b == b'#').next().unwrap_or(&[]);
            let mut words = said.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty());
            let (first, second, more) = (words.next(), words.next(), words.next().is_some());
            let Some(first) = first else { continue };
            if !format {
                // The first line that says anything names the format and its version.
                if !first.eq_ignore_ascii_case(SETTINGS_FORMAT.as_bytes()) || more { return Err(Refused::NotTheFormat); }
                match second.and_then(number) {
                    Some(SETTINGS_VERSION) => format = true,
                    Some(version) => return Err(Refused::Version(version)),
                    None => return Err(Refused::NotTheFormat),
                }
                continue;
            }
            let result = match (second, more) { (Some(value), false) => settings.set_bytes(first, value), _ => Err(Refusal::NotKeyAndValue) };
            if let Err(why) = result { skipped(index + 1, line, why); }
        }
        if format { Ok(settings) } else { Err(Refused::Empty) }
    }

    /// The whole file: `trackpad-config 1`, then every key in the table's order, so that a write keeps no stale line.
    pub fn text(&self) -> SettingsText {
        let mut out = SettingsText { bytes: [0; 256], len: 0 };
        let _ = self.write_text(&mut out); // 144 bytes at most
        out
    }

    pub fn write_text(&self, out: &mut impl core::fmt::Write) -> core::fmt::Result {
        writeln!(out, "{} {}", SETTINGS_FORMAT, SETTINGS_VERSION)?;
        for setting in SETTINGS { writeln!(out, "{} {}", setting.key().name, self.shown(setting))?; }
        Ok(())
    }

    /// A setting's value as the file writes it.
    pub fn shown(&self, setting: Setting) -> Value { setting.key().shown(self.get(setting)) }

    /// The longest touch that is a tap, ms.
    pub fn tap_ms(&self) -> u64 { self.get(Setting::TapMs) as u64 }
    /// The most a tap may move, in the gestures' raw units.
    pub fn tap_travel(&self) -> i32 { self.get(Setting::TapTravelMm) as i32 * UNITS_A_MM / 10 }
    /// From a tap's end to a touch that makes it a drag, ms.
    pub fn double_tap_ms(&self) -> u64 { self.get(Setting::DoubleTapMs) as u64 }
    pub fn tap_to_click(&self) -> bool { self.get(Setting::TapToClick) != 0 }
    pub fn tap_drag(&self) -> bool { self.get(Setting::TapDrag) != 0 }
    pub fn scroll_fingers(&self) -> usize { self.get(Setting::ScrollFingers) as usize }
    pub fn natural_scroll(&self) -> bool { self.get(Setting::NaturalScroll) != 0 }
    /// The pointer's speed, per cent.
    pub fn speed(&self) -> i32 { self.get(Setting::Speed) as i32 }
}

/// The settings on one line, for a log: `tap-ms 250, tap-travel-mm 2.0, …`.
impl core::fmt::Display for GestureSettings {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for (i, setting) in SETTINGS.iter().enumerate() { write!(f, "{}{} {}", if i > 0 { ", " } else { "" }, setting.key().name, self.shown(*setting))?; }
        Ok(())
    }
}

/// What a driver found when it looked for the settings' file: no scope of `data/input/`, no file, a read that failed,
/// or its bytes (`cut`: as many as it reads, so there may be more).
#[derive(Clone, Copy, Debug)]
pub enum Look<'a> { NoScope, Missing, Failed, Text { text: &'a [u8], cut: bool } }

/// A line of a driver's log about the settings' file (each after the driver's tag).
#[derive(Clone, Copy, Debug)]
pub enum Said<'a> {
    NoScope, Missing, Failed, Refused(Refused),
    Read { skipped: usize }, Skipped { line: usize, text: &'a [u8], why: Refusal }, More(usize), Cut(usize),
    InForce(GestureSettings),
}

// A line of the file in the log: printable ASCII, anything else as '?', 48 bytes at most.
struct Shown<'a>(&'a [u8]);
impl core::fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for &b in self.0.iter().take(48) { write!(f, "{}", if (0x20..0x7F).contains(&b) { b as char } else { '?' })?; }
        f.write_str(if self.0.len() > 48 { "..." } else { "" })
    }
}

impl core::fmt::Display for Said<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let path = SETTINGS_PATH;
        match *self {
            Said::NoScope => write!(f, "{} NOT READ: NO SCOPE OF data/input/; THE DEFAULTS", path),
            Said::Missing => write!(f, "NO {}: THE DEFAULTS", path),
            Said::Failed => write!(f, "{} NOT READ: THE FILE SERVICE DID NOT ANSWER; THE SETTINGS IN FORCE KEPT", path),
            Said::Refused(why) => write!(f, "{} REFUSED: {}; THE DEFAULTS", path, why),
            Said::Read { skipped: 0 } => write!(f, "{} READ", path),
            Said::Read { skipped } => write!(f, "{} READ, {} LINE{} NOT READ", path, skipped, if skipped == 1 { "" } else { "S" }),
            Said::Skipped { line, text, why } => write!(f, "{} LINE {} NOT READ: {}: \"{}\"", path, line, why, Shown(text)),
            Said::More(n) => write!(f, "{}: {} MORE LINES NOT READ", path, n),
            Said::Cut(n) => write!(f, "{}: ONLY ITS FIRST {} BYTES READ, A LINE CUT THERE PASSED OVER", path, n),
            Said::InForce(settings) => write!(f, "TRACKPAD SETTINGS: {}", settings),
        }
    }
}

/// Lines not understood named in the log at each change of the file.
pub const LINES_NAMED: usize = 8;

// What the file was when last looked at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Was { Nothing, NoScope, Missing, Failed, Text }

/// A driver's view of the settings' file, looked at again and again: the settings in force, and what to log, once a
/// change. A file read the same as before says nothing; one that cannot be read keeps the settings in force; no file,
/// no scope and a refused file give the defaults.
pub struct SettingsFile { was: Was, digest: Option<u64>, settings: GestureSettings }

impl Default for SettingsFile { fn default() -> Self { Self::new() } }

impl SettingsFile {
    pub const fn new() -> Self { Self { was: Was::Nothing, digest: None, settings: GestureSettings::DEFAULTS } }

    pub fn settings(&self) -> GestureSettings { self.settings }

    /// What a look found; `say` gets the log's lines. Some(the settings in force) at the first look and when they changed.
    pub fn seen(&mut self, look: Look, say: &mut impl FnMut(Said)) -> Option<GestureSettings> {
        let first = self.was == Was::Nothing;
        let settings = match look {
            Look::NoScope | Look::Missing => {
                let (was, said) = if matches!(look, Look::NoScope) { (Was::NoScope, Said::NoScope) } else { (Was::Missing, Said::Missing) };
                if self.was != was { say(said); }
                (self.was, self.digest) = (was, None);
                GestureSettings::DEFAULTS
            }
            Look::Failed => {
                if self.was != Was::Failed { say(Said::Failed); }
                self.was = Was::Failed;
                self.settings
            }
            Look::Text { text, cut } => {
                // Trailing blanks aside: a writer's line end, written apart from its text, gives no second read.
                let digest = text.trim_ascii_end().iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
                let again = self.digest == Some(digest);
                (self.was, self.digest) = (Was::Text, Some(digest));
                if again { self.settings } else { Self::read(text, cut, say) }
            }
        };
        let changed = first || settings != self.settings;
        self.settings = settings;
        if !changed { return None; }
        say(Said::InForce(settings));
        Some(settings)
    }

    // A text not read before: what it gives, with its lines not understood named (the first LINES_NAMED).
    fn read(text: &[u8], cut: bool, say: &mut impl FnMut(Said)) -> GestureSettings {
        // Cut: only whole lines, the one the read ended in passed over.
        let body = if cut { &text[..text.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1)] } else { text };
        let mut skipped = 0;
        let result = GestureSettings::parse(body, |_, _, _| skipped += 1);
        let settings = match result {
            Err(why) => { say(Said::Refused(why)); GestureSettings::DEFAULTS }
            Ok(settings) => {
                say(Said::Read { skipped });
                let mut named = 0;
                let _ = GestureSettings::parse(body, |line, text, why| { named += 1; if named <= LINES_NAMED { say(Said::Skipped { line, text, why }); } });
                if skipped > LINES_NAMED { say(Said::More(skipped - LINES_NAMED)); }
                settings
            }
        };
        if cut { say(Said::Cut(text.len())); }
        settings
    }
}

/// A packet of fingers: the header and whole fingers.
pub fn fingers(packet: &[u8]) -> bool {
    packet.len() >= TRACKPAD_HEADER && (packet.len() - TRACKPAD_HEADER) % TRACKPAD_FINGER == 0
}
