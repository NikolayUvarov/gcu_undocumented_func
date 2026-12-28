//! 16-bit sound of one channel or two into FLAC (RFC 9639), a block at a time as it comes (269-APP-0272), for `rec`. Each
//! block is written the shortest of a few ways: a constant, one of the fixed predictors, linear prediction, or as it is;
//! two channels as they are, or one of them or their middle with their difference. The stream keeps to the streamable
//! subset (section 7). What is written is checked by `mind::flac` in tests/flacenc_host.rs.
use crate::flac::{crc16, crc8};
use crate::md5::Md5;
use alloc::vec::Vec;

/// Frames of a block; only a stream's last has fewer.
pub const BLOCK: usize = 4096;
/// The most bytes a block takes: two channels as they are, one of them the difference and so of 17 bits, and what is
/// around them.
pub const LONGEST: usize = BLOCK * 33 / 8 + 32;
/// Bytes of `head`: the marker and STREAMINFO.
pub const HEADER: usize = 42;
/// The orders tried of linear prediction, and the bits of its coefficients, their sign included.
const ORDERS: [usize; 2] = [4, 8];
const MOST_ORDER: usize = 8;
const PRECISION: u32 = 14;
/// The residual is cut in 2^this parts at most, each with its own Rice parameter, and the largest such parameter.
const MOST_PARTS: u32 = 6;
const MOST_RICE: u32 = 14;

/// What a stream's head says that is known only at its end; all zero: not known (yet).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Whole { pub frames: u64, pub shortest: u32, pub longest: u32, pub md5: [u8; 16] }

/// The stream's first bytes; written again at its end, when what is known then is known.
pub fn head(rate: u32, channels: u16, whole: &Whole) -> [u8; HEADER] {
    let mut h = [0; HEADER];
    h[..8].copy_from_slice(&[b'f', b'L', b'a', b'C', 0x80, 0, 0, 34]);
    for at in [8, 10] { h[at..at + 2].copy_from_slice(&(BLOCK as u16).to_be_bytes()); }
    h[12..15].copy_from_slice(&whole.shortest.to_be_bytes()[1..]);
    h[15..18].copy_from_slice(&whole.longest.to_be_bytes()[1..]);
    let packed = (rate as u64) << 44 | (channels as u64 - 1) << 41 | 15 << 36 | whole.frames & ((1 << 36) - 1);
    h[18..26].copy_from_slice(&packed.to_be_bytes());
    h[26..].copy_from_slice(&whole.md5);
    h
}

/// What was written so far: put back, it takes back the blocks since, when their bytes went nowhere.
#[derive(Clone, Default)]
pub struct Count { blocks: u64, frames: u64, shortest: u32, longest: u32, md5: Md5 }

pub struct Encoder {
    rate: u32, channels: usize, pub count: Count,
    // The channels, and their middle and difference; a residual being tried and the best one of each channel.
    sound: [Vec<i32>; 4], tried: Vec<i32>, best: [Vec<i32>; 2], window: Vec<i32>,
}

/// How a channel of a block is written: its bits at most, its predictor, and the parts of its residual.
#[derive(Clone, Copy)]
struct Plan { bits: u64, kind: Kind, parts: Parts }

#[derive(Clone, Copy)]
enum Kind { Constant, Verbatim, Fixed(usize), Linear { order: usize, shift: u32, by: [i32; MOST_ORDER] } }

#[derive(Clone, Copy)]
struct Parts { order: u32, rice: [u8; 1 << MOST_PARTS] }

impl Encoder {
    pub fn new(rate: u32, channels: u16) -> Self {
        Self { rate, channels: channels.clamp(1, 2) as usize, count: Count::default(), sound: Default::default(), tried: Vec::new(), best: Default::default(), window: Vec::new() }
    }

    /// The stream's head as it is known now.
    pub fn whole(&self) -> [u8; HEADER] {
        let Count { frames, shortest, longest, md5, .. } = self.count.clone();
        head(self.rate, self.channels as u16, &Whole { frames, shortest, longest, md5: md5.finish() })
    }

    /// `samples`, interleaved, as the stream's next bytes: `BLOCK` frames, or fewer if the stream ends with them.
    pub fn block(&mut self, samples: &[i16], out: &mut Vec<u8>) {
        let n = samples.len() / self.channels;
        if n == 0 || n > BLOCK { return; }
        for sample in &samples[..n * self.channels] { self.count.md5.update(&sample.to_le_bytes()); }
        for (c, channel) in self.sound.iter_mut().enumerate().take(self.channels) { channel.clear(); channel.extend(samples[c..].iter().step_by(self.channels).take(n).map(|&s| s as i32)); }
        let (assignment, pair) = if self.channels == 2 { self.pair() } else { (0, [(0, 16), (0, 0)]) };
        let begins = out.len();
        self.frame_head(n, assignment, out);
        let mut bits = Bits { out, held: 0, count: 0 };
        for (slot, &(from, width)) in pair.iter().enumerate().take(self.channels) {
            let sound = &self.sound[from];
            let plan = plan(sound, width, &mut self.tried, &mut self.best[slot], &mut self.window);
            write(&plan, sound, &self.best[slot], width, &mut bits);
        }
        bits.fill();
        let check = crc16(&out[begins..]);
        out.extend_from_slice(&check.to_be_bytes());
        let size = (out.len() - begins) as u32;
        let count = &mut self.count;
        count.shortest = if count.blocks == 0 { size } else { count.shortest.min(size) };
        (count.blocks, count.frames, count.longest) = (count.blocks + 1, count.frames + n as u64, count.longest.max(size));
    }

    // Which two of left, right, middle and difference stand for the two channels, by how much each changes: the
    // assignment's code, and each one's place and width in bits.
    fn pair(&mut self) -> (u8, [(usize, u32); 2]) {
        let [left, right, middle, side] = &mut self.sound;
        middle.clear();
        side.clear();
        for (&l, &r) in left.iter().zip(right.iter()) { middle.push((l + r) >> 1); side.push(l - r); }
        let turns = |sound: &[i32]| sound.windows(3).map(|w| (w[2] - 2 * w[1] + w[0]).unsigned_abs() as u64).sum::<u64>();
        let [l, r, m, s] = [turns(left), turns(right), turns(middle), turns(side)];
        let ways = [(l + r, 1, [(0, 16), (1, 16)]), (l + s, 8, [(0, 16), (3, 17)]), (s + r, 9, [(3, 17), (1, 16)]), (m + s, 10, [(2, 16), (3, 17)])];
        let best = ways.iter().fold(&ways[0], |best, way| if way.0 < best.0 { way } else { best });
        (best.1, best.2)
    }

    fn frame_head(&self, n: usize, assignment: u8, out: &mut Vec<u8>) {
        let begins = out.len();
        let rate = match self.rate { 88_200 => 1, 176_400 => 2, 192_000 => 3, 8_000 => 4, 16_000 => 5, 22_050 => 6, 24_000 => 7, 32_000 => 8, 44_100 => 9, 48_000 => 10, 96_000 => 11, _ => 0 };
        out.extend_from_slice(&[0xFF, 0xF8, if n == BLOCK { 0xC0 } else { 0x70 } | rate, assignment << 4 | 4 << 1]);
        coded(self.count.blocks, out);
        if n != BLOCK { out.extend_from_slice(&(n as u16 - 1).to_be_bytes()); }
        let check = crc8(&out[begins..]);
        out.push(check);
    }
}

// The block's number as UTF-8 codes a character, up to 36 bits.
fn coded(number: u64, out: &mut Vec<u8>) {
    if number < 0x80 { out.push(number as u8); return; }
    let more = (1..6).find(|&more| number < 1 << (6 * more + 6 - more)).unwrap_or(6);
    out.push((0xFF00u32 >> (more + 1)) as u8 | (number >> (6 * more)) as u8);
    for i in (0..more).rev() { out.push(0x80 | (number >> (6 * i)) as u8 & 0x3F); }
}

// The shortest way to write `sound`, its residual in `best`.
fn plan(sound: &[i32], width: u32, tried: &mut Vec<i32>, best: &mut Vec<i32>, window: &mut Vec<i32>) -> Plan {
    let none = Parts { order: 0, rice: [0; 1 << MOST_PARTS] };
    if sound.iter().all(|&s| s == sound[0]) { return Plan { bits: width as u64, kind: Kind::Constant, parts: none }; }
    let mut plan = Plan { bits: sound.len() as u64 * width as u64, kind: Kind::Verbatim, parts: none };
    // Of the fixed predictors only the one with the least residual is measured in bits.
    let (mut least, mut chosen) = (u64::MAX, 0);
    for order in 0..=4.min(sound.len() - 1) {
        let sum = (order.max(4).min(sound.len())..sound.len()).map(|i| fixed(sound, i, order).unsigned_abs() as u64).sum();
        if sum < least { (least, chosen) = (sum, order); }
    }
    tried.clear();
    tried.extend((chosen..sound.len()).map(|i| fixed(sound, i, chosen)));
    let mut take = |tried: &mut Vec<i32>, order: usize, more: u64, kind: Kind| {
        let (parts, bits) = split(tried, sound.len(), order);
        let bits = bits + order as u64 * width as u64 + more;
        if bits < plan.bits { plan = Plan { bits, kind, parts }; core::mem::swap(tried, best); }
    };
    take(tried, chosen, 0, Kind::Fixed(chosen));
    if sound.len() > 4 * MOST_ORDER {
        let like = likeness(sound, window);
        for order in ORDERS {
            let Some((by, shift)) = coefficients(&like, order) else { continue };
            if !predict(sound, &by[..order], shift, tried) { continue; }
            take(tried, order, 9 + order as u64 * PRECISION as u64, Kind::Linear { order, shift, by });
        }
    }
    plan
}

fn fixed(s: &[i32], i: usize, order: usize) -> i32 {
    match order {
        0 => s[i],
        1 => s[i] - s[i - 1],
        2 => s[i] - 2 * s[i - 1] + s[i - 2],
        3 => s[i] - 3 * s[i - 1] + 3 * s[i - 2] - s[i - 3],
        _ => s[i] - 4 * s[i - 1] + 6 * s[i - 2] - 4 * s[i - 3] + s[i - 4],
    }
}

// How the residual is best cut, and the bits that takes at most; `n`: the block's samples, `order` of them not in it.
fn split(residual: &[i32], n: usize, order: usize) -> (Parts, u64) {
    let most = (0..=MOST_PARTS).rev().find(|&p| n % (1 << p) == 0 && n >> p > order).unwrap_or(0);
    let mut sums = [0u64; 1 << MOST_PARTS];
    let mut at = 0;
    for (part, sum) in sums.iter_mut().enumerate().take(1 << most) {
        let count = (n >> most) - if part == 0 { order } else { 0 };
        *sum = residual[at..at + count].iter().map(|&r| folded(r) as u64).sum();
        at += count;
    }
    let mut best = (Parts { order: 0, rice: [0; 1 << MOST_PARTS] }, u64::MAX);
    for cut in (0..=most).rev() {
        let (mut rice, mut bits) = ([0; 1 << MOST_PARTS], 6);
        for part in 0..1usize << cut {
            let count = ((n >> cut) - if part == 0 { order } else { 0 }) as u64;
            // The sum of the quotients is at most the quotient of the sum.
            let cost = |k: u32| count * (k as u64 + 1) + (sums[part] >> k);
            let k = (0..=MOST_RICE).fold(0, |best, k| if cost(k) < cost(best) { k } else { best });
            rice[part] = k as u8;
            bits += 4 + cost(k);
        }
        if bits < best.1 { best = (Parts { order: cut, rice }, bits); }
        for part in 0..1usize << cut >> 1 { sums[part] = sums[part * 2] + sums[part * 2 + 1]; }
    }
    best
}

fn folded(r: i32) -> u32 { (r << 1 ^ r >> 31) as u32 }

// The likeness of the sound with itself 0 to MOST_ORDER samples on, its ends faded out (Welch's window).
fn likeness(sound: &[i32], window: &mut Vec<i32>) -> [f64; MOST_ORDER + 1] {
    let n = sound.len() as i64;
    window.clear();
    // 17 bits by 15, kept to 23: 4096 products of two such fit in 58 bits.
    window.extend(sound.iter().zip(0i64..).map(|(&s, i)| { let from = 2 * i + 1 - n; ((s as i64 * (32_767 - 32_767 * from * from / (n * n))) >> 9) as i32 }));
    core::array::from_fn(|lag| window[lag..].iter().zip(window.iter()).map(|(&a, &b)| a as i64 * b as i64).sum::<i64>() as f64)
}

// The predictor of `order` for that likeness (Levinson and Durbin), in whole numbers over 2^shift.
fn coefficients(like: &[f64; MOST_ORDER + 1], order: usize) -> Option<([i32; MOST_ORDER], u32)> {
    let (mut by, mut error) = ([0f64; MOST_ORDER], like[0]);
    for i in 0..order {
        if error <= 0.0 { return None; }
        let next = (like[i + 1] - (0..i).map(|j| by[j] * like[i - j]).sum::<f64>()) / error;
        let before = by;
        for j in 0..i { by[j] = before[j] - next * before[i - 1 - j]; }
        by[i] = next;
        error *= 1.0 - next * next;
    }
    let largest = by[..order].iter().fold(0f64, |most, &c| if c < 0.0 { most.max(-c) } else { most.max(c) });
    let limit = (1i32 << (PRECISION - 1)) - 1;
    let shift = (0..=15).rev().find(|&shift| largest * (1u32 << shift) as f64 <= limit as f64)?;
    // What rounding one takes away is given to the next.
    let (mut whole, mut over) = ([0; MOST_ORDER], 0f64);
    for (to, &c) in whole.iter_mut().zip(&by[..order]) {
        over += c * (1u32 << shift) as f64;
        *to = (if over < 0.0 { over - 0.5 } else { over + 0.5 } as i32).clamp(-limit, limit);
        over -= *to as f64;
    }
    Some((whole, shift))
}

// What is left of the sound after the prediction; false when it does not fit.
fn predict(sound: &[i32], by: &[i32], shift: u32, residual: &mut Vec<i32>) -> bool {
    residual.clear();
    for at in by.len()..sound.len() {
        let sum: i64 = by.iter().zip(sound[at - by.len()..at].iter().rev()).map(|(&c, &s)| c as i64 * s as i64).sum();
        let left = sound[at] as i64 - (sum >> shift);
        if left.unsigned_abs() >= 1 << 30 { return false; }
        residual.push(left as i32);
    }
    true
}

fn write(plan: &Plan, sound: &[i32], residual: &[i32], width: u32, bits: &mut Bits) {
    let (code, order) = match plan.kind { Kind::Constant => (0, 1), Kind::Verbatim => (1, sound.len()), Kind::Fixed(order) => (8 + order as u32, order), Kind::Linear { order, .. } => (31 + order as u32, order) };
    bits.push(code << 1, 8);
    for &sample in &sound[..order] { bits.push(sample as u32, width); }
    if let Kind::Linear { order, shift, by } = plan.kind {
        bits.push(PRECISION - 1, 4);
        bits.push(shift, 5);
        for &c in &by[..order] { bits.push(c as u32, PRECISION); }
    }
    if matches!(plan.kind, Kind::Constant | Kind::Verbatim) { return; }
    bits.push(plan.parts.order, 6); // the coding of 4-bit parameters is 0
    let mut at = 0;
    for part in 0..1usize << plan.parts.order {
        let (k, count) = (plan.parts.rice[part] as u32, (sound.len() >> plan.parts.order) - if part == 0 { order } else { 0 });
        bits.push(k, 4);
        for &r in &residual[at..at + count] {
            let value = folded(r);
            for _ in 0..(value >> k) / 32 { bits.push(0, 32); }
            bits.push(0, (value >> k) % 32);
            bits.push(1 << k | value & ((1 << k) - 1), k + 1);
        }
        at += count;
    }
}

// Bits written most significant first.
struct Bits<'a> { out: &'a mut Vec<u8>, held: u64, count: u32 }

impl Bits<'_> {
    // The low `count` bits of `value`, 32 at most.
    fn push(&mut self, value: u32, count: u32) {
        self.held = self.held << count | value as u64 & ((1u64 << count) - 1);
        self.count += count;
        while self.count >= 8 { self.count -= 8; self.out.push((self.held >> self.count) as u8); }
    }
    fn fill(&mut self) { if self.count > 0 { self.push(0, 8 - self.count); } }
}
