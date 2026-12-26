//! The Compact Font Format (Adobe Technical Notes 5176 and 5177): glyphs of cubic curves, as OpenType's `CFF ` table has
//! them, and as PDF files have them alone. In a font file its units are the ones the `head` table tells; alone it has a
//! matrix of its own.

use crate::opentype::{Bad, Bytes, Pen, MOST_POINTS, UNIT};
use alloc::vec::Vec;
use core::ops::Range;

/// What one glyph may take: steps of its program, and programs within programs.
const MOST_STEPS: usize = 1 << 20;
const DEEPEST: usize = 10;
/// The format allows 48 numbers at once; some fonts have more.
const MOST_NUMBERS: usize = 192;

/// A list of parts of the file: where its offsets are, how wide each is, how many parts there are, and where its data end.
#[derive(Clone, Copy, Default)]
struct Index { at: usize, wide: u8, count: usize, end: usize }

impl Index {
    fn new(all: Bytes, at: usize) -> Option<Self> {
        let count = all.u16(at)? as usize;
        if count == 0 { return Some(Self { at, wide: 0, count, end: at + 2 }); }
        let mut index = Self { at: at + 3, wide: all.u8(at + 2).filter(|w| (1..=4).contains(w))?, count, end: 0 };
        index.end = index.base().checked_add(index.offset(all, count)?)?;
        Some(index)
    }
    // Offsets count from the byte before the data.
    fn base(&self) -> usize { self.at + (self.count + 1) * self.wide as usize - 1 }
    fn offset(&self, all: Bytes, i: usize) -> Option<usize> {
        Some(all.part(self.at + i * self.wide as usize, self.wide as usize)?.0.iter().fold(0, |n, &b| n << 8 | b as usize))
    }
    fn get(&self, all: Bytes, i: usize) -> Option<Range<usize>> {
        if i >= self.count { return None; }
        let part = self.base().checked_add(self.offset(all, i)?)?..self.base().checked_add(self.offset(all, i + 1)?)?;
        (part.start <= part.end && part.end <= all.0.len()).then_some(part)
    }
}

/// The offsets are from the table's own beginning.
pub struct Cff { table: Range<usize>, shapes: Index, common: Index, /** The programs that a glyph's part of the font has. */ own: Vec<Index>, /** Which part each glyph is of, when there are several. */ parts: Option<usize>, names: usize, /** The font's dictionary, and those of its parts. */ top: Range<usize>, dicts: Index, strings: Index }

impl Cff {
    pub fn new(data: &[u8], table: Range<usize>) -> Result<Self, Bad> {
        let all = Bytes(data.get(table.clone()).ok_or(Bad::Cut("CFF"))?);
        Self::read(all, table).ok_or(Bad::Cut("CFF"))
    }

    fn read(all: Bytes, table: Range<usize>) -> Option<Self> {
        if all.u8(0)? != 1 { return None; }
        let names = Index::new(all, all.u8(2)? as usize)?;
        let tops = Index::new(all, names.end)?;
        let strings = Index::new(all, tops.end)?;
        let common = Index::new(all, strings.end)?;
        let top = tops.get(all, 0)?;
        let shapes = Index::new(all, number(all, top.clone(), 17, 0)?)?;
        let private = |dict: Range<usize>| -> Option<Index> {
            let (Some(len), Some(at)) = (number(all, dict.clone(), 18, 0), number(all, dict, 18, 1)) else { return Some(Index::default()) };
            let end = at.checked_add(len).filter(|&end| end <= all.0.len())?;
            match number(all, at..end, 19, 0) { Some(subrs) => Index::new(all, at + subrs), None => Some(Index::default()) }
        };
        let mut dicts = Index::default();
        let (own, parts) = match (number(all, top.clone(), 0x0C24, 0), number(all, top.clone(), 0x0C25, 0)) {
            (Some(array), Some(select)) => {
                let array = Index::new(all, array)?;
                dicts = array;
                ((0..array.count.min(256)).map(|i| private(array.get(all, i)?)).collect::<Option<Vec<_>>>()?, Some(select))
            }
            _ => (alloc::vec![private(top.clone())?], None),
        };
        Some(Self { table, shapes, common, own, parts, names: number(all, top.clone(), 15, 0).unwrap_or(0), top, dicts, strings })
    }

    pub fn glyphs(&self) -> usize { self.shapes.count }

    // Which part of the font a glyph is of.
    fn part(&self, all: Bytes, glyph: usize) -> Option<usize> {
        let Some(at) = self.parts else { return Some(0) };
        match all.u8(at)? {
            0 => all.u8(at + 1 + glyph).map(usize::from),
            3 => {
                let (mut low, mut high) = (0, all.u16(at + 1)? as usize);
                while low + 1 < high { let mid = (low + high) / 2; if all.u16(at + 3 + 3 * mid)? as usize <= glyph { low = mid; } else { high = mid; } }
                all.u8(at + 5 + 3 * low).map(usize::from)
            }
            _ => None,
        }
    }

    /// Whether its glyphs are known by numbers and not by names.
    pub fn is_numbered(&self, data: &[u8]) -> bool { self.all(data).is_some_and(|all| number(all, self.top.clone(), 0x0C1E, 0).is_some()) }
    fn all<'a>(&self, data: &'a [u8]) -> Option<Bytes<'a>> { data.get(self.table.clone()).map(Bytes) }

    /// The glyph with this number, or with the name that has this number.
    pub fn glyph(&self, data: &[u8], id: u16) -> Option<u16> { self.named(self.all(data)?, id).map(|glyph| glyph as u16) }

    /// The number of a name that is not one of the 391 that every font has.
    pub fn own_name(&self, data: &[u8], name: &[u8]) -> Option<u16> {
        let all = self.all(data)?;
        (0..self.strings.count).find(|&i| self.strings.get(all, i).is_some_and(|text| all.0[text] == *name)).map(|i| (391 + i) as u16)
    }

    /// The glyph that a code stands for by the font itself.
    pub fn encoded(&self, data: &[u8], code: u8) -> Option<u16> {
        let all = self.all(data)?;
        let at = number(all, self.top.clone(), 16, 0).unwrap_or(0);
        // The standard encoding; the expert one is of fonts of small capitals and is taken for it.
        if at < 2 { return self.glyph(data, standard(code as usize)).filter(|&glyph| glyph != 0); }
        let (format, count) = (all.u8(at)?, all.u8(at + 1)? as usize);
        let mut next = at + 2;
        let mut found = None;
        if format & 0x7F == 0 {
            found = (0..count).find(|&i| all.u8(next + i) == Some(code)).map(|i| i as u16 + 1);
            next += count;
        } else {
            let mut glyph = 1u16;
            for _ in 0..count {
                let (first, more) = (all.u8(next)?, all.u8(next + 1)?);
                next += 2;
                if code >= first && code - first <= more { found = Some(glyph + (code - first) as u16); }
                glyph = glyph.checked_add(more as u16 + 1)?;
            }
        }
        // Codes told one by one beside the others.
        if format & 0x80 != 0 { for i in 0..all.u8(next)? as usize { if all.u8(next + 1 + 3 * i) == Some(code) { found = self.glyph(data, all.u16(next + 2 + 3 * i)?); } } }
        found
    }

    /// What makes text units of the font's own, for a glyph: a font of parts may have a matrix in each.
    pub fn matrix(&self, data: &[u8], glyph: u16) -> [f64; 6] {
        let own = || -> Option<[f64; 6]> {
            let all = self.all(data)?;
            let part = self.part(all, glyph as usize).and_then(|part| self.dicts.get(all, part)).and_then(|dict| fractions(all, dict, 0x0C07));
            Some(match (fractions(all, self.top.clone(), 0x0C07), part) {
                (Some(o), Some([a, b, c, d, e, f])) => [a * o[0] + b * o[2], a * o[1] + b * o[3], c * o[0] + d * o[2], c * o[1] + d * o[3], e * o[0] + f * o[2] + o[4], e * o[1] + f * o[3] + o[5]],
                (one, other) => one.or(other)?,
            })
        };
        own().filter(|m| m[0] * m[3] - m[1] * m[2] != 0.0).unwrap_or([0.001, 0.0, 0.0, 0.001, 0.0, 0.0])
    }

    // The glyph that has the name `sid`.
    fn named(&self, all: Bytes, sid: u16) -> Option<usize> {
        if sid == 0 { return Some(0); }
        // The first set of names that need not be told: glyph n is name n.
        if self.names == 0 { return (sid <= 228 && (sid as usize) < self.shapes.count).then_some(sid as usize); }
        let (format, mut at, mut glyph) = (all.u8(self.names)?, self.names + 1, 1);
        while glyph < self.shapes.count {
            let first = all.u16(at)?;
            let more = match format { 0 => 0, 1 => { at += 1; all.u8(at + 1)? as u16 } 2 => { at += 2; all.u16(at)? } _ => return None };
            at += 2;
            if sid >= first && sid - first <= more { return Some(glyph + (sid - first) as usize).filter(|&g| g < self.shapes.count); }
            glyph += more as usize + 1;
        }
        None
    }

    /// Gives the outline of a glyph of the file `data`; `None`: its program is broken.
    pub fn outline(&self, data: &[u8], glyph: u16, pen: &mut dyn Pen) -> Option<()> {
        let all = Bytes(data.get(self.table.clone())?);
        let mut run = Run { cff: self, all, pen, x: 0, y: 0, open: false, stack: Vec::with_capacity(48), stems: 0, wide: false, kept: [0; 32], steps: 0, points: 0 };
        run.glyph(glyph as usize, true)
    }
}

/// Number `which` of the operands of `operator` (0x0C00 and more: the two-byte ones) in a dictionary.
fn number(all: Bytes, dict: Range<usize>, operator: u16, which: usize) -> Option<usize> {
    let (mut at, mut operands) = (dict.start, [0i64; 48]);
    let mut count = 0;
    while at < dict.end {
        let b = all.u8(at)?;
        at += 1;
        let n = match b {
            0..=21 => {
                let mut found = b as u16;
                if b == 12 { found = 0x0C00 | all.u8(at)? as u16; at += 1; }
                if found == operator { return if which < count { usize::try_from(operands[which]).ok() } else { None }; }
                count = 0;
                continue;
            }
            28 => { at += 2; all.i16(at - 2)? as i64 }
            29 => { at += 4; all.u32(at - 4)? as i32 as i64 }
            // A number with a fraction, in halves of bytes to an 0xF: none that is asked for here is one.
            30 => { loop { let b = all.u8(at)?; at += 1; if b & 0x0F == 0x0F || b >> 4 == 0x0F { break; } } 0 }
            32..=246 => b as i64 - 139,
            247..=250 => { at += 1; (b as i64 - 247) * 256 + all.u8(at - 1)? as i64 + 108 }
            251..=254 => { at += 1; -(b as i64 - 251) * 256 - all.u8(at - 1)? as i64 - 108 }
            _ => return None,
        };
        if count < operands.len() { operands[count] = n; count += 1; }
    }
    None
}

/// The six numbers of an operator in a dictionary, with their fractions.
fn fractions(all: Bytes, dict: Range<usize>, operator: u16) -> Option<[f64; 6]> {
    let (mut at, mut held) = (dict.start, Vec::new());
    while at < dict.end {
        let b = all.u8(at)?;
        at += 1;
        match b {
            0..=21 => {
                let mut found = b as u16;
                if b == 12 { found = 0x0C00 | all.u8(at)? as u16; at += 1; }
                if found == operator { return held.try_into().ok(); }
                held.clear();
            }
            28 => { held.push(all.i16(at)? as f64); at += 2; }
            29 => { held.push(all.u32(at)? as i32 as f64); at += 4; }
            30 => {
                // Digits in halves of bytes: 10 is the point, 11 and 12 come before the power of ten, 14 is a minus.
                let (mut whole, mut minus, mut point, mut parts, mut power, mut sign, mut in_power) = (0f64, false, false, 0i32, 0i32, 1, false);
                'digits: loop {
                    let b = all.u8(at)?;
                    at += 1;
                    for half in [b >> 4, b & 15] {
                        match half {
                            0..=9 if in_power => power = (power * 10 + half as i32).min(400),
                            0..=9 => { whole = whole * 10.0 + half as f64; if point { parts += 1; } }
                            10 => point = true, 11 => in_power = true, 12 => { in_power = true; sign = -1; } 14 => minus = true,
                            _ => break 'digits,
                        }
                    }
                }
                let by = (sign * power - parts).clamp(-300, 300);
                let ten = (0..by.unsigned_abs()).fold(1f64, |n, _| n * 10.0);
                let n = if by < 0 { whole / ten } else { whole * ten };
                held.push(if minus { -n } else { n });
            }
            32..=246 => held.push(b as f64 - 139.0),
            247..=250 => { held.push((b as f64 - 247.0) * 256.0 + all.u8(at)? as f64 + 108.0); at += 1; }
            251..=254 => { held.push(-(b as f64 - 251.0) * 256.0 - all.u8(at)? as f64 - 108.0); at += 1; }
            _ => return None,
        }
        if held.len() > 48 { return None; }
    }
    None
}

/// The names of the standard encoding's codes, by which a glyph is made of two others.
pub fn standard(code: usize) -> u16 {
    const RUNS: [(usize, usize, u16); 14] = [(32, 126, 1), (161, 175, 96), (177, 180, 111), (182, 189, 115), (191, 191, 123), (193, 200, 124), (202, 203, 132), (205, 208, 134),
        (225, 225, 138), (227, 227, 139), (232, 235, 140), (241, 241, 144), (245, 245, 145), (248, 251, 146)];
    RUNS.iter().find(|r| (r.0..=r.1).contains(&code)).map_or(0, |r| r.2 + (code - r.0) as u16)
}

/// A glyph's program as it runs. Numbers are 16.16.
struct Run<'a> { cff: &'a Cff, all: Bytes<'a>, pen: &'a mut dyn Pen, x: i64, y: i64, open: bool, stack: Vec<i64>, stems: usize, /** The width has been seen, or it cannot come any more. */ wide: bool, kept: [i64; 32], steps: usize, points: usize }

impl Run<'_> {
    fn glyph(&mut self, glyph: usize, whole: bool) -> Option<()> {
        let program = self.cff.shapes.get(self.all, glyph)?;
        let own = *self.cff.own.get(self.cff.part(self.all, glyph)?)?;
        self.run(program, &own, 0, whole)?;
        self.shut();
        Some(())
    }
    fn shut(&mut self) { if self.open { self.pen.close(); self.open = false; } }
    // A place in 1/64 of a unit.
    fn place(n: i64) -> i32 { ((n + 512) >> 10).clamp(-(1 << 26), 1 << 26) as i32 }
    fn point(&mut self, dx: i64, dy: i64) -> (i32, i32) {
        // Sums stay within what numbers of 16.16 can be by far.
        (self.x, self.y) = ((self.x + dx).clamp(-1 << 40, 1 << 40), (self.y + dy).clamp(-1 << 40, 1 << 40));
        self.points += 1;
        (Self::place(self.x), Self::place(self.y))
    }
    fn go(&mut self, dx: i64, dy: i64) { self.shut(); let (x, y) = self.point(dx, dy); self.pen.move_to(x, y); self.open = true; }
    // A font that draws before it has moved begins where it is.
    fn begin(&mut self) { if !self.open { self.go(0, 0); } }
    fn line(&mut self, dx: i64, dy: i64) { self.begin(); let (x, y) = self.point(dx, dy); self.pen.line_to(x, y); }
    fn curve(&mut self, d: [i64; 6]) {
        self.begin();
        let (a, b, c) = (self.point(d[0], d[1]), self.point(d[2], d[3]), self.point(d[4], d[5]));
        self.pen.curve_to(a.0, a.1, b.0, b.1, c.0, c.1);
    }
    /// The first operator that clears the numbers may have the glyph's width before its own `count`.
    fn width(&mut self, more: bool) { if !self.wide { self.wide = true; if more { self.stack.remove(0); } } }
    fn hints(&mut self) { self.width(self.stack.len() % 2 == 1); self.stems += self.stack.len() / 2; self.stack.clear(); }

    /// Runs a part of a program; `Some(true)`: the glyph has ended.
    fn run(&mut self, program: Range<usize>, own: &Index, deep: usize, whole: bool) -> Option<bool> {
        if deep > DEEPEST { return None; }
        let (mut at, all) = (program.start, self.all);
        while at < program.end {
            self.steps += 1;
            if self.steps > MOST_STEPS || self.points > MOST_POINTS || self.stack.len() > MOST_NUMBERS { return None; }
            let b = all.u8(at)?;
            at += 1;
            match b {
                28 => { self.stack.push((all.i16(at)? as i64) << 16); at += 2; }
                32..=246 => self.stack.push((b as i64 - 139) << 16),
                247..=250 => { self.stack.push(((b as i64 - 247) * 256 + all.u8(at)? as i64 + 108) << 16); at += 1; }
                251..=254 => { self.stack.push((-(b as i64 - 251) * 256 - all.u8(at)? as i64 - 108) << 16); at += 1; }
                255 => { self.stack.push(all.u32(at)? as i32 as i64); at += 4; }
                1 | 3 | 18 | 23 => self.hints(),
                19 | 20 => { self.hints(); at += self.stems.div_ceil(8); }
                10 | 29 => {
                    let list = if b == 10 { *own } else { self.cff.common };
                    let bias = match list.count { 0..=1239 => 107, 1240..=33_899 => 1131, _ => 32_768 };
                    let program = list.get(all, usize::try_from((self.stack.pop()? >> 16) + bias).ok()?)?;
                    if self.run(program, own, deep + 1, whole)? { return Some(true); }
                }
                11 => return Some(false),
                14 => {
                    // Two glyphs in one, by their codes: the base, and what stands over it.
                    let parts = self.stack.len() >= 4;
                    self.width(self.stack.len() == 1 || self.stack.len() == 5);
                    if parts && whole {
                        let n = |i: usize| self.stack[i];
                        let (dx, dy, base, over) = (n(0), n(1), standard((n(2) >> 16) as usize), standard((n(3) >> 16) as usize));
                        self.shut();
                        for (sid, x, y) in [(base, 0, 0), (over, dx, dy)] {
                            (self.x, self.y, self.stems, self.wide) = (x, y, 0, false);
                            self.stack.clear();
                            let glyph = self.cff.named(all, sid)?;
                            self.glyph(glyph, false)?;
                        }
                    }
                    return Some(true);
                }
                12 => { let b = all.u8(at)?; at += 1; self.other(b)?; }
                _ => { self.draw(b)?; self.stack.clear(); }
            }
        }
        // A program that just ends is taken for a finished one.
        Some(deep == 0)
    }

    fn draw(&mut self, operator: u8) -> Option<()> {
        match operator {
            21 => { self.width(self.stack.len() > 2); let (x, y) = (*self.stack.first()?, *self.stack.get(1)?); self.go(x, y); return Some(()); }
            22 => { self.width(self.stack.len() > 1); let x = *self.stack.first()?; self.go(x, 0); return Some(()); }
            4 => { self.width(self.stack.len() > 1); let y = *self.stack.first()?; self.go(0, y); return Some(()); }
            _ => {}
        }
        let n = core::mem::take(&mut self.stack);
        let six = |c: &[i64]| [c[0], c[1], c[2], c[3], c[4], c[5]];
        match operator {
            5 => for d in n.chunks_exact(2) { self.line(d[0], d[1]); },
            6 | 7 => for (i, &d) in n.iter().enumerate() { if (i % 2 == 0) == (operator == 6) { self.line(d, 0); } else { self.line(0, d); } },
            8 => for c in n.chunks_exact(6) { self.curve(six(c)); },
            24 => { // Curves, then a line.
                let curves = n.len().checked_sub(2)? / 6 * 6;
                for c in n[..curves].chunks_exact(6) { self.curve(six(c)); }
                self.line(n[curves], n[curves + 1]);
            }
            25 => { // Lines, then a curve.
                let lines = n.len().checked_sub(6)? / 2 * 2;
                for d in n[..lines].chunks_exact(2) { self.line(d[0], d[1]); }
                self.curve(six(&n[lines..]));
            }
            26 | 27 => { // Curves that begin and end upright, or level; the first may lean.
                let (mut lean, rest) = if n.len() % 4 == 1 { (n[0], &n[1..]) } else { (0, &n[..]) };
                for c in rest.chunks_exact(4) {
                    self.curve(if operator == 26 { [lean, c[0], c[1], c[2], 0, c[3]] } else { [c[0], lean, c[1], c[2], c[3], 0] });
                    lean = 0;
                }
            }
            30 | 31 => { // Curves that begin level and end upright, then the other way round.
                let (mut level, last) = (operator == 31, n.len() / 4);
                for (i, c) in n.chunks_exact(4).enumerate() {
                    let lean = if i + 1 == last && n.len() % 4 == 1 { n[n.len() - 1] } else { 0 };
                    self.curve(if level { [c[0], 0, c[1], c[2], lean, c[3]] } else { [0, c[0], c[1], c[2], c[3], lean] });
                    level = !level;
                }
            }
            // An operator that the format does not have draws nothing.
            _ => {}
        }
        self.stack = n;
        Some(())
    }

    /// The operators of two bytes: flat curves, and sums.
    fn other(&mut self, operator: u8) -> Option<()> {
        let n = &mut self.stack;
        match operator {
            34..=37 => {
                let d = |i: usize| n.get(i).copied();
                let (a, b) = match operator {
                    35 => ([d(0)?, d(1)?, d(2)?, d(3)?, d(4)?, d(5)?], [d(6)?, d(7)?, d(8)?, d(9)?, d(10)?, d(11)?]),
                    34 => ([d(0)?, 0, d(1)?, d(2)?, d(3)?, 0], [d(4)?, 0, d(5)?, -d(2)?, d(6)?, 0]),
                    36 => ([d(0)?, d(1)?, d(2)?, d(3)?, d(4)?, 0], [d(5)?, 0, d(6)?, d(7)?, d(8)?, -(d(1)? + d(3)? + d(7)?)]),
                    _ => {
                        let (dx, dy) = (d(0)? + d(2)? + d(4)? + d(6)? + d(8)?, d(1)? + d(3)? + d(5)? + d(7)? + d(9)?);
                        // The last number is of the way that is the longer one; the other way comes back.
                        let (x, y) = if dx.abs() > dy.abs() { (d(10)?, -dy) } else { (-dx, d(10)?) };
                        ([d(0)?, d(1)?, d(2)?, d(3)?, d(4)?, d(5)?], [d(6)?, d(7)?, d(8)?, d(9)?, x, y])
                    }
                };
                self.stack.clear();
                self.curve(a);
                self.curve(b);
            }
            9 => { let a = n.pop()?; n.push(a.abs()); }
            10 | 11 | 12 | 24 | 3 | 4 | 15 => {
                let (b, a) = (n.pop()?, n.pop()?);
                n.push(fit(match operator { 10 => a + b, 11 => a - b, 12 => if b == 0 { return None } else { (a << 16) / b }, 24 => (a * b) >> 16, 3 => one(a != 0 && b != 0), 4 => one(a != 0 || b != 0), _ => one(a == b) }));
            }
            5 => { let a = n.pop()?; n.push(one(a == 0)); }
            14 => { let a = n.pop()?; n.push(-a); }
            18 => { n.pop()?; }
            20 => { let (i, value) = (n.pop()?, n.pop()?); *self.kept.get_mut(usize::try_from(i >> 16).ok()?)? = value; }
            21 => { let i = n.pop()?; n.push(*self.kept.get(usize::try_from(i >> 16).ok()?)?); }
            22 => { let (v2, v1, s2, s1) = (n.pop()?, n.pop()?, n.pop()?, n.pop()?); n.push(if v1 <= v2 { s1 } else { s2 }); }
            // A glyph looks the same every time.
            23 => n.push(1 << 15),
            26 => { let a = n.pop()?; n.push(((a.max(0) as u64) << 16).isqrt() as i64); }
            27 => { let a = *n.last()?; n.push(a); }
            28 => { let (b, a) = (n.pop()?, n.pop()?); n.push(b); n.push(a); }
            29 => { let i = n.pop()?.max(0) >> 16; n.push(*n.get(n.len().checked_sub(1 + i as usize)?)?); }
            30 => {
                let (by, count) = (n.pop()? >> 16, usize::try_from(n.pop()? >> 16).ok()?);
                let from = n.len().checked_sub(count)?;
                if count > 0 { n[from..].rotate_right(by.rem_euclid(count as i64) as usize); }
            }
            // One the format does not have.
            _ => n.clear(),
        }
        Some(())
    }
}

fn one(yes: bool) -> i64 { if yes { 1 << 16 } else { 0 } }
// Sums are held to what a number of 16.16 can be.
fn fit(n: i64) -> i64 { n.clamp(i32::MIN as i64, i32::MAX as i64) }

const _: () = assert!(UNIT == 64); // `Run::place` makes 1/64 of a unit
