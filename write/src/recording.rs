//! What is done to a text is recorded as changes (258-APP-0348): what the user puts in is marked so, and what they take out
//! stays, marked, but for what they had put in. The switch is the document's own. No system calls: tested on the host by
//! tests/write_changes_host.rs.
use crate::changes::{caged, together};
use crate::containers::whole;
use crate::doc::*;
use crate::editing::{after, before, fixed, Done, Editor, Place};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// Whether two moments are of one day.
fn day(a: &str, b: &str) -> bool { a.get(..10) == b.get(..10) }

impl Document {
    /// The number of a change: the one it has, or a new one.
    pub(crate) fn change_of(&mut self, change: Change) -> Id {
        if change == Change::default() { return 0; }
        match self.things.iter().rposition(|thing| matches!(thing, Thing::Change(other) if *other == change)) { Some(at) => at as Id + 1, None => self.thing(Thing::Change(change)) }
    }
}

impl Editor {
    /// Changes are recorded from now on, or no more: a step.
    pub fn record(&mut self, on: bool) -> Done { self.step(|editor| { editor.told_to_record(on); Ok(()) }) }
    /// Whether something was done since this was asked last that is not recorded, though it should be.
    pub fn missed(&mut self) -> bool { core::mem::take(&mut self.missed) }

    /// The change of what the user puts in at the cursor: that of what they put in beside it on this day, if there is some.
    pub(crate) fn mine(&mut self) -> Id {
        if !self.document.recording { return 0; }
        let Place { paragraph, at } = self.selected.cursor;
        let p = &self.document.paragraphs[paragraph];
        let first = if at > 0 { p.rich.look(before(p.text(), at)).change } else { paragraph.checked_sub(1).map_or(0, |nth| self.document.paragraphs[nth].end) };
        let next = if at < p.text().len() { p.rich.look(at).change } else { p.end };
        let own = |id: &Id| self.document.change(*id).is_some_and(|change| change.gone.is_none() && change.came.as_ref().is_some_and(|hand| hand.who == self.hand.who && !hand.moved && day(&hand.when, &self.hand.when)));
        if let Some(id) = [first, next].into_iter().find(own) { return id; }
        self.document.change_of(Change { came: Some(self.hand.clone()), gone: None })
    }
    /// Whether the user put in all that stands between two places.
    pub(crate) fn all_mine(&self, from: Place, to: Place) -> bool {
        (from.paragraph..=to.paragraph).all(|nth| {
            let (start, end) = (if nth == from.paragraph { from.at } else { 0 }, if nth == to.paragraph { to.at } else { usize::MAX });
            self.document.paragraphs[nth].rich.spans().filter(|(range, _)| range.start < end && range.end > start).all(|(_, look)| self.own(look.change) || matches!(self.document.get(look.object), Some(Thing::Spot(_))))
        })
    }
    fn own(&self, id: Id) -> bool { self.document.change(id).and_then(|change| change.came.as_ref()).is_some_and(|hand| hand.who == self.hand.who) }

    /// The nearest place from which something that is not taken out yet follows, or comes before.
    pub(crate) fn past_gone(&self, from: Place, back: bool) -> Place {
        let of = &self.document;
        let mut place = from;
        loop {
            let p = &of.paragraphs[place.paragraph];
            if back {
                if place.at > 0 { let to = before(p.text(), place.at); if !of.gone(p.rich.look(to).change) { return place; } place.at = to; continue; }
                let Some(nth) = place.paragraph.checked_sub(1).filter(|&nth| of.gone(of.paragraphs[nth].end)) else { return place };
                place = Place { paragraph: nth, at: of.paragraphs[nth].text().len() };
            } else {
                if place.at < p.text().len() { if !of.gone(p.rich.look(place.at).change) { return place; } place.at = after(p.text(), place.at); continue; }
                if !of.gone(p.end) || place.paragraph + 1 == of.paragraphs.len() { return place; }
                place = Place { paragraph: place.paragraph + 1, at: 0 };
            }
        }
    }

    // Who takes something out and when: as beside it, if the user did that on this day.
    fn hand_at(&self, from: Place, to: Place) -> Hand {
        let of = |place: Place, back: bool| {
            let p = &self.document.paragraphs[place.paragraph];
            let id = match (back, place.at) { (true, 0) => place.paragraph.checked_sub(1).map_or(0, |nth| self.document.paragraphs[nth].end), (true, at) => p.rich.look(before(p.text(), at)).change, (false, at) if at < p.text().len() => p.rich.look(at).change, _ => p.end };
            self.document.change(id).and_then(|change| change.gone.clone()).filter(|hand| hand.who == self.hand.who && !hand.moved && day(&hand.when, &self.hand.when))
        };
        of(from, true).or_else(|| of(to, false)).unwrap_or_else(|| self.hand.clone())
    }
    // The change of something once the user takes it out, and whether they had put it in.
    fn once_taken(&mut self, id: Id, hand: &Hand) -> (Id, bool) {
        let change = self.document.change(id).cloned().unwrap_or_default();
        if change.gone.is_some() { return (id, false); }
        let own = self.own(id);
        (self.document.change_of(Change { came: change.came, gone: Some(hand.clone()) }), own)
    }
    // Words that the user takes out, and whether they had put some of them in: those are to be settled.
    fn struck(&mut self, rich: &Rich, hand: &Hand) -> (Rich, bool) {
        let (mut out, mut mine) = (Rich::default(), false);
        // A comment on a place is no change: it stays with the words around it, or goes alone.
        let spot = |of: &Document, look: Look| matches!(of.get(look.object), Some(Thing::Spot(_)));
        let alone = rich.spans().all(|(_, look)| spot(&self.document, look));
        for (range, look) in rich.spans() {
            if spot(&self.document, look) { if !alone { out.push(&rich.text[range], look); } continue; }
            if crate::changes::unseen(&self.document, look) { out.push(&rich.text[range], look); continue; }
            let (change, own) = self.once_taken(look.change, hand);
            mine |= own;
            out.push(&rich.text[range], Look { change, ..look });
        }
        (out, mine)
    }

    /// What stands between two places is taken out by the user; the cursor is before it then (`back`), or after it. False: there
    /// is something among it that no change can say.
    pub(crate) fn strike(&mut self, from: Place, to: Place, back: bool) -> bool {
        let (first, last) = (from.paragraph, to.paragraph);
        let all = &self.document.paragraphs;
        if all[first..=last].iter().any(|p| p.raw() || fixed(p)) { return false; }
        // The tables that are among it whole go; of others the words of cells do.
        let cage = |depth: &usize| matches!((all[first].within.get(*depth), all[last].within.get(*depth)), (Some(a @ (Frame::Cell(_) | Frame::Note(_) | Frame::Box(_) | Frame::End(_))), Some(b)) if a.joins(b));
        let base = (0..all[first].within.len()).rev().find(cage).map_or(0, |depth| depth + 1);
        let end = all[last].text().len();
        let inside = |nth: usize| (base..all[nth].within.len()).filter(|&depth| matches!(all[nth].within[depth], Frame::Cell(_))).any(|depth| {
            let table = whole(all, nth, depth);
            (table.start > first || table.start == first && from.at == 0) && (table.end - 1 < last || table.end - 1 == last && to.at == end)
        });
        // An end goes if what comes next can be joined; a line across the page goes between others.
        let (mut ends, mut next) = (alloc::vec![false; last - first + 1], None);
        for nth in (first..=last).rev() {
            let joins = next.is_some_and(|next: usize| together(&all[nth], &all[next]) && (all[nth].kind == Kind::Rule || all[next].kind != Kind::Rule));
            let goes = inside(nth);
            ends[nth - first] = goes || joins;
            if !goes && !(joins && all[nth].kind == Kind::Rule) { next = Some(nth); }
        }
        self.strikes(from, to, &ends, back);
        true
    }
    fn strikes(&mut self, from: Place, to: Place, ends: &[bool], back: bool) {
        let (first, last) = (from.paragraph, to.paragraph);
        let hand = self.hand_at(from, to);
        let (mut by, mut place, mut own) = (Vec::with_capacity(last - first + 1), from, false);
        for nth in first..=last {
            let mut p = self.document.paragraphs[nth].clone();
            let len = p.text().len();
            let range = if nth == first { from.at } else { 0 }..if nth == last { to.at } else { len };
            let mut rich = p.rich.part(0..range.start);
            let (struck, mine) = self.struck(&p.rich.part(range.clone()), &hand);
            own |= mine;
            rich.append(&struck);
            if nth == last && !back { place = Place { paragraph: nth, at: rich.text.len() }; }
            rich.append(&p.rich.part(range.end..len));
            p.rich = rich;
            if ends[nth - first] { let (end, mine) = self.once_taken(p.end, &hand); p.end = end; own |= mine; }
            by.push(p);
        }
        self.lay(first..last + 1, by);
        self.put_cursor(place.paragraph, place.at);
        if own { self.settle_own(&hand.who, Place { paragraph: first, at: 0 }, Place { paragraph: last + 1, at: 0 }, place); }
    }
    /// The end of a paragraph is taken out.
    pub(crate) fn strike_end(&mut self, nth: usize, back: bool) {
        let end = Place { paragraph: nth, at: self.document.paragraphs[nth].text().len() };
        self.strikes(end, end, &[true], true);
        if !back && self.document.gone(self.document.paragraphs[nth].end) && self.selected.cursor == end && nth + 1 < self.document.paragraphs.len() { self.put_cursor(nth + 1, 0); }
    }
    /// What parts a paragraph from the next one is taken out: an end, or a line across the page. False: no change can say it.
    pub(crate) fn strike_between(&mut self, nth: usize, back: bool) -> bool {
        let of = &self.document;
        let (one, next) = (&of.paragraphs[nth], &of.paragraphs[nth + 1]);
        let empty = |p: &Paragraph| p.text().is_empty() && !p.raw() && p.kind != Kind::Rule;
        if !together(one, next) { if empty(one) && caged(one) == 0 && one.within.is_empty() { self.strike_end(nth, back); } return true; }
        if next.kind == Kind::Rule && one.kind != Kind::Rule && !of.gone(next.end) { self.strike_end(nth + 1, back); return true; }
        if one.raw() || fixed(one) || next.raw() || fixed(next) { return false; }
        self.strike_end(nth, back);
        true
    }
    /// Rows of a table are taken out: a step. False: no change can say it.
    pub(crate) fn step_of_rows(&mut self, range: Range<usize>) -> bool {
        let all = &self.document.paragraphs;
        // A cell that goes on below the rows stays, one row less high: that is not said either.
        let tall = |nth: usize| all.get(range.end).is_some_and(|next| all[nth].within.iter().zip(&next.within).any(|(a, b)| matches!((a, b), (Frame::Cell(a), Frame::Cell(b)) if a.table == b.table && a.row + u32::from(a.down) > b.row)));
        if range.clone().any(|nth| all[nth].raw() || fixed(&all[nth]) || tall(nth)) { return false; }
        let (from, to) = (Place { paragraph: range.start, at: 0 }, Place { paragraph: range.end - 1, at: self.document.paragraphs[range.end - 1].text().len() });
        let _ = self.step(|editor| { editor.strikes(from, to, &alloc::vec![true; range.len()], true); Ok(()) });
        true
    }
    /// Words in the place of others in several places, the first one first.
    pub(crate) fn exchanged(&mut self, all: &[(usize, Range<usize>, String)]) {
        let mut left = None;
        for (nth, range, words) in all.iter().rev() {
            let mut p = self.document.paragraphs[*nth].clone();
            let old = p.rich.part(range.clone());
            // What was taken out already is not there to be replaced.
            if !old.text.is_empty() && old.spans().all(|(_, look)| self.document.gone(look.change)) { continue; }
            let hand = self.hand_at(Place { paragraph: *nth, at: range.start }, Place { paragraph: *nth, at: range.end });
            let (mut new, own) = self.struck(&old, &hand);
            self.put_cursor(*nth, range.end);
            let change = self.mine();
            new.push(words, Look { object: 0, change, ..p.rich.look(range.start) });
            let rest = p.text().len() - range.end;
            p.rich.replace(range.clone(), &new);
            left.get_or_insert((*nth, rest));
            self.lay(*nth..*nth + 1, alloc::vec![p]);
            if own { let end = Place { paragraph: *nth, at: self.document.paragraphs[*nth].text().len() }; self.settle_own(&hand.who, Place { paragraph: *nth, at: 0 }, end, end); }
        }
        if let Some((nth, rest)) = left { self.put_cursor(nth, self.document.paragraphs[nth].text().len() - rest); }
    }
}
