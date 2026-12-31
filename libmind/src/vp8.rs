//! WebP's usual pictures, a key frame of VP8 (RFC 6386; 000-APP-0391), a row at a time: squares of 16 by 16 dots, each
//! foretold from the dots around it and mended by its coefficients, and their edges smoothed when a row of squares is done.
//! Two rows of squares are held. No system calls: host-tested in tests/webp_host.rs.
use crate::vp8_tables::{CHANCES, CHANGES, FIRST, MODES, OTHERS};
use crate::vp8l::many;
use alloc::vec::Vec;

pub type Error = &'static str;

const SHORT: Error = "a WebP cut short";
const DAMAGED: Error = "a damaged WebP";
/// Where a square's dots are made: a row of those above it, a column of those on its left, and so far from row to row.
const WORK: usize = 32;
const DOTS: usize = WORK + 1;

/// Yes or no, each with its own chance (section 7). After the end come zeros, and it is known that they did.
#[derive(Clone)]
struct Chances<'a> { data: &'a [u8], at: usize, value: u64, count: i32, range: u32, short: bool }

impl<'a> Chances<'a> {
    fn new(data: &'a [u8]) -> Self { Self { data, at: 0, value: 0, count: -8, range: 255, short: false } }

    #[cold]
    fn fill(&mut self) {
        while let (true, Some(&byte)) = (self.count <= 40, self.data.get(self.at)) { (self.value, self.at, self.count) = (self.value << 8 | u64::from(byte), self.at + 1, self.count + 8); }
        if self.count < 0 { (self.value, self.count, self.short) = (self.value << 8, self.count + 8, true); }
    }
    #[inline(always)]
    fn bit(&mut self, chance: u8) -> bool {
        if self.count < 0 { self.fill(); }
        let split = 1 + ((self.range - 1) * u32::from(chance) >> 8);
        let below = u64::from(split) << self.count;
        let one = self.value >= below;
        if one { (self.range, self.value) = (self.range - split, self.value - below); } else { self.range = split; }
        let more = self.range.leading_zeros() - 24;
        (self.range, self.count) = (self.range << more, self.count - more as i32);
        one
    }
    fn flag(&mut self) -> bool { self.bit(128) }
    fn number(&mut self, bits: u32) -> i32 { (0..bits).fold(0, |value, _| value << 1 | i32::from(self.flag())) }
    /// A number and its sign, if there is one: 0 if not.
    fn change(&mut self, bits: u32) -> i32 {
        if !self.flag() { return 0; }
        let value = self.number(bits);
        if self.flag() { -value } else { value }
    }
    fn whole(&self) -> Result<(), Error> { if self.short { Err(SHORT) } else { Ok(()) } }
}

/// How the edges of a square are smoothed: the limits of what is smoothed within a side and across an edge, from which step
/// on an edge is one of the picture itself; none: not at all. `within`: the edges in it too.
#[derive(Clone, Copy, Default)]
struct Smooth { side: i32, edge: i32, step: i32, within: bool }

/// What is known above a square: how its lowest squares of 4 by 4 were foretold, which had coefficients (a bit each for four
/// of luma, two each of both colours, and the one of the means), and the dots before they were smoothed.
#[derive(Clone, Default)]
struct Above { ways: [u8; 4], full: u16, luma: [u8; 16], colour: [[u8; 8]; 2] }

/// A picture, read row by row.
pub struct Lossy<'a> {
    pub width: usize, pub height: usize, /** In squares. */ across: usize, down: usize,
    head: Chances<'a>, parts: Vec<Chances<'a>>,
    /** The chances of the kinds of squares, of one without coefficients, and those of coefficients. */ kinds: Option<[u8; 3]>, empty: Option<u8>, chances: [[[[u8; 11]; 3]; 8]; 4],
    /** Of each kind: what the coefficients of luma, of the means and of colours are multiplied by, and how it is smoothed, foretold whole or in parts. */ factors: [[[i32; 2]; 3]; 4], smooth: [[Option<Smooth>; 2]; 4], simple: bool,
    above: Vec<Above>, smoothed: Vec<Option<Smooth>>,
    /** Luma and both colours of the last two rows of squares. */ planes: [Vec<u8>; 3], /** How many rows of squares were read, and of dots given. */ read: usize, y: usize,
    sums: [Vec<u16>; 2], line: Vec<u32>,
}

/// The size a picture's bytes begin with.
pub fn size(data: &[u8]) -> Option<(usize, usize)> {
    let &[a, _, _, 0x9D, 1, 0x2A, w0, w1, h0, h1, ..] = data else { return None };
    (a & 1 == 0).then(|| [[w0, w1], [h0, h1]].map(|side| usize::from(u16::from_le_bytes(side) & 0x3FFF))).map(|[w, h]| (w, h))
}

impl<'a> Lossy<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, Error> {
        let (width, height) = size(data).ok_or(DAMAGED)?;
        if width == 0 || height == 0 || data[0] >> 1 & 7 > 3 { return Err(DAMAGED); }
        let first = usize::from(data[0] >> 5) | usize::from(data[1]) << 3 | usize::from(data[2]) << 11;
        let (first, rest) = data[10..].split_at_checked(first).ok_or(SHORT)?;
        let mut head = Chances::new(first);
        // The colours' space, and whether dots may be more than white: they are cut all the same.
        head.number(2);
        let (mut kinds, mut absolute, mut kinds_factor, mut kinds_level) = (None, false, [0; 4], [0; 4]);
        if head.flag() {
            let (told, changed) = (head.flag(), head.flag());
            if changed {
                absolute = head.flag();
                for one in &mut kinds_factor { *one = head.change(7); }
                for one in &mut kinds_level { *one = head.change(6); }
            }
            if told { kinds = Some([0; 3].map(|_| if head.flag() { head.number(8) as u8 } else { 255 })); }
        }
        let (simple, level, sharp) = (head.flag(), head.number(6), head.number(3));
        // By what the level changes for a picture that stands alone, and for squares foretold in parts.
        let (mut alone, mut parted) = (0, 0);
        if head.flag() && head.flag() {
            let [first, .., in_parts, _, _, _] = [0; 8].map(|_| head.change(6));
            (alone, parted) = (first, in_parts);
        }
        let count = 1usize << head.number(2);
        let base = head.number(7);
        let [luma, means, means_others, colours, colours_others] = [0; 5].map(|_| head.change(4));
        let of = |table: &[u16; 128], number: i32, most: i32| i32::from(table[number.clamp(0, most) as usize]);
        let factors = kinds_factor.map(|own| {
            let base = if absolute { own } else { base + own };
            [[of(&FIRST, base + luma, 127), of(&OTHERS, base, 127)], [2 * of(&FIRST, base + means, 127), (of(&OTHERS, base + means_others, 127) * 155 / 100).max(8)], [of(&FIRST, base + colours, 117), of(&OTHERS, base + colours_others, 127)]]
        });
        let smooth = kinds_level.map(|own| [0, parted].map(|more| {
            let level = (own + alone + more + if absolute { 0 } else { level }).clamp(0, 63);
            let side = match sharp { 0 => level, 1..=4 => (level >> 1).min(9 - sharp), _ => (level >> 2).min(9 - sharp) }.max(1);
            (level > 0).then_some(Smooth { side, edge: 2 * level + side, step: match level { 40.. => 2, 15.. => 1, _ => 0 }, within: false })
        }));
        let smooth = if level == 0 { [[None; 2]; 4] } else { smooth };
        // Whether what follows changes the chances of the pictures after this one: there are none.
        head.flag();
        let mut chances = CHANCES;
        for (chance, &change) in chances.as_flattened_mut().as_flattened_mut().as_flattened_mut().iter_mut().zip(CHANGES.as_flattened().as_flattened().as_flattened()) { if head.bit(change) { *chance = head.number(8) as u8; } }
        let empty = if head.flag() { Some(head.number(8) as u8) } else { None };
        head.whole()?;
        let (sizes, mut rest) = rest.split_at_checked(3 * (count - 1)).ok_or(SHORT)?;
        let mut parts = Vec::with_capacity(count);
        for size in sizes.chunks_exact(3) {
            let (part, behind) = rest.split_at((usize::from(size[0]) | usize::from(size[1]) << 8 | usize::from(size[2]) << 16).min(rest.len()));
            parts.push(Chances::new(part));
            rest = behind;
        }
        parts.push(Chances::new(rest));
        let (across, down, half) = (width.div_ceil(16), height.div_ceil(16), width.div_ceil(2));
        Ok(Self {
            width, height, across, down, head, parts, kinds, empty, chances, factors, smooth, simple,
            above: many(across, Above::default())?, smoothed: many(across, None)?, planes: [many(across * 512, 0)?, many(across * 128, 0)?, many(across * 128, 0)?], read: 0, y: 0,
            sums: [many(half, 0)?, many(half, 0)?], line: many(width, 0)?,
        })
    }

    /// The next row, 0xFFRRGGBB; there are no more after the last.
    pub fn row(&mut self) -> Result<&[u32], Error> {
        if self.y >= self.height { return Err(DAMAGED); }
        // The lowest rows of a square may still be smoothed with the square below it, whose colours they need too.
        while self.read < self.down && self.y + 8 >= self.read * 16 { self.squares()?; }
        // The row and the one of the colours it is nearest to, then the next nearest, in the planes.
        let y = self.y;
        let near = y / 2;
        let far = if y % 2 == 0 { near.saturating_sub(1) } else { (near + 1).min((self.height - 1) / 2) };
        for (sums, plane) in self.sums.iter_mut().zip(&self.planes[1..]) {
            let half = sums.len();
            let row = |y: usize| &plane[(y + 16 - self.read * 8) * self.across * 8..][..half];
            for ((sum, &near), &far) in sums.iter_mut().zip(row(near)).zip(row(far)) { *sum = 3 * u16::from(near) + u16::from(far); }
        }
        let luma = &self.planes[0][(y + 32 - self.read * 16) * self.across * 16..][..self.width];
        let [blue, red] = &self.sums;
        let last = blue.len() - 1;
        let mix = |sums: &[u16], near: usize, far: usize| (3 * i32::from(sums[near]) + i32::from(sums[far]) + 8) >> 4;
        for (at, (dots, luma)) in self.line.chunks_mut(2).zip(luma.chunks(2)).enumerate() {
            for ((dot, &luma), far) in dots.iter_mut().zip(luma).zip([at.saturating_sub(1), (at + 1).min(last)]) { *dot = colour(luma.into(), mix(blue, at, far), mix(red, at, far)); }
        }
        self.y += 1;
        Ok(&self.line)
    }

    /// The next row of squares.
    fn squares(&mut self) -> Result<(), Error> {
        let (row, across) = (self.read, self.across);
        for (plane, half) in self.planes.iter_mut().zip([across * 256, across * 64, across * 64]) { plane.copy_within(half.., 0); }
        let count = self.parts.len();
        let (head, part) = (&mut self.head, &mut self.parts[row % count]);
        let (mut ways_left, mut full_left) = ([0u8; 4], 0u16);
        let mut luma = [127u8; WORK * 17];
        let mut colours = [[127u8; WORK * 9]; 2];
        // On the left of a row lies 129, above the picture 127.
        for work in core::iter::once(&mut luma[..]).chain(colours.iter_mut().map(|work| &mut work[..])) { for y in usize::from(row == 0)..work.len() / WORK { work[y * WORK] = 129; } }
        for x in 0..across {
            let next: [u8; 4] = match self.above.get(x + 1) { Some(next) => [next.luma[0], next.luma[1], next.luma[2], next.luma[3]], None => [self.above[x].luma[15]; 4] };
            let above = &mut self.above[x];
            let kind = self.kinds.map_or(0, |[first, low, high]| if head.bit(first) { 2 + usize::from(head.bit(high)) } else { usize::from(head.bit(low)) });
            let empty = self.empty.is_some_and(|chance| head.bit(chance));
            // How the whole square is foretold, or each of its parts.
            let mut ways = [0u8; 16];
            let whole = if head.bit(145) { Some(if head.bit(156) { 2 + u8::from(head.bit(128)) } else { u8::from(head.bit(163)) }) } else { None };
            match whole {
                Some(way) => { let way = [0, 2, 3, 1][way as usize]; (above.ways, ways_left) = ([way; 4], [way; 4]); }
                None => for (i, way) in ways.iter_mut().enumerate() {
                    let (over, left) = (&mut above.ways[i & 3], &mut ways_left[i >> 2]);
                    *way = way_of(head, &MODES[*over as usize][*left as usize]);
                    (*over, *left) = (*way, *way);
                },
            }
            let colour = if !head.bit(142) { 0 } else if !head.bit(114) { 1 } else { 2 + u8::from(head.bit(183)) };
            // Up to which place each of the 24 parts has coefficients.
            let (mut numbers, mut ends) = ([[0i16; 16]; 24], [0usize; 24]);
            let mut some = false;
            if empty {
                let kept = if whole.is_some() { 0 } else { 1 << 8 };
                (above.full, full_left) = (above.full & kept, full_left & kept);
            } else {
                let factors = &self.factors[kind];
                let mut read = |chances: &[[[u8; 11]; 3]; 8], of: &[i32; 2], first: usize, up: u32, left: u32, to: &mut [i16; 16]| {
                    let end = coefficients(part, chances, usize::from((above.full >> up & 1) + (full_left >> left & 1)), first, of, to);
                    let full = u16::from(end > first);
                    (above.full, full_left) = (above.full & !(1 << up) | full << up, full_left & !(1 << left) | full << left);
                    some |= end > first;
                    end
                };
                let (mut first, mut chances) = (0, &self.chances[3]);
                if whole.is_some() {
                    let mut means = [0; 16];
                    if read(&self.chances[1], &factors[1], 0, 8, 8, &mut means) > 0 { for (to, mean) in numbers.iter_mut().zip(means_of(&means)) { to[0] = mean; } }
                    (first, chances) = (1, &self.chances[0]);
                }
                for i in 0..16 { ends[i] = read(chances, &factors[0], first, i as u32 & 3, i as u32 >> 2, &mut numbers[i]); }
                for i in 0..8u32 { ends[16 + i as usize] = read(&self.chances[2], &factors[2], 0, 4 + (i >> 2) * 2 + (i & 1), 4 + (i >> 1), &mut numbers[16 + i as usize]); }
            }
            // The dots above it, and those above and to the right.
            if row > 0 {
                luma[1..17].copy_from_slice(&above.luma);
                luma[17..21].copy_from_slice(&next);
                for (work, above) in colours.iter_mut().zip(&above.colour) { work[1..9].copy_from_slice(above); }
            }
            // The parts on its right edge have the same there.
            for y in [4, 8, 12] { luma.copy_within(17..21, y * WORK + 17); }
            if let Some(way) = whole { foretell(&mut luma, 16, way, row > 0, x > 0); }
            for (i, &way) in ways.iter().enumerate() {
                let at = DOTS + (i >> 2) * 4 * WORK + (i & 3) * 4;
                if whole.is_none() { foretell_part(&mut luma, at, way); }
                mend(&mut luma, at, &numbers[i], ends[i]);
            }
            for (work, first) in colours.iter_mut().zip([16, 20]) {
                foretell(work, 8, colour, row > 0, x > 0);
                for i in 0..4 { mend(work, DOTS + (i >> 1) * 4 * WORK + (i & 1) * 4, &numbers[first + i], ends[first + i]); }
            }
            // They go to the planes, and their edges to the squares after this one.
            for ((work, plane), side) in core::iter::once(&mut luma[..]).chain(colours.iter_mut().map(|work| &mut work[..])).zip(&mut self.planes).zip([16, 8, 8]) {
                for (y, from) in work.chunks_exact_mut(WORK).enumerate() {
                    if y > 0 { plane[(side + y - 1) * across * side + x * side..][..side].copy_from_slice(&from[1..=side]); }
                    from[0] = from[side];
                }
            }
            above.luma.copy_from_slice(&luma[WORK * 16 + 1..][..16]);
            for (above, work) in above.colour.iter_mut().zip(&colours) { above.copy_from_slice(&work[WORK * 8 + 1..][..8]); }
            self.smoothed[x] = self.smooth[kind][usize::from(whole.is_none())].map(|how| Smooth { within: whole.is_none() || some, ..how });
        }
        head.whole()?;
        part.whole()?;
        for (x, how) in self.smoothed.iter().enumerate() {
            let Some(how) = how else { continue };
            for (plane, side) in self.planes.iter_mut().zip([16, 8, 8]) {
                if self.simple && side == 8 { continue; }
                smooth(plane, across * side, (side * across + x) * side, side, *how, self.simple, x > 0, row > 0);
            }
        }
        self.read += 1;
        Ok(())
    }
}

/// How a part is foretold: by a tree of yes and no.
fn way_of(head: &mut Chances, chances: &[u8; 9]) -> u8 {
    // Where to go on, or what it is, the number less one.
    const TREE: [[i8; 2]; 9] = [[-1, 1], [-2, 2], [-3, 3], [4, 6], [-4, 5], [-6, -7], [-5, 7], [-8, 8], [-9, -10]];
    let mut at = 0i8;
    loop {
        at = TREE[at as usize][usize::from(head.bit(chances[at as usize]))];
        if at < 0 { return (-1 - at) as u8; }
    }
}

/// The coefficients of a part from `first` on, each multiplied; returns the place after the last one.
fn coefficients(part: &mut Chances, chances: &[[[u8; 11]; 3]; 8], around: usize, first: usize, factors: &[i32; 2], to: &mut [i16; 16]) -> usize {
    const BANDS: [u8; 16] = [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7];
    const ORDER: [u8; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
    const LARGE: [&[u8]; 4] = [&[173, 148, 140], &[176, 155, 140, 135], &[180, 157, 141, 134, 130], &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129]];
    let of = |at: usize, before: usize| &chances[BANDS[at] as usize][before];
    let (mut at, mut by) = (first, of(first, around));
    while part.bit(by[0]) {
        // After a zero there is always one more.
        while !part.bit(by[1]) {
            at += 1;
            if at == 16 { return 16; }
            by = of(at, 0);
        }
        let value = if !part.bit(by[2]) { 1 } else if !part.bit(by[3]) {
            if !part.bit(by[4]) { 2 } else { 3 + i32::from(part.bit(by[5])) }
        } else if !part.bit(by[6]) {
            if !part.bit(by[7]) { 5 + i32::from(part.bit(159)) } else { 7 + 2 * i32::from(part.bit(165)) + i32::from(part.bit(145)) }
        } else {
            let high = usize::from(part.bit(by[8]));
            let kind = 2 * high + usize::from(part.bit(by[9 + high]));
            3 + (8 << kind) + LARGE[kind].iter().fold(0, |value, &chance| 2 * value + i32::from(part.bit(chance)))
        };
        let signed = if part.flag() { -value } else { value };
        to[ORDER[at] as usize] = (signed * factors[usize::from(at > 0)]) as i16;
        at += 1;
        if at == 16 { return 16; }
        by = of(at, if value == 1 { 1 } else { 2 });
    }
    at
}

/// The means of the sixteen parts from their own coefficients (section 14.3).
fn means_of(from: &[i16; 16]) -> [i16; 16] {
    let turn = |a: i32, b: i32, c: i32, d: i32| [a + d + b + c, b - c + a - d, a + d - b - c, a - d - b + c];
    let mut half = [0i32; 16];
    for x in 0..4 { for (y, value) in turn(from[x].into(), from[4 + x].into(), from[8 + x].into(), from[12 + x].into()).into_iter().enumerate() { half[4 * y + x] = value as i16 as i32; } }
    let mut to = [0; 16];
    for (row, half) in to.chunks_exact_mut(4).zip(half.chunks_exact(4)) { for (to, value) in row.iter_mut().zip(turn(half[0], half[1], half[2], half[3])) { *to = (value + 3 >> 3) as i16; } }
    to
}

/// Adds what a part's coefficients say to the dots foretold (sections 14.4 and 14.5); all but the first are zero if `end` is 1.
fn mend(work: &mut [u8], at: usize, from: &[i16; 16], end: usize) {
    if end <= 1 {
        let all = i32::from(from[0]) + 4 >> 3;
        if all != 0 { for y in 0..4 { for dot in &mut work[at + y * WORK..][..4] { *dot = (i32::from(*dot) + all).clamp(0, 255) as u8; } } }
        return;
    }
    let turn = |a: i32, b: i32, c: i32, d: i32| {
        let (more, less) = (|value: i32| value + (value * 20091 >> 16), |value: i32| value * 35468 >> 16);
        let (sum, difference, high, low) = (a + c, a - c, more(b) + less(d), less(b) - more(d));
        [sum + high, difference + low, difference - low, sum - high]
    };
    let mut half = [0i32; 16];
    for x in 0..4 { for (y, value) in turn(from[x].into(), from[4 + x].into(), from[8 + x].into(), from[12 + x].into()).into_iter().enumerate() { half[4 * y + x] = value as i16 as i32; } }
    for (y, half) in half.chunks_exact(4).enumerate() {
        for (dot, value) in work[at + y * WORK..][..4].iter_mut().zip(turn(half[0], half[1], half[2], half[3])) { *dot = (i32::from(*dot) + (value + 4 >> 3)).clamp(0, 255) as u8; }
    }
}

/// Foretells a square of so many dots a side: by their mean (0), from above (1), from the left (2), or from the slope (3).
fn foretell(work: &mut [u8], side: usize, way: u8, above: bool, left: bool) {
    let lefts = (1..=side).map(|y| u32::from(work[y * WORK])).sum::<u32>();
    let (over, rows) = work.split_at_mut(WORK);
    let over = &over[..=side];
    let rows = rows.chunks_exact_mut(WORK).take(side);
    match way {
        0 => {
            let bits = side.trailing_zeros();
            let half = side as u32 >> 1;
            let upper = over[1..].iter().map(|&dot| u32::from(dot)).sum::<u32>();
            let mean = match (above, left) { (true, true) => upper + lefts + 2 * half >> (bits + 1), (true, false) => upper + half >> bits, (false, true) => lefts + half >> bits, (false, false) => 128 };
            for row in rows { row[1..=side].fill(mean as u8); }
        }
        1 => for row in rows { row[1..=side].copy_from_slice(&over[1..]); },
        2 => for row in rows { let left = row[0]; row[1..=side].fill(left); },
        _ => for row in rows {
            let slope = i32::from(row[0]) - i32::from(over[0]);
            for (dot, &over) in row[1..=side].iter_mut().zip(&over[1..]) { *dot = (i32::from(over) + slope).clamp(0, 255) as u8; }
        },
    }
}

/// Foretells a part of 4 by 4 dots from those around it (section 12.3).
fn foretell_part(work: &mut [u8], at: usize, way: u8) {
    // From the lowest one on the left round the corner to the eighth above.
    let mut edge = [0u32; 13];
    for (i, dot) in edge.iter_mut().enumerate() { *dot = work[if i < 4 { at + (3 - i) * WORK - 1 } else { at - WORK + i - 5 }].into(); }
    let two = |i: usize| (edge[i] + edge[i + 1] + 1 >> 1) as u8;
    let three = |i: usize| (edge[i - 1] + 2 * edge[i] + edge[i + 1] + 2 >> 2) as u8;
    let (low, lowest) = ((edge[1] + 3 * edge[0] + 2 >> 2) as u8, edge[0] as u8);
    let rows: [[u8; 4]; 4] = match way {
        0 => [[(edge[..4].iter().chain(&edge[5..9]).sum::<u32>() + 4 >> 3) as u8; 4]; 4],
        1 => core::array::from_fn(|y| core::array::from_fn(|x| (edge[3 - y] as i32 + edge[5 + x] as i32 - edge[4] as i32).clamp(0, 255) as u8)),
        2 => [core::array::from_fn(|x| three(5 + x)); 4],
        3 => [[three(3); 4], [three(2); 4], [three(1); 4], [low; 4]],
        4 => core::array::from_fn(|y| core::array::from_fn(|x| if x + y == 6 { (edge[11] + 3 * edge[12] + 2 >> 2) as u8 } else { three(6 + x + y) })),
        5 => core::array::from_fn(|y| core::array::from_fn(|x| three(4 + x - y))),
        6 => [[two(4), two(5), two(6), two(7)], [three(4), three(5), three(6), three(7)], [three(3), two(4), two(5), two(6)], [three(2), three(4), three(5), three(6)]],
        7 => [[two(5), two(6), two(7), two(8)], [three(6), three(7), three(8), three(9)], [two(6), two(7), two(8), three(10)], [three(7), three(8), three(9), three(11)]],
        8 => [[two(3), three(4), three(5), three(6)], [two(2), three(3), two(3), three(4)], [two(1), three(2), two(2), three(3)], [two(0), three(1), two(1), three(2)]],
        _ => [[two(2), three(2), two(1), three(1)], [two(1), three(1), two(0), low], [two(0), low, lowest, lowest], [lowest; 4]],
    };
    for (y, row) in rows.iter().enumerate() { work[at + y * WORK..][..4].copy_from_slice(row); }
}

/// Smooths the edges of a square whose first dot is at `at` of a plane with rows of `row` dots (section 15): the left and the
/// upper one with the squares before it, and those within.
fn smooth(plane: &mut [u8], row: usize, at: usize, side: usize, how: Smooth, simple: bool, left: bool, above: bool) {
    for (there, across, along) in [(left, 1, row), (above, row, 1)] {
        if there { edge(plane, at, across, along, side, Smooth { edge: how.edge + 4, ..how }, simple, true); }
        if how.within { for i in (4..side).step_by(4) { edge(plane, at + i * across, across, along, side, how, simple, false); } }
    }
}

/// One edge: the dots on both sides of it, `across` from one to the next, for each of `count` places along it.
fn edge(plane: &mut [u8], at: usize, across: usize, along: usize, count: usize, how: Smooth, simple: bool, outer: bool) {
    let cut = |value: i32| value.clamp(-128, 127);
    let plane = &mut plane[at - 4 * across..];
    for i in 0..count {
        let place = i * along;
        let seen: [i32; 8] = core::array::from_fn(|k| plane[place + k * across].into());
        let far = |a: usize| (seen[a] - seen[a + 1]).abs();
        if 2 * far(3) + ((seen[2] - seen[5]).abs() >> 1) > how.edge { continue; }
        if !simple && [0, 1, 2, 4, 5, 6].into_iter().any(|a| far(a) > how.side) { continue; }
        let mut put = |k: usize, by: i32| plane[place + k * across] = (cut(seen[k] - 128 + by) + 128) as u8;
        let steep = simple || far(2) > how.step || far(4) > how.step;
        let slope = 3 * (seen[4] - seen[3]);
        if steep || !outer {
            let all = cut(slope + if steep { cut(seen[2] - seen[5]) } else { 0 });
            let (after, before) = (cut(all + 4) >> 3, cut(all + 3) >> 3);
            put(4, -after);
            put(3, before);
            if !steep { let less = after + 1 >> 1; put(5, -less); put(2, less); }
        } else {
            let all = cut(cut(seen[2] - seen[5]) + slope);
            for (k, part) in [(0, 27), (1, 18), (2, 9)] { let by = cut(part * all + 63 >> 7); put(4 + k, -by); put(3 - k, by); }
        }
    }
}

/// The colour of luma and both differences (BT.601, luma from 16 to 235), with 14 bits behind the point.
#[inline(always)]
fn colour(luma: i32, blue: i32, red: i32) -> u32 {
    let part = |value: i32| (value >> 6).clamp(0, 255) as u32;
    let luma = luma * 19077 >> 8;
    let r = part(luma + (red * 26149 >> 8) - 14234);
    let g = part(luma - (blue * 6419 >> 8) - (red * 13320 >> 8) + 8708);
    let b = part(luma + (blue * 33050 >> 8) - 17685);
    0xFF00_0000 | r << 16 | g << 8 | b
}
