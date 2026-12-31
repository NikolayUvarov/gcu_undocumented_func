//! The ruler above the pages (258-APP-0360): how far the text is from the paper's edges, the paragraph at the cursor from those
//! of the text, its tab stops (258-APP-0361), and where the columns of its table end; and what becomes of them when the mouse moves one, there or on the
//! page. No system calls: tested on the host by tests/write_ruler.rs.
use super::spots::{Border, Part};
use super::{Desk, Scale};
use crate::doc::*;
use crate::editing::Editor;
use crate::pages::flow::leads;
use crate::pages::table::Columns;
use crate::pages::text::Stand;
use crate::pages::{long, Sheet, INK, LINK, POINT};
use crate::paper::{millimetres, Paper, LEAST};
use crate::stops::{self, Side, Stop};
use crate::styles::{millimetres as signed, Says, ASIDE, FIRST};
use crate::usual::{self, aside, Stand as Stands};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::faces::{mixed, Dots, Face, Way, PIXEL};

/// How high it is, in dots: a row of cells.
pub const HIGH: usize = 16;
/// How near to a sign of the ruler the mouse takes it, and how near to a line of a table on a page.
const NEAR: i32 = 6;
const CLOSE: i32 = 3;
/// How far beside the text's edge the sign of a margin is.
const BESIDE: i32 = 7;
/// No column is drawn narrower, in tenths of a millimetre and in thousandths of the width there is.
const NARROW: i32 = 40;
const PART: i32 = 20;

/// What is moved across the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip { /** A margin of the paper: whether it is the right one. */ Margin(bool), First, Left, Right, /** An edge of a table's columns. */ Edge(usize), /** A tab stop, by where it is. */ Stop(i16) }

/// What the ruler shows: the sheet, where its zero is, how the paragraph at the cursor stands if that can be another way, whether
/// its first line can stand otherwise, and its table. Lengths are from the sheet's left edge, those of `columns` from `left` on.
#[derive(Clone)]
pub struct Marks { pub sheet: Sheet, /** The part of the document that has it. */ pub part: usize, pub left: i32, pub zero: i32, pub stand: Option<Stand>, pub first: bool, pub tabs: Option<Tabs>, pub columns: Option<Rc<Columns>>, pub table: Align }

/// The stops of the paragraph: from where they are told, how wide the text is there, its own, and how far those behind them are
/// from one another.
#[derive(Clone)]
pub struct Tabs { pub x: i32, pub wide: i32, pub stops: Vec<Stop>, pub step: u16 }

/// Where what is held is now, from the sheet's left edge, and of which table it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guide { pub grip: Grip, pub x: i32, /** It would be taken away. */ pub off: bool, /** How wide the sheet is. */ pub wide: i32, table: Option<(usize, usize)> }

/// A length in tenths of a millimetre.
fn tenths(n: i32) -> i32 { ((n as i64 * 254 + 36 * POINT as i64).div_euclid(72 * POINT as i64)) as i32 }
fn snapped(n: i32, fine: bool) -> i32 { if fine { n } else { (n + 5).div_euclid(10) * 10 } }

impl Marks {
    fn table_at(&self) -> Option<(usize, usize)> { self.columns.as_ref().map(|columns| (columns.first, columns.depth)) }
    /// All that can be taken hold of, and where it is.
    pub fn grips(&self) -> Vec<(Grip, i32)> {
        let mut all = alloc::vec![(Grip::Margin(false), self.sheet.left), (Grip::Margin(true), self.sheet.width - self.sheet.right)];
        if let Some(stand) = &self.stand {
            if self.first { all.push((Grip::First, stand.x + stand.left + stand.first)); }
            all.extend([(Grip::Left, stand.x + stand.left), (Grip::Right, stand.x + stand.wide - stand.right)]);
        }
        if let Some(tabs) = &self.tabs { all.extend(tabs.stops.iter().filter(|stop| i32::from(stop.at) <= tenths(tabs.wide)).map(|stop| (Grip::Stop(stop.at), tabs.x + long(stop.at.into())))); }
        if let Some(columns) = &self.columns {
            let last = columns.edges.len() - 1;
            all.extend(columns.edges.iter().enumerate().filter(|(nth, _)| moves(self.table, *nth, last)).map(|(nth, x)| (Grip::Edge(nth), self.left + x)));
        }
        all
    }
}
// One that stands at the right has no right edge that could go elsewhere.
fn moves(table: Align, nth: usize, last: usize) -> bool { table != Align::Right || nth < last }

/// What is held, with all that says where it can go.
#[derive(Clone)]
pub struct Pull { pub grip: Grip, /** A stop that there was none of before the press. */ pub fresh: bool, marks: Marks, paper: Paper, says: Says, spread: Spread }

/// What became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved { /** That of a part of the document. */ Paper(usize, Paper), Stand(Stands), /** One stop in the place of another: none of a new one, or by one that was taken off. */ Stop(Option<Stop>, Option<Stop>), /** The table that begins with a paragraph, whose container of this number it is. */ Spread(usize, usize, Spread) }

impl Pull {
    /// Where it goes that is moved by so many tenths of a millimetre: to whole millimetres and hundredths, unless `fine`. What it
    /// makes of the document, none if that is as before, and where it is now. `off`: it is held away from the ruler.
    pub fn to(&self, by: i32, off: bool, fine: bool) -> (Option<Moved>, i32) {
        if let (Grip::Stop(at), Some(tabs)) = (self.grip, &self.marks.tabs) {
            let was = tabs.stops.iter().find(|stop| stop.at == at).copied();
            let most = tenths(tabs.wide).clamp(1, i32::from(*stops::AT.end()));
            let now = if by == 0 && !self.fresh { at.into() } else { snapped(i32::from(at) + by, fine).clamp(1, most.max(at.into())) };
            // A new one does not take the place of one there is.
            let stop = Some(Stop { at: now as i16, ..was.unwrap_or_default() }).filter(|stop| !off && !(self.fresh && tabs.stops.iter().any(|own| own.at == stop.at)));
            return (Some(Moved::Stop(was, stop)).filter(|_| was != stop), tabs.x + long(now));
        }
        if by == 0 { return (None, self.marks.grips().into_iter().find(|one| one.0 == self.grip).map_or(0, |one| one.1)); }
        let sheet = &self.marks.sheet;
        match self.grip {
            Grip::Margin(right) => {
                let mut paper = self.paper;
                let (own, other) = if right { (1, 3) } else { (3, 1) };
                let most = i32::from(paper.wide) - i32::from(paper.margins[other]) - i32::from(LEAST);
                paper.margins[own] = snapped(i32::from(paper.margins[own]) + if right { -by } else { by }, fine).clamp(0, most.max(0)) as u16;
                let far = long(paper.margins[own].into());
                (Some(Moved::Paper(self.marks.part, paper)).filter(|_| paper != self.paper), if right { sheet.width - far } else { far })
            }
            Grip::First | Grip::Left | Grip::Right => {
                let stand = self.marks.stand.unwrap_or_default();
                let [left, right, first] = [self.says.left, self.says.right, self.says.first].map(|n| i32::from(n.unwrap_or(0)));
                // A finger's width of text is left.
                let most = |other: i32| (tenths(stand.wide) - other - 100).clamp(0, i32::from(*ASIDE.end()));
                let (was, now, x) = match self.grip {
                    Grip::First => { let now = snapped(first + by, fine).clamp((-left).max(i32::from(*FIRST.start())), i32::from(*FIRST.end()).min(tenths(stand.wide - stand.left - stand.right) / 2).max(0)); (first, now, stand.x + long(left + now)) }
                    Grip::Left => { let now = snapped(left + by, fine).clamp(0, most(right).max(left)); (left, now, stand.x + long(now)) }
                    _ => { let now = snapped(right - by, fine).clamp(0, most(left).max(right)); (right, now, stand.x + stand.wide - long(now)) }
                };
                let said = Some(Some(now as i16));
                let stand = match self.grip { Grip::First => Stands { first: said, ..Stands::default() }, Grip::Left => Stands { left: said, ..Stands::default() }, _ => Stands { right: said, ..Stands::default() } };
                (Some(Moved::Stand(stand)).filter(|_| now != was), x)
            }
            Grip::Edge(nth) => {
                let Some(columns) = &self.marks.columns else { return (None, 0) };
                let (spread, x) = drawn(&self.spread, columns, nth, by, fine);
                (spread.filter(|spread| *spread != self.spread).map(|spread| Moved::Spread(columns.first, columns.depth, spread)), self.marks.left + x)
            }
            Grip::Stop(_) => (None, 0),
        }
    }

    /// What it would be, for people.
    pub fn told(&self, moved: Option<&Moved>) -> String {
        let says = |stand: Option<&Stands>| stand.map_or((self.says.left, self.says.right, self.says.first), |stand| (stand.left.flatten(), stand.right.flatten(), stand.first.flatten()));
        let stand = match moved { Some(Moved::Stand(stand)) => Some(stand), _ => None };
        match self.grip {
            Grip::Margin(right) => { let paper = if let Some(Moved::Paper(_, paper)) = moved { paper } else { &self.paper }; format!("The margin at the {}: {} mm", if right { "right" } else { "left" }, millimetres(paper.margins[if right { 1 } else { 3 }])) }
            Grip::Stop(at) => {
                let was = self.marks.tabs.as_ref().and_then(|tabs| tabs.stops.iter().find(|stop| stop.at == at)).copied();
                match if let Some(Moved::Stop(_, now)) = moved { *now } else { was } { Some(stop) => { let words = stops::one(&stop); let (at, more) = words.split_once(' ').unwrap_or((&words, "")); format!("A stop at {at} mm{}{more}", if more.is_empty() { "" } else { ", " }) } None => String::from("The stop is taken off") }
            }
            Grip::Left => format!("In from the left: {} mm", signed(says(stand).0.unwrap_or(0))),
            Grip::Right => format!("In from the right: {} mm", signed(says(stand).1.unwrap_or(0))),
            Grip::First => match says(stand).2.unwrap_or(0) { 0 => "The first line begins where the others do".into(), far => format!("The first line: {} mm {}", signed(far.abs()), if far > 0 { "farther in" } else { "less far in" }) },
            Grip::Edge(nth) => {
                let spread = if let Some(Moved::Spread(_, _, spread)) = moved { spread } else { &self.spread };
                if spread.columns.is_empty() { return "The columns are as wide as their words need".into(); }
                let unit = if spread.part { "%" } else { "mm" };
                let column = |nth: usize| format!("column {}: {} {unit}", nth + 1, millimetres(spread.columns[nth]));
                let last = spread.columns.len();
                let words = if nth == 0 { format!("{}, in from the left: {} mm", column(0), signed(spread.indent)) } else if nth == last { format!("{}, the table: {} {unit}", column(last - 1), millimetres(spread.whole().min(65_535) as u16)) } else { format!("{}, {}", column(nth - 1), column(nth)) };
                format!("C{}", &words[1..])
            }
        }
    }
}

/// A table after an edge of its columns was moved, and where that is now: what one column gets beside it another one gives, and
/// at its ends the table is wider or narrower.
fn drawn(was: &Spread, columns: &Columns, nth: usize, by: i32, fine: bool) -> (Option<Spread>, i32) {
    let (edges, last) = (&columns.edges, columns.edges.len() - 1);
    let whole = (edges[last] - edges[0]).max(1);
    // The numbers it says are gone on with, unless there was no room for them on the page.
    let said = was.columns.len() == last && (was.part || (was.whole() as i32 - tenths(whole)).abs() <= last as i32 + 1);
    let part = said && was.part;
    let mut own: Vec<i32> = if said { was.columns.iter().map(|&wide| wide.into()).collect() } else { edges.windows(2).map(|two| tenths(two[1]) - tenths(two[0])).collect() };
    // Of thousandths each is so long.
    let there = if part { (i64::from(whole) * 1000 / i64::from(was.whole().max(1))) as i32 } else { 0 };
    let units = |tenths: i32| if part { (i64::from(long(tenths)) * 1000 / i64::from(there.max(1))) as i32 } else { tenths };
    let length = |units: i32| if part { (i64::from(units) * i64::from(there) / 1000) as i32 } else { long(units) };
    let least = |own: i32| own.min(if part { PART } else { NARROW }).max(1);
    // One for which there was no room farther in is gone on with from where it is.
    let mut indent = i32::from(was.indent);
    let at = tenths(edges[0] - columns.x);
    if was.align == Align::Own && (at - indent).abs() > 1 { indent = at; }
    let x = if nth > 0 && nth < last {
        let (a, b) = (own[nth - 1], own[nth]);
        let now = snapped(a + units(by), fine).min(a + b - least(b)).max(least(a));
        (own[nth - 1], own[nth]) = (now, a + b - now);
        edges[nth] + length(now - a)
    } else {
        // Outwards it goes no farther than there is room; what stands in the middle grows to both sides.
        let rooms = [edges[0] - columns.room[0], columns.room[1] - edges[last]].map(|room| (i64::from(room.max(0)) * 254 / (72 * i64::from(POINT))) as i32);
        let (at, sign) = (if nth == 0 { 0 } else { last - 1 }, if nth == 0 { -1 } else { 1 });
        let (room, twice) = if was.align == Align::Centre { (rooms[0].min(rooms[1]), 2) } else { (rooms[usize::from(nth > 0)], 1) };
        let (wide, out) = (own[at], (sign * by).min(room));
        if nth == 0 && was.align == Align::Own {
            let now = snapped(indent - out, fine).max(indent - room).clamp(i32::from(*INDENT.start()), i32::from(*INDENT.end()));
            let all = units(now - indent);
            let gone = all.min(wide - least(wide));
            own[at] = wide - gone;
            indent = if gone < all { indent + tenths(length(gone)) } else { now };
            edges[0] + length(gone)
        } else {
            own[at] = snapped(wide + twice * units(out), fine).min(wide + twice * units(room)).max(least(wide));
            edges[nth] + sign * length(own[at] - wide) / twice
        }
    };
    let columns = own.iter().map(|&wide| wide.clamp(1, 65_535) as u16).collect();
    (Spread { columns, part, align: was.align, indent: indent as i16 }.sound(), x)
}

impl Desk {
    /// What the ruler shows of the place the cursor is at.
    pub fn marks(&mut self, editor: &Editor) -> Marks {
        let cursor = Self::seen_place(&editor.document, editor.cursor());
        let part = crate::pages::part_of(&self.known.parts, cursor.paragraph);
        let sheet = self.known.parts[part].sheet;
        let bare = Marks { sheet, part, left: sheet.left, zero: sheet.left, stand: None, first: false, tabs: None, columns: None, table: Align::Own };
        self.on(editor, |desk, set| {
            let (page, spot) = desk.reach(set, cursor)?;
            let leaf = desk.leaf(page, set)?;
            let (sheet, part) = (leaf.page.sheet, leaf.page.part);
            let own = &set.document.paragraphs[cursor.paragraph];
            let (left, boxed) = (leaf.spots[spot].left, leaf.spots[spot].part.boxed());
            let stand = leaf.spots[spot].line.as_ref().map(|(text, _)| Stand { x: left + text.stand.x, ..text.stand });
            let cell = editor.cell(cursor.paragraph);
            let columns = cell.and_then(|(depth, _)| { let first = editor.table(cursor.paragraph, depth).start; leaf.borders.iter().map(|border| &border.columns).find(|columns| (columns.first, columns.depth) == (first, depth)).cloned() });
            let zero = stand.filter(|_| cell.is_some() || boxed).map_or(sheet.left, |stand| stand.x);
            let table = cell.and_then(|(_, cell)| set.document.spread(cell.spread)).map_or(Align::Own, |spread| spread.align);
            let tabs = stand.filter(|_| stops::takes(own)).map(|stand| Tabs { x: stand.x, wide: stand.wide, stops: stops::of(own).to_vec(), step: set.document.styles.step });
            Some(Marks { sheet, part, left, zero, stand: stand.filter(|_| aside(own)), first: leads(set.document, own), tabs, columns, table })
        }).unwrap_or(bare)
    }

    fn pull(&self, editor: &Editor, grip: Grip, marks: Marks) -> Pull {
        let document = &editor.document;
        // The first paragraph of those selected that can be set in says how it is.
        let says = document.paragraphs[editor.lines()].iter().find(|p| aside(p)).map_or(Says::default(), |p| usual::stands(&document.styles, p));
        let spread = marks.columns.as_ref().and_then(|columns| match document.paragraphs[columns.first].within.get(columns.depth) { Some(Frame::Cell(cell)) => document.spread(cell.spread), _ => None }).cloned().unwrap_or_default();
        Pull { grip, fresh: false, paper: { let papers = crate::sheets::papers(document); papers[marks.part.min(papers.len() - 1)].1 }, says, spread, marks }
    }
    /// What is at a dot of the ruler; where nothing is a stop comes to be, if the paragraph has room there.
    pub fn grip(&mut self, editor: &Editor, x: i32, y: i32) -> Option<Pull> {
        let marks = self.marks(editor);
        let left = self.left(marks.sheet.width);
        let upper = y < HIGH as i32 / 2;
        let far = |(grip, at): (Grip, i32)| {
            let at = left + self.scale.px(at) + match grip { Grip::Margin(false) => -BESIDE, Grip::Margin(true) => BESIDE, _ => 0 };
            // Where the two signs stand one above the other the half of the ruler says which one is meant.
            Some((x - at).abs()).filter(|far| *far <= NEAR).map(|far| far + match grip { Grip::First if !upper => 4, Grip::Left | Grip::Right if upper => 4, Grip::Stop(_) => 1, _ => 0 })
        };
        if let Some((_, grip)) = marks.grips().into_iter().filter_map(|one| Some((far(one)?, one.0))).min_by_key(|one| one.0) { return Some(self.pull(editor, grip, marks)); }
        let tabs = marks.tabs.as_ref()?;
        let at = self.scale.back(x - left) - tabs.x;
        if at <= 0 || at > tabs.wide || tabs.stops.len() >= stops::MOST { return None; }
        let at = tenths(at).clamp(1, i32::from(*stops::AT.end())) as i16;
        Some(Pull { fresh: true, ..self.pull(editor, Grip::Stop(at), marks) })
    }
    /// The edge of a table's column at a point of the pages.
    pub fn edge_at(&mut self, editor: &Editor, x: i32, y: i32) -> Option<Pull> {
        let marks = self.on(editor, |desk, set| {
            let (seen, _, down, on) = desk.point(set, x, y)?;
            let far = |at: i32| (seen.x + desk.scale.px(at) - x).abs();
            // One that a box lies over is not taken.
            let clear = |border: &Border| seen.leaf.framed_at(border.x, down).is_none_or(|one| Part::Box(one.thing) == border.part);
            let border = seen.leaf.borders.iter().filter(|border| on && far(border.x) <= CLOSE && (border.y..border.y + border.high).contains(&down) && clear(border)).min_by_key(|border| far(border.x))?;
            let columns = &border.columns;
            let table = match set.document.paragraphs[columns.first].within.get(columns.depth) { Some(Frame::Cell(cell)) => set.document.spread(cell.spread).map_or(Align::Own, |spread| spread.align), _ => return None };
            moves(table, border.nth, columns.edges.len() - 1).then(|| (Marks { sheet: seen.leaf.page.sheet, part: seen.leaf.page.part, left: border.left, zero: 0, stand: None, first: false, tabs: None, columns: Some(columns.clone()), table }, border.nth))
        })?;
        Some(self.pull(editor, Grip::Edge(marks.1), marks.0))
    }
    /// The mouse went so many dots to the right with what it holds, which is drawn there; `off`: and away from the ruler.
    pub fn pulls(&mut self, pull: &Pull, by: i32, off: bool, fine: bool) -> Option<Moved> {
        let (moved, x) = pull.to(tenths(self.scale.back(by)), off, fine);
        self.guide = Some(Guide { grip: pull.grip, x, off: matches!(moved, Some(Moved::Stop(_, None))) || off && pull.fresh, wide: pull.marks.sheet.width, table: pull.marks.table_at() });
        moved
    }

    /// Draws the ruler, as wide as the pages' dots.
    pub fn rule(&mut self, editor: &Editor, to: &mut Dots, paper: super::drawing::Paper) {
        let marks = self.marks(editor);
        let (left, scale, high) = (self.left(marks.sheet.width), self.scale, to.height as i32);
        let at = |x: i32| left + scale.px(x);
        let (sheet, edge) = (marks.sheet, paper.edge);
        let (from, to_x) = (at(sheet.left), at(sheet.width - sheet.right));
        to.dots.fill(paper.ground);
        to.fill(at(0) - 1, 1, at(sheet.width) - at(0) + 2, high - 2, edge);
        to.fill(at(0), 2, at(sheet.width) - at(0), high - 4, mixed(paper.ground, paper.sheet, 96));
        to.fill(from, 2, to_x - from, high - 4, paper.sheet);
        // A number at every so many millimetres, as there is room for them.
        let ink = mixed(paper.sheet, paper.colour(INK, None), 170);
        let step = [10, 20, 50, 100, 200].into_iter().find(|&mm| scale.px(long(mm * 10)) >= 28).unwrap_or(500);
        let way = Way { face: Face::Sans, size: 120, ..Way::default() };
        let signs: Vec<i32> = marks.grips().into_iter().filter_map(|(grip, x)| match grip { Grip::Margin(right) => Some(at(x) + if right { BESIDE } else { -BESIDE }), Grip::Edge(_) | Grip::Stop(_) => Some(at(x)), _ => None }).collect();
        for nth in -(tenths(marks.zero) / (step * 5) + 1)..=tenths(sheet.width - marks.zero) / (step * 5) {
            let x = at(marks.zero + long(nth * step * 5));
            if x <= at(0) + 2 || x >= at(sheet.width) - 2 { continue; }
            if nth % 2 != 0 { to.fill(x, high / 2 - 2, 1, 4, ink); continue; }
            if nth == 0 { continue; }
            let chars: Vec<char> = format!("{}", (nth / 2 * step).abs()).chars().collect();
            let (sets, wide) = self.fonts.set(&chars, &|_| way);
            // At 100 a point is 4/3 dots.
            let hundred = Scale(100);
            if signs.iter().any(|sign| (sign - x).abs() < hundred.px(wide) / 2 + 7) { continue; }
            for set in sets { self.fonts.draw_of(to, set.shape, hundred.fine(set.size as i32 * PIXEL) as u32, (x - hundred.px(wide) / 2) * PIXEL + hundred.fine(set.x), high / 2 + 4 - hundred.px(set.up), ink); }
        }
        let (dark, light) = (paper.colour(INK, None), paper.colour(LINK, None));
        let mut grips = marks.grips();
        if let Some(tabs) = &marks.tabs {
            // Behind the last stop those that all paragraphs have.
            let (own, wide) = (tabs.stops.last().map_or(0, |stop| i32::from(stop.at)), tenths(tabs.wide));
            for nth in own / i32::from(tabs.step) + 1..=wide / i32::from(tabs.step) { to.fill(at(tabs.x + long(nth * i32::from(tabs.step))), high - 4, 1, 2, ink); }
            // A new one is only where the mouse holds it.
            if let Some(Guide { grip: grip @ Grip::Stop(own), x, .. }) = self.guide { if tabs.stops.iter().all(|stop| stop.at != own) { grips.push((grip, x)); } }
        }
        for (grip, own) in grips {
            let held = self.guide.filter(|guide| guide.grip == grip && (guide.table == marks.table_at() || !matches!(grip, Grip::Edge(_))));
            // The first line goes with the others.
            let with = self.guide.filter(|guide| grip == Grip::First && guide.grip == Grip::Left).zip(marks.stand).map(|(guide, stand)| own + guide.x - stand.x - stand.left);
            let (x, dark) = (at(held.map(|guide| guide.x).or(with).unwrap_or(own)), if held.is_some() { light } else { dark });
            match grip {
                Grip::Stop(_) if held.is_some_and(|guide| guide.off) => {}
                Grip::Stop(own) => {
                    // A foot on the side its words are at.
                    let side = marks.tabs.as_ref().and_then(|tabs| tabs.stops.iter().find(|stop| stop.at == own)).map_or(Side::Left, |stop| stop.side);
                    let (from, wide) = match side { Side::Left => (0, 6), Side::Right => (-4, 6), Side::Middle | Side::Point => (-3, 8) };
                    to.fill(x, 5, 2, 8, dark);
                    to.fill(x + from, 11, wide, 2, dark);
                    if side == Side::Point { to.fill(x + 4, 7, 2, 2, dark); }
                }
                Grip::Margin(right) => for beside in [BESIDE - 1, BESIDE + 1] { to.fill(if right { x + beside } else { x - beside }, 5, 1, high - 10, dark); },
                Grip::First => for row in 0..5 { to.fill(x - 4 + row, 1 + row, 9 - 2 * row, 1, dark); },
                Grip::Left | Grip::Right => for row in 0..5 { to.fill(x - row, high - 6 + row, 2 * row + 1, 1, dark); },
                Grip::Edge(_) => { to.fill(x - 2, 3, 5, high - 6, paper.sheet); to.fill(x - 1, 3, 3, high - 6, light); }
            }
        }
    }
}
