//! WebP's lossless pictures, VP8L (RFC 9649, section 3; 000-APP-0391), a row at a time: the dots as they are stored, with
//! codes of their own for each part of the picture and copies of earlier ones, and after them what was done to the dots is
//! undone. Of the stored dots only those a copy may reach are held. No system calls: host-tested in tests/webp_host.rs.
use alloc::vec::Vec;

pub type Error = &'static str;

const SHORT: Error = "a WebP cut short";
const DAMAGED: Error = "a damaged WebP";
const MEMORY: Error = "not enough memory for the picture";
/// How far back a copy may reach, and how many dots it may take.
const REACH: usize = 1 << 20;
const COPY: usize = 4096;
/// The first bits of a code that are looked up at once, and the most entries all tables of a picture have.
const FIRST: u32 = 8;
const ENTRIES: usize = 1 << 23;
/// Codes for the lengths and the distances of copies.
const LENGTHS: usize = 24;
const DISTANCES: usize = 40;
const BLACK: u32 = 0xFF00_0000;

/// So many of one value.
pub fn many<T: Clone>(count: usize, value: T) -> Result<Vec<T>, Error> {
    let mut all = Vec::new();
    all.try_reserve_exact(count).map_err(|_| MEMORY)?;
    all.resize(count, value);
    Ok(all)
}

/// Bits, the lowest of a byte first. After the end come zeros, and it is known that they did.
struct Bits<'a> { data: &'a [u8], at: usize, held: u64, count: u32, short: bool }

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self { Self { data, at: 0, held: 0, count: 0, short: false } }

    // So many that 56 are held.
    #[inline(always)]
    fn fill(&mut self) {
        if let Some(eight) = self.data.get(self.at..self.at + 8) {
            self.held |= u64::from_le_bytes([eight[0], eight[1], eight[2], eight[3], eight[4], eight[5], eight[6], eight[7]]) << self.count;
            self.at += (63 - self.count as usize) >> 3;
            self.count |= 56;
        } else { self.fill_last(); }
    }
    #[cold]
    fn fill_last(&mut self) {
        while self.count <= 56 {
            let Some(&byte) = self.data.get(self.at) else { return };
            self.held |= u64::from(byte) << self.count;
            (self.at, self.count) = (self.at + 1, self.count + 8);
        }
    }
    #[inline(always)]
    fn drop(&mut self, count: u32) {
        if count > self.count { (self.held, self.count, self.short) = (0, 0, true); return; }
        self.held >>= count;
        self.count -= count;
    }
    /// Up to 32 of them.
    #[inline(always)]
    fn take(&mut self, count: u32) -> u32 {
        if self.count < count { self.fill(); }
        let value = self.held & ((1 << count) - 1);
        self.drop(count);
        value as u32
    }
    fn flag(&mut self) -> bool { self.take(1) == 1 }
    fn whole(&self) -> Result<(), Error> { if self.short { Err(SHORT) } else { Ok(()) } }
}

/// A code: where its table is, and how many bits are looked up in it at once. An entry has the length of a code in its lowest
/// eight bits and what it stands for above them, or where a table for the bits after the first is.
#[derive(Clone, Copy, Default)]
struct Code { at: u32, first: u32 }

/// From the length of each symbol's code, 0: it has none. All codes together must be just as many as there can be.
fn code(lengths: &[u8], table: &mut Vec<u32>) -> Result<Code, Error> {
    let mut count = [0u32; 16];
    for &length in lengths { count[length as usize] += 1; }
    count[0] = 0;
    let at = table.len() as u32;
    let put = |table: &mut Vec<u32>, more: usize| -> Result<(), Error> {
        if table.len() + more > ENTRIES { return Err("too many codes in a WebP"); }
        table.try_reserve(more).map_err(|_| MEMORY)?;
        table.resize(table.len() + more, 0);
        Ok(())
    };
    match count.iter().sum::<u32>() {
        0 => return Err(DAMAGED),
        // The only one takes no bits.
        1 => { put(table, 1)?; table[at as usize] = (lengths.iter().position(|&length| length > 0).unwrap_or(0) as u32) << 8; return Ok(Code { at, first: 0 }); }
        _ => {}
    }
    if (1..16).map(|length| count[length] << (15 - length)).sum::<u32>() != 1 << 15 { return Err(DAMAGED); }
    let longest = (1..16).rev().find(|&length| count[length] > 0).unwrap_or(1) as u32;
    let first = longest.min(FIRST);
    let mut next = [0u32; 16];
    for length in 1..16 { next[length] = (next[length - 1] + count[length - 1]) << 1; }
    put(table, 1 << first)?;
    // The bits of a code come from its highest, those of the stream from the lowest.
    let codes = |next: &mut [u32; 16], each: &mut dyn FnMut(usize, u32, u32) -> Result<(), Error>| -> Result<(), Error> {
        for (symbol, &length) in lengths.iter().enumerate().filter(|(_, &length)| length > 0) {
            let one = next[length as usize];
            next[length as usize] += 1;
            each(symbol, length.into(), one.reverse_bits() >> (32 - length as u32))?;
        }
        Ok(())
    };
    // The longest code behind each value of the first bits.
    let mut behind = [0u32; 1 << FIRST];
    if longest > first { codes(&mut next.clone(), &mut |_, length, bits| { let most = &mut behind[bits as usize & ((1 << FIRST) - 1)]; *most = length.max(*most); Ok(()) })?; }
    let mut inner = [0u32; 1 << FIRST];
    codes(&mut next, &mut |symbol, length, bits| {
        let (from, step, end) = if length <= first { (at as usize + bits as usize, 1usize << length, at as usize + (1 << first)) } else {
            let root = bits as usize & ((1 << FIRST) - 1);
            let wide = behind[root] - FIRST;
            if inner[root] == 0 {
                inner[root] = table.len() as u32;
                put(table, 1 << wide)?;
                table[at as usize + root] = inner[root] << 8 | behind[root];
            }
            let from = inner[root] as usize;
            (from + (bits >> FIRST) as usize, 1 << (length - FIRST), from + (1 << wide))
        };
        for entry in (from..end).step_by(step) { table[entry] = (symbol as u32) << 8 | length; }
        Ok(())
    })?;
    Ok(Code { at, first })
}

impl Bits<'_> {
    #[inline(always)]
    fn symbol(&mut self, table: &[u32], code: Code) -> usize {
        if self.count < 16 { self.fill(); }
        let mut entry = table[code.at as usize + (self.held & ((1 << code.first) - 1)) as usize];
        let length = entry & 255;
        if length > FIRST { entry = table[(entry >> 8) as usize + ((self.held >> FIRST) & ((1 << (length - FIRST)) - 1)) as usize]; }
        self.drop(entry & 255);
        (entry >> 8) as usize
    }

    /// A number whose size a symbol told: a copy's length or its distance.
    #[inline(always)]
    fn number(&mut self, symbol: usize) -> usize {
        if symbol < 4 { return symbol + 1; }
        let more = (symbol as u32 - 2) >> 1;
        ((2 + (symbol & 1)) << more) + self.take(more) as usize + 1
    }

    /// A code for so many symbols, by the lengths of its parts.
    fn code(&mut self, symbols: usize, table: &mut Vec<u32>) -> Result<Code, Error> {
        const ORDER: [u8; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let mut lengths = [0u8; 256 + LENGTHS + (1 << 11)];
        if self.flag() {
            let (two, wide) = (self.flag(), self.flag());
            lengths[self.take(if wide { 8 } else { 1 }) as usize] = 1;
            if two { lengths[self.take(8) as usize] = 1; }
            if lengths[symbols.min(256)..256].iter().any(|&length| length > 0) { return Err(DAMAGED); }
        } else {
            let mut inner = [0u8; 19];
            let some = 4 + self.take(4) as usize;
            for &at in &ORDER[..some] { inner[at as usize] = self.take(3) as u8; }
            let mut left = symbols;
            if self.flag() { let bits = 2 + 2 * self.take(3); left = 2 + self.take(bits) as usize; }
            if left > symbols { return Err(DAMAGED); }
            let mut own = Vec::new();
            let by = code(&inner, &mut own)?;
            let (mut at, mut last) = (0, 8);
            while at < symbols && left > 0 {
                left -= 1;
                let (length, times) = match self.symbol(&own, by) {
                    0 => (0, 1),
                    one @ 1..=15 => { last = one as u8; (last, 1) }
                    16 => (last, 3 + self.take(2) as usize),
                    17 => (0, 3 + self.take(3) as usize),
                    _ => (0, 11 + self.take(7) as usize),
                };
                lengths.get_mut(at..at + times).filter(|_| at + times <= symbols).ok_or(DAMAGED)?.fill(length);
                at += times;
                self.whole()?;
            }
        }
        self.whole()?;
        code(&lengths[..symbols], table)
    }
}

/// The codes for a part of a picture: green, lengths and kept colours; red; blue; how clear it is; distances.
type Codes = [Code; 5];

/// Dots as they are stored.
struct Stored {
    wide: usize, high: usize,
    /** The tables, the codes of each part, which of them each square has, and how large one is. */ table: Vec<u32>, codes: Vec<Codes>, parts: Vec<u32>, square: u32,
    /** The colours last seen, by a number made of them. */ kept: Vec<u32>, shift: u32,
    /** The dots from the one numbered `from` on, and how many were read. */ dots: Vec<u32>, from: usize, made: usize,
}

impl Stored {
    /// `parts`: parts of it may have codes of their own.
    fn open(bits: &mut Bits, wide: usize, high: usize, parts: bool) -> Result<Self, Error> {
        let (mut kept, mut shift) = (Vec::new(), 0);
        if bits.flag() {
            let size = bits.take(4);
            if !(1..=11).contains(&size) { return Err(DAMAGED); }
            (kept, shift) = (many(1 << size, 0)?, 32 - size);
        }
        let (mut square, mut which, mut count) = (0, Vec::new(), 1);
        // The number of a part's codes; those that no part has are read and forgotten.
        let mut used = Vec::new();
        if parts && bits.flag() {
            square = 2 + bits.take(3);
            which = Self::open(bits, wide.div_ceil(1 << square), high.div_ceil(1 << square), false)?.whole(bits)?;
            for one in &mut which { *one = *one >> 8 & 0xFFFF; count = count.max(*one as usize + 1); }
            used = many(count, u32::MAX)?;
            let mut next = 0;
            for one in &mut which { let new = &mut used[*one as usize]; if *new == u32::MAX { *new = next; next += 1; } *one = *new; }
        }
        let (mut table, mut codes) = (Vec::new(), many(if used.is_empty() { 1 } else { used.iter().filter(|&&one| one != u32::MAX).count() }, Codes::default())?);
        for group in 0..count {
            let before = table.len();
            let mut own = Codes::default();
            for (one, symbols) in own.iter_mut().zip([256 + LENGTHS + kept.len(), 256, 256, 256, DISTANCES]) { *one = bits.code(symbols, &mut table)?; }
            match used.get(group) { None => codes[0] = own, Some(&u32::MAX) => table.truncate(before), Some(&at) => codes[at as usize] = own }
        }
        let all = wide * high;
        let room = if all <= 2 * REACH { all } else { 2 * REACH + wide + COPY };
        Ok(Self { wide, high, table, codes, parts: which, square, kept, shift, dots: many(room, 0)?, from: 0, made: 0 })
    }

    fn whole(mut self, bits: &mut Bits) -> Result<Vec<u32>, Error> {
        // One of so few parts is held whole.
        if self.dots.len() < self.wide * self.high { return Err(DAMAGED); }
        for y in 0..self.high { self.row(bits, y)?; }
        Ok(self.dots)
    }

    /// The row `y`, after all before it.
    fn row(&mut self, bits: &mut Bits, y: usize) -> Result<&[u32], Error> {
        let (start, end) = (y * self.wide, (y + 1) * self.wide);
        // Those that no copy reaches any more make room.
        if end + COPY - self.from > self.dots.len() && self.dots.len() < self.wide * self.high {
            let first = start.min(self.made.saturating_sub(REACH));
            self.dots.copy_within(first - self.from..self.made - self.from, 0);
            self.from = first;
        }
        if self.made < end { self.read(bits, end)?; }
        Ok(&self.dots[start - self.from..end - self.from])
    }

    // Up to the dot `end`, the end of a row, and as far behind it as a copy goes.
    fn read(&mut self, bits: &mut Bits, end: usize) -> Result<(), Error> {
        let Self { wide, high, table, codes, parts, square, kept, shift, dots, from, .. } = self;
        let (wide, all, from, shift) = (*wide, *wide * *high, *from, *shift);
        let across = wide.div_ceil(1 << *square);
        let mask = if parts.is_empty() { usize::MAX } else { (1 << *square) - 1 };
        let (mut made, mut x, y) = (self.made, self.made % wide, self.made / wide);
        let of = |x: usize| if parts.is_empty() { 0 } else { parts[(y >> *square) * across + (x >> *square)] as usize };
        let mut own = &codes[of(x)];
        while made < end {
            if x & mask == 0 { own = &codes[of(x)]; }
            let symbol = bits.symbol(table, own[0]);
            if symbol < 256 {
                let red = bits.symbol(table, own[1]);
                let (blue, seen) = (bits.symbol(table, own[2]), bits.symbol(table, own[3]));
                let dot = (seen << 24 | red << 16 | symbol << 8 | blue) as u32;
                dots[made - from] = dot;
                if !kept.is_empty() { kept[(dot.wrapping_mul(0x1E35_A7BD) >> shift) as usize] = dot; }
                (made, x) = (made + 1, x + 1);
            } else if symbol < 256 + LENGTHS {
                let length = bits.number(symbol - 256);
                let far = bits.symbol(table, own[4]);
                let back = back(bits.number(far), wide);
                if back > made - from || length > all - made { return Err(if bits.short { SHORT } else { DAMAGED }); }
                let at = made - from;
                if back >= length { dots.copy_within(at - back..at - back + length, at); } else { for i in at..at + length { dots[i] = dots[i - back]; } }
                if !kept.is_empty() { for &dot in &dots[at..at + length] { kept[(dot.wrapping_mul(0x1E35_A7BD) >> shift) as usize] = dot; } }
                (made, x) = (made + length, x + length);
                // Behind the row's end the next one begins, whose parts are asked for then.
                if made < end { own = &codes[of(x)]; }
            } else {
                let dot = *kept.get(symbol - 256 - LENGTHS).ok_or(DAMAGED)?;
                dots[made - from] = dot;
                kept[(dot.wrapping_mul(0x1E35_A7BD) >> shift) as usize] = dot;
                (made, x) = (made + 1, x + 1);
            }
        }
        self.made = made;
        bits.whole()
    }
}

/// How many dots back a copy's distance is: the first ones tell of the dots around, two to a byte, up to 7 rows above and 8
/// columns aside.
fn back(distance: usize, wide: usize) -> usize {
    // Of each the rows above in the upper half, 8 less the columns to the left in the lower one.
    const NEAR: [u8; 120] = [
        0x18, 0x07, 0x17, 0x19, 0x28, 0x06, 0x27, 0x29, 0x16, 0x1A, 0x26, 0x2A, 0x38, 0x05, 0x37, 0x39, 0x15, 0x1B, 0x36, 0x3A, 0x25, 0x2B, 0x48, 0x04, 0x47, 0x49, 0x14, 0x1C, 0x35, 0x3B, 0x46, 0x4A, 0x24, 0x2C, 0x58, 0x45, 0x4B, 0x34, 0x3C, 0x03,
        0x57, 0x59, 0x13, 0x1D, 0x56, 0x5A, 0x23, 0x2D, 0x44, 0x4C, 0x55, 0x5B, 0x33, 0x3D, 0x68, 0x02, 0x67, 0x69, 0x12, 0x1E, 0x66, 0x6A, 0x22, 0x2E, 0x54, 0x5C, 0x43, 0x4D, 0x65, 0x6B, 0x32, 0x3E, 0x78, 0x01, 0x77, 0x79, 0x53, 0x5D, 0x11, 0x1F,
        0x64, 0x6C, 0x42, 0x4E, 0x76, 0x7A, 0x21, 0x2F, 0x75, 0x7B, 0x31, 0x3F, 0x63, 0x6D, 0x52, 0x5E, 0x00, 0x74, 0x7C, 0x41, 0x4F, 0x10, 0x20, 0x62, 0x6E, 0x30, 0x73, 0x7D, 0x51, 0x5F, 0x40, 0x72, 0x7E, 0x61, 0x6F, 0x50, 0x71, 0x7F, 0x60, 0x70,
    ];
    let Some(&near) = NEAR.get(distance - 1) else { return distance - NEAR.len() };
    (((near >> 4) as usize * wide + 8).saturating_sub((near & 15) as usize)).max(1)
}

fn add(a: u32, b: u32) -> u32 { ((a & 0xFF00_FF00).wrapping_add(b & 0xFF00_FF00) & 0xFF00_FF00) | ((a & 0x00FF_00FF) + (b & 0x00FF_00FF) & 0x00FF_00FF) }
fn mean(a: u32, b: u32) -> u32 { ((a ^ b) & 0xFEFE_FEFE) / 2 + (a & b) }
/// What `f` makes of the four parts of each, cut to what a part may be.
fn each(a: u32, b: u32, c: u32, f: impl Fn(i32, i32, i32) -> i32) -> u32 {
    let part = |of: u32, shift: u32| (of >> shift & 255) as i32;
    [24, 16, 8, 0].iter().fold(0, |all, &shift| all << 8 | f(part(a, shift), part(b, shift), part(c, shift)).clamp(0, 255) as u32)
}
/// The left one or the one above: which is nearer to what the slope says.
fn nearer(left: u32, above: u32, corner: u32) -> u32 {
    let far = |a: u32, b: u32| [24, 16, 8, 0].iter().map(|&shift| (a >> shift & 255).abs_diff(b >> shift & 255)).sum::<u32>();
    // From left + above - corner to the left one is as far as from above to the corner.
    if far(above, corner) < far(left, corner) { left } else { above }
}

/// What was done to the dots before they were stored, with what was done to each square of them.
enum Step {
    /// Each was foretold from those before it: how, and the row above, with one more at its end.
    Foretold { square: u32, how: Vec<u32>, above: Vec<u32> },
    /// Red and blue less a part of green, and blue less one of red.
    Mixed { square: u32, how: Vec<u32> },
    /// Red and blue less green.
    Green,
    /// The numbers of few colours, several of them in one dot; and how many dots a row has.
    Few { colours: Vec<u32>, bundle: u32, wide: usize },
}

impl Step {
    fn undo(&mut self, y: usize, line: &mut Vec<u32>) {
        let row = |square: u32, wide: usize| { let across = wide.div_ceil(1 << square); (y >> square) * across..((y >> square) + 1) * across };
        match self {
            Step::Green => for dot in line.iter_mut() { let green = *dot >> 8 & 255; *dot = add(*dot, green << 16 | green); },
            Step::Mixed { square, how } => {
                let row = row(*square, line.len());
                for (dots, how) in line.chunks_mut(1 << *square).zip(&how[row]) {
                    let [_, red_to_blue, green_to_blue, green_to_red] = how.to_be_bytes().map(|part| part as i8 as i32);
                    for dot in dots {
                        let green = (*dot >> 8) as i8 as i32;
                        let red = (*dot >> 16) as i32 + (green_to_red * green >> 5);
                        let blue = *dot as i32 + (green_to_blue * green >> 5) + (red_to_blue * red as i8 as i32 >> 5);
                        *dot = *dot & 0xFF00_FF00 | (red as u32 & 255) << 16 | blue as u32 & 255;
                    }
                }
            }
            Step::Foretold { square, how, above } => {
                let wide = line.len();
                line[0] = add(line[0], if y == 0 { BLACK } else { above[0] });
                if y == 0 { for x in 1..wide { line[x] = add(line[x], line[x - 1]); } } else {
                    // To the right of the last one above lies the first of this row.
                    above[wide] = line[0];
                    let row = row(*square, wide);
                    for (part, &how) in how[row].iter().enumerate() { foretell(how >> 8 & 15, line, above, (part << *square).max(1)..((part + 1) << *square).min(wide)); }
                }
                above[..wide].copy_from_slice(line);
            }
            Step::Few { colours, bundle, wide } => {
                line.resize(*wide, 0);
                let (bits, mask) = (8 >> *bundle, (1 << *bundle) - 1);
                for x in (0..*wide).rev() {
                    let number = (line[x >> *bundle] >> 8 & 255) >> ((x & mask) as u32 * bits) & ((1 << bits) - 1);
                    line[x] = colours.get(number as usize).copied().unwrap_or(0);
                }
            }
        }
    }
}

// Adds to the dots what is foretold of each: from the left one, the one above, and those left and right of that.
fn foretell(how: u32, line: &mut [u32], above: &[u32], at: core::ops::Range<usize>) {
    #[inline(always)]
    fn run(line: &mut [u32], above: &[u32], at: core::ops::Range<usize>, f: impl Fn(u32, u32, u32, u32) -> u32) {
        let Some(mut left) = at.start.checked_sub(1).map(|before| line[before]) else { return };
        for (dot, over) in line[at.clone()].iter_mut().zip(above[at.start - 1..].windows(3)) { left = add(*dot, f(left, over[1], over[0], over[2])); *dot = left; }
    }
    match how {
        1 => run(line, above, at, |left, _, _, _| left),
        2 => run(line, above, at, |_, top, _, _| top),
        3 => run(line, above, at, |_, _, _, right| right),
        4 => run(line, above, at, |_, _, corner, _| corner),
        5 => run(line, above, at, |left, top, _, right| mean(mean(left, right), top)),
        6 => run(line, above, at, |left, _, corner, _| mean(left, corner)),
        7 => run(line, above, at, |left, top, _, _| mean(left, top)),
        8 => run(line, above, at, |_, top, corner, _| mean(corner, top)),
        9 => run(line, above, at, |_, top, _, right| mean(top, right)),
        10 => run(line, above, at, |left, top, corner, right| mean(mean(left, corner), mean(top, right))),
        11 => run(line, above, at, |left, top, corner, _| nearer(left, top, corner)),
        12 => run(line, above, at, |left, top, corner, _| each(left, top, corner, |a, b, c| a + b - c)),
        13 => run(line, above, at, |left, top, corner, _| each(mean(left, top), corner, 0, |a, b, _| a + (a - b) / 2)),
        _ => run(line, above, at, |_, _, _, _| BLACK),
    }
}

/// A lossless picture, read row by row.
pub struct Lossless<'a> { pub height: usize, bits: Bits<'a>, steps: Vec<Step>, stored: Stored, y: usize, line: Vec<u32> }

/// The size a picture's bytes begin with.
pub fn size(data: &[u8]) -> Option<(usize, usize)> {
    let &[0x2F, a, b, c, d, ..] = data else { return None };
    let word = u32::from_le_bytes([a, b, c, d]);
    (word >> 29 == 0).then_some((1 + (word & 0x3FFF) as usize, 1 + (word >> 14 & 0x3FFF) as usize))
}

impl<'a> Lossless<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, Error> { Self::sized(data.get(5..).ok_or(SHORT)?, size(data).ok_or(DAMAGED)?) }

    /// One whose size is known from elsewhere.
    pub fn sized(data: &'a [u8], (width, height): (usize, usize)) -> Result<Self, Error> {
        let mut bits = Bits::new(data);
        let (mut steps, mut wide, mut seen) = (Vec::new(), width, 0);
        while bits.flag() {
            let kind = bits.take(2);
            // Each of them once.
            if seen >> kind & 1 == 1 { return Err(DAMAGED); }
            seen |= 1 << kind;
            let squares = |bits: &mut Bits| -> Result<(u32, Vec<u32>), Error> {
                let square = 2 + bits.take(3);
                Ok((square, Stored::open(bits, wide.div_ceil(1 << square), height.div_ceil(1 << square), false)?.whole(bits)?))
            };
            steps.push(match kind {
                0 => { let (square, how) = squares(&mut bits)?; Step::Foretold { square, how, above: many(wide + 1, 0)? } }
                1 => { let (square, how) = squares(&mut bits)?; Step::Mixed { square, how } }
                2 => Step::Green,
                _ => {
                    let count = 1 + bits.take(8) as usize;
                    let mut colours = Stored::open(&mut bits, count, 1, false)?.whole(&mut bits)?;
                    for i in 1..count { colours[i] = add(colours[i], colours[i - 1]); }
                    let (bundle, whole) = (match count { 1..=2 => 3, 3..=4 => 2, 5..=16 => 1, _ => 0 }, wide);
                    wide = wide.div_ceil(1 << bundle);
                    Step::Few { colours, bundle, wide: whole }
                }
            });
            bits.whole()?;
        }
        let stored = Stored::open(&mut bits, wide, height, true)?;
        let mut line = Vec::new();
        line.try_reserve_exact(width).map_err(|_| MEMORY)?;
        Ok(Self { height, bits, steps, stored, y: 0, line })
    }

    /// The next row, 0xAARRGGBB; there are no more after the last.
    pub fn row(&mut self) -> Result<&[u32], Error> {
        if self.y >= self.height { return Err(DAMAGED); }
        self.line.clear();
        self.line.extend_from_slice(self.stored.row(&mut self.bits, self.y)?);
        for step in self.steps.iter_mut().rev() { step.undo(self.y, &mut self.line); }
        self.y += 1;
        Ok(&self.line)
    }
}
