//! A document written as Markdown (258-APP-0338). A block that was not changed is written as it stood in the file; the others
//! one way. What was written is read again, and told where it does not say what the document does.
use crate::attributes::{self, Attributes};
use crate::blocks::{self, FORMAT, LOOKS};
use crate::boxes::Boxed;
use crate::changes;
use crate::comments::{braces, into_markdown, COMMENT};
use crate::doc::*;
use crate::inline::{self, address, entity, Context};
use crate::layers::{parted, steps, Layer, Step};
use crate::settled::{apart, parts, settled, siblings, simple, Sibling, Sort};
use crate::paper::Paper;
use crate::pose::Pose;
use crate::stops;
use crate::styles::{allowed, Says};
use crate::walls::{Told, Walls};
use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::Range;

/// A document's file, and the first paragraph it could not say as it is.
pub struct Written { pub text: String, pub lost: Option<usize> }

/// How much of the file a document was read from is kept.
#[derive(Clone, Copy, PartialEq)]
enum Keep { /** Blocks that were not changed, with what stands between them. */ Blocks, /** An empty line stands between any two. */ Apart, Nothing }

pub fn write(document: &Document) -> Written {
    let wanted = settled(document);
    let marked = comments(document, &wanted);
    let of = marked.as_ref().unwrap_or(&wanted);
    let mut last = Written { text: String::new(), lost: None };
    // Another file's blocks are no Markdown.
    let none = Source::default();
    let source = if document.source.format == Format::Markdown { &document.source } else { &none };
    for keep in [Keep::Blocks, Keep::Apart, Keep::Nothing] {
        if keep != Keep::Nothing && source.blocks.is_empty() { continue; }
        let text = Writer::new(source, of, keep).all();
        let lost = match blocks::read(&text) { Ok(again) => wanted.differs(&settled(&again)), Err(_) => Some(0) };
        if lost.is_none() { return Written { text, lost }; }
        last = Written { text, lost };
    }
    last
}

/// A stretch of blocks as Markdown of its own, for the clipboard.
pub fn piece(document: &Document) -> String { let wanted = settled(document); Writer::new(&Source::default(), comments(document, &wanted).as_ref().unwrap_or(&wanted), Keep::Nothing).all() }

/// The document with its comments as marks among its words, if there are any or were.
fn comments(document: &Document, wanted: &Document) -> Option<Document> {
    if wanted.comments.is_empty() && document.source.marks.is_empty() { return None; }
    let mut other = wanted.clone();
    into_markdown(&mut Document { source: Source { format: document.source.format, marks: document.source.marks.clone(), stood: document.source.stood.clone(), ..Source::default() }, paragraphs: document.paragraphs.clone(), things: document.things.clone(), last: document.last, comments: document.comments.clone(), ..Document::default() }, &mut other);
    Some(other)
}


struct Writer<'a> {
    source: &'a Source,
    /// The document as it is written.
    of: &'a Document,
    keep: Keep,
    out: String,
    /// What each line begins with, and the next one in its place.
    prefix: String,
    lead: Option<String>,
    /// Which definitions of the file are in what is written, or will be with the blocks that stay.
    said: Vec<bool>,
}

fn space(c: char) -> bool { matches!(c, ' ' | '\t') }

impl<'a> Writer<'a> {
    fn new(source: &'a Source, of: &'a Document, keep: Keep) -> Self { Self { source, of, keep, out: String::new(), prefix: String::new(), lead: None, said: alloc::vec![false; source.definitions.len()] } }

    fn line(&mut self, line: &str) {
        let from = self.out.len();
        match self.lead.take() { Some(lead) => self.out.push_str(&lead), None => self.out.push_str(&self.prefix) }
        if line.is_empty() { let kept = self.out[from..].trim_end_matches(' ').len(); self.out.truncate(from + kept); }
        self.out.push_str(line);
        self.out.push('\n');
    }

    fn enter(&mut self, marker: &str, more: &str) -> String {
        let before = self.prefix.clone();
        self.lead = Some(self.lead.take().unwrap_or_else(|| before.clone()) + marker);
        self.prefix.push_str(more);
        before
    }
    fn leave(&mut self, before: String) { if self.lead.is_some() { self.line(""); } self.prefix = before; }

    /// The block of the file a block of the document is, if nothing of it was changed.
    fn whole(&self, range: &Range<usize>) -> Option<usize> {
        if self.keep == Keep::Nothing { return None; }
        let paragraphs = &self.of.paragraphs[range.clone()];
        let block = paragraphs[0].origin?.block();
        let same = self.source.blocks.get(block)?.paragraphs == paragraphs.len() && paragraphs.iter().enumerate().all(|(nth, p)| p.origin == Some(Origin::of(block, nth)));
        same.then_some(block)
    }

    fn all(mut self) -> String {
        let of = self.of;
        let ends = if self.source.text.split('\n').next().is_some_and(|line| line.ends_with('\r')) { "\r\n" } else { "\n" };
        let mut blocks = siblings(&of.paragraphs, 0..of.paragraphs.len(), 0);
        let matter = blocks.first().filter(|_| of.paragraphs[0].kind == Kind::Matter).cloned();
        if matter.is_some() { blocks.remove(0); }
        // A document of heads and feet alone: that its text is empty is not said.
        let mut text = blocks.iter().enumerate().filter(|(_, block)| crate::ends::of(&of.paragraphs[block.range.start]).is_none());
        if let (Some((at, _)), None) = (text.next().filter(|(_, block)| of.paragraphs[block.range.start] == Paragraph::default() && block.range.len() == 1), text.next()) { if blocks.len() > 1 { blocks.remove(at); } }
        let stays = of.own == self.source.own && of.recording == self.source.recording && of.paper == self.source.paper && of.styles == self.source.styles;
        let mut ours = format!("write: {FORMAT}{}", if of.recording { " recording" } else { "" });
        if of.paper != Paper::default() { ours.push(' '); ours.push_str(&of.paper.said()); }
        for (name, words) in of.styles.said() { ours.push_str(&format!("\n{LOOKS}{name}: {words}")); }
        let begins = self.source.blocks.first().map_or(0, |block| block.whole.start);
        for block in &blocks { if let Some(at) = self.whole(&block.range) { let nths = self.defined(&self.source.blocks[at].whole); self.said[nths].fill(true); } }
        match &matter {
            Some(block) if stays && self.whole(&block.range).is_some() => { let whole = self.source.blocks[0].whole.clone(); self.out.push_str(&self.raw(whole)); }
            Some(block) => {
                let lines: Vec<&str> = of.paragraphs[block.range.start].text().lines().collect();
                self.line("---");
                if of.own { for line in ours.split('\n') { self.line(line); } }
                for line in lines.iter().skip(1).take(lines.len().saturating_sub(2)) { self.line(line); }
                self.line("---");
            }
            None if of.own && stays && self.keep != Keep::Nothing && begins > 0 => { self.out.push_str(&self.raw(0..begins)); let nths = self.defined(&(0..begins)); self.said[nths].fill(true); }
            None if of.own => self.out.push_str(&format!("---\n{ours}\n---\n")),
            None => {}
        }
        let stood = !self.out.is_empty() && stays;
        // The block of the file that may stand right after what was written last.
        let mut next = (self.keep == Keep::Blocks && stood).then_some(usize::from(matter.is_some()));
        if self.out.is_empty() && self.keep == Keep::Blocks { next = Some(0); }
        let (mut sign, mut passed) = (0, 0);
        for (nth, block) in blocks.iter().enumerate() {
            match self.whole(&block.range) {
                Some(at) => {
                    let block = self.source.blocks[at].clone();
                    if self.definitions(passed..block.whole.start, ends) { next = None; }
                    let raw = self.raw(block.whole.clone());
                    let mut raw = raw.as_ref();
                    if next != Some(at) { self.part(ends); if !self.out.is_empty() { raw = raw.trim_start_matches(['\n', '\r']); } }
                    self.out.push_str(raw);
                    if !self.out.ends_with(['\n', '\r']) { self.out.push_str(ends); }
                    passed = passed.max(block.whole.end);
                    (sign, next) = (block.bullet, (self.keep == Keep::Blocks).then_some(at + 1));
                }
                None => {
                    self.part(ends);
                    let from = self.out.len();
                    let after = blocks.get(nth + 1).and_then(|next| self.whole(&next.range)).map_or(0, |next| self.source.blocks[next].bullet);
                    sign = self.block(block, 0, sign, after);
                    if ends == "\r\n" { let text = self.out.split_off(from).replace('\n', ends); self.out.push_str(&text); }
                    next = None;
                }
            }
        }
        self.definitions(0..usize::MAX, ends);
        self.out
    }

    /// The definitions that stand in a part of the file.
    fn defined(&self, within: &Range<usize>) -> Range<usize> { let of = |end: usize| self.source.definitions.partition_point(|one| one.bytes.start < end); of(within.start)..of(within.end).max(of(within.start)) }

    /// Ends what was written with an empty line.
    fn part(&mut self, ends: &str) { if !self.out.is_empty() && !["\n\n", "\n\r\n", "\r\r"].iter().any(|end| self.out.ends_with(end)) { self.out.push_str(ends); } }

    fn defines(&self, one: &Definition) -> String { format!("[{}]: {}{}", one.name.replace(['\n', '\r'], " "), destination(&self.source.home.way(&one.to), false), title(&one.title, false)) }
    /// A part of the file as it is, but that its definitions lead from where it is written to.
    fn raw(&self, within: Range<usize>) -> Cow<'a, str> {
        let source = self.source;
        let mut from = within.start;
        let mut out = String::new();
        if source.home.ways.is_some() {
            for one in source.definitions[self.defined(&within)].iter().filter(|one| source.home.way(&one.to) != one.to) {
                let was = &source.text[one.bytes.clone()];
                // With what stands before it in a list or a quotation.
                out.extend([&source.text[from..one.bytes.start], &was[..was.find('[').unwrap_or(0)], &self.defines(one)]);
                from = one.bytes.start + was.trim_end_matches(['\n', '\r']).len();
            }
        }
        if out.is_empty() { return Cow::Borrowed(&source.text[within]); }
        out.push_str(&source.text[from..within.end]);
        Cow::Owned(out)
    }

    /// Writes the definitions of a part of the file that are not in what is written yet; whether there were any.
    fn definitions(&mut self, within: Range<usize>, ends: &str) -> bool {
        let source = self.source;
        let mut any = false;
        for nth in self.defined(&within) {
            if core::mem::replace(&mut self.said[nth], true) { continue; }
            let one = &source.definitions[nth];
            if !any { self.part(ends); }
            any = true;
            let block = source.blocks.partition_point(|block| block.bytes.start <= one.bytes.start).checked_sub(1);
            let raw = !block.is_some_and(|block| source.blocks[block].bytes.contains(&one.bytes.start));
            self.out.push_str(&if raw && source.home.way(&one.to) == one.to { Cow::Borrowed(source.text[one.bytes.clone()].trim_end_matches(['\n', '\r'])) } else { Cow::Owned(self.defines(one)) });
            self.out.push_str(ends);
        }
        any
    }

    /// Writes a block; the sign its items begin with, if it is a list, is neither of the neighbours'.
    fn block(&mut self, block: &Sibling, depth: usize, before: u8, after: u8) -> u8 {
        let of = self.of;
        let range = block.range.clone();
        match block.sort {
            Sort::List | Sort::Late => {
                let Some(Frame::Item(list)) = of.paragraphs[range.start].within.get(depth).copied() else { return 0 };
                let signs: &[u8] = if list.from.is_some() { b".)" } else { b"-*+" };
                let sign = signs.iter().copied().find(|sign| *sign != before && *sign != after).or(signs.iter().copied().find(|sign| *sign != before)).unwrap_or(signs[0]);
                if let Some(signs) = of.signs(list.signs) { self.line(&format!("{{{}}}", signs.words())); }
                for (nth, item) in parts(&of.paragraphs, range, depth).into_iter().enumerate() {
                    if nth > 0 && list.loose { self.line(""); }
                    let marker = match list.from { Some(from) => format!("{}{} ", (u64::from(from) + nth as u64).min(999_999_999), sign as char), None => format!("{} ", sign as char) };
                    let ticked = match of.paragraphs[item.start].within.get(depth) { Some(Frame::Item(item)) => item.ticked, _ => None };
                    let outer = self.enter(&marker, &" ".repeat(marker.len()));
                    self.blocks(item, depth + 1, list.loose, ticked, sign);
                    self.leave(outer);
                }
                return sign;
            }
            Sort::Quote => { let outer = self.enter("> ", "> "); self.blocks(range, depth + 1, true, None, 0); self.leave(outer); }
            Sort::Note => {
                let name = match of.paragraphs[range.start].within.get(depth) { Some(Frame::End(end)) => end.name(), Some(Frame::Note(id) | Frame::Box(id)) => match of.get(*id) { Some(Thing::Note(name) | Thing::Box(Boxed { name, .. })) => name.as_str(), _ => "" }, _ => "" };
                let outer = self.enter(&format!("[^{name}]: "), "    ");
                self.blocks(range, depth + 1, true, None, 0);
                self.leave(outer);
            }
            Sort::Table => self.table(range, depth),
            _ => self.paragraph(range.start, None),
        }
        0
    }

    /// Writes what a container holds; `sign`: the one just written on the same line, as `- - -` would be a rule.
    fn blocks(&mut self, range: Range<usize>, depth: usize, loose: bool, ticked: Option<bool>, mut sign: u8) {
        let of = self.of;
        let all = siblings(&of.paragraphs, range, depth);
        for (nth, block) in all.iter().enumerate() {
            if nth > 0 && (loose || apart(&all[nth - 1], block)) { self.line(""); }
            if nth == 0 && block.sort == Sort::Body { self.paragraph(block.range.start, ticked); sign = 0; } else { sign = self.block(block, depth, sign, 0); }
        }
    }

    fn dress(&mut self, paragraph: &Paragraph) {
        let words = attributes::written(&Attributes { name: paragraph.name.text(), title: paragraph.kind == Kind::Title, caption: paragraph.kind == Kind::Caption, contents: crate::contents::levels(paragraph).unwrap_or(0), page: paragraph.page.clone(), align: paragraph.align, own: allowed(paragraph, paragraph.own), stops: paragraph.stops.clone().filter(|_| stops::takes(paragraph)), walls: self.of.said_box(paragraph), ..Attributes::default() });
        if !words.is_empty() { self.line(&format!("{{{words}}}")); }
    }

    fn paragraph(&mut self, at: usize, ticked: Option<bool>) {
        let of = self.of;
        let paragraph = &of.paragraphs[at];
        self.dress(paragraph);
        match paragraph.kind {
            Kind::Body | Kind::Title | Kind::Caption | Kind::Contents(_) => {
                let mut text = ended(of, paragraph, words(of, &paragraph.rich, Place::Body));
                if let Some(ticked) = ticked { text = format!("{} {text}", if ticked { "[x]" } else { "[ ]" }).trim_end_matches(space).to_string(); }
                // Alone in its container it is the container that is empty.
                let depth = paragraph.within.len();
                let with = |other: Option<&Paragraph>| other.is_some_and(|other| shared(&other.within, &paragraph.within) == depth);
                let alone = depth > 0 && !with(at.checked_sub(1).and_then(|at| of.paragraphs.get(at))) && !with(of.paragraphs.get(at + 1));
                if text.is_empty() && !(alone && paragraph.kind == Kind::Body && !paragraph.page.on() && paragraph.align == Align::Own && paragraph.own == Says::default() && paragraph.stops.is_none() && paragraph.walls == 0 && paragraph.name.is_empty()) { text.push_str("&nbsp;"); }
                if text.is_empty() { return; }
                for line in text.split('\n') { self.line(line); }
            }
            Kind::Heading(level) => { let text = ended(of, paragraph, words(of, &paragraph.rich, Place::Heading)); self.line(format!("{} {text}", "#".repeat(usize::from(level.clamp(1, 6)))).trim_end_matches(space)); }
            Kind::Rule => {
                // Not what a list's marker or the file's first lines could be taken for.
                let sign = if self.lead.is_some() || matches!(paragraph.within.last(), Some(Frame::Item(_))) { "___" } else if self.out.is_empty() { "***" } else { "---" };
                self.line(sign);
            }
            Kind::Html | Kind::Matter => for line in paragraph.text().split('\n') { self.line(line); },
            // Taken out before (Document::loosened).
            Kind::Kept => {}
            Kind::Code => {
                let sign = if paragraph.info.contains('`') { '~' } else { '`' };
                let longest = paragraph.text().split(|c| c != sign).map(str::len).max().unwrap_or(0);
                let fence: String = core::iter::repeat_n(sign, longest.max(2) + 1).collect();
                self.line(&format!("{fence}{}", said(&paragraph.info, false)));
                if !paragraph.text().is_empty() { for line in paragraph.text().split('\n') { self.line(line); } }
                self.line(&fence);
            }
        }
    }

    fn table(&mut self, range: Range<usize>, depth: usize) {
        let of = self.of;
        let cell = |at: usize| match of.paragraphs[at].within.get(depth) { Some(Frame::Cell(cell)) => *cell, _ => Cell { table: 0, row: 0, column: 0, down: 1, across: 1, head: false, align: Align::Own, face: 0, spread: 0, walls: 0 } };
        let mut said = of.spread(cell(range.start).spread).map_or(Attributes::default(), Attributes::of_table);
        // How most cells look is said once.
        let usual = of.walls(crate::walls::most(range.clone().map(|at| cell(at).walls)));
        said.walls = Told::between(&Walls::default(), &usual);
        if simple(of, &of.paragraphs, range.clone(), depth) {
            said.page = of.paragraphs[range.start].page.clone();
            let braces = attributes::written(&said);
            if !braces.is_empty() { self.line(&format!("{{{braces}}}")); }
            let columns = range.clone().take_while(|&at| cell(at).row == 0).count();
            for (nth, first) in range.clone().step_by(columns).enumerate() {
                let cells: Vec<String> = (first..first + columns).map(|at| ended(of, &of.paragraphs[at], words(of, &of.paragraphs[at].rich, Place::Cell))).collect();
                self.line(&format!("| {} |", cells.join(" | ")));
                if nth == 0 {
                    let signs: Vec<&str> = (first..first + columns).map(|at| match cell(at).align { Align::Left => ":---", Align::Centre => ":---:", Align::Right => "---:", _ => "---" }).collect();
                    self.line(&format!("| {} |", signs.join(" | ")));
                }
            }
            return;
        }
        self.line(format!("::: table {}", attributes::written(&said)).trim_end());
        let (mut row, mut last) = (None, 0);
        for part in parts(&of.paragraphs, range, depth) {
            let this = cell(part.start);
            let again = row == Some(this.row);
            // Rows whose every cell is taken by those above have none of their own.
            while row.is_none_or(|row| row < this.row) { row = Some(row.map_or(0, |row| row + 1)); self.line(if this.head && row == Some(this.row) { "::: row head" } else { "::: row" }); }
            let mut walls = Told::between(&usual, &of.walls(this.walls));
            // How high a row is its first cell says.
            if again { walls.high = None; }
            let words = attributes::written(&Attributes { align: this.align, down: this.down, across: this.across, walls, ..Attributes::default() });
            self.line(format!("::: cell {words}").trim_end());
            self.blocks(part, depth + 1, true, None, 0);
            last = last.max(this.row + u32::from(this.down) - 1);
        }
        for _ in row.unwrap_or(0)..last { self.line("::: row"); }
        self.line(":::");
    }
}

/// Where a text stands: on lines of its own, on one line, or between the `|` of a table.
#[derive(Clone, Copy, PartialEq)]
enum Place { Body, Heading, Cell }

/// How the signs of looks are written: each next way holds where the one before may not.
#[derive(Clone, Copy, PartialEq)]
struct Way { slanted: u8, /** A letter beside signs is written by its number where they would not be taken for signs. */ numbers: bool, /** No look goes on over the end of another. */ flat: bool }
const WAYS: [Way; 5] = [Way { slanted: b'*', numbers: false, flat: false }, Way { slanted: b'_', numbers: false, flat: false }, Way { slanted: b'*', numbers: true, flat: false }, Way { slanted: b'_', numbers: true, flat: false }, Way { slanted: b'*', numbers: true, flat: true }];

/// A paragraph's text, its line's ends kept.
fn words(of: &Document, rich: &Rich, place: Place) -> String {
    let signs = rich.runs.iter().any(|run| run.look.marks & (STRONG | EMPHASIS | STRUCK) != 0);
    if !signs { return Emit::text(of, rich, place, WAYS[0]); }
    let wanted = alone(of, rich);
    let mut first = None;
    for way in WAYS {
        let text = Emit::text(of, rich, place, way);
        if says(&wanted, place, &text) { return text; }
        first.get_or_insert(text);
    }
    first.unwrap_or_default()
}

/// A paragraph's text, and what was done to its end after it.
fn ended(of: &Document, paragraph: &Paragraph, mut text: String) -> String {
    let Some(change) = of.change(paragraph.end) else { return text };
    // Else it would be a picture.
    if text.ends_with('!') { text.insert(text.len() - 1, '\\'); }
    text + &changes::braces(change, true)
}

/// A document of one paragraph, with the things it names alone: most have none, and a document may have many.
fn alone(of: &Document, rich: &Rich) -> Document {
    let mut small = Document { own: of.own, ..Document::default() };
    let mut met: BTreeMap<Id, Id> = BTreeMap::new();
    let mut paragraph = Paragraph { rich: rich.clone(), ..Paragraph::default() };
    for run in &mut paragraph.rich.runs {
        for id in [&mut run.look.link, &mut run.look.object, &mut run.look.change] { if let Some(thing) = of.get(*id) { *id = *met.entry(*id).or_insert_with(|| small.thing(thing.clone())); } }
    }
    small.paragraphs.push(paragraph);
    small
}

/// Whether a text is read as the words of a document of one paragraph.
fn says(of: &Document, place: Place, text: &str) -> bool {
    let names: BTreeMap<String, Id> = of.things.iter().enumerate().filter_map(|(nth, thing)| match thing { Thing::Note(name) | Thing::Box(Boxed { name, .. }) => Some((inline::folded(name), nth as Id + 1)), _ => None }).rev().collect();
    let mut again = Document { things: of.things.clone(), own: of.own, ..Document::default() };
    let context = Context { definitions: &[], known: &BTreeMap::new(), notes: names, own: of.own, boxes: BTreeSet::new() };
    let text = if place == Place::Cell { text.replace("\\|", "|") } else { text.to_string() };
    let read = inline::read(&text, &context, &mut again);
    again.paragraphs.push(Paragraph { rich: read, ..Paragraph::default() });
    settled(of).same(&settled(&again))
}

/// A text outside of the words, in which only `\` and `&…;` mean something.
fn said(text: &str, quote: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' if quote => out.push_str("\\\""),
            '&' if entity(&text[at..]).is_some() => out.push_str("&amp;"),
            '\n' => out.push_str("&#10;"),
            _ => out.push(c),
        }
    }
    out
}

fn destination(to: &str, cell: bool) -> String {
    let text = if to.is_empty() || to.starts_with('<') || to.contains(|c: char| c.is_ascii_whitespace() || c.is_ascii_control() || matches!(c, '(' | ')')) { format!("<{}>", said(to, false).replace('<', "\\<").replace('>', "\\>")) } else { said(to, false) };
    if cell { text.replace('|', "\\|") } else { text }
}
fn title(title: &str, cell: bool) -> String {
    if title.is_empty() { return String::new(); }
    let text = format!(" \"{}\"", said(title, true));
    if cell { text.replace('|', "\\|") } else { text }
}

fn letter(c: char) -> bool { !c.is_whitespace() && !inline::punctuation(c) }

/// The words of a paragraph as they are written.
struct Emit<'a> {
    of: &'a Document,
    place: Place,
    way: Way,
    out: String,
    /// Where the signs just opened begin, and their sign.
    opened: Option<(usize, u8)>,
    /// The sign just closed.
    closed: Option<u8>,
    /// The signs of the looks that are open.
    signs: Vec<(Layer, u8)>,
    brackets: usize,
    /// A picture stands last, or a note's sign: braces after it would be its own.
    picture: bool,
    /// Where tags stand, whose lines are written as they are.
    tags: Vec<Range<usize>>,
}

impl<'a> Emit<'a> {
    fn text(of: &'a Document, rich: &Rich, place: Place, way: Way) -> String {
        let mut emit = Self { of, place, way, out: String::new(), opened: None, closed: None, signs: Vec::new(), brackets: 0, picture: false, tags: Vec::new() };
        let steps = parted(rich, if way.flat { flat(rich) } else { steps(rich) });
        let joined = joined(&steps);
        let mut nth = 0;
        while nth < steps.len() {
            nth += match &steps[nth] {
                Step::Open(Layer::Link(_)) if emit.address(rich, &steps[nth..]) => 3,
                Step::Open(layer) => { emit.open(*layer, joined[nth].is_none()); 1 }
                Step::Close(layer) => { if let Some(closes) = &joined[nth] { emit.close(*layer, closes); } 1 }
                Step::Words(range, look) => { emit.words(&rich.text[range.clone()], *look, range.start == 0, range.end == rich.text.len()); 1 }
            };
        }
        emit.guarded()
    }

    /// Anything but signs.
    fn put(&mut self, text: &str) {
        let Some(first) = text.chars().next() else { return };
        self.number_before();
        // `!` before a bracket would make a picture of it.
        if first == '[' && self.out.ends_with('!') { let at = self.out.len() - 1; self.out.insert(at, '\\'); }
        self.opened = None;
        match self.closed.take() {
            Some(_) if self.way.numbers && letter(first) => { self.out.push_str(&format!("&#{};", first as u32)); self.out.push_str(&text[first.len_utf8()..]); }
            _ => self.out.push_str(text),
        }
        self.picture = false;
    }

    /// The letter before the signs just opened written by its number.
    fn number_before(&mut self) {
        let Some((from, _)) = self.opened.filter(|_| self.way.numbers) else { return };
        if let Some(last) = self.out[..from].chars().next_back().filter(|&c| letter(c)) { self.out.replace_range(from - last.len_utf8()..from, &format!("&#{};", last as u32)); }
    }

    fn open(&mut self, layer: Layer, apart: bool) {
        let mark = match layer { Layer::Mark(mark) if mark & (STRONG | EMPHASIS | STRUCK) != 0 => mark, _ => {
            // One of what was put in and taken out again stands in the other.
            let count = match layer { Layer::Change(id) => self.of.change(id).map_or(0, Change::count), _ => usize::from(apart) };
            for _ in 0..count { self.put("["); }
            self.brackets += count;
            return;
        } };
        let mut sign = match mark { STRUCK => b'~', EMPHASIS => self.way.slanted, _ => b'*' };
        // Signs beside signs of the same kind would be taken for one row.
        if sign != b'~' && self.closed == Some(sign) { sign = if sign == b'*' { b'_' } else { b'*' }; }
        if self.opened.is_some_and(|(_, opened)| opened != sign) { self.number_before(); self.opened = None; }
        if self.opened.is_none() { self.opened = Some((self.out.len(), sign)); if sign == b'_' { self.number_before(); self.opened = Some((self.out.len(), sign)); } }
        self.closed = None;
        self.out.push_str(signs(sign, mark));
        self.signs.push((layer, sign));
        self.picture = false;
    }

    fn close(&mut self, layer: Layer, closes: &[Layer]) {
        let mark = match layer { Layer::Mark(mark) if mark & (STRONG | EMPHASIS | STRUCK) != 0 => mark, _ => { self.end(closes); return; } };
        let sign = match self.signs.iter().rposition(|(of, _)| *of == layer) { Some(at) => self.signs.remove(at).1, None => return };
        self.out.push_str(signs(sign, mark));
        self.closed = Some(sign);
        self.opened = None;
        self.picture = false;
    }

    /// The end of a link, or of words with attributes.
    fn end(&mut self, closes: &[Layer]) {
        self.brackets = self.brackets.saturating_sub(1);
        let cell = self.place == Place::Cell;
        let mut given = Attributes::default();
        for layer in closes {
            match layer {
                Layer::Link(id) => { let text = match self.of.get(*id) { Some(Thing::Link { to, title: more }) => format!("]({}{})", destination(to, cell), title(more, cell)), _ => "]()".into() }; self.put(&text); return; }
                Layer::Change(id) => { let Some(change) = self.of.change(*id) else { return }; self.brackets = (self.brackets + 1).saturating_sub(change.count()); self.put(&changes::braces(change, false)); return; }
                Layer::Mark(mark) => given.marks |= mark,
                Layer::Colour(colour) => given.colour = Some(*colour),
                Layer::Behind(colour) => given.behind = Some(*colour),
                Layer::Font(font) => given.font = Some(*font),
                Layer::Size(size) => given.size = Some(*size),
                Layer::Apart(apart) => given.apart = Some(*apart),
            }
        }
        self.put(&format!("]{{{}}}", attributes::written(&given)));
    }

    /// A link that says its own address.
    fn address(&mut self, rich: &Rich, steps: &[Step]) -> bool {
        let [Step::Open(Layer::Link(id)), Step::Words(range, look), Step::Close(Layer::Link(_)), ..] = steps else { return false };
        let Some(Thing::Link { to, title }) = self.of.get(*id) else { return false };
        let text = format!("<{}>", &rich.text[range.clone()]);
        let right = title.is_empty() && look.object == 0 && look.marks == 0 && !(self.place == Place::Cell && text.contains('|')) && address(&text).is_some_and(|(words, leads)| words.len() + 2 == text.len() && leads == *to);
        if right { self.put(&text); }
        right
    }

    fn words(&mut self, text: &str, look: Look, begins: bool, ends: bool) {
        if look.object != 0 { for _ in text.chars() { self.object(look.object); } return; }
        let cell = self.place == Place::Cell;
        if look.marks & CODE != 0 {
            let mut length = 1;
            while text.split(|c| c != '`').any(|row| row.len() == length) { length += 1; }
            let ticks = "`".repeat(length);
            let bare = text.trim_matches(' ').is_empty();
            let pad = if !bare && (text.starts_with('`') || text.ends_with('`') || (text.starts_with(' ') && text.ends_with(' '))) { " " } else { "" };
            let text = if cell { text.replace('|', "\\|") } else { text.to_string() };
            self.put(&format!("{ticks}{pad}{text}{pad}{ticks}"));
            return;
        }
        let all: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len() + 8);
        let mut at = 0;
        let line = self.out.ends_with("\\\n").then_some(HARD);
        for (nth, &c) in all.iter().enumerate() {
            let (before, after) = (nth.checked_sub(1).map_or(line, |nth| Some(all[nth])), all.get(nth + 1).copied());
            // At the paragraph's ends, and after a line's end, a space would be lost.
            let edge = (nth == 0 && begins) || (nth + 1 == all.len() && ends);
            match c {
                ' ' | '\t' if edge || before == Some(HARD) => out.push_str(if c == ' ' { "&#32;" } else { "&#9;" }),
                HARD if edge || before == Some(HARD) => out.push_str("&#8232;"),
                HARD => out.push_str(if self.place == Place::Body { "\\\n" } else { "<br>" }),
                // The letter after it may yet be written by its number.
                '\\' if !after.is_some_and(char::is_alphanumeric) || nth + 2 == all.len() => out.push_str("\\\\"),
                '*' | '`' | '[' | '~' => { out.push('\\'); out.push(c); }
                '_' if !(before.is_some_and(letter) && after.is_some_and(letter)) => out.push_str("\\_"),
                ']' if self.brackets > 0 => out.push_str("\\]"),
                '<' if after.is_none_or(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) => out.push_str("\\<"),
                '&' if entity(&text[at..]).is_some() => out.push_str("&amp;"),
                // Right after a bracket it would be a note's sign.
                '^' if nth == 0 && self.brackets > 0 && self.out.ends_with('[') => out.push_str("\\^"),
                '{' if nth == 0 && self.picture && self.of.own => out.push_str("\\{"),
                '|' if cell => out.push_str("\\|"),
                _ => out.push(c),
            }
            at += c.len_utf8();
        }
        self.put(&out);
    }

    fn object(&mut self, id: Id) {
        let cell = self.place == Place::Cell;
        let text = match self.of.get(id) {
            Some(Thing::Image { from, words, title: more, width, site, pose }) => {
                let mut inner = Emit { of: self.of, place: self.place, way: WAYS[0], out: String::new(), opened: None, closed: None, signs: Vec::new(), brackets: 1, picture: false, tags: Vec::new() };
                inner.words(words, Look::default(), true, true);
                format!("![{}]({}{}){}", inner.out, destination(from, cell), title(more, cell), if *width > 0 || site.is_some() || *pose != Pose::default() { format!("{{{}}}", attributes::pictured(*width, site.as_ref(), pose)) } else { String::new() })
            }
            Some(Thing::Note(name)) => format!("[^{name}]"),
            Some(Thing::Box(one)) => format!("[^{}]{{{}}}", one.name, attributes::boxing(one)),
            Some(Thing::Count(count)) => format!("[#]{}", attributes::counted(*count)),
            Some(Thing::Nth { of, .. }) => format!("[#]{}", if cell { attributes::numbered(of).replace('|', "&#124;") } else { attributes::numbered(of) }),
            Some(Thing::Refer { to, by, .. }) => format!("[#]{}", attributes::referring(to, *by)),
            Some(Thing::Tag(tag)) => if cell { tag.replace('|', "\\|") } else { tag.clone() },
            // As the file had it, or its words written anew.
            Some(Thing::Kept(kept)) if kept.what == COMMENT => {
                if kept.file.starts_with('[') && !(cell && kept.file.contains(['|', '\n']) || kept.file.contains('\n') && self.place != Place::Body) { kept.file.clone() } else {
                    let mut inner = Emit { of: self.of, place: self.place, way: WAYS[0], out: String::new(), opened: None, closed: None, signs: Vec::new(), brackets: 1, picture: false, tags: Vec::new() };
                    inner.words(&kept.words.replace('\n', "\u{2028}"), Look::default(), true, true);
                    // Else it would be the sign of a note.
                    if inner.out.starts_with('^') { inner.out.insert(0, '\\'); }
                    format!("[{}]{}", inner.out, &kept.file[braces(&kept.file).map_or(0, |(_, at)| at)..])
                }
            }
            _ => OBJECT.to_string(),
        };
        self.put(&text);
        self.picture = matches!(self.of.get(id), Some(Thing::Image { .. } | Thing::Note(_)));
        if matches!(self.of.get(id), Some(Thing::Tag(_))) { self.tags.push(self.out.len() - text.len()..self.out.len()); }
    }

    /// The text with what its lines begin with kept from being taken for a block.
    fn guarded(self) -> String {
        match self.place {
            Place::Cell => return self.out,
            Place::Heading => {
                // A row of `#` at the end would be taken for the heading's own.
                let bare = self.out.trim_end_matches('#');
                if bare.len() < self.out.len() && !bare.ends_with('\\') && (bare.is_empty() || bare.ends_with(space)) { let mut text = self.out.clone(); text.insert(self.out.len() - 1, '\\'); return text; }
                return self.out;
            }
            Place::Body => {}
        }
        let own = self.of.own;
        let mut out = String::with_capacity(self.out.len() + 4);
        let mut from = 0;
        for (nth, line) in self.out.split('\n').enumerate() {
            if nth > 0 { out.push('\n'); }
            let begins = from;
            from += line.len() + 1;
            // Nothing can be added within a tag, but a line set in this far begins no block.
            if self.tags.iter().any(|tag| tag.start < begins && begins < tag.end) { if !line.starts_with(char::is_alphabetic) { out.push_str("    "); } out.push_str(line); continue; }
            let bytes = line.as_bytes();
            let after = |at: usize| bytes.get(at).is_none_or(|byte| matches!(byte, b' ' | b'\t'));
            let digits = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
            let hashes = bytes.iter().take_while(|&&byte| byte == b'#').count();
            let row = !line.is_empty() && line.bytes().all(|byte| matches!(byte, b'-' | b'=' | b':' | b'|' | b' ' | b'\t'));
            let at = match bytes.first() {
                Some(b'>') => Some(0),
                Some(b'#') if hashes <= 6 && after(hashes) => Some(0),
                Some(b'-' | b'+') if after(1) => Some(0),
                Some(b'-' | b'=' | b'|' | b':') if row => Some(0),
                Some(b'0'..=b'9') if digits <= 9 && matches!(bytes.get(digits), Some(b'.' | b')')) && after(digits + 1) => Some(digits),
                Some(b'{') if own => Some(0),
                Some(b':') if own && line.starts_with(":::") => Some(0),
                Some(b'[') if line.starts_with("[^") => line.find(']').map(|at| at + 1).filter(|&at| bytes.get(at) == Some(&b':')),
                _ => None,
            };
            match at { Some(at) => { out.push_str(&line[..at]); out.push('\\'); out.push_str(&line[at..]); } None => out.push_str(line) }
        }
        out
    }
}

fn signs(sign: u8, mark: Marks) -> &'static str { match (sign, mark) { (b'~', _) => "~~", (b'_', EMPHASIS) => "_", (b'_', _) => "__", (_, EMPHASIS) => "*", _ => "**" } }

/// The steps with every strong or slanted look ended where another begins or ends.
fn flat(rich: &Rich) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    let slanted = |layer: &Layer| matches!(layer, Layer::Mark(STRONG | EMPHASIS));
    let mut wanted: Vec<Layer> = Vec::new();
    let mut open: Vec<Layer> = Vec::new();
    for step in steps(rich) {
        match &step {
            Step::Open(layer) if slanted(layer) => wanted.push(*layer),
            Step::Close(layer) if slanted(layer) => wanted.retain(|other| other != layer),
            Step::Words(..) => {
                if open != wanted { while let Some(layer) = open.pop() { out.push(Step::Close(layer)); } for layer in &wanted { out.push(Step::Open(*layer)); } open = wanted.clone(); }
                out.push(step);
            }
            _ => { while let Some(layer) = open.pop() { out.push(Step::Close(layer)); } out.push(step); }
        }
    }
    while let Some(layer) = open.pop() { out.push(Step::Close(layer)); }
    out
}

/// For each step that ends words in brackets, all they are ended with at once; nothing for one that another ends, and for one
/// that begins with another.
fn joined(steps: &[Step]) -> Vec<Option<Vec<Layer>>> {
    let ours = |layer: &Layer| !matches!(layer, Layer::Mark(STRONG | EMPHASIS | STRUCK) | Layer::Link(_) | Layer::Change(_));
    let mut out = alloc::vec![None; steps.len()];
    let mut mates = alloc::vec![0; steps.len()];
    let mut open = Vec::new();
    for (nth, step) in steps.iter().enumerate() {
        match step { Step::Open(_) => open.push(nth), Step::Close(layer) => { if let Some(first) = open.pop() { mates[nth] = first; mates[first] = nth; } out[nth] = Some(alloc::vec![*layer]); } _ => {} }
    }
    for nth in 0..steps.len().saturating_sub(1) {
        let (Step::Close(a), Step::Close(b)) = (&steps[nth], &steps[nth + 1]) else { continue };
        if ours(a) && ours(b) && mates[nth] == mates[nth + 1] + 1 {
            let mut both = out[nth].take().unwrap_or_default();
            both.push(*b);
            out[nth + 1] = Some(both);
            out[mates[nth]] = Some(Vec::new());
        }
    }
    out
}
