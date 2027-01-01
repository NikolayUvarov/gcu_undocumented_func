//! An OpenDocument text read (258-APP-0341). What a document here has no place for is kept as the file has it, or is told of
//! the block it stands in: that block stays as it is while nobody changes it.
use super::blank::SPACES;
use super::ranks;
use super::styles::{Counts, bare, Dress, Family, Styles, NUMBERS};
use super::changes::{named, regions, rooms, solid, stands_there, ticked, Region};
use super::{boxes, captions, contents, refers};
use super::ends::{self, joined, parts, Shown};
use super::{address, cells, spread, DOCUMENT};
use crate::attributes;
use crate::boxes::Boxed;
use crate::changes::{caged, unseen, Changes, CHANGE};
use crate::comments::COMMENT;
use crate::doc::*;
use crate::office::captions::{differing, lacking, taken, Series, OTHERS};
use crate::office::xml::{attributes, children, first, put, text as written, usual, value, Attributes};
use crate::office::own::single;
use crate::office::refers::{resolved, Known};
use crate::office::{boxed, narrowed, spaced, Has, Says, BOXES, LARGEST};
use crate::paper::Paper;
use crate::pictures::{Own, Said, Wide};
use crate::pose::{thousandths, turned, Pose};
use crate::site::{falls, inches, lies, Across, At, From, Site, Wrap};
use crate::styles::Styles as Looks;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::numbers::Form;
use mind::package::{owned, said, Files};
use mind::xml::{local, unescape, Event, Reader as Xml, Tag};

type Done<T = ()> = Result<T, &'static str>;
const DAMAGED: &str = "the file is damaged";
/// How deep containers, and words in words, stand in each other at most.
const DEEP: usize = 60;
/// How many cells a table has at most, with what stands in those that are repeated.
const CELLS: usize = 200_000;
/// How much is told of the words in something kept.
const SHORT: usize = 60;

/// The document in a file's bytes, without the file itself.
pub fn read(bytes: &[u8]) -> Result<Document, &'static str> {
    let files = Files::open(bytes, LARGEST, "this is no whole .odt file")?;
    if let Some(kind) = files.read("mimetype")?.filter(|kind| !kind.trim_ascii().starts_with(DOCUMENT.as_bytes())) {
        return Err(if kind.starts_with(b"application/vnd.oasis.opendocument.spreadsheet") { "this is a workbook, which calc opens" } else { "this is a file of another kind than a text" });
    }
    let manifest = text(files.read("META-INF/manifest.xml")?.unwrap_or_default())?;
    if manifest.contains("encryption-data") { return Err("the file is locked with a password"); }
    let named = usual(text(files.read("styles.xml")?.unwrap_or_default())?, &SPACES);
    let mut refers = None;
    loop {
        let content = usual(text(files.read("content.xml")?.ok_or("this is no .odt file")?)?, &SPACES);
        let mut document = made(&files, content, &named, &manifest, refers.as_ref())?;
        // With some that are no references here it is read once more.
        refers = resolved(&mut document);
        if refers.is_none() { document.source.heads = crate::contents::read(&document); return Ok(document); }
    }
}
fn made(files: &Files, content: String, named: &str, manifest: &str, refers: Option<&Known>) -> Result<Document, &'static str> {
    let mut document = parsed(content, named, manifest, &|name| files.has(name), None, refers)?;
    super::remarks::gather(&mut document);
    (document.paper, document.source.apart) = super::layouts::most(&document.source.text[parts(&document.source.text).main], named).unwrap_or_default();
    let heads = crate::sheets::heads(&document);
    crate::sheets::headed(&mut document, heads);
    settled(&mut document);
    document.source.paper = document.paper;
    crate::sheets::held(&mut document);
    let settings = text(files.read("settings.xml")?.unwrap_or_default()).unwrap_or_default();
    let mut styles = Styles::default().set(&settings);
    styles.read(named, false);
    styles.held(&document.source.text);
    styles.offer(super::blank::STYLES, &Default::default());
    document.source.named = crate::office::looks::named(&document, |face| styles.of(bare(face)), super::styles::standard());
    let (book, names) = (styles.book(), document.source.named.clone());
    document.styles = Looks { step: super::looks::step(named), ..book.table(&names) };
    super::ranks::read(&mut document, &styles, None);
    document.source.styles = document.styles;
    let there = stands_there(&document, &document.paragraphs);
    single(&mut document, &there, (&book, &names), &Default::default(), |face| styles.stood(face), |face, words| styles.words(bare(face), words));
    document.widened(files, &|raw, paper, own| drawn(raw, &styles, paper, own));
    crate::boxes::dressed(&mut document, |raw, paper| boxes::look(raw, &styles, paper));
    if files.archive.entries().any(|entry| entry.name.starts_with("Basic/") || entry.name.starts_with("Scripts/")) { leave(&mut document.source.beside, "programs of its own"); }
    Ok(document)
}

/// A sheet that is the same as that before it is but a page that begins; so is the first, which stays where a kind of pages is asked for.
pub fn settled(document: &mut Document) {
    let first = document.paragraphs.iter().position(|p| !crate::sheets::aside(p)).filter(|&first| document.paragraphs[first].page.sheet().is_some());
    crate::sheets::settled(document, |a, b| a == b);
    if let Some(first) = first { document.paragraphs[first].page = Opens::page(); }
}

/// The document in the parts of a package; `series`: those of captions whose numbers are counted, if not the file says which can be;
/// `refers`: what references there are, if not all that can be some.
pub fn parsed(content: String, named: &str, manifest: &str, has: Has, series: Option<&Series>, refers: Option<&Known>) -> Result<Document, &'static str> {
    let (mut content, shown, others) = joined(content, named);
    let numbers = if series.is_some() { Vec::new() } else { captions::all(&content, parts(&content).main) };
    let mut series = series.cloned().unwrap_or_else(|| if numbers.is_empty() { Series::new() } else { taken(&numbers, captions::all(&content, parts(&content).main.end..content.len()).iter()) });
    loop {
        let mut document = counting(content, (&shown, others), named, manifest, has, (&series, refers))?;
        // One that is in something kept is not counted with the others: then all of them stay as they are.
        if series.is_empty() || numbers.is_empty() || !lacking(&document, &numbers, &mut series) {
            crate::series::renumbered(&mut document);
            let others = differing(&document.source.text, numbers, &series);
            if others > 0 { document.source.beside.push((OTHERS.into(), others)); }
            return Ok(document);
        }
        content = core::mem::take(&mut document.source.text);
    }
}
// The same with the series that are counted.
fn counting(content: String, (shown, others): (&[Shown], usize), named: &str, manifest: &str, has: Has, (series, refers): (&Series, Option<&Known>)) -> Result<Document, &'static str> {
    let all = parts(&content);
    let mut styles = Styles::default();
    styles.read(named, false);
    styles.held(&content);
    let papers = super::layouts::papers(&content[all.main.clone()], named).map(|(_, papers)| papers).unwrap_or_default();
    let mut reader = Reader {
        papers, xml: Xml::within(content.as_bytes(), 0, all.main.end), series, refers, text: &content, styles: &styles, has, document: Document::default(), within: Vec::new(), notes: Vec::new(), rich: Rich::default(), gap: true,
        met: BTreeMap::new(), dresses: BTreeMap::new(), walls: Default::default(), kinds: kinds(manifest), numbered: BTreeMap::new(), deepest: 0, bare: Vec::new(), spare: 4 << 20, away: false, torn: false, quote: None, code: false, coded: false, note: false, boxed: false, fragile: Vec::new(), odd: 0,
        regions: BTreeMap::new(), ends: BTreeSet::new(), open: Vec::new(), came: 0, splits: Vec::new(), changes: Changes::default(), removed: BTreeSet::new(), lists: BTreeMap::new(), known: BTreeMap::new(), near: BTreeSet::new(), signs: BTreeMap::new(), at: Vec::new(),
    };
    reader.whole()?;
    // The words of the boxes stand before those of the notes.
    let (boxes, notes): (Vec<Paragraph>, Vec<Paragraph>) = core::mem::take(&mut reader.notes).into_iter().partition(|p| crate::boxes::of(p).is_some());
    reader.document.paragraphs.extend(boxes);
    reader.document.paragraphs.extend(notes);
    if reader.document.paragraphs.is_empty() { reader.document.paragraphs.push(Paragraph::default()); }
    for (nth, shown) in shown.iter().enumerate().filter(|(_, shown)| **shown != Shown::Same) { reader.end(nth, if *shown == Shown::Own { all.ends[nth].clone() } else { all.ends[nth].start..all.ends[nth].start })?; }
    let Reader { mut document, odd, .. } = reader;
    let mut beside = core::mem::take(&mut document.source.beside);
    if others > 0 { beside.push(("heads and feet of other kinds of pages".into(), others)); }
    if document.things.contains(&Thing::Count(Count::Page)) { let otherwise = ends::numbered(&content[all.main.clone()], named); if otherwise > 0 { beside.push(("other numbers of pages, or other digits for them".into(), otherwise)); } }
    let kept = document.things.iter().filter(|thing| matches!(thing, Thing::Kept(kept) if kept.what != CHANGE && kept.file.contains("<text:change"))).count();
    if kept > 0 { beside.push(("changes in contents, pictures and other things that are kept as they are".into(), kept)); }
    if odd > 0 { beside.push(("paragraphs with looks that are not shown".into(), odd)); }
    (document.source.format, document.source.beside, document.source.text) = (Format::Odt, beside, content);
    document.source.dressed = true;
    Ok(document)
}

fn text(mut bytes: Vec<u8>) -> Done<String> {
    if bytes.starts_with(b"\xEF\xBB\xBF") { bytes.drain(..3); }
    String::from_utf8(bytes).map_err(|_| "the file is in another encoding than UTF-8")
}

/// What the parts of the package are, by their names.
fn kinds(manifest: &str) -> BTreeMap<String, String> {
    let (mut all, mut xml) = (BTreeMap::new(), Xml::new(manifest.as_bytes()));
    while let Some(event) = xml.next() { if let Event::Start(tag) = event { if local(tag.name) == b"file-entry" { all.insert(String::from(owned(&tag, "full-path").trim_end_matches('/')), owned(&tag, "media-type")); } } }
    all
}

/// How words look where the reader is: `names` are the styles around them.
#[derive(Clone, Default)]
struct Pen { says: Says, names: String, link: Id }

/// Where words were taken out of a paragraph with ends of others: the paragraph they begin in, those between, and the one they
/// end in. None: something else than a paragraph stands there.
struct Split { at: usize, first: Option<Paragraph>, between: Vec<Paragraph>, last: Option<Paragraph> }

struct Reader<'a> {
    /// The papers of the kinds of pages that parts of the text begin with, if there are several.
    papers: BTreeMap<String, Paper>,
    xml: Xml<'a>,
    text: &'a str,
    styles: &'a Styles,
    has: Has<'a>,
    /// The series of captions whose numbers are counted.
    series: &'a Series,
    /// What the references of the file are, if not all that can be some.
    refers: Option<&'a Known>,
    document: Document,
    /// The containers around, the paragraphs of the notes met, and the words of the paragraph that is being read.
    within: Vec<Frame>,
    notes: Vec<Paragraph>,
    rich: Rich,
    /// A space here is one with the one before it.
    gap: bool,
    /// Styles by their names, and what they make of a paragraph.
    met: BTreeMap<String, Id>,
    dresses: BTreeMap<String, Dress>,
    /// The numbers of cells' looks.
    walls: crate::walls::Known,
    kinds: BTreeMap<String, String>,
    /// The last number of the lists with a style, by its name and the level, and of the lists with a name of their own.
    numbered: BTreeMap<(String, usize), u32>,
    /// The deepest level among those; the lists around that are only there for the level, by what they say.
    deepest: usize,
    bare: Vec<String>,
    /// How many bytes the lists within may still say of them.
    spare: usize,
    /// What was taken out is being read; a list that something was taken out of.
    away: bool,
    torn: bool,
    /// The quote the paragraph before stood in; whether it was a program's text that may go on, and the one before a block so.
    quote: Option<Id>,
    code: bool,
    coded: bool,
    /// A note or a box is being read: neither has one of those in it; whether it is a box.
    note: bool,
    boxed: bool,
    fragile: Vec<String>,
    /// Paragraphs with something of their own that has no place here.
    odd: usize,
    /// What was done, and which of it ends somewhere; what goes on here, and what that makes of words; where words of several
    /// paragraphs were taken out of the one that is being read, and the lists of such.
    regions: BTreeMap<String, Region>,
    ends: BTreeSet<&'a str>,
    open: Vec<String>,
    came: Id,
    splits: Vec<Split>,
    changes: Changes,
    removed: BTreeSet<Id>,
    /// The names of lists there, with the number each is said to begin with, and which list each is, with its first number; the lists around what is being put back.
    lists: BTreeMap<String, Option<u32>>,
    known: BTreeMap<String, (Id, Option<u32>)>,
    near: BTreeSet<Id>,
    /// The styles of all lists, if something was taken out.
    signs: BTreeMap<Id, String>,
    /// The items with numbers around what is being read: the level of each, its number, and how that is written.
    at: Vec<(usize, Id, u32, Form)>,
}

fn number<T: core::str::FromStr>(tag: &Tag, name: &str) -> Option<T> { said(tag, name)?.trim().parse().ok() }

impl<'a> Reader<'a> {
    // --- The document ---

    fn whole(&mut self) -> Done {
        loop {
            match self.xml.next() { Some(Event::Start(tag)) if tag.name.starts_with(b"office:") && local(tag.name) == b"text" => { if tag.empty { return Err("this is no .odt file"); } break; } Some(_) => {} None => return Err("this is no .odt file") }
        }
        self.story(b"text")?;
        if self.xml.damaged > 0 { return Err(DAMAGED); }
        Ok(())
    }

    // A head or a foot of pages, which is a text of its own after all else.
    fn end(&mut self, nth: usize, range: core::ops::Range<usize>) -> Done {
        let end = crate::ends::ENDS[nth];
        self.xml = Xml::within(self.text.as_bytes(), range.start, range.end);
        self.within = alloc::vec![Frame::End(end)];
        (self.quote, self.code, self.coded, self.torn, self.gap) = (None, false, false, false, true);
        (self.regions, self.ends, self.lists, self.known, self.numbered) = (BTreeMap::new(), BTreeSet::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        (self.open, self.came, self.splits, self.bare, self.near) = (Vec::new(), 0, Vec::new(), Vec::new(), BTreeSet::new());
        let first = self.document.paragraphs.len();
        self.story(b"")?;
        if self.xml.damaged > 0 { return Err(DAMAGED); }
        // One with nothing in it has a paragraph here.
        if self.document.paragraphs.len() == first { self.document.paragraphs.push(Paragraph { within: self.within.clone(), ..Paragraph::default() }); self.block(first, range.start..if self.document.source.ahead.last().is_some_and(|ahead| ahead.start >= range.start) { range.start } else { range.end }); }
        Ok(())
    }

    // The blocks of a text up to the end of an element, or of all that is read.
    fn story(&mut self, name: &[u8]) -> Done {
        let (start, begins, blocks) = (self.xml.at(), self.document.paragraphs.len(), self.document.source.blocks.len());
        let mut sections = 0;
        // Marks of changes before a block are its own.
        let mut begun: Option<(usize, usize)> = None;
        loop {
            let Some(event) = self.xml.next() else {
                if !name.is_empty() || sections > 0 { return Err(DAMAGED); }
                self.last(begun, self.xml.at(), blocks);
                break;
            };
            let (first, from) = begun.unwrap_or((self.document.paragraphs.len(), self.xml.start));
            match event {
                Event::Start(tag) => match local(tag.name) {
                    b"soft-page-break" => { self.skip(tag)?; continue; }
                    b"forms" | b"tracked-changes" | b"variable-decls" | b"sequence-decls" | b"user-field-decls" | b"dde-connection-decls" | b"calculation-settings" | b"content-validations" | b"label-ranges" | b"named-expressions" | b"database-ranges" | b"alphabetical-index-auto-mark-file" => {
                        let changes = local(tag.name) == b"tracked-changes";
                        // They are recorded unless the file says that they are not.
                        if changes && name == b"text" { let on = owned(&tag, "track-changes") != "false"; (self.document.recording, self.document.source.recording) = (on, on); }
                        let range = self.skip(tag)?;
                        if changes {
                            self.regions = regions(self.text, range.clone());
                            let text = parts(self.text);
                            let text = text.ends.into_iter().rev().find(|end| !end.is_empty() && end.start <= start).unwrap_or(text.main);
                            self.ends = named(&self.text[text], "<text:change-end").collect();
                            let (mut xml, mut begun) = (Xml::within(self.text.as_bytes(), range.start, range.end), None);
                            while let Some(event) = xml.next() { if let Event::Start(tag) = event { 
                                match local(tag.name) {
                                    b"list" => {
                                        let id = owned(&tag, "id");
                                        if !id.is_empty() { self.lists.insert(id.clone(), None); }
                                        begun = [id, owned(&tag, "continue-list")].into_iter().find(|name| self.lists.contains_key(name));
                                    }
                                    b"list-item" => if let (Some(id), Some(start)) = (begun.take(), number(&tag, "start-value")) { self.lists.insert(id, Some(start)); },
                                    _ => {}
                                }
                            } }
                            let looks = self.regions.values().filter(|region| region.looks).count();
                            if looks > 0 { self.document.source.beside.push(("changes of how words and paragraphs look, made by hands that are told".into(), looks)); }
                        }
                        self.document.source.ahead.push(range);
                        continue;
                    }
                    b"change" | b"change-start" | b"change-end" if self.marked(&tag) => { self.mark(tag, false, 0)?; begun = Some((first, from)); continue; }
                    b"section" if !tag.empty => { sections += 1; self.alone("section", owned(&tag, "name"), self.xml.start..self.xml.at()); }
                    _ => self.element(tag, 0)?,
                },
                Event::End(name) if local(name) == b"section" && sections > 0 => { sections -= 1; self.alone("end of the section", String::new(), self.xml.start..self.xml.at()); }
                Event::End(end) if !name.is_empty() && local(end) == name && sections == 0 => { self.last(begun, self.xml.start, blocks); break; }
                Event::End(_) => return Err(DAMAGED),
                _ => continue,
            }
            self.block(first, from..self.xml.at());
            begun = None;
        }
        // Lists that have paragraphs from beside the text are as loose as those in it say.
        if self.regions.values().any(|region| region.met) {
            for note in [false, true] {
                self.note = note;
                let from = if note { 0 } else { begins };
                let mut all = self.to().split_off(from);
                for depth in 0..all.iter().map(|p| p.within.len()).max().unwrap_or(0) { rooms(&self.document, &mut all, depth, |p| self.apart(p)); ticked(&mut all, depth); }
                self.to().append(&mut all);
            }
            self.note = false;
        }
        Ok(())
    }
    // What was `begun` after the last block, before the end of the text, which had so many `blocks` before it.
    fn last(&mut self, begun: Option<(usize, usize)>, end: usize, blocks: usize) {
        let Some((first, from)) = begun else { return };
        if self.document.paragraphs.len() > first || self.document.source.blocks.len() == blocks { self.block(first, from..end); } else if let Some(last) = self.document.source.blocks.last_mut() { (last.bytes.end, last.whole.end, last.along) = (end, end, false); }
    }

    // The paragraphs from `first` on were read of one block; those of its notes come after them.
    fn block(&mut self, first: usize, bytes: core::ops::Range<usize>) {
        let blocks = &mut self.document.source.blocks;
        // A line more of a program's text.
        if self.document.paragraphs.len() == first && core::mem::take(&mut self.coded) { if let Some(last) = blocks.last_mut() { last.bytes.end = bytes.end; last.whole.end = bytes.end; } } else {
            self.coded = false;
            let block = blocks.len();
            let from = self.notes.iter().rposition(|p| p.origin.is_some()).map_or(0, |last| last + 1);
            // The words of the boxes come before those of the notes.
            self.notes[from..].sort_by_key(|p| crate::boxes::of(p).is_none());
            let mine = self.document.paragraphs[first..].iter_mut().chain(&mut self.notes[from..]);
            let mut count = 0;
            for (nth, paragraph) in mine.enumerate() { paragraph.origin = Some(Origin::of(block, nth)); count = nth + 1; }
            if let (Some(before), Some(here)) = (first.checked_sub(1).map(|at| &self.document.paragraphs[at]), self.document.paragraphs.get(first)) {
                let depth = usize::from(crate::ends::of(here).is_some());
                if let (Some(a @ Frame::Item(_)), Some(b), Some(origin)) = (here.within.get(depth), before.within.get(depth), before.origin.filter(|_| crate::ends::of(here) == crate::ends::of(before))) { blocks[origin.block()].joined = a.akin(b); }
            }
            blocks.push(Block { whole: bytes.clone(), bytes, paragraphs: count, bullet: 0, along: false, joined: false });
        }
        if let Some(last) = self.document.source.blocks.last_mut() { last.along = !self.open.is_empty(); }
        let block = self.document.source.blocks.len() - 1;
        self.document.source.fragile.extend(self.fragile.drain(..).map(|what| (block, what)));
    }

    // Past the element that begins with a tag, to its end; the bytes it takes.
    fn skip(&mut self, tag: Tag<'a>) -> Done<core::ops::Range<usize>> {
        let from = self.xml.start;
        if tag.empty { return Ok(from..self.xml.at()); }
        let mut open = alloc::vec![tag.name];
        while let Some(&last) = open.last() {
            match self.xml.next().ok_or(DAMAGED)? { Event::Start(tag) => if !tag.empty { open.push(tag.name); }, Event::End(name) => if name == last { open.pop(); } else { return Err(DAMAGED); }, _ => {} }
        }
        Ok(from..self.xml.at())
    }

    fn style(&mut self, name: &str) -> Id {
        if name.is_empty() { return 0; }
        if let Some(&id) = self.met.get(name) { return id; }
        let id = self.document.thing(Thing::Style(name.into()));
        self.met.insert(name.into(), id);
        id
    }
    fn dress(&mut self, name: &str) -> Dress {
        if let Some(dress) = self.dresses.get(name) { return *dress; }
        let dress = self.styles.dress(name);
        self.dresses.insert(name.into(), dress);
        dress
    }
    fn fragile(&mut self, what: &str) { self.fragile.push(what.into()); }

    fn add(&mut self, paragraph: Paragraph) { (self.quote, self.code) = (None, false); self.to().push(paragraph); }
    // Where paragraphs go: a note's stand at the end of the document.
    fn to(&mut self) -> &mut Vec<Paragraph> { if self.note { &mut self.notes } else { &mut self.document.paragraphs } }

    // Something that stands between paragraphs, kept as it is.
    fn alone(&mut self, what: &str, words: String, bytes: core::ops::Range<usize>) {
        let id = self.document.thing(Thing::Kept(Kept { what: what.into(), words, file: self.text[bytes].into(), stands: Stands::Block, drawn: None }));
        let mut rich = Rich::default();
        rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..Look::default() });
        let within = self.within.clone();
        self.add(Paragraph { kind: Kind::Kept, rich, within, ..Paragraph::default() });
    }

    // --- Blocks ---

    /// What stands in an element until its end.
    fn content(&mut self, name: &'a [u8], deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        loop {
            match self.xml.next().ok_or(DAMAGED)? { Event::Start(tag) => self.element(tag, deep + 1)?, Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) }, _ => {} }
        }
    }

    fn element(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        match local(tag.name) {
            b"p" | b"h" => return self.paragraph(tag, deep),
            b"list" => { (self.quote, self.code) = (None, false); return self.list(tag, "", 0, deep, false); }
            b"table" => { (self.quote, self.code) = (None, false); return self.table(tag, deep); }
            b"soft-page-break" => return self.skip(tag).map(drop),
            b"change" | b"change-start" | b"change-end" if self.marked(&tag) => return self.mark(tag, false, deep),
            b"section" if !tag.empty => {
                self.alone("section", owned(&tag, "name"), self.xml.start..self.xml.at());
                self.content(tag.name, deep)?;
                self.alone("end of the section", String::new(), self.xml.start..self.xml.at());
                return Ok(());
            }
            _ => {}
        }
        let what = match local(tag.name) {
            b"table-of-content" => "contents",
            b"illustration-index" | b"table-index" | b"object-index" | b"user-index" | b"alphabetical-index" => "index",
            b"bibliography" => "bibliography",
            b"change" | b"change-start" | b"change-end" => "change",
            other => shape(other).unwrap_or("something else"),
        };
        let bytes = self.skip(tag)?;
        if what == "contents" && self.contents(bytes.clone(), deep)? { return Ok(()); }
        self.passed(bytes.clone());
        let words = short(&self.text[bytes.clone()]);
        self.alone(what, words, bytes);
        Ok(())
    }

    // A list of contents is a paragraph with its title, which has what the file has of all of it; false: none is known there.
    fn contents(&mut self, bytes: core::ops::Range<usize>, deep: usize) -> Done<bool> {
        let raw = &self.text[bytes.clone()];
        let marks = raw.starts_with("<text:table-of-content") && self.text.contains("<text:toc-mark");
        let Some(list) = contents::known(raw, marks).filter(|_| self.within.is_empty() && !self.away && !self.note) else { return Ok(false) };
        let name = contents::style(list.title().unwrap_or(list.first()));
        let dress = self.dress(&name);
        // Something of several paragraphs may have been taken out of it; what was taken out of its notes is no matter.
        let several = |title: &str| title.split("</text:note>").filter_map(|part| part.split("<text:note ").next()).flat_map(|own| named(own, "<text:change ")).any(|id| self.regions.get(id).is_some_and(|region| children(&self.text[region.bytes.clone()]).len() > 1));
        if list.title().is_some_and(|title| dress.kind == Kind::Code || dress.quote || several(title)) { return Ok(false); }
        (self.quote, self.code) = (None, false);
        let kind = Kind::Contents(list.levels);
        match list.title() {
            Some(title) => {
                let from = title.as_ptr() as usize - self.text.as_ptr() as usize;
                let after = core::mem::replace(&mut self.xml, Xml::within(self.text.as_bytes(), from, from + title.len()));
                let Some(Event::Start(tag)) = self.xml.next() else { return Err(DAMAGED) };
                self.paragraph(tag, deep)?;
                if core::mem::replace(&mut self.xml, after).damaged > 0 { return Err(DAMAGED); }
            }
            None => { let page = self.opens(Family::Paragraph, &name, dress.page); self.add(Paragraph { page, ..Paragraph::default() }) }
        }
        let face = self.document.thing(Thing::Style(if list.title().is_some() { name } else { String::new() }));
        self.document.originals.insert(face, raw.into());
        if let Some(last) = self.document.paragraphs.last_mut() { (last.kind, last.face) = (kind, face); }
        Ok(true)
    }

    // What page begins with something of a style: with a kind of pages that is on another paper that one comes.
    fn opens(&self, family: Family, name: &str, page: bool) -> Opens {
        if self.papers.is_empty() { return page.into(); }
        self.styles.master(family, name).and_then(|kind| self.papers.get(kind)).map_or(page.into(), |paper| (*paper).into())
    }
    fn paragraph(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        let name = owned(&tag, "style-name");
        let mut dress = self.dress(&name);
        let page = self.opens(Family::Paragraph, &name, dress.page);
        if local(tag.name) == b"h" {
            let level = number(&tag, "outline-level").unwrap_or(1u8).max(1);
            (dress.kind, dress.quote) = (Kind::Heading(level.min(6)), false);
            if level > 6 { self.fragile("levels of headings after the sixth"); }
        }
        let mut face = self.style(&name);
        if local(tag.name) == b"h" {
            let more: String = NUMBERS.iter().filter_map(|name| said(&tag, name).filter(|value| value.bytes().all(|b| b.is_ascii_alphanumeric())).map(|value| format!(" text:{name}=\"{value}\""))).collect();
            if !more.is_empty() { face = self.document.thing(Thing::Style(name.clone() + &more)); }
        } else if matches!(dress.kind, Kind::Heading(_)) && self.styles.counts(&name) == Counts::Headings {
            // It is one here, and has no number there.
            face = self.document.thing(Thing::Style(format!("{name} text:{}=\"true\"", NUMBERS[0])));
        }
        self.odd += usize::from(self.styles.more(Family::Paragraph, &name));
        // A note in it has words of its own.
        let (rich, splits, gap) = (core::mem::take(&mut self.rich), core::mem::take(&mut self.splits), core::mem::replace(&mut self.gap, true));
        let (quote, code) = (self.quote, self.code);
        if !tag.empty { self.words(tag.name, &Pen { says: dress.says, ..Pen::default() }, deep + 1)?; }
        let mut words = core::mem::replace(&mut self.rich, rich);
        let splits = core::mem::replace(&mut self.splits, splits);
        self.gap = gap;
        let align = if matches!(dress.kind, Kind::Code | Kind::Rule) { Align::Own } else { dress.align };
        let within = self.within.clone();
        if dress.kind == Kind::Rule && !words.text.is_empty() { dress.kind = Kind::Body; }
        if dress.kind == Kind::Code {
            if words.runs.iter().any(|run| run.look.object != 0 || run.look.link != 0 || !run.look.plain()) { self.fragile("looks and objects in a program's text"); }
            if self.came != 0 || words.runs.iter().any(|run| run.look.change != 0) { self.fragile("changes in a program's text, which is shown as if they were accepted"); }
            let left: String = words.spans().filter(|(_, look)| !self.document.gone(look.change)).map(|(range, _)| &words.text[range]).collect();
            let line: String = left.chars().filter(|c| *c != OBJECT).map(|c| if c == HARD { '\n' } else { c }).collect();
            let more = code && !page.on();
            let to = self.to();
            match to.last_mut().filter(|last| more && last.within == within) {
                Some(last) => { last.rich.text.push('\n'); last.rich.text.push_str(&line); let len = last.rich.text.len() as u32; last.rich.runs = alloc::vec![Run { len, look: Look::default() }]; self.coded = true; }
                None => to.push(Paragraph { kind: Kind::Code, rich: Rich::plain(&line), within, page, face, ..Paragraph::default() }),
            }
            (self.quote, self.code) = (None, !dress.ends);
            return Ok(());
        }
        let mut within = within;
        self.code = false;
        self.quote = None;
        if dress.quote && dress.kind == Kind::Body {
            let id = quote.unwrap_or_else(|| self.document.number());
            within.push(Frame::Quote(id));
            self.quote = Some(id);
        }
        // Words in a heading of a table's column say so.
        if words.text.is_empty() { words.runs.clear(); }
        let end = if dress.kind == Kind::Rule { 0 } else { self.came };
        let whole = Paragraph { kind: dress.kind, rich: words, within, align, page, face, end, ..Paragraph::default() };
        if splits.is_empty() { self.to().push(whole); } else { self.parted(whole, splits); }
        Ok(())
    }

    // --- What was done to the text ---

    // Whether a mark is one of words that were put in or taken out here.
    fn marked(&self, tag: &Tag) -> bool {
        let Some(region) = self.regions.get(&owned(tag, "change-id")) else { return false };
        if local(tag.name) == b"change" { region.gone.is_some() && !region.met } else { region.came.is_some() && region.gone.is_none() }
    }
    // `words`: it stands among words, and not between paragraphs.
    fn mark(&mut self, tag: Tag<'a>, words: bool, deep: usize) -> Done {
        let (name, id) = (local(tag.name), owned(&tag, "change-id"));
        self.skip(tag)?;
        match name {
            b"change" => {
                let (all, id) = self.taken(id, deep)?;
                if words { self.put_in(all); } else { for mut p in all { if p.end == 0 { p.end = id; } self.to().push(p); } }
                return Ok(());
            }
            // What has no end would go on to the end of the text.
            b"change-start" => if self.ends.contains(id.as_str()) && !self.open.contains(&id) { self.open.push(id); },
            _ => self.open.retain(|open| *open != id),
        }
        self.goes();
        Ok(())
    }
    fn goes(&mut self) {
        let came = self.open.last().and_then(|id| self.regions.get(id)).and_then(|region| region.came.clone());
        self.came = self.changes.id(&mut self.document, Change { came, gone: None });
    }
    // Something was kept whole: marks in it are of what is around too.
    fn passed(&mut self, bytes: core::ops::Range<usize>) {
        if self.regions.is_empty() || !self.text[bytes.clone()].contains("<text:change-") { return; }
        let mut xml = Xml::within(self.text.as_bytes(), bytes.start, bytes.end);
        let known = |reader: &Self, id: &str| reader.regions.get(id).is_some_and(|region| region.came.is_some());
        while let Some(event) = xml.next() {
            let Event::Start(tag) = event else { continue };
            let id = owned(&tag, "change-id");
            match local(tag.name) { b"change-start" if known(self, &id) && self.ends.contains(id.as_str()) => self.open.push(id), b"change-end" => self.open.retain(|open| *open != id), _ => {} }
        }
        self.goes();
    }

    // What was taken out here, and what was done to it.
    fn taken(&mut self, id: String, deep: usize) -> Done<(Vec<Paragraph>, Id)> {
        if deep > DEEP { return Err("the file is nested too deep"); }
        let Some(region) = self.regions.get_mut(&id) else { return Ok((Vec::new(), 0)) };
        region.met = true;
        let (bytes, gone) = (region.bytes.clone(), region.gone.clone());
        let came = region.came.clone().or_else(|| self.document.change(self.came).and_then(|change| change.came.clone()));
        let cage = self.cage();
        let within = self.within[..cage].to_vec();
        let around = (core::mem::replace(&mut self.xml, Xml::within(self.text.as_bytes(), bytes.start, bytes.end)), core::mem::replace(&mut self.within, within), core::mem::take(&mut self.rich), core::mem::take(&mut self.splits));
        let state = (self.quote.take(), self.code, self.coded, self.gap, core::mem::take(&mut self.came), core::mem::take(&mut self.open), core::mem::take(&mut self.numbered));
        self.code = false;
        let before = core::mem::take(self.to());
        // The paragraph before: also one of those that were put back in the paragraph that is being read.
        let put = around.3.last().and_then(|split| split.last.as_ref().or(split.between.last()).or(split.first.as_ref()));
        let near = before.last().into_iter().chain(put).flat_map(|p| &p.within).chain(&around.1).filter_map(|frame| if let Frame::Item(item) = frame { Some(item.list) } else { None }).collect();
        let near = core::mem::replace(&mut self.near, near);
        let (bare, away) = (core::mem::take(&mut self.bare), core::mem::replace(&mut self.away, true));
        while let Some(event) = self.xml.next() { match event { Event::Start(tag) => self.element(tag, deep + 1)?, Event::End(_) => return Err(DAMAGED), _ => {} } }
        if self.xml.damaged > 0 { return Err(DAMAGED); }
        let mut all = core::mem::replace(self.to(), before);
        (self.xml, self.within, self.rich, self.splits) = around;
        (self.quote, self.code, self.coded, self.gap, self.came, self.open, self.numbered) = state;
        (self.bare, self.away) = (bare, away);
        let mut known: BTreeMap<Id, Id> = BTreeMap::new();
        let mut done = |reader: &mut Self, id: Id| -> Id {
            if let Some(&known) = known.get(&id) { return known; }
            let own = reader.document.change(id).cloned().unwrap_or_default();
            let new = reader.changes.id(&mut reader.document, Change { came: own.came.or_else(|| came.clone()), gone: own.gone.or_else(|| gone.clone()) });
            known.insert(id, new);
            new
        };
        let count = all.len();
        all.retain(|p| !solid(p));
        if all.len() < count { self.fragile("lines, contents and programs' texts that were taken out"); }
        let last = all.len().saturating_sub(1);
        for (nth, p) in all.iter_mut().enumerate() {
            for run in &mut p.rich.runs {
                if matches!(self.document.get(run.look.object), Some(Thing::Kept(kept)) if kept.what == COMMENT) { continue; }
                run.look.change = done(self, run.look.change);
            }
            if nth < last || caged(p) > cage { p.end = done(self, p.end); }
            for frame in &p.within[cage..] { if let Frame::Item(item) = frame { if !self.near.contains(&item.list) { self.removed.insert(item.list); } } }
        }
        self.near = near;
        let id = done(self, 0);
        Ok((all, id))
    }
    fn cage(&self) -> usize { self.within.iter().rposition(|frame| frame.cages()).map_or(0, |at| at + 1) }
    // It is put back among the words where it stood.
    fn put_in(&mut self, all: Vec<Paragraph>) {
        if all.is_empty() { return; }
        let cage = self.cage();
        let own = |p: &Paragraph| caged(p) == cage;
        let mut all: alloc::collections::VecDeque<Paragraph> = all.into();
        let first = if all.front().is_some_and(own) { all.pop_front() } else { None };
        let last = if all.back().is_some_and(own) { all.pop_back() } else { None };
        let rich = last.as_ref().map(|last| last.rich.clone());
        if let Some(first) = &first { self.rich.append(&first.rich); }
        if first.is_none() || last.is_some() || !all.is_empty() { self.splits.push(Split { at: self.rich.text.len(), first, between: all.into(), last }); }
        if let Some(rich) = rich { self.rich.append(&rich); }
    }

    // The paragraphs that are one in the file, since ends of some were taken out.
    fn parted(&mut self, mut whole: Paragraph, mut splits: Vec<Split>) {
        // The box of an item is not of the words it stands before.
        let goes = self.to().last().is_some_and(|before| shared(&before.within, &whole.within) == whole.within.len());
        if let (Kind::Body, false, Some(Frame::Item(item))) = (whole.kind, goes, whole.within.last_mut()) {
            let sign = BOXES.iter().position(|sign| whole.rich.text.starts_with(sign)).filter(|&sign| splits[0].at >= BOXES[sign].len() && whole.rich.spans().next().is_some_and(|(range, look)| range.end >= BOXES[sign].len() && look.link == 0 && !self.document.gone(look.change)));
            if let Some(sign) = sign {
                item.ticked = Some(sign > 0);
                whole.rich = whole.rich.part(BOXES[sign].len()..whole.rich.text.len());
                for split in &mut splits { split.at -= BOXES[sign].len(); }
            }
        }
        let count = splits.len();
        let parts: Vec<Rich> = (0..=count).map(|nth| whole.rich.part(if nth == 0 { 0 } else { splits[nth - 1].at }..splits.get(nth).map_or(whole.rich.text.len(), |split| split.at))).collect();
        let own = parts.iter().position(|part| part.runs.iter().any(|run| !unseen(&self.document, run.look) && !self.document.gone(run.look.change))).unwrap_or(count);
        // Containers there are those of the paragraph around them.
        let mut names: BTreeMap<Id, Frame> = BTreeMap::new();
        let met = |names: &mut BTreeMap<Id, Frame>, of: Option<&Paragraph>, to: &[Frame]| {
            for (a, b) in of.into_iter().flat_map(|of| of.within.iter().zip(to)) {
                match (a, b) {
                    (Frame::Item(a), Frame::Item(b)) if a.from.is_some() == b.from.is_some() => { names.entry(a.list).or_insert(Frame::Item(*b)); names.entry(a.item).or_insert(Frame::Item(*b)); }
                    (Frame::Quote(a), Frame::Quote(_)) => { names.entry(*a).or_insert(*b); }
                    _ => {}
                }
            }
        };
        let turned = |names: &BTreeMap<Id, Frame>, within: &[Frame]| -> Vec<Frame> {
            within.iter().map(|frame| match frame {
                Frame::Item(item) => {
                    let mut new = *item;
                    if let Some(Frame::Item(other)) = names.get(&item.list) { (new.list, new.from, new.loose, new.signs) = (other.list, other.from, other.loose, other.signs); }
                    if let Some(Frame::Item(other)) = names.get(&item.item) { new.item = other.item; }
                    Frame::Item(new)
                }
                Frame::Quote(id) => names.get(id).copied().unwrap_or(*frame),
                _ => *frame,
            }).collect()
        };
        let said = |splits: &[Split], nth: usize| -> [Option<Paragraph>; 2] { [nth.checked_sub(1).and_then(|before| splits[before].last.clone()), splits.get(nth).and_then(|split| split.first.clone())] };
        for of in said(&splits, own) { met(&mut names, of.as_ref(), &whole.within); }
        for nth in own + 1..count { let [last, first] = said(&splits, nth); if let Some(last) = last { let to = turned(&names, &last.within); met(&mut names, first.as_ref(), &to); } }
        for nth in (1..own).rev() { let [last, first] = said(&splits, nth); if let Some(first) = first { let to = turned(&names, &first.within); met(&mut names, last.as_ref(), &to); } }
        let mut out: Vec<Paragraph> = Vec::new();
        for (nth, rich) in parts.into_iter().enumerate() {
            let [last, first] = said(&splits, nth);
            let end = if nth == count { whole.end } else { first.as_ref().map_or(0, |first| first.end) };
            let here = if nth == own { Some(Paragraph { rich: Rich::default(), ..whole.clone() }) } else { last.or(first) };
            // Nothing stands between what is no paragraph and the end of this one.
            if here.is_some() || !rich.runs.is_empty() {
                let mut here = here.unwrap_or_else(|| Paragraph { page: Opens::default(), ..whole.clone() });
                (here.rich, here.end) = (rich, end);
                if here.rich.text.is_empty() { here.rich.runs.clear(); }
                out.push(here);
            }
            if nth < count { out.append(&mut splits[nth].between); }
        }
        for p in &mut out { p.within = turned(&names, &p.within); }
        // A list or a quote before goes on in the first of them.
        if let Some(before) = self.to().last().map(|p| p.within.clone()) {
            let first = out[0].within.clone();
            let mut names = BTreeMap::new();
            for (depth, (a, b)) in first.iter().zip(&before).enumerate() {
                if a.joins(b) { continue; }
                match (a, b) {
                    (Frame::Item(a), Frame::Item(b)) if a.list != b.list && a.from == b.from && self.removed.contains(&a.list) && self.alike(a.list, b.list) => { names.insert(a.list, Frame::Item(*b)); }
                    (Frame::Quote(a), Frame::Quote(_)) if depth + 1 == first.len() => { names.insert(*a, *b); }
                    _ => {}
                }
                break;
            }
            if !names.is_empty() { for p in &mut out { p.within = turned(&names, &p.within); } }
        }
        self.interrupted(&mut out);
        self.quote = match out.last().and_then(|p| p.within.last()) { Some(Frame::Quote(id)) => Some(*id), _ => None };
        self.to().append(&mut out);
    }
    // What goes on after something else that was put among it is another list, item or quote from there on; the numbers go on.
    fn interrupted(&mut self, out: &mut [Paragraph]) {
        let mut last: Vec<Frame> = self.document_last().map_or(Vec::new(), |p| p.within.clone());
        let mut seen: BTreeSet<Id> = last.iter().flat_map(|frame| match frame { Frame::Item(item) => [item.list, item.item], Frame::Quote(id) => [*id, *id], _ => [0, 0] }).collect();
        let mut names: BTreeMap<Id, Id> = BTreeMap::new();
        let mut froms: BTreeMap<Id, Option<u32>> = BTreeMap::new();
        // The containers that are open now come after them.
        for nth in 0..=out.len() {
            let mut within = out.get(nth).map_or_else(|| self.within.clone(), |p| p.within.clone());
            let mut joins = true;
            for depth in 0..within.len() {
                let named = |id: Id| names.get(&id).copied().unwrap_or(id);
                match &mut within[depth] {
                    Frame::Item(item) => {
                        (item.list, item.item) = (named(item.list), named(item.item));
                        if let Some(from) = froms.get(&item.list) { item.from = *from; }
                        let before = match last.get(depth) { Some(Frame::Item(before)) if joins && before.list == item.list => Some(before.item), _ => None };
                        if before == Some(item.item) { continue; }
                        joins = false;
                        if seen.contains(&item.item) { let new = self.document.number(); names.insert(item.item, new); item.item = new; }
                        if before.is_none() && seen.contains(&item.list) {
                            let (new, old) = (self.document.number(), item.list);
                            let of = |p: &Paragraph| match p.within.get(depth) { Some(Frame::Item(other)) if other.list == old => Some(other.item), _ => None };
                            let there = if self.note { &self.notes } else { &self.document.paragraphs };
                            let mut items: Vec<Id> = there.iter().rev().take_while(|p| of(p).is_some()).chain(&out[..nth]).filter_map(of).collect();
                            items.dedup();
                            item.from = item.from.map(|from| from.saturating_add(items.len() as u32));
                            if let Some(raw) = self.document.containers.get(&old).cloned() { self.document.containers.insert(new, raw); }
                            if let Some(sign) = self.signs.get(&old).cloned() { self.signs.insert(new, sign); }
                            froms.insert(new, item.from);
                            names.insert(old, new);
                            item.list = new;
                        }
                        seen.extend([item.list, item.item]);
                    }
                    Frame::Quote(id) => {
                        *id = named(*id);
                        if joins && matches!(last.get(depth), Some(Frame::Quote(before)) if before == id) { continue; }
                        joins = false;
                        if seen.contains(id) { let new = self.document.number(); names.insert(*id, new); *id = new; }
                        seen.insert(*id);
                    }
                    other => joins &= last.get(depth).is_some_and(|before| before.joins(other)),
                }
            }
            last.clone_from(&within);
            match out.get_mut(nth) { Some(p) => p.within = within, None => self.within = within }
        }
    }
    // Whether two lists have the same style.
    fn alike(&self, a: Id, b: Id) -> bool { self.signs.get(&a).is_some_and(|sign| self.signs.get(&b) == Some(sign)) }
    fn document_last(&self) -> Option<&Paragraph> { if self.note { &self.notes } else { &self.document.paragraphs }.last() }
    fn to_last(&self, depth: usize) -> Option<&Frame> { (if self.note { &self.notes } else { &self.document.paragraphs }).last().and_then(|p| p.within.get(depth)) }

    // --- Lists ---

    // What a list of a style begins its items with at a level, where the next one is to stand.
    fn sign(&mut self, style: &str, level: usize, numbered: bool) -> Id {
        let Some(signs) = self.styles.signs.get(style) else { return 0 };
        let cell = self.within.iter().rposition(Frame::cages).map_or(0, |at| at + 1);
        let all: Vec<Id> = self.within[cell..].iter().filter_map(|frame| if let Frame::Item(item) = frame { Some(item.item) } else { None }).collect();
        let around = |level: usize| self.at.iter().rev().find(|one| one.0 == level).and_then(|(_, item, number, form)| Some((all.iter().position(|other| other == item)?, *number, *form)));
        let signs = ranks::begins(signs, level, numbered, &around);
        self.document.signed(signs, numbered, all.len())
    }
    // `along`: it goes on with the numbers of its level, as it is there for the level alone or stands in such a one.
    fn list(&mut self, tag: Tag<'a>, around: &str, level: usize, deep: usize, along: bool) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        if tag.empty { return Ok(()); }
        let own = owned(&tag, "style-name");
        let style = String::from(if own.is_empty() { around } else { &own });
        let of = |styles: &Styles, name: &str| styles.list(name).and_then(|levels| levels.get(level).or(levels.last())).copied();
        let signed = of(self.styles, &style);
        let mut list = self.document.number();
        // Those around it that have no items of their own stand before what it says itself.
        let around: String = core::mem::take(&mut self.bare).iter().map(|one| format!("{one}\0")).collect();
        self.spare = self.spare.saturating_sub(around.len());
        let raw = |own: &Attributes| format!("{around}{}", written(own).trim_start());
        self.document.containers.insert(list, raw(&attributes(&tag)));
        // One that goes on beside the text.
        let key = ["continue-list", "id"].iter().map(|name| owned(&tag, name)).find(|name| self.lists.contains_key(name));
        let goes = key.is_none() && (along || said(&tag, "continue-numbering") == Some("true") || said(&tag, "continue-list").is_some());
        if !goes { self.forget(&style, level); }
        let before = said(&tag, "continue-list").and_then(|name| self.numbered.get(&(format!("#{name}"), 0))).or(self.numbered.get(&(style.clone(), level))).copied();
        let mut next = signed.filter(|level| level.numbered).map(|level| if goes { before.map_or(level.start, |last| last.saturating_add(1)) } else { level.start });
        // What was taken out of its beginning says its number.
        if let Some(start) = key.as_ref().and_then(|key| self.lists[key]).filter(|_| next.is_some()) { next = Some(start); }
        let mut from = next;
        // Whether an item of its level has a number already, in it or in the one it goes on from; and its last one.
        let mut counted = goes && before.is_some();
        let mut item_before: Option<Item> = None;
        let mut last = None;
        let name = owned(&tag, "id");
        let mut first = self.to().len();
        let (depth, mut begun) = (self.within.len(), false);
        let before = self.to().last().and_then(|p| if let Some(Frame::Item(item)) = p.within.get(depth) { Some((item.list, item.from)) } else { None }).filter(|(before, _)| self.removed.contains(before) && self.within.iter().enumerate().all(|(at, frame)| self.to_last(at).is_some_and(|other| other.joins(frame))));
        let mut lists = alloc::vec![list];
        // The style its items have now.
        let mut now = style.clone();
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(item) if matches!(local(item.name), b"list-item" | b"list-header") => {
                    if local(item.name) == b"list-header" { self.fragile("paragraphs of a list without a sign"); }
                    // After words that were taken out it may be one of the items there, unless it says whether it goes on.
                    if !self.away && !self.torn && key.is_none() && (before.is_none() || said(&tag, "continue-numbering").is_some()) && !item.empty && self.document.containers.get(&list).map_or(0, String::len) < self.spare && self.holds_a_list() {
                        // An item for the level alone: what is in it is of the item before, or stands in none.
                        let own = item_before.filter(|own| self.to_last(depth).is_some_and(|last| last.joins(&Frame::Item(*own))));
                        if let Some(own) = own { self.within.push(Frame::Item(own)); self.at.extend(last); } else { self.bare = raw(&attributes(&tag)).split('\0').map(String::from).collect(); }
                        self.items(item.name, &style, level, deep + 1, Some(goes || counted))?;
                        self.bare.clear();
                        if own.is_some() { self.within.pop(); if last.is_some() { self.at.pop(); } }
                        // It takes the first number, if nothing has that yet.
                        if !core::mem::replace(&mut counted, true) { next = next.map(|next| next.saturating_add(1)); }
                        if item_before.is_none() { (from, first) = (next, self.to().len()); }
                        (self.quote, self.code) = (self.quoted(depth), false);
                        continue;
                    }
                    self.forget(&style, level);
                    counted = true;
                    // So do signs of its own.
                    let wanted = said(&item, "style-override").filter(|name| !name.is_empty()).map_or(style.clone(), String::from);
                    if wanted != now {
                        next = of(self.styles, &wanted).filter(|level| level.numbered).map(|level| level.start);
                        from = next;
                        if self.to().len() > first { list = self.document.number(); lists.push(list); }
                        let mut own = attributes(&tag);
                        put(&mut own, "text:style-name", &wanted);
                        self.document.containers.insert(list, raw(&own));
                        now = wanted;
                    }
                    // A number of its own begins another list.
                    if let Some(start) = number::<u32>(&item, "start-value").filter(|_| next.is_some()) {
                        if next != from { list = self.document.number(); lists.push(list); let said = self.document.containers[&lists[lists.len() - 2]].clone(); self.document.containers.insert(list, said); }
                        (next, from) = (Some(start), Some(start));
                    }
                    // It goes on from words that were taken out of the paragraph before.
                    let goes = if core::mem::replace(&mut begun, true) { None } else if let Some(key) = &key {
                        let known = self.known.get(key).copied().filter(|(known, _)| if self.to().is_empty() { self.near.contains(known) } else { self.to_last(depth).is_some_and(|last| matches!(last, Frame::Item(item) if item.list == *known)) || self.near.contains(known) });
                        if known.is_none() { self.known.insert(key.clone(), (list, from)); }
                        known
                    } else { before.filter(|(before, own)| *own == from && self.signs.get(before) == Some(&now)) };
                    if let Some((before, begins)) = goes {
                        (from, next) = (begins, begins);
                        self.removed.remove(&before);
                        if let Some(raw) = self.document.containers.remove(&list) { self.document.containers.insert(before, raw); }
                        list = before;
                        lists = alloc::vec![list];
                        first -= self.to().iter().rev().take_while(|p| matches!(p.within.get(depth), Some(Frame::Item(item)) if item.list == list)).count();
                    }
                    if !self.regions.is_empty() { self.signs.insert(list, now.clone()); }
                    let id = self.document.number();
                    let signs = self.sign(&now, level, next.is_some());
                    self.within.push(Frame::Item(Item { list, item: id, from, loose: false, ticked: None, signs }));
                    last = next.map(|number| (level, id, number, self.document.signs(signs).map_or(Form::Decimal, |signs| signs.form)));
                    self.at.extend(last);
                    let begins = self.to().len();
                    if !item.empty {
                        let torn = self.torn;
                        self.torn |= key.is_some();
                        self.items(item.name, &style, level, deep + 1, None)?;
                        self.torn = torn;
                    }
                    if last.is_some() { self.at.pop(); }
                    if self.to().len() == begins { let within = self.within.clone(); let end = self.came; self.add(Paragraph { within, end, ..Paragraph::default() }); }
                    // Something else that was taken out of it makes the rest another list.
                    if let Some(Frame::Item(item)) = self.within.pop() { if item.list != list { (list, from) = (item.list, item.from); lists.push(list); } item_before = Some(item); }
                    if let Some(next) = &mut next { *next = next.saturating_add(1); }
                }
                Event::Start(other) => { self.fragile("something else in a list"); self.skip(other)?; }
                Event::End(end) => if end == tag.name { break; } else { return Err(DAMAGED); },
                _ => {}
            }
            (self.quote, self.code) = (self.quoted(depth), false);
        }
        if let Some(next) = next {
            let last = next.saturating_sub(1);
            if !name.is_empty() { self.numbered.insert((format!("#{name}"), 0), last); }
            self.numbered.insert((style, level), last);
            self.deepest = self.deepest.max(level);
        }
        let depth = self.within.len();
        let mut read = core::mem::take(self.to());
        spaced(&mut read[first..], depth, |p| self.apart(p));
        boxed(&mut read[first..], depth);
        *self.to() = read;
        Ok(())
    }
    fn apart(&self, p: &Paragraph) -> bool { (p.face as usize).checked_sub(1).and_then(|at| self.document.things.get(at)).and_then(|thing| match thing { Thing::Style(name) => self.dresses.get(bare(name)), _ => None }).is_some_and(|dress| dress.apart) }
    // A quote that was taken out after a list may go on.
    fn quoted(&self, depth: usize) -> Option<Id> {
        self.document_last().filter(|p| p.within.len() == depth + 1 && !self.regions.is_empty()).and_then(|p| if let Frame::Quote(id) = p.within[depth] { Some(id) } else { None })
    }
    // The numbers of the levels below begin anew.
    fn forget(&mut self, style: &str, level: usize) {
        if self.deepest <= level { return; }
        let below: Vec<(String, usize)> = self.numbered.range((String::from(style), level + 1)..=(String::from(style), usize::MAX)).map(|(key, _)| key.clone()).collect();
        for key in below { self.numbered.remove(&key); }
    }
    // Whether the item that was begun has a list before anything else.
    fn holds_a_list(&self) -> bool {
        let mut xml = Xml::within(self.text.as_bytes(), self.xml.at(), self.text.len());
        while let Some(event) = xml.next() {
            match event {
                Event::Start(tag) if local(tag.name) == b"list" => return !tag.empty,
                Event::Start(tag) if tag.empty && local(tag.name) == b"soft-page-break" => {}
                Event::Text(text) if text.iter().all(u8::is_ascii_whitespace) => {}
                _ => return false,
            }
        }
        false
    }
    // `bare`: they are of an item for the level alone, whose first list goes on with its numbers or not.
    fn items(&mut self, name: &'a [u8], style: &str, level: usize, deep: usize, mut bare: Option<bool>) -> Done {
        let around = self.bare.clone();
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(tag) if local(tag.name) == b"list" => {
                    (self.quote, self.code) = (None, false);
                    if around.iter().map(|one| one.len() + 1).sum::<usize>() < self.spare { self.bare.clone_from(&around); } else { self.fragile("something else in a list"); }
                    let along = bare.as_mut().is_some_and(core::mem::take);
                    self.list(tag, style, level + 1, deep + 1, along)?;
                }
                Event::Start(tag) if local(tag.name) == b"number" => { self.skip(tag)?; }
                Event::Start(tag) => {
                    self.bare.clear();
                    if !around.is_empty() { self.fragile("something else in a list"); }
                    self.element(tag, deep + 1)?;
                }
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                _ => {}
            }
        }
    }

    // --- Tables ---

    fn table(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        let begins = self.xml.start;
        let id = self.document.number();
        let depth = self.within.len();
        let mut table = Rows { id, row: 0, taken: Vec::new(), cells: 0, ahead: String::new(), columns: 0 };
        let first = self.to().len();
        if !tag.empty { self.rows(tag.name, &mut table, false, deep + 1)?; }
        if self.to().len() == first { self.alone("table", String::new(), begins..self.xml.at()); return Ok(()); }
        let own = attributes(&tag);
        let page = value(&own, "table:style-name").map_or_else(Opens::default, |name| self.opens(Family::Table, name, self.styles.page(name)));
        let heads: Vec<bool> = self.to()[first..].iter().map(|p| p.face).collect::<Vec<_>>().into_iter().map(|face| match self.document.get(face) { Some(Thing::Style(name)) => self.dresses.get(bare(name)).is_some_and(|dress| dress.head), _ => false }).collect();
        let count = self.to()[first..].iter().filter_map(|p| if let Some(Frame::Cell(cell)) = p.within.get(depth) { Some(cell.column + cell.across) } else { None }).max().unwrap_or(0);
        let columns = spread::columns(&table.ahead, usize::from(count));
        let spread = if columns.len() == usize::from(count) { spread::read(self.styles, value(&own, "table:style-name").unwrap_or(""), &columns) } else { Spread::default() };
        self.document.containers.insert(id, format!("{}\n{}\n{}\n{}", written(&own).trim_start(), table.columns, attributes::written(&attributes::Attributes::of_table(&spread)), table.ahead));
        let spread = self.document.spreads(spread);
        let to = self.to();
        for at in first..to.len() {
            let begins = at == first || shared(&to[at - 1].within, &to[at].within) <= depth;
            let Some(Frame::Cell(cell)) = to[at].within.get(depth).copied() else { continue };
            // A cell's first paragraph says that it is a head, and the others with it.
            let head = if begins { cell.head || (heads[at - first] && to[at].within.len() == depth + 1) } else { matches!(to[at - 1].within.get(depth), Some(Frame::Cell(before)) if before.head) };
            if let Some(Frame::Cell(cell)) = to[at].within.get_mut(depth) { (cell.head, cell.spread) = (head, spread); }
        }
        let mut whole = to.split_off(first);
        // No cell reaches further down than there are rows.
        for paragraph in &mut whole { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.down = u32::from(cell.down).min(table.row - cell.row).max(1) as u16; } }
        // The cells there are: the others are room between them.
        let there: BTreeSet<(u32, u16)> = whole.iter().filter_map(|p| if let Some(Frame::Cell(cell)) = p.within.get(depth) { Some((cell.row, cell.column)) } else { None }).collect();
        let mut whole = crate::tables::filled(whole, depth);
        self.looking(&mut whole, depth, value(&own, "table:style-name").unwrap_or(""), &columns, &there);
        narrowed(&mut whole, depth);
        if page.on() { whole[0].page = page; }
        self.to().extend(whole);
        (self.quote, self.code) = (None, false);
        Ok(())
    }

    // How the cells of a table look by the styles of the file.
    fn looking(&mut self, whole: &mut [Paragraph], depth: usize, style: &str, columns: &[Attributes], there: &BTreeSet<(u32, u16)>) {
        // Rows and columns before the first cells are gone.
        let (row, column) = there.iter().fold((u32::MAX, u16::MAX), |(row, column), own| (row.min(own.0), column.min(own.1)));
        let all = crate::walls::cells(whole, 0..whole.len(), depth);
        let own = |face: Id| match self.document.get(face) { Some(Thing::Style(both)) => both.split_once('\n').unwrap_or((both, "")), _ => ("", "") };
        let mut said: BTreeMap<u32, &str> = BTreeMap::new();
        for (cell, _) in &all { if cell.face != 0 { said.entry(cell.row).or_insert(own(cell.face).0); } }
        let ones: Vec<cells::One> = all.iter().map(|(cell, _)| cells::One { cell: *cell, row: said.get(&cell.row).copied().unwrap_or(""), own: own(cell.face).1, there: there.contains(&(cell.row.saturating_add(row), cell.column.saturating_add(column))) }).collect();
        let walls = cells::given(self.styles, style, columns.get(usize::from(column)..).unwrap_or(&[]), &ones);
        for ((_, range), walls) in all.into_iter().zip(walls) {
            let id = self.walls.id(&mut self.document, walls);
            for paragraph in &mut whole[range] { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.walls = id; } }
        }
    }

    fn rows(&mut self, name: &'a [u8], table: &mut Rows, head: bool, deep: usize) -> Done {
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(tag) => match local(tag.name) {
                    b"table-row" => self.row(tag, table, head, deep + 1)?,
                    group @ (b"table-header-rows" | b"table-rows" | b"table-row-group") => {
                        if group == b"table-row-group" { self.fragile("groups of a table's rows"); }
                        if deep > DEEP { return Err("the file is nested too deep"); }
                        if !tag.empty { self.rows(tag.name, table, head || group == b"table-header-rows", deep + 1)?; }
                    }
                    b"soft-page-break" => { self.skip(tag)?; }
                    _ => {
                        let bytes = self.skip(tag)?;
                        if table.row > 0 { self.fragile("something else in a table"); continue; }
                        let raw = &self.text[bytes];
                        let mut inside = Xml::new(raw.as_bytes());
                        while let Some(event) = inside.next() { if let Event::Start(tag) = event { if local(tag.name) == b"table-column" { table.columns = table.columns.saturating_add(number(&tag, "number-columns-repeated").unwrap_or(1)); } } }
                        table.ahead.push_str(raw);
                    }
                },
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                _ => {}
            }
        }
    }

    fn row(&mut self, tag: Tag<'a>, table: &mut Rows, head: bool, deep: usize) -> Done {
        let mut own = attributes(&tag);
        let again = number(&tag, "number-rows-repeated").unwrap_or(1usize).max(1);
        own.retain(|(name, _)| name != "table:number-rows-repeated");
        let own = written(&own);
        let first = self.to().len();
        // `behind`: places after the last cell that it takes itself.
        let (mut column, mut behind) = (0usize, 0usize);
        while !tag.empty {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(cell) if local(cell.name) == b"covered-table-cell" => {
                    let more = number(&cell, "number-columns-repeated").unwrap_or(1usize);
                    let own = more.min(behind);
                    behind -= own;
                    column = column.saturating_add(more - own);
                    let bytes = self.skip(cell)?;
                    if !short(&self.text[bytes]).is_empty() { self.fragile("words in cells that others cover"); }
                }
                Event::Start(cell) if local(cell.name) == b"table-cell" => {
                    let (across, down) = (number(&cell, "number-columns-spanned").unwrap_or(1u16).max(1), number(&cell, "number-rows-spanned").unwrap_or(1u16).max(1));
                    let more = number(&cell, "number-columns-repeated").unwrap_or(1usize).max(1);
                    let mut says = attributes(&cell);
                    says.retain(|(name, _)| !matches!(name.as_str(), "table:number-columns-spanned" | "table:number-rows-spanned" | "table:number-columns-repeated"));
                    let face = self.style(&format!("{}\n{}", own.trim_start(), written(&says).trim_start()));
                    // Where it finds a place: not in one that a cell above takes.
                    while table.taken.get(column).is_some_and(|&until| until > table.row) { column += 1; }
                    let across = (0..usize::from(across)).take_while(|more| table.taken.get(column + more).is_none_or(|&until| until <= table.row)).count().max(1);
                    let begins = self.to().len();
                    let of = |column: usize| u16::try_from(column).map_err(|_| "the file has too large a table");
                    self.within.push(Frame::Cell(Cell { table: table.id, row: table.row, column: of(column)?, down, across: of(across)?, head, align: Align::Own, face, spread: 0, walls: 0 }));
                    if !cell.empty { self.content(cell.name, deep + 1)?; }
                    if self.to().len() == begins { let within = self.within.clone(); let end = self.came; self.add(Paragraph { within, end, ..Paragraph::default() }); }
                    self.within.pop();
                    (self.quote, self.code) = (None, false);
                    let depth = self.within.len();
                    let ends = self.to().len();
                    let much = weight(&self.to()[begins..]);
                    for nth in 0..more {
                        if table.cells >= CELLS { return Err("the file has too large a table"); }
                        table.cells += 1 + if nth > 0 { much } else { 0 };
                        if nth > 0 { let copies = self.copied(begins..ends, depth, |cell| cell.column = cell.column.saturating_add((nth * across).min(65535) as u16))?; self.to().extend(copies); }
                        if table.taken.len() < column + across { table.taken.resize(column + across, 0); }
                        table.taken[column..column + across].fill(table.row + u32::from(down));
                        column += across;
                        behind = across - 1;
                        of(column)?;
                    }
                }
                Event::Start(other) => { self.fragile("something else in a table"); self.skip(other)?; }
                Event::End(end) => if end == tag.name { break; } else { return Err(DAMAGED); },
                _ => {}
            }
        }
        let last = self.to().len();
        let much = weight(&self.to()[first..]).max(table.taken.len()).max(1);
        for nth in 1..again {
            table.cells += much;
            if table.cells >= CELLS { return Err("the file has too large a table"); }
            let depth = self.within.len();
            let copies = self.copied(first..last, depth, |cell| cell.row += nth as u32)?;
            self.to().extend(copies);
        }
        table.row += again as u32;
        Ok(())
    }
    // The last cell or row once more, elsewhere: only what stands in it once can be.
    fn copied(&mut self, range: core::ops::Range<usize>, depth: usize, change: impl Fn(&mut Cell)) -> Done<Vec<Paragraph>> {
        let paragraphs = self.to()[range].to_vec();
        let mut ids = BTreeMap::new();
        Ok(paragraphs.into_iter().map(|mut p| {
            for (at, frame) in p.within.iter_mut().enumerate().skip(depth) {
                let mut other = |id: Id| *ids.entry(id).or_insert_with(|| { let new = self.document.number(); if let Some(said) = self.document.containers.get(&id).cloned() { self.document.containers.insert(new, said); } new });
                match frame { Frame::Cell(cell) if at == depth => change(cell), Frame::Cell(cell) => cell.table = other(cell.table), Frame::Item(item) => (item.list, item.item) = (other(item.list), other(item.item)), Frame::Quote(id) => *id = other(*id), Frame::Note(_) | Frame::Box(_) | Frame::End(_) => {} }
            }
            p
        }).collect())
    }

    // --- Words ---

    fn push(&mut self, text: &str, pen: &Pen, object: Id) {
        if text.is_empty() { return; }
        let face = self.style(&pen.names);
        self.rich.push(text, Look { marks: pen.says.on, colour: pen.says.colour.flatten(), behind: pen.says.behind.flatten(), font: pen.says.font, size: pen.says.size, apart: pen.says.apart, link: pen.link, object, face, said: 0, change: self.came });
    }
    fn thing(&mut self, thing: Thing, pen: &Pen) -> Id {
        let id = self.document.thing(thing);
        self.push(OBJECT.encode_utf8(&mut [0; 4]), pen, id);
        self.gap = false;
        id
    }
    fn say(&mut self, text: &str, pen: &Pen) {
        let mut out = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                ' ' | '\t' | '\n' | '\r' => { if !self.gap { out.push(' '); } self.gap = true; continue; }
                OBJECT => out.push('\u{FFFD}'),
                c => out.push(c),
            }
            self.gap = false;
        }
        self.push(&out, pen, 0);
    }

    // The words of an element until its end.
    fn words(&mut self, name: &'a [u8], pen: &Pen, deep: usize) -> Done {
        if deep > 2 * DEEP { return Err("the file is nested too deep"); }
        loop {
            let event = self.xml.next().ok_or(DAMAGED)?;
            let tag = match event {
                Event::Text(text) => { let mut out = String::new(); unescape(core::str::from_utf8(text).map_err(|_| DAMAGED)?, &mut out); self.say(&out, pen); continue; }
                Event::Data(text) => { self.say(core::str::from_utf8(text).map_err(|_| DAMAGED)?, pen); continue; }
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                Event::Start(tag) => tag,
            };
            match local(tag.name) {
                b"span" => {
                    let style = owned(&tag, "style-name");
                    if tag.empty { continue; }
                    let mut inner = pen.clone();
                    inner.says = pen.says.with(self.styles.look(&style));
                    if !style.is_empty() && !style.contains(' ') { if !inner.names.is_empty() { inner.names.push(' '); } inner.names.push_str(&style); }
                    self.words(tag.name, &inner, deep + 1)?;
                }
                b"a" => {
                    if tag.empty { continue; }
                    let own = attributes(&tag);
                    let mut title = String::new();
                    unescape(value(&own, "office:title").or(value(&own, "office:name")).unwrap_or(""), &mut title);
                    let link = self.document.thing(Thing::Link { to: address(&owned(&tag, "href"), self.has), title });
                    self.document.originals.insert(link, written(&own).trim_start().into());
                    self.words(tag.name, &Pen { link, ..pen.clone() }, deep + 1)?;
                }
                b"s" => { let count = number(&tag, "c").unwrap_or(1usize).min(1000); self.skip(tag)?; self.push(&" ".repeat(count), pen, 0); self.gap = false; }
                b"tab" => { self.skip(tag)?; self.push("\t", pen, 0); self.gap = false; }
                b"line-break" => { self.skip(tag)?; self.push(HARD.encode_utf8(&mut [0; 4]), pen, 0); self.gap = false; }
                b"soft-page-break" => { self.skip(tag)?; }
                b"change" | b"change-start" | b"change-end" if self.marked(&tag) => self.mark(tag, true, deep + 1)?,
                b"page-number" if counts(&tag) => { self.skip(tag)?; self.thing(Thing::Count(Count::Page), pen); }
                b"page-count" if counts(&tag) => { self.skip(tag)?; self.thing(Thing::Count(Count::Pages), pen); }
                b"sequence" if !tag.empty && (!self.note || self.boxed) && !matches!(self.within.first(), Some(Frame::End(_))) && self.series.contains(&owned(&tag, "name").to_lowercase()) && captions::usual(&tag) => {
                    let (of, name) = (owned(&tag, "name"), owned(&tag, "ref-name"));
                    self.skip(tag)?;
                    let id = self.thing(Thing::Nth { of, is: 0 }, pen);
                    if !name.is_empty() { self.document.originals.insert(id, name); }
                }
                b"bookmark-ref" | b"reference-ref" | b"sequence-ref" if !tag.empty => {
                    let name = tag.name;
                    let bytes = self.skip(tag)?;
                    match refers::field(&self.text[bytes.clone()]).filter(|one| self.refers.is_none_or(|known| known.contains(&(one.to.clone(), one.by)))) {
                        Some(one) => { let kept = one.kept(); let id = self.thing(one.thing(), pen); self.document.originals.insert(id, kept); }
                        None => self.kept(name, bytes, pen),
                    }
                }
                b"note" if !self.note && !matches!(self.within.first(), Some(Frame::End(_))) && !tag.empty => self.foot(tag, pen, deep + 1)?,
                b"meta" if !tag.empty => { self.fragile("what is said of words for programs"); self.words(tag.name, pen, deep + 1)?; }
                b"frame" if !tag.empty => match boxes::words(&self.text[self.xml.start..]).filter(|_| !self.note && crate::boxes::allowed(&self.within)) { Some(words) => self.boxed(tag, words, pen, deep + 1)?, None => self.frame(tag, pen)? },
                _ => self.keep(tag, pen)?,
            }
        }
    }

    // What stands among words and has no place here.
    fn keep(&mut self, tag: Tag<'a>, pen: &Pen) -> Done {
        let name = tag.name;
        let bytes = self.skip(tag)?;
        self.kept(name, bytes, pen);
        Ok(())
    }
    fn kept(&mut self, whole: &[u8], bytes: Range<usize>, pen: &Pen) {
        let name = local(whole);
        self.passed(bytes.clone());
        let file = &self.text[bytes];
        let words = short(file);
        let (what, stands) = match name {
            b"bookmark" | b"bookmark-start" | b"bookmark-end" | b"reference-mark" | b"reference-mark-start" | b"reference-mark-end" => ("place", Stands::Mark),
            b"change" | b"change-start" | b"change-end" => (CHANGE, Stands::Mark),
            b"annotation" | b"annotation-end" => (COMMENT, Stands::Mark),
            _ if name.ends_with(b"-mark") || name.ends_with(b"-mark-start") || name.ends_with(b"-mark-end") => if words.is_empty() { ("place", Stands::Mark) } else { ("field", Stands::Words) },
            other => match shape(other) { Some(what) => (what, Stands::Object), None if whole.starts_with(b"text:") || whole.starts_with(b"loext:") || whole.starts_with(b"presentation:") => ("field", if words.is_empty() { Stands::Mark } else { Stands::Words }), None => ("something else", Stands::Object) },
        };
        // The words of a field are the text's, whole.
        let words = if stands == Stands::Words { plain(file, usize::MAX) } else if what == COMMENT { String::new() } else { words };
        // A mark is not a letter: spaces around it are one.
        let gap = self.gap && stands == Stands::Mark && name != b"annotation";
        // A comment is not part of what was done around it.
        let came = if what == COMMENT { core::mem::take(&mut self.came) } else { self.came };
        self.thing(Thing::Kept(Kept { what: what.into(), words, file: file.into(), stands, drawn: None }), pen);
        (self.gap, self.came) = (gap, came);
    }

    fn frame(&mut self, tag: Tag<'a>, pen: &Pen) -> Done {
        let bytes = self.skip(tag)?;
        self.passed(bytes.clone());
        let file = &self.text[bytes];
        if let Some(image) = image(file, self.has) { let id = self.thing(image, pen); self.document.originals.insert(id, file.into()); return Ok(()); }
        let what = within(file).into_iter().find(|(name, _)| matches!(name.as_slice(), b"object" | b"object-ole")).map_or("frame", |(_, href)| self.object(&href));
        self.thing(Thing::Kept(Kept { what: what.into(), words: short(file), file: file.into(), stands: Stands::Object, drawn: None }), pen);
        Ok(())
    }
    // What an object inside the file is.
    fn object(&self, href: &str) -> &'static str {
        let kind = self.kinds.get(href.trim_start_matches("./").trim_end_matches('/')).map_or("", String::as_str);
        if kind.ends_with("formula") { "formula" } else if kind.ends_with("chart") { "chart" } else if kind.ends_with("spreadsheet") { "sheet" } else { "object" }
    }

    fn foot(&mut self, tag: Tag<'a>, pen: &Pen, deep: usize) -> Done {
        let begins = self.xml.start;
        let id = self.document.thing(Thing::Note(String::new()));
        let file = self.aside(tag.name, b"note-body", Frame::Note(id), deep)?.map_or(String::new(), |body| self.text[begins..body].into());
        // Notes are known by their numbers, as they stand.
        let count = self.document.things.iter().filter(|thing| matches!(thing, Thing::Note(_))).count();
        self.document.things[id as usize - 1] = Thing::Note(format!("{count}"));
        self.document.originals.insert(id, file);
        self.push(OBJECT.encode_utf8(&mut [0; 4]), pen, id);
        self.gap = false;
        Ok(())
    }
    // A box, whose `words` stand there from its beginning on: the rest is kept as the file has it.
    fn boxed(&mut self, tag: Tag<'a>, words: Range<usize>, pen: &Pen, deep: usize) -> Done {
        let begins = self.xml.start;
        let count = self.document.things.iter().filter(|thing| matches!(thing, Thing::Box(_))).count();
        let id = self.document.thing(Thing::Box(Boxed::named(format!("box-{}", count + 1))));
        self.boxed = true;
        self.aside(tag.name, b"text-box", Frame::Box(id), deep)?;
        self.boxed = false;
        self.document.originals.insert(id, [&self.text[begins..begins + words.start], &self.text[begins + words.end..self.xml.at()]].concat());
        self.push(OBJECT.encode_utf8(&mut [0; 4]), pen, id);
        self.gap = false;
        Ok(())
    }
    // Words that stand beside the text, in the element `body` of the one of this name, that is being read; where that begins.
    fn aside(&mut self, name: &[u8], body: &[u8], frame: Frame, deep: usize) -> Done<Option<usize>> {
        let mut begins = None;
        let within = core::mem::replace(&mut self.within, alloc::vec![frame]);
        let around = (self.quote, self.code, self.gap, core::mem::take(&mut self.came), core::mem::take(&mut self.open), core::mem::take(&mut self.splits));
        let first = self.notes.len();
        self.note = true;
        let torn = core::mem::take(&mut self.torn);
        loop {
            match self.xml.next().ok_or(DAMAGED)? {
                Event::Start(one) if local(one.name) == body => { begins = Some(self.xml.start); if !one.empty { (self.quote, self.code) = (None, false); let rich = core::mem::take(&mut self.rich); self.content(one.name, deep)?; self.rich = rich; } }
                Event::Start(other) => { self.skip(other)?; }
                Event::End(end) => if end == name { break; } else { return Err(DAMAGED); },
                _ => {}
            }
        }
        if self.notes.len() == first { self.notes.push(Paragraph { within: alloc::vec![frame], ..Paragraph::default() }); }
        self.note = false;
        self.torn = torn;
        self.within = within;
        (self.quote, self.code, self.gap, self.came, self.open, self.splits) = around;
        Ok(begins)
    }
}

/// Whether a number of a page is that of the page it stands on, in the usual digits.
fn counts(tag: &Tag) -> bool { said(tag, "select-page").is_none_or(|page| page == "current") && said(tag, "num-format").is_none_or(|digits| digits == "1") && said(tag, "page-adjust").is_none_or(|by| by == "0") }

/// How much paragraphs are, for what says that they stand many times.
fn weight(paragraphs: &[Paragraph]) -> usize { paragraphs.iter().map(|p| 1 + p.rich.text.len() / 64 + p.rich.runs.len() / 4).sum() }

/// A table that is being read: its rows so far, until which row each column is taken by a cell above, what stands before its
/// rows, and how many columns that says it has.
struct Rows { id: Id, row: u32, taken: Vec<u32>, cells: usize, ahead: String, columns: usize }

fn shape(name: &[u8]) -> Option<&'static str> {
    Some(match name {
        b"frame" => "frame",
        b"custom-shape" | b"rect" | b"line" | b"ellipse" | b"circle" | b"polygon" | b"polyline" | b"regular-polygon" | b"path" | b"connector" | b"caption" | b"measure" | b"scene" => "shape",
        b"g" => "shapes",
        b"control" => "control",
        b"a" => "frame",
        _ => return None,
    })
}

/// What stands right in an element: the names, and where each leads.
fn within(file: &str) -> Vec<(Vec<u8>, String)> {
    let (mut depth, mut all, mut xml) = (0, Vec::new(), Xml::new(file.as_bytes()));
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) => { if depth == 1 { all.push((local(tag.name).to_vec(), owned(&tag, "href"))); } depth += i32::from(!tag.empty); }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    all
}

/// The picture a frame is, if there is nothing else in it.
pub fn image(file: &str, has: Has) -> Option<Thing> {
    let inside = within(file);
    if inside.iter().any(|(name, _)| !matches!(name.as_slice(), b"image" | b"title" | b"desc" | b"contour-polygon" | b"contour-path" | b"glue-point")) { return None; }
    let (_, from) = inside.iter().find(|(name, _)| name == b"image").filter(|(_, from)| !from.is_empty())?;
    // A title alone is the words of a picture.
    let (title, words) = match (element(file, b"title"), element(file, b"desc")) { (Some(title), Some(words)) => (title, words), (Some(title), None) => (String::new(), title), (None, words) => (String::new(), words.unwrap_or_default()) };
    Some(Thing::Image { from: address(from, has), words, title, width: 0, site: None, pose: Pose::default() })
}
/// How wide a frame says it is; a part of the text's width is told only of one among words.
pub fn stated(file: &str) -> Option<Wide> {
    let tag = first(file)?;
    let part = said(&tag, "rel-width").and_then(|width| width.strip_suffix('%')?.trim().parse::<u8>().ok()).filter(|width| (1..=100).contains(width));
    let own = said(&tag, "width").map(super::styles::inches).filter(|wide| *wide > 0.0).map(Wide::Of);
    if said(&tag, "anchor-type").is_some_and(|anchor| anchor != "as-char") && own.is_some() { own } else { part.map(Wide::Part).or(own) }
}

/// What a frame says of the picture in it. `own`: what that says of itself: what is cut away is told in its own lengths.
pub fn drawn(file: &str, styles: &Styles, paper: &Paper, own: Option<Own>) -> Said {
    let tag = first(file);
    let name = tag.as_ref().map_or_else(String::new, |tag| owned(tag, "style-name"));
    let says = |what: &str| styles.first(Family::Frame, &name, &[what]).map(|(_, value)| value);
    let side = |name: &str| tag.as_ref().and_then(|tag| said(tag, name)).map_or(0.0, super::styles::inches);
    let (mut across, mut down, mut pose) = (false, false, Pose::default());
    for way in says("style:mirror").unwrap_or_default().split_whitespace() { match way { "horizontal" => across = true, "vertical" => down = true, _ => {} } }
    if let (Some(own), Some(clip)) = (own, says("fo:clip")) {
        let mut sides = clip.trim().trim_start_matches("rect(").trim_end_matches(')').split([',', ' ']).filter(|side| !side.is_empty()).map(super::styles::inches);
        let cut = [own.inches.1, own.inches.0, own.inches.1, own.inches.0].map(|of| thousandths(sides.next().unwrap_or(0.0) / of));
        pose.cut = Pose { cut, ..pose }.sound().map_or([0; 4], |pose| pose.cut);
    }
    let turn = tag.as_ref().and_then(turning).map_or(0.0, |(turn, _)| turn);
    // One whose upper side is below is mirrored too, and turned half around.
    (pose.mirrored, pose.turn) = (across != down, turned(turn + if down { 180.0 } else { 0.0 }));
    Said { wide: stated(file), sides: (side("width"), side("height")), site: site(file, styles, paper), pose }
}
/// How far a frame is turned around its upper left corner, in degrees as the hand of a clock goes, and where that is then, in inches.
fn turning(tag: &Tag) -> Option<(f32, (f32, f32))> {
    let (mut turn, mut to) = (0.0, (0.0, 0.0));
    for one in said(tag, "transform")?.split(')') {
        let Some((name, of)) = one.split_once('(') else { continue };
        let mut of = of.split([' ', ',']).filter(|one| !one.is_empty());
        match name.trim() {
            "rotate" => turn -= of.next().and_then(|turn| turn.parse::<f32>().ok()).unwrap_or(0.0) * 180.0 / core::f32::consts::PI,
            "translate" => to = (of.next().map_or(0.0, super::styles::inches), of.next().map_or(0.0, super::styles::inches)),
            _ => {}
        }
    }
    Some((turn, to))
}

/// Where a frame stands; none: it is one of the words. The place of one that is turned is that of all of it.
pub fn site(file: &str, styles: &Styles, paper: &Paper) -> Option<Site> {
    let tag = first(file).filter(|tag| matches!(said(tag, "anchor-type"), Some("paragraph" | "char")))?;
    let name = owned(&tag, "style-name");
    let says = |what: &str| styles.first(Family::Frame, &name, &[what]).map(|(_, value)| value);
    let long = |name: &str| said(&tag, name).map_or(0.0, super::styles::inches);
    let wide = match stated(file) { Some(Wide::Part(part)) => paper.text() * f32::from(part) / 100.0, Some(Wide::Of(wide)) => wide, None => 0.0 };
    let high = Some(long("height")).filter(|high| *high > 0.0).or_else(|| boxes::least(file)).unwrap_or(0.0);
    let ((wide, high), (x, y)) = match turning(&tag) {
        Some((turn, to)) => { let pose = Pose { turn: turned(turn), ..Pose::default() }; let corner = pose.corner((wide, high)); (pose.around((wide, high)), (to.0 - corner.0, to.1 - corner.1)) }
        None => ((wide, high), (long("x"), long("y"))),
    };
    // From the sheet, a margin of it, or else the text.
    let across = match says("style:horizontal-rel").as_deref() { Some("page") => From::Sheet, Some("page-start-margin") => From::Before, Some("page-end-margin") => From::After, _ => From::Text };
    let across = lies(across, match says("style:horizontal-pos").as_deref() { Some("from-left" | "from-inside") => At::Of(x), Some("center") => At::Middle, Some("right" | "outside") => At::Last, _ => At::First }, wide, paper);
    let down = match says("style:vertical-rel").as_deref() { Some("page") => Some(From::Sheet), Some("page-content") => None, _ => Some(From::Text) };
    let down = falls(down, match says("style:vertical-pos").as_deref() { Some("from-top") => At::Of(y), Some("middle") => At::Middle, Some("bottom" | "below") => At::Last, _ => At::First }, high, paper);
    let wrap = match says("style:wrap").as_deref() {
        Some("left") => Wrap::Left,
        Some("right") => Wrap::Right,
        Some("parallel" | "dynamic") => Wrap::Both,
        Some("biggest") => match across { Across::Left | Across::Middle => Wrap::Right, Across::Right => Wrap::Left, Across::At(at) => if inches(at) > paper.text() - inches(at) - wide { Wrap::Left } else { Wrap::Right } },
        Some("run-through") => if says("style:run-through").as_deref() == Some("background") { Wrap::Behind } else { Wrap::Over },
        _ => Wrap::Apart,
    };
    Site { across, down, wrap }.sound()
}

/// The words in something of the file: of a comment and of a frame those of all paragraphs, up to so many.
fn plain(file: &str, most: usize) -> String {
    let (mut out, mut gap, mut xml) = (String::new(), true, Xml::new(file.as_bytes()));
    let mut hidden = 0;
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) => match local(tag.name) {
                b"s" => for _ in 0..number(&tag, "c").unwrap_or(1usize).min(100) { out.push(' '); },
                b"tab" | b"line-break" => { out.push(' '); gap = true; }
                b"p" | b"h" => if !gap { out.push(' '); gap = true; },
                // What is not seen, and when it was written.
                b"date" | b"title" | b"desc" | b"note-citation" | b"date-string" | b"creator-initials" if !tag.empty && !file[..].starts_with("<text:") => hidden += 1,
                _ => {}
            },
            Event::End(name) => if matches!(local(name), b"date" | b"title" | b"desc" | b"note-citation" | b"date-string" | b"creator-initials") && !file.starts_with("<text:") { hidden -= 1; } else if local(name) == b"creator" && !gap { out.push_str(": "); gap = true; },
            Event::Text(text) | Event::Data(text) if hidden == 0 => {
                let mut said = String::new();
                unescape(core::str::from_utf8(text).unwrap_or(""), &mut said);
                for c in said.chars() { if c.is_whitespace() { if !gap { out.push(' '); } gap = true; } else { out.push(if c == OBJECT { '\u{FFFD}' } else { c }); gap = false; } }
            }
            _ => {}
        }
        if out.len() > most { break; }
    }
    out
}
fn short(file: &str) -> String {
    let words = plain(file, 4 * SHORT);
    let words = words.trim();
    if words.chars().count() <= SHORT { return words.into(); }
    let mut out: String = words.chars().take(SHORT - 1).collect();
    out.push('…');
    out
}
/// The words of the first element of a name.
fn element(file: &str, name: &[u8]) -> Option<String> {
    let (mut out, mut inside, mut xml) = (None, false, Xml::new(file.as_bytes()));
    while let Some(event) = xml.next() {
        match event {
            Event::Start(tag) if out.is_none() && local(tag.name) == name => { out = Some(String::new()); if tag.empty { break; } inside = true; }
            Event::End(end) if inside && local(end) == name => break,
            Event::Text(text) if inside => if let Some(out) = &mut out { unescape(core::str::from_utf8(text).unwrap_or(""), out); },
            _ => {}
        }
    }
    out
}
