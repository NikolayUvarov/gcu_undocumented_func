// RAM trial only. No EFI, storage, device discovery, allocation outside the Image or production launch (100005-PRT-0024).
#![no_std]
#![no_main]

#[path = "../../common/abi.rs"] mod abi;
#[path = "../../common/fdt.rs"] mod fdt;
mod android_info;
mod elf_reloc;
mod handoff;

use abi::{BootInfo, ProgramImage, StatPhys};
use core::{arch::{asm, global_asm}, panic::PanicInfo, ptr, slice};
#[allow(dead_code)]
mod layout { include!(env!("NITROGEN_LAYOUT")); }
use layout::{SIZE, DYNAMIC, DYNAMIC_LEN};

global_asm!(include_str!("android.S"), virt = const cfg!(virt) as usize);
extern "C" { fn reset() -> !; }

#[link_section = ".kernel"]
static mut KERNEL: [u8; SIZE] = *include_bytes!(env!("NITROGEN_IMAGE"));

#[repr(align(4096))]
struct Aligned<const N: usize>([u8; N]);
static INIT: Aligned<{include_bytes!(env!("NITROGEN_INIT")).len()}> =
    Aligned(*include_bytes!(env!("NITROGEN_INIT")));

#[cfg(virt)]
fn say(text: &str) {
    for byte in text.bytes() {
        unsafe { ptr::write_volatile(0x0900_0000 as *mut u32, byte as u32); }
    }
}
#[cfg(not(virt))]
fn say(_: &str) {}

fn refuse(why: &str) -> ! {
    say("MIND IMAGE: REFUSED: ");
    say(why);
    say("\n");
    unsafe { reset() }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! { refuse("loader panic") }

unsafe fn copy_tree(src: u64, start: u64, end: u64, dest: *mut u8) -> &'static [u8] {
    let separate = |bytes: u64| src.checked_add(bytes).is_some_and(|limit| limit <= start || src >= end);
    if !separate(40) { refuse("FDT header touches Image"); }
    let tree = src as *const u8;
    let len = fdt::total_size(slice::from_raw_parts(tree, 40)).unwrap_or(0);
    if !(40..=0x20_0000).contains(&len) || !separate(len as u64) { refuse("FDT size or location"); }
    ptr::copy_nonoverlapping(tree, dest, len);
    slice::from_raw_parts(dest, len)
}

#[no_mangle]
unsafe extern "C" fn enter(tree: u64, start: u64, end: u64, heap: u64, frames: u64,
                           record: *mut u8, dest: *mut u8) -> ! {
    let blob = copy_tree(tree, start, end, dest);
    let info = &mut *record.cast::<BootInfo>();
    let map = &mut *record.add(4096).cast::<[StatPhys; 2]>();
    let init = ProgramImage { data: INIT.0.as_ptr(), len: INIT.0.len() };
    let mpidr: u64;
    asm!("mrs {}, mpidr_el1", out(reg) mpidr);
    if let Err(why) = android_info::populate(info, map, start..end, heap..frames, frames..end,
                                             blob, mpidr & 0xff_00ff_ffff, init) { refuse(why); }
    let dt = fdt::Tree::open(blob).unwrap();
    let board = fdt::board(&dt);
    let conduit = if cfg!(virt) { fdt::Conduit::Hvc } else { fdt::Conduit::Smc };
    let names: &[&str] = if cfg!(virt) { &["linux,dummy-virt"] } else { &["qcom,sdm636"] };
    if board.psci != Some(conduit) || board.gic.is_none()
        || dt.find(|n| n.depth() == 0 && n.compatible(names)).is_none() { refuse("board or PSCI"); }
    #[cfg(any(virt, ram_trial))] {
        info.boot_slot.slot = abi::BOOT_SLOT_A;
        info.boot_slot.trial = 1;
        info.boot_slot.deadline_s = if cfg!(ram_trial) { 57 } else { 5 };
        #[cfg(virt_smp)] { info.cpu_count = 4; }
    }
    let target = ptr::addr_of_mut!(KERNEL).cast::<u8>();
    let image = slice::from_raw_parts_mut(target, SIZE);
    if let Err(why) = elf_reloc::apply(image, 0, target as u64, DYNAMIC, DYNAMIC_LEN) { refuse(why); }
    say("MIND IMAGE: EL1, MMU OFF, FDT COPIED, TWO RANGES\n");
    // Drop stale clean lines for the entire page-aligned Image after the last uncached write.
    asm!("dsb sy", "mrs x5, ctr_el0", "ubfx x5, x5, #16, #4", "mov x6, #4", "lsl x5, x6, x5",
         "2: dc ivac, x3", "add x3, x3, x5", "cmp x3, x4", "b.lo 2b",
         "dsb sy", "ic iallu", "dsb sy", "isb", "mov sp, x2", "mov x29, xzr", "mov x30, xzr", "br x1",
         in("x0") info, in("x1") target, in("x2") record, in("x3") start, in("x4") end, options(noreturn));
}

const _: () = assert!(core::mem::size_of::<BootInfo>() <= 4096);
const _: () = assert!(core::mem::size_of::<[StatPhys; 2]>() <= 4096);
