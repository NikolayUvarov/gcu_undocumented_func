//! What a worker is asked of a picture or a video, and how it answers (267-APP-0336). An answer is trusted no more than the
//! file it was made of: what it says is checked before anything is shown of it. No system calls: tests/gallery_host.rs.
use crate::exif::{self, Exif, Turn};
use crate::movie::Movie;
use crate::moving::{self, Stage};
use crate::picture::{draw, room, shrink, shrunk, Drawn};
use alloc::string::String;
use alloc::vec::Vec;

/// The question, in a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The picture in the bytes, shrunk to fit in so many dots across and down: as it is stored or, `upright`, as it is
    /// seen when it lies as its camera says.
    Picture { most: (usize, usize), upright: bool },
    /// The picture `at` of the moving GIF or WebP in the bytes, 0 the first, with those before it that are seen under it, shrunk so.
    Moving { most: (usize, usize), at: usize },
    /// Where the frames and the sound of a video are, whose file is so long.
    Index { length: usize },
}

impl Ask {
    pub fn word(self) -> u64 {
        let side = |side: usize| side.min(0xFFFF) as u64;
        match self {
            Ask::Picture { most, upright } => side(most.0) << 32 | side(most.1) << 8 | (upright as u64) << 1,
            Ask::Moving { most, at } => side(most.0) << 48 | side(most.1) << 32 | (at.min(MOST) as u64) << 8 | 4,
            Ask::Index { length } => (length as u64) << 8 | 1,
        }
    }
    pub fn of_word(word: u64) -> Self {
        if word & 1 == 1 { return Ask::Index { length: (word >> 8) as usize }; }
        if word & 4 != 0 { return Ask::Moving { most: ((word >> 48) as usize, (word >> 32) as usize & 0xFFFF), at: (word >> 8) as usize & MOST }; }
        Ask::Picture { most: ((word >> 32) as usize & 0xFFFF, (word >> 8) as usize & 0xFFFF), upright: word & 2 != 0 }
    }
}

/// An answer begins with so many bytes that say what it is; the dots, 0xRRGGBB, or the index come after them.
pub const HEAD: usize = 256;
const PICTURE: u32 = 0x5049_4354;
const INDEX: u32 = 0x494E_4458;
const REFUSED: u32 = 0x5245_4655;
/// What a picture is.
const KINDS: [&str; 6] = ["JPEG", "PROGRESSIVE JPEG", "PNG", "BMP", "GIF", "WEBP"];
/// Those from here on may move.
const GIF: usize = 4;
/// The most pictures of a moving one that are counted, the most dots of one, and what is said of a larger one.
const MOST: usize = 0xFF_FFFF;
const STAGE: usize = 1 << 23;
/// The largest side of one, and the most bytes and characters of a text in the head.
const LIMIT: usize = 16_384;
const TEXT: usize = 160;
/// Where in the head a picture's camera is told, and why there is none.
const CAMERA: usize = 64;
/// Which of its words tell of a moving picture: how many pictures it has, how often they are shown again (0 for ever, `ONCE` not
/// at all), and how long this one is shown, in milliseconds.
const MOVES: usize = 56;
const ONCE: u32 = u32::MAX;
const WHY: usize = 8;
/// What is said of an answer that cannot be one.
pub const BROKEN: &str = "its reader broke off: it is damaged";

/// What a worker answers.
pub enum Answer<'a> { Picture { data: &'a [u8], most: (usize, usize), under: u32, exif: Exif }, Moving { kind: usize, stage: &'a Stage, most: (usize, usize), of: (usize, Option<u16>), pause: u32 }, Index(Vec<u8>), Refused(&'static str) }

/// Answers a question about `data`; what is clear in a picture is `under`, `stage` is that of the moving picture asked for before,
/// and `open` opens a video's file of so many bytes.
pub fn answer<'a>(ask: Ask, data: &'a [u8], under: u32, stage: &'a mut Option<Stage>, open: impl FnOnce(usize) -> Result<Movie, &'static str>) -> Answer<'a> {
    match ask {
        Ask::Moving { most, at } => {
            let shown = match stage.take().map_or_else(|| Stage::new(data, under, STAGE), Ok) { Ok(new) => stage.insert(new).show(data, at), Err(why) => Err(why) };
            match (shown, stage) { (Ok(pause), Some(stage)) => Answer::Moving { kind: GIF + usize::from(data.starts_with(b"RIFF")), stage, most, of: moving::count(data), pause }, (shown, _) => Answer::Refused(shown.err().unwrap_or(BROKEN)) }
        }
        Ask::Picture { most, upright } => { let exif = exif::read(data); Answer::Picture { data, most: if upright { exif.turn.size(most) } else { most }, under, exif } }
        Ask::Index { length } => open(length).map_or_else(Answer::Refused, |movie| Answer::Index(movie.packed())),
    }
}

fn set(out: &mut [u8], at: usize, value: u32) { out[at * 4..][..4].copy_from_slice(&value.to_le_bytes()); }
fn word(bytes: &[u8], at: usize) -> u32 { bytes.get(at * 4..at * 4 + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
fn words(head: &mut [u8], from: usize, values: &[u32]) { for (i, &value) in values.iter().enumerate() { set(head, from + i, value); } }

fn moves(head: &mut [u8], (of, repeats): (usize, Option<u16>), pause: u32) { words(head, MOVES, &[of.min(MOST) as u32, repeats.map_or(ONCE, u32::from), pause]); }

fn refuse(head: &mut [u8], why: &str) {
    let len = why.len().min(TEXT);
    words(head, 0, &[REFUSED, len as u32]);
    head[WHY..WHY + len].copy_from_slice(&why.as_bytes()[..len]);
}

impl Answer<'_> {
    /// The bytes it takes.
    pub fn length(&self) -> usize { HEAD + match self { Answer::Picture { data, most, .. } => room(data, *most).map_or(0, |dots| dots * 4), Answer::Moving { stage, most, .. } => { let (w, h) = shrunk((stage.width, stage.height), *most); w * h * 4 }, Answer::Index(index) => index.len(), Answer::Refused(_) => 0 } }

    /// Writes it into just as many, which begin where a dot may.
    pub fn put(&self, out: &mut [u8]) {
        let (head, rest) = out.split_at_mut(HEAD);
        match self {
            Answer::Refused(why) => refuse(head, why),
            Answer::Index(index) => { set(head, 0, INDEX); rest.copy_from_slice(index); }
            Answer::Moving { kind, stage, most, of, pause } => match shrink(&stage.dots, (stage.width, stage.height), *most, unsafe { rest.align_to_mut::<u32>() }.1) {
                Ok((width, height)) => { words(head, 0, &[PICTURE, *kind as u32, 0, stage.width as u32, stage.height as u32, width as u32, height as u32]); moves(head, *of, *pause); }
                Err(why) => refuse(head, why),
            },
            Answer::Picture { data, most, under, exif } => {
                // Any four bytes are a dot.
                let dots = unsafe { rest.align_to_mut::<u32>() }.1;
                match draw(data, *under, *most, dots, &mut || {}) {
                    Ok(Drawn { kind, stored, coarse, width, height }) => {
                        let kind = KINDS.iter().position(|&one| one == kind).unwrap_or(0);
                        words(head, 0, &[PICTURE, kind as u32, coarse as u32, stored.0 as u32, stored.1 as u32, width as u32, height as u32, exif.turn.quarters as u32 | (exif.turn.mirrored as u32) << 2, exif.camera.len() as u32]);
                        if let Some(((year, month, day), (hour, minute, second))) = exif.taken { words(head, 9, &[year, month, day, hour, minute, second]); }
                        head[CAMERA..CAMERA + exif.camera.len()].copy_from_slice(exif.camera.as_bytes());
                        if kind >= GIF && stored.0 * stored.1 <= STAGE { moves(head, moving::count(data), moving::pause(data)); }
                    }
                    Err(why) => refuse(head, why),
                }
            }
        }
    }
}

/// What a picture's answer says of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub kind: &'static str, pub stored: (usize, usize), pub coarse: bool, pub width: usize, pub height: usize, pub exif: Exif,
    /** Of one that can be shown moving: how many pictures it has, how often they are shown again, and how long this one is. */ pub of: usize, pub repeats: Option<u16>, pub pause: u32,
}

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
    // Longer than a file can say is not believed.
    let (of, repeats, pause) = (at(MOVES) as usize & MOST, u16::try_from(at(MOVES + 1)).ok(), at(MOVES + 2).min(0xFF_FFFF));
    Some(Seen { of, repeats, pause, kind: KINDS.get(at(1) as usize)?, stored, coarse: at(2) != 0, width, height, exif: Exif { turn, taken, camera: String::from(text(bytes, CAMERA, at(8) as usize)?) } })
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
