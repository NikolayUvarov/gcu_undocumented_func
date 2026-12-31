//! Comments of an `.odt` file (258-APP-0346): each is an annotation in the text, before the words it is on, whose end has a mark
//! by its name. An answer is one more annotation that names the one it answers.
use crate::comments::{date, gathered, marked, spot, standing, telling, tidy, Signs, Told, COMMENT};
use crate::doc::*;
use crate::office::xml::{attributes, escaped, put as set, text as written, value};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mind::xml::{local, unescape, Event, Reader as Xml};

const DC: (&str, &str) = ("xmlns:dc", "http://purl.org/dc/elements/1.1/");
const LOEXT: (&str, &str) = ("xmlns:loext", "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0");

/// A mark in the text: the end of an annotation, or an annotation with its name, the one it answers, and whether it is settled.
struct Mark { ends: bool, name: String, parent: String, done: bool }
fn mark(file: &str) -> Option<Mark> {
    let Some(Event::Start(tag)) = Xml::new(file.as_bytes()).next() else { return None };
    let own = attributes(&tag);
    let of = |name: &str| { let mut out = String::new(); unescape(value(&own, name).unwrap_or(""), &mut out); out };
    let later = |name: &str| ["office:", "loext:"].iter().map(|space| of(&format!("{space}{name}"))).find(|value| !value.is_empty()).unwrap_or_default();
    match local(tag.name) { b"annotation" | b"annotation-end" => Some(Mark { ends: local(tag.name) == b"annotation-end", name: of("office:name"), parent: later("parent-name"), done: later("resolved") == "true" }), _ => None }
}

/// What an annotation says: who, when, and the words, each paragraph a line.
fn remark(file: &str) -> Remark {
    let (mut who, mut when, mut words, mut reader) = (String::new(), String::new(), String::new(), Xml::new(file.as_bytes()));
    // In which of them the reader is, whether a paragraph came before, and whether a space here is one with the one before it.
    let (mut inside, mut first, mut gap) = (0u8, true, true);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match local(tag.name) {
                b"creator" if !tag.empty => inside = 1,
                b"date" if !tag.empty => inside = 2,
                b"p" | b"h" => { if !core::mem::take(&mut first) { words.push('\n'); } gap = true; inside = if tag.empty { 0 } else { 3 }; }
                b"s" if inside == 3 => { let count = tag.attribute("c").and_then(|count| core::str::from_utf8(count).ok()?.parse().ok()).unwrap_or(1usize).min(1000); words.push_str(&" ".repeat(count)); gap = false; }
                b"tab" if inside == 3 => { words.push('\t'); gap = false; }
                b"line-break" if inside == 3 => { words.push('\n'); gap = false; }
                _ => {}
            },
            Event::End(name) => if matches!(local(name), b"creator" | b"date" | b"p" | b"h") { inside = 0; },
            Event::Text(text) | Event::Data(text) => {
                let mut said = String::new();
                unescape(core::str::from_utf8(text).unwrap_or(""), &mut said);
                match inside {
                    1 => who.push_str(&said),
                    2 => when.push_str(&said),
                    3 => for c in said.chars() { if matches!(c, ' ' | '\t' | '\n' | '\r') { if !gap { words.push(' '); } gap = true; } else { words.push(c); gap = false; } },
                    _ => {}
                }
            }
        }
    }
    Remark { who: tidy(&who).replace(['\n', '\t'], " "), when: date(&when), words: tidy(&words), name: String::new(), file: file.into() }
}

/// The annotations of a document that was read become its comments.
pub fn gather(document: &mut Document) {
    let mut marks: Vec<(Id, Mark)> = Vec::new();
    for run in document.paragraphs.iter().flat_map(|p| &p.rich.runs) {
        if let Some(Thing::Kept(kept)) = document.get(run.look.object).filter(|thing| matches!(thing, Thing::Kept(kept) if kept.what == COMMENT)) { if let Some(mark) = mark(&kept.file) { marks.push((run.look.object, mark)); } }
    }
    if marks.is_empty() { return; }
    let mut ends: BTreeMap<&str, usize> = BTreeMap::new();
    for (nth, (_, mark)) in marks.iter().enumerate().filter(|(_, (_, mark))| mark.ends) { ends.insert(&mark.name, nth); }
    let mut signs: BTreeMap<Id, (String, Turn)> = BTreeMap::new();
    let (mut begun, mut met): (BTreeSet<&str>, BTreeSet<&str>) = (BTreeSet::new(), BTreeSet::new());
    // LibreOffice has answers in the order of the ends of their words.
    let mut told: Vec<(usize, Told)> = Vec::new();
    for (nth, (id, mark)) in marks.iter().enumerate() {
        if mark.ends { if begun.contains(mark.name.as_str()) { signs.insert(*id, (mark.name.clone(), Turn::Ends)); } continue; }
        // One without a name of its own has no end.
        let own = !mark.name.is_empty() && met.insert(&mark.name);
        let name = if own { mark.name.clone() } else { format!("\0{id}") };
        let end = ends.get(mark.name.as_str()).copied().filter(|&end| own && end > nth);
        if end.is_some() { begun.insert(&mark.name); }
        signs.insert(*id, (name.clone(), if end.is_some() { Turn::Begins } else { Turn::Stands }));
        let Some(Thing::Kept(kept)) = document.get(*id) else { continue };
        told.push((end.unwrap_or(nth), Told { parent: mark.parent.clone(), done: mark.done, remark: Remark { name, ..remark(&kept.file) } }));
    }
    told.sort_by_key(|(at, _)| *at);
    gathered(document, told.into_iter().map(|(_, told)| told).collect(), |id, _| signs.get(&id).cloned());
}

/// A line of an annotation, with spaces that stay.
fn line(text: &str, out: &mut String) {
    let mut before = None;
    let mut all = text.chars().peekable();
    while let Some(c) = all.next() {
        match c {
            ' ' if before.is_none_or(|c| matches!(c, ' ' | '\t')) || all.peek().is_none() => out.push_str("<text:s/>"),
            '\t' => out.push_str("<text:tab/>"),
            c => out.push_str(&escaped(c.encode_utf8(&mut [0; 4]))),
        }
        before = Some(c);
    }
}

/// The annotation of a remark: the file's own one with what is said of it now, or a new one. `turned`: it was settled, or is open again.
fn annotation(remark: &Remark, name: &str, names: &[String], nth: usize, done: bool, turned: bool) -> String {
    let named = !name.starts_with('\0');
    if let Some(Event::Start(tag)) = Xml::new(remark.file.as_bytes()).next() {
        let was = mark(&remark.file).unwrap_or(Mark { ends: false, name: String::new(), parent: String::new(), done: false });
        let mut own = attributes(&tag);
        let old = own.clone();
        let more = |own: &mut _| if !remark.file.contains(" loext:") && value(own, LOEXT.0).is_none() { set(own, LOEXT.0, LOEXT.1); };
        if named && was.name != name { set(&mut own, "office:name", &escaped(name)); }
        if nth > 0 && !names.contains(&was.parent) { more(&mut own); own.retain(|(name, _)| name != "office:parent-name"); set(&mut own, "loext:parent-name", &escaped(&names[0])); }
        if turned && was.done != done { more(&mut own); own.retain(|(name, _)| name != "office:resolved"); set(&mut own, "loext:resolved", &done.to_string()); }
        if own == old { return remark.file.clone(); }
        let end = Xml::new(remark.file.as_bytes());
        let rest = { let mut reader = end; reader.next(); reader.at() };
        return format!("<office:annotation{}{}{}", written(&own), if tag.empty { "/>" } else { ">" }, &remark.file[rest..]);
    }
    let mut own = alloc::vec![(String::from(DC.0), String::from(DC.1))];
    if named { set(&mut own, "office:name", &escaped(name)); }
    if nth > 0 || done { set(&mut own, LOEXT.0, LOEXT.1); }
    if nth > 0 { set(&mut own, "loext:parent-name", &escaped(&names[0])); }
    if done { set(&mut own, "loext:resolved", "true"); }
    let mut out = format!("<office:annotation{}>", written(&own));
    if !remark.who.is_empty() { out += &format!("<dc:creator>{}</dc:creator>", escaped(&remark.who)); }
    if !remark.when.is_empty() { out += &format!("<dc:date>{}</dc:date>", remark.when); }
    for text in remark.words.split('\n') { out += "<text:p>"; line(text, &mut out); out += "</text:p>"; }
    out + "</office:annotation>"
}

/// The comments of a document become annotations in its text; what is said of each.
pub fn put(document: &mut Document) -> Vec<Told> {
    let all = standing(document);
    let mut taken: BTreeSet<String> = document.source.marks.iter().map(|mark| mark.name.clone()).chain(document.comments.values().flat_map(|comment| comment.said.iter().map(|remark| remark.name.clone()))).collect();
    let (mut names, mut met, mut last): (BTreeMap<Id, Vec<String>>, BTreeSet<String>, usize) = (BTreeMap::new(), BTreeSet::new(), 0);
    for (id, extent) in &all {
        let place = spot(document, document.paragraphs[extent.from.paragraph].rich.look(extent.from.at).object) == Some(*id);
        let said = &document.comments[id].said;
        let of = said.iter().enumerate().map(|(nth, remark)| {
            // What has an end or an answer needs a name.
            let own = !remark.name.is_empty() && (!remark.name.starts_with('\0') || place && (nth > 0 || said.len() == 1));
            if own && met.insert(remark.name.clone()) { return remark.name.clone(); }
            loop { last += 1; let name = format!("comment{last}"); if taken.insert(name.clone()) { return name; } }
        }).collect();
        names.insert(*id, of);
    }
    let told = telling(document, &names);
    marked(document, [true, false, true], |id, comment, place| {
        let names = &names[&id];
        let turned = comment.said.first().and_then(|first| mark(&first.file)).is_some_and(|was| was.done != comment.done);
        comment.said.iter().zip(names).enumerate().map(|(nth, (remark, name))| {
            let own = annotation(remark, name, names, nth, comment.done, turned);
            let end = if place { String::new() } else { format!("<office:annotation-end office:name=\"{}\"/>", escaped(name)) };
            Signs { name: name.clone(), marks: [own.clone(), end, if place { own } else { String::new() }] }
        }).collect()
    });
    told
}
