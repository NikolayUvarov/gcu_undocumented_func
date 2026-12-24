//! A FictionBook 2 file as a book (266-APP-0275): the page of its description, then its sections as chapters, with their
//! titles, emphasis, verse, citations, notes and pictures (266-APP-0276), and the contents they make. The document is gone through once, when it
//! is opened, to find where the chapters begin; a chapter is read from there when it is shown. A file that is not well
//! formed is read as far as it goes. No system calls: tested on the host by tests/read_host.rs.
use crate::book::{Block, Book, Entry, Look, Place, Span, Target, Tone};
use crate::charset::{self, Charset};
use crate::flow::{add, sized, titled, About, Flow, PEOPLE, STRING};
use alloc::borrow::Cow;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::xml::{self, local, Event, Reader, Tag};

/// A chapter longer than this goes on as another at its next paragraph, and by the second number wherever it is.
const PIECE: usize = 32 * 1024;
const PIECE_MOST: usize = 64 * 1024;
/// Chapters begun by a title, places linked to, and elements within one another, at most.
const CHAPTERS: usize = 20_000;
const IDS: usize = 100_000;
const DEEPEST: usize = 48;
/// Pictures in a document.
const PICTURES: usize = 20_000;
/// The part of a note that is shown over the page.
const NOTE: usize = 6 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Name { Body, Section, Title, Epigraph, Cite, Poem, Stanza, Annotation, Table, P, V, Subtitle, Author, Row, Cell, Strong, Emphasis, Code, Struck, Link, /** A link to a note. */ Note, Line, Image }

fn named(tag: &[u8]) -> Option<Name> {
    Some(match local(tag) {
        b"body" => Name::Body, b"section" => Name::Section, b"title" => Name::Title, b"epigraph" => Name::Epigraph, b"cite" => Name::Cite, b"poem" => Name::Poem, b"stanza" => Name::Stanza, b"annotation" => Name::Annotation, b"table" => Name::Table,
        b"p" => Name::P, b"v" => Name::V, b"subtitle" => Name::Subtitle, b"text-author" | b"date" => Name::Author, b"tr" => Name::Row, b"td" | b"th" => Name::Cell,
        b"strong" => Name::Strong, b"emphasis" => Name::Emphasis, b"code" => Name::Code, b"strikethrough" => Name::Struck, b"a" => Name::Link, b"empty-line" => Name::Line, b"image" => Name::Image,
        _ => return None,
    })
}

impl Name {
    /// It holds paragraphs.
    fn holds(self) -> bool { matches!(self, Name::Body | Name::Section | Name::Title | Name::Epigraph | Name::Cite | Name::Poem | Name::Stanza | Name::Annotation | Name::Table) }
    /// It is a paragraph.
    fn is_block(self) -> bool { matches!(self, Name::P | Name::V | Name::Subtitle | Name::Author | Name::Row) }
}

/// An element begun: for one within a paragraph, the character it began at, and where in the document its tag is.
#[derive(Clone, Copy)]
struct Open { name: Name, at: u32, tag: u32 }

/// What is begun at some place of the document, enough to read on from there.
#[derive(Clone, Default)]
struct State { open: Vec<Open>, gap: bool, notes: bool, data: bool }

impl State {
    fn within(&self, name: Name) -> usize { self.open.iter().filter(|open| open.name == name).count() }
    fn block(&self) -> Option<Name> { self.open.iter().rev().map(|open| open.name).find(|name| name.is_block()) }
    // The title of a section or of the body, not of a poem or a note.
    fn heads(&self) -> bool { !self.open.iter().any(|open| matches!(open.name, Name::Poem | Name::Stanza)) && !(self.notes && self.within(Name::Section) > 0) }
}

/// The document's events made into blocks.
struct Walk { charset: Charset, state: State, flow: Flow }

impl Walk {
    fn new(charset: Charset, state: State) -> Self { let mut walk = Self { charset, state, flow: Flow::default() }; walk.begin(); walk }

    // A chapter begins here, perhaps within a paragraph.
    fn begin(&mut self) {
        self.flow = Flow::default();
        for open in &mut self.state.open { open.at = 0; }
        if let Some(name) = self.state.block() {
            let gap = core::mem::take(&mut self.state.gap);
            let block = self.new_block(name);
            self.flow.open(Block { gap: false, indent: false, ..block });
            self.state.gap = gap;
        }
    }

    fn new_block(&mut self, name: Name) -> Block {
        let state = &self.state;
        let titled = state.within(Name::Title) > 0;
        let look = match name { _ if titled => if state.heads() { Look::Title } else if state.notes && state.within(Name::Poem) == 0 { Look::Text } else { Look::Subtitle }, Name::V => Look::Verse, Name::Subtitle => Look::Subtitle, Name::Author => Look::Author, _ => Look::Text };
        let aside = state.within(Name::Epigraph) > 0;
        let inset = if look == Look::Title { 0 } else { state.within(Name::Cite) + 2 * state.within(Name::Poem).min(1) };
        Block { gap: core::mem::take(&mut self.state.gap), indent: look == Look::Text && name == Name::P && !aside && !titled, look, inset, aside, ..Block::default() }
    }

    fn open_block(&mut self, name: Name) { let block = self.new_block(name); self.flow.open(block); }

    fn close_block(&mut self) {
        let strong = self.state.within(Name::Title) > 0;
        if let Some(block) = self.flow.block.as_mut().filter(|block| strong && block.look == Look::Text) { block.spans.push(Span { from: 0, to: usize::MAX, tone: Tone::Strong }); }
        if let Some(empty) = self.flow.close() { self.state.gap |= empty.gap; }
    }

    // The innermost element begun ends.
    fn pop(&mut self) {
        let Some(open) = self.state.open.pop() else { return };
        let tone = match open.name { Name::Strong => Tone::Strong, Name::Emphasis => Tone::Emphasis, Name::Code => Tone::Code, Name::Struck => Tone::Struck, Name::Link | Name::Note => Tone::Link(open.tag as usize), _ => {
            if open.name.is_block() { self.close_block(); }
            if open.name.holds() || open.name == Name::Subtitle { self.state.gap = true; }
            return;
        } };
        let from = open.at as usize;
        if self.flow.length <= from { return; }
        // A bare number, small and raised in print, is told from the word before it.
        if open.name == Name::Note && self.flow.since(from).all(|ch| ch.is_ascii_digit() || ch == '*') {
            self.flow.insert(from, '[');
            self.flow.plain("]");
        }
        let to = self.flow.length;
        if let Some(block) = &mut self.flow.block { block.spans.push(Span { from, to, tone }); }
    }

    // A paragraph that was not ended ends where another begins.
    fn end_block(&mut self) { if let Some(at) = self.state.open.iter().rposition(|open| open.name.is_block()) { while self.state.open.len() > at { self.pop(); } } }

    // Past the deepest an element is passed over, but not what it holds: there is always room for a paragraph.
    fn push(&mut self, name: Name, tag: usize) {
        let most = if name.holds() { DEEPEST } else { DEEPEST + 16 };
        if self.state.open.len() < most { self.state.open.push(Open { name, at: self.flow.length as u32, tag: tag as u32 }); }
    }

    fn start(&mut self, name: Name, tag: &Tag, at: usize) {
        if name.holds() {
            self.end_block();
            self.state.gap |= name != Name::Body;
            self.push(name, at);
        } else if name.is_block() {
            self.end_block();
            self.state.gap |= name == Name::Subtitle;
            self.push(name, at);
            self.open_block(name);
        } else {
            match name {
                Name::Line => { self.end_block(); self.state.gap = true; }
                Name::Cell => if self.flow.length > 0 { self.flow.plain(" │ "); },
                Name::Image => self.picture(tag, at),
                Name::Link if tag.attribute("type") == Some(b"note") => { self.in_block(); self.push(Name::Note, at); }
                _ => { self.in_block(); self.push(name, at); }
            }
        }
        if tag.empty { self.end(name); }
    }

    fn end(&mut self, name: Name) {
        let begun = |open: &Open| open.name == name || name == Name::Link && open.name == Name::Note;
        if let Some(at) = self.state.open.iter().rposition(begun) { while self.state.open.len() > at { self.pop(); } }
    }

    // Text in no paragraph makes one.
    fn in_block(&mut self) { if self.flow.block.is_none() { self.push(Name::P, 0); self.open_block(Name::P); } }

    fn picture(&mut self, tag: &Tag, at: usize) {
        let words = ["alt", "title"].into_iter().filter_map(|name| tag.attribute(name)).map(|value| string(self.charset, value)).find(|words| !words.is_empty());
        let alone = self.flow.block.is_none();
        if alone { self.state.gap = true; self.push(Name::Row, at); self.open_block(Name::Row); }
        self.flow.picture(words, at);
        if let Some(block) = self.flow.block.as_mut().filter(|_| alone) { block.look = Look::Picture; }
        if alone { self.end_block(); self.state.gap = true; }
    }

    fn text(&mut self, bytes: &[u8], data: bool) {
        if self.flow.block.is_none() {
            if bytes.iter().all(u8::is_ascii_whitespace) { return; }
            self.in_block();
        }
        self.flow.text(&decoded(self.charset, bytes, data));
    }

    fn event(&mut self, event: &Event, at: usize) {
        match event {
            Event::Start(tag) => if let Some(name) = named(tag.name) { self.start(name, tag, at); },
            Event::End(tag) => if let Some(name) = named(tag) { self.end(name); },
            Event::Text(text) => self.text(text, false),
            Event::Data(text) => self.text(text, true),
        }
    }

    fn finish(mut self) -> (Vec<Block>, usize) { self.end_block(); (self.flow.blocks, self.flow.count) }
}

fn decoded(charset: Charset, bytes: &[u8], data: bool) -> Cow<'_, str> {
    let text = match core::str::from_utf8(bytes) { Ok(text) if charset == Charset::Utf8 || bytes.is_ascii() => Cow::Borrowed(text), _ => Cow::Owned(charset.decode(bytes)) };
    if data || !bytes.contains(&b'&') { return text; }
    let mut out = String::with_capacity(text.len());
    xml::unescape(&text, &mut out);
    Cow::Owned(out)
}

// A short text of the document on one line.
fn string(charset: Charset, bytes: &[u8]) -> String { let mut out = String::new(); add(&mut out, &decoded(charset, &bytes[..bytes.len().min(STRING * 2)], false)); out.truncate(out.trim_end().len()); out }

/// What the description says.
#[derive(Default)]
struct Info { about: About, annotation: Option<(usize, usize)>, /** Its picture's tag. */ cover: Option<usize> }

/// The document from where `state` is begun to `to`.
struct Chapter { from: usize, to: usize, joined: bool, state: State }

/// An element that may be linked to: its name's place in the document, its tag's, and its own in the book.
struct Id { name: (u32, u32), tag: usize, place: Place, note: bool }

/// A picture's file in Base64: its name's place in the document, and its own.
struct Binary { name: (u32, u32), from: usize, to: usize }

pub struct Fb2 { bytes: Vec<u8>, charset: Charset, /** The document was in UTF-16. */ wide: Option<Charset>, info: Info, /** The first chapter is the description's page. */ described: bool, chapters: Vec<Chapter>, contents: Vec<Entry>, ids: Vec<Id>, binaries: Vec<Binary>, damaged: usize }

/// Whether `bytes` are a FictionBook document, in UTF-16 too.
pub fn is(bytes: &[u8]) -> bool {
    let start: Vec<u8> = bytes[..bytes.len().min(4096)].iter().copied().filter(|&b| b != 0).collect();
    start.windows(12).any(|part| part == b"<FictionBook" || part == b":FictionBook")
}

impl Fb2 {
    pub fn new(bytes: Vec<u8>, charset: Option<Charset>) -> Self {
        // UTF-16 is known for sure, and no other can be read as it; its tags are found once it is made UTF-8.
        let found = encoding(&bytes);
        let wide = Some(found).filter(|found| found.unit() == 2);
        let (charset, bytes) = match wide { Some(wide) => (Charset::Utf8, narrow(&bytes, wide)), None => (charset.filter(|charset| charset.unit() == 1).unwrap_or(found), bytes) };
        let mut book = Self { bytes: Vec::new(), charset, wide, info: Info::default(), described: false, chapters: Vec::new(), contents: Vec::new(), ids: Vec::new(), binaries: Vec::new(), damaged: 0 };
        book.go_through(&bytes);
        book.bytes = bytes;
        book
    }

    // The document once from end to end: the description, where the chapters begin, the contents and what is linked to.
    fn go_through(&mut self, bytes: &[u8]) {
        let mut reader = Reader::new(bytes);
        // The body begun, and how many were before it.
        let (mut inside, mut bodies) = (false, 0);
        let mut walk = Walk::new(self.charset, State::default());
        // The title begun: its first block and its depth. The first of the ids whose place is not known yet.
        let (mut title, mut unplaced) = (None::<(usize, usize)>, 0);
        while let Some(event) = reader.next() {
            let at = reader.start;
            if !inside {
                match event {
                    Event::Start(tag) if local(tag.name) == b"description" && bodies == 0 && !tag.empty => { self.describe(bytes, &mut reader); continue; }
                    Event::Start(tag) if named(tag.name) == Some(Name::Body) && !tag.empty => {
                        walk.state = State { notes: bodies > 0 && tag.attribute("name").is_some(), ..State::default() };
                        self.cut(&mut walk, at, false);
                        (inside, bodies) = (true, bodies + 1);
                    }
                    Event::Start(tag) if local(tag.name) == b"binary" => {
                        if let (Some(id), true) = (tag.attribute("id"), !tag.empty && self.binaries.len() < PICTURES) { self.binaries.push(Binary { name: part(bytes, id), from: reader.at(), to: reader.at() }); }
                        continue;
                    }
                    Event::End(name) if local(name) == b"binary" => { if let Some(last) = self.binaries.last_mut().filter(|last| last.to == last.from) { last.to = at; } continue; }
                    _ => continue,
                }
            }
            let name = match &event { Event::Start(tag) => named(tag.name), Event::End(tag) => named(tag), _ => None };
            let far = at - self.chapters.last().map_or(0, |chapter| chapter.from);
            match event {
                Event::Start(tag) => {
                    if name.is_some_and(|name| name.holds() || name.is_block()) { walk.end_block(); }
                    let heads = name == Some(Name::Title) && matches!(walk.state.open.last(), Some(open) if matches!(open.name, Name::Section | Name::Body)) && walk.state.heads();
                    // A title begins a chapter, but for one that stands right under another.
                    if heads && walk.flow.blocks.iter().any(|block| block.look != Look::Title) && self.chapters.len() < CHAPTERS { self.cut(&mut walk, at, false); }
                    else if far >= PIECE && walk.flow.block.is_none() && walk.state.within(Name::Title) == 0 || far >= PIECE_MOST { self.cut(&mut walk, at, true); }
                    if heads { title = Some((walk.flow.blocks.len(), walk.state.within(Name::Section).saturating_sub(1))); }
                    if let Some(id) = tag.attribute("id").filter(|id| !id.is_empty()) {
                        if self.ids.len() < IDS {
                            self.ids.push(Id { name: part(bytes, id), tag: at, place: Place::default(), note: walk.state.notes });
                        }
                    }
                    walk.event(&event, at);
                }
                Event::Text(_) | Event::Data(_) => {
                    if far >= PIECE_MOST && walk.flow.block.is_some() {
                        walk.state.data = matches!(event, Event::Data(_));
                        self.cut(&mut walk, at, true);
                        walk.state.data = false;
                    }
                    walk.event(&event, at);
                }
                Event::End(_) => {
                    walk.event(&event, at);
                    if name == Some(Name::Body) {
                        inside = false;
                        if let Some(chapter) = self.chapters.last_mut() { chapter.to = at; }
                    }
                }
            }
            let chapter = self.chapters.len().saturating_sub(1);
            if walk.state.within(Name::Title) == 0 {
                if let Some((from, depth)) = title.take() { self.entry(&walk.flow.blocks[from.min(walk.flow.blocks.len())..], chapter, depth); }
            }
            if unplaced < self.ids.len() && (walk.flow.block.is_some() || !inside) {
                let at = walk.flow.block.as_ref().map_or(walk.flow.count, |block| block.at + walk.flow.length);
                for id in &mut self.ids[unplaced..] { id.place = Place { chapter, at }; }
                unplaced = self.ids.len();
            }
        }
        if inside { if let Some(chapter) = self.chapters.last_mut() { chapter.to = bytes.len(); } }
        let last = self.chapters.len().saturating_sub(1);
        for id in &mut self.ids[unplaced..] { id.place = Place { chapter: last, at: walk.flow.count }; }
        self.ids.sort_by(|a, b| of(bytes, a.name).cmp(of(bytes, b.name)));
        self.binaries.sort_by(|a, b| of(bytes, a.name).cmp(of(bytes, b.name)));
        self.damaged = reader.damaged;
        // The page of the description is before them all.
        self.described = !self.info.about.is_empty() || self.info.cover.is_some() || self.info.annotation.is_some_and(|(from, to)| from < to);
        if self.described {
            let (from, to) = self.info.annotation.unwrap_or((0, 0));
            self.chapters.insert(0, Chapter { from, to: to.min(from + PIECE_MOST), joined: false, state: State { open: alloc::vec![Open { name: Name::Annotation, at: 0, tag: 0 }], gap: true, ..State::default() } });
            for place in self.ids.iter_mut().map(|id| &mut id.place).chain(self.contents.iter_mut().map(|entry| &mut entry.place)) { place.chapter += 1; }
            self.contents.insert(0, Entry { title: if self.info.about.title.is_empty() { String::from("About the book") } else { self.info.about.title.clone() }, ..Entry::default() });
        }
        if self.chapters.is_empty() { self.chapters.push(Chapter { from: 0, to: 0, joined: false, state: State::default() }); }
    }

    // A chapter begins at `at`, unless the last one has nothing yet: then it begins there.
    fn cut(&mut self, walk: &mut Walk, at: usize, joined: bool) {
        let empty = walk.flow.blocks.is_empty() && walk.flow.length == 0;
        if let Some(last) = self.chapters.last_mut() {
            if empty && last.to == usize::MAX { (last.from, last.state, last.joined) = (at, walk.state.clone(), last.joined && joined); walk.begin(); return; }
            last.to = last.to.min(at);
        }
        self.chapters.push(Chapter { from: at, to: usize::MAX, joined, state: walk.state.clone() });
        walk.begin();
    }

    fn entry(&mut self, blocks: &[Block], chapter: usize, depth: usize) {
        let Some(first) = blocks.first() else { return };
        if self.contents.len() < CHAPTERS { self.contents.push(Entry { title: titled(blocks), depth, place: Place { chapter, at: first.at } }); }
    }

    // The description, from its first tag on: what the book is, not what its file or its paper edition are.
    fn describe<'a>(&mut self, bytes: &'a [u8], reader: &mut Reader<'a>) {
        let (mut path, mut person): (Vec<&[u8]>, [String; 4]) = (Vec::new(), Default::default());
        while let Some(event) = reader.next() {
            let info = path.first() == Some(&&b"title-info"[..]);
            match event {
                Event::Start(tag) => {
                    let name = local(tag.name);
                    // It was never ended: what begins here is the book.
                    if name == b"body" { *reader = Reader::within(bytes, reader.start, bytes.len()); return; }
                    if info && path.len() == 1 && name == b"sequence" && self.info.about.series.len() < PEOPLE {
                        let value = |name| tag.attribute(name).map_or(String::new(), |value| string(self.charset, value));
                        let (name, number) = (value("name"), value("number"));
                        if !name.is_empty() { self.info.about.series.push(if number.is_empty() { name } else { format!("{}, {}", name, number) }); }
                    }
                    if info && path[1..] == [b"coverpage"] && name == b"image" && self.info.cover.is_none() { self.info.cover = Some(reader.start); }
                    if info && path.len() == 1 && name == b"annotation" { self.info.annotation = Some((reader.at(), reader.at())); }
                    if !tag.empty && path.len() < DEEPEST { path.push(name); }
                }
                Event::End(name) => {
                    let name = local(name);
                    if name == b"description" { return; }
                    let Some(at) = path.iter().rposition(|open| *open == name) else { continue };
                    path.truncate(at);
                    if !info || at != 1 { continue; }
                    match name {
                        b"annotation" => if let Some(annotation) = &mut self.info.annotation { annotation.1 = reader.start; },
                        b"author" | b"translator" => {
                            let [first, middle, last, nick] = core::mem::take(&mut person);
                            let whole: Vec<String> = [first, middle, last].into_iter().filter(|part| !part.trim().is_empty()).map(|part| String::from(part.trim())).collect();
                            let whole = if whole.is_empty() { String::from(nick.trim()) } else { whole.join(" ") };
                            let to = if name == b"author" { &mut self.info.about.authors } else { &mut self.info.about.translators };
                            if !whole.is_empty() && to.len() < PEOPLE { to.push(whole); }
                        }
                        _ => {}
                    }
                }
                Event::Text(text) | Event::Data(text) if info => {
                    let to = match path[1..] {
                        [b"book-title"] => &mut self.info.about.title,
                        [b"date"] => &mut self.info.about.date,
                        [b"author" | b"translator", part] => match part { b"first-name" => &mut person[0], b"middle-name" => &mut person[1], b"last-name" => &mut person[2], b"nickname" => &mut person[3], _ => continue },
                        _ => continue,
                    };
                    add(to, &decoded(self.charset, text, matches!(event, Event::Data(_))));
                }
                _ => {}
            }
        }
    }

    fn reader(&self, chapter: &Chapter) -> Reader<'_> { let reader = Reader::within(&self.bytes, chapter.from, chapter.to); if chapter.state.data { reader.in_data() } else { reader } }

    fn find(&self, id: &[u8]) -> Option<&Id> { self.ids.binary_search_by(|have| of(&self.bytes, have.name).cmp(id)).ok().map(|at| &self.ids[at]) }

    fn tag(&self, at: usize) -> Option<Tag<'_>> { match Reader::within(&self.bytes, at, self.bytes.len()).next() { Some(Event::Start(tag)) => Some(tag), _ => None } }

    // The picture's file, in Base64, that an image's tag names.
    fn binary(&self, image: &Tag) -> Option<&[u8]> {
        let id = image.attribute("href")?.trim_ascii().strip_prefix(b"#")?;
        self.binaries.binary_search_by(|have| of(&self.bytes, have.name).cmp(id)).ok().map(|at| &self.bytes[self.binaries[at].from..self.binaries[at].to])
    }

    // The first bytes of the picture at a link, none if it is not in the book.
    fn head(&self, link: usize, most: usize) -> Option<Vec<u8>> { self.tag(link).filter(|tag| named(tag.name) == Some(Name::Image)).map(|tag| self.binary(&tag).map_or(Vec::new(), |file| base64(file, most))) }

    // The note at `id`, as much of it as is shown over a page.
    fn note(&self, id: &Id) -> Vec<Block> {
        let mut walk = Walk::new(self.charset, State { open: alloc::vec![Open { name: Name::Body, at: 0, tag: 0 }], notes: true, ..State::default() });
        let mut reader = Reader::within(&self.bytes, id.tag, self.bytes.len());
        let mut whole = false;
        while let Some(event) = reader.next() {
            if reader.start > id.tag + NOTE { break; }
            walk.event(&event, reader.start);
            if walk.state.open.len() <= 1 { whole = true; break; }
        }
        let (mut blocks, _) = walk.finish();
        if !whole { if let Some(last) = blocks.last_mut() { last.text.push_str(" …"); } }
        if let Some(first) = blocks.first_mut() { first.gap = false; }
        blocks
    }
}

// A name's place in the document, and the name there.
fn part(bytes: &[u8], name: &[u8]) -> (u32, u32) { let from = name.as_ptr() as usize - bytes.as_ptr() as usize; (from as u32, (from + name.len()) as u32) }
fn of(bytes: &[u8], name: (u32, u32)) -> &[u8] { &bytes[name.0 as usize..name.1 as usize] }

// Base64 to its end or for `most` bytes; what is none of its letters is passed over.
fn base64(text: &[u8], most: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity((text.len() / 4 * 3 + 3).min(most));
    let (mut bits, mut have) = (0u32, 0);
    for &b in text {
        let six = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' => 62, b'/' => 63, b'=' => break, _ => continue };
        (bits, have) = (bits << 6 | six as u32, have + 6);
        if have >= 8 { have -= 8; if out.len() == most { break; } out.push((bits >> have) as u8); }
    }
    out
}

// The encoding of a document: what its first line says, unless the bytes say otherwise.
fn encoding(bytes: &[u8]) -> Charset {
    let guess = charset::guess(bytes);
    if matches!(guess, Charset::Utf16Le | Charset::Utf16Be) || guess == Charset::Utf8 && !bytes.is_ascii() { return guess; }
    match xml::declared(bytes).and_then(Charset::declared) { Some(charset) if charset.unit() == 1 && charset != Charset::Utf8 => charset, _ => guess }
}

// UTF-16 as UTF-8, a part at a time, so that no more is held than both.
fn narrow(bytes: &[u8], wide: Charset) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() / 2 + bytes.len() / 4);
    let mut from = 0;
    while from < bytes.len() {
        let mut to = (from + PIECE).min(bytes.len());
        // Not between the halves of a pair.
        let high = to.checked_sub(if wide == Charset::Utf16Le { 1 } else { 2 }).map_or(0, |at| bytes[at]);
        if to + 2 <= bytes.len() && (0xD8..0xDC).contains(&high) { to += 2; }
        out.extend_from_slice(wide.decode(&bytes[from..to]).as_bytes());
        from = to;
    }
    out
}

impl Book for Fb2 {
    fn chapters(&self) -> usize { self.chapters.len() }
    fn weight(&self, chapter: usize) -> usize { self.chapters.get(chapter).map_or(0, |chapter| (chapter.to - chapter.from).max(1)) }
    fn joined(&self, chapter: usize) -> bool { self.chapters.get(chapter).is_some_and(|chapter| chapter.joined) }

    fn chapter(&self, index: usize) -> (Vec<Block>, usize) {
        let Some(chapter) = self.chapters.get(index) else { return (Vec::new(), 0) };
        let mut walk = Walk::new(self.charset, chapter.state.clone());
        if index == 0 && self.described {
            self.info.about.page(&mut walk.flow, self.info.cover);
        }
        let mut reader = self.reader(chapter);
        while let Some(event) = reader.next() { walk.event(&event, reader.start); }
        // An annotation as long as a book is not shown whole, and says so.
        if index == 0 && self.info.annotation.is_some_and(|annotation| self.described && annotation.1 > chapter.to) { walk.end_block(); walk.in_block(); walk.flow.plain("[the rest of the annotation is not shown]"); }
        let (mut blocks, length) = walk.finish();
        for block in &mut blocks { sized(block, |link, most| self.head(link, most)); }
        (blocks, length)
    }

    fn charset(&self) -> Charset { self.wide.unwrap_or(self.charset) }
    fn again(&mut self, charset: Option<Charset>, _as_is: bool) { if self.wide.is_none() { *self = Self::new(core::mem::take(&mut self.bytes), charset); } }
    fn name(&self) -> String { self.info.about.name() }
    fn contents(&self) -> &[Entry] { &self.contents }

    fn follow(&self, link: usize) -> Target {
        let Some(tag) = self.tag(link) else { return Target::Nowhere };
        if named(tag.name) == Some(Name::Image) { return if self.binary(&tag).is_some() { Target::Picture } else { Target::Nowhere }; }
        let to = tag.attribute("href").unwrap_or(b"").trim_ascii();
        let Some(id) = to.strip_prefix(b"#") else { return if to.is_empty() { Target::Nowhere } else { Target::Outside(string(self.charset, to)) } };
        match self.find(id) {
            Some(id) if id.note || tag.attribute("type") == Some(b"note") => match self.note(id) { note if note.is_empty() => Target::Place(id.place), note => Target::Note(note, id.place) },
            Some(id) => Target::Place(id.place),
            None => Target::Nowhere,
        }
    }
    fn picture(&self, link: usize) -> Option<Vec<u8>> { self.tag(link).filter(|tag| named(tag.name) == Some(Name::Image)).and_then(|tag| self.binary(&tag)).map(|file| base64(file, usize::MAX)) }
    fn format(&self) -> &'static str { "FB2" }
    fn damaged(&self) -> usize { self.damaged }
}
