//! An EPUB file as a book (266-APP-0278), of version 2 or 3: an archive with a package that says what the book is, which
//! documents it has and in which order, and where its contents are. Nothing outside the archive is looked for and no
//! script is run (MC-11.5); a protected book is refused by the name of its protection, and one that hides its fonts alone
//! is not (266-APP-0326). No system calls: tested on the
//! host by tests/read_host.rs.
use crate::archive::Files;
use crate::embedded::{Hidden, Turned};
use crate::documents::{inside, unquoted, whole, Documents, Line, CHAPTERS, DEPTH, DOCUMENT, DOCUMENTS};
use crate::flow::{add, About, PEOPLE};
use crate::xhtml::{has, string, typed};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::html;
use mind::xml::{local, Event, Reader};

/// What is kept of what the book is about, on its first page.
const ABOUT: usize = 16 * 1024;

/// A thing of the package's list.
struct Item { id: String, path: String, kind: String, properties: String }

/// What the package says.
#[derive(Default)]
struct Package { about: About, description: String, items: Vec<Item>, spine: Vec<String>, ncx: Option<String>, cover: Option<String>, /** What the book is known by among its names, and they. */ known: String, names: Vec<(String, String)> }

/// Whether an archive is an EPUB file.
pub fn is(files: &Files) -> bool { files.find(CONTAINER).is_some() || files.find("mimetype").is_some_and(|entry| files.read(entry, 64).0.starts_with(b"application/epub")) }

const CONTAINER: &str = "META-INF/container.xml";

// The files of a book that hold hidden fonts, or its protection, if what is not a font of it is encrypted.
fn protection(files: &Files) -> Result<Vec<(String, Turned)>, &'static str> {
    let mut hidden = Vec::new();
    let Some(encrypted) = whole(files, "META-INF/encryption.xml", DOCUMENT) else { return Ok(hidden) };
    let mut reader = Reader::new(&encrypted);
    let (mut depth, mut locked, mut way) = (0, false, None);
    while let Some(event) = reader.next() {
        match event {
            // The key of the key is within, and is no part of the book.
            Event::Start(tag) if local(tag.name) == b"KeyInfo" && !tag.empty => depth += 1,
            Event::End(name) if local(name) == b"KeyInfo" => depth -= depth.min(1),
            Event::Start(tag) if local(tag.name) == b"EncryptionMethod" && depth == 0 => { way = tag.attribute("Algorithm").and_then(Turned::named); locked |= way.is_none(); }
            Event::Start(tag) if local(tag.name) == b"CipherReference" && depth == 0 => if let (Some(way), Some(path)) = (way.take(), tag.attribute("URI").and_then(|link| inside("", link))) { hidden.push((path, way)); },
            _ => {}
        }
    }
    if !locked { return Ok(hidden); }
    let rights = whole(files, "META-INF/rights.xml", DOCUMENT).unwrap_or_default();
    let says = |what: &[u8]| rights.windows(what.len()).any(|part| part == what);
    Err(if files.find("META-INF/license.lcpl").is_some() { "Readium LCP" } else if files.find("META-INF/sinf.xml").is_some() { "Apple FairPlay" } else if says(b"ns.adobe.com/adept") { "Adobe ADEPT" } else if says(b"kobo") || says(b"kdrm") { "Kobo" } else { "encryption of an unknown kind" })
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
                        b"package" => package.known = value("unique-identifier"),
                        name @ (b"title" | b"creator" | b"contributor" | b"description" | b"identifier") if !tag.empty => { open = Some((name, tag.attribute("id").map(string), tag.attribute("role").map(string))); text.clear(); }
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
                        b"identifier" => if package.names.len() < PEOPLE { package.names.push((id, line)); },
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

/// The book of an archive; `most`: the bytes of the largest file that is unpacked.
pub fn book(bytes: Vec<u8>, most: usize) -> Result<Documents, String> {
    let files = Files::open(&bytes).map_err(|error| Files::said(error))?;
    let hidden = protection(&files).map_err(|name| format!("the book is protected ({}): only books without protection are read", name))?;
    let path = whole(&files, CONTAINER, DOCUMENT).and_then(|container| {
        let mut reader = Reader::new(&container);
        core::iter::from_fn(|| reader.next()).find_map(|event| match event { Event::Start(tag) if local(tag.name) == b"rootfile" => tag.attribute("full-path").map(|path| String::from_utf8_lossy(&unquoted(&string(path))).into_owned()), _ => None })
    });
    let entry = path.and_then(|path| files.find(&path)).or_else(|| files.iter().find(|entry| entry.name.ends_with(".opf")));
    let Some((path, package)) = entry.and_then(|entry| Some((entry.name, whole(&files, entry.name, DOCUMENT)?))) else { return Err(String::from("an EPUB file without its package")) };
    let mut package = Package::read(&package, path);
    let mut book = Documents::of_archive(most, core::mem::take(&mut package.about), core::mem::take(&mut package.description), package.cover.take());
    // The name the book is known by is tried before its others.
    package.names.sort_by_key(|name| name.0 != package.known);
    book.hidden = Hidden { files: hidden, names: core::mem::take(&mut package.names).into_iter().map(|name| name.1).collect() };
    let mut linked: Vec<(String, u16)> = Vec::new();
    for id in &package.spine {
        let Some(item) = package.item(id) else { book.damaged += 1; continue };
        if !book.is_full() && !book.has(&item.path) { book.document(&files, &item.path, &mut linked)?; }
    }
    if book.is_empty() { return Err(String::from("an EPUB file without a document that can be read")); }
    let of_nav = package.items.iter().find(|item| has(item.properties.as_bytes(), b"nav")).and_then(|item| Some((item.path.as_str(), nav(&whole(&files, &item.path, DOCUMENT)?))));
    let of_ncx = package.ncx.as_ref().and_then(|id| package.item(id)).or_else(|| package.items.iter().find(|item| item.kind == "application/x-dtbncx+xml")).and_then(|item| Some((item.path.as_str(), ncx(&whole(&files, &item.path, DOCUMENT)?))));
    drop(files);
    Ok(book.finish([of_nav, of_ncx], || bytes))
}
