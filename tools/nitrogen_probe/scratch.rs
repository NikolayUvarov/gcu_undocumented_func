// The only writable area apart from the stack is carried in the decompressed Image.
use super::fdt;
use core::arch::{asm, global_asm};

const BYTES: usize = 64 * 1024;
const WORDS: usize = BYTES / 8;

global_asm!(".section .scratch,\"aw\",%progbits", ".balign 4096", ".space {}, 0", const BYTES);

fn cell(b: &[u8]) -> Option<u64> {
    match b.len() {
        4 => Some(u32::from_be_bytes(b.try_into().ok()?) as u64),
        8 => Some(u64::from_be_bytes(b.try_into().ok()?)),
        _ => None,
    }
}

// Demand an explicit terminator within the shared reader's bound and before the structure.
fn reservation_map(blob: &[u8]) -> bool {
    let offset = |i: usize| u32::from_be_bytes(blob[i..i + 4].try_into().unwrap()) as usize;
    let (first, structure, strings) = (offset(16), offset(8), offset(12));
    if first < 40 || first > structure || structure + offset(36) > strings { return false; }
    for entry in blob[first..structure].chunks_exact(16).take(64) {
        let (Some(base), Some(size)) = (cell(&entry[..8]), cell(&entry[8..])) else { return false };
        if size == 0 { return base == 0; }
        if base.checked_add(size).is_none() { return false; }
    }
    false
}

// Only accept identity-mapped, fully enumerated ranges on this board.
fn fixed_ranges(tree: &fdt::Tree) -> bool {
    let Some(parent) = tree.at_path(b"/reserved-memory") else { return false };
    if !parent.enabled() || parent.cells() != (2, 2) || parent.prop("ranges") != Some(&[]) { return false; }
    let mut parents = 0;
    let mut valid = true;
    tree.walk(|node| {
        if node.depth() == 1 && node.name().split(|b| *b == b'@').next() == Some(b"reserved-memory") {
            parents += 1;
        }
        if node.is_child_of(&parent) {
            valid &= node.enabled() && !node.has("size") &&
                node.props().filter(|(name, _)| *name == b"reg").count() == 1 &&
                node.prop("reg").is_some_and(|v| v.len() == 16) &&
                node.first_reg().is_some_and(|(a, s)| s != 0 && a.checked_add(s).is_some());
        }
        true
    }) && valid && parents == 1
}

fn initrd_outside(tree: &fdt::Tree, start: u64, end: u64) -> bool {
    let Some(chosen) = tree.at_path(b"/chosen") else { return false };
    let (a, b) = (chosen.prop("linux,initrd-start"), chosen.prop("linux,initrd-end"));
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) if a.len() == b.len() => {
            matches!((cell(a), cell(b)), (Some(lo), Some(hi)) if lo < hi && (hi <= start || lo >= end))
        }
        _ => false,
    }
}

// ABL supplies the Image and the read-only blob. No FDT address supplies a destination.
pub unsafe fn probe(tree: &fdt::Tree, blob: &[u8], start: u64, end: u64, p: *mut u64, stack: u64) -> u32 {
    if !reservation_map(blob) || !fixed_ranges(tree) { return 126; }
    if !initrd_outside(tree, start, end) { return 132; }
    let base = p as u64;
    if start >= stack || stack.checked_add(4096) != Some(base) || base & 4095 != 0 ||
        base.checked_add(BYTES as u64) != Some(end) { return 138; }
    let pattern = |i: usize| 0xa55a_0ff0_5aa5_f00f ^ (i as u64);
    let zero = || (0..WORDS).all(|i| unsafe { p.add(i).read_volatile() } == 0);
    if !zero() { return 138; }
    for i in 0..WORDS { unsafe { p.add(i).write_volatile(pattern(i)) } }
    unsafe { asm!("dsb sy") }
    let good = (0..WORDS).rev().all(|i| unsafe { p.add(i).read_volatile() } == pattern(i));
    for i in 0..WORDS { unsafe { p.add(i).write_volatile(0) } }
    unsafe { asm!("dsb sy") }
    if !zero() { return 150; }
    if good { 156 } else { 144 }
}
