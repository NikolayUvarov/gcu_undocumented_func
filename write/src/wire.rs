//! What the worker that reads a file answers (258-APP-0341, MC-11.11): the document, with where each paragraph stands in the
//! file, or why it could not be read. The program trusts it no more than the file: whatever comes is looked through before it
//! is a document. No system calls: tested on the host by tests/write_odt_host.rs.
use crate::containers::sound;
use crate::doc::*;
use crate::editing::{weight, Place, ROOM};
use crate::packed::{number, pack, text, unpack, Reader};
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
    out.extend([1, source.format as u8, u8::from(source.own), charset.map_or(0, |charset| 1 + ALL.iter().position(|one| *one == charset).unwrap_or(0) as u8)]);
    text(&mut out, &source.text);
    let range = |out: &mut Vec<u8>, range: &Range<usize>| { number(out, range.start as u64); number(out, range.len() as u64); };
    number(&mut out, source.beside.len() as u64);
    for (what, count) in &source.beside { text(&mut out, what); number(&mut out, *count as u64); }
    number(&mut out, source.ahead.len() as u64);
    for one in &source.ahead { range(&mut out, one); }
    number(&mut out, source.fragile.len() as u64);
    for (block, what) in &source.fragile { number(&mut out, *block as u64); text(&mut out, what); }
    number(&mut out, source.blocks.len() as u64);
    for block in &source.blocks { range(&mut out, &block.bytes); range(&mut out, &block.whole); number(&mut out, block.paragraphs as u64); out.push(block.bullet); }
    number(&mut out, source.definitions.len() as u64);
    for one in &source.definitions { for said in [&one.name, &one.to, &one.title] { text(&mut out, said); } range(&mut out, &one.bytes); }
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
    let own = from.byte()? != 0;
    let charset = match from.byte()? { 0 => None, nth => Some(*ALL.get(usize::from(nth) - 1)?) };
    let text = from.text()?;
    let range = |from: &mut Reader| -> Option<Range<usize>> {
        let (start, len): (usize, usize) = (from.small()?, from.small()?);
        let end = start.checked_add(len)?;
        (text.is_char_boundary(start) && text.is_char_boundary(end)).then_some(start..end)
    };
    let beside = (0..from.count(2)?).map(|_| Some((from.text()?, from.small()?))).collect::<Option<Left>>()?;
    let ahead = (0..from.count(2)?).map(|_| range(from)).collect::<Option<Vec<_>>>()?;
    let fragile = (0..from.count(2)?).map(|_| Some((from.small()?, from.text()?))).collect::<Option<Vec<(usize, String)>>>()?;
    // One block after another.
    let mut last = 0;
    let blocks = (0..from.count(6)?).map(|_| {
        let (bytes, whole) = (range(from)?, range(from)?);
        if whole.start < last || bytes.start < whole.start || bytes.end > whole.end { return None; }
        last = whole.end;
        Some(Block { bytes, whole, paragraphs: from.small()?, bullet: from.byte().filter(u8::is_ascii)? })
    }).collect::<Option<Vec<Block>>>()?;
    let mut last = 0;
    let definitions = (0..from.count(5)?).map(|_| {
        let one = Definition { name: from.text()?, to: from.text()?, title: from.text()?, bytes: range(from)? };
        if one.bytes.start < last { return None; }
        last = one.bytes.end;
        Some(one)
    }).collect::<Option<Vec<Definition>>>()?;
    let (mut document, _) = unpack(from.bytes)?;
    // No paragraph stands where the file has none.
    if document.paragraphs.iter().any(|p| p.origin.is_some_and(|origin| blocks.get(origin.block).is_none_or(|block| origin.nth >= block.paragraphs))) { return None; }
    if fragile.iter().any(|(block, _)| *block >= blocks.len()) { return None; }
    document.source = Source { format, own, beside, ahead, fragile, text, blocks, definitions, ..Source::default() };
    Some((document, charset))
}
