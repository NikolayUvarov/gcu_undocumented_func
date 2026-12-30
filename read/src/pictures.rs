//! The pictures of a book that the screen shows or showed last, shrunk to the dots they have there (266-APP-0276). No
//! system calls: tested on the host by tests/read_host.rs.
use crate::book::Book;
use alloc::vec::Vec;
use mind::picture::Picture;

/// The dots kept, at least: a screen of a common size has as many.
const DOTS: usize = 2 << 20;

pub type Read = Result<Picture, &'static str>;

struct One { link: usize, most: (usize, usize), read: Read }

pub struct Pictures { kept: Vec<One>, /** What a picture that is clear in places lies on. */ pub under: u32 }

impl Pictures {
    pub fn new(under: u32) -> Self { Self { kept: Vec::new(), under } }

    /// The picture a link leads to, shrunk to fit in `most` dots, if it was read.
    pub fn get(&self, link: usize, most: (usize, usize)) -> Option<&Read> { self.kept.iter().find(|one| one.link == link && one.most == most).map(|one| &one.read) }

    /// Reads it from the book; the oldest are let go so that no more than `screen` dots are kept.
    pub fn read(&mut self, book: &dyn Book, link: usize, most: (usize, usize), screen: usize) -> &Read {
        let dots = |one: &One| one.read.as_ref().map_or(0, |picture| picture.dots.len());
        while !self.kept.is_empty() && self.kept.iter().map(dots).sum::<usize>() + most.0 * most.1 > screen.max(DOTS) { self.kept.remove(0); }
        let read = book.picture(link).ok_or("it is not in the book").and_then(|file| Picture::decode(&file, self.under, most, &mut || {}));
        self.kept.push(One { link, most, read });
        &self.kept[self.kept.len() - 1].read
    }
}
