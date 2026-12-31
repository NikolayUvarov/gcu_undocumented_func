//! Web pages as documents (258-APP-0353): what of a page is its text, with its headings, lists, tables, pictures, links and
//! notes, and how its words look. What only a browser has stays out, and is told. No system calls: tested on the host by
//! tests/write_web_host.rs.
pub mod grid;
pub mod lists;
pub mod notes;
pub mod tags;
pub mod walk;

use crate::containers::mended;
use crate::doc::*;
use crate::styles::allowed;
use crate::pictures::{self, Load, Own, Said, Taken, Wide};
use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::charset::{self, Charset};
use tags::{Token, Tokens};

/// How much of a page is looked through for its encoding.
const HEAD: usize = 4096;

/// Whether a file is a web page by its first bytes.
pub fn is(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let head = match core::str::from_utf8(&bytes[..bytes.len().min(HEAD)]) { Ok(text) => text, Err(error) => core::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or("") };
    let mut rest = head.trim_start();
    loop {
        rest = match rest.get(..4) {
            Some("<!--") => match rest.find("-->") { Some(end) => rest[end + 3..].trim_start(), None => return false },
            Some(start) if start.starts_with("<?") => match rest.find('>') { Some(end) => rest[end + 1..].trim_start(), None => return false },
            _ => break,
        }
    }
    let begins = |word: &str| rest.get(..word.len()).is_some_and(|start| start.eq_ignore_ascii_case(word)) && !rest[word.len()..].starts_with(|c: char| c.is_ascii_alphanumeric());
    begins("<!doctype html") || begins("<html")
}

// The encoding that a page says it is in.
fn declared(bytes: &[u8]) -> Option<Charset> {
    let head: String = bytes[..bytes.len().min(HEAD)].iter().map(|&byte| if byte.is_ascii() { byte as char } else { '?' }).collect();
    let after = |text: &str, name: &str| { let at = text.to_ascii_lowercase().find(name)? + name.len(); let rest = text[at..].trim_start().strip_prefix('=')?.trim_start().trim_start_matches(['"', '\'']); Some(String::from(rest.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '?' | '>')).next()?)) };
    if let Some(name) = head.trim_start().strip_prefix("<?xml").and_then(|rest| after(rest.split("?>").next()?, "encoding")) { if let Some(charset) = Charset::declared(&name) { return Some(charset); } }
    Tokens::new(&head).find_map(|token| match token {
        Token::Begins(tag) if tag.name.as_str() == "meta" => { let name = tag.get("charset").or_else(|| after(&tag.get("content").filter(|_| tag.is("http-equiv", &["content-type"]))?, "charset"))?; Charset::declared(&name) }
        _ => None,
    })
}

/// A page's text, and the encoding it was in unless that is UTF-8.
pub fn text(bytes: &[u8]) -> (Cow<'_, str>, Option<Charset>) {
    let marked = bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]);
    if !marked {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        // What is UTF-8 is that, whatever the page says.
        if let Ok(text) = core::str::from_utf8(bytes) { return (Cow::Borrowed(text), None); }
        if let Some(charset) = declared(bytes).filter(|charset| *charset != Charset::Utf8) { return (Cow::Owned(charset.decode(bytes)), Some(charset)); }
    }
    match charset::other(bytes) { Some((charset, _, text)) => (Cow::Owned(text), Some(charset)), None => (String::from_utf8_lossy(bytes), None) }
}

/// The document of a page. Pictures have no width yet but the one its file says, in inches (`Document::originals`, [`sized`]).
pub fn read(text: &str) -> Result<Document, String> {
    let mut walk = walk::Walk::new();
    walk.go(text).map_err(|()| String::from("the page is more than it has room for"))?;
    lists::settled(&mut walk);
    let mut paragraphs = notes::settled(&mut walk);
    for paragraph in &mut paragraphs { if paragraph.own.close.is_some() { paragraph.own = allowed(paragraph, paragraph.own); } }
    let mut document = walk.document;
    for paragraph in &mut paragraphs { for frame in &mut paragraph.within { if let Frame::Item(item) = frame { item.loose |= walk.loose.contains(&item.list); } } }
    mended(&mut paragraphs, &mut document.last, &mut document.containers);
    crate::boxes::settled(&document, &mut paragraphs);
    if paragraphs.is_empty() { paragraphs.push(Paragraph::default()); }
    for paragraph in &mut paragraphs { paragraph.rich.text.shrink_to_fit(); paragraph.rich.runs.shrink_to_fit(); }
    document.paragraphs = paragraphs;
    document.source.page = true;
    if walk.exact { (document.paper, document.styles) = (crate::hypertext::paper(text).unwrap_or_default(), crate::hypertext::styles(text)); }

    // Pictures within the page get names as those of another document have.
    let mut met: BTreeSet<String> = document.things.iter().filter_map(|thing| match thing { Thing::Image { from, .. } => Some(from.to_ascii_lowercase()), _ => None }).collect();
    let mut last = 0;
    let names: Vec<String> = walk.pictures.iter().map(|bytes| loop {
        last += 1;
        let name = alloc::format!("picture-{last}.{}", pictures::kind(bytes).map_or("bin", |kind| kind.end));
        if met.insert(name.clone()) { break name; }
    }).collect();
    for thing in &mut document.things { if let Thing::Image { from, .. } = thing { if let Some(name) = from.strip_prefix('\0').and_then(|nth| nth.parse::<usize>().ok()).and_then(|nth| names.get(nth)) { *from = name.clone(); } } }
    for (name, bytes) in names.into_iter().zip(walk.pictures) { document.source.album.insert(name, Taken { name: String::new(), bytes: Some(Rc::new(bytes)), brought: true }); }
    crate::refers::followed(&mut document);
    Ok(document)
}

/// How much of a picture's file is looked at first: most say there how large they are.
const LITTLE: usize = 8 << 10;

/// The pictures of a page that was read get the widths and heights it says; `load`: gives those beside it.
pub fn sized(document: &mut Document, load: Load) {
    let (first, papers) = (document.paper, crate::sheets::things(document));
    let mut known: BTreeMap<String, Option<Own>> = BTreeMap::new();
    for (id, said) in core::mem::take(&mut document.originals) {
        let (Some((Ok(wide), Ok(high))), Some(Thing::Image { from, .. })) = (said.split_once(' ').map(|(wide, high)| (wide.parse::<f32>(), high.parse::<f32>())), document.get(id)) else { continue };
        let from = from.clone();
        let own = *known.entry(from).or_insert_with_key(|from| [LITTLE, pictures::HEAD].into_iter().find_map(|most| Own::of(&document.source.picture(from, most).or_else(|| if pictures::away(from) { None } else { load(from, most) })?)));
        let wide = if wide > 0.0 { wide } else if let Some(own) = own { high * own.dots.0 as f32 / own.dots.1 as f32 } else { continue };
        let shows = Said { wide: Some(Wide::Of(wide)), sides: (wide, high), ..Said::default() }.shows(papers.get(&id).unwrap_or(&first).text(), own);
        if let Some(Thing::Image { width, pose, .. }) = document.things.get_mut(id as usize - 1) { (*width, *pose) = (shows.0, shows.2); }
    }
}
