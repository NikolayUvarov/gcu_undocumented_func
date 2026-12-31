//! What was done to the text and is not settled yet (258-APP-0347): words, and ends of paragraphs, that somebody put in or took
//! out. They stand in the text with a number in their looks, `Thing::Change`, until what was done is accepted or taken back. No
//! system calls: tested on the host by tests/write_changes_host.rs.
use crate::attributes;
use crate::comments::{date, tidy};
use crate::doc::*;
use crate::editing::{bare, Editor, Place};
use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// What a mark of a change is called among the things a file has.
pub const CHANGE: &str = "change";

/// One change after another: words side by side that the same hands put in or took out. `to` is the beginning of the next
/// paragraph where the end of the last one belongs to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch { pub from: Place, pub to: Place, pub id: Id }

/// Changes by what they are: the same one has one number.
#[derive(Default)]
pub struct Changes { known: BTreeMap<Change, Id> }

impl Changes {
    pub fn of(document: &Document) -> Changes { Changes { known: document.things.iter().enumerate().filter_map(|(nth, thing)| match thing { Thing::Change(change) => Some((change.clone(), nth as Id + 1)), _ => None }).collect() } }
    pub fn id(&mut self, document: &mut Document, change: Change) -> Id {
        if change == Change::default() { return 0; }
        if let Some(&id) = self.known.get(&change) { return id; }
        let id = document.thing(Thing::Change(change.clone()));
        self.known.insert(change, id);
        id
    }
}

/// Who did something, as every file can say it.
pub fn hand(who: &str, when: &str, moved: bool) -> Hand { Hand { who: tidy(who).replace(['\n', '\t'], " "), when: date(when), moved } }

/// Whether anything in a document may have been changed.
pub fn any(of: &Document) -> bool { of.things.iter().any(|thing| matches!(thing, Thing::Change(_))) && of.paragraphs.iter().any(|p| p.end != 0 || p.rich.runs.iter().any(|run| run.look.change != 0)) }

/// The document with all its changes accepted, for what shows none of them.
pub fn clean(of: &Document) -> Cow<'_, Document> { if any(of) { Cow::Owned(accepted(of.clone())) } else { Cow::Borrowed(of) } }

/// The words that become a part of a program's text, which has no changes: those that were taken out are not among them.
pub fn plain(of: &Document, rich: &Rich) -> String { rich.spans().filter(|(_, look)| !of.gone(look.change)).map(|(range, _)| bare(&rich.text[range])).collect() }

/// The colours of those who change or say something, on paper.
pub const HUES: [u32; 6] = [0xA85500, 0x1D5FAD, 0x2B7A3B, 0x7A45C0, 0xB82B2B, 0x0A6E7E];

/// Who changed something, in the order the document has them: each has a colour. Things are only added to a document, so what
/// was looked at stays as it was.
#[derive(Clone, Debug, Default)]
pub struct Hands { seen: usize, pub who: Vec<String> }

impl Hands {
    pub fn follow(&mut self, document: &Document) {
        if document.things.len() < self.seen { *self = Self::default(); }
        for thing in &document.things[self.seen..] {
            let Thing::Change(change) = thing else { continue };
            for hand in [&change.came, &change.gone].into_iter().flatten() { if !self.who.contains(&hand.who) { self.who.push(hand.who.clone()); } }
        }
        self.seen = document.things.len();
    }
    /// The colour of a change among so many: that of who did something last.
    pub fn hue(&self, change: &Change, count: usize) -> usize { change.gone.as_ref().or(change.came.as_ref()).and_then(|hand| self.who.iter().position(|who| *who == hand.who)).unwrap_or(0) % count.max(1) }
}

/// Whether two are of the same hands, whenever they were made.
fn akin(of: &Document, a: Id, b: Id) -> bool {
    let kind = |id: Id| of.change(id).map(|change| [&change.came, &change.gone].map(|hand| hand.as_ref().map(|hand| (hand.who.as_str(), hand.moved))));
    a == b || a != 0 && b != 0 && kind(a) == kind(b)
}
/// Something that is not seen and tells nothing of the words beside it.
pub fn unseen(of: &Document, look: Look) -> bool { look.change == 0 && matches!(of.get(look.object), Some(Thing::Kept(kept)) if kept.stands == Stands::Mark) }

/// The changes of a text of our own format, once it is read: what stands last in a paragraph's text is of its end, and the same
/// change has one number.
pub fn from_markdown(of: &mut Document) {
    if !of.things.iter().any(|thing| matches!(thing, Thing::Change(_)) || matches!(thing, Thing::Kept(kept) if kept.what == CHANGE)) { return; }
    let (mut changes, mut known) = (Changes::default(), BTreeMap::new());
    for nth in 0..of.paragraphs.len() {
        let mut p = core::mem::take(&mut of.paragraphs[nth]);
        let ends = |look: Look| match of.get(look.object) { Some(Thing::Kept(kept)) if kept.what == CHANGE => attributes::done(&kept.file).map(|(done, _)| done), _ => None };
        if p.rich.runs.iter().any(|run| ends(run.look).is_some()) {
            let (mut rich, mut end) = (Rich::default(), Change::default());
            for (range, look) in p.rich.spans() {
                let Some(done) = ends(look) else { rich.push(&p.rich.text[range], look); continue };
                *if done.gone { &mut end.gone } else { &mut end.came } = Some(hand(&done.author, &done.date, false));
            }
            p.rich = rich;
            p.end = changes.id(of, end);
        }
        for run in p.rich.runs.iter_mut().filter(|run| run.look.change != 0) {
            let was = run.look.change;
            run.look.change = match known.get(&was) { Some(&id) => id, None => { let Some(change) = of.change(was).cloned() else { continue }; let id = changes.id(of, change); known.insert(was, id); id } };
        }
        of.paragraphs[nth] = p;
    }
}
/// How our own format says what was done to words, the last thing first, or to the end of a paragraph.
pub fn braces(change: &Change, ends: bool) -> String {
    let said = |hand: &Option<Hand>, gone: bool| hand.as_ref().map(|hand| attributes::doing(&attributes::Done { gone, ends, author: hand.who.clone(), date: hand.when.clone() }));
    let all = [said(&change.gone, true), said(&change.came, false)].into_iter().flatten();
    if ends { all.map(|one| alloc::format!("[]{one}")).collect() } else { all.map(|one| alloc::format!("]{one}")).collect() }
}

/// All changes of a document, in the order of the text.
pub fn stretches(of: &Document) -> Vec<Stretch> { if any(of) { found(of, 0..of.paragraphs.len()) } else { Vec::new() } }
fn found(of: &Document, range: Range<usize>) -> Vec<Stretch> {
    let mut all: Vec<Stretch> = Vec::new();
    // Whether the last one goes on here.
    let mut goes = false;
    for paragraph in range {
        let p = &of.paragraphs[paragraph];
        let len = p.rich.text.len();
        for (range, look) in p.rich.spans().map(|(range, look)| (range, Some(look))).chain([(len..len, None)]) {
            if look.is_some_and(|look| unseen(of, look)) { continue; }
            let id = look.map_or(p.end, |look| look.change);
            if id == 0 { goes = false; continue; }
            let to = if look.is_some() { Place { paragraph, at: range.end } } else { Place { paragraph: paragraph + 1, at: 0 } };
            match all.last_mut().filter(|last| goes && akin(of, last.id, id)) { Some(last) => last.to = to, None => all.push(Stretch { from: Place { paragraph, at: range.start }, to, id }) }
            goes = true;
        }
    }
    all
}

/// What becomes of a change.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Say { Stays, Clear, Out, Less(Id) }

/// How changes are settled: `accept`, or taken back; `all`: nothing is left of any, else words put in and taken out again are
/// only put in once more; `own`: what one of this name put in and took out again goes, and nothing else is settled.
struct Judge { accept: bool, all: bool, own: Option<String>, known: BTreeMap<Id, Say> }

impl Judge {
    fn new(accept: bool, all: bool) -> Judge { Judge { accept, all, own: None, known: BTreeMap::from([(0, Say::Stays)]) } }
    fn say(&mut self, of: &mut Document, id: Id) -> Say {
        if let Some(&say) = self.known.get(&id) { return say; }
        let say = match of.change(id).cloned() {
            None => Say::Stays,
            Some(change) if self.own.is_some() => if [&change.came, &change.gone].into_iter().all(|hand| hand.as_ref().map(|hand| &hand.who) == self.own.as_ref()) { Say::Out } else { Say::Stays },
            Some(change) if self.accept => if change.gone.is_some() { Say::Out } else { Say::Clear },
            Some(Change { came: None, .. }) => Say::Clear,
            Some(Change { came, gone: Some(_) }) if !self.all => Say::Less(Changes::of(of).id(of, Change { came, gone: None })),
            Some(_) => Say::Out,
        };
        self.known.insert(id, say);
        say
    }
}

/// An element of XML with nothing in a text but what is told of a change taken out of it.
fn cleaned(raw: &str, names: &[&str]) -> String {
    let mut out = String::from(raw);
    for name in names {
        let begins = alloc::format!("<{name}");
        let mut from = 0;
        while let Some(at) = out[from..].find(&begins).map(|at| from + at) {
            let after = at + begins.len();
            if !out[after..].starts_with([' ', '/', '>']) { from = after; continue; }
            let Some(end) = out[after..].find('>').map(|end| after + end + 1) else { break };
            let end = if out[..end].ends_with("/>") { end } else { let ends = alloc::format!("</{name}>"); match out[end..].find(&ends) { Some(at) => end + at + ends.len(), None => break } };
            out.replace_range(at..end, "");
            from = at;
        }
    }
    out.replace("<w:trPr></w:trPr>", "").replace("<w:rPr></w:rPr>", "")
}
/// What a row of a table is told of itself: it was put in, or taken out.
fn row(of: &Document, face: Id) -> Option<bool> {
    let Some(Thing::Style(raw)) = of.get(face) else { return None };
    let own = raw.split('\0').next()?;
    if own.contains("<w:ins ") { Some(true) } else if own.contains("<w:del ") { Some(false) } else { None }
}
/// Looks and frames that were others before: what is told of that goes when all is accepted.
const LOOKS: [&str; 3] = ["w:rPrChange", "w:pPrChange", "w:numberingChange"];
const ROWS: [&str; 7] = ["w:ins", "w:del", "w:cellIns", "w:cellDel", "w:cellMerge", "w:trPrChange", "w:tcPrChange"];

/// Whether two paragraphs stand in the same cell or note, or both in none.
pub fn together(a: &Paragraph, b: &Paragraph) -> bool { let (one, other) = (caged(a), caged(b)); one == other && shared(&a.within, &b.within) >= one }
/// How many of its containers a paragraph's cell or note takes.
pub fn caged(p: &Paragraph) -> usize { p.within.iter().rposition(|frame| matches!(frame, Frame::Cell(_) | Frame::Note(_) | Frame::End(_))).map_or(0, |depth| depth + 1) }

/// The rows of tables that go: their paragraphs, and their numbers in each table.
#[derive(Default)]
struct Rows { paragraphs: BTreeSet<usize>, tables: BTreeMap<Id, BTreeSet<u32>> }

impl Rows {
    fn of(&self, p: &Paragraph) -> bool { p.within.iter().any(|frame| matches!(frame, Frame::Cell(cell) if self.tables.contains_key(&cell.table))) }
    /// The other rows of those tables with the numbers they have then; a cell over several rows loses those that go.
    fn closed(&self, mut paragraphs: Vec<Paragraph>) -> Vec<Paragraph> {
        for frame in paragraphs.iter_mut().flat_map(|p| &mut p.within) {
            let Frame::Cell(cell) = frame else { continue };
            let Some(gone) = self.tables.get(&cell.table) else { continue };
            let within = gone.range(cell.row..cell.row + u32::from(cell.down)).count();
            (cell.down, cell.row) = ((usize::from(cell.down) - within) as u16, cell.row - gone.range(..cell.row).count() as u32);
        }
        crate::tables::filled(paragraphs, 0)
    }
}

/// The rows between two places that are not there any more once the changes are settled.
fn rows_out(of: &mut Document, judge: &mut Judge, from: Place, to: Place) -> Rows {
    let (mut out, mut tall) = (Rows::default(), Vec::new());
    let mut nth = from.paragraph + usize::from(from.at > 0);
    while nth < to.paragraph.min(of.paragraphs.len()) {
        let cells = of.paragraphs[nth].within.iter().enumerate().filter_map(|(depth, frame)| if let Frame::Cell(cell) = frame { Some((depth, *cell)) } else { None }).collect::<Vec<_>>();
        let mut next = nth + 1;
        for (depth, cell) in cells {
            let same = |p: &Paragraph| shared(&p.within, &of.paragraphs[nth].within) >= depth && matches!(p.within.get(depth), Some(Frame::Cell(other)) if (other.table, other.row) == (cell.table, cell.row));
            if nth > 0 && same(&of.paragraphs[nth - 1]) { continue; }
            let end = nth + of.paragraphs[nth..].iter().take_while(|p| same(p)).count();
            if end > to.paragraph { continue; }
            let told = row(of, cell.face).filter(|_| judge.own.is_none()).map(|came| came != judge.accept);
            let goes = told.unwrap_or_else(|| (nth..end).all(|at| {
                let ids: Vec<Id> = of.paragraphs[at].rich.runs.iter().filter(|run| !unseen(of, run.look) && !matches!(of.get(run.look.object), Some(Thing::Spot(_)))).map(|run| run.look.change).chain([of.paragraphs[at].end]).collect();
                ids.into_iter().all(|id| judge.say(of, id) == Say::Out)
            }));
            if goes {
                for at in nth..end { match of.paragraphs[at].within.get(depth) { Some(Frame::Cell(cell)) if cell.down > 1 => tall.push((at, *cell)), _ => { out.paragraphs.insert(at); } } }
                out.tables.entry(cell.table).or_default().insert(cell.row);
                next = end;
                break;
            }
        }
        nth = next;
    }
    if tall.is_empty() { return out; }
    // A cell that goes on below stays there, unless those rows go too or have no cells of their own.
    let begun: BTreeSet<(Id, u32)> = of.paragraphs.iter().flat_map(|p| &p.within).filter_map(|frame| if let Frame::Cell(cell) = frame { Some((cell.table, cell.row)) } else { None }).collect();
    for (at, cell) in tall {
        let gone = out.tables.entry(cell.table).or_default();
        let mut rows = cell.row..cell.row + u32::from(cell.down);
        if rows.clone().all(|row| gone.contains(&row) || !begun.contains(&(cell.table, row))) { gone.extend(&mut rows); out.paragraphs.insert(at); }
    }
    out
}

/// The paragraphs between two places with the changes there settled, those they replace, and where a place among them goes.
fn settled(of: &mut Document, judge: &mut Judge, from: Place, to: Place, mut place: Place) -> (Range<usize>, Vec<Paragraph>, Place) {
    let count = of.paragraphs.len();
    let rows = rows_out(of, judge, from, to);
    let mut faces: BTreeMap<Id, Id> = BTreeMap::new();
    let mut face = |of: &mut Document, id: Id, names: &[&str]| -> Id {
        if id == 0 { return 0; }
        if let Some(&known) = faces.get(&id) { return known; }
        let Some(Thing::Style(raw)) = of.get(id) else { return id };
        let other = cleaned(raw, names);
        let new = if other == *raw { id } else if other.chars().all(|c| c == '\0') { 0 } else { of.thing(Thing::Style(other)) };
        faces.insert(id, new);
        new
    };
    let mut out: Vec<Paragraph> = Vec::new();
    // One whose end is gone: what comes next goes on in it.
    let mut open: Option<Paragraph> = None;
    // One that is gone whole began a page: what comes next does.
    let mut begins = false;
    // What stood on in the item of one that went into another paragraph stands on in the item of that: those containers and these.
    let mut moved: Vec<(Vec<Frame>, Vec<Frame>)> = Vec::new();
    let mut nth = from.paragraph;
    loop {
        let mut within = of.paragraphs.get(nth).map_or(Vec::new(), |p| p.within.clone());
        moved.retain(|(old, new)| {
            let depth = shared(&within, old);
            let along = depth > shared(new, old);
            if along { within = new.iter().take(depth).chain(&within[depth..]).copied().collect(); }
            along
        });
        if nth >= count || !(nth < to.paragraph || nth == to.paragraph && to.at > 0 || open.is_some() || begins || !moved.is_empty()) { break; }
        let here = Paragraph { within, ..of.paragraphs[nth].clone() };
        if rows.paragraphs.contains(&nth) { begins |= here.page; if place.paragraph == nth { place = Place { paragraph: from.paragraph + out.len(), at: 0 }; } nth += 1; continue; }
        let len = here.rich.text.len();
        let (start, end) = (if nth == from.paragraph { from.at } else { 0 }, if nth < to.paragraph { len } else if nth == to.paragraph { to.at } else { 0 });
        let mut new = Paragraph { rich: Rich::default(), page: here.page | core::mem::take(&mut begins), ..here.clone() };
        let before = open.as_ref().map_or(0, |open| open.rich.text.len());
        let mut at = 0;
        for (range, look) in here.rich.spans() {
            for (part, inside) in [(range.start..range.end.min(start.max(range.start)), false), (range.start.max(start)..range.end.min(end), true), (range.start.max(end).max(start)..range.end, false)] {
                if part.start >= part.end { continue; }
                let mark = match of.get(look.object) { Some(Thing::Kept(kept)) if kept.stands == Stands::Mark => Some(kept.what.as_str()), _ => None };
                // How the file has changes around others goes with them.
                let say = if !inside { Say::Stays } else if mark == Some(CHANGE) && judge.all && judge.accept { Say::Out } else { let own = mark == Some("place"); match judge.say(of, look.change) { Say::Out if own => Say::Clear, say => say } };
                let mut other = match say { Say::Out => { continue; } Say::Stays => look, Say::Clear => Look { change: 0, ..look }, Say::Less(id) => Look { change: id, ..look } };
                if inside && judge.all && judge.accept { other.face = face(of, other.face, &LOOKS); }
                new.rich.push(&here.rich.text[part.clone()], other);
                if place.paragraph == nth && place.at > part.start { at = new.rich.text.len() - part.end.saturating_sub(place.at); }
            }
        }
        let ends = if nth < to.paragraph { judge.say(of, here.end) } else { Say::Stays };
        match ends { Say::Less(id) => new.end = id, Say::Stays => {} _ => new.end = 0 }
        if nth < to.paragraph {
            if judge.all && judge.accept { new.face = face(of, new.face, &LOOKS); }
            for frame in &mut new.within { if let Frame::Cell(cell) = frame { if judge.own.is_none() && (row(of, cell.face).is_some() || judge.all) { cell.face = face(of, cell.face, &ROWS); } } }
        }
        if place.paragraph == nth { place = Place { paragraph: from.paragraph + out.len(), at: before + at }; }
        if let Some(mut before) = open.take() {
            // Words of one's own do not keep the paragraph that was made for them either.
            let own = |look: Look| judge.own.is_some() && of.change(look.change).and_then(|change| change.came.as_ref()).is_some_and(|hand| Some(&hand.who) == judge.own.as_ref());
            let seen = before.rich.runs.iter().any(|run| !unseen(of, run.look) && !matches!(of.get(run.look.object), Some(Thing::Spot(_))) && !own(run.look));
            if seen || new.kind == Kind::Kept {
                let stood = core::mem::take(&mut new.within);
                if matches!(stood.get(shared(&before.within, &stood)), Some(Frame::Item(_))) { moved.push((stood, before.within.clone())); }
                if before.kind == Kind::Code || new.raw() { before.rich.push(&plain(of, &new.rich), Look::default()); } else { before.rich.append(&new.rich); }
                before.end = new.end;
                if before.name.is_empty() { before.name = new.name; }
                new = before;
            } else {
                // Nothing is left of the one before: this one stands in its place.
                if !new.raw() { before.rich.append(&new.rich); new.rich = before.rich; }
                new.page |= before.page;
            }
        }
        if ends == Say::Out {
            // Rows and lines across the page that go too stand between no more.
            let next = (nth + 1..count).find(|next| !rows.paragraphs.contains(next) && !(of.paragraphs[*next].kind == Kind::Rule && *next < to.paragraph && judge.say(of, of.paragraphs[*next].end) == Say::Out)).map(|next| &of.paragraphs[next]);
            if next.is_some_and(|next| together(&of.paragraphs[nth], next) && !matches!(next.kind, Kind::Kept | Kind::Rule)) { open = Some(new); nth += 1; continue; }
            // Before a table, or at the end of what holds it, an empty one goes too, if another one stands there.
            let another = out.last().is_some_and(|last| together(last, &new)) || next.is_some_and(|next| caged(&new) == 0 || together(&of.paragraphs[nth], next));
            if new.rich.runs.iter().all(|run| matches!(of.get(run.look.object), Some(Thing::Spot(_)))) && another { begins = new.page; nth += 1; continue; }
            // An end of one's own that parts it from what it cannot be joined to stays as put in.
            if judge.own.is_some() { let came = of.change(here.end).map_or(Change::default(), |change| Change { gone: None, ..change.clone() }); new.end = of.change_of(came); }
        }
        out.push(new);
        nth += 1;
    }
    let mut range = from.paragraph..nth;
    if !rows.tables.is_empty() {
        // What else those tables have gets other numbers; one that is cut at an end is needed whole.
        let beside = |one: Option<&Paragraph>, p: &Paragraph| rows.of(p) || one.is_some_and(|one| one.within.iter().zip(&p.within).any(|(a, b)| matches!(a, Frame::Cell(_)) && a.akin(b)));
        let before = of.paragraphs[..range.start].iter().rev().take_while(|p| beside(of.paragraphs.get(range.start), p)).count();
        let after = of.paragraphs[range.end..].iter().take_while(|p| beside(of.paragraphs[..range.end].last(), p)).count();
        out.splice(0..0, of.paragraphs[range.start - before..range.start].iter().cloned());
        out.extend_from_slice(&of.paragraphs[range.end..range.end + after]);
        range = range.start - before..range.end + after;
        let firsts = crate::tables::firsts(&out);
        out = rows.closed(out);
        crate::tables::narrowed_in(of, &mut out, &firsts);
    }
    (range, out, place)
}

/// The document as it is once all that was done is accepted: what a page shows of it, and other files get.
pub fn accepted(mut of: Document) -> Document {
    if !any(&of) { return of; }
    let count = of.paragraphs.len();
    let (_, mut paragraphs, _) = settled(&mut of, &mut Judge::new(true, true), Place::default(), Place { paragraph: count, at: 0 }, Place::default());
    paragraphs = without_notes(&of, paragraphs);
    crate::ends::bodied(&mut paragraphs);
    of.paragraphs = paragraphs;
    of
}
/// The signs of notes among the words of paragraphs, and the notes that have paragraphs there.
fn signs(of: &Document, all: &[Paragraph]) -> [BTreeSet<Id>; 2] {
    let signs = all.iter().flat_map(|p| p.rich.runs.iter()).map(|run| run.look.object).filter(|&id| matches!(of.get(id), Some(Thing::Note(_)))).collect();
    [signs, all.iter().filter_map(|p| if let Some(Frame::Note(id)) = p.within.first() { Some(*id) } else { None }).collect()]
}
/// The paragraphs without the notes whose signs are gone, and without the signs of notes that are.
fn without_notes(of: &Document, mut paragraphs: Vec<Paragraph>) -> Vec<Paragraph> {
    let ([was, noted], [now, notes]) = (signs(of, &of.paragraphs), signs(of, &paragraphs));
    if was != now { paragraphs.retain(|p| !matches!(p.within.first(), Some(Frame::Note(id)) if was.contains(id) && !now.contains(id))); }
    if noted == notes { return paragraphs; }
    for p in &mut paragraphs {
        let lost = |look: Look| noted.contains(&look.object) && !notes.contains(&look.object);
        if !p.rich.runs.iter().any(|run| lost(run.look)) { continue; }
        let mut rich = Rich::default();
        for (range, look) in p.rich.spans().filter(|(_, look)| !lost(*look)) { rich.push(&p.rich.text[range], look); }
        p.rich = rich;
    }
    paragraphs
}

impl Editor {
    /// The change the cursor is in or at the end of; or all that is selected, if there are changes in it.
    pub fn change_here(&self) -> Option<Stretch> {
        if !any(&self.document) { return None; }
        let at = self.selection().map_or(self.cursor(), |(from, _)| from);
        // One may begin in another paragraph: those around are looked at as far as changes go on.
        let ends = |nth: usize| self.document.paragraphs[nth].end != 0;
        let first = (0..at.paragraph).rev().take_while(|&nth| ends(nth)).last().unwrap_or(at.paragraph);
        let last = (at.paragraph..self.document.paragraphs.len() - 1).find(|&nth| !ends(nth)).unwrap_or(self.document.paragraphs.len() - 1);
        let all = found(&self.document, first..last + 1);
        all.iter().find(|one| one.from <= at && at < one.to).or_else(|| all.iter().find(|one| one.to == at)).copied()
    }
    /// The next change, or the one before, from the cursor on, and from the other end again: then `true`.
    pub fn change_beside(&self, back: bool) -> Option<(Stretch, bool)> {
        let all = stretches(&self.document);
        let here = self.change_here().filter(|here| self.selection().is_some_and(|(from, to)| (here.from, self.placed(here.to)) == (from, to)));
        let at = self.cursor();
        let next = if back { all.iter().rev().find(|one| here.map_or(self.placed(one.to) <= at && one.from != at, |here| one.from < here.from)) } else { all.iter().find(|one| here.map_or(one.from >= at, |here| one.from > here.from)) };
        match next { Some(one) => Some((*one, false)), None => (if back { all.last() } else { all.first() }).map(|one| (*one, true)) }
    }
    /// A place there is: the end of the last paragraph for the beginning of one after it.
    pub fn placed(&self, place: Place) -> Place { if place.paragraph < self.document.paragraphs.len() { place } else { self.outmost() } }

    fn settle_between(&mut self, from: Place, to: Place, accept: bool, all: bool) { let cursor = self.cursor(); self.judged(Judge::new(accept, all), from, to, cursor); }
    /// What one of this name put in and took out again between two places goes; `place`: where the cursor stood then.
    pub(crate) fn settle_own(&mut self, who: &str, from: Place, to: Place, place: Place) { self.judged(Judge { own: Some(who.into()), ..Judge::new(true, false) }, from, to, place); }
    fn judged(&mut self, mut judge: Judge, from: Place, to: Place, cursor: Place) {
        let (range, by, place) = settled(&mut self.document, &mut judge, from, to, cursor);
        let (first, whole) = (range.start, range == (0..self.document.paragraphs.len()));
        // A note without its sign goes with it.
        let mut lost = &signs(&self.document, &self.document.paragraphs[range.clone()])[0] - &signs(&self.document, &by)[0];
        let mut by = by;
        if whole { by = without_notes(&self.document, by); lost.clear(); }
        self.lay(range, by);
        for id in lost {
            if self.document.paragraphs.iter().any(|p| p.rich.runs.iter().any(|run| run.look.object == id)) { continue; }
            let of = |p: &Paragraph| p.within.first() == Some(&Frame::Note(id));
            if let Some(begins) = self.document.paragraphs.iter().position(of) { let count = self.document.paragraphs[begins..].iter().take_while(|p| of(p)).count(); self.lay(begins..begins + count, Vec::new()); }
        }
        if self.document.paragraphs.is_empty() { self.lay(0..0, alloc::vec![Paragraph::default()]); }
        let last = self.document.paragraphs.len() - 1;
        let place = Place { paragraph: place.paragraph.max(first.min(place.paragraph)).min(last), ..place };
        let text = self.document.paragraphs[place.paragraph].text();
        let mut at = place.at.min(text.len());
        while !text.is_char_boundary(at) { at -= 1; }
        self.put_cursor(place.paragraph, at);
    }
    /// The change at the cursor, or those among what is selected, accepted or taken back; how many there were.
    pub fn settle_change(&mut self, accept: bool) -> Result<usize, &'static str> {
        let (from, to, count) = match (self.selection(), self.change_here()) {
            // What is selected is all of one change after a step to it.
            (Some((from, to)), here) if here.is_none_or(|here| (here.from, self.placed(here.to)) != (from, to)) => {
                let count = stretches(&self.document).iter().filter(|one| one.from < to && one.to > from).count();
                (from, to, count)
            }
            (_, Some(here)) => (here.from, here.to, 1),
            _ => return Err("There is no change here"),
        };
        if count == 0 { return Err("There is no change in what is selected"); }
        let _ = self.step(|editor| { editor.settle_between(from, to, accept, false); Ok(()) });
        Ok(count)
    }
    /// All changes accepted, or taken back; how many there were.
    pub fn settle_all(&mut self, accept: bool) -> Result<usize, &'static str> {
        let count = stretches(&self.document).len();
        if count == 0 { return Err("There are no changes"); }
        let end = Place { paragraph: self.document.paragraphs.len(), at: 0 };
        let _ = self.step(|editor| { editor.settle_between(Place::default(), end, accept, true); Ok(()) });
        Ok(count)
    }
}
