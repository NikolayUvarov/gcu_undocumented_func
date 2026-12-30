//! A document of a word processor made into one of XHTML (266-APP-0279), which `documents` shows as a book: paragraphs
//! with their styles, lists, tables, notes, fields and what floats beside the text, whatever file they are read from. No
//! system calls: tested on the host by tests/read_host.rs.
use crate::book::Align;
use crate::documents::PAGE;
use crate::flow::hidden;
use crate::numbers::Mark;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The most that is made of a document.
pub const MOST: usize = 16 << 20;
/// Texts in frames within one another, and tables.
const DEEPEST: usize = 8;
/// A title is no longer than this, in characters: a longer text is a paragraph in the style of one.
const TITLE: usize = 300;
/// What a field says it is, at most.
const FIELD: usize = 4096;
const FIELD_LINES: usize = 16;
/// A cell with a longer text, or more paragraphs, is shown as paragraphs.
pub const CELL: usize = 600;
pub const CELL_LINES: usize = 6;
/// Tables within one another whose rows are looked through for that.
pub const TABLES: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Font { #[default] Text, Mono, Symbol, Dingbats, Dingbats2, Webdings, /** Wingdings 3: arrows of all kinds. */ Arrows }
impl Font {
    pub fn named(name: &str) -> Self {
        let has = |part: &str| name.as_bytes().windows(part.len()).any(|at| at.eq_ignore_ascii_case(part.as_bytes()));
        if name.eq_ignore_ascii_case("Symbol") { Self::Symbol } else if has("Wingdings 2") { Self::Dingbats2 } else if has("Wingdings 3") { Self::Arrows } else if has("Wingdings") { Self::Dingbats } else if has("Webdings") { Self::Webdings }
        else if (has("Mono") && !has("Monotype")) || ["Courier", "Consolas", "Lucida Console", "Menlo", "Monaco", "Source Code", "Fixedsys", "Terminal"].iter().any(|one| has(one)) { Self::Mono }
        else { Self::Text }
    }
}

/// How characters are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run { pub bold: bool, pub slanted: bool, pub struck: bool, pub hidden: bool, /** Not shown where there are no pages: the numbers of a table of contents. */ pub paged: bool, pub capitals: bool, /** 1 above the line, -1 under it. */ pub raised: i8, pub font: Font }

/// What a paragraph is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { #[default] Text, /** From 0. */ Title(u8), Subtitle, Quote, /** A line of the contents printed in the document, and its level. */ Contents(u8), /** The large letter a chapter begins with. */ Letter }

impl Kind {
    /// What the paragraphs of a style are, by its name: these are the same in every language of the program.
    pub fn named(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let level = |rest: &str| rest.trim().parse::<u8>().ok().filter(|level| (1..=9).contains(level)).map(|level| level - 1);
        match name.as_str() {
            "title" => Some(Self::Title(0)), "subtitle" | "toc heading" => Some(Self::Subtitle), "quote" | "intense quote" | "block text" => Some(Self::Quote),
            name => name.strip_prefix("heading ").and_then(level).map(Self::Title).or_else(|| name.strip_prefix("toc ").and_then(level).map(Self::Contents)),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Shape { pub kind: Kind, pub align: Align, pub mark: Option<(Mark, usize)>, /** A page begins with it. */ pub page: bool }

// The tags begun in a line: a link's number among the targets, or 0.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Tags { bold: bool, slanted: bool, struck: bool, code: bool, raised: i8, link: usize }

#[derive(Default)]
struct Line { shape: Shape, text: String, tags: Tags, /** It has something to show. */ filled: bool, /** Characters. */ length: usize, /** Some of it is in a font of one width, some is not. */ coded: bool, plain: bool, /** Ends of lines not written yet. */ breaks: usize, /** What comes after it: the texts of its frames. */ after: String }

#[derive(Default)]
struct Table { begun: bool, /** The row is of cells on one line, and they are of a head. */ cells: bool, head: bool, /** Where the row and the cell begin in what is made; whether they show anything. */ row: usize, cell: usize, row_filled: bool, filled: bool }

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Last { #[default] Other, Kept, Quote }

/// What is around a text in a frame, while it is made.
#[derive(Default)]
struct Around { out: String, lists: usize, tables: Vec<Table>, last: Last, letter: String, page: bool, run: Run, /** What is drawn now is beside the text. */ floats: bool }

#[derive(Default)]
struct Field { says: String, /** What it says is ended, and what it gives follows. */ given: bool, /** Paragraphs that ended before that. */ lines: usize, /** It gives the number of a page. */ page: bool, link: usize, filled: bool, /** A box's state, or the choices of a list and the one chosen. */ checked: Option<bool>, choices: Vec<String>, chosen: usize }

/// A note referred to: where it is among those of its kind, and its number, unless it has a mark of its own.
pub struct Note { pub end: bool, pub id: i64, pub label: String }

/// What of a document is not shown or not done.
#[derive(Default)]
pub struct Left { pub macros: bool, pub objects: usize, pub controls: usize, pub linked: usize, pub outside: usize, pub comments: usize, pub deleted: usize, pub parts: usize }

impl Left {
    /// In a line.
    pub fn said(&self) -> String {
        let count = |count: usize, one: &str| match count { 0 => None, 1 => Some(format!("1 {}", one)), _ => Some(format!("{} {}s", count, one)) };
        let list = |what: &str, parts: Vec<Option<String>>| { let parts: Vec<String> = parts.into_iter().flatten().collect(); if parts.is_empty() { None } else { Some(format!("{}: {}", what, parts.join(", "))) } };
        let run = list("never run", alloc::vec![self.macros.then(|| String::from("macros")), count(self.objects, "object"), count(self.controls, "control"), count(self.linked, "field of another program")]);
        let shown = list("not shown", alloc::vec![count(self.comments, "comment"), count(self.deleted, "deletion"), count(self.parts, "part of another format")]);
        let fetched = list("not fetched", alloc::vec![count(self.outside, "thing outside the file")]);
        [run, shown, fetched].into_iter().flatten().collect::<Vec<_>>().join("; ")
    }
}

/// A document being made: paragraphs are begun, given their characters and ended, one after another.
#[derive(Default)]
pub struct Making {
    around: Around, outer: Vec<Around>, lines: Vec<Line>, fields: Vec<Field>, targets: Vec<String>, links: Vec<usize>,
    /// Names of places that the next characters are at.
    anchors: String,
    pub run: Run,
    /// What comes was deleted from the text: this many deletions within one another.
    pub gone: usize,
    pub notes: Vec<Note>, numbered: [u32; 2],
    pub left: Left,
}

pub fn escaped(out: &mut String, text: &str) {
    for ch in text.chars() { match ch { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '\'' => out.push_str("&#39;"), _ => out.push(ch) } }
}

/// Why a document is refused that makes more than `MOST`.
pub fn full() -> String { format!("the document has more than {} MB of text", MOST >> 20) }

/// The text of a document with its notes after it, each by its number among those referred to.
pub fn whole(mut made: String, mut notes: Vec<(usize, String)>) -> Result<Vec<u8>, String> {
    notes.sort_by_key(|note| note.0);
    if made.len() + notes.iter().map(|note| note.1.len() + 64).sum::<usize>() > MOST { return Err(full()); }
    if !notes.is_empty() { made.push_str("<h1 class='page'>Notes</h1>"); }
    for (at, text) in notes { made.push_str(&format!("<div id='f{}' epub:type='footnote'>{}</div>", at, text)); }
    Ok(made.into_bytes())
}

/// The name of a place, of characters that stand for themselves in a link.
pub fn place(name: &str) -> String {
    let mut out = String::from("b");
    for byte in name.bytes() { if byte.is_ascii_alphanumeric() || byte == b'_' { out.push(byte as char); } else { out.push_str(&format!(".{:02x}", byte)); } }
    out
}

/// A link to something outside, or to a place in the document.
pub fn target(address: &str, name: &str) -> String {
    let mut out = String::new();
    let address = address.trim();
    if address.is_empty() { if !name.is_empty() { out.push('#'); out.push_str(&place(name)); } return out; }
    let scheme = address.find(':').is_some_and(|at| at > 1 && address[..at].bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.')));
    if !scheme { out.push_str("file:"); }
    escaped(&mut out, address);
    if !name.is_empty() { out.push('#'); escaped(&mut out, name); }
    out
}

// The words of a field: what is in quotes is one.
fn words(text: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut begun): (Vec<String>, String, bool, bool) = Default::default();
    let mut text = text.chars().peekable();
    while let Some(ch) = text.next() {
        match ch {
            '\\' if quoted => word.push(text.next().unwrap_or(ch)),
            '"' | '“' | '”' => { quoted = !quoted; begun = true; }
            ch if ch.is_whitespace() && !quoted => if begun { out.push(core::mem::take(&mut word)); begun = false; },
            ch => { word.push(ch); begun = true; }
        }
    }
    if begun { out.push(word); }
    out
}

impl Making {
    /// Whether no more is made: the document is too large.
    pub fn is_full(&self) -> bool { self.around.out.len() + self.outer.iter().map(|one| one.out.len()).sum::<usize>() + self.lines.iter().map(|line| line.text.len() + line.after.len()).sum::<usize>() > MOST }
    pub fn is_open(&self) -> bool { !self.lines.is_empty() && self.lines.len() > self.outer.len() }
    // In a cell whose paragraphs are on one line.
    fn celled(&self) -> bool { self.around.tables.iter().any(|table| table.cells) }

    pub fn begin(&mut self, shape: Shape) {
        if self.is_open() { self.end(); }
        let page = core::mem::take(&mut self.around.page);
        self.lines.push(Line { shape: Shape { page: shape.page || page, ..shape }, ..Line::default() });
        self.run = Run::default();
    }
    /// The paragraph begun is said to be this, before it has any text.
    pub fn shaped(&mut self, shape: Shape) { if let Some(line) = self.lines.last_mut() { line.shape = Shape { page: shape.page || line.shape.page, ..shape }; } }

    // Whether the characters that come are what a field says it is, not what it gives.
    fn saying(&mut self) -> Option<&mut Field> { self.fields.iter_mut().rev().find(|field| !field.given) }

    fn is_unseen(&self) -> bool { self.gone > 0 || self.run.hidden }

    /// Characters in the manner of `run`.
    pub fn put(&mut self, text: &str) {
        if let Some(field) = self.saying() { if field.says.len() + text.len() <= FIELD { field.says.push_str(text); } return; }
        if self.is_unseen() || text.is_empty() { return; }
        let run = self.run;
        // Some programs hide the whole line of a table of contents so: only its number is of a page.
        if run.paged && self.fields.iter().any(|field| field.page) && text.chars().all(|ch| ch.is_ascii_digit() || "ivxlcdmIVXLCDM".contains(ch)) { return; }
        let mut words = String::new();
        for ch in text.chars() {
            match run.font {
                Font::Symbol => words.push(symbol(ch)),
                Font::Dingbats | Font::Dingbats2 | Font::Webdings | Font::Arrows => words.push_str(dingbat(run.font, ch)),
                _ => match ch {
                    '\u{F020}'..='\u{F0FF}' => words.push(symbol(ch)),
                    // Boxes to tick.
                    '☐' => words.push_str("[ ]"), '☑' | '☒' => words.push_str("[x]"),
                    '\t' => words.push(ch),
                    '\u{AD}' => {}
                    ch => if !hidden(ch) { words.push(ch); },
                },
            }
        }
        let text = if run.capitals { words.to_uppercase() } else { words };
        let shown = text.chars().any(|ch| !ch.is_whitespace());
        let link = self.links.iter().rev().copied().chain(self.fields.iter().rev().map(|field| field.link)).find(|&link| link > 0).unwrap_or(0);
        let Some(line) = self.lines.last_mut() else { return };
        if shown {
            for field in &mut self.fields { field.filled = true; }
            line.filled = true;
            let code = run.font == Font::Mono;
            line.coded |= code;
            line.plain |= !code;
        }
        // The ends of lines before the first word are not shown, nor those after the last.
        if line.breaks > 0 && (shown || line.filled) { line.tag(&self.targets, Tags::default()); for _ in 0..line.breaks { line.text.push_str("<br/>"); } line.breaks = 0; }
        if shown { line.text.push_str(&core::mem::take(&mut self.anchors)); }
        // Spaces are of no manner but a link's.
        let tags = if shown { Tags { bold: run.bold, slanted: run.slanted, struck: run.struck, code: run.font == Font::Mono, raised: run.raised, link } } else { Tags { link, ..line.tags } };
        line.tag(&self.targets, tags);
        line.length += text.chars().count();
        escaped(&mut line.text, &text);
    }
    /// Something that is not of characters, as it is written in XHTML.
    fn element(&mut self, element: &str) {
        if self.saying().is_some() || self.is_unseen() { return; }
        for field in &mut self.fields { field.filled = true; }
        let Some(line) = self.lines.last_mut() else { return };
        line.tag(&self.targets, Tags::default());
        for _ in 0..core::mem::take(&mut line.breaks) { line.text.push_str("<br/>"); }
        line.text.push_str(&core::mem::take(&mut self.anchors));
        line.text.push_str(element);
        (line.filled, line.plain) = (true, true);
    }
    /// The end of a line within a paragraph.
    pub fn end_line(&mut self) { if self.saying().is_none() && self.gone == 0 { if let Some(line) = self.lines.last_mut().filter(|line| line.filled) { line.breaks += 1; } } }
    /// The end of a page.
    pub fn end_page(&mut self) {
        if self.gone > 0 { return; }
        match self.lines.last_mut() { Some(line) if !line.filled => line.shape.page = true, _ => { self.end_line(); self.around.page = true; } }
    }
    /// A picture of the file, with its words; none in the file: only the words are shown.
    pub fn picture(&mut self, path: Option<&str>, about: &str) {
        let mut element = String::from("<img");
        if let Some(path) = path {
            element.push_str(" src='/");
            for ch in path.chars() { match ch { '%' => element.push_str("%25"), '#' => element.push_str("%23"), '?' => element.push_str("%3F"), ch => escaped(&mut element, ch.encode_utf8(&mut [0; 4])) } }
            element.push('\'');
        }
        // Two letters would be taken for a picture of them.
        if about.chars().count() > 2 { element.push_str(" alt='"); escaped(&mut element, about); element.push('\''); }
        element.push_str("/>");
        if self.around.floats { self.beside(&element); } else { self.element(&element); }
    }
    /// Words in the place of something that is drawn.
    pub fn drawn(&mut self, words: &str) {
        if !self.around.floats { self.put(words); return; }
        let mut text = String::new();
        escaped(&mut text, words);
        self.beside(&text);
    }
    /// What is drawn is beside the text, or stands in it.
    pub fn floats(&mut self, floats: bool) { self.around.floats = floats; }
    // What is beside the text comes after its paragraph, not within a word.
    fn beside(&mut self, element: &str) {
        if self.saying().is_some() || self.is_unseen() { return; }
        for field in &mut self.fields { field.filled = true; }
        if let Some(line) = self.lines.last_mut() { for part in ["<p>", element, "</p>"] { line.after.push_str(part); } }
    }
    pub fn rule(&mut self) { if self.is_open() && !self.celled() { if let Some(line) = self.lines.last_mut() { line.after.push_str("<hr/>"); } } }
    /// The name of a place in the text.
    pub fn anchor(&mut self, name: &str) { if name != "_GoBack" && self.anchors.len() < 64 * 1024 { self.anchors.push_str(&format!("<a id='{}'></a>", place(name))); } }

    /// A note's mark in the text; `own`: it has one of its own, which follows.
    pub fn note(&mut self, end: bool, id: i64, own: bool, write: impl Fn(u32) -> String) {
        if self.saying().is_some() || self.is_unseen() { return; }
        let known = self.notes.iter().position(|note| note.end == end && note.id == id);
        let at = known.unwrap_or_else(|| {
            let label = if own { String::new() } else { self.numbered[end as usize] += 1; write(self.numbered[end as usize]) };
            self.notes.push(Note { end, id, label });
            self.notes.len() - 1
        });
        if own { self.link(&format!("#f{}", at)); self.run.raised = 1; return; }
        let label = &self.notes[at].label;
        // A number gets its brackets when it is shown.
        let label = if label.bytes().all(|b| b.is_ascii_digit()) { label.clone() } else { format!("[{}]", label) };
        let mut element = format!("<sup><a href='#f{}' epub:type='noteref'>", at);
        escaped(&mut element, &label);
        element.push_str("</a></sup>");
        self.element(&element);
    }

    /// What comes is a link, up to `end_link`; `to` is what `target` gives.
    pub fn link(&mut self, to: &str) { let link = self.targeted(to); self.links.push(link); }
    pub fn end_link(&mut self) { self.links.pop(); }
    pub fn links(&self) -> usize { self.links.len() }
    fn targeted(&mut self, to: &str) -> usize { if to.is_empty() { return 0; } if self.targets.last().is_none_or(|last| last != to) { self.targets.push(String::from(to)); } self.targets.len() }

    /// A field: what it says it is comes as text, then `field_gives`, what it gives, and `end_field`.
    pub fn field(&mut self) { self.fields.push(Field::default()); }
    pub fn field_box(&mut self, checked: bool) { if let Some(field) = self.fields.last_mut() { field.checked = Some(checked); } }
    pub fn field_choice(&mut self, choice: &str) { if let Some(field) = self.fields.last_mut().filter(|field| field.choices.len() < 64) { field.choices.push(String::from(choice)); } }
    pub fn field_chosen(&mut self, chosen: usize) { if let Some(field) = self.fields.last_mut() { field.chosen = chosen; } }
    pub fn field_gives(&mut self) {
        let Some(field) = self.fields.last_mut().filter(|field| !field.given) else { return };
        field.given = true;
        let words = words(&field.says);
        let Some(name) = words.first() else { return };
        let is = |other: &str| name.eq_ignore_ascii_case(other);
        if is("DDE") || is("DDEAUTO") { self.left.linked += 1; }
        if is("CONTROL") { self.left.controls += 1; }
        let page = is("PAGEREF");
        // A switch's value follows it; `of`: those that have one.
        let first = |of: &str| { let mut after = false; words[1..].iter().find(|word| { let value = core::mem::take(&mut after); if let Some(switch) = word.strip_prefix('\\') { after = switch.len() == 1 && of.contains(switch); return false; } !value }).map_or("", |word| word.as_str()) };
        let to = if is("HYPERLINK") {
            let place = words.iter().position(|word| word.eq_ignore_ascii_case("\\l")).and_then(|at| words.get(at + 1)).map_or("", |word| word.as_str());
            target(first("lot"), place)
        } else if (is("REF") || is("PAGEREF") || is("NOTEREF")) && words.iter().any(|word| word.eq_ignore_ascii_case("\\h")) { target("", first("df")) } else { String::new() };
        let link = self.targeted(&to);
        if let Some(field) = self.fields.last_mut() { (field.link, field.page) = (link, page); }
    }
    pub fn end_field(&mut self) {
        let Some(field) = self.fields.pop() else { return };
        if field.filled { return; }
        let words = words(&field.says);
        let is = |other: &str| words.first().is_some_and(|name| name.eq_ignore_ascii_case(other));
        if let Some(checked) = field.checked.or(is("FORMCHECKBOX").then_some(false)) { self.put(if checked { "[x]" } else { "[ ]" }); }
        else if let Some(choice) = field.choices.get(field.chosen) { self.put(&choice.clone()); }
        else if field.given { return; }
        // Those that show what they say, and nothing is done by them.
        else if is("MACROBUTTON") { self.put(&words[(2).min(words.len())..].join(" ")); }
        else if is("SYMBOL") {
            let number = words.get(1).and_then(|word| match word.strip_prefix("0x") { Some(word) => u32::from_str_radix(word, 16).ok(), None => word.parse().ok() });
            let font = words.iter().position(|word| word == "\\f").and_then(|at| words.get(at + 1)).map_or(Font::Text, |name| Font::named(name));
            if let Some(ch) = number.and_then(char::from_u32) { self.symbol(font, ch); }
        }
    }
    /// Whether the field begun last is a box, and whether what comes says what a field is.
    pub fn is_box(&self) -> bool { self.fields.last().is_some_and(|field| field.checked.is_some()) }
    pub fn is_saying(&self) -> bool { self.fields.iter().any(|field| !field.given) }

    /// A character of a font.
    pub fn symbol(&mut self, font: Font, ch: char) { let was = core::mem::replace(&mut self.run.font, font); self.put(ch.encode_utf8(&mut [0; 4])); self.run.font = was; }

    /// The paragraph begun ends.
    pub fn end(&mut self) {
        if !self.is_open() { return; }
        // A field that does not end what it says would take the rest of the document.
        for field in self.fields.iter_mut().filter(|field| !field.given) { field.lines += 1; field.given = field.lines > FIELD_LINES; }
        let Some(mut line) = self.lines.pop() else { return };
        line.tag(&self.targets, Tags::default());
        let celled = self.celled();
        let around = &mut self.around;
        let Shape { kind, align, mark, page } = core::mem::take(&mut line.shape);
        if !line.filled && !matches!(mark, Some((Mark::Text(_), _))) {
            // An empty line; a page begins with the next one that is not.
            around.page |= page;
            if !celled && around.lists == 0 && line.after.is_empty() && !around.out.ends_with(EMPTY) { around.out.push_str(EMPTY); around.last = Last::Other; }
        } else if kind == Kind::Letter && !celled { around.letter.push_str(&line.text); around.page |= page; }
        else {
            for table in around.tables.iter_mut() { (table.filled, table.row_filled) = (true, true); }
            let mut text = core::mem::take(&mut around.letter);
            if text.is_empty() { text = line.text; } else { text.push_str(&line.text); }
            let begins = page && !around.out.is_empty();
            let code = line.coded && !line.plain && mark.is_none() && kind == Kind::Text;
            let kind = if line.length > TITLE && matches!(kind, Kind::Title(_) | Kind::Subtitle) { Kind::Text } else { kind };
            let (words, level) = match mark { Some((mark, level)) => (Some(mark), level), None => (None, 0) };
            let mut number = String::new();
            if let Some(Mark::Text(mark)) = &words { escaped(&mut number, mark.trim()); number.push(' '); }
            let titled = matches!(kind, Kind::Title(_) | Kind::Subtitle);
            let depth = match kind { _ if celled || titled => 0, Kind::Contents(level) => level as usize + 1, _ if words.is_some() => level + 1, _ => 0 };
            around.to_list(depth);
            if begins && !titled && !celled && !around.out.ends_with(EMPTY) { around.out.push_str(EMPTY); around.last = Last::Other; }
            let align = match align { Align::Own => "", Align::Middle => " align='center'", Align::Right => " align='right'" };
            let last = core::mem::take(&mut around.last);
            let out = &mut around.out;
            let mut write = |parts: &[&str]| for part in parts { out.push_str(part); };
            match kind {
                _ if celled => write(&["<p>", if words == Some(Mark::Bullet) { "• " } else { &number }, &text, "</p>"]),
                Kind::Title(level) => { let name = ["h1", "h2", "h3", "h4"][(level as usize).min(3)]; let class = core::str::from_utf8(PAGE).unwrap_or(""); write(&["<", name, " class='", if begins { class } else { "" }, "'>", &number, &text, "</", name, ">"]); }
                Kind::Subtitle => write(&["<h4>", &number, &text, "</h4>"]),
                _ if depth > 0 => write(&[if words == Some(Mark::Bullet) { "<li>" } else { "<li marked=''>" }, &number, &text, "</li>"]),
                // Lines one after another are of one text, and so are citations.
                _ if code => { if last == Last::Kept { out.truncate(out.len() - "</pre>".len()); out.push('\n'); } else { out.push_str("<pre>"); } out.push_str(&text); out.push_str("</pre>"); around.last = Last::Kept; }
                Kind::Quote => { if last == Last::Quote { out.truncate(out.len() - "</blockquote>".len()); } else { out.push_str("<blockquote>"); } for part in ["<p", align, ">", &text, "</p></blockquote>"] { out.push_str(part); } around.last = Last::Quote; }
                _ => write(&["<p", align, ">", &text, "</p>"]),
            }
        }
        if !line.after.is_empty() { if !celled { around.to_list(0); } around.out.push_str(&line.after); around.last = Last::Other; }
    }

    /// A text in a frame beside the paragraph begun: paragraphs of its own come, up to `end_frame`. False: too deep.
    pub fn frame(&mut self) -> bool {
        // Only a paragraph has frames.
        if self.outer.len() >= DEEPEST || !self.is_open() { return false; }
        let run = self.run;
        let around = core::mem::take(&mut self.around);
        self.outer.push(Around { run, ..around });
        true
    }
    pub fn end_frame(&mut self) {
        if self.outer.is_empty() { return; }
        self.end();
        self.close();
        let Some(outer) = self.outer.pop() else { return };
        let inner = core::mem::replace(&mut self.around, outer);
        self.run = self.around.run;
        let celled = self.celled();
        let Some(line) = self.lines.last_mut() else { return };
        let text = inner.out.replace(EMPTY, "");
        if text.is_empty() { return; }
        if celled { line.after.push_str(&text); } else { for part in ["<aside>", &text, "</aside>"] { line.after.push_str(part); } }
    }

    pub fn table(&mut self) { self.end(); if self.around.tables.len() < DEEPEST * 8 { self.around.tables.push(Table::default()); } }
    pub fn tables(&self) -> usize { self.around.tables.len() }
    /// A row; `cells`: its cells stand on one line, else what they hold is shown as paragraphs one after another.
    pub fn row(&mut self, cells: bool, head: bool) {
        self.end();
        if self.around.tables.last().is_some_and(|table| table.cells) { self.end_row(); }
        if self.celled() { return; }
        self.around.to_list(0);
        let Around { tables, out, last, .. } = &mut self.around;
        let Some(table) = tables.last_mut() else { return };
        *last = Last::Other;
        if cells != table.begun { out.push_str(if cells { "<table>" } else { "</table>" }); table.begun = cells; }
        (table.cells, table.head, table.row, table.row_filled) = (cells, head, out.len(), false);
        if cells { out.push_str("<tr>"); }
    }
    pub fn cell(&mut self) {
        self.end();
        let Some(table) = self.around.tables.last_mut().filter(|table| table.cells) else { return };
        self.around.out.push_str(if table.head { "<th>" } else { "<td>" });
        (table.cell, table.filled) = (self.around.out.len(), false);
    }
    pub fn end_cell(&mut self) {
        self.end();
        let Around { tables, out, .. } = &mut self.around;
        let Some(table) = tables.last_mut().filter(|table| table.cells) else { if !self.celled() { self.around.to_list(0); } return };
        // One that is empty has its place in the row.
        if !table.filled { out.truncate(table.cell); out.push_str("&#160;"); }
        out.push_str(if table.head { "</th>" } else { "</td>" });
    }
    pub fn end_row(&mut self) {
        self.end();
        let Around { tables, out, .. } = &mut self.around;
        let Some(table) = tables.last_mut().filter(|table| table.cells) else { return };
        if table.row_filled { out.push_str("</tr>"); } else { out.truncate(table.row); }
        table.cells = false;
    }
    pub fn end_table(&mut self) {
        self.end_row();
        if !self.celled() { self.around.to_list(0); }
        if self.around.tables.pop().is_some_and(|table| table.begun) { self.around.out.push_str("</table>"); }
        self.around.last = Last::Other;
    }

    // Everything begun in the text around is ended.
    fn close(&mut self) {
        self.end();
        while !self.around.tables.is_empty() { self.end_table(); }
        self.around.to_list(0);
        let letter = core::mem::take(&mut self.around.letter);
        if !letter.is_empty() { for part in ["<p>", &letter, "</p>"] { self.around.out.push_str(part); } }
    }

    /// Everything begun is ended, and what was made since the last time is given.
    pub fn finish(&mut self) -> String {
        while !self.outer.is_empty() { self.end_frame(); }
        self.close();
        (self.lines, self.fields, self.links, self.anchors) = Default::default();
        core::mem::take(&mut self.around).out
    }
    /// What the next paragraph begins with: the number of a note.
    pub fn prefix(&mut self, label: &str) { if !label.is_empty() { self.around.letter.push('['); escaped(&mut self.around.letter, label); self.around.letter.push_str("] "); } }
}

const EMPTY: &str = "<p>&#160;</p>";

impl Around {
    // So many lists are begun within one another.
    fn to_list(&mut self, depth: usize) {
        if self.lists != depth { self.last = Last::Other; }
        while self.lists > depth { self.out.push_str("</ul>"); self.lists -= 1; }
        while self.lists < depth { self.out.push_str("<ul>"); self.lists += 1; }
    }
}

impl Line {
    fn tag(&mut self, targets: &[String], to: Tags) {
        let now = core::mem::replace(&mut self.tags, to);
        if now == to { return; }
        let all = |tags: Tags| [(tags.raised > 0, "sup"), (tags.raised < 0, "sub"), (tags.bold, "b"), (tags.slanted, "i"), (tags.struck, "s"), (tags.code, "code")];
        for (_, name) in all(now).into_iter().rev().filter(|one| one.0) { for part in ["</", name, ">"] { self.text.push_str(part); } }
        if now.link != to.link {
            if now.link > 0 { self.text.push_str("</a>"); }
            if let Some(target) = to.link.checked_sub(1).and_then(|at| targets.get(at)) { for part in ["<a href='", target, "'>"] { self.text.push_str(part); } }
        }
        for (_, name) in all(to).into_iter().filter(|one| one.0) { for part in ["<", name, ">"] { self.text.push_str(part); } }
    }
}

/// A character of the font Symbol, which has letters of its own in the places of others (Unicode's table of it).
pub fn symbol(ch: char) -> char {
    const FROM_40: &str = "≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
    const FROM_A0: &str = "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…│─↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√·¬∧∨⇔⇐⇑⇒⇓◊⟨®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪ ⟩∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";
    let code = match ch as u32 { code @ 0xF020..=0xF0FF => code - 0xF000, code @ 0x20..=0xFF => code, _ => return ch };
    match code {
        0x22 => '∀', 0x24 => '∃', 0x27 => '∋', 0x2D => '−', 0x20..=0x3F => code as u8 as char,
        0x40..=0x7E => FROM_40.chars().nth(code as usize - 0x40).unwrap_or(' '),
        0xA0..=0xFE => FROM_A0.chars().nth(code as usize - 0xA0).unwrap_or(' '),
        _ => ' ',
    }
}

/// A character of a font of small pictures, by what it says: a box, a tick, an arrow, a number; the rest are bullets.
/// The codes are those of Wingdings, Wingdings 2 and Webdings.
fn dingbat(font: Font, ch: char) -> &'static str {
    const NUMBERS: [&str; 11] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
    let code = match ch as u32 { code @ 0xF020..=0xF0FF => code - 0xF000, code @ 0x20..=0xFF => code, _ => return "•" };
    match (font, code) {
        (_, 0x20) => " ",
        (Font::Dingbats, 0xFC) | (Font::Dingbats2, 0x50) | (Font::Webdings, 0x61) => "✓",
        (Font::Dingbats, 0xFB) | (Font::Dingbats2, 0x4F) | (Font::Webdings, 0x72) => "✗",
        (Font::Dingbats, 0xFD | 0xFE | 0x78) | (Font::Dingbats2, 0x51..=0x54) => "[x]",
        (Font::Dingbats, 0x6F..=0x72 | 0xA8) | (Font::Dingbats2, 0xA3) | (Font::Webdings, 0x63) => "[ ]",
        (Font::Dingbats, 0x6E) | (Font::Dingbats2, 0xA0..=0xA2) | (Font::Webdings, 0x67) => "■",
        (Font::Dingbats, 0x6C) | (Font::Dingbats2, 0x96..=0x98) | (Font::Webdings, 0x6E) => "●",
        (Font::Dingbats, 0x6D | 0xA1..=0xA3 | 0xA6) => "○",
        (Font::Dingbats, 0x73..=0x77) | (Font::Dingbats2, 0xAC..=0xAE) => "◆",
        (Font::Dingbats, 0xD5 | 0xD7 | 0xDB | 0xDF | 0xE7 | 0xEF) => "←",
        (Font::Dingbats, 0xD6 | 0xD8 | 0xDC | 0xE0 | 0xE8 | 0xF0) => "→",
        (Font::Dingbats, 0xD9 | 0xDD | 0xE1 | 0xE9 | 0xF1) => "↑",
        (Font::Dingbats, 0xDA | 0xDE | 0xE2 | 0xEA | 0xF2) => "↓",
        (Font::Dingbats, 0xF3) => "↔", (Font::Dingbats, 0xF4) => "↕",
        (Font::Webdings, 0x33) => "◀", (Font::Webdings, 0x34) => "▶", (Font::Webdings, 0x35) => "▲", (Font::Webdings, 0x36) => "▼",
        (Font::Dingbats, 0x4A) => "☺", (Font::Dingbats, 0x4C) => "☹",
        (Font::Dingbats, 0x80..=0x8A) => NUMBERS[code as usize - 0x80], (Font::Dingbats, 0x8B..=0x95) => NUMBERS[code as usize - 0x8B],
        (Font::Dingbats2, 0x69..=0x73) => NUMBERS[code as usize - 0x69], (Font::Dingbats2, 0x74..=0x7E) => NUMBERS[code as usize - 0x74],
        _ => "•",
    }
}
