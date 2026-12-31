//! GIF pictures (000-APP-0387): the first one of a file, a row at a time as its codes are read; one whose rows come interlaced
//! is held whole first. A dot is a number in its palette, or clear. The pictures of one that moves (267-APP-0389) are drawn one
//! over another on a stage. No system calls: host-tested in tests/image_host.rs.
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

pub type Error = &'static str;

/// A dot that shows what is under the picture.
pub const CLEAR: u16 = 256;
/// The most codes there are at a time.
const CODES: usize = 4096;
const SHORT: Error = "a GIF cut short";

/// The picture's width and height, from the file's header.
pub fn size(data: &[u8]) -> Option<(usize, usize)> {
    let &[b'G', b'I', b'F', b'8', b'7' | b'9', b'a', w0, w1, h0, h1, ..] = data else { return None };
    Some((u16::from_le_bytes([w0, w1]) as usize, u16::from_le_bytes([h0, h1]) as usize))
}

/// A picture of a file: its palette, and the codes of its dots where they lie.
pub struct Gif<'a> {
    pub width: usize, pub height: usize, pub palette: &'a [u8], clear: Option<u8>, left: usize, top: usize, wide: usize, high: usize, interlaced: bool, least: u32, codes: &'a [u8],
    /** How long it is shown, in hundredths of a second, and what becomes of it before the next one. */ pause: u16, after: u8,
}

/// The palette that a byte of flags tells of, and what is behind it.
fn palette(flags: u8, data: &[u8]) -> Result<(&[u8], &[u8]), Error> { if flags & 0x80 == 0 { Ok((&[], data)) } else { data.split_at_checked(3 << ((flags & 7) + 1)).ok_or(SHORT) } }

/// What is behind a row of blocks, each with its length before it.
fn behind(mut data: &[u8]) -> Result<&[u8], Error> {
    while let [length @ 1..=255, rest @ ..] = data { data = rest.get(*length as usize..).ok_or(SHORT)?; }
    data.get(1..).ok_or(SHORT)
}

/// The pictures of a file, one after another.
pub struct Pictures<'a> {
    pub width: usize, pub height: usize, palette: &'a [u8],
    /** What was not looked at yet, and whether it begins with the codes of the last picture. */ rest: &'a [u8], within: bool,
    /** How often they are shown again after the first time, 0: for ever; none if the file does not say. */ pub repeats: Option<u16>,
}

impl<'a> Pictures<'a> {
    /// Refuses files whose pictures are wider or taller than `limit` dots.
    pub fn open(data: &'a [u8], limit: usize) -> Result<Self, Error> {
        let (width, height) = size(data).ok_or("not a GIF")?;
        if width == 0 || height == 0 || width > limit || height > limit { return Err("too large a GIF, or an empty one"); }
        let (palette, rest) = palette(*data.get(10).ok_or(SHORT)?, data.get(13..).ok_or(SHORT)?)?;
        Ok(Self { width, height, palette, rest, within: false, repeats: None })
    }

    /// The next one; none: there are no more.
    pub fn next(&mut self) -> Result<Option<Gif<'a>>, Error> {
        if core::mem::take(&mut self.within) { self.rest = behind(self.rest)?; }
        let (width, height, all) = (self.width, self.height, self.palette);
        let (mut clear, mut pause, mut after) = (None, 0, 0);
        loop {
            match *self.rest {
                [0x21, label, ref body @ ..] => {
                    match (label, body) {
                        // What is said of the picture after it: how long it is shown, and which of its colours is clear.
                        (0xF9, [4..=255, flags, p0, p1, number, ..]) => (clear, pause, after) = ((flags & 1 != 0).then_some(*number), u16::from_le_bytes([*p0, *p1]), flags >> 2 & 7),
                        // Words to be shown would have been that picture.
                        (1, _) => (clear, pause, after) = (None, 0, 0),
                        (0xFF, [11, ..]) if body.get(1..12) == Some(b"NETSCAPE2.0") => if let Some(&[3..=255, 1, low, high]) = body.get(12..16) { self.repeats = Some(u16::from_le_bytes([low, high])); },
                        _ => {}
                    }
                    self.rest = behind(body)?;
                }
                [0x2C, x0, x1, y0, y1, w0, w1, h0, h1, flags, ref rest @ ..] => {
                    let [left, top, wide, high] = [[x0, x1], [y0, y1], [w0, w1], [h0, h1]].map(|two| u16::from_le_bytes(two) as usize);
                    let (own, rest) = palette(flags, rest)?;
                    let (&least, codes) = rest.split_first().ok_or(SHORT)?;
                    let palette = if own.is_empty() { all } else { own };
                    if palette.is_empty() { return Err("a GIF without its palette"); }
                    if wide == 0 || high == 0 || !(1..=8).contains(&least) { return Err("a damaged GIF"); }
                    (self.rest, self.within) = (codes, true);
                    return Ok(Some(Gif { width, height, palette, clear, left, top, wide, high, interlaced: flags & 0x40 != 0, least: least.into(), codes, pause, after }));
                }
                [0x3B, ..] => return Ok(None),
                [] | [0x21 | 0x2C, ..] => return Err(SHORT),
                _ => return Err("a damaged GIF"),
            }
        }
    }
}

/// How many pictures a file has, up to where it is damaged, and how often they are shown again (`Pictures::repeats`).
pub fn count(data: &[u8]) -> (usize, Option<u16>) {
    let Ok(mut pictures) = Pictures::open(data, usize::MAX) else { return (0, None) };
    let mut count = 0;
    while let Ok(Some(_)) = pictures.next() { count += 1; }
    (count, pictures.repeats)
}

impl<'a> Gif<'a> {
    /// The first of a file; refuses pictures wider or taller than `limit` dots.
    pub fn open(data: &'a [u8], limit: usize) -> Result<Self, Error> { Pictures::open(data, limit)?.next()?.ok_or("a GIF without a picture") }

    /// How long it is shown, in milliseconds; of a hundredth of a second or none nothing would be seen.
    pub fn pause(&self) -> u32 { if self.pause < 2 { 100 } else { u32::from(self.pause) * 10 } }

    // The row that comes so many rows after the first: interlaced each eighth, those between them, and so on.
    fn way(&self, mut nth: usize) -> usize {
        if !self.interlaced { return nth; }
        for (first, step) in [(0, 8), (4, 8), (2, 4), (1, 2)] {
            let rows = self.high.saturating_sub(first).div_ceil(step);
            if nth < rows { return first + nth * step; }
            nth -= rows;
        }
        self.high
    }

    /// The colour of a dot; none if it is clear.
    pub fn colour(&self, dot: u16) -> Option<[u8; 3]> {
        if dot >= CLEAR { return None; }
        let at = 3 * dot as usize;
        Some(self.palette.get(at..at + 3).map_or([0; 3], |c| [c[0], c[1], c[2]]))
    }

    // 0xRRGGBB of each dot.
    fn colours(&self, under: u32) -> [u32; CLEAR as usize + 1] { core::array::from_fn(|dot| self.colour(dot as u16).map_or(under, |[r, g, b]| u32::from_be_bytes([0, r, g, b]))) }

    /// The rows of the whole picture in order.
    pub fn rows(&self, row: &mut dyn FnMut(usize, &[u16])) -> Result<(), Error> { self.rows_told(row, &mut |_| {}) }

    // As `rows`; `read` is told how many dots each row of an interlaced picture has: all are read before the first is given.
    fn rows_told(&self, row: &mut dyn FnMut(usize, &[u16]), read: &mut dyn FnMut(usize)) -> Result<(), Error> {
        let mut line = vec![CLEAR; self.width];
        for y in 0..self.top.min(self.height) { row(y, &line); }
        let shown = self.left.min(self.width)..(self.left + self.wide).min(self.width);
        let mut put = |y: usize, dots: &[u8]| {
            if self.top + y >= self.height { return; }
            for (to, &dot) in line[shown.clone()].iter_mut().zip(dots) { *to = if self.clear == Some(dot) { CLEAR } else { dot.into() }; }
            row(self.top + y, &line);
        };
        if self.interlaced {
            let mut whole = Vec::new();
            whole.try_reserve_exact(self.wide * self.high).map_err(|_| "not enough memory for the picture")?;
            whole.resize(self.wide * self.high, 0);
            self.stored(&mut |nth, dots| { whole[self.way(nth) * self.wide..][..self.wide].copy_from_slice(dots); read(self.wide); })?;
            for (y, dots) in whole.chunks_exact(self.wide).enumerate() { put(y, dots); }
        } else { self.stored(&mut put)?; }
        line.fill(CLEAR);
        for y in self.top + self.high..self.height { row(y, &line); }
        Ok(())
    }

    /// The rows as they are stored (LZW, the lowest bits first).
    fn stored(&self, row: &mut dyn FnMut(usize, &[u8])) -> Result<(), Error> {
        let (reset, end) = (1usize << self.least, (1usize << self.least) + 1);
        // Of each code the one it goes on from and its last dot; the dots of one code from the last to the first.
        let mut table: Box<[(u16, u8)]> = vec![(0, 0); CODES].into();
        let mut dots = Vec::with_capacity(CODES);
        let (mut line, mut y) = (Vec::with_capacity(self.wide), 0);
        let (mut next, mut bits, mut before) = (end + 1, self.least + 1, None);
        let (mut held, mut count, mut codes) = (0u32, 0, self.codes);
        while let [length @ 1..=255, rest @ ..] = codes {
            // A file that ends within a block may have all dots.
            let (block, behind) = rest.split_at((*length as usize).min(rest.len()));
            codes = behind;
            for &byte in block {
                held |= u32::from(byte) << count;
                count += 8;
                while count >= bits {
                    let code = (held & ((1 << bits) - 1)) as usize;
                    held >>= bits;
                    count -= bits;
                    if code == reset { (next, bits, before) = (end + 1, self.least + 1, None); continue; }
                    if code == end { return Err("the picture's data ends early"); }
                    dots.clear();
                    let mut at = code;
                    if let Some((last, first)) = before {
                        if code > next { return Err("a damaged GIF"); }
                        // A code that is made by itself: the one before it and its first dot.
                        if code == next { dots.push(first); at = last; }
                    } else if code > end { return Err("a damaged GIF"); }
                    while at > end { let (from, dot) = table[at]; dots.push(dot); at = from as usize; }
                    let first = at as u8;
                    dots.push(first);
                    if let (Some((last, _)), true) = (before, next < CODES) {
                        table[next] = (last as u16, first);
                        next += 1;
                        if next == 1 << bits && bits < 12 { bits += 1; }
                    }
                    before = Some((code, first));
                    for &dot in dots.iter().rev() {
                        line.push(dot);
                        if line.len() < self.wide { continue; }
                        row(y, &line);
                        line.clear();
                        y += 1;
                        if y == self.high { return Ok(()); }
                    }
                }
            }
        }
        Err("the picture's data ends early")
    }
}

/// What becomes of the last picture before the next one is drawn.
#[derive(Default)]
enum Gone { #[default] Stays, Clears(Place), /** What was there before it. */ Returns(Place, Vec<u32>) }

/// The part of the stage that a picture takes: its columns and rows.
#[derive(Clone)]
struct Place { across: core::ops::Range<usize>, down: core::ops::Range<usize> }

/// Where the pictures of a moving GIF are drawn one over another.
pub struct Stage { pub width: usize, pub height: usize, pub dots: Vec<u32>, under: u32, /** How many were drawn, how long the last one is shown, */ drawn: usize, pause: u32, /** how much of the file is after it, */ left: usize, gone: Gone }

impl Stage {
    /// An empty one for the file; what is clear is `under`. Refuses one of more than `most` dots.
    pub fn new(data: &[u8], under: u32, most: usize) -> Result<Self, Error> {
        let Pictures { width, height, rest, .. } = Pictures::open(data, usize::MAX)?;
        if width * height > most { return Err("too large a moving GIF"); }
        let mut dots = Vec::new();
        dots.try_reserve_exact(width * height).map_err(|_| "not enough memory for the picture")?;
        dots.resize(width * height, under);
        Ok(Self { width, height, dots, under, drawn: 0, pause: 0, left: rest.len(), gone: Gone::Stays })
    }

    /// Draws those up to the picture `number` of the same file, 0 the first, after those it has; from the first again if it
    /// is before them. Returns how long it is shown, in milliseconds. One that cannot be read leaves the stage empty.
    pub fn show(&mut self, data: &[u8], number: usize) -> Result<u32, Error> {
        if number + 1 < self.drawn { self.clear(data)?; }
        let shown = self.up_to(data, number);
        if shown.is_err() { self.clear(data)?; }
        shown.map(|_| self.pause)
    }

    fn clear(&mut self, data: &[u8]) -> Result<(), Error> {
        self.dots.fill(self.under);
        (self.drawn, self.gone, self.left) = (0, Gone::Stays, Pictures::open(data, usize::MAX)?.rest.len());
        Ok(())
    }

    fn up_to(&mut self, data: &[u8], number: usize) -> Result<(), Error> {
        let mut pictures = Pictures::open(data, usize::MAX)?;
        if (pictures.width, pictures.height) != (self.width, self.height) { return Err("another GIF"); }
        (pictures.rest, pictures.within) = (data.get(data.len().saturating_sub(self.left)..).unwrap_or(&[]), self.drawn > 0);
        while self.drawn <= number {
            let picture = pictures.next()?.ok_or("a GIF of fewer pictures")?;
            self.draw(&picture)?;
            (self.drawn, self.pause, self.left) = (self.drawn + 1, picture.pause(), pictures.rest.len());
        }
        Ok(())
    }

    fn draw(&mut self, gif: &Gif) -> Result<(), Error> {
        let (width, under) = (self.width, self.under);
        match core::mem::take(&mut self.gone) {
            Gone::Stays => {}
            Gone::Clears(Place { across, down }) => for y in down { self.dots[y * width..][across.clone()].fill(under); },
            Gone::Returns(Place { across, down }, was) => for (y, row) in down.zip(was.chunks_exact(across.len().max(1))) { self.dots[y * width..][across.clone()].copy_from_slice(row); },
        }
        let place = Place { across: gif.left.min(width)..(gif.left + gif.wide).min(width), down: gif.top.min(self.height)..(gif.top + gif.high).min(self.height) };
        self.gone = match gif.after {
            2 => Gone::Clears(place.clone()),
            3 => {
                let mut was = Vec::new();
                was.try_reserve_exact(place.across.len() * place.down.len()).map_err(|_| "not enough memory for the picture")?;
                for y in place.down.clone() { was.extend_from_slice(&self.dots[y * width..][place.across.clone()]); }
                Gone::Returns(place.clone(), was)
            }
            _ => Gone::Stays,
        };
        let colours = gif.colours(under);
        gif.stored(&mut |nth, dots| {
            let y = gif.top + gif.way(nth);
            if y >= place.down.end { return; }
            for (to, &dot) in self.dots[y * width..][place.across.clone()].iter_mut().zip(dots) { if gif.clear != Some(dot) { *to = colours[dot as usize]; } }
        })
    }
}

/// Decodes the first picture of `data`, handing each row (its number, its pixels) to `row`; what is clear is `under`. Refuses
/// pictures wider or taller than `limit` pixels.
pub fn decode(data: &[u8], under: u32, limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> { decode_told(data, under, limit, row, &mut |_| {}) }

/// As `decode`; `read` is told of an interlaced picture's dots as they are read, all of them before the first row.
pub fn decode_told(data: &[u8], under: u32, limit: usize, row: &mut dyn FnMut(usize, &[u32]), read: &mut dyn FnMut(usize)) -> Result<(usize, usize), Error> {
    let gif = Gif::open(data, limit)?;
    let colours = gif.colours(under);
    let mut pixels = vec![0u32; gif.width];
    gif.rows_told(&mut |y, line| {
        for (p, &dot) in pixels.iter_mut().zip(line) { *p = colours[dot as usize]; }
        row(y, &pixels);
    }, read)?;
    Ok((gif.width, gif.height))
}
