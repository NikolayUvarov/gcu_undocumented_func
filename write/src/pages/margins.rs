//! The heads and feet of pages in the margins (258-APP-0362): how high they are, for one that is higher than its margin takes
//! from the text's room, and what of them each page has. No system calls: tested on the host by tests/write_ends.rs.
use super::flow::{Flow, Piece, Place, What};
use super::paging::Page;
use super::text::Text;
use super::*;
use crate::ends::{Ends, End, ENDS};
use alloc::vec::Vec;
use mind::faces::Fonts;

/// The numbers that are shown among the words: the page's own, and how many there are, as far as that is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shows { pub page: Option<usize>, pub pages: Option<usize> }

impl Shows { pub fn of(&self, count: Count) -> Option<usize> { match count { Count::Page => self.page, Count::Pages => self.pages } } }

/// How high each head and each foot is, with what its file has between it and the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rooms { high: [Option<i32>; 6] }

impl Rooms {
    pub fn new(set: &Setting, fonts: &mut Fonts) -> Self { if !set.ends.any() { return Self::default(); } Self { high: ENDS.map(|end| set.ends.get(end).map(|_| high(&laid(set, end, fonts)) + long(set.document.source.apart[usize::from(end.foot)].into()))) } }

    /// How far from the sheet's upper edge the text of a page begins, and how far from the lower one it ends.
    pub fn margins(&self, sheet: &Sheet, ends: &Ends, page: Option<usize>) -> (i32, i32) {
        let [top, bottom] = [(false, sheet.top), (true, sheet.bottom)].map(|(foot, own)| ends.on(page, foot).and_then(|end| self.high[end.nth()]).map_or(own, |high| own.max(sheet.ends[usize::from(foot)] + high)));
        // Something of the page is left for the text.
        let least = sheet.high().min(POINT * 72);
        let top = top.min(sheet.height - sheet.bottom - least);
        (top, bottom.min((sheet.height - least - top).max(sheet.bottom)))
    }
    /// How high the text of every page can be at the least.
    pub fn high(&self, sheet: &Sheet, ends: &Ends) -> i32 { if !ends.any() { return sheet.high(); } [None, Some(1), Some(2)].map(|page| { let (top, bottom) = self.margins(sheet, ends, page); sheet.height - top - bottom }).into_iter().min().unwrap_or(0).max(POINT * 36) }
}

fn high(pieces: &[Piece]) -> i32 { pieces.iter().map(|piece| piece.high).sum() }

/// How high a head or a foot is at the most: what goes farther is not seen.
pub fn most(sheet: &Sheet) -> i32 { ((sheet.height - sheet.ends[0] - sheet.ends[1] - POINT * 72) / 2).min(sheet.height * 2 / 5).max(POINT * 12) }

// The lines of one, as far as there is room for them.
fn laid(set: &Setting, end: End, fonts: &mut Fonts) -> Vec<Piece> {
    let Some(range) = set.ends.get(end) else { return Vec::new() };
    let place = Place { range, depth: 1, x: 0, wide: set.sheet.wide(), small: false, align: Align::Own };
    Flow::filled(set, place, most(&set.sheet), (!end.foot).then_some(set.sheet.ends[0]), fonts)
}

// The numbers put among the words of these pieces; `made`: the paragraphs that were met already, with what each has become.
pub(super) fn told<'p>(pieces: impl Iterator<Item = &'p mut Piece>, set: &Setting, made: &mut Vec<(Rc<Text>, Rc<Text>)>, fonts: &mut Fonts) {
    for piece in pieces {
        match &mut piece.what {
            What::Line { text, .. } if text.counted() => {
                if !made.iter().any(|one| Rc::ptr_eq(&one.0, text)) { made.push((text.clone(), Rc::new(text.numbered(set, fonts)))); }
                if let Some(one) = made.iter().find(|one| Rc::ptr_eq(&one.0, text)) { *text = one.1.clone(); }
            }
            What::Rows(band) => for cell in &mut band.cells { told(cell.pieces.iter_mut(), set, made, fonts); },
            _ => {}
        }
    }
}

impl Page {
    /// Its head and its foot put on it, and the numbers among its words; `pages`: how many there are, if that is known.
    pub fn dressed(mut self, set: &Setting, pages: Option<usize>, fonts: &mut Fonts) -> Self {
        let within = set.ends.within || set.contents.paged();
        if !set.ends.any() && !within { return self; }
        let own = Setting { shows: Shows { page: self.known(), pages }, ..set.part(self.part) };
        if within { told(self.pieces.iter_mut().chain(&mut self.notes).map(|put| &mut put.piece), &own, &mut Vec::new(), fonts); }
        for foot in [false, true] {
            let Some(end) = set.ends.on(self.known(), foot) else { continue };
            let pieces = laid(&own, end, fonts);
            let mut y = if foot { self.sheet.height - self.sheet.ends[1] - high(&pieces) } else { self.sheet.ends[0] };
            // On the smallest paper there may be no room beside the text.
            for piece in pieces { let own = y; y += piece.high; if if foot { own >= self.top + self.high } else { y <= self.top } { self.ends.push((own, piece)); } }
        }
        self
    }
    /// Whether its number stands in the margin below without anyone having put it there.
    pub fn counted(&self, set: &Setting) -> bool { !set.document.source.dressed && !set.ends.numbers && set.ends.on(self.known(), true).is_none() }
}
