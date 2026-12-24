//! An EPUB file as a book (266-APP-0278), of version 2 or 3: an archive with a package that says what the book is, which
//! documents it has and in which order, and where its contents are. The documents are gone through once, when the book is
//! opened, to find where the chapters begin; a chapter's document is unpacked again when it is shown. Nothing outside the
//! archive is looked for and no script is run (MC-11.5); a protected book is refused by the name of its protection. No
//! system calls: tested on the host by tests/read_host.rs.
use crate::archive::Files;
use crate::book::{Block, Book, Entry, Look, Place, Span, Target, Tone};
use crate::charset::{self, Charset};
use crate::css::Sheets;
use crate::flow::{add, sized, titled, About, PEOPLE, TITLE};
use crate::xhtml::{self, has, string, typed, Sheet, State, Walk};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use mind::html;
use mind::xml::{self, local, Event, Reader, Tag};

/// A chapter longer than this goes on as another at its next paragraph, and by the second number wherever it is.
const PIECE: usize = 32 * 1024;
const PIECE_MOST: usize = 64 * 1024;
/// The largest document of a book, and all of them together.
const DOCUMENT: usize = 8 << 20;
const TEXT: usize = 64 << 20;
/// Documents, chapters, places linked to and the bytes of their names, at most.
const DOCUMENTS: usize = 20_000;
const CHAPTERS: usize = 40_000;
const IDS: usize = 200_000;
const NAMES: usize = 8 << 20;
/// The largest style sheet, and how many a document has.
const SHEET: usize = 512 * 1024;
const SHEETS: usize = 32;
/// The part of a note that is shown over the page, and of what the book is about on its first page.
const NOTE: usize = 6 * 1024;
const ABOUT: usize = 16 * 1024;
/// The deepest line of the contents.
const DEPTH: usize = 12;
/// What the cover is followed by: no document is so large.
const COVER: usize = usize::MAX;
/// Documents kept unpacked.
const KEPT: usize = 2;

/// A document: its file, where it begins among all of them, its size, its style sheets, and its first chapter.
struct Document { path: String, base: usize, size: usize, sheets: Vec<u16>, chapter: usize }

/// The part of a document from where `state` is begun to `to`.
struct Chapter { document: usize, from: usize, to: usize, joined: bool, state: State }

/// An element that may be linked to: its name, its document, its place, and where it begins if it may be a note.
struct Id { name: (u32, u32), document: u32, place: Place, note: Option<u32>, /** It says it is one. */ said: bool }

/// A thing of the package's list.
struct Item { id: String, path: String, kind: String, properties: String }

/// What the package says.
#[derive(Default)]
struct Package { about: About, description: String, items: Vec<Item>, spine: Vec<String>, ncx: Option<String>, cover: Option<String> }

pub struct Epub { bytes: Vec<u8>, /** The largest file unpacked. */ most: usize, about: About, description: String, cover: Option<String>, /** The first chapter is the page of what the book says of itself. */ described: bool, documents: Vec<Document>, chapters: Vec<Chapter>, contents: Vec<Entry>, sheets: Sheets, ids: Vec<Id>, names: Vec<u8>, damaged: usize, kept: RefCell<Vec<(usize, Rc<Vec<u8>>)>> }

/// Whether an archive is an EPUB file.
pub fn is(files: &Files) -> bool { files.find(CONTAINER).is_some() || files.find("mimetype").is_some_and(|entry| files.read(entry, 64).0.starts_with(b"application/epub")) }

const CONTAINER: &str = "META-INF/container.xml";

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
fn unquoted(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        let code = if bytes[at] == b'%' { bytes.get(at + 1..at + 3).and_then(|two| core::str::from_utf8(two).ok()).and_then(|two| u8::from_str_radix(two, 16).ok()) } else { None };
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    out
}
fn inside(from: &str, link: &[u8]) -> Option<String> { match way(from, link) { Way::Inside { path, .. } => Some(path), Way::Outside(_) => None } }

// A document in UTF-8, whatever it was in.
fn utf8(bytes: Vec<u8>) -> Vec<u8> {
    let known = match bytes.get(..2) { Some([0xFF, 0xFE]) => Some(Charset::Utf16Le), Some([0xFE, 0xFF]) => Some(Charset::Utf16Be), Some([b'<', 0]) => Some(Charset::Utf16Le), Some([0, b'<']) => Some(Charset::Utf16Be), _ => None };
    if known.is_none() && core::str::from_utf8(&bytes).is_ok() { return bytes; }
    let charset = known.or_else(|| xml::declared(&bytes).and_then(Charset::declared).filter(|charset| charset.unit() == 1)).unwrap_or_else(|| charset::guess(&bytes));
    charset.decode(&bytes).into_bytes()
}

// The text of a small file of the archive.
fn whole(files: &Files, path: &str, most: usize) -> Option<Vec<u8>> { files.find(path).filter(|entry| entry.size as usize <= most).map(|entry| utf8(files.read(entry, most).0)) }

// The protection of a book, if what is not a font of it is encrypted.
fn protection(files: &Files) -> Option<&'static str> {
    // Fonts are turned about by these two so that they are of no use elsewhere; no text is.
    const FONTS: [&[u8]; 2] = [b"http://www.idpf.org/2008/embedding", b"http://ns.adobe.com/pdf/enc#RC"];
    let encrypted = whole(files, "META-INF/encryption.xml", DOCUMENT)?;
    let mut reader = Reader::new(&encrypted);
    let (mut depth, mut locked) = (0, false);
    while let Some(event) = reader.next() {
        match event {
            // The key of the key is within, and is no part of the book.
            Event::Start(tag) if local(tag.name) == b"KeyInfo" && !tag.empty => depth += 1,
            Event::End(name) if local(name) == b"KeyInfo" => depth -= depth.min(1),
            Event::Start(tag) if local(tag.name) == b"EncryptionMethod" && depth == 0 => locked |= !tag.attribute("Algorithm").is_some_and(|name| FONTS.contains(&name)),
            _ => {}
        }
    }
    if !locked { return None; }
    let rights = whole(files, "META-INF/rights.xml", DOCUMENT).unwrap_or_default();
    let says = |what: &[u8]| rights.windows(what.len()).any(|part| part == what);
    Some(if files.find("META-INF/license.lcpl").is_some() { "Readium LCP" } else if files.find("META-INF/sinf.xml").is_some() { "Apple FairPlay" } else if says(b"ns.adobe.com/adept") { "Adobe ADEPT" } else if says(b"kobo") || says(b"kdrm") { "Kobo" } else { "encryption of an unknown kind" })
}

impl Package {
    fn read(bytes: &[u8], path: &str) -> Self {
        let mut package = Self::default();
        let mut reader = Reader::new(bytes);
        // The element of the description begun, and its text; people with the names they are spoken of by.
        let (mut open, mut text) = (None::<(&[u8], Option<String>, Option<String>)>, String::new());
        let mut people: Vec<(String, String, String)> = Vec::new();
        let (mut covers, mut roles, mut series): (Vec<String>, Vec<(String, String)>, [String; 2]) = Default::default();
        while let Some(event) = reader.next() {
            match event {
                Event::Start(tag) => {
                    let value = |name: &str| tag.attribute(name).map_or(String::new(), string);
                    match local(tag.name) {
                        name @ (b"title" | b"creator" | b"contributor" | b"description") if !tag.empty => { open = Some((name, tag.attribute("id").map(string), tag.attribute("role").map(string))); text.clear(); }
                        b"meta" => {
                            match tag.attribute("name") { Some(b"cover") => covers.push(value("content")), Some(b"calibre:series") => series[0] = value("content"), Some(b"calibre:series_index") => series[1] = value("content"), _ => {} }
                            if let Some(property) = tag.attribute("property") { if !tag.empty { open = Some((property, Some(String::from(value("refines").trim_start_matches('#'))), None)); text.clear(); } }
                        }
                        b"item" if package.items.len() < DOCUMENTS => if let Some(path) = tag.attribute("href").and_then(|link| inside(path, link)) { package.items.push(Item { id: value("id"), path, kind: value("media-type").to_ascii_lowercase(), properties: value("properties") }); },
                        b"spine" => package.ncx = Some(value("toc")),
                        b"itemref" if package.spine.len() < DOCUMENTS => package.spine.push(value("idref")),
                        b"reference" if tag.attribute("type").is_some_and(|kind| kind.eq_ignore_ascii_case(b"cover")) => if let Some(path) = tag.attribute("href").and_then(|link| inside(path, link)) { package.cover = Some(path); },
                        _ => {}
                    }
                }
                Event::Text(part) | Event::Data(part) => if open.is_some() && text.len() < ABOUT {
                    let part = String::from_utf8_lossy(part);
                    text.push_str(&if matches!(event, Event::Data(_)) { part.into_owned() } else { html::decode_entities(&part) });
                },
                Event::End(name) => {
                    let Some((begun, id, role)) = open.take_if(|open| open.0 == local(name) || local(name) == b"meta") else { continue };
                    let mut line = String::new();
                    add(&mut line, &text);
                    let line = String::from(line.trim());
                    let id = id.unwrap_or_default();
                    if line.is_empty() { continue; }
                    match begun {
                        b"title" => if package.about.title.is_empty() { package.about.title = line; },
                        b"creator" | b"contributor" => if people.len() < 4 * PEOPLE { let role = role.unwrap_or_else(|| String::from(if begun == b"creator" { "aut" } else { "" })); people.push((id, role, line)); },
                        b"description" => if package.description.is_empty() { package.description = core::mem::take(&mut text); },
                        b"role" => roles.push((id, line)),
                        b"belongs-to-collection" => if series[0].is_empty() { series[0] = line; },
                        b"group-position" => if series[1].is_empty() { series[1] = line; },
                        _ => {}
                    }
                }
            }
        }
        for (id, role, name) in people {
            let role = roles.iter().find(|one| !id.is_empty() && one.0 == id).map_or(role, |one| one.1.clone());
            let to = match role.as_str() { "aut" => &mut package.about.authors, "trl" => &mut package.about.translators, _ => continue };
            if to.len() < PEOPLE { to.push(name); }
        }
        let [name, number] = series;
        if !name.is_empty() { package.about.series.push(if number.is_empty() { name } else { format!("{}, {}", name, number.trim_end_matches(".0")) }); }
        // The cover is a picture of the list: by what the list says, or by what the description does.
        package.items.sort_by(|a, b| a.id.cmp(&b.id));
        let picture = |item: &&Item| item.kind.starts_with("image/");
        let named = covers.iter().find_map(|name| package.item(name).or_else(|| package.items.iter().find(|item| item.path.ends_with(name.as_str()) && !name.is_empty())).filter(picture));
        let cover = package.items.iter().filter(picture).find(|item| has(item.properties.as_bytes(), b"cover-image")).or(named).map(|item| item.path.clone());
        package.cover = cover.or(package.cover.take().filter(|path| package.items.iter().any(|item| item.path == *path && picture(&item))));
        package
    }
    fn item(&self, id: &str) -> Option<&Item> { self.items.binary_search_by(|item| item.id.as_str().cmp(id)).ok().map(|at| &self.items[at]) }
}

/// A line of the contents as it is read: its title, its depth and its link.
type Line = (String, usize, Option<Vec<u8>>);

// The contents of an EPUB 2 book.
fn ncx(bytes: &[u8]) -> Vec<Line> {
    let mut reader = Reader::new(bytes);
    let (mut lines, mut open, mut label): (Vec<Line>, Vec<usize>, bool) = Default::default();
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match local(tag.name) {
                b"navPoint" if lines.len() < CHAPTERS => { lines.push((String::new(), open.len().min(DEPTH), None)); open.push(lines.len() - 1); }
                b"navLabel" => label = true,
                b"content" => if let Some(&at) = open.last() { lines[at].2 = tag.attribute("src").map(<[u8]>::to_vec); },
                _ => {}
            },
            Event::End(name) => match local(name) { b"navPoint" => { open.pop(); } b"navLabel" => label = false, _ => {} },
            Event::Text(text) | Event::Data(text) => if let Some(&at) = open.last().filter(|_| label) { add(&mut lines[at].0, &html::decode_entities(&String::from_utf8_lossy(text))); },
        }
    }
    lines
}

// The contents of an EPUB 3 book: the lists of the `nav` that says it is them, or of the first one.
fn nav(bytes: &[u8]) -> Vec<Line> {
    let mut reader = Reader::new(bytes);
    let (mut lines, mut depth, mut inside, mut begun): (Vec<Line>, usize, bool, bool) = Default::default();
    let mut said = false;
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match local(tag.name) {
                b"nav" => {
                    let toc = typed(&tag, &["toc", "doc-toc"]);
                    inside = toc && !said || !said && lines.is_empty();
                    if toc && !said { lines.clear(); }
                    said |= toc;
                    depth = 0;
                }
                b"ol" if inside => { depth += 1; begun = false; }
                b"li" => begun = false,
                b"a" | b"span" if inside && depth > 0 && !begun && lines.len() < CHAPTERS => { lines.push((String::new(), (depth - 1).min(DEPTH), tag.attribute("href").map(<[u8]>::to_vec))); begun = !tag.empty; }
                b"img" if begun => if let (Some(words), Some(last)) = (tag.attribute("alt"), lines.last_mut()) { add(&mut last.0, &string(words)); },
                _ => {}
            },
            Event::End(name) => match local(name) { b"nav" => inside = false, b"ol" => { depth = depth.saturating_sub(1); begun = false; } b"li" => begun = false, _ => {} },
            Event::Text(text) | Event::Data(text) => if let Some(last) = lines.last_mut().filter(|_| inside && begun) { add(&mut last.0, &html::decode_entities(&String::from_utf8_lossy(text))); },
        }
    }
    lines
}

impl Epub {
    /// The book of an archive; `most`: the bytes of the largest file that is unpacked.
    pub fn new(bytes: Vec<u8>, most: usize) -> Result<Self, String> {
        let mut book = Self { bytes: Vec::new(), most, about: About::default(), description: String::new(), cover: None, described: false, documents: Vec::new(), chapters: Vec::new(), contents: Vec::new(), sheets: Sheets::default(), ids: Vec::new(), names: Vec::new(), damaged: 0, kept: RefCell::default() };
        let files = Files::open(&bytes, most).map_err(|error| Files::said(error, most))?;
        if let Some(name) = protection(&files) { return Err(format!("the book is protected ({}): only books without protection are read", name)); }
        let path = whole(&files, CONTAINER, DOCUMENT).and_then(|container| {
            let mut reader = Reader::new(&container);
            core::iter::from_fn(|| reader.next()).find_map(|event| match event { Event::Start(tag) if local(tag.name) == b"rootfile" => tag.attribute("full-path").map(|path| String::from_utf8_lossy(&unquoted(&string(path))).into_owned()), _ => None })
        });
        let entry = path.and_then(|path| files.find(&path)).or_else(|| files.iter().find(|entry| entry.name.ends_with(".opf")));
        let Some((path, package)) = entry.and_then(|entry| Some((entry.name, whole(&files, entry.name, DOCUMENT)?))) else { return Err(String::from("an EPUB file without its package")) };
        let mut package = Package::read(&package, path);
        book.described = !package.about.is_empty() || package.cover.is_some();
        (book.about, book.description, book.cover) = (core::mem::take(&mut package.about), core::mem::take(&mut package.description), package.cover.take());
        if book.described { book.chapters.push(Chapter { document: 0, from: 0, to: 0, joined: false, state: State::default() }); }
        let mut linked: Vec<(String, u16)> = Vec::new();
        for id in &package.spine {
            let Some(item) = package.item(id) else { book.damaged += 1; continue };
            if book.documents.len() < DOCUMENTS && book.documents.iter().rev().take(64).all(|document| document.path != item.path) { book.document(&files, &item.path, &mut linked)?; }
        }
        if book.documents.is_empty() { return Err(String::from("an EPUB file without a document that can be read")); }
        if book.chapters.is_empty() { book.chapters.push(Chapter { document: 0, from: 0, to: 0, joined: false, state: State::default() }); }
        book.ids.sort_by(|a, b| (a.document, of(&book.names, a.name)).cmp(&(b.document, of(&book.names, b.name))));
        book.contents_of(&files, &package);
        drop(files);
        book.bytes = bytes;
        Ok(book)
    }

    // A document once from end to end: its style, where its chapters begin, its titles, and what in it may be linked to.
    fn document(&mut self, files: &Files, path: &str, linked: &mut Vec<(String, u16)>) -> Result<(), String> {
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
                Sheet::Own(from, to) => active.push(self.sheets.add(&bytes[from..to])),
                Sheet::Linked(at) => {
                    let Some(Event::Start(tag)) = Reader::within(&bytes, at, body).next() else { continue };
                    let Some(path) = tag.attribute("href").and_then(|link| inside(path, link)) else { continue };
                    if let Some(known) = linked.iter().find(|one| one.0 == path) { active.push(known.1); continue; }
                    let Some(text) = whole(files, &path, SHEET) else { continue };
                    let sheet = self.sheets.add(&text);
                    linked.push((path, sheet));
                    active.push(sheet);
                }
            }
        }
        let document = self.documents.len();
        let first = self.chapters.len();
        // The title begun: its first block and its depth. The first of the ids whose place is not known yet.
        let (mut title, mut unplaced, ids) = (None::<(usize, usize)>, self.ids.len(), self.ids.len());
        let sheets = core::mem::take(&mut self.sheets);
        let mut walk = Walk::new(&sheets, &active, State::default());
        self.chapters.push(Chapter { document, from: body, to: usize::MAX, joined: false, state: State::default() });
        let mut reader = Reader::within(&bytes, body, bytes.len());
        while let Some(event) = reader.next() {
            let at = reader.start;
            walk.before(&event);
            let far = at - self.chapters.last().map_or(0, |chapter| chapter.from);
            match &event {
                Event::Start(tag) => {
                    // A title begins a chapter, but for one that stands right under another or under a picture.
                    if xhtml::begins(local(tag.name)) && walk.flow.blocks.iter().any(|block| !matches!(block.look, Look::Title | Look::Picture)) { self.cut(&mut walk, at, false); }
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
        let cover = self.described && chapter == first && first <= 2 && matches!(&walk.flow.blocks[..], [only] if only.look == Look::Picture && self.is_cover(&bytes, path, only));
        let nothing = chapter == first && walk.flow.blocks.is_empty();
        if cover || nothing {
            self.chapters.pop();
            // What is linked to in a document with nothing to show is at the next one, or at the cover.
            for id in &mut self.ids[ids..] { id.place = Place { chapter: if cover { 0 } else { first }, at: 0 }; }
        }
        drop(walk);
        self.sheets = sheets;
        self.documents.push(Document { path: String::from(path), base, size: bytes.len(), sheets: active, chapter: if cover { 0 } else { first } });
        Ok(())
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
    fn contents_of(&mut self, files: &Files, package: &Package) {
        let of_nav = || package.items.iter().find(|item| has(item.properties.as_bytes(), b"nav")).and_then(|item| Some((item.path.as_str(), nav(&whole(files, &item.path, DOCUMENT)?))));
        let of_ncx = || package.ncx.as_ref().and_then(|id| package.item(id)).or_else(|| package.items.iter().find(|item| item.kind == "application/x-dtbncx+xml")).and_then(|item| Some((item.path.as_str(), ncx(&whole(files, &item.path, DOCUMENT)?))));
        let mut index: Vec<usize> = (0..self.documents.len()).collect();
        index.sort_by(|&a, &b| self.documents[a].path.cmp(&self.documents[b].path));
        for (path, lines) in [of_nav(), of_ncx()].into_iter().flatten() {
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

    fn files(&self) -> Option<Files<'_>> { Files::open(&self.bytes, self.most).ok() }

    // A document as it was gone through, unpacked again if it is not one of the last.
    fn text(&self, document: usize) -> Rc<Vec<u8>> {
        let mut kept = self.kept.borrow_mut();
        if let Some(at) = kept.iter().position(|one| one.0 == document) { let one = kept.remove(at); kept.push(one); }
        else {
            while kept.len() == KEPT || kept.iter().map(|one| one.1.len()).sum::<usize>() > DOCUMENT / 2 { kept.remove(0); }
            let bytes = self.files().and_then(|files| Some(utf8(files.read(files.find(&self.documents[document].path)?, DOCUMENT).0))).unwrap_or_default();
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

impl Book for Epub {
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
                sized(block, |link, most| { let path = self.pictured(link, false)?; Some(files.as_ref().and_then(|files| Some(files.read(files.find(&path)?, most).0)).unwrap_or_default()) });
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
        if let Some(path) = self.pictured(link, true) { return if self.files().is_some_and(|files| files.find(&path).is_some()) { Target::Picture } else { Target::Nowhere }; }
        let Some((document, at)) = self.at(link) else { return Target::Nowhere };
        let text = self.text(document);
        let Some(Event::Start(tag)) = Reader::within(&text, at, text.len()).next() else { return Target::Nowhere };
        let Some(to) = tag.attribute("href").filter(|to| !to.trim_ascii().is_empty()) else { return Target::Nowhere };
        let (path, id) = match way(&self.documents[document].path, to) { Way::Outside(to) => return Target::Outside(to), Way::Inside { path, id } => (path, id) };
        let Some(there) = self.documents.iter().position(|document| document.path == path) else { return Target::Nowhere };
        let place = self.place(there, &id);
        let Some(id) = self.id(there, &id) else { return Target::Place(place) };
        let Some(from) = id.note.filter(|_| id.said || link & xhtml::NOTED != 0 || typed(&tag, &["noteref", "doc-noteref"]) || xhtml::is_mark(&text, at)) else { return Target::Place(place) };
        let note = self.note(there, from as usize);
        // A chapter that is linked to by its number is no note.
        let title = note.iter().find(|block| block.text.chars().any(char::is_alphabetic)).is_none_or(|block| matches!(block.look, Look::Title | Look::Subtitle));
        if title { Target::Place(place) } else { Target::Note(note, place) }
    }
    fn picture(&self, link: usize) -> Option<Vec<u8>> {
        let path = self.pictured(link, true)?;
        let files = self.files()?;
        Some(files.read(files.find(&path)?, self.most).0)
    }
    fn format(&self) -> &'static str { "EPUB" }
    fn damaged(&self) -> usize { self.damaged }
}
