//! Type 1 fonts as PDF files bring them (Adobe Type 1 Font Format, 1990): the plain part with the encoding, the part
//! enciphered with keys that everyone knows, and the programs that draw the glyphs. What a font says in PostScript is
//! looked for by its words and is not run.
use super::value::{Reader, Token};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::opentype::{Pen, UNIT};

const MOST_STEPS: usize = 1 << 18;
const DEEPEST: usize = 10;
const MOST_GLYPHS: usize = 1 << 16;

pub struct Type1 {
    pub matrix: [f64; 6],
    /// The names of the codes the font gives itself; `None`: the standard ones.
    pub encoding: Option<Vec<Option<Rc<[u8]>>>>,
    glyphs: Vec<Vec<u8>>,
    names: BTreeMap<Rc<[u8]>, usize>,
    parts: Vec<Vec<u8>>,
}

fn opened(data: &[u8], mut key: u16, skip: usize) -> Vec<u8> {
    let mut out: Vec<u8> = data.iter().map(|&byte| { let plain = byte ^ (key >> 8) as u8; key = (byte as u16).wrapping_add(key).wrapping_mul(52845).wrapping_add(22719); plain }).collect();
    out.drain(..skip.min(out.len()));
    out
}

// Without the headings of a font file's segments: a mark, a kind and a length.
fn joined(data: &[u8]) -> Vec<u8> {
    let (mut out, mut at) = (Vec::with_capacity(data.len()), 0);
    while data.get(at) == Some(&0x80) && matches!(data.get(at + 1), Some(1 | 2)) {
        let Some(len) = data.get(at + 2..at + 6) else { break };
        let len = u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize;
        out.extend_from_slice(&data[at + 6..(at + 6).saturating_add(len).min(data.len())]);
        at = (at + 6).saturating_add(len);
    }
    if at == 0 { data.into() } else { out }
}

impl Type1 {
    /// The bytes of its glyphs.
    pub fn size(&self) -> usize { self.glyphs.iter().chain(&self.parts).map(Vec::len).sum() }
    pub fn new(data: &[u8]) -> Option<Self> {
        let data = joined(data);
        let mark = super::file::find(&data, b"eexec")?;
        let (plain, mut secret) = (&data[..mark], &data[mark + 5..]);
        while let [b' ' | b'\n' | b'\r' | b'\t', rest @ ..] = secret { secret = rest; }
        // It may be written in hexadecimal digits: its first four bytes tell.
        let digits = secret.len() >= 4 && secret[..4].iter().all(u8::is_ascii_hexdigit);
        let secret = if digits { let all: Vec<u8> = secret.iter().filter_map(|&b| (b as char).to_digit(16).map(|n| n as u8)).collect(); opened(&all.chunks_exact(2).map(|two| two[0] << 4 | two[1]).collect::<Vec<_>>(), 55665, 4) } else { opened(secret, 55665, 4) };
        let mut font = Self { matrix: [0.001, 0.0, 0.0, 0.001, 0.0, 0.0], encoding: None, glyphs: Vec::new(), names: BTreeMap::new(), parts: Vec::new() };
        font.told(plain);
        font.read(&secret);
        (!font.glyphs.is_empty()).then_some(font)
    }

    fn told(&mut self, plain: &[u8]) {
        if let Some(at) = super::file::find(plain, b"/FontMatrix") {
            let mut reader = Reader::new(plain, at + 11);
            reader.objects = false;
            let mut all = Vec::new();
            while let Some(token) = reader.token() { match token { Token::Sign(b'[' | b'{') => {} Token::Number(n) if all.len() < 6 => all.push(n), Token::Word(word) if all.len() < 6 => match fraction(word) { Some(n) => all.push(n), None => break }, _ => break } }
            if let Ok(matrix) = <[f64; 6]>::try_from(all) { if matrix[0] * matrix[3] - matrix[1] * matrix[2] != 0.0 { self.matrix = matrix; } }
        }
        let Some(at) = super::file::find(plain, b"/Encoding") else { return };
        let mut reader = Reader::new(plain, at + 9);
        if let Some(Token::Word(b"StandardEncoding")) = reader.clone().token() { return; }
        let mut names = alloc::vec![None; 256];
        // `dup 65 /A put`, until `def`; the loop before them that fills all with `.notdef` has a `for` at its end.
        let mut code = None;
        while let Some(token) = reader.token() {
            match token {
                Token::Number(n) => code = Some(n),
                // A code in another base: 8#101.
                Token::Word(word) if word.contains(&b'#') => code = core::str::from_utf8(word).ok().and_then(|word| word.split_once('#')).and_then(|(base, digits)| i64::from_str_radix(digits, base.parse().ok().filter(|base| (2..=36).contains(base))?).ok()).map(|n| n as f64),
                Token::Name(name) => if let Some(code) = code.take().filter(|&code| (0.0..256.0).contains(&code)) { names[code as usize] = Some(name); },
                Token::Word(b"def" | b"readonly") => break,
                _ => {}
            }
        }
        self.encoding = Some(names);
    }

    fn read(&mut self, secret: &[u8]) {
        let mut skip = 4;
        if let Some(at) = super::file::find(secret, b"/lenIV") { if let Some(Token::Number(n)) = Reader::new(secret, at + 6).token() { skip = n as i64; } }
        // Without a cipher when the number is less than nothing.
        let own = |data: &[u8]| if skip < 0 { data.to_vec() } else { opened(data, 4330, skip as usize) };
        let glyphs = super::file::find(secret, b"/CharStrings").unwrap_or(secret.len());
        if let Some(at) = super::file::find(secret, b"/Subrs") {
            // `dup 5 23 RD <23 bytes> NP`.
            let mut reader = Reader::new(secret, at + 6);
            reader.objects = false;
            let mut last = [0.0; 2];
            while let Some(token) = reader.token() {
                match token {
                    Token::Number(n) => last = [last[1], n],
                    Token::Word(b"RD" | b"-|") => {
                        let Some(data) = bytes(secret, &mut reader, last[1]) else { break };
                        let nth = last[0] as usize;
                        if nth < MOST_GLYPHS { if self.parts.len() <= nth { self.parts.resize(nth + 1, Vec::new()); } self.parts[nth] = own(data); }
                    }
                    Token::Name(name) if *name == *b"CharStrings" => break,
                    _ => {}
                }
            }
        }
        let mut reader = Reader::new(secret, (glyphs + 12).min(secret.len()));
        reader.objects = false;
        let (mut name, mut count) = (None, 0.0);
        while let Some(token) = reader.token() {
            match token {
                Token::Name(own) => name = Some(own),
                Token::Number(n) => count = n,
                Token::Word(b"end") if !self.glyphs.is_empty() => break,
                // Whatever the font calls it, after a name and a number come so many bytes.
                Token::Word(word) if !matches!(word, b"dict" | b"dup" | b"begin" | b"ND" | b"|-" | b"def") => if let Some(name) = name.take() {
                    let Some(data) = bytes(secret, &mut reader, count) else { break };
                    if self.glyphs.len() >= MOST_GLYPHS { break; }
                    self.names.insert(name, self.glyphs.len());
                    self.glyphs.push(own(data));
                },
                _ => {}
            }
        }
    }

    pub fn named(&self, name: &[u8]) -> Option<u16> { self.names.get(name).map(|&nth| nth as u16) }

    /// Gives the outline of a glyph, in 1/64 of its units.
    pub fn outline(&self, glyph: u16, pen: &mut dyn Pen) -> Option<()> {
        let mut run = Run { font: self, pen, held: Vec::new(), said: Vec::new(), at: (0.0, 0.0), from: (0.0, 0.0), flex: None, open: false, steps: 0 };
        run.glyph(glyph as usize, true)
    }
}

// The bytes after a blank that follows the word before them.
fn bytes<'a>(data: &'a [u8], reader: &mut Reader, count: f64) -> Option<&'a [u8]> {
    let from = reader.at + 1;
    let part = data.get(from..from.checked_add(count as usize)?)?;
    reader.at = from + part.len();
    Some(part)
}

// A number that PostScript writes with a power of ten: `1e-3`.
fn fraction(word: &[u8]) -> Option<f64> {
    let at = word.iter().position(|b| matches!(b, b'e' | b'E'))?;
    let (n, power) = (super::value::number(&word[..at])?, super::value::number(&word[at + 1..])? as i32);
    let ten = (0..power.unsigned_abs().min(300)).fold(1.0, |n, _| n * 10.0);
    Some(if power < 0 { n / ten } else { n * ten })
}

// A glyph's program as it runs. `said`: what is handed over to and from the parts of other languages; `flex`: the points of
// a flat curve being collected.
struct Run<'a> { font: &'a Type1, pen: &'a mut dyn Pen, held: Vec<f64>, said: Vec<f64>, at: (f64, f64), from: (f64, f64), flex: Option<Vec<(f64, f64)>>, open: bool, steps: usize }

impl Run<'_> {
    fn glyph(&mut self, glyph: usize, whole: bool) -> Option<()> { let font = self.font; self.run(font.glyphs.get(glyph)?, 0, whole)?; self.shut(); Some(()) }
    fn shut(&mut self) { if self.open { self.pen.close(); self.open = false; } }
    fn place(at: (f64, f64)) -> (i32, i32) { let of = |n: f64| (n * UNIT as f64).clamp(-67_000_000.0, 67_000_000.0) as i32; (of(at.0), of(at.1)) }
    fn go(&mut self, dx: f64, dy: f64) {
        self.at = (self.at.0 + dx, self.at.1 + dy);
        if let Some(points) = &mut self.flex { points.push(self.at); return; }
        self.shut();
        let (x, y) = Self::place(self.at);
        self.pen.move_to(x, y);
        self.open = true;
    }
    fn begin(&mut self) { if !self.open { let (x, y) = Self::place(self.at); self.pen.move_to(x, y); self.open = true; } }
    fn line(&mut self, dx: f64, dy: f64) { self.begin(); self.at = (self.at.0 + dx, self.at.1 + dy); let (x, y) = Self::place(self.at); self.pen.line_to(x, y); }
    fn curve(&mut self, d: [f64; 6]) {
        self.begin();
        let a = (self.at.0 + d[0], self.at.1 + d[1]);
        let b = (a.0 + d[2], a.1 + d[3]);
        self.at = (b.0 + d[4], b.1 + d[5]);
        let (a, b, c) = (Self::place(a), Self::place(b), Self::place(self.at));
        self.pen.curve_to(a.0, a.1, b.0, b.1, c.0, c.1);
    }

    // `Some(true)`: the glyph has ended.
    fn run(&mut self, program: &[u8], deep: usize, whole: bool) -> Option<bool> {
        if deep > DEEPEST { return None; }
        let mut at = 0;
        while let Some(&b) = program.get(at) {
            at += 1;
            self.steps += 1;
            if self.steps > MOST_STEPS || self.held.len() > 64 { return None; }
            let next = |n: usize| program.get(at + n).copied().map(f64::from);
            match b {
                32..=246 => { self.held.push(b as f64 - 139.0); continue; }
                247..=250 => { self.held.push((b as f64 - 247.0) * 256.0 + next(0)? + 108.0); at += 1; continue; }
                251..=254 => { self.held.push(-(b as f64 - 251.0) * 256.0 - next(0)? - 108.0); at += 1; continue; }
                255 => { let four = program.get(at..at + 4)?; self.held.push(i32::from_be_bytes([four[0], four[1], four[2], four[3]]) as f64); at += 4; continue; }
                _ => {}
            }
            let of = |nth: usize| self.held.get(nth).copied();
            match b {
                13 => { self.at = (of(0)? + self.from.0, self.from.1); }
                9 => self.shut(),
                5 => { let (x, y) = (of(0)?, of(1)?); self.line(x, y); }
                6 => { let x = of(0)?; self.line(x, 0.0); }
                7 => { let y = of(0)?; self.line(0.0, y); }
                8 => { let d = [of(0)?, of(1)?, of(2)?, of(3)?, of(4)?, of(5)?]; self.curve(d); }
                30 => { let d = [0.0, of(0)?, of(1)?, of(2)?, of(3)?, 0.0]; self.curve(d); }
                31 => { let d = [of(0)?, 0.0, of(1)?, of(2)?, 0.0, of(3)?]; self.curve(d); }
                21 => { let (x, y) = (of(0)?, of(1)?); self.go(x, y); }
                22 => { let x = of(0)?; self.go(x, 0.0); }
                4 => { let y = of(0)?; self.go(0.0, y); }
                10 => {
                    let nth = self.held.pop()?;
                    let font = self.font;
                    if self.run(font.parts.get(nth as usize)?, deep + 1, whole)? { return Some(true); }
                    continue;
                }
                11 => return Some(false),
                14 => return Some(true),
                12 => {
                    let b = *program.get(at)?;
                    at += 1;
                    match b {
                        12 => { let (b, a) = (self.held.pop()?, self.held.pop()?); self.held.push(if b != 0.0 { a / b } else { 0.0 }); continue; }
                        // What a part of the font in PostScript would do: the flat curves, and the change of hints.
                        16 => {
                            let (which, count) = (self.held.pop()?, self.held.pop()? as usize);
                            let from = self.held.len().checked_sub(count)?;
                            let given = self.held.split_off(from);
                            match which as i64 {
                                1 => self.flex = Some(Vec::new()),
                                2 => {}
                                0 => {
                                    let points = self.flex.take()?;
                                    if let [_, a, b, c, d, e, f] = points[..] {
                                        // The first point is only a mark; the curves go on from where the line was.
                                        self.begin();
                                        for (a, b, c) in [(a, b, c), (d, e, f)] { let (a, b, c) = (Self::place(a), Self::place(b), Self::place(c)); self.pen.curve_to(a.0, a.1, b.0, b.1, c.0, c.1); }
                                    }
                                    self.said = alloc::vec![self.at.1, self.at.0];
                                }
                                _ => self.said = given.into_iter().rev().collect(),
                            }
                            continue;
                        }
                        17 => { let n = self.said.pop().unwrap_or(0.0); self.held.push(n); continue; }
                        33 => {}
                        7 => { let (x, y) = (of(0)?, of(1)?); self.at = (x + self.from.0, y + self.from.1); }
                        // A letter and what stands over it, by their codes in the standard encoding.
                        6 => {
                            let (own, dx, dy, base, over) = (of(0)?, of(1)?, of(2)?, of(3)?, of(4)?);
                            if !whole { return None; }
                            self.shut();
                            let side = self.at.0;
                            for (code, from) in [(base, (0.0, 0.0)), (over, (side - own + dx, dy))] {
                                let glyph = self.font.named(super::names::named(super::names::Base::Standard, code as u8)?.as_bytes())?;
                                // What stands over it has a side of its own that is counted already.
                                (self.from, self.at) = (from, from);
                                self.held.clear();
                                self.glyph(glyph as usize, false)?;
                            }
                            return Some(true);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            self.held.clear();
        }
        Some(deep == 0)
    }
}
