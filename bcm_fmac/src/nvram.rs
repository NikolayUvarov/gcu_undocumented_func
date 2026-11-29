//! The board's NVRAM text as a Broadcom chip's firmware reads it from the end of its RAM (100004-MOB-0015): each
//! `key=value` line ended by a NUL, comments (from `#`) and blank lines left out; one more NUL; zeros to a whole word;
//! then a word of that length in words, its complement in the upper half, which the firmware finds in RAM's last word.

/// Why the text was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Line `n` (from 1) is not `key=value`: no `=`, an empty key, or a byte that is not printable ASCII.
    Line(usize),
    /// The packed variables do not fit in the buffer given.
    TooLong(usize),
}

fn key_byte(byte: u8) -> bool { byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'/' | b'.' | b'-') }

/// `text` packed into `out`; the bytes written, the length word last.
pub fn pack(text: &[u8], out: &mut [u8]) -> Result<usize, Error> {
    let mut at = 0;
    for (number, line) in text.split(|&b| b == b'\n').enumerate() {
        let line = match line.iter().position(|&b| b == b'#') { Some(end) => &line[..end], None => line };
        let line = line.trim_ascii();
        if line.is_empty() { continue; }
        let equals = line.iter().position(|&b| b == b'=').ok_or(Error::Line(number + 1))?;
        if equals == 0 || !line[..equals].iter().all(|&b| key_byte(b)) || !line.iter().all(|&b| (0x20..0x7F).contains(&b)) { return Err(Error::Line(number + 1)); }
        if at + line.len() + 1 > out.len() { return Err(Error::TooLong(at + line.len() + 1)); }
        out[at..at + line.len()].copy_from_slice(line);
        out[at + line.len()] = 0;
        at += line.len() + 1;
    }
    let padded = (at + 1).next_multiple_of(4);
    if padded + 4 > out.len() { return Err(Error::TooLong(padded + 4)); }
    out[at..padded].fill(0);
    let words = (padded / 4) as u32;
    out[padded..padded + 4].copy_from_slice(&((!words) << 16 | words & 0xFFFF).to_le_bytes());
    Ok(padded + 4)
}

/// The length word `pack` ends with, for a packed text of `bytes` before it.
pub fn token(bytes: usize) -> u32 { let words = (bytes / 4) as u32; (!words) << 16 | words & 0xFFFF }

/// The value of `key` in packed variables.
pub fn value<'a>(packed: &'a [u8], key: &str) -> Option<&'a [u8]> {
    packed.split(|&b| b == 0).find_map(|entry| entry.strip_prefix(key.as_bytes()).and_then(|rest| rest.strip_prefix(b"=")))
}
