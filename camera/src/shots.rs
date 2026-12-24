//! What the application calls its photos and videos, what it writes of them beside and into them, the mode it takes them
//! in and what its screen says (267-APP-0282). No system calls: tests/camera_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What a press of the shutter takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Photo, Video }

impl Kind {
    pub fn other(self) -> Self { match self { Kind::Photo => Kind::Video, Kind::Video => Kind::Photo } }
    pub fn word(self) -> &'static str { match self { Kind::Photo => "photo", Kind::Video => "video" } }
    /// The directory they are kept in.
    pub fn place(self) -> &'static str { match self { Kind::Photo => "data/photos", Kind::Video => "data/videos" } }
}

/// A local day and the seconds since its midnight.
pub type Taken = ((u32, u32, u32), u32);

/// The self-timer's seconds, in the order T goes through them.
pub const TIMERS: [u64; 3] = [0, 3, 10];
pub fn next_timer(seconds: u64) -> u64 { TIMERS[TIMERS.iter().position(|&t| t == seconds).map_or(0, |at| (at + 1) % TIMERS.len())] }

/// A name without its ending: `stem`, or the first of `stem-2`, `stem-3`, … that no file has.
pub fn free(stem: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|n| if n == 1 { String::from(stem) } else { format!("{}-{}", stem, n) }).find(|name| !taken(name)).unwrap_or_default()
}

/// The file of what is told of a photo or a video, beside it.
pub fn beside(name: &str) -> String { format!("{}.json", name.rsplit_once('.').map_or(name, |(stem, _)| stem)) }

/// A mode as its choice needs it: its size, its frames a second and its place in the camera's list.
pub type Mode = (usize, usize, u8, usize);

/// The mode to take a photo or a video in, of those offered: for a photo the largest picture there is; for a video the
/// largest of no more than 1280 × 720 that moves smoothly, at 24 frames a second or more, or as many as there are.
pub fn best(modes: impl Iterator<Item = Mode>, kind: Kind) -> Option<usize> {
    let modes: Vec<Mode> = modes.filter(|m| m.0 > 0 && m.1 > 0).collect();
    let small = modes.iter().any(|m| m.0 * m.1 <= 1280 * 720);
    let rank = |m: &Mode| match kind {
        Kind::Photo => (0, m.0 * m.1, m.2 as i32),
        // More frames than are needed cost time and disk: 30 a second rather than 60.
        Kind::Video => (m.2.min(24), m.0 * m.1, -(m.2 as i32)),
    };
    modes.iter().filter(|m| kind == Kind::Photo || !small || m.0 * m.1 <= 1280 * 720).reduce(|a, b| if rank(b) > rank(a) { b } else { a }).map(|m| m.3)
}

// A text inside a JSON string: a camera names itself, so its name may hold anything.
fn quoted(text: &str) -> String {
    text.chars().map(|c| match c { '"' | '\\' => format!("\\{}", c), c if c.is_control() => String::from(" "), c => String::from(c) }).collect()
}

/// What is told of the photo or the video `name` in the file beside it: the camera, the size and rate it was taken in,
/// and when, on a machine with a clock whose zone is `minutes` east of UTC.
pub fn told(kind: Kind, name: &str, camera: &str, mode: &str, (width, height): (usize, usize), taken: Option<Taken>, minutes: i32) -> String {
    let when = taken.map_or(String::new(), |((year, month, day), s)| {
        let zone = minutes.unsigned_abs();
        format!(",\"taken\":\"{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}:{:02}\"", year, month, day, s / 3600, s / 60 % 60, s % 60, if minutes < 0 { '-' } else { '+' }, zone / 60, zone % 60)
    });
    format!("{{\"{}\":\"{}\",\"camera\":\"{}\",\"mode\":\"{}\",\"width\":{},\"height\":{}{}}}\n", kind.word(), quoted(name), quoted(camera), quoted(mode), width, height, when)
}

/// The same inside a JPEG (EXIF 2.3, an APP1 segment): the camera and the time, for programs that look there.
pub fn exif(camera: &str, taken: Option<Taken>) -> Vec<u8> {
    let ascii = |text: &str| { let mut bytes: Vec<u8> = text.bytes().filter(|b| (0x20..0x7F).contains(b)).take(63).collect(); bytes.push(0); bytes };
    let date = taken.map(|((year, month, day), s)| ascii(&format!("{:04}:{:02}:{:02} {:02}:{:02}:{:02}", year, month, day, s / 3600, s / 60 % 60, s % 60)));
    // A TIFF file, its low bytes first: a directory with the camera (0110) and, with a clock, when the file was made (0132)
    // and the directory (8769) that says when the picture was taken (9003), the texts after them.
    let mut out = Vec::from(*b"II*\0\x08\0\0\0");
    let entry = |out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32| { out.extend_from_slice(&tag.to_le_bytes()); out.extend_from_slice(&kind.to_le_bytes()); out.extend_from_slice(&count.to_le_bytes()); out.extend_from_slice(&value.to_le_bytes()); };
    let camera = ascii(camera);
    let count = if date.is_some() { 3u16 } else { 1 };
    let inner = 8 + 2 + 12 * count as u32 + 4;
    let texts = inner + if date.is_some() { 2 + 12 + 4 } else { 0 };
    // A text of four bytes or fewer stands in the entry itself; a longer one after the directories, at an even place.
    let mut first = camera.clone();
    first.resize(first.len().next_multiple_of(2).max(4), 0);
    let (named, first) = if camera.len() <= 4 { (u32::from_le_bytes([first[0], first[1], first[2], first[3]]), Vec::new()) } else { (texts, first) };
    let dated = texts + first.len() as u32;
    out.extend_from_slice(&count.to_le_bytes());
    entry(&mut out, 0x0110, 2, camera.len() as u32, named);
    if let Some(date) = &date {
        entry(&mut out, 0x0132, 2, date.len() as u32, dated);
        entry(&mut out, 0x8769, 4, 1, inner);
    }
    out.extend_from_slice(&[0; 4]);
    if let Some(date) = &date {
        out.extend_from_slice(&1u16.to_le_bytes());
        entry(&mut out, 0x9003, 2, date.len() as u32, dated);
        out.extend_from_slice(&[0; 4]);
    }
    out.extend_from_slice(&first);
    out.extend_from_slice(date.as_deref().unwrap_or_default());
    let mut segment = Vec::from([0xFF, 0xE1]);
    segment.extend_from_slice(&(out.len() as u16 + 8).to_be_bytes());
    segment.extend_from_slice(b"Exif\0\0");
    segment.extend_from_slice(&out);
    segment
}

/// Puts `segment` into a JPEG of `mind::jpeg`, after its first segment, which says it is a JFIF file.
pub fn insert(jpeg: &mut Vec<u8>, segment: &[u8]) {
    let at = if jpeg.get(2..4) == Some(&[0xFF, 0xE0]) { 4 + u16::from_be_bytes([jpeg[4], jpeg[5]]) as usize } else { 2 };
    jpeg.splice(at..at, segment.iter().copied());
}

/// What the screen says is about to be taken.
pub fn state(kind: Kind, bmp: bool, sound: bool, timer: u64) -> String {
    let how = match kind { Kind::Photo => if bmp { "Photo · BMP" } else { "Photo · JPEG" }, Kind::Video => if sound { "Video · with sound" } else { "Video · no sound" } };
    if timer == 0 { String::from(how) } else { format!("{} · timer {} s", how, timer) }
}

/// The size of a window that holds a picture and the `bars` under it, their height by its width, on a `screen`: the
/// picture at its own size, or smaller when that leaves no eighth of the screen free.
pub fn window(picture: (usize, usize), screen: (usize, usize), bars: impl Fn(usize) -> usize) -> (usize, usize) {
    let most = (screen.0 * 7 / 8, screen.1 * 7 / 8);
    let mut width = picture.0.min(most.0).max(1);
    let height = |width: usize| (picture.1 * width / picture.0.max(1)).max(1);
    let room = most.1.saturating_sub(bars(width)).max(1);
    if height(width) > room { width = (room * picture.0 / picture.1.max(1)).max(1); }
    (width, height(width) + bars(width))
}
