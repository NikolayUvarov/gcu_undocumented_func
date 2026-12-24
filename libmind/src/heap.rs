//! Program heap (cargo feature `alloc`): a `GlobalAlloc` over page blocks from the kernel (`ALLOC`/`FREE`).
//! Small objects (up to 2 KiB) come from size classes carved out of single pages, medium objects (up to 256 KiB) are
//! runs of pages inside 1 MiB arenas, large objects get their own page block. Arenas are added on demand until the source
//! refuses one, which is the program's quota (000-KRN-0444). This file has no dependencies: the host tests build it too.
use core::alloc::Layout;

pub const PAGE: usize = 4096;
pub const ARENA_BYTES: usize = 1 << 20;
const ARENA_PAGES: usize = ARENA_BYTES / PAGE;
const WORDS: usize = ARENA_PAGES / 64;
/// The arenas whose records lie in the heap itself; more of them move all records to pages of their own.
pub const FIRST_ARENAS: usize = 12;
pub const SMALL_MAX: usize = 2048;
pub const MEDIUM_MAX: usize = 256 * 1024;
const MIN_CLASS: usize = 16;
const CLASSES: usize = 15; // 16, 32, 48, 64, 96, 128, ..., 768, 1024, 2048: the even ones powers of two, 24 and 1536 unused

/// Where page blocks come from: the kernel in a program, the host allocator in tests. Blocks are page-aligned.
pub trait PageSource {
    /// Page-aligned block of `bytes` (a multiple of the page size), or 0.
    fn alloc(&mut self, bytes: usize) -> usize;
    fn free(&mut self, address: usize, bytes: usize);
}

// `longest`: no run of free pages is longer, so a full arena is passed by without a look at its pages.
#[derive(Clone, Copy)]
struct Arena { base: usize, longest: usize, used: [u64; WORDS] }

impl Arena {
    fn is_used(&self, page: usize) -> bool { self.used[page / 64] & 1 << (page % 64) != 0 }
    fn mark(&mut self, first: usize, count: usize, used: bool) {
        for page in first..first + count { if used { self.used[page / 64] |= 1 << (page % 64); } else { self.used[page / 64] &= !(1 << (page % 64)); } }
    }
    // First fit for `count` contiguous free pages, taken.
    fn take(&mut self, count: usize) -> Option<usize> {
        if self.longest < count { return None; }
        let (mut run, mut longest) = (0, 0);
        for page in 0..ARENA_PAGES {
            run = if self.is_used(page) { 0 } else { run + 1 };
            longest = longest.max(run);
            if run == count { self.mark(page + 1 - count, count, true); return Some(self.base + (page + 1 - count) * PAGE); }
        }
        self.longest = longest;
        None
    }
    fn release(&mut self, address: usize, count: usize) {
        self.mark((address - self.base) / PAGE, count, false);
        self.longest = (2 * self.longest + count).min(ARENA_PAGES); // the runs on both sides joined
    }
}

/// Counters for diagnostics (`memmap` shows them for its own process).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats { pub arenas: usize, pub large_blocks: usize, pub large_bytes: usize, pub pages_used: usize }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Small(usize), Medium(usize), Large(usize), Unsupported }

// The same layout always takes the same path, so `dealloc` needs no header.
fn kind(layout: Layout) -> Kind {
    let size = layout.size().max(1);
    if layout.align() > PAGE { return Kind::Unsupported; }
    if size.max(layout.align()) <= SMALL_MAX {
        let power = size.max(layout.align()).max(MIN_CLASS).next_power_of_two();
        let class = 2 * (power.trailing_zeros() - MIN_CLASS.trailing_zeros()) as usize;
        // 3/4 of the power, aligned to its quarter; of 2048 it would save nothing: two objects a page either way.
        let between = (64..=1024).contains(&power) && size <= power / 4 * 3 && layout.align() <= power / 4;
        return Kind::Small(class - between as usize);
    }
    let pages = size.div_ceil(PAGE);
    if size <= MEDIUM_MAX { Kind::Medium(pages) } else { Kind::Large(pages * PAGE) }
}

fn class_bytes(class: usize) -> usize { if class % 2 == 0 { MIN_CLASS << (class / 2) } else { 12 << class.div_ceil(2) } }

// The first `stats.arenas` records are in use: in `first`, or at `table`, `records` of them fitting its pages.
pub struct Heap<S: PageSource> { source: S, first: [Arena; FIRST_ARENAS], table: usize, records: usize, free: [usize; CLASSES], stats: Stats }

impl<S: PageSource> Heap<S> {
    pub const fn new(source: S) -> Self {
        Self { source, first: [Arena { base: 0, longest: 0, used: [0; WORDS] }; FIRST_ARENAS], table: 0, records: FIRST_ARENAS, free: [0; CLASSES],
            stats: Stats { arenas: 0, large_blocks: 0, large_bytes: 0, pages_used: 0 } }
    }
    pub fn stats(&self) -> Stats { self.stats }

    fn arenas(&mut self) -> &mut [Arena] {
        let count = self.stats.arenas;
        // SAFETY: `table` holds `records` >= `count` records, page-aligned, this heap's alone until `grow` frees it.
        if self.table == 0 { &mut self.first[..count] } else { unsafe { core::slice::from_raw_parts_mut(self.table as *mut Arena, count) } }
    }

    // Room for more records: twice the pages they have, the records moved there.
    fn grow(&mut self) -> bool {
        let old = (self.records * size_of::<Arena>()).next_multiple_of(PAGE);
        let bytes = if self.table == 0 { PAGE } else { 2 * old };
        let table = self.source.alloc(bytes);
        if table == 0 { return false; }
        let arenas = self.arenas();
        // SAFETY: the new pages hold more records than the old ones and overlap nothing.
        unsafe { core::ptr::copy_nonoverlapping(arenas.as_ptr(), table as *mut Arena, arenas.len()) };
        if self.table != 0 { self.source.free(self.table, old); }
        self.table = table; self.records = bytes / size_of::<Arena>();
        true
    }

    fn pages(&mut self, count: usize) -> usize {
        let mut address = self.arenas().iter_mut().find_map(|arena| arena.take(count)).unwrap_or(0);
        if address == 0 {
            if self.stats.arenas == self.records && !self.grow() { return 0; }
            address = self.source.alloc(ARENA_BYTES);
            if address == 0 { return 0; }
            let mut arena = Arena { base: address, longest: ARENA_PAGES - count, used: [0; WORDS] };
            arena.mark(0, count, true);
            self.stats.arenas += 1;
            if let Some(last) = self.arenas().last_mut() { *last = arena; }
        }
        self.stats.pages_used += count;
        address
    }

    fn release_pages(&mut self, address: usize, count: usize) {
        if let Some(arena) = self.arenas().iter_mut().find(|a| address >= a.base && address < a.base + ARENA_BYTES) {
            arena.release(address, count); self.stats.pages_used -= count;
        }
    }

    /// # Safety
    /// Same contract as `GlobalAlloc::alloc`.
    pub unsafe fn alloc(&mut self, layout: Layout) -> *mut u8 {
        match kind(layout) {
            Kind::Small(class) => {
                if self.free[class] == 0 {
                    // Refill: split one page into objects of this class.
                    let page = self.pages(1);
                    if page == 0 { return core::ptr::null_mut(); }
                    let size = class_bytes(class);
                    for object in (0..PAGE / size).rev().map(|i| page + i * size) { (object as *mut usize).write(self.free[class]); self.free[class] = object; }
                }
                let object = self.free[class];
                self.free[class] = (object as *const usize).read();
                object as *mut u8
            }
            Kind::Medium(pages) => self.pages(pages) as *mut u8,
            Kind::Large(bytes) => {
                let block = self.source.alloc(bytes);
                if block != 0 { self.stats.large_blocks += 1; self.stats.large_bytes += bytes; }
                block as *mut u8
            }
            Kind::Unsupported => core::ptr::null_mut(),
        }
    }

    /// # Safety
    /// Same contract as `GlobalAlloc::dealloc`.
    pub unsafe fn dealloc(&mut self, pointer: *mut u8, layout: Layout) {
        let address = pointer as usize;
        match kind(layout) {
            Kind::Small(class) => { (address as *mut usize).write(self.free[class]); self.free[class] = address; }
            Kind::Medium(pages) => self.release_pages(address, pages),
            Kind::Large(bytes) => { self.source.free(address, bytes); self.stats.large_blocks -= 1; self.stats.large_bytes -= bytes; }
            Kind::Unsupported => {}
        }
    }
}
