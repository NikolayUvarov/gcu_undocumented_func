// Four levels and one scratch page, all inside the already cleared workspace.
use core::arch::{asm, global_asm};

global_asm!(include_str!("translation.S"));
unsafe extern "C" { fn roundtrip(root: u64, test: u64, outside: u64) -> u32; }

const BLOCK: u64 = 2 * 1024 * 1024;
const PAGE: u64 = 4096;
const TABLE: u64 = 3;
// Normal non-cacheable, AF, inner shareable, EL1 only. Text is read-only and data is PXN.
const LEAF: u64 = 3 | (2 << 2) | (3 << 8) | (1 << 10) | (1 << 54);
const RO: u64 = 1 << 7;
const PXN: u64 = 1 << 53;

pub unsafe fn probe(start: u64, end: u64, workspace: *mut u64, stack_top: u64) -> u32 {
    if start == 0 || start >= end || end > 1 << 32 || start / BLOCK != (end - 1) / BLOCK ||
        start & (PAGE - 1) != 0 || end & (PAGE - 1) != 0 || stack_top < start + 5 * PAGE ||
        stack_top + PAGE != workspace as u64 || workspace as u64 + 16 * PAGE != end { return 36; }
    let root = workspace as u64;
    for (level, shift) in [39, 30, 21].into_iter().enumerate() {
        let index = ((start >> shift) & 511) as usize;
        let next = root + (level as u64 + 1) * PAGE;
        unsafe { workspace.add(level * 512 + index).write_volatile(next | TABLE) }
    }
    let mut page = start;
    while page < end {
        let offset = ((page >> 12) & 511) as usize;
        let flags = if page < stack_top - 4 * PAGE { RO } else { PXN };
        // Keep the padding page above the stack unmapped.
        if page != stack_top {
            unsafe { workspace.add(3 * 512 + offset).write_volatile(page | LEAF | flags) }
        }
        page += PAGE;
    }
    let code = unsafe { roundtrip(root, root + 4 * PAGE, stack_top) };
    for i in 0..5 * 512 { unsafe { workspace.add(i).write_volatile(0) } }
    unsafe { asm!("dsb sy") }
    if (0..5 * 512).any(|i| unsafe { workspace.add(i).read_volatile() } != 0) { return 60; }
    code
}
