//! Host tests of the program heap (libmind/src/heap.rs) over a simulated page source.
#[path = "../libmind/src/heap.rs"]
mod heap;
use heap::{Heap, PageSource, ARENA_BYTES, FIRST_ARENAS, PAGE};
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::collections::HashMap;

#[derive(Default)]
struct Host { blocks: HashMap<usize, usize>, limit: usize }
impl Host { fn up_to(limit: usize) -> Self { let mut host = Self::default(); host.limit = limit; host } }
impl PageSource for Host {
    fn alloc(&mut self, bytes: usize) -> usize {
        assert!(bytes % PAGE == 0 && bytes > 0);
        if self.blocks.len() >= self.limit { return 0; }
        let address = unsafe { alloc_zeroed(Layout::from_size_align(bytes, PAGE).unwrap()) } as usize;
        self.blocks.insert(address, bytes);
        address
    }
    fn free(&mut self, address: usize, bytes: usize) {
        assert_eq!(self.blocks.remove(&address), Some(bytes), "free of an unknown block");
        unsafe { dealloc(address as *mut u8, Layout::from_size_align(bytes, PAGE).unwrap()) };
    }
}

impl Drop for Host {
    fn drop(&mut self) { for (address, bytes) in self.blocks.drain() { unsafe { dealloc(address as *mut u8, Layout::from_size_align(bytes, PAGE).unwrap()) }; } }
}

struct Rng(u64);
impl Rng { fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 } }

#[test]
fn random_workload_is_aligned_disjoint_and_intact() {
    let mut heap = Heap::new(Host::up_to(32));
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut live: Vec<(usize, Layout, u8)> = Vec::new();
    for step in 0..20_000 {
        if live.len() < 400 && rng.next() % 3 != 0 {
            let size = match rng.next() % 10 { 0 => 1 + rng.next() as usize % 300_000, 1..=2 => 1 + rng.next() as usize % 20_000, _ => 1 + rng.next() as usize % 2048 };
            let align = 1 << (rng.next() % 13);
            let layout = Layout::from_size_align(size, align).unwrap();
            let pointer = unsafe { heap.alloc(layout) } as usize;
            assert_ne!(pointer, 0, "allocation {step} of {size} failed");
            assert_eq!(pointer % align, 0, "misaligned");
            for &(other, other_layout, _) in &live { assert!(pointer + size <= other || other + other_layout.size() <= pointer, "overlap"); }
            let tag = step as u8;
            unsafe { std::ptr::write_bytes(pointer as *mut u8, tag, size) };
            live.push((pointer, layout, tag));
        } else if !live.is_empty() {
            let (pointer, layout, tag) = live.swap_remove(rng.next() as usize % live.len());
            let bytes = unsafe { std::slice::from_raw_parts(pointer as *const u8, layout.size()) };
            assert!(bytes.iter().all(|&b| b == tag), "object was overwritten");
            unsafe { heap.dealloc(pointer as *mut u8, layout) };
        }
    }
    for (pointer, layout, _) in live.drain(..) { unsafe { heap.dealloc(pointer as *mut u8, layout) }; }
    let stats = heap.stats();
    assert_eq!(stats.large_blocks, 0);
    assert!(stats.arenas <= FIRST_ARENAS);
}

#[test]
fn small_objects_reuse_freed_memory_and_use_one_arena() {
    let mut heap = Heap::new(Host::up_to(32));
    let layout = Layout::from_size_align(24, 8).unwrap();
    let first: Vec<usize> = (0..1000).map(|_| unsafe { heap.alloc(layout) } as usize).collect();
    for &p in &first { unsafe { heap.dealloc(p as *mut u8, layout) }; }
    let second: Vec<usize> = (0..1000).map(|_| unsafe { heap.alloc(layout) } as usize).collect();
    let mut a = first.clone(); a.sort(); let mut b = second.clone(); b.sort();
    assert_eq!(a, b, "freed objects are reused");
    assert_eq!(heap.stats().arenas, 1);
}

#[test]
fn exhaustion_returns_null_and_recovers() {
    let mut heap = Heap::new(Host::up_to(2));
    let medium = Layout::from_size_align(ARENA_BYTES / 2, 8).unwrap(); // too big for medium: a large block
    let a = unsafe { heap.alloc(medium) };
    let b = unsafe { heap.alloc(medium) };
    assert!(!a.is_null() && !b.is_null());
    assert!(unsafe { heap.alloc(medium) }.is_null(), "past the block limit allocation fails");
    unsafe { heap.dealloc(a, medium) };
    assert!(!unsafe { heap.alloc(medium) }.is_null(), "a freed block can be used again");
    assert!(unsafe { heap.alloc(Layout::from_size_align(16, 8192).unwrap()) }.is_null(), "alignment above a page is refused");
}

#[test]
fn medium_runs_coalesce_after_free() {
    let mut heap = Heap::new(Host::up_to(32));
    let quarter = Layout::from_size_align(ARENA_BYTES / 4, PAGE).unwrap();
    let parts: Vec<*mut u8> = (0..4).map(|_| unsafe { heap.alloc(quarter) }).collect();
    assert_eq!(heap.stats().arenas, 1);
    for &p in &parts { unsafe { heap.dealloc(p, quarter) }; }
    assert_eq!(heap.stats().pages_used, 0);
    let half = Layout::from_size_align(200 * 1024, PAGE).unwrap();
    let x = unsafe { heap.alloc(half) };
    assert_eq!(x, parts[0], "the run starts at the first free page again");
    assert_eq!(heap.stats().arenas, 1);
}

#[test]
fn small_objects_go_on_past_the_first_arenas_until_the_source_refuses() {
    // 000-KRN-0444: a B-tree node of 592 bytes, 100 MiB of them; the arenas' records move to pages twice on the way.
    let mut heap = Heap::new(Host::up_to(102)); // 101 arenas and their table
    let layout = Layout::from_size_align(592, 8).unwrap();
    let mut nodes = Vec::new();
    loop {
        let node = unsafe { heap.alloc(layout) };
        if node.is_null() { break; }
        unsafe { std::ptr::write_bytes(node, nodes.len() as u8, layout.size()) };
        nodes.push(node);
    }
    assert_eq!(heap.stats().arenas, 101);
    assert_eq!(nodes.len(), 101 * (ARENA_BYTES / PAGE) * (PAGE / 768), "every page of every arena, five nodes a page");
    let mut places: Vec<usize> = nodes.iter().map(|&n| n as usize).collect();
    places.sort();
    assert!(places.windows(2).all(|two| two[1] - two[0] >= 592), "overlap");
    for (i, &node) in nodes.iter().enumerate() {
        assert!(unsafe { std::slice::from_raw_parts(node, layout.size()) }.iter().all(|&b| b == i as u8), "node {i} was overwritten");
    }
    unsafe { heap.dealloc(nodes[7], layout) };
    assert_eq!(unsafe { heap.alloc(layout) }, nodes[7], "a freed node is used again");
    assert!(unsafe { heap.alloc(layout) }.is_null(), "and the source still refuses more");
}

#[test]
fn medium_runs_are_found_and_freed_in_arenas_of_a_grown_table() {
    let mut heap = Heap::new(Host::up_to(1000));
    let layout = Layout::from_size_align(200 * 1024, PAGE).unwrap(); // five an arena
    let mut runs: Vec<(usize, u8)> = Vec::new();
    for i in 0..1500 { let run = unsafe { heap.alloc(layout) }; assert!(!run.is_null()); unsafe { std::ptr::write_bytes(run, i as u8, layout.size()) }; runs.push((run as usize, i as u8)); }
    assert_eq!(heap.stats().arenas, 300);
    for &(run, tag) in &runs { assert!(unsafe { std::slice::from_raw_parts(run as *const u8, layout.size()) }.iter().all(|&b| b == tag)); }
    let mut freed: Vec<usize> = runs.iter().skip(1).step_by(3).map(|r| r.0).collect();
    for &run in &freed { unsafe { heap.dealloc(run as *mut u8, layout) }; }
    let mut again: Vec<usize> = (0..freed.len()).map(|_| unsafe { heap.alloc(layout) } as usize).collect();
    freed.sort(); again.sort();
    assert_eq!(freed, again, "every freed run is found again");
    assert_eq!(heap.stats().arenas, 300);
    for &(run, _) in &runs { unsafe { heap.dealloc(run as *mut u8, layout) }; }
    assert_eq!(heap.stats().pages_used, 0);
}

#[test]
fn a_size_takes_no_more_than_its_class_and_keeps_its_alignment() {
    for size in 1..=2048usize {
        for align in (0..12).map(|a| 1usize << a) {
            let mut heap = Heap::new(Host::up_to(2));
            let layout = Layout::from_size_align(size, align).unwrap();
            let (a, b) = unsafe { (heap.alloc(layout) as usize, heap.alloc(layout) as usize) };
            assert!(a % align == 0 && b % align == 0, "{size} at {align}");
            let class = b - a;
            assert!(class >= size && class <= size.max(align).max(16).next_power_of_two(), "{size} at {align} took {class}");
            if (33..=768).contains(&size) && align <= 16 { assert!(class * 2 <= size * 3, "{size} took {class}: more than half as much again"); }
        }
    }
}
