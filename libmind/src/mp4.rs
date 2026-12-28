//! The sound track of an MP4 file read from memory, for `play` (268-APP-0267): its codec and that codec's set-up, where
//! each packet lies and how long it lasts, and the tags iTunes writes. The atoms are those of Apple's QuickTime File Format,
//! which MP4 took over. Every table is read in place, so a file asks for no memory (MC-11.4), and one cut short gives the
//! packets that are left.

/// Why a file gives no sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { NotMp4, Fragmented, NoSound, Damaged }

impl Error {
    pub fn describe(self) -> &'static str {
        match self {
            Error::NotMp4 => "not an MP4 file",
            Error::Fragmented => "its sound is in fragments (a streamed MP4), which is not read",
            Error::NoSound => "an MP4 file with no sound track",
            Error::Damaged => "its MP4 atoms are damaged",
        }
    }
}

type Kind = [u8; 4];

fn u16_at(b: &[u8], at: usize) -> Option<u32> { Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as u32) }
fn u32_at(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?)) }
fn u64_at(b: &[u8], at: usize) -> Option<u64> { Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?)) }

/// The atoms that follow one another in `0`: the kind and the body of each. The last is cut to what there is, and the
/// walk ends at a size that cannot be.
#[derive(Clone, Copy)]
struct Atoms<'a>(&'a [u8]);

impl<'a> Iterator for Atoms<'a> {
    type Item = (Kind, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let b = self.0;
        let kind = b.get(4..8)?.try_into().ok()?;
        let (size, head) = match u32_at(b, 0)? { 0 => (b.len() as u64, 8), 1 => (u64_at(b, 8)?, 16), size => (size as u64, 8) };
        if size < head as u64 { self.0 = &[]; return None; }
        let end = size.min(b.len() as u64) as usize;
        self.0 = &b[end..];
        Some((kind, &b[head.min(end)..end]))
    }
}

fn find<'a>(bytes: &'a [u8], kind: &Kind) -> Option<&'a [u8]> { Atoms(bytes).find(|(k, _)| k == kind).map(|(_, body)| body) }
fn within<'a>(bytes: &'a [u8], path: &[&Kind]) -> Option<&'a [u8]> { path.iter().try_fold(bytes, |b, kind| find(b, kind)) }

/// The entries of `width` bytes in a table atom, those that are there: after the version, the flags and the count at `at`.
fn table(body: Option<&[u8]>, at: usize, width: usize) -> &[u8] {
    let Some(body) = body else { return &[] };
    let (Some(count), Some(rest)) = (u32_at(body, at), body.get(at + 4..)) else { return &[] };
    &rest[..(count as usize).min(rest.len() / width) * width]
}

/// The sound track.
#[derive(Clone, Copy)]
pub struct Sound<'a> {
    /// The codec's name, as `alac` or `mp4a`.
    pub codec: Kind,
    /// The codec's set-up: the body of the atom of the codec's name in the sample description, its version and flags first.
    pub setup: &'a [u8],
    /// Ticks in a second, those of `Packet::time`.
    pub scale: u32,
    /// Packets the track says it has.
    pub count: u32,
    packets: Packets<'a>,
}

/// One packet: its bytes, when it begins and how long it lasts, in the track's ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet<'a> { pub data: &'a [u8], pub time: u64, pub ticks: u32 }

/// The packets of a track in their order, up to the first that lies outside the file or its tables.
#[derive(Clone, Copy)]
pub struct Packets<'a> {
    bytes: &'a [u8],
    // Runs of packets as long as one another (count, ticks), and runs of chunks with as many packets (first chunk from 1,
    // packets, description), each from the next run on.
    times: &'a [u8], runs: &'a [u8],
    // Each packet's size, unless all are of `size`; and each chunk's place in the file, in 4 bytes or in 8.
    sizes: &'a [u8], size: u32, places: &'a [u8], wide: bool,
    count: u32, index: u32,
    time: u64, ticks: u32, alike: u32,
    chunk: usize, in_chunk: u32, left: u32, at: u64,
}

impl<'a> Iterator for Packets<'a> {
    type Item = Packet<'a>;
    fn next(&mut self) -> Option<Packet<'a>> {
        if self.index >= self.count { return None; }
        while self.alike == 0 {
            (self.alike, self.ticks) = (u32_at(self.times, 0)?, u32_at(self.times, 4)?);
            self.times = &self.times[8..];
        }
        while self.left == 0 {
            while u32_at(self.runs, 0).is_some_and(|first| first as usize <= self.chunk + 1) {
                self.in_chunk = u32_at(self.runs, 4)?;
                self.runs = &self.runs[12..];
            }
            self.at = if self.wide { u64_at(self.places, self.chunk * 8)? } else { u32_at(self.places, self.chunk * 4)? as u64 };
            (self.chunk, self.left) = (self.chunk + 1, self.in_chunk);
        }
        let size = if self.size > 0 { self.size } else { u32_at(self.sizes, self.index as usize * 4)? };
        let from = usize::try_from(self.at).ok()?;
        let data = self.bytes.get(from..from.checked_add(size as usize)?)?;
        let packet = Packet { data, time: self.time, ticks: self.ticks };
        self.at += size as u64;
        self.time += self.ticks as u64;
        (self.index, self.alike, self.left) = (self.index + 1, self.alike - 1, self.left - 1);
        Some(packet)
    }
}

impl<'a> Sound<'a> {
    fn new(bytes: &'a [u8], track: &'a [u8]) -> Option<Self> {
        let media = find(track, b"mdia")?;
        if find(media, b"hdlr")?.get(8..12)? != b"soun" { return None; }
        let header = find(media, b"mdhd")?;
        let scale = u32_at(header, if *header.first()? == 1 { 20 } else { 12 })?;
        let tables = within(media, &[b"minf", b"stbl"])?;
        let (codec, entry) = Atoms(find(tables, b"stsd")?.get(8..)?).next()?;
        // 8 bytes of any description, 20 of a sound's, and 16 more in QuickTime's version 1, whose set-up is in `wave`.
        let own = entry.get(28 + if u16_at(entry, 8)? == 1 { 16 } else { 0 }..).unwrap_or(&[]);
        let setup = find(own, &codec).or_else(|| within(own, &[b"wave", &codec])).unwrap_or(&[]);
        let (sizes, wide) = (find(tables, b"stsz")?, find(tables, b"co64"));
        let count = u32_at(sizes, 8)?;
        Some(Self { codec, setup, scale, count, packets: Packets {
            bytes, times: table(find(tables, b"stts"), 4, 8), runs: table(find(tables, b"stsc"), 4, 12),
            sizes: table(Some(sizes), 8, 4), size: u32_at(sizes, 4)?,
            places: if wide.is_some() { table(wide, 4, 8) } else { table(find(tables, b"stco"), 4, 4) }, wide: wide.is_some(),
            count, index: 0, time: 0, ticks: 0, alike: 0, chunk: 0, in_chunk: 0, left: 0, at: 0,
        } })
    }

    /// The track's packets from the first.
    pub fn packets(&self) -> Packets<'a> { self.packets }
}

/// A tag's value: its type (1 for UTF-8, 13 for JPEG, 14 for PNG) and its bytes.
type Value<'a> = (u32, &'a [u8]);

/// An MP4 file's sound and its tags.
#[derive(Clone, Copy)]
pub struct File<'a> { pub sound: Sound<'a>, items: &'a [u8] }

/// Whether `bytes` begin as an MP4 file does.
pub fn is_mp4(bytes: &[u8]) -> bool { bytes.get(4..8) == Some(b"ftyp") }

impl<'a> File<'a> {
    /// The first sound track of codec `wanted`, else the first of any.
    pub fn new(bytes: &'a [u8], wanted: &Kind) -> Result<Self, Error> {
        if !is_mp4(bytes) { return Err(Error::NotMp4); }
        let movie = find(bytes, b"moov").ok_or(Error::Damaged)?;
        let sounds = || Atoms(movie).filter(|(kind, _)| kind == b"trak").filter_map(|(_, track)| Sound::new(bytes, track));
        let sound = sounds().find(|sound| sound.codec == *wanted).or_else(|| sounds().next()).ok_or(Error::NoSound)?;
        if sound.count == 0 && find(movie, b"mvex").is_some() { return Err(Error::Fragmented); }
        // MP4's `meta` has a version and flags before its atoms, QuickTime's has not.
        let meta = within(movie, &[b"udta", b"meta"]).unwrap_or(&[]);
        let items = find(meta, b"ilst").or_else(|| find(meta.get(4..)?, b"ilst")).unwrap_or(&[]);
        Ok(Self { sound, items })
    }

    fn values(item: &'a [u8]) -> impl Iterator<Item = Value<'a>> { Atoms(item).filter(|(kind, _)| kind == b"data").filter_map(|(_, data)| Some((u32_at(data, 0)?, data.get(8..)?))) }

    // The first value of the first tag of `kind`.
    fn value(&self, kind: &Kind) -> Option<Value<'a>> { Self::values(find(self.items, kind)?).next() }

    /// The text of a tag by the name a Vorbis comment has: TITLE, ARTIST, ALBUM, or one of iTunes's free-form tags.
    pub fn tag(&self, name: &str) -> Option<&'a str> {
        let own: &[&Kind] = match name { "TITLE" => &[b"\xA9nam"], "ARTIST" => &[b"\xA9ART", b"aART"], "ALBUM" => &[b"\xA9alb"], _ => &[] };
        let free = || Atoms(self.items).filter(|(kind, _)| kind == b"----").map(|(_, item)| item)
            .find(|&item| find(item, b"name").and_then(|n| n.get(4..)).is_some_and(|n| n.eq_ignore_ascii_case(name.as_bytes())))
            .and_then(|item| Self::values(item).next());
        let (_, text) = own.iter().find_map(|kind| self.value(kind)).or_else(free).filter(|&(kind, _)| kind <= 1)?;
        core::str::from_utf8(text).ok()
    }

    /// The first cover, a JPEG or a PNG.
    pub fn picture(&self) -> Option<&'a [u8]> { self.value(b"covr").map(|(_, data)| data).filter(|data| !data.is_empty()) }
}
