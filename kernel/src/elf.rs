// Checked static PIE loader. Each launch loads the original file again, so no
// writable globals, .bss, GOT pointers or application-local stacks are shared.
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;
const PT_TLS: u32 = 7; // one TLS template segment per image (650-KRN-0354)
const PT_GNU_STACK: u32 = 0x6474_e551; // its p_memsz: the stack the program asks for (262-KRN-0164)
#[cfg(target_arch = "x86_64")]
const MACHINE: u16 = 62; // x86-64
#[cfg(any(target_arch = "aarch64", target_arch = "wasm64"))]
const MACHINE: u16 = 183; // AArch64 (on wasm, the emulator's, 215-PRT-0017)

fn u16_at(data: &[u8], at: usize) -> u16 { u16::from_le_bytes(data[at..at + 2].try_into().unwrap()) }
fn u32_at(data: &[u8], at: usize) -> u32 { u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) }
fn word(data: &[u8], at: usize) -> usize { u64::from_le_bytes(data[at..at + 8].try_into().unwrap()) as usize }
fn range(start: usize, len: usize, limit: usize) -> Result<core::ops::Range<usize>, &'static str> {
    let end = start.checked_add(len).ok_or("ELF RANGE OVERFLOW")?;
    if end > limit { return Err("ELF RANGE OUT OF BOUNDS"); }
    Ok(start..end)
}

pub struct Image<'a> {
    data: &'a [u8],
    headers: &'a [u8],
    min: usize,
    pub size: usize,
    pub stack: usize, // the task's stack in bytes, whole pages
    tls: (usize, usize, usize, usize), // (vaddr - min, filesz, memsz, align)
    entry: usize,
}

impl<'a> Image<'a> {
    // Each loaded segment's pages: their offset, their length, its flags, and how many bytes are lazy zero pages at the end
    // (a large .bss: whole pages past the file data of a writable segment, 000-KRN-0431).
    pub fn page_segments(&self) -> impl Iterator<Item = (usize, usize, u32, usize)> + '_ {
        self.headers.chunks_exact(56).filter(|p| u32_at(p, 0) == PT_LOAD && word(p, 40) != 0).map(|p| {
            let start = (word(p, 16) - self.min) & !4095;
            let end = |bytes: usize| (word(p, 16) - self.min + bytes).next_multiple_of(4096) - start;
            let (len, flags) = (end(word(p, 40)), u32_at(p, 4));
            (start, len, flags, if flags & 2 != 0 && len - end(word(p, 32)) >= crate::abi::LAZY_BSS_MIN { len - end(word(p, 32)) } else { 0 })
        })
    }
    pub fn copy_segment(&self, seg_off: usize, seg_len: usize, mut write: impl FnMut(usize, &[u8])) {
        for p in self.headers.chunks_exact(56).filter(|p| u32_at(p, 0) == PT_LOAD && word(p, 32) != 0) {
            let (dest, filesz) = (word(p, 16) - self.min, word(p, 32));
            if dest >= seg_off && dest + filesz <= seg_off + seg_len { write(dest, &self.data[word(p, 8)..word(p, 8) + filesz]); }
        }
    }
    pub fn relocate(&self, base: usize, mut read_word: impl FnMut(usize) -> Option<u64>, mut write_word: impl FnMut(usize, u64) -> bool) -> Result<usize, &'static str> {
        for p in self.headers.chunks_exact(56).filter(|p| u32_at(p, 0) == PT_DYNAMIC) {
            crate::elf_reloc::apply_with(self.size, self.min as u64, base as u64, word(p, 16) as u64, word(p, 32), &mut read_word, &mut write_word)?;
        }
        base.checked_add(self.entry - self.min).ok_or("ELF ENTRY OVERFLOW")
    }
    // Where the loaded image holds its program headers (0 where no segment's file data holds them), and their number.
    pub fn headers_at(&self, base: usize) -> (usize, usize) {
        let (at, len) = (word(self.data, 32), self.headers.len());
        let p = self.headers.chunks_exact(56).find(|p| u32_at(p, 0) == PT_LOAD && at >= word(p, 8) && at + len <= word(p, 8) + word(p, 32));
        (p.map_or(0, |p| base + word(p, 16) - self.min + at - word(p, 8)), len / 56)
    }
    pub fn tls(&self, base: usize) -> crate::abi::TlsTemplate {
        let (off, filesz, memsz, align) = self.tls;
        if memsz == 0 { return crate::abi::TlsTemplate::default(); }
        crate::abi::TlsTemplate { vaddr: if filesz == 0 { 0 } else { (base + off) as u64 }, filesz: filesz as u64, memsz: memsz as u64, align: align as u64 }
    }
    pub fn parse(data: &'a [u8]) -> Result<Self, &'static str> {
        if data.len() < 64 || &data[..7] != b"\x7fELF\x02\x01\x01" || u16_at(data, 16) != 3 || u16_at(data, 18) != MACHINE || u32_at(data, 20) != 1 || u16_at(data, 52) != 64 || u16_at(data, 54) != 56 {
            return Err("EXPECTED STATIC PIE ELF");
        }
        let headers = &data[range(word(data, 32), u16_at(data, 56) as usize * 56, data.len())?];
        let (mut min, mut max, entry) = (usize::MAX, 0, word(data, 24));
        let (mut executable_entry, mut dynamic_count, mut tls_count, mut stack) = (false, 0, 0, 0);
        let mut tls_seg: Option<(usize, usize, usize, usize)> = None;
        for p in headers.chunks_exact(56) {
            match u32_at(p, 0) {
                PT_LOAD => {
                    let (flags, offset, address, filesz, memsz, align) = (u32_at(p, 4), word(p, 8), word(p, 16), word(p, 32), word(p, 40), word(p, 48));
                    if flags & 3 == 3 { return Err("WRITABLE AND EXECUTABLE ELF SEGMENT"); }
                    if filesz > memsz || (align > 1 && (!align.is_power_of_two() || align > 4096 || address % align != offset % align)) {
                        return Err("INVALID ELF SEGMENT");
                    }
                    range(offset, filesz, data.len())?;
                    let end = address.checked_add(memsz).ok_or("ELF SEGMENT OVERFLOW")?;
                    if memsz != 0 { min = min.min(address & !4095); max = max.max(end); }
                    executable_entry |= flags & 1 != 0 && entry >= address && entry < end;
                }
                PT_DYNAMIC => dynamic_count += 1,
                PT_GNU_STACK => stack = word(p, 40),
                PT_INTERP => return Err("ELF INTERPRETER NOT SUPPORTED"),
                PT_TLS => {
                    tls_count += 1;
                    if tls_count > 1 { return Err("MULTIPLE ELF PT_TLS SEGMENTS"); }
                    let (offset, address, filesz, memsz, align) = (word(p, 8), word(p, 16), word(p, 32), word(p, 40), word(p, 48));
                    if (memsz != 0 || align != 0) && (!align.is_power_of_two() || align > 4096) { return Err("INVALID ELF PT_TLS ALIGNMENT"); }
                    if filesz > memsz || (filesz > 0 && address % align != offset % align) { return Err("INVALID ELF PT_TLS SEGMENT"); }
                    range(offset, filesz, data.len())?;
                    if memsz != 0 { tls_seg = Some((address, filesz, memsz, align)); }
                }
                _ => {}
            }
        }
        let size = max.checked_sub(min).ok_or("ELF HAS NO LOAD SEGMENTS")?;
        if size > crate::abi::IMAGE_MAX { return Err("ELF IMAGE ABOVE 512 MIB"); }
        if size == 0 || !executable_entry || dynamic_count > 1 { return Err("INVALID ELF IMAGE OR ENTRY POINT"); }
        let span = |p: &[u8]| ((word(p, 16) - min) & !4095, (word(p, 16) - min + word(p, 40)).next_multiple_of(4096));
        for (i, p) in headers.chunks_exact(56).enumerate().filter(|(_, p)| u32_at(p, 0) == PT_LOAD && word(p, 40) != 0) {
            let (s, e) = span(p);
            if headers.chunks_exact(56).take(i).filter(|q| u32_at(p, 0) == PT_LOAD && u32_at(q, 0) == PT_LOAD && word(q, 40) != 0).any(|q| { let (qs, qe) = span(q); s < qe && qs < e }) {
                return Err("OVERLAPPING ELF LOAD SEGMENTS");
            }
        }
        let tls = match tls_seg {
            None => (0, 0, 0, 0),
            Some((_, 0, memsz, align)) => (0, 0, memsz, align),
            Some((addr, filesz, memsz, align)) => {
                let end = addr.checked_add(filesz).ok_or("ELF PT_TLS OVERFLOW")?;
                let loaded = headers.chunks_exact(56).any(|p| u32_at(p, 0) == PT_LOAD && addr >= word(p, 16) && word(p, 16).checked_add(word(p, 32)).is_some_and(|le| end <= le));
                if !loaded { return Err("ELF PT_TLS TEMPLATE NOT IN LOADED SEGMENT"); }
                (addr - min, filesz, memsz, align)
            }
        };
        if stack > crate::abi::STACK_MAX_BYTES { return Err("ELF STACK ABOVE 8 MIB"); }
        let stack = stack.next_multiple_of(4096).max(crate::abi::STACK_MIN_BYTES);
        Ok(Self { data, headers, min, size, stack, tls, entry })
    }

    #[cfg(test)]
    pub fn load(&self, memory: &mut [u8], base: usize) -> Result<usize, &'static str> {
        if memory.len() < self.size { return Err("ELF DESTINATION TOO SMALL"); }
        memory.fill(0);
        for p in self.headers.chunks_exact(56).filter(|p| u32_at(p, 0) == PT_LOAD) {
            let dest = word(p, 16).checked_sub(self.min).ok_or("ELF ADDRESS BELOW BASE")?;
            let filesz = word(p, 32);
            let to = range(dest, filesz, memory.len())?;
            memory[to].copy_from_slice(&self.data[range(word(p, 8), filesz, self.data.len())?]);
        }
        for p in self.headers.chunks_exact(56).filter(|p| u32_at(p, 0) == PT_DYNAMIC) {
            crate::elf_reloc::apply(memory, self.min as u64, base as u64, word(p, 16) as u64, word(p, 32))?;
        }
        base.checked_add(self.entry - self.min).ok_or("ELF ENTRY OVERFLOW")
    }
}
