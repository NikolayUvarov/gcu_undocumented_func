//! The files of an archive a book is made of (266-APP-0278): found by their names and unpacked one at a time. No system
//! calls: tested on the host by tests/read_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::zip::{Archive, Entry, Error, Limits};

/// Files in an archive, and how many times larger than itself it may be unpacked.
const ENTRIES: usize = 16 * 1024;
const TIMES: u64 = 8;
/// Deflate makes no more of a byte: the sizes themselves are what is bounded.
const RATIO: u64 = 1100;

/// What an archive holds, in the order of the names.
pub struct Files<'a> { archive: Archive<'a>, entries: Vec<Entry<'a>> }

impl<'a> Files<'a> {
    /// `most`: the bytes of the largest file that is unpacked.
    pub fn open(bytes: &'a [u8], most: usize) -> Result<Self, Error> {
        let archive = Archive::open(bytes, Limits { entries: ENTRIES, name: 1024, entry: most as u64, total: TIMES * most as u64, ratio: RATIO })?;
        let mut entries: Vec<Entry<'a>> = archive.entries().collect();
        entries.sort_unstable_by_key(|entry| entry.name);
        Ok(Self { archive, entries })
    }

    /// Why an archive is refused.
    pub fn said(error: Error, most: usize) -> String {
        match error {
            Error::Limit => format!("the archive holds a file larger than {} MB, or too many files", most >> 20),
            Error::Encrypted => String::from("the archive is encrypted"),
            Error::Name => String::from("the archive has two files of one name, or a name that is none"),
            error => format!("the archive cannot be read: {:?}", error),
        }
    }

    pub fn len(&self) -> usize { self.entries.len() }
    pub fn iter(&self) -> impl Iterator<Item = &Entry<'a>> { self.entries.iter() }

    /// The file of this name; one whose letters are of another case, if there is no other.
    pub fn find(&self, name: &str) -> Option<&Entry<'a>> {
        match self.entries.binary_search_by_key(&name, |entry| entry.name) {
            Ok(at) => Some(&self.entries[at]),
            Err(_) => self.entries.iter().find(|entry| entry.name.eq_ignore_ascii_case(name)),
        }
    }

    /// The first `most` bytes of a file, and whether it was read as far as that and is whole.
    pub fn read(&self, entry: &Entry<'_>, most: usize) -> (Vec<u8>, bool) {
        let mut out = Vec::new();
        if out.try_reserve_exact(most.min(entry.size as usize)).is_err() { return (out, false); }
        let end = self.archive.read(entry, &mut |piece| { out.extend_from_slice(&piece[..piece.len().min(most - out.len())]); out.len() < most });
        let whole = end.is_ok() || out.len() == most;
        (out, whole)
    }
}
