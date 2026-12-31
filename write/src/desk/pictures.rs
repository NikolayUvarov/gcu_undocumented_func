//! The pictures of a document on the screen (258-APP-0344): their sizes, which the pages need, and their dots at the size
//! they are shown in, kept while there is room for them. No system calls: tested on the host by tests/write_desk_host.rs.
use crate::doc::Document;
use crate::pdf::pictures::Picture as Head;
use crate::pictures::HEAD;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use mind::faces::{mixed, Dots};
use mind::path;
use mind::picture::Picture;

/// Reads a file, or so many of its first bytes.
pub type Load = fn(&str, usize) -> Option<Vec<u8>>;

/// The dots that are kept, in all.
const HELD: usize = 8 << 20;

/// A picture by the address a document has for it: a file beside the document's own.
pub fn beside(load: Load, dir: &str, from: &str, most: usize) -> Option<Vec<u8>> {
    let read = |from: &str| load(&path::resolve(dir, from), most);
    read(from).or_else(|| if from.contains("%20") { read(&from.replace("%20", " ")) } else { None })
}

/// Dots as they are shown; none: there is no such picture, or it cannot be read.
struct Held { wide: usize, high: usize, dots: Vec<u32> }

pub struct Shelf { pub load: Load, pub dir: String, heads: Rc<RefCell<BTreeMap<String, Option<Head>>>>, held: BTreeMap<String, Option<Held>>, count: usize }

impl Shelf {
    pub fn new(load: Load, dir: String) -> Self { Self { load, dir, heads: Rc::default(), held: BTreeMap::new(), count: 0 } }

    fn bytes(load: Load, dir: &str, document: &Document, from: &str, most: usize) -> Option<Vec<u8>> { document.source.picture(from, most).or_else(|| beside(load, dir, from, most)) }
    fn head(load: Load, dir: &str, document: &Document, from: &str) -> Option<Head> {
        let (bytes, within) = match document.source.picture(from, HEAD) { Some(bytes) => (bytes, true), None => (beside(load, dir, from, HEAD)?, false) };
        let head = Head::of(&bytes).ok()?;
        Some(if within { head.lying() } else { head })
    }
    /// Tells how large a picture is, as a PDF file of the document has it.
    pub fn sizes<'d>(&self, document: &'d Document) -> impl Fn(&str) -> Option<(u32, u32)> + 'd {
        let (heads, load, dir) = (self.heads.clone(), self.load, self.dir.clone());
        move |from| {
            if let Some(known) = heads.borrow().get(from) { return known.as_ref().map(Head::size); }
            let head = Self::head(load, &dir, document, from);
            heads.borrow_mut().insert(String::from(from), head);
            head.as_ref().map(Head::size)
        }
    }

    /// Draws a picture in a box; false: it cannot be drawn. `paper`: what is seen through it.
    pub fn draw(&mut self, to: &mut Dots, document: &Document, from: &str, (x, y, wide, high): (i32, i32, i32, i32), paper: u32) -> bool {
        let (w, h) = (wide.max(1) as usize, high.max(1) as usize);
        if !self.held.contains_key(from) { let made = self.made(document, from, (w, h), paper); self.puts(from, made); }
        // One that was made for a smaller place is made again, unless it has no more dots.
        let full = self.heads.borrow().get(from).copied().flatten().map_or((0, 0), |head| head.size());
        if let Some(Some(held)) = self.held.get(from) {
            let most = (w.min(full.0 as usize), h.min(full.1 as usize));
            if held.wide + 1 < most.0 && held.high + 1 < most.1 || held.wide > 2 * w && held.high > 2 * h { let made = self.made(document, from, (w, h), paper); self.puts(from, made); }
        }
        let Some(Some(held)) = self.held.get(from) else { return false };
        let (left, right) = (x.clamp(0, to.width as i32), (x + wide).clamp(0, to.width as i32));
        for row in y.max(0)..(y + high).min(to.height as i32) {
            let line = &mut to.dots[row as usize * to.width + left as usize..row as usize * to.width + right as usize];
            let from_x = (left - x) as usize;
            if (held.wide, held.high) == (w, h) { let at = (row - y) as usize * w + from_x; line.copy_from_slice(&held.dots[at..at + line.len()]); continue; }
            // Between the dots beside it, as far as each is from here; told in 256ths of a dot.
            let place = |at: usize, of: usize, count: usize| { let at = ((2 * at + 1) * count * 128 / of).saturating_sub(128); let first = (at >> 8).min(count - 1); (first, (first + 1).min(count - 1), (at & 255) as u32) };
            let (up, down, below) = place((row - y) as usize, h, held.high);
            for (nth, dot) in line.iter_mut().enumerate() {
                let (left, right, after) = place(from_x + nth, w, held.wide);
                let at = |x: usize, y: usize| held.dots[y * held.wide + x];
                *dot = mixed(mixed(at(left, up), at(right, up), after), mixed(at(left, down), at(right, down), after), below);
            }
        }
        true
    }

    fn puts(&mut self, from: &str, made: Option<Held>) {
        let size = made.as_ref().map_or(0, |held| held.dots.len());
        if self.count + size > HELD { self.held.clear(); self.count = 0; }
        self.count += size;
        if let Some(Some(old)) = self.held.insert(String::from(from), made) { self.count = self.count.saturating_sub(old.dots.len()); }
    }
    fn made(&self, document: &Document, from: &str, (w, h): (usize, usize), paper: u32) -> Option<Held> {
        let head = self.heads.borrow().get(from).copied().flatten()?;
        let bytes = Self::bytes(self.load, &self.dir, document, from, usize::MAX)?;
        // It is turned as its camera was once it is read.
        let most = head.turn.size((w, h));
        let picture = Picture::decode(&bytes, paper, most, &mut || {}).ok()?;
        if head.turn == Default::default() { return Some(Held { wide: picture.width, high: picture.height, dots: picture.dots }); }
        let (wide, high) = head.turn.size((picture.width, picture.height));
        let way = head.turn.way((picture.width, picture.height));
        let dots = (0..high as isize).flat_map(|y| (0..wide as isize).map(move |x| (x, y))).map(|(x, y)| picture.dots[(way.first + x * way.across + y * way.down) as usize]).collect();
        Some(Held { wide, high, dots })
    }
    /// The document has other pictures with it.
    pub fn renew(&mut self) { self.heads.borrow_mut().clear(); self.forget(); }
    /// The pictures are to be read again: the paper they are seen on is of another colour.
    pub fn forget(&mut self) { self.held.clear(); self.count = 0; }
}
