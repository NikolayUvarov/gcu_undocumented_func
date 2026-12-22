// Fields shared by the EFI loader and the arm64 Image loader (100005-PRT-0024).
use crate::abi::{BootInfo, ProgramImage, StatPhys, BOOT_HANDOFF_VERSION};

pub fn base(info: &mut BootInfo, init: ProgramImage, heap_ptr: *mut u8, heap_len: usize,
            memory_map: *const StatPhys, device_tree: u64, cpu_count: usize, apic_ids: [u32; 8]) {
    info.abi_version = BOOT_HANDOFF_VERSION;
    info.programs[0] = init;
    info.heap_ptr = heap_ptr;
    info.heap_len = heap_len;
    info.memory_map = memory_map;
    info.device_tree = device_tree;
    info.cpu_count = cpu_count;
    info.apic_ids = apic_ids;
}
