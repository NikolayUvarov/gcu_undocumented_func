//! The pages of a PDF file on the screen (266-APP-0331): on a strip one below another, or whole ones side by side; how
//! large and turned how, what of them is in sight, what of them was drawn and what is to be drawn next. No system calls:
//! tested on the host by tests/read_sheets_host.rs.
use crate::book::Place;
use crate::fonts::{mixed, Dots, Fonts, Way};
use crate::page::{self, Area, Colours, Linked, Painted};
use crate::pdf::draw::{self, Store};
use crate::pdf::pages::{Document, Entry, Page, Spot, Target};
use crate::reflow::{Texts, LINKS};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

/// How large pages are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zoom { /** As wide as the screen, but no larger than is good to read. */ #[default] Auto, Width, /** As much as there is room for, two beside one another where they fit. */ Whole, /** Of 100, which is the size on paper where an inch has 96 dots. */ Percent(u16) }

impl Zoom {
    pub fn name(self) -> String { match self { Zoom::Auto => String::from("auto"), Zoom::Width => String::from("width"), Zoom::Whole => String::from("whole"), Zoom::Percent(n) => format!("{}", n) } }
    pub fn named(name: &str) -> Option<Self> { Some(match name { "auto" => Zoom::Auto, "width" => Zoom::Width, "whole" => Zoom::Whole, _ => Zoom::Percent(name.parse().ok().filter(|n| PERCENTS.contains(n))?) }) }
}

/// The sizes gone through by steps.
pub const PERCENTS: [u16; 17] = [25, 33, 50, 67, 75, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 600, 800];
/// Dots a point has at 100 %.
const PAPER: f64 = 96.0 / 72.0;
/// The most dots a point has when nobody asked for more: letters of 11 points are as large as a text's in `read` then.
const COMFORT: f64 = 1.75;
/// The most dots a side of a page has.
const LONGEST: f64 = (1 << 20) as f64;
/// Dots between two pages, and what is left above a place that is gone to.
const GAP: usize = 10;
const ABOVE: i64 = 8;
/// Dots of a line, by which the arrows and the wheel move.
pub const LINE: isize = 40;
/// A page of no more dots is drawn at once; of a larger one the squares in sight.
const AT_ONCE: usize = 5 << 19;
const SQUARE: usize = 1024;
/// Dots kept of what was drawn, at least.
const KEPT: usize = 6 << 20;
/// Parts of a page's height that a place counts.
const PARTS: i64 = 10_000;
/// Pages whose links are kept.
const LINKED: usize = 32;

/// A row of the strip: its pages, and where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row { first: usize, count: usize, top: i64, high: i64 }
impl Row { fn end(&self) -> i64 { self.top + self.high } }

/// A part of a page to be drawn: the page's size in dots, and the box of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece { pub page: usize, pub size: (usize, usize), pub turn: u8, pub area: [i32; 4] }

struct Tile { piece: Piece, dots: Vec<u32>, /** When it was last in sight. */ seen: u64 }

/// A page in sight: where on the screen its left upper corner is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sight { pub page: usize, pub x: i64, pub y: i64, pub size: (usize, usize) }

pub struct Sheets {
    pub book: Rc<Document>,
    pub contents: Vec<Entry>,
    /// The texts of its pages, and what was found in them last: a page, and the boxes of it.
    pub texts: Rc<Texts>,
    pub hit: Option<(usize, Vec<[f32; 4]>)>,
    zoom: Zoom,
    turn: u8,
    /// The dots there are for pages.
    screen: (usize, usize),
    rows: Vec<Row>,
    /// How far down the strip the screen is, and how far to the right of its middle.
    top: i64,
    side: i64,
    tiles: Vec<Tile>,
    /// Counts what was painted and drawn, and what it was when the screen was last painted.
    clock: u64,
    painted: u64,
    store: Rc<RefCell<Store>>,
    links: BTreeMap<usize, Vec<([f64; 4], Target)>>,
}

impl Sheets {
    pub fn new(book: Document, zoom: Zoom, turn: u8) -> Self {
        let contents = book.contents();
        let zoom = if let Zoom::Percent(n) = zoom { Zoom::Percent(n.clamp(PERCENTS[0], PERCENTS[PERCENTS.len() - 1])) } else { zoom };
        let (book, store) = (Rc::new(book), Rc::<RefCell<Store>>::default());
        let texts = Rc::new(Texts::new(book.clone(), store.clone()));
        Self { book, contents, texts, hit: None, zoom, turn: turn % 4, screen: (0, 0), rows: Vec::new(), top: 0, side: 0, tiles: Vec::new(), clock: 0, painted: 0, store, links: BTreeMap::new() }
    }

    pub fn count(&self) -> usize { self.book.pages.len() }
    pub fn zoom(&self) -> Zoom { self.zoom }
    pub fn turn(&self) -> u8 { self.turn }

    // A page as it is turned here.
    fn page(&self, nth: usize) -> Page { let mut page = self.book.pages[nth].clone(); page.turned = (page.turned + self.turn) % 4; page }
    fn points(&self, nth: usize) -> (f64, f64) { let (w, h) = self.book.pages[nth].size(); if self.turn % 2 == 1 { (h, w) } else { (w, h) } }

    // Whether whole pages stand two in a row: the second page is taken for what most are.
    fn is_double(&self) -> bool {
        if self.zoom != Zoom::Whole || self.count() < 2 { return false; }
        let ((w, h), (wide, high)) = (self.points(1), self.screen);
        2.0 * w * high as f64 / h + GAP as f64 <= wide as f64
    }

    /// Dots that a point of a page has.
    fn scale(&self, nth: usize, double: bool) -> f64 {
        let ((w, h), (wide, high)) = (self.points(nth), (self.screen.0.max(1) as f64, self.screen.1.max(1) as f64));
        let scale = match self.zoom {
            Zoom::Auto => (wide / w).min(COMFORT),
            Zoom::Width => wide / w,
            Zoom::Whole => (high / h).min(if double { (wide - GAP as f64) / 2.0 } else { wide } / w),
            Zoom::Percent(n) => n as f64 / 100.0 * PAPER,
        };
        scale.min(LONGEST / w.max(h))
    }

    fn dots(&self, nth: usize, double: bool) -> (usize, usize) {
        let ((w, h), scale) = (self.points(nth), self.scale(nth, double));
        ((w * scale + 0.5) as usize, (h * scale + 0.5) as usize)
    }
    fn size(&self, nth: usize) -> (usize, usize) { let (w, h) = self.dots(nth, self.is_double()); (w.max(1), h.max(1)) }

    // The rows, made again when the screen, the size or the turn is another; the place at the top stays there.
    fn lay(&mut self, place: Place) {
        let double = self.is_double();
        self.rows.clear();
        let (mut first, mut top) = (0, 0);
        while first < self.count() {
            // The first of many stands alone, as a book's cover does.
            let count = if double && (first > 0 || self.count() == 2) { 2.min(self.count() - first) } else { 1 };
            let high = (first..first + count).map(|nth| self.size(nth).1).max().unwrap_or(1) as i64;
            self.rows.push(Row { first, count, top, high });
            top += high + GAP as i64;
            first += count;
        }
        self.go(place);
    }

    /// Takes the dots there are for pages; whether they are others than before.
    pub fn resize(&mut self, screen: (usize, usize)) -> bool {
        if self.screen == screen && !self.rows.is_empty() { return false; }
        let place = self.place();
        self.screen = (screen.0.max(1), screen.1.max(1));
        self.lay(place);
        true
    }

    pub fn set(&mut self, zoom: Zoom, turn: u8) {
        let place = self.place();
        let was = self.widest();
        let turned = self.turn != turn % 4;
        (self.zoom, self.turn) = (zoom, turn % 4);
        self.lay(place);
        self.side = if turned { 0 } else { self.side * self.widest() / was.max(1) };
        self.within();
    }

    /// The size a step larger or smaller; whether there is one.
    pub fn step(&mut self, larger: bool) -> bool {
        let now = self.percent();
        // What fits the screen may be a little beside a step.
        let next = if larger { PERCENTS.iter().find(|&&n| n > now) } else { PERCENTS.iter().rev().find(|&&n| n < now) };
        if let Some(&next) = next { self.set(Zoom::Percent(next), self.turn); }
        next.is_some()
    }

    /// How large the page in the middle of the screen is, of 100.
    pub fn percent(&self) -> u16 { if self.rows.is_empty() { return 100; } (self.scale(self.current().start, self.is_double()) / PAPER * 100.0 + 0.5) as u16 }

    fn total(&self) -> i64 { self.rows.last().map_or(0, Row::end) }
    fn high(&self) -> i64 { self.screen.1 as i64 }
    fn lowest(&self) -> i64 { (self.total() - self.high()).max(0) }
    // The first row that ends below a dot of the strip.
    fn row_at(&self, y: i64) -> usize { self.rows.partition_point(|row| row.end() <= y).min(self.rows.len().saturating_sub(1)) }
    fn row_of(&self, page: usize) -> usize { self.rows.partition_point(|row| row.first <= page).saturating_sub(1) }
    fn wide(&self, row: &Row) -> i64 { (row.first..row.first + row.count).map(|nth| self.size(nth).0 as i64).sum::<i64>() + (row.count as i64 - 1) * GAP as i64 }
    fn widest(&self) -> i64 { self.seen().map(|row| self.wide(row)).max().unwrap_or(1) }
    // The rows in sight.
    fn seen(&self) -> impl Iterator<Item = &Row> { let end = self.top + self.high(); self.rows[self.row_at(self.top).min(self.rows.len())..].iter().take_while(move |row| row.top < end) }

    fn within(&mut self) {
        self.top = self.top.clamp(0, self.lowest());
        let over = ((self.widest() - self.screen.0 as i64 + 1) / 2).max(0);
        self.side = self.side.clamp(-over, over);
    }

    /// The place at the top of the screen: a page, and how far down it, of ten thousand.
    pub fn place(&self) -> Place {
        let Some(row) = self.rows.get(self.row_at(self.top)) else { return Place::default() };
        Place { chapter: row.first, at: ((self.top - row.top).max(0) * PARTS / row.high) as usize }
    }
    pub fn go(&mut self, place: Place) {
        let Some(row) = self.rows.get(self.row_of(place.chapter)) else { return };
        self.top = row.top + (place.at.min(PARTS as usize) as i64 * row.high + PARTS - 1) / PARTS;
        self.within();
    }
    pub fn go_to(&mut self, spot: Spot) {
        if self.rows.is_empty() || spot.page >= self.count() { return; }
        let row = self.rows[self.row_of(spot.page)];
        self.top = row.top;
        if let Some(top) = spot.top.filter(|_| self.zoom != Zoom::Whole) {
            let page = self.page(spot.page);
            let y = draw::placed(&page, self.scale(spot.page, self.is_double())).at(page.shown[0], top).1;
            self.top += (y.clamp(0.0, row.high as f64) as i64 - ABOVE).max(0);
        }
        self.within();
    }

    // Where a box of a page's text is on the page as it is shown, in dots.
    fn boxed(&self, page: usize, area: [f32; 4]) -> [i64; 4] {
        let own = draw::placed(&self.book.pages[page], 1.0).back().map_or([0.0; 4], |back| back.around(area.map(f64::from)));
        draw::placed(&self.page(page), self.scale(page, self.is_double())).around(own).map(|n| n as i64)
    }
    // How far down the strip a page begins.
    fn top_of(&self, page: usize) -> i64 { let row = &self.rows[self.row_of(page)]; row.top + (row.high - self.size(page).1 as i64) / 2 }

    /// The first page in sight, and whether a box of it is on the screen or below it.
    pub fn below(&self) -> (usize, impl Fn([f32; 4]) -> bool + '_) {
        let page = self.rows.get(self.row_at(self.top)).map_or(0, |row| row.first);
        let from = if self.rows.is_empty() { 0 } else { self.top - self.top_of(page) };
        (page, move |area| from <= 0 || { let area = self.boxed(page, area); (area[1] + area[3]) / 2 >= from })
    }
    /// Whether a box of a page is at a place or below it.
    pub fn is_below(&self, place: Place, area: [f32; 4]) -> bool {
        if self.rows.is_empty() || place.chapter >= self.count() { return true; }
        let (row, area) = (&self.rows[self.row_of(place.chapter)], self.boxed(place.chapter, area));
        self.top_of(place.chapter) + (area[1] + area[3]) / 2 >= row.top + place.at as i64 * row.high / PARTS
    }

    /// The place at the top of the screen with a box of a page, or the page, there.
    pub fn place_of(&self, page: usize, area: Option<[f32; 4]>) -> Place {
        let Some(area) = area.filter(|_| self.zoom != Zoom::Whole && page < self.count()) else { return Place { chapter: page, at: 0 } };
        let high = self.rows[self.row_of(page)].high;
        Place { chapter: page, at: ((self.boxed(page, area)[1] - ABOVE).clamp(0, high) * PARTS / high) as usize }
    }

    /// Whether some boxes of a page are all on the screen.
    pub fn sees(&self, page: usize, areas: &[[f32; 4]]) -> bool {
        let Some(sight) = self.sights(false).into_iter().find(|sight| sight.page == page) else { return false };
        areas.iter().all(|&area| { let [left, top, right, bottom] = self.boxed(page, area); sight.x + left >= 0 && sight.x + right <= self.screen.0 as i64 && sight.y + top >= 0 && sight.y + bottom <= self.high() })
    }
    /// Moves so far that some boxes of a page are on the screen, with something above and below them.
    pub fn show(&mut self, page: usize, areas: &[[f32; 4]]) {
        if self.sees(page, areas) || self.rows.is_empty() || page >= self.count() { return; }
        let all = areas.iter().map(|&area| self.boxed(page, area)).reduce(|all, one| [all[0].min(one[0]), all[1].min(one[1]), all[2].max(one[2]), all[3].max(one[3])]).unwrap_or_default();
        self.top = if self.zoom == Zoom::Whole { self.rows[self.row_of(page)].top } else { self.top_of(page) + all[1] - self.high() / 3 };
        self.side = 0;
        self.within();
        // On a page wider than the screen it is moved to the side as well.
        if let Some(sight) = self.sights(false).into_iter().find(|sight| sight.page == page) {
            let (left, right, wide) = (sight.x + all[0], sight.x + all[2], self.screen.0 as i64);
            if left < 0 || right > wide { self.side = ((left + right) / 2 - wide / 2).min(left - ABOVE); self.within(); }
        }
    }

    /// The pages of the row that is in the middle of the screen.
    pub fn current(&self) -> core::ops::Range<usize> { self.rows.get(self.row_at(self.top + self.high() / 2)).map_or(0..0, |row| row.first..row.first + row.count) }

    /// How far the reader is, in thousandths: the end when it is in sight.
    pub fn thousandths(&self) -> usize { let lowest = self.lowest(); if self.top >= lowest { 1000 } else { (self.top * 1000 / lowest) as usize } }
    pub fn go_thousandths(&mut self, thousandths: usize) { self.top = (thousandths.min(1000) as i64 * self.lowest() + 999) / 1000; self.within(); }

    /// A screen on, so that no line is passed over and a page begins at the top where it can; whether there was more.
    pub fn next(&mut self) -> bool {
        let (was, end) = (self.top, self.top + self.high());
        let Some(row) = self.rows.iter().find(|row| row.end() > end) else { return false };
        self.top = if row.top > self.top { row.top } else { (self.top + self.leap()).min(row.end() - self.high()) };
        self.within();
        self.top > was
    }
    pub fn previous(&mut self) -> bool {
        let was = self.top;
        let Some(row) = self.rows.iter().rev().find(|row| row.top < was) else { return false };
        self.top = if row.high > self.high() { (was - self.leap()).min(row.end() - self.high()).max(row.top) } else {
            // As many whole rows as there is room for above.
            let from = row.end() - self.high();
            self.rows.iter().find(|row| row.top >= from).map_or(0, |row| row.top)
        };
        self.within();
        self.top < was
    }
    // A screen but for a few lines.
    fn leap(&self) -> i64 { self.high() - (self.high() / 12).min(LINE as i64) }

    pub fn scroll(&mut self, dots: i64) -> bool { let was = self.top; self.top += dots; self.within(); self.top != was }
    /// To the right; whether it moved.
    pub fn aside(&mut self, dots: i64) -> bool { let was = self.side; self.side += dots; self.within(); self.side != was }
    /// Whether what is in sight is wider than the screen.
    pub fn is_wide(&self) -> bool { self.widest() > self.screen.0 as i64 }

    /// How far to the side a key moves: a part of the screen.
    pub fn wide_step(&self) -> i64 { (self.screen.0 as i64 / 3).max(1) }

    /// Whether a place is on the screen.
    pub fn is_seen(&self, place: Place) -> bool {
        self.rows.get(self.row_of(place.chapter)).is_some_and(|row| { let y = row.top + place.at.min(PARTS as usize) as i64 * row.high / PARTS; (self.top - 1..self.top + self.high()).contains(&y) })
    }

    /// The entry of the contents that a place is in: the last of those that begin on its page or nearest before it.
    pub fn nearest(&self, place: Place) -> Option<usize> {
        let first = self.contents.iter().filter_map(|entry| entry.place).map(|spot| spot.page).filter(|&page| page <= place.chapter).max()?;
        self.contents.iter().position(|entry| entry.place.is_some_and(|spot| spot.page == first))
    }
    pub fn titled(&self, place: Place) -> &str { self.nearest(place).map_or("", |nth| self.contents[nth].title.as_str()) }

    /// The pages in sight, or those a screen below them.
    pub fn sights(&self, ahead: bool) -> Vec<Sight> {
        let top = if ahead { self.top + self.high() } else { self.top };
        let mut all = Vec::new();
        if top >= self.total() { return all; }
        for row in self.rows.get(self.row_at(top)..).unwrap_or(&[]).iter().take_while(|row| row.top < top + self.high()) {
            let mut x = (self.screen.0 as i64 - self.wide(row)).div_euclid(2) - self.side;
            for page in row.first..row.first + row.count {
                let size = self.size(page);
                all.push(Sight { page, x, y: row.top - top + (row.high - size.1 as i64) / 2, size });
                x += (size.0 + GAP) as i64;
            }
        }
        all
    }

    // The parts of a page that are on the screen.
    fn pieces(&self, sight: &Sight) -> Vec<Piece> {
        let (w, h) = sight.size;
        let whole = Piece { page: sight.page, size: sight.size, turn: self.turn, area: [0, 0, w as i32, h as i32] };
        let (left, right) = ((-sight.x).clamp(0, w as i64) as usize, (self.screen.0 as i64 - sight.x).clamp(0, w as i64) as usize);
        let (top, bottom) = ((-sight.y).clamp(0, h as i64) as usize, (self.high() - sight.y).clamp(0, h as i64) as usize);
        if left >= right || top >= bottom { return Vec::new(); }
        if w * h <= AT_ONCE { return alloc::vec![whole]; }
        let mut all = Vec::new();
        for y in top / SQUARE..bottom.div_ceil(SQUARE) { for x in left / SQUARE..right.div_ceil(SQUARE) {
            all.push(Piece { area: [(x * SQUARE) as i32, (y * SQUARE) as i32, ((x + 1) * SQUARE).min(w) as i32, ((y + 1) * SQUARE).min(h) as i32], ..whole });
        } }
        all
    }

    /// What is to be drawn next of what is in sight, or a screen below it.
    pub fn missing(&self, ahead: bool) -> Option<Piece> { self.sights(ahead).iter().flat_map(|sight| self.pieces(sight)).find(|piece| !self.tiles.iter().any(|tile| tile.piece == *piece)) }

    /// Draws a piece, as long as it is `wanted`, and keeps it: whether it is there, and what of the page is not shown.
    pub fn draw(&mut self, piece: Piece, wanted: &dyn Fn() -> bool) -> (bool, Vec<&'static str>) {
        let page = self.page(piece.page);
        let scale = self.scale(piece.page, self.is_double());
        let stopped = core::cell::Cell::new(false);
        let (layer, missing) = draw::page(&self.book.file, &page, scale, piece.area, &mut self.store.borrow_mut(), &|| { let on = wanted(); if !on { stopped.set(true); } on });
        if stopped.get() { return (false, missing); }
        self.keep(piece, layer.pixels);
        (true, missing)
    }

    // Keeps the dots of a piece; those longest out of sight are let go.
    fn keep(&mut self, piece: Piece, dots: Vec<u32>) {
        self.clock += 1;
        let most = KEPT.max(2 * self.screen.0 * self.screen.1);
        while !self.tiles.is_empty() && self.tiles.iter().map(|tile| tile.dots.len()).sum::<usize>() + dots.len() > most {
            let oldest = self.tiles.iter().enumerate().min_by_key(|one| one.1.seen).map_or(0, |one| one.0);
            // What is on the screen now stays, and what was drawn since, however large the screen is.
            if self.tiles[oldest].seen >= self.painted { break; }
            self.tiles.remove(oldest);
        }
        self.tiles.push(Tile { piece, dots, seen: self.clock });
    }

    /// Paints what is in sight and there on the dots above `foot`, and the foot; `marks`: the reader's.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, to: &mut Dots, fonts: &mut Fonts, foot: Area, size: u16, colours: &Colours, marks: &mut dyn Iterator<Item = Place>, said: &str) -> Painted {
        let (width, high) = (to.width, foot.y.min(to.height));
        to.fill(0, 0, width as i32, high as i32, ground(colours));
        self.clock += 1;
        self.painted = self.clock;
        let sights = self.sights(false);
        let mut painted = Painted::default();
        let paper = tinted(0xFF_FFFF, colours);
        for sight in &sights {
            let (w, h) = (sight.size.0 as i64, sight.size.1 as i64);
            let (left, right) = (sight.x.clamp(0, width as i64) as usize, (sight.x + w).clamp(0, width as i64) as usize);
            for y in sight.y.max(0)..(sight.y + h).min(high as i64) { to.dots[y as usize * width + left..y as usize * width + right].fill(paper); }
            for piece in self.pieces(sight) {
                // Until a piece is drawn, what is there of the page in another size stands in its place.
                let found = self.tiles.iter_mut().find(|tile| tile.piece == piece);
                match found {
                    Some(tile) => { tile.seen = self.clock; lay(to, high, sight, tile, colours); }
                    None => {
                        let mut stretched = false;
                        for tile in self.tiles.iter().filter(|tile| tile.piece.page == piece.page && tile.piece.turn == piece.turn && tile.piece.size != piece.size) { stretched = true; stretch(to, high, sight, &piece, tile, colours); }
                        if !stretched {
                            let way = Way { size: size * 2, ..Way::default() };
                            let middle = (sight.y.max(0) + (sight.y + h).min(high as i64)) / 2;
                            page::text(to, fonts, &format!("{}", sight.page + 1), way, ((left + right) / 2 - (size as usize).min((left + right) / 2), middle as i32), right - left, mixed(paper, colours.faint, 128));
                        }
                    }
                }
            }
            if let Some((_, areas)) = self.hit.as_ref().filter(|hit| hit.0 == sight.page) { for &area in areas { lit(to, high, sight, self.boxed(sight.page, area), colours); } }
            self.linked(sight, high, &mut painted.links);
        }
        for mark in marks {
            for sight in sights.iter().filter(|sight| sight.page == mark.chapter) {
                let y = sight.y + mark.at as i64 * sight.size.1 as i64 / PARTS;
                let r = (size as i64 / 4).max(3);
                if (0..high as i64 - r).contains(&y) { page::dot(to, (sight.x - 2 * r).max(r) as i32, (y + 2 * r) as i32, r as i32, colours.mark); }
            }
        }
        let current = self.current();
        let what = if current.len() > 1 { format!("{}–{} / {}", current.start + 1, current.end, self.count()) } else { format!("{} / {}", current.start + 1, self.count()) };
        to.fill(0, high as i32, width as i32, (to.height - high) as i32, colours.paper);
        page::foot(to, fonts, foot, size, &what, self.thousandths(), colours, said, &mut painted);
        painted
    }

    // The links of a page that are in sight; a link's number is the page's and its own.
    fn linked(&mut self, sight: &Sight, high: usize, links: &mut Vec<Linked>) {
        if self.links.len() >= LINKED && !self.links.contains_key(&sight.page) { self.links.clear(); }
        let book = &self.book;
        let page = self.page(sight.page);
        let placed = draw::placed(&page, self.scale(sight.page, self.is_double()));
        let before = links.len();
        for (nth, (area, target)) in self.links.entry(sight.page).or_insert_with(|| book.links(sight.page)).iter().enumerate() {
            let [a, b, c, d] = placed.around(*area);
            let (left, top) = ((a as i64 + sight.x).max(0), (b as i64 + sight.y).max(0));
            let (right, bottom) = ((c as i64 + sight.x).min(self.screen.0 as i64), (d as i64 + sight.y).min(high as i64));
            if left >= right || top >= bottom { continue; }
            links.push(Linked { area: Area { x: left as usize, y: top as usize, w: (right - left) as usize, h: (bottom - top) as usize }, link: sight.page * LINKS + nth, words: match target { Target::Spot(spot) => format!("page {}", spot.page + 1), Target::Outside(address) => address.clone() } });
        }
        // A file has them in any order.
        links[before..].sort_by_key(|one| (one.area.y, one.area.x));
    }
    pub fn follow(&self, link: usize) -> Option<&Target> { self.links.get(&(link / LINKS))?.get(link % LINKS).map(|one| &one.1) }
}

/// A file's title, if it is one: programs that make files put their names and the file's there.
pub fn titled(told: &str) -> String {
    let words: Vec<&str> = told.split_whitespace().collect();
    let title: String = words.join(" ").chars().take(200).collect();
    let low = title.to_lowercase();
    let is_file = low.rsplit_once('.').is_some_and(|(name, kind)| !name.is_empty() && ["pdf", "doc", "docx", "rtf", "odt", "tex", "dvi", "ps", "eps", "indd", "qxd", "qxp", "xls", "xlsx", "ppt", "pptx", "html", "htm", "txt", "cdr", "ai", "fm", "pmd", "p65", "djvu"].contains(&kind));
    let made = ["microsoft word", "microsoft powerpoint", "microsoft excel", "untitled", "без имени", "документ", "document", "layout 1", "print", "slide 1", "title"].iter().any(|name| low.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(" -") || rest.trim_matches([' ', '-']).chars().all(|ch| ch.is_ascii_digit())));
    if is_file || made || title.chars().filter(|ch| ch.is_alphabetic()).count() < 2 { String::new() } else { title }
}

// What lies around the pages.
fn ground(colours: &Colours) -> u32 { mixed(colours.paper, colours.faint, 110) }

/// A dot of a page as it is on a paper: on a light one through its colour; on a dark one with light and dark changed over
/// and the hue as it was.
pub fn tinted(dot: u32, colours: &Colours) -> u32 {
    let of = |colour: u32, i: usize| (colour >> (16 - 8 * i) & 255) as i32;
    if colours.paper & 0xFF_FFFF == 0xFF_FFFF { return dot & 0xFF_FFFF; }
    let light = colours.paper & 0xFF > 0x80;
    let own = [of(dot, 0), of(dot, 1), of(dot, 2)];
    let both = own[0].max(own[1]).max(own[2]) + own[0].min(own[1]).min(own[2]);
    (0..3).fold(0, |all, i| {
        let (paper, ink) = (of(colours.paper, i), if light { 0 } else { of(colours.ink, i) });
        // How far from the ink's end to the paper's a dot is.
        let part = if light { own[i] } else { both - own[i] };
        all << 8 | (ink + ((paper - ink) * part + if paper >= ink { 127 } else { -127 }) / 255) as u32
    })
}

// A tile's dots on the screen above row `high`.
fn lay(to: &mut Dots, high: usize, sight: &Sight, tile: &Tile, colours: &Colours) {
    let ([left, top, right, _], wide) = (tile.piece.area.map(i64::from), to.width as i64);
    let (from, until) = ((sight.x + left).max(0), (sight.x + right).min(wide));
    if from >= until { return; }
    let plain = colours.paper & 0xFF_FFFF == 0xFF_FFFF;
    for (nth, row) in tile.dots.chunks_exact((right - left).max(1) as usize).enumerate() {
        let y = sight.y + top + nth as i64;
        if y < 0 || y >= high as i64 { continue; }
        let row = &row[(from - sight.x - left) as usize..(until - sight.x - left) as usize];
        let out = &mut to.dots[(y * wide + from) as usize..][..row.len()];
        // Most dots are like the one before.
        let mut last = (0xFFFF_FFFF, tinted(0xFF_FFFF, colours));
        if plain { for (out, dot) in out.iter_mut().zip(row) { *out = dot & 0xFF_FFFF; } } else { for (out, &dot) in out.iter_mut().zip(row) { if dot != last.0 { last = (dot, tinted(dot, colours)); } *out = last.1; } }
    }
}

// The paper within a box of a page in the colour of what is found, and all between it and the ink so much changed.
fn lit(to: &mut Dots, high: usize, sight: &Sight, area: [i64; 4], colours: &Colours) {
    let of = |colour: u32, i: usize| (colour >> (16 - 8 * i) & 255) as i32;
    let ink = if colours.paper & 0xFF > 0x80 { 0 } else { colours.ink };
    for y in (sight.y + area[1]).max(0)..(sight.y + area[3]).min(high as i64) {
        for x in (sight.x + area[0]).max(0)..(sight.x + area[2]).min(to.width as i64) {
            let dot = &mut to.dots[y as usize * to.width + x as usize];
            *dot = (0..3).fold(0, |all, i| {
                let (paper, ink, found) = (of(colours.paper, i), of(ink, i), of(colours.found, i));
                all << 8 | (ink + (of(*dot, i) - ink) * (found - ink) / if paper == ink { 1 } else { paper - ink }).clamp(0, 255) as u32
            });
        }
    }
}

// What a tile of the page in another size has of a piece, its dots made as large.
fn stretch(to: &mut Dots, high: usize, sight: &Sight, piece: &Piece, tile: &Tile, colours: &Colours) {
    let (own, all) = (tile.piece.area.map(i64::from), piece.area.map(i64::from));
    let (w, h, from_w, from_h) = (piece.size.0 as i64, piece.size.1 as i64, tile.piece.size.0 as i64, tile.piece.size.1 as i64);
    for y in (sight.y + all[1]).max(0)..(sight.y + all[3]).min(high as i64) {
        let row = (y - sight.y) * from_h / h - own[1];
        if row < 0 || row >= own[3] - own[1] { continue; }
        for x in (sight.x + all[0]).max(0)..(sight.x + all[2]).min(to.width as i64) {
            let column = (x - sight.x) * from_w / w - own[0];
            if column >= 0 && column < own[2] - own[0] { to.dots[y as usize * to.width + x as usize] = tinted(tile.dots[(row * (own[2] - own[0]) + column) as usize], colours); }
        }
    }
}
