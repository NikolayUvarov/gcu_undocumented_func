//! A document written as an OpenDocument text: the blocks nobody changed are the file's own, byte for byte, and the others are
//! written anew with the styles they have there. What was written is read again and compared; a block that says something
//! else then is written with less of the file's own.
use super::blank::{self, SPACES};
use super::{boxes, captions, cells as walled, refers};
use super::contents::{self, Piece};
use super::package::packed;
use super::ends::{defined, homed, homely, parts, unsigned, Plan, SIGN};
use super::layouts::{laid, Masters, EDGES};
use super::looks::{self, restyled, FONTS};
use super::ranks::{self, outlined, sayable, Ranks};
use super::styles::{bare, NUMBERS, inches, standard, Counts, Dress, Family, Level, Parts, Styles, CLOSE, LISTED, MASTER};
use crate::office::own::Stood;
use super::remarks::gather;
use super::changes::{fits, folded, linked, named as names_in, regions, settle, stands_there, Folded, Taken};
use super::{placed, reading, spread};
use crate::boxes::Boxed;
use crate::changes::{any, caged, CHANGE};
use crate::comments::COMMENT;
use crate::containers::Numbers;
use crate::contents::Paged;
use crate::doc::*;
use crate::office::xml::{added, attributes, escape, escaped, find, first, put, readdressed, spaced, text as written, usual, value, Attributes};
use crate::office::captions::had;
use crate::headings::{plain, ranked, LEVELS};
use crate::office::ranks::UNCOUNTED;
use crate::office::{fitted_beside, heads, spoken, Fitted, Has, Says, Written, BOXES, LARGEST, LONG, REFERRED, UNSTYLED};
use crate::office::looks::{same, used, Book, Look as Shown, Names, Puts, Stands};
use crate::office::own::{close, foretold, led, single, Ground, Grounds, Lacks, Place};
use crate::paper::Paper;
use crate::pose::Pose;
use crate::site::{self, Across, Down, Site, Wrap};
use crate::signs::{self, Signs};
use crate::stops::{self, Lead, Side, Stop, Stops};
use crate::styles::{allowed, points, sort, BODY, CAPTION, CODE as CODES, HEADING, QUOTE, TITLE};
use crate::styles::Says as Stand;
use crate::tables::guessed;
use crate::usual;
use crate::pictures::{Heads, Load, Pictures, Shows, Sizes, ROOMLESS};
use crate::walls::{self, Walls};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::OnceCell;
use core::fmt::Write;
use core::ops::Range;
use mind::numbers::Form;
use mind::package::Files;
use mind::xml::{Event, Reader};

/// How a block is written: as the file has it, anew with its styles, or with styles that say all themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way { Raw, Kept, Strict }

#[derive(Clone)]
pub struct Group { pub range: Range<usize>, pub block: usize, pub way: Way }

/// How often it is tried with one block written otherwise, before all are.
const TRIES: usize = 6;

/// `load`: gives the pictures beside the document, which go into the file; `pages`: on which page each heading is.
pub fn write(document: &Document, when: Option<((u32, u32, u32), u32)>, load: Load, pages: Paged) -> Result<Written, &'static str> {
    // The outline of the file counts the headings as long as it says what the document does, else a new one.
    let anew = document.source.format != Format::Odt || document.source.package.is_empty() || plain(&document.styles.numbers) != plain(&document.source.styles.numbers);
    crate::office::ranks::twice(anew, |anew| counting(document, when, load, pages, anew))
}
fn counting(document: &Document, when: Option<((u32, u32, u32), u32)>, load: Load, pages: Paged, anew: bool) -> Result<Written, &'static str> {
    let ours = document.source.format == Format::Odt && !document.source.package.is_empty();
    let old = if ours { Some(Files::open(&document.source.package, LARGEST, "the file it was read from is damaged")?) } else { None };
    let (content, mut named) = match &old {
        Some(old) => (document.source.text.as_str(), old.read("styles.xml")?.and_then(|bytes| String::from_utf8(bytes).ok()).map(|text| usual(text, &SPACES)).unwrap_or_else(|| blank::STYLES.into())),
        None => (blank::CONTENT, blank::STYLES.into()),
    };
    let settings = match &old { Some(old) => old.read("settings.xml")?.and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or_default(), None => String::new() };
    let stood = named.clone();
    let paper = if ours { document.source.paper } else { Paper::default() };
    // The content itself, and the names of the styles that are only there.
    let parts = parts(content);
    let (main, others) = (&content[parts.main.clone()], defined(&content[parts.main.clone()]));
    let manifest = old.as_ref().map(|old| old.read("META-INF/manifest.xml")).transpose()?.flatten().and_then(|bytes| String::from_utf8(bytes).ok()).unwrap_or_default();
    let there: BTreeSet<String> = old.iter().flat_map(|old| old.archive.entries()).map(|entry| entry.name.into()).collect();
    let pictures = Pictures::of(document, Format::Odt, "Pictures/", &there, &|id, from| document.originals.get(&id).is_some_and(|raw| matches!(reading::image(raw, &|name| there.contains(name)), Some(Thing::Image { from: old, .. }) if old == from)), load);
    if !pictures.fits() { return Err(ROOMLESS); }
    let mut fitted = fitted_beside(document, Format::Odt, &BTreeSet::new(), &pictures.names, &|other| homely(other, &others), (&|raw| contents::known(raw, false).map(|list| list.levels), pages));
    let has = |name: &str| there.contains(name) || pictures.has(name);
    let series = had(&fitted.document);
    let heads = Heads::new(old.as_ref());
    let sizes = Sizes { put: &pictures, heads: &heads, load, paper: crate::sheets::first(document), source: &document.source };
    // How the kinds look is said in their styles, before anything else is made of those.
    let known = |named: &str, puts: &Puts| { let mut styles = Styles::default(); styles.read(named, false); styles.held(content); styles.offer(blank::STYLES, puts); styles.set(&settings) };
    if looks::step(&named) != document.styles.step { named = looks::stepped(&named, document.styles.step); }
    let (rules, whole) = sayable(&plain(&document.styles.numbers));
    let ranks = Ranks { rules, anew };
    if anew && (ours || ranks.rules.iter().any(Option::is_some)) { named = outlined(&named, &ranks.rules); }
    let mut styles = known(&named, &Puts::new());
    let names = if ours { document.source.named.clone() } else { standard() };
    // The styles of headings that are to have numbers, and those of the levels of a new outline.
    let mut lifted: BTreeSet<String> = (0..LEVELS).filter(|&level| ranks.anew && ranks.rules[level].is_some()).map(|level| names[HEADING + level].clone()).collect();
    for paragraph in &fitted.document.paragraphs {
        let (Some(level), face) = (ranked(paragraph), match fitted.document.get(paragraph.face) { Some(Thing::Style(face)) => bare(face), _ => "" }) else { continue };
        if ranks.of(paragraph, face, &styles) == Some(true) { lifted.insert(if styles.dress(face).kind == paragraph.kind { styles.of(face).0 } else { names[HEADING + level].clone() }); }
    }
    lifted.retain(|name| styles.named(Family::Paragraph, name) && styles.counts(name) == Counts::None);
    if !lifted.is_empty() { named = ranks::lifted(&named, &lifted); styles = known(&named, &Puts::new()); styles.lifted = lifted.clone(); }
    let book = styles.book();
    let mut used = used(document, |face| styles.of(bare(face)));
    for name in ["Standard", "Table_20_Contents", "Table_20_Heading", "Footnote", "Endnote", "Header_20_and_20_Footer", "Header", "Footer", "Frame_20_contents"] { used.entry(name.into()).or_insert((Stands::Aside, false)); }
    let was = book.table(&names);
    let puts = book.plan(&names, &used, &was, &document.styles);
    if !puts.is_empty() {
        let mut needed = BTreeSet::new();
        for name in names.iter().filter(|name| puts.contains_key(*name)) { styles.needs(Family::Paragraph, name, &mut needed); }
        named = restyled(&with(&spaced(named, &SPACES), &styles, &needed), &puts);
        styles = known(&named, &puts);
        styles.lifted = lifted;
    }
    // As the file has the kinds now: what a paragraph says beside them is said there.
    let book = styles.book();
    let (letters, table) = (book.typefaces(&names), crate::styles::Styles { numbers: ranks.rules, ..book.table(&names) });
    fitted.document.styles = table;
    for paragraph in &mut fitted.document.paragraphs { if table.number(sort(paragraph)).is_none() { paragraph.own.number = None; } }
    let faces = faces(&fitted.document, &styles, &names);
    close(&table, &mut fitted.document.paragraphs, &faces, true);
    // The parts on other papers begin with kinds of pages of their own.
    let heads = crate::sheets::heads(&fitted.document);
    let nowhere = crate::sheets::headed(&mut fitted.document, heads);
    reading::settled(&mut fitted.document);
    let sheets = crate::sheets::papers(&fitted.document);
    let masters = Masters::new(main, (&stood, &named), &paper, &sheets, heads);
    let begins = fitted.document.paragraphs[..fitted.body].iter().position(|p| !crate::sheets::aside(p)).filter(|_| masters.first().is_some());
    if let Some(first) = begins { if !fitted.document.paragraphs[first].page.on() { fitted.document.paragraphs[first].page = Opens::page(); } }
    let mut own = (!fitted.told.is_empty()).then(|| fitted.wanted());
    // What was taken out stands beside the text there.
    let changed = any(&fitted.document);
    let mut groups = groups(&fitted, ours);
    // A block whose heading is to be counted otherwise does not stay as it is.
    let stays = |p: &Paragraph| ranks.has(p, match fitted.document.get(p.face) { Some(Thing::Style(face)) => face, _ => "" }, &styles);
    let other: Vec<usize> = (0..groups.len()).filter(|&at| groups[at].way == Way::Raw && !fitted.document.paragraphs[groups[at].range.clone()].iter().all(stays)).collect();
    if !other.is_empty() {
        let blocks: BTreeSet<usize> = other.iter().map(|&at| groups[at].block).collect();
        for at in other { groups[at].way = Way::Kept; }
        opened(document, &mut fitted, &mut groups, &blocks, changed);
        if own.is_some() { own = Some(fitted.wanted()); }
    }
    let mut tries = 0;
    let (text, styled, missing, counted, lost) = loop {
        let wanted = own.as_ref().unwrap_or(&fitted.document);
        let folded = changed.then(|| folded(&fitted, &groups, content));
        let (of, all, taken) = match &folded { Some(Folded { of, groups, regions, .. }) => (of, &groups[..], &regions[..]), None => (&fitted, &groups[..], &[][..]) };
        let (sheets, things) = (crate::sheets::papers(&of.document), crate::sheets::things(&of.document));
        let on = On { masters: &masters, papers: &sheets, things: &things };
        let mut writer = Writer::new(document, of, &styles, (&names, &letters, &table, &book), &has, sizes, on);
        (writer.sheet, writer.ranks) = (&named, ranks);
        let styled = [folded.as_ref().map_or_else(|| faces.clone(), |folded| self::faces(&folded.of.document, &styles, &names)), if changed { faces.clone() } else { Vec::new() }];
        writer.faces = styled.clone();
        if let Some(folded) = &folded { (writer.beside, writer.taken, writer.was) = (folded.lists.clone(), true, Some((&fitted.document, folded))); writer.there = stands_there(&fitted.document, &fitted.document.paragraphs); }
        // A text nobody changed is the file's own as a whole.
        let same = groups.iter().filter(|group| group.way == Way::Raw).map(|group| group.block).eq(document.source.blocks.iter().enumerate().filter(|(_, block)| block.paragraphs > 0).map(|(nth, _)| nth)) && groups.iter().all(|group| group.way == Way::Raw) && !groups.is_empty() && document.recording == document.source.recording;
        let mut made = [false; 6];
        let (text, styled) = if same { (String::from(main), named.clone()) } else {
            let text = captions::numbered(writer.all(main, &all[..all.iter().take_while(|group| group.range.start < of.body).count()], taken, parts.main.clone()), &series);
            // The heads and feet stand in the other part of the file, with styles of their own.
            let mut texts: [Option<String>; 6] = Default::default();
            let mut more = String::new();
            if of.ends.iter().any(|range| !range.is_empty()) {
                let mut other = Writer { others: Some(&others), tables: writer.tables, faces: styled.clone(), ..Writer::new(document, of, &styles, (&names, &letters, &table, &book), &has, sizes, on) };
                if let Some(folded) = &folded { (other.beside, other.taken, other.was) = (folded.lists.clone(), true, Some((&fitted.document, folded))); other.there = core::mem::take(&mut writer.there); }
                for (nth, range) in of.ends.iter().enumerate().filter(|(_, range)| !range.is_empty()) {
                    let own: Vec<Group> = all.iter().filter(|group| range.contains(&group.range.start)).cloned().collect();
                    texts[nth] = Some(unsigned(&other.end(content, &own, taken, nth, parts.ends[nth].clone())));
                }
                writer.needed.append(&mut other.needed);
                more = unsigned(&other.more);
            }
            let styled = ranks::declared(added(&writer.named(&spaced(named.clone(), &SPACES)), "office:automatic-styles", "office:master-styles", &more));
            match Plan::new(&text, &styled, texts) { Some(plan) => { made = plan.made; (text, plan.told(&styled)) } None => (text, styled) }
        };
        let (styled, missing) = laid(&stood, styled, &paper, &sheets[0].1);
        let (styled, missing) = (masters.told(&text, styled), missing.or(nowhere.then_some(EDGES)));
        let again = reading::parsed(text, &styled, &manifest, &has, Some(&series), Some(&fitted.refers)).map(|mut again| {
            // What only the file needs is none of the document's.
            again.paragraphs.retain(|p| !crate::ends::of(p).is_some_and(|end| made[end.nth()]));
            again.paper = sheets[0].1;
            crate::sheets::headed(&mut again, heads);
            reading::settled(&mut again);
            gather(&mut again);
            again.styles = crate::styles::Styles { numbers: Default::default(), ..table };
            let mut now = known(&styled, &Puts::new());
            now.held(&again.source.text);
            ranks::read(&mut again, &now, Some(ranks.rules.map(|rule| rule.is_some())));
            let there = stands_there(&again, &again.paragraphs);
            single(&mut again, &there, (&book, &names), &Default::default(), |face| now.stood(face), |face, words| now.words(bare(face), words));
            again
        });
        // What cannot even be read is written anew whole.
        let differs = match &again { Ok(again) => wanted.differs(again), Err(_) => Some(usize::MAX) };
        let counted = again.as_ref().is_ok_and(|again| again.styles.numbers == ranks.rules);
        let text = again.map(|again| { let mut text = again.source.text; text.truncate(super::ends::parts(&text).main.end); text });
        let Some(at) = differs else { break (text?, styled, missing, counted, None) };
        if groups.iter().all(|group| group.way == Way::Strict) { break (text?, styled, missing, counted, Some(at)); }
        tries += 1;
        // A paragraph of a note or a box is of the block that calls it.
        let at = fitted.boxes.iter().chain(&fitted.notes).find(|(_, range)| range.contains(&at)).and_then(|(id, _)| fitted.document.paragraphs[..fitted.body].iter().position(|p| p.rich.runs.iter().any(|run| run.look.object == *id))).unwrap_or(at);
        match groups.iter_mut().find(|group| group.range.contains(&at)) {
            Some(group) if tries <= TRIES && group.way != Way::Strict => {
                let block = group.block;
                let raw = group.way == Way::Raw;
                group.way = if raw { Way::Kept } else { Way::Strict };
                // So are those that what was done goes on from or to.
                if raw && changed {
                    opened(document, &mut fitted, &mut groups, &[block].into(), true);
                    if own.is_some() { own = Some(fitted.wanted()); }
                }
            }
            _ => {
                for group in &mut groups { group.way = Way::Strict; }
                if changed && !fitted.intact.is_empty() { again_fits(&mut fitted, BTreeSet::new()); if own.is_some() { own = Some(fitted.wanted()); } }
            }
        }
    };
    let mut left = fitted.left;
    if !counted || !whole { leave(&mut left, UNCOUNTED); }
    if text.len() > LARGEST { leave(&mut left, LONG); }
    // In a new file nobody looks for that.
    if let Some(what) = missing.filter(|what| ours || *what != EDGES) { leave(&mut left, what); }
    let is = if puts.is_empty() { was } else { known(&styled, &Puts::new()).book().table(&names) };
    if !same(&is, &document.styles) { leave(&mut left, UNSTYLED); }
    if ours {
        let raw: BTreeSet<usize> = groups.iter().filter(|group| group.way == Way::Raw).map(|group| group.block).collect();
        let there: BTreeSet<usize> = document.paragraphs.iter().filter_map(|p| p.origin.map(|origin| origin.block())).collect();
        for (block, what) in &document.source.fragile { if !raw.contains(block) && there.contains(block) { leave(&mut left, what); } }
    }
    if ours && captions::outdated(main, &text, &fitted.refers) { leave(&mut left, REFERRED); }
    // Where that paragraph is in the document itself, which has its notes elsewhere.
    let lost = lost.map(|at| { let words = fitted.document.paragraphs.get(at).map_or("", |p| p.text()); document.paragraphs.iter().position(|p| p.text() == words).unwrap_or(0) });
    // In another directory it leads from there.
    let way = |xml: &str| document.source.home.ways.as_ref().and_then(|_| readdressed(xml, |tag| tag.attributes().find(|(name, _)| *name == b"xlink:href").map(|(_, value)| value), |href| {
        let (is, to) = if crate::office::whole(href) || has(href.trim_start_matches("./")) { return href.into() } else { let is = super::address(href, &has); let to = document.source.home.way(&is); (is, to) };
        if to == is { href.into() } else { super::placed(&to, &has) }
    }));
    let (text, styled) = (way(&text).unwrap_or(text), way(&styled).unwrap_or(styled));
    // A part that says what it said keeps its bytes, whatever names it has for the spaces of names.
    let new = |name: &str, is: &str, was: &str| !(ours && is == was && there.contains(name));
    let bytes = packed(old.as_ref(), new("content.xml", &text, main).then_some(text.as_str()), new("styles.xml", &styled, &stood).then_some(styled.as_str()), &pictures.parts, when)?;
    Ok(Written { bytes, left, lost, album: pictures.album, outside: pictures.outside, gone: pictures.lost })
}

// These blocks do not stay as they are, nor do those that what was done in them goes on to.
fn opened(document: &Document, fitted: &mut Fitted, groups: &mut [Group], blocks: &BTreeSet<usize>, changed: bool) {
    if !changed { return; }
    let mut intact = core::mem::take(&mut fitted.intact);
    intact.retain(|block| !blocks.contains(block));
    linked(&document.source.blocks, core::iter::once(&(0..fitted.body)).chain(&fitted.ends).flat_map(|range| &fitted.document.paragraphs[range.clone()]), &mut intact);
    for group in groups.iter_mut().filter(|group| group.way == Way::Raw && !intact.contains(&group.block)) { group.way = Way::Kept; }
    again_fits(fitted, intact);
}
// What was done is made to fit the file once more, now that no other blocks than these stay as they are.
fn again_fits(fitted: &mut Fitted, intact: BTreeSet<usize>) {
    let kept = |p: &Paragraph| p.origin.is_some_and(|origin| intact.contains(&origin.block()));
    for range in core::iter::once(0..fitted.body).chain(fitted.boxes.values().cloned()).chain(fitted.notes.values().cloned()).chain(fitted.ends.iter().cloned()) { fits(&mut fitted.document, range, &kept, &mut fitted.left); }
    settle(&mut fitted.document);
    fitted.intact = intact;
}

/// The blocks of the text, and of the heads and feet of its pages: those as the file has them, and the others by what holds them together.
pub fn groups(fitted: &Fitted, ours: bool) -> Vec<Group> {
    let mut groups = Vec::new();
    let raw = |p: &Paragraph| p.origin.filter(|origin| fitted.intact.contains(&origin.block()));
    // Those of the heads and feet of pages stand in one more container.
    for (range, depth) in core::iter::once((0..fitted.body, 0)).chain(fitted.ends.iter().map(|range| (range.clone(), 1))) {
        let all = &fitted.document.paragraphs[..range.end];
        let mut at = range.start;
        while at < all.len() {
            let (block, count) = match raw(&all[at]) {
                Some(origin) => (origin.block(), all[at..].iter().take_while(|p| p.origin.is_some_and(|other| other.block() == origin.block())).count()),
                None => (usize::MAX, match all[at].within.get(depth) { Some(frame @ (Frame::Item(_) | Frame::Cell(_))) => all[at..].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.akin(frame)) && raw(p).is_none()).count(), _ => 1 }),
            };
            groups.push(Group { range: at..at + count, block, way: if block != usize::MAX { Way::Raw } else if ours { Way::Kept } else { Way::Strict } });
            at += count;
        }
    }
    groups
}

/// The styles with names, with more that the file has not.
fn with(old: &str, styles: &Styles, needed: &BTreeSet<(Family, String)>) -> String {
    let more: String = needed.iter().filter_map(|(family, name)| styles.offered(*family, name)).collect();
    added(old, "office:styles", "office:automatic-styles", &more)
}

/// Which paper what is written is on, by where it begins and by the numbers of the things in it, and the kinds of pages for them.
#[derive(Clone, Copy)]
struct On<'a> { masters: &'a Masters, papers: &'a [(usize, Paper)], things: &'a BTreeMap<Id, Paper> }

/// What is wanted of a paragraph's style.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Want { kind: u8, /** Whether it is counted with the headings, if that is to be said. */ count: Option<bool>, quote: bool, head: Option<bool>, align: Align, page: bool, /** The kind of pages that begins with it. */ master: Option<String>, ends: Option<bool>, /** Some of its words are not in letters of one width; some say no letters, no size, or not how far apart they are. */ words: bool, letters: bool, sizes: bool, apart: bool, within: In, /** Where it stands there, and what it says itself. */ stand: Place, own: Stand, /** Where its tabs go, if that matters, and how much further those are there. */ stops: Option<(Stops, i16)>, /** The lines around it and what is behind it, if it can have any. */ walls: Option<Walls> }
/// What it stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum In { Body, Cell, Box, Note, Head, Foot }
impl In { fn of(frame: Option<&Frame>) -> In { match frame { Some(Frame::Cell(_)) => In::Cell, Some(Frame::Box(_)) => In::Box, Some(Frame::Note(_)) => In::Note, Some(Frame::End(end)) => if end.foot { In::Foot } else { In::Head }, _ => In::Body } }
    // The style of what stands in it, if that is not the text's; `head`: in the head of a table.
    fn style(self, head: bool) -> Option<&'static str> { match self { In::Body => None, In::Cell if head => Some("Table_20_Heading"), In::Cell => Some("Table_20_Contents"), In::Box => Some("Frame_20_contents"), In::Note => Some("Footnote"), In::Head => Some("Header"), In::Foot => Some("Footer") } }
}

// Which style with a name each paragraph has there.
fn faces(document: &Document, styles: &Styles, names: &Names) -> Vec<u32> {
    foretold(document, |paragraph, raw, head| {
        let (face, quote) = (bare(raw), matches!(paragraph.within.last(), Some(Frame::Quote(_))));
        let (dress, sort) = (styles.dress(face), sort(paragraph));
        if (styles.has(Family::Paragraph, face) || face.is_empty() && paragraph.origin.is_some()) && dress.kind == paragraph.kind && dress.quote == quote && !(head == Some(false) && dress.head) { return styles.of(face).0; }
        let within = In::of(paragraph.within.iter().rev().find(|frame| frame.cages()));
        if let (BODY, Some(name)) = (sort, within.style(head == Some(true))) { return name.into(); }
        if names[sort].is_empty() { standard()[sort].clone() } else { names[sort].clone() }
    })
}
// Whether the tabs of a paragraph that is so go where they are to.
fn goes(want: &Want, stood: &Stood) -> bool { want.stops.as_ref().is_none_or(|(stops, by)| stops::sound(stops::shifted(&stood.stops, -by)) == *stops) }

/// What is wanted of the title of a list of contents, among the kinds.
const LISTING: u8 = 10;
/// And of a caption.
const SAID: u8 = 11;
// The name of a list of contents among those of elements.
fn titled(name: &str) -> String { format!("contents {name}") }

struct Writer<'a> {
    /// The sign in the numbers that stand by it.
    point: char,
    /// The styles of the kinds, a font of each sort of letters, and how the text looks.
    names: &'a Names,
    letters: &'a [String; 3],
    table: &'a crate::styles::Styles,
    book: &'a Book,
    /// How styles look, and the words of their paragraphs by their kinds.
    shown: BTreeMap<(String, bool), Rc<Shown>>,
    grounds: BTreeMap<(String, usize, bool, Marks), Rc<Grounds>>,
    source: &'a Source,
    recording: bool,
    /// Heads or feet of pages are written: the names of styles that only the text knows, which stands in another part of the file.
    others: Option<&'a BTreeSet<&'a str>>,
    /// Whether paragraphs of the file's own are among them.
    ours: bool,
    /// What the file calls the numbers of captions: those that have one now, all it had, and how many were tried.
    called: BTreeSet<String>, known: BTreeSet<String>, calls: usize,
    of: &'a Fitted,
    styles: &'a Styles,
    has: Has<'a>,
    sizes: Sizes<'a>,
    sheets: On<'a>,
    way: Way,
    out: String,
    /// A space here would be one with what is before it.
    gap: bool,
    /// New styles by how they are, with their names; those of the lists: numbered or not.
    made: BTreeMap<(Family, String), String>,
    lists: BTreeMap<(bool, Vec<(usize, String)>), String>,
    /// What those begin their items with; the items around what is being written, with their levels; the numbers of all.
    signs: ranks::Signs,
    items: Vec<(usize, Item)>,
    count: OnceCell<Numbers>,
    more: String,
    /// The styles with names those of paragraphs are made from.
    bases: BTreeMap<String, String>,
    /// Styles with names of their own that the file gets.
    needed: BTreeSet<(Family, String)>,
    /// What was found out about paragraphs and words already.
    paragraphs: BTreeMap<(Way, String, Want), (String, Says)>,
    words: BTreeMap<(String, Look, Says, usize, bool), Vec<String>>,
    dresses: BTreeMap<String, Dress>,
    tables: usize,
    /// Something was taken out, and that is being written.
    taken: bool,
    /// The document without that, and which paragraph of it each one is.
    was: Option<(&'a Document, &'a Folded)>,
    /// Which paragraphs of that the file has among its text.
    there: Vec<bool>,
    away: bool,
    /// Lists that go on beside the text, and those that were named there.
    beside: BTreeMap<Id, (usize, String)>,
    told: BTreeSet<Id>,
    /// The headings that said already where their numbers begin.
    begun: BTreeSet<Id>,
    /// The rows of the table's head are being written.
    head: bool,
    /// The names of elements that are there already.
    ids: BTreeSet<String>,
    /// The file's styles with names; where lines of lists of contents are to come once all else is written, and of which paragraphs.
    sheet: &'a str,
    ranks: Ranks,
    /// Which style each paragraph of the text has, and each of the document without what was taken out.
    faces: [Vec<u32>; 2],
    listing: Vec<(usize, usize)>,
}

/// What says how large letters are.
const LARGE: [&str; 6] = ["fo:font-size", "style:font-size-asian", "style:font-size-complex", "style:font-size-rel", "style:font-size-rel-asian", "style:font-size-rel-complex"];
/// The room after a paragraph that says that a program's text ends.
const END: &str = "8pt";

pub fn drop(of: &mut Attributes, names: &[&str]) { of.retain(|(name, _)| !names.contains(&name.as_str())); }
/// Attributes as the reader keeps them.
pub fn told(raw: &str) -> Attributes {
    let tag = format!("<x {raw}/>");
    let first = Reader::new(tag.as_bytes()).next();
    match first { Some(Event::Start(tag)) => attributes(&tag), _ => Attributes::new() }
}

impl<'a> Writer<'a> {
    fn new(document: &'a Document, of: &'a Fitted, styles: &'a Styles, (names, letters, table, book): (&'a Names, &'a [String; 3], &'a crate::styles::Styles, &'a Book), has: Has<'a>, sizes: Sizes<'a>, sheets: On<'a>) -> Self {
        Self { point: stops::sign(&document.paragraphs), names, letters, table, book, shown: BTreeMap::new(), grounds: BTreeMap::new(), source: &document.source, recording: document.recording, others: None, ours: document.source.format == Format::Odt, called: BTreeSet::new(), known: BTreeSet::new(), calls: 0, of, styles, has, sizes, sheets, way: Way::Kept, out: String::new(), gap: true, made: BTreeMap::new(), lists: BTreeMap::new(), signs: ranks::Signs::new(), items: Vec::new(), count: OnceCell::new(), more: String::new(), bases: BTreeMap::new(), needed: BTreeSet::new(), paragraphs: BTreeMap::new(), words: BTreeMap::new(), dresses: BTreeMap::new(), tables: 1, taken: false, was: None, there: stands_there(&of.document, &of.document.paragraphs), away: false, beside: BTreeMap::new(), told: BTreeSet::new(), begun: BTreeSet::new(), head: false, ids: BTreeSet::new(), sheet: "", ranks: Ranks::default(), listing: Vec::new(), faces: Default::default() }
    }
    fn paragraph(&self, at: usize) -> &'a Paragraph { &self.of.document.paragraphs[at] }
    // The paper that a paragraph of the text is on.
    fn on(&self, at: usize) -> Paper { self.sheets.papers[if at < self.of.body { crate::sheets::part(self.sheets.papers, at) } else { 0 }].1 }
    // The kind of pages that begins with a paragraph, or a table, of a style, if one is to be named: the style's own as long as its
    // paper is that.
    fn master(&self, at: usize, family: Family, face: &str) -> Option<String> {
        let (page, masters) = (&self.paragraph(at).page, self.sheets.masters);
        if !page.on() || at >= self.of.body { return None; }
        let own = self.styles.master(family, face);
        let first = || masters.first().filter(|_| self.of.document.paragraphs[..at].iter().all(crate::sheets::aside));
        match page.sheet() { Some(paper) => Some(masters.name(paper, own.unwrap_or(""))).filter(|name| !name.is_empty()), None => own.filter(|own| masters.on(own, &self.on(at))).or_else(first) }.map(String::from)
    }
    // Whether a style is known only in the part of the file that is not being written.
    fn foreign(&self, name: &str) -> bool { match self.others { Some(others) => others.contains(name), None => name.starts_with(SIGN) } }
    fn home(&self, own: &mut Attributes) { own.retain(|(name, value)| !(super::ends::names(name) && self.foreign(value))); }
    // A new name as it is held here.
    fn signed(&self, name: String) -> String { if self.others.is_some() { format!("{SIGN}{name}") } else { name } }

    // --- The document ---

    fn all(&mut self, content: &str, groups: &[Group], taken: &[Taken], part: Range<usize>) -> String {
        let Some(body) = find(content, "office:text") else { return content.into() };
        self.out.reserve_exact(self.about(content, groups));
        if !self.known.is_empty() || crate::series::any(&self.of.document) {
            self.known = captions::called(content);
            for (id, name) in &self.of.document.originals { if matches!(self.of.document.get(*id), Some(Thing::Nth { .. })) { self.known.insert(name.clone()); } }
            for group in groups.iter().filter(|group| group.way == Way::Raw) { self.called.append(&mut captions::called(&content[self.source.blocks[group.block].bytes.clone()])); }
        }
        self.stretch(content, groups, 0, In::Body);
        self.lined(content);
        let inside = if body.empty { content[body.tag.clone()].trim_end_matches('>').trim_end_matches('/').len() + body.tag.start..body.tag.end } else { body.inside };
        let head = [&content[..inside.start], if body.empty { ">" } else { "" }].concat();
        let mut text = core::mem::take(&mut self.out);
        // Put before what is there: a large text is held once only.
        text.insert_str(0, &self.ahead(content, &text, taken, part, None));
        text.insert_str(0, &ranks::declared(spaced(added(&head, "office:automatic-styles", "office:body", &self.more), &SPACES)));
        if body.empty { text.push_str("</office:text>"); }
        text.push_str(&content[inside.end..]);
        text
    }
    /// What stands in a head or a foot of pages, by its number; `part`: what the file has of it.
    fn end(&mut self, content: &str, groups: &[Group], taken: &[Taken], nth: usize, part: Range<usize>) -> String {
        let blocks = self.source.blocks.iter().enumerate().filter(|(_, block)| block.paragraphs > 0 && !part.is_empty() && block.whole.start >= part.start && block.whole.end <= part.end).map(|(nth, _)| nth);
        if self.ours && groups.iter().all(|group| group.way == Way::Raw) && blocks.eq(groups.iter().map(|group| group.block)) { return content[part].into(); }
        self.stretch(content, groups, 1, if nth % 2 == 1 { In::Foot } else { In::Head });
        let mut text = core::mem::take(&mut self.out);
        text.insert_str(0, &self.ahead(content, &text, taken, part, Some(nth)));
        text
    }
    // Blocks one after another; `depth`: how many containers hold them all.
    fn stretch(&mut self, content: &str, groups: &[Group], depth: usize, place: In) {
        for group in groups.iter().filter(|group| group.way == Way::Raw) {
            for (at, name) in content[self.source.blocks[group.block].bytes.clone()].match_indices("xml:id=\"") { let id = &content[self.source.blocks[group.block].bytes.start + at + name.len()..]; self.ids.insert(id[..id.find('"').unwrap_or(0)].into()); }
            if let Some(list) = contents::known(&content[self.source.blocks[group.block].bytes.clone()], false) { self.ids.insert(titled(&list.name())); }
        }
        let mut before: Option<usize> = None;
        for (nth, group) in groups.iter().enumerate() {
            self.way = group.way;
            if group.way == Way::Raw {
                let blocks = &self.source.blocks;
                let bytes = blocks[group.block].bytes.clone();
                // What stood between two blocks stays there too.
                if let Some(last) = before.filter(|&last| last < group.block && blocks[last + 1..group.block].iter().all(|block| block.paragraphs == 0)) {
                    let between = blocks[last].bytes.end..bytes.start;
                    if !self.source.ahead.iter().any(|range| range.start < between.end && range.end > between.start) { self.out.push_str(&content[between]); }
                }
                self.out.push_str(&content[bytes]);
                before = Some(group.block);
                continue;
            }
            before = None;
            // A program's text beside another one says where it ends.
            let next = groups.get(nth + 1).map(|next| next.range.start);
            self.blocks(group.range.clone(), depth, place, None, next);
        }
    }
    // What stands before all blocks of a part of the file, with what was done to the text as it is now; `end`: it is that of a head or a foot.
    fn ahead(&mut self, content: &str, text: &str, taken: &[Taken], part: Range<usize>, end: Option<usize>) -> String {
        const DONE: &str = "<text:tracked-changes";
        let recording = self.recording;
        let taken = || taken.iter().filter(|one| one.end == end);
        // An element of its own says that changes are recorded, though there are none yet.
        let new = taken().next().is_some() || recording && end.is_none();
        let (mut out, mut there) = (String::new(), false);
        let done = |out: &mut String, writer: &mut Self, old: Option<&str>| {
            let mut says = old.and_then(first).map(|tag| attributes(&tag)).unwrap_or_default();
            if old.is_none() || end.is_none() && recording != writer.source.recording { put(&mut says, "text:track-changes", if recording { "true" } else { "false" }); }
            let was = old.map(|old| regions(old, 0..old.len())).unwrap_or_default();
            // Of what the file has that stays whose marks are still there.
            let mut kept: BTreeSet<&str> = BTreeSet::new();
            let mut next: Vec<&str> = names_in(text, "<text:change").collect();
            while let (Some(name), Some(old)) = (next.pop(), old) { if let Some(region) = was.get(name).filter(|_| kept.insert(name)) { next.extend(names_in(&old[region.whole.clone()], "<text:change")); } }
            let _ = write!(out, "{DONE}{}>", written(&says));
            if let Some(old) = old { let mut all: Vec<_> = was.iter().filter(|(name, _)| kept.contains(name.as_str())).map(|(_, region)| region.whole.clone()).collect(); all.sort_by_key(|range| range.start); for range in all { out.push_str(&old[range]); } }
            for one in taken() { writer.taken(one, out); }
            out.push_str("</text:tracked-changes>");
        };
        let source = self.source;
        let ahead = || source.ahead.iter().filter(|range| range.start >= part.start && range.end <= part.end);
        for range in ahead() {
            if !self.ours { break; }
            let raw = &content[range.clone()];
            if raw.starts_with(DONE) { there = true; done(&mut out, self, Some(raw)); } else { if !there && new && !raw.starts_with("<office:forms") && !ahead().any(|range| content[range.clone()].starts_with(DONE)) { there = true; done(&mut out, self, None); } out.push_str(raw); }
        }
        if !there && new { done(&mut out, self, None); }
        out
    }
    fn taken(&mut self, one: &Taken, out: &mut String) {
        let info = |hand: &Hand| format!("<office:change-info xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>", escaped(&hand.who), if hand.when.is_empty() { super::changes::NEVER } else { &hand.when });
        let _ = write!(out, "<text:changed-region xml:id=\"{0}\" text:id=\"{0}\">", one.name);
        if let Some(hand) = &one.change.gone {
            (self.way, self.away) = (one.way, true);
            let within = &self.paragraph(one.range.start).within;
            let cage = caged(self.paragraph(one.range.start));
            let place = In::of(cage.checked_sub(1).map(|cage| &within[cage]));
            self.blocks(one.range.clone(), cage, place, None, None);
            self.away = false;
            let _ = write!(out, "<text:deletion>{}{}</text:deletion>", info(hand), core::mem::take(&mut self.out));
        }
        if let Some(hand) = &one.change.came { let _ = write!(out, "<text:insertion>{}</text:insertion>", info(hand)); }
        out.push_str("</text:changed-region>");
    }
    // About how long the document will be, so that it is not moved while it grows.
    fn about(&self, content: &str, groups: &[Group]) -> usize {
        let anew = |range: &Range<usize>| self.of.document.paragraphs[range.clone()].iter().map(|p| 48 + p.rich.text.len() * 9 / 8 + 48 * p.rich.runs.len() + 32 * p.within.len()).sum::<usize>();
        let blocks: usize = groups.iter().map(|group| if group.way == Way::Raw { self.source.blocks[group.block].whole.len() } else { anew(&group.range) }).sum();
        let around = content.len().saturating_sub(self.source.blocks.iter().map(|block| block.whole.len()).sum());
        blocks + around + 65536
    }

    /// The styles with names, with those that were needed.
    fn named(&self, old: &str) -> String {
        with(old, self.styles, &self.needed)
    }

    // --- Blocks ---

    // The paragraphs of a stretch that all stand in `depth` containers. `item`: those stand right in an item of a list, which
    // is loose or not, and the last one that says so; `next`: the paragraph after them.
    fn blocks(&mut self, range: Range<usize>, depth: usize, place: In, list: Option<(&str, usize)>, next: Option<usize>) {
        let mut at = range.start;
        while at < range.end {
            if at < self.of.body { self.sizes.paper = self.on(at); }
            let here = self.paragraph(at);
            let end = match here.within.get(depth) {
                Some(frame @ (Frame::Item(_) | Frame::Cell(_))) => at + (at..range.end).take_while(|&other| self.paragraph(other).within.get(depth).is_some_and(|other| other.akin(frame))).count(),
                _ => at + 1,
            };
            match here.within.get(depth) {
                Some(Frame::Item(_)) => { let (style, level) = list.map_or((String::new(), None), |(style, level)| (style.into(), Some(level + 1))); self.list(at..end, depth, place, &style, level); }
                Some(Frame::Cell(_)) => self.table(at..end, depth),
                _ => { let after = if end < range.end { Some(end) } else { next }.map(|next| self.paragraph(next)); self.one(at, depth, place, after); }
            }
            at = end;
        }
    }

    // The paragraph that one is or was a part of; `words`: also one that has but words of it.
    fn whole(&self, at: usize, words: bool) -> (&'a [Paragraph], usize) {
        let (Some((before, folded)), true) = (self.was, words || !self.was.is_some_and(|(_, folded)| folded.words.contains(&at))) else { return (&self.of.document.paragraphs, at) };
        folded.was.get(&at).map_or((&self.of.document.paragraphs, at), |&nth| (&before.paragraphs, nth))
    }
    // What a paragraph is to be there, and the style the file has for it.
    fn wanted(&self, at: usize, depth: usize, place: In) -> (Want, String) {
        let here = self.paragraph(at);
        let quote = matches!(here.within.get(depth), Some(Frame::Quote(_)));
        // What its list says of the room after it.
        let around = depth.checked_sub(1).and_then(|depth| here.within.get(depth));
        let mut want = Want { kind: match here.kind { Kind::Title => 7, Kind::Heading(level) => level, Kind::Code => 8, Kind::Rule => 9, Kind::Caption => SAID, Kind::Contents(_) => LISTING, _ => 0 }, count: None, quote, head: None, align: usual::aligned(here), page: here.page.on(), master: None, ends: None, words: false, letters: false, sizes: false, apart: false, within: place, stand: Place::default(), own: here.own, stops: None, walls: walls::takes(here).then(|| self.of.document.boxed(here.walls)) };
        // Where it stands is seen where nothing is put aside.
        let (all, nth) = self.whole(at, false);
        let faces = &self.faces[usize::from(!core::ptr::eq(all, &self.of.document.paragraphs[..]))];
        (want.stand, want.own) = (Place::among(self.table, all, &self.there, nth, faces), allowed(&all[nth], here.own));
        want.stops = led(&all[nth]).map(|stops| (stops, self.styles.counted().from(self.table, &all[nth])));
        let says = |which: &dyn Fn(&Look) -> bool| all[nth].rich.runs.iter().any(|run| run.look.object == 0 && which(&run.look));
        want.apart = says(&|look| look.apart.is_none());
        (want.words, want.letters, want.sizes) = (says(&|look| look.marks & CODE == 0), says(&|look| look.marks & CODE == 0 && look.font.is_none()), says(&|look| look.size.is_none()));
        let face = self.face(here.face, Family::Paragraph);
        want.count = self.ranks.of(here, &face, self.styles);
        if let Some(Frame::Cell(cell)) = around {
            // The first paragraph of a cell says that it is a head.
            let first = at == 0 || shared(&self.paragraph(at - 1).within, &here.within) < depth;
            if first && here.kind == Kind::Body && !quote && !(self.head && !face.is_empty()) { want.head = Some(cell.head); }
            // A page that begins with a table is said of that.
            if here.page.on() && !self.away && self.begins(at, depth - 1) { want.page = false; }
        }
        if want.page { want.master = self.master(at, Family::Paragraph, &face); }
        (want, face)
    }
    // The words of paragraphs that are one in the file are said as those of their own styles: they have them again when it is parted.
    fn merged(&mut self, at: usize) -> Vec<(usize, Option<(Says, Rc<Grounds>)>)> {
        let Some((_, folded)) = self.was else { return Vec::new() };
        let Some(parts) = folded.parts.get(&at) else { return Vec::new() };
        parts.iter().map(|&(end, piece)| {
            let Some(piece) = piece else { return (end, None) };
            let here = self.paragraph(piece);
            let (cage, quote) = (caged(here), matches!(here.within.last(), Some(Frame::Quote(_))));
            let place = In::of(here.within[..cage].last());
            let (want, face) = self.wanted(piece, here.within.len() - usize::from(quote), place);
            let (style, says) = self.style(&face, want);
            (end, Some((says, self.ground(piece, &style))))
        }).collect()
    }
    fn one(&mut self, at: usize, depth: usize, place: In, next: Option<&Paragraph>) {
        let of = self.of;
        let here = self.paragraph(at);
        if let Some(kept) = of.document.alone(here) { self.out.push_str(&kept.file); return; }
        // Of what was taken out of a list's title there are the words alone.
        match here.kind { Kind::Contents(levels) if !self.away => self.contents(at, levels, depth, place, next), _ => self.said(at, depth, place, next) }
    }
    fn said(&mut self, at: usize, depth: usize, place: In, next: Option<&Paragraph>) {
        let here = self.paragraph(at);
        let around = depth.checked_sub(1).and_then(|depth| here.within.get(depth));
        let (want, face) = self.wanted(at, depth, place);
        if here.kind == Kind::Code { self.program(here, want, &face, next, depth); return; }
        let count = want.count;
        let (style, says) = self.style(&face, want);
        let ground = self.ground(at, &style);
        let heading = if let Kind::Heading(level) = here.kind { Some(level) } else { None };
        self.open(&style, heading);
        // What a heading says of its number; of one that was parted only the first part begins anew.
        if let Some((_, more)) = self.of.document.get(here.face).and_then(|thing| if let Thing::Style(face) = thing { face.split_once(' ') } else { None }).filter(|_| heading.is_some()) {
            self.out.pop();
            let first = self.begun.insert(here.face);
            // One that is counted says no more that it is not, and one of a new outline goes on.
            let says = |one: &str| match count { None => first || one.contains(NUMBERS[0]), Some(true) => first && !self.ranks.anew && !one.contains(NUMBERS[0]), Some(false) => false };
            for one in more.split(' ').filter(|one| says(one)) { self.out.extend([" ", one]); }
            self.out.push('>');
        }
        self.gap = true;
        if let Some(Frame::Item(Item { ticked: Some(ticked), .. })) = around { if spoken(here, depth - 1) && (at == 0 || !joined(&self.paragraph(at - 1).within, &here.within, depth)) { self.out.push_str(if *ticked { BOXES[1].trim_end() } else { BOXES[0].trim_end() }); self.gap = false; self.say(" ", here.text().is_empty()); } }
        let parts = self.merged(at);
        self.rich(&here.rich, (says, ground), &parts);
        self.out.push_str(if heading.is_some() { "</text:h>" } else { "</text:p>" });
    }
    fn open(&mut self, style: &str, heading: Option<u8>) {
        self.out.push_str(if heading.is_some() { "<text:h" } else { "<text:p" });
        if !style.is_empty() { let _ = write!(self.out, " text:style-name=\"{}\"", escaped(style)); }
        if let Some(level) = heading { let _ = write!(self.out, " text:outline-level=\"{level}\""); }
        self.out.push('>');
    }
    // Whether the first cell of the table at `depth` begins with this paragraph, and a page with it.
    fn begins(&self, at: usize, depth: usize) -> bool {
        let here = &self.paragraph(at).within;
        at == 0 || !self.paragraph(at - 1).within.get(depth).is_some_and(|before| before.akin(&here[depth])) || shared(&self.paragraph(at - 1).within, here) < depth
    }

    fn program(&mut self, here: &Paragraph, want: Want, face: &str, next: Option<&Paragraph>, depth: usize) {
        let beside = next.is_some_and(|next| next.kind == Kind::Code && !next.page.on() && next.within.len() == depth && next.within.iter().zip(&here.within).all(|(a, b)| a.joins(b)));
        let count = here.text().split('\n').count();
        for (nth, line) in here.text().split('\n').enumerate() {
            let last = nth + 1 == count;
            let (style, _) = self.style(face, Want { page: want.page && nth == 0, ends: if last && !beside && !face.is_empty() { None } else { Some(last) }, ..want.clone() });
            self.open(&style, None);
            self.gap = true;
            self.say(line, true);
            self.out.push_str("</text:p>");
        }
    }

    // --- Lists of contents ---

    // The list of the file a paragraph is.
    fn listing(&self, at: usize) -> Option<contents::List<'a>> { self.of.document.originals.get(&self.paragraph(at).face).and_then(|raw| contents::known(raw, false)) }

    // A list around its title.
    fn contents(&mut self, at: usize, levels: u8, depth: usize, place: In, next: Option<&Paragraph>) {
        let (of, list) = (self.of, self.listing(at));
        let here = self.paragraph(at);
        let titled = !here.rich.text.is_empty();
        // One without words may have a paragraph for them.
        let old = list.as_ref().and_then(|list| list.title()).filter(|title| !titled && contents::blank(title));
        let stays = list.as_ref().is_some_and(|list| of.lists.stays(list.levels, levels));
        // Which paragraph says that a page begins with it.
        let first = list.as_ref().filter(|_| stays).map(|list| list.first()).filter(|first| !first.is_empty() && !titled && old.is_none());
        let turns = here.page.on() && !titled && old.is_none() && !of.lists.lines.iter().any(|line| line.level <= levels) && first.is_none();
        let name = list.as_ref().map(|list| list.name()).filter(|name| !name.is_empty() && !self.ids.contains(&self::titled(name))).unwrap_or_else(|| (1..).map(|nth| format!("Table of Contents{nth}")).find(|name| !self.ids.contains(&self::titled(name)) && !self.source.text.contains(&format!("text:name=\"{name}\""))).unwrap_or_default());
        self.ids.insert(self::titled(&name));
        let words = contents::words(&{ let mut raw = String::from("<x>"); for (range, _) in here.rich.spans().filter(|(_, look)| look.object == 0 && !of.document.gone(look.change)) { escape(&here.rich.text[range], &mut raw); } raw + "</x>" });
        let (before, after) = contents::begun(list.as_ref(), &name, levels, (titled || old.is_some() || turns).then_some(words.as_str()));
        self.out.push_str(&before);
        if titled { self.said(at, depth, place, next); } else if let Some(old) = old { let title = self.turned(old, at, here.page.on()); self.out.push_str(&title); } else if turns { let title = self.turned("<text:p/>", at, true); self.out.push_str(&title); }
        self.out.push_str(&after);
        match list.as_ref().filter(|_| stays) {
            Some(list) => match first.map(|first| (first, self.turned(first, at, here.page.on()))) {
                Some((first, new)) if new != first => self.out.push_str(&list.lines.replacen(first, &new, 1)),
                _ => self.out.push_str(list.lines),
            },
            None => self.listing.push((self.out.len(), at)),
        }
        self.out.push_str(list.as_ref().map_or(contents::CLOSE, |list| list.close));
    }
    // A paragraph that a page begins with, or not.
    fn turned(&mut self, raw: &str, at: usize, page: bool) -> String {
        let name = contents::style(raw);
        let master = self.master(at, Family::Paragraph, &name).filter(|_| page);
        if self.dress(&name).page == page && (!page || master.as_deref() == self.styles.master(Family::Paragraph, &name)) { return raw.into(); }
        let mut parts = self.styles.parts(Family::Paragraph, &name);
        self.begun_by(Family::Paragraph, &mut parts, page, master.as_deref());
        let name = self.make(Family::Paragraph, parts);
        let Some(tag) = first(raw) else { return raw.into() };
        let mut own = attributes(&tag);
        put(&mut own, "text:style-name", &name);
        let to = raw.find('>').map_or(raw.len(), |at| at + 1);
        format!("<text:p{}{}{}", written(&own), if tag.empty { "/>" } else { ">" }, &raw[to..])
    }
    // The lines of those lists: each has the number that its heading has in the text.
    fn lined(&mut self, content: &str) {
        let listing = core::mem::take(&mut self.listing);
        if listing.is_empty() { return; }
        let of = self.of;
        let mut text = core::mem::take(&mut self.out);
        let mut signs = ranks::Signs::new();
        for part in [self.sheet, content, &self.more] { ranks::signs(part, &mut signs); }
        let wanted: BTreeSet<&str> = of.lists.lines.iter().map(|line| line.place.as_str()).filter(|place| !place.is_empty()).collect();
        // Of the styles made here those say that who are of no list.
        let made: BTreeMap<&str, &str> = self.made.iter().filter(|((family, _), _)| *family == Family::Paragraph).map(|((_, says), name)| (name.as_str(), says.as_str())).collect();
        let list = |name: &str| { let own = attributes(&first(&format!("<x{}/>", made.get(name)?.split('>').next()?.trim_end_matches('/')))?); Some(if value(&own, LISTED).is_some() { Counts::None } else { self.styles.counts(value(&own, "style:parent-style-name").unwrap_or("")) }) };
        let numbers = contents::numbers(&text, &signs, (self.styles, &list), &wanted);
        for (to, at) in listing.into_iter().rev() {
            let (here, list) = (self.paragraph(at), self.listing(at));
            let Kind::Contents(levels) = here.kind else { continue };
            self.sizes.paper = self.on(at);
            self.lines(list.as_ref(), levels, at, &numbers);
            text.insert_str(to, &core::mem::take(&mut self.out));
        }
        self.out = text;
    }
    fn lines(&mut self, list: Option<&contents::List>, levels: u8, at: usize, numbers: &BTreeMap<String, String>) {
        let (of, here) = (self.of, self.paragraph(at));
        let was = of.document.originals.get(&here.face).map_or(self.source.paper, |raw| self.sizes.was(here.face, raw));
        let made = contents::made(list);
        let rows = list.map_or_else(BTreeMap::new, |list| contents::rows(list, &made, self.styles));
        let mut styles: BTreeMap<u8, String> = BTreeMap::new();
        // One with a title says there whether a page begins with it.
        let mut page = here.page.on() && here.rich.text.is_empty() && !list.is_some_and(|list| list.title().is_some_and(contents::blank));
        for line in of.lists.lines.iter().filter(|line| line.level <= levels) {
            let Some(made) = made.get(&line.level) else { continue };
            let style = match styles.get(&line.level) { Some(style) => style.clone(), None => { let style = self.row(rows.get(&line.level).unwrap_or(&made.style), &made.pieces, &was); styles.insert(line.level, style.clone()); style } };
            let from = self.out.len();
            self.open(&style, None);
            self.gap = true;
            // A number that is counted here is that one, if nothing leads to its heading.
            let (mut linked, number) = (false, numbers.get(&line.place).map_or(if line.typed { "" } else { &line.number }, String::as_str));
            for piece in &made.pieces {
                let named = |name: &str| if name.is_empty() { String::new() } else { format!(" text:style-name=\"{}\"", escaped(name)) };
                let (name, words) = match piece {
                    Piece::Link(name) => {
                        if linked || line.place.is_empty() { continue; }
                        linked = true;
                        self.need(Family::Text, name);
                        let _ = write!(self.out, "<text:a xlink:type=\"simple\" xlink:href=\"#{}\"{}{}>", escaped(&line.place), named(name), named(name).replace("text:style-name", "text:visited-style-name"));
                        continue;
                    }
                    Piece::Unlink => { if core::mem::take(&mut linked) { self.out.push_str("</text:a>"); } continue; }
                    Piece::Tab(..) => { self.out.push_str("<text:tab/>"); self.gap = true; continue; }
                    Piece::Number(name) => (name, if number.is_empty() || number.ends_with(' ') { number.into() } else { format!("{number} ") }),
                    Piece::Words(name) => (name, if line.number.is_empty() || !line.typed { line.words.clone() } else { format!("{} {}", line.number, line.words) }),
                    Piece::Page(name) => (name, line.page.map_or(String::new(), |page| format!("{page}"))),
                    Piece::Said(name, words) => (name, words.clone()),
                };
                if words.is_empty() { continue; }
                if !name.is_empty() { self.need(Family::Text, name); let _ = write!(self.out, "<text:span{}>", named(name)); }
                self.say(&words, false);
                if !name.is_empty() { self.out.push_str("</text:span>"); }
            }
            if linked { self.out.push_str("</text:a>"); }
            self.out.push_str("</text:p>");
            if core::mem::take(&mut page) { let line = self.out.split_off(from); let line = self.turned(&line, at, true); self.out.push_str(&line); }
        }
    }
    // The style of the lines of a level, with the stops that they need: that of the pages' numbers is at the end of the text.
    fn row(&mut self, name: &str, pieces: &[Piece], was: &Paper) -> String {
        self.need(Family::Paragraph, name);
        let mut parts = self.styles.parts(Family::Paragraph, name);
        let paged = self.dress(name).page;
        if paged { drop(&mut parts.own, &["style:master-page-name"]); drop(&mut parts.block, &["fo:break-before", "style:page-number"]); }
        let (was, now) = ((was.text() * 254.0) as i16, (self.sizes.paper.text() * 254.0) as i16);
        let indent = if self.styles.edge { 0 } else { value(&parts.block, "fo:margin-left").map(String::from).or_else(|| self.styles.first(Family::Paragraph, name, &["fo:margin-left"]).map(|(_, left)| left)).map_or(0, |left| (inches(&left) * 254.0) as i16) };
        let old = self.styles.stands(&parts).stops;
        let mut stops = old.clone();
        // In another room its end is elsewhere.
        if was != now { stops.retain(|stop| stop.side != Side::Right || (stop.at + indent - was).abs() > 10); }
        let lead = |sign: char| stops::LEADS.into_iter().find(|lead| lead.sign() == Some(sign)).unwrap_or(Lead::None);
        for piece in pieces {
            match piece {
                Piece::Tab(None, sign) if !stops.iter().any(|stop| stop.side == Side::Right) => stops.push(Stop { at: now.saturating_sub(indent), side: Side::Right, lead: lead(*sign) }),
                Piece::Tab(Some(at), sign) if !at.is_empty() && !old.iter().any(|stop| stop.side == Side::Left) => stops.push(Stop { at: (inches(at) * 254.0) as i16, side: Side::Left, lead: lead(*sign) }),
                _ => {}
            }
        }
        if stops == old && !paged { return name.into(); }
        looks::led(&mut parts.inside, stops::all(&stops::sound(stops)), self.point);
        self.make(Family::Paragraph, parts)
    }

    // `within`: its level, if it stands in another one.
    fn list(&mut self, range: Range<usize>, depth: usize, place: In, around: &str, within: Option<usize>) {
        if within.is_some() { return self.itemed(range, depth, place, around, within); }
        // Those around what this stands in are none of it.
        let out = core::mem::take(&mut self.items);
        self.itemed(range, depth, place, around, within);
        self.items = out;
    }
    // What a list of a style begins its items with at a level, among the items that are being written.
    fn signs(&self, style: &str, level: usize, numbered: bool) -> Option<Signs> {
        let levels = self.styles.signs.get(style).filter(|_| !self.foreign(style)).or_else(|| self.signs.get(style))?;
        let document = &self.of.document;
        let count = || self.count.get_or_init(|| Numbers::new(document));
        let around = |level: usize| self.items.iter().enumerate().rev().find(|(_, one)| one.0 == level).and_then(|(nth, (_, item))| Some((nth, count().of(item.item)?, document.signs(item.signs).map_or(Form::Decimal, |signs| signs.form))));
        signs::unusual(ranks::begins(levels, level, numbered, &around), numbered, self.items.len())
    }
    fn itemed(&mut self, range: Range<usize>, depth: usize, place: In, around: &str, within: Option<usize>) {
        let of = self.of;
        let Some(Frame::Item(first)) = self.paragraph(range.start).within.get(depth).copied() else { return };
        let mut said: Vec<Attributes> = of.document.containers.get(&first.list).map_or(Vec::new(), |raw| raw.split('\0').map(told).collect());
        for own in &mut said { self.home(own); }
        let mut own = said.pop().unwrap_or_default();
        // Those around it that are only there for its level.
        let around = String::from(said.iter().rev().find_map(|own| value(own, "text:style-name").filter(|name| !name.is_empty())).unwrap_or(around));
        if within.is_some() || self.away {
            if !said.is_empty() && value(&own, "text:style-name").is_none() && !around.is_empty() { put(&mut own, "text:style-name", &around); }
            said.clear();
        }
        let level = within.unwrap_or(said.len());
        for own in &mut said {
            // A name there may be that of a list that something was taken out of; without one it says whether it goes on.
            if self.taken || value(own, "xml:id").is_some_and(|id| !self.ids.insert(id.into())) { drop(own, &["xml:id"]); }
            if self.taken && value(own, "text:continue-numbering").is_none() { drop(own, &["text:continue-list"]); put(own, "text:continue-numbering", "false"); }
            let _ = write!(self.out, "<text:list{}><text:list-item>", written(own));
        }
        let new = own.is_empty() && said.is_empty() || self.foreign(&around);
        drop(&mut own, &["text:continue-numbering", "text:continue-list"]);
        if value(&own, "xml:id").is_some_and(|id| !self.ids.insert(id.into())) { drop(&mut own, &["xml:id"]); }
        // What was taken out of it stands before the text there, and has the name.
        let beside = self.beside.get(&first.list).cloned();
        if self.away { drop(&mut own, &["xml:id"]); }
        if let Some((_, name)) = &beside { put(&mut own, if self.away && self.told.insert(first.list) { "xml:id" } else { "text:continue-list" }, name); }
        let mut style = String::from(value(&own, "text:style-name").filter(|name| !name.is_empty()).unwrap_or(&around));
        let known = |writer: &Self, style: &str| match writer.styles.list(style).filter(|_| !writer.foreign(style)) { Some(levels) => levels.get(level).or(levels.last()).copied(), None => writer.lists.iter().find(|(_, name)| *name == style).map(|(&(numbered, _), _)| Level { numbered, start: 1 }) };
        let fits = match known(self, &style) { Some(found) => found.numbered == first.from.is_some(), None => first.from.is_none() && !new };
        let want = of.document.signs(first.signs).copied();
        if !fits || self.signs(&style, level, first.from.is_some()) != want { style = self.listed(first.from, want, level); put(&mut own, "text:style-name", &style); }
        let start = known(self, &style).map_or(1, |level| level.start);
        let _ = write!(self.out, "<text:list{}>", written(&own));
        let mut at = range.start;
        while at < range.end {
            let frame = self.paragraph(at).within[depth];
            let end = at + (at..range.end).take_while(|&other| self.paragraph(other).within[depth].joins(&frame)).count();
            // LibreOffice goes on with the numbers of a list of another style around it, if nothing is said.
            match first.from.filter(|from| at == range.start && beside.as_ref().is_none_or(|(begins, _)| range.contains(begins)) && (*from != start || level > 0 && (style != around || !said.is_empty()))) { Some(from) => { let _ = write!(self.out, "<text:list-item text:start-value=\"{from}\">"); } None => self.out.push_str("<text:list-item>") }
            if let Frame::Item(item) = frame { self.items.push((level, item)); }
            self.blocks(at..end, depth + 1, place, Some((&style, level)), None);
            self.items.pop();
            self.out.push_str("</text:list-item>");
            at = end;
        }
        self.out.push_str("</text:list>");
        for _ in &said { self.out.push_str("</text:list-item></text:list>"); }
    }
    // The style of new lists, with these signs at a level if they are not the usual ones.
    fn listed(&mut self, from: Option<u32>, signs: Option<Signs>, level: usize) -> String {
        let (numbered, document) = (from.is_some(), &self.of.document);
        // The bullet that is usual there is another one at this level.
        let usual = |nth: usize| signs::BULLETS[nth % signs::BULLETS.len()];
        let signs = signs.or_else(|| Signs::new(usual(self.items.len()).encode_utf8(&mut [0; 4]), Form::Decimal).filter(|_| !numbered && usual(self.items.len()) != usual(level)));
        let around: Vec<Option<(usize, Form)>> = self.items.iter().map(|(at, item)| item.from.map(|_| (*at, document.signs(item.signs).map_or(Form::Decimal, |signs| signs.form)))).collect();
        let key = (numbered, signs.map_or(Vec::new(), |signs| ranks::listing(&signs, numbered, level, &around, from.unwrap_or(1))));
        if let Some(name) = self.lists.get(&key) { return name.clone(); }
        let name = (1..).map(|nth| self.signed(format!("WL{nth}"))).find(|name| self.styles.list(name).is_none() && !self.lists.values().any(|other| other == name)).unwrap_or_default();
        let mut all = format!("<text:list-style style:name=\"{name}\">");
        for level in 0..10.max(level + 1) {
            match key.1.iter().find(|one| one.0 == level) {
                Some((_, own)) => all += own,
                None if numbered => all += &ranks::leveling(level, &format!("%{}.", level + 1), Form::Decimal, &[], 360),
                None => all += &ranks::bulleted(level, ['•', '◦', '▪'][level % 3], 360),
            }
        }
        all += "</text:list-style>";
        ranks::signs(&all, &mut self.signs);
        self.more += &all;
        self.lists.insert(key, name.clone());
        name
    }

    fn table(&mut self, range: Range<usize>, depth: usize) {
        let of = self.of;
        let cell = |at: usize| match of.document.paragraphs[at].within[depth] { Frame::Cell(cell) => cell, _ => Cell { table: 0, row: 0, column: 0, down: 1, across: 1, head: false, align: Align::Own, face: 0, spread: 0, walls: 0 } };
        let mut cells: Vec<(Cell, Range<usize>)> = Vec::new();
        for at in range.clone() { let here = cell(at); match cells.last_mut() { Some((last, of)) if (last.row, last.column) == (here.row, here.column) => of.end = at + 1, _ => cells.push((here, at..at + 1)) } }
        let (rows, columns) = cells.iter().fold((0, 0), |(rows, columns), (cell, _)| (rows.max(cell.row + u32::from(cell.down)), columns.max(cell.column + cell.across)));
        let raw = of.document.containers.get(&cells[0].0.table).map_or("", String::as_str);
        let mut said = raw.splitn(4, '\n');
        let mut own = told(said.next().unwrap_or(""));
        let (count, words, ahead) = (said.next().and_then(|count| count.parse().ok()).unwrap_or(0usize), said.next(), said.next().unwrap_or(""));
        // How it is spread out: as the file says it, if that is how it is.
        let none = Spread::default();
        let columns_of = usize::from(columns);
        let spread = of.document.spread(cells[0].0.spread).filter(|own| own.columns.is_empty() || own.columns.len() == columns_of).unwrap_or(&none);
        let mut there = words.is_some_and(|words| crate::attributes::spread(words) == *spread) && count == columns_of;
        there &= homed(ahead, &|name| self.foreign(name)).is_none();
        let wide = if there { Vec::new() } else { guessed(&of.document, &cells, spread, columns_of, self.sizes.paper.text()) };
        // A page that begins with it.
        let page = self.paragraph(range.start).page.on();
        let style = value(&own, "table:style-name").filter(|name| self.styles.has(Family::Table, name)).map(String::from);
        let begins = style.as_ref().is_some_and(|name| self.styles.page(name));
        let master = self.master(range.start, Family::Table, style.as_deref().unwrap_or(""));
        let turned = page != begins || page && master.as_deref() != style.as_ref().and_then(|name| self.styles.master(Family::Table, name));
        if turned || !there || style.as_ref().is_some_and(|name| self.foreign(name)) {
            let mut parts = style.as_ref().map_or(Parts::default(), |name| self.styles.parts(Family::Table, name));
            if turned { self.begun_by(Family::Table, &mut parts, page, master.as_deref()); }
            if !there { spread::dressed(&mut parts, spread, &wide); }
            let name = self.make(Family::Table, parts);
            put(&mut own, "table:style-name", &name);
        }
        if value(&own, "table:name").is_none() { self.tables += 1; let name = self.table_name(); put(&mut own, "table:name", &name); }
        let _ = write!(self.out, "<table:table{}>", written(&own));
        if there { self.out.push_str(ahead); } else {
            let old = if count == columns_of { spread::columns(ahead, count) } else { Vec::new() };
            let new: Vec<Attributes> = wide.iter().enumerate().map(|(nth, wide)| {
                let mut own = old.get(nth).cloned().unwrap_or_default();
                let style = self.make(Family::Column, spread::column(*wide, spread.columns.is_empty()));
                self.home(&mut own);
                put(&mut own, "table:style-name", &style);
                own
            }).collect();
            for same in new.chunk_by(|a, b| a == b) { let mut own = same[0].clone(); if same.len() > 1 { put(&mut own, "table:number-columns-repeated", &same.len().to_string()); } let _ = write!(self.out, "<table:table-column{}/>", written(&own)); }
        }
        let heads = heads(cells.iter().map(|(cell, _)| *cell));
        if heads > 0 { self.out.push_str("<table:table-header-rows>"); }
        // How the cells of a column were before, for new ones.
        let mut faces = alloc::vec![0; usize::from(columns)];
        let usual = cells.iter().map(|(cell, _)| cell.face).find(|&face| face != 0).unwrap_or(0);
        let mut row_faces: Vec<Id> = alloc::vec![0; rows as usize];
        for (cell, _) in cells.iter().rev() { if cell.face != 0 { row_faces[cell.row as usize] = cell.face; } }
        let faces: Vec<Id> = cells.iter().map(|(cell, _)| {
            let column = &mut faces[usize::from(cell.column)];
            *column = if cell.face != 0 { cell.face } else if *column != 0 { *column } else { usual };
            *column
        }).collect();
        // What the file says of rows and cells, without the styles that this part of it has not.
        let mut told_of: BTreeMap<Id, (String, String)> = BTreeMap::from([(0, Default::default())]);
        for &face in faces.iter().chain(&row_faces) {
            told_of.entry(face).or_insert_with(|| {
                let (row, own) = match of.document.get(face) { Some(Thing::Style(both)) => both.split_once('\n').unwrap_or((both, "")), _ => ("", "") };
                let of = |raw: &str| { let mut own = told(raw); self.home(&mut own); written(&own) };
                (of(row), of(own))
            });
        }
        let mut of_columns = if count == columns_of { spread::columns(ahead, count) } else { Vec::new() };
        for own in &mut of_columns { self.home(own); }
        let ones: Vec<walled::One> = cells.iter().zip(&faces).map(|((cell, _), face)| walled::One { cell: *cell, row: &told_of[&row_faces[cell.row as usize]].0, own: &told_of[face].1, there: true }).collect();
        let looks = walled::given(self.styles, value(&own, "table:style-name").unwrap_or(""), &of_columns, &ones);
        let mut looked: BTreeMap<(String, Walls, Walls, bool), String> = BTreeMap::new();
        let mut nth = 0;
        for row in 0..rows {
            if heads > 0 && row == heads { self.out.push_str("</table:table-header-rows>"); }
            let end = nth + cells[nth..].iter().take_while(|(cell, _)| cell.row == row).count();
            let mut own = told(&told_of[&row_faces[row as usize]].0);
            let its = own.clone();
            if let Some(high) = cells[nth..end].first().map(|(cell, _)| of.document.walls(cell.walls).high).filter(|high| *high != looks[nth].high) {
                let style = self.make(Family::Row, walled::tall(self.styles, value(&own, "table:style-name").unwrap_or(""), high));
                put(&mut own, "table:style-name", &style);
            }
            let _ = write!(self.out, "<table:table-row{}>", written(&own));
            let mut column = 0usize;
            loop {
                let next = cells[nth..end].first().map_or(usize::from(columns), |(cell, _)| usize::from(cell.column));
                while column < next { self.out.push_str("<table:covered-table-cell/>"); column += 1; }
                let Some((cell, inside)) = cells[nth..end].first().cloned() else { break };
                let mut own = told(&told_of[&faces[nth]].1);
                let (is, want) = (looks[nth], Walls { high: looks[nth].high, ..of.document.walls(cell.walls) });
                nth += 1;
                // What a changed cell was worth is not what it says now.
                if inside.clone().any(|at| self.paragraph(at).origin.is_none()) { own.retain(|(name, _)| !name.contains("value") && name != "table:formula" && name != "office:currency"); }
                if is != want {
                    let name = walled::styled(&own, &its, of_columns.get(column));
                    let key = (name, is, want, cell.head);
                    let style = match looked.get(&key) { Some(style) => style.clone(), None => { let style = self.make(Family::Cell, walled::dressed(self.styles, &key.0, &is, &want, cell.head)); looked.insert(key, style.clone()); style } };
                    put(&mut own, "table:style-name", &style);
                }
                if cell.across > 1 { put(&mut own, "table:number-columns-spanned", &cell.across.to_string()); }
                if cell.down > 1 { put(&mut own, "table:number-rows-spanned", &cell.down.to_string()); }
                let _ = write!(self.out, "<table:table-cell{}>", written(&own));
                let around = core::mem::replace(&mut self.head, row < heads);
                self.blocks(inside, depth + 1, In::Cell, None, None);
                self.head = around;
                self.out.push_str("</table:table-cell>");
                for _ in 1..cell.across { self.out.push_str("<table:covered-table-cell/>"); }
                column += usize::from(cell.across);
            }
            self.out.push_str("</table:table-row>");
        }
        if heads > 0 && heads == rows { self.out.push_str("</table:table-header-rows>"); }
        self.out.push_str("</table:table>");
    }
    fn table_name(&mut self) -> String {
        loop { let name = format!("Table{}", self.tables); if !self.source.text.contains(&format!("table:name=\"{name}\"")) { return name; } self.tables += 1; }
    }

    // --- Styles ---

    /// The names of a style the file has, if it has it.
    fn face(&self, face: Id, family: Family) -> String {
        let Some(Thing::Style(name)) = self.of.document.get(face) else { return String::new() };
        let name = if family == Family::Text { name } else { bare(name) };
        if family == Family::Text || self.styles.has(family, name) { name.into() } else { String::new() }
    }
    fn dress(&mut self, name: &str) -> Dress {
        if let Some(dress) = self.dresses.get(name) { return *dress; }
        let dress = self.styles.dress(name);
        self.dresses.insert(name.into(), dress);
        dress
    }
    fn need(&mut self, family: Family, name: &str) { self.styles.needs(family, name, &mut self.needed); }

    /// The name of a style that says what is wanted, made of the one the file gives if that says something else; and what it
    /// says of words.
    fn style(&mut self, face: &str, want: Want) -> (String, Says) {
        let key = (self.way, String::from(face), want);
        if let Some(known) = self.paragraphs.get(&key) { return known.clone(); }
        let found = self.styled(face, key.2.clone());
        self.paragraphs.insert(key, found.clone());
        found
    }
    fn styled(&mut self, face: &str, want: Want) -> (String, Says) {
        let dress = self.dress(face);
        let (heading, code) = ((1..=6).contains(&want.kind), want.kind == 8);
        let kind = match dress.kind { Kind::Title => 7, Kind::Heading(level) => level, Kind::Code => 8, Kind::Rule => 9, Kind::Caption => SAID, _ => 0 };
        // The title of a list of contents may be of any style.
        let same = !face.is_empty() && want.kind == LISTING || !face.is_empty() && kind == want.kind && (heading || dress.quote == want.quote) && want.head.is_none_or(|head| head == dress.head);
        let stood = self.styles.stood(face);
        let lacks = self.lacks(&want, &stood);
        let ends = !code || dress.ends == want.ends.unwrap_or(dress.ends);
        // Words in other letters than its own cannot say so themselves.
        let fixed = !code && (dress.says.on & CODE != 0 && want.words || dress.says.font.is_some() && want.letters);
        let sized = !code && dress.says.size.is_some() && want.sizes;
        let spaced = !code && dress.says.apart.is_some() && want.apart;
        // That a page begins there is said of it alone, or by its style with a name.
        let turns = want.stand.page.is_some();
        let paged = if turns { dress.page && !want.page } else { dress.page != want.page } || want.page && want.master.as_deref() != self.styles.master(Family::Paragraph, face);
        let listed = want.count.is_none_or(|want| want == ranks::has_numbers(heading, self.styles.counts(face)));
        if same && listed && !fixed && !sized && !spaced && lacks == Lacks::default() && !paged && ends && goes(&want, &stood) && want.walls.is_none_or(|walls| walls == stood.walls) && !self.foreign(face) { return (face.into(), dress.says); }
        let base = if same { String::new() } else {
            match want.kind {
                7 => self.sheet(TITLE), SAID => self.sheet(CAPTION), 8 => self.sheet(CODES), 9 => "Horizontal_20_Line".into(), level @ 1..=6 => self.sheet(HEADING + usize::from(level) - 1),
                LISTING => "Contents_20_Heading".into(),
                _ if want.quote => self.sheet(QUOTE),
                _ => match want.within.style(want.head == Some(true)) { Some(name) => name.into(), None => self.sheet(BODY) },
            }
        };
        let (mut parts, mut dress) = if same { (self.styles.parts(Family::Paragraph, face), dress) } else {
            self.need(Family::Paragraph, &base);
            // What the paragraph itself said of its words stays, if the style with a name was all that is wrong.
            let old = self.styles.parts(Family::Paragraph, face);
            let mut parts = Parts { own: alloc::vec![("style:parent-style-name".into(), base.clone())], ..Parts::default() };
            if !face.is_empty() && value(&old.own, "style:name").is_some() { (parts.words, parts.within) = (old.words, old.within); }
            let of = self.dress(&base);
            (parts, Dress { says: dress.says, ..of })
        };
        let other = want.page && want.master.as_deref() != self.styles.mastered(Family::Paragraph, &parts);
        if other || if turns { dress.page && !want.page } else { dress.page != want.page } { self.begun_by(Family::Paragraph, &mut parts, want.page && !turns, want.master.as_deref().filter(|_| want.page)); }
        ranks::listed(&mut parts.own, want.count, heading, self.styles);
        if let Some(walls) = &want.walls {
            let (old, is) = (parts.clone(), self.styles.around(&parts));
            if is != *walls { walled::surrounded(&mut parts.block, &|names| self.styles.told(&old, names), &is, walls); }
        }
        self.stand(&mut parts, &want);
        // Its tabs go where those of its style do, or there are stops of its own.
        if !goes(&want, &self.styles.stands(&parts)) { looks::unled(&mut parts.inside); }
        if let Some((stops, by)) = want.stops.as_ref().filter(|_| !goes(&want, &self.styles.stands(&parts))) { looks::led(&mut parts.inside, &stops::shifted(stops::all(stops), *by), self.point); }
        if fixed { drop(&mut parts.words, &FONTS); (dress.says.on, dress.says.font) = (dress.says.on & !CODE, None); }
        if sized { drop(&mut parts.words, &LARGE); dress.says.size = None; }
        if spaced { drop(&mut parts.words, &[looks::APART]); dress.says.apart = None; }
        if let Some(ends) = want.ends.filter(|ends| code && *ends != dress.ends) { put(&mut parts.block, "fo:margin-bottom", if ends { END } else { "0in" }); }
        // Nothing of its own: the style with a name is enough.
        let own = parts.own.iter().any(|(name, _)| !matches!(name.as_str(), "style:name" | "style:family" | "style:parent-style-name"));
        let parent = value(&parts.own, "style:parent-style-name").unwrap_or("").to_string();
        if !own && parts.block.is_empty() && parts.words.is_empty() && parts.inside.is_empty() && parts.within.is_empty() && parts.rest.is_empty() { return (parent, dress.says); }
        (self.make(Family::Paragraph, parts), dress.says)
    }

    // A page begins with something, one of that kind if one is named, or none does.
    fn begun_by(&self, family: Family, parts: &mut Parts, page: bool, master: Option<&str>) {
        drop(&mut parts.own, &[MASTER]);
        drop(&mut parts.block, &["fo:break-before"]);
        // Where pages are numbered anew is said along with a kind of pages.
        if master.is_none() { drop(&mut parts.block, &["style:page-number"]); }
        match (master, self.styles.mastered(family, parts).is_some()) {
            (Some(name), _) => put(&mut parts.own, MASTER, name),
            (None, true) => put(&mut parts.own, MASTER, ""),
            _ => {}
        }
        if page && master.is_none() { put(&mut parts.block, "fo:break-before", "page"); }
    }
    // What a paragraph of a style that is so has otherwise than it is to be.
    fn lacks(&mut self, want: &Want, stood: &Stood) -> Lacks { let shown = self.shown(&stood.name, want.quote); want.stand.lacks(want.own, want.align, want.page, &shown, stood) }
    // What a paragraph says itself is said beside its style with a name, if that has it otherwise.
    fn stand(&mut self, parts: &mut Parts, want: &Want) {
        let styles = self.styles;
        let first = self.lacks(want, &styles.stands(parts));
        if first == Lacks::default() { return; }
        // It may be only itself that says something else.
        let gone = first.gone(want.own, want.align);
        looks::unsaid(&mut parts.block, &gone);
        if gone.size.is_some() { looks::large(&mut parts.words, None); }
        if let Some(close) = self.lacks(want, &styles.stands(parts)).close {
            drop(&mut parts.block, &[CLOSE]);
            if close { looks::unsaid(&mut parts.block, &Stand { above: Some(0), below: Some(0), ..Stand::default() }); }
            if self.lacks(want, &styles.stands(parts)).close.is_some() { put(&mut parts.block, CLOSE, if close { "true" } else { "false" }); }
        }
        let says = self.lacks(want, &styles.stands(parts)).says;
        // A kind of pages that a style asks for begins one too.
        if says.page == Some(false) { put(&mut parts.own, "style:master-page-name", ""); }
        if says.size.is_some() { drop(&mut parts.words, &LARGE); looks::large(&mut parts.words, says.size); }
        // What is said of its sides is where the lines are, outside the words.
        let [left, right] = styles.aside(parts);
        let says = want.stand.told(says);
        looks::said_of(&mut parts.block, &Stand { left: says.left.map(|own| own.saturating_sub(left)), right: says.right.map(|own| own.saturating_sub(right)), ..says });
    }
    // How a style of the file looks.
    fn shown(&mut self, name: &str, quote: bool) -> Rc<Shown> {
        let key = (String::from(name), quote);
        if let Some(known) = self.shown.get(&key) { return known.clone(); }
        let shown = Rc::new(self.book.shown(name, quote));
        self.shown.insert(key, shown.clone());
        shown
    }
    // How the words of a paragraph look of which nothing is said; `name`: its style, which may be a new one.
    fn ground(&mut self, at: usize, name: &str) -> Rc<Grounds> {
        let (all, nth) = self.whole(at, true);
        let of = &all[nth];
        let named = self.bases.get(name).cloned().unwrap_or_else(|| self.styles.of(name).0);
        let (sort, own, quote) = (sort(of), allowed(of, of.own), matches!(of.within.last(), Some(Frame::Quote(_))));
        let key = (named, sort, usual::noted(of), own.lacks());
        if let Some(known) = self.grounds.get(&key) { return known.clone(); }
        let (shown, typeface) = (self.shown(&key.0, quote), self.book.typeface(&self.names[sort]));
        let found = Rc::new(Grounds::new(self.grounds.len(), Ground::of(self.table, of, &shown, typeface.as_ref(), None)));
        self.grounds.insert(key, found.clone());
        found
    }

    // The style of a kind: the one that most of the text has, or the one that programs know.
    fn sheet(&self, sort: usize) -> String { let own = &self.names[sort]; if self.way == Way::Strict || own.is_empty() { standard()[sort].clone() } else { own.clone() } }

    /// The name of a style that is so: a new one, if none was made yet.
    fn make(&mut self, family: Family, mut parts: Parts) -> String {
        drop(&mut parts.own, &["style:name", "style:family"]);
        self.home(&mut parts.own);
        drop(&mut parts.words, &["officeooo:rsid", "officeooo:paragraph-rsid"]);
        let (group, block, prefix) = match family { Family::Paragraph => ("paragraph", "paragraph", "WP"), Family::Text => ("text", "text", "WT"), Family::Table => ("table", "table", "WTable"), Family::Column => ("table-column", "table-column", "WColumn"), Family::Row => ("table-row", "table-row", "WRow"), Family::Cell => ("table-cell", "table-cell", "WCell"), Family::Frame => ("graphic", "graphic", "WFrame") };
        let mut body = String::new();
        let mut element = |name: &str, own: &Attributes, inside: &str| if !own.is_empty() || !inside.is_empty() { let _ = write!(body, "<style:{name}-properties{}", written(own)); if inside.is_empty() { body.push_str("/>"); } else { let _ = write!(body, ">{inside}</style:{name}-properties>"); } };
        if family != Family::Text { element(block, &parts.block, &parts.inside); }
        // Of a frame's words the rest says it.
        if family != Family::Frame { element("text", &parts.words, &parts.within); }
        body.push_str(&parts.rest);
        let key = (family, format!("{} style:family=\"{group}\">{body}", written(&parts.own)));
        if let Some(name) = self.made.get(&key) { return name.clone(); }
        let count = self.made.keys().filter(|(other, _)| *other == family).count();
        let name = (count + 1..).map(|nth| self.signed(format!("{prefix}{nth}"))).find(|name| !self.styles.has(family, name) && !self.made.values().any(|other| other == name)).unwrap_or_default();
        let _ = write!(self.more, "<style:style style:name=\"{name}\"{}</style:style>", key.1);
        if family == Family::Paragraph { self.bases.insert(name.clone(), value(&parts.own, "style:parent-style-name").map_or(String::new(), |name| self.styles.of(name).0)); }
        self.made.insert(key, name.clone());
        name
    }

    /// The styles that make words look so, each within the one before it.
    fn looks(&mut self, look: &Look, base: Says, ground: &Grounds) -> Vec<String> {
        let names = self.face(look.face, Family::Text);
        let key = (names.clone(), Look { link: 0, object: 0, face: 0, said: 0, change: 0, ..*look }, base, ground.nth * 2 + usize::from(look.object != 0), self.way == Way::Strict);
        if let Some(known) = self.words.get(&key) { return known.clone(); }
        let known: Vec<String> = names.split(' ').filter(|name| !name.is_empty() && self.styles.has(Family::Text, name)).map(String::from).collect();
        let ground = ground.of(look, false);
        let mut found = self.dressed(look, base, known.clone(), ground).or_else(|| self.dressed(look, base, Vec::new(), ground)).unwrap_or_default();
        for name in &mut found {
            if !self.foreign(name) { continue; }
            let parts = self.styles.parts(Family::Text, name);
            *name = match value(&parts.own, "style:parent-style-name") { Some(parent) if parts.words.is_empty() && parts.within.is_empty() => parent.into(), _ => self.make(Family::Text, parts) };
        }
        self.words.insert(key, found.clone());
        found
    }
    fn dressed(&mut self, look: &Look, base: Says, mut names: Vec<String>, ground: &Ground) -> Option<Vec<String>> {
        let styles = self.styles;
        let over = |names: &[String]| names.iter().fold(base, |says, name| says.with(styles.look(name)));
        if ground.fits(&over(&names), look) { return Some(names); }
        let inner = names.pop();
        let outer = over(&names);
        let mut parts = inner.as_ref().map_or(Parts::default(), |name| styles.parts(Family::Text, name));
        let parent = |parts: &Parts| value(&parts.own, "style:parent-style-name").map_or(Says::default(), |name| styles.look(name));
        // One thing after another: first it is left to the styles around, and then said.
        let says = |parts: &mut Parts, names: &[&str], right: &dyn Fn(Says) -> bool, own: &[(&str, &str)]| {
            if right(outer.with(styles.said(parts))) { return; }
            drop(&mut parts.words, names);
            if right(outer.with(parent(parts)).with(styles.own(parts))) { return; }
            for (name, value) in own { put(&mut parts.words, name, value); }
        };
        let mark = |mark: Marks| look.marks & mark != 0;
        let is = |of: Marks| move |says: Says| ground.marked(&says, look, of);
        let lettered = |parts: &Parts| ground.letters(&outer.with(styles.said(parts)), look);
        if !lettered(&parts) {
            drop(&mut parts.words, &FONTS);
            if !mark(CODE) && !lettered(&parts) && parent(&parts).on & CODE != 0 { drop(&mut parts.own, &["style:parent-style-name"]); }
            if mark(CODE) && !lettered(&parts) && value(&parts.own, "style:parent-style-name").is_none() { self.need(Family::Text, "Source_20_Text"); put(&mut parts.own, "style:parent-style-name", "Source_20_Text"); }
            if !lettered(&parts) { let (font, typeface) = ground.font(look); for (name, said) in styles.typeface(typeface.unwrap_or(&self.letters[font as usize]), font) { put(&mut parts.words, &name, &said); } }
        }
        let size = points(ground.size(look)) + "pt";
        let sizes = ["fo:font-size", "style:font-size-asian", "style:font-size-complex"].map(|name| (name, size.as_str()));
        says(&mut parts, &LARGE, &|says| ground.large(&says, look), &sizes);
        says(&mut parts, &[looks::APART], &|says| ground.spaced(&says, look), &[(looks::APART, &looks::spaced(ground.apart(look)))]);
        let weight = if ground.wants(look, STRONG) != 0 { "bold" } else { "normal" };
        says(&mut parts, &["fo:font-weight", "style:font-weight-asian", "style:font-weight-complex"], &is(STRONG), &[("fo:font-weight", weight), ("style:font-weight-asian", weight), ("style:font-weight-complex", weight)]);
        let slant = if ground.wants(look, EMPHASIS) != 0 { "italic" } else { "normal" };
        says(&mut parts, &["fo:font-style", "style:font-style-asian", "style:font-style-complex"], &is(EMPHASIS), &[("fo:font-style", slant), ("style:font-style-asian", slant), ("style:font-style-complex", slant)]);
        says(&mut parts, &looks::UNDER, &is(UNDERLINE), looks::under(ground.wants(look, UNDERLINE) != 0));
        let line = if mark(STRUCK) { &[("style:text-line-through-style", "solid"), ("style:text-line-through-type", "single")][..] } else { &[("style:text-line-through-style", "none"), ("style:text-line-through-type", "none")][..] };
        says(&mut parts, &["style:text-line-through-style", "style:text-line-through-type", "style:text-line-through-width", "style:text-line-through-color", "style:text-line-through-mode", "style:text-line-through-text"], &is(STRUCK), line);
        says(&mut parts, &["style:text-position"], &is(RAISED | LOWERED), &[("style:text-position", if mark(RAISED) { "super 58%" } else if mark(LOWERED) { "sub 58%" } else { "0% 100%" })]);
        let wants = ground.wants(look, CAPITALS | SMALL);
        says(&mut parts, &["fo:text-transform", "fo:font-variant"], &is(CAPITALS | SMALL), &[("fo:font-variant", if wants & SMALL != 0 { "small-caps" } else { "normal" }), ("fo:text-transform", if wants & CAPITALS != 0 { "uppercase" } else { "none" })]);
        let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
        let ink = ground.ink(look).map_or(("style:use-window-font-color", "true".to_string()), |ink| ("fo:color", hex(ink)));
        if !ground.inked(&outer.with(styles.said(&parts)), look) { parts.within.clear(); }
        says(&mut parts, &["fo:color", "style:use-window-font-color", "loext:opacity", "loext:theme-color", "loext:color-lum-mod", "loext:color-lum-off"], &|says| ground.inked(&says, look), &[(ink.0, &ink.1)]);
        let paper = look.behind.map_or("transparent".to_string(), hex);
        says(&mut parts, &["fo:background-color", "loext:char-shading-value"], &|says| says.behind.flatten() == look.behind, &[("fo:background-color", &paper)]);
        if !ground.fits(&outer.with(styles.said(&parts)), look) { return None; }
        drop(&mut parts.own, &["style:name", "style:family"]);
        drop(&mut parts.words, &["officeooo:rsid"]);
        if !parts.words.is_empty() || !parts.within.is_empty() { names.push(self.make(Family::Text, parts)); } else if let Some(parent) = value(&parts.own, "style:parent-style-name") { names.push(parent.into()); }
        Some(names)
    }

    // --- Words ---

    fn rich(&mut self, rich: &Rich, own: (Says, Rc<Grounds>), parts: &[(usize, Option<(Says, Rc<Grounds>)>)]) {
        let of = self.of;
        let (mut link, len) = (0, rich.text.len());
        // Words that look the same may be of two paragraphs.
        let cut = |(range, look): (Range<usize>, Look)| {
            let mut at = range.start;
            let mut ends: Vec<usize> = parts.iter().map(|(end, _)| *end).filter(|end| *end > range.start && *end < range.end).collect();
            ends.dedup();
            ends.push(range.end);
            ends.into_iter().map(move |end| (core::mem::replace(&mut at, end)..end, look))
        };
        for (range, look) in rich.spans().flat_map(cut) {
            if look.link != link {
                if link != 0 { self.out.push_str("</text:a>"); }
                link = look.link;
                if let Some(Thing::Link { to, title }) = of.document.get(link) { self.link(link, to, title); }
            }
            let (base, ground) = parts.iter().find(|(end, _)| range.start < *end).and_then(|(_, part)| part.as_ref()).unwrap_or(&own);
            let names = self.looks(&look, *base, ground);
            for name in &names { let _ = write!(self.out, "<text:span text:style-name=\"{}\">", escaped(name)); }
            if look.object == 0 { self.say(&rich.text[range.clone()], range.end == len); } else { for _ in rich.text[range].chars() { self.object(look.object); } }
            for _ in &names { self.out.push_str("</text:span>"); }
        }
        if link != 0 { self.out.push_str("</text:a>"); }
    }

    fn link(&mut self, id: Id, to: &str, title: &str) {
        let mut own = self.of.document.originals.get(&id).map_or(Attributes::new(), |raw| told(raw));
        self.home(&mut own);
        if own.is_empty() {
            self.need(Family::Text, "Internet_20_link");
            own.push(("xlink:type".into(), "simple".into()));
            own.push(("text:style-name".into(), "Internet_20_link".into()));
        }
        put(&mut own, "xlink:href", &escaped(&placed(to, self.has)));
        if title.is_empty() { drop(&mut own, &["office:title", "office:name"]); } else if value(&own, "office:title").or(value(&own, "office:name")) != Some(&escaped(title)) {
            // LibreOffice knows only the second one.
            put(&mut own, "office:title", &escaped(title));
            put(&mut own, "office:name", &escaped(title));
        }
        let _ = write!(self.out, "<text:a{}>", written(&own));
    }

    // Characters; `last`: nothing comes after them in the paragraph.
    fn say(&mut self, text: &str, last: bool) {
        let mut left = text;
        while let Some(c) = left.chars().next() {
            let spaces = left.len() - left.trim_start_matches(' ').len();
            if spaces > 0 {
                left = &left[spaces..];
                let plain = !self.gap && !(last && left.is_empty());
                if plain { self.out.push(' '); }
                match spaces - usize::from(plain) { 0 => {} 1 => self.out.push_str("<text:s/>"), more => { let _ = write!(self.out, "<text:s text:c=\"{more}\"/>"); } }
                self.gap = true;
                continue;
            }
            left = &left[c.len_utf8()..];
            match c {
                '\t' => { self.out.push_str("<text:tab/>"); self.gap = true; }
                HARD => { self.out.push_str("<text:line-break/>"); self.gap = true; }
                c => { escape(c.encode_utf8(&mut [0; 4]), &mut self.out); self.gap = false; }
            }
        }
    }

    // What the file calls a number: as it did, if no other one is called so.
    fn called(&mut self, of: &str, own: Option<&str>) -> String {
        if let Some(own) = own.filter(|own| !own.is_empty() && !self.called.contains(*own)) { self.called.insert(own.into()); return own.into(); }
        loop {
            let name = format!("ref{of}{}", self.calls);
            self.calls += 1;
            if !self.known.contains(&name) && self.called.insert(name.clone()) { return name; }
        }
    }
    fn object(&mut self, id: Id) {
        let of = self.of;
        let raw = of.document.originals.get(&id).map(String::as_str);
        match of.document.get(id) {
            // After it a space is said in a way that no program takes for one with a space before it.
            Some(Thing::Kept(kept)) => { self.out.push_str(&kept.file); self.gap |= kept.what != COMMENT && kept.what != CHANGE; return; }
            Some(Thing::Count(count)) => self.out.push_str(match count { Count::Page => "<text:page-number text:select-page=\"current\">1</text:page-number>", Count::Pages => "<text:page-count>1</text:page-count>" }),
            Some(Thing::Nth { of: series, is }) => { let name = self.called(series, raw); self.out.push_str(&captions::sequence(series, &name, &crate::series::shown(*is))); }
            Some(Thing::Refer { to, by, is }) => { let says = raw.and_then(|raw| raw.split_once('\0')).map_or_else(|| refers::says(to, *by), |(says, _)| says.into()); self.out.push_str(&refers::written(&says, is)); }
            Some(image @ Thing::Image { .. }) => self.picture(id, image, of.stands.get(&id).copied().unwrap_or_default(), raw),
            Some(Thing::Note(name)) => {
                match raw {
                    // Its number is the one it has now; a sign of its own stays.
                    Some(raw) => match find(&format!("{raw}</text:note>"), "text:note-citation").filter(|found| !raw[found.tag.clone()].contains("text:label")) { Some(found) => self.out.extend([&raw[..found.inside.start], name, &raw[found.inside.end..]]), None => self.out.push_str(raw) },
                    None => { let _ = write!(self.out, "<text:note text:id=\"wftn{name}\" text:note-class=\"footnote\"><text:note-citation>{name}</text:note-citation>"); }
                }
                self.out.push_str("<text:note-body>");
                if let Some(range) = of.notes.get(&id) { let (around, paper) = (self.gap, self.sizes.paper); self.sizes.paper = self.sheets.things.get(&id).copied().unwrap_or(paper); self.blocks(range.clone(), 1, In::Note, None, None); (self.gap, self.sizes.paper) = (around, paper); }
                self.out.push_str("</text:note-body></text:note>");
            }
            Some(Thing::Box(_)) => self.boxed(id, raw),
            _ => {}
        }
        self.gap = false;
    }

    // A box with its words, which are paragraphs like others.
    fn boxed(&mut self, id: Id, raw: Option<&str>) {
        let of = self.of;
        let (Some(own), Some(range)) = (of.looks.get(&id), of.boxes.get(&id)) else { return };
        let (before, behind) = match raw.and_then(|raw| Some((raw, boxes::words(raw)?))) {
            Some((raw, at)) => {
                let was = boxes::look(raw, self.styles, &self.sizes.was(id, raw));
                let same = boxes::same(&was, own);
                // LibreOffice takes one whose style is made from no other one for a drawing, which has no tables and other lines.
                let drawing = boxes::bare(raw, self.styles) && (!same || of.document.paragraphs[range.clone()].iter().any(|p| p.within.iter().any(|frame| matches!(frame, Frame::Cell(_)))));
                let [frame, body] = ["draw:frame", "draw:text-box"].map(|name| find(raw, name).map_or(0..0, |found| found.tag));
                (if same && !drawing { String::from(&raw[..at.start]) } else { self.framed([&raw[frame.clone()], &raw[frame.end..body.start], &raw[body]], Some(&was).filter(|_| !drawing), own) }, &raw[at.end..])
            }
            None => (self.framed([""; 3], None, own), "</draw:text-box></draw:frame>"),
        };
        self.out.push_str(&before);
        let around = self.gap;
        self.blocks(range.clone(), 1, In::Box, None, None);
        self.gap = around;
        self.out.push_str(behind);
    }
    // What stands before its words: the two tags, with what is between them; `was`: how it looked, if its style is to be kept.
    fn framed(&mut self, [frame, between, body]: [&str; 3], was: Option<&Boxed>, own: &Boxed) -> String {
        let of = |tag: &str| first(tag).map_or(Attributes::new(), |tag| attributes(&tag));
        let (mut frame, mut body) = (of(frame), of(body));
        let name = value(&frame, "draw:style-name").map(String::from).unwrap_or_default();
        let (site, walls) = (was.is_none_or(|was| was.site != own.site), was.is_none_or(|was| Walls { high: own.walls.high, ..was.walls } != own.walls));
        if site || walls {
            let mut parts = if was.is_some() { self.styles.parts(Family::Frame, &name) } else {
                self.need(Family::Frame, "Frame");
                drop(&mut frame, &["draw:text-style-name"]);
                Parts { own: alloc::vec![("style:parent-style-name".into(), "Frame".into())], ..Parts::default() }
            };
            if site { stood(&mut frame, &mut parts.block, Some(&own.site)); }
            if walls { boxes::dressed(&mut parts, self.styles, &name, was.map(|was| &was.walls), &own.walls); }
            let name = self.make(Family::Frame, parts);
            put(&mut frame, "draw:style-name", &name);
        }
        boxes::sized(&mut frame, &mut body, was, own);
        format!("<draw:frame{}>{between}<draw:text-box{}>", written(&frame), written(&body))
    }

    /// `width`: hundredths of the text's; 0: its own; `site`: where it stands; `pose`: how it is shown.
    fn picture(&mut self, id: Id, image: &Thing, (width, site, pose): Shows, raw: Option<&str>) {
        let Thing::Image { from, words, title, .. } = image else { return };
        let homed = raw.and_then(|raw| homed(raw, &|name| self.foreign(name)));
        let raw = homed.as_deref().or(raw);
        let (mut own, mut same) = (Attributes::new(), false);
        let known = self.sizes.own(from);
        let (part, stands, was) = raw.map(|raw| reading::drawn(raw, self.styles, &self.sizes.was(id, raw), known).shows(self.sizes.paper.text(), known)).unwrap_or_default();
        // The picture itself may be the one that was there.
        let mut inside = String::new();
        if let Some(raw) = raw {
            let frame = find(raw, "draw:frame");
            if let Some(tag) = frame { own = told(raw[tag.tag.clone()].trim_start_matches("<draw:frame").trim_end_matches('>')); }
            if let (Some(old), Some(found)) = (reading::image(raw, self.has), find(raw, "draw:image")) {
                if matches!(&old, Thing::Image { from: old, .. } if old == from) {
                    same = part == width && !(width > 0 && self.sizes.turned(id, raw)) && (was.cut, was.high) == (pose.cut, pose.high);
                    if same && stands == site && was == pose && old == *image { self.out.push_str(raw); return; }
                    inside.push_str(&raw[found.whole]);
                }
            }
        }
        if inside.is_empty() {
            drop(&mut own, &["svg:width", "svg:height"]);
            let _ = write!(inside, "<draw:image xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>", escaped(&placed(from, self.has)));
        }
        if own.is_empty() { own.push(("text:anchor-type".into(), "as-char".into())); }
        let turns = was.turn != pose.turn || pose.turn > 0 && (!same || stands != site);
        // What is cut away is told in lengths of that picture.
        let dressed = (was.cut, was.mirrored) != (pose.cut, pose.mirrored) || was.turn == 0 && pose.turn > 0 || pose.cut != [0; 4] && !same;
        if stands != site || dressed || turns && site.is_some() {
            same &= stands == site;
            let mut parts = value(&own, "draw:style-name").map_or_else(Parts::default, |name| self.styles.parts(Family::Frame, name));
            if stands != site || turns && site.is_some() { stood(&mut own, &mut parts.block, site.as_ref()); }
            if dressed {
                put(&mut parts.block, "style:mirror", if pose.mirrored { "horizontal" } else { "none" });
                let side = |nth: usize, of: f32| format!("{:.4}in", f32::from(pose.cut[nth]) / 1000.0 * of);
                if let Some(own) = known { put(&mut parts.block, "fo:clip", &format!("rect({}, {}, {}, {})", side(0, own.inches.1), side(1, own.inches.0), side(2, own.inches.1), side(3, own.inches.0))); }
            }
            let name = self.make(Family::Frame, parts);
            put(&mut own, "draw:style-name", &name);
        }
        if !same {
            drop(&mut own, &["style:rel-width", "style:rel-height"]);
            // As the file has its sides, if it has them.
            let sides = (value(&own, "svg:width").map_or(0.0, inches), value(&own, "svg:height").map_or(0.0, inches));
            let high = |wide: f32| if sides.0 > 0.0 && sides.1 > 0.0 && (was.cut, was.high) == (pose.cut, pose.high) { Some(wide * sides.1 / sides.0) } else { self.sizes.high(from, wide, &pose) };
            // Without a size LibreOffice shows it as a small square.
            if let Some((wide, high)) = self.sizes.wide(from, width, &pose).and_then(|wide| Some((wide, high(wide)?))) {
                put(&mut own, "svg:width", &format!("{wide:.4}in"));
                put(&mut own, "svg:height", &format!("{:.4}in", high.max(0.01)));
            }
            // Only among words it is a part of the text's width: elsewhere one of the sheet's.
            if width > 0 && pose.turn == 0 && value(&own, "text:anchor-type") == Some("as-char") { put(&mut own, "style:rel-width", &format!("{width}%")); put(&mut own, "style:rel-height", "scale"); }
        }
        if turns { turned(&mut own, &pose, site.as_ref()); }
        let _ = write!(self.out, "<draw:frame{}>{inside}", written(&own));
        if !title.is_empty() { let _ = write!(self.out, "<svg:title>{}</svg:title>", escaped(title)); }
        if !title.is_empty() || !words.is_empty() { let _ = write!(self.out, "<svg:desc>{}</svg:desc>", escaped(words)); }
        self.out.push_str("</draw:frame>");
    }
}

/// A frame says how it is turned: around its own corner, and then where that is.
fn turned(own: &mut Attributes, pose: &Pose, site: Option<&Site>) {
    let sides = (value(own, "svg:width").map_or(0.0, inches), value(own, "svg:height").map_or(0.0, inches));
    drop(own, &["draw:transform", "svg:x", "svg:y"]);
    let (corner, far) = (pose.corner(sides), |tenths: i16| site::inches(tenths));
    // Among the words it stands on their line.
    let (x, y) = match site { None => (0.0, -pose.around(sides).1), Some(site) => (if let Across::At(n) = site.across { far(n) } else { 0.0 }, match site.down { Down::Lower(n) | Down::Sheet(n) => far(n) }) };
    if pose.turn > 0 {
        // Its width is no part of the text's, which would be that of all of it.
        drop(own, &["style:rel-width", "style:rel-height"]);
        put(own, "draw:transform", &format!("rotate ({:.6}) translate ({:.4}in {:.4}in)", -f32::from(pose.turn) / 1800.0 * core::f32::consts::PI, x + corner.0, y + corner.1));
    } else if let Some(site) = site {
        if matches!(site.across, Across::At(_)) { put(own, "svg:x", &format!("{x:.4}in")); }
        if !matches!(site.down, Down::Lower(0)) { put(own, "svg:y", &format!("{y:.4}in")); }
    }
}

/// A frame says that it stands there, with `says` of its style.
fn stood(own: &mut Attributes, says: &mut Attributes, site: Option<&Site>) {
    drop(says, &["fo:margin", "fo:margin-left", "fo:margin-right", "fo:margin-top", "fo:margin-bottom", "style:number-wrapped-paragraphs", "style:horizontal-rel", "style:horizontal-pos", "style:vertical-pos", "style:vertical-rel", "style:wrap", "style:run-through", "style:flow-with-text"]);
    drop(own, &["svg:x", "svg:y"]);
    put(own, "text:anchor-type", if site.is_none() { "as-char" } else { "char" });
    let far = |tenths: i16| format!("{:.4}in", site::inches(tenths));
    let mut all = alloc::vec![("style:vertical-pos", "top"), ("style:vertical-rel", "baseline")];
    if let Some(site) = site {
        let across = match site.across { Across::Left => "left", Across::Middle => "center", Across::Right => "right", Across::At(n) => { put(own, "svg:x", &far(n)); "from-left" } };
        let (down, of) = match site.down { Down::Lower(0) => ("top", "paragraph"), Down::Lower(n) => { put(own, "svg:y", &far(n)); ("from-top", "paragraph") } Down::Sheet(n) => { put(own, "svg:y", &far(n)); ("from-top", "page") } };
        all = alloc::vec![("style:vertical-pos", down), ("style:vertical-rel", of), ("style:horizontal-pos", across), ("style:horizontal-rel", "paragraph")];
        all.push(("style:wrap", match site.wrap { Wrap::Both => "parallel", Wrap::Left => "left", Wrap::Right => "right", Wrap::Apart => "none", Wrap::Over | Wrap::Behind => "run-through" }));
        // As far from the words as it is on the pages here; at an edge of the text it touches that.
        let [left, right] = [Across::Left, Across::Right].map(|edge| if site.wrap.takes() && site.across != edge { "0.125in" } else { "0in" });
        all.extend([("style:number-wrapped-paragraphs", "no-limit"), ("fo:margin-left", left), ("fo:margin-right", right), ("fo:margin-top", "0in"), ("fo:margin-bottom", if site.wrap.takes() { "0.0556in" } else { "0in" })]);
        if !site.wrap.takes() { all.push(("style:run-through", if site.wrap == Wrap::Behind { "background" } else { "foreground" })); }
    }
    for (name, value) in all { put(says, name, value); }
}

fn joined(a: &[Frame], b: &[Frame], depth: usize) -> bool { shared(a, b) >= depth }
