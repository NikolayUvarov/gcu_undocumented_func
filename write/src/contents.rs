//! A list of contents (258-APP-0366): a paragraph whose words are its title, with a line below it for each heading of the text down
//! to a level. The lines are made from the headings wherever they are shown, and nothing of them is kept, so they are never old. No
//! system calls: tested on the host by tests/write_contents.rs.
use crate::doc::*;
use crate::ends::Folio;
use crate::refers;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// Headings down to this level are in a new one.
pub const USUAL: u8 = 3;
/// How much farther in the lines of the next level stand, and how far before the pages' numbers their words end, in tenths of a
/// millimetre: so a number that is known later parts no line otherwise. The room below a line is in 20ths of a point.
pub const STEP: i32 = 39;
pub const APART: i32 = 100;
pub const BELOW: i32 = 60;

/// A heading of the text: where it is, its level, its number and its words on one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head { pub paragraph: usize, pub level: u8, pub number: String, pub words: String }
impl Head {
    /// Whether a list has the same line for both.
    pub fn like(&self, other: &Head) -> bool { self.level == other.level && self.number == other.number && self.words == other.words }
    /// The words of its line.
    pub fn line(&self) -> String { crate::headings::before(&self.number, &self.words) }
}

/// Down to which level the list of a paragraph has the headings; where none can stand it has no list.
pub fn levels(paragraph: &Paragraph) -> Option<u8> { match paragraph.kind { Kind::Contents(levels) if allowed(&paragraph.within) => Some(levels.clamp(1, 6)), _ => None } }
/// Where one can stand: in the text, a quote or an item.
pub fn allowed(within: &[Frame]) -> bool { !within.iter().any(|frame| frame.cages()) }

// The words of a heading that its line has.
fn words(document: &Document, paragraph: &Paragraph) -> String {
    refers::said(document, paragraph, 0..paragraph.rich.text.len(), true)
}

/// The headings of a document that a list can have.
pub fn heads(document: &Document) -> Vec<Head> {
    let mut numbers = crate::headings::numbers(document);
    document.paragraphs.iter().enumerate().filter_map(|(nth, p)| {
        let Kind::Heading(level) = p.kind else { return None };
        if p.within.iter().any(|frame| matches!(frame, Frame::Note(_) | Frame::Box(_) | Frame::End(_))) { return None; }
        Some(Head { paragraph: nth, level: level.clamp(1, 6), number: numbers.remove(&nth).unwrap_or_default(), words: words(document, p) }).filter(|head| !head.words.is_empty())
    }).collect()
}

/// The level of what is no line of a list: something else whose page a reference says.
const ASIDE: u8 = 7;

/// The lists of a document and what they are made of; no headings are gathered where there is no list. `named`: by their names the
/// paragraphs whose pages references say, as they stand among the headings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents { pub places: Vec<usize>, pub heads: Vec<Head>, pub named: BTreeMap<String, usize> }
impl Contents {
    pub fn new(document: &Document) -> Self {
        let places: Vec<usize> = document.paragraphs.iter().enumerate().filter(|(_, p)| levels(p).is_some()).map(|(nth, _)| nth).collect();
        let mut heads = if places.is_empty() { Vec::new() } else { heads(document) };
        let mut named = BTreeMap::new();
        if document.things.iter().any(|thing| matches!(thing, Thing::Refer { by: By::Page, .. })) {
            let wanted = refers::paged(document);
            let there: Vec<(String, usize)> = refers::places(document).into_iter().filter(|(name, _)| wanted.contains(name)).map(|(name, nth)| (name.into(), nth)).collect();
            for (_, nth) in &there { if let Err(at) = heads.binary_search_by_key(nth, |head| head.paragraph) { heads.insert(at, Head { paragraph: *nth, level: ASIDE, number: String::new(), words: words(document, &document.paragraphs[*nth]) }); } }
            for (name, nth) in there { if let Ok(at) = heads.binary_search_by_key(&nth, |head| head.paragraph) { named.insert(name, at); } }
        }
        Self { places, heads, named }
    }
    pub fn any(&self) -> bool { !self.places.is_empty() }
    /// Whether some pages are to be known.
    pub fn paged(&self) -> bool { self.any() || !self.named.is_empty() }
    /// Whether lists made of these headings have the same lines.
    pub fn same(&self, other: &Contents) -> bool { self.heads.len() == other.heads.len() && self.heads.iter().zip(&other.heads).all(|(a, b)| a.like(b)) }
    /// The next line of a list from this heading on: which of the headings it is of.
    pub fn next(&self, from: usize, levels: u8) -> Option<usize> { (from..self.heads.len()).find(|&nth| self.heads[nth].level <= levels) }
    /// The heading a paragraph is, by its place among them.
    pub fn of(&self, paragraph: usize) -> Option<usize> { self.heads.binary_search_by_key(&paragraph, |head| head.paragraph).ok() }

    /// The pages of the headings after some change, as far as they are the same ones: those before it and after it, and those within
    /// it if there are as many as before.
    pub fn follow<T: Copy + Default>(&self, old: &Contents, pages: &[T]) -> Rc<[T]> {
        let (new, old) = (&self.heads, &old.heads);
        let first = new.iter().zip(old).take_while(|(a, b)| a.like(b)).count();
        let last = new[first..].iter().rev().zip(old[first..].iter().rev()).take_while(|(a, b)| a.like(b)).count();
        let page = |nth: usize| pages.get(nth).copied().unwrap_or_default();
        (0..new.len()).map(|nth| if nth < first || new.len() == old.len() { page(nth) } else if nth >= new.len() - last { page(nth + old.len() - new.len()) } else { T::default() }).collect()
    }
}

/// Finds the number of the page that each heading of a document begins on; nothing if that is not known.
pub type Paged<'a> = &'a dyn Fn(&Document) -> Vec<Option<Folio>>;

/// The headings down to each level as one number: a list of a file is old once that is another one.
pub type Sums = [u64; 6];
pub fn sums(heads: &[Head]) -> Sums {
    let mut all = [0xcbf2_9ce4_8422_2325u64; 6];
    for head in heads {
        for sum in &mut all[usize::from(head.level) - 1..] { for b in head.line().bytes().chain([0, head.level]) { *sum = (*sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3); } }
    }
    all
}
/// What the headings of a document that was just read are, if it has a list, or says on which page something is.
pub fn read(document: &Document) -> Sums { if document.things.iter().any(|thing| matches!(thing, Thing::Refer { by: By::Page, .. })) || document.paragraphs.iter().any(|p| levels(p).is_some()) { sums(&heads(document)) } else { Sums::default() } }

/// For a file whose tables, notes, heads and feet have no such lists: their titles stay as paragraphs.
pub fn without(paragraphs: &mut [Paragraph], left: &mut Left) {
    for paragraph in paragraphs.iter_mut().filter(|p| matches!(p.kind, Kind::Contents(_)) && levels(p).is_none()) {
        (paragraph.kind, paragraph.origin) = (Kind::Body, None);
        leave(left, "lists of contents where there can be none, of which the titles stay");
    }
}

/// What a new list is called: as the text's own tongue has it, if that is known here by its letters.
pub fn named(document: &Document) -> &'static str { if cyrillic(document) { "Содержание" } else { "Contents" } }
/// Whether most letters of a text are Cyrillic.
pub fn cyrillic(document: &Document) -> bool {
    let (mut all, mut cyrillic) = (0usize, 0usize);
    for c in document.paragraphs.iter().filter(|p| !p.raw()).flat_map(|p| p.text().chars()).filter(|c| c.is_alphabetic()).take(20_000) { all += 1; cyrillic += usize::from(('А'..='я').contains(&c)); }
    cyrillic * 2 > all
}
