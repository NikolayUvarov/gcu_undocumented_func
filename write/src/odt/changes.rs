//! What was done to the text of an `.odt` file (258-APP-0347). The file has what was put in between two marks, and what was
//! taken out beside the text, where a mark has its place. Here all of it stands in the text, as in other files; before such a
//! file is written it is folded up again.
use super::writing::{Group, Way};
use crate::changes::{caged, hand, together, unseen, Changes, CHANGE};
use crate::comments::COMMENT;
use crate::doc::*;
use crate::office::xml::escaped;
use crate::office::own::settled;
use crate::office::{spoken, Fitted};
use crate::usual::aligned;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::owned;
use mind::xml::{local, unescape, Event, Reader as Xml};

/// The date that stands for none: a file has to name one.
pub const NEVER: &str = "1970-01-01T00:00:00";
const TOLD: &str = "changes of the ends of cells and of whole rows of tables";
const ITEMS: &str = "items of lists that go on after words with the end of another one were taken out: they are items of their own there";
const ENDS: &str = "ends of paragraphs that were taken out before a table, contents or a program's text";

/// What the file says was done, by its name there.
#[derive(Clone, Default)]
pub struct Region { pub came: Option<Hand>, pub gone: Option<Hand>, /** Words have another look. */ pub looks: bool, /** What was taken out. */ pub bytes: Range<usize>, pub whole: Range<usize>, /** That stands in the text already. */ pub met: bool }

/// All that the file says was done; `range`: the element that has it.
pub fn regions(text: &str, range: Range<usize>) -> BTreeMap<String, Region> {
    let (mut all, mut xml) = (BTreeMap::new(), Xml::within(text.as_bytes(), range.start, range.end));
    let (mut name, mut one, mut depth) = (String::new(), Region::default(), 0);
    // Who and when, and which of them is being read; what was taken out may have fields that are called the same.
    let (mut who, mut when, mut inside, mut info) = (String::new(), String::new(), 0u8, false);
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) => {
                match (depth, local(tag.name)) {
                    (1, b"changed-region") => (name, one) = (owned(&tag, "id"), Region { whole: xml.start..xml.at(), ..Region::default() }),
                    (2, _) => { (who, when) = (String::new(), String::new()); one.bytes = if one.gone.is_none() { xml.at()..xml.at() } else { one.bytes }; }
                    (3, what) => info = what == b"change-info",
                    (4, b"creator") if info && !tag.empty => inside = 1,
                    (4, b"date") if info && !tag.empty => inside = 2,
                    _ => {}
                }
                depth += usize::from(!tag.empty);
            }
            Event::End(end) => {
                depth -= usize::from(depth > 0);
                match (depth, local(end)) {
                    (1, b"changed-region") => { one.whole.end = xml.at(); all.insert(core::mem::take(&mut name), core::mem::take(&mut one)); }
                    (2, what) => {
                        let hand = Some(hand(&who, if when == NEVER { "" } else { &when }, false));
                        match what { b"insertion" => one.came = hand, b"deletion" => { one.gone = hand; one.bytes.end = xml.start; } _ => one.looks = true }
                    }
                    (3, b"change-info") => if one.gone.is_none() { one.bytes = xml.at()..xml.at(); },
                    (4, _) => inside = 0,
                    _ => {}
                }
            }
            Event::Text(said) | Event::Data(said) if inside > 0 => unescape(core::str::from_utf8(said).unwrap_or(""), if inside == 1 { &mut who } else { &mut when }),
            _ => {}
        }
    }
    all
}

/// The names in the marks of a text; `what`: how a mark begins.
pub fn named<'a>(text: &'a str, what: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    text.match_indices(what).filter_map(move |(at, _)| { let tag = &text[at..at + text[at..].find('>')?]; let (_, rest) = tag.split_once("text:change-id=")?; let quote = rest.chars().next()?; rest[1..].split(quote).next() })
}

/// The blocks a change goes on from one to another: they stay as the file has them only together.
pub fn linked<'a>(blocks: &[Block], body: impl Iterator<Item = &'a Paragraph>, intact: &mut BTreeSet<usize>) {
    let body: Vec<&Paragraph> = body.collect();
    let next: BTreeMap<usize, Option<usize>> = body.iter().enumerate().filter_map(|(at, p)| { let block = p.origin?.block(); let next = body.get(at + 1).map(|next| next.origin.map(|origin| origin.block())); (next != Some(Some(block))).then_some((block, next.flatten())) }).collect();
    // Which block comes after one that a change goes on past.
    let mut along: Vec<(usize, usize)> = Vec::new();
    let mut last = None;
    for (nth, _) in blocks.iter().enumerate().filter(|(_, block)| block.paragraphs > 0) { if let Some(last) = last.replace(nth).filter(|&last: &usize| blocks[last].along || blocks[last].joined) { along.push((last, nth)); } }
    if along.is_empty() && body.iter().all(|p| p.end == 0) { return; }
    loop {
        let count = intact.len();
        let beside = |pair: &[&Paragraph], intact: &mut BTreeSet<usize>| if pair[0].end != 0 {
            let of = |p: &Paragraph, intact: &BTreeSet<usize>| p.origin.map(|origin| origin.block()).filter(|block| intact.contains(block));
            if let (Some(one), None) | (None, Some(one)) = (of(pair[0], intact), of(pair[1], intact)) { intact.remove(&one); }
        };
        let link = |&(one, other): &(usize, usize), intact: &mut BTreeSet<usize>| if !(intact.contains(&one) && intact.contains(&other) && next.get(&one) == Some(&Some(other))) { intact.remove(&one); intact.remove(&other); };
        for pair in body.windows(2) { beside(pair, intact); }
        for pair in body.windows(2).rev() { beside(pair, intact); }
        for pair in &along { link(pair, intact); }
        for pair in along.iter().rev() { link(pair, intact); }
        if intact.len() == count { return; }
    }
}

/// Whether nothing can be done to words of it.
pub fn solid(p: &Paragraph) -> bool { p.raw() || matches!(p.kind, Kind::Kept | Kind::Rule) }

/// The paragraphs that are one in the file, from one of them on: where they end, and which of them it is there.
fn one(document: &Document, all: &[Paragraph], at: usize) -> (usize, usize) {
    let end = (at + 1..all.len()).find(|&next| !document.gone(all[next - 1].end)).unwrap_or(all.len());
    let left = |p: &Paragraph| p.rich.runs.iter().any(|run| !unseen(document, run.look) && !document.gone(run.look.change));
    (end, (at..end).find(|&nth| left(&all[nth])).unwrap_or(end - 1))
}

/// Which paragraphs are those that stand in the text.
pub fn stands_there(document: &Document, all: &[Paragraph]) -> Vec<bool> {
    let (mut own, mut at) = (alloc::vec![false; all.len()], 0);
    while at < all.len() { let (end, nth) = one(document, all, at); own[nth] = true; at = end; }
    own
}

/// Whether lists are loose, as those of their paragraphs say it that stand in the text, or else those that were taken out.
pub fn rooms(document: &Document, all: &mut [Paragraph], depth: usize, apart: impl Fn(&Paragraph) -> bool) {
    let own = stands_there(document, all);
    let list = |p: &Paragraph| match p.within.get(depth) { Some(Frame::Item(item)) => Some(item.list), _ => None };
    let mut at = 0;
    while at < all.len() {
        let Some(id) = list(&all[at]) else { at += 1; continue };
        let end = at + all[at..].iter().take_while(|p| list(p) == Some(id)).count();
        let says = |own_: bool| -> Vec<bool> { (at..end).filter(|&nth| own[nth] == own_ && spoken(&all[nth], depth)).map(|nth| apart(&all[nth])).collect() };
        let (here, there) = (says(true), says(false));
        let loose = match here.split_last() { Some((last, [])) => *last, Some((_, others)) => others.iter().all(|&apart| apart), None => !there.is_empty() && there.iter().all(|&apart| apart) };
        for p in &mut all[at..end] { if let Some(Frame::Item(item)) = p.within.get_mut(depth) { item.loose = loose; } }
        at = end;
    }
}

/// The lists of a document as loose as its file will say them, with the room of their paragraphs as it was.
pub fn settle(document: &mut Document) {
    let (styles, mut all) = (document.styles, core::mem::take(&mut document.paragraphs));
    let there = stands_there(document, &all);
    settled(&styles, &mut all, &there, &|all, depth, apart| rooms(document, all, depth, apart));
    document.paragraphs = all;
}

/// The style that a list's attributes name.
pub fn styled(raw: &str) -> Option<String> {
    // One that has none has that of the list around it.
    raw.rsplit('\0').find_map(|raw| {
        let tag = format!("<x {raw}/>");
        let Some(Event::Start(tag)) = Xml::new(tag.as_bytes()).next() else { return None };
        Some(owned(&tag, "style-name")).filter(|name| !name.is_empty())
    })
}

/// An item is ticked if one of its paragraphs says so.
pub fn ticked(all: &mut [Paragraph], depth: usize) {
    let item = |p: &Paragraph| match p.within.get(depth) { Some(Frame::Item(item)) => Some(*item), _ => None };
    let mut at = 0;
    while at < all.len() {
        let Some(first) = item(&all[at]) else { at += 1; continue };
        let end = at + all[at..].iter().take_while(|p| item(p).is_some_and(|other| other.item == first.item)).count();
        let says = all[at..end].iter().find_map(|p| item(p).and_then(|item| item.ticked));
        for p in &mut all[at..end] { if let Some(Frame::Item(item)) = p.within.get_mut(depth) { item.ticked = says; } }
        at = end;
    }
}

/// Items that go on past one paragraph of the file, whose own item is another one, are others there.
fn items(document: &mut Document, range: Range<usize>, kept: &dyn Fn(&Paragraph) -> bool, left: &mut Left) {
    let mut at = range.start;
    while at < range.end {
        let (end, own) = one(document, &document.paragraphs[..range.end], at);
        if end > at + 1 && !kept(&document.paragraphs[own]) {
            let of = document.paragraphs[own].within.clone();
            // A page that begins with a table begins with its first words.
            let before = at.checked_sub(1).filter(|&before| before >= range.start).map_or(&[][..], |before| &document.paragraphs[before].within);
            let table = document.paragraphs[at].within.iter().zip(&of).enumerate().any(|(depth, (frame, own))| matches!(frame, Frame::Cell(_)) && frame.akin(own) && !before.get(depth).is_some_and(|before| before.akin(own)));
            if own > at && table { let page = core::mem::take(&mut document.paragraphs[own].page); document.paragraphs[at].page = document.paragraphs[at].page.or(&page); }
            let other = |p: &Paragraph, depth: usize| match (p.within.get(depth), of.get(depth)) { (Some(Frame::Item(item)), Some(Frame::Item(own))) => (item.item != own.item).then_some(item.item), (Some(Frame::Item(item)), _) => Some(item.item), _ => None };
            for (inside, after) in [(end - 1, true), (at, false)] {
                let p = document.paragraphs[inside].clone();
                let next = if after { Some(end).filter(|&end| end < range.end) } else { at.checked_sub(1).filter(|&before| before >= range.start) };
                // Two lists beside each other are one if they have one style.
                if let Some(next) = next {
                    let beside = &document.paragraphs[next].within;
                    let depth = shared(&p.within, beside);
                    if let (Some(Frame::Item(a)), Some(Frame::Item(b))) = (p.within.get(depth), beside.get(depth)) {
                        let style = |id: Id| document.containers.get(&id).and_then(|raw| styled(raw));
                        if a.list != b.list && a.from == b.from && !of.iter().any(|frame| matches!(frame, Frame::Item(own) if own.list == a.list)) && style(a.list) == style(b.list) {
                            let (old, new, from) = if after { (b.list, a.list, end) } else { (a.list, b.list, at) };
                            for q in &mut document.paragraphs[from..range.end] { match q.within.get_mut(depth) { Some(Frame::Item(item)) if item.list == old => item.list = new, _ => break } }
                        }
                    }
                }
                let Some(depth) = next.and_then(|next| (0..p.within.len()).find(|&depth| other(&p, depth).is_some_and(|_| document.paragraphs[next].within.get(depth).is_some_and(|frame| frame.joins(&p.within[depth]))))) else { continue };
                // Those after it are given other names, or those in it.
                let stretch = if after { end..range.end } else { at..end };
                let top = depth;
                let count = document.paragraphs[stretch.clone()].iter().take_while(|q| q.within.get(depth).is_some_and(|frame| frame.joins(&p.within[depth]))).count();
                let mut names: BTreeMap<Id, Id> = BTreeMap::new();
                for nth in stretch.start..stretch.start + count {
                    for depth in depth..document.paragraphs[nth].within.len() {
                        let mut new = |document: &mut Document, id: Id| *names.entry(id).or_insert_with(|| { let new = document.number(); if let Some(raw) = document.containers.get(&id).cloned() { document.containers.insert(new, raw); } new });
                        let frame = match document.paragraphs[nth].within[depth] {
                            Frame::Item(mut item) => { item.item = new(document, item.item); if depth > top { item.list = new(document, item.list); } Frame::Item(item) }
                            Frame::Quote(id) => Frame::Quote(new(document, id)),
                            other => other,
                        };
                        document.paragraphs[nth].within[depth] = frame;
                    }
                }
                // A box is said by the first words of an item.
                let mut met: BTreeMap<Id, bool> = BTreeMap::new();
                for p in &mut document.paragraphs[stretch.start..stretch.start + count] {
                    for depth in top..p.within.len() { let says = spoken(p, depth); if let Frame::Item(item) = &mut p.within[depth] { if !*met.entry(item.item).or_insert(says) { item.ticked = None; } } }
                }
                leave(left, ITEMS);
            }
        }
        at = end;
    }
}

/// The tables among some paragraphs that one hand put in as a whole.
fn whole(document: &Document, range: Range<usize>) -> BTreeMap<Id, Hand> {
    let mut all: BTreeMap<Id, Option<Hand>> = BTreeMap::new();
    for p in &document.paragraphs[range] {
        if caged(p) == 0 { continue; }
        let mut ids = p.rich.runs.iter().filter(|run| !unseen(document, run.look)).map(|run| run.look.change).chain([p.end]);
        let first = ids.next().and_then(|id| document.change(id)).filter(|change| change.gone.is_none() && !solid(p)).and_then(|change| change.came.clone());
        let hand = first.filter(|first| ids.all(|id| document.change(id).is_some_and(|change| change.gone.is_none() && change.came.as_ref() == Some(first))));
        for frame in &p.within { if let Frame::Cell(cell) = frame { let of = all.entry(cell.table).or_insert_with(|| hand.clone()); if *of != hand { *of = None; } } }
    }
    all.into_iter().filter_map(|(id, hand)| hand.map(|hand| (id, hand))).collect()
}

/// What such a file has no words for goes, and is told: ends of cells, and ends taken out before what is no text.
pub fn fits(document: &mut Document, range: Range<usize>, kept: &dyn Fn(&Paragraph) -> bool, left: &mut Left) {
    if document.paragraphs[range.clone()].iter().all(|p| p.end == 0) { return; }
    let (tables, mut changes) = (whole(document, range.clone()), Changes::of(document));
    for nth in range.clone() {
        let p = &document.paragraphs[nth];
        let Some(change) = document.change(p.end).filter(|_| !kept(p)) else { continue };
        let next = document.paragraphs[..range.end].get(nth + 1);
        let mut new = change.clone();
        let listed = |p: &Paragraph| matches!(p.kind, Kind::Contents(_));
        if new.gone.is_some() && !next.is_some_and(|next| together(p, next) && !solid(next) && !listed(p) && !listed(next)) { new.gone = None; leave(left, if next.is_some_and(|next| shared(&p.within, &next.within) >= caged(p)) { ENDS } else { TOLD }); }
        let goes = next.is_some_and(|next| shared(&p.within, &next.within) >= caged(p)) || p.within.iter().any(|frame| matches!(frame, Frame::Cell(cell) if tables.contains_key(&cell.table)));
        if new.came.is_some() && !goes { new.came = None; if change.gone.is_none() && caged(p) > 0 { leave(left, TOLD); } }
        if solid(p) { new = Change::default(); }
        if new != *change { let id = changes.id(document, new); document.paragraphs[nth].end = id; }
    }
    items(document, range, kept, left);
}

/// One thing that was done, as the file gets it: its paragraphs are those that were taken out, with the cell or note they were in.
pub struct Taken { pub name: String, pub change: Change, pub range: Range<usize>, pub way: Way, /** The head or the foot it was in. */ pub end: Option<usize> }

/// The document as the file has it, with marks where something was done, and what was taken out after all else.
pub struct Folded { pub of: Fitted, pub groups: Vec<Group>, pub regions: Vec<Taken>, /** The lists that go on beside the text: the paragraph each begins with, and its name there. */ pub lists: BTreeMap<Id, (usize, String)>, /** Which paragraph of the document each one is. */ pub was: BTreeMap<usize, usize>, /** Those that have but words of it. */ pub words: BTreeSet<usize>, /** Where the words of each paragraph end in one that is several, and what has the rest of it if that is not itself. */ pub parts: BTreeMap<usize, Vec<(usize, Option<usize>)>> }

struct Folder<'a> {
    of: &'a Document,
    /// The new one, whose paragraphs are not in it yet, and how each of them is written.
    document: Document,
    out: Vec<Paragraph>,
    ways: Vec<Way>,
    regions: Vec<(String, Change, Vec<Paragraph>, Way)>,
    /// Where the words of each paragraph end in one that is several, and which one it is but for its own.
    parts: BTreeMap<usize, Vec<(usize, Option<usize>)>>,
    /// Which paragraph each of the text is, and each of a region.
    of_text: BTreeMap<usize, usize>,
    of_regions: Vec<Vec<usize>>,
    old: BTreeSet<&'a str>,
    last: usize,
    /// Who put in the words here, and the name of that.
    open: Option<(Hand, String)>,
    tables: BTreeMap<Id, Hand>,
}

impl Folder<'_> {
    fn name(&mut self) -> String { loop { self.last += 1; let name = format!("ct{}", self.last); if !self.old.contains(name.as_str()) { return name; } } }
    fn mark(&mut self, what: &str, name: &str) -> Id { self.document.thing(Thing::Kept(Kept { what: CHANGE.into(), words: String::new(), file: format!("<text:{what} text:change-id=\"{}\"/>", escaped(name)), stands: Stands::Mark, drawn: None })) }
    /// The marks where words of somebody end and those of another one begin.
    fn turn(&mut self, came: Option<&Hand>, way: Way) -> Vec<Id> {
        let mut marks = Vec::new();
        if self.open.as_ref().map(|(hand, _)| hand) == came { return marks; }
        if let Some((_, name)) = self.open.take() { marks.push(self.mark("change-end", &name)); }
        if let Some(hand) = came {
            let name = self.name();
            marks.push(self.mark("change-start", &name));
            self.regions.push((name.clone(), Change { came: Some(hand.clone()), gone: None }, Vec::new(), way));
            self.of_regions.push(Vec::new());
            self.open = Some((hand.clone(), name));
        }
        marks
    }
    /// Marks that stand between paragraphs.
    fn between(&mut self, marks: Vec<Id>, within: &[Frame], way: Way) {
        for id in marks {
            let mut rich = Rich::default();
            rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..Look::default() });
            self.out.push(Paragraph { kind: Kind::Kept, rich, within: within.to_vec(), ..Paragraph::default() });
            self.ways.push(way);
        }
    }

    /// Paragraphs that stand in one text, `cage` being what holds it.
    fn story(&mut self, range: Range<usize>, way: &dyn Fn(usize) -> Way) {
        let of = self.of;
        let around = self.open.take();
        self.tables = whole(of, range.clone());
        let mut at = range.start;
        while at < range.end {
            let here = &of.paragraphs[at];
            // A table begins: what was put in with it begins before it.
            let before = at.checked_sub(1).filter(|&before| before >= range.start).map(|before| &of.paragraphs[before]);
            let table = here.within.iter().enumerate().find_map(|(depth, frame)| match frame { Frame::Cell(cell) if !before.is_some_and(|before| before.within.get(depth).is_some_and(|other| other.akin(frame))) => Some((depth, self.tables.get(&cell.table).cloned())), _ => None });
            if let Some((depth, hand)) = table { let marks = self.turn(hand.as_ref(), way(at)); self.between(marks, &here.within[..depth], way(at)); }
            if solid(here) {
                let marks = self.turn(None, way(at));
                self.between(marks, &here.within, way(at));
                self.of_text.insert(self.out.len(), at);
                self.out.push(here.clone());
                self.ways.push(way(at));
                at += 1;
                continue;
            }
            // The paragraphs that are one there.
            let (end, own) = one(of, &of.paragraphs[..range.end], at);
            let way = (at..end).map(way).max().unwrap_or(Way::Kept);
            let mut new = Paragraph { rich: Rich::default(), end: 0, ..of.paragraphs[own].clone() };
            if of.paragraphs[at..end].iter().any(|p| p.origin.is_none()) { new.origin = None; }
            let piece = |nth: usize| {
                let p = &of.paragraphs[nth];
                let mut piece = Paragraph { rich: Rich::default(), end: 0, origin: None, ..p.clone() };
                // Its cell is not around it there.
                piece.align = aligned(p);
                piece
            };
            // What is being taken out here.
            let mut away: Option<(usize, Id)> = None;
            let mut ends = Vec::new();
            for nth in at..end {
                let p = &of.paragraphs[nth];
                let last = nth + 1 == end;
                let words = p.rich.spans().map(|(range, look)| (Some((range, look)), look.change)).chain([(None, p.end)]);
                for (words, id) in words {
                    let change = of.change(id);
                    // A comment is not part of what was done around it.
                    if let Some((range, look)) = words.clone().filter(|(_, look)| id == 0 && matches!(of.get(look.object), Some(Thing::Kept(kept)) if kept.what == COMMENT)) { new.rich.push(&p.rich.text[range], look); away = None; continue; }
                    let beside = |rich: &Rich, look: Option<Look>| Look { object: 0, change: 0, said: 0, ..look.or(rich.runs.last().map(|run| run.look)).unwrap_or_default() };
                    if change.is_some_and(|change| change.gone.is_some()) && (words.is_some() || !last) {
                        let region = match away.filter(|(_, other)| *other == id || of.change(*other) == change) {
                            Some((region, _)) => region,
                            None => {
                                let mut marks = self.turn(None, way);
                                let name = self.name();
                                marks.push(self.mark("change", &name));
                                let context = beside(&new.rich, None);
                                for id in marks { new.rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..context }); }
                                self.regions.push((name, change.cloned().unwrap_or_default(), alloc::vec![piece(nth)], way));
                                self.of_regions.push(alloc::vec![nth]);
                                self.regions.len() - 1
                            }
                        };
                        away = Some((region, id));
                        let taken = &mut self.regions[region].2;
                        match words { Some((range, look)) => if let Some(last) = taken.last_mut() { last.rich.push(&p.rich.text[range], Look { change: 0, ..look }); }, None => { taken.push(piece(nth + 1)); self.of_regions[region].push(nth + 1); } }
                        continue;
                    }
                    away = None;
                    let marks = self.turn(change.and_then(|change| change.came.as_ref()), way);
                    let context = beside(&new.rich, words.as_ref().map(|(_, look)| *look));
                    for id in marks { new.rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..context }); }
                    if let Some((range, look)) = words { new.rich.push(&p.rich.text[range], Look { change: 0, ..look }); }
                }
                ends.push((new.rich.text.len(), Some(nth).filter(|nth| *nth != own)));
            }
            if end > at + 1 { self.parts.insert(self.out.len(), ends); }
            self.of_text.insert(self.out.len(), own);
            self.out.push(new);
            self.ways.push(way);
            at = end;
        }
        let marks = self.turn(None, Way::Kept);
        self.between(marks, &[], Way::Kept);
        self.open = around;
    }
}

/// The lists that stand in several places of the file, with the paragraph that each begins with and a name that is not among
/// those `old` ones.
fn beside(out: &[Paragraph], of_text: &BTreeMap<usize, usize>, regions: &[Taken], of_regions: &[Vec<usize>], old: &BTreeSet<&str>) -> BTreeMap<Id, (usize, String)> {
    // The paragraph as the document has it, that of the file, and in which place that is: the first of all is the text.
    let mut firsts: BTreeMap<Id, (usize, usize, usize, bool)> = BTreeMap::new();
    let text = of_text.iter().map(|(&at, &nth)| (nth, at, 0));
    let away = regions.iter().zip(of_regions).enumerate().flat_map(|(place, (one, of))| one.range.clone().zip(of).map(move |(at, &nth)| (nth, at, place + 1)));
    if regions.iter().all(|one| one.range.len() < 2) { return BTreeMap::new(); }
    for (nth, at, place) in text.chain(away) {
        // What was taken out of a cell or a note is alone there.
        for frame in &out[at].within[if place > 0 { caged(&out[at]) } else { 0 }..] {
            let Frame::Item(item) = frame else { continue };
            let first = firsts.entry(item.list).or_insert((nth, at, place, false));
            first.3 |= first.2 != place;
            if nth < first.0 { (first.0, first.1) = (nth, at); }
        }
    }
    let mut names = (1..).map(|nth| format!("ctl{nth}")).filter(|name| !old.contains(name.as_str()));
    firsts.into_iter().filter(|(_, first)| first.3).filter_map(|(id, (_, at, ..))| Some((id, (at, names.next()?)))).collect()
}

/// `groups`: how each block is written; `text`: the file that is there.
pub fn folded(fitted: &Fitted, groups: &[Group], text: &str) -> Folded {
    let of = &fitted.document;
    let document = Document { things: of.things.clone(), last: of.last, containers: of.containers.clone(), originals: of.originals.clone(), paper: of.paper, ..Document::default() };
    let old = ["text:id=\"", "text:id='", "xml:id=\"", "xml:id='"].iter().flat_map(|what| text.match_indices(what).filter_map(|(at, what)| text[at + what.len()..].split(['"', '\'']).next())).filter(|name| name.starts_with("ct")).collect();
    let mut folder = Folder { of, document, out: Vec::with_capacity(of.paragraphs.len()), ways: Vec::new(), regions: Vec::new(), parts: BTreeMap::new(), of_text: BTreeMap::new(), of_regions: Vec::new(), old, last: 0, open: None, tables: BTreeMap::new() };
    let text = |folder: &mut Folder, groups: &[Group]| {
        let mut at = 0;
        while at < groups.len() {
            if groups[at].way == Way::Raw { let range = groups[at].range.clone(); folder.ways.extend(range.clone().map(|_| Way::Raw)); folder.out.extend_from_slice(&of.paragraphs[range]); at += 1; continue; }
            let count = groups[at..].iter().take_while(|group| group.way != Way::Raw).count();
            let run = &groups[at..at + count];
            folder.story(run[0].range.start..run[count - 1].range.end, &|nth| run[run.partition_point(|group| group.range.end <= nth)].way);
            at += count;
        }
    };
    let (own, others) = groups.split_at(groups.iter().take_while(|group| group.range.start < fitted.body).count());
    text(&mut folder, own);
    let body = folder.out.len();
    let [boxes, notes] = [&fitted.boxes, &fitted.notes].map(|all| all.iter().map(|(id, range)| {
        let begins = folder.out.len();
        let raw = of.paragraphs[range.clone()].first().is_some_and(|p| p.origin.is_some_and(|origin| fitted.intact.contains(&origin.block())));
        if raw { folder.ways.extend(range.clone().map(|_| Way::Raw)); folder.out.extend_from_slice(&of.paragraphs[range.clone()]); } else {
            let way = of.paragraphs[..fitted.body].iter().position(|p| p.rich.runs.iter().any(|run| run.look.object == *id)).and_then(|at| groups.iter().find(|group| group.range.contains(&at))).map_or(Way::Kept, |group| group.way);
            folder.story(range.clone(), &|_| way);
        }
        (*id, begins..folder.out.len())
    }).collect::<BTreeMap<Id, Range<usize>>>());
    // The heads and feet of pages after them, and how many things were done before each.
    let mut before = [0; 6];
    let ends: [Range<usize>; 6] = core::array::from_fn(|nth| {
        let (begins, range) = (folder.out.len(), &fitted.ends[nth]);
        before[nth] = folder.regions.len();
        let own: Vec<Group> = others.iter().filter(|group| range.contains(&group.range.start)).cloned().collect();
        text(&mut folder, &own);
        begins..folder.out.len()
    });
    let Folder { mut document, mut out, ways, regions, of_text, of_regions, parts, old, .. } = folder;
    let regions = regions.into_iter().enumerate().map(|(nth, (name, change, mut paragraphs, way))| {
        // Words of one paragraph are no item and begin no page.
        if let [one] = &mut paragraphs[..] { let (quote, cage) = (one.within.last().copied().filter(|frame| matches!(frame, Frame::Quote(_))), caged(one)); one.within.truncate(cage); one.within.extend(quote); (one.page, one.own) = (Opens::default(), crate::styles::Says { bold: one.own.bold, italic: one.own.italic, ..Default::default() }); }
        // Something between two of them, so that none goes on in another one.
        out.push(Paragraph::default());
        let begins = out.len();
        out.append(&mut paragraphs);
        Taken { name, change, range: begins..out.len(), way, end: before.iter().rposition(|before| *before <= nth) }
    }).collect::<Vec<Taken>>();
    let lists = beside(&out, &of_text, &regions, &of_regions, &old);
    document.paragraphs = out;
    let away = regions.iter().zip(&of_regions).flat_map(|(one, of)| one.range.clone().zip(of.iter().copied()));
    let away: Vec<(usize, usize)> = away.collect();
    let words = regions.iter().filter(|one| one.range.len() == 1).map(|one| one.range.start).collect::<BTreeSet<usize>>();
    let parts = parts.into_iter().map(|(at, parts)| (at, parts.into_iter().map(|(end, nth)| (end, away.iter().find(|(at, of)| Some(*of) == nth && !words.contains(at)).map(|(at, _)| *at))).collect())).collect();
    let was = of_text.iter().map(|(&at, &nth)| (at, nth)).chain(away).collect();
    let of = Fitted { document, told: Vec::new(), to: fitted.to, left: Left::new(), intact: fitted.intact.clone(), refers: fitted.refers.clone(), body, notes, boxes, looks: fitted.looks.clone(), sections: Default::default(), ends, lists: fitted.lists.clone(), stands: fitted.stands.clone() };
    let mut groups = super::writing::groups(&of, true);
    for group in &mut groups { group.way = ways[group.range.clone()].iter().copied().max().unwrap_or(Way::Kept); }
    Folded { of, groups, regions, lists, was, words, parts }
}
