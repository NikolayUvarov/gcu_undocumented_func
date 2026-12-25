//! What a worker is asked of a picture or a video, and how it answers (267-APP-0336). An answer is trusted no more than the
//! file it was made of: what it says is checked before anything is shown of it. No system calls: tests/gallery_host.rs.
use crate::exif::{self, Exif};
use crate::movie::Movie;
use crate::picture::{draw, room, Drawn};
use crate::turn::Turn;
use alloc::string::String;
use alloc::vec::Vec;

/// The question, in a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The picture in the bytes, shrunk to fit in so many dots across and down: as it is stored or, `upright`, as it is
    /// seen when it lies as its camera says.
    Picture { most: (usize, usize), upright: bool },
    /// Where the frames and the sound of a video are, whose file is so long.
    Index { length: usize },
}

impl Ask {
    pub fn word(self) -> u64 {
        match self {
            Ask::Picture { most, upright } => { let side = |side: usize| side.min(0xFFFF) as u64; side(most.0) << 32 | side(most.1) << 8 | (upright as u64) << 1 }
            Ask::Index { length } => (length as u64) << 8 | 1,
        }
    }
    pub fn of_word(word: u64) -> Self {
        if word & 1 == 1 { return Ask::Index { length: (word >> 8) as usize }; }
        Ask::Picture { most: ((word >> 32) as usize & 0xFFFF, (word >> 8) as usize & 0xFFFF), upright: word & 2 != 0 }
    }
}

/// An answer begins with so many bytes that say what it is; the dots, 0xRRGGBB, or the index come after them.
pub const HEAD: usize = 256;
const PICTURE: u32 = 0x5049_4354;
const INDEX: u32 = 0x494E_4458;
const REFUSED: u32 = 0x5245_4655;
/// What a picture is.
const KINDS: [&str; 4] = ["JPEG", "PROGRESSIVE JPEG", "PNG", "BMP"];
/// The largest side of one, and the most bytes and characters of a text in the head.
const LIMIT: usize = 16_384;
const TEXT: usize = 160;
/// Where in the head a picture's camera is told, and why there is none.
const CAMERA: usize = 64;
const WHY: usize = 8;
/// What is said of an answer that cannot be one.
pub const BROKEN: &str = "its reader broke off: it is damaged";

/// What a worker answers.
pub enum Answer<'a> { Picture { data: &'a [u8], most: (usize, usize), under: u32, exif: Exif }, Index(Vec<u8>), Refused(&'static str) }

/// Answers a question about `data`; what is clear in a picture is `under`, and `open` opens a video's file of so many bytes.
pub fn answer(ask: Ask, data: &[u8], under: u32, open: impl FnOnce(usize) -> Result<Movie, &'static str>) -> Answer<'_> {
    match ask {
        Ask::Picture { most, upright } => { let exif = exif::read(data); Answer::Picture { data, most: if upright { exif.turn.size(most) } else { most }, under, exif } }
        Ask::Index { length } => open(length).map_or_else(Answer::Refused, |movie| Answer::Index(movie.packed())),
    }
}

fn set(out: &mut [u8], at: usize, value: u32) { out[at * 4..][..4].copy_from_slice(&value.to_le_bytes()); }
fn word(bytes: &[u8], at: usize) -> u32 { bytes.get(at * 4..at * 4 + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
fn words(head: &mut [u8], from: usize, values: &[u32]) { for (i, &value) in values.iter().enumerate() { set(head, from + i, value); } }

fn refuse(head: &mut [u8], why: &str) {
    let len = why.len().min(TEXT);
    words(head, 0, &[REFUSED, len as u32]);
    head[WHY..WHY + len].copy_from_slice(&why.as_bytes()[..len]);
}

impl Answer<'_> {
    /// The bytes it takes.
    pub fn length(&self) -> usize { HEAD + match self { Answer::Picture { data, most, .. } => room(data, *most).map_or(0, |dots| dots * 4), Answer::Index(index) => index.len(), Answer::Refused(_) => 0 } }

    /// Writes it into just as many, which begin where a dot may.
    pub fn put(&self, out: &mut [u8]) {
        let (head, rest) = out.split_at_mut(HEAD);
        match self {
            Answer::Refused(why) => refuse(head, why),
            Answer::Index(index) => { set(head, 0, INDEX); rest.copy_from_slice(index); }
            Answer::Picture { data, most, under, exif } => {
                // Any four bytes are a dot.
                let dots = unsafe { rest.align_to_mut::<u32>() }.1;
                match draw(data, *under, *most, dots, &mut || {}) {
                    Ok(Drawn { kind, stored, coarse, width, height }) => {
                        let kind = KINDS.iter().position(|&one| one == kind).unwrap_or(0);
                        words(head, 0, &[PICTURE, kind as u32, coarse as u32, stored.0 as u32, stored.1 as u32, width as u32, height as u32, exif.turn.quarters as u32 | (exif.turn.mirrored as u32) << 2, exif.camera.len() as u32]);
                        if let Some(((year, month, day), (hour, minute, second))) = exif.taken { words(head, 9, &[year, month, day, hour, minute, second]); }
                        head[CAMERA..CAMERA + exif.camera.len()].copy_from_slice(exif.camera.as_bytes());
                    }
                    Err(why) => refuse(head, why),
                }
            }
        }
    }
}

/// What a picture's answer says of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen { pub kind: &'static str, pub stored: (usize, usize), pub coarse: bool, pub width: usize, pub height: usize, pub exif: Exif }

// The text of the head there, if it is one that can be shown.
fn text(bytes: &[u8], at: usize, len: usize) -> Option<&str> { if len > TEXT { return None; } core::str::from_utf8(bytes.get(at..at + len)?).ok().filter(|text| !text.contains(char::is_control)) }

// The answer to what was asked, or why there is none.
fn told(bytes: &[u8], what: u32) -> Result<(), String> {
    match word(bytes, 0) {
        _ if bytes.len() < HEAD => Err(String::from(BROKEN)),
        kind if kind == what => Ok(()),
        REFUSED => Err(String::from(text(bytes, WHY, word(bytes, 1) as usize).filter(|why| !why.is_empty()).unwrap_or(BROKEN))),
        _ => Err(String::from(BROKEN)),
    }
}

/// The picture answered, or why it cannot be read.
pub fn picture(bytes: &[u8]) -> Result<Seen, String> {
    told(bytes, PICTURE)?;
    seen(bytes).ok_or_else(|| String::from(BROKEN))
}
fn seen(bytes: &[u8]) -> Option<Seen> {
    let at = |i: usize| word(bytes, i);
    let (stored, width, height) = ((at(3) as usize, at(4) as usize), at(5) as usize, at(6) as usize);
    let turn = Turn { mirrored: at(7) & 4 != 0, quarters: (at(7) & 3) as u8 };
    let taken = exif::moment((at(9), at(10), at(11)), (at(12), at(13), at(14)));
    let fits = |side: usize, of: usize| side > 0 && side <= of && of <= LIMIT;
    if !fits(width, stored.0) || !fits(height, stored.1) || bytes.len() < HEAD + width * height * 4 { return None; }
    Some(Seen { kind: KINDS.get(at(1) as usize)?, stored, coarse: at(2) != 0, width, height, exif: Exif { turn, taken, camera: String::from(text(bytes, CAMERA, at(8) as usize)?) } })
}

/// The dots of a picture answered, row by row.
pub fn dots<'a>(bytes: &'a [u8], seen: &Seen) -> &'a [u32] {
    // Any four bytes are a dot, and an answer begins where one may.
    let dots = unsafe { bytes[HEAD..].align_to::<u32>() }.1;
    &dots[..seen.width * seen.height]
}

/// The index of a video answered, or why it cannot be read.
pub fn index(bytes: &[u8]) -> Result<Movie, String> {
    told(bytes, INDEX)?;
    Movie::unpacked(&bytes[HEAD..]).ok_or_else(|| String::from(BROKEN))
}
