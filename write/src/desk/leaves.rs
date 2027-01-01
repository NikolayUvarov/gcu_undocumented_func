//! The pages of a document as they are asked for (258-APP-0344): made one after another, kept near the place one looks at,
//! and after a change of the document made again from where it is. No system calls: tested on the host by
//! tests/write_desk_host.rs.
use super::spots::{Leaf, Part, Spot};
use crate::doc::*;
use crate::editing::Place;
use crate::ends::Folio;
use crate::pages::paging::{self, Pager};
use crate::pages::{Setting, Sheet};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::faces::Fonts;

/// So many states at the beginnings of pages are kept; of more pages that of every second one, every fourth one and so on.
const STATES: usize = 64;
/// The pages kept on each side of the one asked for last.
const NEAR: usize = 4;
/// The pages looked through for a place in a long note.
const LONG: usize = 400;

/// A page that was made: how things stood when it was begun, the notes that what came to it then names, the first place of
/// the text on it or on one that a row goes on to, and the last paragraph that is on a page up to it.
struct Begun { sheet: Sheet, state: Option<Pager>, used: usize, told: usize, named: Vec<Id>, first: Place, last: usize, /** The paragraphs that begin on it, and the number it says. */ begins: Vec<paging::Begins>, folio: Option<Folio> }

/// Pages in a row from a paragraph on.
pub struct Run { pub origin: usize, begun: Vec<Begun>, /** How things stand after the last of them. */ ahead: Pager, /** There are no more. */ pub complete: bool, /** How many there are, or were before the last change. */ pub total: Option<usize>, step: usize, leaves: BTreeMap<usize, Rc<Leaf>>, asked: usize, /** The pages of the headings, told once when all pages are made. */ pub leads: Option<Rc<[Option<Folio>]>> }

impl Run {
    pub fn new(set: &Setting, origin: usize) -> Self { Self { origin, begun: Vec::new(), ahead: Pager::from(set, origin), complete: false, total: None, step: 1, leaves: BTreeMap::new(), asked: 0, leads: None } }

    /// The pages made so far.
    pub fn count(&self) -> usize { self.begun.len() }

    /// The sheet of a page, which is made if there is one.
    pub fn sheet(&mut self, nth: usize, set: &Setting, fonts: &mut Fonts) -> Option<Sheet> {
        while nth >= self.begun.len() { if !self.more(set, fonts) { return None; } }
        self.sheet_of(nth)
    }
    /// That of one that was made.
    pub fn sheet_of(&self, nth: usize) -> Option<Sheet> { self.begun.get(nth).map(|begun| begun.sheet) }

    /// The first place of the text on a page.
    pub fn first(&self, nth: usize) -> Place { self.begun.get(nth).map_or(Place::default(), |begun| begun.first) }

    fn holds(&self, nth: usize) -> bool { nth % self.step == 0 || nth.abs_diff(self.asked) <= NEAR }

    /// Makes one more page; false: there are no more.
    pub fn more(&mut self, set: &Setting, fonts: &mut Fonts) -> bool {
        if self.complete { return false; }
        let nth = self.begun.len();
        let goes_on = self.ahead.goes_on();
        let (used, told, named) = (self.ahead.used(), self.ahead.told().len(), self.ahead.names());
        let state = self.holds(nth).then(|| self.ahead.clone());
        let Some(page) = self.ahead.next(set, fonts) else { self.completed(set); return false };
        let (begins, folio, sheet) = (page.begins(set), page.known(), page.sheet);
        let leaf = Leaf::new(set, page.dressed(set, self.total, fonts));
        let before = self.begun.last().map_or((Place { paragraph: self.origin, at: 0 }, self.origin), |begun| (begun.first, begun.last));
        let texts = || leaf.spots.iter().filter(|spot| spot.part == Part::Text);
        let first = texts().map(Spot::first).min().unwrap_or(before.0);
        if goes_on { for begun in self.begun.iter_mut().rev().take_while(|begun| begun.first > first) { begun.first = first; } }
        self.begun.push(Begun { sheet, state, used, told, named, first, last: texts().map(|spot| spot.paragraph).max().unwrap_or(0).max(before.1), begins, folio });
        self.keep(nth, Rc::new(leaf));
        if self.begun.len() / self.step > STATES {
            self.step *= 2;
            for nth in 0..self.begun.len() { if !self.holds(nth) { self.begun[nth].state = None; } }
        }
        true
    }

    // How many there are is known now: heads and feet that say it are set again.
    fn completed(&mut self, set: &Setting) {
        let total = Some(self.begun.len());
        if core::mem::replace(&mut self.total, total) != total && set.ends.counts { self.leaves.clear(); }
        if set.contents.paged() { self.leads = Some(paging::leads(set, self.begun.iter().map(|begun| (&begun.begins, begun.folio)))); }
        self.complete = true;
    }
    /// The heads and feet are others now, as high as they were, or the numbers among the words.
    pub fn redressed(&mut self) { self.leaves.clear(); }

    fn keep(&mut self, nth: usize, leaf: Rc<Leaf>) { if nth.abs_diff(self.asked) <= NEAR { self.leaves.insert(nth, leaf); } }

    /// A page by its number from 0 on; none if there are not so many.
    pub fn leaf(&mut self, nth: usize, set: &Setting, fonts: &mut Fonts) -> Option<Rc<Leaf>> {
        if nth.abs_diff(self.asked) > NEAR || self.asked >= self.begun.len() { self.look(nth); }
        if let Some(leaf) = self.leaves.get(&nth) { return Some(leaf.clone()); }
        while nth >= self.begun.len() { if !self.more(set, fonts) { return None; } }
        if let Some(leaf) = self.leaves.get(&nth) { return Some(leaf.clone()); }
        // From the last state that is kept before it.
        let from = (0..=nth).rev().find(|&at| self.begun[at].state.is_some())?;
        let mut state = self.begun[from].state.clone()?;
        for at in from..=nth {
            if self.holds(at) && self.begun[at].state.is_none() { self.begun[at].state = Some(state.clone()); }
            let page = state.next(set, fonts)?;
            if at.abs_diff(self.asked) <= NEAR && !self.leaves.contains_key(&at) { let leaf = Leaf::new(set, page.dressed(set, self.total, fonts)); self.leaves.insert(at, Rc::new(leaf)); }
        }
        self.leaves.get(&nth).cloned()
    }
    // What is far from the page looked at is not kept.
    fn look(&mut self, nth: usize) {
        self.asked = nth;
        self.leaves.retain(|&at, _| at.abs_diff(nth) <= NEAR);
        for at in 0..self.begun.len() { if self.begun[at].state.is_some() && !self.holds(at) { self.begun[at].state = None; } }
    }

    /// A page as it was asked for last, if it is kept.
    pub fn kept(&self, nth: usize) -> Option<Rc<Leaf>> { self.leaves.get(&nth).cloned() }

    /// Whether the page a place of the text is on was made already. The cells of a row that is parted go on beside one another.
    pub fn passed(&self, place: Place) -> bool { self.complete || !self.ahead.goes_on() && self.begun.last().is_some_and(|begun| begun.first > place || begun.last > place.paragraph) }

    /// The page and the line a place of the text is on, if it is on any.
    pub fn find(&mut self, place: Place, set: &Setting, fonts: &mut Fonts) -> Option<(usize, usize)> {
        while !self.passed(place) { if !self.more(set, fonts) { break; } }
        let (from, to) = (self.begun.partition_point(|begun| begun.last < place.paragraph), self.begun.partition_point(|begun| begun.first <= place));
        (from..to).rev().find_map(|nth| Some((nth, self.leaf(nth, set, fonts)?.spot_of(place)?)))
    }
    /// The same of a place in a box that this paragraph calls: it is on the page of one of its lines, mostly the first.
    pub fn find_box(&mut self, id: Id, paragraph: usize, place: Place, set: &Setting, fonts: &mut Fonts) -> Option<(usize, usize)> {
        let (first, end) = (Place { paragraph, at: 0 }, Place { paragraph, at: usize::MAX });
        while !self.passed(first) { if !self.more(set, fonts) { break; } }
        let (from, to) = (self.begun.partition_point(|begun| begun.last < paragraph), self.begun.partition_point(|begun| begun.first <= end));
        (from..to).find_map(|nth| { let leaf = self.leaf(nth, set, fonts)?; if leaf.framed.iter().any(|one| one.thing == id) { leaf.spot_of(place).map(|spot| (nth, spot)) } else { None } })
    }
    /// The page and the line, among those that are no text of its own, that a list of contents has for a heading; `line`: which of its lines.
    pub fn find_listed(&mut self, (paragraph, head, line): (usize, usize, usize), set: &Setting, fonts: &mut Fonts) -> Option<(usize, usize)> {
        let end = Place { paragraph, at: usize::MAX };
        while !self.passed(end) { if !self.more(set, fonts) { break; } }
        let (from, to) = (self.begun.partition_point(|begun| begun.last < paragraph), self.begun.partition_point(|begun| begun.first <= end));
        (from..to).find_map(|nth| Some((nth, self.leaf(nth, set, fonts)?.listed.iter().position(|one| (one.paragraph, one.head, one.line) == (paragraph, head, line))?)))
    }
    /// The same of a place in a note that is named at `named`.
    pub fn find_note(&mut self, id: Id, named: Place, place: Place, set: &Setting, fonts: &mut Fonts) -> Option<(usize, usize)> {
        self.find(named, set, fonts)?;
        let nth = self.ahead.told().iter().position(|&told| told == id)?;
        let from = self.begun.partition_point(|begun| begun.told <= nth).saturating_sub(1);
        for nth in from..from + LONG {
            let leaf = self.leaf(nth, set, fonts)?;
            if let Some(spot) = leaf.spot_of(place) { return Some((nth, spot)); }
            if nth > from && leaf.page.notes.is_empty() { return None; }
        }
        None
    }

    /// The document is another one from this paragraph on, and so are some notes: the pages before stay. `moved`: the other
    /// notes, or the boxes, are paragraphs of other numbers now.
    pub fn changed(&mut self, first: usize, another: &dyn Fn(Id) -> bool, moved: bool, set: &Setting) {
        let notes = self.ahead.told().iter().position(|&id| another(id)).unwrap_or(usize::MAX);
        if moved {
            self.leaves.retain(|_, leaf| leaf.page.notes.is_empty() && leaf.framed.is_empty());
            for begun in &mut self.begun { if begun.state.as_ref().is_some_and(Pager::owes) { begun.state = None; } }
        }
        // Whether a paragraph is a table's last one is told by the one after it.
        let stays = |begun: &Begun| begun.used == self.origin || begun.used < first && begun.told <= notes && !begun.named.iter().any(|&id| another(id));
        let kept = self.begun.iter().take_while(|begun| stays(begun)).count();
        let last = (0..kept).rev().find(|&nth| self.begun[nth].state.is_some());
        let ends = !(moved && self.ahead.owes()) && kept == self.begun.len() && self.ahead.used() < first && self.ahead.told().len() <= notes && !self.ahead.names().into_iter().any(another);
        if ends { return; }
        let state = last.and_then(|nth| self.begun[nth].state.take()).unwrap_or_else(|| Pager::from(set, self.origin));
        let last = last.unwrap_or(0);
        self.begun.truncate(last);
        self.leaves.split_off(&last);
        (self.ahead, self.complete, self.leads) = (state, false, None);
    }
}
