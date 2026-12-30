//! Host tests of progressive JPEGs (libmind/src/jpegdec.rs, 266-APP-0277). The same coefficients are written here as a
//! baseline picture and as progressive ones of random scans, and both must decode to the same pixels; so must Pillow's
//! progressive files and their baseline twins (tests/data/images/make.py). Damaged files are refused without a panic.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;

type Pixels = (usize, usize, Vec<u32>);

fn read(decode: impl Fn(&mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), &'static str>) -> Result<Pixels, &'static str> {
    let mut pixels = Vec::new();
    let (w, h) = decode(&mut |y, row| { assert_eq!(y * row.len(), pixels.len(), "rows in order"); pixels.extend_from_slice(row); })?;
    assert_eq!(pixels.len(), w * h);
    Ok((w, h, pixels))
}
fn baseline(data: &[u8]) -> Result<Pixels, &'static str> { read(|row| jpegdec::decode(data, 4096, row)) }
fn progressive(data: &[u8]) -> Result<Pixels, &'static str> { read(|row| jpegdec::progressive(data, 4096, row)) }

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 >> 11 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    fn within(&mut self, from: i32, to: i32) -> i32 { from + self.below((to - from + 1) as usize) as i32 }
}

// Coded data: bits, most significant first, a zero byte after each 0xFF.
#[derive(Default)]
struct Coded { bytes: Vec<u8>, held: u32, bits: u32 }
impl Coded {
    fn put(&mut self, value: u32, n: u32) {
        for i in (0..n).rev() {
            (self.held, self.bits) = (self.held << 1 | (value >> i & 1), self.bits + 1);
            if self.bits == 8 { self.bytes.push(self.held as u8); if self.held == 0xFF { self.bytes.push(0); } (self.held, self.bits) = (0, 0); }
        }
    }
    fn flush(&mut self) { while self.bits > 0 { self.put(1, 1); } }
    // A value's size and bits as JPEG signs it; the size goes into a symbol before it.
    fn signed(&mut self, v: i32) { let size = size(v); self.put((if v < 0 { v + (1 << size) - 1 } else { v }) as u32, size); }
    fn dc(&mut self, difference: i32) { self.put(size(difference), 4); self.signed(difference); }
}
fn size(v: i32) -> u32 { 32 - v.unsigned_abs().leading_zeros() }

// A picture's coefficients in zigzag order, whole MCUs of blocks for each component.
struct Picture { width: usize, height: usize, factors: Vec<(usize, usize)>, blocks: Vec<Vec<[i32; 64]>>, steps: [u8; 64], interval: usize }

// The scans of a component's coefficients: its number, the first and the last of them, the bits missing before and after.
#[derive(Clone, Debug)]
struct Scan { components: Vec<usize>, first: usize, last: usize, high: u8, low: u8 }

impl Picture {
    fn random(random: &mut Random) -> Self {
        let (width, height) = (1 + random.below(90), 1 + random.below(70));
        let factors = match random.below(7) { 0 => vec![(1, 1)], 1 => vec![(2, 2)], 2 => vec![(1, 1); 3], 3 => vec![(2, 1), (1, 1), (1, 1)], 4 => vec![(1, 2), (1, 1), (1, 1)], 5 => vec![(2, 2), (2, 1), (1, 2)], _ => vec![(2, 2), (1, 1), (1, 1)] };
        let mut picture = Self { width, height, factors, blocks: Vec::new(), steps: core::array::from_fn(|_| 1 + random.below(12) as u8), interval: random.below(2) * (1 + random.below(20)) };
        let (across, down) = picture.mcus();
        for &(h, v) in &picture.factors.clone() {
            // From nearly empty blocks, whose ends run together, to full ones.
            let (rare, large) = (1 + random.below(40), 1 + random.below(9) as u32);
            let mut mean = 0;
            picture.blocks.push((0..across * h * down * v).map(|_| {
                mean = (mean + random.within(-40, 40)).clamp(-150, 150);
                let empty = random.below(3) == 0;
                core::array::from_fn(|k| if k == 0 { mean } else if empty || random.below(rare) > 0 { 0 } else { let most = 1 << random.below(large as usize + 1); random.within(-most, most) })
            }).collect());
        }
        picture
    }
    fn largest(&self) -> (usize, usize) { if self.factors.len() == 1 { return self.factors[0]; } (self.factors.iter().map(|f| f.0).max().unwrap(), self.factors.iter().map(|f| f.1).max().unwrap()) }
    fn mcus(&self) -> (usize, usize) { let (h, v) = self.largest(); (self.width.div_ceil(h * 8), self.height.div_ceil(v * 8)) }

    // The MCUs of a scan, each the blocks in it by component and number.
    fn order(&self, components: &[usize]) -> Vec<Vec<(usize, usize)>> {
        let ((hmax, vmax), (across, down)) = (self.largest(), self.mcus());
        if let [i] = *components {
            let (h, v) = self.factors[i];
            let (wide, high) = ((self.width * h).div_ceil(hmax * 8), (self.height * v).div_ceil(vmax * 8));
            return (0..wide * high).map(|n| vec![(i, n / wide * across * h + n % wide)]).collect();
        }
        (0..across * down).map(|n| components.iter().flat_map(|&i| {
            let (h, v) = self.factors[i];
            (0..h * v).map(move |b| (i, (n / across * v + b / h) * across * h + n % across * h + b % h))
        }).collect()).collect()
    }

    // The file: baseline for no scans, else those. The codes of the means' sizes have 4 bits, the others' symbols 8.
    fn file(&self, scans: &[Scan], longest: u32) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        let segment = |out: &mut Vec<u8>, marker: u8, body: &[u8]| { out.extend([0xFF, marker]); out.extend((body.len() as u16 + 2).to_be_bytes()); out.extend(body); };
        segment(&mut out, 0xDB, &[&[0][..], &self.steps].concat());
        let mut frame = vec![8];
        for side in [self.height, self.width] { frame.extend((side as u16).to_be_bytes()); }
        frame.push(self.factors.len() as u8);
        for (i, &(h, v)) in self.factors.iter().enumerate() { frame.extend([i as u8 + 1, (h << 4 | v) as u8, 0]); }
        segment(&mut out, if scans.is_empty() { 0xC0 } else { 0xC2 }, &frame);
        let table = |class: u8, bits: usize, symbols: core::ops::Range<u8>| { let mut body = vec![class << 4]; body.extend((1..=16).map(|n| if n == bits { symbols.len() as u8 } else { 0 })); body.extend(symbols); body };
        segment(&mut out, 0xC4, &table(0, 4, 0..12));
        segment(&mut out, 0xC4, &table(1, 8, 0..255));
        if self.interval > 0 { segment(&mut out, 0xDD, &(self.interval as u16).to_be_bytes()); }
        let whole = [Scan { components: (0..self.factors.len()).collect(), first: 0, last: 63, high: 0, low: 0 }];
        for scan in if scans.is_empty() { &whole[..] } else { scans } {
            let mut header = vec![scan.components.len() as u8];
            for &i in &scan.components { header.extend([i as u8 + 1, 0]); }
            header.extend([scan.first as u8, scan.last as u8, scan.high << 4 | scan.low]);
            segment(&mut out, 0xDA, &header);
            out.extend(self.scan(scan, scans.is_empty(), longest));
        }
        out.extend([0xFF, 0xD9]);
        out
    }

    fn scan(&self, scan: &Scan, whole: bool, longest: u32) -> Vec<u8> {
        let (mut out, mut last, mut run) = (Coded::default(), vec![0; self.factors.len()], Ends { longest, blocks: 0, bits: Vec::new() });
        for (n, mcu) in self.order(&scan.components).into_iter().enumerate() {
            if self.interval > 0 && n > 0 && n % self.interval == 0 {
                run.put(&mut out);
                out.flush();
                out.bytes.extend([0xFF, 0xD0 + ((n / self.interval - 1) % 8) as u8]);
                last.fill(0);
            }
            for (i, b) in mcu {
                let block = &self.blocks[i][b];
                if scan.first == 0 {
                    if scan.high > 0 { out.put((block[0] >> scan.low & 1) as u32, 1); continue; }
                    let mean = block[0] >> scan.low;
                    out.dc(mean - last[i]);
                    last[i] = mean;
                    if !whole { continue; }
                }
                let known = |k: usize| block[k].abs() >> scan.low;
                let (mut zeros, mut again) = (0, Vec::new());
                // The last coefficient that is new in this scan: runs of 16 zeros are written only before it.
                let end = (scan.first.max(1)..=scan.last).rev().find(|&k| if scan.high > 0 { known(k) == 1 } else { known(k) > 0 }).unwrap_or(0);
                for k in scan.first.max(1)..=scan.last {
                    if known(k) == 0 { zeros += 1; continue; }
                    while zeros > 15 && k <= end { run.put(&mut out); out.put(0xF0, 8); for bit in again.drain(..) { out.put(bit, 1); } zeros -= 16; }
                    if scan.high > 0 && known(k) > 1 { again.push(known(k) as u32 & 1); continue; }
                    run.put(&mut out);
                    let value = known(k) * block[k].signum();
                    out.put(zeros << 4 | size(value), 8);
                    if scan.high > 0 { out.put((value > 0) as u32, 1); } else { out.signed(value); }
                    for bit in again.drain(..) { out.put(bit, 1); }
                    zeros = 0;
                }
                if zeros > 0 || !again.is_empty() {
                    if whole { out.put(0, 8); } else { run.blocks += 1; run.bits.append(&mut again); if run.blocks == run.longest { run.put(&mut out); } }
                }
            }
        }
        run.put(&mut out);
        out.flush();
        out.bytes
    }
}

// Blocks that end with nothing new, and the bits of what is known in them.
struct Ends { longest: u32, blocks: u32, bits: Vec<u32> }
impl Ends {
    fn put(&mut self, out: &mut Coded) {
        if self.blocks == 0 { return; }
        let n = size(self.blocks as i32) - 1;
        out.put(n << 4, 8);
        out.put(self.blocks - (1 << n), n);
        for bit in self.bits.drain(..) { out.put(bit, 1); }
        self.blocks = 0;
    }
}

// Scans that give every coefficient, in a random order that T.81 allows.
fn script(random: &mut Random, components: usize) -> Vec<Scan> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..components { if groups.is_empty() || random.below(3) == 0 { groups.push(vec![i]); } else { groups.last_mut().unwrap().push(i); } }
    let mut scans = Vec::new();
    // Each list in its order: the further bits of the means and of each band of the other coefficients.
    let mut lists: Vec<Vec<Scan>> = Vec::new();
    for components in groups {
        let low = random.below(4) as u8;
        scans.push(Scan { components: components.clone(), first: 0, last: 0, high: 0, low });
        lists.push((0..low).rev().map(|low| Scan { components: components.clone(), first: 0, last: 0, high: low + 1, low }).collect());
    }
    for i in 0..components {
        let (mut first, same) = (1, (random.below(2) == 0).then(|| random.below(4) as u8));
        let mut firsts = Vec::new();
        while first < 64 {
            let last = if random.below(3) == 0 { 63 } else { random.within(first as i32, 63) as usize };
            let low = same.unwrap_or(random.below(5) as u8);
            let mut list = vec![Scan { components: vec![i], first, last, high: 0, low }];
            if same.is_none() { list.extend((0..low).rev().map(|low| Scan { components: vec![i], first, last, high: low + 1, low })); lists.push(list); } else { firsts.append(&mut list); }
            first = last + 1;
        }
        // Bands that miss as many bits get them together.
        if let Some(low) = same { firsts.extend((0..low).rev().map(|low| Scan { components: vec![i], first: 1, last: 63, high: low + 1, low })); lists.push(firsts); }
    }
    while lists.iter().any(|list| !list.is_empty()) { let at = random.below(lists.len()); if !lists[at].is_empty() { scans.push(lists[at].remove(0)); } }
    scans
}

#[test]
fn scans_of_every_kind_give_the_baseline_pictures_pixels() {
    let mut random = Random(0x266_0277);
    let (mut most, mut restarts) = (0, 0);
    for n in 0..600 {
        let picture = Picture::random(&mut random);
        let scans = script(&mut random, picture.factors.len());
        let longest = [1, 5, 0x7FFF][random.below(3)];
        let (plain, file) = (picture.file(&[], 1), picture.file(&scans, longest));
        let wanted = baseline(&plain).unwrap();
        assert_eq!((wanted.0, wanted.1), (picture.width, picture.height));
        assert!(progressive(&file).as_ref() == Ok(&wanted), "{n}: {} by {}, {:?}, {:?}, {scans:?}", picture.width, picture.height, picture.factors, progressive(&file).err());
        // Without the mark of its end it is whole all the same; without its last scan it is not.
        assert!(progressive(&file[..file.len() - 2]).as_ref() == Ok(&wanted));
        let cut = picture.file(&scans[..scans.len() - 1], longest);
        assert_eq!(progressive(&cut[..cut.len() - 2]).err(), Some(jpegdec::CUT_SHORT));
        (most, restarts) = (most.max(scans.len()), restarts + (picture.interval > 0) as usize);
    }
    assert!(most > 40 && restarts > 200, "{most} scans, {restarts} with restarts");
}

fn file(name: &str) -> Vec<u8> { std::fs::read(format!("tests/data/images/{name}")).unwrap() }

#[test]
fn files_of_libjpeg_decode_as_their_baseline_twins() {
    for (name, twin) in [("eighth420.jpg", "whole420.jpg"), ("eighth444.jpg", "whole444.jpg"), ("eighthgrey.jpg", "wholegrey.jpg"), ("progressive.jpg", "plain.jpg"), ("halvesprog.jpg", "halves.jpg")] {
        assert_eq!(baseline(&file(name)).err(), Some(jpegdec::PROGRESSIVE));
        assert!(progressive(&file(name)).unwrap() == baseline(&file(twin)).unwrap(), "{name}");
        assert_eq!(progressive(&file(twin)).err(), Some("a JPEG that is not progressive"));
    }
}

#[test]
fn what_is_no_whole_picture_is_refused() {
    let data = file("eighth420.jpg");
    assert_eq!(jpegdec::progressive(&data, 202, &mut |_, _| {}).err(), Some("too large a JPEG"));
    assert_eq!(progressive(b"\x89PNG....").err(), Some("not a JPEG"));
    // Cut anywhere but before the mark of its end.
    for cut in 0..data.len() - 2 { assert!(progressive(&data[..cut]).is_err(), "{cut}"); }
    let mut random = Random(7);
    let picture = loop { let picture = Picture::random(&mut random); if picture.factors.len() == 3 { break picture; } };
    let scan = |components: &[usize], first, last, high, low| Scan { components: components.into(), first, last, high, low };
    let refused = |scans: &[Scan]| progressive(&picture.file(scans, 1)).err();
    let all = [0, 1, 2];
    // The means alone are a picture, as T.81 has it; without one component's they are none.
    assert_eq!(refused(&[scan(&all, 0, 0, 0, 0)]), None);
    assert_eq!(refused(&[scan(&[0, 1], 0, 0, 0, 0)]), Some("a JPEG without a scan"));
    for scans in [
        vec![scan(&all, 0, 0, 0, 0), scan(&all, 0, 0, 0, 0)], vec![scan(&all, 0, 0, 1, 0)], vec![scan(&all, 0, 0, 0, 2), scan(&all, 0, 0, 2, 0)],
        vec![scan(&all, 0, 0, 0, 0), scan(&[0], 1, 63, 0, 2), scan(&[0], 1, 63, 1, 0)], vec![scan(&[0, 0], 0, 0, 0, 0)],
    ] { assert_eq!(refused(&scans), Some("a JPEG of scans out of order"), "{scans:?}"); }
    for scans in [vec![scan(&all, 0, 5, 0, 0)], vec![scan(&all, 1, 5, 0, 0)], vec![scan(&[0], 9, 5, 0, 0)], vec![scan(&[0], 1, 64, 0, 0)], vec![scan(&[0], 0, 0, 0, 14)], vec![scan(&[], 0, 0, 0, 0)]] {
        // The file's writer would fail on these, so the header alone is changed.
        let mut data = picture.file(&[scan(&scans[0].components, 0, 0, 0, 0)], 1);
        let at = data.windows(2).position(|two| two == [0xFF, 0xDA]).unwrap() + 5 + 2 * scans[0].components.len();
        data[at..at + 3].copy_from_slice(&[scans[0].first as u8, scans[0].last as u8, scans[0].low]);
        assert_eq!(progressive(&data).err(), Some("a bad scan header"), "{scans:?}");
    }
    // Each further scan costs a pass over the picture.
    let many: Vec<Scan> = core::iter::once(scan(&all, 0, 0, 0, 0)).chain((0..all.len()).flat_map(|i| (1..64).map(move |k| Scan { components: vec![i], first: k, last: k, high: 0, low: 0 }))).collect();
    assert_eq!((refused(&many[..100]), refused(&many[..101])), (None, Some("a JPEG of too many scans")));
}

/// Seeded: progressive files with bytes changed, put in or taken out never panic, and what decodes keeps its size. A run is
/// evidence of the inputs it made, not a proof (MC-12.2). MIND_FUZZ_SEED and MIND_FUZZ_ITERATIONS override the fixed ones.
#[test]
fn mutated_files_never_panic() {
    let set = |name: &str, usual: u64| std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(usual);
    let mut random = Random(set("MIND_FUZZ_SEED", 266_0277) | 1);
    let (mut decoded, mut refused) = (0, 0);
    let mut originals = vec![file("eighth420.jpg"), file("eighth444.jpg"), file("eighthgrey.jpg"), file("progressive.jpg")];
    for _ in 0..12 { let picture = Picture::random(&mut random); let scans = script(&mut random, picture.factors.len()); originals.push(picture.file(&scans, 0x7FFF)); }
    for n in 0..set("MIND_FUZZ_ITERATIONS", 4000) as usize {
        let mut data = originals[n % originals.len()].clone();
        for _ in 0..1 + random.below(5) {
            let at = random.below(data.len());
            match random.below(5) { 0 => data[at] ^= 1 << random.below(8), 1 => data[at] = random.next() as u8, 2 => data.truncate(at.max(4)), 3 => data.insert(at, random.next() as u8), _ => { if data.len() > 4 { data.remove(at); } } }
        }
        let mut rows = 0;
        match jpegdec::progressive(&data, 256, &mut |y, row| { assert!(y == rows && row.len() <= 256); rows += 1; }) {
            Ok((w, h)) => { decoded += 1; assert!(w <= 256 && h == rows); }
            Err(_) => refused += 1,
        }
        let _ = jpegdec::preview(&data, 256, &mut |_, _| {});
    }
    assert!(decoded > 100 && refused > 100, "{decoded} decoded, {refused} refused");
}
