//! The fonts a page is set in (266-APP-0325): PT Serif and PT Mono, a part of the program. Characters become glyphs in
//! their places, and glyphs become dots with smooth edges. What neither font has is taken from the system's own.
//! No system calls: tested on the host by tests/read_page_host.rs.
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use mind::font16;
use mind::opentype::Font;
use mind::raster::{Mask, Raster, Rule, Scale};
use mind::shape::{unseen, Shaper};

/// Widths are in these parts of a pixel.
pub const PIXEL: i32 = 64;
/// A glyph is drawn at one of so many places across a pixel.
const PLACES: i32 = 4;
/// The dots of glyphs kept, at most.
const HELD: usize = 4 << 20;

static FILES: [&[u8]; 5] = [
    include_bytes!("../../third_party/fonts/PTSerif-Regular.ttf"), include_bytes!("../../third_party/fonts/PTSerif-Italic.ttf"),
    include_bytes!("../../third_party/fonts/PTSerif-Bold.ttf"), include_bytes!("../../third_party/fonts/PTSerif-BoldItalic.ttf"),
    include_bytes!("../../third_party/fonts/PTMono-Regular.ttf")];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face { #[default] Plain, Italic, Bold, BoldItalic, Mono }

impl Face {
    pub fn bold(self) -> Self { match self { Face::Plain => Face::Bold, Face::Italic => Face::BoldItalic, other => other } }
    /// Slanted, or upright among what is slanted.
    pub fn slanted(self) -> Self { match self { Face::Plain => Face::Italic, Face::Italic => Face::Plain, Face::Bold => Face::BoldItalic, Face::BoldItalic => Face::Bold, Face::Mono => Face::Mono } }
}

/// How a character is set: its font, and the height of an em in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Way { pub face: Face, pub size: u16 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Shape { Glyph(Face, u16), /** The system's own font. */ Cell(char), Nothing }

/// A glyph on a line: the character it begins with, where it stands from the line's beginning, and how far it reaches;
/// `up`: above the line (parts of a pixel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Set { pub at: usize, pub x: i32, pub advance: i32, up: i32, size: u16, shape: Shape }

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

pub struct Fonts { shapers: Vec<Shaper>, masks: BTreeMap<(Shape, u16, u8), Mask>, held: usize, raster: Raster }

/// What a character is set as: a glyph of a font for the character given, a space of so many parts of 60 of an em, or one of
/// the system's font; the size, and how far up.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Chosen { kind: Kind, size: u16, up: i32 }
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Letters(Face), Space(u8), Cell }

impl Fonts {
    pub fn new() -> Self {
        // The files are the program's own: they are fonts.
        let shapers = FILES.iter().filter_map(|&file| Font::new(file, 0).ok()).map(Shaper::new).collect();
        Self { shapers, masks: BTreeMap::new(), held: 0, raster: Raster::new(Scale::new(PIXEL, 1)) }
    }

    fn has(&self, face: Face, ch: char) -> bool { self.shapers[face as usize].font().glyph(ch).is_some() }

    // How a character is set, and the character whose glyph is.
    fn choose(&self, ch: char, way: Way) -> (Chosen, char) {
        let chosen = |kind| Chosen { kind, size: way.size, up: 0 };
        // Small figures are the font's own made smaller, all of one height: it has but three of them.
        if let Some(figure) = raised(ch) { return (Chosen { size: (way.size * 5 / 8).max(1), up: way.size as i32 * PIXEL * 21 / 64, ..chosen(Kind::Letters(way.face)) }, figure); }
        if self.has(way.face, ch) || unseen(ch) { return (chosen(Kind::Letters(way.face)), ch); }
        if let Some(wide) = space(ch) { return (chosen(Kind::Space(wide)), ch); }
        (chosen(if self.has(Face::Mono, ch) { Kind::Letters(Face::Mono) } else { Kind::Cell }), ch)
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
                Kind::Letters(face) => {
                    let shaper = &mut self.shapers[face as usize];
                    let scale = Scale::new(size as i32 * PIXEL, shaper.font().units());
                    // Summed in units, so that a line is as wide as its letters whatever their number.
                    let mut units = 0;
                    for one in shaper.shape(&run) {
                        let at = scale.across(units);
                        units += one.advance;
                        all.push(Set { at: from + one.at, x: x + at + scale.across(one.x), advance: scale.across(units) - at, up: up + scale.across(one.y), size, shape: Shape::Glyph(face, one.glyph) });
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

    /// The width of a character alone.
    pub fn width(&mut self, ch: char, way: Way) -> i32 { self.set(&[ch], &|_| way).1 }

    /// Draws a glyph of a line that begins at `x` (parts of a pixel) and stands on row `y`.
    pub fn draw(&mut self, to: &mut Dots, set: &Set, x: i32, y: i32, colour: u32) {
        if set.shape == Shape::Nothing { return; }
        let x = x + set.x + PIXEL / PLACES / 2;
        let place = (x & (PIXEL - 1)) / (PIXEL / PLACES);
        let key = (set.shape, set.size, place as u8);
        if !self.masks.contains_key(&key) {
            let mask = self.mask(set.shape, set.size, place * (PIXEL / PLACES));
            if self.held + mask.cover.len() > HELD { self.masks.clear(); self.held = 0; }
            self.held += mask.cover.len();
            self.masks.insert(key, mask);
        }
        to.lay(&self.masks[&key], x.div_euclid(PIXEL), y - (set.up + PIXEL / 2).div_euclid(PIXEL), colour);
    }

    fn mask(&mut self, shape: Shape, size: u16, left: i32) -> Mask {
        match shape {
            Shape::Glyph(face, glyph) => {
                let font = self.shapers[face as usize].font();
                let scale = Scale { left, ..Scale::new(size as i32 * PIXEL, font.units()) }.fitted(font.measures().x_height);
                self.raster.again(scale);
                font.outline(glyph, &mut self.raster);
                self.raster.fill(4 * size as usize + 4, 4 * size as usize + 4, Rule::NonZero).unwrap_or_default()
            }
            Shape::Cell(ch) => stretched(font16::glyph(ch), size),
            Shape::Nothing => Mask::default(),
        }
    }
}

// The pixels a character of the system's font takes among letters of a size.
fn cell(size: u16) -> (usize, usize) { let width = (size as usize * 9 / 16).max(4); (width, 2 * width) }

// A glyph of the system's font in so many pixels: the share of each that is lit, told at 16 of its points.
fn stretched(glyph: &[u8; 16], size: u16) -> Mask {
    let (width, height) = cell(size);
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
