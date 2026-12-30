//! Files that are ZIP archives of XML documents (259-APP-0291, 259-APP-0297): how `.ods` and `.xlsx` are read, a long
//! document a part at a time.
use crate::book::Book;
use crate::formula::At;
use crate::xml::{local, unescape, Tag};
use crate::zip;
use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;

/// The longest document inside a file that is read, in bytes.
const LARGEST: usize = 128 << 20;
// The largest document read a part at a time, and how much of it is held before a part is read.
const WHOLE: u64 = 1 << 30;
const PART: usize = 1 << 20;

/// What a file has that the book has not: what, and how many.
pub type Left = Vec<(Cow<'static, str>, usize)>;

/// A book read from a file.
pub struct Opened { pub book: Book, pub left: Left, /** The cell the cursor was at, in the sheet shown. */ pub at: At }

pub(crate) fn note(left: &mut Left, what: &'static str) { match left.iter_mut().find(|(other, _)| *other == what) { Some((_, count)) => *count += 1, None => left.push((what.into(), 1)) } }

/// Whether these are the first bytes of a ZIP archive.
pub fn is(bytes: &[u8]) -> bool { bytes.starts_with(b"PK\x03\x04") }

pub(crate) fn said<'a>(tag: &Tag<'a>, name: &str) -> Option<&'a str> { core::str::from_utf8(tag.attribute(name)?).ok() }
pub(crate) fn owned(tag: &Tag, name: &str) -> String { let mut out = String::new(); unescape(said(tag, name).unwrap_or(""), &mut out); out }

pub(crate) struct Files<'a> { pub archive: zip::Archive<'a> }
impl<'a> Files<'a> {
    /// The archive these bytes are; `broken` says what they are if they are none.
    pub fn open(bytes: &'a [u8], broken: &'static str) -> Result<Self, &'static str> {
        let limits = zip::Limits { entry: WHOLE, total: 2 * WHOLE, ratio: 2000, ..zip::Limits::PACKAGE };
        // Some have something of their maker's own after the archive's end.
        let whole = bytes.len().checked_sub(22).and_then(|last| (last.saturating_sub(0xFFFF)..=last).rev().find_map(|at| { let end = at + 22 + u16::from_le_bytes([bytes[at + 20], bytes[at + 21]]) as usize; (bytes[at..].starts_with(b"PK\x05\x06") && end <= bytes.len()).then_some(end) }));
        Ok(Self { archive: zip::Archive::open(&bytes[..whole.unwrap_or(bytes.len())], limits).map_err(|error| if matches!(error, zip::Error::Limit) { "the file is too large" } else { broken })? })
    }
    pub fn has(&self, name: &str) -> bool { self.archive.find(name).is_some() }
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, &'static str> {
        let Some(entry) = self.archive.find(name) else { return Ok(None) };
        if entry.size as usize > LARGEST { return Err("the file is too large"); }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(entry.size as usize).map_err(|_| "there is no memory for the file")?;
        self.archive.read(&entry, &mut |piece| { bytes.extend_from_slice(piece); true }).map_err(|_| "the file is damaged")?;
        Ok(Some(bytes))
    }
    /// Gives `f` the document a part at a time, each up to the end of an element `end`, a row or a text: a million cells are
    /// 150 MiB of it.
    pub fn parts(&self, name: &str, end: &'static [u8], f: &mut dyn FnMut(&[u8]) -> Result<(), &'static str>) -> Result<(), &'static str> {
        let entry = self.archive.find(name).ok_or("the file is damaged")?;
        let (mut cutter, mut result) = (Cutter { held: Vec::new(), seen: 0, depth: 0, cut: 0, end }, Ok(()));
        let read = self.archive.read(&entry, &mut |piece| { result = cutter.add(piece, f); result.is_ok() });
        result?;
        read.map_err(|_| "the file is damaged")?;
        f(&cutter.held)
    }
}

/// Cuts a document after elements of one name; OpenDocument's rows only if they are in no table in a cell or a shape.
struct Cutter { held: Vec<u8>, /** Up to here it was looked through. */ seen: usize, /** Tables begun and not ended. */ depth: usize, /** The last place to cut. */ cut: usize, end: &'static [u8] }
impl Cutter {
    fn add(&mut self, piece: &[u8], f: &mut dyn FnMut(&[u8]) -> Result<(), &'static str>) -> Result<(), &'static str> {
        if self.held.len() + piece.len() > LARGEST { return Err("the file is too large"); }
        self.held.try_reserve(piece.len()).map_err(|_| "there is no memory for the file")?;
        self.held.extend_from_slice(piece);
        if self.held.len() < PART { return Ok(()); }
        self.look();
        if self.cut < PART / 2 { return Ok(()); }
        f(&self.held[..self.cut])?;
        self.held.drain(..self.cut);
        (self.seen, self.cut) = (self.seen - self.cut, 0);
        Ok(())
    }
    // Looks at the tags that are there whole.
    fn look(&mut self) {
        // The longest tag that is looked for: with a prefix the element may have.
        const LONGEST: usize = 40;
        let tables = self.end == b"table-row";
        while let Some(at) = self.held[self.seen..].iter().position(|&b| b == b'<').map(|at| self.seen + at) {
            let tag = &self.held[at..];
            self.seen = at;
            if tag.len() < LONGEST { return; }
            let passed = |end: &[u8]| tag.windows(end.len()).position(|part| part == end).map(|found| found + end.len());
            let ends = || { let close = tag[..LONGEST].iter().position(|&b| b == b'>')?; (tag[1] == b'/' && local(tag[2..close].trim_ascii_end()) == self.end).then_some(close + 1) };
            let length = if tag.starts_with(b"<!--") { passed(b"-->") } else if tag.starts_with(b"<![CDATA[") { passed(b"]]>") } else if let Some(length) = ends() {
                if self.depth == tables as usize { self.cut = at + length; }
                Some(length)
            } else if tag.starts_with(b"</table:table>") { self.depth = self.depth.saturating_sub(1); Some(1) } else if tables && tag.starts_with(b"<table:table") && matches!(tag[12], b' ' | b'>' | b'/' | b'\t' | b'\n' | b'\r') {
                let mut quote = None;
                let end = tag.iter().position(|&b| match quote { Some(open) => { if b == open { quote = None; } false } None => { if matches!(b, b'"' | b'\'') { quote = Some(b); } b == b'>' } });
                if end.is_some_and(|end| tag[end - 1] != b'/') { self.depth += 1; }
                end
            } else { Some(1) };
            let Some(length) = length else { return };
            self.seen = at + length;
        }
        self.seen = self.held.len();
    }
}
