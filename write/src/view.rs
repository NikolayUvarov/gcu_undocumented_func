//! Which rows of a document are on the screen, and moves along them (258-APP-0339). Only what is seen is laid out, and once
//! for each change. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::changes::Hands;
use crate::doc::*;
use crate::editing::{Editor, Place};
use crate::containers::{first, Numbers};
use crate::rows::{Inks, Laid, Sheet};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// A row of a document: the paragraph its block begins with, and which of the block's rows it is.
pub type At = (usize, usize);

pub struct View {
    pub inks: &'static Inks,
    /// Words with a comment have a ground of their own.
    pub talks: bool,
    pub width: usize,
    pub height: usize,
    pub top: At,
    /// The screen goes where the cursor is; the wheel leaves it.
    pub follow: bool,
    version: u64,
    numbers: Numbers,
    /// Who changed something.
    pub hands: Hands,
    blocks: BTreeMap<usize, Rc<Laid>>,
    // The cell that moves up and down keep to, while the cursor is where the last one left it.
    wished: Option<(Place, usize)>,
    /// How many cells of a table wider than the page are left of it.
    pub shift: (usize, usize),
}

impl View {
    pub fn new(document: &Document, inks: &'static Inks) -> Self { Self { inks, talks: true, width: 80, height: 1, top: (0, 0), follow: true, version: 0, numbers: Numbers::new(document), hands: Hands::default(), blocks: BTreeMap::new(), wished: None, shift: (0, 0) } }

    /// What is laid out is of another size or in other colours, or the document has changed.
    pub fn fit(&mut self, editor: &Editor, width: usize, height: usize) {
        if self.version != editor.version { (self.version, self.numbers) = (editor.version, Numbers::new(&editor.document)); self.blocks.clear(); }
        if self.width != width { self.blocks.clear(); }
        (self.width, self.height) = (width, height.max(1));
        let document = &editor.document;
        self.top.0 = first(document, self.top.0.min(document.paragraphs.len() - 1));
        self.top.1 = self.top.1.min(self.block(document, self.top.0).rows.len() - 1);
        if self.follow { self.show(editor); }
        // What was laid out far from here is not kept.
        if self.blocks.len() > 400 + 2 * self.height { let near = self.top.0.saturating_sub(100)..self.top.0 + self.height + 100; self.blocks.retain(|nth, _| near.contains(nth)); }
    }
    pub fn recolour(&mut self, inks: &'static Inks, talks: bool) { (self.inks, self.talks) = (inks, talks); self.blocks.clear(); }

    pub fn block(&mut self, document: &Document, nth: usize) -> Rc<Laid> {
        if let Some(laid) = self.blocks.get(&nth) { return laid.clone(); }
        self.hands.follow(document);
        let mut laid = Sheet { document, numbers: &self.numbers, hands: &self.hands, inks: self.inks, talks: self.talks }.block(nth, 0, self.width);
        if laid.rows.is_empty() { laid.rows.push(Default::default()); }
        let laid = Rc::new(laid);
        self.blocks.insert(nth, laid.clone());
        laid
    }

    /// The number of an item.
    pub fn number(&self, item: Id) -> Option<u32> { self.numbers.of(item) }

    /// The row a place is on, and the cell there.
    pub fn row_of(&mut self, document: &Document, place: Place) -> (At, usize) {
        let block = first(document, place.paragraph);
        let laid = self.block(document, block);
        let found = laid.rows.iter().enumerate().find_map(|(row, cells)| Some((row, cells.cell_of(place.paragraph, place.at)?)));
        let (row, cell) = found.unwrap_or((0, 0));
        ((block, row), cell)
    }

    /// The row so many rows away, or the last one there is that way.
    pub fn moved(&mut self, document: &Document, from: At, by: i64) -> At {
        let (mut at, mut left) = (from, by.unsigned_abs() as usize);
        while left > 0 {
            if by < 0 {
                if at.1 >= left { return (at.0, at.1 - left); }
                if at.0 == 0 { return (0, 0); }
                left -= at.1 + 1;
                at.0 = first(document, at.0 - 1);
                at.1 = self.block(document, at.0).rows.len() - 1;
            } else {
                let laid = self.block(document, at.0);
                let rest = laid.rows.len() - 1 - at.1;
                if rest >= left { return (at.0, at.1 + left); }
                if laid.range.end >= document.paragraphs.len() { return (at.0, laid.rows.len() - 1); }
                left -= rest + 1;
                at = (laid.range.end, 0);
            }
        }
        at
    }
    fn last(&mut self, document: &Document) -> At { let nth = first(document, document.paragraphs.len() - 1); (nth, self.block(document, nth).rows.len() - 1) }

    // The cursor's row comes on the screen: at its edge if it is near, else with what is before it.
    fn show(&mut self, editor: &Editor) {
        let document = &editor.document;
        let (at, _) = self.row_of(document, editor.cursor());
        let height = self.height as i64;
        // The empty row before a paragraph comes with it.
        let above = if at.1 == 1 && self.block(document, at.0).rows[0].parts.is_empty() { (at.0, 0) } else { at };
        if above < self.top {
            self.top = if self.moved(document, above, height) >= self.top { above } else { self.moved(document, at, -height / 3) };
        } else if at > self.moved(document, self.top, height - 1) {
            let near = self.moved(document, at, 1 - height);
            self.top = if near <= self.moved(document, self.top, height) { near } else { self.moved(document, at, -height / 3) };
        }
        let last = self.last(document);
        self.top = self.top.min(self.moved(document, last, 1 - height)).max((0, 0));
    }

    /// The wheel, or a page of the document without the cursor.
    pub fn scroll(&mut self, editor: &Editor, by: i64) -> bool {
        let document = &editor.document;
        let last = self.last(document);
        let bottom = self.moved(document, last, 1 - self.height as i64);
        let to = self.moved(document, self.top, by).min(bottom.max(if by < 0 { self.top } else { (0, 0) }));
        self.follow = false;
        core::mem::replace(&mut self.top, to) != to
    }
    /// The part of the document so far from its start, of `of`.
    pub fn part(&mut self, editor: &Editor, nth: usize, of: usize) {
        let document = &editor.document;
        self.top = (first(document, (document.paragraphs.len() - 1) * nth.min(of) / of.max(1)), 0);
        let last = self.last(document);
        self.top = self.top.min(self.moved(document, last, 1 - self.height as i64));
        self.follow = false;
    }

    /// The rows on the screen.
    pub fn rows(&mut self, document: &Document) -> Vec<(At, Rc<Laid>)> {
        let mut rows = Vec::with_capacity(self.height);
        let mut at = self.top;
        while rows.len() < self.height {
            let laid = self.block(document, at.0);
            for row in at.1..laid.rows.len() { if rows.len() < self.height { rows.push(((at.0, row), laid.clone())); } }
            if laid.range.end >= document.paragraphs.len() { break; }
            at = (laid.range.end, 0);
        }
        rows
    }

    /// Where the cursor comes to so many rows away, in the cells it is above or below of.
    pub fn along(&mut self, editor: &Editor, by: i64) -> Place {
        let (document, cursor) = (&editor.document, editor.cursor());
        let (at, cell) = self.row_of(document, cursor);
        let x = self.wished.filter(|(place, _)| *place == cursor).map_or(cell, |(_, x)| x);
        let mut to = at;
        let mut left = by;
        let place = loop {
            let next = self.moved(document, to, left);
            if next == to { break None; }
            to = next;
            // Rows without a text there are passed.
            left = by.signum();
            let laid = self.block(document, to.0);
            let row = &laid.rows[to.1];
            if row.part_at(x).is_some_and(|part| !part.below) { break row.place_of(x); }
        };
        let place = place.map_or(if by.abs() == 1 { cursor } else if by < 0 { Place::default() } else { editor.outmost() }, |(paragraph, at)| Place { paragraph, at });
        self.wished = Some((place, x));
        place
    }
    /// The first or the last place of the row the cursor is on.
    pub fn edge(&mut self, editor: &Editor, end: bool) -> Place {
        let cursor = editor.cursor();
        let ((block, row), _) = self.row_of(&editor.document, cursor);
        let laid = self.block(&editor.document, block);
        laid.rows[row].parts.iter().find(|part| part.paragraph == cursor.paragraph && !part.below).map_or(cursor, |part| Place { at: if end { part.end } else { part.from }, ..cursor })
    }

    /// The heading that a line of a list of contents is of.
    pub fn leads(&mut self, document: &Document, y: usize) -> Option<usize> { self.rows(document).get(y).and_then(|((_, row), laid)| laid.rows[*row].leads) }
    /// The place in the text at a cell of the page; below its end, the document's.
    pub fn place(&mut self, document: &Document, x: usize, y: usize) -> Option<Place> {
        let rows = self.rows(document);
        let Some((at, _)) = rows.get(y) else { let nth = document.paragraphs.len() - 1; return Some(Place { paragraph: nth, at: document.paragraphs[nth].text().len() }) };
        let x = if at.0 == self.shift.0 { x + self.shift.1 } else { x };
        // On a row between two paragraphs the one below it is meant, or the last one above.
        let mut near = rows[y..].iter().chain(rows[..y].iter().rev());
        near.find_map(|((_, row), laid)| laid.rows[*row].place_of(x)).map(|(paragraph, at)| Place { paragraph, at })
    }
}
