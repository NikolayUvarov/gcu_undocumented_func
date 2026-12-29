//! What the bytes of a text mean (ISO 32000-1, 9.7.5 and 9.10.3; Adobe Technical Note 5014): how many of them make a code,
//! which glyph a code is and which characters it stands for.
use super::file::File;
use super::value::{Reader, Value};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// What one map may have.
const MOST_RANGES: usize = 1 << 17;
const DEEPEST: usize = 4;

/// Codes one after another, and what the first of them is.
#[derive(Clone, Debug)]
struct Run { first: u32, last: u32, to: u32 }

#[derive(Clone, Debug, Default)]
pub struct Map {
    /// How long codes are, and between which each byte of them lies.
    spaces: Vec<(usize, u32, u32)>,
    glyphs: Vec<Run>,
    texts: Vec<(u32, u32, Rc<str>)>,
    /// Texts are written from top to bottom.
    pub upright: bool,
    /// A code is the glyph's number itself.
    same: bool,
    /// A code is a character in UTF-16.
    characters: bool,
}

impl Map {
    /// The maps that have names: codes of two bytes that are glyphs, or characters. `None`: one whose table is not here.
    pub fn named(name: &[u8]) -> Option<Self> {
        let upright = name.ends_with(b"-V");
        let two = alloc::vec![(2, 0, 0xFFFF)];
        if name.starts_with(b"Identity") { return Some(Self { spaces: two, same: true, upright, ..Self::default() }); }
        // The characters are known, but not which glyphs they are.
        let of_characters = super::file::find(name, b"UCS2").or(super::file::find(name, b"UTF16")).is_some();
        of_characters.then(|| Self { spaces: two, characters: true, upright, ..Self::default() })
    }

    pub fn new(file: &File, value: &Value) -> Option<Self> { Self::read(file, value, 0) }

    fn read(file: &File, value: &Value, deep: usize) -> Option<Self> {
        if deep > DEEPEST { return None; }
        let value = file.value(value);
        if let Some(name) = value.name() { return Self::named(name); }
        let stream = value.stream()?;
        let mut map = Self::read(file, stream.dict.get("UseCMap"), deep + 1).unwrap_or_default();
        map.upright |= file.get(&stream.dict, "WMode").whole() == Some(1);
        map.take(&file.unpacked(stream, 8 << 20).data);
        Some(map)
    }

    fn take(&mut self, data: &[u8]) {
        let mut reader = Reader::new(data, 0);
        reader.objects = false;
        let number = |text: &[u8]| text.iter().take(4).fold(0u32, |n, &b| n << 8 | b as u32);
        let mut held: Vec<Value> = Vec::new();
        while let Some(value) = reader.value().or_else(|| (reader.at < data.len()).then(|| Ok(Value::Null))) {
            let word = match value { Ok(value) => { if held.len() < 3 * 1024 { held.push(value); } continue; } Err(word) => word };
            if self.glyphs.len() + self.texts.len() > MOST_RANGES { break; }
            let text = |value: &Value| value.text().map(number);
            match word {
                b"endcodespacerange" => for two in held.chunks_exact(2) { if let (Some(a), Some(b)) = (two[0].text(), two[1].text()) { if (1..=4).contains(&a.len()) && a.len() == b.len() { self.spaces.push((a.len(), number(a), number(b))); } } },
                b"endcidrange" => for three in held.chunks_exact(3) { if let (Some(first), Some(last), Some(to)) = (text(&three[0]), text(&three[1]), three[2].count()) { self.glyphs.push(Run { first, last, to: to as u32 }); } },
                b"endcidchar" => for two in held.chunks_exact(2) { if let (Some(first), Some(to)) = (text(&two[0]), two[1].count()) { self.glyphs.push(Run { first, last: first, to: to as u32 }); } },
                b"endbfchar" => for two in held.chunks_exact(2) { if let (Some(first), Some(to)) = (text(&two[0]), two[1].text()) { self.texts.push((first, first, characters(to))); } },
                b"endbfrange" => for three in held.chunks_exact(3) {
                    let (Some(first), Some(last)) = (text(&three[0]), text(&three[1])) else { continue };
                    match &three[2] {
                        Value::Text(to) => self.texts.push((first, last, characters(to))),
                        Value::List(all) => for (i, to) in all.iter().enumerate() { if let Some(to) = to.text() { let code = first.saturating_add(i as u32); if code <= last { self.texts.push((code, code, characters(to))); } } },
                        _ => {}
                    }
                },
                b"def" => if let [.., Value::Name(name), Value::Number(n)] = &held[..] { if **name == *b"WMode" { self.upright = *n == 1.0; } },
                _ => {}
            }
            held.clear();
        }
        // The last of two ranges with one code counts: they are looked through from the end.
        if self.spaces.is_empty() { self.spaces.push((if self.glyphs.iter().any(|run| run.last > 0xFF) || self.texts.iter().any(|run| run.1 > 0xFF) { 2 } else { 1 }, 0, u32::MAX)); }
    }

    /// The next code of a text, and its bytes. `text` is not empty.
    pub fn next(&self, text: &[u8]) -> (u32, usize) {
        let mut code = 0u32;
        for long in 1..=text.len().min(4) {
            code = code << 8 | text[long - 1] as u32;
            // Each byte lies between those of the range.
            let within = |&&(own, first, last): &&(usize, u32, u32)| own == long && (0..long).all(|i| { let of = |n: u32| n >> (8 * i) & 0xFF; (of(first)..=of(last)).contains(&of(code)) });
            if self.spaces.iter().find(within).is_some() { return (code, long); }
        }
        // A code of no range is as long as the shortest there is.
        let long = self.spaces.iter().map(|one| one.0).min().unwrap_or(1).min(text.len());
        (text[..long].iter().fold(0, |n, &b| n << 8 | b as u32), long)
    }

    pub fn glyph(&self, code: u32) -> Option<u32> {
        if let Some(run) = self.glyphs.iter().rev().find(|run| (run.first..=run.last).contains(&code)) { return Some(run.to.saturating_add(code - run.first)); }
        self.same.then_some(code)
    }

    /// The characters a code stands for.
    pub fn text(&self, code: u32) -> Option<String> {
        if let Some((first, _, text)) = self.texts.iter().rev().find(|run| (run.0..=run.1).contains(&code)) {
            // Of a range only the last character goes on.
            let mut all: Vec<char> = text.chars().collect();
            let last = all.last_mut()?;
            *last = char::from_u32(*last as u32 + (code - first)).unwrap_or('\u{FFFD}');
            return Some(all.into_iter().collect());
        }
        if self.characters { return char::from_u32(code).map(String::from); }
        None
    }
}

fn characters(text: &[u8]) -> Rc<str> {
    if let [one] = text { return String::from(*one as char).into(); }
    char::decode_utf16(text.chunks_exact(2).map(|two| u16::from_be_bytes([two[0], two[1]]))).map(|c| c.unwrap_or('\u{FFFD}')).collect::<String>().into()
}
