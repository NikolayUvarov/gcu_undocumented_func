//! A document as pages of paper (258-APP-0343): its paragraphs as lines of a width, set in fonts; what they stand in beside
//! them; and lines put on pages with their notes at the foot. Lengths are in parts of a point, whatever they are shown on, so
//! that a page is the same on a screen and on paper. No system calls: tested on the host by tests/write_pdf_host.rs.
pub mod around;
pub mod columns;
pub mod figures;
pub mod flow;
pub mod margins;
pub mod paging;
pub mod table;
pub mod tabs;
pub mod text;

use crate::boxes::{self, Called};
use crate::changes::Hands;
use crate::doc::*;
use crate::docx;
use crate::containers::Numbers;
use crate::contents::Contents;
use crate::ends::{self, Ends, Folio};
use crate::figure::Inside;
use crate::paper::Paper;
use crate::sheets;
use crate::styles::{allowed, Font, Line, Manner, Styles, BODY};
use crate::usual::{self, Around};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::ops::Range;
use mind::faces::{Face, Fonts, Way, PIXEL};
use columns::{bands, Band};
use margins::{Rooms, Shows};
use mind::hyphen::Hyphens;

/// The parts of a point, of which 72 are an inch. A letter's size is told in 16ths of a point, which is a pixel of `faces`.
pub const POINT: i32 = crate::figure::POINT;
const _: () = assert!(POINT == 16 * PIXEL);

/// A sheet of paper and its margins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet { pub width: i32, pub height: i32, pub left: i32, pub right: i32, pub top: i32, pub bottom: i32, /** How far the head and the foot are from the edges. */ pub ends: [i32; 2] }

/// 20ths of a point, as Word's files have them.
pub const fn twips(n: i32) -> i32 { (n as i64 * POINT as i64 / 20) as i32 }
/// Tenths of a millimetre.
pub const fn long(tenths: i32) -> i32 { (tenths as i64 * 72 * POINT as i64 / 254) as i32 }

impl Default for Sheet { fn default() -> Self { Self::of(&Paper::default()) } }

impl Sheet {
    pub fn of(paper: &Paper) -> Self {
        let length = |tenths: u16| long(tenths.into());
        let [top, right, bottom, left] = paper.margins.map(length);
        Self { width: length(paper.wide), height: length(paper.high), left, right, top, bottom, ends: paper.ends.map(length) }
    }
    /// The room of the text.
    pub fn wide(&self) -> i32 { (self.width - self.left - self.right).max(POINT * 36) }
    pub fn high(&self) -> i32 { (self.height - self.top - self.bottom).max(POINT * 36) }
    /// Where the line of a page's number is, in the middle of the margin below; none on a margin with no room for it.
    pub fn number(&self) -> Option<i32> { (self.bottom >= POINT * i32::from(NUMBER) / 8).then_some(self.height - self.bottom / 2) }
}

pub const INK: u32 = 0;
/// How bright a colour is, 0 to 255.
pub fn bright(colour: u32) -> u32 { ((colour >> 16 & 255) * 299 + (colour >> 8 & 255) * 587 + (colour & 255) * 114) / 1000 }
/// The colour of words on the ground of a cell: those that say none are white where it is dark.
pub fn readable(ink: u32, ground: Option<u32>) -> u32 { if ink == INK && ground.is_some_and(|ground| { let [_, r, g, b] = ground.to_be_bytes(); crate::walls::dark([r, g, b]) }) { 0xFF_FFFF } else { ink } }
pub const LINK: u32 = 0x05_63C1;
/// Behind a program's text and a table's head, and the bar beside a quote and the lines of a table.
pub const SHADE: u32 = 0xF2_F2F2;
pub const BAR: u32 = 0xA0_A0A0;
/// The size of a page's number.
pub const NUMBER: u16 = 9 * 16;

/// How a paragraph is set: the size of its letters (16ths of a point), its face and ink, the room above and below, how far
/// its lines go up and down from where the letters stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style { pub size: u16, /** How much farther apart its letters are than their font has them. */ pub apart: i32, pub face: Face, pub ink: u32, pub before: i32, pub after: i32, pub up: i32, pub down: i32, /** The same for other letters: how high a line is told to be, and what its face is made of. */ line: Line, small: bool, bold: bool, italic: bool, /** What all its words are beside that: underlined, in capitals or in small ones. */ pub marks: Marks, pub align: Align, pub page: bool }

impl Style {
    /// Of a paragraph; what it says itself is so in a note too.
    pub fn of(styles: &Styles, paragraph: &Paragraph, small: bool) -> Self {
        let (own, manner) = (allowed(paragraph, paragraph.own), styles.manner(paragraph));
        let mut style = Self::made(&manner, small, small && own.size.is_none(), small && own.line.is_none());
        let aside = usual::around(paragraph) == Around::Aside;
        if let Some(above) = own.above.or(aside.then_some(0)) { style.before = twips(above.into()); }
        if let Some(below) = own.below.or(aside.then_some(0)) { style.after = twips(below.into()); }
        style
    }
    // `small`: in a note, where the letters are smaller, and lines of a height of their own lower.
    fn made(manner: &Manner, small: bool, fine: bool, low: bool) -> Self {
        let size = noted(i32::from(manner.size) * 4 / 5, fine).max(1);
        let face = face(manner.font, manner.bold, manner.italic);
        let (before, after) = (twips(manner.above.into()), twips(manner.below.into()));
        let [up, down] = tall(manner.font == Font::Sans, size, manner.line, low);
        let ink = manner.colour.map_or(INK, |[r, g, b]| u32::from_be_bytes([0, r, g, b]));
        Self { size: size as u16, apart: twips(manner.apart.into()), line: manner.line, small: low, bold: manner.bold, italic: manner.italic, marks: manner.marks() & !(STRONG | EMPHASIS), face, ink, before: if small { before / 2 } else { before }, after: if small { after / 4 } else { after }, up, down, align: manner.align, page: manner.page }
    }
    /// The body's, which signs before items and notes are set in.
    pub fn body(document: &Document) -> Self { Self::made(&document.styles.of(BODY), false, false, false) }
    pub fn way(&self) -> Way { Way { face: self.face, size: self.size, ..Way::default() } }
    /// How letters of another font look here.
    pub fn face_of(&self, font: Font) -> Face { face(font, self.bold, self.italic) }
    /// How far a line goes up and down for letters that look otherwise.
    pub fn tall(&self, way: Way) -> [i32; 2] { tall(way.face as u8 >= Face::Sans as u8, way.size.into(), self.line, self.small) }
}

/// What is smaller in a note.
fn noted(n: i32, small: bool) -> i32 { if small { n * 9 / 11 } else { n } }
fn face(font: Font, bold: bool, italic: bool) -> Face {
    let face = match font { Font::Serif => Face::Plain, Font::Sans => Face::Sans, Font::Mono => Face::Mono };
    let face = if bold { face.bold() } else { face };
    if italic { face.slanted() } else { face }
}
fn tall(sans: bool, size: i32, line: Line, small: bool) -> [i32; 2] {
    // A line of 100 % is 1.15 of the size, as in the fonts of other programs: PT Serif's own is higher, and needs 120.
    let (own, whole) = if sans { ([1013, 229], 108_000) } else { ([1064, 311], 120_000) };
    let em = i64::from(size * PIXEL);
    let of = |hundredths: u16| [0, 1].map(|nth| (em * own[nth] * i64::from(hundredths) / whole) as i32);
    match line {
        Line::Part(hundredths) => of(hundredths),
        // What it is higher than its letters need is above them.
        Line::Least(high) => { let [up, down] = of(100); [up.max(noted(twips(high.into()), small) - down), down] }
        Line::Exact(high) => { let high = noted(twips(high.into()), small); [high * 4 / 5, high - high * 4 / 5] }
    }
}

/// How far a line of letters of a size goes up and down from where they stand: PT Serif's own measures, and a little more.
/// What lies behind words is as high as that, whatever their line is.
pub fn lead(size: u16) -> (i32, i32) { let em = size as i32 * PIXEL; (em * 1064 / 1000, em * 311 / 1000) }

/// How large a picture is, by the address the document has.
pub type Size<'a> = &'a dyn Fn(&str) -> Option<(u32, u32)>;

/// The number of each note that is named, and its paragraphs.
pub type Notes = BTreeMap<Id, (u32, Range<usize>)>;
/// The boxes that pages show.
pub type Boxes = BTreeMap<Id, Called>;

/// What of a document is known before it is set. It is made once for each change of the document.
#[derive(Clone)]
pub struct Known { pub numbers: Rc<Numbers>, pub notes: Rc<Notes>, pub boxes: Rc<Boxes>, pub hyphens: Rc<Hyphens>, /** Who changed something. */ pub hands: Rc<Hands>, pub ends: Rc<Ends>, pub contents: Rc<Contents>, /** The number of the page each of those headings begins on, as far as that is known. */ pub leads: Rc<[Option<Folio>]>, /** Its sheets, whose rooms the one who sets the document finds out with its fonts. */ pub parts: Rc<[Part]>, /** What of its text stands in which columns. */ pub bands: Rc<[Band]>, pub inner: Rc<[Within]> }

/// A document that words in figures are of, and what of it is known; `thing` and `nth`: the first of these words, by its figure and its place
/// among what stands in that.
#[derive(Clone)]
pub struct Within { pub of: Rc<Document>, pub known: Known, thing: usize, nth: usize }
/// Those of a document; `before`: those that were known.
fn within(document: &Document, before: &[Within], hyphens: &Rc<Hyphens>) -> Rc<[Within]> {
    let mut all: Vec<Within> = Vec::new();
    for (thing, one) in document.things.iter().enumerate() {
        let Thing::Kept(Kept { drawn: Some(figure), .. }) = one else { continue };
        for (nth, own) in figure.inner.iter().enumerate() {
            let Inside::Words(words) = &own.what else { continue };
            let same = |other: &&Within| Rc::ptr_eq(&other.of, &words.of);
            if all.iter().any(|other| same(&other)) { continue; }
            let known = before.iter().find(same).map_or_else(|| Known::with(&words.of, hyphens.clone()), |other| other.known.clone());
            all.push(Within { of: words.of.clone(), known, thing, nth });
        }
    }
    all.into()
}

/// What stands on sheets of one kind: from a paragraph on, up to the next one's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part { pub first: usize, pub sheet: Sheet, pub rooms: Rooms }
pub fn part_of(parts: &[Part], paragraph: usize) -> usize { parts.partition_point(|part| part.first <= paragraph).max(1) - 1 }
fn parts(document: &Document) -> Rc<[Part]> { sheets::papers(document).into_iter().map(|(first, paper)| Part { first, sheet: Sheet::of(&paper), rooms: Rooms::default() }).collect() }

/// A document that is set, and what of it is known before: of all its parts, or of the one that `sheet` and `rooms` are of; `shows`: the
/// numbers of the page that is set.
#[derive(Clone)]
pub struct Setting<'a> { pub document: &'a Document, pub sheet: Sheet, pub size: Size<'a>, pub numbers: Rc<Numbers>, pub notes: Rc<Notes>, pub boxes: Rc<Boxes>, pub hyphens: Rc<Hyphens>, pub hands: Rc<Hands>, pub ends: Rc<Ends>, pub contents: Rc<Contents>, pub leads: Rc<[Option<Folio>]>, pub parts: Rc<[Part]>, pub bands: Rc<[Band]>, pub rooms: Rooms, pub shows: Shows, /** The one whose file has its pictures. */ pub file: &'a Document, /** The documents that words in figures are of. */ pub inner: Rc<[Setting<'a>]> }

/// A number among the words that only the pages tell: one that is counted of them, the page of a heading, by its place among those
/// of `Contents`, or that of what a reference leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told { Count(Count), Head(usize), Refer(Id) }

impl Known {
    pub fn new(document: &Document) -> Self { Self::with(document, Rc::new(Hyphens::new())) }
    fn with(document: &Document, hyphens: Rc<Hyphens>) -> Self { Self { inner: within(document, &[], &hyphens), numbers: Rc::new(Numbers::new(document)), notes: Rc::new(notes(document)), boxes: Rc::new(boxes::shown(document)), hyphens, hands: Rc::new(hands(document, Hands::default())), ends: Rc::new(docx::ends::known(document)), contents: Rc::new(Contents::new(document)), leads: Rc::new([]), parts: parts(document), bands: bands(document) } }
    /// The same of the document as it is now.
    pub fn again(&self, document: &Document) -> Self {
        let contents = Contents::new(document);
        let leads = contents.follow(&self.contents, &self.leads);
        Self { inner: within(document, &self.inner, &self.hyphens), numbers: Rc::new(Numbers::new(document)), notes: Rc::new(notes(document)), boxes: Rc::new(boxes::shown(document)), hyphens: self.hyphens.clone(), hands: Rc::new(hands(document, (*self.hands).clone())), ends: Rc::new(docx::ends::known(document)), contents: Rc::new(contents), leads, parts: parts(document), bands: bands(document) }
    }
}

fn hands(document: &Document, mut hands: Hands) -> Hands { hands.follow(document); hands }
fn notes(document: &Document) -> Notes {
    let paragraphs = &document.paragraphs;
    let own = |paragraph: &Paragraph| match paragraph.within.first() { Some(Frame::Note(id)) => Some(*id), _ => None };
    let mut ranges: BTreeMap<Id, Range<usize>> = BTreeMap::new();
    let mut at = 0;
    while at < paragraphs.len() {
        let id = own(&paragraphs[at]);
        let end = at + paragraphs[at..].iter().take_while(|p| own(p) == id).count();
        if let Some(id) = id { ranges.entry(id).or_insert(at..end); }
        at = end;
    }
    // They are numbered as they are named, those that notes name after the others.
    let (mut notes, mut order) = (BTreeMap::new(), Vec::new());
    // The words of a box are read where it is called.
    let boxed = boxes::all(paragraphs);
    let named_by = |p: &Paragraph| p.rich.runs.iter().map(|run| run.look.object).collect::<Vec<Id>>();
    let all_of = |p: &Paragraph| named_by(p).into_iter().flat_map(|id| core::iter::once(id).chain(boxed.get(&id).into_iter().flat_map(|range| &paragraphs[range.clone()]).flat_map(named_by))).collect::<Vec<Id>>();
    let mut named = |range: Range<usize>, order: &mut Vec<Range<usize>>, within: bool| {
        for paragraph in paragraphs[range].iter().filter(|p| within || own(p).is_none() && ends::of(p).is_none() && boxes::of(p).is_none()) {
            for id in all_of(paragraph).into_iter().filter(|&id| matches!(document.get(id), Some(Thing::Note(_)))) {
                let (next, range) = (notes.len() as u32 + 1, ranges.get(&id).cloned().unwrap_or(0..0));
                notes.entry(id).or_insert_with(|| { order.push(range.clone()); (next, range) });
            }
        }
    };
    named(0..paragraphs.len(), &mut order, false);
    let mut nth = 0;
    while nth < order.len() { let range = order[nth].clone(); named(range, &mut order, true); nth += 1; }
    notes
}

impl<'a> Setting<'a> {
    pub fn new(document: &'a Document, size: Size<'a>) -> Self { Self::of(document, size, Known::new(document)) }
    pub fn of(document: &'a Document, size: Size<'a>, known: Known) -> Self { Self::within(document, document, size, known) }
    fn within(document: &'a Document, file: &'a Document, size: Size<'a>, known: Known) -> Self {
        let Known { numbers, notes, boxes, hyphens, hands, ends, contents, leads, parts, bands, inner } = known;
        let Part { sheet, rooms, .. } = parts[0].clone();
        let inner = inner.iter().filter_map(|one| {
            let Some(Thing::Kept(Kept { drawn: Some(figure), .. })) = document.things.get(one.thing) else { return None };
            match &figure.inner.get(one.nth)?.what { Inside::Words(words) if Rc::ptr_eq(&words.of, &one.of) => Some(Self::within(&words.of, file, size, one.known.clone())), _ => None }
        }).collect();
        Self { document, sheet, size, numbers, notes, boxes, hyphens, hands, ends, contents, leads, parts, bands, rooms, shows: Shows::default(), file, inner }
    }
    /// The same for a document that words in its figures are of.
    pub fn inner(&self, of: &Rc<Document>) -> Option<&Self> { self.inner.iter().find(|one| core::ptr::eq(one.document, &**of)) }
    /// The room of its heads and feet found out, on each kind of sheet.
    pub fn roomed(self, fonts: &mut Fonts) -> Self {
        let mut all: Vec<Part> = Vec::new();
        for (nth, part) in self.parts.iter().enumerate() {
            let done: Vec<&Rooms> = all.iter().filter(|other| other.sheet == part.sheet).map(|other| &other.rooms).collect();
            let rooms = Rooms::new(&self.part(nth), part.first..self.part_ends(nth), &done, fonts);
            all.push(Part { rooms, ..*part });
        }
        Self { rooms: all[0].rooms.clone(), parts: all.into(), ..self }
    }
    /// The same for the pages of one of its parts.
    pub fn part(&self, nth: usize) -> Self { let Part { sheet, rooms, .. } = self.parts[nth.min(self.parts.len() - 1)].clone(); Self { sheet, rooms, ..self.clone() } }
    /// Which of them a paragraph of the text is in.
    pub fn part_of(&self, paragraph: usize) -> usize { part_of(&self.parts, paragraph) }
    /// Where one ends.
    fn part_ends(&self, nth: usize) -> usize { self.parts.get(nth + 1).map_or(self.document.paragraphs.len(), |next| next.first) }
    /// How high the text of every page can be at the least.
    pub fn high(&self) -> i32 { self.rooms.high(&self.sheet) }

    /// A number that the pages tell, if it is known.
    pub fn told(&self, what: Told) -> Option<Folio> { match what { Told::Count(count) => self.shows.of(count), Told::Head(nth) => self.led(nth), Told::Refer(id) => match self.document.get(id) { Some(Thing::Refer { to, .. }) => self.led(*self.contents.named.get(to)?), _ => None } } }
    fn led(&self, head: usize) -> Option<Folio> { self.leads.get(head).copied().flatten() }

    /// Whether a paragraph is a part of a note.
    pub fn is_note(&self, nth: usize) -> bool { matches!(self.document.paragraphs[nth].within.first(), Some(Frame::Note(_))) }
    /// Whether it stands elsewhere than among the text: in a note, a box, a head or a foot.
    /// What a section that begins with a paragraph begins with.
    fn turn(&self, nth: usize) -> Option<text::Turn> { self.bands.get(columns::band_of(&self.bands, nth))?.turns.iter().find(|turn| turn.0 == nth).map(|turn| turn.1) }
    pub fn is_apart(&self, nth: usize) -> bool { let own = &self.document.paragraphs[nth]; self.is_note(nth) || boxes::of(own).is_some() || ends::of(own).is_some() }
}
