//! The A733's video engine as sunxi_ve drives it (engine.rs, serve.rs; idl/picture.wit 2.0; 205-DRV-0186, 205-DRV-0202), on a model of
//! the engine: it decodes from what the registers tell it alone, by a decoder of its own, and its pixels are compared with
//! mind::jpegdec's of the same file. Pictures without an end, with bad data and with headers changed at random among them.
//! The model has the registers as hwdocs/a733-ve.md gives them; it is no evidence of what the engine itself does.
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;
#[path = "../libmind/src/jpeg.rs"] pub mod jpeg;
#[path = "../libmind/src/jpegdec.rs"] pub mod jpegdec;
#[path = "../usb_host/src/words.rs"] mod words;
#[path = "../sunxi_ve/src/engine.rs"] mod engine;
#[path = "../sunxi_ve/src/serve.rs"] mod serve;
use engine::{Registers, Sampling};
use serve::{Device, Error, Pool, Service, HALF, HALF_INPUT, INPUT, POOL_BYTES};
use std::collections::HashMap;

const DEVICE: u32 = 0x4F80_0000;
const MARK: u8 = 0xA5;

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.next() >> 11) as usize % n }
}

// ---- Pictures: random coefficients, coded with the tables given. ----

struct Bits { out: Vec<u8>, held: u32, count: u32 }
impl Bits {
    fn put(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            self.held = self.held << 1 | value >> i & 1; self.count += 1;
            if self.count == 8 { self.out.push(self.held as u8); if self.held as u8 == 0xFF { self.out.push(0); } self.held = 0; self.count = 0; }
        }
    }
    fn fill(&mut self) { while self.count != 0 { self.put(1, 1); } }
}
type Given = ([u8; 16], Vec<u8>);
fn codes((counts, symbols): &Given) -> HashMap<u8, (u32, u32)> {
    let (mut map, mut code, mut k) = (HashMap::new(), 0, 0);
    for (i, &n) in counts.iter().enumerate() { for _ in 0..n { map.insert(symbols[k], (code, i as u32 + 1)); code += 1; k += 1; } code <<= 1; }
    map
}
fn size(v: i32) -> u32 { 32 - v.unsigned_abs().leading_zeros() }
fn extra(v: i32) -> u32 { if v < 0 { (v + (1 << size(v)) - 1) as u32 } else { v as u32 } }

#[derive(Clone)]
struct Kind { width: usize, height: usize, factors: [u8; 3], restart: usize, tables: bool, seed: u64 }
fn kind(width: usize, height: usize, sampling: Sampling) -> Kind { Kind { width, height, factors: [if sampling == Sampling::Two { 0x22 } else { 0x21 }, 0x11, 0x11], restart: 0, tables: true, seed: 1 } }

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) { out.extend([0xFF, marker]); out.extend((body.len() as u16 + 2).to_be_bytes()); out.extend(body); }
fn draw(k: &Kind) -> Vec<u8> {
    let mut r = Random(k.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let given = |(counts, symbols): ([u8; 16], &[u8])| -> Given { (counts, symbols.to_vec()) };
    let tables = [given(jpeg::DC_LUMA), given(jpeg::AC_LUMA), given(jpeg::DC_CHROMA), given(jpeg::AC_CHROMA)];
    let mut out = vec![0xFF, 0xD8];
    segment(&mut out, 0xE0, b"AVI1\0\0\0\0\0\0\0\0\0\0");
    for i in 0..2u8 { let mut body = vec![i]; body.extend((0..64).map(|n| if n == 0 { 16 } else { 1 + r.below(20) as u8 })); segment(&mut out, 0xDB, &body); }
    let mut frame = vec![8]; frame.extend((k.height as u16).to_be_bytes()); frame.extend((k.width as u16).to_be_bytes()); frame.push(3);
    for i in 0..3 { frame.extend([i as u8 + 1, k.factors[i], (i > 0) as u8]); }
    segment(&mut out, 0xC0, &frame);
    if k.tables { for (what, t) in [0x00, 0x10, 0x01, 0x11].into_iter().zip(&tables) { let mut body = vec![what]; body.extend(t.0); body.extend(&t.1); segment(&mut out, 0xC4, &body); } }
    if k.restart != 0 { segment(&mut out, 0xDD, &(k.restart as u16).to_be_bytes()); }
    segment(&mut out, 0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);
    let codes: Vec<_> = tables.iter().map(codes).collect();
    let (mut bits, mut last) = (Bits { out, held: 0, count: 0 }, [0i32; 3]);
    let (across, down) = (k.factors[0] as usize >> 4, k.factors[0] as usize & 15);
    let mcus = k.width.div_ceil(8 * across) * k.height.div_ceil(8 * down);
    for m in 0..mcus {
        if k.restart != 0 && m != 0 && m % k.restart == 0 { bits.fill(); bits.out.extend([0xFF, 0xD0 + ((m / k.restart - 1) % 8) as u8]); last = [0; 3]; }
        for (c, blocks) in [(0, across * down), (1, 1), (2, 1)] {
            let (dc, ac) = (&codes[2 * (c > 0) as usize], &codes[2 * (c > 0) as usize + 1]);
            for _ in 0..blocks {
                let v = r.below(80) as i32 - 40;
                let d = v - core::mem::replace(&mut last[c], v);
                let (code, n) = dc[&(size(d) as u8)]; bits.put(code, n); bits.put(extra(d), size(d));
                let mut at = 1;
                for _ in 0..r.below(6) {
                    let (skip, v) = (r.below(20), [1, -1, 2, -3, 5][r.below(5)]);
                    if at + skip > 63 { break; }
                    for _ in 0..skip / 16 { let (code, n) = ac[&0xF0]; bits.put(code, n); }
                    let (code, n) = ac[&(((skip % 16) as u8) << 4 | size(v) as u8)]; bits.put(code, n); bits.put(extra(v), size(v));
                    at += skip + 1;
                }
                if at < 64 { let (code, n) = ac[&0]; bits.put(code, n); }
            }
        }
    }
    bits.fill();
    bits.out.extend([0xFF, 0xD9]);
    bits.out
}

// ---- The engine: registers, and a decoder that knows a picture by them alone. ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate { AsCoded, NoEnd, Fails }
struct Model { regs: HashMap<usize, u32>, quant: [[u8; 64]; 2], words: Vec<u32>, pool: *mut u8, now: u64, ends: Option<(u64, u32)>, status: u32, resets: u32, starts: u32, fate: Fate, lines: u32, fired: bool, mute: bool, slow: u64, clean: Vec<(usize, usize)>, dropped: Vec<(usize, usize)>, selected: bool, working: bool, began: u64, reset: bool, output: usize }
impl Model {
    fn get(&self, o: usize) -> u32 { self.regs.get(&o).copied().unwrap_or(0) }
    fn status(&mut self) -> u32 { if let Some((at, how)) = self.ends { if self.now >= at { self.status |= how; self.ends = None; self.working = false; } } self.status }
    // The four tables from their 512 words.
    fn table(&self, t: usize) -> HashMap<(u32, u32), u8> {
        let half = |i: usize| self.words[t * 16 + i / 2] >> (16 * (i % 2)) & 0xFFFF;
        let place = |i: usize| self.words[t * 16 + 8 + i / 4] >> (8 * (i % 4)) & 0xFF;
        let symbol = |n: u32| (self.words[256 + t * 64 + n as usize / 4] >> (8 * (n % 4))) as u8;
        let mut map = HashMap::new();
        for i in 0..16 {
            if half(i) == 0xFFFF { continue; }
            // A length's codes run up to where the next length's begin.
            let end = if i < 15 && half(i + 1) != 0xFFFF { half(i + 1) / 2 } else { 1 << (i + 1) };
            for code in half(i)..end.max(half(i)) { map.insert((i as u32 + 1, code), symbol((place(i) + code - half(i)).min(255))); }
        }
        map
    }
    fn begin(&mut self) {
        (self.starts, self.working, self.began) = (self.starts + 1, true, self.now);
        assert!(self.selected && self.words.len() == 512, "started without its tables: {}", self.words.len());
        assert_eq!(self.get(0x114), 0x1FC, "the second output and every interrupt");
        let base = (self.get(0x128) & 0x0FFF_FFF0 | self.get(0x128) << 28) as usize;
        // The whole pool, or one of its halves: where the JPEG begins, its room, and the planes right after it.
        let room = self.get(0x134) as usize + 1 - base;
        let input = base - DEVICE as usize;
        assert!(self.get(0x128) >> 28 == 7 && [(0, INPUT), (0, HALF_INPUT), (HALF, HALF_INPUT)].contains(&(input, room)), "{input:#x} {room:#x}");
        self.output = input + room;
        let end = if room == INPUT { POOL_BYTES } else { input + HALF };
        let (from, bits) = (self.get(0x12C) as usize, self.get(0x130) as usize);
        assert!(from % 8 == 0 && bits % 8 == 0 && from + bits <= room * 8);
        let covered = |list: &[(usize, usize)], a: usize, b: usize| list.iter().any(|&(at, len)| at <= a && at + len >= b);
        assert!(covered(&self.clean, input, input + (from + bits) / 8), "the engine reads what the CPU still holds");
        let coded = unsafe { core::slice::from_raw_parts(self.pool.add(input + from / 8), bits / 8) }.to_vec();
        let (across, down) = ((self.get(0x1B8) & 0xFFFF) as usize + 1, (self.get(0x1B8) >> 16) as usize + 1);
        let tall = match self.get(0x11B) { 3 => 2, 0x13 => 1, other => panic!("kind {other:#x}") };
        let (stride, luma) = ((self.get(0xC8) & 0xFFFF) as usize, (self.get(0x1D0) - self.get(0x1CC)) as usize);
        assert_eq!((self.get(0xC8), self.get(0xCC), self.get(0xC4) as usize), (((stride / 2) << 16 | stride) as u32, self.get(0xC8), luma / 4));
        assert_eq!((self.get(0x1CC), stride), (DEVICE + self.output as u32, across * 16));
        let all = luma + luma / tall;
        assert!(luma >= stride * down * 8 * tall && self.output + all <= end);
        assert!(covered(&self.dropped, self.output, self.output + all), "old lines may be written over the picture");
        // Said once a picture: what was said of another one's place stays.
        let (low, high) = (input, end);
        self.clean.retain(|&(at, _)| at < low || at >= high); self.dropped.retain(|&(at, _)| at < low || at >= high);
        let how = match self.fate { Fate::NoEnd => None, Fate::Fails => Some(2), Fate::AsCoded => match self.decode(&coded, (across, down), tall, stride, luma) { Some(true) => Some(1), Some(false) => Some(2), None => None } };
        self.ends = how.map(|h| (self.now + self.slow + (all / 400) as u64 * 1000, h));
    }
    // Whether it decoded; None: it wants more than there is, and waits for ever.
    fn decode(&mut self, coded: &[u8], (across, down): (usize, usize), tall: usize, stride: usize, luma: usize) -> Option<bool> {
        struct In<'a> { data: &'a [u8], at: usize, held: u32, count: u32 }
        impl In<'_> {
            fn bit(&mut self) -> Option<u32> {
                if self.count == 0 {
                    let b = *self.data.get(self.at)?; self.at += 1;
                    if b == 0xFF { if *self.data.get(self.at)? != 0 { return None; } self.at += 1; }
                    self.held = b as u32; self.count = 8;
                }
                self.count -= 1; Some(self.held >> self.count & 1)
            }
            fn value(&mut self, n: u32) -> Option<i32> { let mut v = 0; for _ in 0..n { v = v << 1 | self.bit()? as i32; } Some(if n > 0 && v < 1 << (n - 1) { v - (1 << n) + 1 } else { v }) }
            fn symbol(&mut self, t: &HashMap<(u32, u32), u8>) -> Option<Option<u8>> { let mut code = 0; for n in 1..=16 { code = code << 1 | self.bit()?; if let Some(&s) = t.get(&(n, code)) { return Some(Some(s)); } } Some(None) }
        }
        let tables: Vec<_> = (0..4).map(|t| self.table(t)).collect();
        let basis: [[f32; 8]; 8] = core::array::from_fn(|x| core::array::from_fn(|u| (if u == 0 { 0.5f32.sqrt() } else { 1.0 }) * ((2 * x + 1) as f32 * u as f32 * core::f32::consts::PI / 16.0).cos() / 2.0));
        let (mut r, mut last, restart) = (In { data: coded, at: 0, held: 0, count: 0 }, [0i32; 3], self.get(0x1C0) as usize);
        for m in 0..across * down {
            if restart != 0 && m != 0 && m % restart == 0 { r.count = 0; if r.data.get(r.at)? != &0xFF { return Some(false); } r.at += 2; last = [0; 3]; }
            for b in 0..2 * tall + 2 {
                let c = b.saturating_sub(2 * tall - 1);
                let of = 2 * (c > 0) as usize;
                let Some(n) = r.symbol(&tables[of])? else { return Some(false) };
                last[c] = last[c].wrapping_add(r.value(n as u32 & 15)?);
                let (mut f, mut k) = ([0f32; 64], 1);
                f[0] = last[c] as f32 * self.quant[of / 2][0] as f32;
                while k < 64 {
                    let Some(s) = r.symbol(&tables[of + 1])? else { return Some(false) };
                    if s & 15 == 0 { if s == 0xF0 { k += 16; continue; } break; }
                    k += (s >> 4) as usize;
                    if k > 63 { return Some(false); }
                    f[jpeg::ZIGZAG[k]] = r.value(s as u32 & 15)? as f32 * self.quant[of / 2][k] as f32;
                    k += 1;
                }
                let mut rows = [0f32; 64];
                for v in 0..8 { if f[v * 8..][..8].iter().any(|&f| f != 0.0) { for x in 0..8 { rows[v * 8 + x] = (0..8).map(|u| basis[x][u] * f[v * 8 + u]).sum(); } } }
                let (mx, my) = (m % across, m / across);
                for i in 0..64 {
                    let (x, y) = (i % 8, i / 8);
                    let sample = ((0..8).map(|v| basis[y][v] * rows[v * 8 + x]).sum::<f32>() + 128.0).round().clamp(0.0, 255.0) as u8;
                    let at = if c == 0 { (my * 8 * tall + b / 2 * 8 + y) * stride + mx * 16 + b % 2 * 8 + x } else { luma + (my * 8 + y) * stride + mx * 16 + 2 * x + c - 1 };
                    assert!(at < luma + luma / tall);
                    unsafe { self.pool.add(self.output + at).write(sample); }
                }
            }
        }
        Some(true)
    }
}
impl Registers for Model {
    fn read(&mut self, o: usize) -> u32 { if o >= 0x100 { assert!(!self.reset, "read in reset"); if !self.selected { return 0x5555_AAAA; } } match o { 0x11C => self.status(), 0x0E0 => 0x00D3_3310, 0x0E4 => 0x00E2_1320, _ => self.get(o) } }
    fn write(&mut self, o: usize, v: u32) {
        match o {
            0x000 => { assert_eq!(v & !7, 0xC013_0400); self.selected = v & 7 == 0; }
            // A picture that would end, or that began not long ago, may be on the bus: the A733 hung when one was reset.
            0x004 => {
                self.reset = v >> 16 & 1 != 0;
                if self.reset { let _ = self.status(); assert!(!self.working || self.ends.is_none() && self.now - self.began >= serve::STUCK_NS, "a reset with a picture in work hangs the machine"); self.working = false; self.status = 0; self.words.clear(); self.resets += 1; }
            }
            0x100.. if !self.selected => return,
            0x11C => { let _ = self.status(); self.status &= !v; return; }
            0x180 => { self.quant[1 - (v >> 14 & 1) as usize][(v >> 8 & 63) as usize] = v as u8; return; }
            0x1E0 => { assert_eq!(v, 0); self.words.clear(); }
            0x1E4 => { self.words.push(v); return; }
            _ => {}
        }
        self.regs.insert(o, v);
    }
    fn write_byte(&mut self, o: usize, v: u8) { match o { 0x118 => { assert_eq!(v, 0x0E); self.begin(); } 0x11B => { self.regs.insert(o, v as u32); } _ => panic!("a byte to {o:#x}") } }
}
impl Device for Model {
    fn now_ns(&mut self) -> u64 { self.now += 200; self.now }
    // The line is a level: held while the status is not cleared, and masked from its message to the acknowledgement.
    fn wait_event(&mut self, ms: u32) {
        let end = self.now + ms as u64 * 1_000_000;
        if self.status() == 0 || self.fired { self.now = match self.ends { Some((at, _)) if at < end && !self.fired => at, _ => end }; }
        self.fired |= self.status() != 0 && !self.mute;
    }
    fn acknowledge(&mut self) { self.lines += core::mem::take(&mut self.fired) as u32; }
    fn to_device(&mut self, offset: usize, len: usize) { self.clean.push((offset, len)); }
    fn from_device(&mut self, offset: usize, len: usize) { self.dropped.push((offset, len)); }
}

// `last`: the picture started last, which `take` takes.
struct Bench { memory: Vec<u128>, pool: Pool, e: Model, s: Service, last: u32 }
fn bench() -> Bench {
    let mut memory = vec![u128::from_le_bytes([MARK; 16]); POOL_BYTES / 16 + 2];
    let at = memory.as_mut_ptr().cast::<u8>(); let at = unsafe { at.add(at.align_offset(32)) };
    let mut e = Model { regs: HashMap::new(), quant: [[0; 64]; 2], words: Vec::new(), pool: at, now: 0, ends: None, status: 0, resets: 0, starts: 0, fate: Fate::AsCoded, lines: 0, fired: false, mute: false, slow: 0, clean: Vec::new(), dropped: Vec::new(), selected: false, working: false, began: 0, reset: false, output: 0 };
    let s = Service::new(&mut e, Some(7));
    assert!(s.ready());
    Bench { memory, pool: Pool { at, device: DEVICE }, e, s, last: 0 }
}
impl Bench {
    // Alone, and beside picture `keep`.
    fn start(&mut self, data: &[u8]) -> Result<u32, Error> { self.beside(0, data) }
    fn beside(&mut self, keep: u32, data: &[u8]) -> Result<u32, Error> { let n = self.s.start(7, &mut self.e, self.pool, keep, data)?; self.last = n; Ok(n) }
    fn take(&mut self, w: usize, h: usize) -> Result<Vec<u32>, Error> { self.take_number(self.last, w, h) }
    fn take_number(&mut self, number: u32, w: usize, h: usize) -> Result<Vec<u32>, Error> {
        let mut out = vec![0xDEAD_BEEF; w * h];
        self.s.take(7, &mut self.e, self.pool, number, w, h, &mut out)?;
        self.e.dropped.pop(); // what was dropped to read it is no word for the next picture there
        Ok(out)
    }
}
// About how long the engine takes for a picture, in microseconds.
fn estimate(data: &[u8]) -> u64 { let p = engine::parse(data).ok().unwrap(); p.micros(data.len() - p.scan) as u64 }
fn soft(data: &[u8]) -> (usize, usize, Vec<u32>) {
    let mut rows = Vec::new();
    let (w, h) = jpegdec::decode(data, 4096, &mut |_, row| rows.extend_from_slice(row)).unwrap();
    (w, h, rows)
}
fn apart(a: &[u32], b: &[u32]) -> u32 { assert_eq!(a.len(), b.len()); a.iter().zip(b).map(|(a, b)| (0..4).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap() }

#[test]
fn pictures_are_those_of_the_decoder_in_software() {
    let mut b = bench();
    for (n, (w, h, sampling, restart)) in [(640, 480, Sampling::TwoAcross, 0), (640, 480, Sampling::Two, 0), (650, 362, Sampling::Two, 3), (650, 362, Sampling::TwoAcross, 41), (1280, 720, Sampling::TwoAcross, 0),
        (1920, 1080, Sampling::Two, 120), (1920, 1088, Sampling::TwoAcross, 0), (17, 9, Sampling::Two, 0), (17, 9, Sampling::TwoAcross, 1), (1, 1, Sampling::Two, 0), (848, 480, Sampling::TwoAcross, 0)].into_iter().enumerate() {
        let data = draw(&Kind { restart, seed: n as u64 + 1, ..kind(w, h, sampling) });
        let (sw, sh, want) = soft(&data);
        assert_eq!((sw, sh), (w, h));
        b.start(&data).unwrap();
        assert!(estimate(&data) as usize >= w * h * 3 / 2 / 400);
        let got = b.take(w, h).unwrap();
        // The model and the software round their transforms apart by a step, and a step of chroma is up to 1.8 of a channel.
        assert!(apart(&got, &want) <= 3, "{w}x{h} {sampling:?}: {}", apart(&got, &want));
        assert_eq!(b.take(w, h), Err(Error::NotFound), "a picture is taken once");
    }
    assert_eq!((b.s.counts.decoded, b.s.counts.damaged, b.s.counts.refused, b.s.counts.resets, b.e.lines), (11, 0, 0, 0, 11));
    assert!(b.s.counts.micros > 0);
    // Nothing past the pool's two planes, which the largest picture fills.
    assert!(unsafe { core::slice::from_raw_parts(b.pool.at.add(POOL_BYTES), 16) }.iter().all(|&v| v == MARK));
}

#[test]
fn a_picture_is_scaled_to_the_nearest_pixels() {
    let mut b = bench();
    let data = draw(&kind(650, 362, Sampling::Two));
    b.start(&data).unwrap();
    let whole = b.take(650, 362).unwrap();
    for (w, h) in [(320, 180), (1300, 724), (650, 100), (1, 1), (649, 363), (1920, 1080)] {
        b.start(&data).unwrap();
        let got = b.take(w, h).unwrap();
        for y in 0..h { for x in 0..w { assert_eq!(got[y * w + x], whole[y * 362 / h * 650 + x * 650 / w], "{w}x{h} at {x},{y}"); } }
    }
}

#[test]
fn a_picture_without_tables_takes_the_standard_ones() {
    let (with, without) = (draw(&kind(64, 48, Sampling::TwoAcross)), draw(&Kind { tables: false, ..kind(64, 48, Sampling::TwoAcross) }));
    assert!(without.len() < with.len());
    let mut b = bench();
    b.start(&with).unwrap(); let first = b.take(64, 48).unwrap();
    b.start(&without).unwrap(); assert_eq!(b.take(64, 48).unwrap(), first);
}

#[test]
fn a_picture_that_never_ends_is_damaged_and_the_next_one_is_right() {
    let mut b = bench();
    let data = draw(&kind(640, 480, Sampling::TwoAcross));
    let want = soft(&data).2;
    // Cut short, and an engine that says nothing of a whole one.
    for (fate, bytes) in [(Fate::AsCoded, data.len() / 2), (Fate::NoEnd, data.len())] {
        b.e.fate = fate;
        let (began, estimate) = (b.e.now, estimate(&data[..bytes]));
        b.start(&data[..bytes]).unwrap();
        assert_eq!(b.take(640, 480), Err(Error::Damaged));
        assert!(b.e.now - began <= estimate * 3_000 + 6_000_000, "{} us", (b.e.now - began) / 1000);
        assert_eq!(b.take(640, 480), Err(Error::NotFound));
        b.e.fate = Fate::AsCoded;
        // Not reset, and the pool not written, while it may be at work: nothing else is taken meanwhile.
        let held = unsafe { core::slice::from_raw_parts(b.pool.at, bytes) }.to_vec();
        while b.e.now - began < serve::STUCK_NS { assert_eq!((b.start(&data[..100]), b.s.why), (Err(Error::Unavailable), "the picture before has not ended yet")); b.e.now += 3_000_000; }
        assert!(b.e.working && unsafe { core::slice::from_raw_parts(b.pool.at, bytes) } == held);
        b.start(&data).unwrap();
        assert!(apart(&b.take(640, 480).unwrap(), &want) <= 3);
    }
    assert_eq!((b.s.counts.damaged, b.s.counts.resets), (2, 2));
    // One it calls bad ends at once.
    b.e.fate = Fate::Fails;
    b.start(&data).unwrap();
    assert_eq!(b.take(640, 480), Err(Error::Damaged));
    assert_eq!((b.s.counts.damaged, b.s.counts.resets), (3, 2));
}

// One that ends after its limit is damaged to its client, and the engine is not reset under it.
#[test]
fn a_picture_past_its_limit_is_let_end() {
    let mut b = bench();
    let data = draw(&kind(320, 240, Sampling::Two));
    b.e.slow = 60_000_000;
    b.start(&data).unwrap();
    assert_eq!((b.take(320, 240), b.s.why), (Err(Error::Damaged), "no end in its time"));
    assert_eq!(b.start(&data), Err(Error::Unavailable));
    b.e.now += 60_000_000; b.e.slow = 0;
    b.start(&data).unwrap();
    assert!(apart(&b.take(320, 240).unwrap(), &soft(&data).2) <= 3);
    assert_eq!((b.s.counts.decoded, b.s.counts.damaged, b.s.counts.resets), (1, 1, 0));
    // The service started again with a picture of the one before in work.
    b.e.slow = 20_000_000;
    b.start(&data).unwrap();
    let mut again = Service::new(&mut b.e, Some(7));
    assert_eq!(again.start(7, &mut b.e, b.pool, 0, &data), Err(Error::Unavailable));
    b.e.now += 25_000_000; b.e.slow = 0;
    assert!(again.start(7, &mut b.e, b.pool, 0, &data).is_ok());
}

// The end is seen without the line too, and a line left from a picture before does not hide the next one's end.
#[test]
fn the_end_is_seen_within_milliseconds_with_the_line_or_without() {
    let mut b = bench();
    let data = draw(&kind(320, 240, Sampling::Two));
    for (mute, fired, most_ms) in [(false, false, 1), (true, false, 5), (false, true, 9)] {
        (b.e.mute, b.e.fired) = (mute, fired);
        let began = b.e.now;
        b.start(&data).unwrap();
        b.take(320, 240).unwrap();
        assert!(b.e.now - began < most_ms * 1_000_000, "{mute} {fired}: {} us", (b.e.now - began) / 1000);
    }
}

#[test]
fn a_slow_engine_is_waited_for_and_a_picture_not_taken_is_dropped() {
    let mut b = bench();
    b.e.slow = 3_000_000;
    let (one, two) = (draw(&kind(320, 240, Sampling::Two)), draw(&Kind { seed: 9, ..kind(320, 240, Sampling::Two) }));
    b.start(&one).unwrap();
    b.start(&two).unwrap();
    assert!(apart(&b.take(320, 240).unwrap(), &soft(&two).2) <= 3);
    assert_eq!((b.s.counts.decoded, b.e.starts), (2, 2));
}

// 205-DRV-0202: the engine works on the second picture from the end of the first, before that one is painted.
#[test]
fn a_second_picture_is_in_work_while_the_first_is_painted() {
    let mut b = bench();
    let pictures: Vec<_> = [(1280, 720, Sampling::TwoAcross), (1280, 720, Sampling::Two), (640, 480, Sampling::TwoAcross), (17, 9, Sampling::Two), (1280, 720, Sampling::TwoAcross), (848, 480, Sampling::Two)].into_iter().enumerate()
        .map(|(n, (w, h, sampling))| { let data = draw(&Kind { seed: n as u64 + 40, ..kind(w, h, sampling) }); let want = soft(&data).2; (w, h, data, want) }).collect();
    let mut held = b.start(&pictures[0].2).unwrap();
    for n in 1..30 {
        let next = b.beside(held, &pictures[n % 6].2).unwrap();
        assert_ne!(next, held);
        assert!(b.e.starts as usize <= n + 1);
        let (w, h, _, want) = &pictures[(n - 1) % 6];
        assert!(apart(&b.take_number(held, *w, *h).unwrap(), want) <= 3, "picture {n}");
        assert!(b.e.starts as usize == n + 1, "the engine waited for the painting");
        held = next;
    }
    assert!(b.take(pictures[5].0, pictures[5].1).is_ok());
    assert_eq!((b.s.counts.decoded, b.s.counts.damaged, b.s.counts.refused, b.s.counts.resets), (30, 0, 0, 0));
    // One whose end was not looked at is ended by the next start, which begins at once.
    let first = b.start(&pictures[2].2).unwrap();
    b.e.now += 50_000_000;
    let second = b.beside(first, &pictures[5].2).unwrap();
    assert_eq!(b.e.starts, 32);
    assert!(apart(&b.take_number(first, 640, 480).unwrap(), &pictures[2].3) <= 3 && apart(&b.take_number(second, 848, 480).unwrap(), &pictures[5].3) <= 3);
}

#[test]
fn a_picture_without_room_beside_the_one_kept_costs_neither() {
    let mut b = bench();
    let (small, large, tall) = (draw(&kind(640, 480, Sampling::Two)), draw(&kind(1920, 1080, Sampling::Two)), draw(&kind(1280, 960, Sampling::TwoAcross)));
    let want = soft(&small).2;
    for big in [&large, &tall] {
        let kept = b.start(&small).unwrap();
        assert_eq!(b.beside(kept, big), Err(Error::Busy));
        assert!(apart(&b.take_number(kept, 640, 480).unwrap(), &want) <= 3);
        let (w, h, pixels) = soft(big);
        let kept = b.start(big).unwrap();
        assert_eq!(b.beside(kept, &small), Err(Error::Busy));
        assert!(apart(&b.take_number(kept, w, h).unwrap(), &pixels) <= 3);
    }
    // A JPEG longer than a half's room, of a small picture: alone it goes, beside another it does not.
    let mut long = small.clone();
    while long.len() <= HALF_INPUT { let mut note = vec![0xFF, 0xFE, 0xFF, 0xFF]; note.resize(65_537, b'.'); long.splice(2..2, note); }
    let kept = b.start(&small).unwrap();
    assert_eq!(b.beside(kept, &long), Err(Error::Busy));
    b.start(&long).unwrap();
    assert!(apart(&b.take(640, 480).unwrap(), &want) <= 3);
    assert_eq!(b.s.counts.refused, 0);
}

#[test]
fn only_the_picture_kept_stays() {
    let mut b = bench();
    let data: Vec<_> = (0..4u64).map(|n| draw(&Kind { seed: n + 60, ..kind(320, 240, Sampling::Two) })).collect();
    let want: Vec<_> = data.iter().map(|d| soft(d).2).collect();
    let one = b.start(&data[0]).unwrap();
    let two = b.beside(one, &data[1]).unwrap();
    let three = b.beside(two, &data[2]).unwrap();
    assert_eq!(b.take_number(one, 320, 240), Err(Error::NotFound));
    // The later one is taken: the one before it goes.
    assert!(apart(&b.take_number(three, 320, 240).unwrap(), &want[2]) <= 3);
    assert_eq!(b.take_number(two, 320, 240), Err(Error::NotFound));
    // A number of no picture keeps none, and takes none.
    let four = b.start(&data[3]).unwrap();
    assert_eq!(b.take_number(four + 1, 320, 240), Err(Error::NotFound));
    assert_eq!(b.take_number(0, 320, 240), Err(Error::NotFound));
    let five = b.beside(four + 1, &data[0]).unwrap();
    assert_eq!(b.take_number(four, 320, 240), Err(Error::NotFound));
    assert!(apart(&b.take_number(five, 320, 240).unwrap(), &want[0]) <= 3);
    // A bad one costs the one kept nothing.
    let kept = b.start(&data[1]).unwrap();
    assert_eq!(b.beside(kept, b"no picture"), Err(Error::Malformed));
    assert!(apart(&b.take_number(kept, 320, 240).unwrap(), &want[1]) <= 3);
    // The numbers of a service started anew are not those of the one before, whose client may still ask.
    b.e.now += 1_000_000_000;
    let mut again = Service::new(&mut b.e, Some(7));
    let n = again.start(7, &mut b.e, b.pool, kept, &data[0]).unwrap();
    assert!(n > kept + 1000, "{n} after {kept}");
}

// The engine stuck on the first: the second is damaged too, as nothing else is started under it, and the next comes right.
#[test]
fn a_picture_behind_one_that_never_ends_is_damaged() {
    let mut b = bench();
    let data = draw(&kind(320, 240, Sampling::TwoAcross));
    b.e.fate = Fate::NoEnd;
    let one = b.start(&data).unwrap();
    let two = b.beside(one, &data).unwrap();
    assert_eq!(b.take_number(one, 320, 240), Err(Error::Damaged));
    assert_eq!((b.take_number(two, 320, 240), b.e.starts), (Err(Error::Damaged), 1));
    b.e.fate = Fate::AsCoded;
    assert_eq!(b.start(&data), Err(Error::Unavailable));
    b.e.now += serve::STUCK_NS;
    b.start(&data).unwrap();
    assert!(apart(&b.take(320, 240).unwrap(), &soft(&data).2) <= 3);
    assert_eq!((b.s.counts.decoded, b.s.counts.damaged, b.s.counts.resets), (1, 2, 1));
}

#[test]
fn what_the_engine_does_not_decode_is_refused_before_it_starts() {
    let mut b = bench();
    let good = draw(&kind(64, 64, Sampling::Two));
    let at = |marker: u8| good.windows(2).position(|w| w == [0xFF, marker]).unwrap();
    let changed = |at: usize, v: u8| { let mut d = good.clone(); d[at] = v; d };
    let frame = at(0xC0);
    for (data, why) in [
        (changed(frame + 1, 0xC2), "not a baseline picture"), (changed(frame + 4, 12), "samples that are not 8 bits"), (changed(frame + 9, 1), "not three components"), (changed(frame + 11, 0x11), "another sampling"),
        (changed(frame + 11, 0x41), "another sampling"), (changed(frame + 14, 0x22), "another sampling"), (changed(frame + 7, 0x78), "too large a picture"), (changed(frame + 5, 0x44), "too large a picture"),
        (changed(at(0xDB) + 4, 0x10), "quantizers of 16 bits"), (changed(at(0xDA) + 4, 1), "a picture of several scans"), (changed(at(0xDA) + 5, 2), "components in another order"),
        (changed(at(0xDA) + 8, 0x01), "other tables for Cb than for Cr"),
    ] { assert_eq!((b.start(&data), b.s.why), (Err(Error::Unsupported), why)); }
    for (data, why) in [
        (vec![], "not a JPEG"), (b"GIF89a".to_vec(), "not a JPEG"), (good[..2].to_vec(), "no scan"), (good[..frame + 8].to_vec(), "a segment cut short"), (good[..at(0xDA) + 14].to_vec(), "no coded data"),
        (changed(frame + 5, 0).into_iter().enumerate().map(|(i, v)| if i == frame + 6 { 0 } else { v }).collect(), "a picture without a size"), (changed(at(0xC4) + 5, 3), "a Huffman table of too many codes"),
        (changed(at(0xC4) + 21, 12), "a Huffman table of values that are too long"), (changed(frame + 12, 2), "a missing quantization table"), (changed(at(0xDA) + 6, 0x22), "a missing Huffman table"),
    ] { assert_eq!((b.start(&data), b.s.why), (Err(Error::Malformed), why)); }
    assert_eq!((b.start(&vec![0xFF; INPUT + 1]), b.s.why), (Err(Error::Unsupported), "too many bytes"));
    assert_eq!((b.e.starts, b.s.counts.refused), (0, 23));
    // The refused picture is not the one before it either.
    b.start(&good).unwrap(); assert!(b.start(b"no").is_err()); assert_eq!(b.take(64, 64), Err(Error::NotFound));
}

#[test]
fn only_the_client_is_served_and_only_by_the_a733s_engine() {
    let mut b = bench();
    let data = draw(&kind(64, 64, Sampling::Two));
    assert_eq!(b.s.start(8, &mut b.e, b.pool, 0, &data), Err(Error::Denied));
    b.start(&data).unwrap();
    let mut out = vec![0; 64 * 64];
    assert_eq!(b.s.take(0, &mut b.e, b.pool, b.last, 64, 64, &mut out), Err(Error::Denied));
    for (w, h) in [(0, 64), (64, 0), (4097, 1), (64, 65)] { assert_eq!(b.s.take(7, &mut b.e, b.pool, b.last, w, h, &mut out), Err(Error::Malformed)); }
    assert!(b.s.take(7, &mut b.e, b.pool, b.last, 64, 64, &mut out).is_ok(), "a wrong size does not cost the picture");
    assert_eq!(Service::new(&mut b.e, None).serves(7), Err(Error::Denied));
    struct Other(u32);
    impl Registers for Other { fn read(&mut self, _: usize) -> u32 { 0 } fn write(&mut self, _: usize, _: u32) { self.0 += 1; } fn write_byte(&mut self, _: usize, _: u8) { self.0 += 1; } }
    impl Device for Other { fn now_ns(&mut self) -> u64 { 0 } fn wait_event(&mut self, _: u32) {} fn acknowledge(&mut self) {} fn to_device(&mut self, _: usize, _: usize) {} fn from_device(&mut self, _: usize, _: usize) {} }
    let mut other = Other(0);
    let s = Service::new(&mut other, Some(7));
    assert_eq!((s.serves(7), other.0), (Err(Error::Unavailable), 0), "nothing is written to another engine");
}

// Headers and data changed at random: the service answers, the model finds what it is started with in bounds, and
// whole pictures in between are still right.
#[test]
fn bytes_changed_at_random_never_reach_past_the_pool() {
    let mut b = bench();
    let mut r = Random(0x2050_0186);
    let whole: Vec<_> = (0..4u64).map(|n| draw(&Kind { restart: n as usize % 2 * 5, seed: n + 20, ..kind(80, 48, if n < 2 { Sampling::Two } else { Sampling::TwoAcross }) })).collect();
    let want: Vec<_> = whole.iter().map(|d| soft(d).2).collect();
    let (mut accepted, mut decoded, mut kept) = (0, 0, None);
    for n in 0..20_000 {
        let k = r.below(4);
        let mut data = whole[k].clone();
        let scan = data.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap() + 14;
        for _ in 0..1 + r.below(4) { let at = if r.below(4) == 0 { r.below(data.len()) } else { r.below(scan) }; data[at] = match r.below(3) { 0 => r.next() as u8, 1 => data[at] ^ 1 << r.below(8), _ => 0xFF }; }
        if r.below(8) == 0 { data.truncate(r.below(data.len())); }
        // Now and then a whole picture is started first and kept: it comes right whatever the next one is.
        if r.below(3) == 0 { let whole_one = r.below(4); kept = b.start(&whole[whole_one]).ok().map(|number| (number, whole_one)); }
        let keep = kept.map_or(r.next() as u32, |(number, _)| number);
        let mut started = b.beside(keep, &data);
        if started == Err(Error::Unavailable) { b.e.now += serve::STUCK_NS; started = b.beside(keep, &data); }
        if let Some((number, k)) = kept.take() { assert!(apart(&b.take_number(number, 80, 48).unwrap(), &want[k]) <= 3); }
        if started.is_ok() { accepted += 1; decoded += b.take(80, 48).is_ok() as u32; }
        if n % 500 == 0 { b.e.now += serve::STUCK_NS; b.start(&whole[k]).unwrap(); assert!(apart(&b.take(80, 48).unwrap(), &want[k]) <= 3); }
    }
    println!("{accepted} accepted, {decoded} decoded, of 20000");
    assert!(accepted > 1000 && decoded > 500 && accepted < 20_000);
    assert!(unsafe { core::slice::from_raw_parts(b.pool.at.add(POOL_BYTES), 16) }.iter().all(|&v| v == MARK));
}
