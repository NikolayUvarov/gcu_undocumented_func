//! The paper of an `.odt` file (258-APP-0354): the layouts of its pages, read and changed.
use super::styles::inches;
use crate::office::xml::{attributes, first, put, text, Attributes};
use crate::paper::{millimetres, Paper};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

/// The line of a header, which it has room for at least, in tenths of a millimetre: a letter of 12 points in LibreOffice.
const LINE: u32 = 49;

/// How a kind of page is laid out: where it says so, and what its header and its footer take of the text's room besides the
/// lines in them.
#[derive(Default)]
struct Layout { tag: Range<usize>, /** The least height of each, or the height itself, and the room between it and the text. */ ends: [(u32, u32); 2] }
/// A kind of page: its layout, the kind after it, and how many lines its header and its footer have; none: it has none.
struct Master { name: String, layout: String, next: String, lines: [Option<u32>; 2] }

fn tenths(inches: f32) -> u32 { (inches.clamp(0.0, 100.0) * 254.0 + 0.5) as u32 }

/// The layouts by their names, and the kinds of pages.
fn read(named: &str) -> (BTreeMap<String, Layout>, Vec<Master>) {
    let (mut layouts, mut masters, mut reader): (BTreeMap<String, Layout>, Vec<Master>, Reader) = (BTreeMap::new(), Vec::new(), Reader::new(named.as_bytes()));
    let (mut name, mut end) = (String::new(), None);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) => match (local(tag.name), end) {
                (b"page-layout", _) => name = owned(&tag, "name"),
                (b"page-layout-properties", _) => { layouts.insert(name.clone(), Layout { tag: reader.start..reader.at(), ..Layout::default() }); }
                (b"header-style" | b"footer-style", _) => end = (!tag.empty).then(|| usize::from(local(tag.name) == b"footer-style")),
                (b"header-footer-properties", Some(nth)) => if let Some(layout) = layouts.get_mut(&name) {
                    let of = |name: &str| said(&tag, name).map_or(0, |length| tenths(inches(length)));
                    layout.ends[nth] = (of("height").max(of("min-height")), of(if nth == 0 { "margin-bottom" } else { "margin-top" }));
                },
                (b"master-page", _) => { masters.push(Master { name: owned(&tag, "name"), layout: owned(&tag, "page-layout-name"), next: owned(&tag, "next-style-name"), lines: [None; 2] }); end = None; }
                (b"header" | b"footer", _) => { end = Some(usize::from(local(tag.name) == b"footer")).filter(|_| !tag.empty && said(&tag, "display") != Some("false")); if let (Some(end), Some(master)) = (end, masters.last_mut()) { master.lines[end] = Some(0); } }
                (b"p" | b"h", Some(end)) => if let Some(lines) = masters.last_mut().and_then(|master| master.lines[end].as_mut()) { *lines += 1; },
                _ => {}
            },
            Event::End(name) => if matches!(local(name), b"header-style" | b"footer-style" | b"header" | b"footer") { end = None; },
            _ => {}
        }
    }
    (layouts, masters)
}

/// What the header and the footer of a kind of page take of the room between its margins.
fn rooms(layout: &Layout, master: &Master) -> [u32; 2] { [0, 1].map(|nth| master.lines[nth].map_or(0, |lines| { let (least, between) = layout.ends[nth]; least.max(lines.max(1) * LINE + between) })) }

/// The sides of a layout: top, right, bottom, left.
const SIDES: [&str; 4] = ["fo:margin-top", "fo:margin-right", "fo:margin-bottom", "fo:margin-left"];
fn side(tag: &Tag, name: &str) -> f32 { said(tag, &name[3..]).or_else(|| said(tag, "margin")).map_or(0.0, inches) }

/// The paper of a kind of page, on which a header stands in the margin.
fn paper(named: &str, layout: &Layout, master: &Master) -> Option<Paper> {
    let tag = first(&named[layout.tag.clone()])?;
    let [head, foot] = rooms(layout, master).map(|room| room as f32 / 254.0);
    let [top, right, bottom, left] = SIDES.map(|name| side(&tag, name).max(0.0));
    Paper::of(inches(said(&tag, "page-width")?), inches(said(&tag, "page-height")?), [top + head, right, bottom + foot, left])
}

/// The paper of most pages of a document: of the kind its first paragraph asks for, or of those that come after it.
pub fn most(content: &str, named: &str) -> Option<Paper> {
    let (layouts, masters) = read(named);
    let of = |name: &str| masters.iter().find(|master| master.name == name);
    let begins = begins(content, named).and_then(|name| of(&name)).or_else(|| of("Standard")).or_else(|| masters.first())?;
    // A first page has another kind after it, which goes on.
    let mut master = begins;
    for _ in 0..8 {
        if master.next.is_empty() || master.next == master.name { break; }
        let Some(next) = of(&master.next) else { break };
        // A left page and a right one take turns.
        if next.next == master.name { break; }
        master = next;
    }
    paper(named, layouts.get(&master.layout)?, master)
}

/// The kind of page that the first paragraph or table begins with, by its style or those it comes from.
fn begins(content: &str, named: &str) -> Option<String> {
    let mut styles: BTreeMap<(bool, String), (String, String)> = BTreeMap::new();
    let mut add = |tag: &Tag| {
        let table = said(tag, "family") == Some("table");
        if table || said(tag, "family") == Some("paragraph") { styles.insert((table, owned(tag, "name")), (owned(tag, "master-page-name"), owned(tag, "parent-style-name"))); }
    };
    let mut reader = Reader::new(named.as_bytes());
    while let Some(event) = reader.next() { if let Event::Start(tag) = event { if tag.name == b"style:style" { add(&tag); } } }
    let mut reader = Reader::new(content.as_bytes());
    let mut within = false;
    let (table, mut name) = loop {
        match reader.next()? {
            Event::Start(tag) if tag.name == b"style:style" && !within => add(&tag),
            Event::Start(tag) if tag.name == b"office:text" => within = true,
            Event::Start(tag) if within && matches!(tag.name, b"text:tracked-changes" | b"office:forms") && !tag.empty => crate::office::xml::past(&mut reader, tag.name),
            Event::Start(tag) if within && matches!(tag.name, b"text:p" | b"text:h" | b"table:table") => break (tag.name == b"table:table", owned(&tag, "style-name")),
            _ => {}
        }
    };
    for _ in 0..32 {
        let (master, parent) = styles.get(&(table, name))?;
        if !master.is_empty() { return Some(master.clone()); }
        name = parent.clone();
    }
    None
}

/// The styles with another paper for all pages that had the old one, and what of it they do not have; what else a layout says
/// stays.
pub fn papered(named: String, was: &Paper, now: &Paper) -> (String, Option<&'static str>) {
    if was == now { return (named, None); }
    let (layouts, masters) = read(&named);
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    let mut all = true;
    for (name, layout) in &layouts {
        // Of kinds of pages with one layout some may have a header.
        let Some((master, old)) = masters.iter().filter(|master| master.layout == *name).map(|master| (master, paper(&named, layout, master))).find(|(_, old)| old.unwrap_or_default() == *was) else { continue };
        let Some(tag) = first(&named[layout.tag.clone()]) else { continue };
        let mut says: Attributes = attributes(&tag);
        let sizes = [("fo:page-width", now.wide, old.map(|old| old.wide)), ("fo:page-height", now.high, old.map(|old| old.high))];
        for (name, length, _) in sizes.iter().filter(|(_, length, old)| *old != Some(*length)) { put(&mut says, name, &format!("{}mm", millimetres(*length))); }
        if (now.wide > now.high) != old.is_some_and(|old| old.wide > old.high) || says.iter().all(|(name, _)| name != "style:print-orientation") { put(&mut says, "style:print-orientation", if now.wide > now.high { "landscape" } else { "portrait" }); }
        if old.is_none_or(|old| old.margins != now.margins) {
            // One word for all sides would be another one than theirs.
            let shared = says.iter().any(|(name, _)| name == "fo:margin");
            says.retain(|(name, _)| name != "fo:margin");
            let [head, foot] = rooms(layout, master);
            for (nth, name) in SIDES.into_iter().enumerate() {
                if !shared && old.is_some_and(|old| old.margins[nth] == now.margins[nth]) { continue; }
                let room = [head, 0, foot, 0][nth];
                all &= u32::from(now.margins[nth]) >= room;
                put(&mut says, name, &format!("{}mm", millimetres(now.margins[nth].saturating_sub(room as u16))));
            }
        }
        changes.push((layout.tag.clone(), format!("<{}{}{}>", core::str::from_utf8(tag.name).unwrap_or("style:page-layout-properties"), text(&says), if tag.empty { "/" } else { "" })));
    }
    if changes.is_empty() { return (named, Some("the size of its paper and the margins")); }
    changes.sort_by_key(|change| change.0.start);
    let (mut out, mut from) = (String::with_capacity(named.len() + 256), 0);
    for (range, tag) in changes { out.push_str(&named[from..range.start]); out.push_str(&tag); from = range.end; }
    out.push_str(&named[from..]);
    (out, (!all).then_some("a margin smaller than the header or the footer in it"))
}
