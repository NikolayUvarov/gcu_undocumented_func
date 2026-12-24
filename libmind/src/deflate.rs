//! DEFLATE (RFC 1951) written, and a ZIP archive of such streams (259-APP-0290, for the documents `calc` saves). The
//! input comes a piece at a time; 32 KiB of it behind the place and at most a block of 65 535 bytes before it are held.
//! Each block goes out in the shortest of the three ways: with codes of its own, with the fixed ones, or as it is. No
//! system calls: host-tested in tests/deflate_host.rs. `inflate` and `zip` read what is written here.
use crate::zip::crc32_update;
use alloc::vec;
use alloc::vec::Vec;

const WINDOW: usize = 32 * 1024;
const BLOCK: usize = 65_535;
const HASHES: usize = 1 << 15;
const LONGEST: usize = 258;
// How many earlier places with the same three bytes are tried, and a match long enough to look no further.
const TRIED: usize = 48;
const ENOUGH: usize = 96;
const NONE: u32 = u32::MAX;
const LENGTH_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DISTANCE_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// A stream being compressed.
pub struct Deflate {
    // The window, and after `at` what is not compressed yet; `base`: the place of its first byte in the input.
    held: Vec<u8>,
    at: usize,
    base: u32,
    // The last place with a hash, and before each place the one with the same hash.
    last: Vec<u32>,
    before: Vec<u32>,
    // A literal, or a length and a distance (length << 16 | distance).
    tokens: Vec<u32>,
    bits: u64,
    count: u32,
}

impl Default for Deflate { fn default() -> Self { Self::new() } }

impl Deflate {
    pub fn new() -> Self { Self { held: Vec::new(), at: 0, base: 0, last: vec![NONE; HASHES], before: vec![NONE; WINDOW], tokens: Vec::new(), bits: 0, count: 0 } }

    /// More of the input, at most 4 GiB in all; what is compressed of it is put at the end of `out`.
    pub fn write(&mut self, mut data: &[u8], out: &mut Vec<u8>) {
        while !data.is_empty() {
            let (now, rest) = data.split_at(data.len().min(self.at + BLOCK - self.held.len()));
            self.held.extend_from_slice(now);
            data = rest;
            if self.held.len() - self.at == BLOCK { self.block(false, out); }
        }
    }

    pub fn finish(mut self, out: &mut Vec<u8>) {
        self.block(true, out);
        if self.count > 0 { out.push(self.bits as u8); }
    }

    fn put(&mut self, value: u32, bits: u32, out: &mut Vec<u8>) {
        self.bits |= (value as u64) << self.count;
        self.count += bits;
        while self.count >= 8 { out.push(self.bits as u8); self.bits >>= 8; self.count -= 8; }
    }

    fn hash(&self, at: usize) -> Option<usize> { self.held.get(at..at + 3).map(|three| ((three[0] as u32 | (three[1] as u32) << 8 | (three[2] as u32) << 16).wrapping_mul(0x9E37_79B1) >> 17) as usize) }
    fn enter(&mut self, at: usize) {
        let Some(hash) = self.hash(at) else { return };
        let place = self.base + at as u32;
        self.before[place as usize % WINDOW] = self.last[hash];
        self.last[hash] = place;
    }
    // The longest earlier text that goes on as this place does: its length and how far back it is.
    fn longest(&self, at: usize) -> (usize, usize) {
        let Some(hash) = self.hash(at) else { return (0, 0) };
        let (most, mut best) = ((self.held.len() - at).min(LONGEST), (0, 0));
        let mut place = self.last[hash];
        for _ in 0..TRIED {
            if place == NONE || place < self.base { break; }
            let from = (place - self.base) as usize;
            if from >= at || at - from > WINDOW { break; }
            if best.0 == 0 || self.held[from + best.0] == self.held[at + best.0] {
                let length = self.held[from..].iter().zip(&self.held[at..at + most]).take_while(|(a, b)| a == b).count();
                if length > best.0 { best = (length, at - from); if length >= most.min(ENOUGH) { break; } }
            }
            let next = self.before[place as usize % WINDOW];
            if next != NONE && next >= place { break; }
            place = next;
        }
        // Three bytes from far away cost more than they save.
        if best.0 < 3 || best.0 == 3 && best.1 > 4096 { (0, 0) } else { best }
    }

    // All that is held goes out as one block.
    fn block(&mut self, last: bool, out: &mut Vec<u8>) {
        let (from, end) = (self.at, self.held.len());
        self.tokens.clear();
        let mut at = from;
        let mut found = self.longest(at);
        while at < end {
            self.enter(at);
            if found.0 == 0 { self.tokens.push(self.held[at] as u32); at += 1; found = self.longest(at); continue; }
            // A longer one from the next place is worth a byte by itself.
            let next = if found.0 < ENOUGH { self.longest(at + 1) } else { (0, 0) };
            if next.0 > found.0 { self.tokens.push(self.held[at] as u32); at += 1; found = next; continue; }
            self.tokens.push((found.0 as u32) << 16 | found.1 as u32);
            for place in at + 1..at + found.0 { self.enter(place); }
            at += found.0;
            found = self.longest(at);
        }
        self.write_block(from, last, out);
        self.at = end;
        if self.at > 4 * WINDOW { let gone = self.at - WINDOW; self.held.drain(..gone); self.base += gone as u32; self.at -= gone; }
    }

    fn write_block(&mut self, from: usize, last: bool, out: &mut Vec<u8>) {
        let (mut letters, mut distances) = ([0u32; 286], [0u32; 30]);
        letters[256] = 1;
        let mut extra = 0u64;
        for &token in &self.tokens {
            if token < 256 { letters[token as usize] += 1; continue; }
            let (length, distance) = (length_code(token >> 16), distance_code(token & 0xFFFF));
            letters[257 + length] += 1;
            distances[distance] += 1;
            extra += LENGTH_EXTRA[length] as u64 + DISTANCE_EXTRA[distance] as u64;
        }
        let (letter_sizes, distance_sizes) = (sizes(&letters, 15), sizes(&distances, 15));
        // How long the codes are, themselves in a code: runs of the same length in one symbol.
        let used = |sizes: &[u8], least: usize| sizes.iter().rposition(|&size| size > 0).map_or(least, |at| (at + 1).max(least));
        let (letters_used, distances_used) = (used(&letter_sizes, 257), used(&distance_sizes, 1));
        let runs = runs(&[&letter_sizes[..letters_used], &distance_sizes[..distances_used]].concat());
        let mut of_sizes = [0u32; 19];
        for run in &runs { of_sizes[run.0 as usize] += 1; }
        let size_sizes = sizes(&of_sizes, 7);
        let sizes_used = ORDER.iter().rposition(|&at| size_sizes[at] > 0).map_or(4, |at| (at + 1).max(4));

        let total = |counts: &[u32], sizes: &[u8]| counts.iter().zip(sizes).map(|(&count, &size)| count as u64 * size as u64).sum::<u64>();
        let own = 14 + 3 * sizes_used as u64 + total(&of_sizes, &size_sizes) + runs.iter().map(|run| run.2 as u64).sum::<u64>() + total(&letters, &letter_sizes) + total(&distances, &distance_sizes) + extra;
        let (fixed_letters, fixed_distances) = (fixed_letters(), [5u8; 30]);
        let fixed = total(&letters, &fixed_letters) + total(&distances, &fixed_distances) + extra;
        let plain = 8 * (self.held.len() - from) as u64 + 32 + 7;

        self.put(last as u32, 1, out);
        if plain < own.min(fixed) {
            self.put(0, 2, out);
            if self.count > 0 { self.put(0, 8 - self.count, out); }
            let length = (self.held.len() - from) as u16;
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(&(!length).to_le_bytes());
            out.extend_from_slice(&self.held[from..]);
            return;
        }
        if own < fixed {
            self.put(2, 2, out);
            self.put(letters_used as u32 - 257, 5, out);
            self.put(distances_used as u32 - 1, 5, out);
            self.put(sizes_used as u32 - 4, 4, out);
            for &at in &ORDER[..sizes_used] { self.put(size_sizes[at] as u32, 3, out); }
            let codes = codes(&size_sizes);
            for (symbol, value, bits) in runs { self.put(codes[symbol as usize], size_sizes[symbol as usize] as u32, out); self.put(value as u32, bits as u32, out); }
            self.write_tokens(&letter_sizes, &distance_sizes, out);
        } else {
            self.put(1, 2, out);
            self.write_tokens(&fixed_letters[..286], &fixed_distances, out);
        }
    }

    fn write_tokens(&mut self, letter_sizes: &[u8], distance_sizes: &[u8], out: &mut Vec<u8>) {
        let (letters, distances) = (codes(letter_sizes), codes(distance_sizes));
        let tokens = core::mem::take(&mut self.tokens);
        for &token in &tokens {
            if token < 256 { self.put(letters[token as usize], letter_sizes[token as usize] as u32, out); continue; }
            let (length, distance) = (token >> 16, token & 0xFFFF);
            let code = length_code(length);
            self.put(letters[257 + code], letter_sizes[257 + code] as u32, out);
            self.put(length - LENGTH_BASE[code] as u32, LENGTH_EXTRA[code] as u32, out);
            let code = distance_code(distance);
            self.put(distances[code], distance_sizes[code] as u32, out);
            self.put(distance - DISTANCE_BASE[code] as u32, DISTANCE_EXTRA[code] as u32, out);
        }
        self.put(letters[256], letter_sizes[256] as u32, out);
        self.tokens = tokens;
    }
}

fn length_code(length: u32) -> usize { LENGTH_BASE.partition_point(|&base| base as u32 <= length) - 1 }
fn distance_code(distance: u32) -> usize { DISTANCE_BASE.partition_point(|&base| base as u32 <= distance) - 1 }
// The fixed code has two letters more than are ever used: its codes count them.
fn fixed_letters() -> [u8; 288] { core::array::from_fn(|at| match at { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }) }

// How long each symbol's code is, at most `most` bits, by how often it comes (Huffman's lengths, the longest ones brought
// down to `most` by making others longer).
fn sizes<const N: usize>(counts: &[u32; N], most: usize) -> [u8; N] {
    let mut sizes = [0u8; N];
    let mut order: Vec<usize> = (0..N).filter(|&at| counts[at] > 0).collect();
    // A code of one symbol is one bit long (RFC 1951, 3.2.7), and none at all needs a symbol for some readers.
    if order.len() < 2 { sizes[order.first().copied().unwrap_or(0)] = 1; return sizes; }
    order.sort_by_key(|&at| counts[at]);
    // Two queues: the symbols and the pairs made, both from the rarest on; each pair points at the one it goes into.
    let leaves = order.len();
    let mut weights: Vec<u64> = order.iter().map(|&at| counts[at] as u64).collect();
    let mut into = vec![0usize; 2 * leaves - 1];
    let (mut leaf, mut pair) = (0, leaves);
    while weights.len() < 2 * leaves - 1 {
        let mut sum = 0;
        for _ in 0..2 {
            let least = if leaf < leaves && (pair >= weights.len() || weights[leaf] <= weights[pair]) { leaf += 1; leaf - 1 } else { pair += 1; pair - 1 };
            sum += weights[least];
            into[least] = weights.len();
        }
        weights.push(sum);
    }
    let mut depth = vec![0usize; 2 * leaves - 1];
    let mut of = [0usize; 64];
    for at in (0..2 * leaves - 2).rev() { depth[at] = depth[into[at]] + 1; if at < leaves { of[depth[at].min(most)] += 1; } }
    // Too many codes of the greatest length: one of them takes half of a shorter one's place, until all have room.
    let mut taken: usize = (1..=most).map(|size| of[size] << (most - size)).sum();
    while taken > 1 << most {
        of[most] -= 1;
        if let Some(size) = (1..most).rev().find(|&size| of[size] > 0) { of[size] -= 1; of[size + 1] += 2; }
        taken -= 1;
    }
    let mut symbols = order.iter();
    for size in (1..=most).rev() { for &symbol in symbols.by_ref().take(of[size]) { sizes[symbol] = size as u8; } }
    sizes
}

// The codes of these lengths, their first bit lowest as they are written.
fn codes(sizes: &[u8]) -> Vec<u32> {
    let mut next = [0u32; 16];
    for size in 1..16 { next[size] = (next[size - 1] + if size > 1 { sizes.iter().filter(|&&of| of as usize == size - 1).count() as u32 } else { 0 }) << 1; }
    sizes.iter().map(|&size| { if size == 0 { return 0; } let code = next[size as usize]; next[size as usize] += 1; code.reverse_bits() >> (32 - size as u32) }).collect()
}

// Lengths as symbols: 0 to 15 themselves, 16 the last one 3 to 6 times more, 17 and 18 a run of 3 to 10 or 11 to 138 zeros;
// each with what follows it and in how many bits.
fn runs(sizes: &[u8]) -> Vec<(u8, u8, u8)> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at < sizes.len() {
        let size = sizes[at];
        let mut run = sizes[at..].iter().take_while(|&&other| other == size).count();
        at += run;
        if size > 0 { out.push((size, 0, 0)); run -= 1; }
        while run >= 3 {
            let (symbol, least, most, bits) = if size > 0 { (16, 3, 6, 2) } else if run > 10 { (18, 11, 138, 7) } else { (17, 3, 10, 3) };
            let now = run.min(most);
            out.push((symbol, (now - least) as u8, bits));
            run -= now;
        }
        for _ in 0..run { out.push((size, 0, 0)); }
    }
    out
}

/// A ZIP archive being made in memory: files one after another, each deflated or stored. Under 4 GiB and 65 535 files.
pub struct Archive { out: Vec<u8>, directory: Vec<u8>, files: u16, open: Option<Open>, stamp: [u8; 4] }
struct Open { header: usize, packing: Option<Deflate>, crc: u32, size: u32, name: alloc::string::String }

impl Archive {
    /// `when`: the date (year, month, day) and the seconds of the day its files are given; none: 1 January 1980, the first
    /// one there is.
    pub fn new(when: Option<((u32, u32, u32), u32)>) -> Self {
        let ((year, month, day), seconds) = when.filter(|((year, ..), _)| (1980..2108).contains(year)).unwrap_or(((1980, 1, 1), 0));
        let time = (seconds / 3600) << 11 | (seconds / 60 % 60) << 5 | seconds % 60 / 2;
        let date = (year - 1980) << 9 | month << 5 | day;
        let mut stamp = [0; 4];
        stamp[..2].copy_from_slice(&(time as u16).to_le_bytes());
        stamp[2..].copy_from_slice(&(date as u16).to_le_bytes());
        Self { out: Vec::new(), directory: Vec::new(), files: 0, open: None, stamp }
    }

    /// The file `name` begins, and the one before it ends. `packed`: it is deflated.
    pub fn file(&mut self, name: &str, packed: bool) {
        self.end();
        let header = self.out.len();
        self.out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        let common = self.common(name, packed);
        self.out.extend_from_slice(&common);
        self.out.extend_from_slice(name.as_bytes());
        self.open = Some(Open { header, packing: packed.then(Deflate::new), crc: 0, size: 0, name: name.into() });
    }
    // The part both headers have, sizes and sum still 0: from the version needed to the extra field's length.
    fn common(&self, name: &str, packed: bool) -> [u8; 26] {
        let mut common = [0; 26];
        common[0] = 20;
        if !name.is_ascii() { common[3] = 8; }
        if packed { common[4] = 8; }
        common[6..10].copy_from_slice(&self.stamp);
        common[22..24].copy_from_slice(&(name.len() as u16).to_le_bytes());
        common
    }

    /// More of the file begun last.
    pub fn write(&mut self, data: &[u8]) {
        let Some(open) = &mut self.open else { return };
        open.crc = crc32_update(open.crc, data);
        open.size += data.len() as u32;
        match &mut open.packing { Some(packing) => packing.write(data, &mut self.out), None => self.out.extend_from_slice(data) }
    }

    fn end(&mut self) {
        let Some(open) = self.open.take() else { return };
        let packed = open.packing.is_some();
        if let Some(packing) = open.packing { packing.finish(&mut self.out); }
        let size = (self.out.len() - open.header - 30 - open.name.len()) as u32;
        let mut sums = [0; 12];
        for (at, value) in [open.crc, size, open.size].into_iter().enumerate() { sums[4 * at..4 * at + 4].copy_from_slice(&value.to_le_bytes()); }
        self.out[open.header + 14..open.header + 26].copy_from_slice(&sums);
        let mut common = self.common(&open.name, packed);
        common[10..22].copy_from_slice(&sums);
        self.directory.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        self.directory.extend_from_slice(&20u16.to_le_bytes());
        self.directory.extend_from_slice(&common);
        self.directory.extend_from_slice(&[0; 10]);
        self.directory.extend_from_slice(&(open.header as u32).to_le_bytes());
        self.directory.extend_from_slice(open.name.as_bytes());
        self.files += 1;
    }

    /// The whole archive.
    pub fn finish(mut self) -> Vec<u8> {
        self.end();
        let at = self.out.len() as u32;
        self.out.extend_from_slice(&self.directory);
        self.out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        self.out.extend_from_slice(&[0; 4]);
        for _ in 0..2 { self.out.extend_from_slice(&self.files.to_le_bytes()); }
        self.out.extend_from_slice(&(self.directory.len() as u32).to_le_bytes());
        self.out.extend_from_slice(&at.to_le_bytes());
        self.out.extend_from_slice(&[0; 2]);
        self.out
    }
}

impl core::fmt::Write for Archive { fn write_str(&mut self, text: &str) -> core::fmt::Result { self.write(text.as_bytes()); Ok(()) } }
