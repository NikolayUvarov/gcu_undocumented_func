//! What a camera wrote beside a JPEG's picture (EXIF 2.3, a TIFF directory in the APP1 segment): how it was held, when it
//! was taken and which one it is (267-APP-0281). A damaged one says nothing. No system calls: tests/gallery_host.rs.
use crate::turn::Turn;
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

/// What `data`, a JPEG or its beginning, says of itself.
pub fn read(data: &[u8]) -> Exif {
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
