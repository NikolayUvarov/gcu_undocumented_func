//! OpenDocument texts, `.odt` (258-APP-0341): read, and written so that what nobody changed stays as the file has it. No system
//! calls: tested on the host by tests/write_odt_host.rs.
mod blank;
mod fitting;
pub mod package;
mod reading;
mod styles;
mod writing;

pub use fitting::fitted;
pub use reading::read;
pub use writing::{write, Written};

use crate::doc::*;

pub const DOCUMENT: &str = "application/vnd.oasis.opendocument.text";
/// The longest document inside a file that is read, and the longest file.
pub const LARGEST: usize = 32 << 20;
pub const LIMIT: usize = 48 << 20;

/// Whether the package has a part of this name.
type Has<'a> = &'a dyn Fn(&str) -> bool;

/// Whether an address says where it leads from anywhere.
fn whole(to: &str) -> bool {
    let scheme = to.split(':').next().filter(|scheme| scheme.len() < to.len()).is_some_and(|scheme| scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')));
    to.is_empty() || to.starts_with(['#', '/']) || scheme
}
/// An address in the file as one from the directory the file is in: within a package `../` leads there. A part of the package
/// keeps its name.
fn address(href: &str, has: Has) -> alloc::string::String {
    match href.strip_prefix("../") { Some(rest) if !has(rest) => rest.into(), _ => href.into() }
}
/// The way back.
fn placed(to: &str, has: Has) -> alloc::string::String {
    if whole(to) || has(to.trim_start_matches("./")) || to.strip_prefix("../").is_some_and(has) { to.into() } else { alloc::format!("../{to}") }
}

/// Whether a paragraph's words stand as its cell says if it does not say it itself.
fn stands(paragraph: &Paragraph, depth: usize) -> bool { paragraph.within.len() == depth + 1 && !matches!(paragraph.kind, Kind::Code | Kind::Rule) }

/// How the paragraphs of a cell stand is said of the cell if all of them do so. All paragraphs are of tables at `depth`.
fn narrowed(paragraphs: &mut [Paragraph], depth: usize) {
    let mut at = 0;
    while at < paragraphs.len() {
        let Some(frame) = paragraphs[at].within.get(depth).copied() else { at += 1; continue };
        let end = at + paragraphs[at..].iter().take_while(|p| p.within.get(depth).is_some_and(|other| other.joins(&frame))).count();
        let cell = &mut paragraphs[at..end];
        let mut aligns = cell.iter().filter(|p| stands(p, depth)).map(|p| p.align);
        let first = aligns.next().unwrap_or_default();
        if first != Align::Own && aligns.all(|align| align == first) {
            for paragraph in cell {
                if stands(paragraph, depth) { paragraph.align = Align::Own; }
                if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.align = first; }
            }
        }
        at = end;
    }
}

/// Whether a list's items stand apart is said by the room after their paragraphs; that after the last one is the list's.
fn spaced(paragraphs: &mut [Paragraph], depth: usize, apart: impl Fn(&Paragraph) -> bool) {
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
fn spoken(paragraph: &Paragraph, depth: usize) -> bool { paragraph.within.len() == depth + 1 && paragraph.kind == Kind::Body }

/// The boxes items are written with, not ticked and ticked; the last one is read as ticked too.
const BOXES: [&str; 3] = ["☐ ", "☒ ", "☑ "];

/// An item whose words begin with a box is one that is ticked, or not yet.
fn boxed(paragraphs: &mut [Paragraph], depth: usize) {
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
