#![no_std]
#![no_main]
#[path = "../../common/a733_mmc.rs"]
mod a733_mmc;
#[path = "../../common/a733_audio.rs"]
mod a733_audio;
#[path = "../../common/a733_twi.rs"]
mod a733_twi;
mod r_pio;
#[path = "../../common/a733_sdio.rs"]
mod a733_sdio;
#[path = "../../common/a733_rails.rs"]
mod a733_rails;
#[path = "../../common/a733_display.rs"]
mod a733_display;
#[path = "../../common/a733_gmac.rs"]
mod a733_gmac;
#[path = "../../common/a733_npu.rs"]
mod a733_npu;
#[path = "../../common/a733_ve.rs"]
mod a733_ve;
// init: holds the bootstrap authority (platform privilege) and is the only place with service policy:
// which boot services start, in which order, and exactly which capabilities each one receives. After boot it keeps
// each service's capabilities for restarts and gives up the platform privilege (MC-3.12). As the lifecycle owner it
// restarts failed services within a budget and serves idl/init.wit: start, list, stop and restart services, stop an
// application.
#[path = "../../common/emac_setup.rs"]
mod emac_setup;
#[path = "../../common/sunxi_codec_setup.rs"]
mod sunxi_codec_setup;
#[path = "../../sunxi_ir/src/cir.rs"]
mod cir;
#[path = "../../sunxi_display/src/ccu.rs"]
mod display_ccu;
#[path = "../../common/sunxi_cpu_clock.rs"]
mod sunxi_cpu_clock;
#[path = "../../common/fdt.rs"]
#[allow(dead_code)]
mod fdt;
#[path = "../../common/dwc3_platform.rs"]
mod dwc3_platform;
#[path = "../../common/a733_usb.rs"]
mod a733_usb;
#[path = "../../common/jr510_gauge.rs"]
mod jr510_gauge;
#[path = "../../common/jr510_nodes.rs"]
mod jr510_nodes;
#[path = "../../common/jr510_pmic.rs"]
mod jr510_pmic;
#[path = "../../common/frost_shell.rs"]
mod frost_shell;
#[path = "../../common/sunxi_twi_nodes.rs"]
mod sunxi_twi_nodes;
#[path = "../../common/sunxi_i2c_clients.rs"]
mod sunxi_i2c_clients;
#[path = "../../common/sunxi_spi_nodes.rs"]
mod sunxi_spi_nodes;
#[path = "../../common/sunxi_spi_clients.rs"]
mod sunxi_spi_clients;
#[path = "../../common/sunxi_ths_nodes.rs"]
mod sunxi_ths_nodes;
#[path = "../../common/a733_cpu_clock.rs"]
mod a733_cpu_clock;
// The broker's own reading of a `proxy-only` line (104000-NET-0121), so that init needs no second parser.
#[path = "../../netpolicy/src/mode.rs"]
#[allow(dead_code)]
mod proxy_mode;
mod hardware;
mod power;
mod reports;
mod legacy;
mod nvme_policy;
mod node_restart;
mod safe;
mod services;

use mind::abi::*;
use mind::{abi, nodes};
use mind::dev::cap_info;
use mind::idl::{init as idl_init, netpolicy, vfs, wire};
use mind::ipc::{self, Endpoint};
use mind::partition::{self, Kind, Scheme};
use mind::platform;
use mind::effector::policy::{Action, Ask, Deny, Policy};
use mind::process::{grant, grant_moved, Image, Quota};
use mind::sys::{Error, Result};

const ALL: u8 = CAP_READ | CAP_WRITE | CAP_GRANT;
const RECEIVED: usize = 9; // fixed slot for the buffer of an idl/init.wit call
const INIT_PID: u64 = 1; // the kernel's first task
// What each boot service holds, for `svc` (the grants below, in short).
const HOLDS: [&str; BOOT_IMAGES] = [
    "restart and process control", "observe privilege", "CMOS ports, RTC registers, a read-only I2C client for the HYM8563, or a clock in memory", "ports 0x60, 0x64; IRQ 1 and 12; input",
    "VirtIO input BARs and MSI-X vectors (or IRQs), up to two devices; 24 KiB DMA; input", "framebuffer; display", "ports 0x1F0-0x1F7, 0x3F6", "AHCI registers; 128 KiB DMA",
    "xHCI registers; 1 MiB DMA", "a USB client for mass storage interfaces", "a USB client for HID interfaces; input", "VirtIO block BAR; 128 KiB DMA", "NVMe registers; 128 KiB DMA",
    "8 MiB of memory", "write clients of the block devices", "a USB client for serial converters", "the console UART (COM1's ports, the console's node, or the kernel's console channel) and its line, with link.conf's `uart`", "the serial line's client (a converter's, or the console UART's); a VFS client confined to data/link/; a log reader; an application's loader client", "a write client of its own disk (else of ramdisk#1) and of its copy's when there is one; keystore's client for its own secrets", "pin controller registers; a VFS client", "the embedded controller's two ports (ECDT)",
    "spawn privilege; a VFS client of system/own/ for the programs' own directories; the key service's client for the programs' secrets clients", "HD Audio registers and line, a second function's too; or AC97 ports and IRQ; or the H5's codec and DMA engine pages, init having opened its clocks and analog path; or the A733's I2S4 and DMA engine pages, init having opened their clocks and pins, and a client of sunxi_i2c#2 for its codec's registers; DMA", "an audio client; a read-only scope of models: with the model disk; its quota by its line of data/memory.conf, read at each start", "a VFS client (video/synthetic) and a display client (the camera mark)",
    "network card BAR and MSI-X vector (or ports and IRQ); 160 KiB DMA",
    "RTL8168 BAR2 initially non-mastering; 2 MiB DMA; MSI if available; net endpoint",
    "RTL8852BE BAR2 initially non-mastering; retained 8 MiB disjoint command/RX DMA; read-only VFS; MAC/RX diagnostic, no radio endpoint",
    "RTL8821CE BAR2 initially non-mastering; 1 MiB DMA below 4 GiB; read-only VFS for its firmware; a wlanhw endpoint for wlan; polled, no interrupt",
    "a USB client for Bluetooth controllers; read-only VFS for its patch",
    "Broadcom Wi-Fi BAR0; 512 KiB DMA; its MSI (or INTx line); a read-only VFS client (its microcode); a server endpoint for idl/wlanhw.wit", "the TPM's registers (if the firmware names a TPM)",
    "an RTC client, a VFS client for its own directory, a TPM client that may seal; the device key in memory",
    "its endpoint, which badges its clients; the block store's client that may get, put and publish", "nothing but its endpoint (a test radio)",
    "the radio's client; keystore's client for the station's keys", "clients of the network card drivers and of the Wi-Fi station",
    "network stack clients: minting source and policy control; a VFS client", "the flow of program timed; the RTC's setting client; a VFS client of system/timed", "nothing but its endpoint", "the key service's signer client; RTC and VFS clients", "the key service's client for SSH logins; no network of its own", "its own program client",
    "observe privilege", "read-only scopes of data/models/ and models:; its quota and workers by its line of data/memory.conf, read at each start; with npu-job, the one client of a733_npu",
    "TLS and VFS clients; a network grant; a lifecycle client that may restart the machine; the firmware's variables; a loader client for helpers only",
    "the log to read, sysinfo, the screen to capture and the volumes to read; its private directory; a lifecycle client limited to the owner's policy; a scope of its delivery root to write; only in a mode",
    "RTC; a network grant; TLS without the device certificate; the parser; the gateway; its private directory and data/effector/ to read; only in a mode",
    "the flow of program httpd (its listening grant); a TLS client with the right to the device certificate; the parser; RTC; a read-only scope of data/releases/",
    "the flow of program sshd (its listening grant); keystore's client for its key exchanges' signatures; a writable scope of data/; the shell's client for a remote session",
    "nothing but its endpoint",
    "the Radeon's registers (BAR 5) as the firmware left the device; never stopped by init",
    "the SD slot's controller registers (its device-tree node); read-only unless link.conf says mmc-write",
    "a server endpoint for idl/wlanfm.wit; the Wi-Fi module's SDIO controller registers (the H5's mmc1 node); a reader of data/firmware/",
    "the Zero 3's EMAC registers (its node's page), a DMA region below 4 GiB; init opened its clocks, reset and pins",
    "the A733 GMAC210 MAC registers; 266240 bytes DMA below 4 GiB; net endpoint; polled",
    "the H5's DE2 mixer 0's first 16 KiB and TCON TV's page, back buffers of the GOP's frame; or the H616's DE, HDMI, PHY and TCONs and an 8 MiB region, init having opened their clocks",
    "the H5's CIR page, shared with R_PIO's; input; polled; init opened its clocks, reset and pin",
    "an Allwinner TWI's page (the Zero 3's R_I2C, the H5's TWI0 or the A733's R_TWI2, S_TWI0 and TWI7), init having opened its clock, reset and pins; badged clients; polled",
    "a client of sunxi_i2c badged for the AXP313A at 0x36, read only; its endpoint for pmic.wit",
    "the Zero 3's SPI0 page, init having opened its clocks, reset and pins; badged clients; polled",
    "a client of sunxi_spi badged for the NOR flash on chip select 0, its reads only",
    "the board's thermal sensor page (Zero 3 H616 or A733), init having opened its clocks, reset and syscon bit; polled; on the A733 a restart-only lifecycle client",
    "the POCO C40's SPMI arbiter: its core, read-write channels and EE 0's observer channels; badged clients; polled",
    "a client of spmi_pmic badged for the PON block and GPIO 5, read only; input; the DSI host's page for the backlight; polled",
    "the POCO C40's ssi1 page and GPIO block page (U-Boot opened ssi1's clocks and pins); data/firmware/novatek/ read-only; input; polled",
    "the flow of program unred (its lines and a proxy-only line's loopback listening grant); a TLS client with the right to the device certificate when tls runs; a read-only scope of data/unred/",
    "the flow of program msgd (its listening grant); a TLS client with the right to the device certificate; the parser; a read-only scope of data/msgd/; its private directory in SLOT_OWN",
    "with npu-job only: the A733 NPU's page after init powered, reset and clocked it; its line, SPI 65; a 1076 KiB pool below 4 GiB, its page tables in it; its own endpoint for npu.wit",
    "its wlanfm 1.1 endpoint, for wlan; the A733's SDC1 registers (its radio, after init read its rails and set its clock, pins and WLAN_REG_ON); a read-only scope of data/firmware/aic8800d80; a client of sunxi_i2c#1 for the AXP8191's three rail registers, read only; polled",
    "an LPSS I2C function's BAR0 (registers only), where the ACPI tables put GDIX1002 on it; input",
    "the A733 video engine's decoder page after init powered, reset and clocked it; its line, SPI 49; a 5 MiB pool below 4 GiB; its own endpoint for picture.wit",
    "screen; process control; input; the serial line"];
const CLIENT: u8 = CAP_WRITE | CAP_GRANT;
// Whether the A733's R_PPU gate was off before init powered the NPU, to put it back so at the stop (178-KRN-0341).
static NPU_R_PPU_OFF: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
// a733_npu's pool: 1 MiB for a job's commands, descriptors, coefficients, input and outputs (178-DRV-0172); then 52 KiB
// for the NPU's page tables, which give the core that job's pages alone (178-DRV-0154).
const A733_NPU_POOL_BYTES: usize = 0x10d000;
// DMA buffer sizes of the drivers; the regions are minted once and survive driver restarts.
const SERVICE_QUOTA: u16 = 256; // tasks and endpoints init keeps for the services and their restarts (issue 171)
const AHCI_DMA_BYTES: usize = 128 * 1024; // commands, FIS and a 64 KiB data buffer
const NVME_DMA_BYTES: usize = 128 * 1024; // queues, identify page, PRP list and a 64 KiB data buffer
const VIRTIO_BLK_DMA_BYTES: usize = 128 * 1024; // the virtqueue, request headers and a 64 KiB data buffer
const XHCI_DMA_BYTES: usize = 1024 * 1024; // rings, contexts, scratchpad, a 64 KiB data buffer and a pool of pages (usb_host)
const AUDIO_DMA_BYTES: usize = (33 + 17) * 4096; // playback: 32 buffers + list; capture: 16 buffers + list
const HDA_DMA_BYTES: usize = (32 + 16 + 3) * 4096; // the same rings, two buffer lists, CORB and RIRB (551-DRV-0010)
const NET_DMA_BYTES: usize = 160 * 1024; // two virtqueues (64 KiB) and 48 frame buffers of 2 KiB
const RTL8168_DMA_BYTES: usize = 2 * 1024 * 1024;
const SUN8I_EMAC_DMA_BYTES: usize = 397_312; // 64 TX and 128 RX descriptors and their 2 KiB buffers (100004-DRV-0120)
const RTL8852BE_DMA_BYTES: usize = 8 * 1024 * 1024;
const H616_SCREEN_BYTES: usize = 8 * 1024 * 1024; // sunxi_display on the Zero 3: one 1920x1080 frame of 4 bytes a pixel (100004-DRV-0122)
// sunxi_display's TCON slots on the Zero 3 (100004-DRV-0122): TCON TOP and TCON TV 0.
const SLOT_TCON_TOP: usize = 7;
const SLOT_TCON_TV: usize = 8;
const WIFI_DMA_BYTES: usize = 512 * 1024; // bcm_wifi: the 64-bit descriptor rings and their frame buffers (550-DRV-0025)
const RTL8821CE_DMA_BYTES: usize = 1024 * 1024; // rtw88_wifi: rings and buffers, from the arena below 4 GiB for its 32-bit DMA (550-KRN-0172)
// The Wi-Fi station's slots (550-KRN-0097): the radio's client and keystore's in wlan, wlan's client in netstack (its third card).
const WIFI_RADIO: usize = 2;
const WIFI_KEYS: usize = 3;
const WIFI_CARD: usize = 4;
// The radios wlan may drive: over idl/wlanhw.wit the MacBook Pro's bcm_wifi (550-DRV-0027), the DEXP's rtw88_wifi
// (550-KRN-0172), the Ryzen's rtw89_wifi (213-KRN-0123), else QEMU's stand-in; over idl/wlanfm.wit the H5's bcm_fmac
// (100004-KRN-0318) and the A733's aic8800 (205-KRN-0400); the first that runs.
const RADIOS: [&str; 6] = ["bcm_wifi", "bcm_fmac", "rtw88_wifi", "rtw89_wifi", "aic8800", "wlansim"];
// The FullMAC radios, whose firmware joins: wlan is told with its argument `fullmac` (100004-NET-0103).
const FULLMAC_RADIOS: [&str; 2] = ["bcm_fmac", "aic8800"];
const INPUT_DMA_BYTES: usize = 24 * 1024; // per device 12 KiB: the event queue (two pages), then up to 64 events of 8 bytes
const SLOT_INPUT_IRQ1: usize = 7; // virtio_input: the second device's interrupt
const SLOT_AUDIO_IRQ1: usize = 7; // audio_gw: the second HD Audio function's interrupt
const SLOT_AUDIO_USB: usize = 8; // audio_gw: usb_host's client badged for audio (213-KRN-0263)
const WINDOWS_MEMORY_MIB: u16 = 128; // the window broker's surfaces (issue 163)
// The camera gateway's pictures: for each of four cameras at 1280x720 3.6 MiB of pixels and, of YUY2, 1.8 MiB assembled
// and as much copied (205-KRN-0477: in the default 16 MiB the A733's fourth camera did not open).
const VIDEO_MEMORY_MIB: u16 = 48;
const BLOCKSTORE_MEMORY_MIB: u16 = 64; // the block store's index: up to 2^20 slots of 56 bytes (251-KRN-0071)
const SLOT_STORE_COPY: usize = 4; // blockstore: the write client of its copy's disk (309-KRN-0209)
const SLOT_STORE_RTC: usize = 5; // blockstore: an rtc client that reads the calendar time and sets nothing (312-KRN-0239)
const STORE_WINDOW: u8 = 1; // the block store's own partition, as a window of its driver (307-KRN-0177)
// The GPT name of the boot disk's log partition, whose FAT volume vfs_server takes as log: by the same label (211-KRN-0256).
const LOG_LABEL: &str = "MIND LOG";
const APPS_LABEL: &str = "MIND APPS";
const VFS_WINDOW_FIRST: u8 = 2; // vfs_server's windows of a partitioned disk, from 2 up to the driver's last (307-KRN-0229)
const STORE_TXT: &str = "store.txt"; // the owner's word on the store's partition: `partition <PARTUUID>` (307-KRN-0177)
// The input devices' settings, which the drivers read and the shell's user client writes (700-KRN-0300).
const INPUT_DIR: &str = "data/input";
const EFFECTOR_MEMORY_MIB: u16 = 48; // the agent's benchmark: a 16 MiB chase and two 8 MiB copy buffers (750-KRN-0158)
const EFFECTOR_TASKS: u16 = 32; // its benchmark's workers: a ceiling, the kernel allows one per online CPU, two on one (750-KRN-0159)
const RECOVERY_RESERVE_MIB: usize = 32; // frame pool kept for services and their restarts (issue 169)
const CALL_LIMIT_MS: u32 = 10_000; // every call init makes to a service ends within this, answered or not (000-KRN-0075)
const MOUNT_LIMIT_MS: u32 = 60_000; // the mount and the flush before a restart: a slow USB stick takes seconds
const STOP_NOTICE_MS: usize = 2000; // what a service warned of its stop has to end on its own (750-KRN-0194)
const LINK_DIR: &str = "data/link"; // the only files the link to another machine reaches (800-KRN-0128)
const LIVE_LINK_DIR: &str = "ram:link"; // link's files on a live boot, whose boot volume is read-only: gone at the next boot (205-KRN-0346)
const FIRMWARE_DIR: &str = "data/firmware"; // the drivers' proprietary files; link writes there in developer mode (800-KRN-0173)
const AIC8800_FIRMWARE_DIR: &str = "data/firmware/aic8800d80"; // aic8800's scope (205-KRN-0388)
const REPLACE_MAX: usize = 16 << 20; // the largest image a service may be replaced with from data/link/ (800-KRN-0144)
const MODE_FILE: &str = "data/mode.conf"; // the machine's modes, kept across restarts (750-KRN-0143)
const MODE_SERVICES: [&str; 2] = ["effector_gw", "effector"]; // run only in a mode (750-EFF-0013), the gateway first
const EFFECTOR_CONF: &str = "data/effector/effector.conf"; // the owner's server for the agent (801-KRN-0242)
const UNRED_CONF: &str = "data/unred/config.json"; // the proxy's configuration (104000-KRN-0359)
const MSGD_CONF: &str = "data/msgd/config.json"; // the messenger server's configuration (950-KRN-0425)
const MSGD_STATE_DIR: &str = "system/own/msgd"; // msgd's private state directory in SLOT_OWN (950-KRN-0425)
const LIVE_MSGD_STATE_DIR: &str = "ram:system/own/msgd"; // msgd's volatile private state on a live boot (950-KRN-0425)
// The services that need the device key, and the store's file face after the store: where keystore holds the key sealed
// under the owner's passphrase (308-NET-0055), they are prepared at boot and started once it is typed (308-KRN-0205).
const KEYED: [&str; 5] = ["blockstore", "storefs", "wlan", "tls", "ssh"];
const NND_MODELS: usize = 2; // nnd: a read-only scope of the model disk, models: (262-KRN-0178)
const NN_MODELS_DIR: &str = "data/models"; // the owner's models on the boot volume, nnd's SLOT_VFS scope (262-KRN-0178)
// nnd's and tts's task quota with a line: a ceiling on their live workers, which the kernel bounds by the online CPUs too;
// init starts before the other CPUs and cannot count them (262-KRN-0178, 178-KRN-0337).
const NND_TASKS: u16 = 32;
// The units that start only with a flow the policy names (801-KRN-0250), how often init looks whether a line names one
// it did not start, and how many pages of 16 lines it reads at most.
const FLOW_ONLY: [&str; 5] = ["timed", "httpd", "sshd", "unred", "msgd"];
const FLOW_LOOK_MS: usize = 30_000;
const POLICY_PAGES_MAX: usize = 64;
const POLICY_LOOK_MS: u32 = 1000;

// Capabilities minted for a service's first start; kept by init for restarts, or dropped if the spawn fails.
// display's windows of the Radeon's BARs (213-KRN-0271, from DRV's hwdocs/cezanne-display.md), as (offset, bytes): the
// display engine's registers in BAR 5 (DCN 2.1, bytes 0x48 to 0x1B000), the page of the SMU mailbox the display clocks go
// through (0x58A0C, 0x58A4C, 0x58A6C), and BAR 0 past the GOP's screen ([0, 0xFA0000)), 20 MiB for 3440x1440 at 4 bytes.
const DISPLAY_ENGINE: (usize, usize) = (0, 0x1B000);
const DISPLAY_MAILBOX: (usize, usize) = (0x58000, 0x1000);
const DISPLAY_SECOND_SCREEN: (usize, usize) = (0x100_0000, 0x140_0000);
// A third screen's pixels in BAR 0, past the second's: 20 MiB, for a second large monitor too (213-KRN-0285, DRV's 213-DRV-0113).
const DISPLAY_THIRD_SCREEN: (usize, usize) = (0x240_0000, 0x140_0000);

// init's masked write of a node's register, never of a node init never lends (100005-KRN-0361).
fn node_update(node: usize, offset: usize, mask: u32, value: u32) -> core::result::Result<u32, mind::sys::Error> {
    if hardware::never_lent(node) { mind::println!("[INIT] NODE {} IS NEVER WRITTEN: REFUSED", node); return Err(mind::sys::Error::Rights); }
    platform::node_update(node, offset, mask, value)
}

// The A733's CPU clocks as the firmware left them, one line from seven reads that write nothing (205-DRV-0153, asked of KRN).
fn a733_cpu_clock_line(node: usize) {
    use a733_cpu_clock as c;
    let read = || -> core::result::Result<([(u32, u32); 3], u32), mind::sys::Error> {
        let mut regs = [(0, 0); 3];
        for (i, &(_, pll, cpu)) in c::CLUSTERS.iter().enumerate() { regs[i] = (node_update(node, pll, 0, 0)?, node_update(node, cpu, 0, 0)?); }
        Ok((regs, node_update(node, c::PLL_BACK, 0, 0)?))
    };
    match read() {
        Ok((regs, back)) => { let mut line = mind::util::FixedBuf::<400>::new(); let _ = c::line(&mut line, regs, back); mind::println!("[INIT] {}", line.as_str()); }
        Err(e) => mind::println!("[INIT] THE A733'S CPU CLOCKS NOT READ ({:?})", e),
    }
}

struct Minted { slots: [usize; SPAWN_GRANTS_MAX], count: usize }
impl Minted {
    fn new() -> Self { Self { slots: [0; SPAWN_GRANTS_MAX], count: 0 } }
    fn mint(&mut self, kind: usize, a: usize, b: usize) -> Result<usize> {
        // A node init never lends (100005-KRN-0361: the JR510's eMMC host), whatever asks for it.
        if matches!(kind, PLATFORM_MMIO | PLATFORM_MMIO_WITH_SHARERS | PLATFORM_NODE_IRQ) && hardware::never_lent(a) {
            mind::println!("[INIT] NODE {} IS NEVER LENT: REFUSED", a);
            return Err(Error::Rights);
        }
        // The PCK-600 and R_CCU of the A733's NPU and video engine, which init writes and no service holds (178-KRN-0341).
        if matches!(kind, PLATFORM_MMIO | PLATFORM_MMIO_WITH_SHARERS | PLATFORM_NODE_IRQ) && hardware::kept_by_init(a) {
            mind::println!("[INIT] NODE {} IS KEPT BY INIT: NOT LENT", a);
            return Err(Error::Rights);
        }
        let slot = platform::cap(kind, a, b)?;
        self.slots[self.count] = slot; self.count += 1;
        Ok(slot)
    }
    // A client endpoint with a badge the server checks (the write right of a block device, the user's files, reading the log).
    fn badged(&mut self, keeper: usize, rights: u8, badge: u16) -> Result<usize> {
        let slot = ipc::mint_badged(keeper, rights, badge)?;
        self.slots[self.count] = slot; self.count += 1;
        Ok(slot)
    }
    fn ports(&mut self, base: usize, count: usize) -> Result<usize> { self.mint(PLATFORM_PORTS, base, count) }
    // A page-aligned window (offset, length) of a register range init holds (213-KRN-0271).
    fn window(&mut self, of: usize, (offset, length): (usize, usize)) -> Result<usize> {
        let slot = ipc::mint(of, 0xFF, offset, length)?;
        self.keep(slot);
        Ok(slot)
    }
    fn keep(&mut self, slot: usize) { self.slots[self.count] = slot; self.count += 1; }
    // The real-time clock: CMOS ports (LEGACY) on x86, a PL031's node on aarch64 (100000-KRN-0171).
    // The platform's serial line: COM1 (LEGACY) on x86; on aarch64 the console's node when it is a PL011 lent by its page,
    // else the console as the kernel's byte channel (a 16550, or a page another device shares, 100000-KRN-0222).
    fn serial(&mut self, node: Option<usize>) -> Result<usize> {
        if !cfg!(target_arch = "aarch64") { return self.ports(0x3F8, 8); }
        node.ok_or(Error::NotFound).and_then(|node| self.mint(PLATFORM_MMIO, node, 0)).or_else(|_| self.mint(PLATFORM_CONSOLE, 0, 0))
    }
    // The serial line's interrupt: COM1's IRQ 4 on x86 (LEGACY), the console node's first line on aarch64; none for the
    // kernel's channel, whose interrupt the kernel keeps.
    fn serial_irq(&mut self, node: Option<usize>) -> Result<usize> {
        if !cfg!(target_arch = "aarch64") { return self.mint(PLATFORM_IRQ, 4, 0); }
        self.mint(PLATFORM_NODE_IRQ, node.ok_or(Error::NotFound)?, 0)
    }
    // Kept in escrow: init grants it to the service and cannot use it itself (issue 170).
    fn privilege(&mut self, kind: usize) -> Result<usize> { self.mint(PLATFORM_PRIVILEGE, kind, PRIVILEGE_ESCROW) }
}
impl Drop for Minted { fn drop(&mut self) { for &slot in &self.slots[..self.count] { let _ = ipc::drop_cap(slot); } } }

// A service gets copies of what init keeps: children init can revoke, and the same set again after a restart.
#[derive(Clone, Copy)]
struct Grants { list: [Grant; SPAWN_GRANTS_MAX], count: usize }
impl Grants {
    fn new() -> Self { Self { list: [Grant::default(); SPAWN_GRANTS_MAX], count: 0 } }
    fn add(&mut self, child: usize, own: usize, rights: u8) { self.list[self.count] = grant(child, own, rights); self.count += 1; }
    fn copy(&mut self, child: usize, own: usize, rights: u8) { self.add(child, own, rights); }
}
// How a service was started: its grants (over capabilities init keeps), spawn flags, quota and arguments.
#[derive(Clone, Copy)]
struct Plan { grants: Grants, flags: usize, quota: Quota, args: ([u8; ARGS_KEPT], usize) }
const ARGS_KEPT: usize = 192; // link.conf's words (800-KRN-0128), or vfs_server's windows (307-KRN-0229): 6 on 6 disks
const _: () = assert!(LINK_WORDS_MAX <= ARGS_KEPT);

// What this boot did with a service (173-KRN-0035, init.wit 1.9 `boot-plan`): its place in the order tried (0: not
// tried), the unit it waited for, and why it did not start.
#[derive(Clone, Copy, Default)]
struct Placed { place: u8, after: Option<usize>, off: Off }
#[derive(Clone, Copy, Default, PartialEq)]
enum Off { #[default] No, Disabled, Needs(usize), NoDevice, NoImage, Safe, Mode, NoLink, Failed, Passphrase }

// Per boot service: PID, DMA region and the keeper of its endpoint (can mint receive rights, cannot receive itself);
// how often it was started, whether it was stopped on request (then it is not restarted) and whether its device was
// missing at boot.
// The block store's own partition (307-KRN-0177): its driver, its number there, and the sectors of its window.
#[derive(Clone, Copy)]
struct StorePart { driver: &'static str, number: u8, id: partition::Id, first: u64, count: u32 }
// A window vfs_server holds in place of a partitioned disk (307-KRN-0229): the partition it covers and its index.
#[derive(Clone, Copy)]
struct VfsPart { driver: &'static str, window: u8, number: u8, id: partition::Id, first: u64, count: u32 }

struct Init { low_off_attempted: bool, plans: [Option<Plan>; UNITS], pids: [u64; UNITS], dma: [Option<usize>; UNITS], devices: [Option<usize>; UNITS], others: [Option<usize>; UNITS], keepers: [Option<usize>; UNITS], restarts: [[u64; RESTART_BUDGET]; UNITS], quarantined: [bool; UNITS], cool: [(usize, usize); UNITS], starts: [u32; UNITS], stopped: [bool; UNITS], missing: [bool; UNITS], screen_mib: u16, fb: (u64, usize, usize, usize), store: Option<(Option<&'static str>, Option<&'static str>)>, store_part: Option<Option<StorePart>>,
              // vfs_server's windows of partitioned disks (307-KRN-0229), and the volume the firmware booted from.
              // vfs_whole: the drivers whose whole disk vfs_server holds, where the store takes no partition.
              vfs_parts: [Option<VfsPart>; VFS_PARTS], vfs_whole: [bool; UNITS], boot_volume: BootVolume,
              link: Option<[u8; LINK_WORDS_MAX]>,
              // The platform's nodes init gives drivers, read once at boot (100000-KRN-0171).
              nodes: hardware::Nodes,
              boot: idl_init::Boot, modes: idl_init::ModeState, link_console: bool,
              // What a service runs in place of its boot image until the next boot, in developer mode (800-KRN-0144): a
              // memory object init holds unmapped, and the image's length.
              replaced: [Option<(usize, usize)>; UNITS],
              placed: [Placed; UNITS], configuration: idl_init::Configuration,
              // The client of nnd init keeps, whose copies the shell holds and lends, revoked before each new shell (262-KRN-0178).
              shell_nn: Option<usize>, shell_clipboard: Option<usize>,
              // Whether this boot's slot was signed with the public test key, which anyone can sign with (751-KRN-0185).
              test_key: bool,
              // A safe start, after an unfinished run or asked at the bootloader: link gets no input (800-KRN-0191).
              safe: bool,
              // When init last looked for a policy line naming a unit it did not start for want of one (801-KRN-0250).
              flow_looked: usize,
              // Whether the policy read last had a `proxy-only` line (104000-KRN-0359).
              proxy_only: bool,
              // Why the unit planned last was not started, when that may change while the system runs (104000-KRN-0359).
              waits_for: Option<&'static str>,
              // The owner's Effector policy last read whole and parsed, and when: it decides the gateway's lifecycle
              // requests and reboot while the file cannot be read (801-KRN-0251).
              owner_kept: Option<(Policy, usize)>,
              // The held `stop-notice` call of each service that asked, answered when init decides to stop it (750-KRN-0194).
              notices: [Option<wire::Call>; UNITS],
              // The ACPI tables' transmit power policy for a WLAN radio, read once at boot (213-KRN-0122).
              power: mind::platform_power::Policy,
              // What init set on the A733's R_PIO page before it was lent (205-KRN-0360).
              r_pio: r_pio::RPio<Error>,
              // A trial that waits for the Effector server's word (801-KRN-0242).
              trial: Trial,
              // The run's mark (000-KRN-0217): its firmware privilege while init keeps it, what it holds, when each service of
              // the safe start's list started until that start settled, what this boot left out and what has not come back.
              run_mark: Option<usize>, mark: safe::Mark, settling: [Option<usize>; SAFE_LEFT_OUT.len()], left_out: u16, returning: u16,
              // When init said READY, and whether it said since the last start of the list that every start settled.
              ready: Option<usize>, settled_said: bool,
              // The kernel's record of the last run it stopped on a fault, taken as the boot started (801-KRN-0265), and
              // the last run that did not end as asked, from its mark (801-UPD-0045).
              fault: Option<idl_init::Fault>, unfinished: Option<idl_init::Unfinished>,
              // The second console channel, kept for bt_hci's `uart`: the H5's UART1 (100004-KRN-0378, 100004-BLT-0016), the
              // A733's from bt_hci's first start (205-KRN-0390).
              second_console: Option<usize> }

// The EMAC node's properties init passes on (100004-KRN-0305).
struct EmacTree { phy: Option<u32>, mode: mind::util::FixedBuf<16>, tx_ps: u32, rx_ps: u32, mac: Option<[u8; 6]> }
// A trial held for the Effector agent's word (801-KRN-0242): READY's time, the agent's last step and its detail, and
// when a refused trial restarts the machine.
#[derive(Default)]
struct Trial { ready: usize, step: Option<idl_init::AgentStep>, detail: mind::util::FixedBuf<64>, restart_at: Option<usize> }

// Services: one per boot image, then the further instances (SERVICE_INSTANCES). A unit index names one of them.
const UNITS: usize = BOOT_IMAGES + SERVICE_INSTANCES.len();
fn unit_name(unit: usize) -> &'static str { if unit < BOOT_IMAGES { BOOT_SERVICES[unit] } else { SERVICE_INSTANCES[unit - BOOT_IMAGES] } }
// The image a unit runs and which instance of it it is (0: the image's own service).
fn unit_image(unit: usize) -> (usize, usize) {
    let name = unit_name(unit);
    match name.split_once('#') { Some((image, n)) => (service_index(image), n.parse().unwrap_or(0)), None => (unit, 0) }
}

// Restart budget (MC-6.5): at most RESTART_BUDGET automatic restarts of one service within RESTART_WINDOW_MS.
const RESTART_BUDGET: usize = 3;
const RESTART_WINDOW_MS: u64 = 60_000;
// A trial where the Effector agent runs with a server configured is confirmed on that server's accepted heartbeat, within
// this long of READY, and refused otherwise (801-KRN-0242, MC-9.9); a refused trial restarts the machine into the slot
// before this long after, unless the updater, which spends the trial first, asks sooner.
const TRIAL_CONNECT_MS: usize = 600_000;
const REFUSED_RESTART_MS: usize = 30_000;
// A service its restart budget quarantined is started again after a cool-down, 1 min doubling to 30 min, so that none on
// the path to the Effector server stays down for good (801-KRN-0245); one start a cool-down keeps MC-6.5's bound.
const COOL_FIRST_MS: usize = 60_000;
const COOL_MAX_MS: usize = 1_800_000;

impl Init {
    fn running(&self, index: usize) -> bool { self.pids[index] != 0 && mind::process::alive(self.pids[index]) }

    // The POCO C40's DWC2 (100005-KRN-0361, for DRV's 100005-DRV-0151), only when U-Boot set it up for the host role.
    fn usb_dwc2(&self) -> Option<usize> { self.nodes.jr510.dwc2.filter(|_| self.nodes.jr510.dwc2_host_ready) }
    // Whether the machine has a controller `usb_host` drives: an xHCI, OHCI or EHCI on PCI, or a board's node.
    fn usb_controller(&self) -> bool {
        [0x0C_03_30, 0x0C_03_10, 0x0C_03_20].into_iter().any(|class| platform::find_device(class, 0xFF_FF_FF, 0).is_ok())
            || self.nodes.dwc3.is_some() || self.nodes.ehci[0].is_some() || self.usb_dwc2().is_some()
    }

    // Keeper of the endpoint of service `name`, created on first use and kept across restarts, so clients granted
    // earlier reach the restarted server; while no server runs, sends fail with ERR_PEER. It alone may badge clients:
    // what init hands out lacks CAP_BADGE unless the grant names it (000-KRN-0073).
    fn keeper(&mut self, name: &str) -> Result<usize> {
        let index = service_index(name);
        if let Some(slot) = self.keepers[index] { return Ok(slot); }
        let root = Endpoint::create()?.0;
        let keeper = ipc::mint(root, CAP_KEEP | CAP_WRITE | CAP_GRANT | CAP_BADGE, 0, 0);
        let _ = ipc::drop_cap(root);
        let keeper = keeper?;
        self.keepers[index] = Some(keeper);
        Ok(keeper)
    }
    // The server's receive capability is minted fresh for each instance and moved into it (see `spawn`): init keeps
    // only the keeper, so a dead or quarantined server's clients get ERR_PEER and nothing queues for the next one.
    fn server(&mut self, _minted: &mut Minted, name: &str) -> Result<usize> { self.keeper(name) }
    // A client of service `name` in the child's `slot`: a copy of the keeper narrowed to send rights, so init needs no
    // slot of its own for it (only badged clients are minted and kept).
    fn lend(&mut self, grants: &mut Grants, slot: usize, name: &str) -> Result<()> { let keeper = self.keeper(name)?; grants.copy(slot, keeper, CLIENT); Ok(()) }
    // A flow grant the policy broker makes for `program` (idl/netpolicy.wit), kept for restarts; None when the broker does
    // not run or its policy names nothing for the program.
    fn flow(&mut self, minted: &mut Minted, program: &str) -> Option<usize> {
        if !self.running(service_index("netpolicy")) { return None; }
        let client = ipc::mint_badged(self.keeper("netpolicy").ok()?, CLIENT, 0).ok()?;
        let broker = Endpoint(client);
        let prepared = netpolicy::prepare(broker, program);
        if matches!(prepared, Err(Error::Other(ERR_TIMEOUT))) { mind::println!("[INIT] {}: THE POLICY BROKER DID NOT ANSWER IN {} S", program, CALL_LIMIT_MS / 1000); }
        let taken = prepared.ok().and_then(|r| r.ok()).is_some_and(|badge| matches!(netpolicy::take(broker, badge, RECEIVED), Ok(Ok(()))));
        let _ = ipc::drop_cap(client);
        if !taken { return None; }
        let slot = ipc::mint(RECEIVED, u8::MAX, 0, 0).ok();
        let _ = ipc::drop_cap(RECEIVED);
        let slot = slot?;
        minted.slots[minted.count] = slot; minted.count += 1;
        Some(slot)
    }
    // Which of `programs` a line of the policy in force is for (a rule, `listen` or `browse` line naming it, as the broker
    // reads them), read through `lines` (netpolicy.wit 1.1), which the broker does not log: init asks for a grant again
    // only once one is (801-KRN-0250). Each call waits POLICY_LOOK_MS at most, as these looks are init's own, between its
    // lifecycle work: a broker that does not answer gives None, and costs init no more than that.
    fn policy_names<const N: usize>(&mut self, programs: [&str; N]) -> Option<[bool; N]> {
        if !self.running(service_index("netpolicy")) { return None; }
        let client = self.keeper("netpolicy").ok().and_then(|keeper| ipc::mint_badged(keeper, CLIENT, 0).ok())?;
        let (mut start, mut named, mut answered, mut mode) = (0, [false; N], false, false);
        for _ in 0..POLICY_PAGES_MAX {
            let Ok(page) = wire::with_timeout(POLICY_LOOK_MS, || netpolicy::lines(Endpoint(client), start)) else { break };
            answered = true;
            for line in page.as_slice() {
                let line = line.as_str().split('#').next().unwrap_or("").trim();
                // A `proxy-only` line turns the mode on and names its proxy, whose listening grant it is (104000-NET-0121).
                if let Some((proxy, _)) = proxy_mode::proxy_only_line(line) {
                    mode = true;
                    for (i, program) in programs.iter().enumerate() { named[i] |= proxy.eq_ignore_ascii_case(program); }
                    continue;
                }
                let owner = mind::network::browse_line(line).map(|l| l.0).or_else(|| mind::network::listen_line(line).map(|l| l.0));
                let Some(owner) = owner.or_else(|| line.split_ascii_whitespace().next()) else { continue };
                for (i, program) in programs.iter().enumerate() { named[i] |= owner.eq_ignore_ascii_case(program); }
            }
            if page.len() < 16 { break; }
            start += page.len() as u32;
        }
        let _ = ipc::drop_cap(client);
        if answered { self.proxy_only = mode; }
        answered.then_some(named)
    }
    // Whether the policy in force has a `proxy-only` line, as the broker reads it (104000-KRN-0359).
    fn proxy_only_mode(&mut self) -> bool { self.policy_names::<0>([]).is_some() && self.proxy_only }
    // Whether the policy in force grants `program` a listening port (not left out by `proxy-only`, 950-KRN-0425).
    fn policy_listens(&mut self, program: &str) -> bool {
        if !self.running(service_index("netpolicy")) { return false; }
        let Ok(keeper) = self.keeper("netpolicy") else { return false };
        let Ok(client) = ipc::mint_badged(keeper, CLIENT, 0) else { return false };
        let (mut start, mut start_mode) = (0u32, None::<([u8; 16], usize, u16)>);
        let (mut first_port, mut other_port) = (None::<u16>, false);
        for _ in 0..POLICY_PAGES_MAX {
            let Ok(page) = wire::with_timeout(POLICY_LOOK_MS, || netpolicy::lines(Endpoint(client), start)) else { break };
            for line in page.as_slice() {
                let line = line.as_str().split('#').next().unwrap_or("").trim();
                if proxy_mode::names_the_mode(line) {
                    if start_mode.is_none() {
                        if let Some((p, port)) = proxy_mode::proxy_only_line(line) {
                            let mut name = [0u8; 16];
                            let n = p.len().min(16);
                            name[..n].copy_from_slice(&p.as_bytes()[..n]);
                            start_mode = Some((name, n, port));
                        }
                    }
                    continue;
                }
                if let Some((owner, port, _, _, _, _)) = mind::network::listen_line(line) {
                    if owner.eq_ignore_ascii_case(program) {
                        match first_port {
                            None => first_port = Some(port),
                            Some(p) if p != port => other_port = true,
                            Some(_) => {}
                        }
                    }
                }
            }
            if page.len() < 16 { break; }
            start += page.len() as u32;
        }
        let _ = ipc::drop_cap(client);
        let Some(port) = first_port else { return false };
        other_port || match start_mode {
            Some((ref p, n, mp)) => core::str::from_utf8(&p[..n]).is_ok_and(|p| program.eq_ignore_ascii_case(p)) || port != mp,
            None => true,
        }
    }
    // A unit that takes a flow when the policy names one and started without (the effector agent, the updater): at each
    // later start a line added since gets it its grant, kept from then on as one given at the first (801-KRN-0250).
    fn late_flow(&mut self, index: usize, plan: &mut Plan) {
        let name = unit_name(index);
        if !matches!(name, "effector" | "updater") || plan.grants.count >= SPAWN_GRANTS_MAX { return; }
        if plan.grants.list[..plan.grants.count].iter().any(|g| g.child as usize == SLOT_NETWORK) || self.policy_names([name]) != Some([true]) { return; }
        let mut minted = Minted::new();
        let Some(flow) = self.flow(&mut minted, name) else { return };
        minted.count = 0; // kept for restarts
        plan.grants.add(SLOT_NETWORK, flow, CLIENT);
        self.plans[index] = Some(*plan);
        mind::println!("[INIT] {}: A NETWORK GRANT AT THIS START, FROM A LINE THE POLICY GAINED SINCE ITS FIRST", name);
    }
    // A unit that starts only with a flow (timed, httpd, sshd) and was not started because the policy named nothing for it.
    fn waits_flow(&self, index: usize) -> bool {
        index != 0 && self.missing[index] && self.placed[index].off == Off::NoDevice && self.plans[index].is_none() && !self.stopped[index] && !self.running(index)
    }
    fn flowless(&self) -> bool { FLOW_ONLY.iter().any(|&name| self.waits_flow(service_index(name))) }
    // Each such unit started once a line names it, looked at every FLOW_LOOK_MS; a start that fails is not tried again
    // until `svc start` (801-KRN-0250).
    fn flows_named(&mut self) {
        let now = mind::time::uptime_ms();
        if now.wrapping_sub(self.flow_looked) < FLOW_LOOK_MS || !self.flowless() { return; }
        self.flow_looked = now;
        let Some(named) = self.policy_names(FLOW_ONLY) else { return };
        for (name, named) in FLOW_ONLY.into_iter().zip(named) {
            let index = service_index(name);
            if !self.waits_flow(index) || !named { continue; }
            match self.start(index) {
                Ok(pid) => {
                    (self.missing[index], self.placed[index].off) = (false, Off::No);
                    mind::println!("[INIT] {} STARTED PID={}: THE POLICY NAMES IT NOW", name, pid);
                }
                // Still waiting, for the reason given once at boot: the mode, or the proxy's file (104000-KRN-0359).
                Err(Error::NotFound) if self.waits_for.take().is_some() => {}
                Err(error) => {
                    self.placed[index].off = Off::Failed;
                    mind::println!("[INIT] {} NOT STARTED THOUGH THE POLICY NAMES IT NOW: {:?}", name, error);
                }
            }
        }
    }
    // The block store's own disk (300-KRN-0025) and its copy's (309-KRN-0209): the first and the next VirtIO disk that is
    // blank or starts with the store's superblock; looked at once, through a client of init's own, before vfs_server or
    // the store gets any disk.
    fn store_disk(&mut self) -> Option<&'static str> { self.store_disks().0 }
    fn store_copy(&mut self) -> Option<&'static str> { self.store_disks().1 }
    fn store_disks(&mut self) -> (Option<&'static str>, Option<&'static str>) {
        if let Some(found) = self.store { return found; }
        // A live boot writes nothing of its own: the store runs on ramdisk#1, every disk left to the installer (352-KRN-0269).
        if self.live() {
            mind::println!("[INIT] A LIVE BOOT: NO DISK OR PARTITION FOR THE BLOCK STORE, WHICH RUNS ON RAMDISK#1");
            self.store = Some((None, None));
            return (None, None);
        }
        let mut found = (None, None);
        for name in services::STORE_DISKS {
            if !self.running(service_index(name)) { continue; }
            let Ok(keeper) = self.keeper(name) else { continue };
            let Ok(client) = ipc::mint_badged(keeper, CLIENT, 0) else { continue };
            let first = match mind::block::Device::open(Endpoint(client)) {
                Ok(mut disk) => disk.read(0, 1).ok().map(|s| (s.iter().all(|&b| b == 0), s.starts_with(b"MIND-STO"))),
                Err(Error::Other(ERR_TIMEOUT)) => { mind::println!("[INIT] {} DID NOT ANSWER IN {} S: NOT THE BLOCK STORE'S DISK", name, CALL_LIMIT_MS / 1000); None }
                Err(_) => None,
            };
            let _ = ipc::drop_cap(client);
            if let Some((blank, _)) = first.filter(|&(blank, store)| blank || store) {
                let what = if blank { "BLANK" } else { "THE STORE'S" };
                if found.0.is_none() { mind::println!("[INIT] THE BLOCK STORE'S DISK: {} ({})", name, what); found.0 = Some(name); continue; }
                mind::println!("[INIT] THE BLOCK STORE'S COPY: {} ({})", name, what);
                found.1 = Some(name);
                break;
            }
        }
        self.store = Some(found);
        found
    }
    // The block store's own partition when no VirtIO disk is its own (307-KRN-0177), looked for once: every driver's table
    // is read and logged, and the one partition of the store's type with its superblock, or the one store.txt names, gets
    // window STORE_WINDOW on its driver. Never a partition because it is blank; with two candidates or more, the one on the
    // disk the system booted from when that disk alone holds the boot volume and only it (307-KRN-0377), else none.
    fn store_partition(&mut self) -> Option<StorePart> {
        if let Some(found) = self.store_part { return found; }
        let found = self.look_for_store_partition();
        self.store_part = Some(found);
        found
    }
    fn look_for_store_partition(&mut self) -> Option<StorePart> {
        if self.live() { return None; }
        let mut text = [0u8; 256];
        let length = self.read_boot_file(STORE_TXT, &mut text);
        let named = partition::named(&text[..length]).unwrap_or_else(|why| { mind::println!("[INIT] {}", why); None });
        let mut candidates = [None; 4];
        let (mut found, mut named_seen, mut boot_disks, boot) = (0, false, 0, self.boot_volume);
        for name in services::STORE_DRIVERS {
            if !self.nodes.nvme.may_lend(name) || !self.running(service_index(name)) { continue; }
            let Ok(keeper) = self.keeper(name) else { continue };
            let Ok(client) = ipc::mint_badged(keeper, CLIENT, 0) else { continue };
            match mind::block::Device::open(Endpoint(client)) {
                Ok(mut disk) => {
                    let table = partition::read_table(disk.sectors(), &mut |lba, out| disk.read(lba, 1).map(|s| out.copy_from_slice(&s[..partition::SECTOR])).is_ok());
                    log_table(name, &table);
                    let boot_here = matches!(boot.kind, VOLUME_MBR | VOLUME_GPT) && partition::holds_volume(&table, boot.start, boot.sectors);
                    boot_disks += boot_here as usize;
                    // Never sectors vfs_server reaches: a disk it holds whole, or one of its windows (307-KRN-0229).
                    if self.vfs_whole[service_index(name)] && table.partitions().next().is_some() {
                        mind::println!("[INIT] {}: VFS_SERVER HOLDS THE WHOLE DISK: NONE OF ITS PARTITIONS IS THE STORE'S", name);
                        let _ = ipc::drop_cap(client);
                        continue;
                    }
                    for part in table.partitions().filter(|p| p.store_type() || named == Some(p.id)) {
                        if let Some(vfs) = self.vfs_parts.iter().flatten().find(|v| v.driver == name && part.overlaps(v.first, v.count as u64)) {
                            mind::println!("[INIT] {} PARTITION {}: SECTORS OF PARTITION {}, WHICH VFS_SERVER MOUNTS: NOT THE STORE'S", name, part.number, vfs.number);
                            continue;
                        }
                        let mut first = [0u8; partition::SECTOR];
                        match disk.read(part.first, 1) {
                            Ok(sector) => first.copy_from_slice(&sector[..partition::SECTOR]),
                            Err(error) => { mind::println!("[INIT] {} PARTITION {}: ITS FIRST SECTOR NOT READ ({:?}): NOT THE STORE'S", name, part.number, error); continue; }
                        }
                        named_seen |= named == Some(part.id);
                        match partition::candidate(part, &first, named) {
                            Some(why) => { if found < candidates.len() { candidates[found] = Some((name, *part, why, boot_here)); } found += 1; }
                            None => mind::println!("[INIT] {} PARTITION {}: THE STORE'S TYPE WITHOUT ITS SUPERBLOCK: NOT TAKEN, UNLESS {} NAMES IT", name, part.number, STORE_TXT),
                        }
                    }
                }
                Err(Error::Other(ERR_TIMEOUT)) => mind::println!("[INIT] {} DID NOT ANSWER IN {} S: ITS PARTITIONS NOT READ", name, CALL_LIMIT_MS / 1000),
                Err(_) => {}
            }
            let _ = ipc::drop_cap(client);
        }
        if let Some(id) = named.filter(|_| !named_seen) {
            let mut text = [0u8; partition::ID_TEXT];
            let n = partition::id_text(&id, &mut text);
            mind::println!("[INIT] {} NAMES PARTITION {}: NO DISK HAS IT", STORE_TXT, core::str::from_utf8(&text[..n]).unwrap_or("?"));
        }
        let why_text = |why| match why { partition::Why::Found => "ITS TYPE AND SUPERBLOCK", partition::Why::Named => "NAMED IN STORE.TXT", partition::Why::FoundAndNamed => "ITS TYPE AND SUPERBLOCK, NAMED IN STORE.TXT" };
        let on_boot: [bool; 4] = core::array::from_fn(|i| candidates[i].is_some_and(|c| c.3));
        let chosen = if found > candidates.len() { None } else { partition::choose(&on_boot[..found], boot_disks) };
        match (found, chosen.and_then(|i| candidates[i])) {
            (_, Some((driver, part, why, _))) => {
                if found > 1 {
                    mind::println!("[INIT] {} CANDIDATES FOR THE STORE'S PARTITION: THE ONE ON THE BOOT VOLUME'S DISK TAKEN", found);
                    for (other, p, w, _) in candidates.into_iter().flatten().filter(|c| c.0 != driver || c.1.number != part.number) { mind::println!("[INIT] LEFT: {} PARTITION {} ({})", other, p.number, why_text(w)); }
                }
                let Ok(count) = u32::try_from(part.count) else {
                    mind::println!("[INIT] {} PARTITION {}: {} SECTORS, MORE THAN A WINDOW HOLDS (2 TIB): NOT THE STORE'S", driver, part.number, part.count);
                    return None;
                };
                let store = StorePart { driver, number: part.number, id: part.id, first: part.first, count };
                self.set_store_window(store).ok()?;
                mind::println!("[INIT] THE BLOCK STORE'S PARTITION: {} PARTITION {} ({}), {} SECTORS FROM {}, WINDOW {}", driver, part.number, why_text(why), count, part.first, STORE_WINDOW);
                Some(store)
            }
            (0, _) => { mind::println!("[INIT] NO PARTITION OF THE STORE'S: NONE OF ITS TYPE WITH ITS SUPERBLOCK, NONE {} NAMES", STORE_TXT); None }
            (n, _) => {
                let on = on_boot.iter().filter(|&&b| b).count();
                mind::println!("[INIT] THE STORE'S PARTITION REFUSED: {} CANDIDATES, {} ON THE BOOT VOLUME'S DISK, {} DISKS HOLD THAT VOLUME: NONE TAKEN", n, on, boot_disks);
                for (driver, part, why, here) in candidates.into_iter().flatten() { mind::println!("[INIT] A CANDIDATE: {} PARTITION {} ({}){}", driver, part.number, why_text(why), if here { ", ON THE BOOT VOLUME'S DISK" } else { "" }); }
                None
            }
        }
    }
    // After the store's driver started again: its partition is still the store's, the same number, PARTUUID and sectors,
    // and still of the store's type with its superblock or named, before its window is set again; never by number alone.
    fn store_window_again(&mut self, store: StorePart) {
        let Ok(client) = self.keeper(store.driver).and_then(|keeper| ipc::mint_badged(keeper, CLIENT, 0).map_err(Into::into)) else { return };
        let mut text = [0u8; 256];
        let length = self.read_boot_file(STORE_TXT, &mut text);
        let named = partition::named(&text[..length]).unwrap_or(None);
        let same = mind::block::Device::open(Endpoint(client)).ok().is_some_and(|mut disk| {
            let table = partition::read_table(disk.sectors(), &mut |lba, out| disk.read(lba, 1).map(|s| out.copy_from_slice(&s[..partition::SECTOR])).is_ok());
            let Some(part) = table.partitions().find(|p| p.number == store.number).copied() else { return false };
            let mut first = [0u8; partition::SECTOR];
            part.id == store.id && part.first == store.first && part.count == store.count as u64
                && disk.read(part.first, 1).map(|s| first.copy_from_slice(&s[..partition::SECTOR])).is_ok()
                && partition::candidate(&part, &first, named).is_some()
        });
        let _ = ipc::drop_cap(client);
        if !same { mind::println!("[INIT] {}: PARTITION {} IS NOT THE STORE'S IT WAS: NO WINDOW FOR THE BLOCK STORE", store.driver, store.number); return; }
        if self.set_store_window(store).is_ok() { mind::println!("[INIT] {}: WINDOW {} SET AGAIN FOR THE BLOCK STORE (PARTITION {})", store.driver, STORE_WINDOW, store.number); }
    }
    // Window STORE_WINDOW over the store's partition, set through a client badged BADGE_WINDOWS that init drops at once;
    // set again whenever the driver starts again, since a restarted driver holds no window (307-DRV-0054).
    fn set_store_window(&mut self, store: StorePart) -> Result<()> {
        let set = self.set_window(store.driver, STORE_WINDOW, store.count, store.first);
        if let Err(error) = set { mind::println!("[INIT] {}: WINDOW {} FOR THE BLOCK STORE NOT SET: {:?}", store.driver, STORE_WINDOW, error); }
        set
    }
    fn set_window(&mut self, driver: &str, index: u8, count: u32, first: u64) -> Result<()> {
        let client = ipc::mint_badged(self.keeper(driver)?, CLIENT, mind::block::BADGE_WINDOWS)?;
        let set = mind::idl::block::window(Endpoint(client), index, count, first);
        let _ = ipc::drop_cap(client);
        set
    }
    // `driver`'s partition table, read through a client of init's own; None when the disk does not answer.
    fn table_of(&mut self, driver: &str) -> Option<partition::Table> {
        let client = self.keeper(driver).and_then(|keeper| ipc::mint_badged(keeper, CLIENT, 0).map_err(Into::into)).ok()?;
        let table = mind::block::Device::open(Endpoint(client)).ok()
            .map(|mut disk| partition::read_table(disk.sectors(), &mut |lba, out| disk.read(lba, 1).map(|s| out.copy_from_slice(&s[..partition::SECTOR])).is_ok()));
        let _ = ipc::drop_cap(client);
        table
    }
    // Whether `driver` has a disk that answers now.
    fn has_disk(&mut self, driver: &str) -> bool {
        let Some(client) = self.keeper(driver).and_then(|keeper| ipc::mint_badged(keeper, CLIENT, 0).map_err(Into::into)).ok() else { return false };
        let answers = mind::block::Device::open(Endpoint(client)).is_ok_and(|disk| disk.sectors() > 0);
        let _ = ipc::drop_cap(client);
        answers
    }
    // vfs_server's windows of `driver`'s disk (307-KRN-0229), set before it gets them, in `vfs_parts`: on a disk with a
    // partition table, one for each partition it may mount (an MBR entry of a FAT type, or the GPT partition the firmware
    // booted from), from window VFS_WINDOW_FIRST up; none over the store's partition. None for a disk without a table, or
    // one that did not answer: vfs_server then holds it whole, and the store takes no partition there.
    fn vfs_windows(&mut self, driver: &'static str) -> Option<usize> {
        // On a live boot vfs_server holds every disk whole, for the installer to write its table (352-KRN-0269).
        if self.live() { return None; }
        let table = self.table_of(driver).filter(|table| table.scheme != Scheme::None)?;
        let (boot, store) = (self.boot_volume, self.store_part.flatten().filter(|store| store.driver == driver));
        let (mut window, mut set) = (VFS_WINDOW_FIRST, 0);
        // On the GPT disk the system booted from, the first partition GPT names MIND LOG (211-KRN-0256) and MIND APPS (264-UPD-0058) too.
        let booted = boot.kind == VOLUME_GPT && table.partitions().any(|p| matches!(p.kind, Kind::Gpt(_)) && p.first == boot.start && p.count == boot.sectors);
        let log = table.partitions().filter(|p| booted && matches!(p.kind, Kind::Gpt(_)) && p.label().eq_ignore_ascii_case(LOG_LABEL)).map(|p| p.number).next();
        if booted && table.partitions().filter(|p| matches!(p.kind, Kind::Gpt(_)) && p.label().eq_ignore_ascii_case(LOG_LABEL)).count() > 1 {
            mind::println!("[INIT] {}: MORE THAN ONE PARTITION NAMED {}: ONLY PARTITION {} GETS A WINDOW", driver, LOG_LABEL, log.unwrap_or(0));
        }
        let apps = table.partitions().filter(|p| booted && matches!(p.kind, Kind::Gpt(_)) && p.label().eq_ignore_ascii_case(APPS_LABEL)).map(|p| p.number).next();
        let mounted = |p: &&partition::Partition| p.fat_type() || (boot.kind == VOLUME_GPT && matches!(p.kind, Kind::Gpt(_)) && (p.first == boot.start || Some(p.number) == log || Some(p.number) == apps));
        for part in table.partitions().filter(mounted) {
            if store.is_some_and(|store| part.overlaps(store.first, store.count as u64)) {
                mind::println!("[INIT] {} PARTITION {}: SECTORS OF THE STORE'S PARTITION: NOT GIVEN TO VFS_SERVER", driver, part.number);
                continue;
            }
            let free = self.vfs_parts.iter().position(Option::is_none);
            let (Some(free), true) = (free, window as usize <= mind::block::WINDOWS) else {
                mind::println!("[INIT] {} PARTITION {}: NO WINDOW LEFT FOR VFS_SERVER ({} IN ALL, {} A DISK)", driver, part.number, VFS_PARTS, mind::block::WINDOWS - 1);
                break;
            };
            let Ok(count) = u32::try_from(part.count) else {
                mind::println!("[INIT] {} PARTITION {}: {} SECTORS, MORE THAN A WINDOW HOLDS (2 TIB): NOT GIVEN TO VFS_SERVER", driver, part.number, part.count);
                continue;
            };
            if let Err(error) = self.set_window(driver, window, count, part.first) { mind::println!("[INIT] {}: WINDOW {} FOR VFS_SERVER NOT SET: {:?}", driver, window, error); continue; }
            mind::println!("[INIT] {} PARTITION {}: WINDOW {} FOR VFS_SERVER, {} SECTORS FROM {}", driver, part.number, window, count, part.first);
            self.vfs_parts[free] = Some(VfsPart { driver, window, number: part.number, id: part.id, first: part.first, count });
            (window, set) = (window + 1, set + 1);
        }
        if set == 0 { mind::println!("[INIT] {}: NO PARTITION VFS_SERVER MOUNTS: IT GETS NONE OF THE DISK", driver); }
        Some(set)
    }
    // After a driver started again, which holds no window: each of vfs_server's on it is set again while its partition is
    // still there, the same number, PARTUUID and sectors; never by number alone (307-KRN-0229).
    fn vfs_windows_again(&mut self, driver: &str) {
        if !self.vfs_parts.iter().flatten().any(|vfs| vfs.driver == driver) { return; }
        let table = self.table_of(driver);
        for vfs in self.vfs_parts.into_iter().flatten().filter(|vfs| vfs.driver == driver) {
            let same = table.as_ref().is_some_and(|table| table.partitions().any(|p| p.number == vfs.number && p.id == vfs.id && p.first == vfs.first && p.count == vfs.count as u64));
            if !same { mind::println!("[INIT] {}: PARTITION {} IS NOT THE ONE VFS_SERVER HAD: WINDOW {} NOT SET AGAIN", driver, vfs.number, vfs.window); continue; }
            match self.set_window(driver, vfs.window, vfs.count, vfs.first) {
                Ok(()) => mind::println!("[INIT] {}: WINDOW {} SET AGAIN FOR VFS_SERVER (PARTITION {})", driver, vfs.window, vfs.number),
                Err(error) => mind::println!("[INIT] {}: WINDOW {} FOR VFS_SERVER NOT SET: {:?}", driver, vfs.window, error),
            }
        }
    }
    // A live boot: the loader read the boot volume into memory from an El Torito entry (352-KRN-0268).
    fn live(&self) -> bool { self.boot_volume.kind == VOLUME_ELTORITO }
    // The directory link's files are in: data/link/, or ram:link/ on a live boot alone (205-KRN-0346).
    fn link_dir(&self) -> &'static str { if self.live() { LIVE_LINK_DIR } else { LINK_DIR } }
    // Whether vfs_server serves the boot volume: its root opens through a client of init's own.
    fn boot_volume_mounted(&mut self) -> bool {
        let Ok(keeper) = self.keeper("vfs_server") else { return false };
        let Ok(client) = ipc::mint_badged(keeper, CLIENT, 0) else { return false };
        let endpoint = Endpoint(client);
        let mounted = match mind::idl::vfs::root(endpoint, "") { Ok(Ok(handle)) => { let _ = mind::idl::vfs::close(endpoint, handle); true } _ => false };
        let _ = ipc::drop_cap(client);
        mounted
    }
    fn badged(&mut self, minted: &mut Minted, name: &str, badge: u16) -> Result<usize> { let keeper = self.keeper(name)?; minted.badged(keeper, CLIENT, badge) }
    // keystore's word on the device key (keystore.wit 1.6 `key-state`, answered to any client): whether it waits for the
    // owner's passphrase (308-KRN-0205). No keystore, or no answer, is no wait: the services start as they did.
    fn key_state(&mut self) -> Option<mind::idl::keystore::KeyState> {
        if !self.running(service_index("keystore")) { return None; }
        let client = ipc::mint_badged(self.keeper("keystore").ok()?, CLIENT, 0).ok()?;
        let state = mind::idl::keystore::key_state(Endpoint(client));
        let _ = ipc::drop_cap(client);
        state.ok().and_then(|state| state.ok())
    }
    fn key_waits(&mut self) -> bool { matches!(self.key_state(), Some(mind::idl::keystore::KeyState::Waiting)) }
    // Whether a keyed service waits for the passphrase: prepared at boot, not started since.
    fn passphrase_waits(&self) -> bool { (1..UNITS).any(|i| matches!(self.placed[i].off, Off::Passphrase) && self.prepared(i)) }
    // Once keystore holds the device key, the keyed services it held back start in boot order (308-KRN-0205).
    fn key_opened(&mut self) {
        if !self.passphrase_waits() || !matches!(self.key_state(), Some(mind::idl::keystore::KeyState::Held)) { return; }
        mind::println!("[INIT] keystore HOLDS THE DEVICE KEY: THE SERVICES THAT WAITED FOR IT START");
        let (mut waited, mut count) = ([0usize; UNITS], 0);
        for index in boot_order() { if matches!(self.placed[index].off, Off::Passphrase) && self.prepared(index) { waited[count] = index; count += 1; } }
        for &index in &waited[..count] {
            self.stopped[index] = false;
            self.placed[index].off = Off::No;
            match self.start(index) {
                Ok(pid) => mind::println!("[INIT] {} STARTED PID={}", unit_name(index), pid),
                Err(error) => mind::println!("[INIT] {} NOT STARTED: {:?}", unit_name(index), error),
            }
        }
    }
    // The keyboard service the shell's keymap talks to: the PS/2 driver if the machine has the controller, else the USB
    // HID driver, else the VirtIO one.
    fn keyboard(&self) -> &'static str { ["ps2_kbd", "usb_hid", "virtio_input"].into_iter().find(|&n| self.running(service_index(n))).unwrap_or("virtio_input") }

    // Before a driver is restarted (MC-6.3): its device stops DMA, then the DMA region is cleared, so the new instance
    // starts from a quiet device and no residue of the old one.
    fn quiesce(&mut self, index: usize) -> Result<()> {
        if self.running(index) {
            self.quarantined[index] = true;
            mind::println!("[INIT] {} STILL RUNNING: DMA RETAINED, NO RESTART", unit_name(index));
            return Err(Error::Other(ERR_BUSY));
        }
        // The driver's second device too (virtio_input's keyboard, audio_gw's second HD Audio function): one DMA region.
        for device in [self.devices[index], self.others[index]].into_iter().flatten() {
            if let Err(error) = platform::quiesce(device) {
                self.quarantined[index] = true;
                mind::println!("[INIT] {} QUIESCE FAILED: {:?}; DMA RETAINED, NO RESTART", unit_name(index), error);
                return Err(error);
            }
            mind::println!("[INIT] {} DEVICE QUIESCED", unit_name(index));
        }
        if unit_name(index) == "usb_host" && self.devices[index].is_none() && self.nodes.dwc3.is_some() {
            let bar = self.plans[index].as_ref().and_then(|p| p.grants.list[..p.grants.count].iter().find(|g| g.child as usize == SLOT_DEV0)).map(|g| g.own as usize);
            if !bar.is_some_and(hardware::halt_dwc3) {
                self.quarantined[index] = true;
                mind::println!("[INIT] PLATFORM XHCI NOT HALTED: DMA RETAINED, NO RESTART");
                return Err(Error::Other(ERR_BUSY));
            }
        }
        // The POCO C40's DWC2 (100005-DRV-0151): its core soft reset ends any transfer before the region is reused.
        if unit_name(index) == "usb_host" && self.devices[index].is_none() && self.nodes.jr510.dwc2_host_ready {
            let bar = self.plans[index].as_ref().and_then(|p| p.grants.list[..p.grants.count].iter().find(|g| g.child as usize == SLOT_DEV0)).map(|g| g.own as usize);
            if bar.is_some_and(|bar| !hardware::halt_dwc2(bar)) {
                self.quarantined[index] = true;
                mind::println!("[INIT] JR510 DWC2 NOT HALTED: DMA RETAINED, NO RESTART");
                return Err(Error::Other(ERR_BUSY));
            }
        }
        if unit_name(index) == "usb_host" && self.nodes.a733_ehci.iter().any(Option::is_some) {
            if let Some(plan) = self.plans[index].as_ref() {
                for grant in &plan.grants.list[..plan.grants.count] {
                    if mind::usb::EHCI.iter().any(|&(bar, _)| bar == grant.child as usize)
                        && mind::dev::device_config(grant.own as usize, 0).is_err()
                        && !hardware::halt_a733_usb(grant.own as usize) {
                        self.quarantined[index] = true;
                        mind::println!("[INIT] A733 EHCI/OHCI NOT HALTED: DMA RETAINED, NO RESTART");
                        return Err(Error::Other(ERR_BUSY));
                    }
                }
            }
        }
        // The NPU's core reset through its retained page before its pool is cleared or lent again (178-KRN-0341): the clocks,
        // resets and domain need the platform privilege, which init gave up at READY, so they stay as the first start left them.
        if unit_name(index) == "a733_npu" {
            let page = self.plans[index].as_ref().and_then(|p| p.grants.list[..p.grants.count].iter().find(|g| g.child as usize == SLOT_DEV0)).map(|g| g.own as usize);
            if !page.is_some_and(hardware::halt_a733_npu) {
                self.quarantined[index] = true;
                mind::println!("[INIT] A733 NPU NOT STOPPED: POOL RETAINED, NO RESTART");
                return Err(Error::Other(ERR_BUSY));
            }
            mind::println!("[INIT] A733 NPU DMA STOPPED THROUGH ITS RETAINED PAGE, ITS CLOCKS AND DOMAIN LEFT ON");
        }
        // The A733's video engine the same way (205-KRN-0477): the picture in work is waited for, never cut short.
        if unit_name(index) == "sunxi_ve" {
            let page = self.plans[index].as_ref().and_then(|p| p.grants.list[..p.grants.count].iter().find(|g| g.child as usize == SLOT_DEV0)).map(|g| g.own as usize);
            if !page.is_some_and(hardware::halt_a733_ve) {
                self.quarantined[index] = true;
                mind::println!("[INIT] A733 VIDEO ENGINE NOT STOPPED: POOL RETAINED, NO RESTART");
                return Err(Error::Other(ERR_BUSY));
            }
            mind::println!("[INIT] A733 VIDEO ENGINE STOPPED THROUGH ITS RETAINED PAGE, ITS CLOCKS AND DOMAIN LEFT ON");
        }
        if unit_name(index) == "a733_gmac" {
            let bar = self.plans[index].as_ref().and_then(|p| p.grants.list[..p.grants.count].iter().find(|g| g.child as usize == SLOT_DEV0)).map(|g| g.own as usize);
            if !bar.is_some_and(hardware::halt_a733_gmac) {
                self.quarantined[index] = true;
                mind::println!("[INIT] A733 GMAC RESET DID NOT COMPLETE; DMA RETAINED, NO RESTART");
                return Err(Error::Other(ERR_BUSY));
            }
            mind::println!("[INIT] A733 GMAC DMA STOPPED THROUGH ITS RETAINED MAC GRANT, REUSING BOOT CLOCKS AND PINS");
        }
        if let Some(slot) = self.dma[index] {
            // Cleared through a cached mapping and then dropped from the caches: a driver that mapped it cached (205-KRN-0476)
            // may have left lines there, to be read, or written over what the next instance's device writes.
            let cleared = mind::dev::Dma::map_cached(slot).and_then(|mut region| { let len = region.len(); region.bytes(0, len).fill(0); region.from_device(0, len) });
            if let Err(error) = cleared {
                self.quarantined[index] = true;
                mind::println!("[INIT] {} DMA CLEAR FAILED: {:?}; NO RESTART", unit_name(index), error);
                return Err(error);
            }
        }
        Ok(())
    }

    // The Zero 3's EMAC node as the tree says (100004-KRN-0305): its PHY, mode, delays and address.
    fn emac_tree(&self) -> Result<EmacTree> {
        let node = self.nodes.emac.ok_or(Error::NotFound)?;
        let base = hardware::object(PLATFORM_NODES, 0).and_then(|t| { let b = mind::nodes::read(t.1.as_slice()).and_then(|(_, mut r)| r.nth(node)).map(|n| n.regs[0][0]); hardware::done(t); b }).ok_or(Error::NotFound)?;
        let tree = hardware::object(PLATFORM_DEVICE_TREE, 0).ok_or(Error::NotFound)?;
        let read = fdt::Tree::open(tree.1.as_slice()).and_then(|t| emac_setup::read(&t, base)).map(|e| {
            let mut mode = mind::util::FixedBuf::<16>::new();
            let _ = core::fmt::Write::write_str(&mut mode, core::str::from_utf8(e.mode).unwrap_or(""));
            EmacTree { phy: e.phy, mode, tx_ps: e.tx_ps, rx_ps: e.rx_ps, mac: e.mac }
        });
        hardware::done(tree);
        read.ok_or_else(|| { mind::println!("[INIT] sun8i_emac: ITS NODE IS NOT IN THE DEVICE TREE'S COPY"); Error::NotFound })
    }

    // The H5 codec's audio PLL, clocks, resets and analog part in DRV's order (100004-KRN-0316), each a masked write the
    // kernel makes; `again` first puts the DMA engine and the codec into reset, as the gateway's region is used again.
    fn codec_open(&self, again: bool) -> Result<()> {
        use sunxi_codec_setup as codec;
        let (ccu, analog) = (self.nodes.ccu.ok_or(Error::NotFound)?, self.nodes.codec_analog.ok_or(Error::NotFound)?);
        if again { for (offset, mask, value) in codec::CLOSE { node_update(ccu, offset, mask, value)?; } }
        for (offset, mask, value) in codec::PLL { node_update(ccu, offset, mask, value)?; }
        let mut locked = false;
        for _ in 0..codec::LOCK_READS {
            if node_update(ccu, codec::PLL_AUDIO_CTRL, 0, 0)? & codec::PLL_LOCK != 0 { locked = true; break; }
            mind::time::sleep(1);
        }
        if !locked {
            mind::println!("[INIT] audio_gw: THE H5'S AUDIO PLL DID NOT LOCK IN {} MS: THE CODEC IS NOT OPENED", codec::LOCK_READS);
            return Err(Error::NotFound);
        }
        for (offset, mask, value) in codec::OPEN { node_update(ccu, offset, mask, value)?; }
        for (address, value) in codec::ANALOG {
            let mut read = 0;
            for (mask, step) in codec::analog_steps(address, value) { read = node_update(analog, 0, mask, step)?; }
            if read & 0xFF != value as u32 { mind::println!("[INIT] audio_gw: ANALOG REGISTER {:#04x} READS {:#04x}, {:#04x} WRITTEN", address, read & 0xFF, value); }
        }
        Ok(())
    }

    // The bytes of the H5's back buffers for sunxi_display's flip (100004-KRN-0319, 0323), when its nodes and a screen are there.
    fn flip_bytes(&self) -> Option<usize> {
        (self.nodes.de2_mixer.is_some() && self.nodes.tcon_tv.is_some() && self.screen())
            .then(|| mind::nodes::FLIP_BUFFERS * self.fb.1.next_multiple_of(4096))
    }

    // Whether the kernel has a boot screen, by its shape (100004-KRN-0325): init's own BootInfo maps none, so its fb_ptr is null.
    fn screen(&self) -> bool { self.fb.1 != 0 && self.fb.2 != 0 && self.fb.3 != 0 }

    // The H616's display clocks, resets and SRAM C in DRV's order (100004-KRN-0320), each a masked write the kernel makes,
    // PLL_VIDEO0's lock read for up to 10 ms after its writes; `again` first asserts the DE's, TCON TV's and HDMI's
    // resets, as the region is used again. The TCON TV's clock made, in kHz, read back.
    fn display_open(&self, again: bool) -> Result<u32> {
        use display_ccu as ccu;
        let ccu_node = self.nodes.ccu.ok_or(Error::NotFound)?;
        let write = |w: &ccu::Write| {
            let node = match w.node { ccu::Node::Ccu => Some(ccu_node), ccu::Node::Syscon => self.nodes.syscon };
            node_update(node.ok_or(Error::NotFound)?, w.offset, w.mask, w.value)
        };
        if again { for w in &ccu::STOP { write(w)?; } }
        for (n, w) in ccu::OPEN.iter().enumerate() {
            if n == ccu::WAIT_LOCK_AFTER {
                let mut locked = false;
                for _ in 0..10 {
                    if node_update(ccu_node, ccu::PLL_VIDEO0, 0, 0)? & ccu::PLL_LOCK != 0 { locked = true; break; }
                    mind::time::sleep(1);
                }
                if !locked { mind::println!("[INIT] sunxi_display: PLL_VIDEO0 DID NOT LOCK IN 10 MS: THE DISPLAY IS NOT OPENED"); return Err(Error::NotFound); }
            }
            write(w)?;
        }
        let video0 = ccu::pll_video_khz(node_update(ccu_node, ccu::PLL_VIDEO0, 0, 0)?);
        ccu::tcon_tv_khz(node_update(ccu_node, ccu::TCON_TV0_CLK, 0, 0)?, video0).ok_or(Error::NotFound)
    }

    // The registers a restart of a started or prepared service writes, asked for while init holds the platform privilege and
    // kept (100004-KRN-0464): before, `sun8i_emac`, the H5's codec and the H616's screen could not start again after READY.
    fn keep_restart_nodes(&self) {
        use node_restart::Unit;
        let mut kept: [Option<usize>; 4] = [None; 4];
        let mut said = mind::util::FixedBuf::<96>::new();
        for name in ["sun8i_emac", "audio_gw", "sunxi_display"] {
            let opened = match name { "audio_gw" => self.nodes.codec.is_some(), "sunxi_display" => self.nodes.h616_display.iter().all(Option::is_some), _ => true };
            if !opened || self.plans[service_index(name)].is_none() { continue; }
            for &unit in node_restart::units(name) {
                let node = match unit { Unit::Ccu => self.nodes.ccu, Unit::Syscon => self.nodes.syscon, Unit::Pins => self.nodes.pins, Unit::CodecAnalog => self.nodes.codec_analog };
                let (Some(node), at) = (node, unit as usize) else { continue };
                if kept[at].is_some() { continue; }
                match platform::cap(PLATFORM_NODE, node, 0) {
                    Ok(_) => { kept[at] = Some(node); let _ = core::fmt::Write::write_fmt(&mut said, format_args!(" {:?}", unit)); }
                    Err(error) => mind::println!("[INIT] {}: {:?} NOT KEPT ({:?}): IT DOES NOT START AGAIN AFTER READY", name, unit, error),
                }
            }
        }
        if kept.iter().any(Option::is_some) { mind::println!("[INIT] KEPT PAST READY FOR RESTARTS, THE REGISTERS OF:{} (MC-3.12)", said.as_str()); }
    }

    // The H5's CIR in DRV's order (100004-KRN-0317): its reset, bus and module clocks in the R_PRCM, PL11's function and
    // pull-up in R_PIO, before its page is lent; the IR module clock read back for the driver's `clock=`.
    fn ir_open(&self) -> Result<u32> {
        let at = |block| match block { cir::Block::RCcu => self.nodes.r_ccu, cir::Block::RPins => self.nodes.r_pins };
        for (block, offset, mask, value) in cir::H5_OPEN { node_update(at(block).ok_or(Error::NotFound)?, offset, mask, value)?; }
        let (block, offset) = cir::H5_IR_CLOCK;
        node_update(at(block).ok_or(Error::NotFound)?, offset, 0, 0)
    }

    // The EMAC's clocks, reset, pins and clock register in DRV's order, each a masked write the kernel makes; `again`
    // asserts its reset first. The clock register's value as written.
    fn emac_open(&self, emac: &EmacTree, again: bool) -> Result<u32> {
        let at = |block| match block { emac_setup::Block::Ccu => self.nodes.ccu, emac_setup::Block::Pins => self.nodes.pins, emac_setup::Block::Syscon => self.nodes.syscon };
        let bits = emac_setup::syscon_bits(emac.mode.as_str().as_bytes(), emac.tx_ps, emac.rx_ps)
            .ok_or_else(|| { mind::println!("[INIT] sun8i_emac: MODE {} WITH DELAYS {} AND {} PS: NOT A CLOCK REGISTER'S VALUE", emac.mode.as_str(), emac.tx_ps, emac.rx_ps); Error::NotFound })?;
        let stop = again.then_some(emac_setup::H616_EMAC0_STOP);
        for (block, offset, mask, value) in stop.into_iter().chain(emac_setup::H616_EMAC0) {
            node_update(at(block).ok_or(Error::NotFound)?, offset, mask, value)?;
        }
        let (block, offset, mask) = emac_setup::SYSCON_EMAC;
        node_update(at(block).ok_or(Error::NotFound)?, offset, mask, bits)
    }

    fn gmac_write(&self, w: a733_gmac::Write) -> Result<()> {
        let b = self.nodes.a733_gmac.ok_or(Error::NotFound)?;
        let node = match w.block { a733_gmac::Block::Ccu => b.ccu, a733_gmac::Block::Pins => b.pins };
        let actual = node_update(node, w.offset, w.mask, w.value)?;
        if actual & w.verify != w.value & w.verify {
            mind::println!("[INIT] A733 GMAC SETUP +{:#X}: READBACK {:#X}, EXPECTED {:#X}/{:#X}", w.offset, actual, w.value, w.verify);
            return Err(Error::Other(ERR_BUSY));
        }
        Ok(())
    }

    fn gmac_open(&self) -> Result<()> {
        let b = self.nodes.a733_gmac.ok_or(Error::NotFound)?;
        let pll = node_update(b.ccu, 0x20, 0, 0)?;
        if pll != 0xf9004a00 {
            mind::println!("[INIT] A733 GMAC PLL-PERI0 REFUSED: {:#X}, EXPECTED QUALIFIED 0xF9004A00", pll);
            return Err(Error::NotFound);
        }
        a733_gmac::setup(|w| self.gmac_write(w), || { mind::time::sleep(1); }, || {
            // Never a node init never lends or writes (100005-KRN-0361).
            if hardware::never_lent(b.mac) { return Err(Error::Rights); }
            let slot = platform::cap(PLATFORM_MMIO, b.mac, 1)?;
            // The mapping ends before the temporary capability is dropped, including on a readback error.
            let configured = mind::dev::Mmio::map(slot).and_then(|regs| {
                for (offset, mask, value) in a733_gmac::SYSCFG {
                    let old = regs.read32(offset);
                    let new = (old & !mask) | (value & mask);
                    regs.write32(offset, new);
                    let actual = regs.read32(offset);
                    mind::println!("[INIT] A733 GMAC SYSCFG +{:#X}: {:#X} -> {:#X}, READBACK {:#X}", offset, old, new, actual);
                    if actual & mask != new & mask { return Err(Error::Other(ERR_BUSY)); }
                }
                Ok(())
            });
            ipc::drop_cap(slot)?;
            configured
        })
    }

    // The A733's NPU powered, its resets released and clocked (on), or stopped with R_PPU put back as found (off), by
    // a733_npu's checked list (178-KRN-0341 part B).
    fn npu_power(&self, on: bool) -> Result<()> {
        let b = self.nodes.a733_npu.ok_or(Error::NotFound)?;
        let at = |block| match block { a733_npu::Block::RCcu => b.r_ccu, a733_npu::Block::Pck => b.pck, a733_npu::Block::Ccu => b.ccu };
        let io = |w: a733_npu::Write| node_update(at(w.block), w.offset, w.mask, w.value);
        let done = if on {
            a733_npu::power_on(io, || { mind::time::sleep(1); }).map(|r| NPU_R_PPU_OFF.store(r.r_ppu_off, core::sync::atomic::Ordering::Relaxed))
        } else {
            let restore = a733_npu::Restore { r_ppu_off: NPU_R_PPU_OFF.load(core::sync::atomic::Ordering::Relaxed) };
            a733_npu::power_off(io, || { mind::time::sleep(1); }, restore)
        };
        done.map_err(|why| { mind::println!("[INIT] A733 NPU {}: {:?}", if on { "NOT POWERED" } else { "NOT STOPPED" }, why); Error::Other(ERR_BUSY) })
    }

    // The A733's video engine powered, its reset released and clocked by a733_ve's checked list (205-KRN-0477): what `ve_off`
    // needs to put the shared R_PPU gate back.
    fn ve_on(b: a733_ve::Binding) -> Result<a733_npu::Restore> {
        a733_ve::power_on(|w| node_update(b.at(w.block), w.offset, w.mask, w.value), || { mind::time::sleep(1); })
            .map_err(|why| { mind::println!("[INIT] A733 VIDEO ENGINE NOT POWERED: {:?}", why); Error::NotFound })
    }

    fn ve_off(b: a733_ve::Binding, restore: a733_npu::Restore) {
        if let Err(why) = a733_ve::power_off(|w| node_update(b.at(w.block), w.offset, w.mask, w.value), || { mind::time::sleep(1); }, restore) {
            mind::println!("[INIT] A733 VIDEO ENGINE NOT SWITCHED OFF: {:?}", why);
        }
    }

    // What `sunxi_ve` gets of the powered engine: the decoder's page alone, the line and the pool.
    fn ve_grants(&mut self, index: usize, minted: &mut Minted, grants: &mut Grants, b: a733_ve::Binding) -> Result<()> {
        // The node's pages hold the encoder's too, a node of its own, so they are taken whole and one is lent.
        let whole = minted.mint(PLATFORM_MMIO_WITH_SHARERS, b.ve, 0)?;
        grants.add(SLOT_DEV0, minted.window(whole, a733_ve::PAGE)?, 0);
        // A line the kernel refuses leaves the service polling, said once.
        match minted.mint(PLATFORM_NODE_IRQ, b.ve, 0) {
            Ok(line) => grants.add(SLOT_IRQ, line, 0),
            Err(e) => mind::println!("[INIT] sunxi_ve: SPI {} NOT LENT ({:?}): THE SERVICE POLLS", a733_ve::LINE, e),
        }
        let pool = self.dma(index, mind::nodes::PICTURE_POOL_BYTES)?;
        grants.copy(SLOT_MEM, pool, 0);
        grants.add(SLOT_SERVICE, self.server(minted, "sunxi_ve")?, ALL);
        Ok(())
    }

    // BLDO5 and CLDO1 as the AXP8191 reports them, through a client of sunxi_i2c#1 of init's own for this read alone
    // (205-KRN-0389): both on at 1.8 V, or the radio is left off.
    fn radio_rails(&mut self) -> Result<(u32, u32)> {
        let unit = service_index("sunxi_i2c#1");
        if !self.running(unit) { mind::println!("[INIT] aic8800 NOT STARTED: NO S_TWI0 SERVICE TO READ ITS RAILS"); return Err(Error::NotFound); }
        let keeper = self.keeper("sunxi_i2c#1")?;
        let client = ipc::mint_badged(keeper, CLIENT, sunxi_i2c_clients::BADGE_AXP8191)?;
        let mut bytes = [0u8; 3];
        let mut failed = None;
        for (k, &register) in a733_rails::REGISTERS.iter().enumerate() {
            let mut out = [0u8; 1];
            match mind::idl::i2c::transfer(Endpoint(client), a733_rails::AXP8191, &[register], 1, &mut out) {
                Ok(Ok(1)) => bytes[k] = out[0],
                other => { failed = Some((register, other.map(|r| r.map(|_| ())))); break; }
            }
        }
        let _ = ipc::drop_cap(client);
        if let Some((register, why)) = failed {
            mind::println!("[INIT] aic8800 NOT STARTED: AXP8191 +{:#X} NOT READ ({:?})", register, why);
            return Err(Error::NotFound);
        }
        let (bldo5, cldo1) = a733_rails::read(bytes[0], bytes[1], bytes[2]);
        mind::println!("[INIT] aic8800: AXP8191 SWITCHES {:#04X}, BLDO5 {} UV, CLDO1 {} UV", bytes[0], bldo5, cldo1);
        if !a733_rails::ready(bytes[0], bytes[1], bytes[2]) {
            mind::println!("[INIT] aic8800 NOT STARTED: THE RAILS ARE NOT BOTH ON AT 1.8 V");
            return Err(Error::NotFound);
        }
        Ok((bldo5, cldo1))
    }

    // The A733 codec's supply, BLDO4, on once a boot (205-KRN-0399): the switches and its voltage read, the one value written,
    // read back. The firmware leaves it off, and the codec then does not acknowledge.
    fn codec_rail(&mut self) -> Result<()> {
        if !self.running(service_index("sunxi_i2c#1")) { mind::println!("[INIT] A733 CODEC'S RAIL: NO S_TWI0 SERVICE"); return Err(Error::NotFound); }
        let keeper = self.keeper("sunxi_i2c#1")?;
        let client = ipc::mint_badged(keeper, CLIENT, sunxi_i2c_clients::BADGE_ES8389_RAIL)?;
        let ask = |write: &[u8], back: &mut [u8]| match mind::idl::i2c::transfer(Endpoint(client), a733_rails::AXP8191, write, back.len() as u8, back) {
            Ok(Ok(n)) if n as usize == back.len() => Ok(()),
            other => { mind::println!("[INIT] A733 CODEC'S RAIL: AXP8191 {:02X?} FAILED ({:?})", write, other.map(|r| r.map(|_| ()))); Err(Error::NotFound) }
        };
        let done = (|| {
            let [switches, voltage] = a733_rails::CODEC_REGISTERS;
            let (mut was, mut level, mut now) = ([0u8; 1], [0u8; 1], [0u8; 1]);
            ask(&[switches], &mut was)?; ask(&[voltage], &mut level)?;
            match a733_rails::codec_rail(was[0], level[0]) {
                a733_rails::CodecRail::On => return Ok(()),
                a733_rails::CodecRail::Refused => { mind::println!("[INIT] A733 CODEC'S RAIL LEFT ALONE: AXP8191 SWITCHES {:#04X}, BLDO4 {:#04X} ARE NOT AS KNOWN", was[0], level[0]); return Err(Error::NotFound); }
                a733_rails::CodecRail::SwitchOn => ask(&sunxi_i2c_clients::ES8389_RAIL_ON, &mut [])?,
            }
            ask(&[switches], &mut now)?;
            mind::println!("[INIT] A733 CODEC'S RAIL: AXP8191 SWITCHES {:#04X} -> {:#04X}, BLDO4 1.8 V", was[0], now[0]);
            if now[0] != a733_rails::SWITCHES_CODEC { return Err(Error::NotFound); }
            mind::time::sleep(a733_rails::CODEC_RAIL_MS);
            Ok(())
        })();
        let _ = ipc::drop_cap(client);
        done
    }

    // SDC1, the radio's enable and Bluetooth's wake as Linux leaves them (205-DRV-0141, 205-BLT-0017): each masked write read
    // back, PM3 low, PM1 low then high. The card clock's source is PLL-PERI0 where it runs, else the oscillator (205-DRV-0193);
    // the card clock at divider 0, for the driver.
    fn sdio_open(&self, b: &a733_sdio::Binding) -> Result<u64> {
        let before = [node_update(b.ccu, a733_sdio::CLOCK, 0, 0)?, node_update(b.ccu, a733_sdio::GATE, 0, 0)?,
                      node_update(b.pins, a733_sdio::PG_MUX, 0, 0)?, node_update(b.r_pio, a733_sdio::PM_MUX, 0, 0)?, node_update(b.r_pio, a733_sdio::PM_DATA, 0, 0)?,
                      node_update(b.ccu, a733_sdio::MSI_LITE1, 0, 0)?];
        mind::println!("[INIT] A733 SDC1 FOUND: CLOCK {:#X}, GATE {:#X}, MSI-LITE1 {:#X}, PG {:#X}, PM {:#X}, PM DATA {:#X}", before[0], before[1], before[5], before[2], before[3], before[4]);
        let pll = node_update(b.ccu, a733_sdio::PLL_PERI0, 0, 0)?;
        let clock = a733_sdio::clock(pll);
        for w in a733_sdio::setup(clock) {
            let node = match w.block { a733_sdio::Block::Ccu => b.ccu, a733_sdio::Block::Pins => b.pins, a733_sdio::Block::RPins => b.r_pio };
            let actual = node_update(node, w.offset, w.mask, w.value)?;
            if actual & w.mask != w.value & w.mask {
                mind::println!("[INIT] A733 SDC1 SETUP +{:#X}: READBACK {:#X}, EXPECTED {:#X}/{:#X}", w.offset, actual, w.value, w.mask);
                return Err(Error::Other(ERR_BUSY));
            }
            if w.settle_ms > 0 { let _ = mind::time::sleep(w.settle_ms); }
        }
        mind::println!("[INIT] A733 SDC1: MSI-LITE1 OPEN, {}, PG0..PG5 SDC1, PM1 PULSED, PM3 LOW", if clock == a733_sdio::PERIPHERALS { "PLL-PERI0'S 400 MHZ OVER 4" } else { "24 MHZ OSCILLATOR" });
        if clock == a733_sdio::OSCILLATOR { mind::println!("[INIT] A733 SDC1: PLL-PERI0 {:#X} IS NOT AT 1200 MHZ, LOCKED: THE RADIO'S BUS STAYS AT 12 MHZ OR LESS", pll); }
        Ok(clock.card_hz)
    }

    // The A733's NPU where it runs jobs: with link.conf's `npu-job` alone (178-KRN-0341, 178-KRN-0470).
    fn npu_for_jobs(&self) -> Option<a733_npu::Binding> { self.nodes.a733_npu.filter(|_| self.link_word("npu-job")) }

    // The A733's NPU with link.conf's `npu-identity` (178-KRN-0341): powered, its resets released and clocked by the kernel's
    // masked writes from a733_npu's list, its identity read through its page held for that moment, then stopped again, as
    // no service has it yet. Each step's readback is checked; any failure stops what started.
    fn npu_identity(&self) {
        // With `npu-job` the NPU is a733_npu's: its read is the service's, not init's.
        let Some(b) = self.nodes.a733_npu.filter(|_| self.link_word("npu-identity") && !self.link_word("npu-job")) else { return };
        let at = |block| match block { a733_npu::Block::RCcu => b.r_ccu, a733_npu::Block::Pck => b.pck, a733_npu::Block::Ccu => b.ccu };
        let io = |w: a733_npu::Write| node_update(at(w.block), w.offset, w.mask, w.value);
        let before: [u32; 4] = [(a733_npu::Block::Pck, a733_npu::PWSR), (a733_npu::Block::Ccu, 0xb00), (a733_npu::Block::Ccu, 0xb04), (a733_npu::Block::RCcu, 0x1ac)]
            .map(|(block, offset)| io(a733_npu::read(block, offset)).unwrap_or(!0));
        mind::println!("[INIT] A733 NPU BEFORE: PCK STATUS {:#x}, CLOCK {:#010x}, BUS {:#010x}, R_PPU {:#x}", before[0], before[1], before[2], before[3]);
        let restore = match a733_npu::power_on(io, || { mind::time::sleep(1); }) {
            Ok(restore) => restore,
            Err(why) => { mind::println!("[INIT] A733 NPU NOT POWERED: {:?}", why); return; }
        };
        if hardware::never_lent(b.npu) { mind::println!("[INIT] A733 NPU NODE NEVER LENT"); }
        else {
            // The mapping ends before the temporary capability is dropped.
            let read = platform::cap(PLATFORM_MMIO, b.npu, 0).and_then(|slot| {
                let words = mind::dev::Mmio::map(slot).map(|regs| (a733_npu::identity(|o| regs.read32(o)), a733_npu::LOGGED.map(|(o, _)| regs.read32(o))));
                let _ = ipc::drop_cap(slot);
                words
            });
            match read {
                Ok(((words, ours), logged)) => {
                    for ((offset, want, name), got) in a733_npu::IDENTITY.into_iter().zip(words) {
                        mind::println!("[INIT] A733 NPU {} +{:#x}: {:#010x}{}", name, offset, got, if got == want { "" } else { " (NOT THIS BOARD'S)" });
                    }
                    for ((offset, name), got) in a733_npu::LOGGED.into_iter().zip(logged) { mind::println!("[INIT] A733 NPU {} +{:#x}: {:#010x}", name, offset, got); }
                    mind::println!("[INIT] A733 NPU IDENTITY {}", if ours { "MATCHES VIP9000NANODI PID 0x1000003B" } else { "DIFFERS: NOT THIS BOARD'S NPU" });
                }
                Err(e) => mind::println!("[INIT] A733 NPU PAGE NOT MAPPED: {:?}", e),
            }
        }
        match a733_npu::power_off(io, || { mind::time::sleep(1); }, restore) {
            Ok(()) => mind::println!("[INIT] A733 NPU STOPPED: CLOCKS OFF, RESETS HELD, DOMAIN OFF{}", if restore.r_ppu_off { ", R_PPU GATE OFF AGAIN" } else { "" }),
            Err(why) => mind::println!("[INIT] A733 NPU NOT STOPPED: {:?}", why),
        }
    }

    fn wired_cards(&self) -> [Option<&'static str>; 2] {
        let mut result = [None; 2]; let mut count = 0;
        for name in ["virtio_net", "virtio_net#1", "rtl8168", "rtl8168#1", "sun8i_emac", "a733_gmac"] {
            if self.plans[Self::index(name).unwrap()].is_some() && count < result.len() { result[count] = Some(name); count += 1; }
        }
        result
    }

    fn dma(&mut self, index: usize, bytes: usize) -> Result<usize> {
        if let Some(slot) = self.dma[index] { return Ok(slot); }
        let slot = platform::cap(PLATFORM_DMA, bytes, 0)?;
        self.dma[index] = Some(slot);
        Ok(slot)
    }

    // A PCI device BAR of the expected kind (port range or MMIO), or NotFound; the device may master at once.
    fn bar(minted: &mut Minted, device: usize, bar: usize, kind: usize) -> Result<usize> { Self::bar_as(PLATFORM_DEVICE_BAR, minted, device, bar, kind) }

    // `grant`: PLATFORM_DEVICE_BAR, or PLATFORM_DEVICE_BAR_IDLE, with which the device masters once its driver asks for it.
    fn bar_as(grant: usize, minted: &mut Minted, device: usize, bar: usize, kind: usize) -> Result<usize> {
        // A BAR that shared its page with another kind of device moves when granted (211-KRN-0021): logged here, as a
        // machine without COM1 shows no kernel line by then.
        let at = || mind::dev::device_config_at(SLOT_DEV0, device, 0x10 + 4 * bar).map(|v| v & !0xF).unwrap_or(0);
        let before = at();
        let slot = minted.mint(grant, device, bar)?;
        let after = at();
        if after != before { mind::println!("[INIT] DEVICE {} BAR {}: REGISTERS MOVED FROM {:08X} TO {:08X}, A PAGE OF THEIR OWN", device, bar, before, after); }
        if cap_info(slot).0 == kind { Ok(slot) } else { Err(Error::NotFound) }
    }

    // Starts boot service `index` with its capabilities; Err(NotFound) if its hardware is absent.
    fn start(&mut self, index: usize) -> Result<u64> {
        let name = unit_name(index);
        if index == 0 || self.running(index) { return Err(Error::Other(ERR_BUSY)); }
        if let Some(mut plan) = self.plans[index] {
            // A restart, or a start a safe start prepared: the device was stopped; the same capabilities are granted, and
            // a flow the policy names since (801-KRN-0250).
            if let Some(device) = self.devices[index] {
                if matches!(services::base(name), "rtl8168" | "rtw89_wifi" | "rtw88_wifi" | "nvme") {
                    platform::registers_only(device)?;
                } else { platform::resume(device)?; }
            }
            if let Some(device) = self.others[index] { platform::resume(device)?; }
            // A node has no PCI quiesce: the EMAC's reset is asserted, then it is opened again (100004-KRN-0305).
            if services::base(name) == "sun8i_emac" { let emac = self.emac_tree()?; self.emac_open(&emac, true)?; }
            // The H5 codec's DMA engine runs in a circle until reset: reset, then opened again (100004-KRN-0316).
            if services::base(name) == "audio_gw" && self.nodes.codec.is_some() { self.codec_open(true)?; }
            // The H616's DE reads the region until its reset: reset, then opened again (100004-KRN-0320).
            if services::base(name) == "sunxi_display" && self.nodes.h616_display.iter().all(Option::is_some) { self.display_open(true)?; }
            self.late_flow(index, &mut plan);
            let pid = self.spawn(index, plan)?;
            // A block driver started again holds no window: the store's is set again once its partition is checked (307-KRN-0177).
            if let Some(store) = self.store_part.flatten().filter(|store| store.driver == name) { self.store_window_again(store); }
            self.vfs_windows_again(name);
            return Ok(pid);
        }
        let (plan, mut minted) = self.plan(index)?;
        let pid = self.spawn(index, plan)?;
        minted.count = 0; // kept for restarts
        self.plans[index] = Some(plan);
        Ok(pid)
    }

    // A service a safe start leaves out (000-KRN-0131): its capabilities are minted while init holds the platform
    // privilege and kept, its devices stopped, so that `svc start` can start it once the privilege is dropped.
    fn prepare(&mut self, index: usize) -> Result<()> {
        let (plan, mut minted) = self.plan(index)?;
        minted.count = 0;
        self.plans[index] = Some(plan);
        self.stopped[index] = true;
        for device in [self.devices[index], self.others[index]].into_iter().flatten() {
            if let Err(error) = platform::quiesce(device) { mind::println!("[INIT] {} QUIESCE FAILED: {:?}", unit_name(index), error); }
        }
        Ok(())
    }
    // Prepared by a safe start or left off by data/services.txt, and not started since.
    fn prepared(&self, index: usize) -> bool { self.plans[index].is_some() && self.pids[index] == 0 }
    // Running, or prepared: its clients answer ERR_PEER until `svc start` starts it.
    fn present(&self, name: &str) -> bool { let index = service_index(name); self.running(index) || self.prepared(index) }

    // Makes `dir` on the named volume if it is missing, through a client with `badge` that init drops at once.
    fn make_dir(&mut self, badge: u16, dir: &str) -> Result<()> {
        let client = ipc::mint_badged(self.keeper("vfs_server")?, CLIENT, badge)?;
        let files = Endpoint(client);
        let made = (|| -> Result<()> {
            let (volume, path) = mind::fs::split(dir);
            let root = vfs::root(files, volume)?.map_err(|_| Error::NotFound)?;
            let dir = vfs::open_dir(files, root, path, true);
            let _ = vfs::close(files, root);
            let _ = vfs::close(files, dir?.map_err(|_| Error::Rights)?);
            Ok(())
        })();
        let _ = ipc::drop_cap(client);
        made
    }

    // The client of nnd init keeps for the shell, with the right to badge: the shell holds a copy, so that revoking this
    // one's descendants ends every client an old shell minted (262-KRN-0178).
    // The clipboard's client init keeps for the shell, with the right to badge (000-KRN-0235): the shell mints a manager's
    // copy and programs' copies from it, and every one goes when a new shell starts.
    fn shell_clipboard(&mut self) -> Result<usize> {
        if let Some(slot) = self.shell_clipboard { return Ok(slot); }
        let slot = ipc::mint(self.keeper("clipboard")?, CLIENT | CAP_BADGE, 0, 0)?;
        self.shell_clipboard = Some(slot);
        Ok(slot)
    }

    fn shell_nn(&mut self) -> Result<usize> {
        if let Some(slot) = self.shell_nn { return Ok(slot); }
        let slot = ipc::mint(self.keeper("nnd")?, CLIENT | CAP_BADGE, 0, 0)?;
        self.shell_nn = Some(slot);
        Ok(slot)
    }

    // nnd's line of data/memory.conf, read at each start as the loader reads a program's (262-KRN-0178): its MiB as its
    // quota and its argument `--memory`, and the right to start workers, at most NND_TASKS live; without a line the
    // default quota and none.
    fn nnd_memory(&mut self, mut plan: Plan) -> Plan {
        let line = self.memory_line("nnd");
        let mut args = mind::util::FixedBuf::<ARGS_KEPT>::new();
        match line {
            Some(mib) => {
                let mib = if mib == 0 { (HEAP_MAX_BYTES >> 20) as u16 } else { mib };
                plan.flags |= SPAWN_WORKERS;
                plan.quota = Quota { tasks: NND_TASKS, endpoints: 1, memory_mib: mib };
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("--memory {}", mib));
                mind::println!("[INIT] nnd: {} MIB AND WORKERS BY {}", mib, mind::memconf::FILE);
            }
            None => {
                plan.flags &= !SPAWN_WORKERS;
                plan.quota = Quota { endpoints: 1, ..Quota::default() };
                mind::println!("[INIT] nnd: NO LINE IN {}: {} MIB, NO WORKERS", mind::memconf::FILE, HEAP_MAX_BYTES >> 20);
            }
        }
        plan.args = ([0; ARGS_KEPT], args.as_str().len());
        plan.args.0[..plan.args.1].copy_from_slice(args.as_str().as_bytes());
        plan
    }

    // display's second output by data/displays.txt (213-KRN-0281): its word, else off, and the log says which.
    fn second_output(&mut self) -> mind::displays::Output {
        let mut text = [0u8; mind::displays::MAX];
        let length = self.read_boot_file(mind::displays::FILE, &mut text);
        let read = core::str::from_utf8(&text[..length]).map_err(|_| Some("not UTF-8")).and_then(mind::displays::second_output);
        match read {
            Ok(output) => { mind::println!("[INIT] display: SECOND OUTPUT {} BY {}", output.word(), mind::displays::FILE); output }
            Err(None) => { mind::println!("[INIT] display: NO `output second` LINE IN {}: off", mind::displays::FILE); mind::displays::Output::Off }
            Err(Some(word)) => { mind::println!("[INIT] display: `output second {}` IN {} IS NOT off, read OR light: off", word, mind::displays::FILE); mind::displays::Output::Off }
        }
    }

    // A service's line of data/memory.conf, its MiB, read at each start; None without one.
    fn memory_line(&mut self, name: &str) -> Option<u16> {
        let mut text = [0u8; mind::memconf::MAX];
        let length = self.read_boot_file(mind::memconf::FILE, &mut text);
        core::str::from_utf8(&text[..length]).ok().and_then(|text| mind::memconf::mib(text, name))
    }

    // tts's quota by its line of data/memory.conf, read at each start, for the neural voice (252-KRN-0230): its MiB, 0 for
    // HEAP_MAX_BYTES, and workers for its products as nnd's (178-KRN-0337); without a line the default quota and none.
    fn tts_memory(&mut self, mut plan: Plan) -> Plan {
        match self.memory_line("tts") {
            Some(mib) => {
                let mib = if mib == 0 { (HEAP_MAX_BYTES >> 20) as u16 } else { mib };
                plan.flags |= SPAWN_WORKERS;
                plan.quota = Quota { tasks: NND_TASKS, memory_mib: mib, ..Quota::default() };
                mind::println!("[INIT] tts: {} MIB AND WORKERS BY {}", mib, mind::memconf::FILE);
            }
            None => {
                plan.flags &= !SPAWN_WORKERS;
                plan.quota = Quota::default();
                mind::println!("[INIT] tts: NO LINE IN {}: THE DEFAULT QUOTA, NO WORKERS", mind::memconf::FILE);
            }
        }
        plan
    }

    // A file of the boot volume read into `text` through a reader's client of init's own; 0 bytes when it is absent.
    fn read_boot_file(&mut self, path: &str, text: &mut [u8]) -> usize {
        let Ok(client) = self.keeper("vfs_server").and_then(|keeper| ipc::mint_badged(keeper, CLIENT, mind::fs::BADGE_READER).map_err(Into::into)) else { return 0 };
        let files = Endpoint(client);
        let mut done = 0;
        if let Ok(Ok(root)) = vfs::root(files, "") {
            if let Ok(Ok(file)) = vfs::open(files, root, path, 0) {
                while done < text.len() {
                    let want = (text.len() - done).min(mind::fs::CHUNK);
                    match vfs::read(files, file, done as u32, want as u32, &mut text[done..done + want]) { Ok(Ok(got)) if got > 0 => done += got, _ => break }
                }
                let _ = vfs::close(files, file);
            }
            let _ = vfs::close(files, root);
        }
        let _ = ipc::drop_cap(client);
        done
    }

    // A client confined to `dir`, writable or not (750-KRN-0120, for 800-KRN-0128 and 750-KRN-0119), asked of vfs_server
    // through a client with `badge` that init drops at once; `make` makes the directory if it is missing. `dir` is on the
    // boot volume, or names a volume whose root it stands for (`models:`, 262-KRN-0178).
    fn scope(&mut self, badge: u16, dir: &str, writable: bool, make: bool) -> Result<usize> {
        let keeper = self.keeper("vfs_server")?;
        let client = ipc::mint_badged(keeper, CLIENT, badge)?;
        let files = Endpoint(client);
        let scoped = (|| -> Result<usize> {
            let (volume, path) = mind::fs::split(dir);
            let root = vfs::root(files, volume)?.map_err(|_| Error::NotFound)?;
            let dir = if path.is_empty() { Ok(Ok(root)) } else {
                let dir = vfs::open_dir(files, root, path, make);
                let _ = vfs::close(files, root);
                dir
            };
            let dir = dir?.map_err(|_| Error::NotFound)?;
            let made = vfs::scope(files, dir, writable, RECEIVED);
            let _ = vfs::close(files, dir);
            made?.map_err(|_| Error::Rights)?;
            let slot = ipc::mint(RECEIVED, u8::MAX, 0, 0);
            let _ = ipc::drop_cap(RECEIVED);
            Ok(slot?)
        })();
        let _ = ipc::drop_cap(client);
        scoped
    }

    // The scopes made for a service's start are its own from its start (000-KRN-0287), as the loader's are a program's:
    // vfs_server then never ends one the service has not opened yet when another scope is made a minute on.
    fn adopt(&mut self, name: &str, pid: u64, badges: &[u16]) {
        if badges.is_empty() { return; }
        let Ok(keeper) = self.keeper("vfs_server") else { return };
        let Ok(client) = ipc::mint_badged(keeper, CLIENT, mind::fs::BADGE_READER) else { return };
        for &badge in badges {
            if !matches!(vfs::adopt(Endpoint(client), badge, pid), Ok(Ok(()))) { mind::println!("[INIT] {}: SCOPE {:#x} NOT KEPT FOR PID {}", name, badge, pid); }
        }
        let _ = ipc::drop_cap(client);
    }

    // The capabilities boot service `index` starts with, and what was minted for them; Err(NotFound) if its hardware is
    // absent.
    fn plan(&mut self, index: usize) -> Result<(Plan, Minted)> {
        self.waits_for = None;
        let name = unit_name(index);
        let (image, instance) = unit_image(index);
        let mut minted = Minted::new();
        let mut grants = Grants::new();
        let mut flags = SPAWN_SERVICE;
        let mut args = mind::util::FixedBuf::<ARGS_KEPT>::new();
        match BOOT_SERVICES[image] {
            // LEGACY: CMOS RTC (ISA ports), PS/2 keyboard controller and primary IDE channel below (docs/legacy.md).
            // The PL031, an Allwinner board's RTC with its compatible string (its page whole where an R_INTC shares it), or
            // on aarch64 with neither no device: rtc then keeps a clock in memory (100004-KRN-0312, for 100004-MOB-0016).
            "rtc" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "rtc")?, ALL);
                match self.nodes.rtc {
                    Some((node, compatible, whole)) => match minted.mint(if whole { PLATFORM_MMIO_WITH_SHARERS } else { PLATFORM_MMIO }, node, 0) {
                        Ok(page) => { grants.add(SLOT_DEV0, page, 0); let _ = core::fmt::Write::write_str(&mut args, compatible); }
                        Err(e) => mind::println!("[INIT] rtc: {} NOT GRANTED ({:?}): A CLOCK IN MEMORY", compatible, e),
                    },
                    // The keeper exists before the optional bus starts. The client tolerates a missing peer.
                    None if self.nodes.a733_twi.is_some() => match self.badged(&mut minted, "sunxi_i2c", sunxi_i2c_clients::BADGE_HYM8563) {
                        Ok(client) => {
                            grants.add(SLOT_DEV0, client, CLIENT);
                            let _ = core::fmt::Write::write_str(&mut args, "haoyu,hym8563");
                        }
                        Err(e) => mind::println!("[INIT] NO HYM8563 CLIENT ({:?}), USING MEMORY", e),
                    },
                    None if cfg!(target_arch = "aarch64") => {}
                    None => grants.add(SLOT_DEV0, minted.ports(0x70, 2)?, 0),
                }
            }
            "ps2_kbd" => {
                // No controller (Intel Macs, many newer machines): its status port reads all ones (issue 164).
                let status = minted.ports(0x64, 1)?;
                if mind::dev::Ports(status).in8(0x64) == 0xFF { return Err(Error::NotFound); }
                grants.add(SLOT_SERVICE, self.server(&mut minted, "ps2_kbd")?, ALL); // requests from the shell's keyboard client (151)
                grants.add(SLOT_DEV0, minted.ports(0x60, 1)?, 0); grants.add(SLOT_DEV1, status, 0);
                grants.add(SLOT_IRQ, minted.mint(PLATFORM_IRQ, 1, 0)?, 0); grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0);
                grants.add(SLOT_MEM, minted.mint(PLATFORM_IRQ, 12, 0)?, 0); // the mouse on the auxiliary port (issue 156)
            }
            // VirtIO input devices (issues 161, 202): the first two (a tablet, a keyboard), each its MMIO BAR and MSI-X
            // vector or line; the input privilege; one DMA region the driver halves.
            "virtio_input" => {
                let mut found = 0;
                for (nth, (bar_slot, irq_slot)) in [(SLOT_DEV0, SLOT_IRQ), (SLOT_DEV1, SLOT_INPUT_IRQ1)].into_iter().enumerate() {
                    let Ok(device) = platform::find_device_id(0, 0, 0x1052_1AF4, nth) else { break };
                    if nth == 0 { self.devices[index] = Some(device); }
                    let probe = (0..6).find_map(|bar| platform::cap(PLATFORM_DEVICE_BAR, device, bar).ok());
                    let Some(bar) = probe.and_then(|slot| { let layout = mind::virtio::Layout::read(slot); let _ = ipc::drop_cap(slot); layout }).and_then(|l| l.single_bar()) else { continue };
                    grants.add(bar_slot, Self::bar(&mut minted, device, bar as usize, CAP_KIND_MMIO)?, 0);
                    grants.add(irq_slot, minted.mint(PLATFORM_DEVICE_MSIX, device, 0).or_else(|_| minted.mint(PLATFORM_DEVICE_IRQ, device, 0))?, 0);
                    if nth == 1 { self.others[index] = Some(device); }
                    found += 1;
                }
                if found == 0 { return Err(Error::NotFound); }
                grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL); grants.copy(SLOT_MEM, self.dma(index, INPUT_DMA_BYTES)?, 0);
            }
            "compositor" => {
                // A board with no screen the firmware left on (100004-KRN-0297): not started, so not restarted for ever.
                if self.screen_mib == 0 { return Err(Error::NotFound); }
                grants.add(SLOT_SERVICE, self.server(&mut minted, "compositor")?, ALL); // requests from the shell's display client (151)
                grants.add(SLOT_MEM, minted.mint(PLATFORM_FRAMEBUFFER, 0, 0)?, 0); grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_DISPLAY)?, 0);
                // The H5's flip (display.wit 1.6, 100004-KRN-0323): the region of sunxi_display's back buffers, made here
                // as the compositor starts first, the same capability the driver gets.
                if let Some(bytes) = self.flip_bytes() { grants.copy(mind::display::SLOT_FLIP, self.dma(service_index("sunxi_display"), bytes)?, 0); }
            }
            "ata" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "ata")?, ALL);
                grants.add(SLOT_DEV0, minted.ports(0x1F0, 8)?, 0); grants.add(SLOT_DEV1, minted.ports(0x3F6, 1)?, 0);
            }
            "ahci" => {
                // First SATA controller in AHCI mode (class 01:06:01): ABAR is BAR5.
                let device = platform::find_device(0x01_06_01, 0xFF_FF_FF, 0)?; self.devices[index] = Some(device);
                grants.add(SLOT_DEV0, Self::bar(&mut minted, device, 5, CAP_KIND_MMIO)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, "ahci")?, ALL); grants.copy(SLOT_MEM, self.dma(index, AHCI_DMA_BYTES)?, 0);
            }
            "usb_host" => {
                // First xHCI controller (class 0C:03:30): registers in BAR0 (issue 164). Without one usb_host drives EHCIs
                // alone, a PCI one or a board's node (100004-KRN-0302): SLOT_DEV0 and SLOT_MEM stay empty then.
                let xhci = platform::find_device(0x0C_03_30, 0xFF_FF_FF, 0).ok();
                let dwc2 = self.usb_dwc2();
                if !self.usb_controller() { return Err(Error::NotFound); }
                if let Some(device) = xhci {
                    self.devices[index] = Some(device);
                    grants.add(SLOT_DEV0, Self::bar(&mut minted, device, 0, CAP_KIND_MMIO)?, 0);
                    grants.copy(SLOT_MEM, self.dma(index, XHCI_DMA_BYTES)?, 0);
                } else if let Some(host) = self.nodes.dwc3 {
                    let bar = minted.mint(PLATFORM_MMIO, host.index, 0)?;
                    if !hardware::halt_dwc3(bar) {
                        mind::println!("[INIT] PLATFORM XHCI NOT HALTED: FIRMWARE USB HANDOFF NOT READY");
                        return Err(Error::Other(ERR_BUSY));
                    }
                    let dma = self.dma(index, XHCI_DMA_BYTES)?;
                    if !hardware::dwc3_dma_fits(bar, dma, XHCI_DMA_BYTES) { return Err(Error::Invalid); }
                    grants.add(SLOT_DEV0, bar, 0);
                    grants.copy(SLOT_MEM, dma, 0);
                    let _ = core::fmt::Write::write_str(&mut args, dwc3_platform::ARGUMENTS);
                    if let Some(speed) = host.maximum_speed { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" maximum-speed={}", speed)); }
                    mind::println!("[INIT] PLATFORM XHCI NODE {} AT {:X}, {} BYTES; FIRMWARE PHY/CLOCKS, POLLED", host.index, host.base, host.bytes);
                } else if let Some(node) = dwc2 {
                    // Its one range in SLOT_DEV0, halted first; a DMA region below 4 GiB in SLOT_MEM; no interrupt (polled).
                    // U-Boot's `mind_usb` set up the PHY, its supplies, the clock, the resets and the charger's 5 V boost.
                    let bar = minted.mint(PLATFORM_MMIO, node, 0)?;
                    if !hardware::halt_dwc2(bar) {
                        mind::println!("[INIT] JR510 DWC2 NODE {}: NOT A DWC2 OR ITS SOFT RESET DID NOT END: NOT LENT", node);
                        return Err(Error::Other(ERR_BUSY));
                    }
                    let dma = self.dma(index, mind::usb::DWC2_DMA_BYTES)?;
                    if !hardware::a733_usb_dma_fits(dma, mind::usb::DWC2_DMA_BYTES) { mind::println!("[INIT] JR510 DWC2 NODE {}: DMA DOES NOT FIT BELOW 4 GIB", node); return Err(Error::Invalid); }
                    grants.add(SLOT_DEV0, bar, 0);
                    grants.copy(SLOT_MEM, dma, 0);
                    let _ = core::fmt::Write::write_str(&mut args, jr510_nodes::DWC2.compatible[0]);
                    mind::println!("[INIT] JR510 DWC2 NODE {} AT 30740000: HALTED; U-BOOT'S PHY, CLOCK AND 5 V BOOST; POLLED", node);
                }
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                // Further xHCI controllers in PCI order (213-KRN-0099, driven by 213-DRV-0048): each its BAR0 and its own
                // DMA region in mind::usb::XHCI's slots; the second is stopped and resumed with the first.
                for (nth, &(bar_slot, dma_slot)) in mind::usb::XHCI.iter().enumerate().filter(|_| xhci.is_some()) {
                    let Ok(xhci) = platform::find_device(0x0C_03_30, 0xFF_FF_FF, nth + 1) else { break };
                    let bar = match Self::bar(&mut minted, xhci, 0, CAP_KIND_MMIO) { Ok(bar) => bar, Err(e) => {
                        let at = mind::dev::device_config_at(SLOT_DEV0, xhci, 0x10).unwrap_or(0) & !0xF;
                        mind::println!("[INIT] XHCI {}: REGISTERS AT {:08X} NOT GRANTED ({:?})", nth + 1, at, e); continue
                    } };
                    grants.add(bar_slot, bar, 0); grants.add(dma_slot, platform::cap(PLATFORM_DMA, XHCI_DMA_BYTES, 0)?, 0);
                    if nth == 0 { self.others[index] = Some(xhci); }
                }
                // EHCI controllers (class 0C:03:20, 211-DRV-0004): an Intel Mac's internal keyboard and trackpad sit
                // behind them; each its BAR0 and its own DMA region. Then a board's EHCI nodes (100004-KRN-0302): range 0,
                // its page lent whole when only its own USB block's registers share it (100004-KRN-0303).
                let mut slots = mind::usb::EHCI.iter();
                for nth in 0..mind::usb::EHCI.len() {
                    let Ok(ehci) = platform::find_device(0x0C_03_20, 0xFF_FF_FF, nth) else { break };
                    let bar = match Self::bar(&mut minted, ehci, 0, CAP_KIND_MMIO) { Ok(bar) => bar, Err(e) => {
                        let at = mind::dev::device_config_at(SLOT_DEV0, ehci, 0x10).unwrap_or(0) & !0xF;
                        mind::println!("[INIT] EHCI {}: REGISTERS AT {:08X} NOT GRANTED ({:?})", nth, at, e); continue
                    } };
                    let Some(&(bar_slot, dma_slot)) = slots.next() else { break };
                    grants.add(bar_slot, bar, 0); grants.add(dma_slot, platform::cap(PLATFORM_DMA, mind::usb::EHCI_DMA_BYTES, 0)?, 0);
                }
                for (node, whole) in self.nodes.ehci.into_iter().flatten() {
                    let Some(&(bar_slot, dma_slot)) = slots.next() else { break };
                    let bar = match minted.mint(if whole { PLATFORM_MMIO_WITH_SHARERS } else { PLATFORM_MMIO }, node, 0) { Ok(bar) => bar, Err(e) => {
                        mind::println!("[INIT] EHCI NODE {}: REGISTERS NOT GRANTED ({:?}){}", node, e, if whole { "" } else { ": ANOTHER DEVICE SHARES THEIR PAGE" }); continue
                    } };
                    let a733 = self.nodes.a733_ehci.contains(&Some(node));
                    if a733 && !hardware::halt_a733_usb(bar) {
                        mind::println!("[INIT] A733 EHCI NODE {}: FIRMWARE HANDOFF NOT READY, NO DMA GRANTED", node);
                        continue;
                    }
                    let dma = platform::cap(PLATFORM_DMA, mind::usb::EHCI_DMA_BYTES, 0)?;
                    if a733 && !hardware::a733_usb_dma_fits(dma, mind::usb::EHCI_DMA_BYTES) {
                        let _ = ipc::drop_cap(dma);
                        mind::println!("[INIT] A733 EHCI NODE {}: DMA DOES NOT FIT BELOW 4 GIB", node);
                        continue;
                    }
                    grants.add(bar_slot, bar, 0); grants.add(dma_slot, dma, 0);
                    if a733 { mind::println!("[INIT] A733 EHCI NODE {} AND OHCI: HALTED, FIRMWARE PHY/CLOCKS, POLLED", node); }
                }
                // PCI OHCI controllers (class 0C:03:10, 100004-KRN-0308, for 100004-DRV-0067), alone or an EHCI's companion:
                // each its BAR0 and its own DMA region in mind::usb::OHCI's slots.
                for (nth, &(bar_slot, dma_slot)) in mind::usb::OHCI.iter().enumerate() {
                    let Ok(ohci) = platform::find_device(0x0C_03_10, 0xFF_FF_FF, nth) else { break };
                    let bar = match Self::bar(&mut minted, ohci, 0, CAP_KIND_MMIO) { Ok(bar) => bar, Err(e) => {
                        let at = mind::dev::device_config_at(SLOT_DEV0, ohci, 0x10).unwrap_or(0) & !0xF;
                        mind::println!("[INIT] OHCI {}: REGISTERS AT {:08X} NOT GRANTED ({:?})", nth, at, e); continue
                    } };
                    grants.add(bar_slot, bar, 0); grants.add(dma_slot, platform::cap(PLATFORM_DMA, mind::usb::OHCI_DMA_BYTES, 0)?, 0);
                }
            }
            // USB class drivers: a client of usb_host whose badge names the one class it may claim.
            "usb_storage" | "usb_hid" => {
                if !self.running(service_index("usb_host")) { return Err(Error::NotFound); }
                let badge = if name == "usb_hid" { mind::usb::BADGE_HID } else { mind::usb::BADGE_STORAGE };
                grants.add(SLOT_DEV0, self.badged(&mut minted, "usb_host", badge)?, CLIENT);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                if name == "usb_hid" { grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0); }
            }
            // The link to another machine (800-KRN-0128), started whether or not the boot volume holds link.conf (801-KRN-0247):
            // the serial converters' driver holds usb_host's client badged for them, and its endpoint.
            "usb_serial" => {
                if !self.running(service_index("usb_host")) { return Err(Error::NotFound); }
                grants.add(SLOT_DEV0, self.badged(&mut minted, "usb_host", mind::usb::BADGE_SERIAL)?, CLIENT);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            // The link itself: the converter's client, which it alone holds (MC-2.3), a reader of the log (below) and
            // link.conf's words; its files, a client confined to data/link/ (ram:link/ on a live boot), come with each start (`spawn`).
            // The console UART for the link, with link.conf's `uart` (100000-KRN-0221): its line and interrupt, as the shell's
            // serial line would have them, and its endpoint for link alone.
            "uart_serial" => {
                grants.add(SLOT_DEV0, minted.serial(self.nodes.console)?, 0);
                match minted.serial_irq(self.nodes.console) { Ok(irq) => grants.add(SLOT_IRQ, irq, 0), Err(_) => mind::println!("[INIT] uart_serial: NO LINE OF THE UART'S, IT POLLS") }
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            "link" => {
                let line = if self.link_word("uart") { "uart_serial" } else { "usb_serial" };
                if !self.running(service_index(line)) { return Err(Error::NotFound); }
                self.lend(&mut grants, SLOT_DEV0, line)?;
                // An application's loader client: link starts programs from data/link/ for the master (800-KRN-0132).
                self.lend(&mut grants, SLOT_LOADER, "loader")?;
                // The compositor's client that lights the link's mark on the screen, and nothing else of it (800-KRN-0156).
                grants.add(SLOT_DISPLAY, self.badged(&mut minted, "compositor", mind::display::BADGE_REMOTE_LINK)?, CLIENT);
                let words = self.link.unwrap_or([0; LINK_WORDS_MAX]);
                let length = words.iter().position(|&b| b == 0).unwrap_or(words.len());
                let words = core::str::from_utf8(&words[..length]).unwrap_or("");
                // `files=` names where link's files are, and init alone says it (205-KRN-0346): link.conf's is left out.
                for word in words.split_ascii_whitespace().filter(|w| !w.starts_with("files=")) {
                    let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{} ", word));
                }
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("files={}", self.link_dir()));
                if self.live() { mind::println!("[INIT] A LIVE BOOT: LINK'S FILES IN {}/, GONE AT THE NEXT BOOT", LIVE_LINK_DIR); }
                // The cable's clients at every start (801-KRN-0247, the maintainer's decision of 2026-11-14: the cable is
                // physical access, and no word on the disk narrows it): what the shell lends its programs without asking, so
                // whoever holds the cable may debug and restore the machine as its user. The servers start after link: their
                // keepers are made now and reached once they run.
                {
                    self.lend(&mut grants, SLOT_SYSINFO, "sysmon")?;
                    // The policy broker's client that may only launch (800-KRN-0142): link has no user to ask before a change.
                    grants.add(SLOT_NETPOLICY, self.badged(&mut minted, "netpolicy", mind::network::BADGE_LAUNCH)?, CLIENT);
                    grants.add(SLOT_WIFI, self.badged(&mut minted, "wlan", mind::network::BADGE_WIFI_CHANGE)?, CLIENT);
                    // For a program link starts that asks (000-KRN-0463): the parser, which holds nothing, and TLS that never
                    // signs in as the device, which works only over a flow the policy gave the program.
                    self.lend(&mut grants, SLOT_PARSE, "parse")?;
                    grants.add(SLOT_TLS, self.badged(&mut minted, "tls", mind::network::BADGE_TLS_NO_DEVICE)?, CLIENT);
                    // Init's lifecycle client that may reboot, as the updater's (351-KRN-0022), and replace a service with an
                    // image from data/link/ (800-KRN-0144).
                    grants.add(SLOT_LIFECYCLE, minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_DEVELOPER)?, CLIENT);
                    // The shell's commands, badged so that the shell applies the link's rule to them (800-KRN-0148).
                    grants.add(SLOT_SHELL, self.badged(&mut minted, "shell", mind::process::BADGE_SHELL_LINK)?, CLIENT);
                    // Keys and the pointer from the cable (800-KRN-0191); not in a safe start, whose asker is at the machine.
                    if !self.safe { grants.add(SLOT_INPUT, minted.privilege(CAP_KIND_INPUT)?, 0); }
                    mind::println!("[INIT] link: THE CABLE'S CLIENTS (801-LNK-0044): SYSMON, LAUNCH-ONLY NETWORK POLICY, WI-FI, PARSER, TLS, REBOOT AND SHELL CLIENTS; {}{}/ TO WRITE",
                                   if self.safe { "NO INPUT IN A SAFE START; " } else { "INPUT; " }, FIRMWARE_DIR);
                }
            }
            "virtio_blk" => {
                // The instance's VirtIO block device (vendor 1AF4, modern-only 1042 or transitional 1001), in PCI order:
                // instance n drives the n-th; its BAR with the modern structures and a DMA region; requests are polled.
                let mut disks: [usize; 8] = [usize::MAX; 8]; let mut found = 0;
                for id in [0x1042_1AF4, 0x1001_1AF4] {
                    for nth in 0.. { match platform::find_device_id(0, 0, id, nth) { Ok(device) if found < disks.len() => { disks[found] = device; found += 1; } _ => break } }
                }
                disks[..found].sort_unstable();
                let device = *disks[..found].get(instance).ok_or(Error::NotFound)?;
                self.devices[index] = Some(device);
                let probe = (0..6).find_map(|bar| platform::cap(PLATFORM_DEVICE_BAR, device, bar).ok());
                let bar = probe.and_then(|slot| { let layout = mind::virtio::Layout::read(slot); let _ = ipc::drop_cap(slot); layout }).and_then(|l| l.single_bar()).ok_or(Error::NotFound)?;
                grants.add(SLOT_DEV0, Self::bar(&mut minted, device, bar as usize, CAP_KIND_MMIO)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL); grants.copy(SLOT_MEM, self.dma(index, VIRTIO_BLK_DMA_BYTES)?, 0);
            }
            "rtl8168" | "rtw89_wifi" => {
                // The instance's RTL8168 in PCI order: rtl8168#1 drives the DEXP's second port (211-KRN-0187).
                let wired = BOOT_SERVICES[image] == "rtl8168";
                let (id, class) = if wired { (0x8168_10EC, 0x02_00_00) } else { (0xB852_10EC, 0x02_80_00) };
                let device = platform::find_device_id(class, 0xFF_FF_00, id, instance)?;
                self.devices[index] = Some(device);
                let registers = minted.mint(PLATFORM_DEVICE_BAR_IDLE, device, 2)?;
                if cap_info(registers).0 != CAP_KIND_MMIO { return Err(Error::NotFound); }
                grants.add(SLOT_DEV0, registers, 0);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{}", device));
                if wired {
                    grants.copy(SLOT_MEM, self.dma(index, RTL8168_DMA_BYTES)?, 0);
                    if let Ok(irq) = minted.mint(PLATFORM_DEVICE_MSI, device, 0) { grants.add(SLOT_IRQ, irq, 0); }
                    grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL | CAP_BADGE);
                } else {
                    // The tables' transmit power policy as a word after the index (213-KRN-0122; rtw89_wifi's args.rs).
                    let mut word = [0u8; 48];
                    let n = self.power.word(&mut word);
                    if let Ok(text) = core::str::from_utf8(&word[..n]) { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" {}", text)); }
                    grants.copy(SLOT_MEM, self.dma(index, RTL8852BE_DMA_BYTES)?, 0);
                    if self.running(service_index("vfs_server")) {
                        grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT);
                    }
                    // Its idl/wlanhw.wit endpoint, whose client goes to wlan alone; it carries no transmit authority, which
                    // the driver keeps until a country, the word above and calibration allow it (213-KRN-0123).
                    grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                }
            }
            "rtw88_wifi" => {
                // The DEXP's Realtek RTL8821CE (10EC:C821, class 02:80): BAR2 with memory decoding only; the driver turns
                // mastering on once its rings are programmed, and its rings are polled, so no interrupt (550-KRN-0172).
                let device = platform::find_device_id(0x02_80_00, 0xFF_FF_00, 0xC821_10EC, 0)?;
                self.devices[index] = Some(device);
                let registers = minted.mint(PLATFORM_DEVICE_BAR_IDLE, device, 2)?;
                if cap_info(registers).0 != CAP_KIND_MMIO { return Err(Error::NotFound); }
                grants.add(SLOT_DEV0, registers, 0);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{}", device));
                grants.copy(SLOT_MEM, self.dma(index, RTL8821CE_DMA_BYTES)?, 0);
                // A reader's client of vfs_server for its firmware in data/firmware/rtw88/.
                if self.running(service_index("vfs_server")) { grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT); }
                // Its idl/wlanhw.wit endpoint, whose client goes to wlan alone.
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            // A USB Bluetooth controller's HCI driver (700-KRN-0176, for 700-BLT-0001): usb_host's client badged for the
            // wireless controller interface alone, as usb_serial's is for converters, and a reader for its patch.
            "bt_hci" => {
                // The A733's AIC8800D80 on UART1 (205-BLT-0017): the kernel opens the line, driving its pins, only once
                // aic8800 was started, which had read the chip's rails on. The driver waits for the patches aic8800 puts
                // in with the Wi-Fi's. Without that chip, or its line, a USB controller, as elsewhere.
                if self.nodes.a733_sdio.is_some() && self.second_console.is_none() && self.running(service_index("aic8800")) {
                    match platform::cap(PLATFORM_CONSOLE, 1, 0) {
                        Ok(channel) => { self.second_console = Some(channel); mind::println!("[INIT] SECOND CONSOLE CHANNEL: OPENED FOR BT_HCI (THE A733'S UART1)"); }
                        Err(error) => mind::println!("[INIT] SECOND CONSOLE CHANNEL: NONE ({:?}): BT_HCI GETS A USB CONTROLLER", error),
                    }
                }
                if let Some(channel) = self.second_console.filter(|_| self.nodes.a733_sdio.is_some()) {
                    grants.copy(SLOT_DEV0, channel, 0);
                    let _ = core::fmt::Write::write_str(&mut args, "uart rate=1500000 wait=60");
                } else {
                    if !self.running(service_index("usb_host")) { return Err(Error::NotFound); }
                    grants.add(SLOT_DEV0, self.badged(&mut minted, "usb_host", mind::usb::BADGE_BLUETOOTH)?, CLIENT);
                }
                // A reader's client of vfs_server for the controller's patch and configuration in data/firmware/rtl_bt/.
                if self.running(service_index("vfs_server")) { grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT); }
                // The input privilege, as usb_hid's, for a Bluetooth keyboard's and mouse's reports (700-KRN-0280, for 700-BLT-0008).
                grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0);
                // audio_gw's client badged for its sink, so that headphones play the machine's output (700-KRN-0284, for 700-DRV-0110).
                if self.running(service_index("audio_gw")) { grants.add(SLOT_AUDIO, self.badged(&mut minted, "audio_gw", mind::audio::BADGE_SINK)?, CLIENT); }
            }
            "bcm_wifi" => {
                // The MacBook Pro's Broadcom BCM4331 (14E4:4331), or a Broadcom network controller of class 02:80:00: BAR0 only (550-KRN-0059).
                let broadcom = |device: &usize| mind::dev::device_config_at(SLOT_DEV0, *device, 0).is_ok_and(|id| id & 0xFFFF == 0x14E4);
                let device = platform::find_device_id(0, 0, 0x4331_14E4, 0).ok()
                    .or_else(|| (0..8).map_while(|nth| platform::find_device(0x02_80_00, 0xFF_FF_FF, nth).ok()).find(broadcom)).ok_or(Error::NotFound)?;
                self.devices[index] = Some(device);
                grants.add(SLOT_DEV0, Self::bar(&mut minted, device, 0, CAP_KIND_MMIO)?, 0);
                // For receiving frames (550-KRN-0091, the drivers track's request for 550-DRV-0025): a DMA region below
                // 4 GiB for its rings and buffers, and its interrupt: the MSI (the card has no MSI-X), else its INTx line.
                // Neither starts the core; the driver sets up its rings first.
                grants.copy(SLOT_MEM, self.dma(index, WIFI_DMA_BYTES)?, 0);
                match minted.mint(PLATFORM_DEVICE_MSI, device, 0).or_else(|_| minted.mint(PLATFORM_DEVICE_IRQ, device, 0)) {
                    Ok(irq) => grants.add(SLOT_IRQ, irq, 0),
                    Err(_) => mind::println!("[INIT] bcm_wifi: NEITHER ITS MSI NOR AN INTX LINE: NO INTERRUPT"),
                }
                // A reader's client of vfs_server for the microcode in data/firmware/b43/ (550-KRN-0061), badged so no other badge can be set on it.
                if self.running(service_index("vfs_server")) { grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT); }
                // Its idl/wlanhw.wit endpoint, whose client goes to wlan alone (550-DRV-0027, 550-KRN-0097): with it the driver brings the radio up.
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            "nvme" => {
                // The instance's NVMe controller (class 01:08:02) in PCI order: registers in BAR0; commands are polled, so no
                // interrupt. nvme#1 is told its instance ("1") and is read-only (213-KRN-0282, for 213-DRV-0060); it is given to
                // neither vfs_server nor the block store: on the Ryzen it holds a system the machine's other users boot.
                // The registers alone: the driver stops the controller, which may still hold the queues of the driver before
                // it, and only then lets it master, by the index in its last word (205-KRN-0449).
                let device = platform::find_device(0x01_08_02, 0xFF_FF_FF, instance)?; self.devices[index] = Some(device);
                grants.add(SLOT_DEV0, Self::bar_as(PLATFORM_DEVICE_BAR_IDLE, &mut minted, device, 0, CAP_KIND_MMIO)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL); grants.copy(SLOT_MEM, self.dma(index, NVME_DMA_BYTES)?, 0);
                self.nodes.nvme.argument(instance, &mut args).map_err(|_| Error::Invalid)?;
                let space = if args.as_bytes().is_empty() { "" } else { " " };
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{}pci={}", space, device));
                if instance == 0 && !self.nodes.nvme.may_lend(name) {
                    let mode = if self.nodes.nvme == nvme_policy::Policy::ReadOnly { "READ-ONLY" } else { "nvme-write" };
                    mind::println!("[INIT] nvme: {}, NO CLIENT FOR VFS_SERVER OR BLOCKSTORE", mode);
                }
            }
            // The Allwinner SD slot (100004-KRN-0299, for 100004-MOB-0005): the first sunxi MMC node's registers, its compatible
            // string, and `ro` until link.conf has `mmc-write`, as no board has yet read its card through this driver.
            // The POCO C40's microSD host (100005-KRN-0361, for DRV's 100005-DRV-0146, which drives it in this image): its
            // one page, bound on its exact tuple and lent alone (jr510_nodes), never the eMMC host's; polled, PIO, no line.
            // U-Boot has set its clock, gates, reset, pins and supplies; init lends none of top_crg, hblk or the pins.
            // The H5's eMMC (100004-KRN-0379, for MOB's 100004-MOB-0005): mmc2's page; `ro` is init's, whatever link.conf says.
            "sunxi_mmc" if instance == 1 => {
                let node = self.nodes.emmc.ok_or(Error::NotFound)?;
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                let _ = core::fmt::Write::write_str(&mut args, "allwinner,sun50i-h5-emmc ro");
            }
            "sunxi_mmc" => {
                let (node, compatible) = match (self.nodes.mmc, self.nodes.jr510.sd_host) {
                    (Some(found), _) => found,
                    (None, Some(node)) => (node, "jlq,sdhci-jlq reg=0x34456000"),
                    (None, None) => return Err(Error::NotFound),
                };
                if let Some(binding) = self.nodes.a733_mmc {
                    let read = |at, offset| node_update(at, offset, 0, 0);
                    let clock = read(binding.ccu, a733_mmc::CLOCK)?;
                    let gate = read(binding.ccu, a733_mmc::GATE)?;
                    let mux = read(binding.pins, a733_mmc::PF_MUX)?;
                    let pull = read(binding.pins, a733_mmc::PF_PULL)?;
                    let power = read(binding.pins, a733_mmc::PF_POWER)?;
                    if let Err(why) = a733_mmc::retained(clock, gate, mux, pull, power) {
                        mind::println!("[INIT] sunxi_mmc: A733 HANDOFF REFUSED: {}", why);
                        return Err(Error::NotFound);
                    }
                }
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                let _ = core::fmt::Write::write_str(&mut args, compatible);
                if self.nodes.a733_mmc.is_some() { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" {}", a733_mmc::PROFILE)); }
                if !self.link_word("mmc-write") { let _ = core::fmt::Write::write_str(&mut args, " ro"); }
            }
            // The boards' I2C buses (100004-KRN-0366, for MOB's 100004-MOB-0006): the Zero 3's R_I2C or the H5's TWI0, bound
            // on its exact tuple (sunxi_twi_nodes); its clock, reset and pins read, and written by the kernel's masked writes
            // only where U-Boot left them otherwise; then its page alone. Polled: no line. Clients by badge
            // (common/sunxi_i2c_clients.rs).
            // The A733's S_TWI0 (205-KRN-0389): the second instance, on the AXP8191's bus, for its rail reads alone.
            "sunxi_i2c" if instance == 1 => {
                let b = self.nodes.a733_pmic_twi.ok_or(Error::NotFound)?;
                match b.open_pmic(node_update) {
                    Ok(Ok(())) => {}
                    Ok(Err(offset)) => { mind::println!("[INIT] A733 S_TWI0 CLOCK OR PIN CHECK FAILED AT +{:#X}", offset); return Err(Error::NotFound); }
                    Err(e) => { mind::println!("[INIT] A733 S_TWI0 SETUP FAILED ({:?})", e); return Err(Error::NotFound); }
                }
                let _ = b.pmic_args(&mut args);
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, b.bus, 0)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            // The A733's TWI7 (205-KRN-0399): the third instance, on the ES8389's bus, for audio_gw's client alone.
            "sunxi_i2c" if instance == 2 => {
                let b = self.nodes.a733_audio.ok_or(Error::NotFound)?;
                if let Err(why) = b.open_bus(node_update) { mind::println!("[INIT] A733 TWI7 NOT OPENED ({:X?})", why); return Err(Error::NotFound); }
                let _ = b.bus_args(&mut args);
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, b.bus, 0)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            "sunxi_i2c" => {
                let bus = if let Some(b) = self.nodes.a733_twi {
                    match self.r_pio.open_rtc_bus(&b, node_update) {
                        Ok(Ok(())) => {}
                        Ok(Err(offset)) => {
                            mind::println!("[INIT] A733 R_TWI2 CLOCK OR PIN CHECK FAILED AT +{:#X}", offset);
                            return Err(Error::NotFound);
                        }
                        Err(e) => {
                            mind::println!("[INIT] A733 R_TWI2 SETUP FAILED ({:?})", e);
                            return Err(Error::NotFound);
                        }
                    }
                    let _ = b.args(&mut args);
                    b.bus
                } else {
                    let b = self.nodes.twi.ok_or(Error::NotFound)?;
                    // A refused or failed opening is no device, never a failed boot service: the boot goes on (condition 4).
                    match sunxi_twi_nodes::open(&b, node_update) {
                        Ok(Ok(_)) => {}
                        Ok(Err(offset)) => { mind::println!("[INIT] sunxi_i2c: THE MASKED WRITE AT +{:#X} DID NOT TAKE: NOT STARTED", offset); return Err(Error::NotFound); }
                        Err(e) => { mind::println!("[INIT] sunxi_i2c: ITS CLOCK, RESET OR PINS NOT READ OR WRITTEN ({:?}): NOT STARTED", e); return Err(Error::NotFound); }
                    }
                    let _ = b.args(&mut args);
                    b.bus
                };
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, bus, 0)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            // The Zero 3's AXP313A (100004-KRN-0366, for MOB's 100004-MOB-0007), only while sunxi_i2c runs on its R_I2C:
            // sunxi_i2c's client badged for 0x36 with a `read` access, so the bus refuses any write to the PMIC; its own
            // endpoint for pmic.wit, whose clients init badges (none yet).
            "axp_pmic" => {
                if !self.nodes.twi.is_some_and(|b| b.profile.board == sunxi_twi_nodes::Board::Zero3) || !self.running(service_index("sunxi_i2c")) { return Err(Error::NotFound); }
                grants.add(SLOT_DEV0, self.badged(&mut minted, "sunxi_i2c", sunxi_i2c_clients::BADGE_AXP313A)?, CLIENT);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                let _ = core::fmt::Write::write_str(&mut args, "x-powers,axp313a");
            }
            // The Zero 3's SPI bus (100004-KRN-0368, for MOB's 100004-MOB-0035): SPI0, bound on its exact tuple (sunxi_spi_nodes);
            // its clocks, reset and pins read, and written by the kernel's masked writes only where U-Boot left them
            // otherwise; then its page alone. Polled: no line. Clients by badge (common/sunxi_spi_clients.rs).
            "sunxi_spi" => {
                let b = self.nodes.spi.ok_or(Error::NotFound)?;
                // A refused or failed opening is no device, never a failed boot service. On the Zero 3 PC_CFG0 lies in the
                // bank of the kernel's status LED (PC13), whose writes NODE_UPDATE allows since 100004-KRN-0367 when they leave PC13 alone.
                match sunxi_spi_nodes::open(&b, node_update) {
                    Ok(Ok(_)) => {}
                    Ok(Err(offset)) => { mind::println!("[INIT] sunxi_spi: THE MASKED WRITE AT +{:#X} DID NOT TAKE: NOT STARTED", offset); return Err(Error::NotFound); }
                    Err(e) => { mind::println!("[INIT] sunxi_spi: ITS CLOCKS, RESET OR PINS NOT READ OR WRITTEN ({:?}): NOT STARTED", e); return Err(Error::NotFound); }
                }
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, b.bus, 0)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                let _ = b.args(&mut args);
            }
            // The Zero 3's NOR flash (100004-KRN-0368, for MOB's 100004-MOB-0035), only while sunxi_spi runs: its client badged
            // for chip select 0 with a flash-read access, so no program, erase or write-enable command reaches the chip.
            "spi_nor" => {
                if self.nodes.spi.is_none() || !self.running(service_index("sunxi_spi")) { return Err(Error::NotFound); }
                grants.add(SLOT_DEV0, self.badged(&mut minted, "sunxi_spi", sunxi_spi_clients::BADGE_NOR)?, CLIENT);
                let _ = core::fmt::Write::write_str(&mut args, "jedec,spi-nor");
            }
            // The Allwinner boards' thermal sensor (100004-KRN-0371, for DRV's 100004-DRV-0147): bound on its exact
            // tuple with its page unshared (GPADC/LRADC refused if enabled); clocks, reset and (on H616) syscon +0x0
            // bit 16 opened by masked writes, read first and logged; calibration read from the SID's calibration words
            // alone with mask 0 (100004-KRN-0367) and passed as sid=.
            "sunxi_ths" => {
                let b = self.nodes.ths.ok_or(Error::NotFound)?;
                match sunxi_ths_nodes::open(&b, node_update, |block, offset, old, now, written| {
                    let kind = match block { sunxi_ths_nodes::Block::Ccu => "CCU", sunxi_ths_nodes::Block::Syscon => "SYSCON" };
                    if written { mind::println!("[INIT] sunxi_ths: {} +{:#X} {:#010X} -> {:#010X}", kind, offset, old, now); }
                    else { mind::println!("[INIT] sunxi_ths: {} +{:#X} {:#010X} (UNCHANGED)", kind, offset, old); }
                }) {
                    Ok(Ok(_)) => {}
                    Ok(Err(offset)) => { mind::println!("[INIT] sunxi_ths: THE MASKED WRITE AT +{:#X} DID NOT TAKE: NOT STARTED", offset); return Err(Error::NotFound); }
                    Err(e) => { mind::println!("[INIT] sunxi_ths: ITS CLOCKS, RESET OR SYSCON NOT READ OR WRITTEN ({:?}): NOT STARTED", e); return Err(Error::NotFound); }
                }
                let sid = match sunxi_ths_nodes::read_sid(&b, node_update) {
                    Ok(sid) => Some(sid),
                    Err(e) => { mind::println!("[INIT] sunxi_ths: SID CALIBRATION NOT READ ({:?}): UNCALIBRATED", e); None }
                };
                sunxi_ths_nodes::grant_to(
                    &b,
                    |g| match g {
                        sunxi_ths_nodes::Grant::Mmio(node) => minted.mint(PLATFORM_MMIO, node, 0),
                        sunxi_ths_nodes::Grant::RebootClient => minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_REBOOT),
                    },
                    |slot, cap, client| grants.add(slot, cap, if client { CLIENT } else { 0 }),
                )?;
                let _ = b.args(sid.as_ref(), &mut args);
            }
            // The POCO C40's PMIC arbiter (100005-KRN-0361, for MOB's 100005-MOB-0030): spmi_pmic alone holds it, bound on
            // the exact tuple: its core, its read-write channels and execution environment 0's observer channels. The
            // interrupt and configuration ranges are lent to no one (it polls; the table keeps four ranges). Its clients
            // get only endpoints badged for their registers (common/jr510_pmic.rs).
            "spmi_pmic" => {
                let node = self.nodes.jr510.spmi.ok_or(Error::NotFound)?;
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, jr510_nodes::SPMI_CORE)?, 0);
                grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, node, jr510_nodes::SPMI_CHANNELS)?, 0);
                let observer = minted.mint(PLATFORM_MMIO, node, jr510_nodes::SPMI_OBSERVER)?;
                grants.add(SLOT_IRQ, minted.window(observer, jr510_nodes::SPMI_OBSERVER_EE0)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                let _ = core::fmt::Write::write_str(&mut args, jr510_nodes::SPMI.compatible[0]);
            }
            // The POCO C40's keys (100005-KRN-0361, for DRV's 100005-DRV-0144): spmi_pmic's client badged for the PON block
            // and GPIO 5, read only; the input privilege, as a keyboard's. It polls: no line, no register of its own.
            "pmic_keys" => {
                if !self.running(service_index("spmi_pmic")) { return Err(Error::NotFound); }
                grants.add(SLOT_DEV0, self.badged(&mut minted, "spmi_pmic", jr510_pmic::BADGE_KEYS)?, CLIENT);
                grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0);
                let _ = core::fmt::Write::write_str(&mut args, "qcom,spmi-pmic-arb slave=0 pon=0x800 vol-up=5");
                // The DSI host's page, bound on its exact tuple and lent alone, for the panel's backlight on a short Power
                // press (100005-MOB-0043, for DRV's 100005-DRV-0144): the driver writes only its packet FIFO, but the page
                // is the whole host, MC-3.1's cost (the profile's).
                if let Some(dsi) = self.nodes.jr510.dsi {
                    grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, dsi, 0)?, 0);
                    let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" backlight={}", jr510_nodes::BACKLIGHT_ON));
                }
            }
            // The POCO C40's touch panel (100005-KRN-0361, made by MOB, for DRV's 100005-DRV-0145): ssi1's page
            // and the GPIO block's page, each bound on its exact tuple and lent alone; U-Boot opened ssi1's clocks and set
            // its pins (`mind_touch`) and only then named the panel and ssi1's input clock, so init writes nothing. The GPIO
            // page is lent whole (the select and the interrupt line are two of its 128 pins): MC-3.1's cost, the profile's.
            // data/firmware/novatek/ read-only in SLOT_FILE (`scopes_of`; SLOT_VFS is SLOT_DEV1, the GPIO page's), the input
            // privilege, as a tablet's; polled, no line.
            "nvt_ts" => {
                let j = self.nodes.jr510;
                let (Some(spi), Some(gpio), Some(hz)) = (j.ssi1, j.gpio, j.touch_hz) else { return Err(Error::NotFound) };
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, spi, 0)?, 0);
                grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, gpio, 0)?, 0);
                grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{} clock={}", jr510_nodes::PANEL, hz));
            }
            // The Zero 3's EMAC (100004-KRN-0305, for DRV's 100004-DRV-0120): its clocks, reset and pins and the syscon's
            // clock register opened by the kernel's masked writes, from the tree and DRV's list; then its page, a DMA region
            // (the arena's, below 4 GiB; uncached on a tree without dma-coherent) and the tree's PHY, mode and address.
            "a733_gmac" => {
                let b = self.nodes.a733_gmac.ok_or(Error::NotFound)?;
                self.gmac_open()?;
                // The MAC's own line, first of the node's four (205-DRV-0196); one the kernel refuses leaves the driver polling, said once.
                match minted.mint(PLATFORM_NODE_IRQ, b.mac, 0) {
                    Ok(line) => grants.add(SLOT_IRQ, line, 0),
                    Err(e) => mind::println!("[INIT] a733_gmac: SPI 172 NOT LENT ({:?}): THE DRIVER POLLS", e),
                }
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, b.mac, 0)?, 0);
                grants.copy(SLOT_MEM, self.dma(index, a733_gmac::DMA_BYTES)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL | CAP_BADGE);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{} phy=1 mode=rgmii tx=12 rx=10", a733_gmac::PROFILE));
                if let Some(m) = b.address { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" mac={:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])); }
            }
            "sun8i_emac" => {
                let node = self.nodes.emac.ok_or(Error::NotFound)?;
                let emac = self.emac_tree()?;
                let clock = self.emac_open(&emac, false)?;
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
                grants.copy(SLOT_MEM, self.dma(index, SUN8I_EMAC_DMA_BYTES)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL | CAP_BADGE);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("allwinner,sun50i-h616-emac0 mode={} clock={:#010x}", emac.mode.as_str(), clock));
                if let Some(phy) = emac.phy { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" phy={}", phy)); }
                if let Some(m) = emac.mac { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" mac={:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])); }
            }
            // The H5's Wi-Fi module on mmc1's SDIO (100004-KRN-0306, for MOB's 100004-MOB-0015): its endpoint, which serves
            // idl/wlanfm.wit to wlan (100004-KRN-0318), the controller's registers, a reader for its firmware and NVRAM,
            // and the compatible string. No line and no DMA: it polls through the FIFO.
            "bcm_fmac" => {
                let node = self.nodes.sdio.ok_or(Error::NotFound)?;
                // mmc1's module clock to 50 MHz, a masked write the kernel makes in the CCU, before the driver times it
                // (100004-KRN-0310); refused, the driver runs at U-Boot's 200 kHz and says so.
                if let Some(ccu) = self.nodes.ccu {
                    let (offset, mask, value) = mind::nodes::H5_MMC1_CLOCK;
                    if let Err(e) = node_update(ccu, offset, mask, value) { mind::println!("[INIT] bcm_fmac: SDMMC1_CLK_REG NOT SET ({:?}): U-BOOT'S CLOCK", e); }
                }
                grants.add(SLOT_SERVICE, self.server(&mut minted, "bcm_fmac")?, ALL);
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT);
                let _ = core::fmt::Write::write_str(&mut args, core::str::from_utf8(hardware::SDIO_WIFI).unwrap_or(""));
            }
            // The A733's AIC8800D80 on SDC1 (205-KRN-0388, for 205-DRV-0141): only once init read BLDO5 and CLDO1 on at
            // 1.8 V through sunxi_i2c#1 (205-KRN-0389); SDC1's clock, reset and PG0..PG5 set as Linux leaves them, PM1
            // (WLAN_REG_ON) pulsed, then SDC1's page and the driver's own read-only client of the PMIC. Its firmware comes in a read-only scope of data/firmware/aic8800d80
            // (`scopes_of`). SDC1's line, for the chip's own interrupt (205-DRV-0192).
            "aic8800" => {
                let b = self.nodes.a733_sdio.ok_or(Error::NotFound)?;
                // Nothing drives the pins into a chip whose supplies MIND has not read on (205-KRN-0389).
                let (bldo5, cldo1) = self.radio_rails()?;
                // A setup that did not take leaves the radio off, never the boot unhealthy (a trial would restart).
                let hz = match self.sdio_open(&b) { Ok(hz) => hz, Err(e) => { mind::println!("[INIT] aic8800: SDC1 SETUP NOT DONE ({:?}): NOT STARTED", e); return Err(Error::NotFound); } };
                // A wlanfm 1.1 server for wlan, as bcm_fmac's (205-KRN-0400); without it the driver keeps its bench scans.
                grants.add(SLOT_SERVICE, self.server(&mut minted, "aic8800")?, ALL);
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, b.sdc1, 0)?, 0);
                // A line the kernel refuses leaves the driver polling, said once.
                match minted.mint(PLATFORM_NODE_IRQ, b.sdc1, 0) {
                    Ok(line) => grants.add(SLOT_IRQ, line, 0),
                    Err(e) => mind::println!("[INIT] aic8800: SDC1'S SPI 162 NOT LENT ({:?}): THE DRIVER POLLS", e),
                }
                // Its own read of the same three registers before CMD5.
                grants.add(a733_rails::PMIC_SLOT, self.badged(&mut minted, "sunxi_i2c#1", sunxi_i2c_clients::BADGE_AXP8191)?, CLIENT);
                // R_PIO's page, for the driver's own WLAN_REG_ON pulse at each start: init holds no platform privilege by a
                // restart. It reaches PL and PM's other pins too (a bench candidate for 205-KRN-0388's review).
                // From the loan on, the kernel refuses init's writes there: R_TWI2's pins are set first (205-KRN-0360).
                let page = self.r_pio.lend(self.nodes.a733_twi.as_ref(), node_update, || minted.mint(PLATFORM_MMIO, b.r_pio, 0))?;
                grants.add(a733_sdio::R_PIO_SLOT, page, 0);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{} hz={} rails=pmic,{},{} pins=sdc1 wlan=ready reset=own", a733_mmc::COMPATIBLE, hz, bldo5, cldo1));
            }
            // The H5's CIR receiver on the expansion board (100004-KRN-0317, for DRV's 100004-DRV-0124): its clocks and pin
            // opened, then its page lent whole with R_PIO's registers, which share it (MC-3.1's cost, the profile's);
            // the input privilege, as a keyboard's; data/input/ read-only (`scopes_of`). It polls: no line.
            "sunxi_ir" => {
                let (node, compatible) = self.nodes.ir.ok_or(Error::NotFound)?;
                let clock = self.ir_open()?;
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO_WITH_SHARERS, node, 0)?, 0);
                grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{} clock={:#010x}", compatible, clock));
            }
            // The H5's flip at vertical blank on U-Boot's scan-out as it is (100004-KRN-0319, for DRV's 100004-DRV-0125): mixer
            // 0's first 16 KiB; the TCON TV's page, which the driver only reads (MMIO is lent writable: there is no
            // read-only kind); back buffers of the GOP's frame, from the frame pool below 4 GiB and kept across restarts;
            // init writes nothing for it. `display-test` in link.conf asks for the board's check of six flips.
            // The Zero 3's DE33 and HDMI (100004-KRN-0320, for DRV's 100004-DRV-0122), nodes the kernel adds: init opens
            // their clocks, resets and SRAM C, then lends the five windows and a region of one 1920x1080 frame; the
            // driver lights the monitor's mode at the pixel clock made; `display-test` asks for its pattern.
            // The A733's HDMI output as the firmware lit it (205-DRV-0142): the DE, the HDMI node (controller and top PHY) and
            // TCON TV 0; sunxi_display reads them, and with the link word `a733-720p` takes the sink's EDID mode, then 40 s
            // later 1280x720 with the boot screen scaled to it (the bench's self-view of both).
            "sunxi_display" if self.nodes.a733_de.is_some() && self.nodes.a733_hdmi.is_some() && self.nodes.a733_tcon_tv.is_some() => {
                let (Some(de), Some(hdmi), Some(tv)) = (self.nodes.a733_de, self.nodes.a733_hdmi, self.nodes.a733_tcon_tv) else { return Err(Error::NotFound) };
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, de, 0)?, 0);
                grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, hdmi, 0)?, 0);
                grants.add(SLOT_TCON_TV, minted.mint(PLATFORM_MMIO, tv, 0)?, 0);
                let _ = core::fmt::Write::write_str(&mut args, "allwinner,sun60i-a733-hdmi");
                if self.link_word("a733-720p") { let _ = core::fmt::Write::write_str(&mut args, " edid then=1280x720"); }
            }
            "sunxi_display" if self.nodes.h616_display.iter().all(Option::is_some) => {
                let [Some(de), Some(hdmi), Some(phy), Some(top), Some(tv)] = self.nodes.h616_display else { return Err(Error::NotFound) };
                let khz = self.display_open(false)?;
                grants.add(SLOT_SERVICE, self.server(&mut minted, "sunxi_display")?, ALL);
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, de, 0)?, 0);
                grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, hdmi, 0)?, 0);
                grants.add(SLOT_IRQ, minted.mint(PLATFORM_MMIO, phy, 0)?, 0);
                // The boot screen the kernel made for it (100004-KRN-0321): the compositor's frame is what the DE scans, at
                // that size; with none (the kernel could not make it), a region of its own and no screen.
                let screen = self.screen();
                let region = match self.dma[index] {
                    Some(slot) => slot,
                    None => { let slot = if screen { platform::cap(PLATFORM_SCREEN_DMA, 0, 0)? } else { platform::cap(PLATFORM_DMA, H616_SCREEN_BYTES, 0)? }; self.dma[index] = Some(slot); slot }
                };
                grants.copy(SLOT_MEM, region, 0);
                grants.add(SLOT_TCON_TOP, minted.mint(PLATFORM_MMIO, top, 0)?, 0);
                grants.add(SLOT_TCON_TV, minted.mint(PLATFORM_MMIO, tv, 0)?, 0);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("allwinner,sun50i-h616-dw-hdmi clock={}", khz));
                if screen { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" screen={}x{}", self.fb.2, self.fb.3)); }
                if self.link_word("display-test") { let _ = core::fmt::Write::write_str(&mut args, " pattern"); }
            }
            "sunxi_display" => {
                let (Some(mixer), Some(tcon)) = (self.nodes.de2_mixer, self.nodes.tcon_tv) else { return Err(Error::NotFound) };
                let (fb, frame, _, _) = self.fb;
                if !self.screen() { return Err(Error::NotFound); }
                let registers = minted.mint(PLATFORM_MMIO, mixer, 0)?;
                grants.add(SLOT_DEV0, minted.window(registers, mind::nodes::DE2_MIXER_WINDOW)?, 0);
                grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, tcon, 0)?, 0);
                grants.copy(SLOT_MEM, self.dma(index, mind::nodes::FLIP_BUFFERS * frame.next_multiple_of(4096))?, 0);
                // Its client of the compositor, which draws the frames into the buffers it does not scan (100004-KRN-0323).
                if self.running(service_index("compositor")) { grants.add(SLOT_DISPLAY, self.badged(&mut minted, "compositor", mind::display::BADGE_FLIP)?, CLIENT); }
                let mixer_name = core::str::from_utf8(mind::nodes::H5_DE2_MIXER0).unwrap_or("");
                // `fb=` is the framebuffer's physical address, which the driver compares with the layer's; none when unknown.
                let _ = core::fmt::Write::write_str(&mut args, mixer_name);
                if fb != 0 { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" fb={:#x}", fb)); }
                if self.link_word("display-test") { let _ = core::fmt::Write::write_str(&mut args, " test"); }
            }
            // Each instance its own disk: ramdisk for vfs_server's ram:, ramdisk#1 for the block store (300-KRN-0001), and
            // ramdisk#2 the boot volume the loader read into memory, read-only, on a live boot alone (352-KRN-0268).
            "ramdisk" => {
                if name == "ramdisk#2" { grants.add(SLOT_MEM, minted.mint(PLATFORM_BOOT_VOLUME, 0, 0)?, 0); }
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
            }
            "blockstore" => {
                // It badges its memory domains' clients from 0x100 up, below them init's (308-STO-0023, 308-KRN-0184).
                grants.add(SLOT_SERVICE, self.server(&mut minted, "blockstore")?, ALL | CAP_BADGE);
                // Its own disk: a VirtIO disk in QEMU (300-KRN-0025), else its own partition as a window of its driver
                // (307-KRN-0177), else the RAM disk whose contents never outlive the boot.
                let disk = self.store_disk();
                let store = if disk.is_none() { self.store_partition() } else { None };
                let (driver, badge) = match (disk, store) {
                    (Some(disk), _) => (disk, mind::block::BADGE_WRITE),
                    (None, Some(store)) => (store.driver, mind::block::badge_for(STORE_WINDOW, true)),
                    (None, None) if self.running(service_index("ramdisk#1")) => ("ramdisk#1", mind::block::BADGE_WRITE),
                    (None, None) => return Err(Error::NotFound),
                };
                grants.add(SLOT_DEV0, self.badged(&mut minted, driver, badge)?, CLIENT);
                // keystore's client for its own secrets, its volume keys (308-STO-0022), badged so that keystore answers
                // it about the store's secrets alone (keystore.wit 1.5, 308-KRN-0183). Without keystore it keeps a key
                // in the clear, and says so; keystore never needs the store.
                if self.present("keystore") { grants.add(3, self.badged(&mut minted, "keystore", mind::network::BADGE_KEY_BLOCKSTORE)?, CLIENT); }
                else { mind::println!("[INIT] BLOCKSTORE STARTS WITHOUT ITS SECRETS CLIENT: KEYSTORE DOES NOT RUN (MC-6.8)"); }
                // The copy's disk beside a VirtIO disk of its own, never beside ramdisk#1 or a partition (309-KRN-0209); slot 4
                // stays empty without one.
                if disk.is_some() {
                    if let Some(copy) = self.store_copy() { grants.add(SLOT_STORE_COPY, self.badged(&mut minted, copy, mind::block::BADGE_WRITE)?, CLIENT); }
                }
                // The calendar time for a memory domain's term (312-STO-0050): rtc's client without the setting badge;
                // without rtc the store starts with slot 5 empty and acts on no term.
                if self.present("rtc") { self.lend(&mut grants, SLOT_STORE_RTC, "rtc")?; }
            }
            // The store's file face (311-STO-0032): `vfs.wit` over the store's trees, with the block store's client that
            // may get, put and publish where `tally` and `blocks` find theirs. It badges its own clients, as the store
            // does, so its endpoint keeps the right to (311-KRN-0190). Without the store it says so, and serves nothing.
            "storefs" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "storefs")?, ALL | CAP_BADGE);
                if self.present("blockstore") {
                    grants.add(SLOT_BLOCKSTORE, self.badged(&mut minted, "blockstore", mind::blockstore::BADGE_GET | mind::blockstore::BADGE_PUT | mind::blockstore::BADGE_PUBLISH)?, CLIENT);
                }
            }
            "vfs_server" => {
                // VFS sees only block devices whose drivers are actually running; it alone may write to them (B.6).
                // It badges the file clients it hands out (idl/vfs.wit), so its endpoint keeps the right to (000-KRN-0073).
                grants.add(SLOT_SERVICE, self.server(&mut minted, "vfs_server")?, ALL | CAP_BADGE);
                let mut part_slot = SLOT_VFS_PARTS_FIRST;
                let store = self.store_disks(); // the block store's disk and its copy's: never a file system's (Appendix B.6)
                // A partitioned disk as windows of the partitions it mounts (307-KRN-0229), and in its arguments where they
                // lie: `parts`, then for each disk its MBR signature (0 on GPT) and its windows' first sectors, in slot order,
                // and `whole` for each whole disk past the slots for those (352-KRN-0473).
                let mut parts = mind::util::FixedBuf::<ARGS_KEPT>::new();
                let _ = core::fmt::Write::write_str(&mut parts, "parts");
                (self.vfs_parts, self.vfs_whole) = ([None; VFS_PARTS], [false; UNITS]);
                // The disks given whole, those of drivers with a disk that answers before the others, which may have none.
                let mut whole = [None; services::VFS_DRIVERS.len()];
                // The live system's volume in memory first: on a disc no other driver shows it (352-KRN-0268).
                for (n, driver) in services::VFS_DRIVERS.into_iter().enumerate() {
                    if !self.nodes.nvme.may_lend(driver) || Some(driver) == store.0 || Some(driver) == store.1 || !self.running(service_index(driver)) { continue; }
                    let before = self.vfs_parts.iter().flatten().count();
                    if self.vfs_windows(driver).is_none() { whole[n] = Some((driver, self.has_disk(driver))); continue; }
                    for (n, vfs) in self.vfs_parts.into_iter().flatten().skip(before).enumerate() {
                        grants.add(part_slot, self.badged(&mut minted, driver, mind::block::badge_for(vfs.window, true))?, CLIENT);
                        part_slot += 1;
                        let signature = match vfs.id { partition::Id::Mbr { signature, .. } => signature, partition::Id::Gpt(_) => 0 };
                        let _ = if n == 0 { core::fmt::Write::write_fmt(&mut parts, format_args!(" {:08x}:{}", signature, vfs.first)) } else { core::fmt::Write::write_fmt(&mut parts, format_args!(",{}", vfs.first)) };
                    }
                }
                let answering = whole.iter().flatten().filter(|(_, answers)| *answers);
                for (n, &(driver, answers)) in answering.chain(whole.iter().flatten().filter(|(_, answers)| !*answers)).enumerate() {
                    let slot = if n < BLOCK_DEVICES { SLOT_BLOCK_FIRST + n } else if part_slot < SLOT_VFS_PARTS_FIRST + VFS_PARTS { part_slot } else {
                        if answers { mind::println!("[INIT] {}: NO PLACE LEFT IN VFS_SERVER: ITS DISK IS NOT GIVEN", driver); }
                        continue;
                    };
                    grants.add(slot, self.badged(&mut minted, driver, mind::block::BADGE_WRITE)?, CLIENT);
                    self.vfs_whole[service_index(driver)] = true;
                    if slot == part_slot { part_slot += 1; let _ = core::fmt::Write::write_str(&mut parts, " whole"); }
                }
                if part_slot > SLOT_VFS_PARTS_FIRST { let _ = core::fmt::Write::write_str(&mut args, parts.as_str()); }
                if self.running(service_index("ramdisk")) { grants.add(SLOT_RAMDISK, self.badged(&mut minted, "ramdisk", mind::block::BADGE_WRITE)?, CLIENT); }
                self.lend(&mut grants, SLOT_VFS_RTC, "rtc")?;
            }
            // Pin controllers the firmware's tables name (issue 207): the first BCM2711 GPIO and the first PL061, as nodes.
            "gpio" => {
                let bcm2711 = self.nodes.bcm2711.and_then(|node| minted.mint(PLATFORM_MMIO, node, 0).ok());
                let pl061 = self.nodes.pl061.and_then(|node| minted.mint(PLATFORM_MMIO, node, 0).ok());
                if bcm2711.is_none() && pl061.is_none() { return Err(Error::NotFound); }
                if let Some(slot) = bcm2711 { grants.add(SLOT_DEV0, slot, 0); }
                if let Some(slot) = pl061 { grants.add(SLOT_DEV1, slot, 0); }
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                // hwdocs/ on the boot disk, in SLOT_MEM: SLOT_VFS is SLOT_DEV1, the PL061's (100000-KRN-0171 found them on one slot).
                grants.add(SLOT_MEM, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT);
            }
            "loader" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "loader")?, ALL);
                // Its client of vfs_server, badged for reading, goes to every program it loads.
                self.lend(&mut grants, 2, "rtc")?; grants.add(3, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT);
                self.lend(&mut grants, 4, "audio_gw")?; grants.add(5, minted.privilege(CAP_KIND_SPAWN)?, 0);
                self.lend(&mut grants, 6, "tts")?;
                // The client that alone opens system/own/, where it makes and scopes each program's own directory (000-KRN-0170).
                grants.add(7, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_OWNERS)?, CLIENT);
                // The same in the store, for an owner whose store.txt says `own store`: storefs's volume `own`, asked at a
                // program's start, when storefs, which starts later, serves or does not (311-KRN-0237).
                grants.add(10, self.badged(&mut minted, "storefs", mind::fs::BADGE_OWNERS)?, CLIENT);
                // keystore's client that asks for each program's secrets client, which it lends in SLOT_SECRETS (000-KRN-0182).
                grants.add(8, self.badged(&mut minted, "keystore", mind::network::BADGE_KEY_LOADER)?, CLIENT);
            }
            "audio_gw" => {
                // On aarch64 it has the H5's codec to drive (100004-KRN-0316), the A733's (205-KRN-0399) or a device on USB
                // (205-KRN-0468); without a codec and a USB host controller, no device. By what the machine has, not by whether
                // usb_host runs now: its client reaches a usb_host that starts later, and one that starts again.
                let usb = self.usb_controller();
                if cfg!(target_arch = "aarch64") && self.nodes.codec.is_none() && self.nodes.a733_audio.is_none() && !usb { return Err(Error::NotFound); }
                grants.add(SLOT_SERVICE, self.server(&mut minted, "audio_gw")?, ALL);
                // Intel HD Audio (class 04:03, 551-DRV-0010): BAR0's registers, its line where it has one below 16 (else
                // the gateway polls) and a DMA region. Every PC has it; it wins over AC97.
                if let Ok(device) = platform::find_device(0x04_03_00, 0xFF_FF_00, 0) {
                    self.devices[index] = Some(device);
                    if let Ok(bar) = Self::bar(&mut minted, device, 0, CAP_KIND_MMIO) {
                        grants.add(SLOT_DEV0, bar, 0);
                        if let Ok(irq) = minted.mint(PLATFORM_DEVICE_IRQ, device, 0) { grants.add(SLOT_IRQ, irq, 0); }
                        grants.copy(SLOT_MEM, self.dma(index, HDA_DMA_BYTES)?, 0);
                        // A second HD Audio function (the Ryzen's analog one beside its GPU's HDMI audio): BAR0 and its
                        // line; the gateway drives the first with an output path (213-KRN-0127).
                        if let Ok(second) = platform::find_device(0x04_03_00, 0xFF_FF_00, 1) {
                            if let Ok(bar) = Self::bar(&mut minted, second, 0, CAP_KIND_MMIO) {
                                grants.add(SLOT_DEV1, bar, 0);
                                if let Ok(irq) = minted.mint(PLATFORM_DEVICE_IRQ, second, 0) { grants.add(SLOT_AUDIO_IRQ1, irq, 0); }
                                self.others[index] = Some(second);
                            }
                        }
                    }
                }
                // LEGACY: AC97 (class 04:01): mixer and bus master port ranges and an IRQ line; without it the gateway reports no device.
                else if let Ok(device) = platform::find_device(0x04_01_00, 0xFF_FF_00, 0) {
                    self.devices[index] = Some(device);
                    let devices = (|| -> Result<[usize; 3]> { Ok([Self::bar(&mut minted, device, 0, CAP_KIND_PORTS)?, Self::bar(&mut minted, device, 1, CAP_KIND_PORTS)?, minted.mint(PLATFORM_DEVICE_IRQ, device, 0)?]) })();
                    if let Ok([mixer, bus_master, irq]) = devices {
                        grants.add(SLOT_DEV0, mixer, 0); grants.add(SLOT_DEV1, bus_master, 0); grants.add(SLOT_IRQ, irq, 0);
                        grants.copy(SLOT_MEM, self.dma(index, AUDIO_DMA_BYTES)?, 0);
                    }
                }
                // The H5's internal codec on the expansion board (100004-KRN-0316, for DRV's 100004-DRV-0123): its clocks,
                // resets and analog part opened, then the codec's page, the DMA engine's and a region; it polls, no line.
                else if let Some((codec, base)) = self.nodes.codec {
                    self.codec_open(false)?;
                    grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, codec, 0)?, 0);
                    grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, self.nodes.dma.ok_or(Error::NotFound)?, 0)?, 0);
                    grants.copy(SLOT_MEM, self.dma(index, AUDIO_DMA_BYTES)?, 0);
                    let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{} reg={:#x}", core::str::from_utf8(sunxi_codec_setup::CODEC).unwrap_or(""), base));
                }
                // The A733's ES8389 behind I2S4 (205-KRN-0399, for 205-DRV-0156): the codec's bus first, which starts before
                // this; its supply; then the audio PLL, clocks and pins, each masked write read back, I2S4's page, the DMA engine's and a
                // region; it polls, no line. Whatever is missing costs the codec alone: the gateway still serves a USB device.
                else if let Some(b) = self.nodes.a733_audio {
                    if !self.running(service_index("sunxi_i2c#2")) { mind::println!("[INIT] audio_gw: NO SERVICE ON THE CODEC'S I2C BUS: NO CODEC"); }
                    else if self.codec_rail().is_err() { mind::println!("[INIT] audio_gw: THE CODEC HAS NO SUPPLY: NO CODEC"); }
                    else if let Err(why) = b.open(node_update, || { mind::time::sleep(1); }) { mind::println!("[INIT] audio_gw: THE A733'S AUDIO CLOCKS AND PINS NOT OPENED ({:X?}): NO CODEC", why); }
                    else {
                        grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, b.i2s, 0)?, 0);
                        grants.add(SLOT_DEV1, minted.mint(PLATFORM_MMIO, b.dma, 0)?, 0);
                        grants.copy(SLOT_MEM, self.dma(index, AUDIO_DMA_BYTES)?, 0);
                        grants.add(a733_audio::BUS_SLOT, self.badged(&mut minted, "sunxi_i2c#2", sunxi_i2c_clients::BADGE_ES8389)?, CLIENT);
                        let _ = b.args(&mut args);
                    }
                }
                // The compositor's client for the microphone mark, and for nothing else (205-KRN-0429).
                if self.running(service_index("compositor")) { grants.add(SLOT_DISPLAY, self.badged(&mut minted, "compositor", mind::display::BADGE_MICROPHONE)?, CLIENT); }
                // A USB audio device's interfaces (213-KRN-0263, 000-DRV-0073): after the codecs, so a machine with only
                // a USB device gets it too.
                if usb { grants.add(SLOT_AUDIO_USB, self.badged(&mut minted, "usb_host", mind::usb::BADGE_AUDIO)?, CLIENT); }
            }
            "tts" => { grants.add(SLOT_SERVICE, self.server(&mut minted, "tts")?, ALL); self.lend(&mut grants, SLOT_AUDIO, "audio_gw")?; }
            // The video gateway (issue 158): the boot disk for video/synthetic, the compositor for the camera mark, and
            // usb_host's client for cameras (UVC interfaces only).
            "video_gw" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT); self.lend(&mut grants, SLOT_DEV0, "compositor")?;
                if self.running(service_index("usb_host")) { grants.add(mind::usb::SLOT_VIDEO, self.badged(&mut minted, "usb_host", mind::usb::BADGE_VIDEO)?, CLIENT); }
                // The one client of the A733's video engine, which starts later (205-KRN-0477): without it, or until it
                // answers, the gateway decodes its pictures itself.
                if self.nodes.a733_ve.is_some() { grants.add(mind::nodes::SLOT_PICTURE, self.badged(&mut minted, "sunxi_ve", mind::nodes::BADGE_PICTURE)?, CLIENT); }
            }
            "display" => {
                // The Ryzen's Radeon (1002:1638) for its display engine (213-DRV-0086; 213-KRN-0270, 0271), as DRV's survey
                // asks: BAR 5's two windows the engine uses (not its MSI-X table), the VBIOS image (the ACPI VFCT table,
                // read-only), BAR 0 past the GOP's screen for a second one, and the device's index. The command register
                // stays as the firmware left it; the device is not recorded, so init never stops it: DP-2 keeps its picture.
                let device = platform::find_device_id(0x03_00_00, 0xFF_00_00, 0x1638_1002, 0)?;
                let command = || mind::dev::device_config_at(SLOT_DEV0, device, 4).map(|v| v & 0xFFFF).unwrap_or(u32::MAX);
                let before = command();
                let registers = Self::bar(&mut minted, device, 5, CAP_KIND_MMIO)?;
                let engine = minted.window(registers, DISPLAY_ENGINE)?;
                let mailbox = minted.window(registers, DISPLAY_MAILBOX)?;
                mind::println!("[INIT] display: RADEON 1002:1638 (DEVICE {}); COMMAND {:04X} BEFORE THE GRANT, {:04X} AFTER; BAR 5 {:#X}+{:#X} AND {:#X}+{:#X}",
                               device, before, command(), DISPLAY_ENGINE.0, DISPLAY_ENGINE.1, DISPLAY_MAILBOX.0, DISPLAY_MAILBOX.1);
                grants.add(SLOT_DEV0, engine, 0); grants.add(SLOT_DEV1, mailbox, 0);
                // Without either, display still reads the engine's state (213-DRV-0086 step 1): each is said.
                let frames = Self::bar(&mut minted, device, 0, CAP_KIND_MMIO);
                match frames.and_then(|frames| minted.window(frames, DISPLAY_SECOND_SCREEN)) {
                    Ok(second) => grants.add(SLOT_MEM, second, 0),
                    Err(error) => mind::println!("[INIT] display: BAR 0 {:#X}+{:#X} NOT GRANTED: {:?}", DISPLAY_SECOND_SCREEN.0, DISPLAY_SECOND_SCREEN.1, error),
                }
                // The third screen's pixels, and display's second client of the compositor badged for that screen, only
                // together (display.wit 1.5, 213-KRN-0285).
                match frames.and_then(|frames| minted.window(frames, DISPLAY_THIRD_SCREEN)) {
                    Ok(third) => {
                        grants.add(mind::display::SLOT_THIRD_PIXELS, third, 0);
                        if self.running(service_index("compositor")) { grants.add(mind::display::SLOT_THIRD_SCREEN, self.badged(&mut minted, "compositor", mind::display::BADGE_THIRD_SCREEN)?, CLIENT); }
                    }
                    Err(error) => mind::println!("[INIT] display: BAR 0 {:#X}+{:#X} FOR A THIRD SCREEN NOT GRANTED: {:?}", DISPLAY_THIRD_SCREEN.0, DISPLAY_THIRD_SCREEN.1, error),
                }
                match hardware::acpi_table(b"VFCT") {
                    Some((slot, bytes)) => { minted.keep(slot); grants.add(SLOT_IRQ, slot, 0); mind::println!("[INIT] display: VBIOS: THE VFCT TABLE, {} BYTES, READ-ONLY", bytes); }
                    None => mind::println!("[INIT] display: NO VFCT TABLE: NO VBIOS IMAGE GRANTED"),
                }
                // Its client of the compositor, to offer it the second screen (display.wit 1.3, 213-KRN-0272).
                if self.running(service_index("compositor")) { grants.add(SLOT_DISPLAY, self.badged(&mut minted, "compositor", mind::display::BADGE_SCREEN)?, CLIENT); }
                // The second output's word after the device's index (213-KRN-0281, for 213-DRV-0099): data/displays.txt's
                // `output second off|read|light`, read at each start; with no line or another word, off, said which.
                let output = self.second_output();
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{} {}", device, output.word()));
            }
            // The stack holds only a client of the card driver (B.6): frames, no device.
            "netstack" => {
                // With the badge right: it mints the client its own waiting threads call through, BADGE_LOOP (205-NET-0146).
                grants.add(SLOT_SERVICE, self.server(&mut minted, "netstack")?, ALL | CAP_BADGE);
                for (slot, driver) in [SLOT_DEV0, SLOT_DEV1].into_iter().zip(self.wired_cards()) {
                    if let Some(driver) = driver { self.lend(&mut grants, slot, driver)?; }
                }
                // The Wi-Fi station as its third card: a client without BADGE_WIFI, which serves idl/net.wit (550-KRN-0097).
                // A prepared station's client answers ERR_PEER until it is started (000-KRN-0131).
                if self.present("wlan") { self.lend(&mut grants, WIFI_CARD, "wlan")?; }
                // A helpers-only client of loader, so `policy-program` / `grant-admit` verifies `loader::program-of(pid)`
                // for `<package>/<helper>` grants without trusting a package's entry hub (socket.wit 2.17, 264-LBD-0003).
                if self.present("loader") {
                    grants.add(SLOT_LOADER, self.badged(&mut minted, "loader", mind::process::BADGE_HELPERS_ONLY)?, CLIENT);
                }
            }
            // QEMU's stand-in radio (550-NET-0018): only the tests' images carry it, and it holds nothing but its endpoint.
            "wlansim" => grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL),
            // The 802.11 station (550-NET-0018) over the radio that runs: its client in slot 2, the station's alone (MC-2.3);
            // keystore's client for remembered networks in slot 3 (550-NET-0024). No radio, no station.
            "wlan" => {
                // A radio a safe start prepared serves the station once `svc start` starts it (000-KRN-0131).
                let radio = RADIOS.into_iter().find(|&r| self.running(service_index(r)))
                    .or_else(|| RADIOS.into_iter().find(|&r| self.prepared(service_index(r)))).ok_or(Error::NotFound)?;
                // With the badge right: it mints the reading client, BADGE_WIFI, of its own endpoint (550-KRN-0213).
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL | CAP_BADGE);
                self.lend(&mut grants, WIFI_RADIO, radio)?;
                if FULLMAC_RADIOS.contains(&radio) { let _ = core::fmt::Write::write_str(&mut args, "fullmac"); }
                if self.present("keystore") { grants.add(WIFI_KEYS, self.badged(&mut minted, "keystore", mind::network::BADGE_KEY_STATION)?, CLIENT); }
            }
            // The broker mints flow grants from an unbadged stack client that may badge (which itself may open nothing),
            // registers them through the stack's policy client and reads netpolicy.txt through a VFS client, whose badge
            // opens its private directory for the policy as changed (108, 108-KRN-0041, 000-KRN-0073).
            "netpolicy" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "netpolicy")?, ALL);
                grants.copy(2, self.keeper("netstack")?, CLIENT | CAP_BADGE);
                grants.add(3, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_NETPOLICY)?, CLIENT);
                grants.add(4, self.badged(&mut minted, "netstack", mind::network::BADGE_POLICY)?, CLIENT);
            }
            // The parser service holds its endpoint and the log only: it parses outside bytes for others (109-NET-0008).
            "parse" => { grants.add(SLOT_SERVICE, self.server(&mut minted, "parse")?, ALL); }
            // The model service (262-KRN-0178, docs/nn/runtime.md): its endpoint and the log; read-only scopes of the models
            // (`scopes_of`); its quota and workers by data/memory.conf at each start (`nnd_memory`). No network, device or
            // lifecycle client; with `npu-job`, the one client of a733_npu (178-KRN-0470).
            "nnd" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "nnd")?, ALL);
                if self.npu_for_jobs().is_some() {
                    grants.add(mind::nodes::SLOT_NPU, self.badged(&mut minted, "a733_npu", mind::nodes::BADGE_NPU)?, CLIENT);
                    mind::println!("[INIT] nnd: THE ONE CLIENT OF a733_npu (npu-job)");
                }
            }
            // The system clipboard (000-KRN-0235): its endpoint and nothing else; the shell gets the one client of it.
            // With the right to badge: it mints the BADGE_PROGRAM client a window manager asks for each program
            // (clipboard.wit 1.1 `program-client`, 000-APP-0032), as no copy on the wire carries that right (000-KRN-0073).
            "clipboard" => { grants.add(SLOT_SERVICE, self.server(&mut minted, "clipboard")?, ALL | CAP_BADGE); }
            // The TPM service alone holds the TPM's registers (351-KRN-0043); without a TPM it runs and says so.
            "tpm" => {
                // A node the kernel does not lend is said: tpm then reports no TPM, and keystore keeps its sealed key (801-KRN-0244).
                match self.nodes.tpm.map(|node| (node, minted.mint(PLATFORM_MMIO, node, 0))) {
                    Some((_, Ok(slot))) => grants.add(SLOT_DEV0, slot, 0),
                    Some((node, Err(error))) => mind::println!("[INIT] tpm: PLATFORM NODE {} NOT LENT: {:?}", node, error),
                    None => {}
                }
                grants.add(SLOT_SERVICE, self.server(&mut minted, "tpm")?, ALL);
            }
            // The Smart Battery System behind the embedded controller the ECDT names (211-PRT-0008): its two ports; the
            // SMBus host's base and the AC adapter's bit in the controller's space from the DSDT as arguments.
            "battery" if instance == 1 => {
                if self.nodes.jr510_meter.is_none() || !self.present("battery") || self.nodes.jr510.spmi.is_none() {
                    return Err(Error::NotFound);
                }
                self.lend(&mut grants, SLOT_BATTERY, "battery")?;
                grants.add(SLOT_LIFECYCLE, minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_LOW_CHARGE)?, CLIENT);
                let _ = core::fmt::Write::write_str(&mut args, "jr510-low-charge");
            }
            "battery" if self.nodes.jr510_meter.is_some() => {
                let node = self.nodes.jr510_meter.ok_or(Error::NotFound)?;
                grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
                grants.add(SLOT_DEV1, self.badged(&mut minted, "spmi_pmic", jr510_pmic::BADGE_SUPPLY)?, CLIENT);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                let _ = core::fmt::Write::write_str(&mut args, "jr510-gauge");
            }
            "battery" => {
                let (command, data, base, ac) = hardware::battery_place().ok_or(Error::NotFound)?;
                grants.add(SLOT_DEV0, minted.ports(command as usize, 1)?, 0);
                grants.add(SLOT_DEV1, minted.ports(data as usize, 1)?, 0);
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("smbus=0x{:02x}", base));
                if let Some((byte, bit)) = ac { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" ac=0x{:02x}.{}", byte, bit)); }
            }
            // The window broker holds nothing but its own program client, which it lends to window managers (issue 157).
            "windows" => { grants.add(SLOT_SERVICE, self.server(&mut minted, "windows")?, ALL); self.lend(&mut grants, 2, "windows")?; }
            // The key service makes the device key itself (RDRAND), needs the date for its certificate, and keeps the key
            // in its private directory of the boot disk, which only this client opens (351-NET-0005, 351-KRN-0040).
            // It badges the clients of programs' secrets it mints for the loader, so its endpoint keeps the right to (000-NET-0045).
            "keystore" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "keystore")?, ALL | CAP_BADGE); self.lend(&mut grants, 2, "rtc")?;
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_KEYSTORE)?, CLIENT);
                grants.add(4, self.badged(&mut minted, "tpm", mind::tpm::BADGE_SEAL)?, CLIENT); // seals the device key (351-NET-0006)
            }
            // The updater (351-KRN-0022): the clock and the boot disk, read-only but for the update zone (351-UPD-0008:
            // the slot that did not boot, the boot records in place) and system/updater (351-UPD-0027); TLS over the flow the policy gives "updater" (made
            // here and kept for restarts: the policy's term bounds it); a lifecycle client of init that may ask for a
            // restart of the machine; the firmware's boot variables.
            "updater" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "updater")?, ALL);
                self.lend(&mut grants, SLOT_RTC, "rtc")?;
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_UPDATE)?, CLIENT);
                if self.present("tls") { self.lend(&mut grants, SLOT_TLS, "tls")?; }
                // The parser reads the channels and manifests it fetches: it parses none itself (351-UPD-0007).
                if self.present("parse") { self.lend(&mut grants, SLOT_PARSE, "parse")?; }
                match self.flow(&mut minted, "updater") {
                    Some(flow) => grants.add(SLOT_NETWORK, flow, CLIENT),
                    None => mind::println!("[INIT] updater: NO NETWORK GRANT"),
                }
                grants.add(SLOT_LIFECYCLE, minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_REBOOT)?, CLIENT);
                grants.add(SLOT_FIRMWARE, minted.privilege(CAP_KIND_FIRMWARE)?, 0);
                // A loader client that only starts helpers: each check parses in a parser of its own (109-KRN-0117).
                grants.add(SLOT_LOADER, self.badged(&mut minted, "loader", mind::process::BADGE_HELPERS_ONLY)?, CLIENT);
                // Its own client of the block store, badged with its owner (351-KRN-0218): its pins and its account are its own,
                // so the shell's client cannot end them. It starts after the store; without the store it runs as before.
                if self.present("blockstore") {
                    let badge = mind::blockstore::OWNER_UPDATER | mind::blockstore::BADGE_GET | mind::blockstore::BADGE_PUT | mind::blockstore::BADGE_PUBLISH;
                    grants.add(SLOT_BLOCKSTORE, self.badged(&mut minted, "blockstore", badge)?, CLIENT);
                }
            }
            // The Effector agent's gateway (750-KRN-0119, `mind::effector`), only in a mode: the memory and the log to read,
            // the volumes to read, its private directory (`private_dir_of`), the screen to capture, as the shell's
            // `screenshot` (750-KRN-0153; the compositor shows its red dot meanwhile), a lifecycle client limited to what the
            // owner's policy names, and a reboot when it says so (BADGE_NAMED, 750-KRN-0121, 0154), and a writable scope of
            // its delivery root (`spawn`, 0120).
            "effector_gw" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "effector_gw")?, ALL);
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_EFFECTOR_GW)?, CLIENT);
                grants.add(mind::effector::SLOT_READER, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT);
                self.lend(&mut grants, SLOT_SYSINFO, "sysmon")?;
                // The screen, badged so that the gateway lights the Effector agent's mark too (800-KRN-0156).
                grants.add(SLOT_DISPLAY, self.badged(&mut minted, "compositor", mind::display::BADGE_REMOTE_EFFECTOR)?, CLIENT);
                grants.add(SLOT_LIFECYCLE, minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_NAMED)?, CLIENT);
                // The updater's client badged for the gateway (751-KRN-0185, 750-UPD-0020): it may stage and activate a
                // release only while init's remote-update counts, which the updater asks at each such request.
                if self.present("updater") { grants.add(SLOT_UPDATE, self.badged(&mut minted, "updater", mind::process::BADGE_UPDATE_GATEWAY)?, CLIENT); }
                let _ = core::fmt::Write::write_str(&mut args, "--service");
            }
            // The Effector agent's session, only in a mode: the clock, the flow the policy gives program `effector`, TLS
            // without the device certificate, the parser, the gateway as its session, its private directory and the owner's
            // data/effector/ to read (a scope made at each start), and init's client for its stop notice. Nothing that acts
            // on the machine: the gateway does.
            "effector" => {
                // The clock with the setting badge, so the agent can set it from the pinned server's time (801-KRN-0255).
                grants.add(SLOT_RTC, self.badged(&mut minted, "rtc", mind::rtc::BADGE_SET)?, CLIENT);
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_EFFECTOR)?, CLIENT);
                match self.flow(&mut minted, "effector") {
                    Some(flow) => grants.add(SLOT_NETWORK, flow, CLIENT),
                    None => mind::println!("[INIT] effector: NO NETWORK GRANT"),
                }
                // A TLS client that may listen for one admitted operation, never sign in as the device (750-NET-0124).
                if self.present("tls") { grants.add(SLOT_TLS, self.badged(&mut minted, "tls", mind::network::BADGE_TLS_LISTEN)?, CLIENT); }
                if self.present("parse") { self.lend(&mut grants, SLOT_PARSE, "parse")?; }
                grants.add(mind::effector::SLOT_GATEWAY, self.badged(&mut minted, "effector_gw", mind::effector::BADGE_SESSION)?, CLIENT);
                // init's client for its stop notice alone, so its last heartbeat can say it is going (750-KRN-0194).
                grants.add(SLOT_LIFECYCLE, minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_NOTICE)?, CLIENT);
                // Workers for its benchmark on every CPU, each holding only what it grants them (750-KRN-0159).
                flags |= SPAWN_WORKERS;
                mind::println!("[INIT] effector: {} MIB, 1 ENDPOINT AND WORKERS, AT MOST ONE PER CPU", EFFECTOR_MEMORY_MIB);
                let _ = core::fmt::Write::write_str(&mut args, "--service");
            }
            // Network time (111-KRN-0206): the flow the policy gives program `timed`, whose UDP rules are its time servers;
            // the clock with the setting badge; and its private directory, system/timed, for the floor. For NTS-KE
            // (111-NET-0075), its TCP rules' servers, a TLS client without the right to the device certificate, when tls
            // runs (it starts right after tls). Nothing else. Not started when the policy gives it no flow.
            // In the proxy-only mode it is not started: NTP cannot go through the proxy (104000-KRN-0359).
            "timed" => {
                if self.proxy_only_mode() { self.waits_for = Some("THE PROXY-ONLY MODE"); return Err(Error::NotFound); }
                let Some(flow) = self.flow(&mut minted, "timed") else { return Err(Error::NotFound) };
                grants.add(SLOT_NETWORK, flow, CLIENT);
                if self.present("tls") { grants.add(SLOT_TLS, self.badged(&mut minted, "tls", mind::network::BADGE_TLS_NO_DEVICE)?, CLIENT); }
                grants.add(SLOT_RTC, self.badged(&mut minted, "rtc", mind::rtc::BADGE_SET)?, CLIENT);
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_TIMED)?, CLIENT);
            }
            // The TLS service gets no network access: clients lend their flows. It alone may ask the key service to sign.
            "tls" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "tls")?, ALL);
                self.lend(&mut grants, 2, "rtc")?; grants.add(3, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_READER)?, CLIENT);
                grants.add(4, self.badged(&mut minted, "keystore", mind::network::BADGE_KEY_SIGNER)?, CLIENT);
            }
            // The release server (110-NET-0070): the flow the policy gives program `httpd`, whose listening grant names its
            // port; a TLS client with the right to the device certificate, for the server role (tls.wit 1.3: the key stays
            // in keystore); the parser for its request heads (MC-11.11); the clock; a read-only scope of data/releases/
            // (scopes_of). Nothing else. Not started when the policy gives it no flow.
            "httpd" => {
                let Some(flow) = self.flow(&mut minted, "httpd") else { return Err(Error::NotFound) };
                grants.add(SLOT_NETWORK, flow, CLIENT);
                self.lend(&mut grants, SLOT_TLS, "tls")?;
                self.lend(&mut grants, SLOT_PARSE, "parse")?;
                self.lend(&mut grants, SLOT_RTC, "rtc")?;
            }
            // UN-F9B's touch screen (100006-KRN-0417, made by DRV under KRN's delegation, for 100006-DRV-0159): on x86 only, the
            // device GDIX1002 the DSDT or an SSDT puts on an I2C bus, whose controller's `_ADR` (bus 0) is an Intel LPSS I2C
            // function, 8086:54E8 to 54EB; its BAR0 as registers only (no mastering, no DMA) and the input privilege; polled,
            // no line. Arguments: the function's index, then what the tables give as constants (the address, the HID
            // descriptor register, the bus speed and the controller's counts); the driver finds the rest.
            "i2c_hid" if cfg!(target_arch = "x86_64") => {
                let place = hardware::i2c_place(b"GDIX1002").ok_or(Error::NotFound)?;
                let d = place.device;
                let controller = core::str::from_utf8(&d.controller).unwrap_or("?");
                let found = place.adr.filter(|adr| adr >> 16 < 32 && adr & 0xFFFF < 8).and_then(|adr| hardware::function_at((adr >> 16) as u8, (adr & 7) as u8));
                let device = match found {
                    Some((device, id)) if (0x54E8_8086..=0x54EB_8086).contains(&id) && id & 0xFFFF == 0x8086 => device,
                    other => {
                        mind::println!("[INIT] i2c_hid: THE ACPI TABLES PUT GDIX1002 ON {} (_ADR {:X?}), WHERE NO INTEL LPSS I2C FUNCTION IS ({:X?})", controller, place.adr, other.map(|f| f.1));
                        self.waits_for = Some("ITS CONTROLLER IS NO LPSS I2C FUNCTION");
                        return Err(Error::NotFound);
                    }
                };
                self.devices[index] = Some(device);
                let registers = minted.mint(PLATFORM_DEVICE_BAR_IDLE, device, 0)?;
                if cap_info(registers).0 != CAP_KIND_MMIO { return Err(Error::NotFound); }
                grants.add(SLOT_DEV0, registers, 0);
                grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_INPUT)?, 0);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("{}", device));
                if let Some(address) = d.address { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" addr={:#x}", address)); }
                if let Some(register) = d.hid_register { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" hid={:#x}", register)); }
                if let Some(speed) = d.speed { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" hz={}", speed)); }
                if let Some((h, l, hold)) = place.counts { let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" {}={},{},{}", if d.speed == Some(100_000) { "sscn" } else { "fmcn" }, h, l, hold)); }
                mind::println!("[INIT] i2c_hid: GDIX1002 ON {} (_ADR {:X?}): DEVICE {}; ADDRESS {:X?}, HID REGISTER {:X?}, {:?} HZ, COUNTS {:?} FROM THE TABLES", controller, place.adr, device, d.address, d.hid_register, d.speed, place.counts);
            }
            // The proxy of the proxy-only mode (104000-KRN-0359): the flow the policy gives program `unred`, its own lines
            // and the `proxy-only` line's listening grant on loopback; a TLS client with the right to the device
            // certificate when tls runs, for its HTTPS front end and upstreams, as httpd's; a read-only scope of
            // data/unred/ (scopes_of). It writes nothing, so no private directory. Not started without its file or a flow.
            "unred" => {
                if !self.user_file(UNRED_CONF) { self.waits_for = Some("NO data/unred/config.json"); return Err(Error::NotFound); }
                let Some(flow) = self.flow(&mut minted, "unred") else { return Err(Error::NotFound) };
                grants.add(SLOT_NETWORK, flow, CLIENT);
                if self.present("tls") { self.lend(&mut grants, SLOT_TLS, "tls")?; }
            }
            // The micro-messenger server (950-KRN-0425, for COM's 950-COM-0017): the flow the policy gives program `msgd`,
            // whose listening grant names its port; a TLS client with the right to the device certificate, for the server
            // role (keystore signs the handshakes); the parser (MC-11.11); a read-only scope of data/msgd/ in SLOT_VFS and
            // its private state directory in SLOT_OWN (scopes_of). Nothing else. Not started without its file or a port.
            "msgd" => {
                if !self.user_file(MSGD_CONF) { self.waits_for = Some("NO data/msgd/config.json"); return Err(Error::NotFound); }
                if !self.policy_listens("msgd") { self.waits_for = Some("THE POLICY GIVES IT NO LISTENING GRANT"); return Err(Error::NotFound); }
                let Some(flow) = self.flow(&mut minted, "msgd") else { return Err(Error::NotFound) };
                grants.add(SLOT_NETWORK, flow, CLIENT);
                self.lend(&mut grants, SLOT_TLS, "tls")?;
                self.lend(&mut grants, SLOT_PARSE, "parse")?;
            }
            // The A733's NPU (178-KRN-0341 part B, for 178-DRV-0154's service), only with link.conf's `npu-job`: init powers,
            // resets and clocks it by a733_npu's checked list, then lends its page, its line (SPI 65, 205-KRN-0398) and a 116 KiB
            // pool below 4 GiB (uncached: the tree has no dma-coherent), and keeps its endpoint for idl/npu.wit. A grant that
            // fails stops the NPU again. a733_npu writes the NPU's page tables and holds its registers, so it is in the TCB for memory.
            "a733_npu" => {
                let b = self.npu_for_jobs().ok_or(Error::NotFound)?;
                if self.npu_power(true).is_err() { return Err(Error::NotFound); }
                let page = match minted.mint(PLATFORM_MMIO, b.npu, 0) { Ok(p) => p, Err(e) => { let _ = self.npu_power(false); return Err(e); } };
                grants.add(SLOT_DEV0, page, 0);
                // A line the kernel refuses leaves the service polling, said once.
                match minted.mint(PLATFORM_NODE_IRQ, b.npu, 0) {
                    Ok(line) => grants.add(SLOT_IRQ, line, 0),
                    Err(e) => mind::println!("[INIT] a733_npu: SPI 65 NOT LENT ({:?}): THE SERVICE POLLS", e),
                }
                let pool = match self.dma(index, A733_NPU_POOL_BYTES) { Ok(p) => p, Err(e) => { let _ = self.npu_power(false); return Err(e); } };
                grants.copy(SLOT_MEM, pool, 0);
                let server = match self.server(&mut minted, name) { Ok(s) => s, Err(e) => { let _ = self.npu_power(false); return Err(e); } };
                grants.add(SLOT_SERVICE, server, ALL);
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("vip9000nanodi pid=0x1000003b client={}", mind::nodes::BADGE_NPU));
            }
            // The A733's video engine (205-KRN-0477, for 205-DRV-0186's service): init powers, resets and clocks it by a733_ve's
            // checked list, then lends the decoder's page alone, its line (SPI 49) and a pool below 4 GiB. A grant that fails
            // switches it off again. It reads and writes the physical addresses sunxi_ve gives it, so that is in the TCB for memory.
            "sunxi_ve" => {
                let b = self.nodes.a733_ve.ok_or(Error::NotFound)?;
                let restore = Self::ve_on(b)?;
                if let Err(e) = self.ve_grants(index, &mut minted, &mut grants, b) { Self::ve_off(b, restore); return Err(e); }
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!("client={}", mind::nodes::BADGE_PICTURE));
            }
            // The SSH server (112-NET-0072): the flow the policy gives program `sshd`, whose listening grant names its port;
            // keystore's client for `ssh-host` alone (the device key signs each key exchange and stays in keystore); a writable
            // scope of data/ (scopes_of), where its keys file and its files are; the shell's client badged
            // BADGE_SHELL_REMOTE, whose lines the shell runs on a remote session's rule (112-APP-0136): `run` alone, nothing
            // that asks at the machine, no policy, update or firmware. Not started without the flow.
            "sshd" => {
                let Some(flow) = self.flow(&mut minted, "sshd") else { return Err(Error::NotFound) };
                grants.add(SLOT_NETWORK, flow, CLIENT);
                grants.add(4, self.badged(&mut minted, "keystore", mind::network::BADGE_KEY_SSH_HOST)?, CLIENT);
                grants.add(SLOT_SHELL, self.badged(&mut minted, "shell", mind::process::BADGE_SHELL_REMOTE)?, CLIENT);
            }
            // The SSH service (351-KRN-0115) has no network either: clients lend their flows. It alone may ask the key
            // service to sign an SSH login.
            "ssh" => {
                grants.add(SLOT_SERVICE, self.server(&mut minted, "ssh")?, ALL);
                grants.add(4, self.badged(&mut minted, "keystore", mind::network::BADGE_KEY_SSH)?, CLIENT);
            }
            "virtio_net" => {
                // The instance's VirtIO network card (vendor 1AF4, class 02:00, modern-only 1041 or transitional 1000), in
                // PCI order: instance n drives the n-th card.
                let mut cards: [usize; 8] = [usize::MAX; 8]; let mut found = 0;
                for id in [0x1041_1AF4, 0x1000_1AF4] {
                    for nth in 0.. { match platform::find_device_id(0x02_00_00, 0xFF_FF_00, id, nth) { Ok(device) if found < cards.len() => { cards[found] = device; found += 1; } _ => break } }
                }
                cards[..found].sort_unstable();
                let device = *cards[..found].get(instance).ok_or(Error::NotFound)?;
                self.devices[index] = Some(device);
                // The modern interface when the device describes it in one memory BAR: that BAR and an MSI-X vector (the
                // legacy line if MSI-X cannot be set up); otherwise the legacy registers in I/O BAR0 and the legacy line.
                let probe = (0..6).find_map(|bar| platform::cap(PLATFORM_DEVICE_BAR, device, bar).ok());
                let modern = probe.and_then(|slot| { let layout = mind::virtio::Layout::read(slot); let _ = ipc::drop_cap(slot); layout }).and_then(|l| l.single_bar());
                match modern {
                    Some(bar) => {
                        grants.add(SLOT_DEV0, Self::bar(&mut minted, device, bar as usize, CAP_KIND_MMIO)?, 0);
                        grants.add(SLOT_IRQ, minted.mint(PLATFORM_DEVICE_MSIX, device, 0).or_else(|_| minted.mint(PLATFORM_DEVICE_IRQ, device, 0))?, 0);
                    }
                    // LEGACY: a VirtIO card without the modern interface (docs/legacy.md).
                    None => { grants.add(SLOT_DEV0, Self::bar(&mut minted, device, 0, CAP_KIND_PORTS)?, 0); grants.add(SLOT_IRQ, minted.mint(PLATFORM_DEVICE_IRQ, device, 0)?, 0); }
                }
                grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL); grants.copy(SLOT_MEM, self.dma(index, NET_DMA_BYTES)?, 0);
            }
            // The observe privilege (read-only statistics, MC-10.2) goes to sysmon and to logd, which names the sender
            // of a record from the kernel's task records (MC-10.6).
            "logd" => { grants.add(SLOT_SERVICE, self.server(&mut minted, "logd")?, ALL); grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_OBSERVE)?, 0); }
            "sysmon" => { grants.add(SLOT_SERVICE, self.server(&mut minted, "sysmon")?, ALL); grants.add(SLOT_PRIV, minted.privilege(CAP_KIND_OBSERVE)?, 0); }
            "shell" => {
                // Only the exact frost platform sends shutdown to init before stopping the PMIC service.
                if self.nodes.jr510.spmi.is_some() || self.nodes.jr510.dsi.is_some() {
                    let _ = core::fmt::Write::write_str(&mut args, frost_shell::SHELL_OFF);
                }
                // Application slots plus process control, input injection (UART) and the serial line.
                flags |= SPAWN_SCREEN;
                // Badged: an unbadged copy could be badged for reboot by whoever holds it (351-KRN-0022).
                grants.add(SLOT_INIT, minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_LIFECYCLE)?, CLIENT);
                for (slot, service) in [(SLOT_LOADER, "loader"), (SLOT_TTS, "tts")] { self.lend(&mut grants, slot, service)?; }
                // The clients that may set the clock (211-KRN-0051) and the audio levels (000-KRN-0118); programs get the
                // plain ones from the loader. Apart, the only one that captures sound, which the shell lends a program
                // that asks for the microphone (205-KRN-0429).
                grants.add(SLOT_AUDIO, self.badged(&mut minted, "audio_gw", mind::audio::BADGE_LEVELS)?, CLIENT);
                grants.add(SLOT_MICROPHONE, self.badged(&mut minted, "audio_gw", mind::audio::BADGE_CAPTURE)?, CLIENT);
                grants.add(SLOT_RTC, self.badged(&mut minted, "rtc", mind::rtc::BADGE_SET)?, CLIENT);
                // The user's file client: writes on ram: and in the boot disk's data directory (applications read only).
                grants.add(SLOT_VFS, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_USER)?, CLIENT);
                grants.add(SLOT_CONTROL, minted.privilege(CAP_KIND_CONTROL)?, 0); grants.add(SLOT_INPUT, minted.privilege(CAP_KIND_INPUT)?, 0);
                // A PC without COM1 lends none: its ports read all ones, and a shell reading them would never draw (213-KRN-0098).
                // A board whose console is no PL011 (the A64's 16550) lends none either: the kernel keeps it (100000-KRN-0171).
                // With link.conf's `uart` the console UART is the link's (100000-KRN-0221).
                let line = (!self.link_word("uart")).then(|| minted.serial(self.nodes.console));
                match line {
                    None => mind::println!("[INIT] NO SERIAL LINE: THE CONSOLE UART IS THE LINK'S (LINK.CONF SAYS `uart`)"),
                    Some(Ok(serial)) if mind::dev::Uart::open(serial).is_some() => {
                        if mind::dev::cap_info(serial).0 == CAP_KIND_CONSOLE { mind::println!("[INIT] SERIAL LINE: THE CONSOLE AS THE KERNEL'S BYTE CHANNEL, ITS PAGE LENT TO NONE"); }
                        grants.add(SLOT_SERIAL, serial, 0)
                    }
                    _ if cfg!(target_arch = "aarch64") => mind::println!("[INIT] NO SERIAL LINE: NO PL011 CONSOLE TO LEND, THE SHELL GETS NONE"),
                    _ => mind::println!("[INIT] NO SERIAL LINE: NO 16550 ANSWERS AT COM1 (3F8), THE SHELL GETS NONE"),
                }
                self.lend(&mut grants, SLOT_SYSINFO, "sysmon")?;
                grants.add(SLOT_AUTHORITY, self.badged(&mut minted, "sysmon", mind::stat::BADGE_AUTHORITY)?, CLIENT);
                let keyboard = self.keyboard(); self.lend(&mut grants, SLOT_KEYBOARD, keyboard)?; self.lend(&mut grants, SLOT_DISPLAY, "compositor")?;
                // Diagnostics (ERR_PEER without a network card), with the right to mint the read-only BADGE_COUNTERS copy it
                // lends for REQUEST_NET_COUNTERS (000-NET-0015): virtio_net's badge only narrows a client.
                grants.copy(SLOT_NET, self.keeper(self.wired_cards()[0].unwrap_or("virtio_net"))?, CLIENT | CAP_BADGE);
                grants.add(SLOT_SOCKET, self.badged(&mut minted, "netstack", mind::network::BADGE_OPERATOR)?, CLIENT); // every destination
                self.lend(&mut grants, SLOT_NETPOLICY, "netpolicy")?;
                self.lend(&mut grants, SLOT_PARSE, "parse")?;
                self.lend(&mut grants, SLOT_TPM, "tpm")?;
                if self.present("battery") { self.lend(&mut grants, SLOT_BATTERY, "battery")?; }
                // The station's configuration client that may join, leave and forget, lent on for REQUEST_WIFI (550-KRN-0097).
                if self.present("wlan") { grants.add(SLOT_WIFI, self.badged(&mut minted, "wlan", mind::network::BADGE_WIFI_CHANGE)?, CLIENT); }
                // With the right to mint the BADGE_TLS_NO_DEVICE copy it lends to programs (351-NET-0022): tls's badge only narrows.
                grants.copy(SLOT_TLS, self.keeper("tls")?, CLIENT | CAP_BADGE);
                // The SSH service's, with the right to badge, lent on for REQUEST_SSH (351-KRN-0115); the updater's, for the
                // shell's own `update` command and no program (351-KRN-0116).
                if self.present("ssh") { grants.copy(SLOT_SSH, self.keeper("ssh")?, CLIENT | CAP_BADGE); }
                if self.present("updater") {
                    self.lend(&mut grants, SLOT_UPDATE, "updater")?;
                    // One that may only read its state, the shell's: it lends a copy for REQUEST_UPDATE_READ (100003-KRN-0291).
                    grants.add(SLOT_UPDATE_READ, self.badged(&mut minted, "updater", mind::process::BADGE_UPDATE_READ)?, CLIENT);
                }
                // The model service's, with the right to badge, lent for REQUEST_NN with a badge for each start: a copy of the
                // client init keeps, revoked before a new shell starts (262-KRN-0178).
                if self.present("nnd") { grants.copy(SLOT_NN, self.shell_nn()?, CLIENT | CAP_BADGE); }
                // The clipboard's, with the right to badge: the shell mints the manager's copy and a program's for
                // REQUEST_CLIPBOARD (000-KRN-0235, 000-APP-0032), revoked before a new shell starts.
                if self.present("clipboard") { grants.copy(SLOT_CLIPBOARD, self.shell_clipboard()?, CLIENT | CAP_BADGE); }
                // The client that sets the machine's modes, for the shell's `mode` command and no program (750-KRN-0143).
                grants.add(SLOT_MODE, minted.badged(SLOT_SERVICE, CLIENT, mind::process::BADGE_MODE)?, CLIENT);
                // The installer's client, for the shell's `install` command and no program, on a live boot alone (352-KRN-0269).
                if self.live() && self.running(service_index("vfs_server")) {
                    grants.add(SLOT_INSTALL, self.badged(&mut minted, "vfs_server", mind::fs::BADGE_INSTALL)?, CLIENT);
                    mind::println!("[INIT] A LIVE BOOT: THE SHELL GETS THE INSTALLER'S CLIENT");
                }
                // Its command endpoint, kept across its restarts, so that a client init lends reaches it (800-KRN-0148); with the
                // right to badge, for the BADGE_SHELL_SECRET copy it lends for REQUEST_SECRET_LINE (000-KRN-0224).
                grants.add(SLOT_COMMANDS, self.server(&mut minted, "shell")?, ALL | CAP_BADGE);
                self.lend(&mut grants, SLOT_WINDOWS, "windows")?;
                grants.add(SLOT_WINDOW_MANAGER, self.badged(&mut minted, "windows", mind::window::BADGE_MANAGER)?, CLIENT);
                if self.present("blockstore") {
                    grants.add(SLOT_BLOCKSTORE, self.badged(&mut minted, "blockstore", mind::blockstore::BADGE_GET | mind::blockstore::BADGE_PUT | mind::blockstore::BADGE_PUBLISH)?, CLIENT);
                    // One that may only get, for programs that only read (300-KRN-0024).
                    grants.add(SLOT_BLOCKSTORE_READ, self.badged(&mut minted, "blockstore", mind::blockstore::BADGE_GET)?, CLIENT);
                    // One that may recover the volume key, the shell's alone: it lends a copy for REQUEST_RECOVER (308-KRN-0204).
                    grants.add(SLOT_RECOVER, self.badged(&mut minted, "blockstore", mind::blockstore::BADGE_RECOVER)?, CLIENT);
                }
                // keystore's client that types the owner's passphrase, the shell's alone (308-KRN-0205).
                if self.present("keystore") { grants.add(SLOT_PASSPHRASE, self.badged(&mut minted, "keystore", mind::network::BADGE_KEY_PASSPHRASE)?, CLIENT); }
                // The Effector gateway's owner client, the shell's alone (801-KRN-0246): status, reload-policy and audit, no action.
                // Its endpoint is kept, so this one reaches each start of the gateway and answers ERR_PEER while no mode runs it.
                grants.add(SLOT_EFFECTOR, self.badged(&mut minted, "effector_gw", mind::effector::BADGE_OWNER)?, CLIENT);
                // Its bench client, kept the same way: the shell lends a copy to the program that serves the bench (100005-KRN-0415).
                grants.add(SLOT_BENCH, self.badged(&mut minted, "effector_gw", mind::effector::BADGE_BENCH)?, CLIENT);
                // storefs's client that writes, as vfs_server's does (BADGE_USER); the shell lends it on (311-KRN-0190).
                if self.present("storefs") { grants.add(SLOT_STOREFS, self.badged(&mut minted, "storefs", mind::fs::BADGE_USER)?, CLIENT); }
                // The firmware's variables (the boot order), lent on with the user's consent (351-KRN-0027).
                grants.add(SLOT_FIRMWARE, minted.privilege(CAP_KIND_FIRMWARE)?, 0);
                if self.present("gpio") { grants.add(SLOT_GPIO, self.badged(&mut minted, "gpio", mind::gpio::BADGE_CONTROL)?, CLIENT); }
                // Lent on with the user's consent; a prepared gateway's client answers ERR_PEER until it is started.
                if self.present("video_gw") { self.lend(&mut grants, SLOT_CAMERA, "video_gw")?; }
            }
            _ => return Err(Error::NotFound),
        }
        // Every service writes to the system log; the shell's client may also read it (and lends it to dmesg), and
        // vfs_server's, which saves it on the boot disk's log partition (211-KRN-0019).
        if matches!(name, "shell" | "vfs_server" | "link" | "effector_gw") { grants.add(SLOT_LOG, self.badged(&mut minted, "logd", mind::log::BADGE_READ)?, CLIENT); }
        else if name != "logd" { self.lend(&mut grants, SLOT_LOG, "logd")?; }
        // Quotas are init's policy: loader gets all of init's root quota but what the services need (issue 171: no
        // fixed count of applications; memory limits them); the shell serves voice control on one endpoint (issue 079).
        let quota = match name {
            // The applications' memory is charged to loader too: it may use all of init's (issue 150).
            "loader" => Quota { tasks: QUOTA_MAX as u16 - SERVICE_QUOTA, endpoints: QUOTA_MAX as u16 - SERVICE_QUOTA, memory_mib: SPAWN_MEMORY_ALL as u16 },
            "shell" => Quota { tasks: 0, endpoints: 1, memory_mib: 0 },
            // The endpoint a check's parser serves (109-KRN-0117).
            "updater" => Quota { endpoints: 1, ..Quota::default() },
            // The endpoint of nnd's probe for workers; its memory and workers come with its line of data/memory.conf.
            "nnd" => Quota { endpoints: 1, ..Quota::default() },
            "clipboard" => Quota { endpoints: 1, ..Quota::default() },
            // The endpoint a733_npu binds its line to, apart from its service endpoint (178-KRN-0341 part B; the sixteenth
            // A733 board run found its line unbound without it).
            "a733_npu" => Quota { endpoints: 1, ..Quota::default() },
            // sunxi_ve binds its line to one too.
            "sunxi_ve" => Quota { endpoints: 1, ..Quota::default() },
            "video_gw" => Quota { memory_mib: VIDEO_MEMORY_MIB, ..Quota::default() },
            // The endpoint where the programs link starts send their output (800-LNK-0009, 800-KRN-0137).
            "link" => Quota { endpoints: 1, ..Quota::default() },
            // The windows' memory is the broker's: a pixel window has room for the screen (up to 1920 × 1200, 9 MiB)
            // so that its content follows its frame (issue 163).
            "windows" => Quota { memory_mib: WINDOWS_MEMORY_MIB, ..Quota::default() },
            // The block store's index grows with its disk (251-STO-0013): 56 MiB at most, beside what it held before.
            "blockstore" => Quota { memory_mib: BLOCKSTORE_MEMORY_MIB, ..Quota::default() },
            // The Effector session measures memory as the other agents do, beside its own heap (750-KRN-0158).
            // One endpoint, which its workers answer on (750-KRN-0159).
            "effector" => Quota { tasks: EFFECTOR_TASKS, endpoints: 1, memory_mib: EFFECTOR_MEMORY_MIB },
            // On top of the default, three screens: the compositor's shadow copy of the framebuffer, and the two sealed
            // copies `record` holds, the frame it codes and the one before (211-KRN-0095); 20 MiB each at 2880 × 1800.
            // With the H5's flip it maps the back buffers too (100004-KRN-0323).
            "compositor" => Quota { memory_mib: (HEAP_MAX_BYTES >> 20) as u16 + 3 * self.screen_mib + if self.flip_bytes().is_some() { mind::nodes::FLIP_BUFFERS as u16 * self.screen_mib } else { 0 }, ..Quota::default() },
            _ => Quota::default(),
        };
        if self.live() {
            if let Some((_, dir)) = private_dir_of(name, true) {
                let _ = core::fmt::Write::write_fmt(&mut args, format_args!(" state={}", dir));
            }
        }
        let mut kept = ([0u8; ARGS_KEPT], args.as_str().len());
        kept.0[..kept.1].copy_from_slice(args.as_str().as_bytes());
        Ok((Plan { grants, flags, quota, args: kept }, minted))
    }

    fn spawn(&mut self, index: usize, plan: Plan) -> Result<u64> {
        let name = unit_name(index);
        let plan = match name { "nnd" => self.nnd_memory(plan), "tts" => self.tts_memory(plan), _ => plan };
        // A new shell starts with no client of nnd the old one minted or lent: every copy of the kept one goes (262-KRN-0178).
        if let Some(kept) = self.shell_nn.filter(|_| name == "shell" && self.starts[index] > 0) {
            match ipc::revoke(kept) {
                Ok(removed) => mind::println!("[INIT] shell: {} CLIENTS OF nnd THE OLD SHELL HELD OR LENT REVOKED", removed),
                Err(error) => mind::println!("[INIT] shell: THE OLD SHELL'S CLIENTS OF nnd NOT REVOKED ({:?})", error),
            }
        }
        // And none of the clipboard's (000-KRN-0235).
        if let Some(kept) = self.shell_clipboard.filter(|_| name == "shell" && self.starts[index] > 0) {
            match ipc::revoke(kept) {
                Ok(removed) => mind::println!("[INIT] shell: {} CLIENTS OF clipboard THE OLD SHELL HELD OR LENT REVOKED", removed),
                Err(error) => mind::println!("[INIT] shell: THE OLD SHELL'S CLIENTS OF clipboard NOT REVOKED ({:?})", error),
            }
        }
        let mut grants = plan.grants; let mut receiver = None;
        // The shell serves its commands in SLOT_COMMANDS: its slot 1 is its client of init (800-KRN-0148).
        let serves = if name == "shell" { SLOT_COMMANDS } else { SLOT_SERVICE };
        if let Some(keeper) = self.keepers[index] {
            for g in grants.list[..grants.count].iter_mut().filter(|g| g.own as usize == keeper && g.child as usize == serves) {
                let rights = g.rights; // ALL, with CAP_BADGE for a server that badges its own clients
                let slot = ipc::mint(keeper, rights, 0, 0)?; *g = grant_moved(serves, slot, rights); receiver = Some(slot);
            }
        }
        // Files confined to a directory: a scope ends with the task that took it up, so each start gets new ones
        // (750-KRN-0120): link's data/link/, the Effector services' private directories and the owner's data/effector/.
        if let Some((badge, dir)) = private_dir_of(name, self.live()) {
            match self.make_dir(badge, dir) {
                Err(error) => mind::println!("[INIT] {}: {} NOT MADE ({:?})", name, dir, error),
                Ok(()) if self.live() => mind::println!("[INIT] {}: PRIVATE VOLATILE STATE {}", name, dir),
                Ok(()) => {}
            }
        }
        let (mut scopes, mut taken) = ([0usize; 3], 0);
        for &(child, badge, dir, writable, make) in scopes_of(name) {
            if grants.count >= SPAWN_GRANTS_MAX { break; }
            let dir = if dir == LINK_DIR { self.link_dir() } else if dir == MSGD_STATE_DIR && self.live() { LIVE_MSGD_STATE_DIR } else { dir };
            match self.scope(badge, dir, writable, make) {
                Ok(slot) => {
                    if dir == LIVE_MSGD_STATE_DIR { mind::println!("[INIT] {}: PRIVATE VOLATILE STATE {}", name, dir); }
                    grants.list[grants.count] = grant_moved(child, slot, CLIENT); grants.count += 1; scopes[taken] = slot; taken += 1;
                }
                Err(error) => mind::println!("[INIT] {}: NO FILES IN {} ({:?})", name, dir, error),
            }
        }
        // link also writes data/firmware/, made if missing, in SLOT_FILE: a driver's new proprietary file goes over the cable,
        // not by writing the disk again (800-KRN-0173, for 800-LNK-0027; at every start since 801-KRN-0247). The user's badge writes there.
        if name == "link" && grants.count < SPAWN_GRANTS_MAX {
            match self.scope(mind::fs::BADGE_USER, FIRMWARE_DIR, true, true) {
                Ok(slot) => { grants.list[grants.count] = grant_moved(SLOT_FILE, slot, CLIENT); grants.count += 1; scopes[taken] = slot; taken += 1; }
                Err(error) => mind::println!("[INIT] {}: NO FILES IN {} ({:?})", name, FIRMWARE_DIR, error),
            }
        }
        // The Effector gateway's deliveries: a writable scope of the root the owner's policy names, read at each start
        // (750-KRN-0120); none without one. The policy's parser refuses a root outside data/ or in a protected tree.
        if let Some(policy) = (name == "effector_gw" && grants.count < SPAWN_GRANTS_MAX).then(|| self.effector_policy()).flatten() {
            if let Some(root) = policy.deliver() {
                let dir = root.trim_end_matches('/');
                match self.scope(mind::fs::BADGE_USER, dir, true, true) {
                    Ok(slot) => { grants.list[grants.count] = grant_moved(SLOT_FILE, slot, CLIENT); grants.count += 1; scopes[taken] = slot; taken += 1; }
                    Err(error) => mind::println!("[INIT] {}: NO FILES IN {} ({:?})", name, dir, error),
                }
            }
        }
        // Where the gateway installs signed application packages: the apps: data volume (MIND APPS) when mounted (264-UPD-0058),
        // else data/apps/ on the boot volume (750-KRN-0169); the loader checks what it finds there before a run.
        if name == "effector_gw" && grants.count < SPAWN_GRANTS_MAX {
            let (place, scoped) = match self.scope(mind::fs::BADGE_USER, "apps:", true, false) {
                Ok(slot) => ("apps:", Ok(slot)),
                Err(_) => {
                    if let Err(error) = self.make_dir(mind::fs::BADGE_USER, mind::effector::APPS_DIR) { mind::println!("[INIT] {}: {} NOT MADE ({:?})", name, mind::effector::APPS_DIR, error); }
                    (mind::effector::APPS_DIR, self.scope(mind::fs::BADGE_USER, mind::effector::APPS_DIR, true, true))
                }
            };
            match scoped {
                Ok(slot) => {
                    if place == "apps:" { mind::println!("[INIT] {}: PACKAGES ON apps:", name); }
                    grants.list[grants.count] = grant_moved(SLOT_APPS, slot, CLIENT); grants.count += 1; scopes[taken] = slot; taken += 1;
                }
                Err(error) => mind::println!("[INIT] {}: NO FILES IN {} ({:?})", name, place, error),
            }
        }
        // `name\0arguments` where the plan has arguments.
        let (args, count) = plan.args;
        let mut text = [0u8; NAME_MAX + 1 + ARGS_KEPT];
        let length = if count == 0 { name.len() } else { name.len() + 1 + count };
        text[..name.len()].copy_from_slice(name.as_bytes());
        if count > 0 { text[name.len() + 1..length].copy_from_slice(&args[..count]); }
        // A replaced service starts from its image in data/link/ (800-KRN-0144): a read-only copy for the kernel to copy.
        let replaced = match self.replaced[index] { Some((object, len)) => Some((ipc::mint(object, CAP_READ, 0, 0)?, len)), None => None };
        let image = replaced.map_or(Image::Boot(unit_image(index).0), |(cap, len)| Image::Memory { cap, len, number: 0 });
        self.mark_start(index);
        // Each scope's badge, read while init still holds it: the spawn moves the scopes to the service.
        let badges: [u16; 3] = core::array::from_fn(|i| if i < taken { mind::dev::cap_info(scopes[i]).1 as u16 } else { 0 });
        let spawned = mind::process::spawn_raw(&text[..length], image, &grants.list[..grants.count], plan.flags, plan.quota);
        if let Some((cap, _)) = replaced { let _ = ipc::drop_cap(cap); }
        let pid = spawned.inspect_err(|_| { for slot in receiver.into_iter().chain(scopes[..taken].iter().copied()) { let _ = ipc::drop_cap(slot); } })?;
        self.adopt(name, pid, &badges[..taken]);
        self.pids[index] = pid;
        self.starts[index] += 1;
        self.stopped[index] = false;
        // init is the lifecycle owner of every service and receives its exit notice (MC-6.8).
        if mind::process::watch(pid, Endpoint::SERVICE).is_err() { mind::println!("[INIT] {} NOT WATCHED", name); }
        mind::println!("[INIT] STARTED {} PID={}", name, pid);
        Ok(pid)
    }
}

impl Init {
    // A watched service ended: restart it within the budget, otherwise quarantine it until the operator runs it.
    fn ended(&mut self, exit: mind::ipc::Exit) {
        if exit.lost != 0 { mind::println!("[INIT] {} EXIT NOTICES LOST", exit.lost); }
        let Some(index) = (1..UNITS).find(|&i| self.pids[i] == exit.pid) else { return };
        let name = unit_name(index);
        if self.quiesce(index).is_err() { return; }
        // Stopped on request (idl/init.wit `stop`): it stays stopped until it is started again.
        if self.stopped[index] { mind::println!("[INIT] {} PID={} STOPPED", name, exit.pid); return; }
        match exit.reason & 0xFF {
            EXIT_NORMAL => mind::println!("[INIT] {} PID={} EXITED", name, exit.pid),
            EXIT_KILLED => mind::println!("[INIT] {} PID={} KILLED", name, exit.pid),
            EXIT_MEMORY => mind::println!("[INIT] {} PID={} PAST ITS MEMORY QUOTA", name, exit.pid),
            _ => mind::println!("[INIT] {} PID={} FAULT VECTOR {}", name, exit.pid, exit.reason >> 8),
        }
        let now = mind::time::uptime_ms() as u64;
        let recent = &mut self.restarts[index];
        if recent.iter().filter(|&&at| at != 0 && now - at < RESTART_WINDOW_MS).count() >= RESTART_BUDGET {
            self.quarantined[index] = true;
            let cool = if self.cool[index].1 == 0 { COOL_FIRST_MS } else { (self.cool[index].1 * 2).min(COOL_MAX_MS) };
            self.cool[index] = (mind::time::uptime_ms() + cool, cool);
            mind::println!("[INIT] {} QUARANTINED: {} RESTARTS IN {} S; STARTED AGAIN IN {} S", name, RESTART_BUDGET, RESTART_WINDOW_MS / 1000, cool / 1000);
            return;
        }
        let oldest = (0..RESTART_BUDGET).min_by_key(|&i| recent[i]).unwrap(); recent[oldest] = now.max(1);
        match self.start(index) {
            Ok(pid) => mind::println!("[INIT] {} RESTARTED PID={}", name, pid),
            Err(error) => mind::println!("[INIT] {} RESTART FAILED: {:?}", name, error),
        }
    }
}

// Lifecycle requests (idl/init.wit 1.1). Stopping uses the process control privilege init keeps after boot; init and
// the shell are never stopped.
impl Init {
    fn index(name: &str) -> Option<usize> { (0..UNITS).position(|u| unit_name(u).eq_ignore_ascii_case(name)) }

    // `run`: an explicit start is the operator's decision: it lifts a quarantine and resets the restart budget. A service
    // whose device was missing at boot has nothing to start (init no longer looks for devices).
    fn run(&mut self, index: usize) -> Result<u64> {
        if self.missing[index] && self.plans[index].is_none() { return Err(Error::NotFound); }
        // The Effector services run only in the development or the maintenance mode (750-EFF-0013).
        if MODE_SERVICES.contains(&unit_name(index)) && !(self.modes.development || self.modes.maintenance) {
            mind::println!("[INIT] {} NOT STARTED: NO MODE IS ON", unit_name(index));
            return Err(Error::Rights);
        }
        if !self.running(index) { self.quarantined[index] = false; self.restarts[index] = [0; RESTART_BUDGET]; self.cool[index] = (0, 0); if self.pids[index] != 0 {
            // Not `quiesce`'s own ERR_BUSY, which here says that the service runs (000-KRN-0482).
            self.quiesce(index).map_err(|_| Error::Other(ERR_IO))?;
        } }
        self.start(index)
    }

    // The services whose cool-down after a quarantine by the restart budget has passed, started again (801-KRN-0245); a
    // start that fails waits the next, longer cool-down. A service stopped on request, or quarantined for its DMA, is not.
    fn cooled(&mut self) {
        let now = mind::time::uptime_ms();
        for index in 1..UNITS {
            let (at, cool) = self.cool[index];
            if at == 0 || now < at { continue; }
            self.cool[index].0 = 0;
            if !self.quarantined[index] || self.running(index) || self.stopped[index] { continue; }
            (self.quarantined[index], self.restarts[index]) = (false, [0; RESTART_BUDGET]);
            match self.start(index) {
                Ok(pid) => mind::println!("[INIT] {} STARTED AGAIN PID={} AFTER {} S IN QUARANTINE", unit_name(index), pid, cool / 1000),
                Err(error) => {
                    self.quarantined[index] = true;
                    let next = (cool * 2).min(COOL_MAX_MS);
                    self.cool[index] = (now + next, next);
                    mind::println!("[INIT] {} NOT STARTED AGAIN AFTER ITS QUARANTINE: {:?}; TRIED AGAIN IN {} S", unit_name(index), error, next / 1000);
                }
            }
        }
    }

    fn start_service(&mut self, index: usize) -> core::result::Result<u64, idl_init::Error> {
        if index == 0 || self.running(index) { return Err(idl_init::Error::Running); }
        match self.run(index) {
            Ok(pid) => Ok(pid),
            Err(Error::NotFound) => Err(idl_init::Error::NoDevice),
            Err(Error::Rights) => Err(idl_init::Error::Denied),
            Err(error) => { mind::println!("[INIT] {} FAILED: {:?}", unit_name(index), error); Err(idl_init::Error::Failed) }
        }
    }

    // init and the shell are the last recovery boundary: no client stops them (MC-6.8).
    fn kept(index: usize) -> bool { index == 0 || unit_name(index) == "shell" }

    fn stop_service(&mut self, index: usize, reason: idl_init::StopReason) -> core::result::Result<(), idl_init::Error> {
        if Self::kept(index) { return Err(idl_init::Error::Denied); }
        if !self.running(index) { return Err(idl_init::Error::Stopped); }
        let pid = self.pids[index];
        // The shell's `reboot` stops it this way too. One that hangs, which may be why it is stopped, is not waited for long.
        if index == service_index("vfs_server") { self.settle_volumes(CALL_LIMIT_MS); }
        self.stopped[index] = true;
        // A service that asked is told why and may end on its own within the bound (750-KRN-0194).
        let ended = self.warn(index, reason) && self.ended_within(&[index]);
        if !ended && mind::control::kill(pid).is_err() { self.stopped[index] = false; return Err(idl_init::Error::Failed); }
        for _ in 0..200 { if !mind::process::alive(pid) { break; } mind::time::sleep(10); }
        // Its device stops DMA until the next start (MC-6.3).
        self.quiesce(index).map_err(|_| idl_init::Error::Failed)?;
        mind::println!("[INIT] STOPPED {} PID={}", unit_name(index), pid);
        Ok(())
    }

    // Answers the held `stop-notice` of a service that asked (750-KRN-0194); false when it asked for none.
    fn warn(&mut self, index: usize, reason: idl_init::StopReason) -> bool {
        let Some(call) = self.notices[index].take() else { return false };
        let word = match reason { idl_init::StopReason::Stop => "STOP", idl_init::StopReason::Restart => "RESTART", idl_init::StopReason::PowerOff => "POWER-OFF" };
        mind::println!("[INIT] STOP NOTICE TO {} (PID {}): {}", unit_name(index), self.pids[index], word);
        idl_init::reply_stop_notice(call, Ok(reason)).is_ok()
    }

    // Whether the warned services ended on their own within STOP_NOTICE_MS, each logged either way (750-KRN-0194).
    fn ended_within(&self, units: &[usize]) -> bool {
        let start = mind::time::uptime_ms();
        while units.iter().any(|&i| mind::process::alive(self.pids[i])) && mind::time::uptime_ms() - start < STOP_NOTICE_MS { mind::time::sleep(10); }
        let mut all = true;
        for &i in units {
            let ended = !mind::process::alive(self.pids[i]);
            all &= ended;
            mind::println!("[INIT] {} {}", unit_name(i), if ended { "ENDED WITHIN THE NOTICE" } else { "KILLED AFTER THE NOTICE" });
        }
        all
    }

    // A service started from an ELF in data/link/ in place of its boot image, until the next boot (800-KRN-0144). Only
    // link's developer client asks; the image is not verified against the manifest, and the log says so (MC-12.1).
    fn replace(&mut self, name: &str, path: &str, badge: u16, sender: u64) -> core::result::Result<(), idl_init::Error> {
        use idl_init::Error as E;
        if badge != mind::process::BADGE_DEVELOPER { return Err(refused(sender, badge, "REPLACE", format_args!("REPLACE {}", name), "MC-3.8")); }
        let index = Self::index(name).filter(|&i| i != 0).ok_or(E::NotFound)?;
        if self.nodes.jr510_meter.is_some() && matches!(unit_name(index), "battery" | "battery#1" | "spmi_pmic") {
            return Err(E::Denied);
        }
        if Self::kept(index) || matches!(unit_name(index), "vfs_server" | "logd" | "usb_serial" | "uart_serial" | "link") {
            mind::println!("[INIT] REPLACE REFUSED: {} CARRIES THE OPERATOR, THE LOG OR THE LINK", unit_name(index));
            return Err(E::Denied);
        }
        // The image leaves init's address space: init keeps a memory object it cannot write (Pages::detach).
        let image = match path.is_empty() {
            true => None,
            false => {
                let (pages, len) = self.link_image(path)?;
                let digest = mind::sha256::digest(&pages.as_slice()[..len]);
                Some((pages.detach().map_err(|_| E::Failed)?, len, digest))
            }
        };
        if self.running(index) { self.stop_service(index, idl_init::StopReason::Restart)?; }
        match &image {
            Some((_, _, digest)) => {
                let mut hex = [0u8; 64];
                for (i, b) in digest.iter().enumerate() { hex[2 * i] = b"0123456789abcdef"[(b >> 4) as usize]; hex[2 * i + 1] = b"0123456789abcdef"[(b & 15) as usize]; }
                mind::println!("[INIT] {} REPLACED FROM {}/{}: SHA-256 {}, NOT VERIFIED", unit_name(index), self.link_dir(), path, core::str::from_utf8(&hex).unwrap_or("?"));
            }
            None => mind::println!("[INIT] {} BACK TO ITS BOOT IMAGE", unit_name(index)),
        }
        if let Some((old, _)) = self.replaced[index].take() { let _ = ipc::drop_cap(old); }
        self.replaced[index] = image.map(|(object, len, _)| (object, len));
        self.start_service(index).map(drop)
    }

    // An ELF read whole from link's directory (data/link/, ram:link/ on a live boot), at <path>, a plain relative name,
    // through a client of the user's files that init drops at once.
    fn link_image(&mut self, path: &str) -> core::result::Result<(mind::mem::Pages, usize), idl_init::Error> {
        use idl_init::Error as E;
        if path.starts_with('/') || path.contains(':') || path.split('/').any(|part| part.is_empty() || part == "." || part == "..") { return Err(E::NotFound); }
        let keeper = self.keeper("vfs_server").map_err(|_| E::Failed)?;
        let client = ipc::mint_badged(keeper, CLIENT, mind::fs::BADGE_USER).map_err(|_| E::Failed)?;
        let files = Endpoint(client);
        let read = (|| -> core::result::Result<(mind::mem::Pages, usize), E> {
            let (volume, dir) = mind::fs::split(self.link_dir());
            let root = vfs::root(files, volume).ok().and_then(|r| r.ok()).ok_or(E::NotFound)?;
            let dir = vfs::open_dir(files, root, dir, false);
            let _ = vfs::close(files, root);
            let dir = dir.ok().and_then(|r| r.ok()).ok_or(E::NotFound)?;
            let file = vfs::open(files, dir, path, 0);
            let _ = vfs::close(files, dir);
            let file = file.ok().and_then(|r| r.ok()).ok_or(E::NotFound)?;
            let read = (|| {
                let size = vfs::stat(files, file).ok().and_then(|r| r.ok()).ok_or(E::NotFound)?.size as usize;
                if !(64..=REPLACE_MAX).contains(&size) { return Err(E::Failed); }
                let mut image = mind::mem::Pages::new(size).ok_or(E::Failed)?;
                let mut done = 0;
                while done < size {
                    let want = (size - done).min(mind::fs::CHUNK);
                    let got = vfs::read(files, file, done as u32, want as u32, &mut image.as_mut_slice()[done..done + want]).ok().and_then(|r| r.ok()).ok_or(E::Failed)?;
                    if got == 0 { return Err(E::Failed); }
                    done += got;
                }
                if &image.as_slice()[..4] != b"\x7fELF" { return Err(E::Failed); }
                Ok((image, size))
            })();
            let _ = vfs::close(files, file);
            read
        })();
        let _ = ipc::drop_cap(client);
        read
    }

    fn list(&self) -> [idl_init::Service; UNITS] {
        core::array::from_fn(|i| idl_init::Service {
            name: wire_text(unit_name(i)), pid: if i == 0 { INIT_PID } else if self.running(i) { self.pids[i] } else { 0 },
            starts: if i == 0 { 1 } else { self.starts[i] }, running: i == 0 || self.running(i), quarantined: self.quarantined[i], holds: wire_text(match unit_name(i) {
                "battery#1" => "battery and low-charge-only init",
                "battery" if self.nodes.jr510_meter.is_some() => "I2C6 and read-only PMIC 0x810",
                _ => HOLDS[unit_image(i).0],
            }),
            replaced: self.replaced[i].is_some(),
        })
    }

    // This boot's plan in the order tried (init first), for `boot-plan` (173-KRN-0035).
    #[inline(never)]
    fn boot_plan(&self) -> [idl_init::Planned; UNITS] {
        let mut order = [0usize; UNITS];
        for (i, o) in order.iter_mut().enumerate() { *o = i; }
        order.sort_unstable_by_key(|&i| if i == 0 { 0 } else if self.placed[i].place == 0 { u16::MAX } else { self.placed[i].place as u16 });
        core::array::from_fn(|n| {
            let i = order[n];
            let mut off = mind::util::FixedBuf::<32>::new();
            let _ = match self.placed[i].off {
                Off::No => Ok(()),
                Off::Disabled => core::fmt::Write::write_str(&mut off, "disabled"),
                Off::Needs(need) => core::fmt::Write::write_fmt(&mut off, format_args!("needs {}", unit_name(need))),
                Off::NoDevice => core::fmt::Write::write_str(&mut off, "no device"),
                Off::NoImage => core::fmt::Write::write_str(&mut off, "no image"),
                Off::Safe => core::fmt::Write::write_str(&mut off, "safe start"),
                Off::Mode => core::fmt::Write::write_str(&mut off, "mode"),
                Off::NoLink => core::fmt::Write::write_str(&mut off, "no link.conf"), // the line link.conf did not choose (init.wit)
                Off::Failed => core::fmt::Write::write_str(&mut off, "failed"),
                Off::Passphrase => core::fmt::Write::write_str(&mut off, "passphrase"),
            };
            let placed = self.placed[i];
            idl_init::Planned { name: wire_text(unit_name(i)), place: if i == 0 { 0 } else { placed.place }, enabled: !matches!(placed.off, Off::Disabled),
                                essential: !services::configurable(unit_name(i)), after: wire_text(placed.after.map_or("", unit_name)), off: wire_text(off.as_str()) }
        })
    }

    fn serve(&mut self, request: idl_init::Request, call: wire::Call, badge: u16, sender: u64) -> Result<()> {
        use idl_init::{Error as E, Request};
        if badge == mind::process::BADGE_LOW_CHARGE && !matches!(&request, Request::PowerOffLowCharge { .. }) {
            return wire::reject(wire::Reject::Invalid);
        }
        match request {
            Request::Run { name } => {
                let result = match Self::index(name.as_str()) {
                    None | Some(0) => Err(Error::NotFound),
                    Some(index) if !self.named(badge, sender, index, Action::Start) => Err(Error::Rights),
                    Some(index) => self.run(index),
                };
                idl_init::reply_run(call, result)
            }
            Request::List => idl_init::reply_list(call, Ok(&self.list()[..])),
            Request::Stop { name } => {
                let result = Self::index(name.as_str()).ok_or(E::NotFound).and_then(|i| {
                    if Self::kept(i) { return Err(refused(sender, badge, "STOP", format_args!("STOP {}", unit_name(i)), "MC-6.8")); }
                    if !self.named(badge, sender, i, Action::Stop) { return Err(E::Denied); }
                    self.stop_service(i, idl_init::StopReason::Stop)
                });
                idl_init::reply_stop(call, result)
            }
            Request::Restart { name } => {
                let result = Self::index(name.as_str()).ok_or(E::NotFound).and_then(|i| {
                    if Self::kept(i) { return Err(refused(sender, badge, "RESTART", format_args!("RESTART {}", unit_name(i)), "MC-6.8")); }
                    if !self.named(badge, sender, i, Action::Restart) { return Err(E::Denied); }
                    if self.running(i) { self.stop_service(i, idl_init::StopReason::Restart)?; }
                    self.start_service(i)
                });
                idl_init::reply_restart(call, result)
            }
            // The gateway's named client stops services only, by name (750-KRN-0121).
            Request::StopTask { pid } if matches!(badge, mind::process::BADGE_NAMED | mind::process::BADGE_NOTICE) => {
                idl_init::reply_stop_task(call, Err(refused(sender, badge, "STOP", format_args!("STOP PID {}", pid), "MC-3.4")))
            }
            Request::StopTask { pid } => {
                let service = pid == INIT_PID || (1..UNITS).any(|i| self.pids[i] == pid && self.running(i));
                // A service stops through `stop`, by init, which keeps its lifecycle and quiets its device (MC-6.8).
                let result = if service { Err(refused(sender, badge, "STOP", format_args!("STOP PID {}, A SERVICE", pid), "MC-6.8")) } else if !mind::process::alive(pid) { Err(E::NotFound) } else { mind::control::kill(pid).map_err(|_| E::NotFound) };
                idl_init::reply_stop_task(call, result)
            }
            // The gateway's named client restarts the machine only as the owner's policy allows (750-KRN-0154).
            Request::Reboot if badge == mind::process::BADGE_NAMED && !self.named_reboot(sender) => {
                idl_init::reply_reboot(call, Err(idl_init::Error::Denied))
            }
            // Otherwise only the updater's badged client and link's developer client may (351-KRN-0022, 800-KRN-0144).
            Request::Reboot if !matches!(badge, mind::process::BADGE_REBOOT | mind::process::BADGE_DEVELOPER | mind::process::BADGE_NAMED) => {
                idl_init::reply_reboot(call, Err(refused(sender, badge, "REBOOT", format_args!("RESTART THE MACHINE"), "MC-3.8")))
            }
            Request::Reboot => { idl_init::reply_reboot(call, Ok(()))?; self.reboot() }
            Request::PowerOff { force } => {
                let shell = self.pids[service_index("shell")];
                let phone = self.nodes.jr510.spmi.is_some() || self.nodes.jr510.dsi.is_some();
                match power::authorize(badge, sender, shell, mind::process::BADGE_MODE, phone, || self.prepare_phone_off(false)) {
                    Err(power::Refusal::Caller) => return idl_init::reply_power_off(call, Err(refused(sender, badge, "POWER OFF", format_args!("TURN OFF THE MACHINE"), "MC-3.8"))),
                    Err(power::Refusal::Prepare) => return idl_init::reply_power_off(call, Err(E::Failed)),
                    Ok(()) => {}
                }
                // A lost caller must not strand an approved shutdown.
                let _ = idl_init::reply_power_off(call, Ok(()));
                if force { self.write_volumes(); self.system_off(); }
                self.down(true)
            }
            Request::PowerOffLowCharge { sampled_ms } => {
                let policy = service_index("battery#1");
                if self.nodes.jr510_meter.is_none() || badge != mind::process::BADGE_LOW_CHARGE
                    || self.pids[policy] != sender || !self.running(policy) {
                    return idl_init::reply_power_off_low_charge(call, Err(E::Denied));
                }
                if self.low_off_attempted {
                    return idl_init::reply_power_off_low_charge(call, Err(E::Stopped));
                }
                if !self.still_critical(sampled_ms) || !self.prepare_phone_off(true) {
                    if self.low_off_attempted {
                        return idl_init::reply_power_off_low_charge(call, Err(E::Stopped));
                    }
                    return idl_init::reply_power_off_low_charge(call, Err(E::Failed));
                }
                let _ = idl_init::reply_power_off_low_charge(call, Ok(()));
                self.down(true)
            }
            // Answered at once: a trial that waits for the Effector server says so (801-KRN-0242).
            Request::Boot => idl_init::reply_boot(call, Ok(&self.boot)),
            Request::LastFault => idl_init::reply_last_fault(call, self.fault.as_ref().ok_or(idl_init::Error::NotFound)),
            Request::LastRun => idl_init::reply_last_run(call, self.unfinished.as_ref().ok_or(idl_init::Error::NotFound)),
            // Only the running agent's own client says how far it got (801-KRN-0242).
            Request::AgentStep { step, detail } => {
                // BADGE_NOTICE is the agent's alone, lent only to its own worker (750-KRN-0159), which may make the call.
                let agent = Self::index("effector").is_some_and(|i| self.running(i));
                if badge != mind::process::BADGE_NOTICE || !agent {
                    return idl_init::reply_agent_step(call, Err(refused(sender, badge, "AGENT-STEP", format_args!("SPEAK FOR THE EFFECTOR AGENT"), "MC-3.4")));
                }
                self.agent_said(step, detail.as_str());
                idl_init::reply_agent_step(call, Ok(()))
            }
            Request::Mode => idl_init::reply_mode(call, Ok(&self.modes)),
            Request::LinkConsole => idl_init::reply_link_console(call, Ok(self.link_console)),
            Request::BootPlan => idl_init::reply_boot_plan(call, Ok(&self.boot_plan()[..])),
            Request::Configuration => idl_init::reply_configuration(call, Ok(self.configuration)),
            // A running boot service asks to be told before it is stopped: the call is held until then (750-KRN-0194).
            Request::StopNotice => {
                // The Effector agent's call may come from its worker, which holds its BADGE_NOTICE copy (750-KRN-0248).
                let agent = (badge == mind::process::BADGE_NOTICE).then(|| Self::index("effector")).flatten().filter(|&i| self.running(i));
                let Some(index) = agent.or_else(|| (1..UNITS).find(|&i| self.pids[i] == sender && self.running(i))) else {
                    return idl_init::reply_stop_notice(call, Err(E::Denied));
                };
                let mut call = call;
                if call.defer().is_err() { return idl_init::reply_stop_notice(call, Err(E::Failed)); }
                if let Some(old) = self.notices[index].replace(call) { let _ = idl_init::reply_stop_notice(old, Err(E::Failed)); }
                Ok(())
            }
            Request::Replace { name, path } => { let result = self.replace(name.as_str(), path.as_str(), badge, sender); idl_init::reply_replace(call, result) }
            Request::SetMode { which, on, reason } => {
                let result = self.set_mode(which, on, reason.as_str(), badge, sender);
                idl_init::reply_set_mode(call, result)
            }
        }
    }

    // A mode or a permission turned on or off (750-KRN-0143, 751-KRN-0185): the shell's client may do either, the Mind's
    // only turn the maintenance mode on and remote-update off (MC-12.6). The file first, so that a restart keeps what the
    // services follow; one log line, the audit record (MC-10.2).
    fn set_mode(&mut self, which: idl_init::Mode, on: bool, reason: &str, badge: u16, sender: u64) -> core::result::Result<(), idl_init::Error> {
        use idl_init::Mode;
        let name = match which { Mode::Development => "DEVELOPMENT", Mode::Maintenance => "MAINTENANCE", Mode::RemoteUpdate => "REMOTE-UPDATE", Mode::LinkRemoteUpdate => "LINK-REMOTE-UPDATE" };
        let by = match badge {
            mind::process::BADGE_MODE => "operator",
            mind::process::BADGE_MIND if (on && which == Mode::Maintenance) || (!on && which == Mode::RemoteUpdate) => "mind",
            _ => {
                return Err(refused(sender, badge, "MODE CHANGE", format_args!("TURN {} {}", name, if on { "ON" } else { "OFF" }), "MC-12.6"));
            }
        };
        let mut modes = self.modes;
        match which {
            Mode::Development => modes.development = on,
            Mode::Maintenance => modes.maintenance = on,
            Mode::RemoteUpdate => modes.remote_update = on,
            Mode::LinkRemoteUpdate => modes.link_remote_update = on,
        }
        // Each permission counts only with what it needs; turning one on without it is refused, and the last mode turned
        // off takes remote-update with it, so that a mode turned on again does not bring it back unasked.
        let why = match which {
            Mode::RemoteUpdate if on && !(modes.development || modes.maintenance) => Some("NEITHER THE DEVELOPMENT NOR THE MAINTENANCE MODE IS ON"),
            Mode::LinkRemoteUpdate if on && !self.link_console => Some("THE LINK'S CONSOLE IS OFF"),
            _ => None,
        };
        if let Some(why) = why { mind::println!("[INIT] {} NOT TURNED ON: {}", name, why); return Err(idl_init::Error::Denied); }
        if modes.remote_update && !(modes.development || modes.maintenance) { modes.remote_update = false; mind::println!("[INIT] REMOTE-UPDATE OFF WITH THE LAST MODE"); }
        (modes.by, modes.reason) = (wire_text(by), wire_text(reason));
        self.write_modes(&modes).map_err(|_| idl_init::Error::Failed)?;
        self.modes = modes;
        mind::println!("[INIT] MODE {} {} BY {} (PID {}, BADGE {}): {}", name, if on { "ON" } else { "OFF" }, by, sender, badge, reason);
        self.warn_test_keys();
        self.follow_modes();
        Ok(())
    }

    // A release from the Effector server, allowed on a slot signed with the public test key: anyone can sign one, so
    // the log and the shell say so while remote-update counts (751-KRN-0185, 751-ASR-0013).
    fn warn_test_keys(&self) {
        if self.modes.remote_update && self.test_key { mind::println!("[INIT] REMOTE UPDATE ON WITH THE TEST KEYS: ANY RELEASE FROM THE SERVER IS ACCEPTED"); }
    }

    // A client of vfs_server with the user's rights for init's own file on the boot volume, dropped after use.
    fn user_files(&mut self) -> Result<usize> { let keeper = self.keeper("vfs_server")?; Ok(ipc::mint_badged(keeper, CLIENT, mind::fs::BADGE_USER)?) }

    // Whether link.conf, as the bootloader read it, has `word` (`uart`); none without the file.
    fn link_word(&self, word: &str) -> bool {
        let words = self.link.unwrap_or([0; LINK_WORDS_MAX]);
        let length = words.iter().position(|&b| b == 0).unwrap_or(words.len());
        core::str::from_utf8(&words[..length]).unwrap_or("").split_ascii_whitespace().any(|w| w == word)
    }

    // The owner's Effector policy (750-KRN-0121), read whole at each use, as the gateway reads it; None when it is absent,
    // too large, refused or cannot be read now, which allows nothing. One read whole and parsed is kept, and an absent or
    // unparsable file drops it (801-KRN-0251).
    fn effector_policy(&mut self) -> Option<Policy> { let read = self.read_effector_policy(); self.decided_by(read, false) }
    // The same for the gateway's lifecycle requests and its reboot (801-KRN-0251): when the file cannot be read now (the
    // boot disk gone, an I/O error, vfs_server not answering), the last one read whole and parsed decides, and the log says
    // so. So the owner's `reboot on` still restarts a machine whose disk was taken out, and nothing the owner removed
    // from a file that reads is allowed by an older copy.
    fn owner_policy(&mut self) -> Option<Policy> { let read = self.read_effector_policy(); self.decided_by(read, true) }
    fn decided_by(&mut self, read: Owner, kept: bool) -> Option<Policy> {
        match read {
            Owner::Policy(policy) => { self.owner_kept = Some((policy, mind::time::uptime_ms())); Some(policy) }
            Owner::None => { self.owner_kept = None; None }
            Owner::Unreadable if kept => {
                let (policy, at) = self.owner_kept?;
                mind::println!("[INIT] THE OWNER'S POLICY CANNOT BE READ NOW: THE ONE READ AT {} S DECIDES", at / 1000);
                Some(policy)
            }
            Owner::Unreadable => None,
        }
    }
    #[inline(never)]
    fn read_effector_policy(&mut self) -> Owner {
        let mut text = [0u8; mind::effector::policy::FILE_MAX + 1];
        let Ok(client) = self.user_files() else { return Owner::Unreadable };
        let files = Endpoint(client);
        let read = read_policy_file(files, &mut text);
        let _ = ipc::drop_cap(client);
        match read {
            Some(Some(length)) => Policy::parse(&text[..length]).map_or(Owner::None, Owner::Policy),
            Some(None) => Owner::None,
            None => Owner::Unreadable,
        }
    }

    // Whether the owner's file `path` is on the boot volume, through a user client of init's own (104000-KRN-0359).
    fn user_file(&mut self, path: &str) -> bool {
        let Ok(client) = self.user_files() else { return false };
        let files = Endpoint(client);
        let mut present = false;
        if let Ok(Ok(root)) = vfs::root(files, "") {
            if let Ok(Ok(file)) = vfs::open(files, root, path, 0) { present = true; let _ = vfs::close(files, file); }
            let _ = vfs::close(files, root);
        }
        let _ = ipc::drop_cap(client);
        present
    }
    // Whether the Effector agent runs with a server configured (801-KRN-0242): a mode on, the agent in this build and
    // the owner's data/effector/effector.conf on the disk, whatever this release makes of it.
    fn agent_configured(&mut self) -> bool {
        if !(self.modes.development || self.modes.maintenance) || Self::index("effector").is_none() { return false; }
        let Ok(client) = self.user_files() else { return false };
        let files = Endpoint(client);
        let mut present = false;
        if let Ok(Ok(root)) = vfs::root(files, "") {
            if let Ok(Ok(file)) = vfs::open(files, root, EFFECTOR_CONF, 0) { present = true; let _ = vfs::close(files, file); }
            let _ = vfs::close(files, root);
        }
        let _ = ipc::drop_cap(client);
        if !present { mind::println!("[INIT] NO {}: THE TRIAL DOES NOT WAIT FOR AN EFFECTOR SERVER", EFFECTOR_CONF); }
        present
    }

    // The Effector agent's word (init.wit 1.13 `agent-step`): logged when the step changes; `accepted` confirms a trial
    // that waits for it (801-KRN-0242).
    fn agent_said(&mut self, step: idl_init::AgentStep, detail: &str) {
        if self.trial.step != Some(step) || self.trial.detail.as_str() != detail {
            mind::println!("[INIT] THE EFFECTOR AGENT: {}{}{}", step_name(step), if detail.is_empty() { "" } else { ": " }, detail);
        }
        self.trial.step = Some(step);
        self.trial.detail = mind::util::FixedBuf::new();
        let _ = core::fmt::Write::write_str(&mut self.trial.detail, detail);
        if step == idl_init::AgentStep::Accepted && self.boot.deciding {
            (self.boot.deciding, self.boot.confirmed) = (false, true);
            mind::println!("[INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT {} S AFTER READY", (mind::time::uptime_ms() - self.trial.ready) / 1000);
        }
    }

    // A trial that waits for the Effector server (801-KRN-0242), looked at each tick: refused once the agent is
    // quarantined or the bound passed, and the machine restarted after a refusal; confirmed as before the wait if the
    // owner turned the modes off, which stops the agent.
    fn trial_due(&mut self) {
        let now = mind::time::uptime_ms();
        if self.trial.restart_at.is_some_and(|at| now >= at) {
            mind::println!("[INIT] THE REFUSED TRIAL: RESTARTING INTO THE SLOT BEFORE");
            self.reboot();
        }
        if !self.boot.deciding { return; }
        if !(self.modes.development || self.modes.maintenance) {
            (self.boot.deciding, self.boot.confirmed) = (false, true);
            return mind::println!("[INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR MODES WERE TURNED OFF; EVERY BOOT SERVICE STARTED, THE BOOT VOLUME MOUNTED");
        }
        let mut why = mind::util::FixedBuf::<96>::new();
        let agent = Self::index("effector");
        if agent.is_some_and(|i| self.quarantined[i]) {
            let _ = core::fmt::Write::write_str(&mut why, "THE EFFECTOR AGENT DID NOT KEEP RUNNING: QUARANTINED");
        } else if now - self.trial.ready >= TRIAL_CONNECT_MS {
            let _ = core::fmt::Write::write_fmt(&mut why, format_args!("NO HEARTBEAT ACCEPTED IN {} S: ", TRIAL_CONNECT_MS / 1000));
            match self.trial.step {
                None => { let _ = core::fmt::Write::write_str(&mut why, "THE AGENT SAID NOTHING"); }
                Some(step) => { let _ = core::fmt::Write::write_fmt(&mut why, format_args!("{} {}", step_name(step), self.trial.detail.as_str())); }
            }
        } else {
            return;
        }
        self.boot.deciding = false;
        self.boot.why = wire_text(why.as_str());
        self.trial.restart_at = Some(now + REFUSED_RESTART_MS);
        mind::println!("[INIT] TRIAL BOOT REFUSED: {}; THE MACHINE RESTARTS INTO THE SLOT BEFORE WITHIN {} S", why.as_str(), REFUSED_RESTART_MS / 1000);
    }

    // A start of a service of the safe start's list, marked in the run's mark before it runs and until it settles
    // (000-KRN-0217): a run cut meanwhile names it at the next boot.
    fn mark_start(&mut self, index: usize) {
        let Some(i) = listed(unit_name(index)).filter(|_| self.run_mark.is_some()) else { return };
        (self.settling[i], self.settled_said) = (Some(mind::time::uptime_ms()), false);
        if self.mark.starting & safe::bit(i) == 0 { self.mark.starting |= safe::bit(i); self.write_mark(); }
    }

    fn write_mark(&mut self) {
        let Some(f) = self.run_mark else { return };
        if mind::firmware::set_in(f, RUN_MARK_NAME, &RUN_MARK_GUID, mind::firmware::BOOT_VARIABLE, &self.mark.bytes()).is_err() {
            mind::println!("[INIT] THE RUN'S MARK NOT WRITTEN: A RUN CUT NOW MAY NAME THE WRONG SERVICES");
        }
    }

    // The list's starts that settled, taken out of the run's mark in one write (000-KRN-0217), and said once they all
    // have, the boot's own settled too (SETTLE_MS past READY), while the mark is kept.
    fn settle(&mut self) {
        let now = mind::time::uptime_ms();
        let mut settled = 0;
        for i in 0..SAFE_LEFT_OUT.len() {
            if self.settling[i].is_some_and(|at| safe::settled(at, self.ready, now)) { self.settling[i] = None; settled |= safe::bit(i); }
        }
        if self.mark.starting & settled != 0 { self.mark.starting &= !settled; self.write_mark(); }
        if self.run_mark.is_some() && !self.settled_said && self.mark.starting == 0 && safe::settled(0, self.ready, now) {
            self.settled_said = true;
            mind::println!("[INIT] EVERY START OF THE SAFE START'S LIST SETTLED: A RUN CUT NOW LEAVES NOTHING OUT");
        }
    }

    // What a safe start left out, started again from RETURN_MS past READY, one at a time and each once the start before
    // settled, the radios first and their station after each (000-KRN-0217): only a deliberate switch-off keeps the
    // network down (801 S5). What `svc start` started meanwhile, or what was not prepared, is passed over.
    fn return_next(&mut self) {
        let now = mind::time::uptime_ms();
        let unsettled = self.settling.iter().any(Option::is_some);
        let Some(i) = safe::next_return(self.returning, radio_bits(), unsettled, self.ready, now) else { return };
        self.returning &= !safe::bit(i);
        let (name, index) = (SAFE_LEFT_OUT[i], service_index(SAFE_LEFT_OUT[i]));
        if self.running(index) || !self.prepared(index) { return; }
        let past = (now - self.ready.unwrap_or(now)) / 1000;
        match self.start(index) {
            Ok(pid) => { self.placed[index].off = Off::No; mind::println!("[INIT] {} STARTED AGAIN BY ITSELF {} S PAST READY, AFTER THE SAFE START: PID={}", name, past, pid); }
            Err(error) => return mind::println!("[INIT] {} NOT STARTED AGAIN AFTER THE SAFE START: {:?}", name, error),
        }
        let station = service_index("wlan");
        if RADIOS.contains(&name) && matches!(self.placed[station].off, Off::Safe) && self.prepared(station) {
            match self.start(station) {
                Ok(pid) => { self.placed[station].off = Off::No; mind::println!("[INIT] wlan STARTED AGAIN BY ITSELF OVER {}: PID={}", name, pid); }
                Err(error) => mind::println!("[INIT] wlan NOT STARTED AGAIN OVER {}: {:?}", name, error),
            }
        }
    }

    // The run's mark cleared a minute after READY, once every start of the list settled and what a safe start left out
    // came back (000-KRN-0217); its privilege goes with it.
    fn mark_due(&mut self) {
        let (Some(f), Some(ready)) = (self.run_mark, self.ready) else { return };
        let past = mind::time::uptime_ms() - ready;
        if past < MARK_CLEAR_MS || self.returning != 0 || self.settling.iter().any(Option::is_some) { return; }
        let cleared = if mind::firmware::set_in(f, RUN_MARK_NAME, &RUN_MARK_GUID, 0, &[]).is_ok() { "CLEARED" } else { "COULD NOT BE CLEARED" };
        let _ = ipc::drop_cap(f);
        self.run_mark = None;
        if self.left_out == 0 { mind::println!("[INIT] A MINUTE PAST READY: THE RUN'S MARK {}", cleared); }
        else { mind::println!("[INIT] {} S PAST READY, WHAT THE SAFE START LEFT OUT BACK AND SETTLED: THE RUN'S MARK {}", past / 1000, cleared); }
    }

    // A client badged BADGE_NAMED (the Effector gateway's, 750-KRN-0121) may run, stop or restart only what the owner's
    // policy allows; init reads the policy itself, so the gateway's own check is never the only one (MC-3.4).
    fn named(&mut self, badge: u16, sender: u64, index: usize, action: Action) -> bool {
        // The Effector agent's client only waits for its stop notice (750-KRN-0194).
        if badge == mind::process::BADGE_NOTICE {
            let _ = refused(sender, badge, "LIFECYCLE CHANGE", format_args!("CHANGE {}", unit_name(index)), "MC-3.4");
            return false;
        }
        if badge != mind::process::BADGE_NAMED { return true; }
        let name = unit_name(index);
        let why = match if Self::kept(index) { None } else { self.owner_policy() } {
            _ if Self::kept(index) => Some("KEPT BY INIT"),
            None => Some("NO OWNER'S POLICY"),
            Some(policy) => match policy.decide(Ask::Service(name, action)) {
                Ok(()) => None,
                Err(Deny::Protected) => Some("NEVER THE GATEWAY'S"),
                Err(_) => Some("NOT IN THE OWNER'S POLICY"),
            },
        };
        if let Some(why) = why {
            let word = match action { Action::Start => "RUN", Action::Stop => "STOP", Action::Restart => "RESTART" };
            refused(sender, badge, word, format_args!("{} {}: {}", word, name, why), "MC-3.4");
        }
        why.is_none()
    }

    // The gateway's named client restarts the machine only when the owner's policy says `reboot on`, read at the request.
    fn named_reboot(&mut self, sender: u64) -> bool {
        let badge = mind::process::BADGE_NAMED;
        let why = match self.owner_policy() {
            None => Some("NO OWNER'S POLICY"),
            Some(policy) => policy.decide(Ask::Reboot).err().map(|_| "NOT IN THE OWNER'S POLICY"),
        };
        match why {
            Some(why) => { refused(sender, badge, "REBOOT", format_args!("RESTART THE MACHINE: {}", why), "MC-3.4"); false }
            None => { mind::println!("[INIT] REBOOT BY PID {} (BADGE {}): THE OWNER'S POLICY ALLOWS IT", sender, badge); true }
        }
    }

    // One boot service at boot: started, or prepared when data/services.txt (`off`) or a safe start leaves it off, or left
    // out with the reason; false when its start failed. Not inlined: boot's own frame stays small, as a start goes deep.
    #[inline(never)]
    fn boot_one(&mut self, info: &BootInfo, index: usize, left_out: u16, off: Option<Off>) -> bool {
        let name = unit_name(index);
        // When data/pause.txt asks (BootInfo.photo_pause_s, 211-KRN-0089), time for a photo of the kernel's lines
        // before the compositor takes the screen (211-PRT-0004).
        if name == "compositor" && info.photo_pause_s > 0 {
            mind::println!("[INIT] A PAUSE OF {} S FOR A PHOTO OF THE SCREEN BEFORE THE COMPOSITOR TAKES IT", info.photo_pause_s);
            mind::time::sleep(info.photo_pause_s.min(PHOTO_PAUSE_MAX_S) as usize * 1000);
        }
        // An image the bootloader did not find (a service of the other architecture) is not started.
        if info.image(unit_image(index).0).is_none_or(|image| image.len == 0) {
            self.missing[index] = true; self.placed[index].off = Off::NoImage;
            mind::println!("[INIT] {} NOT STARTED: NO IMAGE", name);
            return true;
        }
        // The Effector services wait for the modes, read once the boot volume is mounted (750-KRN-0143).
        if MODE_SERVICES.contains(&name) { self.placed[index].off = Off::Mode; return true; }
        // The link's line: the console UART through uart_serial with link.conf's `uart`, else a USB converter (100000-KRN-0221).
        if matches!(name, "usb_serial" | "uart_serial") && (name == "uart_serial") != self.link_word("uart") {
            self.missing[index] = true; self.placed[index].off = Off::NoLink;
            mind::println!("[INIT] {} NOT STARTED: {}", name, if name == "uart_serial" { "NO `uart` IN LINK.CONF" } else { "LINK.CONF SAYS `uart`" });
            return true;
        }
        // Left out by a safe start (000-KRN-0217), and the station whose radio is (000-KRN-0131), or by data/services.txt:
        // prepared, not started, so that `svc start` or the safe start's return starts it once the privilege is dropped.
        let listed = listed(name).is_some_and(|i| left_out & safe::bit(i) != 0);
        let station = name == "wlan" && left_out & radio_bits() != 0 && !RADIOS.iter().any(|&r| self.running(service_index(r)));
        let left = off.or((listed || station).then_some(Off::Safe))
            .or((KEYED.contains(&name) && self.key_waits()).then_some(Off::Passphrase));
        if let Some(why) = left {
            self.placed[index].off = why;
            match (self.prepare(index), why) {
                (Ok(()), Off::Safe) => mind::println!("[INIT] {} LEFT OUT BY THE SAFE START, PREPARED: `svc start {}` STARTS IT", name, name),
                (Ok(()), Off::Needs(need)) => mind::println!("[INIT] {} OFF: IT NEEDS {}, WHICH {} TURNS OFF; PREPARED: `svc start {}` STARTS IT", name, unit_name(need), services::FILE, name),
                (Ok(()), Off::Passphrase) => mind::println!("[INIT] {} WAITS FOR keystore'S PASSPHRASE: PREPARED, STARTED ONCE THE DEVICE KEY IS OPENED", name),
                (Ok(()), _) => mind::println!("[INIT] {} OFF BY {}: PREPARED, `svc start {}` STARTS IT", name, services::FILE, name),
                (Err(Error::NotFound), _) => {
                    self.missing[index] = true; self.stopped[index] = true; self.placed[index].off = Off::NoDevice;
                    mind::println!("[INIT] {} NOT STARTED: {}", name, self.waits_for.take().unwrap_or(not_found(name)));
                }
                (Err(error), Off::Safe) => { self.stopped[index] = true; mind::println!("[INIT] {} LEFT OUT BY THE SAFE START, NOT PREPARED: {:?}", name, error) }
                (Err(error), Off::Passphrase) => { self.stopped[index] = true; mind::println!("[INIT] {} WAITS FOR keystore'S PASSPHRASE, NOT PREPARED: {:?}", name, error) }
                (Err(error), _) => { self.stopped[index] = true; mind::println!("[INIT] {} OFF BY {}, NOT PREPARED: {:?}", name, services::FILE, error) }
            }
            return true;
        }
        match self.start(index) {
            // From now on init's own lines (and those printed so far) go to the system log too.
            Ok(_) if name == "logd" => {
                // The keeper may send: init needs no client of its own.
                if let Ok(keeper) = self.keeper("logd") { mind::log::use_endpoint(Endpoint(keeper)); }
                kernel_lines();
            }
            Ok(_) => {}
            Err(Error::NotFound) => {
                self.missing[index] = true; self.placed[index].off = Off::NoDevice;
                mind::println!("[INIT] {} NOT STARTED: {}", name, self.waits_for.take().unwrap_or(not_found(name)));
            }
            Err(error) => { self.placed[index].off = Off::Failed; mind::println!("[INIT] {} FAILED: {:?}", name, error); return false; }
        }
        true
    }

    // data/services.txt (173-KRN-0035), through a reader's client of init's own: its plan over the units in boot order
    // (`names`), each line refused logged with its number and why; no change when the file is absent. Its text in pages
    // of their own, off the stack.
    #[inline(never)]
    fn read_services(&mut self, names: &[&str; UNITS]) -> services::Plan<UNITS> {
        let Some(mut pages) = mind::mem::Pages::new(services::MAX + 1) else { mind::println!("[INIT] NO MEMORY TO READ {}", services::FILE); return services::Plan::none() };
        let text = &mut pages.as_mut_slice()[..services::MAX + 1];
        let mut length = None;
        if let Ok(client) = self.keeper("vfs_server").and_then(|keeper| ipc::mint_badged(keeper, CLIENT, mind::fs::BADGE_READER).map_err(Into::into)) {
            let files = Endpoint(client);
            if let Ok(Ok(root)) = vfs::root(files, "") {
                if let Ok(Ok(file)) = vfs::open(files, root, services::FILE, 0) {
                    let mut done = 0;
                    while done < text.len() {
                        let want = (text.len() - done).min(mind::fs::CHUNK);
                        match vfs::read(files, file, done as u32, want as u32, &mut text[done..done + want]) { Ok(Ok(got)) if got > 0 => done += got, _ => break }
                    }
                    length = Some(done);
                    let _ = vfs::close(files, file);
                }
                let _ = vfs::close(files, root);
            }
            let _ = ipc::drop_cap(client);
        }
        let Some(length) = length else { mind::println!("[INIT] NO {}: EVERY BOOT SERVICE STARTS", services::FILE); return services::Plan::none() };
        self.configuration = idl_init::Configuration::Read;
        let plan = services::parse(&text[..length], names, |line, why, text| match line {
            0 => mind::println!("[INIT] {}: {}", services::FILE, why),
            _ => mind::println!("[INIT] {} LINE {} REFUSED: {}: {}", services::FILE, line, why, text),
        });
        let (off, needs, after) = plan.counts();
        mind::println!("[INIT] {}: {} OFF, {} OFF AS THEY NEED ONE OF THEM, {} WAIT FOR ANOTHER", services::FILE, off, needs, after);
        plan
    }

    // The modes data/mode.conf names (750-KRN-0143): `development` and `maintenance`; other words are logged and left out.
    fn read_modes(&mut self) {
        let mut text = [0u8; 256];
        let mut length = 0;
        if let Ok(client) = self.user_files() {
            let files = Endpoint(client);
            if let Ok(Ok(root)) = vfs::root(files, "") {
                if let Ok(Ok(file)) = vfs::open(files, root, MODE_FILE, 0) {
                    length = vfs::read(files, file, 0, text.len() as u32, &mut text).ok().and_then(|r| r.ok()).unwrap_or(0);
                    let _ = vfs::close(files, file);
                }
                let _ = vfs::close(files, root);
            }
            let _ = ipc::drop_cap(client);
        }
        let mut modes = idl_init::ModeState { by: wire_text("disk"), ..Default::default() };
        for word in core::str::from_utf8(&text[..length]).unwrap_or("").lines().map(|l| l.split('#').next().unwrap_or("")).flat_map(str::split_whitespace) {
            match word {
                "development" => modes.development = true,
                "maintenance" => modes.maintenance = true,
                // The link's console (800-KRN-0155): the owner's word, whatever link.conf says (801-KRN-0247).
                "link-console" => self.link_console = true,
                // The owner's permissions (751-KRN-0185), each counted below only with what it needs.
                "remote-update" => modes.remote_update = true,
                "link-remote-update" => modes.link_remote_update = true,
                other => mind::println!("[INIT] {}: WORD LEFT OUT: {}", MODE_FILE, other),
            }
        }
        if modes.remote_update && !(modes.development || modes.maintenance) {
            modes.remote_update = false;
            mind::println!("[INIT] {}: WORD LEFT OUT: remote-update (NEITHER development NOR maintenance)", MODE_FILE);
        }
        if modes.link_remote_update && !self.link_console {
            modes.link_remote_update = false;
            mind::println!("[INIT] {}: WORD LEFT OUT: link-remote-update (NO LINK CONSOLE)", MODE_FILE);
        }
        self.modes = modes;
        let name = match (modes.development, modes.maintenance) { (true, true) => "DEVELOPMENT AND MAINTENANCE", (true, false) => "DEVELOPMENT", (false, true) => "MAINTENANCE", _ => "NORMAL" };
        let (name, console) = match (name, self.link_console) { ("NORMAL", true) => ("LINK CONSOLE", ""), (name, true) => (name, " AND LINK CONSOLE"), (name, false) => (name, "") };
        let permits = match (modes.remote_update, modes.link_remote_update) { (true, true) => "; REMOTE UPDATE AND ITS SWITCH OVER THE LINK", (true, false) => "; REMOTE UPDATE", (false, true) => "; REMOTE UPDATE'S SWITCH OVER THE LINK", _ => "" };
        mind::println!("[INIT] MODE: {}{}{} ({})", name, console, permits, if length > 0 { MODE_FILE } else { "NO data/mode.conf" });
        self.warn_test_keys();
    }

    // data/mode.conf rewritten whole: one word a line, and who changed it last.
    fn write_modes(&mut self, modes: &idl_init::ModeState) -> Result<()> {
        let mut text = mind::util::FixedBuf::<256>::new();
        let _ = core::fmt::Write::write_fmt(&mut text, format_args!("# the machine's modes, written by init (750-KRN-0143); last changed by {}\n", modes.by.as_str()));
        if modes.development { let _ = core::fmt::Write::write_str(&mut text, "development\n"); }
        if modes.maintenance { let _ = core::fmt::Write::write_str(&mut text, "maintenance\n"); }
        if self.link_console { let _ = core::fmt::Write::write_str(&mut text, "link-console\n"); }
        if modes.remote_update { let _ = core::fmt::Write::write_str(&mut text, "remote-update\n"); }
        if modes.link_remote_update { let _ = core::fmt::Write::write_str(&mut text, "link-remote-update\n"); }
        let client = self.user_files()?;
        let files = Endpoint(client);
        let written = (|| -> Result<()> {
            let root = vfs::root(files, "")?.map_err(|_| Error::NotFound)?;
            let file = vfs::open(files, root, MODE_FILE, mind::fs::MODE_CREATE | mind::fs::MODE_WRITE | mind::fs::MODE_TRUNCATE);
            let file = file.map(|r| r.map_err(|_| Error::Rights));
            let result = match file {
                Ok(Ok(file)) => {
                    let wrote = vfs::write(files, file, 0, text.as_bytes()).map(|r| r.is_ok()).unwrap_or(false) && vfs::flush(files, file).map(|r| r.is_ok()).unwrap_or(false);
                    let _ = vfs::close(files, file);
                    if wrote { Ok(()) } else { Err(Error::Rights) }
                }
                Ok(Err(error)) | Err(error) => Err(error),
            };
            let _ = vfs::close(files, root);
            result
        })();
        let _ = ipc::drop_cap(client);
        written
    }

    // The Effector services run while a mode is on and stop when none is (750-EFF-0013); a build without them logs that.
    fn follow_modes(&mut self) {
        let on = self.modes.development || self.modes.maintenance;
        let mut present = 0;
        // The gateway starts first and stops last: the session always has it.
        let order = if on { MODE_SERVICES } else { [MODE_SERVICES[1], MODE_SERVICES[0]] };
        for name in order {
            let Some(index) = Self::index(name) else { continue };
            present += 1;
            if on && !self.running(index) {
                match self.start_service(index) {
                    // A service a mode started is part of this boot's plan (173-KRN-0035), also one that ended at once.
                    Ok(_) => self.placed[index].off = Off::No,
                    Err(error) => mind::println!("[INIT] {} NOT STARTED FOR THE MODE: {:?}", name, error),
                }
            } else if !on && self.running(index) {
                let _ = self.stop_service(index, idl_init::StopReason::Stop);
            }
        }
        if on && present == 0 { mind::println!("[INIT] A MODE IS ON, BUT THIS BUILD HAS NO EFFECTOR SERVICES (750-KRN-0119)"); }
    }

    // On the POCO C40, the reboot reason "bootloader" before a restart, so that its bootloader opens fastboot, the phone's
    // way back without hands (100005-KRN-0361, 100005-MOB-0029): through spmi_pmic's client badged for that register and
    // that value alone, which init holds only here.
    fn reboot_reason(&mut self) {
        if !self.running(service_index("spmi_pmic")) { return; }
        let Ok(client) = self.keeper("spmi_pmic").and_then(|keeper| ipc::mint_badged(keeper, CLIENT, jr510_pmic::BADGE_REBOOT_REASON).map_err(Into::into)) else { return };
        let written = mind::idl::pmic::write(Endpoint(client), 0, jr510_pmic::REBOOT_REASON, jr510_pmic::REBOOT_BOOTLOADER);
        mind::println!("[INIT] THE PHONE'S REBOOT REASON SET TO BOOTLOADER (FASTBOOT NEXT): {:?}", written);
        let _ = ipc::drop_cap(client);
    }

    // A restart of the machine the updater asked for, or a power-off by the power button (000-KRN-0216): what the
    // volumes cache is written, the services stop in reverse start order (their devices quiesced), the volumes written
    // once more and closed to changes before vfs_server stops, then the reset or S5 through the restart privilege; the
    // kernel clears the run's mark there, so the next boot is no safe start.
    fn reboot(&mut self) -> ! { self.down(false) }

    fn still_critical(&mut self, requested: u64) -> bool {
        if !self.running(service_index("battery")) { return false; }
        let Ok(keeper) = self.keeper("battery") else { return false };
        let Ok(client) = ipc::mint_badged(keeper, CLIENT, 0) else { return false };
        let answer = wire::with_timeout(600, || mind::idl::battery::sample(Endpoint(client)));
        let _ = ipc::drop_cap(client);
        let Ok(Ok(s)) = answer else { return false };
        power::critical(mind::time::uptime_ms() as u64, requested, s.sampled_ms, s.percent, s.millivolts,
                        s.supply == mind::idl::battery::Supply::External)
    }

    fn prepare_phone_off(&mut self, automatic: bool) -> bool {
        if self.nodes.jr510.spmi.is_none() || !self.running(service_index("spmi_pmic")) { return false; }
        let Ok(client) = self.keeper("spmi_pmic").and_then(|keeper| ipc::mint_badged(keeper, CLIENT, jr510_pmic::BADGE_OFF).map_err(Into::into)) else { return false };
        if !power::begin_prepare(automatic, &mut self.low_off_attempted) {
            let _ = ipc::drop_cap(client);
            return false;
        }
        let prepared = wire::with_timeout(6000, || mind::idl::pmic::prepare_off(Endpoint(client)));
        let _ = ipc::drop_cap(client);
        mind::println!("[INIT] JR510 PREPARE OFF: {:?}", prepared);
        if prepared.is_err() {
            mind::println!("[INIT] NO PMIC REPLY: THE ACTION MAY HAVE CHANGED, NO AUTOMATIC RETRY OR RESTART");
        }
        matches!(prepared, Ok(Ok(())))
    }

    fn system_off(&self) -> ! {
        let refused = mind::control::power_off();
        mind::println!("[INIT] SYSTEM_OFF RETURNED {:?}, HALTING", refused);
        mind::control::halt()
    }

    // Settle cached volumes and save the system log.
    fn write_volumes(&mut self) {
        let Ok(client) = self.keeper("vfs_server").and_then(|keeper| ipc::mint_badged(keeper, CLIENT, 0).map_err(Into::into)) else { return };
        // A flush to a slow stick may take long: the mount's limit, not a call's.
        wire::with_timeout(MOUNT_LIMIT_MS, || for volume in ["", "ram", "log"] {
            if let Ok(Ok(handle)) = vfs::root(Endpoint(client), volume) { let _ = vfs::flush(Endpoint(client), handle); let _ = vfs::close(Endpoint(client), handle); }
        });
        let _ = ipc::drop_cap(client);
    }

    // The volumes for the last time, before vfs_server stops: written, the log's last lines among them, and closed to
    // changes, so nobody still writing leaves one half changed (100005-KRN-0459).
    fn settle_volumes(&mut self, limit_ms: u32) {
        let settled = self.keeper("vfs_server").and_then(|keeper| ipc::mint_badged(keeper, CLIENT, 0).map_err(Into::into)).map(|client| {
            let settled = wire::with_timeout(limit_ms, || vfs::settle(Endpoint(client)));
            let _ = ipc::drop_cap(client);
            settled
        });
        if !matches!(settled, Ok(Ok(Ok(())))) { mind::println!("[INIT] THE VOLUMES NOT ALL WRITTEN BEFORE vfs_server STOPS: {:?}", settled); }
    }

    fn down(&mut self, off: bool) -> ! {
        mind::println!("[INIT] {} THE MACHINE: THE VOLUMES WRITTEN, THE SERVICES STOPPED", if off { "TURNING OFF" } else { "RESTARTING" });
        if !off { self.reboot_reason(); }
        // The services that asked are told together and waited for once, before anything stops (750-KRN-0194).
        let (mut told, mut told_count) = ([0usize; UNITS], 0);
        for index in 1..UNITS {
            let reason = if off { idl_init::StopReason::PowerOff } else { idl_init::StopReason::Restart };
            if self.running(index) && self.warn(index, reason) { self.stopped[index] = true; told[told_count] = index; told_count += 1; }
        }
        if told_count > 0 { let _ = self.ended_within(&told[..told_count]); }
        self.write_volumes();
        let (mut order, mut count) = ([0usize; UNITS], 0);
        for index in boot_order() { order[count] = index; count += 1; }
        for &index in order[..count].iter().rev() {
            // One that ended within its notice is quiesced all the same.
            if !self.running(index) && !told[..told_count].contains(&index) { continue; }
            let pid = self.pids[index];
            if index == service_index("vfs_server") && self.running(index) { self.settle_volumes(MOUNT_LIMIT_MS); }
            self.stopped[index] = true;
            if self.running(index) { let _ = mind::control::kill(pid); }
            for _ in 0..200 { if !mind::process::alive(pid) { break; } mind::time::sleep(10); }
            if self.quiesce(index).is_ok() { mind::println!("[INIT] STOPPED {} PID={}", unit_name(index), pid); }
        }
        if off {
            if self.nodes.jr510.spmi.is_some() || self.nodes.jr510.dsi.is_some() { self.system_off(); }
            let refused = mind::control::power_off();
            mind::println!("[INIT] THE MACHINE DID NOT TURN OFF ({:?}): RESTARTING IT", refused);
        }
        let _ = mind::control::reboot();
        loop { mind::time::sleep(1000); }
    }
}

// The kernel's own lines (its ring, at the end of the platform report) into the system log, not the screen, which shows
// them already: a reader of the log, the link to another machine above all, sees the boot from its first line.
fn kernel_lines() {
    let Ok(slot) = platform::cap(PLATFORM_REPORT, 0, 0) else { return };
    if let Ok(map) = mind::mem::Mapping::new(slot) {
        let bytes = map.as_slice();
        let bytes = &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())];
        let text = core::str::from_utf8(bytes).unwrap_or("");
        let lines = text.find("\nKernel lines").and_then(|at| text[at + 1..].find('\n').map(|end| &text[at + 1 + end + 1..])).unwrap_or("");
        let mut count = 0;
        for line in lines.lines().map(str::trim_end).filter(|l| !l.is_empty()) { let _ = mind::log::write(mind::log::INFO, line); count += 1; }
        mind::println!("[INIT] {} KERNEL LINES COPIED INTO THE SYSTEM LOG", count);
    }
    let _ = ipc::drop_cap(slot);
}

fn wire_text<const N: usize>(text: &str) -> mind::idl::codec::Text<N> {
    let mut end = text.len().min(N);
    while !text.is_char_boundary(end) { end -= 1; }
    mind::idl::codec::Text::new(&text[..end]).unwrap_or_default()
}

// A client's request refused: one log line that names the caller and the clause it enforces (850-KRN-0146).
fn refused(sender: u64, badge: u16, what: &str, action: core::fmt::Arguments, clause: &str) -> idl_init::Error {
    mind::println!("[INIT] {} REFUSED: PID {} (BADGE {}) MAY NOT {} ({})", what, sender, badge, action, clause);
    idl_init::Error::Denied
}

// The Effector agent's step as init.wit names it (801-KRN-0242).
fn step_name(step: idl_init::AgentStep) -> &'static str {
    match step {
        idl_init::AgentStep::Started => "started",
        idl_init::AgentStep::NoNetwork => "no-network",
        idl_init::AgentStep::NoTls => "no-tls",
        idl_init::AgentStep::Refused => "refused",
        idl_init::AgentStep::Accepted => "accepted",
    }
}

// Why a service whose plan found nothing to drive is not started: its device, or for timed its time servers.
// What reading data/effector/policy gave (801-KRN-0251): a policy, no policy (absent or unparsable), or no answer now.
enum Owner { Policy(Policy), None, Unreadable }

// The policy file read whole into `text` through `files`: Some(Some(length)), Some(None) when it is absent, None when the
// volume, the file or a read fails otherwise (801-KRN-0251).
fn read_policy_file(files: Endpoint, text: &mut [u8]) -> Option<Option<usize>> {
    let root = match vfs::root(files, "") { Ok(Ok(root)) => root, _ => return None };
    let opened = vfs::open(files, root, mind::effector::POLICY_FILE, 0);
    let _ = vfs::close(files, root);
    let file = match opened { Ok(Ok(file)) => file, Ok(Err(vfs::Error::NotFound)) => return Some(None), _ => return None };
    let mut length = 0;
    let mut failed = false;
    while length < text.len() {
        match vfs::read(files, file, length as u32, (text.len() - length) as u32, &mut text[length..]) {
            Ok(Ok(0)) => break,
            Ok(Ok(n)) => length += n,
            _ => { failed = true; break; }
        }
    }
    let _ = vfs::close(files, file);
    (!failed).then_some(Some(length))
}

fn not_found(name: &str) -> &'static str {
    match name { "timed" => "THE POLICY GIVES IT NO TIME SERVER", "httpd" | "sshd" | "msgd" => "THE POLICY GIVES IT NO LISTENING GRANT", "compositor" => "NO SCREEN",
                 "unred" => "NO LINE OF THE POLICY NAMES IT", "i2c_hid" => "NO GDIX1002 ON AN I2C BUS IN THE ACPI TABLES",
                 "aic8800" => "NO SDC1 RADIO, OR ITS RAILS NOT READ ON AT 1.8 V (205-KRN-0389)",
                 "ramdisk#2" => "NO BOOT VOLUME IN MEMORY: NOT A LIVE BOOT", _ => "NO DEVICE" }
}

fn service_index(name: &str) -> usize { (0..UNITS).find(|&u| unit_name(u) == name).unwrap_or(0) }

// The directories a service gets confined clients of at each start (750-KRN-0120): its slot, the badge init asks with,
// the directory, whether it may write there and whether init makes it if it is missing.
fn scopes_of(name: &str) -> &'static [(usize, u16, &'static str, bool, bool)] {
    match name {
        "link" => &[(SLOT_VFS, mind::fs::BADGE_USER, LINK_DIR, true, true)],
        // The machine's name alone (000-KRN-0180), never made: a boot writes nothing, and written images hold the
        // directory (scripts/make_usb_image.py), so a name set later is read without a restart.
        "sysmon" => &[(SLOT_VFS, mind::fs::BADGE_USER, mind::hostname::DIR, false, false)],
        // The same directory for DHCP's option 12 (000-NET-0050), in SLOT_FILE: netstack's slot 3 is its second card.
        "netstack" => &[(SLOT_FILE, mind::fs::BADGE_USER, mind::hostname::DIR, false, false)],
        "effector" => &[(SLOT_FILE, mind::fs::BADGE_USER, mind::effector::OWNER_DIR, false, true)],
        // The models nnd reads, and nothing else of the volumes (262-KRN-0178): each scope's root is its directory. Neither
        // is made: a boot writes nothing to the boot volume for nnd, whose scope waits for the owner's data/models/.
        "nnd" => &[(SLOT_VFS, mind::fs::BADGE_USER, NN_MODELS_DIR, false, false), (NND_MODELS, mind::fs::BADGE_USER, "models:", false, false)],
        // The AIC8800D80's firmware, read only and never made (205-KRN-0388): the files the bench put on the disk.
        "aic8800" => &[(SLOT_VFS, mind::fs::BADGE_USER, AIC8800_FIRMWARE_DIR, false, false)],
        // The neural voice (252-KRN-0230): the model disk read-only, in SLOT_FILE, whose root holds MANIFEST.json, which each
        // model file is checked against (MC-4.2). Without the disk none, and tts speaks with the formant voice.
        "tts" => &[(SLOT_FILE, mind::fs::BADGE_USER, "models:", false, false)],
        // The releases httpd serves (110-NET-0070), read-only and never made: a boot writes nothing for it.
        "httpd" => &[(SLOT_VFS, mind::fs::BADGE_USER, "data/releases", false, false)],
        // The proxy's configuration (104000-KRN-0359), read-only and never made: it reads the file again every 2 s.
        "unred" => &[(SLOT_VFS, mind::fs::BADGE_USER, "data/unred", false, false)],
        // The micro-messenger server (950-KRN-0425): data/msgd/ read-only and never made in SLOT_VFS, and its private
        // state directory system/own/msgd (ram:system/own/msgd on a live boot, 205-KRN-0353) made at start in SLOT_OWN.
        "msgd" => &[(SLOT_VFS, mind::fs::BADGE_USER, "data/msgd", false, false), (SLOT_OWN, mind::fs::BADGE_OWNERS, MSGD_STATE_DIR, true, true)],
        // The SSH server's files and its keys (112-NET-0072): data/, writable; sshd itself keeps SFTP off data/ssh/.
        "sshd" => &[(SLOT_VFS, mind::fs::BADGE_USER, "data", true, false)],
        // Bluetooth's devices and link keys (700-KRN-0280, for 700-BLT-0006): data/bluetooth/ alone, writable, made at start.
        "bt_hci" => &[(SLOT_FILE, mind::fs::BADGE_USER, "data/bluetooth", true, true), (SLOT_INPUT_SETTINGS, mind::fs::BADGE_USER, INPUT_DIR, false, true)],
        // The input devices' settings (700-KRN-0300, for 700-BLT-0014): read-only, made at start; the user's tools write them.
        "usb_hid" | "sunxi_ir" => &[(SLOT_INPUT_SETTINGS, mind::fs::BADGE_USER, INPUT_DIR, false, true)],
        // The touch panel's firmware alone, read-only, never made (100005-KRN-0361): SLOT_VFS is SLOT_DEV1, its GPIO page.
        "nvt_ts" => &[(SLOT_FILE, mind::fs::BADGE_USER, "data/firmware/novatek", false, false)],
        _ => &[],
    }
}

// A service's private directory in `system/` (on RAM for Live) and the badge that alone opens it (351-NET-0005): its
// SLOT_VFS client carries the badge; init makes the directory before each start, as the service does not.
fn private_dir_of(name: &str, live: bool) -> Option<(u16, &'static str)> {
    match name {
        "effector" => Some((mind::fs::BADGE_EFFECTOR, if live { "ram:system/effector" } else { mind::effector::SESSION_DIR })),
        "effector_gw" => Some((mind::fs::BADGE_EFFECTOR_GW, if live { "ram:system/effector_gw" } else { mind::effector::GATEWAY_DIR })),
        _ => None,
    }
}

// Boot order is the BOOT_SERVICES order (logd first, drivers before vfs_server, loader before the shell) but for
// A disk's partition table, as init found it (307-KRN-0177).
fn log_table(name: &str, table: &partition::Table) {
    let scheme = match table.scheme { Scheme::None => "NO PARTITION TABLE", Scheme::Mbr => "MBR", Scheme::Gpt => "GPT" };
    mind::println!("[INIT] {}: {}, {} PARTITIONS{}{}", name, scheme, table.partitions().count() + table.left_out, if table.problem.is_some() { "; " } else { "" }, table.problem.unwrap_or(""));
    for part in table.partitions() {
        let (mut id, mut kind) = ([0u8; partition::ID_TEXT], [0u8; partition::ID_TEXT]);
        let id_len = partition::id_text(&part.id, &mut id);
        let kind_len = match part.kind {
            Kind::Mbr(byte) => { kind[..2].copy_from_slice(&[b"0123456789ABCDEF"[(byte >> 4) as usize], b"0123456789ABCDEF"[(byte & 15) as usize]]); 2 }
            Kind::Gpt(guid) => partition::guid_text(&guid, &mut kind),
        };
        let (id, kind) = (&id[..id_len], &kind[..kind_len]);
        let text = |bytes| core::str::from_utf8(bytes).unwrap_or("?");
        mind::println!("[INIT] {} PARTITION {}: TYPE {}, {} SECTORS FROM {}, PARTUUID {}{}{}", name, part.number, text(kind), part.count, part.first, text(id), if part.label().is_empty() { "" } else { ", " }, part.label());
    }
}

// services::MOVED (blockstore after keystore, sunxi_mmc after nvme, aic8800 after sunxi_i2c#1); further instances of an
// image follow its first one. Positions over BOOT_SERVICES then SERVICE_INSTANCES are init's unit indices.
fn boot_order() -> impl Iterator<Item = usize> {
    services::Order::<UNITS>::of(&BOOT_SERVICES, &SERVICE_INSTANCES).units()
}


// What a safe start may leave out (000-KRN-0076): the drivers and gateways of radios, cameras and sound, which a frozen
// run was most likely in; only those a run of this slot was starting when it ended (000-KRN-0217). Their plans are
// prepared and their devices stopped, so `svc start` starts them (000-KRN-0131), and so do they by themselves later.
// Each entry's place is its bit in the run's mark: a change of the order or of an entry is a new safe::VERSION.
const SAFE_LEFT_OUT: [&str; 10] = ["bcm_wifi", "bcm_fmac", "rtw89_wifi", "rtw88_wifi", "aic8800", "video_gw", "audio_gw", "tts", "bt_hci", "display"];
// Every entry has a bit, and init's lines that name them all fit logd's 200-byte record: 107 bytes at most stand before
// the names.
const _: () = {
    let (mut names, mut i) = (0, 0);
    while i < SAFE_LEFT_OUT.len() { names += SAFE_LEFT_OUT[i].len() + if i == 0 { 0 } else { 2 }; i += 1; }
    assert!(SAFE_LEFT_OUT.len() <= safe::LIST_MAX && names <= 200 - 107);
};
// The run's mark is cleared this long after READY: a run that got that far ended well enough.
const MARK_CLEAR_MS: usize = 60_000;

// The power button's PM1 event blocks (000-KRN-0216): their status and enable registers, through ports the kernel lent.
struct Button { blocks: [Option<(mind::dev::Ports, u16, u16)>; 2], irq: mind::dev::Irq }

impl Button {
    // An SCI: whether it was the power button. Every status bit set is cleared (written 1), then the line acknowledged.
    fn pressed(&self) -> bool {
        let mut pressed = false;
        for (ports, status, _) in self.blocks.iter().flatten() {
            let found = ports.in16(*status);
            pressed |= found & mind::fadt::PWRBTN != 0;
            if found != 0 { ports.out16(*status, found); }
        }
        let _ = self.irq.ack();
        pressed
    }
}

// The power button as a fixed feature (x86): the kernel lends the PM1 event blocks once the chipset is in ACPI mode with
// every GPE off; the SCI is bound to init's endpoint, PWRBTN_EN set. None, with the reason logged, where it cannot be.
fn power_button() -> Option<Button> {
    let why = |reason: &str| { mind::println!("[INIT] THE POWER BUTTON IS NOT READ: {}", reason); None };
    let Some(fixed) = hardware::fadt() else { return why("NO FADT") };
    if fixed.hardware_reduced() { return why("A HARDWARE-REDUCED PLATFORM (ITS BUTTON IS AN ACPI DEVICE, WHICH NEEDS AML)"); }
    if !fixed.fixed_power_button() { return why("THE BUTTON IS A CONTROL METHOD DEVICE (\\_SB.PWRB, WHICH NEEDS AML)"); }
    let Some(first) = fixed.pm1a_evt else { return why("NO PM1 EVENT BLOCK IN I/O SPACE") };
    if fixed.sci == 0 || fixed.sci > 15 { return why("ITS SCI IS NOT AN ISA LINE"); }
    let lend = |block: mind::fadt::Block| -> Option<(mind::dev::Ports, u16, u16)> {
        let slot = platform::cap(PLATFORM_PORTS, block.port as usize, block.len as usize).ok()?;
        let (status, enable) = mind::fadt::Fixed::status_enable(block);
        Some((mind::dev::Ports(slot), status, enable))
    };
    let Some(a) = lend(first) else { return why("THE KERNEL DID NOT LEND THE PM1 EVENTS (ACPI MODE NOT REACHED)") };
    let b = fixed.pm1b_evt.and_then(lend);
    let Ok(line) = platform::cap(PLATFORM_IRQ, fixed.sci as usize, 0) else { return why("THE SCI'S LINE WAS NOT GIVEN") };
    let irq = mind::dev::Irq(line);
    if irq.bind(Endpoint::SERVICE).is_err() { return why("THE SCI COULD NOT BE BOUND"); }
    // A press before now is not one to act on: its status is cleared, then the button enabled.
    for (ports, status, enable) in [Some(&a), b.as_ref()].into_iter().flatten() {
        ports.out16(*status, mind::fadt::PWRBTN);
        ports.out16(*enable, ports.in16(*enable) | mind::fadt::PWRBTN);
    }
    mind::println!("[INIT] THE POWER BUTTON SHUTS THE MACHINE DOWN (SCI {}, PM1 EVENTS AT {:#X})", fixed.sci, first.port);
    Some(Button { blocks: [Some(a), b], irq })
}

// The mark of an unfinished run (RUN_MARK_NAME): whether the last run left it, and whether this one set it.
// The mark the last run left, if any (000-KRN-0217): none when it ended as asked.
fn last_mark(firmware: usize) -> Option<safe::Read> {
    let mut bytes = [0u8; 8];
    let (_, length) = mind::firmware::get_in(firmware, RUN_MARK_NAME, &RUN_MARK_GUID, &mut bytes).ok()?;
    Some(safe::Mark::read(&bytes[..length.min(bytes.len())]))
}

// The kernel's record of the last run it stopped on a fault (801-KRN-0265): deleted once read, so that a later boot
// names only a newer one, and answered as `last-fault`.
fn take_fault(firmware: usize) -> Option<idl_init::Fault> {
    let mut bytes = [0u8; 3 + FAULT_RECORD_TEXT];
    let (_, length) = mind::firmware::get_in(firmware, FAULT_RECORD_NAME, &RUN_MARK_GUID, &mut bytes).ok()?;
    let deleted = if mind::firmware::set_in(firmware, FAULT_RECORD_NAME, &RUN_MARK_GUID, 0, &[]).is_ok() { "DELETED" } else { "NOT DELETED: THE NEXT BOOT NAMES IT AGAIN" };
    let bytes = &bytes[..length.min(bytes.len())];
    if bytes.len() < 3 || bytes[0] != FAULT_RECORD_VERSION {
        mind::println!("[INIT] THE KERNEL'S FAULT RECORD IS OF VERSION {}, NOT {}: {}", bytes.first().copied().unwrap_or(0), FAULT_RECORD_VERSION, deleted);
        return None;
    }
    use idl_init::FaultKind::*;
    let (kind, how) = match bytes[2] { FAULT_PANIC => (Panic, "THE KERNEL'S PANIC"), FAULT_EXCEPTION => (Exception, "AN EXCEPTION IN THE KERNEL"), FAULT_INIT_EXITED => (InitExited, "INIT'S EXIT"),
                                       FAULT_UNEXPECTED => (Unexpected, "AN INTERRUPT WITH NO HANDLER"), FAULT_DEADLINE => (Deadline, "ITS TRIAL'S DEADLINE"), _ => (Unknown, "A FAULT OF A KIND NOT NAMED") };
    let line = core::str::from_utf8(&bytes[3..]).unwrap_or_else(|e| core::str::from_utf8(&bytes[3..3 + e.valid_up_to()]).unwrap_or(""));
    mind::println!("[INIT] THE LAST RUN, OF {}, ENDED IN {}; THE KERNEL'S RECORD {}: {}", slot_name(bytes[1] as u32), how, deleted, line);
    Some(idl_init::Fault { slot: bytes[1], kind, line: wire_text(line) })
}

// A service's place in the safe start's list.
fn listed(name: &str) -> Option<usize> { SAFE_LEFT_OUT.iter().position(|&n| n == name) }

// The list's radios: after a safe start they come back first, and their station with them (801 S5).
fn radio_bits() -> u16 { (0..SAFE_LEFT_OUT.len()).filter(|&i| RADIOS.contains(&SAFE_LEFT_OUT[i])).fold(0, |bits, i| bits | safe::bit(i)) }

// The names of the list's services whose bits `mask` holds, in the list's order.
fn names_of(mask: u16) -> mind::util::FixedBuf<128> {
    let mut names = mind::util::FixedBuf::<128>::new();
    for (n, name) in (0..SAFE_LEFT_OUT.len()).filter(|&i| mask & safe::bit(i) != 0).map(|i| SAFE_LEFT_OUT[i]).enumerate() {
        let _ = core::fmt::Write::write_fmt(&mut names, format_args!("{}{}", if n == 0 { "" } else { ", " }, name));
    }
    names
}

fn slot_name(slot: u32) -> &'static str { match slot { BOOT_SLOT_A => "SLOT A", BOOT_SLOT_B => "SLOT B", _ => "THE VOLUME'S ROOT" } }

// The boot services in boot order (173-KRN-0035): whether every one with its hardware started, those data/services.txt
// leaves off aside (351-KRN-0014), and whether the boot volume was found mounted (None if the file was not looked for,
// as when `asked`, a safe start asked at the bootloader, 173-KRN-0036).
// Not inlined: its frame is gone before the modes start the Effector services, whose start goes deep.
#[inline(never)]
fn boot_services(init: &mut Init, info: &BootInfo, left_out: u16, asked: bool) -> (bool, Option<bool>) {
    let mut healthy = true;
    // The units in boot order (init first) and data/services.txt's plan over them, read at the first service it may
    // change, once the boot volume is mounted (173-KRN-0035).
    let (mut names, mut units) = (["init"; UNITS], [0usize; UNITS]);
    let order = services::Order::<UNITS>::of(&BOOT_SERVICES, &SERVICE_INSTANCES);
    let end = UNITS.min(order.placed() + 1);
    if order.placed() != UNITS - 1 { mind::println!("[INIT] THE START ORDER HOLDS {} UNITS, NOT {}: A UNIT WILL NOT START, OR STARTS TWICE", order.placed(), UNITS - 1); }
    for (p, unit) in core::iter::once(0).chain(order.units()).take(UNITS).enumerate() { names[p] = unit_name(unit); units[p] = unit; }
    let (mut plan, mut mounted) = (None, None);
    let (mut tried, mut waiting, mut place, mut next) = ([false; UNITS], [false; UNITS], 0u8, 1);
    tried[0] = true;
    loop {
        let ready = |p: usize, plan: &Option<services::Plan<UNITS>>, tried: &[bool; UNITS]| plan.as_ref().is_none_or(|plan| plan.ready(&names, p, tried));
        // One that waited and may start now, else the next in order, else one still waiting (never: the plan has no cycle).
        let (p, in_order) = if let Some(q) = (1..UNITS).find(|&q| waiting[q] && ready(q, &plan, &tried)) { (q, false) }
                            else if next < end { next += 1; (next - 1, true) }
                            else if let Some(q) = (1..UNITS).find(|&q| waiting[q]) { (q, false) }
                            else { break };
        waiting[p] = false;
        if plan.is_none() && services::configurable(names[p]) && asked {
            init.configuration = idl_init::Configuration::Ignored;
            mind::println!("[INIT] SAFE START ASKED AT THE BOOTLOADER: THE SERVICE CONFIGURATION IS IGNORED ({} NOT READ)", services::FILE);
            plan = Some(services::Plan::none());
        }
        if plan.is_none() && services::configurable(names[p]) {
            let found = wire::with_timeout(MOUNT_LIMIT_MS, || init.boot_volume_mounted());
            mounted = Some(found);
            if !found { init.configuration = idl_init::Configuration::Unreadable; }
            plan = Some(if found { init.read_services(&names) } else { mind::println!("[INIT] NO BOOT VOLUME: {} NOT READ", services::FILE); services::Plan::none() });
        }
        if let Some(first) = plan.as_ref().filter(|_| in_order).and_then(|plan| plan.waits_for(&names, p, &tried)) {
            mind::println!("[INIT] {} WAITS FOR {} ({})", names[p], names[first], services::FILE);
            waiting[p] = true;
            continue;
        }
        let index = units[p];
        place += 1;
        init.placed[index].place = place;
        init.placed[index].after = plan.as_ref().and_then(|plan| plan.after[p]).map(|a| units[a]);
        let off = plan.as_ref().and_then(|plan| match (plan.off[p], plan.needs[p]) { (true, _) => Some(Off::Disabled), (_, Some(need)) => Some(Off::Needs(units[need])), _ => None });
        healthy &= init.boot_one(info, index, left_out, off);
        tried[p] = true;
    }
    (healthy, mounted)
}

mind::entry!(main);
// A service that does not answer never stops the boot or the supervision of the others (000-KRN-0075).
fn main(info: &'static BootInfo) { wire::with_timeout(CALL_LIMIT_MS, || boot(info)) }

// The A733's DE as the firmware left it (205-DRV-0142): read once; the desktop layer and the blender put back on only
// when they scan the boot screen MIND draws into, by two masked writes read back. Anything else is only said.
fn a733_display(node: usize, screen: u64) {
    use a733_display::{decide, Decision, State};
    let read = |offset| node_update(node, offset, 0, 0);
    let state = match (read(a733_display::VCH0_ATTR), read(a733_display::VCH0_SIZE), read(a733_display::VCH0_PITCH), read(a733_display::VCH0_ADDR), read(a733_display::BLD_CTL), read(a733_display::TOP_STATUS)) {
        (Ok(attr), Ok(size), Ok(pitch), Ok(addr), Ok(bld), Ok(top)) => State { attr, size, pitch, addr, bld, top },
        _ => return mind::println!("[INIT] A733 DE: ITS REGISTERS NOT READ"),
    };
    mind::println!("[INIT] A733 DE: LAYER {:#X} SIZE {:#X} PITCH {} AT {:#X}, BLENDER {:#X}, TOP {:#X}; BOOT SCREEN {:#X}", state.attr, state.size, state.pitch, state.addr, state.bld, state.top, screen);
    match decide(state, screen) {
        Decision::Showing => mind::println!("[INIT] A733 DE: THE BOOT SCREEN IS SCANNED"),
        Decision::OtherBuffer => mind::println!("[INIT] A733 DE: THE LAYER READS ANOTHER BUFFER: NOTHING WRITTEN"),
        Decision::Restore(writes) => {
            for (offset, mask, value) in writes {
                match node_update(node, offset, mask, value) {
                    Ok(after) if after & mask == value => {}
                    other => return mind::println!("[INIT] A733 DE: +{:#X} NOT PUT BACK ({:?})", offset, other),
                }
            }
            mind::println!("[INIT] A733 DE: LAYER AND BLENDER PUT BACK ON OVER THE BOOT SCREEN");
        }
    }
}

// The boot screen's physical address from the kernel's physical map (100004-KRN-0325), for sunxi_display's `fb=`; 0 if none.
// Statistics need the observe privilege, which init holds only in escrow: it mints its own for this read and drops it (100004-KRN-0332).
fn framebuffer_at() -> u64 {
    let (mut buffer, mut at, mut minted) = ([0u8; 1024], 0, Minted::new());
    let read = minted.mint(PLATFORM_PRIVILEGE, CAP_KIND_OBSERVE, 0)
        .and_then(|_| mind::stat::each::<StatPhys>(STAT_PHYSMAP, 0, &mut buffer, |p| { if p.kind == PHYS_FRAMEBUFFER && p.pages != 0 { at = p.start; false } else { true } }));
    drop(minted);
    match read {
        Err(error) => mind::println!("[INIT] THE BOOT SCREEN'S ADDRESS NOT READ: {:?}; NO fb= FOR THE DISPLAY", error),
        Ok(()) if at != 0 => mind::println!("[INIT] THE BOOT SCREEN AT {:#x}", at),
        Ok(()) => {}
    }
    at
}

// The Zero 3's CPUs' clock, its source and the SID's speed grade in one line, from three reads that write nothing (100004-KRN-0372).
fn cpu_clock_line(b: sunxi_cpu_clock::Binding) {
    use sunxi_cpu_clock as c;
    let read = || -> core::result::Result<(u32, u32, u32), mind::sys::Error> {
        Ok((node_update(b.ccu, c::PLL_CPUX_CTRL, 0, 0)?, node_update(b.ccu, c::CPU_AXI_CFG, 0, 0)?, node_update(b.sid, c::SPEED_GRADE, 0, 0)? & c::SPEED_GRADE_MASK))
    };
    match read() {
        Ok((pll, axi, grade)) => { let mut line = mind::util::FixedBuf::<320>::new(); let _ = c::line(&mut line, pll, axi, grade); mind::println!("[INIT] {}", line.as_str()); }
        Err(e) => mind::println!("[INIT] THE CPUS' CLOCK NOT READ ({:?})", e),
    }
}

fn boot(info: &'static BootInfo) {
    let screen_mib = (info.stride * info.height * 4).div_ceil(1 << 20) as u16;
    let mut init = Init { low_off_attempted: false, plans: [None; UNITS], pids: [0; UNITS], dma: [None; UNITS], devices: [None; UNITS], others: [None; UNITS], keepers: [None; UNITS], restarts: [[0; RESTART_BUDGET]; UNITS], quarantined: [false; UNITS], cool: [(0, 0); UNITS], starts: [0; UNITS], stopped: [false; UNITS], missing: [false; UNITS], screen_mib, fb: (framebuffer_at(), info.stride * info.height * 4, info.width, info.height), store: None, store_part: None,
                         vfs_parts: [None; VFS_PARTS], vfs_whole: [false; UNITS], boot_volume: info.boot_volume,
                         link: (info.link_present != 0).then_some(info.link_words),
                         boot: idl_init::Boot { slot: info.boot_slot.slot as u8, trial: info.boot_slot.trial != 0, ..Default::default() },
                         modes: idl_init::ModeState::default(), link_console: false, replaced: [None; UNITS], placed: [Placed::default(); UNITS],
                         configuration: idl_init::Configuration::Absent, shell_nn: None, shell_clipboard: None, test_key: info.launch.test_key != 0, safe: false, flow_looked: 0, proxy_only: false, waits_for: None, owner_kept: None, notices: [const { None }; UNITS],
                         power: hardware::power_policy(), nodes: hardware::Nodes::default(), trial: Trial::default(),
                         r_pio: r_pio::RPio::new(), run_mark: None, mark: safe::Mark::default(), settling: [None; SAFE_LEFT_OUT.len()], left_out: 0, returning: 0, ready: None, settled_said: false, fault: None, unfinished: None, second_console: None };
    // Where this build came from, so that logs of different builds are told apart (211-KRN-0044; 02_build.sh sets it).
    mind::println!("[INIT] BUILD: BRANCH {}, COMMIT {}", option_env!("MIND_BUILD_BRANCH").unwrap_or("UNKNOWN"), option_env!("MIND_BUILD_COMMIT").unwrap_or("UNKNOWN"));
    // The tables' transmit power policy for a WLAN radio, kept for its starts (213-KRN-0122). Unknown is a finding, held
    // back and not enforced (801-KRN-0243, 801 S5): it silences no radio; only rtw89_wifi is given the word.
    match init.power {
        mind::platform_power::Policy::Absent { tables } => mind::println!("[INIT] PLATFORM POWER POLICY FOR WLAN: ABSENT ({} AML TABLES READ WHOLE, NONE NAMES WRDS, RWRD, RWSI, RWGS OR RTAG)", tables),
        policy => { let mut word = [0u8; 48]; let n = policy.word(&mut word); mind::println!("[INIT] PLATFORM POWER POLICY FOR WLAN: UNKNOWN ({}): HELD BACK, NOT ENFORCED; ONLY rtw89_wifi IS GIVEN THE WORD", core::str::from_utf8(&word[17.min(n)..n]).unwrap_or("?")); }
    }
    // The devices outside PCI init may lend, by their compatible strings (100000-KRN-0171).
    init.nodes = hardware::platform_nodes(init.link.as_ref().map_or(&[], |words| words.as_slice()));
    // The A733's CPU clocks, read with mask 0 and written nowhere (205-DRV-0153).
    if let Some(node) = init.nodes.a733_cpu_clock { a733_cpu_clock_line(node); }
    // The A733's display engine as the firmware left it (205-DRV-0142).
    if let Some(de) = init.nodes.a733_de { a733_display(de, init.fb.0); }
    // The second console channel (100004-KRN-0378): the kernel opens the H5's UART1 for it. The A733's is opened as bt_hci
    // starts (205-KRN-0390), and no other board has one.
    if cfg!(target_arch = "aarch64") && init.nodes.a733_sdio.is_none() {
        match platform::cap(PLATFORM_CONSOLE, 1, 0) {
            Ok(channel) => { init.second_console = Some(channel); mind::println!("[INIT] SECOND CONSOLE CHANNEL: OPENED, KEPT FOR BT_HCI"); }
            Err(error) => mind::println!("[INIT] SECOND CONSOLE CHANNEL: NONE ({:?})", error),
        }
    }
    // The Zero 3's CPU clock, read with mask 0 and written nowhere (100004-KRN-0372, for MOB's 100004-MOB-0032).
    if let Some(binding) = init.nodes.cpu_clock { cpu_clock_line(binding); }
    // The launch record, as the bootloader printed it on the serial line, into the system log (350-UPD-0004, MC-9.5).
    {
        let (launch, slot) = (&info.launch, &info.boot_slot);
        let mut manifest = mind::util::FixedBuf::<16>::new();
        for byte in &slot.manifest[..8] { let _ = core::fmt::Write::write_fmt(&mut manifest, format_args!("{:02x}", byte)); }
        let key = core::str::from_utf8(&launch.key).unwrap_or("?").trim_end_matches('\0');
        let name = match slot.slot { BOOT_SLOT_A => "SLOT A", BOOT_SLOT_B => "SLOT B", _ => "THE VOLUME'S ROOT" };
        mind::println!("[INIT] LAUNCH: MANIFEST {} KEY {}{} VERIFIED, {} IMAGES CHECKED; {}{}", core::str::from_utf8(manifest.as_bytes()).unwrap_or("?"), key,
                       if launch.test_key != 0 { " (THE TEST KEY)" } else { "" }, launch.images, name, if slot.trial != 0 { " ON TRIAL" } else { "" });
    }
    // The last run's mark (000-KRN-0076): found, it stopped early. A safe start leaves out only what that run of this slot
    // was starting, at once with the evidence of a freeze (the watchdog's restart, or a fault the kernel recorded as it
    // stopped, 801-KRN-0261), else after a second such run in a row (000-KRN-0217).
    // The privilege is kept until the mark is cleared, a minute after READY once every start settled.
    let firmware = platform::cap(PLATFORM_PRIVILEGE, CAP_KIND_FIRMWARE, 0).ok();
    let slot = info.boot_slot.slot as u8;
    let last = firmware.and_then(last_mark);
    init.fault = firmware.and_then(take_fault);
    let (restarted, faulted) = (info.boot_flags & BOOT_WATCHDOG_RESTARTED != 0, info.boot_flags & BOOT_LAST_RUN_FAULTED != 0);
    let hardware = info.boot_flags & BOOT_LAST_END_HARDWARE != 0; // the chipset's record (ABI 45, 213-KRN-0329)
    if let Some(safe::Read::Kept(mark)) = last { init.unfinished = Some(idl_init::Unfinished { slot: mark.slot, watchdog: restarted }); }
    let decision = safe::decide(last, slot, restarted || faulted || hardware);
    init.mark = safe::Mark { slot, starting: 0, suspected: decision.suspected };
    let marked = firmware.is_some_and(|f| mind::firmware::set_in(f, RUN_MARK_NAME, &RUN_MARK_GUID, mind::firmware::BOOT_VARIABLE, &init.mark.bytes()).is_ok());
    let (named, back) = (names_of(decision.named), safe::RETURN_MS / 1000);
    match (decision.why, last) {
        (safe::Why::Ended, _) => {}
        (safe::Why::Unknown, Some(safe::Read::Version(version))) => mind::println!("[INIT] THE LAST RUN DID NOT END AS ASKED (A FREEZE, A RESET OR A CUT POWER); ITS MARK IS OF VERSION {}, NOT {}, AND NAMES NO SERVICE: A NORMAL START", version, safe::VERSION),
        (safe::Why::Unknown, _) => mind::println!("[INIT] THE LAST RUN DID NOT END AS ASKED (A FREEZE, A RESET OR A CUT POWER); ITS MARK IS DAMAGED AND NAMES NO SERVICE: A NORMAL START"),
        (safe::Why::OtherSlot(other), _) => mind::println!("[INIT] THE LAST RUN, OF {}, DID NOT END AS ASKED (A FREEZE, A RESET OR A CUT POWER); WHAT IT WAS STARTING IS NOT THIS SLOT'S: A NORMAL START", slot_name(other as u32)),
        (safe::Why::Nothing, _) => mind::println!("[INIT] THE LAST RUN DID NOT END AS ASKED (A FREEZE, A RESET OR A CUT POWER), EVERY START OF THE SAFE START'S LIST SETTLED: A NORMAL START"),
        // Each line fits logd's 200-byte record with every name of the list: 107 bytes at most before them (SAFE_LEFT_OUT).
        (safe::Why::Once, _) => mind::println!("[INIT] THE LAST RUN DID NOT END AS ASKED, NO SIGN OF A FREEZE: A NORMAL START; A SECOND SUCH LEAVES OUT: {}", named.as_str()),
        (safe::Why::Twice, _) => mind::println!("[INIT] SAFE START: THE LAST RUN DID NOT END AS ASKED, THE SECOND IN A ROW AS THESE STARTED; NOT STARTED: {}", named.as_str()),
        (safe::Why::Evidence, _) => mind::println!("[INIT] SAFE START: THE LAST RUN DID NOT END AS ASKED, {}; NOT STARTED: {}",
                                                   if restarted { "THE WATCHDOG RESTARTED IT" } else if faulted { "THE KERNEL STOPPED IT ON A FAULT" } else { "THE CHIPSET SAW A FAULT OR WATCHDOG" }, named.as_str()),
    }
    if decision.left_out != 0 { mind::println!("[INIT] WHAT THE SAFE START LEFT OUT STARTS AGAIN BY ITSELF FROM {} S PAST READY", back); }
    let first = decision.suspected & !decision.left_out;
    if decision.left_out != 0 && first != 0 { mind::println!("[INIT] ALSO STARTING WHEN IT ENDED, THE FIRST TIME, SO STARTED: {}", names_of(first).as_str()); }
    if !marked { mind::println!("[INIT] NO RUN MARK: THE FIRMWARE KEEPS NO VARIABLES FOR IT; A RUN THAT STOPS EARLY IS NOT NOTICED"); }
    init.run_mark = firmware.filter(|_| marked);
    if init.run_mark.is_none() { if let Some(f) = firmware { let _ = ipc::drop_cap(f); } }
    (init.left_out, init.returning) = (decision.left_out, decision.left_out);
    // A safe start asked at the bootloader (173-KRN-0036): the service configuration is not read.
    let asked = info.boot_flags & BOOT_SAFE != 0;
    init.safe = decision.left_out != 0 || asked;
    let (healthy, mounted) = boot_services(&mut init, info, decision.left_out, asked);
    if cfg!(target_arch = "x86_64") { legacy::report(); } // the x86 legacy hardware (docs/legacy.md)
    // Applications may not take the frames a service restart needs (MC-6.5): a reserve only the system band uses.
    match platform::reserve_memory(RECOVERY_RESERVE_MIB << 20) {
        Ok(()) => mind::println!("[INIT] RECOVERY RESERVE {} MiB", RECOVERY_RESERVE_MIB),
        Err(_) => mind::println!("[INIT] NO RECOVERY RESERVE: APPLICATIONS MAY TAKE ALL TASK MEMORY"),
    }
    // No process control: init ends services and applications as their ancestor, the kernel's lifecycle rule (issue 170).
    // End of the initial distribution (MC-3.12): restarts need only what init keeps and the narrower restart privilege.
    // The boot is good when every boot service started and vfs_server mounted the boot volume; on a trial boot the
    // kernel restarts the machine at its deadline otherwise (351-KRN-0014). Only the platform privilege may confirm.
    // What the machine is, while the platform privilege allows it: log:hwNNNN.txt and log:acpi/ (174-KRN-0038).
    if let Ok(keeper) = init.keeper("vfs_server") { hardware::report(keeper); init.boot.log = hardware::boot_log(keeper); }
    let mounted = mounted.unwrap_or_else(|| wire::with_timeout(MOUNT_LIMIT_MS, || init.boot_volume_mounted()));
    // The machine's modes, once the boot volume is there; the Effector services follow them (750-KRN-0143).
    if mounted { init.read_modes(); init.follow_modes(); }
    // Where the Effector agent runs with a server configured, the kernel's deadline is lifted the same way, but the trial
    // waits for the server's accepted heartbeat (801-KRN-0242): a release that cannot reach it is not a working one.
    if healthy && mounted {
        if platform::confirm_boot() == Ok(true) {
            if init.agent_configured() {
                init.boot.deciding = true;
                mind::println!("[INIT] TRIAL BOOT: EVERY BOOT SERVICE STARTED, THE BOOT VOLUME MOUNTED; CONFIRMED ONCE THE EFFECTOR SERVER ACCEPTS THE AGENT'S HEARTBEAT, WITHIN {} S OF READY", TRIAL_CONNECT_MS / 1000);
            } else {
                init.boot.confirmed = true;
                mind::println!("[INIT] TRIAL BOOT CONFIRMED: EVERY BOOT SERVICE STARTED, THE BOOT VOLUME MOUNTED");
            }
        }
    } else if info.boot_slot.trial != 0 {
        let why = if mounted { "A BOOT SERVICE FAILED" } else { "NO BOOT VOLUME MOUNTED" };
        init.boot.why = wire_text(why); // the reason the updater keeps (801-UPD-0037)
        mind::println!("[INIT] TRIAL BOOT NOT CONFIRMED: {}", why);
    }
    init.npu_identity();
    init.keep_restart_nodes();
    #[cfg(feature = "node-keep-test")] let kept = hardware::keep_a_node();
    // The power button (000-KRN-0216): its ports and the SCI taken while the platform privilege allows it.
    let button = power_button();
    match platform::cap(PLATFORM_PRIVILEGE, CAP_KIND_RESTART, 0) {
        Ok(_) => { let _ = ipc::drop_cap(SLOT_DEV0); mind::println!("[INIT] PLATFORM PRIVILEGE DROPPED"); }
        Err(error) => mind::println!("[INIT] KEEPS PLATFORM PRIVILEGE: {:?}", error),
    }
    #[cfg(feature = "node-keep-test")] hardware::kept_node_test(kept);
    mind::println!("[INIT] READY");
    let ready = mind::time::uptime_ms();
    (init.trial.ready, init.ready) = (ready, Some(ready));
    // Exit notices of the services, and lifecycle requests (idl/init.wit) from the shell and the programs it lends
    // init's endpoint to; until the run's mark is cleared, a look at the clock every second.
    loop {
        // A look every second too while keyed services wait for the passphrase (308-KRN-0205).
        // And while a trial waits for the Effector server, or a refused one for its restart (801-KRN-0242), or a quarantined
        // service for its cool-down (801-KRN-0245).
        let ticks = init.run_mark.is_some() || init.returning != 0 || init.passphrase_waits() || init.boot.deciding || init.trial.restart_at.is_some() || init.cool.iter().any(|&(at, _)| at != 0);
        // And every FLOW_LOOK_MS while a unit waits for a policy line naming it (801-KRN-0250).
        let received = if ticks { Endpoint::SERVICE.recv_timeout(RECEIVED, 1000) }
            else if init.flowless() { Endpoint::SERVICE.recv_timeout(RECEIVED, FLOW_LOOK_MS as u32) } else { Endpoint::SERVICE.recv(RECEIVED) };
        init.key_opened();
        init.cooled();
        init.flows_named();
        init.trial_due();
        init.settle();
        init.return_next();
        init.mark_due();
        let Ok(request) = received else { continue };
        if let Some(exit) = request.exit { init.ended(exit); continue; }
        if request.irq.is_some() {
            if button.as_ref().is_some_and(Button::pressed) {
                let phone = init.nodes.jr510.spmi.is_some() || init.nodes.jr510.dsi.is_some();
                if phone && !init.prepare_phone_off(false) { mind::println!("[INIT] JR510 POWER OFF REFUSED"); continue; }
                mind::println!("[INIT] THE POWER BUTTON WAS PRESSED: SHUTTING DOWN");
                init.down(true);
            }
            continue;
        }
        if !request.is_call { continue; }
        let (badge, sender) = (request.badge, request.sender);
        let _ = match idl_init::decode(&request, RECEIVED) { Ok((decoded, call)) => init.serve(decoded, call, badge, sender), Err(reason) => wire::reject(reason) };
    }
}
