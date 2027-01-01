//! A document as its file can hold it (258-APP-0338): what no reader sees is made one way, so that a document written and
//! read again can be compared with itself.
use crate::changes::any;
use crate::comments::{mended, placed, sign, standing};
use crate::doc::*;
use crate::paper::Paper;
use crate::styles::{Says, Styles};
use crate::usual;
use crate::inline::{html_block, html_end, html_ends};
use alloc::vec::Vec;
use core::ops::Range;

/// Looks whose signs may not stand beside a space.
const FLANKED: Marks = STRONG | EMPHASIS | STRUCK;

/// What stands beside what within a container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort { Body, Heading, Code, Rule, Html, /** A list that may begin right after a paragraph's line. */ List, /** One that may not. */ Late, Quote, Table, Note }

/// A block among its siblings: its paragraphs, and what it is.
#[derive(Clone, Debug)]
pub struct Sibling { pub range: Range<usize>, pub sort: Sort, pub dressed: bool }

/// The blocks of a stretch of paragraphs that all stand in `depth` containers.
pub fn siblings(paragraphs: &[Paragraph], range: Range<usize>, depth: usize) -> Vec<Sibling> {
    let mut all = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let first = &paragraphs[at];
        let frame = first.within.get(depth);
        let end = frame.map_or(at + 1, |frame| at + paragraphs[at..range.end].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.akin(frame))).count());
        let sort = match frame {
            None => match first.kind { Kind::Body | Kind::Title | Kind::Caption | Kind::Contents(_) => Sort::Body, Kind::Heading(_) => Sort::Heading, Kind::Code => Sort::Code, Kind::Rule => Sort::Rule, Kind::Html | Kind::Matter | Kind::Kept => Sort::Html },
            Some(Frame::Quote(_)) => Sort::Quote,
            Some(Frame::Note(_) | Frame::Box(_) | Frame::End(_)) => Sort::Note,
            Some(Frame::Cell(_)) => Sort::Table,
            Some(Frame::Item(item)) => if item.from.is_none_or(|from| from == 1) && !(first.within.len() == depth + 1 && first.kind == Kind::Body && first.text().is_empty() && item.ticked.is_none()) { Sort::List } else { Sort::Late },
        };
        // What a paragraph is dressed in stands on a line before it, and that begins no block after a line of text.
        let dressed = frame.is_none_or(|frame| matches!(frame, Frame::Cell(_))) && (first.page.on() || matches!(frame, Some(Frame::Cell(cell)) if (cell.spread, cell.walls) != (0, 0)) || (frame.is_none() && (first.align != Align::Own || matches!(first.kind, Kind::Title | Kind::Caption | Kind::Contents(_)) || first.own != Says::default() || first.stops.is_some() || first.walls != 0 || !first.name.is_empty())));
        all.push(Sibling { range: at..end, sort, dressed });
        at = end;
    }
    all
}

/// Whether an empty line must stand between two blocks.
pub fn apart(a: &Sibling, b: &Sibling) -> bool {
    use Sort::*;
    if b.dressed { return !matches!(a.sort, Heading | Code | Rule); }
    match (a.sort, b.sort) {
        (Heading | Code | Rule, _) => false,
        (Body, Heading | Code | Rule | Quote | List) => false,
        (List | Late | Table, Heading | Code | Rule | Quote) => false,
        (Quote, Heading | Code | Rule | List | Late) => false,
        _ => true,
    }
}

/// The paragraphs of each item of a list, or of each cell of a table.
pub fn parts(paragraphs: &[Paragraph], range: Range<usize>, depth: usize) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let count = match paragraphs[at].within.get(depth) { Some(frame) => paragraphs[at..range.end].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.joins(frame))).count(), None => 1 };
        all.push(at..at + count);
        at += count;
    }
    all
}

/// Whether a table can be written with `|`: a head and rows below it, a line of text in every cell.
pub fn simple(document: &Document, paragraphs: &[Paragraph], range: Range<usize>, depth: usize) -> bool {
    let mut columns: Vec<Align> = Vec::new();
    let (mut row, mut column) = (0, 0);
    let walls = match paragraphs[range.start].within.get(depth) { Some(Frame::Cell(cell)) => cell.walls, _ => 0 };
    for (nth, paragraph) in paragraphs[range.clone()].iter().enumerate() {
        let Some(Frame::Cell(cell)) = paragraph.within.get(depth) else { return false };
        if paragraph.within.len() != depth + 1 || paragraph.kind != Kind::Body || paragraph.align != Align::Own || paragraph.own != Says::default() || !paragraph.name.is_empty() || paragraph.stops.is_some() || paragraph.walls != 0 || (paragraph.page.on() && nth > 0) || cell.across != 1 || cell.down != 1 || cell.head != (cell.row == 0) || (cell.walls != walls && document.walls(cell.walls) != document.walls(walls)) || cell.align == Align::Both { return false; }
        // Neither code nor a tag has a way to write `\` before `|` there.
        if paragraph.rich.spans().any(|(range, look)| (look.marks & CODE != 0 && paragraph.rich.text[range].contains("\\|")) || matches!(document.get(look.object), Some(Thing::Tag(tag)) if tag.contains("\\|"))) { return false; }
        if cell.row == 0 { if usize::from(cell.column) != columns.len() { return false; } columns.push(cell.align); column = columns.len(); continue; }
        if column == columns.len() { row += 1; column = 0; }
        if cell.row != row || usize::from(cell.column) != column || columns.get(column) != Some(&cell.align) { return false; }
        column += 1;
    }
    column == columns.len() && columns.len() <= 256 && paragraphs[range.start].within.len() > depth
}

/// Whether a document has what only a file of our own can say.
pub fn own(document: &Document) -> bool {
    let paragraphs = &document.paragraphs;
    if document.recording || document.paper != Paper::default() || document.styles != Styles::default() || !standing(document).is_empty() || any(document) { return true; }
    let posed = |id: Id| matches!(document.get(id), Some(Thing::Image { pose, .. }) if *pose != crate::pose::Pose::default());
    let looks = |rich: &Rich| rich.runs.iter().any(|run| run.look.marks & TOLD != 0 || dressed(&run.look) || posed(run.look.object) || matches!(document.get(run.look.object), Some(Thing::Image { width: 1.., .. } | Thing::Image { site: Some(_), .. } | Thing::Box(_) | Thing::Count(_) | Thing::Nth { .. } | Thing::Refer { .. })));
    paragraphs.iter().any(|p| matches!(p.kind, Kind::Title | Kind::Caption | Kind::Contents(_)) || crate::ends::of(p).is_some() || p.within.iter().any(|frame| matches!(frame, Frame::Cell(cell) if (cell.spread, cell.walls) != (0, 0)) || matches!(frame, Frame::Item(item) if item.signs != 0)) || !p.name.is_empty() || p.align != Align::Own || p.page.on() || p.own != Says::default() || p.stops.is_some() || p.walls != 0 || (!p.raw() && looks(&p.rich))) || !tables(document, paragraphs, 0..paragraphs.len(), 0)
}

fn tables(document: &Document, paragraphs: &[Paragraph], range: Range<usize>, depth: usize) -> bool {
    siblings(paragraphs, range, depth).iter().all(|block| match block.sort {
        Sort::Table => simple(document, paragraphs, block.range.clone(), depth),
        Sort::List | Sort::Late | Sort::Quote | Sort::Note => parts(paragraphs, block.range.clone(), depth).into_iter().all(|part| tables(document, paragraphs, part, depth + 1)),
        _ => true,
    })
}

/// Whether words have what is said of them in braces beside their marks.
fn dressed(look: &Look) -> bool { (look.colour, look.behind) != (None, None) || (look.font, look.size, look.apart) != (None, None, None) }

/// A paragraph's text so; `one`: it is written on one line.
fn rich(document: &Document, rich: &Rich, one: bool) -> Rich {
    let mut all: Vec<(char, Look)> = rich.spans().flat_map(|(range, look)| rich.text[range].chars().map(move |c| (c, look))).collect();
    for (c, look) in &mut all {
        if *c == '\r' || (*c == SOFT && (one || look.marks & CODE != 0)) { *c = ' '; }
        if look.object != 0 && (*c != OBJECT || document.get(look.object).is_none()) { look.object = 0; }
        if look.object != 0 { look.marks &= !CODE; }
        if let Some(Thing::Spot(_)) = document.get(look.object) { *look = sign(*look); }
        if !matches!(document.get(look.link), Some(Thing::Link { .. })) { look.link = 0; }
    }
    // A soft end of a line is one space, and stands alone.
    let mut kept: Vec<(char, Look)> = Vec::with_capacity(all.len());
    let space = |of: &(char, Look)| matches!(of.0, ' ' | '\t') && of.1.marks & CODE == 0;
    let mut nth = 0;
    while nth < all.len() {
        if all[nth].0 != SOFT { kept.push(all[nth]); nth += 1; continue; }
        while kept.last().is_some_and(space) { kept.pop(); }
        let look = all[nth].1;
        while nth < all.len() && (all[nth].0 == SOFT || space(&all[nth])) { nth += 1; }
        if kept.last().is_some_and(|last| last.0 != HARD) && all.get(nth).is_some_and(|next| next.0 != HARD) { kept.push((SOFT, look)); }
    }
    // Words in brackets at a paragraph's beginning with code that says `]:` would be a definition: a space before them too.
    if let Some((_, look)) = kept.first().filter(|_| !one) {
        let brackets = look.link != 0 || look.change != 0 || dressed(look) || look.marks & TOLD != 0;
        if brackets && kept.windows(2).any(|pair| pair[0].0 == ']' && pair[1].0 == ':' && pair[0].1.marks & CODE != 0) { kept.insert(0, (' ', Look::default())); }
    }
    // A tag that would make its line a block of HTML gets a space before it.
    let mut nth = 0;
    while nth < kept.len() && !one {
        if let (Some(Thing::Tag(tag)), true) = (document.get(kept[nth].1.object), nth == 0 || matches!(kept[nth - 1].0, SOFT | HARD)) {
            let alone = nth == 0 && kept.get(1).is_none_or(|next| next.0 == SOFT);
            if html_block(tag).is_some_and(|kind| kind < 7 || alone) { if nth > 0 && kept[nth - 1].0 == SOFT { kept[nth - 1].0 = ' '; } else { kept.insert(nth, (' ', Look::default())); nth += 1; } }
        }
        nth += 1;
    }
    // A space is strong, slanted or struck only between two that are.
    let free = |of: &(char, Look)| of.0.is_whitespace() && of.1.marks & CODE == 0;
    let mut nth = 0;
    while nth < kept.len() {
        if !free(&kept[nth]) { nth += 1; continue; }
        let end = nth + kept[nth..].iter().take_while(|of| free(of)).count();
        let marks = if nth == 0 || end == kept.len() { 0 } else { kept[nth - 1].1.marks & kept[end].1.marks & FLANKED };
        for of in &mut kept[nth..end] { of.1.marks = of.1.marks & !FLANKED | marks; }
        nth = end;
    }
    let mut whole = Rich::default();
    let mut bytes = [0; 4];
    for (c, look) in kept { whole.push(c.encode_utf8(&mut bytes), look); }
    whole
}

/// The document so.
pub fn settled(document: &Document) -> Document {
    let mut other = Document { paragraphs: document.paragraphs.clone(), things: document.things.clone(), last: document.last, comments: document.comments.clone(), ..Document::default() };
    crate::ends::common(&mut other.paragraphs);
    // Markdown has no place for another file's things.
    if document.things.iter().any(|thing| matches!(thing, Thing::Style(_) | Thing::Kept(_))) { other = other.loosened(false); }
    (other.recording, other.paper, other.styles) = (document.recording, document.paper, document.styles);
    if document.source.format != Format::Markdown {
        usual::plainer(&document.styles, &mut other.paragraphs);
        other.styles = usual::led(&document.styles, &mut other.paragraphs);
    }
    for paragraph in &mut other.paragraphs {
        // In a table, a note or a head of pages there is no list of contents.
        if matches!(paragraph.kind, Kind::Contents(_)) { paragraph.kind = crate::contents::levels(paragraph).map_or(Kind::Body, Kind::Contents); }
        usual::bare(&other.styles, paragraph);
    }
    other.own = document.own || own(&other);
    // There the name of a note may be that of a head or a foot of pages.
    if other.own {
        let notes = |other: &Document| other.things.iter().filter_map(|thing| match thing { Thing::Note(name) | Thing::Box(crate::boxes::Boxed { name, .. }) => Some(crate::inline::folded(name)), _ => None }).collect::<alloc::collections::BTreeSet<_>>();
        for nth in 0..other.things.len() {
            let Thing::Note(name) = &other.things[nth] else { continue };
            if crate::ends::End::named(name).is_none() { continue; }
            let there = notes(&other);
            let new = core::iter::once(alloc::format!("{name}-note")).chain((2..).map(|nth| alloc::format!("{name}-note-{nth}"))).find(|new| !there.contains(&crate::inline::folded(new)));
            if let Some(new) = new { other.things[nth] = Thing::Note(new); }
        }
    }
    // Nor to say that words were moved: they were put in, or taken out.
    for thing in &mut other.things { if let Thing::Change(change) = thing { for hand in [&mut change.came, &mut change.gone].into_iter().flatten() { hand.moved = false; } } }
    // An empty paragraph at the end, where one would go on typing, is not a part of the file.
    while !other.paragraphs.is_empty() { let last = crate::ends::last(&other.paragraphs); if other.paragraphs[last] != Paragraph::default() { break; } other.paragraphs.remove(last); }
    if other.paragraphs.iter().any(|p| crate::ends::of(p).is_some()) { crate::ends::bodied(&mut other.paragraphs); }
    let count = other.paragraphs.len();
    let said = standing(&other);
    let mut lines = alloc::vec![false; count];
    level(document, &mut other.paragraphs, 0..count, 0, &mut lines);
    for (paragraph, one) in other.paragraphs.iter_mut().zip(lines) {
        if let (Kind::Html, Some(kind @ 1..=5)) = (paragraph.kind, html_block(paragraph.text())) {
            // One that is not ended would take what stands after it.
            if !paragraph.text().split('\n').any(|line| html_ends(kind, line)) { let end = html_end(kind, paragraph.text()); paragraph.rich.push(&end, Look::default()); }
        }
        if paragraph.raw() || matches!(paragraph.kind, Kind::Rule | Kind::Kept) { paragraph.end = 0; }
        if paragraph.raw() { continue; }
        let one = one || matches!(paragraph.kind, Kind::Heading(_));
        paragraph.rich = if paragraph.kind == Kind::Rule { Rich::default() } else { rich(document, &paragraph.rich, one) };
        for run in paragraph.rich.runs.iter().filter(|run| one && run.look.object != 0) { if let Some(Thing::Tag(tag)) = other.things.get_mut(run.look.object as usize - 1) { *tag = tag.replace('\n', " "); } }
        if paragraph.kind != Kind::Code { paragraph.info.clear(); }
    }
    // A paragraph may have no words now, and a list that begins with such a one stands apart.
    level(document, &mut other.paragraphs, 0..count, 0, &mut alloc::vec![false; count]);
    placed(&mut other, &said);
    mended(&mut other);
    crate::refers::followed(&mut other);
    other
}

fn level(document: &Document, paragraphs: &mut [Paragraph], range: Range<usize>, depth: usize, lines: &mut [bool]) {
    for block in siblings(paragraphs, range, depth) {
        match block.sort {
            Sort::Table if simple(document, paragraphs, block.range.clone(), depth) => lines[block.range].fill(true),
            Sort::Table | Sort::Quote | Sort::Note => for part in parts(paragraphs, block.range, depth) { level(document, paragraphs, part, depth + 1, lines); },
            Sort::List | Sort::Late => {
                let items = parts(paragraphs, block.range.clone(), depth);
                for item in &items { level(document, paragraphs, item.clone(), depth + 1, lines); }
                let inside: Vec<Vec<Sibling>> = items.iter().map(|item| siblings(paragraphs, item.clone(), depth + 1)).collect();
                // A list is loose where something must stand apart in it, and cannot be where nothing stands beside another.
                let must = inside.iter().any(|blocks| blocks.windows(2).any(|pair| apart(&pair[0], &pair[1])));
                let may = items.len() > 1 || inside.iter().any(|blocks| blocks.len() > 1);
                for (item, blocks) in items.iter().zip(&inside) {
                    let ticks = blocks.first().is_some_and(|first| first.sort == Sort::Body);
                    for paragraph in &mut paragraphs[item.clone()] { if let Some(Frame::Item(item)) = paragraph.within.get_mut(depth) { item.loose = must || (may && item.loose); if !ticks { item.ticked = None; } } }
                }
            }
            _ => {}
        }
    }
}
