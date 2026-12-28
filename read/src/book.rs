//! What a book is to the reader, whatever its format (266): chapters, each of blocks of text, and places in them. A
//! format's adapter gets the file's bytes and gives these. No system calls: tested on the host by tests/read_host.rs.
use crate::charset::Charset;
use alloc::string::String;
use alloc::vec::Vec;

/// A place: a chapter and a character of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place { pub chapter: usize, pub at: usize }

/// What a block is, which says how it is set on the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look { #[default] Text, Title, Subtitle, Verse, /** Whose the words above are. */ Author, /** What stands in a picture's place. */ Picture }

/// Where the lines of a text stand, if not as its look has them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align { #[default] Own, Middle, Right }

/// How some of a block's characters are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone { Strong, Emphasis, Code, Struck, /** A family of the book's own fonts, by the number of its name. */ Family(u32), /** What `Book::follow` is asked for. */ Link(usize) }

/// What a font a book brings is said to be: the number of its family's name, how bold it is (400: plain), and whether it is
/// slanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typeface { pub family: u32, pub weight: u16, pub slanted: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span { pub from: usize, pub to: usize, pub tone: Tone }

/// What a picture's own words follow in the text that stands in its place, and what ends them.
pub const PICTURE: &str = "[picture: ";
pub const PICTURE_END: char = ']';

/// A paragraph, or a line kept as it is in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub text: String,
    /// The character of the chapter its text begins at.
    pub at: usize,
    /// An empty line before it.
    pub gap: bool,
    /// Its first line is set in.
    pub indent: bool,
    /// Its spaces stay as they are, as in a table or a program.
    pub fixed: bool,
    pub look: Look,
    pub align: Align,
    /// Steps it is set in by, as a citation in a citation is.
    pub inset: usize,
    /// It stands at the right of the page, as an epigraph does.
    pub aside: bool,
    pub spans: Vec<Span>,
    /// The size of the picture that is all of it, in pixels: the one its first span is followed to.
    pub picture: Option<(usize, usize)>,
}

/// A line of the contents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry { pub title: String, pub depth: usize, pub place: Place }

/// What a link leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target { Place(Place), /** A note short enough to be shown over the page, and its place. */ Note(Vec<Block>, Place), /** Outside the book: nothing is opened there. */ Outside(String), Picture, Nowhere }

/// What the lines of a file are to the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines { /** A paragraph each. */ Paragraphs, /** Joined into paragraphs. */ Joined, /** Shown as they are. */ AsIs, /** Nothing: the format has paragraphs of its own. */ Nothing }

pub trait Book {
    fn chapters(&self) -> usize;
    /// A chapter's part of the whole, in bytes.
    fn weight(&self, chapter: usize) -> usize;
    /// Whether a chapter goes on where the one before ends, with no page begun for it.
    fn joined(&self, chapter: usize) -> bool;
    /// A chapter's blocks and its length in characters.
    fn chapter(&self, chapter: usize) -> (Vec<Block>, usize);
    fn charset(&self) -> Charset;
    fn lines(&self) -> Lines { Lines::Nothing }
    /// The same book in another encoding, or its lines another way; places in it may move.
    fn again(&mut self, charset: Option<Charset>, as_is: bool);
    /// Its title and author, if it says them.
    fn name(&self) -> String { String::new() }
    fn contents(&self) -> &[Entry] { &[] }
    /// Where an entry of the contents leads, looked for when it is gone to.
    fn entry(&self, nth: usize) -> Option<Place> { self.contents().get(nth).map(|entry| entry.place) }
    /// The part of the text a place is in, for the head of its page.
    fn part(&self, place: Place) -> String { self.contents().iter().take_while(|entry| entry.place <= place).last().map_or(String::new(), |entry| entry.title.clone()) }
    /// What a place is called in a list, `far` thousandths through the text.
    fn called(&self, _place: Place, far: usize) -> String { alloc::format!("{:>3}.{} %", far / 10, far % 10) }
    fn follow(&self, _link: usize) -> Target { Target::Nowhere }
    /// The file of the picture a link leads to, as it is in the book.
    fn picture(&self, _link: usize) -> Option<Vec<u8>> { None }
    /// The fonts the book brings (266-APP-0326), and the file of one of them, or why there is none.
    fn fonts(&self) -> &[Typeface] { &[] }
    fn font(&self, _nth: usize) -> Result<Vec<u8>, &'static str> { Err("is not there") }
    /// What the format is called, and what of the file could not be read as it.
    fn format(&self) -> &'static str { "TEXT" }
    fn damaged(&self) -> usize { 0 }
    /// What of the file is not shown as it is, in a line.
    fn remark(&self) -> &str { "" }
}

/// How far a place is in the book, in thousandths; `length`: of its chapter.
pub fn thousandths(book: &dyn Book, place: Place, length: usize) -> usize {
    let total: u64 = (0..book.chapters()).map(|c| book.weight(c) as u64).sum();
    let before: u64 = (0..place.chapter.min(book.chapters())).map(|c| book.weight(c) as u64).sum();
    let within = if length == 0 || place.chapter >= book.chapters() { 0 } else { book.weight(place.chapter) as u64 * place.at.min(length) as u64 / length as u64 };
    if total == 0 { 0 } else { ((before + within) * 1000 / total) as usize }
}

/// The place `thousandths` of the way through; `length` gives a chapter's length.
pub fn at_thousandths(book: &dyn Book, thousandths: usize, length: impl FnOnce(usize) -> usize) -> Place {
    let total: u64 = (0..book.chapters()).map(|c| book.weight(c) as u64).sum();
    let mut left = total * thousandths.min(1000) as u64 / 1000;
    for chapter in 0..book.chapters() {
        let weight = book.weight(chapter) as u64;
        if left < weight || chapter + 1 == book.chapters() { return Place { chapter, at: (length(chapter) as u64 * left / weight.max(1)) as usize }; }
        left -= weight;
    }
    Place::default()
}
