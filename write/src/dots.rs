//! Dots of pictures packed as PDF and PNG files have them, a WebP as a kind that every program shows (000-APP-0394), and an EMF
//! or WMF as the dots that browsers know (000-APP-0415). No
//! system calls: tested on the host by tests/write_pdf_host.rs and tests/write_pictured.rs.
use alloc::vec::Vec;
use mind::deflate::Deflate;
use mind::exif::Turn;
use mind::jpeg::Encoder;
use mind::zip::crc32_update;
use mind::{metafile, png, webp};

/// The widest and the highest picture, in dots.
pub const LIMIT: usize = 16_384;
/// How well a picture is written as a JPEG, of 100.
pub const QUALITY: u8 = 95;

/// A stream of zlib (RFC 1950), as both have them.
pub struct Packer { deflate: Deflate, out: Vec<u8>, sum: (u32, u32) }
impl Packer {
    pub fn new() -> Self { Self { deflate: Deflate::new(), out: alloc::vec![0x78, 0x9C], sum: (1, 0) } }
    pub fn write(&mut self, data: &[u8]) {
        // The sums stay below 2^32 for so many bytes.
        for part in data.chunks(5552) {
            for &byte in part { self.sum.0 += byte as u32; self.sum.1 += self.sum.0; }
            self.sum = (self.sum.0 % 65_521, self.sum.1 % 65_521);
        }
        self.deflate.write(data, &mut self.out);
    }
    pub fn finish(self) -> Vec<u8> {
        let Self { deflate, mut out, sum } = self;
        deflate.finish(&mut out);
        out.extend_from_slice(&(sum.1 << 16 | sum.0).to_be_bytes());
        out
    }
}

/// Rows of a picture packed, each less what is beside it or above it, whichever leaves the least; `step` bytes are a dot. Those of
/// `numbers`, of a palette or several dots a byte, are packed as they are, which is less.
pub struct Rows { pub step: usize, numbers: bool, before: Vec<u8>, made: Vec<u8>, best: Vec<u8>, pub count: usize, packer: Packer }

impl Rows {
    pub fn new(stride: usize, step: usize, numbers: bool) -> Self { Self { step, numbers, before: alloc::vec![0; stride], made: Vec::new(), best: Vec::new(), count: 0, packer: Packer::new() } }
    /// How many dots a row has, of 8 bits a colour.
    pub fn wide(&self) -> usize { self.before.len() / self.step }
    pub fn push(&mut self, row: &[u8]) {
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
    pub fn packed(mut self, h: usize) -> Vec<u8> {
        let white = alloc::vec![0xFF; self.before.len()];
        while self.count < h { self.push(&white); }
        self.packer.finish()
    }
}

/// The rows of a picture on its ground, which is clear, as is what is missing of it because it is damaged.
pub fn laid(one: &webp::Frame, h: usize, line: &mut [u32], push: &mut dyn FnMut(&[u32])) {
    for _ in 0..one.top { push(line); }
    let mut count = one.top;
    let _ = one.rows(&mut |_, dots| { line[one.left..][..one.wide].copy_from_slice(dots); push(line); count += 1; });
    line.fill(0);
    while count < h { push(line); count += 1; }
}

/// Dots as they are seen, turned as their camera was held, and how many are beside and below one another. None: there is no memory for them.
pub fn upright(dots: Vec<u32>, stored: (usize, usize), turn: Turn) -> Option<(Vec<u32>, (usize, usize))> {
    if turn == Turn::default() { return Some((dots, stored)); }
    let ((wide, high), way) = (turn.size(stored), turn.way(stored));
    let mut out = Vec::new();
    out.try_reserve_exact(wide * high).ok()?;
    for y in 0..high as isize { out.extend((0..wide as isize).map(|x| dots[(way.first + x * way.across + y * way.down) as usize])); }
    Some((out, (wide, high)))
}

/// The first picture of a WebP as a JPEG if it is a photo that nothing is clear in, or else as a PNG (000-APP-0394): for
/// programs that know no WebP. It is turned as `turn` says. None: it cannot be read, or there is no memory for it.
pub fn usual(data: &[u8], turn: Turn) -> Option<Vec<u8>> {
    let (w, h) = webp::size(data).filter(|&(w, h)| w > 0 && h > 0 && w <= LIMIT && h <= LIMIT)?;
    let one = webp::Pictures::open(data, LIMIT).and_then(|mut all| all.next()).ok()??;
    let (mut whole, mut line) = (Vec::new(), alloc::vec![0u32; w]);
    whole.try_reserve_exact(w * h).ok()?;
    laid(&one, h, &mut line, &mut |line| whole.extend_from_slice(line));
    let (whole, (w, h)) = upright(whole, (w, h), turn)?;
    if !one.exact() && whole.iter().all(|dot| dot >> 24 == 255) { let mut out = Vec::new(); Encoder::new(QUALITY).encode(&whole, w, h, w, &mut out); return Some(out); }
    Some(png(&whole, w))
}

/// What an EMF or WMF draws, on white, as a PNG of some 200 dots an inch. None: it cannot be read, or there is no memory for it.
pub fn drawn(data: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = metafile::dots(data)?;
    // Twice what an inch of a page has, but more of a small one and no more than 4 million of a large one.
    let by = (600.0 / w.max(h) as f64).max(2.0).min(mind::voice::math::sqrt(4e6 / (w * h) as f64)).min(LIMIT as f64 / w.max(h) as f64);
    let side = |n: usize| ((n as f64 * by) as usize).max(1);
    let (w, h, sheet) = (side(w), side(h), metafile::open(data)?);
    let mut whole = Vec::new();
    whole.try_reserve_exact(w * h).ok()?;
    whole.resize(w * h, 0xFF_FFFF);
    metafile::draw(&sheet, &mut whole, w, h);
    for dot in &mut whole { *dot |= 0xFF00_0000; }
    Some(png(&whole, w))
}

/// A PNG of dots, `w` in a row, each after how much of it is seen; only if some are not whole it says that.
pub fn png(whole: &[u32], w: usize) -> Vec<u8> {
    let clear = whole.iter().any(|dot| dot >> 24 < 255);
    let (h, step, mut out) = (whole.len() / w, if clear { 4 } else { 3 }, Vec::new());
    let (mut rows, mut row) = (Rows::new(step * w, step, false), Vec::with_capacity(step * w));
    for line in whole.chunks_exact(w) {
        row.clear();
        for dot in line { row.extend_from_slice(&[(dot >> 16) as u8, (dot >> 8) as u8, *dot as u8, (dot >> 24) as u8][..step]); }
        rows.push(&row);
    }
    let mut head = [0, 0, 0, 0, 0, 0, 0, 0, 8, if clear { 6 } else { 2 }, 0, 0, 0];
    head[..4].copy_from_slice(&(w as u32).to_be_bytes());
    head[4..8].copy_from_slice(&(h as u32).to_be_bytes());
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    for (name, body) in [(b"IHDR", &head[..]), (b"IDAT", &rows.packed(h)), (b"IEND", &[])] {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(body);
        out.extend_from_slice(&crc32_update(crc32_update(0, name), body).to_be_bytes());
    }
    out
}
