//! Which format a file is in, told by its bytes (266-APP-0275), and the book it gives: EPUB (266-APP-0278), DOCX
//! (266-APP-0279), DOC (266-APP-0280), FB2, FB2 in a ZIP archive, or else a plain text. No system calls: tested on the host by tests/read_host.rs.
use crate::archive::Files;
use crate::book::Book;
use crate::charset::{self, Charset};
use crate::compound::MARK;
use crate::doc;
use crate::docx;
use crate::epub;
use crate::fb2::{self, Fb2};
use crate::text::Text;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::zip::Error;

/// What the files of Word for Windows 1, 2 and 6 begin with, and those of Word for DOS: none of them is a plain text.
const OLD: [&[u8]; 4] = [b"\x9B\xA5", b"\xDB\xA5", b"\xDC\xA5", b"\x31\xBE\x00\x00"];
/// What an EPUB file begins with: its first entry, stored as it is.
const EPUB: &[u8] = b"mimetypeapplication/epub+zip";
/// More files than this are not one book in its archive.
const FILES: usize = 64;

/// The bytes of `bytes` as a book, `most` of them unpacked at most, or why it is none.
pub fn book(bytes: Vec<u8>, charset: Option<Charset>, as_is: bool, most: usize) -> Result<Box<dyn Book>, String> {
    let bytes = if bytes.starts_with(b"PK\x03\x04") { match unpacked(bytes, most)? { Unpacked::Fb2(bytes) => bytes, Unpacked::Epub(bytes) => return Ok(Box::new(epub::book(bytes, most)?)), Unpacked::Docx(bytes) => return Ok(Box::new(docx::book(bytes, most)?)) } } else { bytes };
    if bytes.starts_with(MARK) { return Ok(Box::new(doc::book(bytes, most)?)); }
    if OLD.iter().any(|old| bytes.starts_with(old)) { return Err(String::from("a document of an early Word: of the old ones, those of Word 97 to 2003 are read")); }
    if fb2::is(&bytes) {
        // One in UTF-16 is held in UTF-8 beside it for a while.
        if bytes.len() > most / 2 && charset::guess(&bytes).unit() == 2 { return Err(format!("a book in UTF-16 larger than {} MB", most >> 21)); }
        return Ok(Box::new(Fb2::new(bytes, charset)));
    }
    Ok(Box::new(Text::new(bytes, charset, as_is)))
}

enum Unpacked { /** The document of an archive. */ Fb2(Vec<u8>), /** The archive itself. */ Epub(Vec<u8>), Docx(Vec<u8>) }

fn unpacked(mut bytes: Vec<u8>, most: usize) -> Result<Unpacked, String> {
    // Names in a code page, as archives of the old days have, are refused by the reader: a book's in FB2 is of no use here.
    let old = matches!(Files::open(&bytes).err(), Some(Error::Name)) && !bytes.get(30..).is_some_and(|bytes| bytes.starts_with(EPUB));
    if old { rename(&mut bytes); }
    let files = Files::open(&bytes).map_err(|error| Files::said(error))?;
    if epub::is(&files) { drop(files); return Ok(Unpacked::Epub(bytes)); }
    if docx::is(&files) { drop(files); return Ok(Unpacked::Docx(bytes)); }
    let ends = |name: &str| name.len() >= 4 && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b".fb2");
    let Some(entry) = files.iter().find(|entry| ends(entry.name)) else { return Err(String::from("an archive without a book that can be read")) };
    if files.len() > FILES { return Err(String::from("an archive of many files: unpack the book first")); }
    if entry.size > most as u64 { return Err(format!("the book in the archive is larger than {} MB", most >> 20)); }
    let (out, whole) = files.read(entry, most);
    if !whole { return Err(String::from("the book in the archive is damaged")); }
    if !fb2::is(&out) { return Err(String::from("the archive's book is not FB2")); }
    Ok(Unpacked::Fb2(out))
}

// Every name of an archive as plain characters of the same length, in its directory and before the entry itself.
fn rename(bytes: &mut [u8]) {
    let word = |bytes: &[u8], at: usize| bytes.get(at..at + 4).map_or(usize::MAX, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let half = |bytes: &[u8], at: usize| word(bytes, at) & 0xFFFF;
    let plain = |bytes: &mut [u8], at: usize, length: usize, nth: usize| if let Some(name) = bytes.get_mut(at..at.saturating_add(length)) {
        for (i, byte) in name.iter_mut().enumerate() { if !matches!(*byte, b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'.' | b'-' | b'_') { *byte = b'a' + (nth >> (i % 2 * 4) & 15) as u8; } }
    };
    let Some(end) = (0..bytes.len().saturating_sub(21)).rev().take(1 << 16).find(|&at| bytes[at..].starts_with(b"PK\x05\x06")) else { return };
    let mut at = word(bytes, end + 16);
    for nth in 0..half(bytes, end + 10) {
        if !bytes.get(at..).is_some_and(|entry| entry.starts_with(b"PK\x01\x02")) { return; }
        let (length, entry) = (half(bytes, at + 28), word(bytes, at + 42));
        plain(bytes, at + 46, length, nth);
        if bytes.get(entry..).is_some_and(|entry| entry.starts_with(b"PK\x03\x04")) { plain(bytes, entry + 30, length, nth); }
        at += 46 + length + half(bytes, at + 30) + half(bytes, at + 32);
    }
}
