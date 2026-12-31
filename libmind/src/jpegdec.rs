//! JPEG pictures (000-APP-0050's backgrounds, a camera's Motion JPEG frames, 158-DRV-0084) decoded a row of blocks at a
//! time: 8-bit greyscale or YCbCr, any sampling factors, Huffman coding with restart markers. Rows go to a sink as
//! `0x00RRGGBB` pixels as each row of blocks is done, so a large photo is never held whole. `decode` reads baseline ones,
//! `progressive` progressive ones (266-APP-0277), `preview` an eighth of their size (268-APP-0265) and `inks` those of four
//! inks too, as PDF files have them (266-APP-0330); 12-bit pictures are refused. A baseline picture without Huffman tables takes the standard ones (JPEG Annex K.3), as a UVC camera's frames
//! may (USB Video Class, Motion-JPEG payload). The input may be a device's: every length and value is bounded, and a
//! picture whose coded data runs out is refused (`CUT_SHORT`), never padded out. No system calls: host-tested and fuzzed in tests/image_host.rs. The inverse DCT is
//! rewritten after the Independent JPEG Group's libjpeg 6b (`jidctint.c`): this software is based in part on the work of
//! the Independent JPEG Group (THIRD_PARTY.md, LICENSES/IJG.txt).
use crate::jpeg::{AC_CHROMA, AC_LUMA, DC_CHROMA, DC_LUMA, ZIGZAG};
use alloc::vec;
use alloc::vec::Vec;

pub type Error = &'static str;

/// A picture whose coded data ran out before its last block: a frame cut short.
pub const CUT_SHORT: Error = "a JPEG cut short";
/// A progressive picture, which `progressive` reads.
pub const PROGRESSIVE: Error = "a progressive JPEG";
const NO_SCAN: Error = "a JPEG without a scan";
/// The most scans of a progressive picture; encoders write about ten.
const SCANS: usize = 100;
/// A coefficient no scan has given yet, in `Component::missing`.
const NOT_GIVEN: u8 = 255;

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

// 8 × 8 coefficients (natural order, dequantized) into samples, 0..=255. `below`: the columns, a bit each, that may have a
// coefficient under the first row. What has none but the first is the same all along: most of a picture is such.
fn idct(block: &[i32; 64], below: u8, out: &mut [u8; 64]) {
    if below == 0 && block[1..8].iter().all(|&c| c == 0) {
        out.fill((((block[0] as i64 + 4) >> 3) + 128).clamp(0, 255) as u8);
        return;
    }
    let mut work = [0i64; 64];
    for x in 0..8 {
        if below >> x & 1 == 0 {
            if block[x] != 0 { for y in 0..8 { work[y * 8 + x] = (block[x] as i64) << PASS1_BITS; } }
            continue;
        }
        let t = idct8(core::array::from_fn(|y| block[y * 8 + x] as i64));
        for y in 0..8 { work[y * 8 + x] = descale(t[y], CONST_BITS - PASS1_BITS); }
    }
    for (line, out) in work.chunks_exact(8).zip(out.chunks_exact_mut(8)) {
        if line[1..].iter().all(|&c| c == 0) { out.fill((descale(line[0], PASS1_BITS + 3) + 128).clamp(0, 255) as u8); continue; }
        let t = idct8(core::array::from_fn(|x| line[x]));
        for (out, t) in out.iter_mut().zip(t) { *out = (descale(t, CONST_BITS + PASS1_BITS + 3) + 128).clamp(0, 255) as u8; }
    }
}

/// The bits of a code looked up at once; few codes are longer.
const LOOK: u32 = 9;

// A Huffman table: the largest code of each length and where its symbols start; for the next `LOOK` bits the length and the
// symbol of the code they begin with, 0 where it is longer or bad.
#[derive(Clone)]
struct Table { max: [i32; 18], offset: [i32; 17], symbols: Vec<u8>, fast: [u16; 1 << LOOK] }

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
        let mut table = Self { max, offset, symbols: symbols.to_vec(), fast: [0; 1 << LOOK] };
        for bits in 0..1 << LOOK {
            if let Some(Some((len, symbol))) = (1..=LOOK).find_map(|len| table.code((bits >> (LOOK - len)) as i32, len)) { table.fast[bits] = (len << 8) as u16 | symbol as u16; }
        }
        table
    }
    // The code of `len` bits, if it is one of that length; and in it its symbol, if it has one.
    fn code(&self, code: i32, len: u32) -> Option<Option<(u32, u8)>> {
        (code <= self.max[len as usize]).then(|| self.symbols.get((code + self.offset[len as usize]) as usize).map(|&symbol| (len, symbol)))
    }
}

// The entropy-coded data: bits, most significant first, with 0xFF 0x00 a 0xFF byte; a marker or the data's end stops
// it, and zero bytes stand for what follows (`padded` of them), so a take past the data is seen.
struct Bits<'a> { data: &'a [u8], at: usize, bit: u64, held: u32, marker: bool, padded: u32 }

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self { Self { data, at: 0, bit: 0, held: 0, marker: false, padded: 0 } }
    // At least 33 bits are held after it: a code and the value after it.
    #[inline]
    fn fill(&mut self) {
        if self.held > 32 { return; }
        if let Some(&four) = self.data.get(self.at..).and_then(|rest| rest.first_chunk::<4>()).filter(|_| !self.marker) {
            let four = u32::from_be_bytes(four);
            // None of them is 0xFF.
            if (!four).wrapping_sub(0x0101_0101) & four & 0x8080_8080 == 0 {
                self.bit |= (four as u64) << (32 - self.held);
                (self.held, self.at) = (self.held + 32, self.at + 4);
                return;
            }
        }
        self.fill_slowly();
    }
    fn fill_slowly(&mut self) {
        while self.held <= 56 {
            let mut byte = None;
            if !self.marker && self.at < self.data.len() {
                let b = self.data[self.at];
                if b == 0xFF {
                    let next = self.data.get(self.at + 1).copied().unwrap_or(0xD9);
                    if next == 0x00 { self.at += 2; byte = Some(0xFF); } else { self.marker = true; }
                } else { self.at += 1; byte = Some(b as u64); }
            }
            let byte = byte.unwrap_or_else(|| { self.padded += 1; 0 });
            self.bit |= byte << (56 - self.held);
            self.held += 8;
        }
    }
    fn take(&mut self, n: u32) -> u32 {
        if n == 0 { return 0; }
        self.fill();
        self.held_bits(n)
    }
    // Takes bits that are held, one at least.
    #[inline]
    fn held_bits(&mut self, n: u32) -> u32 {
        let value = self.bit >> (64 - n);
        self.bit <<= n; self.held -= n;
        value as u32
    }
    #[inline]
    fn symbol(&mut self, table: &Table) -> Result<u8, Error> {
        self.fill();
        let found = table.fast[(self.bit >> (64 - LOOK)) as usize];
        if found != 0 { self.held_bits(found as u32 >> 8); return Ok(found as u8); }
        self.long_symbol(table)
    }
    fn long_symbol(&mut self, table: &Table) -> Result<u8, Error> {
        for len in 1..=16 {
            if let Some(found) = table.code((self.bit >> (64 - len)) as i32, len) { self.held_bits(len); return found.map(|(_, symbol)| symbol).ok_or("a bad Huffman code"); }
        }
        Err("a Huffman code longer than 16 bits")
    }
    // A value of `n` bits (at most 16) as JPEG signs it, right after its symbol: its bits are held.
    #[inline]
    fn value(&mut self, n: u32) -> i32 {
        if n == 0 { return 0; }
        let v = self.held_bits(n) as i32;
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

// `steps`: the quantization table a progressive picture's component had at its first scan; `missing`: the low bits its scans
// have not given yet of each coefficient, in zigzag order.
struct Component { id: u8, h: usize, v: usize, quant: usize, dc: usize, ac: usize, steps: Option<[i32; 64]>, missing: [u8; 64] }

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
struct Headers { quant: [[i32; 64]; 4], dc: Vec<Option<Table>>, ac: Vec<Option<Table>>, components: Vec<Component>, width: usize, height: usize, interval: usize, progressive: bool, /** Whether four inks are read too, and colours that are not YCbCr. */ inks: bool, /** What is said of the colours beside the picture. */ turned: Option<bool>, /** What Adobe's segment says of them: 0 for not turned. */ adobe: Option<u8> }

impl Headers {
    fn new() -> Self { Self { quant: [[0; 64]; 4], dc: vec![None; 4], ac: vec![None; 4], components: Vec::new(), width: 0, height: 0, interval: 0, progressive: false, inks: false, turned: None, adobe: None } }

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
                if count != 1 && count != 3 && !(count == 4 && self.inks) { return Err("a JPEG that is neither greyscale nor YCbCr"); }
                for i in 0..count {
                    let c = body.get(6 + i * 3..9 + i * 3).ok_or("a short frame header")?;
                    let (h, v) = ((c[1] >> 4) as usize, (c[1] & 15) as usize);
                    if !(1..=4).contains(&h) || !(1..=4).contains(&v) { return Err("bad sampling factors"); }
                    // One component alone is coded in blocks of its own, not in MCUs of the factors.
                    let (h, v) = if count == 1 { (1, 1) } else { (h, v) };
                    self.components.push(Component { id: c[0], h, v, quant: (c[2] & 3) as usize, dc: 0, ac: 0, steps: None, missing: [NOT_GIVEN; 64] });
                }
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err("a JPEG that is neither baseline nor progressive"),
            0xEE if self.inks && body.starts_with(b"Adobe") => self.adobe = body.get(11).copied(),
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

    // Whether its colours are YCbCr: three are unless something says they are not, four are not unless something says so.
    fn turned(&self) -> bool {
        if !self.inks { return true; }
        let (count, names) = (self.components.len(), self.components.iter().map(|c| c.id));
        self.adobe.map(|kind| kind != 0).or(self.turned).unwrap_or(count == 3 && !names.eq(*b"RGB"))
    }
    fn largest(&self) -> (usize, usize) { (self.components.iter().map(|c| c.h).max().unwrap_or(1), self.components.iter().map(|c| c.v).max().unwrap_or(1)) }
    // The MCUs of all components across and down.
    fn mcus(&self) -> (usize, usize) { let (h, v) = self.largest(); (self.width.div_ceil(h * 8), self.height.div_ceil(v * 8)) }
}

// The segment at `at`: its marker, its body and where the next one is; fill bytes between markers are allowed.
fn segment(data: &[u8], mut at: usize) -> Result<(u8, &[u8], usize), Error> {
    while at < data.len() && data[at] == 0xFF && data.get(at + 1) == Some(&0xFF) { at += 1; }
    if data.get(at..at + 2) == Some(&[0xFF, 0xD9]) { return Err(NO_SCAN); }
    if at + 4 > data.len() || data[at] != 0xFF { return Err(CUT_SHORT); }
    let end = at + 2 + u16::from_be_bytes([data[at + 2], data[at + 3]]) as usize;
    Ok((data[at + 1], data.get(at + 4..end).ok_or("a JPEG segment cut short")?, end))
}

/// Decodes `data`, handing each row (its number, its pixels) to `row`. Refuses pictures wider or taller than `limit`, and
/// progressive ones with `PROGRESSIVE`, before any row.
pub fn decode(data: &[u8], limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> { whole(data, Headers::new(), limit, row) }

/// Decodes a picture of any of these kinds as PDF files have them, and tells how many colours it has: rows are pixels as
/// `decode` gives them, or of four inks the bytes of each (cyan first), as they are written. `turned`: whether the colours
/// are YCbCr when the picture does not say so itself.
pub fn inks(data: &[u8], limit: usize, turned: Option<bool>, row: &mut dyn FnMut(usize, usize, &[u32])) -> Result<(usize, usize), Error> {
    let headers = || Headers { inks: true, turned, ..Headers::new() };
    // The frame's header tells how many colours there are before any row.
    let mut count = 0;
    let mut at = 2;
    while let Ok((marker, body, next)) = segment(data, at) { at = next; if matches!(marker, 0xC0..=0xC2) { count = body.get(5).copied().unwrap_or(0) as usize; break; } if marker == 0xDA { break; } }
    match whole(data, headers(), limit, &mut |y, pixels| row(count, y, pixels)) {
        Err(PROGRESSIVE) => side_by_side(data, headers(), limit, 8, &mut |y, pixels| row(count, y, pixels)),
        done => done,
    }
}

// A baseline picture, with what is known of it before.
fn whole(data: &[u8], mut headers: Headers, limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 { return Err("not a JPEG"); }
    let mut at = 2;
    loop {
        let (marker, body, next) = segment(data, at)?;
        at = next;
        if marker != 0xDA { headers.read(marker, body)?; if headers.progressive { return Err(PROGRESSIVE); } continue; }
        if headers.scan(body, limit)?.len() != headers.components.len() { return Err("a JPEG of several scans"); }
        // A frame without tables takes the standard ones: 0 for luma, 1 for chroma (Annex K.3).
        for (n, (d, a)) in [(DC_LUMA, AC_LUMA), (DC_CHROMA, AC_CHROMA)].into_iter().enumerate() {
            headers.dc[n].get_or_insert_with(|| Table::new(&d.0, d.1));
            headers.ac[n].get_or_insert_with(|| Table::new(&a.0, a.1));
        }
        return baseline(&data[at..], &headers, row).map(|()| (headers.width, headers.height));
    }
}

/// Decodes a progressive JPEG as `decode` does a baseline one. Its scans are read side by side, a row of blocks of each at
/// a time, so that the coefficients of one row are all that is held (266-APP-0277).
pub fn progressive(data: &[u8], limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> { side_by_side(data, Headers::new(), limit, 8, row) }

/// An eighth of a progressive JPEG on each side (rounded up), a pixel the mean of each block of 8 by 8: its first scans
/// give those, and nothing after them is read (268-APP-0265). Rows are handed on as `decode` does. Returns the size
/// handed on.
pub fn preview(data: &[u8], limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> { side_by_side(data, Headers::new(), limit, 1, row) }

// A progressive picture with `side` pixels of a block's side: 8, or 1 for the means alone.
fn side_by_side(data: &[u8], headers: Headers, limit: usize, side: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> {
    let (headers, mut scans) = scans(data, headers, limit, side == 1)?;
    let ((across, down), mut rows) = (headers.mcus(), Rows::new(&headers, side));
    let mut blocks: Vec<Vec<[i32; 64]>> = headers.components.iter().map(|c| vec![[0; 64]; across * c.h * c.v]).collect();
    let mut samples = [0u8; 64];
    for my in 0..down {
        for blocks in &mut blocks { blocks.fill([0; 64]); }
        for scan in &mut scans { scan.row(&headers, my, &mut blocks)?; }
        for (ci, (c, blocks)) in headers.components.iter().zip(&mut blocks).enumerate() {
            let steps = c.steps.as_ref().unwrap_or(&headers.quant[c.quant]);
            for (n, block) in blocks.iter_mut().enumerate() {
                if side == 1 {
                    // The bits left out are taken at the middle of what they may be.
                    let twice = block[0] as i64 * 2 + (1 << c.missing[0]) - 1;
                    samples[0] = (((twice * steps[0] as i64 + 8) >> 4) + 128).clamp(0, 255) as u8;
                } else {
                    let below = block[8..].iter().enumerate().fold(0, |below, (at, &c)| below | ((c != 0) as u8) << (at & 7));
                    for (c, &step) in block.iter_mut().zip(steps) { *c = (*c as i64 * step as i64).clamp(-32768, 32767) as i32; }
                    idct(block, below, &mut samples);
                }
                rows.put(ci, n % (across * c.h), n / (across * c.h), &samples);
            }
        }
        rows.hand(my, row);
    }
    Ok((rows.width, rows.height))
}

// A scan of a progressive picture (T.81 annex G), read a row at a time: it changes only the blocks the scans before it have
// read in the same row. `tables`: one for each component of a first scan of the means, one for a scan of other
// coefficients, none for a further bit of the means. `ended`: how many more blocks have nothing new in them.
struct Scan<'a> { bits: Bits<'a>, named: Vec<usize>, tables: Vec<Table>, first: usize, last: usize, low: u32, again: bool, interval: usize, done: usize, ended: u32, pred: Vec<i32> }

// The scans of a progressive picture, or only those that give the means for the first time, and its headers.
fn scans(data: &[u8], mut headers: Headers, limit: usize, means: bool) -> Result<(Headers, Vec<Scan<'_>>), Error> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 { return Err("not a JPEG"); }
    let (mut at, mut scans) = (2, Vec::new());
    let all = |headers: &Headers, most: u8, coefficients: usize| headers.components.iter().all(|c| c.missing[..coefficients].iter().all(|&bits| bits <= most));
    loop {
        let (marker, body, next) = match segment(data, at) {
            // The picture's end, or a file that lacks nothing but the mark of it.
            Err(NO_SCAN) if !scans.is_empty() && all(&headers, 13, 1) => break,
            Err(CUT_SHORT) if !scans.is_empty() && all(&headers, 0, 64) => break,
            segment => segment?,
        };
        at = next;
        if marker != 0xDA { headers.read(marker, body)?; continue; }
        if !headers.components.is_empty() && !headers.progressive { return Err("a JPEG that is not progressive"); }
        let named = headers.scan(body, limit)?;
        let Some(&[first, last, bits]) = body.get(1 + 2 * named.len()..).and_then(|rest| rest.first_chunk::<3>()) else { return Err("a short scan header") };
        let (first, last, high, low) = (first as usize, last as usize, bits >> 4, bits & 15);
        // The means come alone, and may be of several components; the other coefficients are of one.
        if named.is_empty() || first > last || last > 63 || low > 13 || (if first == 0 { last > 0 } else { named.len() > 1 }) { return Err("a bad scan header"); }
        if scans.len() == SCANS { return Err("a JPEG of too many scans"); }
        // A coefficient comes without its low bits first, and then a bit at a time.
        for &i in &named {
            let quant = headers.quant[headers.components[i].quant];
            headers.components[i].steps.get_or_insert(quant);
            for missing in &mut headers.components[i].missing[first..=last] {
                if *missing != (if high == 0 { NOT_GIVEN } else { high }) || (high > 0 && low + 1 != high) { return Err("a JPEG of scans out of order"); }
                *missing = low;
            }
        }
        let table = |&i: &usize| { let c = &headers.components[i]; if first == 0 { headers.dc[c.dc].clone().ok_or("a missing DC table") } else { headers.ac[c.ac].clone().ok_or("a missing AC table") } };
        let tables = if first == 0 && high > 0 { Vec::new() } else { named.iter().map(table).collect::<Result<_, _>>()? };
        if !means || (first == 0 && high == 0) {
            scans.push(Scan { bits: Bits::new(&data[at..]), pred: vec![0; named.len()], named, tables, first, last, low: low as u32, again: high > 0, interval: headers.interval, done: 0, ended: 0 });
        }
        if means && all(&headers, 13, 1) { break; }
        // The scan's data ends at the next marker that is no restart and no 0xFF byte's.
        while at + 1 < data.len() && !(data[at] == 0xFF && !matches!(data[at + 1], 0x00 | 0xD0..=0xD7 | 0xFF)) { at += 1; }
    }
    Ok((headers, scans))
}

impl Scan<'_> {
    // The scan's part of the row `my` of MCUs, into the blocks of each component there.
    fn row(&mut self, headers: &Headers, my: usize, blocks: &mut [Vec<[i32; 64]>]) -> Result<(), Error> {
        let ((hmax, vmax), (across, _)) = (headers.largest(), headers.mcus());
        if let [i] = self.named[..] {
            // One component alone is coded in the blocks its own samples take, not in MCUs of the factors.
            let c = &headers.components[i];
            let (wide, high) = ((headers.width * c.h).div_ceil(hmax * 8), (headers.height * c.v).div_ceil(vmax * 8));
            for y in 0..c.v.min(high.saturating_sub(my * c.v)) {
                for block in &mut blocks[i][y * across * c.h..][..wide] { self.next()?; self.block(0, block)?; }
            }
        } else {
            for mx in 0..across {
                self.next()?;
                for n in 0..self.named.len() {
                    let i = self.named[n];
                    let c = &headers.components[i];
                    for by in 0..c.v { for bx in 0..c.h { self.block(n, &mut blocks[i][(by * across + mx) * c.h + bx])?; } }
                }
            }
        }
        if self.bits.overrun() { Err(CUT_SHORT) } else { Ok(()) }
    }

    // Before an MCU: a restart, where one is due.
    fn next(&mut self) -> Result<(), Error> {
        if self.interval > 0 && self.done > 0 && self.done % self.interval == 0 {
            if self.bits.overrun() { return Err(CUT_SHORT); }
            self.bits.restart();
            self.pred.fill(0);
            self.ended = 0;
        }
        self.done += 1;
        Ok(())
    }

    // The block of the scan's component `n`.
    fn block(&mut self, n: usize, block: &mut [i32; 64]) -> Result<(), Error> {
        let bit = 1i32 << self.low;
        if self.first == 0 {
            if self.again { block[0] |= bit * self.bits.take(1) as i32; return Ok(()); }
            let s = self.bits.symbol(&self.tables[n])? as u32;
            if s > 11 { return Err("a DC difference of more than 11 bits"); }
            self.pred[n] = self.pred[n].saturating_add(self.bits.value(s));
            block[0] = self.pred[n] << self.low;
            return Ok(());
        }
        let mut k = self.first;
        while self.ended == 0 && k <= self.last {
            let rs = self.bits.symbol(&self.tables[0])?;
            let (run, size) = ((rs >> 4) as usize, (rs & 15) as u32);
            // This block and so many after it have no further new coefficient.
            if size == 0 && run < 15 { self.ended = (1 << run) + self.bits.take(run as u32); break; }
            if !self.again {
                if size > 10 { return Err("an AC value of more than 10 bits"); }
                k += run;
                if size > 0 {
                    if k > self.last { return Err("a block of too many coefficients"); }
                    block[ZIGZAG[k]] = self.bits.value(size) << self.low;
                }
                k += 1;
                continue;
            }
            // A bit more of those known is among the coefficients passed; the run counts only those still zero.
            if size > 1 { return Err("a new coefficient of more than a bit"); }
            let new = if size == 0 { 0 } else if self.bits.take(1) == 1 { bit } else { -bit };
            k = self.refine(k, run, block);
            if k <= self.last { block[ZIGZAG[k]] = new; } else if size > 0 { return Err("a block of too many coefficients"); }
            k += 1;
        }
        if self.ended > 0 {
            self.ended -= 1;
            if self.again { self.refine(k, usize::MAX, block); }
        }
        Ok(())
    }

    // Reads a bit for each coefficient from `k` on that is not zero, until `run` zeros were passed; where the next zero is,
    // or past the scan's last.
    fn refine(&mut self, mut k: usize, mut run: usize, block: &mut [i32; 64]) -> usize {
        while k <= self.last {
            let c = &mut block[ZIGZAG[k]];
            if *c != 0 { *c += (self.bits.take(1) as i32 * c.signum()) << self.low; } else if run == 0 { break; } else { run -= 1; }
            k += 1;
        }
        k
    }
}

// YCbCr as JFIF has it, in 16 bits of fraction: what the two chroma samples add to the luma of each channel, rounding with it.
#[inline(always)]
fn tint(cb: u8, cr: u8) -> [i32; 3] {
    let (cb, cr) = (cb as i32 - 128, cr as i32 - 128);
    [91_881 * cr + 32_768, 32_768 - 22_554 * cb - 46_802 * cr, 116_130 * cb + 32_768]
}

#[inline(always)]
fn lit(y: u8, tint: [i32; 3]) -> u32 {
    let [r, g, b] = tint.map(|tint| (((y as i32) << 16) + tint) >> 16);
    if (r | g | b) as u32 <= 255 { return (r << 16 | g << 8 | b) as u32; }
    (r.clamp(0, 255) as u32) << 16 | (g.clamp(0, 255) as u32) << 8 | b.clamp(0, 255) as u32
}

// A row of pixels whose chroma samples are for `N` of them each.
fn tinted<const N: usize>(pixels: &mut [u32], luma: &[u8], cb: &[u8], cr: &[u8]) {
    for ((pixels, luma), (&cb, &cr)) in pixels.chunks_mut(N).zip(luma.chunks(N)).zip(cb.iter().zip(cr)) {
        let tint = tint(cb, cr);
        for (p, &y) in pixels.iter_mut().zip(luma) { *p = lit(y, tint); }
    }
}

/// A row of pixels from a luma sample each and chroma ones for two of them, Cb and Cr in turn (NV12 and NV16, as a video
/// engine writes them): the very pixels `decode` makes of the same samples. As many as all three have.
pub fn semi_planar_row(luma: &[u8], chroma: &[u8], pixels: &mut [u32]) {
    let n = pixels.len().min(luma.len()).min(chroma.len() / 2 * 2);
    #[cfg(target_arch = "aarch64")]
    let done = if n >= 16 { let whole = n / 16 * 16; unsafe { sixteens(luma.as_ptr(), chroma.as_ptr(), pixels.as_mut_ptr(), whole); } whole } else { 0 };
    #[cfg(not(target_arch = "aarch64"))]
    let done = 0;
    for ((pixels, luma), c) in pixels[done..n].chunks_mut(2).zip(luma[done..n].chunks(2)).zip(chroma[done..].chunks_exact(2)) {
        let tint = tint(c[0], c[1]);
        for (p, &y) in pixels.iter_mut().zip(luma) { *p = lit(y, tint); }
    }
}

// `n` pixels, a multiple of 16, at least 16. What `tint` adds is whole for a pair: 91 881 is 65 536 + 26 345, and so on,
// so that 16-bit factors and a rounding shift give the same sums.
#[cfg(target_arch = "aarch64")]
unsafe fn sixteens(luma: *const u8, chroma: *const u8, pixels: *mut u32, n: usize) {
    const FACTORS: [i16; 4] = [26_345, -22_554, 18_734, -14_942];
    macro_rules! rows { ($($clobbers:tt)*) => { core::arch::asm!(
        ".arch_extension simd",
        "ldr d15, [{factors}]", "movi v30.16b, #128",
        "2:",
        "ld2 {{v0.8b, v1.8b}}, [{chroma}], #16", "ldr q2, [{luma}], #16",
        "usubl v0.8h, v0.8b, v30.8b", "usubl v1.8h, v1.8b, v30.8b",
        "smull v3.4s, v1.4h, v15.h[0]", "smull2 v4.4s, v1.8h, v15.h[0]",
        "smull v5.4s, v0.4h, v15.h[1]", "smull2 v6.4s, v0.8h, v15.h[1]", "smlal v5.4s, v1.4h, v15.h[2]", "smlal2 v6.4s, v1.8h, v15.h[2]",
        "smull v7.4s, v0.4h, v15.h[3]", "smull2 v16.4s, v0.8h, v15.h[3]",
        "rshrn v3.4h, v3.4s, #16", "rshrn2 v3.8h, v4.4s, #16", "rshrn v5.4h, v5.4s, #16", "rshrn2 v5.8h, v6.4s, #16", "rshrn v7.4h, v7.4s, #16", "rshrn2 v7.8h, v16.4s, #16",
        "add v3.8h, v3.8h, v1.8h", "sub v5.8h, v5.8h, v1.8h", "add v7.8h, v7.8h, v0.8h", "add v7.8h, v7.8h, v0.8h",
        "zip1 v17.8h, v3.8h, v3.8h", "zip2 v18.8h, v3.8h, v3.8h", "zip1 v19.8h, v5.8h, v5.8h", "zip2 v20.8h, v5.8h, v5.8h", "zip1 v21.8h, v7.8h, v7.8h", "zip2 v22.8h, v7.8h, v7.8h",
        "uaddw v17.8h, v17.8h, v2.8b", "uaddw2 v18.8h, v18.8h, v2.16b", "uaddw v19.8h, v19.8h, v2.8b", "uaddw2 v20.8h, v20.8h, v2.16b", "uaddw v21.8h, v21.8h, v2.8b", "uaddw2 v22.8h, v22.8h, v2.16b",
        "sqxtun v26.8b, v17.8h", "sqxtun2 v26.16b, v18.8h", "sqxtun v25.8b, v19.8h", "sqxtun2 v25.16b, v20.8h", "sqxtun v24.8b, v21.8h", "sqxtun2 v24.16b, v22.8h", "movi v27.16b, #0",
        "st4 {{v24.16b, v25.16b, v26.16b, v27.16b}}, [{pixels}], #64",
        "subs {n}, {n}, #16", "b.ne 2b",
        factors = in(reg) FACTORS.as_ptr(), luma = inout(reg) luma => _, chroma = inout(reg) chroma => _, pixels = inout(reg) pixels => _, n = inout(reg) n => _,
        $($clobbers)* options(nostack)) } }
    #[cfg(target_feature = "neon")]
    rows!(out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _, out("v5") _, out("v6") _, out("v7") _, out("v16") _, out("v17") _, out("v18") _, out("v19") _,
        out("v20") _, out("v21") _, out("v22") _, out("v24") _, out("v25") _, out("v26") _, out("v27") _, out("v15") _, out("v30") _,);
    // The compiler uses no vector register on this target, so none holds a value of its own.
    #[cfg(not(target_feature = "neon"))]
    rows!();
}

// A row of MCUs as samples, `side` of them on a block's side: each component's plane, its width, and the sample in it for
// each pixel's column (computed once, not a division a pixel). `each`: a luma sample for every pixel, and chroma ones for so
// many; 0: any other way.
struct Rows { side: usize, turned: bool, each: usize, width: usize, height: usize, tall: usize, factors: Vec<usize>, planes: Vec<Vec<u8>>, widths: Vec<usize>, columns: Vec<Vec<usize>>, pixels: Vec<u32> }

impl Rows {
    fn new(headers: &Headers, side: usize) -> Self {
        let ((hmax, vmax), (across, _), components) = (headers.largest(), headers.mcus(), &headers.components);
        let (width, height) = ((headers.width * side).div_ceil(8), (headers.height * side).div_ceil(8));
        let widths: Vec<usize> = components.iter().map(|c| across * c.h * side).collect();
        let each = match components[..] { [ref y, ref cb, ref cr] if y.h == hmax && cb.h == cr.h && hmax % cb.h == 0 => hmax / cb.h, _ => 0 };
        Self {
            side, turned: headers.turned(), each, width, height, tall: vmax * side, factors: components.iter().map(|c| c.v).collect(),
            planes: components.iter().zip(&widths).map(|(c, wide)| vec![0; wide * c.v * side]).collect(), widths,
            columns: components.iter().map(|c| (0..width).map(|x| x * c.h / hmax).collect()).collect(), pixels: vec![0; width],
        }
    }

    // The samples of the block `bx` across and `by` down of the component `ci`, eight to a line.
    fn put(&mut self, ci: usize, bx: usize, by: usize, samples: &[u8; 64]) {
        let (side, wide) = (self.side, self.widths[ci]);
        if side == 8 {
            let plane = &mut self.planes[ci][by * 8 * wide + bx * 8..];
            for (y, line) in samples.chunks_exact(8).enumerate() { plane[y * wide..][..8].copy_from_slice(line); }
            return;
        }
        for (y, line) in samples.chunks_exact(8).take(side).enumerate() { self.planes[ci][(by * side + y) * wide + bx * side..][..side].copy_from_slice(&line[..side]); }
    }

    // The row `my` handed on as pixels, each component sampled at its own resolution.
    fn hand(&mut self, my: usize, row: &mut dyn FnMut(usize, &[u32])) {
        for y in 0..self.tall.min(self.height - my * self.tall) {
            let line = |ci: usize| (&self.planes[ci][y * self.factors[ci] * self.side / self.tall * self.widths[ci]..], &self.columns[ci]);
            if self.planes.len() == 1 {
                for (p, &l) in self.pixels.iter_mut().zip(line(0).0) { *p = l as u32 * 0x010101; }
            } else if self.planes.len() == 4 {
                let lines = [line(0), line(1), line(2), line(3)];
                for (x, p) in self.pixels.iter_mut().enumerate() {
                    let [a, b, c, k] = lines.map(|(plane, columns)| plane[columns[x]]);
                    // Of colours that were turned the inks are what is left of red, green and blue.
                    let three = if self.turned { !lit(a, tint(b, c)) & 0xFF_FFFF } else { (a as u32) << 16 | (b as u32) << 8 | c as u32 };
                    *p = three << 8 | k as u32;
                }
            } else if !self.turned {
                let lines = [line(0), line(1), line(2)];
                for (x, p) in self.pixels.iter_mut().enumerate() { *p = lines.iter().fold(0, |all, (plane, columns)| all << 8 | plane[columns[x]] as u32); }
            } else {
                let ((ly, cy), (lb, cb), (lr, cr)) = (line(0), line(1), line(2));
                match self.each {
                    1 => tinted::<1>(&mut self.pixels, ly, lb, lr),
                    2 => tinted::<2>(&mut self.pixels, ly, lb, lr),
                    _ => for (x, p) in self.pixels.iter_mut().enumerate() { *p = lit(ly[cy[x]], tint(lb[cb[x]], lr[cr[x]])); },
                }
            }
            row(my * self.tall + y, &self.pixels);
        }
    }
}

// The one scan of a baseline picture: rows of blocks decoded, turned to pixels and handed on.
fn baseline(data: &[u8], headers: &Headers, row: &mut dyn FnMut(usize, &[u32])) -> Result<(), Error> {
    let ((mcus_x, mcus_y), interval) = (headers.mcus(), headers.interval);
    let mut rows = Rows::new(headers, 8);
    let mut bits = Bits::new(data);
    let mut pred = vec![0i32; headers.components.len()];
    let mut samples = [0u8; 64];
    let mut done = 0usize;
    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            if interval > 0 && done > 0 && done % interval == 0 {
                if bits.overrun() { return Err(CUT_SHORT); }
                bits.restart();
                pred.fill(0);
            }
            done += 1;
            for (ci, c) in headers.components.iter().enumerate() {
                let (dct, act) = (headers.dc[c.dc].as_ref().ok_or("a missing DC table")?, headers.ac[c.ac].as_ref().ok_or("a missing AC table")?);
                let q = &headers.quant[c.quant];
                for by in 0..c.v {
                    for bx in 0..c.h {
                        let mut coefficients = [0i32; 64];
                        // Baseline 8-bit sizes: 11 bits a DC difference, 10 an AC value; values as libjpeg keeps them, 16 bits.
                        let s = bits.symbol(dct)? as u32;
                        if s > 11 { return Err("a DC difference of more than 11 bits"); }
                        pred[ci] = pred[ci].saturating_add(bits.value(s));
                        coefficients[0] = pred[ci].saturating_mul(q[0]).clamp(-32768, 32767);
                        let (mut k, mut below) = (1, 0u8);
                        while k < 64 {
                            let rs = bits.symbol(act)?;
                            let (run, size) = ((rs >> 4) as usize, (rs & 15) as u32);
                            if size == 0 { if run == 15 { k += 16; continue; } break; }
                            if size > 10 { return Err("an AC value of more than 10 bits"); }
                            k += run;
                            if k > 63 { return Err("a block of too many coefficients"); }
                            let at = ZIGZAG[k] & 63;
                            coefficients[at] = (bits.value(size) * q[at]).clamp(-32768, 32767);
                            below |= ((at > 7) as u8) << (at & 7);
                            k += 1;
                        }
                        idct(&coefficients, below, &mut samples);
                        rows.put(ci, mx * c.h + bx, by, &samples);
                    }
                }
            }
        }
        // A row of blocks that took bits past the data: the picture was cut short, and is not shown half made.
        if bits.overrun() { return Err(CUT_SHORT); }
        rows.hand(my, row);
    }
    Ok(())
}
