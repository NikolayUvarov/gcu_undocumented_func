//! The papers of a document's parts (000-APP-0384): the first is on the document's own; a paragraph that begins a page may bring
//! another one, which holds up to the next that does. No system calls: tested on the host by tests/write_sheets.rs.
use crate::containers;
use crate::doc::*;
use crate::editing::{fixed, Done, Editor};
use crate::ends::On;
use crate::paper::Paper;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// Whether the paper can become another one with a paragraph: one of the text, or the first of a table in it.
pub fn takes(paragraphs: &[Paragraph], nth: usize) -> bool {
    let within = &paragraphs[nth].within;
    if apart(&paragraphs[nth]) { return false; }
    within.iter().position(|frame| matches!(frame, Frame::Cell(_))).is_none_or(|depth| containers::begins(paragraphs, nth, depth) && containers::whole(paragraphs, nth, depth).start == nth)
}

/// Whether it may bring a paper by where it stands: in the text, or in the first cell of a table in it.
pub fn may(paragraph: &Paragraph) -> bool { !apart(paragraph) && paragraph.within.iter().all(|frame| !matches!(frame, Frame::Cell(cell) if (cell.row, cell.column) != (0, 0))) }
// It is of a note, a box, a head or a foot.
fn apart(paragraph: &Paragraph) -> bool { matches!(paragraph.within.first(), Some(Frame::Note(_) | Frame::Box(_) | Frame::End(_))) }
/// Whether nothing of a paragraph is seen among the text.
pub fn aside(paragraph: &Paragraph) -> bool { matches!(paragraph.kind, Kind::Html | Kind::Matter | Kind::Kept) || apart(paragraph) }

/// The paragraphs that bring a paper with them, and which; the first is the document's, unless its first words bring one.
pub fn papers(document: &Document) -> Vec<(usize, Paper)> {
    let (mut all, mut any) = (alloc::vec![(0, document.paper)], false);
    for (nth, paragraph) in document.paragraphs.iter().enumerate() {
        if let Some(paper) = paragraph.page.sheet().filter(|_| takes(&document.paragraphs, nth)) { if any { all.push((nth, *paper)); } else { all[0].1 = *paper; } }
        any |= !aside(paragraph);
    }
    all
}
/// The paper a document begins on.
pub fn first(document: &Document) -> Paper { papers(document)[0].1 }

/// The paragraph of the text whose page one is on: of a note or a box that which calls it.
pub fn home(document: &Document, nth: usize) -> usize {
    let mut nth = nth;
    // A note may be named in a box, and a box called in a note.
    for _ in 0..4 {
        let Some(id) = document.paragraphs[nth].within.first().and_then(Frame::called) else { break };
        let Some(by) = document.paragraphs.iter().position(|p| p.rich.runs.iter().any(|run| run.look.object == id) && p.within.first().and_then(Frame::called) != Some(id)) else { return 0 };
        nth = by;
    }
    if apart(&document.paragraphs[nth]) { 0 } else { nth }
}
/// Which of those papers holds at a paragraph.
pub fn part(papers: &[(usize, Paper)], nth: usize) -> usize { papers.partition_point(|(first, _)| *first <= nth).max(1) - 1 }
/// The paper a paragraph is on.
pub fn at(document: &Document, nth: usize) -> Paper { let all = papers(document); other(document, &document.paragraphs[nth]).unwrap_or_else(|| all[part(&all, home(document, nth))].1) }
/// That of a head or a foot that only some sections of its file have.
fn other(document: &Document, paragraph: &Paragraph) -> Option<Paper> { match crate::ends::of(paragraph)?.on { On::Other(nth) => document.source.headed.papers.get(usize::from(nth)).copied(), _ => None } }

/// The papers that what stands in the text is on, by the numbers of the things, if there are several: those of a note are on that of
/// its sign.
pub fn things(document: &Document) -> BTreeMap<Id, Paper> {
    let (all, mut out) = (papers(document), BTreeMap::new());
    if all.len() < 2 && document.source.headed.papers.iter().all(|paper| *paper == all[0].1) { return out; }
    // A box may be called in a note, and a note in a box.
    for _ in 0..3 {
        for (nth, paragraph) in document.paragraphs.iter().enumerate() {
            let own = if let Some(id) = paragraph.within.first().and_then(Frame::called) { out.get(&id).copied() } else { other(document, paragraph).or_else(|| Some(all[if apart(paragraph) { 0 } else { part(&all, nth) }].1)) };
            let Some(own) = own else { continue };
            out.extend(paragraph.rich.runs.iter().map(|run| run.look.object).filter(|id| *id != 0).map(|id| (id, own)));
        }
    }
    out
}
// The key of a thing by its number, which none of what a file says has.
const NAMED: u64 = 1 << 63;
fn named(id: Id) -> u64 { NAMED | u64::from(id) }
// What a file says of a thing, as a number.
fn sum(raw: &str) -> u64 { raw.bytes().fold(0xcbf2_9ce4_8422_2325, |sum, b| (sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)) & !NAMED }
/// A document that was read knows which paper each thing of its file was on that is not on the first.
pub fn held(document: &mut Document) {
    let all = papers(document);
    let things = things(document);
    let lists = document.paragraphs.iter().enumerate().filter(|(_, p)| all.len() > 1 && matches!(p.kind, Kind::Contents(_))).map(|(nth, p)| (p.face, all[part(&all, nth)].1));
    let mut held: BTreeMap<u64, Vec<(Id, Paper)>> = BTreeMap::new();
    for (id, paper) in things.into_iter().chain(lists) { if let Some(raw) = document.originals.get(&id) { held.entry(sum(raw)).or_default().push((id, paper)); } }
    let first = document.source.paper;
    document.source.papers = held.into_iter().flat_map(|(sum, all)| {
        // Of which the file says the same on several papers, each is known by its number.
        let one = all.iter().all(|(_, paper)| *paper == all[0].1);
        if one { alloc::vec![(sum, all[0].1)] } else { all.into_iter().map(|(id, paper)| (named(id), paper)).collect() }
    }).filter(|(key, paper)| *paper != first || key & NAMED != 0).collect();
    document.source.parts = all[1..].iter().map(|(_, paper)| *paper).collect();
}
/// Whether the document's parts are on the papers that they have in its file.
pub fn stay(document: &Document) -> bool { document.paper == document.source.paper && papers(document)[1..].iter().map(|(_, paper)| paper).eq(&document.source.parts) }
impl Source {
    /// The paper that a thing was on, by its number and what the file says of it.
    pub fn paper_of(&self, id: Id, raw: &str) -> Paper { if self.papers.is_empty() { self.paper } else { self.papers.get(&named(id)).or_else(|| self.papers.get(&sum(raw))).copied().unwrap_or(self.paper) } }
}

/// Said one way: the first paper is the document's, one that is the `same` as that before it is but a page that begins, and none is
/// where it holds for nothing.
pub fn settled(document: &mut Document, same: impl Fn(&Paper, &Paper) -> bool) {
    let all = papers(document);
    document.paper = all[0].1;
    let (mut now, mut any) = (document.paper, false);
    for nth in 0..document.paragraphs.len() {
        if let Some(paper) = document.paragraphs[nth].page.sheet().copied() {
            let holds = takes(&document.paragraphs, nth);
            if !holds || !any || same(&paper, &now) { document.paragraphs[nth].page = Opens::from(any || !holds); } else { now = paper; }
        }
        any |= !aside(&document.paragraphs[nth]);
    }
}

/// Whether the pages of a document have a head and a foot, those of the first page aside.
pub fn heads(document: &Document) -> [bool; 2] { [0, 1].map(|foot| document.paragraphs.iter().any(|p| crate::ends::of(p).is_some_and(|end| [foot, 4 + foot].contains(&end.nth())))) }
/// Where there is no head, or no foot, no part has a place of its own for it: what a file cannot say. Whether something is otherwise now.
pub fn headed(document: &mut Document, heads: [bool; 2]) -> bool {
    let (first, mut other) = (first(document), false);
    for paragraph in &mut document.paragraphs {
        let Some(paper) = paragraph.page.sheet() else { continue };
        let ends = core::array::from_fn(|foot| if heads[foot] { paper.ends[foot] } else { first.ends[foot].min(paper.high / 2) });
        if ends != paper.ends { (paragraph.page, other) = (Paper { ends, ..*paper }.into(), true); }
    }
    other
}

/// What of a document another paper is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum For { /** All of it. */ All, /** One of its parts. */ Part(usize), /** What comes after the cursor in its part. */ Rest, /** The paragraphs that are selected, and tables as a whole. */ Selected }

impl Editor {
    /// What stands at `nth` after something before it was taken out begins the page that this began, if it can.
    pub(crate) fn begins(&mut self, nth: usize, page: Opens) {
        let Some(paragraph) = self.document.paragraphs.get(nth).filter(|p| page.on() && !aside(p)) else { return };
        if takes(&self.document.paragraphs, nth) { let page = paragraph.page.or(&page); self.opens(nth, page); }
    }
    /// Something put in at the cursor. The papers it brings hold for it alone: what comes after it stays on its own.
    pub(crate) fn beside_sheets(&mut self, put: impl FnOnce(&mut Self) -> Done) -> Done {
        let nth = self.selected.cursor.paragraph;
        let (was, inside) = (at(&self.document, nth), apart(&self.document.paragraphs[nth]));
        put(self)?;
        if inside { return Ok(()); }
        let all = papers(&self.document);
        // What stood after the cursor is a paragraph of its own now, or it goes on in what was put in.
        let place = self.selected.cursor;
        let from = place.paragraph + usize::from(place.at > 0 || self.document.paragraphs[place.paragraph].text().is_empty());
        let paragraphs = &self.document.paragraphs;
        let Some(next) = (from..paragraphs.len()).find(|&nth| !aside(&paragraphs[nth]) && takes(paragraphs, nth)) else { return Ok(()) };
        if paragraphs[next].page.sheet().is_none() && all[part(&all, next)].1 != was { self.opens(next, was.into()); }
        Ok(())
    }

    // What a paragraph begins with is another thing.
    fn opens(&mut self, nth: usize, page: Opens) {
        if self.document.paragraphs[nth].page == page { return; }
        let selected = self.selected;
        let other = Paragraph { page, ..self.document.paragraphs[nth].clone() };
        self.put(nth..nth + 1, alloc::vec![other]);
        self.selected = selected;
    }
    // All other papers of the text become what is made of them.
    pub(crate) fn each_sheet(&mut self, make: impl Fn(&Paper) -> Opens) {
        for nth in 0..self.document.paragraphs.len() { if let Some(page) = self.document.paragraphs[nth].page.sheet().map(&make) { self.opens(nth, page); } }
    }
    // The paper of a part, which may be that of the one before it.
    fn sheet_of(&mut self, part: usize, paper: Paper) {
        let all = papers(&self.document);
        let Some(&(first, _)) = all.get(part) else { return };
        if part > 0 { return self.opens(first, if all[part - 1].1 == paper { Opens::page() } else { paper.into() }); }
        self.missed |= self.document.recording && self.document.paper != paper;
        self.told_paper(paper);
        // The first words may have brought it.
        let end = all.get(1).map_or(self.document.paragraphs.len(), |next| next.0);
        for nth in 0..end { if self.document.paragraphs[nth].page.sheet().is_some() { self.opens(nth, Opens::default()); } }
    }

    /// Another paper for the document, or for a part of it.
    pub fn papered(&mut self, paper: Paper, what: For) -> Done {
        match what {
            For::All => self.step(|editor| { editor.sheet_of(0, paper); editor.each_sheet(|_| Opens::page()); Ok(()) }),
            For::Part(part) => self.step(|editor| {
                // The one after it is on another paper all the same, if it was.
                let after = papers(&editor.document).get(part + 1).copied();
                editor.sheet_of(part, paper);
                if let Some((first, own)) = after { editor.opens(first, if own == paper { Opens::page() } else { own.into() }); }
                Ok(())
            }),
            For::Rest => {
                let place = self.selected.cursor;
                if apart(&self.document.paragraphs[place.paragraph]) { return Err("Another paper begins in the text, not in a note, a box, a head or a foot"); }
                let first = containers::first(&self.document, place.paragraph);
                let all = papers(&self.document);
                let part = part(&all, first);
                // Where a part begins it is all of it.
                let begins = if part > 0 { all[part].0 == first } else { self.document.paragraphs[..first].iter().all(aside) };
                if begins && (first < place.paragraph || place.at == 0) { return self.papered(paper, For::Part(part)); }
                self.step(|editor| {
                    editor.selected.anchor = None;
                    let mut first = first;
                    if first == place.paragraph && place.at > 0 {
                        if editor.here().raw() || fixed(editor.here()) { return Err("A page does not begin inside of this"); }
                        editor.parted(true)?;
                        first = editor.selected.cursor.paragraph;
                    }
                    let own = editor.document.paragraphs[first].page.sheet().is_none();
                    editor.opens(first, if all[part].1 == paper && own { Opens::page() } else { paper.into() });
                    if let Some(&(next, own)) = papers(&editor.document).iter().find(|(nth, _)| *nth > first) { editor.opens(next, if own == paper { Opens::page() } else { own.into() }); }
                    Ok(())
                })
            }
            For::Selected => {
                let lines = self.lines();
                if self.document.paragraphs[lines.clone()].iter().any(apart) { return Err("Another paper is for the text, not for a note, a box, a head or a foot"); }
                let first = containers::first(&self.document, lines.start);
                let end = { let last = lines.end - 1; self.document.paragraphs[last].within.iter().position(|frame| matches!(frame, Frame::Cell(_))).map_or(lines.end, |depth| containers::whole(&self.document.paragraphs, last, depth).end) };
                self.step(|editor| {
                    let all = papers(&editor.document);
                    let was = |nth: usize| all[part(&all, nth)].1;
                    // What comes after it stays on the paper it was on.
                    let next = (end..editor.document.paragraphs.len()).find(|&nth| !aside(&editor.document.paragraphs[nth]));
                    if let Some(next) = next.filter(|&next| takes(&editor.document.paragraphs, next)) { editor.opens(next, if was(next) == paper { Opens::page() } else { was(next).into() }); }
                    for nth in first + 1..end { if editor.document.paragraphs[nth].page.sheet().is_some() { editor.opens(nth, Opens::page()); } }
                    if editor.document.paragraphs[..first].iter().all(aside) { editor.sheet_of(0, paper); return Ok(()); }
                    let before = was(first - 1);
                    editor.opens(first, if before == paper { Opens::page() } else { paper.into() });
                    Ok(())
                })
            }
        }
    }
}
