//! Process page memory and shared buffers. This is not a small-object allocator.
use crate::abi::*;
use crate::sys::{call, check, syscall, Error, Result};

/// Private zeroed block of pages; freed in Drop (and on process exit).
pub struct Pages { address: usize, length: usize }

impl Pages {
    pub fn new(bytes: usize) -> Option<Self> {
        match call(SYSCALL_ALLOC, bytes, 0) { 0 => None, address => Some(Self { address, length: bytes }) }
    }
    /// The same in 4 KiB pages only, not 2 MiB and 1 GiB ones (ALLOC_SMALL_PAGES): to measure what large pages give.
    pub fn new_small(bytes: usize) -> Option<Self> {
        match call(SYSCALL_ALLOC, bytes, ALLOC_SMALL_PAGES) { 0 => None, address => Some(Self { address, length: bytes }) }
    }
    /// A range of lazy zero pages (ALLOC_LAZY, 000-KRN-0431), larger than the quota if need be: each page is mapped and
    /// charged when it is first touched, and a touch past the quota ends the program (`Exit::Memory`). It cannot be shared
    /// or detached; `discard` gives pages back and keeps the range.
    pub fn new_lazy(bytes: usize) -> Option<Self> {
        match call(SYSCALL_ALLOC, bytes, ALLOC_LAZY) { 0 => None, address => Some(Self { address, length: bytes }) }
    }
    /// The address alone, for a holder that takes the block up again with `from_address`.
    pub fn into_address(self) -> usize { let address = self.address; core::mem::forget(self); address }
    /// # Safety
    /// `address` is of a block of `bytes` given up by `into_address`, and taken up once.
    pub unsafe fn from_address(address: usize, bytes: usize) -> Self { Self { address, length: bytes } }
    pub fn address(&self) -> usize { self.address }
    pub fn len(&self) -> usize { self.length }
    pub fn is_empty(&self) -> bool { self.length == 0 }
    pub fn as_slice(&self) -> &[u8] { unsafe { core::slice::from_raw_parts(self.address as *const u8, self.length) } }
    pub fn as_mut_slice(&mut self) -> &mut [u8] { unsafe { core::slice::from_raw_parts_mut(self.address as *mut u8, self.length) } }
    /// Capability for this block, to pass to another process over IPC.
    pub fn share(&self) -> Result<usize> { check(call(SYSCALL_MEM_SHARE, self.address, 0)) }
    /// Turns the block into a memory object with a single owner (MEM_DETACH): the pages leave this address space and the
    /// returned capability can only be moved or minted read-only. On error the block is freed.
    pub fn detach(self) -> Result<usize> {
        let result = check(call(SYSCALL_MEM_DETACH, self.address, 0));
        if result.is_ok() { core::mem::forget(self); }
        result
    }
}

/// The bytes of the memory capability `handle` (CAP_INFO), or None for another kind.
pub fn size(handle: usize) -> Option<usize> {
    let raw = syscall(SYSCALL_CAP_INFO, handle, 0, [0; 4]);
    (raw.result == CAP_KIND_MEMORY).then_some(raw.msg[2])
}

/// Whether nobody can write the memory `handle` names (no writable capability, mapping or DMA region): SHARE_RO.
pub fn sealed(handle: usize) -> bool {
    let raw = syscall(SYSCALL_CAP_INFO, handle, 0, [0; 4]);
    raw.result == CAP_KIND_MEMORY && raw.msg[3] == 1
}

impl Drop for Pages { fn drop(&mut self) { call(SYSCALL_FREE, self.address, 0); } }

/// A sealed read-only copy of `data` (SHARE_RO): a memory object with no writable capability or mapping left, so a
/// receiver can rely on its contents. Returns the handle of its only (read-only) capability, to be moved to the
/// receiver; the memory is freed when the receiver drops it.
pub fn sealed_copy(data: &[u8]) -> Result<usize> {
    let mut pages = Pages::new(data.len().max(1)).ok_or(Error::NoMemory)?;
    pages.as_mut_slice()[..data.len()].copy_from_slice(data);
    let object = pages.detach()?;
    let child = crate::ipc::mint(object, CAP_READ, 0, 0);
    let _ = crate::ipc::drop_cap(object);
    child
}

/// Mapping of another process's memory via a capability; unmapped in Drop.
pub struct Mapping { address: usize, length: usize }

impl Mapping {
    pub fn new(cap_slot: usize) -> Result<Self> {
        let raw = syscall(SYSCALL_MEM_MAP, cap_slot, 0, [0; 4]);
        check(raw.result).map(|address| Self { address, length: raw.arg2 })
    }
    /// Private copy-on-write mapping of a readable memory capability (`MEM_MAP_PRIVATE`, 264-KRN-0357):
    /// pages stay shared read-only until written, when the kernel copies the touched 4 KiB page.
    pub fn new_private(cap_slot: usize) -> Result<Self> {
        let raw = syscall(SYSCALL_MEM_MAP, cap_slot, MEM_MAP_PRIVATE, [0; 4]);
        check(raw.result).map(|address| Self { address, length: raw.arg2 })
    }
    pub fn address(&self) -> usize { self.address }
    pub fn len(&self) -> usize { self.length }
    pub fn is_empty(&self) -> bool { self.length == 0 }
    pub fn as_ptr<T>(&self) -> *mut T { self.address as *mut T }
    pub fn as_slice(&self) -> &[u8] { unsafe { core::slice::from_raw_parts(self.address as *const u8, self.length) } }
    pub fn as_mut_slice(&mut self) -> &mut [u8] { unsafe { core::slice::from_raw_parts_mut(self.address as *mut u8, self.length) } }
}

impl Drop for Mapping { fn drop(&mut self) { call(SYSCALL_FREE, self.address, 0); } }

/// Changes page protections on `[address, address + bytes)` (`PROT_NONE`, `PROT_READ`, `PROT_WRITE`, `PROT_EXEC`) under W^X (264-KRN-0357).
pub fn protect(address: usize, bytes: usize, prot: usize) -> Result<()> {
    check(syscall(SYSCALL_MEM_PROTECT, address, bytes, [prot, 0, 0, 0]).result).map(drop)
}

/// Gives the frames of `[address, address + bytes)`, whole pages of one lazy range, back: it reads as zeroes again (MEM_DISCARD).
pub fn discard(address: usize, bytes: usize) -> Result<()> { check(call(SYSCALL_MEM_DISCARD, address, bytes)).map(drop) }

/// Physical address of a DMA region (only for DMA capabilities granted to a driver by the kernel).
pub fn dma_physical(cap_slot: usize) -> Result<usize> {
    let physical = check(call(SYSCALL_MEM_PHYS, cap_slot, 0))?;
    if physical == 0 { Err(Error::Invalid) } else { Ok(physical) }
}
