//! OpenType and TrueType font files (256-APP-0324): characters to glyphs, the glyphs' measures and outlines, from `glyf`
//! or `CFF ` tables. A font may come out of a stranger's book: every read is bounded, and so is the work of a glyph.
//! Hinting instructions are not run; of a variable font only its default look is shown.

use crate::cff::Cff;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// Coordinates of an outline: 1/64 of a font's unit, y up.
pub const UNIT: i32 = 64;
/// The most a glyph may be made of, so that a bad font costs no more than a good one.
pub const MOST_POINTS: usize = 65_536;
const DEEPEST: usize = 6;
const MOST_PARTS: usize = 256;

/// Takes an outline: contours of lines and curves.
pub trait Pen {
    fn move_to(&mut self, x: i32, y: i32);
    fn line_to(&mut self, x: i32, y: i32);
    fn quad_to(&mut self, x1: i32, y1: i32, x: i32, y: i32);
    fn curve_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, x: i32, y: i32);
    fn close(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bad { /** Its first bytes are no font's. */ NotAFont, /** A table it needs is missing or cut. */ Cut(&'static str), /** Known, and not read here. */ Unknown(&'static str) }

/// Big-endian numbers of a part of a file; what lies outside is `None`.
#[derive(Clone, Copy, Default)]
pub struct Bytes<'a>(pub &'a [u8]);
impl<'a> Bytes<'a> {
    pub fn u8(self, at: usize) -> Option<u8> { self.0.get(at).copied() }
    pub fn u16(self, at: usize) -> Option<u16> { self.0.get(at..at.checked_add(2)?).map(|b| u16::from_be_bytes([b[0], b[1]])) }
    pub fn i16(self, at: usize) -> Option<i16> { self.u16(at).map(|n| n as i16) }
    pub fn u32(self, at: usize) -> Option<u32> { self.0.get(at..at.checked_add(4)?).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) }
    pub fn from(self, at: usize) -> Option<Bytes<'a>> { self.0.get(at..).map(Bytes) }
    pub fn part(self, at: usize, len: usize) -> Option<Bytes<'a>> { self.0.get(at..at.checked_add(len)?).map(Bytes) }
}

/// Where a table lies in the file; empty when the font has none.
type Table = core::ops::Range<usize>;

/// How a font looks, by its own words (`OS/2`, `head`, `name`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Style { pub family: String, pub weight: u16, pub italic: bool, pub fixed: bool }

/// Measures of the whole font, in its units; `descent` is below the line and positive.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Measures { pub ascent: i32, pub descent: i32, pub gap: i32, pub x_height: i32, pub capital: i32, pub underline: i32, pub thickness: i32 }

/// A font file: a part of the program, or read into memory.
#[derive(Clone)]
pub enum File { Fixed(&'static [u8]), Held(Rc<Vec<u8>>) }

impl core::ops::Deref for File { type Target = [u8]; fn deref(&self) -> &[u8] { match self { File::Fixed(data) => data, File::Held(data) => data } } }
impl From<&'static [u8]> for File { fn from(data: &'static [u8]) -> Self { File::Fixed(data) } }
impl From<Vec<u8>> for File { fn from(data: Vec<u8>) -> Self { File::Held(Rc::new(data)) } }

/// The font packed in a WOFF file (W3C, "WOFF File Format 1.0"), of `most` bytes at most: its tables unpacked and in a list
/// as other fonts have them.
pub fn unpacked(data: &[u8], most: usize) -> Result<Vec<u8>, Bad> {
    let file = Bytes(data);
    if file.u32(0) != Some(0x774F_4646) { return Err(Bad::NotAFont); }
    let count = file.u16(12).filter(|count| (1..=256).contains(count)).ok_or(Bad::Cut("its list of tables"))? as usize;
    let mut out = Vec::new();
    // How many tables there are, told four times over.
    let near = 1 << count.ilog2();
    out.extend_from_slice(file.part(4, 4).ok_or(Bad::Cut("its list of tables"))?.0);
    for n in [count, near * 16, near.ilog2() as usize, (count - near) * 16] { out.extend_from_slice(&(n as u16).to_be_bytes()); }
    let list = out.len();
    out.resize(list + 16 * count, 0);
    for i in 0..count {
        let record = file.part(44 + 20 * i, 20).ok_or(Bad::Cut("its list of tables"))?;
        let number = |at: usize| record.u32(at).unwrap_or(0) as usize;
        let (at, len) = (out.len(), number(12));
        let packed = file.part(number(4), number(8)).ok_or(Bad::Cut("a packed table"))?.0;
        if at.saturating_add(len) > most { return Err(Bad::Unknown("a font too large")); }
        if packed.len() == len { out.extend_from_slice(packed); } else {
            let whole = crate::inflate::zlib(packed, &mut |part| { let fits = out.len() + part.len() <= at + len; if fits { out.extend_from_slice(part); } fits });
            if whole.is_err() || out.len() != at + len { return Err(Bad::Cut("a packed table")); }
        }
        out.resize(out.len().next_multiple_of(4), 0);
        let own = &mut out[list + 16 * i..][..16];
        own[..4].copy_from_slice(&record.0[..4]);
        for (to, n) in own[4..].chunks_exact_mut(4).zip([number(16), at, len]) { to.copy_from_slice(&(n as u32).to_be_bytes()); }
    }
    Ok(out)
}

#[derive(Clone)]
enum Shapes { Glyf { loca: Table, glyf: Table, long: bool }, Cff(Rc<Cff>) }

#[derive(Clone)]
pub struct Font {
    data: File,
    tables: Rc<Vec<([u8; 4], Table)>>,
    units: u16,
    glyphs: u16,
    /// The part of `hmtx` with a width for each glyph.
    wide: u16,
    hmtx: Table,
    /// The table of characters chosen, its format, and whether it is a symbol font's.
    cmap: (Table, u16, bool),
    shapes: Shapes,
}

impl Font {
    /// The bytes of the file it is in.
    pub fn size(&self) -> usize { self.data.len() }
    /// How many fonts a file has: more than one in a collection.
    pub fn count(data: &[u8]) -> usize { if data.starts_with(b"ttcf") { Bytes(data).u32(8).map_or(0, |n| n.min(256) as usize) } else { 1 } }

    /// Font number `index` of a file.
    pub fn new(data: impl Into<File>, index: usize) -> Result<Self, Bad> {
        let data = data.into();
        let all = Bytes(&data);
        let base = if data.starts_with(b"ttcf") {
            if index >= Self::count(&data) { return Err(Bad::NotAFont); }
            all.u32(12 + 4 * index).ok_or(Bad::Cut("ttcf"))? as usize
        } else if index == 0 { 0 } else { return Err(Bad::NotAFont) };
        match all.u32(base) {
            Some(0x0001_0000 | 0x7472_7565 | 0x4F54_544F) => {} // 1.0, "true", "OTTO"
            Some(0x774F_4646) => return Err(Bad::Unknown("a font packed for the web (WOFF)")),
            Some(0x774F_4632) => return Err(Bad::Unknown("a font packed for the web (WOFF2)")),
            _ => return Err(Bad::NotAFont),
        }
        let count = all.u16(base + 4).ok_or(Bad::Cut("its list of tables"))?;
        let mut tables = Vec::with_capacity(count.min(64) as usize);
        for i in 0..count as usize {
            let Some(record) = all.part(base + 12 + 16 * i, 16) else { break };
            let (at, len) = (record.u32(8).unwrap_or(0) as usize, record.u32(12).unwrap_or(0) as usize);
            // A table that runs over the end is taken as far as it goes.
            if at < data.len() { tables.push(([record.0[0], record.0[1], record.0[2], record.0[3]], at..at.saturating_add(len).min(data.len()))); }
        }
        let table = |tag: &[u8; 4]| tables.iter().find(|t| t.0 == *tag).map(|t| t.1.clone());
        let need = |tag: &'static str, bytes: &[u8; 4]| table(bytes).ok_or(Bad::Cut(tag));
        let head = Bytes(&data[need("head", b"head")?]);
        let units = head.u16(18).filter(|u| (16..=16_384).contains(u)).ok_or(Bad::Cut("head"))?;
        let glyphs = Bytes(&data[need("maxp", b"maxp")?]).u16(4).ok_or(Bad::Cut("maxp"))?;
        let hhea = Bytes(&data[need("hhea", b"hhea")?]);
        let hmtx = need("hmtx", b"hmtx")?;
        let wide = hhea.u16(34).ok_or(Bad::Cut("hhea"))?.min(glyphs).min((hmtx.len() / 4) as u16);
        if wide == 0 { return Err(Bad::Cut("hmtx")); }
        let shapes = match (table(b"glyf"), table(b"loca"), table(b"CFF ")) {
            (Some(glyf), Some(loca), _) => Shapes::Glyf { loca, glyf, long: head.i16(50) == Some(1) },
            (_, _, Some(cff)) => Shapes::Cff(Rc::new(Cff::new(&data, cff)?)),
            _ if table(b"CFF2").is_some() => return Err(Bad::Unknown("a variable font of cubic curves (CFF2)")),
            _ => return Err(Bad::Cut("glyf")),
        };
        let cmap = table(b"cmap").and_then(|t| choose(Bytes(&data[t.clone()]), t.start)).unwrap_or((0..0, 0, false));
        Ok(Self { units, glyphs, wide, hmtx, cmap, shapes, tables: Rc::new(tables), data })
    }

    /// A table's bytes as they are in the file; none if it has none.
    pub fn table(&self, tag: &[u8; 4]) -> Bytes<'_> { Bytes(self.tables.iter().find(|t| t.0 == *tag).map_or(&[], |t| &self.data[t.1.clone()])) }
    /// Units of the em, which a size is told by.
    pub fn units(&self) -> u16 { self.units }
    pub fn glyphs(&self) -> u16 { self.glyphs }

    /// The glyph of a character; `None`: the font has none.
    pub fn glyph(&self, c: char) -> Option<u16> {
        let (table, format, symbols) = &self.cmap;
        let map = Bytes(&self.data[table.clone()]);
        let found = lookup(map, *format, c as u32).or_else(|| if *symbols && (c as u32) < 256 { lookup(map, *format, 0xF000 + c as u32) } else { None });
        found.filter(|&glyph| glyph != 0 && glyph < self.glyphs)
    }

    /// Whether it has any table of characters that can be read.
    pub fn has_characters(&self) -> bool { !self.cmap.0.is_empty() }

    /// The glyph of a code in one table of characters, by the table's platform and encoding: PDF files say which they mean.
    pub fn by_table(&self, platform: u16, encoding: u16, code: u32) -> Option<u16> {
        let cmap = self.table(b"cmap");
        let record = (0..cmap.u16(2)? as usize).filter_map(|i| cmap.part(4 + 8 * i, 8)).find(|record| record.u16(0) == Some(platform) && record.u16(2) == Some(encoding))?;
        let map = cmap.from(record.u32(4)? as usize)?;
        lookup(map, map.u16(0)?, code).filter(|&glyph| glyph != 0 && glyph < self.glyphs)
    }

    /// The glyph with a name of the font's own (the table `post`, version 2); the first 258 names that it need not tell are
    /// not known here.
    pub fn by_name(&self, name: &[u8]) -> Option<u16> {
        let post = self.table(b"post");
        if post.u32(0)? != 0x0002_0000 { return None; }
        let count = post.u16(32)? as usize;
        let mut at = 34 + 2 * count;
        let mut nth = 258u16;
        while let Some(len) = post.u8(at) {
            if post.part(at + 1, len as usize)?.0 == name { return (0..count).find(|&i| post.u16(34 + 2 * i) == Some(nth)).map(|i| i as u16); }
            at += 1 + len as usize;
            nth = nth.checked_add(1)?;
        }
        None
    }

    /// The font's glyphs of cubic curves, and the file they are in.
    pub fn cubic(&self) -> Option<(&[u8], &Cff)> { match &self.shapes { Shapes::Cff(cff) => Some((&self.data, cff)), _ => None } }

    /// How far the next glyph lies, in units.
    pub fn advance(&self, glyph: u16) -> u16 { Bytes(&self.data[self.hmtx.clone()]).u16(4 * glyph.min(self.wide - 1) as usize).unwrap_or(0) }
    /// Where its leftmost point lies.
    pub fn bearing(&self, glyph: u16) -> Option<i16> {
        let hmtx = Bytes(&self.data[self.hmtx.clone()]);
        if glyph < self.wide { hmtx.i16(4 * glyph as usize + 2) } else { hmtx.i16(4 * self.wide as usize + 2 * (glyph - self.wide) as usize) }
    }

    pub fn measures(&self) -> Measures {
        let (hhea, os2, post) = (self.table(b"hhea"), self.table(b"OS/2"), self.table(b"post"));
        let at = |t: Bytes, at: usize| t.i16(at).map_or(0, i32::from);
        let mut m = Measures { ascent: at(hhea, 4), descent: -at(hhea, 6), gap: at(hhea, 8), ..Measures::default() };
        // The font says that its typographic measures are the ones to use, or `hhea` is empty.
        if os2.u16(62).is_some_and(|selection| selection & 0x80 != 0) || m.ascent == 0 && m.descent == 0 {
            m = Measures { ascent: at(os2, 68), descent: -at(os2, 70), gap: at(os2, 72), ..m };
        }
        if m.ascent <= 0 { (m.ascent, m.descent) = (self.units as i32 * 4 / 5, self.units as i32 / 5); }
        if os2.u16(0).is_some_and(|version| version >= 2) { (m.x_height, m.capital) = (at(os2, 86), at(os2, 88)); }
        let top = |c: char| self.glyph(c).and_then(|glyph| self.bounds(glyph)).map_or(0, |b| b[3]);
        if m.x_height <= 0 { m.x_height = top('x'); }
        if m.capital <= 0 { m.capital = top('H'); }
        (m.underline, m.thickness) = (at(post, 8), at(post, 10));
        if m.thickness <= 0 { (m.underline, m.thickness) = (-(self.units as i32) / 10, self.units as i32 / 20); }
        m
    }

    pub fn style(&self) -> Style {
        let (os2, head) = (self.table(b"OS/2"), self.table(b"head"));
        let selection = os2.u16(62).unwrap_or(0) | head.u16(44).map_or(0, |mac| (mac & 1) << 5 | (mac & 2) >> 1);
        Style { family: self.name(16).or_else(|| self.name(1)).unwrap_or_default(), weight: os2.u16(4).filter(|w| (1..=1000).contains(w)).unwrap_or(if selection & 0x20 != 0 { 700 } else { 400 }),
                italic: selection & 0x201 != 0, fixed: self.table(b"post").u32(12).is_some_and(|fixed| fixed != 0) }
    }
    // A text of the `name` table, English before others.
    fn name(&self, wanted: u16) -> Option<String> {
        let table = self.table(b"name");
        let texts = table.from(table.u16(4)? as usize)?;
        let mut best: Option<(u8, String)> = None;
        for i in 0..table.u16(2)? as usize {
            let record = table.part(6 + 12 * i, 12)?;
            if record.u16(6) != Some(wanted) { continue; }
            let (platform, language) = (record.u16(0)?, record.u16(4)?);
            let Some(bytes) = texts.part(record.u16(10)? as usize, record.u16(8)? as usize) else { continue };
            let (rank, text) = match platform {
                0 | 3 => (if platform == 3 && language != 0x409 { 1 } else { 3 }, char::decode_utf16(bytes.0.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]]))).map(|c| c.unwrap_or('\u{FFFD}')).collect()),
                1 if bytes.0.is_ascii() => (2, bytes.0.iter().map(|&b| b as char).collect::<String>()),
                _ => continue,
            };
            if !text.is_empty() && best.as_ref().is_none_or(|b| b.0 < rank) { best = Some((rank, text)); }
        }
        best.map(|b| b.1)
    }

    /// Gives the outline of a glyph; false: the glyph is broken, and what was drawn of it is not to be shown.
    pub fn outline(&self, glyph: u16, pen: &mut dyn Pen) -> bool {
        match &self.shapes {
            Shapes::Cff(cff) => cff.outline(&self.data, glyph, pen).is_some(),
            Shapes::Glyf { .. } => {
                let mut whole = Whole { points: Vec::new(), ends: Vec::new(), parts: 0 };
                let Some(left) = self.gather(glyph, &mut whole, 0) else { return false };
                whole.draw(left * UNIT, pen);
                true
            }
        }
    }

    /// The box around a glyph in units: left, bottom, right, top. `None`: nothing is drawn.
    pub fn bounds(&self, glyph: u16) -> Option<[i32; 4]> {
        let mut bounds = Bounds::default();
        if !self.outline(glyph, &mut bounds) { return None; }
        bounds.0.map(|b| [b[0].div_euclid(UNIT), b[1].div_euclid(UNIT), -(-b[2]).div_euclid(UNIT), -(-b[3]).div_euclid(UNIT)])
    }

    /// The bytes of a glyph in `glyf`; empty for one that draws nothing.
    pub fn part(&self, glyph: u16) -> Option<Bytes<'_>> {
        let Shapes::Glyf { loca, glyf, long } = &self.shapes else { return None };
        if glyph >= self.glyphs { return None; }
        let (loca, glyph) = (Bytes(&self.data[loca.clone()]), glyph as usize);
        let (from, to) = if *long { (loca.u32(4 * glyph)? as usize, loca.u32(4 * glyph + 4)? as usize) } else { (2 * loca.u16(2 * glyph)? as usize, 2 * loca.u16(2 * glyph + 2)? as usize) };
        Bytes(&self.data[glyf.clone()]).part(from, to.checked_sub(from)?)
    }

    // The points of a glyph and of what it is made of; how far right of its place in the measures it lies, in units.
    fn gather(&self, glyph: u16, whole: &mut Whole, deep: usize) -> Option<i32> {
        let part = self.part(glyph)?;
        let mut left = part.i16(2).unwrap_or(0) as i32 - self.bearing(glyph).unwrap_or(0) as i32;
        if part.0.is_empty() { return Some(left); }
        let contours = part.i16(0)?;
        if contours >= 0 { return simple(part, contours as usize, whole).map(|_| left); }
        if deep >= DEEPEST { return None; }
        let mut at = 10;
        loop {
            whole.parts += 1;
            if whole.parts > MOST_PARTS { return None; }
            let (flags, child) = (part.u16(at)?, part.u16(at + 2)?);
            at += 4;
            let (a, b) = if flags & 1 != 0 { at += 4; if flags & 2 != 0 { (part.i16(at - 4)? as i32, part.i16(at - 2)? as i32) } else { (part.u16(at - 4)? as i32, part.u16(at - 2)? as i32) } }
                else { at += 2; if flags & 2 != 0 { (part.u8(at - 2)? as i8 as i32, part.u8(at - 1)? as i8 as i32) } else { (part.u8(at - 2)? as i32, part.u8(at - 1)? as i32) } };
            let mut turn = [1 << 14, 0, 0, 1 << 14]; // 2.14
            let next = |at: &mut usize| { *at += 2; part.i16(*at - 2).map(i32::from) };
            if flags & 0x08 != 0 { turn[0] = next(&mut at)?; turn[3] = turn[0]; }
            else if flags & 0x40 != 0 { turn[0] = next(&mut at)?; turn[3] = next(&mut at)?; }
            else if flags & 0x80 != 0 { for n in turn.iter_mut() { *n = next(&mut at)?; } }
            let first = whole.points.len();
            let own = self.gather(child, whole, deep + 1)?;
            // The measures of this part are the whole glyph's.
            if flags & 0x200 != 0 { left = own; }
            let through = |m: i32, n: i32, x: i32, y: i32| ((m as i64 * x as i64 + n as i64 * y as i64 + (1 << 13)) >> 14) as i32;
            if turn != [1 << 14, 0, 0, 1 << 14] {
                for p in &mut whole.points[first..] { (p.x, p.y) = (through(turn[0], turn[2], p.x, p.y), through(turn[1], turn[3], p.x, p.y)); }
            }
            let (dx, dy) = if flags & 2 != 0 {
                let (x, y) = (a * UNIT, b * UNIT);
                // The way to a part is turned with it only where the font asks for that.
                if flags & 0x1800 == 0x0800 { (scaled(x, turn[0], turn[1]), scaled(y, turn[2], turn[3])) } else { (x, y) }
            } else {
                // Point `b` of the part goes onto point `a` of what there is.
                let (to, from) = (whole.points[..first].get(a as usize)?, whole.points.get(first + b as usize)?);
                (to.x - from.x, to.y - from.y)
            };
            for p in &mut whole.points[first..] { (p.x, p.y) = (p.x.checked_add(dx)?, p.y.checked_add(dy)?); }
            if flags & 0x20 == 0 { return Some(left); }
        }
    }
}

// `n` times the length of (a, b), both 2.14.
fn scaled(n: i32, a: i32, b: i32) -> i32 { ((n as i64 * ((a as i64 * a as i64 + b as i64 * b as i64) as u64).isqrt() as i64 + (1 << 13)) >> 14) as i32 }

#[derive(Clone, Copy)]
struct Point { x: i32, y: i32, on: bool }
/// A glyph out of all its parts.
struct Whole { points: Vec<Point>, ends: Vec<usize>, parts: usize }

impl Whole {
    fn draw(&self, left: i32, pen: &mut dyn Pen) {
        let mut from = 0;
        for &end in &self.ends {
            let points = &self.points[from..end];
            from = end;
            // One point draws nothing.
            if points.len() < 2 { continue; }
            let at = |i: usize| { let p = points[i % points.len()]; Point { x: p.x.wrapping_sub(left), ..p } };
            let between = |a: Point, b: Point| Point { x: (a.x + b.x) >> 1, y: (a.y + b.y) >> 1, on: true };
            // It begins at a point of the curve: the first there is, or one between two others.
            let first = (0..points.len()).find(|&i| at(i).on);
            let (start, skip) = match first { Some(i) => (at(i), i + 1), None => (between(at(points.len() - 1), at(0)), 0) };
            pen.move_to(start.x, start.y);
            let count = if first.is_some() { points.len() - 1 } else { points.len() };
            let mut off: Option<Point> = None;
            for i in 0..count {
                let p = at(skip + i);
                match (off, p.on) {
                    (None, true) => pen.line_to(p.x, p.y),
                    (Some(c), true) => { pen.quad_to(c.x, c.y, p.x, p.y); off = None; }
                    (None, false) => off = Some(p),
                    (Some(c), false) => { let m = between(c, p); pen.quad_to(c.x, c.y, m.x, m.y); off = Some(p); }
                }
            }
            if let Some(c) = off { pen.quad_to(c.x, c.y, start.x, start.y); }
            pen.close();
        }
    }
}

// A glyph drawn by points of its own.
fn simple(part: Bytes, contours: usize, whole: &mut Whole) -> Option<()> {
    if contours == 0 { return Some(()); }
    let (first, mut last) = (whole.points.len(), None);
    for i in 0..contours {
        let end = part.u16(10 + 2 * i)? as usize;
        if last.is_some_and(|last| end < last) { return None; }
        last = Some(end);
        whole.ends.push(first + end + 1);
    }
    let count = last? + 1;
    if first + count > MOST_POINTS { return None; }
    let mut at = 10 + 2 * contours;
    at += 2 + part.u16(at)? as usize;
    let mut flags = Vec::with_capacity(count);
    while flags.len() < count {
        let flag = part.u8(at)?;
        at += 1;
        let again = if flag & 8 != 0 { at += 1; part.u8(at - 1)? as usize } else { 0 };
        for _ in 0..=again { if flags.len() < count { flags.push(flag); } }
    }
    let mut n = 0i32;
    for &flag in &flags {
        n += match (flag & 0x02 != 0, flag & 0x10 != 0) {
            (true, more) => { at += 1; let step = part.u8(at - 1)? as i32; if more { step } else { -step } }
            (false, true) => 0,
            (false, false) => { at += 2; part.i16(at - 2)? as i32 }
        };
        whole.points.push(Point { x: n as i16 as i32 * UNIT, y: 0, on: flag & 1 != 0 });
    }
    n = 0;
    for (i, &flag) in flags.iter().enumerate() {
        n += match (flag & 0x04 != 0, flag & 0x20 != 0) {
            (true, more) => { at += 1; let step = part.u8(at - 1)? as i32; if more { step } else { -step } }
            (false, true) => 0,
            (false, false) => { at += 2; part.i16(at - 2)? as i32 }
        };
        whole.points[first + i].y = n as i16 as i32 * UNIT;
    }
    Some(())
}

/// The box around an outline: left, bottom, right, top; of a curve its points beside it are taken too where it bends out.
#[derive(Default)]
struct Bounds(Option<[i32; 4]>);
impl Bounds {
    fn add(&mut self, x: i32, y: i32) { self.0 = Some(match self.0 { None => [x, y, x, y], Some(b) => [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)] }); }
}
impl Pen for Bounds {
    fn move_to(&mut self, x: i32, y: i32) { self.add(x, y); }
    fn line_to(&mut self, x: i32, y: i32) { self.add(x, y); }
    fn quad_to(&mut self, x1: i32, y1: i32, x: i32, y: i32) { self.add(x1, y1); self.add(x, y); }
    fn curve_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, x: i32, y: i32) { self.add(x1, y1); self.add(x2, y2); self.add(x, y); }
    fn close(&mut self) {}
}

// The best table of characters of a font: its place in the file, its format, and whether it is a symbol font's.
fn choose(cmap: Bytes, start: usize) -> Option<(Table, u16, bool)> {
    let mut best: Option<(u8, Table, u16, bool)> = None;
    for i in 0..cmap.u16(2)? as usize {
        let Some(record) = cmap.part(4 + 8 * i, 8) else { break };
        let (platform, encoding, at) = (record.u16(0)?, record.u16(2)?, record.u32(4)? as usize);
        let rank = match (platform, encoding) { (3, 10) => 6, (0, 4 | 6) => 5, (3, 1) => 4, (0, 0..=3) => 3, (3, 0) => 2, (1, 0) => 1, _ => continue };
        let Some(format) = cmap.u16(at).filter(|f| matches!(f, 0 | 4 | 6 | 10 | 12 | 13)) else { continue };
        if best.as_ref().is_none_or(|b| b.0 < rank) { best = Some((rank, start + at..start + cmap.0.len(), format, (platform, encoding) == (3, 0))); }
    }
    best.map(|(_, table, format, symbols)| (table, format, symbols))
}

fn lookup(map: Bytes, format: u16, c: u32) -> Option<u16> {
    match format {
        0 => map.u8(6 + (c < 256).then_some(c)? as usize).map(u16::from),
        4 => {
            let c = u16::try_from(c).ok()?;
            let twice = map.u16(6)? as usize & !1;
            let (ends, starts) = (14, 16 + twice);
            // The first range that ends at `c` or after it.
            let (mut low, mut high) = (0, twice / 2);
            while low < high { let mid = (low + high) / 2; if map.u16(ends + 2 * mid)? < c { low = mid + 1; } else { high = mid; } }
            if low == twice / 2 { return None; }
            let from = map.u16(starts + 2 * low)?;
            if from > c { return None; }
            let (delta, place) = (map.u16(starts + twice + 2 * low)?, starts + 2 * twice + 2 * low);
            match map.u16(place)? {
                0 => Some(c.wrapping_add(delta)),
                offset => match map.u16(place + offset as usize + 2 * (c - from) as usize)? { 0 => None, glyph => Some(glyph.wrapping_add(delta)) },
            }
        }
        6 => { let i = c.checked_sub(map.u16(6)? as u32)?; if i < map.u16(8)? as u32 { map.u16(10 + 2 * i as usize) } else { None } }
        10 => { let i = c.checked_sub(map.u32(12)?)?; if i < map.u32(16)? { map.u16(20 + 2 * i as usize) } else { None } }
        12 | 13 => {
            let (mut low, mut high) = (0, map.u32(12)?.min((map.0.len() / 12) as u32) as usize);
            while low < high { let mid = (low + high) / 2; if map.u32(16 + 12 * mid + 4)? < c { low = mid + 1; } else { high = mid; } }
            let group = map.part(16 + 12 * low, 12)?;
            let i = c.checked_sub(group.u32(0)?)?;
            if c > group.u32(4)? { return None; }
            u16::try_from(group.u32(8)?.checked_add(if format == 12 { i } else { 0 })?).ok()
        }
        _ => None,
    }
}
