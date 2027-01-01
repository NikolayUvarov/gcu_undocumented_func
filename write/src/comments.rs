//! Comments on the text (258-APP-0346): what is said of a stretch of it, with the answers. The words that a comment is on have
//! its number in their looks, so that editing them needs nothing more. Files have marks in the text instead, where a comment
//! begins and ends: those are taken out of a document that was read, and put into one that is written. No system calls: tested
//! on the host by tests/write_comments_host.rs.
use crate::attributes;
use crate::doc::*;
use crate::editing::{fixed, Done, Editor, Place};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cmp::Reverse;
use core::ops::Range;

/// What a mark of a comment is called among the things a file has.
pub const COMMENT: &str = "comment";
/// How many comments the same words may have; those after them are places in the text.
pub const LAYERS: usize = 64;
const SPOT: usize = OBJECT.len_utf8();

/// The words a comment is on, from the first one to the end of the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent { pub from: Place, pub to: Place }

/// The comments the text has, one after another: by where they begin, the longer one first.
pub fn standing(of: &Document) -> Vec<(Id, Extent)> {
    let mut all: BTreeMap<Id, Extent> = BTreeMap::new();
    if of.comments.is_empty() { return Vec::new(); }
    for (paragraph, p) in of.paragraphs.iter().enumerate() {
        for (range, look) in p.rich.spans().filter(|(_, look)| look.said != 0) {
            for id in of.said(look.said).iter().filter(|id| of.comments.contains_key(id)) {
                let to = Place { paragraph, at: range.end };
                all.entry(*id).and_modify(|extent| extent.to = to).or_insert(Extent { from: Place { paragraph, at: range.start }, to });
            }
        }
    }
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|(id, extent)| (extent.from, Reverse(extent.to), *id));
    all
}

/// The comment whose place an object is.
pub fn spot(of: &Document, object: Id) -> Option<Id> { match of.get(object) { Some(Thing::Spot(id)) => Some(*id), _ => None } }

/// Whether a paragraph's words can have comments.
fn open(paragraph: &Paragraph) -> bool { !paragraph.raw() && !fixed(paragraph) && paragraph.kind != Kind::Rule }

/// Which comments stand together, by the numbers these sets have as things.
struct Sets { known: BTreeMap<Vec<Id>, Id> }

impl Sets {
    fn of(document: &Document) -> Sets { Sets { known: document.things.iter().enumerate().filter_map(|(nth, thing)| match thing { Thing::Said(said) => Some((said.clone(), nth as Id + 1)), _ => None }).collect() } }
    fn id(&mut self, document: &mut Document, mut ids: Vec<Id>) -> Id {
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() { return 0; }
        if let Some(&id) = self.known.get(&ids) { return id; }
        let id = document.thing(Thing::Said(ids.clone()));
        self.known.insert(ids, id);
        id
    }
}

/// The comments of a stretch of a text changed.
fn dressed(document: &mut Document, sets: &mut Sets, rich: &mut Rich, range: Range<usize>, change: impl Fn(&mut Vec<Id>)) {
    let mut now: BTreeMap<Id, Id> = BTreeMap::new();
    for run in rich.spans().filter(|(of, _)| of.start < range.end && of.end > range.start).map(|(_, look)| look.said).collect::<BTreeSet<_>>() {
        let mut ids = document.said(run).to_vec();
        change(&mut ids);
        now.insert(run, sets.id(document, ids));
    }
    if now.iter().any(|(was, is)| was != is) { rich.dress(range, |look| if let Some(&id) = now.get(&look.said) { look.said = id; }); }
}

/// A text with these comments over these stretches of it, and no others.
fn laid(document: &mut Document, sets: &mut Sets, rich: &Rich, on: &[(Range<usize>, Id)]) -> Rich {
    let mut turns: Vec<(usize, bool, Id)> = on.iter().filter(|(range, _)| !range.is_empty()).flat_map(|(range, id)| [(range.start, true, *id), (range.end, false, *id)]).collect();
    turns.sort_unstable();
    let (mut out, mut here, mut said, mut next) = (Rich::default(), BTreeSet::new(), 0, 0);
    for (range, look) in rich.spans() {
        let mut at = range.start;
        while at < range.end {
            let from = next;
            while let Some((_, begins, id)) = turns.get(next).filter(|turn| turn.0 <= at) { if *begins { here.insert(*id); } else { here.remove(id); } next += 1; }
            if next > from { said = sets.id(document, here.iter().copied().collect()); }
            let to = turns.get(next).map_or(range.end, |turn| turn.0.min(range.end));
            out.push(&rich.text[at..to], Look { said, ..look });
            at = to;
        }
    }
    out
}

/// All of these comments over the words between their ends, those of raw texts between them left out.
fn lay(document: &mut Document, all: &[(Id, Extent)]) {
    let mut on: BTreeMap<usize, Vec<(Range<usize>, Id)>> = BTreeMap::new();
    for (id, extent) in all {
        for nth in extent.from.paragraph..=extent.to.paragraph {
            let Some(paragraph) = document.paragraphs.get(nth).filter(|p| open(p)) else { continue };
            let from = if nth == extent.from.paragraph { extent.from.at } else { 0 };
            on.entry(nth).or_default().push((from..if nth == extent.to.paragraph { extent.to.at } else { paragraph.text().len() }, *id));
        }
    }
    let mut sets = Sets::of(document);
    for (nth, on) in on { let rich = core::mem::take(&mut document.paragraphs[nth].rich); document.paragraphs[nth].rich = laid(document, &mut sets, &rich, &on); }
}

/// A text with places of comments put in, `spots`: before which byte, and whose, in their order.
fn spotted(document: &mut Document, rich: &Rich, spots: &[(usize, Id)]) -> Rich {
    let (mut out, mut spots) = (Rich::default(), spots.iter().peekable());
    let mut put = |out: &mut Rich, id: Id| { let object = document.thing(Thing::Spot(id)); out.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..Look::default() }); };
    for (range, look) in rich.spans() {
        let mut at = range.start;
        while let Some(&(place, id)) = spots.next_if(|(place, _)| *place < range.end) { out.push(&rich.text[at..place], look); put(&mut out, id); at = place; }
        out.push(&rich.text[at..range.end], look);
    }
    for (_, id) in spots { put(&mut out, *id); }
    out
}

// --- Out of a file and into it ---

/// What a file says of a comment: the remark by its name, the one it answers, and whether it is settled.
#[derive(Clone, Debug, Default)]
pub struct Told { pub parent: String, pub done: bool, pub remark: Remark }

/// Which comment each remark belongs to: the first one of those it answers that stands in the text.
pub fn roots(told: &[Told], stands: impl Fn(usize) -> bool) -> Vec<Option<usize>> {
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    for (nth, one) in told.iter().enumerate() { index.entry(&one.remark.name).or_insert(nth); }
    let mut roots: Vec<Option<Option<usize>>> = alloc::vec![None; told.len()];
    let mut path = Vec::new();
    for nth in 0..told.len() {
        let mut at = Some(nth);
        while let Some(one) = at.filter(|&one| roots[one].is_none()) { roots[one] = Some(None); path.push(one); at = index.get(told[one].parent.as_str()).copied().filter(|_| !told[one].parent.is_empty()); }
        let mut root = at.and_then(|at| roots[at].flatten());
        while let Some(one) = path.pop() { root = root.or(stands(one).then_some(one)); roots[one] = Some(root); }
    }
    roots.into_iter().map(Option::flatten).collect()
}

/// What a file is to say of the comments: `names`, the name of each remark there.
pub fn telling(document: &Document, names: &BTreeMap<Id, Vec<String>>) -> Vec<Told> {
    standing(document).iter().flat_map(|(id, _)| {
        let (comment, names) = (&document.comments[id], &names[id]);
        comment.said.iter().zip(names).enumerate().map(|(nth, (remark, name))| Told { parent: if nth > 0 { names[0].clone() } else { String::new() }, done: nth == 0 && comment.done, remark: Remark { name: name.clone(), ..remark.clone() } }).collect::<Vec<_>>()
    }).collect()
}

struct Mark { paragraph: usize, at: usize, name: String, turn: Turn, look: Look }

/// The marks of comments are taken out of a document that was read; its words get the comments. `told`: what the file says of
/// them, in its order; `sign`: whose mark a thing is.
pub fn gathered(document: &mut Document, told: Vec<Told>, sign: impl Fn(Id, &Kept) -> Option<(String, Turn)>) {
    let own = |document: &Document, id: Id| matches!(document.get(id), Some(Thing::Kept(kept)) if kept.what == COMMENT);
    let mut marks: Vec<Mark> = Vec::new();
    for paragraph in 0..document.paragraphs.len() {
        if !document.paragraphs[paragraph].rich.runs.iter().any(|run| own(document, run.look.object)) { continue; }
        let (was, mut rich) = (core::mem::take(&mut document.paragraphs[paragraph].rich), Rich::default());
        for (range, look) in was.spans() {
            match document.get(look.object) {
                Some(Thing::Kept(kept)) if kept.what == COMMENT => if let Some((name, turn)) = sign(look.object, kept) { for _ in was.text[range].chars() { marks.push(Mark { paragraph, at: rich.text.len(), name: name.clone(), turn, look }); } },
                _ => rich.push(&was.text[range], look),
            }
        }
        document.paragraphs[paragraph].rich = rich;
    }
    if marks.is_empty() { return; }
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    for (nth, one) in told.iter().enumerate() { index.entry(&one.remark.name).or_insert(nth); }
    let mut of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (nth, mark) in marks.iter().enumerate() { if let Some(&one) = index.get(mark.name.as_str()) { of.entry(one).or_default().push(nth); } }
    let mut threads: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (nth, root) in roots(&told, |one| of.contains_key(&one)).iter().enumerate() { if let Some(root) = root { if index.get(told[nth].remark.name.as_str()) == Some(&nth) { threads.entry(*root).or_default().push(nth); } } }
    // How much text there is before each paragraph that a comment can be on.
    let mut words = alloc::vec![0usize];
    for p in &document.paragraphs { words.push(words[words.len() - 1] + if open(p) { p.text().len() } else { 0 }); }
    // Where each begins and ends, by its marks; none: it is a place.
    let mut places: Vec<(usize, Option<usize>, usize)> = Vec::new();
    for &root in threads.keys() {
        let own = &of[&root];
        let first = |turn: Turn, after: Option<usize>| own.iter().copied().find(|&nth| marks[nth].turn == turn && after.is_none_or(|after| nth > after));
        let begins = first(Turn::Begins, None);
        let ends = begins.and_then(|begins| first(Turn::Ends, Some(begins)).or(first(Turn::Stands, Some(begins)))).filter(|&ends| {
            let (a, b) = (&marks[begins.unwrap_or(ends)], &marks[ends]);
            words[b.paragraph] + b.at > words[a.paragraph] + a.at
        });
        places.push((begins.or(first(Turn::Stands, None)).unwrap_or(own[0]), ends, root));
    }
    places.sort_unstable();
    let mut going: BTreeSet<usize> = BTreeSet::new();
    for (begins, ends, _) in &mut places {
        while going.first().is_some_and(|end| end < begins) { going.pop_first(); }
        *ends = ends.filter(|&end| going.len() < LAYERS && going.insert(end));
    }
    let mut spots: BTreeMap<usize, Id> = BTreeMap::new();
    let mut numbers: BTreeMap<usize, Id> = BTreeMap::new();
    for (begins, ends, root) in &places { let id = document.number(); numbers.insert(*root, id); if ends.is_none() { spots.insert(*begins, id); } }
    let mut from = 0;
    while from < marks.len() {
        let paragraph = marks[from].paragraph;
        let to = from + marks[from..].iter().take_while(|mark| mark.paragraph == paragraph).count();
        let here: Vec<(usize, Id)> = spots.range(from..to).map(|(&nth, &id)| (marks[nth].at, id)).collect();
        if !here.is_empty() {
            let rich = core::mem::take(&mut document.paragraphs[paragraph].rich);
            document.paragraphs[paragraph].rich = spotted(document, &rich, &here);
            let mut more = 0;
            for nth in from..to { marks[nth].at += more; if spots.contains_key(&nth) { more += SPOT; } }
        }
        from = to;
    }
    let place = |nth: usize| Place { paragraph: marks[nth].paragraph, at: marks[nth].at };
    let all: Vec<(Id, Extent)> = places.iter().map(|(begins, ends, root)| { let from = place(*begins); (numbers[root], Extent { from, to: ends.map_or(Place { at: from.at + SPOT, ..from }, place) }) }).collect();
    lay(document, &all);
    let mut told: Vec<Option<Told>> = told.into_iter().map(Some).collect();
    let mut names: BTreeMap<String, Id> = BTreeMap::new();
    for (root, mut own) in threads {
        own.sort_by_key(|&nth| nth != root);
        let own: Vec<Told> = own.into_iter().filter_map(|nth| told[nth].take()).collect();
        for one in &own { names.insert(one.remark.name.clone(), numbers[&root]); }
        document.comments.insert(numbers[&root], Comment { done: own.first().is_some_and(|one| one.done), said: own.into_iter().map(|one| one.remark).collect() });
    }
    document.source.marks = marks.into_iter().filter_map(|mark| Some(Marked { origin: document.paragraphs[mark.paragraph].origin?, at: mark.at, comment: *names.get(&mark.name)?, name: mark.name, turn: mark.turn, look: mark.look })).collect();
    document.source.stood = standing(document).into_iter().filter_map(|(id, extent)| { let of = |place: Place| Some((document.paragraphs[place.paragraph].origin?, place.at)); Some((id, [of(extent.from)?, of(extent.to)?])) }).collect();
}

/// Comments whose words went, as spaces do at a paragraph's end, get a place there. `before`: where all of them stood.
pub fn placed(document: &mut Document, before: &[(Id, Extent)]) {
    if before.is_empty() { return; }
    let now: BTreeSet<Id> = standing(document).into_iter().map(|(id, _)| id).collect();
    for (id, extent) in before.iter().filter(|(id, _)| !now.contains(id)) {
        let Some(paragraph) = document.paragraphs.get(extent.from.paragraph).filter(|p| open(p)) else { continue };
        let (rich, at) = (paragraph.rich.clone(), if extent.from.at == 0 { 0 } else { paragraph.text().len() });
        document.paragraphs[extent.from.paragraph].rich = said_spots(document, &rich, &[(at, *id)]);
    }
}

/// A comment stays in the text, in the note, or in the head or foot of pages, where it begins. `out`: those that go out of a note
/// to its sign, or out of a head or a foot for good; how many did the one and the other.
pub fn storied(document: &mut Document, out: impl Fn(Id) -> bool) -> [usize; 2] {
    // No note has a number as high as those that stand for heads and feet here.
    const ENDS: Id = Id::MAX - 1024;
    let note = |p: &Paragraph| p.within.iter().rev().find_map(|frame| match frame { Frame::Note(id) | Frame::Box(id) => Some(*id), Frame::End(end) => Some(ENDS + end.nth() as Id), _ => None });
    if document.comments.is_empty() || !document.paragraphs.iter().any(|p| note(p).is_some()) { return [0; 2]; }
    // Where each comment begins, and where the sign of each note stands.
    let (mut first, mut signs): (BTreeMap<Id, Option<Id>>, BTreeMap<Id, Option<Id>>) = (BTreeMap::new(), BTreeMap::new());
    for p in &document.paragraphs {
        for run in &p.rich.runs {
            for id in document.said(run.look.said) { first.entry(*id).or_insert_with(|| note(p)); }
            if document.get(run.look.object).is_some_and(Thing::calls) { signs.entry(run.look.object).or_insert_with(|| note(p)); }
        }
    }
    let mut gone: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    let mut count = [0; 2];
    for (id, story) in &mut first {
        let Some(mut sign) = story.filter(|_| out(*id)) else { continue };
        // The sign of a note may stand in a note as well.
        for _ in 0..signs.len() { match signs.get(&sign) { Some(Some(outer)) => sign = *outer, _ => break } }
        gone.entry(sign).or_default().push(*id);
        count[usize::from(sign >= ENDS)] += 1;
        *story = Some(0);
    }
    let mut sets = Sets::of(document);
    for nth in 0..document.paragraphs.len() {
        let here = note(&document.paragraphs[nth]);
        let away = |id: &Id| first.get(id) != Some(&here);
        let other = |document: &Document, look: &Look| gone.contains_key(&look.object) || document.said(look.said).iter().any(away);
        if !document.paragraphs[nth].rich.runs.iter().any(|run| other(document, &run.look)) { continue; }
        let (was, mut rich) = (core::mem::take(&mut document.paragraphs[nth].rich), Rich::default());
        for (range, look) in was.spans() {
            if spot(document, look.object).is_some_and(|id| away(&id)) { continue; }
            let mut ids: Vec<Id> = document.said(look.said).iter().copied().filter(|id| !away(id)).collect();
            if here.is_none() { ids.extend(gone.remove(&look.object).unwrap_or_default()); }
            rich.push(&was.text[range], Look { said: sets.id(document, ids), ..look });
        }
        (document.paragraphs[nth].rich, document.paragraphs[nth].origin) = (rich, None);
    }
    count
}

/// A place has no look.
pub fn sign(look: Look) -> Look { Look { object: look.object, said: look.said, ..Look::default() } }

/// Comments as a file can have them: over all words between the first and the last one, and one that has none a place.
pub fn mended(document: &mut Document) {
    if document.paragraphs.iter().all(|p| p.rich.runs.iter().all(|run| run.look.said == 0 && spot(document, run.look.object).is_none())) { return; }
    // Those that have words, and where each of the others is first met.
    let (mut words, mut first, mut spots): (BTreeSet<Id>, BTreeMap<Id, (usize, usize)>, BTreeMap<Id, (usize, usize)>) = (BTreeSet::new(), BTreeMap::new(), BTreeMap::new());
    for (nth, paragraph) in document.paragraphs.iter().enumerate() {
        for (range, look) in paragraph.rich.spans() {
            let own = spot(document, look.object);
            if let Some(own) = own { spots.entry(own).or_insert((nth, range.start)); }
            for id in document.said(look.said) { if own.is_none() { words.insert(*id); } first.entry(*id).or_insert((nth, range.start)); }
        }
    }
    let known = |id: &Id| document.comments.contains_key(id);
    let wrong: Vec<Id> = spots.keys().copied().filter(|id| !known(id) || words.contains(id)).collect();
    for id in &wrong { spots.remove(id); }
    let new: Vec<(Id, (usize, usize))> = first.into_iter().filter(|(id, _)| known(id) && !words.contains(id) && !spots.contains_key(id)).collect();
    // Places that are of no comment, or stand twice, go; comments without words get one.
    let mut at: BTreeMap<usize, Vec<(usize, Id)>> = BTreeMap::new();
    for (id, (nth, place)) in new { at.entry(nth).or_default().push((place, id)); }
    for nth in 0..document.paragraphs.len() {
        let more = at.remove(&nth);
        let stray = |document: &Document, at: usize, object: Id| spot(document, object).is_some_and(|id| spots.get(&id) != Some(&(nth, at)));
        let rich = &document.paragraphs[nth].rich;
        if more.is_none() && !rich.spans().any(|(range, look)| stray(document, range.start, look.object) || spot(document, look.object).is_some() && (range.len() > SPOT || look != sign(look))) { continue; }
        let mut rich = core::mem::take(&mut document.paragraphs[nth].rich);
        if let Some(mut more) = more { more.sort_unstable(); rich = said_spots(document, &rich, &more); }
        let mut kept = Rich::default();
        let mut met = BTreeSet::new();
        for (range, look) in rich.spans() {
            match spot(document, look.object) { Some(id) => if document.comments.contains_key(&id) && !words.contains(&id) && spots.get(&id).is_none_or(|(there, _)| *there == nth) && met.insert(id) { kept.push(&rich.text[range.start..range.start + SPOT], sign(look)); }, None => kept.push(&rich.text[range], look) }
        }
        (document.paragraphs[nth].rich, document.paragraphs[nth].origin) = (kept, None);
    }
    let mut sets = Sets::of(document);
    // A place has the comment it is of.
    for nth in 0..document.paragraphs.len() {
        let bare: Vec<(Range<usize>, Id)> = document.paragraphs[nth].rich.spans().filter_map(|(range, look)| spot(document, look.object).filter(|id| !document.said(look.said).contains(id)).map(|id| (range, id))).collect();
        for (range, id) in bare { let mut rich = core::mem::take(&mut document.paragraphs[nth].rich); dressed(document, &mut sets, &mut rich, range, |ids| ids.push(id)); document.paragraphs[nth].rich = rich; }
    }
    // One whose words are only the places of others is a place as well, and no more than that.
    let mut all = standing(document);
    let mut there: BTreeMap<Id, Place> = BTreeMap::new();
    for (paragraph, p) in document.paragraphs.iter().enumerate() { for (range, look) in p.rich.spans() { if let Some(id) = spot(document, look.object) { there.insert(id, Place { paragraph, at: range.start }); } } }
    for (id, extent) in &mut all { if let Some(&from) = there.get(id) { *extent = Extent { from, to: Place { at: from.at + SPOT, ..from } }; } }
    for paragraph in &mut document.paragraphs { if paragraph.rich.runs.iter().any(|run| run.look.said != 0) { let len = paragraph.rich.text.len(); paragraph.rich.dress(0..len, |look| look.said = 0); } }
    lay(document, &all);
}
// Places put in with what the words after them have.
fn said_spots(document: &mut Document, rich: &Rich, spots: &[(usize, Id)]) -> Rich {
    let looks: Vec<Id> = spots.iter().map(|(at, _)| rich.look(*at).said).collect();
    let mut out = spotted(document, rich, spots);
    let mut sets = Sets::of(document);
    for (nth, ((at, id), said)) in spots.iter().zip(looks).enumerate() {
        let mut ids = document.said(said).to_vec();
        ids.push(*id);
        let said = sets.id(document, ids);
        out.dress(at + nth * SPOT..at + (nth + 1) * SPOT, |look| look.said = said);
    }
    out
}

/// How a file has a remark: by which name, and its marks where its words begin, where they end, and beside their end; one that
/// is empty is not there. What stands after `\0` in a mark are words that are not the file's.
pub struct Signs { pub name: String, pub marks: [String; 3] }

/// The marks of the comments are put into a document that is to be written. A paragraph of the file stays the file's if it has
/// the marks it had. `signs`: how a comment is had, remark by remark; `true`: it is a place. `bears`: which of the marks hold
/// the words, and are written as those are now.
pub fn marked(document: &mut Document, bears: [bool; 3], mut signs: impl FnMut(Id, &Comment, bool) -> Vec<Signs>) {
    let all = standing(document);
    if all.is_empty() && document.source.marks.is_empty() { return; }
    let marks = core::mem::take(&mut document.source.marks);
    let mut there: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (nth, p) in document.paragraphs.iter().enumerate() { if let Some(origin) = p.origin { there.insert((origin.block(), origin.nth()), nth); } }
    let mut own: BTreeMap<(Id, &str), Vec<usize>> = BTreeMap::new();
    for (nth, mark) in marks.iter().enumerate() { own.entry((mark.comment, &mark.name)).or_default().push(nth); }
    // What is put into each paragraph: where, in which order there, and the look the file gave it.
    type Put = ((usize, u8, usize, usize), String, Option<Look>);
    let mut put: BTreeMap<usize, Vec<Put>> = BTreeMap::new();
    let mut order = 0;
    for (id, Extent { from, to }) in &all {
        let place = spot(document, document.paragraphs[from.paragraph].rich.look(from.at).object) == Some(*id);
        let comment = &document.comments[id];
        let at = |place: &Place| document.paragraphs[place.paragraph].origin.map(|origin| (origin, place.at));
        let holds = document.source.stood.get(id).is_some_and(|stood| [at(from), at(to)] == [Some(stood[0]), Some(stood[1])]);
        let all = signs(*id, comment, place);
        let more = all.iter().zip(&comment.said).any(|(one, remark)| remark.name.is_empty() || one.name != remark.name);
        // The file's last mark at the end of these words: LibreOffice has answers in the order of their ends.
        let mut last = None;
        for (one, remark) in all.into_iter().zip(&comment.said) {
            let known = own.get(&(*id, one.name.as_str())).map_or(&[][..], |own| own);
            // One that is answered now may need marks it did without.
            let enough = !more || known.len() >= one.marks.iter().filter(|text| !text.is_empty()).count();
            // An answer the file has no mark for stays without.
            if holds && known.is_empty() && !remark.file.is_empty() && one.name == remark.name { continue; }
            if holds && enough && !remark.name.is_empty() && one.name == remark.name && known.iter().all(|&nth| there.contains_key(&(marks[nth].origin.block(), marks[nth].origin.nth()))) {
                for &nth in known {
                    let mark = &marks[nth];
                    let own = if let Some(Thing::Kept(kept)) = document.get(mark.look.object) { kept.file.clone() } else { String::new() };
                    let text = if bears[mark.turn as usize] { one.marks[mark.turn as usize].clone() } else { own };
                    put.entry(there[&(mark.origin.block(), mark.origin.nth())]).or_default().push(((mark.at, 1, nth, 0), text, Some(mark.look)));
                    if mark.turn != Turn::Begins && mark.at == to.at && there[&(mark.origin.block(), mark.origin.nth())] == to.paragraph { last = last.max(Some(nth)); }
                }
                continue;
            }
            for (turn, text) in one.marks.into_iter().enumerate().filter(|(turn, text)| !text.is_empty() && !(place && bears[2] && *turn == 0)) {
                order += 1;
                let (place, class, after) = match last { _ if turn == 0 || place => (from, 2, 0), Some(last) => (to, 1, last), None => (to, 0, 0) };
                put.entry(place.paragraph).or_default().push(((place.at, class, after, order), text, None));
            }
        }
    }
    let mut was: BTreeMap<usize, Vec<(usize, &str)>> = BTreeMap::new();
    for mark in &marks { if let (Some(&nth), Some(Thing::Kept(kept))) = (there.get(&(mark.origin.block(), mark.origin.nth())), document.get(mark.look.object)) { was.entry(nth).or_default().push((mark.at, &kept.file)); } }
    let mut other: Vec<usize> = Vec::new();
    for (nth, put) in &mut put { put.sort_by_key(|one| one.0); if was.remove(nth).is_none_or(|was| !was.into_iter().eq(put.iter().map(|one| (one.0.0, one.1.split('\0').next().unwrap_or(""))))) { other.push(*nth); } }
    other.extend(was.into_keys());
    for nth in other { document.paragraphs[nth].origin = None; }
    for nth in 0..document.paragraphs.len() {
        let put = put.remove(&nth);
        if put.is_none() && document.paragraphs[nth].rich.runs.iter().all(|run| run.look.said == 0 && spot(document, run.look.object).is_none()) { continue; }
        let rich = core::mem::take(&mut document.paragraphs[nth].rich);
        document.paragraphs[nth].rich = with_marks(document, &rich, put.unwrap_or_default().into_iter().map(|(key, text, look)| (key.0, text, look)).collect());
    }
}

/// A text with the marks at their places, and without what only a document here has.
fn with_marks(document: &mut Document, rich: &Rich, marks: Vec<(usize, String, Option<Look>)>) -> Rich {
    let (mut out, mut marks) = (Rich::default(), marks.into_iter().peekable());
    // Those that wait for the look of the words after them.
    let mut waiting: Vec<(String, Option<Look>)> = Vec::new();
    let mut before = None;
    let put = |document: &mut Document, out: &mut Rich, waiting: &mut Vec<(String, Option<Look>)>, before: Option<Look>, after: Option<Look>| for (text, look) in waiting.drain(..) {
        let look = match look {
            Some(look) if matches!(document.get(look.object), Some(Thing::Kept(kept)) if text.split('\0').next() == Some(kept.file.as_str())) => look,
            look => { let (file, words) = text.split_once('\0').unwrap_or((&text, "")); let object = document.thing(Thing::Kept(Kept { what: COMMENT.into(), words: words.into(), file: file.into(), stands: Stands::Mark, drawn: None })); Look { object, ..look.unwrap_or_else(|| common(before, after)) } }
        };
        out.push(OBJECT.encode_utf8(&mut [0; 4]), Look { said: 0, ..look });
    };
    for (range, look) in rich.spans() {
        let own = spot(document, look.object).is_some();
        let mut at = range.start;
        while let Some((place, text, given)) = marks.next_if(|(place, ..)| *place < range.end) {
            if place > at && !own { put(document, &mut out, &mut waiting, before, Some(look)); out.push(&rich.text[at..place], Look { said: 0, ..look }); before = Some(look); at = place; }
            waiting.push((text, given));
        }
        if own { continue; }
        put(document, &mut out, &mut waiting, before, Some(look));
        out.push(&rich.text[at..range.end], Look { said: 0, ..look });
        before = Some(look);
    }
    waiting.extend(marks.map(|(_, text, look)| (text, look)));
    put(document, &mut out, &mut waiting, before, None);
    out
}
/// What the words before a mark and after it have in common.
fn common(before: Option<Look>, after: Option<Look>) -> Look {
    let (Some(a), Some(b)) = (before, after) else { return Look::default() };
    let same = |a: Id, b: Id| if a == b { a } else { 0 };
    Look { marks: a.marks & b.marks & !CODE, colour: a.colour.filter(|_| a.colour == b.colour), behind: a.behind.filter(|_| a.behind == b.behind), font: a.font.filter(|_| a.font == b.font), size: a.size.filter(|_| a.size == b.size), apart: a.apart.filter(|_| a.apart == b.apart), link: same(a.link, b.link), face: same(a.face, b.face), ..Look::default() }
}

/// The words of a remark as every file can say them: lines, without what no text has.
pub fn tidy(words: &str) -> String {
    let bare = |c: char| !matches!(c, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}');
    if !words.contains(|c: char| !bare(c) || matches!(c, '\r' | '\u{2028}' | '\u{2029}' | OBJECT)) { return words.into(); }
    words.replace("\r\n", "\n").chars().filter(|c| bare(*c)).map(|c| match c { '\r' | '\u{2028}' | '\u{2029}' => '\n', OBJECT => '\u{FFFD}', c => c }).collect()
}

/// A date as remarks have it: `2026-12-26T10:00:00`, of whatever a file says of it.
pub fn date(text: &str) -> String {
    let shape = "0000-00-00T00:00:00";
    let right = |text: &str| text.len() == shape.len() && text.bytes().zip(shape.bytes()).all(|(a, b)| if b == b'0' { a.is_ascii_digit() } else { a == b });
    // LibreOffice writes one of noughts for none.
    text.trim().get(..shape.len()).filter(|text| right(text) && !text.starts_with("0000-00")).map_or(String::new(), String::from)
}

// --- Markdown ---

// Where the braces of a mark begin: they are its end.
pub fn braces(file: &str) -> Option<(attributes::Mark, usize)> { file.match_indices("]{").find_map(|(at, _)| attributes::mark(&file[at + 1..]).filter(|(_, used)| at + 1 + used == file.len()).map(|(mark, _)| (mark, at + 1))) }

/// The comments of a text of our own format, whose marks are Pandoc's.
pub fn from_markdown(document: &mut Document) {
    let mut told = Vec::new();
    let mut signs: BTreeMap<Id, (String, Turn)> = BTreeMap::new();
    for (nth, thing) in document.things.iter().enumerate() {
        let Thing::Kept(kept) = thing else { continue };
        let Some((mark, _)) = braces(&kept.file).filter(|_| kept.what == COMMENT) else { continue };
        let id = nth as Id + 1;
        // One without a name has no end.
        let name = if mark.id.is_empty() { format!("\0{id}") } else { mark.id };
        signs.insert(id, (name.clone(), if mark.ends { Turn::Ends } else { Turn::Begins }));
        if !mark.ends { told.push(Told { parent: mark.parent, done: mark.done, remark: Remark { who: mark.author, when: date(&mark.date), words: kept.words.clone(), name, file: kept.file.clone() } }); }
    }
    gathered(document, told, |id, _| signs.get(&id).cloned());
}

/// The names of the remarks of a file: those it has stay, the others get the next numbers. `ours`: it is a file of the same kind.
pub fn numbered(document: &Document, ours: bool, taken: impl Iterator<Item = u32>) -> BTreeMap<Id, Vec<String>> {
    let all = standing(document);
    let own = |remark: &Remark| if ours { remark.name.parse::<u32>().ok().filter(|n| n.to_string() == remark.name) } else { None };
    let mut last = all.iter().flat_map(|(id, _)| document.comments[id].said.iter().filter_map(own)).chain(taken).filter(|&n| n < u32::MAX / 2).max().unwrap_or(0);
    let mut met = BTreeSet::new();
    all.iter().map(|(id, _)| (*id, document.comments[id].said.iter().map(|remark| match own(remark).filter(|&n| n < u32::MAX / 2 && met.insert(n)) { Some(n) => n.to_string(), None => { last += 1; last.to_string() } }).collect())).collect()
}

/// The marks of the comments put into a document that is to be written as Markdown, `source`: with the file it was read from,
/// whose paragraphs stay as they are where they have the marks they had. A mark is the file's own one, or only its braces.
pub fn into_markdown(document: &mut Document, wanted: &mut Document) {
    let ours = document.source.format == Format::Markdown;
    if !ours { (document.source.marks, document.source.stood) = (Vec::new(), BTreeMap::new()); }
    let names = numbered(document, ours, document.source.marks.iter().filter_map(|mark| mark.name.parse().ok()).collect::<Vec<_>>().into_iter());
    let signs = |id: Id, comment: &Comment, _: bool| -> Vec<Signs> {
        let names = &names[&id];
        comment.said.iter().zip(names).enumerate().map(|(nth, (remark, name))| {
            let mark = attributes::Mark { ends: false, id: name.clone(), author: remark.who.clone(), date: remark.when.clone(), parent: if nth > 0 { names[0].clone() } else { String::new() }, done: nth == 0 && comment.done };
            // The file's own words with their looks stay, if they were not changed.
            let old = braces(&remark.file).filter(|_| ours && *name == remark.name);
            let begins = match old {
                Some((old, _)) if (&old.parent, old.done) == (&mark.parent, mark.done) => remark.file.clone(),
                Some((_, at)) => format!("{}{}", &remark.file[..at], attributes::marking(&mark)),
                None => attributes::marking(&mark),
            } + "\0" + &remark.words;
            Signs { name: name.clone(), marks: [begins, format!("[]{}", attributes::marking(&attributes::Mark { ends: true, id: name.clone(), ..attributes::Mark::default() })), String::new()] }
        }).collect()
    };
    marked(document, [true, false, false], signs);
    marked(wanted, [true, false, false], signs);
    for (paragraph, was) in wanted.paragraphs.iter_mut().zip(&document.paragraphs) { paragraph.origin = was.origin; }
}

// --- Editing ---

impl Document {
    /// The number of a set of comments, as looks have it.
    pub fn say(&mut self, ids: Vec<Id>) -> Id { Sets::of(self).id(self, ids) }
    /// The comments that go on over a place: both the words before it and those after it have them.
    pub fn around(&self, place: Place) -> Vec<Id> {
        if self.comments.is_empty() { return Vec::new(); }
        let here = &self.paragraphs[place.paragraph];
        let whole = |p: &&Paragraph| open(p) && !p.text().is_empty();
        let before = if place.at > 0 { here.rich.look(crate::editing::before(here.text(), place.at)).said } else { self.paragraphs[..place.paragraph].iter().rev().find(whole).and_then(|p| p.rich.runs.last()).map_or(0, |run| run.look.said) };
        let after = if place.at < here.text().len() { here.rich.look(place.at).said } else { self.paragraphs[place.paragraph + 1..].iter().find(whole).and_then(|p| p.rich.runs.first()).map_or(0, |run| run.look.said) };
        if before == 0 || after == 0 { return Vec::new(); }
        let after = self.said(after);
        self.said(before).iter().copied().filter(|id| after.contains(id) && self.comments.contains_key(id)).collect()
    }
    /// The same text with more comments on all of it.
    pub(crate) fn said_too(&mut self, rich: &mut Rich, more: &[Id]) {
        if more.is_empty() { return; }
        let (mut sets, len) = (Sets::of(self), rich.text.len());
        dressed(self, &mut sets, rich, 0..len, |ids| ids.extend(more));
    }
}

impl Editor {
    /// The comments at the cursor, the shortest first.
    pub fn comments_here(&self) -> Vec<Id> {
        let (Place { paragraph, at }, document) = (self.cursor(), &self.document);
        let rich = &document.paragraphs[paragraph].rich;
        let before = if at > 0 { rich.look(crate::editing::before(&rich.text, at)).said } else { 0 };
        let mut said: Vec<Id> = document.said(rich.look(at).said).iter().chain(document.said(before)).copied().filter(|id| document.comments.contains_key(id)).collect();
        said.sort_unstable();
        said.dedup();
        if said.len() < 2 { return said; }
        let long: BTreeMap<Id, (usize, usize)> = standing(document).into_iter().map(|(id, Extent { from, to })| (id, (to.paragraph - from.paragraph, if from.paragraph == to.paragraph { to.at - from.at } else { to.at }))).collect();
        said.sort_by_key(|id| long.get(id).copied());
        said
    }

    /// The words that a comment would be on: what is selected, or the word at the cursor; none: the place alone.
    pub fn to_comment(&self) -> Result<Option<Extent>, &'static str> {
        let (from, to) = self.selection().unwrap_or_else(|| self.word_at(self.cursor()));
        if self.document.paragraphs[from.paragraph..=to.paragraph].iter().any(|p| crate::ends::of(p).is_some()) { return Err("The heads and feet of pages take no comments"); }
        if self.selection().is_none() && !open(self.here()) { return Err("There is no place for a comment inside of this"); }
        // From the first letter to the last one.
        let mut ends: Option<Extent> = None;
        for paragraph in from.paragraph..=to.paragraph {
            let p = &self.document.paragraphs[paragraph];
            if !open(p) { continue; }
            let (start, end) = (if paragraph == from.paragraph { from.at } else { 0 }, if paragraph == to.paragraph { to.at } else { p.text().len() });
            for (at, c) in p.text()[start..end].char_indices().filter(|(_, c)| !c.is_whitespace()) {
                let (from, to) = (Place { paragraph, at: start + at }, Place { paragraph, at: start + at + c.len_utf8() });
                ends = Some(ends.map_or(Extent { from, to }, |ends| Extent { to, ..ends }));
            }
        }
        if ends.is_none() && !open(&self.document.paragraphs[from.paragraph]) { return Err("There is no place for a comment inside of this"); }
        if self.document.paragraphs[from.paragraph..=to.paragraph].iter().any(|p| p.rich.runs.iter().any(|run| self.document.said(run.look.said).len() >= LAYERS)) { return Err("There are too many comments here already"); }
        // A word, and not a sign beside the cursor.
        Ok(ends.filter(|ends| self.selection().is_some() || self.document.paragraphs[ends.from.paragraph].text()[ends.from.at..ends.to.at].contains(char::is_alphanumeric)))
    }
    /// A comment there.
    pub fn comment(&mut self, remark: Remark) -> Result<Id, &'static str> {
        let (ends, selected) = (self.to_comment()?, self.selected);
        let place = self.selection().map_or(selected.cursor, |(from, _)| from);
        let id = self.document.number();
        self.document.comments.insert(id, Comment { said: alloc::vec![remark], done: false });
        self.step(|editor| {
            let Some(Extent { from, to }) = ends else {
                let mut ids = editor.document.around(place);
                ids.push(id);
                let (object, said) = (editor.document.thing(Thing::Spot(id)), editor.document.say(ids));
                let (mut other, mut sign) = (editor.document.paragraphs[place.paragraph].clone(), Rich::default());
                sign.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, said, ..Look::default() });
                other.rich.replace(place.at..place.at, &sign);
                editor.lay(place.paragraph..place.paragraph + 1, alloc::vec![other]);
                editor.put_cursor(place.paragraph, place.at + SPOT);
                return Ok(());
            };
            let mut sets = Sets::of(&editor.document);
            let mut by = editor.document.paragraphs[from.paragraph..=to.paragraph].to_vec();
            for (nth, other) in by.iter_mut().enumerate().filter(|(_, p)| open(p)) {
                let range = if nth == 0 { from.at } else { 0 }..if from.paragraph + nth == to.paragraph { to.at } else { other.text().len() };
                dressed(&mut editor.document, &mut sets, &mut other.rich, range, |ids| ids.push(id));
            }
            editor.lay(from.paragraph..to.paragraph + 1, by);
            editor.selected = selected;
            Ok(())
        })?;
        Ok(id)
    }

    /// A comment is taken out, or all of them; how many were there.
    pub fn uncomment(&mut self, one: Option<Id>) -> usize {
        let all: Vec<(Id, Extent)> = standing(&self.document).into_iter().filter(|(id, _)| one.is_none_or(|one| one == *id)).collect();
        let (Some(first), Some(last)) = (all.iter().map(|(_, extent)| extent.from.paragraph).min(), all.iter().map(|(_, extent)| extent.to.paragraph).max()) else { return 0 };
        let _ = self.step(|editor| {
            let (mut sets, mut selected) = (Sets::of(&editor.document), editor.selected);
            for nth in first..=last {
                if editor.document.paragraphs[nth].rich.runs.iter().all(|run| run.look.said == 0) { continue; }
                let (mut other, mut rich) = (editor.document.paragraphs[nth].clone(), Rich::default());
                for (range, look) in other.rich.spans() {
                    if spot(&editor.document, look.object).is_none_or(|id| one.is_some_and(|one| one != id)) { rich.push(&other.rich.text[range], look); continue; }
                    for place in core::iter::once(&mut selected.cursor).chain(selected.anchor.as_mut()) { if place.paragraph == nth && place.at > rich.text.len() { place.at -= (place.at - rich.text.len()).min(range.len()); } }
                }
                let len = rich.text.len();
                dressed(&mut editor.document, &mut sets, &mut rich, 0..len, |ids| ids.retain(|id| one.is_some_and(|one| one != *id)));
                other.rich = rich;
                editor.lay(nth..nth + 1, alloc::vec![other]);
            }
            editor.selected = selected;
            Ok(())
        });
        all.len()
    }

    /// What is said in a comment changed, in a step of its own.
    pub fn retell(&mut self, id: Id, change: impl FnOnce(&mut Comment)) -> Done {
        let mut comment = self.document.comments.get(&id).cloned().ok_or("This comment is no longer there")?;
        change(&mut comment);
        self.step(|editor| { let selected = editor.selected; editor.tell(id, Some(comment)); editor.selected = selected; Ok(()) })
    }
    pub fn answer(&mut self, id: Id, remark: Remark) -> Done { self.retell(id, |comment| comment.said.push(remark)) }
    /// Other words for a remark; nothing takes an answer out.
    pub fn reword(&mut self, id: Id, nth: usize, words: &str, when: &str) -> Done {
        self.retell(id, |comment| {
            if words.is_empty() && nth > 0 && nth < comment.said.len() { comment.said.remove(nth); return; }
            if let Some(remark) = comment.said.get_mut(nth).filter(|remark| remark.words != words) { (remark.words, remark.when, remark.file) = (words.into(), when.into(), String::new()); }
        })
    }
    pub fn settle(&mut self, id: Id, done: bool) -> Done { self.retell(id, |comment| comment.done = done) }

    /// The comment after one, or after the cursor, or before it; past the last one the first comes again (`true`).
    pub fn comment_beside(&self, from: Option<Id>, back: bool) -> Option<(Id, Extent, bool)> {
        let (all, cursor) = (standing(&self.document), self.cursor());
        let at = from.and_then(|from| all.iter().position(|(id, extent)| *id == from && extent.from <= cursor && cursor <= extent.to));
        let next = match (at, back) {
            (Some(at), false) => Some(at + 1),
            (Some(at), true) => at.checked_sub(1),
            (None, false) => Some(all.partition_point(|(_, extent)| extent.from < cursor)),
            (None, true) => all.partition_point(|(_, extent)| extent.from < cursor).checked_sub(1),
        }.filter(|&nth| nth < all.len());
        let (id, extent) = match next { Some(nth) => all[nth], None => *(if back { all.last() } else { all.first() })? };
        Some((id, extent, next.is_none()))
    }
}
