//! `write`'s screen (258-APP-0339): the page, the keys, the menus, the dialogs and the mouse. It asks the program for files and
//! the clipboard with an [`Outcome`]. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::clip;
use crate::containers::List;
use crate::contents;
use crate::desk::{Desk, Zoom};
use crate::checking::Going;
use crate::comments::Extent;
use crate::doc::*;
use crate::editing::{Done, Editor, Place};
use crate::ends::{Ends, On};
use crate::files::{self, name_of, When};
use crate::find::{self, Query};
use crate::headings;
use crate::rows::{self, INKS, NOWHERE};
use crate::series::{self, Of};
use crate::settled;
use crate::signs::BULLETS;
use crate::sheets::{self, For};
use crate::site::WIDEST;
use crate::tables::Cells;
use crate::view::View;
use crate::kept::Keeping;
use crate::paged::{Held, Size, CELL};
use crate::paper::{millimetres, number, numbers, Paper, NAMED};
use crate::pictures::{carried, Album, Part, Pictures};
use crate::refers::{self, Target};
use crate::review::{Saying, Talk, Talks, REVIEW};
use crate::settings::Settings;
use crate::spelling::Spelling;
use crate::styles::{between, from_between, from_points, points, sort, spaced, APART, FONTS, SIZES, SORTS};
use crate::usual::{self, Stand};
use crate::walls::Walls;
use crate::{blocks, boxes, hypertext, office, pdf, restyling, walling, walls, writing};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mind::abi::{KEY_ENTER, KEY_F1, MOD_CTRL, MOD_SHIFT, POINTER_LEFT};
use mind::chooser::{join, parent, same, Chooser, Chosen, Entry};
use mind::form::{Form, Told};
use mind::keys::{self, Code, Key};
use mind::misspelt::Asked as Misspelt;
use mind::path;
use mind::regex::{Regex, Replacement};
use mind::tui::widgets::{buttons_key, dialog, fkey_at, fkey_bar, message, Buttons, KeyBars, ListState, MenuAction, MenuBar};
use mind::tui::{Grid, Rect, Style, Theme};
use mind::unsaved::{when, Answer, Offer, Stamp};

/// What a key asks of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome { Redraw, Ignored, Quit, /** This text for the clipboard; the screen keeps the copy with its looks. */ Copy(String), /** The clipboard's text is given to [`Screen::pasted`]. */ Paste,
    /** [`Screen::bytes`] are written to this path, then [`Screen::saved`]; if it is not `sure` and there is such a file, [`Screen::exists`] instead. */
    Save { path: String, sure: bool },
    /** This file is read and given to [`Screen::opened`], or [`Screen::refused`]. */ Open(String), /** The names in this directory are given to [`Screen::listed`]. */ List(String) }

/// What follows once a changed document was saved or given up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Then { Stay, Quit, New, Open(String) }

/// The file the document is in.
#[derive(Clone, Debug, Default)]
pub struct File { pub path: String, pub format: Format, pub read_only: bool, /** How it was when it was read or written; none: not asked yet. */ pub stamp: Option<Stamp> }

const TITLES: [&str; 8] = ["File", "Edit", "Insert", "Words", "Paragraph", "Table", "View", "Review"];
const FILE: [&str; 8] = ["New  Ctrl+N", "Open  F3", "Save  F4", "Save as  Shift+F4", "A copy as a web page", "A copy as PDF", "Not saved last time", "Quit  F10"];
const EDIT: [&str; 15] = ["Undo  Ctrl+U", "Redo  Ctrl+Y", "Cut  Ctrl+X", "Copy  Ctrl+C", "Paste  Ctrl+V", "Paste the words only", "Copy as Markdown", "Paste as Markdown", "Select all  Ctrl+A", "Find  F7", "Find next  Shift+F7", "Find before  Alt+F7", "Replace  Ctrl+F7", "Count words", "Check the spelling  Shift+F1"];
const INSERT: [&str; 18] = ["Link  F8", "Picture  Shift+F8", "Table", "Footnote  Alt+N", "Line across the page", "New page  Ctrl+Enter", "Line end  Shift+Enter", "A tab  Ctrl+Tab", "Head of the pages", "Foot of the pages", "The page's number", "How many pages there are", "Heads and feet: which pages, where", "List of contents", "Caption with a number", "Reference to a heading or a caption", "Text box: a new one, or this one", "Picture: cut it, turn it, its height"];
const WORDS: [&str; 14] = ["Bold  Ctrl+B", "Italic  Ctrl+I", "Underlined  Alt+U", "Struck  Alt+S", "Code  Alt+C", "Raised", "Lowered", "Capitals", "Small capitals", "Colours and letters", "All looks  F2", "Larger  Alt+.", "Smaller  Alt+,", "Plain again  Ctrl+Space"];
const PARAGRAPH: [&str; 23] = ["Kind  F6", "List with bullets  Ctrl+L", "Numbered list  Alt+L", "List with boxes  Alt+B", "Tick the box  Alt+X", "Quote  Alt+Q", "Under the item before  Tab", "Out again  Shift+Tab", "As the page has it", "Left", "Middle", "Right", "From edge to edge", "Room, lines, indents  Shift+F6", "Farther in  Alt+I", "Less far in  Alt+O", "Tab stops", "Begins a page", "What the code is in", "Numbers of headings", "How each kind looks  Shift+F2", "Lines and ground", "What a list's items begin with"];
const TABLE: [&str; 17] = ["New table", "Row above", "Row below", "Column before", "Column after", "Take rows out", "Take columns out", "Take the table out", "Join the cells selected", "Part the cell again", "A head or none", "Column: left", "Column: middle", "Column: right", "Column: as usual", "Widths, where it stands  Alt+T", "Lines and grounds"];
const VIEW: [&str; 16] = ["Headings  F5", "Follow the link or note  F11", "Pages / text  Ctrl+P", "Pages larger  Ctrl +", "Pages smaller  Ctrl -", "Pages: the text's width", "Pages: the sheet's width", "Pages: a whole sheet", "Paper / night", "Text: narrow / whole width", "Unknown words: marked / not", "Not saved: kept / not kept", "Keys  F1", "About this place", "The paper and its margins", "Ruler: shown / hidden"];
const ITEMS: [&[&str]; 8] = [&FILE, &EDIT, &INSERT, &WORDS, &PARAGRAPH, &TABLE, &VIEW, &REVIEW];
const KEYS: KeyBars<'static> = KeyBars { plain: ["Help", "Looks", "Open", "Save", "Heads", "Kind", "Find", "Link", "Menu", "Quit"], shift: ["Spelling", "Styles", "", "Save as", "Comment", "Room", "Next", "Picture", "", ""], ctrl: ["", "", "", "", "Pages", "", "Replace", "", "", ""], alt: ["", "", "", "", "", "", "Before", "", "", ""] };
const HELP: [&str; 38] = [
    "Type as on paper. Enter: a new paragraph. Shift+Enter: a new line in the same one",
    "At the beginning of a line and a space after: # to ###### a heading, - or * a",
    "list, 1. a numbered one, [ ] a box, > a quote. Enter in an empty item ends the list",
    "Tab, Shift+Tab: an item in or out; in a table the next cell, or the one before",
    "Tab elsewhere leads to the next stop, and Ctrl+Tab does everywhere. F9: tab stops",
    "Alt+Enter: another paragraph in the same item or cell",
    "Alt+T: how wide the columns of a table are, and where on the page it stands",
    "Shift+movement selects. Ctrl+Left, Right: a word. Ctrl+Home, End: the document",
    "Ctrl+B bold  Ctrl+I italic  Alt+U underlined  Alt+S struck  Alt+C code",
    "Ctrl+0 text  Ctrl+1 to Ctrl+6 headings  Ctrl+T title  F6: all kinds",
    "Shift+F2: how all headings, quotes, code or the text itself look, changed in one place",
    "F9, Paragraph: the numbers of all headings, as 1, 1.1 or Chapter I, and which has none",
    "Shift+F6: the room, lines and indents of paragraphs. Alt+I farther in, Alt+O out",
    "Ctrl+L bullets  Alt+L numbers  Alt+B boxes  Alt+X tick  Alt+Q quote",
    "F2: all looks, colours, letters and their size. Alt+. larger  Alt+, smaller",
    "Ctrl+Space: plain again",
    "Ctrl+C, Ctrl+X, Ctrl+V: copy, cut, paste. Ctrl+U undo, Ctrl+Y redo",
    "F8: a link. Shift+F8: a picture. Alt+N: a footnote. F11: go where a link leads",
    "F7 find, Shift+F7 next, Alt+F7 before, Ctrl+F7 replace. F5: the headings",
    "Shift+F1: goes through the words that no dictionary has; F9, View: marks them",
    "Alt+K: a comment, or all that is said in the one here. Alt+A answers, Alt+J: the next",
    "Alt+G: the next change that was recorded. Alt+Y accepts it, Alt+Z takes it back",
    "Alt+E: what you do is recorded as changes, or no longer",
    "F3 open, F4 save, Shift+F4 under another name. F9: menu. F10: quit",
    "Ctrl+P: the pages as on paper, or the text. Ctrl and +, -, the wheel: their size",
    "A picture on its page, or a box by its edge, is taken by a press, moved, and made",
    "larger by its corners. F9, Insert: a text box, with words of its own beside the text",
    "F9, Insert: heads and feet of the pages, and their numbers. A press leads into one",
    "F9, Insert: a list of contents, always as the headings are. Ctrl and a press: to one",
    "F9, Insert: a caption with a number, and a reference to it, a heading or its page",
    "The ruler: margins, indents, stops, columns are moved; a press asks for numbers, or",
    "sets a stop where there is nothing. One that is drawn off the ruler is gone",
    "The mouse: a press puts the cursor, a drag selects, one more press on the same",
    "place takes the word, then the paragraph; a press on a box ticks it",
    "Files are .docx, as Word has them, .odt, or Markdown, .md. What Markdown has no",
    "signs for (underlined, colours, joined cells) is written in write's own signs.",
    "What is grey in such a file is kept as it is; F9, View, About says what it is",
    "A web page, .html, is opened too and stays as it is: F4 saves a document of it",
];
// How wide a cell is and where its table stands, if that is said.
fn spread_in_words(spread: &Spread, cell: &Cell) -> String {
    let from = usize::from(cell.column);
    let wide = spread.columns.get(from..from + usize::from(cell.across)).map(|own| own.iter().map(|&one| u32::from(one)).sum::<u32>()).filter(|wide| *wide > 0);
    let wide = wide.map_or(String::new(), |wide| format!(", {} {} wide", crate::paper::millimetres(wide.min(65_535) as u16), if spread.part { "%" } else { "mm" }));
    wide + &match (spread.align, spread.indent) { (Align::Centre, _) => String::from(", the table in the middle"), (Align::Right, _) => String::from(", the table at the right"), (_, 0) => String::new(), (_, indent) => format!(", the table {} mm in", crate::styles::millimetres(indent)) }
}
// The headings of a list of contents.
fn down_to(levels: u8) -> String { if levels > 1 { format!("1 to {levels}") } else { String::from("1") } }
const KINDS: [(&str, Kind); 10] = [("Text", Kind::Body), ("Title", Kind::Title), ("Heading 1", Kind::Heading(1)), ("Heading 2", Kind::Heading(2)), ("Heading 3", Kind::Heading(3)), ("Heading 4", Kind::Heading(4)), ("Heading 5", Kind::Heading(5)), ("Heading 6", Kind::Heading(6)), ("Caption", Kind::Caption), ("Code, line by line", Kind::Code)];
/// How many of the fonts words are given by themselves: those of one width are code.
const LETTERS: usize = 2;
const MARKS: [(&str, Marks); 9] = [("Bold", STRONG), ("Italic", EMPHASIS), ("Underlined", UNDERLINE), ("Struck", STRUCK), ("Code", CODE), ("Raised", RAISED), ("Lowered", LOWERED), ("Capitals", CAPITALS), ("Small capitals", SMALL)];
pub(crate) const COLOURS: [(&str, [u8; 3]); 9] = [("Black", [0, 0, 0]), ("Grey", [0x80, 0x80, 0x80]), ("Red", [0xC0, 0, 0]), ("Orange", [0xD0, 0x60, 0]), ("Green", [0, 0x80, 0]), ("Blue", [0, 0x40, 0xC0]), ("Violet", [0x80, 0, 0xA0]), ("Yellow", [0xFF, 0xF0, 0x60]), ("White", [0xFF, 0xFF, 0xFF])];
const ALIGNS: [Align; 5] = [Align::Own, Align::Left, Align::Centre, Align::Right, Align::Both];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked { SaveAs, WebPage, Paper, /** The size of the sheet and its margins (258-APP-0354). */ Sheet, /** Which pages have heads and feet of their own, and where these stand (258-APP-0362). */ Ends, /** Which headings a list of contents has (258-APP-0366). */ Contents, /** A caption with a number (258-APP-0372). */ Caption, /** What a reference to this paragraph says (000-APP-0377). */ Reference(usize), Link, Image, /** How it is cut and turned (000-APP-0386). */ Pose, Box, Table, Looks, /** How all of a kind look (258-APP-0355). */ Style(usize), /** The numbers of headings (000-APP-0376). */ Numbers, /** What a list's items begin with (000-APP-0424). */ Signs, /** The room, lines and indents of single paragraphs (258-APP-0358). */ Stand, /** Where tabs lead to (258-APP-0361). */ Stops, /** The widths of a table's columns (258-APP-0359). */ Spread, /** The lines and grounds of its cells (000-APP-0378). */ Walls, /** Those of paragraphs (000-APP-0380). */ Around, Info, Find, Replace, /** What a comment says (258-APP-0346). */ Words(Saying), /** Who makes the changes that are recorded (258-APP-0348). */ Name }
pub(crate) enum Dialog { Help, Form(Asked, Form), /** A word that is in no dictionary (258-APP-0345). */ Spelling(Misspelt, Going), Kinds(ListState), /** The kinds, and how each looks (258-APP-0355). */ Styles(ListState), /** All that is said in a comment, and all comments (258-APP-0346). */ Talk(Talk), Comments(Vec<(Id, Place, String)>, ListState), /** The headings that hold what was typed. */ Heads(Vec<(u8, String, usize)>, ListState), /** What a reference can lead to (000-APP-0377). */ Targets(Vec<Target>, ListState), Choose(Chooser),
    /** What was not saved, and the button chosen; all there is of it (258-APP-0340). */ Kept(Offer, usize), NotSaved(Vec<Offer>, ListState), /** Another program changed this file since. */ Changed(String, usize),
    /** The document has changed: save it, not, or stay. */ Unsaved(usize), /** This path is there already. */ Over(String, usize), /** This paragraph is not in the file as it is here. */ Lost(String, bool, usize, usize), /** What the file has no place for. */ Left(String, bool, Left, usize), /** A few lines to be read. */ Told(&'static str, Vec<String>) }

/// A replacement that asks at each place; the match is selected.
struct Asking { regex: Regex, with: Replacement, done: usize, button: usize, /** Where it ends, in bytes from the end of the paragraph there. */ last: Option<(usize, usize)> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag { No, Text, Bar, /** A picture's handle, or what is moved across the page. */ Handle }

pub struct Screen {
    pub editor: Editor,
    pub view: View,
    /// The document as its pages, once they were seen (258-APP-0344); the program has dots to draw them into; it is in a window, where they are seen if nothing else was chosen.
    pub desk: Option<Desk>,
    pub canvas: bool,
    pub window: bool,
    pub(crate) zoom: Zoom,
    pub(crate) talks: Talks,
    pub(crate) sheet_talks: crate::desk::Talks,
    pub(crate) held: Option<Held>,
    // The cells the pages are seen in, and the dot the mouse is at.
    pub(crate) area: Rect,
    pub(crate) dot: (usize, usize),
    pub file: File,
    /// The directory the program's files are in; it can go no higher.
    pub root: String,
    pub(crate) dialog: Option<Dialog>,
    pub menu: MenuBar<'static>,
    pub(crate) notice: Option<(bool, String)>,
    asking: Option<Asking>,
    clip: Option<Document>,
    // What of it the clipboard got.
    clip_text: Option<String>,
    // How the clipboard's text is put in.
    paste: How,
    /// Whether the program holds the system's clipboard.
    pub system: bool,
    query: Query,
    with: String,
    then: Then,
    saving: Option<Saving>,
    written: Vec<u8>,
    // The pictures that are in what is written, how many stay beside it, and those that get files there.
    putting: Putting,
    // How many pages the last PDF file has.
    sheets: usize,
    // What the file has no place for, to be asked about, and what it was agreed to.
    leaves: Left,
    agreed: Vec<String>,
    /// The time files are written with.
    pub now: When,
    /// The first bytes of a file, so many at most.
    pub load: fn(&str, usize) -> Option<Vec<u8>>,
    /// Whether something long is to be given up.
    pub stop: fn() -> bool,
    pub spelling: Spelling,
    pub settings: Settings,
    pub(crate) keeping: Keeping,
    pub modifiers: u8,
    buttons: u8,
    drag: Drag,
    // Presses on one place, one after another.
    presses: (usize, Place),
    size: (usize, usize),
    // Where the text is on the screen, the open dialog's list, and its buttons.
    text: Rect,
    list: Rect,
    foot: Buttons,
}

/// What the document is written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum As { Document(Format), Page, Paper }
impl As {
    fn named(path: &str, format: Format) -> Result<Self, &'static str> {
        let name = name_of(path).to_ascii_lowercase();
        if files::page(&name) { return Ok(As::Page); }
        if name.ends_with(".pdf") { return Ok(As::Paper); }
        if !name.contains('.') { return Ok(As::Document(format)); }
        files::kind_of(path).map(As::Document)
    }
    fn end(self) -> &'static str { match self { As::Document(format) => files::end(format), As::Page => ".html", As::Paper => ".pdf" } }
}

#[derive(Default)]
struct Putting { album: Album, outside: usize, beside: Vec<Part> }

/// Where the document is being written to.
struct Saving { path: String, shape: As, /** It is no file of the document's own. */ copy: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How { Looks, Words, Markdown }

fn colour_name(colour: [u8; 3]) -> String { COLOURS.iter().find(|(_, known)| *known == colour).map_or_else(|| format!("#{:02x}{:02x}{:02x}", colour[0], colour[1], colour[2]), |(name, _)| name.to_lowercase()) }
/// The colours to choose from after `none`, and the one chosen; one without a name is the last.
pub(crate) fn colours(colour: Option<[u8; 3]>, none: &str) -> (Vec<String>, usize) {
    let mut names: Vec<String> = core::iter::once(none).chain(COLOURS.iter().map(|(name, _)| *name)).map(String::from).collect();
    let at = colour.map_or(0, |colour| COLOURS.iter().position(|(_, known)| *known == colour).map_or(names.len(), |at| at + 1));
    if at == names.len() { names.extend(colour.map(colour_name)); }
    (names, at)
}
fn single(text: &str) -> String { text.chars().map(|c| if c.is_control() || c == HARD { ' ' } else { c }).collect() }
fn letters(mut column: usize) -> String { let mut name = String::new(); loop { name.insert(0, (b'A' + (column % 26) as u8) as char); if column < 26 { return name; } column = column / 26 - 1; } }

/// What another paper can be for at the cursor, the usual first.
fn papered_for(editor: &Editor) -> Vec<(&'static str, For)> {
    let papers = sheets::papers(&editor.document);
    let mut all = alloc::vec![("the whole document", For::All)];
    if papers.len() > 1 { all.insert(0, ("this part", For::Part(sheets::part(&papers, sheets::home(&editor.document, editor.cursor().paragraph))))); }
    all.push(if editor.selection().is_some() { ("what is selected", For::Selected) } else { ("from here on", For::Rest) });
    all
}

impl Screen {
    pub fn new(document: Document) -> Self {
        let editor = Editor::new(document);
        let view = View::new(&editor.document, &INKS[0]);
        Self { view, editor, desk: None, canvas: false, window: false, zoom: Zoom::Text, talks: Talks::default(), sheet_talks: Default::default(), held: None, area: Rect::new(0, 0, 0, 0), dot: (0, 0), file: File::default(), root: String::new(), dialog: None, menu: MenuBar::new(&TITLES, &ITEMS), notice: None, asking: None, clip: None, clip_text: None, paste: How::Looks, system: false, query: Query::default(), with: String::new(), then: Then::Stay, saving: None, written: Vec::new(), sheets: 0, putting: Default::default(), leaves: Left::new(), agreed: Vec::new(), now: None, load: |_, _| None, stop: || false, spelling: Spelling::default(), settings: Settings::default(), keeping: Keeping::default(), modifiers: 0, buttons: 0, drag: Drag::No, presses: (0, Place::default()), size: (0, 0), text: Rect::default(), list: Rect::default(), foot: Buttons::default() }
    }

    pub(crate) fn say(&mut self, good: bool, what: impl Into<String>) { self.notice = Some((good, what.into())); }
    // After a change the cursor is seen, and what stood in its way is said.
    pub(crate) fn told(&mut self, done: Done) -> Outcome { self.follows(true); if let Err(why) = done { self.say(false, why); } Outcome::Redraw }
    /// Whether it is asked what to do with a word that was found: the cursor is not seen then.
    pub(crate) fn asks(&self) -> bool { self.asking.is_some() }
    /// The screen goes where the cursor is; or it stays where it is.
    pub(crate) fn follows(&mut self, on: bool) { self.view.follow = on; if let Some(desk) = &mut self.desk { desk.follow = on; } }
    pub(crate) fn go(&mut self, to: Place, select: bool) -> Outcome { self.editor.go(to, select); self.follows(true); Outcome::Redraw }

    /// What the document is called.
    fn title(&self) -> &str { if self.file.path.is_empty() { "a new document" } else { name_of(&self.file.path) } }

    // --- What is here, in words ---

    fn kind_in_words(&self, paragraph: &Paragraph) -> String {
        match paragraph.kind {
            Kind::Body => String::from("Text"),
            Kind::Title => String::from("Title"),
            Kind::Caption => String::from("Caption"),
            Kind::Heading(level) => format!("Heading {level}"),
            Kind::Contents(levels) => format!("List of contents, headings {}", down_to(levels)),
            Kind::Code => if paragraph.info.is_empty() { String::from("Code") } else { format!("Code in {}", single(&paragraph.info)) },
            Kind::Rule => String::from("Line across the page"),
            Kind::Html => String::from("HTML, kept as it is"),
            Kind::Matter => String::from("What the file says of itself, kept as it is"),
            Kind::Kept => String::from("Kept as the file has it"),
        }
    }
    // What the paragraph here is, and what it stands in.
    fn place_in_words(&self) -> String {
        let nth = self.editor.cursor().paragraph;
        let paragraph = self.editor.here();
        let mut words = self.kind_in_words(paragraph);
        match paragraph.align { Align::Own => {} Align::Left => words += ", left", Align::Centre => words += ", middle", Align::Right => words += ", right", Align::Both => words += ", from edge to edge" }
        words += &usual::in_words(&self.editor.document.styles, paragraph);
        let mut around = Vec::new();
        self.editor.document.said_box(paragraph).words(&mut around);
        if !around.is_empty() { words += &format!(", {}", around.join(" ")); }
        if paragraph.page.on() { words += ", begins a page"; }
        for (depth, frame) in paragraph.within.iter().enumerate().rev() {
            match frame {
                Frame::Quote(_) => words += ", in a quote",
                Frame::End(end) => words += &format!(", in {}", end.told()),
                Frame::Item(item) => match List::of(item) { List::Bullets => words += ", in a list", List::Numbers => words += &self.item_in_words(item), List::Boxes => words += if item.ticked == Some(true) { ", in a list, ticked" } else { ", in a list, not ticked" } },
                Frame::Note(id) => if let Some(Thing::Note(name)) = self.editor.document.get(*id) { words += &format!(", in note {}", single(name)); },
                Frame::Box(id) => if let Some(Thing::Box(one)) = self.editor.document.get(*id) { words += &format!(", in box {}", single(&one.name)); },
                Frame::Cell(cell) => {
                    let range = self.editor.table(nth, depth);
                    let (rows, columns) = self.editor.document.paragraphs[range].iter().filter_map(|p| match p.within.get(depth) { Some(Frame::Cell(cell)) => Some((cell.row + u32::from(cell.down), cell.column + cell.across)), _ => None }).fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1)));
                    words += &format!(", cell {}{} of {columns} by {rows}", letters(usize::from(cell.column)), cell.row + 1);
                    if let Some(spread) = self.editor.document.spread(cell.spread) { words += &spread_in_words(spread, cell); }
                    let mut looks = Vec::new();
                    walls::Told::between(&Walls::default(), &self.editor.document.walls(cell.walls)).words(&mut looks);
                    if !looks.is_empty() { words += &format!(", {}", looks.join(" ")); }
                }
            }
        }
        words
    }
    fn item_in_words(&self, item: &Item) -> String {
        let numbers = self.desk.as_ref().filter(|_| self.pages()).map_or_else(|| self.view.numbers(), |desk| desk.numbers());
        match numbers.of(item.item) { Some(number) if item.signs == 0 => format!(", item {number}"), Some(_) => format!(", item {}", numbers.said(item).unwrap_or_default()), None => String::from(", in a numbered list") }
    }
    // What an item begins with, as it is now.
    fn begins_with(&self, item: &Item, depth: usize) -> String {
        match item.ticked { Some(_) => "a box".into(), None => crate::containers::Numbers::new(&self.editor.document).said(item).map_or_else(|| String::from(BULLETS[depth % BULLETS.len()]), |said| said.into_owned()) }
    }
    // The looks of what is selected or typed here.
    fn look_in_words(&self, log: bool) -> String {
        let mut all: Vec<String> = MARKS.iter().filter(|(_, mark)| self.editor.marked(*mark)).map(|(name, _)| name.to_lowercase()).collect();
        let look = self.editor.look();
        if let Some(colour) = look.colour { all.push(colour_name(colour)); }
        if let Some(colour) = look.behind { all.push(format!("on {}", colour_name(colour))); }
        if let Some(font) = look.font { all.push(FONTS[font as usize].1.to_lowercase()); }
        if let Some(size) = look.size { all.push(format!("{} pt", points(size))); }
        if let Some(apart) = look.apart { all.push(spaced(apart)); }
        if let Some((id, ..)) = self.editor.link() { if let Some(Thing::Link { to, .. }) = self.editor.document.get(id) { all.push(if log { String::from("link") } else { format!("link to {}", single(to)) }); } }
        if let Some(id) = self.editor.reference() { if let Some(Thing::Refer { by, .. }) = self.editor.document.get(id) { all.push(format!("reference {}", refers::WAYS[*by as usize].3)); } }
        if let Some((_, id)) = self.editor.image() { if let Some(Thing::Image { from, width, site, pose, .. }) = self.editor.document.get(id) { all.push(format!("picture {}{}{}{}", single(from), if *width > 0 { format!(" of {width}%") } else { String::new() }, site.map_or(String::new(), |site| site.told()), pose.told())); } }
        if let Some(kept) = self.kept_here() { all.push(if log || kept.words.is_empty() { kept.what.clone() } else { format!("{}: {}", kept.what, single(&kept.words)) }); }
        if !log { all.extend(self.change_in_words()); all.extend(self.talk_here()); }
        all.join(", ")
    }
    // What the file has here and nothing changes: at the cursor, or before it.
    fn kept_here(&self) -> Option<&Kept> {
        let (rich, at) = (&self.editor.here().rich, self.editor.cursor().at);
        [Some(at), at.checked_sub(OBJECT.len_utf8())].into_iter().flatten().filter(|&at| rich.text.get(at..).is_some_and(|text| text.starts_with(OBJECT))).find_map(|at| if let Some(Thing::Kept(kept)) = self.editor.document.get(rich.look(at).object) { Some(kept) } else { None })
    }

    /// What is going on, in a line, for the log: places and sizes, and none of the document's words.
    pub fn status(&mut self) -> String {
        let page = if self.pages() { format!(" {}", self.page_in_words(true)) } else { String::new() };
        let (document, cursor) = (&self.editor.document, self.editor.cursor());
        let text = self.editor.here().text();
        let mut out = format!("PARAGRAPH={}/{} AT={}/{} KIND={}", cursor.paragraph + 1, document.paragraphs.len(), text[..cursor.at].chars().count(), text.chars().count(), self.place_in_words());
        if matches!(self.editor.here().kind, Kind::Heading(_)) { if let Some(number) = headings::numbers(document).get(&cursor.paragraph) { out += &format!(" NUMBER={number}"); } }
        let look = self.look_in_words(true);
        if !look.is_empty() { out += &format!(" LOOK={look}"); }
        if let Some((from, to)) = self.editor.selection() { out += &format!(" SELECTED={}:{}-{}:{}", from.paragraph + 1, from.at, to.paragraph + 1, to.at); }
        let (done, undone) = self.editor.steps();
        out += &format!(" UNDO={}/{}{}", done, undone, if self.editor.modified() { " CHANGED" } else { "" });
        out += &page;
        out += &self.talks_in_words();
        let papers = sheets::papers(&self.editor.document);
        let part = sheets::part(&papers, sheets::home(&self.editor.document, cursor.paragraph));
        let paper = papers[part].1;
        if papers.len() > 1 { out += &format!(" PART={}/{}", part + 1, papers.len()); }
        if paper != Paper::default() { out += &format!(" PAPER={} MARGINS={}", paper.size("x"), paper.sides(",")); }
        if paper.ends != crate::paper::ENDS { out += &format!(" ENDS={}", paper.ends.map(millimetres).join(",")); }
        let changed = self.editor.document.styles.changed().count();
        if changed > 0 { out += &format!(" STYLES={changed}"); }
        if !self.file.path.is_empty() { out += &format!(" FILE={}", self.file.path); }
        if self.menu.open { out += &format!(" MENU={}", ITEMS[self.menu.menu][self.menu.item]); }
        if let Some(dialog) = &self.dialog { out += match dialog { Dialog::Help => " DIALOG=HELP", Dialog::Form(Asked::SaveAs, _) => " DIALOG=SAVEAS", Dialog::Form(..) => " DIALOG=FORM", Dialog::Kinds(_) => " DIALOG=KINDS", Dialog::Styles(_) => " DIALOG=STYLES", Dialog::Heads(..) => " DIALOG=HEADINGS", Dialog::Targets(..) => " DIALOG=TARGETS", Dialog::Talk(_) => " DIALOG=COMMENT", Dialog::Comments(..) => " DIALOG=COMMENTS", Dialog::Choose(_) => " DIALOG=OPEN", Dialog::Unsaved(_) => " DIALOG=UNSAVED", Dialog::Over(..) => " DIALOG=OVERWRITE", Dialog::Lost(..) => " DIALOG=LOST", Dialog::Left(..) => " DIALOG=LEFT", Dialog::Told(..) => " DIALOG=TOLD", Dialog::Kept(..) => " DIALOG=KEPT", Dialog::NotSaved(..) => " DIALOG=NOTSAVED", Dialog::Changed(..) => " DIALOG=CHANGED", Dialog::Spelling(..) => " DIALOG=SPELLING" }; }
        if let Some(Dialog::Spelling(asked, _)) = &self.dialog { out += &format!(" {}", asked.status()); }
        if self.asking.is_some() { out += " DIALOG=REPLACE"; }
        if let Some((good, notice)) = &self.notice { out += &format!(" {}={}", if *good { "SAID" } else { "WRONG" }, notice); }
        out
    }

    // --- Copies ---

    fn copy(&mut self, cut: bool, markdown: bool) -> Outcome {
        let Some(taken) = self.editor.taken() else { self.say(false, "Nothing is selected"); return Outcome::Redraw };
        if !cut && self.editor.selection().is_some_and(|(from, to)| from < to) && taken.paragraphs.iter().all(|p| p.text().is_empty() && !p.raw()) && crate::changes::any(&self.editor.document) { self.say(false, "What is selected was taken out: nothing of it is copied"); return Outcome::Redraw; }
        // Copied, a comment and a place's name would be there twice.
        let taken = if cut { taken } else { taken.unmarked() };
        let text = if markdown { writing::piece(&taken) } else { clip::plain(&taken) };
        let unseen = if cut { self.unseen_beside(None, false) } else { None };
        if cut { let done = self.editor.erase(true, false); if done.is_err() { return self.told(done); } self.follows(true); }
        let fits = text.len() <= crate::CLIPBOARD;
        if let Some(unseen) = unseen { self.say(true, unseen); } else { self.say(true, format!("{}{}", if cut { "Cut" } else if markdown { "Copied as Markdown" } else { "Copied" }, if self.system && !fits { "; too much for the clipboard, so here only" } else { "" })); }
        self.clip = Some(taken);
        self.clip_text = fits.then(|| text.clone());
        if self.system && fits { Outcome::Copy(text) } else { Outcome::Redraw }
    }
    fn asks_paste(&mut self, how: How) -> Outcome { self.paste = how; if self.system { Outcome::Paste } else { self.pasted(None); Outcome::Redraw } }
    /// The clipboard's text; none where it did not answer. The copy made here, if it is its words.
    pub fn pasted(&mut self, text: Option<&str>) {
        self.by_hand();
        let how = core::mem::replace(&mut self.paste, How::Looks);
        let own = self.clip.is_some() && (text.is_none() || self.clip_text.is_none() || text == self.clip_text.as_deref());
        let clip = match (how, text.or(self.clip_text.as_deref())) {
            (How::Looks, _) if own => self.clip.clone(),
            (How::Words, None) => self.clip.as_ref().map(|clip| clip::from_text(&clip::plain(clip))),
            (How::Markdown, Some(text)) => match blocks::read(text) { Ok(mut document) => { for paragraph in &mut document.paragraphs { paragraph.origin = None; } Some(document) } Err(why) => return self.say(false, why) },
            (_, Some(text)) => Some(clip::from_text(text)),
            _ => None,
        };
        let Some(clip) = clip else { return self.say(false, "Nothing was copied") };
        // Into a program's text or one word after another it goes as it is.
        let unseen = self.unseen_beside(None, false).or_else(|| self.takes_talks(None, false));
        let done = self.editor.paste(&clip);
        if done.is_ok() && self.editor.document.recording && clip.paragraphs.iter().any(|p| p.page.on()) { self.say(true, "Not recorded as a change: where a page begins"); }
        if let (Some(unseen), Ok(())) = (unseen, done) { self.say(true, unseen); }
        if own && done.is_ok() { self.clip = self.clip.take().map(Document::unmarked); }
        self.told(done);
        self.unrecorded();
    }

    // --- Search ---

    fn asks_find(&mut self, replace: bool) {
        // One selected word is what is searched for.
        if let Some((from, to)) = self.editor.selection() { if from.paragraph == to.paragraph && to.at - from.at < 100 { let text = &self.editor.here().text()[from.at..to.at]; if !text.contains([SOFT, HARD, OBJECT]) { self.query = Query { text: String::from(text), regular: false, ..self.query.clone() }; } } }
        let query = &self.query;
        let mut form = Form::new(if replace { "Replace" } else { "Find" }).text("The words:", &query.text);
        if replace { form = form.text("In their place:", &self.with); }
        form = form.tick("Capitals as they are written", query.case).tick("Whole words", query.words).tick("A regular expression", query.regular);
        if replace { form = form.tick("All at once, without asking", false); }
        self.dialog = Some(Dialog::Form(if replace { Asked::Replace } else { Asked::Find }, form));
    }
    fn search(&mut self, back: bool) -> Outcome {
        if self.query.text.is_empty() { self.asks_find(false); return Outcome::Redraw; }
        let regex = match self.query.compile() { Ok(regex) => regex, Err(error) => { self.say(false, error.why); return Outcome::Redraw; } };
        let (cursor, selection) = (self.editor.cursor(), self.editor.selection());
        let from = selection.map_or(cursor, |(from, to)| if back { from } else { to });
        match find::find(&self.editor.document, &regex, from, back) {
            Some((from, to, over)) => { self.editor.select(from, to); self.follows(true); if over { self.say(true, if back { "Found from the end on" } else { "Found from the beginning on" }); } }
            None => self.say(false, "It is not in the document"),
        }
        Outcome::Redraw
    }
    fn replace(&mut self, all: bool) -> Outcome {
        let made = self.query.compile().and_then(|regex| Ok((self.query.replacement(&self.with, &regex)?, regex)));
        let (with, regex) = match made { Ok(made) => made, Err(error) => { self.say(false, error.why); return Outcome::Redraw; } };
        // Several lines or paragraphs selected are where it is done; a word is where it begins.
        let chosen = self.editor.selection().filter(|(from, to)| from.paragraph != to.paragraph || find::find(&self.editor.document, &regex, *from, false).is_none_or(|(a, b, _)| (a, b) != (*from, *to)));
        if all {
            let (from, to) = chosen.unwrap_or((Place::default(), self.editor.outmost()));
            return self.replace_all(&regex, &with, from, to, 0);
        }
        let from = chosen.map_or(self.editor.selection().map_or(self.editor.cursor(), |(from, _)| from), |(from, _)| from);
        let last = chosen.map(|(_, to)| (to.paragraph, self.editor.document.paragraphs[to.paragraph].text().len() - to.at));
        self.asking = Some(Asking { regex, with, done: 0, button: 0, last });
        self.next_place(from);
        Outcome::Redraw
    }
    fn replace_all(&mut self, regex: &Regex, with: &Replacement, from: Place, to: Place, before: usize) -> Outcome {
        let found = find::replaced(&self.editor.document, regex, with, from, to);
        let done = if found.is_empty() { Ok(()) } else { self.editor.exchange(&found) };
        self.asking = None;
        match found.len() + before { 0 => self.say(false, "It is not in the document"), count => self.say(true, format!("Replaced {count}")) }
        self.told(done)
    }
    // Where the asking replacement ends.
    fn asked_to(&self) -> Place { self.asking.as_ref().and_then(|asking| asking.last).map_or(self.editor.outmost(), |(paragraph, rest)| Place { paragraph, at: self.editor.document.paragraphs[paragraph].text().len().saturating_sub(rest) }) }
    fn next_place(&mut self, from: Place) {
        let end = self.asked_to();
        let Some(asking) = &mut self.asking else { return };
        let next = find::replaced(&self.editor.document, &asking.regex, &asking.with, from, from).into_iter().next().map(|(nth, range, _)| (nth, range));
        // Only what can be replaced is asked about.
        let next = next.or_else(|| (from.paragraph..=end.paragraph).find_map(|nth| {
            let here = Place { paragraph: nth, at: if nth == from.paragraph { from.at } else { 0 } };
            let to = Place { paragraph: nth, at: if nth == end.paragraph { end.at } else { self.editor.document.paragraphs[nth].text().len() } };
            find::replaced(&self.editor.document, &asking.regex, &asking.with, here, to).into_iter().next().map(|(nth, range, _)| (nth, range))
        }));
        match next {
            Some((paragraph, range)) => { self.editor.select(Place { paragraph, at: range.start }, Place { paragraph, at: range.end }); self.follows(true); }
            None => { let done = asking.done; self.asking = None; let at = self.editor.cursor(); self.editor.go(at, false); if done > 0 { self.say(true, format!("Replaced {done}")); } else { self.say(false, "There are no more places"); } }
        }
    }
    fn answer_place(&mut self, key: Key) -> Outcome {
        let Some(asking) = &mut self.asking else { return Outcome::Ignored };
        let answer = match key.letter() { Some('y') => Some(Some(0)), Some('n') => Some(Some(1)), Some('a') => Some(Some(2)), _ => buttons_key(key, &mut asking.button, 4) };
        let Some((from, to)) = self.editor.selection() else { self.asking = None; return Outcome::Redraw };
        match answer {
            None => {}
            Some(Some(0)) => {
                let found: Vec<_> = find::replaced(&self.editor.document, &asking.regex, &asking.with, from, to).into_iter().take(1).collect();
                asking.done += found.len();
                let done = self.editor.exchange(&found);
                if done.is_err() { self.asking = None; return self.told(done); }
                self.next_place(self.editor.cursor());
            }
            Some(Some(1)) => self.next_place(to),
            Some(Some(2)) => { let Some(asking) = self.asking.take() else { return Outcome::Redraw }; let end = { self.asking = Some(Asking { regex: asking.regex.clone(), with: asking.with.clone(), ..asking }); self.asked_to() }; return self.replace_all(&asking.regex, &asking.with, from, end, asking.done); }
            Some(_) => { let done = asking.done; self.asking = None; if done > 0 { self.say(true, format!("Replaced {done}")); } }
        }
        Outcome::Redraw
    }

    // --- Commands ---

    fn command(&mut self, menu: usize, item: usize) -> Outcome {
        self.notice = None;
        let editor = &mut self.editor;
        let done = match (menu, item) {
            (0, 0) => return self.then(Then::New),
            (0, 1) => return Outcome::List(String::from(if self.file.path.is_empty() { &self.root } else { parent(&self.file.path) })),
            (0, 2) => return self.save(),
            (0, 3) => return self.ask(Asked::SaveAs),
            (0, 4) => return self.ask(Asked::WebPage),
            (0, 5) => return self.ask(Asked::Paper),
            (0, 6) => { self.lists_kept(); return Outcome::Redraw; }
            (0, _) => return self.then(Then::Quit),
            (1, 0) => { if !editor.undo(false) { self.say(false, "There is nothing to undo"); } Ok(()) }
            // Comments that go again with their words were told of already.
            (1, 1) => { let done = editor.undo(true); self.talks.before.0 = 0; if !done { self.say(false, "There is nothing to do again"); } Ok(()) }
            (1, 2) => return self.copy(true, false),
            (1, 3) => return self.copy(false, false),
            (1, 4) => return self.asks_paste(How::Looks),
            (1, 5) => return self.asks_paste(How::Words),
            (1, 6) => return self.copy(false, true),
            (1, 7) => return self.asks_paste(How::Markdown),
            (1, 8) => { editor.select_all(); return Outcome::Redraw; }
            (1, 9) => { self.asks_find(false); return Outcome::Redraw; }
            (1, 10) => return self.search(false),
            (1, 11) => return self.search(true),
            (1, 12) => { self.asks_find(true); return Outcome::Redraw; }
            (1, 13) => { self.count(); return Outcome::Redraw; }
            (1, _) => { self.check_spelling(); return Outcome::Redraw; }
            (2, 0) => return self.ask(Asked::Link),
            (2, 1) => return self.ask(Asked::Image),
            (2, 2) | (5, 0) => return self.ask(Asked::Table),
            (2, 3) => editor.note(),
            (2, 4) => editor.rule(),
            (2, 5) => editor.new_page(),
            (2, 6) => editor.line_end(),
            (2, 7) => editor.typed('\t'),
            (2, 12) => return self.ask(Asked::Ends),
            (2, 13) => return self.ask(Asked::Contents),
            (2, 14) => return self.ask(Asked::Caption),
            (2, 15) => { self.targets(); return Outcome::Redraw; }
            (2, 16) => return self.ask(Asked::Box),
            (2, 17) => return self.ask(Asked::Pose),
            (2, item) => {
                // Of the page that is seen, where pages are.
                let end = self.end(item != 8);
                match item { 8 | 9 => self.editor.head(end, item == 9), _ => self.editor.counted(if item == 10 { Count::Page } else { Count::Pages }, end) }
            }
            (3, 0..=8) => editor.mark(MARKS[item].1),
            (3, 9 | 10) => return self.ask(Asked::Looks),
            (3, 11 | 12) => { let done = editor.resize(item == 11); if done.is_ok() { let size = editor.look().size.unwrap_or(editor.usual(editor.here())); self.say(true, format!("The size of the letters: {} pt", points(size))); } done }
            (3, _) => editor.looks(|look| *look = Look { link: look.link, object: look.object, ..look.bare() }),
            (4, 0) => { let here = editor.here().kind; let at = KINDS.iter().position(|(_, kind)| *kind == here).unwrap_or(0); self.dialog = Some(Dialog::Kinds(ListState { selected: at, top: 0 })); return Outcome::Redraw; }
            (4, 1) => editor.list(List::Bullets),
            (4, 2) => editor.list(List::Numbers),
            (4, 3) => editor.list(List::Boxes),
            (4, 4) => editor.tick(),
            (4, 5) => editor.quote(),
            (4, 6) => editor.indent(false),
            (4, 7) => editor.indent(true),
            (4, 8..=12) => editor.align(ALIGNS[item - 8]),
            (4, 13) => return self.ask(Asked::Stand),
            (4, 14 | 15) => editor.aside(item == 15),
            (4, 16) => return self.ask(Asked::Stops),
            (4, 17) => editor.page(),
            (4, 18) => return self.ask(Asked::Info),
            (4, 19) => return self.ask(Asked::Numbers),
            (4, 21) => return self.ask(Asked::Around),
            (4, 22) => return self.ask(Asked::Signs),
            (4, _) => { let selected = sort(editor.here()); self.dialog = Some(Dialog::Styles(ListState { selected, top: 0 })); return Outcome::Redraw; }
            (5, 1..=10) => editor.change_table([Cells::Above, Cells::Below, Cells::Before, Cells::After, Cells::RowsOut, Cells::ColumnsOut, Cells::Out, Cells::Join, Cells::Part, Cells::Head][item - 1]),
            (5, 15) => return self.ask(Asked::Spread),
            (5, 16) => return self.ask(Asked::Walls),
            (5, _) => editor.align_columns([Align::Left, Align::Centre, Align::Right, Align::Own][item - 11]),
            (6, 0) => { self.heads(); return Outcome::Redraw; }
            (6, 1) => return self.follow(),
            (6, 2) => return self.turns_view(),
            (6, 3..=7) => return self.zooms([Size::Larger, Size::Smaller, Size::Of(Zoom::Text), Size::Of(Zoom::Wide), Size::Of(Zoom::Whole)][item - 3]),
            (6, 8) => { self.setting(|settings| settings.night = !settings.night); return Outcome::Redraw; }
            (6, 9) => { self.setting(|settings| (settings.wide, settings.pages) = (!settings.wide, if settings.pages.is_some() { Some(false) } else { None })); return Outcome::Redraw; }
            (6, 10) => {
                self.setting(|settings| settings.spelling = !settings.spelling);
                self.say(true, if self.settings.spelling { "Words that are in no dictionary are marked" } else { "Words that are in no dictionary are no longer marked" });
                return Outcome::Redraw;
            }
            (6, 11) => {
                self.setting(|settings| settings.texts = !settings.texts);
                self.say(true, if self.settings.texts { "What is not saved is kept for a crash" } else { "What is not saved is no longer kept for a crash" });
                return Outcome::Redraw;
            }
            (6, 12) => { self.dialog = Some(Dialog::Help); return Outcome::Redraw; }
            (6, 14) => return self.ask(Asked::Sheet),
            (6, 15) => { self.setting(|settings| settings.ruler = !settings.ruler); return Outcome::Redraw; }
            (7, item) => return self.review(item),
            _ => { let mut lines = alloc::vec![self.place_in_words()]; let look = self.look_in_words(false); if !look.is_empty() { lines.push(look); } let styles = &self.editor.document.styles; let sort = sort(self.editor.here()); lines.push(format!("{}: {}", SORTS[sort].0, styles.of(sort).told(colour_name))); lines.push(format!("Paper: {}", sheets::at(&self.editor.document, self.editor.cursor().paragraph).told())); self.dialog = Some(Dialog::Told("Here", lines)); return Outcome::Redraw; }
        };
        self.told(done)
    }

    fn count(&mut self) {
        let count = |document: &Document| document.paragraphs.iter().filter(|p| !matches!(p.kind, Kind::Html | Kind::Matter | Kind::Kept) && crate::ends::of(p).is_none()).fold((0, 0, 0), |(paragraphs, words, chars), p| { let (w, c) = rows::counted(p.text()); (paragraphs + usize::from(c > 0), words + w, chars + c) });
        let (paragraphs, words, chars) = count(&crate::changes::clean(&self.editor.document));
        let mut lines = alloc::vec![format!("The document: {words} words, {chars} characters, {paragraphs} paragraphs")];
        if let Some(taken) = self.editor.taken() { let (paragraphs, words, chars) = count(&taken); lines.push(format!("Selected: {words} words, {chars} characters, {paragraphs} paragraphs")); }
        self.dialog = Some(Dialog::Told("Words", lines));
    }
    fn heads(&mut self) {
        let numbers = headings::numbers(&self.editor.document);
        let heads: Vec<_> = rows::outline(&self.editor.document).into_iter().map(|(level, words, nth)| (level, numbers.get(&nth).map_or(words.clone(), |number| headings::before(number, &words)), nth)).collect();
        if heads.is_empty() { return self.say(false, "There are no headings yet: # and a space at the beginning of a line makes one"); }
        // The heading the cursor is under.
        let here = self.editor.cursor().paragraph;
        let selected = heads.iter().rposition(|(_, _, nth)| *nth <= here).unwrap_or(0);
        self.dialog = Some(Dialog::Heads(heads, ListState { selected, top: 0 }));
    }
    // What a reference can lead to; the one at the cursor is chosen, or what comes next.
    fn targets(&mut self) {
        let document = &self.editor.document;
        let all = refers::targets(document);
        if all.is_empty() { return self.say(false, "There is nothing to refer to yet: a heading, or a caption with a number"); }
        let (old, here) = (self.editor.reference().and_then(|id| refers::place(document, id)), self.editor.cursor().paragraph);
        let selected = old.and_then(|old| all.iter().position(|one| one.paragraph == old)).or_else(|| all.iter().position(|one| one.paragraph > here)).unwrap_or(all.len() - 1);
        self.dialog = Some(Dialog::Targets(all, ListState { selected, top: 0 }));
    }
    // Where a link leads: a heading here, another document, or an address for the clipboard.
    fn follow(&mut self) -> Outcome {
        self.follows(true);
        if self.editor.follow_note() { return Outcome::Redraw; }
        if let Some(id) = self.editor.reference() {
            let Some(paragraph) = refers::place(&self.editor.document, id) else { self.say(false, "What this leads to is not here any more"); return Outcome::Redraw };
            return self.go(Place { paragraph, at: 0 }, false);
        }
        let Some(Thing::Link { to, .. }) = self.editor.link().and_then(|(id, ..)| self.editor.document.get(id)).cloned() else { let list = contents::levels(self.editor.here()).is_some(); self.say(list, if list { "Ctrl with a press on a line of the list leads to its heading" } else { "There is no link or note here" }); return Outcome::Redraw };
        let (file, part) = to.split_once('#').map_or((to.as_str(), ""), |(file, part)| (file, part));
        if file.is_empty() {
            // A name the file gives a place, or the words of a heading.
            let named = office::xml::escaped(part);
            let named = [format!(" text:name=\"{named}\""), format!(" w:name=\"{named}\"")];
            let place = self.editor.document.paragraphs.iter().enumerate().find_map(|(paragraph, p)| p.rich.spans().find(|(_, look)| matches!(self.editor.document.get(look.object), Some(Thing::Kept(kept)) if kept.what == "place" && named.iter().any(|named| kept.file.contains(named)))).map(|(range, _)| Place { paragraph, at: range.start }));
            if let Some(place) = place { return self.go(place, false); }
            // LibreOffice's own way to name a heading: its number and its words.
            let part = part.replace("%20", " ");
            let wanted = part.strip_suffix("|outline").map_or_else(|| part.to_lowercase(), |words| slug(words.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')));
            return match rows::outline(&self.editor.document).into_iter().find(|(_, words, _)| slug(words) == wanted) { Some((.., paragraph)) => self.go(Place { paragraph, at: 0 }, false), None => { self.say(false, "There is no such heading here"); Outcome::Redraw } };
        }
        if !file.contains(':') && (files::page(file) || [".md", ".markdown", ".txt", ".odt", ".docx"].iter().any(|end| file.to_lowercase().ends_with(end))) {
            let path = path::resolve(parent(&self.file.path), &file.replace("%20", " "));
            return self.then(Then::Open(path));
        }
        self.say(true, if self.system { "The address is copied: nothing here opens it yet" } else { "Nothing here opens it yet" });
        if self.system { (self.clip, self.clip_text) = (None, None); Outcome::Copy(to) } else { Outcome::Redraw }
    }

    pub(crate) fn ask(&mut self, asked: Asked) -> Outcome {
        let editor = &self.editor;
        let own = |end: &str| { let path = &self.file.path; if path.is_empty() { join(&self.root, &format!("document{end}")) } else { let from = path.len() - name_of(path).len(); format!("{}{end}", path[from..].rfind('.').filter(|&at| at > 0).map_or(path.as_str(), |at| &path[..from + at])) } };
        let form = match asked {
            Asked::SaveAs => Form::new("Save as").text("The file, .docx, .odt or .md; a copy, .pdf or .html:", &if self.file.path.is_empty() || self.borrowed() { own(files::end(self.file.format)) } else { self.file.path.clone() }),
            Asked::WebPage => Form::new("A copy as a web page").text("The file, .html:", &own(".html")),
            Asked::Paper => Form::new("A copy as PDF").text("The file, .pdf:", &own(".pdf")),
            Asked::Sheet => {
                let paper = sheets::at(&editor.document, editor.cursor().paragraph);
                let names: Vec<String> = NAMED.iter().map(|(name, wide, high)| format!("{name}  {} x {}", millimetres(*wide), millimetres(*high))).chain([String::from("another one")]).collect();
                let at = paper.name().and_then(|(name, _)| NAMED.iter().position(|(other, ..)| *other == name)).unwrap_or(NAMED.len());
                Form::new("The paper and its margins").pick("Its size, mm", names, at).tick("On its side", paper.wide > paper.high).text("Another size, width x height in mm:", &paper.size(" x ")).text("Margins, mm: above, right, below, left; or one for all", &paper.sides(", ")).pick("For", papered_for(editor).iter().map(|(name, _)| String::from(*name)).collect(), 0)
            }
            Asked::Ends => {
                let (ends, [head, foot]) = (Ends::new(&editor.document), sheets::first(&editor.document).ends);
                Form::new("Heads and feet of the pages").tick("The first page has its own", ends.has(On::First)).tick("Even pages have their own", ends.has(On::Even)).text("The head from the paper's upper edge, mm:", &millimetres(head)).text("The foot from its lower edge, mm:", &millimetres(foot))
            }
            Asked::Contents => {
                let here = editor.here();
                if let Err(why) = editor.lists_contents() { self.say(false, why); return Outcome::Redraw; }
                let form = Form::new(if contents::levels(here).is_some() { "This list of contents" } else { "List of contents" }).note(String::from("It is made of the headings, and is always as they are"));
                form.pick("Of", (1..=6).map(|level| format!("headings {}", down_to(level))).collect(), usize::from(contents::levels(here).unwrap_or(contents::USUAL)) - 1)
            }
            Asked::Caption => {
                let of = editor.captioned().map_or(Of::Picture, |(of, ..)| of);
                let form = Form::new("Caption").note(String::from("The number is counted: it is always right")).text("The word before the number:", &series::usual(&editor.document, of));
                if editor.here().kind == Kind::Caption { form } else { form.text("What it says:", "").pick("It stands", ["Below", "Above"].map(String::from).to_vec(), usize::from(of == Of::Table)) }
            }
            Asked::Reference(nth) => {
                let ways = refers::ways(&editor.document, nth);
                let was = editor.reference().and_then(|id| match editor.document.get(id) { Some(Thing::Refer { by, .. }) => Some(*by), _ => None });
                Form::new("Reference").note(String::from("It follows what it leads to: it is always right")).pick("What it says", ways.iter().map(|(_, name)| name.clone()).collect(), ways.iter().position(|(by, _)| Some(*by) == was).unwrap_or(0))
            }
            Asked::Link => {
                let (to, title) = editor.link().and_then(|(id, ..)| match editor.document.get(id) { Some(Thing::Link { to, title }) => Some((to.clone(), title.clone())), _ => None }).unwrap_or_default();
                Form::new("Link").note(String::from("Without an address the link goes and its words stay")).text("Where it leads:", &to).text("A title, shown when it is pointed at:", &title)
            }
            Asked::Image => {
                let (from, words, title, width, site) = editor.image().and_then(|(_, id)| match editor.document.get(id) { Some(Thing::Image { from, words, title, width, site, .. }) => Some((from.clone(), words.clone(), title.clone(), *width, *site)), _ => None }).unwrap_or_default();
                let form = Form::new("Picture").text("The file or address:", &from).text("What it shows, in words:", &words).text("A title:", &title).text("Its width in % of the text's; empty: its own", &if width > 0 { format!("{width}") } else { String::new() });
                walling::standing(form, site, true)
            }
            Asked::Pose => match editor.image().and_then(|(_, id)| editor.document.get(id)) { Some(Thing::Image { pose, .. }) => walling::posing(pose), _ => { self.say(false, "Put the cursor before a picture first"); return Outcome::Redraw; } },
            Asked::Box => {
                // One that is new is at the right, beside the words.
                let own = editor.box_here().and_then(|id| match editor.document.get(id) { Some(Thing::Box(own)) => Some(own.clone()), _ => None });
                if own.is_none() { if let Err(why) = editor.calls_box() { self.say(false, why); return Outcome::Redraw; } }
                walling::boxed(&own.unwrap_or_else(boxes::Boxed::usual))
            }
            Asked::Table => Form::new("New table").text("Columns:", "3").text("Rows:", "3").tick("The first row is a head", true),
            Asked::Looks => {
                if editor.here().raw() && editor.selection().is_none() { self.say(false, "Code has no looks"); return Outcome::Redraw; }
                let look = editor.look();
                let mut form = Form::new("Looks");
                for (name, mark) in MARKS { form = form.tick(name, editor.marked(mark)); }
                let ((inks, ink), (grounds, ground)) = (colours(look.colour, "As usual"), colours(look.behind, "None"));
                let fonts = core::iter::once("As usual").chain(FONTS[..LETTERS].iter().map(|(_, name, _)| *name)).map(String::from).collect();
                form.pick("Colour", inks, ink).pick("Behind it", grounds, ground).pick("Letters", fonts, look.font.map_or(0, |font| font as usize + 1)).text("Their size, in points; empty: as usual", &look.size.map_or(String::new(), points)).text("How much farther apart, in points; -0.5: closer", &look.apart.map_or(String::new(), between))
            }
            Asked::Style(sort) => restyling::form(&editor.document.styles, sort),
            Asked::Numbers => restyling::numbering(&editor.document.styles, editor.here()),
            Asked::Signs => match editor.innermost() {
                Some((item, depth)) => restyling::listing(editor.document.signs(item.signs), &item, depth, &self.begins_with(&item, depth)),
                None => { self.say(false, "The cursor is in no list"); return Outcome::Redraw; }
            },
            Asked::Stand => match restyling::stand(&editor.document.styles, &editor.document.paragraphs[editor.lines()]) { Ok(form) => form, Err(why) => { self.say(false, why); return Outcome::Redraw; } },
            Asked::Stops => match restyling::stops(&editor.document.styles, &editor.document.paragraphs[editor.lines()]) { Ok(form) => form, Err(why) => { self.say(false, why); return Outcome::Redraw; } },
            Asked::Spread => match editor.spread(editor.cursor().paragraph) { Some((own, columns)) => restyling::spread(&own, columns), None => { self.say(false, "The cursor is in no table"); return Outcome::Redraw; } },
            Asked::Walls => match editor.walls() { Some((own, head, many)) => walling::form(&own, head, many), None => { self.say(false, "The cursor is in no table"); return Outcome::Redraw; } },
            Asked::Around => match editor.surrounded() { Some(own) => walling::around(&own), None => { self.say(false, "Code and what is kept as it is have no lines or ground of their own"); return Outcome::Redraw; } },
            Asked::Info => { if editor.here().kind != Kind::Code { self.say(false, "This is no code: F6 makes it so"); return Outcome::Redraw; } Form::new("Code").text("What it is written in, as rust or sh:", &editor.here().info) }
            Asked::Find | Asked::Replace => { self.asks_find(asked == Asked::Replace); return Outcome::Redraw; }
            Asked::Words(_) | Asked::Name => return Outcome::Ignored,
        };
        self.dialog = Some(Dialog::Form(asked, form));
        Outcome::Redraw
    }

    fn answer(&mut self, asked: Asked, mut form: Form) -> Outcome {
        macro_rules! wrong { ($why:expr) => {{ form.wrong = Some(String::from($why)); self.dialog = Some(Dialog::Form(asked, form)); return Outcome::Redraw; }} }
        let done = match asked {
            Asked::SaveAs | Asked::WebPage | Asked::Paper => return self.save_as(asked, form),
            Asked::Words(saying) => return self.takes_words(saying, form),
            Asked::Name => return self.takes_name(&form),
            Asked::Link => self.editor.set_link(form.typed(0), form.typed(1)),
            Asked::Image => {
                let from = form.typed(0).trim();
                if from.is_empty() { wrong!("a picture needs a file or an address"); }
                let site = match walling::stood(&form, 4, true) { Ok(site) => site, Err(why) => wrong!(why) };
                let most = if site.is_some() { WIDEST } else { 100 };
                let width = match form.typed(3).trim().trim_end_matches('%') { "" => 0, typed => match typed.parse::<u8>() { Ok(width) if (1..=most).contains(&width) => width, _ => wrong!(if site.is_some() { "the width is 1 to 250, or nothing" } else { "the width is 1 to 100, or nothing" }) } };
                let pose = match self.editor.image().and_then(|(_, id)| self.editor.document.get(id)) { Some(Thing::Image { pose, .. }) => *pose, _ => Default::default() };
                let image = Thing::Image { from: String::from(from), words: String::from(form.typed(1).trim()), title: String::from(form.typed(2).trim()), width, site, pose };
                self.editor.set_image(image)
            }
            Asked::Pose => {
                let new = match walling::posed(&form) { Ok(new) => new, Err(why) => wrong!(why) };
                match self.editor.image().and_then(|(_, id)| self.editor.document.get(id)).cloned() { Some(Thing::Image { from, words, title, width, site, pose }) if pose != new => self.editor.set_image(Thing::Image { from, words, title, width, site, pose: new }), _ => Ok(()) }
            }
            Asked::Box => {
                let own = self.editor.box_here().and_then(|id| match self.editor.document.get(id) { Some(Thing::Box(own)) => Some(own.clone()), _ => None });
                let new = match walling::reboxed(&form, own.as_ref().unwrap_or(&boxes::Boxed::usual())) { Ok(new) => new, Err(why) => wrong!(why) };
                if own.is_some() { self.editor.set_box(new) } else { self.editor.put_box(new) }
            }
            Asked::Table => match (form.typed(0).trim().parse(), form.typed(1).trim().parse()) {
                (Ok(columns), Ok(rows)) => match self.editor.insert_table(rows, columns, form.ticked(2)) { Err(why) => wrong!(why), done => done },
                _ => wrong!("two numbers are needed"),
            },
            Asked::Looks => {
                let was = self.editor.look();
                let marks = MARKS.iter().enumerate().fold((0, 0), |(on, off), (nth, (_, mark))| match (self.editor.marked(*mark), form.ticked(nth)) { (false, true) => (on | mark, off), (true, false) => (on, off | mark), _ => (on, off) });
                if marks.0 & RAISED != 0 && marks.0 & LOWERED != 0 { wrong!("raised or lowered, not both"); }
                if marks.0 & CAPITALS != 0 && marks.0 & SMALL != 0 { wrong!("capitals or small ones, not both"); }
                let picked = |at: usize, was: Option<[u8; 3]>| match form.picked(at) { 0 => None, nth => COLOURS.get(nth - 1).map_or(was, |(_, colour)| Some(*colour)) };
                let (colour, behind) = (picked(MARKS.len(), was.colour), picked(MARKS.len() + 1, was.behind));
                let font = form.picked(MARKS.len() + 2).checked_sub(1).map(|nth| FONTS[nth].0);
                let size = match form.typed(MARKS.len() + 3).trim() { "" => None, typed => match from_points(typed).filter(|size| SIZES.contains(size)) { Some(size) => Some(size), None => wrong!("the size is a number of points, 2 to 200") } };
                let apart = match form.typed(MARKS.len() + 4).trim() { "" => None, typed => match from_between(typed).filter(|apart| APART.contains(apart)) { Some(apart) => Some(apart), None => wrong!("letters are -20 to 100 points farther apart") } };
                self.editor.looks(|look| {
                    look.marks = look.marks & !marks.1 | marks.0;
                    for (_, mark) in MARKS { if marks.0 & mark != 0 { look.marks &= !opposite(mark); } }
                    // What was not touched stays as each word has it.
                    if colour != was.colour { look.colour = colour; }
                    if behind != was.behind { look.behind = behind; }
                    if size != was.size { look.size = size; }
                    if apart != was.apart { look.apart = apart; }
                    // Code is in letters of one width: that was asked for now, or other letters were.
                    if font != was.font { look.font = font; if font.is_some() && marks.0 & CODE == 0 { look.marks &= !CODE; } }
                })
            }
            Asked::Info => self.editor.info(form.typed(0)),
            Asked::Contents => self.editor.contents(form.picked(0) as u8 + 1),
            Asked::Reference(nth) => { let by = refers::ways(&self.editor.document, nth).get(form.picked(0)).map_or(By::Words, |(by, _)| *by); self.editor.refer(nth, by) }
            Asked::Caption => self.editor.caption(form.typed(0), form.typed(1), form.picked(2) == 1),
            Asked::Numbers => {
                let was = self.editor.document.styles;
                let (styles, stand) = match restyling::numbered(&form, &was, self.editor.here()) { Ok(done) => done, Err(why) => wrong!(why) };
                let done = self.editor.restyled(styles).and_then(|()| if stand == Stand::default() { Ok(()) } else { self.editor.stand(stand) });
                if styles != was { let all: Vec<String> = (0..headings::LEVELS).map(|level| headings::told(&styles.numbers, level)).filter(|told| !told.is_empty()).collect(); self.say(true, if all.is_empty() { "The headings have no numbers".into() } else { format!("Headings: {}", all.join("; ")) }); }
                done
            }
            Asked::Signs => {
                let Some((item, depth)) = self.editor.innermost() else { return Outcome::Redraw };
                match restyling::listed(&form, self.editor.document.signs(item.signs), &item, depth) {
                    Err(why) => wrong!(why),
                    Ok(None) => Ok(()),
                    Ok(Some(wish)) => {
                        let done = self.editor.sign(wish);
                        if let Some((item, depth)) = self.editor.innermost().filter(|_| done.is_ok()) { let now = self.begins_with(&item, depth); self.say(true, format!("The item here begins with {now}")); }
                        done
                    }
                }
            }
            Asked::Stand => match restyling::stood(&form, &self.editor.document.styles, &self.editor.document.paragraphs[self.editor.lines()]) {
                Err(why) => wrong!(why),
                Ok(stand) if stand == Stand::default() => Ok(()),
                Ok(stand) => self.editor.stand(stand),
            },
            Asked::Stops => match restyling::stopped(&form, &self.editor.document.styles, &self.editor.document.paragraphs[self.editor.lines()]) {
                Err(why) => wrong!(why),
                Ok((None, None)) => Ok(()),
                Ok((stops, step)) => self.editor.tabs(stops, step),
            },
            Asked::Spread => {
                let Some((was, columns)) = self.editor.spread(self.editor.cursor().paragraph) else { return Outcome::Redraw };
                match restyling::spread_out(&form, columns) { Err(why) => wrong!(why), Ok(spread) if spread == was => Ok(()), Ok(spread) => self.editor.spread_out(spread) }
            }
            Asked::Walls => {
                let Some((own, head, many)) = self.editor.walls() else { return Outcome::Redraw };
                match walling::answered(&form, &own, head, many) { Err(why) => wrong!(why), Ok(wish) => self.editor.walled(wish) }
            }
            Asked::Around => {
                let Some(own) = self.editor.surrounded() else { return Outcome::Redraw };
                match walling::surrounded(&form, &own) { Err(why) => wrong!(why), Ok(wish) => self.editor.surround(wish) }
            }
            Asked::Style(sort) => {
                let was = self.editor.document.styles;
                let styles = match restyling::answered(&form, &was, sort) { Ok(styles) => styles, Err(why) => wrong!(why) };
                let done = self.editor.restyled(styles);
                if styles != was { self.say(true, format!("{}: {}", SORTS[sort].0, styles.of(sort).told(colour_name))); }
                done
            }
            Asked::Sheet => {
                let was = sheets::at(&self.editor.document, self.editor.cursor().paragraph);
                let mut paper = was;
                if form.typed(2).trim() != was.size(" x ") {
                    let Some(&[wide, high]) = numbers(form.typed(2)).as_deref() else { wrong!("a size is two numbers, as 210 x 297") };
                    (paper.wide, paper.high) = (wide, high);
                } else {
                    if let Some(&(_, wide, high)) = NAMED.get(form.picked(0)) { (paper.wide, paper.high) = (wide, high); }
                    if form.ticked(1) != (paper.wide > paper.high) { (paper.wide, paper.high) = (paper.high, paper.wide); }
                }
                // Two numbers are no margins: 15,5 is one of them.
                let Some(margins) = Paper::margined(form.typed(3)).or_else(|| number(form.typed(3).trim()).map(|one| [one; 4])) else { wrong!("margins are four numbers, or one") };
                paper.margins = margins;
                paper.ends = paper.ends.map(|end| end.min(paper.high / 2));
                let Some(paper) = paper.sound() else { wrong!("25.4 mm of text each way; no side over 1200 mm") };
                let Some(&(_, what)) = papered_for(&self.editor).get(form.picked(4)) else { return Outcome::Redraw };
                let version = self.editor.version;
                let done = self.editor.papered(paper, what);
                if self.editor.version != version { let of = match what { For::All => "", For::Part(_) => " of this part", For::Rest => " from here on", For::Selected => " of what is selected" }; self.say(true, format!("The paper{of}: {}", paper.told())); }
                done
            }
            Asked::Ends => {
                let was = sheets::first(&self.editor.document);
                let (Some(head), Some(foot)) = (number(form.typed(2).trim()), number(form.typed(3).trim())) else { wrong!("how far they stand from the edges is a number each") };
                let Some(paper) = (Paper { ends: [head, foot], ..was }).sound() else { wrong!("no farther than the middle of the page") };
                let (own, ends) = ([form.ticked(0), form.ticked(1)], Ends::new(&self.editor.document));
                if paper != was || own != [ends.has(On::First), ends.has(On::Even)] {
                    let done = self.editor.heads(own, paper);
                    self.say(true, format!("Heads and feet: {}, {} and {} mm from the edges", match own { [false, false] => "the same on all pages", [true, false] => "the first page has its own", [false, true] => "even pages have their own", _ => "the first page and even ones have their own" }, millimetres(head), millimetres(foot)));
                    done
                } else { Ok(()) }
            }
            Asked::Find | Asked::Replace => {
                let to = usize::from(asked == Asked::Replace);
                let query = Query { text: String::from(form.typed(0)), case: form.ticked(1 + to), words: form.ticked(2 + to), regular: form.ticked(3 + to) };
                if query.text.is_empty() { wrong!("what is to be found?"); }
                match query.compile() { Err(error) => wrong!(error.why), Ok(regex) => if to == 1 { if let Err(error) = query.replacement(form.typed(1), &regex) { wrong!(error.why); } } }
                self.query = query;
                if to == 0 { return self.search(false); }
                self.with = String::from(form.typed(1));
                return self.replace(form.ticked(5));
            }
        };
        self.told(done)
    }

    // --- Files ---

    // What is asked for; a changed document is saved or given up first.
    pub(crate) fn then(&mut self, then: Then) -> Outcome {
        if !self.editor.modified() { return self.go_on(then); }
        self.then = then;
        self.dialog = Some(Dialog::Unsaved(0));
        Outcome::Redraw
    }
    /// Its window was closed (000-APP-0323): as F10, once what is open is put away. The question about a changed document stays.
    pub fn closes(&mut self) -> Outcome {
        if matches!((&self.dialog, &self.then), (Some(Dialog::Unsaved(_)), Then::Quit)) { return Outcome::Redraw; }
        (self.dialog, self.menu.open, self.asking, self.saving) = (None, false, None, None);
        self.takes_nothing();
        self.then(Then::Quit)
    }
    /// Whether it waits for an answer.
    pub fn waits(&self) -> bool { self.dialog.is_some() }
    pub(crate) fn busy(&self) -> bool { self.dialog.is_some() || self.asking.is_some() || self.menu.open }
    // What was to follow does not.
    fn gives_up(&mut self) { self.then = Then::Stay; self.takes_nothing(); }
    fn go_on(&mut self, then: Then) -> Outcome {
        match then { Then::Stay => {} Then::Quit => return Outcome::Quit, Then::Open(path) => return Outcome::Open(path), Then::New => self.opened(Document::default(), File::default(), String::new()) }
        Outcome::Redraw
    }

    // Whether there is no file that it can be saved to without a name.
    fn without_file(&self) -> bool { self.file.path.is_empty() || self.file.read_only || self.borrowed() }
    // Whether its file is one that stays as it is, by its name or by what is in it.
    fn borrowed(&self) -> bool { self.editor.document.source.page || files::template(&self.file.path) }
    fn save(&mut self) -> Outcome {
        if self.without_file() { return self.ask(Asked::SaveAs); }
        self.save_to(self.file.path.clone(), As::Document(self.file.format), true)
    }
    // A file of another name that does not hold all of the document is a copy: the document stays with its own.
    fn save_to(&mut self, path: String, shape: As, sure: bool) -> Outcome {
        (self.leaves, self.putting) = (Left::new(), Putting::default());
        self.saving = Some(Saving { path: path.clone(), shape, copy: true });
        let led = self.editor.document.leads((&self.file.path, self.file.format), &path, if let As::Document(format) = shape { Some(format) } else { None });
        let written = match shape {
            As::Page => { let hypertext::Page { text, left } = crate::desk::paint::painting(&self.editor.document, self.load, parent(&self.file.path), |paints| hypertext::page(&self.editor.document, name_of(&path), &|from| crate::pictures::led(self.put(from), parent(&self.file.path), parent(&path)), &|from| { let head = self.editor.document.source.picture(from, crate::pictures::HEAD).or_else(|| self.picture(from, crate::pictures::HEAD))?; pdf::pictures::Picture::of(&head).ok().map(|head| head.size()).or_else(|| crate::pictures::size(&head)) }, paints)); (self.written, self.leaves) = (text.into_bytes(), left); self.editor.document.returns(led); return self.offered(path, sure); }
            // The file itself is made while it is written.
            As::Paper => files::room(&self.editor.document).map(|()| None),
            As::Document(Format::Markdown) => files::room(&self.editor.document).map(|()| {
                let load = |path: &str, most: usize| (self.load)(path, most).or_else(|| if path.contains("%20") { (self.load)(&path.replace("%20", " "), most) } else { None });
                Some(files::marked(&self.editor.document, Pictures::beside(&self.editor.document, &path, (&self.file.path, self.file.format), &load)))
            }),
            As::Document(format) => {
                let load = |from: &str, most: usize| self.picture(led.pictures.get(from).map_or(from, String::as_str), most);
                files::written(&self.editor.document, format, self.now, &load, &|document| pdf::pages(document, &load)).map(|mut written| {
                    // By their addresses in the document.
                    written.album = written.album.into_iter().map(|(from, taken)| (led.pictures.get(&from).cloned().unwrap_or(from), taken)).collect();
                    Some(written)
                })
            }
        };
        self.editor.document.returns(led);
        let written = match written {
            Ok(Some(written)) => written,
            Ok(None) => { self.leaves = pdf::Paper::new(&crate::changes::clean(&self.editor.document), &|from, most| self.picture(from, most)).left; return self.offered(path, sure); }
            Err(why) => { self.saving = None; self.gives_up(); self.say(false, format!("Not saved: {why}")); return Outcome::Redraw; }
        };
        self.saving = Some(Saving { path: path.clone(), shape, copy: !sure && !self.without_file() && !written.left.is_empty() });
        (self.written, self.leaves, self.putting) = (written.bytes, written.left, Putting { album: written.album, outside: written.outside, beside: written.beside });
        if sure { let agreed = &self.agreed; self.leaves.retain(|(what, _)| !agreed.contains(what)); }
        if let Some(lost) = written.lost { self.dialog = Some(Dialog::Lost(path, sure, lost, 1)); return Outcome::Redraw; }
        self.offered(path, sure)
    }
    /// A picture beside the document, or so many of its first bytes.
    pub fn picture(&self, from: &str, most: usize) -> Option<Vec<u8>> {
        let from = self.put(from);
        let load = |from: &str| (self.load)(&path::resolve(parent(&self.file.path), from), most);
        load(from).or_else(|| if from.contains("%20") { load(&from.replace("%20", " ")) } else { None })
    }
    // Where the document's Markdown text leads for a picture.
    fn put<'a>(&'a self, from: &'a str) -> &'a str { self.editor.document.source.put(from, self.file.format) }
    /// The files that are written before that of [`Outcome::Save`]: pictures beside a Markdown text.
    pub fn beside(&self) -> impl Iterator<Item = (String, &[u8])> {
        let dir = self.saving.as_ref().map_or("", |saving| parent(&saving.path));
        self.putting.beside.iter().map(move |part| (path::resolve(dir, &part.name), part.bytes.as_slice()))
    }
    // It is written once it was agreed to what the file has no place for.
    fn offered(&mut self, path: String, sure: bool) -> Outcome {
        if self.leaves.is_empty() { return Outcome::Save { path, sure }; }
        self.dialog = Some(Dialog::Left(path, sure, core::mem::take(&mut self.leaves), 0));
        Outcome::Redraw
    }
    // The name typed for the file.
    fn save_as(&mut self, asked: Asked, mut form: Form) -> Outcome {
        let page = match asked { Asked::WebPage => Some(As::Page), Asked::Paper => Some(As::Paper), _ => None };
        let typed = form.typed(0).trim();
        let dir = if self.file.path.is_empty() { &self.root } else { parent(&self.file.path) };
        let mut path = if typed.contains([':', '/']) { String::from(typed) } else { join(dir, typed) };
        let name = name_of(&path);
        if name.is_empty() { form.wrong = Some(String::from("the file needs a name")); self.dialog = Some(Dialog::Form(asked, form)); return Outcome::Redraw; }
        if !name.contains('.') { path.push_str(page.unwrap_or(As::Document(self.file.format)).end()); }
        let own = !self.file.path.is_empty() && same(&path, &self.file.path);
        if page.is_some() && own && !self.borrowed() { form.wrong = Some(String::from("the document itself is in that file")); self.dialog = Some(Dialog::Form(asked, form)); return Outcome::Redraw; }
        // Under a wrong name it is still what it is.
        let shape = match page { Some(shape) => Ok(shape), None if own && !self.borrowed() => Ok(As::Document(self.file.format)), None => As::named(&path, self.file.format) };
        match shape {
            Ok(shape) => { let sure = own && !self.borrowed(); self.save_to(path, shape, sure) }
            Err(why) => { form.wrong = Some(String::from(why)); self.dialog = Some(Dialog::Form(asked, form)); Outcome::Redraw }
        }
    }
    // The question for a name again, for what was being written.
    fn asks_another(&mut self) -> Outcome { self.ask(match self.saving.as_ref().map(|saving| saving.shape) { Some(As::Page) => Asked::WebPage, Some(As::Paper) => Asked::Paper, _ => Asked::SaveAs }) }
    /// What is written for [`Outcome::Save`], but for a PDF file.
    pub fn bytes(&self) -> &[u8] { &self.written }
    /// Writes the file for [`Outcome::Save`], a part at a time; gives how many bytes it has.
    pub fn write(&mut self, sink: &mut pdf::file::Sink) -> Result<usize, String> {
        if let Some(Saving { path, shape: As::Paper, .. }) = &self.saving {
            let led = self.editor.document.leads((&self.file.path, self.file.format), path, None);
            let load = |from: &str, most: usize| self.picture(from, most);
            let name = name_of(path);
            let written = pdf::Paper::new(&crate::changes::clean(&self.editor.document), &load).write(name.rsplit_once('.').map_or(name, |name| name.0), self.now, sink);
            self.editor.document.returns(led);
            let (pages, bytes) = written?;
            self.sheets = pages;
            return Ok(bytes as usize);
        }
        // A web page has its pictures in it, and is not read here.
        let limit = if matches!(&self.saving, Some(Saving { shape: As::Page, .. })) { hypertext::LIMIT } else { files::limit(&self.written, "") };
        if self.written.len() > limit { return Err(format!("it would be larger than the {} MiB write reads", limit >> 20)); }
        sink(&self.written)?;
        Ok(self.written.len())
    }
    /// There is such a file already, and it was not said that it may go.
    pub fn exists(&mut self, path: String) { self.dialog = Some(Dialog::Over(path, 1)); }
    /// Whether the file `path`, as it is `now` on the disk, is asked about before it is written over: it is another one, or
    /// another program changed it since it was read here.
    pub fn asks_first(&mut self, path: &str, sure: bool, now: Option<Stamp>) -> bool {
        if !sure {
            let there = now.flatten().is_some();
            if there { self.exists(String::from(path)); }
            return there;
        }
        let changed = same(path, &self.file.path) && matches!((self.file.stamp, now), (Some(known), Some(now)) if known != now);
        if changed { (self.file.stamp, self.dialog) = (now, Some(Dialog::Changed(String::from(path), 1))); }
        changed
    }
    /// The file was written, or not.
    pub fn saved(&mut self, result: Result<usize, String>) -> Outcome {
        let then = core::mem::replace(&mut self.then, Then::Stay);
        self.written = Vec::new();
        let put = core::mem::take(&mut self.putting);
        let Some(Saving { path, shape, copy }) = self.saving.take() else { return Outcome::Redraw };
        let bytes = match result { Ok(bytes) => bytes, Err(why) => { self.takes_nothing(); self.say(false, format!("Not saved: {why}")); return Outcome::Redraw; } };
        let As::Document(format) = shape else {
            let pages = match (shape, self.sheets) { (As::Paper, 1) => String::from("1 page, "), (As::Paper, pages) => format!("{pages} pages, "), _ => String::new() };
            let without = match (self.talks().is_empty(), crate::changes::any(&self.editor.document)) { (true, false) => "", (false, false) => ", without the comments", (true, true) => ", as if all changes were accepted", _ => ", as if all changes were accepted, without the comments" };
            return self.copied(then, format!("A copy in {}: {pages}{bytes} bytes{without}", name_of(&path)));
        };
        let beside = match put.beside.as_slice() { [] => String::new(), [one, rest @ ..] => format!(", {} in {}", if rest.is_empty() { String::from("1 picture") } else { format!("{} pictures", rest.len() + 1) }, one.name.split('/').next().unwrap_or_default()) };
        if copy { return self.copied(then, format!("A copy in {}: {bytes} bytes{beside}. The document itself is in {}", name_of(&path), self.title())); }
        self.editor.is_saved();
        let another = self.file.path != path;
        let was = core::mem::replace(&mut self.file, File { path, format, read_only: false, stamp: None });
        // What was copied leads from there as well.
        if another { self.clip = self.clip.take().map(|clip| carried(clip, &self.editor.document.source, (&was.path, was.format), &self.file.path)); }
        let led = self.editor.document.settles((&was.path, was.format), &self.file.path, format, &put.album);
        let said = self.puts(put, another);
        if let Some(desk) = self.desk.as_mut().filter(|_| led) { desk.shelf.renew(); }
        let document = &self.editor.document;
        // The first time its file gets signs that only this program knows.
        let own = format == Format::Markdown && !document.source.own && settled::own(document);
        self.say(true, format!("Saved {bytes} bytes{said}{beside}{}", if own { ", with write's own signs for what Markdown has none for" } else { "" }));
        self.editor.document.source.own |= own;
        self.editor.document.source.page = false;
        let source = &mut self.editor.document.source;
        source.dressed = matches!(format, Format::Docx | Format::Odt);
        if format != Format::Odt { source.apart = [0; 2]; }
        self.go_on(then)
    }

    // The document has the pictures that went into its file; what is said of them: all those in `another` file, else the ones it had not.
    fn puts(&mut self, Putting { album, outside, .. }: Putting, another: bool) -> String {
        let source = &mut self.editor.document.source;
        let new = if self.file.format == Format::Markdown { 0 } else { album.keys().filter(|from| another || source.album.get(*from).is_none_or(|taken| taken.name.is_empty())).count() };
        let many = |count: usize| if count == 1 { String::from("1 picture") } else { format!("{count} pictures") };
        let said = match (new, outside) { (0, 0) => String::new(), (new, 0) => format!(", {} put in it", many(new)), (0, outside) => format!(", {} left beside it", many(outside)), (new, outside) => format!(", {} put in it, {outside} left beside it", many(new)) };
        let any = !album.is_empty();
        source.keeps(album);
        if any { if let Some(desk) = &mut self.desk { desk.shelf.renew(); } }
        said
    }

    // What was to follow waits for the document itself.
    fn copied(&mut self, then: Then, said: String) -> Outcome { self.say(true, said); if let Then::Stay = then { Outcome::Redraw } else { self.then(then) } }

    /// The names in the directory `dir`, asked for with [`Outcome::List`].
    pub fn listed(&mut self, dir: &str, names: Vec<Entry>) { self.dialog = Some(Dialog::Choose(Chooser::new(dir, &self.root, names))); }
    fn chosen(&mut self, chosen: Chosen) -> Outcome { match chosen { Chosen::List(dir) => Outcome::List(dir), Chosen::Open(path) => self.then(Then::Open(path)), Chosen::Nothing | Chosen::Cancel => Outcome::Redraw } }
    /// Another document is shown, with nothing to undo.
    pub fn opened(&mut self, mut document: Document, file: File, said: String) {
        if document.source.page { let load = self.load; crate::web::sized(&mut document, &|from, most| crate::desk::pictures::beside(load, parent(&file.path), from, most)); }
        // What was copied brings its pictures along.
        self.clip = self.clip.take().map(|clip| carried(clip, &self.editor.document.source, (&self.file.path, self.file.format), &file.path));
        self.editor = Editor::new(document);
        self.spelling.forget();
        // What only the file before it can say is nothing here.
        self.clip = self.clip.take().map(|clip| clip.loosened(false));
        self.agreed = Vec::new();
        self.view = View::new(&self.editor.document, self.view.inks);
        self.view.talks = self.settings.comments;
        (self.desk, self.held, self.talks) = (None, None, Talks::default());
        self.file = file;
        (self.dialog, self.notice, self.asking, self.then, self.saving, self.drag) = (None, None, None, Then::Stay, None, Drag::No);
        self.begins_keeping();
        if !said.is_empty() { self.say(true, said); }
        self.talks.unasked = self.editor.document.recording && !self.file.read_only;
    }
    /// It could not be done, and why.
    pub fn refused(&mut self, why: String) { (self.dialog, self.then) = (None, Then::Stay); self.takes_without_file(); self.say(false, why); }

    // --- Keys ---

    /// Whether the picture between this key and another such one may be left out (000-APP-0392): a letter, or one taken
    /// back, in the text or in a form. What it does depends on no picture, and it says nothing.
    pub fn hurries(&self, key: Key) -> bool {
        let writes = matches!(key.code(), Code::Char | Code::Backspace | Code::Delete) && !key.ctrl() && !key.alt();
        writes && !self.menu.open && self.asking.is_none() && self.held.is_none() && matches!(self.dialog, None | Some(Dialog::Form(..)))
    }

    pub fn key(&mut self, key: Key) -> Outcome {
        self.by_hand();
        let outcome = self.keyed(key);
        self.unrecorded();
        outcome
    }
    fn keyed(&mut self, key: Key) -> Outcome {
        self.presses.0 = 0;
        // A key while a picture's handle is held leaves the picture as it was.
        if self.held.is_some() { self.drag = Drag::No; self.leaves_handle(false); }
        if self.asking.is_some() { return self.answer_place(key); }
        if self.dialog.is_some() { return self.dialog_key(key); }
        if self.menu.open {
            if key.code() == Code::F(10) { self.menu.open = false; return self.then(Then::Quit); }
            if let MenuAction::Chosen(menu, item) = self.menu.key(key) { return self.command(menu, item); }
            return Outcome::Redraw;
        }
        self.notice = None;
        let (shift, ctrl, alt) = (key.shift(), key.ctrl(), key.alt());
        let cursor = self.editor.cursor();
        let takes = match key.code() {
            Code::Backspace | Code::Delete if !alt => Some((Some(key.code() == Code::Backspace), ctrl)),
            Code::Enter => Some((None, false)),
            Code::Char if !ctrl && !alt => Some((None, false)),
            _ => None,
        };
        self.talks();
        let unseen = takes.and_then(|(back, word)| self.unseen_beside(back, word).or_else(|| self.takes_talks(back, word)));
        let done = match key.code() {
            Code::Left | Code::Right => {
                let back = key.code() == Code::Left;
                // Without Shift the cursor goes to the end of what was selected.
                let to = match self.editor.selection() { Some((from, to)) if !shift && !ctrl => if back { from } else { to }, _ => self.editor.beside(cursor, back, ctrl) };
                return self.go(to, shift);
            }
            Code::Up | Code::Down | Code::PageUp | Code::PageDown if self.pages() => {
                let Some(desk) = &mut self.desk else { return Outcome::Ignored };
                let down = matches!(key.code(), Code::Down | Code::PageDown);
                let to = if matches!(key.code(), Code::Up | Code::Down) { desk.along(&self.editor, down) } else { desk.turned(&self.editor, down) };
                return self.go(to, shift);
            }
            Code::Up | Code::Down | Code::PageUp | Code::PageDown => {
                let page = self.view.height.max(2) as i64 - 1;
                let by = match key.code() { Code::Up => -1, Code::Down => 1, Code::PageUp => -page, _ => page };
                // A page turns the page: the cursor keeps its row on the screen.
                if by.abs() > 1 { self.view.scroll(&self.editor, by); }
                let to = self.view.along(&self.editor, by);
                return self.go(to, shift);
            }
            Code::Home => { let to = if ctrl { self.editor.first() } else { self.edge(false) }; return self.go(to, shift); }
            Code::End => { let to = if ctrl { self.editor.end() } else { self.edge(true) }; return self.go(to, shift); }
            Code::Enter if ctrl => self.editor.new_page(),
            Code::Enter if alt => self.editor.another(),
            Code::Enter if shift => self.editor.line_end(),
            Code::Enter => self.editor.enter(),
            Code::Tab => {
                if ctrl || self.editor.here().kind == Kind::Code && !shift { self.editor.typed('\t') }
                else if self.editor.selection().is_none() && self.editor.here().within.iter().rposition(|frame| matches!(frame, Frame::Cell(_))) > self.editor.here().within.iter().rposition(|frame| matches!(frame, Frame::Item(_))) { self.editor.next_cell(shift); Ok(()) }
                else { self.editor.tab(shift) }
            }
            Code::Backspace if alt => return self.command(1, 0),
            Code::Backspace => self.editor.erase(true, ctrl),
            Code::Delete => self.editor.erase(false, ctrl),
            Code::Esc => { self.editor.go(cursor, false); return Outcome::Redraw; }
            Code::F(1) => return if shift { self.command(1, 14) } else { self.command(6, 12) },
            Code::F(2) => return if shift { self.command(4, 20) } else { self.command(3, 10) },
            Code::F(3) => return self.command(0, 1),
            Code::F(4) => return self.command(0, if shift { 3 } else { 2 }),
            Code::F(5) => return if shift { self.command(7, 7) } else { self.command(6, if ctrl { 2 } else { 0 }) },
            Code::F(6) => return self.command(4, if shift { 13 } else { 0 }),
            Code::F(7) => return self.command(1, if ctrl { 12 } else if shift { 10 } else if alt { 11 } else { 9 }),
            Code::F(8) => return self.command(2, usize::from(shift)),
            Code::F(9) => { (self.menu.open, self.menu.menu, self.menu.item) = (true, 0, 0); return Outcome::Redraw; }
            Code::F(10) => return self.then(Then::Quit),
            Code::F(11) => return self.follow(),
            Code::Char if ctrl => {
                let (menu, item) = match key.letter() {
                    Some('n') => (0, 0), Some('o') => (0, 1), Some('s') => (0, 2),
                    Some('u') => (1, 0), Some('y') => (1, 1), Some('x') => (1, 2), Some('c') => (1, 3), Some('v') => (1, 4), Some('a') => (1, 8), Some('f') => (1, 9),
                    Some('k') => (2, 0), Some('b') => (3, 0), Some('i') => (3, 1), Some(' ') => (3, 13), Some('l') => (4, 1), Some('p') => (6, 2), Some('=' | '+') => (6, 3), Some('-' | '_') => (6, 4),
                    Some('t') => return { let done = self.editor.kind(Kind::Title); self.told(done) },
                    Some('0') => return { let done = if self.editor.here().kind == Kind::Body { Ok(()) } else { self.editor.kind(Kind::Body) }; self.told(done) },
                    Some(digit @ '1'..='6') => return { let done = self.editor.kind(Kind::Heading(digit as u8 - b'0')); self.told(done) },
                    _ => return Outcome::Ignored,
                };
                return self.command(menu, item);
            }
            Code::Char if alt => {
                let (menu, item) = match key.letter() { Some('u') => (3, 2), Some('i') => (4, 14), Some('o') => (4, 15), Some('t') => (5, 15), Some('s') => (3, 3), Some('c') => (3, 4), Some('.' | '>') => (3, 11), Some(',' | '<') => (3, 12), Some('n') => (2, 3), Some('l') => (4, 2), Some('b') => (4, 3), Some('x') => (4, 4), Some('q') => (4, 5), Some('k') => (7, 0), Some('a') => (7, 1), Some('d') => (7, 3), Some('e') => (7, 16), Some('j') => (7, if shift { 6 } else { 5 }), Some('g') => (7, if shift { 11 } else { 10 }), Some('y') => (7, 12), Some('z') => (7, 13), _ => return Outcome::Ignored };
                return self.command(menu, item);
            }
            Code::Char => match key.text() { Some(c) => self.editor.typed(c), None => return Outcome::Ignored },
            _ => return Outcome::Ignored,
        };
        if let (Some(unseen), Ok(())) = (unseen, done) { self.say(true, unseen); }
        self.told(done)
    }

    // The first or the last place of the line the cursor is on.
    fn edge(&mut self, end: bool) -> Place { if self.pages() { if let Some(desk) = &mut self.desk { return desk.edge(&self.editor, end); } } self.view.edge(&self.editor, end) }

    fn dialog_key(&mut self, key: Key) -> Outcome {
        let height = self.list.h;
        let closes = matches!(key.code(), Code::Esc | Code::F(10));
        match self.dialog.take() {
            Some(Dialog::Kept(offer, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(chosen) => self.answers_kept(offer, match chosen { Some(0) => Answer::Restore, Some(2) => Answer::Drop, _ => Answer::Later }),
                None => self.dialog = Some(Dialog::Kept(offer, selected)),
            },
            Some(Dialog::NotSaved(mut offers, mut list)) => match key.code() {
                Code::Enter => return self.take_up(offers.swap_remove(list.selected)),
                _ if closes => {}
                _ => { list.key(key, offers.len(), height); self.dialog = Some(Dialog::NotSaved(offers, list)); }
            },
            Some(Dialog::Changed(path, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => return Outcome::Save { path, sure: true },
                Some(Some(1)) => return self.ask(Asked::SaveAs),
                Some(_) => self.gives_up(),
                None => self.dialog = Some(Dialog::Changed(path, selected)),
            },
            None => return Outcome::Ignored,
            Some(shown @ (Dialog::Help | Dialog::Told(..))) => if !closes && !matches!(key.code(), Code::Enter | Code::F(1)) { self.dialog = Some(shown); },
            Some(Dialog::Spelling(mut asked, going)) => { let told = asked.key(key); self.spelled(asked, going, told); }
            Some(Dialog::Form(asked, mut form)) => match form.key(key) { Told::Nothing => self.dialog = Some(Dialog::Form(asked, form)), Told::Cancel => self.gives_up(), Told::Go => return self.answer(asked, form) },
            Some(Dialog::Kinds(mut list)) => match key.code() {
                Code::Enter => { let done = match KINDS[list.selected].1 { Kind::Code => self.editor.code(), kind if kind == self.editor.here().kind => Ok(()), kind => self.editor.kind(kind) }; return self.told(done); }
                _ if closes => {}
                _ => { list.key(key, KINDS.len(), height); self.dialog = Some(Dialog::Kinds(list)); }
            },
            Some(Dialog::Styles(mut list)) => match key.code() {
                Code::Enter => return self.ask(Asked::Style(list.selected)),
                _ if closes => {}
                _ => { list.key(key, SORTS.len(), height); self.dialog = Some(Dialog::Styles(list)); }
            },
            Some(Dialog::Targets(all, mut list)) => match key.code() {
                Code::Enter => return self.ask(Asked::Reference(all[list.selected].paragraph)),
                _ if closes => {}
                _ => { list.key(key, all.len(), height); self.dialog = Some(Dialog::Targets(all, list)); }
            },
            Some(Dialog::Heads(heads, mut list)) => match key.code() {
                Code::Enter => return self.go(Place { paragraph: heads[list.selected].2, at: 0 }, false),
                _ if closes => {}
                _ => {
                    // A letter goes to the next heading that begins with it.
                    if let Some(c) = key.text() { let lower = c.to_lowercase().next(); if let Some(next) = (1..=heads.len()).map(|on| (list.selected + on) % heads.len()).find(|&at| heads[at].1.trim_start().chars().next().and_then(|c| c.to_lowercase().next()) == lower) { list.select(next, heads.len(), height); } }
                    list.key(key, heads.len(), height);
                    self.dialog = Some(Dialog::Heads(heads, list));
                }
            },
            Some(Dialog::Talk(talk)) => return self.talk_key(talk, key),
            Some(Dialog::Comments(mut all, mut list)) => match key.code() {
                Code::Enter => return self.chooses_comment(all.swap_remove(list.selected)),
                _ if closes => {}
                _ => { list.key(key, all.len(), height); self.dialog = Some(Dialog::Comments(all, list)); }
            },
            Some(Dialog::Choose(mut chooser)) => match chooser.key(key) { Chosen::Nothing => self.dialog = Some(Dialog::Choose(chooser)), chosen => return self.chosen(chosen) },
            Some(Dialog::Unsaved(mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => return self.save(),
                Some(Some(1)) => { let then = core::mem::replace(&mut self.then, Then::Stay); return self.go_on(then); }
                Some(_) => self.gives_up(),
                None => self.dialog = Some(Dialog::Unsaved(selected)),
            },
            Some(Dialog::Over(path, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => return Outcome::Save { path, sure: true },
                Some(Some(1)) => return self.asks_another(),
                Some(_) => self.gives_up(),
                None => self.dialog = Some(Dialog::Over(path, selected)),
            },
            Some(Dialog::Lost(path, sure, lost, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => return self.offered(path, sure),
                Some(Some(1)) => { self.gives_up(); return self.go(Place { paragraph: lost, at: 0 }, false); }
                Some(_) => self.gives_up(),
                None => self.dialog = Some(Dialog::Lost(path, sure, lost, selected)),
            },
            Some(Dialog::Left(path, sure, left, mut selected)) => match buttons_key(key, &mut selected, 3) {
                Some(Some(0)) => { if self.saving.as_ref().is_some_and(|saving| !saving.copy) { self.agreed.extend(left.into_iter().map(|(what, _)| what)); } return Outcome::Save { path, sure }; }
                Some(Some(1)) => return self.asks_another(),
                Some(_) => self.gives_up(),
                None => self.dialog = Some(Dialog::Left(path, sure, left, selected)),
            },
        }
        Outcome::Redraw
    }

    // --- The mouse ---

    /// The mouse at a cell with these buttons down, and how far its wheel turned.
    pub fn pointer(&mut self, x: usize, y: usize, buttons: u8, wheel: i32) -> Outcome { self.pointer_dot((x * CELL.0 + CELL.0 / 2, y * CELL.1 + CELL.1 / 2), buttons, wheel, 0) }
    pub(crate) fn points(&mut self, x: usize, y: usize, buttons: u8, wheel: i32, across: i32) -> Outcome {
        self.by_hand();
        let outcome = self.pointed(x, y, buttons, wheel, across);
        self.unrecorded();
        outcome
    }
    fn pointed(&mut self, x: usize, y: usize, buttons: u8, wheel: i32, across: i32) -> Outcome {
        let held = buttons & POINTER_LEFT != 0;
        let pressed = held && self.buttons & POINTER_LEFT == 0;
        self.buttons = buttons;
        if !held { self.drag = Drag::No; if let Some(outcome) = self.leaves_handle(true) { return outcome; } }
        if self.drag == Drag::Handle { return self.draws_handle(); }
        if self.asking.is_some() { return match self.foot.at(x, y).filter(|_| pressed) { Some(at) => { if let Some(asking) = &mut self.asking { asking.button = at; } self.answer_place(Key(keys::event(KEY_ENTER, 0, 0))) } None => Outcome::Ignored }; }
        if self.dialog.is_some() { return self.dialog_pointer(x, y, pressed, wheel); }
        if self.menu.open {
            let before = (self.menu.menu, self.menu.item);
            return match self.menu.pointer(x, y, 0, pressed) { Some(MenuAction::Chosen(menu, item)) => self.command(menu, item), Some(MenuAction::None) if (self.menu.menu, self.menu.item) == before => Outcome::Ignored, _ => Outcome::Redraw };
        }
        if self.pages() && (wheel != 0 || across != 0) { return self.wheels(wheel, across); }
        if wheel != 0 { return if self.view.scroll(&self.editor, 3 * wheel as i64) { Outcome::Redraw } else { Outcome::Ignored }; }
        if !held { return Outcome::Ignored; }
        let (width, height) = self.size;
        let pages = self.pages();
        let page = Rect::new(0, 1, width, height.saturating_sub(3).max(1));
        if pressed && y + 1 == height { return Key::from_event(keys::event(KEY_F1 + fkey_at(width, x) - 1, 0, self.modifiers)).map_or(Outcome::Ignored, |key| self.key(key)); }
        if pressed && y == 0 { (self.menu.open, self.menu.menu, self.menu.item) = (true, 0, 0); return Outcome::Redraw; }
        if (pressed && x + 1 == width && page.contains(x, y)) || self.drag == Drag::Bar {
            self.drag = Drag::Bar;
            let (nth, of) = (y.saturating_sub(page.y), page.h.saturating_sub(1));
            match &mut self.desk { Some(desk) if pages => desk.part(&self.editor, nth, of), _ => self.view.part(&self.editor, nth, of) }
            return Outcome::Redraw;
        }
        if pressed { if let Some(outcome) = self.press_card(x, y) { return outcome; } }
        if !pressed && self.drag != Drag::Text { return Outcome::Ignored; }
        if pressed && !page.contains(x, y) { return Outcome::Ignored; }
        // A drag over the edge takes the page along.
        if !pressed && (y < page.y || y >= page.bottom()) {
            let down = y >= page.bottom();
            match &mut self.desk { Some(desk) if pages => { let by = desk.line(); desk.scroll(&self.editor, if down { by } else { -by }); } _ => { self.view.scroll(&self.editor, if down { 1 } else { -1 }); } }
        }
        let (cell, row) = (x.saturating_sub(self.text.x), y.clamp(page.y, page.bottom() - 1) - page.y);
        if pressed {
            self.notice = None;
            if pages { if let Some(outcome) = self.press_sheet() { if self.held.is_some() { self.drag = Drag::Handle; } return outcome; } } else if self.press_box(x, row) { return Outcome::Redraw; }
        }
        let Some(to) = (if pages { self.sheet_place(!pressed || self.modifiers & MOD_SHIFT != 0) } else { self.view.place(&self.editor.document, cell, row) }) else { return Outcome::Ignored };
        if !pressed {
            if self.presses.0 > 1 || to == self.editor.cursor() { return Outcome::Ignored; }
            self.editor.go(to, true);
            return Outcome::Redraw;
        }
        self.drag = Drag::Text;
        self.follows(false);
        if self.modifiers & MOD_SHIFT != 0 { self.editor.go(to, true); return Outcome::Redraw; }
        self.presses = if self.presses.1 == to { (self.presses.0 % 3 + 1, to) } else { (1, to) };
        match self.presses.0 {
            2 => { let (from, to) = self.editor.word_at(to); self.editor.select(from, to); }
            3 => { let end = self.editor.document.paragraphs[to.paragraph].text().len(); self.editor.select(Place { at: 0, ..to }, Place { at: end, ..to }); }
            _ => self.editor.go(to, false),
        }
        if self.modifiers & MOD_CTRL != 0 {
            // A line of a list of contents leads to its heading.
            let listed = if pages { let (x, y) = self.on_sheets(); self.desk.as_mut().and_then(|desk| desk.listed_at(&self.editor, x, y)) } else { self.view.leads(&self.editor.document, row) };
            return match listed { Some(paragraph) => self.go(Place { paragraph, at: 0 }, false), None => self.follow() };
        }
        Outcome::Redraw
    }
    // A press on an item's box ticks it.
    fn press_box(&mut self, x: usize, row: usize) -> bool {
        let rows = self.view.rows(&self.editor.document);
        let Some(((_, row), laid)) = rows.get(row) else { return false };
        let (row, Some(x)) = (&laid.rows[*row], x.checked_sub(self.text.x)) else { return false };
        let Some(part) = row.parts.iter().filter(|part| part.x > x && part.from == 0 && part.x <= x + 4).min_by_key(|part| part.x) else { return false };
        let sign: String = row.cells[part.x - 4.min(part.x)..part.x].iter().map(|cell| cell.ch).collect();
        let boxed = self.editor.document.paragraphs[part.paragraph].within.iter().any(|frame| matches!(frame, Frame::Item(Item { ticked: Some(_), .. })));
        if !boxed || !matches!(sign.as_str(), "[ ] " | "[x] ") || row.cells[part.x - 4].at != NOWHERE { return false; }
        let _ = self.editor.tick_of(part.paragraph);
        true
    }

    fn dialog_pointer(&mut self, x: usize, y: usize, pressed: bool, wheel: i32) -> Outcome {
        let foot = self.foot;
        if let Some(Dialog::Talk(_)) = &self.dialog { if let Some(Dialog::Talk(talk)) = self.dialog.take() { return self.talk_pointer(talk, foot, x, y, pressed, wheel); } }
        if pressed {
            let key = match self.dialog.as_mut() { Some(Dialog::Unsaved(selected) | Dialog::Over(_, selected) | Dialog::Lost(.., selected) | Dialog::Left(.., selected) | Dialog::Kept(_, selected) | Dialog::Changed(_, selected)) => foot.choose(x, y, selected), Some(Dialog::Choose(_) | Dialog::Spelling(..)) | None => None, Some(_) => foot.answer(x, y) };
            if let Some(key) = key { return self.dialog_key(key); }
        }
        let rows = self.list;
        let (list, len) = match &mut self.dialog {
            Some(Dialog::Form(_, form)) => return if pressed && form.press(x, y) { Outcome::Redraw } else { Outcome::Ignored },
            Some(Dialog::Help | Dialog::Told(..)) if pressed => { self.dialog = None; return Outcome::Redraw; }
            Some(Dialog::Choose(chooser)) => {
                let Some(chosen) = chooser.pointer(x, y, pressed, wheel) else { return Outcome::Ignored };
                if chosen != Chosen::Nothing { self.dialog = None; }
                return self.chosen(chosen);
            }
            Some(Dialog::Spelling(asked, _)) => {
                let Some(told) = asked.pointer(x, y, pressed, wheel) else { return Outcome::Ignored };
                if let Some(Dialog::Spelling(asked, going)) = self.dialog.take() { self.spelled(asked, going, told); }
                return Outcome::Redraw;
            }
            Some(Dialog::Kinds(list)) => (list, KINDS.len()),
            Some(Dialog::Styles(list)) => (list, SORTS.len()),
            Some(Dialog::Heads(heads, list)) => (list, heads.len()),
            Some(Dialog::Targets(all, list)) => (list, all.len()),
            Some(Dialog::Comments(all, list)) => (list, all.len()),
            Some(Dialog::NotSaved(offers, list)) => (list, offers.len()),
            _ => return Outcome::Ignored,
        };
        if wheel != 0 { let to = (list.selected as i64 + wheel as i64).clamp(0, len as i64 - 1) as usize; list.select(to, len, rows.h); return Outcome::Redraw; }
        let row = list.top + y.saturating_sub(rows.y);
        if !pressed || !rows.contains(x, y) || row >= len { return Outcome::Ignored; }
        list.selected = row;
        self.dialog_key(Key(keys::event(KEY_ENTER, 0, 0)))
    }

    // --- Drawing ---

    /// Draws the screen; gives where the cursor is.
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let (w, h) = (grid.cols, grid.rows);
        self.size = (w, h);
        let page = Rect::new(0, 1, w, h.saturating_sub(3).max(1));
        // Beside the text stand the levels of headings, where there is room for them.
        let margin = if w >= 60 { 5 } else { usize::from(w >= 12) };
        let strip = self.strip(w);
        let most = w.saturating_sub(2 * margin + 1 + strip).max(1);
        let width = if self.settings.wide { most } else { most.min(80) };
        self.text = Rect::new(margin + (most - width) / 2, page.y, width, page.h);
        let cursor = if self.pages() { self.draw_sheets(grid, page); None } else { self.view.fit(&self.editor, width, page.h); self.draw_page(grid, page, margin, strip) };
        self.draw_top(grid, theme);
        self.draw_place(grid, h.saturating_sub(2), theme);
        fkey_bar(grid, h.saturating_sub(1), KEYS.labels(self.modifiers), theme);
        if self.menu.open { self.menu.draw(grid, 0, theme); return None; }
        if self.dialog.is_some() { return self.draw_dialog(grid, theme).filter(|(x, y)| *x < w && *y < h); }
        cursor.filter(|(x, y)| self.asking.is_none() && *x < w && *y < h)
    }

    fn draw_page(&mut self, grid: &mut Grid, page: Rect, margin: usize, strip: usize) -> Option<(usize, usize)> {
        let inks = self.view.inks;
        let text = self.text;
        let rows = self.view.rows(&self.editor.document);
        let (talks, tints) = (self.talks().to_vec(), self.tints());
        // The words of the comment at the cursor, and the row each comment begins at.
        let (open, mut said) = (tints.iter().find(|tint| tint.2).map(|tint| tint.1), Vec::new());
        let document = &self.editor.document;
        let (selection, at) = (self.editor.selection(), self.editor.cursor());
        grid.fill(page, ' ', Style::new(inks.signs, inks.desk));
        grid.fill(Rect::new(text.x - margin.min(text.x), page.y, text.w + 2 * margin, page.h), ' ', Style::new(inks.text, inks.paper));
        // A table wider than the page is moved so that the cursor is seen.
        let placed = rows.iter().enumerate().find_map(|(y, ((block, row), laid))| Some((y, *block, laid.rows[*row].cell_of(at.paragraph, at.at)?)));
        self.view.shift = placed.map_or((0, 0), |(_, block, x)| (block, if x > text.w { x + 1 - text.w } else { 0 }));
        for (y, ((block, nth), laid)) in (page.y..).zip(&rows) {
            let row = &laid.rows[*nth];
            let shift = if *block == self.view.shift.0 { self.view.shift.1 } else { 0 };
            for (x, cell) in row.cells.iter().skip(shift).take(text.w + 1).enumerate() { if x < text.w || cell.ch != ' ' { grid.put(text.x + x, y, if x == text.w { '►' } else { cell.ch }, cell.style); } }
            if let [part] = row.parts[..] {
                let paragraph = &document.paragraphs[part.paragraph];
                let level = match paragraph.kind { Kind::Title => String::from("T"), Kind::Heading(level) => format!("H{level}"), _ => String::new() };
                if part.from == 0 && !part.below && margin > 3 { grid.text(text.x - 4, y, &level, Style::new(inks.signs, inks.paper)); }
            }
            for part in row.parts.iter().filter(|part| !part.below) {
                let among = |of: &Extent| (part.paragraph, part.to) > (of.from.paragraph, of.from.at) && (part.paragraph, part.from) < (of.to.paragraph, of.to.at);
                if strip > 0 { for (id, _) in talks.iter().filter(|(_, extent)| among(extent)) { if !said.iter().any(|(known, _)| known == id) { said.push((*id, y - page.y)); } } }
                let Some(open) = open.filter(among) else { continue };
                for (x, cell) in (part.x..).zip(&row.cells[part.x..part.x + part.count]) {
                    let here = Place { paragraph: part.paragraph, at: cell.at as usize };
                    if x >= shift && x - shift < text.w && cell.at != NOWHERE && open.from <= here && here < open.to { grid.restyle(Rect::new(text.x + x - shift, y, 1, 1), Style::new(cell.style.fg, inks.saying)); }
                }
            }
            if self.settings.spelling {
                for part in row.parts.iter().filter(|part| !part.below) {
                    let words = self.spelling.marked(&self.editor, part.paragraph, part.from, part.to);
                    if words.is_empty() { continue; }
                    for (x, cell) in (part.x..).zip(&row.cells[part.x..part.x + part.count]) {
                        if x >= shift && x - shift < text.w && cell.at != NOWHERE && words.iter().any(|word| word.contains(&(cell.at as usize))) { grid.restyle(Rect::new(text.x + x - shift, y, 1, 1), Style::new(cell.style.fg, inks.wrong)); }
                    }
                }
            }
            let Some((from, to)) = selection else { continue };
            for part in row.parts.iter().filter(|part| (from.paragraph..=to.paragraph).contains(&part.paragraph) && !part.below) {
                let (start, end) = (if part.paragraph == from.paragraph { from.at } else { 0 }, if part.paragraph == to.paragraph { to.at } else { usize::MAX });
                let mut mark = |x: usize| if x >= shift && x - shift < text.w { grid.restyle(Rect::new(text.x + x - shift, y, 1, 1), inks.selected) };
                for (x, cell) in row.cells[part.x..part.x + part.count].iter().enumerate() { if cell.at != NOWHERE && (start..end).contains(&(cell.at as usize)) { mark(part.x + x); } }
                // The end of a paragraph is seen to be selected too.
                if part.paragraph < to.paragraph && part.to == document.paragraphs[part.paragraph].text().len() { mark(part.x + part.count); }
            }
        }
        // How far one is, in the last column.
        let count = document.paragraphs.len();
        if let (Some((first, _)), Some((last, laid))) = (rows.first(), rows.last()) {
            if first.0 > 0 || first.1 > 0 || laid.range.end < count || last.1 + 1 < laid.rows.len() {
                let (from, to) = (page.h * first.0 / count, (page.h * laid.range.end).div_ceil(count));
                for y in 0..page.h { grid.put(page.right() - 1, page.y + y, ' ', Style::new(inks.signs, if (from..to.max(from + 1)).contains(&y) { inks.signs } else { inks.desk })); }
            }
        }
        let beside = self.draw_cards(grid, Rect::new(page.right().saturating_sub(1 + strip), page.y, strip, page.h), &said, Style::new(inks.signs, inks.desk));
        if let Some((y, hue)) = beside { for x in text.right() + margin..page.right().saturating_sub(strip) { grid.put(x, y, '─', Style::new(hue, inks.desk)); } }
        placed.map(|(y, _, x)| (text.x + x - self.view.shift.1, page.y + y))
    }

    fn draw_top(&mut self, grid: &mut Grid, theme: &Theme) {
        let w = grid.cols;
        grid.fill(Rect::new(0, 0, w, 1), ' ', theme.status);
        let used = grid.text_max(1, 0, &format!("write: {}{}{}{}", self.title(), if self.editor.modified() { " *" } else { "" }, if self.file.read_only { " (read only)" } else { "" }, if self.editor.document.recording { " · changes recorded" } else { "" }), w.saturating_sub(2), theme.status);
        let state = if self.pages() { self.page_in_words(false) } else { format!("{} of {} ", self.editor.cursor().paragraph + 1, self.editor.document.paragraphs.len()) };
        if state.len() + used + 4 <= w { grid.text_right(w, 0, &state, theme.status); }
    }
    // The line above the keys: what is here, or what was said, or the question of a replacement.
    fn draw_place(&mut self, grid: &mut Grid, y: usize, theme: &Theme) {
        let w = grid.cols;
        if let Some(asking) = &self.asking {
            grid.fill(Rect::new(0, y, w, 1), ' ', theme.dialog);
            let used = grid.text(1, y, "Replace this?", theme.dialog);
            self.foot = Buttons::draw(grid, used + 3, y, &["Yes", "No", "All", "Stop"], Some(asking.button), theme.dialog, theme.selected);
            return;
        }
        if let Some((good, notice)) = &self.notice { return grid.text_padded(0, y, &format!(" {notice}"), w, if *good { theme.ok } else { theme.error }); }
        let look = self.look_in_words(false);
        grid.text_padded(0, y, &format!(" {}{}{}", self.place_in_words(), if look.is_empty() { "" } else { " · " }, look), w, theme.menu);
    }

    fn draw_dialog(&mut self, grid: &mut Grid, theme: &Theme) -> Option<(usize, usize)> {
        let rows = |of: usize, more: usize| of.clamp(1, grid.rows.saturating_sub(more).max(1));
        let title = self.title().to_string();
        let lost = if let Some(Dialog::Lost(_, _, lost, _)) = &self.dialog { self.editor.document.paragraphs.get(*lost).map_or(String::new(), |p| single(p.text()).chars().take(50).collect()) } else { String::new() };
        self.foot = Buttons::default();
        match self.dialog.as_mut()? {
            Dialog::Help => {
                let inner = dialog(grid, "write", 86, HELP.len() + 2, theme);
                for (y, line) in (inner.y..inner.bottom()).zip(HELP) { grid.text_max(inner.x + 1, y, line, inner.w.saturating_sub(2), theme.dialog); }
                None
            }
            Dialog::Told(title, lines) => { let lines: Vec<&str> = lines.iter().map(String::as_str).collect(); self.foot = message(grid, title, &lines, &["OK"], 0, theme); None }
            Dialog::Form(asked, form) => {
                if *asked == Asked::Looks {
                    let pick = |at: usize, none: u32| match form.picked(at) { 0 => none, nth => COLOURS.get(nth - 1).map_or(none, |(_, [r, g, b])| u32::from_be_bytes([0, *r, *g, *b])) };
                    let (ink, ground) = (pick(MARKS.len(), self.view.inks.text), pick(MARKS.len() + 1, self.view.inks.paper));
                    form.sample = Some((String::from("  The words will look so  "), Style::new(ink, ground)));
                }
                let (cursor, foot) = form.draw(grid, theme);
                self.foot = foot;
                cursor
            }
            Dialog::Spelling(asked, _) => asked.draw(grid, theme),
            Dialog::Kinds(list) => {
                let rows = rows(KINDS.len(), 7);
                let inner = dialog(grid, "The paragraph is", 40, rows + 4, theme);
                self.foot = Buttons::foot(grid, inner, &["OK", "Cancel"], theme);
                list.scroll(KINDS.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, (name, _)) in KINDS.iter().enumerate().skip(list.top).take(rows) { grid.text_padded(inner.x, inner.y + row - list.top, &format!(" {name}"), inner.w, if row == list.selected { theme.selected } else { theme.dialog }); }
                None
            }
            Dialog::Styles(list) => {
                let lines = restyling::list(&self.editor.document.styles, colour_name);
                let rows = rows(lines.len(), 7);
                let inner = dialog(grid, "How each kind looks", 90, rows + 4, theme);
                self.foot = Buttons::foot(grid, inner, &["Change", "Close"], theme);
                list.scroll(lines.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, line) in lines.iter().enumerate().skip(list.top).take(rows) { grid.text_padded(inner.x, inner.y + row - list.top, line, inner.w, if row == list.selected { theme.selected } else { theme.dialog }); }
                None
            }
            Dialog::Heads(heads, list) => {
                let rows = rows(heads.len(), 8);
                let inner = dialog(grid, "Headings", 70, rows + 4, theme);
                self.foot = Buttons::foot(grid, inner, &["Go there", "Cancel"], theme);
                list.scroll(heads.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, (level, words, _)) in heads.iter().enumerate().skip(list.top).take(rows) { grid.text_padded(inner.x, inner.y + row - list.top, &format!(" {:width$}{}", "", single(words), width = 2 * usize::from(*level)), inner.w, if row == list.selected { theme.selected } else { theme.dialog }); }
                None
            }
            Dialog::Targets(all, list) => {
                let rows = rows(all.len(), 8);
                let inner = dialog(grid, "What the reference leads to", 70, rows + 4, theme);
                self.foot = Buttons::foot(grid, inner, &["Choose", "Cancel"], theme);
                list.scroll(all.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, one) in all.iter().enumerate().skip(list.top).take(rows) { grid.text_padded(inner.x, inner.y + row - list.top, &format!(" {:width$}{}", "", single(&one.line), width = 2 * usize::from(one.level.unwrap_or(1))), inner.w, if row == list.selected { theme.selected } else { theme.dialog }); }
                None
            }
            Dialog::Talk(_) => { self.foot = self.draw_talk(grid, theme); None }
            Dialog::Comments(all, list) => {
                let rows = rows(all.len(), 8);
                let inner = dialog(grid, "Comments", 76, rows + 4, theme);
                self.foot = Buttons::foot(grid, inner, &["Go there", "Cancel"], theme);
                list.scroll(all.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, (_, _, words)) in all.iter().enumerate().skip(list.top).take(rows) { grid.text_padded(inner.x, inner.y + row - list.top, &format!(" {}", crate::cards::cut(words, inner.w.saturating_sub(2))), inner.w, if row == list.selected { theme.selected } else { theme.dialog }); }
                None
            }
            Dialog::Choose(chooser) => { let height = grid.rows.saturating_sub(10).clamp(1, 16); Some(chooser.draw(grid, height, "There are no files here", theme)) }
            Dialog::NotSaved(offers, list) => {
                let rows = rows(offers.len(), 8);
                let inner = dialog(grid, "Not saved last time", 72, rows + 4, theme);
                self.foot = Buttons::foot(grid, inner, &["Open", "Cancel"], theme);
                list.scroll(offers.len(), rows);
                self.list = Rect::new(inner.x, inner.y, inner.w, rows);
                for (row, offer) in offers.iter().enumerate().skip(list.top).take(rows) { grid.text_padded(inner.x, inner.y + row - list.top, &format!(" {}  {}", when(offer.head.at), if offer.head.path.is_empty() { "(a new document)" } else { &offer.head.path }), inner.w, if row == list.selected { theme.selected } else { theme.dialog }); }
                None
            }
            Dialog::Kept(offer, selected) => {
                let what = format!("{} as it was at {}", if offer.head.path.is_empty() { "A new document" } else { &offer.head.path }, when(offer.head.at));
                self.foot = message(grid, "It was not saved last time", &[&what, if offer.changed { "The file has been changed since." } else { "Put it back?" }], &["Restore", "Later", "Throw away"], *selected, theme);
                None
            }
            Dialog::Changed(path, selected) => { self.foot = message(grid, "The file is another one now", &[&format!("Another program changed {} since it was read here.", name_of(path)), "Write over it?"], &["Write over it", "Another name", "Cancel"], *selected, theme); None }
            Dialog::Unsaved(selected) => { self.foot = message(grid, "Not saved yet", &[&format!("{title} has changed. Save it?")], &["Save", "Don't save", "Cancel"], *selected, theme); None }
            Dialog::Over(path, selected) => { self.foot = message(grid, "There is such a file", &[&format!("{} is there already", name_of(path)), "Write over it?"], &["Write over it", "Another name", "Cancel"], *selected, theme); None }
            Dialog::Left(path, _, left, selected) => {
                let left = files::in_words(left);
                let shown = rows(left.len(), 12);
                let head = format!("{} has no place for:", name_of(path));
                let more = if left.len() > shown { format!("and {} more", left.len() - shown + 1) } else { String::new() };
                let mut lines: Vec<&str> = alloc::vec![&head];
                lines.extend(left.iter().take(if more.is_empty() { shown } else { shown - 1 }).map(String::as_str));
                if !more.is_empty() { lines.push(&more); }
                self.foot = message(grid, "Not all of it goes into the file", &lines, &["Save it so", "Another name", "Cancel"], *selected, theme);
                None
            }
            Dialog::Lost(_, _, nth, selected) => { self.foot = message(grid, "Not all of it can be saved", &[&format!("Paragraph {} would be read otherwise than it is here:", *nth + 1), &lost], &["Save anyway", "Go there", "Cancel"], *selected, theme); None }
        }
    }
}
