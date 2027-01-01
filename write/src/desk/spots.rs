//! Where on a page the text is (258-APP-0344): its lines with the bytes each holds, the place at a point, and where a cursor
//! stands. Lengths are those of `pages`, from the sheet's upper left corner. No system calls: tested on the host by
//! tests/write_desk_host.rs.
use crate::doc::Id;
use crate::editing::Place;
use crate::ends;
use crate::pages::flow::{Of, Piece, Sign, What};
use crate::pages::table::Columns;
use crate::pages::paging::{Page, Strip};
use crate::pages::text::{Line, Shown, Text};
use crate::pages::{lead, Setting, POINT};
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::ops::Range;
use mind::faces::{Fonts, Set};
use mind::shape::mark;

/// A line of a paragraph, or the one across a page. A press between `from` and `to` and between `above` and `below` is one
/// on it.
pub struct Spot { pub paragraph: usize, pub line: Option<(Rc<Text>, usize)>, pub x: i32, pub y: i32, pub high: i32, pub from: i32, pub to: i32, pub above: i32, pub below: i32, pub part: Part, /** Where on the sheet that begins which it stands in: the text, a column, or a box. */ pub left: i32, /** In which of the page's strips. */ pub strip: usize }

/// Which part of a page a line is in: the notes stand below the text, boxes anywhere, heads and feet in the margins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part { Text, Note, Box(Id), Head, Foot }
impl Part {
    pub fn end(self) -> bool { matches!(self, Part::Head | Part::Foot) }
    pub fn boxed(self) -> bool { matches!(self, Part::Box(_)) }
}

/// A box beside the text: what it is, the place of its sign, from where to where it goes (x, y, how wide, how high), and whether it
/// stands behind the words, beside them or over them.
pub struct Framed { pub thing: Id, pub place: Place, pub frame: [i32; 4], pub depth: i8 }
impl Framed {
    fn holds(&self, x: i32, y: i32, more: i32) -> bool { let [left, top, wide, high] = self.frame; (left - more..left + wide + more).contains(&x) && (top - more..top + high + more).contains(&y) }
    /// Whether a point is as near as that to its edge.
    pub fn edged(&self, x: i32, y: i32, near: i32) -> bool { self.holds(x, y, near) && !self.holds(x, y, -near) }
}

/// The box of an item that can be ticked, and the paragraph it is before.
pub struct Boxed { pub paragraph: usize, pub x: i32, pub y: i32, pub high: i32 }

/// A line between two cells or beside one: the edge `nth` of the table's columns.
pub struct Border { pub columns: Rc<Columns>, pub nth: usize, /** Where the columns are measured from. */ pub left: i32, pub x: i32, pub y: i32, pub high: i32, pub part: Part }

/// A line that a list of contents has for a heading, by its place among those of `Contents`; `paragraph`: the list's title, `line`: which
/// of the heading's lines. No cursor stands on it.
pub struct Listed { pub paragraph: usize, pub head: usize, pub line: usize, pub y: i32, pub high: i32, pub from: i32, pub to: i32 }

/// A page with its lines.
pub struct Leaf { pub page: Page, pub spots: Vec<Spot>, pub listed: Vec<Listed>, pub boxes: Vec<Boxed>, pub borders: Vec<Border>, pub framed: Vec<Framed> }

/// How wide a box is with the room after it.
const BOX: i32 = 14 * POINT;

impl Leaf {
    pub fn new(set: &Setting, page: Page) -> Self {
        let mut leaf = Self { page: Page::default(), spots: Vec::new(), listed: Vec::new(), boxes: Vec::new(), borders: Vec::new(), framed: Vec::new() };
        let (left, top) = (page.sheet.left, page.top);
        let room = (left, page.sheet.width - page.sheet.right);
        for (part, puts) in [(Part::Text, &page.pieces), (Part::Note, &page.notes)] { for put in puts.iter().filter(|put| !put.again) {
            let (from, left) = (leaf.spots.len(), left + put.x);
            leaf.add(&put.piece, left, top + put.y, if page.strips.len() > 1 { (left, left + page.strips[put.strip].wide) } else { room }, part);
            for spot in &mut leaf.spots[from..] { spot.strip = put.strip; }
        } }
        // Where the pieces of the foot begin is told by the paragraphs.
        for (y, piece) in &page.ends { let from = leaf.spots.len(); leaf.add(piece, left, *y, room, Part::Head); for spot in &mut leaf.spots[from..] { if ends::of(&set.document.paragraphs[spot.paragraph]).is_some_and(|end| end.foot) { spot.part = Part::Foot; } } }
        leaf.page = page;
        leaf
    }

    fn add(&mut self, piece: &Piece, left: i32, y: i32, (from, to): (i32, i32), part: Part) {
        let (paragraph, line, x) = match &piece.what {
            What::Space | What::Edge(_) | What::Page | What::Column => return,
            What::Rule { nth, x, .. } => (*nth, None, left + x),
            What::Line { text, nth, .. } if text.head.is_some() => { if let Some(head) = text.head { self.listed.push(Listed { paragraph: text.paragraph, head, line: *nth, y, high: piece.high, from, to }); } return; }
            What::Line { text, nth, x } => (text.paragraph, Some((text.clone(), *nth)), left + x),
            What::Rows(band) => {
                for cell in &band.cells {
                    let (down, high) = band.span(cell);
                    let first = self.spots.len();
                    let (from, to) = (cell.cell.column as usize, (cell.cell.column + cell.cell.across.max(1)) as usize);
                    for nth in [from, to] { if nth == to || nth == 0 { self.borders.push(Border { columns: band.columns.clone(), nth, left, x: left + band.columns.edges[nth.min(band.columns.edges.len() - 1)], y: y + down, high, part }); } }
                    for (own, piece) in cell.placed() { self.add(piece, left, y + down + own, (left + cell.x, left + cell.x + cell.wide), part); }
                    // All of the cell is its lines'.
                    if let Some(spot) = self.spots.get_mut(first) { spot.above = y + down; }
                    if self.spots.len() > first { if let Some(spot) = self.spots.last_mut() { spot.below = y + down + high; } }
                }
                return;
            }
        };
        for sign in &piece.signs { if let (Sign::Box(_), Of::Item(_)) = (&sign.sign, sign.of) { self.boxes.push(Boxed { paragraph, x: left + sign.x, y, high: piece.high }); } }
        // Lines beside one another have the height of all, and each its own part of the room.
        let (mut high, mut from, mut to) = (piece.high, from, to);
        if let Some((text, nth)) = &line { let line = &text.lines[*nth]; if let Some((first, last)) = line.part { let begins = x - if *nth == 0 { text.stand.first } else { 0 }; (high, from, to) = (line.up + line.down, begins + first, begins + last); } }
        let boxes = line.as_ref().filter(|(_, nth)| *nth == 0).map(|(text, _)| text.clone());
        self.spots.push(Spot { paragraph, line, x, y, high, from, to, above: y, below: y + high, part, left, strip: 0 });
        let Some(text) = boxes else { return };
        for picture in &text.pictures {
            let Some(What::Rows(band)) = text.inside(picture).map(|piece| &piece.what) else { continue };
            let (left, top) = (x + picture.x, picture.top(y));
            self.framed.push(Framed { thing: picture.thing, place: Place { paragraph, at: Spot::byte(&text, picture.at) }, frame: [left, top, picture.wide, band.high()], depth: i8::from(picture.over()) - i8::from(picture.behind()) });
            for cell in &band.cells { for (own, piece) in cell.placed() { self.add(piece, left, top + own, (left, left + picture.wide), Part::Box(picture.thing)); } }
        }
    }

    /// The line a place is on.
    pub fn spot_of(&self, place: Place) -> Option<usize> { self.spots.iter().position(|spot| spot.paragraph == place.paragraph && spot.covers(place.at)) }

    /// The box at a point that lies over the others there; one behind the words only where there are none near.
    pub fn framed_at(&self, x: i32, y: i32) -> Option<&Framed> {
        let on = |spot: &Spot| !spot.part.boxed() && spot.words().is_some_and(|(from, to)| (from - 2 * POINT..to + 2 * POINT).contains(&x) && (spot.y..spot.y + spot.high).contains(&y));
        self.framed.iter().filter(|one| one.holds(x, y, 0)).max_by_key(|one| one.depth).filter(|one| one.depth >= 0 || !self.spots.iter().any(on))
    }
    /// The line at a point, or the one nearest to it, of those that `among` takes: in a box one of its own, in a margin one of the head or
    /// the foot that is there, elsewhere one of the text and the notes.
    pub fn spot_at(&self, x: i32, y: i32, among: &dyn Fn(&Spot) -> bool) -> Option<usize> {
        let end = if y < self.page.top { Some(Part::Head) } else if y >= self.page.top + self.page.high { Some(Part::Foot) } else { None };
        let mut all: Vec<usize> = (0..self.spots.len()).filter(|&nth| among(&self.spots[nth])).collect();
        let inside = self.framed_at(x, y).map(|one| Part::Box(one.thing));
        if all.iter().any(|&nth| Some(self.spots[nth].part) == inside) { all.retain(|&nth| Some(self.spots[nth].part) == inside); } else if all.iter().any(|&nth| !self.spots[nth].part.boxed()) { all.retain(|&nth| !self.spots[nth].part.boxed()); }
        let own = |nth: &usize| match end { Some(end) => self.spots[*nth].part == end, None => !self.spots[*nth].part.end() };
        if all.iter().any(own) { all.retain(own); } else if all.iter().any(|&nth| !self.spots[nth].part.end()) { all.retain(|&nth| !self.spots[nth].part.end()); }
        let far = |at: i32, from: i32, to: i32| if at < from { from - at } else { (at - to + 1).max(0) };
        if let (true, None, false) = (self.page.strips.len() > 1, end, inside.is_some()) {
            // Beside the lines of one column is that column, and not the next one. Notes stand below all of them.
            let on = |spot: &Spot| (spot.above..spot.below).contains(&y) && (spot.from..spot.to).contains(&x);
            let note = all.iter().copied().find(|&nth| self.spots[nth].part == Part::Note && on(&self.spots[nth]));
            let strip = note.map(|nth| self.spots[nth].strip).or_else(|| self.strip_at(x, y, &|strip| all.iter().any(|&nth| self.spots[nth].strip == strip)));
            if let Some(strip) = strip { all.retain(|&nth| self.spots[nth].strip == strip); }
        }
        all.into_iter().min_by_key(|&nth| { let spot = &self.spots[nth]; (far(y, spot.above, spot.below), far(x, spot.from, spot.to)) })
    }
    /// The strip of the page that a point is in, or the nearest one of those that `has` takes: one of the lowest that begin above it.
    fn strip_at(&self, x: i32, y: i32, has: &dyn Fn(usize) -> bool) -> Option<usize> {
        let (x, y, strips) = (x - self.page.sheet.left, y - self.page.top, &self.page.strips);
        let all = || (0..strips.len()).filter(|&nth| has(nth));
        let from = all().map(|nth| strips[nth].y).filter(|&from| from <= y).max().or_else(|| all().map(|nth| strips[nth].y).min())?;
        all().filter(|&nth| strips[nth].y == from).min_by_key(|&nth| Self::aside(&strips[nth], x))
    }
    fn aside(strip: &Strip, x: i32) -> i32 { if x < strip.x { strip.x - x } else { (x - strip.x - strip.wide).max(0) } }
    /// The strip whose lines follow those of another one, or come before them, of those that `has` takes: the next column, or the one
    /// nearest to `x` of those below.
    pub fn strip_beside(&self, from: usize, x: i32, down: bool, has: &dyn Fn(usize) -> bool) -> Option<usize> {
        let strips = &self.page.strips;
        let own = strips.get(from)?.y;
        let all = |beside: bool| (0..strips.len()).filter(move |&nth| has(nth) && (nth > from) == down && nth != from && (strips[nth].y == own) == beside);
        let near = |nth: &usize| nth.abs_diff(from);
        if let Some(next) = all(true).min_by_key(near) { return Some(next); }
        let level = strips[all(false).min_by_key(near)?].y;
        all(false).filter(|&nth| strips[nth].y == level).min_by_key(|&nth| Self::aside(&strips[nth], x - self.page.sheet.left))
    }
    /// The line of a list of contents at a point.
    pub fn listed_at(&self, x: i32, y: i32) -> Option<&Listed> { self.listed.iter().find(|one| (one.y..one.y + one.high).contains(&y) && (one.from..one.to).contains(&x)) }
    /// The box at a point.
    pub fn box_at(&self, x: i32, y: i32) -> Option<usize> { self.boxes.iter().find(|one| (one.x - POINT..one.x + BOX).contains(&x) && (one.y..one.y + one.high).contains(&y)).map(|one| one.paragraph) }
}

/// A line under a word of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Under { pub from: i32, pub to: i32, pub y: i32, pub size: u16, pub part: Part }

/// Where a cursor stands: how far from the sheet's left edge, and from where to where it goes down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret { pub x: i32, pub top: i32, pub bottom: i32 }

impl Spot {
    fn own(&self) -> Option<(&Text, &Line, bool)> { let (text, nth) = self.line.as_ref()?; Some((text, &text.lines[*nth], *nth + 1 == text.lines.len())) }
    // The byte a character of the paragraph is at.
    fn byte(text: &Text, at: usize) -> usize { text.at.get(at).map_or(text.bytes, |&at| at as usize) }

    // The same, but of what is not seen before it.
    fn begins(text: &Text, from: usize) -> usize { text.begins.binary_search_by_key(&from, |own| own.0).map_or_else(|_| Self::byte(text, from), |own| text.begins[own].1 as usize) }

    /// The first byte of the paragraph that is on this line, and the first one that is not.
    fn bytes(&self) -> (usize, usize) {
        let Some((text, nth)) = &self.line else { return (0, usize::MAX) };
        (if *nth == 0 { 0 } else { Self::begins(text, text.lines[*nth].from) }, text.lines.get(*nth + 1).map_or(usize::MAX, |next| Self::begins(text, next.from)))
    }
    /// Whether it holds a place: a line within the words of a picture that is not there has none of its own.
    pub fn held(&self) -> bool { let (from, to) = self.bytes(); from < to }
    pub fn covers(&self, at: usize) -> bool { let (from, to) = self.bytes(); (from..to).contains(&at) }
    pub fn first(&self) -> Place { Place { paragraph: self.paragraph, at: self.bytes().0 } }

    /// The last place on the line: the paragraph's end, before the space that parts it from the next one, after its last letter
    /// if something unseen follows it, or before that letter.
    pub fn last(&self) -> Place {
        let at = self.own().map_or(0, |(text, line, last)| {
            if last { return text.bytes; }
            let (first, next) = self.bytes();
            let end = Self::byte(text, line.to);
            if (line.spaced || line.to == line.from || text.chars.get(line.to) == Some(&'\n')) && end < next { return end; }
            let Some(at) = (line.from..line.to).rev().find(|&at| !mark(text.chars[at]) && Self::byte(text, at) < next) else { return first };
            let after = Self::begins(text, (at + 1..line.to).find(|&at| !mark(text.chars[at])).unwrap_or(line.to));
            if after < next { after } else { Self::byte(text, at).max(first) }
        });
        Place { paragraph: self.paragraph, at }
    }

    // How far from the line's beginning the character `at` of the paragraph is; a letter that is wider than the line ends with it.
    fn far(&self, text: &Text, line: &Line, sets: &[Set], at: usize, fonts: &mut Fonts) -> i32 { self.along(text, line, sets, at, fonts).min((self.to - self.x - line.x).max(0)) }
    fn along(&self, text: &Text, line: &Line, sets: &[Set], at: usize, fonts: &mut Fonts) -> i32 {
        let end = |sets: &[Set]| sets.last().map_or(0, |set| set.x + set.advance);
        // Between a letter and its accent, where something unseen is, it is after both.
        let at = if at > line.from && at < line.to { (at..line.to).find(|&at| !mark(text.chars[at])).unwrap_or(line.to) } else { at };
        if at >= line.to {
            // The hyphen is no letter of the text, and the spaces at a line's end are not on it.
            let own = &sets[..sets.partition_point(|set| set.at < line.to - line.from)];
            let more: i32 = (line.to..at).map(|at| fonts.width(' ', text.dress(at).way)).sum();
            let own = end(own);
            return own + more.min((self.to - self.x - line.x - own).max(0));
        }
        let at = at.saturating_sub(line.from);
        let next = sets.partition_point(|set| set.at <= at);
        let Some(own) = next.checked_sub(1).map(|own| sets[own].at) else { return 0 };
        let first = &sets[sets.partition_point(|set| set.at < own)];
        // Letters that are one glyph share it.
        let (ends, count) = sets.get(next).map_or((end(sets), line.to - line.from - own), |next| (next.x, next.at - own));
        first.x + ((ends - first.x) as i64 * (at - own) as i64 / count.max(1) as i64) as i32
    }

    /// Where the cursor stands at a byte of the paragraph.
    pub fn caret(&self, at: usize, fonts: &mut Fonts) -> Caret {
        let Some((text, line, _)) = self.own() else { return Caret { x: self.x, top: self.y, bottom: self.y + self.high } };
        let nth = text.nth(at);
        let (_, sets) = text.glyphs(line, fonts);
        let x = self.far(text, line, &sets, nth, fonts);
        // As high as the letter before it, or the one after.
        let dress = text.dress(if nth == text.lead { nth } else { nth - 1 }.max(line.from).min(line.to.max(line.from + 1) - 1));
        let (up, down) = lead(dress.way.size);
        let stands = self.y + line.up - dress.up;
        Caret { x: self.x + line.x + x, top: stands - up * 8 / 10, bottom: stands + down * 8 / 10 }
    }

    /// The place nearest to a point of the line.
    pub fn place(&self, x: i32, fonts: &mut Fonts) -> Place {
        let Some((text, line, last)) = self.own() else { return Place { paragraph: self.paragraph, at: 0 } };
        let (_, sets) = text.glyphs(line, fonts);
        // Of several spaces at the line's end all but the last have places on it.
        let spaces = if last || !line.spaced { 0 } else { text.chars[line.to..].iter().take_while(|&&ch| ch == ' ').count() };
        let x = x - self.x - line.x;
        // The words of a picture that is not there are one place; the number of a heading has none, but where it fills the line the
        // text begins behind it.
        let from = line.from.max(text.lead).min(line.to);
        let own = |at: usize| at == from || at == text.lead || !mark(text.chars[at]) && text.at[at] != text.at[at - 1];
        let near = (from..line.to + spaces.max(1)).filter(|&at| at == line.to || own(at)).min_by_key(|&at| (self.far(text, line, &sets, at, fonts) - x).abs()).unwrap_or(from);
        let (first, next) = self.bytes();
        let at = if near == from { first } else { Self::byte(text, near) };
        if near == line.to || at >= next { self.last() } else { Place { paragraph: self.paragraph, at } }
    }

    /// The stretch of the line that is selected, if some of it is between these places.
    pub fn selected(&self, from: Place, to: Place, fonts: &mut Fonts) -> Option<(i32, i32)> {
        if self.paragraph < from.paragraph || self.paragraph > to.paragraph { return None; }
        let (first, next) = self.bytes();
        let start = if self.paragraph == from.paragraph { from.at.max(first) } else { first };
        let (text, line, last) = match self.own() { Some(own) => own, None => return Some((self.x, self.to)) };
        let end = if self.paragraph == to.paragraph { to.at } else { usize::MAX };
        if start >= next || end < first { return None; }
        let (_, sets) = text.glyphs(line, fonts);
        let nth = |at: usize| text.nth(at);
        let left = self.far(text, line, &sets, nth(start), fonts);
        // The end of a paragraph is seen to be selected too.
        let right = if end >= next { self.far(text, line, &sets, line.to, fonts) + if last { 4 * POINT } else { 0 } } else { self.far(text, line, &sets, nth(end), fonts) };
        (right > left).then_some((self.x + line.x + left, (self.x + line.x + right).min(self.to)))
    }

    /// Whether some of the words between two places are on the line.
    pub fn has(&self, from: Place, to: Place) -> bool {
        if self.paragraph < from.paragraph || self.paragraph > to.paragraph { return false; }
        let (first, next) = self.bytes();
        (self.paragraph > from.paragraph || from.at < next) && (self.paragraph < to.paragraph || to.at > first)
    }
    /// The bytes of the paragraph that are on the line.
    pub fn held_bytes(&self) -> Range<usize> { let (from, to) = self.bytes(); from..to }
    /// Where a line under a word goes, if some of the word is on this line: from where to where, how far down the letters
    /// stand, and their size.
    pub fn under(&self, word: &Range<usize>, fonts: &mut Fonts) -> Option<Under> {
        let (text, line, _) = self.own()?;
        let place = |at: usize| Place { paragraph: self.paragraph, at };
        let (from, to) = self.selected(place(word.start), place(word.end), fonts)?;
        let nth = text.nth(word.start).clamp(line.from, line.to.max(line.from + 1) - 1);
        let dress = text.dress(nth);
        Some(Under { from, to, y: self.y + line.up - dress.up, size: dress.way.size, part: self.part })
    }

    /// Where its words are: what is beside pictures above them is not theirs, and how high.
    pub fn ground(&self) -> (i32, i32) { let gap = self.line.as_ref().map_or(0, |(text, nth)| text.lines[*nth].gap); (self.y + gap, self.high - gap) }
    /// From where to where the letters of the line go, without fonts to measure it anew: none if it has none.
    pub fn words(&self) -> Option<(i32, i32)> {
        let (text, line, _) = self.own()?;
        let first = text.sets.partition_point(|set| set.at < line.from);
        let own = text.sets[first..].iter().take_while(|set| set.at < line.to);
        let (from, to) = own.fold((i32::MAX, i32::MIN), |(from, to), set| (from.min(set.x), to.max(set.x + set.advance)));
        (from < to).then(|| (self.x + line.x, self.x + line.x + if line.wide > 0 { line.wide } else { to - from }))
    }
    /// The pictures on the line, and beside the first one those that are none of the words: each with what it is, its byte and its box (x, y,
    /// how wide, how high).
    pub fn pictures(&self, fonts: &mut Fonts) -> Vec<(&Shown, usize, [i32; 4])> {
        let Some((text, nth)) = &self.line else { return Vec::new() };
        let line = &text.lines[*nth];
        let own = |picture: &&Shown| if picture.aside() { *nth == 0 } else { (line.from..line.to).contains(&picture.at) };
        if !text.pictures.iter().any(|picture| own(&picture)) { return Vec::new(); }
        let (_, sets) = text.glyphs(line, fonts);
        text.pictures.iter().filter(own).map(|picture| {
            let (x, y) = if picture.aside() { (self.x + picture.x, picture.top(self.y)) } else { (self.x + line.x + self.far(text, line, &sets, picture.at, fonts), self.y + line.up + picture.y - picture.high) };
            (picture, Self::byte(text, picture.at), [x, y, picture.wide, picture.high])
        }).collect()
    }
}
