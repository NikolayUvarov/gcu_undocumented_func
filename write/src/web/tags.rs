//! A web page cut into words and tags (258-APP-0353) as the HTML standard cuts it (WHATWG, 13.2.5): names in any letters,
//! values with quotes or without, comments, and the texts of scripts, which are none of the page's. Whatever the bytes are, it
//! goes through them once. No system calls: tested on the host by tests/write_web_host.rs.
use alloc::string::String;
use alloc::vec::Vec;
use mind::html::whatwg::decode_char_ref;

/// The letters of a name that are looked at, and the values of a tag that are kept.
const LONGEST: usize = 16;
const VALUES: usize = 256;

/// An element's name in small letters; of a long one, its beginning.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Name { letters: [u8; LONGEST], length: u8 }
impl Name {
    pub fn of(name: &str) -> Self {
        let mut own = Self::default();
        for (to, byte) in own.letters.iter_mut().zip(name.bytes()) { *to = byte.to_ascii_lowercase(); own.length += 1; }
        own
    }
    pub fn as_str(&self) -> &str { core::str::from_utf8(&self.letters[..usize::from(self.length)]).unwrap_or("") }
}

pub struct Tag<'a> { pub name: Name, values: Vec<(&'a str, &'a str)>, /** It says that it holds nothing. */ pub empty: bool }
impl<'a> Tag<'a> {
    /// A value as it is written; of two with one name the first.
    pub fn raw(&self, name: &str) -> Option<&'a str> { self.values.iter().find(|(other, _)| other.eq_ignore_ascii_case(name)).map(|(_, value)| *value) }
    pub fn has(&self, name: &str) -> bool { self.raw(name).is_some() }
    /// A value with its `&…;` read.
    pub fn get(&self, name: &str) -> Option<String> { self.raw(name).map(value) }
    /// Whether one of a value's words is among these.
    pub fn is(&self, name: &str, words: &[&str]) -> bool { self.raw(name).is_some_and(|value| value.split_ascii_whitespace().any(|word| words.iter().any(|other| other.eq_ignore_ascii_case(word)))) }
    /// All it says, as it is written.
    pub fn values(&self) -> &[(&'a str, &'a str)] { &self.values }
}

pub enum Token<'a> { /** `true`: with its `&…;` not read yet. */ Words(&'a str, bool), Begins(Tag<'a>), Ends(Name) }

/// What follows an `&` stands for: how many bytes it takes, and the characters.
fn meant(rest: &str, value: bool, room: &mut [u8; 8]) -> Option<(usize, usize)> { decode_char_ref(rest.as_bytes(), value, room).filter(|&(taken, _)| rest.is_char_boundary(taken)) }

/// Hands a text over in pieces with its `&…;` read.
pub fn spoken(text: &str, value: bool, take: &mut dyn FnMut(&str)) {
    let mut from = 0;
    while let Some(at) = text[from..].find('&').map(|at| from + at) {
        if at > from { take(&text[from..at]); }
        let mut room = [0; 8];
        match meant(&text[at + 1..], value, &mut room) {
            Some((taken, length)) => { take(core::str::from_utf8(&room[..length]).unwrap_or("")); from = at + 1 + taken; }
            None => { take("&"); from = at + 1; }
        }
    }
    if from < text.len() { take(&text[from..]); }
}
/// A tag's value as it is meant.
pub fn value(text: &str) -> String { let mut out = String::with_capacity(text.len()); spoken(text, true, &mut |piece| out.push_str(piece)); out }

pub struct Tokens<'a> { text: &'a str, at: usize, /** What is open is a text that only its own end tag ends. */ whole: Option<Name>, /** In a drawing or a formula, where nothing of that is so. */ pub foreign: bool, /** The page is XML. */ pub xml: bool }

fn space(byte: u8) -> bool { matches!(byte, b' ' | b'\t' | b'\n' | b'\x0C' | b'\r') }
fn begins(text: &[u8], word: &str) -> bool { text.get(..word.len()).is_some_and(|start| start.eq_ignore_ascii_case(word.as_bytes())) }
fn ended(byte: Option<&u8>) -> bool { byte.is_some_and(|&byte| space(byte) || matches!(byte, b'/' | b'>')) }

impl<'a> Tokens<'a> {
    pub fn new(text: &'a str) -> Self { Self { text, at: 0, whole: None, foreign: false, xml: text.trim_start_matches('\u{FEFF}').trim_start().starts_with("<?xml") } }

    /// Where the text of an element ends that only `</name` ends.
    fn end(&self, name: &str) -> usize {
        let (bytes, script) = (self.text.as_bytes(), name == "script");
        if name == "plaintext" { return bytes.len(); }
        // A script within a comment within a script does not end it.
        let (mut at, mut comment, mut inner) = (self.at, false, false);
        while let Some(&byte) = bytes.get(at) {
            let rest = &bytes[at..];
            match byte {
                b'<' if script && !comment && rest.starts_with(b"<!--") => { comment = true; at += 2; continue; }
                b'<' if script && comment && !inner && begins(&rest[1..], name) && ended(rest.get(1 + name.len())) => inner = true,
                b'<' if rest.get(1) == Some(&b'/') && begins(&rest[2..], name) && ended(rest.get(2 + name.len())) => if inner { inner = false; } else { return at; },
                b'-' if comment && rest.starts_with(b"-->") => (comment, inner) = (false, false),
                _ => {}
            }
            at += 1;
        }
        bytes.len()
    }

    // Past what is no tag, up to the next `>`.
    fn pass(&mut self) { self.at = self.text[self.at..].find('>').map_or(self.text.len(), |end| self.at + end + 1); }
    fn comment(&mut self) {
        let bytes = self.text.as_bytes();
        self.at += 4;
        let rest = &bytes[self.at.min(bytes.len())..];
        if rest.starts_with(b">") { self.at += 1; return; }
        if rest.starts_with(b"->") { self.at += 2; return; }
        while let Some(at) = self.text.get(self.at..).and_then(|rest| rest.find("--")).map(|at| self.at + at + 2) {
            if bytes.get(at) == Some(&b'>') { self.at = at + 1; return; }
            if bytes.get(at) == Some(&b'!') && bytes.get(at + 1) == Some(&b'>') { self.at = at + 2; return; }
            self.at = at - 1;
        }
        self.at = bytes.len();
    }

    // A tag from its name on; none if the page ends within it.
    fn tag(&mut self) -> Option<Tag<'a>> {
        let (text, bytes) = (self.text, self.text.as_bytes());
        let to = |from: usize, ends: &dyn Fn(u8) -> bool| bytes[from..].iter().position(|&byte| ends(byte)).map_or(bytes.len(), |length| from + length);
        let end = to(self.at, &|byte| space(byte) || matches!(byte, b'/' | b'>'));
        let mut tag = Tag { name: Name::of(&text[self.at..end]), values: Vec::new(), empty: false };
        self.at = end;
        loop {
            let at = to(self.at, &|byte| !space(byte) && byte != b'/');
            match bytes.get(at) { None => { self.at = bytes.len(); return None; } Some(b'>') => { tag.empty = at > 0 && bytes[at - 1] == b'/'; self.at = at + 1; return Some(tag); } _ => {} }
            // It may begin with `=`.
            let end = to(at + text[at..].chars().next().map_or(1, char::len_utf8), &|byte| space(byte) || matches!(byte, b'/' | b'>' | b'='));
            let name = &text[at..end];
            let next = to(end, &|byte| !space(byte));
            self.at = end;
            let mut said = "";
            if bytes.get(next) == Some(&b'=') {
                let from = to(next + 1, &|byte| !space(byte));
                (said, self.at) = match bytes.get(from) {
                    Some(&quote @ (b'"' | b'\'')) => { let end = to(from + 1, &|byte| byte == quote); (&text[from + 1..end], end + 1) }
                    _ => { let end = to(from, &|byte| space(byte) || byte == b'>'); (&text[from..end], end) }
                };
                if self.at > bytes.len() { self.at = bytes.len(); return None; }
            }
            if tag.values.len() < VALUES { tag.values.push((name, said)); }
        }
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;
    fn next(&mut self) -> Option<Token<'a>> {
        let (text, bytes) = (self.text, self.text.as_bytes());
        if let Some(name) = self.whole.take() {
            let end = self.end(name.as_str());
            let from = core::mem::replace(&mut self.at, end);
            if self.at > from { return Some(Token::Words(&text[from..self.at], matches!(name.as_str(), "title" | "textarea"))); }
        }
        loop {
            let from = self.at;
            if from >= bytes.len() { return None; }
            let next = |after: usize| text[after..].find('<').map_or(bytes.len(), |at| after + at);
            match (bytes[from], bytes.get(from + 1)) {
                (b'<', Some(byte)) if byte.is_ascii_alphabetic() => {
                    self.at += 1;
                    let tag = self.tag()?;
                    let whole = matches!(tag.name.as_str(), "script" | "style" | "xmp" | "iframe" | "noembed" | "noframes" | "plaintext" | "title" | "textarea");
                    if whole && !self.foreign && !(self.xml && tag.empty) { self.whole = Some(tag.name); }
                    return Some(Token::Begins(tag));
                }
                (b'<', Some(b'/')) if bytes.get(from + 2).is_some_and(u8::is_ascii_alphabetic) => { self.at += 2; return Some(Token::Ends(self.tag()?.name)); }
                (b'<', Some(b'!')) if text[from..].starts_with("<!--") => self.comment(),
                (b'<', Some(b'!')) if (self.foreign || self.xml) && text[from..].starts_with("<![CDATA[") => {
                    let end = text[from..].find("]]>").map_or(bytes.len(), |at| from + at);
                    self.at = (end + 3).min(bytes.len());
                    if end > from + 9 { return Some(Token::Words(&text[from + 9..end], false)); }
                }
                (b'<', Some(b'/' | b'!' | b'?')) => self.pass(),
                (byte, _) => { self.at = next(from + usize::from(byte == b'<')); return Some(Token::Words(&text[from..self.at], true)); }
            }
        }
    }
}
