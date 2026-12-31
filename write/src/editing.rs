//! What is done to a document (258-APP-0339): the cursor, what is selected, typing, paragraphs parted and joined, looks, and
//! the steps back. Every change is a stretch of paragraphs in another's place. No system calls: tested on the host by
//! tests/write_host.rs.
use crate::changes::plain;
use crate::containers::{adopted, begins, whole, List};
use crate::doc::*;
use crate::ends;
use crate::paper::Paper;
use crate::stops::{self, Stop, Stops};
use crate::walls;
use crate::styles::{allowed, next_size, sort, Says, Styles};
use crate::usual::{self, Stand};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// A place in the text: a paragraph, and the bytes before it there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place { pub paragraph: usize, pub at: usize }

/// The cursor, and where the selection began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selected { pub cursor: Place, pub anchor: Option<Place> }

/// A stretch of paragraphs that was replaced; `step`: what is taken back at once.
struct Change { first: usize, was: Vec<Paragraph>, now: usize, step: u64, before: Selected, after: Selected, /** The document's states before and after it. */ states: (u64, u64), /** What was another one instead of paragraphs. */ other: Option<Other> }
/// A comment, or that there was none; whether changes are recorded; the paper; how the kinds of paragraphs look.
enum Other { Said(Id, Option<Comment>), Recording(bool), Paper(Paper), Styles(Box<Styles>) }

/// What goes on as one step while nothing else comes between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How { Typing, Erasing, Other }

/// Why something was not done.
pub type Done = Result<(), &'static str>;

/// The steps kept.
pub const STEPS: usize = 1000;
/// The changes whose places are remembered for what shows the document.
const CHANGES: usize = 64;
/// How much of the text they may hold.
const WEIGHT: usize = 32 << 20;

pub struct Editor {
    pub document: Document,
    pub selected: Selected,
    /// The look of what is typed next, if it is not that of the text before it.
    typing: Option<Look>,
    done: Vec<Change>,
    undone: Vec<Change>,
    /// It is another one after every change.
    pub version: u64,
    state: u64,
    saved: u64,
    step: u64,
    how: How,
    // Where the last step left the cursor: from elsewhere typing begins another one.
    left: Selected,
    /// Who does what is recorded, and when.
    pub hand: Hand,
    // Something was done that is not recorded, though what is done should be.
    pub(crate) missed: bool,
    // Notes that the step took paragraphs of.
    gone: Vec<Id>,
    // The last changes of the document: its version after each, the first paragraph changed, how many there were and how many there are now.
    changes: VecDeque<(u64, usize, usize, usize)>,
}

/// What paragraphs are to have around them: a line at some of the four sides, a colour or nothing behind them, and room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Around { pub lines: Option<([bool; 4], walls::Stroke)>, pub ground: Option<Option<[u8; 3]>>, pub room: Option<[u16; 4]> }
impl Around {
    pub fn on(&self, own: &mut walls::Walls) {
        if let Some((sides, line)) = self.lines { for (side, own) in own.lines.iter_mut().enumerate() { if sides[side] { *own = line; } } }
        if let Some(ink) = self.ground { own.ground = ink.map_or(walls::Ground::Bare, walls::Ground::Ink); }
        if let Some(room) = self.room { own.room = room; }
    }
}

/// A paragraph's text that nobody types into: it is kept as it is.
pub fn fixed(paragraph: &Paragraph) -> bool { matches!(paragraph.kind, Kind::Html | Kind::Matter | Kind::Kept) }
/// A text as lines of a program's.
pub(crate) fn bare(text: &str) -> String { text.chars().filter(|&c| c != OBJECT).map(|c| if c == HARD { '\n' } else { c }).collect() }
/// Whether two paragraphs differ in nothing but what is said of them.
fn unspoken(a: &Paragraph, b: &Paragraph) -> bool {
    if a == b { return true; }
    let quiet = |p: &Paragraph| { let mut rich = p.rich.clone(); rich.dress(0..p.rich.text.len(), |look| look.said = 0); rich };
    a.rich.text == b.rich.text && quiet(a) == quiet(b) && (a.kind, &a.within, a.align, a.page, a.own, &a.stops, a.walls, &a.info, a.face, a.end, &a.name) == (b.kind, &b.within, b.align, b.page, b.own, &b.stops, b.walls, &b.info, b.face, b.end, &b.name)
}
/// Of the halves of a title of a list of contents one is the list: the one that is it again when the change that parts them is rejected.
pub(crate) fn halved(document: &Document, head: &mut Paragraph, tail: &mut Paragraph) {
    let stays = |look: Look| !crate::changes::unseen(document, look) && !matches!(document.get(look.object), Some(Thing::Spot(_))) && document.change(look.change).is_none_or(|change| change.came.is_none());
    unlisted(if tail.text().is_empty() || head.rich.runs.iter().any(|run| stays(run.look)) { tail } else { head })
}
/// The title of a list of contents as a paragraph.
pub(crate) fn unlisted(tail: &mut Paragraph) { if matches!(tail.kind, Kind::Contents(_)) { (tail.kind, tail.align, tail.face, tail.own, tail.stops, tail.walls) = (Kind::Body, Align::Own, 0, Says::default(), None, 0); } }
/// A paragraph without words has the size of the ones it had.
fn emptied(paragraph: &mut Paragraph, look: Look) { if paragraph.text().is_empty() { if let Some(size) = look.size { paragraph.own.size = Some(size); } } }
/// What more than half of a paragraph's words have of letters, a size and a colour was the look of a paragraph of its kind: one of another kind looks otherwise.
fn unlettered(rich: &Rich) -> Rich {
    let most = |has: fn(&Look) -> bool| rich.spans().filter(|(_, look)| has(look)).map(|(range, _)| range.len()).sum::<usize>() * 2 > rich.text.len();
    let [font, size, colour] = [most(|look| look.font.is_some()), most(|look| look.size.is_some()), most(|look| look.colour.is_some())];
    let mut rich = rich.clone();
    if font || size || colour { rich.dress(0..rich.text.len(), |look| *look = Look { font: look.font.filter(|_| !font), size: look.size.filter(|_| !size), colour: look.colour.filter(|_| !colour), ..*look }); }
    rich
}
/// What the paragraphs of a document may take of the memory: written, it is there three times, and once more in a copy.
pub const ROOM: usize = 32 << 20;
/// About how much memory paragraphs take.
pub fn weight(paragraphs: &[Paragraph]) -> usize { paragraphs.iter().map(|p| p.rich.text.len() + p.rich.runs.len() * size_of::<Run>() + p.within.len() * size_of::<Frame>() + size_of::<Paragraph>() + 64).sum() }

/// The character before a place in a text, with the marks that stand on it.
pub fn before(text: &str, at: usize) -> usize {
    let mut at = at;
    loop {
        let Some((start, c)) = text[..at].char_indices().next_back() else { return 0 };
        at = start;
        if !mind::shape::mark(c) { return at; }
    }
}
/// The end of the character at a place.
pub fn after(text: &str, at: usize) -> usize {
    let mut chars = text[at..].char_indices();
    chars.next();
    chars.find(|(_, c)| !mind::shape::mark(*c)).map_or(text.len(), |(len, _)| at + len)
}
fn wordy(c: char) -> bool { c.is_alphanumeric() || c == '_' || mind::shape::mark(c) }
/// The beginning of the word before a place.
pub fn word_before(text: &str, at: usize) -> usize {
    let head = text[..at].trim_end_matches(|c: char| !wordy(c) && c != OBJECT);
    if head.is_empty() { return 0; }
    if head.ends_with(OBJECT) { return head.len() - OBJECT.len_utf8(); }
    head.trim_end_matches(wordy).len()
}
/// The beginning of the word after a place.
pub fn word_after(text: &str, at: usize) -> usize {
    let tail = &text[at..];
    let rest = if let Some(rest) = tail.strip_prefix(OBJECT) { rest } else { tail.trim_start_matches(wordy) };
    text.len() - rest.trim_start_matches(|c: char| !wordy(c) && c != OBJECT).len()
}

impl Editor {
    pub fn new(mut document: Document) -> Self {
        if document.paragraphs.is_empty() { document.paragraphs.push(Paragraph::default()); }
        // What the file says of itself is not where one begins.
        let first = document.paragraphs.iter().position(|p| !matches!(p.kind, Kind::Matter | Kind::Kept)).unwrap_or(0);
        let selected = Selected { cursor: Place { paragraph: first, at: 0 }, anchor: None };
        Self { document, selected, typing: None, done: Vec::new(), undone: Vec::new(), version: 0, state: 0, saved: 0, step: 0, how: How::Other, left: selected, hand: Hand::default(), missed: false, gone: Vec::new(), changes: VecDeque::new() }
    }

    // --- Where one is ---

    pub fn cursor(&self) -> Place { self.selected.cursor }
    /// Where what is selected begins or would begin.
    pub fn anchor(&self) -> Place { self.selected.anchor.unwrap_or(self.selected.cursor) }
    pub fn here(&self) -> &Paragraph { &self.document.paragraphs[self.selected.cursor.paragraph] }
    /// The ends of what is selected, the first one first.
    pub fn selection(&self) -> Option<(Place, Place)> {
        let (cursor, anchor) = (self.selected.cursor, self.selected.anchor?);
        (cursor != anchor).then(|| (cursor.min(anchor), cursor.max(anchor)))
    }
    /// The paragraphs that a change of paragraphs is made to.
    pub fn lines(&self) -> Range<usize> {
        match self.selection() {
            Some((from, to)) => from.paragraph..to.paragraph + usize::from(to.at > 0 || to.paragraph == from.paragraph || self.document.paragraphs[to.paragraph].text().is_empty()),
            None => self.selected.cursor.paragraph..self.selected.cursor.paragraph + 1,
        }
    }
    pub fn end(&self) -> Place { let last = ends::last(&self.document.paragraphs); Place { paragraph: last, at: self.document.paragraphs[last].text().len() } }

    /// The cursor goes to a place; `select`: what lies between is selected.
    pub fn go(&mut self, to: Place, select: bool) {
        let paragraph = to.paragraph.min(self.document.paragraphs.len() - 1);
        let text = self.document.paragraphs[paragraph].text();
        let mut at = to.at.min(text.len());
        while !text.is_char_boundary(at) { at -= 1; }
        let anchor = if select { Some(self.selected.anchor.unwrap_or(self.selected.cursor)) } else { None };
        self.selected = Selected { cursor: Place { paragraph, at }, anchor };
        self.typing = None;
        self.how = How::Other;
    }
    pub fn select(&mut self, from: Place, to: Place) { self.go(from, false); self.go(to, true); }
    /// The end of the last paragraph, whatever it stands in.
    pub fn outmost(&self) -> Place { let last = self.document.paragraphs.len() - 1; Place { paragraph: last, at: self.document.paragraphs[last].text().len() } }
    /// All but what the file says of itself and its heads and feet; in one of these, all of it.
    pub fn select_all(&mut self) {
        let (mut from, mut end) = (self.start(), self.end());
        if let Some(own) = ends::of(self.here()) {
            let (at, all) = (self.selected.cursor.paragraph, &self.document.paragraphs);
            let same = |p: &&Paragraph| ends::of(p) == Some(own);
            let (first, last) = (at - all[..at].iter().rev().take_while(same).count(), at + all[at..].iter().take_while(same).count() - 1);
            (from, end) = (Place { paragraph: first, at: 0 }, Place { paragraph: last, at: all[last].text().len() });
        }
        self.select(from, end);
    }
    /// The first place of the text: no head and no foot of pages is there.
    pub fn first(&self) -> Place { Place { paragraph: self.document.paragraphs.iter().position(|p| ends::of(p).is_none()).unwrap_or(0), at: 0 } }
    pub fn start(&self) -> Place { let all = &self.document.paragraphs; Place { paragraph: all.iter().position(|p| p.kind != Kind::Matter && ends::of(p).is_none()).unwrap_or(0), at: 0 } }

    /// The place a character or a word away; it is in the text, or in the same head or foot of pages.
    pub fn beside(&self, from: Place, back: bool, word: bool) -> Place {
        let all = &self.document.paragraphs;
        let (text, own) = (all[from.paragraph].text(), ends::of(&all[from.paragraph]));
        let same = |p: &Paragraph| ends::of(p) == own;
        if back {
            if from.at > 0 { return Place { at: if word { word_before(text, from.at) } else { before(text, from.at) }, ..from }; }
            return all[..from.paragraph].iter().rposition(same).map_or(from, |paragraph| Place { paragraph, at: all[paragraph].text().len() });
        }
        if from.at < text.len() { return Place { at: if word { word_after(text, from.at) } else { after(text, from.at) }, ..from }; }
        all[from.paragraph + 1..].iter().position(same).map_or(from, |away| Place { paragraph: from.paragraph + 1 + away, at: 0 })
    }
    /// The word at a place, or what stands there.
    pub fn word_at(&self, place: Place) -> (Place, Place) {
        let text = self.document.paragraphs[place.paragraph].text();
        let from = text[..place.at].trim_end_matches(wordy).len();
        let to = text.len() - text[place.at..].trim_start_matches(wordy).len();
        let to = if from == to { after(text, place.at) } else { to };
        (Place { at: from, ..place }, Place { at: to, ..place })
    }

    /// Where the word that is typed goes on, while nothing else was done since its last letter.
    pub fn typing_at(&self) -> Option<Place> { (self.how != How::Other && self.left == self.selected && self.selected.anchor.is_none()).then_some(self.selected.cursor) }
    /// The look of what would be typed here.
    pub fn look(&self) -> Look {
        let (paragraph, at) = (self.here(), self.selected.cursor.at);
        if paragraph.raw() { return Look::default(); }
        if let Some(look) = self.typing { return look; }
        if paragraph.text().is_empty() { return Look { size: paragraph.own.size, ..Look::default() }; }
        let next = paragraph.rich.look(at);
        let look = if at > 0 { paragraph.rich.look(before(paragraph.text(), at)) } else { next };
        // A link goes on only inside of itself, and so do comments.
        let link = if at > 0 && at < paragraph.text().len() && look.link == next.link { look.link } else { 0 };
        let look = if look.object != 0 { Look { marks: look.marks, font: look.font, size: look.size, face: look.face, ..Look::default() } } else { look };
        let around = self.document.around(self.selected.cursor);
        let said = if around.is_empty() { 0 } else { self.document.things.iter().position(|thing| matches!(thing, Thing::Said(said) if *said == around)).map_or(0, |at| at as Id + 1) };
        // What is typed is nobody's change, whatever was done to the words beside it.
        Look { link, object: 0, said, change: 0, ..look }
    }

    // --- Steps ---

    fn begin(&mut self, how: How) {
        if how == How::Other || self.how != how || self.left != self.selected || !self.undone.is_empty() { self.step += 1; }
        self.how = how;
    }
    // The cursor is where the step leaves it.
    fn finish(&mut self) {
        // A note that is gone takes its marks along, and the sign of a box its words.
        for id in core::mem::take(&mut self.gone) {
            if matches!(self.document.get(id), Some(Thing::Box(_))) && !self.document.paragraphs.iter().any(|p| p.rich.runs.iter().any(|run| run.look.object == id)) { self.unboxed(id); continue; }
            if self.document.paragraphs.iter().any(|p| p.within.first().and_then(Frame::called) == Some(id)) { continue; }
            for nth in 0..self.document.paragraphs.len() {
                if !self.document.paragraphs[nth].rich.runs.iter().any(|run| run.look.object == id) { continue; }
                let (mut other, mut rich, mut selected) = (self.document.paragraphs[nth].clone(), Rich::default(), self.selected);
                for (range, look) in other.rich.spans() {
                    if look.object != id { rich.push(&other.rich.text[range], look); continue; }
                    for place in core::iter::once(&mut selected.cursor).chain(selected.anchor.as_mut()) { if place.paragraph == nth && place.at > rich.text.len() { place.at -= (place.at - rich.text.len()).min(range.len()); } }
                }
                other.rich = rich;
                self.lay(nth..nth + 1, alloc::vec![other]);
                self.selected = selected;
            }
        }
        // Heads and feet alone are no document, and neither is nothing, as a box leaves it whose sign went with all the text.
        if self.document.paragraphs.is_empty() || ends::alone(&self.document.paragraphs) {
            let (at, mut selected) = (usize::from(self.document.paragraphs.first().is_some_and(|p| p.kind == Kind::Matter)), self.selected);
            self.lay(at..at, alloc::vec![Paragraph::default()]);
            for place in core::iter::once(&mut selected.cursor).chain(selected.anchor.as_mut()) { place.paragraph += usize::from(place.paragraph >= at); }
            self.selected = if self.document.paragraphs.len() == 1 { Selected::default() } else { selected };
        }
        self.renumber();
        self.left = self.selected;
        if let Some(change) = self.done.last_mut().filter(|change| change.step == self.step) { change.after = self.selected; }
    }
    // The numbers of captions and the references follow what was done; that is no change of its own, as they are what they are by their places.
    fn renumber(&mut self) { if let Some(range) = crate::refers::followed(&mut self.document) { self.version += 1; self.notes_change(self.version, range.start, range.len(), range.len()); } }
    pub(crate) fn put_cursor(&mut self, paragraph: usize, at: usize) { self.selected = Selected { cursor: Place { paragraph, at }, anchor: None }; }

    /// One step of its own: `make` changes the document, and the cursor goes along.
    pub(crate) fn step(&mut self, make: impl FnOnce(&mut Self) -> Done) -> Done {
        self.begin(How::Other);
        let done = make(self);
        self.finish();
        done
    }

    /// A stretch of paragraphs replaced, in a way that no change says.
    pub(crate) fn put(&mut self, range: Range<usize>, by: Vec<Paragraph>) { let version = self.version; self.lay(range, by); self.missed |= self.document.recording && self.version != version; }
    /// A stretch of paragraphs replaced; what is to be recorded of it is said in them. Those that come out other than they were
    /// are no longer the file's.
    pub(crate) fn lay(&mut self, range: Range<usize>, mut by: Vec<Paragraph>) {
        for paragraph in &mut by { paragraph.own = allowed(paragraph, paragraph.own); if !stops::takes(paragraph) { paragraph.stops = None; } if !walls::takes(paragraph) { paragraph.walls = 0; } }
        let old = &self.document.paragraphs[range.clone()];
        let was: BTreeMap<(usize, usize), &Paragraph> = old.iter().filter_map(|p| p.origin.map(|origin| ((origin.block(), origin.nth()), p))).collect();
        for paragraph in &mut by { if let Some(origin) = paragraph.origin { if was.get(&(origin.block(), origin.nth())).is_none_or(|was| !unspoken(was, paragraph)) { paragraph.origin = None; } } }
        let head = old.iter().zip(&by).take_while(|(a, b)| a == b).count();
        let tail = old[head..].iter().rev().zip(by[head..].iter().rev()).take_while(|(a, b)| a == b).count();
        let range = range.start + head..range.end - tail;
        by.truncate(by.len() - tail);
        by.drain(..head);
        if range.is_empty() && by.is_empty() { return; }
        let (now, first) = (by.len(), range.start);
        let state = self.version + 1;
        let was: Vec<Paragraph> = self.document.paragraphs.splice(range.clone(), by).collect();
        for paragraph in &was { if let Some(id) = paragraph.within.first().and_then(Frame::called) { if self.gone.last() != Some(&id) { self.gone.push(id); } } }
        let now_called = crate::boxes::called(&self.document, &self.document.paragraphs[range.start..range.start + now]);
        for id in crate::boxes::called(&self.document, &was) { if !now_called.contains(&id) { self.gone.push(id); } }
        (self.version, self.undone) = (state, Vec::new());
        self.notes_change(state, first, range.len(), now);
        let states = (self.state, state);
        self.state = state;
        // Within what the step has changed already, only its size is another one.
        if let Some(change) = self.done.last_mut().filter(|change| change.step == self.step && change.other.is_none() && change.first <= first && range.end <= change.first + change.now) {
            change.now = change.now - range.len() + now;
            change.states.1 = state;
            return;
        }
        self.kept_back(Change { first, was, now, step: self.step, before: self.selected, after: self.selected, states, other: None });
    }
    // A change remembered; the oldest ones go when they are too many.
    fn kept_back(&mut self, change: Change) {
        self.done.push(change);
        let mut all: usize = self.done.iter().map(|change| weight(&change.was)).sum();
        let mut steps = self.steps().0;
        while (all > WEIGHT || steps > STEPS) && self.done[0].step != self.step {
            let step = self.done[0].step;
            while self.done[0].step == step { all -= weight(&self.done.remove(0).was); }
            steps -= 1;
        }
    }

    /// A comment becomes another one.
    pub(crate) fn tell(&mut self, id: Id, comment: Option<Comment>) {
        if self.document.comments.get(&id) == comment.as_ref() { return; }
        let was = match comment { Some(comment) => self.document.comments.insert(id, comment), None => self.document.comments.remove(&id) };
        let states = (self.state, self.version + 1);
        (self.version, self.undone, self.state) = (states.1, Vec::new(), states.1);
        self.notes_change(states.1, 0, 0, 0);
        self.kept_back(Change { first: 0, was: Vec::new(), now: 0, step: self.step, before: self.selected, after: self.selected, states, other: Some(Other::Said(id, was)) });
    }
    /// Whether changes are recorded from now on becomes another thing.
    pub(crate) fn told_to_record(&mut self, on: bool) {
        if self.document.recording == on { return; }
        self.document.recording = on;
        self.other(Other::Recording(!on));
    }
    /// The document is for another paper.
    pub(crate) fn told_paper(&mut self, paper: Paper) {
        let was = core::mem::replace(&mut self.document.paper, paper);
        if was != paper { self.other(Other::Paper(was)); }
    }
    /// Another paper for the document; `section`: what a section kept from its file says then, if it is one that had the old one.
    pub fn turned(&mut self, paper: Paper, section: &dyn Fn(&Kept) -> Option<String>) -> Done {
        self.step(|editor| {
            let document = &editor.document;
            let kept = |p: &Paragraph| match document.get(p.rich.runs.last()?.look.object) { Some(Thing::Kept(kept)) => section(kept).map(|file| Thing::Kept(Kept { file, ..kept.clone() })), _ => None };
            let sections: Vec<(usize, Thing)> = document.paragraphs.iter().enumerate().filter_map(|(nth, p)| Some((nth, kept(p)?))).collect();
            for (nth, thing) in sections {
                let object = editor.document.thing(thing);
                let mut paragraph = editor.document.paragraphs[nth].clone();
                if let Some(run) = paragraph.rich.runs.last_mut() { run.look.object = object; }
                editor.lay(nth..nth + 1, alloc::vec![paragraph]);
            }
            editor.missed |= editor.document.recording && editor.document.paper != paper;
            editor.told_paper(paper);
            Ok(())
        })
    }
    pub(crate) fn told_styles(&mut self, styles: Styles) {
        let was = core::mem::replace(&mut self.document.styles, styles);
        if was != styles { self.other(Other::Styles(Box::new(was))); }
    }
    /// The kinds of paragraphs look so from now on, all over the document.
    pub fn restyled(&mut self, styles: Styles) -> Done {
        self.step(|editor| {
            editor.missed |= editor.document.recording && editor.document.styles != styles;
            editor.told_styles(styles);
            Ok(())
        })
    }
    fn other(&mut self, was: Other) {
        let states = (self.state, self.version + 1);
        (self.version, self.undone, self.state) = (states.1, Vec::new(), states.1);
        self.notes_change(states.1, 0, 0, 0);
        self.kept_back(Change { first: 0, was: Vec::new(), now: 0, step: self.step, before: self.selected, after: self.selected, states, other: Some(was) });
    }

    /// The same document as it was when it was left, not saved, in the place of what the file has: one step. A paragraph that
    /// is as the file has it stays the file's.
    pub fn restore(&mut self, other: Document, cursor: Place) {
        let _ = self.step(|editor| {
            let document = &mut editor.document;
            // From another state of the file its styles may be others.
            let same = other.things.starts_with(&document.things) && other.last >= document.last;
            let Document { mut paragraphs, mut things, last, own, recording, paper, styles, mut containers, mut originals, mut comments, .. } = if same { other } else { other.loosened(true) };
            if same { (document.things, document.last) = (things, last); document.containers.append(&mut containers); document.originals.append(&mut originals); } else {
                // The numbers are given anew.
                let (more, from) = (document.last, document.things.len() as Id);
                let ids: Vec<Id> = things.iter().enumerate().map(|(nth, thing)| match thing {
                    // A note is known by its name.
                    Thing::Note(_) => document.things.iter().position(|one| one == thing).map_or(from + nth as Id + 1, |at| at as Id + 1),
                    _ => from + nth as Id + 1,
                }).collect();
                for thing in &mut things { match thing { Thing::Said(said) => for id in said { *id += more; }, Thing::Spot(id) => *id += more, _ => {} } }
                document.things.append(&mut things);
                document.last += last;
                // How another state of the file has a comment says nothing of this one.
                comments = comments.into_iter().map(|(id, mut comment)| { for remark in &mut comment.said { (remark.name, remark.file) = (String::new(), String::new()); } (id + more, comment) }).collect();
                let thing = |id: &mut Id| if *id != 0 { *id = ids[*id as usize - 1]; };
                for paragraph in &mut paragraphs {
                    paragraph.origin = None;
                    for run in &mut paragraph.rich.runs { thing(&mut run.look.link); thing(&mut run.look.object); thing(&mut run.look.said); thing(&mut run.look.change); }
                    thing(&mut paragraph.end);
                    thing(&mut paragraph.walls);
                    for frame in &mut paragraph.within { match frame { Frame::Quote(id) => *id += more, Frame::Item(item) => { item.list += more; item.item += more; } Frame::Cell(cell) => { cell.table += more; thing(&mut cell.spread); thing(&mut cell.walls); } Frame::Note(id) | Frame::Box(id) => thing(id), Frame::End(_) => {} } }
                }
            }
            document.own |= own;
            let all = 0..document.paragraphs.len();
            editor.lay(all, paragraphs);
            for (id, comment) in comments { editor.tell(id, Some(comment)); }
            editor.told_to_record(recording);
            editor.told_paper(paper);
            editor.told_styles(styles);
            editor.gone.clear();
            (editor.selected, editor.typing) = (Selected { cursor, anchor: None }, None);
            Ok(())
        });
    }

    /// How many steps can be taken back, and made again.
    pub fn steps(&self) -> (usize, usize) {
        let count = |changes: &[Change]| changes.windows(2).filter(|pair| pair[0].step != pair[1].step).count() + usize::from(!changes.is_empty());
        (count(&self.done), count(&self.undone))
    }
    fn notes_change(&mut self, version: u64, first: usize, was: usize, now: usize) { if self.changes.len() == CHANGES { self.changes.pop_front(); } self.changes.push_back((version, first, was, now)); }
    /// The paragraphs among which all is that was changed since a version; none: it is not known.
    pub fn changed_since(&self, version: u64) -> Option<Range<usize>> {
        if self.changes.len() == CHANGES && self.changes[0].0 > version { return None; }
        self.changes.iter().filter(|change| change.0 > version).fold(None, |all: Option<Range<usize>>, &(_, first, was, now)| Some(match all {
            None => first..first + now,
            Some(all) => all.start.min(first)..(first + now).max(if all.end >= first + was { all.end - was + now } else { 0 }),
        }))
    }
    pub fn modified(&self) -> bool { self.state != self.saved }
    pub fn is_saved(&mut self) { self.saved = self.state; }

    /// A step taken back, or made again; false: there is none.
    pub fn undo(&mut self, again: bool) -> bool {
        let Some(step) = (if again { &self.undone } else { &self.done }).last().map(|change| change.step) else { return false };
        while let Some(change) = (if again { &mut self.undone } else { &mut self.done }).pop_if(|change| change.step == step) {
            let now = change.was.len();
            let other = change.other.map(|other| match other {
                Other::Said(id, comment) => Other::Said(id, match comment { Some(comment) => self.document.comments.insert(id, comment), None => self.document.comments.remove(&id) }),
                Other::Recording(on) => Other::Recording(core::mem::replace(&mut self.document.recording, on)),
                Other::Paper(paper) => Other::Paper(core::mem::replace(&mut self.document.paper, paper)),
                Other::Styles(styles) => Other::Styles(Box::new(core::mem::replace(&mut self.document.styles, *styles))),
            });
            let was: Vec<Paragraph> = self.document.paragraphs.splice(change.first..change.first + change.now, change.was).collect();
            self.notes_change(self.version + 1, change.first, change.now, now);
            self.selected = if again { change.after } else { change.before };
            self.state = if again { change.states.1 } else { change.states.0 };
            (if again { &mut self.done } else { &mut self.undone }).push(Change { first: change.first, was, now, other, step: change.step, before: change.before, after: change.after, states: change.states });
        }
        self.version += 1;
        self.renumber();
        (self.typing, self.how) = (None, How::Other);
        true
    }

    // --- Typing ---

    /// A character typed; signs at a paragraph's beginning become looks once a space follows them.
    pub fn typed(&mut self, c: char) -> Done {
        // A word is a step.
        if !c.is_whitespace() && self.selection().is_none() && self.here().text()[..self.selected.cursor.at].ends_with(char::is_whitespace) { self.how = How::Other; }
        self.begin(How::Typing);
        let mut bytes = [0; 4];
        let done = self.erase_selected().and_then(|_| self.text(c.encode_utf8(&mut bytes)));
        self.finish();
        done?;
        if c == ' ' { self.signs() } else { Ok(()) }
    }

    /// Text put in at the cursor as it is typed: `\n` only in a program's text.
    fn text(&mut self, text: &str) -> Done {
        let Place { paragraph: at, .. } = self.selected.cursor;
        if fixed(self.here()) { return Err("This is kept as the file has it"); }
        if self.here().kind == Kind::Rule {
            let other = Paragraph { within: self.here().within.clone(), end: self.mine(), ..Paragraph::default() };
            self.lay(at + 1..at + 1, alloc::vec![other]);
            self.put_cursor(at + 1, 0);
        }
        let Place { paragraph, at } = self.selected.cursor;
        let look = self.look();
        let around = if self.here().raw() { Vec::new() } else { self.document.around(self.selected.cursor) };
        let raw = self.here().raw();
        let look = Look { said: self.document.say(around), change: if raw { 0 } else { self.mine() }, ..look };
        let mut other = self.here().clone();
        let mut words = Rich::default();
        words.push(text, look);
        other.rich.replace(at..at, &words);
        if raw { self.put(paragraph..paragraph + 1, alloc::vec![other]); } else { self.lay(paragraph..paragraph + 1, alloc::vec![other]); }
        self.put_cursor(paragraph, at + text.len());
        self.typing = None;
        Ok(())
    }

    // `# `, `- `, `1. `, `> ` and `[ ] ` at a paragraph's beginning, as Markdown has them; a step of its own.
    fn signs(&mut self) -> Done {
        let Place { paragraph, at } = self.selected.cursor;
        let here = self.here();
        if here.kind != Kind::Body || !here.rich.look(0).plain() { return Ok(()); }
        let sign = here.text()[..at].trim_end();
        let number = sign.strip_suffix(['.', ')']).and_then(|digits| digits.parse::<u32>().ok()).filter(|_| sign.len() < 11);
        let item = matches!(here.within.last(), Some(Frame::Item(_)));
        let ticked = match sign { "[]" | "[ ]" => Some(false), "[x]" | "[X]" => Some(true), _ => None };
        let level = (1..=6).contains(&sign.len()) && sign.bytes().all(|byte| byte == b'#');
        let new = !item && (matches!(sign, "-" | "*" | "+") || number.is_some());
        if sign.len() + 1 != at || !(level || new || ticked.is_some() || sign == ">") { return Ok(()); }
        let level = sign.len() as u8 * u8::from(level);
        let quote = sign == ">";
        self.step(|editor| {
            let mut other = editor.here().clone();
            other.rich = other.rich.part(at..other.rich.text.len());
            if level > 0 { (other.kind, other.face) = (Kind::Heading(level), 0); }
            editor.put(paragraph..paragraph + 1, alloc::vec![other]);
            editor.put_cursor(paragraph, 0);
            if quote { return editor.quoted(); }
            if ticked.is_some() { editor.listed(List::Boxes, 1)?; if ticked == Some(true) { editor.tick_at(paragraph); } }
            else if new { editor.listed(if number.is_some() { List::Numbers } else { List::Bullets }, number.unwrap_or(1))?; }
            Ok(())
        })
    }

    /// A line ended within a paragraph.
    pub fn line_end(&mut self) -> Done {
        let code = self.here().kind == Kind::Code;
        self.step(|editor| { editor.erase_selected()?; let mut bytes = [0; 4]; editor.text(if code { "\n" } else { HARD.encode_utf8(&mut bytes) }) })
    }

    // --- Paragraphs ---

    /// Enter: another paragraph, or item, or line of a program's text.
    pub fn enter(&mut self) -> Done { self.step(|editor| { editor.erase_selected()?; editor.parted(true) }) }
    /// Another paragraph in the same item or cell.
    pub fn another(&mut self) -> Done { self.step(|editor| { editor.erase_selected()?; editor.parted(false) }) }

    fn parted(&mut self, items: bool) -> Done {
        let Place { paragraph: nth, at } = self.selected.cursor;
        let here = self.here().clone();
        let (text, depth) = (here.text(), here.within.len());
        match here.kind {
            Kind::Html | Kind::Matter | Kind::Kept | Kind::Rule => { let end = self.mine(); self.lay(nth + 1..nth + 1, alloc::vec![Paragraph { within: here.within.clone(), end, ..Paragraph::default() }]); self.put_cursor(nth + 1, 0); return Ok(()); }
            Kind::Code if items => {
                // An empty line at its end, and one more: it is left.
                if at == text.len() && (text.ends_with('\n') || text.is_empty()) {
                    let mut other = here.clone();
                    (other.rich, other.end) = (other.rich.part(0..at.saturating_sub(1)), 0);
                    let next = Paragraph { within: here.within.clone(), ..Paragraph::default() };
                    let (by, to) = if text.is_empty() { (alloc::vec![next], nth) } else { (alloc::vec![other, next], nth + 1) };
                    self.put(nth..nth + 1, by);
                    self.put_cursor(to, 0);
                    return Ok(());
                }
                return self.text("\n");
            }
            _ => {}
        }
        // Signs of a line or of a program's text alone in their paragraph.
        if items && here.kind == Kind::Body && at == text.len() && here.rich.look(0).plain() {
            if matches!(text, "---" | "***" | "___") { self.put(nth..nth + 1, alloc::vec![Paragraph { kind: Kind::Rule, within: here.within.clone(), ..Paragraph::default() }, Paragraph { within: here.within.clone(), ..Paragraph::default() }]); self.put_cursor(nth + 1, 0); return Ok(()); }
            if let Some(info) = text.strip_prefix("```").filter(|info| !info.contains('`')) { self.put(nth..nth + 1, alloc::vec![Paragraph { kind: Kind::Code, info: String::from(info.trim()).into(), within: here.within.clone(), ..Paragraph::default() }]); self.put_cursor(nth, 0); return Ok(()); }
        }
        let item = match here.within.last() { Some(Frame::Item(item)) if items && begins(&self.document.paragraphs, nth, depth - 1) => Some(*item), _ => None };
        if text.is_empty() && items && here.kind == Kind::Body {
            // An empty item leaves its list, an empty last paragraph of a quote the quote.
            if item.is_some() { return self.out(); }
            let last = |frame: &Frame| self.document.paragraphs.get(nth + 1).and_then(|next| next.within.get(depth - 1)).is_none_or(|other| !other.joins(frame));
            if let Some(frame @ Frame::Quote(_)) = here.within.last() { if last(frame) && nth > 0 && !begins(&self.document.paragraphs, nth, depth - 1) { let mut other = here.clone(); other.within.pop(); self.put(nth..nth + 1, alloc::vec![other]); return Ok(()); } }
        }
        let look = self.look();
        // Before a text an empty paragraph comes; the text stays what it was, with what stands under it.
        let first = at == 0 && !text.is_empty();
        let (mut head, mut tail) = (here.clone(), here.clone());
        (head.rich, head.end) = (here.rich.part(0..at), if here.raw() { 0 } else { self.mine() });
        tail.rich = here.rich.part(at..text.len());
        tail.page = false;
        for half in [&mut head, &mut tail] { emptied(half, look); }
        if first { head.name.clear(); } else { tail.name.clear(); }
        if first { if head.kind != Kind::Body { (head.kind, head.face, head.own, head.stops, head.walls) = (Kind::Body, 0, Says::default(), None, 0); } }
        else if at == text.len() && matches!(here.kind, Kind::Title | Kind::Caption | Kind::Heading(_)) { (tail.kind, tail.align, tail.face, tail.own, tail.stops, tail.walls) = (Kind::Body, Align::Own, 0, Says::default(), None, 0); }
        else { halved(&self.document, &mut head, &mut tail); }
        // The letters of a heading are not those of the text after it.
        let look = if tail.kind == here.kind { look } else { Look { font: None, size: None, colour: None, ..look } };
        let mut by = alloc::vec![head, tail];
        let mut to = nth + 1;
        if let Some(item) = item {
            let new = Item { item: self.document.number(), ticked: item.ticked.map(|_| false), ..item };
            // So does an item before whose words the user put others in, where that is recorded.
            let more = at < text.len() || self.document.paragraphs.get(to).is_some_and(|next| shared(&next.within, &here.within) == depth);
            let before = self.document.recording && more && self.all_mine(Place { paragraph: nth, at: 0 }, self.selected.cursor);
            if first || before { by[0].within[depth - 1] = Frame::Item(new); } else {
                // What stands under it in its item goes with its second half.
                while let Some(next) = self.document.paragraphs.get(to).filter(|next| shared(&next.within, &here.within) == depth) { by.push(next.clone()); to += 1; }
                for paragraph in &mut by[1..] { paragraph.within[depth - 1] = Frame::Item(new); }
            }
        }
        if here.raw() { self.put(nth..to, by); } else { self.lay(nth..to, by); }
        self.put_cursor(nth + 1, 0);
        if at == text.len() && !text.is_empty() && look != Look::default() { self.typing = Some(Look { link: 0, ..look }); }
        Ok(())
    }

    // --- Taking away ---

    /// What is selected goes; whether there was something.
    pub fn erase_selected(&mut self) -> Result<bool, &'static str> {
        let Some((from, to)) = self.selection() else { return Ok(false) };
        self.erase_between(from, to);
        Ok(true)
    }

    fn erase_between(&mut self, mut from: Place, mut to: Place) {
        if self.document.recording && self.strike(from, to, false) { return; }
        let (first, last) = (from.paragraph, to.paragraph);
        let paragraphs = &self.document.paragraphs;
        // What is kept as the file has it goes whole or stays.
        if fixed(&paragraphs[first]) && (first != last || (from.at, to.at) != (0, paragraphs[first].text().len())) && first == last { return; }
        if fixed(&paragraphs[first]) { from.at = 0; }
        if fixed(&paragraphs[last]) { to.at = paragraphs[last].text().len(); }
        let mut head = paragraphs[first].clone();
        if first == last {
            head.rich.replace(from.at..to.at, &Rich::default());
            emptied(&mut head, paragraphs[first].rich.look(from.at));
            if fixed(&head) { head = Paragraph { within: head.within, ..Paragraph::default() }; }
            self.put(first..first + 1, alloc::vec![head]);
            self.put_cursor(first, from.at);
            return;
        }
        let cages = |p: &Paragraph| p.within.iter().copied().enumerate().filter(|(_, frame)| frame.cages()).collect::<Vec<_>>();
        let (a, b) = (cages(&paragraphs[first]), cages(&paragraphs[last]));
        let tail = paragraphs[last].rich.part(to.at..paragraphs[last].text().len());
        if a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.1.joins(&b.1)) {
            // The rest of the last one goes to the end of the first; a first one that is gone whole gives its place to it.
            let mut one = head.clone();
            if from.at == 0 && !(tail.text.is_empty() && !paragraphs[last].raw()) { one = paragraphs[last].clone(); one.within = head.within.clone(); one.page = head.page; }
            if one.kind == Kind::Rule || fixed(&one) { one = Paragraph { within: head.within.clone(), page: head.page, ..Paragraph::default() }; }
            (one.rich, one.end) = (head.rich.part(0..from.at), paragraphs[last].end);
            if one.name.is_empty() && from.at > 0 { one.name = paragraphs[last].name.clone(); }
            if one.kind == Kind::Code { one.rich.push(&plain(&self.document, &tail), Look::default()); } else { one.rich.append(&tail); }
            emptied(&mut one, paragraphs[first].rich.look(from.at));
            let mut by = alloc::vec![one];
            let end = adopted(paragraphs, last, &head.within, &mut by);
            let count = by.len();
            self.put(first..end, by);
            self.put_cursor(first, from.at);
            self.lists_joined(first + count - 1);
            return;
        }
        // From one cell or note into another: tables and notes that are not gone whole keep their cells, empty.
        let parting = a.iter().zip(&b).take_while(|(a, b)| a.1.joins(&b.1)).count();
        // One that the selection has whole goes with it.
        let (start, stop) = (a.get(parting).filter(|(depth, _)| from.at == 0 && (first..last + 1).contains(&whole(paragraphs, first, *depth).end) && whole(paragraphs, first, *depth).start == first), b.get(parting).filter(|(depth, _)| to.at == paragraphs[last].text().len() && whole(paragraphs, last, *depth).end == last + 1 && whole(paragraphs, last, *depth).start > first));
        let around: Vec<Frame> = start.or(stop).map_or(Vec::new(), |(depth, _)| paragraphs[first].within[..(*depth).min(paragraphs[first].within.len())].to_vec());
        let (start, stop) = (start.is_some(), stop.is_some());
        let (a, b) = (if start { &a[..parting] } else { &a[..] }, if stop { &b[..parting] } else { &b[..] });
        // Each of them, with the containers it stands in; the innermost ones first.
        let mut kept: Vec<(usize, Frame, &Paragraph)> = a[parting..].iter().map(|&(depth, frame)| (depth, frame, &paragraphs[first])).chain(b[parting..].iter().map(|&(depth, frame)| (depth, frame, &paragraphs[last]))).collect();
        kept.sort_by_key(|one| core::cmp::Reverse(one.0));
        let mut by: Vec<Paragraph> = Vec::new();
        for (nth, paragraph) in paragraphs[first..=last].iter().enumerate() {
            if (start && nth == 0) || (stop && first + nth == last) { continue; }
            let mut other = paragraph.clone();
            if first + nth == first { other.rich = other.rich.part(0..from.at); if fixed(&other) || other.kind == Kind::Rule { other = Paragraph { within: other.within, ..Paragraph::default() }; } by.push(other); continue; }
            if first + nth == last { other.rich = other.rich.part(to.at..other.rich.text.len()); if fixed(&other) || other.kind == Kind::Rule { other = Paragraph { within: other.within, ..Paragraph::default() }; } by.push(other); continue; }
            let Some(&(depth, ..)) = kept.iter().find(|(depth, frame, of)| paragraph.within.get(*depth).is_some_and(|other| other.akin(frame)) && shared(&paragraph.within, &of.within) >= *depth) else { continue };
            // A cell has one empty paragraph; that of the first or the last one has its own.
            let own = |other: &Paragraph| other.within.get(depth).is_some_and(|frame| frame.joins(&paragraph.within[depth])) && shared(&other.within, &paragraph.within) > depth;
            if by.last().is_some_and(own) || (!stop && own(&paragraphs[last])) || (!start && own(&paragraphs[first])) { continue; }
            by.push(Paragraph { within: paragraph.within[..=depth].to_vec(), ..Paragraph::default() });
        }
        if by.is_empty() { by.push(Paragraph { within: around, ..Paragraph::default() }); }
        self.put(first..last + 1, by);
        self.put_cursor(first, from.at);
    }

    /// Backspace (`back`) and Del, by a word with `word`.
    pub fn erase(&mut self, back: bool, word: bool) -> Done {
        self.begin(if word || self.selection().is_some() { How::Other } else { How::Erasing });
        let done = self.erased(back, word);
        self.finish();
        done
    }

    fn erased(&mut self, back: bool, word: bool) -> Done {
        if let Some((from, to)) = self.selection().filter(|_| back && self.document.recording) { if self.strike(from, to, true) { return Ok(()); } }
        if self.erase_selected()? { return Ok(()); }
        // What was taken out already is passed by.
        if self.document.recording { let Place { paragraph, at } = self.past_gone(self.selected.cursor, back); self.put_cursor(paragraph, at); }
        let from = self.selected.cursor;
        let to = self.beside(from, back, word);
        if to.paragraph == from.paragraph {
            if to != from && fixed(self.here()) { return Err("This is kept as the file has it: select it whole to take it out"); }
            if to != from { if !(back && self.document.recording && self.strike(to, from, true)) { self.erase_between(from.min(to), from.max(to)); } }
            else if back && self.here().page { let mut other = self.here().clone(); other.page = false; self.put(from.paragraph..from.paragraph + 1, alloc::vec![other]); }
            else if back { return self.unmade(); }
            return Ok(());
        }
        if back { self.unmade() } else { self.next_joined(from.paragraph, false) }
    }

    // Backspace at a paragraph's beginning: what sets it apart goes first, then its end of the one before.
    fn unmade(&mut self) -> Done {
        let nth = self.selected.cursor.paragraph;
        let here = self.here().clone();
        if here.page { self.put(nth..nth + 1, alloc::vec![Paragraph { page: false, ..here }]); return Ok(()); }
        if let Some(depth) = here.within.len().checked_sub(1) {
            if begins(&self.document.paragraphs, nth, depth) {
                match here.within[depth] {
                    Frame::Item(_) => return self.out(),
                    Frame::Quote(_) => { let mut other = here; other.within.pop(); self.put(nth..nth + 1, alloc::vec![other]); return Ok(()); }
                    _ => return if here.kind == Kind::Body { Ok(()) } else { self.kind(Kind::Body) },
                }
            }
        }
        if here.text().is_empty() && !matches!(here.kind, Kind::Body | Kind::Rule) { self.put(nth..nth + 1, alloc::vec![Paragraph { within: here.within, ..Paragraph::default() }]); return Ok(()); }
        let Some(before) = nth.checked_sub(1) else { return Ok(()) };
        let end = self.document.paragraphs[before].text().len();
        if !self.together(before, nth) {
            // After a table: an empty paragraph goes, others stay.
            if here.text().is_empty() && self.alone(nth) { if self.document.recording { self.strike_end(nth, true); } else { self.put(nth..nth + 1, Vec::new()); } }
            self.put_cursor(before, end);
            return Ok(());
        }
        self.next_joined(before, true)
    }

    // Whether two paragraphs stand in the same cell or note, or both in none.
    fn together(&self, a: usize, b: usize) -> bool {
        let cage = |at: usize| self.document.paragraphs[at].within.iter().rposition(|frame| frame.cages()).map_or(0, |depth| depth + 1);
        let (one, other) = (cage(a), cage(b));
        one == other && shared(&self.document.paragraphs[a].within, &self.document.paragraphs[b].within) >= one
    }
    // Whether a paragraph can go without a cell or a note being left with none.
    fn alone(&self, nth: usize) -> bool { !self.here().within.iter().any(|frame| frame.cages()) && self.document.paragraphs.iter().filter(|p| ends::of(p).is_none()).nth(1).is_some() && nth < self.document.paragraphs.len() }

    // The paragraph after this one is joined to it; `back`: from there.
    fn next_joined(&mut self, nth: usize, back: bool) -> Done {
        if nth + 1 >= self.document.paragraphs.len() { return Ok(()); }
        if self.document.recording && self.strike_between(nth, back) { return Ok(()); }
        let (one, next) = (self.document.paragraphs[nth].clone(), self.document.paragraphs[nth + 1].clone());
        let empty = |p: &Paragraph| p.text().is_empty() && !p.raw() && p.kind != Kind::Rule;
        if !self.together(nth, nth + 1) {
            if empty(&one) && one.within.is_empty() { self.put(nth..nth + 1, Vec::new()); self.put_cursor(nth, 0); }
            return Ok(());
        }
        if next.kind == Kind::Rule { self.put(nth + 1..nth + 2, Vec::new()); self.put_cursor(nth, one.text().len()); return Ok(()); }
        if one.kind == Kind::Rule || (empty(&one) && one.within.len() <= next.within.len() && shared(&one.within, &next.within) == one.within.len() && !matches!(one.within.last(), Some(Frame::Item(_)))) {
            let mut other = next;
            other.page |= one.page;
            self.put(nth..nth + 2, alloc::vec![other]);
            self.put_cursor(nth, 0);
            if let Some(before) = nth.checked_sub(1) { self.lists_joined(before); }
            return Ok(());
        }
        if fixed(&one) || fixed(&next) {
            if empty(&next) { self.put(nth + 1..nth + 2, Vec::new()); self.put_cursor(nth, one.text().len()); return Ok(()); }
            return Err("This is kept as the file has it: select it whole to take it out");
        }
        self.erase_between(Place { paragraph: nth, at: one.text().len() }, Place { paragraph: nth + 1, at: 0 });
        Ok(())
    }

    // --- Looks ---

    fn dressed(&mut self, change: impl Fn(u16, &mut Look)) {
        let Some((from, to)) = self.selection() else { return };
        let selected = self.selected;
        let by = (from.paragraph..=to.paragraph).map(|nth| {
            let mut other = self.document.paragraphs[nth].clone();
            let (end, usual) = (if nth == to.paragraph { to.at } else { other.text().len() }, self.usual(&other));
            if !other.raw() && !fixed(&other) { other.rich.dress(if nth == from.paragraph { from.at } else { 0 }..end, |look| { change(usual, look); if look.marks & CODE != 0 { look.font = None; } }); }
            other
        }).collect();
        // Those of words the user put in belong to that.
        if self.document.recording && self.all_mine(from, to) { self.lay(from.paragraph..to.paragraph + 1, by); } else { self.put(from.paragraph..to.paragraph + 1, by); }
        self.selected = selected;
    }
    /// Whether all that is selected has a mark, or what is typed next.
    pub fn marked(&self, mark: u8) -> bool {
        let Some((from, to)) = self.selection() else { return self.look().marks & mark != 0 };
        let mut any = false;
        for nth in from.paragraph..=to.paragraph {
            let paragraph = &self.document.paragraphs[nth];
            let (start, end) = (if nth == from.paragraph { from.at } else { 0 }, if nth == to.paragraph { to.at } else { paragraph.text().len() });
            for (range, look) in paragraph.rich.spans().filter(|_| !paragraph.raw()) { if range.start < end && range.end > start { any = true; if look.marks & mark == 0 { return false; } } }
        }
        any
    }
    /// A mark on what is selected or typed next, or off it.
    pub fn mark(&mut self, mark: u8) -> Done {
        let on = !self.marked(mark);
        let other = match mark { RAISED => LOWERED, LOWERED => RAISED, _ => 0 };
        self.looks(|look| look.marks = if on { look.marks & !other | mark } else { look.marks & !mark })
    }
    /// What is selected, or typed next, looks otherwise.
    pub fn looks(&mut self, change: impl Fn(&mut Look)) -> Done { self.lettered(|_, look| change(look)) }
    /// The letters of what is selected, or typed next, get the next larger or smaller size.
    pub fn resize(&mut self, larger: bool) -> Done { self.lettered(|usual, look| look.size = Some(next_size(look.size.unwrap_or(usual), larger)).filter(|size| *size != usual)) }
    /// The size of a paragraph's letters if nothing is said of them.
    pub fn usual(&self, paragraph: &Paragraph) -> u16 { usual::size(&self.document.styles, paragraph) }
    fn lettered(&mut self, change: impl Fn(u16, &mut Look)) -> Done {
        if self.selection().is_none() {
            if self.here().raw() || fixed(self.here()) { return Err("A program's text has no looks"); }
            let mut look = self.look();
            change(self.usual(self.here()), &mut look);
            if look.marks & CODE != 0 { look.font = None; }
            self.typing = Some(look);
            return Ok(());
        }
        self.step(|editor| { editor.dressed(change); Ok(()) })
    }

    /// The paragraphs selected become of another kind, or plain ones if they are of it already.
    pub fn kind(&mut self, kind: Kind) -> Done {
        let range = self.lines();
        if self.document.paragraphs[range.clone()].iter().any(fixed) { return Err("This is kept as the file has it"); }
        let was = self.document.paragraphs[range.clone()].iter().all(|p| p.kind == kind);
        let kind = if was { Kind::Body } else { kind };
        let selected = self.selected;
        self.step(|editor| {
            if editor.document.paragraphs[range.clone()].iter().any(|p| p.kind == Kind::Code) { editor.uncoded(range.clone()); if was { return Ok(()); } }
            let range = if editor.selected == selected { range } else { editor.lines() };
            let by = editor.document.paragraphs[range.clone()].iter().map(|p| if p.kind == Kind::Rule || p.kind == kind { p.clone() } else { Paragraph { kind, own: Says::default(), walls: 0, rich: unlettered(&p.rich), ..p.clone() } }).collect();
            let selected = editor.selected;
            editor.put(range, by);
            editor.selected = selected;
            Ok(())
        })
    }
    // Programs' texts become paragraphs, a line each.
    fn uncoded(&mut self, range: Range<usize>) {
        let mut by = Vec::new();
        for paragraph in &self.document.paragraphs[range.clone()] {
            if paragraph.kind != Kind::Code { by.push(paragraph.clone()); continue; }
            for line in paragraph.text().split('\n') { by.push(Paragraph { within: paragraph.within.clone(), page: paragraph.page && line.as_ptr() == paragraph.text().as_ptr(), ..Paragraph::body(line) }); }
        }
        let last = range.start + by.len() - 1;
        let end = by.last().map_or(0, |p| p.text().len());
        self.put(range.clone(), by);
        self.selected = Selected { cursor: Place { paragraph: last, at: end }, anchor: (last > range.start || end > 0).then_some(Place { paragraph: range.start, at: 0 }) };
    }
    /// The paragraphs selected become one program's text, a line each, or paragraphs again.
    pub fn code(&mut self) -> Done {
        let range = self.lines();
        if self.document.paragraphs[range.clone()].iter().any(fixed) { return Err("This is kept as the file has it"); }
        self.step(|editor| {
            if editor.document.paragraphs[range.clone()].iter().all(|p| p.kind == Kind::Code) { editor.uncoded(range); return Ok(()); }
            let first = editor.document.paragraphs[range.start].clone();
            if editor.document.paragraphs[range.clone()].iter().any(|p| p.within.len() != first.within.len() || shared(&p.within, &first.within) != first.within.len()) { return Err("These stand in different items or cells"); }
            let mut text = String::new();
            for (nth, paragraph) in editor.document.paragraphs[range.clone()].iter().enumerate() {
                if nth > 0 && !editor.document.gone(editor.document.paragraphs[range.start + nth - 1].end) { text.push('\n'); }
                text.push_str(&if paragraph.kind == Kind::Code { String::from(paragraph.text()) } else { plain(&editor.document, &paragraph.rich) });
            }
            let end = text.len();
            editor.put(range.clone(), alloc::vec![Paragraph { kind: Kind::Code, page: first.page, within: first.within, ..Paragraph::body(&text) }]);
            editor.put_cursor(range.start, end);
            Ok(())
        })
    }
    pub fn align(&mut self, align: Align) -> Done { self.each(|p| if !matches!(p.kind, Kind::Code | Kind::Rule) && !fixed(p) { p.align = align; }) }
    /// The room, the lines and the indents of the paragraphs, as was answered.
    pub fn stand(&mut self, stand: Stand) -> Done { let styles = self.document.styles; self.each(|p| stand.put(&styles, p)) }
    /// Where the tabs of the paragraphs lead to, and how far from one another those stops stand that none of the document says.
    pub fn tabs(&mut self, stops: Option<Stops>, step: Option<u16>) -> Done {
        self.step(|editor| {
            if let Some(step) = step { let styles = Styles { step, ..editor.document.styles }; editor.missed |= editor.document.recording && editor.document.styles != styles; editor.told_styles(styles); }
            if let Some(stops) = stops { editor.alters(|p| if stops::takes(p) { p.stops = stops.clone(); }); }
            Ok(())
        })
    }
    /// What is around the first of the paragraphs that can have anything around it.
    pub fn surrounded(&self) -> Option<walls::Walls> { self.document.paragraphs[self.lines()].iter().find(|p| walls::takes(p)).map(|p| self.document.boxed(p.walls)) }
    /// The lines around the paragraphs and what is behind them; what is not said stays as each of them has it.
    pub fn surround(&mut self, wish: Around) -> Done {
        self.step(|editor| {
            let range = editor.lines();
            let mut by = editor.document.paragraphs[range.clone()].to_vec();
            let mut known = walls::Known::default();
            for paragraph in by.iter_mut().filter(|p| walls::takes(p)) {
                let mut own = editor.document.boxed(paragraph.walls);
                wish.on(&mut own);
                if own != editor.document.boxed(paragraph.walls) { paragraph.walls = known.boxed(&mut editor.document, own); }
            }
            let selected = editor.selected;
            editor.put(range, by);
            editor.selected = selected;
            Ok(())
        })
    }
    /// One stop of the paragraphs in the place of another; of none, or by none.
    pub fn stop(&mut self, was: Option<Stop>, now: Option<Stop>) -> Done {
        self.each(|p| if stops::takes(p) {
            let mut all: Vec<Stop> = stops::of(p).iter().filter(|stop| was.is_none_or(|was| was.at != stop.at)).copied().collect();
            all.extend(now);
            p.stops = stops::sound(all);
        })
    }
    /// What the key Tab does where no item and no cell is: the words behind it go to the next stop; several paragraphs stand
    /// farther in, and `back` they stand less far.
    pub fn tab(&mut self, back: bool) -> Done {
        let lines = self.lines();
        if back || lines.len() > 1 || self.document.paragraphs[lines].iter().any(|p| p.within.iter().any(|frame| matches!(frame, Frame::Item(_)))) { self.aside(back) } else { self.typed('\t') }
    }
    /// The paragraphs go a stop farther in, or out again; the items of a list go under the one before.
    pub fn aside(&mut self, out: bool) -> Done {
        let (styles, lines) = (self.document.styles, self.lines());
        let all = &self.document.paragraphs[lines];
        if all.iter().all(|p| p.within.iter().any(|frame| matches!(frame, Frame::Item(_)))) { return self.indent(out); }
        if !all.iter().any(usual::aside) { return Err("This has a place of its own"); }
        if out && !all.iter().any(|p| usual::aside(p) && usual::stands(&styles, p).left != Some(0)) { return Err("It begins at the edge already"); }
        self.each(|p| if usual::aside(p) { Stand::beside(&styles, p, out).put(&styles, p); })
    }
    /// What the program's text here is written in.
    pub fn info(&mut self, info: &str) -> Done { self.each(|p| if p.kind == Kind::Code { p.info = String::from(info.trim()).into(); }) }
    pub fn page(&mut self) -> Done {
        let nth = self.selected.cursor.paragraph;
        if matches!(self.here().kind, Kind::Matter | Kind::Kept) { return Err("This is kept as the file has it"); }
        self.step(|editor| {
            let mut other = editor.document.paragraphs[nth].clone();
            let (styles, kind) = (editor.document.styles, Says { page: Some(false), ..Says::default() });
            // Of a kind each of which begins a page it says that it does not, and no more if it does again.
            let begins = usual::begins(&styles, &other);
            other.page = false;
            other.own.page = allowed(&other, kind).page.filter(|_| begins && styles.of(sort(&other)).page);
            other.page = !begins && !usual::begins(&styles, &other);
            let selected = editor.selected; editor.put(nth..nth + 1, alloc::vec![other]);
            editor.selected = selected;
            Ok(())
        })
    }
    /// A page begins at the cursor.
    pub fn new_page(&mut self) -> Done {
        if self.selection().is_none() && self.selected.cursor.at == 0 { return self.page(); }
        self.step(|editor| {
            editor.erase_selected()?;
            if editor.here().raw() || fixed(editor.here()) { return Err("A page does not begin inside of this"); }
            if editor.selected.cursor.at > 0 { editor.parted(true)?; }
            let Place { paragraph, at } = editor.selected.cursor;
            let other = Paragraph { page: true, ..editor.here().clone() };
            editor.put(paragraph..paragraph + 1, alloc::vec![other]);
            editor.put_cursor(paragraph, at);
            Ok(())
        })
    }
    /// Words in the place of others, all in one step; each has the look of the first one it replaces.
    pub fn exchange(&mut self, all: &[(usize, Range<usize>, String)]) -> Done {
        let (Some((first, ..)), Some((last, range, words))) = (all.first(), all.last()) else { return Ok(()) };
        let (first, last) = (*first, *last);
        let before: usize = all.iter().filter(|(nth, other, _)| *nth == last && other.start < range.start).map(|(_, other, words)| words.len() as isize - other.len() as isize).sum::<isize>().wrapping_add(range.start as isize) as usize;
        let end = before + words.len();
        self.step(|editor| {
            if editor.document.recording && !editor.document.paragraphs[first..=last].iter().any(|p| p.raw() || fixed(p)) { editor.exchanged(all); return Ok(()); }
            let mut by = editor.document.paragraphs[first..=last].to_vec();
            for (nth, range, words) in all.iter().rev() {
                let rich = &mut by[nth - first].rich;
                let mut other = Rich::default();
                other.push(words, rich.look(range.start));
                rich.replace(range.clone(), &other);
            }
            editor.put(first..last + 1, by);
            editor.put_cursor(last, end);
            Ok(())
        })
    }
    fn each(&mut self, change: impl Fn(&mut Paragraph)) -> Done { self.step(|editor| { editor.alters(change); Ok(()) }) }
    // The same as a part of a step.
    fn alters(&mut self, change: impl Fn(&mut Paragraph)) {
        let (range, selected) = (self.lines(), self.selected);
        let by = self.document.paragraphs[range.clone()].iter().map(|p| { let mut other = p.clone(); change(&mut other); other }).collect();
        self.put(range, by);
        self.selected = selected;
    }
    /// Whether a list of contents can stand at the cursor.
    pub fn lists_contents(&self) -> Done {
        let here = self.here();
        if !crate::contents::allowed(&here.within) { return Err("A list of contents stands in the text itself: in no table, note, head or foot"); }
        if here.raw() || fixed(here) { return Err("There is no place for a list of contents inside of this"); }
        Ok(())
    }
    /// The list of contents at the cursor has the headings down to this level, or there is a new one before what follows the cursor.
    pub fn contents(&mut self, levels: u8) -> Done {
        self.lists_contents()?;
        let kind = Kind::Contents(levels.clamp(1, 6));
        if matches!(self.here().kind, Kind::Contents(_)) {
            if self.here().kind == kind { return Ok(()); }
            let nth = self.selected.cursor.paragraph;
            return self.step(|editor| { let (other, selected) = (Paragraph { kind, ..editor.here().clone() }, editor.selected); editor.put(nth..nth + 1, alloc::vec![other]); editor.selected = selected; Ok(()) });
        }
        self.step(|editor| {
            editor.erase_selected()?;
            editor.lists_contents()?;
            let (change, here) = (editor.mine(), editor.here().clone());
            let mut list = Paragraph { kind, within: here.within.clone(), end: change, ..Paragraph::default() };
            list.rich.push(crate::contents::named(&editor.document), Look { change, ..Look::default() });
            let (Place { paragraph: nth, .. }, end) = (editor.selected.cursor, list.rich.text.len());
            // An empty paragraph with others after it gives its place to it.
            let next = editor.document.paragraphs.get(nth + 1).is_some_and(|next| next.within == here.within && !fixed(next));
            let nth = if here.text().is_empty() && here.kind == Kind::Body && next && change == 0 { list.page = here.page; editor.put(nth..nth + 1, alloc::vec![list]); nth } else { editor.between(list)? };
            editor.put_cursor(nth, end);
            Ok(())
        })
    }
    // A paragraph of its own at the cursor, between what is before it and what follows; gives its number.
    pub(crate) fn between(&mut self, new: Paragraph) -> Result<usize, &'static str> {
        let Place { paragraph: nth, at } = self.selected.cursor;
        let here = self.here().clone();
        // Before words that are only marked as gone, if nothing else stands before it.
        let at = if here.rich.part(0..at).spans().all(|(_, look)| self.document.gone(look.change)) { 0 } else { at };
        let (mut head, mut tail) = (here.clone(), here.clone());
        (head.rich, head.end) = (here.rich.part(0..at), new.end);
        (tail.rich, tail.page) = (here.rich.part(at..here.text().len()), false);
        halved(&self.document, &mut head, &mut tail);
        let (by, own) = if at == 0 { (alloc::vec![new, here], nth) } else { (alloc::vec![head, new, tail], nth + 1) };
        self.lay(nth..nth + 1, by);
        Ok(own)
    }
    /// A line across the page.
    pub fn rule(&mut self) -> Done {
        self.step(|editor| {
            editor.erase_selected()?;
            let here = editor.here().clone();
            if here.raw() || here.kind == Kind::Rule || fixed(&here) { return Err("There is no place for a line inside of this"); }
            let end = editor.mine();
            let rule = Paragraph { kind: Kind::Rule, within: here.within, end, ..Paragraph::default() };
            let nth = editor.between(rule)?;
            editor.put_cursor(nth + 1, 0);
            Ok(())
        })
    }
}
