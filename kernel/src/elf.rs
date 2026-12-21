// Checked static PIE loader. Each launch loads the original file again, so no
// writable globals, .bss, GOT pointers or application-local stacks are shared.
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_GNU_STACK: u32 = 0x6474_e551; // its p_memsz: the stack the program asks for (262-KRN-0164)
#[cfg(target_arch = "x86_64")]
const MACHINE: u16 = 62; // x86-64
#[cfg(any(target_arch = "aarch64", target_arch = "wasm64"))]
const MACHINE: u16 = 183; // AArch64 (on wasm, the emulator's, 215-PRT-0017)

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(data[at..at + 2].try_into().unwrap())
}
fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
fn word(data: &[u8], at: usize) -> usize {
    u64::from_le_bytes(data[at..at + 8].try_into().unwrap()) as usize
}
fn range(start: usize, len: usize, limit: usize) -> Result<core::ops::Range<usize>, &'static str> {
    let end = start.checked_add(len).ok_or("ELF RANGE OVERFLOW")?;
    if end > limit {
        return Err("ELF RANGE OUT OF BOUNDS");
    }
    Ok(start..end)
}

pub struct Image<'a> {
    data: &'a [u8],
    headers: &'a [u8],
    min: usize,
    pub size: usize,
    pub stack: usize, // the task's stack in bytes, whole pages
    entry: usize,
}

impl<'a> Image<'a> {
    pub fn segments(&self) -> impl Iterator<Item = (usize, usize, u32)> + '_ {
        self.headers
            .chunks_exact(56)
            .filter(|p| u32_at(p, 0) == PT_LOAD && word(p, 40) != 0)
            .map(|p| (word(p, 16) - self.min, word(p, 40), u32_at(p, 4)))
    }
    // PROTOTYPE (000-LNK-0063): the bytes from the image's start that hold file data or read-only pages, whole pages.
    pub fn eager(&self) -> usize { self.loads().map(|(at, file, mem, flags)| at + if flags & 2 != 0 { file } else { mem }).max().unwrap_or(0).next_multiple_of(4096) }
    // PROTOTYPE (000-LNK-0063): each writable segment's pages past its file data, as offsets from the image's start.
    pub fn lazy(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.loads().filter(|l| l.3 & 2 != 0).map(|(at, file, mem, _)| ((at + file).next_multiple_of(4096), (at + mem).next_multiple_of(4096))).filter(|(from, to)| from < to)
    }
    fn loads(&self) -> impl Iterator<Item = (usize, usize, usize, u32)> + '_ {
        self.headers.chunks_exact(56).filter(|p| u32_at(p, 0) == PT_LOAD && word(p, 40) != 0).map(|p| (word(p, 16) - self.min, word(p, 32), word(p, 40), u32_at(p, 4)))
    }
    pub fn parse(data: &'a [u8]) -> Result<Self, &'static str> {
        if data.len() < 64
            || &data[..7] != b"\x7fELF\x02\x01\x01"
            || u16_at(data, 16) != 3
            || u16_at(data, 18) != MACHINE
            || u32_at(data, 20) != 1
            || u16_at(data, 52) != 64
            || u16_at(data, 54) != 56
        {
            return Err("EXPECTED X86-64 STATIC PIE ELF");
        }
        let headers = &data[range(word(data, 32), u16_at(data, 56) as usize * 56, data.len())?];
        let mut min = usize::MAX;
        let mut max = 0;
        let entry = word(data, 24);
        let mut executable_entry = false;
        let mut dynamic_count = 0;
        let mut stack = 0;
        for p in headers.chunks_exact(56) {
            match u32_at(p, 0) {
                PT_LOAD => {
                    let (offset, address, filesz, memsz, align) = (
                        word(p, 8),
                        word(p, 16),
                        word(p, 32),
                        word(p, 40),
                        word(p, 48),
                    );
                    if filesz > memsz
                        || (align > 1
                            && (!align.is_power_of_two()
                                || align > 4096
                                || address % align != offset % align))
                    {
                        return Err("INVALID ELF SEGMENT");
                    }
                    range(offset, filesz, data.len())?;
                    let end = address.checked_add(memsz).ok_or("ELF SEGMENT OVERFLOW")?;
                    if memsz != 0 {
                        min = min.min(address & !4095);
                        max = max.max(end);
                    }
                    executable_entry |= u32_at(p, 4) & 1 != 0 && entry >= address && entry < end;
                }
                PT_DYNAMIC => dynamic_count += 1,
                PT_GNU_STACK => stack = word(p, 40),
                3 | 7 => return Err("ELF INTERPRETER/TLS NOT SUPPORTED"),
                _ => {}
            }
        }
        let size = max.checked_sub(min).ok_or("ELF HAS NO LOAD SEGMENTS")?;
        if size > crate::abi::IMAGE_MAX {
            return Err("ELF IMAGE ABOVE 512 MIB"); // IMAGE_MAX (262-KRN-0292)
        }
        if size == 0 || !executable_entry || dynamic_count > 1 {
            return Err("INVALID ELF IMAGE OR ENTRY POINT");
        }
        if stack > crate::abi::STACK_MAX_BYTES {
            return Err("ELF STACK ABOVE 8 MIB");
        }
        let stack = stack.next_multiple_of(4096).max(crate::abi::STACK_MIN_BYTES);
        Ok(Self {
            data,
            headers,
            min,
            size,
            stack,
            entry,
        })
    }

    pub fn load(&self, memory: &mut [u8], base: usize) -> Result<usize, &'static str> {
        if memory.len() < self.eager() {
            return Err("ELF DESTINATION TOO SMALL");
        }
        memory.fill(0);
        for p in self
            .headers
            .chunks_exact(56)
            .filter(|p| u32_at(p, 0) == PT_LOAD)
        {
            let dest = word(p, 16)
                .checked_sub(self.min)
                .ok_or("ELF ADDRESS BELOW BASE")?;
            let filesz = word(p, 32);
            let to = range(dest, filesz, memory.len())?;
            memory[to].copy_from_slice(&self.data[range(word(p, 8), filesz, self.data.len())?]);
        }
        for p in self
            .headers
            .chunks_exact(56)
            .filter(|p| u32_at(p, 0) == PT_DYNAMIC)
        {
            crate::elf_reloc::apply(
                memory,
                self.min as u64,
                base as u64,
                word(p, 16) as u64,
                word(p, 32),
            )?;
        }
        base.checked_add(self.entry - self.min)
            .ok_or("ELF ENTRY OVERFLOW")
    }
}
