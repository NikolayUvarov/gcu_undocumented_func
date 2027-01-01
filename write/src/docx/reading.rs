//! A `.docx` file's text read (258-APP-0342). What a document here has no place for is kept as the file has it, or is told of
//! the block it stands in: that block stays as it is while nobody changes it.
use super::cells::{given, One};
use super::numbering::{self, pictured};
use super::{boxes, captions, contents, figures, refers};
use super::fields::{stretch, Fields, Place};
use super::package::{part_of, Stretches};
use super::styles::{inside, Dress, Words};
use super::{fields, section, spread, Around, Relation, Relations};
use crate::attributes::{self, Attributes};
use crate::boxes::Boxed;
use crate::changes::{hand, Changes};
use crate::comments::COMMENT;
use crate::containers::levels;
use crate::doc::*;
use crate::ends::{End, On, ENDS};
use crate::office::captions::{differing, lacking, taken, Series, OTHERS};
use crate::office::refers::Field;
use crate::office::xml::{children, find, first, past};
use crate::office::{beginning, boxed, ending, narrowed, spaced, without};
use crate::paper::Paper;
use crate::pictures::Wide;
use crate::pictures::Said;
use crate::pose::{thousandths, turned, Pose};
use crate::signs;
use crate::site::{falls, inches, lies, Across, At, Down, From, Site, Wrap};
use crate::walls::Known;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::numbers::{Form, Numbers};
use mind::package::{owned, said};
use mind::xml::{unescape, Event, Reader as Xml, Tag};

type Done<T = ()> = Result<T, &'static str>;
const DAMAGED: &str = "the file is damaged";
/// How deep containers, and words in words, stand in each other at most.
const DEEP: usize = 60;
/// How many cells a table has at most.
const CELLS: usize = 200_000;
/// How much is told of the words in something kept.
const SHORT: usize = 60;
/// How far apart, in twentieths of a point, words may begin that stand under each other.
const NEAR: i32 = 30;

/// The document in the parts of a package: its text, its footnotes and its endnotes, its heads and its feet, one after another.
pub fn parsed(mut content: String, parts: &Stretches, around: &Around) -> Result<Document, &'static str> {
    let numbers = if around.series.is_some() { Vec::new() } else { captions::there(&content, parts[0].clone()) };
    let mut series = around.series.clone().unwrap_or_else(|| if numbers.is_empty() { Series::new() } else { taken(&numbers, parts[1..].iter().flat_map(|part| captions::there(&content, part.clone())).collect::<Vec<_>>().iter()) });
    loop {
        let mut document = counting(content, parts, around, &series)?;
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
fn counting(content: String, parts: &Stretches, around: &Around, series: &Series) -> Result<Document, &'static str> {
    let mut reader = Reader {
        xml: Xml::within(content.as_bytes(), parts[0].start, parts[0].end), text: &content, around, part: 0, end: parts[0].end, damaged: 0, document: Document::default(), within: Vec::new(), rich: Rich::default(),
        fields: fields::find(&content, parts[0].clone()), numbers: around.numbers.clone(), lists: Vec::new(), dresses: BTreeMap::new(), looks: BTreeMap::new(), walls: Known::default(), linked: Vec::new(), notes: Vec::new(), boxes: Vec::new(), changes: Changes::default(),
        page: None, code: false, coded: false, sign: None, fragile: Vec::new(), odd: 0, strange: false, spaces: false, waiting: Vec::new(), codes: false, listing: None, there: [noted(&content, parts[1].clone()), noted(&content, parts[2].clone())], met: BTreeSet::new(),
        columns: section::columns(&content[parts[0].clone()]), series,
    };
    reader.codes = reader.fields.all.values().any(|field| field.name().eq_ignore_ascii_case("TC"));
    reader.whole()?;
    reader.boxes()?;
    reader.foot(parts)?;
    reader.ends(parts)?;
    let Reader { mut document, odd, dresses, .. } = reader;
    if document.paragraphs.is_empty() { document.paragraphs.push(Paragraph::default()); }
    // Whether the items of lists stand apart, and their boxes.
    let rooms: BTreeMap<Id, bool> = dresses.values().map(|(id, dress)| (*id, dress.apart)).collect();
    let deepest = document.paragraphs.iter().map(|p| p.within.len()).max().unwrap_or(0);
    for depth in 0..deepest {
        spaced(&mut document.paragraphs, depth, |p| rooms.get(&p.face).copied().unwrap_or(false));
        boxed(&mut document.paragraphs, depth);
    }
    let mut beside = Left::new();
    if around.left > 0 { beside.push(("heads and feet of pages, which other sections have".into(), around.left)); }
    if document.things.contains(&Thing::Count(Count::Page)) { let otherwise = super::ends::unnumbered(&content[parts[0].clone()]); if otherwise > 0 { beside.push(("other digits for the numbers of pages, or numbers of chapters with them".into(), otherwise)); } }
    for (names, what) in [(&["<w:rPrChange ", "<w:pPrChange ", "<w:sectPrChange "][..], "changes of how words and paragraphs look, made by hands that are told"), (&["<w:tblPrChange ", "<w:tblGridChange ", "<w:trPrChange ", "<w:tcPrChange ", "<w:cellIns ", "<w:cellDel ", "<w:cellMerge "][..], "changes of tables, made by hands that are told")] { if names.iter().any(|one| content.contains(one)) { leave(&mut beside, what); } }
    let inside = |file: &str| ["<w:ins ", "<w:del ", "<w:moveFrom ", "<w:moveTo "].iter().any(|one| file.contains(one));
    let kept = if inside(&content) { document.things.iter().filter(|thing| matches!(thing, Thing::Kept(kept) if inside(&kept.file))).count() } else { 0 };
    if kept > 0 { beside.push(("changes in contents, pictures and other things that are kept as they are".into(), kept)); }
    if odd > 0 { beside.push(("paragraphs with looks that are not shown".into(), odd)); }
    (document.source.format, document.source.beside, document.source.text) = (Format::Docx, beside, content);
    document.source.dressed = true;
    document.source.ahead.extend_from_slice(&parts[1..]);
    Ok(document)
}

/// What is around words: elements they stand in that say something of them alone, as the file has the beginning of each, with a
/// `\0` before it; a link; and what was done to them.
#[derive(Clone, Default)]
struct Pen { wraps: String, link: Id, change: Id }

/// An item that paragraphs may still belong to.
struct Open { list: Id, item: Id, number: u32, level: usize, left: i32, next: Option<u32>, signs: Id }

struct Reader<'a> {
    xml: Xml<'a>,
    /// The series of captions whose numbers are counted.
    series: &'a Series,
    text: &'a str,
    around: &'a Around,
    /// The part that is being read, and where it ends.
    part: usize,
    end: usize,
    damaged: usize,
    document: Document,
    /// The containers around, without lists, and the words of the paragraph that is being read.
    within: Vec<Frame>,
    rich: Rich,
    fields: Fields,
    numbers: Numbers,
    lists: Vec<Open>,
    /// What was found out about paragraphs and words already, by what the file says of them.
    dresses: BTreeMap<String, (Id, Dress)>,
    looks: BTreeMap<(String, String), (Id, Words, bool)>,
    /// The numbers of cells' looks.
    walls: Known,
    /// What was done to words and ends of paragraphs.
    changes: Changes,
    /// Links made of fields: where each ends.
    linked: Vec<(usize, Id)>,
    /// The notes met: which part each is in, its name there, and its thing.
    notes: Vec<(usize, String, Id)>,
    met: BTreeSet<(usize, String)>,
    /// The boxes met: the thing of each, and where its words stand.
    boxes: Vec<(Id, usize)>,
    /// Those that are there: the footnotes and the endnotes.
    there: [BTreeMap<&'a str, Range<usize>>; 2],
    /// A page ended with the paragraph before; how the file has that.
    page: Option<Look>,
    /// The paragraph before was a program's text that may go on, and one before a block was gone on with.
    code: bool,
    coded: bool,
    /// The sign a note begins with, and what is between it and the words; the second is set once they came.
    sign: Option<(String, Option<String>)>,
    fragile: Vec<String>,
    /// Paragraphs with something of their own that has no place here.
    odd: usize,
    strange: bool,
    /// Spaces at the ends of all texts are theirs.
    spaces: bool,
    /// Somewhere in the file words stand in columns.
    columns: bool,
    /// Marks of comments that stood between paragraphs, for the next one.
    waiting: Vec<Id>,
    /// The text has entries of its own for lists of contents.
    codes: bool,
    /// The next paragraph is the title of a list of contents that has the headings down to this level.
    listing: Option<u8>,
}

fn number<T: core::str::FromStr>(tag: &Tag, name: &str) -> Option<T> { said(tag, name)?.trim().parse().ok() }

/// Elements around words that a document here has no place for, and which say nothing that is seen.
fn wrap(name: &[u8]) -> bool { matches!(name, b"w:smartTag" | b"w:customXml" | b"w:dir" | b"w:bdo") }
/// Marks of places that may stand between paragraphs too.
fn mark(name: &[u8]) -> bool { name.ends_with(b"RangeStart") || name.ends_with(b"RangeEnd") || matches!(name, b"w:bookmarkStart" | b"w:bookmarkEnd" | b"w:permStart" | b"w:permEnd" | b"w:proofErr" | b"w:ins" | b"w:del" | b"w:moveFrom" | b"w:moveTo") }

/// What an element says was done to what is in it; `true`: that was put in.
fn done(name: &[u8]) -> Option<(bool, bool)> { match name { b"w:ins" => Some((true, false)), b"w:moveTo" => Some((true, true)), b"w:del" => Some((false, false)), b"w:moveFrom" => Some((false, true)), _ => None } }
/// Something out of words that were taken out, as it stands among others, and there again: a picture has its words in both ways.
fn drawn(file: &str) -> bool { ["<w:drawing", "<w:pict", "<w:object", "<mc:AlternateContent"].iter().any(|one| file.contains(one)) }
pub fn undeleted(file: &str) -> String { if drawn(file) { file.into() } else { file.replace("w:delInstrText", "w:instrText").replace("w:delText", "w:t") } }
pub fn deleted(file: &str) -> String { if drawn(file) { file.into() } else { file.replace("<w:t>", "<w:delText>").replace("<w:t ", "<w:delText ").replace("</w:t>", "</w:delText>").replace("w:instrText", "w:delInstrText") } }

fn comments(name: &[u8]) -> bool { name.starts_with(b"w:commentRange") }

impl<'a> Reader<'a> {
    fn next(&mut self) -> Done<Event<'a>> { self.xml.next().ok_or(DAMAGED) }
    fn jump(&mut self, to: usize) { self.damaged += self.xml.damaged; self.xml = Xml::within(self.text.as_bytes(), to, self.end); }

    // --- The document ---

    fn whole(&mut self) -> Done {
        loop {
            match self.xml.next() {
                Some(Event::Start(tag)) if tag.name == b"w:document" => self.spaces = said(&tag, "space") == Some("preserve"),
                Some(Event::Start(tag)) if tag.name == b"w:body" => { if tag.empty { return Err("this is no .docx file"); } break; }
                Some(_) => {}
                None => return Err("this is no .docx file"),
            }
        }
        self.document.source.ahead.push(0..self.xml.at());
        let tail = self.stretch(b"w:body")?;
        self.document.source.ahead.push(tail..self.end);
        if self.xml.damaged + self.damaged > 0 { return Err(DAMAGED); }
        Ok(())
    }

    // The blocks in an element until its end; where what is said of the last section begins, or where they end.
    fn stretch(&mut self, name: &[u8]) -> Done<usize> {
        let begins = self.document.paragraphs.len();
        let (mut open, mut tail): (Vec<&[u8]>, Option<usize>) = (Vec::new(), None);
        // From where on what stood before the next block is of that block.
        let mut ahead: Option<usize> = None;
        loop {
            let first = self.document.paragraphs.len();
            let event = self.next()?;
            let from = self.xml.start;
            let waits = self.page.is_some();
            match event {
                Event::Start(tag) if tag.name == b"w:sectPr" => { self.skip(tag)?; tail = Some(from); continue; }
                Event::Start(tag) if matches!(tag.name, b"w:sdt" | b"w:customXml") => { let name = tag.name; if open.len() > DEEP { return Err("the file is nested too deep"); } if self.control(tag)? { open.push(name); } }
                Event::Start(tag) if comments(tag.name) => {
                    self.code = false;
                    if self.beside(tag, begins)? { self.longer(self.xml.at()); } else if !self.waiting.is_empty() { ahead = ahead.or(Some(from)); } else if ahead.is_none() { self.block(first, from..self.xml.at(), false); }
                    continue;
                }
                Event::Start(tag) if mark(tag.name) => { self.skip(tag)?; self.code = false; if ahead.is_some() { self.fragile("places between the paragraphs"); continue; } }
                Event::Start(tag) => self.element(tag, 0)?,
                Event::End(end) if end == name && open.is_empty() => { if ahead.is_some() && first > begins { self.stay(begins); self.longer(tail.unwrap_or(from)); } break; }
                Event::End(name) => { self.uncontrol(name, open.pop())?; }
                _ => continue,
            }
            tail = None;
            self.block(first, ahead.take().unwrap_or(from)..self.xml.at(), waits);
        }
        if self.document.paragraphs.len() > begins { self.unpage(); }
        Ok(tail.unwrap_or(self.xml.start))
    }

    // The heads and feet, in their order; one with nothing in it has an empty paragraph.
    fn ends(&mut self, parts: &Stretches) -> Done {
        let others = self.around.others.iter().enumerate().map(|(nth, foot)| End { foot: *foot, on: On::Other(nth as u16) });
        for end in ENDS.into_iter().chain(others) {
            let part = part_of(end);
            let Some(range) = parts.get(part).cloned() else { continue };
            if range.is_empty() && !self.around.blank.get(end.nth()).is_some_and(|blank| *blank) { continue; }
            (self.part, self.end, self.within, self.numbers) = (part, range.end, alloc::vec![Frame::End(end)], self.around.numbers.clone());
            (self.page, self.code, self.coded, self.sign) = (None, false, false, None);
            self.lists.clear();
            self.waiting.clear();
            // One that no part is named for stands where its part would: the blocks follow one another.
            let (first, mut at) = (self.document.paragraphs.len(), range.start.max(parts[0].end));
            if !range.is_empty() {
                self.fields = fields::find(self.text, range.clone());
                self.jump(range.start);
                let (name, empty) = loop { if let Event::Start(tag) = self.next()? { self.spaces = said(&tag, "space") == Some("preserve"); break (tag.name, tag.empty); } };
                at = self.xml.at();
                if !empty { self.stretch(name)?; }
            }
            if self.document.paragraphs.len() == first { self.document.paragraphs.push(Paragraph { within: self.within.clone(), ..Paragraph::default() }); self.block(first, at..at, false); }
        }
        if self.xml.damaged + self.damaged > 0 { return Err(DAMAGED); }
        Ok(())
    }

    // The mark of a comment between paragraphs: where words end it stands at the end of the paragraph before it, if there is one
    // from `first` on, and where they begin in the next one. Whether it found its place.
    fn beside(&mut self, tag: Tag<'a>, first: usize) -> Done<bool> {
        let (ends, known) = (tag.name == b"w:commentRangeEnd", self.around.comments.contains(&owned(&tag, "id")));
        let bytes = self.skip(tag)?;
        if !known { return Ok(false); }
        let object = self.document.thing(Thing::Kept(Kept { what: COMMENT.into(), words: String::new(), file: self.text[bytes].into(), stands: Stands::Mark, drawn: None }));
        self.waiting.push(object);
        Ok(ends && self.stay(first))
    }
    // The marks that wait go to the end of the last paragraph, if it is one from `first` on that has words.
    fn stay(&mut self, first: usize) -> bool {
        let count = self.document.paragraphs.len();
        let Some(last) = self.document.paragraphs.last_mut().filter(|last| count > first && !last.raw() && !matches!(last.kind, Kind::Kept | Kind::Rule)) else { return false };
        for object in self.waiting.drain(..) { last.rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..Look::default() }); }
        true
    }
    // The last block with paragraphs goes on until here.
    fn longer(&mut self, to: usize) {
        let blocks = &mut self.document.source.blocks;
        let Some(last) = blocks.iter().rposition(|block| block.paragraphs > 0) else { return };
        if blocks.len() > last + 1 { blocks.truncate(last + 1); self.document.source.fragile.push((last, "places between the paragraphs".into())); }
        (blocks[last].bytes.end, blocks[last].whole.end) = (to, to);
    }

    // The paragraphs from `first` on were read of one block. `waits`: the one before it ended a page.
    fn block(&mut self, first: usize, bytes: Range<usize>, waits: bool) {
        let count = self.document.paragraphs.len() - first;
        let goes = core::mem::take(&mut self.coded) && count == 0 || waits && (count == 0 || self.document.paragraphs[first].page.on());
        let blocks = &mut self.document.source.blocks;
        let (block, before) = match blocks.last_mut().filter(|_| goes) {
            // More of a program's text, or the page that the block before ends begins here.
            Some(last) => { last.bytes.end = bytes.end; last.whole.end = bytes.end; let before = last.paragraphs; last.paragraphs += count; (blocks.len() - 1, before) }
            None => { blocks.push(Block { whole: bytes.clone(), bytes, paragraphs: count, bullet: 0, along: false, joined: false }); (blocks.len() - 1, 0) }
        };
        for (nth, paragraph) in self.document.paragraphs[first..].iter_mut().enumerate() { paragraph.origin = Some(Origin::of(block, before + nth)); }
        self.document.source.fragile.extend(self.fragile.drain(..).map(|what| (block, what)));
    }

    // The words of the boxes that were met, in their order. They are of the block that calls them.
    fn boxes(&mut self) -> Done {
        let boxes = core::mem::take(&mut self.boxes);
        if boxes.is_empty() { return Ok(()); }
        let blocks: BTreeMap<Id, usize> = self.document.paragraphs.iter().filter_map(|p| Some((p, p.origin?.block()))).flat_map(|(p, block)| p.rich.runs.iter().map(move |run| (run.look.object, block))).collect();
        for (id, from) in boxes {
            // One that something kept has, or a program's text, is not called.
            let Some(&block) = blocks.get(&id) else { continue };
            self.jump(from);
            self.within = alloc::vec![Frame::Box(id)];
            (self.code, self.coded, self.page, self.sign) = (false, false, None, None);
            self.lists.clear();
            let first = self.document.paragraphs.len();
            self.content(b"w:txbxContent", 0)?;
            if self.document.paragraphs.len() == first { self.document.paragraphs.push(Paragraph { within: self.within.clone(), ..Paragraph::default() }); }
            let count = &mut self.document.source.blocks[block].paragraphs;
            for paragraph in &mut self.document.paragraphs[first..] { paragraph.origin = Some(Origin::of(block, *count)); *count += 1; }
            self.document.source.fragile.extend(self.fragile.drain(..).map(|what| (block, what)));
        }
        (self.coded, self.page) = (false, None);
        self.within.clear();
        if self.xml.damaged + self.damaged > 0 { return Err(DAMAGED); }
        Ok(())
    }

    // The notes that were met, in their order.
    fn foot(&mut self, parts: &Stretches) -> Done {
        let notes = core::mem::take(&mut self.notes);
        for part in 1..3 {
            if !notes.iter().any(|note| note.0 == part) { continue; }
            (self.part, self.end, self.fields) = (part, parts[part].end, fields::find(self.text, parts[part].clone()));
            for (_, name, id) in notes.iter().filter(|note| note.0 == part) {
                let Some(range) = self.there[part - 1].get(name.as_str()).cloned() else { continue };
                self.jump(range.start);
                let Event::Start(tag) = self.next()? else { return Err(DAMAGED) };
                self.within = alloc::vec![Frame::Note(*id)];
                (self.code, self.sign) = (false, Some((String::new(), None)));
                self.lists.clear();
                let first = self.document.paragraphs.len();
                if !tag.empty { self.content(tag.name, 0)?; }
                if self.document.paragraphs.len() == first { self.document.paragraphs.push(Paragraph { within: self.within.clone(), ..Paragraph::default() }); }
                self.coded = false;
                self.block(first, range.clone(), false);
                let (sign, gap) = self.sign.take().unwrap_or_default();
                if let Some(said) = self.document.originals.get_mut(id) { *said = format!("{said}\0{sign}\0{}", gap.unwrap_or_default()); }
            }
        }
        if self.xml.damaged + self.damaged > 0 { return Err(DAMAGED); }
        // Endnotes among footnotes were read after all of them.
        let order: BTreeMap<Id, usize> = notes.iter().enumerate().map(|(nth, note)| (note.2, nth + 1)).collect();
        self.document.paragraphs.sort_by_key(|p| match p.within.first() { Some(Frame::Note(id)) => order.get(id).copied().unwrap_or(0), _ => 0 });
        Ok(())
    }

    // Past the element that begins with a tag, to its end; the bytes it takes.
    fn skip(&mut self, tag: Tag<'a>) -> Done<Range<usize>> {
        let from = self.xml.start;
        if tag.empty { return Ok(from..self.xml.at()); }
        let mut open = alloc::vec![tag.name];
        while let Some(&last) = open.last() {
            match self.next()? { Event::Start(tag) => if !tag.empty { open.push(tag.name); }, Event::End(name) => if name == last { open.pop(); } else { return Err(DAMAGED); }, _ => {} }
        }
        Ok(from..self.xml.at())
    }
    fn fragile(&mut self, what: &str) { self.fragile.push(what.into()); }

    // Something that stands between paragraphs, kept as it is.
    fn alone(&mut self, what: &str, words: String, file: String) {
        self.unpage();
        self.lists.clear();
        self.code = false;
        let id = self.document.thing(Thing::Kept(Kept { what: what.into(), words, file, stands: Stands::Block, drawn: None }));
        let mut rich = Rich::default();
        rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object: id, ..Look::default() });
        let within = self.within.clone();
        self.document.paragraphs.push(Paragraph { kind: Kind::Kept, rich, within, ..Paragraph::default() });
    }

    // A page that ended with the last paragraph has nothing after it that can begin one.
    fn unpage(&mut self) {
        let (Some(look), Some(last)) = (self.page.take(), self.document.paragraphs.last_mut()) else { return };
        last.rich.push(OBJECT.encode_utf8(&mut [0; 4]), look);
    }

    // --- Blocks ---

    // An element around blocks begins: a control or a stretch of data; false: it is kept whole.
    fn control(&mut self, tag: Tag<'a>) -> Done<bool> {
        let from = self.xml.start;
        let whole = self.skip(tag)?;
        let (raw, at) = (&self.text[whole.clone()], self.xml.at());
        let begins = opening(raw);
        let gallery = begins.and_then(|to| raw[..to].split_once("<w:docPartGallery").map(|(_, rest)| rest.split('>').next().unwrap_or("").contains("Table of Contents"))).unwrap_or(false);
        if gallery && self.contents(from, raw)? { return Ok(false); }
        match begins.filter(|_| !gallery) {
            Some(to) => { let words = title(&raw[..to]); self.alone("control", words, raw[..to].into()); self.jump(from + to); Ok(true) }
            None => { let words = short(raw); self.alone(if gallery { "contents" } else { "control" }, words, raw.into()); self.jump(at); Ok(false) }
        }
    }
    fn uncontrol(&mut self, name: &[u8], open: Option<&[u8]>) -> Done {
        let from = self.xml.start;
        match (open, name) {
            (Some(b"w:sdt"), b"w:sdtContent") => loop { match self.next()? { Event::End(b"w:sdt") => break, Event::Start(tag) => { self.skip(tag)?; } Event::End(_) => return Err(DAMAGED), _ => {} } },
            (Some(b"w:customXml"), b"w:customXml") => {}
            _ => return Err(DAMAGED),
        }
        self.alone("end of the control", String::new(), self.text[from..self.xml.at()].into());
        Ok(())
    }

    /// What stands in an element until its end.
    fn content(&mut self, name: &'a [u8], deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        let first = self.document.paragraphs.len();
        loop {
            match self.next()? {
                Event::Start(tag) if matches!(tag.name, b"w:sdt" | b"w:customXml") => {
                    let around = tag.name;
                    if !self.control(tag)? { continue; }
                    let inner: &[u8] = if around == b"w:sdt" { b"w:sdtContent" } else { b"w:customXml" };
                    self.content(inner, deep + 1)?;
                    self.uncontrol(inner, Some(around))?;
                }
                Event::Start(tag) if comments(tag.name) => { self.beside(tag, first)?; }
                Event::Start(tag) if mark(tag.name) => { if tag.name != b"w:proofErr" { self.fragile("places between the paragraphs of a cell or a note"); } self.skip(tag)?; }
                Event::Start(tag) => self.element(tag, deep + 1)?,
                Event::End(end) if end == name => { if !self.waiting.is_empty() { self.stay(first); } return Ok(()); }
                Event::End(_) => return Err(DAMAGED),
                _ => {}
            }
        }
    }

    fn element(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        let from = self.xml.start;
        match tag.name {
            b"w:p" => {
                let Some(&(to, what)) = self.fields.stretches.get(&from) else { return self.paragraph(tag, deep) };
                let raw = &self.text[from..to];
                if what == "contents" && self.contents(from, raw)? { return Ok(()); }
                self.alone(what, short(raw), raw.into());
                self.jump(to);
                return Ok(());
            }
            b"w:tbl" => return self.table(tag, deep),
            b"w:sectPr" | b"w:tcPr" => { self.skip(tag)?; return Ok(()); }
            _ => {}
        }
        let formula = tag.name.starts_with(b"m:");
        let bytes = self.skip(tag)?;
        let raw = &self.text[bytes];
        self.alone(if formula { "formula" } else { "something else" }, short(raw), raw.into());
        Ok(())
    }

    // A list of contents is a paragraph with its title, which has what the file has of all of it; false: none is known there.
    fn contents(&mut self, from: usize, raw: &'a str) -> Done<bool> {
        let Some(list) = contents::known(raw, self.codes).filter(|_| self.part == 0 && self.within.is_empty()) else { return Ok(false) };
        self.lists.clear();
        self.code = false;
        match list.title {
            Some(title) => {
                self.jump(from + title.as_ptr() as usize - raw.as_ptr() as usize);
                let Event::Start(tag) = self.next()? else { return Err(DAMAGED) };
                self.listing = Some(list.levels);
                self.paragraph(tag, 0)?;
            }
            None => {
                let own = contents::own(list.first());
                let page = self.page.take().is_some() || self.around.styles.dress(own, &self.around.numbers).page;
                self.document.paragraphs.push(Paragraph { kind: Kind::Contents(list.levels), page: page.into(), ..Paragraph::default() });
            }
        }
        let own = self.document.paragraphs.last().and_then(|p| match self.document.get(p.face) { Some(Thing::Style(raw)) => Some(raw.clone()), _ => None }).unwrap_or_default();
        let face = self.document.thing(Thing::Style(own));
        self.document.originals.insert(face, raw.into());
        if let Some(last) = self.document.paragraphs.last_mut() { last.face = face; }
        self.jump(from + raw.len());
        Ok(true)
    }

    fn dress(&mut self, raw: &str) -> (Id, Dress) {
        if let Some(known) = self.dresses.get(raw) { return *known; }
        let dress = self.around.styles.dress(raw, &self.around.numbers);
        // One of which nothing is said has a style as well: a new paragraph has none.
        let id = self.document.thing(Thing::Style(raw.into()));
        self.dresses.insert(raw.into(), (id, dress));
        (id, dress)
    }

    fn paragraph(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        let (mut raw, mut section, mut end) = (String::new(), None, Change::default());
        for object in core::mem::take(&mut self.waiting) { self.rich.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..Look::default() }); }
        if !tag.empty {
            loop {
                match self.next()? {
                    Event::Start(own) if own.name == b"w:pPr" => {
                        let bytes = self.skip(own)?;
                        for (name, whole) in children(inside(&self.text[bytes])) {
                            if name == "w:sectPr" { section = Some(whole); continue; }
                            if name != "w:rPr" { raw.push_str(whole); continue; }
                            // What was done to its end is said of the end's look.
                            let mut look = String::new();
                            for (name, whole) in children(inside(whole)) {
                                match (done(name.as_bytes()), first(whole)) { (Some((came, moved)), Some(tag)) => { let hand = hand(&owned(&tag, "author"), &owned(&tag, "date"), moved); *if came { &mut end.came } else { &mut end.gone } = Some(hand); } _ => look.push_str(whole) }
                            }
                            if !look.is_empty() { raw.push_str(&format!("<w:rPr>{look}</w:rPr>")); }
                        }
                    }
                    Event::Start(other) => self.word(other, &Pen::default(), deep + 1)?,
                    Event::End(end) => if end == tag.name { break; } else { return Err(DAMAGED); },
                    _ => {}
                }
            }
        }
        self.linked.clear();
        if let Some((sign, gap @ None)) = &mut self.sign { if !sign.is_empty() { *gap = Some(String::new()); } }
        if let Some(raw) = section { self.object("section", String::new(), raw, Stands::Object, &Pen::default()); }
        let mut rich = core::mem::take(&mut self.rich);
        let end = self.changes.id(&mut self.document, end);
        let (face, dress) = self.dress(&raw);
        self.odd += usize::from(core::mem::take(&mut self.strange) || dress.odd);
        let listing = self.listing.take();
        let mut kind = dress.kind;
        // A page that ends with it begins with the next one.
        let mut ends = None;
        if self.within.is_empty() { if let Some((at, _)) = ending(&self.document, &rich) { (rich, ends) = (without(&rich, at), Some(rich.look(at))); } }
        if let (OBJECT, 3) = (rich.text.chars().next().unwrap_or(' '), rich.text.len()) { if matches!(self.document.get(rich.look(0).object), Some(Thing::Kept(kept)) if kept.what == "line" && figures::whole(&kept.file)) { (kind, rich) = (Kind::Rule, Rich::default()); } }
        if kind == Kind::Rule && !rich.text.is_empty() { kind = Kind::Body; }
        if kind == Kind::Body && rich.text.is_empty() && dress.ruled && dress.list.is_none() { kind = Kind::Rule; }
        let mut within = self.within.clone();
        if let Some(levels) = listing { kind = Kind::Contents(levels); } else { self.listed(&dress, kind, &mut within); }
        let mut page = self.page.take().is_some() || dress.page;
        if self.within.is_empty() && !page && ends.is_none() { if let Some(at) = beginning(&self.document, &rich) { (rich, page) = (without(&rich, at), true); } }
        let align = if matches!(kind, Kind::Code | Kind::Rule) { Align::Own } else if matches!(self.within.first(), Some(Frame::End(_))) { dress.framed } else { dress.align };
        if kind == Kind::Code {
            if rich.runs.iter().any(|run| !Look { marks: run.look.marks & !CODE, ..run.look }.plain()) { self.fragile("looks and objects in a program's text"); }
            if end != 0 || rich.runs.iter().any(|run| run.look.change != 0) { self.fragile("changes in a program's text, which is shown as if they were accepted"); }
            let line: String = rich.spans().filter(|(_, look)| !self.document.gone(look.change)).flat_map(|(range, _)| rich.text[range].chars()).filter(|c| *c != OBJECT).map(|c| if c == HARD { '\n' } else { c }).collect();
            let more = self.code && !page;
            match self.document.paragraphs.last_mut().filter(|last| more && last.within == within) {
                Some(last) => { last.rich.text.push('\n'); last.rich.text.push_str(&line); let len = last.rich.text.len() as u32; last.rich.runs = alloc::vec![Run { len, look: Look::default() }]; self.coded = true; }
                None => self.document.paragraphs.push(Paragraph { kind, rich: Rich::plain(&line), within, page: page.into(), face, ..Paragraph::default() }),
            }
            (self.code, self.page) = (!dress.apart && ends.is_none(), ends);
            return Ok(());
        }
        self.code = false;
        if dress.quote && kind == Kind::Body {
            // Quoted paragraphs side by side are of one quote.
            let last = self.document.paragraphs.last().and_then(|last| match last.within.last() { Some(Frame::Quote(id)) if last.within.len() == within.len() + 1 && shared(&last.within, &within) == within.len() => Some(*id), _ => None });
            let id = last.unwrap_or_else(|| self.document.number());
            within.push(Frame::Quote(id));
        }
        self.document.paragraphs.push(Paragraph { kind, rich, within, align, page: page.into(), face, end, ..Paragraph::default() });
        self.page = ends;
        Ok(())
    }

    // The lists a paragraph stands in: by the list it says it is of, or by how far its words stand from the margin.
    fn listed(&mut self, dress: &Dress, kind: Kind, within: &mut Vec<Frame>) {
        if let Some((number, level)) = dress.list {
            self.numbers.next(number, level);
            let now = if dress.numbered { self.numbers.now(number, level) } else { None };
            while let Some(top) = self.lists.last() {
                let inner = if top.number == number { level > top.level } else { dress.left > top.left + NEAR || level > top.level && dress.left >= top.left - NEAR };
                if inner || (top.number, top.level, top.next) == (number, level, now) { break; }
                self.lists.pop();
            }
            let item = self.document.number();
            let goes = self.lists.last().is_some_and(|top| (top.number, top.level, top.next) == (number, level, now));
            let around = self.lists.len() - usize::from(goes);
            let signs = self.signs(number, level, dress.numbered, around, within);
            // Items that name another one around them, which is none of these here, are of another list.
            if goes && self.document.signs(self.lists[around].signs) != self.document.signs(signs) { self.lists.truncate(around); }
            match self.lists.get_mut(around) {
                Some(top) => (top.item, top.left, top.next) = (item, dress.left, now.map(|now| now.saturating_add(1))),
                None => {
                    let list = self.document.number();
                    let words = self.document.signs(signs).map_or(String::new(), |signs| signs.words());
                    self.document.containers.insert(list, format!("{number} {level} {words}"));
                    self.lists.push(Open { list, item, number, level, left: dress.left, next: now.map(|now| now.saturating_add(1)), signs });
                }
            }
        } else {
            while self.lists.last().is_some_and(|top| kind == Kind::Kept || dress.counted || dress.left <= 0 || (top.left - dress.left).abs() > NEAR) { self.lists.pop(); }
        }
        within.extend(self.lists.iter().map(|open| Frame::Item(Item { list: open.list, item: open.item, from: None, loose: false, ticked: None, signs: open.signs })));
        // The number of its first item is said of the whole list.
        let depth = within.len() - self.lists.len();
        for (nth, open) in self.lists.iter().enumerate() {
            let before = self.document.paragraphs.last().and_then(|last| last.within.get(depth + nth)).and_then(|frame| match frame { Frame::Item(item) if item.list == open.list => Some(item.from), _ => None });
            let from = before.unwrap_or(open.next.map(|next| next.saturating_sub(1)));
            if let Frame::Item(item) = &mut within[depth + nth] { item.from = from; }
        }
    }

    // What the items of a level of a list begin with, which so many lists are around; `within`: what is around those.
    fn signs(&mut self, number: u32, level: usize, numbered: bool, around: usize, within: &[Frame]) -> Id {
        let Some(own) = self.numbers.level(number, level) else { return 0 };
        let depth = levels(within) + around;
        // One without a number of its own may still name those around it.
        if !numbered && !(own.form == Form::Nothing && own.text.contains('%')) { let sign = numbering::bullet(own); return self.document.signed(sign, false, depth); }
        let common = |form: Form| if own.legal && form != Form::Nothing { Form::Decimal } else { form };
        let written = |level: usize| self.numbers.level(number, level).map_or(Form::Decimal, |level| common(level.form)).write(self.numbers.now(number, level).unwrap_or(0));
        let outer = |level: usize| self.lists[..around].iter().position(|open| open.level == level && open.next.is_some_and(|next| {
            let form = self.document.signs(open.signs).map_or(Form::Decimal, |signs| signs.form);
            form.write(next.saturating_sub(1)) == written(level)
        })).map(|nth| levels(within) + nth);
        let signs = signs::taken(&own.text, level, common(own.form), written, outer);
        self.document.signed(signs, numbered, depth)
    }

    // --- Tables ---

    fn table(&mut self, tag: Tag<'a>, deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        let begins = self.xml.start;
        let id = self.document.number();
        let depth = self.within.len();
        self.lists.clear();
        self.code = false;
        let first = self.document.paragraphs.len();
        let mut rows = Rows { id, heads: true, ..Rows::default() };
        if !tag.empty { self.rows(tag.name, &mut rows, deep + 1)?; }
        self.lists.clear();
        self.code = false;
        if self.document.paragraphs.len() == first { let raw = &self.text[begins..self.xml.at()]; self.alone("table", String::new(), raw.into()); return Ok(()); }
        // What its cells say of their widths, once for all that say the same of the same columns.
        let mut met: BTreeSet<(u16, u16, Id)> = BTreeSet::new();
        let mut count = 0;
        for p in &self.document.paragraphs[first..] { if let Some(Frame::Cell(cell)) = p.within.get(depth) { count = (cell.column + cell.across).max(count); met.insert((cell.column, cell.across, cell.face)); } }
        let cells: Vec<(u16, u16, &str)> = met.iter().map(|&(column, across, face)| (column, across, match self.document.get(face) { Some(Thing::Style(both)) => both.split_once('\0').map_or("", |(_, own)| own), _ => "" })).collect();
        let top = !self.within.iter().any(|frame| matches!(frame, Frame::Cell(_)));
        let own = spread::read(&rows.own, &rows.grid, &cells, usize::from(count), self.around.out && top);
        self.document.containers.insert(id, format!("{}\0{}\0{}", rows.own, rows.grid, attributes::written(&Attributes::of_table(&own))));
        let own = self.document.spreads(own);
        let mut whole = self.document.paragraphs.split_off(first);
        for paragraph in &mut whole { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.spread = own; } }
        for paragraph in &mut whole { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { if let Some(down) = rows.down.get(&(cell.row, cell.column)) { cell.down = *down; } } }
        let mut whole = crate::tables::filled(whole, depth);
        self.looking(&mut whole, depth, &rows);
        narrowed(&mut whole, depth);
        self.document.paragraphs.extend(whole);
        Ok(())
    }

    // How the cells of a table look by all that is said of them.
    fn looking(&mut self, whole: &mut [Paragraph], depth: usize, rows: &Rows) {
        // Rows and columns before the first cells are not there.
        let (row, column) = rows.feet.keys().fold((u32::MAX, u16::MAX), |(row, column), own| (row.min(own.0), column.min(own.1)));
        let cells = crate::walls::cells(whole, 0..whole.len(), depth);
        let own = |face: Id| match self.document.get(face) { Some(Thing::Style(both)) => both.split_once('\0').unwrap_or_default(), _ => ("", "") };
        let mut said: BTreeMap<u32, &str> = BTreeMap::new();
        for (cell, _) in &cells { if cell.face != 0 { said.entry(cell.row).or_insert(own(cell.face).0); } }
        let all: Vec<One> = cells.iter().map(|(cell, _)| {
            let foot = cell.row.checked_add(row).zip(cell.column.checked_add(column)).and_then(|at| rows.feet.get(&at));
            One { cell: *cell, row: said.get(&cell.row).copied().unwrap_or(""), own: own(cell.face).1, foot: foot.filter(|foot| !foot.is_empty()).map_or("", |foot| inside(&self.text[foot.clone()])), there: foot.is_some() }
        }).collect();
        let walls = given(&self.around.styles, &rows.own, &all);
        for ((_, range), walls) in cells.into_iter().zip(walls) {
            let id = self.walls.id(&mut self.document, walls);
            for paragraph in &mut whole[range] { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.walls = id; } }
        }
    }

    fn rows(&mut self, name: &'a [u8], rows: &mut Rows, deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        loop {
            match self.next()? {
                Event::Start(tag) => match tag.name {
                    b"w:tr" => self.row(tag, rows, deep + 1)?,
                    b"w:tblPr" => { let bytes = self.skip(tag)?; rows.own = inside(&self.text[bytes]).into(); }
                    b"w:tblGrid" => { let bytes = self.skip(tag)?; rows.grid = inside(&self.text[bytes]).into(); }
                    b"w:sdt" | b"w:customXml" if !tag.empty => { self.fragile("controls around rows and cells"); self.inner(tag, rows, None, deep + 1)?; }
                    b"w:proofErr" => { self.skip(tag)?; }
                    _ => { self.fragile("something else in a table"); self.skip(tag)?; }
                },
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                _ => {}
            }
        }
    }
    // Rows, or the cells of a row, in an element of their own.
    fn inner(&mut self, tag: Tag<'a>, rows: &mut Rows, row: Option<(&str, bool)>, deep: usize) -> Done {
        if deep > DEEP { return Err("the file is nested too deep"); }
        loop {
            match self.next()? {
                Event::Start(inner) if inner.name == b"w:sdtContent" => { if !inner.empty { match row { Some((own, head)) => self.cells(inner.name, rows, own, head, deep + 1)?, None => self.rows(inner.name, rows, deep + 1)? } } }
                Event::Start(inner) if tag.name == b"w:customXml" && inner.name == b"w:tr" => self.row(inner, rows, deep + 1)?,
                Event::Start(inner) if tag.name == b"w:customXml" && inner.name == b"w:tc" => { let (own, head) = row.unwrap_or_default(); self.cell(inner, rows, own, head, deep + 1)?; }
                Event::Start(inner) => { self.skip(inner)?; }
                Event::End(end) => return if end == tag.name { Ok(()) } else { Err(DAMAGED) },
                _ => {}
            }
        }
    }

    fn row(&mut self, tag: Tag<'a>, rows: &mut Rows, deep: usize) -> Done {
        rows.column = 0;
        if !tag.empty { self.cells(tag.name, rows, "", false, deep)?; }
        rows.row += 1;
        // A cell that nothing goes on with below ends here.
        let row = rows.row;
        rows.above.retain(|_, (_, until, _)| *until == row);
        Ok(())
    }
    fn cells(&mut self, name: &'a [u8], rows: &mut Rows, own: &str, head: bool, deep: usize) -> Done {
        let (mut own, mut head) = (String::from(own), head);
        loop {
            match self.next()? {
                Event::Start(tag) => match tag.name {
                    b"w:tc" => self.cell(tag, rows, &own, head, deep + 1)?,
                    b"w:trPr" => {
                        let bytes = self.skip(tag)?;
                        let mut kept = String::new();
                        let mut is = false;
                        for (name, whole) in children(inside(&self.text[bytes])) {
                            let Some(tag) = first(whole) else { continue };
                            match name {
                                "w:tblHeader" => is = super::styles::on(&tag),
                                "w:gridBefore" => { rows.column = number(&tag, "val").unwrap_or(0usize).min(1000); if rows.column > 0 { self.fragile("rows that are shorter than their table"); } }
                                "w:gridAfter" => if number(&tag, "val").unwrap_or(0usize) > 0 { self.fragile("rows that are shorter than their table"); },
                                "w:wBefore" | "w:wAfter" => {}
                                _ => kept.push_str(whole),
                            }
                        }
                        rows.heads &= is;
                        head = rows.heads;
                        if !kept.is_empty() { own.push_str(&format!("<w:trPr>{kept}</w:trPr>")); }
                    }
                    b"w:tblPrEx" => { let bytes = self.skip(tag)?; own.push_str(&self.text[bytes]); }
                    b"w:sdt" | b"w:customXml" if !tag.empty => { self.fragile("controls around rows and cells"); self.inner(tag, rows, Some((&own, head)), deep + 1)?; }
                    b"w:proofErr" => { self.skip(tag)?; }
                    _ => { self.fragile("something else in a table"); self.skip(tag)?; }
                },
                Event::End(end) => { if !head { rows.heads = false; } return if end == name { Ok(()) } else { Err(DAMAGED) }; }
                _ => {}
            }
        }
    }

    fn cell(&mut self, tag: Tag<'a>, rows: &mut Rows, own: &str, head: bool, deep: usize) -> Done {
        rows.cells += 1;
        if rows.cells > CELLS { return Err("the file has too large a table"); }
        let (mut across, mut merged, mut kept, mut said_of) = (1usize, None, String::new(), 0..0);
        let begins = self.xml.at();
        // What is said of it comes first.
        if !tag.empty {
            let mut ahead = Xml::within(self.text.as_bytes(), begins, self.end);
            if let Some(Event::Start(tag)) = core::iter::from_fn(|| ahead.next()).find(|event| !matches!(event, Event::Text(_))) {
                if tag.name == b"w:tcPr" && !tag.empty {
                    let from = ahead.start;
                    past(&mut ahead, b"w:tcPr");
                    said_of = from..ahead.at();
                    for (name, whole) in children(inside(&self.text[from..ahead.at()])) {
                        let Some(tag) = first(whole) else { continue };
                        match name { "w:gridSpan" => across = number(&tag, "val").unwrap_or(1usize).clamp(1, 1000), "w:vMerge" => merged = Some(said(&tag, "val") == Some("restart")), "w:hMerge" => self.fragile("cells joined in the old way"), _ => kept.push_str(whole) }
                    }
                }
            }
        }
        let column = rows.column;
        rows.column += across;
        let of = |column: usize| u16::try_from(column).map_err(|_| "the file has too large a table");
        let (at, wide) = (of(column)?, of(across)?);
        let first = self.document.paragraphs.len();
        // More of the cell above.
        if let (Some(false), Some((from, until, wider))) = (merged, rows.above.get(&at).copied()) {
            if until == rows.row && wider == wide && rows.down.get(&(from, at)).copied().unwrap_or(1) < u16::MAX {
                *rows.down.entry((from, at)).or_insert(1) += 1;
                rows.feet.insert((from, at), said_of);
                rows.above.insert(at, (from, rows.row + 1, wide));
                if !tag.empty { past(&mut self.xml, b"w:tc"); if !short(&self.text[begins..self.xml.at()]).is_empty() { self.fragile("words in cells that others cover"); } }
                return Ok(());
            }
        }
        rows.feet.insert((rows.row, at), said_of);
        if merged.is_some() { rows.above.insert(at, (rows.row, rows.row + 1, wide)); } else { rows.above.remove(&at); }
        let face = if own.is_empty() && kept.is_empty() { 0 } else { let both = format!("{own}\0{kept}"); match rows.faces.get(&both) { Some(&id) => id, None => { let id = self.document.thing(Thing::Style(both.clone())); rows.faces.insert(both, id); id } } };
        self.within.push(Frame::Cell(Cell { table: rows.id, row: rows.row, column: at, down: 1, across: wide, head, align: Align::Own, face, spread: 0, walls: 0 }));
        self.lists.clear();
        self.code = false;
        if !tag.empty { self.content(tag.name, deep + 1)?; }
        if self.document.paragraphs.len() == first { let within = self.within.clone(); self.document.paragraphs.push(Paragraph { within, ..Paragraph::default() }); }
        self.within.pop();
        self.lists.clear();
        self.code = false;
        Ok(())
    }

    // --- Words ---

    // How words look of which this is said, in what is around them; and whether they are hidden.
    fn looked(&mut self, raw: &str, pen: &Pen) -> (Look, bool) {
        let key = (String::from(raw), pen.wraps.clone());
        let (face, words, hidden) = match self.looks.get(&key) {
            Some(known) => known.clone(),
            None => {
                let (words, hidden) = self.around.styles.look(raw);
                let face = if raw.is_empty() && pen.wraps.is_empty() { 0 } else { self.document.thing(Thing::Style(format!("{raw}{}", pen.wraps))) };
                self.looks.insert(key, (face, words.clone(), hidden));
                (face, words, hidden)
            }
        };
        self.strange |= words.odd;
        let link = if pen.link != 0 { pen.link } else { self.linked.last().map_or(0, |(_, id)| *id) };
        (Look { marks: cased(words.says.on), colour: words.says.colour.flatten(), behind: words.says.behind.flatten(), font: words.says.font, size: words.says.size, apart: words.says.apart, link, object: 0, face, said: 0, change: pen.change }, hidden)
    }
    // Where something leads to is said by the part it is in.
    fn led(&mut self, object: Id, file: &str) { if self.part != 0 && file.contains(" r:") { self.document.originals.insert(object, format!("{}", self.part)); } }
    // Something kept that stands among runs.
    fn object(&mut self, what: &str, words: String, file: &str, stands: Stands, pen: &Pen) {
        let undone = if self.document.gone(pen.change) { undeleted(file) } else { String::new() };
        let file = if undone.is_empty() { file } else { &undone };
        let object = self.document.thing(Thing::Kept(Kept { what: what.into(), words, file: file.into(), stands, drawn: None }));
        self.led(object, file);
        let (look, _) = self.looked("", pen);
        self.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, link: look.link, face: look.face, change: look.change, ..Look::default() });
    }
    fn push(&mut self, text: &str, look: Look) {
        if let Some((sign, gap)) = &mut self.sign {
            // What parts a note's sign from its words is no word.
            if gap.is_none() && !sign.is_empty() && look.object == 0 {
                let parted = text.strip_prefix([' ', '\t']);
                *gap = Some(text[..text.len() - parted.map_or(text.len(), str::len)].into());
                if let Some(rest) = parted { self.rich.push(rest, look); return; }
            }
            if gap.is_none() { *gap = Some(String::new()); }
        }
        self.rich.push(text, look);
    }

    // An element among the runs of a paragraph.
    fn word(&mut self, tag: Tag<'a>, pen: &Pen, deep: usize) -> Done {
        if deep > 2 * DEEP { return Err("the file is nested too deep"); }
        let from = self.xml.start;
        match tag.name {
            b"w:r" => return if tag.empty { Ok(()) } else { self.run(pen) },
            b"w:hyperlink" => {
                if tag.empty { return Ok(()); }
                let relation = said(&tag, "id").and_then(|id| self.relation(id));
                let mut to = relation.map_or(String::new(), |relation| relation.to.clone());
                let anchor = owned(&tag, "anchor");
                if !anchor.is_empty() || to.is_empty() && said(&tag, "anchor").is_some() { to = format!("{to}#{anchor}"); }
                let link = self.document.thing(Thing::Link { to, title: owned(&tag, "tooltip") });
                self.document.originals.insert(link, self.text[from..self.xml.at()].into());
                return self.words(tag.name, &Pen { link, ..pen.clone() }, deep + 1);
            }
            name if !tag.empty && done(name).is_some() => {
                let (came, moved) = done(name).unwrap_or_default();
                let hand = hand(&owned(&tag, "author"), &owned(&tag, "date"), moved);
                let mut change = self.document.change(pen.change).cloned().unwrap_or_default();
                *if came { &mut change.came } else { &mut change.gone } = Some(hand);
                let change = self.changes.id(&mut self.document, change);
                let before = self.rich.text.len();
                self.words(name, &Pen { change, ..pen.clone() }, deep + 1)?;
                // One without words in it is a place.
                if self.rich.text.len() == before { let raw = &self.text[from..self.xml.at()]; self.object("place", String::new(), raw, Stands::Mark, pen); }
                return Ok(());
            }
            name if wrap(name) => {
                if tag.empty { return Ok(()); }
                // What is said of it is of its beginning.
                let mut ahead = Xml::within(self.text.as_bytes(), self.xml.at(), self.end);
                if let Some(Event::Start(own)) = core::iter::from_fn(|| ahead.next()).find(|event| !matches!(event, Event::Text(_))) { if matches!(own.name, b"w:smartTagPr" | b"w:customXmlPr") { self.next()?; while self.xml.start != ahead.start { self.next()?; } self.skip(own)?; } }
                let wraps = format!("{}\0{}", pen.wraps, &self.text[from..self.xml.at()]);
                let before = self.rich.text.len();
                self.words(name, &Pen { wraps, ..pen.clone() }, deep + 1)?;
                // One without words in it is a place.
                if self.rich.text.len() == before { let raw = &self.text[from..self.xml.at()]; self.object("place", String::new(), raw, Stands::Mark, pen); }
                return Ok(());
            }
            b"w:fldSimple" if !tag.empty && owned(&tag, "instr").trim_start().to_ascii_uppercase().starts_with("HYPERLINK") => {
                let link = self.address(&owned(&tag, "instr"));
                return self.words(tag.name, &Pen { link, ..pen.clone() }, deep + 1);
            }
            b"w:fldSimple" if fields::count(&owned(&tag, "instr")).is_some() => {
                let count = fields::count(&owned(&tag, "instr")).unwrap_or(Count::Page);
                let bytes = self.skip(tag)?;
                self.count(Thing::Count(count), &self.text[bytes], "", pen);
                return Ok(());
            }
            b"w:fldSimple" if !tag.empty && self.nth(&owned(&tag, "instr")).is_some() => {
                let Some(nth) = self.nth(&owned(&tag, "instr")) else { return Ok(()) };
                let bytes = self.skip(tag)?;
                self.count(nth, &self.text[bytes], "", pen);
                return Ok(());
            }
            b"w:fldSimple" if !tag.empty => {
                let says = owned(&tag, "instr");
                let bytes = self.skip(tag)?;
                let raw = &self.text[bytes];
                match self.refers(&says, inside(raw)) {
                    Some(one) => self.refer(one, raw, "", pen),
                    None => { let words = plain(raw, usize::MAX); let stands = if words.is_empty() { Stands::Mark } else { Stands::Words }; self.object("field", words, raw, stands, pen); }
                }
                return Ok(());
            }
            b"w:proofErr" => { self.skip(tag)?; return Ok(()); }
            name if comments(name) && !self.around.comments.contains(&owned(&tag, "id")) => { self.skip(tag)?; return Ok(()); }
            // It stands in no run, where Word would not put it.
            b"w:br" if matches!(said(&tag, "type"), None | Some("textWrapping")) => { self.skip(tag)?; let (look, _) = self.looked("", pen); self.push(HARD.encode_utf8(&mut [0; 4]), look); return Ok(()); }
            b"w:sdt" => {
                let whole = self.skip(tag)?;
                let raw = &self.text[whole.clone()];
                let begins = opening(raw).filter(|&to| self.around.seen || !["<w:date", "<w:dropDownList", "<w:comboBox", "checkbox", "<w:citation", "<w:bibliography", "<w:dataBinding", "<w:showingPlcHdr", "<w:docPartList", "<w:docPartObj", "<w:picture"].iter().any(|one| raw[..to].contains(one)));
                let words = plain(raw, usize::MAX);
                let Some(to) = begins.filter(|_| !words.is_empty()) else { let stands = if words.is_empty() { Stands::Mark } else { Stands::Words }; self.object("control", words, raw, stands, pen); return Ok(()); };
                self.jump(from + to);
                self.words(b"w:sdtContent", &Pen { wraps: format!("{}\0{}", pen.wraps, &raw[..to]), ..pen.clone() }, deep + 1)?;
                self.jump(whole.end);
                return Ok(());
            }
            _ => {}
        }
        let name = tag.name;
        let bytes = self.skip(tag)?;
        let raw = &self.text[bytes];
        let (what, stands) = match name {
            b"w:del" | b"w:moveFrom" => ("change", Stands::Mark),
            b"w:bookmarkStart" | b"w:bookmarkEnd" | b"w:permStart" | b"w:permEnd" => ("place", Stands::Mark),
            _ if comments(name) => (COMMENT, Stands::Mark),
            _ if mark(name) => ("change", Stands::Mark),
            b"w:fldSimple" => ("field", Stands::Words),
            _ if name.starts_with(b"m:") => ("formula", Stands::Object),
            _ => ("something else", Stands::Object),
        };
        let words = if stands == Stands::Words { plain(raw, usize::MAX) } else { short(raw) };
        let stands = if stands == Stands::Words && words.is_empty() { Stands::Mark } else { stands };
        self.object(what, words, raw, stands, pen);
        Ok(())
    }
    fn words(&mut self, name: &'a [u8], pen: &Pen, deep: usize) -> Done {
        loop {
            match self.next()? {
                Event::Start(tag) if tag.name.ends_with(b"Pr") => { self.skip(tag)?; }
                Event::Start(tag) => self.word(tag, pen, deep)?,
                Event::End(end) => return if end == name { Ok(()) } else { Err(DAMAGED) },
                _ => {}
            }
        }
    }
    fn relation(&self, id: &str) -> Option<&'a Relation> { self.around.relations[self.part].get(id) }

    /// The link a field says it is: `HYPERLINK "address" \l "place" \o "title"`.
    fn address(&mut self, says: &str) -> Id {
        let (mut parts, mut rest) = (Vec::new(), says.trim());
        while !rest.is_empty() {
            let (part, after) = match rest.strip_prefix('"') { Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")), None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")) };
            parts.push(String::from(part));
            rest = after.trim_start();
        }
        let (mut to, mut title, mut at) = (String::new(), String::new(), 1);
        while let Some(part) = parts.get(at) {
            let next = || parts.get(at + 1).cloned().unwrap_or_default();
            match part.as_str() { "\\l" => { to = format!("{to}#{}", next()); at += 1; } "\\o" => { title = next(); at += 1; } "\\t" => at += 1, part if part.starts_with('\\') => {} part => if to.is_empty() { to = part.replace("\\\\", "\\"); } }
            at += 1;
        }
        self.document.thing(Thing::Link { to, title })
    }

    // The runs of a paragraph, each until its end.
    fn run(&mut self, pen: &Pen) -> Done {
        let (strange, begins) = (self.strange, self.rich.text.len());
        let mut raw = "";
        let (mut look, mut hidden) = self.looked("", pen);
        loop {
            let tag = match self.next()? { Event::Start(tag) => tag, Event::End(b"w:r") => return Ok(()), Event::End(_) => return Err(DAMAGED), _ => continue };
            let from = self.xml.start;
            match tag.name {
                b"w:rPr" => { let bytes = self.skip(tag)?; raw = inside(&self.text[bytes]); (look, hidden) = self.looked(raw, pen); continue; }
                b"w:lastRenderedPageBreak" | b"w:annotationRef" | b"w:separator" | b"w:continuationSeparator" => { self.skip(tag)?; continue; }
                b"w:fldChar" => {
                    let kind = owned(&tag, "fldCharType");
                    self.skip(tag)?;
                    let place = self.field(from, &kind, pen, look)?;
                    if let Some(place) = place { self.jump(place.at.end); raw = &self.text[place.face.clone()]; (look, hidden) = self.looked(raw, pen); } else { (look, _) = self.looked(raw, pen); }
                    continue;
                }
                b"w:footnoteRef" | b"w:endnoteRef" => {
                    self.skip(tag)?;
                    let own = format!("<w:r>{}{}</w:r>", if raw.is_empty() { String::new() } else { format!("<w:rPr>{raw}</w:rPr>") }, &self.text[from..self.xml.at()]);
                    let begins = self.rich.text.is_empty();
                    match &mut self.sign { Some((sign, None)) if begins && sign.is_empty() => *sign = own, _ => self.fragile("signs of a note elsewhere than at its beginning") }
                    continue;
                }
                _ => {}
            }
            // What is not seen is not shown as if it were.
            if hidden && !matches!(tag.name, b"w:commentReference" | b"w:footnoteReference" | b"w:endnoteReference") {
                let instruction = tag.name == b"w:instrText";
                let bytes = self.skip(tag)?;
                let raw = &self.text[bytes];
                self.kept(if instruction { "field" } else { "hidden words" }, short(raw), raw, Stands::Mark, look);
                continue;
            }
            match tag.name {
                b"w:t" | b"w:delText" if tag.name == b"w:t" || self.document.gone(look.change) => {
                    let name = tag.name;
                    let kept = self.spaces || said(&tag, "space") == Some("preserve");
                    let mut text = String::new();
                    if !tag.empty { loop { match self.next()? { Event::Text(part) => unescape(core::str::from_utf8(part).map_err(|_| DAMAGED)?, &mut text), Event::Data(part) => text.push_str(core::str::from_utf8(part).map_err(|_| DAMAGED)?), Event::End(end) if end == name => break, _ => return Err(DAMAGED) } } }
                    let text: String = if kept { &text[..] } else { text.trim_matches([' ', '\t', '\n', '\r']) }.chars().filter(|c| *c != '\r').map(|c| match c { '\n' => ' ', OBJECT => '\u{FFFD}', c => c }).collect();
                    self.push(&text, look);
                }
                b"w:tab" => { self.skip(tag)?; self.push("\t", look); }
                b"w:cr" => { self.skip(tag)?; self.push(HARD.encode_utf8(&mut [0; 4]), look); }
                b"w:noBreakHyphen" => { self.skip(tag)?; self.push("\u{2011}", look); }
                b"w:softHyphen" => { self.skip(tag)?; self.push("\u{AD}", look); }
                b"w:br" => {
                    let kind = owned(&tag, "type");
                    let bytes = self.skip(tag)?;
                    let raw = &self.text[bytes];
                    // Where there is one column the next one is on the next page.
                    match kind.as_str() { "column" if !self.columns => self.kept("page break", String::new(), raw, Stands::Object, look), "page" => self.kept("page break", String::new(), raw, Stands::Object, look), "column" => self.kept("column break", String::new(), raw, Stands::Object, look), _ => self.push(HARD.encode_utf8(&mut [0; 4]), look) }
                }
                b"w:footnoteReference" | b"w:endnoteReference" => {
                    let (part, name) = (1 + usize::from(tag.name == b"w:endnoteReference"), owned(&tag, "id"));
                    let bytes = self.skip(tag)?;
                    self.reference(part, name, bytes, look);
                }
                b"w:sym" => {
                    let words = pictured(said(&tag, "font").unwrap_or(""), said(&tag, "char").and_then(|code| u32::from_str_radix(code, 16).ok()).unwrap_or(0));
                    let bytes = self.skip(tag)?;
                    let raw = &self.text[bytes];
                    self.kept("sign", String::from(words), raw, Stands::Words, look);
                }
                b"w:commentReference" => {
                    let known = self.around.comments.contains(&owned(&tag, "id"));
                    let bytes = self.skip(tag)?;
                    if known { let raw = &self.text[bytes]; self.kept(COMMENT, String::new(), raw, Stands::Mark, look); }
                }
                b"w:drawing" | b"w:pict" | b"w:object" | b"mc:AlternateContent" => {
                    // How far down an object stands is seen, and it has no letters that could look otherwise.
                    if tag.name == b"w:object" && self.rich.text.len() == begins { self.strange = strange; }
                    let bytes = self.skip(tag)?;
                    let raw = &self.text[bytes];
                    let image = image(raw, &self.around.relations[self.part]);
                    if let Some(image) = image {
                        let object = self.document.thing(image);
                        self.document.originals.insert(object, raw.into());
                        self.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..look });
                        continue;
                    }
                    if let Some(words) = boxes::words(raw).filter(|_| self.part == 0 && crate::boxes::allowed(&self.within)) {
                        let object = self.document.thing(Thing::Box(Boxed::named(format!("box-{}", self.boxes.len() + 1))));
                        self.document.originals.insert(object, raw.into());
                        self.boxes.push((object, self.xml.at() - raw.len() + words.start));
                        self.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..look });
                        continue;
                    }
                    self.kept(shape(raw), short(raw), raw, Stands::Object, look);
                }
                b"w:ruby" => {
                    let bytes = self.skip(tag)?;
                    let raw = &self.text[bytes];
                    let base = raw.find("<w:rubyBase").map_or("", |at| &raw[at..]);
                    self.kept("words with their reading", plain(base, usize::MAX), raw, Stands::Words, look);
                }
                name => {
                    let what = match name { b"w:delInstrText" if self.document.gone(look.change) => "field", b"w:instrText" | b"w:pgNum" | b"w:dayShort" | b"w:dayLong" | b"w:monthShort" | b"w:monthLong" | b"w:yearShort" | b"w:yearLong" => "field", b"w:delText" | b"w:delInstrText" => "change", b"w:ptab" => "tab", _ => "something else" };
                    let bytes = self.skip(tag)?;
                    let raw = &self.text[bytes];
                    self.kept(what, String::new(), raw, Stands::Mark, look);
                }
            }
        }
    }
    // Something kept that stands in a run.
    fn kept(&mut self, what: &str, words: String, file: &str, stands: Stands, look: Look) {
        let stands = if stands == Stands::Words && words.is_empty() { Stands::Mark } else { stands };
        let undone = if self.document.gone(look.change) { undeleted(file) } else { String::new() };
        let file = if undone.is_empty() { file } else { &undone };
        let object = self.document.thing(Thing::Kept(Kept { what: what.into(), words, file: file.into(), stands, drawn: None }));
        self.led(object, file);
        self.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..look });
    }

    // A field begins, gives, or ends in a run; the place after which reading goes on, if it does elsewhere.
    fn field(&mut self, at: usize, kind: &str, pen: &Pen, look: Look) -> Done<Option<Place>> {
        let raw = |reader: &Self| -> &'a str { &reader.text[at..reader.xml.at()] };
        if kind == "end" && self.linked.last().is_some_and(|(end, _)| *end == at) { self.linked.pop(); return Ok(None); }
        let Some(field) = self.fields.all.get(&at).filter(|_| kind == "begin") else { let file = raw(self); self.kept("field", String::new(), file, Stands::Mark, look); return Ok(None); };
        let (begins, gives, ends) = (field.begins.clone(), field.gives.clone(), field.ends.clone());
        let link = field.name().eq_ignore_ascii_case("HYPERLINK");
        match (gives, ends) {
            (Some(gives), Some(ends)) if link && field.whole() => {
                let says = field.says.clone();
                let id = self.address(&says);
                self.linked.push((ends.at.start, id));
                Ok(Some(gives))
            }
            // What it gives is shown as it stands there.
            (Some(gives), _) if field.given() && (field.rich || !field.whole()) => { let file = stretch(self.text, &begins, &gives); self.object("field", String::new(), &file, Stands::Mark, pen); Ok(Some(gives)) }
            (gives, Some(ends)) if field.whole() && fields::count(&field.says).is_some() => {
                let count = fields::count(&field.says).unwrap_or(Count::Page);
                self.count(Thing::Count(count), gives.map_or("", |gives| &self.text[gives.at.end..ends.at.start]), &self.text[begins.face.clone()], pen);
                Ok(Some(ends))
            }
            (Some(gives), Some(ends)) if field.whole() && self.nth(&field.says).is_some() => {
                let Some(nth) = self.nth(&field.says) else { return Ok(None) };
                self.count(nth, &self.text[gives.at.end..ends.at.start], &self.text[begins.face.clone()], pen);
                Ok(Some(ends))
            }
            (Some(gives), Some(ends)) if field.whole() && self.refers(&field.says, &self.text[gives.at.end..ends.at.start]).is_some() => {
                let given = &self.text[gives.at.end..ends.at.start];
                let Some(one) = self.refers(&field.says, given) else { return Ok(None) };
                self.refer(one, given, &self.text[begins.face.clone()], pen);
                Ok(Some(ends))
            }
            (gives, Some(ends)) if field.whole() => {
                let file = stretch(self.text, &begins, &ends);
                let words = gives.map_or(String::new(), |gives| { let given = &self.text[gives.at.end..ends.at.start]; if self.document.gone(pen.change) { plain(&undeleted(given), usize::MAX) } else { plain(given, usize::MAX) } });
                let stands = if words.is_empty() { Stands::Mark } else { Stands::Words };
                self.object("field", words, &file, stands, pen);
                Ok(Some(ends))
            }
            _ => { let file = raw(self); self.kept("field", String::new(), file, Stands::Mark, look); Ok(None) }
        }
    }

    // The number that a field gives, if its series is counted.
    fn nth(&self, says: &str) -> Option<Thing> { captions::series(says).filter(|(name, usual)| *usual && self.part == 0 && self.series.contains(&name.to_lowercase())).map(|(of, _)| Thing::Nth { of, is: 0 }) }
    // The number of the page, or how many there are, or that of a caption: it looks as what the field gives does, or as the field does.
    fn count(&mut self, count: Thing, given: &'a str, own: &str, pen: &Pen) -> Id {
        let face = find(given, "w:r").map(|run| find(&given[run.whole.clone()], "w:rPr").map_or("", |face| &given[run.whole.start..][face.inside]));
        let (look, _) = self.looked(face.unwrap_or(own), pen);
        let object = self.document.thing(count);
        self.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, ..look });
        object
    }
    // The reference that a field is, if it is one here; `given`: the words it has.
    fn refers(&self, says: &str, given: &str) -> Option<Field> {
        let (to, by) = refers::form(says)?;
        let one = Field { to, by, says: says.into(), words: refers::words(given)? };
        self.around.refers.as_ref().is_none_or(|known| known.contains(&(one.to.clone(), one.by))).then_some(one)
    }
    fn refer(&mut self, one: Field, given: &'a str, own: &str, pen: &Pen) {
        let kept = one.kept();
        let object = self.count(one.thing(), given, own, pen);
        self.document.originals.insert(object, kept);
    }

    // The sign of a note.
    fn reference(&mut self, part: usize, name: String, bytes: Range<usize>, look: Look) {
        let raw = &self.text[bytes];
        // One that is not there, that was met already, or that stands in a note.
        if self.part != 0 || !self.there[part - 1].contains_key(name.as_str()) || !self.met.insert((part, name.clone())) { self.kept("note", String::new(), raw, Stands::Object, look); return; }
        let object = self.document.thing(Thing::Note(format!("{}", self.notes.len() + 1)));
        self.document.originals.insert(object, format!("{raw}\0{part}\0{name}"));
        self.notes.push((part, name, object));
        // It is raised without that being said of it.
        self.push(OBJECT.encode_utf8(&mut [0; 4]), Look { object, marks: look.marks & !RAISED, ..look });
    }
}

/// A table that is being read: what is said of it and of its columns, where the next cell stands, the cells above that may go
/// on, by their columns: from which row, until which one, and how wide; and how far down they reach.
#[derive(Default)]
struct Rows { id: Id, own: String, grid: String, row: u32, column: usize, heads: bool, cells: usize, above: BTreeMap<u16, (u32, u32, u16)>, down: BTreeMap<(u32, u16), u16>, faces: BTreeMap<String, Id>, /** The cells there are, each with what is said of it in the last row it takes. */ feet: BTreeMap<(u32, u16), Range<usize>> }

/// The notes of a part by their names there, without those that only draw lines.
pub fn noted(text: &str, part: Range<usize>) -> BTreeMap<&str, Range<usize>> {
    let (mut all, mut reader) = (BTreeMap::new(), Xml::within(text.as_bytes(), part.start, part.end));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if !matches!(tag.name, b"w:footnote" | b"w:endnote") { continue; }
        let from = reader.start;
        if !tag.empty { past(&mut reader, tag.name); }
        if !matches!(said(&tag, "type"), None | Some("normal")) { continue; }
        if let Some(name) = said(&tag, "id") { all.entry(name).or_insert(from..reader.at()); }
    }
    all
}

/// Where the contents of a control begin.
pub fn opening(raw: &str) -> Option<usize> {
    let mut reader = Xml::new(raw.as_bytes());
    let Some(Event::Start(whole)) = reader.next() else { return None };
    if whole.empty { return None; }
    if whole.name == b"w:customXml" {
        let from = reader.at();
        return Some(match reader.next() { Some(Event::Start(tag)) if tag.name == b"w:customXmlPr" => { if !tag.empty { past(&mut reader, tag.name); } reader.at() } _ => from });
    }
    loop {
        match reader.next()? { Event::Start(tag) if tag.name == b"w:sdtContent" => return if tag.empty { None } else { Some(reader.at()) }, Event::Start(tag) => if !tag.empty { past(&mut reader, tag.name); }, _ => {} }
    }
}
/// What a control is called.
fn title(raw: &str) -> String { ["w:alias", "w:tag"].iter().find_map(|name| crate::office::xml::find(raw, name)).and_then(|found| first(&raw[found.tag])).map_or(String::new(), |tag| owned(&tag, "val")) }

/// The picture something drawn is, if there is nothing else in it.
pub fn image(raw: &str, relations: &Relations) -> Option<Thing> {
    let (mut from, mut words, mut title, mut pictures, mut placed, mut reader) = (None, String::new(), String::new(), 0, false, Xml::new(raw.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        let related = |name: &str| relations.get(said(&tag, name)?).map(|relation| relation.to.clone());
        match tag.name {
            // Before its name it is said where it stands, which can be told in two ways.
            b"wp:anchor" => placed = true,
            b"mc:AlternateContent" if placed => {}
            // One that is not to be shown is none of the document's own.
            b"wp:docPr" if boxes::yes(said(&tag, "hidden")) => return None,
            b"v:shape" | b"v:rect" if super::figures::unseen(&owned(&tag, "style")) => return None,
            b"wp:docPr" => { placed = false; (words, title) = (owned(&tag, "descr"), owned(&tag, "title")); }
            b"pic:pic" => pictures += 1,
            b"a:blip" => from = from.or_else(|| related("embed")).or_else(|| related("link")),
            b"v:shape" | b"v:rect" => { words = owned(&tag, "alt"); }
            b"v:imagedata" => { pictures += 1; from = from.or_else(|| related("id")); }
            name if name.starts_with(b"wps:") || name.starts_with(b"wpg:") || name.starts_with(b"wpc:") || name.starts_with(b"c:") || name.starts_with(b"dgm:") || name.starts_with(b"o:OLE") || matches!(name, b"w:txbxContent" | b"mc:AlternateContent" | b"v:textbox" | b"v:group") => return None,
            _ => {}
        }
    }
    // A title alone is the words of a picture.
    if words.is_empty() { core::mem::swap(&mut words, &mut title); }
    let clean = |text: String| text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    from.filter(|from| pictures == 1 && !from.is_empty()).map(|from| Thing::Image { from, words: clean(words), title: clean(title), width: 0, site: None, pose: Pose::default() })
}

/// What something drawn says of itself.
pub fn shown(raw: &str, paper: &Paper) -> Said {
    let (sides, pose) = (stated(raw), posed(raw));
    Said { wide: Some(sides.0).filter(|wide| *wide > 0.0).map(Wide::Of), sides, site: site(raw, paper, &pose), pose }
}
/// How wide and how high it says it is, in inches, before it is turned.
pub fn stated(raw: &str) -> (f32, f32) {
    let extent = find(raw, "wp:extent").and_then(|found| { let tag = first(&raw[found.tag])?; let side = |name: &str| said(&tag, name)?.parse::<u64>().ok().map(|side| side as f32 / EMUS); Some((side("cx")?, side("cy").unwrap_or(0.0))) });
    extent.or_else(|| Some(sides(&styled(raw)?.1))).unwrap_or_default()
}
/// How a picture is cut, mirrored and turned; how high it is for its width its dots tell.
pub fn posed(raw: &str) -> Pose {
    let mut pose = Pose::default();
    let on = |value: Option<&str>| matches!(value, Some("1" | "true" | "on"));
    let (mut mirrored, mut turn) = ([false; 2], 0.0);
    let cut = |sides: [Option<f32>; 4]| Pose { cut: sides.map(|side| side.map_or(0, thousandths)), ..Pose::default() }.sound().map_or([0; 4], |pose| pose.cut);
    if let Some(shape) = find(raw, "pic:spPr").map(|found| &raw[found.whole]) {
        if let Some(tag) = find(shape, "a:xfrm").and_then(|found| first(&shape[found.tag])) {
            (mirrored, turn) = ([on(said(&tag, "flipH")), on(said(&tag, "flipV"))], said(&tag, "rot").and_then(|turn| turn.parse::<f32>().ok()).unwrap_or(0.0) / 60_000.0);
        }
        // Thousandths of a hundredth, or hundredths with their sign.
        if let Some(tag) = find(raw, "a:srcRect").and_then(|found| first(&raw[found.tag])) {
            pose.cut = cut(["t", "r", "b", "l"].map(|side| { let side = said(&tag, side)?.trim(); match side.strip_suffix('%') { Some(part) => part.parse::<f32>().ok().map(|part| part / 100.0), None => side.parse::<f32>().ok().map(|part| part / 100_000.0) } }));
        }
    } else if let Some((_, style)) = styled(raw) {
        // The older way: `45`, or the 65536th parts of a degree, `2949120fd`; what is cut in such parts of a side.
        turn = told(&style, "rotation").and_then(|turn| match turn.strip_suffix("fd") { Some(parts) => parts.trim().parse::<f32>().ok().map(|parts| parts / 65_536.0), None => turn.parse().ok() }).unwrap_or(0.0);
        if let Some(flip) = told(&style, "flip") { mirrored = [flip.contains('x'), flip.contains('y')]; }
        // The turn of one that is mirrored is told the other way round.
        if mirrored[0] != mirrored[1] { turn = -turn; }
        if let Some(tag) = find(raw, "v:imagedata").and_then(|found| first(&raw[found.tag])) {
            pose.cut = cut(["croptop", "cropright", "cropbottom", "cropleft"].map(|side| { let side = said(&tag, side)?.trim(); match side.strip_suffix('f') { Some(parts) => parts.parse::<f32>().ok().map(|parts| parts / 65_536.0), None => side.parse().ok() } }));
        }
    }
    // One whose upper side is below is mirrored too, and turned half around.
    Pose { mirrored: mirrored[0] != mirrored[1], turn: turned(turn + if mirrored[1] { 180.0 } else { 0.0 }), ..pose }
}
/// How far what is turned goes over its sides, at the left and above; less than 0: it stays within them.
pub fn over(pose: &Pose, sides: (f32, f32)) -> (f32, f32) { let around = pose.around(sides); ((around.0 - sides.0) / 2.0, (around.1 - sides.1) / 2.0) }
/// Where something drawn stands; none: it is one of the words. `pose`: how it is turned: its place is that of all of it.
pub fn site(raw: &str, paper: &Paper, pose: &Pose) -> Option<Site> {
    let part = |name: &str| find(raw, name).map(|found| &raw[found.whole]);
    let says = |raw: &str, name: &str| first(raw).map(|tag| owned(&tag, name)).unwrap_or_default();
    let true_ = |value: Option<&str>| matches!(value, Some("1" | "true" | "on"));
    if let Some(anchor) = find(raw, "wp:anchor") {
        let tag = first(&raw[anchor.tag.clone()])?;
        let extent = first(part("wp:extent")?);
        let [wide, high] = ["cx", "cy"].map(|side| extent.as_ref().and_then(|tag| said(tag, side)?.parse::<u64>().ok()).map_or(0.0, |side| side as f32 / EMUS));
        let (more, (wide, high)) = (over(pose, (wide, high)), pose.around((wide, high)));
        // Where it is told in hundredths too, the length stands in a place of its own after that.
        let at = |name: &str, more: f32| {
            let (mut rest, mut told) = (raw, None);
            while let Some(found) = find(rest, name) {
                let place = &rest[found.whole.clone()];
                let inside = |name: &str| find(place, name).map(|found| String::from(place[found.inside].trim()));
                let at = match (inside("wp:align"), inside("wp:posOffset")) { (Some(side), _) => Some(match side.as_str() { "center" => At::Middle, "right" | "outside" | "bottom" => At::Last, _ => At::First }), (_, Some(at)) => Some(At::Of(at.parse::<i64>().unwrap_or(0) as f32 / EMUS - more)), _ => None };
                told = Some((says(place, "relativeFrom"), at.unwrap_or(At::First)));
                if at.is_some() { break; }
                rest = &rest[found.whole.end..];
            }
            told
        };
        let across = at("wp:positionH", more.0).map_or(Across::Left, |(of, at)| lies(match of.as_str() { "page" => From::Sheet, "leftMargin" | "insideMargin" => From::Before, "rightMargin" | "outsideMargin" => From::After, _ => From::Text }, at, wide, paper));
        let down = at("wp:positionV", more.1).map_or(Down::default(), |(of, at)| falls(match of.as_str() { "page" => Some(From::Sheet), "margin" => None, "topMargin" | "insideMargin" => Some(From::Before), "bottomMargin" | "outsideMargin" => Some(From::After), _ => Some(From::Text) }, at, high, paper));
        let wrap = match ["wp:wrapSquare", "wp:wrapTight", "wp:wrapThrough"].iter().find_map(|name| part(name)) {
            Some(wrap) => sided(&says(wrap, "wrapText"), across, wide, paper),
            None if find(raw, "wp:wrapTopAndBottom").is_some() => Wrap::Apart,
            None if true_(said(&tag, "behindDoc")) => Wrap::Behind,
            None => Wrap::Over,
        };
        return Site { across, down, wrap }.sound();
    }
    let style = styled(raw)?.1;
    stands(raw, &style, sides(&style), paper, pose)
}
/// Where something of the older way of drawing stands, so large and of this style.
pub fn stands(raw: &str, style: &str, sides: (f32, f32), paper: &Paper, pose: &Pose) -> Option<Site> {
    let part = |name: &str| find(raw, name).map(|found| &raw[found.whole]);
    if told(style, "position") != Some("absolute") { return None; }
    let (more, (wide, high)) = (over(pose, sides), pose.around(sides));
    let at = |side: &str, margin: &str, more: f32| match told(style, side) { Some("left" | "inside" | "top") => At::First, Some("center") => At::Middle, Some("right" | "outside" | "bottom") => At::Last, _ => At::Of(told(style, margin).map_or(0.0, length) - more) };
    let across = lies(match told(style, "mso-position-horizontal-relative") { Some("page") => From::Sheet, Some("left-margin-area" | "inner-margin-area") => From::Before, Some("right-margin-area" | "outer-margin-area") => From::After, _ => From::Text }, at("mso-position-horizontal", "margin-left", more.0), wide, paper);
    let down = falls(match told(style, "mso-position-vertical-relative") { Some("page") => Some(From::Sheet), Some("margin") => None, Some("top-margin-area" | "inner-margin-area") => Some(From::Before), Some("bottom-margin-area" | "outer-margin-area") => Some(From::After), _ => Some(From::Text) }, at("mso-position-vertical", "margin-top", more.1), high, paper);
    let wrap = part("w10:wrap").and_then(first);
    let wrap = match wrap.as_ref().and_then(|wrap| said(wrap, "type")) {
        Some("square" | "tight" | "through") => sided(wrap.as_ref().and_then(|wrap| said(wrap, "side")).unwrap_or(""), across, wide, paper),
        Some("topAndBottom") => Wrap::Apart,
        _ if told(style, "z-index").is_some_and(|depth| depth.starts_with('-')) => Wrap::Behind,
        _ => Wrap::Over,
    };
    Site { across, down, wrap }.sound()
}
// At which of its sides words stand; the larger one is told by where it is.
fn sided(side: &str, across: Across, wide: f32, paper: &Paper) -> Wrap {
    match (side, across) {
        ("left", _) | ("largest", Across::Right) => Wrap::Left,
        ("right", _) | ("largest", Across::Left | Across::Middle) => Wrap::Right,
        ("largest", Across::At(at)) => if inches(at) > paper.text() - inches(at) - wide { Wrap::Left } else { Wrap::Right },
        _ => Wrap::Both,
    }
}
/// What a style of the older way of drawing says of one thing.
pub fn told<'a>(style: &'a str, name: &str) -> Option<&'a str> { style.split(';').filter_map(|one| one.split_once(':')).find(|(other, _)| other.trim() == name).map(|(_, value)| value.trim()) }
/// How many of the units of drawings are an inch.
pub const EMUS: f32 = 914_400.0;
/// Where the older way of drawing says how a shape looks, and that.
pub fn styled(raw: &str) -> Option<(Range<usize>, String)> { ["v:shape", "v:rect"].iter().find_map(|name| { let tag = find(raw, name)?.tag; let style = owned(&first(&raw[tag.clone()])?, "style"); Some((tag, style)) }) }
/// The width and the height said there, in inches.
pub fn sides(style: &str) -> (f32, f32) { let side = |name: &str| told(style, name).map_or(0.0, length); (side("width"), side("height")) }
/// A length there, in inches.
pub fn length(text: &str) -> f32 {
    let end = text.find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-')).unwrap_or(text.len());
    text[..end].parse::<f32>().unwrap_or(0.0) / match &text[end..] { "pt" => 72.0, "in" => 1.0, "cm" => 2.54, "mm" => 25.4, "pc" | "pi" => 6.0, _ => 96.0 }
}

/// A word for something drawn.
fn shape(raw: &str) -> &'static str {
    let has = |one: &str| raw.contains(one);
    if has("o:hr=\"t\"") && !has("<w:t") { "line" } else if has("<c:chart") { "chart" } else if has("Equation.") { "formula" } else if has("<w:object") || has("<o:OLEObject") { "object" } else if has("<wpg:wgp") || has("lockedCanvas>") || has("<wpc:wpc") || has("<dgm:relIds") || has("<v:group") { "shapes" } else if has("<w:txbxContent") { "frame" } else { "shape" }
}

/// The words in something of the file, up to so many: of what is there in two ways only the first, and nothing of fields but
/// what they give.
pub fn plain(raw: &str, most: usize) -> String {
    let (mut out, mut gap, mut reader) = (String::new(), true, Xml::new(raw.as_bytes()));
    let mut fields: Vec<bool> = Vec::new();
    let mut inside = false;
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match tag.name {
                b"mc:Fallback" | b"w:del" | b"w:moveFrom" | b"w:instrText" if !tag.empty => past(&mut reader, tag.name),
                b"w:t" | b"m:t" | b"a:t" => inside = !tag.empty,
                b"w:tab" | b"w:br" | b"w:cr" => if !gap { out.push(' '); gap = true; },
                b"w:p" | b"w:tc" => if !gap { out.push(' '); gap = true; },
                b"w:noBreakHyphen" => { out.push('\u{2011}'); gap = false; }
                b"w:sym" => { out.push(pictured(said(&tag, "font").unwrap_or(""), said(&tag, "char").and_then(|code| u32::from_str_radix(code, 16).ok()).unwrap_or(0))); gap = false; }
                b"w:fldChar" => match said(&tag, "fldCharType") { Some("begin") => fields.push(true), Some("separate") => if let Some(last) = fields.last_mut() { *last = false; }, Some("end") => { fields.pop(); } _ => {} },
                _ => {}
            },
            Event::End(b"w:t" | b"m:t" | b"a:t") => inside = false,
            Event::Text(text) | Event::Data(text) if inside && !fields.contains(&true) => {
                let mut said = String::new();
                unescape(core::str::from_utf8(text).unwrap_or(""), &mut said);
                for c in said.chars() { if c.is_whitespace() && c != '\u{A0}' { if !gap { out.push(' '); } gap = true; } else { out.push(if c == OBJECT || c.is_control() { '\u{FFFD}' } else { c }); gap = false; } }
            }
            _ => {}
        }
        if out.len() > most { break; }
    }
    out
}
fn short(raw: &str) -> String {
    let words = plain(raw, 4 * SHORT);
    let words = words.trim();
    if words.chars().count() <= SHORT { return words.into(); }
    let mut out: String = words.chars().take(SHORT - 1).collect();
    out.push('…');
    out
}
