//! Baseline JPEG pictures (000-APP-0050's backgrounds, a camera's Motion JPEG frames, 158-DRV-0084) decoded a row of
//! blocks at a time: 8-bit greyscale or YCbCr, any sampling factors, Huffman coding with restart markers. Rows go to a
//! sink as `0x00RRGGBB` pixels as each row of blocks is done, so a large photo is never held whole. Of a progressive one
//! `preview` gives an eighth of its size (268-APP-0265); 12-bit pictures are refused. A picture without Huffman tables
//! takes the standard ones (JPEG Annex K.3), as a UVC camera's frames may (USB Video Class, Motion-JPEG payload). The
//! input may be a device's: every length and value is bounded, and a picture whose coded data runs out is refused
//! (`CUT_SHORT`), never padded out. No system calls: host-tested and fuzzed in tests/image_host.rs. The inverse DCT is
//! rewritten after the Independent JPEG Group's libjpeg 6b (`jidctint.c`): this software is based in part on the work of
//! the Independent JPEG Group (THIRD_PARTY.md, LICENSES/IJG.txt).
use crate::jpeg::{AC_CHROMA, AC_LUMA, DC_CHROMA, DC_LUMA, ZIGZAG};
use alloc::vec;
use alloc::vec::Vec;

pub type Error = &'static str;

/// A picture whose coded data ran out before its last block: a frame cut short.
pub const CUT_SHORT: Error = "a JPEG cut short";
/// A progressive picture, of which `preview` gives a small one.
pub const PROGRESSIVE: Error = "a progressive JPEG";

// The inverse DCT of IJG libjpeg 6b's jidctint.c (jpeg_idct_islow) rewritten: Loeffler, Ligtenberg and Moschytz's 8-point
// transform, the inverse of jpeg.rs's; columns, then rows, in 64-bit integers so that no bounded coefficient overflows.
const CONST_BITS: u32 = 13;
const PASS1_BITS: u32 = 2;
const F0_298: i64 = 2446; // 0.298631336 × 2^13, and so on
const F0_390: i64 = 3196;
const F0_541: i64 = 4433;
const F0_765: i64 = 6270;
const F0_899: i64 = 7373;
const F1_175: i64 = 9633;
const F1_501: i64 = 12299;
const F1_847: i64 = 15137;
const F1_961: i64 = 16069;
const F2_053: i64 = 16819;
const F2_562: i64 = 20995;
const F3_072: i64 = 25172;

// The 8-point transform of `i`, its results 2^CONST_BITS times too large.
fn idct8(i: [i64; 8]) -> [i64; 8] {
    let z1 = (i[2] + i[6]) * F0_541;
    let (e2, e3) = (z1 - i[6] * F1_847, z1 + i[2] * F0_765);
    let (e0, e1) = ((i[0] + i[4]) << CONST_BITS, (i[0] - i[4]) << CONST_BITS);
    let (t10, t13, t11, t12) = (e0 + e3, e0 - e3, e1 + e2, e1 - e2);
    let (o0, o1, o2, o3) = (i[7], i[5], i[3], i[1]);
    let z5 = (o0 + o2 + o1 + o3) * F1_175;
    let (z1, z2) = (-(o0 + o3) * F0_899, -(o1 + o2) * F2_562);
    let (z3, z4) = (z5 - (o0 + o2) * F1_961, z5 - (o1 + o3) * F0_390);
    let (o0, o1, o2, o3) = (o0 * F0_298 + z1 + z3, o1 * F2_053 + z2 + z4, o2 * F3_072 + z2 + z3, o3 * F1_501 + z1 + z4);
    [t10 + o3, t11 + o2, t12 + o1, t13 + o0, t13 - o0, t12 - o1, t11 - o2, t10 - o3]
}

fn descale(x: i64, n: u32) -> i64 { (x + (1 << (n - 1))) >> n }

// 8 × 8 coefficients (natural order, dequantized) into samples, 0..=255. `flat`: no AC coefficient.
fn idct(block: &[i32; 64], flat: bool, out: &mut [u8; 64]) {
    if flat {
        out.fill((((block[0] as i64 + 4) >> 3) + 128).clamp(0, 255) as u8);
        return;
    }
    let mut work = [0i64; 64];
    for x in 0..8 {
        let column: [i64; 8] = core::array::from_fn(|y| block[y * 8 + x] as i64);
        if column[1..].iter().all(|&c| c == 0) {
            for y in 0..8 { work[y * 8 + x] = column[0] << PASS1_BITS; }
            continue;
        }
        let t = idct8(column);
        for y in 0..8 { work[y * 8 + x] = descale(t[y], CONST_BITS - PASS1_BITS); }
    }
    for y in 0..8 {
        let t = idct8(core::array::from_fn(|x| work[y * 8 + x]));
        for x in 0..8 { out[y * 8 + x] = (descale(t[x], CONST_BITS + PASS1_BITS + 3) + 128).clamp(0, 255) as u8; }
    }
}

// A Huffman table: the largest code of each length and where its symbols start.
#[derive(Clone)]
struct Table { max: [i32; 18], offset: [i32; 17], symbols: Vec<u8> }

impl Table {
    fn new(counts: &[u8], symbols: &[u8]) -> Self {
        let (mut max, mut offset) = ([-1i32; 18], [0i32; 17]);
        let (mut code, mut k) = (0i32, 0i32);
        for len in 1..=16 {
            let n = counts[len - 1] as i32;
            offset[len] = k - code;
            if n > 0 { code += n; k += n; max[len] = code - 1; }
            code <<= 1;
        }
        max[17] = i32::MAX;
        Self { max, offset, symbols: symbols.to_vec() }
    }
}

// The entropy-coded data: bits, most significant first, with 0xFF 0x00 a 0xFF byte; a marker or the data's end stops
// it, and zero bytes stand for what follows (`padded` of them), so a take past the data is seen.
struct Bits<'a> { data: &'a [u8], at: usize, bit: u32, held: u32, marker: bool, padded: u32 }

impl Bits<'_> {
    fn fill(&mut self) {
        while self.held <= 24 {
            let mut byte = None;
            if !self.marker && self.at < self.data.len() {
                let b = self.data[self.at];
                if b == 0xFF {
                    let next = self.data.get(self.at + 1).copied().unwrap_or(0xD9);
                    if next == 0x00 { self.at += 2; byte = Some(0xFF); } else { self.marker = true; }
                } else { self.at += 1; byte = Some(b as u32); }
            }
            let byte = byte.unwrap_or_else(|| { self.padded += 1; 0 });
            self.bit |= byte << (24 - self.held);
            self.held += 8;
        }
    }
    fn take(&mut self, n: u32) -> u32 {
        if n == 0 { return 0; }
        self.fill();
        let value = self.bit >> (32 - n);
        self.bit <<= n; self.held -= n;
        value
    }
    fn symbol(&mut self, table: &Table) -> Result<u8, Error> {
        let mut code = 0i32;
        for len in 1..=16 {
            code = code << 1 | self.take(1) as i32;
            if code <= table.max[len] { return table.symbols.get((code + table.offset[len]) as usize).copied().ok_or("a bad Huffman code"); }
        }
        Err("a Huffman code longer than 16 bits")
    }
    // A value of `n` bits (at most 16) as JPEG signs it.
    fn value(&mut self, n: u32) -> i32 {
        if n == 0 { return 0; }
        let v = self.take(n) as i32;
        if v < 1 << (n - 1) { v - (1 << n) + 1 } else { v }
    }
    // Whether bits past the data were taken: the padding the data's end or a marker left (they come last).
    fn overrun(&self) -> bool { self.padded * 8 > self.held }
    // At a restart: the bits left go, the RSTn marker is passed.
    fn restart(&mut self) {
        (self.bit, self.held, self.marker, self.padded) = (0, 0, false, 0);
        while self.at + 1 < self.data.len() && !(self.data[self.at] == 0xFF && (0xD0..=0xD7).contains(&self.data[self.at + 1])) { self.at += 1; }
        self.at = (self.at + 2).min(self.data.len());
    }
}

struct Component { id: u8, h: usize, v: usize, quant: usize, dc: usize, ac: usize, pred: i32 }

/// The picture's width and height, from its frame header.
pub fn size(data: &[u8]) -> Option<(usize, usize)> {
    let mut at = 2;
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 { return None; }
    while at + 4 <= data.len() {
        if data[at] != 0xFF { return None; }
        let marker = data[at + 1];
        let len = u16::from_be_bytes([data[at + 2], data[at + 3]]) as usize;
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) && at + 9 <= data.len() {
            return Some((u16::from_be_bytes([data[at + 7], data[at + 8]]) as usize, u16::from_be_bytes([data[at + 5], data[at + 6]]) as usize));
        }
        at += 2 + len;
    }
    None
}

// What the segments before a scan say: the tables, the frame's size and its components.
struct Headers { quant: [[i32; 64]; 4], dc: Vec<Option<Table>>, ac: Vec<Option<Table>>, components: Vec<Component>, width: usize, height: usize, interval: usize, progressive: bool }

impl Headers {
    fn new() -> Self { Self { quant: [[0; 64]; 4], dc: vec![None; 4], ac: vec![None; 4], components: Vec::new(), width: 0, height: 0, interval: 0, progressive: false } }

    // Reads a segment; the ones that say nothing of these are passed.
    fn read(&mut self, marker: u8, body: &[u8]) -> Result<(), Error> {
        match marker {
            0xDB => {
                let mut p = 0;
                while p < body.len() {
                    let (precision, id) = (body[p] >> 4, (body[p] & 3) as usize);
                    p += 1;
                    for (i, &z) in ZIGZAG.iter().enumerate() {
                        self.quant[id][z] = if precision == 0 { *body.get(p + i).ok_or("a short table")? as i32 } else { u16::from_be_bytes([*body.get(p + 2 * i).ok_or("a short table")?, *body.get(p + 2 * i + 1).ok_or("a short table")?]) as i32 };
                    }
                    p += if precision == 0 { 64 } else { 128 };
                }
            }
            0xC4 => {
                let mut p = 0;
                while p + 17 <= body.len() {
                    let (class, id) = (body[p] >> 4, (body[p] & 3) as usize);
                    let counts = &body[p + 1..p + 17];
                    let n: usize = counts.iter().map(|&c| c as usize).sum();
                    let symbols = body.get(p + 17..p + 17 + n).ok_or("a short Huffman table")?;
                    let table = Some(Table::new(counts, symbols));
                    if class == 0 { self.dc[id] = table; } else { self.ac[id] = table; }
                    p += 17 + n;
                }
            }
            0xC0..=0xC2 => {
                if !self.components.is_empty() { return Err("a JPEG of two frame headers"); }
                if body.len() < 6 || body[0] != 8 { return Err("a JPEG that is not 8 bits a sample"); }
                self.progressive = marker == 0xC2;
                self.height = u16::from_be_bytes([body[1], body[2]]) as usize;
                self.width = u16::from_be_bytes([body[3], body[4]]) as usize;
                let count = body[5] as usize;
                if count != 1 && count != 3 { return Err("a JPEG that is neither greyscale nor YCbCr"); }
                for i in 0..count {
                    let c = body.get(6 + i * 3..9 + i * 3).ok_or("a short frame header")?;
                    let (h, v) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if !(1..=4).contains(&h) || !(1..=4).contains(&v) { return Err("bad sampling factors"); }
                    self.components.push(Component { id: c[0], h, v, quant: (c[2] & 3) as usize, dc: 0, ac: 0, pred: 0 });
                }
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err("a JPEG that is neither baseline nor progressive"),
            0xDD => self.interval = u16::from_be_bytes([*body.first().ok_or("a short restart interval")?, *body.get(1).ok_or("a short restart interval")?]) as usize,
            _ => {}
        }
        Ok(())
    }

    // The components a scan's header names, in its order, each given its tables; the size is one to read.
    fn scan(&mut self, body: &[u8], limit: usize) -> Result<Vec<usize>, Error> {
        if self.components.is_empty() { return Err("a scan before the frame header"); }
        if self.width == 0 || self.height == 0 || self.width > limit || self.height > limit { return Err("too large a JPEG"); }
        let count = *body.first().ok_or("a short scan header")? as usize;
        if body.len() < 1 + count * 2 { return Err("a short scan header"); }
        (0..count).map(|i| {
            let (id, tables) = (body[1 + i * 2], body[2 + i * 2]);
            let at = self.components.iter().position(|c| c.id == id).ok_or("a scan of an unknown component")?;
            (self.components[at].dc, self.components[at].ac) = ((tables >> 4) as usize & 3, (tables & 15) as usize & 3);
            Ok(at)
        }).collect()
    }
}

// The segment at `at`: its marker, its body and where the next one is; fill bytes between markers are allowed.
fn segment(data: &[u8], mut at: usize) -> Result<(u8, &[u8], usize), Error> {
    while at < data.len() && data[at] == 0xFF && data.get(at + 1) == Some(&0xFF) { at += 1; }
    if at + 4 > data.len() || data[at] != 0xFF { return Err(CUT_SHORT); }
    let end = at + 2 + u16::from_be_bytes([data[at + 2], data[at + 3]]) as usize;
    if data[at + 1] == 0xD9 { return Err("a JPEG without a scan"); }
    Ok((data[at + 1], data.get(at + 4..end).ok_or("a JPEG segment cut short")?, end))
}

/// Decodes `data`, handing each row (its number, its pixels) to `row`. Refuses pictures wider or taller than `limit`, and
/// progressive ones with `PROGRESSIVE`, before any row.
pub fn decode(data: &[u8], limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 { return Err("not a JPEG"); }
    let (mut headers, mut at) = (Headers::new(), 2);
    loop {
        let (marker, body, next) = segment(data, at)?;
        at = next;
        if marker != 0xDA { headers.read(marker, body)?; if headers.progressive { return Err(PROGRESSIVE); } continue; }
        if headers.scan(body, limit)?.len() != headers.components.len() { return Err("a JPEG of several scans"); }
        let Headers { quant, mut dc, mut ac, mut components, width, height, interval, .. } = headers;
        // A frame without tables takes the standard ones: 0 for luma, 1 for chroma (Annex K.3).
        for (n, (d, a)) in [(DC_LUMA, AC_LUMA), (DC_CHROMA, AC_CHROMA)].into_iter().enumerate() {
            dc[n].get_or_insert_with(|| Table::new(&d.0, d.1));
            ac[n].get_or_insert_with(|| Table::new(&a.0, a.1));
        }
        return scan(&data[at..], &mut components, &quant, &dc, &ac, (width, height), interval, row).map(|()| (width, height));
    }
}

/// An eighth of a progressive JPEG on each side (rounded up), a pixel the mean of each block of 8 by 8: its first scans
/// give those, and nothing after them is read, so that a cover shows without holding every coefficient (268-APP-0265).
/// Rows are handed on as `decode` does. Returns the size handed on.
pub fn preview(data: &[u8], limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 { return Err("not a JPEG"); }
    let (mut headers, mut at) = (Headers::new(), 2);
    let mut planes: Vec<Vec<u8>> = Vec::new();
    loop {
        let (marker, body, next) = segment(data, at)?;
        at = next;
        if marker != 0xDA { headers.read(marker, body)?; continue; }
        if !headers.components.is_empty() && !headers.progressive { return Err("a JPEG that is not progressive"); }
        let named = headers.scan(body, limit)?;
        planes.resize(headers.components.len(), Vec::new());
        // The means come first: a scan of coefficient 0 alone, its first bits. Any other scan is passed.
        let Some(&[first, last, bits]) = body.get(1 + 2 * named.len()..).and_then(|rest| rest.first_chunk::<3>()) else { return Err("a short scan header") };
        if (first, last, bits >> 4) == (0, 0, 0) && bits & 15 <= 13 { means(&data[at..], &mut headers, &named, bits & 15, &mut planes)?; }
        if planes.iter().all(|plane| !plane.is_empty()) { break; }
        // The scan's data ends at the next marker that is no restart and no 0xFF byte's.
        while at + 1 < data.len() && !(data[at] == 0xFF && !matches!(data[at + 1], 0x00 | 0xD0..=0xD7 | 0xFF)) { at += 1; }
    }
    let (hmax, vmax) = headers.largest();
    let (width, height) = (headers.width.div_ceil(8), headers.height.div_ceil(8));
    let mut pixels = vec![0u32; width];
    for y in 0..height {
        for (x, p) in pixels.iter_mut().enumerate() {
            let sample = |i: usize| { let c = &headers.components[i]; planes[i][y * c.v / vmax * headers.across(c.h) + x * c.h / hmax] };
            *p = if planes.len() == 1 { sample(0) as u32 * 0x010101 } else { colour(sample(0), sample(1), sample(2)) };
        }
        row(y, &pixels);
    }
    Ok((width, height))
}

impl Headers {
    fn largest(&self) -> (usize, usize) { (self.components.iter().map(|c| c.h).max().unwrap_or(1), self.components.iter().map(|c| c.v).max().unwrap_or(1)) }
    // Blocks in a row of a component whose horizontal factor is `h`, whole MCUs of them.
    fn across(&self, h: usize) -> usize { self.width.div_ceil(self.largest().0 * 8) * h }
}

// The first scan of the coefficients 0 of the components `named`, as 8-bit means, one a block; `low`: the bits left out.
fn means(data: &[u8], headers: &mut Headers, named: &[usize], low: u8, planes: &mut [Vec<u8>]) -> Result<(), Error> {
    let (hmax, vmax) = headers.largest();
    let (width, height, interval) = (headers.width, headers.height, headers.interval);
    // One component alone is coded in the blocks its own samples take, not in MCUs of the factors.
    let alone = named.len() == 1;
    let (mcus_x, mcus_y) = if alone {
        let c = &headers.components[named[0]];
        ((width * c.h).div_ceil(hmax * 8), (height * c.v).div_ceil(vmax * 8))
    } else { (width.div_ceil(hmax * 8), height.div_ceil(vmax * 8)) };
    for &i in named { let c = &headers.components[i]; planes[i] = vec![128; headers.across(c.h) * height.div_ceil(vmax * 8) * c.v]; }
    let mut bits = Bits { data, at: 0, bit: 0, held: 0, marker: false, padded: 0 };
    for mcu in 0..mcus_x * mcus_y {
        if mcu % if interval > 0 { interval } else { usize::MAX } == 0 {
            if bits.overrun() { return Err(CUT_SHORT); }
            if mcu > 0 { bits.restart(); }
            for c in headers.components.iter_mut() { c.pred = 0; }
        }
        let (mx, my) = (mcu % mcus_x, mcu / mcus_x);
        for &i in named {
            let across = headers.across(headers.components[i].h);
            let c = &mut headers.components[i];
            let (h, v) = if alone { (1, 1) } else { (c.h, c.v) };
            let table = headers.dc[c.dc].as_ref().ok_or("a missing DC table")?;
            for by in 0..v { for bx in 0..h {
                let s = bits.symbol(table)? as u32;
                if s > 11 { return Err("a DC difference of more than 11 bits"); }
                c.pred = c.pred.saturating_add(bits.value(s));
                // The bits left out are taken at the middle of what they may be.
                let twice = ((c.pred as i64) << (low + 1)) + (1 << low) - 1;
                let mean = ((twice * headers.quant[c.quant][0] as i64 + 8) >> 4) + 128;
                planes[i][(my * v + by) * across + mx * h + bx] = mean.clamp(0, 255) as u8;
            } }
        }
    }
    if bits.overrun() { Err(CUT_SHORT) } else { Ok(()) }
}

// YCbCr as JFIF has it, in 16 bits of fraction.
#[inline(always)]
fn colour(y: u8, cb: u8, cr: u8) -> u32 {
    let (l, cb, cr) = ((y as i32) << 16, cb as i32 - 128, cr as i32 - 128);
    let r = (l + 91_881 * cr + 32_768) >> 16;
    let g = (l - 22_554 * cb - 46_802 * cr + 32_768) >> 16;
    let b = (l + 116_130 * cb + 32_768) >> 16;
    (r.clamp(0, 255) as u32) << 16 | (g.clamp(0, 255) as u32) << 8 | b.clamp(0, 255) as u32
}

// The scan: rows of blocks decoded, turned to pixels and handed on.
#[allow(clippy::too_many_arguments)]
fn scan(data: &[u8], components: &mut [Component], quant: &[[i32; 64]; 4], dc: &[Option<Table>], ac: &[Option<Table>], (width, height): (usize, usize), interval: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(), Error> {
    let (hmax, vmax) = (components.iter().map(|c| c.h).max().unwrap_or(1), components.iter().map(|c| c.v).max().unwrap_or(1));
    let single = components.len() == 1;
    // One component alone is coded in blocks of its own, not in MCUs of the factors.
    let (mcu_w, mcu_h) = if single { (8, 8) } else { (hmax * 8, vmax * 8) };
    let (mcus_x, mcus_y) = (width.div_ceil(mcu_w), height.div_ceil(mcu_h));
    let blocks = |c: &Component| if single { (1, 1) } else { (c.h, c.v) };
    let mut planes: Vec<Vec<u8>> = components.iter().map(|c| { let (h, v) = blocks(c); vec![0u8; mcus_x * h * 8 * v * 8] }).collect();
    // Each component's sample for a pixel's column, and its plane's width: computed once, not a division a pixel.
    let columns: Vec<Vec<usize>> = components.iter().map(|c| { let h = blocks(c).0; (0..width).map(|x| if single { x } else { x * h / hmax }).collect() }).collect();
    let widths: Vec<usize> = components.iter().map(|c| mcus_x * blocks(c).0 * 8).collect();
    let mut bits = Bits { data, at: 0, bit: 0, held: 0, marker: false, padded: 0 };
    let mut samples = [0u8; 64];
    let mut pixels = vec![0u32; width];
    let mut done = 0usize;
    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            if interval > 0 && done > 0 && done % interval == 0 {
                if bits.overrun() { return Err(CUT_SHORT); }
                bits.restart();
                for c in components.iter_mut() { c.pred = 0; }
            }
            done += 1;
            for (ci, c) in components.iter_mut().enumerate() {
                let (h, v) = blocks(c);
                let (dct, act) = (dc[c.dc].as_ref().ok_or("a missing DC table")?, ac[c.ac].as_ref().ok_or("a missing AC table")?);
                let q = &quant[c.quant];
                let plane_w = widths[ci];
                for by in 0..v {
                    for bx in 0..h {
                        let mut coefficients = [0i32; 64];
                        // Baseline 8-bit sizes: 11 bits a DC difference, 10 an AC value; values as libjpeg keeps them, 16 bits.
                        let s = bits.symbol(dct)? as u32;
                        if s > 11 { return Err("a DC difference of more than 11 bits"); }
                        c.pred = c.pred.saturating_add(bits.value(s));
                        coefficients[0] = c.pred.saturating_mul(q[0]).clamp(-32768, 32767);
                        let (mut k, mut flat) = (1, true);
                        while k < 64 {
                            let rs = bits.symbol(act)?;
                            let (run, size) = ((rs >> 4) as usize, (rs & 15) as u32);
                            if size == 0 { if run == 15 { k += 16; continue; } break; }
                            if size > 10 { return Err("an AC value of more than 10 bits"); }
                            k += run;
                            if k > 63 { return Err("a block of too many coefficients"); }
                            coefficients[ZIGZAG[k]] = (bits.value(size) * q[ZIGZAG[k]]).clamp(-32768, 32767);
                            flat = false;
                            k += 1;
                        }
                        idct(&coefficients, flat, &mut samples);
                        let (x0, y0) = ((mx * h + bx) * 8, by * 8);
                        for y in 0..8 { planes[ci][(y0 + y) * plane_w + x0..(y0 + y) * plane_w + x0 + 8].copy_from_slice(&samples[y * 8..y * 8 + 8]); }
                    }
                }
            }
        }
        // A row of blocks that took bits past the data: the picture was cut short, and is not shown half made.
        if bits.overrun() { return Err(CUT_SHORT); }
        // The row of blocks as pixels: each component sampled at its own resolution.
        for y in 0..mcu_h {
            let py = my * mcu_h + y;
            if py >= height { break; }
            let line = |ci: usize| { let v = blocks(&components[ci]).1; &planes[ci][(if single { y } else { y * v / vmax }) * widths[ci]..] };
            if single {
                let (l, cols) = (line(0), &columns[0]);
                for (x, p) in pixels.iter_mut().enumerate() { let g = l[cols[x]] as u32; *p = g << 16 | g << 8 | g; }
            } else {
                let (ly, lb, lr) = (line(0), line(1), line(2));
                for (x, p) in pixels.iter_mut().enumerate() { *p = colour(ly[columns[0][x]], lb[columns[1][x]], lr[columns[2][x]]); }
            }
            row(py, &pixels);
        }
    }
    Ok(())
}
