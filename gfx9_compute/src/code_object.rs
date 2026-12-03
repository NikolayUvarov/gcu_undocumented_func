//! AMDGPU code objects (178-DRV-0128): the ELF that LLVM's AMDGPU target writes for `amdgcn-amd-amdhsa`, its kernel
//! descriptors and its metadata note, read and checked before anything of it reaches the GPU. Written from LLVM's
//! "User Guide for AMDGPU Backend" (llvm.org/docs/AMDGPUUsage.html: ELF header, note records, kernel descriptor,
//! initial kernel execution state) and the ELF-64 specification; no code is taken.

use crate::msgpack::{Item, MsgError, Reader};
use alloc::vec::Vec;
use core::ops::Range;

pub const EM_AMDGPU: u16 = 224;
pub const ELFOSABI_AMDGPU_HSA: u8 = 64;
/// EI_ABIVERSION of code objects V4, V5 and V6.
pub const ABI_V4: u8 = 2;
pub const ABI_V6: u8 = 4;
/// e_flags: the processor (bits 7:0); XNACK (bits 9:8) and SRAMECC (bits 11:10) as unsupported, any, off, on.
pub const MACH_GFX90C: u8 = 0x32;
pub const NT_AMDGPU_METADATA: u32 = 32;
pub const KD_BYTES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature { Unsupported, Any, Off, On }
impl Feature { fn of(bits: u32) -> Self { [Feature::Unsupported, Feature::Any, Feature::Off, Feature::On][(bits & 3) as usize] } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoError {
    /// Not a little-endian ELF64 file, or a header that does not fit it.
    NotElf,
    /// Not for an AMD GPU (e_machine), not for the HSA ABI (EI_OSABI), or a code object version this loader does not read.
    NotAmdgpu, NotHsa, Version(u8),
    /// Built for another GPU than gfx90c (its e_flags processor).
    Processor(u8),
    /// A program header, section, symbol or note that runs past the file or the image.
    Malformed,
    /// Dynamic relocations: none is applied, so a code object that needs them is refused.
    Relocations,
    /// No symbol table, or no kernel descriptor of that name.
    NoKernel,
    /// A kernel descriptor not 64-byte aligned, or an entry not 256-byte aligned or not in an executable segment.
    Descriptor,
    /// The metadata note is not MessagePack the reader takes.
    Metadata(MsgError),
    /// The image is larger than the memory given for it.
    TooLarge,
}
impl From<MsgError> for CoError { fn from(e: MsgError) -> Self { CoError::Metadata(e) } }

/// A loadable segment: where it goes in the image, its bytes in the file, its size in memory, and whether it executes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment { pub vaddr: u64, pub file: Range<usize>, pub mem_bytes: u64, pub exec: bool }

/// The kernel descriptor's fields (AMDGPUUsage, "Kernel Descriptor").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub group_segment_fixed_size: u32,
    pub private_segment_fixed_size: u32,
    pub kernarg_size: u32,
    pub entry_offset: i64,
    pub rsrc3: u32, pub rsrc1: u32, pub rsrc2: u32,
    pub properties: u16,
    pub kernarg_preload: u16,
}

/// kernel_code_properties' bits.
pub mod props {
    pub const PRIVATE_SEGMENT_BUFFER: u16 = 1 << 0;
    pub const DISPATCH_PTR: u16 = 1 << 1;
    pub const QUEUE_PTR: u16 = 1 << 2;
    pub const KERNARG_SEGMENT_PTR: u16 = 1 << 3;
    pub const DISPATCH_ID: u16 = 1 << 4;
    pub const FLAT_SCRATCH_INIT: u16 = 1 << 5;
    pub const PRIVATE_SEGMENT_SIZE: u16 = 1 << 6;
    pub const WAVEFRONT_SIZE32: u16 = 1 << 10;
    pub const USES_DYNAMIC_STACK: u16 = 1 << 11;
}

impl Descriptor {
    pub fn parse(b: &[u8]) -> Option<Descriptor> {
        if b.len() < KD_BYTES { return None; }
        let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
        let mut e = [0u8; 8];
        e.copy_from_slice(&b[16..24]);
        Some(Descriptor {
            group_segment_fixed_size: u32_at(0), private_segment_fixed_size: u32_at(4), kernarg_size: u32_at(8),
            entry_offset: i64::from_le_bytes(e), rsrc3: u32_at(44), rsrc1: u32_at(48), rsrc2: u32_at(52),
            properties: u16_at(56), kernarg_preload: u16_at(58),
        })
    }
}

/// A kernel argument as the metadata gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arg<'a> { pub offset: u32, pub size: u32, pub value_kind: &'a str }

/// What the metadata note says of a kernel (`amdhsa.kernels`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KernelMeta<'a> {
    pub name: &'a str, pub symbol: &'a str,
    pub kernarg_segment_size: u32, pub kernarg_segment_align: u32,
    pub group_segment_fixed_size: u32, pub private_segment_fixed_size: u32,
    pub wavefront_size: u32, pub sgpr_count: u32, pub vgpr_count: u32, pub max_flat_workgroup_size: u32,
    pub args: Vec<Arg<'a>>,
}

/// A kernel: its name, where its descriptor and its code are in the image, the descriptor and the metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kernel<'a> { pub name: &'a str, pub kd_vaddr: u64, pub entry_vaddr: u64, pub descriptor: Descriptor, pub meta: Option<KernelMeta<'a>> }

/// A code object read and checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeObject<'a> {
    pub data: &'a [u8],
    pub abi_version: u8, pub processor: u8, pub xnack: Feature, pub sramecc: Feature,
    pub segments: Vec<Segment>,
    /// Bytes from the image's start to the end of its last segment, rounded up to 4 KiB.
    pub image_bytes: u64,
    pub kernels: Vec<Kernel<'a>>,
    /// `amdhsa.version` from the metadata, when it has one.
    pub metadata_version: Option<(u32, u32)>,
}

struct Elf<'a> { d: &'a [u8] }
impl<'a> Elf<'a> {
    fn bytes(&self, at: usize, n: usize) -> Result<&'a [u8], CoError> { self.d.get(at..at.checked_add(n).ok_or(CoError::Malformed)?).ok_or(CoError::Malformed) }
    fn u16(&self, at: usize) -> Result<u16, CoError> { let b = self.bytes(at, 2)?; Ok(u16::from_le_bytes([b[0], b[1]])) }
    fn u32(&self, at: usize) -> Result<u32, CoError> { let b = self.bytes(at, 4)?; Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
    fn u64(&self, at: usize) -> Result<u64, CoError> { let b = self.bytes(at, 8)?; let mut a = [0; 8]; a.copy_from_slice(b); Ok(u64::from_le_bytes(a)) }
    fn usize(&self, at: usize) -> Result<usize, CoError> { usize::try_from(self.u64(at)?).map_err(|_| CoError::Malformed) }
}

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_NOTE: u32 = 4;
const PF_X: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_DYNSYM: u32 = 11;
const DT_RELA: u64 = 7;
const DT_REL: u64 = 17;
const DT_RELR: u64 = 36;
const STT_OBJECT: u8 = 1;

/// Reads and checks `data` as a gfx90c code object.
pub fn parse(data: &[u8]) -> Result<CodeObject<'_>, CoError> {
    let e = Elf { d: data };
    if e.bytes(0, 64).map_err(|_| CoError::NotElf)?[..4] != *b"\x7FELF" || data[4] != 2 || data[5] != 1 { return Err(CoError::NotElf); }
    if data[7] != ELFOSABI_AMDGPU_HSA { return Err(CoError::NotHsa); }
    if e.u16(18)? != EM_AMDGPU { return Err(CoError::NotAmdgpu); }
    let abi_version = data[8];
    if !(ABI_V4..=ABI_V6).contains(&abi_version) { return Err(CoError::Version(abi_version)); }
    let flags = e.u32(48)?;
    let processor = (flags & 0xFF) as u8;
    if processor != MACH_GFX90C { return Err(CoError::Processor(processor)); }
    let (xnack, sramecc) = (Feature::of(flags >> 8), Feature::of(flags >> 10));

    // Program headers: the loadable segments, the dynamic section, the notes.
    let (phoff, phentsize, phnum) = (e.usize(32)?, e.u16(54)? as usize, e.u16(56)? as usize);
    if phentsize < 56 { return Err(CoError::Malformed); }
    let mut segments = Vec::new();
    let mut dynamic = None;
    let mut notes = Vec::new();
    for i in 0..phnum {
        let at = phoff.checked_add(i * phentsize).ok_or(CoError::Malformed)?;
        let (p_type, p_flags) = (e.u32(at)?, e.u32(at + 4)?);
        let (offset, vaddr, filesz, memsz) = (e.usize(at + 8)?, e.u64(at + 16)?, e.usize(at + 32)?, e.u64(at + 40)?);
        let file = offset..offset.checked_add(filesz).ok_or(CoError::Malformed)?;
        if file.end > data.len() { return Err(CoError::Malformed); }
        match p_type {
            PT_LOAD => {
                if (filesz as u64) > memsz || vaddr.checked_add(memsz).is_none() { return Err(CoError::Malformed); }
                segments.push(Segment { vaddr, file, mem_bytes: memsz, exec: p_flags & PF_X != 0 });
            }
            PT_DYNAMIC => dynamic = Some(file),
            PT_NOTE => notes.push(file),
            _ => {}
        }
    }
    if segments.is_empty() { return Err(CoError::Malformed); }
    let end = segments.iter().map(|s| s.vaddr + s.mem_bytes).max().unwrap_or(0);
    let image_bytes = end.checked_add(0xFFF).ok_or(CoError::Malformed)? & !0xFFF;

    // No relocation is applied, so none may be asked for.
    if let Some(d) = dynamic {
        let mut at = d.start;
        while at + 16 <= d.end {
            let tag = e.u64(at)?;
            if tag == 0 { break; }
            if matches!(tag, DT_RELA | DT_REL | DT_RELR) { return Err(CoError::Relocations); }
            at += 16;
        }
    }

    // The metadata note.
    let mut metas = Vec::new();
    let mut metadata_version = None;
    for n in notes {
        let mut at = n.start;
        while at + 12 <= n.end {
            let (namesz, descsz, ty) = (e.u32(at)? as usize, e.u32(at + 4)? as usize, e.u32(at + 8)?);
            let name = e.bytes(at + 12, namesz)?;
            let desc_at = at + 12 + ((namesz + 3) & !3);
            let desc = e.bytes(desc_at, descsz)?;
            if ty == NT_AMDGPU_METADATA && name.starts_with(b"AMDGPU") {
                metadata_version = read_metadata(desc, &mut metas)?;
            }
            at = desc_at + ((descsz + 3) & !3);
        }
    }

    // Kernel descriptors: the symbols `<name>.kd`.
    let (shoff, shentsize, shnum) = (e.usize(40)?, e.u16(58)? as usize, e.u16(60)? as usize);
    if shnum > 0 && shentsize < 64 { return Err(CoError::Malformed); }
    let section = |i: usize| -> Result<(u32, usize, usize, u32, usize), CoError> {
        let at = shoff.checked_add(i.checked_mul(shentsize).ok_or(CoError::Malformed)?).ok_or(CoError::Malformed)?;
        Ok((e.u32(at + 4)?, e.usize(at + 24)?, e.usize(at + 32)?, e.u32(at + 40)?, e.usize(at + 56)?))
    };
    let mut symtab = None;
    for i in 0..shnum {
        let s = section(i)?;
        if s.0 == SHT_DYNSYM || (s.0 == SHT_SYMTAB && symtab.is_none()) { symtab = Some(s); }
    }
    let (_, sym_off, sym_size, link, entsize) = symtab.ok_or(CoError::NoKernel)?;
    if entsize < 24 { return Err(CoError::Malformed); }
    let (_, str_off, str_size, _, _) = section(link as usize)?;
    let strings = e.bytes(str_off, str_size)?;
    e.bytes(sym_off, sym_size)?;
    let mut kernels = Vec::new();
    for k in 0..sym_size / entsize {
        let at = sym_off + k * entsize;
        let (name_at, info, value, size) = (e.u32(at)? as usize, data[at + 4], e.u64(at + 8)?, e.u64(at + 16)?);
        let name = cstr(strings, name_at).ok_or(CoError::Malformed)?;
        let Some(kernel) = name.strip_suffix(".kd") else { continue };
        if info & 0xF != STT_OBJECT || size != KD_BYTES as u64 { continue; }
        if value % 64 != 0 { return Err(CoError::Descriptor); }
        let kd = file_bytes(&segments, data, value, KD_BYTES).ok_or(CoError::Malformed)?;
        let descriptor = Descriptor::parse(kd).ok_or(CoError::Malformed)?;
        let entry_vaddr = (value as i64).checked_add(descriptor.entry_offset).ok_or(CoError::Descriptor)? as u64;
        let in_code = segments.iter().any(|s| s.exec && entry_vaddr >= s.vaddr && entry_vaddr < s.vaddr + s.file.len() as u64);
        if entry_vaddr % 256 != 0 || !in_code { return Err(CoError::Descriptor); }
        let meta = metas.iter().position(|m: &KernelMeta| m.symbol == name).map(|i| metas.swap_remove(i));
        kernels.push(Kernel { name: kernel, kd_vaddr: value, entry_vaddr, descriptor, meta });
    }
    if kernels.is_empty() { return Err(CoError::NoKernel); }
    Ok(CodeObject { data, abi_version, processor, xnack, sramecc, segments, image_bytes, kernels, metadata_version })
}

fn cstr(table: &[u8], at: usize) -> Option<&str> {
    let rest = table.get(at..)?;
    let n = rest.iter().position(|&b| b == 0)?;
    core::str::from_utf8(&rest[..n]).ok()
}

// The file bytes of `n` bytes at `vaddr`, which must lie in one segment's file part.
fn file_bytes<'a>(segments: &[Segment], data: &'a [u8], vaddr: u64, n: usize) -> Option<&'a [u8]> {
    let s = segments.iter().find(|s| vaddr >= s.vaddr && vaddr + n as u64 <= s.vaddr + s.file.len() as u64)?;
    let at = s.file.start + (vaddr - s.vaddr) as usize;
    data.get(at..at + n)
}

impl<'a> CodeObject<'a> {
    pub fn kernel(&self, name: &str) -> Option<&Kernel<'a>> { self.kernels.iter().find(|k| k.name == name) }
    /// The image as it lies in GPU memory from its base (4 KiB aligned): each segment's bytes at its address, the rest 0.
    pub fn load_into(&self, image: &mut [u8]) -> Result<(), CoError> {
        if (image.len() as u64) < self.image_bytes { return Err(CoError::TooLarge); }
        image[..self.image_bytes as usize].fill(0);
        for s in &self.segments {
            let at = s.vaddr as usize;
            image[at..at + s.file.len()].copy_from_slice(&self.data[s.file.clone()]);
        }
        Ok(())
    }
}

// `amdhsa.kernels` and `amdhsa.version` of the note's top map.
fn read_metadata<'a>(desc: &'a [u8], out: &mut Vec<KernelMeta<'a>>) -> Result<Option<(u32, u32)>, CoError> {
    let mut r = Reader::new(desc);
    let Item::Map(n) = r.next()? else { return Err(CoError::Malformed) };
    let mut version = None;
    for _ in 0..n {
        match r.next()? {
            Item::Str("amdhsa.kernels") => {
                let Item::Array(k) = r.next()? else { return Err(CoError::Malformed) };
                for _ in 0..k { out.push(read_kernel(&mut r)?); }
            }
            Item::Str("amdhsa.version") => {
                let Item::Array(2) = r.next()? else { return Err(CoError::Malformed) };
                let (Item::Uint(a), Item::Uint(b)) = (r.next()?, r.next()?) else { return Err(CoError::Malformed) };
                version = Some((a as u32, b as u32));
            }
            _ => r.skip()?,
        }
    }
    Ok(version)
}

fn uint(r: &mut Reader) -> Result<u32, CoError> {
    match r.next()? { Item::Uint(v) if v <= u32::MAX as u64 => Ok(v as u32), _ => Err(CoError::Malformed) }
}
fn text<'a>(r: &mut Reader<'a>) -> Result<&'a str, CoError> { match r.next()? { Item::Str(s) => Ok(s), _ => Err(CoError::Malformed) } }

fn read_kernel<'a>(r: &mut Reader<'a>) -> Result<KernelMeta<'a>, CoError> {
    let Item::Map(n) = r.next()? else { return Err(CoError::Malformed) };
    let mut m = KernelMeta::default();
    for _ in 0..n {
        match r.next()? {
            Item::Str(".name") => m.name = text(r)?,
            Item::Str(".symbol") => m.symbol = text(r)?,
            Item::Str(".kernarg_segment_size") => m.kernarg_segment_size = uint(r)?,
            Item::Str(".kernarg_segment_align") => m.kernarg_segment_align = uint(r)?,
            Item::Str(".group_segment_fixed_size") => m.group_segment_fixed_size = uint(r)?,
            Item::Str(".private_segment_fixed_size") => m.private_segment_fixed_size = uint(r)?,
            Item::Str(".wavefront_size") => m.wavefront_size = uint(r)?,
            Item::Str(".sgpr_count") => m.sgpr_count = uint(r)?,
            Item::Str(".vgpr_count") => m.vgpr_count = uint(r)?,
            Item::Str(".max_flat_workgroup_size") => m.max_flat_workgroup_size = uint(r)?,
            Item::Str(".args") => {
                let Item::Array(k) = r.next()? else { return Err(CoError::Malformed) };
                for _ in 0..k { m.args.push(read_arg(r)?); }
            }
            _ => r.skip()?,
        }
    }
    Ok(m)
}

fn read_arg<'a>(r: &mut Reader<'a>) -> Result<Arg<'a>, CoError> {
    let Item::Map(n) = r.next()? else { return Err(CoError::Malformed) };
    let (mut offset, mut size, mut kind) = (None, None, None);
    for _ in 0..n {
        match r.next()? {
            Item::Str(".offset") => offset = Some(uint(r)?),
            Item::Str(".size") => size = Some(uint(r)?),
            Item::Str(".value_kind") => kind = Some(text(r)?),
            _ => r.skip()?,
        }
    }
    match (offset, size, kind) { (Some(offset), Some(size), Some(value_kind)) => Ok(Arg { offset, size, value_kind }), _ => Err(CoError::Malformed) }
}
