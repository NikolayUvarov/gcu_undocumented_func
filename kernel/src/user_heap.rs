use crate::abi::{ERR_INVALID, ERR_NO_MEMORY, ERR_RIGHTS, HEAP_MAX_BLOCKS, PROT_EXEC, PROT_NONE, PROT_READ, PROT_WRITE, SHARED_MAX_BYTES};
use crate::memory::{Frames, Region};
use crate::paging::{Caching, Space, PAGE, USER_END, USER_HEAP};
use alloc::vec::Vec;

struct Block {
    address: usize,
    physical: usize,
    memory: Option<Region>, // Some: own contiguous block (ALLOC or sink); None: foreign mapping (shared or private CoW)
    cow: Vec<Option<Region>, Frames>, // private CoW copies by page index (MEM_MAP_PRIVATE, 264-KRN-0357)
    prot: Vec<u8, Frames>, // per-page PROT_* once MEM_PROTECT changed from default_prot()
    caching: Caching,
    size: usize,
    node: u64, // derivation node of the capability a foreign mapping was made from
    writable: bool,
    private: bool, // MEM_MAP_PRIVATE: uncopied pages share `physical` read-only and copy on first write
    device: bool,
    sink: bool, // a revoked lease's place: one zeroed page of the task's own at each of its pages (000-KRN-0152)
}

impl Block {
    fn copied(&self) -> usize { self.cow.iter().flatten().count() }
    fn owned(&self) -> usize { if self.sink { PAGE } else if self.memory.is_some() { self.size } else { self.copied() * PAGE } }
    fn foreign(&self) -> usize { if self.memory.is_some() || self.sink || (!self.private && self.node == 0 && self.cow.len() == self.size / PAGE) { 0 } else if self.private { self.size - self.copied() * PAGE } else if !self.cow.is_empty() { 0 } else { self.size } }
    fn default_prot(&self) -> u8 { PROT_READ as u8 | if self.writable { PROT_WRITE as u8 } else { 0 } }
    fn page_prot(&self, page: usize) -> u8 { self.prot.get(page).copied().unwrap_or_else(|| self.default_prot()) }
    fn is_cow_pending(&self, page: usize) -> bool { self.private && !self.sink && self.cow.get(page).and_then(Option::as_ref).is_none() }
    fn page_phys(&self, page: usize) -> usize {
        if self.sink { self.physical } else if let Some(Some(r)) = self.cow.get(page) { r.ptr() as usize } else { self.physical + page * PAGE }
    }
    fn table_bytes(&self) -> usize { self.cow.capacity() * core::mem::size_of::<Option<Region>>() + self.prot.capacity() }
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
        self.insert_block(Block { address, physical: memory.ptr() as usize, memory: Some(memory), cow: Vec::new_in(Frames), prot: Vec::new_in(Frames), caching: Caching::Memory, size, node: 0, writable: true, private: false, device: false, sink: false });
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
        self.reserved_slots -= 1;
        if self.blocks.try_reserve(1).is_err() { return None; }
        let size = memory.len();
        let address = self.find_hole(size)?;
        Self::map_own(space, address, &memory, small)?;
        self.insert_block(Block { address, physical: memory.ptr() as usize, memory: Some(memory), cow: Vec::new_in(Frames), prot: Vec::new_in(Frames), caching: Caching::Memory, size, node: 0, writable: true, private: false, device: false, sink: false });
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
            Caching::Memory => space.map(address, physical, size, hw_write, false).ok()?,
            Caching::Uncached => space.map_uncached(address, physical, size).ok()?,
        }
        self.insert_block(Block { address, physical, memory: None, cow: Vec::new_in(Frames), prot: Vec::new_in(Frames), caching, size, node, writable: writable || device || private, private, device, sink: false });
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
        if page >= b.cow.len() {
            b.cow.try_reserve(page + 1 - b.cow.len()).map_err(|_| ())?;
            b.cow.resize_with(page + 1, || None);
        }
        let copy = Region::task_unzeroed(PAGE, PAGE).map_err(|_| ())?;
        unsafe { core::ptr::copy_nonoverlapping((b.physical + page * PAGE) as *const u8, copy.ptr(), PAGE); }
        let va = b.address + page * PAGE;
        space.set_page(va, Some((copy.ptr() as usize, true, false, b.caching))).map_err(|_| ())?;
        space.flush_pages(va, PAGE);
        b.cow[page] = Some(copy);
        self.bytes += PAGE;
        self.shared -= PAGE;
        Ok(true)
    }

    // Changes page protections on [address, address + size) within one block under W^X (264-KRN-0357).
    pub fn protect(&mut self, space: &mut Space, address: usize, size: usize, prot: usize) -> Result<bool, usize> {
        if prot & !(PROT_READ | PROT_WRITE | PROT_EXEC) != 0 || size == 0 || address % PAGE != 0 || size % PAGE != 0 { return Err(ERR_INVALID); }
        if prot & PROT_WRITE != 0 && prot & PROT_EXEC != 0 { return Err(ERR_RIGHTS); }
        let end = address.checked_add(size).ok_or(ERR_INVALID)?;
        let idx = self.blocks.partition_point(|b| b.address <= address);
        let Some(b) = idx.checked_sub(1).and_then(|i| self.blocks.get_mut(i)).filter(|b| end <= b.address + b.size) else { return Err(ERR_INVALID) };
        if (b.device && prot & PROT_EXEC != 0) || (!b.writable && prot & PROT_WRITE != 0) { return Err(ERR_RIGHTS); }
        let (pages, first, count, def) = (b.size / PAGE, (address - b.address) / PAGE, size / PAGE, b.default_prot());
        if prot as u8 != def || !b.prot.is_empty() {
            if b.prot.is_empty() {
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
        for p in first..first + count {
            let hw_w = want_w && !b.is_cow_pending(p);
            space.set_page(b.address + p * PAGE, Some((b.page_phys(p), hw_w, want_x, b.caching))).map_err(|_| ERR_NO_MEMORY)?;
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
            if self.blocks[i].private && self.blocks[i].copied() > 0 {
                let b = &mut self.blocks[i];
                let pages = b.size / PAGE;
                self.shared -= b.foreign();
                b.private = false; b.node = 0;
                if b.cow.len() < pages && b.cow.try_reserve(pages - b.cow.len()).is_ok() { b.cow.resize_with(pages, || None); }
                for p in 0..pages {
                    if b.cow.get(p).and_then(Option::as_ref).is_some() { continue; }
                    let va = b.address + p * PAGE;
                    let room = sink && PAGE <= self.limit.saturating_sub(self.bytes + self.retained);
                    let placed = if room && p < b.cow.len() { Region::task(PAGE, PAGE).ok() } else { None };
                    let pr = b.page_prot(p);
                    match placed {
                        Some(zero) if (pr == PROT_NONE as u8 && space.set_page(va, None).is_ok())
                            || (pr != PROT_NONE as u8 && space.set_page(va, Some((zero.ptr() as usize, pr & PROT_WRITE as u8 != 0, pr & PROT_EXEC as u8 != 0, b.caching))).is_ok()) => {
                            b.cow[p] = Some(zero); self.bytes += PAGE; sinks += 1;
                        }
                        _ => { let _ = space.set_page(va, None); }
                    }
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
                    self.blocks[i] = Block { address, physical: page.ptr() as usize, memory: Some(page), cow: Vec::new_in(Frames), prot: Vec::new_in(Frames), caching, size, node: 0, writable, private: false, device: false, sink: true };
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
        Some((b.memory.is_some() || b.private || !b.cow.is_empty(), b.device))
    }

    // Whether a foreign mapping was made from capability node `id`.
    pub fn made_from(&self, id: u64) -> bool { self.blocks.iter().any(|b| b.foreign() > 0 && b.node == id) }

    // Whether any writable mapping (own block or shared writable foreign; never private CoW) overlaps the physical range.
    pub fn writes(&self, physical: usize, size: usize) -> bool {
        self.blocks.iter().any(|b| {
            if b.private {
                b.cow.iter().flatten().any(|r| (r.ptr() as usize) < physical + size && physical < r.ptr() as usize + PAGE)
            } else if b.memory.is_some() {
                b.writable && b.physical < physical + size && physical < b.physical + b.owned()
            } else {
                b.writable && b.foreign() > 0 && b.physical < physical + size && physical < b.physical + b.size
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
        while let Some(mut b) = self.blocks.pop() {
            if let Some(r) = b.memory.take() { let _ = out.try_reserve(1); out.push(r); }
            while let Some(r) = b.cow.pop() { if let Some(r) = r { let _ = out.try_reserve(1); out.push(r); } }
        }
        self.blocks = Vec::new_in(Frames);
        out
    }

    // Returns the freed owned regions to the caller: if others still use one, the kernel holds on to it.
    #[cfg(test)]
    pub fn free(&mut self, space: &mut Space, address: usize) -> Option<Option<Region>> {
        self.free_with(space, address, true).map(|mut v| v.pop())
    }
    pub fn free_with(&mut self, space: &mut Space, address: usize, reclaim: bool) -> Option<Vec<Region, Frames>> {
        // A device mapping may be named by the address of registers inside its first page (MEM_MAP, 211-KRN-0021).
        let slot = self.blocks.iter().position(|b| b.address == address || (b.device && b.address == address & !(PAGE - 1)))?;
        let mut block = self.blocks.remove(slot);
        if reclaim { space.unmap(block.address, block.size); } else { space.unmap_leaves(block.address, block.size); }
        self.bytes -= block.owned();
        self.shared -= block.foreign();
        self.shrink_table();
        let mut out = Vec::new_in(Frames);
        if let Some(r) = block.memory.take() { let _ = out.try_reserve(1); out.push(r); }
        while let Some(r) = block.cow.pop() { if let Some(r) = r { let _ = out.try_reserve(1); out.push(r); } }
        Some(out)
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
        assert!(!heap.maps_foreign(backing.ptr() as usize, 3 * PAGE));
        unsafe { assert_eq!((space.readable(addr).unwrap() as *const u8).read(), 0x99); }
    }
}
