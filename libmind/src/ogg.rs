//! Ogg pages and the packets of one logical stream (RFC 3533), read from bytes in memory (268-APP-0257). A page whose
//! CRC or header is wrong is passed as junk; a page missing from the stream's sequence drops the packet it cut, and the
//! next packet says so, so a decoder can tell a gap from a whole stream.
use alloc::string::String;
use alloc::vec::Vec;

/// A page whose first packet continues one from the page before.
pub const CONTINUED: u8 = 1;
/// The first page of a logical stream.
pub const FIRST: u8 = 2;
/// The last page of a logical stream.
pub const LAST: u8 = 4;

/// One page, checked.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub at: usize,
    pub flags: u8,
    /// The position its codec gives the last packet completed on it; -1 when none is.
    pub granule: i64,
    pub serial: u32,
    pub sequence: u32,
    pub lacing: &'a [u8],
    pub body: &'a [u8],
}

impl Page<'_> {
    /// Where the page after it starts.
    pub fn end(&self) -> usize { self.at + 27 + self.lacing.len() + self.body.len() }
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u32) << 24;
        let mut k = 0;
        while k < 8 { c = if c & 0x8000_0000 != 0 { c << 1 ^ 0x04C1_1DB7 } else { c << 1 }; k += 1; }
        table[i] = c;
        i += 1;
    }
    table
}
static CRC: [u32; 256] = crc_table();

/// Ogg's CRC-32: polynomial 0x04C11DB7, not reflected, from `crc`, no final inversion.
pub fn crc32(crc: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(crc, |c, &b| c << 8 ^ CRC[((c >> 24) as u8 ^ b) as usize])
}

/// The page at `at`, if its header, sizes and CRC are right.
pub fn page(bytes: &[u8], at: usize) -> Option<Page<'_>> {
    let head = bytes.get(at..at.checked_add(27)?)?;
    if &head[..4] != b"OggS" || head[4] != 0 { return None; }
    let count = head[26] as usize;
    let lacing = bytes.get(at + 27..at + 27 + count)?;
    let size: usize = lacing.iter().map(|&l| l as usize).sum();
    let body = bytes.get(at + 27 + count..at + 27 + count + size)?;
    let stored = u32::from_le_bytes([head[22], head[23], head[24], head[25]]);
    let mut crc = crc32(0, &head[..22]);
    crc = crc32(crc, &[0; 4]);
    crc = crc32(crc, &head[26..]);
    crc = crc32(crc, lacing);
    if crc32(crc, body) != stored { return None; }
    Some(Page {
        at,
        flags: head[5],
        granule: i64::from_le_bytes(head[6..14].try_into().ok()?),
        serial: u32::from_le_bytes(head[14..18].try_into().ok()?),
        sequence: u32::from_le_bytes(head[18..22].try_into().ok()?),
        lacing,
        body,
    })
}

/// The first good page at or after `at`.
pub fn find(bytes: &[u8], mut at: usize) -> Option<Page<'_>> {
    while at + 27 <= bytes.len() {
        match bytes[at..].windows(4).position(|w| w == b"OggS") {
            None => return None,
            Some(i) => at += i,
        }
        if let Some(p) = page(bytes, at) { return Some(p); }
        at += 1;
    }
    None
}

/// Where the next link of a chained file begins (RFC 3533 section 4: whole streams one after another), looking from `at`
/// in the link before it; `first`: `at` is that link's own first page (268-APP-0266).
pub fn next_link(bytes: &[u8], mut at: usize, mut first: bool) -> Option<usize> {
    while let Some(p) = find(bytes, at) {
        if p.flags & FIRST == 0 { first = false; } else if !first { return Some(p.at); }
        at = p.end();
    }
    None
}

/// What the reader knows of one packet.
#[derive(Clone, Copy, Default)]
pub struct Packet {
    /// Its length in bytes.
    pub length: usize,
    /// Its first two bytes (zeros past its end).
    pub head: [u8; 2],
    /// Its page's granule position when it is the last packet completed on that page.
    pub granule: Option<i64>,
    /// Where the page it begins on starts.
    pub page: usize,
    /// It ends on the stream's last page.
    pub last: bool,
    /// A page of the stream was lost, or a packet dropped, since the packet before it.
    pub gap: bool,
}

/// The packets of the logical stream `serial`, in order, from a page boundary. Clone it to keep a place.
#[derive(Clone)]
pub struct Packets {
    serial: u32,
    /// Where the next page is looked for.
    next: usize,
    /// The page being read, checked: where it starts, its lacing count, its granule, and the lacing index where its
    /// last completed packet ends.
    page: Option<(usize, usize, i64, Option<usize>, bool)>,
    segment: usize,
    offset: usize,
    sequence: Option<u32>,
    /// A packet is being read across pages.
    partial: bool,
    /// The page's first packet continues one that was not read; its bytes are dropped.
    drop_continued: bool,
    gap: bool,
    /// A page after the stream's first ones was read: a first page now begins another link of a chained file.
    begun: bool,
    ended: bool,
    current: Packet,
    /// The longest packet kept; a longer one is dropped and counted.
    pub limit: usize,
    /// Pages of the stream lost (a sequence number skipped) and packets dropped as too long.
    pub lost: u32,
    /// Bytes that were not part of a good page.
    pub junk: usize,
}

impl Packets {
    /// Packets of stream `serial` from the page at `at`.
    pub fn new(serial: u32, at: usize, limit: usize) -> Packets {
        Packets {
            serial, next: at, page: None, segment: 0, offset: 0, sequence: None, partial: false, drop_continued: false,
            gap: false, begun: false, ended: false, current: Packet::default(), limit, lost: 0, junk: 0,
        }
    }

    /// Goes on from the page at `at`; a packet continued onto it is dropped.
    pub fn seek(&mut self, at: usize) {
        self.next = at;
        self.page = None;
        self.sequence = None;
        self.partial = false;
        self.gap = false;
        self.ended = false;
    }

    /// Where the next page will be looked for once the current one is read.
    pub fn position(&self) -> usize { self.next }

    /// The next packet of the stream; its bytes go into `data` when given, and one longer than the limit is then dropped.
    /// None at the end of the stream or the bytes.
    pub fn next(&mut self, bytes: &[u8], data: Option<&mut Vec<u8>>) -> Option<Packet> {
        let limit = self.limit;
        match data {
            None => self.walk(bytes, usize::MAX, |_, _| {}),
            Some(data) => self.walk(bytes, limit, |first, part| {
                if first { data.clear(); }
                if data.len() + part.len() <= limit { data.extend_from_slice(part); }
            }),
        }
    }

    /// The next packet, of any length, handed to `sink` in parts; true comes with the first part of a packet, also when
    /// the one before it was cut off by a lost page and does not count.
    pub fn pour(&mut self, bytes: &[u8], sink: impl FnMut(bool, &[u8])) -> Option<Packet> { self.walk(bytes, usize::MAX, sink) }

    fn walk(&mut self, bytes: &[u8], limit: usize, mut sink: impl FnMut(bool, &[u8])) -> Option<Packet> {
        loop {
            let Some((start, count, granule, last, final_page)) = self.page else {
                if self.ended { return None; }
                self.load(bytes)?;
                continue;
            };
            let lacing = &bytes[start + 27..start + 27 + count];
            while self.segment < count {
                let l = lacing[self.segment] as usize;
                let at = start + 27 + count + self.offset;
                let seg = &bytes[at..at + l];
                let index = self.segment;
                self.segment += 1;
                self.offset += l;
                if self.drop_continued {
                    if l < 255 { self.drop_continued = false; }
                    continue;
                }
                let first = !self.partial;
                if first {
                    self.current = Packet { page: start, gap: core::mem::take(&mut self.gap), ..Packet::default() };
                    self.partial = true;
                }
                let have = self.current.length;
                for (k, &b) in seg.iter().enumerate().take(2usize.saturating_sub(have)) { self.current.head[have + k] = b; }
                self.current.length += l;
                sink(first, seg);
                if l < 255 {
                    self.partial = false;
                    if self.current.length > limit {
                        self.lost += 1;
                        self.gap = true;
                        continue;
                    }
                    self.current.granule = if last == Some(index) && granule != -1 { Some(granule) } else { None };
                    self.current.last = final_page;
                    return Some(self.current);
                }
            }
            self.page = None;
        }
    }

    /// Reads the stream's next good page; None at the end of the bytes.
    fn load(&mut self, bytes: &[u8]) -> Option<()> {
        loop {
            let Some(p) = find(bytes, self.next) else {
                self.junk += bytes.len().saturating_sub(self.next);
                self.next = bytes.len();
                return None;
            };
            self.junk += p.at - self.next;
            if p.flags & FIRST == 0 { self.begun = true; } else if self.begun {
                (self.next, self.ended) = (p.at, true);
                return None;
            }
            self.next = p.end();
            if p.serial != self.serial { continue; }
            if let Some(expected) = self.sequence {
                if p.sequence != expected {
                    self.lost += p.sequence.wrapping_sub(expected).min(1 << 16);
                    self.gap = true;
                    self.partial = false;
                }
            }
            self.sequence = Some(p.sequence.wrapping_add(1));
            if p.flags & CONTINUED != 0 {
                if !self.partial { self.drop_continued = true; }
            } else {
                self.drop_continued = false;
                if self.partial { self.partial = false; self.gap = true; }
            }
            if p.flags & LAST != 0 { self.ended = true; }
            let last = p.lacing.iter().rposition(|&l| l < 255);
            self.page = Some((p.at, p.lacing.len(), p.granule, last, p.flags & LAST != 0));
            self.segment = 0;
            self.offset = 0;
            return Some(());
        }
    }
}

/// The comments kept, by name: what a player shows, and the gains it may apply (268-APP-0262).
const KEPT: [&str; 9] = ["TITLE", "ARTIST", "ALBUM", "REPLAYGAIN_TRACK_GAIN", "REPLAYGAIN_TRACK_PEAK", "REPLAYGAIN_ALBUM_GAIN", "REPLAYGAIN_ALBUM_PEAK",
    "R128_TRACK_GAIN", "R128_ALBUM_GAIN"];

/// The comment a cover is in: a FLAC picture block in Base64.
const PICTURE: &[u8] = b"METADATA_BLOCK_PICTURE";

/// A stream's comments (Vorbis I section 5, RFC 7845 section 5.2): the first value of each name kept, up to 1 KiB of it.
/// Of a cover only its place is kept (268-APP-0264): the packets from the comment header on, and in that packet the first
/// byte of its Base64 and the length.
#[derive(Default)]
pub struct Comments { values: [Option<String>; KEPT.len()], picture: Option<(usize, usize)>, front: bool, header: Option<Packets> }

/// The most of one comment that is held: a name and 1 KiB of its value.
const COMMENT: usize = 1100;

/// What the bytes of a comment header being read are.
#[derive(Clone, Copy, PartialEq)]
enum Field { Magic, VendorLength, Vendor, Count, Length, Comment, Done }

/// A comment header read as it comes, in parts of any size: a cover among the comments may be megabytes long, and no
/// more than `COMMENT` bytes of it are held (268-APP-0263).
struct Reader<'m> { magic: &'m [u8], field: Field, left: usize, held: Vec<u8>, count: u32, at: usize, length: usize, tags: Comments }

impl<'m> Reader<'m> {
    fn new(magic: &'m [u8]) -> Self { Self { magic, field: Field::Magic, left: magic.len(), held: Vec::new(), count: 0, at: 0, length: 0, tags: Comments::default() } }

    /// None when it is not a comment header.
    fn push(&mut self, mut bytes: &[u8]) -> Option<()> {
        while self.field != Field::Done {
            let (part, rest) = bytes.split_at(self.left.min(bytes.len()));
            self.held.extend_from_slice(&part[..part.len().min(COMMENT - self.held.len())]);
            self.left -= part.len();
            self.at += part.len();
            bytes = rest;
            if self.left > 0 { break; }
            self.end()?;
            self.held.clear();
        }
        Some(())
    }

    // A field is whole: what follows it.
    fn end(&mut self) -> Option<()> {
        let word = || self.held.first_chunk::<4>().map(|word| u32::from_le_bytes(*word));
        (self.field, self.left) = match self.field {
            Field::Magic => { if self.held != self.magic { return None; } (Field::VendorLength, 4) }
            Field::VendorLength => (Field::Vendor, word()? as usize),
            Field::Vendor => (Field::Count, 4),
            Field::Count => { self.count = word()?; (Field::Length, 4) }
            Field::Length => { self.length = word()? as usize; (Field::Comment, self.length) }
            Field::Comment => { self.count -= 1; self.tags.take(&self.held, self.at - self.length, self.length); (Field::Length, 4) }
            Field::Done => return Some(()),
        };
        if self.field == Field::Length && self.count == 0 { self.field = Field::Done; }
        Some(())
    }
}

impl Comments {
    /// From the stream's next packet, a comment header that begins with `magic`; None when it is none, or is cut short.
    pub fn read(packets: &mut Packets, bytes: &[u8], magic: &[u8]) -> Option<Self> {
        let (mut reader, mut good, header) = (Reader::new(magic), Some(()), packets.clone());
        packets.pour(bytes, |first, part| {
            if first { (reader, good) = (Reader::new(magic), Some(())); }
            if good.is_some() { good = reader.push(part); }
        })?;
        good.filter(|()| reader.field == Field::Done).map(|()| Self { header: Some(header), ..reader.tags })
    }

    // One comment, NAME=value, `length` bytes from the header's byte `at`, its start held: kept when it is one of those
    // kept and the first of its name. Of the covers the first is taken, and a front cover (kind 3) rather than another.
    fn take(&mut self, comment: &[u8], at: usize, length: usize) {
        let Some(equals) = comment.iter().position(|&c| c == b'=') else { return };
        let (name, value) = (&comment[..equals], &comment[equals + 1..]);
        if name.eq_ignore_ascii_case(PICTURE) {
            let (mut start, mut text) = (Vec::new(), Base64::default());
            let front = value.iter().take(8).try_for_each(|&c| text.push(c, &mut start)).is_some() && start.starts_with(&[0, 0, 0, 3]);
            if self.picture.is_none() || front && !self.front { (self.picture, self.front) = (Some((at + equals + 1, length - equals - 1)), front); }
            return;
        }
        let Some(i) = KEPT.iter().position(|kept| kept.as_bytes().eq_ignore_ascii_case(name)) else { return };
        if self.values[i].is_none() { self.values[i] = Some(String::from_utf8_lossy(&value[..value.len().min(1024)]).into_owned()); }
    }

    /// The value of `name`, in any case.
    pub fn get(&self, name: &str) -> Option<String> { self.values[KEPT.iter().position(|kept| kept.eq_ignore_ascii_case(name))?].clone() }

    /// The cover's FLAC picture block, read from the comment header again; None when there is none, it is not Base64, or
    /// there is no memory for it.
    pub fn picture(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let ((from, length), mut packets) = (self.picture?, self.header.clone()?);
        let mut block = Vec::new();
        block.try_reserve_exact(length / 4 * 3 + 3).ok()?;
        let (mut at, mut text, mut good) = (0, Base64::default(), Some(()));
        packets.pour(bytes, |first, part| {
            if first { (at, text, good) = (0, Base64::default(), Some(())); block.clear(); }
            let within = |place: usize| place.saturating_sub(at).min(part.len());
            for &c in &part[within(from)..within(from + length)] { if good.is_some() { good = text.push(c, &mut block); } }
            at += part.len();
        })?;
        good.map(|()| block)
    }
}

/// Base64 (RFC 4648 section 4) as it comes, a character at a time.
#[derive(Default)]
struct Base64 { bits: u32, count: u32, padded: bool }

impl Base64 {
    /// None at a character that does not belong there.
    fn push(&mut self, c: u8, out: &mut Vec<u8>) -> Option<()> {
        let value = match c {
            b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63,
            b'=' => { self.padded = true; return Some(()); }
            _ => return None,
        };
        if self.padded { return None; }
        (self.bits, self.count) = (self.bits << 6 | value as u32, self.count + 6);
        if self.count >= 8 { self.count -= 8; out.push((self.bits >> self.count) as u8); }
        Some(())
    }
}
