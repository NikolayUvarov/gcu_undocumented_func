//! Pages (258-APP-0343): pieces one below another as far as a page goes, a heading with what follows it, and at the foot the
//! notes that its text names. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::flow::{Flow, Piece, Place, What};
use super::*;
use alloc::collections::{BTreeSet, VecDeque};
use alloc::vec::Vec;
use mind::faces::Fonts;

/// The room between the text and the notes, with the line above them.
const APART: i32 = 12 * POINT;

/// A page: what stands on it, each piece with how far it is below the top of the text's room; `again`: how many of the first
/// ones are the head of a table, or the line of a frame, that began on an earlier page.
#[derive(Default)]
pub struct Page { pub number: usize, /** Which part of the document it is of, and the sheet that has. */ pub part: usize, pub sheet: Sheet, /** The document has none before those this number counts. */ pub sure: bool, /** How far from the sheet's upper edge the text's room is, and how high that is. */ pub top: i32, pub high: i32, pub pieces: Vec<(i32, Piece)>, pub again: usize, pub notes: Vec<(i32, Piece)>, /** Where the line above the notes is. */ pub line: Option<i32>, /** The head and the foot, each piece with how far it is below the sheet's upper edge. */ pub ends: Vec<(i32, Piece)> }

impl Page {
    /// All that stands on it, from the sheet's upper edge on.
    pub fn all(&self) -> impl Iterator<Item = (i32, &Piece)> { self.pieces.iter().chain(&self.notes).map(|(y, piece)| (self.top + y, piece)).chain(self.ends.iter().map(|(y, piece)| (*y, piece))) }
    /// Its number in the document, if that is known.
    pub fn known(&self) -> Option<usize> { self.sure.then_some(self.number) }
    /// The paragraphs that begin on it. Which of them are headings of lists is asked when the lists are made: a change behind a page
    /// can make headings of its paragraphs, or take them from the lists.
    pub fn begins(&self, set: &Setting) -> Vec<Begins> {
        let mut all = Vec::new();
        for (_, piece) in self.pieces[self.again..].iter().chain(&self.notes) { begun(piece, &mut all); }
        all.into_iter().map(|nth| match set.document.paragraphs[nth].within.first().and_then(Frame::called) { Some(id) => (id, nth - apart(set, id).unwrap_or(0)), None => (0, nth) }).collect()
    }
}
/// A paragraph that begins on a page: which one of the text, or of a note or a box, whose paragraphs get other numbers by a change
/// before them.
pub type Begins = (Id, usize);
// Where the paragraphs of a note or a box begin.
fn apart(set: &Setting, id: Id) -> Option<usize> { set.notes.get(&id).map(|note| note.1.start).or_else(|| set.boxes.get(&id).map(|one| one.range.start)) }
fn begun(piece: &Piece, all: &mut Vec<usize>) {
    match &piece.what {
        What::Line { text, nth: 0, .. } if text.head.is_none() => { all.push(text.paragraph); for shown in &text.pictures { if let Some(own) = text.inside(shown) { begun(own, all); } } }
        What::Rows(band) => for piece in band.cells.iter().flat_map(|cell| &cell.pieces) { begun(piece, all); },
        _ => {}
    }
}

/// The page each heading begins on, of the lists that pages have, one page after another.
pub fn leads<'p>(set: &Setting, pages: impl Iterator<Item = &'p Vec<Begins>>) -> Rc<[usize]> {
    let mut all = alloc::vec![0; set.contents.heads.len()];
    for (page, begins) in pages.enumerate() { for head in begins.iter().filter_map(|&(id, nth)| set.contents.of(if id == 0 { nth } else { apart(set, id)? + nth })) { if all[head] == 0 { all[head] = page + 1; } } }
    all.into()
}

#[derive(Clone)]
pub struct Pager { /** The part of the document that is set. */ part: usize, flow: Flow, /** What was made and is not on a page yet. */ held: VecDeque<Piece>, /** What is left of notes the page before had no room for. */ owed: VecDeque<Piece>, /** The notes that are at the foot of a page already, in their order. */ told: Vec<Id>, known: BTreeSet<Id>, number: usize, /** It began with the document. */ sure: bool }

fn high(pieces: &[Piece]) -> i32 {
    // The room below a picture at the edge may be a piece that goes on over leaf.
    let (high, low) = pieces.iter().fold((0, 0), |(high, low): (i32, i32), piece| (high + piece.high, low.max(high + piece.needs())));
    high.max(low)
}
fn foot(notes: &[Piece]) -> i32 { if notes.is_empty() { 0 } else { high(notes) + APART } }

impl Pager {
    pub fn new(set: &Setting) -> Self { Self::from(set, 0) }
    /// One that begins with this paragraph, as if there were none before it.
    pub fn from(set: &Setting, first: usize) -> Self {
        let part = set.part_of(first);
        Self { part, flow: Self::flow(set, part, first), held: VecDeque::new(), owed: VecDeque::new(), told: Vec::new(), known: BTreeSet::new(), number: 0, sure: first == 0 }
    }

    fn flow(set: &Setting, part: usize, first: usize) -> Flow { Flow::new(Place { range: first..set.part_ends(part), depth: 0, x: 0, wide: set.parts[part].sheet.wide(), small: false, align: Align::Own }) }

    /// What it has taken of the document but for the notes: the paragraphs before this one.
    pub fn used(&self) -> usize { self.flow.used() }
    /// Whether the next page may begin with the rest of a row.
    pub fn goes_on(&self) -> bool { self.held.front().is_some_and(|piece| matches!(piece.what, What::Rows(_))) }
    /// Whether a part of a note is left for the next page, or something with a box beside it.
    pub fn owes(&self) -> bool { !self.owed.is_empty() || self.held.iter().any(Piece::boxes) || self.flow.boxes() }
    /// The notes that what is made and not on a page yet names: for one of them the last page may have had no room.
    pub fn names(&self) -> Vec<Id> { self.held.iter().flat_map(Piece::named).collect() }
    /// The notes that are on pages, in their order.
    pub fn told(&self) -> &[Id] { &self.told }

    // `far`: how far below the sheet's upper edge the text's room is, and how much of that is used.
    fn pull(&mut self, set: &Setting, far: (i32, i32), fonts: &mut Fonts) -> Option<Piece> { self.held.pop_front().or_else(|| { (self.flow.far, self.flow.bare) = (Some(far.0 + far.1), far.1 == 0); self.flow.next(set, fonts) }) }

    // The notes some words name that no page has yet, those of the notes themselves after them.
    fn notes(&self, set: &Setting, piece: &Piece, fonts: &mut Fonts) -> (Vec<Piece>, Vec<Id>) {
        let (mut all, mut order, mut nth) = (Vec::new(), Vec::new(), 0);
        let add = |ids: Vec<Id>, order: &mut Vec<Id>| for id in ids { if !order.contains(&id) && !self.known.contains(&id) { order.push(id); } };
        add(piece.named(), &mut order);
        while let Some(range) = order.get(nth).map(|id| set.notes.get(id).map_or(0..0, |note| note.1.clone())) {
            nth += 1;
            if range.is_empty() { continue; }
            if !all.is_empty() { all.push(Piece::space(2 * POINT, Vec::new(), false)); }
            let own = Flow::whole(set, Place { range, depth: 0, x: 0, wide: set.sheet.wide(), small: true, align: Align::Own }, fonts);
            for piece in &own { add(piece.named(), &mut order); }
            all.extend(own);
        }
        (all, order)
    }
    // The notes there is room for, with the pictures their lines stand beside; the others go on over leaf.
    fn takes(&mut self, more: Vec<Piece>, room: i32, notes: &mut Vec<Piece>) {
        for piece in more { if self.owed.is_empty() && foot(notes) + if notes.is_empty() { APART } else { 0 } + piece.needs() <= room { notes.push(piece); } else { self.owed.push_back(piece); } }
    }
    fn tells(&mut self, ids: Vec<Id>) { self.known.extend(&ids); self.told.extend(ids); }
    fn untells(&mut self, count: usize) { for id in self.told.drain(count.min(self.told.len())..) { self.known.remove(&id); } }

    /// The next page.
    pub fn next(&mut self, set: &Setting, fonts: &mut Fonts) -> Option<Page> {
        // Of a part with nothing that is seen there is none.
        loop {
            self.flow.ends(set.part_ends(self.part));
            let page = if set.parts.len() > 1 { self.page(&set.part(self.part), fonts) } else { self.page(set, fonts) };
            if page.is_some() || self.part + 1 >= set.parts.len() { return page; }
            self.part += 1;
            self.flow = Self::flow(set, self.part, set.parts[self.part].first);
        }
    }
    fn page(&mut self, set: &Setting, fonts: &mut Fonts) -> Option<Page> {
        let number = self.number + 1;
        let (top, bottom) = set.rooms.margins(&set.sheet, &set.ends, self.sure.then_some(number));
        let room = (set.sheet.height - top - bottom).max(POINT * 36);
        let mut page = Page { number, part: self.part, sheet: set.sheet, sure: self.sure, top, high: room, ..Page::default() };
        let mut over = false;
        // Notes that go on take half of the page at most while there is text, but for a row that needs more.
        let first = self.pull(set, (top, 0), fonts);
        let mut notes: Vec<Piece> = Vec::new();
        let mut most = if first.is_some() { room / 2 } else { room };
        while let Some(mut next) = self.owed.pop_front() {
            let left = most - foot(&notes) - if notes.is_empty() { APART } else { 0 };
            if next.needs() > left {
                let rest = if next.high > room / 3 { next.part(left) } else { None };
                if rest.is_none() && !notes.is_empty() { self.owed.push_front(next); break; }
                if rest.is_none() && most < room { most = room; self.owed.push_front(next); continue; }
                if let Some(rest) = rest { if let Some(rest) = rest { self.owed.push_front(rest); } notes.push(next); break; }
                let least = next.least();
                if let Some(Some(rest)) = next.part(least) { self.owed.push_front(rest); notes.push(next); break; }
            }
            notes.push(next);
        }
        if let Some(first) = first { self.held.push_front(first); }
        // The pieces, and how much of the notes was there before each.
        let (mut pieces, mut before, mut used, mut full): (Vec<Piece>, Vec<(usize, usize)>, i32, bool) = (Vec::new(), Vec::new(), 0, false);
        let mut bare = false;
        // How far down pictures at the text's edges go that lines still to come stand beside.
        let mut hangs = 0;
        while let Some(mut piece) = self.pull(set, (top, used), fonts) {
            let begun = pieces.len() > page.again;
            match piece.what { What::Page => { if begun { break; } continue; } What::Space | What::Edge(false) if !begun => continue, _ => {} }
            // A frame that goes on from the page before begins again.
            if let (Some(round), true) = (piece.round.as_ref().filter(|round| round.above() > 0 && !matches!(piece.what, What::Edge(_))), pieces.is_empty() && !bare) {
                let edge = Piece::edge(true, round, piece.sides.clone(), true);
                used += edge.high;
                before.push((notes.len(), self.told.len()));
                pieces.push(edge);
                page.again = 1;
            }
            // A page of a table begins with its head.
            if let (What::Rows(band), true) = (&piece.what, pieces.is_empty() && !bare) {
                if let Some(heads) = band.heads.as_ref().filter(|heads| high(heads) < room / 2) {
                    for head in heads.iter() { used += head.high; before.push((notes.len(), self.told.len())); pieces.push(head.clone()); }
                    page.again = pieces.len();
                }
            }
            let (mut more, mut ids) = self.notes(set, &piece, fonts);
            let had = (notes.len(), self.told.len());
            let left = room - used - foot(&notes);
            let apart = if notes.is_empty() && !more.is_empty() { APART } else { 0 };
            let needs = piece.needs().max(hangs - used);
            // The line that closes its frame has room on every page.
            let left = left - piece.closes();
            if needs <= left && more.is_empty() || self.owed.is_empty() && needs + apart + high(&more) <= left {
                hangs = hangs.max(used + piece.needs());
                used += piece.high;
                before.push(had);
                pieces.push(piece);
                notes.append(&mut more);
                self.tells(ids);
                continue;
            }
            full = true;
            // Of a long note the page has what it has room for.
            let begins = more.first().map_or(0, |first| first.needs()) + more.get(1).map_or(0, |second| second.high);
            if !more.is_empty() && self.owed.is_empty() && (needs <= piece.high || !begun) && (high(&more) > room / 3 || !begun) && (piece.high + apart + begins <= left || !begun && piece.high <= left) {
                hangs = hangs.max(used + piece.needs());
                used += piece.high;
                before.push(had);
                pieces.push(piece);
                self.tells(ids);
                self.takes(more, room - used.max(hangs), &mut notes);
                // They go on over leaf: what is there of them goes down to the page's end.
                over = true;
                // What stands beside a picture stays with it.
                if used < hangs { continue; }
                break;
            }
            // Rows that are higher than a third of a page are parted, and so are those no page has room for; but not where all
            // words of one have room that is to be so high.
            if (piece.high > room / 3 || !begun) && !(begun && piece.high <= room && piece.spare(left)) {
                let whole = if begun && piece.holds { Some(piece.clone()) } else { None };
                let rest = piece.part(left);
                // A table's head goes over leaf with what follows it, and as it was, if but the room below its words has no place.
                if let (Some(None), Some(whole)) = (&rest, whole) { self.held.push_front(whole); break; }
                if let Some(rest) = rest {
                    if let Some(rest) = rest { self.held.push_front(rest); }
                    used += piece.high;
                    let (more, ids) = self.notes(set, &piece, fonts);
                    self.tells(ids);
                    self.takes(more, room - used, &mut notes);
                    before.push(had);
                    pieces.push(piece);
                    break;
                }
            }
            // A row that has no room below the table's head does without it.
            if !begun && page.again > 0 {
                (bare, used, full, page.again) = (true, 0, false, 0);
                pieces.clear();
                before.clear();
                self.held.push_front(piece);
                continue;
            }
            // Nothing is too high for a page of its own, or for one after that of the notes that go on.
            if !begun && notes.is_empty() {
                // Of rows whose lines are higher than the page it has one.
                let least = piece.least();
                if let Some(Some(rest)) = piece.part(least) { self.held.push_front(rest); (more, ids) = self.notes(set, &piece, fonts); }
                hangs = piece.needs();
                used += piece.high;
                before.push(had);
                pieces.push(piece);
                self.takes(more, room - used.max(hangs), &mut notes);
                self.tells(ids);
                over = true;
                if used < hangs { continue; }
            } else { self.held.push_front(piece); }
            break;
        }
        // What must stand with the next piece goes over leaf with it, unless that is all there is.
        if full && !over {
            if let Some(last) = (page.again..pieces.len()).rev().find(|&nth| !pieces[nth].holds) {
                while pieces.len() > last + 1 { let had = before.pop().unwrap_or_default(); notes.truncate(had.0); self.untells(had.1); if let Some(piece) = pieces.pop() { self.held.push_front(piece); } }
            }
        }
        while pieces.last().is_some_and(|piece| matches!(piece.what, What::Space)) { pieces.pop(); }
        // A document without a word is one page.
        if pieces.is_empty() && notes.is_empty() && (self.number > 0 || self.part + 1 < set.parts.len()) { return None; }
        let mut y = 0;
        page.pieces = pieces.into_iter().map(|piece| { let own = y; y += piece.high; (own, piece) }).collect();
        if !notes.is_empty() {
            let mut y = (room - high(&notes)).max(y);
            page.line = Some(y - APART / 2);
            page.notes = notes.into_iter().map(|piece| { let own = y; y += piece.high; (own, piece) }).collect();
        }
        self.number += 1;
        Some(page)
    }
}
