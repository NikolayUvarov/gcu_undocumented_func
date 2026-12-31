//! XML of office documents as text: found, added to, with the names of its spaces everybody uses.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::xml::{unescape, Event, Reader, Tag};

/// Names for spaces of names, and what each stands for.
pub type Spaces = [(&'static str, &'static str)];

/// Attributes by their names with the prefixes, values as they are written.
pub type Attributes = Vec<(String, String)>;
pub fn attributes(tag: &Tag) -> Attributes { tag.attributes().map(|(name, value)| (String::from_utf8_lossy(name).into(), String::from_utf8_lossy(value).into())).collect() }
pub fn value<'a>(of: &'a Attributes, name: &str) -> Option<&'a str> { of.iter().find(|(other, _)| other == name).map(|(_, value)| value.as_str()) }
pub fn put(of: &mut Attributes, name: &str, value: &str) { match of.iter_mut().find(|(other, _)| other == name) { Some((_, old)) => *old = value.into(), None => of.push((name.into(), value.into())) } }
pub fn text(of: &Attributes) -> String { let mut out = String::new(); for (name, value) in of { let quote = if value.contains('"') { '\'' } else { '"' }; out.extend([" ", name, "="]); out.push(quote); out += value; out.push(quote); } out }

/// A text as XML has it in an element or in an attribute.
pub fn escaped(text: &str) -> String { let mut out = String::with_capacity(text.len()); escape(text, &mut out); out }
pub fn escape(text: &str, out: &mut String) {
    for c in text.chars() { match c { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '"' => out.push_str("&quot;"), '\n' => out.push_str("&#10;"), '\t' => out.push_str("&#9;"), '\r' => out.push_str("&#13;"), c => out.push(c) } }
}

/// The first tag there.
pub fn first(xml: &str) -> Option<Tag<'_>> { let mut reader = Reader::new(xml.as_bytes()); core::iter::from_fn(|| reader.next()).find_map(|event| if let Event::Start(tag) = event { Some(tag) } else { None }) }

/// Past the end of the element a reader is in, by its name.
pub fn past(reader: &mut Reader, name: &[u8]) {
    let mut depth = 1;
    while depth > 0 { match reader.next() { Some(Event::Start(tag)) if tag.name == name && !tag.empty => depth += 1, Some(Event::End(end)) if end == name => depth -= 1, Some(_) => {} None => return } }
}

/// What stands in an element.
pub fn inside(whole: &str) -> &str {
    let mut reader = Reader::new(whole.as_bytes());
    match reader.next() { Some(Event::Start(tag)) if !tag.empty => { let from = reader.at(); let to = whole.rfind("</").filter(|&to| to >= from).unwrap_or(whole.len()); &whole[from..to] } _ => "" }
}

/// The elements that stand right in a stretch of it, by their names.
pub fn children(xml: &str) -> Vec<(&str, &str)> {
    let (mut all, mut reader, mut depth, mut from) = (Vec::new(), Reader::new(xml.as_bytes()), 0usize, None);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => { if depth == 0 { from = core::str::from_utf8(tag.name).ok().map(|name| (name, reader.start)); } if !tag.empty { depth += 1; continue; } }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => continue,
        }
        if depth == 0 { if let Some((name, from)) = from.take() { all.push((name, &xml[from..reader.at()])); } }
    }
    all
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

/// The ends of what is only begun in a stretch of XML, the innermost first.
pub fn closing(xml: &str) -> String {
    let (mut open, mut reader) = (Vec::new(), Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() { match event { Event::Start(tag) => if !tag.empty { open.push(tag.name); }, Event::End(_) => { open.pop(); } _ => {} } }
    open.iter().rev().map(|name| format!("</{}>", core::str::from_utf8(name).unwrap_or(""))).collect()
}

/// The elements in their places among each other, as `order` names them; others stay behind those before them.
pub fn ordered(elements: &mut [(String, String)], order: &[&str]) {
    let mut place = 0;
    let mut places: Vec<usize> = elements.iter().map(|(name, _)| { if let Some(at) = order.iter().position(|other| other == name) { place = at; } place }).collect();
    // Few of them, and mostly in order.
    for at in 1..elements.len() { let mut to = at; while to > 0 && places[to - 1] > places[to] { places.swap(to - 1, to); elements.swap(to - 1, to); to -= 1; } }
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
pub fn spaced(xml: String, spaces: &Spaces) -> String {
    let mut reader = Reader::new(xml.as_bytes());
    let Some(tag) = core::iter::from_fn(|| reader.next()).find_map(|event| if let Event::Start(tag) = event { Some(tag) } else { None }) else { return xml };
    let known: Vec<&[u8]> = tag.attributes().map(|(name, _)| name).collect();
    let more: String = spaces.iter().filter(|(name, _)| !known.contains(&format!("xmlns:{name}").as_bytes())).map(|(name, of)| format!(" xmlns:{name}=\"{of}\"")).collect();
    if more.is_empty() { return xml; }
    let at = reader.start + 1 + tag.name.len();
    [&xml[..at], &more, &xml[at..]].concat()
}

/// The document with the names everybody uses for its spaces of names, `office:` and others, if it has some of its own.
pub fn usual(xml: String, spaces: &Spaces) -> String {
    let mut reader = Reader::new(xml.as_bytes());
    let Some(root) = core::iter::from_fn(|| reader.next()).find_map(|event| if let Event::Start(tag) = event { Some(tag) } else { None }) else { return xml };
    // What a name begins with there, and here.
    let mut other: Vec<(&str, &str)> = Vec::new();
    for (name, value) in root.attributes() {
        let (Ok(name), Ok(value)) = (core::str::from_utf8(name), core::str::from_utf8(value)) else { continue };
        let Some(name) = name.strip_prefix("xmlns").map(|name| name.trim_start_matches(':')) else { continue };
        if let Some((usual, _)) = spaces.iter().find(|(_, of)| *of == value) { if *usual != name { other.push((name, usual)); } }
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

/// Where what a tag says of an address leads otherwise, with that said there. `of`: that attribute, if a tag has it; `way`: the other
/// address, if it is one.
pub fn readdressed<'a>(xml: &'a str, of: impl Fn(&Tag<'a>) -> Option<&'a [u8]>, way: impl Fn(&str) -> String) -> Option<String> {
    let (mut out, mut from, mut reader) = (String::new(), 0, Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        let Some(value) = of(&tag) else { continue };
        let at = value.as_ptr() as usize - xml.as_ptr() as usize;
        let mut old = String::new();
        unescape(&xml[at..at + value.len()], &mut old);
        let new = way(&old);
        if new == old { continue; }
        out.push_str(&xml[from..at]);
        out.push_str(&escaped(&new));
        from = at + value.len();
    }
    if from == 0 { return None; }
    out.push_str(&xml[from..]);
    Some(out)
}
