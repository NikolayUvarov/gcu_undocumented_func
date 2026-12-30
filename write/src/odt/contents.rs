//! Lists of contents in an OpenDocument text (258-APP-0367): an element that says how its lines are made of the headings, and has
//! its title and those lines as they were made last (OpenDocument 1.3, part 3, 8.3 and 8.12). Only a list that is made from the
//! headings of the whole text by their levels is one here; any other stays as it is.
use super::styles::{Family, Styles};
use crate::office::xml::{attributes, children, escaped, find, first, inside, past, put, text as written, value};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::Form;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

/// How many levels headings have here.
pub const LEVELS: u8 = 6;
/// The end of any.
pub const CLOSE: &str = "</text:index-body></text:table-of-content>";
const HEAD: &str = "text:index-title-template";

/// A list the file has, in parts one after another.
pub struct List<'a> {
    /// What it is made of, up to where its text begins.
    head: &'a str,
    /// The title's paragraph, with what is before and after it.
    title: Option<[&'a str; 3]>,
    pub lines: &'a str,
    pub close: &'a str,
    /// Down to which level it has the headings.
    pub levels: u8,
}

/// The words of a paragraph on one line.
pub fn words(raw: &str) -> String {
    let (mut out, mut reader) = (String::new(), Reader::new(raw.as_bytes()));
    while let Some(event) = reader.next() {
        match event { Event::Text(text) => mind::xml::unescape(&String::from_utf8_lossy(text), &mut out), Event::Start(tag) if matches!(local(tag.name), b"tab" | b"s" | b"line-break") => out.push(' '), _ => {} }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Whether a title has nothing in it, so that a paragraph without words still is it.
pub fn blank(title: &str) -> bool {
    let mut reader = Reader::new(title.as_bytes());
    while let Some(event) = reader.next() {
        match event { Event::Start(tag) if !matches!(tag.name, b"text:p" | b"text:span" | b"text:soft-page-break") => return false, Event::Text(text) if !text.iter().all(|b| b.is_ascii_whitespace()) => return false, _ => {} }
    }
    true
}
/// The name of a paragraph's style.
pub fn style(raw: &str) -> String { first(raw).map_or(String::new(), |tag| owned(&tag, "style-name")) }

/// A list as the document has one, if what the file has there is no more than that. `marks`: the text has entries of its own for
/// such lists.
pub fn known(raw: &str, marks: bool) -> Option<List<'_>> {
    let at = |part: &str| part.as_ptr() as usize - raw.as_ptr() as usize;
    let all = children(inside(raw));
    let [("text:table-of-content-source", source), ("text:index-body", body)] = all[..] else { return None };
    let says = first(source)?;
    let on = |name: &str| said(&says, name).is_some_and(|value| value == "true");
    if said(&says, "use-outline-level") == Some("false") || on("use-index-source-styles") || said(&says, "index-scope") == Some("chapter") || marks && said(&says, "use-index-marks") != Some("false") { return None; }
    let levels = said(&says, "outline-level").map_or(Some(LEVELS), |level| level.parse::<u8>().ok().filter(|level| *level > 0))?.min(LEVELS);
    let from = if first(body)?.empty { return None } else { at(inside(body)) };
    let (mut title, mut start) = (None, from);
    for (nth, (name, whole)) in children(inside(body)).into_iter().enumerate() {
        match name {
            "text:index-title" if nth == 0 => {
                let [("text:p", paragraph)] = children(inside(whole))[..] else { return None };
                start = at(whole) + whole.len();
                title = Some([&raw[from..at(paragraph)], paragraph, &raw[at(paragraph) + paragraph.len()..start]]);
            }
            "text:p" | "text:soft-page-break" => {}
            _ => return None,
        }
    }
    let to = raw.rfind("</text:index-body>")?;
    let lines = raw.get(start..to)?;
    if ["<text:change", "<text:note", "<office:annotation", "<draw:", "<text:ruby"].iter().any(|one| lines.contains(one)) { return None; }
    Some(List { head: &raw[..from], title, lines, close: &raw[to..], levels })
}

impl<'a> List<'a> {
    pub fn title(&self) -> Option<&'a str> { self.title.map(|[_, title, _]| title) }
    /// Its first line.
    pub fn first(&self) -> &'a str { children(self.lines).into_iter().find(|(name, _)| *name == "text:p").map_or("", |(_, whole)| whole) }
    pub fn name(&self) -> String { first(self.head).map_or(String::new(), |tag| owned(&tag, "name")) }
}

/// What a list begins with, before its title's paragraph if it has one, and what comes behind that. `name`: its own; `words`:
/// those of its title, or nothing for one that has none.
pub fn begun(list: Option<&List>, name: &str, levels: u8, title: Option<&str>) -> (String, String) {
    let mut out = match list {
        Some(list) => {
            let mut head = String::from(list.head);
            let tag = |head: &mut String, element: &str, name: &str, value: &str| {
                let Some(found) = find(head, element) else { return };
                let Some(mut all) = first(&head[found.tag.clone()]).map(|tag| attributes(&tag)) else { return };
                put(&mut all, name, value);
                head.replace_range(found.tag, &format!("<{element}{}{}>", written(&all), if found.empty { "/" } else { "" }));
            };
            if list.name() != name { tag(&mut head, "text:table-of-content", "text:name", &escaped(name)); }
            if list.levels != levels { tag(&mut head, "text:table-of-content-source", "text:outline-level", &format!("{levels}")); }
            // What it will be when the lines are made again.
            if list.title().map(self::words).unwrap_or_default() != title.unwrap_or_default() {
                if let Some(found) = find(&head, HEAD) {
                    let own = first(&head[found.tag.clone()]).map(|tag| written(&attributes(&tag))).unwrap_or_default();
                    head.replace_range(found.whole, &format!("<{HEAD}{own}>{}</{HEAD}>", escaped(title.unwrap_or_default())));
                }
            }
            head
        }
        None => {
            let mut head = format!("<text:table-of-content text:protected=\"true\" text:name=\"{}\"><text:table-of-content-source text:outline-level=\"{levels}\"><{HEAD} text:style-name=\"Contents_20_Heading\">{}</{HEAD}>", escaped(name), escaped(title.unwrap_or_default()));
            for level in 1..=LEVELS { head.push_str(&format!("<text:table-of-content-entry-template text:outline-level=\"{level}\" text:style-name=\"Contents_20_{level}\"><text:index-entry-link-start text:style-name=\"Index_20_Link\"/><text:index-entry-chapter/><text:index-entry-text/><text:index-entry-tab-stop style:type=\"right\" style:leader-char=\".\"/><text:index-entry-page-number/><text:index-entry-link-end/></text:table-of-content-entry-template>")); }
            head + "</text:table-of-content-source><text:index-body>"
        }
    };
    if title.is_none() { return (out, String::new()); }
    let after = match list.and_then(|list| list.title) {
        Some([before, _, after]) => { out.push_str(before); after.into() }
        None => { out.push_str(&format!("<text:index-title text:name=\"{}_Head\">", escaped(name))); "</text:index-title>".into() }
    };
    (out, after)
}

/// What a line is made of, piece by piece: words have the name of a style of their own, or none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece { Link(String), Unlink, Number(String), Words(String), /** At which place, if it is none at the right end, and what leads there. */ Tab(Option<String>, char), Page(String), Said(String, String) }
/// The lines of a level: their style, and the pieces.
#[derive(Clone, Debug)]
pub struct Made { pub style: String, pub pieces: Vec<Piece> }
impl Made { fn usual(level: u8) -> Made { Made { style: format!("Contents_20_{level}"), pieces: [Piece::Link("Index_20_Link".into()), Piece::Number(String::new()), Piece::Words(String::new()), Piece::Tab(None, '.'), Piece::Page(String::new()), Piece::Unlink].into() } } }

/// How a list says that its lines are made, by their levels; `list`: none for a new one.
pub fn made(list: Option<&List>) -> BTreeMap<u8, Made> {
    let mut all: BTreeMap<u8, Made> = (1..=LEVELS).map(|level| (level, Made::usual(level))).collect();
    let Some(list) = list else { return all };
    let source = find(list.head, "text:table-of-content-source").map_or("", |found| &list.head[found.inside]);
    for (_, whole) in children(source).into_iter().filter(|(name, _)| *name == "text:table-of-content-entry-template") {
        let Some(tag) = first(whole) else { continue };
        let Some(level) = said(&tag, "outline-level").and_then(|level| level.parse().ok()) else { continue };
        let pieces = children(inside(whole)).into_iter().filter_map(|(name, whole)| {
            let tag = first(whole)?;
            let style = owned(&tag, "style-name");
            Some(match name {
                "text:index-entry-link-start" => Piece::Link(style),
                "text:index-entry-link-end" => Piece::Unlink,
                "text:index-entry-chapter" => Piece::Number(style),
                "text:index-entry-text" => Piece::Words(style),
                "text:index-entry-page-number" => Piece::Page(style),
                "text:index-entry-tab-stop" => Piece::Tab((said(&tag, "type") != Some("right")).then(|| owned(&tag, "position")), said(&tag, "leader-char").and_then(|lead| lead.chars().next()).unwrap_or(' ')),
                "text:index-entry-span" => Piece::Said(style, { let mut out = String::new(); mind::xml::unescape(inside(whole), &mut out); out }),
                _ => return None,
            })
        }).collect();
        all.insert(level, Made { style: owned(&tag, "style-name"), pieces });
    }
    all
}
/// The styles that the lines of a list have in the file, by their levels.
pub fn rows(list: &List, made: &BTreeMap<u8, Made>, styles: &Styles) -> BTreeMap<u8, String> {
    let mut rows = BTreeMap::new();
    for (_, line) in children(list.lines).into_iter().filter(|(name, _)| *name == "text:p") {
        let name = style(line);
        let parts = styles.parts(Family::Paragraph, &name);
        let of = value(&parts.own, "style:parent-style-name").unwrap_or("");
        if let Some((&level, _)) = made.iter().find(|(_, made)| !made.style.is_empty() && (made.style == name || made.style == of)) { rows.entry(level).or_insert(name); }
    }
    rows
}

/// How the numbers of a level are written.
#[derive(Clone, Debug, Default)]
pub struct Sign { form: Option<Form>, before: String, after: String, shown: usize, start: u32 }
/// Those of the lists' styles, by their names; without one those of the headings.
pub type Signs = BTreeMap<String, Vec<Sign>>;

/// Adds the ones a part of the file has.
pub fn signs(xml: &str, all: &mut Signs) {
    let (mut reader, mut name) = (Reader::new(xml.as_bytes()), None);
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        match local(tag.name) {
            b"list-style" | b"outline-style" => { let of = if local(tag.name) == b"list-style" { owned(&tag, "name") } else { String::new() }; all.insert(of.clone(), Vec::new()); name = Some(of); }
            b"outline-level-style" | b"list-level-style-number" | b"list-level-style-bullet" | b"list-level-style-image" => {
                let Some(levels) = name.as_ref().and_then(|name| all.get_mut(name)) else { continue };
                let number = |name: &str| said(&tag, name).and_then(|value| value.parse::<u32>().ok());
                let nth = number("level").unwrap_or(1).clamp(1, 32) as usize;
                if levels.len() < nth { levels.resize(nth, Sign::default()); }
                let form = match said(&tag, "num-format") { None | Some("") => None, Some("i") => Some(Form::LowerRoman), Some("I") => Some(Form::Roman), Some("a") => Some(Form::LowerLetter), Some("A") => Some(Form::Letter), _ => Some(Form::Decimal) };
                levels[nth - 1] = Sign { form, before: owned(&tag, "num-prefix"), after: owned(&tag, "num-suffix"), shown: number("display-levels").unwrap_or(1).max(1) as usize, start: number("start-value").unwrap_or(1) };
            }
            b"body" | b"master-styles" => return,
            _ => {}
        }
    }
}

/// The numbers of a text or a list so far, level by level.
#[derive(Clone, Default)]
struct Count { now: Vec<Option<u32>> }
impl Count {
    fn next(&mut self, level: usize, start: Option<u32>, signs: &[Sign]) {
        if self.now.len() <= level { self.now.resize(level + 1, None); }
        self.now.truncate(level + 1);
        let first = signs.get(level).map_or(1, |sign| sign.start);
        self.now[level] = Some(start.unwrap_or_else(|| self.now[level].map_or(first, |now| now.saturating_add(1))));
    }
    // How it is written on that level.
    fn said(&self, level: usize, signs: &[Sign]) -> Option<String> {
        let own = signs.get(level)?;
        own.form?;
        let numbers: Vec<String> = (level + 1 - own.shown.min(level + 1)..=level).filter_map(|nth| Some(signs.get(nth)?.form?.write(self.now.get(nth).copied().flatten().unwrap_or(signs[nth].start)))).collect();
        Some([own.before.as_str(), &numbers.join("."), &own.after].concat())
    }
}

/// The numbers that headings with these places have in a text, by the places.
pub fn numbers(text: &str, signs: &Signs, styles: &Styles, wanted: &BTreeSet<&str>) -> BTreeMap<String, String> {
    const NONE: &[Sign] = &[];
    let of = |name: &str| signs.get(name).map_or(NONE, Vec::as_slice);
    let number = |tag: &Tag, name: &str| said(tag, name).and_then(|value| value.parse::<u32>().ok());
    let mut out: BTreeMap<String, Option<String>> = BTreeMap::new();
    let (mut headings, mut counts): (Count, BTreeMap<String, Count>) = Default::default();
    // The styles of the lists around, and the number of the item that has none of its paragraphs yet.
    let (mut lists, mut fresh, mut now): (Vec<String>, Option<String>, Option<String>) = Default::default();
    let mut reader = Reader::new(text.as_bytes());
    while let Some(event) = reader.next() {
        let tag = match event { Event::Start(tag) => tag, Event::End(name) => { match local(name) { b"list" => { lists.pop(); } b"h" | b"p" => now = None, _ => {} } continue; } _ => continue };
        match local(tag.name) {
            b"tracked-changes" | b"note" | b"annotation" | b"table-of-content" | b"automatic-styles" if !tag.empty => past(&mut reader, tag.name),
            b"frame" if tag.name.starts_with(b"draw:") && !tag.empty => past(&mut reader, tag.name),
            b"list" if !tag.empty => {
                let name = Some(owned(&tag, "style-name")).filter(|name| !name.is_empty()).or_else(|| lists.last().cloned()).unwrap_or_default();
                let name = if name == "Outline" { String::new() } else { name };
                // One that does not go on begins anew.
                if lists.is_empty() && !name.is_empty() && said(&tag, "continue-numbering") != Some("true") && said(&tag, "continue-list").is_none() { counts.remove(&name); }
                lists.push(name);
            }
            b"list-item" => if let Some(name) = lists.last() {
                let count = if name.is_empty() { &mut headings } else { counts.entry(name.clone()).or_default() };
                // In a list for the numbers of headings those say it themselves.
                fresh = if name.is_empty() { None } else { count.next(lists.len() - 1, number(&tag, "start-value"), of(name)); count.said(lists.len() - 1, of(name)) };
            },
            b"list-header" => fresh = None,
            b"p" => now = fresh.take(),
            b"h" => {
                let own = styles.numbered(&owned(&tag, "style-name"));
                now = match lists.last().filter(|name| !name.is_empty()) {
                    Some(_) => fresh.take(),
                    None if said(&tag, "is-list-header") == Some("true") || own.as_deref() == Some("") => None,
                    None => {
                        let level = number(&tag, "outline-level").unwrap_or(1).clamp(1, 32) as usize - 1;
                        headings.next(level, number(&tag, "start-value").or_else(|| (said(&tag, "restart-numbering") == Some("true")).then(|| of("").get(level).map_or(1, |sign| sign.start))), of(""));
                        headings.said(level, of(""))
                    }
                };
            }
            // Where there are two of a name, the first is led to.
            b"bookmark" | b"bookmark-start" => { let name = owned(&tag, "name"); if wanted.contains(name.as_str()) { out.entry(name).or_insert_with(|| now.clone()); } }
            _ => {}
        }
    }
    out.into_iter().filter_map(|(name, number)| Some((name, number.filter(|number| !number.trim().is_empty())?))).collect()
}
