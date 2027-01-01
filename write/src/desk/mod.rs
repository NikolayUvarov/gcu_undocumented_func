//! A document as sheets of paper on a desk (258-APP-0344): the pages its PDF file has, seen at a size, with the cursor, what is
//! selected and the pictures; which of them are seen, moves along their lines, and what is at a point. A page is made when it
//! is asked for; the pages before a far place are made later, while nothing else is to be done. No system calls: tested on
//! the host by tests/write_desk_host.rs.
pub mod drawing;
pub mod figures;
pub mod leaves;
pub mod paint;
pub mod pictures;
pub mod ruler;
pub mod spots;

use crate::boxes;
use crate::comments::{self, Extent};
use crate::doc::*;
use crate::editing::{Editor, Place};
use crate::ends::{self, End};
use crate::pages::flow::unseen;
use crate::pages::{long, Known, Setting, Sheet, POINT};
use crate::pose::Pose;
use crate::site::{Across, Down, Site, FAR, WIDEST};
use crate::spelling::Spelling;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use drawing::{Easel, Paper};
use leaves::Run;
use mind::faces::{Dots, Fonts, PIXEL};
use pictures::{Load, Shelf};
use spots::{Caret, Leaf, Part, Spot};

/// The dots between two sheets, and how wide a picture's handles are.
pub const GAP: i32 = 12;
pub const HANDLE: i32 = 8;
/// So many pages are made at once to get to a place. For one farther away pages are begun a little before it, and what
/// number they have is known later.
const AHEAD: usize = 30;
/// So many characters before a place pages are begun there.
const BEFORE: usize = 12_000;
/// The pages looked through for the next line.
const LONG: usize = 40;

/// How large the sheets are seen, in hundredths: at 100 an inch is 96 dots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom { /** The text is as wide as the screen, but no larger than at 100. */ Text, /** The sheet is as wide as the screen. */ Wide, /** All of a sheet is seen. */ Whole, Of(u16) }
pub const LEAST: u16 = 25;
pub const MOST: u16 = 400;
const ZOOMS: [u16; 13] = [25, 50, 60, 75, 90, 100, 110, 125, 150, 200, 250, 300, 400];

/// Lengths of a page as dots, and the other way round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale(pub u16);
impl Scale {
    // A point is 4/3 dots at 100.
    const DOT: i64 = 75 * POINT as i64;
    pub fn px(self, n: i32) -> i32 { (n as i64 * self.0 as i64 + Self::DOT / 2).div_euclid(Self::DOT) as i32 }
    /// How many dots one of the lengths of a page is.
    pub fn part(self) -> f64 { f64::from(self.0) / Self::DOT as f64 }
    /// In parts of a dot.
    pub fn fine(self, n: i32) -> i32 { (n as i64 * self.0 as i64 * PIXEL as i64 / Self::DOT) as i32 }
    pub fn back(self, px: i32) -> i32 { (px as i64 * Self::DOT / self.0 as i64) as i32 }
}

/// So near to an edge of the text a picture that is moved is at it: two millimetres.
const SNAP: i32 = long(20);

/// A picture or a box (`boxed`) that is selected, and where it is on its page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen { pub thing: Id, pub boxed: bool, /** A figure of its file, which nothing here changes. */ pub fixed: bool, pub place: Place, page: usize, pub frame: [i32; 4], /** How wide and how high it is itself, and whether each can be changed alone. */ own: [i32; 2], pub sides: bool, /** Where it stands if it is none of the words; the text that is measured from, and the top of its paragraph. */ pub site: Option<Site>, text: [i32; 2], top: i32, sheet: Sheet }

/// A side of a picture whose handle is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Left, Right, Top, Bottom }

pub struct Desk {
    pub zoom: Zoom,
    pub(crate) scale: Scale,
    size: (i32, i32),
    styles: crate::styles::Styles,
    known: Known,
    version: u64,
    // How often the pages of headings became others.
    leaded: u32,
    pub(crate) main: Run,
    // Pages begun before a place that the others have not come to yet; they are the ones seen.
    pub(crate) near: Option<Run>,
    // The page at the top, and how many of its dots are above the screen; less than none in the gap before it.
    pub(crate) top: (usize, i32),
    // How far a sheet wider than the screen is moved to the left; none: its text is in the middle.
    aside: Option<i32>,
    /// The screen goes where the cursor is; the wheel leaves it.
    pub follow: bool,
    // The place across the page that moves up and down keep to, while the cursor is where the last one left it.
    wished: Option<(Place, i32)>,
    // The page the cursor was on last, and the first place of the text there: of all pages that have a head it is seen on this one.
    ended: (usize, Place),
    pub(crate) fonts: Fonts,
    pub shelf: Shelf,
    /// A picture is being made larger or smaller: how wide and how high it would be.
    pub sizing: Option<[i32; 2]>,
    /// One is moved: where its upper left corner would be.
    pub moving: Option<[i32; 2]>,
    /// Something is moved across the page.
    pub guide: Option<ruler::Guide>,
    // What was drawn last.
    drawn: Option<Drawn>,
}

// All that makes one picture of a desk another one than the last.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Drawn { version: u64, leaded: u32, cursor: Place, selection: Option<(Place, Place)>, top: (usize, i32), origin: Option<usize>, left: i32, scale: Scale, size: (i32, i32), sizing: Option<[i32; 2]>, moving: Option<[i32; 2]>, guide: Option<ruler::Guide>, numbered: bool, total: Option<usize>, night: bool, caret: bool, words: Option<(u32, Option<Place>)>, talks: (usize, Option<(usize, u32)>) }

/// What the comments show on the pages: where they are and whether it is the one at the cursor, and how far down the line to its
/// card is.
#[derive(Default)]
pub struct Talks { pub tints: Vec<(Id, Extent, bool)>, pub thread: Option<(usize, u32)> }

/// A line of a page, whatever page it comes to: by its first place, or that of a list of contents by the list's title, the heading and which
/// of its lines it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held { Place(Place), Listed(usize, usize, usize) }

/// A page on the screen: which one, and where its sheet's upper left corner is.
pub(crate) struct Seen { pub(crate) nth: usize, pub(crate) x: i32, pub(crate) y: i32, pub(crate) leaf: Rc<Leaf> }

impl Desk {
    pub fn new(editor: &Editor, load: Load, dir: String) -> Self {
        let document = &editor.document;
        let mut known = Known::new(document);
        let shelf = Shelf::new(load, dir);
        let mut fonts = Fonts::new();
        let main = { let size = shelf.sizes(document); let set = Setting::of(document, &size, known.clone()).roomed(&mut fonts); known.parts = set.parts.clone(); Run::new(&set, 0) };
        Self { zoom: Zoom::Text, scale: Scale(100), size: (640, 400), styles: document.styles, known, version: editor.version, leaded: 0, main, near: None, top: (0, -GAP), aside: None, follow: true, wished: None, ended: (0, Place::default()), fonts, shelf, sizing: None, moving: None, guide: None, drawn: None }
    }

    // The document as it is set, for as long as `make` needs it.
    pub(crate) fn with<R>(&mut self, document: &Document, make: impl FnOnce(&mut Self, &Setting) -> R) -> R {
        let size = self.shelf.sizes(document);
        let set = Setting::of(document, &size, self.known.clone());
        let made = make(self, &set);
        // All pages are made: where the headings are is known, and lines that say it are set again. No line gets another place by that.
        if let Some(leads) = self.main.leads.take().filter(|leads| *leads != self.known.leads) {
            self.known.leads = leads;
            self.leaded = self.leaded.wrapping_add(1);
            for run in core::iter::once(&mut self.main).chain(&mut self.near) { run.redressed(); }
        }
        made
    }
    // The same once the changes since are known.
    fn on<R>(&mut self, editor: &Editor, make: impl FnOnce(&mut Self, &Setting) -> R) -> R { self.with_changes(editor); self.with(&editor.document, make) }
    fn run(&mut self) -> &mut Run { self.near.as_mut().unwrap_or(&mut self.main) }
    pub(crate) fn leaf(&mut self, nth: usize, set: &Setting) -> Option<Rc<Leaf>> { self.near.as_mut().unwrap_or(&mut self.main).leaf(nth, set, &mut self.fonts) }

    // --- What is seen ---

    /// The screen is of this size, and the document may be another one.
    pub fn fit(&mut self, editor: &Editor, (width, height): (usize, usize)) {
        let size = (width.max(1) as i32, height.max(1) as i32);
        let scale = Scale(match self.zoom {
            Zoom::Of(of) => of.clamp(LEAST, MOST),
            Zoom::Text => self.fitting(size.0 - 2 * GAP, self.widest(Sheet::wide)).min(100),
            Zoom::Wide => self.fitting(size.0 - 2 * GAP, self.widest(|sheet| sheet.width)),
            Zoom::Whole => self.fitting(size.0 - 2 * GAP, self.widest(|sheet| sheet.width)).min(self.fitting(size.1 - 2 * GAP, self.widest(|sheet| sheet.height))),
        });
        if scale != self.scale { (self.top.1, self.aside) = (if self.top.1 < 0 { self.top.1 } else { scale.px(self.scale.back(self.top.1)) }, None); self.scale = scale; }
        self.size = size;
        self.on(editor, |desk, set| {
            if desk.follow { desk.show(set, editor.cursor()); }
            desk.settles(set);
        });
    }
    // The largest length of this kind that a sheet of the document has.
    fn widest(&self, of: impl Fn(&Sheet) -> i32) -> i32 { self.known.parts.iter().map(|part| of(&part.sheet)).max().unwrap_or(0) }
    // The hundredths at which a length takes so many dots.
    fn fitting(&self, dots: i32, of: i32) -> u16 { (dots as i64 * Scale::DOT / of.max(1) as i64).clamp(LEAST as i64, MOST as i64) as u16 }
    /// The numbers of the items.
    pub fn numbers(&self) -> &crate::containers::Numbers { &self.known.numbers }
    pub fn percent(&self) -> u16 { self.scale.0 }
    /// The next size up or down.
    pub fn zoomed(&mut self, larger: bool) {
        let now = self.scale.0;
        let next = if larger { ZOOMS.into_iter().find(|&of| of > now) } else { ZOOMS.into_iter().rev().find(|&of| of < now) };
        self.zoom = Zoom::Of(next.unwrap_or(now));
    }

    // The pages before a change stay.
    fn with_changes(&mut self, editor: &Editor) {
        if self.version == editor.version { return; }
        let document = &editor.document;
        let known = self.known.again(document);
        let changed = editor.changed_since(self.version).unwrap_or(0..document.paragraphs.len());
        let mut first = changed.start;
        // What stands in a box is laid with the paragraph that calls it.
        for (id, own) in known.boxes.iter() {
            if own.range.start <= changed.end && changed.start <= own.range.end || self.known.boxes.get(id).is_none_or(|old| old.paragraph != own.paragraph) { first = first.min(own.paragraph); }
        }
        self.version = editor.version;
        // A list whose numbers have more figures now is set anew from its beginning.
        let wider = self.known.numbers.otherwise(&known.numbers);
        if !wider.is_empty() { first = document.paragraphs[..first].iter().position(|p| p.within.iter().any(|frame| matches!(frame, Frame::Item(item) if wider.contains(&item.list)))).unwrap_or(first); }
        // So is text that stands in other columns now.
        for (old, new) in (0..).map(|nth| (self.known.bands.get(nth), known.bands.get(nth))).take_while(|(old, new)| [old, new].into_iter().flatten().any(|band| band.first < first)) {
            if old == new { continue; }
            first = [old, new].into_iter().flatten().map(|band| band.first).fold(first, usize::min);
            break;
        }
        // So is the text from the first section on whose pages have other heads and feet, or other numbers.
        let (old, new) = (&self.known.ends, &known.ends);
        if old.even != new.even || old.sections.is_empty() != new.sections.is_empty() { first = 0; }
        for (old, new) in (0..).map(|nth| (old.sections.get(nth), new.sections.get(nth))).take_while(|(old, new)| [old, new].into_iter().flatten().any(|section| section.first < first)) {
            if old == new { continue; }
            first = [old, new].into_iter().flatten().map(|section| section.first).fold(first, usize::min);
            break;
        }
        // So is the text from the first heading on that has another number.
        if let Some(head) = self.known.numbers.apart(&known.numbers) { first = first.min(head); }
        // A list of contents is made anew if its headings are others now; what is seen of the text stays where it is.
        let lists = if !known.contents.any() { None } else if !self.known.contents.any() { Some(0) } else { known.contents.places.first().copied().filter(|_| !known.contents.same(&self.known.contents)) };
        let listed = lists.filter(|&list| list < first);
        let held = if listed.is_some() && self.near.is_none() { self.shows_still(first) } else { None };
        let old = core::mem::replace(&mut self.known, known);
        let notes = self.known.notes.clone();
        // The notes that are another one now, and those that name them.
        let moved = notes.iter().any(|(id, new)| old.notes.get(id).is_some_and(|old| old.1 != new.1)) || self.known.boxes.iter().any(|(id, new)| old.boxes.get(id).is_some_and(|old| old.range != new.range));
        let mut others: BTreeSet<Id> = old.notes.keys().chain(notes.keys()).copied().filter(|id| match (old.notes.get(id), notes.get(id)) { (Some(old), Some(new)) => old.0 != new.0 || new.1.is_empty() != old.1.is_empty() || !new.1.is_empty() && new.1.start <= changed.end && changed.start <= new.1.end, _ => true }).collect();
        while !others.is_empty() {
            let named = |range: &Range<usize>| document.paragraphs[range.clone()].iter().flat_map(|p| &p.rich.runs).any(|run| others.contains(&run.look.object));
            let more: Vec<Id> = notes.iter().filter(|(id, note)| !others.contains(id) && named(&note.1)).map(|(id, _)| *id).collect();
            if more.is_empty() { break; }
            others.extend(more);
        }
        let another = |id: Id| others.contains(&id);
        // On other paper, or if a kind of paragraphs looks otherwise, all pages are made anew.
        let turned = self.known.parts[0].sheet != old.parts[0].sheet || document.styles != self.styles;
        self.styles = document.styles;
        self.known.parts = self.with(document, |desk, set| set.clone().roomed(&mut desk.fonts).parts);
        // The sheets that come with what was changed are for the pages from there on.
        let before = |known: &Known| known.parts.iter().filter(|part| part.first == 0 || part.first < first).cloned().collect::<Vec<_>>();
        if turned || before(&self.known) != before(&old) {
            // Where on the sheet what is seen is stays as it was.
            if turned { (self.aside, self.sizing, self.moving) = (None, None, None); }
            (self.near, self.drawn) = (None, None);
            self.main = self.with(document, |_, set| Run::new(set, 0));
            return;
        }
        // Heads and feet of the same height leave the pages as they are.
        let others = *old.ends != *self.known.ends || self.known.ends.meets(&changed);
        self.with(document, |desk, set| {
            desk.main.changed(listed.unwrap_or(first), &another, moved, set);
            if others { for run in core::iter::once(&mut desk.main).chain(&mut desk.near) { run.redressed(); } }
            let Some(near) = &mut desk.near else {
                let Some((place, _)) = held else { return };
                if desk.top.0 > AHEAD { desk.near = Some(Run::new(set, Self::begins(set, place.paragraph))); }
                desk.holds(set, held.map(|(place, y)| (Held::Place(place), y)));
                return;
            };
            // Pages that began after the change are where they were no more.
            if first <= near.origin { desk.near = None; desk.top = (desk.main.count().saturating_sub(1), 0); desk.follow = true; return; }
            near.changed(first, &another, moved, set);
        });
    }

    // Where a place that is not on a page is shown: at the nearest one that is.
    pub(crate) fn seen_place(document: &Document, place: Place) -> Place {
        let paragraphs = &document.paragraphs;
        if !unseen(&paragraphs[place.paragraph]) { return place; }
        let next = (place.paragraph + 1..paragraphs.len()).find(|&nth| !unseen(&paragraphs[nth])).map(|paragraph| Place { paragraph, at: 0 });
        next.or_else(|| (0..place.paragraph).rev().find(|&nth| !unseen(&paragraphs[nth])).map(|paragraph| Place { paragraph, at: paragraphs[paragraph].text().len() })).unwrap_or(place)
    }
    // The note a place is in, and the first place in the text that names it, or a note that does.
    fn named(set: &Setting, place: Place) -> Option<(Id, Place)> {
        let paragraphs = &set.document.paragraphs;
        let own = |nth: usize| match paragraphs[nth].within.first() { Some(&Frame::Note(id)) => Some(id), _ => None };
        let id = own(place.paragraph)?;
        let mut all = BTreeSet::from([id]);
        loop {
            let names = |nth: &usize| paragraphs[*nth].rich.runs.iter().any(|run| all.contains(&run.look.object));
            let more: Vec<Id> = set.notes.iter().filter(|(id, note)| !all.contains(id) && note.1.clone().any(|nth| names(&nth))).map(|(id, _)| *id).collect();
            if !more.is_empty() { all.extend(more); continue; }
            let paragraph = (0..paragraphs.len()).find(|nth| own(*nth).is_none() && ends::of(&paragraphs[*nth]).is_none() && !unseen(&paragraphs[*nth]) && names(nth))?;
            return paragraphs[paragraph].rich.spans().find(|(_, look)| all.contains(&look.object)).map(|(range, _)| (id, Place { paragraph, at: range.start }));
        }
    }

    // The page and the line a place is on, among the pages that are seen from now on.
    pub(crate) fn reach(&mut self, set: &Setting, place: Place) -> Option<(usize, usize)> {
        if ends::of(&set.document.paragraphs[place.paragraph]).is_some() { return self.reach_end(set, place); }
        let named = if set.is_note(place.paragraph) { Some(Self::named(set, place)?) } else { None };
        // A box stands beside the first line of the paragraph that calls it.
        let boxed = match boxes::of(&set.document.paragraphs[place.paragraph]) { Some(id) => Some((id, set.boxes.get(&id)?.paragraph)), None => None };
        let at = named.map(|named| named.1).or(boxed.map(|(_, paragraph)| Place { paragraph, at: 0 })).unwrap_or(place);
        // Pages begun near it have it or come to it soon.
        let near = self.near.as_ref().is_some_and(|near| near.origin <= at.paragraph && (near.passed(at) || set.document.paragraphs[near.origin..at.paragraph].iter().map(|p| p.text().len()).sum::<usize>() < 4 * BEFORE));
        if !near { for _ in 0..AHEAD { if self.main.passed(at) || !self.main.more(set, &mut self.fonts) { break; } } }
        if self.main.passed(at) {
            if self.near.is_some() { self.joins(set); }
        } else if !near {
            self.near = Some(Run::new(set, Self::begins(set, at.paragraph)));
        }
        let run = self.near.as_mut().unwrap_or(&mut self.main);
        match (named, boxed) {
            (Some((id, named)), _) => run.find_note(id, named, place, set, &mut self.fonts),
            (_, Some((id, paragraph))) => run.find_box(id, paragraph, place, set, &mut self.fonts),
            _ => run.find(at, set, &mut self.fonts),
        }
    }
    // A place in a head or a foot is on every page that has it: seen on the one where the cursor was, or on one near what is seen.
    fn reach_end(&mut self, set: &Setting, place: Place) -> Option<(usize, usize)> {
        loop {
            let (top, soon) = (self.top.0, self.run().count() + AHEAD);
            for page in [Some(self.ended.0), Some(top), Some(top + 1), Some(top + 2), top.checked_sub(1), top.checked_sub(2), Some(0), Some(1), Some(2)].into_iter().flatten().filter(|page| *page < soon) {
                if let Some(spot) = self.leaf(page, set).and_then(|leaf| leaf.spot_of(place)) { return Some((page, spot)); }
            }
            if self.near.is_none() && self.ended.0 >= soon {
                // The pages up to there are to be made anew.
                let at = self.ended.1;
                let mut near = Run::new(set, Self::begins(set, at.paragraph.min(ends::last(&set.document.paragraphs))));
                self.ended.0 = near.find(at, set, &mut self.fonts).map_or(0, |found| found.0);
                self.near = Some(near);
                continue;
            }
            // Which numbers the pages have that are begun near is not known.
            if self.near.take().is_none() { break; }
            (self.top, self.ended) = ((0, -GAP), (0, Place::default()));
        }
        // Only the pages of some sections have it: of these the first ones are made.
        let end = ends::of(&set.document.paragraphs[place.paragraph])?;
        for first in set.ends.homes(end) {
            let first = Self::seen_place(set.document, Place { paragraph: first, at: 0 });
            let Some((from, _)) = self.main.find(first, set, &mut self.fonts) else { continue };
            for page in from..from + 3 { if let Some(spot) = self.leaf(page, set).and_then(|leaf| leaf.spot_of(place)) { return Some((page, spot)); } }
        }
        None
    }
    /// Which head or foot the page has that the cursor is on, if it has one.
    pub fn end(&mut self, editor: &Editor, foot: bool) -> Option<End> {
        let place = Self::seen_place(&editor.document, editor.cursor());
        self.on(editor, |desk, set| { let page = desk.reach(set, place)?.0; let leaf = desk.leaf(page, set)?; set.ends.on(&leaf.page.stands, foot) })
    }
    // Where pages are begun to come to a paragraph soon: not within a table.
    fn begins(set: &Setting, paragraph: usize) -> usize {
        let (mut at, mut count) = (paragraph, 0);
        while at > 0 && count < BEFORE { at -= 1; count += set.document.paragraphs[at].text().len() + 80; }
        crate::containers::first(set.document, at)
    }
    // The pages from the document's beginning have come so far: what is seen stays where it is.
    fn joins(&mut self, set: &Setting) {
        let held = self.held(set);
        self.near = None;
        self.holds(set, held);
    }
    // Pages begun before those that are begun near.
    fn earlier(&mut self, set: &Setting) {
        let origin = self.near.as_ref().map_or(0, |near| near.origin);
        let from = if origin == 0 { 0 } else { Self::begins(set, origin) };
        self.near = (from > 0).then(|| Run::new(set, from));
    }
    // The first line on the screen, and how far down it is.
    pub(crate) fn held(&mut self, set: &Setting) -> Option<(Held, i32)> {
        let seen = self.seen(set);
        seen.iter().find_map(|seen| self.first_line(seen))
    }
    fn first_line(&self, seen: &Seen) -> Option<(Held, i32)> {
        let scale = self.scale;
        let texts = seen.leaf.spots.iter().filter(|spot| spot.part == Part::Text).map(|spot| (Held::Place(spot.first()), seen.y + scale.px(spot.y))).find(|(_, y)| *y >= 0);
        let listed = seen.leaf.listed.iter().map(|one| (Held::Listed(one.paragraph, one.head, one.line), seen.y + scale.px(one.y))).find(|(_, y)| *y >= 0);
        match (texts, listed) { (Some(a), Some(b)) => Some(if a.1 <= b.1 { a } else { b }), (a, b) => a.or(b) }
    }
    // The first line on the screen of a paragraph before this one, by the pages that were made already.
    fn shows_still(&mut self, before: usize) -> Option<(Place, i32)> {
        let (mut y, mut nth) = (-self.top.1, self.top.0);
        while y < self.size.1 {
            let seen = Seen { nth, x: 0, y, leaf: self.main.kept(nth)? };
            if let Some((Held::Place(place), y)) = self.first_line(&seen) { return Some((place, y)).filter(|(place, _)| place.paragraph <= before); }
            (nth, y) = (nth + 1, y + self.high(&seen.leaf.page.sheet));
        }
        None
    }
    fn holds(&mut self, set: &Setting, held: Option<(Held, i32)>) {
        let apart = self.ended.0 as i64 - self.top.0 as i64;
        self.top = (0, -GAP);
        let Some((held, y)) = held else { return };
        let run = self.near.as_mut().unwrap_or(&mut self.main);
        let found = match held { Held::Place(place) => run.find(place, set, &mut self.fonts), Held::Listed(paragraph, head, line) => run.find_listed((paragraph, head, line), set, &mut self.fonts) };
        let Some((page, nth)) = found else { return };
        let Some(leaf) = self.leaf(page, set) else { return };
        self.top = (page, self.scale.px(if matches!(held, Held::Place(_)) { leaf.spots[nth].y } else { leaf.listed[nth].y }) - y);
        self.ended.0 = (page as i64 + apart).max(0) as usize;
        self.settles(set);
    }

    // How far below a page of such a sheet the next one is.
    fn high(&self, sheet: &Sheet) -> i32 { self.scale.px(sheet.height) + GAP }
    // The same of a page by its number; none: there is no such page.
    pub(crate) fn step(&mut self, set: &Setting, nth: usize) -> Option<i32> { let sheet = self.near.as_mut().unwrap_or(&mut self.main).sheet(nth, set, &mut self.fonts)?; Some(self.high(&sheet)) }
    // How far down the screen a page that was made is.
    pub(crate) fn down(&self, page: usize) -> i64 {
        let run = self.near.as_ref().unwrap_or(&self.main);
        let far = |pages: Range<usize>| pages.map(|nth| i64::from(self.high(&run.sheet_of(nth).unwrap_or(self.known.parts[0].sheet)))).sum::<i64>();
        far(self.top.0..page) - far(page..self.top.0) - i64::from(self.top.1)
    }
    // Where in the document the screen is.
    fn stands(&self) -> ((usize, i32), Option<usize>) { (self.top, self.near.as_ref().map(|near| near.origin)) }
    // The top is on a page that there is, and the last page is not higher than it has to be.
    fn settles(&mut self, set: &Setting) {
        while self.top.1 < -GAP {
            if self.top.0 == 0 && self.near.is_some() {
                // Pages begun before those.
                let held = self.held(set);
                let far = self.top.1;
                self.earlier(set);
                match held { Some(_) => self.holds(set, held), None => { self.top = (0, if self.near.is_some() { far } else { -GAP }); return; } }
                if self.top.1 >= -GAP { break; }
                continue;
            }
            if self.top.0 == 0 { self.top.1 = -GAP; break; }
            self.top = (self.top.0 - 1, self.top.1 + self.step(set, self.top.0 - 1).unwrap_or(0));
        }
        while let Some(step) = self.step(set, self.top.0).filter(|step| self.top.1 >= step - GAP) { self.top = (self.top.0 + 1, self.top.1 - step); }
        // Past the end.
        if self.leaf(self.top.0, set).is_none() { let last = self.run().count().saturating_sub(1); self.top = (last, self.step(set, last).unwrap_or(0)); }
        let mut below = -self.top.1;
        let mut nth = self.top.0;
        while below < self.size.1 { let Some(step) = self.step(set, nth) else { break }; nth += 1; below += step; }
        if below < self.size.1 {
            let mut up = self.size.1 - below;
            while up > 0 && self.top != (0, -GAP) {
                let more = up.min(self.top.1 + GAP);
                self.top.1 -= more;
                up -= more;
                if up > 0 && self.top.0 > 0 { self.top = (self.top.0 - 1, self.top.1 + self.step(set, self.top.0 - 1).unwrap_or(0)); }
            }
        }
    }

    // How much farther than the screen the widest sheet goes; and how much of that is at its left.
    fn most(&self) -> i32 { self.scale.px(self.widest(|sheet| sheet.width)) + 2 * GAP - self.size.0 }
    fn aside(&self) -> i32 {
        // The widest text in the middle of the screen, or from its left edge.
        let sheet = self.known.parts.iter().rev().map(|part| part.sheet).max_by_key(Sheet::wide).unwrap_or_default();
        let before = (self.scale.px(self.widest(|sheet| sheet.width)) - self.scale.px(sheet.width)) / 2;
        let own = before + self.scale.px(sheet.left) + GAP - ((self.size.0 - self.scale.px(sheet.wide())) / 2).max(GAP);
        self.aside.unwrap_or(own).clamp(0, self.most().max(0))
    }
    // The left edge of a sheet so wide on the screen: they stand one below another by their middles.
    fn left(&self, wide: i32) -> i32 {
        let wide = self.scale.px(wide);
        if self.most() <= 0 { (self.size.0 - wide) / 2 } else { GAP - self.aside() + (self.scale.px(self.widest(|sheet| sheet.width)) - wide) / 2 }
    }
    pub(crate) fn seen(&mut self, set: &Setting) -> Vec<Seen> {
        let (mut all, mut nth, mut y) = (Vec::new(), self.top.0, -self.top.1);
        while y < self.size.1 {
            let Some(leaf) = self.leaf(nth, set) else { break };
            let (x, step) = (self.left(leaf.page.sheet.width), self.high(&leaf.page.sheet));
            all.push(Seen { nth, x, y, leaf });
            (nth, y) = (nth + 1, y + step);
        }
        all
    }

    pub(crate) fn caret(&mut self, set: &Setting, place: Place) -> Option<(usize, Caret)> {
        let (page, spot) = self.reach(set, place)?;
        let leaf = self.leaf(page, set)?;
        Some((page, leaf.spots[spot].caret(place.at, &mut self.fonts)))
    }
    // The cursor's line comes on the screen: at its edge if it is near, else with what is before it.
    fn show(&mut self, set: &Setting, cursor: Place) {
        let Some((page, caret)) = self.caret(set, Self::seen_place(set.document, cursor)) else { return };
        self.ended = (page, self.run().first(page));
        let (top, bottom) = (self.scale.px(caret.top), self.scale.px(caret.bottom));
        let height = self.size.1;
        let at = self.down(page);
        let room = (height / 8).min(24);
        let (from, to) = (at + top as i64, at + bottom as i64);
        let by = if from < room as i64 { from - room as i64 } else if to > (height - room) as i64 { (to - (height - room) as i64).min(from - room.min(height / 2) as i64) } else { 0 };
        if by.unsigned_abs() > height as u64 { self.top = (page, top - height / 3); } else { self.top.1 += by as i32; }
        // Across, where the sheet is wider than the screen.
        let wide = self.run().sheet_of(page).map_or(0, |sheet| sheet.width);
        let (x, most) = (self.left(wide) + self.scale.px(caret.x), self.most());
        if most > 0 && (x < GAP || x > self.size.0 - GAP) { self.aside = Some((self.aside() + x - self.size.0 / 2).clamp(0, most)); }
        self.settles(set);
    }

    /// The wheel: so many dots down. Whether anything moved.
    pub fn scroll(&mut self, editor: &Editor, by: i32) -> bool {
        self.follow = false;
        self.on(editor, |desk, set| {
            let was = desk.stands();
            desk.top.1 += by;
            desk.settles(set);
            was != desk.stands()
        })
    }
    /// The part of the document so far from its start, of `of`.
    pub fn part(&mut self, editor: &Editor, nth: usize, of: usize) {
        self.follow = false;
        let document = &editor.document;
        let place = Self::seen_place(document, Place { paragraph: (document.paragraphs.len() - 1) * nth.min(of) / of.max(1), at: 0 });
        self.on(editor, |desk, set| {
            let Some((page, spot)) = desk.reach(set, place) else { return };
            let Some(leaf) = desk.leaf(page, set) else { return };
            desk.top = (page, if nth == 0 { -GAP } else { desk.scale.px(leaf.spots[spot].y) - GAP });
            desk.settles(set);
        });
    }
    /// So many dots to the right, where the sheet is wider than the screen.
    pub fn across(&mut self, by: i32) -> bool {
        self.follow = false;
        let (was, most) = (self.aside(), self.most());
        if most > 0 { self.aside = Some((was + by).clamp(0, most)); }
        self.aside() != was
    }
    /// How far down the screen a line is moved by the keys.
    pub fn line(&self) -> i32 { self.scale.px(15 * POINT).max(8) }

    /// Which part of the document is on the screen: from which paragraph to which.
    pub fn shown(&mut self, editor: &Editor) -> (usize, usize) {
        self.on(editor, |desk, set| {
            let (scale, height) = (desk.scale, desk.size.1);
            let (mut from, mut to) = (usize::MAX, 0);
            for seen in desk.seen(set) { for spot in seen.leaf.spots.iter().filter(|spot| spot.part == Part::Text) {
                let y = seen.y + scale.px(spot.y);
                if y + scale.px(spot.high) > 0 && y < height { (from, to) = (from.min(spot.paragraph), to.max(spot.paragraph + 1)); }
            } }
            if from == usize::MAX { (0, 0) } else { (from, to) }
        })
    }

    /// The page the cursor is on from 1 on, and how many there are, as far as that is known.
    pub fn number(&mut self, editor: &Editor) -> (Option<usize>, Option<usize>) {
        let all = self.main.complete.then(|| self.main.count());
        if self.near.is_some() { return (None, all); }
        let place = Self::seen_place(&editor.document, editor.cursor());
        (self.on(editor, |desk, set| if desk.near.is_none() && !set.is_apart(place.paragraph) && !desk.main.passed(place) { None } else { desk.reach(set, place) }).map(|(page, _)| page + 1), all)
    }

    /// Makes one more of the pages that are not asked for yet; none: there are no more. Whether what is seen is another one now.
    pub fn works(&mut self, editor: &Editor) -> Option<bool> {
        if self.version != editor.version { return None; }
        self.on(editor, |desk, set| {
            if !desk.main.more(set, &mut desk.fonts) { if desk.near.is_none() { return None; } desk.joins(set); return Some(true); }
            if desk.near.is_some() && desk.held(set).is_some_and(|(held, _)| desk.main.passed(match held { Held::Place(place) => place, Held::Listed(paragraph, ..) => Place { paragraph, at: usize::MAX } })) { desk.joins(set); return Some(true); }
            Some(false)
        })
    }

    // --- Moves ---

    /// Where the cursor comes to a line up or down, or so many screens.
    pub fn along(&mut self, editor: &Editor, down: bool) -> Place {
        let cursor = editor.cursor();
        let wished = self.wished;
        let found = self.on(editor, |desk, set| {
            let place = Self::seen_place(set.document, cursor);
            let (mut page, mut nth) = desk.reach(set, place)?;
            // There are lines before the first page that is begun near.
            if !down && page == 0 && desk.near.is_some() {
                let held = desk.held(set);
                desk.earlier(set);
                desk.holds(set, held);
                (page, nth) = desk.reach(set, place)?;
            }
            let leaf = desk.leaf(page, set)?;
            let spot = &leaf.spots[nth];
            let x = match wished { Some((place, x)) if place == cursor => x, _ => spot.caret(place.at, &mut desk.fonts).x };
            let next = Self::beside(set.document, &leaf, Some(nth), spot.part, x, down).map(|nth| (page, nth));
            // On the page after it or before it; the notes at a page's foot are gone over while there is more text.
            let next = match next {
                Some(next) => next,
                None => {
                    // A box is left by a press of the mouse or by its sign.
                    if spot.part.boxed() { return None; }
                    // So many pages away; of the words of a picture that is not there whole pages may be.
                    let ways = match (spot.part, down) {
                        (Part::Text, true) => [(Part::Text, 1..LONG), (Part::Note, 0..LONG), (Part::Note, 0..0)],
                        (Part::Note, false) => [(Part::Text, 0..1), (Part::Note, 1..LONG), (Part::Text, 1..LONG)],
                        // Out of a head or a foot one comes into the text beside it.
                        (Part::Head, true) | (Part::Foot, false) => [(Part::Text, 0..LONG), (Part::Note, 0..LONG), (Part::Note, 0..0)],
                        _ => [(Part::Text, 1..LONG), (Part::Note, 1..LONG), (Part::Note, 0..0)],
                    };
                    ways.into_iter().flat_map(|(part, away)| away.map(move |away| (part, away))).find_map(|(part, away)| {
                        let page = if down { page + away } else { page.checked_sub(away)? };
                        let leaf = desk.leaf(page, set)?;
                        Self::beside(set.document, &leaf, None, part, x, down).map(|nth| (page, nth))
                    })?
                }
            };
            let leaf = desk.leaf(next.0, set)?;
            Some((leaf.spots[next.1].place(x, &mut desk.fonts), x))
        });
        let (place, x) = found.unwrap_or((cursor, 0));
        if found.is_some() { self.wished = Some((place, x)); }
        place
    }
    // The line above or below one, or the first or last of a page: the nearest to `x` of those that are as far.
    fn beside(document: &Document, leaf: &Leaf, from: Option<usize>, part: Part, x: i32, down: bool) -> Option<usize> {
        if leaf.page.strips.len() > 1 && matches!(part, Part::Text | Part::Note) {
            let has = |strip: usize| leaf.spots.iter().any(|spot| spot.strip == strip && spot.part == part && spot.held());
            // The columns are read one after another: below the last line of one is the first of the next.
            if let Some(nth) = from {
                let strip = leaf.spots[nth].strip;
                return Self::within(document, leaf, from, (part, Some(strip)), x, down).or_else(|| Self::within(document, leaf, None, (part, Some(leaf.strip_beside(strip, x, down, &has)?)), x, down));
            }
            let all = 0..leaf.page.strips.len();
            let strip = if down { all.into_iter().find(|&strip| has(strip)) } else { all.rev().find(|&strip| has(strip)) };
            return Self::within(document, leaf, None, (part, strip), x, down);
        }
        Self::within(document, leaf, from, (part, None), x, down)
    }
    // The same among the lines of one of the page's strips.
    fn within(document: &Document, leaf: &Leaf, from: Option<usize>, (part, strip): (Part, Option<usize>), x: i32, down: bool) -> Option<usize> {
        let own = from.map(|nth| &leaf.spots[nth]);
        let rows = |paragraph: usize| document.paragraphs[paragraph].within.iter().filter_map(|frame| if let Frame::Cell(cell) = frame { Some(*cell) } else { None });
        // Cells of a row are beside one another, not below.
        let level = |a: usize, b: usize| rows(a).zip(rows(b)).find(|(a, b)| (a.table, a.row, a.column) != (b.table, b.row, b.column)).is_some_and(|(a, b)| a.table == b.table && a.row < b.row + b.down.max(1) as u32 && b.row < a.row + a.down.max(1) as u32);
        let fits = |nth: &usize| {
            let spot = &leaf.spots[*nth];
            if spot.part != part || strip.is_some_and(|strip| strip != spot.strip) || !spot.held() { return false; }
            let Some(own) = own else { return true };
            // A line of no height, that of a list of contents without a title, is where the next one begins.
            (if down { spot.y >= own.y + own.high / 2 } else { spot.y + spot.high <= own.y + own.high / 2 }) && (own.high > 0 || (Some(*nth) > from) == down && Some(*nth) != from) && !level(own.paragraph, spot.paragraph)
        };
        let far = |spot: &spots::Spot| if x < spot.from { spot.from - x } else { (x - spot.to).max(0) };
        // As far as the nearest one: beside it for half of the lower of the two.
        let way = |spot: &spots::Spot| if down { spot.y } else { -(spot.y + spot.high) };
        let edge = &leaf.spots[(0..leaf.spots.len()).filter(fits).min_by_key(|&nth| way(&leaf.spots[nth]))?];
        let beside = |spot: &spots::Spot| (spot.y + spot.high).min(edge.y + edge.high) - spot.y.max(edge.y) >= spot.high.min(edge.high) / 2;
        (0..leaf.spots.len()).filter(fits).filter(|&nth| beside(&leaf.spots[nth])).min_by_key(|&nth| (far(&leaf.spots[nth]), if down { leaf.spots[nth].y } else { -leaf.spots[nth].y }))
    }

    // The page a place is on, and how far down on it its line is.
    fn line_of(&mut self, set: &Setting, place: Place) -> Option<(usize, i32)> { let (page, nth) = self.reach(set, place)?; Some((page, self.leaf(page, set)?.spots[nth].y)) }

    /// A screen up or down: the cursor stays where it is on it.
    pub fn turned(&mut self, editor: &Editor, down: bool) -> Place {
        let cursor = editor.cursor();
        let wished = self.wished;
        let height = self.size.1;
        let by = (height - 2 * self.line()).max(self.line());
        let found = self.on(editor, |desk, set| {
            desk.show(set, cursor);
            let (page, caret) = desk.caret(set, Self::seen_place(set.document, cursor))?;
            let x = match wished { Some((place, x)) if place == cursor => x, _ => caret.x };
            let y = desk.scale.px((caret.top + caret.bottom) / 2) + desk.down(page) as i32;
            let was = desk.stands();
            desk.top.1 += if down { by } else { -by };
            desk.settles(set);
            // At the end of all, the last line or the first one.
            if desk.stands() == was {
                let seen = desk.seen(set);
                let mut on = |seen: &Seen, part: Part| Self::beside(set.document, &seen.leaf, None, part, x, !down).map(|nth| seen.leaf.spots[nth].place(x, &mut desk.fonts));
                let place = if down { seen.iter().rev().find_map(|seen| on(seen, Part::Note).or_else(|| on(seen, Part::Text))) } else { seen.iter().find_map(|seen| on(seen, Part::Text).or_else(|| on(seen, Part::Note))) };
                return place.map(|place| (place, x, true));
            }
            let left = { let seen = desk.seen(set); desk.nearest(seen, y) }.map_or(0, |seen| seen.x);
            let Some((place, _)) = desk.at(set, left + desk.scale.px(x), y, &|spot| matches!(spot.part, Part::Text | Part::Note)) else { return Some((cursor, x, false)) };
            // A cursor is not as high beside every letter of a line: the lines tell which of the places is below.
            let (there, here) = (desk.line_of(set, place)?, desk.line_of(set, Self::seen_place(set.document, cursor))?);
            Some((place, x, if down { there > here } else { there < here }))
        });
        match found {
            Some((place, x, true)) => { self.wished = Some((place, x)); place }
            // Between two pages a small screen has no line but this one.
            Some((_, x, _)) => { self.wished = Some((cursor, x)); self.along(editor, down) }
            None => cursor,
        }
    }

    /// The first or the last place of the line the cursor is on.
    pub fn edge(&mut self, editor: &Editor, end: bool) -> Place {
        let cursor = editor.cursor();
        self.on(editor, |desk, set| {
            let (page, spot) = desk.reach(set, cursor)?;
            let leaf = desk.leaf(page, set)?;
            Some(if end { leaf.spots[spot].last() } else { leaf.spots[spot].first() })
        }).unwrap_or(cursor)
    }

    // --- The mouse ---

    // The place at a point of the screen, and whether a sheet is there.
    fn at(&mut self, set: &Setting, x: i32, y: i32, among: &dyn Fn(&Spot) -> bool) -> Option<(Place, bool)> {
        let (seen, x, y, on) = self.point(set, x, y)?;
        // A line of a list of contents is a part of its title.
        let title = seen.leaf.listed_at(x, y).map(|one| one.paragraph).filter(|&paragraph| among(&Spot { paragraph, line: None, x, y, high: 0, from: x, to: x, above: y, below: y, part: Part::Text, left: 0, strip: 0 }));
        if let Some(paragraph) = title { return Some((Place { paragraph, at: set.document.paragraphs[paragraph].text().len() }, on)); }
        let spot = seen.leaf.spot_at(x, y, among)?;
        self.ended = (seen.nth, self.run().first(seen.nth));
        Some((seen.leaf.spots[spot].place(x, &mut self.fonts), on))
    }
    // The sheet at a point or the nearest one, and the place on it.
    fn point(&mut self, set: &Setting, x: i32, y: i32) -> Option<(Seen, i32, i32, bool)> {
        let seen = self.seen(set);
        let seen = self.nearest(seen, y)?;
        let sheet = &seen.leaf.page.sheet;
        let on = (0..self.scale.px(sheet.height)).contains(&(y - seen.y)) && (0..self.scale.px(sheet.width)).contains(&(x - seen.x));
        let (x, y) = (self.scale.back(x - seen.x), self.scale.back(y - seen.y));
        Some((seen, x, y, on))
    }
    fn nearest(&self, seen: Vec<Seen>, y: i32) -> Option<Seen> { seen.into_iter().min_by_key(|seen| if y < seen.y { seen.y - y } else { (y - seen.y - self.scale.px(seen.leaf.page.sheet.height)).max(0) }) }
    /// The place at a point of the screen. What is selected from a place on stays in the text, or in the box, the head or the
    /// foot it began in.
    pub fn place(&mut self, editor: &Editor, x: i32, y: i32, from: Option<Place>) -> Option<Place> {
        let stands = |paragraph: usize| { let own = &editor.document.paragraphs[paragraph]; (ends::of(own), boxes::of(own)) };
        self.on(editor, |desk, set| desk.at(set, x, y, &|spot| from.is_none_or(|from| stands(from.paragraph) == stands(spot.paragraph))).map(|at| at.0))
    }
    /// The heading that a line of a list of contents at a point is of.
    pub fn listed_at(&mut self, editor: &Editor, x: i32, y: i32) -> Option<usize> { self.on(editor, |desk, set| { let (seen, x, y, _) = desk.point(set, x, y)?; seen.leaf.listed_at(x, y).and_then(|one| set.contents.heads.get(one.head)).map(|head| head.paragraph) }) }
    /// The item whose box is at a point.
    pub fn box_at(&mut self, editor: &Editor, x: i32, y: i32) -> Option<usize> { self.on(editor, |desk, set| { let (seen, x, y, _) = desk.point(set, x, y)?; seen.leaf.box_at(x, y) }) }
    /// The picture at a point: where it is in the text. A box is taken at its edge, as it has words within.
    pub fn picture_at(&mut self, editor: &Editor, x: i32, y: i32) -> Option<Place> {
        self.on(editor, |desk, set| {
            let (seen, x, y, _) = desk.point(set, x, y)?;
            let near = desk.scale.back(HANDLE / 2);
            if let Some(one) = seen.leaf.framed.iter().filter(|one| one.edged(x, y, near)).max_by_key(|one| one.depth) { return Some(one.place); }
            let inside = seen.leaf.framed_at(x, y).map(|one| Part::Box(one.thing));
            // What lies over the words comes first, and what is behind them only where there are none.
            let mut found: Option<(u8, Place)> = None;
            for spot in seen.leaf.spots.iter().filter(|spot| if inside.is_some() { Some(spot.part) == inside } else { !spot.part.boxed() }) {
                for (shown, at, [left, top, wide, high]) in spot.pictures(&mut desk.fonts) {
                    if seen.leaf.framed.iter().any(|one| one.thing == shown.thing) { continue; }
                    let touched = match editor.document.figure(shown.thing) {
                        // Between the lines of a figure is what is behind it, and some of them go out of its room.
                        Some(figure) => { let part = 1.0 / figure.scale((wide, high)).max(1e-6); figure.touched(((x - left) as f64 * part) as i32, ((y - top) as f64 * part) as i32, (near as f64 * part) as i32) }
                        None => (left..left + wide).contains(&x) && (top..top + high).contains(&y),
                    };
                    if !touched { continue; }
                    let depth = if shown.over() { 2 } else { u8::from(!shown.behind()) };
                    if found.is_none_or(|(most, _)| depth >= most) { found = Some((depth, Place { paragraph: spot.paragraph, at })); }
                }
            }
            let on = |spot: &spots::Spot| spot.words().is_some_and(|(from, to)| (from..to).contains(&x) && (spot.y..spot.y + spot.high).contains(&y));
            found.filter(|(depth, _)| *depth > 0 || !seen.leaf.spots.iter().any(on)).map(|(_, place)| place)
        })
    }
    /// The picture that is selected alone.
    pub fn chosen(&mut self, editor: &Editor) -> Option<Chosen> {
        let (from, to) = editor.selection()?;
        let thing = drawing::alone(&editor.document, from, to)?;
        self.on(editor, |desk, set| {
            // One that is none of the words is beside the paragraph's first line, wherever it is among its words.
            [from, Place { at: 0, ..from }].into_iter().find_map(|place| {
                let (page, spot) = desk.reach(set, place)?;
                let leaf = desk.leaf(page, set)?;
                let spot = &leaf.spots[spot];
                let (shown, _, frame) = spot.pictures(&mut desk.fonts).into_iter().find(|(_, at, _)| *at == from.at)?;
                let (own, sides) = (shown.own, matches!(editor.document.get(thing), Some(Thing::Image { pose, .. }) if pose.turn == 0) && frame[2..].iter().all(|&side| desk.scale.px(side) >= 5 * HANDLE));
                Some(Chosen { thing, boxed: matches!(editor.document.get(thing), Some(Thing::Box(_))), fixed: editor.document.figure(thing).is_some(), place: from, page, frame, own, sides, site: shown.site, text: [spot.x + shown.text[0], shown.text[1]], top: spot.y, sheet: leaf.page.sheet })
            })
        })
    }
    /// Whether a point is on a handle of the picture that is selected; and how wide it is made by one that is drawn to a point.
    pub fn handle(&mut self, editor: &Editor, x: i32, y: i32) -> Option<(Chosen, bool)> {
        let chosen = self.chosen(editor).filter(|chosen| !chosen.fixed)?;
        let (left, top) = self.corner(editor, chosen.page)?;
        let [fx, fy, wide, high] = chosen.frame;
        let near = |at: i32, of: i32| (at - of).abs() <= HANDLE;
        let (sides, ends) = ([left + self.scale.px(fx), left + self.scale.px(fx + wide)], [top + self.scale.px(fy), top + self.scale.px(fy + high)]);
        let side = sides.iter().position(|&side| near(x, side))?;
        ends.iter().any(|&end| near(y, end)).then_some((chosen, side == 0))
    }
    /// Whether a point is on a handle in the middle of a side of it, which makes it wider or higher alone.
    pub fn side(&mut self, editor: &Editor, x: i32, y: i32) -> Option<(Chosen, Edge)> {
        let chosen = self.chosen(editor).filter(|chosen| chosen.sides)?;
        let (left, top) = self.corner(editor, chosen.page)?;
        let [fx, fy, wide, high] = chosen.frame;
        let near = |a: i32, b: i32| (x - left - a).abs() <= HANDLE && (y - top - b).abs() <= HANDLE;
        let (x0, x1, y0, y1) = (self.scale.px(fx), self.scale.px(fx + wide), self.scale.px(fy), self.scale.px(fy + high));
        [(x0, (y0 + y1) / 2, Edge::Left), (x1, (y0 + y1) / 2, Edge::Right), ((x0 + x1) / 2, y0, Edge::Top), ((x0 + x1) / 2, y1, Edge::Bottom)].into_iter().find(|&(a, b, _)| near(a, b)).map(|(_, _, edge)| (chosen, edge))
    }
    /// How a picture is whose side was drawn so many dots to the right or down: hundredths of the text's width, and how high it is for that.
    pub fn stretched(&self, chosen: &Chosen, edge: Edge, by: i32, (width, pose): (u8, Pose)) -> (u8, Pose) {
        let by = self.scale.back(if matches!(edge, Edge::Left | Edge::Top) { -by } else { by });
        let part = |now: i64, was: i32| Pose { high: (i64::from(pose.high) * now / i64::from(was.max(1))).clamp(10, 60_000) as u16, ..pose };
        let [wide, high] = chosen.own;
        if matches!(edge, Edge::Top | Edge::Bottom) { return (width, part(i64::from(high + by).max(1), high)); }
        let now = self.sized(chosen, 0, false).max(1);
        let to = self.parts_of(chosen, wide + by);
        if to == now { return (width, pose); }
        // It is as high as it was.
        (to.min(255) as u8, part(i64::from(wide), (i64::from(chosen.sheet.wide()) * i64::from(to) / 100) as i32))
    }
    /// How large that is on the page.
    pub fn frame_of(&self, chosen: &Chosen, was: &Pose, (width, pose): (u8, Pose), edge: Edge) -> [i32; 2] {
        let [wide, high] = chosen.own;
        if matches!(edge, Edge::Top | Edge::Bottom) { [wide, (i64::from(high) * i64::from(pose.high) / i64::from(was.high.max(1))) as i32] } else { [if width > 0 { (i64::from(chosen.sheet.wide()) * i64::from(width) / 100) as i32 } else { wide }, high] }
    }
    fn corner(&mut self, editor: &Editor, page: usize) -> Option<(i32, i32)> { self.on(editor, |desk, set| desk.seen(set).into_iter().find(|seen| seen.nth == page).map(|seen| (seen.x, seen.y))) }
    /// How wide and how high it is that `sized` says is so wide; how high a box is its words tell, once it is let go.
    pub fn sides_of(&self, chosen: &Chosen, sized: u16) -> [i32; 2] {
        let [_, _, wide, high] = chosen.frame;
        if chosen.boxed { return [long(sized.into()), high]; }
        let now = chosen.sheet.wide() as i64 * sized as i64 / 100;
        [wide, high].map(|side| (side as i64 * now / chosen.own[0].max(1) as i64) as i32)
    }
    // Hundredths of the text's width.
    fn parts_of(&self, chosen: &Chosen, wide: i32) -> u16 { ((wide as i64 * 100 + chosen.sheet.wide() as i64 / 2) / chosen.sheet.wide() as i64).clamp(1, if chosen.site.is_some() { WIDEST.into() } else { 100 }) as u16 }
    /// How wide it is whose handle was drawn so many dots to the right: a picture in hundredths of the text's width, a box in tenths of a
    /// millimetre, whole ones if the hand moved it.
    pub fn sized(&self, chosen: &Chosen, by: i32, left: bool) -> u16 {
        let wide = chosen.frame[2] + self.scale.back(if left { -by } else { by });
        if chosen.boxed {
            let tenths = (wide as i64 * 254 + 36 * i64::from(POINT)) / (72 * i64::from(POINT));
            return (if by == 0 { tenths } else { (tenths + 5) / 10 * 10 }).clamp((*boxes::WIDE.start()).into(), (*boxes::WIDE.end()).into()) as u16;
        }
        // One that is turned takes more room than it is wide.
        self.parts_of(chosen, (wide as i64 * chosen.own[0] as i64 / chosen.frame[2].max(1) as i64) as i32)
    }
    /// Where a picture would stand that was drawn so many dots to the right and down, but no farther than its sheet goes. Near an edge of the
    /// text, or its middle, it is there; `fine`: only where the hand is.
    pub fn moved(&mut self, chosen: &Chosen, (x, y): (i32, i32), fine: bool) -> Option<Site> {
        let was = chosen.site?;
        let [left, top, wide, high] = chosen.frame;
        let (across, down) = (self.scale.back(x), self.scale.back(y));
        let within = |at: i32, own: i32, room: i32| at.clamp(0.min(room - own), 0.max(room - own));
        let (left, top) = (if across == 0 { left } else { within(left + across, wide, chosen.sheet.width) }, if down == 0 { top } else { within(top + down, high, chosen.sheet.height) });
        let [text, room] = chosen.text;
        let near = |at: i32| !fine && (left - text - at).abs() <= SNAP;
        let tenths = |length: i32| ((i64::from(length) * 254 + 36 * i64::from(POINT) * i64::from(length.signum())) / (72 * i64::from(POINT))).clamp(-i64::from(FAR), FAR.into()) as i16;
        let site = Site {
            across: if across == 0 { was.across } else if near(0) { Across::Left } else if near(room - wide) { Across::Right } else if near((room - wide) / 2) { Across::Middle } else { Across::At(tenths(left - text)) },
            down: match was.down { _ if down == 0 => was.down, Down::Sheet(_) => Down::Sheet(tenths(top)), Down::Lower(_) => { let lower = tenths(top - chosen.top); Down::Lower(if was.wrap.takes() { lower.max(0) } else { lower }) } },
            wrap: was.wrap,
        };
        self.moving = Some([left, top]);
        Some(site)
    }

    /// How far down the screen the middle of the first line is that some of these words are on, for each of which one is seen.
    pub fn lines_of(&mut self, editor: &Editor, all: &[(Id, Extent)]) -> Vec<(Id, i32)> {
        let (scale, height) = (self.scale, self.size.1);
        self.on(editor, |desk, set| {
            let mut found: BTreeMap<Id, i32> = BTreeMap::new();
            for seen in desk.seen(set) { for spot in &seen.leaf.spots {
                let (from, to) = (seen.y + scale.px(spot.y), seen.y + scale.px(spot.y + spot.high));
                if to <= 0 || from >= height { continue; }
                for (id, _) in all.iter().filter(|(_, extent)| spot.has(extent.from, extent.to)) { found.entry(*id).or_insert(((from + to) / 2).clamp(0, height - 1)); }
            } }
            found.into_iter().collect()
        })
    }

    // --- Drawing ---

    fn numbered(&self, editor: &Editor) -> bool { self.near.is_none() && self.main.count() > 1 && !editor.document.source.dressed }
    /// Whether it is to be drawn again: something is another one than at the last call.
    pub fn changed(&mut self, editor: &Editor, night: bool, caret: bool, words: Option<&Spelling>, talks: &Talks) -> bool {
        let words = words.map(|words| (words.stamp, editor.typing_at()));
        let now = Some(Drawn { version: editor.version, leaded: self.leaded, cursor: editor.cursor(), selection: editor.selection(), top: self.top, origin: self.near.as_ref().map(|near| near.origin), left: self.aside(), scale: self.scale, size: self.size, sizing: self.sizing, moving: self.moving, guide: self.guide, numbered: self.numbered(editor), total: self.main.total.filter(|_| self.known.ends.counts), night, caret, words, talks: (talks.tints.len(), talks.thread) });
        core::mem::replace(&mut self.drawn, now) != now
    }
    /// Draws what is seen. `cursor`: whether it is to be seen too; `words`: what is known of the words, if those that are not
    /// known are marked.
    pub fn draw(&mut self, editor: &Editor, to: &mut Dots, paper: Paper, cursor: bool, mut words: Option<&mut Spelling>, talks: &Talks) {
        to.dots.fill(paper.ground);
        let selection = editor.selection();
        let chosen = self.chosen(editor);
        self.on(editor, |desk, set| {
            let caret = if cursor && chosen.is_none() { desk.caret(set, editor.cursor()) } else { None };
            let numbered = desk.numbered(editor);
            for seen in desk.seen(set) {
                let (mut grounds, mut spots) = (Vec::new(), Vec::new());
                // That of the comment at the cursor lies over the others.
                for over in [false, true] { for &(_, Extent { from, to }, _) in talks.tints.iter().filter(|tint| tint.2 == over) {
                    for spot in seen.leaf.spots.iter().filter(|spot| spot.has(from, to)) {
                        if comments::spot(&editor.document, editor.document.paragraphs[from.paragraph].rich.look(from.at).object).is_some() && to.paragraph == from.paragraph && to.at == from.at + OBJECT.len_utf8() { spots.push(spot.caret(from.at, &mut desk.fonts)); continue; }
                        if let Some((left, right)) = spot.selected(from, to, &mut desk.fonts) { let (y, high) = spot.ground(); grounds.push(([left, y, right - left, high], if over { paper.saying } else { paper.said }, spot.part)); }
                    }
                } }
                if let (Some((from, to)), None) = (selection, chosen) {
                    for spot in &seen.leaf.spots { if let Some((left, right)) = spot.selected(from, to, &mut desk.fonts) { let (y, high) = spot.ground(); grounds.push(([left, y, right - left, high], paper.selected, spot.part)); } }
                }
                let mut wrong = Vec::new();
                if let Some(words) = &mut words {
                    for spot in &seen.leaf.spots {
                        let y = seen.y + desk.scale.px(spot.y);
                        if spot.line.is_none() || y >= desk.size.1 || y + desk.scale.px(spot.high) <= 0 { continue; }
                        let held = spot.held_bytes();
                        wrong.extend(words.marked(editor, spot.paragraph, held.start, held.end).iter().filter_map(|word| spot.under(word, &mut desk.fonts)));
                    }
                }
                let mut easel = Easel { to: &mut *to, fonts: &mut desk.fonts, shelf: &mut desk.shelf, set, scale: desk.scale, paper, left: seen.x, top: seen.y, ground: None, grounds: &grounds, wrong: &wrong, bare: true };
                easel.page(&seen.leaf.page, numbered);
                for spot in spots { easel.spot(spot); }
                if let Some((y, colour)) = talks.thread.filter(|&(y, _)| (seen.y..seen.y + desk.scale.px(seen.leaf.page.sheet.height)).contains(&(y as i32))) { easel.thread(seen.leaf.page.sheet.width, y as i32, colour); }
                if let Some((_, caret)) = caret.filter(|(page, _)| *page == seen.nth) { easel.cursor(caret); }
                if let Some(chosen) = chosen.filter(|chosen| chosen.page == seen.nth) {
                    let [x, y, wide, high] = chosen.frame;
                    let [x, y] = desk.moving.unwrap_or([x, y]);
                    let [wide, high] = desk.sizing.unwrap_or([wide, high]);
                    easel.handles([x, y, wide, high], if chosen.fixed { 0 } else if chosen.sides { 8 } else { 4 });
                }
            }
            // Where what is moved would be, on all the pages.
            if let Some(guide) = desk.guide { let x = desk.left(guide.wide) + desk.scale.px(guide.x); for y in (0..to.height as i32).step_by(6) { to.fill(x, y, 1, 4, paper.colour(crate::pages::LINK, None)); } }
        });
    }
}
