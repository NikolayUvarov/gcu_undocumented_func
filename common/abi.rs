#![allow(dead_code)]
// Single kernel ABI: included by the kernel, bootloader and libmind (do not copy).

// The UEFI bootloader passes the kernel only system service images; the loader service reads applications from disk.
// The kernel starts only image 0 (`init`); init decides which of the others to start and what each one receives.
pub const BOOT_IMAGES: usize = 73;
// ABI 10's image array stays in the fixed prefix; later images are appended after all ABI 10 fields.
pub const BOOT_PREFIX_IMAGES: usize = 36;
pub const BOOT_SERVICES: [&str; BOOT_IMAGES] = ["init", "logd", "rtc", "ps2_kbd", "virtio_input", "compositor", "ata", "ahci", "usb_host", "usb_storage", "usb_hid", "virtio_blk", "nvme", "ramdisk", "vfs_server", "usb_serial", "uart_serial", "link", "blockstore", "gpio", "battery", "loader", "audio_gw", "tts", "video_gw", "virtio_net", "rtl8168", "rtw89_wifi", "rtw88_wifi", "bt_hci", "bcm_wifi", "tpm", "keystore", "storefs", "wlansim", "wlan", "netstack", "netpolicy", "timed", "parse", "tls", "ssh", "windows", "sysmon", "nnd", "updater", "effector_gw", "effector", "httpd", "sshd", "clipboard", "display", "sunxi_mmc", "bcm_fmac", "sun8i_emac", "a733_gmac", "sunxi_display", "sunxi_ir", "sunxi_i2c", "axp_pmic", "sunxi_spi", "spi_nor", "sunxi_ths", "spmi_pmic", "pmic_keys", "nvt_ts", "unred", "msgd", "a733_npu", "aic8800", "i2c_hid", "sunxi_ve", "shell"];
pub const BOOT_FILES: [&str; BOOT_IMAGES] = ["init.elf", "logd.elf", "rtc.elf", "ps2_kbd.elf", "virtio_input.elf", "compositor.elf", "ata.elf", "ahci.elf", "usb_host.elf", "usb_storage.elf", "usb_hid.elf", "virtio_blk.elf", "nvme.elf", "ramdisk.elf", "vfs_server.elf", "usb_serial.elf", "uart_serial.elf", "link.elf", "blockstore.elf", "gpio.elf", "battery.elf", "loader.elf", "audio_gw.elf", "tts.elf", "video_gw.elf", "virtio_net.elf", "rtl8168.elf", "rtw89_wifi.elf", "rtw88_wifi.elf", "bt_hci.elf", "bcm_wifi.elf", "tpm.elf", "keystore.elf", "storefs.elf", "wlansim.elf", "wlan.elf", "netstack.elf", "netpolicy.elf", "timed.elf", "parse.elf", "tls.elf", "ssh.elf", "windows.elf", "sysmon.elf", "nnd.elf", "updater.elf", "effector_gw.elf", "effector.elf", "httpd.elf", "sshd.elf", "clipboard.elf", "display.elf", "sunxi_mmc.elf", "bcm_fmac.elf", "sun8i_emac.elf", "a733_gmac.elf", "sunxi_display.elf", "sunxi_ir.elf", "sunxi_i2c.elf", "axp_pmic.elf", "sunxi_spi.elf", "spi_nor.elf", "sunxi_ths.elf", "spmi_pmic.elf", "pmic_keys.elf", "nvt_ts.elf", "unred.elf", "msgd.elf", "a733_npu.elf", "aic8800.elf", "i2c_hid.elf", "sunxi_ve.elf", "shell.elf"];
// Further instances of a boot image, one per device (issue 105): `<image>#<n>` runs image `<image>` for its n-th device.
// init starts each right after the image's first instance; netstack holds the network card drivers in slots 2 and 3.
// sunxi_mmc#1: the H5's eMMC, always read-only, in no list of the system's disks (100004-KRN-0379).
pub const SERVICE_INSTANCES: [&str; 11] = ["virtio_net#1", "ramdisk#1", "virtio_blk#1", "virtio_blk#2", "rtl8168#1", "ramdisk#2", "nvme#1", "sunxi_mmc#1", "sunxi_i2c#1", "battery#1", "sunxi_i2c#2"]; // sunxi_i2c#1: the A733's S_TWI0, its PMIC read only (205-KRN-0389); sunxi_i2c#2: its TWI7, the audio codec's registers (205-KRN-0399); ramdisk#1: the block store's disk without one of its own (300-KRN-0001); virtio_blk#1, #2: the second and third VirtIO disks (300-KRN-0025, 251-KRN-0031: boot, models and store on aarch64); rtl8168#1: the DEXP's second wired port (211-KRN-0187); ramdisk#2: the boot volume in memory, on a live boot (352-KRN-0268); nvme#1: the second NVMe controller, read-only (213-KRN-0282, for 213-DRV-0060)
// The largest task or endpoint quota SPAWN can delegate (16 bits): the root quota init holds (issue 171).
pub const QUOTA_MAX: usize = 0xFFFF;
pub const NAME_MAX: usize = 16; // task name in ps and in spawn requests

#[derive(Clone, Copy)] #[repr(C)] pub struct ProgramImage { pub data: *const u8, pub len: usize }
// Framebuffer: `stride` pixels per line, 4 bytes per pixel, in `pixel_format`. Screens of tasks always hold 0x00RRGGBB
// (PIXEL_BGR in memory); the compositor converts to the framebuffer's format.
pub const PIXEL_RGB: u32 = 0; pub const PIXEL_BGR: u32 = 1; pub const PIXEL_BITMASK: u32 = 2; // pixel_masks = red, green, blue
pub const fn pixel_to_device(pixel: u32, format: u32, masks: [u32; 3]) -> u32 {
    let (r, g, b) = ((pixel >> 16) & 0xFF, (pixel >> 8) & 0xFF, pixel & 0xFF);
    match format {
        PIXEL_RGB => r | g << 8 | b << 16,
        PIXEL_BITMASK => channel(r, masks[0]) | channel(g, masks[1]) | channel(b, masks[2]),
        _ => pixel & 0x00FF_FFFF,
    }
}
// An 8-bit channel value scaled to the width of `mask` and placed at its position.
const fn channel(value: u32, mask: u32) -> u32 {
    if mask == 0 { return 0; }
    let (shift, width) = (mask.trailing_zeros(), mask.count_ones());
    let scaled = if width >= 8 { value << (width - 8) } else { value >> (8 - width) };
    (scaled << shift) & mask
}
// The system-call ABI's version (MC-11.1, issue 172): 2 since 64-bit handles, 3 since senders wait in order without
// ERR_BUSY (000-KRN-0010), 4 since BootInfo names the boot volume and the slot (211-KRN-0012, 351-KRN-0014) and
// BOOT_CONFIRM ends a trial, 5 since SLOT_SHELL and SLOT_CLIPBOARD moved SLOT_DYNAMIC to 32 (211-KRN-0058) and bcm_wifi is a 33rd boot image
// (550-KRN-0059), 6 since setting a badge needs CAP_BADGE (000-KRN-0073), 10 since SLOT_WIFI moved SLOT_DYNAMIC to 34 and
// the Wi-Fi station wlan and its stand-in radio wlansim are boot images, tpm and keystore before them (550-KRN-0097).
// ABI 11 adds the two Realtek boot images and a non-mastering MMIO grant (213-KRN-0114). ABI 12 adds the SSH service
// `ssh` after `tls` and moves SLOT_DYNAMIC to 36 for SLOT_SSH and SLOT_UPDATE (351-KRN-0115, 351-KRN-0116).
// ABI 13 adds the link to another machine: `usb_serial` and `link` right after `vfs_server` (800-KRN-0128).
// ABI 14 moves SLOT_DYNAMIC to 37 for SLOT_MODE, the shell's client of init that sets the machine's modes (750-KRN-0143).
// ABI 15 moves it to 38 for SLOT_COMMANDS, the shell's command endpoint made by init, so that link may hold a client (800-KRN-0148);
// it also adds KEY_PRINT_SCREEN (000-KRN-0149) and an absolute pointer event's horizontal wheel steps (211-KRN-0150).
// ABI 16 adds the Effector agent's two boot images, `effector_gw` and `effector`, which run only in a mode (750-KRN-0119).
// ABI 17: CAP_REVOKE leaves a borrower one zeroed page of its own at each page it mapped from the lease, so a late access
// reads zeros and writes there instead of faulting (000-KRN-0152). ABI 18 adds workers: WORKER_START, SPAWN_WORKERS and
// the info page's WORKER_OFFSET (262-KRN-0163). ABI 19: memory is mapped in 2 MiB and 1 GiB pages where both its
// addresses allow, and ALLOC's arg2 takes ALLOC_SMALL_PAGES (262-KRN-0161). ABI 20 moves SLOT_DYNAMIC to 39 for SLOT_APPS,
// the Effector gateway's writable scope of data/apps/ (750-KRN-0169), and CAP_REVOKE walks in steps, refusing a copy,
// mint or transfer under its root with ERR_REVOKING meanwhile, a copy past DERIVE_DEPTH_MAX refused (000-KRN-0104).
// ABI 21 adds the boot image `rtw88_wifi`, the RTL8821CE's driver, after `rtw89_wifi`, so that init starts it before
// `wlan` (550-KRN-0172, for 550-DRV-0042). ABI 22 moves SLOT_DYNAMIC to 40 for SLOT_OWN, a program's own data
// directory (000-KRN-0170). ABI 24 moves it to 41 for SLOT_SECRETS, a program's client of its own secrets
// (000-KRN-0182); 23 is never used, as a build of fast-test carried it with another layout. ABI 25 gives a task the CPUs
// online at its start in BootInfo.cpu_count (0 before), and moves SLOT_DYNAMIC to 42 for SLOT_NN, the shell's client of the model service `nnd`, a boot image after `sysmon` (262-KRN-0178), and adds the USB
// Bluetooth controller's driver `bt_hci` after `rtw88_wifi` (700-KRN-0176). ABI 26: COMPOSITOR_PULL returns in arg2 the
// PID of the task whose screen is in front (750-KRN-0192). ABI 27 moves SLOT_DYNAMIC to 43 for SLOT_STOREFS, the shell's
// client of `storefs`, a boot image after `keystore`, and lets a spawn carry SPAWN_GRANTS_MAX grants, one for each fixed
// slot (32 before), as the shell's are 33 where `wlan` runs (311-KRN-0190). ABI 28: devices outside PCI are platform
// nodes (100000-KRN-0171): PLATFORM_NODES lists them, PLATFORM_MMIO takes a node's index and one of its register ranges,
// PLATFORM_NODE_IRQ one of its lines; the fixed indices PLATFORM_UART, _RTC, _PINS_* and _TPM are gone, and aarch64's
// PLATFORM_IRQ takes no line. ABI 29: PLATFORM_CONSOLE gives the kernel's console as a byte channel (CAP_KIND_CONSOLE,
// written with TEXT_WRITE, read as the holder's text input) where its node cannot be lent by its page (100000-KRN-0222).
// ABI 30 moves SLOT_DYNAMIC to 44 for SLOT_RECOVER, the shell's client of the block store that may recover the volume
// key, and adds REQUEST_RECOVER for a copy of it (308-KRN-0204). ABI 31 moves it to 45 for SLOT_PASSPHRASE, the shell's
// client of keystore that types the owner's passphrase (308-KRN-0205). ABI 32 gives vfs_server windows of a partitioned
// disk's partitions in SLOT_VFS_PARTS_FIRST.. in place of the whole disk (307-KRN-0229). ABI 33 moves SLOT_DYNAMIC to 46
// for SLOT_EFFECTOR, the shell's client of the Effector gateway badged as its owner (801-KRN-0246). ABI 34: the kernel
// sets BOOT_WATCHDOG_RESTARTED in the tasks' BootInfo.boot_flags when the platform's watchdog restarted the last run (000-KRN-0217).
// ABI 35: it sets BOOT_LAST_RUN_FAULTED when the last run of the same slot ended in a fault of its own, recorded in a
// firmware variable (801-KRN-0261). ABI 36: PLATFORM_BOOT_VOLUME gives the boot volume the loader read into memory, and
// `ramdisk#2` serves it, read-only (352-KRN-0268). ABI 37 moves SLOT_DYNAMIC to 47 for SLOT_INSTALL, the shell's client of the
// installer on a live boot (352-KRN-0269). ABI 38 adds STAT_KERNEL_LINES, the kernel's lines for the system log (000-KRN-0286).
// ABI 39 moves SLOT_DYNAMIC to 48 for SLOT_UPDATE_READ, the updater's client that may only read, which a launcher may fill
// for REQUEST_UPDATE_READ (100003-KRN-0291).
// ABI 40: IMAGE_MAX, 512 MiB, the span of a program's loaded segments the kernel takes and the file the loader reads (8 MiB
// and 4 MiB before); a task's stack, screen, information, exit and heap windows lie above its image's (262-KRN-0292).
// ABI 41 adds PLATFORM_MMIO_WITH_SHARERS: a node's pages lent whole, once, with the other nodes' registers in them, for
// one USB block's EHCI, OHCI and PHY (100004-KRN-0303).
// ABI 42 adds SYSCALL_RANDOM and FEATURE_SEEDED: 32 bytes of the kernel's generator, seeded from the loader's seed, for
// a CPU without RDRAND or RNDR (100000-KRN-0279).
// ABI 43 adds PLATFORM_DEVICE_TREE and SYSCALL_NODE_UPDATE: the tree's properties and the clocks, resets and pins of nodes
// no driver holds, for init (100004-KRN-0305).
// ABI 44 adds PLATFORM_SCREEN_DMA: the boot screen the kernel made in a region of its own where the firmware gave none
// and a display engine it knows is there (the Zero 3's HDMI), as a DMA region for the engine's driver (100004-KRN-0321);
// and KEY_VOLUME_UP, KEY_VOLUME_DOWN and KEY_MUTE, for a remote's and a keyboard's volume keys (100004-KRN-0322).
// ABI 45 adds BOOT_LAST_END_HARDWARE: the chipset recorded a fault's or a watchdog's end of the last run (213-KRN-0329).
// ABI 46: WORKER_START lets a program have two live workers on one online CPU, as on two, so that one can wait while the
// other works (801-KRN-0333: the Effector agent's stop notice and its heartbeat).
// ABI 47: PLATFORM_CONSOLE takes an index, 1 UART1 (the H5's; the A733's, 205-KRN-0390) as a second console channel the kernel opens and drives, and
// CONSOLE_RATE sets its rate and reads its counts; CAP_INFO's arg2 is a console channel's index (100004-KRN-0378: the
// AP6212A's Bluetooth); and KEY_MENU, a device's menu key (100005-KRN-0382).
// ABI 48: a task that ends has its own memory revoked as CAP_REVOKE would: every capability to it goes from every task,
// and every mapping of it elsewhere becomes the borrower's own zeroed pages (205-KRN-0396).
// ABI 49 moves SLOT_DYNAMIC to 49 for SLOT_BENCH, the shell's client of the Effector gateway badged BADGE_BENCH, which a
// launcher may fill (100005-KRN-0415).
// ABI 50: the ELF loader accepts one PT_TLS segment (alignment a power of two up to a page), places TlsTemplate at
// TLS_OFFSET in the task's info page, and saves/restores the user thread pointer (FS.base on x86_64, TPIDR_EL0 on
// aarch64), read or set by SYSCALL_THREAD_POINTER (650-KRN-0354).
// ABI 51: threads sharing a task's address space, capability table and quotas (SYSCALL_THREAD_START, SYSCALL_THREAD_EXIT,
// THREADS_MAX), with per-thread mailboxes above USER_MAILBOX, cross-CPU TLB shootdown across threads, whole-task fault
// termination, and futex wait/wake on a 32-bit word (SYSCALL_FUTEX_WAIT, SYSCALL_FUTEX_WAKE, WAIT_FUTEX; 650-KRN-0355).
// ABI 52: HEAP_MAX_BLOCKS raised to 4096 (mapping table charged to the task's quota), MEM_MAP_PRIVATE (1) for private
// copy-on-write mappings of CAP_KIND_MEMORY, and SYSCALL_MEM_PROTECT (73, PROT_*) under W^X (264-KRN-0357).
// ABI 53: ELF segments backed by non-contiguous frame runs/pages, read-only segments shared across live instances by
// content SHA-256 hash (charged to the first live holder and transferred on exit, counted once in StatMemory.images), and .mind_request carried
// in an ELF64 PT_NOTE program header (owner "MIND\0", type 1, 16-byte MINDREQ1 descriptor; 262-KRN-0356).
// ABI 54: SPAWN_CHARGED (32) in SPAWN charges the child's image, stack, kernel structures, private memory tree and CPU
// budget use to a live descendant task named by PID in msg[1] >> 32, ending charged children with that task (264-KRN-0358).
// ABI 55: lazy zero pages, each mapped and charged at its first touch: a writable segment's bytes past its file data, from
// LAZY_BSS_MIN on, and ALLOC_LAZY's ranges; MEM_DISCARD (74) drops their frames; a touch nothing can pay for ends the
// task with EXIT_MEMORY; a revoked private mapping's uncopied pages are such pages too (000-KRN-0431).
// ABI 56: SPAWN_RUNTIME (64) loads a second image, a runtime, at USER_RUNTIME and starts the task there with the program's
// place in RuntimeInfo at RUNTIME_OFFSET; SYSCALL_UD_ENTRY (75) sends the task's own #UD to an entry in that runtime,
// x86_64 only (000-KRN-0430).
// ABI 57: SPAWN's arg2 carries an image number, by which the spawner's children share read-only segments; the kernel
// hashes no program (000-KRN-0434).
// ABI 58 moves SLOT_DYNAMIC to 50 for SLOT_MICROPHONE, audio_gw's client that captures sound, which a launcher may fill
// (205-KRN-0429).
// ABI 59 adds PLATFORM_NODE and CAP_KIND_NODE, the registers of one node for NODE_UPDATE, which init keeps past READY for the
// services whose restart writes them (100004-KRN-0464).
// ABI 60 adds MEM_MAP_CACHED, a DMA region mapped cached where the bus is not coherent, and DMA_SYNC (76), by which its
// driver writes lines back or drops them (205-KRN-0476).
// ABI 61: INPUT_EVENT answers how many events the queue it went to still takes, and asks that alone with no event (000-KRN-0489).
// The kernel writes it into every task's BootInfo, and libmind refuses to run a program built for another one; the
// bootloader writes the handoff version below instead (351-KRN-0166). ABI 11 preserves ABI 10's prefix and checks its
// version before dereferencing the full record.
// This transition does not promise detection of ABI 9 or older layouts.
pub const ABI_VERSION: u32 = 61;
// The loader's handoff (351-KRN-0166): BootInfo's layout and meaning, and which boot image each index is, versioned apart
// from the system calls. The loader writes BOOT_HANDOFF_VERSION where ABI 10 put the ABI; the kernel takes that version
// alone, as no older one is read before the first release (AGENTS.md, section 3; 000-KRN-0175). A change to BootInfo or
// BOOT_FILES sets it to one number above every ABI_VERSION so far (MC-12.4). Handoff 25: two images, `bt_hci` after
// `rtw88_wifi` (700-KRN-0176) and `nnd` after `sysmon` (262-KRN-0178), renumber the images after them and move every
// field after extra_programs, so an older loader is refused by name. Handoff 28: `storefs` after `keystore`
// (311-KRN-0190) renumbers the images after it. Handoff 29: `timed`, the network time service, after `netpolicy`
// (111-KRN-0206), renumbers the images after it. Handoff 30: `uart_serial`, the link's line on a board's UART, after
// `usb_serial` (100000-KRN-0221), renumbers the images after it. Handoff 33: `httpd`, the release server, last
// before the shell (110-NET-0070, where the gateway's lists of 48 services still hold `effector`), adds an image. Handoff 34:
// `sshd`, the SSH server, after `httpd` (112-NET-0072), adds another. Handoff 35: `clipboard`, the system clipboard,
// after `sshd` and last before the shell (000-KRN-0235), adds another. Handoff 36: `live_volume` and `live_volume_len`
// after `boot_flags`, and VOLUME_ELTORITO (352-KRN-0268). Handoff 38: `display`, the Radeon's display engine, after
// `clipboard` and last before the shell (213-KRN-0270), adds an image. Handoff 41: `sunxi_mmc`, the Allwinner SD slot's
// driver, after `display` and last before the shell, started before vfs_server (100004-KRN-0299), adds another. Handoff 42:
// `bcm_fmac`, the H5's Wi-Fi on MMC1's SDIO, after `sunxi_mmc` and last before the shell (100004-KRN-0306), adds another.
// Handoff 43: `random_source` and `random_seed` last, the loader's seed for the kernel's generator (100000-KRN-0279).
// Handoff 44: `sun8i_emac`, the Zero 3's Ethernet, after `bcm_fmac` and last before the shell (100004-KRN-0305), adds an image.
// Every handoff keeps ABI 10's record in front (the screen, acpi_rsdp, abi_version, boot_slot), so that a kernel that
// refuses one still says why and, on a trial, restarts into the fallback (351-KRN-0167).
// Handoff 46: the first screen's modes, the one data/displays.txt asked for and what the loader did with it, after the
// seed (100004-KRN-0324).
// Handoff 45: `sunxi_display` and `sunxi_ir`, the boards' display engines and the H5's IR receiver, after `sun8i_emac`
// and last before the shell (100004-KRN-0315), add two images.
// Handoff 47 adds a733_gmac after sun8i_emac; older image lists are refused (205-KRN-0352).
// Handoff 48: `spmi_pmic` and `pmic_keys`, the POCO C40's PMIC arbiter's service and its keys, after `sunxi_ir` and last
// before the shell (100005-KRN-0361), add two images.
// Handoff 49: `sunxi_i2c` and `axp_pmic`, the Allwinner boards' I2C bus service and the Zero 3's PMIC on it, after
// `sunxi_ir` and before `spmi_pmic` (100004-KRN-0366), add two images.
// Handoff 50: `sunxi_spi` and `spi_nor`, the Allwinner boards' SPI bus service and the Zero 3's NOR flash read on it,
// after `axp_pmic` (100004-KRN-0368), add two images.
// Handoff 51: `nvt_ts`, the POCO C40's touch panel, after `pmic_keys` and last before the shell (100005-KRN-0361), adds
// an image (first written as 49; renumbered above 0366's and 0368's, which land first, by KRN's order of landing).
// Handoff 52: `unred`, the proxy of the proxy-only mode, after `nvt_ts` and last before the shell (104000-KRN-0359),
// adds an image (first written as 49; renumbered above 0366's, 0368's and 0361's, which landed first).
// Handoff 53: `sunxi_ths`, the Allwinner boards' thermal sensors, after `spi_nor` (100004-KRN-0371), adds one image
// (first written as 51; renumbered above 0361's and 0359's, which landed first).
// Handoff 54: `msgd`, the micro-messenger server, after `unred` and last before the shell (950-KRN-0425), adds one image.
// Handoff 55: `a733_npu`, the A733's NPU service, after `msgd` and last before the shell (178-KRN-0341 part B, for
// 178-DRV-0154), adds one image (first written as 53; renumbered above 0371's and 0425's, which landed first).
// Handoff 56: `aic8800`, the A733's Wi-Fi on SDC1, after `a733_npu` and last before the shell (205-DRV-0141,
// 205-KRN-0400), adds one image (first written as 52 on the A733 bench branch; renumbered above those landed since).
// Handoff 57: cpu_count is the AArch64 limit including the boot CPU. On x86 it counts the supplied APIC IDs (100005-KRN-0420).
// Handoff 63: `i2c_hid`, a HID-over-I2C touch screen on an Intel LPSS I2C function (UN-F9B's Goodix GDIX1002), after
// `aic8800` and last before the shell (100006-KRN-0417, for DRV's 100006-DRV-0159), adds an image (first written as 53). 61
// and 62 are the POCO C40's bench branches', so that no loader of theirs passes for this one.
// Handoff 65: `sunxi_ve`, the A733's video engine, after `i2c_hid` and last before the shell (205-KRN-0477, for
// 205-DRV-0186), adds one image. 64 is what the engine's bench images were numbered, without `i2c_hid`.
pub const BOOT_HANDOFF_VERSION: u32 = 65;
// BootInfo.boot_flags: BOOT_SAFE, a safe start asked at the bootloader (a key held), in which init ignores
// data/services.txt (173-KRN-0036).
pub const BOOT_SAFE: u32 = 1;
// Set by the kernel in the tasks' copy, never by the loader (ABI 34): the platform's watchdog restarted the last run, a
// freeze's evidence (000-KRN-0217).
pub const BOOT_WATCHDOG_RESTARTED: u32 = 2;
// Set by the kernel in the tasks' copy (ABI 35): the last run of this slot ended in a kernel panic, an exception in the
// kernel or an interrupt it has no handler for, which the kernel recorded as it stopped; a freeze's evidence (801-KRN-0261).
pub const BOOT_LAST_RUN_FAULTED: u32 = 4;
// Set by the kernel in the tasks' copy (ABI 45): the chipset recorded that the last run ended by a thermal trip, a CPU
// shutdown, a sync flood, a parity error or a watchdog (the AMD FCH's S5 reset status, 213-KRN-0329); the same evidence.
pub const BOOT_LAST_END_HARDWARE: u32 = 8;
#[derive(Clone, Copy)] #[repr(C)] pub struct BootInfo { pub fb_ptr: *mut u32, pub width: usize, pub height: usize, pub stride: usize, pub programs: [ProgramImage; BOOT_PREFIX_IMAGES], pub heap_ptr: *mut u8, pub heap_len: usize, pub ap_trampoline: usize, pub cpu_count: usize, pub apic_ids: [u32; 8], pub memory_map: *const StatPhys, pub memory_map_len: usize, pub pixel_format: u32, pub pixel_masks: [u32; 3], pub acpi_rsdp: u64, pub cpu_features: u64, pub abi_version: u32,
    pub boot_volume: BootVolume, pub boot_slot: BootSlot, pub launch: LaunchRecord, pub efi_runtime: u64, pub device_tree: u64, pub photo_pause_s: u32,
    pub extra_programs: [ProgramImage; BOOT_IMAGES - BOOT_PREFIX_IMAGES],
    pub link_present: u32, pub link_words: [u8; LINK_WORDS_MAX], pub boot_flags: u32,
    // The boot volume read whole into memory, for a system started from an El Torito entry (352-KRN-0268): its physical
    // address and bytes, 0 and 0 otherwise. The kernel lends it read-only through PLATFORM_BOOT_VOLUME and gives tasks 0.
    pub live_volume: u64, pub live_volume_len: u64,
    // The loader's seed (100000-KRN-0279): which sources gave it (seed.rs's FROM_*, 0: none) and its 32 bytes. The kernel
    // takes it into its generator and wipes it; tasks get 0 and zeros.
    pub random_source: u32, pub random_seed: [u8; 32],
    // The first screen's modes (handoff 46, 100004-KRN-0324, APP's request): each drawable mode the GOP listed up to
    // PIXELS_MAX, once, as width << 16 | height, in the GOP's order; how many; the mode `data/displays.txt` asked for
    // (`mode first WIDTHxHEIGHT`, 0 for `auto` or none); and what the loader did with it (SCREEN_*).
    pub screen_modes: [u32; SCREEN_MODES_MAX], pub screen_mode_count: u32, pub screen_asked: u32, pub screen_choice: u32 }
pub const SCREEN_MODES_MAX: usize = 32;
pub const SCREEN_AUTO: u32 = 0; // nothing asked: the monitor's preferred mode, else the firmware's (211-PRT-0011)
pub const SCREEN_SET: u32 = 1; // the mode asked is the screen's
pub const SCREEN_NOT_LISTED: u32 = 2; // the mode asked is not listed with a linear framebuffer, or is past PIXELS_MAX: auto
impl BootInfo {
    pub fn image(&self, index: usize) -> Option<&ProgramImage> {
        if index < BOOT_PREFIX_IMAGES { self.programs.get(index) } else { self.extra_programs.get(index - BOOT_PREFIX_IMAGES) }
    }
    pub fn images(&self) -> impl Iterator<Item = &ProgramImage> { self.programs.iter().chain(self.extra_programs.iter()) }
    /// Reads only ABI 10's fixed version field; the caller supplies a readable ABI 10 or later prefix.
    pub unsafe fn read_abi_version(info: *const Self) -> Option<u32> {
        if info.is_null() || (info as usize) % core::mem::align_of::<Self>() != 0 { return None; }
        Some(core::ptr::addr_of!((*info).abi_version).read())
    }
    /// What a kernel that refuses the handoff still reads (351-KRN-0167): whether the boot is a trial, and the ACPI root;
    /// the caller supplies an ABI 10 or later record.
    pub unsafe fn read_refused(info: *const Self) -> (bool, u64) {
        (core::ptr::addr_of!((*info).boot_slot.trial).read() != 0, core::ptr::addr_of!((*info).acpi_rsdp).read())
    }
}
// Both supported architectures have 64-bit pointers; changing this offset breaks the ABI 10 rejection path.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::offset_of!(BootInfo, abi_version) == 720);
// BootInfo.photo_pause_s: seconds to wait for a photo of the screen, from data/pause.txt on the boot volume (at most
// 60); 0, the default, waits for nothing (ABI 7, 211-KRN-0089).
pub const PHOTO_PAUSE_MAX_S: u32 = 60;
// BootInfo.link_present and link_words: whether the boot volume's root holds link.conf, and its words (NUL-padded), as
// the bootloader read them through the firmware, so that a link to another machine starts even when MIND Core cannot
// read its boot disk; init starts `usb_serial` and `link` only with the file (ABI 13, 800-KRN-0128).
pub const LINK_WORDS_MAX: usize = 64;
// BootInfo.efi_runtime: the address of the firmware's EFI_RUNTIME_SERVICES table, 0 without one; the kernel calls its
// variable services in the identity map (no SetVirtualAddressMap) and gives tasks 0 (ABI 4, 351-KRN-0027).
// BootInfo.device_tree: the flattened device tree in the firmware's configuration table (a board without ACPI: U-Boot on
// a Mac, QEMU virt with acpi=off), 0 without one; the kernel checks its header and gives tasks 0 (ABI 4, 210-KRN-0029).
// The partition the bootloader read the system from, from the firmware's device path of its own image (211-KRN-0012):
// kind VOLUME_MBR (signature: the disk's 32-bit signature in its first 4 bytes) or VOLUME_GPT (signature: the
// partition's GUID); VOLUME_UNKNOWN when the firmware names no partition. start and sectors in 512-byte sectors.
// VOLUME_ELTORITO (handoff 36): an El Torito entry of a disc or of a disk that holds an ISO (352-KRN-0268); partition is
// the entry's number, start and sectors the extent in the medium's own blocks, as the firmware names them.
#[derive(Clone, Copy, Default)] #[repr(C)] pub struct BootVolume { pub kind: u32, pub partition: u32, pub start: u64, pub sectors: u64, pub signature: [u8; 16] }
pub const VOLUME_UNKNOWN: u32 = 0;
pub const VOLUME_MBR: u32 = 1;
pub const VOLUME_GPT: u32 = 2;
pub const VOLUME_ELTORITO: u32 = 3;
// Which copy of the system runs (351-KRN-0014): BOOT_SLOT_ROOT (a volume without boot records), BOOT_SLOT_A or _B; trial
// nonzero for a slot booted on trial, which the kernel restarts after deadline_s seconds unless init confirms it
// (BOOT_CONFIRM); manifest: the SHA-256 of the boot manifest the bootloader verified and loaded from.
#[derive(Clone, Copy, Default)] #[repr(C)] pub struct BootSlot { pub slot: u32, pub trial: u32, pub deadline_s: u32, pub manifest: [u8; 32] }
pub const BOOT_SLOT_ROOT: u32 = 0;
pub const BOOT_SLOT_A: u32 = 1;
pub const BOOT_SLOT_B: u32 = 2;
pub const TRIAL_DEADLINE_S: u32 = 120;
// The launch record (350-UPD-0004, MC-9.5): the signing key's identity as the verified manifest names it (16 hex
// digits), whether it is the public test key, and how many images were checked against it; with boot_slot.manifest,
// what the serial line's BOOT: MANIFEST line says. Evidence only: nothing grants or refuses on it.
#[derive(Clone, Copy, Default)] #[repr(C)] pub struct LaunchRecord { pub key: [u8; 16], pub test_key: u32, pub images: u32 }
// BootInfo.cpu_features, set by the kernel in every task's copy: what the processor offers programs (issue 201).
pub const FEATURE_ENTROPY: u64 = 1; // a hardware random number instruction (RDRAND, RNDR)
pub const FEATURE_AVX: u64 = 2; // x86: AVX and AVX2 registers are saved per task (174-KRN-0037)
pub const FEATURE_AVX512: u64 = 4; // x86: AVX-512's ZMM and opmask registers are saved per task
pub const FEATURE_AMX: u64 = 8; // x86: AMX's tile configuration and tiles are saved per task
pub const FEATURE_SEEDED: u64 = 16; // the kernel's generator has a seed: SYSCALL_RANDOM answers (100000-KRN-0279)
pub const FEATURE_SHA2: u64 = 32; // aarch64: SHA256H, SHA256H2, SHA256SU0 and SU1 at EL0 (ID_AA64ISAR0_EL1.SHA2, 310-KRN-0351)
// FEATURE_SHA2 keeps ABI 46: every earlier kernel left the bit clear, which reads as "not offered" (MC-12.7, 310-KRN-0351).
#[derive(Clone, Copy)] #[repr(C)] pub struct SyscallMailbox { pub syscall_num: usize, pub arg1: usize, pub arg2: usize, pub result: usize, pub msg: [usize; 4], }
impl SyscallMailbox { pub const EMPTY: Self = Self { syscall_num: 0, arg1: 0, arg2: 0, result: 0, msg: [0; 4] }; }

pub const SYSCALL_RDTSC: usize = 1;
pub const SYSCALL_READ_KEY: usize = 2;
// LOG: arg1 = address, arg2 = length (at most 4096) -> bytes taken. A console its reader drained within the last second
// (an application's from its start) takes only what fits; the caller sends the rest again (ABI 4, 000-KRN-0030).
pub const SYSCALL_LOG: usize = 3;
pub const SYSCALL_WAIT: usize = 5;
pub const SYSCALL_UPTIME: usize = 6;
pub const SYSCALL_EXIT: usize = 7;
pub const SYSCALL_ALLOC: usize = 8;
pub const SYSCALL_FREE: usize = 9;
pub const SYSCALL_IPC_SEND: usize = 10;
pub const SYSCALL_IPC_RECV: usize = 11;
pub const SYSCALL_ENDPOINT_CREATE: usize = 12;
pub const SYSCALL_SPAWN: usize = 13;
pub const SYSCALL_CAP_DROP: usize = 14;
pub const SYSCALL_MEM_SHARE: usize = 15;
pub const SYSCALL_MEM_MAP: usize = 16; // arg2: 0 shared, MEM_MAP_PRIVATE private CoW of CAP_KIND_MEMORY, MEM_MAP_CACHED a DMA region cached; MMIO in the boot framebuffer's BAR maps write-combining on x86 (213-KRN-0271)
pub const MEM_MAP_PRIVATE: usize = 1;
// A DMA region alone (ABI 60, 205-KRN-0476): mapped cached also where the bus is not coherent, and DMA_SYNC is then the
// driver's to call. ERR_INVALID for any other capability and with MEM_MAP_PRIVATE.
pub const MEM_MAP_CACHED: usize = 2;
pub const SYSCALL_PORT_IN: usize = 17;
pub const SYSCALL_PORT_OUT: usize = 18;
pub const SYSCALL_IRQ_WAIT: usize = 19;
pub const SYSCALL_INPUT_EVENT: usize = 20;
// READ_INPUT: next input event word of the calling (focused) task, 0 if none. READ_KEY returns only the legacy byte
// of the next key event that has one (a pointer event's byte is its horizontal steps, ABI 15).
pub const SYSCALL_READ_INPUT: usize = 50;
// INPUT_POINTER: arg1 = 1 to receive pointer events (KEY_POINTER), 0 to stop; for the calling task only. Without it
// the kernel drops pointer events instead of queueing them (issue 156).
pub const SYSCALL_INPUT_POINTER: usize = 56;
// INPUT_LISTEN (process control, issue 154): arg1 = key (KEY_*) | modifiers (MOD_SHIFT|MOD_CTRL|MOD_ALT, exactly those
// held) << 16, arg2 = 1 to listen, 0 to stop. Presses of that key with those modifiers, and their releases, go to the
// caller's own input queue instead of the focused task's, whatever has the focus. INPUT_LISTENERS registrations in
// the system; one for the same key and modifiers is replaced; they end with the task. Pointer events cannot be taken.
pub const SYSCALL_INPUT_LISTEN: usize = 57;
pub const INPUT_LISTENERS: usize = 8;
pub const SYSCALL_COMPOSITOR_PULL: usize = 21;
// COMPOSITOR_PULL's arg2 (000-KRN-0086). 0: the focused screen's state, as before. COMPOSITOR_FRAME: the same, but a
// changed screen whose task still runs gives COMPOSITOR_BUSY (it may be mid-frame) and the task is held when it next
// sleeps or waits for a message; one whose task waits gives 1 and the task is held, not run, until COMPOSITOR_RELEASE, until the compositor
// waits or ends, or for 1 s at most, so the copy is of one whole frame (000-KRN-0186). Every pull but a release returns
// in arg2 the PID of the task whose screen is in front, 0 when none is (ABI 26, 750-KRN-0192).
pub const COMPOSITOR_FRAME: usize = 1;
pub const COMPOSITOR_RELEASE: usize = 2;
pub const COMPOSITOR_BUSY: usize = 3;
pub const SYSCALL_IPC_CALL: usize = 22;
pub const SYSCALL_IPC_REPLY: usize = 23;
pub const SYSCALL_IRQ_BIND: usize = 24;
// IRQ_BIND: arg1 = interrupt handle, arg2 = endpoint (read right). Up to IRQ_SHARERS drivers bind one line (PCI INTx
// lines are shared): each gets every interrupt of the line, which stays masked until each has called IRQ_ACK. A binder
// binding again replaces its binding; one that ends is dropped. IRQ_WAIT works only on a line nobody bound (issue 159).
pub const IRQ_SHARERS: usize = 4;
pub const SYSCALL_IRQ_ACK: usize = 25;
pub const SYSCALL_MEM_PHYS: usize = 26;
pub const SYSCALL_PORT_IN_BLOCK: usize = 27;
// PORT_OUT_BLOCK: as PORT_IN_BLOCK, 16-bit words from the process buffer to the port (ATA sector writes).
pub const SYSCALL_PORT_OUT_BLOCK: usize = 53;
pub const SYSCALL_TASK_ALIVE: usize = 28;
pub const SYSCALL_CAP_INFO: usize = 29;
pub const SYSCALL_IPC_SAVE_REPLY: usize = 31;
// Bootstrap authority (holder of the platform capability, i.e. init).
pub const SYSCALL_PLATFORM_CAP: usize = 32;
pub const SYSCALL_DEVICE_FIND: usize = 33;
// Process control (holder of the control capability, i.e. the shell).
pub const SYSCALL_TASK_LIST: usize = 34;
pub const SYSCALL_TASK_KILL: usize = 35;
pub const SYSCALL_FOCUS: usize = 36;
pub const SYSCALL_TASK_LOGS: usize = 37;
pub const SYSCALL_CONSOLE_READ: usize = 38;
pub const SYSCALL_NOTICE: usize = 39;
pub const SYSCALL_FAULTS: usize = 40;
pub const SYSCALL_CPU_INFO: usize = 41;
pub const SYSCALL_KERNEL_HEAP: usize = 42;
pub const SYSCALL_HALT: usize = 43;
// CLOCK: result = monotonic nanoseconds since boot, arg2 = resolution in ns, msg[2] = calibrated TSC Hz (0: tick clock).
pub const SYSCALL_CLOCK: usize = 44;
// Endpoint badges: CAP_MINT with msg[2] = badge (1..=BADGE_MAX) labels an endpoint capability once; its children keep
// the badge and another one is refused. A receiver gets the badge of the capability the sender used in arg2 (0: none).
// Setting a badge needs CAP_BADGE on the unbadged capability (ERR_INVALID without it, ABI 6, 000-KRN-0073); a badged
// capability never carries it.
pub const BADGE_MAX: usize = 0xFFFF;
// CAP_MINT: arg1 = handle, arg2 = rights mask (endpoints and memory), msg[0] = offset, msg[1] = length (0: to the end) for port and
// memory ranges -> handle of a child with no more authority; one more than DERIVE_DEPTH_MAX derivations from its root, or
// of a capability a revocation in progress covers (ERR_REVOKING), is refused. CAP_REVOKE: arg1 = handle -> number of
// descendants removed from all tasks; the capability itself stays (MC-3.4-3.6). The walk visits only the descendants,
// in steps of at most 256 of them, the kernel letting go of its lock between steps; it returns after the last, with
// arg2 = the steps and msg[0] = the longest step in nanoseconds (000-KRN-0104, MC-5.4). While it runs, a copy, mint or
// transfer of anything under the handle is refused with ERR_REVOKING.
pub const SYSCALL_CAP_MINT: usize = 45;
pub const SYSCALL_CAP_REVOKE: usize = 46;
// MEM_DETACH: arg1 = start of a heap block no one else refers to -> handle of a memory object (read/write, no grant).
// The block leaves the caller's address space; the object lives while a capability or mapping refers to it. Copying a
// writable memory capability needs CAP_GRANT, so an object can only be moved (MOVE: one owner) or minted read-only.
pub const SYSCALL_MEM_DETACH: usize = 47;
// TASK_WATCH: arg1 = PID of a task the caller spawned, arg2 = endpoint handle with the read right. When the task ends,
// a receive on that endpoint gets msg[1] = MSG_FLAG_EXIT, data = [PID, reason | lost notices << 32] (sender PID 0).
pub const SYSCALL_TASK_WATCH: usize = 48;
// DEVICE_STATE: a platform privilege or an owned BAR authorizes checked Command transitions for the device index.
// STOP disables decoding and mastering; START enables supported decoding and mastering; REGISTERS enables only MEM.
pub const SYSCALL_DEVICE_STATE: usize = 49;
pub const DEVICE_STOP: usize = 0;
pub const DEVICE_START: usize = 1;
pub const DEVICE_REGISTERS: usize = 2;
// Why a task ended (a watch's notice, EXIT_STATUS): EXIT_NORMAL | code << 8 (EXIT's code, 0: success, issue 166),
// EXIT_KILLED, EXIT_FAULT | vector << 8, or EXIT_MEMORY.
pub const EXIT_NORMAL: usize = 0;
pub const EXIT_KILLED: usize = 1;
pub const EXIT_FAULT: usize = 2; // | vector << 8
pub const EXIT_MEMORY: usize = 3; // it touched a lazy page that its quota, a payer's or free memory did not cover (000-KRN-0431)
// EXIT_STATUS (process control): arg1 = PID of one of the last EXIT_STATUSES tasks that ended → its reason.
pub const SYSCALL_EXIT_STATUS: usize = 58;
pub const EXIT_STATUSES: usize = 16;
// MEMORY_RESERVE (platform privilege): arg1 = bytes of the frame pool kept for the system band, the supervisor's recovery
// reserve (MC-6.5, issue 169). A heap block of an application-band task, or an application's image, stack and screen,
// is refused (ALLOC: 0, SPAWN: ERR_NO_MEMORY) when it would leave less free. Rounded up to pages; beyond the pool: ERR_INVALID.
pub const SYSCALL_MEMORY_RESERVE: usize = 59;
pub const EXIT_NOTICES_MAX: usize = 16; // undelivered exit notices kept by the kernel; further ones are counted as lost
pub const DETACHED_MAX_BYTES: usize = 256 * 1024 * 1024; // all memory objects and freed-but-referenced blocks together

// CAP_INFO reply: result=capability kind, arg2=port base or memory rights, msg[2]=size/port count/endpoint rights.
// Memory rights: CAP_READ maps, CAP_WRITE maps writable, CAP_GRANT (MEM_SHARE gives all three). For memory msg[3] = 1
// if the range is sealed: no writable capability, writable mapping or DMA region overlaps it anywhere (SHARE_RO). A mapping is removed
// when the capability it was made from is revoked; CAP_REVOKE returns after every CPU has stopped using it.
pub const CAP_KIND_NONE: usize = 0;
pub const CAP_KIND_ENDPOINT: usize = 1;
pub const CAP_KIND_MEMORY: usize = 2;
pub const CAP_KIND_DMA: usize = 3;
pub const CAP_KIND_PORTS: usize = 4;
pub const CAP_KIND_IRQ: usize = 5;
pub const CAP_KIND_INPUT: usize = 6;
pub const CAP_KIND_DISPLAY: usize = 7;
pub const CAP_KIND_MMIO: usize = 8;
pub const CAP_KIND_SPAWN: usize = 9;
pub const CAP_KIND_REPLY: usize = 10;
pub const CAP_KIND_PLATFORM: usize = 11;
pub const CAP_KIND_CONTROL: usize = 12;
pub const CAP_KIND_RESTART: usize = 13; // spawn boot images and services again, nothing else (init after boot)
pub const CAP_KIND_OBSERVE: usize = 14; // read-only statistics: STAT, TASK_LIST, CPU_INFO, KERNEL_HEAP, FAULTS
// A privilege held in escrow (issue 170): its holder cannot use it, only grant it at a service spawn, where the child
// gets the privilege itself; `rights` in STAT and CAP_INFO's arg2 name the privilege's kind.
pub const CAP_KIND_ESCROW: usize = 15;
// Reading and writing the firmware's variables (FIRMWARE_VARIABLE): BootNext, BootOrder, Boot####; init gives it to
// the shell, which lends it once the user agrees, and later to the updater (ABI 4, 351-KRN-0027).
pub const CAP_KIND_FIRMWARE: usize = 16;
// The writer of one task's text input (SPAWN_TEXT, TEXT_WRITE; ABI 9, 000-KRN-0094): CAP_INFO's arg2 is that task's PID.
pub const CAP_KIND_TEXT: usize = 17;
// The writer of the console channel (PLATFORM_CONSOLE, TEXT_WRITE; ABI 29, 100000-KRN-0222).
pub const CAP_KIND_CONSOLE: usize = 18;
// NODE_UPDATE on one platform node (PLATFORM_NODE; ABI 59, 100004-KRN-0464): CAP_INFO's arg2 is the node's index.
pub const CAP_KIND_NODE: usize = 19;

// Error codes: usize::MAX - n. ALLOC still returns 0 on failure.
pub const ERR_INVALID: usize = usize::MAX;
pub const ERR_NO_SLOT: usize = usize::MAX - 1;
pub const ERR_RIGHTS: usize = usize::MAX - 2;
pub const ERR_NOT_FOUND: usize = usize::MAX - 3;
pub const ERR_PEER: usize = usize::MAX - 4;
pub const ERR_NO_MEMORY: usize = usize::MAX - 5;
pub const ERR_BUSY: usize = usize::MAX - 6; // e.g. the service is already running
pub const ERR_LIMIT: usize = usize::MAX - 7; // task limit reached
pub const ERR_TIMEOUT: usize = usize::MAX - 8; // an IPC deadline passed; the operation left no trace
pub const ERR_FOCUS: usize = usize::MAX - 9; // SPAWN_FOREGROUND from a task that does not have the focus (issue 160)
pub const ERR_IO: usize = usize::MAX - 10; // services only: a drive did not answer or a medium could not be read (211-KRN-0050); init: a service's device did not stop, so it was not started (000-KRN-0482)
pub const ERR_REVOKING: usize = usize::MAX - 11; // a copy, mint or transfer of a capability a revocation in progress covers (000-KRN-0104)
pub const ERR_FIRST: usize = usize::MAX - 15;
pub const RTC_UNAVAILABLE: usize = usize::MAX;

pub const CAP_READ: u8 = 1 << 0; pub const CAP_WRITE: u8 = 1 << 1; pub const CAP_GRANT: u8 = 1 << 2;
// Keeper: may mint children with CAP_READ without being able to receive itself (init keeps service endpoints this way).
pub const CAP_KEEP: u8 = 1 << 3;
// Badger: CAP_MINT may set a badge on a child (000-KRN-0073). A new endpoint carries it; a copy or child keeps it only
// when the mask does, and a badged one never.
pub const CAP_BADGE: u8 = 1 << 4;
// Capability slots a task starts with; the table grows on demand up to CAP_SLOTS_MAX (issue 171), a bound on the
// kernel heap a task's table takes (about 56 bytes a slot), not on what a handle can name (issue 172).
pub const CAP_SLOTS: usize = 114; // 64 dynamic beside SLOT_DYNAMIC's fixed ones (262-KRN-0178; 308-KRN-0204, 0205; 801-KRN-0246; 352-KRN-0269; 100003-KRN-0291; 100005-KRN-0415; 205-KRN-0429)
pub const CAP_SLOTS_MAX: usize = 4096;
// Derivations from a root a capability may be (000-KRN-0104): a copy or mint deeper than this is refused with ERR_LIMIT.
pub const DERIVE_DEPTH_MAX: usize = 64;

// Application capability slots, filled by the spawner (loader) through the SPAWN grant list.
pub const SLOT_INIT: usize = 1;
pub const SLOT_RTC: usize = 2;
pub const SLOT_VFS: usize = 3;
pub const SLOT_AUDIO: usize = 4;
pub const SLOT_LOADER: usize = 5;
pub const SLOT_TTS: usize = 6;
// Service capability slots: served endpoint, devices, IRQ, DMA/frame, privilege.
// For display (213-KRN-0271): SLOT_DEV0 the Radeon's display engine registers, SLOT_DEV1 the SMU mailbox's page (both of
// BAR 5, not its MSI-X table), SLOT_MEM BAR 0 past the GOP's screen, and SLOT_IRQ the VBIOS image, the ACPI VFCT table
// read-only (the display has no interrupt of its own), and SLOT_DISPLAY its client of the compositor badged
// mind::display::BADGE_SCREEN, which offers the compositor the second screen (display.wit 1.3, 213-KRN-0272).
pub const SLOT_SERVICE: usize = 1;
pub const SLOT_DEV0: usize = 2;
pub const SLOT_DEV1: usize = 3;
pub const SLOT_IRQ: usize = 4;
pub const SLOT_MEM: usize = 5;
pub const SLOT_PRIV: usize = 6;
// For vfs_server, slots 2..5 are block driver endpoints (the first three of ata, ahci, usb_storage, virtio_blk, nvme
// that run); then the RAM disk and an rtc client (calendar time for directory entries).
pub const SLOT_BLOCK_FIRST: usize = 2;
pub const BLOCK_DEVICES: usize = 3;
pub const SLOT_RAMDISK: usize = 5;
pub const SLOT_VFS_RTC: usize = 6;
// For vfs_server, slots 16..21: on a disk with a partition table, a window of each partition it may mount, in place of
// the whole disk (307-KRN-0229); its arguments say where each lies (`parts`, init's vfs_windows). Slots left are for whole
// disks past the BLOCK_DEVICES above (`whole` there, 352-KRN-0473).
pub const SLOT_VFS_PARTS_FIRST: usize = 16;
pub const VFS_PARTS: usize = 6;
// Shell: application slots plus process control, the input privilege and the COM1 port range.
pub const SLOT_CONTROL: usize = 7;
pub const SLOT_INPUT: usize = 8;
pub const SLOT_SERIAL: usize = 9;
// Capabilities a launcher grants an application that asks for them (loader launch sessions): its own VFS client for
// files the user may change (7: applications hold no process control), system information from sysmon (10),
// lifecycle control, a client of init (11), and the system log, logd (12; services hold their log client there too).
// Slots 13..15: further clients the shell holds and lends (issue 151): the authority view of sysmon (13, badged
// mind::stat::BADGE_AUTHORITY), the keyboard driver (14) and the compositor (15).
pub const SLOT_FILE: usize = 7;
pub const SLOT_SYSINFO: usize = 10;
pub const SLOT_LIFECYCLE: usize = 11;
pub const SLOT_LOG: usize = 12;
pub const SLOT_AUTHORITY: usize = 13;
pub const SLOT_KEYBOARD: usize = 14;
pub const SLOT_DISPLAY: usize = 15;
// The shell's client of the network card driver (idl/net.wit), for the `net` diagnostics.
pub const SLOT_NET: usize = 16;
// The shell's client of the network stack (idl/socket.wit): ip, ping, nslookup, fetch.
pub const SLOT_SOCKET: usize = 17;
// A flow grant of the network policy broker: in an application, a network stack client limited to what the policy
// names for it (REQUEST_NETWORK, issue 102); in the shell, its client of the broker.
pub const SLOT_NETWORK: usize = 18;
pub const SLOT_NETPOLICY: usize = 19;
// The shell's client of the TLS service (idl/tls.wit, issue 103): https, tls; lent in a program's same slot for
// REQUEST_TLS (351-KRN-0034), where `tls` runs the session over the program's own flow.
pub const SLOT_TLS: usize = 20;
// The shell's clients of the window broker (idl/window.wit, issue 157): a program's (lent for REQUEST_WINDOW) and the
// manager's, with mind::window::BADGE_MANAGER (lent for REQUEST_WINDOW_MANAGER). Both go to the program's SLOT_WINDOW.
pub const SLOT_WINDOWS: usize = 21;
pub const SLOT_WINDOW_MANAGER: usize = 22;
// In an application: its client of the window broker (8 is the input privilege only in the shell).
pub const SLOT_WINDOW: usize = 8;
// In bt_hci and usb_hid: a vfs_server client confined to data/input/, read-only, for the trackpad's settings (700-KRN-0300).
pub const SLOT_INPUT_SETTINGS: usize = 8;
// In an application: where what it prints goes besides the kernel's log (issue 162) — an endpoint of the program that
// started it (`console`), which shows it; mind::process::log sends it there, 15 bytes a message (9 is the serial port
// only in the shell).
pub const SLOT_CONSOLE: usize = 9;
// A client of the pin controller service (idl/gpio.wit, issue 207): the shell's, with the control badge, which it lends
// for REQUEST_GPIO to the program's same slot.
pub const SLOT_GPIO: usize = 23;
// A client of the video gateway (idl/video.wit, issue 158): the shell's, which it lends for REQUEST_CAMERA to the
// program's same slot once the user agreed.
pub const SLOT_CAMERA: usize = 24;
// A client of the block store (idl/blockstore.wit, 300-KRN-0001): the shell's (get, put and publish), which it lends
// for REQUEST_BLOCKSTORE to the program's same slot.
pub const SLOT_BLOCKSTORE: usize = 25;
// The shell's block store client with the get badge alone, which it lends for REQUEST_BLOCKSTORE_READ to the program's
// SLOT_BLOCKSTORE: a program that only reads holds a client that cannot put or publish (ABI 4, 300-KRN-0024).
pub const SLOT_BLOCKSTORE_READ: usize = 26;
// The firmware variable privilege (CAP_KIND_FIRMWARE): the shell's, which it lends for REQUEST_FIRMWARE to the
// program's same slot once the user agreed (ABI 4, 351-KRN-0027).
pub const SLOT_FIRMWARE: usize = 27;
// A client of the parser service (idl/parse.wit, 109): the shell's, which it lends for REQUEST_PARSE to the program's
// same slot (109-KRN-0042).
pub const SLOT_PARSE: usize = 28;
// The shell's client of the TPM service (idl/tpm.wit), without the seal badge: `tpm` shows the TPM (351-KRN-0043).
pub const SLOT_TPM: usize = 29;
// The shell's command endpoint (idl/shell.wit), lent for REQUEST_SHELL and passed by wm to console (ABI 5, 211-KRN-0058).
pub const SLOT_SHELL: usize = 30;
// A client of the clipboard service (idl/clipboard.wit), lent for REQUEST_CLIPBOARD (ABI 5, 211-KRN-0058).
pub const SLOT_CLIPBOARD: usize = 31;
// A client of the battery service (idl/battery.wit, 211-PRT-0008): the shell's, which it lends for REQUEST_BATTERY to
// the program's same slot (ABI 8, 211-KRN-0090).
pub const SLOT_BATTERY: usize = 32;
// The Wi-Fi station's configuration client (idl/wifi.wit, with mind::network::BADGE_WIFI_CHANGE): the shell's, which it
// lends for REQUEST_WIFI to the program's same slot (ABI 10, 550-KRN-0097, for 550-APP-0033).
pub const SLOT_WIFI: usize = 33;
// The SSH service's client (idl/ssh.wit): the shell's, with the right to badge, which it lends for REQUEST_SSH to the
// program's same slot (ABI 12, 351-KRN-0115).
pub const SLOT_SSH: usize = 34;
// The updater's client (idl/update.wit): the shell's alone, for its `update` command; no program gets it (ABI 12, 351-KRN-0116).
pub const SLOT_UPDATE: usize = 35;
// init's client badged BADGE_MODE (init.wit 1.5 set-mode): the shell's alone, for its `mode` command; no program gets it
// (ABI 14, 750-KRN-0143).
pub const SLOT_MODE: usize = 36;
// The shell's command endpoint (idl/shell.wit), made by init and kept across the shell's restarts: the shell serves it, and
// init mints link's client of it in developer mode (ABI 15, 800-KRN-0148).
pub const SLOT_COMMANDS: usize = 37;
// The Effector gateway's writable scope of data/apps/, made by init at each of its starts, where it installs signed
// application packages; no program gets it (ABI 20, 750-KRN-0169).
pub const SLOT_APPS: usize = 38;
// A program's own data directory, `system/own/<name>/`, a writable scope the loader makes at each start of a program it
// runs by its name from the booted slot, the volume's root or data/apps/; no other program reads it (ABI 22, 000-KRN-0170).
pub const SLOT_OWN: usize = 39;
// A program's client of the key service for its own secrets (idl/keystore.wit 1.4), which the loader asks for at each
// start of a program it runs by its name, as for SLOT_OWN; no other program's secrets are reached (ABI 24, 000-KRN-0182).
pub const SLOT_SECRETS: usize = 40;
// The model service's client (idl/nn.wit): the shell's, with the right to badge, which it lends for REQUEST_NN to the
// program's same slot with a badge minted for that start; init revokes what an old shell minted (ABI 25, 262-KRN-0178).
pub const SLOT_NN: usize = 41;
// A client of `storefs` (idl/vfs.wit over the store's trees `fs/<volume>`): the shell's, badged mind::fs::BADGE_USER,
// which it lends to the programs it starts; mind::fs asks it for every volume but vfs_server's (ABI 27, 311-KRN-0190).
pub const SLOT_STOREFS: usize = 42;
// The block store's client badged mind::blockstore::BADGE_RECOVER (blockstore.wit 2.4): it makes, keeps and forgets
// recovery keys and opens a medium with one. The shell's alone, lent for REQUEST_RECOVER (ABI 30, 308-KRN-0204).
pub const SLOT_RECOVER: usize = 43;
// keystore's client badged mind::network::BADGE_KEY_PASSPHRASE (keystore.wit 1.6): `unlock` and `passphrase-set` of
// the device key sealed under the owner's passphrase. The shell's alone, never lent (ABI 31, 308-KRN-0205).
pub const SLOT_PASSPHRASE: usize = 44;
// effector_gw's client badged mind::effector::BADGE_OWNER (effector.wit): `status`, `reload-policy` and `audit`, no
// action. Its endpoint is kept across the gateway's starts, so it answers ERR_PEER while no mode runs it. The shell's
// alone, never lent (ABI 33, 801-KRN-0246).
pub const SLOT_EFFECTOR: usize = 45;
// vfs_server's installer (idl/install.wit), a client badged mind::fs::BADGE_INSTALL that init mints on a live boot alone:
// the shell's alone, for its `install` command, never lent (ABI 37, 352-KRN-0269).
pub const SLOT_INSTALL: usize = 46;
// The updater's client badged mind::process::BADGE_UPDATE_READ, which may call status, metadata and kept alone (update.wit
// 2.1): init gives the shell one, and the shell lends a copy for REQUEST_UPDATE_READ (ABI 39, 100003-KRN-0291).
pub const SLOT_UPDATE_READ: usize = 47;
// effector_gw's client badged mind::effector::BADGE_BENCH (effector.wit 2.4): `bench-take` and `bench-answer` of the bench
// lines, no action. Its endpoint is kept across the gateway's starts, as SLOT_EFFECTOR's; init gives the shell one, and the
// shell lends a copy to the program that serves the bench (ABI 49, 100005-KRN-0415).
pub const SLOT_BENCH: usize = 48;
// audio_gw's client badged mind::audio::BADGE_CAPTURE (audio.wit 1.4), the only one that captures sound: init gives the
// shell one, and the shell lends a copy for more::MICROPHONE; SLOT_AUDIO's plays only (ABI 58, 205-KRN-0429).
pub const SLOT_MICROPHONE: usize = 49;
// The kernel hands out new capabilities starting from this slot; slots below it are fixed by convention.
pub const SLOT_DYNAMIC: usize = 50;
// The fixed slots a launcher may fill in a launch session (loader.wit `grant`); 2..6 stay the loader's own. SLOT_NET
// carries a card's read-only client (BADGE_COUNTERS) for REQUEST_NET_COUNTERS (ABI 10, 000-NET-0015).
pub const LAUNCH_SLOTS: [usize; 26] = [SLOT_INIT, SLOT_FILE, SLOT_WINDOW, SLOT_CONSOLE, SLOT_SYSINFO, SLOT_LIFECYCLE, SLOT_LOG, SLOT_NET, SLOT_NETWORK,
    SLOT_DISPLAY, SLOT_GPIO, SLOT_CAMERA, SLOT_BLOCKSTORE, SLOT_TLS, SLOT_PARSE, SLOT_SHELL, SLOT_CLIPBOARD, SLOT_BATTERY, SLOT_WIFI, SLOT_SSH, SLOT_NN, SLOT_STOREFS,
    SLOT_RECOVER, SLOT_UPDATE_READ, SLOT_BENCH, SLOT_MICROPHONE];
// A capability handle is `slot | generation << HANDLE_GENERATION_SHIFT`. Fixed slots (below SLOT_DYNAMIC) are named with
// generation 0; a slot the kernel hands out gets a new generation every time it is freed, so an old handle stays invalid.
// Received capabilities and the compositor's screen are placed only in fixed slots. A handle is 64 bits (issue 172):
// 24 bits of slot and 32 of generation, which wraps after 4 294 967 295 reuses of one slot.
pub const HANDLE_SLOT_MASK: usize = 0xFF_FFFF;
pub const HANDLE_GENERATION_SHIFT: usize = 24;
pub const HANDLE_GENERATION_MAX: usize = 0xFFFF_FFFF;

// Endpoints have no global names: every one is created by ENDPOINT_CREATE (init's own by the kernel) and reached only
// through capabilities (MC-3.3).
// Block device kinds reported by block.kind (protocol data, not authority).
pub const BLOCK_KIND_ATA: usize = 1;
pub const BLOCK_KIND_AHCI: usize = 2;
pub const BLOCK_KIND_USB: usize = 3;
pub const BLOCK_KIND_VIRTIO: usize = 5; // after mind::block::KIND_RAM (4)
pub const BLOCK_KIND_NVME: usize = 6;
pub const BLOCK_KIND_MMC: usize = 7; // an SD card or eMMC behind an SD/MMC controller (100004-KRN-0299)

// Message: msg[0]=handle of the capability to transfer, msg[1]=rights mask | CAP_TRANSFER_MOVE, msg[2..4]=data.
// The mask narrows endpoint rights only; other capabilities keep their rights (narrow memory with CAP_MINT first).
// A transfer is a copy (a child the sender can revoke) unless CAP_TRANSFER_MOVE moves it out of the sender's table.
pub const CAP_TRANSFER_MOVE: usize = 1 << 8;
// IPC_SEND, IPC_CALL, IPC_RECV: arg1 = endpoint handle, arg2 = receive slot | timeout in milliseconds << IPC_TIMEOUT_SHIFT
// (0: wait without limit; issue 172: before, the timeout was in arg1). It is counted on the millisecond uptime: it ends up to a
// millisecond before that many have passed, then as the task is woken (100004-KRN-0328; SYSCALL_WAIT's sleep never ends early). On expiry the call fails with ERR_TIMEOUT: a waiting send leaves the queue with its
// capability, a caller stops waiting and the server's later reply fails with ERR_PEER.
pub const IPC_TIMEOUT_SHIFT: usize = 32;
// Senders wait on an endpoint in the order they sent, each until received or its timeout (back-pressure, MC-2.5,
// MC-5.2): a task has at most one send waiting, so the wait is bounded by the tasks. ABI 3 (000-KRN-0010): before, a
// fifth sender got ERR_BUSY (ENDPOINT_QUEUE, 4) and retried without order.
// At the receiver: arg1=sender PID, msg[0]=1 if a capability was received, msg[1]=flags.
pub const MSG_FLAG_CALL: usize = 1;
pub const MSG_FLAG_IRQ: usize = 2;
pub const MSG_FLAG_EXIT: usize = 4; // exit notice of a watched task (TASK_WATCH)

// HEAP_MAX_BYTES is the default memory quota of a task (SPAWN); blocks are heap blocks and mappings together.
pub const HEAP_PAGE_SIZE: usize = 4096; pub const HEAP_MAX_BLOCKS: usize = 4096; pub const HEAP_MAX_BYTES: usize = 16 * 1024 * 1024;
// ALLOC's arg2 holds flags: ALLOC_SMALL_PAGES maps the block in 4 KiB pages only, not 2 MiB and 1 GiB ones, as for a
// measurement of what large pages give (262-KRN-0161, ABI 19). Any other bit refuses the call.
pub const ALLOC_SMALL_PAGES: usize = 1;
// ALLOC_LAZY (alone, ABI 55): a range of at most LAZY_MAX_BYTES that may exceed the quota. Each 4 KiB page is mapped, zeroed
// and charged when it is first touched, by the program or by a call's buffer; a touch nothing can pay for ends the task
// with EXIT_MEMORY, a call's buffer answers ERR_NO_MEMORY. MEM_PROTECT without PROT_EXEC and FREE take it as any block;
// MEM_SHARE and MEM_DETACH refuse it. A call touches at most LAZY_BUFFER_MAX of one buffer: a longer one (STAT, TASK_LIST,
// FAULTS) must have been touched past that (000-KRN-0431).
pub const ALLOC_LAZY: usize = 2;
pub const LAZY_MAX_BYTES: usize = 64 << 30; // what 4 KiB pages of one address space cover (paging.rs)
pub const LAZY_BUFFER_MAX: usize = 64 * 1024;
// A writable segment's whole pages past its file data are lazy when they take at least this much (an ELF's large .bss):
// charged to the task and its payers as they are touched, not to the spawner at the start.
pub const LAZY_BSS_MIN: usize = 2 * 1024 * 1024;
// The largest program image: the span of its loaded segments (a large .bss included) and its file, read whole (262-KRN-0292).
// The image's pages are charged to the spawner's memory quota, as before; the window above it starts past this bound.
pub const IMAGE_MAX: usize = 512 * 1024 * 1024;
// A task's stack is what its ELF's PT_GNU_STACK asks (p_memsz, the linker's -z stack-size=), in whole pages, at least
// STACK_MIN_BYTES; an ELF asking more than STACK_MAX_BYTES is refused. An unmapped guard page lies below it (262-KRN-0164).
pub const STACK_MIN_BYTES: usize = 64 * 1024; pub const STACK_MAX_BYTES: usize = 8 * 1024 * 1024;
// Separate limit for mapped foreign memory (frame, IPC buffers, shared read-only objects).
pub const SHARED_MAX_BYTES: usize = 256 * 1024 * 1024;

// RTC protocol: idl/rtc.wit (MIND IDL, bindings in mind::idl::rtc).
// VFS protocol: idl/vfs.wit (bindings in mind::idl::vfs).
// Program loader: idl/loader.wit (list, run with arguments). Legacy adapter until loader v1: CALL on SLOT_LOADER with
// the program name packed into msg[2..4] and an optional endpoint for the child's INIT slot; reply msg[2] = PID or error.

// SPAWN (requires the spawn privilege): arg1 = name, arg2 = its length | image number << 32, msg[0] = image memory capability or SPAWN_BOOT | boot image
// index (boot images need the platform privilege), msg[1] = ELF length | PID << 32 (SPAWN_FOREGROUND), msg[2] = address of a Grant array,
// msg[3] = grant count | SPAWN_* flags << 8 | child task quota << 16 | child endpoint quota << 32 | child memory quota in
// MiB << 48 (0: HEAP_MAX_BYTES, SPAWN_MEMORY_ALL: the spawner's). The quotas are taken
// from the spawner's (MC-3.13): a spawner's live children each reserve 1 + their task quota of its task quota, and their
// endpoint quotas plus the endpoints it created count against its endpoint quota. Each grant copies the spawner's capability into a child slot;
// endpoint rights are narrowed by the mask, reply capabilities are not transferable.
// The image number (ABI 57, 000-KRN-0434): children one task started from memory with the same number share their
// read-only segments while one of them runs, so the spawner gives one number to one content alone; 0 shares nothing. An
// image whose read-only segments lie elsewhere than those kept under its number is refused with ERR_INVALID.
pub const SPAWN_BOOT: usize = 1 << 63;
// Memory quota (issue 150): private memory (heap blocks, memory objects) of a task and its live descendants is charged
// to it and to every spawner above; a child's quota is at most its spawner's. init's quota is the frame pool.
pub const SPAWN_MEMORY_ALL: usize = 0xFFFF;
pub const SPAWN_SERVICE: usize = 1; // system service (platform privilege only)
pub const SPAWN_SCREEN: usize = 2; // the task gets a screen buffer and can take the focus
// With SPAWN_SCREEN: the task starts in front if the task named by PID in msg[1] has the focus now, else SPAWN fails with
// ERR_FOCUS and nothing is created; when it ends in front the focus goes back to that task (issue 160). The spawner
// (the loader) names the task it starts the program for.
pub const SPAWN_FOREGROUND: usize = 4;
// The task gets a text input (000-KRN-0094, ABI 9): its writer, a CAP_KIND_TEXT capability, goes to the spawner, its
// handle in arg2 of the reply. Without the flag the task has none: TEXT_READ answers ERR_NOT_FOUND.
pub const SPAWN_TEXT: usize = 8;
// The kernel keeps the task's program (its ELF, or its boot image's index), charged with its image, so that the task may
// start workers of it (WORKER_START, 262-KRN-0163, ABI 18). Without the flag WORKER_START answers ERR_RIGHTS.
pub const SPAWN_WORKERS: usize = 16;
// Charges the child's image, stack, kernel structures, private memory tree and CPU budget use to the live descendant of
// the spawner named by PID in msg[1] >> 32, bounded by that task's memory quota, and ends the child when that task ends
// (264-KRN-0358, ABI 54, MC-3.13). Mutually exclusive with SPAWN_FOREGROUND and SPAWN_SERVICE.
pub const SPAWN_CHARGED: usize = 32;
// The task runs a runtime (000-KRN-0430, ABI 56, x86_64 only): after the grants, one more 16-byte record names a memory
// capability (u64) and the runtime's ELF length (u64). The kernel loads the runtime's segments, each with its own access,
// as the task's own pages at USER_RUNTIME (at most RUNTIME_MAX), and starts the task at the runtime's entry with the
// runtime's stack and TLS; the program is loaded as ever, and RuntimeInfo at RUNTIME_OFFSET names where. Not with
// SPAWN_SERVICE or SPAWN_WORKERS; ERR_INVALID on aarch64.
pub const SPAWN_RUNTIME: usize = 64;
pub const RUNTIME_MAX: usize = 8 << 20;
pub const RUNTIME_OFFSET: usize = 3632;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)] #[repr(C)]
pub struct RuntimeInfo { pub base: u64, pub entry: u64, pub headers: u64, pub header_count: u64, pub ud_entry: u64 } // headers: 0 if not loaded; ud_entry: UD_ENTRY's
pub const SPAWN_GRANTS_MAX: usize = SLOT_DYNAMIC; // one for each fixed slot since ABI 27: the shell's grew past 32 (311-KRN-0190)
// Program arguments: the SPAWN name buffer may be `name\0arguments`; the kernel copies the arguments into the child's
// read-only info page at ARGS_OFFSET as a u16 length followed by the bytes.
pub const ARGS_OFFSET: usize = 2048;
pub const ARGS_MAX: usize = 1024;
// 16 bytes (issue 172): the spawner's handle, the child's slot, rights and flags.
#[derive(Clone, Copy, Default)] #[repr(C)] pub struct Grant { pub own: u64, pub child: u8, pub rights: u8, pub flags: u16, pub reserved: u32 }
pub const GRANT_MOVE: u16 = 1; // move the capability into the child instead of copying it

// PLATFORM_CAP: arg1 = kind, arg2 and msg[0] = arguments; result = new slot. The kernel validates every resource.
pub const PLATFORM_PORTS: usize = 2; // base, count: only legacy ranges from the platform profile
pub const PLATFORM_IRQ: usize = 3; // line of a platform device: x86's ISA 1..15 except the cascade (2); none on aarch64 (a node's: PLATFORM_NODE_IRQ)
pub const PLATFORM_DEVICE_BAR: usize = 4; // device index, BAR number: port range (I/O and memory decoding, mastering) or MMIO (memory decoding, mastering; I/O decoding as found, 213-KRN-0271)
pub const PLATFORM_DEVICE_IRQ: usize = 5; // device index
pub const PLATFORM_FRAMEBUFFER: usize = 6;
pub const PLATFORM_DMA: usize = 7; // bytes; 64 KiB aligned, kept by the kernel for the platform's lifetime
pub const PLATFORM_PRIVILEGE: usize = 8; // CAP_KIND_INPUT, _DISPLAY, _SPAWN, _CONTROL, _RESTART or _OBSERVE; b = PRIVILEGE_ESCROW: in escrow (not _RESTART)
pub const PRIVILEGE_ESCROW: usize = 1;
pub const PLATFORM_DEVICE_MSIX: usize = 9; // device index, MSI-X table entry: an interrupt line 16..31 the kernel aims the entry at
pub const PLATFORM_REPORT: usize = 11; // a read-only memory object with the hardware report's text, built now (174-KRN-0038)
pub const PLATFORM_ACPI_TABLE: usize = 12; // index: a read-only copy of the n-th ACPI table of the report's list, ERR_NOT_FOUND past the last
pub const PLATFORM_DEVICE_MSI: usize = 13; // device index: its MSI (one message), aimed by the kernel at an interrupt line 16..31 (550-KRN-0091)
pub const PLATFORM_DEVICE_BAR_IDLE: usize = 14; // device index, memory BAR: MEM decode only, no I/O or DMA; verified readback
pub const PLATFORM_MMIO: usize = 10; // node index, register range n: that range's pages (ERR_RIGHTS when another node, RAM or the kernel's own device shares them)
pub const PLATFORM_NODES: usize = 15; // a read-only memory object: PlatformNodes, then its `count` PlatformNode records
pub const PLATFORM_NODE_IRQ: usize = 16; // node index, line n: an interrupt line the kernel can bind (ERR_NOT_FOUND past its lines or beyond the kernel's)
// The console as a byte channel (100000-KRN-0222): a CAP_KIND_CONSOLE capability; TEXT_READ with it in msg[0] takes what
// the console received (TEXT_QUEUE kept), TEXT_WRITE with it queues bytes to send. The kernel keeps the console's line,
// and its log stops going there, until no live task holds the capability. ERR_NOT_FOUND where the kernel reads no console
// (x86's COM1 is lent by its ports); ERR_BUSY while the console is lent or another channel stands. Its first argument is
// the channel's index (ABI 47, 100004-KRN-0378): 0 the console, 1 the H5's UART1, which shares the console's page and
// which the kernel opens once (bus gate, reset, pins PG6 to PG9; ERR_IO unless APB2 is the 24 MHz oscillator undivided)
// with FIFOs and RTS/CTS on at 115 200 8N1; ERR_NOT_FOUND on any other board or index. The kernel's log never goes there.
pub const PLATFORM_CONSOLE: usize = 17;
// The boot volume the loader read into memory (ABI 36, 352-KRN-0268): a read-only memory object over the loader's own
// pages, as many bytes as BootInfo.live_volume_len rounded up to a page; ERR_NOT_FOUND when the system did not start
// from an El Torito entry, or the loader could not read it.
pub const PLATFORM_BOOT_VOLUME: usize = 18;
// As PLATFORM_MMIO, but pages other nodes' registers share are lent too, whole and once: ERR_BUSY after (ABI 41,
// 100004-KRN-0303). init asks so only where every sharer is the same USB block's.
pub const PLATFORM_MMIO_WITH_SHARERS: usize = 19;
// A read-only copy of the flattened device tree the firmware handed over, ERR_NOT_FOUND without one (ABI 43,
// 100004-KRN-0305): what a node's properties say beyond its registers and lines (a PHY's address, delays, a MAC address).
pub const PLATFORM_DEVICE_TREE: usize = 20;
// The boot screen as a DMA region, ERR_NOT_FOUND unless the kernel made it (ABI 44, 100004-KRN-0321): with no screen from
// the firmware and the H616's display blocks, one frame of MADE_SCREEN below 4 GiB, which PLATFORM_FRAMEBUFFER gives too.
pub const PLATFORM_SCREEN_DMA: usize = 21;
// Node index: a CAP_KIND_NODE capability, with which NODE_UPDATE writes that node's registers and no other's, under the
// kernel's other rules; ERR_NOT_FOUND past the last node (ABI 59, 100004-KRN-0464).
pub const PLATFORM_NODE: usize = 22;
pub const MADE_SCREEN: (usize, usize) = (1920, 1080);
// The platform's devices outside PCI (100000-KRN-0171): the device tree's enabled nodes that have registers on the CPU's
// bus (not the memory, the interrupt controller and the PCI host the kernel drives), or on a board without a tree the
// same records the kernel makes from the ACPI tables (its UART, PL031, pin controllers and TPM).
pub const NODE_REGS: usize = 4; // register ranges a record keeps
pub const NODE_LINES: usize = 4; // interrupt lines a record keeps
pub const NODE_COMPATIBLE: usize = 40; // bytes of its first compatible string, NUL-padded; a longer one is cut
pub const PLATFORM_NODES_MAX: usize = 128;
pub const NODE_CONSOLE: u32 = 1; // the console (`stdout-path`, the SPCR): the kernel's lines go there until it is lent
pub const NODE_MORE: u32 = 2; // it has more register ranges or lines than the record keeps
#[derive(Clone, Copy)] #[repr(C)]
pub struct PlatformNode {
    pub compatible: [u8; NODE_COMPATIBLE],
    pub flags: u32,
    pub reg_count: u8,
    pub line_count: u8,
    pub reserved: u16,
    pub regs: [[u64; 2]; NODE_REGS], // base and size, as the CPU sees them
    pub lines: [u32; NODE_LINES], // aarch64: SPI numbers (line n is GIC interrupt 32 + n)
}
impl PlatformNode {
    pub const EMPTY: PlatformNode = PlatformNode { compatible: [0; NODE_COMPATIBLE], flags: 0, reg_count: 0, line_count: 0, reserved: 0, regs: [[0; 2]; NODE_REGS], lines: [0; NODE_LINES] };
    /// Its first compatible string, without the padding.
    pub fn compatible(&self) -> &[u8] { &self.compatible[..self.compatible.iter().position(|&b| b == 0).unwrap_or(NODE_COMPATIBLE)] }
}
#[derive(Clone, Copy)] #[repr(C)]
pub struct PlatformNodes { pub count: u32, pub left_out: u32 } // left_out: nodes past PLATFORM_NODES_MAX
// DEVICE_FIND: arg1 = PCI class code (class<<16|subclass<<8|interface), arg2 = mask, msg[0] = n-th match, msg[1] = PCI
// vendor | device << 16 to match as well (0: any); result = device index.

// TASK_LIST fills an array of TaskInfo (arg1 = address, arg2 = capacity) and returns the count.
#[derive(Clone, Copy)] #[repr(C)] pub struct TaskInfo { pub pid: u64, pub name: [u8; NAME_MAX], pub state: [u8; 8], pub cpu: u32, pub focus: u8, pub service: u8, pub screen: u8, pub reserved: u8, pub runs: u64, pub ticks: u64, pub calls: u64, pub quota_tasks: u16, pub used_tasks: u16, pub quota_endpoints: u16, pub used_endpoints: u16 }
// FAULTS fills an array of FaultInfo (arg1 = address, arg2 = capacity) and returns the count.
#[derive(Clone, Copy, Default)] #[repr(C)] pub struct FaultInfo { pub pid: u64, pub cpu: u64, pub vector: u64, pub error: u64, pub rip: u64, pub address: u64 }
// FOCUS: arg1 = PID (0 = the caller), arg2 = 1 to keep the task's buffered console output; result = PID.
// The caller becomes the focus owner: focus returns to it when the focused task exits or on an attention key.
// NOTICE: 0 if none, else PID | NOTICE_EXITED (the focused task exited), PID | NOTICE_FRONT (the task in front started it
// in its place, SPAWN_FOREGROUND) or PID (sent to the background).
pub const NOTICE_EXITED: usize = 1 << 63;
pub const NOTICE_FRONT: usize = 1 << 62; // issue 160

// Input events: one word per key press or release, queued per task (64, oldest dropped). The kernel stores and routes
// them; decoding and layouts live in ring 3 (ps2_kbd, the shell's UART decoder).
// bits 0-7: legacy byte for READ_KEY (raw scancode or UART byte; 0: none; in an absolute pointer event, its horizontal steps) · 8-23: key (KEY_*; 0: not decoded) ·
// 24-31: modifiers (MOD_*) · 32: pressed · 40-63: Unicode character from the active layout (0: none).
// INPUT_EVENT: arg1/arg2 = legacy bytes for an application / the focus owner, msg[0] = attention, msg[1]/msg[2] = full
// event words for them (0: an event carrying only the byte). Result: how many more events the queue it went to takes, 0
// when the next one drops its oldest; INPUT_ROOM_ALL where no queue takes any, as with attention or no program in front.
// No byte and no word, without attention: nothing is sent and nobody woken, the answer is of the program in front (ABI 61).
pub const INPUT_ROOM_ALL: usize = 1 << 16;
pub const KEY_CHAR: u16 = 1; // a key that produced `ch`
pub const KEY_ENTER: u16 = 2; pub const KEY_ESC: u16 = 3; pub const KEY_TAB: u16 = 4; pub const KEY_BACKSPACE: u16 = 5;
pub const KEY_UP: u16 = 6; pub const KEY_DOWN: u16 = 7; pub const KEY_LEFT: u16 = 8; pub const KEY_RIGHT: u16 = 9;
pub const KEY_HOME: u16 = 10; pub const KEY_END: u16 = 11; pub const KEY_PAGE_UP: u16 = 12; pub const KEY_PAGE_DOWN: u16 = 13;
pub const KEY_INSERT: u16 = 14; pub const KEY_DELETE: u16 = 15;
pub const KEY_F1: u16 = 16; // F1..F12 = 16..27
pub const KEY_SHIFT: u16 = 28; pub const KEY_CTRL: u16 = 29; pub const KEY_ALT: u16 = 30; pub const KEY_CAPS_LOCK: u16 = 31;
// PrintScreen (E0 37 from a PC keyboard, HID usage 0x46), for a screenshot key (ABI 15, 000-KRN-0149).
pub const KEY_PRINT_SCREEN: u16 = 33;
// Volume up, down and mute: an IR remote's (sunxi_ir, 100004-DRV-0124) or a keyboard's consumer keys, for whoever holds
// audio.wit's set-volume to act on (ABI 44, 100004-KRN-0322).
pub const KEY_VOLUME_UP: u16 = 34; pub const KEY_VOLUME_DOWN: u16 = 35; pub const KEY_MUTE: u16 = 36;
// A device's menu key: a phone's Power held (pmic_keys), a remote's or a keyboard's Menu key; no character, routed as
// the other keys, not as attention (ABI 47, 100005-KRN-0382).
pub const KEY_MENU: u16 = 37;
// A pointer event (issue 156): the modifier byte holds the buttons (POINTER_*), the character field the movement:
// bits 0-8 dx, 9-17 dy (both signed, dy grows downwards), 18-21 the wheel (signed, positive: towards the user).
pub const KEY_POINTER: u16 = 32;
pub const POINTER_LEFT: u8 = 1; pub const POINTER_RIGHT: u8 = 2; pub const POINTER_MIDDLE: u8 = 4;
pub fn pointer_event(buttons: u8, dx: i32, dy: i32, wheel: i32) -> usize {
    let field = (dx.clamp(-256, 255) as u32 & 0x1FF) | (dy.clamp(-256, 255) as u32 & 0x1FF) << 9 | (wheel.clamp(-8, 7) as u32 & 0xF) << 18;
    input_event(0, KEY_POINTER, buttons, true, field)
}
/// (buttons, dx, dy, wheel) of a pointer event.
pub fn pointer_fields(event: usize) -> (u8, i32, i32, i32) {
    let field = event_char(event);
    let signed = |value: u32, bits: u32| ((value << (32 - bits)) as i32) >> (32 - bits);
    (event_mods(event), signed(field & 0x1FF, 9), signed(field >> 9 & 0x1FF, 9), signed(field >> 18 & 0xF, 4))
}
// A relative pointer event's horizontal wheel (211-DRV-0018: a trackpad's three-finger swipe): bits 34-37 of the event,
// signed, positive to the right, where an absolute event keeps its wheel. Zero in every event made before; consumers that
// do not read it see an ordinary pointer event.
pub fn pointer_scroll(buttons: u8, dx: i32, dy: i32, wheel: i32, across: i32) -> usize {
    pointer_event(buttons, dx, dy, wheel) | (across.clamp(-8, 7) as usize & 0xF) << 34
}
/// The horizontal wheel steps of a pointer event, relative or absolute (0 in an event made without them).
pub fn pointer_across(event: usize) -> i32 {
    let steps = if event & POINTER_ABSOLUTE != 0 { event & 0xF } else { (event >> 34) & 0xF };
    (steps as i32) << 28 >> 28
}
// An absolute pointer event (issue 161): a pointer event with POINTER_ABSOLUTE set carries a position instead of the
// movement — x in bits 0-11 and y in bits 12-23 of the character field — and the wheel in bits 34-37 (signed). In the
// kernel's input queues the position is a share of the screen, 0 to POINTER_SCALE - 1 from the left and top edges (a
// tablet: the host's pointer in a virtual machine); in a window's queue it is a cell of a text window's content (issue
// u001) or a pixel of a pixel window's (window.wit 2.0, 205-KRN-0394).
pub const POINTER_ABSOLUTE: usize = 1 << 33;
pub const POINTER_SCALE: usize = 4096;
pub fn pointer_absolute(buttons: u8, x: usize, y: usize, wheel: i32) -> usize {
    let field = (x.min(POINTER_SCALE - 1) | y.min(POINTER_SCALE - 1) << 12) as u32;
    input_event(0, KEY_POINTER, buttons, true, field) | POINTER_ABSOLUTE | (wheel.clamp(-8, 7) as usize & 0xF) << 34
}
// An absolute event's horizontal wheel steps (211-KRN-0150): bits 0-3 of the byte field, signed, positive to the right;
// zero in every event pointer_absolute makes, so its callers and pointer_absolute_fields are unchanged (ABI 15).
pub fn pointer_absolute_scroll(buttons: u8, x: usize, y: usize, wheel: i32, across: i32) -> usize {
    pointer_absolute(buttons, x, y, wheel) | (across.clamp(-8, 7) as usize & 0xF)
}
/// (buttons, x, y, wheel) of an absolute pointer event; None for any other event.
pub fn pointer_absolute_fields(event: usize) -> Option<(u8, usize, usize, i32)> {
    if event_key(event) != KEY_POINTER || event & POINTER_ABSOLUTE == 0 { return None; }
    let field = event_char(event) as usize;
    Some((event_mods(event), field & 0xFFF, field >> 12 & 0xFFF, (((event >> 34 & 0xF) as i32) << 28) >> 28))
}
pub const MOD_SHIFT: u8 = 1; pub const MOD_CTRL: u8 = 2; pub const MOD_ALT: u8 = 4; pub const MOD_CAPS: u8 = 8;
pub const INPUT_QUEUE: usize = 64;
pub const fn input_event(byte: u8, key: u16, mods: u8, pressed: bool, ch: u32) -> usize {
    byte as usize | (key as usize) << 8 | (mods as usize) << 24 | (pressed as usize) << 32 | ((ch & 0xFF_FFFF) as usize) << 40
}
pub const fn event_byte(event: usize) -> u8 { event as u8 }
pub const fn event_key(event: usize) -> u16 { (event >> 8) as u16 }
pub const fn event_mods(event: usize) -> u8 { (event >> 24) as u8 }
pub const fn event_pressed(event: usize) -> bool { event >> 32 & 1 != 0 }
pub const fn event_char(event: usize) -> u32 { (event >> 40) as u32 }
// CONSOLE_READ / TASK_LOGS: arg1 = PID, msg[0] = buffer address, msg[1] = length; drains and returns the byte count.
// After the last focused or screenless (console) program exited, both drain its unread console output.
// CPU_INFO: arg1 = CPU index; result = APIC id, arg2 = online, msg[2] = timer ticks. KERNEL_HEAP: result = used,
// arg2 = free, msg[2] = 1 if a test allocation was fully released.
// Block device protocol: idl/block.wit (bindings in mind::idl::block).
pub const BLOCK_SECTOR: usize = 512;
pub const BLOCK_MAX_SECTORS: usize = 128;
// Audio protocol: idl/audio.wit (bindings in mind::idl::audio).
// Speech synthesis: idl/tts.wit. init: idl/init.wit.
pub const AUDIO_RATE: usize = 48_000;

// STAT (observe or control privilege): arg1 = class, arg2 = buffer, msg[0] = capacity in bytes, msg[1] = argument
// (a PID for VMAP and CAPS), msg[2] = the first record to write (0: from the start; issue 171: callers page through any
// number). The buffer receives a StatHeader and then up to (capacity - header) / record_size records from that one on;
// the result is the number written, `total` says how many exist. Copies are bounded by the kernel's tables.
// Nothing returned is authority: endpoint indices are labels no system call accepts, and no task memory contents or
// physical addresses of task memory are exported (MC-10.2).
pub const SYSCALL_STAT: usize = 51;
// SCHED_SET (the task's lifecycle owner, or process control): arg1 = PID, arg2 = budget in microseconds per period
// (0: no limit), msg[0] = period in microseconds (>= 10 000), msg[1] = band (BAND_*, or BAND_KEEP; changing the band
// needs process control or the platform/restart privilege). A task that spent its budget waits for its next period;
// a ready task of band 0 always runs before one of band 1 (MC-5.1-5.5). Budgets are enforced at the end of each 10 ms slice.
pub const SYSCALL_SCHED_SET: usize = 52;
// DEVICE_CONFIG: arg1 = an MMIO or port capability over a BAR of a PCI function, arg2 = offset (< 256) -> the
// configuration dword at that offset (aligned down to 4) of that function; read only (drivers find their capabilities).
// With the platform privilege as arg1, msg[0] = device index: any device, without enabling it (init's inventory).
pub const SYSCALL_DEVICE_CONFIG: usize = 54;
// REBOOT (process control, or the restart privilege: init, for a service that may ask it, 351-KRN-0022): stops all CPUs
// and resets the machine: the ACPI reset register (FADT), else port 0xCF9,
// else the 8042 controller, else a triple fault; on aarch64 PSCI SYSTEM_RESET. arg1 = REBOOT_POWER_OFF turns the
// machine off instead (aarch64: PSCI SYSTEM_OFF, issue 203; x86: ACPI S5 from the DSDT, 000-KRN-0080, ERR_INVALID
// when the tables name none). It does not return when it works.
pub const SYSCALL_REBOOT: usize = 55;
// BOOT_CONFIRM (platform privilege: init, before it drops it): the boot is good. On a trial boot the kernel no longer
// restarts the machine at the deadline; writing the confirmed boot record is the updater's (351-UPD-0007, 0008).
// -> 1 if the boot was on trial, 0 if not (ABI 4, 351-KRN-0014).
pub const SYSCALL_BOOT_CONFIRM: usize = 60;
// FIRMWARE_VARIABLE (a CAP_KIND_FIRMWARE privilege in arg1; ABI 4, 351-KRN-0027): arg2 = FIRMWARE_GET or FIRMWARE_SET,
// msg[0] = a buffer in the caller's memory, msg[1] = its length (at most FIRMWARE_BUFFER): the GUID (16 bytes), the
// attributes (u32), the name's length in UTF-16 units without the terminator (u16), the data's length (u32), then
// the name (UTF-16LE) and the data. GET writes the attributes, the data's length and the data back in place and
// returns the length; ERR_NOT_FOUND for a variable not set, or a firmware without runtime variable services;
// ERR_INVALID with the needed length in arg2 when the data does not fit; ERR_RIGHTS when the firmware refuses a write.
pub const SYSCALL_FIRMWARE_VARIABLE: usize = 61;
pub const FIRMWARE_GET: usize = 0;
pub const FIRMWARE_SET: usize = 1;
pub const FIRMWARE_BUFFER: usize = 65536; // room for a signed dbx update (351-KRN-0028)
pub const FIRMWARE_HEADER: usize = 26;
// The mark of a run that has not ended well (000-KRN-0076): a firmware variable init sets at boot and clears a minute
// after READY, and the kernel clears at a reboot or power-off a task asked for. Found at boot, the last run stopped early
// (a freeze the watchdog reset, a cut power), and init starts safely. GUID {444E494D-4F43-4552-8076-52554E4D4152}.
pub const RUN_MARK_GUID: [u8; 16] = [0x4D, 0x49, 0x4E, 0x44, 0x43, 0x4F, 0x52, 0x45, 0x80, 0x76, 0x52, 0x55, 0x4E, 0x4D, 0x41, 0x52];
pub const RUN_MARK_NAME: &str = "MindCoreRun";
// The loader's lines, as it showed them (213-KRN-0262): a volatile variable of RUN_MARK_GUID's vendor, written as it
// leaves boot services, which the kernel copies into its log; UTF-8 lines, at most LOADER_LINES_MAX bytes.
pub const LOADER_LINES_NAME: &str = "MindCoreLoaderSaid";
pub const LOADER_LINES_MAX: usize = 2048;
// The kernel's record of a run it stopped on a fault of its own (801-KRN-0261), or of a trial it restarted at its
// deadline (801-KRN-0265): a non-volatile variable of RUN_MARK_GUID's vendor, FAULT_RECORD_VERSION, the run's slot
// (BOOT_SLOT_*), its kind (FAULT_*), then the report's first line in UTF-8, at most FAULT_RECORD_TEXT bytes. The next
// boot's kernel names it and leaves it; init reads it, deletes it and answers it as init.wit 1.14's `last-fault`.
pub const FAULT_RECORD_NAME: &str = "MindCoreFault";
pub const FAULT_RECORD_VERSION: u8 = 1;
pub const FAULT_RECORD_TEXT: usize = 160;
pub const FAULT_PANIC: u8 = 1;
pub const FAULT_EXCEPTION: u8 = 2;
pub const FAULT_INIT_EXITED: u8 = 3;
pub const FAULT_UNEXPECTED: u8 = 4;
pub const FAULT_DEADLINE: u8 = 5; // a trial not confirmed by its deadline, which the kernel restarted (801-KRN-0265)
// TEXT_WRITE (a CAP_KIND_TEXT writer in arg1; ABI 9, 000-KRN-0094): msg[0] = bytes, msg[1] = their length; appends what
// fits of them (at most TEXT_QUEUE queued) to the task's text input and returns the count, 0 when it is full. With the
// CAP_KIND_CONSOLE writer (ABI 29) the bytes queue for the console instead, ERR_PEER once its channel ended. With
// TEXT_CLOSE in arg2 and every byte taken, the input ends after them. ERR_PEER when the task ended, ERR_INVALID once
// closed, ERR_RIGHTS without the writer.
pub const SYSCALL_TEXT_WRITE: usize = 62;
// TEXT_READ (the task itself): arg1 = buffer, arg2 = its length → the bytes queued, up to it; 0 at the end, which comes
// once the input was closed or no writer is left. With nothing queued yet it waits up to TEXT_WAIT_MS for bytes, a
// close or any input event and answers ERR_BUSY: the caller asks again. ERR_NOT_FOUND for a task started without one.
pub const SYSCALL_TEXT_READ: usize = 63;
// TEXT_READ of the console channel (ABI 29, 100000-KRN-0222): msg[0] = its CAP_KIND_CONSOLE handle (0: the task's own
// input), the same wait and answers; with TEXT_NOWAIT in msg[1], ERR_BUSY at once when nothing came.
pub const TEXT_NOWAIT: usize = 1;
// WORKER_START (262-KRN-0163, ABI 18): arg1 = the worker's argument word, arg2 = its stack in bytes (0: what the
// program's ELF asks; more than STACK_MAX_BYTES: ERR_INVALID), msg[2] = address of a Grant array, msg[3] = grant count
// -> PID. The worker runs the caller's own program in an address space of its own, with exactly the granted
// capabilities (copied or moved as at SPAWN; never a privilege), on another CPU while one is free. Only a task started
// with SPAWN_WORKERS may (else ERR_RIGHTS); at most one live worker per online CPU and two on one (ABI 46), each counted in the caller's task
// quota (ERR_LIMIT). Its image, stack and memory are charged to the caller; it ends when the caller ends.
pub const SYSCALL_WORKER_START: usize = 64;
// RANDOM (100000-KRN-0279): msg[0..4] = 32 bytes of the kernel's generator, result = 32; ERR_NOT_FOUND while it has no
// seed (FEATURE_SEEDED clear). Any task may call it; libmind::random takes it where the CPU has no RDRAND or RNDR.
pub const SYSCALL_RANDOM: usize = 65;
// NODE_UPDATE (platform privilege, or that node's CAP_KIND_NODE; 100004-KRN-0305): arg1 = node index, arg2 = byte offset in its first range (4-aligned),
// msg[0] = mask, msg[1] = value -> the register read back after its mask bits were set to the value's. ERR_RIGHTS in a
// range lent to a driver, over RAM or the kernel's own registers; each write is logged. init's clocks, resets and pins.
pub const SYSCALL_NODE_UPDATE: usize = 66;
// CONSOLE_RATE (ABI 47, 100004-KRN-0378): arg1 = a CAP_KIND_CONSOLE handle, arg2 = the rate in baud, 0 to keep it. For the
// second channel the kernel waits for its transmitter to empty, sets the divisor of its 24 MHz clock when the rate is
// within 2 % (ERR_INVALID otherwise) and leaves 8N1; ERR_IO when the UART stays busy. The console (index 0) takes 0 alone.
// Either way the reply's arg2 holds the overruns of its line and msg[2] the bytes lost past its receive ring since it opened.
pub const SYSCALL_CONSOLE_RATE: usize = 67;
// THREAD_POINTER (ABI 50, 650-KRN-0354): arg2 = TLS_SET sets the calling context's user thread pointer to arg1
// (FS.base on x86_64, where arg1 >= 1 << 47 answers ERR_INVALID; TPIDR_EL0 on aarch64) and returns arg1;
// arg2 = TLS_GET (with arg1 = 0) reads and returns the current thread pointer. Saved and restored on every switch.
pub const SYSCALL_THREAD_POINTER: usize = 68;
pub const TLS_SET: usize = 0;
pub const TLS_GET: usize = 1;
// THREAD_START (ABI 51, 650-KRN-0355): arg1 = entry, arg2 = 16-byte aligned user stack top, msg[0] = argument (passed in
// rdi/x0; the thread's own mailbox address USER_MAILBOX + index * 4096 is passed in rsi/x1 and returned in arg2),
// msg[1] = initial thread pointer, msg[2] = 0 or 4-byte aligned clear_tid u32 address (zeroed and woken on THREAD_EXIT),
// msg[3] = 0 -> thread ID. Shares the task's address space, capabilities and memory/CPU quotas; up to THREADS_MAX live
// threads per task (initial thread included). A fault in any thread terminates the whole task (MC-6.1).
pub const SYSCALL_THREAD_START: usize = 69;
// THREAD_EXIT (ABI 51, 650-KRN-0355): arg1 = 0 -> ends the calling thread (or the task if it is the last live thread).
pub const SYSCALL_THREAD_EXIT: usize = 70;
// FUTEX_WAIT (ABI 51, 650-KRN-0355): arg1 = 4-byte aligned readable user u32 address, arg2 = expected u32,
// msg[0] = timeout in nanoseconds (0: none) -> 0 when woken, ERR_BUSY if *arg1 != expected, ERR_TIMEOUT on expiry.
pub const SYSCALL_FUTEX_WAIT: usize = 71;
// FUTEX_WAKE (ABI 51, 650-KRN-0355): arg1 = 4-byte aligned readable user u32 address, arg2 = max waiters -> woken count.
pub const SYSCALL_FUTEX_WAKE: usize = 72;
pub const THREADS_MAX: usize = 64;
// MEM_PROTECT (ABI 52, 264-KRN-0357): arg1 = page-aligned address in the caller's heap/mapping window, arg2 = page-aligned
// byte length (> 0), msg[0] = PROT_* -> 0. PROT_WRITE | PROT_EXEC is always refused with ERR_RIGHTS (MC-3.3 W^X).
pub const SYSCALL_MEM_PROTECT: usize = 73;
// MEM_DISCARD (ABI 55, 000-KRN-0431): arg1 = page-aligned address in one lazy range, arg2 = page-aligned byte length (> 0) -> 0.
// The range stays and reads as zeroes again; its frames go back and leave the task's quota.
pub const SYSCALL_MEM_DISCARD: usize = 74;
// UD_ENTRY (ABI 56, 000-KRN-0430, x86_64 only): arg1 = an address in the task's runtime (SPAWN_RUNTIME), or 0 -> 0. Then
// an invalid opcode outside the runtime copies the thread's 22 saved words (r15 to rax, vector, error, rip, cs, rflags,
// rsp, ss) to UD_SAVE_OFFSET in the thread's mailbox page and resumes the thread at arg1 with that page's address plus
// UD_SAVE_OFFSET in rdi, its stack pointer unchanged and rflags 0x202; one inside the runtime ends the task as ever.
pub const SYSCALL_UD_ENTRY: usize = 75;
pub const UD_SAVE_OFFSET: usize = 2048;
// DMA_SYNC (ABI 60, 205-KRN-0476): arg1 = address, arg2 = bytes (1 to DMA_SYNC_MAX) in one mapping of the caller's made with
// MEM_MAP_CACHED, msg[0] = DMA_TO_DEVICE or DMA_FROM_DEVICE -> 0, else ERR_INVALID. On a coherent bus nothing more is done.
// TO_DEVICE writes the range's cache lines back: before the device reads it. FROM_DEVICE writes them back and drops them:
// before the device writes there, or an old line may be written over its data later, and again before the CPU reads
// that, as it may have fetched lines meanwhile. Lines have 64 bytes: what the device writes begins and ends on one.
pub const SYSCALL_DMA_SYNC: usize = 76;
pub const DMA_TO_DEVICE: usize = 1;
pub const DMA_FROM_DEVICE: usize = 2;
pub const DMA_SYNC_MAX: usize = 256 * 1024;
pub const PROT_NONE: usize = 0;
pub const PROT_READ: usize = 1;
pub const PROT_WRITE: usize = 2;
pub const PROT_EXEC: usize = 4;
// A worker's info page holds at WORKER_OFFSET its index (1, 2, ...; 0 in a task that is no worker), then its argument
// word, a u64 each.
pub const WORKER_OFFSET: usize = 3584;
// A task's info page holds at TLS_OFFSET its ELF PT_TLS template (ABI 50, 650-KRN-0354); memsz is 0 without PT_TLS.
pub const TLS_OFFSET: usize = 3600;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)] #[repr(C)]
pub struct TlsTemplate { pub vaddr: u64, pub filesz: u64, pub memsz: u64, pub align: u64 }
pub const TEXT_CLOSE: usize = 1;
pub const TEXT_QUEUE: usize = 4096;
pub const TEXT_WAIT_MS: u64 = 1000;
pub const REBOOT_POWER_OFF: usize = 1;
pub const BAND_SYSTEM: usize = 0; // init and services: their reserve survives application overload
pub const BAND_APPLICATION: usize = 1;
pub const BAND_KEEP: usize = 0xFF;
pub const STAT_VERSION: u32 = 2; // 2: the fields of issue 075 appended
pub const STAT_TASKS: usize = 1;
pub const STAT_CPUS: usize = 2;
pub const STAT_MEMORY: usize = 3;
pub const STAT_PHYSMAP: usize = 4;
pub const STAT_VMAP: usize = 5;
pub const STAT_CAPS: usize = 6;
pub const STAT_ENDPOINTS: usize = 7;
pub const STAT_IRQS: usize = 8;
pub const STAT_DEVICES: usize = 9;
// The kernel's lines for the system log, the last STAT_LINES (000-KRN-0286): `msg[1]` is the first sequence number wanted,
// so a reader drains nothing and sees what it missed as a gap in the numbers.
pub const STAT_KERNEL_LINES: usize = 10;
pub const STAT_LINES: usize = 32; // a grant's burst of lines within logd's look, 5 s (100004-KRN-0309)
pub const STAT_LINE_BYTES: usize = 496;
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatHeader { pub version: u32, pub record_size: u32, pub count: u32, pub total: u32 }
// What a task waits for (StatTask.wait); wait_on is the endpoint index, IRQ line or the server's PID.
pub const WAIT_NONE: u8 = 0; pub const WAIT_SEND: u8 = 1; pub const WAIT_RECEIVE: u8 = 2; pub const WAIT_REPLY: u8 = 3;
pub const WAIT_SLEEP: u8 = 4; pub const WAIT_IRQ: u8 = 5; pub const WAIT_FLUSH: u8 = 6; pub const WAIT_EXITED: u8 = 7; pub const WAIT_RUNNING: u8 = 8; pub const WAIT_FUTEX: u8 = 9;
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatTask {
    pub pid: u64, pub parent: u64, pub name: [u8; NAME_MAX], pub wait: u8, pub cpu: u8, pub service: u8, pub screen: u8, pub wait_on: u32,
    pub run_ns: u64, pub runs: u64, pub ticks: u64, pub calls: u64, pub sends: u64, pub receives: u64, pub started_ns: u64,
    pub heap_bytes: u64, pub heap_blocks: u32, pub caps: u32, pub shared_bytes: u64, pub retained_bytes: u64,
    pub image_bytes: u64, pub stack_bytes: u64, pub screen_bytes: u64,
    pub quota_tasks: u16, pub used_tasks: u16, pub quota_endpoints: u16, pub used_endpoints: u16, pub band: u8, pub throttled: u8, pub focus: u8, pub reserved: u8,
    pub budget_ns: u64, pub period_ns: u64,
    pub kernel_bytes: u64, // the task record, context, mailbox, info and exit pages, page tables, the capability table: in the frame pool, charged to its payers (171-KRN-0032)
    pub memory_quota: u64, pub memory_used: u64, // private memory of the task and its live descendants (issue 150)
}
// `xsave`: the state components saved per task with XSAVE (XCR0: 1 x87, 2 SSE, 4 AVX, 0xE0 AVX-512, 0x60000 AMX), 0 with
// FXSAVE (issue 153, 174-KRN-0037). On aarch64: 1, FP/SIMD (V0-V31, FPCR, FPSR; 250-KRN-0056).
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatCpu { pub apic_id: u32, pub online: u32, pub ticks: u64, pub busy_ns: u64, pub idle_ns: u64, pub interrupts: u64, pub switches: u64, pub current_pid: u64, pub xsave: u64 }
// Task memory (bytes) by category, the kernel arena, the frame pool and the global limits. `largest_free` is searched for (trial allocations) only when
// msg[1] = 1 asks for it, 0 otherwise; `shared` is memory of other owners mapped by tasks.
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatMemory {
    pub arena: u64, pub used: u64, pub free: u64, pub images: u64, pub stacks: u64, pub task_pages: u64, pub screens: u64,
    pub heaps: u64, pub objects: u64, pub dma: u64, pub dma_limit: u64, pub objects_limit: u64, pub tasks: u64, pub endpoints: u64,
    pub largest_free: u64, pub page_tables: u64, pub shared: u64, pub tasks_limit: u32, pub endpoints_limit: u32,
    pub frames: u64, pub frames_free: u64, // the frame pool for task memory (issue 150): images, stacks, screens, heaps, objects
}
// Physical layout: firmware memory map entries (kind = UEFI memory type) and the platform layout (kind >= PHYS_PLATFORM).
pub const PHYS_PLATFORM: u32 = 0x100; pub const PHYS_ARENA: u32 = 0x100; pub const PHYS_FRAMEBUFFER: u32 = 0x101;
pub const PHYS_BOOT_IMAGE: u32 = 0x102; pub const PHYS_AP_TRAMPOLINE: u32 = 0x103; pub const PHYS_PCI_BAR: u32 = 0x104; pub const PHYS_KERNEL: u32 = 0x105;
// DMA regions are not listed: they are mapped into a driver, and physical addresses of task memory are never exported.
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatPhys { pub kind: u32, pub index: u32, pub start: u64, pub pages: u64 }
// Address-space regions of a task (VMAP).
pub const REGION_IMAGE: u32 = 1; pub const REGION_STACK: u32 = 2; pub const REGION_SCREEN: u32 = 3; pub const REGION_INFO: u32 = 4;
pub const REGION_MAILBOX: u32 = 5; pub const REGION_EXIT: u32 = 6; pub const REGION_HEAP: u32 = 7; pub const REGION_SHARED: u32 = 8; pub const REGION_DEVICE: u32 = 9;
pub const REGION_GUARD: u32 = 10; // unmapped on purpose (below the stack); no rights
pub const REGION_READ: u32 = 1; pub const REGION_WRITE: u32 = 2; pub const REGION_EXECUTE: u32 = 4;
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatRegion { pub start: u64, pub size: u64, pub kind: u32, pub flags: u32 }
// `endpoint`: the endpoint index of an endpoint capability (a label, as in StatEndpoint), 0 for other kinds.
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatCap { pub slot: u32, pub generation: u32, pub kind: u32, pub rights: u32, pub size: u64, pub badge: u32, pub endpoint: u32, pub node: u64, pub parent: u64 }
// A holder (`server`, `holder`) is the task with the most recently derived copy of the capability: a driver rather than
// init, which keeps the copies it granted; `holders` counts the tasks holding one. `irq`: the line bound, 0 if none.
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatEndpoint { pub index: u32, pub receivers: u32, pub waiting_senders: u32, pub waiting_receivers: u32, pub creator: u64, pub messages: u64, pub busy: u64, pub timeouts: u64,
    pub server: u64, pub holders: u32, pub irq: u32 }
// `endpoints`: every endpoint bound to the line (0: none); `endpoint` is the first (issue 159).
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatIrq { pub line: u32, pub endpoint: u32, pub masked: u32, pub holders: u32, pub holder: u64, pub count: u64, pub endpoints: [u32; IRQ_SHARERS] }
// `location`: bus << 8 | device << 3 | function; `io_bars`: bit i set if BAR i is an I/O port range.
#[derive(Clone, Copy, Default, Debug)] #[repr(C)] pub struct StatDevice { pub class: u32, pub irq: u32, pub bar_sizes: [u64; 6], pub holder: u64, pub location: u32, pub io_bars: u32 }
// One kernel line: its sequence number from the boot, its length and its text (ASCII, no newline).
#[derive(Clone, Copy)] #[repr(C)] pub struct StatLine { pub seq: u64, pub len: u32, pub reserved: u32, pub text: [u8; STAT_LINE_BYTES] }
