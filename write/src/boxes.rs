//! A box with words of its own that stands where a picture can (000-APP-0383). A sign among the words calls it, as one calls a note,
//! and its paragraphs stand behind the text, in `Frame::Box` with the number of the sign. No system calls: tested on the host by
//! tests/write_boxes.rs.
use crate::doc::*;
use crate::editing::{Done, Editor, Place, Selected};
use crate::paper::Paper;
use crate::site::{Across, Site};
use crate::styles::Line;
use crate::walls::{Ground, Walls};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// `wide`: in tenths of a millimetre, with the room beside its words; what else is said of it is said of cells too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Boxed { pub name: String, pub site: Site, pub wide: u16, pub walls: Walls }
pub const WIDE: core::ops::RangeInclusive<u16> = 50..=5600;
/// How wide a new one is, and one whose file does not say it.
pub const USUAL: u16 = 600;

impl Boxed {
    /// One with nothing that a box has not: behind it is a colour or nothing.
    pub fn sound(mut self) -> Boxed {
        self.wide = self.wide.clamp(*WIDE.start(), *WIDE.end());
        self.walls = self.walls.sound();
        // Two millimetres are lower than any words.
        if matches!(self.walls.high, crate::walls::High::Least(..=20)) { self.walls.high = crate::walls::High::Own; }
        if self.walls.ground == Ground::Own { self.walls.ground = Ground::Bare; }
        self
    }
    /// A new one: at the right, with words beside it.
    pub fn usual() -> Boxed { Boxed { name: String::new(), site: Site { across: Across::Right, ..Site::default() }, wide: USUAL, walls: Self::plain() } }
    /// One of which only the name is said, as it is read of a file's text.
    pub fn named(name: String) -> Boxed { Boxed { name, ..Self::usual() } }
    /// How one looks of which nothing is said.
    pub fn plain() -> Walls { Walls { ground: Ground::Bare, ..Walls::default() } }
}

/// The first name `box-N` that nothing in the document has.
pub fn unused(document: &Document) -> String {
    let taken: BTreeSet<String> = document.things.iter().filter_map(|thing| match thing { Thing::Note(name) | Thing::Box(Boxed { name, .. }) => Some(crate::inline::folded(name)), _ => None }).collect();
    (1..).map(|n| format!("box-{n}")).find(|name| !taken.contains(&crate::inline::folded(name))).unwrap_or_default()
}

/// The boxes of a document that was read stand and look as its file says; `says`: what it says of one.
pub fn dressed(document: &mut Document, says: impl Fn(&str, &Paper) -> Boxed) {
    for (&id, raw) in &document.originals {
        if let Some(Thing::Box(one)) = document.things.get_mut((id as usize).wrapping_sub(1)) { *one = Boxed { name: core::mem::take(&mut one.name), ..says(raw, &document.source.paper_of(id, raw)) }; }
    }
}

/// About how high one is with its words, in tenths of a millimetre, for a program that does not reckon that itself.
pub fn high(document: &Document, words: &[Paragraph], own: &Boxed) -> u16 {
    let [above, right, below, left] = own.walls.room.map(i64::from);
    let whole = (i64::from(own.wide) - right - left).max(20);
    let (mut high, mut gap) = (0, None);
    let mut columns: BTreeMap<Id, i64> = BTreeMap::new();
    for frame in words.iter().flat_map(|p| &p.within) { if let Frame::Cell(cell) = frame { let most = columns.entry(cell.table).or_insert(1); *most = (*most).max(i64::from(cell.column) + i64::from(cell.across.max(1))); } }
    // A row of a table is as high as its highest cell; `row`: which one it is, how high all was above it and how high it is.
    let mut row: Option<((Id, u32), u16, i64, i64)> = None;
    for paragraph in words {
        let cell = paragraph.within.iter().find_map(|frame| if let Frame::Cell(cell) = frame { Some(*cell) } else { None });
        let wide = (whole / cell.and_then(|cell| columns.get(&cell.table)).copied().unwrap_or(1)).max(20);
        match (&mut row, cell) {
            (Some((of, column, above, most)), Some(cell)) if *of == (cell.table, cell.row) => if *column != cell.column { *most = high.max(*most); (*column, high, gap) = (cell.column, *above, None); },
            (_, cell) => { if let Some((.., most)) = row { high = high.max(most); } row = cell.map(|cell| ((cell.table, cell.row), cell.column, high, high)); if cell.is_some() { gap = None; } }
        }
        let manner = document.styles.manner(paragraph);
        let size = i64::from(paragraph.rich.spans().filter_map(|(_, look)| look.size).max().unwrap_or(0).max(manner.size));
        let lines: i64 = paragraph.text().split(['\n', HARD]).map(|line| 1 + line.chars().map(crate::tables::breadth).sum::<i64>() * size * 254 / 1_440_000 / wide).sum();
        let line = match manner.line { Line::Part(part) => size * 122 * i64::from(part) / 10_000, Line::Least(least) => (size * 122 / 100).max(i64::from(least)), Line::Exact(own) => i64::from(own) };
        // The room between two of them is the larger one of theirs.
        high += lines * line + gap.map_or(i64::from(manner.above), |gap: i64| gap.max(i64::from(manner.above)));
        gap = Some(i64::from(manner.below));
    }
    if let Some((.., most)) = row { high = high.max(most); }
    let own = (high + gap.unwrap_or(0)) * 254 / 1440 + above + below + 2;
    own.clamp(10, i64::from(*crate::walls::HIGH.end())) as u16
}

/// Whether a paragraph within these may call a box: one that is itself beside the text calls none.
pub fn allowed(within: &[Frame]) -> bool { !within.iter().any(|frame| matches!(frame, Frame::Note(_) | Frame::Box(_) | Frame::End(_))) }

/// The box a paragraph stands in.
pub fn of(paragraph: &Paragraph) -> Option<Id> { match paragraph.within.first() { Some(Frame::Box(id)) => Some(*id), _ => None } }

/// Where the paragraphs of each box are.
pub fn all(paragraphs: &[Paragraph]) -> BTreeMap<Id, core::ops::Range<usize>> {
    let (mut all, mut at) = (BTreeMap::new(), 0);
    while at < paragraphs.len() {
        let id = of(&paragraphs[at]);
        let end = at + paragraphs[at..].iter().take_while(|p| of(p) == id).count();
        if let Some(id) = id { all.entry(id).or_insert(at..end); }
        at = end;
    }
    all
}

/// A box that pages show: its paragraphs, and the sign it stands beside, the first one that can have it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called { pub range: core::ops::Range<usize>, pub paragraph: usize, pub at: usize }
pub fn shown(document: &Document) -> BTreeMap<Id, Called> {
    let (mut all, mut shown) = (all(&document.paragraphs), BTreeMap::new());
    for (paragraph, p) in document.paragraphs.iter().enumerate().take(if all.is_empty() { 0 } else { usize::MAX }).filter(|(_, p)| !p.raw() && allowed(&p.within)) {
        for (range, look) in p.rich.spans() { if let Some(own) = all.remove(&look.object) { shown.insert(look.object, Called { range: own, paragraph, at: range.start }); } }
    }
    shown
}

/// The words of boxes that were read where these are called stand behind all others; those that nothing calls are words like others.
pub fn settled(document: &Document, paragraphs: &mut Vec<Paragraph>) {
    let within = |p: &Paragraph| p.within.iter().position(|frame| matches!(frame, Frame::Box(_)));
    if !paragraphs.iter().any(|p| within(p).is_some()) { return; }
    let body: Vec<Paragraph> = paragraphs.iter().filter(|p| within(p).is_none() && allowed(&p.within)).cloned().collect();
    let called = called(document, &body);
    let (mut boxed, mut all) = (Vec::new(), Vec::with_capacity(paragraphs.len()));
    for mut p in paragraphs.drain(..) {
        let Some(at) = within(&p) else { all.push(p); continue };
        if matches!(p.within[at], Frame::Box(id) if called.contains(&id)) { p.within.drain(..at); boxed.push(p); } else { p.within.remove(at); all.push(p); }
    }
    all.append(&mut boxed);
    *paragraphs = all;
}

/// The boxes that some paragraphs call, in their order.
pub fn called(document: &Document, paragraphs: &[Paragraph]) -> Vec<Id> {
    let mut all = Vec::new();
    for run in paragraphs.iter().flat_map(|p| &p.rich.runs) { let id = run.look.object; if matches!(document.get(id), Some(Thing::Box(_))) && !all.contains(&id) { all.push(id); } }
    all
}

impl Editor {
    /// The box the cursor is in, or whose sign it is at.
    pub fn box_here(&self) -> Option<Id> {
        let cursor = self.cursor();
        let here = &self.document.paragraphs[cursor.paragraph];
        if let Some(id) = of(here) { return Some(id); }
        // Of what is selected the first sign, as a press takes a box.
        let cursor = self.selection().map_or(cursor, |(from, _)| from);
        let here = &self.document.paragraphs[cursor.paragraph];
        let before = Some(cursor.at).filter(|&at| at > 0).map(|at| crate::editing::before(here.text(), at));
        [Some(cursor.at), before].into_iter().flatten().map(|at| here.rich.look(at).object).find(|&id| matches!(self.document.get(id), Some(Thing::Box(_))))
    }
    /// Whether a box can be called here.
    pub fn calls_box(&self) -> Done {
        let here = self.here();
        if here.raw() || matches!(here.kind, Kind::Rule | Kind::Kept) { return Err("A box is called from a text"); }
        if !allowed(&here.within) { return Err("Notes, boxes, heads and feet of pages call no box"); }
        Ok(())
    }
    /// A box called at the cursor, with an empty paragraph to be typed.
    pub fn put_box(&mut self, one: Boxed) -> Done {
        self.step(|editor| {
            editor.erase_selected()?;
            editor.calls_box()?;
            let id = editor.document.thing(Thing::Box(Boxed { name: unused(&editor.document), ..one }.sound()));
            editor.object(id);
            let end = editor.document.paragraphs.len();
            editor.lay(end..end, alloc::vec![Paragraph { within: alloc::vec![Frame::Box(id)], ..Paragraph::default() }]);
            editor.put_cursor(end, 0);
            Ok(())
        })
    }
    /// The box here stands and looks otherwise; its name stays.
    pub fn set_box(&mut self, one: Boxed) -> Done {
        let Some(id) = self.box_here() else { return Err("There is no box here") };
        let Some(Thing::Box(was)) = self.document.get(id) else { return Err("There is no box here") };
        let new = Boxed { name: was.name.clone(), ..one }.sound();
        if *was == new { return Ok(()); }
        self.step(|editor| {
            let (selected, new) = (editor.selected, editor.document.thing(Thing::Box(new)));
            if let Some(said) = editor.document.originals.get(&id).cloned() { editor.document.originals.insert(new, said); }
            for nth in 0..editor.document.paragraphs.len() {
                let here = &editor.document.paragraphs[nth];
                if of(here) != Some(id) && !here.rich.runs.iter().any(|run| run.look.object == id) { continue; }
                let mut other = here.clone();
                for run in &mut other.rich.runs { if run.look.object == id { run.look.object = new; } }
                for frame in &mut other.within { if *frame == Frame::Box(id) { *frame = Frame::Box(new); } }
                editor.put(nth..nth + 1, alloc::vec![other]);
            }
            editor.selected = selected;
            Ok(())
        })
    }
    /// The box here goes with its words; the cursor stands where its sign was.
    pub fn drop_box(&mut self) -> Done {
        let Some(id) = self.box_here() else { return Err("There is no box here") };
        let Some(at) = self.document.paragraphs.iter().enumerate().find_map(|(paragraph, p)| p.rich.spans().find(|(_, look)| look.object == id).map(|(range, _)| Place { paragraph, at: range.start })) else { return Err("There is no box here") };
        self.go(at, false);
        self.go(Place { at: at.at + OBJECT.len_utf8(), ..at }, true);
        self.erase(false, false)
    }
    /// The words of a box whose sign is gone go too.
    pub(crate) fn unboxed(&mut self, id: Id) {
        while let Some(begins) = self.document.paragraphs.iter().position(|p| of(p) == Some(id)) {
            let count = self.document.paragraphs[begins..].iter().take_while(|p| of(p) == Some(id)).count();
            let mut selected: Selected = self.selected;
            self.lay(begins..begins + count, Vec::new());
            // The cursor may have stood in it, or behind it.
            for place in core::iter::once(&mut selected.cursor).chain(selected.anchor.as_mut()) {
                if place.paragraph >= begins + count { place.paragraph -= count; } else if place.paragraph >= begins { *place = Place { paragraph: begins.saturating_sub(1), at: 0 }; }
            }
            self.selected = selected;
        }
    }
}
