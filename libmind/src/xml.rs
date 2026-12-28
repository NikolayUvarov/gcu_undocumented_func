//! A bounded reader of XML (266-APP-0275, for the books `read` shows): the document's tags and texts one after another,
//! as slices of its bytes, in any encoding ASCII is a part of. Nothing is resolved outside the document and nothing in it
//! is expanded: a DOCTYPE is passed over, so no entity it names exists. What is not well formed is read as near to what
//! was meant as can be and counted. No system calls: host-tested in tests/xml_host.rs.
use alloc::string::String;

/// A text is given in pieces of about so many bytes, however long it is.
pub const PIECE: usize = 4096;
/// The longest reference to a character: `&#1114111;`, `&thetasym;`.
const REFERENCE: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    Start(Tag<'a>),
    /// The end of the element named, which may not be the last one begun.
    End(&'a [u8]),
    /// Text with its references (`unescape`).
    Text(&'a [u8]),
    /// The text of a CDATA section, which has none.
    Data(&'a [u8]),
}

/// An element's first tag; an `empty` one has no end of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag<'a> { pub name: &'a [u8], pub empty: bool, attributes: &'a [u8] }

/// A name without its prefix: `href` of `l:href`.
pub fn local(name: &[u8]) -> &[u8] { name.iter().rposition(|&b| b == b':').map_or(name, |at| &name[at + 1..]) }

fn space(byte: u8) -> bool { matches!(byte, b' ' | b'\t' | b'\r' | b'\n') }
fn begins_name(byte: u8) -> bool { byte.is_ascii_alphabetic() || byte == b'_' || byte == b':' || byte >= 0x80 }

impl<'a> Tag<'a> {
    /// The attributes, each with its value as it is written.
    pub fn attributes(&self) -> impl Iterator<Item = (&'a [u8], &'a [u8])> + 'a {
        let mut left = self.attributes;
        core::iter::from_fn(move || loop {
            let from = left.iter().position(|&b| !space(b) && b != b'/')?;
            left = &left[from..];
            let end = left.iter().position(|&b| space(b) || b == b'=').unwrap_or(left.len());
            let name = &left[..end];
            let after = &left[end..];
            let equals = after.iter().position(|&b| !space(b)).filter(|&at| after[at] == b'=');
            // A name without a value is passed over, and so is a value without a name.
            let Some(equals) = equals else { left = after; continue };
            let value = &after[equals + 1..];
            let value = &value[value.iter().position(|&b| !space(b)).unwrap_or(value.len())..];
            let quoted = value.first().copied().filter(|b| matches!(b, b'"' | b'\''));
            let (value, rest) = match quoted {
                Some(quote) => { let end = value[1..].iter().position(|&b| b == quote).map_or(value.len(), |at| at + 1); (&value[1..end], value.get(end + 1..).unwrap_or(&[])) }
                None => value.split_at(value.iter().position(|&b| space(b)).unwrap_or(value.len())),
            };
            left = rest;
            if !name.is_empty() { return Some((name, value)); }
        })
    }
    /// The value of the attribute with this name, whatever its prefix.
    pub fn attribute(&self, name: &str) -> Option<&'a [u8]> { self.attributes().find(|one| local(one.0) == name.as_bytes()).map(|one| one.1) }
}

pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    end: usize,
    /// Where the event given last begins.
    pub start: usize,
    /// The end of the CDATA section being read.
    data: Option<usize>,
    /// Places that were not well formed.
    pub damaged: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self { Self::within(bytes, 0, bytes.len()) }
    /// The part `from..to` of a document, from the beginning of an event of it.
    pub fn within(bytes: &'a [u8], from: usize, to: usize) -> Self {
        let end = to.min(bytes.len());
        Self { bytes, at: from.min(end), end, start: from.min(end), data: None, damaged: 0 }
    }
    /// The same, from within a CDATA section.
    pub fn in_data(mut self) -> Self { self.data = Some(self.find(self.at, b"]]>").unwrap_or(self.end)); self }
    /// Where the next event is looked for.
    pub fn at(&self) -> usize { self.at }

    fn find(&self, from: usize, what: &[u8]) -> Option<usize> {
        let bytes = &self.bytes[from.min(self.end)..self.end];
        let mut at = 0;
        while let Some(next) = bytes[at..].iter().position(|&b| b == what[0]) {
            if bytes[at + next..].starts_with(what) { return Some(from + at + next); }
            at += next + 1;
        }
        None
    }

    // Past the end of what began at `from` with an opening of `opening` bytes; to the end of all if it has none.
    fn past(&mut self, opening: usize, closing: &[u8]) {
        self.at = match self.find(self.at + opening, closing) { Some(at) => at + closing.len(), None => { self.damaged += 1; self.end } };
    }

    // Past a DOCTYPE with its own declarations between [ and ].
    fn past_declaration(&mut self) {
        let (mut at, mut quote, mut inside) = (self.at + 2, None, false);
        while at < self.end {
            let byte = self.bytes[at];
            at += 1;
            match (quote, byte) {
                (Some(open), _) => if byte == open { quote = None; },
                (None, b'"' | b'\'') => quote = Some(byte),
                (None, b'[') => inside = true,
                (None, b']') => inside = false,
                (None, b'>') if !inside => { self.at = at; return; }
                _ => {}
            }
        }
        // It never ends: only its first characters are taken for it, not the book.
        self.damaged += 1;
        self.at = (self.at + 2).min(self.end);
    }

    // Text up to `to`, a piece of it: cut after a space, or between two characters and outside a reference.
    fn piece(&mut self, to: usize) -> &'a [u8] {
        let from = self.at;
        let mut cut = to;
        if to - from > PIECE {
            let bytes = &self.bytes[from..from + PIECE];
            let late = PIECE - PIECE / 4;
            cut = from + match bytes[late..].iter().rposition(|&b| space(b)) {
                Some(at) => late + at + 1,
                None => {
                    let whole = (PIECE - 3..PIECE).rev().find(|&at| bytes[at] & 0xC0 != 0x80).unwrap_or(PIECE);
                    bytes[..whole].iter().rposition(|&b| b == b'&').filter(|&at| at + REFERENCE > whole && at > 0).unwrap_or(whole)
                }
            };
        }
        self.at = cut;
        &self.bytes[from..cut]
    }

    pub fn next(&mut self) -> Option<Event<'a>> {
        loop {
            self.start = self.at;
            if let Some(to) = self.data {
                if self.at < to { return Some(Event::Data(self.piece(to))); }
                self.data = None;
                self.at = (to + 3).min(self.end);
                continue;
            }
            if self.at >= self.end { return None; }
            let bytes = &self.bytes[self.at..self.end];
            if bytes[0] != b'<' {
                let to = self.at + bytes.iter().position(|&b| b == b'<').unwrap_or(bytes.len());
                return Some(Event::Text(self.piece(to)));
            }
            if bytes.starts_with(b"<!--") { self.past(4, b"-->"); continue; }
            if bytes.starts_with(b"<![CDATA[") {
                let to = self.find(self.at + 9, b"]]>").unwrap_or_else(|| { self.damaged += 1; self.end });
                self.at += 9;
                self.data = Some(to);
                continue;
            }
            if bytes.starts_with(b"<!") { self.past_declaration(); continue; }
            if bytes.starts_with(b"<?") { self.past(2, b"?>"); continue; }
            let ends = bytes.get(1) == Some(&b'/');
            let named = 1 + ends as usize;
            if !bytes.get(named).is_some_and(|&b| begins_name(b)) {
                // A < of the text itself.
                self.damaged += 1;
                self.at += 1;
                return Some(Event::Text(&bytes[..1]));
            }
            // The tag ends at a > outside its quotes; a < in it says it was never ended.
            let (mut quote, mut to, mut whole) = (None, named, false);
            while let Some(&byte) = bytes.get(to) {
                match (quote, byte) {
                    (_, b'<') => break,
                    (Some(open), _) => if byte == open { quote = None; },
                    (None, b'"' | b'\'') if !ends => quote = Some(byte),
                    (None, b'>') => { whole = true; break; }
                    _ => {}
                }
                to += 1;
            }
            if !whole { self.damaged += 1; }
            self.at += to + whole as usize;
            let inner = &bytes[named..to];
            let name = &inner[..inner.iter().position(|&b| space(b) || b == b'/').unwrap_or(inner.len())];
            if ends { return Some(Event::End(name)); }
            return Some(Event::Start(Tag { name, empty: inner.ends_with(b"/"), attributes: &inner[name.len()..] }));
        }
    }
}

/// The encoding a document's first line names.
pub fn declared(bytes: &[u8]) -> Option<&str> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if !bytes.starts_with(b"<?xml") { return None; }
    let end = bytes[..bytes.len().min(256)].windows(2).position(|two| two == b"?>")?;
    let tag = Tag { name: b"xml", empty: false, attributes: &bytes[5..end] };
    core::str::from_utf8(tag.attribute("encoding")?).ok()
}

/// The references XML has, and those of HTML that are met in documents that call themselves XML.
const NAMED: [(&str, char); 24] = [
    ("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\''), ("nbsp", '\u{A0}'), ("shy", '\u{AD}'), ("mdash", '—'), ("ndash", '–'), ("hellip", '…'), ("laquo", '«'), ("raquo", '»'),
    ("ldquo", '“'), ("rdquo", '”'), ("bdquo", '„'), ("lsquo", '‘'), ("rsquo", '’'), ("copy", '©'), ("reg", '®'), ("deg", '°'), ("sect", '§'), ("para", '¶'), ("middot", '·'), ("times", '×'),
];

/// `text` with its references as the characters they name; what is none stays as it is.
pub fn unescape(text: &str, out: &mut String) {
    let mut left = text;
    while let Some(at) = left.find('&') {
        out.push_str(&left[..at]);
        left = &left[at..];
        let end = left.bytes().take(REFERENCE).position(|b| b == b';');
        let ch = end.and_then(|end| {
            let name = &left[1..end];
            match name.strip_prefix('#') {
                Some(number) => match number.strip_prefix(['x', 'X']) { Some(hex) => u32::from_str_radix(hex, 16).ok(), None => number.parse().ok() }.map(|code| char::from_u32(code).unwrap_or('\u{FFFD}')),
                None => NAMED.iter().find(|one| one.0 == name).map(|one| one.1),
            }
        });
        match (ch, end) { (Some(ch), Some(end)) => { out.push(ch); left = &left[end + 1..]; } _ => { out.push('&'); left = &left[1..]; } }
    }
    out.push_str(left);
}
