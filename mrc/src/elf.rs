// Deterministic static-PIE ELF64 + PT_NOTE MINDREQ2 linker and inspector (650-DEV-0022).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub const EM_X86_64: u16 = 62;
pub const EM_AARCH64: u16 = 183;
pub const ET_DYN: u16 = 3;

pub const PT_LOAD: u32 = 1;
pub const PT_NOTE: u32 = 4;
pub const PT_GNU_STACK: u32 = 0x6474_e551;

pub const PF_X: u32 = 1;
pub const PF_W: u32 = 2;
pub const PF_R: u32 = 4;

pub const ELF_HEADER_SIZE: usize = 64;
pub const PHDR_SIZE: usize = 56;
pub const PHDR_COUNT: usize = 5;
pub const NOTE_OFFSET: usize = ELF_HEADER_SIZE + PHDR_SIZE * PHDR_COUNT; // 0x0158 (344)
pub const NOTE_SIZE: usize = 40;
pub const RODATA_POOL_OFFSET: usize = NOTE_OFFSET + NOTE_SIZE; // 0x0180 (384)
pub const BSS_MEMSZ: u64 = 64;
pub const DEFAULT_STACK_BYTES: u64 = 262_144; // 256 KiB

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
}

impl Arch {
    pub fn e_machine(self) -> u16 {
        match self {
            Self::X86_64 => EM_X86_64,
            Self::Aarch64 => EM_AARCH64,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Aarch64 => "aarch64",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "x86_64" | "x64" | "amd64" => Some(Self::X86_64),
            "aarch64" | "arm64" => Some(Self::Aarch64),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentSummary {
    pub p_type: u32,
    pub flags: u32,
    pub offset: u64,
    pub vaddr: u64,
    pub filesz: u64,
    pub memsz: u64,
    pub align: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElfSummary {
    pub arch: Arch,
    pub entry: u64,
    pub segments: Vec<SegmentSummary>,
    pub request_flags: u32,
    pub request_memory_mib: u32,
    pub request_more: u32,
    pub stack_bytes: u64,
    pub about: Option<String>,
    pub byte_len: usize,
    pub sha256: [u8; 32],
}

pub struct LayoutPlan {
    pub note_bytes: [u8; NOTE_SIZE],
    pub about_offset: usize,
    pub about_len: usize,
    pub ro_filesz: usize,
    pub text_vaddr: u64,
}

pub fn plan_ro_layout(
    rodata: &[u8],
    about_text: Option<&str>,
    request_flags: u32,
    request_memory_mib: u32,
) -> LayoutPlan {
    let note_bytes = build_mindreq2_note(request_flags, request_memory_mib, 0);
    let about_bytes = about_text.map(str::as_bytes).unwrap_or(&[]);
    let about_offset = RODATA_POOL_OFFSET + rodata.len();
    let about_len = about_bytes.len();
    let ro_filesz = about_offset + about_len;
    let text_vaddr = align_up_u64(ro_filesz.max(1) as u64, 4096);
    LayoutPlan {
        note_bytes,
        about_offset,
        about_len,
        ro_filesz,
        text_vaddr,
    }
}

pub fn build_mindreq2_note(flags: u32, memory_mib: u32, more: u32) -> [u8; NOTE_SIZE] {
    let mut out = [0u8; NOTE_SIZE];
    out[0..4].copy_from_slice(&5u32.to_le_bytes()); // namesz = 5 ("MIND\0")
    out[4..8].copy_from_slice(&20u32.to_le_bytes()); // descsz = 20 ("MINDREQ2" + 3 u32s)
    out[8..12].copy_from_slice(&1u32.to_le_bytes()); // n_type = 1
    out[12..17].copy_from_slice(b"MIND\0");
    out[20..28].copy_from_slice(b"MINDREQ2");
    out[28..32].copy_from_slice(&flags.to_le_bytes());
    out[32..36].copy_from_slice(&memory_mib.to_le_bytes());
    out[36..40].copy_from_slice(&more.to_le_bytes());
    out
}

pub fn emit_static_pie_elf(
    arch: Arch,
    plan: &LayoutPlan,
    rodata: &[u8],
    about_text: Option<&str>,
    code: &[u8],
    rw_vaddr: u64,
) -> Vec<u8> {
    let text_vaddr = plan.text_vaddr;
    let text_filesz = code.len() as u64;
    let has_about = plan.about_len > 0;

    let shstrtab: &[u8] = b"\0.rodata\0.mind_request\0.mind_about\0.text\0.bss\0.shstrtab\0";
    // Offsets in shstrtab:
    // 0: ""
    // 1: ".rodata"
    // 9: ".mind_request"
    // 23: ".mind_about"
    // 35: ".text"
    // 41: ".bss"
    // 46: ".shstrtab"

    let shstr_off = rw_vaddr as usize;
    let shoff = align_up_usize(shstr_off + shstrtab.len(), 8);
    let shnum: u16 = if has_about { 7 } else { 6 };
    let shstrndx: u16 = shnum - 1;
    let total_file_size = shoff + (shnum as usize) * 64;

    let mut img = vec![0u8; total_file_size];

    // 1. ELF64 Header (64 bytes)
    img[0..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    put_u16(&mut img, 16, ET_DYN);
    put_u16(&mut img, 18, arch.e_machine());
    put_u32(&mut img, 20, 1);
    put_u64(&mut img, 24, text_vaddr); // e_entry = _start
    put_u64(&mut img, 32, ELF_HEADER_SIZE as u64); // e_phoff = 64
    put_u64(&mut img, 40, shoff as u64); // e_shoff
    put_u32(&mut img, 48, 0); // e_flags
    put_u16(&mut img, 52, 64); // e_ehsize
    put_u16(&mut img, 54, 56); // e_phentsize
    put_u16(&mut img, 56, PHDR_COUNT as u16); // e_phnum = 5
    put_u16(&mut img, 58, 64); // e_shentsize
    put_u16(&mut img, 60, shnum);
    put_u16(&mut img, 62, shstrndx);

    // 2. Program Headers (5 * 56 bytes at offset 64)
    // PHDR 0: Read-only segment (ELF header + PHDRs + PT_NOTE + .rodata + .mind_about), PF_R (4)
    write_phdr(&mut img, 64, PT_LOAD, PF_R, 0, 0, plan.ro_filesz as u64, plan.ro_filesz as u64, 4096);
    // PHDR 1: Executable .text segment, PF_R | PF_X (5)
    write_phdr(&mut img, 64 + 56, PT_LOAD, PF_R | PF_X, text_vaddr, text_vaddr, text_filesz, text_filesz, 4096);
    // PHDR 2: Writable .bss segment, PF_R | PF_W (6)
    write_phdr(&mut img, 64 + 112, PT_LOAD, PF_R | PF_W, rw_vaddr, rw_vaddr, 0, BSS_MEMSZ, 4096);
    // PHDR 3: PT_NOTE MINDREQ2 descriptor, PF_R (4)
    write_phdr(
        &mut img,
        64 + 168,
        PT_NOTE,
        PF_R,
        NOTE_OFFSET as u64,
        NOTE_OFFSET as u64,
        NOTE_SIZE as u64,
        NOTE_SIZE as u64,
        4,
    );
    // PHDR 4: PT_GNU_STACK non-executable 256 KiB stack, PF_R | PF_W (6)
    write_phdr(&mut img, 64 + 224, PT_GNU_STACK, PF_R | PF_W, 0, 0, 0, DEFAULT_STACK_BYTES, 16);

    // 3. PT_NOTE + .rodata + .mind_about
    img[NOTE_OFFSET..NOTE_OFFSET + NOTE_SIZE].copy_from_slice(&plan.note_bytes);
    img[RODATA_POOL_OFFSET..RODATA_POOL_OFFSET + rodata.len()].copy_from_slice(rodata);
    if let Some(about) = about_text {
        if !about.is_empty() {
            img[plan.about_offset..plan.about_offset + plan.about_len].copy_from_slice(about.as_bytes());
        }
    }

    // 4. .text machine code
    let tstart = text_vaddr as usize;
    img[tstart..tstart + code.len()].copy_from_slice(code);

    // 5. .shstrtab + Section Headers
    img[shstr_off..shstr_off + shstrtab.len()].copy_from_slice(shstrtab);

    let mut sidx = 1usize; // 0 is SHT_NULL (already zero)
    // .rodata (SHT_PROGBITS = 1, SHF_ALLOC = 2)
    write_shdr(
        &mut img,
        shoff + sidx * 64,
        1,
        1,
        2,
        RODATA_POOL_OFFSET as u64,
        RODATA_POOL_OFFSET as u64,
        rodata.len() as u64,
        8,
    );
    sidx += 1;
    // .mind_request (SHT_NOTE = 7, SHF_ALLOC = 2)
    write_shdr(
        &mut img,
        shoff + sidx * 64,
        9,
        7,
        2,
        NOTE_OFFSET as u64,
        NOTE_OFFSET as u64,
        NOTE_SIZE as u64,
        4,
    );
    sidx += 1;
    if has_about {
        // .mind_about (SHT_PROGBITS = 1, SHF_ALLOC = 2)
        write_shdr(
            &mut img,
            shoff + sidx * 64,
            23,
            1,
            2,
            plan.about_offset as u64,
            plan.about_offset as u64,
            plan.about_len as u64,
            1,
        );
        sidx += 1;
    }
    // .text (SHT_PROGBITS = 1, SHF_ALLOC | SHF_EXECINSTR = 6)
    write_shdr(&mut img, shoff + sidx * 64, 35, 1, 6, text_vaddr, text_vaddr, text_filesz, 16);
    sidx += 1;
    // .bss (SHT_NOBITS = 8, SHF_ALLOC | SHF_WRITE = 3)
    write_shdr(&mut img, shoff + sidx * 64, 41, 8, 3, rw_vaddr, rw_vaddr, BSS_MEMSZ, 8);
    sidx += 1;
    // .shstrtab (SHT_STRTAB = 3)
    write_shdr(&mut img, shoff + sidx * 64, 46, 3, 0, 0, shstr_off as u64, shstrtab.len() as u64, 1);

    img
}

pub fn inspect_elf(data: &[u8]) -> Result<ElfSummary, String> {
    if data.len() < 64 || &data[..7] != b"\x7fELF\x02\x01\x01" {
        return Err(String::from("NOT AN ELF64 LITTLE-ENDIAN IMAGE"));
    }
    if get_u16(data, 16) != ET_DYN {
        return Err(String::from("EXPECTED STATIC PIE ELF (ET_DYN)"));
    }
    let arch = match get_u16(data, 18) {
        EM_X86_64 => Arch::X86_64,
        EM_AARCH64 => Arch::Aarch64,
        other => return Err(format!("UNSUPPORTED ELF MACHINE {}", other)),
    };
    if get_u32(data, 20) != 1 || get_u16(data, 52) != 64 || get_u16(data, 54) != 56 {
        return Err(String::from("MALFORMED ELF64 HEADER SIZES"));
    }
    let entry = get_u64(data, 24);
    let phoff = get_u64(data, 32) as usize;
    let phnum = get_u16(data, 56) as usize;
    let ph_end = phoff
        .checked_add(phnum.checked_mul(56).ok_or_else(|| String::from("PHDR SIZE OVERFLOW"))?)
        .ok_or_else(|| String::from("PHDR OFFSET OVERFLOW"))?;
    if phnum == 0 || phnum > 1024 || ph_end > data.len() {
        return Err(String::from("INVALID ELF PROGRAM HEADERS"));
    }

    let mut segments = Vec::with_capacity(phnum);
    let mut min_vaddr = u64::MAX;
    let mut max_vaddr = 0u64;
    let mut exec_entry = false;
    let mut stack_bytes = 65536u64;
    let mut note_req: Option<(u32, u32, u32)> = None;

    for i in 0..phnum {
        let p = &data[phoff + i * 56..phoff + (i + 1) * 56];
        let seg = SegmentSummary {
            p_type: get_u32(p, 0),
            flags: get_u32(p, 4),
            offset: get_u64(p, 8),
            vaddr: get_u64(p, 16),
            filesz: get_u64(p, 32),
            memsz: get_u64(p, 40),
            align: get_u64(p, 48),
        };
        match seg.p_type {
            PT_LOAD => {
                if seg.flags & 3 == 3 {
                    return Err(String::from("WRITABLE AND EXECUTABLE ELF SEGMENT (VIOLATES W^X, MC-3.3)"));
                }
                if seg.filesz > seg.memsz
                    || (seg.align > 1 && (!seg.align.is_power_of_two() || seg.align > 4096 || seg.vaddr % seg.align != seg.offset % seg.align))
                {
                    return Err(String::from("INVALID ELF PT_LOAD ALIGNMENT OR SIZES"));
                }
                let f_end = seg
                    .offset
                    .checked_add(seg.filesz)
                    .ok_or_else(|| String::from("PT_LOAD OFFSET OVERFLOW"))?;
                if f_end > data.len() as u64 {
                    return Err(String::from("PT_LOAD RANGE OUT OF BOUNDS"));
                }
                let v_end = seg
                    .vaddr
                    .checked_add(seg.memsz)
                    .ok_or_else(|| String::from("PT_LOAD VADDR OVERFLOW"))?;
                if seg.memsz != 0 {
                    min_vaddr = min_vaddr.min(seg.vaddr & !4095);
                    max_vaddr = max_vaddr.max(v_end);
                }
                if seg.flags & PF_X != 0 && entry >= seg.vaddr && entry < v_end {
                    exec_entry = true;
                }
            }
            PT_GNU_STACK => {
                if seg.flags & PF_X != 0 {
                    return Err(String::from("EXECUTABLE PT_GNU_STACK (VIOLATES W^X, MC-3.3)"));
                }
                stack_bytes = seg.memsz;
            }
            PT_NOTE => {
                let n_end = seg
                    .offset
                    .checked_add(seg.filesz)
                    .ok_or_else(|| String::from("PT_NOTE OVERFLOW"))?;
                if n_end > data.len() as u64 {
                    return Err(String::from("TRUNCATED PT_NOTE"));
                }
                let note_slice = &data[seg.offset as usize..n_end as usize];
                if let Some(parsed) = parse_mind_note(note_slice)? {
                    if note_req.is_some() {
                        return Err(String::from("DUPLICATE MIND REQUEST PT_NOTE"));
                    }
                    note_req = Some(parsed);
                }
            }
            _ => {}
        }
        segments.push(seg);
    }

    if min_vaddr == u64::MAX || max_vaddr <= min_vaddr || !exec_entry {
        return Err(String::from("INVALID ELF LOAD SEGMENTS OR ENTRY POINT"));
    }

    // Check non-overlapping page spans across all non-empty PT_LOAD segments (matching kernel/src/elf.rs).
    let load_spans: Vec<(u64, u64)> = segments
        .iter()
        .filter(|s| s.p_type == PT_LOAD && s.memsz != 0)
        .map(|s| {
            let start = (s.vaddr - min_vaddr) & !4095;
            let end = align_up_u64(s.vaddr - min_vaddr + s.memsz, 4096);
            (start, end)
        })
        .collect();
    for i in 0..load_spans.len() {
        for j in 0..i {
            let (s1, e1) = load_spans[i];
            let (s2, e2) = load_spans[j];
            if s1 < e2 && s2 < e1 {
                return Err(String::from("OVERLAPPING ELF PT_LOAD PAGE SPANS"));
            }
        }
    }

    let (request_flags, request_memory_mib, request_more) = note_req.unwrap_or((0, 0, 0));
    let about = find_section(data, ".mind_about")
        .and_then(|(off, sz)| data.get(off..off + sz))
        .and_then(|b| core::str::from_utf8(b).ok())
        .map(String::from);

    Ok(ElfSummary {
        arch,
        entry,
        segments,
        request_flags,
        request_memory_mib,
        request_more,
        stack_bytes,
        about,
        byte_len: data.len(),
        sha256: super::sha256::digest(data),
    })
}

fn parse_mind_note(note: &[u8]) -> Result<Option<(u32, u32, u32)>, String> {
    let mut cur = 0usize;
    let mut found = None;
    while cur < note.len() {
        if note.len() - cur < 12 {
            return Err(String::from("TRUNCATED PT_NOTE HEADER"));
        }
        let namesz = get_u32(note, cur) as usize;
        let descsz = get_u32(note, cur + 4) as usize;
        let ntype = get_u32(note, cur + 8);
        let npad = align_up_usize(namesz, 4);
        let dpad = align_up_usize(descsz, 4);
        let step = 12 + npad + dpad;
        if step > note.len() - cur {
            return Err(String::from("TRUNCATED PT_NOTE BODY"));
        }
        let owner = &note[cur + 12..cur + 12 + namesz];
        if owner == b"MIND\0" {
            if ntype != 1 {
                return Err(String::from("UNKNOWN MIND PT_NOTE TYPE"));
            }
            let desc = &note[cur + 12 + npad..cur + 12 + npad + descsz];
            if desc.starts_with(b"MINDREQ1") {
                return Err(String::from("A MINDREQ1 NOTE: BUILT BEFORE MINDREQ2, BUILD IT AGAIN (MC-12.4)"));
            }
            if descsz != 20 || &desc[..8] != b"MINDREQ2" {
                return Err(String::from("MALFORMED MINDREQ2 PT_NOTE DESCRIPTOR"));
            }
            found = Some((get_u32(desc, 8), get_u32(desc, 12), get_u32(desc, 16)));
        }
        cur += step;
    }
    Ok(found)
}

pub fn find_section(data: &[u8], want: &str) -> Option<(usize, usize)> {
    if data.len() < 64 || &data[..4] != b"\x7fELF" {
        return None;
    }
    let shoff = get_u64(data, 40) as usize;
    let shentsize = get_u16(data, 58) as usize;
    let shnum = get_u16(data, 60) as usize;
    let shstrndx = get_u16(data, 62) as usize;
    if shoff == 0 || shentsize != 64 || shnum == 0 || shstrndx >= shnum {
        return None;
    }
    if shoff.checked_add(shnum.checked_mul(64)?)? > data.len() {
        return None;
    }
    let str_sh = &data[shoff + shstrndx * 64..shoff + (shstrndx + 1) * 64];
    let str_off = get_u64(str_sh, 24) as usize;
    let str_sz = get_u64(str_sh, 32) as usize;
    let strtab = data.get(str_off..str_off.checked_add(str_sz)?)?;
    let wbytes = want.as_bytes();
    for i in 0..shnum {
        let sh = &data[shoff + i * 64..shoff + (i + 1) * 64];
        let name_off = get_u32(sh, 0) as usize;
        if name_off + wbytes.len() < strtab.len()
            && &strtab[name_off..name_off + wbytes.len()] == wbytes
            && strtab[name_off + wbytes.len()] == 0
        {
            return Some((get_u64(sh, 24) as usize, get_u64(sh, 32) as usize));
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn write_phdr(
    buf: &mut [u8],
    at: usize,
    p_type: u32,
    flags: u32,
    offset: u64,
    vaddr: u64,
    filesz: u64,
    memsz: u64,
    align: u64,
) {
    put_u32(buf, at, p_type);
    put_u32(buf, at + 4, flags);
    put_u64(buf, at + 8, offset);
    put_u64(buf, at + 16, vaddr);
    put_u64(buf, at + 24, vaddr); // p_paddr
    put_u64(buf, at + 32, filesz);
    put_u64(buf, at + 40, memsz);
    put_u64(buf, at + 48, align);
}

#[allow(clippy::too_many_arguments)]
fn write_shdr(
    buf: &mut [u8],
    at: usize,
    sh_name: u32,
    sh_type: u32,
    sh_flags: u64,
    sh_addr: u64,
    sh_offset: u64,
    sh_size: u64,
    sh_addralign: u64,
) {
    put_u32(buf, at, sh_name);
    put_u32(buf, at + 4, sh_type);
    put_u64(buf, at + 8, sh_flags);
    put_u64(buf, at + 16, sh_addr);
    put_u64(buf, at + 24, sh_offset);
    put_u64(buf, at + 32, sh_size);
    put_u32(buf, at + 40, 0);
    put_u32(buf, at + 44, 0);
    put_u64(buf, at + 48, sh_addralign);
    put_u64(buf, at + 56, 0);
}

fn put_u16(buf: &mut [u8], at: usize, v: u16) {
    buf[at..at + 2].copy_from_slice(&v.to_le_bytes());
}
fn put_u32(buf: &mut [u8], at: usize, v: u32) {
    buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn put_u64(buf: &mut [u8], at: usize, v: u64) {
    buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
}
fn get_u16(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([buf[at], buf[at + 1]])
}
fn get_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}
fn get_u64(buf: &[u8], at: usize) -> u64 {
    u64::from_le_bytes([
        buf[at], buf[at + 1], buf[at + 2], buf[at + 3], buf[at + 4], buf[at + 5], buf[at + 6], buf[at + 7],
    ])
}

pub fn align_up_u64(v: u64, align: u64) -> u64 {
    (v + align - 1) & !(align - 1)
}
pub fn align_up_usize(v: usize, align: usize) -> usize {
    (v + align - 1) & !(align - 1)
}
