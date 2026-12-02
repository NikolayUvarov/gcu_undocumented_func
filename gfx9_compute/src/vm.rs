//! The GC hub's page tables (178-DRV-0128): a VMID's four levels (PDB2, PDB1, PDB0, PTB; 9 bits each, 4 KiB pages,
//! a 48-bit space, as `gmc_v9_0` sets GC 9.3.0 up: `amdgpu_vm_adjust_size(adev, 256 * 1024, 9, 3, 48)`, no "translate
//! further"), VMID 0's flat GART, the context registers and a TLB invalidation. The entry bits are from Linux v7.0's
//! `amdgpu_vm.h` and the register fields from `gc_9_0_sh_mask.h` (MIT); no code is taken.
//!
//! Addresses in entries are what the hub reads: a page of the carve-out by its physical address (the carve-out's base,
//! `MC_VM_FB_OFFSET << 24`, plus its offset: `amdgpu_gmc_vram_mc2pa`), a page of system memory by its physical address
//! with SYSTEM (and SNOOPED when the CPU caches it).

use crate::regs::{self, field, Reg};
use alloc::vec::Vec;

pub const PAGE: u64 = 4096;
pub const ENTRIES: usize = 512;
/// Levels of a VMID's tables; the VM_CONTEXT*_CNTL depth is LEVELS - 1.
pub const LEVELS: usize = 4;
pub const VA_TOP: u64 = 1 << 48;
/// The address bits of an entry: 47:12.
pub const ADDRESS: u64 = 0x0000_FFFF_FFFF_F000;

/// Entry bits (`amdgpu_vm.h`).
pub mod pte {
    pub const VALID: u64 = 1 << 0;
    pub const SYSTEM: u64 = 1 << 1;
    pub const SNOOPED: u64 = 1 << 2;
    pub const EXECUTABLE: u64 = 1 << 4;
    pub const READABLE: u64 = 1 << 5;
    pub const WRITEABLE: u64 = 1 << 6;
    /// MTYPE (bits 58:57 on gfx9): 0 NC, 1 RW, 2 CC, 3 UC.
    pub const fn mtype(m: u64) -> u64 { (m & 3) << 57 }
    pub const MTYPE_NC: u64 = 0;
    pub const MTYPE_UC: u64 = 3;
    /// A carve-out page the shader reads and writes (MTYPE NC, `gmc_v9_0`'s default for VRAM).
    pub const CARVE_OUT_RW: u64 = VALID | READABLE | WRITEABLE;
    /// A system page the CPU caches: snooped.
    pub const SYSTEM_RW: u64 = VALID | SYSTEM | SNOOPED | READABLE | WRITEABLE;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmError {
    /// An address or size not a multiple of 4 KiB.
    Unaligned,
    /// A virtual address at or past 2^48, or a physical one past the entry's address bits.
    Range,
    /// A page already mapped: a mapping is never silently replaced.
    Overlap,
    /// No table left in the region given for them.
    NoTables,
    /// Flags that are not entry flags, or a mapping without VALID.
    Flags,
}

/// The index of `va` at `level` (0 the root, PDB2: bits 47:39; 3 the page table: bits 20:12).
pub const fn index(va: u64, level: usize) -> usize { ((va >> (12 + 9 * (LEVELS - 1 - level))) & 0x1FF) as usize }

/// One VMID's tables, kept in a region of `capacity` 4 KiB tables at `base` (table 0 the root).
pub struct PageTables { base: u64, tables: Vec<[u64; ENTRIES]>, capacity: usize, table_flags: u64 }

impl PageTables {
    /// Tables at `base`, which the hub reads as system memory when `in_system_memory` (PDEs then carry SYSTEM and SNOOPED).
    pub fn new(base: u64, capacity: usize, in_system_memory: bool) -> Result<Self, VmError> {
        if base % PAGE != 0 { return Err(VmError::Unaligned); }
        if capacity == 0 { return Err(VmError::NoTables); }
        let end = base.checked_add(capacity as u64 * PAGE).ok_or(VmError::Range)?;
        if end - 1 > ADDRESS | 0xFFF { return Err(VmError::Range); }
        let table_flags = pte::VALID | if in_system_memory { pte::SYSTEM | pte::SNOOPED } else { 0 };
        Ok(Self { base, tables: alloc::vec![[0; ENTRIES]], capacity, table_flags })
    }
    /// The root's address, and the value of VM_CONTEXTn_PAGE_TABLE_BASE_ADDR (`amdgpu_gmc_pd_addr`: the address and VALID).
    pub fn root(&self) -> u64 { self.base }
    pub fn base_register(&self) -> u64 { self.base | self.table_flags }
    /// The tables as they go into memory, table n at `base + n * 4 KiB`.
    pub fn tables(&self) -> &[[u64; ENTRIES]] { &self.tables }

    /// `bytes` from `va` onto `pa`, page by page, with `flags`.
    pub fn map(&mut self, va: u64, pa: u64, bytes: u64, flags: u64) -> Result<(), VmError> {
        if va % PAGE != 0 || pa % PAGE != 0 || bytes % PAGE != 0 || bytes == 0 { return Err(VmError::Unaligned); }
        if flags & ADDRESS != 0 || flags & pte::VALID == 0 { return Err(VmError::Flags); }
        let va_end = va.checked_add(bytes).ok_or(VmError::Range)?;
        let pa_end = pa.checked_add(bytes).ok_or(VmError::Range)?;
        if va_end > VA_TOP || pa_end - 1 > (ADDRESS | 0xFFF) { return Err(VmError::Range); }
        // Refuse before writing anything, so a refused map leaves the tables as they were.
        for page in 0..bytes / PAGE { if self.walk(va + page * PAGE).is_some() { return Err(VmError::Overlap); } }
        let needed = self.tables_needed(va, bytes);
        if self.tables.len() + needed > self.capacity { return Err(VmError::NoTables); }
        for page in 0..bytes / PAGE {
            let v = va + page * PAGE;
            let mut t = 0;
            for level in 0..LEVELS - 1 { t = self.child(t, index(v, level)); }
            self.tables[t][index(v, LEVELS - 1)] = (pa + page * PAGE) | flags;
        }
        Ok(())
    }

    // The tables a map of [va, va + bytes) adds.
    fn tables_needed(&self, va: u64, bytes: u64) -> usize {
        let mut n = 0;
        for level in 1..LEVELS {
            let span = 12 + 9 * (LEVELS - level) as u32; // the address bits one table at `level` covers
            for key in va >> span..=(va + bytes - 1) >> span {
                if !self.table_exists(key << span, level) { n += 1; }
            }
        }
        n
    }
    fn table_exists(&self, va: u64, level: usize) -> bool {
        let mut t = 0;
        for l in 0..level {
            let e = self.tables[t][index(va, l)];
            if e & pte::VALID == 0 { return false; }
            t = ((e & ADDRESS) - self.base) as usize / PAGE as usize;
        }
        true
    }
    fn child(&mut self, table: usize, i: usize) -> usize {
        let e = self.tables[table][i];
        if e & pte::VALID != 0 { return ((e & ADDRESS) - self.base) as usize / PAGE as usize; }
        let n = self.tables.len();
        self.tables.push([0; ENTRIES]);
        self.tables[table][i] = (self.base + n as u64 * PAGE) | self.table_flags;
        n
    }

    /// What the hub finds for `va`, walking the entries as written: the page's address and the PTE's flags.
    pub fn walk(&self, va: u64) -> Option<(u64, u64)> {
        if va >= VA_TOP { return None; }
        let mut t = 0usize;
        for level in 0..LEVELS {
            let e = *self.tables.get(t)?.get(index(va, level))?;
            if e & pte::VALID == 0 { return None; }
            if level == LEVELS - 1 { return Some(((e & ADDRESS) | (va & (PAGE - 1)), e & !ADDRESS)); }
            let a = e & ADDRESS;
            if a < self.base || (a - self.base) % PAGE != 0 { return None; }
            t = ((a - self.base) / PAGE) as usize;
        }
        None
    }

    /// VM_CONTEXTn_CNTL for these tables from the value read (`gfxhub_v1_0_setup_vmid_config`): the context on, depth 3,
    /// block size 0, every protection fault's default action on, no retry.
    pub fn context_cntl(read: u32) -> u32 {
        let mut v = field::VM_CONTEXT_CNTL_ENABLE_CONTEXT.set(read, 1).unwrap();
        v = field::VM_CONTEXT_CNTL_PAGE_TABLE_DEPTH.set(v, (LEVELS - 1) as u32).unwrap();
        v = field::VM_CONTEXT_CNTL_PAGE_TABLE_BLOCK_SIZE.set(v, 0).unwrap();
        // RANGE (10), DUMMY_PAGE (12), PDE0 (14), VALID (16), READ (18), WRITE (20), EXECUTE (22) faults' defaults on
        for bit in [10, 12, 14, 16, 18, 20, 22] { v |= 1 << bit; }
        v & !(1 << 7) // RETRY_PERMISSION_OR_INVALID_PAGE_FAULT off
    }
}

/// VMID 0's flat GART: one level, entry n for the page at `start + n * 4 KiB` (`gfxhub_v1_0_init_gart_aperture_regs`).
pub struct Gart { pub start: u64, pub entries: Vec<u64>, pub table: u64 }

impl Gart {
    /// A GART of `pages` from GPU address `start`, its table at `table` (the hub reads it as carve-out memory).
    pub fn new(start: u64, pages: usize, table: u64) -> Result<Self, VmError> {
        if start % PAGE != 0 || table % PAGE != 0 { return Err(VmError::Unaligned); }
        if pages == 0 || start.checked_add(pages as u64 * PAGE).map_or(true, |e| e > VA_TOP) { return Err(VmError::Range); }
        Ok(Self { start, entries: alloc::vec![0; pages], table })
    }
    pub fn map(&mut self, gpu: u64, pa: u64, bytes: u64, flags: u64) -> Result<(), VmError> {
        if gpu % PAGE != 0 || pa % PAGE != 0 || bytes % PAGE != 0 || bytes == 0 { return Err(VmError::Unaligned); }
        if flags & ADDRESS != 0 || flags & pte::VALID == 0 { return Err(VmError::Flags); }
        let first = gpu.checked_sub(self.start).ok_or(VmError::Range)? / PAGE;
        let n = bytes / PAGE;
        if first + n > self.entries.len() as u64 || pa.checked_add(bytes).map_or(true, |e| e - 1 > (ADDRESS | 0xFFF)) { return Err(VmError::Range); }
        let range = first as usize..(first + n) as usize;
        if self.entries[range.clone()].iter().any(|e| e & pte::VALID != 0) { return Err(VmError::Overlap); }
        for (k, i) in range.enumerate() { self.entries[i] = (pa + k as u64 * PAGE) | flags; }
        Ok(())
    }
    pub fn walk(&self, gpu: u64) -> Option<(u64, u64)> {
        let i = (gpu.checked_sub(self.start)? / PAGE) as usize;
        let e = *self.entries.get(i)?;
        (e & pte::VALID != 0).then_some(((e & ADDRESS) | (gpu & (PAGE - 1)), e & !ADDRESS))
    }
    /// VMID 0's registers: the table's base (and VALID), the first and last page, the context with depth 0.
    pub fn registers(&self, cntl_read: u32) -> [(Reg, u32); 7] {
        let base = self.table | pte::VALID;
        let first = self.start >> 12;
        let last = (self.start + self.entries.len() as u64 * PAGE - 1) >> 12;
        let mut cntl = field::VM_CONTEXT_CNTL_ENABLE_CONTEXT.set(cntl_read, 1).unwrap();
        cntl = field::VM_CONTEXT_CNTL_PAGE_TABLE_DEPTH.set(cntl, 0).unwrap();
        cntl = field::VM_CONTEXT_CNTL_PAGE_TABLE_BLOCK_SIZE.set(cntl, 0).unwrap() & !(1 << 7);
        [
            (regs::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32, base as u32), (regs::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32, (base >> 32) as u32),
            (regs::VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32, first as u32), (regs::VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32, (first >> 32) as u32),
            (regs::VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32, last as u32), (regs::VM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32, (last >> 32) as u32),
            (regs::VM_CONTEXT0_CNTL, cntl),
        ]
    }
}

/// The registers of VMID `vmid`'s context: CNTL one dword apart, the address pairs two (`ctx_distance`, `ctx_addr_distance`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContextRegs { pub cntl: Reg, pub base_lo: Reg, pub base_hi: Reg, pub start_lo: Reg, pub start_hi: Reg, pub end_lo: Reg, pub end_hi: Reg }

pub fn context_regs(vmid: u8) -> Option<ContextRegs> {
    if vmid >= 16 { return None; }
    let r = |base: Reg, step: u32| Reg::new(base.offset() + 4 * step * vmid as u32).ok();
    Some(ContextRegs {
        cntl: r(regs::VM_CONTEXT0_CNTL, 1)?,
        base_lo: r(regs::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32, 2)?, base_hi: r(regs::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32, 2)?,
        start_lo: r(regs::VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32, 2)?, start_hi: r(regs::VM_CONTEXT0_PAGE_TABLE_START_ADDR_HI32, 2)?,
        end_lo: r(regs::VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32, 2)?, end_hi: r(regs::VM_CONTEXT0_PAGE_TABLE_END_ADDR_HI32, 2)?,
    })
}

/// VM_INVALIDATE_ENG17_REQ for `vmid` (`gmc_v9_0_get_invalidate_req`): its bit, the flush type, L2's PTEs and PDEs and
/// L1's PTEs; the driver then waits for bit `vmid` of VM_INVALIDATE_ENG17_ACK.
pub fn invalidate_request(vmid: u8, flush_type: u32) -> Option<u32> {
    if vmid >= 16 || flush_type > 3 { return None; }
    Some((1 << vmid) | (flush_type << 16) | (1 << 18) | (1 << 19) | (1 << 20) | (1 << 21) | (1 << 22))
}
