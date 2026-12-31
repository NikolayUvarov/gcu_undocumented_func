//! The paper of an `.odt` file (258-APP-0354, 0364): the layouts of its pages, with the room that heads and feet have on them,
//! read and changed.
use super::ends::{along, asked, edited, kinds, turns, Kind, Turns};
use super::styles::inches;
use crate::office::xml::{attributes, first, past, put, text, Attributes};
use crate::paper::{millimetres, Paper};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

/// A line of letters of 12 points, in tenths of a millimetre, as LibreOffice sets it.
const LINE: f32 = 49.0;
/// What a head or a foot leaves free at the least between it and the text, in tenths of a millimetre, where it grows into that.
const LEAST: u16 = 10;

/// The room of the heads or of the feet of a layout: where that is said, and the tag that says it.
#[derive(Clone, Default)]
struct Room { whole: Range<usize>, tag: Range<usize>, /** All of it at the least, with what is between it and the text. */ least: u32, between: u32, /** It is so high whatever stands there; it takes from the room between first. */ fixed: bool, grows: bool }
/// How a kind of page is laid out: where all of that is said, and its paper.
struct Layout { whole: Range<usize>, tag: Range<usize>, rooms: [Option<Room>; 2] }

fn tenths(inches: f32) -> u32 { (inches.clamp(0.0, 100.0) * 254.0 + 0.5) as u32 }

/// The layouts by their names.
fn layouts(named: &str) -> BTreeMap<String, Layout> {
    let (mut all, mut reader): (BTreeMap<String, Layout>, Reader) = (BTreeMap::new(), Reader::new(named.as_bytes()));
    let (mut name, mut end) = (String::new(), None);
    while let Some(event) = reader.next() {
        let at = reader.start..reader.at();
        match event {
            Event::Start(tag) => match (local(tag.name), end) {
                (b"page-layout", _) => { name = owned(&tag, "name"); all.insert(name.clone(), Layout { whole: at, tag: 0..0, rooms: [None, None] }); }
                (b"page-layout-properties", None) => if let Some(layout) = all.get_mut(&name) { layout.tag = at; },
                (b"header-style" | b"footer-style", _) => {
                    let foot = usize::from(local(tag.name) == b"footer-style");
                    if let Some(layout) = all.get_mut(&name) { layout.rooms[foot] = Some(Room { whole: at, ..Room::default() }); }
                    end = (!tag.empty).then_some(foot);
                }
                (b"header-footer-properties", Some(foot)) => if let Some(room) = all.get_mut(&name).and_then(|layout| layout.rooms[foot].as_mut()) {
                    let of = |name: &str| said(&tag, name).map(|length| tenths(inches(length)));
                    (room.tag, room.between, room.grows) = (at, of(if foot == 0 { "margin-bottom" } else { "margin-top" }).unwrap_or(0), said(&tag, "dynamic-spacing") == Some("true"));
                    (room.least, room.fixed) = match of("height") { Some(high) => (high, true), None => (of("min-height").unwrap_or(0), false) };
                },
                (b"master-styles", _) => break,
                _ => {}
            },
            Event::End(what) => match (local(what), end) {
                (b"header-style" | b"footer-style", Some(foot)) => { if let Some(room) = all.get_mut(&name).and_then(|layout| layout.rooms[foot].as_mut()) { room.whole.end = at.end; } end = None; }
                (b"page-layout", _) => if let Some(layout) = all.get_mut(&name) { layout.whole.end = at.end; },
                _ => {}
            },
            _ => {}
        }
    }
    all.retain(|_, layout| !layout.tag.is_empty());
    all
}

/// How large letters are and how high lines, by the styles of a file.
#[derive(Default)]
struct Sizes { styles: BTreeMap<(bool, String), Size>, usual: f32 }
#[derive(Clone, Default)]
struct Size { parent: String, letters: String, line: String, above: String, below: String }

impl Sizes {
    fn of(named: &str) -> Sizes {
        let (mut all, mut reader) = (Sizes { usual: 12.0, ..Sizes::default() }, Reader::new(named.as_bytes()));
        let mut now: Option<(Option<(bool, String)>, Size)> = None;
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { if let Event::End(b"style:style" | b"style:default-style") = event { all.take(now.take()); } continue };
            match local(tag.name) {
                b"style" | b"default-style" => {
                    let words = match said(&tag, "family") { Some("paragraph") => false, Some("text") => true, _ => continue };
                    now = Some(((local(tag.name) == b"style").then(|| (words, owned(&tag, "name"))), Size { parent: owned(&tag, "parent-style-name"), ..Size::default() }));
                    if tag.empty { all.take(now.take()); }
                }
                b"text-properties" => if let Some((_, size)) = &mut now { size.letters = value(&tag, "fo:font-size"); },
                b"paragraph-properties" => if let Some((_, size)) = &mut now { size.line = value(&tag, "fo:line-height"); (size.above, size.below) = (value(&tag, "fo:margin-top"), value(&tag, "fo:margin-bottom")); },
                b"master-styles" => break,
                _ => {}
            }
        }
        all
    }
    fn take(&mut self, one: Option<(Option<(bool, String)>, Size)>) {
        match one { Some((Some(key), size)) => { self.styles.insert(key, size); } Some((None, size)) => if let Some(points) = points(&size.letters) { self.usual = points; }, None => {} }
    }
    // What a style or one it is made from says first.
    fn first(&self, words: bool, name: &str, of: &dyn Fn(&Size) -> &String) -> String {
        let mut name = String::from(name);
        for _ in 0..32 { let Some(size) = self.styles.get(&(words, name)) else { break }; if !of(size).is_empty() { return of(size).clone(); } name = size.parent.clone(); }
        String::new()
    }
    fn letters(&self, words: bool, name: &str, around: f32) -> f32 {
        let (mut part, mut name) = (1.0, String::from(name));
        for _ in 0..32 {
            let Some(size) = self.styles.get(&(words, name)) else { break };
            if let Some(points) = points(&size.letters) { return points * part; }
            if let Some(of) = size.letters.strip_suffix('%').and_then(|of| of.trim().parse::<f32>().ok()) { part *= of / 100.0; }
            name = size.parent.clone();
        }
        around * part
    }
    /// How high a line of such letters is in a paragraph of this style.
    fn line(&self, name: &str, letters: f32) -> f32 {
        let own = letters * LINE / 12.0;
        let said = self.first(false, name, &|size| &size.line);
        match said.strip_suffix('%').and_then(|of| of.trim().parse::<f32>().ok()) { Some(of) => own * of / 100.0, None if said.starts_with(|c: char| c.is_ascii_digit()) => inches(&said) * 254.0, None => own }
    }
    fn room(&self, name: &str, below: bool) -> f32 { let said = self.first(false, name, &|size| if below { &size.below } else { &size.above }); if said.ends_with('%') { 0.0 } else { inches(&said).max(0.0) * 254.0 } }

    /// How high what stands in a head or a foot is, if no line of it is too long, in tenths of a millimetre.
    fn high(&self, inside: &str) -> u32 {
        let mut reader = Reader::new(inside.as_bytes());
        // How high it is so far, the room after the last paragraph, and the same of the rows around: where one begins, and its highest cell.
        let (mut high, mut below, mut rows) = (0.0f32, 0.0f32, Vec::new());
        // The paragraph: its style, its letters, its line so far, and the letters of the words around.
        let (mut style, mut own, mut line, mut around) = (String::new(), 0.0f32, 0.0f32, Vec::new());
        while let Some(event) = reader.next() {
            match event {
                Event::Start(tag) => match local(tag.name) {
                    b"tracked-changes" | b"annotation" | b"note" if !tag.empty => past(&mut reader, tag.name),
                    b"p" | b"h" => {
                        style = owned(&tag, "style-name");
                        (own, line) = (self.letters(false, &style, self.usual), 0.0);
                        high += if high > 0.0 { below.max(self.room(&style, false)) } else { self.room(&style, false) };
                        below = self.room(&style, true);
                        around.clear();
                        if tag.empty { high += self.line(&style, own); }
                    }
                    b"span" if !tag.empty => around.push(self.letters(true, &owned(&tag, "style-name"), around.last().copied().unwrap_or(own))),
                    b"line-break" => { high += if line > 0.0 { line } else { self.line(&style, own) }; line = 0.0; }
                    b"frame" => {
                        if matches!(said(&tag, "anchor-type"), Some("as-char")) { line = line.max(said(&tag, "height").map_or(0.0, inches) * 254.0); }
                        if !tag.empty { past(&mut reader, tag.name); }
                    }
                    b"table-row" if !tag.empty => rows.push((high, high)),
                    b"table-cell" if !tag.empty => if let Some((from, _)) = rows.last() { (high, below) = (*from, 0.0); },
                    _ => {}
                },
                Event::End(name) => match local(name) {
                    b"span" => { around.pop(); }
                    b"p" | b"h" => high += if line > 0.0 { line } else { self.line(&style, own) },
                    b"table-cell" => if let Some((_, most)) = rows.last_mut() { *most = most.max(high); },
                    b"table-row" => if let Some((_, most)) = rows.pop() { (high, below) = (most, 0.0); },
                    _ => {}
                },
                Event::Text(words) | Event::Data(words) if words.iter().any(|b| !b.is_ascii_whitespace()) => line = line.max(self.line(&style, around.last().copied().unwrap_or(own))),
                _ => {}
            }
        }
        high as u32
    }
}
fn value(tag: &Tag, name: &str) -> String { tag.attributes().find(|(other, _)| *other == name.as_bytes()).map_or(String::new(), |(_, value)| String::from_utf8_lossy(value).into()) }
fn points(said: &str) -> Option<f32> { if said.is_empty() || said.ends_with('%') { return None; } Some(inches(said) * 72.0).filter(|points| *points > 0.0) }

/// The room a head or a foot takes of a page between its margins: how high it is, all of it, and what is free on the other side
/// of its words, which stand at the top of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Takes { words: u32, room: u32, free: u32 }
fn takes(layout: &Layout, kind: &Kind, named: &str, sizes: &Sizes) -> [Option<Takes>; 2] {
    core::array::from_fn(|foot| {
        let words = sizes.high(&named[kind.seen(foot)?.inside.clone()]);
        let Room { least, between, fixed, grows, .. } = layout.rooms[foot].clone().unwrap_or_default();
        let inside = if fixed { least.saturating_sub(between) } else { words.max(least.saturating_sub(between)) };
        // Words that are higher move the text of a page here too: where it begins is what is said, if anything is.
        let room = if fixed || grows && least > 0 { least } else if grows { words } else { inside + between };
        Some(Takes { words, room, free: inside.saturating_sub(words) })
    })
}

/// The sides of a layout: top, right, bottom, left.
const SIDES: [&str; 4] = ["fo:margin-top", "fo:margin-right", "fo:margin-bottom", "fo:margin-left"];
fn side(tag: &Tag, name: &str) -> f32 { said(tag, &name[3..]).or_else(|| said(tag, "margin")).map_or(0.0, inches) }

/// The paper of a kind of page: its margins are those of the text, and heads and feet stand in them.
fn paper(named: &str, layout: &Layout, takes: &[Option<Takes>; 2]) -> Option<Paper> {
    let tag = first(&named[layout.tag.clone()])?;
    let [head, foot] = takes.map(|takes| takes.map_or(0.0, |takes| takes.room as f32 / 254.0));
    let [top, right, bottom, left] = SIDES.map(|name| side(&tag, name).max(0.0));
    let (wide, high) = (inches(said(&tag, "page-width")?), inches(said(&tag, "page-height")?));
    // Words that leave the text no room are for the pages to see to.
    let own = Paper::of(wide, high, [top + head, right, bottom + foot, left]).or_else(|| Paper::of(wide, high, [top, right, bottom, left]))?;
    let end = |foot: usize, margin: f32| takes[foot].map_or(own.ends[foot], |takes| (tenths(margin) + takes.free * foot as u32).min(u32::from(own.high / 2)) as u16);
    Some(Paper { ends: [end(0, top), end(1, bottom)], ..own })
}

/// The kinds of pages of a file with all that says how they are laid out.
struct Pages<'a> { named: &'a str, layouts: BTreeMap<String, Layout>, kinds: Vec<Kind>, sizes: Sizes }
impl<'a> Pages<'a> {
    fn of(named: &'a str) -> Self { Self { named, layouts: layouts(named), kinds: kinds(named), sizes: Sizes::of(named) } }
    fn paper(&self, nth: usize) -> Option<Paper> { let layout = self.layouts.get(&self.kinds[nth].layout)?; paper(self.named, layout, &takes(layout, &self.kinds[nth], self.named, &self.sizes)) }
    // That of most pages of a text on these kinds, and how far a head and a foot are from it at the least.
    fn most(&self, turns: &Turns) -> Option<(Paper, [u16; 2])> {
        let main = &self.kinds[turns.main];
        let layout = self.layouts.get(&main.layout)?;
        let mut all = self.paper(turns.main)?;
        let apart = [0, 1].map(|foot| layout.rooms[foot].as_ref().filter(|room| main.seen(foot).is_some() && !room.fixed && !room.grows).map_or(0, |room| room.between.min(1000) as u16));
        // One that these pages do not have stands as far from the edge as on the others.
        for foot in [0, 1] {
            if main.seen(foot).is_some() { continue; }
            let other = Some(turns.first).into_iter().chain(turns.even).find(|&nth| self.kinds[nth].seen(foot).is_some());
            if let Some(own) = other.and_then(|nth| self.paper(nth)) { all.ends[foot] = own.ends[foot].min(all.high / 2); }
        }
        Some((all, apart))
    }
    // The paper of a part of the text that begins with a kind; `first`: that of the text, whose heads are as far from the edge as those
    // that are not there; `heads`: which there are in the text.
    fn part(&self, name: &str, first: &Paper, heads: [bool; 2]) -> Option<Paper> {
        let turns = turns(&self.kinds, Some(name))?;
        let own = self.most(&turns)?.0;
        Some(Paper { ends: [0, 1].map(|foot| if heads[foot] && self.kinds[turns.main].seen(foot).is_some() { own.ends[foot] } else { first.ends[foot].min(own.high / 2) }), ..own })
    }
}

/// The paper of most pages of a document, and how far a head and a foot are from the text at the least where they are higher than
/// their room.
pub fn most(content: &str, named: &str) -> Option<(Paper, [u16; 2])> { let all = Pages::of(named); all.most(&turns(&all.kinds, begins(content, named).as_deref())?) }

/// The first paper of a text, and the papers of its parts by the names of the kinds of pages that they begin with, if some are on
/// another one (000-APP-0384).
pub fn papers(content: &str, named: &str) -> Option<(Paper, BTreeMap<String, Paper>)> {
    if !content.contains("style:master-page-name=\"") { return None; }
    let all = Pages::of(named);
    let first = all.most(&turns(&all.kinds, begins(content, named).as_deref())?)?.0;
    let own: BTreeMap<String, Paper> = all.kinds.iter().filter(|kind| asked(&kind.name, content, "")).filter_map(|kind| Some((kind.name.clone(), all.part(&kind.name, &first, [true; 2])?))).collect();
    own.values().any(|paper| *paper != first).then_some((first, own))
}

/// The kinds of pages for the parts of a document that is written.
#[derive(Default)]
pub struct Masters { /** The papers of the parts that begin with those of the file. */ papers: BTreeMap<String, Paper>, /** Which one a part on a paper begins with. */ names: Vec<(Paper, String)>, /** Those that the file does not have. */ made: Vec<(String, Paper)>, /** A text that asks for none begins on another paper than this one. */ other: bool }

// What the names of those that are made begin with, and those of their layouts.
const MADE: [&str; 2] = ["Wmp", "Wpl"];
fn ours(name: &str, begins: &str) -> bool { name.strip_prefix(begins).is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())) }

impl Masters {
    /// `old`, `was`: styles.xml as it was, and the paper then; `parts`: the papers of the parts, and where each begins; `heads`: whether
    /// the text has a head and a foot.
    pub fn new(content: &str, (old, named): (&str, &str), was: &Paper, parts: &[(usize, Paper)], heads: [bool; 2]) -> Masters {
        let mut out = Masters::default();
        if parts.len() < 2 && !content.contains("style:master-page-name=\"") { return out; }
        let first = parts[0].1;
        let named = laid(old, named.into(), was, &first).0;
        let all = Pages::of(&named);
        let Some(turns) = turns(&all.kinds, begins(content, &named).as_deref()) else { return out };
        out.papers = all.kinds.iter().filter_map(|kind| Some((kind.name.clone(), all.part(&kind.name, &first, heads)?))).collect();
        out.other = self::turns(&all.kinds, None).and_then(|usual| out.papers.get(&all.kinds[usual.main].name)).is_some_and(|usual| *usual != out.papers.get(&all.kinds[turns.main].name).copied().unwrap_or(first));
        out.names.push((first, all.kinds[turns.main].name.clone()));
        let along = along(&all.kinds, &turns, content, &named);
        for (_, paper) in &parts[1..] {
            if out.names.iter().any(|(other, _)| other == paper) { continue; }
            let own = along.iter().map(|&nth| &all.kinds[nth].name).find(|name| out.papers.get(*name) == Some(paper)).cloned();
            let name = own.unwrap_or_else(|| {
                let name = (1..).map(|nth| format!("{}{nth}", MADE[0])).find(|name| !out.papers.contains_key(name) && !all.kinds.iter().any(|kind| kind.name == *name)).unwrap_or_default();
                out.papers.insert(name.clone(), *paper);
                out.made.push((name.clone(), *paper));
                name
            });
            out.names.push((*paper, name));
        }
        out
    }
    /// The one that a text begins with which has to ask for it.
    pub fn first(&self) -> Option<&str> { self.names.first().filter(|_| self.other).map(|(_, name)| name.as_str()) }
    /// The one that a part on this paper begins with: `own`, which its first words ask for, if that is on it.
    pub fn name<'a>(&'a self, paper: &Paper, own: &'a str) -> &'a str { if !own.is_empty() && self.papers.get(own) == Some(paper) { own } else { self.names.iter().find(|(other, _)| other == paper).map_or("", |(_, name)| name) } }
    /// Whether a page of this kind is on that paper, as far as that is known.
    pub fn on(&self, name: &str, paper: &Paper) -> bool { self.papers.get(name).is_none_or(|own| own == paper) }

    /// styles.xml with those that are new, which are like most pages of the text but for their paper; those that were made for a text
    /// before and that nothing asks for any more go.
    pub fn told(&self, content: &str, mut named: String) -> String {
        let (kinds, all) = (kinds(&named), layouts(&named));
        let gone: Vec<&Kind> = kinds.iter().filter(|kind| ours(&kind.name, MADE[0]) && ![content, &named].iter().any(|text| text.contains(&format!("-name=\"{}\"", kind.name)))).collect();
        if !gone.is_empty() {
            let spare = |name: &str| ours(name, MADE[1]) && kinds.iter().filter(|kind| kind.layout == name).all(|kind| gone.iter().any(|other| other.name == kind.name));
            let edits = gone.iter().map(|kind| (kind.whole.clone(), String::new())).chain(all.iter().filter(|(name, _)| spare(name)).map(|(_, layout)| (layout.whole.clone(), String::new()))).collect();
            named = edited(&named, edits);
        }
        if self.made.is_empty() { return named; }
        let all = Pages::of(&named);
        let Some((turns, layout)) = turns(&all.kinds, begins(content, &named).as_deref()).and_then(|turns| Some((turns, all.layouts.get(&all.kinds[turns.main].layout)?))) else { return named };
        let (main, own) = (&all.kinds[turns.main], all.paper(turns.main));
        let has = [0, 1].map(|foot| main.seen(foot).is_some());
        let words = [0, 1].map(|foot| main.seen(foot).map_or(0, |found| all.sizes.high(&named[found.inside.clone()])));
        let mut names: Vec<String> = all.layouts.keys().cloned().collect();
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for (name, paper) in self.made.iter().filter(|(name, _)| asked(name, content, &named)) {
            let new = (1..).map(|nth| format!("{}{nth}", MADE[1])).find(|name| !names.contains(name)).unwrap_or_default();
            names.push(new.clone());
            let Some(raw) = renamed(&dressed(&named, layout, (own, own), paper, (has, has), words), &new) else { continue };
            edits.push((layout.whole.end..layout.whole.end, raw));
            let Some(tag) = first(&named[main.tag.clone()]) else { continue };
            let mut says = attributes(&tag);
            says.retain(|(name, _)| !matches!(name.as_str(), "style:next-style-name" | "style:display-name"));
            put(&mut says, "style:name", name);
            put(&mut says, "style:page-layout-name", &new);
            edits.push((main.whole.end..main.whole.end, format!("<style:master-page{}>{}</style:master-page>", text(&says), super::ends::copied(&all.kinds, &turns, &named))));
        }
        edited(&named, edits)
    }
}
// A layout with another name.
fn renamed(raw: &str, name: &str) -> Option<String> {
    let (tag, rest) = raw.split_once('>')?;
    let mut says = attributes(&first(&format!("{tag}>"))?);
    put(&mut says, "style:name", name);
    Some(format!("<style:page-layout{}>{rest}", text(&says)))
}

/// The kind of page that the first paragraph or table begins with, by its style or those it comes from.
pub fn begins(content: &str, named: &str) -> Option<String> {
    let mut styles: BTreeMap<(bool, String), (String, String)> = BTreeMap::new();
    let mut add = |tag: &Tag| {
        let table = said(tag, "family") == Some("table");
        if table || said(tag, "family") == Some("paragraph") { styles.insert((table, owned(tag, "name")), (owned(tag, "master-page-name"), owned(tag, "parent-style-name"))); }
    };
    let mut reader = Reader::new(named.as_bytes());
    while let Some(event) = reader.next() { if let Event::Start(tag) = event { if tag.name == b"style:style" { add(&tag); } } }
    let mut reader = Reader::new(content.as_bytes());
    let mut within = false;
    let (table, mut name) = loop {
        match reader.next()? {
            Event::Start(tag) if tag.name == b"style:style" && !within => add(&tag),
            Event::Start(tag) if tag.name == b"office:text" => within = true,
            Event::Start(tag) if within && matches!(tag.name, b"text:tracked-changes" | b"office:forms") && !tag.empty => crate::office::xml::past(&mut reader, tag.name),
            Event::Start(tag) if within && matches!(tag.name, b"text:p" | b"text:h" | b"table:table") => break (tag.name == b"table:table", owned(&tag, "style-name")),
            _ => {}
        }
    };
    for _ in 0..32 {
        let (master, parent) = styles.get(&(table, name))?;
        if !master.is_empty() { return Some(master.clone()); }
        name = parent.clone();
    }
    None
}

/// What a file without a head or a foot has no place for.
pub const EDGES: &str = "how far a head or a foot of pages is from the edge, as there is none";

/// styles.xml with its layouts as they are to be, and what of the paper it does not have. `old`: the same with the heads and feet
/// it had; all pages that had the old paper get the new one, and what else a layout says stays.
pub fn laid(old: &str, new: String, was: &Paper, now: &Paper) -> (String, Option<&'static str>) {
    let (before, after) = (kinds(old), kinds(&new));
    let has = |kinds: &[Kind], nth: usize| [0, 1].map(|foot| kinds.get(nth).is_some_and(|kind| kind.seen(foot).is_some()));
    let said = |kinds: &[Kind], text: &str, nth: usize| [0, 1].map(|foot| Some(String::from(&text[kinds.get(nth)?.seen(foot)?.inside.clone()])));
    if was == now && (0..after.len()).all(|nth| said(&before, old, nth) == said(&after, &new, nth)) { return (new, None); }
    let (layouts, sizes) = ((layouts(old), layouts(&new)), [Sizes::of(old), Sizes::of(&new)]);
    let papers: Vec<Option<Paper>> = before.iter().map(|kind| { let layout = layouts.0.get(&kind.layout)?; paper(old, layout, &takes(layout, kind, old, &sizes[0])) }).collect();
    // How far from the edge what is not there stands is nothing of its own.
    let own = |nth: usize, of: &Paper| { let own = papers[nth].unwrap_or_default(); let had = has(&before, nth); Paper { ends: [0, 1].map(|foot| if had[foot] { own.ends[foot] } else { of.ends[foot] }), ..own } };
    let fits = |nth: usize| own(nth, was) == *was;
    // Those with the same margins but for the room of a head go along.
    let bare = |nth: usize| before.get(nth).and_then(|kind| paper(old, layouts.0.get(&kind.layout)?, &[None, None]));
    let like: Vec<Option<Paper>> = (0..before.len()).filter(|&nth| fits(nth)).map(bare).collect();
    // What a layout is to be for each kind of page that has it.
    let mut wanted: BTreeMap<&str, Vec<(usize, String)>> = BTreeMap::new();
    let (mut any, mut headed) = (false, [false; 2]);
    for (nth, kind) in after.iter().enumerate().take(before.len()) {
        let Some(layout) = layouts.1.get(&kind.layout) else { continue };
        let own = own(nth, was);
        let want = if fits(nth) { any = true; for foot in [0, 1] { headed[foot] |= has(&after, nth)[foot]; } *now } else if like.contains(&bare(nth)) {
            // Their text moves as far.
            let moved = |of: u16, was: u16, now: u16| (u32::from(of) + u32::from(now)).saturating_sub(u32::from(was)) as u16;
            Paper { wide: now.wide, high: now.high, margins: core::array::from_fn(|side| moved(own.margins[side], was.margins[side], now.margins[side])), ends: core::array::from_fn(|foot| moved(own.ends[foot], was.ends[foot], now.ends[foot])) }
        } else { own };
        let high = |foot: usize| kind.seen(foot).map_or(0, |found| sizes[1].high(&new[found.inside.clone()]));
        // What is said now, with the heads that are there now.
        let is = paper(&new, layout, &takes(layout, kind, &new, &sizes[1]));
        let raw = if papers[nth].is_none() && !fits(nth) { new[layout.whole.clone()].into() } else { dressed(&new, layout, (papers[nth].map(|_| own), is), &want, (has(&before, nth), has(&after, nth)), [high(0), high(1)]) };
        wanted.entry(&kind.layout).or_default().push((nth, raw));
    }
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut names: Vec<String> = layouts.1.keys().cloned().collect();
    for (name, all) in &wanted {
        let whole = layouts.1[*name].whole.clone();
        // The first kind that gets the new paper keeps the layout, and those that are otherwise get others.
        let keeps = &all.iter().find(|(nth, _)| fits(*nth)).unwrap_or(&all[0]).1;
        let mut made: Vec<(&String, String)> = Vec::new();
        for (nth, raw) in all {
            if raw == keeps { continue; }
            let new_name = match made.iter().find(|(other, _)| *other == raw) { Some((_, name)) => name.clone(), None => {
                let name = (1..).map(|nth| format!("Wpm{nth}")).find(|name| !names.contains(name)).unwrap_or_default();
                names.push(name.clone());
                let Some(raw_new) = renamed(raw, &name) else { continue };
                edits.push((whole.end..whole.end, raw_new));
                made.push((raw, name.clone()));
                name
            } };
            let tag = after[*nth].tag.clone();
            let Some(says) = first(&new[tag.clone()]).map(|tag| { let mut says = attributes(&tag); put(&mut says, "style:page-layout-name", &new_name); text(&says) }) else { continue };
            edits.push((tag.clone(), format!("<style:master-page{says}{}>", if new[tag].ends_with("/>") { "/" } else { "" })));
        }
        if new[whole.clone()] != **keeps { edits.push((whole, keeps.clone())); }
    }
    let missing = if was == now { None } else if !any { Some("the size of its paper and the margins") } else { (0..2).any(|foot| was.ends[foot] != now.ends[foot] && !headed[foot]).then_some(EDGES) };
    (edited(&new, edits), missing)
}

// A layout as it is to be: the paper it was for, and the one it is for with what stands on it now; whether there was a head and a
// foot, and whether there is one; `words`: how high they are.
fn dressed(named: &str, layout: &Layout, (old, is): (Option<Paper>, Option<Paper>), want: &Paper, (had, has): ([bool; 2], [bool; 2]), words: [u32; 2]) -> String {
    let from = layout.whole.start;
    let within = |range: &Range<usize>| range.start - from..range.end - from;
    let raw = &named[layout.whole.clone()];
    let Some(tag) = first(&named[layout.tag.clone()]) else { return raw.into() };
    let mut says: Attributes = attributes(&tag);
    let before = says.clone();
    for (name, length, old) in [("fo:page-width", want.wide, old.map(|old| old.wide)), ("fo:page-height", want.high, old.map(|old| old.high))] { if old != Some(length) { put(&mut says, name, &format!("{}mm", millimetres(length))); } }
    if old.is_none_or(|old| (want.wide > want.high) != (old.wide > old.high)) || old != Some(*want) && says.iter().all(|(name, _)| name != "style:print-orientation") { put(&mut says, "style:print-orientation", if want.wide > want.high { "landscape" } else { "portrait" }); }
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let set = |says: &mut Attributes, name: &str, length: u16| {
        // One word for all sides would be another one than theirs.
        if let Some(at) = says.iter().position(|(name, _)| name == "fo:margin") { let all = says.remove(at).1; for name in SIDES { if says.iter().all(|(other, _)| other != name) { put(says, name, &all); } } }
        put(says, name, &format!("{}mm", millimetres(length)));
    };
    for nth in [1, 3] { if old.is_none_or(|old| old.margins[nth] != want.margins[nth]) { set(&mut says, SIDES[nth], want.margins[nth]); } }
    let mut more = String::new();
    for foot in [0, 1] {
        let (nth, margin) = (2 * foot, want.margins[2 * foot]);
        let same = |of: Option<Paper>| of.is_some_and(|of| of.margins[nth] == margin && (!has[foot] || of.ends[foot] == want.ends[foot]));
        // One that is higher now takes from the text there too.
        if same(is) || had[foot] == has[foot] && same(old) && is.is_some_and(|is| is.margins[nth] + 1 >= margin) { continue; }
        if !has[foot] { set(&mut says, SIDES[nth], margin); continue; }
        // The head begins where its page's margin ends, and the text after the room of the head.
        set(&mut says, SIDES[nth], want.ends[foot]);
        let least = margin.saturating_sub(want.ends[foot]);
        let (what, between) = (["header", "footer"][foot], ["fo:margin-bottom", "fo:margin-top"][foot]);
        let room = layout.rooms[foot].as_ref();
        let mut own = room.filter(|room| !room.tag.is_empty()).and_then(|room| first(&named[room.tag.clone()])).map(|tag| attributes(&tag)).unwrap_or_default();
        own.retain(|(name, _)| name != "svg:height");
        put(&mut own, "fo:min-height", &format!("{}mm", millimetres(least)));
        // A foot stands at the top of its room there: that is as high as it is, and what is between it and the text gives way to it.
        let stays = room.is_some_and(|room| had[foot] && !room.tag.is_empty() && !room.grows && (foot == 0 || u32::from(least) <= room.between + words[1]));
        if !stays { put(&mut own, between, &format!("{}mm", millimetres(least.saturating_sub(LEAST)))); put(&mut own, "style:dynamic-spacing", "true"); }
        let props = format!("<style:header-footer-properties{}", text(&own));
        match room {
            Some(room) if !room.tag.is_empty() => { let empty = named[room.tag.clone()].ends_with("/>"); edits.push((within(&room.tag), format!("{props}{}>", if empty { "/" } else { "" }))); }
            Some(room) => edits.push((within(&room.whole), format!("<style:{what}-style>{props}/></style:{what}-style>"))),
            None => { let element = format!("<style:{what}-style>{props}/></style:{what}-style>"); match (foot, &layout.rooms[1]) { (0, Some(other)) => edits.push((within(&other.whole).start..within(&other.whole).start, element)), _ => more.push_str(&element) } }
        }
    }
    if says != before {
        let end = if tag.empty { "/" } else { "" };
        edits.push((within(&layout.tag), format!("<{}{}{end}>", core::str::from_utf8(tag.name).unwrap_or("style:page-layout-properties"), text(&says))));
    }
    let out = edited(raw, edits);
    if more.is_empty() { return out; }
    match out.rfind("</") { Some(at) => [&out[..at], &more, &out[at..]].concat(), None => out }
}
