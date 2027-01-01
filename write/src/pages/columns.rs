//! The columns that the text of pages stands in (000-APP-0418), as the sections of a `.docx` file have them: from which paragraph on
//! they are, how wide each is, and whether they end as high as one another. No system calls: tested on the host by
//! tests/write_columns.rs.
use super::text::Turn;
use super::*;
use crate::docx::parts;
use crate::docx::section::Columns;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// The narrowest that words stand in.
const LEAST: i32 = 24 * POINT;

/// Text that stands in the same columns, from a paragraph on up to the next band; `even`: the text after it goes on below it on the same
/// page, and so its columns are as high as one another; `turns`: where sections of it begin a page or the next column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Band { pub first: usize, pub columns: Columns, pub even: bool, pub turns: Vec<(usize, Turn)> }

impl Band {
    /// Each column: how far it is from the text's left edge, and how wide.
    pub fn rooms(&self, wide: i32) -> Vec<[i32; 2]> {
        let Columns { count, gap, own, .. } = &self.columns;
        if *count < 2 { return alloc::vec![[0, wide]]; }
        if own.is_empty() {
            let count = (*count as i32).min(wide / LEAST).max(1);
            let gap = twips(*gap).min((wide - count * LEAST) / (count - 1).max(1)).max(0);
            let own = (wide - gap * (count - 1)) / count;
            return (0..count).map(|nth| [nth * (own + gap), own]).collect();
        }
        // Those that are wider together than the text are narrower by the same part.
        let whole = own.iter().enumerate().map(|(nth, &[wide, gap])| i64::from(twips(wide)) + if nth + 1 < own.len() { i64::from(twips(gap)) } else { 0 }).sum::<i64>();
        let part = |n: i32| if whole > i64::from(wide) { (i64::from(twips(n)) * i64::from(wide) / whole) as i32 } else { twips(n) };
        own.iter().scan(0, |x, &[wide, gap]| { let at = *x; *x += part(wide) + part(gap); Some([at, part(wide).max(LEAST / 2)]) }).collect()
    }
}

/// Which band a paragraph is in.
pub fn band_of(bands: &[Band], paragraph: usize) -> usize { bands.partition_point(|band| band.first <= paragraph).max(1) - 1 }

/// The bands of a text: one, if all of it stands in one column.
pub fn bands(document: &Document) -> Rc<[Band]> {
    let paragraphs = &document.paragraphs;
    // The first one from there on that stands among the words of pages.
    let seen = |from: usize| (from..paragraphs.len()).find(|&nth| { let p = &paragraphs[nth]; !flow::unseen(p) && !p.within.iter().any(|frame| matches!(frame, Frame::Note(_) | Frame::Box(_) | Frame::End(_))) });
    let mut all: Vec<Band> = Vec::new();
    for (first, columns) in parts::columns(document) {
        let turn = |turn: Turn| seen(first).map(|nth| (nth, turn)).into_iter().collect();
        match all.last_mut() {
            // In the next column if there are as many of them as before, else on the next page.
            Some(last) if columns.next && columns.count > 1 && columns.count == last.columns.count => last.turns.extend(seen(first).map(|nth| (nth, Turn::Column))),
            Some(_) if columns.next => all.push(Band { first, columns, turns: turn(Turn::Page), ..Band::default() }),
            Some(last) if columns.count < 2 && last.columns.count < 2 => {}
            _ => all.push(Band { first, columns, ..Band::default() }),
        }
    }
    if all.is_empty() { all.push(Band::default()); }
    // A page of its own begins with the next one.
    let begins = |band: &Band| !band.turns.is_empty() && band.turns[0].1 == Turn::Page || seen(band.first).map(|nth| &paragraphs[nth]).is_some_and(|p| p.page.on() || p.kind != Kind::Rule && !p.within.iter().any(Frame::cages) && document.styles.manner(p).page);
    for nth in 1..all.len() { all[nth - 1].even = all[nth - 1].columns.count > 1 && !begins(&all[nth]); }
    all.into()
}
