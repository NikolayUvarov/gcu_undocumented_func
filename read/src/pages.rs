//! The pages of a book on a screen of some lines and one column or two (266-APP-0274): which lines it shows from a place
//! on, and the way to the next and the one before. No system calls: tested on the host by tests/read_host.rs.
use crate::book::{self, Book, Place};
use crate::hyphen::Hyphens;
use crate::layout::{Kind, Laid, Line};
use alloc::vec::Vec;

/// Chapters kept laid out.
const KEPT: usize = 4;
/// Pages remembered to go back by.
const BACK: usize = 1000;

/// A line of the book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot { pub chapter: usize, pub line: usize }

/// How the text is set: a column's cells and lines, and how many columns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setting { pub width: usize, pub rows: usize, pub columns: usize }

/// The widest column, and the narrowest of two: a line longer than about 75 characters is hard to go on from.
const WIDEST: usize = 76;
const NARROWEST: usize = 56;
/// Cells between two columns.
pub const BETWEEN: usize = 6;

/// How a text is set in `cols` by `rows` cells, and the empty cells left of it; `as_is`: its lines as the file has them,
/// as wide as they are.
pub fn setting(cols: usize, rows: usize, as_is: bool) -> (Setting, usize) {
    let room = cols - 2 * (cols / 20).min(3).min(cols / 2);
    let (columns, width) = if as_is { (1, room) } else if room >= 2 * NARROWEST + BETWEEN { (2, ((room - BETWEEN) / 2).min(WIDEST)) } else { (1, room.min(WIDEST)) };
    (Setting { width: width.max(1), rows: rows.max(1), columns }, (cols - (columns * width + (columns - 1) * BETWEEN).min(cols)) / 2)
}

/// What the screen shows: the lines of each column, and the first line after them.
pub struct Page { pub columns: Vec<Vec<Spot>>, pub next: Option<Spot> }

pub struct Pager { setting: Setting, hyphens: Hyphens, laid: Vec<(usize, Laid)>, top: Spot, place: Place, back: Vec<Spot> }

impl Pager {
    pub fn new() -> Self { Self { setting: Setting::default(), hyphens: Hyphens::new(), laid: Vec::new(), top: Spot::default(), place: Place::default(), back: Vec::new() } }

    /// The place the page begins at: where it was gone to, or its first line.
    pub fn place(&self) -> Place { self.place }

    /// The book is laid out again: another width, or its text is taken apart another way. The place stays.
    pub fn set(&mut self, book: &dyn Book, setting: Setting) {
        self.setting = Setting { width: setting.width.max(1), rows: setting.rows.max(1), columns: setting.columns.max(1) };
        self.laid.clear();
        self.go(book, self.place);
    }

    pub fn setting(&self) -> Setting { self.setting }

    pub fn chapter(&mut self, book: &dyn Book, chapter: usize) -> &Laid {
        let at = match self.laid.iter().position(|laid| laid.0 == chapter) {
            Some(at) => at,
            None => {
                if self.laid.len() >= KEPT { self.laid.remove(0); }
                let (blocks, length) = book.chapter(chapter);
                self.laid.push((chapter, Laid::new(&blocks, length, self.setting.width, self.setting.rows, &self.hyphens)));
                self.laid.len() - 1
            }
        };
        &self.laid[at].1
    }

    pub fn line(&mut self, book: &dyn Book, spot: Spot) -> Option<Line> { self.chapter(book, spot.chapter).lines.get(spot.line).copied() }
    fn place_of(&mut self, book: &dyn Book, spot: Spot) -> Place { Place { chapter: spot.chapter, at: self.line(book, spot).map_or(0, |line| line.at) } }
    fn is_blank(&mut self, book: &dyn Book, spot: Spot) -> bool { self.line(book, spot).is_some_and(|line| line.kind == Kind::Blank) }

    fn after(&mut self, book: &dyn Book, spot: Spot) -> Option<Spot> {
        if spot.line + 1 < self.chapter(book, spot.chapter).lines.len() { return Some(Spot { line: spot.line + 1, ..spot }); }
        (spot.chapter + 1..book.chapters()).find(|&chapter| !self.chapter(book, chapter).lines.is_empty()).map(|chapter| Spot { chapter, line: 0 })
    }
    fn before(&mut self, book: &dyn Book, spot: Spot) -> Option<Spot> {
        if spot.line > 0 { return Some(Spot { line: spot.line - 1, ..spot }); }
        (0..spot.chapter).rev().find_map(|chapter| self.chapter(book, chapter).lines.len().checked_sub(1).map(|line| Spot { chapter, line }))
    }

    /// The page from the line `place` is on.
    pub fn go(&mut self, book: &dyn Book, place: Place) {
        let last = book.chapters().saturating_sub(1);
        let mut chapter = place.chapter.min(last);
        // A chapter with nothing in it has no page: the first after it that has something, or before it.
        if self.chapter(book, chapter).lines.is_empty() { chapter = (chapter + 1..=last).chain((0..chapter).rev()).find(|&other| !self.chapter(book, other).lines.is_empty()).unwrap_or(chapter); }
        let laid = self.chapter(book, chapter);
        let (line, at) = (laid.line_of(place.at), place.at.min(laid.length));
        (self.top, self.place) = (Spot { chapter, line }, Place { chapter, at });
        self.back.clear();
    }

    fn begin_at(&mut self, book: &dyn Book, top: Spot) { self.top = top; self.place = self.place_of(book, top); }

    /// What the screen shows now.
    pub fn page(&mut self, book: &dyn Book) -> Page { self.page_from(book, self.top) }

    fn page_from(&mut self, book: &dyn Book, top: Spot) -> Page {
        let mut columns = Vec::with_capacity(self.setting.columns);
        let mut next = Some(top).filter(|&top| self.line(book, top).is_some());
        for _ in 0..self.setting.columns {
            let mut column = Vec::with_capacity(self.setting.rows);
            while let Some(spot) = next {
                // A chapter that begins a page ends the column before it.
                if column.len() == self.setting.rows || spot.line == 0 && !column.is_empty() && !book.joined(spot.chapter) { break; }
                // A picture is not parted: it begins the next column if it does not fit in this one.
                if !column.is_empty() && self.line(book, spot).is_some_and(|line| line.kind == Kind::Picture && line.from == 0 && column.len() + line.to > self.setting.rows) { break; }
                if !(column.is_empty() && self.is_blank(book, spot)) { column.push(spot); }
                next = self.after(book, spot);
            }
            columns.push(column);
        }
        Page { columns, next }
    }

    /// The next page; whether there is one.
    pub fn next(&mut self, book: &dyn Book) -> bool {
        let Some(mut next) = self.page(book).next else { return false };
        while self.is_blank(book, next) { match self.after(book, next) { Some(after) => next = after, None => return false } }
        if self.back.len() == BACK { self.back.remove(0); }
        self.back.push(self.top);
        self.begin_at(book, next);
        true
    }

    /// The page before: the one this was come to from, or as many lines back.
    pub fn previous(&mut self, book: &dyn Book) -> bool {
        if let Some(top) = self.back.pop() { self.begin_at(book, top); return true; }
        // An empty line above the page is as good as on it.
        let mut was = self.top;
        while let Some(before) = self.before(book, was).filter(|&before| self.is_blank(book, before)) { was = before; }
        let top = self.up_from(book, was, self.setting.rows * self.setting.columns);
        let mut top = self.reaching(book, top, was);
        while top < was && self.is_blank(book, top) { match self.after(book, top) { Some(after) => top = after, None => break } }
        self.begin_at(book, top);
        top != was
    }

    // The first line from `top` on, before `to`, whose page goes on to `to` and does not begin within a picture: one that
    // did not fit in its column leaves the page shorter.
    fn reaching(&mut self, book: &dyn Book, top: Spot, to: Spot) -> Spot {
        let mut from = top;
        while from < to {
            if self.within(book, from) == 0 && self.page_from(book, from).next.is_none_or(|next| next >= to) { return from; }
            match self.after(book, from) { Some(after) => from = after, None => break }
        }
        // The line before `to`, from its beginning if it is a picture's.
        let Some(last) = self.before(book, to).filter(|_| top < to) else { return top };
        Spot { line: last.line - self.within(book, last), ..last }
    }

    // How many lines of its picture are before a line.
    fn within(&mut self, book: &dyn Book, spot: Spot) -> usize { self.line(book, spot).map_or(0, |line| if line.kind == Kind::Picture { line.from } else { 0 }) }

    // `lines` lines back from `spot`, but not past the start of a chapter that begins a page, unless `spot` is it.
    fn up_from(&mut self, book: &dyn Book, spot: Spot, lines: usize) -> Spot {
        let mut top = spot;
        for _ in 0..lines {
            if top != spot && top.line == 0 && !book.joined(top.chapter) { break; }
            match self.before(book, top) { Some(before) => top = before, None => break }
        }
        top
    }

    /// Some lines on, or back when `lines` is negative; whether anything moved.
    pub fn scroll(&mut self, book: &dyn Book, lines: isize) -> bool {
        let was = self.top;
        let mut top = was;
        if lines < 0 { top = self.up_from(book, was, lines.unsigned_abs()); }
        else {
            for _ in 0..lines {
                self.top = top;
                if self.page(book).next.is_none() { break; }
                match self.after(book, top) { Some(after) => top = after, None => break }
            }
        }
        self.begin_at(book, top);
        if top != was { self.back.clear(); }
        top != was
    }

    /// The last page.
    pub fn end(&mut self, book: &dyn Book) {
        let Some(chapter) = (0..book.chapters()).rev().find(|&chapter| !self.chapter(book, chapter).lines.is_empty()) else { return };
        let last = Spot { chapter, line: self.chapter(book, chapter).lines.len() - 1 };
        let top = self.up_from(book, last, self.setting.rows * self.setting.columns - 1);
        let top = if self.page_from(book, top).next.is_some() || self.within(book, top) > 0 { self.reaching(book, top, Spot { line: last.line + 1, ..last }) } else { top };
        self.back.clear();
        self.begin_at(book, top);
    }

    /// Whether the character at `place` is on the screen.
    pub fn shows(&mut self, book: &dyn Book, place: Place) -> bool {
        let spot = Spot { chapter: place.chapter, line: self.chapter(book, place.chapter).line_of(place.at) };
        self.page(book).columns.iter().flatten().any(|&shown| shown == spot)
    }

    /// The page with `place` on it, a little below its top when it is not on this one.
    pub fn show(&mut self, book: &dyn Book, place: Place) {
        if self.shows(book, place) { return; }
        self.go(book, place);
        let (was, mut top) = (self.top, self.up_from(book, self.top, (self.setting.rows / 4).min(3)));
        // With lines above it a picture may not fit any more.
        while top < was && !self.page_from(book, top).columns.iter().flatten().any(|&shown| shown == was) { match self.after(book, top) { Some(after) => top = after, None => break } }
        self.begin_at(book, top);
    }

    /// How far the reader is, in thousandths: the end when the last line is shown.
    pub fn thousandths(&mut self, book: &dyn Book) -> usize {
        if self.page(book).next.is_none() { return 1000; }
        let place = self.place;
        let length = self.chapter(book, place.chapter).length;
        book::thousandths(book, place, length)
    }

    pub fn go_thousandths(&mut self, book: &dyn Book, thousandths: usize) {
        if thousandths >= 1000 { return self.end(book); }
        let place = book::at_thousandths(book, thousandths, |chapter| self.chapter(book, chapter).length);
        self.go(book, place);
    }
}
