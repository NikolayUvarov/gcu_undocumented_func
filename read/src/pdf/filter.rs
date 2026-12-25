//! How the streams of a PDF file are packed (ISO 32000-1, 7.4), one way within another. What a picture is packed in stays as
//! it is: JPEG and the like are told, and unpacked by who draws them.
use super::file::File;
use super::value::{blank, Dict, Stream, Value};
use alloc::vec::Vec;

/// Ways within ways.
const DEEPEST: usize = 16;

/// The ways of packing that only pictures have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Jpeg, Jpeg2000, Fax, Jbig2, /** Only where a picture is asked for: it is unpacked row by row. */ Flate }

#[derive(Default)]
pub struct Unpacked { pub data: Vec<u8>, /** What the data are still packed in, and what is said of it. */ pub left: Option<(Kind, Dict)>, /** Whether nothing was damaged or left out. */ pub whole: bool }

pub fn unpacked(file: &File, stream: &Stream, most: usize) -> Unpacked { of(file, stream, most, false) }

/// A picture's data: the last way stays as it is if rows can be read from it.
pub fn picture(file: &File, stream: &Stream, most: usize) -> Unpacked { of(file, stream, most, true) }

fn of(file: &File, stream: &Stream, most: usize, picture: bool) -> Unpacked {
    let either = |long: &str, short: &str| { let value = file.get(&stream.dict, long); if value.is_null() { file.get(&stream.dict, short) } else { value } };
    let many = |value: Value| match value { Value::List(list) => list.iter().map(|one| file.value(one)).collect(), Value::Null => Vec::new(), one => alloc::vec![one] };
    let (ways, said) = (many(either("Filter", "F")), many(either("DecodeParms", "DP")));
    apply(file, file.raw(stream), &ways, &said, most, picture)
}

/// The same of a picture within what a page is drawn by, whose names may be short ones.
pub fn apply(file: &File, data: Vec<u8>, ways: &[Value], said: &[Value], most: usize, picture: bool) -> Unpacked {
    let mut out = Unpacked { data, left: None, whole: true };
    for (i, way) in ways.iter().take(DEEPEST).enumerate() {
        let said = said.get(i).and_then(Value::dict).cloned().unwrap_or_default();
        let (data, whole) = match way.name().unwrap_or(b"") {
            b"FlateDecode" | b"Fl" if picture && i + 1 == ways.len() => { out.left = Some((Kind::Flate, said)); return out; }
            b"FlateDecode" | b"Fl" => { let (data, whole) = flate(&out.data, more(file, &said, most)); (foretold(file, data, &said), whole) }
            b"LZWDecode" | b"LZW" => { let (data, whole) = lzw(&out.data, file.get(&said, "EarlyChange").whole() != Some(0), more(file, &said, most)); (foretold(file, data, &said), whole) }
            b"ASCIIHexDecode" | b"AHx" => (hexadecimal(&out.data), true),
            b"ASCII85Decode" | b"A85" => base85(&out.data),
            b"RunLengthDecode" | b"RL" => runs(&out.data, most),
            b"Crypt" => continue,
            name => {
                out.left = match name { b"DCTDecode" | b"DCT" => Some(Kind::Jpeg), b"JPXDecode" => Some(Kind::Jpeg2000), b"CCITTFaxDecode" | b"CCF" => Some(Kind::Fax), b"JBIG2Decode" => Some(Kind::Jbig2), _ => { out.whole = false; out.data.clear(); None } }.map(|kind| (kind, said));
                return out;
            }
        };
        out.data = data;
        out.whole &= whole;
    }
    out.data.truncate(most);
    out
}

// A byte more for each row of a picture foretold row by row.
fn more(file: &File, said: &Dict, most: usize) -> usize { if file.get(said, "Predictor").whole().unwrap_or(1) >= 10 { most.saturating_add(most / row(file, said).0 + 1) } else { most } }

// Bytes in a row, and bytes in a pixel, by what is said of a packed stream.
fn row(file: &File, said: &Dict) -> (usize, usize, usize, usize) {
    let of = |name: &str, own: usize, most: usize| file.get(said, name).count().unwrap_or(own).clamp(1, most);
    let (colours, bits, columns) = (of("Colors", 1, 32), of("BitsPerComponent", 8, 16), of("Columns", 1, 1 << 20));
    ((colours * bits * columns).div_ceil(8), (colours * bits).div_ceil(8), colours, bits)
}

fn flate(data: &[u8], most: usize) -> (Vec<u8>, bool) {
    let mut out = Vec::new();
    let whole = unflate(data, &mut |piece| { let room = most - out.len(); out.extend_from_slice(&piece[..piece.len().min(room)]); out.len() < most });
    (out, whole)
}

// Hands over what comes out; whether nothing was damaged.
fn unflate(data: &[u8], take: &mut dyn FnMut(&[u8]) -> bool) -> bool {
    // Some writers leave a line's end before the data.
    let from = data.iter().take_while(|&&b| matches!(b, b'\r' | b'\n')).count();
    let some = core::cell::Cell::new(false);
    let mut take = |piece: &[u8]| { some.set(some.get() || !piece.is_empty()); take(piece) };
    let mut whole = mind::inflate::zlib(&data[from..], &mut take);
    if !some.get() && whole.is_err() && from > 0 { whole = mind::inflate::zlib(data, &mut take); }
    // One whose first two bytes are wrong.
    if !some.get() && whole.is_err() && data.len() > from + 2 { whole = mind::inflate::inflate(&data[from + 2..], &mut take); }
    // A checksum that is missing or does not match changes nothing of what came out.
    whole.is_ok() || matches!(whole, Err(why) if why.starts_with("the checksum"))
}

fn lzw(data: &[u8], early: bool, most: usize) -> (Vec<u8>, bool) {
    const CLEAR: usize = 256;
    const END: usize = 257;
    // Each code is a code before it and a byte; where it was last written out tells all of it.
    let mut codes: Vec<(usize, usize)> = Vec::with_capacity(4096);
    let mut out: Vec<u8> = Vec::new();
    let (mut bits, mut held, mut wide) = (0u32, 0, 9);
    let mut last: Option<(usize, usize)> = None;
    for &byte in data {
        bits = bits << 8 | byte as u32;
        held += 8;
        if held < wide { continue; }
        held -= wide;
        let code = (bits >> held) as usize & ((1 << wide) - 1);
        if code == END { return (out, true); }
        if code == CLEAR { codes.clear(); wide = 9; last = None; continue; }
        let from = out.len();
        match (code, last) {
            (0..=255, _) => out.push(code as u8),
            (_, Some((at, len))) if code == 258 + codes.len() => { for i in 0..len { out.push(out[at + i]); } out.push(out[at]); }
            _ => match codes.get(code - 258) { Some(&(at, len)) => for i in 0..len { out.push(out[at + i]); }, None => return (out, false) },
        }
        if let Some((at, len)) = last { if codes.len() < 4096 - 258 { codes.push((at, len + 1)); } }
        last = Some((from, out.len() - from));
        let next = 258 + codes.len() + early as usize;
        wide = if next < 512 { 9 } else if next < 1024 { 10 } else if next < 2048 { 11 } else { 12 };
        if out.len() >= most { return (out, false); }
    }
    (out, true)
}

fn hexadecimal(data: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = data.iter().take_while(|&&b| b != b'>').filter_map(|&b| (b as char).to_digit(16).map(|n| n as u8)).collect();
    digits.chunks(2).map(|two| two[0] << 4 | two.get(1).copied().unwrap_or(0)).collect()
}

fn base85(data: &[u8]) -> (Vec<u8>, bool) {
    let (mut out, mut four, mut count) = (Vec::with_capacity(data.len() / 5 * 4), 0u32, 0);
    let data = data.strip_prefix(b"<~").unwrap_or(data);
    let mut whole = true;
    for &byte in data {
        match byte {
            b'~' => break,
            b'z' if count == 0 => out.extend_from_slice(&[0; 4]),
            b'!'..=b'u' => {
                four = four.wrapping_mul(85).wrapping_add((byte - b'!') as u32);
                count += 1;
                if count == 5 { out.extend_from_slice(&four.to_be_bytes()); (four, count) = (0, 0); }
            }
            byte if blank(byte) => {}
            _ => whole = false,
        }
    }
    if count > 1 {
        for _ in count..5 { four = four.wrapping_mul(85).wrapping_add(84); }
        out.extend_from_slice(&four.to_be_bytes()[..count - 1]);
    }
    (out, whole)
}

fn runs(data: &[u8], most: usize) -> (Vec<u8>, bool) {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(&n) = data.get(at) {
        at += 1;
        match n {
            0..=127 => { let end = (at + n as usize + 1).min(data.len()); out.extend_from_slice(&data[at..end]); at = end; }
            128 => return (out, true),
            _ => { let Some(&byte) = data.get(at) else { return (out, false) }; at += 1; out.resize(out.len() + 257 - n as usize, byte); }
        }
        if out.len() >= most { return (out, false); }
    }
    (out, true)
}

// Undoes what was foretold of each byte from those beside and above it (the ways of PNG and of TIFF).
fn foretold(file: &File, data: Vec<u8>, said: &Dict) -> Vec<u8> {
    let mut told = Told::new(file, said);
    if told.way < 2 { return data; }
    let mut out = Vec::with_capacity(data.len());
    told.piece(&data, &mut |row| out.extend_from_slice(row));
    told.last(&mut |row| out.extend_from_slice(row));
    out
}

// Makes rows whole of which only what differs from their neighbours is written.
struct Told { way: i64, row: usize, pixel: usize, colours: usize, bits: usize, above: Vec<u8>, line: Vec<u8> }

impl Told {
    fn new(file: &File, said: &Dict) -> Self {
        let (row, pixel, colours, bits) = row(file, said);
        Self { way: file.get(said, "Predictor").whole().unwrap_or(1), row, pixel, colours, bits, above: alloc::vec![0; row], line: Vec::with_capacity(row + 1) }
    }

    fn piece(&mut self, mut data: &[u8], out: &mut dyn FnMut(&[u8])) {
        if self.way < 2 { out(data); return; }
        // Before each row is a byte that says how it was foretold.
        let whole = self.row + (self.way >= 10) as usize;
        while !data.is_empty() {
            let (own, more) = data.split_at((whole - self.line.len()).min(data.len()));
            self.line.extend_from_slice(own);
            data = more;
            if self.line.len() == whole { self.last(out); }
        }
    }

    fn last(&mut self, out: &mut dyn FnMut(&[u8])) {
        if self.line.is_empty() { return; }
        if self.way >= 10 {
            let (way, line) = (self.line[0], &mut self.line[1..]);
            let (above, pixel) = (&mut self.above[..line.len()], self.pixel);
            match way {
                1 => for i in pixel..line.len() { line[i] = line[i].wrapping_add(line[i - pixel]); },
                2 => for (own, up) in line.iter_mut().zip(above.iter()) { *own = own.wrapping_add(*up); },
                3 | 4 => for i in 0..line.len() {
                    let (left, up, corner) = (if i >= pixel { line[i - pixel] } else { 0 }, above[i], if i >= pixel { above[i - pixel] } else { 0 });
                    line[i] = line[i].wrapping_add(if way == 3 { ((left as u16 + up as u16) / 2) as u8 } else { nearest(left, up, corner) });
                },
                _ => {}
            }
            above.copy_from_slice(line);
            out(line);
        } else {
            self.beside();
            out(&self.line);
        }
        self.line.clear();
    }

    // TIFF's way: each colour from that of the dot before.
    fn beside(&mut self) {
        let (line, colours, bits) = (&mut self.line, self.colours, self.bits);
        match bits {
            8 => for i in colours..line.len() { line[i] = line[i].wrapping_add(line[i - colours]); },
            16 => for i in (2 * colours..line.len().saturating_sub(1)).step_by(2) {
                let sum = u16::from_be_bytes([line[i], line[i + 1]]).wrapping_add(u16::from_be_bytes([line[i - 2 * colours], line[i - 2 * colours + 1]]));
                line[i..i + 2].copy_from_slice(&sum.to_be_bytes());
            },
            1 | 2 | 4 => {
                let mask = (1u8 << bits) - 1;
                let mut before = [0u8; 32];
                for i in 0..line.len() * 8 / bits {
                    let (byte, shift) = (i * bits / 8, 8 - bits - i * bits % 8);
                    let now = (line[byte] >> shift & mask).wrapping_add(before[i % colours]) & mask;
                    before[i % colours] = now;
                    line[byte] = line[byte] & !(mask << shift) | now << shift;
                }
            }
            _ => {}
        }
    }
}

/// Unpacks a picture's last way, Flate, a row of `wide` bytes after another, for as long as `take` asks for more: so a large
/// picture is never in memory whole.
pub fn rows(file: &File, data: &[u8], said: &Dict, wide: usize, take: &mut dyn FnMut(&[u8]) -> bool) {
    let mut told = Told::new(file, said);
    let mut rows = Rows { held: Vec::with_capacity(wide), wide, more: true, take };
    unflate(data, &mut |piece| { told.piece(piece, &mut |row| rows.put(row)); rows.more });
    told.last(&mut |row| rows.put(row));
    if !rows.held.is_empty() && rows.more { (rows.take)(&rows.held); }
}

struct Rows<'a> { held: Vec<u8>, wide: usize, more: bool, take: &'a mut dyn FnMut(&[u8]) -> bool }

impl Rows<'_> {
    fn put(&mut self, mut data: &[u8]) {
        while self.more && !data.is_empty() {
            if self.held.is_empty() && data.len() >= self.wide { let (own, rest) = data.split_at(self.wide); self.more = (self.take)(own); data = rest; continue; }
            let (own, rest) = data.split_at((self.wide - self.held.len()).min(data.len()));
            self.held.extend_from_slice(own);
            data = rest;
            if self.held.len() == self.wide { self.more = (self.take)(&self.held); self.held.clear(); }
        }
    }
}

fn nearest(a: u8, b: u8, c: u8) -> u8 {
    let guess = a as i32 + b as i32 - c as i32;
    let far = |n: u8| (guess - n as i32).abs();
    if far(a) <= far(b) && far(a) <= far(c) { a } else if far(b) <= far(c) { b } else { c }
}
