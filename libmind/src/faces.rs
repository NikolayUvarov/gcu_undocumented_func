//! The fonts a page is set in (266-APP-0325): PT Serif and PT Mono, then Arimo for what they have not, all of them a part of
//! the program. Characters become glyphs in their places, and glyphs become dots with smooth edges. A book's own fonts come
//! before them (266-APP-0326), each read when a text first asks for it. What no font has is taken from the system's own. For
//! `read` and `write`. No system calls: tested on the host by tests/read_page_host.rs.
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::font16;
use crate::opentype::{Font, Pen, UNIT};
use crate::raster::{Mask, Raster, Rule, Scale};
use crate::shape::{unseen, Shaper};

/// Widths are in these parts of a pixel.
pub const PIXEL: i32 = 64;
/// A glyph is drawn at one of so many places across a pixel.
const PLACES: i32 = 4;
/// The dots of glyphs kept, at most.
const HELD: usize = 4 << 20;
/// The bytes of a book's own fonts, at most.
const OWN: usize = 16 << 20;

/// What a font a book brings is said to be: the number of its family's name, how bold it is (400: plain), and whether it is
/// slanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typeface { pub family: u32, pub weight: u16, pub slanted: bool }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face { #[default] Plain, Italic, Bold, BoldItalic, Mono, /** Letters without serifs. */ Sans, SansItalic, SansBold, SansBoldItalic }

impl Face {
    pub fn bold(self) -> Self { match self { Face::Plain => Face::Bold, Face::Italic => Face::BoldItalic, Face::Sans => Face::SansBold, Face::SansItalic => Face::SansBoldItalic, other => other } }
    /// Slanted, or upright among what is slanted.
    pub fn slanted(self) -> Self { match self { Face::Plain => Face::Italic, Face::Italic => Face::Plain, Face::Bold => Face::BoldItalic, Face::BoldItalic => Face::Bold, Face::Mono => Face::Mono, Face::Sans => Face::SansItalic, Face::SansItalic => Face::Sans, Face::SansBold => Face::SansBoldItalic, Face::SansBoldItalic => Face::SansBold } }
    fn is_bold(self) -> bool { matches!(self, Face::Bold | Face::BoldItalic | Face::SansBold | Face::SansBoldItalic) }
    fn is_slanted(self) -> bool { matches!(self, Face::Italic | Face::BoldItalic | Face::SansItalic | Face::SansBoldItalic) }
}

/// How a character is set: its font, and the height of an em in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Way { pub face: Face, pub size: u16, /** Of the book's own fonts, 0 for none. */ pub family: u32, /** A title's letters are not made bold if its font has no bold ones. */ pub title: bool }

/// Letters: those of a font by its number, ours before the book's; made slanted or bold where the font has none that are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Letters { pub font: u8, pub leant: bool, pub heavy: bool }
impl Letters {
    // Arimo has no slanted letters here: they are leant.
    fn ours(face: Face) -> Self { if face as u8 >= SANS { Self { font: SANS + u8::from(face.is_bold()), leant: face.is_slanted(), heavy: false } } else { Self { font: face as u8, leant: false, heavy: false } } }
}
/// Arimo's number, the bold one's after it.
const SANS: u8 = Face::Mono as u8 + 1;

/// A font of the book: what became of its file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Unread, /** Asked for by a text. */ Wanted, /** Its number; whether all its letters are of a width. */ Read(u8, bool), No }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape { Glyph(Letters, u16), /** The system's own font. */ Cell(char), Nothing }

/// A glyph on a line: the character it begins with, where it stands from the line's beginning, and how far it reaches;
/// `up`: above the line (parts of a pixel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Set { pub at: usize, pub x: i32, pub advance: i32, pub up: i32, pub size: u16, pub shape: Shape }

/// Dots to draw on, `width` a row.
pub struct Dots<'a> { pub dots: &'a mut [u32], pub width: usize, pub height: usize }

impl Dots<'_> {
    pub fn fill(&mut self, x: i32, y: i32, width: i32, height: i32, colour: u32) {
        let (right, bottom) = ((x + width).clamp(0, self.width as i32) as usize, (y + height).clamp(0, self.height as i32) as usize);
        let x = (x.max(0) as usize).min(right);
        for y in y.max(0) as usize..bottom { self.dots[y * self.width + x..y * self.width + right].fill(colour); }
    }
    /// A mask's dots over what is there, its own place moved by (`x`, `y`).
    pub fn lay(&mut self, mask: &Mask, x: i32, y: i32, colour: u32) {
        let (left, top) = (mask.left + x, mask.top + y);
        for (row, cover) in mask.cover.chunks_exact(mask.width.max(1)).enumerate() {
            let y = top + row as i32;
            if y < 0 || y >= self.height as i32 { continue; }
            for (column, &cover) in cover.iter().enumerate() {
                let x = left + column as i32;
                if cover == 0 || x < 0 || x >= self.width as i32 { continue; }
                let dot = &mut self.dots[y as usize * self.width + x as usize];
                *dot = mixed(*dot, colour, cover as u32);
            }
        }
    }
}

/// `part` of 255 of `over`, and the rest of `under`.
pub fn mixed(under: u32, over: u32, part: u32) -> u32 {
    let one = |shift: u32| ((under >> shift & 255) * (255 - part) + (over >> shift & 255) * part + 127) / 255 << shift;
    one(16) | one(8) | one(0)
}

pub struct Fonts {
    shapers: Vec<Shaper>, masks: BTreeMap<(Shape, u32, u8), Mask>, held: usize, raster: Raster,
    /// Whether the book's own fonts are used; what they are, their bytes that are held, and for a face of a family which of
    /// them come first, each leant or made heavy if it has to be.
    own: bool, files: Vec<(Typeface, State)>, bytes: usize, order: BTreeMap<(u32, Face), Vec<(usize, bool, bool)>>,
    /// What there is to say of the fonts read last.
    pub said: Vec<String>,
}

/// What a character is set as: a glyph of a font for the character given, a space of so many parts of 60 of an em, or one of
/// the system's font; the size, and how far up.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Chosen { kind: Kind, size: u16, up: i32 }
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Letters(Letters), Space(u8), Cell }

impl Fonts {
    pub fn new() -> Self {
        // The files are the program's own: they are fonts. One for each `Face`, and then Arimo, upright and bold.
        let shapers = crate::letters::FILES.iter().filter_map(|&file| Font::new(file, 0).ok()).map(Shaper::new).collect();
        Self { shapers, masks: BTreeMap::new(), held: 0, raster: Raster::new(Scale::new(PIXEL, 1)), own: false, files: Vec::new(), bytes: 0, order: BTreeMap::new(), said: Vec::new() }
    }

    /// The fonts of the book that is set, and whether they are to be used.
    pub fn of_book(&mut self, all: &[Typeface], own: bool) {
        self.own = own;
        if !self.files.is_empty() || all.is_empty() { return; }
        self.files = all.iter().map(|&face| (face, State::Unread)).collect();
        for one in all {
            for face in [Face::Plain, Face::Italic, Face::Bold, Face::BoldItalic, Face::Mono] {
                let (slanted, bold) = (face.is_slanted(), face.is_bold());
                let mut order: Vec<usize> = (0..all.len()).filter(|&nth| all[nth].family == one.family).collect();
                order.sort_by_key(|&nth| (all[nth].slanted != slanted, far(all[nth].weight, bold)));
                self.order.insert((one.family, face), order.into_iter().map(|nth| (nth, slanted && !all[nth].slanted, bold && all[nth].weight < 600)).collect());
            }
        }
    }

    /// Reads the fonts of the book that a text asked for; whether there were any, and it is to be set again.
    pub fn bring(&mut self, file: &dyn Fn(usize) -> Result<Vec<u8>, &'static str>) -> bool {
        let mut any = false;
        for nth in 0..self.files.len() {
            if self.files[nth].1 != State::Wanted { continue; }
            any = true;
            let read = file(nth).and_then(|bytes| {
                let size = bytes.len();
                if self.bytes + size > OWN { return Err("is one too many: those before it take 16 MB"); }
                Font::new(bytes, 0).map(|font| (font, size)).map_err(|_| "is damaged, or of a kind not read here")
            });
            let (face, count) = (self.files[nth].0, self.files.len());
            let what = format!("FONT {} OF {} OF THE BOOK ({}{})", nth + 1, count, face.weight, if face.slanted { ", SLANTED" } else { "" });
            self.files[nth].1 = match read {
                Ok((font, size)) => {
                    let wide = |ch: char| font.glyph(ch).map(|glyph| font.advance(glyph));
                    let even = wide('i').is_some() && wide('i') == wide('M');
                    self.bytes += size;
                    self.shapers.push(Shaper::new(font));
                    self.said.push(format!("{}: {} BYTES", what, size));
                    State::Read((self.shapers.len() - 1) as u8, even)
                }
                Err(why) => { self.said.push(format!("{} {}", what, why.to_uppercase())); State::No }
            };
        }
        any
    }

    fn has(&self, font: u8, ch: char) -> bool { self.shapers[font as usize].font().glyph(ch).is_some() }

    // The letters a character is set in, and the character whose glyph is: the first font of the family that has it, else ours.
    fn letters(&mut self, ch: char, way: Way) -> Option<(Letters, char)> {
        let Self { order, files, shapers, .. } = self;
        for &(nth, leant, heavy) in order.get(&(way.family, way.face)).filter(|_| self.own).into_iter().flatten() {
            let (font, even) = match files[nth].1 { State::Read(font, even) => (font, even), State::No => continue, _ => { files[nth].1 = State::Wanted; break } };
            // A program keeps its columns.
            if way.face == Face::Mono && !even { continue; }
            let has = |ch: char| shapers[font as usize].font().glyph(ch).is_some();
            // Few fonts that are cut down to a book's letters have this space.
            let ch = if ch == '\u{A0}' && !has(ch) { ' ' } else { ch };
            if has(ch) || unseen(ch) { return Some((Letters { font, leant, heavy: heavy && !way.title }, ch)); }
        }
        let ours = Letters::ours(way.face);
        (self.has(ours.font, ch) || unseen(ch)).then_some((ours, ch))
    }

    // The letters of what the face has not: those of a program, or of Arimo, which has Greek and Hebrew.
    fn other(&self, ch: char, face: Face) -> Option<Letters> {
        let (bold, leant) = (u8::from(face.is_bold()), face.is_slanted());
        [(Face::Mono as u8, false), (SANS + bold, leant), (SANS, leant)].into_iter().find(|&(font, _)| self.has(font, ch)).map(|(font, leant)| Letters { font, leant, heavy: false })
    }

    // How a character is set, and the character whose glyph is.
    fn choose(&mut self, ch: char, way: Way) -> (Chosen, char) {
        // Small figures are the font's own made smaller, all of one height: it has but three of them.
        let (figure, size, up) = match raised(ch) { Some(figure) => (figure, (way.size * 5 / 8).max(1), way.size as i32 * PIXEL * 21 / 64), None => (ch, way.size, 0) };
        let (kind, ch) = match self.letters(figure, way) {
            Some((letters, ch)) => (Kind::Letters(letters), ch),
            None => (if let Some(wide) = space(ch) { Kind::Space(wide) } else { self.other(ch, way.face).map_or(Kind::Cell, Kind::Letters) }, ch),
        };
        (Chosen { kind, size, up }, ch)
    }

    /// A text on one line, and its width; `way` says how each character is set.
    pub fn set(&mut self, text: &[char], way: &dyn Fn(usize) -> Way) -> (Vec<Set>, i32) {
        let (mut all, mut x, mut from, mut run) = (Vec::with_capacity(text.len()), 0, 0, Vec::new());
        while from < text.len() {
            let (chosen, first) = self.choose(text[from], way(from));
            run.clear();
            run.push(first);
            while let Some(&ch) = text.get(from + run.len()) {
                let (next, ch) = self.choose(ch, way(from + run.len()));
                if next != chosen { break; }
                run.push(ch);
            }
            let (size, up) = (chosen.size, chosen.up);
            match chosen.kind {
                Kind::Letters(letters) => {
                    let shaper = &mut self.shapers[letters.font as usize];
                    let scale = Scale::new(size as i32 * PIXEL, shaper.font().units());
                    // Summed in units, so that a line is as wide as its letters whatever their number.
                    let mut units = 0;
                    for one in shaper.shape(&run) {
                        let at = scale.across(units);
                        units += one.advance;
                        all.push(Set { at: from + one.at, x: x + at + scale.across(one.x), advance: scale.across(units) - at, up: up + scale.across(one.y), size, shape: Shape::Glyph(letters, one.glyph) });
                    }
                    x += scale.across(units);
                }
                kind => for (i, &ch) in run.iter().enumerate() {
                    let (advance, shape) = match kind { Kind::Space(wide) => (size as i32 * PIXEL * wide as i32 / 60, Shape::Nothing), _ => (cell(size).0 as i32 * PIXEL, Shape::Cell(ch)) };
                    all.push(Set { at: from + i, x, advance, up, size, shape });
                    x += advance;
                },
            }
            from += run.len();
        }
        (all, x)
    }

    /// A font by its number.
    pub fn font(&self, nth: u8) -> &Font { self.shapers[nth as usize].font() }

    /// The width of a character alone.
    pub fn width(&mut self, ch: char, way: Way) -> i32 { self.set(&[ch], &|_| way).1 }

    /// Draws a glyph of a line that begins at `x` (parts of a pixel) and stands on row `y`.
    pub fn draw(&mut self, to: &mut Dots, set: &Set, x: i32, y: i32, colour: u32) {
        self.draw_of(to, set.shape, set.size as u32 * PIXEL as u32, x + set.x, y - (set.up + PIXEL / 2).div_euclid(PIXEL), colour);
    }
    /// The same of any size, which is in parts of a pixel as `x` is.
    pub fn draw_of(&mut self, to: &mut Dots, shape: Shape, size: u32, x: i32, y: i32, colour: u32) {
        if shape == Shape::Nothing { return; }
        let x = x + PIXEL / PLACES / 2;
        let place = (x & (PIXEL - 1)) / (PIXEL / PLACES);
        let key = (shape, size, place as u8);
        if !self.masks.contains_key(&key) {
            let mask = self.mask(shape, size, place * (PIXEL / PLACES));
            if self.held + mask.cover.len() > HELD { self.masks.clear(); self.held = 0; }
            self.held += mask.cover.len();
            self.masks.insert(key, mask);
        }
        to.lay(&self.masks[&key], x.div_euclid(PIXEL), y, colour);
    }

    fn mask(&mut self, shape: Shape, size: u32, left: i32) -> Mask {
        match shape {
            Shape::Glyph(letters, glyph) => {
                let font = self.shapers[letters.font as usize].font();
                let scale = Scale { left, ..Scale::new(size as i32, font.units()) }.fitted(font.measures().x_height);
                self.raster.again(scale);
                // A bold letter is made of two, the second a little to the right.
                for aside in [0, font.units() as i32 * UNIT / 30].into_iter().take(1 + letters.heavy as usize) {
                    if !font.outline(glyph, &mut Made { to: &mut self.raster, aside, leant: letters.leant }) { return Mask::default(); }
                }
                let most = (4 * size / PIXEL as u32 + 8) as usize;
                self.raster.fill(most, most, Rule::NonZero).unwrap_or_default()
            }
            Shape::Cell(ch) if outline(ch).is_some() => {
                self.raster.again(Scale { left, ..Scale::new(size as i32 * 9 / 16, 80) });
                for part in outline(ch).unwrap_or_default() {
                    for (nth, &(x, y)) in part.iter().enumerate() { if nth == 0 { self.raster.move_to(x * UNIT, y * UNIT) } else { self.raster.line_to(x * UNIT, y * UNIT) } }
                    self.raster.close();
                }
                let most = (4 * size / PIXEL as u32 + 8) as usize;
                self.raster.fill(most, most, Rule::NonZero).unwrap_or_default()
            }
            Shape::Cell(ch) => { let (width, height) = cell(((size + PIXEL as u32 / 2) / PIXEL as u32) as u16); stretched(ch, width, height) }
            Shape::Nothing => Mask::default(),
        }
    }
}

// How far a weight is from a plain one or from a bold one, as CSS chooses: a lighter one for the plain before one that is
// bold, a heavier one for the bold before one that is not.
fn far(weight: u16, bold: bool) -> u16 {
    match (bold, weight) { (false, 400..=500) => weight - 400, (false, ..400) => 500 - weight, (false, _) => weight, (true, 700..) => weight - 700, (true, _) => 1700u16.saturating_sub(weight) }
}

/// An outline moved to the right, and leant if it is to be.
struct Made<'a> { to: &'a mut Raster, aside: i32, leant: bool }
impl Made<'_> { fn x(&self, x: i32, y: i32) -> i32 { x.saturating_add(self.aside).saturating_add(if self.leant { (y as i64 * 7 / 32) as i32 } else { 0 }) } }
impl Pen for Made<'_> {
    fn move_to(&mut self, x: i32, y: i32) { self.to.move_to(self.x(x, y), y); }
    fn line_to(&mut self, x: i32, y: i32) { self.to.line_to(self.x(x, y), y); }
    fn quad_to(&mut self, x1: i32, y1: i32, x: i32, y: i32) { self.to.quad_to(self.x(x1, y1), y1, self.x(x, y), y); }
    fn curve_to(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, x: i32, y: i32) { self.to.curve_to(self.x(x1, y1), y1, self.x(x2, y2), y2, self.x(x, y), y); }
    fn close(&mut self) { self.to.close(); }
}

/// The outline of a sign that no font here has, or that the system's font has in few dots: corners in tenths of the dots of a
/// cell of that font, from the line it stands on up.
pub fn outline(ch: char) -> Option<&'static [&'static [(i32, i32)]]> {
    const BOX: &[(i32, i32)] = &[(4, -6), (76, -6), (76, 66), (4, 66)];
    const WITHIN: &[(i32, i32)] = &[(10, 60), (70, 60), (70, 0), (10, 0)];
    Some(match ch {
        '☐' => &[BOX, WITHIN],
        '☑' => &[BOX, WITHIN, &[(16, 25), (35, 4), (67, 47), (60, 53), (35, 18), (23, 31)]],
        '☒' => &[BOX, WITHIN, &[(15, 11), (21, 5), (65, 49), (59, 55)], &[(59, 5), (65, 11), (21, 55), (15, 49)]],
        '✓' | '✔' => &[&[(6, 30), (30, 2), (74, 70), (64, 76), (29, 22), (15, 39)]],
        '✗' | '✘' => &[&[(9, 9), (18, 0), (71, 63), (62, 72)], &[(62, 0), (71, 9), (18, 72), (9, 63)]],
        _ => return None,
    })
}

// The pixels a character of the system's font takes among letters of a size.
fn cell(size: u16) -> (usize, usize) { let width = (size as usize * 9 / 16).max(4); (width, 2 * width) }

/// A glyph of the system's font in so many pixels: the share of each that is lit, told at 16 of its points.
pub fn stretched(ch: char, width: usize, height: usize) -> Mask {
    let glyph = font16::glyph(ch);
    let lit = |x: usize, y: usize| glyph[y * 16 / (4 * height)] >> (7 - x * 8 / (4 * width)) & 1;
    let cover = (0..width * height).map(|at| { let (x, y) = (at % width * 4, at / width * 4); ((0..16).map(|i| lit(x + i % 4, y + i / 4) as u32).sum::<u32>() * 255 / 16) as u8 }).collect();
    // Its letters stand on the twelfth of its rows.
    Mask { left: 0, top: -((height * 12 / 16) as i32), width, height, cover }
}

// A small figure's own.
fn raised(ch: char) -> Option<char> {
    Some(match ch { '⁰' => '0', '¹' => '1', '²' => '2', '³' => '3', '⁴'..='⁹' => char::from(b'4' + (ch as u32 - '⁴' as u32) as u8), _ => return None })
}

// The width of a space a font may lack, in parts of 60 of an em.
fn space(ch: char) -> Option<u8> {
    Some(match ch { '\u{2000}' | '\u{2002}' | '\u{2007}' => 30, '\u{2001}' | '\u{2003}' | '\u{3000}' => 60, '\u{2004}' => 20, '\u{2005}' | '\u{205F}' => 15, '\u{2006}' => 10, '\u{2008}' | '\u{2009}' | '\u{202F}' => 12, '\u{200A}' => 6, _ => return None })
}
