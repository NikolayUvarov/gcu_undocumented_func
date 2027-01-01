//! What stands one below another (258-APP-0343): lines of paragraphs with the room between them, beside them what they stand
//! in, and the rows of tables. They are made as they are asked for, so that a long document is never set as a whole. No system
//! calls: tested on the host by tests/write_pdf_host.rs.
use super::around::Round;
use super::table::{self, Band, Table};
use super::text::{Notch, Shown, Stand, Text, Turn, BELOW, GAP, LEAST};
use super::*;
use crate::containers::{begins, List};
use crate::contents;
use crate::docx::parts;
use crate::ends;
use crate::signs::BULLETS;
use crate::site::{Across, Down, Wrap};
use crate::styles::allowed;
use crate::usual::{self, Around};
use crate::walls;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::faces::Fonts;

/// How far a quote and an item are set in.
const QUOTE: i32 = 14 * POINT;
const ITEM: i32 = 24 * POINT;
const NOTE: i32 = 14 * POINT;
/// The room between a program's text and the end of its shade.
const PAD: i32 = 5 * POINT;

/// A stripe behind a piece, as high as the piece is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side { pub x: i32, pub wide: i32, pub colour: u32 }

/// What a sign begins: the numbers of items and of notes are not of one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Of { Item(Id), Note(Id) }

/// What an item or a note begins with, before its first line: where it is, and which of them it is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed { pub x: i32, /** The room it has. */ room: i32, /** And before it. */ before: i32, /** Its list has signs of its own. */ own: bool, pub sign: Sign, pub of: Of, pub way: Way }
impl Signed {
    /// The sign of an item has the letters and the size its first words have of their own. One that needs more room begins earlier,
    /// and is smaller if there is still too little.
    fn like(&mut self, set: &Setting, paragraph: &Paragraph, small: bool, fonts: &mut Fonts) {
        let look = paragraph.rich.runs.iter().map(|run| run.look).find(|look| look.object == 0).filter(|look| matches!(self.of, Of::Item(_)) && look.marks & CODE == 0 && (look.font, look.size) != (None, None));
        if look.is_none() && !self.own { return; }
        let look = look.unwrap_or_default();
        let body = Style::body(set.document);
        if let Some(font) = look.font { self.way.face = body.face_of(font); }
        if let Some(size) = look.size { self.way.size = noted(i32::from(size) * 4 / 5, small) as u16; }
        let chars: Vec<char> = match &self.sign { Sign::Number(text) => text.chars().collect(), _ => return };
        let (wide, before) = (fonts.set(&chars, &|_| self.way).1 + POINT * 2, self.before);
        self.x -= (wide - self.room).clamp(0, before);
        if wide > self.room + before { self.way.size = (i64::from(self.way.size) * i64::from(self.room + before) / i64::from(wide)).max(1) as u16; }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sign { Bullet(char), Number(String), Box(bool), Note(String) }

#[derive(Clone)]
pub enum What {
    Space,
    /** What follows begins a page. */ Page,
    /** What follows begins a column. */ Column,
    /** The line above a paragraph with its room, or the one below. */ Edge(bool),
    /** A line of a paragraph, whose left edge is at `x`. */ Line { text: Rc<Text>, nth: usize, x: i32 },
    /** The paragraph that is a line across the page. */ Rule { nth: usize, x: i32, wide: i32 },
    /** Rows of a table that belong together. */ Rows(Box<Band>),
}

/// `holds`: the next one is to stand on the same page.
#[derive(Clone)]
pub struct Piece { pub high: i32, pub what: What, pub sides: Vec<Side>, pub signs: Vec<Signed>, pub holds: bool, pub notes: Vec<Id>, /** The lines and the ground of its paragraph. */ pub round: Option<Rc<Round>> }

impl Piece {
    /// How much of a page it needs at the least: a line with pictures beside it that go on beside the next ones has room for them.
    pub fn needs(&self) -> i32 { match &self.what { What::Line { text, nth, .. } => { let line = &text.lines[*nth]; let own = if line.joined { line.up + line.down } else { self.high }; if *nth == 0 { text.hangs().max(own) } else { own } } _ => self.high } }
    pub fn space(high: i32, sides: Vec<Side>, holds: bool) -> Self { Self { high, what: What::Space, sides, signs: Vec::new(), holds, notes: Vec::new(), round: None } }
    /// The line of a frame above what stands in it, or below.
    pub fn edge(opens: bool, round: &Rc<Round>, sides: Vec<Side>, holds: bool) -> Self { Self { high: if opens { round.above() } else { round.below() }, what: What::Edge(opens), round: Some(round.clone()), ..Self::space(0, sides, holds) } }
    /// Which paragraph a page is of that begins with it: where nothing but the end of a section is left of one, the next.
    pub fn front(&self) -> Option<usize> {
        let over = matches!(&self.what, What::Line { text, nth, .. } if *nth > 0 && nth + 1 == text.lines.len() && text.lines[*nth].wide == 0);
        self.paragraph().map(|nth| nth + usize::from(over))
    }
    /// Which paragraph it is of; the room between them is of none.
    pub fn paragraph(&self) -> Option<usize> { match &self.what { What::Line { text, .. } => Some(text.paragraph), What::Rule { nth, .. } => Some(*nth), What::Rows(band) => band.cells.iter().flat_map(|cell| &cell.pieces).find_map(Piece::paragraph), _ => None } }
    fn turn(turn: Turn) -> Self { Self { what: match turn { Turn::Page => What::Page, Turn::Column => What::Column }, ..Self::space(0, Vec::new(), false) } }
    /// Room, and nothing that is seen on its own.
    pub fn bare(&self) -> bool { matches!(self.what, What::Space | What::Edge(_)) }
    /// The pictures that begin with it and are none of the words, those in its cells too; where it stands, and to `each` where they do.
    pub fn floats(&self, left: i32, y: i32, each: &mut dyn FnMut(&Text, &Shown, i32, i32)) {
        match &self.what {
            What::Line { text, nth: 0, x } => for picture in text.pictures.iter().filter(|picture| picture.aside()) { each(text, picture, left + x + picture.x, picture.top(y)); },
            What::Rows(band) => for cell in &band.cells { let (down, _) = band.span(cell); for (own, piece) in cell.placed() { piece.floats(left, y + down + own, each); } },
            _ => {}
        }
    }
    fn some(&self, what: &dyn Fn(&Text) -> bool) -> bool { match &self.what { What::Line { text, .. } => what(text), What::Rows(band) => band.cells.iter().flat_map(|cell| &cell.pieces).chain(band.heads.iter().flat_map(|heads| heads.iter())).any(|piece| piece.some(what)), _ => false } }
    /// Whether some of its words are numbers that only the pages tell.
    pub fn counted(&self) -> bool { self.some(&Text::counted) }
    /// Whether boxes stand beside its words.
    pub fn boxes(&self) -> bool { self.some(&|text| !text.inside.is_empty()) }
    /// What must have room below it on its page: the line that closes its frame.
    pub fn closes(&self) -> i32 { match &self.round { Some(round) if !matches!(self.what, What::Edge(false)) => round.below(), _ => 0 } }
    /// The notes its words name.
    pub fn named(&self) -> Vec<Id> { if let What::Rows(band) = &self.what { band.notes() } else { self.notes.clone() } }
}

/// Where paragraphs stand: from `x` on, so wide; the paragraphs `range`, of whose containers `depth` are around all of them.
#[derive(Clone, Debug)]
pub struct Place { pub range: Range<usize>, pub depth: usize, pub x: i32, pub wide: i32, pub small: bool, /** How lines stand that do not say it themselves. */ pub align: Align }

impl Place { /** It is a cell of a table or a page's head or foot: the room of its first and its last paragraph is within it. */ fn cell(&self, set: &Setting) -> bool { self.depth.checked_sub(1).is_some_and(|depth| matches!(set.document.paragraphs[self.range.start].within.get(depth), Some(Frame::Cell(_) | Frame::Box(_) | Frame::End(_)))) } }

#[derive(Clone)]
pub struct Flow { place: Place, /** The next paragraph. */ at: usize, /** The one before it that is seen, the room below it, and whether it holds the next. */ before: Option<(usize, i32, bool)>, table: Option<Table>, /** The list of contents that goes on: its paragraph, and the heading from which on its next line is. */ list: Option<(usize, usize)>, /** The frame the last paragraph stands in, and the bars beside it. */ round: Option<(Rc<Round>, Vec<Side>)>, ready: VecDeque<Piece>, /** Signs whose line is still to come. */ signs: Vec<Signed>, /** Pictures at the edges of the text that what comes next stands beside. */ hung: Vec<Hung>, /** How far that is below where the first of them was met. */ down: i32, /** How far below the sheet's upper edge the next piece will stand, if that is known. */ pub far: Option<i32>, /** Nothing stands on its page yet. */ pub bare: bool, /** How much farther down a head or a foot may go. */ left: Option<i32>, /** The paragraph that goes on with a line of its own, as it was. */ rest: Option<(Rc<Text>, usize)> }

/// A picture that the words leave room for: from where to where it is across, and where there are no words; and from where to where it
/// goes down.
#[derive(Clone, Copy)]
struct Hung { x: [i32; 2], takes: [i32; 2], from: i32, to: i32 }
/// The farthest that the words of an item begin behind a long sign, in dots among letters of 11 points.
const FARTHEST: i32 = 200;
/// Farther than any page goes.
const ENDLESS: i32 = i32::MAX / 4;

/// A paragraph's place within its containers.
struct Inner { x: i32, wide: i32, sides: Vec<Side>, signs: Vec<Signed>, /** Which of its containers is a cell. */ cell: Option<usize> }

/// How far an item's text is from the item's edge.
fn step(set: &Setting, item: &Item, small: bool) -> i32 {
    // A figure is 0.57 of an em wide, and a point and a space follow; a quarter is before them.
    let size = Style::body(set.document).size.max(11 * 16);
    let needs = match set.numbers.wide(item.list) { Some([_, wide]) => wide as i32 * 15 / 100 + 10, None => if List::of(item) == List::Numbers { set.numbers.widest(item.list) as i32 * 9 + 10 } else { 19 } };
    let own = needs.min(FARTHEST) * POINT * i32::from(size) / (11 * 16);
    if small { own.max(ITEM) * 3 / 4 } else { own.max(ITEM) }
}

/// The containers of a paragraph from `depth` on, down to a table's cell.
fn inner(set: &Setting, nth: usize, place: &Place) -> Inner { within(set, nth, place, usize::MAX) }
/// The same of its first `most` containers.
fn within(set: &Setting, nth: usize, place: &Place, most: usize) -> Inner {
    let paragraphs = &set.document.paragraphs;
    let within = &paragraphs[nth].within;
    let mut inner = Inner { x: place.x, wide: place.wide, sides: Vec::new(), signs: Vec::new(), cell: None };
    let way = Style::body(set.document).way();
    let mut lists = 0;
    for (depth, frame) in within.iter().enumerate().take(most).skip(place.depth) {
        let begins = begins(paragraphs, nth, depth);
        let step = match frame {
            Frame::Quote(_) => { inner.sides.push(Side { x: inner.x, wide: 3 * POINT / 2, colour: BAR }); QUOTE }
            Frame::Item(item) => {
                let step = step(set, item, place.small);
                let own = set.numbers.wide(item.list).is_some();
                let before = if own { step.min(if place.small { ITEM * 3 / 4 } else { ITEM }) / 4 } else { step / 4 };
                if begins {
                    let sign = match set.numbers.said(item) {
                        Some(said) => { let mut all = said.chars(); match (all.next(), all.next()) { (Some(one), None) => Sign::Bullet(one), _ => Sign::Number(said.into_owned()) } }
                        None => item.ticked.map_or(Sign::Bullet(BULLETS[lists % BULLETS.len()]), Sign::Box),
                    };
                    inner.signs.push(Signed { x: inner.x + before, room: if own { step - before } else { step * 3 / 4 }, before, own, sign, of: Of::Item(item.item), way });
                }
                lists += 1;
                step
            }
            Frame::Note(id) => { if begins { inner.signs.push(Signed { x: inner.x, room: NOTE, before: NOTE / 3, own: false, sign: Sign::Note(format!("{}", set.notes.get(id).map_or(0, |note| note.0))), of: Of::Note(*id), way }); } NOTE }
            Frame::Cell(_) => { inner.cell = Some(depth); break; }
            Frame::Box(_) | Frame::End(_) => 0,
        };
        // In a narrow place the words are left what they need at the least, or half of it.
        let step = step.min((inner.wide - 12 * POINT).max(inner.wide / 2));
        inner.x += step;
        inner.wide = (inner.wide - step).max(12 * POINT);
    }
    inner
}

/// What of a paragraph's kind is not on paper.
pub fn unseen(paragraph: &Paragraph) -> bool { matches!(paragraph.kind, Kind::Html | Kind::Matter | Kind::Kept) }

/// Whether a paragraph's first line can begin elsewhere than the others: a picture among its words does not.
pub fn leads(document: &Document, paragraph: &Paragraph) -> bool {
    let picture = paragraph.rich.runs.first().is_some_and(|run| matches!(document.get(run.look.object), Some(Thing::Image { site: None, .. })) || document.figure(run.look.object).is_some_and(|figure| figure.site.is_none()));
    !picture && paragraph.kind != Kind::Code
}

/// Where the lines around a paragraph are: around all of it, with a first line that begins before the others and an item's sign.
fn round(set: &Setting, paragraph: &Paragraph, inner: &Inner) -> Round {
    let [left, right, first] = set_in(set, paragraph);
    let left = left.min((inner.wide - 12 * POINT).max(0));
    let from = inner.signs.iter().map(|sign| sign.x).last().into_iter().chain([inner.x + left + first.min(0).max(-left)]).min().unwrap_or(inner.x);
    let to = inner.x + left + (inner.wide - left - right).max(12 * POINT);
    Round::new(&set.document.boxed(paragraph.walls), from, to - from)
}

/// How far a paragraph is set in: from the left, the right, and its first line.
fn set_in(set: &Setting, paragraph: &Paragraph) -> [i32; 3] {
    let stands = usual::stands(&set.document.styles, paragraph);
    let [left, right, first] = [stands.left, stands.right, stands.first].map(|tenths| long(tenths.unwrap_or(0).into()));
    [left, right, if leads(set.document, paragraph) { first.max(-left) } else { 0 }]
}

impl Flow {
    pub fn new(place: Place) -> Self { Self { at: place.range.start, place, before: None, table: None, list: None, round: None, ready: VecDeque::new(), signs: Vec::new(), hung: Vec::new(), down: 0, far: None, bare: false, left: None, rest: None } }

    /// What goes on below this, in columns of its own.
    pub fn after(&self, place: Place) -> Self { Self { before: self.before, ..Self::new(place) } }
    /// What is made from now on is so wide. What was made and was not given yet, behind what the page holds back, is made again, if none of
    /// it has pictures beside it: a paragraph that goes on is set anew from its next line on. A table that has begun stays as it is.
    pub fn widen(&mut self, set: &Setting, held: &mut VecDeque<Piece>, wide: i32, fonts: &mut Fonts) {
        if core::mem::replace(&mut self.place.wide, wide) == wide || !self.hung.is_empty() { return; }
        let mut next = self.table.as_ref().and_then(Table::fresh).map(|first| (first, None));
        for piece in held.iter().chain(&self.ready) {
            next = match &piece.what {
                What::Space | What::Edge(_) => continue,
                What::Line { text, nth, .. } if text.head.is_none() && !text.pictures.iter().any(Shown::aside) => Some((text.paragraph, (*nth > 0).then(|| (text.clone(), *nth)))),
                What::Rule { nth, .. } => Some((*nth, None)),
                What::Rows(band) if band.fresh => Some((band.columns.first, None)),
                _ => None,
            };
            break;
        }
        let Some((first, rest)) = next else { return };
        *self = Self { rest, far: self.far, ..Self::new(Place { range: first..self.place.range.end, ..self.place }) };
        held.clear();
        // What stands before it was there already, but for the line above a frame.
        let on = self.rest.is_some();
        while let Some(piece) = self.next(set, fonts) { if !matches!(piece.what, What::Space | What::Page | What::Column) && !(on && matches!(piece.what, What::Edge(_))) { held.push_back(piece); break; } }
    }

    /// Whether boxes stand beside what is made and was not given yet.
    pub fn boxes(&self) -> bool { self.ready.iter().any(Piece::boxes) || self.table.as_ref().is_some_and(Table::boxes) }
    /// The paragraph that comes next, or goes on, up to this one; those that are not seen are none.
    pub fn front(&self, set: &Setting, end: usize) -> Option<usize> {
        if let Some(nth) = self.ready.iter().find_map(Piece::front) { return Some(nth); }
        let table = self.table.as_ref().filter(|table| !table.over());
        if let Some(nth) = table.map(|table| table.end() - 1).or(self.list.map(|list| list.0)) { return Some(nth); }
        (self.used()..end).find(|&nth| !unseen(&set.document.paragraphs[nth]) && !set.is_apart(nth))
    }
    /// What it has taken of the document: the paragraphs before this one.
    pub fn used(&self) -> usize { self.table.as_ref().map_or(self.at, Table::end) }

    /// The document has so many paragraphs now.
    pub fn ends(&mut self, count: usize) { self.place.range.end = count; }

    /// All there is: a note's without the room around it, a cell's with that of its paragraphs.
    pub fn whole(set: &Setting, place: Place, fonts: &mut Fonts) -> Vec<Piece> { Self::filled(set, place, i32::MAX, None, fonts) }
    /// As much of it as goes into such a height; `far`: how far below the sheet's upper edge it begins, if that is known.
    pub fn filled(set: &Setting, place: Place, most: i32, far: Option<i32>, fonts: &mut Fonts) -> Vec<Piece> {
        let mut flow = Self::new(place);
        (flow.far, flow.bare) = (far, far.is_some());
        let (mut all, mut high, mut low) = (Vec::new(), 0i32, 0);
        while let Some(piece) = { flow.left = (most < i32::MAX).then(|| most - high); flow.next(set, fonts) } {
            if matches!(piece.what, What::Page | What::Column) { continue; }
            // What stands beside the words of a line goes no farther either, and has its room below the last of them.
            let needs = high.saturating_add(piece.needs());
            if needs > most { if low > high { all.push(Piece::space((low + BELOW).min(most) - high, Vec::new(), false)); } return all; }
            (high, low) = (high + piece.high, low.max(needs));
            (flow.far, flow.bare) = (far.map(|far| far + high), false);
            all.push(piece);
        }
        // Behind a table there is none.
        let table = |nth: usize| set.document.paragraphs[nth].within[flow.place.depth..].iter().any(|frame| matches!(frame, Frame::Cell(_)));
        if let Some((nth, below, _)) = flow.before { if below > 0 && flow.place.cell(set) && !table(nth) { all.push(Piece::space(below, Vec::new(), false)); } }
        all
    }

    pub fn next(&mut self, set: &Setting, fonts: &mut Fonts) -> Option<Piece> {
        loop {
            if let Some(piece) = self.ready.pop_front() { return Some(self.given(piece)); }
            if let Some(table) = &mut self.table {
                if let Some(mut piece) = table.next(set, fonts) { piece.signs = core::mem::take(&mut self.signs); return Some(piece); }
                self.at = table.end();
                self.before = Some((self.at - 1, 8 * POINT, false));
                self.table = None;
                continue;
            }
            if let Some((nth, from)) = self.list { self.listed(set, nth, from, fonts); continue; }
            if self.at >= self.place.range.end && self.round.is_some() { self.shut(); continue; }
            if self.at >= self.place.range.end { if self.hung.is_empty() { return None; } self.clear(); continue; }
            self.paragraph(set, fonts);
        }
    }

    // What comes next is not in the frame of the last paragraph.
    fn shut(&mut self) {
        let Some((round, sides)) = self.round.take() else { return };
        if round.below() > 0 { self.ready.push_back(Piece::edge(false, &round, sides, self.before.is_some_and(|before| before.2))); }
    }
    // Where the next piece will be, from where the first picture beside it was met.
    fn below(&self) -> i32 { self.down + self.ready.iter().map(|piece| piece.high).sum::<i32>() }
    // What comes next has no pictures beside it: it is below them.
    fn clear(&mut self) {
        let Some(to) = self.hung.iter().map(|one| one.to).max() else { return };
        let left = to - self.below();
        if left > 0 { self.ready.push_back(Piece::space(left, Vec::new(), false)); } else if self.ready.is_empty() { (self.hung, self.down) = (Vec::new(), 0); }
    }
    // Pieces beside a picture stand on its page, down to the last one.
    fn given(&mut self, mut piece: Piece) -> Piece {
        let Some(from) = self.hung.first().map(|one| one.from) else { return piece };
        let to = self.hung.iter().map(|one| one.to).max().unwrap_or(0);
        piece.holds |= self.down >= from && self.down + piece.high < to;
        self.down += piece.high;
        if self.down >= to { (self.hung, self.down) = (Vec::new(), 0); }
        piece
    }
    // The pictures of a paragraph that are none of its words. One that words stand beside is below those that are there already.
    // `begins`: where its first line does; `page`: how high all may be that stand beside one another; `held`: they
    // stand in a cell or a note, whose words have no others beside them.
    fn hangs(&mut self, text: &mut Text, (x, wide): (i32, i32), begins: i32, page: i32, held: bool) {
        while !self.hung_up(text, (x, wide), begins, page, held) {}
    }
    // Whether each has its place now. In a head or a foot one that would go farther down than these may takes no room: it is behind
    // the words, and the others are placed anew.
    fn hung_up(&mut self, text: &mut Text, (x, wide): (i32, i32), begins: i32, page: i32, held: bool) -> bool {
        // How far across each is, and how far below the top of the paragraph, or of the sheet.
        for picture in &mut text.pictures {
            let Some(site) = picture.site else { continue };
            let from = match site.across { Across::Left => x, Across::Middle => x + (wide - picture.wide) / 2, Across::Right => x + wide - picture.wide, Across::At(n) => x + long(n.into()) };
            let takes = picture.takes();
            let from = if held && takes { from.clamp(x, x + (wide - picture.wide).max(0)) } else { from };
            picture.text = [x - begins, wide];
            (picture.x, picture.fixed) = (from - begins, !takes && matches!(site.down, Down::Sheet(_)));
            picture.y = match site.down {
                // At the top of a page it may begin in the margin.
                Down::Lower(n) if takes => long(n.into()).clamp(if self.bare { -self.far.unwrap_or(0) } else { 0 }, (page - picture.high).max(0)),
                // Where that is not known it is at its paragraph.
                Down::Sheet(n) if takes => self.far.map_or(0, |far| {
                    // On a page that has nothing yet it may begin in the margin, and there is no room before a paragraph.
                    let begins = far + if self.bare { 0 } else { self.ready.iter().map(|piece| piece.high).sum::<i32>() };
                    (long(n.into()) - begins).clamp(if self.bare { -far } else { 0 }, (page - picture.high).max(0))
                }),
                Down::Lower(n) | Down::Sheet(n) => long(n.into()),
            };
        }
        if !text.pictures.iter().any(|picture| picture.takes()) { return true; }
        let top = self.below();
        let mut all = self.hung.clone();
        let lower: Vec<i32> = text.pictures.iter().map(|picture| picture.y).collect();
        let place = |all: &mut Vec<Hung>, top: i32, text: &mut Text| for (picture, lower) in text.pictures.iter_mut().zip(&lower).filter(|(picture, _)| picture.takes()) {
            let Some(site) = picture.site else { continue };
            let (from, to) = (begins + picture.x, begins + picture.x + picture.wide);
            // Two that say how far across they are stand as near to each other as that is.
            let gap = if matches!(site.across, Across::At(_)) { 0 } else { GAP };
            let free = |y: i32| all.iter().filter(|one| one.to > y && one.from < y + picture.high).all(|one| one.x[1] + gap <= from || to + gap <= one.x[0]);
            let first = top + lower;
            let mut lows: Vec<i32> = core::iter::once(first).chain(all.iter().map(|one| one.to).filter(|&to| to > first)).collect();
            lows.sort_unstable();
            let y = lows.into_iter().find(|&y| free(y)).unwrap_or(first);
            picture.y = y - top;
            let takes = [if matches!(site.wrap, Wrap::Right | Wrap::Apart) { -ENDLESS } else { from - GAP }, if matches!(site.wrap, Wrap::Left | Wrap::Apart) { ENDLESS } else { to + GAP }];
            all.push(Hung { x: [from, to], takes, from: y, to: y + picture.high + BELOW });
        };
        place(&mut all, top, text);
        let begun = self.hung.first().map_or(top, |one| one.from);
        if !self.hung.is_empty() && all.iter().map(|one| one.to).max().unwrap_or(0) - begun > page {
            // There is no page that has room for all of them.
            self.clear();
            let top = self.below();
            all = self.hung.clone();
            place(&mut all, top, text);
        }
        if let Some(left) = self.left {
            let from: i32 = self.ready.iter().map(|piece| piece.high).sum();
            if let Some(over) = text.pictures.iter_mut().find(|picture| picture.takes() && from + picture.y + picture.high > left) { over.loose = true; return false; }
        }
        self.hung = all;
        true
    }
    // What the pictures there take of a paragraph's room, whose text stands from `x` on and is so wide; and how many of its bars and of its
    // signs stand before them.
    fn notches(&self, set: &Setting, nth: usize, (x, wide): (i32, i32), left: i32) -> (Vec<Notch>, [usize; 2]) {
        let (top, mut fixed) = (self.below(), [usize::MAX; 2]);
        let all = self.hung.iter().filter(|one| one.to > top).map(|one| {
            let mut notch = Notch { left: one.takes[0] - x, right: one.takes[1] - x, from: one.from - top, to: one.to - top };
            // There is no room for words at its left.
            if one.takes[0] - self.place.x < LEAST && one.takes[1] < ENDLESS {
                // What stands before the picture stays where it is; what this one stands in beside that goes to the side with it.
                let edge = (self.place.depth..=set.document.paragraphs[nth].within.len()).map(|most| within(set, nth, &self.place, most)).take_while(|inner| inner.x <= one.x[0]).last().unwrap_or_else(|| within(set, nth, &self.place, self.place.depth));
                fixed = [fixed[0].min(edge.sides.len()), fixed[1].min(edge.signs.len())];
                (notch.left, notch.right) = (-ENDLESS, one.takes[1] - edge.x - left.min(0));
            }
            // At its right neither.
            if self.place.x + self.place.wide - one.takes[1] < LEAST { notch.right = ENDLESS; }
            notch
        }).filter(|notch| notch.right > 0 && notch.left < wide).collect();
        (all, fixed)
    }

    // The room before a paragraph; in a list whose items stand close there is none.
    fn space(&mut self, set: &Setting, nth: usize, above: i32, inner: &Inner) {
        let Some((before, below, holds)) = self.before else { if above > 0 && self.place.cell(set) { self.ready.push_back(Piece::space(above, Vec::new(), true)); } return };
        let (a, b) = (&set.document.paragraphs[before].within, &set.document.paragraphs[nth].within);
        let same = shared(a, b);
        // Two of one kind that say so have none of their own between them.
        let (one, other) = (&set.document.paragraphs[before], &set.document.paragraphs[nth]);
        let none = |of: &Paragraph, room: i32| if usual::close(&set.document.styles, of) { 0 } else { room };
        let (below, above) = if usual::alike(one, other) { (none(one, below), none(other, above)) } else { (below, above) };
        let list = |frames: &[Frame]| match frames.get(same) { Some(Frame::Item(item)) => Some(*item), _ => None };
        let close = match (list(a), list(b)) {
            (Some(a), Some(b)) => a.list == b.list && !a.loose,
            // Within one item, or a list that begins in one.
            _ => a[..same].iter().rev().find_map(|frame| match frame { Frame::Item(item) => Some(!item.loose), Frame::Cell(_) | Frame::Note(_) | Frame::Box(_) | Frame::End(_) => Some(false), _ => None }).unwrap_or(false),
        };
        // What the two say themselves is so there as well.
        let says = |nth: usize| allowed(&set.document.paragraphs[nth], set.document.paragraphs[nth].own);
        let near = |nth: usize| usual::around(&set.document.paragraphs[nth]) == Around::Close;
        let own = [Some(below).filter(|_| !near(before) || says(before).below.is_some()), Some(above).filter(|_| !near(nth) || says(nth).above.is_some())];
        let high = if !close { above.max(below) } else { own.into_iter().flatten().max().unwrap_or(above.min(below) / 4) };
        // The bars of the quotes both stand in go on.
        let quotes = |frames: &[Frame]| frames.iter().skip(self.place.depth).filter(|frame| matches!(frame, Frame::Quote(_))).count();
        let sides = inner.sides[..quotes(&b[..same]).min(inner.sides.len())].to_vec();
        if high > 0 { self.ready.push_back(Piece::space(high, sides, holds)); }
    }

    fn paragraph(&mut self, set: &Setting, fonts: &mut Fonts) {
        let nth = self.at;
        let paragraph = &set.document.paragraphs[nth];
        // Notes stand at the foot of the page they are named on, boxes beside what calls them, heads and feet in the margins.
        if self.place.depth == 0 && if self.place.small { ends::of(paragraph).is_some() } else { set.is_apart(nth) } { self.at += 1; return; }
        let mut inner = inner(set, nth, &self.place);
        let own = inner.signs.len();
        // One that is there for the end of a section alone has no room of its own.
        let alone = !self.place.small && !paragraph.within.iter().any(Frame::cages) && parts::alone(set.document, nth);
        let round = (paragraph.walls != 0 && !alone && inner.cell.is_none() && walls::takes(paragraph)).then(|| Rc::new(round(set, paragraph, &inner)));
        self.signs.append(&mut inner.signs);
        let style = Style::of(&set.document.styles, paragraph, self.place.small);
        let turn = if paragraph.page.on() || style.page && inner.cell.is_none() && paragraph.kind != Kind::Rule { Some(Turn::Page) } else { set.turn(nth).filter(|_| !self.place.small && self.place.depth == 0) };
        // Whether it goes on with the frame of the one before it.
        let goes = turn.is_none() && self.round.as_ref().zip(round.as_ref()).is_some_and(|((was, _), now)| was.same(now));
        if !goes && (inner.cell.is_some() || !unseen(paragraph)) { self.shut(); }
        let page = |flow: &mut Self| if let Some(turn) = turn { flow.clear(); flow.ready.push_back(Piece::turn(turn)) };
        if let Some(depth) = inner.cell {
            page(self);
            self.clear();
            self.space(set, nth, 0, &inner);
            // Beside other columns it stands out no farther than the room of its cells.
            let (sheet, &Place { x, wide, .. }) = (&set.sheet, &self.place);
            let out = (!self.place.small && !self.place.cell(set)).then(|| if wide < sheet.wide() { [x - table::ASIDE, x + wide + table::ASIDE] } else { [table::EDGE - sheet.left, sheet.width - sheet.left - table::EDGE] });
            self.table = Some(Table::new(set, nth..self.place.range.end, depth, &inner.sides, inner.x, inner.wide, self.place.small, out, fonts));
            return;
        }
        self.at += 1;
        if unseen(paragraph) { return; }
        page(self);
        let listed = contents::levels(paragraph).is_some_and(|levels| set.contents.next(0, levels).is_some());
        if listed || matches!(paragraph.kind, Kind::Code | Kind::Rule) { self.clear(); }
        if listed {
            self.list = Some((nth, 0));
            // A list without a title begins with its first line; the cursor has a place there.
            if paragraph.text().is_empty() && self.signs.is_empty() {
                let line = Paragraph { within: paragraph.within.clone(), end: paragraph.end, ..Paragraph::default() };
                let mut text = Text::made(set, nth, &line, self.place.small, inner.wide);
                text.lay(set, inner.wide, 0, Align::Left, fonts);
                self.ready.push_back(Piece { what: What::Line { text: Rc::new(text), nth: 0, x: inner.x }, ..Piece::space(0, Vec::new(), true) });
                return;
            }
        }
        let count = self.ready.len();
        if !alone { self.space(set, nth, style.before, &inner); }
        if let (true, Some((was, _)), Some(now), Some(gap)) = (goes && self.ready.len() > count, &self.round, &round, self.ready.back_mut()) { gap.round = Some(if was.ground == now.ground { now.clone() } else { Rc::new(now.between(was)) }); }
        if let Some(round) = &round {
            if !goes && round.above() > 0 { self.ready.push_back(Piece::edge(true, round, inner.sides.clone(), true)); }
            self.round = Some((round.clone(), inner.sides.clone()));
        }
        let heading = listed || matches!(paragraph.kind, Kind::Heading(_)) || crate::series::stays(set.document, nth);
        if !alone { self.before = Some((nth, style.after, heading)); }
        // Pictures are placed by the text's own edges, not by those of a list or a quotation.
        let around = (self.place.x, self.place.wide);
        let Inner { x, wide, sides, .. } = inner;
        let mut signs = core::mem::take(&mut self.signs);
        for sign in &mut signs { sign.like(set, paragraph, self.place.small, fonts); }
        if paragraph.kind == Kind::Rule {
            self.ready.push_back(Piece { high: style.up + style.down, what: What::Rule { nth, x, wide }, sides, signs, holds: false, notes: Vec::new(), round: None });
            return;
        }
        let align = [paragraph.align, self.place.align].into_iter().find(|align| *align != Align::Own).unwrap_or(style.align);
        let [left, right, first] = set_in(set, paragraph);
        // Set in farther than there is room for, it has the last of that.
        let left = left.min((wide - 12 * POINT).max(0));
        let room = Stand { x, wide, left, right, first };
        let (x, wide) = (x + left, (wide - left - right).max(12 * POINT));
        let first = first.min(wide / 2).max(-left);
        let stand = Stand { first, ..room };
        let mut shaded = sides.clone();
        let (left, room) = if paragraph.kind == Kind::Code { shaded.push(Side { x, wide, colour: SHADE }); (x + PAD, (wide - 2 * PAD).max(POINT)) } else { (x, wide) };
        let mut text = Text::new(set, nth, self.place.small, room);
        text.stand = stand;
        text.boxed(set, fonts);
        let held = paragraph.within.iter().any(|frame| matches!(frame, Frame::Cell(_) | Frame::Note(_) | Frame::Box(_)));
        self.hangs(&mut text, around, left + first, set.high(), held);
        let (notches, [bars, own_signs]) = self.notches(set, nth, (left, room), stand.left);
        text.notches = notches;
        if let Some((was, line)) = self.rest.take() { text.goes_on(&was, line); signs.clear(); }
        text.lay(set, room, first, align, fonts);
        if let Some(turn) = text.turns.first { self.ready.insert(count, Piece::turn(turn)); }
        let over = text.lines.first().map_or(0, |line| line.over);
        if over > 0 {
            let count = signs.len();
            for sign in &mut signs[count - own.min(count)..].iter_mut().skip(own_signs) { sign.x += over; }
            for piece in self.ready.iter_mut().rev().take_while(|piece| matches!(piece.what, What::Space | What::Edge(true))).take(1 + usize::from(!goes && round.is_some())) { for side in piece.sides.iter_mut().skip(bars) { side.x += over; } }
        }
        if paragraph.kind == Kind::Code { self.ready.push_back(Piece::space(PAD, shaded.clone(), true)); }
        self.lines(text, (left, first), (&shaded, bars), signs, heading, round);
        if let (true, Some(piece)) = (alone, self.ready.back_mut()) { piece.high = 0; }
        if paragraph.kind == Kind::Code { self.ready.push_back(Piece::space(PAD, shaded, false)); }
    }

    // The next line of a list of contents, or what stands below the last one.
    fn listed(&mut self, set: &Setting, nth: usize, from: usize, fonts: &mut Fonts) {
        let paragraph = &set.document.paragraphs[nth];
        let body = Paragraph { within: paragraph.within.clone(), ..Paragraph::default() };
        let style = Style::of(&set.document.styles, &body, self.place.small);
        let Some(head) = contents::levels(paragraph).and_then(|levels| set.contents.next(from, levels)) else {
            self.list = None;
            self.before = Some((nth, style.after, false));
            return;
        };
        self.list = Some((nth, head + 1));
        let Inner { x, wide, sides, .. } = { let inner = inner(set, nth, &self.place); self.space(set, nth, 0, &inner); inner };
        self.before = Some((nth, twips(contents::BELOW), false));
        let one = &set.contents.heads[head];
        let line = Paragraph { rich: Rich::plain(&one.line()), ..body };
        let left = long(i32::from(one.level - 1) * contents::STEP).min((wide - 12 * POINT).max(0));
        // In a narrow place the words have half of it at the least.
        let right = long(contents::APART).min((wide - left) / 2);
        let room = wide - left - right;
        let mut text = Text::listed(set, nth, head, &line, self.place.small, room);
        text.stand = Stand { x, wide, left, right, first: 0 };
        text.lay(set, room, 0, Align::Left, fonts);
        self.lines(text, (x + left, 0), (&sides, usize::MAX), Vec::new(), false, None);
    }

    // The lines of a paragraph: where they begin, and how much farther the first one does; and what is behind them, of which the first
    // `bars` stand before pictures at their left.
    fn lines(&mut self, text: Text, (left, first): (i32, i32), (sides, bars): (&[Side], usize), mut signs: Vec<Signed>, heading: bool, round: Option<Rc<Round>>) {
        let text = Rc::new(text);
        let count = text.lines.len();
        for (nth, line) in text.lines.iter().enumerate().skip(text.rest.0) {
            // Neither the first line nor the last one stands alone on a page.
            let holds = heading || line.joined || count > 1 && (nth == 0 || nth + 2 == count);
            let mut notes: Vec<Id> = text.notes.iter().filter(|note| (line.from..line.to).contains(&note.0)).map(|note| note.1).collect();
            // Those of the words in its boxes too.
            if nth == 0 { for (_, piece) in &text.inside { notes.extend(piece.named()); } }
            self.ready.push_back(Piece { high: if line.joined { 0 } else { line.up + line.down }, what: What::Line { text: text.clone(), nth, x: if nth == 0 { left + first } else { left } }, sides: sides.iter().enumerate().map(|(nth, side)| Side { x: side.x + if nth < bars { 0 } else { line.over }, ..*side }).collect(), signs: core::mem::take(&mut signs), holds, notes, round: round.clone() });
            if let Some(&(_, turn)) = text.turns.within.iter().find(|turn| turn.0 == line.to) { self.ready.push_back(Piece::turn(turn)); }
        }
        if let Some(turn) = text.turns.last { self.ready.push_back(Piece::turn(turn)); }
    }
}

/// The least width that some paragraphs of a cell can stand in, and the one they need to be on whole lines.
pub fn widths(set: &Setting, place: &Place, fonts: &mut Fonts) -> (i32, i32) {
    let (mut least, mut most, mut at) = (0, 0, place.range.start);
    while at < place.range.end {
        let inner = inner(set, at, place);
        let aside = inner.x - place.x;
        let own = if let Some(depth) = inner.cell {
            let (end, own) = Table::widths(set, at..place.range.end, depth, inner.wide, place.small, fonts);
            at = end;
            own
        } else {
            let paragraph = &set.document.paragraphs[at];
            at += 1;
            if unseen(paragraph) { continue; }
            let text = Text::new(set, at - 1, place.small, inner.wide);
            let [left, right, first] = set_in(set, paragraph);
            let own = text.widths(set, [left, first.max(-left)], fonts);
            let more = left + right + first.max(0);
            if paragraph.kind == Kind::Code { (own.0.min(own.1) + 2 * PAD, own.1 + 2 * PAD) } else { (own.0 + more, own.1 + more) }
        };
        (least, most) = (least.max(own.0 + aside), most.max(own.1 + aside));
    }
    (least, most)
}
