//! The heads and feet of pages (258-APP-0362): paragraphs that stand in the margins above and below the text of each page. The
//! first page and those of even numbers may have their own. No system calls: tested on the host by tests/write_ends.rs.
use crate::doc::*;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::Range;

/// The pages that a head or a foot is of: all that have none of their own, the first one, those of even numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum On { #[default] All, First, Even }

/// A head, or a foot, and the pages it is of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct End { pub foot: bool, pub on: On }

/// In the order they stand in a document that is made here.
pub const ENDS: [End; 6] = [
    End { foot: false, on: On::All }, End { foot: true, on: On::All },
    End { foot: false, on: On::First }, End { foot: true, on: On::First },
    End { foot: false, on: On::Even }, End { foot: true, on: On::Even },
];
const NAMES: [&str; 6] = ["page-head", "page-foot", "first-page-head", "first-page-foot", "even-page-head", "even-page-foot"];
const TOLD: [&str; 6] = ["the head of the pages", "the foot of the pages", "the head of the first page", "the foot of the first page", "the head of even pages", "the foot of even pages"];
const SIGNS: [&str; 6] = ["[Head] ", "[Foot] ", "[Head, first page] ", "[Foot, first page] ", "[Head, even pages] ", "[Foot, even pages] "];

impl End {
    pub fn nth(self) -> usize { self.on as usize * 2 + usize::from(self.foot) }
    /// What it is called in a file of `write`'s own format.
    pub fn name(self) -> &'static str { NAMES[self.nth()] }
    pub fn named(name: &str) -> Option<End> { NAMES.iter().position(|other| *other == name).map(|nth| ENDS[nth]) }
    /// What it is, for people.
    pub fn told(self) -> &'static str { TOLD[self.nth()] }
    /// What stands before it in a view that has no pages.
    pub fn sign(self) -> &'static str { SIGNS[self.nth()] }
}

/// What the page's number and how many pages there are stand for in a text that is no page.
pub fn sign(count: Count) -> &'static str { match count { Count::Page => "[page]", Count::Pages => "[pages]" } }

/// The head or the foot a paragraph stands in.
pub fn of(paragraph: &Paragraph) -> Option<End> { match paragraph.within.first() { Some(Frame::End(end)) => Some(*end), _ => None } }

/// Whether there are heads and feet and no paragraph of the text.
pub fn alone(paragraphs: &[Paragraph]) -> bool { !paragraphs.iter().any(|p| of(p).is_none() && p.kind != Kind::Matter) && paragraphs.iter().any(|p| of(p).is_some()) }
/// A document has a paragraph besides those of its heads and feet.
pub fn bodied(paragraphs: &mut Vec<Paragraph>) {
    if !paragraphs.is_empty() && !alone(paragraphs) { return; }
    let at = usize::from(paragraphs.first().is_some_and(|p| p.kind == Kind::Matter));
    paragraphs.insert(at, Paragraph::default());
}
/// The last paragraph of the text itself.
pub fn last(paragraphs: &[Paragraph]) -> usize { paragraphs.iter().rposition(|p| of(p).is_none()).unwrap_or(0) }

// What only pages tell.
fn paged(document: &Document, id: Id) -> bool { matches!(document.get(id), Some(Thing::Count(_) | Thing::Refer { by: By::Page, .. })) }

/// The document without its heads and feet and without what is counted of pages, for what has no place for them; none if it
/// has none of these.
pub fn without(document: &Document, left: &mut Left) -> Option<Document> {
    let counts = |p: &Paragraph| p.rich.runs.iter().any(|run| paged(document, run.look.object));
    let (ends, numbers) = (document.paragraphs.iter().any(|p| of(p).is_some()), document.paragraphs.iter().any(|p| of(p).is_none() && counts(p)));
    if ends { leave(left, "the heads and feet of pages"); }
    if numbers { leave(left, "the numbers of pages among the words"); }
    if !ends && !numbers { return None; }
    let mut other = document.clone();
    other.paragraphs.retain(|p| of(p).is_none());
    for paragraph in &mut other.paragraphs {
        if !counts(paragraph) { continue; }
        let mut rich = Rich::default();
        for (range, look) in paragraph.rich.spans() { if !paged(document, look.object) { rich.push(&paragraph.rich.text[range], look); } }
        (paragraph.rich, paragraph.origin) = (rich, None);
    }
    bodied(&mut other.paragraphs);
    Some(other)
}

/// The paragraphs of a head or a foot again, as those of another one that has none.
pub fn copy(document: &mut Document, from: End, to: End) {
    let mut numbers: BTreeMap<Id, Id> = BTreeMap::new();
    let mut other = |id: &mut Id, last: &mut Id| *id = *numbers.entry(*id).or_insert_with(|| { *last += 1; *last });
    let mut own: Vec<Paragraph> = document.paragraphs.iter().filter(|p| of(p) == Some(from)).cloned().collect();
    for paragraph in &mut own {
        paragraph.origin = None;
        for frame in &mut paragraph.within {
            match frame { Frame::End(end) => *end = to, Frame::Quote(id) => other(id, &mut document.last), Frame::Item(item) => { other(&mut item.list, &mut document.last); other(&mut item.item, &mut document.last); } Frame::Cell(cell) => other(&mut cell.table, &mut document.last), Frame::Note(_) | Frame::Box(_) => {} }
        }
    }
    for (old, new) in numbers { if let Some(said) = document.containers.get(&old).cloned() { document.containers.insert(new, said); } }
    document.paragraphs.extend(own);
}

/// The paragraphs of each head and foot, in the order of `ENDS`; none: the document has no such.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ends { ranges: [Range<usize>; 6], /** The page's number is said in one of them. */ pub numbers: bool, /** How many pages there are is said, in one of them or in the text. */ pub counts: bool, /** The text says one of the two. */ pub within: bool }

impl Ends {
    pub fn new(document: &Document) -> Self {
        let (mut ends, mut at) = (Self::default(), 0);
        let all = &document.paragraphs;
        while at < all.len() {
            let Some(end) = of(&all[at]) else { at += 1; continue };
            let to = at + all[at..].iter().take_while(|p| of(p) == Some(end)).count();
            let own = &mut ends.ranges[end.nth()];
            if own.start == own.end { *own = at..to; }
            at = to;
        }
        let has = |count: Count| ends.ranges.iter().flat_map(|range| &all[range.clone()]).flat_map(|p| &p.rich.runs).any(|run| document.get(run.look.object) == Some(&Thing::Count(count)));
        (ends.numbers, ends.counts) = (has(Count::Page), has(Count::Pages));
        if document.things.iter().any(|thing| matches!(thing, Thing::Count(_))) {
            for count in all.iter().filter(|p| of(p).is_none()).flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Count(count)) => Some(*count), _ => None }) {
                ends.within = true;
                ends.counts |= count == Count::Pages;
            }
        }
        ends
    }
    pub fn get(&self, end: End) -> Option<Range<usize>> { Some(self.ranges[end.nth()].clone()).filter(|range| range.start < range.end) }
    pub fn any(&self) -> bool { self.ranges.iter().any(|range| range.start < range.end) }
    /// Whether there is any of a page: `First` and `Even`.
    pub fn has(&self, on: On) -> bool { ENDS.iter().any(|end| end.on == on && self.get(*end).is_some()) }
    /// Which head or foot a page has by its number from 1 on; one whose number is not known yet has that of all pages.
    pub fn on(&self, page: Option<usize>, foot: bool) -> Option<End> {
        let own = |on: On| Some(End { foot, on }).filter(|end| self.get(*end).is_some());
        let first = if page == Some(1) { own(On::First) } else { None };
        first.or_else(|| if page.is_some_and(|page| page % 2 == 0) { own(On::Even) } else { None }).or_else(|| own(On::All))
    }
    /// Whether some of these paragraphs are in one.
    pub fn meets(&self, other: &Range<usize>) -> bool { self.ranges.iter().any(|range| range.start < range.end && range.start <= other.end && other.start <= range.end) }
}
