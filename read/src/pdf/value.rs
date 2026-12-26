//! The values a PDF file is made of (ISO 32000-1, 7.2 and 7.3), and how they are read from its bytes: of a file's objects
//! and of what a page is drawn by.
use alloc::rc::Rc;
use alloc::vec::Vec;

/// Values within values more than this deep are not read.
const DEEPEST: usize = 64;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    #[default]
    Null,
    Truth(bool),
    Number(f64),
    Name(Rc<[u8]>),
    Text(Rc<[u8]>),
    List(Rc<Vec<Value>>),
    Dict(Rc<Dict>),
    /// A dictionary with data after it.
    Stream(Rc<Stream>),
    /// Another object of the file, by its number.
    Object(u32),
}

/// Where a stream's data lie in the file, as they are there, and the object they are of, by which they are deciphered.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stream { pub dict: Dict, pub at: usize, pub len: usize, pub object: (u32, u16) }

/// The entries of a dictionary, in the file's order. Of two with one name the last counts, as in other readers.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Dict(pub Vec<(Rc<[u8]>, Value)>);

const NOTHING: &Value = &Value::Null;

impl Dict {
    pub fn get(&self, name: &str) -> &Value { self.0.iter().rev().find(|entry| *entry.0 == *name.as_bytes()).map_or(NOTHING, |entry| &entry.1) }
}

impl Value {
    pub fn is_null(&self) -> bool { *self == Value::Null }
    pub fn number(&self) -> Option<f64> { match self { Value::Number(n) => Some(*n), _ => None } }
    pub fn whole(&self) -> Option<i64> { self.number().map(|n| n as i64) }
    /// A number that counts something.
    pub fn count(&self) -> Option<usize> { self.whole().and_then(|n| usize::try_from(n).ok()) }
    pub fn truth(&self) -> Option<bool> { match self { Value::Truth(truth) => Some(*truth), _ => None } }
    pub fn name(&self) -> Option<&[u8]> { match self { Value::Name(name) => Some(name), _ => None } }
    pub fn is(&self, name: &str) -> bool { self.name() == Some(name.as_bytes()) }
    pub fn text(&self) -> Option<&[u8]> { match self { Value::Text(text) => Some(text), _ => None } }
    pub fn list(&self) -> Option<&[Value]> { match self { Value::List(list) => Some(list), _ => None } }
    /// A dictionary, that of a stream too.
    pub fn dict(&self) -> Option<&Dict> { match self { Value::Dict(dict) => Some(dict), Value::Stream(stream) => Some(&stream.dict), _ => None } }
    pub fn stream(&self) -> Option<&Rc<Stream>> { match self { Value::Stream(stream) => Some(stream), _ => None } }
    pub fn object(&self) -> Option<u32> { match self { Value::Object(number) => Some(*number), _ => None } }
}

pub enum Token<'a> { Number(f64), Name(Rc<[u8]>), Text(Vec<u8>), /** `[`, `]`, `{`, `}`, or `<` and `>` for `<<` and `>>`. */ Sign(u8), Word(&'a [u8]) }

pub fn blank(byte: u8) -> bool { matches!(byte, b' ' | b'\n' | b'\r' | b'\t' | 0 | 0x0C) }
fn sign(byte: u8) -> bool { matches!(byte, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') }
fn digit(byte: u8) -> Option<u8> { (byte as char).to_digit(16).map(|n| n as u8) }

/// Reads tokens and values from bytes, one after another.
#[derive(Clone)]
pub struct Reader<'a> { pub data: &'a [u8], pub at: usize, /** Whether `5 0 R` is another object, as in a file, or three words, as in what draws a page. */ pub objects: bool }

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], at: usize) -> Self { Self { data, at, objects: true } }
    fn peek(&self) -> Option<u8> { self.data.get(self.at).copied() }

    /// Past blanks and remarks.
    pub fn skip(&mut self) {
        while let Some(byte) = self.peek() {
            if byte == b'%' { while self.peek().is_some_and(|b| b != b'\n' && b != b'\r') { self.at += 1; } }
            else if !blank(byte) { return; }
            else { self.at += 1; }
        }
    }

    pub fn token(&mut self) -> Option<Token<'a>> {
        self.skip();
        let from = self.at;
        let first = self.peek()?;
        self.at += 1;
        Some(match first {
            b'[' | b']' | b'{' | b'}' => Token::Sign(first),
            b'<' if self.peek() == Some(b'<') => { self.at += 1; Token::Sign(b'<') }
            b'<' => Token::Text(self.hexadecimal()),
            b'>' => { if self.peek() == Some(b'>') { self.at += 1; } Token::Sign(b'>') }
            b'(' => Token::Text(self.text()),
            // One that closes nothing.
            b')' => return self.token(),
            b'/' => Token::Name(self.name()),
            _ => {
                while self.peek().is_some_and(|b| !blank(b) && !sign(b)) { self.at += 1; }
                let word = &self.data[from..self.at];
                match number(word) { Some(n) => Token::Number(n), None => Token::Word(word) }
            }
        })
    }

    fn name(&mut self) -> Rc<[u8]> {
        let from = self.at;
        while self.peek().is_some_and(|b| !blank(b) && !sign(b)) { self.at += 1; }
        let word = &self.data[from..self.at];
        if !word.contains(&b'#') { return word.into(); }
        let (mut name, mut at) = (Vec::with_capacity(word.len()), 0);
        while at < word.len() {
            match (word[at], word.get(at + 1).copied().and_then(digit), word.get(at + 2).copied().and_then(digit)) {
                (b'#', Some(a), Some(b)) => { name.push(a << 4 | b); at += 3; }
                (byte, ..) => { name.push(byte); at += 1; }
            }
        }
        name.into()
    }

    fn hexadecimal(&mut self) -> Vec<u8> {
        let (mut text, mut half) = (Vec::new(), None);
        while let Some(byte) = self.peek() {
            self.at += 1;
            if byte == b'>' { break; }
            if let Some(n) = digit(byte) { half = match half { None => Some(n), Some(a) => { text.push(a << 4 | n); None } }; }
        }
        if let Some(a) = half { text.push(a << 4); }
        text
    }

    fn text(&mut self) -> Vec<u8> {
        let (mut text, mut open) = (Vec::new(), 0);
        while let Some(byte) = self.peek() {
            self.at += 1;
            match byte {
                b'(' => { open += 1; text.push(byte); }
                b')' if open == 0 => break,
                b')' => { open -= 1; text.push(byte); }
                // Any end of a line is one character.
                b'\r' => { if self.peek() == Some(b'\n') { self.at += 1; } text.push(b'\n'); }
                b'\\' => {
                    let Some(byte) = self.peek() else { break };
                    self.at += 1;
                    match byte {
                        b'n' => text.push(b'\n'), b'r' => text.push(b'\r'), b't' => text.push(b'\t'), b'b' => text.push(8), b'f' => text.push(12),
                        b'\r' => if self.peek() == Some(b'\n') { self.at += 1; },
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut n = (byte - b'0') as u32;
                            for _ in 0..2 { match self.peek() { Some(b @ b'0'..=b'7') => { n = n * 8 + (b - b'0') as u32; self.at += 1; } _ => break } }
                            text.push(n as u8);
                        }
                        byte => text.push(byte),
                    }
                }
                byte => text.push(byte),
            }
        }
        text
    }

    /// The next value; a word that is none is `Err`. `None`: the end, or a sign that closes what is around.
    pub fn value(&mut self) -> Option<Result<Value, &'a [u8]>> { self.within(0) }

    fn within(&mut self, deep: usize) -> Option<Result<Value, &'a [u8]>> {
        if deep > DEEPEST { return None; }
        let from = self.at;
        Some(Ok(match self.token()? {
            Token::Number(n) => {
                if self.objects && n >= 0.0 && n <= u32::MAX as f64 && n as u32 as f64 == n && self.data[from..self.at].iter().all(|&b| b != b'.') {
                    let mut ahead = self.clone();
                    if let (Some(Token::Number(age)), Some(Token::Word(b"R"))) = (ahead.token(), ahead.token()) { if age >= 0.0 { self.at = ahead.at; return Some(Ok(Value::Object(n as u32))); } }
                }
                Value::Number(n)
            }
            Token::Name(name) => Value::Name(name),
            Token::Text(text) => Value::Text(text.into()),
            Token::Word(b"true") => Value::Truth(true),
            Token::Word(b"false") => Value::Truth(false),
            Token::Word(b"null") => Value::Null,
            Token::Word(word) => {
                // Words stuck to one another by a missing blank are of no use to a file's values, but `endobj` ends them.
                return Some(Err(word));
            }
            Token::Sign(b'[') => {
                let mut list = Vec::new();
                loop {
                    let from = self.at;
                    match self.within(deep + 1) {
                        Some(Ok(value)) => list.push(value),
                        Some(Err(word)) if ends(word) => { self.at = from; break; }
                        Some(Err(_)) => {}
                        None => { if self.closed(from, b']') { break; } if self.at <= from || self.at >= self.data.len() { break; } }
                    }
                }
                Value::List(Rc::new(list))
            }
            Token::Sign(b'<') => {
                let mut dict = Dict::default();
                loop {
                    let from = self.at;
                    match self.token() {
                        None => break,
                        Some(Token::Sign(b'>')) => break,
                        Some(Token::Word(word)) if ends(word) => { self.at = from; break; }
                        Some(Token::Name(name)) => {
                            let from = self.at;
                            match self.within(deep + 1) {
                                Some(Ok(value)) => dict.0.push((name, value)),
                                Some(Err(word)) => if ends(word) { self.at = from; break; },
                                // No value for the name: what closes the dictionary is read again.
                                None => { if self.at >= self.data.len() { break; } if deep < DEEPEST { self.at = from; if !matches!(self.token(), Some(Token::Sign(b'>'))) { continue; } self.at = from; } }
                            }
                        }
                        // Something with no name before it.
                        Some(_) => {}
                    }
                }
                Value::Dict(Rc::new(dict))
            }
            Token::Sign(_) => return None,
        }))
    }

    // Whether what was read last from `from` on is this sign.
    fn closed(&self, from: usize, sign: u8) -> bool { let mut again = Self { at: from, ..self.clone() }; matches!(again.token(), Some(Token::Sign(s)) if s == sign) }
}

// The words that end an object, whatever of it was left open.
fn ends(word: &[u8]) -> bool { matches!(word, b"endobj" | b"stream" | b"endstream" | b"obj" | b"xref" | b"trailer") }

/// A number as PDF writes them, and as programs that write it wrong do: `-.5`, `5.`, `--5`, `1.2-3` (what follows is left out).
pub fn number(word: &[u8]) -> Option<f64> {
    let mut at = 0;
    let mut minus = false;
    while let Some(b'+' | b'-') = word.get(at) { minus |= word[at] == b'-'; at += 1; }
    let (mut whole, mut parts, mut digits, mut dot) = (0u64, 0i32, 0, false);
    for &byte in &word[at..] {
        match byte {
            b'0'..=b'9' => {
                digits += 1;
                // Eighteen digits are more than a number has.
                if whole < 100_000_000_000_000_000 { whole = whole * 10 + (byte - b'0') as u64; if dot { parts += 1; } } else if !dot { parts -= 1; }
            }
            b'.' if !dot => dot = true,
            b'-' | b'.' if digits > 0 => break,
            _ => return None,
        }
    }
    if digits == 0 { return (dot && word.len() == at + 1).then_some(0.0); }
    const TENS: [f64; 19] = [1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18];
    let n = whole as f64;
    let n = if parts == 0 { n } else if parts > 0 { n / TENS[(parts as usize).min(18)] } else { n * TENS[(-parts as usize).min(18)] };
    Some(if minus { -n } else { n })
}
