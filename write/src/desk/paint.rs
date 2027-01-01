//! What is drawn of things that a document has no place for, as pictures for a web page (000-APP-0416): by what draws them on the
//! pages, once on white and once on black, so that it is known how much of what is behind them is seen. No system calls: tested on the
//! host by tests/write_figures.rs.
use super::drawing::{Easel, DAY};
use super::pictures::{Load, Shelf};
use super::Scale;
use crate::doc::{Document, Id, Kept, Thing};
use crate::figure::{Figure, Painted};
use crate::files::unseen;
use crate::hypertext::Paints;
use crate::pages::figures::laid;
use crate::pages::flow::{Piece, What};
use crate::pages::paging::Pager;
use crate::pages::{Setting, POINT};
use crate::site::Down;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use mind::faces::{Dots, Fonts};

/// Hundredths of the dots that a page shows: twice as fine, more for a small one, and no more dots in all than so many.
const FINE: i32 = 200;
const FINEST: i32 = 800;
const LONG: i32 = 600;
const DOTS: f64 = 4e6;
/// So far beyond its edges something may be drawn of it, in points: the half of a line, or words that are longer.
const BEYOND: i32 = 24;

/// Tells for each thing kept what a web page shows of it, and what of it the page has not.
pub fn painting<R>(document: &Document, load: Load, dir: &str, then: impl FnOnce(Paints) -> R) -> R {
    let format = document.source.format;
    if !document.things.iter().any(|thing| matches!(thing, Thing::Kept(Kept { drawn: Some(_), .. }))) { return then(Paints { of: &|_, kept| (None, unseen(kept, format)), above: 0 }); }
    let shelf = Shelf::new(load, String::from(dir));
    let size = shelf.sizes(document);
    let set = Setting::new(document, &size);
    let mut fonts = Fonts::new();
    let (downs, above) = downs(document, &set, &mut fonts);
    let tools = RefCell::new((fonts, shelf));
    let of = |id: Id, kept: &Kept| {
        let Some(figure) = kept.drawn.as_ref().filter(|figure| !figure.parts.is_empty() || !figure.inner.is_empty()) else { return (None, unseen(kept, format)) };
        let (fonts, shelf) = &mut *tools.borrow_mut();
        match painted(figure, &set, fonts, shelf) { Some(painted) => (Some(Painted { down: downs.get(&id).copied(), ..painted }), unseen(kept, format)), None => (None, Some("drawings that there is no memory for")) }
    };
    then(Paints { of: &of, above })
}

// How far below their lines those stand that the words leave no room for, and whose place is measured from the sheet's edge: the pages
// are made until all of them are found. And how far any of the first page reaches above its text.
fn downs(document: &Document, set: &Setting, fonts: &mut Fonts) -> (BTreeMap<Id, i32>, i32) {
    let fixed = |id: Id| document.figure(id).and_then(|figure| figure.site).is_some_and(|site| !site.wrap.takes() && matches!(site.down, Down::Sheet(_)));
    let free = document.things.iter().any(|thing| matches!(thing, Thing::Kept(Kept { drawn: Some(figure), .. }) if figure.site.is_some_and(|site| !site.wrap.takes())));
    let wanted = document.paragraphs.iter().filter(|paragraph| crate::ends::of(paragraph).is_none()).flat_map(|paragraph| &paragraph.rich.runs).map(|run| run.look.object).filter(|&id| fixed(id)).collect::<BTreeSet<_>>().len();
    let (mut downs, mut above, mut first) = (BTreeMap::new(), 0, free);
    let mut pager = Pager::new(set);
    while first || downs.len() < wanted {
        let Some(page) = pager.next(set, fonts) else { break };
        if first { for put in &page.pieces { put.piece.floats(0, page.top + put.y, &mut |_, picture, _, y| if !picture.takes() && document.figure(picture.thing).is_some() { above = above.max(page.top - y); }); } }
        first = false;
        for ([_, y], piece) in page.all() { below(piece, y, &mut downs); }
    }
    (downs, above)
}
fn below(piece: &Piece, y: i32, downs: &mut BTreeMap<Id, i32>) {
    match &piece.what {
        What::Line { text, nth: 0, .. } => for picture in text.pictures.iter().filter(|picture| picture.fixed) { downs.insert(picture.thing, picture.y - y); },
        What::Rows(band) => for cell in &band.cells { let (down, _) = band.span(cell); for (own, piece) in cell.placed() { below(piece, y + down + own, downs); } },
        _ => {}
    }
}

fn painted(figure: &Figure, set: &Setting, fonts: &mut Fonts, shelf: &mut Shelf) -> Option<Painted> {
    let side = |n: i32, scale: Scale| scale.px(n).max(1);
    let (wide, high) = (side(figure.wide, Scale(100)), side(figure.high, Scale(100)));
    let most = mind::voice::math::sqrt(DOTS / (f64::from(wide) * f64::from(high))) * 100.0;
    let scale = Scale((LONG * 100 / wide.max(high)).clamp(FINE, FINEST).min(most as i32).max(1) as u16);
    let (wide, high, beyond) = (side(figure.wide, scale), side(figure.high, scale), scale.px(BEYOND * POINT));
    let (w, h) = ((wide + 2 * beyond) as usize, (high + 2 * beyond) as usize);
    let words = laid(set, figure, fonts);
    let mut drawn = |ground: u32| {
        let mut dots = Vec::new();
        dots.try_reserve_exact(w * h).ok()?;
        dots.resize(w * h, ground);
        let mut easel = Easel { to: &mut Dots { dots: &mut dots, width: w, height: h }, fonts: &mut *fonts, shelf: &mut *shelf, set, scale, paper: DAY, left: beyond, top: beyond, ground: None, grounds: &[], wrong: &[], bare: false };
        easel.alone(figure, &words);
        Some(dots)
    };
    let (mut dots, black) = (drawn(0xFF_FFFF)?, drawn(0)?);
    for (dot, black) in dots.iter_mut().zip(black) { *dot = through(*dot, black); }
    // What is beyond its edges is left out where nothing is drawn.
    let seen = |x: usize, y: usize| dots[y * w + x] >> 24 > 8;
    let (rows, columns) = (|y: usize| (0..w).any(|x| seen(x, y)), |x: usize| (0..h).any(|y| seen(x, y)));
    let edge = beyond as usize;
    let top = (0..edge).find(|&y| rows(y)).unwrap_or(edge);
    let bottom = (h - edge..h).rev().find(|&y| rows(y)).map_or(h - edge, |y| y + 1);
    let left = (0..edge).find(|&x| columns(x)).unwrap_or(edge);
    let right = (w - edge..w).rev().find(|&x| columns(x)).map_or(w - edge, |x| x + 1);
    for (nth, y) in (top..bottom).enumerate() { dots.copy_within(y * w + left..y * w + right, nth * (right - left)); }
    dots.truncate((right - left) * (bottom - top));
    let part = |n: usize, of: i32| n as f32 / of as f32;
    Some(Painted { png: crate::dots::png(&dots, right - left), over: [part(edge - top, high), part(right + edge - w, wide), part(bottom + edge - h, high), part(edge - left, wide)], down: None })
}

/// A dot and how much of it there is, of what it is on white and on black.
fn through(white: u32, black: u32) -> u32 {
    let parts = |dot: u32| [dot >> 16 & 255, dot >> 8 & 255, dot & 255];
    let (white, black) = (parts(white), parts(black));
    let behind = (0..3).map(|n| white[n].saturating_sub(black[n])).sum::<u32>() / 3;
    // What is rounded on the way is no clear place.
    if behind <= 3 { return 0xFF00_0000 | (0..3).fold(0, |all, n| all << 8 | (white[n] + black[n]).div_ceil(2)); }
    let there = 255 - behind;
    if there <= 2 { return 0; }
    there << 24 | (0..3).fold(0, |all, n| all << 8 | (black[n] * 255 / there).min(255))
}
