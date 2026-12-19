//! POSIX `mmap`, `munmap` and `mprotect` over `ArenaManager` and `libmind::mem` (650-DEV-0002 Phase A).
//! - Anonymous private RW mappings (`MAP_PRIVATE | MAP_ANONYMOUS`) are sub-allocated from 4 MiB slabs so C/C++
//!   programs do not exhaust `HEAP_MAX_BLOCKS = 64`.
//! - Read-only file mappings (`PROT_READ`, `MAP_PRIVATE | MAP_SHARED`) fill pages from the VFS descriptor (`File::fill`
//!   with `read_at` fallback), detach into a single-owner memory object, mint a read-only `CAP_READ` capability and map
//!   it hardware read-only via `SYSCALL_MEM_MAP`.
//! - Unsupported combinations (`PROT_EXEC`, writable `MAP_SHARED` files, changing page permissions via `mprotect`)
//!   return `MAP_FAILED` / `-1` with `ENOTSUP` or `EACCES` (MC-12.3).

use core::cell::UnsafeCell;
use core::ffi::{c_int, c_void};
use mind::abi::{CAP_READ, SYSCALL_ALLOC, SYSCALL_FREE};
use mind::mem::{Mapping, Pages};
use mind::sys::call;
use crate::arena::{ArenaManager, SlabSource, PAGE_SIZE};
use crate::errno_c::{fail_i32, set_errno, EACCES, EBADF, EINVAL, ENOMEM, ENOTSUP};
use crate::fd;

pub const PROT_NONE: c_int = 0;
pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const PROT_EXEC: c_int = 4;

pub const MAP_SHARED: c_int = 0x01;
pub const MAP_PRIVATE: c_int = 0x02;
pub const MAP_FIXED: c_int = 0x10;
pub const MAP_ANONYMOUS: c_int = 0x20;

pub const MAP_FAILED: *mut c_void = usize::MAX as *mut c_void;

pub struct KernelSlabSource;

impl SlabSource for KernelSlabSource {
    fn alloc_slab(&mut self, bytes: usize) -> Option<usize> {
        match call(SYSCALL_ALLOC, bytes, 0) {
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

struct GlobalMmap(UnsafeCell<ArenaManager<KernelSlabSource>>);
unsafe impl Sync for GlobalMmap {}
static MMAP: GlobalMmap = GlobalMmap(UnsafeCell::new(ArenaManager::new(KernelSlabSource)));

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
    if (flags & (MAP_PRIVATE | MAP_SHARED)) == 0 || (flags & (MAP_PRIVATE | MAP_SHARED)) == (MAP_PRIVATE | MAP_SHARED) {
        set_errno(EINVAL);
        return MAP_FAILED;
    }
    if (flags & MAP_FIXED) != 0 && !addr.is_null() {
        set_errno(ENOTSUP);
        return MAP_FAILED;
    }
    if (prot & PROT_EXEC) != 0 {
        set_errno(ENOTSUP);
        return MAP_FAILED;
    }

    let mgr = &mut *MMAP.0.get();
    if (flags & MAP_ANONYMOUS) != 0 {
        if (flags & MAP_SHARED) != 0 && (prot & PROT_WRITE) != 0 {
            // Single-process anonymous shared without fork behaves as private, or fail if invalid fd.
        }
        match mgr.mmap_anonymous(length) {
            Some(ptr_addr) => ptr_addr as *mut c_void,
            None => {
                set_errno(ENOMEM);
                MAP_FAILED
            }
        }
    } else {
        // File-backed mapping: Phase A supports read-only (`PROT_READ`) hardware-enforced mappings and private eager
        // copies (`MAP_PRIVATE`, `PROT_READ | PROT_WRITE`, no write-back to file). Writable `MAP_SHARED` is refused.
        if (flags & MAP_SHARED) != 0 && (prot & PROT_WRITE) != 0 {
            set_errno(ENOTSUP);
            return MAP_FAILED;
        }
        if !fd::fd_is_readable_file(fildes) {
            set_errno(EBADF);
            return MAP_FAILED;
        }
        let Some(pages_count) = ArenaManager::<KernelSlabSource>::round_pages(length) else {
            set_errno(EINVAL);
            return MAP_FAILED;
        };
        let byte_len = pages_count * PAGE_SIZE;

        if (prot & PROT_WRITE) == 0 {
            // Hardware-enforced read-only mapping via detached + CAP_READ-minted memory object.
            let Some(mut temp_pages) = Pages::new(byte_len) else {
                set_errno(ENOMEM);
                return MAP_FAILED;
            };
            if fd::fd_fill_or_read(fildes, offset as usize, &mut temp_pages, length).is_err() {
                set_errno(EACCES);
                return MAP_FAILED;
            }
            let Ok(obj) = temp_pages.detach() else {
                set_errno(ENOMEM);
                return MAP_FAILED;
            };
            let ro_cap = mind::ipc::mint(obj, CAP_READ, 0, 0);
            let _ = mind::ipc::drop_cap(obj);
            let Ok(ro_cap) = ro_cap else {
                set_errno(ENOMEM);
                return MAP_FAILED;
            };
            let mapped = Mapping::new(ro_cap);
            let _ = mind::ipc::drop_cap(ro_cap);
            let Ok(mapped) = mapped else {
                set_errno(ENOMEM);
                return MAP_FAILED;
            };
            let base = mapped.address();
            let mapped_len = mapped.len();
            core::mem::forget(mapped); // tracked by `MMAP` until `munmap` calls `SYSCALL_FREE`
            let _ = mgr.record_readonly(base, mapped_len);
            base as *mut c_void
        } else {
            // `MAP_PRIVATE` with `PROT_READ | PROT_WRITE`: eager private snapshot in anonymous pages (modifications stay
            // private to this task and never reach the VFS file).
            let Some(base) = mgr.mmap_anonymous(byte_len) else {
                set_errno(ENOMEM);
                return MAP_FAILED;
            };
            let dst = core::slice::from_raw_parts_mut(base as *mut u8, length);
            if fd::fd_pread_exact(fildes, offset as usize, dst).is_err() {
                mgr.munmap(base, byte_len);
                set_errno(EACCES);
                return MAP_FAILED;
            }
            base as *mut c_void
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn munmap(addr: *mut c_void, length: usize) -> c_int {
    if addr.is_null() || length == 0 {
        return fail_i32(EINVAL);
    }
    let mgr = &mut *MMAP.0.get();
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
    if (prot & PROT_EXEC) != 0 {
        return fail_i32(ENOTSUP);
    }
    let mgr = &*MMAP.0.get();
    match mgr.check_protection(addr as usize, len) {
        Some(true) if prot == (PROT_READ | PROT_WRITE) => 0,
        Some(false) if prot == PROT_READ => 0,
        Some(_) => fail_i32(ENOTSUP),
        None => fail_i32(ENOMEM),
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
            let mgr = &*MMAP.0.get();
            if mgr.check_protection(addr as usize, length) == Some(true) {
                core::ptr::write_bytes(addr as *mut u8, 0, length);
            }
            0
        }
        _ => fail_i32(EINVAL),
    }
}

#[no_mangle]
pub extern "C" fn getpagesize() -> c_int {
    PAGE_SIZE as c_int
}
