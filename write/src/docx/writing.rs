//! A document written as a `.docx` text: the blocks nobody changed are the file's own, byte for byte, and the others are written
//! anew with what the file says of them. What was written is read again and compared; what says something else then is written
//! with less of the file's own.
use super::{blank, captions, cells, contents, looks, refers};
use super::ends::Plan;
use super::package::{packed, part_of, program, spaces, Leads, Stretches, Texts, PARTS};
use super::reading::{deleted, image, noted, over, parsed, shown, sides, stated, styled, EMUS};
use super::styles::{called, inside, marker, Dress, Family, Styles};
use super::ranks::{self, Rank, Ranks};
use super::{numbering, remarks, section, spread, Around};
use crate::comments::{gathered, COMMENT};
use crate::contents::Paged;
use crate::doc::*;
use crate::ends::{copy, End, Shown as Which, ENDS};
use crate::headings::{plain, LEVELS};
use crate::office::xml::{added, children, closing, escape, escaped, find, first, ordered, spaced};
use crate::office::{among, fitted_beside, heads, spoken, uncolumned, Fitted, Written, BOXES, LARGEST, LONG, REFERRED, UNSTYLED};
use crate::office::ranks::{twice, UNCOUNTED};
use crate::office::captions::{had, Series};
use crate::office::looks::{same, used, Book, Look as Shown, Names, Put, Puts, Stands};
use crate::office::own::{close, foretold, inked, led, reckoned, single, Ground, Grounds, Inks, Lacks, Place};
use crate::stops::{self, Stops};
use crate::paper::Paper;
use crate::sheets;
use crate::pictures::Said as Stated;
use crate::pose::Pose;
use crate::site::{Across, Down, Site, Wrap};
use crate::tables::guessed;
use crate::styles::{allowed, sort, Says, Styles as Looks, BODY, CAPTION, CODE as CODES, HEADING, QUOTE, TITLE};
use crate::usual;
use crate::pictures::{Heads, Load, Pictures, Sizes, ROOMLESS};
use crate::walls::{self, High, Told, Walls};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::Range;
use mind::numbers::{Numbers, LEVELS as DEEPEST};
use crate::signs;
use mind::package::{owned, said, Files};
use mind::xml::{Event, Reader};

/// How a group of paragraphs is written: as the file has it, anew with what the file says of it, or so that all is said anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Way { Raw, Kept, Strict }
/// Paragraphs that are written together: one, a table, a note, or a block of the file.
struct Group { range: Range<usize>, block: usize, of: Story, way: Way }
/// The text they are in: the document's own, that of a note or of a box, or that of a head or a foot of pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Story { Body, Box(Id), Note(Id), End(usize) }

/// How often it is tried with some of it written otherwise, before all is.
const TRIES: usize = 12;
/// How near, in twentieths of a point, words may begin that the reader takes for those under an item, and how much of that is no difference.
const NEAR: i32 = 30;
/// How far the sign of an item stands before its words.
const HANGING: i32 = 360;
/// The numbers of new changes come after this one: those of the file are small.
const TURNS: usize = 1_000_000;
/// The room after a paragraph that has some.
const ROOM: u16 = 160;

pub const PARAGRAPH: [&str; 38] = [
    "w:pStyle", "w:keepNext", "w:keepLines", "w:pageBreakBefore", "w:framePr", "w:widowControl", "w:numPr", "w:suppressLineNumbers", "w:pBdr", "w:shd", "w:tabs", "w:suppressAutoHyphens", "w:kinsoku", "w:wordWrap", "w:overflowPunct", "w:topLinePunct", "w:autoSpaceDE", "w:autoSpaceDN",
    "w:bidi", "w:adjustRightInd", "w:snapToGrid", "w:spacing", "w:ind", "w:contextualSpacing", "w:mirrorIndents", "w:suppressOverlap", "w:jc", "w:textDirection", "w:textAlignment", "w:textboxTightWrap", "w:outlineLvl", "w:divId", "w:cnfStyle", "w:rPr", "w:sectPr", "w:pPrChange", "", "",
];
pub const WORDS: [&str; 42] = [
    "w:rStyle", "w:rFonts", "w:b", "w:bCs", "w:i", "w:iCs", "w:caps", "w:smallCaps", "w:strike", "w:dstrike", "w:outline", "w:shadow", "w:emboss", "w:imprint", "w:noProof", "w:snapToGrid", "w:vanish", "w:webHidden", "w:color", "w:spacing", "w:w", "w:kern", "w:position", "w:sz", "w:szCs", "w:highlight", "w:u", "w:effect", "w:bdr", "w:shd",
    "w:fitText", "w:vertAlign", "w:rtl", "w:cs", "w:em", "w:lang", "w:eastAsianLayout", "w:specVanish", "w:oMath", "w:rPrChange", "", "",
];
pub const CELL: [&str; 17] = ["w:cnfStyle", "w:tcW", "w:gridSpan", "w:hMerge", "w:vMerge", "w:tcBorders", "w:shd", "w:noWrap", "w:tcMar", "w:textDirection", "w:tcFitText", "w:vAlign", "w:hideMark", "w:headers", "w:cellIns", "w:cellDel", "w:tcPrChange"];

/// What is said of something, element by element.
pub type Said = Vec<(String, String)>;
pub fn told(raw: &str) -> Said { children(raw).into_iter().map(|(name, whole)| (name.into(), whole.into())).collect() }
pub fn drop(of: &mut Said, names: &[&str]) { of.retain(|(name, _)| !names.contains(&name.as_str())); }
pub fn put(of: &mut Said, name: &str, order: &[&str], whole: String) { drop(of, &[name]); of.push((name.into(), whole)); ordered(of, order); }
pub fn joined(of: &Said) -> String { of.iter().map(|(_, whole)| whole.as_str()).collect() }

/// What is wanted of a paragraph.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Want {
    kind: Kind, quote: bool, align: Align, page: bool,
    /// Where it stands there, and what it says itself.
    stand: Place, own: Says,
    /// Room is to be left after it.
    room: bool,
    list: Option<(u32, usize)>,
    /// What it says of the list that counts it as a heading.
    rank: Rank,
    /// Where its words begin, if it goes on under an item; and where they may not, if it does not.
    under: Option<i32>, apart: Vec<i32>,
    /// The words of the list before it that it is not in: an item further in would be of that one.
    beside: Option<i32>,
    /// It has nothing in it.
    empty: bool,
    within: In,
}
/// What it stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum In { Body, Cell, Note, End }
/// What is said of a paragraph there, the name of its style, and how that looks.
#[derive(Clone)]
struct Framed { own: String, name: String, shown: Rc<Shown> }

/// `load`: gives the pictures beside the document, which go into the file; `pages`: on which page each heading is.
pub fn write(document: &Document, when: Option<((u32, u32, u32), u32)>, load: Load, pages: Paged) -> Result<Written, &'static str> {
    // The headings are counted by the lists of the file as long as these say what the document does, else by one of their own.
    let anew = document.source.format != Format::Docx || document.source.package.is_empty() || plain(&document.styles.numbers) != plain(&document.source.styles.numbers);
    twice(anew, |anew| written(document, when, load, pages, anew))
}

fn written(document: &Document, when: Option<((u32, u32, u32), u32)>, load: Load, pages: Paged, anew: bool) -> Result<Written, &'static str> {
    let ours = document.source.format == Format::Docx && !document.source.package.is_empty() && super::parts::there_is(&document.source);
    let old = if ours { Some(Files::open(&document.source.package, LARGEST, "the file it was read from is damaged")?) } else { None };
    let mut texts = match &old { Some(old) => Texts::beside(old, &document.source.text, &document.source.ahead[2..])?, None => Texts::blank() };
    let around = texts.around();
    let folder = format!("{}media/", texts.names.main.rfind('/').map_or("", |at| &texts.names.main[..at + 1]));
    let pictures = Pictures::of(document, Format::Docx, &folder, &texts.all, &|id, from| document.originals.get(&id).is_some_and(|raw| around.relations.iter().any(|part| matches!(image(raw, part), Some(Thing::Image { from: old, .. }) if old == from))), load);
    if !pictures.fits() { return Err(ROOMLESS); }
    let heads = Heads::new(old.as_ref());
    let sizes = Sizes { put: &pictures, heads: &heads, load, paper: document.paper, source: &document.source };
    let mut leads = Leads::new(&around.relations, texts.strict);
    let ends = Plan::new(document, &mut texts, &leads);
    for (all, own) in leads.all.iter_mut().zip(&texts.parts).skip(PARTS - 6) { if own.is_empty() { all.clear(); } }
    let mut fitted = fitted_beside(document, Format::Docx, &around.comments, &pictures.names, &|other| for (end, of) in &ends.more { match of { Some(of) => copy(other, *of, *end), None => other.paragraphs.push(Paragraph { within: alloc::vec![Frame::End(*end)], ..Paragraph::default() }) } }, (&|raw| contents::known(raw, false).map(|list| list.levels), pages));
    carried(&mut fitted, &around, &mut leads);
    rounded(&mut fitted.document);
    let series = had(&fitted.document);
    // How the kinds look is said in their styles, before anything else is made of those.
    let text = if ours { document.source.text.as_str() } else { "" };
    let mut styles = Styles::with(&texts.styles, blank::STYLES, text, &Puts::new(), &texts.letters);
    let names = if ours { document.source.named.clone() } else { styles.standard() };
    // With what is said in some of them, which the file gets if it has them not.
    let said = |texts: &Texts, styles: &Styles, puts: &Puts| {
        let more: String = core::iter::once(&styles.usual).chain(names.iter().filter(|name| puts.contains_key(*name) && **name != styles.usual)).filter_map(|name| styles.offers.get(&(Family::Paragraph, name.clone()))).map(String::as_str).collect();
        looks::restyled(&added(sheet(&texts.styles), "w:styles", "", &more), puts)
    };
    // The list of the headings, if they get one of their own; their styles are of it.
    let rules = plain(&document.styles.numbers);
    let (mut numbers, mut lists, mut ranks) = (around.numbers.clone(), [String::new(), String::new()], Ranks { places: if anew { Default::default() } else { document.source.places }, anew });
    if anew {
        if rules.iter().any(Option::is_some) {
            let [scheme, list] = [numbers.schemes.iter().map(|scheme| scheme.id).max(), numbers.lists.iter().map(|list| list.id).max()].map(|last| last.map_or(1, |last| last.saturating_add(1)));
            lists = numbering::headed([scheme, list], &rules, &names[HEADING..HEADING + LEVELS]);
            let new = numbering::read(&lists.concat());
            numbers.schemes.extend(new.schemes);
            numbers.lists.extend(new.lists);
            ranks.places = core::array::from_fn(|level| rules[level].map(|_| (list, level)));
        }
        let mut puts: Puts = (0..LEVELS).filter_map(|level| { let name = &names[HEADING + level]; let is = ranks.places[level]; (!name.is_empty() && is != ranks::styled(&styles, &numbers, name)).then(|| (name.clone(), Put { place: Some(is), ..Put::default() })) }).collect();
        // The title of a list of contents is no heading, whatever its style is made of.
        if let Some(name) = styles.named(Family::Paragraph, "toc heading").filter(|name| lists[0] != "" && styles.made(name, &names[HEADING..HEADING + LEVELS])) { puts.entry(name.into()).or_insert(Put { place: Some(None), ..Put::default() }); }
        if !puts.is_empty() {
            texts.styles = said(&texts, &styles, &puts);
            styles = Styles::with(&texts.styles, blank::STYLES, text, &puts, &texts.letters);
        }
    }
    let mut book = styles.book(&numbers);
    let mut used = used(document, |raw| styles.of(raw));
    let others = ["footnote text", "endnote text", "annotation text", "header", "footer"].map(|name| (name, Stands::Aside));
    for (name, stands) in others.into_iter().chain([("list paragraph", Stands::Listed)]) { if let Some(name) = styles.named(Family::Paragraph, name) { used.entry(name.into()).or_insert((stands, false)); } }
    used.entry(styles.usual.clone()).or_insert((Stands::Aside, false));
    let was = book.table(&names);
    let puts = book.plan(&names, &used, &was, &document.styles);
    if !puts.is_empty() {
        texts.styles = said(&texts, &styles, &puts);
        styles = Styles::with(&texts.styles, blank::STYLES, text, &puts, &texts.letters);
        book = styles.book(&numbers);
    }
    // As the file has the kinds now: what a paragraph says beside them is said there.
    let table = Looks { numbers: rules, ..book.table(&names) };
    fitted.document.styles = table;
    for paragraph in &mut fitted.document.paragraphs { if table.number(sort(paragraph)).is_none() { paragraph.own.number = None; } }
    let faces = foretold(&fitted.document, |paragraph, raw, _| {
        let (dress, sort) = (styles.dress(raw, &numbers), sort(paragraph));
        // One of the file's own that says nothing is of the usual style.
        if (!raw.is_empty() || paragraph.origin.is_some()) && dress.kind == paragraph.kind && dress.quote == matches!(paragraph.within.last(), Some(Frame::Quote(_))) { return styles.of(raw).0; }
        let named = |name: &str| styles.named(Family::Paragraph, name).unwrap_or("").to_string();
        let name = match (sort, paragraph.within.last()) {
            (BODY, Some(Frame::Item(_))) => named("List Paragraph"),
            (BODY, Some(Frame::Note(_))) => named("footnote text"),
            _ if !names[sort].is_empty() => names[sort].clone(),
            _ => named(&called(sort)),
        };
        if name.is_empty() { styles.usual.clone() } else { name }
    });
    close(&table, &mut fitted.document.paragraphs, &faces, true);
    let letters = book.typefaces(&names);
    // The comments, and the document as it is to be read again.
    let sheets = [(Family::Paragraph, "annotation text"), (Family::Words, "annotation reference")].map(|(family, name)| (family, styles.named(family, name).map_or(String::new(), String::from)));
    let marks: BTreeSet<&str> = document.source.marks.iter().filter(|_| ours).map(|mark| mark.name.as_str()).collect();
    let remarks = remarks::written(&texts.remarks, &fitted.told, &marks, &[sheets[0].1.clone(), sheets[1].1.clone()], texts.strict, &document.source.text);
    let sheets: BTreeSet<(Family, String)> = sheets.into_iter().filter(|sheet| remarks.comments != texts.remarks.comments && styles.offers.contains_key(sheet)).collect();
    let own = (!fitted.told.is_empty()).then(|| fitted.wanted());
    let wanted = own.as_ref().unwrap_or(&fitted.document);
    let mut groups = groups(&fitted, ours);
    // Which papers its paragraphs are on, and where a section begins a page.
    let (papers, things) = (sheets::papers(&fitted.document), sheets::things(&fitted.document));
    let begins = super::parts::begins(&fitted.document, fitted.body, if ours { &document.source.text[document.source.ahead[1].clone()] } else { blank::TAIL }, &fitted.sections);
    // A block whose heading is to be counted otherwise does not stay as it is.
    if anew {
        let of = &fitted.document;
        for group in groups.iter_mut().filter(|group| group.way == Way::Raw && matches!(group.of, Story::Body)) {
            let stays = |p: &Paragraph| ranks.of(p).has(&numbers, styles.dress(match of.get(p.face) { Some(Thing::Style(raw)) => raw, _ => "" }, &numbers).place);
            if !of.paragraphs[group.range.clone()].iter().all(stays) { group.way = Way::Kept; }
        }
    }
    let inks = super::boxes::inks(document, &texts.theme);
    // The lists whose numbers are said anew.
    let mut fresh: BTreeSet<Id> = BTreeSet::new();
    let (mut tries, mut before) = (0, None);
    let (content, mut parts, mut leads, styled, numbered, shifted, counted, lost) = loop {
        let mut writer = Writer { document, texts: &texts, series: &series, of: &fitted, papers: &papers, things: &things, begins: &begins, styles: &styles, faces: &faces, ranks, numbers: numbers.clone(), leads: leads.clone(), sizes, put: &pictures, fresh: &fresh, marks: &marks, names: &names, letters: &letters, table: &table, book: &book, inks: &inks, moved: BTreeMap::new(), known: BTreeMap::new(), grounds: BTreeMap::new(), part: 0, way: Way::Kept, beside: around.out, out: String::new(), needed: sheets.clone(), schemes: BTreeMap::new(), bullets: BTreeMap::new(), nums: BTreeMap::new(), places: BTreeMap::new(), levels: BTreeMap::new(), scheme: lists[0].clone(), num: lists[1].clone(), lefts: BTreeMap::new(), noted: BTreeMap::new(), taken: BTreeSet::new(), frames: BTreeMap::new(), looks: BTreeMap::new(), pictures: 0, turns: 0, listing: Vec::new(), boxes: BTreeMap::new() };
        // A text nobody changed is the file's own as a whole.
        let same = ours && fitted.sections.tail.is_none() && groups.iter().all(|group| group.way == Way::Raw) && {
            // Notes stand in the document in the order of their signs.
            let own: Vec<&Group> = groups.iter().filter(|group| !matches!(group.of, Story::Box(_))).collect();
            let mut blocks: Vec<usize> = own.iter().map(|group| group.block).collect();
            let of = |notes: bool| own.iter().take_while(|group| group.of == Story::Body || notes && matches!(group.of, Story::Note(_))).count();
            blocks[of(false)..of(true)].sort_unstable();
            blocks.into_iter().eq(document.source.blocks.iter().enumerate().filter(|(_, block)| block.paragraphs > 0).map(|(nth, _)| nth))
        };
        let (content, parts) = if same { (document.source.text.clone(), texts.parts.clone()) } else { writer.whole(&groups) };
        let (styled, numbered) = (writer.styled(), writer.numbered());
        let now = Around { seen: false, styles: Styles::read(&styled, &texts.letters), numbers: numbering::read(&numbered), relations: writer.leads.all.clone(), comments: remarks::names(&remarks), blank: core::array::from_fn(|nth| ends.wanted[nth] == Which::Blank), series: Some(series.clone()), refers: Some(fitted.refers.clone()), others: texts.ends.headed.others.iter().map(|other| other.1).collect(), left: 0, out: around.out };
        let columns = section::columns(&content[parts[0].clone()]);
        let again = parsed(content, &parts, &now).map(|mut again| {
            gathered(&mut again, remarks::told(&remarks), |_, kept| remarks::sign(kept));
            super::parts::read(&mut again, parts[0].clone(), &|id| texts.end(&now.relations[0], id));
            again.styles = Looks { numbers: Default::default(), ..table };
            ranks::read(&mut again, &now.styles, &now.numbers, &names, rules.map(|rule| rule.is_some()));
            let inks = super::boxes::inks(&again, &texts.theme);
            single(&mut again, &[], (&book, &names), &inks, |raw| now.styles.stood(raw, &now.numbers), |_, raw| now.styles.words(raw));
            again
        });
        let (leads, moved) = (writer.leads, writer.moved);
        // An indent that would be that of the list before it is a little wider.
        let ends = !columns && wanted.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.what == "column break"));
        let other_one = (ends || !moved.is_empty()).then(|| { let mut one = wanted.clone(); for (at, left) in &moved { one.paragraphs[*at].own.left = Some(*left); } if ends { uncolumned(&mut one); } one });
        let wanted = other_one.as_ref().unwrap_or(wanted);
        let unlike = match &again { Ok(again) => wanted.unlike(again), Err(_) => alloc::vec![usize::MAX] };
        let counted = again.as_ref().is_ok_and(|again| again.styles.numbers == rules);
        let content = again.map(|again| again.source.text);
        let Some(&at) = unlike.first() else { break (content?, parts, leads, styled, numbered, !moved.is_empty(), counted, None) };
        if tries > TRIES + 1 { break (content?, parts, leads, styled, numbered, !moved.is_empty(), counted, Some(at)); }
        tries += 1;
        let mut better = false;
        if tries <= TRIES { for at in unlike { better |= other(&fitted, &mut groups, &mut fresh, at); } }
        together(&mut groups);
        if better { continue; }
        if let Some((ways, old)) = before.take() {
            // That was no help: the rest stays as it is.
            for (group, way) in groups.iter_mut().zip(ways) { group.way = way; }
            (fresh, tries) = (old, TRIES + 2);
            continue;
        }
        // All of it, once.
        before = Some((groups.iter().map(|group| group.way).collect::<Vec<_>>(), fresh.clone()));
        tries = TRIES + 1;
        for group in &mut groups { group.way = Way::Strict; }
        for paragraph in &fitted.document.paragraphs { fresh.extend(paragraph.within.iter().filter_map(|frame| if let Frame::Item(item) = frame { Some(item.list) } else { None })); }
    };
    let mut left = fitted.left;
    if !counted { leave(&mut left, UNCOUNTED); }
    if shifted { leave(&mut left, "indents as wide as those of the list before them, now a millimetre wider"); }
    if texts.all.iter().any(|name| program(name)) { leave(&mut left, "programs of its own"); }
    if parts.iter().any(|part| part.len() > LARGEST) { leave(&mut left, LONG); }
    if ours {
        let raw: BTreeSet<usize> = groups.iter().filter(|group| group.way == Way::Raw).map(|group| group.block).collect();
        let there: BTreeSet<usize> = document.paragraphs.iter().filter_map(|p| p.origin.map(|origin| origin.block())).collect();
        for (block, what) in &document.source.fragile { if !raw.contains(block) && there.contains(block) { leave(&mut left, what); } }
    }
    // What names a caption elsewhere says what it said.
    if ours && captions::outdated(&document.source.text, &content, &fitted.refers) { leave(&mut left, REFERRED); }
    // Where that paragraph is in the document itself, which has its notes elsewhere.
    let lost = lost.map(|at| { let words = fitted.document.paragraphs.get(at).map_or("", |p| p.text()); document.paragraphs.iter().position(|p| p.text() == words).unwrap_or(0) });
    let is = if puts.is_empty() { was } else { Styles::with(&styled, blank::STYLES, text, &Puts::new(), &texts.letters).book(&numbering::read(&numbered)).table(&names) };
    if !same(&is, &document.styles) { leave(&mut left, UNSTYLED); }
    let (content, even, gone) = ends.told(content, &mut parts, &texts, &mut leads, &fitted.sections.from);
    let settings = texts.told(document.recording, document.styles.step, even);
    if gone.is_none() || settings.is_none() && even != texts.even() { leave(&mut left, "which pages have which heads and feet"); }
    if settings.is_none() && document.recording != texts.recording() { leave(&mut left, "whether changes are recorded"); }
    if settings.is_none() && document.styles.step != texts.step() { leave(&mut left, "how far tabs go that no stop is said for"); }
    let settings = settings.unwrap_or_else(|| if ours { String::new() } else { texts.settings.clone() });
    let bytes = packed(old.as_ref(), &texts, &content, &parts, &styled, &numbered, &settings, &remarks, &leads, &pictures.parts, gone.unwrap_or_default(), &document.source.home, when)?;
    Ok(Written { bytes, left, lost, album: pictures.album, outside: pictures.outside, gone: pictures.lost })
}

/// The group a paragraph is in is written in another way, or the numbers of its lists are said anew; false: neither can be.
fn other(of: &Fitted, groups: &mut [Group], fresh: &mut BTreeSet<Id>, at: usize) -> bool {
    let Some(nth) = groups.iter().position(|group| group.range.contains(&at)) else { return false };
    let all = &of.document.paragraphs;
    let list = |p: &Paragraph| p.within.iter().find_map(|frame| if let Frame::Item(item) = frame { Some(item.list) } else { None });
    if let Some(outer) = list(&all[at]).filter(|outer| !fresh.contains(outer)) {
        // The whole list that the paragraph is in, with those in it.
        let of = |at: usize| list(&all[at]) == Some(outer);
        let from = (0..at).rev().take_while(|&at| of(at)).last().unwrap_or(at);
        let to = at + 1 + (at + 1..all.len()).take_while(|&at| of(at)).count();
        for p in &all[from..to] { fresh.extend(p.within.iter().filter_map(|frame| if let Frame::Item(item) = frame { Some(item.list) } else { None })); }
        for group in groups.iter_mut().filter(|group| group.way == Way::Raw && group.range.start < to && group.range.end > from) { group.way = Way::Kept; }
        return true;
    }
    let group = &mut groups[nth];
    let way = match group.way { Way::Raw => Way::Kept, _ => Way::Strict };
    core::mem::replace(&mut group.way, way) != way
}

/// A box is written within the paragraph that calls it: with what the file has of that one, or as that one is written anew.
fn together(groups: &mut [Group]) {
    let boxed: BTreeSet<usize> = groups.iter().filter(|group| matches!(group.of, Story::Box(_)) && group.block != usize::MAX).map(|group| group.block).collect();
    if boxed.is_empty() { return; }
    let anew: BTreeSet<usize> = groups.iter().filter(|group| group.way != Way::Raw && boxed.contains(&group.block)).map(|group| group.block).collect();
    for group in groups.iter_mut().filter(|group| anew.contains(&group.block)) { group.way = group.way.max(Way::Kept); }
}

/// Something kept that led out of another part of the file leads there from its new place too.
fn carried(of: &mut Fitted, around: &Around, leads: &mut Leads) {
    if around.relations.iter().all(BTreeMap::is_empty) { return; }
    let (notes, body, ends) = (of.notes.clone(), of.boxes.values().map(|range| range.end).max().unwrap_or(of.body), of.ends.clone());
    for at in 0..of.document.paragraphs.len() {
        // New notes are footnotes.
        let part = if at < body { 0 } else if let Some(nth) = ends.iter().position(|range| range.contains(&at)) { End::of(nth).map_or(0, part_of) } else { notes.iter().find(|(_, range)| range.contains(&at)).map_or(1, |(id, _)| of.document.originals.get(id).and_then(|raw| raw.split('\0').nth(1)?.parse().ok()).unwrap_or(1)) };
        if of.document.paragraphs[at].origin.is_some_and(|origin| of.intact.contains(&origin.block())) { continue; }
        for nth in 0..of.document.paragraphs[at].rich.runs.len() {
            let id = of.document.paragraphs[at].rich.runs[nth].look.object;
            let Some(Thing::Kept(kept)) = of.document.get(id) else { continue };
            let from = of.document.originals.get(&id).and_then(|from| from.parse().ok()).unwrap_or(0usize);
            if from == part || !kept.file.contains(" r:") { continue; }
            let kept = Kept { file: leads.moved(&kept.file, from, part), ..kept.clone() };
            let id = of.document.thing(Thing::Kept(kept));
            of.document.originals.insert(id, part.to_string());
            of.document.paragraphs[at].rich.runs[nth].look.object = id;
        }
    }
}

/// The lines around paragraphs as far from their words as a file can say it: in whole points.
fn rounded(document: &mut Document) {
    let mut known = walls::Known::default();
    for at in 0..document.paragraphs.len() {
        let id = document.paragraphs[at].walls;
        if id == 0 { continue; }
        let (own, said) = (document.boxed(id), looks::edged(document.boxed(id)));
        if own != said { document.paragraphs[at].walls = known.boxed(document, said); }
    }
}

/// The groups of the text, of its boxes and of its notes.
fn groups(fitted: &Fitted, ours: bool) -> Vec<Group> {
    let (mut groups, all) = (Vec::new(), &fitted.document.paragraphs);
    let raw = |p: &Paragraph| p.origin.filter(|origin| fitted.intact.contains(&origin.block())).map(|origin| origin.block());
    let anew = if ours { Way::Kept } else { Way::Strict };
    // The blocks of a stretch whose paragraphs all stand in `depth` containers.
    let stretch = |groups: &mut Vec<Group>, range: Range<usize>, depth: usize, of: Story| {
        let mut at = range.start;
        while at < range.end {
            let (block, count) = match raw(&all[at]) {
                Some(block) => (block, all[at..range.end].iter().take_while(|p| raw(p) == Some(block)).count()),
                None => (usize::MAX, match all[at].within.get(depth) { Some(frame @ Frame::Cell(_)) => all[at..range.end].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.akin(frame)) && raw(p).is_none()).count(), _ => 1 }),
            };
            groups.push(Group { range: at..at + count, block, of, way: if block != usize::MAX { Way::Raw } else { anew } });
            at += count;
        }
    };
    stretch(&mut groups, 0..fitted.body, 0, Story::Body);
    let mut apart: Vec<(Story, Range<usize>)> = fitted.boxes.iter().map(|(id, range)| (Story::Box(*id), range.clone())).chain(fitted.notes.iter().map(|(id, range)| (Story::Note(*id), range.clone()))).collect();
    apart.sort_by_key(|(_, range)| range.start);
    for (of, range) in apart {
        let block = raw(&all[range.start]).unwrap_or(usize::MAX);
        groups.push(Group { range, block, of, way: if block != usize::MAX { Way::Raw } else { anew } });
    }
    for (nth, range) in fitted.ends.iter().enumerate() { stretch(&mut groups, range.clone(), 1, Story::End(nth)); }
    groups
}

struct Writer<'a> {
    document: &'a Document,
    texts: &'a Texts,
    /// The series of captions whose numbers are counted.
    series: &'a Series,
    of: &'a Fitted,
    styles: &'a Styles,
    /// Which style each paragraph has there.
    faces: &'a [u32],
    /// How its headings are counted.
    ranks: Ranks,
    /// The file's lists, and those that were added.
    numbers: Numbers,
    leads: Leads,
    sizes: Sizes<'a>,
    /// The papers that its paragraphs are on, and what stands among their words.
    papers: &'a [(usize, Paper)],
    things: &'a BTreeMap<Id, Paper>,
    /// The paragraphs with whose section a page begins.
    begins: &'a BTreeSet<usize>,
    /// The pictures that go into the file.
    put: &'a Pictures,
    fresh: &'a BTreeSet<Id>,
    /// The names of the comments the file has signs of.
    marks: &'a BTreeSet<&'a str>,
    /// The styles of the kinds, a font of each sort of letters, and how the text looks.
    names: &'a Names,
    letters: &'a [String; 3],
    table: &'a crate::styles::Styles,
    book: &'a Book,
    /// Indents that are other ones here.
    moved: BTreeMap<usize, i16>,
    /// How styles look, and the words of their paragraphs by their kinds.
    known: BTreeMap<(String, bool), Rc<Shown>>,
    grounds: BTreeMap<(String, usize, bool, Marks, Option<[u8; 3]>), Rc<Grounds>>,
    /// The colours that the file's boxes have for their words.
    inks: &'a Inks,
    part: usize,
    way: Way,
    /// The words of a table begin where the text does unless it says otherwise.
    beside: bool,
    out: String,
    /// Styles the file gets.
    needed: BTreeSet<(Family, String)>,
    /// The schemes of new lists, numbered or not; the last list with signs of each level; the numbers of all new ones.
    schemes: BTreeMap<bool, u32>,
    bullets: BTreeMap<(usize, String), (u32, Option<u32>)>,
    nums: BTreeMap<Id, (u32, usize)>,
    /// Where all lists are so far; the levels that new ones have of their own.
    places: BTreeMap<Id, (u32, usize)>,
    levels: BTreeMap<u32, String>,
    scheme: String,
    num: String,
    /// Where the words of each item begin.
    lefts: BTreeMap<Id, i32>,
    /// The part each note is in and its name there; the names that are taken.
    noted: BTreeMap<Id, (usize, String)>,
    taken: BTreeSet<(usize, String)>,
    /// What was found out about paragraphs and words already.
    frames: BTreeMap<(String, bool, Want), Framed>,
    looks: BTreeMap<(String, usize, bool, Look), String>,
    pictures: usize,
    /// How many times it is told that something was put in or taken out.
    turns: usize,
    /// Where lines of lists of contents are to come once all else is written, and of which paragraphs.
    listing: Vec<(usize, usize)>,
    /// How the words of each box are written.
    boxes: BTreeMap<Id, Way>,
}

/// The styles of a file, or none.
fn sheet(styles: &str) -> &str { if styles.is_empty() { "<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"></w:styles>" } else { styles } }

/// What a run says of its words, in an element of its own.
pub fn around(name: &str, inside: &str) -> String { if inside.is_empty() { String::new() } else { format!("<{name}>{inside}</{name}>") } }

/// What tells who did something, without a number of its own.
fn hand(what: &str, hand: &Hand) -> String { let when = if hand.when.is_empty() { String::new() } else { format!(" w:date=\"{}Z\"", hand.when) }; format!("<w:{what} w:author=\"{}\"{when}>", escaped(&hand.who)) }
/// How what was done to words is told around them, or to a paragraph's end in its look: what was put in first.
fn done(change: &Change) -> Vec<String> {
    let came = change.came.as_ref().map(|one| hand(if one.moved { "moveTo" } else { "ins" }, one));
    came.into_iter().chain(change.gone.as_ref().map(|one| hand(if one.moved { "moveFrom" } else { "del" }, one))).collect()
}

/// Words, with what stands for some of them.
pub fn say(out: &mut String, text: &str) {
    let special = |c: char| matches!(c, '\t' | HARD | '\u{2011}' | '\u{AD}');
    let mut left = text;
    while let Some(c) = left.chars().next() {
        if special(c) {
            out.push_str(match c { '\t' => "<w:tab/>", HARD => "<w:br/>", '\u{2011}' => "<w:noBreakHyphen/>", _ => "<w:softHyphen/>" });
            left = &left[c.len_utf8()..];
            continue;
        }
        let (words, rest) = left.split_at(left.find(special).unwrap_or(left.len()));
        out.push_str(if words.starts_with(' ') || words.ends_with(' ') { "<w:t xml:space=\"preserve\">" } else { "<w:t>" });
        escape(words, out);
        out.push_str("</w:t>");
        left = rest;
    }
}

impl<'a> Writer<'a> {
    fn paragraph(&self, at: usize) -> &'a Paragraph { &self.of.document.paragraphs[at] }
    /// The paper that a paragraph of the text is on; the heads and the feet have the first, but for those of other sections.
    fn on(&self, at: usize) -> Paper { if at < self.of.body { self.papers[sheets::part(self.papers, at)].1 } else { sheets::at(&self.of.document, at) } }
    /// Whether it says itself that a page begins with it.
    fn turns(&self, at: usize) -> bool { self.paragraph(at).page.on() && !self.begins.contains(&at) }
    /// How the file has a face; nothing if all is said anew.
    fn face(&self, face: Id) -> &'a str { match self.of.document.get(face) { Some(Thing::Style(raw)) if self.way != Way::Strict => raw, _ => "" } }

    // --- The parts ---

    /// The text and its notes, its heads and its feet, one after another, and where each is.
    fn whole(&mut self, groups: &[Group]) -> (String, Stretches) {
        let (texts, document) = (self.texts, self.document);
        let source = &document.source;
        let ours = !texts.all.is_empty();
        let (head, tail) = if ours { (&source.text[source.ahead[0].clone()], &source.text[source.ahead[1].clone()]) } else { (blank::HEAD, blank::TAIL) };
        let tail = self.of.sections.tail.as_deref().unwrap_or(tail);
        let spaces = spaces(texts.strict);
        // What the file has keeps the names it has: more of them are for what is written anew.
        let anew = |part: usize| !ours || groups.iter().any(|group| group.way != Way::Raw && match group.of { Story::Body | Story::Box(_) => part == 0, Story::Note(_) => matches!(part, 1 | 2), Story::End(nth) => End::of(nth).is_some_and(|end| part == part_of(end)) });
        self.out = if anew(0) { spaced(head.into(), spaces) } else { head.into() };
        self.out.reserve_exact(self.about(groups) + tail.len());
        self.boxes = groups.iter().filter_map(|group| if let Story::Box(id) = group.of { Some((id, group.way)) } else { None }).collect();
        self.stretch(groups, Story::Body, if ours { texts.parts[0].clone() } else { 0..0 });
        self.listed();
        self.out.push_str(tail);
        captions::numbered(&mut self.out, self.series);
        let mut parts: Stretches = alloc::vec![0..0; texts.parts.len()];
        parts[0] = 0..self.out.len();
        for part in 1..3 {
            let from = self.out.len();
            self.notes(part, groups, if anew(part) { spaces } else { &[] });
            parts[part] = from..self.out.len();
        }
        let headed = &texts.ends.headed;
        for end in ENDS.into_iter().chain((0..headed.others.len()).map(|nth| headed.other(nth))) {
            let (nth, part, from) = (end.nth(), part_of(end), self.out.len());
            if !groups.iter().any(|group| group.of == Story::End(nth) && !(group.way == Way::Raw && source.blocks[group.block].bytes.is_empty() && texts.parts[part].is_empty())) { continue; }
            self.part = part;
            let (old, spaces) = (&source.text[texts.parts[part].clone()], if anew(part) { spaces } else { &[] });
            let mut reader = Reader::new(old.as_bytes());
            let root = core::iter::from_fn(|| reader.next()).find_map(|event| if let Event::Start(tag) = event { Some((String::from_utf8_lossy(tag.name).into_owned(), tag.empty)) } else { None });
            let name = match root {
                Some((name, empty)) => { let head = &old[..reader.at()]; self.out.push_str(&spaced(if empty { [head.trim_end_matches("/>"), ">"].concat() } else { head.into() }, spaces)); name }
                None => { let name = if end.foot { "w:ftr" } else { "w:hdr" }; self.out.push_str(&spaced(blank::END.replace("<w:hdr ", &format!("<{name} ")), spaces)); name.into() }
            };
            self.stretch(groups, Story::End(nth), texts.parts[part].clone());
            let _ = write!(self.out, "</{name}>");
            parts[part] = from..self.out.len();
        }
        (core::mem::take(&mut self.out), parts)
    }
    // The blocks of the text, or of a head or a foot; `part`: where the file has it. What stood between two blocks stays before
    // the next one that is there.
    fn stretch(&mut self, groups: &[Group], of: Story, part: Range<usize>) {
        let source = &self.document.source;
        let mut marks = source.blocks.iter().enumerate().filter(|(_, block)| block.paragraphs == 0 && part.contains(&block.bytes.start)).map(|(nth, block)| (nth, block.bytes.clone())).peekable();
        for group in groups.iter().filter(|group| group.of == of) {
            (self.way, self.sizes.paper) = (group.way, self.on(group.range.start));
            if group.way == Way::Raw {
                while let Some((_, bytes)) = marks.next_if(|(nth, _)| *nth < group.block) { self.out.push_str(&source.text[bytes]); }
                self.met(group.range.clone());
                self.out.push_str(&source.text[source.blocks[group.block].bytes.clone()]);
            } else if of == Story::Body { self.blocks(group.range.clone(), 0, In::Body); } else { self.blocks(group.range.clone(), 1, In::End); }
        }
        for (_, bytes) in marks { self.out.push_str(&source.text[bytes]); }
    }
    // About how long it will be, so that it is not moved while it grows.
    fn about(&self, groups: &[Group]) -> usize {
        let anew = |range: &Range<usize>| self.of.document.paragraphs[range.clone()].iter().map(|p| 128 + p.rich.text.len() * 9 / 8 + 80 * p.rich.runs.len() + 32 * p.within.len()).sum::<usize>();
        groups.iter().map(|group| if group.way == Way::Raw { self.document.source.blocks[group.block].bytes.len() } else { anew(&group.range) }).sum::<usize>() + 65536
    }

    // One of the parts with notes.
    fn notes(&mut self, part: usize, groups: &[Group], spaces: &crate::office::xml::Spaces) {
        let (texts, document) = (self.texts, self.document);
        let mine: Vec<(&Group, String)> = groups.iter().filter_map(|group| if let Story::Note(note) = group.of { Some((group, note)) } else { None }).filter_map(|(group, note)| self.noted.get(&note).filter(|(of, _)| *of == part).map(|(_, name)| (group, name.clone()))).collect();
        let name = if part == 1 { "w:footnotes" } else { "w:endnotes" };
        let old = &texts.parts[part];
        if old.is_empty() && mine.is_empty() { return; }
        self.part = part;
        let text: &str = if old.is_empty() { blank::NOTES } else { &document.source.text[old.clone()] };
        let Some(root) = find(text, name) else { self.out.push_str(text); return };
        // Those that nothing points to go, but for those that draw lines.
        let there = noted(text, 0..text.len());
        let mut stay = String::new();
        let mut last = root.inside.start;
        for (_, whole) in children(&text[root.inside.clone()]) {
            let at = whole.as_ptr() as usize - text.as_ptr() as usize;
            last = at + whole.len();
            let note = there.values().any(|range| range.start == at);
            if !note || self.of.document.things.iter().any(|thing| matches!(thing, Thing::Kept(kept) if kept.what == "note" && first(&kept.file).and_then(|tag| said(&tag, "id").map(String::from)) == first(whole).and_then(|tag| said(&tag, "id").map(String::from)))) { stay.push_str(whole); }
        }
        let head = if root.empty { [text[..root.inside.start].trim_end_matches("/>"), ">"].concat() } else { String::from(&text[..root.inside.start]) };
        self.out.push_str(&spaced(head, spaces));
        self.out.push_str(&stay);
        for (group, name) in mine {
            self.way = group.way;
            if group.way == Way::Raw { self.out.push_str(&document.source.text[document.source.blocks[group.block].bytes.clone()]); continue; }
            let what = if part == 1 { "w:footnote" } else { "w:endnote" };
            if let Story::Note(id) = group.of { self.sizes.paper = self.things.get(&id).copied().unwrap_or(self.papers[0].1); }
            let _ = write!(self.out, "<{what} w:id=\"{}\">", escaped(&name));
            self.blocks(group.range.clone(), 1, In::Note);
            let _ = write!(self.out, "</{what}>");
        }
        if root.empty { let _ = write!(self.out, "</{name}>"); } else { self.out.push_str(&text[last.max(root.inside.end)..]); }
    }

    /// The styles with those that were needed.
    fn styled(&self) -> String {
        let more: String = self.needed.iter().filter_map(|need| self.styles.offers.get(need)).map(String::as_str).collect();
        if more.is_empty() { return self.texts.styles.clone(); }
        added(sheet(&self.texts.styles), "w:styles", "", &more)
    }
    /// The lists with the new ones: all ways of numbering stand before all lists.
    fn numbered(&self) -> String {
        if self.num.is_empty() { return self.texts.numbering.clone(); }
        let old = if self.texts.numbering.is_empty() { blank::NUMBERING } else { &self.texts.numbering };
        let Some(root) = find(old, "w:numbering") else { return old.into() };
        if root.empty { return added(old, "w:numbering", "", &[self.scheme.as_str(), &self.num].concat()); }
        let end = |names: &[&str]| children(&old[root.inside.clone()]).into_iter().rev().find(|(name, _)| names.contains(name)).map(|(_, whole)| whole.as_ptr() as usize - old.as_ptr() as usize + whole.len());
        let schemes = end(&["w:numPicBullet", "w:abstractNum"]).unwrap_or(root.inside.start);
        let nums = end(&["w:num"]).unwrap_or(schemes).max(schemes);
        [&old[..schemes], &self.scheme, &old[schemes..nums], &self.num, &old[nums..]].concat()
    }

    // --- Blocks ---

    // What stands as the file has it says where items begin, and which notes are taken.
    fn met(&mut self, range: Range<usize>) {
        for at in range {
            let here = self.paragraph(at);
            if let Some(Frame::Item(item)) = here.within.iter().rev().find(|frame| matches!(frame, Frame::Item(_))) { if !self.lefts.contains_key(&item.item) { let left = self.styles.dress(self.face(here.face), &self.numbers).left; self.lefts.insert(item.item, left); } }
            for run in &here.rich.runs {
                match self.of.document.get(run.look.object) {
                    Some(Thing::Note(_)) => { self.place(run.look.object); }
                    Some(Thing::Box(_)) => if let Some(range) = self.of.boxes.get(&run.look.object) { self.met(range.clone()); },
                    _ => {}
                }
            }
        }
    }

    // The paragraphs of a stretch that all stand in `depth` containers.
    fn blocks(&mut self, range: Range<usize>, depth: usize, place: In) {
        let mut at = range.start;
        while at < range.end {
            if at < self.of.body { self.sizes.paper = self.on(at); }
            match self.paragraph(at).within.get(depth) {
                Some(frame @ Frame::Cell(_)) => { let end = at + (at..range.end).take_while(|&other| self.paragraph(other).within.get(depth).is_some_and(|other| other.akin(frame))).count(); self.table(at..end, depth); at = end; }
                _ => { self.one(at, depth, place); at += 1; }
            }
        }
    }

    fn one(&mut self, at: usize, depth: usize, place: In) {
        let of = self.of;
        let here = self.paragraph(at);
        if let Some(kept) = of.document.alone(here) { self.out.push_str(&kept.file); return; }
        if let Kind::Contents(levels) = here.kind { self.contents(at, levels, depth, place); } else { self.said(at, depth, place); }
    }

    // The list of the file a paragraph is.
    fn listing(&self, at: usize) -> Option<contents::List<'a>> { self.of.document.originals.get(&self.paragraph(at).face).and_then(|raw| contents::known(raw, false)) }

    // A list of contents around its title. One without a title stands in no control but one the file has.
    fn contents(&mut self, at: usize, levels: u8, depth: usize, place: In) {
        let (of, list) = (self.of, self.listing(at));
        let here = self.paragraph(at);
        let titled = !here.rich.text.is_empty();
        let bare = list.as_ref().is_some_and(|list| list.close.is_empty());
        let (open, close) = match &list { Some(list) if !(bare && titled) => (list.open, list.close), _ => (contents::OPEN, contents::CLOSE) };
        self.out.push_str(open);
        // One without words may have a paragraph for them; that of one whose words are gone goes with them.
        let old = list.as_ref().and_then(|list| list.title).filter(|title| !titled && contents::blank(title));
        // Which paragraph says that a page begins with it.
        let says = |writer: &Self, paragraph: &str| writer.styles.dress(contents::own(paragraph), &writer.numbers).page;
        let mut turns = false;
        if titled { self.said(at, depth, place); } else if let Some(title) = old {
            if says(self, title) == self.turns(at) { self.out.push_str(title); } else { self.out.push_str(&contents::turned(title, self.turns(at))); }
        } else { turns = self.turns(at); }
        match list.filter(|list| of.lists.stays(list.levels, levels)) {
            Some(list) if titled || old.is_some() || says(self, list.first()) == turns => self.out.push_str(list.lines),
            _ => self.listing.push((self.out.len(), at)),
        }
        self.out.push_str(close);
    }

    // The lines of those lists: each has the number that its heading has in the text.
    fn listed(&mut self) {
        let listing = core::mem::take(&mut self.listing);
        if listing.is_empty() { return; }
        let of = self.of;
        let lines = &of.lists.lines;
        let wanted: BTreeSet<&str> = lines.iter().map(|line| line.place.as_str()).filter(|place| !place.is_empty()).collect();
        let before = contents::numbers(&self.out, self.styles, self.numbers.clone(), &wanted);
        let twips = |paper: &Paper| (paper.text() * 1440.0) as i32;
        let (styles, numbers) = (self.styles, self.numbers.clone());
        for (to, at) in listing.into_iter().rev() {
            let (here, list) = (self.paragraph(at), self.listing(at));
            let Kind::Contents(levels) = here.kind else { continue };
            let was = of.document.originals.get(&here.face).map_or(self.document.source.paper, |raw| self.sizes.was(here.face, raw));
            let making = contents::Making { styles, numbers: &numbers, wide: [twips(&was), twips(&self.on(at))], before: &before };
            let mut all = making.lines(list.as_ref(), levels, lines, &mut |level| self.need(Family::Paragraph, &format!("toc {level}")));
            if self.turns(at) && here.rich.text.is_empty() && !list.is_some_and(|list| list.title.is_some_and(contents::blank)) {
                let first = all.find("</w:p>").map_or(all.len(), |at| at + 6);
                all.replace_range(..first, &contents::turned(&all[..first], true));
            }
            self.out.insert_str(to, &all);
        }
    }

    fn said(&mut self, at: usize, depth: usize, place: In) {
        let of = self.of;
        let here = self.paragraph(at);
        let items = |p: &Paragraph| -> Vec<Item> { p.within[depth.min(p.within.len())..].iter().map_while(|frame| if let Frame::Item(item) = frame { Some(*item) } else { None }).collect() };
        let (mine, quote) = (items(here), matches!(here.within.last(), Some(Frame::Quote(_))));
        let before = at.checked_sub(1).map(|at| self.paragraph(at)).filter(|before| before.within.len() >= depth && shared(&before.within, &here.within) >= depth);
        let open = before.map_or(Vec::new(), items);
        let begins = mine.last().is_some_and(|item| !open.iter().any(|other| other.item == item.item));
        let code = here.kind == Kind::Code;
        let mut want = Want { kind: here.kind, quote, align: usual::aligned(here), page: self.turns(at), stand: Place::among(self.table, &of.document.paragraphs, &[], at, self.faces), own: allowed(here, here.own), room: false, list: None, rank: Rank::Kept, under: None, apart: Vec::new(), beside: None, empty: here.rich.text.is_empty(), within: place };
        // Another program's text beside it says where this one ends.
        if let Some(next) = of.document.paragraphs.get(at + 1).filter(|_| code) { if next.kind == Kind::Code && !next.page.on() && next.within.len() == here.within.len() && shared(&next.within, &here.within) == here.within.len() { want.room = true; } }
        let face = self.face(here.face);
        if let Some(item) = mine.last() {
            if begins { want.beside = open.iter().filter(|other| !mine.iter().any(|item| item.list == other.list)).filter_map(|item| self.lefts.get(&item.item).copied()).min(); want.list = Some(self.list(&mine)); } else { want.under = Some(self.lefts.get(&item.item).copied().unwrap_or(0)); }
        } else { want.apart = open.iter().filter_map(|item| self.lefts.get(&item.item).copied()).collect(); want.rank = self.ranks.of(here); }
        let framed = self.framed(face, &want, here.face == 0 || self.way == Way::Strict);
        if !want.apart.is_empty() && want.list.is_none() {
            let left = |of: Says| of.over(usual::unsaid(self.table, here)).left;
            let is = left(want.stand.own(&framed.shown, &self.styles.stood(&framed.own, &self.numbers)));
            if is != left(want.own) { if let Some(is) = is { self.moved.insert(at, is); } }
        }
        let Framed { mut own, name, shown } = framed;
        if begins { let left = self.styles.dress(&own, &self.numbers).left; if let Some(item) = mine.last() { self.lefts.insert(item.item, left); } }
        if let Some(stops) = led(here) { own = self.led(own, here, stops); }
        if walls::takes(here) { own = self.walled(own, of.document.boxed(here.walls), here.kind == Kind::Body && here.text().is_empty()); }
        if let Some(raw) = here.rich.runs.last().and_then(|run| of.document.get(run.look.object)).and_then(|thing| match thing { Thing::Kept(kept) if kept.what == "section" => Some(&kept.file), _ => None }) { let mut all = told(&own); put(&mut all, "w:sectPr", &PARAGRAPH, raw.clone()); own = joined(&all); }
        if let Some(change) = of.document.change(here.end) {
            // What was done to its end is said first of the end's look.
            let mut all = told(&own);
            let look = all.iter().find(|(name, _)| name == "w:rPr").map_or(String::new(), |(_, whole)| inside(whole).into());
            let before = core::mem::take(&mut self.out);
            for step in done(change) { self.begin(&format!("{}/>", step.strip_suffix('>').unwrap_or(&step))); }
            let said = core::mem::replace(&mut self.out, before);
            put(&mut all, "w:rPr", &PARAGRAPH, format!("<w:rPr>{said}{look}</w:rPr>"));
            own = joined(&all);
        }
        self.out.push_str("<w:p>");
        self.out.push_str(&around("w:pPr", &own));
        if place == In::Note && at + 1 >= depth && matches!(here.within.first(), Some(Frame::Note(_))) && !before.is_some_and(|before| before.within.first() == here.within.first()) { self.sign(here); }
        if let Some(Item { ticked: Some(ticked), .. }) = mine.last() { if begins && spoken(here, depth + mine.len() - 1) { let _ = write!(self.out, "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", if *ticked { BOXES[1] } else { BOXES[0] }); } }
        if code {
            let text = here.rich.text.as_str();
            if !text.is_empty() { self.out.push_str("<w:r>"); for (nth, line) in text.split('\n').enumerate() { if nth > 0 { self.out.push_str("<w:br/>"); } say(&mut self.out, line); } self.out.push_str("</w:r>"); }
        } else { let ground = self.ground(here, &name, &shown); self.rich(&here.rich, &ground); }
        self.out.push_str("</w:p>");
    }

    /// The list an item is of, and the level: the file's own, or a new one; `mine`: the items around it in its cell, and it.
    fn list(&mut self, mine: &[Item]) -> (u32, usize) {
        let (item, deep) = (mine[mine.len() - 1], mine.len() - 1);
        let (numbered, own) = (item.from.is_some(), self.of.document.signs(item.signs).copied());
        let known = self.of.document.containers.get(&item.list).filter(|_| !self.fresh.contains(&item.list)).and_then(|raw| { let mut parts = raw.splitn(3, ' '); Some((parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<usize>().ok()?, parts.next().unwrap_or(""))) });
        let known = known.filter(|&(list, level, words)| words == own.map_or(String::new(), |own| own.words()) && self.numbers.level(list, level).is_some_and(|found| {
            let same = || numbering::bullet(found).is_none_or(|sign| signs::unusual(Some(sign), false, deep) == own);
            super::styles::signed(found) && super::styles::numbered(found) == numbered && (numbered || found.text.contains('%') || same())
        })).map(|(list, level, _)| (list, level));
        if let Some(place) = known.or_else(|| self.nums.get(&item.list).copied()) { self.places.insert(item.list, place); return place; }
        // What names the items around it is of the scheme that these are of.
        let nests = own.is_some_and(|own| own.nests());
        let above = mine[..deep].iter().enumerate().rev().filter(|(_, other)| nests && other.from.is_some()).find_map(|(nth, other)| { let (num, level) = *self.places.get(&other.list)?; Some((self.numbers.scheme_of(num)?.id, level + deep - nth)) }).filter(|(_, level)| *level < DEEPEST);
        let (scheme, level) = above.unwrap_or_else(|| (self.scheme(numbered), deep));
        let mut more = String::new();
        if let Some(own) = own {
            let at = |nth: usize| mine[..deep].get(nth).filter(|other| other.from.is_some()).and_then(|other| self.places.get(&other.list)).map(|place| place.1);
            more = numbering::leveled(&own, item.from, level, at);
            // The scheme may say just that already.
            let told = numbering::read(&format!("<w:num w:numId=\"1\"><w:lvlOverride w:ilvl=\"{level}\">{more}</w:lvlOverride></w:num>"));
            let there = self.numbers.schemes.iter().find(|one| one.id == scheme).and_then(|one| one.levels.get(level));
            if let (Some(there), Some((_, told))) = (there, told.lists.first().and_then(|list| list.levels.first())) { if (&there.text, there.form, there.legal) == (&told.text, told.form, false) { more.clear(); } }
        }
        // Two lists of one number would be one if they stand side by side: with signs, two numbers take turns.
        let sign = (level, own.map_or(String::new(), |own| own.text.text().into()));
        let turn = self.bullets.get(&sign).copied().filter(|_| !numbered && !nests);
        let num = match turn { Some((last, Some(other))) => { self.bullets.insert(sign, (other, Some(last))); other } _ => {
            let id = self.numbers.lists.iter().map(|list| list.id).max().map_or(1, |id| id.saturating_add(1));
            let around: String = mine[..deep].iter().filter(|_| nests).filter_map(|other| self.levels.get(&self.places.get(&other.list)?.0)).map(String::as_str).collect();
            let begins = item.from.map_or(String::new(), |from| format!("<w:startOverride w:val=\"{from}\"/>"));
            let over = |inside: String| if inside.is_empty() { inside } else { format!("<w:lvlOverride w:ilvl=\"{level}\">{inside}</w:lvlOverride>") };
            let raw = format!("<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{scheme}\"/>{around}{}</w:num>", over(begins + &more));
            self.numbers.lists.extend(numbering::read(&raw).lists);
            self.num.push_str(&raw);
            if !more.is_empty() { self.levels.insert(id, over(more)); }
            if !numbered && !nests { self.bullets.insert(sign, (id, turn.map(|(last, _)| last))); }
            id
        } };
        self.nums.insert(item.list, (num, level));
        self.places.insert(item.list, (num, level));
        (num, level)
    }
    // The scheme of new lists, numbered or not.
    fn scheme(&mut self, numbered: bool) -> u32 {
        if let Some(&id) = self.schemes.get(&numbered) { return id; }
        let id = self.numbers.schemes.iter().map(|scheme| scheme.id).max().map_or(1, |id| id.saturating_add(1));
        let raw = numbering::scheme(id, numbered);
        self.numbers.schemes.extend(numbering::read(&raw).schemes);
        self.scheme.push_str(&raw);
        self.schemes.insert(numbered, id);
        id
    }

    // --- What is said of paragraphs ---

    fn need(&mut self, family: Family, name: &str) -> String {
        let id = self.styles.named(family, name).map_or(String::new(), String::from);
        self.needs(family, &id);
        id
    }
    fn needs(&mut self, family: Family, id: &str) { for key in [(family, id), (Family::Paragraph, self.styles.usual.as_str())].map(|(family, id)| (family, String::from(id))) { if self.styles.offers.contains_key(&key) { self.needed.insert(key); } else { break; } } }
    // The style of a kind: the one that most of the text has, or the one that programs know.
    fn sheet(&mut self, sort: usize) -> String {
        if self.way == Way::Strict || self.names[sort].is_empty() { return if sort == BODY { String::new() } else { self.need(Family::Paragraph, &called(sort)) }; }
        let id = &self.names[sort];
        if sort == BODY && *id == self.styles.usual { return String::new(); }
        self.needs(Family::Paragraph, id);
        id.clone()
    }

    /// What is wanted, said with as much of what the file says as can stay.
    fn framed(&mut self, raw: &str, want: &Want, new: bool) -> Framed {
        let key = (String::from(raw), new, want.clone());
        if let Some(known) = self.frames.get(&key) { return known.clone(); }
        let mut own = told(raw);
        self.frame(&mut own, want, new);
        let own = joined(&own);
        let (name, _) = self.styles.of(&own);
        let found = Framed { shown: self.shown(&name, want.quote), own, name };
        self.frames.insert(key, found.clone());
        found
    }
    // How a style of the file looks.
    fn shown(&mut self, name: &str, quote: bool) -> Rc<Shown> {
        let key = (String::from(name), quote);
        if let Some(known) = self.known.get(&key) { return known.clone(); }
        let shown = Rc::new(self.book.shown(name, quote));
        self.known.insert(key, shown.clone());
        shown
    }
    // What the words of a paragraph look like of which nothing is said, with a number of its own.
    fn ground(&mut self, of: &Paragraph, name: &str, shown: &Shown) -> Rc<Grounds> {
        let (sort, own) = (sort(of), allowed(of, of.own));
        let ink = inked(self.inks, of);
        let key = (String::from(name), sort, usual::noted(of), own.lacks(), ink);
        if let Some(known) = self.grounds.get(&key) { return known.clone(); }
        let typeface = self.book.typeface(&self.names[sort]);
        let found = Rc::new(Grounds::new(self.grounds.len(), Ground::of(self.table, of, shown, typeface.as_ref(), ink)));
        self.grounds.insert(key, found.clone());
        found
    }
    fn frame(&mut self, own: &mut Said, want: &Want, new: bool) {
        let styles = self.styles;
        let dress = |writer: &Self, own: &Said| styles.dress(&joined(own), &writer.numbers);
        // The title of a list of contents may be of any style.
        let listing = matches!(want.kind, Kind::Contents(_));
        let kind = |now: &Dress| listing && !new || (now.kind == want.kind || want.kind == Kind::Rule && now.kind == Kind::Body && now.ruled) && now.quote == want.quote;
        let mut now = dress(self, own);
        if !kind(&now) && own.iter().any(|(name, _)| name == "w:outlineLvl") { drop(own, &["w:outlineLvl"]); now = dress(self, own); }
        let plain = want.kind == Kind::Body && !want.quote;
        let special = new && plain && (want.list.is_some() || want.under.is_some() || want.within != In::Cell || own.is_empty());
        if !kind(&now) || special {
            let id = match want.kind {
                Kind::Contents(_) => { self.sheet(HEADING); let _ = self.need(Family::Paragraph, "heading 1"); self.need(Family::Paragraph, "toc heading") }
                Kind::Title => self.sheet(TITLE), Kind::Caption => self.sheet(CAPTION), Kind::Heading(level) => self.sheet(HEADING + usize::from(level.clamp(1, 6)) - 1), Kind::Code => self.sheet(CODES),
                Kind::Body if want.quote => self.sheet(QUOTE),
                Kind::Body if want.list.is_some() || want.under.is_some() => self.need(Family::Paragraph, "List Paragraph"),
                Kind::Body if want.within == In::Note => self.need(Family::Paragraph, "footnote text"),
                Kind::Body if want.within == In::End => self.sheet(BODY),
                Kind::Body => self.sheet(BODY),
                _ => String::new(),
            };
            drop(own, &["w:pStyle"]);
            if !id.is_empty() { put(own, "w:pStyle", &PARAGRAPH, format!("<w:pStyle w:val=\"{}\"/>", escaped(&id))); }
            now = dress(self, own);
            if !kind(&now) && want.kind == Kind::Body && !want.quote { put(own, "w:outlineLvl", &PARAGRAPH, "<w:outlineLvl w:val=\"9\"/>".into()); now = dress(self, own); }
        }
        // A line alone.
        if want.kind == Kind::Rule && !(now.kind == Kind::Rule || now.ruled) { put(own, "w:pBdr", &PARAGRAPH, "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"auto\"/></w:pBdr>".into()); }
        // Its list.
        match want.list {
            Some((list, level)) if now.list != Some((list, level)) || self.nums.values().any(|(num, _)| *num == list) && own.iter().any(|(name, _)| name == "w:ind") => {
                put(own, "w:numPr", &PARAGRAPH, format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>"));
                drop(own, &["w:ind"]);
            }
            None if now.list.is_some() || now.counted && want.under.is_some() => {
                drop(own, &["w:numPr"]);
                now = dress(self, own);
                if now.list.is_some() || now.counted && want.under.is_some() { put(own, "w:numPr", &PARAGRAPH, "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"0\"/></w:numPr>".into()); }
            }
            _ => {}
        }
        if want.rank != Rank::Kept {
            let has = |writer: &Self, own: &Said| want.rank.has(&writer.numbers, dress(writer, own).place);
            if !has(self, own) { drop(own, &["w:numPr"]); }
            if !has(self, own) { looks::placed(own, if let Rank::At(place) = want.rank { Some(place) } else { None }); }
        }
        // Where its words begin.
        now = dress(self, own);
        let near = |left: i32, other: i32| (left - other).abs() <= NEAR;
        let left = match want.under {
            Some(left) => Some(left).filter(|&left| !near(now.left, left) || now.left <= 0),
            None if want.beside.is_some_and(|left| now.left > left + NEAR) => want.beside,
            None => None,
        };
        if let Some(left) = left { let first = if want.list.is_some() { format!("w:hanging=\"{}\"", left.clamp(0, HANGING)) } else { "w:firstLine=\"0\"".into() }; put(own, "w:ind", &PARAGRAPH, format!("<w:ind w:left=\"{left}\" {first}/>")); }
        if now.page != want.page { drop(own, &["w:pageBreakBefore"]); if want.page && want.stand.page.is_none() { put(own, "w:pageBreakBefore", &PARAGRAPH, "<w:pageBreakBefore/>".into()); } }
        self.stand(own, want);
        // Else it would go on under the item before it.
        if want.list.is_none() && want.under.is_none() {
            let mut left = dress(self, own).left;
            if left > 0 && want.apart.iter().any(|&other| near(left, other)) {
                while want.apart.iter().any(|&other| near(left, other)) { left += 2 * NEAR; }
                looks::said_of(own, &Says { left: Some((left * 254 / 1440) as i16), ..Says::default() });
            }
        }
        if want.room && !dress(self, own).apart {
            // Paragraphs of one style may stand closer than they say.
            drop(own, &["w:contextualSpacing"]);
            if !dress(self, own).apart { put(own, "w:contextualSpacing", &PARAGRAPH, "<w:contextualSpacing w:val=\"0\"/>".into()); }
            if !dress(self, own).apart { looks::said_of(own, &Says { above: Some(0), below: Some(ROOM), ..Says::default() }); }
        }
    }
    // Where its tabs lead to, if they do not go there by its style.
    fn led(&self, own: String, here: &Paragraph, stops: Stops) -> String {
        let stood = self.styles.stood(&own, &self.numbers);
        let by = stood.counted.from(self.table, here);
        if stops::sound(stops::shifted(&stood.stops, -by)) == stops { return own; }
        let mut all = told(&own);
        looks::led(&mut all, &self.styles.tabs(&stood.name), stops::shifted(stops::all(&stops), by), by);
        joined(&all)
    }
    // The lines around it and what is behind it, if its style has them otherwise.
    fn walled(&self, own: String, want: Walls, empty: bool) -> String {
        let stood = self.styles.stood(&own, &self.numbers);
        // Without words it would be a line alone: each side is said, with its colour.
        let ruled = empty && self.styles.dress(&own, &self.numbers).ruled;
        if looks::edged(stood.walls) == want && !ruled { return own; }
        let mut all = told(&own);
        let sides = (!ruled).then(|| (looks::edged(self.styles.edges(&stood.name).walls()), looks::edged(stood.walls)));
        looks::walled(&mut all, sides, stood.walls.ground, &want);
        joined(&all)
    }
    // What a paragraph says itself is said beside its style, if that has it otherwise.
    fn stand(&mut self, own: &mut Said, want: &Want) {
        let lacks = |writer: &mut Self, own: &Said| { let stood = writer.styles.stood(&joined(own), &writer.numbers); let shown = writer.shown(&stood.name, want.quote); want.stand.lacks(want.own, want.align, want.page, &shown, &stood) };
        let first = lacks(self, own);
        if first == Lacks::default() { return; }
        // It may be only itself that says something else.
        let gone = first.gone(want.own, want.align);
        looks::unsaid(own, &gone);
        if let Some(close) = lacks(self, own).close {
            drop(own, &["w:contextualSpacing"]);
            if close { looks::unsaid(own, &Says { above: Some(0), below: Some(0), ..Says::default() }); }
            if lacks(self, own).close.is_some() { put(own, "w:contextualSpacing", &PARAGRAPH, format!("<w:contextualSpacing{}/>", if close { "" } else { " w:val=\"0\"" })); }
        }
        let says = lacks(self, own).says;
        if let Some(size) = says.size { looks::large(own, Some(size)); }
        looks::said_of(own, &want.stand.told(says));
    }

    // --- Tables ---

    fn table(&mut self, range: Range<usize>, depth: usize) {
        let of = self.of;
        let cell = |at: usize| match of.document.paragraphs[at].within[depth] { Frame::Cell(cell) => cell, _ => Cell { table: 0, row: 0, column: 0, down: 1, across: 1, head: false, align: Align::Own, face: 0, spread: 0, walls: 0 } };
        let mut cells: Vec<(Cell, Range<usize>)> = Vec::new();
        for at in range.clone() { let here = cell(at); match cells.last_mut() { Some((last, of)) if (last.row, last.column) == (here.row, here.column) => of.end = at + 1, _ => cells.push((here, at..at + 1)) } }
        let (rows, columns) = cells.iter().fold((0, 0), |(rows, columns), (cell, _)| (rows.max(cell.row + u32::from(cell.down)), columns.max(cell.column + cell.across)));
        let raw = of.document.containers.get(&cells[0].0.table).filter(|_| self.way != Way::Strict).map_or("", String::as_str);
        let mut said_there = raw.split('\0');
        let (own, grid, words) = (said_there.next().unwrap_or(""), said_there.next().unwrap_or(""), said_there.next());
        let new = raw.is_empty();
        // A new one looks as most of its cells do, and those that look otherwise say so.
        let usual = if new { cells::table(&of.document.walls(crate::walls::most(cells.iter().map(|(cell, _)| cell.walls)))) } else { String::new() };
        let own = if new { &usual } else { own };
        // How it is spread out: as the file says it, if that is how it is.
        let none = Spread::default();
        let spread = of.document.spread(cells[0].0.spread).filter(|own| own.columns.is_empty() || own.columns.len() == usize::from(columns)).unwrap_or(&none);
        let there = words.is_some_and(|words| crate::attributes::spread(words) == *spread);
        let out = self.beside && !of.document.paragraphs[range.start].within[..depth].iter().any(|frame| matches!(frame, Frame::Cell(_)));
        self.out.push_str("<w:tbl>");
        if new {
            let _ = write!(self.out, "<w:tblPr>{}</w:tblPr>", spread::dressed(own, spread, out));
        } else if there { let _ = write!(self.out, "<w:tblPr>{own}</w:tblPr>"); } else { let _ = write!(self.out, "<w:tblPr>{}</w:tblPr>", spread::dressed(own, spread, out)); }
        let same = there && children(grid).iter().filter(|(name, _)| *name == "w:gridCol").count() == usize::from(columns);
        if same { let _ = write!(self.out, "<w:tblGrid>{grid}</w:tblGrid>"); } else {
            // Columns that are as wide as their words need are so by a guess for a program that does not reckon them.
            let wide = guessed(&of.document, &cells, spread, usize::from(columns), self.sizes.paper.text());
            self.out.push_str("<w:tblGrid>");
            for wide in &wide { let _ = write!(self.out, "<w:gridCol w:w=\"{}\"/>", section::twips(*wide)); }
            self.out.push_str("</w:tblGrid>");
        }
        let same = if same { None } else { Some(spread) };
        let heads = heads(cells.iter().map(|(cell, _)| *cell));
        // How the cells of a column were before, for new ones; and the cells that reach further down.
        let mut faces: Vec<Id> = alloc::vec![0; usize::from(columns)];
        let usual = cells.iter().map(|(cell, _)| cell.face).find(|&face| face != 0).unwrap_or(0);
        let mut row_faces: Vec<Id> = alloc::vec![0; rows as usize];
        for (cell, _) in cells.iter().rev() { if cell.face != 0 { row_faces[cell.row as usize] = cell.face; } }
        let faces: Vec<Id> = cells.iter().map(|(cell, _)| {
            let column = &mut faces[usize::from(cell.column)];
            *column = if cell.face != 0 { cell.face } else if *column != 0 { *column } else { usual };
            *column
        }).collect();
        // What is to be said for the cells to look as they do.
        let said: Vec<cells::One> = cells.iter().zip(&faces).map(|((cell, _), &face)| { let own = self.face(face).split_once('\0').map_or("", |(_, own)| own); cells::One { cell: *cell, row: self.face(row_faces[cell.row as usize]).split_once('\0').map_or("", |(own, _)| own), own, foot: own, there: true } }).collect();
        let looks: Vec<(Walls, Walls)> = cells::given(self.styles, own, &said).into_iter().zip(&cells).map(|(is, (cell, _))| (is, of.document.walls(cell.walls))).collect();
        let looks: Vec<(Told, Option<High>)> = looks.iter().zip(&cells).map(|((is, want), (cell, _))| (cells::lacks(is, want, cell.head), Some(want.high).filter(|high| *high != is.high))).collect();
        let mut above: BTreeMap<u16, (u32, usize)> = BTreeMap::new();
        let mut nth = 0;
        for row in 0..rows {
            let end = nth + cells[nth..].iter().take_while(|(cell, _)| cell.row == row).count();
            let own = self.face(row_faces[row as usize]).split_once('\0').map_or("", |(own, _)| own);
            self.out.push_str("<w:tr>");
            let mut more = String::new();
            for (name, whole) in children(own) { if name == "w:trPr" { more.push_str(inside(whole)); } else { self.out.push_str(whole); } }
            if let Some(high) = looks[nth..end].first().and_then(|look| look.1) { more = cells::tall(&more, high); }
            if row < heads { more.insert_str(0, "<w:tblHeader/>"); }
            if let Some((what, hand)) = cells[nth..end].first().and_then(|first| self.told_of(first.1.start..cells[end - 1].1.end)).filter(|(what, _)| !more.contains(&format!("<w:{what} "))) {
                self.turns += 1;
                let says = self::hand(what, &hand);
                more.insert_str(more.find("<w:trPrChange").unwrap_or(more.len()), &format!("<w:{what} w:id=\"{}\"{}/>", TURNS + self.turns, says[3 + what.len()..].trim_end_matches('>')));
            }
            self.out.push_str(&around("w:trPr", &more));
            let mut column = 0u16;
            while column < columns {
                let mut ends = String::new();
                if let Some(&(until, of)) = above.get(&column) {
                    if until > row {
                        let across = cells[of].0.across;
                        self.cell(faces[of], usize::from(column)..usize::from(column + across), Some(false), same, &looks[of].0);
                        self.out.push_str("<w:p/></w:tc>");
                        column += across;
                        continue;
                    }
                }
                let own = nth;
                let Some((cell, inside)) = cells[nth..end].first().filter(|(cell, _)| cell.column == column).cloned() else {
                    // One that is nowhere.
                    self.cell(usual, usize::from(column)..usize::from(column) + 1, None, same, &Told::default());
                    ends.push_str("<w:p/></w:tc>");
                    self.out.push_str(&ends);
                    column += 1;
                    continue;
                };
                nth += 1;
                if cell.down > 1 { above.insert(column, (row + u32::from(cell.down), own)); }
                self.cell(faces[own], usize::from(column)..usize::from(column + cell.across), Some(true).filter(|_| cell.down > 1), same, &looks[own].0);
                self.blocks(inside, depth + 1, In::Cell);
                self.out.push_str("</w:tc>");
                column += cell.across;
            }
            self.out.push_str("</w:tr>");
        }
        self.out.push_str("</w:tbl>");
    }
    // Whether all that a row has was put in by one hand, or taken out: so was the row itself.
    fn told_of(&self, range: Range<usize>) -> Option<(&'static str, Hand)> {
        let of = &self.of.document;
        let mut first: Option<(bool, &Hand)> = None;
        for p in &of.paragraphs[range] {
            let words = p.rich.spans().filter(|(_, look)| !matches!(of.get(look.object), Some(Thing::Spot(_))) && !crate::changes::unseen(of, *look)).map(|(_, look)| look.change);
            for id in words.chain([p.end]) {
                let change = of.change(id)?;
                let (gone, hand) = match (&change.gone, &change.came) { (Some(hand), _) => (true, hand), (None, Some(hand)) => (false, hand), _ => return None };
                match first { Some((other, who)) if other != gone || who.who != hand.who => return None, Some(_) => {} None => first = Some((gone, hand)) }
            }
        }
        first.map(|(gone, hand)| (if gone { "del" } else { "ins" }, Hand { moved: false, ..hand.clone() }))
    }
    // A cell begins that takes these columns. `down`: it begins or goes on through several rows; `spread`: how the table is
    // spread out now, if the cells do not say it; `looks`: what else is to be said of how it looks.
    fn cell(&mut self, face: Id, columns: Range<usize>, down: Option<bool>, spread: Option<&Spread>, looks: &Told) {
        let across = columns.len();
        let mut own = told(self.face(face).split_once('\0').map_or("", |(_, own)| own));
        if let Some(spread) = spread { put(&mut own, "w:tcW", &CELL, spread::wide("w:tcW", spread, columns)); }
        if across > 1 { put(&mut own, "w:gridSpan", &CELL, format!("<w:gridSpan w:val=\"{across}\"/>")); }
        if let Some(begins) = down { put(&mut own, "w:vMerge", &CELL, if begins { "<w:vMerge w:val=\"restart\"/>" } else { "<w:vMerge/>" }.into()); }
        cells::say(&mut own, looks);
        self.out.push_str("<w:tc>");
        self.out.push_str(&around("w:tcPr", &joined(&own)));
    }

    // --- Words ---

    /// What is said of words that look so, with as much of what the file says as can stay. `link`: they are of a new link.
    fn looked(&mut self, raw: &str, look: &Look, link: bool, ground: &Grounds) -> String {
        let number = reckoned(self.of.document.get(look.object));
        let key = (String::from(raw), ground.nth, link, Look { link: Id::from(look.link != 0), object: Id::from(look.object != 0) + Id::from(number), face: 0, said: 0, change: 0, ..*look });
        if let Some(known) = self.looks.get(&key) { return known.clone(); }
        let mut own = told(raw);
        self.look(&mut own, look, link, ground.of(look, number));
        let found = joined(&own);
        self.looks.insert(key, found.clone());
        found
    }
    fn look(&mut self, own: &mut Said, look: &Look, link: bool, ground: &Ground) {
        let styles = self.styles;
        let now = |own: &Said| styles.look(&joined(own));
        let is = |own: &Said, marks: Marks| ground.marked(&now(own).0.says, look, marks);
        let lettered = |own: &Said| ground.letters(&now(own).0.says, look);
        let has = |own: &Said, name: &str| own.iter().any(|(other, _)| other == name);
        if look.link == 0 && styles.link(&now(own).0.style) { drop(own, &["w:rStyle"]); }
        if look.object == 0 && now(own).1 { drop(own, &["w:vanish", "w:specVanish"]); if now(own).1 { drop(own, &["w:rStyle"]); } }
        // A style of the file that says letters, a size or room between them where the words have none goes: nothing else can say so.
        if let Some(style) = own.iter().find(|(name, _)| name == "w:rStyle").map(|(_, whole)| styles.look(whole).0.says) {
            if (style.font.is_some() && look.font.is_none() && look.marks & CODE == 0) || (style.size.is_some() && look.size.is_none()) || (style.apart.is_some() && look.apart.is_none()) { drop(own, &["w:rStyle"]); }
        }
        if !lettered(own) {
            looks::font(own, None);
            if !lettered(own) && look.marks & CODE != 0 && !has(own, "w:rStyle") && !link { let id = self.need(Family::Words, "HTML Code"); put(own, "w:rStyle", &WORDS, format!("<w:rStyle w:val=\"{}\"/>", escaped(&id))); }
            if !lettered(own) && look.marks & CODE == 0 && now(own).0.says.on & CODE != 0 { drop(own, &["w:rStyle"]); }
            if !lettered(own) { let (font, typeface) = ground.font(look); looks::font(own, Some(typeface.unwrap_or(&self.letters[font as usize]))); }
        }
        if !ground.large(&now(own).0.says, look) {
            looks::points(own, None);
            if !ground.large(&now(own).0.says, look) { looks::points(own, Some(ground.size(look))); }
        }
        if !ground.spaced(&now(own).0.says, look) {
            drop(own, &["w:spacing"]);
            if !ground.spaced(&now(own).0.says, look) { looks::spaced(own, ground.apart(look)); }
        }
        if link && !has(own, "w:rStyle") { let id = self.need(Family::Words, "Hyperlink"); put(own, "w:rStyle", &WORDS, format!("<w:rStyle w:val=\"{}\"/>", escaped(&id))); }
        for (marks, names, yes, no) in [
            (STRONG, &["w:b", "w:bCs"][..], "<w:b/>", "<w:b w:val=\"0\"/>"), (EMPHASIS, &["w:i", "w:iCs"][..], "<w:i/>", "<w:i w:val=\"0\"/>"), (STRUCK, &["w:strike", "w:dstrike"][..], "<w:strike/>", "<w:strike w:val=\"0\"/>"),
            (UNDERLINE, &["w:u"][..], "<w:u w:val=\"single\"/>", "<w:u w:val=\"none\"/>"),
            (RAISED | LOWERED, &["w:vertAlign"][..], if look.marks & RAISED != 0 { "<w:vertAlign w:val=\"superscript\"/>" } else { "<w:vertAlign w:val=\"subscript\"/>" }, "<w:vertAlign w:val=\"baseline\"/>"),
        ] {
            if is(own, marks) { continue; }
            drop(own, names);
            if !is(own, marks) { put(own, names[0], &WORDS, if ground.wants(look, marks) != 0 { yes } else { no }.into()); }
        }
        if !is(own, CAPITALS | SMALL) {
            drop(own, &["w:caps", "w:smallCaps"]);
            let (all, wants) = ([(CAPITALS, "w:caps"), (SMALL, "w:smallCaps")], ground.wants(look, CAPITALS | SMALL));
            if !is(own, CAPITALS | SMALL) { for (_, name) in all.iter().filter(|(mark, _)| wants & mark != 0) { put(own, name, &WORDS, format!("<{name}/>")); } }
            // What a style says of the other one is taken back with its own name.
            for (mark, name) in all { if !is(own, CAPITALS | SMALL) && wants & mark == 0 && ground.gives(&now(own).0.says) & mark != 0 { put(own, name, &WORDS, format!("<{name} w:val=\"0\"/>")); } }
        }
        let hex = |[r, g, b]: [u8; 3]| format!("{r:02X}{g:02X}{b:02X}");
        if !ground.inked(&now(own).0.says, look) {
            drop(own, &["w:color", "w14:textFill"]);
            if !ground.inked(&now(own).0.says, look) { put(own, "w:color", &WORDS, format!("<w:color w:val=\"{}\"/>", ground.ink(look).map_or("auto".into(), hex))); }
        }
        if now(own).0.says.behind.flatten() != look.behind {
            drop(own, &["w:highlight", "w:shd"]);
            if now(own).0.says.behind.flatten() != look.behind {
                match look.behind.and_then(marker) {
                    Some(name) => put(own, "w:highlight", &WORDS, format!("<w:highlight w:val=\"{name}\"/>")),
                    None => put(own, "w:shd", &WORDS, format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", look.behind.map_or("auto".into(), hex))),
                }
            }
        }
    }

    fn rich(&mut self, rich: &Rich, ground: &Grounds) {
        // The elements around runs that are open: how each begins, and how it ends; those of changes get numbers.
        let mut open: Vec<(String, String)> = Vec::new();
        // Where the run of a note stands whose sign is in the words after it.
        let mut signed: Option<Range<usize>> = None;
        for (range, look) in rich.spans() {
            let mut face = self.face(look.face).split('\0');
            let raw = face.next().unwrap_or("");
            // A link stands in controls, and what was put in or taken out in a link.
            let steps: Vec<&str> = face.collect();
            let (link, new) = self.link(look.link);
            let mut around: Vec<(String, String)> = steps.iter().map(|step| (String::from(*step), closing(step))).collect();
            if !link.is_empty() { around.push((link, "</w:hyperlink>".into())); }
            let gone = self.of.document.gone(look.change);
            if let Some(change) = self.of.document.change(look.change) { around.extend(done(change).into_iter().map(|step| { let ends = closing(&step); (step, ends) })); }
            let along = open.iter().zip(&around).take_while(|(a, b)| a == b).count();
            for (_, end) in open.drain(along..).rev() { self.out.push_str(&end); }
            for step in around.drain(along..) { self.begin(&step.0); open.push(step); }
            let mut from = self.out.len();
            if look.object != 0 { for _ in rich.text[range].chars() { self.object(&look, raw, new, ground); } }
            else {
                let own = self.looked(raw, &look, new, ground);
                self.out.push_str("<w:r>");
                self.out.push_str(&self::around("w:rPr", &own));
                if gone { let mut words = String::new(); say(&mut words, &rich.text[range]); self.out.push_str(&deleted(&words)); } else { say(&mut self.out, &rich.text[range]); }
                self.out.push_str("</w:r>");
            }
            // The two are one run, else LibreOffice gives the note a number too.
            if let Some(before) = signed.take().filter(|before| before.end == from) {
                let run = &self.out[before.clone()];
                let head = run.find("</w:rPr>").filter(|_| run.starts_with("<w:r><w:rPr>")).map_or(5, |at| at + 8);
                if self.out[from..].starts_with(&run[..head]) && (head > 5 || !self.out[from..].starts_with("<w:r><w:rPr")) { from -= 6; self.out.replace_range(from..from + 6 + head, ""); }
            }
            if self.out[from..].contains(" w:customMarkFollows=") { signed = Some(from..self.out.len()); }
        }
        for (_, end) in open.drain(..).rev() { self.out.push_str(&end); }
    }

    // The beginning of an element around runs: one that tells of a change has a number.
    fn begin(&mut self, step: &str) {
        let Some(name) = ["<w:ins", "<w:del", "<w:moveTo", "<w:moveFrom"].iter().find(|name| step.strip_prefix(**name).is_some_and(|rest| rest.starts_with(' '))) else { self.out.push_str(step); return };
        self.turns += 1;
        let _ = write!(self.out, "{name} w:id=\"{}\"{}", TURNS + self.turns, &step[name.len()..]);
    }

    // How a link begins, and whether it is new; nothing for none.
    fn link(&mut self, id: Id) -> (String, bool) {
        let of = self.of;
        let Some(Thing::Link { to, title }) = of.document.get(id) else { return (String::new(), false) };
        let raw = of.document.originals.get(&id).map(String::as_str).unwrap_or("");
        let old = first(raw);
        // The file's own, if it still leads there from this part.
        if let Some(tag) = &old {
            let mut there = said(tag, "id").and_then(|id| self.leads.all[self.part].get(id)).map_or(String::new(), |relation| relation.to.clone());
            let anchor = owned(tag, "anchor");
            if !anchor.is_empty() || there.is_empty() && said(tag, "anchor").is_some() { there = format!("{there}#{anchor}"); }
            if there == *to && owned(tag, "tooltip") == *title { return (raw.into(), false); }
        }
        let mut out = String::from("<w:hyperlink");
        match to.strip_prefix('#') {
            Some(name) => { let _ = write!(out, " w:anchor=\"{}\"", escaped(name)); }
            None if to.is_empty() => {}
            None => { let id = self.leads.to(self.part, "hyperlink", to, true); let _ = write!(out, " r:id=\"{id}\""); }
        }
        if !title.is_empty() { let _ = write!(out, " w:tooltip=\"{}\"", escaped(title)); }
        if let Some(tag) = &old { for (name, value) in tag.attributes() { if matches!(name, b"w:history" | b"w:tgtFrame" | b"w:docLocation") { let _ = write!(out, " {}=\"{}\"", String::from_utf8_lossy(name), String::from_utf8_lossy(value)); } } }
        out.push('>');
        (out, old.is_none())
    }

    // The characters of a run.
    fn object(&mut self, look: &Look, raw: &str, link: bool, ground: &Grounds) {
        let of = self.of;
        let original = of.document.originals.get(&look.object).map(String::as_str);
        let inner = match of.document.get(look.object) {
            Some(Thing::Kept(kept)) if kept.what == "section" => return,
            Some(Thing::Kept(kept)) if among(&kept.file) => { if of.document.gone(look.change) { self.out.push_str(&deleted(&kept.file)); } else { self.out.push_str(&kept.file); } return; }
            // The sign of a new comment has the look of such signs.
            Some(Thing::Kept(kept)) if kept.what == COMMENT && !raw.contains("<w:rStyle ") && (self.way == Way::Strict || !remarks::sign(kept).is_some_and(|(name, _)| self.marks.contains(name.as_str()))) => {
                let id = self.need(Family::Words, "annotation reference");
                self.out.extend(["<w:r><w:rPr><w:rStyle w:val=\"", &escaped(&id), "\"/></w:rPr>", &kept.file, "</w:r>"]);
                return;
            }
            Some(Thing::Kept(kept)) => if of.document.gone(look.change) { deleted(&kept.file) } else { kept.file.clone() },
            Some(Thing::Count(count)) => {
                let own = around("w:rPr", &self.looked(raw, look, link, ground));
                let field = captions::run(&own, match count { Count::Page => " PAGE ", Count::Pages => " NUMPAGES " }, "1");
                if of.document.gone(look.change) { self.out.push_str(&deleted(&field)); } else { self.out.push_str(&field); }
                return;
            }
            Some(Thing::Nth { of: series, is }) => {
                let own = around("w:rPr", &self.looked(raw, look, link, ground));
                let field = captions::run(&own, &captions::says(series), &crate::series::shown(*is));
                if of.document.gone(look.change) { self.out.push_str(&deleted(&field)); } else { self.out.push_str(&field); }
                return;
            }
            Some(Thing::Refer { to, by, is }) => {
                let own = around("w:rPr", &self.looked(raw, look, link, ground));
                let field = refers::written(&own, &original.and_then(|raw| raw.split_once('\0')).map_or_else(|| refers::says(to, *by), |(says, _)| says.into()), is);
                if of.document.gone(look.change) { self.out.push_str(&deleted(&field)); } else { self.out.push_str(&field); }
                return;
            }
            Some(image @ Thing::Image { .. }) => self.picture(look.object, image, original),
            Some(Thing::Box(_)) => {
                let own = around("w:rPr", &self.looked(raw, look, link, ground));
                self.out.extend(["<w:r>", &own]);
                self.boxed(look.object, original);
                self.out.push_str("</w:r>");
                return;
            }
            Some(Thing::Note(_)) => {
                let (part, name) = self.place(look.object);
                // Its sign is raised, and nothing is said of that.
                let mut from = told(raw);
                if self.styles.look(raw).0.says.on & RAISED == 0 && original.is_none() { let id = self.need(Family::Words, "footnote reference"); put(&mut from, "w:rStyle", &WORDS, format!("<w:rStyle w:val=\"{}\"/>", escaped(&id))); }
                let raw = joined(&from);
                let raised = if look.marks & LOWERED != 0 { 0 } else { self.styles.look(&raw).0.says.on & RAISED };
                let own = self.looked(&raw, &Look { marks: look.marks | raised, ..*look }, link, ground);
                let what = if part == 1 { "w:footnoteReference" } else { "w:endnoteReference" };
                let own = around("w:rPr", &own);
                let reference = original.and_then(|raw| raw.split('\0').next()).filter(|raw| first(raw).is_some_and(|tag| tag.name == what.as_bytes() && said(&tag, "id") == Some(&name)));
                let _ = match reference { Some(raw) => write!(self.out, "<w:r>{own}{raw}</w:r>"), None => write!(self.out, "<w:r>{own}<{what} w:id=\"{}\"/></w:r>", escaped(&name)) };
                return;
            }
            _ => return,
        };
        let own = around("w:rPr", &self.looked(raw, look, link, ground));
        self.out.extend(["<w:r>", &own, &inner, "</w:r>"]);
    }

    // --- Notes ---

    /// The part a note goes to, and its name there: its own one, or a new footnote.
    fn place(&mut self, id: Id) -> (usize, String) {
        if let Some(known) = self.noted.get(&id) { return known.clone(); }
        let own = self.of.document.originals.get(&id).and_then(|raw| { let mut said = raw.split('\0').skip(1); Some((said.next()?.parse::<usize>().ok().filter(|part| (1..3).contains(part))?, String::from(said.next()?))) });
        let place = match own.filter(|place| !self.taken.contains(place)) {
            Some(place) => place,
            None => {
                let there = &self.document.source.text;
                let old = &self.texts.parts[1];
                let known = noted(there, if old.end <= there.len() { old.clone() } else { 0..0 });
                let most = known.keys().filter_map(|name| name.parse::<u32>().ok()).chain(self.taken.iter().filter(|(part, _)| *part == 1).filter_map(|(_, name)| name.parse().ok())).max().unwrap_or(0);
                (1, (most + 1).to_string())
            }
        };
        self.taken.insert(place.clone());
        self.noted.insert(id, place.clone());
        place
    }
    // A note begins with its sign.
    fn sign(&mut self, here: &Paragraph) {
        let Some(Frame::Note(id)) = here.within.first() else { return };
        let original = self.of.document.originals.get(id).map(|raw| { let mut said = raw.split('\0').skip(3); (said.next().unwrap_or(""), said.next().unwrap_or("")) });
        let (sign, gap) = match original {
            Some((sign, gap)) => (String::from(sign), gap),
            None => { let id = self.need(Family::Words, "footnote reference"); (format!("<w:r><w:rPr><w:rStyle w:val=\"{}\"/></w:rPr><w:footnoteRef/></w:r>", escaped(&id)), " ") }
        };
        if sign.is_empty() { return; }
        self.out.push_str(&sign);
        // A space after the sign is no part of the words.
        let gap = if gap.is_empty() && here.rich.text.starts_with([' ', '\t']) { " " } else { gap };
        if !gap.is_empty() { self.out.push_str("<w:r>"); say(&mut self.out, gap); self.out.push_str("</w:r>"); }
    }

    // --- Boxes ---

    // A box with its words, which are paragraphs like others.
    fn boxed(&mut self, id: Id, raw: Option<&str>) {
        let of = self.of;
        let (Some(look), Some(range)) = (of.looks.get(&id), of.boxes.get(&id)) else { return };
        self.pictures += 1;
        let high = crate::boxes::high(&of.document, &of.document.paragraphs[range.clone()], look);
        let [before, behind] = super::boxes::written(raw, look, high, self.pictures, &raw.map_or(self.sizes.paper, |raw| self.sizes.was(id, raw)), &self.texts.theme);
        let way = self.boxes.get(&id).copied().unwrap_or(Way::Strict);
        // Its lists are none of those around it, which go on with the numbers they had.
        let (way, bullets) = (core::mem::replace(&mut self.way, way), self.bullets.clone());
        self.out.push_str(&before);
        self.blocks(range.clone(), 1, In::End);
        self.out.push_str(&behind);
        (self.way, self.bullets) = (way, bullets);
    }

    // --- Pictures ---

    fn picture(&mut self, id: Id, picture: &Thing, raw: Option<&str>) -> String {
        let Thing::Image { from, words, title, .. } = picture else { return String::new() };
        // Hundredths of the text's, or 0: its own; where it stands, and how it is shown.
        let (width, site, pose) = self.of.stands.get(&id).copied().unwrap_or_default();
        if let Some(raw) = raw {
            // It may have come from another part.
            for part in 0..self.leads.all.len() {
                let Some(Thing::Image { from: old, words: said, title: called, .. }) = image(raw, &self.leads.all[part]) else { continue };
                if old != *from { continue; }
                let mut out = if part == self.part { String::from(raw) } else { self.leads.moved(raw, part, self.part) };
                if (said, called) != (words.clone(), title.clone()) { let Some(other) = titled(&out, words, title) else { continue }; out = other; }
                let (paper, own) = (self.sizes.was(id, raw), self.sizes.own(from));
                let said = shown(raw, &paper);
                let (_, stands, was) = said.shows(paper.text(), own);
                let (wide, high) = (Stated { site, ..said }.shows(self.sizes.paper.text(), own).0 != width || width == 0 && was.cut != pose.cut, (was.cut, was.high) != (pose.cut, pose.high));
                if wide || high { if let Some(wide) = if wide { self.sizes.wide(from, width, &pose) } else { Some(said.sides.0) } { out = sized(&out, wide, if high { self.sizes.high(from, wide, &pose) } else { None }); } }
                let turned = was.turn != pose.turn || pose.turn > 0 && (wide || high);
                if (was.cut, was.mirrored, was.turn) != (pose.cut, pose.mirrored, pose.turn) { let Some(other) = posed(&out, &pose, self.texts.strict) else { continue }; out = other; }
                if turned { out = beyond(&out, &pose); }
                if stands != site || turned && site.is_some() { self.pictures += 1; let Some(other) = stood(&out, site.as_ref(), &pose, self.pictures) else { continue }; out = other; }
                return out;
            }
        }
        self.pictures += 1;
        let inside = self.texts.all.contains(from) || self.put.has(from);
        let link = self.leads.to(self.part, "image", from, !inside);
        // As large as it is at 96 dots an inch, but no wider than the text.
        let wide = self.sizes.wide(from, width, &pose).unwrap_or(4.0);
        let [cx, cy] = [wide, self.sizes.high(from, wide, &pose).unwrap_or(wide * 0.75)].map(|side| ((side * EMUS + 0.5) as u32).clamp(9525, 60_000_000));
        let nth = 9000 + self.pictures;
        let titled = if title.is_empty() { String::new() } else { format!(" title=\"{}\"", escaped(title)) };
        let kind = if self.texts.strict { "http://purl.oclc.org/ooxml/drawingml/picture" } else { "http://schemas.openxmlformats.org/drawingml/2006/picture" };
        let sides = (cx as f32 / EMUS, cy as f32 / EMUS);
        let extent = format!("<wp:extent cx=\"{cx}\" cy=\"{cy}\"/>{}", beside(&pose, sides));
        let rest = format!("<wp:docPr id=\"{nth}\" name=\"Picture {nth}\" descr=\"{}\"{titled}/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri=\"{kind}\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{nth}\" name=\"Picture {nth}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:{}=\"{link}\"/>{}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm{}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>", escaped(words), if inside { "embed" } else { "link" }, cut(&pose, self.texts.strict), turning(&pose));
        format!("<w:drawing>{}</w:drawing>", holder(site.as_ref(), over(&pose, sides), self.pictures, "", &extent, &rest))
    }
}

/// What is cut away of a picture, as a file says it: its sides in thousandths of a hundredth.
fn cut(pose: &Pose, strict: bool) -> String {
    if pose.cut == [0; 4] { return String::new(); }
    let [above, right, below, left] = pose.cut.map(i32::from);
    let sides: String = [("l", left), ("t", above), ("r", right), ("b", below)].into_iter().filter(|(_, side)| *side != 0).map(|(name, side)| if strict { format!(" {name}=\"{}%\"", crate::pose::tenths(side)) } else { format!(" {name}=\"{}\"", side * 100) }).collect();
    format!("<a:srcRect{sides}/>")
}
fn turning(pose: &Pose) -> String { format!("{}{}", if pose.turn > 0 { format!(" rot=\"{}\"", u32::from(pose.turn) * 6000) } else { String::new() }, if pose.mirrored { " flipH=\"1\"" } else { "" }) }
/// The room that one that is turned takes beside its sides.
fn beside(pose: &Pose, sides: (f32, f32)) -> String {
    if pose.turn == 0 { return String::new(); }
    let more = over(pose, sides);
    let [across, down] = [more.0, more.1].map(|more| (more.max(0.0) * EMUS + 0.5) as u32);
    format!("<wp:effectExtent l=\"{across}\" t=\"{down}\" r=\"{across}\" b=\"{down}\"/>")
}
fn beyond(raw: &str, pose: &Pose) -> String {
    let bare = match find(raw, "wp:effectExtent") { Some(found) => [&raw[..found.whole.start], &raw[found.whole.end..]].concat(), None => raw.into() };
    match find(&bare, "wp:extent") { Some(found) => [&bare[..found.whole.end], &beside(pose, stated(raw)), &bare[found.whole.end..]].concat(), None => bare }
}
/// A picture that is cut, mirrored and turned otherwise, if it is said in the newer way.
fn posed(raw: &str, pose: &Pose, strict: bool) -> Option<String> {
    let bare = match find(raw, "a:srcRect") { Some(found) => [&raw[..found.whole.start], &raw[found.whole.end..]].concat(), None => raw.into() };
    let at = find(&bare, "a:blip")?.whole.end;
    let out = [&bare[..at], &cut(pose, strict), &bare[at..]].concat();
    let shape = find(&out, "pic:spPr")?.whole;
    let found = find(&out[shape.clone()], "a:xfrm")?.tag;
    let tag = shape.start + found.start..shape.start + found.end;
    let kept: String = first(&out[tag.clone()])?.attributes().filter(|(name, _)| !matches!(*name, b"rot" | b"flipH" | b"flipV")).map(|(name, value)| format!(" {}=\"{}\"", String::from_utf8_lossy(name), String::from_utf8_lossy(value))).collect();
    Some(format!("{}<a:xfrm{kept}{}{}{}", &out[..tag.start], turning(pose), if out[tag.clone()].ends_with("/>") { "/>" } else { ">" }, &out[tag.end..]))
}

/// What holds something drawn: among the words, or where it stands of its own, as far from words beside it as Word has it; `more`: how far
/// one that is turned goes over its sides; `spaces`: the names that its tag declares.
pub fn holder(site: Option<&Site>, more: (f32, f32), nth: usize, spaces: &str, extent: &str, rest: &str) -> String {
    let Some(site) = site else { return format!("<wp:inline{spaces} distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">{extent}{rest}</wp:inline>") };
    // A tenth of a millimetre is 3600 of its units.
    let far = |tenths: i16, more: f32| format!("<wp:posOffset>{}</wp:posOffset>", i32::from(tenths) * 3600 + (more * EMUS) as i32);
    let across = match site.across { Across::Left => "<wp:align>left</wp:align>".into(), Across::Middle => "<wp:align>center</wp:align>".into(), Across::Right => "<wp:align>right</wp:align>".into(), Across::At(n) => far(n, more.0) };
    let (of, down) = match site.down { Down::Lower(n) => ("paragraph", far(n, more.1)), Down::Sheet(n) => ("page", far(n, more.1)) };
    let (wrap, behind, over) = match site.wrap { Wrap::Both => ("<wp:wrapSquare wrapText=\"bothSides\"/>", 0, 0), Wrap::Left => ("<wp:wrapSquare wrapText=\"left\"/>", 0, 0), Wrap::Right => ("<wp:wrapSquare wrapText=\"right\"/>", 0, 0), Wrap::Apart => ("<wp:wrapTopAndBottom/>", 0, 0), Wrap::Over => ("<wp:wrapNone/>", 0, 1), Wrap::Behind => ("<wp:wrapNone/>", 1, 1) };
    format!("<wp:anchor{spaces} distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"{behind}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"{over}\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"column\">{across}</wp:positionH><wp:positionV relativeFrom=\"{of}\">{down}</wp:positionV>{extent}{wrap}{rest}</wp:anchor>", 251_658_240 + nth)
}
/// Something drawn that stands otherwise, if it is said in the newer way; `pose`: how it is turned.
pub fn stood(raw: &str, site: Option<&Site>, pose: &Pose, nth: usize) -> Option<String> {
    let old = find(raw, "wp:anchor").or_else(|| find(raw, "wp:inline"))?;
    let within = &raw[old.inside.clone()];
    let part = |name: &str| find(within, name).map(|found| &within[found.whole]);
    let spaces: String = first(&raw[old.tag.clone()])?.attributes().filter(|(name, _)| name.starts_with(b"xmlns")).map(|(name, value)| format!(" {}=\"{}\"", String::from_utf8_lossy(name), String::from_utf8_lossy(value))).collect();
    let extent = [part("wp:extent")?, part("wp:effectExtent").unwrap_or_default()].concat();
    let rest = [part("wp:docPr")?, part("wp:cNvGraphicFramePr").unwrap_or_default(), part("a:graphic")?].concat();
    Some([&raw[..old.whole.start], &holder(site, over(pose, stated(raw)), nth, &spaces, &extent, &rest), &raw[old.whole.end..]].concat())
}
/// Something drawn with other words said of it.
fn titled(raw: &str, words: &str, title: &str) -> Option<String> {
    let found = find(raw, "wp:docPr")?;
    let tag = first(&raw[found.tag.clone()])?;
    let mut out = String::from("<wp:docPr");
    for (name, value) in tag.attributes() { if !matches!(name, b"descr" | b"title") { let _ = write!(out, " {}=\"{}\"", String::from_utf8_lossy(name), String::from_utf8_lossy(value)); } }
    let _ = write!(out, " descr=\"{}\"", escaped(words));
    if !title.is_empty() { let _ = write!(out, " title=\"{}\"", escaped(title)); }
    out.push_str(if found.empty { "/>" } else { ">" });
    Some([&raw[..found.tag.start], &out, &raw[found.tag.end..]].concat())
}
/// Something drawn as wide as is said, in inches, and as high, or as high as it then is.
fn sized(raw: &str, wide: f32, tall: Option<f32>) -> String {
    if let Some((tag, style)) = styled(raw).filter(|_| !raw.contains("<wp:extent ")) {
        let (was, high) = sides(&style);
        if was <= 0.0 { return raw.into(); }
        let mut now: Vec<String> = style.split(';').filter(|one| !matches!(one.split(':').next().map(str::trim), Some("width" | "height" | "") | None)).map(String::from).collect();
        now.push(format!("width:{:.2}pt", wide * 72.0));
        if high > 0.0 { now.push(format!("height:{:.2}pt", tall.unwrap_or(high * wide / was) * 72.0)); }
        let Some(of) = first(&raw[tag.clone()]) else { return raw.into() };
        let mut out = format!("<{}", String::from_utf8_lossy(of.name));
        for (name, value) in of.attributes() { if name == b"style" { let _ = write!(out, " style=\"{}\"", escaped(&now.join(";"))); } else { let _ = write!(out, " {}=\"{}\"", String::from_utf8_lossy(name), String::from_utf8_lossy(value).replace('"', "&quot;")); } }
        out.push_str(if raw[tag.clone()].ends_with("/>") { "/>" } else { ">" });
        return [&raw[..tag.start], &out, &raw[tag.end..]].concat();
    }
    let Some((cx, cy)) = find(raw, "wp:extent").and_then(|found| first(&raw[found.tag]).and_then(|tag| Some((said(&tag, "cx")?.parse::<u64>().ok()?, said(&tag, "cy")?.parse::<u64>().ok()?)))).filter(|(cx, cy)| *cx > 0 && *cy > 0 && *cx < 1 << 40 && *cy < 1 << 40) else { return raw.into() };
    let to = ((wide * EMUS + 0.5) as u64).max(1);
    let tall = tall.map_or(cy * to / cx, |tall| (tall * EMUS + 0.5) as u64).max(1);
    let old = [format!("cx=\"{cx}\" cy=\"{cy}\""), format!("cx='{cx}' cy='{cy}'")];
    old.iter().fold(String::from(raw), |raw, old| raw.replace(old, &format!("cx=\"{to}\" cy=\"{tall}\"")))
}
