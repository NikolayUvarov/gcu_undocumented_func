//! Files that are ZIP archives of XML documents (258-APP-0341): how `.odt` is read. No system calls: tested on the host by
//! tests/write_odt_host.rs.
use crate::xml::{unescape, Tag};
use crate::zip;
use alloc::string::String;
use alloc::vec::Vec;

/// Whether these are the first bytes of a ZIP archive.
pub fn is(bytes: &[u8]) -> bool { bytes.starts_with(b"PK\x03\x04") }

/// The value of an attribute as it is written there, whatever its prefix.
pub fn said<'a>(tag: &Tag<'a>, name: &str) -> Option<&'a str> { core::str::from_utf8(tag.attribute(name)?).ok() }
/// The same with its references as the characters they name; empty without one.
pub fn owned(tag: &Tag, name: &str) -> String { let mut out = String::new(); unescape(said(tag, name).unwrap_or(""), &mut out); out }

pub struct Files<'a> { pub archive: zip::Archive<'a>, /** The longest document inside that is read, in bytes. */ largest: usize }
impl<'a> Files<'a> {
    /// The archive these bytes are; `broken` says what they are if they are none.
    pub fn open(bytes: &'a [u8], largest: usize, broken: &'static str) -> Result<Self, &'static str> {
        let limits = zip::Limits { entry: 1 << 30, total: 2 << 30, ratio: 2000, ..zip::Limits::PACKAGE };
        // Some have something of their maker's own after the archive's end.
        let whole = bytes.len().checked_sub(22).and_then(|last| (last.saturating_sub(0xFFFF)..=last).rev().find_map(|at| { let end = at + 22 + u16::from_le_bytes([bytes[at + 20], bytes[at + 21]]) as usize; (bytes[at..].starts_with(b"PK\x05\x06") && end <= bytes.len()).then_some(end) }));
        let archive = zip::Archive::open(&bytes[..whole.unwrap_or(bytes.len())], limits).map_err(|error| match error { zip::Error::Limit => "the file is too large", zip::Error::Name => "the file has parts with names that lead out of it, or two of one name", zip::Error::Encrypted => "the file is locked with a password", _ => broken })?;
        Ok(Self { archive, largest })
    }
    pub fn has(&self, name: &str) -> bool { self.archive.find(name).is_some() }
    /// A document inside, whole; none: there is no such one.
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, &'static str> {
        let Some(entry) = self.archive.find(name) else { return Ok(None) };
        if entry.size as usize > self.largest { return Err("the file is too large"); }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(entry.size as usize).map_err(|_| "there is no memory for the file")?;
        self.archive.read(&entry, &mut |piece| { bytes.extend_from_slice(piece); true }).map_err(|_| "the file is damaged")?;
        Ok(Some(bytes))
    }
}
