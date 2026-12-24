//! The thumbnails kept from one time to the next (267-APP-0281), a file for each picture in the program's own directory: it
//! says which file it was made of, how large that was and when it was written, so one of a file changed since is made
//! again. No system calls: tested on the host by tests/gallery_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A thumbnail's largest size.
pub const SIZE: (usize, usize) = (160, 120);
/// What the names of the files end with, and what they begin with.
const KIND: &str = ".thumb";
const MARK: &[u8; 8] = b"MINDTH2\n";
/// The most files kept and the most bytes in them; past either the oldest go.
pub const MOST: usize = 4096;
pub const BYTES: u64 = 32 << 20;
/// The largest file one is: 160 by 120 pixels take some 10 KB.
pub const LARGEST: usize = 128 << 10;

/// The file a thumbnail is of: its path, its size and when it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source<'a> { pub path: &'a str, pub size: u32, pub modified: u32 }

/// The name of the file the thumbnail of the picture at `path` is kept in (FNV-1a, 64 bits).
pub fn name(path: &str) -> String {
    format!("{:016x}{}", path.bytes().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x100_0000_01B3)), KIND)
}

/// Whether a file of the directory is one of these.
pub fn ours(name: &str) -> bool { name.ends_with(KIND) }

/// What is known of a picture or a video: its size as it is shown, and a video's length in milliseconds; 0: a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown { pub size: (usize, usize), pub ms: u32 }

/// What is kept: what is known of it, and the thumbnail, a JPEG.
pub fn write(source: Source, shown: Shown, jpeg: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(32 + source.path.len() + jpeg.len());
    out.extend_from_slice(MARK);
    for value in [source.size, source.modified, shown.size.0 as u32, shown.size.1 as u32, shown.ms, source.path.len() as u32] { out.extend_from_slice(&value.to_le_bytes()); }
    out.extend_from_slice(source.path.as_bytes());
    out.extend_from_slice(jpeg);
    out
}

/// What is known and the JPEG kept in `data`, if it was made of that very file: two paths may share a name, and a file may
/// have been written again.
pub fn read<'a>(data: &'a [u8], source: Source) -> Option<(Shown, &'a [u8])> {
    let rest = data.strip_prefix(MARK)?;
    let value = |i: usize| rest.get(i * 4..i * 4 + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if (value(0)?, value(1)?, value(5)? as usize) != (source.size, source.modified, source.path.len()) { return None; }
    let jpeg = rest.get(24..)?.strip_prefix(source.path.as_bytes())?;
    Some((Shown { size: (value(2)? as usize, value(3)? as usize), ms: value(4)? }, jpeg))
}

/// The files to remove, the oldest first, so that no more than `MOST` of no more than `BYTES` stay; each is given by its
/// name, size and when it was written.
pub fn over(mut files: Vec<(String, u32, u32)>) -> Vec<String> {
    files.sort_by_key(|file| core::cmp::Reverse(file.2));
    let mut bytes = 0;
    let keep = files.iter().take(MOST).take_while(|file| { bytes += file.1 as u64; bytes <= BYTES }).count();
    files.drain(keep..).rev().map(|file| file.0).collect()
}
