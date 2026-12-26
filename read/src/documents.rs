//! Documents of XHTML as a book (266-APP-0278, 266-APP-0279): those of an EPUB file, or the one made of a file of another
//! format. They are gone through once, when the book is opened, to find where the chapters begin; a chapter's document is
//! unpacked again when it is shown. Nothing outside the file is looked for (MC-11.5). No system calls: tested on the host
//! by tests/read_host.rs.
use crate::archive::Files;
use crate::compound::Parts;
use crate::book::{Block, Book, Entry, Look, Place, Span, Target, Tone};
use crate::charset::{self, Charset};
use crate::embedded::{self, Hidden};
use crate::flow::{add, sized, titled, About, TITLE};
use crate::xhtml::{self, has, typed, Sheet, State, Walk};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use mind::css::{Sheets, FONTS};
use mind::faces::Typeface;
use mind::html;
use mind::xml::{self, local, Event, Reader, Tag};

/// A chapter longer than this goes on as another at its next paragraph, and by the second number wherever it is.
const PIECE: usize = 32 * 1024;
const PIECE_MOST: usize = 64 * 1024;
/// The largest document of a book, and all of them together.
pub const DOCUMENT: usize = 8 << 20;
const TEXT: usize = 64 << 20;
/// Documents, chapters, places linked to and the bytes of their names, at most.
pub const DOCUMENTS: usize = 20_000;
pub const CHAPTERS: usize = 40_000;
const IDS: usize = 200_000;
const NAMES: usize = 8 << 20;
/// The largest style sheet, and how many a document has.
const SHEET: usize = 512 * 1024;
const SHEETS: usize = 32;

/// The part of a note that is shown over the page.
const NOTE: usize = 6 * 1024;

/// The deepest line of the contents.
pub const DEPTH: usize = 12;

/// What the cover is followed by: no document is so large.
const COVER: usize = usize::MAX;
/// The class of a title that begins a page in a document made of another.
pub const PAGE: &[u8] = b"page";
/// Documents kept unpacked.
const KEPT: usize = 2;

/// A document: its file, where it begins among all of them, its size, its style sheets, and its first chapter.
struct Document { path: String, base: usize, size: usize, sheets: Vec<u16>, chapter: usize }

/// The part of a document from where `state` is begun to `to`.
struct Chapter { document: usize, from: usize, to: usize, joined: bool, state: State }
impl Chapter { fn whole() -> Self { Self { document: 0, from: 0, to: 0, joined: false, state: State::default() } } }

/// An element that may be linked to: its name, its document, its place, and where it begins if it may be a note.
struct Id { name: (u32, u32), document: u32, place: Place, note: Option<u32>, /** It says it is one. */ said: bool }

/// What has the pictures of a document that was made.
pub enum Kept { Archive(Vec<u8>), /** By their numbers. */ Parts(Parts) }

/// Where the documents and the pictures of a book are.
enum Source { Nothing, /** An archive has both. */ Archive(Vec<u8>), /** One document was made. */ Made(Rc<Vec<u8>>, Kept) }

/// The files of a book, once its archive is open.
enum Opened<'a> { Archive(Files<'a>), Parts(&'a Parts) }
impl Opened<'_> {
    /// As many bytes of a file as are asked for.
    fn read(&self, path: &str, most: usize) -> Option<Vec<u8>> { match self { Self::Archive(files) => Some(files.read(files.find(path)?, most).0), Self::Parts(parts) => parts.read(path, most) } }
    fn has(&self, path: &str) -> bool { match self { Self::Archive(files) => files.find(path).is_some(), Self::Parts(parts) => parts.read(path, 0).is_some() } }
}

pub struct Documents {
    format: &'static str,
    source: Source,
    /// The largest file unpacked.
    most: usize,
    about: About,
    description: String,
    cover: Option<String>,
    /// The first chapter is the page of what the book says of itself.
    described: bool,
    /// Its titles stand among the text: only one that says so begins a page.
    flowing: bool,
    documents: Vec<Document>,
    chapters: Vec<Chapter>,
    contents: Vec<Entry>,
    sheets: Sheets,
    /// The fonts its sheets bring, the files each may be in, and those files that are hidden.
    fonts: Vec<Typeface>,
    files: Vec<Vec<String>>,
    pub hidden: Hidden,
    ids: Vec<Id>,
    names: Vec<u8>,
    pub damaged: usize,
    /// What of the file is not shown.
    remark: String,
    kept: RefCell<Vec<(usize, Rc<Vec<u8>>)>>,
}

/// Where a link leads.
enum Way { Outside(String), Inside { path: String, id: Vec<u8> } }

// A link in the file `from`: its path in the archive with no `..` in it, and what is after its #.
fn way(from: &str, link: &[u8]) -> Way {
    let link = html::decode_entities(&String::from_utf8_lossy(link.trim_ascii()));
    let scheme = link.find(':').is_some_and(|at| at > 0 && link[..at].bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')));
    if scheme || link.starts_with("//") { let mut out = String::new(); add(&mut out, &link); return Way::Outside(out); }
    let (path, id) = link.split_once('#').unwrap_or((&link, ""));
    let path = String::from_utf8_lossy(&unquoted(path.split('?').next().unwrap_or(""))).into_owned();
    if path.is_empty() { return Way::Inside { path: String::from(from), id: unquoted(id) }; }
    let mut parts: Vec<&str> = if path.starts_with('/') { Vec::new() } else { from.split('/').collect() };
    parts.pop();
    for part in path.split('/') { match part { "" | "." => {} ".." => { parts.pop(); } part => parts.push(part) } }
    Way::Inside { path: parts.join("/"), id: unquoted(id) }
}
// Percents and two digits as the bytes they stand for.
pub fn unquoted(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        let code = if bytes[at] == b'%' { bytes.get(at + 1..at + 3).and_then(|two| core::str::from_utf8(two).ok()).and_then(|two| u8::from_str_radix(two, 16).ok()) } else { None };
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    out
}
pub fn inside(from: &str, link: &[u8]) -> Option<String> { match way(from, link) { Way::Inside { path, .. } => Some(path), Way::Outside(_) => None } }

// A document in UTF-8, whatever it was in.
pub fn utf8(bytes: Vec<u8>) -> Vec<u8> {
    let known = match bytes.get(..2) { Some([0xFF, 0xFE]) => Some(Charset::Utf16Le), Some([0xFE, 0xFF]) => Some(Charset::Utf16Be), Some([b'<', 0]) => Some(Charset::Utf16Le), Some([0, b'<']) => Some(Charset::Utf16Be), _ => None };
    if known.is_none() && core::str::from_utf8(&bytes).is_ok() { return bytes; }
    let charset = known.or_else(|| xml::declared(&bytes).and_then(Charset::declared).filter(|charset| charset.unit() == 1)).unwrap_or_else(|| charset::guess(&bytes));
    charset.decode(&bytes).into_bytes()
}

// The text of a small file of the archive.
pub fn whole(files: &Files, path: &str, most: usize) -> Option<Vec<u8>> { files.find(path).filter(|entry| entry.size as usize <= most).map(|entry| utf8(files.read(entry, most).0)) }

/// A line of the contents as it is read: its title, its depth and its link.
pub type Line = (String, usize, Option<Vec<u8>>);

impl Documents {
    /// Of an EPUB file: what it says of itself, and its cover's path; its documents come after.
    pub fn of_archive(most: usize, about: About, description: String, cover: Option<String>) -> Self {
        let mut book = Self::empty("EPUB", most);
        (book.described, book.about, book.description, book.cover) = (!about.is_empty() || cover.is_some(), about, description, cover);
        if book.described { book.chapters.push(Chapter::whole()); }
        book
    }
    /// Of one document made of a file in `format`, which is `kept` for its pictures; `path`: what the links in it are from.
    pub fn made(format: &'static str, most: usize, about: About, path: &str, text: Vec<u8>, kept: Kept, remark: String) -> Self {
        let mut book = Self::empty(format, most);
        (book.about, book.remark, book.flowing) = (about, remark, true);
        let text = Rc::new(text);
        book.go_through(path, &text, 0, Vec::new());
        book.source = Source::Made(text, kept);
        book.sorted();
        book
    }
    fn empty(format: &'static str, most: usize) -> Self {
        Self { format, source: Source::Nothing, most, about: About::default(), description: String::new(), cover: None, described: false, flowing: false, documents: Vec::new(), chapters: Vec::new(), contents: Vec::new(), sheets: Sheets::default(), fonts: Vec::new(), files: Vec::new(), hidden: Hidden::default(), ids: Vec::new(), names: Vec::new(), damaged: 0, remark: String::new(), kept: RefCell::default() }
    }
    // There is a chapter always, and what is linked to is found by its name.
    fn sorted(&mut self) {
        if self.chapters.is_empty() { self.chapters.push(Chapter::whole()); }
        self.ids.sort_by(|a, b| (a.document, of(&self.names, a.name)).cmp(&(b.document, of(&self.names, b.name))));
    }
    /// Of an EPUB file, once all its documents are there: its contents in the ways it has them, else its titles.
    pub fn finish(mut self, lists: [Option<(&str, Vec<Line>)>; 2], bytes: impl FnOnce() -> Vec<u8>) -> Self {
        self.sorted();
        self.contents_of(lists);
        self.source = Source::Archive(bytes());
        self
    }
    pub fn is_empty(&self) -> bool { self.documents.is_empty() }
    /// Whether one of the last documents is this one.
    pub fn has(&self, path: &str) -> bool { self.documents.iter().rev().take(64).any(|document| document.path == path) }
    pub fn is_full(&self) -> bool { self.documents.len() >= DOCUMENTS }

    /// The next document of an archive with its style sheets; `linked`: those read before.
    pub fn document(&mut self, files: &Files, path: &str, linked: &mut Vec<(String, u16)>) -> Result<(), String> {
        let base = self.documents.last().map_or(0, |last| last.base + last.size);
        let Some(entry) = files.find(path) else { self.damaged += 1; return Ok(()) };
        if entry.size as usize > DOCUMENT { return Err(format!("a document of the book is larger than {} MB", DOCUMENT >> 20)); }
        if base + entry.size as usize > TEXT { return Err(format!("the book has more than {} MB of text", TEXT >> 20)); }
        let (bytes, read) = files.read(entry, DOCUMENT);
        self.damaged += !read as usize;
        let bytes = utf8(bytes);
        let (head, body) = xhtml::head(&bytes);
        let mut active = Vec::new();
        for sheet in head.into_iter().take(SHEETS) {
            match sheet {
                Sheet::Own(from, to) => { active.push(self.sheets.add(&bytes[from..to])); self.bring(path); }
                Sheet::Linked(at) => {
                    let Some(Event::Start(tag)) = Reader::within(&bytes, at, body).next() else { continue };
                    let Some(path) = tag.attribute("href").and_then(|link| inside(path, link)) else { continue };
                    if let Some(known) = linked.iter().find(|one| one.0 == path) { active.push(known.1); continue; }
                    let Some(text) = whole(files, &path, SHEET) else { continue };
                    let sheet = self.sheets.add(&text);
                    self.bring(&path);
                    linked.push((path, sheet));
                    active.push(sheet);
                }
            }
        }
        self.go_through(path, &bytes, body, active);
        Ok(())
    }

    // The fonts of the sheet in `path` added last; those known already are not taken twice.
    fn bring(&mut self, path: &str) {
        for one in core::mem::take(&mut self.sheets.brought) {
            let files: Vec<String> = one.files.iter().filter_map(|link| inside(path, link)).collect();
            let face = Typeface { family: one.family, weight: one.weight, slanted: one.slanted };
            if files.is_empty() || self.fonts.len() == FONTS || self.fonts.iter().zip(&self.files).any(|known| *known.0 == face && *known.1 == files) { continue; }
            self.fonts.push(face);
            self.files.push(files);
        }
    }

    // A document once from end to end: where its chapters begin, its titles, and what in it may be linked to.
    fn go_through(&mut self, path: &str, bytes: &[u8], body: usize, active: Vec<u16>) {
        let base = self.documents.last().map_or(0, |last| last.base + last.size);
        let document = self.documents.len();
        let first = self.chapters.len();
        // The title begun: its first block and its depth. The first of the ids whose place is not known yet.
        let (mut title, mut unplaced, ids) = (None::<(usize, usize)>, self.ids.len(), self.ids.len());
        let sheets = core::mem::take(&mut self.sheets);
        let mut walk = Walk::new(&sheets, &active, State::default());
        self.chapters.push(Chapter { document, from: body, to: usize::MAX, joined: false, state: State::default() });
        let mut reader = Reader::within(bytes, body, bytes.len());
        while let Some(event) = reader.next() {
            let at = reader.start;
            walk.before(&event);
            let far = at - self.chapters.last().map_or(0, |chapter| chapter.from);
            match &event {
                Event::Start(tag) => {
                    // A title begins a chapter, but for one that stands right under another or under a picture.
                    if xhtml::begins(local(tag.name)) && (!self.flowing || tag.attribute("class").is_some_and(|names| has(names, PAGE))) && walk.flow.blocks.iter().any(|block| !matches!(block.look, Look::Title | Look::Picture)) { self.cut(&mut walk, at, false); }
                    else if far >= PIECE && walk.flow.block.is_none() && walk.state.title().is_none() || far >= PIECE_MOST { self.cut(&mut walk, at, true); }
                    let mut id = |book: &mut Self, name: &[u8]| if !name.is_empty() && book.ids.len() < IDS && book.names.len() + name.len() <= NAMES {
                        let from = book.names.len() as u32;
                        book.names.extend_from_slice(name);
                        let place = Place { chapter: book.chapters.len() - 1, at: walk.place() };
                        book.ids.push(Id { name: (from, from + name.len() as u32), document: document as u32, place, note: walk.note_from(tag, at).map(|at| at as u32), said: typed(tag, &["footnote", "endnote", "rearnote", "note", "doc-footnote", "doc-endnote"]) });
                        if walk.flow.block.is_some() && unplaced == book.ids.len() - 1 { unplaced += 1; }
                    };
                    if let Some(name) = tag.attribute("id") { id(self, name); }
                    else if let Some(name) = tag.attribute("name").filter(|_| local(tag.name) == b"a") { id(self, name); }
                }
                Event::Text(_) | Event::Data(_) => if far >= PIECE_MOST && (walk.flow.block.is_some() || walk.is_kept()) {
                    walk.state.data = matches!(event, Event::Data(_));
                    self.cut(&mut walk, at, true);
                    walk.state.data = false;
                },
                Event::End(_) => {}
            }
            walk.event(&event, at);
            let chapter = self.chapters.len() - 1;
            if let Some(at) = walk.begun { for id in &mut self.ids[unplaced..] { id.place = Place { chapter, at }; } unplaced = self.ids.len(); }
            match (walk.state.title(), title) {
                (Some(depth), None) => title = Some((walk.flow.blocks.len(), depth)),
                (None, Some((from, depth))) => { title = None; self.entry(&walk.flow.blocks[from.min(walk.flow.blocks.len())..], chapter, depth); }
                _ => {}
            }
        }
        walk.end_block();
        let chapter = self.chapters.len() - 1;
        for id in &mut self.ids[unplaced..] { id.place = Place { chapter, at: walk.flow.count }; }
        self.chapters[chapter].to = bytes.len();
        self.damaged += reader.damaged;
        // A page of the cover alone is shown already.
        let cover = self.described && chapter == first && first <= 2 && matches!(&walk.flow.blocks[..], [only] if only.look == Look::Picture && self.is_cover(bytes, path, only));
        let nothing = chapter == first && walk.flow.blocks.is_empty();
        if cover || nothing {
            self.chapters.pop();
            // What is linked to in a document with nothing to show is at the next one, or at the cover.
            for id in &mut self.ids[ids..] { id.place = Place { chapter: if cover { 0 } else { first }, at: 0 }; }
        }
        drop(walk);
        self.sheets = sheets;
        self.documents.push(Document { path: String::from(path), base, size: bytes.len(), sheets: active, chapter: if cover { 0 } else { first } });
    }

    fn is_cover(&self, bytes: &[u8], path: &str, block: &Block) -> bool {
        let &[Span { tone: Tone::Link(at), .. }] = &block.spans[..] else { return false };
        let Some(Event::Start(tag)) = Reader::within(bytes, at, bytes.len()).next() else { return false };
        self.cover.is_some() && source(&tag).and_then(|link| inside(path, link)) == self.cover
    }

    // A chapter begins at `at`, unless the last one has nothing yet: then it begins there.
    fn cut(&mut self, walk: &mut Walk, at: usize, joined: bool) {
        let (document, full) = (self.documents.len(), self.chapters.len() >= CHAPTERS);
        let Some(last) = self.chapters.last_mut() else { return };
        if walk.is_empty() { (last.from, last.state, last.joined) = (at, walk.state.clone(), last.joined && joined); walk.begin(); return; }
        if full { return; }
        last.to = at;
        self.chapters.push(Chapter { document, from: at, to: usize::MAX, joined, state: walk.state.clone() });
        walk.begin();
    }

    // A title found in the text: the contents of a book that has none of its own.
    fn entry(&mut self, blocks: &[Block], chapter: usize, depth: usize) {
        let Some(first) = blocks.first() else { return };
        if self.contents.len() < CHAPTERS { self.contents.push(Entry { title: titled(blocks), depth, place: Place { chapter, at: first.at } }); }
    }

    // The contents as the book has them, or else its titles.
    fn contents_of(&mut self, lists: [Option<(&str, Vec<Line>)>; 2]) {
        let mut index: Vec<usize> = (0..self.documents.len()).collect();
        index.sort_by(|&a, &b| self.documents[a].path.cmp(&self.documents[b].path));
        for (path, lines) in lists.into_iter().flatten() {
            let mut entries: Vec<Entry> = Vec::with_capacity(lines.len());
            // A line without a link is where the next one is.
            let mut next = None;
            for (title, depth, link) in lines.into_iter().rev() {
                let way = link.map(|link| way(path, &link));
                if matches!(way, Some(Way::Outside(_))) { continue; }
                let place = way.and_then(|way| match way {
                    Way::Inside { path, id } => index.binary_search_by(|&at| self.documents[at].path.as_str().cmp(&path)).ok().map(|at| self.place(index[at], &id)),
                    Way::Outside(_) => None,
                }).or(next);
                next = place;
                let Some(place) = place.filter(|_| !title.trim().is_empty()) else { continue };
                entries.push(Entry { title: title.trim().chars().take(TITLE).collect(), depth, place });
            }
            if !entries.is_empty() { entries.reverse(); self.contents = entries; break; }
        }
        if self.described { self.contents.insert(0, Entry { title: if self.about.title.is_empty() { String::from("About the book") } else { self.about.title.clone() }, ..Entry::default() }); }
    }

    fn id(&self, document: usize, name: &[u8]) -> Option<&Id> {
        if name.is_empty() { return None; }
        self.ids.binary_search_by(|id| (id.document as usize, of(&self.names, id.name)).cmp(&(document, name))).ok().map(|at| &self.ids[at])
    }
    // The place of an element of a document, or of the document itself.
    fn place(&self, document: usize, id: &[u8]) -> Place { let place = self.id(document, id).map_or(Place { chapter: self.documents[document].chapter, at: 0 }, |id| id.place); Place { chapter: place.chapter.min(self.chapters.len().saturating_sub(1)), ..place } }

    fn files(&self) -> Option<Opened<'_>> { match &self.source { Source::Nothing => None, Source::Archive(bytes) | Source::Made(_, Kept::Archive(bytes)) => Files::open(bytes).ok().map(Opened::Archive), Source::Made(_, Kept::Parts(parts)) => Some(Opened::Parts(parts)) } }

    // A document as it was gone through, unpacked again if it is not one of the last.
    fn text(&self, document: usize) -> Rc<Vec<u8>> {
        if let Source::Made(text, _) = &self.source { return text.clone(); }
        let mut kept = self.kept.borrow_mut();
        if let Some(at) = kept.iter().position(|one| one.0 == document) { let one = kept.remove(at); kept.push(one); }
        else {
            while kept.len() == KEPT || kept.iter().map(|one| one.1.len()).sum::<usize>() > DOCUMENT / 2 { kept.remove(0); }
            let bytes = self.files().and_then(|files| files.read(&self.documents[document].path, DOCUMENT)).map(utf8).unwrap_or_default();
            kept.push((document, Rc::new(bytes)));
        }
        kept[kept.len() - 1].1.clone()
    }

    // The document a link is in, and where in it.
    fn at(&self, link: usize) -> Option<(usize, usize)> {
        let link = link & !xhtml::NOTED;
        let document = self.documents.partition_point(|document| document.base <= link).checked_sub(1)?;
        Some((document, link - self.documents[document].base)).filter(|one| one.1 < self.documents[document].size)
    }

    // The file of the picture that a link is, or leads to.
    fn pictured(&self, link: usize, leads: bool) -> Option<String> {
        if link == COVER { return self.cover.clone(); }
        let (document, at) = self.at(link)?;
        let text = self.text(document);
        let Some(Event::Start(tag)) = Reader::within(&text, at, text.len()).next() else { return None };
        let to = if leads && local(tag.name) == b"a" { tag.attribute("href") } else { source(&tag) };
        inside(&self.documents[document].path, to?).filter(|path| local(tag.name) != b"a" || is_picture(path))
    }

    // The note that begins at `from` in a document, as much of it as is shown over a page.
    fn note(&self, document: usize, from: usize) -> Vec<Block> {
        let text = self.text(document);
        let mut walk = Walk::new(&self.sheets, &self.documents[document].sheets, State::default());
        let mut reader = Reader::within(&text, from, text.len());
        let mut done = false;
        while let Some(event) = reader.next() {
            if reader.start > from + NOTE { break; }
            walk.event(&event, reader.start);
            // Its number may stand in a paragraph of its own.
            done = walk.is_done() && walk.flow.block.is_none() && walk.flow.blocks.iter().any(|block| block.text.chars().any(char::is_alphabetic));
            if done { break; }
        }
        let (mut blocks, _) = walk.finish();
        if !done { if let Some(last) = blocks.last_mut() { last.text.push_str(" …"); } }
        for block in &mut blocks { self.based(block, document); }
        if let Some(first) = blocks.first_mut() { first.gap = false; }
        blocks
    }

    // The links of a block, each with its document's place added.
    fn based(&self, block: &mut Block, document: usize) { for span in &mut block.spans { if let Tone::Link(at) = &mut span.tone { *at += self.documents[document].base; } } }
}

// The link of a picture's tag.
fn source<'a>(tag: &Tag<'a>) -> Option<&'a [u8]> { match local(tag.name) { b"img" => tag.attribute("src"), b"image" => tag.attribute("href").or_else(|| tag.attribute("src")), _ => None } }

fn of(names: &[u8], name: (u32, u32)) -> &[u8] { &names[name.0 as usize..name.1 as usize] }

// Whether a file is a picture by its name.
fn is_picture(path: &str) -> bool { [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg"].iter().any(|end| path.len() > end.len() && path.as_bytes()[path.len() - end.len()..].eq_ignore_ascii_case(end.as_bytes())) }

impl Book for Documents {
    fn chapters(&self) -> usize { self.chapters.len() }
    fn weight(&self, chapter: usize) -> usize { self.chapters.get(chapter).map_or(0, |chapter| (chapter.to - chapter.from).max(1)) }
    fn joined(&self, chapter: usize) -> bool { self.chapters.get(chapter).is_some_and(|chapter| chapter.joined) }

    fn chapter(&self, index: usize) -> (Vec<Block>, usize) {
        let Some(chapter) = self.chapters.get(index) else { return (Vec::new(), 0) };
        let first = index == 0 && self.described;
        let text;
        let (bytes, sheets): (&[u8], &[u16]) = if first { (self.description.as_bytes(), &[]) } else { text = self.text(chapter.document); (&text, &self.documents[chapter.document].sheets) };
        let mut walk = Walk::new(&self.sheets, sheets, chapter.state.clone());
        if first { self.about.page(&mut walk.flow, self.cover.as_ref().map(|_| COVER)); walk.state.apart(); }
        let mut reader = Reader::within(bytes, chapter.from, if first { bytes.len() } else { chapter.to });
        if chapter.state.data { reader = reader.in_data(); }
        while let Some(event) = reader.next() { walk.event(&event, reader.start); }
        let (mut blocks, length) = walk.finish();
        if first {
            // The description has no place among the documents, and what it links to is outside.
            for block in &mut blocks { block.spans.retain(|span| !matches!(span.tone, Tone::Link(link) if link != COVER)); }
        } else { for block in &mut blocks { self.based(block, chapter.document); } }
        if blocks.iter().any(|block| block.look == Look::Picture) {
            let files = self.files();
            for block in blocks.iter_mut().filter(|block| block.look == Look::Picture) {
                sized(block, |link, most| { let path = self.pictured(link, false)?; Some(files.as_ref().and_then(|files| files.read(&path, most)).unwrap_or_default()) });
            }
        }
        (blocks, length)
    }

    fn charset(&self) -> Charset { Charset::Utf8 }
    // A document says what it is in, and there is nothing to choose.
    fn again(&mut self, _charset: Option<Charset>, _as_is: bool) {}
    fn name(&self) -> String { self.about.name() }
    fn contents(&self) -> &[Entry] { &self.contents }

    fn follow(&self, link: usize) -> Target {
        if let Some(path) = self.pictured(link, true) { return if self.files().is_some_and(|files| files.has(&path)) { Target::Picture } else { Target::Nowhere }; }
        let Some((document, at)) = self.at(link) else { return Target::Nowhere };
        let text = self.text(document);
        let Some(Event::Start(tag)) = Reader::within(&text, at, text.len()).next() else { return Target::Nowhere };
        let Some(to) = tag.attribute("href").filter(|to| !to.trim_ascii().is_empty()) else { return Target::Nowhere };
        let (path, id) = match way(&self.documents[document].path, to) { Way::Outside(to) => return Target::Outside(to), Way::Inside { path, id } => (path, id) };
        let Some(there) = self.documents.iter().position(|document| document.path == path) else { return Target::Nowhere };
        let place = self.place(there, &id);
        // A place that is not there: of another document it is its beginning, of this one it is nowhere.
        let lost = there == document && !id.is_empty();
        let Some(id) = self.id(there, &id) else { return if lost { Target::Nowhere } else { Target::Place(place) } };
        let Some(from) = id.note.filter(|_| id.said || link & xhtml::NOTED != 0 || typed(&tag, &["noteref", "doc-noteref"]) || xhtml::is_mark(&text, at)) else { return Target::Place(place) };
        let note = self.note(there, from as usize);
        // A chapter that is linked to by its number is no note.
        let title = note.iter().find(|block| block.text.chars().any(char::is_alphabetic)).is_none_or(|block| matches!(block.look, Look::Title | Look::Subtitle));
        if title { Target::Place(place) } else { Target::Note(note, place) }
    }
    fn picture(&self, link: usize) -> Option<Vec<u8>> {
        let path = self.pictured(link, true)?;
        self.files()?.read(&path, self.most)
    }
    fn fonts(&self) -> &[Typeface] { &self.fonts }
    fn font(&self, nth: usize) -> Result<Vec<u8>, &'static str> {
        let (mut why, files) = ("is not in the book", self.files());
        for path in self.files.get(nth).into_iter().flatten() {
            let Some(bytes) = files.as_ref().and_then(|files| files.read(path, embedded::LARGEST + 1)) else { continue };
            if bytes.len() > embedded::LARGEST { why = "is larger than 8 MB"; continue; }
            match self.hidden.font(path, bytes) { Ok(font) => return Ok(font), Err(not) => why = not }
        }
        Err(why)
    }
    fn format(&self) -> &'static str { self.format }
    fn remark(&self) -> &str { &self.remark }
    fn damaged(&self) -> usize { self.damaged }
}
