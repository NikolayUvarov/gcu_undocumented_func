//! Frames of an IR remote from the receiver's levels, and the common protocols decoded from them: NEC (its extended and
//! 32-bit forms and its repeat code), Philips RC-5 and RC-6 (mode 0 and mode 6A, the MCE remotes' among them). Written
//! from the protocols' public descriptions; Linux's ir-*-decoder.c read only as a cross-check of the scancodes' layout,
//! which a keymap written for it shares. No `mind` here: tests/sunxi_ir_host.rs.
#![allow(dead_code)]

/// One level of the signal: a burst of the carrier (mark) or none (space), and how long, in µs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level { pub mark: bool, pub us: u32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol { Nec, NecX, Nec32, Rc5, Rc6, Rc6Mce, Rc6A20, Rc6A24, Rc6A32 }

pub const PROTOCOLS: [Protocol; 9] = [Protocol::Nec, Protocol::NecX, Protocol::Nec32, Protocol::Rc5, Protocol::Rc6, Protocol::Rc6Mce, Protocol::Rc6A20, Protocol::Rc6A24, Protocol::Rc6A32];

impl Protocol {
    /// Its name in the log and in data/input/ir.conf.
    pub fn name(self) -> &'static str {
        match self {
            Protocol::Nec => "nec", Protocol::NecX => "necx", Protocol::Nec32 => "nec32", Protocol::Rc5 => "rc5", Protocol::Rc6 => "rc6",
            Protocol::Rc6Mce => "rc6-mce", Protocol::Rc6A20 => "rc6-6a-20", Protocol::Rc6A24 => "rc6-6a-24", Protocol::Rc6A32 => "rc6-6a-32",
        }
    }
    pub fn by_name(name: &str) -> Option<Protocol> { PROTOCOLS.into_iter().find(|p| p.name() == name) }
    /// The largest scancode it has.
    pub fn max(self) -> u32 {
        match self {
            Protocol::Nec | Protocol::Rc6 => 0xFFFF, Protocol::NecX | Protocol::Rc6A24 => 0xFF_FFFF, Protocol::Rc6A20 => 0xF_FFFF,
            Protocol::Rc5 => 0x1F7F, Protocol::Nec32 | Protocol::Rc6Mce | Protocol::Rc6A32 => u32::MAX,
        }
    }
    /// A scancode's address and command, for the log: NEC32's 16 bits each, the others' command the low byte.
    pub fn parts(self, scancode: u32) -> (u32, u32) {
        if self == Protocol::Nec32 { (scancode >> 16, scancode & 0xFFFF) } else { (scancode >> 8, scancode & 0xFF) }
    }
    /// Whether a scancode can be one of its own (an MCE code has its toggle taken out).
    pub fn holds(self, scancode: u32) -> bool {
        scancode <= self.max() && !(self == Protocol::Rc5 && scancode & 0x80 != 0) && !(self == Protocol::Rc6Mce && (scancode & 0xFFFF_0000 != 0x800F_0000 || scancode & 0x8000 != 0))
    }
}

/// A key's code as its frame says: the protocol, its scancode and, where the protocol has one, the toggle a new press flips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code { pub protocol: Protocol, pub scancode: u32, pub toggle: Option<bool> }

/// What a frame was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoded {
    Code(Code),
    /// NEC's repeat code: the key last sent is still held.
    Repeat,
}

// Whether `us` is within `low..=high`.
fn within(level: Level, mark: bool, low: u32, high: u32) -> bool { level.mark == mark && (low..=high).contains(&level.us) }

// NEC (NEC's µPD6121 transmitter; SB-Projects' description): a 9 ms burst and a 4.5 ms space, then 32 bits, least
// significant first, each a 562.5 µs burst and a space of 562.5 µs (0) or 1687.5 µs (1), and a closing burst; a held key
// sends a 9 ms burst, a 2.25 ms space and a burst every 108 ms. The bounds take ±15 % of a remote's own timing and a
// receiver that lengthens bursts or eats the leader's first ms.
const NEC_LEADER: (u32, u32) = (7_500, 10_500);
const NEC_LEADER_SPACE: (u32, u32) = (3_500, 5_500);
const NEC_REPEAT_SPACE: (u32, u32) = (1_700, 2_800);
const NEC_BURST: (u32, u32) = (280, 900);
const NEC_ZERO: (u32, u32) = (280, 900);
const NEC_ONE: (u32, u32) = (1_250, 2_200);
pub const NEC_LEVELS: usize = 2 + 64 + 1;

pub fn nec(levels: &[Level]) -> Option<Decoded> {
    let (first, second) = (*levels.first()?, *levels.get(1)?);
    if !within(first, true, NEC_LEADER.0, NEC_LEADER.1) { return None; }
    if levels.len() == 3 && within(second, false, NEC_REPEAT_SPACE.0, NEC_REPEAT_SPACE.1) && within(levels[2], true, NEC_BURST.0, NEC_BURST.1) { return Some(Decoded::Repeat); }
    if levels.len() != NEC_LEVELS || !within(second, false, NEC_LEADER_SPACE.0, NEC_LEADER_SPACE.1) { return None; }
    let mut bits = 0u32;
    for i in 0..32 {
        let (burst, space) = (levels[2 + 2 * i], levels[3 + 2 * i]);
        if !within(burst, true, NEC_BURST.0, NEC_BURST.1) { return None; }
        if within(space, false, NEC_ONE.0, NEC_ONE.1) { bits |= 1 << i; } else if !within(space, false, NEC_ZERO.0, NEC_ZERO.1) { return None; }
    }
    if !within(levels[NEC_LEVELS - 1], true, NEC_BURST.0, NEC_BURST.1) { return None; }
    let [address, not_address, command, not_command] = bits.to_le_bytes();
    let u = |b: u8| b as u32;
    // The command's inverse missing: 32 bits of a vendor's (Apple's, TiVo's); the address's: a 16-bit address.
    let (protocol, scancode) = if command ^ not_command != 0xFF { (Protocol::Nec32, u(not_address) << 24 | u(address) << 16 | u(not_command) << 8 | u(command)) }
        else if address ^ not_address != 0xFF { (Protocol::NecX, u(address) << 16 | u(not_address) << 8 | u(command)) }
        else { (Protocol::Nec, u(address) << 8 | u(command)) };
    Some(Decoded::Code(Code { protocol, scancode, toggle: None }))
}

// The levels from `levels` as units of `unit` µs, each level 1 to `most` units within 45 % of a unit (a receiver
// lengthens bursts and shortens spaces by a fixed time), appended to `out` after `at` units already there; the units'
// count, None when a level is not a whole number of them.
fn units(levels: &[Level], unit: u32, most: u32, out: &mut [bool], mut at: usize) -> Option<usize> {
    for level in levels {
        let n = (level.us + unit / 2) / unit;
        if n == 0 || n > most || level.us.abs_diff(n * unit) * 100 > unit * 45 { return None; }
        for _ in 0..n { *out.get_mut(at)? = level.mark; at += 1; }
    }
    Some(at)
}

// RC-5 (Philips; SB-Projects' description): 14 Manchester bits of 1.778 ms, the most significant first, a 1 a space then
// a burst: the start bit (1), the field bit (the command's bit 6, inverted), the toggle, 5 address and 6 command bits. The
// start bit's space is the idle line's, so it reads 1 by construction, and a last space is the gap after the frame.
const RC5_UNIT: u32 = 889;
const RC5_BITS: usize = 14;

pub fn rc5(levels: &[Level]) -> Option<Decoded> {
    let mut half = [false; 2 * RC5_BITS];
    let mut count = units(levels, RC5_UNIT, 2, &mut half, 1)?;
    if count == 2 * RC5_BITS - 1 { count += 1; } // the last bit's second half was a space
    if count != 2 * RC5_BITS { return None; }
    let mut bits = 0u32;
    for pair in half.chunks(2) {
        if pair[0] == pair[1] { return None; }
        bits = bits << 1 | pair[1] as u32;
    }
    let (field, toggle, address, command) = (bits >> 12 & 1, bits >> 11 & 1 != 0, bits >> 6 & 0x1F, bits & 0x3F);
    Some(Decoded::Code(Code { protocol: Protocol::Rc5, scancode: address << 8 | (field ^ 1) << 6 | command, toggle: Some(toggle) }))
}

// RC-6 (Philips; SB-Projects' description): a leader of a 2.666 ms burst and an 889 µs space, then Manchester bits of
// 2 units of 444 µs, the most significant first, a 1 a burst then a space: the start bit (1), 3 mode bits, the trailer
// bit of 2 units a half (mode 0's toggle), then mode 0's 8 address and 8 command bits, or mode 6A's 20, 24 or 32. After
// the leader's space the start bit can only begin with a burst, so it is not read.
// A 32-bit 6A code of customer 0x800F is an MCE remote's, its toggle bit 15 (as Linux keeps it, so its keymaps read alike).
const RC6_UNIT: u32 = 444;
const RC6_LEADER: (u32, u32) = (2_000, 3_300);
const RC6_LEADER_SPACE: (u32, u32) = (550, 1_250);
const RC6_HEAD: usize = 2 + 6 + 4; // the start bit's, the mode bits' and the trailer's units
const RC6_UNITS: usize = RC6_HEAD + 2 * 32;
pub const MCE_CUSTOMER: u32 = 0x800F_0000;
pub const MCE_TOGGLE: u32 = 0x8000;

pub fn rc6(levels: &[Level]) -> Option<Decoded> {
    let (first, second) = (*levels.first()?, *levels.get(1)?);
    if !within(first, true, RC6_LEADER.0, RC6_LEADER.1) || !within(second, false, RC6_LEADER_SPACE.0, RC6_LEADER_SPACE.1) { return None; }
    let mut unit = [false; RC6_UNITS];
    let count = units(&levels[2..], RC6_UNIT, 3, &mut unit, 0)?;
    if count < RC6_HEAD + 2 * 16 - 1 { return None; }
    let data_bits = (count - RC6_HEAD).div_ceil(2); // a last 1's space is the gap after the frame
    // Bit `n` of the frame: its halves' width in units and where it starts.
    let bit = |start: usize, width: usize| -> Option<bool> {
        let (a, b) = (&unit[start..start + width], &unit[start + width..start + 2 * width]);
        (a.iter().all(|&x| x == a[0]) && b.iter().all(|&x| x == b[0]) && a[0] != b[0]).then_some(a[0])
    };
    let mode = (bit(2, 1)? as u32) << 2 | (bit(4, 1)? as u32) << 1 | bit(6, 1)? as u32;
    let trailer = bit(8, 2)?;
    let mut data = 0u32;
    for n in 0..data_bits { data = data << 1 | bit(RC6_HEAD + 2 * n, 1)? as u32; }
    let code = |protocol, scancode, toggle| Some(Decoded::Code(Code { protocol, scancode, toggle }));
    match (mode, data_bits) {
        (0, 16) => code(Protocol::Rc6, data, Some(trailer)),
        (6, 32) if data & 0xFFFF_0000 == MCE_CUSTOMER => code(Protocol::Rc6Mce, data & !MCE_TOGGLE, Some(data & MCE_TOGGLE != 0)),
        (6, 32) => code(Protocol::Rc6A32, data, None),
        (6, 24) => code(Protocol::Rc6A24, data, None),
        (6, 20) => code(Protocol::Rc6A20, data, None),
        _ => None,
    }
}

/// The frame decoded by the first protocol whose shape it has.
pub fn decode(levels: &[Level]) -> Option<Decoded> { nec(levels).or_else(|| rc5(levels)).or_else(|| rc6(levels)) }

/// The longest frame kept, in levels: NEC's 67 and RC-6's 70 fit with room for a noisy one.
pub const MAX_LEVELS: usize = 128;
/// A space this long ends a frame: past NEC's 4.5 ms leader space, the longest inside the frames taken, short of the
/// 40 ms and more between a held key's frames.
pub const GAP_US: u32 = 7_000;

/// What the assembler hands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame<'a> {
    Levels(&'a [Level]),
    /// More levels than MAX_LEVELS, so many.
    TooLong(usize),
}

/// Levels gathered from the receiver's runs into frames: runs of one level merged, spaces before a frame's first burst
/// dropped, and a frame ended by a space of GAP_US or by `end` (the receiver went idle).
pub struct Assembler { levels: [Level; MAX_LEVELS], count: usize, total: usize, open: Option<Level>, skipping: bool }

impl Default for Assembler { fn default() -> Self { Self::new() } }

impl Assembler {
    pub const fn new() -> Self { Assembler { levels: [Level { mark: false, us: 0 }; MAX_LEVELS], count: 0, total: 0, open: None, skipping: false } }

    /// Whether a frame is being gathered, or the rest of a lost one skipped.
    pub fn busy(&self) -> bool { self.open.is_some() || self.total > 0 || self.skipping }

    /// One run of `us` µs; `done` gets the frame a gap ended.
    pub fn feed(&mut self, mark: bool, us: u32, done: &mut impl FnMut(Frame)) {
        match &mut self.open {
            Some(open) if open.mark == mark => open.us = open.us.saturating_add(us),
            Some(_) => { let level = self.open.take().unwrap(); self.push(level); self.open = Some(Level { mark, us }); }
            None if mark => self.open = Some(Level { mark, us }),
            None => {} // the line idle before a frame
        }
        if self.open.is_some_and(|o| !o.mark && o.us >= GAP_US) { self.open = None; self.finish(done); }
    }

    /// The receiver went idle: the frame so far is complete (its last space, if any, the gap).
    pub fn end(&mut self, done: &mut impl FnMut(Frame)) {
        if let Some(open) = self.open.take() { if open.mark { self.push(open); } }
        self.finish(done);
    }

    /// The FIFO overran: the frame being gathered lost levels, so it and the rest of it are dropped up to the next gap.
    pub fn lose(&mut self) { self.count = 0; self.total = 0; self.open = None; self.skipping = true; }

    fn push(&mut self, level: Level) {
        if self.count < MAX_LEVELS { self.levels[self.count] = level; self.count += 1; }
        self.total += 1;
    }

    fn finish(&mut self, done: &mut impl FnMut(Frame)) {
        let (count, total, skipping) = (self.count, self.total, core::mem::take(&mut self.skipping));
        self.count = 0; self.total = 0;
        if skipping || total == 0 { return; }
        if total > MAX_LEVELS { done(Frame::TooLong(total)); } else { done(Frame::Levels(&self.levels[..count])); }
    }
}
