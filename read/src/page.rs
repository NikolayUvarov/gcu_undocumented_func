//! A page of a book painted in dots (266-APP-0325): its lines set in fonts, what was found and what leads somewhere marked,
//! room for its pictures, its name above and how far it is below. No system calls: tested on the host by
//! tests/read_page_host.rs.
use crate::book::{Book, Look, Place, Tone};
use crate::find::Hit;
use crate::fonts::{Dots, Face, Fonts, Set, Way, PIXEL};
use crate::layout::{Kind, Laid, Line};
use crate::pages::{Pager, Setting};
use crate::typeset::{self, Measures};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The colours of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colours { pub name: &'static str, pub paper: u32, pub ink: u32, /** What is beside the text. */ pub faint: u32, pub title: u32, pub link: u32, pub mark: u32, /** Behind what was found. */ pub found: u32 }

/// The first is a new reader's.
pub const PAPERS: [Colours; 3] = [
    Colours { name: "cream", paper: 0xF6_F0E1, ink: 0x26_221C, faint: 0x93_8A78, title: 0x5E_2A14, link: 0x1E_5A8A, mark: 0xB8_4A1E, found: 0xF2_D27A },
    Colours { name: "white", paper: 0xFF_FFFF, ink: 0x14_1414, faint: 0x8A_8A8A, title: 0x14_1414, link: 0x1A_56A8, mark: 0xC0_392B, found: 0xFF_E083 },
    Colours { name: "night", paper: 0x10_1820, ink: 0xC4_C8CC, faint: 0x6A_7886, title: 0xE4_E0D4, link: 0x7C_B8E8, mark: 0xE8_A040, found: 0x5A_4A18 }];

/// The sizes a page's letters may have, in pixels an em.
pub const SIZES: [u16; 18] = [12, 13, 14, 15, 16, 17, 18, 20, 22, 24, 27, 30, 34, 38, 43, 48, 54, 60];

/// The widest column, and the narrowest of two (ems): about seventy letters, and fifty.
const WIDEST: usize = 34;
const NARROWEST: usize = 24;
/// The least height a finger finds.
const FINGER: usize = 28;

/// A rectangle of the page, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area { pub x: usize, pub y: usize, pub w: usize, pub h: usize }
impl Area { pub fn contains(&self, x: usize, y: usize) -> bool { (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y) } }

/// A link on the page: where it is, what it is followed by, and its words.
pub struct Linked { pub area: Area, pub link: usize, pub words: String }

/// A picture on the page: where the whole of it would be, the rows of it that are there, and what it is followed by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn { pub area: Area, pub rows: core::ops::Range<usize>, pub link: usize }

/// Where the parts of a page are: the text's first column, and the strips with the name and with how far it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Plan { pub setting: Setting, pub left: usize, pub top: usize, pub between: usize, pub name: Area, pub foot: Area }

/// How a text is set on `width` by `height` pixels in letters of `size`; `as_is`: its lines as the file has them.
pub fn plan(width: usize, height: usize, size: u16, as_is: bool) -> Plan {
    let (em, lead) = (size as usize, Measures::new(size).lead);
    let room = width - 2 * (em * 3 / 2).max(width / 20).min(width / 4);
    let between = em * 5 / 2;
    let (columns, column) = if as_is { (1, room) } else if room >= 2 * NARROWEST * em + between { (2, ((room - between) / 2).min(WIDEST * em)) } else { (1, room.min(WIDEST * em)) };
    // The strips are for letters smaller than the text's; a low page has them thinner.
    let strip = (lead * 3 / 2).max(FINGER).min(height / 6);
    let rows = (height - 2 * strip) / lead * lead;
    let rows = if rows == 0 { height - 2 * strip } else { rows };
    let left = (width - (columns * column + (columns - 1) * between)) / 2;
    let setting = Setting { width: column.max(1), rows: rows.max(1), columns, size };
    let wide = width - 2 * left;
    Plan { setting, left, top: strip + (height - 2 * strip - rows) / 2, between, name: Area { x: left, y: 0, w: wide, h: strip }, foot: Area { x: left, y: height - strip, w: wide, h: strip } }
}

/// What is read, for painting.
pub struct Reading<'a> { pub book: &'a dyn Book, pub title: &'a str, pub marks: &'a mut dyn Iterator<Item = Place>, pub hit: Option<Hit> }

/// What a page shows: its links and its pictures, the bar's pixels, and where the button of the menu begins.
#[derive(Default)]
pub struct Painted { pub links: Vec<Linked>, pub drawn: Vec<Drawn>, pub bar: core::ops::Range<usize>, pub menu: usize }

/// The word at the foot that shows the buttons.
const MENU: &str = "Menu";

fn small(size: u16) -> Way { Way { size: (size * 3 / 4).max(11), ..Way::default() } }

/// Paints the page the reader is at; the pictures' places are left for them. `said`: words shown instead of the bar.
pub fn paint(to: &mut Dots, reading: Reading, pager: &mut Pager, plan: &Plan, colours: &Colours, said: &str) -> Painted {
    let (book, size) = (reading.book, plan.setting.size);
    let marks: Vec<Place> = reading.marks.collect();
    let fonts = pager.fonts();
    to.dots.fill(colours.paper);
    let page = pager.page(book);
    let mut painted = Painted::default();
    let lead = Measures::new(size).lead;
    for (nth, column) in page.columns.iter().enumerate() {
        let x = plan.left + nth * (plan.setting.width + plan.between);
        let mut y = plan.top;
        for &spot in column {
            let Some(line) = pager.line(book, spot) else { continue };
            let top = y;
            y += line.high;
            if line.kind == Kind::Blank { continue; }
            let laid = pager.chapter(book, spot.chapter);
            let shown = &laid.blocks[line.block];
            let next = Place { chapter: spot.chapter, at: line.at + (line.to - line.from) };
            let marked = |mark: &Place| if line.kind == Kind::Picture { line.from == 0 && *mark == Place { chapter: spot.chapter, at: line.at } } else { (Place { chapter: spot.chapter, at: line.at }..next).contains(mark) };
            if marks.iter().any(marked) { dot(to, x.saturating_sub(size as usize * 3 / 4) as i32, (y - lead / 2) as i32, (size / 5).max(2) as i32, colours.mark); }
            if line.kind == Kind::Picture {
                let (Some((w, h)), Some(link)) = (shown.picture, shown.link(0)) else { continue };
                let area = Area { x: x + line.indent, y: top, w, h };
                let rows = line.from * lead..((line.from + 1) * lead).min(h);
                let words = if line.from > 0 { "" } else if shown.worded() { "picture:" } else { "picture" };
                painted.links.push(Linked { area: Area { h: rows.len(), ..area }, link, words: String::from(words) });
                match painted.drawn.last_mut().filter(|last| last.link == link && last.area.x == area.x && last.rows.end == rows.start) { Some(last) => last.rows.end = rows.end, None => painted.drawn.push(Drawn { area, rows, link }) }
                continue;
            }
            let hit = reading.hit.filter(|hit| hit.place.chapter == spot.chapter && hit.block == line.block).map(|hit| hit.from..hit.to);
            words(to, laid, &line, size, &mut fonts.borrow_mut(), (x + line.indent, top), colours, hit, &mut painted.links);
        }
    }
    let far = pager.thousandths(book);
    let nth = book.contents().partition_point(|entry| entry.place <= pager.place());
    let chapter = nth.checked_sub(1).map_or("", |nth| book.contents()[nth].title.as_str());
    strips(to, (reading.title, chapter), far, &mut fonts.borrow_mut(), plan, colours, said, &mut painted);
    painted
}

/// A line's words at `x`, below row `top`, their links added to `links`.
#[allow(clippy::too_many_arguments)]
pub fn words(to: &mut Dots, laid: &Laid, line: &Line, size: u16, fonts: &mut Fonts, (x, top): (usize, usize), colours: &Colours, hit: Option<core::ops::Range<usize>>, links: &mut Vec<Linked>) {
    let shown = &laid.blocks[line.block];
    let sets = typeset::set(laid, line, size, fonts);
    let (x, base) = (x as i32, (top + line.high - typeset::foot(shown, size)) as i32);
    let lead = Measures::new(size).lead;
    let (own, thick) = (if matches!(shown.look, Look::Title | Look::Subtitle) { colours.title } else if shown.look == Look::Picture { colours.faint } else { colours.ink }, (size as i32 / 16).max(1));
    let from = |set: &Set| x + set.x.div_euclid(PIXEL);
    let to_ = |set: &Set| x + (set.x + set.advance).div_euclid(PIXEL);
    let bottom = (top + line.high) as i32;
    if let Some(hit) = hit { for set in sets.iter().filter(|set| hit.contains(&(line.from + set.at))) { to.fill(from(set), bottom - lead as i32, to_(set) - from(set), lead as i32, colours.found); } }
    for set in &sets {
        let i = (line.from + set.at).min(line.to.saturating_sub(1));
        let link = shown.link(i);
        fonts.draw(to, set, x * PIXEL, base, if link.is_some() { colours.link } else { own });
        if shown.tones(i).any(|tone| tone == Tone::Struck) { to.fill(from(set), base - size as i32 / 4, to_(set) - from(set), thick, own); }
        let Some(link) = link.filter(|_| set.at < line.to - line.from) else { continue };
        let area = Area { x: from(set).max(0) as usize, y: bottom as usize - lead, w: (to_(set) - from(set)).max(0) as usize, h: lead };
        match links.last_mut().filter(|one| one.link == link && one.area.y == area.y && one.area.x + one.area.w + 1 >= area.x) {
            Some(one) => one.area.w = (area.x + area.w).saturating_sub(one.area.x),
            None => links.push(Linked { area, link, words: laid.shown(line).filter(|&(i, _)| shown.link(i) == Some(link)).map(|(_, ch)| ch).collect() }),
        }
    }
}

// The name above the page and the chapter's beside it; below, how far it is, as a number and a bar, or what is said.
#[allow(clippy::too_many_arguments)]
fn strips(to: &mut Dots, (title, chapter): (&str, &str), far: usize, fonts: &mut Fonts, plan: &Plan, colours: &Colours, said: &str, painted: &mut Painted) {
    let way = small(plan.setting.size);
    let em = way.size as usize;
    let half = (plan.name.w - if plan.setting.columns > 1 { plan.between.min(plan.name.w) } else { 0 }) / plan.setting.columns;
    let above = (plan.name.h / 2 + em * 3 / 8) as i32;
    text(to, fonts, title, Way { face: Face::Italic, ..way }, (plan.name.x, above), half, colours.faint);
    if plan.setting.columns > 1 {
        let wide = fitted(fonts, chapter, way, half).1;
        text(to, fonts, chapter, way, (plan.name.x + plan.name.w - wide, above), half, colours.faint);
    }
    foot(to, fonts, plan.foot, plan.setting.size, &format!("{}.{} %", far / 10, far % 10), far, colours, said, painted);
}

/// Where the foot of a page of a PDF file is: over all the width, and no higher than a finger needs.
pub fn low(width: usize, height: usize, size: u16) -> Area {
    let (em, h) = (size as usize, (size as usize * 5 / 4).max(FINGER).min(height / 6));
    let beside = em.min(width / 8);
    Area { x: beside, y: height - h, w: width - 2 * beside, h }
}

/// The foot of a page, for a text in letters of `size`: how far it is in words and as a bar, or what is said, and the word
/// that shows the buttons.
#[allow(clippy::too_many_arguments)]
pub fn foot(to: &mut Dots, fonts: &mut Fonts, foot: Area, size: u16, what: &str, far: usize, colours: &Colours, said: &str, painted: &mut Painted) {
    let way = small(size);
    let em = way.size as usize;
    let base = (foot.y + foot.h / 2 + em * 3 / 8) as i32;
    let after = foot.x + text(to, fonts, what, way, (foot.x, base), foot.w, colours.faint).max(em * 7 / 2) + em;
    let after = after.min(foot.x + foot.w);
    let menu = fitted(fonts, MENU, way, foot.w).1;
    painted.menu = (foot.x + foot.w).saturating_sub(menu).max(after);
    text(to, fonts, MENU, way, (painted.menu, base), foot.w, colours.link);
    painted.menu = painted.menu.saturating_sub(em);
    painted.bar = after..painted.menu.max(after);
    if !said.is_empty() { text(to, fonts, said, way, (after, base), painted.bar.len(), colours.mark); return; }
    let (row, thick, wide) = ((foot.y + foot.h / 2) as i32, (em as i32 / 6).max(2), painted.bar.len());
    to.fill(after as i32, row - thick / 2, wide as i32, thick, crate::fonts::mixed(colours.paper, colours.faint, 90));
    to.fill(after as i32, row - thick / 2, (wide * far / 1000) as i32, thick, colours.faint);
}

// A text's glyphs, its end left out when it is wider than `most` pixels, and the pixels it takes.
fn fitted(fonts: &mut Fonts, text: &str, way: Way, most: usize) -> (Vec<Set>, usize) {
    let mut text: Vec<char> = text.chars().collect();
    let pixels = |width: i32| (width.max(0) + PIXEL - 1) as usize / PIXEL as usize;
    let (sets, width) = fonts.set(&text, &|_| way);
    if pixels(width) <= most { return (sets, pixels(width)); }
    let room = (most as i32 * PIXEL - fonts.width('…', way)).max(0);
    text.truncate(sets.iter().find(|set| set.x + set.advance > room).map_or(0, |set| set.at));
    while text.last() == Some(&' ') { text.pop(); }
    text.push('…');
    let (sets, width) = fonts.set(&text, &|_| way);
    (sets, pixels(width))
}

/// A text on one line that stands on `at`'s row; returns the pixels it takes.
pub fn text(to: &mut Dots, fonts: &mut Fonts, text: &str, way: Way, at: (usize, i32), most: usize, colour: u32) -> usize {
    let (sets, width) = fitted(fonts, text, way, most);
    for set in &sets { fonts.draw(to, set, at.0 as i32 * PIXEL, at.1, colour); }
    width
}

/// The same with its end at `right`.
pub fn text_right(to: &mut Dots, fonts: &mut Fonts, words: &str, way: Way, (right, row): (usize, i32), most: usize, colour: u32) {
    let wide = fitted(fonts, words, way, most).1;
    text(to, fonts, words, way, (right.saturating_sub(wide), row), most, colour);
}

/// The rows of a picture that are on the page, in the middle of the room for the whole of it.
pub fn picture(to: &mut Dots, picture: &mind::picture::Picture, one: &Drawn) {
    let left = one.area.x + one.area.w.saturating_sub(picture.width) / 2;
    let above = one.area.h.saturating_sub(picture.height) / 2;
    for (row, y) in one.rows.clone().zip(one.area.y..to.height) {
        let Some(from) = row.checked_sub(above).filter(|&row| row < picture.height) else { continue };
        let wide = picture.width.min(to.width.saturating_sub(left));
        to.dots[y * to.width + left..][..wide].copy_from_slice(&picture.dots[from * picture.width..][..wide]);
    }
}

/// A round dot.
pub fn dot(to: &mut Dots, x: i32, y: i32, r: i32, colour: u32) {
    let side = 2 * r + 1;
    let cover = (0..side * side).map(|at| {
        // Points of a pixel nearer to the middle than the radius, of sixteen.
        let (px, py) = (at % side, at / side);
        let near = (0..16).filter(|i| { let (dx, dy) = ((px - r) * 8 + 2 * (i % 4) - 3, (py - r) * 8 + 2 * (i / 4) - 3); dx * dx + dy * dy <= (8 * r + 3) * (8 * r + 3) }).count();
        (near * 255 / 16) as u8
    }).collect();
    to.lay(&mind::raster::Mask { left: -r, top: -r, width: side as usize, height: side as usize, cover }, x, y, colour);
}
