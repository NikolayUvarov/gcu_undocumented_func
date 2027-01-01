//! A picture on a screen (268-APP-0264, 266-APP-0276, 267-APP-0281): a JPEG, PNG, GIF, WebP or BMP shrunk as its rows come, so that a
//! large one is never held whole, and drawn in cells with the quarter blocks (U+2580 to U+259F), four dots of two colours in
//! a cell. No system calls: tested on the host by tests/play_host.rs.
use crate::{bmp, gif, jpegdec, png, webp};
use alloc::vec::Vec;
use core::cell::RefCell;

/// The widest or tallest picture read, and the most pixels one has: a phone's 108 megapixels are read.
const LIMIT: usize = 16384;
const AREA: usize = 1 << 27;
/// Pixels decoded between two calls of `between`.
const PART: usize = 1 << 16;

pub struct Picture {
    /// "JPEG", "PROGRESSIVE JPEG", "PNG", "GIF", "WEBP" or "BMP", and the size it is stored at.
    pub kind: &'static str, pub stored: (usize, usize),
    /// An eighth of its size where more was wanted: what a damaged progressive JPEG may still give.
    pub coarse: bool,
    /// The dots kept, 0xRRGGBB, row by row.
    pub width: usize, pub height: usize, pub dots: Vec<u32>,
}

/// The block for each choice of the dots (1 the upper left, 2 the upper right, 4 the lower left, 8 the lower right).
const BLOCKS: [char; 8] = [' ', '▘', '▝', '▀', '▖', '▌', '▞', '▛'];

fn channels(p: u32) -> [u32; 3] { [p >> 16 & 255, p >> 8 & 255, p & 255] }

/// Sums of a colour's channels, and how many pixels are in them.
#[derive(Clone, Copy, Default)]
struct Sum { channels: [u64; 3], count: u32 }

impl Sum {
    fn add(&mut self, p: u32) { for (sum, c) in self.channels.iter_mut().zip(channels(p)) { *sum += c as u64; } self.count += 1; }
    fn mean(&self) -> u32 { let count = self.count.max(1) as u64; self.channels.iter().fold(0, |p, &sum| p << 8 | ((sum + count / 2) / count) as u32) }

    // Pixels of a row: the channels of 4096 at a time are summed in 20 bits of a word each.
    fn add_row(&mut self, row: &[u32]) {
        for part in row.chunks(4096) {
            let sum = part.iter().fold(0u64, |sum, &p| { let p = p as u64; sum + ((p & 0xFF_0000) << 24 | (p & 0xFF00) << 12 | p & 0xFF) });
            for (channel, shift) in self.channels.iter_mut().zip([40, 20, 0]) { *channel += sum >> shift & 0xF_FFFF; }
        }
        self.count += row.len() as u32;
    }
}

/// The means of sums of the same count or two: a division for each of three channels takes longer than all else.
#[derive(Default)]
struct Means { count: u32, times: u64 }

impl Means {
    fn mean(&mut self, sum: &Sum) -> u32 {
        // Up to so many, `times` / 2^40 gives the very quotient: a sum is less than 256 of its count.
        if sum.count == 0 || sum.count >= 1 << 16 { return sum.mean(); }
        if self.count != sum.count { *self = Self { count: sum.count, times: (1 << 40) / sum.count as u64 + 1 }; }
        sum.channels.iter().fold(0, |p, &c| p << 8 | ((c + (self.count / 2) as u64) * self.times >> 40) as u32)
    }
}

/// A picture shrunk to fit in some dots, never enlarged, from its rows as they come; how many dots are there.
struct Shrink<'b> { rows: usize, width: usize, height: usize, spans: Vec<u32>, sums: Vec<Sum>, dots: &'b mut [u32], there: usize, decoded: usize, between: &'b mut dyn FnMut() }

/// What was drawn of a picture (`draw`): the fields of `Picture`, whose dots are the first of those given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn { pub kind: &'static str, pub stored: (usize, usize), pub coarse: bool, pub width: usize, pub height: usize }

/// The dots a picture of size (`w`, `h`) is shrunk to, to fit in `most` across and down; it is never enlarged.
pub fn shrunk((w, h): (usize, usize), most: (usize, usize)) -> (usize, usize) {
    let (across, down) = (most.0.clamp(1, w), most.1.clamp(1, h));
    // The side that must shrink more says by how much.
    if w * down >= h * across { (across, (h * across / w).max(1)) } else { ((w * down / h).max(1), down) }
}

impl<'b> Shrink<'b> {
    fn new((w, h): (usize, usize), most: (usize, usize), dots: &'b mut [u32], between: &'b mut dyn FnMut()) -> Result<Self, &'static str> {
        let (width, height) = shrunk((w, h), most);
        let dots = dots.get_mut(..width * height).ok_or("too little room for the picture")?;
        // Where each dot's pixels end in a row: pixel x is in dot x * width / w.
        let spans = (1..=width).map(|dot| (dot * w).div_ceil(width) as u32).collect();
        Ok(Self { rows: h, width, height, spans, sums: alloc::vec![Sum::default(); width], dots, there: 0, decoded: 0, between })
    }

    fn row(&mut self, y: usize, row: &[u32]) {
        // More rows than it says are passed over.
        let Some(line) = self.dots.get_mut(self.there..self.there + self.width) else { return };
        if self.width == row.len() && self.height == self.rows { line.copy_from_slice(row); self.there += self.width; } else {
            let mut from = 0;
            for (sum, &end) in self.sums.iter_mut().zip(&self.spans) { let end = (end as usize).min(row.len()); sum.add_row(&row[from..end]); from = end; }
            // The last row of a row of dots.
            if (y + 1) * self.height / self.rows > y * self.height / self.rows {
                let mut means = Means::default();
                for (dot, sum) in line.iter_mut().zip(&self.sums) { *dot = means.mean(sum); }
                self.there += self.width;
                self.sums.fill(Sum::default());
            }
        }
        self.read(row.len());
    }

    // So many pixels more were decoded.
    fn read(&mut self, pixels: usize) {
        self.decoded += pixels;
        if self.decoded >= PART { self.decoded = 0; (self.between)(); }
    }

    fn drawn(&self, kind: &'static str, stored: (usize, usize)) -> Result<Drawn, &'static str> {
        if self.there != self.width * self.height { return Err("a picture of fewer rows than it says"); }
        Ok(Drawn { kind, stored, coarse: false, width: self.width, height: self.height })
    }
}

/// Shrinks a picture's dots to fit in `most` across and down, into the first of `to`; returns how many there are of them.
pub fn shrink(dots: &[u32], size: (usize, usize), most: (usize, usize), to: &mut [u32]) -> Result<(usize, usize), &'static str> {
    if size.0 == 0 || size.1 == 0 { return Err("an empty picture"); }
    let none = &mut || {};
    let mut whole = Shrink::new(size, most, to, none)?;
    for (y, row) in dots.chunks_exact(size.0).take(size.1).enumerate() { whole.row(y, row); }
    whole.drawn("", size).map(|drawn| (drawn.width, drawn.height))
}

/// What `data` is, "JPEG", "PNG", "GIF", "WEBP" or "BMP", and the size it is stored at; its beginning is enough.
pub fn size(data: &[u8]) -> Option<(&'static str, (usize, usize))> {
    let of = |kind, size: Option<(usize, usize)>| size.map(|size| (kind, size));
    of("PNG", png::size(data)).or_else(|| of("JPEG", jpegdec::size(data))).or_else(|| of("GIF", gif::size(data))).or_else(|| of("WEBP", webp::size(data))).or_else(|| of("BMP", bmp::size(data)))
}

/// The dots `draw` needs room for: those of the picture in `data` shrunk to fit in `most`.
pub fn room(data: &[u8], most: (usize, usize)) -> Result<usize, &'static str> {
    let (_, (w, h)) = size(data).ok_or("no JPEG, PNG, GIF, WebP or BMP")?;
    if w == 0 || h == 0 || w > LIMIT || h > LIMIT || w * h > AREA { return Err("too large a picture, or an empty one"); }
    // An eighth of it, rounded up, may be shrunk to a row or a column more.
    let dots = |size: (usize, usize)| { let (width, height) = shrunk(size, most); width * height };
    Ok(dots((w, h)).max(dots((w.div_ceil(8), h.div_ceil(8)))))
}

/// Draws a picture shrunk to fit in `most` dots across and down into `dots`; what is clear in it is `under`. `between` is
/// called every `PART` pixels: a large picture takes longer than the sound that is queued. An interlaced one is read before
/// its first row, and shrunk after (000-APP-0388). Of a progressive JPEG an eighth
/// of its size is read where it is enough (268-APP-0265).
pub fn draw(data: &[u8], under: u32, most: (usize, usize), dots: &mut [u32], between: &mut dyn FnMut()) -> Result<Drawn, &'static str> {
    room(data, most)?;
    let (kind, stored) = size(data).ok_or("no JPEG, PNG, GIF, WebP or BMP")?;
    let (w, h) = stored;
    let whole = RefCell::new(Shrink::new(stored, most, &mut *dots, &mut *between)?);
    let (row, read) = (&mut |y: usize, row: &[u32]| whole.borrow_mut().row(y, row), &mut |pixels| whole.borrow_mut().read(pixels));
    let decoded = match kind { "PNG" => png::decode_told(data, under, LIMIT, row, read), "GIF" => gif::decode_told(data, under, LIMIT, row, read), "WEBP" => webp::decode(data, under, LIMIT, row), "BMP" => bmp::decode(data, LIMIT, row), _ => jpegdec::decode(data, LIMIT, row) };
    let mut whole = whole.into_inner();
    if decoded != Err(jpegdec::PROGRESSIVE) { return decoded.and_then(|_| whole.drawn(kind, stored)); }
    let (kind, eighth) = ("PROGRESSIVE JPEG", (w.div_ceil(8), h.div_ceil(8)));
    let coarse = whole.width > eighth.0 || whole.height > eighth.1;
    if coarse && jpegdec::progressive(data, LIMIT, &mut |y, row| whole.row(y, row)).is_ok() { return whole.drawn(kind, stored); }
    let mut small = Shrink::new(eighth, most, dots, between)?;
    jpegdec::preview(data, LIMIT, &mut |y, row| small.row(y, row))?;
    Ok(Drawn { coarse, ..small.drawn(kind, stored)? })
}

impl Picture {
    /// The picture in `data` as `draw` draws it.
    pub fn decode(data: &[u8], under: u32, most: (usize, usize), between: &mut dyn FnMut()) -> Result<Self, &'static str> {
        let (mut dots, room) = (Vec::new(), room(data, most)?);
        dots.try_reserve_exact(room).map_err(|_| "not enough memory for the picture")?;
        dots.resize(room, 0);
        let Drawn { kind, stored, coarse, width, height } = draw(data, under, most, &mut dots, between)?;
        dots.truncate(width * height);
        Ok(Self { kind, stored, coarse, width, height, dots })
    }

    /// The cells it takes in at most `cols` by `rows`, its shape kept: a cell is twice as tall as wide.
    pub fn fit(&self, cols: usize, rows: usize) -> (usize, usize) { fit(self.stored, cols, rows) }

    /// A cell of a picture `cols` by `rows`: the character, its colour and the ground's.
    pub fn cell(&self, x: usize, y: usize, cols: usize, rows: usize) -> (char, u32, u32) {
        // The mean of the dots kept that fall in a dot shown, one of them at least.
        let dot = |x: usize, y: usize| {
            let span = |at: usize, of: usize, side: usize| { let from = at * side / of; from..((at + 1) * side / of).max(from + 1) };
            let mut sum = Sum::default();
            for y in span(y, rows * 2, self.height) { for x in span(x, cols * 2, self.width) { sum.add(self.dots[y * self.width + x]); } }
            sum.mean()
        };
        block([dot(x * 2, y * 2), dot(x * 2 + 1, y * 2), dot(x * 2, y * 2 + 1), dot(x * 2 + 1, y * 2 + 1)])
    }

    /// Its cells in order, each with its column and row.
    pub fn cells(&self, cols: usize, rows: usize) -> impl Iterator<Item = (usize, usize, char, u32, u32)> + '_ {
        (0..rows).flat_map(move |y| (0..cols).map(move |x| { let (ch, fg, bg) = self.cell(x, y, cols, rows); (x, y, ch, fg, bg) }))
    }
}

/// The cells a picture of size (`w`, `h`) takes in at most `cols` by `rows`.
pub fn fit((w, h): (usize, usize), cols: usize, rows: usize) -> (usize, usize) {
    if w == 0 || h == 0 { return (0, 0); }
    let rows = rows.min(cols * h / (2 * w));
    if rows == 0 { (0, 0) } else { (((2 * rows * w + h / 2) / h).max(1), rows) }
}

/// The block and the two colours nearest to four dots: of the eight ways to part them, the one whose dots differ least from
/// their part's mean.
pub fn block(dots: [u32; 4]) -> (char, u32, u32) {
    let mut best = (u32::MAX, ' ', 0, 0);
    for (mask, ch) in BLOCKS.into_iter().enumerate() {
        let mut parts = [Sum::default(); 2];
        for (i, &p) in dots.iter().enumerate() { parts[mask >> i & 1].add(p); }
        let (bg, fg) = (parts[0].mean(), if mask == 0 { parts[0].mean() } else { parts[1].mean() });
        let error = dots.iter().enumerate().map(|(i, &p)| channels(p).into_iter().zip(channels(if mask >> i & 1 == 1 { fg } else { bg })).map(|(a, b)| a.abs_diff(b).pow(2)).sum::<u32>()).sum();
        if error < best.0 { best = (error, ch, fg, bg); }
    }
    (best.1, best.2, best.3)
}
