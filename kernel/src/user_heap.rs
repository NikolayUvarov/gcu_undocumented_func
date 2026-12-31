use crate::abi::{ERR_INVALID, ERR_NO_MEMORY, ERR_RIGHTS, HEAP_MAX_BLOCKS, LAZY_MAX_BYTES, PROT_EXEC, PROT_NONE, PROT_READ, PROT_WRITE, SHARED_MAX_BYTES};
use crate::memory::{Frames, Region};
use crate::paging::{Caching, Space, PAGE, USER_END, USER_HEAP};
use alloc::vec::Vec;

// Frames a block holds by page, in chunks of 512: its table grows with the pages held, not with the block (000-KRN-0431).
// No capability names one of them: they are freed once no CPU can reach them.
const CHUNK: usize = 512;
pub struct Held { chunks: Vec<Vec<Option<Region>, Frames>, Frames>, full: usize, count: usize }

impl Held {
    fn new() -> Self { Self { chunks: Vec::new_in(Frames), full: 0, count: 0 } }
    pub fn bytes(&self) -> usize { self.count * PAGE }
    fn get(&self, page: usize) -> Option<&Region> { self.chunks.get(page / CHUNK)?.get(page % CHUNK)?.as_ref() }
    // The bytes `room` takes for `page`, and room made for it: before a frame is mapped, so that `put` cannot fail.
    fn needs(&self, page: usize) -> usize {
        if self.chunks.get(page / CHUNK).is_some_and(|c| !c.is_empty()) { return 0; }
        CHUNK * core::mem::size_of::<Option<Region>>() + (page / CHUNK + 1).saturating_sub(self.chunks.capacity()) * core::mem::size_of::<Vec<Option<Region>, Frames>>()
    }
    fn room(&mut self, page: usize) -> Option<()> {
        if self.needs(page) == 0 { return Some(()); }
        let at = page / CHUNK;
        if at >= self.chunks.len() { self.chunks.try_reserve_exact(at + 1 - self.chunks.len()).ok()?; self.chunks.resize_with(at + 1, || Vec::new_in(Frames)); }
        self.chunks[at].try_reserve_exact(CHUNK).ok()?; self.chunks[at].resize_with(CHUNK, || None); self.full += 1;
        Some(())
    }
    fn put(&mut self, page: usize, frame: Region) { self.chunks[page / CHUNK][page % CHUNK] = Some(frame); self.count += 1; }
    fn take(&mut self, page: usize) -> Region { self.count -= 1; self.chunks[page / CHUNK][page % CHUNK].take().unwrap() }
    // The first page held in [page, end); chunks that hold none are skipped whole.
    fn next(&self, page: usize, end: usize) -> Option<usize> {
        (page / CHUNK..self.chunks.len().min(end.div_ceil(CHUNK))).find_map(|c| (page.max(c * CHUNK)..end.min((c + 1) * CHUNK)).find(|&p| self.get(p).is_some()))
    }
    fn table_bytes(&self) -> usize { self.chunks.capacity() * core::mem::size_of::<Vec<Option<Region>, Frames>>() + self.full * CHUNK * core::mem::size_of::<Option<Region>>() }
}

struct Block {
    address: usize,
    physical: usize,
    memory: Option<Region>, // Some: own contiguous block (ALLOC or sink); None: foreign mapping (shared or private CoW)
    held: Held, // private CoW copies (MEM_MAP_PRIVATE, 264-KRN-0357) or a lazy range's touched pages
    prot: Vec<u8, Frames>, // per-page PROT_* once MEM_PROTECT changed from default_prot()
    caching: Caching,
    size: usize,
    node: u64, // derivation node of the capability a foreign mapping was made from
    writable: bool,
    private: bool, // MEM_MAP_PRIVATE: uncopied pages share `physical` read-only and copy on first write
    device: bool,
    lazy: bool, // zero pages of the task's own, each mapped at its first touch (000-KRN-0431)
    sink: bool, // a revoked lease's place: one zeroed page of the task's own at each of its pages (000-KRN-0152)
}

impl Block {
    fn owned(&self) -> usize { if self.sink { PAGE } else if self.memory.is_some() { self.size } else { self.held.bytes() } }
    fn foreign(&self) -> usize { if self.memory.is_some() || self.sink || self.lazy { 0 } else { self.size - self.held.bytes() } }
    fn default_prot(&self) -> u8 { PROT_READ as u8 | if self.writable { PROT_WRITE as u8 } else { 0 } }
    fn page_prot(&self, page: usize) -> u8 { self.prot.get(page).copied().unwrap_or_else(|| self.default_prot()) }
    fn is_cow_pending(&self, page: usize) -> bool { self.private && !self.sink && self.held.get(page).is_none() }
    fn page_phys(&self, page: usize) -> usize {
        if self.sink { self.physical } else if let Some(r) = self.held.get(page) { r.ptr() as usize } else { self.physical + page * PAGE }
    }
    fn table_bytes(&self) -> usize { self.held.table_bytes() + self.prot.capacity() }
}

pub struct Heap {
    blocks: Vec<Block, Frames>,
    reserved_slots: usize,
    bytes: usize,
    pub retained: usize, // freed or detached blocks others still hold, charged until released
    shared: usize,
    limit: usize, // the task's memory quota: private and retained bytes together
}

// Large blocks are aligned for large pages where the pool allows (262-KRN-0160, 0161): from 2 MiB on to 2 MiB, from
// 1 GiB on to 1 GiB, in both their addresses; the space then maps them in 2 MiB and 1 GiB pages, unless the task asks for
// 4 KiB pages (`small`).
pub const LARGE: usize = 2 * 1024 * 1024;
pub const HUGE: usize = 1 << 30;
fn alignment(size: usize) -> usize { if size >= HUGE { HUGE } else if size >= LARGE { LARGE } else { PAGE } }

// The pieces a large block is zeroed in, its CPU taking its interrupts between them (262-KRN-0165).
pub fn pieces(len: usize) -> impl Iterator<Item = core::ops::Range<usize>> { (0..len).step_by(LARGE).map(move |at| at..(at + LARGE).min(len)) }

// Frames for a block of `size`, as aligned as the pool allows; zeroed or not (the caller then zeroes them).
fn frames(size: usize, zeroed: bool) -> Option<Region> {
    let mut align = alignment(size);
    loop {
        let memory = if zeroed { Region::task(size, align) } else { Region::task_unzeroed(size, align) };
        if let Ok(memory) = memory { return Some(memory); }
        if align == PAGE { return None; }
        align = if align == HUGE { LARGE } else { PAGE };
    }
}

impl Heap {
    #[cfg(test)]
    pub fn new() -> Self { Self::with_limit(crate::abi::HEAP_MAX_BYTES) }
    pub fn with_limit(limit: usize) -> Self {
        Self { blocks: Vec::new_in(Frames), reserved_slots: 0, bytes: 0, retained: 0, shared: 0, limit }
    }
    pub fn table_bytes(&self) -> usize {
        self.blocks.capacity() * core::mem::size_of::<Block>() + self.blocks.iter().map(Block::table_bytes).sum::<usize>()
    }
    fn has_room(&mut self) -> bool {
        self.blocks.len() + self.reserved_slots < HEAP_MAX_BLOCKS && self.blocks.try_reserve(1).is_ok()
    }
    fn insert_block(&mut self, block: Block) {
        let at = self.blocks.partition_point(|b| b.address < block.address);
        self.blocks.insert(at, block);
    }
    fn shrink_table(&mut self) {
        if self.blocks.is_empty() && self.reserved_slots == 0 {
            if self.blocks.capacity() != 0 { self.blocks = Vec::new_in(Frames); }
        } else {
            let cap = (self.blocks.len() + self.reserved_slots).next_power_of_two().max(4);
            if self.blocks.capacity() > cap { self.blocks.shrink_to(cap); }
        }
    }

    fn find_hole(&self, size: usize) -> Option<usize> {
        let align = alignment(size);
        let mut address = (USER_HEAP + PAGE).next_multiple_of(align);
        for b in &self.blocks {
            let end = address.checked_add(size + PAGE)?;
            if end <= b.address { break; }
            address = address.max((b.address + b.size + PAGE).next_multiple_of(align));
        }
        (address.checked_add(size + PAGE)? <= USER_END).then_some(address)
    }

    pub fn allocate(&mut self, space: &mut Space, requested: usize, small: bool) -> Option<usize> {
        if requested == 0 { return None; }
        let size = requested.checked_add(PAGE - 1)? & !(PAGE - 1);
        if size > self.limit.saturating_sub(self.bytes + self.retained) || !self.has_room() { return None; }
        let address = self.find_hole(size)?;
        let memory = frames(size, true)?;
        Self::map_own(space, address, &memory, small)?;
        self.insert_block(Block { address, physical: memory.ptr() as usize, memory: Some(memory), held: Held::new(), prot: Vec::new_in(Frames), caching: Caching::Memory, size, node: 0, writable: true, private: false, device: false, lazy: false, sink: false });
        self.bytes += size;
        Some(address)
    }

    // A large block in two steps (262-KRN-0160): `reserve` checks the quota and a free slot and counts the block's bytes;
    // the caller takes its frames (`frames_unzeroed`) and zeroes them outside the scheduler's lock; then `place` maps
    // them, or `unreserve` gives the bytes back.
    pub fn reserve(&mut self, requested: usize) -> Option<usize> {
        let size = requested.checked_add(PAGE - 1)? & !(PAGE - 1);
        if size == 0 || size > self.limit.saturating_sub(self.bytes + self.retained) || !self.has_room() { return None; }
        self.reserved_slots += 1;
        self.bytes += size;
        Some(size)
    }
    pub fn frames_unzeroed(size: usize) -> Option<Region> { frames(size, false) }
    pub fn unreserve(&mut self, size: usize) { self.reserved_slots -= 1; self.bytes -= size; self.shrink_table(); }
    pub fn place(&mut self, space: &mut Space, memory: Region, small: bool) -> Option<usize> {
        if self.blocks.try_reserve(1).is_err() { return None; }
        let size = memory.len();
        let address = self.find_hole(size)?;
        Self::map_own(space, address, &memory, small)?;
        self.reserved_slots -= 1; // until here the slot is the caller's to `unreserve`
        self.insert_block(Block { address, physical: memory.ptr() as usize, memory: Some(memory), held: Held::new(), prot: Vec::new_in(Frames), caching: Caching::Memory, size, node: 0, writable: true, private: false, device: false, lazy: false, sink: false });
        Some(address)
    }

    fn map_own(space: &mut Space, address: usize, memory: &Region, small: bool) -> Option<()> {
        let (physical, size) = (memory.ptr() as usize, memory.len());
        if small { space.map_small(address, physical, size, true) } else { space.map(address, physical, size, true, false) }.ok()
    }

    // Mappings of foreign memory count against their own limit and don't eat into the private heap: the larger of
    // SHARED_MAX_BYTES and the task's memory quota, so a program can map an object as large as it may hold (262-KRN-0162).
    fn shared_limit(&self) -> usize { SHARED_MAX_BYTES.max(self.limit) }

    pub fn map_shared(&mut self, space: &mut Space, physical: usize, requested: usize, caching: Caching, writable: bool, node: u64) -> Option<usize> {
        self.map_foreign(space, physical, requested, caching, writable, false, node)
    }

    pub fn map_private(&mut self, space: &mut Space, physical: usize, requested: usize, node: u64) -> Option<usize> {
        self.map_foreign(space, physical, requested, Caching::Memory, true, true, node)
    }

    fn map_foreign(&mut self, space: &mut Space, physical: usize, requested: usize, caching: Caching, writable: bool, private: bool, node: u64) -> Option<usize> {
        let device = caching == Caching::Device;
        if requested == 0 || physical % PAGE != 0 || (private && caching != Caching::Memory) { return None; }
        let size = requested.checked_add(PAGE - 1)? & !(PAGE - 1);
        if size > self.shared_limit().saturating_sub(self.shared) || !self.has_room() { return None; }
        let address = self.find_hole(size)?;
        let hw_write = writable && !private;
        match caching {
            Caching::Device => space.map_device(address, physical, size).ok()?,
            Caching::WriteCombining => space.map_framebuffer(address, physical, size, hw_write).ok()?,
            Caching::Memory | Caching::Maintained => space.map(address, physical, size, hw_write, false).ok()?,
            Caching::Uncached => space.map_uncached(address, physical, size).ok()?,
        }
        self.insert_block(Block { address, physical, memory: None, held: Held::new(), prot: Vec::new_in(Frames), caching, size, node, writable: writable || device || private, private, device, lazy: false, sink: false });
        self.shared += size;
        Some(address)
    }

    // Handles a write fault on a MEM_MAP_PRIVATE page: Ok(true) copied and remapped RW, Ok(false) not a writable CoW page,
    // Err(()) out of quota or frame memory.
    pub fn cow_fault(&mut self, space: &mut Space, fault_address: usize) -> Result<bool, ()> {
        let idx = self.blocks.partition_point(|b| b.address <= fault_address);
        let Some(b) = idx.checked_sub(1).and_then(|i| self.blocks.get_mut(i)).filter(|b| fault_address < b.address + b.size) else { return Ok(false) };
        let page = (fault_address - b.address) / PAGE;
        if !b.is_cow_pending(page) || b.page_prot(page) & (PROT_WRITE as u8) == 0 { return Ok(false); }
        if PAGE > self.limit.saturating_sub(self.bytes + self.retained) { return Err(()); }
        b.held.room(page).ok_or(())?;
        let copy = Region::task_unzeroed(PAGE, PAGE).map_err(|_| ())?;
        unsafe { core::ptr::copy_nonoverlapping((b.physical + page * PAGE) as *const u8, copy.ptr(), PAGE); }
        let va = b.address + page * PAGE;
        space.set_page(va, Some((copy.ptr() as usize, true, false, b.caching))).map_err(|_| ())?;
        space.flush_pages(va, PAGE);
        b.held.put(page, copy);
        self.bytes += PAGE;
        self.shared -= PAGE;
        Ok(true)
    }

    // A range of lazy zero pages (000-KRN-0431): of the heap window for ALLOC_LAZY, or at `at` for an image's .bss. It
    // holds nothing until it is touched; its place in the table is charged as any block's is.
    pub fn reserve_lazy(&mut self, at: Option<usize>, requested: usize) -> Option<usize> {
        if requested == 0 || requested > LAZY_MAX_BYTES || !self.has_room() { return None; }
        let size = requested.next_multiple_of(PAGE);
        let address = at.or_else(|| self.find_hole(size))?;
        self.insert_block(Block { address, physical: 0, memory: None, held: Held::new(), prot: Vec::new_in(Frames), caching: Caching::Memory, size, node: 0, writable: true, private: false, device: false, lazy: true, sink: false });
        Some(address)
    }
    // The page an access at `address` is due in a lazy range: its block, its index and its protection.
    fn due(&self, address: usize, write: bool) -> Option<(usize, usize, u8)> {
        let at = self.blocks.partition_point(|b| b.address <= address).checked_sub(1)?;
        let b = self.blocks.get(at).filter(|b| b.lazy && address < b.address + b.size)?;
        let page = (address - b.address) / PAGE;
        let prot = b.page_prot(page);
        (prot & if write { PROT_WRITE as u8 } else { PROT_READ as u8 } != 0 && b.held.get(page).is_none()).then_some((at, page, prot))
    }
    pub fn is_due(&self, address: usize, write: bool) -> bool { self.due(address, write).is_some() }
    // Maps the zero page due at `address`, which the caller charged to the payers; None without quota or memory for it.
    // The first page in 2 MiB takes a list and a page table too: all of the task's stay within its quota with the pages.
    pub fn fill(&mut self, space: &mut Space, address: usize) -> Option<()> {
        let (at, page, prot) = self.due(address, false)?;
        let (room, more) = (self.limit.saturating_sub(self.bytes + self.retained), self.blocks[at].held.needs(page));
        if PAGE > room || (more != 0 && self.table_bytes() + more + (space.table_count() + 4) * PAGE > room) { return None; }
        let b = &mut self.blocks[at];
        b.held.room(page)?;
        let (frame, va) = (Region::task(PAGE, PAGE).ok()?, b.address + page * PAGE);
        space.map(va, frame.ptr() as usize, PAGE, prot & PROT_WRITE as u8 != 0, false).ok()?;
        b.held.put(page, frame); self.bytes += PAGE;
        Some(())
    }
    // Takes the frames of [address, address + size) out of one lazy range, which stays and reads as zeroes again
    // (MEM_DISCARD): all of them, or none without memory for their list.
    pub fn discard(&mut self, space: &mut Space, address: usize, size: usize) -> Result<Held, usize> {
        let end = address.checked_add(size).filter(|_| size != 0 && (address | size) % PAGE == 0).ok_or(ERR_INVALID)?;
        let at = self.blocks.partition_point(|b| b.address <= address).checked_sub(1).ok_or(ERR_INVALID)?;
        let b = self.blocks.get_mut(at).filter(|b| b.lazy && end <= b.address + b.size).ok_or(ERR_INVALID)?;
        let (mut gone, first, last) = (Held::new(), (address - b.address) / PAGE, (end - b.address) / PAGE);
        let mut page = first;
        while let Some(p) = b.held.next(page, last) { gone.room(p).ok_or(ERR_NO_MEMORY)?; page = (p / CHUNK + 1) * CHUNK; }
        page = first;
        while let Some(p) = b.held.next(page, last) { let frame = b.held.take(p); gone.put(p, frame); page = p + 1; }
        self.bytes -= gone.bytes();
        space.unmap_leaves(address, size);
        Ok(gone)
    }

    // Changes page protections on [address, address + size) within one block under W^X (264-KRN-0357).
    pub fn protect(&mut self, space: &mut Space, address: usize, size: usize, prot: usize) -> Result<bool, usize> {
        if prot & !(PROT_READ | PROT_WRITE | PROT_EXEC) != 0 || size == 0 || address % PAGE != 0 || size % PAGE != 0 { return Err(ERR_INVALID); }
        if prot & PROT_WRITE != 0 && prot & PROT_EXEC != 0 { return Err(ERR_RIGHTS); }
        let end = address.checked_add(size).ok_or(ERR_INVALID)?;
        let idx = self.blocks.partition_point(|b| b.address <= address);
        let Some(b) = idx.checked_sub(1).and_then(|i| self.blocks.get_mut(i)).filter(|b| end <= b.address + b.size) else { return Err(ERR_INVALID) };
        if ((b.device || b.lazy) && prot & PROT_EXEC != 0) || (!b.writable && prot & PROT_WRITE != 0) { return Err(ERR_RIGHTS); }
        let (pages, first, count, def) = (b.size / PAGE, (address - b.address) / PAGE, size / PAGE, b.default_prot());
        if prot as u8 != def || !b.prot.is_empty() {
            if b.prot.is_empty() {
                if b.lazy && pages > self.limit.saturating_sub(self.bytes + self.retained) { return Err(ERR_NO_MEMORY); }
                b.prot.try_reserve_exact(pages).map_err(|_| ERR_NO_MEMORY)?;
                b.prot.resize(pages, def);
            }
            b.prot[first..first + count].fill(prot as u8);
        }
        if prot == PROT_NONE {
            space.protect_none(address, size).map_err(|_| ERR_NO_MEMORY)?;
            return Ok(false);
        }
        let (want_w, want_x) = (prot & PROT_WRITE != 0, prot & PROT_EXEC != 0);
        // A lazy range's untouched pages take their protection when they are touched.
        let next = |p: usize| if b.lazy { b.held.next(p, first + count) } else { (p < first + count).then_some(p) };
        let mut at = next(first);
        while let Some(p) = at {
            let hw_w = want_w && !b.is_cow_pending(p);
            space.set_page(b.address + p * PAGE, Some((b.page_phys(p), hw_w, want_x, b.caching))).map_err(|_| ERR_NO_MEMORY)?;
            at = next(p + 1);
        }
        space.flush_pages(address, size);
        Ok(want_x)
    }

    // Only the exact start of a heap block can be shared: this prevents handing out code, stack or foreign pages.
    // Own blocks only: sharing a foreign mapping would mint a new root with rights the mapper never had.
    pub fn shareable(&self, address: usize, requested: usize) -> Option<(usize, usize)> {
        let idx = self.blocks.binary_search_by_key(&address, |b| b.address).ok()?;
        let block = self.blocks[idx].memory.is_some().then_some(&self.blocks[idx]).filter(|b| !b.sink)?;
        let size = if requested == 0 { block.size } else { requested.checked_add(PAGE - 1)? & !(PAGE - 1) };
        (size <= block.size).then_some((block.physical, size))
    }

    // Whether a mapped foreign block still references the given physical range.
    pub fn maps_foreign(&self, physical: usize, size: usize) -> bool {
        self.blocks.iter().any(|b| b.foreign() > 0 && b.physical < physical + size && physical < b.physical + b.size)
    }

    // Takes foreign mappings made from revoked capabilities off the owner's memory; without `reclaim` page tables stay.
    pub fn revoke(&mut self, space: &mut Space, nodes: &[u64], reclaim: bool, sink: bool) -> (bool, usize) { self.revoke_where(space, reclaim, sink, |b| nodes.contains(&b.node)) }
    pub fn revoke_range(&mut self, space: &mut Space, physical: usize, size: usize, reclaim: bool, sink: bool) -> (bool, usize) {
        self.revoke_where(space, reclaim, sink, |b| b.physical < physical + size && physical < b.physical + b.size)
    }
    fn revoke_where(&mut self, space: &mut Space, reclaim: bool, sink: bool, pick: impl Fn(&Block) -> bool) -> (bool, usize) {
        let (mut any, mut sinks, mut i) = (false, 0, 0);
        while i < self.blocks.len() {
            if self.blocks[i].foreign() == 0 || !pick(&self.blocks[i]) { i += 1; continue; }
            any = true;
            if self.blocks[i].private {
                // The copies stay the task's; the rest of the range is lazy zero pages of its own (205-KRN-0396, 000-KRN-0431).
                let b = &mut self.blocks[i];
                self.shared -= b.foreign();
                (b.private, b.node, b.lazy, b.physical) = (false, 0, true, 0);
                space.unmap_leaves(b.address, b.size);
                let mut page = 0;
                while let Some(p) = b.held.next(page, b.size / PAGE) {
                    let pr = b.page_prot(p) as usize;
                    if pr != PROT_NONE { let _ = space.set_page(b.address + p * PAGE, Some((b.page_phys(p), pr & PROT_WRITE != 0, pr & PROT_EXEC != 0, b.caching))); }
                    page = p + 1;
                }
                space.flush_pages(b.address, b.size);
                i += 1;
                continue;
            }
            let (address, size, writable, device, caching) = (self.blocks[i].address, self.blocks[i].size, self.blocks[i].writable, self.blocks[i].device, self.blocks[i].caching);
            space.unmap_leaves(address, size);
            self.shared -= self.blocks[i].foreign();
            let room = PAGE <= self.limit.saturating_sub(self.bytes + self.retained);
            let page = if device || !room || !sink { None } else { Region::task(PAGE, PAGE).ok() };
            match page {
                Some(page) if space.map_repeated(address, page.ptr() as usize, size, writable).is_ok() => {
                    self.blocks[i] = Block { address, physical: page.ptr() as usize, memory: Some(page), held: Held::new(), prot: Vec::new_in(Frames), caching, size, node: 0, writable, private: false, device: false, lazy: false, sink: true };
                    self.bytes += PAGE; sinks += 1; i += 1;
                }
                _ => {
                    self.blocks.remove(i);
                    if reclaim { space.unmap(address, size); }
                }
            }
        }
        if any { self.shrink_table(); }
        (any, sinks)
    }

    // Statistics (STAT): private bytes and blocks, mapped foreign bytes, and what a heap-window address belongs to.
    pub fn bytes(&self) -> usize { self.bytes }
    pub fn shared_bytes(&self) -> usize { self.shared }
    pub fn block_count(&self) -> usize { self.blocks.len() }
    pub fn kind_at(&self, address: usize) -> Option<(bool, bool)> {
        let idx = self.blocks.partition_point(|b| b.address <= address);
        let b = idx.checked_sub(1).and_then(|i| self.blocks.get(i)).filter(|b| address < b.address + b.size)?;
        Some((b.memory.is_some() || b.private || b.lazy, b.device))
    }

    // The kernel's address of [address, address + bytes) within one mapping made with MEM_MAP_CACHED (DMA_SYNC).
    pub fn maintained(&self, address: usize, bytes: usize) -> Option<usize> {
        let end = address.checked_add(bytes)?;
        let block = self.blocks.get(self.blocks.partition_point(|b| b.address <= address).checked_sub(1)?)?;
        (bytes > 0 && block.caching == Caching::Maintained && !block.sink && end <= block.address + block.size).then(|| block.physical + (address - block.address))
    }

    // Whether a foreign mapping was made from capability node `id`.
    pub fn made_from(&self, id: u64) -> bool { self.blocks.iter().any(|b| b.foreign() > 0 && b.node == id) }

    // Whether any writable mapping (own block or shared writable foreign; never private CoW) overlaps the physical range.
    pub fn writes(&self, physical: usize, size: usize) -> bool {
        self.blocks.iter().any(|b| {
            if b.memory.is_some() {
                b.writable && b.physical < physical + size && physical < b.physical + b.owned()
            } else {
                b.writable && !b.private && b.foreign() > 0 && b.physical < physical + size && physical < b.physical + b.size
            }
        })
    }

    // Takes an own block out of the address space and hands its memory to the caller (MEM_DETACH).
    #[cfg(test)]
    pub fn detach(&mut self, space: &mut Space, address: usize) -> Option<Region> { self.detach_with(space, address, true) }
    pub fn detach_with(&mut self, space: &mut Space, address: usize, reclaim: bool) -> Option<Region> {
        let index = self.blocks.binary_search_by_key(&address, |b| b.address).ok()?;
        if self.blocks[index].memory.is_none() || self.blocks[index].sink { return None; }
        let block = self.blocks.remove(index);
        if reclaim { space.unmap(block.address, block.size); } else { space.unmap_leaves(block.address, block.size); }
        self.bytes -= block.size;
        self.shrink_table();
        block.memory
    }

    // Hands back owned regions when the task is destroyed so the kernel can decide whether they can be freed.
    pub fn take_regions(&mut self) -> Vec<Region, Frames> {
        let mut out = Vec::new_in(Frames);
        while let Some(mut b) = self.blocks.pop() { if let Some(r) = b.memory.take() { let _ = out.try_reserve(1); out.push(r); } }
        self.blocks = Vec::new_in(Frames);
        out
    }

    // Returns the freed owned regions to the caller: if others still use one, the kernel holds on to it.
    #[cfg(test)]
    pub fn free(&mut self, space: &mut Space, address: usize) -> Option<Option<Region>> {
        self.free_with(space, address, true).map(|(region, _)| region)
    }
    pub fn free_with(&mut self, space: &mut Space, address: usize, reclaim: bool) -> Option<(Option<Region>, Held)> {
        // A device mapping may be named by the address of registers inside its first page (MEM_MAP, 211-KRN-0021).
        let slot = self.blocks.iter().position(|b| b.address == address || (b.device && b.address == address & !(PAGE - 1)))?;
        let block = self.blocks.remove(slot);
        if reclaim { space.unmap(block.address, block.size); } else { space.unmap_leaves(block.address, block.size); }
        self.bytes -= block.owned();
        self.shared -= block.foreign();
        self.shrink_table();
        Some((block.memory, block.held))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::HEAP_MAX_BYTES;

    #[test]
    fn the_pieces_cover_a_block_once_and_none_is_larger_than_2_mib() {
        for len in [0, 1, PAGE, LARGE - PAGE, LARGE, LARGE + PAGE, 64 * LARGE + 3 * PAGE, HUGE] {
            let mut end = 0;
            for piece in pieces(len) {
                assert_eq!(piece.start, end);
                assert!(!piece.is_empty() && piece.len() <= LARGE);
                end = piece.end;
            }
            assert_eq!(end, len);
        }
    }

    #[test]
    fn a_large_block_that_finds_no_place_is_given_back_once() {
        // 000-KRN-0445: `place` gave the slot back and `unreserve` gave it back again.
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::with_limit(1 << 40));
        let mapped = heap.map_shared(&mut space, 0x40_0000_0000, USER_END - USER_HEAP - HUGE, crate::paging::Caching::Memory, false, 7).unwrap();
        for _ in 0..2 {
            let size = heap.reserve(HUGE).unwrap();
            assert!(heap.place(&mut space, Heap::frames_unzeroed(size).unwrap(), false).is_none(), "no hole of 1 GiB is left");
            heap.unreserve(size);
            assert_eq!((heap.reserved_slots, heap.bytes()), (0, 0));
        }
        heap.free(&mut space, mapped).unwrap();
        let size = heap.reserve(LARGE).unwrap();
        assert!(heap.place(&mut space, Heap::frames_unzeroed(size).unwrap(), false).is_some());
        assert_eq!((heap.reserved_slots, heap.bytes()), (0, LARGE));
    }

    #[test]
    fn holes_are_reused_and_frees_are_checked() {
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::new());
        let a = heap.allocate(&mut space, 4096, false).unwrap();
        let b = heap.allocate(&mut space, 8192, false).unwrap();
        assert!(b > a && space.writable(a).is_some() && space.writable(b + 4096).is_some());
        assert!(heap.free(&mut space, a).is_some());
        assert!(space.readable(a).is_none());
        assert!(heap.free(&mut space, a).is_none(), "double free");
        assert!(heap.free(&mut space, b + 4096).is_none(), "not the start of a block");
        assert_eq!(heap.allocate(&mut space, 4096, false), Some(a), "first fit reuses the hole");
    }

    #[test]
    fn block_and_byte_limits_include_retained_memory() {
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::new());
        let blocks: Vec<usize> = (0..HEAP_MAX_BLOCKS).map(|_| heap.allocate(&mut space, 4096, false).unwrap()).collect();
        assert!(heap.allocate(&mut space, 4096, false).is_none(), "block limit");
        for block in blocks { heap.free(&mut space, block); }
        assert!(heap.allocate(&mut space, HEAP_MAX_BYTES + 1, false).is_none());
        heap.retained = HEAP_MAX_BYTES - 4096;
        assert!(heap.allocate(&mut space, 8192, false).is_none(), "retained blocks count against the quota");
        assert!(heap.allocate(&mut space, 4096, false).is_some());
    }

    #[test]
    fn only_own_blocks_are_shareable_and_revoke_unmaps_by_node() {
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::new());
        let own = heap.allocate(&mut space, 4096, false).unwrap();
        let foreign = Region::new(8192, PAGE).unwrap();
        let mapped = heap.map_shared(&mut space, foreign.ptr() as usize, 8192, crate::paging::Caching::Memory, false, 7).unwrap();
        assert!(heap.shareable(own, 0).is_some());
        assert!(heap.shareable(mapped, 0).is_none(), "a mapping is not re-shareable");
        assert!(space.readable(mapped).is_some() && space.writable(mapped).is_none(), "read-only mapping");
        assert!(heap.made_from(7) && !heap.made_from(8));
        assert_eq!(heap.revoke(&mut space, &[8], true, false), (false, 0));
        assert_eq!(heap.revoke(&mut space, &[7], false, false), (true, 0), "an ended task gets no page in the lease's place");
        assert!(space.readable(mapped).is_none() && !heap.made_from(7));
        assert!(heap.map_shared(&mut space, foreign.ptr() as usize, SHARED_MAX_BYTES, crate::paging::Caching::Memory, true, 9).is_some(), "shared quota returned");
    }

    #[test]
    fn the_shared_limit_is_the_larger_of_its_own_and_the_memory_quota() {
        // 262-KRN-0162: a task with a quota above SHARED_MAX_BYTES may map foreign memory up to its quota, and no more.
        let quota = SHARED_MAX_BYTES + 2 * LARGE;
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::with_limit(quota));
        let foreign = 0x40_0000_0000;
        let mapped = heap.map_shared(&mut space, foreign, SHARED_MAX_BYTES + LARGE, crate::paging::Caching::Memory, false, 7).unwrap();
        assert!(heap.map_shared(&mut space, foreign, 2 * LARGE, crate::paging::Caching::Memory, false, 8).is_none(), "past the quota");
        assert!(heap.map_shared(&mut space, foreign, LARGE, crate::paging::Caching::Memory, false, 8).is_some());
        assert!(heap.free(&mut space, mapped).is_some() && heap.shared_bytes() == LARGE);
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::with_limit(LARGE));
        assert!(heap.map_shared(&mut space, foreign, SHARED_MAX_BYTES, crate::paging::Caching::Memory, false, 7).is_some(), "a small quota keeps SHARED_MAX_BYTES");
        assert!(heap.map_shared(&mut space, foreign, PAGE, crate::paging::Caching::Memory, false, 8).is_none());
    }

    #[test]
    fn a_revoked_lease_leaves_a_zeroed_page_of_the_borrowers_own() {
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::with_limit(2 * PAGE));
        let mut foreign = Region::new(3 * PAGE, PAGE).unwrap();
        foreign.bytes_mut().fill(0x5A);
        let mapped = heap.map_shared(&mut space, foreign.ptr() as usize, 3 * PAGE, crate::paging::Caching::Memory, true, 7).unwrap();
        assert_eq!(heap.revoke(&mut space, &[7], true, true), (true, 1));
        // Every page of the range is one zeroed page of the task's own, writable as the lease was; the owner's is untouched.
        let pages: Vec<usize> = (0..3).map(|i| space.writable(mapped + i * PAGE).unwrap()).collect();
        assert!(pages.iter().all(|&p| p == pages[0] && p != foreign.ptr() as usize));
        unsafe { (pages[2] as *mut u8).write(7); assert_eq!((pages[0] as *const u8).read(), 7); }
        assert!(foreign.bytes_mut().iter().all(|&b| b == 0x5A), "the owner's memory is out of reach");
        assert!(!heap.made_from(7) && heap.shareable(mapped, 0).is_none() && heap.detach(&mut space, mapped).is_none());
        assert_eq!(heap.bytes(), PAGE, "one page charged, not the range");
        // Freeing the range releases the page.
        let page = heap.free(&mut space, mapped).unwrap().unwrap();
        assert_eq!(page.len(), PAGE);
        assert!(space.readable(mapped).is_none() && heap.bytes() == 0);
        // With no room left for the page, the range is unmapped as before.
        heap.allocate(&mut space, 2 * PAGE, false).unwrap();
        let again = heap.map_shared(&mut space, foreign.ptr() as usize, PAGE, crate::paging::Caching::Memory, false, 8).unwrap();
        assert_eq!(heap.revoke(&mut space, &[8], true, true), (true, 0));
        assert!(space.readable(again).is_none());
    }

    #[test]
    fn only_a_mapping_made_cached_is_maintained_and_only_within_it() {
        let mut space = Space::new().unwrap();
        let mut heap = Heap::new();
        let foreign = Region::task(4 * PAGE, PAGE).unwrap();
        let at = foreign.ptr() as usize;
        let own = heap.allocate(&mut space, PAGE, false).unwrap();
        let plain = heap.map_shared(&mut space, at, 2 * PAGE, Caching::Memory, true, 7).unwrap();
        let uncached = heap.map_shared(&mut space, at, 2 * PAGE, Caching::Uncached, true, 7).unwrap();
        let cached = heap.map_shared(&mut space, at + PAGE, 2 * PAGE, Caching::Maintained, true, 8).unwrap();
        for (address, bytes, want) in [(cached, 2 * PAGE, Some(at + PAGE)), (cached + 100, 60, Some(at + PAGE + 100)), (cached + 2 * PAGE - 1, 1, Some(at + 3 * PAGE - 1)),
            (cached, 2 * PAGE + 1, None), (cached + 2 * PAGE - 1, 2, None), (cached + 2 * PAGE, 1, None), (cached - 1, 2, None), (cached, 0, None), (cached, usize::MAX, None),
            (own, 64, None), (plain, 64, None), (uncached, 64, None), (0, 64, None), (usize::MAX, 1, None)] {
            assert_eq!(heap.maintained(address, bytes), want, "{address:#x} {bytes}");
        }
        // Revoked, its place is a page of the task's own, or nothing.
        assert_eq!(heap.revoke(&mut space, &[8], true, true), (true, 1));
        assert_eq!(heap.maintained(cached, 64), None);
    }

    #[test]
    fn detach_leaves_the_address_space_and_the_quota() {
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::new());
        let block = heap.allocate(&mut space, HEAP_MAX_BYTES, false).unwrap();
        let region = heap.detach(&mut space, block).unwrap();
        assert_eq!(region.len(), HEAP_MAX_BYTES);
        assert!(space.readable(block).is_none() && heap.free(&mut space, block).is_none());
        assert!(heap.allocate(&mut space, 4096, false).is_some());
    }

    #[test]
    fn large_blocks_are_aligned_and_a_refused_one_leaves_nothing() {
        // 262-KRN-0160: from 2 MiB on, a block lies on a 2 MiB boundary in both its addresses, after a small one too.
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::new());
        let small = heap.allocate(&mut space, PAGE, false).unwrap();
        let large = heap.allocate(&mut space, 3 * LARGE, false).unwrap();
        assert!(large > small && large % LARGE == 0 && space.readable(large).unwrap() % LARGE == 0);
        // In two steps: reserved bytes count, a refused reservation counts nothing, a placed block is mapped and aligned.
        let before = heap.bytes();
        assert!(heap.reserve(HEAP_MAX_BYTES).is_none() && heap.bytes() == before);
        let size = heap.reserve(2 * LARGE).unwrap();
        assert_eq!(heap.bytes(), before + size);
        let placed = heap.place(&mut space, Heap::frames_unzeroed(size).unwrap(), false).unwrap();
        assert!(placed % LARGE == 0 && space.readable(placed + size - 1).is_some() && heap.bytes() == before + size);
        assert!(heap.free(&mut space, placed).is_some() && heap.bytes() == before);
        heap.reserve(LARGE).map(|size| heap.unreserve(size));
        assert_eq!(heap.bytes(), before);
    }

    #[test]
    fn lazy_ranges_hold_and_charge_only_what_was_touched() {
        // 000-KRN-0431: far past the quota, on a 2 MiB boundary, with nothing mapped or counted before a touch.
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::with_limit(256 * PAGE));
        assert!(heap.reserve_lazy(None, 0).is_none() && heap.reserve_lazy(None, LAZY_MAX_BYTES + 1).is_none());
        let base = heap.reserve_lazy(None, HUGE).unwrap();
        assert!(base % LARGE == 0 && heap.bytes() == 0 && space.table_count() == 1 && heap.table_bytes() < 8 * PAGE);
        assert!(heap.shareable(base, 0).is_none() && heap.detach(&mut space, base).is_none());
        let far = base + 700 * LARGE / 2 + 5;
        assert!(heap.is_due(far, true) && !heap.is_due(base - 1, false) && !heap.is_due(base + HUGE, false));
        heap.fill(&mut space, far).unwrap();
        let page = space.writable(far & !(PAGE - 1)).unwrap();
        assert!(unsafe { core::slice::from_raw_parts(page as *const u8, PAGE) }.iter().all(|&b| b == 0));
        assert!(heap.bytes() == PAGE && !heap.is_due(far, true) && heap.is_due(far + PAGE, false) && heap.table_bytes() < 12 * PAGE);
        unsafe { (page as *mut u8).write(9); }
        // Protections before and after the touch; never code.
        assert_eq!(heap.protect(&mut space, base, PAGE, PROT_READ | PROT_EXEC), Err(ERR_RIGHTS));
        heap.protect(&mut space, far & !(PAGE - 1), 2 * PAGE, PROT_READ).unwrap();
        assert!(space.writable(far).is_none() && heap.is_due(far + PAGE, false) && !heap.is_due(far + PAGE, true));
        heap.protect(&mut space, far & !(PAGE - 1), 2 * PAGE, PROT_NONE).unwrap();
        assert!(space.readable(far).is_none() && !heap.is_due(far, false) && !heap.is_due(far + PAGE, false));
        heap.protect(&mut space, far & !(PAGE - 1), 2 * PAGE, PROT_READ | PROT_WRITE).unwrap();
        assert_eq!(unsafe { (space.writable(far & !(PAGE - 1)).unwrap() as *const u8).read() }, 9);
        // Discarded: the frame goes, the range stays and is due a zero page again.
        assert!(heap.discard(&mut space, base + 1, PAGE).is_err() && heap.discard(&mut space, base, 2 * HUGE).is_err());
        assert_eq!(heap.discard(&mut space, base, HUGE).map(|held| held.bytes()), Ok(PAGE));
        assert!(heap.bytes() == 0 && space.readable(far).is_none() && heap.is_due(far, true));
        // The quota holds, tables included, where each page touched lies in 2 MiB of its own.
        let filled = (0..512).take_while(|i| heap.fill(&mut space, base + i * LARGE).is_some()).count();
        assert!((20..60).contains(&filled) && heap.bytes() == filled * PAGE, "{filled}");
        assert!(heap.bytes() + heap.table_bytes() + space.table_count() * PAGE <= 256 * PAGE);
        // A lazy .bss below the heap window leaves the window's first hole as it was.
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::new());
        assert_eq!(heap.reserve_lazy(Some(crate::paging::USER_IMAGE + 5 * PAGE), 4 * LARGE), Some(crate::paging::USER_IMAGE + 5 * PAGE));
        assert_eq!(heap.allocate(&mut space, PAGE, false), Some(USER_HEAP + PAGE));
        heap.fill(&mut space, crate::paging::USER_IMAGE + 5 * PAGE).unwrap();
        assert!(heap.free_with(&mut space, crate::paging::USER_IMAGE + 5 * PAGE, true).is_some_and(|(own, held)| own.is_none() && held.bytes() == PAGE));
    }

    #[test]
    fn map_private_copies_on_write_and_protect_enforces_wx_and_guards() {
        let (mut space, mut heap) = (Space::new().unwrap(), Heap::with_limit(4 * PAGE));
        let mut backing = Region::new(3 * PAGE, PAGE).unwrap();
        backing.bytes_mut()[..PAGE].fill(0x11);
        backing.bytes_mut()[PAGE..2 * PAGE].fill(0x22);
        backing.bytes_mut()[2 * PAGE..].fill(0x33);
        let addr = heap.map_private(&mut space, backing.ptr() as usize, 3 * PAGE, 42).unwrap();
        assert_eq!((heap.bytes(), heap.shared_bytes()), (0, 3 * PAGE));
        assert!(space.readable(addr).is_some() && space.writable(addr).is_none(), "shared read-only before write");
        assert!(!heap.writes(backing.ptr() as usize, 3 * PAGE), "private CoW leaves sealed backing read-only");
        // First write to page 0 copies only page 0.
        assert_eq!(heap.cow_fault(&mut space, addr + 17), Ok(true));
        assert_eq!((heap.bytes(), heap.shared_bytes()), (PAGE, 2 * PAGE));
        let p0 = space.writable(addr).unwrap();
        assert_ne!(p0, backing.ptr() as usize);
        unsafe { assert_eq!((p0 as *const u8).read(), 0x11); (p0 as *mut u8).write(0x99); }
        assert_eq!(backing.bytes_mut()[0], 0x11, "backing file page untouched");
        // W+X is refused; PROT_READ prevents CoW on page 1; PROT_NONE unmaps page 2.
        assert_eq!(heap.protect(&mut space, addr, PAGE, PROT_WRITE | PROT_EXEC), Err(ERR_RIGHTS));
        assert_eq!(heap.protect(&mut space, addr + PAGE, PAGE, PROT_READ), Ok(false));
        assert_eq!(heap.cow_fault(&mut space, addr + PAGE), Ok(false), "read-only page does not CoW");
        assert_eq!(heap.protect(&mut space, addr + 2 * PAGE, PAGE, PROT_NONE), Ok(false));
        assert!(space.readable(addr + 2 * PAGE).is_none());
        // Restoring PROT_READ | PROT_WRITE on page 1 re-enables CoW; PROT_READ | PROT_EXEC on page 0 makes it RX.
        assert_eq!(heap.protect(&mut space, addr + PAGE, PAGE, PROT_READ | PROT_WRITE), Ok(false));
        assert_eq!(heap.cow_fault(&mut space, addr + PAGE), Ok(true));
        assert_eq!(heap.protect(&mut space, addr, PAGE, PROT_READ | PROT_EXEC), Ok(true));
        assert!(space.readable(addr).is_some() && space.writable(addr).is_none());
        // Revoking node 42 keeps copied pages 0 and 1 and unmaps/replaces uncopied page 2 from backing.
        let _ = heap.revoke(&mut space, &[42], true, true);
        assert!(!heap.maps_foreign(backing.ptr() as usize, 3 * PAGE) && heap.shared_bytes() == 0 && heap.blocks[0].physical == 0);
        unsafe { assert_eq!((space.readable(addr).unwrap() as *const u8).read(), 0x99); }
        // The uncopied page is a zero page of the task's own, once touched (000-KRN-0431).
        assert!(space.readable(addr + 2 * PAGE).is_none() && !heap.is_due(addr + 2 * PAGE, false), "still PROT_NONE");
        heap.protect(&mut space, addr + 2 * PAGE, PAGE, PROT_READ | PROT_WRITE).unwrap();
        heap.fill(&mut space, addr + 2 * PAGE).unwrap();
        unsafe { assert_eq!((space.readable(addr + 2 * PAGE).unwrap() as *const u8).read(), 0); }
    }
}
