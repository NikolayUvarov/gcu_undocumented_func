//! The pages of a book on a screen of some lines and one column or two (266-APP-0274): which lines it shows from a place
//! on, and the way to the next and the one before. A page is of cells, or of pixels and set in fonts (266-APP-0325).
//! No system calls: tested on the host by tests/read_host.rs and read_page_host.rs.
use crate::book::{self, Book, Look, Place};
use crate::fonts::Fonts;
use crate::hyphen::Hyphens;
use crate::layout::{Kind, Laid, Line};
use crate::typeset::{self, Measures};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

/// Chapters kept laid out.
const KEPT: usize = 4;
/// Pages remembered to go back by.
const BACK: usize = 1000;

/// A line of the book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot { pub chapter: usize, pub line: usize }

/// How the text is set: a column's cells and lines, and how many columns; with a `size` of an em, its pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setting { pub width: usize, pub rows: usize, pub columns: usize, pub size: u16 }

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
    (Setting { width: width.max(1), rows: rows.max(1), columns, size: 0 }, (cols - (columns * width + (columns - 1) * BETWEEN).min(cols)) / 2)
}

/// What the screen shows: the lines of each column, and the first line after them.
pub struct Page { pub columns: Vec<Vec<Spot>>, pub next: Option<Spot> }

pub struct Pager { setting: Setting, /** Pages are set in the book's own fonts, if it brings any. */ own: bool, hyphens: Hyphens, fonts: Option<Rc<RefCell<Fonts>>>, laid: Vec<(usize, Laid)>, top: Spot, place: Place, back: Vec<Spot> }

impl Pager {
    pub fn new() -> Self { Self { setting: Setting::default(), own: false, hyphens: Hyphens::new(), fonts: None, laid: Vec::new(), top: Spot::default(), place: Place::default(), back: Vec::new() } }

    /// The place the page begins at: where it was gone to, or its first line.
    pub fn place(&self) -> Place { self.place }

    /// The book is laid out again: another width, or its text is taken apart another way. The place stays.
    pub fn set(&mut self, book: &dyn Book, setting: Setting) {
        self.setting = Setting { width: setting.width.max(1), rows: setting.rows.max(1), columns: setting.columns.max(1), ..setting };
        self.laid.clear();
        self.go(book, self.place);
    }

    pub fn setting(&self) -> Setting { self.setting }
    /// The book's own fonts are to be used, or ours alone; it is set again after.
    pub fn use_own(&mut self, own: bool) { self.own = own; }
    pub fn uses_own(&self) -> bool { self.own }
    /// What there is to say of the fonts read since the last time.
    pub fn said(&self) -> Vec<String> { self.fonts.as_ref().map_or(Vec::new(), |fonts| core::mem::take(&mut fonts.borrow_mut().said)) }

    /// The fonts pages are set in, made when they are first asked for.
    pub fn fonts(&mut self) -> Rc<RefCell<Fonts>> { self.fonts.get_or_insert_with(|| Rc::new(RefCell::new(Fonts::new()))).clone() }
    // The height of a line of text.
    fn high(&self) -> usize { if self.setting.size > 0 { Measures::new(self.setting.size).lead } else { 1 } }

    pub fn chapter(&mut self, book: &dyn Book, chapter: usize) -> &Laid {
        let at = match self.laid.iter().position(|laid| laid.0 == chapter) {
            Some(at) => at,
            None => {
                if self.laid.len() >= KEPT { self.laid.remove(0); }
                let (blocks, length) = book.chapter(chapter);
                let Setting { width, rows, size, .. } = self.setting;
                let laid = if size > 0 { let own = self.own; let fonts = self.fonts(); let mut fonts = fonts.borrow_mut(); fonts.of_book(book.fonts(), own); typeset::set_in(book, &blocks, length, (width, rows), size, &self.hyphens, &mut fonts) } else { Laid::new(&blocks, length, width, rows, &self.hyphens) };
                self.laid.push((chapter, laid));
                self.laid.len() - 1
            }
        };
        &self.laid[at].1
    }

    pub fn line(&mut self, book: &dyn Book, spot: Spot) -> Option<Line> { self.chapter(book, spot.chapter).lines.get(spot.line).copied() }
    fn place_of(&mut self, book: &dyn Book, spot: Spot) -> Place { Place { chapter: spot.chapter, at: self.line(book, spot).map_or(0, |line| line.at) } }
    fn is_blank(&mut self, book: &dyn Book, spot: Spot) -> bool { self.line(book, spot).is_some_and(|line| line.kind == Kind::Blank) }

    // A line of a title.
    fn heads(&mut self, book: &dyn Book, spot: Spot) -> bool { let laid = self.chapter(book, spot.chapter); laid.lines.get(spot.line).is_some_and(|line| line.kind == Kind::Text && matches!(laid.blocks[line.block].look, Look::Title | Look::Subtitle)) }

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
            let (mut column, mut used) = (Vec::new(), 0);
            while let Some(spot) = next {
                let Some(line) = self.line(book, spot) else { break };
                // A chapter that begins a page ends the column before it.
                if !column.is_empty() && used + line.high > self.setting.rows || spot.line == 0 && !column.is_empty() && !book.joined(spot.chapter) { break; }
                // A picture is not parted: it begins the next column if it does not fit in this one.
                if !column.is_empty() && line.kind == Kind::Picture && line.from == 0 && used + line.to * line.high > self.setting.rows { break; }
                if !(column.is_empty() && line.kind == Kind::Blank) { column.push(spot); used += line.high; }
                next = self.after(book, spot);
            }
            // A title at the foot goes with what it is of.
            if next.is_some_and(|next| next.line > 0 && !self.heads(book, next)) {
                let own = column.iter().rposition(|&spot| !self.heads(book, spot) && !self.is_blank(book, spot)).map_or(0, |last| last + 1);
                if own > 0 && column[own..].iter().any(|&spot| self.heads(book, spot)) { next = Some(column[own]); column.truncate(own); }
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
        let mut top = self.up_over(book, was, self.setting.rows * self.setting.columns);
        // A line higher than the page is a page.
        if top == was { top = self.before(book, was).unwrap_or(was); }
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
    fn up_from(&mut self, book: &dyn Book, spot: Spot, mut lines: usize) -> Spot { self.up_while(book, spot, &mut |_| { let more = lines > 0; lines = lines.saturating_sub(1); more }) }
    // As many of them as take no more than `high`.
    fn up_over(&mut self, book: &dyn Book, spot: Spot, mut high: usize) -> Spot { self.up_while(book, spot, &mut |line| match high.checked_sub(line.high) { Some(left) => { high = left; true } None => false }) }
    fn up_while(&mut self, book: &dyn Book, spot: Spot, more: &mut dyn FnMut(&Line) -> bool) -> Spot {
        let mut top = spot;
        while top == spot || top.line > 0 || book.joined(top.chapter) {
            match self.before(book, top).filter(|&before| self.line(book, before).is_some_and(|line| more(&line))) { Some(before) => top = before, None => break }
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
        let own = self.line(book, last).map_or(1, |line| line.high);
        let top = self.up_over(book, last, (self.setting.rows * self.setting.columns).saturating_sub(own));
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
        let (was, mut top) = (self.top, self.up_over(book, self.top, (self.setting.rows / 4).min(3 * self.high())));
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
