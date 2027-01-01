//! The pictures of a document as files (258-APP-0350): what they are, which of them a file takes into itself and under what
//! names, which are put beside a Markdown text, and those that a document has from other files (258-APP-0351). No system calls: tested on the host by
//! tests/write_screen_host.rs (tests/write_pictured.rs).
use crate::doc::*;
use crate::paper::Paper;
use crate::pose::Pose;
use crate::site::{Site, WIDEST};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use mind::exif::{self, Turn};
use mind::jpeg::Encoder;
use mind::package::{owned, Files};
use mind::{path, picture};
use mind::xml::{local, Event, Reader};

/// Gives a picture beside the document by its address there, or so many of its first bytes.
pub type Load<'a> = &'a dyn Fn(&str, usize) -> Option<Vec<u8>>;

/// The longest document or picture inside a file that is read, and the longest file.
pub const LARGEST: usize = 32 << 20;
pub const LIMIT: usize = 48 << 20;
/// How much of a picture's file says what it is.
pub const HEAD: usize = 512 << 10;
/// How much is unpacked of a file's pictures to know how large they are.
const LOOKED: usize = 256 << 20;
/// How well a photo that was turned is written again, of 100.
const QUALITY: u8 = 95;
/// How much is kept of pictures that the document does not show any more.
const KEPT: usize = 64 << 20;

/// What is said when there is no memory for a file.
pub const ROOMLESS: &str = "there is no memory to write it; end other programs, and try again";

/// The first bytes of a picture that is beside the document, or all of a WebP that says behind its dots how its camera was held.
pub fn head(load: &dyn Fn(usize) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let head = load(HEAD)?;
    if head.len() < HEAD || !exif::behind(&head) { return Some(head); }
    load(LARGEST + 1).or(Some(head))
}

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
        // With the head that says how large it is, or without.
        [0xD7, 0xCD, 0xC6, 0x9A, ..] | [1 | 2, 0, 9, 0, 0, 1 | 3, ..] => ("wmf", "image/x-wmf", true),
        [1, 0, 0, 0, ..] if head.get(40..44) == Some(b" EMF") => ("emf", "image/x-emf", true),
        _ if mind::bmp::size(head).is_some() => ("bmp", "image/bmp", true),
        _ if drawn(head).is_some() => ("svg", "image/svg+xml", true),
        _ => return None,
    };
    Some(Kind { end, media, packed })
}
impl Kind {
    /// Whether programs that open such a file show it there, a WebP in a `.docx` as the kind it is made there.
    fn fits(&self, to: Format) -> bool { match to { Format::Odt => true, Format::Docx => self.end != "svg", Format::Markdown => true } }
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
        "wmf" if head[0] != 0xD7 => None,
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

/// How wide a file shows a picture (258-APP-0352): hundredths of the text's width, or inches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wide { Part(u8), Of(f32) }
/// The width that a document here has for it: hundredths of the text's width, `text` inches, or 0 if it is as large as its dots say.
/// One that is none of the words may be wider than the text. `own`: how many dots of it are shown across.
pub fn part(wide: Option<Wide>, text: f32, site: Option<&Site>, own: Option<f32>) -> u8 {
    let most = if site.is_some() { f32::from(WIDEST) } else { 100.0 };
    let part = |wide: f32| (wide / text * 100.0).min(most);
    match wide {
        None => 0,
        Some(Wide::Part(part)) => part,
        // As near to its own size as to a whole hundredth is its own.
        Some(Wide::Of(wide)) => if own.is_some_and(|w| (part(w / DOTS).min(100.0) - part(wide)).abs() <= 0.5) { 0 } else { (part(wide) + 0.5).max(1.0) as u8 },
    }
}

/// How many dots of a picture are an inch.
const DOTS: f32 = 96.0;

/// What a file of a picture says of itself: how many dots it has, and how large it is by what it says of them, in inches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Own { pub dots: (u32, u32), pub inches: (f32, f32) }
impl Own { pub fn of(head: &[u8]) -> Option<Own> { let dots = size(head)?; let (across, down) = inch(head); Some(Own { dots, inches: (dots.0 as f32 / across, dots.1 as f32 / down) }) } }
/// How many of its dots are an inch, across and down, as LibreOffice takes it.
fn inch(head: &[u8]) -> (f32, f32) {
    let number = |at: usize, count: usize| head.get(at..at + count).map_or(0, |bytes| bytes.iter().fold(0u32, |all, &byte| all << 8 | u32::from(byte))) as f32;
    let said = match head {
        [0x89, b'P', b'N', b'G', ..] => {
            let mut at = 8;
            loop {
                match head.get(at + 4..at + 8) { Some(b"pHYs") if head.get(at + 16) == Some(&1) => break (number(at + 8, 4) * 0.0254, number(at + 12, 4) * 0.0254), None | Some(b"IDAT" | b"pHYs") => break (0.0, 0.0), _ => {} }
                at = at.saturating_add(12).saturating_add(number(at, 4) as usize);
            }
        }
        [0xFF, 0xD8, 0xFF, 0xE0, _, _, b'J', b'F', b'I', b'F', ..] => { let one = match head.get(13) { Some(1) => 1.0, Some(2) => 2.54, _ => 0.0 }; (number(14, 2) * one, number(16, 2) * one) }
        [b'B', b'M', ..] => { let metre = |at: usize| head.get(at..at + 4).and_then(|bytes| bytes.try_into().ok()).map_or(0, i32::from_le_bytes) as f32 * 0.0254; (metre(38), metre(42)) }
        _ => (0.0, 0.0),
    };
    if said.0 >= 1.0 && said.1 >= 1.0 { said } else { (DOTS, DOTS) }
}

/// What a file says of a picture in it: how wide it is, its two sides in inches, where it stands, and how it is cut, mirrored and turned.
#[derive(Clone, Copy, Debug, Default)]
pub struct Said { pub wide: Option<Wide>, pub sides: (f32, f32), pub site: Option<Site>, pub pose: Pose }
/// How a document here has it: hundredths of the text's width or 0, where it stands, and how it is shown.
pub type Shows = (u8, Option<Site>, Pose);
impl Said {
    /// `text`: how wide the text is that it stands in, in inches.
    pub fn shows(&self, text: f32, own: Option<Own>) -> Shows {
        let dots = own.map(|own| own.dots);
        let pose = self.pose.heightened(self.sides, dots);
        (part(self.wide, text, self.site.as_ref(), dots.map(|dots| pose.shown(dots).0)), self.site, pose)
    }
}

/// How large the pictures inside a file are, by the first bytes of each, looked at once.
pub struct Heads<'a> { files: Option<&'a Files<'a>>, known: RefCell<(BTreeMap<String, Option<Own>>, usize)> }
impl<'a> Heads<'a> {
    pub fn new(files: Option<&'a Files<'a>>) -> Self { Self { files, known: RefCell::new((BTreeMap::new(), 0)) } }
    pub fn own(&self, from: &str) -> Option<Own> {
        let (known, looked) = &mut *self.known.borrow_mut();
        if let Some(size) = known.get(from) { return *size; }
        let mut head = Vec::new();
        if let Some((archive, entry)) = self.files.filter(|_| *looked < LOOKED).and_then(|files| Some((&files.archive, files.archive.find(from)?))) {
            let _ = archive.read(&entry, &mut |piece| { head.extend_from_slice(&piece[..piece.len().min(HEAD - head.len())]); head.len() < HEAD });
        }
        *looked += head.len();
        let own = Own::of(&head);
        known.insert(from.into(), own);
        own
    }
}

impl Document {
    /// The pictures of a document that was read get the widths its file says, where they stand and how they are shown; `says`: what it says of one.
    pub fn widened(&mut self, files: &Files, says: &dyn Fn(&str, &Paper, Option<Own>) -> Said) {
        let heads = Heads::new(Some(files));
        for (&id, raw) in &self.originals {
            if let Some(Thing::Image { from, width, site, pose, .. }) = self.things.get_mut((id as usize).wrapping_sub(1)) { let (paper, own) = (self.source.paper_of(id, raw), heads.own(from)); (*width, *site, *pose) = says(raw, &paper, own).shows(paper.text(), own); }
        }
    }
}

/// How large the pictures in a file that is written are: those that go into it, those of the file it came from, and those beside it.
#[derive(Clone, Copy)]
pub struct Sizes<'a> { pub put: &'a Pictures, pub heads: &'a Heads<'a>, pub load: Load<'a>, /** The paper that what is written is on. */ pub paper: Paper, /** What the document came from. */ pub source: &'a Source }
impl Sizes<'_> {
    /// The paper that what the file has was on, and whether that has another width of the text.
    pub fn was(&self, id: Id, raw: &str) -> Paper { self.source.paper_of(id, raw) }
    pub fn turned(&self, id: Id, raw: &str) -> bool { self.was(id, raw).text() != self.paper.text() }
    pub fn own(&self, from: &str) -> Option<Own> { self.put.sizes.get(from).copied().or_else(|| self.heads.own(from)).or_else(|| if away(from) { None } else { Own::of(&(self.load)(from, HEAD)?) }) }
    /// How wide one is shown before it is turned, in inches; of its own no wider than the text.
    pub fn wide(&self, from: &str, width: u8, pose: &Pose) -> Option<f32> { let text = self.paper.text(); if width > 0 { Some(text * f32::from(width) / 100.0) } else { Some((pose.shown(self.own(from)?.dots).0 / DOTS).min(text)) } }
    /// How high one is that is so wide.
    pub fn high(&self, from: &str, wide: f32, pose: &Pose) -> Option<f32> { let (w, h) = pose.shown(self.own(from)?.dots); Some(wide * h / w) }
}

/// A picture that a file has of its own: its name there, and its bytes unless they are in the file the document came from.
/// Without a name the file it was saved to last has it not. `brought`: it came out of another document, and is no file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken { pub name: String, pub bytes: Option<Rc<Vec<u8>>>, pub brought: bool }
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
    /// Where the document's file, one of this kind, leads for a picture that is beside it.
    pub fn put<'a>(&'a self, from: &'a str, format: Format) -> &'a str { self.album.get(from).filter(|taken| format == Format::Markdown && !taken.name.is_empty()).map_or(from, |taken| &taken.name) }
    /// The file the document was saved to has these pictures.
    pub fn keeps(&mut self, album: Album) {
        for taken in self.album.values_mut() { taken.name.clear(); }
        self.album.extend(album);
        if held(&self.album) > KEPT { self.album.retain(|_, taken| !taken.name.is_empty()); }
    }
}
fn held(album: &Album) -> usize { album.values().filter_map(|taken| taken.bytes.as_ref()).map(|bytes| bytes.len()).sum() }

// The directory a file is in.
pub fn parent(path: &str) -> &str { path.rfind(['/', ':']).map_or("", |at| path[..at + 1].trim_end_matches('/')) }

/// The path of a picture as it leads from another directory; `was`: that of the document, `dir`: the other one.
pub fn led(address: &str, was: &str, dir: &str) -> String {
    if was == dir || away(address) || !path::relative(address) { return address.into(); }
    let whole = path::resolve(was, address);
    // It climbs above the root, and leads nowhere.
    if whole.starts_with("..") && whole == address.trim() { return address.into(); }
    let parts = |path: &str| -> (String, Vec<String>) { let (volume, rest) = path.split_once(':').unwrap_or(("", path)); (volume.to_ascii_lowercase(), rest.split('/').filter(|part| !part.is_empty()).map(String::from).collect()) };
    let ((here, from), (there, to)) = (parts(dir), parts(&whole));
    // The boot disk has no name: its paths begin with `/`.
    if here != there { return if there.is_empty() { format!("/{whole}") } else { whole }; }
    let common = from.iter().zip(&to[..to.len().saturating_sub(1)]).take_while(|(a, b)| a == b).count();
    let mut out = "../".repeat(from.len() - common);
    out += &to[common..].join("/");
    out
}

/// What was copied, once another document is there instead of the one it is from: with the pictures that only that one had, and
/// with addresses that lead from the other's directory. `was`: its file, and of what kind; `to`: that of the other.
pub fn carried(mut clip: Document, source: &Source, was: (&str, Format), to: &str) -> Document {
    let (old, dir) = (parent(was.0), parent(to));
    let mut shown: BTreeSet<Id> = clip.paragraphs.iter().flat_map(|p| &p.rich.runs).flat_map(|run| [run.look.object, run.look.link]).collect();
    shown.remove(&0);
    for id in shown {
        let Some(thing) = clip.things.get_mut(id as usize - 1) else { continue };
        match thing {
            Thing::Image { from, .. } if !clip.source.album.contains_key(from) => match source.picture(from, LARGEST + 1) {
                Some(bytes) if held(&clip.source.album) + bytes.len() <= KEPT => { clip.source.album.insert(from.clone(), Taken { name: String::new(), bytes: Some(Rc::new(bytes)), brought: true }); }
                // Nothing leads to it from there.
                Some(_) => from.clear(),
                None => *from = led(source.put(from, was.1), old, dir),
            },
            Thing::Link { to, .. } => *to = crate::elsewhere::led(to, old, dir),
            _ => {}
        }
    }
    clip
}

impl Document {
    /// A picture out of another document gets an address here that no other one has.
    pub fn receives(&mut self, from: &str, taken: &Taken) -> String {
        let Some(bytes) = &taken.bytes else { return from.into() };
        if self.source.picture(from, usize::MAX).as_ref() == Some(&**bytes) { return from.into(); }
        if let Some((address, _)) = self.source.album.iter().find(|(_, other)| other.brought && other.bytes.as_ref() == Some(bytes)) { return address.clone(); }
        let mut met: BTreeSet<String> = self.things.iter().filter_map(|thing| match thing { Thing::Image { from, .. } => Some(from.to_ascii_lowercase()), _ => None }).chain(self.source.album.keys().map(|from| from.to_ascii_lowercase())).collect();
        if let Ok(files) = Files::open(&self.source.package, LARGEST, "") { met.extend(files.archive.entries().map(|entry| entry.name.to_ascii_lowercase())); }
        let address = named(from, "", kind(bytes).map_or("bin", |kind| kind.end), &mut met);
        self.source.album.insert(address.clone(), Taken { name: String::new(), bytes: Some(bytes.clone()), brought: true });
        address
    }
    /// Whether there is room for the pictures that a copy brings.
    pub fn has_room(&self, clip: &Document) -> bool { held(&self.source.album) + held(&clip.source.album) <= 2 * KEPT }
}

/// A part of a file that is new there.
pub struct Part { pub name: String, pub kind: Kind, pub bytes: Rc<Vec<u8>> }
impl Part { pub fn packed(&self) -> bool { self.kind.packed } }

/// The pictures that a file gets. `names`: what they are called there, by the numbers of the things they are; `outside`: how many
/// stay beside it, and `lost` those of another file that it cannot have.
#[derive(Default)]
pub struct Pictures { pub names: BTreeMap<Id, String>, pub parts: Vec<Part>, pub album: Album, sizes: BTreeMap<String, Own>, pub outside: usize, pub lost: usize }

/// The pictures a document shows, by the things they are.
fn shown(document: &Document) -> BTreeMap<Id, &str> { document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter_map(|run| match document.get(run.look.object) { Some(Thing::Image { from, .. }) => Some((run.look.object, from.as_str())), _ => None }).collect() }

impl Pictures {
    /// None: so many are lost.
    pub fn without(lost: usize) -> Pictures { Pictures { lost, ..Pictures::default() } }
    /// Those of a document that is saved as the Markdown text `to`: what only it has gets a file in a directory beside the text,
    /// and the others are led to from there. `was`: its file until now, and of what kind; `load`: gives files by their paths.
    pub fn beside(document: &Document, to: &str, was: (&str, Format), load: Load) -> Pictures {
        let source = &document.source;
        let mut out = Pictures::default();
        let archive = if source.package.is_empty() { None } else { Files::open(&source.package, LARGEST, "").ok() };
        let (dir, old) = (parent(to), parent(was.0));
        let name = &to[to.rfind(['/', ':']).map_or(0, |at| at + 1)..];
        let folder = format!("{}-pictures/", name.rsplit_once('.').map_or(name, |(stem, _)| stem).replace(' ', "-"));
        let (mut taken, mut room) = (BTreeSet::new(), KEPT);
        for (id, from) in shown(document) {
            if let Some(met) = out.album.get(from) { out.names.insert(id, met.name.clone()); continue; }
            if from.trim().is_empty() { continue; }
            let inside = archive.as_ref().is_some_and(|files| files.has(from));
            let known = source.album.get(from);
            // Where its file is, if it has one.
            let link = source.put(from, was.1);
            let put = link != from;
            let only = inside || known.is_some_and(|taken| taken.brought);
            if put || !only {
                if away(link) { continue; }
                let there = |bytes: Option<&Rc<Vec<u8>>>| bytes.map_or_else(|| load(&path::resolve(old, link), 1).is_some(), |bytes| load(&path::resolve(old, link), bytes.len() + 1).as_ref() == Some(&**bytes));
                // A file of that name that is another picture is not the one that the document shows; one that is no more is led to all the
                // same if nothing else has it. In a new document it is meant for where that is saved.
                if was.0.is_empty() && !only && known.is_none_or(|taken| taken.bytes.is_none()) && !there(None) { continue; }
                if !only && known.is_none_or(|taken| taken.bytes.is_none()) || known.is_none_or(|taken| there(taken.bytes.as_ref().filter(|_| !put))) {
                    let name = led(link, old, dir);
                    if name != from { out.names.insert(id, name.clone()); out.album.insert(from.into(), Taken { name, bytes: known.and_then(|taken| taken.bytes.clone()), brought: only }); }
                    continue;
                }
            }
            let bytes = known.and_then(|taken| taken.bytes.clone()).or_else(|| archive.as_ref()?.read(from).ok().flatten().map(Rc::new));
            let Some((bytes, kind)) = bytes.and_then(|bytes| { let kind = kind(&bytes)?; Some((bytes, kind)) }).filter(|(bytes, _)| bytes.len() <= LARGEST.min(room)) else { out.lost += 1; continue };
            room -= bytes.len();
            // The next name if there is another file of that one.
            let (name, there) = loop {
                let name = named(from, &folder, kind.end, &mut taken);
                match load(&path::resolve(dir, &name), bytes.len() + 1) { None => break (name, false), Some(other) if other == *bytes => break (name, true), _ => {} }
            };
            out.names.insert(id, name.clone());
            out.album.insert(from.into(), Taken { name: name.clone(), bytes: (!inside).then(|| bytes.clone()), brought: only });
            if !there { out.parts.push(Part { name, kind, bytes }); }
        }
        out
    }
    /// Those of a document that is saved. `folder`: where a file of this kind has them; `there`: the names it has already; `own`:
    /// whether the file has a picture as this thing says.
    pub fn of(document: &Document, to: Format, folder: &str, there: &BTreeSet<String>, own: &dyn Fn(Id, &str) -> bool, load: Load) -> Pictures {
        let source = &document.source;
        let ours = source.format == to;
        let mut out = Pictures::default();
        let shown = shown(document);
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
            let fresh = !inside && known.is_none();
            // Word knows no WebP (000-APP-0394), and no office program looks at how the camera of one was held (000-APP-0398).
            got = got.and_then(|bytes| {
                if kind(&bytes).is_none_or(|kind| kind.end != "webp") || bytes.len() > LARGEST { return Some(bytes); }
                let turn = if fresh { exif::read(&bytes).turn } else { Turn::default() };
                if to != Format::Docx && turn == Turn::default() { return Some(bytes); }
                crate::dots::usual(&bytes, turn).map(Rc::new).or_else(|| (to != Format::Docx).then_some(bytes))
            });
            let Some(kind) = got.as_ref().and_then(|bytes| kind(bytes)).filter(|kind| kind.fits(to) && got.as_ref().is_some_and(|bytes| bytes.len() <= LARGEST.min(room))) else {
                if inside || known.is_some_and(|taken| taken.brought) { out.lost += 1; } else if !away(from) { out.outside += 1; }
                continue;
            };
            if fresh { got = got.map(|bytes| turned(&bytes).map_or(bytes, Rc::new)); }
            let Some(bytes) = got else { continue };
            room = room.saturating_sub(bytes.len());
            let name = named(from, folder, kind.end, &mut taken);
            if let Some(own) = Own::of(&bytes) { out.sizes.insert(name.clone(), own); }
            out.names.insert(id, name.clone());
            met.insert(from, Some(name.clone()));
            out.album.insert(from.into(), Taken { name: name.clone(), bytes: (!inside).then(|| bytes.clone()), brought: known.is_some_and(|taken| taken.brought) });
            out.parts.push(Part { name, kind, bytes });
        }
        out
    }
    /// Whether there is the memory to write them.
    pub fn fits(&self) -> bool { Vec::<u8>::new().try_reserve_exact(3 * self.parts.iter().map(|part| part.bytes.len()).sum::<usize>()).is_ok() }
    pub fn has(&self, name: &str) -> bool { self.parts.iter().any(|part| part.name == name) }
}

/// Whether an address leads into the net, or is no address of a file.
pub fn away(from: &str) -> bool { ["http:", "https:", "ftp:", "data:", "mailto:", "file:", "cid:", "//", "#"].iter().any(|start| from.get(..start.len()).is_some_and(|begin| begin.eq_ignore_ascii_case(start))) }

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
    let (dots, (wide, high)) = crate::dots::upright(whole.dots, stored, turn)?;
    let mut out = Vec::new();
    // A photo is some five times smaller than that.
    out.try_reserve(wide * high * 3).ok()?;
    Encoder::new(QUALITY).encode(&dots, wide, high, wide, &mut out);
    out.shrink_to_fit();
    Some(out)
}

/// A picture that the document has with it as an address that holds all of it, for a web page, and how wide it is there if its dots do not
/// say that: what browsers do not draw is drawn for them.
pub fn within(source: &Source, from: &str) -> Option<Result<(String, Option<usize>), &'static str>> {
    let bytes = source.picture(from, usize::MAX)?;
    let held = |media: &str, bytes: &[u8]| format!("data:{media};base64,{}", mind::mime::base64_encode(bytes));
    if let Some(dots) = crate::dots::drawn(&bytes) { return Some(Ok((held("image/png", &dots), mind::metafile::dots(&bytes).map(|own| own.0)))); }
    Some(match kind(&bytes).filter(Kind::on_a_page) { Some(kind) => Ok((held(kind.media, &bytes), None)), None => Err("pictures of a kind that browsers do not show, whose words stay") })
}
