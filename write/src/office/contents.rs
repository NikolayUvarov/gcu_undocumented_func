//! Lists of contents in office files (258-APP-0367). A file has the lines themselves, with a page's number in each, so they are the
//! file's own while the headings are as they were, and else all of a list are said anew: each from a heading, the place in the
//! text it leads to, and the page that is on.
use super::xml::{escaped, first};
use crate::comments::COMMENT;
use crate::contents::{allowed, heads, levels, sums, Contents, Paged};
use crate::doc::*;
use crate::ends::Folio;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::{owned, said};

/// A line of a list. `number`: what is written before the heading's words, with a tab after it, and whether that is a part of these; `page`: 0 if that is not known;
/// `place`: the name of the heading's place in the file, or nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line { pub level: u8, pub number: String, pub typed: bool, pub words: String, pub page: Option<Folio>, pub place: String }

/// What is known of the lists of a document that is written: the lines, if there is a list that needs them, and for each level
/// whether the headings down to it are those the file was read with.
#[derive(Clone, Debug, Default)]
pub struct Lists { pub lines: Vec<Line>, pub same: [bool; 6] }
impl Lists {
    /// Whether a list of the file, which has the headings down to `old`, still has the lines of one down to `now`.
    pub fn stays(&self, old: u8, now: u8) -> bool { old == now && self.same[usize::from(now.clamp(1, 6)) - 1] }
}

/// The lists stand in the text itself, in no list or quote; those whose lines are to be said anew are not as they were in the
/// file, and their headings get places that they lead to. `old`: down to which level a list of the file has the headings.
pub fn listed(document: &Document, other: &mut Document, to: Format, left: &mut Left, old: &dyn Fn(&str) -> Option<u8>, paged: Paged) -> Lists {
    let mut lists = Lists::default();
    let there: Vec<usize> = (0..other.paragraphs.len()).filter(|&at| levels(&other.paragraphs[at]).is_some()).collect();
    if there.is_empty() { return lists; }
    let source = &document.source;
    if source.format == to && crate::sheets::stay(document) { let now = sums(&heads(other)); lists.same = core::array::from_fn(|nth| now[nth] == source.heads[nth]); }
    let mut deepest = 0;
    for at in there {
        let raw = other.originals.get(&other.paragraphs[at].face).and_then(|raw| old(raw));
        let paragraph = &mut other.paragraphs[at];
        let levels = levels(paragraph).unwrap_or(1);
        if !paragraph.within.is_empty() { (paragraph.within, paragraph.origin) = (Vec::new(), None); leave(left, "quotes and lists around lists of contents"); }
        if raw.is_none_or(|old| !lists.stays(old, levels)) { paragraph.origin = None; deepest = deepest.max(levels); }
    }
    if deepest == 0 { return lists; }
    let all = Contents::new(other);
    let pages = all.follow(&Contents::new(document), &paged(document));
    let mut names = Names::of(document, other, to);
    for (nth, head) in all.heads.into_iter().enumerate().filter(|(_, head)| head.level <= deepest) {
        // A number that is counted stands there as one that somebody typed.
        let typed = typed(&other.paragraphs[head.paragraph].rich.text, &head.words).filter(|_| head.number.is_empty());
        let (typed, (number, words)) = (typed.is_some(), typed.map_or((String::from(head.number.trim()), head.words.clone()), |(number, words)| (number.into(), words.into())));
        let place = names.place(other, head.paragraph);
        lists.lines.push(Line { level: head.level, number, typed, words, page: pages.get(nth).copied().flatten(), place });
    }
    lists
}

// The number that somebody wrote before a heading, and its words.
fn typed<'a>(text: &str, words: &'a str) -> Option<(&'a str, &'a str)> {
    let number = text.split_once('\t')?.0.trim_matches(|c: char| c == OBJECT || c.is_whitespace());
    if number.is_empty() || number.chars().count() > 12 || !number.contains(|c: char| c.is_ascii_digit() || c == '.') { return None; }
    let rest = words.strip_prefix(number)?.strip_prefix(' ')?;
    Some((&words[..number.len()], rest))
}

/// A list without a title has no paragraph that could say how it stands; there may be marks of comments.
pub fn untitled(document: &Document, paragraph: &mut Paragraph) {
    if !matches!(paragraph.kind, Kind::Contents(_)) || paragraph.rich.runs.iter().any(|run| !matches!(document.get(run.look.object), Some(Thing::Kept(kept)) if kept.what == COMMENT)) { return; }
    (paragraph.own, paragraph.align, paragraph.stops, paragraph.walls, paragraph.end) = (Default::default(), Align::Own, None, 0, 0);
}

/// The places a document has names for, and what the next new one gets.
/// `taken`: how often the file has each.
pub struct Names { to: Format, taken: BTreeMap<String, u32>, used: BTreeSet<String>, next: u32, most: u32 }
/// The first number of a new place, which has nine digits as those of Word do.
const FIRST: u32 = 100_000_001;

impl Names {
    pub fn of(document: &Document, other: &Document, to: Format) -> Names {
        let mut names = Names { to, taken: BTreeMap::new(), used: BTreeSet::new(), next: FIRST, most: 0 };
        let text = if document.source.format == to { document.source.text.as_str() } else { "" };
        for at in text.match_indices(if to == Format::Docx { "<w:bookmarkStart " } else { "<text:bookmark" }).map(|(at, _)| at) { names.met(&text[at..], 1); }
        for thing in &other.things { if let Thing::Kept(kept) = thing { if kept.what == "place" { names.met(&kept.file, 0); } } }
        names
    }
    fn met(&mut self, file: &str, times: u32) {
        let Some(tag) = first(file).filter(|tag| matches!(tag.name, b"w:bookmarkStart" | b"text:bookmark" | b"text:bookmark-start")) else { return };
        self.most = self.most.max(said(&tag, "id").and_then(|id| id.parse().ok()).unwrap_or(0));
        let name = owned(&tag, "name");
        if !name.is_empty() { *self.taken.entry(name).or_insert(0) += times; }
    }

    /// Whether no two places have this name.
    pub fn once(&self, name: &str) -> bool { self.taken.get(name).is_none_or(|times| *times < 2) }
    /// A name for a new place: this one, if a file can have it and has it not.
    pub fn fresh(&mut self, wish: Option<&str>) -> String {
        let can = |name: &&str| self.to != Format::Docx || name.starts_with(|c: char| c.is_alphabetic() || c == '_') && name.chars().count() <= 40 && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        let name = match wish.filter(|name| !name.is_empty() && !self.taken.contains_key(*name)).filter(can) { Some(name) => name.into(), None => self.next("_Ref") };
        self.taken.insert(name.clone(), 1);
        name
    }
    fn next(&mut self, sort: &str) -> String { loop { let name = format!("{sort}{}", self.next); self.next += 1; if !self.taken.contains_key(&name) { return name; } } }
    /// What begins and ends a new place.
    pub fn around(&mut self, name: &str) -> [String; 2] {
        self.most = self.most.saturating_add(1);
        let (id, name) = (self.most, escaped(name));
        if self.to == Format::Docx { [format!("<w:bookmarkStart w:id=\"{id}\" w:name=\"{name}\"/>"), format!("<w:bookmarkEnd w:id=\"{id}\"/>")] } else { ["start", "end"].map(|end| format!("<text:bookmark-{end} text:name=\"{name}\"/>")) }
    }

    // The name of the place a heading has, or gets; one in a cell gets none, since its whole table would be written anew.
    fn place(&mut self, document: &mut Document, at: usize) -> String {
        let paragraph = &document.paragraphs[at];
        let mut own: Vec<String> = paragraph.rich.runs.iter().filter_map(|run| match document.get(run.look.object) { Some(Thing::Kept(kept)) if kept.what == "place" && !kept.file.starts_with("</") => first(&kept.file).map(|tag| owned(&tag, "name")), _ => None }).filter(|name| !name.is_empty() && name != "_GoBack" && !self.used.contains(name)).collect();
        // The places that lists of other programs made come first; one of a name that others have as well leads elsewhere.
        let other = |name: &String| self.used.contains(name) || self.taken.get(name).is_some_and(|times| *times > 1);
        own.sort_by_key(|name| (other(name), !(name.starts_with("_Toc") || name.starts_with("__RefHeading"))));
        if let Some(name) = own.into_iter().next().filter(|name| !other(name)) { self.used.insert(name.clone()); return name; }
        if !allowed(&paragraph.within) { return String::new(); }
        let name = self.next("_Toc");
        self.most = self.most.saturating_add(1);
        marked(document, at, &name, self.most, self.to);
        name
    }
}

/// A paragraph gets a place of this name before its words; `id`: the number of it, for a file that has numbers for them.
pub fn marked(document: &mut Document, at: usize, name: &str, id: u32, to: Format) {
    let name = escaped(name);
    let files = if to == Format::Docx { alloc::vec![format!("<w:bookmarkStart w:id=\"{id}\" w:name=\"{name}\"/>"), format!("<w:bookmarkEnd w:id=\"{id}\"/>")] } else { alloc::vec![format!("<text:bookmark text:name=\"{name}\"/>")] };
    let mut rich = Rich::default();
    for file in files {
        let object = document.thing(Thing::Kept(Kept { what: "place".into(), words: String::new(), file, stands: Stands::Mark, drawn: None }));
        rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..Look::default() });
    }
    let paragraph = &mut document.paragraphs[at];
    rich.append(&paragraph.rich);
    (paragraph.rich, paragraph.origin) = (rich, None);
}
