//! The streams of a compound file, in which the old office programs keep a document (266-APP-0280; OLE 2, [MS-CFB]): its
//! table of sectors, its directory, and a stream's bytes by where they are in the file. A chain that turns back, or leads
//! out of the file, ends there. No system calls: tested on the host by tests/read_host.rs.
use alloc::borrow::Cow;
use alloc::string::String;
use alloc::vec::Vec;

/// What such a file begins with.
pub const MARK: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";
/// Entries of a directory, at most.
const ENTRIES: usize = 65536;
const ENTRY: usize = 128;
/// A sector of the streams that are small, and the size of one that is not. The header says the latter as well, and may be damaged.
const SMALL: usize = 64;
const LEAST: usize = 4096;

pub fn half(bytes: &[u8], at: usize) -> usize { bytes.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize) }
pub fn word(bytes: &[u8], at: usize) -> u32 { bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
/// Characters of two bytes each.
pub fn wide(bytes: &[u8]) -> String { char::decode_utf16(bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]))).map(|ch| ch.unwrap_or('\u{FFFD}')).collect() }

/// Where the bytes of a stream are: for each run of them, where it begins in the stream and in the file.
#[derive(Clone, Default)]
pub struct Runs { runs: Vec<(u32, u32)>, size: usize }

impl Runs {
    fn add(&mut self, from: usize, length: usize) {
        if self.runs.last().is_none_or(|&(at, file)| file as usize + (self.size - at as usize) != from) { self.runs.push((self.size as u32, from as u32)); }
        self.size += length;
    }
    pub fn len(&self) -> usize { self.size }
    /// Bytes of the stream, or as many of them as there are.
    pub fn some<'a>(&self, file: &'a [u8], from: usize, length: usize) -> Cow<'a, [u8]> {
        let to = self.size.min(from.saturating_add(length));
        if from >= to { return Cow::Borrowed(&[]); }
        let (mut at, mut run) = (from, self.runs.partition_point(|run| run.0 as usize <= from).saturating_sub(1));
        let mut out = Vec::new();
        while let Some(&(begins, place)) = self.runs.get(run).filter(|_| at < to) {
            let end = self.runs.get(run + 1).map_or(self.size, |next| next.0 as usize).min(to);
            let place = place as usize + (at - begins as usize);
            let part = file.get(place..place + (end - at)).unwrap_or(&[]);
            if at == from && end == to { return Cow::Borrowed(part); }
            if out.is_empty() { out.reserve_exact(to - from); }
            out.extend_from_slice(part);
            (at, run) = (end, run + 1);
        }
        Cow::Owned(out)
    }
    // Where a place in the stream is in the file, and how many bytes follow it there.
    fn at(&self, from: usize) -> Option<(usize, usize)> {
        let run = self.runs.partition_point(|run| run.0 as usize <= from).checked_sub(1)?;
        let end = self.runs.get(run + 1).map_or(self.size, |next| next.0 as usize);
        Some((self.runs[run].1 as usize + (from - self.runs[run].0 as usize), end.checked_sub(from).filter(|&left| left > 0)?))
    }
}

/// A stream of a file that is held.
#[derive(Clone, Default)]
pub struct Stream<'a> { file: &'a [u8], pub runs: Runs }

impl<'a> Stream<'a> {
    pub fn len(&self) -> usize { self.runs.len() }
    pub fn some(&self, from: usize, length: usize) -> Cow<'a, [u8]> { self.runs.some(self.file, from, length) }
    /// Bytes of the stream, if it has all of them.
    pub fn part(&self, from: usize, length: usize) -> Option<Cow<'a, [u8]>> { if from.checked_add(length)? > self.len() { None } else { Some(self.some(from, length)) } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds { Nothing, Entries, Bytes }

/// A line of the directory: the entries of a storage are a tree.
struct Entry { name: String, holds: Holds, left: u32, right: u32, child: u32, start: u32, size: usize }

pub struct Compound<'a> { file: &'a [u8], sector: usize, next: Vec<u32>, small: Vec<u32>, entries: Vec<Entry>, /** The stream that has the small ones. */ inner: Runs }

impl<'a> Compound<'a> {
    pub fn open(file: &'a [u8]) -> Result<Self, &'static str> {
        const DAMAGED: &str = "the file is damaged: it has no directory";
        if !file.starts_with(MARK) || file.len() < 512 || file.len() > u32::MAX as usize { return Err(DAMAGED); }
        let sector = match half(file, 0x1E) { 9 => 512, 12 => 4096, _ => return Err(DAMAGED) };
        let mut out = Self { file, sector, next: Vec::new(), small: Vec::new(), entries: Vec::new(), inner: Runs::default() };
        // The sectors of the table are listed in the header, and in a chain of sectors after it.
        let most = file.len() / sector + 1;
        let mut tables: Vec<u32> = (0..109).map(|at| word(file, 0x4C + at * 4)).collect();
        let mut list = word(file, 0x44);
        while let Some(bytes) = out.sector(list).filter(|_| tables.len() < most) {
            tables.extend((0..sector / 4 - 1).map(|at| word(bytes, at * 4)));
            list = word(bytes, sector - 4);
        }
        let tables: Vec<&[u8]> = tables.into_iter().filter_map(|table| out.sector(table)).take(most / (sector / 4) + 1).collect();
        out.next = tables.into_iter().flat_map(|table| table.chunks_exact(4).map(|b| word(b, 0))).collect();
        let directory = out.chain(word(file, 0x30), usize::MAX);
        for bytes in directory.some(file, 0, ENTRIES * ENTRY).chunks_exact(ENTRY) {
            let length = half(bytes, 0x40).clamp(2, 64) - 2;
            out.entries.push(Entry { name: wide(&bytes[..length & !1]), holds: match bytes[0x42] { 1 | 5 => Holds::Entries, 2 => Holds::Bytes, _ => Holds::Nothing }, left: word(bytes, 0x44), right: word(bytes, 0x48), child: word(bytes, 0x4C), start: word(bytes, 0x74), size: word(bytes, 0x78) as usize });
        }
        let Some(root) = out.entries.first() else { return Err(DAMAGED) };
        out.inner = out.chain(root.start, root.size);
        out.small = out.chain(word(file, 0x3C), usize::MAX).some(file, 0, usize::MAX).chunks_exact(4).map(|b| word(b, 0)).collect();
        Ok(out)
    }

    // The last sector of a file may be cut.
    fn sector(&self, at: u32) -> Option<&'a [u8]> {
        let from = (at as usize).checked_add(1)?.checked_mul(self.sector)?;
        self.file.get(from..self.file.len().min(from + self.sector)).filter(|bytes| !bytes.is_empty())
    }
    // The bytes of a chain of sectors, `size` of them at most.
    fn chain(&self, first: u32, size: usize) -> Runs {
        let (mut runs, mut at) = (Runs::default(), first);
        for _ in 0..=self.next.len() {
            if runs.size >= size { break; }
            let Some(bytes) = self.sector(at) else { break };
            runs.add((at as usize + 1) * self.sector, bytes.len().min(size - runs.size));
            let Some(&next) = self.next.get(at as usize).filter(|_| bytes.len() == self.sector) else { break };
            at = next;
        }
        runs
    }

    /// What a storage holds; the first entry is the file itself.
    pub fn within(&self, storage: usize) -> Vec<usize> {
        let (mut out, mut seen) = (Vec::new(), alloc::vec![false; self.entries.len()]);
        let mut left = alloc::vec![self.entries.get(storage).map_or(u32::MAX, |entry| entry.child)];
        while let Some(at) = left.pop() {
            let at = at as usize;
            if at == 0 || at >= seen.len() || core::mem::replace(&mut seen[at], true) { continue; }
            out.push(at);
            left.extend([self.entries[at].left, self.entries[at].right]);
        }
        out
    }
    pub fn find(&self, storage: usize, name: &str) -> Option<usize> { self.within(storage).into_iter().find(|&at| self.entries[at].name.eq_ignore_ascii_case(name)) }
    /// A stream of the file itself; one that is not there is empty.
    pub fn stream(&self, name: &str) -> Stream<'a> {
        let runs = self.find(0, name).map(|at| &self.entries[at]).filter(|entry| entry.holds == Holds::Bytes).map(|entry| if entry.size >= LEAST { self.chain(entry.start, entry.size) } else { self.little(entry) }).unwrap_or_default();
        Stream { file: self.file, runs }
    }
    // A small stream is in sectors of another one.
    fn little(&self, entry: &Entry) -> Runs {
        let (mut runs, mut at) = (Runs::default(), entry.start);
        for _ in 0..=self.small.len() {
            let left = entry.size - runs.size;
            if left == 0 { break; }
            let Some((place, length)) = (at as usize).checked_mul(SMALL).and_then(|at| self.inner.at(at)) else { break };
            runs.add(place, length.min(SMALL).min(left));
            let Some(&next) = self.small.get(at as usize).filter(|_| length >= SMALL) else { break };
            at = next;
        }
        runs
    }
}

/// Set in the number of a part's stream: it is an EMF or WMF as Office keeps them, packed and after a head of their own (000-APP-0415).
pub const PACKED: u8 = 0x80;
/// That head: how large the picture is, at `SIZE` in parts of 1/914400 inch, and whether it is packed.
const HEAD: usize = 34;
const SIZE: usize = 20;

/// Parts of a file's streams, which it is kept for: the pictures of a document.
#[derive(Default)]
pub struct Parts { pub file: Vec<u8>, pub streams: Vec<Runs>, /** Of each: its stream, where it begins there, and its length. */ pub all: Vec<(u8, u32, u32)> }

// A picture that Office keeps packed as a file of its own, as many of its bytes as are asked for.
fn unpacked(kept: &[u8], most: usize) -> Vec<u8> {
    let (Some(head), mut out) = (kept.get(..HEAD), Vec::new()) else { return Vec::new() };
    let mut more = |part: &[u8]| { let room = most - out.len(); let part = &part[..part.len().min(room)]; out.try_reserve(part.len()).is_ok() && { out.extend_from_slice(part); out.len() < most } };
    // Where it is damaged, what comes before that is read.
    if most > 0 { if head[HEAD - 2] == 0 { let _ = mind::inflate::zlib(&kept[HEAD..], &mut more); } else { more(&kept[HEAD..]); } }
    // A WMF is without the lines that say how large it is, in twentieths of a point here.
    if !matches!(out[..], [1 | 2, 0, 9, 0, ..]) { return out; }
    let side = |at: usize| (i32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]) / 635).clamp(0, i16::MAX as i32) as u16;
    let (wide, high) = (side(SIZE), side(SIZE + 4));
    if wide == 0 || high == 0 { return out; }
    let mut first = Vec::from([0xD7, 0xCD, 0xC6, 0x9A, 0, 0, 0, 0, 0, 0]);
    for n in [wide, high, 1440, 0, 0, 0] { first.extend_from_slice(&n.to_le_bytes()); }
    first.append(&mut out);
    first.truncate(most);
    first
}

impl Parts {
    /// One by its number, as it is written; as many of its bytes as are asked for.
    pub fn read(&self, name: &str, most: usize) -> Option<Vec<u8>> {
        let &(stream, from, length) = self.all.get(name.parse::<usize>().ok()?)?;
        let some = |most: usize| Some(self.streams.get((stream & !PACKED) as usize)?.some(&self.file, from as usize, (length as usize).min(most)));
        if stream & PACKED == 0 { return some(most).map(|part| part.into_owned()); }
        // What is asked for is unpacked, which may take more than that of what is kept.
        Some(unpacked(&some(if most == 0 { 0 } else { usize::MAX })?, most))
    }
}
