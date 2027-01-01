//! A document as `write` holds it (258-APP-0338): paragraphs in a row, each with the containers it stands in and its text in
//! runs of one look. Whatever a change does is a stretch of paragraphs replaced by another, so that undo needs nothing else.
//! No system calls: tested on the host by tests/write_host.rs.
use crate::ends::End;
use crate::figure::Figure;
use crate::paper::Paper;
use crate::stops::{self, Stops};
use crate::styles::{Font, Says, Styles, SORTS};
use crate::usual;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// The number of a container or of a thing; 0 is none.
pub type Id = u32;

/// What is said of words with no more than yes or no, a bit each.
pub type Marks = u16;
pub const STRONG: Marks = 1;
pub const EMPHASIS: Marks = 2;
pub const CODE: Marks = 4;
pub const STRUCK: Marks = 8;
pub const UNDERLINE: Marks = 16;
pub const RAISED: Marks = 32;
pub const LOWERED: Marks = 64;
/// All letters are shown as capitals; the words stay as they were written.
pub const CAPITALS: Marks = 128;
/// Small letters are shown as capitals that are smaller than the others.
pub const SMALL: Marks = 256;
/// Those that Markdown has no signs for.
pub const TOLD: Marks = UNDERLINE | RAISED | LOWERED | CAPITALS | SMALL;
/// What a kind of paragraphs can give all its words (000-APP-0412), one thing after another.
pub const GIVEN: [Marks; 4] = [STRONG, EMPHASIS, UNDERLINE, CAPITALS | SMALL];
/// Marks as they are shown: words that are in capitals and in small ones are in capitals.
pub const fn cased(marks: Marks) -> Marks { if marks & CAPITALS != 0 { marks & !SMALL } else { marks } }
/// The one that words cannot have with this one.
pub fn opposite(mark: Marks) -> Marks { match mark { RAISED => LOWERED, LOWERED => RAISED, CAPITALS => SMALL, SMALL => CAPITALS, _ => 0 } }
/// How a letter is shown among capitals: itself if it has no capital of one letter.
pub fn capital(c: char) -> char { let mut all = c.to_uppercase(); match (all.next(), all.next()) { (Some(one), None) => one, _ => c } }

/// A line's end in the file that is no more than a space to the reader.
pub const SOFT: char = '\n';
/// A line ended by the writer within a paragraph.
pub const HARD: char = '\u{2028}';
/// The character an object stands at.
pub const OBJECT: char = '\u{FFFC}';

/// How a stretch of text looks, and what it belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Look { pub marks: Marks, pub colour: Option<[u8; 3]>, pub behind: Option<[u8; 3]>, /** Its own letters, if they are not its kind's: serif or sans; those of one width are `CODE`. */ pub font: Option<Font>, /** Their size in 20ths of a point. */ pub size: Option<u16>, /** How much farther apart they are than their font has them, in the same; closer below 0 (000-APP-0422). */ pub apart: Option<i16>, /** The thing that is its link. */ pub link: Id, /** The thing an `OBJECT` is. */ pub object: Id, /** The styles its file gives it: a `Thing::Style`. */ pub face: Id, /** The comments it has: a `Thing::Said`. */ pub said: Id, /** What was done to it and is not settled yet: a `Thing::Change`. */ pub change: Id }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run { pub len: u32, pub look: Look }

/// What a text points to: a link, or an object in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thing {
    Link { to: String, title: String },
    /** `width`: hundredths of the text's width; 0: its own. `site`: where it stands; none: it is one of the words. `pose`: how it is cut, stretched, mirrored and turned. */ Image { from: String, words: String, title: String, width: u8, site: Option<crate::site::Site>, pose: crate::pose::Pose },
    /** A footnote by its name: its paragraphs stand in `Frame::Note` of the same number. */ Note(String),
    /** A box with words of its own, which stand in `Frame::Box` of the same number. */ Box(crate::boxes::Boxed),
    /** A tag of HTML, kept as it is. */ Tag(String),
    /** Styles of the file by their names there, the outermost first: what of a look has no place here. */ Style(String),
    /** What the file has and a document here has not, kept as it is. */ Kept(Kept),
    /** The comments a stretch of the text has, by their numbers. */ Said(Vec<Id>),
    /** The place of a comment that no words have. */ Spot(Id),
    /** What was done to words, or to a paragraph's end, and is not settled yet. */ Change(Change),
    /** How a table is spread out. */ Spread(Spread),
    /** How a cell looks that is not as `write` shows it otherwise. */ Walls(crate::walls::Walls),
    /** What a list's items begin with that is not as usual. */ Signs(crate::signs::Signs),
    /** The page's number, or how many pages there are. */ Count(Count),
    /** The number that the next one of a series of captions has, by the word they have (`series`). */ Nth { of: String, is: u32 },
    /** What is said of the paragraph with a name; `is`: what that is now, nothing for a page (`refers`). */ Refer { to: String, by: By, is: String },
}

/// What a reference says of a heading or a caption: its number, with the word before it; that of a caption alone; all its words;
/// those after the number; the page it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum By { Number, Digits, Words, Rest, Page }

/// What is counted of pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count { Page, Pages }

/// How wide a table's columns are, in tenths of a millimetre, or nothing: as wide as their words need; `part`: in thousandths of
/// the width there is; how it stands, `Own` at the left; and how far in from the text's edge it begins there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spread { pub columns: Vec<u16>, pub part: bool, pub align: Align, pub indent: i16 }
/// How wide a column may be, and how far in or out a table may begin.
pub const COLUMN: core::ops::RangeInclusive<u16> = 10..=10_000;
pub const PART: core::ops::RangeInclusive<u16> = 10..=1000;
pub const INDENT: core::ops::RangeInclusive<i16> = -2000..=2000;
/// The most columns of which widths are kept.
pub const COLUMNS: usize = 1000;
impl Spread {
    /// The same in the one form it has; none if a document has no such.
    pub fn sound(mut self) -> Option<Spread> {
        if !matches!(self.align, Align::Centre | Align::Right) { self.align = Align::Own; } else { self.indent = 0; }
        self.part &= !self.columns.is_empty();
        let wide = if self.part { PART } else { COLUMN };
        (self.columns.len() <= COLUMNS && self.columns.iter().all(|own| wide.contains(own)) && INDENT.contains(&self.indent)).then_some(self)
    }
    /// Whether another is so within what files round.
    pub fn near(&self, other: &Spread) -> bool {
        (self.part, self.align, self.columns.len()) == (other.part, other.align, other.columns.len()) && self.indent.abs_diff(other.indent) <= 1 && self.columns.iter().zip(&other.columns).all(|(a, b)| a.abs_diff(*b) <= 1)
    }
    /// Columns that share a width as these numbers do: what is rounded off one is given to the next.
    pub fn shares(columns: &[f32], whole: f32) -> Vec<u16> {
        let sum: f32 = columns.iter().sum();
        let (mut at, mut before) = (0.0, 0u32);
        columns.iter().map(|own| { at += own; let end = (at / sum.max(1e-6) * whole + 0.5) as u32; let wide = end.saturating_sub(before); before = end; wide.min(65_535) as u16 }).collect()
    }
    pub fn whole(&self) -> u32 { self.columns.iter().map(|&wide| u32::from(wide)).sum() }
}

/// Who changed something, and when, as `2026-12-26T10:00:00`, or nothing; `moved`: from here to another place, or from there.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hand { pub who: String, pub when: String, pub moved: bool }
/// Who put something in, and who took it out; at least one of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Change { pub came: Option<Hand>, pub gone: Option<Hand> }
impl Change { /** How many things were done: one, or both. */ pub fn count(&self) -> usize { usize::from(self.came.is_some()) + usize::from(self.gone.is_some()) } }

/// What somebody said: `when` as `2026-12-26T10:00:00`, or nothing; `words`: `\n` between their paragraphs. `name` and `file`: how the file it was read from calls it and has it, while nobody changed it.
#[derive(Clone, Debug, Default)]
pub struct Remark { pub who: String, pub when: String, pub words: String, pub name: String, pub file: String }
impl PartialEq for Remark { fn eq(&self, other: &Remark) -> bool { (&self.who, &self.when, &self.words) == (&other.who, &other.when, &other.words) } }
impl Eq for Remark {}
impl Remark { pub fn new(who: &str, when: &str, words: &str) -> Remark { Remark { who: who.into(), when: when.into(), words: words.into(), ..Remark::default() } } }

/// A comment with the answers to it; `done`: it is settled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment { pub said: Vec<Remark>, pub done: bool }

/// How something kept stands in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands { /** A field: its words are the text's. */ Words, /** A place, such as a bookmark's, with nothing to see. */ Mark, /** Beside the words: a shape, a comment. */ Object, /** Alone, between paragraphs: a table of contents, where a section begins. */ Block }

/// `what`: a word for it; `words`: those in it; `file`: how the file has it; `drawn`: what is drawn of it, if anything is.
#[derive(Clone, Debug)]
pub struct Kept { pub what: String, pub words: String, pub file: String, pub stands: Stands, pub drawn: Option<Rc<Figure>> }
/// What is drawn of it is told by what the file has.
impl PartialEq for Kept { fn eq(&self, other: &Self) -> bool { (&self.what, &self.words, &self.file, self.stands) == (&other.what, &other.words, &other.file, other.stands) } }
impl Eq for Kept {}

/// Text with its looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rich { pub text: String, pub runs: Vec<Run> }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Align { #[default] Own, Left, Centre, Right, Both }

/// An item of a list, with what is said of the whole list in each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item { pub list: Id, pub item: Id, /** The number of the list's first item; none: a list with bullets. */ pub from: Option<u32>, /** Its items stand apart. */ pub loose: bool, /** A box, ticked or not. */ pub ticked: Option<bool>, /** What they begin with, the same in all items: a `Thing::Signs`, or as usual. */ pub signs: Id }

/// A cell of a table; `down` and `across`: how many rows and columns it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell { pub table: Id, pub row: u32, pub column: u16, pub down: u16, pub across: u16, pub head: bool, pub align: Align, /** What its file says of its row and of itself: a `Thing::Style`. */ pub face: Id, /** How its table is spread out, the same in all cells: a `Thing::Spread`, or as its words need. */ pub spread: Id, /** How it looks: a `Thing::Walls`, or as usual. */ pub walls: Id }

/// A container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame { Quote(Id), Item(Item), Cell(Cell), Note(Id), /** A box beside the text, around all others (`boxes`). */ Box(Id), /** The head or the foot of pages, around all others. */ End(End) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind { #[default] Body, Title, Heading(u8), /** The title of a list of the headings down to this level, which stands below it (`contents`). */ Contents(u8), /** What is said of a picture or a table beside it (`series`). */ Caption, /** Lines as they are, `SOFT` between them. */ Code, Rule, /** A block of HTML, kept as it is. */ Html, /** What a file says of itself at its start, kept as it is. */ Matter, /** Something its file has between paragraphs, kept as it is: a `Thing::Kept` alone. */ Kept }

/// Where a paragraph was read: the block of the file, and which of the block's paragraphs it is. `next` is one more than that, so
/// that no origin takes no room of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin { block: u32, next: core::num::NonZeroU32 }
impl Origin {
    pub fn of(block: usize, nth: usize) -> Self { Self { block: block as u32, next: core::num::NonZeroU32::MIN.saturating_add(nth as u32) } }
    pub fn block(self) -> usize { self.block as usize }
    pub fn nth(self) -> usize { self.next.get() as usize - 1 }
}

/// Whether a page begins with a paragraph, and the paper from there on if that is another one (`sheets`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opens(Option<Box<Option<Paper>>>);
impl Opens {
    /// A page on the paper there is.
    pub fn page() -> Self { Self(Some(Box::new(None))) }
    pub fn on(&self) -> bool { self.0.is_some() }
    pub fn sheet(&self) -> Option<&Paper> { self.0.as_deref()?.as_ref() }
    /// What stands where another one stood too: a page begins there if one did, and a paper does not get lost.
    pub fn or(&self, other: &Self) -> Self { if self.sheet().is_some() || !other.on() { self.clone() } else { other.clone() } }
    /// Without its paper.
    pub fn bare(&self) -> Self { self.on().into() }
}
impl From<bool> for Opens { fn from(on: bool) -> Self { if on { Self::page() } else { Self::default() } } }
impl From<Paper> for Opens { fn from(paper: Paper) -> Self { Self(Some(Box::new(Some(paper)))) } }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    pub kind: Kind,
    pub rich: Rich,
    /// The containers it stands in, the outermost first.
    pub within: Vec<Frame>,
    pub align: Align,
    /// It begins a page, and which paper that is.
    pub page: Opens,
    /// What else it says of itself that its kind does not have so: `styles::allowed`.
    pub own: Says,
    /// Where its tabs lead to: `stops::takes`.
    pub stops: Stops,
    /// The lines around it and the ground behind it, a `Thing::Walls`; 0: it has none.
    pub walls: Id,
    /// What a program's text is said to be written in.
    pub info: Name,
    /// None once it was changed: it is then written anew.
    pub origin: Option<Origin>,
    /// The style its file gives it: a `Thing::Style`.
    pub face: Id,
    /// What was done to its end, a `Thing::Change`: without the end the next paragraph goes on in it.
    pub end: Id,
    /// What references call it, if some lead to it: `refers::sound`.
    pub name: Name,
}

/// A name that few have: a paragraph without one is hardly larger for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Name(Option<Box<String>>);
impl Name {
    pub fn clear(&mut self) { self.0 = None; }
    pub fn text(&self) -> String { (**self).clone() }
}
impl core::ops::Deref for Name { type Target = String; fn deref(&self) -> &String { static NONE: String = String::new(); self.0.as_deref().unwrap_or(&NONE) } }
impl From<String> for Name { fn from(name: String) -> Self { Self((!name.is_empty()).then(|| Box::new(name))) } }

/// A name for links written once in the file: `[name]: to "title"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition { pub name: String, pub to: String, pub title: String, /** The lines of the file it stands in. */ pub bytes: Range<usize> }

/// A block of the file: its bytes, and the paragraphs it was read as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block { pub bytes: Range<usize>, /** With the empty lines and the definitions after it. */ pub whole: Range<usize>, pub paragraphs: usize, /** The character a list's items begin with. */ pub bullet: u8, /** What was done to its last words goes on after it. */ pub along: bool, /** Its last list goes on in the next one. */ pub joined: bool }

/// What a document's file is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format { #[default] Markdown, /** OpenDocument text, `.odt`. */ Odt, /** Office Open XML, `.docx`. */ Docx }

/// What something has not that something else has: what, and how much of it.
pub type Left = Vec<(String, usize)>;
pub fn leave(left: &mut Left, what: &str) { match left.iter_mut().find(|(other, _)| other == what) { Some((_, count)) => *count += 1, None => left.push((what.into(), 1)) } }

/// What a mark of a comment is: where its words begin, where they end, or where it stands without any, or beside their end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn { Begins, Ends, Stands }
/// A mark of a comment in the file: the paragraph and the place it was at, whose remark's it is, and its look with the `Thing::Kept` it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marked { pub origin: Origin, pub at: usize, pub comment: Id, pub name: String, pub turn: Turn, pub look: Look }

/// The file a document was read from, for what of it stays as it was. In an archive `text` is the document in it, or several, one after another.
#[derive(Clone, Debug, Default)]
pub struct Source { pub format: Format, /** It is a web page, which stays as it is: what is made of it gets a file of its own. */ pub page: bool, /** The file says itself what stands in the margins of its pages: no number is put there that it has not. */ pub dressed: bool, /** The file asks for changes to be recorded. */ pub recording: bool, /** The sheet it is for, by the file: that of its first part. */ pub paper: Paper, /** The papers of the parts that the sections of a `.docx` file are in: as the file has them, and as the document does. */ pub sections: Vec<[Paper; 2]>, /** What the sections of a `.docx` file say of heads and feet. */ pub headed: crate::ends::Headed, /** Those that things of the file are on, if it is not the first. */ pub papers: BTreeMap<u64, Paper>, /** The papers of its parts, but for the first. */ pub parts: Vec<Paper>, /** How far a head and a foot of its pages are from the text at the least, in tenths of a millimetre, where they are higher than their room. */ pub apart: [u16; 2], /** How its kinds of paragraphs look, by the file. */ pub styles: Styles, /** The styles of the kinds there, by their names, if it is an office file. */ /** What its headings were, for its lists of contents. */ pub heads: crate::contents::Sums, /** The lists its headings are of, if it is a `.docx` file. */ pub places: crate::headings::Places, pub named: [String; SORTS.len()], /** The archive. */ pub package: Vec<u8>, /** The pictures of files that were made of the document since. */ pub album: crate::pictures::Album, /** Where its addresses lead from. */ pub home: crate::elsewhere::Home, /** What the file has beside its text. */ pub beside: Left, /** Parts of `text` that are no blocks: those before all of them in an `.odt` file; in a `.docx` file what stands before and after the text, and the footnotes and the endnotes, which are parts of their own there. */ pub ahead: Vec<Range<usize>>, /** What a block has that would be lost if it was written anew. */ pub fragile: Vec<(usize, String)>, pub text: String, /** It said it was of our own format. */ pub own: bool, pub blocks: Vec<Block>, pub definitions: Vec<Definition>, /** The marks of its comments, in its order. */ pub marks: Vec<Marked>, /** Where the words of each comment began and ended when it was read. */ pub stood: BTreeMap<Id, [(Origin, usize); 2]> }

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub paragraphs: Vec<Paragraph>,
    pub things: Vec<Thing>,
    /// The file is of `write`'s own format, with what Markdown has no words for.
    pub own: bool,
    /// What is done to it is recorded as changes.
    pub recording: bool,
    pub paper: Paper,
    pub styles: Styles,
    pub source: Source,
    /// The last number given to a container.
    pub last: Id,
    /// What the file says of a list or a table itself, by its number.
    pub containers: BTreeMap<Id, String>,
    /// How the file has a picture or a note, by the number of the thing.
    pub originals: BTreeMap<Id, String>,
    /// The comments, by numbers of the same row as the containers'. One that no text has any more stays, for the steps back.
    pub comments: BTreeMap<Id, Comment>,
}

impl Look {
    /// Whether it is that of plain text, whatever style the file gives it and whatever is said of it.
    pub fn plain(&self) -> bool { Look { face: 0, said: 0, change: 0, ..*self } == Look::default() }
    /// One with nothing but what the text has of its place: its link, the object it is, what is said of it and what was done to it.
    pub fn bare(&self) -> Look { Look { link: self.link, object: self.object, said: self.said, change: self.change, ..Look::default() } }
}

impl Rich {
    pub fn plain(text: &str) -> Self { let mut rich = Self::default(); rich.push(text, Look::default()); rich }

    pub fn push(&mut self, text: &str, look: Look) {
        if text.is_empty() { return; }
        self.text.push_str(text);
        match self.runs.last_mut() { Some(run) if run.look == look => run.len += text.len() as u32, _ => self.runs.push(Run { len: text.len() as u32, look }) }
    }

    /// The runs with the bytes each takes.
    pub fn spans(&self) -> impl Iterator<Item = (Range<usize>, Look)> + '_ {
        let mut at = 0;
        self.runs.iter().map(move |run| { let from = at; at += run.len as usize; (from..at, run.look) })
    }

    /// The look of the character that begins at `at`.
    pub fn look(&self, at: usize) -> Look { self.spans().find(|(range, _)| range.contains(&at)).map_or(Look::default(), |(_, look)| look) }

    /// A stretch of it.
    pub fn part(&self, range: Range<usize>) -> Rich {
        let mut part = Rich::default();
        for (of, look) in self.spans() {
            let (from, to) = (of.start.max(range.start), of.end.min(range.end));
            if from < to { part.push(&self.text[from..to], look); }
        }
        part
    }

    pub fn append(&mut self, other: &Rich) { for (range, look) in other.spans() { self.push(&other.text[range], look); } }

    /// A stretch of it replaced by another text.
    pub fn replace(&mut self, range: Range<usize>, by: &Rich) {
        let mut whole = self.part(0..range.start);
        whole.append(by);
        whole.append(&self.part(range.end..self.text.len()));
        *self = whole;
    }

    /// The look of a stretch changed; an object stays one.
    pub fn dress(&mut self, range: Range<usize>, change: impl Fn(&mut Look)) {
        let mut whole = Rich::default();
        for (of, look) in self.spans() {
            let (from, to) = (of.start.max(range.start).min(of.end), of.end.min(range.end).max(of.start));
            if from >= to { whole.push(&self.text[of], look); continue; }
            let mut other = look;
            change(&mut other);
            whole.push(&self.text[of.start..from], look);
            whole.push(&self.text[from..to], other);
            whole.push(&self.text[to..of.end], look);
        }
        *self = whole;
    }
}

impl Frame {
    /// Whether two paragraphs with these stand in one container.
    pub fn joins(&self, other: &Frame) -> bool {
        match (self, other) {
            (Frame::Quote(a), Frame::Quote(b)) | (Frame::Note(a), Frame::Note(b)) | (Frame::Box(a), Frame::Box(b)) => a == b,
            (Frame::End(a), Frame::End(b)) => a == b,
            (Frame::Item(a), Frame::Item(b)) => a.item == b.item,
            (Frame::Cell(a), Frame::Cell(b)) => (a.table, a.row, a.column) == (b.table, b.row, b.column),
            _ => false,
        }
    }

    /// Words within do not go over into those around.
    pub fn cages(&self) -> bool { matches!(self, Frame::Cell(_) | Frame::Note(_) | Frame::Box(_) | Frame::End(_)) }
    /// The sign that calls what stands in it: a note's, or a box's.
    pub fn called(&self) -> Option<Id> { match self { Frame::Note(id) | Frame::Box(id) => Some(*id), _ => None } }

    /// Whether they stand in one list or table, or one container of the others.
    pub fn akin(&self, other: &Frame) -> bool {
        match (self, other) { (Frame::Item(a), Frame::Item(b)) => a.list == b.list, (Frame::Cell(a), Frame::Cell(b)) => a.table == b.table, _ => self.joins(other) }
    }
}

impl Thing { /** It calls words that stand elsewhere: a note, or a box. */ pub fn calls(&self) -> bool { matches!(self, Thing::Note(_) | Thing::Box(_)) } }

/// How many of the outermost containers two paragraphs share.
pub fn shared(a: &[Frame], b: &[Frame]) -> usize { a.iter().zip(b).take_while(|(a, b)| a.joins(b)).count() }

/// What a tag of HTML does to the words after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does { /** Ends the line. */ Break, /** Gives them a look. */ Begins(Marks), Ends(Marks) }

/// What a tag does, if it is one of those that a page shows.
pub fn does(tag: &str) -> Option<Does> {
    let inside = tag.strip_prefix('<')?.strip_suffix('>')?;
    let (ends, inside) = inside.strip_prefix('/').map_or((false, inside), |inside| (true, inside));
    let name = inside.trim_end_matches('/').split_ascii_whitespace().next()?.to_ascii_lowercase();
    let mark = match name.as_str() { "br" => return Some(Does::Break), "b" | "strong" => STRONG, "i" | "em" | "cite" | "var" => EMPHASIS, "u" | "ins" => UNDERLINE, "s" | "del" | "strike" => STRUCK, "sup" => RAISED, "sub" => LOWERED, "code" | "kbd" | "samp" | "tt" => CODE, _ => return None };
    Some(if ends { Does::Ends(mark) } else { Does::Begins(mark) })
}

/// The name that a link to a heading gives it: its words in small letters, with `-` between them.
pub fn slug(words: &str) -> String { words.trim().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).map(|c| if c == ' ' { '-' } else { c }).collect() }

impl Paragraph {
    pub fn body(text: &str) -> Self { Self { rich: Rich::plain(text), ..Self::default() } }
    /// Whether its text is lines as they are, without looks.
    pub fn raw(&self) -> bool { matches!(self.kind, Kind::Code | Kind::Html | Kind::Matter) }
    pub fn text(&self) -> &str { &self.rich.text }
}

impl Document {
    /// A number no container has yet.
    pub fn number(&mut self) -> Id { self.last += 1; self.last }

    /// A thing kept, and its number.
    pub fn thing(&mut self, thing: Thing) -> Id { self.things.push(thing); self.things.len() as Id }
    pub fn get(&self, id: Id) -> Option<&Thing> { (id as usize).checked_sub(1).and_then(|at| self.things.get(at)) }

    /// What a paragraph is if it is no text of its own but one thing the file has.
    pub fn alone(&self, paragraph: &Paragraph) -> Option<&Kept> {
        match self.get(paragraph.rich.look(0).object) { Some(Thing::Kept(kept)) if paragraph.kind == Kind::Kept => Some(kept), _ => None }
    }
    /// What was done to words with this number.
    pub fn change(&self, id: Id) -> Option<&Change> { match self.get(id) { Some(Thing::Change(change)) if id != 0 => Some(change), _ => None } }
    /// How a table is spread out whose cells have this number.
    pub fn spread(&self, id: Id) -> Option<&Spread> { match self.get(id) { Some(Thing::Spread(spread)) if id != 0 => Some(spread), _ => None } }
    /// How a cell looks that has this number.
    /// What is said of the lines around a paragraph and of what is behind it.
    /// What is drawn of something kept.
    pub fn figure(&self, id: Id) -> Option<&Rc<Figure>> { if let Some(Thing::Kept(kept)) = self.get(id) { kept.drawn.as_ref() } else { None } }
    pub fn said_box(&self, paragraph: &Paragraph) -> crate::walls::Told { crate::walls::Told::between(&crate::walls::PLAIN, &self.boxed(if crate::walls::takes(paragraph) { paragraph.walls } else { 0 })) }
    /// The lines around a paragraph, and what is behind it.
    pub fn boxed(&self, id: Id) -> crate::walls::Walls { if id == 0 { crate::walls::PLAIN } else { self.walls(id) } }
    pub fn walls(&self, id: Id) -> crate::walls::Walls { match self.get(id) { Some(Thing::Walls(walls)) if id != 0 => *walls, _ => crate::walls::Walls::default() } }
    /// The number for a table that is spread out so.
    pub fn spreads(&mut self, spread: Spread) -> Id {
        if spread == Spread::default() { return 0; }
        let thing = Thing::Spread(spread);
        match self.things.last() { Some(last) if *last == thing => self.things.len() as Id, _ => self.thing(thing) }
    }
    /// Whether they were taken out.
    pub fn gone(&self, id: Id) -> bool { id != 0 && self.change(id).is_some_and(|change| change.gone.is_some()) }
    /// Whether nothing is left of a paragraph without what only its own file can say.
    pub fn unsaid(&self, paragraph: &Paragraph) -> bool {
        paragraph.within.is_empty() && !paragraph.rich.runs.is_empty() && paragraph.rich.runs.iter().all(|run| matches!(self.get(run.look.object), Some(Thing::Kept(kept)) if kept.stands != Stands::Words || kept.words.is_empty()))
    }
    /// The same without the marks of places and changes, of which a file has one each, and without what is said of it.
    pub fn unmarked(mut self) -> Document {
        self.comments.clear();
        let things = &self.things;
        let mark = |id: Id| matches!((id as usize).checked_sub(1).and_then(|at| things.get(at)), Some(Thing::Kept(kept)) if kept.stands == Stands::Mark);
        for paragraph in &mut self.paragraphs {
            if !paragraph.rich.runs.iter().any(|run| mark(run.look.object)) { continue; }
            let mut rich = Rich::default();
            for (range, look) in paragraph.rich.spans() { if !mark(look.object) { rich.push(&paragraph.rich.text[range], look); } }
            paragraph.rich = rich;
        }
        self
    }

    /// The same without what only its own file can say: styles, and things kept as they are; the words of a field stay.
    /// `kept`: only the styles go.
    pub fn loosened(mut self, kept: bool) -> Document {
        let gone = |things: &[Thing], id: Id| !kept && matches!((id as usize).checked_sub(1).and_then(|at| things.get(at)), Some(Thing::Kept(_)));
        let mut paragraphs = Vec::with_capacity(self.paragraphs.len());
        for mut paragraph in core::mem::take(&mut self.paragraphs) {
            paragraph.face = 0;
            let alone = !kept && self.unsaid(&paragraph);
            if !kept && paragraph.kind == Kind::Kept { paragraph.kind = Kind::Body; }
            for frame in &mut paragraph.within { if let Frame::Cell(cell) = frame { cell.face = 0; } }
            if paragraph.rich.runs.iter().any(|run| run.look.face != 0 || gone(&self.things, run.look.object)) {
                let mut rich = Rich::default();
                for (range, look) in paragraph.rich.spans() {
                    let look = Look { face: 0, ..look };
                    match self.get(look.object) {
                        Some(Thing::Kept(kept)) if gone(&self.things, look.object) => if kept.stands == Stands::Words { rich.push(&kept.words, Look { object: 0, ..look }); },
                        _ => rich.push(&paragraph.rich.text[range], look),
                    }
                }
                (paragraph.rich, paragraph.origin) = (rich, None);
            }
            // What stood alone leaves no empty paragraph.
            if !alone { paragraphs.push(paragraph); }
        }
        Document { paragraphs, containers: BTreeMap::new(), originals: BTreeMap::new(), ..self }
    }

    /// The paragraphs that stand together at the top: those of one outermost container, or one alone.
    pub fn group(&self, first: usize) -> Range<usize> {
        let Some(frame) = self.paragraphs[first].within.first() else { return first..first + 1 };
        let more = self.paragraphs[first + 1..].iter().take_while(|p| p.within.first().is_some_and(|other| other.akin(frame))).count();
        first..first + 1 + more
    }

    /// Whether another has the same paragraphs, whatever its numbers are.
    pub fn same(&self, other: &Document) -> bool { self.differs(other).is_none() }

    /// The first paragraph another document has otherwise.
    pub fn differs(&self, other: &Document) -> Option<usize> {
        let mut pairs = Pairs::of(self, other);
        let count = self.paragraphs.len().max(other.paragraphs.len());
        (0..count).find(|&at| match (self.paragraphs.get(at), other.paragraphs.get(at)) { (Some(a), Some(b)) => !self.alike(a, other, b, &mut pairs), _ => true })
    }

    /// All paragraphs another document has otherwise; if it has not as many, only the first.
    pub fn unlike(&self, other: &Document) -> Vec<usize> {
        if self.paragraphs.len() != other.paragraphs.len() { return self.differs(other).into_iter().collect(); }
        let mut pairs = Pairs::of(self, other);
        self.paragraphs.iter().zip(&other.paragraphs).enumerate().filter(|(_, (a, b))| !self.alike(a, other, b, &mut pairs)).map(|(at, _)| at).collect()
    }

    fn alike(&self, a: &Paragraph, other: &Document, b: &Paragraph, pairs: &mut Pairs) -> bool {
        let frames = a.within.len() == b.within.len() && a.within.iter().zip(&b.within).all(|(a, b)| match (*a, *b) {
            (Frame::Quote(a), Frame::Quote(b)) => pairs.met(a, b),
            (Frame::Note(a), Frame::Note(b)) | (Frame::Box(a), Frame::Box(b)) => self.get(a) == other.get(b),
            (Frame::End(a), Frame::End(b)) => a == b,
            (Frame::Item(a), Frame::Item(b)) => pairs.met(a.list, b.list) && pairs.met(a.item, b.item) && (a.from, a.loose, a.ticked) == (b.from, b.loose, b.ticked) && (a.signs == 0 && b.signs == 0 || self.signs(a.signs) == other.signs(b.signs)),
            (Frame::Cell(a), Frame::Cell(b)) => pairs.met(a.table, b.table) && Cell { table: 0, face: 0, spread: 0, walls: 0, align: Align::Own, ..a } == Cell { table: 0, face: 0, spread: 0, walls: 0, align: Align::Own, ..b } && (a.walls == 0 && b.walls == 0 || self.walls(a.walls) == other.walls(b.walls)) && (a.spread == 0 && b.spread == 0 || self.spread(a.spread).unwrap_or(&Spread::default()).near(other.spread(b.spread).unwrap_or(&Spread::default()))),
            _ => false,
        });
        // Whether a kind's words are bold and the like counts if one of the two says that its own are not.
        let whole = a.own.lacks() != b.own.lacks();
        frames && (a.end == 0 && b.end == 0 || self.change(a.end) == other.change(b.end)) && (a.kind, &a.info, &a.rich.text, &a.name) == (b.kind, &b.info, &b.rich.text, &b.name) && (a.page == b.page && a.own.page == b.own.page || usual::begins(&self.styles, a) == usual::begins(&other.styles, b)) && usual::side(&self.styles, a) == usual::side(&other.styles, b) && (a.own == b.own || usual::said(&self.styles, a) == usual::said(&other.styles, b)) && stops::alike(a, b) && (a.walls == 0 && b.walls == 0 || self.boxed(a.walls) == other.boxed(b.walls))
            && self.dressed(a, whole).eq(other.dressed(b, whole)) && self.said_alike(&a.rich, other, &b.rich, pairs)
    }

    /// Whether two texts have the same comments at the same places.
    fn said_alike(&self, a: &Rich, other: &Document, b: &Rich, pairs: &mut Pairs) -> bool {
        if a.runs.iter().chain(&b.runs).all(|run| run.look.said == 0) { return true; }
        let (mine, theirs) = (self.said_in(a, &pairs.ranks[0]), other.said_in(b, &pairs.ranks[1]));
        mine.len() == theirs.len() && mine.iter().zip(&theirs).all(|((to, mine), (end, theirs))| to == end && mine.len() == theirs.len()
            && mine.iter().zip(theirs).all(|(a, b)| pairs.met(*a, *b) && self.comments.get(a) == other.comments.get(b)))
    }
    // The comments of each stretch of a text that has the same ones, with where it ends; those that begin first come first.
    fn said_in(&self, rich: &Rich, ranks: &BTreeMap<Id, usize>) -> Vec<(usize, Vec<Id>)> {
        let mut all: Vec<(usize, Vec<Id>)> = Vec::new();
        for (range, look) in rich.spans() {
            let mut said: Vec<Id> = self.said(look.said).iter().copied().filter(|id| self.comments.contains_key(id)).collect();
            said.sort_by_key(|id| ranks.get(id).copied());
            match all.last_mut() { Some(last) if last.1 == said => last.0 = range.end, _ => all.push((range.end, said)) }
        }
        all
    }
    /// The comments that a look's `said` stands for.
    pub fn said(&self, id: Id) -> &[Id] { match self.get(id) { Some(Thing::Said(said)) => said, _ => &[] } }

    /// A paragraph's looks with the things themselves; what is not seen on a space is left out, and what the paragraph's kind has
    /// anyway. `whole`: with the marks that its kind gives.
    fn dressed<'a>(&'a self, paragraph: &'a Paragraph, whole: bool) -> impl Iterator<Item = (char, Look, [Option<&'a Thing>; 3])> + 'a {
        let (rich, usual) = (&paragraph.rich, usual::Usual::of(&self.styles, paragraph));
        rich.spans().flat_map(move |(range, look)| {
            let mut look = usual.beside(look);
            if whole && look.object == 0 { look.marks = cased(look.marks | usual.marks); }
            let things = [self.get(look.link), self.get(look.object).map(spotless), self.get(look.change)];
            rich.text[range].chars().map(move |c| {
                let unseen = if c.is_whitespace() && look.marks & CODE == 0 { STRONG | EMPHASIS | CAPITALS | SMALL } else { 0 };
                (c, Look { marks: look.marks & !unseen, link: 0, object: 0, face: 0, said: 0, change: 0, ..look }, things)
            })
        })
    }
}

/// Which comment a place is of is told by what is said there.
fn spotless(thing: &Thing) -> &Thing { const NONE: &Thing = &Thing::Spot(0); if let Thing::Spot(_) = thing { NONE } else { thing } }

/// Numbers of one document met in another; `ranks`: of the comments of each, by where they stand.
#[derive(Default)]
struct Pairs { there: BTreeMap<Id, Id>, here: BTreeMap<Id, Id>, ranks: [BTreeMap<Id, usize>; 2] }

impl Pairs {
    fn of(a: &Document, b: &Document) -> Pairs { let ranks = |of: &Document| crate::comments::standing(of).into_iter().enumerate().map(|(nth, (id, _))| (id, nth)).collect(); Pairs { ranks: [ranks(a), ranks(b)], ..Pairs::default() } }
    fn met(&mut self, a: Id, b: Id) -> bool { *self.there.entry(a).or_insert(b) == b && *self.here.entry(b).or_insert(a) == a }
}
