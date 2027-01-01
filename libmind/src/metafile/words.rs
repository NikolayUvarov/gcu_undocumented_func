//! Words in a metafile: outlines of the program's own letters, each where the file says that it stands.
use super::{Mark, Play};
use crate::charset::{self, Charset};
use crate::font16;
use crate::opentype::{Font, Pen, UNIT};
use crate::outline::{Matrix, Path};
use crate::raster::Rule;
use crate::voice::math::{cos, sin};
use alloc::string::String;
use alloc::vec::Vec;

/// The most characters of one line.
const LONG: usize = 20_000;

/// Letters as they come in texts.
const MEAN: [char; 13] = ['e', 't', 'a', 'o', 'i', 'n', 's', 'h', 'r', 'd', 'l', 'u', ' '];

/// The font that a file asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Type {
    /// That of its lines, or below nothing that of an em; nothing: whatever there is.
    pub height: f64,
    /// How wide its letters are on average, nothing if that follows from the height.
    pub width: f64,
    /// Against the clock's hand, in degrees.
    pub turn: f64,
    pub weight: u32, pub slanted: bool, pub under: bool, pub struck: bool, pub charset: u8, pub pitch: u8, pub name: String,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look { Sans, Serif, Mono, Symbol }

/// Words, and where they are to stand.
pub struct Words<'a> {
    pub text: &'a [char], /** How far each goes on, in the records' lengths; none: as the font says. */ pub steps: Option<&'a [f64]>,
    pub at: (f64, f64), /** Left, top, right, bottom. */ pub place: [f64; 4], /** The place is filled before. */ pub filled: bool, /** Nothing goes out of it. */ pub held: bool,
}

// The system's fonts of each look, by parts of their names.
const MONO: [&str; 4] = ["courier", "mono", "consol", "terminal"];
const SERIF: [&str; 12] = ["times", "serif", "cambria", "georgia", "garamond", "palatino", "book", "roman", "century", "minion", "perpetua", "caladea"];
const SANS: [&str; 15] = ["sans", "arial", "calibri", "helvetica", "verdana", "tahoma", "segoe", "gothic", "trebuchet", "system", "carlito", "univers", "futura", "frutiger", "myriad"];

impl Type {
    fn look(&self) -> Look {
        let name = self.name.to_lowercase();
        let has = |all: &[&str]| all.iter().any(|part| name.contains(part));
        if name == "symbol" || name == "opensymbol" && self.charset == 2 { Look::Symbol } else if has(&MONO) { Look::Mono } else if has(&SANS) { Look::Sans } else if has(&SERIF) { Look::Serif } else {
            match (self.pitch & 3, self.pitch >> 4) { (1, _) | (_, 3) => Look::Mono, (_, 1) => Look::Serif, _ => Look::Sans }
        }
    }
    /// How far its lines go up and down, in parts of an em: what Liberation's fonts and Carlito say, whose letters are as wide as those of
    /// Arial, Times New Roman, Courier New and Calibri.
    fn measures(&self) -> (f64, f64) {
        if self.name.to_lowercase().contains("calibri") { return (0.9521, 0.2686); }
        match self.look() { Look::Sans => (0.9053, 0.2119), Look::Serif | Look::Symbol => (0.8911, 0.2163), Look::Mono => (0.8325, 0.3003) }
    }
    /// The fonts to look for a letter in, by their places among the program's own, and whether the first one is leant.
    fn fonts(&self) -> ([usize; 3], bool) {
        let bold = self.weight >= 600;
        let (serif, sans) = (usize::from(bold) * 2 + usize::from(self.slanted), 5 + usize::from(bold));
        match self.look() { Look::Sans => ([sans, serif, 4], self.slanted), Look::Serif | Look::Symbol => ([serif, sans, 4], false), Look::Mono => ([4, sans, serif], self.slanted) }
    }
    /// What bytes of a text mean in this font.
    pub fn letters(&self, bytes: &[u8]) -> Vec<char> {
        // Central Europe's page.
        const LATIN_2: &str = "€\u{FFFD}‚\u{FFFD}„…†‡\u{FFFD}‰Š‹ŚŤŽŹ\u{FFFD}‘’“”•–—\u{FFFD}™š›śťžź\u{A0}ˇ˘Ł¤Ą¦§¨©Ş«¬\u{AD}®Ż°±˛ł´µ¶·¸ąş»Ľ˝ľżŔÁÂĂÄĹĆÇČÉĘËĚÍÎĎĐŃŇÓÔŐÖ×ŘŮÚŰÜÝŢßŕáâăäĺćçčéęëěíîďđńňóôőö÷řůúűüýţ˙";
        let page = match self.charset { 204 => Charset::Windows1251, _ => Charset::Windows1252 };
        bytes.iter().map(|&byte| if byte < 0x80 || self.look() == Look::Symbol { byte as char } else if self.charset == 238 { LATIN_2.chars().nth(byte as usize - 0x80).unwrap_or(' ') } else { page.letter(byte).unwrap_or('\u{FFFD}') }).collect()
    }
}

/// A sign that no font has, from that of the system: its rows' dots as rectangles, in so many parts of an em.
const CELL: f64 = 16.0;
fn cell(ch: char, path: &mut Path, by: &Matrix) {
    for (row, bits) in font16::glyph(ch).iter().enumerate() {
        let mut from = 0;
        while from < 8 {
            if bits >> (7 - from) & 1 == 0 { from += 1; continue; }
            let to = (from..8).find(|at| bits >> (7 - at) & 1 == 0).unwrap_or(8);
            // Its letters stand on the twelfth of its rows.
            let (top, low) = (12.0 - row as f64, 11.0 - row as f64);
            for (nth, (x, y)) in [(from as f64, low), (to as f64, low), (to as f64, top), (from as f64, top)].into_iter().enumerate() { let (x, y) = by.at(x, y); if nth == 0 { path.move_to(x, y); } else { path.line_to(x, y); } }
            path.close();
            from = to;
        }
    }
}

/// A font's outline, put where it belongs.
struct Put<'a> { to: &'a mut Path, by: Matrix, leant: bool, at: (f64, f64) }
impl Put<'_> {
    fn place(&mut self, x: i32, y: i32) -> (f64, f64) {
        let (x, y) = (f64::from(x), f64::from(y));
        self.at = (x, y);
        self.by.at(if self.leant { x + y * 7.0 / 32.0 } else { x }, y)
    }
}
impl Pen for Put<'_> {
    fn move_to(&mut self, x: i32, y: i32) { let (x, y) = self.place(x, y); self.to.move_to(x, y); }
    fn line_to(&mut self, x: i32, y: i32) { let (x, y) = self.place(x, y); self.to.line_to(x, y); }
    fn quad_to(&mut self, x1: i32, y1: i32, x: i32, y: i32) {
        let (from, (a, b)) = (self.to.at, self.place(x1, y1));
        let (x, y) = self.place(x, y);
        let two = |end: f64, middle: f64| end + (middle - end) * 2.0 / 3.0;
        self.to.curve_to([two(from.0, a), two(from.1, b), two(x, a), two(y, b), x, y]);
    }
    fn curve_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, x: i32, y: i32) {
        let ((a, b), (c, d)) = (self.place(x1, y1), self.place(x2, y2));
        let (x, y) = self.place(x, y);
        self.to.curve_to([a, b, c, d, x, y]);
    }
    fn close(&mut self) { self.to.close(); }
}

impl Play {
    fn font(&mut self, nth: usize) -> Option<&Font> {
        let file = *crate::letters::FILES.get(nth)?;
        if self.fonts.len() <= nth { self.fonts.resize_with(nth + 1, || None); }
        let held = &mut self.fonts[nth];
        if held.is_none() { *held = Font::new(file, 0).ok(); }
        held.as_ref()
    }

    /// Words with a font, or a place that is filled, or both.
    pub fn words(&mut self, words: &Words) {
        self.settled();
        let kind = self.now.font.clone();
        let all = self.all();
        let [left, top, right, low] = words.place;
        if words.filled && left != right && top != low {
            let mut path = Path::default();
            path.rectangle(left, top, right - left, low - top);
            let ink = super::Ink { rgb: self.now.paper, how: super::How::Over };
            self.puts(Mark::Ground { path: super::moved(&path, &all), rule: Rule::NonZero, ink });
        }
        if words.text.is_empty() || words.text.len() > LONG { return; }
        // The ways along the line and up, each so many points for one of the records' lengths; letters are never seen in a mirror, and
        // are as wide as their height says.
        let ((ax, ay), (ux, uy)) = (all.way(1.0, 0.0), all.way(0.0, -1.0));
        let (long, high) = (super::length(ax, ay), super::length(ux, uy));
        if !(long > 1e-9 && high > 1e-9 && long.is_finite() && high.is_finite()) { return; }
        let (mut along, mut up) = ((ax / long, ay / long), (ux / high, uy / high));
        if ay.abs() < 1e-9 * long && along.0 < 0.0 { along = (1.0, 0.0); }
        if along.0 * up.1 - along.1 * up.0 > 0.0 { up = (-up.0, -up.1); }
        let angle = kind.turn * core::f64::consts::PI / 180.0;
        let (s, c) = if kind.turn == 0.0 { (0.0, 1.0) } else { (sin(angle), cos(angle)) };
        let (along, up) = ((along.0 * c + up.0 * s, along.1 * c + up.1 * s), (up.0 * c - along.0 * s, up.1 * c - along.1 * s));
        let (ascent, descent) = kind.measures();
        let em = if kind.height < 0.0 { -kind.height * high } else if kind.height > 0.0 { kind.height * high / (ascent + descent) } else { 12.0 };
        if !(em > 0.0 && em < super::FAR) { return; }

        let (order, leant) = kind.fonts();
        let symbols = kind.look() == Look::Symbol;
        struct One { font: usize, glyph: u16, advance: f64, units: f64, own: Option<char> }
        let mut set: Vec<One> = Vec::with_capacity(words.text.len());
        for &ch in words.text {
            let ch = if symbols { charset::symbol(ch) } else if ('\u{F020}'..='\u{F0FF}').contains(&ch) { char::from_u32(ch as u32 - 0xF000).unwrap_or(ch) } else if ch == '\u{A0}' { ' ' } else { ch };
            let mut found = None;
            for nth in order { if let Some(font) = self.font(nth) { if let Some(glyph) = font.glyph(ch) { let units = f64::from(font.units().max(1)); found = Some(One { font: nth, glyph, advance: f64::from(font.advance(glyph)) / units, units, own: None }); break; } } }
            set.push(match found {
                Some(one) => one,
                None => {
                    let unseen = ch < ' ' || crate::shape::unseen(ch);
                    let (drawn, held) = (crate::faces::outline(ch).is_some(), !unseen && font16::has(ch));
                    self.whole &= drawn || held || unseen;
                    One { font: 0, glyph: 0, advance: if drawn { 0.8 } else if unseen { 0.0 } else { 0.5 }, units: 1.0, own: (drawn || held).then_some(ch) }
                }
            });
        }
        // How far each goes on, in points, as the file says; letters that are wider than that are made narrower.
        let own: f64 = set.iter().map(|one| one.advance * em).sum();
        let steps = words.steps.filter(|steps| steps.len() == set.len());
        let said: Option<f64> = steps.map(|steps| steps.iter().sum::<f64>() * long).filter(|said| *said > 0.0);
        let wanted = if kind.width == 0.0 { 1.0 } else {
            // What Windows takes for the width of a font's letters is that of a text's, its blanks with them.
            let mut all = 0.0;
            for ch in MEAN { if let Some(font) = self.font(order[0]) { all += font.glyph(ch).map_or(0.5, |glyph| f64::from(font.advance(glyph)) / f64::from(font.units().max(1))); } }
            (kind.width.abs() * long / (all / MEAN.len() as f64 * em).max(1e-9)).clamp(0.3, 3.0)
        };
        let narrow = match said { Some(said) if own > 0.0 => wanted.min((said / own).max(0.5)), _ => wanted };
        let total = said.unwrap_or(own * narrow);

        let align = self.now.align;
        let at = if align & 1 != 0 { self.now.at } else { words.at };
        let (x, y) = all.at(at.0, at.1);
        let back = match align & 6 { 2 => total, 6 => total / 2.0, _ => 0.0 };
        let down = match align & 24 { 24 => 0.0, 8 => -descent * em, _ => ascent * em };
        let (x, y) = (x - along.0 * back - up.0 * down, y - along.1 * back - up.1 * down);
        if align & 1 != 0 {
            let on = match align & 6 { 2 => -total, 6 => 0.0, _ => total } / long;
            self.now.at.0 += on;
        }
        let box_ = |from: f64, to: f64, low: f64, high: f64, path: &mut Path| {
            let at = |a: f64, b: f64| (x + along.0 * a + up.0 * b, y + along.1 * a + up.1 * b);
            for (nth, (a, b)) in [at(from, low), at(to, low), at(to, high), at(from, high)].into_iter().enumerate() { if nth == 0 { path.move_to(a, b); } else { path.line_to(a, b); } }
            path.close();
        };
        if self.now.solid && !words.filled && self.path.is_none() {
            let mut path = Path::default();
            box_(0.0, total, -descent * em, ascent * em, &mut path);
            let ink = super::Ink { rgb: self.now.paper, how: super::How::Over };
            self.puts(Mark::Ground { path, rule: Rule::NonZero, ink });
        }
        let mut path = Path::default();
        let mut on = 0.0;
        for (nth, one) in set.iter().enumerate() {
            let size = em / one.units;
            let by = |units: f64| Matrix([along.0 * size * narrow / units, along.1 * size * narrow / units, up.0 * size / units, up.1 * size / units, x + along.0 * on, y + along.1 * on]);
            if let Some(ch) = one.own {
                // In tenths of a dot of letters of 16.
                if crate::faces::outline(ch).is_none() { cell(ch, &mut path, &by(CELL)); }
                for line in crate::faces::outline(ch).unwrap_or(&[]) { let by = by(160.0); for (nth, &(a, b)) in line.iter().enumerate() { let (a, b) = by.at(f64::from(a), f64::from(b)); if nth == 0 { path.move_to(a, b); } else { path.line_to(a, b); } } path.close(); }
            } else if one.units > 1.0 {
                let matrix = by(f64::from(UNIT));
                if let Some(font) = self.fonts.get(one.font).and_then(Option::as_ref) { font.outline(one.glyph, &mut Put { to: &mut path, by: matrix, leant: leant && one.font == order[0], at: (0.0, 0.0) }); }
            }
            on += match steps { Some(steps) if said.is_some() => steps[nth] * long, _ => one.advance * em * narrow };
            if path.steps.len() > super::MOST { self.whole = false; break; }
        }
        for (wanted, low) in [(kind.under, -0.11), (kind.struck, 0.25)] { if wanted { box_(0.0, total, low * em, (low + 0.055) * em, &mut path); } }
        if path.is_empty() { return; }
        if let Some(told) = &mut self.path { if told.steps.len() + path.steps.len() < super::MOST { told.steps.extend(path.steps.iter().copied()); told.at = path.at; } return; }

        let ink = super::Ink { rgb: self.now.ink, how: super::How::Over };
        let was = self.now.clip.clone();
        if words.held && left != right && top != low {
            // A place that holds all of it need not hold it.
            let (own, place) = (path.around(&Matrix::SAME), all.around([left, top, right, low]));
            let near = 0.02 * em;
            if own[0] < place[0] - near || own[1] < place[1] - near || own[2] > place[2] + near || own[3] > place[3] + near { self.clips_rectangle([left, top, right, low], false); }
        }
        self.puts(Mark::Ground { path, rule: Rule::NonZero, ink });
        self.now.clip = was;
    }
}
