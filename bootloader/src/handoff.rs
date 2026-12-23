// The EFI and Image front ends start with the same absent records (100005-PRT-0024).
use crate::abi::{self, BootInfo, ProgramImage, StatPhys, BOOT_HANDOFF_VERSION};

pub fn base(init: ProgramImage, heap_ptr: *mut u8, heap_len: usize, memory_map: *const StatPhys,
            device_tree: u64, cpu_count: usize, apic_ids: [u32; 8]) -> BootInfo {
    let absent = ProgramImage { data: core::ptr::null(), len: 0 };
    let mut programs = [absent; abi::BOOT_PREFIX_IMAGES];
    programs[0] = init;
    BootInfo {
        fb_ptr: core::ptr::null_mut(), width: 0, height: 0, stride: 0, programs, heap_ptr, heap_len,
        ap_trampoline: 0, cpu_count, apic_ids, memory_map, memory_map_len: 0, pixel_format: 0,
        pixel_masks: [0; 3], acpi_rsdp: 0, cpu_features: 0, abi_version: BOOT_HANDOFF_VERSION,
        boot_volume: Default::default(), boot_slot: Default::default(), launch: Default::default(),
        efi_runtime: 0, device_tree, photo_pause_s: 0, link_present: 0, link_words: [0; abi::LINK_WORDS_MAX],
        boot_flags: 0, live_volume: 0, live_volume_len: 0, random_source: 0, random_seed: [0; 32],
        extra_programs: [absent; abi::BOOT_IMAGES - abi::BOOT_PREFIX_IMAGES],
        screen_modes: [0; abi::SCREEN_MODES_MAX], screen_mode_count: 0, screen_asked: 0, screen_choice: 0,
    }
}
