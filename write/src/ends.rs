//! The heads and feet of pages (258-APP-0362): paragraphs that stand in the margins above and below the text of each page. The
//! first page and those of even numbers may have their own, and so may the sections of a `.docx` file (000-APP-0419). No system calls:
//! tested on the host by tests/write_ends.rs.
use crate::doc::*;
use crate::paper::Paper;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::numbers::Form;

/// The pages that a head or a foot is of: all that have none of their own, the first one, those of even numbers; or those of some
/// sections of its file, and which of these heads and feet it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum On { #[default] All, First, Even, Other(u16) }

/// A head, or a foot, and the pages it is of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct End { pub foot: bool, pub on: On }

/// So many of other sections there are at the most.
pub const OTHERS: u16 = 256;
/// In the order they stand in a document that is made here, before those of other sections.
pub const ENDS: [End; 6] = [
    End { foot: false, on: On::All }, End { foot: true, on: On::All },
    End { foot: false, on: On::First }, End { foot: true, on: On::First },
    End { foot: false, on: On::Even }, End { foot: true, on: On::Even },
];
const NAMES: [&str; 6] = ["page-head", "page-foot", "first-page-head", "first-page-foot", "even-page-head", "even-page-foot"];
const TOLD: [&str; 6] = ["the head of the pages", "the foot of the pages", "the head of the first page", "the foot of the first page", "the head of even pages", "the foot of even pages"];
const SIGNS: [&str; 6] = ["[Head] ", "[Foot] ", "[Head, first page] ", "[Foot, first page] ", "[Head, even pages] ", "[Foot, even pages] "];

impl End {
    /// A number of its own.
    pub fn nth(self) -> usize { usize::from(self.foot) + 2 * match self.on { On::All => 0, On::First => 1, On::Even => 2, On::Other(one) => 3 + usize::from(one) } }
    pub fn of(nth: usize) -> Option<End> { ENDS.get(nth).copied().or_else(|| Some(End { foot: nth % 2 > 0, on: On::Other((nth / 2).checked_sub(3).filter(|one| *one < usize::from(OTHERS))? as u16) })) }
    /// Whether it is of some sections of a file alone.
    pub fn other(self) -> bool { matches!(self.on, On::Other(_)) }
    /// What it is called in a file of `write`'s own format, which has none of other sections.
    pub fn name(self) -> &'static str { NAMES[self.nth() % NAMES.len()] }
    pub fn named(name: &str) -> Option<End> { NAMES.iter().position(|other| *other == name).map(|nth| ENDS[nth]) }
    /// What it is, for people.
    pub fn told(self) -> &'static str { TOLD.get(self.nth()).copied().unwrap_or(if self.foot { "the foot of some pages" } else { "the head of some pages" }) }
    /// What stands before it in a view that has no pages.
    pub fn sign(self) -> &'static str { SIGNS.get(self.nth()).copied().unwrap_or(if self.foot { "[Foot, some pages] " } else { "[Head, some pages] " }) }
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

/// Whether a paragraph is in a head or a foot that only other sections of its file have.
pub fn others(paragraph: &Paragraph) -> bool { of(paragraph).is_some_and(End::other) }
/// A text without these, for what has one kind of them.
pub fn common(paragraphs: &mut Vec<Paragraph>) { paragraphs.retain(|p| !others(p)); }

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

/// What stands on pages in the place of a head or a foot: what all pages have there, nothing, or what is in a part of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Shown { #[default] Same, Blank, Part(String) }
impl Shown { pub fn part(&self) -> Option<&String> { match self { Shown::Part(name) => Some(name), _ => None } } }

/// What a `.docx` file says of its heads and feet (000-APP-0419): the parts that its sections name, by the names of the relations; what
/// the pages have of the section that stands for the text, in the order of `ENDS`, and which section that is; the other parts, which of
/// them are feet, and on which paper each is; where in the source each section is; and whether pages of even numbers have their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Headed { pub leads: BTreeMap<String, String>, pub shown: [Shown; 6], pub main: usize, pub others: Vec<(String, bool)>, pub papers: Vec<Paper>, pub sections: Vec<Range<usize>>, pub even: bool }
impl Headed {
    /// The head or the foot that one of the others is here.
    pub fn other(&self, nth: usize) -> End { End { foot: self.others[nth].1, on: On::Other(nth as u16) } }
}

/// A number of a page, as it is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Folio { pub number: u32, pub form: Form }
impl core::fmt::Display for Folio { fn fmt(&self, to: &mut core::fmt::Formatter) -> core::fmt::Result { to.write_str(&self.form.write(self.number)) } }
impl Folio { pub fn of(number: usize) -> Self { Self { number: number as u32, form: Form::Decimal } } }

/// The number of a section's first page: the one after that of the page before, this one, or the next one that is even or odd.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Start { #[default] On, At(u32), Even, Odd }

/// A section of a file, from a paragraph on: the heads and the feet of its pages in the order of `ENDS`, whether its first page has its
/// own, and how its pages are numbered, and how the numbers are written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section { pub first: usize, pub has: [Option<End>; 6], pub title: bool, pub start: Start, pub form: Form }

/// Where a page stands: in which section the text at its top is, whether it is the first page of that, and its number, if that is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stands { pub section: usize, pub first: bool, pub number: Option<u32> }

/// The paragraphs of each head and foot, in the order of `ENDS`; none: the document has no such. `sections`: those of its file, if its
/// pages go by them; `even`: pages of even numbers have their own in these.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ends { ranges: [Range<usize>; 6], others: BTreeMap<End, Range<usize>>, pub sections: Vec<Section>, pub even: bool, /** The page's number is said in one of them. */ pub numbers: bool, /** How many pages there are is said, in one of them or in the text. */ pub counts: bool, /** The text says one of the two. */ pub within: bool }

impl Ends {
    pub fn new(document: &Document) -> Self {
        let (mut ends, mut at) = (Self::default(), 0);
        let all = &document.paragraphs;
        while at < all.len() {
            let Some(end) = of(&all[at]) else { at += 1; continue };
            let to = at + all[at..].iter().take_while(|p| of(p) == Some(end)).count();
            let own = match ends.ranges.get_mut(end.nth()) { Some(own) => own, None => ends.others.entry(end).or_default() };
            if own.start == own.end { *own = at..to; }
            at = to;
        }
        let has = |count: Count| ends.ranges.iter().chain(ends.others.values()).flat_map(|range| &all[range.clone()]).flat_map(|p| &p.rich.runs).any(|run| document.get(run.look.object) == Some(&Thing::Count(count)));
        (ends.numbers, ends.counts) = (has(Count::Page), has(Count::Pages));
        if document.things.iter().any(|thing| matches!(thing, Thing::Count(_))) {
            for count in all.iter().filter(|p| of(p).is_none()).flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Count(count)) => Some(*count), _ => None }) {
                ends.within = true;
                ends.counts |= count == Count::Pages;
            }
        }
        ends
    }
    pub fn get(&self, end: End) -> Option<Range<usize>> { self.ranges.get(end.nth()).or_else(|| self.others.get(&end)).cloned().filter(|range| range.start < range.end) }
    pub fn any(&self) -> bool { self.ranges.iter().chain(self.others.values()).any(|range| range.start < range.end) }
    /// Whether there is any of a page: `First` and `Even`.
    pub fn has(&self, on: On) -> bool { ENDS.iter().any(|end| end.on == on && self.get(*end).is_some()) }
    /// Which head or foot a page has; one whose number is not known yet has that of all pages.
    pub fn on(&self, page: &Stands, foot: bool) -> Option<End> {
        let even = page.number.is_some_and(|number| number % 2 == 0);
        if let Some(section) = self.sections.get(page.section) {
            let on = if page.first && section.title { 2 } else if even && self.even { 4 } else { 0 };
            return section.has[on + usize::from(foot)].filter(|end| self.get(*end).is_some());
        }
        self.usual(page, foot)
    }
    // The same where all pages have one kind of them but the first of the document and the even ones.
    fn usual(&self, page: &Stands, foot: bool) -> Option<End> {
        let even = page.number.is_some_and(|number| number % 2 == 0);
        let own = |on: On| Some(End { foot, on }).filter(|end| self.get(*end).is_some());
        let first = if page.first { own(On::First) } else { None };
        first.or_else(|| if even { own(On::Even) } else { None }).or_else(|| own(On::All))
    }
    /// Whether all pages keep what they have in a file that knows no sections. How many pages the first section has is not known here.
    pub fn alike(&self) -> bool {
        (0..self.sections.len()).all(|section| [(true, 1), (false, 2), (false, 3)].into_iter().all(|(first, number)| [false, true].into_iter().all(|foot| {
            let page = Stands { section, first, number: Some(number) };
            self.on(&page, foot) == self.usual(&Stands { first: first && section == 0, ..page }, foot)
        })))
    }
    /// The section a paragraph of the text is in.
    pub fn section(&self, paragraph: usize) -> usize { self.sections.partition_point(|section| section.first <= paragraph).max(1) - 1 }
    /// All that pages from one paragraph up to another can have.
    pub fn of(&self, part: Range<usize>) -> BTreeSet<End> {
        if self.sections.is_empty() { return ENDS.into_iter().filter(|end| self.get(*end).is_some()).collect(); }
        self.sections[self.section(part.start)..=self.section(part.end.max(part.start + 1) - 1)].iter().flat_map(|section| section.has.iter().enumerate().filter(|(nth, _)| match nth / 2 { 0 => true, 1 => section.title, _ => self.even }).filter_map(|(_, end)| *end)).filter(|end| self.get(*end).is_some()).collect()
    }
    /// The first paragraph of each section whose pages have it.
    pub fn homes(&self, end: End) -> Vec<usize> { self.sections.iter().filter(|section| section.has.iter().enumerate().any(|(nth, own)| *own == Some(end) && match nth / 2 { 0 => true, 1 => section.title, _ => self.even })).map(|section| section.first).collect() }
    /// Whether some of these paragraphs are in one.
    pub fn meets(&self, other: &Range<usize>) -> bool { self.ranges.iter().chain(self.others.values()).any(|range| range.start < range.end && range.start <= other.end && other.start <= range.end) }
}
