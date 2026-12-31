//! ELF64 `PT_NOTE` `.mind_request` parser and streaming section lookup (`262-KRN-0356`, `100005-KRN-0416`, ABI 53+).

use crate::request_note::{read_request_note, request_note, More, REQUEST_MAGIC_OLD, REQUEST_NOTE};

pub const REQUEST_NOTE_NAME: &[u8; 5] = b"MIND\0";
pub const REQUEST_NOTE_TYPE: u32 = 1;
pub const ELF_REQUEST_NOTE_BYTES: usize = 12 + 8 + REQUEST_NOTE;

/// ELF64 `PT_NOTE` record carrying a program's `.mind_request` (`Elf64_Nhdr` + `"MIND\0"` + 20-byte `MINDREQ2` descriptor; 40 bytes).
#[repr(C, align(4))]
#[derive(Clone, Copy)]
pub struct ElfRequestNote(pub [u8; ELF_REQUEST_NOTE_BYTES]);

/// Builds the 40-byte ELF64 `PT_NOTE` for `mind::request!` (`262-KRN-0356`, `100005-KRN-0416`).
pub const fn elf_request_note(flags: u32, memory_mib: u32, more: More) -> ElfRequestNote {
    let d = request_note(flags, memory_mib, more);
    ElfRequestNote([
        5, 0, 0, 0,
        REQUEST_NOTE as u8, 0, 0, 0,
        1, 0, 0, 0,
        b'M', b'I', b'N', b'D', 0, 0, 0, 0,
        d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7],
        d[8], d[9], d[10], d[11], d[12], d[13], d[14], d[15],
        d[16], d[17], d[18], d[19],
    ])
}

/// Reads `(flags, memory_mib, more)` from an ELF64 image's `PT_NOTE` program headers (`262-KRN-0356`, `100005-KRN-0416`),
/// independent of section count. Refuses `MINDREQ1` by name and malformed notes (`MC-12.4`). When `allow_small_section_fallback`
/// is true (whole-file `< 8 MiB` images), falls back to reading a valid `MINDREQ2` `.mind_request` section if no `PT_NOTE`
/// is present (still refusing `MINDREQ1` by name).
pub fn elf_requests_with_fallback(
    read: &mut dyn FnMut(usize, &mut [u8]) -> usize,
    allow_small_section_fallback: bool,
) -> core::result::Result<(u32, u32, u32), &'static str> {
    let mut header = [0u8; 64];
    if read(0, &mut header) < 64 || &header[..7] != b"\x7fELF\x02\x01\x01" { return Err("NOT AN ELF64 IMAGE"); }
    let u16_at = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    let u32_at = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let u64_at = |b: &[u8], at: usize| u64::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3], b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
    let (phoff, phentsize, phnum) = (u64_at(&header, 0x20), u16_at(&header, 0x36), u16_at(&header, 0x38));
    if phnum > 0 && (phentsize != 56 || phnum > 1024) { return Err("INVALID ELF PROGRAM HEADERS"); }
    let mut found: Option<(u32, u32, u32)> = None;
    for i in 0..phnum {
        let mut ph = [0u8; 56];
        let Some(at) = phoff.checked_add(i * 56) else { return Err("ELF PHDR OVERFLOW") };
        if read(at, &mut ph) < 56 { return Err("TRUNCATED ELF PHDR"); }
        if u32_at(&ph, 0) != 4 { continue; } // PT_NOTE
        let (note_off, note_len) = (u64_at(&ph, 8), u64_at(&ph, 32));
        if note_len == 0 { continue; }
        if note_len > 65536 { return Err("ELF PT_NOTE TOO LARGE"); }
        let mut cursor = 0usize;
        while cursor < note_len {
            if note_len - cursor < 12 { return Err("TRUNCATED ELF PT_NOTE HEADER"); }
            let mut nhdr = [0u8; 12];
            let Some(pos) = note_off.checked_add(cursor) else { return Err("ELF PT_NOTE OVERFLOW") };
            if read(pos, &mut nhdr) < 12 { return Err("TRUNCATED ELF PT_NOTE"); }
            if &nhdr[..8] == REQUEST_MAGIC_OLD { return Err("A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN"); }
            if &nhdr[..7] == b"MINDREQ" { return Err("LEGACY UNHEADERED .mind_request (REBUILD WITH PT_NOTE)"); }
            let (namesz, descsz, ntype) = (u32_at(&nhdr, 0) as usize, u32_at(&nhdr, 4) as usize, u32_at(&nhdr, 8));
            let (Some(npad), Some(dpad)) = (namesz.checked_next_multiple_of(4), descsz.checked_next_multiple_of(4)) else {
                return Err("MALFORMED ELF PT_NOTE LENGTH");
            };
            let Some(step) = 12usize.checked_add(npad).and_then(|v| v.checked_add(dpad)) else { return Err("ELF PT_NOTE OVERFLOW") };
            if step > note_len - cursor { return Err("TRUNCATED ELF PT_NOTE BODY"); }
            let mut owner = [0u8; 8];
            let nread = namesz.min(owner.len());
            if nread > 0 && read(pos + 12, &mut owner[..nread]) < nread { return Err("TRUNCATED ELF PT_NOTE OWNER"); }
            let is_mind = namesz == 5 && &owner[..5] == REQUEST_NOTE_NAME;
            if is_mind && ntype == REQUEST_NOTE_TYPE {
                if found.is_some() { return Err("DUPLICATE MIND REQUEST NOTE"); }
                let mut desc = [0u8; 24];
                let dread = descsz.min(desc.len());
                if dread > 0 && read(pos + 12 + npad, &mut desc[..dread]) < dread { return Err("TRUNCATED MIND REQUEST NOTE"); }
                if dread >= 8 && &desc[..8] == REQUEST_MAGIC_OLD {
                    return Err("A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN");
                }
                if descsz != REQUEST_NOTE { return Err("MALFORMED MIND REQUEST NOTE SIZE"); }
                found = Some(read_request_note(&desc[..REQUEST_NOTE])?);
            } else if is_mind {
                return Err("UNKNOWN MIND PT_NOTE TYPE");
            }
            cursor += step;
        }
    }
    if found.is_none() {
        if let Some((sec_off, sec_sz)) = section(read, ".mind_request") {
            if sec_sz > 0 {
                let mut buf = [0u8; ELF_REQUEST_NOTE_BYTES];
                let take = sec_sz.min(buf.len());
                let got = read(sec_off, &mut buf[..take]);
                if got >= 8 && &buf[..8] == REQUEST_MAGIC_OLD {
                    return Err("A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN");
                }
                if got >= 28 && &buf[12..17] == REQUEST_NOTE_NAME && &buf[20..28] == REQUEST_MAGIC_OLD {
                    return Err("A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN");
                }
                if !allow_small_section_fallback {
                    return Err("LEGACY .mind_request SECTION WITHOUT PT_NOTE (REBUILD FOR ABI 53+)");
                }
                if sec_sz == ELF_REQUEST_NOTE_BYTES && got == ELF_REQUEST_NOTE_BYTES
                    && u32_at(&buf, 0) == 5 && u32_at(&buf, 4) == REQUEST_NOTE as u32 && u32_at(&buf, 8) == REQUEST_NOTE_TYPE
                    && &buf[12..17] == REQUEST_NOTE_NAME
                {
                    return read_request_note(&buf[20..40]);
                }
                if sec_sz == REQUEST_NOTE && got == REQUEST_NOTE {
                    return read_request_note(&buf[..REQUEST_NOTE]);
                }
                return Err("A REQUEST NOTE THAT IS NOT MINDREQ2");
            }
        }
    }
    Ok(found.unwrap_or((0, 0, 0)))
}

/// Strict `PT_NOTE` reader requiring `PT_NOTE` when `.mind_request` is present (`262-KRN-0356`, `100005-KRN-0416`).
pub fn elf_requests(read: &mut dyn FnMut(usize, &mut [u8]) -> usize) -> core::result::Result<(u32, u32, u32), &'static str> {
    elf_requests_with_fallback(read, false)
}

/// Where the section `name` (e.g. `.mind_about`) is in an ELF64 file read through `read(offset, buffer) -> bytes
/// read`: its offset and size. Streams arbitrary section counts and `.shstrtab` sizes (`262-KRN-0356`).
pub fn section(read: &mut dyn FnMut(usize, &mut [u8]) -> usize, name: &str) -> Option<(usize, usize)> {
    let want = name.as_bytes();
    if want.len() >= 128 { return None; }
    let mut header = [0u8; 64];
    if read(0, &mut header) < 64 || &header[..4] != b"\x7fELF" { return None; }
    let u16_at = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    let u32_at = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
    let u64_at = |b: &[u8], at: usize| u64::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3], b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
    let (shoff, entry) = (u64_at(&header, 0x28), u16_at(&header, 0x3A));
    if shoff == 0 || entry != 64 { return None; }
    let (mut count, mut names_index) = (u16_at(&header, 0x3C), u16_at(&header, 0x3E));
    if count == 0 || names_index == 0xFFFF {
        let mut s0 = [0u8; 64];
        if read(shoff, &mut s0) < 64 { return None; }
        if count == 0 { count = u64_at(&s0, 0x20); }
        if names_index == 0xFFFF { names_index = u32_at(&s0, 0x28); }
    }
    if count == 0 || count > 65535 || names_index >= count { return None; }
    let mut strtab = [0u8; 64];
    if read(shoff.checked_add(names_index * 64)?, &mut strtab) < 64 { return None; }
    let (str_off, str_size) = (u64_at(&strtab, 0x18), u64_at(&strtab, 0x20));
    if str_size == 0 { return None; }
    let mut win = [0u8; 4096];
    let mut win_at = 0usize;
    let mut win_len = str_size.min(win.len());
    if read(str_off, &mut win[..win_len]) < win_len { return None; }
    let mut batch = [0u8; 64 * 64];
    let mut base = 0usize;
    while base < count {
        let n = (count - base).min(64);
        if read(shoff.checked_add(base * 64)?, &mut batch[..n * 64]) < n * 64 { return None; }
        for i in 0..n {
            let s = &batch[i * 64..(i + 1) * 64];
            let at = u32_at(s, 0);
            if at.checked_add(want.len() + 1).is_none_or(|end| end > str_size) { continue; }
            if !(at >= win_at && at + want.len() + 1 <= win_at + win_len) {
                win_at = at & !2047;
                win_len = (str_size - win_at).min(win.len());
                if read(str_off.checked_add(win_at)?, &mut win[..win_len]) < win_len { return None; }
            }
            let rel = at - win_at;
            if &win[rel..rel + want.len()] == want && win[rel + want.len()] == 0 {
                return Some((u64_at(s, 0x18), u64_at(s, 0x20)));
            }
        }
        base += n;
    }
    None
}

/// The interpreter an ELF64 image asks for (`PT_INTERP`), as a program of a system with shared libraries does; the kernel
/// runs no such image (205-UPD-0068). `None` for one without it, or whose headers are not whole.
pub fn elf_interpreter(image: &[u8]) -> Option<&str> {
    let number = |at: usize, bytes: usize| image.get(at..at.checked_add(bytes)?).map(|b| b.iter().rev().fold(0usize, |n, &b| n << 8 | b as usize));
    if image.get(..5)? != b"\x7fELF\x02" || number(0x36, 2)? != 56 { return None; }
    let (first, count) = (number(0x20, 8)?, number(0x38, 2)?);
    let header = (0..count).filter_map(|i| first.checked_add(i * 56)).find(|&at| number(at, 4) == Some(3))?;
    let (at, len) = (number(header + 8, 8)?, number(header + 32, 8)?);
    let name = image.get(at..at.checked_add(len)?)?;
    core::str::from_utf8(name.split(|&b| b == 0).next()?).ok().filter(|n| !n.is_empty() && n.bytes().all(|b| (0x20..0x7f).contains(&b)))
}
