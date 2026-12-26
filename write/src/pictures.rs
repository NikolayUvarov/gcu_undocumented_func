//! The pictures of a document as files (258-APP-0350): what they are, which of them a file takes into itself and under what
//! names, and those that a document has from files it is no longer in. No system calls: tested on the host by
//! tests/write_screen_host.rs (tests/write_pictured.rs).
use crate::doc::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::exif::{self, Turn};
use mind::jpeg::Encoder;
use mind::package::{owned, Files};
use mind::picture;
use mind::xml::{local, Event, Reader};

/// Gives a picture beside the document by its address there, or so many of its first bytes.
pub type Load<'a> = &'a dyn Fn(&str, usize) -> Option<Vec<u8>>;

/// The longest document or picture inside a file that is read, and the longest file.
pub const LARGEST: usize = 32 << 20;
pub const LIMIT: usize = 48 << 20;
/// How large a picture is, by the address the document has.
pub type Size<'a> = &'a dyn Fn(&str) -> Option<(u32, u32)>;
/// How much of a picture's file says what it is.
pub const HEAD: usize = 512 << 10;
/// How well a photo that was turned is written again, of 100.
const QUALITY: u8 = 95;
/// How much is kept of pictures that the document does not show any more.
const KEPT: usize = 64 << 20;

/// What is said when there is no memory for a file.
pub const ROOMLESS: &str = "there is no memory to write it; end other programs, and try again";

/// What a picture is, by its first bytes. `packed`: it gets smaller when it is packed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind { pub end: &'static str, pub media: &'static str, packed: bool }

pub fn kind(head: &[u8]) -> Option<Kind> {
    let (end, media, packed) = match head {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => ("png", "image/png", false),
        [0xFF, 0xD8, 0xFF, ..] => ("jpg", "image/jpeg", false),
        [b'G', b'I', b'F', b'8', ..] => ("gif", "image/gif", false),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ("webp", "image/webp", false),
        [b'I', b'I', b'*', 0, ..] | [b'M', b'M', 0, b'*', ..] => ("tif", "image/tiff", true),
        [0xD7, 0xCD, 0xC6, 0x9A, ..] => ("wmf", "image/x-wmf", true),
        [1, 0, 0, 0, ..] if head.get(40..44) == Some(b" EMF") => ("emf", "image/x-emf", true),
        _ if mind::bmp::size(head).is_some() => ("bmp", "image/bmp", true),
        _ if drawn(head).is_some() => ("svg", "image/svg+xml", true),
        _ => return None,
    };
    Some(Kind { end, media, packed })
}
impl Kind {
    /// Whether programs that open such a file show it there.
    fn fits(&self, to: Format) -> bool { match to { Format::Odt => true, Format::Docx => !matches!(self.end, "svg" | "webp"), Format::Markdown => false } }
    /// Whether browsers show it.
    fn on_a_page(&self) -> bool { !matches!(self.end, "tif" | "wmf" | "emf") }
}

/// The first element of an SVG picture: its width, its height, and the box its lines are in.
fn drawn(head: &[u8]) -> Option<[String; 3]> {
    let head = &head[..head.len().min(16 << 10)];
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    if head.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'<') { return None; }
    let mut reader = Reader::new(head);
    while let Some(event) = reader.next() { if let Event::Start(tag) = event { return (local(tag.name) == b"svg").then(|| ["width", "height", "viewBox"].map(|name| owned(&tag, name))); } }
    None
}

/// How large a picture is, in dots of which an inch has 96, by its first bytes; other programs do not turn it.
pub fn size(head: &[u8]) -> Option<(u32, u32)> {
    let known = |w: u32, h: u32| (w > 0 && h > 0).then_some((w, h));
    if let Some((_, (w, h))) = picture::size(head) { return known(w as u32, h as u32); }
    let short = |at: usize| Some(u32::from(u16::from_le_bytes(head.get(at..at + 2)?.try_into().ok()?)));
    match kind(head)?.end {
        "gif" => known(short(6)?, short(8)?),
        "webp" => {
            let bits = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?));
            match head.get(12..16)? {
                b"VP8X" => known((bits(24)? & 0xFF_FFFF) + 1, (bits(26)? >> 8) + 1),
                b"VP8L" => known((bits(21)? & 0x3FFF) + 1, (bits(21)? >> 14 & 0x3FFF) + 1),
                b"VP8 " => known(short(26)? & 0x3FFF, short(28)? & 0x3FFF),
                _ => None,
            }
        }
        // The first list of what is said of it.
        "tif" => {
            let large = head[0] == b'M';
            let number = |at: usize, count: usize| { let bytes = head.get(at..at.checked_add(count)?)?; Some(bytes.iter().enumerate().fold(0u32, |all, (nth, &byte)| all | u32::from(byte) << (8 * if large { count - 1 - nth } else { nth }))) };
            let list = number(4, 4)? as usize;
            let said = |tag: u32| (0..number(list, 2)? as usize).map(|nth| list + 2 + 12 * nth).find(|&at| number(at, 2) == Some(tag)).and_then(|at| if number(at + 2, 2) == Some(3) { number(at + 8, 2) } else { number(at + 8, 4) });
            known(said(256)?, said(257)?)
        }
        // The frame is told in hundredths of a millimetre.
        "emf" => {
            let edge = |nth: usize| Some(i64::from(i32::from_le_bytes(head.get(24 + 4 * nth..28 + 4 * nth)?.try_into().ok()?)));
            let dots = |from: i64, to: i64| u32::try_from((to - from) * 96 / 2540).unwrap_or(0).min(100_000);
            known(dots(edge(0)?, edge(2)?), dots(edge(1)?, edge(3)?))
        }
        "wmf" => {
            let edge = |nth: usize| Some(i64::from(i16::from_le_bytes(head.get(6 + 2 * nth..8 + 2 * nth)?.try_into().ok()?)));
            let inch = i64::from(short(14)?).max(1);
            let dots = |from: i64, to: i64| u32::try_from((to - from).abs() * 96 / inch).unwrap_or(0);
            known(dots(edge(0)?, edge(2)?), dots(edge(1)?, edge(3)?))
        }
        "svg" => {
            let [wide, high, seen] = drawn(head)?;
            let length = |text: &str| {
                let text = text.trim();
                let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
                let dots = match text[end..].trim() { "" | "px" => 1.0, "pt" => 96.0 / 72.0, "pc" => 16.0, "in" => 96.0, "cm" => 96.0 / 2.54, "mm" => 9.6 / 2.54, "em" => 16.0, _ => return None };
                text[..end].parse::<f32>().ok().map(|n| (n * dots + 0.5) as u32).filter(|dots| (1..100_000).contains(dots))
            };
            let seen: Vec<u32> = seen.split([' ', ',', '\n', '\t']).filter(|part| !part.is_empty()).skip(2).filter_map(|part| part.parse::<f32>().ok()).map(|n| (n + 0.5) as u32).filter(|dots| (1..100_000).contains(dots)).collect();
            match (length(&wide), length(&high), seen.as_slice()) {
                (Some(w), Some(h), _) => Some((w, h)),
                (Some(w), None, &[a, b]) => known(w, (u64::from(w) * u64::from(b) / u64::from(a)) as u32),
                (None, Some(h), &[a, b]) => known((u64::from(h) * u64::from(a) / u64::from(b)) as u32, h),
                (None, None, &[a, b]) => Some((a, b)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A picture that a file has of its own: its name there, and its bytes unless they are in the file the document came from.
/// Without a name the file it was saved to last has it not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken { pub name: String, pub bytes: Option<Rc<Vec<u8>>> }
/// Such pictures by their addresses in the document.
pub type Album = BTreeMap<String, Taken>;

impl Source {
    /// A picture that the document has with it, or so many of its first bytes. It is shown as it lies there, however its camera
    /// was held.
    pub fn picture(&self, from: &str, most: usize) -> Option<Vec<u8>> {
        if !self.package.is_empty() {
            if let Some(mut bytes) = Files::open(&self.package, LARGEST, "").ok().and_then(|files| files.read(from).ok().flatten()) { bytes.truncate(most); return Some(bytes); }
        }
        let bytes = self.album.get(from)?.bytes.as_ref()?;
        let part = &bytes[..most.min(bytes.len())];
        let mut out = Vec::new();
        out.try_reserve_exact(part.len()).ok()?;
        out.extend_from_slice(part);
        Some(out)
    }
    /// The file the document was saved to has these pictures.
    pub fn keeps(&mut self, album: Album) {
        for taken in self.album.values_mut() { taken.name.clear(); }
        self.album.extend(album);
        let held = |album: &Album| album.values().filter_map(|taken| taken.bytes.as_ref()).map(|bytes| bytes.len()).sum::<usize>();
        if held(&self.album) > KEPT { self.album.retain(|_, taken| !taken.name.is_empty()); }
    }
}

/// A part of a file that is new there.
pub struct Part { pub name: String, pub kind: Kind, pub bytes: Rc<Vec<u8>> }
impl Part { pub fn packed(&self) -> bool { self.kind.packed } }

/// The pictures that a file gets. `names`: what they are called there, by the numbers of the things they are; `outside`: how many
/// stay beside it, and `lost` those of another file that it cannot have.
#[derive(Default)]
pub struct Pictures { pub names: BTreeMap<Id, String>, pub parts: Vec<Part>, pub album: Album, sizes: BTreeMap<String, (u32, u32)>, pub outside: usize, pub lost: usize }

impl Pictures {
    /// Those of a document that is saved. `folder`: where a file of this kind has them; `there`: the names it has already; `own`:
    /// whether the file has a picture as this thing says.
    pub fn of(document: &Document, to: Format, folder: &str, there: &BTreeSet<String>, own: &dyn Fn(Id, &str) -> bool, load: Load) -> Pictures {
        let source = &document.source;
        let ours = source.format == to;
        let mut out = Pictures::default();
        let shown: BTreeMap<Id, &str> = document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Image { from, .. }) => Some((run.look.object, from.as_str())), _ => None }).collect();
        // No picture gets the address of another one.
        let mut taken: BTreeSet<String> = there.iter().map(|name| name.to_ascii_lowercase()).chain(shown.values().map(|from| from.to_ascii_lowercase())).collect();
        let archive = if source.package.is_empty() || ours { None } else { Files::open(&source.package, LARGEST, "").ok() };
        let mut room = LIMIT.saturating_sub(source.package.len() + (1 << 20));
        let mut met: BTreeMap<&str, Option<String>> = BTreeMap::new();
        for (&id, &from) in &shown {
            if from.trim().is_empty() || ours && (own(id, from) || there.contains(from)) { continue; }
            if let Some(name) = met.get(from) { if let Some(name) = name { out.names.insert(id, name.clone()); } continue; }
            met.insert(from, None);
            let inside = archive.as_ref().is_some_and(|files| files.has(from));
            // One that went into the file before is as it was then.
            let known = source.album.get(from);
            let mut got = match known.and_then(|taken| taken.bytes.clone()) {
                Some(bytes) => Some(bytes),
                None if inside => archive.as_ref().and_then(|files| files.read(from).ok().flatten()).map(Rc::new),
                None if away(from) => None,
                None => load(from, HEAD).filter(|head| kind(head).is_some_and(|kind| kind.fits(to))).and_then(|_| load(from, LARGEST + 1)).map(Rc::new),
            };
            let Some(kind) = got.as_ref().and_then(|bytes| kind(bytes)).filter(|kind| kind.fits(to) && got.as_ref().is_some_and(|bytes| bytes.len() <= LARGEST.min(room))) else {
                if inside { out.lost += 1; } else if !away(from) { out.outside += 1; }
                continue;
            };
            if !inside && known.is_none() { got = got.map(|bytes| turned(&bytes).map_or(bytes, Rc::new)); }
            let Some(bytes) = got else { continue };
            room = room.saturating_sub(bytes.len());
            let name = named(from, folder, kind.end, &mut taken);
            if let Some(size) = size(&bytes) { out.sizes.insert(name.clone(), size); }
            out.names.insert(id, name.clone());
            met.insert(from, Some(name.clone()));
            out.album.insert(from.into(), Taken { name: name.clone(), bytes: (!inside).then(|| bytes.clone()) });
            out.parts.push(Part { name, kind, bytes });
        }
        out
    }
    /// Whether there is the memory to write them.
    pub fn fits(&self) -> bool { Vec::<u8>::new().try_reserve_exact(3 * self.parts.iter().map(|part| part.bytes.len()).sum::<usize>()).is_ok() }
    pub fn has(&self, name: &str) -> bool { self.parts.iter().any(|part| part.name == name) }
    /// How large a picture is, by its address in the file that is written; `load` gives those that stay beside it.
    pub fn size(&self, from: &str, load: Load) -> Option<(u32, u32)> { self.sizes.get(from).copied().or_else(|| if away(from) { None } else { size(&load(from, HEAD)?) }) }
}

/// Whether an address leads into the net, or is no address of a file.
fn away(from: &str) -> bool { ["http:", "https:", "ftp:", "data:", "mailto:", "file:", "cid:", "//", "#"].iter().any(|start| from.get(..start.len()).is_some_and(|begin| begin.eq_ignore_ascii_case(start))) }

/// The name of a new picture: that of its file as far as any program reads it, and one that no other part has.
fn named(from: &str, folder: &str, end: &str, taken: &mut BTreeSet<String>) -> String {
    let last = from.split(['?', '#']).next().unwrap_or(from).rsplit(['/', ':', '\\']).next().unwrap_or(from);
    let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem).replace("%20", "-");
    let stem: String = stem.chars().map(|c| if c == ' ' { '-' } else { c }).filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).take(48).collect();
    let stem = if stem.chars().any(|c| c.is_ascii_alphanumeric()) { stem } else { String::from("picture") };
    let name = core::iter::once(format!("{folder}{stem}.{end}")).chain((2..).map(|nth| format!("{folder}{stem}-{nth}.{end}"))).find(|name| !taken.contains(&name.to_ascii_lowercase())).unwrap_or_default();
    taken.insert(name.to_ascii_lowercase());
    name
}

/// A photo as it is seen, if its camera was held otherwise; none too if there is no memory for that.
fn turned(bytes: &[u8]) -> Option<Vec<u8>> {
    if kind(bytes)?.end != "jpg" { return None; }
    let turn = exif::read(bytes).turn;
    if turn == Turn::default() { return None; }
    let (_, stored) = picture::size(bytes)?;
    let whole = picture::Picture::decode(bytes, 0, stored, &mut || {}).ok().filter(|whole| (whole.width, whole.height) == stored && !whole.coarse)?;
    let (wide, high) = turn.size(stored);
    let way = turn.way(stored);
    let mut dots = Vec::new();
    dots.try_reserve_exact(wide * high).ok()?;
    for y in 0..high as isize { dots.extend((0..wide as isize).map(|x| whole.dots[(way.first + x * way.across + y * way.down) as usize])); }
    drop(whole);
    let mut out = Vec::new();
    // A photo is some five times smaller than that.
    out.try_reserve(wide * high * 3).ok()?;
    Encoder::new(QUALITY).encode(&dots, wide, high, wide, &mut out);
    out.shrink_to_fit();
    Some(out)
}

/// A picture that the document has with it as an address that holds all of it, for a web page.
pub fn within(source: &Source, from: &str) -> Option<Result<String, &'static str>> {
    let bytes = source.picture(from, usize::MAX)?;
    Some(match kind(&bytes).filter(Kind::on_a_page) { Some(kind) => Ok(format!("data:{};base64,{}", kind.media, mind::mime::base64_encode(&bytes))), None => Err("pictures of a kind that browsers do not show, whose words stay") })
}
