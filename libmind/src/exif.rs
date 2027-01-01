//! What a camera wrote beside a JPEG's picture (EXIF 2.3, a TIFF directory in the APP1 segment) or a WebP's (000-APP-0391: in
//! a chunk of its own, mostly after the picture): how it was held, when it was taken and which one it is (267-APP-0281). A
//! damaged one says nothing. For `gallery` and `write`. No system calls: tests/gallery_host.rs.
use alloc::string::String;

/// The day (year, month, day) and the time (hour, minute, second).
pub type When = ((u32, u32, u32), (u32, u32, u32));

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exif { pub turn: Turn, pub taken: Option<When>, pub camera: String }

/// The most characters taken of the camera's name.
const NAME: usize = 40;

struct Tiff<'a> { data: &'a [u8], big: bool }

impl<'a> Tiff<'a> {
    fn u16(&self, at: usize) -> Option<u32> { let b = self.data.get(at..at.checked_add(2)?)?; Some(if self.big { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) } as u32) }
    fn u32(&self, at: usize) -> Option<u32> { let b = self.data.get(at..at.checked_add(4)?)?; Some(if self.big { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }) }

    /// Where the entry `tag` of the directory at `dir` is.
    fn entry(&self, dir: usize, tag: u32) -> Option<usize> {
        let count = self.u16(dir)? as usize;
        (0..count).map(|i| dir + 2 + i * 12).find(|&at| self.u16(at) == Some(tag))
    }
    /// A number of 16 or 32 bits.
    fn number(&self, dir: usize, tag: u32) -> Option<u32> { let at = self.entry(dir, tag)?; match self.u16(at + 2)? { 3 => self.u16(at + 8), 4 => self.u32(at + 8), _ => None } }
    fn text(&self, dir: usize, tag: u32) -> Option<&'a str> {
        let at = self.entry(dir, tag)?;
        let len = self.u32(at + 4)? as usize;
        if self.u16(at + 2)? != 2 { return None; }
        let from = if len <= 4 { at + 8 } else { self.u32(at + 8)? as usize };
        let bytes = self.data.get(from..from.checked_add(len)?)?;
        core::str::from_utf8(bytes.split(|&b| b == 0).next()?).ok().map(str::trim)
    }
}

// `2026:12:24 10:11:12`; a camera with no clock writes zeros or blanks.
fn when(text: &str) -> Option<When> {
    let mut parts = text.split([':', ' ']).map(|part| part.parse::<u32>().ok());
    let mut next = || parts.next().flatten();
    moment((next()?, next()?, next()?), (next()?, next()?, next()?))
}

/// The day and the time, if there is such a one.
pub fn moment(day: (u32, u32, u32), time: (u32, u32, u32)) -> Option<When> {
    ((1..=9999).contains(&day.0) && (1..=12).contains(&day.1) && (1..=31).contains(&day.2) && time.0 < 24 && time.1 < 60 && time.2 < 61).then_some((day, time))
}

// What a WebP's file has of it.
fn chunk(mut data: &[u8]) -> Option<&[u8]> {
    loop {
        let length = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize;
        if data.starts_with(b"EXIF") { return data[8..].get(..length); }
        data = data[8..].get(length.checked_add(length % 2)?..)?;
    }
}

/// Whether `head`, the beginning of a WebP, says that its file has this too, behind what is here.
pub fn behind(head: &[u8]) -> bool { head.starts_with(b"RIFF") && head.get(8..16) == Some(b"WEBPVP8X") && head.get(20).is_some_and(|has| has & 8 != 0) && chunk(&head[12..]).is_none() }

/// What `data`, a JPEG or its beginning or a whole WebP, says of itself.
pub fn read(data: &[u8]) -> Exif {
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") { return chunk(&data[12..]).and_then(|tiff| parse(tiff.strip_prefix(b"Exif\0\0").unwrap_or(tiff))).unwrap_or_default(); }
    let mut at = 2;
    if !data.starts_with(&[0xFF, 0xD8]) { return Exif::default(); }
    while let Some(&[0xFF, marker, high, low]) = data.get(at..at + 4) {
        let len = u16::from_be_bytes([high, low]) as usize;
        // The picture begins, and nothing of this kind comes after.
        if marker == 0xDA || len < 2 { break; }
        let Some(body) = data.get(at + 4..at + 2 + len) else { break };
        if let (0xE1, Some(tiff)) = (marker, body.strip_prefix(b"Exif\0\0")) { return parse(tiff).unwrap_or_default(); }
        at += 2 + len;
    }
    Exif::default()
}

fn parse(data: &[u8]) -> Option<Exif> {
    let tiff = Tiff { data, big: match data.get(..2)? { b"MM" => true, b"II" => false, _ => return None } };
    if tiff.u16(2)? != 42 { return None; }
    let dir = tiff.u32(4)? as usize;
    let inner = tiff.number(dir, 0x8769).map(|at| at as usize);
    let taken = inner.and_then(|inner| tiff.text(inner, 0x9003)).or_else(|| tiff.text(dir, 0x132)).and_then(when);
    let (make, model) = (tiff.text(dir, 0x10F).unwrap_or(""), tiff.text(dir, 0x110).unwrap_or(""));
    // Many models begin with their maker's name.
    let mut camera = String::new();
    if !model.starts_with(make) || model.is_empty() { camera.push_str(make); if !make.is_empty() && !model.is_empty() { camera.push(' '); } }
    camera.push_str(model);
    let camera = camera.chars().filter(|ch| !ch.is_control()).take(NAME).collect();
    Some(Exif { turn: Turn::of(tiff.number(dir, 0x112).unwrap_or(1)), taken, camera })
}

/// How a picture lies against how it is stored, as its camera says or the user asks: mirrored left to right first, then
/// turned clockwise by so many quarters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn { pub mirrored: bool, pub quarters: u8 }

/// Where in what is stored the pixel shown at (x, y) is: at `first` + x * `across` + y * `down`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way { pub first: isize, pub across: isize, pub down: isize }

impl Turn {
    /// EXIF's orientation, 1 to 8; any other is none.
    pub fn of(orientation: u32) -> Self {
        let (mirrored, quarters) = match orientation { 2 => (true, 0), 3 => (false, 2), 4 => (true, 2), 5 => (true, 3), 6 => (false, 1), 7 => (true, 1), 8 => (false, 3), _ => (false, 0) };
        Self { mirrored, quarters }
    }

    /// Turned on, clockwise.
    pub fn on(self, quarters: u8) -> Self { Self { quarters: (self.quarters + quarters) & 3, ..self } }

    /// The size shown of one stored, and the other way round.
    pub fn size(self, (w, h): (usize, usize)) -> (usize, usize) { if self.quarters & 1 == 1 { (h, w) } else { (w, h) } }

    /// The way through a picture stored in rows of `w` pixels, `h` of them.
    pub fn way(self, (w, h): (usize, usize)) -> Way {
        let (w, h) = (w as isize, h as isize);
        // The column and the row stored of the first pixel shown, and what a step across and one down add to them.
        let (mut column, row) = match self.quarters & 3 { 0 => ((0, 1, 0), (0, 0, 1)), 1 => ((0, 0, 1), (h - 1, -1, 0)), 2 => ((w - 1, -1, 0), (h - 1, 0, -1)), _ => ((w - 1, 0, -1), (0, 1, 0)) };
        if self.mirrored { column = (w - 1 - column.0, -column.1, -column.2); }
        Way { first: row.0 * w + column.0, across: row.1 * w + column.1, down: row.2 * w + column.2 }
    }
}
