//! Functions of numbers that a PDF file defines (ISO 32000-1, 7.10): by samples, by a power, by parts, by a small program.
use super::file::File;
use mind::outline::{ceil, floor};
use super::value::{Reader, Token, Value};
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::voice::math::{cos, ln, pow, sqrt};

/// What a function may take: numbers in, samples, functions within functions, steps of one run of a program.
const MOST_IN: usize = 8;
const MOST_SAMPLES: usize = 1 << 21;
const DEEPEST: usize = 8;
const MOST_STEPS: usize = 20_000;
const MOST_HELD: usize = 200;

#[derive(Debug)]
enum Kind {
    Samples { size: Vec<usize>, encode: Vec<[f64; 2]>, decode: Vec<[f64; 2]>, samples: Vec<u16>, top: f64 },
    Power { from: Vec<f64>, to: Vec<f64>, n: f64 },
    Parts { parts: Vec<Function>, bounds: Vec<f64>, encode: Vec<[f64; 2]> },
    Program(Rc<Vec<Op>>),
    /// One function for each number that comes out.
    Many(Vec<Function>),
    Same,
}

#[derive(Debug)]
pub struct Function { domain: Vec<[f64; 2]>, range: Vec<[f64; 2]>, kind: Kind }

fn pairs(file: &File, value: &Value) -> Vec<[f64; 2]> { let all = numbers(file, value); all.chunks_exact(2).map(|two| [two[0], two[1]]).collect() }
pub fn numbers(file: &File, value: &Value) -> Vec<f64> { file.value(value).list().unwrap_or(&[]).iter().map(|one| file.value(one).number().unwrap_or(0.0)).collect() }
// A number held between two; a pair that is the wrong way round holds it at the first.
fn held(x: f64, two: [f64; 2]) -> f64 { if x > two[1] { two[1].max(two[0]) } else if x > two[0] { x } else { two[0] } }
fn between(x: f64, from: [f64; 2], to: [f64; 2]) -> f64 { if from[1] == from[0] { to[0] } else { to[0] + (x - from[0]) * (to[1] - to[0]) / (from[1] - from[0]) } }

impl Function {
    pub fn new(file: &File, value: &Value) -> Option<Self> { Self::read(file, value, 0) }

    fn read(file: &File, value: &Value, deep: usize) -> Option<Self> {
        if deep > DEEPEST { return None; }
        let value = file.value(value);
        if let Some(list) = value.list().filter(|list| !list.is_empty()) { return Some(Self { domain: Vec::new(), range: Vec::new(), kind: Kind::Many(list.iter().take(64).map(|one| Self::read(file, one, deep + 1)).collect::<Option<_>>()?) }); }
        if value.is("Identity") { return Some(Self { domain: Vec::new(), range: Vec::new(), kind: Kind::Same }); }
        let dict = value.dict()?;
        let (domain, range) = (pairs(file, dict.get("Domain")), pairs(file, dict.get("Range")));
        let kind = match file.get(dict, "FunctionType").whole()? {
            0 => {
                let stream = value.stream()?;
                let size: Vec<usize> = numbers(file, dict.get("Size")).iter().map(|&n| n as usize).collect();
                let bits = file.get(dict, "BitsPerSample").count()?;
                let outs = range.len();
                let count = size.iter().try_fold(outs, |all, &n| all.checked_mul(n)).filter(|&n| n > 0 && n <= MOST_SAMPLES)?;
                if domain.is_empty() || domain.len() > MOST_IN || size.len() < domain.len() || !matches!(bits, 1 | 2 | 4 | 8 | 12 | 16 | 24 | 32) { return None; }
                let data = file.unpacked(stream, (count * bits).div_ceil(8)).data;
                // Of long samples the first sixteen bits are kept.
                let sample = |i: usize| { let mut n = 0u32; for bit in 0..bits.min(16) { let at = i * bits + bit; n = n << 1 | (data.get(at / 8).copied().unwrap_or(0) >> (7 - at % 8) & 1) as u32; } n as u16 };
                let samples = if bits == 8 { (0..count).map(|i| data.get(i).copied().unwrap_or(0) as u16).collect() } else { (0..count).map(sample).collect() };
                let or = |name: &str, own: Vec<[f64; 2]>| { let all = pairs(file, dict.get(name)); if all.len() < own.len() { own } else { all } };
                Kind::Samples { encode: or("Encode", size.iter().take(domain.len()).map(|&n| [0.0, n as f64 - 1.0]).collect()), decode: or("Decode", range.clone()), size, samples, top: ((1u32 << bits.min(16)) - 1) as f64 }
            }
            2 => {
                let or = |name: &str, own: f64| { let all = numbers(file, dict.get(name)); if all.is_empty() { alloc::vec![own] } else { all } };
                Kind::Power { from: or("C0", 0.0), to: or("C1", 1.0), n: file.get(dict, "N").number()? }
            }
            3 => {
                let parts = file.get(dict, "Functions").list()?.iter().take(4096).map(|one| Self::read(file, one, deep + 1)).collect::<Option<Vec<_>>>()?;
                let (bounds, encode) = (numbers(file, dict.get("Bounds")), pairs(file, dict.get("Encode")));
                if parts.is_empty() || domain.is_empty() || bounds.len() + 1 < parts.len() || encode.len() < parts.len() { return None; }
                Kind::Parts { parts, bounds, encode }
            }
            4 => {
                let data = file.unpacked(value.stream()?, 1 << 18).data;
                let mut reader = Reader::new(&data, 0);
                if !matches!(reader.token(), Some(Token::Sign(b'{'))) { return None; }
                Kind::Program(Rc::new(program(&mut reader, 0)?))
            }
            _ => return None,
        };
        Some(Self { domain, range, kind })
    }

    /// What comes out for these numbers.
    pub fn of(&self, given: &[f64]) -> Vec<f64> {
        let x: Vec<f64> = given.iter().enumerate().map(|(i, &x)| self.domain.get(i).map_or(x, |&two| held(x, two))).collect();
        let mut out = match &self.kind {
            Kind::Same => x,
            Kind::Many(all) => all.iter().map(|one| one.of(&x).first().copied().unwrap_or(0.0)).collect(),
            Kind::Power { from, to, n } => {
                let x = x.first().copied().unwrap_or(0.0);
                let part = if *n == 1.0 { x } else if *n == 0.0 { 1.0 } else { pow(x, *n) };
                from.iter().zip(to).map(|(a, b)| a + part * (b - a)).collect()
            }
            Kind::Parts { parts, bounds, encode } => {
                let x = x.first().copied().unwrap_or(0.0);
                let nth = bounds[..parts.len() - 1].iter().take_while(|&&bound| x >= bound).count();
                let low = if nth == 0 { self.domain[0][0] } else { bounds[nth - 1] };
                let high = if nth + 1 == parts.len() { self.domain[0][1] } else { bounds[nth] };
                parts[nth].of(&[between(x, [low, high], encode[nth])])
            }
            Kind::Samples { size, encode, decode, samples, top } => {
                let (ins, outs) = (self.domain.len(), self.range.len());
                // The sample below in each way, and how far above it the place is.
                let mut places = [(0usize, 0.0f64); MOST_IN];
                for i in 0..ins {
                    let most = size[i] as f64 - 1.0;
                    let at = between(x.get(i).copied().unwrap_or(0.0), self.domain[i], encode[i]).clamp(0.0, most);
                    let low = floor(at).min((most - 1.0).max(0.0));
                    places[i] = (low as usize, at - low);
                }
                let mut sums = alloc::vec![0.0; outs];
                for corner in 0..1usize << ins {
                    let (mut part, mut at, mut step) = (1.0, 0, 1);
                    for i in 0..ins {
                        let (low, over) = places[i];
                        let upper = corner >> i & 1;
                        part *= if upper == 1 { over } else { 1.0 - over };
                        at += (low + upper).min(size[i] - 1) * step;
                        step *= size[i];
                    }
                    if part > 0.0 { for (out, sum) in sums.iter_mut().enumerate() { *sum += part * samples[at * outs + out] as f64; } }
                }
                sums.iter().zip(decode).map(|(&n, &two)| between(n, [0.0, *top], two)).collect()
            }
            Kind::Program(program) => {
                let mut run = Run { held: x, steps: 0 };
                let _ = run.all(program);
                // The last numbers are what comes out.
                let from = run.held.len().saturating_sub(self.range.len());
                run.held.split_off(from)
            }
        };
        if !self.range.is_empty() { out.resize(self.range.len(), 0.0); for (x, &two) in out.iter_mut().zip(&self.range) { *x = held(*x, two); } }
        out
    }
}

#[derive(Debug, Clone)]
enum Op { Number(f64), Do(Word), If(Rc<Vec<Op>>), Either(Rc<Vec<Op>>, Rc<Vec<Op>>) }

#[derive(Debug, Clone, Copy, PartialEq)]
enum Word { Abs, Add, And, Atan, Bitshift, Ceiling, Copy, Cos, Cvi, Div, Dup, Eq, Exch, Exp, False, Floor, Ge, Gt, Idiv, Index, Le, Ln, Log, Lt, Mod, Mul, Ne, Neg, Not, Or, Pop, Roll, Round, Sin, Sqrt, Sub, True, Truncate, Xor, Cvr }

const WORDS: [(&str, Word); 40] = [
    ("abs", Word::Abs), ("add", Word::Add), ("and", Word::And), ("atan", Word::Atan), ("bitshift", Word::Bitshift), ("ceiling", Word::Ceiling), ("copy", Word::Copy), ("cos", Word::Cos), ("cvi", Word::Cvi), ("cvr", Word::Cvr),
    ("div", Word::Div), ("dup", Word::Dup), ("eq", Word::Eq), ("exch", Word::Exch), ("exp", Word::Exp), ("false", Word::False), ("floor", Word::Floor), ("ge", Word::Ge), ("gt", Word::Gt), ("idiv", Word::Idiv),
    ("index", Word::Index), ("le", Word::Le), ("ln", Word::Ln), ("log", Word::Log), ("lt", Word::Lt), ("mod", Word::Mod), ("mul", Word::Mul), ("ne", Word::Ne), ("neg", Word::Neg), ("not", Word::Not),
    ("or", Word::Or), ("pop", Word::Pop), ("roll", Word::Roll), ("round", Word::Round), ("sin", Word::Sin), ("sqrt", Word::Sqrt), ("sub", Word::Sub), ("true", Word::True), ("truncate", Word::Truncate), ("xor", Word::Xor),
];

fn program(reader: &mut Reader, deep: usize) -> Option<Vec<Op>> {
    if deep > 32 { return None; }
    let (mut all, mut blocks) = (Vec::new(), Vec::new());
    loop {
        match reader.token()? {
            Token::Number(n) => all.push(Op::Number(n)),
            Token::Sign(b'{') => blocks.push(Rc::new(program(reader, deep + 1)?)),
            Token::Sign(b'}') => return Some(all),
            Token::Word(b"if") => all.push(Op::If(blocks.pop()?)),
            Token::Word(b"ifelse") => { let other = blocks.pop()?; all.push(Op::Either(blocks.pop()?, other)); }
            Token::Word(word) => all.push(Op::Do(WORDS.iter().find(|one| one.0.as_bytes() == word)?.1)),
            _ => return None,
        }
    }
}

// The numbers a program holds. A truth is 1 or 0: a program that is right cannot tell the difference, but by `and` and
// its like, which do the same with these.
struct Run { held: Vec<f64>, steps: usize }

impl Run {
    fn all(&mut self, program: &[Op]) -> Option<()> {
        for op in program {
            self.steps += 1;
            if self.steps > MOST_STEPS || self.held.len() > MOST_HELD { return None; }
            match op {
                Op::Number(n) => self.held.push(*n),
                Op::If(then) => if self.held.pop()? != 0.0 { self.all(then)?; },
                Op::Either(then, other) => if self.held.pop()? != 0.0 { self.all(then)?; } else { self.all(other)?; },
                Op::Do(word) => self.one(*word)?,
            }
        }
        Some(())
    }

    fn one(&mut self, word: Word) -> Option<()> {
        const TURN: f64 = core::f64::consts::PI / 180.0;
        let truth = |t: bool| if t { 1.0 } else { 0.0 };
        match word {
            Word::True | Word::False => { self.held.push(truth(word == Word::True)); return Some(()); }
            Word::Pop => { self.held.pop()?; return Some(()); }
            Word::Dup => { let top = *self.held.last()?; self.held.push(top); return Some(()); }
            Word::Exch => { let n = self.held.len().checked_sub(2)?; self.held.swap(n, n + 1); return Some(()); }
            Word::Copy => { let n = self.held.pop()? as usize; if n > MOST_HELD { return None; } let from = self.held.len().checked_sub(n)?; self.held.extend_from_within(from..); return Some(()); }
            Word::Index => { let n = self.held.pop()? as usize; let at = self.held.len().checked_sub(n.checked_add(1)?)?; let n = self.held[at]; self.held.push(n); return Some(()); }
            Word::Roll => {
                let (by, n) = (self.held.pop()? as i64, self.held.pop()? as usize);
                let from = self.held.len().checked_sub(n)?;
                if n > 0 { self.held[from..].rotate_right(by.rem_euclid(n as i64) as usize); }
                return Some(());
            }
            _ => {}
        }
        let b = self.held.pop()?;
        let out = match word {
            Word::Abs => b.abs(),
            Word::Neg => -b,
            Word::Ceiling => ceil(b),
            Word::Floor => floor(b),
            Word::Round => floor(b + 0.5),
            Word::Truncate | Word::Cvi => b as i64 as f64,
            Word::Cvr => b,
            Word::Sqrt => sqrt(b),
            Word::Sin => cos(b * TURN - core::f64::consts::FRAC_PI_2),
            Word::Cos => cos(b * TURN),
            Word::Ln => ln(b),
            Word::Log => ln(b) / core::f64::consts::LN_10,
            // Of a truth its other; of a whole number its bits turned.
            Word::Not => if b == 0.0 || b == 1.0 { 1.0 - b } else { !(b as i32) as f64 },
            _ => {
                let a = self.held.pop()?;
                match word {
                    Word::Add => a + b, Word::Sub => a - b, Word::Mul => a * b,
                    Word::Div => if b == 0.0 { 0.0 } else { a / b },
                    Word::Idiv => (a as i64).checked_div(b as i64).unwrap_or(0) as f64,
                    Word::Mod => (a as i64).checked_rem(b as i64).unwrap_or(0) as f64,
                    Word::Exp => power(a, b),
                    Word::Atan => angle(a, b),
                    Word::Eq => truth(a == b), Word::Ne => truth(a != b), Word::Gt => truth(a > b), Word::Ge => truth(a >= b), Word::Lt => truth(a < b), Word::Le => truth(a <= b),
                    Word::And => (a as i32 & b as i32) as f64, Word::Or => (a as i32 | b as i32) as f64, Word::Xor => (a as i32 ^ b as i32) as f64,
                    Word::Bitshift => { let (n, by) = (a as i32, (b as i32).clamp(-31, 31)); (if by >= 0 { n << by } else { (n as u32 >> -by) as i32 }) as f64 }
                    _ => return None,
                }
            }
        };
        self.held.push(if out.is_finite() { out } else { 0.0 });
        Some(())
    }
}

fn power(a: f64, b: f64) -> f64 {
    let whole = b as i64;
    if b == 0.0 { return 1.0; }
    if whole as f64 == b && whole.abs() <= 64 { let n = (0..whole.abs()).fold(1.0, |n, _| n * a); return if whole < 0 { 1.0 / n } else { n }; }
    pow(a, b)
}

/// The angle whose tangent is `a / b`, in degrees from 0 to 360.
pub fn angle(a: f64, b: f64) -> f64 {
    if a == 0.0 && b == 0.0 { return 0.0; }
    let (x, y) = (b.abs(), a.abs());
    // Of a tangent of at most 1, halved twice, a short sum.
    let turned = y > x;
    let mut t = if turned { x / y } else { y / x };
    for _ in 0..2 { t /= 1.0 + sqrt(1.0 + t * t); }
    let square = t * t;
    let (mut sum, mut part) = (0.0, t);
    for k in 0..12 { sum += part / (2 * k + 1) as f64 * if k % 2 == 0 { 1.0 } else { -1.0 }; part *= square; }
    let mut out = sum * 4.0 * 180.0 / core::f64::consts::PI;
    if turned { out = 90.0 - out; }
    if b < 0.0 { out = 180.0 - out; }
    if a < 0.0 { out = 360.0 - out; }
    if out >= 360.0 { out - 360.0 } else { out }
}
