//! POSIX `mmap`, `munmap`, `mprotect`, `madvise`, and `shm_open`/`shm_unlink` over ABI 54 (`264-KRN-0357`, `650-DEV-0018`):
//! - Anonymous mappings (`MAP_ANONYMOUS`) use 4 KiB-page slabs (`ALLOC_SMALL_PAGES`) up to 1 MiB and dedicated kernel
//!   blocks above 1 MiB (`HEAP_MAX_BLOCKS = 4096`).
//! - Private file mappings (`MAP_PRIVATE` on VFS files) use hardware copy-on-write (`MEM_MAP_PRIVATE = 1` over a sealed
//!   `CAP_READ` snapshot via `File::read_sealed`), copying only touched 4 KiB pages on write and never mutating the file.
//! - Shared-memory descriptors (`shm_open` / `mind_shm_create` / `mind_shm_adopt`, backed by `CAP_KIND_MEMORY` via
//!   `SYSCALL_MEM_SHARE`) support both `MAP_SHARED` (`PROT_READ | PROT_WRITE` or `PROT_READ`) and `MAP_PRIVATE` CoW.
//! - `mprotect` delegates directly to `SYSCALL_MEM_PROTECT = 73`, enforcing hardware W^X (`PROT_WRITE | PROT_EXEC`
//!   refused with `EACCES`, `MC-3.3`).

use core::ffi::{c_char, c_int, c_void};
use mind::abi::{ALLOC_SMALL_PAGES, CAP_READ, SYSCALL_ALLOC, SYSCALL_FREE};
use mind::mem::Mapping;
use mind::sys::call;
use crate::arena::{ArenaManager, MappingKind, SlabSource, PAGE_SIZE};
use crate::errno_c::{fail_i32, set_errno, EACCES, EBADF, EINVAL, ENOMEM, ENOTSUP};
use crate::fd::{self, DescKind};
use crate::sync_lock::PosixMutex;

pub const PROT_NONE: c_int = 0;
pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const PROT_EXEC: c_int = 4;

pub const MAP_SHARED: c_int = 0x01;
pub const MAP_PRIVATE: c_int = 0x02;
pub const MAP_FIXED: c_int = 0x10;
pub const MAP_ANONYMOUS: c_int = 0x20;
pub const MAP_NORESERVE: c_int = 0x4000;

pub const MAP_FAILED: *mut c_void = usize::MAX as *mut c_void;

pub struct KernelSlabSource;

impl SlabSource for KernelSlabSource {
    fn alloc_slab(&mut self, bytes: usize) -> Option<usize> {
        match call(SYSCALL_ALLOC, bytes, ALLOC_SMALL_PAGES) {
            0 => None,
            addr => Some(addr),
        }
    }

    fn free_slab(&mut self, base: usize, _bytes: usize) {
        call(SYSCALL_FREE, base, 0);
    }

    fn zero_pages(&mut self, addr: usize, bytes: usize) {
        unsafe {
            core::ptr::write_bytes(addr as *mut u8, 0, bytes);
        }
    }
}

static MMAP: PosixMutex<ArenaManager<KernelSlabSource>> =
    PosixMutex::new(ArenaManager::new(KernelSlabSource));

pub fn record_external_mapping(base: usize, len: usize, kind: MappingKind) {
    let _ = MMAP.lock().record_external(base, len, kind);
}

fn apply_initial_prot(base: usize, byte_len: usize, prot: c_int) -> Result<(), c_int> {
    if prot == (PROT_READ | PROT_WRITE) {
        return Ok(());
    }
    match mind::mem::protect(base, byte_len, prot as usize) {
        Ok(()) => Ok(()),
        Err(mind::sys::Error::Rights) => Err(EACCES),
        Err(mind::sys::Error::NoMemory) => Err(ENOMEM),
        Err(_) => Err(EINVAL),
    }
}

#[no_mangle]
pub unsafe extern "C" fn mmap(
    addr: *mut c_void,
    length: usize,
    prot: c_int,
    flags: c_int,
    fildes: c_int,
    offset: i64,
) -> *mut c_void {
    if length == 0 || offset < 0 || (offset as u64) % (PAGE_SIZE as u64) != 0 {
        set_errno(EINVAL);
        return MAP_FAILED;
    }
    if (prot & !(PROT_READ | PROT_WRITE | PROT_EXEC)) != 0 {
        set_errno(EINVAL);
        return MAP_FAILED;
    }
    // Strict W^X (MC-3.3, 264-KRN-0357): simultaneously writable and executable pages are always refused.
    if (prot & PROT_WRITE) != 0 && (prot & PROT_EXEC) != 0 {
        set_errno(EACCES);
        return MAP_FAILED;
    }
    let share_bits = flags & (MAP_PRIVATE | MAP_SHARED);
    if share_bits == 0 || share_bits == (MAP_PRIVATE | MAP_SHARED) {
        set_errno(EINVAL);
        return MAP_FAILED;
    }
    if (flags & MAP_FIXED) != 0 && !addr.is_null() {
        set_errno(ENOTSUP);
        return MAP_FAILED;
    }

    let Some(pages_count) = ArenaManager::<KernelSlabSource>::round_pages(length) else {
        set_errno(EINVAL);
        return MAP_FAILED;
    };
    let Some(byte_len) = pages_count.checked_mul(PAGE_SIZE) else {
        set_errno(ENOMEM);
        return MAP_FAILED;
    };

    if (flags & MAP_ANONYMOUS) != 0 {
        let base = {
            let mut mgr = MMAP.lock();
            mgr.mmap_anonymous(byte_len)
        };
        let Some(base) = base else {
            set_errno(ENOMEM);
            return MAP_FAILED;
        };
        if let Err(e) = apply_initial_prot(base, byte_len, prot) {
            let _ = mind::mem::protect(base, byte_len, (PROT_READ | PROT_WRITE) as usize);
            MMAP.lock().munmap(base, byte_len);
            set_errno(e);
            return MAP_FAILED;
        }
        return base as *mut c_void;
    }

    let Some(desc) = fd::clone_fd_kind(fildes) else {
        set_errno(EBADF);
        return MAP_FAILED;
    };

    match desc {
        DescKind::Shm(shm_arc) => {
            if offset != 0 {
                // Sub-offset mapping on CAP_KIND_MEMORY uses CAP_MINT range offset if needed.
                let (cap_opt, writable, cap_bytes) = {
                    let s = shm_arc.lock();
                    (s.cap(), s.writable, s.cap_bytes())
                };
                let Some(cap) = cap_opt else {
                    set_errno(EINVAL);
                    return MAP_FAILED;
                };
                let off = offset as usize;
                if off.saturating_add(byte_len) > cap_bytes {
                    set_errno(EINVAL);
                    return MAP_FAILED;
                }
                if (flags & MAP_SHARED) != 0 && (prot & PROT_WRITE) != 0 && !writable {
                    set_errno(EACCES);
                    return MAP_FAILED;
                }
                let rights = if (flags & MAP_SHARED) != 0 && (prot & PROT_WRITE) != 0 {
                    mind::abi::CAP_READ | mind::abi::CAP_WRITE
                } else {
                    CAP_READ
                };
                let Ok(sub) = mind::ipc::mint(cap, rights, off, byte_len) else {
                    set_errno(ENOMEM);
                    return MAP_FAILED;
                };
                let mapped = if (flags & MAP_PRIVATE) != 0 {
                    Mapping::new_private(sub)
                } else {
                    Mapping::new(sub)
                };
                let _ = mind::ipc::drop_cap(sub);
                let Ok(mapped) = mapped else {
                    set_errno(ENOMEM);
                    return MAP_FAILED;
                };
                let base = mapped.address();
                let mlen = mapped.len();
                if (flags & MAP_PRIVATE) != 0 || (prot != PROT_READ && prot != (PROT_READ | PROT_WRITE)) {
                    if let Err(e) = apply_initial_prot(base, mlen, prot) {
                        drop(mapped);
                        set_errno(e);
                        return MAP_FAILED;
                    }
                }
                core::mem::forget(mapped);
                let kind = if (flags & MAP_PRIVATE) != 0 {
                    MappingKind::PrivateCowObject
                } else if (prot & PROT_WRITE) != 0 {
                    MappingKind::SharedWritableObject
                } else {
                    MappingKind::ReadOnlyObject
                };
                record_external_mapping(base, mlen, kind);
                base as *mut c_void
            } else {
                let (cap_opt, writable, cap_bytes) = {
                    let mut s = shm_arc.lock();
                    if s.cap().is_none() && s.writable {
                        let _ = s.resize(byte_len);
                    }
                    (s.cap(), s.writable, s.cap_bytes())
                };
                let Some(cap) = cap_opt else {
                    set_errno(EINVAL);
                    return MAP_FAILED;
                };
                if byte_len > cap_bytes {
                    set_errno(EINVAL);
                    return MAP_FAILED;
                }
                if (flags & MAP_SHARED) != 0 && (prot & PROT_WRITE) != 0 && !writable {
                    set_errno(EACCES);
                    return MAP_FAILED;
                }
                let rights = if (flags & MAP_SHARED) != 0 && (prot & PROT_WRITE) != 0 {
                    mind::abi::CAP_READ | mind::abi::CAP_WRITE
                } else {
                    CAP_READ
                };
                let sub = if byte_len < cap_bytes || rights == CAP_READ {
                    match mind::ipc::mint(cap, rights, 0, byte_len) {
                        Ok(c) => Some(c),
                        Err(_) => {
                            set_errno(ENOMEM);
                            return MAP_FAILED;
                        }
                    }
                } else {
                    None
                };
                let use_cap = sub.unwrap_or(cap);
                let mapped = if (flags & MAP_PRIVATE) != 0 {
                    Mapping::new_private(use_cap)
                } else {
                    Mapping::new(use_cap)
                };
                if let Some(c) = sub {
                    let _ = mind::ipc::drop_cap(c);
                }
                let Ok(mapped) = mapped else {
                    set_errno(ENOMEM);
                    return MAP_FAILED;
                };
                let base = mapped.address();
                let mlen = mapped.len();
                if (flags & MAP_PRIVATE) != 0 || (prot != PROT_READ && prot != (PROT_READ | PROT_WRITE)) {
                    if let Err(e) = apply_initial_prot(base, mlen, prot) {
                        drop(mapped);
                        set_errno(e);
                        return MAP_FAILED;
                    }
                }
                core::mem::forget(mapped);
                let kind = if (flags & MAP_PRIVATE) != 0 {
                    MappingKind::PrivateCowObject
                } else if (prot & PROT_WRITE) != 0 {
                    MappingKind::SharedWritableObject
                } else {
                    MappingKind::ReadOnlyObject
                };
                record_external_mapping(base, mlen, kind);
                base as *mut c_void
            }
        }
        DescKind::File(_) => {
            if !fd::fd_is_readable_file(fildes) {
                set_errno(EACCES);
                return MAP_FAILED;
            }
            if (flags & MAP_SHARED) != 0 && (prot & PROT_WRITE) != 0 {
                // VFS has no write-back shared file page cache (`MC-12.3`).
                set_errno(ENOTSUP);
                return MAP_FAILED;
            }
            let Ok(sealed) = fd::fd_read_sealed_file(fildes, offset as usize, byte_len, length) else {
                set_errno(ENOMEM);
                return MAP_FAILED;
            };
            let mapped = if (flags & MAP_PRIVATE) != 0 {
                Mapping::new_private(sealed)
            } else {
                Mapping::new(sealed)
            };
            let _ = mind::ipc::drop_cap(sealed);
            let Ok(mapped) = mapped else {
                set_errno(ENOMEM);
                return MAP_FAILED;
            };
            let base = mapped.address();
            let mlen = mapped.len();
            if (flags & MAP_PRIVATE) != 0 {
                if let Err(e) = apply_initial_prot(base, mlen, prot) {
                    drop(mapped);
                    set_errno(e);
                    return MAP_FAILED;
                }
            } else if prot == PROT_NONE || (prot & PROT_EXEC) != 0 {
                if let Err(e) = apply_initial_prot(base, mlen, prot) {
                    drop(mapped);
                    set_errno(e);
                    return MAP_FAILED;
                }
            }
            core::mem::forget(mapped);
            let kind = if (flags & MAP_PRIVATE) != 0 {
                MappingKind::PrivateCowObject
            } else {
                MappingKind::ReadOnlyObject
            };
            record_external_mapping(base, mlen, kind);
            base as *mut c_void
        }
        _ => {
            set_errno(EBADF);
            MAP_FAILED
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn munmap(addr: *mut c_void, length: usize) -> c_int {
    if addr.is_null() || length == 0 || (addr as usize) % PAGE_SIZE != 0 {
        return fail_i32(EINVAL);
    }
    let Some(pages) = ArenaManager::<KernelSlabSource>::round_pages(length) else {
        return fail_i32(EINVAL);
    };
    let aligned_len = pages * PAGE_SIZE;
    let mut mgr = MMAP.lock();
    if mgr.is_in_slab(addr as usize, aligned_len) {
        // Restore RW permissions before returning pages to the 4 MiB sub-allocation slab so later reuse can zero them.
        let _ = mind::mem::protect(addr as usize, aligned_len, (PROT_READ | PROT_WRITE) as usize);
    }
    if mgr.munmap(addr as usize, length) {
        0
    } else {
        fail_i32(EINVAL)
    }
}

#[no_mangle]
pub unsafe extern "C" fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int {
    if addr.is_null() || len == 0 || (addr as usize) % PAGE_SIZE != 0 {
        return fail_i32(EINVAL);
    }
    if (prot & !(PROT_READ | PROT_WRITE | PROT_EXEC)) != 0 {
        return fail_i32(EINVAL);
    }
    if (prot & PROT_WRITE) != 0 && (prot & PROT_EXEC) != 0 {
        return fail_i32(EACCES);
    }
    let Some(pages) = ArenaManager::<KernelSlabSource>::round_pages(len) else {
        return fail_i32(EINVAL);
    };
    match mind::mem::protect(addr as usize, pages * PAGE_SIZE, prot as usize) {
        Ok(()) => 0,
        Err(mind::sys::Error::Rights) => fail_i32(EACCES),
        Err(mind::sys::Error::NoMemory) => fail_i32(ENOMEM),
        Err(_) => fail_i32(ENOMEM),
    }
}

pub const MADV_NORMAL: c_int = 0;
pub const MADV_RANDOM: c_int = 1;
pub const MADV_SEQUENTIAL: c_int = 2;
pub const MADV_WILLNEED: c_int = 3;
pub const MADV_DONTNEED: c_int = 4;
pub const MADV_FREE: c_int = 8;
pub const MADV_POPULATE_READ: c_int = 22;
pub const MADV_POPULATE_WRITE: c_int = 23;

#[no_mangle]
pub unsafe extern "C" fn madvise(addr: *mut c_void, length: usize, advice: c_int) -> c_int {
    if addr.is_null() || (addr as usize) % PAGE_SIZE != 0 {
        return fail_i32(EINVAL);
    }
    if length == 0 {
        return 0;
    }
    match advice {
        MADV_NORMAL | MADV_RANDOM | MADV_SEQUENTIAL | MADV_WILLNEED | MADV_POPULATE_READ | MADV_POPULATE_WRITE => 0,
        MADV_DONTNEED | MADV_FREE => {
            let can_zero = MMAP.lock().check_protection(addr as usize, length) == Some(true);
            if can_zero {
                core::ptr::write_bytes(addr as *mut u8, 0, length);
            }
            0
        }
        _ => fail_i32(EINVAL),
    }
}

#[no_mangle]
pub unsafe extern "C" fn shm_open(name: *const c_char, oflag: c_int, mode: u32) -> c_int {
    fd::shm_open_impl(name, oflag, mode)
}

#[no_mangle]
pub unsafe extern "C" fn shm_unlink(name: *const c_char) -> c_int {
    fd::shm_unlink_impl(name)
}

#[no_mangle]
pub extern "C" fn getpagesize() -> c_int {
    PAGE_SIZE as c_int
}
