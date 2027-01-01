//! Pages (258-APP-0343): pieces one below another as far as a page goes, or a column of it (000-APP-0418), a heading with what follows
//! it, and at the foot the notes that its text names. No system calls: tested on the host by tests/write_pdf_host.rs.
use super::columns::band_of;
use super::flow::{Flow, Piece, Place, What};
use super::*;
use crate::ends::{Folio, Stands, Start};
use mind::numbers::Form;
use alloc::collections::{BTreeSet, VecDeque};
use alloc::vec::Vec;
use mind::faces::Fonts;

/// The room between the text and the notes, with the line above them.
const APART: i32 = 12 * POINT;

/// A piece on a page: how far it is from the text's left edge and below the top of its room; `again`: it is the head of a table, or the
/// line of a frame, that began before; `strip`: which of the page's strips it stands in.
#[derive(Clone)]
pub struct Put { pub x: i32, pub y: i32, pub again: bool, pub strip: usize, pub piece: Piece }
/// A column on a page, or all of its width: where it is, measured as its pieces are, how wide and how high.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strip { pub x: i32, pub y: i32, pub wide: i32, pub high: i32 }
/// A line that the pages have of themselves, from its upper left corner on: that above notes, or one that stands between columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar { pub x: i32, pub y: i32, pub wide: i32, pub high: i32, pub ink: u32 }

/// A page: what stands on it.
#[derive(Default)]
pub struct Page { pub number: usize, /** Which part of the document it is of, and the sheet that has. */ pub part: usize, pub sheet: Sheet, /** In which section it is, and its number there, if that is known, and how that is written. */ pub stands: Stands, pub form: Form, /** How far from the sheet's upper edge the text's room is, and how high that is. */ pub top: i32, pub high: i32, pub pieces: Vec<Put>, pub notes: Vec<Put>, pub strips: Vec<Strip>, pub bars: Vec<Bar>, /** The head and the foot, each piece with how far it is below the sheet's upper edge. */ pub ends: Vec<(i32, Piece)> }

impl Page {
    /// All that stands on it, from the text's left edge and the sheet's upper one on.
    pub fn all(&self) -> impl Iterator<Item = ([i32; 2], &Piece)> { self.pieces.iter().chain(&self.notes).map(|put| ([put.x, self.top + put.y], &put.piece)).chain(self.ends.iter().map(|(y, piece)| ([0, *y], piece))) }
    /// The number it says, if that is known.
    pub fn known(&self) -> Option<Folio> { self.stands.number.map(|number| Folio { number, form: self.form }) }
    /// The paragraphs that begin on it. Which of them are headings of lists is asked when the lists are made: a change behind a page
    /// can make headings of its paragraphs, or take them from the lists.
    pub fn begins(&self, set: &Setting) -> Vec<Begins> {
        let mut all = Vec::new();
        for put in self.pieces.iter().filter(|put| !put.again).chain(&self.notes) { begun(&put.piece, &mut all); }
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

/// The number of the page each heading begins on, of the lists that pages have, one page after another.
pub fn leads<'p>(set: &Setting, pages: impl Iterator<Item = (&'p Vec<Begins>, Option<Folio>)>) -> Rc<[Option<Folio>]> {
    let mut all = alloc::vec![None; set.contents.heads.len()];
    for (begins, page) in pages { for head in begins.iter().filter_map(|&(id, nth)| set.contents.of(if id == 0 { nth } else { apart(set, id)? + nth })) { if all[head].is_none() { all[head] = page; } } }
    all.into()
}

#[derive(Clone)]
pub struct Pager { /** The part of the document that is set, and which columns. */ part: usize, band: usize, flow: Flow, /** What was made and is not on a page yet. */ held: VecDeque<Piece>, /** What is left of notes the page before had no room for. */ owed: VecDeque<Piece>, /** The notes that are at the foot of a page already, in their order. */ told: Vec<Id>, known: BTreeSet<Id>, number: usize, /** What the last page says, or the section that began on it last, if that is known; and the last section that has something on a page. */ last: Option<u32>, met: Option<usize>, /** How far the document was looked at, and the notes named there, for what then went over leaf after all. */ seen: usize, beyond: Vec<Id> }

/// The room a strip is filled in: how far below the sheet's upper edge it begins, its width, how high it is with its notes, and how
/// much of that its text may have.
#[derive(Clone, Copy)]
struct Room { far: i32, wide: i32, high: i32, most: i32, /** No page has more: what is too high for it has none. */ whole: bool, /** Nothing stands above it or before it on its page. */ bare: bool, /** What has to stand with words that come after all there is goes over leaf too. */ loose: bool }
/// How a strip came to its end: there was no room, a page or a column begins, or there is no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended { Full, Page, Column, Done }
/// A strip that was filled; `again`: how many of its first pieces began before; `lacks`: how high its text would have to be for the
/// piece that had no room.
struct Filled { pieces: Vec<Piece>, again: usize, notes: Vec<Piece>, high: i32, ended: Ended, lacks: Option<i32> }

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
        let (part, band) = (set.part_of(first), band_of(&set.bands, first));
        Self { part, band, flow: Flow::new(Self::place(set, part, band, first)), held: VecDeque::new(), owed: VecDeque::new(), told: Vec::new(), known: BTreeSet::new(), number: 0, last: (first == 0).then_some(0), met: first.checked_sub(1).map(|before| set.ends.section(before)), seen: 0, beyond: Vec::new() }
    }

    // The text of a part that stands in the same columns, from a paragraph on.
    fn place(set: &Setting, part: usize, band: usize, first: usize) -> Place { let wide = set.parts[part].sheet.wide(); Place { range: first..Self::end(set, part, band).max(first), depth: 0, x: 0, wide: set.bands[band].rooms(wide)[0][1], small: false, align: Align::Own } }
    fn end(set: &Setting, part: usize, band: usize) -> usize { set.part_ends(part).min(set.bands.get(band + 1).map_or(usize::MAX, |next| next.first)) }

    /// What it has taken of the document but for the notes: the paragraphs before this one.
    pub fn used(&self) -> usize { self.flow.used().max(self.seen) }
    /// Whether the next page may begin with the rest of a row.
    pub fn goes_on(&self) -> bool { self.held.front().is_some_and(|piece| matches!(piece.what, What::Rows(_))) }
    /// Whether a part of a note is left for the next page, or something with a box beside it.
    pub fn owes(&self) -> bool { !self.owed.is_empty() || self.held.iter().any(Piece::boxes) || self.flow.boxes() }
    /// The notes that what is made and not on a page yet names: for one of them the last page may have had no room.
    pub fn names(&self) -> Vec<Id> { self.held.iter().flat_map(Piece::named).chain(self.beyond.iter().copied()).collect() }
    /// The notes that are on pages, in their order.
    pub fn told(&self) -> &[Id] { &self.told }

    // `used`: how much of the room is used.
    fn pull(&mut self, set: &Setting, room: &Room, used: i32, fonts: &mut Fonts) -> Option<Piece> { self.held.pop_front().or_else(|| { (self.flow.far, self.flow.bare) = (Some(room.far + used), room.bare && used == 0); self.flow.next(set, fonts) }) }

    // The notes some words name that no page has yet, those of the notes themselves after them.
    fn notes(&self, set: &Setting, piece: &Piece, wide: i32, fonts: &mut Fonts) -> (Vec<Piece>, Vec<Id>) {
        let (mut all, mut order, mut nth) = (Vec::new(), Vec::new(), 0);
        let add = |ids: Vec<Id>, order: &mut Vec<Id>| for id in ids { if !order.contains(&id) && !self.known.contains(&id) { order.push(id); } };
        add(piece.named(), &mut order);
        while let Some(range) = order.get(nth).map(|id| set.notes.get(id).map_or(0..0, |note| note.1.clone())) {
            nth += 1;
            if range.is_empty() { continue; }
            if !all.is_empty() { all.push(Piece::space(2 * POINT, Vec::new(), false)); }
            let own = Flow::whole(set, Place { range, depth: 0, x: 0, wide, small: true, align: Align::Own }, fonts);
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
        loop {
            self.flow.ends(Self::end(set, self.part, self.band));
            let (page, more) = if set.parts.len() > 1 { self.page(&set.part(self.part), fonts) } else { self.page(set, fonts) };
            // Columns that end before they have anything make no page.
            if page.is_none() && more { continue; }
            // Of a part with nothing that is seen there is none.
            if page.is_some() || self.part + 1 >= set.parts.len() { return page; }
            self.part += 1;
            let first = set.parts[self.part].first;
            self.band = band_of(&set.bands, first);
            self.flow = Flow::new(Self::place(set, self.part, self.band, first));
        }
    }
    // What goes on below this in other columns.
    fn below(&mut self, set: &Setting) -> bool {
        let Some(next) = set.bands.get(self.band + 1).filter(|next| next.first < set.part_ends(self.part)) else { return false };
        self.band += 1;
        self.flow = self.flow.after(Self::place(set, self.part, self.band, next.first));
        true
    }
    // The room between what stands above and what comes next; none: that begins a page.
    fn gap(&mut self, set: &Setting, room: &Room, fonts: &mut Fonts) -> Option<i32> {
        let mut gap = 0;
        while let Some(piece) = self.pull(set, room, gap, fonts) {
            match piece.what { What::Space => gap += piece.high, What::Page => return None, _ => { self.held.push_front(piece); break; } }
        }
        Some(gap)
    }

    // Where the next page stands: in the section of what comes first on it.
    fn stands(&self, set: &Setting) -> Stands {
        let (sections, next) = (&set.ends.sections, self.last.map(|last| last.saturating_add(1)));
        if sections.is_empty() { return Stands { section: 0, first: next == Some(1), number: next }; }
        let front = self.held.iter().find_map(Piece::front).or_else(|| self.flow.front(set, set.part_ends(self.part)));
        let section = front.map_or(self.met.unwrap_or(0), |nth| set.ends.section(nth));
        let first = self.met.is_none_or(|met| section > met);
        Stands { section, first, number: match sections[section].start { Start::At(number) if first => Some(number), Start::Even if first => next.map(|next| next + next % 2), Start::Odd if first => next.map(|next| next | 1), _ => next } }
    }
    // The page is made. A section that began further down on it has its first number there.
    fn stood(&mut self, set: &Setting, page: &Page) {
        (self.number, self.last) = (page.number, page.stands.number);
        if set.ends.sections.is_empty() { return; }
        let from = page.stands.section;
        let to = page.pieces.iter().rev().find_map(|put| put.piece.paragraph()).map_or(from, |nth| set.ends.section(nth)).max(from);
        for section in &set.ends.sections[from + 1..to + 1] { if let Start::At(number) = section.start { self.last = Some(number); } }
        self.met = self.met.max(Some(to));
    }

    // A page, and whether there is more if it has nothing.
    fn page(&mut self, set: &Setting, fonts: &mut Fonts) -> (Option<Page>, bool) {
        self.beyond.clear();
        let (number, stands) = (self.number + 1, self.stands(set));
        let (top, bottom) = set.rooms.margins(&set.sheet, &set.ends, &stands);
        let high = (set.sheet.height - top - bottom).max(POINT * 36);
        let mut page = Page { number, part: self.part, sheet: set.sheet, form: set.ends.sections.get(stands.section).map_or_else(Form::default, |section| section.form), stands, top, high, ..Page::default() };
        // How far down the text goes, and the notes of each band: how high they are, and those of its strips.
        let (mut y, mut feet): (i32, Vec<(i32, Vec<(usize, Vec<Piece>)>)>) = (0, Vec::new());
        // How things stood when the band above was begun, where that was, and its room.
        let mut above: Option<(Self, i32, Room)> = None;
        let more = loop {
            let band = &set.bands[self.band];
            let rooms = band.rooms(set.sheet.wide());
            let left = high - y - feet.iter().map(|foot| foot.0).sum::<i32>();
            let mut room = Room { far: top + y, wide: rooms[0][1], high: left, most: left, whole: y == 0, bare: y == 0, loose: false };
            // It stands above all of the columns.
            let gap = if y == 0 { Some(0) } else { self.gap(set, &room, fonts) };
            let Some(gap) = gap else { break true };
            room = Room { far: room.far + gap, high: left - gap, most: left - gap, ..room };
            let before = (rooms.len() == 1 && set.bands.len() > 1).then(|| self.clone());
            let made = self.band(set, band, &rooms, room, fonts);
            let ended = made.last().map_or(Ended::Done, |last| last.ended);
            if y > 0 && ended != Ended::Done && made.iter().all(Filled::bare) {
                // A heading above columns that go over leaf goes with them.
                let Some((was, from, room)) = above.filter(|_| page.pieces.last().is_some_and(|put| put.piece.holds)) else { break true };
                let now = core::mem::replace(self, was);
                (self.seen, self.beyond) = (now.used(), now.told[self.told.len()..].iter().copied().chain(now.names()).collect());
                let again = self.strip(set, Room { loose: true, ..room }, fonts);
                if again.ended != Ended::Full || again.bare() { *self = now; break true; }
                let strip = page.strips.len() - 1;
                page.strips.pop();
                page.pieces.retain(|put| put.strip < strip);
                feet.pop();
                page.puts(&mut feet, alloc::vec![again], &[[0, room.wide]], from, false);
                break true;
            }
            above = before.map(|before| (before, y + gap, room));
            let deep = page.puts(&mut feet, made, &rooms, y + gap, band.columns.line);
            if deep > 0 { y += gap + deep; }
            if ended != Ended::Done { break true; }
            if !self.below(set) { break false; }
        };
        // A document without a word is one page.
        if page.pieces.is_empty() && feet.iter().all(|foot| foot.1.is_empty()) && (more || self.number > 0 || self.part + 1 < set.parts.len()) { return (None, more); }
        page.feet(feet);
        self.stood(set, &page);
        (Some(page), more)
    }

    // The columns of a band. Those of one that others stand below are as high as one another, and no higher than they must be.
    fn band(&mut self, set: &Setting, band: &Band, rooms: &[[i32; 2]], room: Room, fonts: &mut Fonts) -> Vec<Filled> {
        if !band.even { return self.across(set, rooms, room, fonts); }
        self.flow.widen(set, &mut self.held, rooms[0][1], fonts);
        // What is as wide in each of them is made once.
        if rooms.iter().all(|own| own[1] == rooms[0][1]) {
            let mut left = i64::from(room.high) * rooms.len() as i64 - self.held.iter().map(|piece| i64::from(piece.high)).sum::<i64>();
            while left >= 0 {
                (self.flow.far, self.flow.bare) = (Some(room.far), false);
                let Some(piece) = self.flow.next(set, fonts) else { break };
                left -= i64::from(piece.high);
                self.held.push_back(piece);
            }
        }
        let before = self.clone();
        let made = self.across(set, rooms, room, fonts);
        let done = |made: &[Filled]| made.last().is_none_or(|last| last.ended == Ended::Done);
        if !done(&made) { return made; }
        let whole = made.iter().map(|one| one.high).max().unwrap_or(0);
        let mut most = (made.iter().map(|one| one.high).sum::<i32>() / rooms.len() as i32).max(1);
        while most < whole {
            let mut next = before.clone();
            let tried = next.across(set, rooms, Room { most, whole: false, ..room }, fonts);
            if done(&tried) { *self = next; return tried; }
            most = tried.iter().filter_map(|one| one.lacks).min().unwrap_or(whole).max(most + 1);
        }
        made
    }
    // One column after another, until one ends the page or has the last of the text.
    fn across(&mut self, set: &Setting, rooms: &[[i32; 2]], room: Room, fonts: &mut Fonts) -> Vec<Filled> {
        let mut all: Vec<Filled> = Vec::new();
        for (nth, &[_, wide]) in rooms.iter().enumerate() {
            self.flow.widen(set, &mut self.held, wide, fonts);
            let one = self.strip(set, Room { wide, bare: room.bare && nth == 0, ..room }, fonts);
            let ends = matches!(one.ended, Ended::Page | Ended::Done);
            all.push(one);
            if ends { break; }
        }
        all
    }

    fn strip(&mut self, set: &Setting, room: Room, fonts: &mut Fonts) -> Filled {
        let Room { wide, high: whole, .. } = room;
        let mut over = false;
        // Notes that go on take half of the page at most while there is text, but for a row that needs more.
        let first = self.pull(set, &room, 0, fonts);
        let mut notes: Vec<Piece> = Vec::new();
        let mut most = if first.is_some() { whole / 2 } else { whole };
        while let Some(mut next) = self.owed.pop_front() {
            let left = most - foot(&notes) - if notes.is_empty() { APART } else { 0 };
            if next.needs() > left {
                let rest = if next.high > whole / 3 { next.part(left) } else { None };
                if rest.is_none() && !notes.is_empty() { self.owed.push_front(next); break; }
                if rest.is_none() && most < whole { most = whole; self.owed.push_front(next); continue; }
                if let Some(rest) = rest { if let Some(rest) = rest { self.owed.push_front(rest); } notes.push(next); break; }
                let least = next.least();
                if let Some(Some(rest)) = next.part(least) { self.owed.push_front(rest); notes.push(next); break; }
            }
            notes.push(next);
        }
        if let Some(first) = first { self.held.push_front(first); }
        // The pieces, and how much of the notes was there before each.
        let (mut pieces, mut before, mut used, mut again): (Vec<Piece>, Vec<(usize, usize)>, i32, usize) = (Vec::new(), Vec::new(), 0, 0);
        let (mut ended, mut lacks, mut bare) = (Ended::Done, None, false);
        // How far down pictures at the text's edges go that lines still to come stand beside.
        let mut hangs = 0;
        while let Some(mut piece) = self.pull(set, &room, used, fonts) {
            let some = pieces.len() > again;
            match piece.what {
                What::Page => { if some || !room.bare { ended = Ended::Page; break; } continue; }
                What::Column => { ended = Ended::Column; break; }
                What::Space | What::Edge(false) if !some => continue,
                _ => {}
            }
            // Where there is more room elsewhere, what has none here goes there.
            let begun = some || !room.whole;
            // A frame that goes on from the page before begins again.
            if let (Some(round), true) = (piece.round.as_ref().filter(|round| round.above() > 0 && !matches!(piece.what, What::Edge(_))), pieces.is_empty() && !bare) {
                let edge = Piece::edge(true, round, piece.sides.clone(), true);
                used += edge.high;
                before.push((notes.len(), self.told.len()));
                pieces.push(edge);
                again = 1;
            }
            // A page of a table begins with its head.
            if let (What::Rows(band), true) = (&piece.what, pieces.is_empty() && !bare) {
                if let Some(heads) = band.heads.as_ref().filter(|heads| high(heads) < room.most / 2) {
                    for head in heads.iter() { used += head.high; before.push((notes.len(), self.told.len())); pieces.push(head.clone()); }
                    again = pieces.len();
                }
            }
            let (mut more, mut ids) = self.notes(set, &piece, wide, fonts);
            let had = (notes.len(), self.told.len());
            // The line that closes its frame has room on every page.
            let (left, text) = (whole - used - foot(&notes) - piece.closes(), room.most - used - piece.closes());
            let apart = if notes.is_empty() && !more.is_empty() { APART } else { 0 };
            let needs = piece.needs().max(hangs - used);
            if needs <= text && (needs <= left && more.is_empty() || self.owed.is_empty() && needs + apart + high(&more) <= left) {
                hangs = hangs.max(used + piece.needs());
                used += piece.high;
                before.push(had);
                pieces.push(piece);
                notes.append(&mut more);
                self.tells(ids);
                continue;
            }
            (ended, lacks) = (Ended::Full, Some(used + needs + piece.closes()));
            let left = left.min(text);
            // Of a long note the page has what it has room for.
            let begins = more.first().map_or(0, |first| first.needs()) + more.get(1).map_or(0, |second| second.high);
            if !more.is_empty() && self.owed.is_empty() && (needs <= piece.high || !begun) && (high(&more) > whole / 3 || !begun) && (piece.high + apart + begins <= left || !begun && piece.high <= left) {
                hangs = hangs.max(used + piece.needs());
                used += piece.high;
                before.push(had);
                pieces.push(piece);
                self.tells(ids);
                self.takes(more, whole - used.max(hangs), &mut notes);
                // They go on over leaf: what is there of them goes down to the page's end.
                over = true;
                // What stands beside a picture stays with it.
                if used < hangs { ended = Ended::Done; continue; }
                break;
            }
            // Rows that are higher than a third of a page are parted, and so are those no page has room for; but not where all
            // words of one have room that is to be so high.
            if (piece.high > whole / 3 || !begun) && !(begun && piece.high <= whole && piece.spare(left)) {
                let kept = if begun && piece.holds { Some(piece.clone()) } else { None };
                let rest = piece.part(left);
                // A table's head goes over leaf with what follows it, and as it was, if but the room below its words has no place.
                if let (Some(None), Some(kept)) = (&rest, kept) { self.held.push_front(kept); break; }
                if let Some(rest) = rest {
                    if let Some(rest) = rest { self.held.push_front(rest); }
                    used += piece.high;
                    let (more, ids) = self.notes(set, &piece, wide, fonts);
                    self.tells(ids);
                    self.takes(more, whole - used, &mut notes);
                    before.push(had);
                    pieces.push(piece);
                    break;
                }
            }
            // A row that has no room below the table's head does without it.
            if !some && again > 0 {
                (bare, used, ended, again) = (true, 0, Ended::Done, 0);
                pieces.clear();
                before.clear();
                self.held.push_front(piece);
                continue;
            }
            // Nothing is too high for a page of its own, or for one after that of the notes that go on.
            if !begun && notes.is_empty() {
                // Of rows whose lines are higher than the page it has one.
                let least = piece.least();
                if let Some(Some(rest)) = piece.part(least) { self.held.push_front(rest); (more, ids) = self.notes(set, &piece, wide, fonts); }
                hangs = piece.needs();
                used += piece.high;
                before.push(had);
                pieces.push(piece);
                self.takes(more, whole - used.max(hangs), &mut notes);
                self.tells(ids);
                over = true;
                if used < hangs { ended = Ended::Done; continue; }
            } else { self.held.push_front(piece); }
            break;
        }
        // What must stand with the next piece goes over leaf with it, unless that is all there is.
        if ended == Ended::Full && !over || ended == Ended::Done && room.loose {
            if let Some(last) = (again..pieces.len()).rev().find(|&nth| !pieces[nth].holds) {
                while pieces.len() > last + 1 { let had = before.pop().unwrap_or_default(); notes.truncate(had.0); self.untells(had.1); if let Some(piece) = pieces.pop() { self.held.push_front(piece); } ended = Ended::Full; }
            }
        }
        // What is left of a note goes on where there is more room.
        if ended == Ended::Done && !self.owed.is_empty() { ended = Ended::Full; }
        while pieces.last().is_some_and(|piece| matches!(piece.what, What::Space)) { pieces.pop(); }
        Filled { pieces, again, notes, high: used.max(hangs), ended, lacks }
    }
}

impl Filled { fn bare(&self) -> bool { self.pieces.is_empty() && self.notes.is_empty() } }

impl Page {
    // Columns that were filled, side by side from `y` on; how high they are.
    fn puts(&mut self, feet: &mut Vec<(i32, Vec<(usize, Vec<Piece>)>)>, made: Vec<Filled>, rooms: &[[i32; 2]], y: i32, line: bool) -> i32 {
        let (first, deep) = (self.strips.len(), made.iter().filter(|one| !one.pieces.is_empty()).map(|one| one.high).max().unwrap_or(0));
        let mut foot = (0, Vec::new());
        for (nth, (one, &[x, wide])) in made.into_iter().zip(rooms).enumerate() {
            let (strip, mut below) = (self.strips.len(), y);
            let some = !one.pieces.is_empty();
            self.pieces.extend(one.pieces.into_iter().enumerate().map(|(nth, piece)| { let y = below; below += piece.high; Put { x, y, again: nth < one.again, strip, piece } }));
            if line && nth > 0 && some { let before = self.strips[first + nth - 1]; self.bars.push(Bar { x: (before.x + before.wide + x) / 2 - POINT / 4, y, wide: POINT / 2, high: deep, ink: INK }); }
            self.strips.push(Strip { x, y, wide, high: below - y });
            if !one.notes.is_empty() { foot.0 = foot.0.max(self::foot(&one.notes)); foot.1.push((strip, one.notes)); }
        }
        feet.push(foot);
        deep
    }
    // The notes, those of a band above those of the bands below it.
    fn feet(&mut self, feet: Vec<(i32, Vec<(usize, Vec<Piece>)>)>) {
        let mut below: i32 = feet.iter().map(|foot| foot.0).sum();
        for (own, strips) in feet {
            below -= own;
            for (strip, notes) in strips {
                let Strip { x, y, wide, high } = self.strips[strip];
                let mut y = (self.high - below - self::high(&notes)).max(y + high);
                self.bars.push(Bar { x, y: y - APART / 2, wide: wide / 3, high: POINT / 2, ink: BAR });
                self.notes.extend(notes.into_iter().map(|piece| { let own = y; y += piece.high; Put { x, y: own, again: false, strip, piece } }));
            }
        }
    }
}
