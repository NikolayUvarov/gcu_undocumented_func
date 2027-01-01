//! A DOC file (Word 97 to 2003, [MS-DOC]) as a book (266-APP-0280): its text by the table of pieces, its styles, the numbers
//! of its lists, its tables, notes, fields and pictures, made into a document of XHTML that `documents` shows. Fields show
//! what they gave last; macros, objects and controls are counted and never run, and nothing outside the file is looked for
//! (MC-11.5). No system calls: tested on the host by tests/read_host.rs.
use crate::book::Align;
use crate::charset::Charset;
use crate::compound::{half, wide, word, Compound, Parts, Stream, PACKED};
use crate::documents::{Documents, Kept};
use crate::flow::About;
use crate::making::{full, whole, Font, Kind, Making, Run, Shape, CELL, CELL_LINES, TABLES};
use mind::numbers::{Form, Level, List, Numbers, Scheme, LEVELS};
use alloc::borrow::Cow;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Styles, lists, pictures, and what is marked in a text, at most.
const STYLES: usize = 4096;
const LISTS: usize = 8192;
const PICTURES: usize = 65536;
const MARKS: usize = 200_000;
/// Styles one after another that one is based on, and properties that go on elsewhere.
const BASED: usize = 32;
const ELSEWHERE: usize = 4;
/// Tables within one another, and groups of shapes.
const DEEP: u32 = 16;
/// Characters gone through, some of them more than once: a damaged file may say that it has more than it has.
const GONE: usize = 64 << 20;
/// Characters taken at once.
const TAKEN: usize = 4096;
/// The page of a file that says how its text is shown.
const PAGE: usize = 512;
const NONE: u32 = u32::MAX;

/// The streams, by their numbers among a book's parts.
const MAIN: u8 = 0;
const DATA: u8 = 1;
const TABLE: u8 = 2;

// The characters of the bytes from 0x80 to 0x9F in the page the text is in; the rest are those of Unicode.
const WINDOWS_1252: [char; 32] = ['€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ'];
fn western(byte: u8) -> char { match byte { 0x80..=0x9F => WINDOWS_1252[byte as usize - 0x80], byte => byte as char } }

/// Properties one after another: the number of each and what it is set to.
struct Props<'a>(&'a [u8]);
impl<'a> Iterator for Props<'a> {
    type Item = (u16, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let name = u16::from_le_bytes([*self.0.first()?, *self.0.get(1)?]);
        let rest = &self.0[2..];
        let (from, length) = match name >> 13 {
            0 | 1 => (0, 1), 2 | 4 | 5 => (0, 2), 3 => (0, 4), 7 => (0, 3),
            _ => match name {
                0xD608 => (2, half(rest, 0).saturating_sub(1)),
                // Tabs taken away and added, when they are many.
                0xC615 if rest.first() == Some(&255) => { let gone = *rest.get(1)? as usize * 4; (1, 2 + gone + *rest.get(2 + gone)? as usize * 3) }
                _ => (1, *rest.first()? as usize),
            },
        };
        let value = rest.get(from..from + length)?;
        self.0 = &rest[from + length..];
        Some((name, value))
    }
}

/// Places in the text and what is said of what is between them (a PLC): there is one place more.
struct Plex<'a> { bytes: Cow<'a, [u8]>, count: usize, each: usize }
impl<'a> Plex<'a> {
    fn new(bytes: Cow<'a, [u8]>, each: usize) -> Self { Self { count: bytes.len().saturating_sub(4) / (4 + each), bytes, each } }
    fn from(&self, at: usize) -> u32 { word(&self.bytes, at * 4) }
    fn item(&self, at: usize) -> &[u8] { let from = (self.count + 1) * 4 + at * self.each; self.bytes.get(from..from + self.each).unwrap_or(&[]) }
    // The last one that begins at `place` or before it.
    fn find(&self, place: u32) -> Option<usize> {
        let (mut low, mut high) = (0, self.count);
        while low < high { let middle = (low + high) / 2; if self.from(middle) <= place { low = middle + 1; } else { high = middle; } }
        low.checked_sub(1)
    }
}

/// How the text is shown, by where it is in its stream: pages of 512 bytes (FKP), and which has what.
struct Pages<'a> { all: Plex<'a>, each: usize, held: usize, page: Cow<'a, [u8]> }
impl<'a> Pages<'a> {
    fn new(bytes: Cow<'a, [u8]>, each: usize) -> Self { Self { all: Plex::new(bytes, 4), each, held: usize::MAX, page: Cow::Borrowed(&[]) } }
    /// Up to where the text at `place` is shown alike, and where in the page that is said, if it is.
    fn find(&mut self, main: &Stream<'a>, place: u32) -> (u32, usize) {
        let Some(at) = self.all.find(place) else { return (self.all.from(0).max(place.saturating_add(1)), 0) };
        let next = if self.all.from(at + 1) > place { self.all.from(at + 1) } else { NONE };
        if next == NONE { return (next, 0); }
        if self.held != at { self.held = at; self.page = main.some((word(self.all.item(at), 0) & 0x3F_FFFF) as usize * PAGE, PAGE); }
        let page = &self.page[..];
        let count = page.get(PAGE - 1).map_or(0, |&count| count as usize).min((PAGE - 5) / (4 + self.each));
        let run = (0..count).rposition(|run| word(page, run * 4) <= place).filter(|run| word(page, run * 4 + 4) > place);
        match run { Some(run) => (word(page, run * 4 + 4), page[(count + 1) * 4 + run * self.each] as usize * 2), None => (next.min((0..count).map(|run| word(page, run * 4)).find(|&from| from > place).unwrap_or(next)), 0) }
    }
}

/// Text in one place of the stream, and where the properties are that all of it has.
#[derive(Clone, Copy, Default)]
struct Piece { from: u32, place: u32, wide: bool, more: (u32, u32) }

// The property that a piece names by a number of its own.
fn short(name: usize) -> Option<u16> {
    Some(match name { 0x05 => 0x2403, 0x09 => 0x2407, 0x0C => 0x260A, 0x18 => 0x2416, 0x19 => 0x2417, 0x41 => 0x0800, 0x47 => 0x0806, 0x50 => 0x0811, 0x53 => 0x2A33, 0x55 => 0x0835, 0x56 => 0x0836, 0x57 => 0x0837, 0x5B => 0x083B, 0x5C => 0x083C, 0x68 => 0x2A48, 0x73 => 0x2A53, 0x75 => 0x0855, 0x78 => 0x2640, _ => return None })
}

/// What is said of a paragraph.
#[derive(Clone, Copy, Default)]
struct Set { level: Option<u8>, align: Align, /** From 1; 0: of none. */ list: usize, depth: usize, page: bool, letter: bool, /** Within so many tables. */ tables: u32, /** It ends a row, or a cell of a table that is in another. */ row: bool, cell: bool, head: bool }

#[derive(Clone, Default)]
struct Style { kind: Kind, base: usize, set: Set, run: Run, /** What it says of characters. */ says: Vec<u8> }

/// How characters are shown, and what stands for something else among them.
#[derive(Clone, Copy, Default)]
struct Own { run: Run, gone: bool, special: bool, data: bool, place: Option<u32>, symbol: Option<(usize, u16)> }

/// What stands at a place of the text.
enum Mark { Place(String), Note { end: bool, id: usize, own: bool } }

/// A shape of a drawing; those of a group come after it, up to `last`.
#[derive(Default)]
struct Drawn { id: u32, last: usize, picture: usize, linked: bool, words: String, about: String, rule: bool, hidden: bool }

/// What a document is read with.
struct Word<'a> {
    main: Stream<'a>, data: Stream<'a>, table: Stream<'a>,
    pieces: Vec<Piece>, more: Vec<u8>,
    styles: Vec<Style>, fonts: Vec<Font>,
    /// Where the texts end, from that of the document on: the notes', the headers', one of no use, the comments', the
    /// notes' at the end, and the frames'.
    ends: [u32; 7],
    marks: Vec<(u32, Mark)>, notes: [Plex<'a>; 2],
    /// Where the sections end, and whether a page begins there.
    sections: Vec<(u32, bool)>,
    shapes: Vec<Drawn>, floating: Plex<'a>, frames: Plex<'a>, pictures: Vec<(u8, u32, u32)>,
    /// The numbers of the shapes and of those that have a text, in their order, and which they are.
    ids: Vec<(u32, usize)>, texts: Vec<(u32, usize)>,
    objects: usize, macros: bool,
}

/// What the file's first block says, and a part of the table's stream by its number there.
struct Block<'a> { bytes: Cow<'a, [u8]>, table: Stream<'a> }
impl<'a> Block<'a> {
    fn place(&self, at: usize) -> (usize, usize) { (word(&self.bytes, 0x9A + at * 8) as usize, word(&self.bytes, 0x9E + at * 8) as usize) }
    fn part(&self, at: usize) -> Cow<'a, [u8]> { let (from, length) = self.place(at); self.table.some(from, length) }
}

// Strings one after another, each with its length before it, in characters of two bytes or of one.
fn strings(bytes: &[u8]) -> Vec<Vec<u8>> {
    let double = half(bytes, 0) == 0xFFFF;
    let mut at = if double { 2 } else { 0 };
    let (count, more) = (half(bytes, at), half(bytes, at + 2));
    at += 4;
    (0..count).map_while(|_| {
        let length = if double { half(bytes, at) * 2 } else { *bytes.get(at)? as usize };
        at += if double { 2 } else { 1 };
        let one = bytes.get(at..at + length)?.to_vec();
        at += length + more;
        Some(one)
    }).collect()
}

/// One after another in a part of bytes.
struct Cursor<'a> { bytes: &'a [u8], at: usize }
impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> { let part = self.bytes.get(self.at..self.at.checked_add(length)?)?; self.at += length; Some(part) }
    fn half(&mut self) -> Option<usize> { self.take(2).map(|part| half(part, 0)) }
    /// A string with its length before it, and a null after it if it says so.
    fn string(&mut self, null: bool) -> Option<&'a [u8]> { let length = self.half()?; let part = self.take(length * 2)?; if null { self.take(2)?; } Some(part) }
    fn even(&mut self) { self.at += self.at & 1; }
}

// A record of a drawing: what it is of, its kind, and where what it holds begins and ends.
fn record(stream: &Stream, at: usize, end: usize) -> Option<(usize, usize, usize, usize)> {
    if at.checked_add(8)? > end { return None; }
    let head = stream.part(at, 8)?;
    Some((half(&head, 0), half(&head, 2), at + 8, (at + 8).saturating_add(word(&head, 4) as usize).min(end)))
}

// Where the bytes of a picture's file are in its record.
fn file(stream: &Stream, at: usize, end: usize) -> Option<(usize, usize, u8)> {
    let (of, kind, from, to) = record(stream, at, end)?;
    match kind {
        0xF007 => { let name = *stream.part(from, 36)?.get(33)? as usize; file(stream, from + 36 + name, to) }
        // One or two sums of what it is come first, and a tag if it is no EMF, WMF or PICT.
        0xF01A..=0xF01C => { let from = from + if of >> 4 & 1 == 1 { 32 } else { 16 }; (from < to).then(|| (from, to - from, PACKED)) }
        0xF018..=0xF117 => { let from = from + if of >> 4 & 1 == 1 { 33 } else { 17 }; (from < to).then(|| (from, to - from, 0)) }
        _ => None,
    }
}

impl Drawn {
    // A shape by the records it is of: the names of its properties, and what they are set to.
    fn read(stream: &Stream, mut at: usize, end: usize) -> Self {
        let mut out = Self::default();
        while let Some((of, kind, from, to)) = record(stream, at, end) {
            match kind {
                0xF00A => out.id = stream.part(from, 4).map_or(0, |bytes| word(&bytes, 0)),
                0xF00B | 0xF121 | 0xF122 => {
                    let bytes = stream.some(from, (to - from).min(256 * 1024));
                    let mut long = (of >> 4) * 6;
                    for one in bytes.chunks_exact(6).take(of >> 4) {
                        let (name, value) = (half(one, 0), word(one, 2));
                        let mut text = String::new();
                        if name & 0x8000 != 0 { if matches!(name & 0x3FFF, 0xC0 | 0x381) { text = wide(bytes.get(long..long.saturating_add(value as usize).min(bytes.len())).unwrap_or(&[])); text.truncate(text.find('\0').unwrap_or(text.len())); } long = long.saturating_add(value as usize); }
                        match name & 0x3FFF {
                            0x104 if name & 0x8000 == 0 => out.picture = value as usize,
                            0x106 => out.linked = value & 8 != 0,
                            0xC0 => out.words = text,
                            0x381 => out.about = text,
                            0x3BF => { out.rule = value & 0x0800_0800 == 0x0800_0800; out.hidden = value & 0x2_0002 == 0x2_0002; }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            at = to;
        }
        out
    }
    // The shapes of a drawing, those of a group after the group itself.
    fn all(stream: &Stream, mut at: usize, end: usize, depth: u32, out: &mut Vec<Self>) {
        while let Some((_, kind, from, to)) = record(stream, at, end) {
            if out.len() >= PICTURES { return; }
            match kind {
                0xF004 => { out.push(Self::read(stream, from, to)); let last = out.len(); out[last - 1].last = last; }
                0xF003 if depth < DEEP => {
                    let first = out.len();
                    Self::all(stream, from, to, depth + 1, out);
                    let last = out.len();
                    // The outermost group is the drawing itself.
                    if depth > 0 { if let Some(group) = out.get_mut(first) { group.last = last; } }
                }
                _ => {}
            }
            at = to;
        }
    }
}

impl<'a> Word<'a> {
    fn open(files: &Compound<'a>) -> Result<Self, String> {
        let main = files.stream("WordDocument");
        let bytes = main.some(0, 2048);
        let flags = half(&bytes, 10);
        match half(&bytes, 0) {
            0xA5EC => {}
            _ if matches!(half(&bytes, 2), 0x60..=0xBF) => return Err(String::from("a document of Word 6 or 95: of the old ones, those of Word 97 to 2003 are read")),
            _ => return Err(String::from("the document is damaged: it does not begin as one")),
        }
        if flags & 0x100 != 0 { return Err(String::from("an encrypted document")); }
        let table = files.stream(if flags & 0x200 != 0 { "1Table" } else { "0Table" });
        let block = Block { bytes, table: table.clone() };
        let mut ends = [0; 7];
        let mut end = 0u32;
        for (at, length) in [0x4C, 0x50, 0x54, 0x58, 0x5C, 0x60, 0x64].into_iter().enumerate() { end = end.saturating_add(word(&block.bytes, length).min(1 << 28)); ends[at] = end; }

        let all = block.part(33);
        let (mut more, mut within, mut at) = (Vec::new(), Vec::new(), 0);
        while all.get(at) == Some(&1) {
            let own = all.get(at + 3..at + 3 + half(&all, at + 1)).unwrap_or(&[]);
            within.push((more.len() as u32, (more.len() + own.len()) as u32));
            more.extend_from_slice(own);
            at += 3 + half(&all, at + 1);
        }
        if all.get(at) != Some(&2) { return Err(String::from("the document is damaged: it does not say where its text is")); }
        let all = Plex::new(Cow::Borrowed(all.get(at + 5..(at + 5).saturating_add(word(&all, at + 1) as usize).min(all.len())).unwrap_or(&[])), 8);
        let mut pieces: Vec<Piece> = Vec::with_capacity(all.count + 1);
        for at in 0..all.count {
            let (place, own) = (word(all.item(at), 2), half(all.item(at), 6));
            let wide = place & 0x4000_0000 == 0;
            let place = place & 0x3FFF_FFFF;
            let own = if own & 1 == 1 { within.get(own >> 1).copied().unwrap_or_default() } else if let Some(name) = short(own >> 1 & 0x7F) { let from = more.len() as u32; more.extend_from_slice(&[name as u8, (name >> 8) as u8, (own >> 8) as u8]); (from, from + 3) } else { (0, 0) };
            if pieces.last().is_none_or(|last| last.from <= all.from(at)) { pieces.push(Piece { from: all.from(at), place: if wide { place } else { place / 2 }, wide, more: own }); }
        }
        // The text ends where the last of them does.
        pieces.push(Piece { from: all.from(all.count).max(pieces.last().map_or(0, |last| last.from)), ..Piece::default() });

        let mut out = Self {
            data: files.stream("Data"), styles: Vec::new(), marks: Vec::new(), sections: Vec::new(), shapes: Vec::new(), pictures: Vec::new(), ids: Vec::new(), texts: Vec::new(),
            fonts: strings(&block.part(15)).iter().map(|font| { let name = wide(font.get(39..).unwrap_or(&[])); Font::named(name.split('\0').next().unwrap_or("")) }).collect(),
            notes: [Plex::new(block.part(3), 0), Plex::new(block.part(47), 0)],
            floating: Plex::new(block.part(40), 26), frames: Plex::new(block.part(56), 22),
            macros: files.find(0, "Macros").is_some(), objects: files.find(0, "ObjectPool").map_or(0, |pool| files.within(pool).len()),
            pieces, ends, main, table, more,
        };
        out.styled(&block.part(1));
        out.marked(&block);
        out.divided(&block);
        out.draw(&block);
        Ok(out)
    }

    fn styled(&mut self, bytes: &[u8]) {
        let head = half(bytes, 0);
        let base = half(bytes, 4);
        let mut from = Cursor { bytes, at: 2 + head };
        let mut own: Vec<Option<(Style, usize, Vec<u8>)>> = Vec::new();
        for _ in 0..half(bytes, 2).min(STYLES) {
            from.even();
            let Some(one) = from.half().and_then(|length| from.take(length)) else { break };
            let mut inner = Cursor { bytes: one, at: base };
            let name = inner.string(true).map(wide).unwrap_or_default();
            let (id, sort) = (half(one, 0) & 0xFFF, half(one, 2) & 15);
            let mut style = Style { base: half(one, 2) >> 4, kind: Kind::default(), ..Style::default() };
            // The numbers are the same in every language; the names of styles are not.
            style.kind = match id { 1..=9 => Kind::Title(id as u8 - 1), 19..=27 => Kind::Contents(id as u8 - 19), 62 => Kind::Title(0), 74 => Kind::Subtitle, 84 => Kind::Quote, _ => Kind::named(name.split(',').next().unwrap_or("")).unwrap_or_default() };
            let mut part = || { inner.even(); inner.half().and_then(|length| inner.take(length)).unwrap_or(&[]).to_vec() };
            if one.is_empty() { own.push(None); continue; }
            let set = if sort == 1 { part() } else { Vec::new() };
            if sort <= 2 { style.says = part(); }
            own.push(Some((style, sort, set)));
        }
        let none = (Style::default(), 0, Vec::new());
        for at in 0..own.len() {
            // From the first one it is based on to itself.
            let (mut line, mut next) = (Vec::new(), at);
            while let Some((style, ..)) = own.get(next).map(|one| one.as_ref().unwrap_or(&none)).filter(|_| line.len() < BASED && !line.contains(&next)) { line.push(next); next = style.base; }
            let mut out = Style::default();
            for (style, sort, set) in line.iter().rev().filter_map(|&at| own[at].as_ref()) {
                let was = out.run;
                if *sort == 1 { let mut own = Own { run: was, ..Own::default() }; own.says(&style.says, &was, &self.fonts); out.run = own.run; } else { out.says.extend_from_slice(&style.says); }
                self.read(set.get(2..).unwrap_or(&[]), &mut out.set, 0);
                out.kind = match (style.kind, out.kind) { (Kind::Text, kind @ (Kind::Title(_) | Kind::Quote)) => kind, (kind, _) => kind };
            }
            match out.set.level.take() { Some(9) if matches!(out.kind, Kind::Title(_)) => out.kind = Kind::Subtitle, Some(level @ 0..=8) => out.kind = Kind::Title(level), _ => {} }
            self.styles.push(out);
        }
    }

    // What properties say of a paragraph.
    fn read(&self, bytes: &[u8], set: &mut Set, elsewhere: usize) {
        for (name, value) in Props(bytes) {
            let byte = value.first().copied().unwrap_or(0);
            match name {
                0x2403 | 0x2461 => set.align = match byte { 1 => Align::Middle, 2 => Align::Right, _ => Align::Own },
                0x2407 => set.page = byte != 0,
                0x260A => set.depth = byte as usize,
                0x460B => { let list = half(value, 0) as i16; set.list = if list == -2047 { 0 } else { list.unsigned_abs() as usize }; }
                0x2640 => set.level = Some(byte),
                0x442C => set.letter = byte & 7 != 0,
                0x2416 => set.tables = if byte != 0 { set.tables.max(1) } else { 0 },
                0x6649 => set.tables = word(value, 0).min(DEEP),
                0x664A => set.tables = set.tables.saturating_add_signed(word(value, 0) as i32).min(DEEP),
                0x2417 | 0x244C => set.row = byte != 0,
                0x244B => set.cell = byte != 0,
                0x3404 => set.head = byte != 0,
                // The rest is said in the stream of data.
                0x6646 | 0x646B if elsewhere < ELSEWHERE => { let from = word(value, 0) as usize; let length = half(&self.data.some(from, 2), 0); self.read(&self.data.some(from + 2, length), set, elsewhere + 1); return; }
                _ => {}
            }
        }
    }

    // Names of places, and the notes.
    fn marked(&mut self, block: &Block) {
        let (names, begins) = (strings(&block.part(21)), Plex::new(block.part(22), 4));
        for (at, name) in names.iter().enumerate().take(begins.count.min(MARKS)) { self.marks.push((begins.from(at), Mark::Place(wide(name)))); }
        for (end, part) in [(false, 2), (true, 46)] {
            let all = Plex::new(block.part(part), 2);
            for at in 0..all.count.min(MARKS / 10) { self.marks.push((all.from(at), Mark::Note { end, id: at, own: half(all.item(at), 0) == 0 })); }
        }
        self.marks.retain(|mark| mark.0 < self.ends[0]);
        self.marks.sort_by_key(|mark| mark.0);
    }

    // How a section begins is said of it, and not of the one before.
    fn divided(&mut self, block: &Block) {
        let all = Plex::new(block.part(6), 12);
        for at in 1..all.count.min(MARKS) {
            let from = word(all.item(at), 2);
            let length = half(&self.main.some(from as usize, 2), 0);
            let own = if from == NONE { Cow::Borrowed(&[][..]) } else { self.main.some(from as usize + 2, length) };
            let goes_on = Props(&own).any(|(name, value)| name == 0x3009 && matches!(value[0], 0 | 1));
            self.sections.push((all.from(at), !goes_on));
        }
    }

    // The shapes beside the text, and the pictures they are filled with.
    fn draw(&mut self, block: &Block) {
        let (from, length) = block.place(50);
        let end = from.saturating_add(length).min(self.table.len());
        if length == 0 { return; }
        let Some((_, 0xF000, mut at, to)) = record(&self.table, from, end) else { return };
        while let Some((_, kind, from, end)) = record(&self.table, at, to) {
            if kind == 0xF001 { self.filled(from, end); }
            at = end;
        }
        let mut at = to;
        // The document's own drawing is the first, and the headers' the second.
        while let Some(which) = self.table.part(at, 1).filter(|_| at < end) {
            let Some((_, 0xF002, from, to)) = record(&self.table, at + 1, end) else { break };
            if which[0] == 0 { Drawn::all(&self.table, from, to, 0, &mut self.shapes); }
            at = to;
        }
        self.ids = self.shapes.iter().enumerate().map(|(at, shape)| (shape.id, at)).collect();
        // The last text is of no shape, nor are those that are free.
        self.texts = (0..self.frames.count.saturating_sub(1)).filter(|&at| half(self.frames.item(at), 8) == 0).map(|at| (word(self.frames.item(at), 14), at)).collect();
        for all in [&mut self.ids, &mut self.texts] { all.sort_unstable(); }
    }
    // The pictures of the shapes: each is in the list itself, or in the stream of the text.
    fn filled(&mut self, mut at: usize, end: usize) {
        while let Some((_, 0xF007, from, to)) = record(&self.table, at, end).filter(|_| self.pictures.len() < PICTURES) {
            let head = self.table.some(from, 36);
            let place = word(&head, 28);
            let within = file(&self.table, from + 36 + head.get(33).map_or(0, |&name| name as usize), to).map(|(from, length, packed)| (TABLE | packed, from as u32, length as u32));
            self.pictures.push(within.or_else(|| file(&self.main, place as usize, self.main.len()).filter(|_| place != NONE).map(|(from, length, packed)| (MAIN | packed, from as u32, length as u32))).unwrap_or_default());
            at = to;
        }
    }

    // The piece a place of the text is in, and where the next one begins.
    fn piece(&self, at: u32) -> Option<(Piece, u32)> {
        let next = self.pieces.partition_point(|piece| piece.from <= at);
        Some((self.pieces[next.checked_sub(1)?], self.pieces.get(next)?.from))
    }
    fn more(&self, piece: &Piece) -> &[u8] { self.more.get(piece.more.0 as usize..piece.more.1 as usize).unwrap_or(&[]) }

    // How characters are shown in a paragraph of a style: by a style of their own, and by what is said of them alone.
    fn manner(&self, style: usize, own: &[u8], more: &[u8]) -> Own {
        let base = self.styles.get(style).map_or(Run::default(), |style| style.run);
        let mut out = Own { run: base, ..Own::default() };
        if let Some(style) = Props(own).filter(|one| one.0 == 0x4A30).last().and_then(|(_, value)| self.styles.get(half(value, 0))) { out.says(&style.says, &base, &self.fonts); }
        let was = out.run;
        for one in [own, more] { out.says(one, &was, &self.fonts); }
        out
    }
}

impl Own {
    // `was`: what some of the properties are the same as, or the opposite of.
    fn says(&mut self, bytes: &[u8], was: &Run, fonts: &[Font]) {
        for (name, value) in Props(bytes) {
            let byte = value.first().copied().unwrap_or(0);
            let on = |was: bool| if byte & 0x80 == 0 { byte != 0 } else { was != (byte & 1 == 1) };
            match name {
                0x0835 => self.run.bold = on(was.bold),
                0x0836 => self.run.slanted = on(was.slanted),
                0x0837 | 0x2A53 => self.run.struck = on(was.struck),
                0x083B => self.run.capitals = on(was.capitals),
                0x083C => self.run.hidden = on(was.hidden),
                0x0811 => self.run.paged = byte != 0,
                0x2A48 => self.run.raised = match byte { 1 => 1, 2 => -1, _ => 0 },
                0x4A4F => self.run.font = fonts.get(half(value, 0)).copied().unwrap_or_default(),
                0x2A33 => self.run = *was,
                0x0800 => self.gone = byte & 1 == 1,
                0x0855 => self.special = byte & 1 == 1,
                0x0806 => self.data = byte != 0,
                0x6A03 => self.place = Some(word(value, 0)),
                0x6A09 => self.symbol = Some((half(value, 0), half(value, 2) as u16)),
                _ => {}
            }
        }
    }
}

// A level of a list, and what its number is written with.
fn level(from: &mut Cursor) -> Option<Level> {
    let head = from.take(28)?;
    from.take(head[24] as usize + head[25] as usize)?;
    let text = from.string(false)?;
    let places = head[6..15].iter().map(|&at| at as usize).take_while(|&at| at > 0);
    let places: Vec<usize> = places.collect();
    let mut own = String::new();
    for (at, ch) in wide(text).chars().enumerate() { if places.contains(&(at + 1)) && (ch as usize) < LEVELS { own.push('%'); own.push((b'1' + ch as u8) as char); } else { own.push(ch); } }
    let form = match head[4] { 1 => Form::Roman, 2 => Form::LowerRoman, 3 => Form::Letter, 4 => Form::LowerLetter, 5 => Form::Ordinal, 9 => Form::Signs, 0x16 => Form::Zero, 0x17 => Form::Bullet, 0x39 => Form::Dashes, 0x3A => Form::LowerRussian, 0x3B => Form::Russian, 0xFF => Form::Nothing, _ => Form::Decimal };
    Some(Level { start: word(head, 0), form, text: own, restart: (head[5] & 8 != 0).then_some(head[26] as u32), style: String::new(), legal: head[5] & 4 != 0, ..Level::default() })
}

fn numbers(block: &Block) -> Numbers {
    let mut out = Numbers::default();
    let (from, length) = block.place(73);
    if length == 0 { return out; }
    let bytes = block.table.some(from, usize::MAX);
    let count = half(&bytes, 0).min(LISTS);
    // Their levels come after all of them.
    let mut levels = Cursor { bytes: &bytes, at: 2 + count * 28 };
    for at in 0..count {
        let Some(head) = bytes.get(2 + at * 28..30 + at * 28) else { break };
        let mut scheme = Scheme::new(word(head, 0));
        let mut whole = true;
        for at in 0..if head[26] & 1 == 1 { 1 } else { LEVELS } { match level(&mut levels) { Some(level) => scheme.levels[at] = level, None => { whole = false; break; } } }
        out.schemes.push(scheme);
        if !whole { break; }
    }
    let bytes = block.part(74);
    let count = (word(&bytes, 0) as usize).min(LISTS);
    let mut more = Cursor { bytes: &bytes, at: 4 + count * 16 };
    for at in 0..count {
        let Some(head) = bytes.get(4 + at * 16..20 + at * 16) else { break };
        let mut list = List::new(at as u32 + 1);
        list.scheme = word(head, 0);
        if more.take(4).is_some() {
            for _ in 0..head[12] {
                let Some(own) = more.take(8) else { break };
                let (start, of) = (word(own, 0), own[4]);
                let at = (of & 15) as usize;
                let instead = if of & 0x20 != 0 { level(&mut more) } else { None };
                if at >= LEVELS { continue; }
                if of & 0x10 != 0 { list.starts[at] = Some(instead.as_ref().map_or(start, |level| level.start)); }
                if let Some(level) = instead { list.levels.push((at, level)); }
            }
        }
        out.lists.push(list);
    }
    out
}

/// What is around the text that is made now.
#[derive(Default)]
struct State { /** Of each table begun, whether a row is, and a cell. */ rows: Vec<(bool, bool)>, /** The end of the last paragraph was deleted: this one goes on in its line. */ joins: bool, gone: bool, /** The first half of a character. */ high: u16 }

/// The text being made, one paragraph after another.
struct Body<'a, 'b> { word: &'b Word<'a>, making: &'b mut Making, numbers: &'b mut Numbers, sets: Pages<'a>, runs: Pages<'a>, pictures: Vec<(u8, u32, u32)>, state: State, /** Characters that may still be gone through. */ left: usize }

impl<'a, 'b> Body<'a, 'b> {
    // Where the paragraph that begins at `from` ends.
    fn end_of(&mut self, from: u32, to: u32) -> u32 {
        let mut at = from;
        while at < to {
            let Some((piece, next)) = self.word.piece(at) else { return to };
            let each = 1 + piece.wide as u32;
            let place = piece.place + (at - piece.from) * each;
            let count = (next.min(to) - at).min(TAKEN as u32);
            let bytes = self.word.main.some(place as usize, (count * each) as usize);
            self.left = self.left.saturating_sub(count as usize);
            if self.left == 0 { return to; }
            for nth in 0..count {
                let ch = if piece.wide { half(&bytes, nth as usize * 2) } else { bytes.get(nth as usize).map_or(0, |&byte| byte as usize) };
                // The end of a page may stand within one.
                if matches!(ch, 7 | 13) || ch == 12 && self.sets.find(&self.word.main, place + nth * each).0 == place + (nth + 1) * each { self.left += (count - nth - 1) as usize; return at + nth + 1; }
            }
            at += count;
        }
        to
    }
    fn character(&self, at: u32) -> usize { self.word.piece(at).map_or(0, |(piece, _)| if piece.wide { half(&self.word.main.some((piece.place + (at - piece.from) * 2) as usize, 2), 0) } else { self.word.main.some((piece.place + at - piece.from) as usize, 1).first().map_or(0, |&byte| byte as usize) }) }

    // What is said of the paragraph whose end is at `at`: its style, and what is said beside it.
    fn set(&mut self, at: u32) -> (usize, Set) {
        let word = self.word;
        let Some((piece, _)) = word.piece(at) else { return Default::default() };
        let (_, from) = self.sets.find(&word.main, piece.place + (at - piece.from) * (1 + piece.wide as u32));
        let page = &self.sets.page[..];
        let own = if from == 0 { &[][..] } else { let length = page[from] as usize; let (from, length) = if length == 0 { (from + 2, page.get(from + 1).map_or(0, |&length| length as usize * 2)) } else { (from + 1, length * 2 - 1) }; page.get(from..(from + length).min(PAGE)).unwrap_or(&[]) };
        let more = word.more(&piece);
        let named = |bytes: &[u8]| Props(bytes).filter(|one| one.0 == 0x4600).last().map(|(_, value)| half(value, 0));
        let own_props = own.get(2..).unwrap_or(&[]);
        let style = named(more).or_else(|| named(own_props)).unwrap_or(half(own, 0));
        let mut set = word.styles.get(style).map_or(Set::default(), |style| style.set);
        for one in [own_props, more] { word.read(one, &mut set, 0); }
        (style, set)
    }

    // Whether a row's cells are shown on one line, as they are when they are several and short; whether they are of a head.
    fn is_row(&mut self, from: u32, to: u32, depth: u32) -> (bool, bool) {
        if self.making.tables() > TABLES { return (true, false); }
        let (mut at, mut cells, mut length, mut lines) = (from, 0, 0, 0);
        while at < to && self.left > 0 {
            let end = self.end_of(at, to);
            let (_, set) = self.set(end - 1);
            if set.tables > depth { return (false, false); }
            if set.tables < depth { break; }
            if set.row { return (cells > 1, set.head); }
            (length, lines) = (length + (end - at) as usize, lines + 1);
            if length > CELL * 2 && length - self.said(at, end) > CELL || lines > CELL_LINES { return (false, false); }
            if set.cell || self.character(end - 1) == 7 { (cells, length, lines) = (cells + 1, 0, 0); }
            at = end;
        }
        (cells > 1, false)
    }
    // How many of a paragraph's characters say what its fields are.
    fn said(&mut self, from: u32, to: u32) -> usize {
        let (mut count, mut says) = (0, false);
        for at in from..to { match self.character(at) { 0x13 => says = true, 0x14 | 0x15 => says = false, _ => count += says as usize } }
        self.left = self.left.saturating_sub((to - from) as usize);
        count
    }

    // The paragraphs of a text, or of a part of one.
    fn text(&mut self, from: u32, to: u32) {
        let around = core::mem::take(&mut self.state);
        let mut at = from;
        while at < to && self.left > 0 && !self.making.is_full() {
            let end = self.end_of(at, to);
            self.paragraph(at, end, to);
            at = end;
        }
        while self.state.rows.pop().is_some() { self.making.end_table(); }
        self.state = around;
    }

    fn paragraph(&mut self, from: u32, end: u32, to: u32) {
        let last = self.character(end - 1);
        let (named, set) = self.set(end - 1);
        while self.state.rows.len() > set.tables as usize { self.state.rows.pop(); self.making.end_table(); }
        for at in 1..=set.tables as usize {
            if self.state.rows.len() < at { self.making.table(); self.state.rows.push((false, false)); }
            if at == set.tables as usize && set.row { break; }
            if !self.state.rows[at - 1].0 { let (cells, head) = self.is_row(from, to, at as u32); self.making.row(cells, head); self.state.rows[at - 1].0 = true; }
            if !self.state.rows[at - 1].1 { self.making.cell(); self.state.rows[at - 1].1 = true; }
        }
        if set.row && set.tables > 0 { self.making.end_row(); if let Some(row) = self.state.rows.last_mut() { *row = (false, false); } return; }

        let word = self.word;
        let marked = matches!(last, 7 | 12 | 13);
        let text = if marked { end - 1 } else { end };
        let gone = marked && last == 13 && end < to && self.own(end - 1, named).gone;
        if !core::mem::replace(&mut self.state.joins, gone) || !self.making.is_open() { self.making.begin(Shape::default()); }
        if !gone {
            let style = word.styles.get(named);
            let kind = match (set.level, style.map_or(Kind::Text, |style| style.kind)) { _ if set.letter => Kind::Letter, (_, kind) if (1..=9).contains(&named) => kind, (Some(level @ 0..=8), _) => Kind::Title(level), (Some(_), Kind::Title(_)) => Kind::Text, (_, kind) => kind };
            // One that has nothing but the end of a section has no number.
            let listed = set.list > 0 && set.depth < LEVELS && !(last == 12 && text == from);
            let mark = if listed { self.numbers.next(set.list as u32, set.depth).map(|mark| (mark, set.depth)) } else { None };
            self.making.shaped(Shape { kind, align: set.align, mark, page: set.page });
        }
        self.characters(from, text, named);
        if gone { return; }
        self.making.end();
        if set.cell || last == 7 { self.making.end_cell(); if let Some(row) = self.state.rows.last_mut() { row.1 = false; } }
        if last == 12 && self.state.rows.is_empty() && word.sections.binary_search_by_key(&end, |one| one.0).ok().is_none_or(|at| word.sections[at].1) { self.making.end_page(); }
    }

    // How a character is shown.
    fn own(&mut self, at: u32, style: usize) -> Own {
        let word = self.word;
        let Some((piece, _)) = word.piece(at) else { return Own::default() };
        let (_, from) = self.runs.find(&word.main, piece.place + (at - piece.from) * (1 + piece.wide as u32));
        word.manner(style, said(&self.runs.page, from), word.more(&piece))
    }

    fn characters(&mut self, from: u32, to: u32, style: usize) {
        let word = self.word;
        let mut at = from;
        while at < to && self.left > 0 {
            let Some((piece, next)) = word.piece(at) else { return };
            let each = 1 + piece.wide as u32;
            let place = piece.place + (at - piece.from) * each;
            let (until, own) = self.runs.find(&word.main, place);
            let own = word.manner(style, said(&self.runs.page, own), word.more(&piece));
            let marks = &word.marks[word.marks.partition_point(|mark| mark.0 < at)..];
            let here = marks.iter().take_while(|mark| mark.0 == at).count();
            let count = (until - place).div_ceil(each).min(next.min(to).min(marks.get(here).map_or(NONE, |mark| mark.0)) - at).min(TAKEN as u32);
            let bytes = word.main.some(place as usize, (count * each) as usize);
            let unit = |nth: usize| if piece.wide { half(&bytes, nth * 2) as u16 } else { bytes.get(nth).map_or(0, |&byte| western(byte) as u16) };
            self.left = self.left.saturating_sub(count as usize);

            self.making.run = own.run;
            self.making.left.deleted += (own.gone && !self.state.gone) as usize;
            (self.state.gone, self.making.gone) = (own.gone, own.gone as usize);
            let mut linked = 0;
            for (_, mark) in &marks[..here] {
                match mark {
                    Mark::Place(name) => self.making.anchor(name),
                    &Mark::Note { end, id, own } => {
                        self.making.note(end, id as i64, own, |number| if end { Form::LowerRoman } else { Form::Decimal }.write(number));
                        // A mark of its own is what stands there, up to a space.
                        if own { linked = (0..count as usize).find(|&nth| matches!(unit(nth), 9 | 32)).unwrap_or(count as usize).max(1); }
                    }
                }
            }
            let links = self.making.links();
            let mut text = String::new();
            for nth in 0..count as usize {
                if linked > 0 && nth == linked && links > 0 { self.making.put(&core::mem::take(&mut text)); self.making.end_link(); self.making.run = own.run; }
                self.unit(unit(nth), at + nth as u32, &own, &mut text);
            }
            self.making.put(&text);
            if linked >= count as usize && links > 0 { self.making.end_link(); }
            self.making.gone = 0;
            at += count;
        }
    }

    fn unit(&mut self, unit: u16, at: u32, own: &Own, text: &mut String) {
        let high = core::mem::take(&mut self.state.high);
        match unit {
            0xD800..=0xDBFF => { self.state.high = unit; return; }
            0xDC00..=0xDFFF => { if high != 0 { text.push(char::from_u32(0x1_0000 + ((high as u32 & 0x3FF) << 10) + (unit as u32 & 0x3FF)).unwrap_or('\u{FFFD}')); } return; }
            0x3C | 0x3E if own.special => return,
            0x28 if own.special => if own.symbol.is_none() { text.push('('); return; },
            0x20.. => { text.push(char::from_u32(unit as u32).unwrap_or('\u{FFFD}')); return; }
            0x1E => { text.push('-'); return; }
            0x1F => return,
            9 => { text.push('\t'); return; }
            _ => {}
        }
        self.making.put(&core::mem::take(text));
        match unit {
            0x28 => if let Some((font, ch)) = own.symbol { self.making.symbol(self.word.fonts.get(font).copied().unwrap_or_default(), char::from_u32(ch as u32).unwrap_or(' ')); },
            1 => match own.place { Some(from) if own.data => self.form(from), Some(from) => self.picture(from), None => {} },
            5 => self.making.left.comments += 1,
            8 => if !self.making.is_saying() { self.floating(at); },
            11 | 14 => self.making.end_line(),
            12 => self.making.end_page(),
            0x13 => self.making.field(),
            0x14 => self.making.field_gives(),
            0x15 => self.making.end_field(),
            _ => {}
        }
    }

    // What a field of a form is set to: 25 stands for what it is at first.
    fn form(&mut self, from: u32) {
        let head = self.word.data.some(from as usize, 6);
        let bytes = self.word.data.some(from as usize + half(&head, 4), (word(&head, 0) as usize).min(PAGE * 128));
        let mut data = Cursor { bytes: &bytes, at: 0 };
        let Some(head) = data.take(10).filter(|head| word(head, 0) == NONE) else { return };
        let (sort, set) = (head[4] & 3, (head[4] >> 2 & 31) as usize);
        if data.string(true).is_none() || sort == 0 { return; }
        let usual = data.half().unwrap_or(0);
        let set = if set == 25 { usual } else { set };
        if sort == 1 { self.making.field_box(set == 1); return; }
        for _ in 0..5 { if data.string(true).is_none() { return; } }
        for choice in strings(bytes.get(data.at..).unwrap_or(&[])) { self.making.field_choice(&wide(&choice)); }
        self.making.field_chosen(set);
    }

    fn shown(&mut self, one: (u8, u32, u32), about: &str) {
        if one.2 == 0 || self.pictures.len() >= PICTURES { self.making.picture(None, about); return; }
        if self.pictures.last() != Some(&one) { self.pictures.push(one); }
        self.making.picture(Some(&format!("{}", self.pictures.len() - 1)), about);
    }

    // A picture that stands in the text as a character.
    fn picture(&mut self, from: u32) {
        let data = &self.word.data;
        let Some(head) = data.part(from as usize, 68) else { return };
        let end = (from as usize).saturating_add(word(&head, 0) as usize).min(data.len());
        let mut at = from as usize + half(&head, 4);
        if half(&head, 6) == 0x66 { at += 1 + data.some(at, 1).first().map_or(0, |&name| name as usize); }
        let Some((_, 0xF004, inner, to)) = record(data, at, end) else { return };
        let shape = Drawn::read(data, inner, to);
        if shape.rule { self.making.rule(); return; }
        if !shape.words.is_empty() { self.making.drawn(&shape.words); return; }
        at = to;
        let mut one = None;
        while let Some((.., to)) = record(data, at, end).filter(|_| one.is_none()) { one = file(data, at, end); at = to; }
        match one {
            Some((from, length, packed)) => self.shown((DATA | packed, from as u32, length as u32), &shape.about),
            None => { self.making.left.outside += shape.linked as usize; if shape.linked || shape.picture > 0 { self.making.picture(None, &shape.about); } }
        }
    }

    // What is drawn beside the text: a shape, or a group of them, with their pictures, words and texts.
    fn floating(&mut self, at: u32) {
        let word = self.word;
        let find = |all: &[(u32, usize)], id: u32| all.binary_search_by_key(&id, |one| one.0).ok().map(|at| all[at].1);
        let Some(first) = word.floating.find(at).filter(|&nth| at < word.ends[0] && word.floating.from(nth) == at).and_then(|nth| find(&word.ids, self::word(word.floating.item(nth), 0))) else { return };
        for shape in word.shapes.get(first..word.shapes[first].last).unwrap_or(&[]).iter().filter(|shape| !shape.hidden) {
            self.left = self.left.saturating_sub(1);
            self.making.floats(true);
            if shape.rule { self.making.rule(); }
            if let Some(&one) = shape.picture.checked_sub(1).and_then(|at| word.pictures.get(at)) { self.shown(one, &shape.about); }
            if !shape.words.is_empty() { self.making.drawn(&shape.words); }
            self.making.floats(false);
            let Some(text) = find(&word.texts, shape.id) else { continue };
            let of = |at: usize| word.ends[5].saturating_add(word.frames.from(at)).min(word.ends[6]);
            if self.making.frame() { self.text(of(text), of(text + 1)); self.making.end_frame(); }
        }
    }
}

// What the page of a run says of its characters.
fn said(page: &[u8], from: usize) -> &[u8] { if from == 0 { return &[]; } page.get(from + 1..(from + 1 + page[from] as usize).min(PAGE)).unwrap_or(&[]) }

/// The book of a compound file; `most`: the bytes of the largest file that is read.
pub fn book(bytes: Vec<u8>, most: usize) -> Result<Documents, String> {
    let files = Compound::open(&bytes)?;
    let has = |name: &str| files.find(0, name).is_some();
    // An encrypted DOCX may have a stream of that name as well, with nothing in it.
    if has("EncryptedPackage") { return Err(String::from("an encrypted document")); }
    if !has("WordDocument") {
        return Err(String::from(if has("Workbook") || has("Book") { "a spreadsheet, not a text" } else if has("PowerPoint Document") { "a presentation, not a text" } else { "a file of an old office program that is not a text" }));
    }
    let word = Word::open(&files)?;
    let first = word.main.some(0, 2048);
    let block = Block { bytes: first, table: word.table.clone() };
    let mut numbers = numbers(&block);
    let mut making = Making::default();
    (making.left.macros, making.left.objects) = (word.macros, word.objects);
    let mut body = Body { word: &word, making: &mut making, numbers: &mut numbers, sets: Pages::new(block.part(13), 13), runs: Pages::new(block.part(12), 1), pictures: word.pictures.clone(), state: State::default(), left: GONE };
    body.text(word.pieces[0].from, word.ends[0]);
    if body.making.is_full() { return Err(full()); }
    let made = body.making.finish();
    // The notes, in the order they are referred to in.
    let mut texts = Vec::new();
    for at in 0..body.making.notes.len() {
        let (end, id) = (body.making.notes[at].end, body.making.notes[at].id as usize);
        let (all, from, to) = if end { (&word.notes[1], word.ends[4], word.ends[5]) } else { (&word.notes[0], word.ends[0], word.ends[1]) };
        if id >= all.count { continue; }
        let label = body.making.notes[at].label.clone();
        body.making.prefix(&label);
        body.text(from.saturating_add(all.from(id)).min(to), from.saturating_add(all.from(id + 1)).min(to));
        texts.push((at, body.making.finish()));
    }
    let damaged = (body.left == 0) as usize;
    let pictures = body.pictures;
    // A control is an object of the pool as well.
    making.left.objects = making.left.objects.saturating_sub(making.left.controls);
    let made = whole(made, texts)?;
    let about = about(&files.stream("\u{5}SummaryInformation").some(0, 1 << 20));
    let streams = alloc::vec![word.main.runs.clone(), word.data.runs.clone(), word.table.runs.clone()];
    drop((word, block, files));
    let mut book = Documents::made("DOC", most, about, "", made, Kept::Parts(Parts { file: bytes, streams, all: pictures }), making.left.said());
    book.damaged += damaged;
    Ok(book)
}

// What a document says of itself: a name without a title is of who wrote it, and says nothing of the text.
fn about(bytes: &[u8]) -> About {
    let mut out = About::default();
    let part = bytes.get(word(bytes, 44) as usize..).unwrap_or(&[]);
    let find = |name: u32| (0..(word(part, 4) as usize).min(256)).find(|&at| word(part, 8 + at * 8) == name).and_then(|at| part.get(word(part, 12 + at * 8) as usize..));
    let page = find(1).map_or(0, |value| half(value, 4));
    let text = |name: u32| {
        let Some(value) = find(name) else { return String::new() };
        let length = word(value, 4) as usize;
        let bytes = |length: usize| value.get(8..8usize.saturating_add(length).min(value.len())).unwrap_or(&[]);
        let text = match (word(value, 0), page) { (31, _) => wide(bytes(length.saturating_mul(2))), (30, 1200) => wide(bytes(length)), (30, 1251) => Charset::Windows1251.decode(bytes(length)), (30, 65001) => String::from_utf8_lossy(bytes(length)).into_owned(), (30, _) => bytes(length).iter().map(|&byte| western(byte)).collect(), _ => String::new() };
        String::from(text.split('\0').next().unwrap_or("").trim())
    };
    out.title = text(2);
    let author = text(4);
    if !out.title.is_empty() && !author.is_empty() { out.authors.push(author); }
    out
}
