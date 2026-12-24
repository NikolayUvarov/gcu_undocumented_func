//! Which format a file is in, told by its bytes (266-APP-0275), and the book it gives: FB2, FB2 in a ZIP archive, or else
//! a plain text. No system calls: tested on the host by tests/read_host.rs.
use crate::book::Book;
use crate::charset::{self, Charset};
use crate::fb2::{self, Fb2};
use crate::text::Text;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::zip::{Archive, Error, Limits};

/// The bytes of `bytes` as a book, `most` of them unpacked at most, or why it is none.
pub fn book(bytes: Vec<u8>, charset: Option<Charset>, as_is: bool, most: usize) -> Result<Box<dyn Book>, String> {
    let bytes = if bytes.starts_with(b"PK\x03\x04") { unpacked(bytes, most)? } else { bytes };
    if fb2::is(&bytes) {
        // One in UTF-16 is held in UTF-8 beside it for a while.
        if bytes.len() > most / 2 && charset::guess(&bytes).unit() == 2 { return Err(format!("a book in UTF-16 larger than {} MB", most >> 21)); }
        return Ok(Box::new(Fb2::new(bytes, charset)));
    }
    Ok(Box::new(Text::new(bytes, charset, as_is)))
}

// The FB2 document of an archive.
fn unpacked(mut bytes: Vec<u8>, most: usize) -> Result<Vec<u8>, String> {
    let limits = Limits { entries: 64, name: 255, entry: most as u64, total: 4 * most as u64, ratio: 400 };
    let said = |error: Error| match error {
        Error::Limit => format!("the archive holds more than {} MB, or more than one book", most >> 20),
        Error::Encrypted => String::from("the archive is encrypted"),
        error => format!("the archive cannot be read: {:?}", error),
    };
    // Names in a code page, as archives of the old days have, are refused by the reader: the book's is of no use here.
    if matches!(Archive::open(&bytes, limits).err(), Some(Error::Name)) { rename(&mut bytes); }
    let archive = Archive::open(&bytes, limits).map_err(said)?;
    let ends = |name: &str| name.len() >= 4 && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b".fb2");
    let Some(entry) = archive.entries().find(|entry| ends(entry.name)) else { return Err(String::from("an archive without a book that can be read")) };
    let mut out = Vec::new();
    if out.try_reserve_exact(entry.size as usize).is_err() { return Err(String::from("no memory for the book")); }
    archive.read(&entry, &mut |piece| { out.extend_from_slice(piece); true }).map_err(said)?;
    if !fb2::is(&out) { return Err(String::from("the archive's book is not FB2")); }
    Ok(out)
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
