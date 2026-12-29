//! Characters of a line made into glyphs in their places (256-APP-0324), by a font's own rules: `GSUB` (ligatures, forms by
//! what stands beside) and `GPOS` or `kern` (pairs closer or farther, accents over their letters). For writing from left to
//! right whose letters stand alone: Latin, Cyrillic, Greek, Armenian, Georgian, ideographs. Arabic, Hebrew and the scripts
//! of India are not set as they should be.

use crate::opentype::{Bytes, Font};
use alloc::vec::Vec;

/// A glyph of a line: the character it begins with, how far the next one lies, and how far it is moved itself (units, y up).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Placed { pub glyph: u16, pub at: usize, pub advance: i32, pub x: i32, pub y: i32 }

/// What a font may do with each character of a text, so that a bad font ends: rules tried (honest fonts take up to
/// 330 of them), and rules within rules.
const MOST_STEPS: usize = 1024;
const DEEPEST: usize = 8;
const MOST_LOOKUPS: usize = 1024;
/// A text may become this many times longer.
const GROWS: usize = 4;

const FORMS: [&[u8; 4]; 7] = [b"ccmp", b"locl", b"rlig", b"calt", b"clig", b"liga", b"rclt"];
const PLACES: [&[u8; 4]; 6] = [b"kern", b"mark", b"mkmk", b"dist", b"abvm", b"blwm"];

const BASE: u8 = 1;
const LIGATURE: u8 = 2;
const MARK: u8 = 3;

/// A rule of a font: its table's place in `GSUB` or `GPOS`.
type Lookup = usize;

struct Plan { script: [u8; 4], forms: Vec<Lookup>, places: Vec<Lookup>, /** `kern` pairs are used, `GPOS` having none. */ old: bool, /** Accents have places of their own. */ marks: bool }

/// A font with its rules by script.
pub struct Shaper { font: Font, plans: Vec<Plan> }

/// The script of a character, as OpenType calls it; `None`: one of any script.
pub fn script(c: char) -> Option<[u8; 4]> {
    Some(*match c as u32 {
        0x41..=0x5A | 0x61..=0x7A | 0xAA | 0xBA | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x2B8 | 0x1D00..=0x1D25 | 0x1E00..=0x1EFF | 0x2C60..=0x2C7F | 0xA722..=0xA7FF | 0xFB00..=0xFB06 => b"latn",
        0x370..=0x3FF | 0x1F00..=0x1FFF => b"grek",
        0x400..=0x52F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => b"cyrl",
        0x531..=0x58F | 0xFB13..=0xFB17 => b"armn",
        0x591..=0x5F4 | 0xFB1D..=0xFB4F => b"hebr",
        0x600..=0x6FF | 0x750..=0x77F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => b"arab",
        0x10A0..=0x10FF | 0x1C90..=0x1CBF | 0x2D00..=0x2D2F => b"geor",
        0x3041..=0x309F | 0x30A1..=0x30FF => b"kana",
        0x2E80..=0x2FDF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF => b"hani",
        0xAC00..=0xD7A3 | 0x1100..=0x11FF => b"hang",
        _ => return None,
    })
}

/// Marks that stand on the letter before them.
pub fn mark(c: char) -> bool { matches!(c as u32, 0x300..=0x36F | 0x483..=0x489 | 0x591..=0x5BD | 0x610..=0x61A | 0x64B..=0x65F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20F0 | 0xFE20..=0xFE2F) }
/// Characters that say how a text is set and are not seen.
pub fn unseen(c: char) -> bool { matches!(c as u32, 0xAD | 0x34F | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0xFE00..=0xFE0F | 0xFEFF | 0..=0x1F | 0x7F..=0x9F) }

impl Shaper {
    pub fn new(font: Font) -> Self { Self { font, plans: Vec::new() } }
    pub fn font(&self) -> &Font { &self.font }

    /// The glyphs of a text on one line. A character that the font has not is its glyph 0.
    pub fn shape(&mut self, text: &[char]) -> Vec<Placed> {
        let mut placed = Vec::with_capacity(text.len());
        let mut from = 0;
        while from < text.len() {
            // A run goes on until a letter of another script; what is of no script belongs to the letters before it.
            let mut own = None;
            let mut to = from;
            while to < text.len() {
                let next = script(text[to]);
                if own.is_some() && next.is_some() && next != own { break; }
                own = own.or(next);
                to += 1;
            }
            self.run(&text[from..to], from, own.unwrap_or(*b"DFLT"), &mut placed);
            from = to;
        }
        placed
    }

    fn run(&mut self, text: &[char], from: usize, script: [u8; 4], placed: &mut Vec<Placed>) {
        let plan = match self.plans.iter().position(|p| p.script == script) { Some(i) => i, None => { self.plans.push(plan(&self.font, script)); self.plans.len() - 1 } };
        let (plan, font) = (&self.plans[plan], &self.font);
        let gdef = font.table(b"GDEF");
        let classes = gdef.u16(4).filter(|&at| at != 0).and_then(|at| gdef.from(at as usize));
        let mut line = Line { gsub: font.table(b"GSUB"), gpos: font.table(b"GPOS"), gdef, classes, items: Vec::with_capacity(text.len()), steps: MOST_STEPS * (text.len() + 32), ligatures: 0, longest: text.len() * GROWS + 64 };
        for (i, &c) in text.iter().enumerate() {
            let glyph = font.glyph(c).unwrap_or(0);
            let class = line.class(glyph).unwrap_or(if mark(c) { MARK } else { BASE });
            line.items.push(Item { glyph, at: from + i, class, seen: !unseen(c), over: unseen(c) && c != '\u{200C}', ..Item::default() });
        }
        for &lookup in &plan.forms { line.all(line.gsub, lookup, true); }
        for item in &mut line.items { item.advance = font.advance(item.glyph) as i32; }
        for &lookup in &plan.places { line.all(line.gpos, lookup, false); }
        if plan.old { line.pairs(font.table(b"kern")); }
        line.finish(font, plan.marks);
        placed.extend(line.items.iter().map(|i| Placed { glyph: i.glyph, at: i.at, advance: i.advance, x: i.x, y: i.y }));
    }
}

// The rules of a font for a script, in their order.
fn plan(font: &Font, script: [u8; 4]) -> Plan {
    let (forms, _) = rules(font.table(b"GSUB"), script, &FORMS);
    let (places, has) = rules(font.table(b"GPOS"), script, &PLACES);
    Plan { script, forms, places, old: !has[0], marks: has[1] }
}

fn rules(table: Bytes, script: [u8; 4], wanted: &[&[u8; 4]]) -> (Vec<Lookup>, Vec<bool>) {
    let mut has = alloc::vec![false; wanted.len()];
    let mut order: Vec<u16> = Vec::new();
    let mut gather = || -> Option<Bytes> {
        let (scripts, features, lookups) = (table.from(table.u16(4)? as usize)?, table.from(table.u16(6)? as usize)?, table.from(table.u16(8)? as usize)?);
        let named = |tag: [u8; 4]| (0..scripts.u16(0)? as usize).find(|i| scripts.part(2 + 6 * i, 4).is_some_and(|t| t.0 == tag)).and_then(|i| scripts.from(scripts.u16(6 + 6 * i)? as usize));
        let script = named(script).or_else(|| named(*b"DFLT")).or_else(|| named(*b"dflt")).or_else(|| named(*b"latn"))?;
        let language = script.from(script.u16(0).filter(|&at| at != 0)? as usize)?;
        for i in 0..language.u16(4)? as usize {
            let at = 2 + 6 * language.u16(6 + 2 * i)? as usize;
            let tag = features.part(at, 4)?;
            let Some(which) = wanted.iter().position(|w| tag.0 == *w) else { continue };
            has[which] = true;
            let feature = features.from(features.u16(at + 4)? as usize)?;
            order.extend((0..feature.u16(2)? as usize).map_while(|i| feature.u16(4 + 2 * i)));
        }
        Some(lookups)
    };
    let Some(lookups) = gather() else { return (Vec::new(), has) };
    order.sort_unstable();
    order.dedup();
    order.truncate(MOST_LOOKUPS);
    let base = table.u16(8).unwrap_or(0) as usize;
    (order.iter().filter(|&&i| lookups.u16(0).is_some_and(|n| i < n)).filter_map(|&i| Some(base + lookups.u16(2 + 2 * i as usize)? as usize)).collect(), has)
}

/// A glyph on its way: its class, the ligature it is part of or stands on and which part, and the glyph it is fixed to.
#[derive(Clone, Copy, Default)]
struct Item { glyph: u16, at: usize, class: u8, seen: bool, /** The rules go on over it: unseen, and no sign to keep letters apart. */ over: bool, ligature: u16, part: u8, advance: i32, x: i32, y: i32, on: Option<usize> }

struct Line<'a> { gsub: Bytes<'a>, gpos: Bytes<'a>, gdef: Bytes<'a>, classes: Option<Bytes<'a>>, items: Vec<Item>, /** Those that are left. */ steps: usize, ligatures: u16, longest: usize }

/// Where a glyph stands in a table's list of glyphs.
fn covered(table: Bytes, at: usize, glyph: u16) -> Option<usize> {
    let list = table.from(table.u16(at).filter(|&at| at != 0)? as usize)?;
    let count = list.u16(2)? as usize;
    let (mut low, mut high) = (0, count);
    match list.u16(0)? {
        1 => { while low < high { let mid = (low + high) / 2; match list.u16(4 + 2 * mid)? { g if g == glyph => return Some(mid), g if g < glyph => low = mid + 1, _ => high = mid } } None }
        2 => {
            while low < high { let mid = (low + high) / 2; if list.u16(6 + 6 * mid)? < glyph { low = mid + 1; } else { high = mid; } }
            let first = list.u16(4 + 6 * low).filter(|&first| low < count && first <= glyph)?;
            Some(list.u16(8 + 6 * low)? as usize + (glyph - first) as usize)
        }
        _ => None,
    }
}
/// The class of a glyph in a list of classes; 0 for one that is not in it.
fn class_in(list: Bytes, glyph: u16) -> u16 {
    let find = || match list.u16(0)? {
        1 => { let i = glyph.checked_sub(list.u16(2)?)?; if i < list.u16(4)? { list.u16(6 + 2 * i as usize) } else { None } }
        2 => {
            let (mut low, mut high) = (0, list.u16(2)? as usize);
            let count = high;
            while low < high { let mid = (low + high) / 2; if list.u16(6 + 6 * mid)? < glyph { low = mid + 1; } else { high = mid; } }
            if low < count && list.u16(4 + 6 * low)? <= glyph { list.u16(8 + 6 * low) } else { None }
        }
        _ => None,
    };
    find().unwrap_or(0)
}
fn class_at(table: Bytes, at: usize, glyph: u16) -> u16 { table.u16(at).filter(|&at| at != 0).and_then(|at| table.from(at as usize)).map_or(0, |list| class_in(list, glyph)) }

/// A place that an accent and its letter have in common.
fn anchor(table: Bytes, at: usize) -> Option<(i32, i32)> { let a = table.from(table.u16(at).filter(|&at| at != 0)? as usize)?; Some((a.i16(2)? as i32, a.i16(4)? as i32)) }

/// How a glyph is moved, by a value of `format` at `at`; and how long such a value is.
fn moves(table: Bytes, at: usize, format: u16) -> Option<[i32; 3]> {
    let (mut at, mut value) = (at, [0; 4]);
    for (i, v) in value.iter_mut().enumerate() { if format & 1 << i != 0 { *v = table.i16(at)? as i32; at += 2; } }
    Some([value[0], value[1], value[2]])
}
fn length(format: u16) -> usize { 2 * (format & 0xFF).count_ones() as usize }

impl<'a> Line<'a> {
    // The class a font gives a glyph; `None`: it has no classes at all.
    fn class(&self, glyph: u16) -> Option<u8> { self.classes.map(|c| class_in(c, glyph).min(255) as u8) }

    // Whether a lookup with these flags passes over a glyph.
    fn passed(&self, item: &Item, flags: u16, set: u16) -> bool {
        if item.over { return true; }
        match item.class {
            BASE => flags & 2 != 0,
            LIGATURE => flags & 4 != 0,
            MARK if flags & 8 != 0 => true,
            MARK if flags & 0x10 != 0 => !self.gdef.u16(12).filter(|&at| at != 0).and_then(|at| self.gdef.from(at as usize)).is_some_and(|sets| {
                // The lists of a set lie at offsets of four bytes.
                let Some(list) = (if set < sets.u16(2).unwrap_or(0) { sets.u32(4 + 4 * set as usize) } else { None }).and_then(|at| sets.from(at as usize)) else { return false };
                listed(list, item.glyph)
            }),
            MARK if flags >> 8 != 0 => self.gdef.u16(10).filter(|&at| at != 0).and_then(|at| self.gdef.from(at as usize)).map_or(0, |list| class_in(list, item.glyph)) != flags >> 8,
            _ => false,
        }
    }

    // Tries a rule at each glyph of the line.
    fn all(&mut self, table: Bytes<'a>, lookup: Lookup, forms: bool) {
        let Some(rule) = table.from(lookup) else { return };
        let mut i = 0;
        while i < self.items.len() {
            if self.steps == 0 { return; }
            i = self.at(table, rule, i, forms, 0).unwrap_or(i + 1).max(i + 1);
        }
    }

    // Applies a rule at a glyph; the glyph to go on from, when it did something.
    fn at(&mut self, table: Bytes<'a>, rule: Bytes<'a>, i: usize, forms: bool, deep: usize) -> Option<usize> {
        if deep > DEEPEST { return None; }
        let (kind, flags, count) = (rule.u16(0)?, rule.u16(2)?, rule.u16(4)? as usize);
        let set = if flags & 0x10 != 0 { rule.u16(6 + 2 * count).unwrap_or(0) } else { 0 };
        self.step()?;
        if self.passed(self.items.get(i)?, flags, set) { return None; }
        for n in 0..count {
            self.step()?;
            let Some(mut part) = rule.u16(6 + 2 * n).and_then(|at| rule.from(at as usize)) else { continue };
            let mut kind = kind;
            // One kind only says where the rule itself lies.
            if kind == if forms { 7 } else { 9 } {
                let (Some(inner), Some(far)) = (part.u16(2), part.u32(4).and_then(|at| part.from(at as usize))) else { continue };
                (kind, part) = (inner, far);
            }
            let look = Look { flags, set };
            let done = match (forms, kind) {
                (true, 1) => self.single(part, i),
                (true, 2) => self.several(part, i),
                (true, 3) => self.other(part, i),
                (true, 4) => self.ligature(part, i, look),
                (true, 5) | (false, 7) => self.context(table, part, i, look, forms, false, deep),
                (true, 6) | (false, 8) => self.context(table, part, i, look, forms, true, deep),
                (false, 1) => self.moved(part, i),
                (false, 2) => self.pair(part, i, look),
                (false, 4..=6) => self.fixed(part, i, kind, look),
                _ => None,
            };
            if done.is_some() { return done; }
        }
        None
    }

    // One more thing tried; `None` when it has been enough for the line.
    fn step(&mut self) -> Option<()> { self.steps = self.steps.checked_sub(1)?; Some(()) }
    fn next(&self, mut i: usize, look: Look) -> Option<usize> { loop { i += 1; if !self.passed(self.items.get(i)?, look.flags, look.set) { return Some(i); } } }
    fn before(&self, mut i: usize, look: Look) -> Option<usize> { loop { i = i.checked_sub(1)?; if !self.passed(&self.items[i], look.flags, look.set) { return Some(i); } } }

    fn put(&mut self, i: usize, glyph: u16) {
        let class = self.class(glyph).unwrap_or(self.items[i].class);
        let item = &mut self.items[i];
        (item.glyph, item.class) = (glyph, class);
    }

    // One glyph for another.
    fn single(&mut self, t: Bytes, i: usize) -> Option<usize> {
        let glyph = self.items[i].glyph;
        let n = covered(t, 2, glyph)?;
        let new = if t.u16(0)? == 1 { glyph.wrapping_add(t.u16(4)?) } else { if n >= t.u16(4)? as usize { return None; } t.u16(6 + 2 * n)? };
        self.put(i, new);
        Some(i + 1)
    }
    // The first of the other forms of a glyph.
    fn other(&mut self, t: Bytes, i: usize) -> Option<usize> {
        let set = t.from(t.u16(6 + 2 * covered(t, 2, self.items[i].glyph)?)? as usize)?;
        self.put(i, set.u16(2).filter(|_| set.u16(0) > Some(0))?);
        Some(i + 1)
    }
    // Several glyphs for one, or none.
    fn several(&mut self, t: Bytes, i: usize) -> Option<usize> {
        let set = t.from(t.u16(6 + 2 * covered(t, 2, self.items[i].glyph)?)? as usize)?;
        let count = set.u16(0)? as usize;
        if self.items.len() + count > self.longest { return None; }
        let glyphs = set.part(2, 2 * count)?;
        let old = self.items[i];
        if count == 0 { self.items.remove(i); return Some(i); }
        for n in 0..count {
            let glyph = glyphs.u16(2 * n)?;
            if n > 0 { self.items.insert(i + n, old); }
            self.put(i + n, glyph);
        }
        Some(i + count)
    }
    // One glyph for several.
    fn ligature(&mut self, t: Bytes, i: usize, look: Look) -> Option<usize> {
        let set = t.from(t.u16(6 + 2 * covered(t, 2, self.items[i].glyph)?)? as usize)?;
        for n in 0..set.u16(0)? as usize {
            self.step()?;
            let Some(one) = set.u16(2 + 2 * n).and_then(|at| set.from(at as usize)) else { continue };
            let (Some(glyph), Some(count)) = (one.u16(0), one.u16(2)) else { continue };
            let mut parts = alloc::vec![i];
            for k in 1..count as usize {
                match self.next(parts[k - 1], look) { Some(j) if one.u16(2 + 2 * k) == Some(self.items[j].glyph) => parts.push(j), _ => break }
            }
            if parts.len() < count.max(1) as usize { continue; }
            // Marks alone make a mark; what stands between the parts stays and knows on which of them it stood.
            let marks = parts.iter().all(|&j| self.items[j].class == MARK);
            if !marks {
                self.ligatures = self.ligatures.wrapping_add(1).max(1);
                let (id, last) = (self.ligatures, parts[parts.len() - 1]);
                for j in i..self.items.len() {
                    let item = &mut self.items[j];
                    if item.class != MARK { if j > last { break; } continue; }
                    (item.ligature, item.part) = (id, parts.iter().filter(|&&p| p < j).count() as u8);
                }
                (self.items[i].ligature, self.items[i].part) = (id, 0);
            }
            let kept = parts.len();
            for &j in parts[1..].iter().rev() { self.items.remove(j); }
            self.put(i, glyph);
            if !marks && self.classes.is_none() { self.items[i].class = LIGATURE; }
            return Some((parts[kept - 1] + 2 - kept).max(i + 1));
        }
        None
    }

    // A glyph moved by itself.
    fn moved(&mut self, t: Bytes, i: usize) -> Option<usize> {
        let (n, format) = (covered(t, 2, self.items[i].glyph)?, t.u16(4)?);
        let by = if t.u16(0)? == 1 { moves(t, 6, format)? } else { if n >= t.u16(6)? as usize { return None; } moves(t, 8 + n * length(format), format)? };
        self.shift(i, by);
        Some(i + 1)
    }
    fn shift(&mut self, i: usize, by: [i32; 3]) { let item = &mut self.items[i]; item.x += by[0]; item.y += by[1]; item.advance += by[2]; }

    // Two glyphs moved closer or farther.
    fn pair(&mut self, t: Bytes, i: usize, look: Look) -> Option<usize> {
        let n = covered(t, 2, self.items[i].glyph)?;
        let j = self.next(i, look)?;
        let (one, two, second) = (t.u16(4)?, t.u16(6)?, self.items[j].glyph);
        let (table, at) = match t.u16(0)? {
            1 => {
                let set = t.from(t.u16(10 + 2 * n)? as usize)?;
                let wide = 2 + length(one) + length(two);
                let (mut low, mut high) = (0, set.u16(0)? as usize);
                loop {
                    if low >= high { return None; }
                    let mid = (low + high) / 2;
                    match set.u16(2 + wide * mid)? { g if g == second => break (set, 4 + wide * mid), g if g < second => low = mid + 1, _ => high = mid }
                }
            }
            2 => {
                let (a, b) = (class_at(t, 8, self.items[i].glyph) as usize, class_at(t, 10, second) as usize);
                let (first, others) = (t.u16(12)? as usize, t.u16(14)? as usize);
                // Class 0 is every glyph that is not told: another part of the rule may know it.
                if a >= first || b == 0 || b >= others { return None; }
                (t, 16 + (a * others + b) * (length(one) + length(two)))
            }
            _ => return None,
        };
        let (a, b) = (moves(table, at, one)?, moves(table, at + length(one), two)?);
        self.shift(i, a);
        self.shift(j, b);
        Some(if two != 0 { j + 1 } else { j })
    }

    // A mark put on its letter (4), on its part of a ligature (5), or on another mark (6).
    fn fixed(&mut self, t: Bytes, i: usize, kind: u16, look: Look) -> Option<usize> {
        let n = covered(t, 2, self.items[i].glyph)?;
        let me = self.items[i];
        let j = if kind == 6 {
            // What stands before it is a mark of the same letter, or none: letters are not passed over, whatever the rule says.
            let j = self.before(i, Look { flags: look.flags & !0x0E, ..look })?;
            let other = &self.items[j];
            // Marks of different parts of a ligature do not stand on one another.
            if other.class != MARK || (other.ligature, other.part) != (me.ligature, me.part) && other.ligature != 0 && me.ligature != 0 { return None; }
            j
        } else { self.before(i, Look { flags: 8, set: 0 })? };
        let (m, classes, marks, bases) = (covered(t, 4, self.items[j].glyph)?, t.u16(6)? as usize, t.from(t.u16(8)? as usize)?, t.from(t.u16(10)? as usize)?);
        let (class, mine) = (marks.u16(2 + 4 * n)? as usize, anchor(marks, 4 + 4 * n)?);
        if class >= classes || m >= bases.u16(0)? as usize { return None; }
        let its = if kind == 5 {
            let parts = bases.from(bases.u16(2 + 2 * m)? as usize)?;
            let count = parts.u16(0)? as usize;
            let part = if me.ligature != 0 && me.ligature == self.items[j].ligature && me.part > 0 { (me.part as usize).min(count) } else { count };
            anchor(parts, 2 + 2 * (part.checked_sub(1)? * classes + class))?
        } else { anchor(bases, 2 + 2 * (m * classes + class))? };
        let item = &mut self.items[i];
        (item.x, item.y, item.on) = (its.0 - mine.0, its.1 - mine.1, Some(j));
        Some(i + 1)
    }

    // Rules for a glyph by what stands around it.
    #[allow(clippy::too_many_arguments)]
    fn context(&mut self, table: Bytes<'a>, t: Bytes<'a>, i: usize, look: Look, forms: bool, chained: bool, deep: usize) -> Option<usize> {
        let format = t.u16(0)?;
        if format == 3 {
            // One rule: a list of glyphs for each place, those before first (the nearest first), those after last.
            let mut at = 2;
            let mut lists = |fixed: Option<usize>| -> Option<(usize, usize)> { let n = match fixed { Some(n) => n, None => { at += 2; t.u16(at - 2)? as usize } }; at += 2 * n; Some((at - 2 * n, n)) };
            let (before, input, after, records, count);
            if chained {
                (before, input, after) = (lists(None)?, lists(None)?, lists(None)?);
                (count, records) = (t.u16(at)? as usize, at + 2);
            } else {
                let glyphs = t.u16(2)? as usize;
                (before, input, after) = ((0, 0), (6, glyphs), (0, 0));
                (count, records) = (t.u16(4)? as usize, 6 + 2 * glyphs);
            }
            let fits = |place: usize, glyph: u16| covered(t, place, glyph).is_some();
            let found = self.matched(i, look, before.1, input.1, after.1, &|part, n, glyph| fits([before.0, input.0, after.0][part] + 2 * n, glyph))?;
            return self.nested(table, t.part(records, 4 * count)?, found, forms, deep);
        }
        let n = covered(t, 2, self.items[i].glyph)?;
        // Which of the sets of rules: by the glyph, or by its class. Classes are told in one list, or in three.
        let (own, sets) = match (format, chained) { (1, _) => (n, 4), (2, false) => (class_at(t, 4, self.items[i].glyph) as usize, 6), (2, true) => (class_at(t, 6, self.items[i].glyph) as usize, 10), _ => return None };
        if own >= t.u16(sets)? as usize { return None; }
        let set = t.from(t.u16(sets + 2 + 2 * own).filter(|&at| at != 0)? as usize)?;
        for r in 0..set.u16(0)? as usize {
            self.step()?;
            let Some(rule) = set.u16(2 + 2 * r).and_then(|at| set.from(at as usize)) else { continue };
            let read = || -> Option<_> {
                if !chained { let glyphs = rule.u16(0)?.max(1) as usize; return Some(((0, 0), (4, glyphs), (0, 0), 4 + 2 * (glyphs - 1), rule.u16(2)? as usize)); }
                let before = (2, rule.u16(0)? as usize);
                let at = 2 + 2 * before.1;
                let input = (at + 2, rule.u16(at)?.max(1) as usize);
                let at = at + 2 * input.1;
                let after = (at + 2, rule.u16(at)? as usize);
                let at = at + 2 + 2 * after.1;
                Some((before, input, after, at + 2, rule.u16(at)? as usize))
            };
            let Some((before, input, after, records, count)) = read() else { continue };
            let fits = |part: usize, n: usize, glyph: u16| {
                // The glyph the rule is for is not told again.
                let told = match part { 0 => rule.u16(before.0 + 2 * n), 1 if n == 0 => return true, 1 => rule.u16(input.0 + 2 * (n - 1)), _ => rule.u16(after.0 + 2 * n) };
                told == Some(match (format, chained) { (1, _) => glyph, (_, false) => class_at(t, 4, glyph), _ => class_at(t, 4 + 2 * part, glyph) })
            };
            let Some(found) = self.matched(i, look, before.1, input.1, after.1, &fits) else { continue };
            let Some(records) = rule.part(records, 4 * count) else { continue };
            return self.nested(table, records, found, forms, deep);
        }
        None
    }

    // The places of a rule's glyphs, when those before, of and after it are there.
    fn matched(&mut self, i: usize, look: Look, before: usize, input: usize, after: usize, fits: &dyn Fn(usize, usize, u16) -> bool) -> Option<Vec<usize>> {
        self.steps = self.steps.saturating_sub((before + input + after) / 8);
        if input == 0 || input > self.items.len() - i || !fits(1, 0, self.items[i].glyph) { return None; }
        let mut found = alloc::vec![i];
        let mut j = i;
        for n in 1..input { j = self.next(j, look)?; if !fits(1, n, self.items[j].glyph) { return None; } found.push(j); }
        for n in 0..after { j = self.next(j, look)?; if !fits(2, n, self.items[j].glyph) { return None; } }
        j = i;
        for n in 0..before { j = self.before(j, look)?; if !fits(0, n, self.items[j].glyph) { return None; } }
        Some(found)
    }

    // The rules that a rule asks for at its glyphs.
    fn nested(&mut self, table: Bytes<'a>, records: Bytes<'a>, mut found: Vec<usize>, forms: bool, deep: usize) -> Option<usize> {
        let lookups = table.from(table.u16(8)? as usize)?;
        let mut end = found[found.len() - 1] as isize + 1;
        for r in records.0.chunks_exact(4) {
            let (which, lookup) = (u16::from_be_bytes([r[0], r[1]]) as usize, u16::from_be_bytes([r[2], r[3]]) as usize);
            let Some(&at) = found.get(which) else { continue };
            if at >= self.items.len() || lookup >= lookups.u16(0)? as usize { continue; }
            let Some(rule) = lookups.u16(2 + 2 * lookup).and_then(|at| lookups.from(at as usize)) else { continue };
            let was = self.items.len();
            self.at(table, rule, at, forms, deep + 1);
            let mut more = self.items.len() as isize - was as isize;
            if more == 0 { continue; }
            // The line has grown or shrunk behind this glyph: the places after it move, new ones come in or some go.
            end += more;
            if end < at as isize { more += at as isize - end; end = at as isize; }
            let next = which + 1;
            if more > 0 {
                let new: Vec<usize> = (0..more as usize).map(|n| at + 1 + n).collect();
                for p in &mut found[next..] { *p += more as usize; }
                found.splice(next..next, new);
            } else {
                let gone = ((-more) as usize).min(found.len() - next);
                found.drain(next..next + gone);
                for p in &mut found[next..] { *p = p.saturating_sub((-more) as usize); }
            }
        }
        Some(end.max(0) as usize)
    }

    // Pairs of the old `kern` table.
    fn pairs(&mut self, kern: Bytes) {
        let mut go = || -> Option<()> {
            if kern.u16(0)? != 0 { return None; }
            let mut at = 4;
            for _ in 0..kern.u16(2)?.min(16) {
                let (length, coverage) = (kern.u16(at + 2)? as usize, kern.u16(at + 4)?);
                // Pairs of a line, moved along it, in the first format.
                if coverage & 0xFF07 == 1 {
                    let pairs = kern.from(at + 6)?;
                    let count = (pairs.u16(0)? as usize).min((pairs.0.len().saturating_sub(8)) / 6);
                    for i in 0..self.items.len() {
                        let look = Look { flags: 8, set: 0 };
                        if self.items[i].class == MARK { continue; }
                        let Some(j) = self.next(i, look) else { break };
                        let key = (self.items[i].glyph as u32) << 16 | self.items[j].glyph as u32;
                        let (mut low, mut high) = (0, count);
                        while low < high { let mid = (low + high) / 2; if pairs.u32(8 + 6 * mid)? < key { low = mid + 1; } else { high = mid; } }
                        if low < count && pairs.u32(8 + 6 * low)? == key { self.items[i].advance += pairs.i16(12 + 6 * low)? as i32; }
                    }
                }
                at += length.max(6);
            }
            Some(())
        };
        go();
    }

    // Marks take no room, and stand where they were put; those the font has no place for stand over the middle of the letter.
    fn finish(&mut self, font: &Font, placed: bool) {
        for item in &mut self.items {
            if item.class == MARK || !item.seen { item.advance = 0; }
        }
        let mut middle: Option<(usize, i32)> = None;
        for i in 0..self.items.len() {
            let item = self.items[i];
            if item.class != MARK { middle = None; }
            let on = match item.on {
                Some(j) => j,
                None if !placed && item.class == MARK && item.glyph != 0 => {
                    let base = self.before(i, Look { flags: 8, set: 0 });
                    if middle.map(|m| Some(m.0)) != Some(base) { middle = base.and_then(|j| font.bounds(self.items[j].glyph).map(|b| (j, (b[0] + b[2]) / 2))); }
                    let (Some((j, middle)), Some(own)) = (middle, font.bounds(item.glyph)) else { continue };
                    self.items[i].x = middle - (own[0] + own[2]) / 2;
                    j
                }
                None => continue,
            };
            let back: i32 = self.items[on..i].iter().map(|k| k.advance).sum();
            let (x, y) = (self.items[on].x, self.items[on].y);
            self.items[i].x += x - back;
            self.items[i].y += y;
        }
        self.items.retain(|i| i.seen);
    }
}

// Whether a glyph is in a list that has been found already.
fn listed(list: Bytes, glyph: u16) -> bool {
    let Some(count) = list.u16(2) else { return false };
    match list.u16(0) {
        Some(1) => (0..count as usize).any(|i| list.u16(4 + 2 * i) == Some(glyph)),
        Some(2) => (0..count as usize).any(|i| list.u16(4 + 6 * i).is_some_and(|from| from <= glyph) && list.u16(6 + 6 * i).is_some_and(|to| glyph <= to)),
        _ => false,
    }
}

/// The glyphs a rule passes over: its flags, and the set of marks it does not pass over.
#[derive(Clone, Copy)]
struct Look { flags: u16, set: u16 }
