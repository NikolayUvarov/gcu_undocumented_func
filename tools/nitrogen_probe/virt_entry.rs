// QEMU virt only. The physical placement probe has no jump to the kernel.
#![no_std]
#![no_main]

#[path = "../../common/abi.rs"]
mod abi;
#[path = "../../common/fdt.rs"]
mod fdt;
#[path = "../../bootloader/src/elf_reloc.rs"]
mod elf_reloc;

use core::{arch::{asm, global_asm}, panic::PanicInfo, ptr, slice};
use abi::{BootInfo, StatPhys, ProgramImage, BOOT_HANDOFF_VERSION, BOOT_SLOT_A};
#[allow(dead_code)]
mod layout { include!(env!("NITROGEN_LAYOUT")); }
use layout::{SIZE, DYNAMIC, DYNAMIC_LEN};

global_asm!(include_str!("virt_entry.S"));

#[link_section = ".kernel"]
static mut KERNEL: [u8; SIZE] = *include_bytes!(env!("NITROGEN_IMAGE"));

#[repr(align(4096))]
struct Aligned<const N: usize>([u8; N]);
static INIT: Aligned<{include_bytes!(env!("NITROGEN_INIT")).len()}> =
    Aligned(*include_bytes!(env!("NITROGEN_INIT")));

const BASE: u64 = 0x4008_0000;
const HEAP: u64 = 0x4040_0000;
const FRAMES: u64 = 0x4140_0000;
const LIMIT: u64 = 0x4240_0000;

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop { unsafe { asm!("wfe") } }
}

#[no_mangle]
unsafe extern "C" fn enter(tree: *const u8, scratch: *mut u8, end: u64) -> ! {
    assert!(end <= HEAP && scratch as u64 + 8192 == end);
    let dt = tree as u64;
    assert!((LIMIT..0x5000_0000 - 40).contains(&dt));
    let len = fdt::total_size(slice::from_raw_parts(tree, 40)).unwrap();
    assert!((40..=0x20_0000).contains(&len) && dt + len as u64 <= 0x5000_0000);
    let t = fdt::Tree::open(slice::from_raw_parts(tree, len)).unwrap();
    assert!(t.find(|n| n.depth() == 0 && n.compatible(&["linux,dummy-virt"])).is_some());
    let b = fdt::board(&t);
    assert!(b.psci == Some(fdt::Conduit::Hvc) && b.gic.is_some() && b.console.is_some());
    let target = ptr::addr_of_mut!(KERNEL).cast::<u8>();
    let image = slice::from_raw_parts_mut(target, SIZE);
    elf_reloc::apply(image, 0, target as u64, DYNAMIC, DYNAMIC_LEN).unwrap();
    let m = scratch.add(4096).cast::<StatPhys>();
    m.write(StatPhys { kind: 2, index: 0, start: BASE, pages: (FRAMES - BASE) / 4096 });
    m.add(1).write(StatPhys { kind: 7, index: 1, start: FRAMES, pages: (LIMIT - FRAMES) / 4096 });
    m.add(2).write(StatPhys { kind: 2, index: 2, start: dt, pages: (len as u64).div_ceil(4096) });
    let info = &mut *scratch.cast::<BootInfo>();
    info.abi_version = BOOT_HANDOFF_VERSION;
    info.cpu_count = 1;
    info.device_tree = dt;
    info.memory_map = m;
    info.memory_map_len = 3;
    info.heap_ptr = HEAP as *mut u8;
    info.heap_len = (FRAMES - HEAP) as usize;
    info.boot_slot.slot = BOOT_SLOT_A;
    info.boot_slot.trial = 1;
    info.boot_slot.deadline_s = 5;
    info.programs[0] = ProgramImage {data: INIT.0.as_ptr(), len: INIT.0.len()};
    asm!("dsb sy", "ic iallu", "dsb sy", "isb", "br x1", in("x0") info, in("x1") target, options(noreturn));
}

const _: () = assert!(core::mem::size_of::<BootInfo>() <= 4096);
