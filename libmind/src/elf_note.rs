//! ELF64 `PT_NOTE` `.mind_request` parser and streaming section lookup (`262-KRN-0356`, ABI 53).

pub const REQUEST_NOTE_NAME: &[u8; 5] = b"MIND\0";
pub const REQUEST_NOTE_TYPE: u32 = 1;
pub const REQUEST_MAGIC: &[u8; 8] = b"MINDREQ1";
pub const REQUEST_NOTE_BYTES: usize = 36;

/// ELF64 `PT_NOTE` record carrying a program's `.mind_request` (`Elf64_Nhdr` + `"MIND\0"` + 16-byte `MINDREQ1` descriptor; ABI 53, 262-KRN-0356).
#[repr(C, align(4))]
#[derive(Clone, Copy)]
pub struct RequestNote(pub [u8; REQUEST_NOTE_BYTES]);

/// Builds the 36-byte ELF64 `PT_NOTE` for `mind::request!`.
pub const fn request_note(flags: u32, memory_mib: u32) -> RequestNote {
    let (f, m) = (flags.to_le_bytes(), memory_mib.to_le_bytes());
    RequestNote([
        5, 0, 0, 0,
        16, 0, 0, 0,
        1, 0, 0, 0,
        b'M', b'I', b'N', b'D', 0, 0, 0, 0,
        b'M', b'I', b'N', b'D', b'R', b'E', b'Q', b'1',
        f[0], f[1], f[2], f[3],
        m[0], m[1], m[2], m[3],
    ])
}

/// Reads `(flags, memory_mib)` from an ELF64 image's `PT_NOTE` program headers (`262-KRN-0356`, ABI 53), independent of
/// section count. Refuses malformed `PT_NOTE` records and legacy un-headered `.mind_request` sections (`MC-12.4`).
pub fn elf_requests(read: &mut dyn FnMut(usize, &mut [u8]) -> usize) -> core::result::Result<(u32, u32), &'static str> {
    let mut header = [0u8; 64];
    if read(0, &mut header) < 64 || &header[..7] != b"\x7fELF\x02\x01\x01" { return Err("NOT AN ELF64 IMAGE"); }
    let u16_at = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    let u32_at = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let u64_at = |b: &[u8], at: usize| u64::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3], b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
    let (phoff, phentsize, phnum) = (u64_at(&header, 0x20), u16_at(&header, 0x36), u16_at(&header, 0x38));
    if phnum > 0 && (phentsize != 56 || phnum > 1024) { return Err("INVALID ELF PROGRAM HEADERS"); }
    let mut found: Option<(u32, u32)> = None;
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
            if &nhdr[..7] == b"MINDREQ" { return Err("LEGACY UNHEADERED .mind_request (REBUILD FOR ABI 53)"); }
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
                if descsz != 16 { return Err("MALFORMED MIND REQUEST NOTE SIZE"); }
                let mut desc = [0u8; 16];
                if read(pos + 12 + npad, &mut desc) < 16 { return Err("TRUNCATED MIND REQUEST NOTE"); }
                if &desc[..8] != REQUEST_MAGIC { return Err("UNSUPPORTED MIND REQUEST MAGIC"); }
                found = Some((u32_at(&desc, 8), u32_at(&desc, 12)));
            } else if is_mind {
                return Err("UNKNOWN MIND PT_NOTE TYPE");
            }
            cursor += step;
        }
    }
    if found.is_none() {
        if let Some((_, sz)) = section(read, ".mind_request") {
            if sz > 0 { return Err("LEGACY .mind_request SECTION WITHOUT PT_NOTE (REBUILD FOR ABI 53)"); }
        }
    }
    Ok(found.unwrap_or((0, 0)))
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
