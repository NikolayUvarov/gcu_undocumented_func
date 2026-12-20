#![no_std]
#![no_main]

#[path = "../../common/fdt.rs"]
mod fdt;
use core::{arch::global_asm, panic::PanicInfo, slice};

global_asm!(include_str!("handoff.S"));

#[cfg(nitrogen_scratch)]
mod scratch;

#[cfg(nitrogen_draft)]
#[path = "../../common/abi.rs"]
mod abi;

#[cfg(nitrogen_draft)]
mod draft;

#[cfg(nitrogen_place)]
mod placement;

#[cfg(nitrogen_translation)]
mod translation;

#[cfg(nitrogen_interrupt)]
mod interrupt;

#[cfg(nitrogen_pending)]
mod pending;

#[cfg(nitrogen_ppi)]
mod ppi;

#[cfg(nitrogen_compare)]
mod compare;

#[panic_handler]
fn failed(_: &PanicInfo) -> ! {
    unsafe extern "C" { fn reset() -> !; }
    unsafe { reset() }
}

// Summarize the firmware tree without following any physical range it describes.
#[no_mangle]
pub unsafe extern "C" fn inspect(ptr: *const u8, start: u64, end: u64, len: usize, el: u64,
                                 _workspace: *mut u64, _stack_top: u64) -> u32 {
    let state = unsafe { classify(ptr, start, end, len, el, _workspace, _stack_top) };
    #[cfg(nitrogen_place)]
    return if state == 180 { unsafe { placement::probe(start, _stack_top) } } else { 24 };
    #[cfg(nitrogen_translation)]
    return if state == 180 { unsafe { translation::probe(start, end, _workspace, _stack_top) } } else { 24 };
    #[cfg(nitrogen_interrupt)]
    return if state == 180 { unsafe { interrupt::probe() } } else { 24 };
    #[cfg(nitrogen_compare)]
    return if state == 180 { unsafe { compare::probe() } } else { 24 };
    #[cfg(not(any(nitrogen_place, nitrogen_translation, nitrogen_interrupt, nitrogen_compare)))]
    state
}

unsafe fn classify(ptr: *const u8, start: u64, end: u64, len: usize, el: u64,
                   _workspace: *mut u64, _stack_top: u64) -> u32 {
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
    #[cfg(nitrogen_board)]
    if tree.find(|n| n.depth() == 0 && n.string("compatible") == Some(b"qcom,sdm636-mtp")).is_some() {
        let delay = board_delay(&tree, el, false);
        #[cfg(nitrogen_scratch)]
        if delay == 120 {
            let checked = unsafe { scratch::probe(&tree, blob, start, end, _workspace, _stack_top) };
            #[cfg(nitrogen_draft)]
            if checked == 156 {
                return unsafe { draft::probe(&tree, dt_start, start, end, _workspace) };
            }
            return checked;
        }
        return delay;
    }
    36 + 6 * u32::from(el == 8) + 12 * u32::from(reserved) + 24 * u32::from(gic)
}

#[cfg(nitrogen_board)]
fn board_delay(tree: &fdt::Tree, el: u64, single: bool) -> u32 {
    let Some(gic) = tree.find(|n| n.enabled() && n.has("interrupt-controller")
        && n.prop("compatible") == Some(b"arm,gic-v3\0")) else { return 84 };
    let Some(mut regs) = gic.reg() else { return 90 };
    if regs.next() != Some((0x17a00000, 0x10000)) || regs.next() != Some((0x17b00000, 0x100000)) {
        return 90;
    }
    let Some(timer) = tree.at_path(b"/timer") else { return 96 };
    let Some(psci) = tree.at_path(b"/psci") else { return 96 };
    let ppi = timer.prop("interrupts").and_then(|v| v.get(24..32));
    if !psci.enabled() || !timer.enabled() || psci.string("method") != Some(b"smc")
        || psci.string("compatible") != Some(b"arm,psci-1.0")
        || timer.string("compatible") != Some(b"arm,armv8-timer")
        || gic.u32("phandle").is_none() || timer.u32("interrupt-parent") != gic.u32("phandle")
        || ppi != Some(&[0, 0, 0, 1, 0, 0, 0, 3]) { return 96; }
    let mut seen = 0u32;
    let count = fdt::cpus(tree, |id| {
        seen |= match id {
            0..=3 => 1 << id,
            0x100..=0x103 => 16 << (id - 0x100),
            _ => 0,
        };
    });
    let expected = if single { ((1, 0), 1) } else { ((8, 0), 255) };
    if (count, seen) != expected { return 102; }
    let mut guards = 0u32;
    fdt::reserved(tree, |base, size| {
        guards |= match (base, size) {
            (0x85600000, 0x100000) => 1,
            (0x85700000, 0x100000) => 2,
            (0x85800000, 0x3700000) => 4,
            (0x8ac00000, 0x7e00000) => 8,
            (0x92a00000, 0x2200000) => 16,
            (0x94c00000, 0x200000) => 32,
            (0x94e00000, 0x100000) => 64,
            (0x9d400000, 0x23ff000) => 128,
            (0x9f7ff000, 0x1000) => 256,
            _ => 0,
        };
    });
    if guards != 511 { return 108; }
    if el == 4 { 120 } else { 114 }
}
