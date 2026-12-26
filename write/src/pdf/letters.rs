//! The fonts within a PDF file: of each what its pages show and no more, and every glyph with the text it stands for, so that
//! words can be found and copied. What only the system's font has becomes a font of shapes (Type 3). No system calls: tested
//! on the host by tests/write_pdf_host.rs.
use super::file::{decimal, File};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::faces::Fonts;
use mind::font16;
use mind::letters::{FILES, NAMES};
use mind::opentype::Font;

/// The glyphs of a font that are used, each with a text: their numbers in the file are their places here, after 0.
#[derive(Default)]
struct Part { all: Vec<(u16, String)>, one: BTreeMap<(u16, u32), u16>, more: BTreeMap<(u16, String), u16> }

#[derive(Default)]
pub struct Letters { parts: [Part; FILES.len()], cells: Vec<char>, places: BTreeMap<char, usize> }

/// Boxes to be ticked, which no font here has.
pub const BOXES: [char; 3] = ['☐', '☑', '☒'];
/// Whether nothing here shows a character but the sign for that.
pub fn missing(ch: char) -> bool { !font16::has(ch) && !BOXES.contains(&ch) }

/// How far the next glyph is, in thousandths of the size.
pub fn width(font: &Font, glyph: u16) -> i64 { let units = font.units() as i64; (font.advance(glyph) as i64 * 1000 + units / 2) / units }
/// The same of the system's font: 9 sixteenths of the size.
pub const CELL: i64 = 9 * 1000 / 16;

impl Letters {
    /// The number of a glyph that stands for a text; a glyph without one is a part of what the one before it stands for.
    pub fn code(&mut self, font: u8, glyph: u16, text: &[char]) -> u16 {
        let part = &mut self.parts[font as usize];
        let next = part.all.len() as u16 + 1;
        let code = if text.len() < 2 { *part.one.entry((glyph, text.first().map_or(0, |&c| c as u32))).or_insert(next) } else { *part.more.entry((glyph, text.iter().collect())).or_insert(next) };
        if code == next { part.all.push((glyph, text.iter().collect())); }
        code
    }
    /// The font of shapes that has a character, and its number there.
    pub fn cell(&mut self, ch: char) -> (usize, u8) {
        let next = self.cells.len();
        let place = *self.places.entry(ch).or_insert(next);
        if place == next { self.cells.push(ch); }
        (place / 256, place as u8)
    }

    /// Writes the fonts, and under `number` the list of them.
    pub fn write(&self, fonts: &Fonts, file: &mut File, number: u32) -> Result<(), String> {
        let mut list = String::from("<<");
        for (nth, part) in self.parts.iter().enumerate().filter(|(_, part)| !part.all.is_empty()) { list.push_str(&format!("/F{nth} {} 0 R", part.write(nth, fonts.font(nth as u8), file)?)); }
        for (nth, cells) in self.cells.chunks(256).enumerate() { list.push_str(&format!("/C{nth} {} 0 R", shapes(cells, file)?)); }
        list.push_str(">>");
        file.object(number, &list)
    }
}

// The texts of a font's codes; `digits`: of a code in hexadecimal.
fn texts<'t>(all: impl Iterator<Item = (usize, &'t str)>, digits: usize) -> String {
    let all: Vec<(usize, &str)> = all.filter(|(_, text)| !text.is_empty()).collect();
    let mut out = format!("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo <</Registry (Adobe) /Ordering (UCS) /Supplement 0>> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<{}> <{}>\nendcodespacerange\n", "0".repeat(digits), "F".repeat(digits));
    for part in all.chunks(100) {
        out.push_str(&format!("{} beginbfchar\n", part.len()));
        for (code, text) in part {
            out.push_str(&format!("<{code:0digits$X}> <"));
            for unit in text.encode_utf16() { out.push_str(&format!("{unit:04X}")); }
            out.push_str(">\n");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

impl Part {
    fn write(&self, nth: usize, font: &Font, file: &mut File) -> Result<u32, String> {
        let glyphs: Vec<u16> = core::iter::once(0).chain(self.all.iter().map(|one| one.0)).collect();
        // Six letters say that it is a part, and which one.
        let mut sum = glyphs.iter().fold(0xCBF2_9CE4_8422_2325u64, |sum, &glyph| (sum ^ glyph as u64).wrapping_mul(0x100_0000_01B3));
        let mut name = String::new();
        for _ in 0..6 { name.push((b'A' + (sum % 26) as u8) as char); sum /= 26; }
        name = format!("{name}+{}", NAMES[nth]);
        let (cut, scale) = (cut(font, &glyphs), |n: i32| n as i64 * 1000 / font.units() as i64);
        let (program, descriptor, inner, unicode) = (file.number(), file.number(), file.number(), file.number());
        file.stream(program, &format!("/Length1 {}", cut.len()), &[&cut])?;
        let (style, measures, head, post) = (font.style(), font.measures(), font.table(b"head"), font.table(b"post"));
        // Fixed, serif, with signs of its own, slanted.
        let flags = style.fixed as u32 | (nth < 4) as u32 * 2 | 4 | style.italic as u32 * 64;
        let side = |at: usize| scale(head.i16(at).unwrap_or(0) as i32);
        let slant = post.u32(4).map_or(0, |n| n as i32 as i64 * 100 / 65_536);
        let stem = 50 + style.weight as i64 * style.weight as i64 / 4225;
        file.object(descriptor, &format!("<</Type/FontDescriptor/FontName/{name}/Flags {flags}/FontBBox[{} {} {} {}]/ItalicAngle {}/Ascent {}/Descent {}/CapHeight {}/StemV {stem}/FontFile2 {program} 0 R>>",
            side(36), side(38), side(40), side(42), decimal(slant, 2), scale(measures.ascent), -scale(measures.descent), scale(measures.capital)))?;
        let widths: String = glyphs.iter().map(|&glyph| format!("{} ", width(font, glyph))).collect();
        file.object(inner, &format!("<</Type/Font/Subtype/CIDFontType2/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/FontDescriptor {descriptor} 0 R/CIDToGIDMap/Identity/W[0[{}]]>>", widths.trim_end()))?;
        file.stream(unicode, "", &[texts(self.all.iter().enumerate().map(|(nth, one)| (nth + 1, one.1.as_str())), 4).as_bytes()])?;
        file.new_object(&format!("<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H/DescendantFonts[{inner} 0 R]/ToUnicode {unicode} 0 R>>"))
    }
}

/// A TrueType font of these glyphs alone, in this order, and of those they are made of.
pub fn cut(font: &Font, glyphs: &[u16]) -> Vec<u8> {
    let (mut all, mut nth) = (glyphs.to_vec(), 0);
    let mut places: BTreeMap<u16, u16> = BTreeMap::new();
    for (nth, &glyph) in glyphs.iter().enumerate() { places.entry(glyph).or_insert(nth as u16); }
    let (mut shapes, mut at, mut sides): (Vec<u8>, Vec<u8>, Vec<u8>) = Default::default();
    while let Some(&glyph) = all.get(nth) {
        nth += 1;
        at.extend_from_slice(&(shapes.len() as u32).to_be_bytes());
        sides.extend_from_slice(&font.advance(glyph).to_be_bytes());
        sides.extend_from_slice(&font.bearing(glyph).unwrap_or(0).to_be_bytes());
        let Some(part) = font.part(glyph) else { continue };
        let own = shapes.len();
        shapes.extend_from_slice(part.0);
        shapes.resize(shapes.len().next_multiple_of(4), 0);
        if part.i16(0).unwrap_or(0) >= 0 { continue; }
        // One made of others names them by their numbers.
        let mut from = 10;
        while let (Some(flags), Some(other)) = (part.u16(from), part.u16(from + 2)) {
            let next = all.len() as u16;
            let place = *places.entry(other).or_insert(next);
            if place == next { all.push(other); }
            shapes[own + from + 2..own + from + 4].copy_from_slice(&place.to_be_bytes());
            from += 4 + if flags & 1 != 0 { 4 } else { 2 } + if flags & 0x08 != 0 { 2 } else if flags & 0x40 != 0 { 4 } else if flags & 0x80 != 0 { 8 } else { 0 };
            if flags & 0x20 == 0 { break; }
        }
    }
    at.extend_from_slice(&(shapes.len() as u32).to_be_bytes());
    let with = |tag: &[u8; 4], changes: &[(usize, &[u8])]| { let mut own = font.table(tag).0.to_vec(); for (at, bytes) in changes { if let Some(part) = own.get_mut(*at..*at + bytes.len()) { part.copy_from_slice(bytes); } } own };
    let count = (all.len() as u16).to_be_bytes();
    let tables: Vec<([u8; 4], Vec<u8>)> = [
        (*b"cvt ", with(b"cvt ", &[])), (*b"fpgm", with(b"fpgm", &[])), (*b"glyf", shapes),
        // Its sum is told later; the places of glyphs are told in 32 bits.
        (*b"head", with(b"head", &[(8, &[0; 4]), (50, &[0, 1])])), (*b"hhea", with(b"hhea", &[(34, &count)])),
        (*b"hmtx", sides), (*b"loca", at), (*b"maxp", with(b"maxp", &[(4, &count)])), (*b"prep", with(b"prep", &[])),
    ].into_iter().filter(|table| !table.1.is_empty()).collect();
    let few = tables.len() as u16;
    let log = few.ilog2() as u16;
    let mut out = alloc::vec![0, 1, 0, 0];
    for n in [few, 16 << log, log, 16 * few - (16 << log)] { out.extend_from_slice(&n.to_be_bytes()); }
    let sum = |bytes: &[u8]| bytes.chunks(4).fold(0u32, |sum, four| sum.wrapping_add(four.iter().enumerate().fold(0, |n, (i, &b)| n | (b as u32) << (24 - 8 * i))));
    let mut place = out.len() + 16 * tables.len();
    let mut head = 0;
    for (tag, bytes) in &tables {
        if tag == b"head" { head = place; }
        out.extend_from_slice(tag);
        for n in [sum(bytes), place as u32, bytes.len() as u32] { out.extend_from_slice(&n.to_be_bytes()); }
        place += bytes.len().next_multiple_of(4);
    }
    for (_, bytes) in &tables { out.extend_from_slice(bytes); out.resize(out.len().next_multiple_of(4), 0); }
    let whole = 0xB1B0_AFBAu32.wrapping_sub(sum(&out));
    if let Some(own) = out.get_mut(head + 8..head + 12) { own.copy_from_slice(&whole.to_be_bytes()); }
    out
}

// What draws a character of the system's font: its rows go from 12 above the line to 4 below it.
fn shape(ch: char) -> String {
    let mut out = String::new();
    if let Some(ticked) = BOXES.iter().position(|&one| one == ch) {
        out.push_str(".4 -.6 7.2 7.2 re 1 0 6 6 re f*\n");
        out.push_str(["", "1.6 2.5 m 3.5 .4 l 6.7 4.7 l 6 5.3 l 3.5 1.8 l 2.3 3.1 l f\n", "1.5 1.1 m 2.1 .5 l 6.5 4.9 l 5.9 5.5 l f 5.9 .5 m 6.5 1.1 l 2.1 5.5 l 1.5 4.9 l f\n"][ticked]);
        return out;
    }
    // The system's font has these in few dots.
    let own = match ch { '✓' | '✔' => ".6 3 m 3 .2 l 7.4 7 l 6.4 7.6 l 2.9 2.2 l 1.5 3.9 l f\n", '✗' | '✘' => ".9 .9 m 1.8 0 l 7.1 6.3 l 6.2 7.2 l f 6.2 0 m 7.1 .9 l 1.8 7.2 l .9 6.3 l f\n", _ => "" };
    if !own.is_empty() { return own.into(); }
    let glyph = font16::glyph(ch);
    // Dots beside one another are one box, and so are the same ones in rows one below another.
    let mut boxes: Vec<(u32, u32, usize, usize)> = Vec::new();
    for (row, &dots) in glyph.iter().enumerate() {
        let mut x = 0;
        while x < 8 {
            let wide = (dots << x).leading_ones();
            if wide > 0 { match boxes.iter_mut().find(|one| (one.0, one.1, one.2 + one.3) == (x, wide, row)) { Some(one) => one.3 += 1, None => boxes.push((x, wide, row, 1)) } }
            x += wide.max(1);
        }
    }
    for (x, wide, row, high) in &boxes { out.push_str(&format!("{x} {} {wide} {high} re\n", 12 - (row + high) as i32)); }
    if !boxes.is_empty() { out.push_str("f\n"); }
    out
}

fn shapes(cells: &[char], file: &mut File) -> Result<u32, String> {
    let (mut procedures, mut names) = (String::new(), String::new());
    for (nth, &ch) in cells.iter().enumerate() {
        let number = file.number();
        file.packed(number, "", &[format!("8 0 0 -4 8 12 d1\n{}", shape(ch)).as_bytes()])?;
        procedures.push_str(&format!("/a{nth} {number} 0 R"));
        names.push_str(&format!("/a{nth}"));
    }
    let unicode = file.number();
    let all: Vec<String> = cells.iter().map(|ch| String::from(*ch)).collect();
    file.stream(unicode, "", &[texts(all.iter().enumerate().map(|(nth, text)| (nth, text.as_str())), 2).as_bytes()])?;
    // 8 of its dots are 9 sixteenths of the size.
    file.new_object(&format!("<</Type/Font/Subtype/Type3/FontBBox[0 -4 8 12]/FontMatrix[.0703125 0 0 .0703125 0 0]/CharProcs<<{procedures}>>/Encoding<</Type/Encoding/Differences[0{names}]>>/FirstChar 0/LastChar {}/Widths[{}]/Resources<<>>/ToUnicode {unicode} 0 R>>",
        cells.len() - 1, "8 ".repeat(cells.len()).trim_end()))
}
