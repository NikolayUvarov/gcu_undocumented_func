//! What the worker that reads a file answers (258-APP-0341, MC-11.11): the document, with where each paragraph stands in the
//! file, or why it could not be read. The program trusts it no more than the file: whatever comes is looked through before it
//! is a document. No system calls: tested on the host by tests/write_odt_host.rs.
use crate::containers::sound;
use crate::doc::*;
use crate::ends::{Headed, Shown, OTHERS};
use crate::editing::{weight, Place, ROOM};
use crate::packed::{apart, number, pack, papered, styled, text, unpack, Reader};
use crate::pictures::{self, Taken};
use crate::styles::{Font, SORTS};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::charset::{Charset, ALL};

/// A document and the encoding its text was in.
pub type Read = (Document, Option<Charset>);

const BROKEN: &str = "its reader answered with something that is no document";

pub fn put(read: &Result<Read, String>) -> Vec<u8> {
    let (document, charset) = match read { Ok(read) => read, Err(why) => { let mut out = alloc::vec![0]; text(&mut out, why); return out; } };
    let source = &document.source;
    let mut out = Vec::with_capacity(source.text.len() + source.blocks.len() * 12 + 64);
    out.extend([1, source.format as u8, u8::from(source.own) | u8::from(source.recording) << 1 | u8::from(source.page) << 2 | u8::from(source.dressed) << 3, charset.map_or(0, |charset| 1 + ALL.iter().position(|one| *one == charset).unwrap_or(0) as u8)]);
    papered(&mut out, &source.paper);
    number(&mut out, source.sections.len() as u64);
    for paper in source.sections.iter().flatten() { papered(&mut out, paper); }
    number(&mut out, source.papers.len() as u64);
    for (sum, paper) in &source.papers { out.extend(sum.to_le_bytes()); papered(&mut out, paper); }
    number(&mut out, source.parts.len() as u64);
    for paper in &source.parts { papered(&mut out, paper); }
    for apart in source.apart { number(&mut out, apart.into()); }
    styled(&mut out, &source.styles);
    for name in &source.named { text(&mut out, name); }
    for sum in source.heads { out.extend(sum.to_le_bytes()); }
    for place in source.places { let (list, level) = place.map_or((0, 0), |(list, level)| (list, level + 1)); number(&mut out, list.into()); out.push(level as u8); }
    text(&mut out, &source.text);
    let range = |out: &mut Vec<u8>, range: &Range<usize>| { number(out, range.start as u64); number(out, range.len() as u64); };
    number(&mut out, source.beside.len() as u64);
    for (what, count) in &source.beside { text(&mut out, what); number(&mut out, *count as u64); }
    number(&mut out, source.ahead.len() as u64);
    for one in &source.ahead { range(&mut out, one); }
    let headed = &source.headed;
    number(&mut out, headed.leads.len() as u64);
    for (id, name) in &headed.leads { text(&mut out, id); text(&mut out, name); }
    for one in &headed.shown { match one { Shown::Same => out.push(0), Shown::Blank => out.push(1), Shown::Part(name) => { out.push(2); text(&mut out, name); } } }
    number(&mut out, headed.others.len() as u64);
    for (name, foot) in &headed.others { text(&mut out, name); out.push(u8::from(*foot)); }
    number(&mut out, headed.papers.len() as u64);
    for paper in &headed.papers { papered(&mut out, paper); }
    number(&mut out, headed.sections.len() as u64);
    for one in &headed.sections { range(&mut out, one); }
    number(&mut out, headed.main as u64);
    out.push(u8::from(headed.even));
    number(&mut out, source.fragile.len() as u64);
    for (block, what) in &source.fragile { number(&mut out, *block as u64); text(&mut out, what); }
    number(&mut out, source.blocks.len() as u64);
    for block in &source.blocks { range(&mut out, &block.bytes); range(&mut out, &block.whole); number(&mut out, block.paragraphs as u64); out.push(block.bullet); out.push(u8::from(block.along) | u8::from(block.joined) << 1); }
    number(&mut out, source.definitions.len() as u64);
    for one in &source.definitions { for said in [&one.name, &one.to, &one.title] { text(&mut out, said); } range(&mut out, &one.bytes); }
    number(&mut out, source.marks.len() as u64);
    for one in &source.marks {
        for n in [one.origin.block(), one.origin.nth(), one.at, one.comment as usize, one.turn as usize, one.look.object as usize] { number(&mut out, n as u64); }
        text(&mut out, &one.name);
        for id in [one.look.link, one.look.face] { number(&mut out, u64::from(id)); }
        out.extend(one.look.marks.to_le_bytes());
        for colour in [one.look.colour, one.look.behind] { out.push(u8::from(colour.is_some())); out.extend(colour.into_iter().flatten()); }
        out.push(one.look.font.map_or(0, |font| font as u8 + 1));
        number(&mut out, one.look.size.unwrap_or(0).into());
        number(&mut out, apart(one.look.apart));
    }
    number(&mut out, source.stood.len() as u64);
    for (id, stood) in &source.stood { number(&mut out, u64::from(*id)); for (origin, at) in stood { for n in [origin.block(), origin.nth(), *at] { number(&mut out, n as u64); } } }
    // Pictures that a web page has within it.
    number(&mut out, source.album.len() as u64);
    for (name, taken) in &source.album { let bytes: &[u8] = taken.bytes.as_ref().map_or(&[], |bytes| bytes); text(&mut out, name); number(&mut out, bytes.len() as u64); out.extend_from_slice(bytes); }
    out.extend(pack(document, Place::default()));
    out
}

/// What `put` made, looked through.
pub fn take(bytes: &[u8]) -> Result<Read, String> {
    let (&first, rest) = bytes.split_first().ok_or(BROKEN)?;
    let mut from = Reader { bytes: rest };
    if first == 0 { return Err(from.text().filter(|why| !why.is_empty() && why.len() < 500 && !why.contains(char::is_control)).unwrap_or_else(|| BROKEN.into())); }
    let read = document(&mut from).ok_or(BROKEN)?;
    if weight(&read.0.paragraphs) > ROOM || !sound(&read.0) { return Err(BROKEN.into()); }
    Ok(read)
}

fn document(from: &mut Reader) -> Option<Read> {
    let format = match from.byte()? { 0 => Format::Markdown, 1 => Format::Odt, 2 => Format::Docx, _ => return None };
    let first = from.byte().filter(|&first| first < 16)?;
    let (own, recording, page, dressed) = (first & 1 > 0, first & 2 > 0, first & 4 > 0, first & 8 > 0);
    if page && format != Format::Markdown { return None; }
    let charset = match from.byte()? { 0 => None, nth => Some(*ALL.get(usize::from(nth) - 1)?) };
    let paper = from.paper()?;
    let sections = (0..from.count(16)?).map(|_| Some([from.paper()?, from.paper()?])).collect::<Option<Vec<_>>>()?;
    let papers = (0..from.count(16)?).map(|_| { let (sum, rest) = from.bytes.split_first_chunk()?; from.bytes = rest; Some((u64::from_le_bytes(*sum), from.paper()?)) }).collect::<Option<BTreeMap<u64, _>>>()?;
    let parts = (0..from.count(8)?).map(|_| from.paper()).collect::<Option<Vec<_>>>()?;
    let (apart, styles, mut named) = ([from.small()?, from.small()?], from.styles()?, <[String; SORTS.len()]>::default());
    for name in &mut named { *name = from.text()?; }
    let mut heads = crate::contents::Sums::default();
    for sum in &mut heads { let (bytes, rest) = from.bytes.split_first_chunk()?; (*sum, from.bytes) = (u64::from_le_bytes(*bytes), rest); }
    let mut places = crate::headings::Places::default();
    for place in &mut places { let (list, level) = (from.small()?, usize::from(from.byte().filter(|level| usize::from(*level) <= mind::numbers::LEVELS)?)); *place = level.checked_sub(1).map(|level| (list, level)); }
    let text = from.text()?;
    let range = |from: &mut Reader| -> Option<Range<usize>> {
        let (start, len): (usize, usize) = (from.small()?, from.small()?);
        let end = start.checked_add(len)?;
        (text.is_char_boundary(start) && text.is_char_boundary(end)).then_some(start..end)
    };
    let beside = (0..from.count(2)?).map(|_| Some((from.text()?, from.small()?))).collect::<Option<Left>>()?;
    let ahead = (0..from.count(2)?).map(|_| range(from)).collect::<Option<Vec<_>>>()?;
    let yes = |from: &mut Reader| match from.byte()? { 0 => Some(false), 1 => Some(true), _ => None };
    let leads = (0..from.count(2)?).map(|_| Some((from.text()?, from.text()?))).collect::<Option<BTreeMap<String, String>>>()?;
    let mut shown: [Shown; 6] = Default::default();
    for one in &mut shown { *one = match from.byte()? { 0 => Shown::Same, 1 => Shown::Blank, 2 => Shown::Part(from.text()?), _ => return None }; }
    let others = (0..from.count(2)?).map(|_| Some((from.text()?, yes(from)?))).collect::<Option<Vec<(String, bool)>>>()?;
    let sheets = (0..from.count(8)?).map(|_| from.paper()).collect::<Option<Vec<_>>>()?;
    let said = (0..from.count(2)?).map(|_| range(from)).collect::<Option<Vec<_>>>()?;
    let headed = Headed { leads, shown, others, papers: sheets, sections: said, main: from.small()?, even: yes(from)? };
    // Each of them is on a paper, and one of the sections stands for the text.
    if headed.others.len() > usize::from(OTHERS) || headed.papers.len() != headed.others.len() || headed.main > 0 && headed.main >= headed.sections.len() { return None; }
    let fragile = (0..from.count(2)?).map(|_| Some((from.small()?, from.text()?))).collect::<Option<Vec<(usize, String)>>>()?;
    // One block after another. The notes of a `.docx` file are read in the order of their signs, and may stand in another one in the file.
    let noted = |of: &Range<usize>| format == Format::Docx && ahead.iter().skip(2).take(2).any(|part| part.contains(&of.start) && of.end <= part.end);
    let mut last = 0;
    let blocks = (0..from.count(6)?).map(|_| {
        let (bytes, whole) = (range(from)?, range(from)?);
        if bytes.start < whole.start || bytes.end > whole.end { return None; }
        if !noted(&whole) { if whole.start < last { return None; } last = whole.end; }
        let (paragraphs, bullet, goes) = (from.small()?, from.byte().filter(u8::is_ascii)?, from.byte()?);
        Some(Block { bytes, whole, paragraphs, bullet, along: goes & 1 > 0, joined: goes & 2 > 0 })
    }).collect::<Option<Vec<Block>>>()?;
    let mut notes: Vec<Range<usize>> = blocks.iter().map(|block| block.whole.clone()).filter(noted).collect();
    notes.sort_by_key(|of| of.start);
    if notes.windows(2).any(|two| two[1].start < two[0].end) { return None; }
    let mut last = 0;
    let definitions = (0..from.count(5)?).map(|_| {
        let one = Definition { name: from.text()?, to: from.text()?, title: from.text()?, bytes: range(from)? };
        if one.bytes.start < last { return None; }
        last = one.bytes.end;
        Some(one)
    }).collect::<Option<Vec<Definition>>>()?;
    let marks = (0..from.count(12)?).map(|_| {
        let (origin, at, comment) = (Origin::of(from.small()?, from.small()?), from.small()?, from.small()?);
        let turn = match from.byte()? { 0 => Turn::Begins, 1 => Turn::Ends, 2 => Turn::Stands, _ => return None };
        let (object, name) = (from.small()?, from.text()?);
        let (link, face, marks) = (from.small()?, from.small()?, Marks::from_le_bytes([from.byte()?, from.byte()?]));
        if marks >= SMALL << 1 { return None; }
        let mut colour = || Some(match from.byte()? { 0 => None, 1 => Some([from.byte()?, from.byte()?, from.byte()?]), _ => return None });
        let look = Look { object, link, face, marks, colour: colour()?, behind: colour()?, font: match from.byte()? { 0 => None, 1 => Some(Font::Serif), 2 => Some(Font::Sans), _ => return None }, size: match from.small()? { 0 => None, size => Some(size) }, apart: from.apart()?, ..Look::default() };
        Some(Marked { origin, at, comment, name, turn, look })
    }).collect::<Option<Vec<Marked>>>()?;
    let stood = (0..from.count(7)?).map(|_| {
        let id = from.small()?;
        let mut place = || Some((Origin::of(from.small()?, from.small()?), from.small()?));
        Some((id, [place()?, place()?]))
    }).collect::<Option<BTreeMap<Id, _>>>()?;
    let mut room = pictures::LIMIT;
    let album = (0..from.count(3)?).map(|_| {
        let (name, len) = (from.text().filter(|name| !name.is_empty() && !name.contains(char::is_control))?, from.count(1).filter(|&len| len <= room.min(pictures::LARGEST))?);
        room -= len;
        let (bytes, rest) = from.bytes.split_at(len);
        from.bytes = rest;
        pictures::kind(bytes)?;
        let mut own = Vec::new();
        own.try_reserve_exact(len).ok()?;
        own.extend_from_slice(bytes);
        Some((name, Taken { name: String::new(), bytes: Some(Rc::new(own)), brought: true }))
    }).collect::<Option<BTreeMap<String, Taken>>>()?;
    let (mut document, _) = unpack(from.bytes)?;
    // No paragraph stands where the file has none.
    if document.paragraphs.iter().any(|p| p.origin.is_some_and(|origin| blocks.get(origin.block()).is_none_or(|block| origin.nth() >= block.paragraphs))) { return None; }
    // A mark stands in a paragraph the file has, between two characters, and is of a comment that is there.
    let there: BTreeMap<(usize, usize), &Paragraph> = if marks.is_empty() { BTreeMap::new() } else { document.paragraphs.iter().filter_map(|p| p.origin.map(|origin| ((origin.block(), origin.nth()), p))).collect() };
    let style = |id: Id| id == 0 || matches!(document.get(id), Some(Thing::Style(_)));
    if marks.iter().any(|mark| !there.get(&(mark.origin.block(), mark.origin.nth())).is_some_and(|p| p.text().is_char_boundary(mark.at)) || !document.comments.contains_key(&mark.comment) || !matches!(document.get(mark.look.object), Some(Thing::Kept(_))) || !style(mark.look.face) || mark.look.link != 0 && document.get(mark.look.link).is_none()) { return None; }
    if fragile.iter().any(|(block, _)| *block >= blocks.len()) { return None; }
    document.source = Source { format, page, dressed, own, recording, paper, sections, headed, papers, parts, apart, styles, named, heads, places, album, beside, ahead, fragile, text, blocks, definitions, marks, stood, ..Source::default() };
    Some((document, charset))
}
