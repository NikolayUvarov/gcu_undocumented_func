#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../kernel/src/screen.rs"] mod screen;
mod cpu { pub unsafe fn write_back(_: usize, _: usize) {} }
mod mmu { pub unsafe fn reach_device(_: usize, _: usize) -> bool { panic!("early framebuffer must not change mappings") } }

use abi::*;
use core::mem::{align_of, offset_of, size_of};

// Independent ABI 10 wire record: never replace its fixed array size with the current image count.
#[repr(C)]
struct Abi10BootInfo {
    fb_ptr: *mut u32, width: usize, height: usize, stride: usize, programs: [ProgramImage; 36],
    heap_ptr: *mut u8, heap_len: usize, ap_trampoline: usize, cpu_count: usize, apic_ids: [u32; 8],
    memory_map: *const StatPhys, memory_map_len: usize, pixel_format: u32, pixel_masks: [u32; 3],
    acpi_rsdp: u64, cpu_features: u64, abi_version: u32, boot_volume: BootVolume, boot_slot: BootSlot,
    launch: LaunchRecord, efi_runtime: u64, device_tree: u64, photo_pause_s: u32,
}

#[test]
fn abi10_prefix_offsets_survive_additional_images() {
    assert_eq!(size_of::<usize>(), 8, "supported boot ABIs are 64-bit");
    assert_eq!(BOOT_PREFIX_IMAGES, 36);
    assert_eq!(offset_of!(Abi10BootInfo, abi_version), 720);
    macro_rules! same { ($($field:ident),+ $(,)?) => { $(assert_eq!(offset_of!(BootInfo, $field), offset_of!(Abi10BootInfo, $field), stringify!($field));)+ }; }
    same!(fb_ptr, width, height, stride, programs, heap_ptr, heap_len, ap_trampoline, cpu_count, apic_ids,
        memory_map, memory_map_len, pixel_format, pixel_masks, acpi_rsdp, cpu_features, abi_version,
        boot_volume, boot_slot, launch, efi_runtime, device_tree, photo_pause_s);
    assert_eq!(offset_of!(BootInfo, extra_programs), size_of::<Abi10BootInfo>());
    // ABI 13: the link's words follow the images (800-KRN-0128).
    assert_eq!(offset_of!(BootInfo, link_present), size_of::<Abi10BootInfo>() + (BOOT_IMAGES - 36) * size_of::<ProgramImage>());
    // Handoff 36: the live volume's address and length after boot_flags (352-KRN-0268); handoff 43: the loader's seed
    // last, its sources and its 32 bytes (100000-KRN-0279).
    assert_eq!(offset_of!(BootInfo, random_source), offset_of!(BootInfo, live_volume_len) + size_of::<u64>());
    // Handoff 46: the first screen's modes after the seed, the choice last (100004-KRN-0324).
    assert_eq!(offset_of!(BootInfo, screen_modes), offset_of!(BootInfo, random_seed) + 32);
    assert_eq!(size_of::<BootInfo>(), (offset_of!(BootInfo, screen_choice) + 4).next_multiple_of(8));
    assert!(size_of::<BootInfo>() <= 4096, "the scheduler grants one page for task boot information");
}

#[test]
fn version_read_needs_only_the_old_record() {
    let mut old: Abi10BootInfo = unsafe { core::mem::zeroed() };
    old.abi_version = 10;
    old.heap_ptr = usize::MAX as *mut u8;
    old.memory_map = usize::MAX as *const StatPhys;
    old.acpi_rsdp = u64::MAX;
    assert_eq!(unsafe { BootInfo::read_abi_version(core::ptr::addr_of!(old).cast()) }, Some(10));
    let mut current: BootInfo = unsafe { core::mem::zeroed() };
    current.abi_version = ABI_VERSION;
    assert_eq!(unsafe { BootInfo::read_abi_version(&current) }, Some(ABI_VERSION));
    assert_eq!(unsafe { BootInfo::read_abi_version(core::ptr::null()) }, None);
    assert_eq!(unsafe { BootInfo::read_abi_version(1usize as *const BootInfo) }, None);
}

// 351-KRN-0166: the loader's handoff apart from the system calls, one version with no range (000-KRN-0175). Handoff 25
// adds two images, bt_hci (700-KRN-0176) and nnd (262-KRN-0178), which move every field after extra_programs; handoff 28
// adds storefs after keystore (311-KRN-0190), handoff 29 timed after netpolicy (111-KRN-0206), handoff 33 httpd after tls
// (110-NET-0070).
#[test]
fn the_handoff_takes_only_its_own_loader() {
    // Handoff 57 gave AArch64 cpu_count its upper-bound meaning without changing the layout (100005-KRN-0420). Handoff 63
    // came at ABI 59 (100006-KRN-0417: `i2c_hid`), above 61 and 62, which the POCO C40's bench branches wrote, and
    // handoff 65 at ABI 60 (205-KRN-0477: `sunxi_ve`), above the 64 of the engine's bench images.
    assert_eq!(BOOT_HANDOFF_VERSION, 65);
    // A handoff is numbered above every ABI when it changes; an ABI change alone leaves it (ABI 26, 750-KRN-0192; ABI 29,
    // 100000-KRN-0222). It stays above every ABI a loader wrote in its place before the handoff existed (ABI 18 and older,
    // 351-KRN-0166). Handoffs 33, 34 and 35 came at ABI 32 (110-NET-0070, 112-NET-0072, 000-KRN-0235), as handoff 30 at ABI 29 (100000-KRN-0221), and ABIs 33 (801-KRN-0246), 34 (000-KRN-0217) and 35 (801-KRN-0261) left it. Handoff 36 came at ABI 35, with ABI 36
    // (352-KRN-0268: BootInfo's live volume), handoff 38 at ABI 37 (213-KRN-0270: `display`), handoff 41 at ABI 40
    // (100004-KRN-0299: `sunxi_mmc`), handoff 42 at ABI 41 (100004-KRN-0306: `bcm_fmac`), handoff 43 at
    // ABI 42 (100000-KRN-0279: the seed), handoff 44 at ABI 43 (100004-KRN-0305: `sun8i_emac`), handoff 45 at ABI 43 (100004-KRN-0315: `sunxi_display` and `sunxi_ir`), handoff 46 at ABI 44 (100004-KRN-0324: the first screen's modes), which ABI 45 (213-KRN-0329) left, handoff 47 at ABI 46 (205-KRN-0352: `a733_gmac`) handoff 48 at ABI 46 (100005-KRN-0361: `spmi_pmic` and `pmic_keys`) handoff 49 at ABI 46 (100004-KRN-0366: `sunxi_i2c` and `axp_pmic`) handoff 50 at ABI 46 (100004-KRN-0368: `sunxi_spi` and `spi_nor`) handoff 51 at ABI 46 (100005-KRN-0361: `nvt_ts`, first written as 49) handoff 52 (104000-KRN-0359: `unred`, first written as 49), handoff 53 at ABI 49 (100004-KRN-0371: `sunxi_ths`, first written as 51), handoff 54 at ABI 49 (950-KRN-0425: `msgd`), handoff 55 at ABI 49 (178-KRN-0341 part B: `a733_npu`, first written as 53) and handoff 56 at ABI 49 (205-KRN-0400: `aic8800`, first written as 52): the next change of the handoff takes a number above ABI_VERSION.
    assert!(BOOT_HANDOFF_VERSION > 18, "a handoff is above every ABI an older loader wrote in its place");
    // Handoff 47 adds a733_gmac while the syscall ABI remains 46 (205-KRN-0352); handoff 48 spmi_pmic and pmic_keys (100005-KRN-0361); handoff 49 sunxi_i2c and axp_pmic (100004-KRN-0366); handoff 50 sunxi_spi and spi_nor (100004-KRN-0368); handoff 51 nvt_ts (100005-KRN-0361); handoff 52 unred (104000-KRN-0359); handoff 53 sunxi_ths (100004-KRN-0371); handoff 54 msgd (950-KRN-0425); handoff 55 a733_npu (178-KRN-0341 part B); handoff 56 aic8800 (205-KRN-0400); handoff 63 i2c_hid (100006-KRN-0417); handoff 65 sunxi_ve (205-KRN-0477).
    const ABI_AT_THE_HANDOFF: u32 = 60;
    assert!(BOOT_HANDOFF_VERSION > ABI_AT_THE_HANDOFF && ABI_VERSION >= ABI_AT_THE_HANDOFF, "a handoff that changed was numbered above every ABI then");
    assert_eq!(BOOT_IMAGES, 73, "a change of the boot images is a change of the handoff");
    assert_eq!(size_of::<BootInfo>(), 1720, "a change of BootInfo is a change of the handoff");
    // httpd serves through tls and parse, so it starts after both (110-NET-0070); it comes after effector, as the
    // gateway's lists of services hold the first 48 units alone (requests-EFF.md).
    let at = BOOT_SERVICES.iter().position(|&name| name == "httpd").unwrap();
    assert_eq!((BOOT_SERVICES[at - 1], BOOT_SERVICES[at + 1], BOOT_FILES[at]), ("effector", "sshd", "httpd.elf"));
    // sshd, the SSH server (112-NET-0072), after it, for the same lists; then clipboard, last before the shell, which
    // gets its client (000-KRN-0235).
    let at = BOOT_SERVICES.iter().position(|&name| name == "sshd").unwrap();
    assert_eq!((BOOT_SERVICES[at + 1], BOOT_FILES[at]), ("clipboard", "sshd.elf"));
    let at = BOOT_SERVICES.iter().position(|&name| name == "clipboard").unwrap();
    assert_eq!((BOOT_SERVICES[at + 1], BOOT_FILES[at]), ("display", "clipboard.elf"));
    // display, the Radeon's display engine (213-KRN-0270): it needs no other service. Then sunxi_mmc, the Allwinner SD
    // slot's driver, last before the shell, so that no index the gateway's lists hold moves; init starts it right after
    // nvme, before vfs_server, which mounts its card (100004-KRN-0299).
    let shown = BOOT_SERVICES.iter().position(|&name| name == "display").unwrap();
    assert_eq!((BOOT_SERVICES[shown + 1], BOOT_FILES[shown]), ("sunxi_mmc", "display.elf"));
    let card = BOOT_SERVICES.iter().position(|&name| name == "sunxi_mmc").unwrap();
    assert_eq!((BOOT_SERVICES[card + 1], BOOT_FILES[card]), ("bcm_fmac", "sunxi_mmc.elf"));
    // bcm_fmac, the H5's Wi-Fi on mmc1's SDIO, last before the shell; it reads its firmware through vfs_server, long
    // before it in the order (100004-KRN-0306).
    let radio = BOOT_SERVICES.iter().position(|&name| name == "bcm_fmac").unwrap();
    assert_eq!((BOOT_SERVICES[radio + 1], BOOT_FILES[radio]), ("sun8i_emac", "bcm_fmac.elf"));
    // sun8i_emac, the Zero 3's Ethernet, last before the shell; init starts it after rtl8168, before netstack, which
    // takes it as a wired card (100004-KRN-0305).
    let wired = BOOT_SERVICES.iter().position(|&name| name == "sun8i_emac").unwrap();
    assert_eq!((BOOT_SERVICES[wired + 1], BOOT_FILES[wired]), ("a733_gmac", "sun8i_emac.elf"));
    let a733 = BOOT_SERVICES.iter().position(|&name| name == "a733_gmac").unwrap();
    assert_eq!((BOOT_SERVICES[a733 + 1], BOOT_FILES[a733]), ("sunxi_display", "a733_gmac.elf"));
    // sunxi_display and sunxi_ir, the boards' display engines and the H5's IR receiver, last before the shell: both start
    // after vfs_server, whose data/input/ scope sunxi_ir reads, and after the compositor (100004-KRN-0315).
    let display = BOOT_SERVICES.iter().position(|&name| name == "sunxi_display").unwrap();
    assert_eq!(BOOT_SERVICES[display + 1], "sunxi_ir");
    assert_eq!((BOOT_FILES[display], BOOT_FILES[display + 1]), ("sunxi_display.elf", "sunxi_ir.elf"));
    // sunxi_i2c and axp_pmic, the boards' I2C bus service and the Zero 3's PMIC on it, after sunxi_ir: the PMIC starts
    // after the bus whose client it holds (100004-KRN-0366).
    assert_eq!((BOOT_SERVICES[display + 2], BOOT_SERVICES[display + 3]), ("sunxi_i2c", "axp_pmic"));
    assert_eq!((BOOT_FILES[display + 2], BOOT_FILES[display + 3]), ("sunxi_i2c.elf", "axp_pmic.elf"));
    // sunxi_spi and spi_nor, the boards' SPI bus service and the Zero 3's NOR flash, after them (100004-KRN-0368).
    assert_eq!((BOOT_SERVICES[display + 4], BOOT_SERVICES[display + 5]), ("sunxi_spi", "spi_nor"));
    assert_eq!((BOOT_FILES[display + 4], BOOT_FILES[display + 5]), ("sunxi_spi.elf", "spi_nor.elf"));
    // sunxi_ths, the boards' thermal sensors, after them (100004-KRN-0371).
    assert_eq!((BOOT_SERVICES[display + 6], BOOT_FILES[display + 6]), ("sunxi_ths", "sunxi_ths.elf"));
    // spmi_pmic and pmic_keys, the POCO C40's PMIC arbiter's service and its keys, after them and last before the
    // shell: the keys start after the service whose client they hold, and after the compositor (100005-KRN-0361).
    assert_eq!((BOOT_SERVICES[display + 7], BOOT_SERVICES[display + 8]), ("spmi_pmic", "pmic_keys"));
    assert_eq!((BOOT_FILES[display + 7], BOOT_FILES[display + 8]), ("spmi_pmic.elf", "pmic_keys.elf"));
    // nvt_ts, the POCO C40's touch panel, last before the shell: after the compositor, whose pointer it moves, and after
    // vfs_server, which reads it its firmware (100005-KRN-0361).
    assert_eq!((BOOT_SERVICES[display + 9], BOOT_SERVICES[display + 10], BOOT_FILES[display + 9]), ("nvt_ts", "unred", "nvt_ts.elf"));
    // unred, the proxy of the proxy-only mode, after nvt_ts (104000-KRN-0359); then msgd, the micro-messenger server,
    // after unred (950-KRN-0425).
    assert_eq!((BOOT_SERVICES[display + 11], BOOT_FILES[display + 10]), ("msgd", "unred.elf"));
    assert_eq!(BOOT_FILES[display + 11], "msgd.elf");
    // a733_npu, the A733's NPU service, after msgd (178-KRN-0341 part B, handoff 55); then aic8800, the A733's Wi-Fi on
    // SDC1 (205-DRV-0141, 205-KRN-0400, handoff 56), i2c_hid, UN-F9B's touch screen, after the compositor, whose pointer
    // it moves (100006-KRN-0417), and sunxi_ve, the A733's video engine, last before the shell (205-KRN-0477).
    assert_eq!((BOOT_SERVICES[display + 12], BOOT_SERVICES[display + 13], BOOT_FILES[display + 12]), ("a733_npu", "aic8800", "a733_npu.elf"));
    assert_eq!((BOOT_SERVICES[display + 14], BOOT_FILES[display + 13]), ("i2c_hid", "aic8800.elf"));
    assert_eq!((BOOT_SERVICES[display + 15], BOOT_FILES[display + 14]), ("sunxi_ve", "i2c_hid.elf"));
    assert_eq!((BOOT_SERVICES[display + 16], BOOT_FILES[display + 15]), ("shell", "sunxi_ve.elf"));
    assert!(radio > BOOT_SERVICES.iter().position(|&name| name == "vfs_server").unwrap());
    assert!(BOOT_SERVICES.iter().position(|&name| name == "effector").unwrap() < 48, "the gateway's lists hold the effector session");
    assert!(at > BOOT_SERVICES.iter().position(|&name| name == "parse").unwrap() && at > BOOT_SERVICES.iter().position(|&name| name == "netpolicy").unwrap());
    // uart_serial serves the link's line on a board's UART, so it starts before link (100000-KRN-0221).
    let at = BOOT_SERVICES.iter().position(|&name| name == "uart_serial").unwrap();
    assert_eq!((BOOT_SERVICES[at - 1], BOOT_SERVICES[at + 1], BOOT_FILES[at]), ("usb_serial", "link", "uart_serial.elf"));
    let at = BOOT_SERVICES.iter().position(|&name| name == "storefs").unwrap();
    assert_eq!((BOOT_SERVICES[at - 1], BOOT_FILES[at]), ("keystore", "storefs.elf"));
    // timed takes its grant from netpolicy, so it starts after it (111-KRN-0206).
    let at = BOOT_SERVICES.iter().position(|&name| name == "timed").unwrap();
    assert_eq!((BOOT_SERVICES[at - 1], BOOT_FILES[at]), ("netpolicy", "timed.elf"));
    let at = BOOT_SERVICES.iter().position(|&name| name == "rtw88_wifi").unwrap();
    assert_eq!((BOOT_SERVICES[at - 1], BOOT_FILES[at]), ("rtw89_wifi", "rtw88_wifi.elf"));
    assert!(at < BOOT_SERVICES.iter().position(|&name| name == "wlan").unwrap(), "init starts the radio before wlan");
    // bt_hci holds usb_host's client and reads its patch through vfs_server, so it starts after both (700-KRN-0176).
    let bt = BOOT_SERVICES.iter().position(|&name| name == "bt_hci").unwrap();
    assert_eq!((BOOT_SERVICES[bt - 1], BOOT_FILES[bt]), ("rtw88_wifi", "bt_hci.elf"));
    assert!(bt > BOOT_SERVICES.iter().position(|&name| name == "usb_host").unwrap() && bt > BOOT_SERVICES.iter().position(|&name| name == "vfs_server").unwrap());
    // nnd needs vfs_server and logd only, and starts before the shell, which holds its client (262-KRN-0178).
    let nnd = BOOT_SERVICES.iter().position(|&name| name == "nnd").unwrap();
    assert_eq!((BOOT_SERVICES[nnd - 1], BOOT_FILES[nnd]), ("sysmon", "nnd.elf"));
    assert!(nnd > BOOT_SERVICES.iter().position(|&name| name == "vfs_server").unwrap() && nnd < BOOT_SERVICES.iter().position(|&name| name == "shell").unwrap());
}

// 173-KRN-0036: boot_flags follows the link's words; since handoff 36 the live volume's two fields follow it (352-KRN-0268).
#[test]
fn boot_flags_follows_the_links_words() {
    assert_eq!(offset_of!(BootInfo, boot_flags), offset_of!(BootInfo, link_words) + LINK_WORDS_MAX);
    assert_eq!(offset_of!(BootInfo, live_volume), (offset_of!(BootInfo, boot_flags) + size_of::<u32>()).next_multiple_of(align_of::<u64>()));
}

// 351-KRN-0167: a kernel that refuses the handoff reads the trial and the ACPI root from ABI 10's record alone.
#[test]
fn a_refused_handoff_reads_the_trial_and_the_acpi_root_from_abi_10s_record() {
    let mut old: Abi10BootInfo = unsafe { core::mem::zeroed() };
    old.abi_version = 10;
    old.acpi_rsdp = 0x1234_5000;
    old.boot_slot.trial = 1;
    assert_eq!(unsafe { BootInfo::read_refused(core::ptr::addr_of!(old).cast()) }, (true, 0x1234_5000));
    old.boot_slot.trial = 0;
    assert_eq!(unsafe { BootInfo::read_refused(core::ptr::addr_of!(old).cast()) }, (false, 0x1234_5000));
}

#[test]
fn image_access_covers_both_arrays_in_order_and_rejects_out_of_range() {
    let mut info: BootInfo = unsafe { core::mem::zeroed() };
    info.programs = core::array::from_fn(|i| ProgramImage { data: (i + 1) as *const u8, len: i + 10 });
    info.extra_programs = core::array::from_fn(|i| ProgramImage { data: (BOOT_PREFIX_IMAGES + i + 1) as *const u8, len: BOOT_PREFIX_IMAGES + i + 10 });
    assert_eq!(info.images().count(), BOOT_IMAGES);
    for (i, image) in info.images().enumerate() {
        assert_eq!((image.data as usize, image.len), (i + 1, i + 10));
        let indexed = info.image(i).unwrap();
        assert_eq!((indexed.data, indexed.len), (image.data, image.len));
    }
    assert!(info.image(BOOT_IMAGES).is_none());
    assert!(info.image(usize::MAX).is_none());
}

#[test]
fn rejected_early_framebuffer_never_requests_a_kernel_mapping() {
    let mut old: Abi10BootInfo = unsafe { core::mem::zeroed() };
    old.width = 640; old.height = 480; old.stride = 640; old.pixel_format = PIXEL_BGR;
    old.fb_ptr = (1u64 << 32) as *mut u32;
    unsafe { screen::init_early(core::ptr::addr_of!(old).cast()); }
    assert!(!screen::showing());
}
