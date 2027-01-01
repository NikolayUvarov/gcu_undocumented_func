//! The pictures of a book that the screen shows or showed last, shrunk to the dots they have there (266-APP-0276), and those that
//! are lists of what is to be drawn, EMF and WMF, as large as they are shown (000-APP-0415). No
//! system calls: tested on the host by tests/read_host.rs.
use crate::book::Book;
use alloc::vec::Vec;
use mind::metafile;
use mind::picture::{self, Picture};

/// The dots kept, at least: a screen of a common size has as many.
const DOTS: usize = 2 << 20;
/// How many times larger than its file says a picture that is drawn may be shown: it is as sharp then.
const FINE: usize = 16;

pub type Read = Result<Picture, &'static str>;

/// How large a picture is, in dots; the beginning of its file is mostly enough.
pub fn size(head: &[u8]) -> Option<(usize, usize)> { picture::size(head).map(|(_, size)| size).or_else(|| metafile::dots(head)).filter(|size| size.0 > 0 && size.1 > 0) }

/// How large it may be on a screen of its own.
pub fn alone(file: &[u8]) -> Option<(usize, usize)> { metafile::dots(file).map(|(w, h)| (w * FINE, h * FINE)).or_else(|| size(file)) }

// The picture of a file, shrunk to fit in `most` dots.
fn decoded(file: &[u8], under: u32, most: (usize, usize)) -> Read {
    let (Some(kind), Some(stored), Some(size)) = (metafile::kind(file), metafile::dots(file), alone(file)) else { return Picture::decode(file, under, most, &mut || {}) };
    let sheet = metafile::open(file).ok_or("nothing in it can be drawn here")?;
    let ((width, height), mut dots) = (picture::shrunk(size, most), Vec::new());
    dots.try_reserve_exact(width * height).map_err(|_| "not enough memory for the picture")?;
    dots.resize(width * height, under);
    metafile::draw(&sheet, &mut dots, width, height);
    Ok(Picture { kind, stored, coarse: false, width, height, dots })
}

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
        let read = book.picture(link).ok_or("it is not in the book").and_then(|file| decoded(&file, self.under, most));
        self.kept.push(One { link, most, read });
        &self.kept[self.kept.len() - 1].read
    }
}
