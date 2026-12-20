#![no_std]
#![no_main]

#[path = "../../common/fdt.rs"]
mod fdt;
use core::{arch::global_asm, panic::PanicInfo, slice};

global_asm!(include_str!("handoff.S"));

#[panic_handler]
fn failed(_: &PanicInfo) -> ! {
    unsafe extern "C" { fn reset() -> !; }
    unsafe { reset() }
}

// Summarize the firmware tree without following any physical range it describes.
#[no_mangle]
pub unsafe extern "C" fn inspect(ptr: *const u8, start: u64, end: u64, len: usize, el: u64) -> u32 {
    let blob = unsafe { slice::from_raw_parts(ptr, len) };
    let Some(tree) = fdt::Tree::open(blob) else { return 6 };
    let mut bank = false;
    let mut image = false;
    let mut dt = false;
    let mut invalid = false;
    let mut reserved = false;
    let mut gic = false;
    let mut clash = false;
    let dt_start = ptr as u64;
    let dt_end = dt_start + len as u64;
    let complete = tree.walk(|node| {
        if !node.enabled() { return true; }
        if node.depth() == 1 && node.string("device_type") == Some(b"memory") {
            let Some(regs) = node.reg() else { invalid = true; return false };
            let mut entries = 0;
            for (base, size) in regs {
                entries += 1;
                let Some(limit) = base.checked_add(size) else { invalid = true; return false };
                if size == 0 { continue; }
                bank = true;
                image |= base <= start && end <= limit;
                dt |= base <= dt_start && dt_end <= limit;
            }
            invalid |= node.parent().map(|n| n.cells()) != Some((2, 2))
                || node.prop("reg").map(|r| r.len()) != Some(entries * 16);
        }
        gic |= node.compatible(&["arm,gic-v3"]) && node.has("interrupt-controller");
        true
    });
    if !complete || invalid { return 6; }
    if !bank { return 12; }
    if !image { return 18; }
    if !dt { return 24; }
    fdt::reserved(&tree, |base, size| {
        if size == 0 { return; }
        reserved = true;
        clash |= base < end && base.saturating_add(size) > start;
    });
    if clash { return 30; }
    36 + 6 * u32::from(el == 8) + 12 * u32::from(reserved) + 24 * u32::from(gic)
}
