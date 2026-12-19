//! ELF `PT_TLS` template and the user thread pointer (`FS.base` on x86_64, `TPIDR_EL0` on aarch64; 650-KRN-0354).
use crate::abi::{TlsTemplate, SYSCALL_THREAD_POINTER, TLS_GET, TLS_OFFSET, TLS_SET};
use crate::mem::Pages;
use crate::sys::{call, check, Result};

/// The program's `PT_TLS` template from its read-only info page (`memsz == 0` when the ELF has none).
pub fn template() -> TlsTemplate {
    let ptr = (crate::sys::info_address() + TLS_OFFSET) as *const TlsTemplate;
    unsafe { core::ptr::read_volatile(ptr) }
}

/// Sets the calling thread's user thread pointer (`FS.base` on x86_64, `TPIDR_EL0` on aarch64).
pub fn set_thread_pointer(pointer: usize) -> Result<()> {
    check(call(SYSCALL_THREAD_POINTER, pointer, TLS_SET)).map(drop)
}

/// Reads the calling thread's current user thread pointer.
pub fn thread_pointer() -> usize {
    call(SYSCALL_THREAD_POINTER, 0, TLS_GET)
}

/// An allocated thread-local storage block initialized from the ELF `PT_TLS` template.
/// Variant II on x86_64 (`[data][self_ptr]` with `tp` at `self_ptr`); Variant I on aarch64 (`[16B TCB][aligned data]`).
pub struct Area {
    _pages: Pages,
    tp: usize,
}

impl Area {
    pub fn allocate() -> Option<Self> {
        let t = template();
        if t.memsz == 0 { return None; }
        let (vaddr, filesz, memsz) = (t.vaddr as usize, t.filesz as usize, t.memsz as usize);
        #[cfg(target_arch = "x86_64")]
        let (total, data_off, tp_off) = {
            let align = (t.align as usize).max(8);
            let span = memsz.checked_next_multiple_of(align)?;
            (span.checked_add(8)?, 0usize, span)
        };
        #[cfg(not(target_arch = "x86_64"))]
        let (total, data_off, tp_off) = {
            let align = (t.align as usize).max(16);
            (align.checked_add(memsz)?, align, 0usize)
        };
        let mut pages = Pages::new(total)?;
        if filesz > 0 {
            let src = unsafe { core::slice::from_raw_parts(vaddr as *const u8, filesz) };
            pages.as_mut_slice()[data_off..data_off + filesz].copy_from_slice(src);
        }
        let tp = pages.address() + tp_off;
        #[cfg(target_arch = "x86_64")]
        unsafe { (tp as *mut usize).write(tp); }
        Some(Self { _pages: pages, tp })
    }

    pub fn pointer(&self) -> usize { self.tp }
}

/// Allocates and activates the initial thread's TLS block when the program has a `PT_TLS` segment.
pub fn init_main() -> Option<Area> {
    let area = Area::allocate()?;
    set_thread_pointer(area.pointer()).ok()?;
    Some(area)
}
