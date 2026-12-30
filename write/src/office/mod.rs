//! What the documents of office programs have in common, `.odt` and `.docx` (258-APP-0341, 258-APP-0342): how lists, cells and
//! boxes are told there. No system calls: tested on the host by tests/write_odt_host.rs and tests/write_docx_host.rs.
pub mod captions;
pub mod contents;
mod fitting;
pub mod looks;
pub mod own;
pub mod ranks;
pub mod refers;
pub mod xml;

pub use fitting::{beginning, ending, fitted, fitted_beside, heads, uncolumned, without, Fitted};

use crate::doc::*;
use crate::styles::{Font, SIZES};
pub use crate::hypertext::GENERATOR;
use crate::pictures::Album;
pub use crate::pictures::{LARGEST, LIMIT};
use alloc::vec::Vec;

/// What a style of the file cannot say as it is meant.
pub const UNSTYLED: &str = "how its kinds of paragraphs look";
/// What is said if a caption that the text refers to has another number, or none.
pub const REFERRED: &str = "the new numbers of captions where the text refers to them: another program updates those";
/// What is said of a file that is longer than what `write` opens.
pub const LONG: &str = "so long a text: other programs will open it, `write` will not";

/// Whether the package has a part of this name.
pub type Has<'a> = &'a dyn Fn(&str) -> bool;

/// What is said of how words look; `off`: marks that they do not have. A font whose letters are of one width is `CODE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Says { pub on: u8, pub off: u8, pub colour: Option<Option<[u8; 3]>>, pub behind: Option<Option<[u8; 3]>>, pub font: Option<Font>, /** In 20ths of a point. */ pub size: Option<u16> }
impl Says {
    /// With what another one says over it.
    pub fn with(self, over: Says) -> Says { Says { on: self.on & !over.off | over.on, off: self.off & !over.on | over.off, colour: over.colour.or(self.colour), behind: over.behind.or(self.behind), font: if over.on & CODE != 0 { None } else { over.font.or(self.font) }, size: over.size.or(self.size) } }
    /// With a font said.
    pub fn lettered(&mut self, font: Font) {
        if font == Font::Mono { (self.on, self.off, self.font) = (self.on | CODE, self.off & !CODE, None); } else { (self.on, self.off, self.font) = (self.on & !CODE, self.off | CODE, Some(font)); }
    }
    /// With a size said, as one there is room for.
    pub fn sized(&mut self, size: u16) { self.size = Some(size.clamp(*SIZES.start(), *SIZES.end())); }
    /// Whether words that look so look as `look` does.
    pub fn fits(&self, look: &Look) -> bool { self.on == look.marks && self.colour.flatten() == look.colour && self.behind.flatten() == look.behind && (self.font, self.size) == (look.font, look.size) }
}

const MONO: [&str; 9] = ["courier", "mono", "consolas", "menlo", "typewriter", "terminal", "fixed", "lucida console", "inconsolata"];
/// Whether a font's letters are all of one width, by its name.
pub fn mono(name: &str) -> bool { let name = name.to_ascii_lowercase(); !name.contains("monotype") && MONO.iter().any(|one| name.contains(one)) }

pub fn colour(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|hex| hex.len() == 6 && hex.is_ascii())?;
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Whether an address says where it leads from anywhere.
pub fn whole(to: &str) -> bool {
    let scheme = to.split(':').next().filter(|scheme| scheme.len() < to.len()).is_some_and(|scheme| scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')));
    to.is_empty() || to.starts_with(['#', '/']) || scheme
}

/// Whether something that a `.docx` file has stands among the runs of a paragraph, not in one of them.
pub fn among(file: &str) -> bool {
    let Some(tag) = xml::first(file) else { return false };
    match tag.name {
        // It is what stands in it.
        b"mc:AlternateContent" => { let inner = file.find("<mc:Choice").and_then(|at| file[at + 1..].find('<').map(|next| at + 1 + next)); inner.is_some_and(|at| file[at..].starts_with("<w:r>") || file[at..].starts_with("<w:r ")) }
        b"w:drawing" | b"w:pict" | b"w:object" | b"w:sym" | b"w:br" | b"w:cr" | b"w:t" | b"w:tab" | b"w:ptab" | b"w:ruby" | b"w:commentReference" | b"w:footnoteReference" | b"w:endnoteReference" | b"w:fldChar" | b"w:instrText" | b"w:delText" | b"w:delInstrText" | b"w:pgNum" | b"w:noBreakHyphen" | b"w:softHyphen" | b"w:contentPart" => false,
        name => !(name.starts_with(b"w:day") || name.starts_with(b"w:month") || name.starts_with(b"w:year")),
    }
}

/// Whether something a `.docx` file has stands beside its words without a look of its own.
pub fn unlooked(kept: &Kept) -> bool { kept.stands != Stands::Block && (kept.what == "section" || among(&kept.file)) }

/// `left`: what the file has not of the document; `lost`: the first paragraph of the document that would be read otherwise.
pub struct Written { pub bytes: Vec<u8>, pub left: Left, pub lost: Option<usize>, /** The pictures it has in it that its document came without; how many stay beside it, and how many of another file are gone. */ pub album: Album, pub outside: usize, pub gone: usize }

/// Whether a paragraph's words stand as its cell says if it does not say it itself.
pub fn stands(paragraph: &Paragraph, depth: usize) -> bool { paragraph.within.len() == depth + 1 && !matches!(paragraph.kind, Kind::Code | Kind::Rule) }

/// How the paragraphs of a cell stand is said of the cell if all of them do so. All paragraphs are of tables at `depth`.
pub fn narrowed(paragraphs: &mut [Paragraph], depth: usize) {
    let mut at = 0;
    while at < paragraphs.len() {
        let Some(frame) = paragraphs[at].within.get(depth).copied() else { at += 1; continue };
        let end = at + paragraphs[at..].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.joins(&frame))).count();
        let cell = &mut paragraphs[at..end];
        let mut aligns = cell.iter().filter(|p| stands(p, depth)).map(|p| p.align);
        let first = aligns.next().unwrap_or_default();
        if first != Align::Own && aligns.all(|align| align == first) {
            for paragraph in cell.iter_mut().filter(|p| matches!(p.within[depth], Frame::Cell(_))) {
                if stands(paragraph, depth) { paragraph.align = Align::Own; }
                if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.align = first; }
            }
        }
        at = end;
    }
}

/// Whether a list's items stand apart is said by the room after their paragraphs; that after the last one is the list's.
pub fn spaced(paragraphs: &mut [Paragraph], depth: usize, apart: impl Fn(&Paragraph) -> bool) {
    let list = |p: &Paragraph| match p.within.get(depth) { Some(Frame::Item(item)) => Some(item.list), _ => None };
    let mut at = 0;
    while at < paragraphs.len() {
        let Some(id) = list(&paragraphs[at]) else { at += 1; continue };
        let end = at + paragraphs[at..].iter().take_while(|p| list(p) == Some(id)).count();
        let (mut count, mut open, mut last) = (0, 0, false);
        for paragraph in paragraphs[at..end].iter().filter(|p| spoken(p, depth)) { last = apart(paragraph); count += 1; open += usize::from(last); }
        let loose = count > 0 && if count == 1 { last } else { open - usize::from(last) == count - 1 };
        for paragraph in &mut paragraphs[at..end] { if let Some(Frame::Item(item)) = paragraph.within.get_mut(depth) { item.loose = loose; } }
        at = end;
    }
}
/// Whether a paragraph says so of the list at `depth`.
pub fn spoken(paragraph: &Paragraph, depth: usize) -> bool { paragraph.within.len() == depth + 1 && paragraph.kind == Kind::Body }

/// The boxes items are written with, not ticked and ticked; the last one is read as ticked too.
pub const BOXES: [&str; 3] = ["☐ ", "☒ ", "☑ "];

/// An item whose words begin with a box is one that is ticked, or not yet.
pub fn boxed(paragraphs: &mut [Paragraph], depth: usize) {
    let mut at = 0;
    while at < paragraphs.len() {
        let Some(Frame::Item(item)) = paragraphs[at].within.get(depth).copied() else { at += 1; continue };
        let end = at + paragraphs[at..].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.joins(&Frame::Item(item)))).count();
        let first = &mut paragraphs[at];
        let sign = BOXES.iter().position(|sign| first.text().starts_with(sign)).filter(|_| item.ticked.is_none() && spoken(first, depth) && first.rich.look(0).link == 0);
        if let Some(sign) = sign {
            first.rich = first.rich.part(BOXES[sign].len()..first.rich.text.len());
            for paragraph in &mut paragraphs[at..end] { if let Some(Frame::Item(item)) = paragraph.within.get_mut(depth) { item.ticked = Some(sign > 0); } }
        }
        at = end;
    }
}
