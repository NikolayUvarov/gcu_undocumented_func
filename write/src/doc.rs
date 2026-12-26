//! A document as `write` holds it (258-APP-0338): paragraphs in a row, each with the containers it stands in and its text in
//! runs of one look. Whatever a change does is a stretch of paragraphs replaced by another, so that undo needs nothing else.
//! No system calls: tested on the host by tests/write_host.rs.
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// The number of a container or of a thing; 0 is none.
pub type Id = u32;

pub const STRONG: u8 = 1;
pub const EMPHASIS: u8 = 2;
pub const CODE: u8 = 4;
pub const STRUCK: u8 = 8;
pub const UNDERLINE: u8 = 16;
pub const RAISED: u8 = 32;
pub const LOWERED: u8 = 64;

/// A line's end in the file that is no more than a space to the reader.
pub const SOFT: char = '\n';
/// A line ended by the writer within a paragraph.
pub const HARD: char = '\u{2028}';
/// The character an object stands at.
pub const OBJECT: char = '\u{FFFC}';

/// How a stretch of text looks, and what it belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look { pub marks: u8, pub colour: Option<[u8; 3]>, pub behind: Option<[u8; 3]>, /** The thing that is its link. */ pub link: Id, /** The thing an `OBJECT` is. */ pub object: Id, /** The styles its file gives it: a `Thing::Style`. */ pub face: Id }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run { pub len: usize, pub look: Look }

/// What a text points to: a link, or an object in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thing {
    Link { to: String, title: String },
    /** `width`: hundredths of the text's width; 0: its own. */ Image { from: String, words: String, title: String, width: u8 },
    /** A footnote by its name: its paragraphs stand in `Frame::Note` of the same number. */ Note(String),
    /** A tag of HTML, kept as it is. */ Tag(String),
    /** Styles of the file by their names there, the outermost first: what of a look has no place here. */ Style(String),
    /** What the file has and a document here has not, kept as it is. */ Kept(Kept),
}

/// How something kept stands in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands { /** A field: its words are the text's. */ Words, /** A place, such as a bookmark's, with nothing to see. */ Mark, /** Beside the words: a shape, a comment. */ Object, /** Alone, between paragraphs: a table of contents, where a section begins. */ Block }

/// `what`: a word for it; `words`: those in it; `file`: how the file has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept { pub what: String, pub words: String, pub file: String, pub stands: Stands }

/// Text with its looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rich { pub text: String, pub runs: Vec<Run> }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align { #[default] Own, Left, Centre, Right, Both }

/// An item of a list, with what is said of the whole list in each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item { pub list: Id, pub item: Id, /** The number of the list's first item; none: a list with bullets. */ pub from: Option<u32>, /** Its items stand apart. */ pub loose: bool, /** A box, ticked or not. */ pub ticked: Option<bool> }

/// A cell of a table; `down` and `across`: how many rows and columns it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell { pub table: Id, pub row: u32, pub column: u16, pub down: u16, pub across: u16, pub head: bool, pub align: Align, /** What its file says of its row and of itself: a `Thing::Style`. */ pub face: Id }

/// A container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame { Quote(Id), Item(Item), Cell(Cell), Note(Id) }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { #[default] Body, Title, Heading(u8), /** Lines as they are, `SOFT` between them. */ Code, Rule, /** A block of HTML, kept as it is. */ Html, /** What a file says of itself at its start, kept as it is. */ Matter, /** Something its file has between paragraphs, kept as it is: a `Thing::Kept` alone. */ Kept }

/// Where a paragraph was read: the block of the file, and which of the block's paragraphs it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin { pub block: usize, pub nth: usize }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    pub kind: Kind,
    pub rich: Rich,
    /// The containers it stands in, the outermost first.
    pub within: Vec<Frame>,
    pub align: Align,
    /// It begins a page.
    pub page: bool,
    /// What a program's text is said to be written in.
    pub info: String,
    /// None once it was changed: it is then written anew.
    pub origin: Option<Origin>,
    /// The style its file gives it: a `Thing::Style`.
    pub face: Id,
}

/// A name for links written once in the file: `[name]: to "title"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition { pub name: String, pub to: String, pub title: String, /** The lines of the file it stands in. */ pub bytes: Range<usize> }

/// A block of the file: its bytes, and the paragraphs it was read as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block { pub bytes: Range<usize>, /** With the empty lines and the definitions after it. */ pub whole: Range<usize>, pub paragraphs: usize, /** The character a list's items begin with. */ pub bullet: u8 }

/// What a document's file is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format { #[default] Markdown, /** OpenDocument text, `.odt`. */ Odt, /** Office Open XML, `.docx`. */ Docx }

/// What something has not that something else has: what, and how much of it.
pub type Left = Vec<(String, usize)>;
pub fn leave(left: &mut Left, what: &str) { match left.iter_mut().find(|(other, _)| other == what) { Some((_, count)) => *count += 1, None => left.push((what.into(), 1)) } }

/// The file a document was read from, for what of it stays as it was. In an archive `text` is the document in it, or several, one after another.
#[derive(Clone, Debug, Default)]
pub struct Source { pub format: Format, /** The archive. */ pub package: Vec<u8>, /** What the file has beside its text. */ pub beside: Left, /** Parts of `text` that are no blocks: those before all of them in an `.odt` file; in a `.docx` file what stands before and after the text, and the footnotes and the endnotes, which are parts of their own there. */ pub ahead: Vec<Range<usize>>, /** What a block has that would be lost if it was written anew. */ pub fragile: Vec<(usize, String)>, pub text: String, /** It said it was of our own format. */ pub own: bool, pub blocks: Vec<Block>, pub definitions: Vec<Definition> }

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub paragraphs: Vec<Paragraph>,
    pub things: Vec<Thing>,
    /// The file is of `write`'s own format, with what Markdown has no words for.
    pub own: bool,
    pub source: Source,
    /// The last number given to a container.
    pub last: Id,
    /// What the file says of a list or a table itself, by its number.
    pub containers: BTreeMap<Id, String>,
    /// How the file has a picture or a note, by the number of the thing.
    pub originals: BTreeMap<Id, String>,
}

impl Look {
    /// Whether it is that of plain text, whatever style the file gives it.
    pub fn plain(&self) -> bool { Look { face: 0, ..*self } == Look::default() }
}

impl Rich {
    pub fn plain(text: &str) -> Self { let mut rich = Self::default(); rich.push(text, Look::default()); rich }

    pub fn push(&mut self, text: &str, look: Look) {
        if text.is_empty() { return; }
        self.text.push_str(text);
        match self.runs.last_mut() { Some(run) if run.look == look => run.len += text.len(), _ => self.runs.push(Run { len: text.len(), look }) }
    }

    /// The runs with the bytes each takes.
    pub fn spans(&self) -> impl Iterator<Item = (Range<usize>, Look)> + '_ {
        let mut at = 0;
        self.runs.iter().map(move |run| { let from = at; at += run.len; (from..at, run.look) })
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
            (Frame::Quote(a), Frame::Quote(b)) | (Frame::Note(a), Frame::Note(b)) => a == b,
            (Frame::Item(a), Frame::Item(b)) => a.item == b.item,
            (Frame::Cell(a), Frame::Cell(b)) => (a.table, a.row, a.column) == (b.table, b.row, b.column),
            _ => false,
        }
    }

    /// Whether they stand in one list or table, or one container of the others.
    pub fn akin(&self, other: &Frame) -> bool {
        match (self, other) { (Frame::Item(a), Frame::Item(b)) => a.list == b.list, (Frame::Cell(a), Frame::Cell(b)) => a.table == b.table, _ => self.joins(other) }
    }
}

/// How many of the outermost containers two paragraphs share.
pub fn shared(a: &[Frame], b: &[Frame]) -> usize { a.iter().zip(b).take_while(|(a, b)| a.joins(b)).count() }

/// What a tag of HTML does to the words after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does { /** Ends the line. */ Break, /** Gives them a look. */ Begins(u8), Ends(u8) }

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
    /// Whether nothing is left of a paragraph without what only its own file can say.
    pub fn unsaid(&self, paragraph: &Paragraph) -> bool {
        paragraph.within.is_empty() && !paragraph.rich.runs.is_empty() && paragraph.rich.runs.iter().all(|run| matches!(self.get(run.look.object), Some(Thing::Kept(kept)) if kept.stands != Stands::Words || kept.words.is_empty()))
    }
    /// The same without the marks of places and changes, of which a file has one each.
    pub fn unmarked(mut self) -> Document {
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
        let mut pairs = Pairs::default();
        let count = self.paragraphs.len().max(other.paragraphs.len());
        (0..count).find(|&at| match (self.paragraphs.get(at), other.paragraphs.get(at)) { (Some(a), Some(b)) => !self.alike(a, other, b, &mut pairs), _ => true })
    }

    /// All paragraphs another document has otherwise; if it has not as many, only the first.
    pub fn unlike(&self, other: &Document) -> Vec<usize> {
        if self.paragraphs.len() != other.paragraphs.len() { return self.differs(other).into_iter().collect(); }
        let mut pairs = Pairs::default();
        self.paragraphs.iter().zip(&other.paragraphs).enumerate().filter(|(_, (a, b))| !self.alike(a, other, b, &mut pairs)).map(|(at, _)| at).collect()
    }

    fn alike(&self, a: &Paragraph, other: &Document, b: &Paragraph, pairs: &mut Pairs) -> bool {
        let frames = a.within.len() == b.within.len() && a.within.iter().zip(&b.within).all(|(a, b)| match (*a, *b) {
            (Frame::Quote(a), Frame::Quote(b)) => pairs.met(a, b),
            (Frame::Note(a), Frame::Note(b)) => self.get(a) == other.get(b),
            (Frame::Item(a), Frame::Item(b)) => pairs.met(a.list, b.list) && pairs.met(a.item, b.item) && (a.from, a.loose, a.ticked) == (b.from, b.loose, b.ticked),
            (Frame::Cell(a), Frame::Cell(b)) => pairs.met(a.table, b.table) && Cell { table: 0, face: 0, ..a } == Cell { table: 0, face: 0, ..b },
            _ => false,
        });
        frames && (a.kind, a.align, a.page, &a.info, &a.rich.text) == (b.kind, b.align, b.page, &b.info, &b.rich.text) && self.dressed(&a.rich).eq(other.dressed(&b.rich))
    }

    /// A text's looks with the things themselves; what is not seen on a space is left out.
    fn dressed<'a>(&'a self, rich: &'a Rich) -> impl Iterator<Item = (char, Look, Option<&'a Thing>, Option<&'a Thing>)> + 'a {
        rich.spans().flat_map(move |(range, look)| {
            let (link, object) = (self.get(look.link), self.get(look.object));
            rich.text[range].chars().map(move |c| {
                let unseen = if c.is_whitespace() && look.marks & CODE == 0 { STRONG | EMPHASIS } else { 0 };
                (c, Look { marks: look.marks & !unseen, link: 0, object: 0, face: 0, ..look }, link, object)
            })
        })
    }
}

/// Numbers of one document met in another.
#[derive(Default)]
struct Pairs { there: BTreeMap<Id, Id>, here: BTreeMap<Id, Id> }

impl Pairs {
    fn met(&mut self, a: Id, b: Id) -> bool { *self.there.entry(a).or_insert(b) == b && *self.here.entry(b).or_insert(a) == a }
}
