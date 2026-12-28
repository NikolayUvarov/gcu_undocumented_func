//! The texts of a PDF file's pages (266-APP-0332): kept for some of them, for words to be found in and shown where they
//! stand, and as a book that is set anew, without what every page has at its top and foot. No system calls: tested on the
//! host by tests/read_sheets_host.rs.
use crate::book::{Block, Book, Entry, Look, Place, Span, Target, Tone};
use crate::charset::Charset;
use crate::pdf::draw::{self, Store, BOLD, EVEN, LEANS};
use crate::pdf::pages::{self, Document, Spot};
use crate::pdf::text::{paragraphs, Para};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

/// Pages whose texts are kept.
const KEPT: usize = 16;
/// Links a page may have in a link's number, which has the page above them.
pub const LINKS: usize = 1 << 16;
/// The part of a page at its top and at its foot where what all pages have is.
const EDGE: f32 = 0.15;
/// A paragraph may go on over so many pages.
const CHAIN: usize = 16;
/// Letters of a title, at most.
const TITLE: usize = 200;

/// A part of a paragraph that is set anew: the page and the paragraph of it, and the character it begins at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece { page: usize, para: usize, from: usize }

pub struct Texts { file: Rc<Document>, store: Rc<RefCell<Store>>, pages: RefCell<Vec<(usize, Rc<Vec<Para>>)>>, /** Whether a page has a text, once it was read. */ known: RefCell<Vec<Option<bool>>>, /** Which of a page's paragraphs are set anew. */ own: RefCell<Vec<(usize, Rc<Vec<usize>>)>> }

impl Texts {
    pub fn new(file: Rc<Document>, store: Rc<RefCell<Store>>) -> Self { let known = alloc::vec![None; file.pages.len()]; Self { file, store, pages: RefCell::default(), known: RefCell::new(known), own: RefCell::default() } }

    fn count(&self) -> usize { self.file.pages.len() }

    /// The paragraphs of a page.
    pub fn page(&self, nth: usize) -> Rc<Vec<Para>> {
        let mut pages = self.pages.borrow_mut();
        if let Some(at) = pages.iter().position(|one| one.0 == nth) { let one = pages.remove(at); pages.push(one); return pages[pages.len() - 1].1.clone(); }
        if self.known.borrow().get(nth).is_none_or(|known| *known == Some(false)) { return Rc::default(); }
        let paras = Rc::new(paragraphs(&draw::letters(&self.file.file, &self.file.pages[nth], &mut self.store.borrow_mut(), &|| true)));
        self.known.borrow_mut()[nth] = Some(!paras.is_empty());
        if pages.len() == KEPT { pages.remove(0); }
        pages.push((nth, paras.clone()));
        paras
    }
    pub fn has(&self, nth: usize) -> bool { let known = self.known.borrow().get(nth).copied().flatten(); known.unwrap_or_else(|| !self.page(nth).is_empty()) }
    /// Whether all pages were read and none has a text.
    pub fn is_none(&self) -> bool { self.known.borrow().iter().all(|known| *known == Some(false)) }

    /// The place in all the texts of the first character of a page, as it is read, that is `at` a place on it; else the
    /// next page's beginning.
    pub fn place(&self, nth: usize, at: &dyn Fn([f32; 4]) -> bool) -> Place {
        let mut from = 0;
        for para in self.page(nth).iter() {
            if let Some(nth_) = para.boxes.iter().position(|&one| at(one)) { return Place { chapter: nth, at: from + nth_ }; }
            from += para.boxes.len() + 1;
        }
        Place { chapter: nth + 1, at: 0 }
    }

    /// Where some characters of a paragraph are, a box for each line.
    pub fn boxes(&self, page: usize, para: usize, from: usize, to: usize) -> Vec<[f32; 4]> {
        let mut out: Vec<[f32; 4]> = Vec::new();
        let paras = self.page(page);
        let Some(para) = paras.get(para) else { return out };
        for one in para.boxes.iter().take(to).skip(from) {
            let near = |last: &&mut [f32; 4]| (last[1] - one[1]).abs() < 0.5 * (one[3] - one[1]) && (last[3] - one[3]).abs() < 0.5 * (one[3] - one[1]) || (last[0] - one[0]).abs() < 0.5 * (one[2] - one[0]) && (last[2] - one[2]).abs() < 0.5 * (one[2] - one[0]);
            match out.last_mut().filter(near) { Some(last) => *last = [last[0].min(one[0]), last[1].min(one[1]), last[2].max(one[2]), last[3].max(one[3])], None => out.push(*one) }
        }
        out
    }

    /// The first characters of what is at a place.
    pub fn words(&self, place: Place, most: usize) -> String {
        let mut from = place.at;
        for para in self.page(place.chapter).iter() {
            if from < para.boxes.len() { return para.text.chars().skip(from).filter(|&ch| ch != '\u{AD}').take(most).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "); }
            from -= para.boxes.len() + 1;
        }
        String::new()
    }

    // The paragraphs of a page that are set anew: without the numbers of pages at its top and foot, what the file says is
    // none of its text there (elsewhere files say so of a form's words), and what pages beside it have at the same place. The
    // first page keeps that, and of titles, as slides have, the first is left; a page with nothing else keeps all.
    fn shown(&self, nth: usize) -> Rc<Vec<usize>> {
        if let Some(own) = self.own.borrow().iter().find(|one| one.0 == nth) { return own.1.clone(); }
        let shown = Rc::new(self.chosen(nth));
        let mut own = self.own.borrow_mut();
        if own.len() == KEPT { own.remove(0); }
        own.push((nth, shown.clone()));
        shown
    }
    fn chosen(&self, nth: usize) -> Vec<usize> {
        let paras = self.page(nth);
        let high = self.file.pages.get(nth).map_or(1.0, |page| page.size().1) as f32;
        let at_edge = |para: &Para| { let (top, bottom) = across(para); bottom < EDGE * high || top > (1.0 - EDGE) * high };
        if !paras.iter().any(|para| para.aside || at_edge(para)) { return (0..paras.len()).collect(); }
        let beside: Vec<(bool, Rc<Vec<Para>>)> = (nth.saturating_sub(2)..(nth + 3).min(self.count())).filter(|&other| other != nth).map(|other| (other < nth, self.page(other))).collect();
        let usual = self.usual(nth);
        let own: Vec<usize> = (0..paras.len()).filter(|&one| {
            let para = &paras[one];
            let edge = at_edge(para);
            if edge && para.aside { return false; }
            if !edge && !para.aside || para.fixed || para.text.chars().count() > TITLE { return true; }
            let (own, numbers) = plain(&para.text);
            if edge && is_number(own.trim_matches(['-', '–', '—', ' '])) { return false; }
            let titles = para.size > 1.1 * usual;
            // One number may be another: the page's own.
            let is_same = |other: &Para| (across(other).0 - across(para).0).abs() < 4.0 && { let (text, others) = plain(&other.text); text == own && others.iter().zip(&numbers).filter(|two| two.0 != two.1).count() < 2 };
            nth == 0 || !beside.iter().any(|(before, page)| (*before || !titles) && page.iter().any(is_same))
        }).collect();
        if own.is_empty() { (0..paras.len()).filter(|&one| !paras[one].aside).collect() } else { own }
    }

    // The letters most of a page and those beside it have.
    fn usual(&self, nth: usize) -> f32 {
        let mut count: BTreeMap<u32, usize> = BTreeMap::new();
        for nth in nth.saturating_sub(1)..(nth + 2).min(self.count()) { for para in self.page(nth).iter() { *count.entry((para.size * 4.0) as u32).or_default() += para.boxes.len(); } }
        count.into_iter().max_by_key(|one| one.1).map_or(10.0, |one| one.0 as f32 / 4.0)
    }

    // The paragraph of the page before that the first one of a page is the rest of.
    fn before(&self, nth: usize) -> Option<usize> {
        if nth == 0 || nth >= self.count() { return None; }
        let (own, before) = (self.shown(nth), self.shown(nth - 1));
        let (paras, last) = (self.page(nth), self.page(nth - 1));
        let first = &paras[*own.first()?];
        // After it only what is of another size may be, as notes at the foot are.
        let from = before.iter().rev().copied().find(|&one| is_alike(&last[one], first))?;
        if before.first() == Some(&from) && nth.is_multiple_of(CHAIN) { return None; }
        goes_on(&last[from], first).then_some(from)
    }

    // The page whose text has the first paragraph of a page.
    fn holder(&self, mut nth: usize) -> usize {
        while let Some(from) = self.before(nth) { nth -= 1; if self.shown(nth).first() != Some(&from) { break; } }
        nth
    }

    // The paragraphs of a page as they are set anew, each of parts that may be of the pages after it.
    fn pieces(&self, nth: usize) -> Vec<Vec<Piece>> {
        let paras = self.page(nth);
        let own = self.shown(nth);
        let mut all: Vec<Vec<Piece>> = Vec::new();
        let length = |one: &Piece| self.page(one.page).get(one.para).map_or(0, |para| para.boxes.len());
        let add = |to: &mut Vec<Piece>, page: usize, para: usize| { let from = to.last().map_or(0, |last| last.from + length(last) + is_spaced(&self.page(last.page)[last.para]) as usize); to.push(Piece { page, para, from }); };
        for &para in own.iter().skip(self.before(nth).is_some() as usize) {
            // One goes on over the end of a column as well.
            match all.last_mut().filter(|last| goes_on(&paras[last[last.len() - 1].para], &paras[para])) { Some(last) => add(last, nth, para), None => all.push(alloc::vec![Piece { page: nth, para, from: 0 }]) }
        }
        let mut page = nth;
        while let Some(from) = self.before(page + 1) {
            let Some(last) = all.iter_mut().find(|all| all.iter().any(|one| (one.page, one.para) == (page, from))) else { break };
            page += 1;
            add(last, page, self.shown(page)[0]);
        }
        all
    }

    /// A page's paragraphs set anew, and how many characters they have.
    fn chapter(&self, nth: usize) -> (Vec<Block>, usize) {
        let (mut all, mut at) = (Vec::new(), 0);
        if !self.has(nth) { return (all, 0); }
        let usual = self.usual(nth);
        for pieces in self.pieces(nth) {
            let paras = self.page(pieces[0].page);
            let first = &paras[pieces[0].para];
            let mut block = Block { at, gap: first.gap, indent: first.indent, fixed: first.fixed, ..Block::default() };
            let mut length = 0;
            for piece in &pieces {
                let paras = self.page(piece.page);
                let para = &paras[piece.para];
                if piece.from > length { block.text.push(' '); }
                if piece.from > 0 && piece.from == length && block.text.ends_with(['-', '\u{2010}']) { block.text.pop(); block.text.push('\u{AD}'); }
                block.text.push_str(&para.text);
                length = piece.from + para.boxes.len();
                for &(from, to, looks) in &para.looks {
                    for (bit, tone) in [(BOLD, Tone::Strong), (LEANS, Tone::Emphasis), (EVEN, Tone::Code)] {
                        if looks & bit != 0 && !(first.fixed && bit == EVEN) { block.spans.push(Span { from: piece.from + from, to: piece.from + to, tone }); }
                    }
                }
                self.linked(piece, para, &mut block.spans);
            }
            if !first.fixed && length <= TITLE { block.look = if first.size >= 1.5 * usual { Look::Title } else if first.size >= 1.17 * usual { Look::Subtitle } else { Look::Text }; }
            if block.look != Look::Text { block.indent = false; block.gap = true; }
            at += length + 1;
            all.push(block);
        }
        (all, at.saturating_sub(1))
    }

    // The links that are over a part of a paragraph.
    fn linked(&self, piece: &Piece, para: &Para, spans: &mut Vec<Span>) {
        let placed = draw::placed(&self.file.pages[piece.page], 1.0);
        for (nth, (area, _)) in self.file.links(piece.page).into_iter().enumerate().take(LINKS) {
            let [a, b, c, d] = placed.around(area).map(|n| n as f32);
            let mut from = None;
            for (at, one) in para.boxes.iter().chain([&[f32::MAX; 4]]).enumerate() {
                let (x, y) = ((one[0] + one[2]) / 2.0, (one[1] + one[3]) / 2.0);
                match (from, x > a && x < c && y > b && y < d) {
                    (None, true) => from = Some(at),
                    (Some(first), false) => { spans.push(Span { from: piece.from + first, to: piece.from + at, tone: Tone::Link(piece.page * LINKS + nth) }); from = None; }
                    _ => {}
                }
            }
        }
    }

    /// The place in the text set anew of the first character of a page that is `at` a place on it; else the next page's first.
    pub fn anew(&self, page: usize, at: &dyn Fn([f32; 4]) -> bool) -> Place {
        let found = self.held(page, at).or_else(|| self.held(page + 1, &|_| true));
        found.unwrap_or(if page + 1 < self.count() { Place { chapter: page + 1, at: 0 } } else { Place { chapter: page, at: usize::MAX } })
    }
    fn held(&self, page: usize, at: &dyn Fn([f32; 4]) -> bool) -> Option<Place> {
        if page >= self.count() { return None; }
        for chapter in self.holder(page)..=page {
            let mut from = 0;
            for pieces in self.pieces(chapter) {
                let mut length = 0;
                for piece in &pieces {
                    let paras = self.page(piece.page);
                    let boxes = &paras[piece.para].boxes;
                    length = piece.from + boxes.len();
                    if piece.page == page { if let Some(nth) = boxes.iter().position(|&one| at(one)) { return Some(Place { chapter, at: from + piece.from + nth }); } }
                }
                from += length + 1;
            }
        }
        None
    }

    /// Where a character of the text set anew is: its page, and the box of it unless it is the first there.
    pub fn stands(&self, place: Place) -> (usize, Option<[f32; 4]>) {
        let mut from = 0;
        for (nth, pieces) in self.pieces(place.chapter).into_iter().enumerate() {
            let mut length = 0;
            for piece in &pieces { length = piece.from + self.page(piece.page)[piece.para].boxes.len(); }
            if place.at <= from + length {
                let within = place.at - from;
                let Some(piece) = pieces.iter().rev().find(|piece| piece.from <= within) else { break };
                let first = within == piece.from && (nth == 0 && piece.page == place.chapter || piece.page != place.chapter);
                return (piece.page, if first { None } else { self.page(piece.page)[piece.para].boxes.get(within - piece.from).copied() });
            }
            from += length + 1;
        }
        (place.chapter, None)
    }

    /// The place in the text set anew that a file's own is.
    fn place_of(&self, spot: Spot) -> Place {
        let Some(page) = self.file.pages.get(spot.page) else { return Place { chapter: spot.page, at: 0 } };
        let Some(top) = spot.top.map(|top| draw::placed(page, 1.0).at(page.shown[0], top).1 as f32) else { return self.anew(spot.page, &|_| true) };
        self.anew(spot.page, &|one| (one[1] + one[3]) / 2.0 > top)
    }
}

// The upper and the lower edge of a paragraph.
fn across(para: &Para) -> (f32, f32) { para.boxes.iter().fold((f32::MAX, f32::MIN), |all, one| (all.0.min(one[1]), all.1.max(one[3]))) }

// Whether a text is a page's number: `#`, or `iv`.
fn is_number(text: &str) -> bool { text == "#" || !text.is_empty() && text.len() <= 8 && text.bytes().all(|byte| b"ivxlc".contains(&byte)) }

// A text with a sign in place of each number, and no spaces that stand by others; and the numbers.
fn plain(text: &str) -> (String, Vec<String>) {
    let (mut out, mut numbers) = (String::new(), Vec::new());
    for ch in text.trim().chars() {
        let own = if ch.is_numeric() { '#' } else if ch.is_whitespace() { ' ' } else { ch };
        let same = matches!(own, '#' | ' ') && out.ends_with(own);
        if own == '#' { if !same { numbers.push(String::new()); } if let Some(last) = numbers.last_mut() { last.push(ch); } }
        if !same { out.push(own); }
    }
    (out, numbers)
}

// Whether a paragraph is the rest of another, which a column or a page ended in: it begins as no sentence does.
fn goes_on(from: &Para, to: &Para) -> bool {
    let (Some(last), Some(next)) = (from.text.chars().next_back(), to.text.chars().next()) else { return false };
    !from.fixed && !to.fixed && is_alike(from, to) && !to.indent && next.is_lowercase() && (last.is_alphanumeric() || matches!(last, ',' | '-' | '\u{2010}' | '\u{AD}' | '–' | '—' | ')' | '»' | '”' | '’'))
}
fn is_alike(a: &Para, b: &Para) -> bool { a.size.max(b.size) <= 1.07 * a.size.min(b.size) }
// Whether there is a space after the first of the two: a word that is parted has none.
fn is_spaced(from: &Para) -> bool { !from.text.ends_with(['-', '\u{2010}', '\u{AD}']) }

/// All that is on the pages, a page's paragraphs a chapter: for words to be found in.
pub struct Whole<'a>(pub &'a Texts);
impl Book for Whole<'_> {
    fn chapters(&self) -> usize { self.0.count() }
    fn weight(&self, _: usize) -> usize { 1 }
    fn joined(&self, _: usize) -> bool { true }
    fn chapter(&self, nth: usize) -> (Vec<Block>, usize) {
        let mut at = 0;
        let all = self.0.page(nth).iter().map(|para| { let block = Block { text: para.text.clone(), at, ..Block::default() }; at += para.boxes.len() + 1; block }).collect();
        (all, at.saturating_sub(1))
    }
    fn charset(&self) -> Charset { Charset::Utf8 }
    fn again(&mut self, _: Option<Charset>, _: bool) {}
}

/// The text of the pages set anew.
pub struct Reflowed { texts: Rc<Texts>, contents: Vec<Entry>, spots: Vec<Option<Spot>> }
impl Reflowed {
    pub fn new(texts: Rc<Texts>, contents: &[pages::Entry]) -> Self {
        // Where on its page an entry's text begins is found when it is gone to.
        let of = |entry: &pages::Entry| Entry { title: entry.title.clone(), depth: entry.depth, place: Place { chapter: entry.place.map_or(0, |spot| spot.page), at: 0 } };
        Self { contents: contents.iter().map(of).collect(), spots: contents.iter().map(|entry| entry.place).collect(), texts }
    }
}
impl Book for Reflowed {
    fn chapters(&self) -> usize { self.texts.count() }
    fn weight(&self, _: usize) -> usize { 1 }
    fn joined(&self, _: usize) -> bool { true }
    fn chapter(&self, nth: usize) -> (Vec<Block>, usize) { self.texts.chapter(nth) }
    fn charset(&self) -> Charset { Charset::Utf8 }
    fn again(&mut self, _: Option<Charset>, _: bool) {}
    fn contents(&self) -> &[Entry] { &self.contents }
    fn entry(&self, nth: usize) -> Option<Place> { self.spots.get(nth).copied().flatten().map(|spot| self.texts.place_of(spot)) }
    fn follow(&self, link: usize) -> Target {
        let page = link / LINKS;
        if page >= self.texts.count() { return Target::Nowhere; }
        match self.texts.file.links(page).into_iter().nth(link % LINKS) {
            Some((_, pages::Target::Spot(spot))) => Target::Place(self.texts.place_of(spot)),
            Some((_, pages::Target::Outside(address))) => Target::Outside(address),
            None => Target::Nowhere,
        }
    }
    fn part(&self, place: Place) -> String { let title = self.contents.iter().take_while(|entry| entry.place.chapter <= place.chapter).last().map_or("", |entry| entry.title.as_str()); format!("{}{}page {} of {}", title, if title.is_empty() { "" } else { ", " }, place.chapter + 1, self.chapters()) }
    fn called(&self, place: Place, _: usize) -> String { format!("page {:>4}", place.chapter + 1) }
    fn format(&self) -> &'static str { "PDF" }
    fn remark(&self) -> &str { "the text of the pages, set anew: V shows the pages" }
}
