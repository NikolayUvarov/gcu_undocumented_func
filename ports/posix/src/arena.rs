//! Page-level arena sub-allocator for `mmap(MAP_ANONYMOUS)` and tracked external mappings (`650-DEV-0002`, `650-DEV-0018`).
#![forbid(unsafe_code)]

use alloc::vec::Vec;

pub const PAGE_SIZE: usize = 4096;
/// Backing slab size: 4 MiB = 1024 pages = sixteen `u64` bitmap words.
pub const ARENA_PAGES: usize = 1024;
pub const ARENA_BYTES: usize = ARENA_PAGES * PAGE_SIZE;
/// Requests up to 1 MiB (256 pages) are sub-allocated from 4 MiB slabs; larger requests take a dedicated block
/// (up to `HEAP_MAX_BLOCKS = 4096`, `264-KRN-0357`).
pub const SUBALLOC_MAX_PAGES: usize = 256;

/// Abstract page-block provider (backed on MIND Core by `SYSCALL_ALLOC` / `SYSCALL_FREE`, and by a `Vec` slab in host tests).
pub trait SlabSource {
    fn alloc_slab(&mut self, bytes: usize) -> Option<usize>;
    fn free_slab(&mut self, base: usize, bytes: usize);
    fn zero_pages(&mut self, addr: usize, bytes: usize);
}

struct Slab {
    base: usize,
    bitmap: [u64; ARENA_PAGES / 64],
    used_pages: usize,
}

impl Slab {
    const fn new(base: usize) -> Self {
        Self { base, bitmap: [0u64; ARENA_PAGES / 64], used_pages: 0 }
    }

    fn is_used(&self, page: usize) -> bool {
        (self.bitmap[page / 64] & (1u64 << (page % 64))) != 0
    }

    fn set_used(&mut self, page: usize, used: bool) {
        let mask = 1u64 << (page % 64);
        let word = &mut self.bitmap[page / 64];
        let was = (*word & mask) != 0;
        if used && !was {
            *word |= mask;
            self.used_pages += 1;
        } else if !used && was {
            *word &= !mask;
            self.used_pages -= 1;
        }
    }

    fn alloc_run(&mut self, pages: usize) -> Option<usize> {
        if pages == 0 || pages > ARENA_PAGES - self.used_pages {
            return None;
        }
        let mut run_start = 0usize;
        let mut run_len = 0usize;
        for p in 0..ARENA_PAGES {
            if !self.is_used(p) {
                if run_len == 0 {
                    run_start = p;
                }
                run_len += 1;
                if run_len == pages {
                    for mark in run_start..run_start + pages {
                        self.set_used(mark, true);
                    }
                    return Some(self.base + run_start * PAGE_SIZE);
                }
            } else {
                run_len = 0;
            }
        }
        None
    }

    /// Releases any pages in `[addr, addr + pages * PAGE_SIZE)` that belong to this slab; returns pages freed.
    fn free_range(&mut self, addr: usize, pages: usize) -> usize {
        let slab_end = self.base + ARENA_BYTES;
        let req_end = addr.saturating_add(pages * PAGE_SIZE);
        let start = addr.max(self.base);
        let end = req_end.min(slab_end);
        if start >= end {
            return 0;
        }
        let first_page = (start - self.base) / PAGE_SIZE;
        let last_page = (end - self.base) / PAGE_SIZE;
        let mut freed = 0;
        for p in first_page..last_page {
            if self.is_used(p) {
                self.set_used(p, false);
                freed += 1;
            }
        }
        freed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MappingKind {
    AnonymousDirect,
    ReadOnlyObject,
    SharedWritableObject,
    PrivateCowObject,
}

#[derive(Clone, Copy, Debug)]
struct DirectRegion {
    base: usize,
    pages: usize,
    kind: MappingKind,
}

pub struct ArenaManager<S: SlabSource> {
    pub source: S,
    slabs: Vec<Slab>,
    direct: Vec<DirectRegion>,
}

impl<S: SlabSource> ArenaManager<S> {
    pub const fn new(source: S) -> Self {
        Self { source, slabs: Vec::new(), direct: Vec::new() }
    }

    pub fn active_slabs(&self) -> usize {
        self.slabs.len()
    }

    pub fn active_direct(&self) -> usize {
        self.direct.len()
    }

    pub fn round_pages(len: usize) -> Option<usize> {
        if len == 0 {
            return None;
        }
        len.checked_add(PAGE_SIZE - 1).map(|n| n / PAGE_SIZE)
    }

    /// Allocates `len` bytes of zeroed anonymous RW pages.
    pub fn mmap_anonymous(&mut self, len: usize) -> Option<usize> {
        let pages = Self::round_pages(len)?;
        if pages <= SUBALLOC_MAX_PAGES {
            for slab in &mut self.slabs {
                if let Some(addr) = slab.alloc_run(pages) {
                    self.source.zero_pages(addr, pages * PAGE_SIZE);
                    return Some(addr);
                }
            }
            let base = self.source.alloc_slab(ARENA_BYTES)?;
            let mut slab = Slab::new(base);
            let addr = slab.alloc_run(pages).expect("fresh slab holds SUBALLOC_MAX_PAGES");
            self.source.zero_pages(addr, pages * PAGE_SIZE);
            self.slabs.push(slab);
            Some(addr)
        } else {
            let bytes = pages.checked_mul(PAGE_SIZE)?;
            let base = self.source.alloc_slab(bytes)?;
            self.source.zero_pages(base, bytes);
            self.direct.push(DirectRegion { base, pages, kind: MappingKind::AnonymousDirect });
            Some(base)
        }
    }

    /// Records an externally mapped read-only region (`SYSCALL_MEM_MAP`) so `munmap` and `mprotect` track it.
    pub fn record_readonly(&mut self, base: usize, len: usize) -> Option<()> {
        self.record_external(base, len, MappingKind::ReadOnlyObject)
    }

    /// Records an externally mapped `SYSCALL_MEM_MAP` region (`ReadOnlyObject`, `SharedWritableObject`, or `PrivateCowObject`).
    pub fn record_external(&mut self, base: usize, len: usize, kind: MappingKind) -> Option<()> {
        let pages = Self::round_pages(len)?;
        self.direct.push(DirectRegion { base, pages, kind });
        Some(())
    }

    /// Returns `true` if `[addr, addr + len)` lies inside an `ArenaManager` sub-allocation slab.
    pub fn is_in_slab(&self, addr: usize, len: usize) -> bool {
        let Some(pages) = Self::round_pages(len) else {
            return false;
        };
        let Some(end) = addr.checked_add(pages * PAGE_SIZE) else {
            return false;
        };
        self.slabs.iter().any(|s| addr >= s.base && end <= s.base + ARENA_BYTES)
    }

    /// Queries whether `[addr, addr + len)` lies inside a tracked mapping and whether it is writable.
    pub fn check_protection(&self, addr: usize, len: usize) -> Option<bool> {
        if addr % PAGE_SIZE != 0 {
            return None;
        }
        let pages = Self::round_pages(len)?;
        let end = addr.checked_add(pages * PAGE_SIZE)?;
        for slab in &self.slabs {
            if addr >= slab.base && end <= slab.base + ARENA_BYTES {
                let first = (addr - slab.base) / PAGE_SIZE;
                if (first..first + pages).all(|p| slab.is_used(p)) {
                    return Some(true);
                }
            }
        }
        for reg in &self.direct {
            let reg_end = reg.base + reg.pages * PAGE_SIZE;
            if addr >= reg.base && end <= reg_end {
                return Some(reg.kind != MappingKind::ReadOnlyObject);
            }
        }
        None
    }

    /// Unmaps `[addr, addr + len)` (page-rounded). Returns `true` if valid and unmapped.
    pub fn munmap(&mut self, addr: usize, len: usize) -> bool {
        if addr % PAGE_SIZE != 0 {
            return false;
        }
        let Some(pages) = Self::round_pages(len) else {
            return false;
        };
        if let Some(pos) = self.direct.iter().position(|r| r.base == addr && r.pages == pages) {
            let reg = self.direct.swap_remove(pos);
            self.source.free_slab(reg.base, reg.pages * PAGE_SIZE);
            return true;
        }
        let mut freed_any = false;
        let mut idx = 0;
        while idx < self.slabs.len() {
            let freed = self.slabs[idx].free_range(addr, pages);
            if freed > 0 {
                freed_any = true;
                if self.slabs[idx].used_pages == 0 {
                    let empty = self.slabs.swap_remove(idx);
                    self.source.free_slab(empty.base, ARENA_BYTES);
                    continue;
                }
            }
            idx += 1;
        }
        freed_any
    }
}
