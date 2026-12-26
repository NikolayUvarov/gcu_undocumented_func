//! A document as an `.odt` file can hold it, and what of it such a file has no place for. What is as its own file has it stays
//! so; the numbers of notes and of quotes side by side may change there too.
use super::{boxed, narrowed, spoken, stands};
use crate::containers::mended;
use crate::doc::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Fitted { pub document: Document, pub left: Left, /** The blocks of its file that are as they were. */ pub intact: BTreeSet<usize>, /** Where the notes begin, and the paragraphs of each by the number of its thing. */ pub body: usize, pub notes: BTreeMap<Id, core::ops::Range<usize>> }

/// Whether XML can say a character.
fn sayable(c: char) -> bool { !matches!(c, '\0'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}') }
fn clean(text: &str) -> String { text.chars().filter(|c| sayable(*c)).map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect() }
/// An address without what none has.
fn address(text: &str) -> String { let mut out = String::new(); for c in text.trim().chars().filter(|c| sayable(*c)) { match c { ' ' | '\n' | '\r' | '\t' => out.push_str("%20"), c => out.push(c) } } out }

/// Which note a paragraph stands in, if it does.
fn noted(paragraph: &Paragraph) -> Option<(usize, Id)> { paragraph.within.iter().enumerate().rev().find_map(|(at, frame)| if let Frame::Note(id) = frame { Some((at, *id)) } else { None }) }

/// The blocks of the file all of whose paragraphs are there as they were, one after another, and beside nothing new that
/// belongs to them.
fn intact(document: &Document) -> BTreeSet<usize> {
    let (blocks, all) = (&document.source.blocks, &document.paragraphs);
    // How many paragraphs of each block were met in their order.
    let mut met: BTreeMap<usize, usize> = BTreeMap::new();
    let mut out = BTreeSet::new();
    for (at, paragraph) in all.iter().enumerate() {
        let Some(Origin { block, nth }) = paragraph.origin else { continue };
        let count = met.entry(block).or_insert(0);
        let note = noted(paragraph).is_some();
        let along = nth == 0 || note || at > 0 && all[at - 1].origin == Some(Origin { block, nth: nth - 1 });
        // Another item or cell beside it makes the block another one.
        let beside = |other: Option<&Paragraph>| other.is_some_and(|other| other.origin.is_none_or(|origin| origin.block != block) && matches!((paragraph.within.first(), other.within.first()), (Some(a @ (Frame::Item(_) | Frame::Cell(_))), Some(b)) if a.akin(b)));
        if *count != nth || !along || (!note && (beside(at.checked_sub(1).map(|at| &all[at])) || beside(all.get(at + 1)))) { *count = usize::MAX; } else { *count += 1; }
    }
    // Nor is a block one whose note has something new in it.
    let mut notes: BTreeMap<Id, Option<usize>> = BTreeMap::new();
    for paragraph in all { if let Some((_, id)) = noted(paragraph) {
        let of = paragraph.origin.map(|origin| origin.block);
        let first = *notes.entry(id).or_insert(of);
        if first != of { for block in [first, of].into_iter().flatten() { met.insert(block, usize::MAX); } }
    } }
    for (block, count) in met { if blocks.get(block).is_some_and(|of| of.paragraphs == count) { out.insert(block); } }
    // A block without paragraphs is none that could change.
    out
}

/// What is told of only once for each container.
#[derive(Default)]
struct Told { left: Left, met: BTreeSet<(&'static str, Id)> }
impl Told { fn once(&mut self, what: &'static str, id: Id) { if self.met.insert((what, id)) { leave(&mut self.left, what); } } }

pub fn fitted(document: &Document) -> Fitted {
    let mut told = Told::default();
    let ours = document.source.format == Format::Odt;
    let mut other = Document { paragraphs: document.paragraphs.clone(), things: document.things.clone(), last: document.last, containers: document.containers.clone(), originals: document.originals.clone(), ..Document::default() };
    if !ours {
        other = other.loosened(false);
        for paragraph in &mut other.paragraphs { paragraph.origin = None; }
    }
    let intact = if ours { intact(document) } else { BTreeSet::new() };
    let kept = |p: &Paragraph| p.origin.is_some_and(|origin| intact.contains(&origin.block));
    sections(&mut other, &mut told);
    if !ours { places(&mut other); }
    // The notes stand by themselves, after all else.
    let (mut body, mut notes): (Vec<Paragraph>, BTreeMap<Id, Vec<Paragraph>>) = (Vec::new(), BTreeMap::new());
    for mut paragraph in core::mem::take(&mut other.paragraphs) {
        match noted(&paragraph) { Some((at, id)) => { paragraph.within.drain(..at); notes.entry(id).or_default().push(paragraph); } None => body.push(paragraph) }
    }
    let mut paragraphs = Vec::with_capacity(body.len());
    for mut paragraph in body {
        if !kept(&paragraph) && !worded(&mut other, &mut paragraph, &mut told) { continue; }
        paragraphs.push(paragraph);
    }
    if paragraphs.is_empty() { paragraphs.push(Paragraph::default()); }
    let (mut all, mut stretches) = (Vec::new(), BTreeMap::new());
    let mut given: BTreeMap<Id, Id> = BTreeMap::new();
    for paragraph in &mut paragraphs { referred(&mut other, paragraph, &mut notes, &mut given, &mut all, &mut told, &kept); }
    for _ in 0..notes.len() { leave(&mut told.left, "notes that nothing points to"); }
    let count = paragraphs.len();
    level(&mut paragraphs, &mut told, &kept);
    for (id, mut of) in all {
        level(&mut of, &mut told, &kept);
        stretches.insert(id, paragraphs.len()..paragraphs.len() + of.len());
        paragraphs.append(&mut of);
    }
    mended(&mut paragraphs, &mut other.last, &mut other.containers);
    other.paragraphs = paragraphs;
    Fitted { document: other, left: told.left, intact, body: count, notes: stretches }
}

/// Where a section begins or ends without the other end of it, that goes.
fn sections(document: &mut Document, told: &mut Told) {
    let mut open: Vec<usize> = Vec::new();
    let mut out: BTreeSet<usize> = BTreeSet::new();
    for (at, paragraph) in document.paragraphs.iter().enumerate() {
        while let Some(&last) = open.last() { let around = &document.paragraphs[last].within; if shared(around, &paragraph.within) < around.len() { out.insert(last); open.pop(); } else { break; } }
        let Some(kept) = document.alone(paragraph) else { continue };
        if kept.file.starts_with("</") {
            match open.last() { Some(&last) if document.paragraphs[last].within.len() == paragraph.within.len() => { open.pop(); } _ => { out.insert(at); } }
        } else if kept.file.starts_with("<text:section") && !kept.file.ends_with("/>") && !kept.file.contains("</text:section") { open.push(at); }
    }
    out.extend(open);
    if out.is_empty() { return; }
    for _ in &out { leave(&mut told.left, "sections without one of their ends"); }
    let mut at = 0;
    document.paragraphs.retain(|_| { at += 1; !out.contains(&(at - 1)) });
}

/// Headings that links in the document lead to get a place of that name.
fn places(document: &mut Document) {
    let wanted: BTreeSet<String> = document.things.iter().filter_map(|thing| match thing { Thing::Link { to, .. } => to.strip_prefix('#').filter(|name| !name.is_empty()).map(String::from), _ => None }).collect();
    if wanted.is_empty() { return; }
    let mut met = BTreeSet::new();
    for at in 0..document.paragraphs.len() {
        if !matches!(document.paragraphs[at].kind, Kind::Heading(_)) { continue; }
        let name = slug(&document.paragraphs[at].text().replace(OBJECT, ""));
        if !wanted.contains(&name) || !met.insert(name.clone()) { continue; }
        let object = document.thing(Thing::Kept(Kept { what: "place".into(), words: String::new(), file: format!("<text:bookmark text:name=\"{}\"/>", super::package::escaped(&name)), stands: Stands::Mark }));
        let mut rich = Rich::default();
        rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..Look::default() });
        rich.append(&document.paragraphs[at].rich);
        document.paragraphs[at].rich = rich;
    }
}

/// A paragraph's words and what it is; false: nothing of it stays.
fn worded(document: &mut Document, paragraph: &mut Paragraph, told: &mut Told) -> bool {
    match paragraph.kind {
        Kind::Matter => { leave(&mut told.left, "what the file says of itself at its beginning"); return false; }
        Kind::Html => { leave(&mut told.left, "blocks of HTML, which become a program's text"); paragraph.kind = Kind::Code; }
        Kind::Heading(level) => paragraph.kind = Kind::Heading(level.clamp(1, 6)),
        _ => {}
    }
    if !paragraph.info.is_empty() { paragraph.info.clear(); leave(&mut told.left, "the languages of programs' texts"); }
    match paragraph.kind {
        Kind::Rule => (paragraph.rich, paragraph.align) = (Rich::default(), Align::Own),
        Kind::Code => {
            let text: String = paragraph.rich.text.chars().filter(|c| sayable(*c) && *c != OBJECT && *c != '\r').map(|c| if c == HARD { '\n' } else { c }).collect();
            (paragraph.rich, paragraph.align) = (Rich::plain(&text), Align::Own);
        }
        _ => if document.alone(paragraph).is_none() { paragraph.rich = rich(document, &paragraph.rich, told); },
    }
    true
}

fn rich(document: &mut Document, from: &Rich, told: &mut Told) -> Rich {
    let mut all: Vec<(char, Look)> = Vec::with_capacity(from.text.len());
    for (range, mut look) in from.spans() {
        if look.marks & (RAISED | LOWERED) == RAISED | LOWERED { look.marks &= !LOWERED; }
        look.colour = look.colour.filter(|ink| *ink != [0; 3]);
        if let Some(Thing::Link { to, title }) = document.get(look.link) {
            let link = Thing::Link { to: address(to), title: clean(title) };
            if document.get(look.link) != Some(&link) { look.link = like(document, link, None); }
        } else { look.link = 0; }
        for mut c in from.text[range].chars() {
            let mut look = look;
            if c != OBJECT { look.object = 0; } else {
                match document.get(look.object) {
                    None => { look.object = 0; c = '\u{FFFD}'; }
                    Some(Thing::Tag(_)) => { leave(&mut told.left, "tags of HTML"); continue; }
                    Some(Thing::Kept(kept)) if kept.stands == Stands::Block => { leave(&mut told.left, "what stood between paragraphs"); continue; }
                    Some(Thing::Image { from, words, title, width }) => {
                        let image = Thing::Image { from: address(from), words: clean(words), title: clean(title), width: *width };
                        if document.get(look.object) != Some(&image) { look.object = like(document, image, Some(look.object)); }
                    }
                    Some(Thing::Note(_) | Thing::Kept(_)) => {}
                    Some(_) => { look.object = 0; c = '\u{FFFD}'; }
                }
            }
            if !sayable(c) { continue; }
            all.push((if c == '\r' { ' ' } else { c }, look));
        }
    }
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

/// A thing in the place of another, for which the file has the same.
fn like(document: &mut Document, thing: Thing, old: Option<Id>) -> Id {
    if let Some(at) = document.things.iter().rposition(|other| *other == thing) { return at as Id + 1; }
    let id = document.thing(thing);
    if let Some(said) = old.and_then(|old| document.originals.get(&old)).cloned() { document.originals.insert(id, said); }
    id
}

/// The notes a paragraph refers to get their numbers as they are met, and their paragraphs their place.
fn referred(document: &mut Document, paragraph: &mut Paragraph, notes: &mut BTreeMap<Id, Vec<Paragraph>>, given: &mut BTreeMap<Id, Id>, all: &mut Vec<(Id, Vec<Paragraph>)>, told: &mut Told, kept: &impl Fn(&Paragraph) -> bool) {
    if !paragraph.rich.runs.iter().any(|run| matches!(document.get(run.look.object), Some(Thing::Note(_)))) { return; }
    let mut rich = Rich::default();
    for (range, look) in paragraph.rich.spans() {
        if !matches!(document.get(look.object), Some(Thing::Note(_))) { rich.push(&paragraph.rich.text[range], look); continue; }
        // One run may be two notes' signs only if they are one.
        for _ in paragraph.rich.text[range].chars() {
            if let Some(&id) = given.get(&look.object) {
                leave(&mut told.left, "second signs of one note, which become its number");
                if let Some(Thing::Note(name)) = document.get(id) { let name = name.clone(); rich.push(&name, Look { marks: look.marks & !LOWERED | RAISED, object: 0, ..look }); }
                continue;
            }
            let name = format!("{}", given.len() + 1);
            let id = if document.get(look.object) == Some(&Thing::Note(name.clone())) { look.object } else {
                let id = document.thing(Thing::Note(name));
                if let Some(said) = document.originals.get(&look.object).cloned() { document.originals.insert(id, said); }
                id
            };
            given.insert(look.object, id);
            let mut of = notes.remove(&look.object).unwrap_or_default();
            of.retain_mut(|p| kept(p) || worded(document, p, told));
            if of.is_empty() { of.push(Paragraph { within: alloc::vec![Frame::Note(id)], ..Paragraph::default() }); }
            within(document, &mut of, notes, told, 0);
            for p in &mut of { p.within[0] = Frame::Note(id); }
            all.push((id, of));
            rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..look });
        }
    }
    paragraph.rich = rich;
}

/// A note in a note: its words stand after those of the one it is in.
fn within(document: &mut Document, of: &mut Vec<Paragraph>, notes: &mut BTreeMap<Id, Vec<Paragraph>>, told: &mut Told, deep: usize) {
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
fn level(paragraphs: &mut [Paragraph], told: &mut Told, kept: &impl Fn(&Paragraph) -> bool) {
    for paragraph in paragraphs.iter_mut().filter(|p| !kept(p)) {
        if paragraph.within.is_empty() { continue; }
        let was = core::mem::take(&mut paragraph.within);
        let cell = was.iter().rposition(|frame| matches!(frame, Frame::Cell(_))).unwrap_or(0);
        let note = matches!(was[0], Frame::Note(_));
        let last = was.len() - 1;
        for (at, frame) in was.into_iter().enumerate() {
            let what = match frame {
                // LibreOffice leaves out a table in a note with all its words.
                Frame::Cell(cell) if note => Some(("tables in notes, which become their words", cell.table)),
                Frame::Item(item) if at < cell => Some(("tables in lists, which now stand between them", item.list)),
                Frame::Quote(id) if at < last || paragraph.kind != Kind::Body => Some(("quotes around more than plain paragraphs", id)),
                _ => None,
            };
            match what { Some((what, id)) => told.once(what, id), None => paragraph.within.push(frame) }
        }
    }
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
                match frame { Frame::Item(_) => items(of, depth), Frame::Cell(_) => cells(of, depth, told), _ => {} }
            }
            at = end;
        }
    }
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

fn cells(of: &mut [Paragraph], depth: usize, told: &mut Told) {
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
        if here.head && here.row >= heads && !spoken(&of[at], depth) {
            told.once("heads of tables that are more than plain paragraphs", here.table);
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
