//! The archive around an OpenDocument text: its other parts carried over, and what they say of the text put right.
use super::{blank, DOCUMENT};
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::deflate::Archive;
use mind::package::{owned, Files};
use mind::xml::{local, Event, Reader};

/// What writes the files, as they say it.
const GENERATOR: &str = "MIND Core write";

/// A text as XML has it in an element or in an attribute.
pub fn escaped(text: &str) -> String { let mut out = String::with_capacity(text.len()); escape(text, &mut out); out }
pub fn escape(text: &str, out: &mut String) {
    for c in text.chars() { match c { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '"' => out.push_str("&quot;"), '\n' => out.push_str("&#10;"), '\t' => out.push_str("&#9;"), '\r' => out.push_str("&#13;"), c => out.push(c) } }
}

/// The first element of a name: its first tag, what is in it, and all of it.
pub struct Found { pub tag: Range<usize>, pub inside: Range<usize>, pub whole: Range<usize>, pub empty: bool }
pub fn find(xml: &str, name: &str) -> Option<Found> {
    let mut reader = Reader::new(xml.as_bytes());
    let mut found: Option<(Range<usize>, usize)> = None;
    while let Some(event) = reader.next() {
        match (event, &mut found) {
            (Event::Start(tag), None) if tag.name == name.as_bytes() => {
                let tag_at = reader.start..reader.at();
                if tag.empty { return Some(Found { inside: tag_at.end..tag_at.end, whole: tag_at.clone(), tag: tag_at, empty: true }); }
                found = Some((tag_at, 1));
            }
            (Event::Start(tag), Some((_, depth))) if tag.name == name.as_bytes() && !tag.empty => *depth += 1,
            (Event::End(end), Some((tag, depth))) if end == name.as_bytes() => { *depth -= 1; if *depth == 0 { return Some(Found { inside: tag.end..reader.start, whole: tag.start..reader.at(), tag: tag.clone(), empty: false }); } }
            _ => {}
        }
    }
    None
}

/// The document with more put at the end of one of its elements; without one it goes before `next`.
pub fn added(xml: &str, name: &str, next: &str, more: &str) -> String {
    if more.is_empty() { return xml.into(); }
    match find(xml, name) {
        Some(found) if found.empty => { let tag = xml[found.tag.clone()].trim_end_matches('>').trim_end_matches('/'); [&xml[..found.tag.start], tag, ">", more, "</", name, ">", &xml[found.tag.end..]].concat() }
        Some(found) => [&xml[..found.inside.end], more, &xml[found.inside.end..]].concat(),
        None => { let at = find(xml, next).map_or(xml.len(), |found| found.whole.start); [&xml[..at], "<", name, ">", more, "</", name, ">", &xml[at..]].concat() }
    }
}

/// The document with the names it needs said at its beginning.
pub fn spaced(xml: String) -> String {
    let mut reader = Reader::new(xml.as_bytes());
    let Some(tag) = core::iter::from_fn(|| reader.next()).find_map(|event| if let Event::Start(tag) = event { Some(tag) } else { None }) else { return xml };
    let known: Vec<&[u8]> = tag.attributes().map(|(name, _)| name).collect();
    let more: String = blank::SPACES.iter().filter(|(name, _)| !known.contains(&format!("xmlns:{name}").as_bytes())).map(|(name, of)| format!(" xmlns:{name}=\"{of}\"")).collect();
    if more.is_empty() { return xml; }
    let at = reader.start + 1 + tag.name.len();
    [&xml[..at], &more, &xml[at..]].concat()
}

/// The document with the names everybody uses for its spaces of names, `office:` and others, if it has some of its own.
pub fn usual(xml: String) -> String {
    let mut reader = Reader::new(xml.as_bytes());
    let Some(root) = core::iter::from_fn(|| reader.next()).find_map(|event| if let Event::Start(tag) = event { Some(tag) } else { None }) else { return xml };
    // What a name begins with there, and here.
    let mut other: Vec<(&str, &str)> = Vec::new();
    for (name, value) in root.attributes() {
        let (Ok(name), Ok(value)) = (core::str::from_utf8(name), core::str::from_utf8(value)) else { continue };
        let Some(name) = name.strip_prefix("xmlns").map(|name| name.trim_start_matches(':')) else { continue };
        if let Some((usual, _)) = blank::SPACES.iter().find(|(_, of)| *of == value) { if *usual != name { other.push((name, usual)); } }
    }
    if other.is_empty() { return xml; }
    // What is said of a name twice would be no XML.
    let said = |usual: &str| root.attributes().any(|(name, _)| name.strip_prefix(b"xmlns:") == Some(usual.as_bytes()));
    let known = |name: &str| -> Option<(&str, usize)> { let (begins, rest) = name.split_once(':').unwrap_or(("", name)); other.iter().find(|(there, _)| *there == begins).map(|(_, usual)| (*usual, name.len() - rest.len())) };
    let (mut out, mut from) = (String::with_capacity(xml.len() + xml.len() / 8), 0);
    let mut reader = Reader::new(xml.as_bytes());
    while let Some(event) = reader.next() {
        let (name, attributes) = match event { Event::Start(tag) => (tag.name, true), Event::End(name) => (name, false), _ => continue };
        let at = reader.start + if attributes { 1 } else { 2 };
        let Ok(name) = core::str::from_utf8(name) else { return xml };
        out.push_str(&xml[from..at]);
        from = at;
        if let Some((usual, skipped)) = known(name) { out.extend([usual, ":"]); from += skipped; }
        if !attributes { continue; }
        // Each name before a `=`, outside of what stands in quotes.
        let (mut quote, mut begins) = (None, None);
        for (here, c) in xml[at + name.len()..reader.at()].bytes().enumerate().map(|(nth, c)| (at + name.len() + nth, c)) {
            match (quote, c) {
                (Some(open), c) => if open == c { quote = None; },
                (None, b'"' | b'\'') => quote = Some(c),
                (None, b' ' | b'\t' | b'\n' | b'\r') => begins = Some(here + 1),
                (None, b'=') => if let Some(begins) = begins.take() {
                    let name = &xml[begins..here];
                    let usual = match name.strip_prefix("xmlns:") {
                        Some(name) => other.iter().find(|(there, _)| *there == name).map(|(there, usual)| (*usual, 6, there.len())).filter(|(usual, ..)| !said(usual)),
                        None if name == "xmlns" => other.iter().find(|(there, _)| there.is_empty()).map(|(_, usual)| (*usual, 5, 0)).filter(|(usual, ..)| !said(usual)),
                        None if name.contains(':') => known(name).map(|(usual, skipped)| (usual, 0, skipped - 1)),
                        None => None,
                    };
                    if let Some((usual, skipped, long)) = usual { out.push_str(&xml[from..begins + skipped]); if skipped == 5 { out.push(':'); } out.push_str(usual); from = begins + skipped + long; }
                },
                _ => {}
            }
        }
    }
    out.push_str(&xml[from..]);
    out
}

/// Parts that say of the text what is no longer so: the picture of its first page, and who signed it.
fn stale(name: &str) -> bool { name.starts_with("Thumbnails/") || name == "META-INF/documentsignatures.xml" || name == "META-INF/macrosignatures.xml" || name == "layout-cache" }

fn manifest(old: &str) -> String {
    let (mut out, mut from, mut reader) = (String::with_capacity(old.len()), 0, Reader::new(old.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if local(tag.name) != b"file-entry" { continue; }
        let name = owned(&tag, "full-path");
        let range = reader.start..reader.at();
        if stale(&name) || name == "Thumbnails/" { out.push_str(&old[from..range.start]); from = range.end; if !tag.empty { reader.next(); from = reader.at(); } }
        // What was made of a template is a text.
        if name == "/" { out.push_str(&old[from..range.start]); out.push_str(&old[range.clone()].replace(&format!("{DOCUMENT}-template"), DOCUMENT)); from = range.end; }
    }
    out.push_str(&old[from..]);
    out
}

/// Who wrote it and when; what was counted in the text is no longer so.
fn meta(old: &str, when: Option<((u32, u32, u32), u32)>) -> String {
    let mut out = String::from(old);
    if find(&out, "office:meta").is_none() { return out; }
    match find(&out, "meta:generator") {
        Some(found) if !found.empty => out.replace_range(found.inside, GENERATOR),
        Some(found) => out.replace_range(found.whole, &format!("<meta:generator>{GENERATOR}</meta:generator>")),
        None => out = added(&out, "office:meta", "", &format!("<meta:generator>{GENERATOR}</meta:generator>")),
    }
    if let Some(found) = find(&out, "meta:document-statistic") { out.replace_range(found.whole, ""); }
    if let Some(((year, month, day), second)) = when {
        let when = format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", second / 3600, second / 60 % 60, second % 60);
        match find(&out, "dc:date") { Some(found) if !found.empty => out.replace_range(found.inside, &when), Some(_) => {} None if out.contains("xmlns:dc=") => out = added(&out, "office:meta", "", &format!("<dc:date>{when}</dc:date>")), None => {} }
    }
    out
}

/// The archive: `old` with another text and other styles, or a new one.
pub fn packed(old: Option<&Files>, content: &str, styles: &str, when: Option<((u32, u32, u32), u32)>) -> Result<Vec<u8>, &'static str> {
    let part = |name: &str, blank: &str| -> Result<String, &'static str> { Ok(old.map(|old| old.read(name)).transpose()?.flatten().and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or_else(|| blank.into())) };
    let mut out = Archive::new(when);
    // First and not packed, so that the kind of the file is at a known place of it.
    out.file("mimetype", false);
    out.write(DOCUMENT.as_bytes());
    let (meta, manifest) = (meta(&part("meta.xml", blank::META)?, when), manifest(&part("META-INF/manifest.xml", blank::MANIFEST)?));
    let texts = [("content.xml", content), ("styles.xml", styles), ("meta.xml", &meta), ("META-INF/manifest.xml", &manifest)];
    let mut met: BTreeSet<&str> = BTreeSet::from(["mimetype"]);
    for (name, text) in texts { met.insert(name); out.file(name, true); out.write(text.as_bytes()); }
    if let Some(old) = old {
        for entry in old.archive.entries() {
            if stale(entry.name) || entry.is_dir() && entry.name == "Thumbnails/" || !met.insert(entry.name) { continue; }
            // What was not packed there is no smaller for it.
            out.file(entry.name, entry.method != 0);
            old.archive.read(&entry, &mut |piece| { out.write(piece); true }).map_err(|_| "a part of the file is damaged")?;
        }
    }
    Ok(out.finish())
}
