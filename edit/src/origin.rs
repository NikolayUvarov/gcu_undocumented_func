//! Where the bytes of a text lie: in memory, or in a file that is read a part at a time (257-APP-0309). With them goes a table
//! that counts the line ends in any stretch of them without going through it all.
use crate::buffer::Refused;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

/// A file that a text is read from while it is edited. It must stay as it is: what is read once is not kept.
pub trait Origin {
    fn size(&self) -> u64;
    /// Copies bytes from `offset` on into `out`; returns how many. Fewer than there are: it cannot be read, or it is no longer
    /// the file that was opened.
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize;
    /// Whether it is still the file that was opened, asked before what was read of it takes its place.
    fn same(&mut self) -> bool { true }
    /// Lets go of the file until it is read again: it may be replaced now.
    fn rest(&mut self) {}
}

/// How many bytes an entry of the table stands for, and the most of a store that are looked through at once.
pub const CHUNK: usize = 2 << 10;
/// Bytes of a file read at once, and how many such parts are kept.
const PAGE: usize = 16 << 10;
const PAGES: usize = 16;

pub fn newlines(bytes: &[u8]) -> usize { bytes.iter().filter(|&&b| b == b'\n').count() }

/// How many line ends there are before every CHUNK-th byte.
pub struct Ends { sums: Vec<u32>, len: usize, since: u32 }

impl Ends {
    pub fn new() -> Self { Self { sums: vec![0], len: 0, since: 0 } }
    /// Goes on with the bytes that come next; false when there is no memory for their entries.
    pub fn add(&mut self, mut bytes: &[u8]) -> bool {
        let more = (self.len + bytes.len()) / CHUNK + 1 - self.sums.len();
        if self.sums.capacity() - self.sums.len() < more && self.sums.try_reserve(more).is_err() { return false; }
        while !bytes.is_empty() {
            let (now, rest) = bytes.split_at(bytes.len().min(CHUNK - self.len % CHUNK));
            self.since += newlines(now) as u32;
            self.len += now.len();
            if self.len % CHUNK == 0 { self.sums.push(self.sums[self.sums.len() - 1] + self.since); self.since = 0; }
            bytes = rest;
        }
        true
    }
    fn total(&self) -> usize { (self.sums[self.sums.len() - 1] + self.since) as usize }
}

// The file with the parts of it read last.
struct Window { file: Box<dyn Origin>, size: usize, data: Vec<u8>, held: Vec<(usize, u32)>, clock: u32, lost: bool }

impl Window {
    // Bytes that cannot be read any more are zeros, and that is remembered.
    fn read(&mut self, mut from: usize, mut out: &mut [u8]) {
        while !out.is_empty() {
            let (page, inside) = (from / PAGE, from % PAGE);
            if inside == 0 && out.len() >= PAGE {
                // Whole parts go past those kept. A read from inside a sector costs the disk twice as much.
                let (now, rest) = out.split_at_mut(out.len() / PAGE * PAGE);
                Self::fetch(&mut *self.file, &mut self.lost, from, now);
                from += now.len();
                out = rest;
                continue;
            }
            let (now, rest) = out.split_at_mut(out.len().min(PAGE - inside));
            let index = self.page(page);
            now.copy_from_slice(&self.data[index * PAGE + inside..][..now.len()]);
            from += now.len();
            out = rest;
        }
    }
    // Which of the parts kept has the file's part `page`: read in place of the one used longest ago.
    fn page(&mut self, page: usize) -> usize {
        self.clock += 1;
        let index = match self.held.iter().position(|&(held, _)| held == page) {
            Some(index) => index,
            None => {
                let index = if self.held.len() < PAGES { self.held.push((page, 0)); self.held.len() - 1 } else { (0..PAGES).min_by_key(|&index| self.held[index].1).unwrap_or(0) };
                let begin = page * PAGE;
                Self::fetch(&mut *self.file, &mut self.lost, begin, &mut self.data[index * PAGE..][..PAGE.min(self.size - begin)]);
                self.held[index].0 = page;
                index
            }
        };
        self.held[index].1 = self.clock;
        index
    }
    fn fetch(file: &mut dyn Origin, lost: &mut bool, from: usize, out: &mut [u8]) {
        let got = if *lost { 0 } else { file.read(from as u64, out) };
        if got < out.len() { *lost = true; out[got..].fill(0); }
    }
}

enum Place { Memory(Vec<u8>), File(RefCell<Window>) }

/// Bytes with the table of their line ends.
pub struct Store { place: Place, ends: Ends }

impl Store {
    pub fn memory(bytes: Vec<u8>) -> Self {
        let mut ends = Ends::new();
        ends.sums.reserve_exact(bytes.len() / CHUNK);
        ends.add(&bytes);
        Self { place: Place::Memory(bytes), ends }
    }
    /// A file whose line ends are counted.
    pub fn file(file: Box<dyn Origin>, ends: Ends) -> Option<Self> {
        let mut data = Vec::new();
        data.try_reserve_exact(PAGES * PAGE).ok()?;
        data.resize(PAGES * PAGE, 0);
        Some(Self { place: Place::File(RefCell::new(Window { size: ends.len, file, data, held: Vec::with_capacity(PAGES), clock: 0, lost: false })), ends })
    }
    /// Its bytes are in another file now, whose line ends are these.
    pub fn moved(&mut self, file: Box<dyn Origin>, ends: Ends) {
        let Place::File(window) = &mut self.place else { return };
        let window = window.get_mut();
        (window.file, window.size, window.lost) = (file, ends.len, false);
        window.held.clear();
        self.ends = ends;
    }
    pub fn rest(&self) { if let Place::File(window) = &self.place { window.borrow_mut().file.rest(); } }
    pub fn is_file(&self) -> bool { matches!(self.place, Place::File(_)) }
    /// Whether some of its bytes could not be read.
    pub fn lost(&self) -> bool { match &self.place { Place::Memory(_) => false, Place::File(window) => window.borrow().lost } }
    pub fn lose(&mut self) { if let Place::File(window) = &mut self.place { let window = window.get_mut(); window.lost = true; window.held.clear(); window.file.rest(); } }
    /// The same, after a look at whether its file is still the one that was opened.
    pub fn gone(&self) -> bool {
        let Place::File(window) = &self.place else { return false };
        let mut window = window.borrow_mut();
        if !window.lost && !window.file.same() { window.lost = true; }
        window.lost
    }
    pub fn len(&self) -> usize { self.ends.len }
    pub fn total(&self) -> usize { self.ends.total() }
    /// Bytes of memory it takes.
    pub fn taken(&self) -> usize { self.ends.sums.capacity() * 4 + match &self.place { Place::Memory(bytes) => bytes.capacity(), Place::File(_) => PAGES * PAGE } }

    pub fn read(&self, from: usize, out: &mut [u8]) {
        match &self.place { Place::Memory(bytes) => out.copy_from_slice(&bytes[from..from + out.len()]), Place::File(window) => window.borrow_mut().read(from, out) }
    }
    /// The bytes `from..to` where they lie, or read into `room`, which is at least as long.
    pub fn part<'a>(&'a self, from: usize, to: usize, room: &'a mut [u8]) -> &'a [u8] {
        match &self.place { Place::Memory(bytes) => &bytes[from..to], Place::File(_) => { let out = &mut room[..to - from]; self.read(from, out); out } }
    }
    pub fn byte(&self, at: usize) -> u8 { match &self.place { Place::Memory(bytes) => bytes[at], Place::File(_) => { let mut byte = [0]; self.read(at, &mut byte); byte[0] } } }

    // Counted byte by byte, in stretches of a CHUNK.
    fn counted(&self, mut from: usize, to: usize) -> usize {
        let (mut count, mut room) = (0, [0; CHUNK]);
        while from < to { let end = to.min(from + CHUNK); count += newlines(self.part(from, end, &mut room)); from = end; }
        count
    }
    /// How many line ends there are in `from..to`.
    pub fn count(&self, from: usize, to: usize) -> usize {
        if to - from <= 2 * CHUNK { return self.counted(from, to); }
        let (first, last) = (from.div_ceil(CHUNK), to / CHUNK);
        self.counted(from, first * CHUNK) + (self.ends.sums[last] - self.ends.sums[first]) as usize + self.counted(last * CHUNK, to)
    }
    /// The byte after the line end that is the `nth` from `from` on, counted from 1; there are as many.
    pub fn after(&self, mut from: usize, mut nth: usize) -> usize {
        let mut room = [0; CHUNK];
        let ahead = self.count(from / CHUNK * CHUNK, from);
        // The entry it lies behind.
        let wanted = self.ends.sums[from / CHUNK] as usize + ahead + nth;
        let index = self.ends.sums.partition_point(|&sum| (sum as usize) < wanted) - 1;
        if index * CHUNK > from { (from, nth) = (index * CHUNK, wanted - self.ends.sums[index] as usize); }
        let end = self.len().min((from / CHUNK + 1) * CHUNK);
        self.part(from, end, &mut room).iter().enumerate().filter(|(_, &b)| b == b'\n').nth(nth - 1).map_or(end, |(at, _)| from + at + 1)
    }

    /// Adds bytes to a store in memory; false when there is no memory for them.
    pub fn append(&mut self, more: &[u8]) -> bool {
        let Place::Memory(bytes) = &mut self.place else { return false };
        if !room(bytes, more.len()) || !self.ends.add(more) { return false; }
        bytes.extend_from_slice(more);
        true
    }
    /// Takes away what was added past `len`.
    pub fn truncate(&mut self, len: usize) {
        let Place::Memory(bytes) = &mut self.place else { return };
        bytes.truncate(len);
        self.ends.sums.truncate(len / CHUNK + 1);
        (self.ends.len, self.ends.since) = (len, newlines(&bytes[len / CHUNK * CHUNK..]) as u32);
    }
}

/// Room for `more` in `list`, and some to spare; false when there is none.
pub fn room<T>(list: &mut Vec<T>, more: usize) -> bool {
    list.capacity() - list.len() >= more || list.try_reserve_exact(more.max(list.len() / 8).max(64)).is_ok() || list.try_reserve_exact(more).is_ok()
}

/// Goes through a file and counts its line ends; `told` hears how far it is and says whether to go on.
pub fn counted(file: &mut dyn Origin, told: &mut dyn FnMut(usize, usize) -> bool) -> Result<Ends, Refused> {
    let (size, mut ends, mut part) = (file.size() as usize, Ends::new(), Vec::new());
    ends.sums.try_reserve_exact(size / CHUNK).map_err(|_| Refused::NoMemory)?;
    part.try_reserve_exact(16 * PAGE).map_err(|_| Refused::NoMemory)?;
    part.resize(16 * PAGE, 0);
    while ends.len < size {
        if !told(ends.len, size) { return Err(Refused::Stopped); }
        let part = &mut part[..(size - ends.len).min(16 * PAGE)];
        if file.read(ends.len as u64, part) < part.len() { return Err(Refused::Lost); }
        ends.add(part);
    }
    Ok(ends)
}
