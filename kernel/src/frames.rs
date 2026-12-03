// Physical frames for task memory (issue 150): the free RAM of the firmware map outside the kernel arena. Heap blocks,
// memory objects, screens, images and stacks come from here, and each task's kernel structures (`memory::Frames`).
use crate::abi::StatPhys;
use core::alloc::Layout;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, Ordering};
use alloc::vec::Vec;
use linked_list_allocator::Heap;

const CONVENTIONAL: u32 = 7; // EfiConventionalMemory: free after ExitBootServices
#[cfg(target_arch = "aarch64")] const BOOT_SERVICES: [u32; 2] = [3, 4]; // EfiBootServicesCode and Data: free after ExitBootServices too (100004-KRN-0301)
const IDENTITY_END: u64 = crate::mmu::IDENTITY_END; // what the identity map covers whole (x86: 4 GiB, aarch64: 1 TiB); x86 RAM above: mmu::high_ram
const MIN_RANGE: u64 = 2 * 1024 * 1024;

// One heap for each free range of the firmware map, as many as it lists (issue 171: no fixed count).
struct Pool { heaps: Vec<Heap> }
static mut POOL: Pool = Pool { heaps: Vec::new() };
static LOCK: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);

fn locked<T>(f: impl FnOnce(&mut Pool) -> T) -> T {
    crate::interrupts::without(|| {
        while LOCK.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { core::hint::spin_loop(); }
        let result = f(unsafe { &mut *core::ptr::addr_of_mut!(POOL) });
        LOCK.store(false, Ordering::Release);
        result
    })
}

// The parts of [start, end) outside every range the board reserves (100000-PRT-0009: a device tree's), in order.
fn outside_reserved(start: u64, end: u64, take: &mut impl FnMut(u64, u64)) {
    let mut holes = [(0u64, 0u64); 16];
    let mut count = 0;
    crate::platform::reserved(|s, e| if count < holes.len() { holes[count] = (s, e); count += 1; });
    let mut cut = start;
    while cut < end {
        let Some(&(s, e)) = holes[..count].iter().filter(|&&(s, e)| e > cut && s < end).min_by_key(|h| h.0) else { take(cut, end); return };
        if s > cut { take(cut, s); }
        cut = e.max(cut);
    }
}

/// Takes every free conventional range the kernel maps, highest first. The bootloader allocated everything it hands
/// over (arena, boot images, kernel, memory map) as loader data, so conventional memory is unused.
pub unsafe fn init(map: &[StatPhys]) {
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    let mut take = |start: u64, end: u64| if end > start && end - start >= MIN_RANGE { ranges.push((start, end)); };
    for entry in map.iter().filter(|e| e.kind == CONVENTIONAL) {
        let (start, end) = (entry.start.max(0x10_0000).next_multiple_of(4096), entry.start + entry.pages * 4096);
        outside_reserved(start, end.min(IDENTITY_END), &mut take);
        // x86-64: RAM above 4 GiB, as far as the kernel maps it (issue 171).
        if let Some((high, top)) = crate::mmu::high_ram(start, end) { take(high, top); }
    }
    // Highest first: task memory comes from above 4 GiB while there is some; nothing a device reaches is task memory.
    ranges.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    locked(|pool| {
        pool.heaps.reserve_exact(ranges.len());
        for &(start, end) in &ranges {
            let mut heap = Heap::empty();
            heap.init(start as *mut u8, (end - start) as usize);
            pool.heaps.push(heap);
        }
    });
    READY.store(true, Ordering::Release);
}

pub fn ready() -> bool { READY.load(Ordering::Acquire) }

/// The firmware's boot-services ranges into the pool once the kernel's own tables and vectors are in (100004-KRN-0301),
/// but each holding an address in `keep` (the boot CPU's stack, the device tree, the ACPI tables): (bytes taken, ranges
/// kept). Called on aarch64 alone: PC firmware may still touch them from runtime services called without SetVirtualAddressMap.
#[cfg(target_arch = "aarch64")] pub unsafe fn take_boot_services(map: &[StatPhys], keep: &[u64]) -> (u64, usize) {
    let (mut ranges, mut kept): (Vec<(u64, u64)>, usize) = (Vec::new(), 0);
    for entry in map.iter().filter(|e| BOOT_SERVICES.contains(&e.kind)) {
        let end = entry.start + entry.pages * 4096;
        if keep.iter().any(|&at| (entry.start..end).contains(&at)) { kept += 1; continue; }
        outside_reserved(entry.start.max(0x10_0000).next_multiple_of(4096), end.min(IDENTITY_END), &mut |s, e| if e > s && e - s >= MIN_RANGE { ranges.push((s, e)); });
    }
    locked(|pool| for &(start, end) in &ranges {
        let mut heap = Heap::empty();
        heap.init(start as *mut u8, (end - start) as usize);
        pool.heaps.push(heap);
    });
    (ranges.iter().map(|(s, e)| e - s).sum(), kept)
}

/// Zeroed frames for `layout`, or None when no range has room.
pub fn allocate(layout: Layout) -> Option<NonNull<u8>> {
    let pointer = allocate_unzeroed(layout)?;
    unsafe { core::ptr::write_bytes(pointer.as_ptr(), 0, layout.size()); }
    Some(pointer)
}

/// Zeroed frames for `layout` wholly below `limit`, for a DMA region too large for the arena (100004-KRN-0319).
pub fn allocate_below(layout: Layout, limit: u64) -> Option<NonNull<u8>> {
    let pointer = locked(|pool| pool.heaps.iter_mut().filter(|heap| (heap.bottom() as u64) < limit).find_map(|heap| {
        let pointer = heap.allocate_first_fit(layout).ok()?;
        if pointer.as_ptr() as u64 + layout.size() as u64 <= limit { return Some(pointer); }
        unsafe { heap.deallocate(pointer, layout); }
        None
    }))?;
    unsafe { core::ptr::write_bytes(pointer.as_ptr(), 0, layout.size()); }
    Some(pointer)
}

/// Frames for `layout` as they are: the caller zeroes them before any task can see them (262-KRN-0160).
pub fn allocate_unzeroed(layout: Layout) -> Option<NonNull<u8>> {
    locked(|pool| pool.heaps.iter_mut().find_map(|heap| heap.allocate_first_fit(layout).ok()))
}

/// # Safety
/// `pointer` and `layout` must come from `allocate`.
pub unsafe fn free(pointer: NonNull<u8>, layout: Layout) {
    let at = pointer.as_ptr() as usize;
    locked(|pool| {
        let heap = pool.heaps.iter_mut().find(|h| (h.bottom() as usize..h.top() as usize).contains(&at)).expect("frames freed outside the pool");
        heap.deallocate(pointer, layout);
    });
}

/// Whether `pointer` lies in the pool (and so goes back to it).
pub fn owns(pointer: *const u8) -> bool {
    let at = pointer as usize;
    ready() && locked(|pool| pool.heaps.iter().any(|h| (h.bottom() as usize..h.top() as usize).contains(&at)))
}

/// (total, free) bytes of the pool.
pub fn stats() -> (usize, usize) {
    locked(|pool| pool.heaps.iter().fold((0, 0), |(t, f), h| (t + h.size(), f + h.free())))
}
