//! A web page gone through from its first tag to its last (258-APP-0353): what each tag ends that nobody ended, as the HTML
//! standard has it (WHATWG, 13.2.6) in what a text shows of it, how words look by the tags and the page's own styles, and
//! paragraphs in their lists, quotes and tables. Nothing outside the page is looked for (MC-11.5). No system calls: tested on
//! the host by tests/write_web_host.rs.
use super::grid::{Grid, Part, Spot};
use super::lists::{self, Lead};
use super::tags::{spoken, value, Name, Tag, Token, Tokens};
use crate::doc::*;
use crate::site::{Site, WIDEST};
use crate::signs::Signs;
use crate::containers::levels;
use crate::editing::{weight, ROOM};
use crate::attributes::{spread, walls, Attributes};
use crate::pose::Pose;
use crate::hypertext::{harmless, standing, HEAD, NUMBER, ON, REFER, STANDS, BOX};
use crate::office;
use crate::pictures::{self, Wide};
use crate::stops::Stops;
use crate::styles::{allowed, from_between, from_points, Font, Says as Stands, APART, SIZES};
use crate::walls::Known;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use mind::charset::Charset;
use mind::css::{self, number, Element, Raised, Says, Sheets, White};
use mind::mime::base64_decode_tolerant;

/// Elements, containers and tags of looks that stand in one another, at most: what is deeper is of the last one.
const DEEPEST: usize = 256;
const CONTAINERS: usize = 32;
const STYLED: usize = 24;
/// The most bytes of all pictures that are within the page.
const PICTURES: usize = 32 << 20;
/// A title's place among the headings.
const TITLE: u8 = 7;
/// After the levels of a list of contents.
const CAPTION: u8 = TITLE + 7;

/// What an element is to the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Inline, /** Its look goes on past the blocks it stands in until it is ended. */ Styled,
    Block, Paragraph, Heading(u8), List(bool), Item, Terms, Term, Meaning, Quote, Pre,
    Table, Caption, Part(Part), Row, Cell(bool),
    // These hold nothing.
    Rule, Break, Image, Input, Nothing,
    /** Not shown, and what is said of it. */ Hidden(&'static str), /** With tags of another language in it. */ Foreign(&'static str), /** How a word is read. */ Reading,
}

fn role(name: &str) -> Role {
    match name {
        "a" | "b" | "big" | "code" | "em" | "font" | "i" | "nobr" | "s" | "small" | "strike" | "strong" | "tt" | "u" => Role::Styled,
        "html" | "body" | "address" | "article" | "aside" | "center" | "details" | "dialog" | "div" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "header" | "hgroup" | "legend" | "main" | "nav" | "search" | "section" | "summary" => Role::Block,
        "p" => Role::Paragraph,
        "h1" => Role::Heading(1), "h2" => Role::Heading(2), "h3" => Role::Heading(3), "h4" => Role::Heading(4), "h5" => Role::Heading(5), "h6" => Role::Heading(6),
        "ul" | "menu" | "dir" => Role::List(false), "ol" => Role::List(true), "li" => Role::Item,
        "dl" => Role::Terms, "dt" => Role::Term, "dd" => Role::Meaning,
        "blockquote" => Role::Quote, "pre" | "listing" | "xmp" | "plaintext" => Role::Pre,
        "table" => Role::Table, "caption" => Role::Caption, "tr" => Role::Row, "th" => Role::Cell(true), "td" => Role::Cell(false),
        "thead" => Role::Part(Part::Head), "tbody" => Role::Part(Part::Body), "tfoot" => Role::Part(Part::Foot),
        "hr" => Role::Rule, "br" => Role::Break, "img" | "image" => Role::Image, "input" => Role::Input,
        "head" | "meta" | "link" | "base" | "area" | "basefont" | "bgsound" | "col" | "colgroup" | "embed" | "frame" | "frameset" | "keygen" | "param" | "source" | "track" | "wbr" | "option" | "optgroup" => Role::Nothing,
        "script" | "style" | "title" | "noembed" | "noframes" | "template" | "rp" => Role::Hidden(""),
        "select" | "button" | "datalist" | "textarea" | "progress" | "meter" => Role::Hidden("controls of forms"),
        "video" => Role::Hidden("videos"), "audio" => Role::Hidden("sounds"), "canvas" => Role::Hidden("drawings"), "iframe" => Role::Hidden("other pages in frames"),
        "svg" => Role::Foreign("drawings"), "math" => Role::Foreign("formulas"),
        "rt" => Role::Reading,
        _ => Role::Inline,
    }
}

/// Whether a tag within a drawing or a formula says that it was not ended.
fn breaks_out(name: &str) -> bool { matches!(role(name), Role::Block | Role::Heading(_) | Role::List(_) | Role::Item | Role::Terms | Role::Term | Role::Meaning | Role::Quote | Role::Table | Role::Paragraph | Role::Pre | Role::Rule | Role::Break) || matches!(name, "b" | "big" | "code" | "em" | "i" | "img" | "s" | "small" | "span" | "strong" | "strike" | "sub" | "sup" | "tt" | "u") }

/// How words look where the page is now.
#[derive(Clone, Copy)]
struct Style { marks: Marks, colour: Option<[u8; 3]>, behind: Option<[u8; 3]>, font: Option<Font>, size: Option<u16>, apart: Option<i16>, link: Id, align: Align, /** A heading's level, `TITLE`, `TITLE` and the levels of a list of contents, `CAPTION`, or 0. */ head: u8, white: White, hidden: bool }
const PLAIN: Style = Style { marks: 0, colour: None, behind: None, font: None, size: None, apart: None, link: 0, align: Align::Own, head: 0, white: White::Folded, hidden: false };

/// What an element says of that.
#[derive(Clone, Copy, Default)]
struct Own { on: Marks, off: Marks, colour: Option<Option<[u8; 3]>>, behind: Option<Option<[u8; 3]>>, font: Option<Font>, size: Option<u16>, apart: Option<i16>, link: Option<Id>, align: Option<Align>, head: Option<u8>, white: Option<White>, hidden: bool, /** What a paragraph of our own page says of itself. */ stands: Stands, /** And which of `Walk::stops` it has. */ stops: u32, /** And which of `Walk::names`. */ name: u32, /** The lines around it, and its ground. */ walls: Id }
impl Own {
    fn over(&self, outer: Style) -> Style {
        Style { marks: outer.marks & !self.off | self.on, colour: self.colour.unwrap_or(outer.colour), behind: self.behind.unwrap_or(outer.behind), font: self.font.or(outer.font), size: self.size.or(outer.size), apart: self.apart.or(outer.apart), link: self.link.unwrap_or(outer.link), align: self.align.unwrap_or(outer.align), head: self.head.unwrap_or(outer.head), white: self.white.unwrap_or(outer.white), hidden: outer.hidden | self.hidden }
    }
}

struct Open { name: Name, role: Role, element: Element, own: Own, style: Style, /** The containers around it. */ frames: usize, /** The paragraphs before it. */ before: usize, /** Of all that were opened, which it is. */ nth: u32, /** It is there, with its list or its cells. */ whole: bool, /** What its tag says, for one that is opened again and again. */ said: u32, page_after: bool, /** What is in it is notes. */ noted: bool, /** Its tag says how it looks. */ styled: bool }
impl Open {
    /// What is within it ends with it, and nothing in it ends what is around it.
    fn holds(&self) -> bool { matches!(self.role, Role::Table | Role::Cell(_) | Role::Caption) || matches!(self.name.as_str(), "object" | "applet" | "marquee" | "template") }
}

struct List { id: Id, numbers: bool, signs: Id, next: u32, from: u32, last: Option<Item>, /** The last term has its meaning. */ meant: bool }

struct Table { id: Id, /** The containers around it. */ depth: usize, /** The paragraphs before it. */ before: usize, grid: Grid, spread: Id, /** Something says that it is one to be read. */ told: bool, /** Another stands in it, or it says that it only puts things beside each other. */ layout: bool }

/// A paragraph being read.
struct Current { rich: Rich, kind: Kind, info: String, align: Align, page: Opens, /** A space met that no word follows yet. */ space: Option<Look>, breaks: u32, broken: Look, marks: Vec<(usize, String)>, holder: u32, /** In a `<p>` or a `<div>` of its own. */ own: bool, paragraph: bool, stands: Stands, stops: u32, name: u32, walls: Id }

/// A paragraph with what is known of its place in the page.
#[derive(Default)]
pub struct Draft { pub paragraph: Paragraph, /** The names of places in it. */ pub marks: Vec<(usize, String)>, /** The element it stands in. */ pub holder: u32, /** It may be an item of a list of Word's. */ pub lead: Option<Lead>, /** Its container has nothing in it. */ blank: bool }

/// A drawing or a formula; `same`: others of its name in it; `inside`: what may have tags of the page in it, and others of that name.
struct Foreign { name: Name, same: usize, inside: Option<(Name, usize)>, /** Its words are read, and what it says of itself in TeX. */ read: bool, words: String, tex: Option<String> }

pub struct Walk<'a> {
    pub document: Document, pub drafts: Vec<Draft>,
    /** The numbers of cells' looks. */ looks: Known, /** The boxes of our own page, by their names. */ boxes: BTreeMap<String, Id>, open: Vec<Open>, within: Vec<Frame>, current: Option<Current>, lists: Vec<List>, tables: Vec<Table>,
    /** The stops of tabs that paragraphs have; the first are none. */ stops: Vec<Stops>, /** What references call them, in the same way. */ names: Vec<String>,
    sheets: Sheets, active: Vec<u16>, /** The next text is a sheet of styles. */ sheet: bool, mono: Vec<u32>,
    /** The names of places that no paragraph has yet. */ pending: Vec<String>, page: Opens, foreign: Option<Foreign>, /** Elements deeper than are known of. */ deeper: usize,
    count: u32, weight: usize, titled: bool, /** The page was written by `write`. */ pub exact: bool, base: Option<String>, russian: bool,
    /** The lists whose items stand apart, those whose items are notes, and the links that lead to notes. */ pub loose: BTreeSet<Id>, pub noted: BTreeSet<Id>, pub leading: BTreeSet<Id>, /** Lists that Google Docs has beside those they are in, and what the paragraph that begins says of its list. */ pub leads: BTreeMap<Id, Lead>, lead: Option<Lead>, /** A `<pre>` was just begun. */ first: bool, /** Pictures within the page, by how it has them. */ known: BTreeMap<&'a str, Option<usize>>, pub pictures: Vec<Vec<u8>>, held: usize,
}

const MONO: [&str; 18] = ["monospace", "ui-monospace", "courier", "courier new", "consolas", "menlo", "monaco", "lucida console", "sfmono-regular", "sf mono", "liberation mono", "dejavu sans mono", "source code pro", "roboto mono", "fira code", "fira mono", "ubuntu mono", "jetbrains mono"];

fn digits(text: &str) -> Option<u32> { let text = text.trim_start(); let text = text.strip_prefix('+').unwrap_or(text); let end = text.bytes().position(|byte| !byte.is_ascii_digit()).unwrap_or(text.len()); if end == 0 { None } else { Some(text[..end].parse().unwrap_or(u32::MAX)) } }
/// White as paper, more or less.
fn pale(colour: [u8; 3]) -> bool { colour.iter().all(|&part| part >= 0xE0) }
fn painted(paint: css::Paint) -> Option<[u8; 3]> { paint.filter(|colour| *colour != [0; 3]) }
fn sided(align: css::Align) -> Align { match align { css::Align::Left => Align::Left, css::Align::Middle => Align::Centre, css::Align::Right => Align::Right, css::Align::Both => Align::Both } }
fn blank(text: &str) -> bool { text.chars().all(|c| c == ' ' || c == '\u{A0}') }

impl<'a> Walk<'a> {
    pub fn new() -> Self {
        Self {
            document: Document::default(), drafts: Vec::new(), looks: Known::default(), boxes: BTreeMap::new(), open: Vec::new(), within: Vec::new(), current: None, lists: Vec::new(), tables: Vec::new(), stops: alloc::vec![None], names: alloc::vec![String::new()], sheets: Sheets::default(), active: Vec::new(), sheet: false,
            mono: MONO.iter().map(|name| number(0, name.as_bytes())).collect(), pending: Vec::new(), page: Opens::default(), foreign: None, deeper: 0, count: 0, weight: 0, titled: false, exact: false, base: None, russian: false, loose: BTreeSet::new(), noted: BTreeSet::new(), leading: BTreeSet::new(), leads: BTreeMap::new(), lead: None, first: false, known: BTreeMap::new(), pictures: Vec::new(), held: 0,
        }
    }

    /// Goes through the page. Err: it is more than there is room for.
    pub fn go(&mut self, text: &'a str) -> Result<(), ()> {
        let mut tokens = Tokens::new(text);
        while let Some(token) = tokens.next() {
            match token {
                Token::Words(words, coded) => {
                    let words = if core::mem::take(&mut self.first) { words.strip_prefix("\r\n").or_else(|| words.strip_prefix(['\n', '\r'])).unwrap_or(words) } else { words };
                    if self.sheet { let sheet = self.sheets.add(words.as_bytes()); self.active.push(sheet); }
                    else if let Some(foreign) = &mut self.foreign { if foreign.read { foreign.hears(words); } }
                    else if self.style().hidden {}
                    else if coded { spoken(words, false, &mut |piece| self.words(piece)); }
                    else { self.words(words); }
                    self.sheet = false;
                }
                Token::Begins(tag) => { (self.sheet, self.first) = (false, false); self.begins(&tag, tokens.xml); }
                Token::Ends(name) => { (self.sheet, self.first) = (false, false); self.ends(name); }
            }
            tokens.foreign = self.foreign.is_some();
            if self.weight > ROOM { return Err(()); }
        }
        self.pop_to(0, false);
        self.flush();
        Ok(())
    }

    fn style(&self) -> Style { self.open.last().map_or(PLAIN, |open| open.style) }
    fn in_pre(&self) -> bool { self.open.iter().rev().take_while(|open| !open.holds()).any(|open| open.role == Role::Pre) }
    fn left(&mut self, what: &str) { if !what.is_empty() { leave(&mut self.document.source.beside, what); } }

    // --- Words ---

    fn look(&self) -> Look {
        let Style { marks, colour, behind, font, size, apart, link, .. } = self.style();
        // What is white on a colour of its own would not be seen on paper.
        Look { marks, colour: colour.filter(|&colour| behind.is_some() || !pale(colour)), behind, font: font.filter(|_| marks & CODE == 0), size, apart, link, ..Look::default() }
    }

    // The page that begins with a tag, and its paper in a page written here.
    fn sheet(&self, tag: &Tag) -> Opens { tag.get(ON).filter(|_| self.exact).and_then(|words| crate::attributes::read(&alloc::format!("{{{words}}}"))).map_or(Opens::page(), |(said, _)| said.page.or(&Opens::page())) }
    fn begun(&mut self) -> &mut Current {
        if self.current.is_none() {
            self.stray();
            let style = self.style();
            let block = self.open.iter().rev().find(|open| !matches!(open.role, Role::Inline | Role::Styled | Role::Reading));
            let own = block.is_some_and(|open| (open.role == Role::Paragraph || open.name.as_str() == "div") && open.before == self.drafts.len());
            let paragraph = block.is_some_and(|open| open.role == Role::Paragraph && !(self.exact && open.styled));
            let (stands, stops, name, walls) = block.map_or((Stands::default(), 0, 0, 0), |open| (open.own.stands, open.own.stops, open.own.name, open.own.walls));
            let holder = self.open.iter().rev().find(|open| matches!(open.role, Role::Item | Role::Meaning | Role::Cell(_)) || matches!(open.name.as_str(), "div" | "section" | "aside" | "article" | "footer" | "main")).map_or(0, |open| open.nth);
            let kind = if self.in_pre() { Kind::Code } else { match style.head { 0 => Kind::Body, TITLE => Kind::Title, CAPTION => Kind::Caption, level if level > TITLE => Kind::Contents(level - TITLE), level => Kind::Heading(level) } };
            self.current = Some(Current { rich: Rich::default(), kind, info: String::new(), align: style.align, page: core::mem::take(&mut self.page), space: None, breaks: 0, broken: Look::default(), marks: core::mem::take(&mut self.pending).into_iter().map(|name| (0, name)).collect(), holder, own, paragraph, stands, stops, name, walls });
        }
        self.current.get_or_insert_with(|| unreachable!())
    }

    fn words(&mut self, text: &str) {
        let white = if self.current.as_ref().is_some_and(|current| current.kind == Kind::Code) || self.in_pre() { None } else { Some(self.style().white) };
        let mut from = 0;
        for (at, c) in text.char_indices() {
            if !(c.is_ascii_whitespace() || c.is_control() || matches!(c, OBJECT | HARD | '\u{2029}') || c == '\u{A0}' && white.is_none()) { continue; }
            self.put(&text[from..at]);
            from = at + c.len_utf8();
            match (c, white) {
                (OBJECT, _) => self.put("\u{FFFD}"),
                ('\r', _) if text[from..].starts_with('\n') => {}
                ('\n' | '\r', None) => self.put("\n"),
                ('\t', None) => self.put("\t"),
                (' ' | '\u{A0}' | HARD | '\u{2029}', None) => self.put(" "),
                ('\n' | '\r', Some(White::Kept | White::Lines)) => self.broken(),
                ('\t', Some(White::Kept)) => self.put("\t"),
                (' ', Some(White::Kept)) => self.put(" "),
                (c, Some(_)) if c.is_ascii_whitespace() || !c.is_control() => self.space(),
                // Letters of Windows-1252 that were taken for those of Latin-1.
                ('\u{80}'..='\u{9F}', _) => if let Some(c) = Charset::Windows1252.letter(c as u8) { self.put(c.encode_utf8(&mut [0; 4])); },
                _ => {}
            }
        }
        self.put(&text[from..]);
    }

    fn space(&mut self) {
        let look = self.look();
        if let Some(current) = &mut self.current { if current.breaks == 0 && !current.rich.text.is_empty() && current.space.is_none() { current.space = Some(look); } }
    }

    fn put(&mut self, text: &str) {
        if text.is_empty() { return; }
        // Two ends of a line and more part paragraphs.
        if self.current.as_ref().is_some_and(|current| current.breaks > 1 && !current.rich.text.is_empty() && matches!(current.kind, Kind::Body)) { self.flush(); }
        let look = self.look();
        let current = self.begun();
        if current.kind == Kind::Code { current.rich.push(text, Look::default()); return; }
        if current.breaks > 0 && !current.rich.text.is_empty() { let look = current.broken; current.rich.push("\u{2028}", look); }
        current.breaks = 0;
        if let Some(look) = current.space.take() { current.rich.push(" ", look); }
        current.rich.push(text, look);
    }

    // The writer ended the line.
    fn broken(&mut self) {
        if self.in_pre() { return self.put("\n"); }
        let look = Look { object: 0, ..self.look() };
        let current = self.begun();
        (current.space, current.broken) = (None, look);
        current.breaks += 1;
    }

    fn object(&mut self, thing: Thing) { let object = self.document.thing(thing); self.object_of(object); }
    fn object_of(&mut self, object: Id) {
        let look = self.look();
        // It stands as a word does.
        self.put("\u{FFFD}");
        let Some(current) = &mut self.current else { return };
        current.rich.text.pop();
        if let Some(run) = current.rich.runs.last_mut() { run.len -= '\u{FFFD}'.len_utf8() as u32; }
        if current.rich.runs.last().is_some_and(|run| run.len == 0) { current.rich.runs.pop(); }
        current.rich.push("\u{FFFC}", Look { object, marks: look.marks & !CODE, ..look });
    }

    /// The paragraph read ends.
    fn flush(&mut self) {
        let Some(mut current) = self.current.take() else { return };
        let empty = if current.kind == Kind::Code {
            if current.rich.text.ends_with('\n') { let end = current.rich.text.len() - 1; current.rich = current.rich.part(0..end); }
            false
        } else { blank(&current.rich.text) };
        if empty {
            // One line that was left empty on purpose is one here.
            if !(current.own && matches!(current.kind, Kind::Body | Kind::Contents(_) | Kind::Caption) && (current.breaks > 0 || !current.rich.text.is_empty())) {
                self.page = current.page.or(&self.page);
                self.pending = current.marks.into_iter().map(|(_, name)| name).chain(core::mem::take(&mut self.pending)).collect();
                return;
            }
            current.rich = Rich::default();
        }
        if current.paragraph && current.kind == Kind::Body { if let Some(Frame::Item(item)) = self.within.last() { self.loose.insert(item.list); } }
        if !self.exact && matches!(current.kind, Kind::Title | Kind::Heading(_)) { self.unhooked(&mut current.rich, &mut current.marks); }
        tidy(&mut current.rich);
        let mut paragraph = Paragraph { kind: current.kind, rich: current.rich, align: current.align, page: current.page, own: current.stands, stops: self.stops.get(current.stops as usize).cloned().flatten(), name: self.names.get_mut(current.name as usize).map(core::mem::take).unwrap_or_default().into(), info: current.info.into(), walls: current.walls, ..Paragraph::default() };
        if !crate::walls::takes(&paragraph) { paragraph.walls = 0; }
        self.draft(Draft { paragraph, marks: current.marks, holder: current.holder, ..Draft::default() });
    }
    // A heading that leads to itself has a sign for that.
    fn unhooked(&self, rich: &mut Rich, marks: &mut [(usize, String)]) {
        let sign = |text: &str, look: Look| text.trim().chars().all(|c| matches!(c, '¶' | '#' | '§' | '🔗' | '\u{FE0F}')) && matches!(self.document.get(look.link), Some(Thing::Link { to, .. }) if to.starts_with('#'));
        let cuts: Vec<_> = rich.spans().filter(|(range, look)| look.object == 0 && look.link != 0 && sign(&rich.text[range.clone()], *look)).map(|(range, _)| range).collect();
        for mut cut in cuts.into_iter().rev() {
            // With the space between it and the words.
            if cut.start == 0 { cut.end += rich.text[cut.end..].len() - rich.text[cut.end..].trim_start_matches(' ').len(); } else if cut.end == rich.text.len() { cut.start = rich.text[..cut.start].trim_end_matches(' ').len(); }
            if cut.len() == rich.text.len() { continue; }
            for (at, _) in marks.iter_mut() { if *at >= cut.end { *at -= cut.len(); } else if *at > cut.start { *at = cut.start; } }
            rich.replace(cut, &Rich::default());
        }
    }
    fn draft(&mut self, mut draft: Draft) {
        draft.paragraph.within = self.within.clone();
        // What stands in an item yet may be a note: that is seen at the end.
        let close = draft.paragraph.own.close;
        draft.paragraph.own = Stands { close, ..allowed(&draft.paragraph, draft.paragraph.own) };
        draft.lead = self.lead.take();
        draft.marks.extend(core::mem::take(&mut self.pending).into_iter().map(|name| (0, name)));
        self.weight += weight(core::slice::from_ref(&draft.paragraph));
        self.drafts.push(draft);
    }
    // A container with nothing in it has an empty paragraph.
    fn hollow(&mut self, before: usize) { if self.drafts.len() == before { self.draft(Draft { blank: true, ..Draft::default() }); } }

    // --- Elements ---

    // Words straight in a list, or another list there, are of its last item.
    fn stray(&mut self) {
        let Some(open) = self.open.iter().rev().find(|open| !matches!(open.role, Role::Inline | Role::Styled)) else { return };
        if !open.whole || !matches!(open.role, Role::List(_)) { return; }
        let Some(item) = self.lists.last().and_then(|list| list.last) else { return };
        self.push(Name::of("li"), Role::Item, Element::default(), Own::default());
        self.enter(Frame::Item(item));
    }
    fn enter(&mut self, frame: Frame) { if self.within.len() < CONTAINERS { self.within.push(frame); } }

    fn push(&mut self, name: Name, role: Role, element: Element, own: Own) {
        let style = own.over(self.style());
        self.count += 1;
        self.open.push(Open { name, role, element, own, style, frames: self.within.len(), before: self.drafts.len(), nth: self.count, whole: false, said: 0, page_after: false, noted: false, styled: false });
    }

    // The elements from `at` on end; `again`: looks that were not ended go on.
    fn pop_to(&mut self, at: usize, again: bool) {
        let mut styled = Vec::new();
        while self.open.len() > at {
            let Some(one) = self.open.pop() else { break };
            if one.holds() { styled.clear(); }
            if one.role == Role::Styled && again { if self.open.len() > at { styled.push(one); } continue; }
            self.closed(one);
        }
        for mut one in styled.into_iter().rev() {
            one.style = one.own.over(self.style());
            (one.frames, one.before) = (self.within.len(), self.drafts.len());
            self.open.push(one);
        }
    }

    // What the end of an element does; it is not among those open any more.
    fn closed(&mut self, one: Open) {
        if one.style.hidden { return; }
        match one.role {
            Role::Inline => match one.name.as_str() { "q" => { let quote = self.quote(&one, true); self.word(one.style, quote); } _ => {} },
            Role::Reading => self.word(one.style, ")"),
            Role::Styled => {}
            _ => {
                if self.in_pre() && one.role != Role::Pre && !one.whole { self.line(); return; }
                self.flush();
                self.lead = None;
                match one.role {
                    Role::Item if one.whole => self.hollow(one.before),
                    Role::Block if self.within.len() > one.frames => self.hollow(one.before),
                    Role::Quote if self.within.len() > one.frames => self.hollow(one.before),
                    Role::Cell(_) if one.whole => self.hollow(one.before),
                    Role::List(_) | Role::Terms if one.whole => { self.lists.pop(); }
                    Role::Table if one.whole => self.table_ends(),
                    _ => {}
                }
                self.within.truncate(one.frames);
                if one.page_after { self.page = self.page.or(&Opens::page()); }
            }
        }
    }
    // A sign of the page's look, in the look of the element.
    fn word(&mut self, style: Style, word: &str) {
        self.open.push(Open { name: Name::default(), role: Role::Inline, element: Element::default(), own: Own::default(), style, frames: self.within.len(), before: 0, nth: 0, whole: false, said: 0, page_after: false, noted: false, styled: false });
        self.put(word);
        self.open.pop();
    }
    fn quote(&self, one: &Open, end: bool) -> &'static str {
        let inner = self.open.iter().any(|open| open.name == one.name && open.nth != one.nth);
        match (self.russian, inner, end) { (true, false, false) => "«", (true, false, true) => "»", (true, true, false) => "„", (true, true, true) => "“", (false, false, false) => "“", (false, false, true) => "”", (false, true, false) => "‘", (false, true, true) => "’" }
    }
    // In lines as they are a block begins one and ends it.
    fn line(&mut self) { if self.current.as_ref().is_some_and(|current| !current.rich.text.is_empty() && !current.rich.text.ends_with('\n')) { self.put("\n"); } }

    /// The nearest open element that `of` is true of, within what holds what is in it; `stops`: nor past these.
    fn near(&self, of: impl Fn(&Open) -> bool, stops: impl Fn(&Open) -> bool) -> Option<usize> {
        for (at, open) in self.open.iter().enumerate().rev() { if of(open) { return Some(at); } if open.holds() || stops(open) { return None; } }
        None
    }
    fn table_at(&self) -> Option<usize> { self.open.iter().rposition(|open| open.role == Role::Table) }

    // What a tag ends before it begins.
    fn ends_for(&mut self, role: Role, name: Name) {
        let special = |open: &Open| !matches!(open.role, Role::Inline | Role::Styled | Role::Paragraph | Role::Reading) && !matches!(open.name.as_str(), "address" | "div");
        match role {
            Role::Styled => {
                if matches!(name.as_str(), "a" | "nobr") { if let Some(at) = self.near(|open| open.name == name, |_| false) { self.unstyled(at); } }
                return;
            }
            Role::Item => if let Some(at) = self.near(|open| open.role == Role::Item, special) { self.pop_to(at, true); },
            Role::Term | Role::Meaning => if let Some(at) = self.near(|open| matches!(open.role, Role::Term | Role::Meaning), special) { self.pop_to(at, true); },
            Role::Reading => { if let Some(at) = self.open.iter().rposition(|open| open.role == Role::Reading).filter(|&at| at + 1 == self.open.len()) { self.pop_to(at, true); } return; }
            Role::Heading(_) => if self.open.last().is_some_and(|open| matches!(open.role, Role::Heading(_))) { let at = self.open.len() - 1; self.pop_to(at, true); },
            Role::Block | Role::Paragraph | Role::List(_) | Role::Terms | Role::Quote | Role::Pre | Role::Table | Role::Rule => {}
            _ => return,
        }
        if let Some(at) = self.near(|open| open.role == Role::Paragraph, |open| open.name.as_str() == "button") { self.pop_to(at, true); }
    }

    // The look of an element ends, whatever was opened after it goes on.
    fn unstyled(&mut self, at: usize) {
        self.open.remove(at);
        for nth in at..self.open.len() { let outer = nth.checked_sub(1).map_or(PLAIN, |nth| self.open[nth].style); self.open[nth].style = self.open[nth].own.over(outer); }
    }

    fn begins(&mut self, tag: &Tag<'a>, xml: bool) {
        let name = tag.name.as_str();
        if let Some(foreign) = &mut self.foreign {
            if foreign.inside.is_some() || !breaks_out(name) { foreign.begins(tag); return; }
            self.foreign_ends();
        }
        let role = role(name);
        if role == Role::Nothing { return self.nothing(tag); }
        if matches!(name, "html" | "body") {
            if name == "html" { if let Some(speech) = tag.raw("lang").or(tag.raw("xml:lang")) { self.russian = speech.get(..2).is_some_and(|two| two.eq_ignore_ascii_case("ru")); } }
            if !self.open.iter().any(|open| open.name == tag.name) && self.open.len() < 2 && self.open.iter().all(|open| open.name.as_str() == "html") { let element = self.element(tag); self.push(tag.name, Role::Block, element, Own::default()); }
            return;
        }
        if matches!(role, Role::Caption | Role::Part(_) | Role::Row | Role::Cell(_)) { return self.of_table(tag, role); }
        self.ends_for(role, tag.name);
        let outer = self.style();
        if let Role::Foreign(what) = role { return self.drawn(tag, what, outer.hidden); }
        let (element, own, says) = self.said(tag, role);
        if says.page == Some(true) && !outer.hidden { self.page = self.sheet(tag); if role == Role::Break { return; } }
        let shown = !outer.hidden && !own.hidden;
        if !shown && !outer.hidden { if let Role::Hidden(what) = role { if name == "style" { self.sheet = !self.exact && tag.raw("media").is_none_or(|media| { let media = media.trim().to_ascii_lowercase(); media.is_empty() || (media.contains("all") || media.contains("screen")) && !media.contains('(') }); } self.left(what); } }
        let inline = matches!(role, Role::Inline | Role::Styled | Role::Reading | Role::Break | Role::Image | Role::Input | Role::Hidden(_));
        let pre = role != Role::Table && self.in_pre();
        if !inline && shown { if pre { self.line(); } else { self.flush(); } }
        match role {
            // At a paragraph's beginning one that ends what words flow around is no line.
            Role::Break => { if shown && !(tag.has("clear") && self.current.as_ref().is_none_or(|current| current.breaks == 0 && current.rich.text.is_empty())) { self.broken(); } return; }
            Role::Image => { if shown { self.image(tag); } return; }
            Role::Input => { if shown { self.input(tag); } return; }
            Role::Rule => {
                if shown && !pre { self.stray(); let page = core::mem::take(&mut self.page); self.draft(Draft { paragraph: Paragraph { kind: Kind::Rule, page, ..Paragraph::default() }, ..Draft::default() }); }
                if says.page_after == Some(true) && !outer.hidden { self.page = self.page.or(&Opens::page()); }
                return;
            }
            _ => {}
        }
        if role == Role::List(false) || role == Role::List(true) { if shown && !pre { self.stray(); } }
        if tag.empty && xml { if shown { self.named(tag); } return; }
        if self.open.len() >= DEEPEST && (outer.hidden || !matches!(role, Role::Hidden(_))) { if role != Role::Styled { self.deeper += 1; } return; }
        let mut said = 0;
        if role == Role::Styled {
            // The same tag, opened over and over and never ended, is there three times at most.
            said = tag.values().iter().fold(1u32, |sum, (name, value)| number(2, value.as_bytes()).wrapping_add(number(2, name.as_bytes())).wrapping_add(sum.wrapping_mul(31)));
            let after = self.open.iter().rposition(Open::holds).map_or(0, |at| at + 1);
            let same: Vec<usize> = (after..self.open.len()).filter(|&at| self.open[at].name == tag.name && self.open[at].said == said).collect();
            if same.len() >= 3 { self.unstyled(same[0]); }
            if self.open[after.min(self.open.len())..].iter().filter(|open| open.role == Role::Styled).count() >= STYLED { return; }
        }
        self.push(tag.name, role, element, own);
        let at = self.open.len() - 1;
        (self.open[at].said, self.open[at].page_after, self.open[at].styled) = (said, says.page_after == Some(true) && !inline, tag.has("style") || tag.has(STANDS));
        if !shown { return; }
        self.named(tag);
        if pre {
            // What stands in lines as they are may say what they are written in.
            if name == "code" { if let (Some(current), Some(info)) = (&mut self.current, language(tag)) { if current.info.is_empty() && blank(&current.rich.text) { current.info = info; } } }
            return;
        }
        match role {
            Role::List(numbers) => {
                let from = if numbers { tag.get("start").as_deref().and_then(digits).unwrap_or(1) } else { 1 };
                let signs = if self.exact { tag.get(STANDS).and_then(|words| crate::signs::read(&alloc::format!("{{{words}}}"))).map(|(signs, _)| signs) } else { lists::signs(tag, numbers) };
                self.list(numbers, from, signs);
                if let (Some(lead), Some(list)) = (lists::list(tag), self.lists.last()) { self.leads.insert(list.id, lead); }
                if noted(tag) || self.open.iter().any(|open| open.noted) { self.noted.extend(self.lists.last().map(|list| list.id)); }
            }
            Role::Paragraph => self.lead = lists::paragraph(tag),
            Role::Terms => self.list(false, 1, None),
            Role::Item => self.item(tag),
            Role::Term | Role::Meaning => self.term(role == Role::Term),
            Role::Quote => { let id = self.document.number(); self.enter(Frame::Quote(id)); }
            Role::Block if self.exact && name == "aside" => if let Some((one, _)) = tag.get(BOX).and_then(|name| crate::attributes::boxed(&alloc::format!("{{{}}}", tag.get(STANDS)?), &name)) {
                let id = self.document.thing(Thing::Box(one.clone()));
                self.boxes.insert(one.name, id);
                self.enter(Frame::Box(id));
            },
            Role::Pre => {
                self.first = matches!(name, "pre" | "listing");
                self.begun().info = language(tag).unwrap_or_default();
            }
            Role::Table => {
                let id = self.document.number();
                if let Some(around) = self.tables.last_mut() { around.layout = true; }
                let told = tag.raw("border").is_some_and(|border| border.trim() != "0");
                let spread = tag.get(STANDS).filter(|_| self.exact).map_or(0, |words| self.document.spreads(spread(&words)));
                self.tables.push(Table { id, depth: self.within.len(), before: self.drafts.len(), grid: Grid::default(), spread, told, layout: tag.is("role", &["presentation", "none"]) });
                self.open[at].whole = true;
            }
            Role::Reading => self.put("("),
            Role::Inline if name == "q" => { let quote = self.quote(&self.open[at], false); self.put(quote); }
            _ => {}
        }
        self.open[at].noted = matches!(role, Role::Block) && noted(tag);
    }

    fn list(&mut self, numbers: bool, from: u32, signs: Option<Signs>) {
        let (id, signs) = (self.document.number(), self.document.signed(signs, numbers, levels(&self.within)));
        self.lists.push(List { id, numbers, signs, next: from, from, last: None, meant: false });
        if let Some(open) = self.open.last_mut() { open.whole = true; }
    }
    // An item of the list around it, or of one of its own.
    fn item(&mut self, tag: &Tag) {
        let at = self.open.len() - 1;
        let listed = self.open[..at].iter().rev().find(|open| matches!(open.role, Role::List(_) | Role::Terms | Role::Cell(_) | Role::Quote | Role::Item | Role::Meaning)).is_some_and(|open| matches!(open.role, Role::List(_)) && open.whole);
        let id = self.document.number();
        let item = if listed {
            let value = tag.get("value").as_deref().and_then(digits);
            let fresh = self.document.last + 1;
            // Google Docs says it of each item.
            if let Some(list) = self.lists.last_mut().filter(|list| !self.exact && list.last.is_none()) { if let Some(signs) = lists::signs(tag, list.numbers) { list.signs = self.document.signed(Some(signs), list.numbers, levels(&self.within)); } }
            let Some(list) = self.lists.last_mut() else { return };
            // One with another number than the next begins a list.
            if let Some(value) = value.filter(|&value| list.numbers && value != list.next) { if list.last.is_some() { (list.id, self.document.last) = (fresh, fresh); } (list.from, list.next) = (value, value); }
            list.next = list.next.saturating_add(1);
            let item = Item { list: list.id, item: id, from: list.numbers.then_some(list.from), loose: false, ticked: None, signs: list.signs };
            list.last = Some(item);
            item
        } else { let list = self.document.number(); Item { list, item: id, from: None, loose: false, ticked: None, signs: 0 } };
        self.open[at].whole = self.within.len() < CONTAINERS;
        self.enter(Frame::Item(item));
    }
    // A term is an item with its meaning in it; a meaning without a term is a paragraph.
    fn term(&mut self, term: bool) {
        let at = self.open.len() - 1;
        if !self.open[..at].iter().rev().find(|open| matches!(open.role, Role::List(_) | Role::Terms | Role::Cell(_))).is_some_and(|open| open.role == Role::Terms && open.whole) { return; }
        let id = self.document.number();
        let Some(list) = self.lists.last_mut() else { return };
        if term && (list.last.is_none() || list.meant) { list.last = Some(Item { list: list.id, item: id, from: None, loose: false, ticked: None, signs: 0 }); }
        list.meant = !term;
        if let Some(item) = list.last { self.enter(Frame::Item(item)); }
    }

    // --- Tables ---

    fn of_table(&mut self, tag: &Tag<'a>, role: Role) {
        let Some(table) = self.table_at() else { return };
        // Elements that stand between a table and its rows end there.
        let above = |walk: &Self, of: &dyn Fn(Role) -> bool| walk.open.iter().rposition(|open| of(open.role)).filter(|&at| at > table);
        let keeps = match role {
            Role::Caption | Role::Part(_) => table,
            Role::Row => above(self, &|role| matches!(role, Role::Part(_))).unwrap_or(table),
            _ => match above(self, &|role| role == Role::Row) { Some(row) => row, None => {
                let part = above(self, &|role| matches!(role, Role::Part(_))).unwrap_or(table);
                self.pop_to(part + 1, false);
                self.row(Element::default(), Own::default(), Name::of("tr"));
                self.open.len() - 1
            } },
        };
        self.pop_to(keeps + 1, false);
        if self.open.len() >= DEEPEST { self.deeper += 1; return; }
        let (hidden, (element, mut own, says)) = (self.style().hidden, self.said(tag, role));
        if says.page == Some(true) && !hidden { self.page = self.sheet(tag); }
        if role == Role::Row { self.row(element, own, tag.name); self.named(tag); return; }
        let align = own.over(self.style()).align;
        if matches!(role, Role::Cell(_)) { own.align = Some(Align::Own); }
        if !hidden { self.flush(); }
        self.push(tag.name, role, element, own);
        if hidden || own.hidden { return; }
        let whole = self.open[table].whole;
        let looks = tag.get(STANDS).filter(|_| self.exact && matches!(role, Role::Cell(_))).map_or(0, |words| self.looks.id(&mut self.document, walls(&words)));
        let Some(table) = self.tables.last_mut().filter(|_| whole) else { return };
        match role {
            Role::Part(part) => table.grid.part(part),
            Role::Caption => table.told = true,
            Role::Cell(strong) => {
                let span = |name: &str| tag.get(name).as_deref().and_then(digits).map(|n| n.min(65534) as u16);
                table.told |= strong;
                table.grid.cell(span("rowspan").unwrap_or(1), span("colspan").unwrap_or(1), strong, align, looks);
                // Which of the grid's it is; its place is known when the table ends.
                let nth = table.grid.spots.len() as u32 - 1;
                let frame = Frame::Cell(Cell { table: table.id, row: nth, column: 0, down: 1, across: 1, head: false, align: Align::Own, face: 0, spread: 0, walls: 0 });
                let room = self.within.len() < CONTAINERS;
                if let Some(open) = self.open.last_mut() { open.whole = true; }
                if room { self.within.push(frame); }
            }
            _ => {}
        }
        self.named(tag);
    }
    fn row(&mut self, element: Element, own: Own, name: Name) {
        self.push(name, Role::Row, element, own);
        let whole = !self.style().hidden && self.table_at().is_some_and(|at| self.open[at].whole);
        if let Some(table) = self.tables.last_mut().filter(|_| whole) { table.grid.row(); }
    }

    fn table_ends(&mut self) {
        let Some(Table { id, depth, before, grid, spread, told, layout }) = self.tables.pop() else { return };
        let all = self.drafts.split_off(before.min(self.drafts.len()));
        let cell = |draft: &Draft| match draft.paragraph.within.get(depth) { Some(Frame::Cell(cell)) if cell.table == id => Some(cell.row as usize), _ => None };
        // What stands in it and in no cell stands before it, as browsers have it.
        let (mut own, other): (Vec<Draft>, Vec<Draft>) = all.into_iter().partition(|draft| cell(draft).is_some());
        self.drafts.extend(other);
        // One that only puts things beside each other is none.
        let layout = !self.exact && (grid.spots.len() < 2 || layout && !told);
        let settled = if layout || depth >= CONTAINERS { None } else { grid.settled(self.exact) };
        let Some((spots, more)) = settled else {
            for mut draft in own { if draft.blank && draft.paragraph.within.len() == depth + 1 { self.pending.extend(draft.marks.into_iter().map(|(_, name)| name)); continue; } draft.paragraph.within.remove(depth); self.drafts.push(draft); }
            return;
        };
        let frame = |spot: &Spot| Frame::Cell(Cell { table: id, row: spot.row, column: spot.column, down: spot.down, across: spot.across, head: spot.head, align: spot.align, face: 0, spread, walls: spot.walls });
        for draft in &mut own {
            let Some(spot) = cell(draft).and_then(|nth| spots.get(nth)) else { continue };
            draft.paragraph.within[depth] = frame(spot);
            // The head of a row is told by its letters.
            if spot.strong && !spot.head && !self.exact && matches!(draft.paragraph.kind, Kind::Body) { let end = draft.paragraph.rich.text.len(); draft.paragraph.rich.dress(0..end, |look| look.marks |= STRONG); }
        }
        let around = self.within[..depth.min(self.within.len())].to_vec();
        self.weight += more.len() * weight(&[Paragraph::default()]);
        own.extend(more.iter().map(|spot| Draft { paragraph: Paragraph { within: around.iter().copied().chain([frame(spot)]).collect(), ..Paragraph::default() }, blank: true, ..Draft::default() }));
        own.sort_by_key(|draft| match draft.paragraph.within.get(depth) { Some(Frame::Cell(cell)) => (cell.row, cell.column), _ => (0, 0) });
        // How all of a cell stands is said of the cell.
        let mut paragraphs: Vec<Paragraph> = own.iter_mut().map(|draft| core::mem::take(&mut draft.paragraph)).collect();
        office::narrowed(&mut paragraphs, depth);
        for (draft, paragraph) in own.iter_mut().zip(paragraphs) { draft.paragraph = paragraph; }
        self.drafts.extend(own);
    }

    // --- Ends ---

    fn ends(&mut self, name: Name) {
        if let Some(foreign) = &mut self.foreign {
            if foreign.ends(name) { self.foreign_ends(); }
            return;
        }
        let role = role(name.as_str());
        match role {
            Role::Break => { if !self.style().hidden { self.broken(); } return; }
            Role::Nothing | Role::Rule | Role::Image | Role::Input | Role::Foreign(_) => return,
            _ if matches!(name.as_str(), "html" | "body") => return,
            Role::Styled => { if let Some(at) = self.near(|open| open.name == name, |_| false) { self.unstyled(at); } return; }
            _ => {}
        }
        if self.deeper > 0 && !matches!(role, Role::Hidden(_)) { self.deeper -= 1; if !matches!(role, Role::Inline | Role::Reading) { if self.in_pre() { self.line(); } else { self.flush(); } } return; }
        let at = match role {
            Role::Heading(_) => self.near(|open| matches!(open.role, Role::Heading(_)), |_| false),
            Role::Item => self.near(|open| open.role == Role::Item, |open| matches!(open.role, Role::List(_))),
            Role::Table => self.table_at(),
            Role::Row | Role::Part(_) => { let table = self.table_at(); self.open.iter().rposition(|open| open.name == name).filter(|&at| table.is_some_and(|table| table < at)) }
            Role::Cell(_) | Role::Caption => self.near(|open| open.name == name, |_| false),
            Role::Inline | Role::Reading => self.near(|open| open.name == name, |open| !matches!(open.role, Role::Inline | Role::Styled | Role::Reading)),
            _ => self.near(|open| open.name == name, |_| false),
        };
        if let Some(at) = at { self.pop_to(at, !matches!(role, Role::Row | Role::Part(_))); }
    }

    // --- What a tag says ---

    fn element(&self, tag: &Tag) -> Element { Element::new(tag.name.as_str().as_bytes(), tag.raw("id").map(str::as_bytes), tag.raw("class").map(str::as_bytes)) }

    // How an element looks by what it is, by the sheets, and by its own style.
    fn said(&mut self, tag: &Tag, role: Role) -> (Element, Own, Says) {
        let (name, element) = (tag.name.as_str(), self.element(tag));
        let sheets = self.sheets.says(&self.active, self.open.iter().map(|open| open.element), &element);
        let own = tag.get("style").map_or(Says::default(), |style| Says::of(style.as_bytes()));
        let says = sheets.then(own);
        let mut it = Own { on: match name { "b" | "strong" | "dt" => STRONG, "i" | "em" | "cite" | "var" | "dfn" => EMPHASIS, "u" | "ins" => UNDERLINE, "s" | "strike" | "del" => STRUCK, "code" | "kbd" | "samp" | "tt" => CODE, "sup" => RAISED, "sub" => LOWERED, _ => 0 }, ..Own::default() };
        let line = matches!(role, Role::Inline | Role::Styled | Role::Reading);
        // Of a heading, whatever the page's design is, only what its own tag says; a table's head is bold anyway.
        let shaped = if matches!(role, Role::Heading(_)) { own } else { says };
        if let Some(on) = shaped.bold.filter(|_| !matches!(role, Role::Heading(_) | Role::Cell(true))) { if on && (line && self.style().head == 0 || !line || own.bold.is_some()) { it.on |= STRONG; } else if !on { it.on &= !STRONG; it.off |= STRONG; } }
        if let Some(on) = shaped.slanted { if on { it.on |= EMPHASIS; } else { it.on &= !EMPHASIS; it.off |= EMPHASIS; } }
        for (mark, says) in [(UNDERLINE, says.underlined), (STRUCK, says.struck)] { match says { Some(true) if name != "a" && (line || matches!(role, Role::Paragraph)) => it.on |= mark, Some(false) => it.on &= !mark, _ => {} } }
        if line {
            for (mark, says) in [(CAPITALS, says.capitals), (SMALL, says.small)] { match says { Some(true) => it.on |= mark, Some(false) => it.off |= mark, None => {} } }
            match says.raised { Some(Raised::Up) => it.on |= RAISED, Some(Raised::Down) => it.on |= LOWERED, _ => {} }
            if says.family.is_some_and(|names| names.iter().any(|name| *name != 0 && self.mono.contains(name))) { it.on |= CODE; }
        }
        // Colours of the page's design are none of the text's; those given to some of its words are.
        let dressed = matches!(name, "span" | "font" | "b" | "strong" | "i" | "em" | "u" | "ins" | "s" | "del" | "mark" | "small" | "big" | "q" | "cite" | "var");
        let colours = if dressed { says } else if name == "a" || self.exact && matches!(role, Role::Cell(_) | Role::Paragraph | Role::Heading(_)) { Says::default() } else { own };
        it.colour = colours.colour.map(painted);
        if name == "mark" { it.behind = Some(Some([255, 255, 0])); }
        if line { if let Some(behind) = colours.behind { it.behind = Some(behind.filter(|&colour| !pale(colour))); } }
        // Of another program's page the letters and their size are its design; ours says what the writer chose.
        if self.exact && name == "span" {
            for (what, said) in tag.get("style").iter().flat_map(|style| css::declared(style.as_bytes())) {
                let said = core::str::from_utf8(said).unwrap_or("");
                match what { b"font-family" => it.font = Some(if said.ends_with("sans-serif") { Font::Sans } else { Font::Serif }), b"font-size" => it.size = said.strip_suffix("pt").and_then(from_points).filter(|size| SIZES.contains(size)), b"letter-spacing" => it.apart = said.strip_suffix("pt").and_then(from_between).filter(|apart| APART.contains(apart)), _ => {} }
            }
        }
        // A number is counted here: its digits are not read.
        let number = tag.get(NUMBER).filter(|_| self.exact && name == "span" && !self.style().hidden).and_then(|of| crate::series::named(&of).filter(|name| *name == *of));
        // The sign of a box, which stands before the paragraph.
        if let Some(&id) = tag.get(BOX).filter(|_| self.exact && name == "span" && !self.style().hidden).and_then(|name| self.boxes.get(&name[..])) { self.object_of(id); }
        // So is what a reference says.
        let refer = tag.get(REFER).filter(|_| self.exact && name == "a" && !self.style().hidden).and_then(|said| { let (to, by) = said.split_once(' ')?; Some((String::from(to), crate::refers::WAYS.iter().find(|(.., name)| *name == by)?.0)) }).filter(|(to, _)| crate::refers::sound(to));
        let referred = refer.is_some();
        if let Some((to, by)) = refer { self.object(Thing::Refer { to, by, is: String::new() }); }
        if let Some(of) = &number { self.object(Thing::Nth { of: of.clone(), is: 0 }); }
        if self.exact && matches!(role, Role::Paragraph | Role::Heading(_)) {
            let Attributes { own: stands, stops, contents, name, walls, .. } = tag.get(STANDS).and_then(|words| standing(&words)).unwrap_or_default();
            it.stands = stands;
            it.walls = self.looks.boxed(&mut self.document, walls.on(&crate::walls::PLAIN));
            if contents > 0 && role == Role::Paragraph { it.head = Some(TITLE + contents); }
            if stops.is_some() { if self.stops.last() != Some(&stops) { self.stops.push(stops); } it.stops = self.stops.len() as u32 - 1; }
            if !name.is_empty() { self.names.push(name); it.name = self.names.len() as u32 - 1; }
        }
        if name == "font" {
            if let Some(colour) = tag.get("color") { let colour = colour.trim(); let hex = alloc::format!("#{colour}"); if let Some(paint) = css::colour(colour.as_bytes()).or_else(|| css::colour(hex.as_bytes())) { it.colour = Some(painted(paint)); } }
            if tag.raw("face").is_some_and(office::mono) { it.on |= CODE; }
        }
        if !line {
            let side = tag.raw("align").and_then(|side| match side.trim().to_ascii_lowercase().as_str() { "left" => Some(Align::Left), "center" | "middle" => Some(Align::Centre), "right" => Some(Align::Right), "justify" => Some(Align::Both), _ => None });
            it.align = own.align.map(sided).or_else(|| sheets.align.map(|align| match align { css::Align::Middle | css::Align::Right => sided(align), _ => Align::Own })).or(side.filter(|_| role != Role::Table));
            if name == "center" { it.align = it.align.or(Some(Align::Centre)); }
        }
        match role {
            Role::Heading(level) => { let title = level == 1 && !self.titled && tag.is("class", &["title"]); it.head = Some(if title { TITLE } else { level }); self.titled |= title; }
            Role::Paragraph if tag.is("class", &["title"]) && (self.exact || !self.titled) && self.style().head == 0 => { it.head = Some(TITLE); self.titled = true; }
            Role::Paragraph if tag.is("class", &["caption", "wp-caption-text"]) && self.style().head == 0 => it.head = Some(CAPTION),
            Role::Block if name == "figcaption" && self.style().head == 0 => it.head = Some(CAPTION),
            Role::Caption => it.head = Some(CAPTION),
            Role::List(_) | Role::Quote | Role::Terms | Role::Cell(_) => it.head = Some(0),
            Role::Table => { it.head = Some(0); it.align = Some(Align::Own); }
            _ => {}
        }
        it.white = says.white;
        // The lines of a list of contents are made from the headings, and so are their numbers.
        it.hidden = number.is_some() || referred || self.exact && name == "span" && tag.has(HEAD) || self.exact && name == "nav" || matches!(role, Role::Hidden(_)) || says.hidden == Some(true) || tag.has("hidden") && says.hidden != Some(false) || name == "dialog" && !tag.has("open") || tag.is("class", &["sr-only", "visually-hidden", "visuallyhidden", "screen-reader-text"]);
        if name == "a" && !referred { if let Some(to) = tag.get("href") { if let Some(to) = self.address(&to).filter(|to| harmless(to)) {
            let id = self.document.thing(Thing::Link { to, title: tag.get("title").map(words_of).unwrap_or_default() });
            if tag.is("role", &["doc-noteref"]) || tag.is("epub:type", &["noteref"]) || tag.is("class", &["footnote-ref", "footnote-reference", "noteref"]) || tag.has("data-footnote-ref") { self.leading.insert(id); }
            it.link = Some(id);
        } } }
        (element, it, says)
    }

    // The name of a place that a link may lead to.
    fn named(&mut self, tag: &Tag) {
        if self.style().hidden && tag.name.as_str() != "a" { return; }
        let mut names: Vec<String> = [tag.get("id"), if tag.name.as_str() == "a" { tag.get("name") } else { None }].into_iter().flatten().filter(|name| !name.is_empty()).collect();
        names.dedup();
        for name in names {
            match &mut self.current { Some(current) => { let at = current.rich.text.len(); current.marks.push((at, name)); } None => self.pending.push(name) }
        }
    }

    /// Where a link or a picture leads from the page; none if it leads nowhere.
    fn address(&self, to: &str) -> Option<String> {
        let to: String = to.trim_matches(|c: char| c.is_ascii_whitespace() || c.is_control()).chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect();
        if to.is_empty() { return None; }
        // Google Docs leads through a page of its own.
        if let Some(led) = to.strip_prefix("https://www.google.com/url?q=").map(|to| super::notes::unescaped(to.split('&').next().unwrap_or(""))).filter(|to| absolute(to)) { return Some(led); }
        Some(match &self.base { Some(base) if !to.starts_with('#') && !absolute(&to) => joined(base, &to), _ => to })
    }

    fn nothing(&mut self, tag: &Tag) {
        if self.style().hidden { return; }
        match tag.name.as_str() {
            "base" => if self.base.is_none() { self.base = tag.get("href").map(|to| String::from(to.trim())).filter(|to| absolute(to) && harmless(to)); },
            "meta" => self.exact |= tag.is("name", &["generator"]) && tag.raw("content") == Some(office::GENERATOR),
            "embed" => self.left("things of other programs"),
            "frame" => self.left("other pages in frames"),
            _ => {}
        }
    }

    fn drawn(&mut self, tag: &Tag, what: &'static str, hidden: bool) {
        let words = tag.get("alttext").filter(|words| !words.trim().is_empty());
        let read = !hidden && what == "formulas" && words.is_none();
        if !hidden && !read { match words { Some(words) => { self.words(&words); self.left(FORMULAS); } None => self.left(what) } }
        if !tag.empty { self.foreign = Some(Foreign { name: tag.name, same: 0, inside: None, read, words: String::new(), tex: None }); }
    }
    fn foreign_ends(&mut self) {
        let Some(foreign) = self.foreign.take().filter(|foreign| foreign.read) else { return };
        let words = words_of(foreign.tex.unwrap_or(foreign.words));
        if words.is_empty() { return; }
        self.words(&words);
        self.left(FORMULAS);
    }

    fn input(&mut self, tag: &Tag<'a>) {
        let kind = tag.get("type").unwrap_or_default().to_ascii_lowercase();
        match kind.as_str() {
            "hidden" => {}
            "image" => self.image(tag),
            // A box at an item's beginning is the item's.
            "checkbox" => {
                let before = self.open.iter().rev().find(|open| open.role == Role::Item && open.whole).map(|open| (open.before, open.frames));
                let first = self.current.as_ref().is_none_or(|current| current.rich.text.is_empty() && current.breaks == 0);
                match before { Some((before, frames)) if first && before == self.drafts.len() && self.within.len() == frames + 1 => if let Some(Frame::Item(item)) = self.within.last_mut() { item.ticked = Some(tag.has("checked")); let item = *item; if let Some(list) = self.lists.last_mut() { list.last = list.last.map(|last| if last.item == item.item { item } else { last }); } }, _ => self.left("controls of forms") }
            }
            _ => self.left("controls of forms"),
        }
    }

    fn image(&mut self, tag: &Tag<'a>) {
        let style = tag.get("style").unwrap_or_default();
        let size = |name: &str| css::declared(style.as_bytes()).filter(|(own, _)| own.eq_ignore_ascii_case(name.as_bytes())).last().and_then(|(_, value)| core::str::from_utf8(value).ok()).map(String::from).or_else(|| tag.get(name));
        let (wide, high) = (size("width"), size("height"));
        // One of a single dot counts visitors.
        let dot = |size: &Option<String>| size.as_deref().is_some_and(|size| matches!(size.trim().trim_end_matches("px").trim(), "0" | "1"));
        if dot(&wide) || dot(&high) { return; }
        let words = tag.get("alt").map(words_of).unwrap_or_default();
        if self.in_pre() || tag.is("class", &["emoji", "wp-smiley"]) && !words.is_empty() { return self.words(&words); }
        let given = |name: &str| tag.raw(name).filter(|from| !from.trim().is_empty());
        let shown = given("src").filter(|from| !tiny(from)).or_else(|| ["data-src", "data-original", "data-lazy-src"].into_iter().find_map(given));
        let Some(raw) = shown else { return if words.is_empty() { () } else { self.words(&words) } };
        let from = if raw.trim_start().get(..5).is_some_and(|start| start.eq_ignore_ascii_case("data:")) {
            match self.inside(raw) { Some(nth) => alloc::format!("\0{nth}"), None => { self.left("pictures of a kind that is not known here"); return self.words(&words); } }
        } else { match self.address(&value(raw)) { Some(from) => from, None => return } };
        // A script puts it there again for those without scripts.
        if let (Some(current), true) = (&self.current, self.open.iter().any(|open| open.name.as_str() == "noscript")) { if let Some(Thing::Image { from: last, .. }) = current.rich.runs.last().and_then(|run| self.document.get(run.look.object)) { if *last == from { return; } } }
        let length = |wide: &str| { let wide = wide.trim(); let number: f32 = wide.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').trim().parse().ok()?; let of = |inches: f32| Some(Wide::Of(inches)).filter(|_| inches > 0.0); match wide.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ' ' | '+')) { "%" => Some(Wide::Part(number.clamp(1.0, if self.exact { WIDEST.into() } else { 100.0 }) as u8)), "" | "px" => of(number / 96.0), "in" => of(number), "cm" => of(number / 2.54), "mm" => of(number / 25.4), "pt" => of(number / 72.0), "em" | "rem" => of(number / 6.0), _ => None } };
        let (wide, high) = (wide.as_deref().and_then(length), high.as_deref().and_then(length));
        let title = tag.get("title").map(words_of).unwrap_or_default();
        // Beside the words, as its style says it, a page of old, or a name that many pages have for that.
        let align = css::declared(style.as_bytes()).filter(|(own, _)| own.eq_ignore_ascii_case(b"float")).last().map(|(_, value)| String::from_utf8_lossy(value).trim().to_lowercase()).or_else(|| tag.get("align").map(|side| side.trim().to_lowercase()));
        let site = match align.as_deref() { Some("left") => Some(Site::LEFT), Some("right") => Some(Site::RIGHT), Some(_) => None, None if tag.is("class", &["alignleft", "float-left", "pull-left"]) => Some(Site::LEFT), None if tag.is("class", &["alignright", "float-right", "pull-right"]) => Some(Site::RIGHT), None => None };
        // One of our own says all of it.
        let own = tag.get(STANDS).filter(|_| self.exact).and_then(|words| crate::attributes::read(&alloc::format!("{{{words}}}"))).map(|(said, _)| said).unwrap_or_default();
        let stands = own.site.site(own.align).flatten();
        if own.pose != Pose::default() { return self.object(Thing::Image { from, words, title, width: own.width, site: stands, pose: own.pose }); }
        let (site, wide) = (stands.or(site), if own.width > 0 { Some(Wide::Part(own.width)) } else { wide });
        self.object(Thing::Image { from, words, title, width: if let Some(Wide::Part(part)) = wide { part } else { 0 }, site, pose: Pose::default() });
        // As wide as it is high, where only that is said.
        let high = if let Some(Wide::Of(high)) = high { high } else { 0.0 };
        let wide = match wide { Some(Wide::Of(wide)) => wide, Some(_) => return, None => 0.0 };
        if wide > 0.0 || high > 0.0 { let id = self.document.things.len() as Id; self.document.originals.insert(id, alloc::format!("{wide} {high}")); }
    }

    // A picture that the page has within it: which of them it is.
    fn inside(&mut self, raw: &'a str) -> Option<usize> {
        if let Some(known) = self.known.get(raw) { return *known; }
        let found = held(raw).filter(|bytes| pictures::kind(bytes).is_some() && self.held + bytes.len() <= PICTURES).map(|bytes| { self.held += bytes.len(); self.pictures.push(bytes); self.pictures.len() - 1 });
        self.known.insert(raw, found);
        found
    }
}

const FORMULAS: &str = "formulas, which become their words";

impl Foreign {
    fn begins(&mut self, tag: &Tag) {
        if tag.empty { return; }
        let name = tag.name.as_str();
        self.same += usize::from(tag.name == self.name);
        match &mut self.inside {
            Some((inside, count)) => *count += usize::from(*inside == tag.name),
            None if matches!(name, "foreignobject" | "desc" | "title" | "annotation" | "annotation-xml") => {
                self.inside = Some((tag.name, 0));
                if name == "annotation" && tag.raw("encoding").is_some_and(|encoding| encoding.to_ascii_lowercase().contains("tex")) { self.tex = Some(String::new()); }
            }
            None => {}
        }
    }
    // Whether it is over.
    fn ends(&mut self, name: Name) -> bool {
        if name == self.name { if self.same == 0 { return true; } self.same -= 1; }
        if let Some((inside, count)) = &mut self.inside { if *inside == name { if *count == 0 { self.inside = None; } else { *count -= 1; } } }
        false
    }
    fn hears(&mut self, words: &str) {
        let to = match (&self.inside, &mut self.tex) { (None, _) => &mut self.words, (Some((name, _)), Some(tex)) if name.as_str() == "annotation" => tex, _ => return };
        spoken(words, false, &mut |piece| to.push_str(piece));
    }
}

/// Whether what is in an element is notes.
fn noted(tag: &Tag) -> bool {
    let named = |name: &str| tag.raw(name).is_some_and(|value| value.split_ascii_whitespace().any(|word| { let word = word.to_ascii_lowercase(); word == "notes" || word.starts_with("footnote") || word.starts_with("endnote") || word == "doc-endnotes" || word == "doc-footnote" }));
    named("class") || named("role") || named("epub:type") || tag.has("data-footnotes")
}

/// The bytes of a `data:` address.
fn held(raw: &str) -> Option<Vec<u8>> {
    let said = value(raw);
    let (head, data) = said.trim().get(5..)?.split_once(',')?;
    let packed = head.trim_end().to_ascii_lowercase().ends_with("base64");
    if packed && !data.contains('%') { return Some(base64_decode_tolerant(data.as_bytes())); }
    let (bytes, mut out, mut at) = (data.as_bytes(), Vec::with_capacity(data.len()), 0);
    while at < bytes.len() {
        let hex = (bytes[at] == b'%').then(|| data.get(at + 1..at + 3).and_then(|two| u8::from_str_radix(two, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[at]));
        at += if hex.is_some() { 3 } else { 1 };
    }
    Some(if packed { base64_decode_tolerant(&out) } else { out })
}
/// A picture within the page that only keeps the place of another.
fn tiny(raw: &str) -> bool {
    if raw.len() > 1000 || !raw.trim_start().get(..5).is_some_and(|start| start.eq_ignore_ascii_case("data:")) { return false; }
    held(raw).is_some_and(|bytes| pictures::size(&bytes).is_none_or(|(wide, high)| wide <= 1 || high <= 1))
}

/// Words of a value, in one line.
fn words_of(text: String) -> String {
    let text: String = text.chars().map(|c| if c.is_whitespace() && c != '\u{A0}' { ' ' } else { c }).filter(|&c| !c.is_control() && c != OBJECT).collect();
    text.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// What a program's text is written in, by the classes of its element.
fn language(tag: &Tag) -> Option<String> {
    let class = tag.get("class")?;
    let mut words = class.split_ascii_whitespace();
    let named = class.split_ascii_whitespace().find_map(|word| ["language-", "lang-", "highlight-source-", "brush:"].iter().find_map(|start| word.strip_prefix(start)));
    let after = || { words.find(|word| matches!(*word, "sourceCode" | "src"))?; class.split_ascii_whitespace().find(|word| !matches!(*word, "sourceCode" | "src" | "numberSource" | "numberLines")).map(|word| word.strip_prefix("src-").unwrap_or(word)) };
    named.or_else(after).filter(|name| !name.is_empty() && *name != "none" && *name != "plaintext").map(String::from)
}

/// A link is blue and underlined without being told so.
fn tidy(rich: &mut Rich) {
    let blue = |colour: Option<[u8; 3]>| colour.is_some_and(|[r, g, b]| b >= 0x90 && b > g && b > r);
    if !rich.runs.iter().any(|run| run.look.link != 0 && blue(run.look.colour)) { return; }
    let end = rich.text.len();
    rich.dress(0..end, |look| if look.link != 0 && blue(look.colour) { look.colour = None; look.marks &= !UNDERLINE; });
}

/// Whether an address names all of the way.
fn absolute(to: &str) -> bool { to.split_once(':').is_some_and(|(scheme, _)| scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))) }
/// An address as it leads from another one (RFC 3986, 5.2).
pub fn joined(base: &str, to: &str) -> String {
    let (scheme, rest) = base.split_once(':').unwrap_or(("", base));
    if to.starts_with("//") { return alloc::format!("{scheme}:{to}"); }
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let host = if rest.starts_with("//") { rest[2..].find('/').map_or(rest.len(), |at| at + 2) } else { 0 };
    let (host, path) = rest.split_at(host);
    if to.starts_with('?') { return alloc::format!("{scheme}:{host}{path}{to}"); }
    let cut = to.find(['?', '#']).unwrap_or(to.len());
    let (own, tail) = to.split_at(cut);
    let whole = if own.starts_with('/') { String::from(own) } else { let end = path.rfind('/').map_or(0, |at| at + 1); alloc::format!("{}{own}", if end == 0 { "/" } else { &path[..end] }) };
    let mut parts: Vec<&str> = Vec::new();
    for (nth, part) in whole.split('/').enumerate() { match part { "." => {} ".." => { if parts.len() > 1 { parts.pop(); } } _ => if nth > 0 || part.is_empty() { parts.push(part); } } }
    if own.ends_with("/..") || own.ends_with("/.") || matches!(own, "." | "..") { parts.push(""); }
    alloc::format!("{scheme}:{host}{}{tail}", parts.join("/"))
}
