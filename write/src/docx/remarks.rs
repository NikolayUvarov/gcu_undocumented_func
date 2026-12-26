//! What is said in the comments of a `.docx` file (258-APP-0346). A part of its own has the words; others beside it say which
//! comment answers which one and what is settled, by the name of the last paragraph of each.
use super::package::{sifted, spaces};
use super::writing::say;
use crate::comments::{date, numbered, roots, tidy, Signs, Told};
use crate::doc::*;
use crate::office::xml::{children, escaped, find, past, spaced};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::{owned, said};
use mind::xml::{local, unescape, Event, Reader as Xml, Tag};

/// The parts with comments: their words, who answers whom, and two that only have more names for them. One that is not there is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts { pub comments: String, pub extended: String, pub ids: String, pub extensible: String }

const COMMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"></w:comments>"#;
const EXTENDED: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"></w15:commentsEx>"#;
/// The names of paragraphs are of a later edition than the rest; an older program is told that it need not know them.
const LATER: [(&str, &str); 2] = [("w14", "http://schemas.microsoft.com/office/word/2010/wordml"), ("mc", "http://schemas.openxmlformats.org/markup-compatibility/2006")];
const ANSWERS: [(&str, &str); 1] = [("w15", "http://schemas.microsoft.com/office/word/2012/wordml")];

/// A comment as its part has it: its name there, all of it, and the name of its last paragraph.
struct One<'a> { name: String, whole: &'a str, last: Option<String> }

fn all(xml: &str) -> Vec<One<'_>> {
    let Some(root) = find(xml, "w:comments") else { return Vec::new() };
    children(&xml[root.inside]).into_iter().filter(|(name, _)| *name == "w:comment").filter_map(|(_, whole)| {
        let (mut reader, mut one) = (Xml::new(whole.as_bytes()), One { name: String::new(), whole, last: None });
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            match tag.name { b"w:comment" => one.name = owned(&tag, "id"), b"w:p" => one.last = said(&tag, "paraId").map(String::from), _ => {} }
        }
        (!one.name.is_empty()).then_some(one)
    }).collect()
}

/// What stands beside the name of a last paragraph: the one it answers, and whether it is settled.
struct Beside<'a> { parent: String, done: bool, whole: &'a str }

fn beside(xml: &str) -> BTreeMap<String, Beside<'_>> {
    let (mut all, mut reader) = (BTreeMap::new(), Xml::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if local(tag.name) != b"commentEx" { continue; }
        let (from, own, parent, done) = (reader.start, owned(&tag, "paraId"), owned(&tag, "paraIdParent"), matches!(said(&tag, "done"), Some("1" | "true" | "on")));
        if !tag.empty { past(&mut reader, tag.name); }
        all.entry(own).or_insert(Beside { parent, done, whole: &xml[from..reader.at()] });
    }
    all
}

/// The names of all comments that are there.
pub fn names(parts: &Parts) -> BTreeSet<String> { all(&parts.comments).into_iter().map(|one| one.name).collect() }

/// What the parts say of each comment, in their order.
pub fn told(parts: &Parts) -> Vec<Told> {
    let (all, beside) = (all(&parts.comments), beside(&parts.extended));
    let named: BTreeMap<&str, &str> = all.iter().filter_map(|one| Some((one.last.as_deref()?, one.name.as_str()))).collect();
    all.iter().map(|one| {
        let tag = Xml::new(one.whole.as_bytes()).next();
        let of = |name: &str| if let Some(Event::Start(tag)) = &tag { owned(tag, name) } else { String::new() };
        let own = one.last.as_ref().and_then(|last| beside.get(last));
        let parent = own.and_then(|own| named.get(own.parent.as_str())).filter(|parent| **parent != one.name).map_or(String::new(), |parent| String::from(*parent));
        Told { parent, done: own.is_some_and(|own| own.done), remark: Remark { who: tidy(&of("author")).replace('\n', " "), when: date(&of("date")), words: words(one.whole), name: one.name.clone(), file: one.whole.into() } }
    }).collect()
}

/// The words of a comment, each paragraph a line.
fn words(whole: &str) -> String {
    let (mut out, mut reader, mut first, mut text) = (String::new(), Xml::new(whole.as_bytes()), true, None);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match tag.name {
                b"w:del" | b"w:moveFrom" | b"mc:Fallback" if !tag.empty => past(&mut reader, tag.name),
                b"w:p" => if !core::mem::take(&mut first) { out.push('\n'); },
                b"w:tab" => out.push('\t'),
                b"w:br" | b"w:cr" => out.push('\n'),
                b"w:noBreakHyphen" => out.push('\u{2011}'),
                b"w:softHyphen" => out.push('\u{AD}'),
                b"w:t" if !tag.empty => text = Some((String::new(), said(&tag, "space") == Some("preserve"))),
                // Where stops for tabs are said no tab stands.
                b"w:pPr" if !tag.empty => past(&mut reader, tag.name),
                _ => {}
            },
            Event::Text(part) => if let Some((text, _)) = &mut text { unescape(core::str::from_utf8(part).unwrap_or(""), text); },
            Event::Data(part) => if let Some((text, _)) = &mut text { text.push_str(core::str::from_utf8(part).unwrap_or("")); },
            Event::End(b"w:t") => if let Some((text, kept)) = text.take() { let text = text.replace(['\n', '\r'], " "); out.push_str(if kept { &text } else { text.trim_matches([' ', '\t']) }); },
            _ => {}
        }
    }
    tidy(&out)
}

/// Whose mark something kept is, and which one.
pub fn sign(kept: &Kept) -> Option<(String, Turn)> {
    let turn = |tag: &Tag| match tag.name { b"w:commentRangeStart" => Some(Turn::Begins), b"w:commentRangeEnd" => Some(Turn::Ends), b"w:commentReference" => Some(Turn::Stands), _ => None };
    let Some(Event::Start(tag)) = Xml::new(kept.file.as_bytes()).next() else { return None };
    turn(&tag).map(|turn| (owned(&tag, "id"), turn))
}

/// The names the comments of a document get in the file: `taken`, those that other ones have there.
pub fn naming(document: &Document, ours: bool, taken: &BTreeSet<String>) -> BTreeMap<Id, Vec<String>> { numbered(document, ours, taken.iter().filter_map(|name| name.parse().ok()).collect::<Vec<_>>().into_iter()) }

/// The marks of a comment's remarks.
pub fn signs(names: &[String], place: bool) -> Vec<Signs> {
    names.iter().map(|name| {
        let of = |what: &str| format!("<w:{what} w:id=\"{}\"/>", escaped(name));
        // Without a range LibreOffice does not see what an answer is to.
        let around = |what: &str| if place && names.len() < 2 { String::new() } else { of(what) };
        Signs { name: name.clone(), marks: [around("commentRangeStart"), around("commentRangeEnd"), of("commentReference")] }
    }).collect()
}

/// The letters the names of someone begin with.
fn letters(who: &str) -> String { who.split_whitespace().filter_map(|name| name.chars().find(|c| c.is_alphanumeric())).take(4).collect() }

/// A comment written anew: `last`, the name of its last paragraph; `styles`, those of its words and of its sign.
fn anew(one: &Told, last: &str, styles: &[String; 2]) -> String {
    let remark = &one.remark;
    let mut out = format!("<w:comment w:id=\"{}\" w:author=\"{}\"", escaped(&remark.name), escaped(&remark.who));
    if !remark.when.is_empty() { out += &format!(" w:date=\"{}Z\"", remark.when); }
    out += &format!(" w:initials=\"{}\">", escaped(&letters(&remark.who)));
    let count = remark.words.split('\n').count();
    for (nth, line) in remark.words.split('\n').enumerate() {
        out += "<w:p";
        if nth + 1 == count { out += &format!(" w14:paraId=\"{last}\""); }
        out += &format!("><w:pPr><w:pStyle w:val=\"{}\"/></w:pPr>", escaped(&styles[0]));
        if nth == 0 { out += &format!("<w:r><w:rPr><w:rStyle w:val=\"{}\"/></w:rPr><w:annotationRef/></w:r>", escaped(&styles[1])); }
        if !line.is_empty() { out += "<w:r>"; say(&mut out, line); out += "</w:r>"; }
        out += "</w:p>";
    }
    out + "</w:comment>"
}

/// All names of paragraphs in a text.
fn known(xml: &str, into: &mut BTreeSet<u32>) { for (at, name) in xml.match_indices("paraId=\"") { if let Some(id) = xml.get(at + name.len()..at + name.len() + 8).and_then(|id| u32::from_str_radix(id, 16).ok()) { into.insert(id); } } }

/// A part with other elements in it.
fn filled(old: &str, root: &str, spaces: &crate::office::xml::Spaces, inside: &str) -> String {
    let Some(found) = find(old, root) else { return old.into() };
    let head = if found.empty { [old[..found.inside.start].trim_end_matches("/>"), ">"].concat() } else { String::from(&old[..found.inside.start]) };
    let mut head = spaced(head, spaces);
    if spaces.iter().any(|(name, _)| *name == "w14") {
        // Those that need not be known.
        match head.find("mc:Ignorable=\"") {
            Some(at) => { let at = at + 14; let end = head[at..].find('"').map_or(at, |end| at + end); if !head[at..end].split(' ').any(|name| name == "w14") { head.insert_str(at, if at == end { "w14" } else { "w14 " }); } }
            None => head = [head.trim_end_matches('>'), " mc:Ignorable=\"w14\">"].concat(),
        }
    }
    [head.as_str(), inside, "</", root, ">", &old[found.whole.end..]].concat()
}

/// The parts as they are to be, those of a file nobody changed there as they were. `now`: what is said of the comments the text
/// has, `marks`: the names of those that had a mark in the text of the file, `content`: the text.
pub fn written(old: &Parts, now: &[Told], marks: &BTreeSet<&str>, styles: &[String; 2], strict: bool, content: &str) -> Parts {
    let (before, was) = (all(&old.comments), told(old));
    let there: BTreeMap<&str, usize> = before.iter().enumerate().rev().map(|(nth, one)| (one.name.as_str(), nth)).collect();
    let by: BTreeMap<&str, usize> = now.iter().enumerate().map(|(nth, one)| (one.remark.name.as_str(), nth)).collect();
    let heads = roots(&was, |nth| marks.contains(was[nth].remark.name.as_str()));
    // Those of the text stand where they stood, those that nothing in it leads to stay, and new ones come last.
    let mut order: Vec<(Option<usize>, Option<usize>)> = Vec::new();
    for (nth, one) in before.iter().enumerate() {
        if there[one.name.as_str()] != nth { continue; }
        match by.get(one.name.as_str()) { Some(&new) => order.push((Some(nth), Some(new))), None => if heads[nth].is_none() { order.push((Some(nth), None)); } }
    }
    order.extend((0..now.len()).filter(|&new| !there.contains_key(now[new].remark.name.as_str())).map(|new| (None, Some(new))));
    // Answers stand in their order.
    let mut last: BTreeMap<&str, usize> = BTreeMap::new();
    let along = order.iter().filter_map(|(_, new)| new.filter(|&new| !now[new].parent.is_empty())).all(|new| last.insert(&now[new].parent, new).is_none_or(|last| last < new));
    if !along { order.sort_by_key(|(_, new)| *new); }
    // Whether something else is said of who answers whom than there.
    let head = |nth: usize| heads[nth].map(|head| (was[head].remark.name.as_str(), was[head].done));
    let same = |old: usize, new: usize| { let of = &now[new]; let (name, done) = if of.parent.is_empty() { (of.remark.name.as_str(), of.done) } else { (of.parent.as_str(), by.get(of.parent.as_str()).is_some_and(|&head| now[head].done)) }; head(old) == Some((name, done)) || heads[old] == None && of.parent.is_empty() && !of.done };
    let talk = order.iter().any(|(old, new)| new.is_some_and(|new| old.is_none_or(|old| !same(old, new)))) || order.len() < before.len();
    let wanted = talk && (!old.extended.is_empty() || now.iter().any(|one| one.done || !one.parent.is_empty()));
    let mut ids = BTreeSet::new();
    known(&old.comments, &mut ids);
    known(content, &mut ids);
    let mut fresh = |one: &Told| {
        let mut id = one.remark.name.bytes().chain(one.remark.who.bytes()).chain(one.remark.when.bytes()).chain(one.remark.words.bytes()).fold(0x811c_9dc5u32, |sum, b| (sum ^ u32::from(b)).wrapping_mul(0x0100_0193)) & 0x7FFF_FFFF;
        while id == 0 || id >= 0x7FFF_FFFF || !ids.insert(id) { id = id % 0x7FFF_FFFE + 1; }
        format!("{id:08X}")
    };
    let (mut inside, mut lasts, mut changed) = (String::new(), BTreeMap::new(), order.len() != before.len() || order.iter().map(|(old, _)| *old).ne((0..before.len()).map(Some)));
    for (old, new) in &order {
        let own = old.map(|old| &before[old]);
        let Some(one) = new.map(|new| &now[new]) else { if let Some(own) = own { inside.push_str(own.whole); if let Some(last) = &own.last { lasts.insert(own.name.as_str(), last.clone()); } } continue };
        let mut last = own.and_then(|own| own.last.clone());
        match own.filter(|own| own.whole == one.remark.file) {
            // Its last paragraph gets a name where one is needed.
            Some(own) => match ["<w:p>", "<w:p ", "<w:p/>"].iter().filter_map(|tag| own.whole.rfind(tag)).max().filter(|_| last.is_none() && wanted) {
                Some(at) => { let id = fresh(one); inside.extend([&own.whole[..at + 4], " w14:paraId=\"", &id, "\"", &own.whole[at + 4..]]); (last, changed) = (Some(id), true); }
                None => inside.push_str(own.whole),
            },
            None => { let id = last.unwrap_or_else(|| fresh(one)); inside.push_str(&anew(one, &id, styles)); (last, changed) = (Some(id), true); }
        }
        if let Some(last) = last { lasts.insert(one.remark.name.as_str(), last); }
    }
    let mut out = old.clone();
    if !changed && !wanted { return out; }
    if changed {
        let spaces: Vec<(&str, &str)> = spaces(strict)[..1].iter().chain(&LATER).copied().collect();
        out.comments = filled(if old.comments.is_empty() { COMMENTS } else { &old.comments }, "w:comments", &spaces, &inside);
        // In the strict form the names stand for others.
        if old.comments.is_empty() && strict { out.comments = out.comments.replacen("http://schemas.openxmlformats.org/wordprocessingml/2006/main", spaces[0].1, 1); }
    }
    if wanted || changed && !old.extended.is_empty() {
        let (beside, mut inside) = (beside(&old.extended), String::new());
        let names: BTreeSet<&String> = lasts.values().collect();
        for (old, new) in &order {
            let name = new.map_or_else(|| before[old.unwrap_or(0)].name.as_str(), |new| now[new].remark.name.as_str());
            let Some(last) = lasts.get(name) else { continue };
            let known = beside.get(last).filter(|known| known.parent.is_empty() || names.contains(&known.parent));
            let Some(new) = new else { if let Some(known) = known { inside.push_str(known.whole); } continue };
            if let Some(known) = known.filter(|_| old.is_some_and(|old| same(old, *new))) { inside.push_str(known.whole); continue; }
            let one = &now[*new];
            let done = if one.parent.is_empty() { one.done } else { by.get(one.parent.as_str()).is_some_and(|&head| now[head].done) };
            let parent = lasts.get(one.parent.as_str()).map_or(String::new(), |parent| format!(" w15:paraIdParent=\"{parent}\""));
            inside += &format!("<w15:commentEx w15:paraId=\"{last}\"{parent} w15:done=\"{}\"/>", u8::from(done));
        }
        let text = if old.extended.is_empty() { EXTENDED } else { &old.extended };
        let mut reader = Xml::new(text.as_bytes());
        let root = core::iter::from_fn(|| reader.next()).find_map(|event| if let Event::Start(tag) = event { core::str::from_utf8(tag.name).ok() } else { None }).unwrap_or("");
        out.extended = filled(text, root, &ANSWERS, &inside);
    }
    // Names of comments that are gone go as well.
    let left: BTreeSet<&String> = lasts.values().collect();
    let gone: BTreeSet<&String> = before.iter().filter_map(|one| one.last.as_ref()).filter(|last| !left.contains(last)).collect();
    if !gone.is_empty() {
        let mut lost = BTreeSet::new();
        out.ids = sifted(&old.ids, b"commentId", |tag, _| gone.contains(&owned(tag, "paraId")).then(|| { lost.insert(owned(tag, "durableId")); String::new() }));
        out.extensible = sifted(&old.extensible, b"commentExtensible", |tag, _| lost.contains(&owned(tag, "durableId")).then(String::new));
    }
    out
}
