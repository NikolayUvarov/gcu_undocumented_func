//! A bounded ZIP reader (750-EFF-0005, 264-UPD-0058) for the Effector agent's packages: the central directory read and
//! checked whole, then an entry's bytes handed to a sink a piece at a time, stored or deflated (`inflate`), checked
//! against the sizes and CRC-32 the directory names. `StreamArchive` reads only the tail and central directory from a
//! random-access `Source` and streams compressed data in fixed chunks, so large application packages are never held
//! whole in memory. Hostile archives (bombs, traversal or duplicate names, encrypted entries, ZIP64, multi-disk, lying
//! sizes or CRCs) are refused, never trimmed. No system calls: host-tested in tests/zip_host.rs.
use alloc::vec;
use alloc::vec::Vec;

const EOCD: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
const EOCD_LEN: usize = 22;
const CENTRAL_LEN: usize = 46;
const LOCAL_LEN: usize = 30;
/// Largest central directory `StreamArchive` allocates (well within a 16 MiB service heap, enough for >4224 entries).
pub const CENTRAL_MAX: usize = 2 << 20;
/// Streaming read chunk size from a `Source`.
pub const STREAM_CHUNK: usize = 16 * 1024;

/// Why an archive or an entry was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a ZIP archive, or its structures overlap, run past the data or contradict each other.
    Malformed,
    /// ZIP64, several disks, or a compression method other than stored (0) and deflate (8).
    Unsupported,
    /// An entry is encrypted: a package's authenticity rests on its signature, never on an archive password.
    Encrypted,
    /// A name that is empty, absolute, holds `..`, `.`, an empty part, `\`, `:` or a control character, or repeats.
    Name,
    /// More entries, a longer name, or more bytes than the limits allow, or a compression ratio past them.
    Limit,
    /// The bytes do not have the size or CRC-32 the directory names, or the deflate stream is broken.
    Corrupt,
    /// The sink refused a piece (it could not keep it): nothing is said about the archive.
    Sink,
    /// The underlying random-access source failed to read.
    Io,
}

/// The bounds an archive must keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub entries: usize,
    pub name: usize,
    /// The largest entry, uncompressed.
    pub entry: u64,
    /// All entries together, uncompressed.
    pub total: u64,
    /// Uncompressed bytes per compressed byte, at most.
    pub ratio: u64,
}

impl Limits {
    /// Separate bounds for a verified signed application package (264-UPD-0058): up to 4096 package files plus archive
    /// metadata/directories, 256 MiB per entry (e.g. Ladybird's `WebContent`), and 512 MiB unpacked in all.
    pub const PACKAGE: Self = Self { entries: 4224, name: 255, entry: 256 << 20, total: 512 << 20, ratio: 200 };
}

impl Default for Limits {
    fn default() -> Self { Self { entries: 256, name: 255, entry: 64 << 20, total: 256 << 20, ratio: 200 } }
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> { d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])) }
fn u32_at(d: &[u8], at: usize) -> Option<u32> { d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }

const CRC32_NIBBLE: [u32; 16] = {
    let mut table = [0u32; 16];
    let mut i = 0;
    while i < 16 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 4 {
            c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// CRC-32 (IEEE 802.3, as ZIP uses it), computed a nibble at a time with a 64-byte static table.
pub fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    crc = !crc;
    for &b in data {
        crc = (crc >> 4) ^ CRC32_NIBBLE[((crc as u8 ^ b) & 0x0F) as usize];
        crc = (crc >> 4) ^ CRC32_NIBBLE[((crc as u8 ^ (b >> 4)) & 0x0F) as usize];
    }
    !crc
}

/// Whether `name` may be written below a target directory: relative, `/`-separated, every part a real name.
pub fn name_ok(name: &str, limit: usize) -> bool {
    if name.is_empty() || name.len() > limit { return false; }
    if name.starts_with('/') || name.bytes().any(|c| c < 0x20 || c == 0x7f || c == b'\\' || c == b':') { return false; }
    let body = name.strip_suffix('/').unwrap_or(name);
    !body.is_empty() && body.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}

/// One entry of the central directory.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub method: u16,
    pub crc32: u32,
    pub compressed: u64,
    pub size: u64,
    local: u64,
}

impl Entry<'_> {
    pub fn is_dir(&self) -> bool { self.name.ends_with('/') }
}

fn find_eocd(data: &[u8]) -> Result<usize, Error> {
    if data.len() < EOCD_LEN { return Err(Error::Malformed); }
    let lowest = data.len().saturating_sub(EOCD_LEN + 0xFFFF);
    let mut at = data.len() - EOCD_LEN;
    loop {
        if u32_at(data, at) == Some(EOCD) && at + EOCD_LEN + u16_at(data, at + 20).unwrap_or(0) as usize == data.len() { return Ok(at); }
        if at == lowest { return Err(Error::Malformed); }
        at -= 1;
    }
}

fn entry_in<'a>(d: &'a [u8], at: usize, limits: &Limits) -> Result<(Entry<'a>, usize), Error> {
    if u32_at(d, at) != Some(CENTRAL) { return Err(Error::Malformed); }
    let flags = u16_at(d, at + 8).ok_or(Error::Malformed)?;
    let method = u16_at(d, at + 10).ok_or(Error::Malformed)?;
    let crc32 = u32_at(d, at + 16).ok_or(Error::Malformed)?;
    let compressed = u32_at(d, at + 20).ok_or(Error::Malformed)?;
    let size = u32_at(d, at + 24).ok_or(Error::Malformed)?;
    let name_len = u16_at(d, at + 28).ok_or(Error::Malformed)? as usize;
    let extra_len = u16_at(d, at + 30).ok_or(Error::Malformed)? as usize;
    let comment_len = u16_at(d, at + 32).ok_or(Error::Malformed)? as usize;
    let disk = u16_at(d, at + 34).ok_or(Error::Malformed)?;
    let local = u32_at(d, at + 42).ok_or(Error::Malformed)?;
    if flags & 1 != 0 || flags & 0x40 != 0 { return Err(Error::Encrypted); }
    if compressed == 0xFFFF_FFFF || size == 0xFFFF_FFFF || local == 0xFFFF_FFFF || disk != 0 { return Err(Error::Unsupported); }
    if method != 0 && method != 8 { return Err(Error::Unsupported); }
    if name_len > limits.name { return Err(Error::Limit); }
    let name_bytes = d.get(at + CENTRAL_LEN..at + CENTRAL_LEN + name_len).ok_or(Error::Malformed)?;
    let name = core::str::from_utf8(name_bytes).map_err(|_| Error::Name)?;
    if !name_ok(name, limits.name) { return Err(Error::Name); }
    let (compressed, size) = (compressed as u64, size as u64);
    if size > limits.entry { return Err(Error::Limit); }
    if method == 0 && compressed != size { return Err(Error::Malformed); }
    if size > compressed.max(1).saturating_mul(limits.ratio) { return Err(Error::Limit); }
    let next = at + CENTRAL_LEN + name_len + extra_len + comment_len;
    if next > d.len() { return Err(Error::Malformed); }
    Ok((Entry { name, method, crc32, compressed, size, local: local as u64 }, next))
}

fn check_central(cd: &[u8], count: usize, limits: &Limits) -> Result<(), Error> {
    let mut at = 0usize;
    let mut total = 0u64;
    let mut names = Vec::with_capacity(count);
    for _ in 0..count {
        let (entry, next) = entry_in(cd, at, limits)?;
        names.push(entry.name);
        total = total.checked_add(entry.size).ok_or(Error::Limit)?;
        if total > limits.total { return Err(Error::Limit); }
        at = next;
    }
    if at != cd.len() { return Err(Error::Malformed); }
    names.sort_unstable();
    if names.windows(2).any(|w| w[0] == w[1]) { return Err(Error::Name); }
    Ok(())
}

/// An archive in memory whose central directory was read and checked whole.
pub struct Archive<'a> { data: &'a [u8], directory: usize, end: usize, count: usize, limits: Limits }

impl<'a> Archive<'a> {
    /// Reads and checks the central directory: every entry's structure, name, method, sizes and the limits.
    pub fn open(data: &'a [u8], limits: Limits) -> Result<Self, Error> {
        let eocd = find_eocd(data)?;
        let (disk, cd_disk) = (u16_at(data, eocd + 4).ok_or(Error::Malformed)?, u16_at(data, eocd + 6).ok_or(Error::Malformed)?);
        let (here, count) = (u16_at(data, eocd + 8).ok_or(Error::Malformed)?, u16_at(data, eocd + 10).ok_or(Error::Malformed)?);
        let (size, offset) = (u32_at(data, eocd + 12).ok_or(Error::Malformed)?, u32_at(data, eocd + 16).ok_or(Error::Malformed)?);
        if count == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF { return Err(Error::Unsupported); }
        if disk != 0 || cd_disk != 0 || here != count { return Err(Error::Unsupported); }
        let directory = offset as usize;
        let end = directory.checked_add(size as usize).ok_or(Error::Malformed)?;
        if end > eocd { return Err(Error::Malformed); }
        if count as usize > limits.entries { return Err(Error::Limit); }
        check_central(&data[directory..end], count as usize, &limits)?;
        Ok(Self { data, directory, end, count: count as usize, limits })
    }

    pub fn len(&self) -> usize { self.count }
    pub fn is_empty(&self) -> bool { self.count == 0 }

    /// The entries in directory order.
    pub fn entries(&self) -> impl Iterator<Item = Entry<'a>> + '_ {
        let cd = &self.data[self.directory..self.end];
        let mut at = 0;
        (0..self.count).map(move |_| { let (e, next) = entry_in(cd, at, &self.limits).expect("checked by open"); at = next; e })
    }

    /// The entry named `name`.
    pub fn find(&self, name: &str) -> Option<Entry<'a>> { self.entries().find(|e| e.name == name) }

    /// Hands the entry's bytes to `sink` a piece at a time, and checks their size and CRC-32 at the end. Bytes already
    /// given to the sink are not taken back on an error: the caller writes to a temporary name and keeps it only on Ok.
    pub fn read(&self, entry: &Entry<'_>, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Error> {
        let d = self.data;
        let at = usize::try_from(entry.local).map_err(|_| Error::Malformed)?;
        if at >= self.directory || u32_at(d, at) != Some(LOCAL) { return Err(Error::Malformed); }
        let method = u16_at(d, at + 8).ok_or(Error::Malformed)?;
        let name_len = u16_at(d, at + 26).ok_or(Error::Malformed)? as usize;
        let extra_len = u16_at(d, at + 28).ok_or(Error::Malformed)? as usize;
        if method != entry.method || d.get(at + LOCAL_LEN..at + LOCAL_LEN + name_len) != Some(entry.name.as_bytes()) { return Err(Error::Malformed); }
        let start = at + LOCAL_LEN + name_len + extra_len;
        let end = start.checked_add(entry.compressed as usize).ok_or(Error::Malformed)?;
        if end > self.directory { return Err(Error::Malformed); }
        let body = &d[start..end];
        let (mut crc, mut produced, mut over, mut stopped) = (0u32, 0u64, false, false);
        let mut feed = |piece: &[u8]| -> bool {
            produced += piece.len() as u64;
            if produced > entry.size { over = true; return false; }
            crc = crc32_update(crc, piece);
            if !sink(piece) { stopped = true; return false; }
            true
        };
        match entry.method {
            0 => { feed(body); }
            _ => { if crate::inflate::inflate(body, &mut feed).is_err() && !over && !stopped { return Err(Error::Corrupt); } }
        }
        if stopped { return Err(Error::Sink); }
        if over || produced != entry.size || crc != entry.crc32 { return Err(Error::Corrupt); }
        Ok(())
    }
}

/// A random-access byte source for `StreamArchive` (e.g. `.incoming.zip` on `vfs_server`, or a slice in host tests).
pub trait Source {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool { self.len() == 0 }
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<(), Error>;
}

impl Source for &[u8] {
    fn len(&self) -> u64 { <[u8]>::len(self) as u64 }
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<(), Error> {
        let start = usize::try_from(offset).map_err(|_| Error::Malformed)?;
        let end = start.checked_add(out.len()).ok_or(Error::Malformed)?;
        let slice = self.get(start..end).ok_or(Error::Malformed)?;
        out.copy_from_slice(slice);
        Ok(())
    }
}

struct Windowed<'s> {
    source: &'s mut dyn Source,
    at: u64,
    end: u64,
    buf: Vec<u8>,
    pos: usize,
    filled: usize,
    io_err: Option<Error>,
}

impl crate::inflate::Input for Windowed<'_> {
    fn byte(&mut self) -> Option<u8> {
        if self.pos >= self.filled {
            if self.at >= self.end || self.io_err.is_some() { return None; }
            let want = ((self.end - self.at) as usize).min(self.buf.len());
            match self.source.read_at(self.at, &mut self.buf[..want]) {
                Ok(()) => { self.at += want as u64; self.pos = 0; self.filled = want; }
                Err(e) => { self.io_err = Some(e); return None; }
            }
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        Some(b)
    }
}

/// A streamed ZIP archive (264-UPD-0058): holds only the checked central directory in memory and reads compressed data
/// in `STREAM_CHUNK` pieces from a `Source`.
pub struct StreamArchive {
    central: Vec<u8>,
    directory: u64,
    count: usize,
    limits: Limits,
}

impl StreamArchive {
    /// Reads the archive's tail and central directory from `source` and checks every entry against `limits`.
    pub fn open(source: &mut dyn Source, limits: Limits) -> Result<Self, Error> {
        let total_len = source.len();
        if total_len < EOCD_LEN as u64 { return Err(Error::Malformed); }
        let tail_len = total_len.min((EOCD_LEN + 0xFFFF) as u64) as usize;
        let tail_start = total_len - tail_len as u64;
        let mut tail = vec![0u8; tail_len];
        source.read_at(tail_start, &mut tail)?;
        let eocd_in_tail = find_eocd(&tail)?;
        let eocd = tail_start + eocd_in_tail as u64;
        let (disk, cd_disk) = (u16_at(&tail, eocd_in_tail + 4).ok_or(Error::Malformed)?, u16_at(&tail, eocd_in_tail + 6).ok_or(Error::Malformed)?);
        let (here, count) = (u16_at(&tail, eocd_in_tail + 8).ok_or(Error::Malformed)?, u16_at(&tail, eocd_in_tail + 10).ok_or(Error::Malformed)?);
        let (size, offset) = (u32_at(&tail, eocd_in_tail + 12).ok_or(Error::Malformed)?, u32_at(&tail, eocd_in_tail + 16).ok_or(Error::Malformed)?);
        drop(tail);
        if count == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF { return Err(Error::Unsupported); }
        if disk != 0 || cd_disk != 0 || here != count { return Err(Error::Unsupported); }
        let (directory, cd_size) = (offset as u64, size as u64);
        let end = directory.checked_add(cd_size).ok_or(Error::Malformed)?;
        if end > eocd { return Err(Error::Malformed); }
        if count as usize > limits.entries || cd_size as usize > CENTRAL_MAX { return Err(Error::Limit); }
        let mut central = vec![0u8; cd_size as usize];
        source.read_at(directory, &mut central)?;
        check_central(&central, count as usize, &limits)?;
        Ok(Self { central, directory, count: count as usize, limits })
    }

    pub fn len(&self) -> usize { self.count }
    pub fn is_empty(&self) -> bool { self.count == 0 }

    /// The entries in directory order.
    pub fn entries(&self) -> impl Iterator<Item = Entry<'_>> + '_ {
        let mut at = 0;
        (0..self.count).map(move |_| {
            let (e, next) = entry_in(&self.central, at, &self.limits).expect("checked by open");
            at = next;
            e
        })
    }

    /// The entry named `name`.
    pub fn find(&self, name: &str) -> Option<Entry<'_>> { self.entries().find(|e| e.name == name) }

    /// Streams `entry` from `source` to `sink` in bounded chunks and verifies its size and CRC-32 at the end.
    pub fn read(&self, source: &mut dyn Source, entry: &Entry<'_>, sink: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), Error> {
        let at = entry.local;
        if at >= self.directory { return Err(Error::Malformed); }
        let mut lh = [0u8; LOCAL_LEN];
        source.read_at(at, &mut lh)?;
        if u32_at(&lh, 0) != Some(LOCAL) { return Err(Error::Malformed); }
        let method = u16_at(&lh, 8).ok_or(Error::Malformed)?;
        let name_len = u16_at(&lh, 26).ok_or(Error::Malformed)? as usize;
        let extra_len = u16_at(&lh, 28).ok_or(Error::Malformed)? as usize;
        if method != entry.method || name_len != entry.name.len() { return Err(Error::Malformed); }
        let mut local_name = vec![0u8; name_len];
        source.read_at(at + LOCAL_LEN as u64, &mut local_name)?;
        if local_name.as_slice() != entry.name.as_bytes() { return Err(Error::Malformed); }
        drop(local_name);
        let start = at.checked_add((LOCAL_LEN + name_len + extra_len) as u64).ok_or(Error::Malformed)?;
        let end = start.checked_add(entry.compressed).ok_or(Error::Malformed)?;
        if end > self.directory { return Err(Error::Malformed); }
        let (mut crc, mut produced, mut over, mut stopped) = (0u32, 0u64, false, false);
        let mut feed = |piece: &[u8]| -> bool {
            produced += piece.len() as u64;
            if produced > entry.size { over = true; return false; }
            crc = crc32_update(crc, piece);
            if !sink(piece) { stopped = true; return false; }
            true
        };
        match entry.method {
            0 => {
                if entry.compressed == 0 {
                    feed(&[]);
                } else {
                    let mut buf = vec![0u8; STREAM_CHUNK.min(entry.compressed as usize)];
                    let mut pos = start;
                    while pos < end {
                        let want = ((end - pos) as usize).min(buf.len());
                        source.read_at(pos, &mut buf[..want])?;
                        pos += want as u64;
                        if !feed(&buf[..want]) { break; }
                    }
                }
            }
            _ => {
                let cap = STREAM_CHUNK.min((entry.compressed as usize).max(1));
                let mut win = Windowed { source, at: start, end, buf: vec![0u8; cap], pos: 0, filled: 0, io_err: None };
                let res = crate::inflate::inflate_from(&mut win, &mut feed);
                if let Some(e) = win.io_err { return Err(e); }
                if res.is_err() && !over && !stopped { return Err(Error::Corrupt); }
            }
        }
        if stopped { return Err(Error::Sink); }
        if over || produced != entry.size || crc != entry.crc32 { return Err(Error::Corrupt); }
        Ok(())
    }
}
