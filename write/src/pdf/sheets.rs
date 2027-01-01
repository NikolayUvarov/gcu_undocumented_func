//! An EMF or WMF picture within a PDF file, as the outlines that it is (000-APP-0414): sharp at any size. One that turns the colours of
//! what is there, or keeps the darker ones, is written as dots. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::drawing::{fill, stroke};
use super::file::{decimal, File};
use crate::dots::Rows;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::metafile::{self, Clip, Dots, How, Mark, Place, Sheet};
use mind::outline::{Cap, Join, Matrix, Path, Step};
use mind::raster::Rule;

/// The dots of an inch where a picture becomes dots, and how many it has at most.
const INCH: f64 = 200.0;
const MOST: f64 = 4_000_000.0;
/// One whose outlines are longer than this, or are cut by more than so many things, becomes dots too.
const LONG: usize = 32 << 20;
const CUTS: usize = 400_000_000;

/// How numbers are written, and how high the picture is: a PDF file's pages go up.
struct Scribe { places: usize, high: f64 }
impl Scribe {
    fn number(&self, n: f64) -> String { let one = 10i64.pow(self.places as u32) as f64; decimal(mind::outline::floor(n * one + 0.5) as i64, self.places) }
    fn path(&self, path: &Path, out: &mut String) {
        for step in &path.steps {
            let (all, sign): (&[f64], &str) = match step { Step::Move(x, y) => (&[*x, *y], "m"), Step::Line(x, y) => (&[*x, *y], "l"), Step::Curve(c) => (c, "c"), Step::Close => (&[], "h") };
            for two in all.chunks_exact(2) { out.push_str(&format!("{} {} ", self.number(two[0]), self.number(self.high - two[1]))); }
            out.push_str(sign);
            out.push('\n');
        }
    }
    fn rectangle(&self, [left, top, right, low]: [f64; 4], out: &mut String) { out.push_str(&format!("{} {} {} {} re\n", self.number(left), self.number(self.high - low), self.number(right - left), self.number(low - top))); }
    /// Where something may be drawn, from the first that was said on.
    fn clip(&self, clip: &Clip, sides: [f64; 4], out: &mut String) {
        if let Some(under) = &clip.under { self.clip(under, sides, out); }
        match &clip.place {
            Place::In(path, rule) => { self.path(path, out); out.push_str(ruled(*rule, "W n\n", "W* n\n")); }
            // All there is but that.
            Place::Out(path, _) => { self.rectangle(sides, out); self.path(path, out); out.push_str("W* n\n"); }
            Place::Holes(holes) => { let left = metafile::left(holes, sides); for one in &left { self.rectangle(*one, out); } out.push_str(if left.is_empty() { "0 0 0 0 re W n\n" } else { "W n\n" }); }
        }
    }
}
fn ruled<'a>(rule: Rule, turns: &'a str, odd: &'a str) -> &'a str { if rule == Rule::EvenOdd { odd } else { turns } }

/// Writes it as something that fills the square of 1 by 1, as pictures do.
pub fn write(sheet: &Sheet, number: u32, file: &mut File) -> Result<(), String> {
    if sheet.drawn.iter().any(|one| matches!(&one.mark, Mark::Ground { ink, .. } | Mark::Line { ink, .. } if ink.how != How::Over)) { return dotted(sheet, number, file); }
    let (wide, high) = (sheet.wide, sheet.high);
    // A small one may be shown much larger.
    let scribe = Scribe { places: if wide.max(high) < 200.0 { 4 } else { 2 }, high };
    let mut out = String::new();
    let (mut clip, mut first): (Option<&Rc<Clip>>, bool) = (None, true);
    let (mut ground, mut line_ink, mut pen) = (None, None, String::new());
    let mut pictures: Vec<u32> = Vec::new();
    let mut cuts = 0usize;
    for one in &sheet.drawn {
        if out.len() > LONG || cuts > CUTS { return dotted(sheet, number, file); }
        if first || one.clip.as_ref().map(Rc::as_ptr) != clip.map(Rc::as_ptr) {
            out.push_str(if first { "q\n" } else { "Q\nq\n" });
            (clip, first) = (one.clip.as_ref(), false);
            (ground, line_ink) = (None, None);
            pen.clear();
            let mut next = clip;
            while let Some(one) = next { if let Place::Holes(holes) = &one.place { cuts = cuts.saturating_add(2 * holes.len() * holes.len()); } next = one.under.as_ref(); }
            if let Some(clip) = clip { scribe.clip(clip, [0.0, 0.0, wide, high], &mut out); }
        }
        match &one.mark {
            Mark::Ground { path, rule, ink } => {
                if ground != Some(ink.rgb) { out.push_str(&fill(ink.rgb)); ground = Some(ink.rgb); }
                scribe.path(path, &mut out);
                out.push_str(ruled(*rule, "f\n", "f*\n"));
            }
            Mark::Line { path, line, ink } => {
                if line_ink != Some(ink.rgb) { out.push_str(&stroke(ink.rgb)); line_ink = Some(ink.rgb); }
                let dashes: Vec<String> = line.dashes.iter().map(|part| scribe.number(*part)).collect();
                let now = format!("{} w {} J {} j {} M [{}] 0 d\n", scribe.number(line.width), match line.cap { Cap::Butt => 0, Cap::Round => 1, Cap::Square => 2 }, match line.join { Join::Miter => 0, Join::Round => 1, Join::Bevel => 2 }, scribe.number(line.miter), dashes.join(" "));
                if now != pen { out.push_str(&now); pen = now; }
                scribe.path(path, &mut out);
                out.push_str("S\n");
            }
            Mark::Dots { dots, place } => {
                let image = file.number();
                image_of(dots, image, file)?;
                let Matrix([a, b, c, d, x, y]) = *place;
                out.push_str(&format!("q {} {} {} {} {} {} cm /I{} Do Q\n", scribe.number(a), scribe.number(-b), scribe.number(-c), scribe.number(d), scribe.number(x + c), scribe.number(high - y - d), pictures.len()));
                pictures.push(image);
            }
        }
    }
    if !first { out.push_str("Q\n"); }
    let of_one = |n: f64| decimal((1e12 / n) as i64, 12);
    let named: String = pictures.iter().enumerate().map(|(nth, number)| format!("/I{nth} {number} 0 R")).collect();
    file.stream(number, &format!("/Type/XObject/Subtype/Form/BBox[0 0 {} {}]/Matrix[{} 0 0 {} 0 0]/Resources<</XObject<<{named}>>>>", scribe.number(wide), scribe.number(high), of_one(wide), of_one(high)), &[out.as_bytes()])
}

fn image_of(of: &Dots, number: u32, file: &mut File) -> Result<(), String> {
    let about = |rest: &str| format!("/Type/XObject/Subtype/Image/Width {}/Height {}{rest}", of.wide, of.high);
    let (mut rows, mut line, mut more) = (Rows::new(3 * of.wide, 3, false), Vec::with_capacity(3 * of.wide), String::new());
    for row in of.dots.chunks_exact(of.wide) { line.clear(); line.extend(row.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8])); rows.push(&line); }
    if of.dots.iter().any(|dot| dot >> 24 < 255) {
        let mut mask = Rows::new(of.wide, 1, false);
        for row in of.dots.chunks_exact(of.wide) { line.clear(); line.extend(row.iter().map(|dot| (dot >> 24) as u8)); mask.push(&line); }
        let number = file.number();
        mask.write(of.high, &about("/ColorSpace/DeviceGray"), number, file)?;
        more = format!("/SMask {number} 0 R");
    }
    rows.write(of.high, &about(&format!("/ColorSpace/DeviceRGB{more}")), number, file)
}

fn dotted(sheet: &Sheet, number: u32, file: &mut File) -> Result<(), String> {
    let scale = (INCH / 72.0).min(mind::voice::math::sqrt(MOST / (sheet.wide * sheet.high)));
    let (wide, high) = (((sheet.wide * scale) as usize).max(1), ((sheet.high * scale) as usize).max(1));
    let mut dots = alloc::vec![0xFF_FFFF; wide * high];
    metafile::draw(sheet, &mut dots, wide, high);
    for dot in &mut dots { *dot |= 0xFF00_0000; }
    image_of(&Dots { wide, high, dots }, number, file)
}
