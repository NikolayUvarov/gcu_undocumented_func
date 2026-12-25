//! Pictures of two colours packed as JBIG2 (ITU-T T.88; ISO 32000-1, 7.4.7), as scanned pages often are: shapes of letters
//! told once and then placed, patterns of greys, and dots by the arithmetic decoder, by Huffman's codes or as a fax.
use super::fax::{fill, Fax, Way};
use super::mq::Mq;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// Dots of one picture, and of all the shapes of a page together.
const LARGEST: usize = 1 << 28;
const MOST_SHAPES: usize = 1 << 17;
const MOST_CODES: usize = 1 << 18;

/// Dots of two colours, 1 is black; a row begins on a byte.
#[derive(Clone, Default)]
pub struct Map { pub wide: usize, pub high: usize, pub line: usize, pub bits: Vec<u8> }

impl Map {
    pub fn new(wide: usize, high: usize, black: bool) -> Option<Self> {
        if wide.checked_mul(high)? > LARGEST { return None; }
        let line = wide.div_ceil(8);
        Some(Self { wide, high, line, bits: alloc::vec![if black { 0xFF } else { 0 }; line * high] })
    }
    fn get(&self, x: i32, y: i32) -> u32 { if x < 0 || y < 0 || x as usize >= self.wide || y as usize >= self.high { 0 } else { (self.bits[y as usize * self.line + x as usize / 8] >> (7 - x % 8) & 1) as u32 } }
    pub fn row(&self, y: usize) -> &[u8] { &self.bits[y * self.line..][..self.line] }
    // Packs a row of which each byte is a dot.
    fn pack(&mut self, y: usize, dots: &[u8]) {
        let line = &mut self.bits[y * self.line..][..self.line];
        for (byte, eight) in line.iter_mut().zip(dots[..self.wide].chunks(8)) { *byte = eight.iter().fold(0, |all, dot| all << 1 | dot) << (8 - eight.len()); }
    }
    // Lays another over this one.
    fn lay(&mut self, from: &Map, x: i32, y: i32, how: Join) {
        let (left, right) = (x.max(0), (x as i64 + from.wide as i64).min(self.wide as i64) as i32);
        if left >= right { return; }
        for own in 0..from.high {
            let to = y as i64 + own as i64;
            if to < 0 || to >= self.high as i64 { continue; }
            let row = from.row(own);
            let line = &mut self.bits[to as usize * self.line..][..self.line];
            for byte in left / 8..=(right - 1) / 8 {
                let mut mask = 0xFFu8;
                if byte == left / 8 { mask &= 0xFF >> (left % 8); }
                if byte == (right - 1) / 8 { mask &= 0xFF << (7 - (right - 1) % 8); }
                // The eight dots of the other that come to this byte.
                let at = byte * 8 - x;
                let of = |i: i32| if i < 0 { 0 } else { row.get(i as usize).copied().unwrap_or(0) as u32 };
                let (first, shift) = (at.div_euclid(8), at.rem_euclid(8));
                let above = ((of(first) << 8 | of(first + 1)) >> (8 - shift)) as u8;
                let below = line[byte as usize];
                let both = match how { Join::Or => below | above, Join::And => below & above, Join::Xor => below ^ above, Join::Same => !(below ^ above), Join::Over => above };
                line[byte as usize] = below & !mask | both & mask;
            }
        }
    }
    fn part(&self, x: usize, wide: usize) -> Option<Map> { let mut own = Map::new(wide, self.high, false)?; own.lay(self, -(x as i32), 0, Join::Over); Some(own) }
}

#[derive(Clone, Copy)]
enum Join { Or, And, Xor, Same, Over }
impl Join { fn of(n: u32) -> Self { match n & 7 { 0 => Join::Or, 1 => Join::And, 2 => Join::Xor, 3 => Join::Same, _ => Join::Over } } }

/// Numbers and bits of a piece of the file.
struct Bits<'a> { data: &'a [u8], at: usize }
impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self { Self { data, at: 0 } }
    fn bit(&mut self) -> Option<u32> { let byte = *self.data.get(self.at / 8)?; let bit = byte >> (7 - self.at % 8) & 1; self.at += 1; Some(bit as u32) }
    fn bits(&mut self, count: u32) -> Option<u32> { let mut all = 0; for _ in 0..count { all = all << 1 | self.bit()?; } Some(all) }
    fn align(&mut self) { self.at = self.at.next_multiple_of(8); }
    fn byte(&mut self) -> Option<u32> { self.bits(8) }
    fn short(&mut self) -> Option<u32> { self.bits(16) }
    fn long(&mut self) -> Option<u32> { self.bits(32) }
    fn rest(&self) -> &'a [u8] { self.data.get(self.at.div_ceil(8)..).unwrap_or(&[]) }
    fn take(&mut self, count: usize) -> Option<&'a [u8]> { let own = self.rest().get(..count)?; self.at = self.at.next_multiple_of(8) + count * 8; Some(own) }
    // Places of dots beside the usual ones.
    fn places<const N: usize>(&mut self) -> Option<[(i32, i32); N]> { let mut all = [(0, 0); N]; for one in &mut all { *one = (self.byte()? as u8 as i8 as i32, self.byte()? as u8 as i8 as i32); } Some(all) }
}

/// Huffman's codes: each stands for a first number and how many bits are added to it.
struct Codes { lines: Vec<Line>, sorted: Vec<u32>, counts: [u32; 33] }
#[derive(Clone, Copy)]
struct Line { from: i32, long: u32, more: u32, kind: LineKind }
#[derive(Clone, Copy, PartialEq)]
enum LineKind { Up, Down, None }

impl Codes {
    fn new(lines: Vec<Line>) -> Self {
        let mut counts = [0; 33];
        for line in &lines { counts[line.long.min(32) as usize] += 1; }
        counts[0] = 0;
        let mut sorted: Vec<u32> = (0..lines.len() as u32).filter(|&i| lines[i as usize].long > 0).collect();
        sorted.sort_by_key(|&i| lines[i as usize].long);
        Self { lines, sorted, counts }
    }
    fn line(&self, bits: &mut Bits) -> Option<(usize, Line)> {
        let (mut code, mut first, mut index) = (0u64, 0u64, 0usize);
        for long in 1..33 {
            code = code << 1 | bits.bit()? as u64;
            let count = self.counts[long] as u64;
            first <<= 1;
            if code < first + count && code >= first { let own = *self.sorted.get(index + (code - first) as usize)? as usize; return Some((own, self.lines[own])); }
            first += count;
            index += count as usize;
        }
        None
    }
    // A number, or the word that there is none.
    fn number(&self, bits: &mut Bits) -> Option<Option<i32>> {
        let (_, line) = self.line(bits)?;
        let more = bits.bits(line.more)?;
        Some(match line.kind { LineKind::Up => Some(line.from.wrapping_add(more as i32)), LineKind::Down => Some(line.from.wrapping_sub(more as i32)), LineKind::None => None })
    }
    // One that the file brings (Annex B.2).
    fn read(bits: &mut Bits) -> Option<Self> {
        let flags = bits.byte()?;
        let (long, more) = ((flags >> 1 & 7) + 1, (flags >> 4 & 7) + 1);
        let (low, high) = (bits.long()? as i32, bits.long()? as i32);
        let (mut at, mut lines) = (low as i64, Vec::new());
        while at < high as i64 {
            let (long, more) = (bits.bits(long)?, bits.bits(more)?);
            if more > 32 || lines.len() > 1 << 16 { return None; }
            lines.push(Line { from: at as i32, long, more, kind: LineKind::Up });
            at += 1i64 << more;
        }
        lines.push(Line { from: low.wrapping_sub(1), long: bits.bits(long)?, more: 32, kind: LineKind::Down });
        lines.push(Line { from: at as i32, long: bits.bits(long)?, more: 32, kind: LineKind::Up });
        if flags & 1 != 0 { lines.push(Line { from: 0, long: bits.bits(long)?, more: 0, kind: LineKind::None }); }
        Some(Self::new(lines))
    }
    // One of the standard's own, by its number (Annex B.5).
    fn standard(number: usize) -> Rc<Self> {
        let (lines, down, up, none) = STANDARD[number - 1];
        let mut all: Vec<Line> = lines.iter().map(|&(from, long, more)| Line { from, long, more, kind: LineKind::Up }).collect();
        if let Some((from, long)) = down { all.push(Line { from, long, more: 32, kind: LineKind::Down }); }
        if let Some((from, long)) = up { all.push(Line { from, long, more: 32, kind: LineKind::Up }); }
        if let Some(long) = none { all.push(Line { from: 0, long, more: 0, kind: LineKind::None }); }
        Rc::new(Self::new(all))
    }
}

type Known = (&'static [(i32, u32, u32)], Option<(i32, u32)>, Option<(i32, u32)>, Option<u32>);
/// Lines, the one of all below, the one of all above, and how long the word for none is.
const STANDARD: [Known; 15] = [
    (&[(0, 1, 4), (16, 2, 8), (272, 3, 16)], None, Some((65808, 3)), None),
    (&[(0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 3), (11, 5, 6)], None, Some((75, 6)), Some(6)),
    (&[(-256, 8, 8), (0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 3), (11, 5, 6)], Some((-257, 8)), Some((75, 7)), Some(6)),
    (&[(1, 1, 0), (2, 2, 0), (3, 3, 0), (4, 4, 3), (12, 5, 6)], None, Some((76, 5)), None),
    (&[(-255, 7, 8), (1, 1, 0), (2, 2, 0), (3, 3, 0), (4, 4, 3), (12, 5, 6)], Some((-256, 7)), Some((76, 6)), None),
    (&[(-2048, 5, 10), (-1024, 4, 9), (-512, 4, 8), (-256, 4, 7), (-128, 5, 6), (-64, 5, 5), (-32, 4, 5), (0, 2, 7), (128, 3, 7), (256, 3, 8), (512, 4, 9), (1024, 4, 10)], Some((-2049, 6)), Some((2048, 6)), None),
    (&[(-1024, 4, 9), (-512, 3, 8), (-256, 4, 7), (-128, 5, 6), (-64, 5, 5), (-32, 4, 5), (0, 4, 5), (32, 5, 5), (64, 5, 6), (128, 4, 7), (256, 3, 8), (512, 3, 9), (1024, 3, 10)], Some((-1025, 5)), Some((2048, 5)), None),
    (&[(-15, 8, 3), (-7, 9, 1), (-5, 8, 1), (-3, 9, 0), (-2, 7, 0), (-1, 4, 0), (0, 2, 1), (2, 5, 0), (3, 6, 0), (4, 3, 4), (20, 6, 1), (22, 4, 4), (38, 4, 5), (70, 5, 6), (134, 5, 7), (262, 6, 7), (390, 7, 8), (646, 6, 10)], Some((-16, 9)), Some((1670, 9)), Some(2)),
    (&[(-31, 8, 4), (-15, 9, 2), (-11, 8, 2), (-7, 9, 1), (-5, 7, 1), (-3, 4, 1), (-1, 3, 1), (1, 3, 1), (3, 5, 1), (5, 6, 1), (7, 3, 5), (39, 6, 2), (43, 4, 5), (75, 4, 6), (139, 5, 7), (267, 5, 8), (523, 6, 8), (779, 7, 9), (1291, 6, 11)], Some((-32, 9)), Some((3339, 9)), Some(2)),
    (&[(-21, 7, 4), (-5, 8, 0), (-4, 7, 0), (-3, 5, 0), (-2, 2, 2), (2, 5, 0), (3, 6, 0), (4, 7, 0), (5, 8, 0), (6, 2, 6), (70, 5, 5), (102, 6, 5), (134, 6, 6), (198, 6, 7), (326, 6, 8), (582, 6, 9), (1094, 6, 10), (2118, 7, 11)], Some((-22, 8)), Some((4166, 8)), Some(2)),
    (&[(1, 1, 0), (2, 2, 1), (4, 4, 0), (5, 4, 1), (7, 5, 1), (9, 5, 2), (13, 6, 2), (17, 7, 2), (21, 7, 3), (29, 7, 4), (45, 7, 5), (77, 7, 6)], None, Some((141, 7)), None),
    (&[(1, 1, 0), (2, 2, 0), (3, 3, 1), (5, 5, 0), (6, 5, 1), (8, 6, 1), (10, 7, 0), (11, 7, 1), (13, 7, 2), (17, 7, 3), (25, 7, 4), (41, 8, 5)], None, Some((73, 8)), None),
    (&[(1, 1, 0), (2, 3, 0), (3, 4, 0), (4, 5, 0), (5, 4, 1), (7, 3, 3), (15, 6, 1), (17, 6, 2), (21, 6, 3), (29, 6, 4), (45, 6, 5), (77, 7, 6)], None, Some((141, 7)), None),
    (&[(-2, 3, 0), (-1, 3, 0), (0, 1, 0), (1, 3, 0), (2, 3, 0)], None, None, None),
    (&[(-24, 7, 4), (-8, 6, 2), (-4, 5, 1), (-2, 4, 0), (-1, 3, 0), (0, 1, 0), (1, 3, 0), (2, 4, 0), (3, 5, 1), (5, 6, 2), (9, 7, 4)], Some((-25, 7)), Some((25, 7)), None),
];

/// What the arithmetic decoder has seen before numbers of one kind (Annex A).
struct Seen(Vec<u8>);
impl Seen {
    fn new() -> Self { Self(alloc::vec![0; 512]) }
    fn number(&mut self, mq: &mut Mq) -> Option<i32> {
        let mut before = 1usize;
        let mut bit = |mq: &mut Mq| { let bit = mq.bit(&mut self.0[before]); before = if before < 256 { before << 1 | bit as usize } else { (before << 1 | bit as usize) & 511 | 256 }; bit };
        let minus = bit(mq) == 1;
        let (mut count, mut from) = (32, 4436i64);
        for (long, first) in [(2, 0), (4, 4), (6, 20), (8, 84), (12, 340)] { if bit(mq) == 0 { (count, from) = (long, first); break; } }
        let mut all = 0i64;
        for _ in 0..count { all = all << 1 | bit(mq) as i64; }
        let all = (all + from).min(i32::MAX as i64) as i32;
        match (minus, all) { (true, 0) => None, (true, _) => Some(-all), _ => Some(all) }
    }
}

/// All that is seen before the numbers of a text, and before the name of a shape.
struct Numbers { step: Seen, first: Seen, next: Seen, within: Seen, refined: Seen, wider: Seen, higher: Seen, right: Seen, down: Seen, names: Vec<u8>, long: u32 }
impl Numbers {
    fn new(long: u32) -> Self { Self { step: Seen::new(), first: Seen::new(), next: Seen::new(), within: Seen::new(), refined: Seen::new(), wider: Seen::new(), higher: Seen::new(), right: Seen::new(), down: Seen::new(), names: alloc::vec![0; 1 << (long + 1)], long } }
    fn name(&mut self, mq: &mut Mq) -> usize { let mut all = 1usize; for _ in 0..self.long { all = all << 1 | mq.bit(&mut self.names[all]) as usize; } all - (1 << self.long) }
}

// How many bits name one of so many.
fn long(count: usize) -> u32 { if count < 2 { 0 } else { usize::BITS - (count - 1).leading_zeros() } }

/// The usual places of the dots that can be moved.
const USUAL: [&[(i32, i32)]; 4] = [&[(3, -1), (-3, -1), (2, -2), (-2, -2)], &[(3, -1)], &[(2, -1)], &[(2, -1)]];
/// Which bits they are of what surrounds a dot.
const MOVED: [&[u32]; 4] = [&[4, 10, 11, 15], &[3], &[2], &[4]];
/// What surrounds the bit that tells whether a row is like the one above it.
const ALIKE: [usize; 4] = [0x9B25, 0x0795, 0x00E5, 0x0195];

/// Dots by what is around them (6.2). `skip`: dots that are not there.
fn generic(mq: &mut Mq, seen: &mut [u8], size: (usize, usize), way: usize, alike: bool, places: &[(i32, i32)], skip: Option<&Map>) -> Option<Map> {
    let mut map = Map::new(size.0, size.1, false)?;
    // Rows with a dot in a byte and some room at both ends.
    const ROOM: usize = 8;
    let (mut far, mut near, mut own) = (alloc::vec![0u8; size.0 + 2 * ROOM], alloc::vec![0u8; size.0 + 2 * ROOM], alloc::vec![0u8; size.0 + 2 * ROOM]);
    let moved: Vec<(u32, i32, i32)> = MOVED[way].iter().zip(USUAL[way]).zip(places).filter(|((_, usual), place)| usual != place).map(|((&bit, _), &(x, y))| (bit, x, y)).collect();
    if places.iter().any(|&(x, y)| y > 0 || y == 0 && x >= 0) { return None; }
    let mut same = 0;
    // How many dots of the rows above are looked at, and how far ahead.
    let (above, ahead, near_count, near_ahead, count) = [(5, 2, 7, 3, 4), (4, 2, 6, 3, 3), (3, 1, 5, 2, 2), (0, 0, 6, 2, 4)][way];
    let (far_mask, near_mask, own_mask) = ((1usize << above) - 1, (1usize << near_count) - 1, (1usize << count) - 1);
    let (near_shift, far_shift) = (count, count + near_count);
    for y in 0..size.1 {
        if alike { same ^= mq.bit(&mut seen[ALIKE[way]]); }
        if alike && same == 1 { own.copy_from_slice(&near); } else {
            let (mut a, mut b, mut c) = (0usize, 0usize, 0usize);
            for i in 0..ahead { a = a << 1 | far[ROOM + i] as usize; }
            for i in 0..near_ahead { b = b << 1 | near[ROOM + i] as usize; }
            for x in 0..size.0 {
                a = (a << 1 | far[ROOM + x + ahead] as usize) & far_mask;
                b = (b << 1 | near[ROOM + x + near_ahead] as usize) & near_mask;
                let mut around = a << far_shift | b << near_shift | c;
                for &(bit, dx, dy) in &moved {
                    let at = x as i32 + dx;
                    let dot = if dy == 0 { if at < 0 { 0 } else { own[ROOM + at as usize] as usize } } else { map.get(at, y as i32 + dy) as usize };
                    around = around & !(1 << bit) | dot << bit;
                }
                let bit = if skip.is_some_and(|skip| skip.get(x as i32, y as i32) == 1) { 0 } else { mq.bit(&mut seen[around]) };
                own[ROOM + x] = bit as u8;
                c = (c << 1 | bit as usize) & own_mask;
            }
        }
        map.pack(y, &own[ROOM..]);
        core::mem::swap(&mut far, &mut near);
        core::mem::swap(&mut near, &mut own);
    }
    Some(map)
}

/// Dots by what is around them and by a picture that is like them (6.3), moved by `by`.
fn refine(mq: &mut Mq, seen: &mut [u8], size: (usize, usize), small: bool, like: &Map, by: (i32, i32), alike: bool, places: &[(i32, i32); 2]) -> Option<Map> {
    let mut map = Map::new(size.0, size.1, false)?;
    let mut same = 0;
    if !small && (places[0].1 > 0 || places[0].1 == 0 && places[0].0 >= 0) { return None; }
    if by.0.unsigned_abs().max(by.1.unsigned_abs()) > 1 << 28 { return None; }
    let mut own = alloc::vec![0u8; size.0];
    for y in 0..size.1 as i32 {
        if alike { same ^= mq.bit(&mut seen[if small { 0x80 } else { 0x100 }]); }
        for x in 0..size.0 as i32 {
            let (u, v) = (x - by.0, y - by.1);
            let of = |dx: i32, dy: i32| like.get(u + dx, v + dy) as usize;
            if alike && same == 1 {
                let middle = of(0, 0);
                if (-1..=1).all(|dy| (-1..=1).all(|dx| of(dx, dy) == middle)) { own[x as usize] = middle as u8; continue; }
            }
            let mine = |dx: i32, dy: i32| if dy == 0 { if x + dx < 0 { 0 } else { own[(x + dx) as usize] as usize } } else { map.get(x + dx, y + dy) as usize };
            let around = mine(-1, 0) | mine(1, -1) << 1 | mine(0, -1) << 2 | if small {
                mine(-1, -1) << 3 | of(1, 1) << 4 | of(0, 1) << 5 | of(1, 0) << 6 | of(0, 0) << 7 | of(-1, 0) << 8 | of(0, -1) << 9
            } else {
                mine(places[0].0, places[0].1) << 3 | of(1, 1) << 4 | of(0, 1) << 5 | of(-1, 1) << 6 | of(1, 0) << 7 | of(0, 0) << 8 | of(-1, 0) << 9 | of(1, -1) << 10 | of(0, -1) << 11 | of(places[1].0, places[1].1) << 12
            };
            own[x as usize] = mq.bit(&mut seen[around]) as u8;
        }
        map.pack(y as usize, &own);
    }
    Some(map)
}

// Dots packed as a fax; and how many bytes they took.
fn faxed(data: &[u8], size: (usize, usize)) -> Option<(Map, usize)> {
    let mut map = Map::new(size.0, size.1, false)?;
    let mut fax = Fax::new(data, Way { k: -1, columns: size.0, aligned: false, marked: false, ended: false });
    for y in 0..size.1 {
        if !fax.next() { break; }
        let line = &mut map.bits[y * map.line..][..map.line];
        for run in fax.row.chunks(2) { fill(line, run[0] as usize, run.get(1).map_or(size.0, |&to| to as usize)); }
    }
    Some((map, fax.end()))
}

/// How a text is placed (6.4).
struct Text<'a> { count: usize, step: i32, shapes: &'a [Rc<Map>], black: bool, how: Join, turned: bool, corner: u32, apart: i32, refined: bool, small: bool, places: [(i32, i32); 2] }
/// Huffman's codes of a text's numbers.
struct TextCodes { first: Rc<Codes>, next: Rc<Codes>, step: Rc<Codes>, wider: Rc<Codes>, higher: Rc<Codes>, right: Rc<Codes>, down: Rc<Codes>, size: Rc<Codes>, names: Codes }
/// Where a text's numbers come from.
enum From<'a, 'b> { Mq(&'a mut Mq<'b>, &'a mut Numbers), Codes(&'a mut Bits<'b>, &'a TextCodes) }

fn text(from: &mut From, own: &Text, size: (usize, usize), seen: &mut [u8]) -> Option<Map> {
    let mut map = Map::new(size.0, size.1, own.black)?;
    let must = |value: Option<Option<i32>>| value.flatten();
    let step = |from: &mut From| -> Option<i32> { Some(match from { From::Mq(mq, seen) => seen.step.number(mq)?, From::Codes(bits, codes) => must(codes.step.number(bits))? }.wrapping_mul(own.step)) };
    let mut strip = step(from)?.wrapping_neg();
    let (mut first, mut count) = (0i32, 0);
    while count < own.count {
        strip = strip.wrapping_add(step(from)?);
        first = first.wrapping_add(match from { From::Mq(mq, seen) => seen.first.number(mq)?, From::Codes(bits, codes) => must(codes.first.number(bits))? });
        let mut along = first;
        loop {
            let within = if own.step == 1 { 0 } else { match from { From::Mq(mq, seen) => seen.within.number(mq)?, From::Codes(bits, _) => bits.bits(own.step.trailing_zeros())? as i32 } };
            let across = strip.wrapping_add(within);
            let name = match from { From::Mq(mq, seen) => seen.name(mq), From::Codes(bits, codes) => codes.names.line(bits)?.0 };
            let mut shape = own.shapes.get(name)?.clone();
            if own.refined && match from { From::Mq(mq, seen) => seen.refined.number(mq)? != 0, From::Codes(bits, _) => bits.bit()? != 0 } {
                let [wider, higher, right, down] = match from {
                    From::Mq(mq, seen) => [seen.wider.number(mq)?, seen.higher.number(mq)?, seen.right.number(mq)?, seen.down.number(mq)?],
                    From::Codes(bits, codes) => [must(codes.wider.number(bits))?, must(codes.higher.number(bits))?, must(codes.right.number(bits))?, must(codes.down.number(bits))?],
                };
                let size = (usize::try_from(shape.wide as i64 + wider as i64).ok()?, usize::try_from(shape.high as i64 + higher as i64).ok()?);
                let by = ((wider >> 1).wrapping_add(right), (higher >> 1).wrapping_add(down));
                shape = Rc::new(match from {
                    From::Mq(mq, _) => refine(mq, seen, size, own.small, &shape, by, false, &own.places)?,
                    From::Codes(bits, codes) => { let long = must(codes.size.number(bits))?; bits.align(); refine(&mut Mq::new(bits.take(usize::try_from(long).ok()?)?), seen, size, own.small, &shape, by, false, &own.places)? }
                });
            }
            let (wide, high) = (shape.wide as i32, shape.high as i32);
            // Corners: 0 is left below, 1 left above, 2 right below, 3 right above.
            let (right, below) = (own.corner >= 2, own.corner % 2 == 0);
            let long = if own.turned { high } else { wide } - 1;
            let far = if own.turned { below } else { right };
            if far { along = along.wrapping_add(long); }
            let (x, y) = if own.turned { (across, along) } else { (along, across) };
            map.lay(&shape, if right { x.wrapping_sub(wide - 1) } else { x }, if below { y.wrapping_sub(high - 1) } else { y }, own.how);
            if !far { along = along.wrapping_add(long); }
            count += 1;
            // The word that there is none ends a strip.
            let next = match from { From::Mq(mq, seen) => seen.next.number(mq), From::Codes(bits, codes) => codes.next.number(bits)? };
            let Some(next) = next else { break };
            if count >= own.count { break; }
            along = along.wrapping_add(next).wrapping_add(own.apart);
        }
    }
    Some(map)
}

/// What a segment left for others.
enum Left { Shapes(Vec<Rc<Map>>, Option<(Vec<u8>, Vec<u8>)>), Patterns(Vec<Rc<Map>>), Codes(Rc<Codes>), Map(Map) }

struct Segment<'a> { number: u32, kind: u32, page: u32, refers: Vec<u32>, data: &'a [u8] }

// The segments of a piece of the file; what is damaged ends them.
fn segments<'a>(data: &'a [u8], all: &mut Vec<Segment<'a>>) {
    let mut bits = Bits::new(data);
    while let Some(one) = segment(&mut bits) { all.push(one); }
}

fn segment<'a>(bits: &mut Bits<'a>) -> Option<Segment<'a>> {
    let (number, flags) = (bits.long()?, bits.byte()?);
    let mut count = bits.bits(3)?;
    if count == 7 { count = bits.bits(29)?; bits.take(count as usize / 8 + 1)?; } else { bits.bits(5)?; }
    if count > 1 << 16 { return None; }
    let wide = if number <= 256 { 8 } else if number <= 65536 { 16 } else { 32 };
    let refers = (0..count).map(|_| bits.bits(wide)).collect::<Option<Vec<u32>>>()?;
    let page = bits.bits(if flags & 0x40 != 0 { 32 } else { 8 })?;
    let mut long = bits.long()? as usize;
    let rest = bits.rest();
    if long == 0xFFFF_FFFF {
        // Dots of a height not known before: two bytes end them, then their rows are told.
        let end: [u8; 2] = if rest.get(17)? & 1 != 0 { [0, 0] } else { [0xFF, 0xAC] };
        long = 18 + rest.get(18..)?.windows(2).position(|two| two == end)? + 6;
    }
    // One that is cut off is read as far as it goes.
    let data = &rest[..long.min(rest.len())];
    bits.take(data.len())?;
    Some(Segment { number, kind: flags & 63, page, refers, data })
}

struct Region { wide: usize, high: usize, x: i32, y: i32, how: Join }
impl Region { fn read(bits: &mut Bits) -> Option<Self> { Some(Self { wide: bits.long()? as usize, high: bits.long()? as usize, x: bits.long()? as i32, y: bits.long()? as i32, how: Join::of(bits.byte()?) }) } }

struct Reader { left: Vec<(u32, Left)>, page: Option<Map>, /** What the page has where nothing is laid. */ black: bool, /** Its height is told by its stripes. */ open: bool, high: usize, held: usize }

/// Reads the picture of a page: `shared` holds segments that come before `data`; `page`: only those of that page, and those
/// of no page. `size` is the picture's, for one whose height is not told.
pub fn picture(shared: &[u8], data: &[u8], page: Option<u32>, size: (usize, usize)) -> Option<Map> {
    let mut all = Vec::new();
    segments(shared, &mut all);
    segments(data, &mut all);
    let mut reader = Reader { left: Vec::new(), page: None, black: false, open: false, high: size.1, held: 0 };
    for one in &all {
        if page.is_some_and(|page| one.page != page && one.page != 0) { continue; }
        // A segment that cannot be read is left out.
        let _ = reader.take(one);
    }
    reader.page
}

impl Reader {
    fn take(&mut self, one: &Segment) -> Option<()> {
        let mut bits = Bits::new(one.data);
        match one.kind {
            0 => { let own = self.shapes(one, &mut bits)?; self.left.push((one.number, own)); }
            4 | 6 | 7 => { let region = Region::read(&mut bits)?; let map = self.written(one, &mut bits, &region)?; self.place(one, map, &region, one.kind != 4); }
            16 => { let own = patterns(&mut bits)?; self.left.push((one.number, Left::Patterns(own))); }
            20 | 22 | 23 => { let region = Region::read(&mut bits)?; let map = self.greys(one, &mut bits, &region)?; self.place(one, map, &region, one.kind != 20); }
            36 | 38 | 39 => {
                let mut region = Region::read(&mut bits)?;
                let flags = bits.byte()?;
                let way = (flags >> 1 & 3) as usize;
                if flags & 16 != 0 { return None; }
                region.high = region.high.min(self.high.max(self.page.as_ref().map_or(0, |page| page.high)).max(1));
                let size = (region.wide, region.high);
                let map = if flags & 1 != 0 { faxed(bits.rest(), size)?.0 } else {
                    let places = places(&mut bits, way)?;
                    generic(&mut Mq::new(bits.rest()), &mut alloc::vec![0; 1 << 16], size, way, flags & 8 != 0, &places[..USUAL[way].len()], None)?
                };
                self.place(one, map, &region, one.kind != 36);
            }
            40 | 42 | 43 => {
                let region = Region::read(&mut bits)?;
                let flags = bits.byte()?;
                let small = flags & 1 != 0;
                let places = if small { [(-1, -1); 2] } else { bits.places::<2>()? };
                let like = one.refers.iter().find_map(|&number| match self.find(number) { Some(Left::Map(map)) => Some(map.clone()), _ => None });
                // Without another the page itself is what it is like.
                let like = match like { Some(map) => map, None => { let mut own = Map::new(region.wide, region.high, false)?; own.lay(self.page.as_ref()?, region.x.checked_neg()?, region.y.checked_neg()?, Join::Over); own } };
                let map = refine(&mut Mq::new(bits.rest()), &mut alloc::vec![0; 1 << 13], (region.wide, region.high), small, &like, (0, 0), flags & 2 != 0, &places)?;
                self.place(one, map, &region, one.kind != 40);
            }
            48 => {
                let (wide, high) = (bits.long()? as usize, bits.long()?);
                bits.take(8)?;
                self.black = bits.byte()? & 4 != 0;
                self.open = high == u32::MAX;
                self.page = Some(Map::new(wide, if self.open { self.high } else { high as usize }, self.black)?);
            }
            53 => { let own = Codes::read(&mut bits)?; self.left.push((one.number, Left::Codes(Rc::new(own)))); }
            _ => {}
        }
        Some(())
    }

    fn find(&self, number: u32) -> Option<&Left> { self.left.iter().rev().find(|one| one.0 == number).map(|one| &one.1) }

    fn place(&mut self, one: &Segment, map: Map, region: &Region, shown: bool) {
        if !shown { self.left.push((one.number, Left::Map(map))); return; }
        let Some(page) = &mut self.page else { self.page = Some(map); return };
        let below = region.y.max(0) as usize + map.high;
        if self.open && below > page.high && below.saturating_mul(page.wide) <= LARGEST { page.bits.resize(below * page.line, if self.black { 0xFF } else { 0 }); page.high = below; }
        page.lay(&map, region.x, region.y, region.how);
    }

    // The codes a segment refers to, one after another.
    fn codes(&self, one: &Segment) -> Vec<Rc<Codes>> { one.refers.iter().filter_map(|&number| match self.find(number) { Some(Left::Codes(own)) => Some(own.clone()), _ => None }).collect() }
    fn known(&self, one: &Segment) -> Vec<Rc<Map>> { let mut all = Vec::new(); for &number in &one.refers { if let Some(Left::Shapes(own, _)) = self.find(number) { all.extend(own.iter().cloned()); } } all }

    // A dictionary of shapes (6.5, 7.4.2).
    fn shapes(&mut self, one: &Segment, bits: &mut Bits) -> Option<Left> {
        let flags = bits.short()?;
        let (coded, joined, way, small) = (flags & 1 != 0, flags & 2 != 0, (flags >> 10 & 3) as usize, flags >> 12 & 1 != 0);
        let near = if coded { [(0, 0); 4] } else { places(bits, way)? };
        let like = if joined && !small { bits.places::<2>()? } else { [(-1, -1); 2] };
        let (shown, new) = (bits.long()? as usize, bits.long()? as usize);
        let mut own = self.codes(one).into_iter();
        let mut table = |which: u32, known: [usize; 2], more: u32| if which == more { own.next() } else { known.get(which as usize).map(|&number| Codes::standard(number)) };
        let (higher, wider, sizes, counts) = if coded { (table(flags >> 2 & 3, [4, 5], 3)?, table(flags >> 4 & 3, [2, 3], 3)?, table(flags >> 6 & 1, [1, 1], 1)?, table(flags >> 7 & 1, [1, 1], 1)?) } else { let one = Codes::standard(1); (one.clone(), one.clone(), one.clone(), one) };
        let mut all = self.known(one);
        let known = all.len();
        if known + new > MOST_SHAPES || shown > known + new { return None; }
        let name = long(known + new).max(coded as u32);
        let (mut seen, mut seen_like) = (alloc::vec![0u8; 1 << 16], alloc::vec![0u8; 1 << 13]);
        if flags & 0x100 != 0 { if let Some(Left::Shapes(_, Some(kept))) = one.refers.iter().rev().find_map(|&number| self.find(number).filter(|left| matches!(left, Left::Shapes(..)))) { (seen, seen_like) = kept.clone(); } }
        let mut mq = Mq::new(if coded { &[] } else { bits.rest() });
        let mut numbers = Numbers::new(name);
        let (mut tall, mut broad, mut many, mut runs) = (Seen::new(), Seen::new(), Seen::new(), Seen::new());
        // Codes of the shapes joined of others.
        let within = (coded && joined).then(|| TextCodes {
            first: Codes::standard(6), next: Codes::standard(8), step: Codes::standard(11), wider: Codes::standard(15), higher: Codes::standard(15), right: Codes::standard(15), down: Codes::standard(15), size: Codes::standard(1),
            names: Codes::new((0..1 << name).map(|_| Line { from: 0, long: name, more: 0, kind: LineKind::Up }).collect()),
        });
        let mut high = 0i32;
        while all.len() < known + new {
            high = high.checked_add(if coded { higher.number(bits)?? } else { tall.number(&mut mq)? })?;
            let rows = usize::try_from(high).ok()?;
            let (mut wide, mut widths) = (0i32, Vec::new());
            loop {
                let next = if coded { wider.number(bits)? } else { broad.number(&mut mq) };
                let Some(next) = next else { break };
                if all.len() + widths.len() >= known + new { return None; }
                wide = wide.checked_add(next)?;
                let columns = usize::try_from(wide).ok()?;
                self.held += columns.checked_mul(rows)?;
                if self.held > LARGEST { return None; }
                if coded && !joined { widths.push(columns); continue; }
                let shape = if !joined { generic(&mut mq, &mut seen, (columns, rows), way, false, &near[..USUAL[way].len()], None)? } else {
                    let count = if coded { counts.number(bits)?? } else { many.number(&mut mq)? };
                    let mut from = match &within { Some(codes) => From::Codes(bits, codes), None => From::Mq(&mut mq, &mut numbers) };
                    if count == 1 {
                        let (name, right, down) = match &mut from {
                            From::Mq(mq, seen) => (seen.name(mq), seen.right.number(mq)?, seen.down.number(mq)?),
                            From::Codes(bits, codes) => (bits.bits(name)? as usize, codes.right.number(bits)??, codes.down.number(bits)??),
                        };
                        let shape = all.get(name)?.clone();
                        match &mut from {
                            From::Mq(mq, _) => refine(mq, &mut seen_like, (columns, rows), small, &shape, (right, down), false, &like)?,
                            From::Codes(bits, codes) => { let long = codes.size.number(bits)??; bits.align(); refine(&mut Mq::new(bits.take(usize::try_from(long).ok()?)?), &mut seen_like, (columns, rows), small, &shape, (right, down), false, &like)? }
                        }
                    } else {
                        let own = Text { count: usize::try_from(count).ok()?, step: 1, shapes: &all, black: false, how: Join::Or, turned: false, corner: 1, apart: 0, refined: true, small, places: like };
                        text(&mut from, &own, (columns, rows), &mut seen_like)?
                    }
                };
                all.push(Rc::new(shape));
            }
            if coded && !joined {
                // All shapes of a height side by side.
                let long = usize::try_from(sizes.number(bits)??).ok()?;
                bits.align();
                let size = (widths.iter().sum::<usize>(), rows);
                let strip = if long == 0 { let line = size.0.div_ceil(8); Map { wide: size.0, high: rows, line, bits: bits.take(line.checked_mul(rows)?)?.to_vec() } } else { faxed(bits.take(long)?, size)?.0 };
                let mut x = 0;
                for wide in widths { all.push(Rc::new(strip.part(x, wide)?)); x += wide; }
            }
        }
        // Which of them others see: runs of those that are not, and of those that are.
        let (mut at, mut seen_by, mut out) = (0, false, Vec::with_capacity(shown));
        let codes = Codes::standard(1);
        let mut empty = 0;
        while at < all.len() {
            let run = usize::try_from(if coded { codes.number(bits)?? } else { runs.number(&mut mq)? }).ok()?;
            empty = if run == 0 { empty + 1 } else { 0 };
            if at + run > all.len() || empty > 4 { return None; }
            if seen_by { out.extend(all[at..at + run].iter().cloned()); }
            at += run;
            seen_by = !seen_by;
        }
        Some(Left::Shapes(out, (flags & 0x200 != 0).then_some((seen, seen_like))))
    }

    // A text of shapes (7.4.3).
    fn written(&mut self, one: &Segment, bits: &mut Bits, region: &Region) -> Option<Map> {
        let flags = bits.short()?;
        let (coded, refined, small) = (flags & 1 != 0, flags & 2 != 0, flags >> 15 & 1 != 0);
        let which = if coded { bits.short()? } else { 0 };
        let places = if refined && !small { bits.places::<2>()? } else { [(-1, -1); 2] };
        let count = bits.long()? as usize;
        let shapes = self.known(one);
        // Each shape takes some of the data.
        if count > one.data.len().saturating_mul(64) { return None; }
        let own = Text {
            count, step: 1 << (flags >> 2 & 3), shapes: &shapes, black: flags >> 9 & 1 != 0, how: Join::of(flags >> 7 & 3), turned: flags >> 6 & 1 != 0, corner: flags >> 4 & 3,
            apart: ((flags >> 10 & 31) as i32) << 27 >> 27, refined, small, places,
        };
        let size = (region.wide, region.high);
        let mut seen = alloc::vec![0u8; 1 << 13];
        if !coded { return text(&mut From::Mq(&mut Mq::new(bits.rest()), &mut Numbers::new(long(shapes.len()))), &own, size, &mut seen); }
        let mut more = self.codes(one).into_iter();
        let mut table = |which: u32, known: &[usize], other: u32| if which == other { more.next() } else { known.get(which as usize).map(|&number| Codes::standard(number)) };
        let (first, next, step) = (table(which & 3, &[6, 7], 3)?, table(which >> 2 & 3, &[8, 9, 10], 3)?, table(which >> 4 & 3, &[11, 12, 13], 3)?);
        let (wider, higher, right, down) = (table(which >> 6 & 3, &[14, 15], 3)?, table(which >> 8 & 3, &[14, 15], 3)?, table(which >> 10 & 3, &[14, 15], 3)?, table(which >> 12 & 3, &[14, 15], 3)?);
        let size_codes = table(which >> 14 & 1, &[1], 1)?;
        // The codes of the shapes' names: first those of how long they are (7.4.3.1.7).
        let of = |long: u32| Line { from: 0, long, more: 0, kind: LineKind::Up };
        let runs = Codes::new((0..35).map(|_| bits.bits(4).map(of)).collect::<Option<Vec<Line>>>()?);
        let mut longs: Vec<Line> = Vec::with_capacity(shapes.len());
        while longs.len() < shapes.len() {
            let (own, _) = runs.line(bits)?;
            let (count, long) = match own { 32 => (bits.bits(2)? + 3, longs.last()?.long), 33 => (bits.bits(3)? + 3, 0), 34 => (bits.bits(7)? + 11, 0), _ => (1, own as u32) };
            for _ in 0..count { longs.push(of(long)); }
            if longs.len() > MOST_CODES { return None; }
        }
        bits.align();
        let codes = TextCodes { first, next, step, wider, higher, right, down, size: size_codes, names: Codes::new(longs) };
        text(&mut From::Codes(bits, &codes), &own, size, &mut seen)
    }

    // Greys by patterns (6.6, 7.4.5).
    fn greys(&mut self, one: &Segment, bits: &mut Bits, region: &Region) -> Option<Map> {
        let flags = bits.byte()?;
        let (wide, high) = (bits.long()? as usize, bits.long()? as usize);
        let (x, y, right, down) = (bits.long()? as i32 as i64, bits.long()? as i32 as i64, bits.short()? as i64, bits.short()? as i64);
        let patterns = one.refers.iter().find_map(|&number| match self.find(number) { Some(Left::Patterns(own)) => Some(own), _ => None })?;
        let first = patterns.first()?;
        let way = (flags >> 1 & 3) as usize;
        let mut map = Map::new(region.wide, region.high, flags & 0x80 != 0)?;
        if wide.checked_mul(high)? > LARGEST / 32 { return None; }
        let place = |row: usize, column: usize| { let (m, n) = (row as i64, column as i64); ((x + m * down + n * right) >> 8, (y + m * right - n * down) >> 8) };
        let skip = if flags & 8 != 0 {
            let mut skip = Map::new(wide, high, false)?;
            for m in 0..high { for n in 0..wide { let (x, y) = place(m, n); if x + first.wide as i64 <= 0 || x >= region.wide as i64 || y + first.high as i64 <= 0 || y >= region.high as i64 { let line = skip.line; skip.bits[m * line + n / 8] |= 0x80 >> (n % 8); } } }
            Some(skip)
        } else { None };
        // Planes of the numbers, the highest first, each but the first as what differs from the one before.
        let planes = long(patterns.len());
        let mut numbers = alloc::vec![0u32; wide * high];
        let mut before: Option<Map> = None;
        let near = [if way <= 1 { (3, -1) } else { (2, -1) }, (-3, -1), (2, -2), (-2, -2)];
        let mut seen = alloc::vec![0u8; 1 << 16];
        let mut mq = Mq::new(bits.rest());
        for _ in 0..planes {
            let mut plane = if flags & 1 != 0 { let (map, read) = faxed(bits.rest(), (wide, high))?; bits.take(read)?; map } else { generic(&mut mq, &mut seen, (wide, high), way, false, &near[..USUAL[way].len()], skip.as_ref())? };
            if let Some(before) = &before { for (own, other) in plane.bits.iter_mut().zip(&before.bits) { *own ^= other; } }
            for m in 0..high { let row = plane.row(m); for n in 0..wide { numbers[m * wide + n] = numbers[m * wide + n] << 1 | (row[n / 8] >> (7 - n % 8) & 1) as u32; } }
            before = Some(plane);
        }
        let how = Join::of(flags >> 4 & 7);
        for m in 0..high { for n in 0..wide {
            let (x, y) = place(m, n);
            let own = &patterns[(numbers[m * wide + n] as usize).min(patterns.len() - 1)];
            if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) { map.lay(own, x, y, how); }
        } }
        Some(map)
    }
}

fn places(bits: &mut Bits, way: usize) -> Option<[(i32, i32); 4]> { if way == 0 { bits.places::<4>() } else { let [one] = bits.places::<1>()?; Some([one, (0, 0), (0, 0), (0, 0)]) } }

// A dictionary of patterns (6.7, 7.4.4): all of them side by side.
fn patterns(bits: &mut Bits) -> Option<Vec<Rc<Map>>> {
    let flags = bits.byte()?;
    let (wide, high, count) = (bits.byte()? as usize, bits.byte()? as usize, bits.long()? as usize + 1);
    if wide == 0 || high == 0 || count > MOST_SHAPES { return None; }
    let size = (wide.checked_mul(count)?, high);
    let way = (flags >> 1 & 3) as usize;
    let near = [(-(wide as i32), 0), (-3, -1), (2, -2), (-2, -2)];
    let all = if flags & 1 != 0 { faxed(bits.rest(), size)?.0 } else { generic(&mut Mq::new(bits.rest()), &mut alloc::vec![0; 1 << 16], size, way, false, &near[..USUAL[way].len()], None)? };
    (0..count).map(|i| all.part(i * wide, wide).map(Rc::new)).collect()
}
