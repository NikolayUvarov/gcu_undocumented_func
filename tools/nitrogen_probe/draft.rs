// The record is checked in RAM, erased and never passed to the kernel.
use super::{abi::{BootInfo, StatPhys, BOOT_HANDOFF_VERSION}, fdt};
use core::{arch::{asm, global_asm}, mem::size_of, ptr::addr_of_mut};

const PAGE: usize = 4096;
const _: () = assert!(size_of::<BootInfo>() <= PAGE && size_of::<StatPhys>() <= PAGE);

#[repr(C)]
struct Controls { mpidr: u64, sctlr: u64 }

global_asm!(".text", ".global read_controls", "read_controls:",
            "mrs x0, mpidr_el1", "mrs x1, sctlr_el1", "ret");

unsafe extern "C" { fn read_controls() -> Controls; }

// Both pages were checked and cleared by scratch::probe. All absent services and pointers stay zero.
pub unsafe fn probe(tree: &fdt::Tree, dt: u64, start: u64, end: u64, workspace: *mut u64) -> u32 {
    let Controls { mpidr, sctlr } = unsafe { read_controls() };
    let affinity = mpidr & 0xff_00ff_ffff;
    let mut found = false;
    fdt::cpus(tree, |id| found |= id == affinity);
    if !found || affinity > 0xff_ffff { return 162; }
    let id = affinity as u32;
    let info = workspace.cast::<BootInfo>();
    let map = unsafe { workspace.byte_add(PAGE).cast::<StatPhys>() };
    let pages = (end - start) / PAGE as u64;
    let good = unsafe {
        map.write_volatile(StatPhys { kind: 2, index: 0, start, pages });
        addr_of_mut!((*info).abi_version).write_volatile(BOOT_HANDOFF_VERSION);
        addr_of_mut!((*info).cpu_count).write_volatile(1);
        addr_of_mut!((*info).apic_ids[0]).write_volatile(id);
        addr_of_mut!((*info).device_tree).write_volatile(dt);
        addr_of_mut!((*info).memory_map).write_volatile(map);
        addr_of_mut!((*info).memory_map_len).write_volatile(1);
        asm!("dsb sy");
        // Never follow a pointer read back from the draft.
        let region = map.read_volatile();
        let record = &*info;
        BootInfo::read_abi_version(info) == Some(BOOT_HANDOFF_VERSION) &&
            record.cpu_count == 1 && record.apic_ids[0] == id && record.device_tree == dt &&
            record.memory_map == map && record.memory_map_len == 1 &&
            region.kind == 2 && region.index == 0 && region.start == start && region.pages == pages &&
            record.efi_runtime == 0 && record.acpi_rsdp == 0 && record.fb_ptr.is_null() &&
            record.heap_ptr.is_null() && record.heap_len == 0 && record.live_volume == 0 &&
            record.images().all(|program| program.data.is_null() && program.len == 0)
    };
    for i in 0..(2 * PAGE / 8) { unsafe { workspace.add(i).write_volatile(0) } }
    unsafe { asm!("dsb sy") }
    if (0..2 * PAGE / 8).any(|i| unsafe { workspace.add(i).read_volatile() } != 0) { return 174; }
    if !good { return 168; }
    let bits = (sctlr & 1) | ((sctlr >> 1) & 2) | ((sctlr >> 10) & 4);
    180 + 6 * bits as u32
}
