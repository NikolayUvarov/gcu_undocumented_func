//! A document as an `.odt` or a `.docx` file can hold it, and what of it such a file has no place for. What is as its own file
//! has it stays so; the numbers of notes and of quotes side by side may change there too.
use super::contents::{listed, marked as placed, untitled, Lists};
use super::own::settled;
use super::xml::{closing, first};
use super::{boxed, narrowed, spaced, spoken, stands, unlooked};
use crate::comments::{self, date, gathered, marked, storied, tidy, Told};
use crate::containers::{mended, Numbers};
use crate::contents::Paged;
use crate::doc::*;
use crate::boxes::{allowed, Boxed};
use crate::pictures::Shows;
use crate::pose::Pose;
use crate::signs::{replaced, Part, Signs};
use crate::walls::{High, Stroke, NONE};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::Form;
use mind::package::{owned, said};

/// `document`: with its comments as marks among the words, and `told`: what the file says of them.
pub struct Fitted { pub document: Document, pub told: Vec<Told>, pub to: Format, pub left: Left, /** The blocks of its file that are as they were. */ pub intact: BTreeSet<usize>, /** Where the notes begin, and the paragraphs of each by the number of its thing. */ pub body: usize, pub notes: BTreeMap<Id, core::ops::Range<usize>>, /** So the boxes, which come before the notes, and how each stands and looks. */ pub boxes: BTreeMap<Id, core::ops::Range<usize>>, pub looks: BTreeMap<Id, Boxed>, /** What a `.docx` file says of its sections. */ pub sections: crate::docx::parts::Settled, /** The paragraphs of the heads and feet of pages after them, in the order of `ENDS`. */ pub ends: Vec<core::ops::Range<usize>>, /** Which places of the file its references lead to. */ pub refers: super::refers::Known, /** What the lists of contents have. */ pub lists: Lists, /** How wide pictures are to be, in hundredths of the text's width, where the file says only how large they are; and at which edge they stand. */ pub stands: BTreeMap<Id, Shows> }

/// Whether XML can say a character.
fn sayable(c: char) -> bool { !matches!(c, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}') }
pub fn clean(text: &str) -> String { text.chars().filter(|c| sayable(*c)).map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect() }
/// An address without what none has.
fn address(text: &str) -> String { let mut out = String::new(); for c in text.trim().chars().filter(|c| sayable(*c)) { match c { ' ' | '\n' | '\r' | '\t' => out.push_str("%20"), c => out.push(c) } } out }

/// Which note or box a paragraph stands in, if it does.
fn noted(paragraph: &Paragraph) -> Option<(usize, Id)> { paragraph.within.iter().enumerate().rev().find_map(|(at, frame)| frame.called().map(|id| (at, id))) }

/// The text of its own that a paragraph stands in: a note, a box, a head or a foot of pages.
fn story(paragraph: &Paragraph) -> Option<(bool, Id)> { crate::ends::of(paragraph).map(|end| (true, end.nth() as Id)).or_else(|| noted(paragraph).map(|(_, id)| (false, id))) }

/// The blocks of the file all of whose paragraphs are there as they were, one after another, and beside nothing new that
/// belongs to them.
fn intact(all: &[Paragraph], blocks: &[Block], to: Format) -> BTreeSet<usize> {
    // In a .docx file the items of a list are paragraphs beside others, and notes stand by themselves. The words of a box are of the
    // block that calls it, and so are those of notes elsewhere.
    let flat = to == Format::Docx;
    let noted = |p: &Paragraph| noted(p).filter(|(at, _)| !flat || matches!(p.within[*at], Frame::Box(_)));
    // The outermost list or table a paragraph is in, within its head or foot of pages.
    let outer = |p: &Paragraph| p.within.get(usize::from(crate::ends::of(p).is_some())).copied();
    // How many paragraphs of each block were met in their order.
    let mut met: BTreeMap<usize, usize> = BTreeMap::new();
    // Where the last paragraph of each note stood: another one between two of them parts its lists.
    let mut told: BTreeMap<Id, usize> = BTreeMap::new();
    let mut out = BTreeSet::new();
    for (at, paragraph) in all.iter().enumerate() {
        let Some((block, nth)) = paragraph.origin.map(|origin| (origin.block(), origin.nth())) else { continue };
        let count = met.entry(block).or_insert(0);
        let note = noted(paragraph).is_some();
        let whole = noted(paragraph).and_then(|(_, id)| told.insert(id, at)).is_none_or(|last| last + 1 == at);
        let along = nth == 0 || note && whole || at > 0 && all[at - 1].origin == Some(Origin::of(block, nth - 1));
        // Another item or cell beside it makes the block another one.
        let beside = |other: Option<&Paragraph>| other.is_some_and(|other| other.origin.is_none_or(|origin| origin.block() != block && !blocks.get(block.min(origin.block())).is_some_and(|block| block.joined)) && crate::ends::of(paragraph) == crate::ends::of(other) && matches!((outer(paragraph), outer(other)), (Some(a @ (Frame::Item(_) | Frame::Cell(_))), Some(b)) if a.akin(&b) && !(flat && matches!(a, Frame::Item(_)))));
        if *count != nth || !along || (!note && (beside(at.checked_sub(1).map(|at| &all[at])) || beside(all.get(at + 1)))) { *count = usize::MAX; } else { *count += 1; }
    }
    // Nor is a block one whose note has something new in it.
    let mut notes: BTreeMap<Id, Option<usize>> = BTreeMap::new();
    for paragraph in all { if let Some((_, id)) = noted(paragraph) {
        let of = paragraph.origin.map(|origin| origin.block());
        let first = *notes.entry(id).or_insert(of);
        if first != of { for block in [first, of].into_iter().flatten() { met.insert(block, usize::MAX); } }
    } }
    // An item that is in another one stands after words of that one, which may be gone.
    for (at, paragraph) in all.iter().enumerate().filter(|_| flat) {
        let common = at.checked_sub(1).map_or(0, |at| shared(&all[at].within, &paragraph.within));
        if let (Some(origin), true) = (paragraph.origin, paragraph.within[common..].windows(2).any(|pair| matches!(pair, [Frame::Item(_), Frame::Item(_)]))) { met.insert(origin.block(), usize::MAX); }
    }
    for (block, count) in met { if blocks.get(block).is_some_and(|of| of.paragraphs == count) { out.insert(block); } }
    // A block without paragraphs is none that could change.
    out
}

impl Fitted {
    /// The document as it is to be read again.
    pub fn wanted(&self) -> Document {
        let mut document = self.document.clone();
        match self.to { Format::Odt => crate::odt::remarks::gather(&mut document), _ => gathered(&mut document, self.told.clone(), |_, kept| crate::docx::remarks::sign(kept)) }
        document
    }
}

/// What is told of only once for each container.
#[derive(Default)]
struct Tells<'a> { to: Format, /** The document came from such a file. */ ours: bool, names: Option<&'a BTreeMap<Id, String>>, left: Left, met: BTreeSet<(&'static str, Id)>, stands: BTreeMap<Id, Shows>, looks: BTreeMap<Id, Boxed> }
impl Tells<'_> { fn once(&mut self, what: &'static str, id: Id) { if self.met.insert((what, id)) { leave(&mut self.left, what); } } }

/// `to`: the kind of file.
pub fn fitted(document: &Document, to: Format) -> Fitted { fitted_beside(document, to, &BTreeSet::new(), &BTreeMap::new(), &|_| {}, (&|_| None, &|_| Vec::new())) }
/// `taken`: the names of all comments the file has; `names`: those of the pictures it gets, by the things they are; `more`: puts
/// in what such a file needs beside; `lists`: down to which level a list of contents of the file has the headings, and the pages.
pub fn fitted_beside(document: &Document, to: Format, taken: &BTreeSet<String>, names: &BTreeMap<Id, String>, more: &dyn Fn(&mut Document), lists: (&dyn Fn(&str) -> Option<u8>, Paged)) -> Fitted {
    let ours = document.source.format == to;
    let mut told = Tells { to, ours, names: Some(names), ..Tells::default() };
    let mut other = Document { paragraphs: document.paragraphs.clone(), things: document.things.clone(), last: document.last, containers: document.containers.clone(), originals: document.originals.clone(), comments: document.comments.clone(), recording: document.recording, paper: document.paper, styles: document.styles, source: Source { headed: crate::ends::Headed { papers: document.source.headed.papers.clone(), ..Default::default() }, ..Source::default() }, ..Document::default() };
    more(&mut other);
    if !(to == Format::Docx && crate::docx::parts::there_is(&document.source)) { crate::ends::common(&mut other.paragraphs); }
    crate::contents::without(&mut other.paragraphs, &mut told.left);
    for _ in 0..match to { Format::Odt => super::captions::fit(&mut other, &crate::odt::captions::names, &crate::odt::captions::field), _ => super::captions::fit(&mut other, &crate::docx::captions::names, &crate::docx::captions::field) } { leave(&mut told.left, "captions whose numbers another program is to update"); }
    if !ours {
        other = other.loosened(false);
        for paragraph in &mut other.paragraphs { paragraph.origin = None; }
        places(&mut other, to);
    }
    // The pages are found once.
    let found: core::cell::OnceCell<Vec<Option<crate::ends::Folio>>> = core::cell::OnceCell::new();
    let paged = |document: &Document| found.get_or_init(|| lists.1(document)).clone();
    let lists = listed(document, &mut other, to, &mut told.left, lists.0, &paged);
    // A picture's width and where it stands are told beside it: what is read of a file's text alone has none.
    for (nth, thing) in other.things.iter_mut().enumerate() { if let Thing::Image { width, site, pose, .. } = thing { let own = (core::mem::take(width), core::mem::take(site), core::mem::take(pose)); if own != Shows::default() { told.stands.insert(nth as Id + 1, own); } } }
    for (nth, thing) in other.things.iter_mut().enumerate() { if let Thing::Box(one) = thing { let bare = Boxed::named(one.name.clone()); told.looks.insert(nth as Id + 1, core::mem::replace(one, bare)); } }
    // Only the file they were read from can say that words were moved.
    if to != Format::Docx || !ours { for thing in &mut other.things { if let Thing::Change(change) = thing { for hand in [&mut change.came, &mut change.gone].into_iter().flatten() { hand.moved = false; } } } }
    unnumbered(&mut other, &mut told.left);
    let said = remarks(document, &mut other, &mut told, taken);
    // What the file itself has without its end stays so while nobody changes it.
    let along = |pair: &[Option<(usize, usize)>]| matches!(pair, [Some(a), Some(b)] if a < b);
    // Among other margins a picture has another part of the text's width than its file says.
    let (first, things) = (crate::sheets::first(document), crate::sheets::things(document));
    let turned = |other: &Document, id: Id| ours && matches!(other.get(id), Some(Thing::Image { .. })) && other.originals.get(&id).is_some_and(|raw| document.source.paper_of(id, raw).text() != things.get(&id).unwrap_or(&first).text());
    // Small capitals are not seen any more in a kind that is in capitals now.
    let cased = |other: &Document, paragraph: &Paragraph| paragraph.rich.runs.iter().any(|run| run.look.marks & SMALL != 0) && other.styles.manner(paragraph).marks() & CAPITALS != 0;
    let intact = |other: &Document| {
        let mut all = intact(&other.paragraphs, &document.source.blocks, to);
        for paragraph in &other.paragraphs { if let Some(origin) = paragraph.origin { if cased(other, paragraph) || paragraph.rich.runs.iter().any(|run| turned(other, run.look.object)) { all.remove(&origin.block()); } } }
        all
    };
    let whole = ours && other.paragraphs.iter().all(|p| p.origin.is_some()) && other.paragraphs.iter().filter(|p| noted(p).is_none()).map(|p| p.origin.map(|origin| (origin.block(), origin.nth()))).collect::<Vec<_>>().windows(2).all(along) && intact(&other).len() == document.source.blocks.iter().filter(|block| block.paragraphs > 0).count();
    let untouched = whole && document.paper == document.source.paper && document.styles.numbers == document.source.styles.numbers;
    let refers = super::refers::fit(document, &mut other, to, untouched, &mut told.left, &paged);
    if to == Format::Docx && !whole { fields(&mut other, &mut told); sections(&mut other, &mut told); pages(&mut other); }
    let parted = if to == Format::Docx { crate::docx::parts::settle(document, &mut other) } else { Default::default() };
    if parted.flat { leave(&mut told.left, "sheets of other sizes, among sections that the file has in no order"); }
    let mut intact = if ours { intact(&other) } else { BTreeSet::new() };
    if to == Format::Odt { crate::odt::changes::linked(&document.source.blocks, other.paragraphs.iter().filter(|p| noted(p).is_none()), &mut intact); }
    let kept = |p: &Paragraph| p.origin.is_some_and(|origin| intact.contains(&origin.block()));
    if to == Format::Odt { sections(&mut other, &mut told); }
    // The boxes and the notes stand by themselves, after all else, and the heads and feet after them.
    let (mut body, mut notes): (Vec<Paragraph>, BTreeMap<Id, Vec<Paragraph>>) = (Vec::new(), BTreeMap::new());
    let mut ends: Vec<Vec<Paragraph>> = alloc::vec![Vec::new(); crate::ends::ENDS.len()];
    for mut paragraph in core::mem::take(&mut other.paragraphs) {
        if let Some(end) = crate::ends::of(&paragraph) {
            if kept(&paragraph) || { unnoted(&other, &mut paragraph, &mut told); worded(&mut other, &mut paragraph, &mut told) } { if end.nth() >= ends.len() { ends.resize(end.nth() + 1, Vec::new()); } ends[end.nth()].push(paragraph); }
            continue;
        }
        match noted(&paragraph) { Some((at, id)) => { paragraph.within.drain(..at); notes.entry(id).or_default().push(paragraph); } None => body.push(paragraph) }
    }
    let mut paragraphs = Vec::with_capacity(body.len());
    for mut paragraph in body {
        if !kept(&paragraph) { if !worded(&mut other, &mut paragraph, &mut told) { continue; } untitled(&other, &mut paragraph); }
        paragraph.own.size = paragraph.own.size.map(|size| sized(size, &mut told));
        paragraphs.push(paragraph);
    }
    if paragraphs.is_empty() { paragraphs.push(Paragraph::default()); }
    let mut apart = Apart { words: notes, ..Apart::default() };
    for paragraph in &mut paragraphs { referred(&mut other, paragraph, &mut apart, &mut told, &kept); }
    // In a .docx file the words of boxes are read after the text.
    if to == Format::Docx {
        let mut boxes = core::mem::take(&mut apart.boxes);
        for paragraph in boxes.iter_mut().flat_map(|(_, of)| of) { referred(&mut other, paragraph, &mut apart, &mut told, &kept); }
        apart.boxes = boxes;
        for (id, words) in &apart.boxes {
            let Some(own) = told.looks.get_mut(id) else { continue };
            // A box there is as high as its words or exactly so high; words may be higher than what is said, too.
            if matches!(own.walls.high, High::Least(least) if least > crate::boxes::high(&other, words, own)) { leave(&mut told.left, "least heights of boxes, which grow and shrink with their words there"); }
            if own.walls.lines.iter().all(|line| *line == own.walls.lines[0]) { continue; }
            own.walls.lines = [own.walls.lines.into_iter().reduce(Stroke::heavier).unwrap_or(NONE); 4];
            leave(&mut told.left, "lines of boxes that are not alike at all sides");
        }
    }
    for id in apart.words.keys() { leave(&mut told.left, if matches!(other.get(*id), Some(Thing::Box(_))) { "boxes that nothing calls" } else { "notes that nothing points to" }); }
    paragraphs = level(paragraphs, to, &mut told, &kept);
    for of in core::iter::once(&mut paragraphs).chain(apart.boxes.iter_mut().chain(&mut apart.notes).map(|(_, of)| of)).chain(&mut ends) {
        if of.iter().any(|p| p.within.iter().any(|frame| matches!(frame, Frame::Item(item) if item.signs != 0))) { listings(&mut other, of, to); }
    }
    let count = paragraphs.len();
    let [boxes, notes] = [apart.boxes, apart.notes].map(|all| {
        let mut stretches = BTreeMap::new();
        for (id, of) in all {
            let mut of = level(of, to, &mut told, &kept);
            stretches.insert(id, paragraphs.len()..paragraphs.len() + of.len());
            paragraphs.append(&mut of);
        }
        stretches
    });
    let ends: Vec<core::ops::Range<usize>> = ends.into_iter().map(|of| {
        let mut of = level(of, to, &mut told, &kept);
        let from = paragraphs.len();
        paragraphs.append(&mut of);
        from..paragraphs.len()
    }).collect();
    mended(&mut paragraphs, &mut other.last, &mut other.containers);
    if to == Format::Docx { settled(&other.styles, &mut paragraphs, &[], &|all, depth, apart| spaced(all, depth, apart)); }
    other.paragraphs = paragraphs;
    if to == Format::Odt { for range in core::iter::once(0..count).chain(boxes.values().cloned()).chain(notes.values().cloned()).chain(ends.iter().cloned()) { crate::odt::changes::fits(&mut other, range, &kept, &mut told.left); } crate::odt::changes::settle(&mut other); }
    Fitted { document: other, told: said, to, left: told.left, intact, refers, body: count, notes, boxes, looks: told.looks, sections: parted, ends, lists, stands: told.stands }
}

/// A heading in a list has none but the list's signs there.
fn unnumbered(other: &mut Document, left: &mut Left) {
    for at in 0..other.paragraphs.len() {
        let here = &other.paragraphs[at];
        if here.own.number.is_some() || !here.within.iter().any(|frame| matches!(frame, Frame::Item(_))) || !crate::headings::ranked(here).is_some_and(|level| other.styles.numbers[level].is_some()) { continue; }
        if crate::headings::stands(other, here) { leave(left, "numbers of headings in lists"); }
        other.paragraphs[at].own.number = Some(false);
    }
}

/// The comments become marks among the words, as the kind of file has them; what it is to say of each.
fn remarks(document: &Document, other: &mut Document, told: &mut Tells, taken: &BTreeSet<String>) -> Vec<Told> {
    let source = &document.source;
    let ours = source.format == told.to;
    if other.comments.is_empty() && !(ours && !source.marks.is_empty()) { return Vec::new(); }
    for remark in other.comments.values_mut().flat_map(|comment| &mut comment.said) {
        (remark.who, remark.when) = (tidy(&remark.who).replace(['\n', '\t'], " "), date(&remark.when));
        let words = tidy(&remark.words);
        if words != remark.words || !ours { (remark.words, remark.file) = (words, String::new()); }
        if !ours { remark.name.clear(); }
    }
    // LibreOffice opens no .docx file with a comment in a note.
    let own: BTreeSet<Id> = source.marks.iter().filter(|_| ours).map(|mark| mark.comment).collect();
    // And Word has none in the heads and feet of pages.
    let away = storied(other, |id| told.to == Format::Docx && !own.contains(&id));
    for (count, what) in away.into_iter().zip(["places of comments in notes and boxes: they stand at the signs of these", "comments in the heads and feet of pages"]) { for _ in 0..count { leave(&mut told.left, what); } }
    comments::mended(other);
    if ours { (other.source.marks, other.source.stood) = (source.marks.clone(), source.stood.clone()); }
    let said;
    if told.to == Format::Odt { said = crate::odt::remarks::put(other); } else {
        let names = crate::docx::remarks::naming(other, ours, taken);
        said = comments::telling(other, &names);
        marked(other, [false; 3], |id, _, place| crate::docx::remarks::signs(&names[&id], place));
    }
    (other.comments, other.source) = (BTreeMap::new(), Source::default());
    said
}

/// Where a section begins or ends without the other end of it, that goes.
fn sections(document: &mut Document, told: &mut Tells) {
    let mut open: Vec<usize> = Vec::new();
    let mut out: BTreeSet<usize> = BTreeSet::new();
    for (at, paragraph) in document.paragraphs.iter().enumerate() {
        while let Some(&last) = open.last() { let around = &document.paragraphs[last].within; if shared(around, &paragraph.within) < around.len() { out.insert(last); open.pop(); } else { break; } }
        let Some(kept) = document.alone(paragraph) else { continue };
        if kept.file.starts_with("</") {
            let fits = |last: usize| document.paragraphs[last].within.len() == paragraph.within.len() && (told.to != Format::Docx || document.alone(&document.paragraphs[last]).is_some_and(|other| closing(&other.file).split_inclusive('>').next().is_some_and(|end| kept.file.starts_with(end))));
            match open.last() { Some(&last) if fits(last) => { open.pop(); } _ => { out.insert(at); } }
        } else if opens(&kept.file) { open.push(at); }
    }
    out.extend(open);
    if out.is_empty() { return; }
    for _ in &out { leave(&mut told.left, "sections without one of their ends"); }
    let mut at = 0;
    document.paragraphs.retain(|_| { at += 1; !out.contains(&(at - 1)) });
    // A cell that had nothing else stays.
    let firsts = crate::tables::firsts(&document.paragraphs);
    document.paragraphs = crate::tables::filled(core::mem::take(&mut document.paragraphs), 0);
    crate::tables::narrowed(document, &firsts);
}

/// Whether this is the beginning of something whose end stands elsewhere.
fn opens(file: &str) -> bool { !closing(file).is_empty() }

/// Where a page ends after all words of a paragraph, and how the file has that.
pub fn ending(document: &Document, rich: &Rich) -> Option<(usize, Id)> {
    let mut at = rich.text.len();
    for run in rich.runs.iter().rev() {
        match document.get(run.look.object) {
            Some(Thing::Kept(kept)) if kept.what == "page break" => return Some((at - OBJECT.len_utf8(), run.look.object)),
            Some(Thing::Kept(kept)) if kept.stands == Stands::Mark => at -= run.len as usize,
            _ => return None,
        }
    }
    None
}
/// Where a page begins before all words of a paragraph.
pub fn beginning(document: &Document, rich: &Rich) -> Option<usize> {
    let mut at = 0;
    for run in &rich.runs {
        match document.get(run.look.object) {
            Some(Thing::Kept(kept)) if kept.what == "page break" => return Some(at),
            Some(Thing::Kept(kept)) if kept.stands == Stands::Mark => at += run.len as usize,
            _ => return None,
        }
    }
    None
}
/// Without the object at a place.
pub fn without(rich: &Rich, at: usize) -> Rich { let mut other = rich.part(0..at); other.append(&rich.part(at + OBJECT.len_utf8()..rich.text.len())); other }

/// Where no words stand in columns the end of one is that of a page.
pub fn uncolumned(document: &mut Document) {
    for thing in &mut document.things { if let Thing::Kept(kept) = thing { if kept.what == "column break" { kept.what = "page break".into(); } } }
    pages(document);
}
/// A page that ends with a paragraph begins with the next one.
fn pages(document: &mut Document) {
    let body: Vec<usize> = (0..document.paragraphs.len()).filter(|&at| story(&document.paragraphs[at]).is_none()).collect();
    for pair in body.windows(2) {
        let here = &document.paragraphs[pair[0]];
        if !here.within.is_empty() || matches!(here.kind, Kind::Kept | Kind::Code | Kind::Rule) || document.paragraphs[pair[1]].kind == Kind::Kept { continue; }
        let Some((at, _)) = ending(document, &here.rich) else { continue };
        let rich = without(&here.rich, at);
        (document.paragraphs[pair[0]].rich, document.paragraphs[pair[0]].origin) = (rich, None);
        let next = &mut document.paragraphs[pair[1]];
        if !next.page.on() { next.page = Opens::page(); }
        next.origin = None;
    }
    for at in body {
        let here = &document.paragraphs[at];
        if here.page.on() || here.within.iter().any(|frame| matches!(frame, Frame::Cell(_))) || ending(document, &here.rich).is_some() { continue; }
        let Some(from) = beginning(document, &here.rich) else { continue };
        let rich = without(&here.rich, from);
        let here = &mut document.paragraphs[at];
        (here.rich, here.page, here.origin) = (rich, Opens::page(), None);
    }
}

/// Where a field begins without its end, or ends without a beginning, that goes.
fn fields(document: &mut Document, told: &mut Tells) {
    // How many fields something kept begins and ends, in that order.
    let turns = |id: Id| match document.get(id) { Some(Thing::Kept(kept)) if kept.what == "field" && kept.stands == Stands::Mark => (kept.file.matches("\"begin\"").count(), kept.file.matches("\"end\"").count(), kept.file.contains("\"separate\"")), _ => (0, 0, false) };
    let mut open: Vec<Id> = Vec::new();
    let mut out: BTreeSet<Id> = BTreeSet::new();
    let mut within = None;
    for paragraph in &document.paragraphs {
        let here = story(paragraph);
        if here != within { out.extend(open.drain(..)); within = here; }
        for id in paragraph.rich.runs.iter().map(|run| run.look.object).filter(|id| *id != 0) {
            match turns(id) { (1, 0, _) => open.push(id), (0, 1, _) => if open.pop().is_none() { out.insert(id); }, (0, 0, true) if open.is_empty() => { out.insert(id); } _ => {} }
        }
    }
    out.extend(open);
    if out.is_empty() { return; }
    for paragraph in &mut document.paragraphs {
        if !paragraph.rich.runs.iter().any(|run| out.contains(&run.look.object)) { continue; }
        let mut rich = Rich::default();
        for (range, look) in paragraph.rich.spans() { if out.contains(&look.object) { leave(&mut told.left, "fields without one of their ends"); } else { rich.push(&paragraph.rich.text[range], look); } }
        (paragraph.rich, paragraph.origin) = (rich, None);
    }
}

/// A head or a foot of pages has no notes.
fn unnoted(document: &Document, paragraph: &mut Paragraph, told: &mut Tells) {
    if without_signs(document, paragraph, |thing| matches!(thing, Thing::Note(_))).next().is_some() { leave(&mut told.left, "notes in the heads and feet of pages"); }
}
/// The signs of some things go out of a paragraph; gives how each looked.
fn without_signs(document: &Document, paragraph: &mut Paragraph, goes: impl Fn(&Thing) -> bool) -> alloc::vec::IntoIter<Look> {
    let is = |look: &Look| document.get(look.object).is_some_and(&goes);
    if !paragraph.rich.runs.iter().any(|run| is(&run.look)) { return Vec::new().into_iter(); }
    let (mut rich, mut gone) = (Rich::default(), Vec::new());
    for (range, look) in paragraph.rich.spans() { if is(&look) { gone.extend(paragraph.rich.text[range].chars().map(|_| look)); } else { rich.push(&paragraph.rich.text[range], look); } }
    paragraph.rich = rich;
    gone.into_iter()
}

/// The name Word gives a place: 40 characters at most, of which the first is a letter.
fn named(slug: &str) -> String {
    let name: String = if slug.starts_with(char::is_alphabetic) { slug.into() } else { format!("p_{slug}") };
    if name.chars().count() <= 40 { return name; }
    let sum = slug.bytes().fold(0xcbf2_9ce4_8422_2325u64, |sum, b| (sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{}_{sum:016x}", name.chars().take(23).collect::<String>())
}

/// Headings that links in the document lead to get a place of that name.
fn places(document: &mut Document, to: Format) {
    let wanted: BTreeSet<String> = document.things.iter().filter_map(|thing| match thing { Thing::Link { to, .. } => to.strip_prefix('#').filter(|name| !name.is_empty()).map(String::from), _ => None }).collect();
    if wanted.is_empty() { return; }
    // Places the document has already, with what their numbers are.
    let (mut met, mut most) = (BTreeSet::new(), 0u32);
    for id in document.paragraphs.iter().flat_map(|p| &p.rich.runs).map(|run| run.look.object).filter(|id| *id != 0) {
        let Some(Thing::Kept(kept)) = document.get(id) else { continue };
        if kept.what != "place" { continue; }
        let Some(tag) = first(&kept.file) else { continue };
        met.insert(owned(&tag, "name"));
        most = most.max(said(&tag, "id").and_then(|id| id.parse::<u32>().ok()).unwrap_or(0));
    }
    for at in 0..document.paragraphs.len() {
        if !matches!(document.paragraphs[at].kind, Kind::Heading(_)) { continue; }
        let name = slug(&document.paragraphs[at].text().replace(OBJECT, ""));
        if !wanted.contains(&name) || !met.insert(name.clone()) { continue; }
        most = most.saturating_add(1);
        let place = if to == Format::Docx { named(&name) } else { name.clone() };
        // The links to it say the name it has there.
        if place != name { for thing in &mut document.things { if let Thing::Link { to, .. } = thing { if to.strip_prefix('#') == Some(&name) { *to = format!("#{place}"); } } } }
        placed(document, at, &place, most, to);
    }
}

/// A paragraph's words and what it is; false: nothing of it stays.
fn worded(document: &mut Document, paragraph: &mut Paragraph, told: &mut Tells) -> bool {
    match paragraph.kind {
        Kind::Matter => { leave(&mut told.left, "what the file says of itself at its beginning"); return false; }
        Kind::Html => { leave(&mut told.left, "blocks of HTML, which become a program's text"); paragraph.kind = Kind::Code; }
        Kind::Heading(level) => paragraph.kind = Kind::Heading(level.clamp(1, 6)),
        _ => {}
    }
    if !paragraph.info.is_empty() { paragraph.info.clear(); leave(&mut told.left, "the languages of programs' texts"); }
    match paragraph.kind {
        Kind::Rule => (paragraph.rich, paragraph.align, paragraph.end) = (Rich::default(), Align::Own, 0),
        Kind::Code => {
            let text: String = paragraph.rich.text.chars().filter(|c| sayable(*c) && *c != OBJECT && *c != '\r').map(|c| if c == HARD { '\n' } else { c }).collect();
            (paragraph.rich, paragraph.align, paragraph.end) = (Rich::plain(&text), Align::Own, 0);
        }
        _ => if document.alone(paragraph).is_none() {
            // Small capitals are not seen where the kind has all in capitals.
            let kind = document.styles.manner(paragraph).marks() & CAPITALS;
            paragraph.rich = rich(document, &paragraph.rich, kind, told);
            if told.to == Format::Docx && paragraph.within.iter().any(|frame| frame.cages()) {
                let at = paragraph.rich.text.len().saturating_sub(OBJECT.len_utf8());
                if paragraph.rich.runs.last().is_some_and(|run| matches!(document.get(run.look.object), Some(Thing::Kept(kept)) if kept.what == "section")) { paragraph.rich = without(&paragraph.rich, at); leave(&mut told.left, "sections that end in tables or notes"); }
            }
        } else { paragraph.end = 0; },
    }
    let boxed = |thing: &Thing| matches!(thing, Thing::Box(_));
    if !allowed(&paragraph.within) && without_signs(document, paragraph, boxed).next().is_some() { leave(&mut told.left, "boxes called in notes, in other boxes, or in the heads and feet of pages"); }
    // One among the words of a title would be no list to its program.
    if told.to == Format::Docx && matches!(paragraph.kind, Kind::Contents(_)) && without_signs(document, paragraph, boxed).next().is_some() { leave(&mut told.left, "boxes called in the title of a list of contents"); }
    true
}

/// A size as such a file can say it.
fn sized(size: u16, told: &mut Tells) -> u16 {
    if told.to != Format::Docx || size % 10 == 0 { return size; }
    leave(&mut told.left, "sizes of letters finer than half a point");
    (size + 5) / 10 * 10
}

fn rich(document: &mut Document, from: &Rich, kind: Marks, told: &mut Tells) -> Rich {
    let docx = told.to == Format::Docx;
    let mut all: Vec<(char, Look)> = Vec::with_capacity(from.text.len());
    // Where a section ends is said of a paragraph, and once.
    let mut section = None;
    for (range, mut look) in from.spans() {
        for (one, other) in [(RAISED, LOWERED), (CAPITALS, SMALL)] { if (look.marks | kind) & (one | other) == one | other { look.marks &= !other; } }
        look.colour = look.colour.filter(|ink| *ink != [0; 3]);
        look.font = look.font.filter(|_| look.marks & CODE == 0);
        look.size = look.size.map(|size| sized(size, told));
        if let Some(Thing::Link { to, title }) = document.get(look.link) {
            let link = Thing::Link { to: if docx && !document.originals.contains_key(&look.link) { plain(&address(to)) } else { address(to) }, title: clean(title) };
            if document.get(look.link) != Some(&link) { look.link = like(document, link, None); }
        } else { look.link = 0; }
        for mut c in from.text[range].chars() {
            let mut look = look;
            if c != OBJECT { look.object = 0; } else {
                match document.get(look.object) {
                    None => { look.object = 0; c = '\u{FFFD}'; }
                    Some(Thing::Tag(_)) => { leave(&mut told.left, "tags of HTML"); continue; }
                    Some(Thing::Kept(kept)) if kept.stands == Stands::Block => { leave(&mut told.left, "what stood between paragraphs"); continue; }
                    Some(Thing::Image { from, words, .. }) if docx && from.trim().is_empty() => {
                        leave(&mut told.left, "pictures from nowhere, which become their words");
                        for c in clean(words).chars() { all.push((c, Look { object: 0, ..look })); }
                        continue;
                    }
                    Some(Thing::Image { from, words, title, .. }) => {
                        let name = told.names.and_then(|names| names.get(&look.object));
                        // A name that the file itself has stays as it is there, with its spaces.
                        let from = if let Some(name) = name { name.clone() } else if told.ours && document.originals.contains_key(&look.object) && from.chars().all(sayable) { from.clone() } else { address(from) };
                        let (mut words, mut title) = (clean(words), clean(title));
                        // Words of a picture that has only a title are that title there.
                        if docx && words.is_empty() { core::mem::swap(&mut words, &mut title); }
                        let image = Thing::Image { from: if docx && name.is_none() && !document.originals.contains_key(&look.object) { plain(&from) } else { from }, words, title, width: 0, site: None, pose: Pose::default() };
                        if document.get(look.object) != Some(&image) {
                            // One of another width or at another place is another one.
                            let stands = told.stands.get(&look.object).copied();
                            let same = like(document, image.clone(), Some(look.object));
                            look.object = if told.stands.get(&same).copied() == stands { same } else { own(document, image, look.object) };
                            if let Some(stands) = stands { told.stands.insert(look.object, stands); }
                        }
                    }
                    Some(Thing::Kept(kept)) if docx && kept.what == "section" => { if section.replace(look.object).is_some() { leave(&mut told.left, "sections that end where others do"); } continue; }
                    Some(Thing::Kept(kept)) if docx && unlooked(kept) => look = Look { object: look.object, link: look.link, face: look.face, change: look.change, ..Look::default() },
                    Some(Thing::Note(_)) if docx => look.marks &= !RAISED,
                    Some(Thing::Note(_) | Thing::Box(_) | Thing::Kept(_)) => {}
                    Some(Thing::Count(_) | Thing::Nth { .. } | Thing::Refer { .. }) => {}
                    Some(_) => { look.object = 0; c = '\u{FFFD}'; }
                }
            }
            if !sayable(c) { continue; }
            all.push((if c == '\r' { ' ' } else { c }, look));
        }
    }
    if let Some(object) = section { all.push((OBJECT, Look { object, ..Look::default() })); }
    // A soft end of a line is one space.
    let mut out = Rich::default();
    let mut bytes = [0; 4];
    let free = |c: Option<&(char, Look)>| c.is_none_or(|(c, _)| matches!(*c, ' ' | '\t' | SOFT | HARD));
    for (at, (c, look)) in all.iter().enumerate() {
        if *c != SOFT { out.push(c.encode_utf8(&mut bytes), *look); continue; }
        if !free(at.checked_sub(1).and_then(|at| all.get(at))) && !free(all[at + 1..].iter().find(|(c, _)| *c != SOFT)) { out.push(" ", *look); }
    }
    out
}

/// An address without what Word calls a damaged file.
fn plain(text: &str) -> String { let mut out = String::new(); for c in text.chars() { match c { '<' | '>' | '"' | '{' | '}' | '|' | '^' | '`' => { let _ = core::fmt::Write::write_fmt(&mut out, format_args!("%{:02X}", c as u32)); } c => out.push(c) } } out }

/// A thing in the place of another that no other place has.
fn own(document: &mut Document, thing: Thing, old: Id) -> Id {
    let id = document.thing(thing);
    if let Some(said) = document.originals.get(&old).cloned() { document.originals.insert(id, said); }
    id
}

/// A thing in the place of another, for which the file has the same.
fn like(document: &mut Document, thing: Thing, old: Option<Id>) -> Id {
    if let Some(at) = document.things.iter().rposition(|other| *other == thing) { return at as Id + 1; }
    let id = document.thing(thing);
    if let Some(said) = old.and_then(|old| document.originals.get(&old)).cloned() { document.originals.insert(id, said); }
    id
}

/// The words that stand by themselves: those of the notes and boxes that were not met yet, by the numbers of their things; what the
/// others are now; how many notes and boxes there are, and their words in the order in which they were met.
#[derive(Default)]
struct Apart { words: BTreeMap<Id, Vec<Paragraph>>, given: BTreeMap<Id, Id>, count: [usize; 2], notes: Vec<(Id, Vec<Paragraph>)>, boxes: Vec<(Id, Vec<Paragraph>)> }

/// The notes and the boxes a paragraph calls get their numbers as they are met, and their paragraphs their place.
fn referred(document: &mut Document, paragraph: &mut Paragraph, apart: &mut Apart, told: &mut Tells, kept: &impl Fn(&Paragraph) -> bool) {
    let calls = |document: &Document, look: &Look| document.get(look.object).is_some_and(Thing::calls);
    if !paragraph.rich.runs.iter().any(|run| calls(document, &run.look)) { return; }
    let mut rich = Rich::default();
    for (range, look) in paragraph.rich.spans() {
        if !calls(document, &look) { rich.push(&paragraph.rich.text[range], look); continue; }
        // One run may be two signs only if they are one.
        let mut signs: Vec<Look> = paragraph.rich.text[range].chars().rev().map(|_| look).collect();
        while let Some(look) = signs.pop() {
            let boxed = matches!(document.get(look.object), Some(Thing::Box(_)));
            if let Some(&id) = apart.given.get(&look.object) {
                if boxed { leave(&mut told.left, "second signs of one box"); continue; }
                leave(&mut told.left, "second signs of one note, which become its number");
                if let Some(Thing::Note(name)) = document.get(id) { let name = name.clone(); rich.push(&name, Look { marks: look.marks & !LOWERED | RAISED, object: 0, ..look }); }
                continue;
            }
            let count = &mut apart.count[usize::from(boxed)];
            *count += 1;
            let new = if boxed { Thing::Box(Boxed::named(format!("box-{count}"))) } else { Thing::Note(format!("{count}")) };
            let id = if document.get(look.object) == Some(&new) { look.object } else { own(document, new, look.object) };
            if let Some(own) = told.looks.get(&look.object).cloned() { told.looks.insert(id, own); }
            apart.given.insert(look.object, id);
            let frame = if boxed { Frame::Box(id) } else { Frame::Note(id) };
            let mut of = apart.words.remove(&look.object).unwrap_or_default();
            of.retain_mut(|p| kept(p) || worded(document, p, told));
            if of.is_empty() { of.push(Paragraph { within: alloc::vec![frame], ..Paragraph::default() }); }
            if boxed {
                // Office programs have no notes in boxes.
                let mut away: Vec<Look> = of.iter_mut().filter(|p| !kept(p)).flat_map(|p| without_signs(document, p, |thing| matches!(thing, Thing::Note(_)))).collect();
                for _ in &away { leave(&mut told.left, "notes in boxes, whose signs now stand beside the boxes"); }
                away.reverse();
                signs.append(&mut away);
            } else { within(document, &mut of, &mut apart.words, told, 0); }
            for p in &mut of { p.within[0] = frame; }
            if boxed && told.to == Format::Odt { for p in &mut of { referred(document, p, apart, told, kept); } }
            if boxed { apart.boxes.push((id, of)); } else { apart.notes.push((id, of)); }
            rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..look });
        }
    }
    paragraph.rich = rich;
}

/// A note in a note: its words stand after those of the one it is in.
fn within(document: &mut Document, of: &mut Vec<Paragraph>, notes: &mut BTreeMap<Id, Vec<Paragraph>>, told: &mut Tells, deep: usize) {
    let mut more = Vec::new();
    for paragraph in of.iter_mut() {
        if !paragraph.rich.runs.iter().any(|run| matches!(document.get(run.look.object), Some(Thing::Note(_)))) { continue; }
        let mut rich = Rich::default();
        for (range, look) in paragraph.rich.spans() {
            let Some(Thing::Note(name)) = document.get(look.object) else { rich.push(&paragraph.rich.text[range], look); continue };
            leave(&mut told.left, "notes in notes, which stand after those they are in");
            let sign = Look { marks: look.marks & !LOWERED | RAISED, object: 0, ..look };
            rich.push(name, sign);
            let mut words = Rich::plain("");
            words.push(name, Look { marks: RAISED, ..Look::default() });
            words.push(" ", Look::default());
            let mut inner = notes.remove(&look.object).unwrap_or_default();
            inner.retain_mut(|p| worded(document, p, told));
            if let Some(first) = inner.first_mut() { if first.raw() || first.kind == Kind::Rule { let within = first.within.clone(); inner.insert(0, Paragraph { rich: words, within, ..Paragraph::default() }); } else { words.append(&first.rich); first.rich = words; } }
            if deep < 8 { within(document, &mut inner, notes, told, deep + 1); }
            more.append(&mut inner);
        }
        paragraph.rich = rich;
        paragraph.origin = None;
    }
    of.append(&mut more);
}

/// Containers as they can stand in each other there, and what is said of cells and items. The notes' own one is the first.
fn level(mut paragraphs: Vec<Paragraph>, to: Format, told: &mut Tells, kept: &impl Fn(&Paragraph) -> bool) -> Vec<Paragraph> {
    // Items with words before a table that is taken out of them: what they have after it is no other item.
    let (mut begun, mut ended) = (BTreeSet::new(), BTreeSet::new());
    for paragraph in &mut paragraphs {
        if kept(paragraph) { begun.extend(paragraph.within.iter().filter_map(|frame| match frame { Frame::Item(item) => Some(item.item), _ => None })); continue; }
        if paragraph.within.is_empty() { continue; }
        let was = core::mem::take(&mut paragraph.within);
        let cell = was.iter().rposition(|frame| matches!(frame, Frame::Cell(_))).unwrap_or(0);
        for (at, frame) in was.iter().enumerate() { if let Frame::Item(item) = frame { if at >= cell { begun.insert(item.item); } else if begun.contains(&item.item) { ended.insert(item.item); } } }
        let note = to == Format::Odt && matches!(was[0], Frame::Note(_));
        let last = was.len() - 1;
        for (at, frame) in was.into_iter().enumerate() {
            let what = match frame {
                // LibreOffice leaves out a table in a note with all its words.
                Frame::Cell(cell) if note => Some(("tables in notes, which become their words", cell.table)),
                Frame::Item(item) if at < cell => Some(("tables in lists, which now stand between them", item.list)),
                Frame::Item(item) if ended.contains(&item.item) => continue,
                Frame::Item(_) if to == Format::Docx && paragraph.kind == Kind::Kept => continue,
                Frame::Quote(id) if at < last || paragraph.kind != Kind::Body => Some(("quotes around more than plain paragraphs", id)),
                _ => None,
            };
            match what { Some((what, id)) => told.once(what, id), None => paragraph.within.push(frame) }
        }
        if to == Format::Docx {
            // It has nine levels of lists.
            let mut levels = 0;
            paragraph.within.retain(|frame| match frame { Frame::Item(item) => { levels += 1; if levels > LEVELS { told.once("levels of lists after the ninth", item.list); } levels <= LEVELS } _ => true });
        }
    }
    paragraphs = if to == Format::Docx { signed(paragraphs, kept) } else { spoken_for(paragraphs, kept) };
    // Quoted paragraphs side by side are of one quote.
    for at in 1..paragraphs.len() {
        let (before, here) = paragraphs.split_at_mut(at);
        let (before, here) = (&before[at - 1], &mut here[0]);
        if let (Some(Frame::Quote(id)), Some(Frame::Quote(_))) = (before.within.last().copied(), here.within.last()) {
            let depth = here.within.len();
            if before.within.len() == depth && shared(&before.within, &here.within) >= depth - 1 { here.within[depth - 1] = Frame::Quote(id); }
        }
    }
    let deepest = paragraphs.iter().map(|p| p.within.len()).max().unwrap_or(0);
    for depth in (0..deepest).rev() {
        let mut at = 0;
        while at < paragraphs.len() {
            let Some(frame) = paragraphs[at].within.get(depth).copied() else { at += 1; continue };
            let end = at + paragraphs[at..].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.akin(&frame)) && shared(&p.within, &paragraphs[at].within) >= depth).count();
            let of = &mut paragraphs[at..end];
            if !of.iter().all(kept) {
                match frame { Frame::Item(_) => items(of, depth), Frame::Cell(_) => cells(of, depth, to, told), _ => {} }
            }
            at = end;
        }
    }
    paragraphs
}

/// What lists begin their items with, as a file can say it: no item is named that is not there or has no number, an `.odt` file has no
/// numbers between dashes, and there a list without numbers of its own says those around it as words.
fn listings(document: &mut Document, paragraphs: &mut [Paragraph], to: Format) {
    let numbers = (to == Format::Odt).then(|| Numbers::new(&Document { paragraphs: paragraphs.to_vec(), things: document.things.clone(), ..Document::default() }));
    for paragraph in paragraphs {
        // Those around in this cell: whether each has a number, and how that is written.
        let mut around: Vec<Option<(String, bool)>> = Vec::new();
        for frame in &mut paragraph.within {
            if frame.cages() { around.clear(); }
            let Frame::Item(item) = frame else { continue };
            let own = document.signs(item.signs).copied();
            let form = own.map_or(Form::Decimal, |own| own.form);
            if let Some(own) = own {
                let mut signs = own.only(|nth| around.get(nth).is_some_and(Option::is_some));
                if to == Format::Odt {
                    let dashed = |name: String| format!("- {name} -");
                    let text = replaced(signs.text.text(), |part| match part {
                        Part::Own => (form == Form::Dashes).then(|| dashed("%n".into())),
                        Part::Outer(nth) => around.get(nth).cloned().flatten().and_then(|(said, dashes)| if item.from.is_none() { Some(said) } else { dashes.then(|| dashed(format!("%{}", nth + 1))) }),
                    });
                    signs = Signs::new(&text, if form == Form::Dashes { Form::Decimal } else { form }).unwrap_or(signs);
                }
                if signs != own { item.signs = document.signed(Some(signs), item.from.is_some(), around.len()); }
            }
            around.push(item.from.map(|_| (numbers.as_ref().and_then(|numbers| numbers.of(item.item)).map_or(String::new(), |number| form.write(number)), form == Form::Dashes)));
        }
    }
}

/// How many levels of lists a `.docx` file has.
const LEVELS: usize = 9;

/// An item that begins with a list gets a paragraph without words: in an `.odt` file it would be there for the level alone, and
/// have no sign.
fn spoken_for(paragraphs: Vec<Paragraph>, kept: &impl Fn(&Paragraph) -> bool) -> Vec<Paragraph> {
    let mut all: Vec<Paragraph> = Vec::with_capacity(paragraphs.len());
    for mut paragraph in paragraphs {
        if !kept(&paragraph) {
            for depth in all.last().map_or(0, |before| shared(&before.within, &paragraph.within))..paragraph.within.len().saturating_sub(1) {
                if let [Frame::Item(_), Frame::Item(_)] = paragraph.within[depth..depth + 2] { all.push(Paragraph { within: paragraph.within[..=depth].to_vec(), page: core::mem::take(&mut paragraph.page), ..Paragraph::default() }); }
            }
        }
        all.push(paragraph);
    }
    all
}

/// Paragraphs that a `.docx` file has to have: one without words where an item, or a cell after a table, has none that can say
/// so, and between two tables, which would be one.
fn signed(paragraphs: Vec<Paragraph>, kept: &impl Fn(&Paragraph) -> bool) -> Vec<Paragraph> {
    let mut all: Vec<Paragraph> = Vec::with_capacity(paragraphs.len());
    let empty = |within: &[Frame]| Paragraph { within: within.to_vec(), ..Paragraph::default() };
    let cells = |p: &Paragraph| p.within.iter().rposition(|frame| matches!(frame, Frame::Cell(_)));
    let mut rest = paragraphs.into_iter().peekable();
    while let Some(mut paragraph) = rest.next() {
        let anew = !kept(&paragraph);
        let common = all.last().map_or(0, |before| shared(&before.within, &paragraph.within));
        // Two tables beside each other.
        if let (Some(Frame::Cell(old)), Some(Frame::Cell(new))) = (all.last().and_then(|before| before.within.get(common)), paragraph.within.get(common)) { if old.table != new.table && (anew || !all.last().is_some_and(kept)) { let within = paragraph.within[..common].to_vec(); all.push(empty(&within)); } }
        // An item's sign stands before words that are its own; a page begins with the first.
        for depth in common..paragraph.within.len() {
            if !matches!(paragraph.within[depth], Frame::Item(_)) { continue; }
            let own = paragraph.within.len() == depth + 1 || matches!(paragraph.within[depth + 1..], [Frame::Quote(_)]);
            if anew && !(own && matches!(paragraph.kind, Kind::Body | Kind::Code)) { all.push(Paragraph { page: core::mem::take(&mut paragraph.page), ..empty(&paragraph.within[..=depth]) }); }
        }
        // A cell ends with a paragraph of its own, and so does a box.
        let last = cells(&paragraph).filter(|&depth| depth > 0 && anew);
        let within = paragraph.within.clone();
        let alone = paragraph.kind == Kind::Kept;
        all.push(paragraph);
        let next = rest.peek();
        let goes = |depth: usize| next.is_some_and(|next| shared(&next.within, &within) > depth);
        if let Some(deepest) = last { for depth in (0..deepest).rev() { if matches!(within[depth], Frame::Cell(_) | Frame::Box(_)) && !goes(depth) { all.push(empty(&within[..=depth])); } } }
        if let Some(depth) = cells(all.last().unwrap_or(&Paragraph::default())).filter(|_| alone && anew) { if !goes(depth) { all.push(empty(&within[..=depth])); } }
    }
    all
}

fn items(of: &mut [Paragraph], depth: usize) {
    // A box stands before words.
    let mut at = 0;
    while at < of.len() {
        let frame = of[at].within[depth];
        let end = at + of[at..].iter().take_while(|p| p.within[depth].joins(&frame)).count();
        if !spoken(&of[at], depth) { for paragraph in &mut of[at..end] { if let Frame::Item(item) = &mut paragraph.within[depth] { item.ticked = None; } } }
        at = end;
    }
    boxed(of, depth);
    if !of.iter().any(|p| spoken(p, depth)) { for paragraph in of { if let Frame::Item(item) = &mut paragraph.within[depth] { item.loose = false; } } }
}

fn cells(of: &mut [Paragraph], depth: usize, to: Format, told: &mut Tells) {
    for paragraph in of.iter_mut() {
        let plain = stands(paragraph, depth);
        if let Frame::Cell(cell) = &mut paragraph.within[depth] { if plain && paragraph.align == Align::Own { paragraph.align = cell.align; } cell.align = Align::Own; }
    }
    narrowed(of, depth);
    let cell = |p: &Paragraph| match p.within[depth] { Frame::Cell(cell) => cell, _ => unreachable!() };
    let heads = heads(of.iter().map(cell));
    let mut at = 0;
    while at < of.len() {
        let here = cell(&of[at]);
        let end = at + of[at..].iter().take_while(|p| (cell(p).row, cell(p).column) == (here.row, here.column)).count();
        if here.head && here.row >= heads && (to == Format::Docx || !spoken(&of[at], depth)) {
            told.once(if to == Format::Docx { "heads of tables that are no rows at their top" } else { "heads of tables that are more than plain paragraphs" }, here.table);
            for paragraph in &mut of[at..end] { if let Frame::Cell(cell) = &mut paragraph.within[depth] { cell.head = false; } }
        }
        at = end;
    }
}
/// How many rows at the top of a table are its head whole.
pub fn heads(cells: impl Iterator<Item = Cell>) -> u32 {
    let (mut below, mut most) = (u32::MAX, 0);
    for cell in cells { if !cell.head { below = below.min(cell.row); } else { most = most.max(cell.row + 1); } }
    below.min(most)
}
