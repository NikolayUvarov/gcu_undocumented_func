//! Pictures within a PDF file: a JPEG as it is, a PNG whose rows are in order and without transparency as it is too, a WebP
//! that is no exact one as a JPEG, and all others packed anew. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::file::{File, Packer};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::exif::{self, Turn};
use mind::gif::{Gif, CLEAR};
use mind::jpeg::Encoder;
use mind::png::Png;
use mind::{bmp, gif, jpegdec, png, webp};

/// The widest and the highest one, in dots.
const LIMIT: usize = 16_384;
/// How well a picture is written as a JPEG, of 100.
const QUALITY: u8 = 95;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind { Jpeg(Jpeg), Png, Gif, Webp, Bmp }

/// What a JPEG says of its colours: how many there are, and whether Adobe's programs wrote it, which turn four of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Jpeg { colours: u8, adobe: bool }

/// A picture as its first bytes tell of it: its size as it is stored, and how it is to be turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture { kind: Kind, stored: (usize, usize), pub turn: Turn }

fn jpeg(data: &[u8]) -> Result<Jpeg, &'static str> {
    let (mut at, mut adobe) = (2, false);
    while let Some(&[0xFF, marker, high, low]) = data.get(at..at + 4) {
        let body = data.get(at + 4..).unwrap_or(&[]);
        match marker {
            0xEE => adobe |= body.starts_with(b"Adobe"),
            0xC0..=0xC2 => return match (body.first(), body.get(5)) { (Some(8), Some(&colours @ (1 | 3 | 4))) => Ok(Jpeg { colours, adobe }), _ => Err("a JPEG of more than 8 bits a colour") },
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err("a JPEG of a rare kind"),
            _ => {}
        }
        at += 2 + u16::from_be_bytes([high, low]) as usize;
    }
    Err("a damaged JPEG")
}

impl Picture {
    /// What the first bytes of a file say; no other kinds are put in PDF files here.
    pub fn of(head: &[u8]) -> Result<Self, &'static str> {
        let (kind, stored, turn) = if let Some(size) = png::size(head) { (Kind::Png, size, Turn::default()) }
        else if let Some(size) = jpegdec::size(head) { (Kind::Jpeg(jpeg(head)?), size, exif::read(head).turn) }
        else if let Some(size) = gif::size(head) { (Kind::Gif, size, Turn::default()) }
        else if let Some(size) = webp::size(head) { (Kind::Webp, size, Turn::default()) }
        else if let Some(size) = bmp::size(head) { (Kind::Bmp, size, Turn::default()) } else { return Err("of a kind that is not known here") };
        if stored.0 == 0 || stored.1 == 0 || stored.0 > LIMIT || stored.1 > LIMIT { return Err("too large, or empty"); }
        Ok(Self { kind, stored, turn })
    }
    /// As it lies in a file of an office program, where nobody looks at how its camera was held.
    pub fn lying(self) -> Self { Self { turn: Turn::default(), ..self } }
    /// How large it is shown.
    pub fn size(&self) -> (u32, u32) { let (w, h) = self.turn.size(self.stored); (w as u32, h as u32) }

    /// Writes it. What of it is damaged is white.
    pub fn write(&self, data: &[u8], number: u32, file: &mut File) -> Result<(), String> {
        let (w, h) = self.stored;
        let about = |rest: String| format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}{rest}");
        match self.kind {
            Kind::Jpeg(Jpeg { colours, adobe }) => {
                let space = match colours { 1 => "Gray", 3 => "RGB", _ => "CMYK" };
                let decode = if colours == 4 && adobe { "/Decode[1 0 1 0 1 0 1 0]" } else { "" };
                file.packed(number, &about(format!("/ColorSpace/Device{space}/BitsPerComponent 8{decode}/Filter/DCTDecode")), &[data])
            }
            Kind::Png => match Png::open(data, LIMIT) { Ok(png) => as_png(&png, &about, number, file), Err(_) => white((w, h), &about, number, file) },
            Kind::Gif => match Gif::open(data, LIMIT) { Ok(gif) => as_gif(&gif, &about, number, file), Err(_) => white((w, h), &about, number, file) },
            Kind::Webp => match webp::Pictures::open(data, LIMIT).and_then(|mut all| all.next()) { Ok(Some(one)) => as_webp(&one, (w, h), &about, number, file), _ => white((w, h), &about, number, file) },
            Kind::Bmp => {
                let mut rows = Rows::new(3 * w, 3, false);
                let mut line = Vec::with_capacity(3 * w);
                let _ = bmp::decode(data, LIMIT, &mut |_, pixels| { line.clear(); line.extend(pixels.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])); rows.push(&line); });
                rows.write(h, &about(String::from("/ColorSpace/DeviceRGB")), number, file)
            }
        }
    }
}

/// What stands for a picture that cannot be read.
fn white((w, h): (usize, usize), about: &dyn Fn(String) -> String, number: u32, file: &mut File) -> Result<(), String> {
    file.stream(number, &about(String::from("/ColorSpace/DeviceGray/BitsPerComponent 1")), &[&alloc::vec![0xFF; w.div_ceil(8) * h]])
}

/// The colours of a palette, of which there are at most so many.
fn indexed(palette: &[u8], most: usize) -> String {
    let count = (palette.len() / 3).clamp(1, most);
    format!("[/Indexed/DeviceRGB {} {}]", count - 1, super::file::bytes(&palette[..(3 * count).min(palette.len())]))
}

/// What is clear in it, or missing because it is damaged, is not drawn.
fn as_gif(gif: &Gif, about: &dyn Fn(String) -> String, number: u32, file: &mut File) -> Result<(), String> {
    let (w, h) = (gif.width, gif.height);
    let (mut rows, mut mask) = (Rows::new(w, 1, true), Rows::new(w, 1, false));
    let (mut line, mut clear) = (Vec::with_capacity(w), false);
    let _ = gif.rows(&mut |_, row| {
        line.clear();
        line.extend(row.iter().map(|&dot| if dot == CLEAR { 0 } else { 0xFF }));
        clear |= line.contains(&0);
        mask.push(&line);
        line.clear();
        line.extend(row.iter().map(|&dot| dot as u8));
        rows.push(&line);
    });
    clear |= rows.count < h;
    let none = alloc::vec![0; w];
    while rows.count < h { rows.push(&none); mask.push(&none); }
    let mut more = String::new();
    if clear {
        let mask_number = file.number();
        mask.write(h, &about(String::from("/ColorSpace/DeviceGray")), mask_number, file)?;
        more = format!("/SMask {mask_number} 0 R");
    }
    rows.write(h, &about(format!("/ColorSpace{}{more}", indexed(gif.palette, 256))), number, file)
}

/// The first picture of a WebP: one that is not exact is written as a JPEG, if there is the memory for it, as it would be ten
/// times as large packed. What is clear in it, or missing because it is damaged, is not drawn.
fn as_webp(one: &webp::Frame, (w, h): (usize, usize), about: &dyn Fn(String) -> String, number: u32, file: &mut File) -> Result<(), String> {
    let mut whole = Vec::new();
    let photo = !one.exact() && whole.try_reserve_exact(w * h).is_ok();
    let (mut rows, mut mask) = (Rows::new(3 * w, 3, false), Rows::new(w, 1, false));
    let (mut line, mut shown, mut clear) = (alloc::vec![0u32; w], Vec::with_capacity(3 * w), false);
    let mut push = |line: &[u32]| {
        shown.clear();
        shown.extend(line.iter().map(|dot| (dot >> 24) as u8));
        clear |= shown.iter().any(|&one| one < 255);
        mask.push(&shown);
        if photo { whole.extend_from_slice(line); return; }
        shown.clear();
        shown.extend(line.iter().flat_map(|dot| [(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8]));
        rows.push(&shown);
    };
    for _ in 0..one.top { push(&line); }
    let mut count = one.top;
    let _ = one.rows(&mut |_, dots| { line[one.left..][..one.wide].copy_from_slice(dots); push(&line); count += 1; });
    line.fill(0);
    while count < h { push(&line); count += 1; }
    let mut more = String::new();
    if clear {
        let mask_number = file.number();
        mask.write(h, &about(String::from("/ColorSpace/DeviceGray")), mask_number, file)?;
        more = format!("/SMask {mask_number} 0 R");
    }
    let about = about(format!("/ColorSpace/DeviceRGB{more}"));
    if !photo { return rows.write(h, &about, number, file); }
    let mut jpeg = Vec::new();
    Encoder::new(QUALITY).encode(&whole, w, h, w, &mut jpeg);
    file.packed(number, &format!("{about}/BitsPerComponent 8/Filter/DCTDecode"), &[&jpeg])
}

fn as_png(png: &Png, about: &dyn Fn(String) -> String, number: u32, file: &mut File) -> Result<(), String> {
    let (w, h) = (png.width, png.height);
    let clear = match png.colour { 3 => png.alpha.iter().any(|&alpha| alpha < 255), 4 | 6 => true, _ => false };
    let mut more = String::new();
    if clear {
        let mut rows = Rows::new(w, 1, false);
        let mut line = Vec::with_capacity(w);
        let _ = png.rows(&mut |_, row| { line.clear(); line.extend(png.pixels(row).map(|pixel| pixel[3])); rows.push(&line); });
        let mask = file.number();
        rows.write(h, &about(String::from("/ColorSpace/DeviceGray")), mask, file)?;
        more = format!("/SMask {mask} 0 R");
    } else if let Some(key) = png.key() {
        // One colour is transparent: it is said as the picture says it.
        let key: String = key[..png.channels()].iter().map(|n| format!("{n} {n} ")).collect();
        more = format!("/Mask[{}]", key.trim_end());
    }
    if png.colour >= 4 {
        let colours = if png.colour == 4 { 1 } else { 3 };
        let mut rows = Rows::new(w * colours, colours, false);
        let mut line = Vec::with_capacity(w * colours);
        let _ = png.rows(&mut |_, row| { line.clear(); for pixel in png.pixels(row) { line.extend_from_slice(&pixel[..colours]); } rows.push(&line); });
        return rows.write(h, &about(format!("/ColorSpace/Device{}{more}", if colours == 1 { "Gray" } else { "RGB" })), number, file);
    }
    let space = match png.colour {
        0 => String::from("/DeviceGray"), 2 => String::from("/DeviceRGB"),
        _ => indexed(png.palette, 1 << png.depth),
    };
    let (depth, colours) = (png.depth, png.channels());
    let about = about(format!("/ColorSpace{space}/BitsPerComponent {depth}{more}/Filter/FlateDecode/DecodeParms<</Predictor 15/Colors {colours}/BitsPerComponent {depth}/Columns {w}>>"));
    if !png.interlaced { return file.packed(number, &about, &png.packed); }
    let mut rows = Rows::new(png.stride(), (colours * depth as usize).div_ceil(8), png.colour == 3 || depth < 8);
    let _ = png.rows(&mut |_, row| rows.push(row));
    file.packed(number, &about, &[&rows.packed(h)])
}

/// Rows of a picture packed, each less what is beside it or above it, whichever leaves the least; `step` bytes are a dot. Those of
/// `numbers`, of a palette or several dots a byte, are packed as they are, which is less.
struct Rows { step: usize, numbers: bool, before: Vec<u8>, made: Vec<u8>, best: Vec<u8>, count: usize, packer: Packer }

impl Rows {
    fn new(stride: usize, step: usize, numbers: bool) -> Self { Self { step, numbers, before: alloc::vec![0; stride], made: Vec::new(), best: Vec::new(), count: 0, packer: Packer::new() } }
    fn push(&mut self, row: &[u8]) {
        let mut least = u64::MAX;
        for kind in if self.numbers { &[0u8][..] } else { &[0, 1, 2, 4] }.iter().copied() {
            self.made.clear();
            self.made.push(kind);
            let mut sum = 0;
            for (i, &byte) in row.iter().enumerate() {
                let (left, up, corner) = if i >= self.step { (row[i - self.step], self.before[i], self.before[i - self.step]) } else { (0, self.before[i], 0) };
                let less = byte.wrapping_sub(match kind { 0 => 0, 1 => left, 2 => up, _ => png::paeth(left, up, corner) });
                sum += (less as i8).unsigned_abs() as u64;
                self.made.push(less);
            }
            if sum < least { least = sum; core::mem::swap(&mut self.made, &mut self.best); }
        }
        self.packer.write(&self.best);
        self.before.copy_from_slice(row);
        self.count += 1;
    }
    /// All of them; those that are missing are white.
    fn packed(mut self, h: usize) -> Vec<u8> {
        let white = alloc::vec![0xFF; self.before.len()];
        while self.count < h { self.push(&white); }
        self.packer.finish()
    }
    /// Writes them as a picture of 8 bits a colour.
    fn write(self, h: usize, about: &str, number: u32, file: &mut File) -> Result<(), String> {
        let (step, wide) = (self.step, self.before.len() / self.step);
        file.packed(number, &format!("{about}/BitsPerComponent 8/Filter/FlateDecode/DecodeParms<</Predictor 15/Colors {step}/Columns {wide}>>"), &[&self.packed(h)])
    }
}
