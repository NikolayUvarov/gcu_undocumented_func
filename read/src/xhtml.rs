//! A document of XHTML as blocks (266-APP-0278): the texts of its elements as they stand on a page of cells, with their
//! tones, titles, lists, citations, tables and pictures; of its style sheets, what `css` reads. What is a script, a form
//! or a picture that is drawn, is passed over, and nothing is looked for outside the document. Where it is not well
//! formed it is read as HTML would be, more or less. No system calls: tested on the host by tests/read_host.rs.
use crate::book::{Align, Block, Look, Span, Tone};
use crate::flow::{add, hidden, Flow};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::css::{self, number, Element, Raised, Says, Sheets};
use mind::html;
use mind::xml::{local, Event, Reader, Tag};

/// Elements within one another that are known of, at most.
const DEEPEST: usize = 64;
/// The cells of a tab, in a text that is kept as it is.
const TAB: usize = 8;
/// The longest line of verse, in bytes: longer ones, ended one by one, are paragraphs.
const VERSE: usize = 200;
/// The longest text of a link that is the mark of a note.
const MARK: usize = 4;
/// The mark of an item whose list has none, but which may have one in its text.
const PLAIN: u32 = u32::MAX;
/// The mark of an item that has one in its text, whatever it is.
const MARKED: u32 = u32::MAX - 1;
/// Added to the place of a link that is a small raised number: a note's, most likely.
pub const NOTED: usize = 1 << 62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /** Within a paragraph. */ Inline, Link, Raised, Lowered,
    /** It holds paragraphs, or is one. */ Holder, /** The same, apart from what is around it. */ Apart, Quote, Detail, Cell,
    /** Of the first two levels: it begins a chapter. */ Title, Heading, Subtitle, Paragraph, Bullets, Numbers, Item, Kept, Row,
    /** Nothing is in it. */ Break, Ornament, Picture,
    /** What it holds is not shown, but for pictures. */ Drawing, /** Nothing of it is shown. */ Passed,
}

fn kind(name: &[u8]) -> Kind {
    match name {
        b"a" => Kind::Link, b"sup" => Kind::Raised, b"sub" => Kind::Lowered, b"p" => Kind::Paragraph, b"h1" | b"h2" => Kind::Title, b"h3" => Kind::Heading, b"h4" | b"h5" | b"h6" => Kind::Subtitle,
        b"html" | b"body" | b"div" | b"section" | b"article" | b"main" | b"header" | b"footer" | b"nav" | b"address" | b"center" | b"form" | b"summary" | b"thead" | b"tbody" | b"tfoot" | b"dt" | b"hgroup" | b"legend" | b"figcaption" | b"caption" => Kind::Holder,
        b"figure" | b"table" | b"aside" | b"dl" | b"details" | b"fieldset" => Kind::Apart, b"blockquote" => Kind::Quote, b"dd" => Kind::Detail,
        b"ul" | b"menu" | b"dir" => Kind::Bullets, b"ol" => Kind::Numbers, b"li" => Kind::Item, b"pre" => Kind::Kept, b"tr" => Kind::Row, b"td" | b"th" => Kind::Cell,
        b"br" => Kind::Break, b"hr" => Kind::Ornament, b"img" | b"image" => Kind::Picture, b"svg" => Kind::Drawing,
        b"head" | b"script" | b"style" | b"template" | b"case" | b"select" | b"textarea" | b"button" => Kind::Passed,
        _ => Kind::Inline,
    }
}

impl Kind {
    fn within(self) -> bool { matches!(self, Kind::Inline | Kind::Link | Kind::Raised | Kind::Lowered | Kind::Drawing | Kind::Passed) }
    fn empty(self) -> bool { matches!(self, Kind::Break | Kind::Ornament | Kind::Picture) }
    fn titled(self) -> bool { matches!(self, Kind::Title | Kind::Heading | Kind::Subtitle) }
    fn listed(self) -> bool { matches!(self, Kind::Bullets | Kind::Numbers) }
    /// It is set apart from what is before and after it.
    fn apart(self) -> bool { self.titled() || self.listed() || matches!(self, Kind::Apart | Kind::Quote | Kind::Kept) }
}

/// Whether this is the first tag of a title that begins a chapter.
pub fn begins(name: &[u8]) -> bool { kind(name) == Kind::Title }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tones { slanted: bool, bold: bool, code: bool, struck: bool, /** The family of the book's own fonts, 0 for none. */ family: u32 }

/// What an element gives to those within it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Style { tones: Tones, align: Align, /** Its texts are not shown, or nothing of it is. */ silent: bool, hidden: bool, unmarked: bool }

#[derive(Clone, Copy)]
struct Open { kind: Kind, element: Element, style: Style, /** The character it began at. */ at: u32, /** Where its tag is. */ tag: u32, /** The number of a list's next item; of a link, whether it is a note's. */ number: u32 }

/// What is begun at some place of a document, enough to read on from there.
#[derive(Clone, Default)]
pub struct State { open: Vec<Open>, gap: bool, /** The mark of the item begun, which has no text yet: its number, 0 for a dot, PLAIN or MARKED. */ item: Option<u32>, /** The lines of the paragraph were ended one by one. */ lines: bool, /** A paragraph is begun. */ inside: bool, /** Elements that are begun past the deepest. */ deeper: usize, pub data: bool }

impl State {
    fn style(&self) -> Style { self.open.last().map_or(Style::default(), |open| open.style) }
    fn count(&self, kind: impl Fn(Kind) -> bool) -> usize { self.open.iter().filter(|open| kind(open.kind)).count() }
    // The innermost element begun that is one of these.
    fn last(&self, kind: impl Fn(Kind) -> bool) -> Option<&Open> { self.open.iter().rev().find(|open| kind(open.kind)) }
    fn titled(&self) -> Option<Kind> { self.last(Kind::titled).map(|open| open.kind) }
    // Within a cell of a table, where a paragraph is not a line of its own.
    fn celled(&self) -> bool { self.last(|kind| matches!(kind, Kind::Cell | Kind::Row | Kind::Apart)).is_some_and(|open| open.kind == Kind::Cell) }
    // Within a text whose spaces stay as they are.
    fn kept(&self) -> bool { self.last(|kind| matches!(kind, Kind::Kept | Kind::Cell)).is_some_and(|open| open.kind == Kind::Kept) }
    /// What comes next is apart from what is before it.
    pub fn apart(&mut self) { self.gap = true; }
    /// The depth of the title begun, if one is.
    pub fn title(&self) -> Option<usize> { self.last(|kind| matches!(kind, Kind::Title | Kind::Heading)).map(|open| [&b"h1"[..], b"h2", b"h3"].iter().position(|name| number(0, name) == open.element.name).unwrap_or(0)) }
}

/// The document's events made into blocks.
pub struct Walk<'a> { sheets: &'a Sheets, active: &'a [u16], pub state: State, pub flow: Flow, /** The tones of the last characters, and the first that has them. */ run: (Tones, usize), /** Where the block begun last begins. */ pub begun: Option<usize> }

impl<'a> Walk<'a> {
    pub fn new(sheets: &'a Sheets, active: &'a [u16], state: State) -> Self { let mut walk = Self { sheets, active, state, flow: Flow::default(), run: Default::default(), begun: None }; walk.begin(); walk }

    /// A chapter begins here, perhaps within a paragraph.
    pub fn begin(&mut self) {
        let inside = self.state.inside;
        (self.flow, self.run) = (Flow::default(), Default::default());
        for open in &mut self.state.open { open.at = 0; }
        if inside {
            let (gap, item) = (core::mem::take(&mut self.state.gap), self.state.item.take());
            self.open_block("");
            if let Some(block) = &mut self.flow.block { block.indent = false; }
            (self.state.gap, self.state.item) = (gap, item);
        }
    }

    // `text`: what the block begins with, for a list whose items have marks in their texts.
    fn open_block(&mut self, text: &str) {
        let state = &mut self.state;
        let marked = state.item == Some(MARKED) || text.trim_start().starts_with(['•', '·', '■', '●', '–', '—']);
        let item = state.item.take().filter(|&number| number != PLAIN || marked);
        let titled = state.titled();
        let own = state.last(|kind| !kind.within()).map(|open| open.kind);
        let fixed = state.kept();
        let celled = state.celled();
        let verse = state.lines && self.flow.blocks.last().is_none_or(|block| block.text.len() <= VERSE);
        let look = match titled { _ if celled => Look::Text, Some(Kind::Subtitle) => Look::Subtitle, Some(_) => Look::Title, _ if !fixed && (item.is_some() || verse) => Look::Verse, _ => Look::Text };
        let align = if look == Look::Text || look == Look::Verse { if fixed || celled { Align::Own } else { state.style().align } } else { Align::Own };
        let steps = state.count(|kind| kind.listed() || matches!(kind, Kind::Quote | Kind::Detail)) - (item.is_some() && state.count(Kind::listed) > 0) as usize;
        // Lines that were ended one by one are lines of verse, the first of them too.
        if verse && look == Look::Verse { if let Some(first) = self.flow.blocks.last_mut().filter(|block| block.look == Look::Text) { (first.look, first.indent) = (Look::Verse, false); } }
        let indent = look == Look::Text && align == Align::Own && !fixed && !celled && matches!(own, Some(Kind::Paragraph | Kind::Holder | Kind::Quote)) && state.count(|kind| matches!(kind, Kind::Item | Kind::Detail)) == 0;
        let gap = core::mem::take(&mut state.gap);
        state.inside = true;
        self.flow.open(Block { look, align, gap, indent, fixed, inset: if titled.is_some() { 0 } else { steps }, ..Block::default() });
        (self.run, self.begun) = (Default::default(), Some(self.flow.count));
        match item { Some(0 | PLAIN | MARKED) => if !marked { self.flow.plain("•  "); }, Some(number) => self.flow.plain(&format!("{}. ", number)), None => {} }
        for open in &mut self.state.open { open.at = self.flow.length as u32; }
    }

    // The tones of the characters since they changed.
    fn end_run(&mut self) {
        let (Tones { slanted, bold, code, struck, family }, from) = core::mem::take(&mut self.run);
        let to = self.flow.length;
        let Some(block) = self.flow.block.as_mut().filter(|_| from < to) else { return };
        // A title is bold as it is.
        let bold = bold && !matches!(block.look, Look::Title | Look::Subtitle);
        block.spans.extend([(bold, Tone::Strong), (slanted, Tone::Emphasis), (code, Tone::Code), (struck, Tone::Struck), (family != 0, Tone::Family(family))].into_iter().filter(|one| one.0).map(|(_, tone)| Span { from, to, tone }));
    }
    fn tone(&mut self) {
        let tones = self.state.style().tones;
        if tones != self.run.0 { self.end_run(); self.run = (tones, self.flow.length); }
    }

    pub fn end_block(&mut self) {
        self.end_run();
        // A link may hold more than one paragraph.
        for at in 0..self.state.open.len() { let open = self.state.open[at]; if open.kind == Kind::Link { self.link(open.at as usize, open.tag as usize); } }
        self.state.inside = false;
        // One of spaces alone is an empty line.
        if let Some(block) = self.flow.block.take_if(|block| !block.fixed && !block.text.is_empty() && block.text.chars().all(char::is_whitespace)) { self.state.gap = true; self.flow.length = 0; drop(block); }
        if let Some(empty) = self.flow.close() { self.state.gap |= empty.gap; }
    }

    // A paragraph ends, or in a cell only a word does.
    fn part(&mut self) { if self.state.celled() { self.flow.text(" "); } else { self.end_block(); } }

    // Whether an element is set apart where it is: a list within a list is not.
    fn apart(&self, kind: Kind) -> bool { kind.apart() && !self.state.celled() && !(kind.listed() && self.state.count(Kind::listed) > 0) }

    fn pop(&mut self) {
        let Some(open) = self.state.open.pop() else { return };
        let from = open.at as usize;
        match open.kind {
            Kind::Link if self.flow.block.is_some() && self.flow.length > from => {
                let raised = open.number > 0 || self.state.count(|kind| kind == Kind::Raised) > 0;
                // A bare number, small and raised in print, is told from the word before it.
                let number = raised && self.flow.since(from).all(|ch| ch.is_ascii_digit() || matches!(ch, '*' | '†' | '‡'));
                if number { self.insert(from, '['); self.flow.plain("]"); }
                self.link(from, open.tag as usize | if number { NOTED } else { 0 });
            }
            Kind::Raised if self.flow.block.is_some() && self.flow.length > from => {
                if let Some(link) = self.state.open.iter_mut().rev().find(|open| open.kind == Kind::Link) { link.number = 1; return; }
                // A power is told from the number it is of; the number of a note is within its brackets by now.
                let number = self.flow.since(from).all(|ch| ch.is_ascii_digit() || matches!(ch, '+' | '-' | '−' | 'n'));
                if number && from > 0 && self.flow.since(from - 1).next().is_some_and(|ch| ch.is_alphanumeric() || ch == ')') { self.insert(from, '^'); }
            }
            Kind::Cell => {}
            kind if kind.within() => {}
            kind => {
                self.part();
                self.state.lines = false;
                self.state.gap |= self.apart(kind);
                if kind == Kind::Item { self.state.item = None; }
            }
        }
    }
    fn insert(&mut self, at: usize, ch: char) { self.flow.insert(at, ch); if self.run.1 > at { self.run.1 += 1; } }
    fn link(&mut self, from: usize, link: usize) {
        let to = self.flow.length;
        if let Some(block) = self.flow.block.as_mut().filter(|_| from < to) { block.spans.push(Span { from, to, tone: Tone::Link(link) }); }
    }
    fn pop_to(&mut self, at: usize) { while self.state.open.len() > at { self.pop(); } }

    // What an element that begins ends by it, as in HTML: a paragraph, an item of the list, a row, a cell.
    fn ended(&self, begins: Kind) -> Option<usize> {
        let open = &self.state.open;
        let at = open.iter().rposition(|open| !open.kind.within())?;
        let up_to = |ends: &dyn Fn(Kind) -> bool, holds: &dyn Fn(Kind) -> bool| open.iter().rposition(|open| ends(open.kind) || holds(open.kind)).filter(|&at| ends(open[at].kind));
        match begins {
            _ if begins.within() || begins == Kind::Picture || begins == Kind::Break => None,
            Kind::Item => up_to(&|kind| kind == Kind::Item, &Kind::listed),
            Kind::Row => up_to(&|kind| kind == Kind::Row, &|kind| kind == Kind::Apart),
            Kind::Cell => up_to(&|kind| kind == Kind::Cell, &|kind| matches!(kind, Kind::Apart | Kind::Row)),
            _ => Some(at).filter(|&at| open[at].kind == Kind::Paragraph),
        }
    }

    /// What ends where this event begins: a chapter may be begun between the two.
    pub fn before(&mut self, event: &Event) {
        let Event::Start(tag) = event else { return };
        let kind = named(tag);
        if let Some(at) = self.ended(kind) { self.pop_to(at); }
        if !kind.within() && kind != Kind::Picture && kind != Kind::Cell && kind != Kind::Break { self.part(); self.state.lines = false; }
    }

    fn start(&mut self, tag: &Tag, at: usize) {
        let kind = named(tag);
        let element = Element::new(local(tag.name), tag.attribute("id"), tag.attribute("class"));
        let outer = self.state.style();
        let mut says = self.sheets.says(self.active, self.state.open.iter().map(|open| open.element), &element);
        if let Some(own) = tag.attribute("style") { says = says.then(Says::of(own)); }
        let mut style = own(tag, outer);
        let set = |to: &mut bool, says: Option<bool>| if let Some(says) = says { *to = says; };
        set(&mut style.tones.slanted, says.slanted);
        set(&mut style.tones.bold, says.bold);
        set(&mut style.tones.struck, says.struck.filter(|&struck| struck));
        set(&mut style.unmarked, says.unmarked);
        if let Some(names) = says.family { style.tones.family = self.sheets.family(&names); }
        style.align = says.align.map_or(style.align, |align| match align { css::Align::Middle => Align::Middle, css::Align::Right => Align::Right, css::Align::Left | css::Align::Both => Align::Own });
        style.hidden |= says.hidden == Some(true) || kind == Kind::Passed || tag.attribute("hidden").is_some() || typed(tag, &["pagebreak", "doc-pagebreak"]);
        style.silent |= kind == Kind::Drawing;
        let kind = match (kind, says.raised) { (Kind::Inline, Some(Raised::Up | Raised::High)) => Kind::Raised, (Kind::Inline, Some(Raised::Down | Raised::Low)) => Kind::Lowered, _ => kind };
        if kind.empty() {
            if !style.hidden { match kind { Kind::Break => self.end_line(), Kind::Ornament => self.ornament(), _ => self.picture(tag, at) } }
            return;
        }
        // A formula says itself in words, if it does.
        let words = if local(tag.name) == b"math" { tag.attribute("alttext").map(string).filter(|words| !words.is_empty()) } else { None };
        if let Some(words) = words.filter(|_| !style.hidden && !style.silent) { self.text(&words); style.silent = true; }
        if tag.empty && kind.within() { return; }
        if !style.hidden {
            self.state.gap |= self.apart(kind);
            match kind {
                Kind::Cell if self.flow.length > 0 => { self.end_run(); self.flow.text(" "); self.flow.plain("│ "); self.run = (Tones::default(), self.flow.length); }
                Kind::Item => {
                    let list = self.state.open.iter_mut().rev().find(|open| open.kind.listed());
                    self.state.item = list.map(|list| {
                        if tag.attribute("marked").is_some() { return MARKED; }
                        if style.unmarked || says.plain == Some(true) { return PLAIN; }
                        if list.kind == Kind::Bullets { return 0; }
                        let number = tag.attribute("value").and_then(digits).unwrap_or(list.number);
                        list.number = number.saturating_add(1);
                        number
                    });
                }
                _ => {}
            }
        }
        if self.state.open.len() >= DEEPEST { self.state.deeper += !tag.empty as usize; return; }
        let number = match kind { Kind::Numbers => tag.attribute("start").and_then(digits).unwrap_or(1), Kind::Link => (matches!(says.raised, Some(Raised::Up | Raised::High)) || typed(tag, &["noteref", "doc-noteref"])) as u32, _ => 0 };
        self.state.open.push(Open { kind, element, style, at: if self.flow.block.is_some() { self.flow.length as u32 } else { 0 }, tag: at as u32, number });
        if tag.empty { self.pop(); }
    }

    fn end(&mut self, name: &[u8]) {
        if kind(name).empty() { return; }
        if self.state.deeper > 0 { self.state.deeper -= 1; return; }
        let name = number(0, name);
        if let Some(at) = self.state.open.iter().rposition(|open| open.element.name == name) { self.pop_to(at); }
    }

    // A line ended by itself; of two together the second is an empty one.
    fn end_line(&mut self) {
        if self.state.celled() { self.flow.text(" "); return; }
        if self.flow.block.is_none() { self.state.gap = true; return; }
        self.end_block();
        self.state.lines = true;
    }

    fn ornament(&mut self) {
        if self.flow.block.is_some() { return; }
        self.state.gap = true;
        self.flow.open(Block { align: Align::Middle, gap: true, ..Block::default() });
        self.begun = Some(self.flow.count);
        self.flow.plain("* * *");
        self.flow.close();
    }

    fn picture(&mut self, tag: &Tag, at: usize) {
        let words = ["alt", "title"].into_iter().filter_map(|name| tag.attribute(name)).map(string).find(|words| !words.is_empty());
        // A picture of a letter, as chapters begin with, is that letter.
        if let Some(letter) = words.as_ref().filter(|words| words.chars().count() <= 2 && words.chars().any(char::is_alphabetic)) { self.text(letter); return; }
        if self.flow.block.is_some() { self.flow.picture(words, at); return; }
        self.flow.open(Block { look: Look::Picture, gap: true, ..Block::default() });
        self.begun = Some(self.flow.count);
        self.flow.picture(words, at);
        self.flow.close();
        self.state.gap = true;
    }

    fn text(&mut self, text: &str) {
        if self.is_kept() { return self.kept(text); }
        if self.flow.block.is_none() {
            if text.bytes().all(|b| b.is_ascii_whitespace()) { return; }
            self.open_block(text);
        }
        self.tone();
        self.flow.text(text);
    }

    // A text whose lines and spaces stay as they are, a block of each line.
    fn kept(&mut self, text: &str) {
        for (nth, line) in text.split('\n').enumerate() {
            if nth > 0 { if self.flow.block.is_some() { self.end_block(); } else { self.state.gap |= !self.flow.blocks.is_empty(); } }
            if line.trim_end_matches('\r').is_empty() { continue; }
            if self.flow.block.is_none() { self.open_block(line); }
            self.tone();
            for ch in line.chars() { if ch == '\t' { self.flow.plain(&"        "[self.flow.length % TAB..]); } else if !hidden(ch) { self.flow.plain(ch.encode_utf8(&mut [0; 4])); } }
        }
    }

    pub fn event(&mut self, event: &Event, at: usize) {
        self.begun = None;
        self.before(event);
        let style = self.state.style();
        match event {
            Event::Start(tag) => self.start(tag, at),
            Event::End(tag) => self.end(local(tag)),
            Event::Text(_) | Event::Data(_) if style.hidden || style.silent => {}
            Event::Text(text) => self.text(&html::decode_entities(&String::from_utf8_lossy(text))),
            Event::Data(text) => self.text(&String::from_utf8_lossy(text)),
        }
    }

    /// Where a note begins that an element now begun is in: at its paragraph's tag, if it has no text yet, or at its own.
    pub fn note_from(&self, tag: &Tag, at: usize) -> Option<usize> {
        if !named(tag).within() { return Some(at); }
        if self.flow.block.is_some() { return None; }
        let outer = self.state.last(|kind| !kind.within()).filter(|open| open.kind.titled() || matches!(open.kind, Kind::Paragraph | Kind::Item | Kind::Detail | Kind::Row | Kind::Cell));
        Some(outer.map_or(at, |open| open.tag as usize))
    }
    pub fn is_kept(&self) -> bool { self.state.kept() }
    /// Whether everything begun is ended.
    pub fn is_done(&self) -> bool { self.state.open.is_empty() }
    /// The character of the chapter that comes next.
    pub fn place(&self) -> usize { self.flow.block.as_ref().map_or(self.flow.count, |block| block.at + self.flow.length) }
    /// Whether nothing of the chapter is there yet.
    pub fn is_empty(&self) -> bool { self.flow.blocks.is_empty() && self.flow.length == 0 }

    pub fn finish(mut self) -> (Vec<Block>, usize) { self.end_block(); (self.flow.blocks, self.flow.count) }
}

fn named(tag: &Tag) -> Kind { let mut name = [0; 12]; let from = local(tag.name); let Some(to) = name.get_mut(..from.len()) else { return Kind::Inline }; to.copy_from_slice(from); to.make_ascii_lowercase(); kind(to) }

// What an element is by itself, within another.
fn own(tag: &Tag, outer: Style) -> Style {
    let mut style = outer;
    let tones = &mut style.tones;
    match local(tag.name) {
        b"i" | b"em" | b"cite" | b"var" | b"dfn" => tones.slanted = true,
        b"b" | b"strong" | b"th" => tones.bold = true,
        b"code" | b"kbd" | b"samp" | b"tt" => (tones.code, tones.family) = (true, 0),
        // A program is not set in the letters of what is around it.
        b"pre" => tones.family = 0,
        b"s" | b"strike" | b"del" => tones.struck = true,
        b"center" | b"figcaption" | b"caption" => style.align = Align::Middle,
        // The lists of the contents have no marks of their own.
        b"nav" => style.unmarked = true,
        b"ul" | b"ol" => style.unmarked &= outer.unmarked,
        _ => {}
    }
    match tag.attribute("align") { Some(b"center") => style.align = Align::Middle, Some(b"right") => style.align = Align::Right, Some(b"left" | b"justify") => style.align = Align::Own, _ => {} }
    style
}

/// Whether an element says it is one of these, by its `epub:type` or its `role`.
pub fn typed(tag: &Tag, names: &[&str]) -> bool {
    let is = |value: &[u8]| value.split(|b| b.is_ascii_whitespace()).any(|word| names.iter().any(|name| word == name.as_bytes()));
    tag.attributes().any(|(name, value)| (name == b"epub:type" || name == b"role") && is(value))
}

fn digits(text: &[u8]) -> Option<u32> { core::str::from_utf8(text).ok()?.trim().parse().ok() }

/// An attribute's value on one line.
pub fn string(bytes: &[u8]) -> String { let mut out = String::new(); add(&mut out, &html::decode_entities(&String::from_utf8_lossy(&bytes[..bytes.len().min(crate::flow::STRING * 2)]))); out.truncate(out.trim_end().len()); out }

/// Whether the text of a link whose tag is at `at` is the mark of a note: a number in brackets, or a sign.
pub fn is_mark(bytes: &[u8], at: usize) -> bool {
    let mut reader = Reader::within(bytes, at, bytes.len().min(at + 1024));
    let mut text = String::new();
    while let Some(event) = reader.next() {
        match event { Event::Text(part) => text.push_str(&String::from_utf8_lossy(part)), Event::End(name) if local(name) == b"a" => break, _ => {} }
    }
    let (text, sign) = (text.trim(), |ch: char| matches!(ch, '*' | '†' | '‡'));
    let mark = text.trim_matches(['[', ']', '(', ')', '{', '}']);
    !mark.is_empty() && mark.chars().count() <= MARK && (mark.len() < text.len() && mark.chars().all(|ch| ch.is_ascii_digit() || sign(ch)) || mark.chars().all(sign))
}

/// What the head of a document says of its style: where each sheet is, a link's tag or a text of its own from and to, in
/// their order; and where the body begins.
pub enum Sheet { Linked(usize), Own(usize, usize) }
pub fn head(bytes: &[u8]) -> (Vec<Sheet>, usize) {
    let mut reader = Reader::new(bytes);
    let (mut sheets, mut own, mut body) = (Vec::new(), None, 0);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) if local(tag.name).eq_ignore_ascii_case(b"body") => { body = reader.start; break; }
            Event::Start(tag) => match local(tag.name) {
                b"link" => {
                    let kinds = tag.attribute("rel").unwrap_or(b"");
                    if has(kinds, b"stylesheet") && !has(kinds, b"alternate") { sheets.push(Sheet::Linked(reader.start)); }
                }
                b"style" if !tag.empty => own = Some(reader.at()),
                _ => {}
            },
            Event::End(name) => match local(name) {
                b"style" => if let Some(from) = own.take() { sheets.push(Sheet::Own(from, reader.start)); },
                b"head" => body = reader.at(),
                _ => {}
            },
            _ => {}
        }
    }
    (sheets, body)
}

/// Whether a list of words has this one.
pub fn has(words: &[u8], word: &[u8]) -> bool { words.split(|b| b.is_ascii_whitespace()).any(|one| one.eq_ignore_ascii_case(word)) }
