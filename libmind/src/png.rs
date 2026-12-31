//! PNG pictures (000-APP-0050's backgrounds) decoded a row at a time: greyscale, RGB, palette, with or without
//! alpha, 1 to 16 bits a sample. Alpha is laid over a colour the caller gives. Rows are handed to a sink as `0x00RRGGBB`
//! pixels as they come out of the zlib stream (`inflate`), read from the file's chunks where they lie; an interlaced picture
//! is held whole first (000-APP-0387). No system calls: host-tested in tests/image_host.rs.
use crate::inflate;
use alloc::vec;
use alloc::vec::Vec;

pub type Error = &'static str;

/// The picture's width and height, from its header.
pub fn size(data: &[u8]) -> Option<(usize, usize)> {
    if data.len() < 24 || &data[..8] != b"\x89PNG\r\n\x1a\n" || &data[12..16] != b"IHDR" { return None; }
    let be = |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
    Some((be(16), be(20)))
}

/// Which of what is left, above and at the corner is nearest to left + above - corner.
pub fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
}

/// The passes of an interlaced picture (Adam7): where the first pixel of each is across and down, and how far it is from one to
/// the next.
const PASSES: [[usize; 4]; 7] = [[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]];

/// A picture's parts: how its rows are made, the palette and what is transparent of it, and its compressed data where it
/// lies in the file.
pub struct Png<'a> { pub width: usize, pub height: usize, pub depth: u8, pub colour: u8, pub interlaced: bool, pub palette: &'a [u8], pub alpha: &'a [u8], pub packed: Vec<&'a [u8]> }

impl<'a> Png<'a> {
    /// Refuses pictures wider or taller than `limit` pixels.
    pub fn open(data: &'a [u8], limit: usize) -> Result<Self, Error> {
        let (width, height) = size(data).ok_or("not a PNG")?;
        if data.len() < 33 { return Err("a PNG cut short"); }
        if width == 0 || height == 0 || width > limit || height > limit { return Err("too large a PNG"); }
        let (depth, colour, interlaced) = (data[24], data[25], data[28] != 0);
        if colour > 6 || matches!(colour, 1 | 5) { return Err("a PNG of an unknown colour type"); }
        if !matches!((colour, depth), (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) | (2 | 4 | 6, 8 | 16)) { return Err("a PNG of an unknown bit depth"); }
        let mut png = Self { width, height, depth, colour, interlaced, palette: &[], alpha: &[], packed: Vec::new() };
        // The chunks: the palette, its transparency, and the compressed data joined.
        let mut at = 8;
        while at + 12 <= data.len() {
            let len = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
            let kind = &data[at + 4..at + 8];
            let body = data.get(at + 8..at + 8 + len).ok_or("a chunk cut short")?;
            match kind { b"PLTE" => png.palette = body, b"tRNS" => png.alpha = body, b"IDAT" => png.packed.push(body), b"IEND" => break, _ => {} }
            at += 12 + len;
        }
        if colour == 3 && png.palette.is_empty() { return Err("a palette PNG without its palette"); }
        Ok(png)
    }

    /// The samples of a pixel.
    pub fn channels(&self) -> usize { match self.colour { 2 => 3, 4 => 2, 6 => 4, _ => 1 } }

    /// The bytes of a row.
    pub fn stride(&self) -> usize { self.bytes(self.width) }
    fn bits(&self) -> usize { self.channels() * self.depth as usize }
    fn bytes(&self, width: usize) -> usize { (width * self.bits()).div_ceil(8) }

    /// The rows of samples, without their filters.
    pub fn rows(&self, row: &mut dyn FnMut(usize, &[u8])) -> Result<(), Error> { self.rows_told(row, &mut |_| {}) }

    // As `rows`; `read` is told how many pixels each row of a pass has: all passes are read before the first row is whole.
    fn rows_told(&self, row: &mut dyn FnMut(usize, &[u8]), read: &mut dyn FnMut(usize)) -> Result<(), Error> {
        if !self.interlaced { return self.stored(&[(self.width, self.height)], &mut |_, y, line| row(y, line)); }
        let (stride, bits) = (self.stride(), self.bits());
        let mut whole = Vec::new();
        whole.try_reserve_exact(stride * self.height).map_err(|_| "not enough memory for the picture")?;
        whole.resize(stride * self.height, 0u8);
        // How many of its pixels are across and down in each pass.
        let sizes = PASSES.map(|[x, y, across, down]| (self.width.saturating_sub(x).div_ceil(across), self.height.saturating_sub(y).div_ceil(down)));
        self.stored(&sizes, &mut |pass, y, line| {
            let [first, top, across, down] = PASSES[pass];
            let to = &mut whole[(top + y * down) * stride..][..stride];
            for x in 0..sizes[pass].0 {
                let at = first + x * across;
                if bits >= 8 { to[at * bits / 8..][..bits / 8].copy_from_slice(&line[x * bits / 8..][..bits / 8]); }
                else { to[at * bits / 8] |= (line[x * bits / 8] << (x * bits % 8) & 0xFFu8 << (8 - bits)) >> (at * bits % 8); }
            }
            read(sizes[pass].0);
        })?;
        for (y, line) in whole.chunks_exact(stride).enumerate() { row(y, line); }
        Ok(())
    }

    /// The rows as they are stored, in parts of so many pixels across and down, each with the number of its part.
    fn stored(&self, parts: &[(usize, usize)], row: &mut dyn FnMut(usize, usize, &[u8])) -> Result<(), Error> {
        let step = self.bits().div_ceil(8); // bytes to the same byte of the pixel to the left
        let mut parts = parts.iter().enumerate().filter(|(_, (w, h))| *w > 0 && *h > 0).map(|(part, &(w, h))| (part, self.bytes(w), h));
        let (mut part, mut stride, mut height) = parts.next().ok_or("an empty PNG")?;
        let (mut previous, mut current, mut y) = (vec![0u8; stride], Vec::with_capacity(self.stride() + 1), 0);
        let (mut bad, mut done) = (None, false);
        inflate::zlib_parts(&self.packed, &mut |piece| {
            for &byte in piece {
                if done { return false; }
                current.push(byte);
                if current.len() < stride + 1 { continue; }
                let filter = current[0];
                let line = &mut current[1..];
                for i in 0..stride {
                    let (a, b, c) = (if i >= step { line[i - step] } else { 0 }, previous[i], if i >= step { previous[i - step] } else { 0 });
                    line[i] = match filter {
                        0 => line[i], 1 => line[i].wrapping_add(a), 2 => line[i].wrapping_add(b),
                        3 => line[i].wrapping_add(((a as u16 + b as u16) / 2) as u8), 4 => line[i].wrapping_add(paeth(a, b, c)),
                        _ => { bad = Some("a row of an unknown filter"); return false; }
                    };
                }
                row(part, y, line);
                previous.copy_from_slice(line);
                current.clear();
                y += 1;
                if y < height { continue; }
                match parts.next() {
                    Some(next) => { (part, stride, height) = next; y = 0; previous.clear(); previous.resize(stride, 0); }
                    None => done = true,
                }
            }
            !done
        })?;
        if let Some(error) = bad { return Err(error); }
        if !done { return Err("the picture's data ends early"); }
        Ok(())
    }

    /// The one colour that is clear in a picture without alpha, by the values of its samples.
    pub fn key(&self) -> Option<[u16; 3]> {
        let one = |k: usize| self.alpha.get(2 * k..2 * k + 2).map(|two| u16::from_be_bytes([two[0], two[1]]) & (u16::MAX >> (16 - self.depth as u32)));
        match self.colour { 0 => one(0).map(|v| [v, v, v]), 2 => Some([one(0)?, one(1)?, one(2)?]), _ => None }
    }

    /// The colours and the alpha of a stored row's pixels, all of them told in 8 bits.
    pub fn pixels<'r>(&'r self, line: &'r [u8]) -> impl Iterator<Item = [u8; 4]> + 'r {
        let (channels, depth) = (self.channels(), self.depth as usize);
        let few = move |x: usize, k: usize| { let bit = (x * channels + k) * depth; line[bit / 8] >> (8 - depth - bit % 8) & ((1 << depth) - 1) };
        // A sample's value scaled to 8 bits; of a palette its number.
        let sample = move |x: usize, k: usize| -> u8 {
            match depth {
                16 => line[(x * channels + k) * 2],
                8 => line[x * channels + k],
                _ if self.colour == 3 => few(x, k),
                d => (few(x, k) as u32 * 255 / ((1 << d) - 1)) as u8,
            }
        };
        let key = self.key();
        let is_clear = move |x: usize| key.is_some_and(|key| (0..channels).all(|k| key[k] == match depth { 16 => u16::from_be_bytes([line[(x * channels + k) * 2], line[(x * channels + k) * 2 + 1]]), 8 => line[x * channels + k] as u16, _ => few(x, k) as u16 }));
        let alpha = move |x: usize| if is_clear(x) { 0 } else { 255 };
        (0..self.width).map(move |x| match self.colour {
            0 => { let v = sample(x, 0); [v, v, v, alpha(x)] }
            2 => [sample(x, 0), sample(x, 1), sample(x, 2), alpha(x)],
            3 => {
                let i = sample(x, 0) as usize;
                let c = self.palette.get(i * 3..i * 3 + 3).unwrap_or(&[0, 0, 0]);
                [c[0], c[1], c[2], self.alpha.get(i).copied().unwrap_or(255)]
            }
            4 => { let v = sample(x, 0); [v, v, v, sample(x, 1)] }
            _ => [sample(x, 0), sample(x, 1), sample(x, 2), sample(x, 3)],
        })
    }
}

/// Decodes `data`, handing each row (its number, its pixels) to `row`; alpha is laid over `under`. Refuses pictures
/// wider or taller than `limit` pixels.
pub fn decode(data: &[u8], under: u32, limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> { decode_told(data, under, limit, row, &mut |_| {}) }

/// As `decode`; `read` is told of an interlaced picture's pixels as they are read, all of them before the first row.
pub fn decode_told(data: &[u8], under: u32, limit: usize, row: &mut dyn FnMut(usize, &[u32]), read: &mut dyn FnMut(usize)) -> Result<(usize, usize), Error> {
    let png = Png::open(data, limit)?;
    let blend = |c: u8, a: u8, shift: u32| ((c as u32 * a as u32 + ((under >> shift) & 0xFF) * (255 - a as u32)) / 255) << shift;
    let mut pixels = vec![0u32; png.width];
    png.rows_told(&mut |y, line| {
        for (p, [r, g, b, a]) in pixels.iter_mut().zip(png.pixels(line)) { *p = blend(r, a, 16) | blend(g, a, 8) | blend(b, a, 0); }
        row(y, &pixels);
    }, read)?;
    Ok((png.width, png.height))
}
