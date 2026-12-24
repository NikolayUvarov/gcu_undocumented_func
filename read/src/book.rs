//! What a book is to the reader, whatever its format (266): chapters, each of blocks of text, and places in them. A
//! format's adapter gets the file's bytes and gives these. No system calls: tested on the host by tests/read_host.rs.
use alloc::string::String;
use alloc::vec::Vec;

/// A place: a chapter and a character of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place { pub chapter: usize, pub at: usize }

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
}

pub trait Book {
    fn chapters(&self) -> usize;
    /// A chapter's part of the whole, in bytes.
    fn weight(&self, chapter: usize) -> usize;
    /// Whether a chapter goes on where the one before ends, with no page begun for it.
    fn joined(&self, chapter: usize) -> bool;
    /// A chapter's blocks and its length in characters.
    fn chapter(&self, chapter: usize) -> (Vec<Block>, usize);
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
