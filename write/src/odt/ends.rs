//! The heads and feet of pages in an `.odt` file (258-APP-0364). Each kind of page has its own in styles.xml, with styles there
//! that the text knows nothing of. What is held of such a file is its content, those styles, and what stands in each of the heads
//! and feet that its pages have. No system calls: tested on the host by tests/write_odt_host.rs.
use super::layouts::begins;
use crate::doc::{Document, Id, Thing};
use crate::office::xml::{attributes, find, first, past, text as written};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

/// Stands before the names of the styles that only heads and feet have: the text has others by the same names. No file has it.
pub const SIGN: char = '\u{FDD0}';

/// What an element is called that a kind of page has for each head and foot, in the order of [`ENDS`].
const NAMES: [&str; 6] = ["header", "footer", "header-first", "footer-first", "header-left", "footer-left"];
/// The order they stand in there.
const ORDER: [usize; 6] = [0, 4, 2, 1, 5, 3];
/// One with nothing in it.
const NONE: &str = "<text:p/>";
const LOEXT: &str = "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";

/// The parts of the text that is held.
pub struct Parts { pub main: Range<usize>, /** The styles of heads and feet. */ pub own: Range<usize>, pub ends: [Range<usize>; 6] }

pub fn parts(text: &str) -> Parts {
    let mut cuts: Vec<usize> = text.rmatch_indices('\0').take(7).map(|(at, _)| at).collect();
    if cuts.len() < 7 { return Parts { main: 0..text.len(), own: text.len()..text.len(), ends: core::array::from_fn(|_| text.len()..text.len()) }; }
    cuts.reverse();
    cuts.push(text.len());
    let part = |nth: usize| cuts[nth] + 1..cuts[nth + 1];
    Parts { main: 0..cuts[0], own: part(0), ends: core::array::from_fn(|nth| part(nth + 1)) }
}

/// A head or a foot in the file: where it stands, what is in it, and whether that is seen.
#[derive(Clone, Debug)]
pub struct Found { pub whole: Range<usize>, pub inside: Range<usize>, pub seen: bool }

/// A kind of page.
pub struct Kind { /** Where all of it is. */ pub whole: Range<usize>, pub name: String, pub layout: String, pub next: String, /** Only pages of odd numbers are of it, or of even ones. */ side: Option<bool>, pub tag: Range<usize>, empty: bool, pub ends: [Option<Found>; 6] }

impl Kind {
    /// What it has there that is seen. One of the first page, or of even ones, is seen only beside that of all.
    pub fn seen(&self, nth: usize) -> Option<&Found> { let own = |nth: usize| self.ends[nth].as_ref().filter(|found| found.seen); own(nth % 2).and(own(nth)) }
}

pub fn kinds(named: &str) -> Vec<Kind> {
    let (mut all, mut evens, mut reader): (Vec<Kind>, Vec<(String, bool)>, Reader) = (Vec::new(), Vec::new(), Reader::new(named.as_bytes()));
    let mut open = false;
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) if local(tag.name) == b"page-layout" => match said(&tag, "page-usage") { Some("left") => evens.push((owned(&tag, "name"), true)), Some("right") => evens.push((owned(&tag, "name"), false)), _ => {} },
            Event::Start(tag) if local(tag.name) == b"master-page" => {
                let layout = owned(&tag, "page-layout-name");
                open = !tag.empty;
                all.push(Kind { whole: reader.start..reader.at(), name: owned(&tag, "name"), side: evens.iter().find(|(name, _)| *name == layout).map(|(_, even)| *even), layout, next: owned(&tag, "next-style-name"), tag: reader.start..reader.at(), empty: tag.empty, ends: Default::default() });
            }
            Event::Start(tag) if open => if let Some(nth) = NAMES.iter().position(|name| name.as_bytes() == local(tag.name)) {
                let (from, inside) = (reader.start, reader.at());
                if !tag.empty { past(&mut reader, tag.name); }
                let inside = inside..if tag.empty { inside } else { reader.start.max(inside) };
                let seen = said(&tag, "display") != Some("false") && worded(&named[inside.clone()]);
                if let Some(kind) = all.last_mut() { kind.ends[nth].get_or_insert(Found { whole: from..reader.at(), inside, seen }); }
            },
            Event::End(name) => match local(name) { b"master-page" => { open = false; if let Some(kind) = all.last_mut() { kind.whole.end = reader.at(); } } b"master-styles" => break, _ => {} },
            _ => {}
        }
    }
    all
}
// Whether something is there that stands on pages.
fn worded(inside: &str) -> bool {
    let mut reader = Reader::new(inside.as_bytes());
    while let Some(event) = reader.next() { if let Event::Start(tag) = event { match local(tag.name) { b"p" | b"h" | b"table" => return true, b"tracked-changes" => past(&mut reader, tag.name), _ => {} } } }
    false
}

/// The kinds of pages a text is on: that of its first page, that of most of them, and that of even ones if two take turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turns { pub first: usize, pub main: usize, pub even: Option<usize> }

/// `begins`: the kind that the first paragraph asks for.
pub fn turns(kinds: &[Kind], begins: Option<&str>) -> Option<Turns> {
    let of = |name: &str| kinds.iter().position(|kind| kind.name == name);
    let first = begins.and_then(of).or_else(|| of("Standard")).or((!kinds.is_empty()).then_some(0))?;
    let (mut main, mut page) = (first, 1);
    // A first page has another kind after it, which goes on.
    for _ in 0..8 {
        let own = &kinds[main];
        let Some(next) = (!own.next.is_empty() && own.next != own.name).then(|| of(&own.next)).flatten() else { break };
        if kinds[next].next == own.name {
            // A left page and a right one take turns.
            let even = own.side.or(kinds[next].side.map(|even| !even)).unwrap_or(page % 2 == 0);
            let (odd, even) = if even { (next, main) } else { (main, next) };
            return Some(Turns { first: if first == even { odd } else { first }, main: odd, even: Some(even) });
        }
        (main, page) = (next, page + 1);
    }
    Some(Turns { first, main, even: None })
}

/// Where the file has a head or a foot: of which kind of page, and which one it is there. `alone`: that kind has nothing of what
/// all pages have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place { pub kind: usize, pub nth: usize, pub alone: bool }

pub fn places(kinds: &[Kind], turns: &Turns) -> [Place; 6] {
    core::array::from_fn(|nth| {
        // Another kind of page may have one of its first page or of its even ones beside that of all.
        let alone = |kind: usize| Place { kind, nth: if kinds[kind].seen(nth).is_some() { nth } else { nth % 2 }, alone: true };
        match (nth / 2, turns.even) { (1, _) if turns.first != turns.main => alone(turns.first), (2, Some(even)) => alone(even), _ => Place { kind: turns.main, nth, alone: false } }
    })
}

/// What stands on the pages of a text in the places that a kind of page has for all of them and for the even ones.
fn on<'a>(kinds: &[Kind], turns: &Turns, named: &'a str) -> [Option<&'a str>; 4] {
    let there = |kind: usize, nth: usize| kinds[kind].seen(nth).map(|found| &named[found.inside.clone()]).map(|inside| if inside == NONE { "" } else { inside });
    let all = [0, 1].map(|foot| there(turns.main, foot));
    let even = [0, 1].map(|foot| match turns.even { Some(even) => there(even, foot).or(all[foot].map(|_| "")), None => there(turns.main, 4 + foot) });
    [all[0], all[1], even[0], even[1]]
}
/// The other kinds of pages the text asks for whose heads and feet are the same: they stay so.
pub fn along(kinds: &[Kind], turns: &Turns, content: &str, named: &str) -> Vec<usize> {
    let wanted = on(kinds, turns, named);
    let alone = |nth: usize| Turns { first: nth, main: nth, even: None };
    let own = |nth: usize| ![Some(turns.first), Some(turns.main), turns.even].contains(&Some(nth)) && (kinds[nth].next.is_empty() || kinds[nth].next == kinds[nth].name) && (2..4).all(|end| kinds[nth].seen(end).is_none());
    (0..kinds.len()).filter(|&nth| own(nth) && asked(&kinds[nth].name, content, named) && on(kinds, &alone(nth), named) == wanted).collect()
}
/// Whether a paragraph or a table asks for a kind of page.
pub fn asked(name: &str, content: &str, named: &str) -> bool { !name.is_empty() && [content, named].iter().any(|text| text.contains(&format!("master-page-name=\"{name}\""))) }

/// What stands on pages in the place of a head or a foot: what all pages have there, nothing, or something of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown { #[default] Same, Blank, Own }

fn shown(kinds: &[Kind], places: &[Place; 6]) -> [Shown; 6] {
    core::array::from_fn(|nth| {
        let there = |nth: usize| kinds[places[nth].kind].seen(places[nth].nth).is_some();
        if there(nth) { Shown::Own } else if places[nth].alone && there(nth % 2) { Shown::Blank } else { Shown::Same }
    })
}

// Whether names can be told apart by the sign.
fn clear(content: &str, named: &str) -> bool { !named.contains([SIGN, '\0']) && !content.contains("=\"\u{FDD0}") }

/// The content with the heads and feet its pages have; what each is, and how many others there are.
pub fn joined(mut content: String, named: &str) -> (String, [Shown; 6], usize) {
    let kinds = kinds(named);
    let there = |kinds: &[Kind]| kinds.iter().flat_map(|kind| &kind.ends).flatten().filter(|found| found.seen).count();
    let begins = begins(&content, named);
    let (Some(turns), false) = (turns(&kinds, begins.as_deref()), !clear(&content, named)) else { let left = there(&kinds); return (content, Default::default(), left); };
    let places = places(&kinds, &turns);
    let (shown, left) = (shown(&kinds, &places), others(&kinds, &places, &turns, &content, named));
    if shown == [Shown::Same; 6] { return (content, shown, left); }
    let own = find(named, "office:automatic-styles").map_or("", |found| &named[found.whole]);
    let names = defined(own);
    content.reserve_exact(own.len() + own.len() / 8 + 64);
    content.push('\0');
    signed(own, &names, &mut content);
    for (place, shown) in places.iter().zip(&shown) {
        content.push('\0');
        if let (Shown::Own, Some(found)) = (shown, kinds[place.kind].seen(place.nth)) { signed(&named[found.inside.clone()], &names, &mut content); }
    }
    (content, shown, left)
}
// How many heads and feet of the kinds of pages that the text asks for are not among those that are shown.
fn others(kinds: &[Kind], places: &[Place; 6], turns: &Turns, content: &str, named: &str) -> usize {
    let along = along(kinds, turns, content, named);
    let mut met: BTreeSet<usize> = [turns.first, turns.main].into_iter().chain(turns.even).chain((0..kinds.len()).filter(|nth| !along.contains(nth) && asked(&kinds[*nth].name, content, named))).collect();
    loop {
        let next: Vec<usize> = met.iter().filter_map(|&nth| kinds.iter().position(|kind| kind.name == kinds[nth].next)).filter(|next| !met.contains(next)).collect();
        if next.is_empty() { break; }
        met.extend(next);
    }
    met.iter().flat_map(|&kind| (0..6).map(move |nth| (kind, nth))).filter(|&(kind, nth)| kinds[kind].ends[nth].as_ref().is_some_and(|found| found.seen) && !places.iter().any(|place| (place.kind, place.nth) == (kind, nth) && kinds[kind].seen(nth).is_some())).count()
}

/// The heads and feet that a kind of page is to have for the same as most pages of the text.
pub fn copied(kinds: &[Kind], turns: &Turns, named: &str) -> String {
    let mut out = String::new();
    for own in ORDER {
        let found = match (own / 2, turns.even) { (1, _) => None, (2, Some(even)) => kinds[turns.main].seen(own % 2).map(|_| kinds[even].seen(own % 2).map_or(NONE, |found| &named[found.inside.clone()])), _ => kinds[turns.main].seen(own).map(|found| &named[found.inside.clone()]) };
        if let Some(inside) = found { out.push_str(&format!("<style:{0}>{inside}</style:{0}>", NAMES[own])); }
    }
    out
}

/// The names of the styles without names of their own that a part of the file has.
pub fn defined(xml: &str) -> BTreeSet<&str> {
    let (mut names, mut open, mut reader) = (BTreeSet::new(), false, Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match local(tag.name) { b"automatic-styles" => open = !tag.empty, b"body" | b"master-styles" => break, b"page-layout" => {} _ if open => for (name, value) in tag.attributes() { if name == b"style:name" { if let Ok(value) = core::str::from_utf8(value) { names.insert(value); } } }, _ => {} },
            Event::End(name) if local(name) == b"automatic-styles" => break,
            _ => {}
        }
    }
    names
}
/// Whether what an attribute says is the name of a style that may have no name of its own.
pub fn names(attribute: &str) -> bool { attribute.ends_with("style-name") && !["style:parent-style-name", "style:next-style-name"].contains(&attribute) || attribute == "text:style-override" }
/// Where the names of styles stand in a part of a file.
fn stand<'a>(xml: &'a str, tag: &Tag<'a>) -> impl Iterator<Item = (usize, &'a str)> {
    let defines = local(tag.name) != b"page-layout";
    tag.attributes().filter_map(move |(name, value)| { let (name, value) = (core::str::from_utf8(name).ok()?, core::str::from_utf8(value).ok()?); (names(name) || defines && name == "style:name").then(|| (value.as_ptr() as usize - xml.as_ptr() as usize, value)) })
}
fn signed(xml: &str, names: &BTreeSet<&str>, out: &mut String) {
    let (mut from, mut reader) = (0, Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        for (at, name) in stand(xml, &tag) { if names.contains(name) { out.push_str(&xml[from..at]); out.push(SIGN); from = at; } }
    }
    out.push_str(&xml[from..]);
}
/// The way back.
pub fn unsigned(xml: &str) -> String { xml.replace(SIGN, "") }

/// What a file is to have of heads and feet, found out when its text is written.
pub struct Plan { kinds: Vec<Kind>, places: [Place; 6], /** The kinds of pages that have the same as most. */ along: Vec<usize>, texts: [Option<String>; 6], /** Heads and feet that the document has not, and the file needs: what is said of them all is said there again, or nothing. */ pub made: [bool; 6] }

impl Plan {
    /// `named`: styles.xml; `texts`: what stands in each.
    pub fn new(content: &str, named: &str, mut texts: [Option<String>; 6]) -> Option<Plan> {
        if !clear(content, named) { return None; }
        let kinds = kinds(named);
        let begins = begins(content, named);
        let turns = turns(&kinds, begins.as_deref())?;
        let (places, along) = (places(&kinds, &turns), along(&kinds, &turns, content, named));
        let mut made = [false; 6];
        // LibreOffice shows none of the first page, or of even ones, where all have none.
        for nth in 0..2 { if texts[nth].is_none() && [2 + nth, 4 + nth].iter().any(|&other| !places[other].alone && texts[other].is_some()) { (texts[nth], made[nth]) = (Some(NONE.into()), true); } }
        for nth in 2..6 {
            let (own, place) = (texts[nth % 2].is_some(), places[nth]);
            match &texts[nth] {
                // One with nothing in it is none there.
                Some(text) if text.is_empty() => texts[nth] = (!(place.alone && own)).then(|| NONE.into()),
                Some(_) => {}
                // A first page with a head of its own has no foot in LibreOffice, unless that is its own too.
                None => if own && (place.alone || nth == 3 && texts[2].is_some() && !(kinds[place.kind].seen(2).is_some() && kinds[place.kind].seen(3).is_none())) { let copy = texts[nth % 2].as_deref().map(|text| again(text, &texts, nth)); (texts[nth], made[nth]) = (copy, true); },
            }
        }
        for text in texts[..2].iter_mut().flatten() { if text.is_empty() { *text = NONE.into(); } }
        Some(Plan { kinds, places, along, texts, made })
    }

    /// styles.xml with them.
    pub fn told(&self, named: &str) -> String {
        // The first tag that says a version is the root.
        let later = first(named).and_then(|root| said(&root, "version").map(|version| version >= "1.3")).unwrap_or(false);
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for (nth, kind) in self.kinds.iter().enumerate() {
            let mut new = String::new();
            for own in ORDER {
                let at = |own: usize| if self.along.contains(&nth) { (!(2..4).contains(&own)).then_some(own) } else { self.places.iter().position(|place| (place.kind, place.nth) == (nth, own)) };
                let Some(at_own) = at(own) else { continue };
                // One of the first page, or of even ones, may be there that is not seen, as all pages have none.
                let shows = kind.seen(own).is_some() || at(own % 2).is_some_and(|all| self.texts[all].is_some());
                match (&self.texts[at_own], &kind.ends[own]) {
                    (Some(text), Some(found)) if found.seen => if named[found.inside.clone()] != **text { edits.push((found.inside.clone(), text.clone())); },
                    (Some(text), found) => {
                        let (space, said) = if (2..4).contains(&own) && !later { ("loext", format!(" xmlns:loext=\"{LOEXT}\"")) } else { ("style", String::new()) };
                        let element = format!("<{space}:{0}{said}>{text}</{space}:{0}>", NAMES[own]);
                        if let Some(found) = found { edits.push((found.whole.clone(), element)); continue; }
                        if kind.empty { new.push_str(&element); continue; }
                        // After those that stand before it.
                        let rank = |own: usize| ORDER.iter().position(|other| *other == own);
                        let before = (0..6).filter(|&other| rank(other) < rank(own)).filter_map(|other| kind.ends[other].as_ref()).map(|found| found.whole.end).max().unwrap_or(kind.tag.end);
                        edits.push((before..before, element));
                    }
                    (None, Some(found)) if found.seen && shows => edits.push((found.whole.clone(), String::new())),
                    _ => {}
                }
            }
            if !new.is_empty() { let tag = named[kind.tag.clone()].trim_end_matches('>').trim_end_matches('/'); edits.push((kind.tag.clone(), format!("{tag}>{new}</style:master-page>"))); }
        }
        edited(named, edits)
    }
}

/// A text with some of its parts replaced.
pub fn edited(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    // Of two at one place the first said stands first.
    edits.sort_by_key(|(range, _)| (range.start, range.end));
    let (mut out, mut from) = (String::with_capacity(text.len() + edits.iter().map(|(_, new)| new.len()).sum::<usize>()), 0);
    for (range, new) in edits { out.push_str(&text[from..range.start]); out.push_str(&new); from = range.end; }
    out.push_str(&text[from..]);
    out
}

// A part of a file without some attributes; none: it has none of those.
fn less(xml: &str, goes: &dyn Fn(&str, &str) -> bool) -> Option<String> {
    let (mut edits, mut reader) = (Vec::new(), Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        let mut own = attributes(&tag);
        let count = own.len();
        own.retain(|(name, value)| !goes(name, value));
        if own.len() < count { edits.push((reader.start..reader.at(), format!("<{}{}{}>", core::str::from_utf8(tag.name).unwrap_or(""), written(&own), if tag.empty { "/" } else { "" }))); }
    }
    (!edits.is_empty()).then(|| edited(xml, edits))
}
/// Something of a file without the names of styles that are not known where it stands now.
pub fn homed(xml: &str, foreign: &dyn Fn(&str) -> bool) -> Option<String> { less(xml, &|name, value| names(name) && foreign(value)) }
// The same head once more, as the one with this number: a file has every name once, and every comment. `texts`: what stands in all.
fn again(xml: &str, texts: &[Option<String>; 6], nth: usize) -> String {
    let (mut edits, mut reader) = (Vec::new(), Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if !matches!(local(tag.name), b"annotation" | b"annotation-end") { continue; }
        let from = reader.start;
        if !tag.empty { past(&mut reader, tag.name); }
        edits.push((from..reader.at(), String::new()));
    }
    let xml = edited(xml, edits);
    let end = (nth..).map(|nth| format!("-{nth}")).find(|end| !texts.iter().flatten().any(|text| text.contains(&format!("{end}\"")))).unwrap_or_default();
    // What leads to something in it leads to that of its own.
    let (mut ids, mut edits, mut reader) = (BTreeSet::new(), Vec::new(), Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() { if let Event::Start(tag) = event { ids.extend(attributes(&tag).into_iter().filter(|(name, _)| matches!(&**name, "xml:id" | "text:id")).map(|(_, id)| id)); } }
    let mut reader = Reader::new(xml.as_bytes());
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        let mut own = attributes(&tag);
        let was = own.len();
        own.retain(|(name, value)| *name != "text:continue-list" || ids.contains(value));
        let mut other = own.len() < was;
        for (_, value) in own.iter_mut().filter(|(name, value)| matches!(&**name, "xml:id" | "text:id" | "text:change-id" | "text:continue-list") && ids.contains(value)) { value.push_str(&end); other = true; }
        if other { edits.push((reader.start..reader.at(), format!("<{}{}{}>", core::str::from_utf8(tag.name).unwrap_or(""), written(&own), if tag.empty { "/" } else { "" }))); }
    }
    edited(&xml, edits)
}

/// What a document keeps as its file had it is without such names too; `others`: the styles that only the content knows.
pub fn homely(document: &mut Document, others: &BTreeSet<&str>) {
    let mut met: BTreeMap<(Id, bool), Id> = BTreeMap::new();
    for at in 0..document.paragraphs.len() {
        let head = crate::ends::of(&document.paragraphs[at]).is_some();
        let foreign = |name: &str| if head { others.contains(name) } else { name.starts_with(SIGN) };
        for run in 0..document.paragraphs[at].rich.runs.len() {
            let id = document.paragraphs[at].rich.runs[run].look.object;
            let Some(Thing::Kept(kept)) = document.get(id).filter(|_| id != 0) else { continue };
            let new = match met.get(&(id, head)) { Some(new) => *new, None => {
                let new = if head || kept.file.contains(SIGN) { homed(&kept.file, &foreign).map(|file| crate::doc::Kept { file, ..kept.clone() }) } else { None };
                let new = new.map_or(id, |kept| document.thing(Thing::Kept(kept)));
                met.insert((id, head), new);
                new
            } };
            if new != id { document.paragraphs[at].rich.runs[run].look.object = new; document.paragraphs[at].origin = None; }
        }
    }
}

/// How many times pages are numbered otherwise than on from the page before, or by other digits.
pub fn numbered(content: &str, named: &str) -> usize {
    let starts = [content, named].iter().flat_map(|text| text.match_indices("style:page-number=\"").map(|(at, what)| &text[at + what.len()..])).filter(|rest| rest.starts_with(|c: char| ('1'..='9').contains(&c)) && !rest.starts_with("1\"")).count();
    let kinds = kinds(named);
    let begins = begins(content, named);
    let main = turns(&kinds, begins.as_deref()).map(|turns| kinds[turns.main].layout.clone());
    let (mut layout, mut other, mut reader) = (String::new(), 0, Reader::new(named.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        match local(tag.name) { b"page-layout" => layout = owned(&tag, "name"), b"page-layout-properties" if Some(&layout) == main.as_ref() => other += usize::from(said(&tag, "num-format").is_some_and(|digits| digits != "1")), b"master-styles" => break, _ => {} }
    }
    starts + other
}
