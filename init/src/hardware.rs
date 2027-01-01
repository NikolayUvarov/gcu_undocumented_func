// The hardware report (174-KRN-0038): the kernel's text goes to log:hwNNNN.txt beside this boot's bootNNNN.log, the
// ACPI tables to log:acpi/<SIG>.bin. Without a log volume nothing is written: ram: and data/ are the user's. Run once at
// boot, while init holds the platform privilege that the report and the tables need.
use mind::abi::*;
use mind::fs::{MODE_CREATE, MODE_TRUNCATE, MODE_WRITE};
use mind::idl::vfs;
use mind::ipc::Endpoint;
use mind::mem::Mapping;
use mind::platform;
use mind::util::FixedBuf;
use crate::reports;

// The log volume's root, for reports.rs.
struct Log { files: Endpoint, root: u32 }
impl reports::Directory for Log {
    fn list(&mut self, start: u32, each: &mut dyn FnMut(&[u8])) -> Option<usize> {
        let Ok(Ok(list)) = vfs::list(self.files, self.root, start) else { return None };
        for entry in list.as_slice() { each(entry.name.as_str().as_bytes()); }
        Some(list.len())
    }
    fn remove(&mut self, number: u32) -> bool { matches!(vfs::remove(self.files, self.root, report_name(number).as_str()), Ok(Ok(_))) }
}
fn report_name(number: u32) -> FixedBuf<16> {
    let mut name = FixedBuf::new();
    let _ = core::fmt::Write::write_fmt(&mut name, format_args!("hw{:04}.txt", number));
    name
}

// This boot's log number; the reports of boots past the last KEEP leave the volume (000-KRN-0423).
fn this_boot(files: Endpoint, root: u32) -> u32 {
    let mut log = Log { files, root };
    let (this, whole) = reports::this_boot(&mut log);
    let swept = reports::sweep(&mut log, this);
    if swept.removed + swept.stayed != 0 || !whole || !swept.whole {
        mind::println!("[INIT] {} HARDWARE REPORTS PAST THE LAST {} BOOTS REMOVED, {} NOT{}", swept.removed, reports::KEEP, swept.stayed, if whole && swept.whole { "" } else { "; THE LOG VOLUME'S LIST BROKE OFF" });
    }
    this
}

fn write(files: Endpoint, dir: u32, name: &str, data: &[u8]) -> bool {
    let Ok(Ok(file)) = vfs::open(files, dir, name, MODE_CREATE | MODE_WRITE | MODE_TRUNCATE) else { return false };
    let mut written = true;
    for (k, chunk) in data.chunks(16384).enumerate() {
        if !matches!(vfs::write(files, file, (k * 16384) as u32, chunk), Ok(Ok(_))) { written = false; break; }
    }
    let _ = vfs::close(files, file);
    written
}

// The kernel's memory object of `kind`, mapped, with its slot (dropped by `done` once the mapping is gone).
pub fn object(kind: usize, a: usize) -> Option<(usize, Mapping)> {
    map_object(platform::cap(kind, a, 0).ok()?)
}
fn map_object(slot: usize) -> Option<(usize, Mapping)> {
    match Mapping::new(slot) { Ok(map) => Some((slot, map)), Err(_) => { let _ = mind::ipc::drop_cap(slot); None } }
}
pub fn done((slot, map): (usize, Mapping)) { drop(map); let _ = mind::ipc::drop_cap(slot); }

/// Writes the report and the ACPI tables through `vfs_server`'s keeper (a client with the user's badge, for log:).
pub fn report(keeper: usize) {
    let Ok(client) = mind::ipc::mint_badged(keeper, crate::CLIENT, mind::fs::BADGE_USER) else { return };
    let files = Endpoint(client);
    if let Some(text) = object(PLATFORM_REPORT, 0) {
        let bytes = text.1.as_slice();
        let bytes = &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())];
        match vfs::root(files, "log") {
            Ok(Ok(root)) => {
                let name = report_name(this_boot(files, root));
                if write(files, root, name.as_str(), bytes) { mind::println!("[INIT] HARDWARE REPORT: log:{}, {} BYTES", name.as_str(), bytes.len()); }
                else { mind::println!("[INIT] HARDWARE REPORT NOT WRITTEN ({} BYTES)", bytes.len()); }
                tables(files, root);
                let _ = vfs::close(files, root);
            }
            _ => mind::println!("[INIT] HARDWARE REPORT: NO LOG VOLUME, NOT WRITTEN ({} BYTES)", bytes.len()),
        }
        done(text);
    }
    let _ = mind::ipc::drop_cap(client);
}

/// This boot's log on the log volume (`log:bootNNNN.log`, 801-KRN-0242): its number, 0 without a log volume.
pub fn boot_log(keeper: usize) -> u32 {
    let Ok(client) = mind::ipc::mint_badged(keeper, crate::CLIENT, mind::fs::BADGE_USER) else { return 0 };
    let files = Endpoint(client);
    let mut this = 0;
    if let Ok(Ok(root)) = vfs::root(files, "log") { this = reports::this_boot(&mut Log { files, root }).0; let _ = vfs::close(files, root); }
    let _ = mind::ipc::drop_cap(client);
    this
}

/// The platform's transmit power policy for a WLAN device (213-KRN-0122): every DSDT and SSDT read whole and checked,
/// and the SAR names searched for; a table that cannot be mapped makes it unknown. Read once at boot, while the platform
/// privilege allows it.
pub fn power_policy() -> mind::platform_power::Policy {
    let mut search = mind::platform_power::Search::new();
    for index in 0..256 {
        let Ok(slot) = platform::cap(PLATFORM_ACPI_TABLE, index, 0) else { break };
        match Mapping::new(slot) {
            Ok(map) => { search.feed(map.as_slice()); drop(map); }
            Err(_) => search.unreadable(),
        }
        let _ = mind::ipc::drop_cap(slot);
    }
    search.finish()
}

/// The embedded controller's command/status and data ports (the ECDT), its SMBus host's base (ACPI0001's `_EC` in the
/// DSDT or an SSDT) and, where the tables name it, the AC adapter's bit in its space (`_PSR`), for the battery service
/// (211-PRT-0008); None where the tables do not name the ports and the base.
pub fn battery_place() -> Option<(u16, u16, u8, Option<(u8, u8)>)> {
    let (mut ports, mut base, mut ac) = (None, None, None);
    for index in 0..256 {
        let Some(table) = object(PLATFORM_ACPI_TABLE, index) else { break };
        let bytes = table.1.as_slice();
        let length = bytes.get(4..8).map_or(0, |l| u32::from_le_bytes(l.try_into().unwrap()) as usize).min(bytes.len());
        if bytes.starts_with(b"ECDT") { ports = ports.or_else(|| mind::battery::ecdt_ports(&bytes[..length])); }
        if (bytes.starts_with(b"DSDT") || bytes.starts_with(b"SSDT")) && length > 36 {
            base = base.or_else(|| mind::battery::smbus_base(&bytes[36..length]));
            ac = ac.or_else(|| mind::battery::ac_bit(&bytes[36..length]));
        }
        done(table);
    }
    let (command, data) = ports?;
    Some((command, data, base?, ac))
}

/// Where the ACPI tables put an I2C HID device (100006-KRN-0417, for DRV's i2c_hid): the device, its controller's `_ADR`
/// and counts (FMCN, or SSCN on a 100 kHz bus), each a constant of the DSDT or an SSDT, or none.
pub struct I2cPlace { pub device: mind::acpi_i2c::Device, pub adr: Option<u32>, pub counts: Option<(u16, u16, u16)> }

/// The I2C device whose `_HID` is `hid` in the DSDT or an SSDT, with its controller's `_ADR` and counts from any of them;
/// None where no table names it on an I2C bus.
pub fn i2c_place(hid: &[u8]) -> Option<I2cPlace> {
    let each = |f: &mut dyn FnMut(&[u8])| for index in 0..256 {
        let Some(table) = object(PLATFORM_ACPI_TABLE, index) else { break };
        let bytes = table.1.as_slice();
        let length = bytes.get(4..8).map_or(0, |l| u32::from_le_bytes(l.try_into().unwrap()) as usize).min(bytes.len());
        if (bytes.starts_with(b"DSDT") || bytes.starts_with(b"SSDT")) && length > 36 { f(&bytes[36..length]); }
        done(table);
    };
    let mut device = None;
    each(&mut |aml| if device.is_none() { device = mind::acpi_i2c::device(aml, hid); });
    let device = device?;
    let method = if device.speed == Some(100_000) { *b"SSCN" } else { *b"FMCN" };
    let (mut adr, mut counts) = (None, None);
    each(&mut |aml| {
        adr = adr.or_else(|| mind::acpi_i2c::address(aml, device.controller));
        counts = counts.or_else(|| mind::acpi_i2c::counts(aml, device.controller, method));
    });
    Some(I2cPlace { device, adr, counts })
}

/// The PCI function at bus 0, `device`.`function`, as the kernel's hardware report lists it: its index and ID.
pub fn function_at(device: u8, function: u8) -> Option<(usize, u32)> {
    let report = object(PLATFORM_REPORT, 0)?;
    let bytes = report.1.as_slice();
    let text = core::str::from_utf8(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())]).ok();
    let found = text.and_then(|text| mind::acpi_i2c::report_function(text, 0, device, function));
    done(report);
    found
}

/// The first ACPI table with `signature`, as a read-only copy init may grant, and its length by its header
/// (213-KRN-0271: the VFCT's VBIOS image for display); None where the tables have none.
pub fn acpi_table(signature: &[u8; 4]) -> Option<(usize, usize)> {
    for index in 0..256 {
        let (slot, map) = object(PLATFORM_ACPI_TABLE, index)?;
        let bytes = map.as_slice();
        let length = bytes.get(4..8).map_or(0, |l| u32::from_le_bytes(l.try_into().unwrap()) as usize).min(bytes.len());
        if bytes.starts_with(signature) { drop(map); return Some((slot, length)); }
        done((slot, map));
    }
    None
}

/// The FADT's fixed hardware (000-KRN-0216), for the power button; None where the tables have no FADT.
pub fn fadt() -> Option<mind::fadt::Fixed> {
    let mut found = None;
    for index in 0..256 {
        let Some(table) = object(PLATFORM_ACPI_TABLE, index) else { break };
        let bytes = table.1.as_slice();
        if bytes.starts_with(b"FACP") {
            let length = bytes.get(4..8).map_or(0, |l| u32::from_le_bytes(l.try_into().unwrap()) as usize).min(bytes.len());
            found = mind::fadt::parse(&bytes[..length]);
        }
        done(table);
        if found.is_some() { break; }
    }
    found
}

// Every ACPI table to log:acpi/<SIG>.bin (repeated signatures numbered: SSDT1.bin, SSDT2.bin, …).
fn tables(files: Endpoint, root: u32) {
    let Ok(Ok(dir)) = vfs::open_dir(files, root, "acpi", true) else { return };
    let mut seen: [([u8; 4], u32); 64] = [([0; 4], 0); 64];
    let (mut kinds, mut count) = (0, 0);
    for index in 0..256 {
        let Some(table) = object(PLATFORM_ACPI_TABLE, index) else { break };
        let bytes = table.1.as_slice();
        let rsdp = bytes.starts_with(b"RSD PTR ");
        let length = if rsdp { if bytes[15] >= 2 { u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize } else { 20 } } else { u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize };
        let signature: [u8; 4] = if rsdp { *b"RSDP" } else { bytes[..4].try_into().unwrap() };
        let repeat = match seen[..kinds].iter_mut().find(|(s, _)| *s == signature) {
            Some((_, n)) => { *n += 1; *n }
            None => { if kinds < seen.len() { seen[kinds] = (signature, 1); kinds += 1; } 1 }
        };
        let signature = core::str::from_utf8(&signature).unwrap_or("ACPI");
        let mut name = FixedBuf::<16>::new();
        let _ = if repeat > 1 || signature == "SSDT" { core::fmt::Write::write_fmt(&mut name, format_args!("{}{}.bin", signature, repeat)) } else { core::fmt::Write::write_fmt(&mut name, format_args!("{}.bin", signature)) };
        if write(files, dir, name.as_str(), &bytes[..length.min(bytes.len())]) { count += 1; }
        done(table);
    }
    let _ = vfs::close(files, dir);
    mind::println!("[INIT] ACPI TABLES: {} IN log:acpi/", count);
}

/// The platform's nodes init gives drivers (100000-KRN-0171), found once by their first compatible string.
#[derive(Clone, Copy, Default)]
pub struct Nodes {
    /// The console, when it is a PL011 the shell's serial console drives.
    pub console: Option<usize>,
    /// The RTC, with its first compatible string and whether every node sharing its page is one `rtc` may be lent with
    /// it (100004-KRN-0312).
    pub rtc: Option<(usize, &'static str, bool)>,
    pub pl061: Option<usize>,
    pub bcm2711: Option<usize>,
    pub tpm: Option<usize>,
    /// The first Allwinner SD/MMC controller, mmc0, the SD slot, with its compatible string (100004-KRN-0299). Only the
    /// first: on the H5 the second `-h5-mmc` is the Wi-Fi's SDIO.
    pub mmc: Option<(usize, &'static str)>,
    pub nvme: crate::nvme_policy::Policy,
    /// The H5's eMMC controller, mmc2, for sunxi_mmc#1, always read-only (100004-KRN-0379).
    pub emmc: Option<usize>,
    pub a733_mmc: Option<crate::a733_mmc::Binding>,
    pub a733_gmac: Option<crate::a733_gmac::Binding>,
    /// The A733's NPU and the CCU, R_CCU and PCK-600 nodes of its power, reset and clock steps (178-KRN-0341).
    pub a733_npu: Option<crate::a733_npu::Binding>,
    /// The A733's video engine with the same three nodes, for its own steps (205-KRN-0477).
    pub a733_ve: Option<crate::a733_ve::Binding>,
    /// The H5's second `-h5-mmc`, mmc1, the Wi-Fi module's SDIO (100004-KRN-0306): its child, `brcm,bcm4329-fmac`, is on
    /// no bus the CPU reaches, so the table does not list it; the second node is the rule MOB's 100004-MOB-0015 gives.
    pub sdio: Option<usize>,
    /// The Zero 3's EMAC (`allwinner,sun50i-h616-emac0`) and the H616 nodes its clocks, pins and clock register are in
    /// (100004-KRN-0305).
    pub emac: Option<usize>,
    pub ccu: Option<usize>,
    pub pins: Option<usize>,
    pub syscon: Option<usize>,
    /// The boards' EHCI nodes, in table order, and whether every node sharing each one's page is the same USB block's,
    /// so it may be lent whole (100004-KRN-0302, 0303).
    pub ehci: [Option<(usize, bool)>; mind::usb::EHCI.len()],
    pub a733_ehci: [Option<usize>; 2],
    pub dwc3: Option<crate::dwc3_platform::Host>,
    /// The H5's codec, its analog part and the DMA engine, for audio_gw (100004-KRN-0316, for DRV's 100004-DRV-0123).
    pub codec: Option<(usize, u64)>,
    pub codec_analog: Option<usize>,
    pub dma: Option<usize>,
    /// The first CIR receiver, the R_PRCM and the R_PIO, for sunxi_ir (100004-KRN-0317, for DRV's 100004-DRV-0124).
    pub ir: Option<(usize, &'static str)>,
    pub r_ccu: Option<usize>,
    pub r_pins: Option<usize>,
    /// The H5's DE2 mixer 0 and TCON TV, for sunxi_display's flip (100004-KRN-0319, for DRV's 100004-DRV-0125).
    pub de2_mixer: Option<usize>,
    pub tcon_tv: Option<usize>,
    /// The H616's display blocks in mind::nodes::H616_DISPLAY's order, nodes the kernel adds for the Zero 3
    /// (100004-KRN-0320, for DRV's 100004-DRV-0122).
    pub h616_display: [Option<usize>; mind::nodes::H616_DISPLAY.len()],
    /// The Zero 3's CCU and SID, for the CPUs' clock read at boot (100004-KRN-0372).
    pub cpu_clock: Option<crate::sunxi_cpu_clock::Binding>,
    /// The POCO C40's microSD host, DWC2 and PMIC arbiter; its eMMC host is refused (100005-MOB-0029).
    pub jr510_meter: Option<usize>,
    pub jr510: crate::jr510_nodes::Nodes,
    /// The board's I2C bus for sunxi_i2c, bound on its exact tuple (100004-KRN-0366).
    pub twi: Option<crate::sunxi_twi_nodes::Binding>,
    pub a733_twi: Option<crate::a733_twi::Binding>,
    /// The A733's S_TWI0, the AXP8191's bus, for sunxi_i2c#1 (205-KRN-0389).
    pub a733_pmic_twi: Option<crate::a733_twi::Binding>,
    /// The A733's ES8389 on TWI7 and I2S4 with the DMA engine, for sunxi_i2c#2 and audio_gw (205-KRN-0399).
    pub a733_audio: Option<crate::a733_audio::Binding>,
    /// The A733's display engine, read at boot for its layer and blender (205-DRV-0142).
    pub a733_de: Option<usize>,
    /// The A733's HDMI node and TCON TV 0, for sunxi_display's re-timing (205-DRV-0142).
    pub a733_hdmi: Option<usize>,
    pub a733_tcon_tv: Option<usize>,
    /// The board's SPI bus for sunxi_spi, bound on its exact tuple (100004-KRN-0368).
    pub spi: Option<crate::sunxi_spi_nodes::Binding>,
    /// The board's thermal sensor for sunxi_ths, bound on its exact tuple (100004-KRN-0371).
    pub ths: Option<crate::sunxi_ths_nodes::Binding>,
    /// The A733's CPU PLL block, read once at boot with mask 0 (205-DRV-0153, asked of KRN).
    pub a733_cpu_clock: Option<usize>,
    pub a733_sdio: Option<crate::a733_sdio::Binding>,
}

// The EHCI nodes found, each after a space, or ` -1` when none was (100004-KRN-0314).
struct Each<'a>(&'a [Option<(usize, bool)>]);
impl core::fmt::Display for Each<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let mut any = false;
        for (node, _) in self.0.iter().flatten() { write!(f, " {}", node)?; any = true; }
        if any { Ok(()) } else { f.write_str(" -1") }
    }
}

// The Allwinner EHCIs usb_host drives, by the first compatible string, the SoC's own (100004-KRN-0302).
const SUNXI_EHCI: [&[u8]; 3] = [b"allwinner,sun8i-h3-ehci", b"allwinner,sun50i-h616-ehci", b"allwinner,sun50i-a64-ehci"];

// The SD/MMC controllers sunxi_mmc drives, by the compatible string it is told (100004-MOB-0005).
const SUNXI_MMC: [&str; 3] = ["allwinner,sun50i-h616-mmc", "allwinner,sun50i-h5-mmc", "allwinner,sun50i-a64-mmc"];
// The controller bcm_fmac drives, the H5's, once sunxi_mmc has the first of its kind (100004-KRN-0306).
pub const SDIO_WIFI: &[u8] = b"allwinner,sun50i-h5-mmc";

/// Reads the kernel's table and names what was found on the boot log.
pub fn platform_nodes(link: &[u8]) -> Nodes {
    let mut found = Nodes::default();
    if !cfg!(target_arch = "aarch64") { found.nvme = crate::nvme_policy::Policy::Normal; }
    let Some(table) = object(PLATFORM_NODES, 0) else { mind::println!("[INIT] PLATFORM NODES NOT READ"); return found };
    let Some((header, records)) = mind::nodes::read(table.1.as_slice()) else { mind::println!("[INIT] PLATFORM NODES: A SHORT TABLE, NOT READ"); done(table); return found };
    let mut other_console = FixedBuf::<{ NODE_COMPATIBLE }>::new();
    for (index, node) in records.enumerate() {
        let first = |at: &mut Option<usize>| { if at.is_none() { *at = Some(index); } };
        match node.compatible() {
            b"arm,pl011" | b"arm,sbsa-uart" if node.flags & NODE_CONSOLE != 0 => first(&mut found.console),
            name if found.rtc.is_none() && mind::nodes::RTCS.iter().any(|r| r.as_bytes() == name) => {
                found.rtc = mind::nodes::RTCS.iter().find(|r| r.as_bytes() == name).map(|&r| (index, r, false));
            }
            b"arm,pl061" => first(&mut found.pl061),
            b"brcm,bcm2711-gpio" => first(&mut found.bcm2711),
            b"mind,tpm2" => first(&mut found.tpm),
            b"allwinner,sun50i-h616-mmc" | b"allwinner,sun50i-h5-mmc" | b"allwinner,sun50i-a64-mmc" if found.mmc.is_none() => {
                found.mmc = SUNXI_MMC.iter().find(|name| name.as_bytes() == node.compatible()).map(|&name| (index, name));
            }
            SDIO_WIFI => first(&mut found.sdio),
            b"allwinner,sun50i-h5-emmc" => first(&mut found.emmc), // sunxi_mmc#1 (100004-KRN-0379)
            b"allwinner,sun50i-h616-emac0" => first(&mut found.emac),
            crate::emac_setup::H616_CCU | mind::nodes::H5_CCU => first(&mut found.ccu),
            crate::sunxi_codec_setup::CODEC if found.codec.is_none() => found.codec = Some((index, node.regs[0][0])),
            crate::sunxi_codec_setup::ANALOG_NODE => first(&mut found.codec_analog),
            crate::sunxi_codec_setup::DMA => first(&mut found.dma),
            crate::cir::H5_R_CCU => first(&mut found.r_ccu),
            crate::cir::H5_R_PINS => first(&mut found.r_pins),
            name if found.ir.is_none() && crate::cir::CIR.iter().any(|c| c.as_bytes() == name) => found.ir = crate::cir::CIR.iter().find(|c| c.as_bytes() == name).map(|&c| (index, c)),
            mind::nodes::H5_DE2_MIXER0 => first(&mut found.de2_mixer),
            name if mind::nodes::H616_DISPLAY.iter().any(|&(c, _, _)| c == name) => {
                if let Some(k) = mind::nodes::H616_DISPLAY.iter().position(|&(c, _, _)| c == name) { first(&mut found.h616_display[k]); }
            }
            mind::nodes::H3_TCON_TV => first(&mut found.tcon_tv),
            crate::emac_setup::H616_PINS => first(&mut found.pins),
            crate::emac_setup::H616_SYSCON => first(&mut found.syscon),
            name if node.flags & NODE_CONSOLE != 0 => { let _ = core::fmt::Write::write_str(&mut other_console, core::str::from_utf8(name).unwrap_or("?")); }
            name if SUNXI_EHCI.contains(&name) => { if let Some(free) = found.ehci.iter_mut().find(|e| e.is_none()) { *free = Some((index, false)); } }
            _ => {}
        }
    }
    // Whether each EHCI's page holds only its own USB block's registers (its OHCI's, the PHY's pmuN): then it is asked for whole.
    let records = || mind::nodes::read(table.1.as_slice()).map(|(_, records)| records);
    for (index, whole) in found.ehci.iter_mut().flatten() {
        let Some(page) = records().and_then(|mut all| all.nth(*index)).map(|n| n.regs[0][0] & !0xFFF) else { continue };
        *whole = records().is_some_and(|all| all.enumerate().filter(|(i, n)| i != index && n.regs[..n.reg_count as usize].iter().any(|&[base, size]| size != 0 && base < page + 0x1000 && base + size > page))
            .all(|(_, n)| mind::nodes::usb_block(n.compatible())));
    }
    // Whether the RTC's page holds no other registers but an R_INTC's: then it is asked for whole (the H5's).
    if let Some((index, _, whole)) = found.rtc.as_mut() {
        let page = records().and_then(|mut all| all.nth(*index)).map(|n| n.regs[0][0] & !0xFFF);
        *whole = page.is_some_and(|page| records().is_some_and(|all| all.enumerate().filter(|(i, n)| i != index && n.regs[..n.reg_count as usize].iter().any(|&[base, size]| size != 0 && base < page + 0x1000 && base + size > page))
            .all(|(_, n)| mind::nodes::rtc_sharer(n.compatible()))));
    }
    // A missing tree is normal on ACPI. Failure to map a supplied tree must not enable NVMe writes.
    let tree = match platform::cap(PLATFORM_DEVICE_TREE, 0, 0) {
        Ok(slot) => map_object(slot),
        Err(mind::sys::Error::NotFound) => { found.nvme = crate::nvme_policy::Policy::Normal; None }
        Err(_) => None,
    };
    if let Some(tree) = tree {
        if let Some(t) = crate::fdt::Tree::open(tree.1.as_slice()) {
            if cfg!(target_arch = "aarch64") { found.nvme = crate::nvme_policy::Policy::from_tree(&t, link); }
            found.dwc3 = crate::dwc3_platform::find(&t, table.1.as_slice());
            found.cpu_clock = match crate::sunxi_cpu_clock::find(&t, table.1.as_slice()) {
                Ok(binding) => Some(binding),
                Err(crate::sunxi_cpu_clock::Refusal::Board) => None,
                Err(why) => { mind::println!("[INIT] THE CPUS' CLOCK NOT READ: THE {:?} IS NOT IN THE TABLE WITH ITS RANGE", why); None }
            };
            found.a733_ehci = crate::a733_usb::find(&t, table.1.as_slice());
            found.a733_gmac = match crate::a733_gmac::find(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] A733 GMAC BINDING REFUSED: {}", reason); None }
            };
            found.a733_npu = match crate::a733_npu::find(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] A733 NPU BINDING REFUSED: {}", reason); None }
            };
            if let Some(b) = found.a733_npu { for node in crate::a733_npu::kept_by_init(&b) { keep_for_init(node); } }
            found.a733_ve = match crate::a733_ve::find(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] A733 VIDEO ENGINE BINDING REFUSED: {}", reason); None }
            };
            if let Some(b) = found.a733_ve { for node in crate::a733_ve::kept_by_init(&b) { keep_for_init(node); } }
            found.a733_mmc = crate::a733_mmc::find(&t, table.1.as_slice());
            if let Some(binding) = found.a733_mmc { found.mmc = Some((binding.sd, crate::a733_mmc::COMPATIBLE)); }
            found.a733_sdio = crate::a733_sdio::find(&t, table.1.as_slice());
            found.jr510 = crate::jr510_nodes::find(&t, table.1.as_slice());
            match crate::jr510_gauge::discover(&t, table.1.as_slice()) {
                Ok(Some(n)) => found.jr510_meter = Some(n),
                Ok(None) => (),
                Err(reason) => mind::println!("[INIT] JR510 GAUGE REFUSED: {}", reason),
            }
            found.twi = match crate::sunxi_twi_nodes::find(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] I2C BUS BINDING REFUSED: {}", reason); None }
            };
            found.a733_twi = match crate::a733_twi::find(&t, table.1.as_slice()) {
                Ok(Some(binding)) if found.twi.is_none() && found.rtc.is_none() => Some(binding),
                Ok(Some(_)) => {
                    found.twi = None;
                    mind::println!("[INIT] A733 R_TWI2 BINDING REFUSED, CONFLICTING BUS OR RTC");
                    None
                }
                Ok(None) => None,
                Err(reason) => { mind::println!("[INIT] A733 R_TWI2 BINDING REFUSED, {}", reason); None }
            };
            if t.at_path(b"/").is_some_and(|r| r.compatible(&["arm,sun60iw2p1"])) {
                found.a733_de = crate::a733_mmc::node(&t, table.1.as_slice(), crate::a733_display::DE_COMPATIBLE, crate::a733_display::DE_BASE, crate::a733_display::DE_SIZE);
                found.a733_hdmi = crate::a733_mmc::node(&t, table.1.as_slice(), crate::a733_display::HDMI_COMPATIBLE, crate::a733_display::HDMI_BASE, crate::a733_display::HDMI_SIZE);
                found.a733_tcon_tv = crate::a733_mmc::node(&t, table.1.as_slice(), crate::a733_display::TCON_TV_COMPATIBLE, crate::a733_display::TCON_TV_BASE, crate::a733_display::TCON_TV_SIZE);
            }
            found.a733_pmic_twi = match crate::a733_twi::find_pmic(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] A733 S_TWI0 BINDING REFUSED, {}", reason); None }
            };
            found.a733_audio = match crate::a733_audio::find(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] A733 AUDIO BINDING REFUSED: {}", reason); None }
            };
            found.spi = match crate::sunxi_spi_nodes::find(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] SPI BUS BINDING REFUSED: {}", reason); None }
            };
            found.ths = match crate::sunxi_ths_nodes::find(&t, table.1.as_slice()) {
                Ok(binding) => binding,
                Err(reason) => { mind::println!("[INIT] THERMAL SENSOR BINDING REFUSED: {}", reason); None }
            };
            if let Some(b) = found.ths { for node in crate::sunxi_ths_nodes::kept_by_init(&b) { keep_for_init(node); } }
            found.a733_cpu_clock = match crate::a733_cpu_clock::find(&t, table.1.as_slice()) {
                Ok(node) => Some(node),
                Err(crate::a733_cpu_clock::Refusal::Board) => None,
                Err(why) => { mind::println!("[INIT] THE A733'S CPU CLOCKS NOT READ: THE {:?} IS NOT IN THE TABLE WITH ITS RANGE", why); None }
            };
            jr510_refusals(&found.jr510, table.1.as_slice());
            for node in found.a733_ehci.into_iter().flatten() {
                if let Some(free) = found.ehci.iter_mut().find(|e| e.is_none()) { *free = Some((node, true)); }
            }
        }
        done(tree);
    }
    done(table);
    let at = |n: Option<usize>| n.map_or(-1, |i| i as i64);
    // Each EHCI found, up to usb_host's four (100004-KRN-0314); -1 when there is none.
    let ehci = Each(&found.ehci);
    mind::println!("[INIT] PLATFORM NODES: {}{}; CONSOLE {}, RTC {}, PL061 {}, BCM2711 GPIO {}, TPM {}, MMC {}, EHCI{}, SDIO {}, EMAC {}, CCU {}, CODEC {}, IR {}, DE2 {}, H616 DISPLAY {} OF {} (-1: NONE)", header.count, if header.left_out > 0 { " AND MORE LEFT OUT" } else { "" },
        at(found.console), at(found.rtc.map(|(node, _, _)| node)), at(found.pl061), at(found.bcm2711), at(found.tpm), at(found.mmc.map(|(node, _)| node)), ehci, at(found.sdio), at(found.emac), at(found.ccu), at(found.codec.map(|(node, _)| node)), at(found.ir.map(|(node, _)| node)), at(found.de2_mixer), found.h616_display.iter().flatten().count(), found.h616_display.len());
    let j = found.jr510;
    if j.sd_host.is_some() || j.dwc2.is_some() || j.spmi.is_some() || j.ssi1.is_some() || j.gpio.is_some() || j.dsi.is_some() || j.refused_count > 0 {
        mind::println!("[INIT] JR510 NODES: SD HOST {}, DWC2 {}{}, SPMI {}, SSI1 {}, GPIO {}, DSI {}; {} REFUSED (-1: NONE)", at(j.sd_host), at(j.dwc2),
            if j.dwc2_host_ready { " (SET UP FOR THE HOST BY U-BOOT)" } else { "" }, at(j.spmi), at(j.ssi1), at(j.gpio), at(j.dsi), j.refused_count);
    }
    if !other_console.as_str().is_empty() { mind::println!("[INIT] THE CONSOLE ({}) STAYS THE KERNEL'S: THE SHELL'S SERIAL CONSOLE DRIVES A PL011 ONLY", other_console.as_str()); }
    found
}

// The nodes init never lends nor writes, bit n for node n (100005-KRN-0361: the JR510's eMMC host, on any board).
static NEVER_LENT: [core::sync::atomic::AtomicU64; 2] = [core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0)];

static KEPT: [core::sync::atomic::AtomicU64; 2] = [core::sync::atomic::AtomicU64::new(0), core::sync::atomic::AtomicU64::new(0)];
fn keep_for_init(node: usize) { if node < 128 { KEPT[node / 64].fetch_or(1 << (node % 64), core::sync::atomic::Ordering::Relaxed); } }
/// Whether init writes node `node` itself and lends it to no service (178-KRN-0341, 205-KRN-0477: the PCK-600 and R_CCU of the A733's NPU and video engine).
pub fn kept_by_init(node: usize) -> bool {
    node < 128 && KEPT[node / 64].load(core::sync::atomic::Ordering::Relaxed) & (1 << (node % 64)) != 0
}

/// Whether init may never lend or write node `node`.
pub fn never_lent(node: usize) -> bool {
    node < 128 && NEVER_LENT[node / 64].load(core::sync::atomic::Ordering::Relaxed) & (1 << (node % 64)) != 0
}

// One line for each JR510 node refused, before any grant (100005-KRN-0361); the nodes never lent are kept for the grants.
fn jr510_refusals(j: &crate::jr510_nodes::Nodes, table: &[u8]) {
    use crate::jr510_nodes::Refusal;
    NEVER_LENT[0].store(j.never as u64, core::sync::atomic::Ordering::Relaxed);
    NEVER_LENT[1].store((j.never >> 64) as u64, core::sync::atomic::Ordering::Relaxed);
    for &(node, why) in j.refused.iter().flatten() {
        let record = mind::nodes::read(table).and_then(|(_, mut r)| r.nth(node));
        let name = record.as_ref().map_or("?", |r| core::str::from_utf8(r.compatible()).unwrap_or("?"));
        let base = record.as_ref().map_or(0, |r| r.regs[0][0]);
        let reason = match why {
            Refusal::Emmc => "A RANGE SHARES THE EMMC HOST'S PAGE (0x34458000): NEVER LENT NOR WRITTEN",
            Refusal::Board => "THE TREE'S ROOT IS NOT xiaomi,frost jlq,jr510",
            Refusal::Compatible => "ITS COMPATIBLE STRINGS ARE NOT THE BOARD'S",
            Refusal::Ranges => "ITS RANGES ARE NOT THE BOARD'S",
            Refusal::Status => "ITS STATUS IS NOT \"okay\"",
            Refusal::Neighbour => "ANOTHER NODE SHARES ITS PAGE",
            Refusal::Second => "ONE OF ITS KIND IS BOUND ALREADY",
        };
        mind::println!("[INIT] JR510: NODE {} ({} AT {:#x}) REFUSED: {}", node, name, base, reason);
    }
    let more = j.refused_count.saturating_sub(j.refused.len());
    if more > 0 { mind::println!("[INIT] JR510: {} MORE NODES REFUSED", more); }
}

struct UsbRegisters(Mapping);
impl crate::dwc3_platform::Registers for UsbRegisters {
    fn read(&mut self, offset: usize) -> Option<u32> {
        (offset % 4 == 0 && offset.checked_add(4).is_some_and(|n| n <= self.0.len())).then(|| unsafe { core::ptr::read_volatile((self.0.address() + offset) as *const u32) })
    }
    fn write(&mut self, offset: usize, value: u32) -> bool {
        if offset % 4 != 0 || !offset.checked_add(4).is_some_and(|n| n <= self.0.len()) { return false; }
        unsafe { core::ptr::write_volatile((self.0.address() + offset) as *mut u32, value); }
        true
    }
    fn wait(&mut self) { mind::time::sleep(1); }
}

pub fn halt_dwc3(slot: usize) -> bool {
    Mapping::new(slot).is_ok_and(|map| crate::dwc3_platform::halt(&mut UsbRegisters(map)))
}

pub fn halt_a733_usb(slot: usize) -> bool {
    Mapping::new(slot).is_ok_and(|map| crate::a733_usb::halt(&mut UsbRegisters(map)))
}

pub fn halt_a733_gmac(slot: usize) -> bool {
    Mapping::new(slot).is_ok_and(|map| crate::a733_gmac::halt(&mut UsbRegisters(map)))
}

pub fn halt_a733_npu(slot: usize) -> bool {
    Mapping::new(slot).is_ok_and(|map| crate::a733_npu::halt(&mut UsbRegisters(map)))
}

pub fn halt_a733_ve(slot: usize) -> bool {
    use crate::a733_ve::Picture;
    // Said before the reset: should it hang the machine, the log ends with its cause.
    Mapping::new(slot).is_ok_and(|map| crate::a733_ve::halt(&mut UsbRegisters(map), |picture| match picture {
        Picture::Ended(ms) => mind::println!("[INIT] A733 VIDEO ENGINE: THE PICTURE IN WORK ENDED AFTER {ms} MS"),
        Picture::Stuck => mind::println!("[INIT] A733 VIDEO ENGINE: A PICTURE IN WORK FOR 100 MS, TAKEN FOR STUCK: RESET"),
    }))
}

/// The POCO C40's DWC2 halted by its core soft reset (100005-DRV-0151): before it is lent, and when usb_host stops.
pub fn halt_dwc2(slot: usize) -> bool {
    use crate::dwc3_platform::Registers;
    let Ok(map) = Mapping::new(slot) else { return false };
    let io = core::cell::RefCell::new(UsbRegisters(map));
    crate::jr510_nodes::halt_dwc2(|at| io.borrow_mut().read(at), |at, v| io.borrow_mut().write(at, v), || { mind::time::sleep(1); })
}

/// Whether a DMA region lies wholly below 4 GiB, as a 32-bit controller reaches it (the A733's USB, the DWC2).
pub fn a733_usb_dma_fits(dma: usize, bytes: usize) -> bool {
    mind::mem::dma_physical(dma).is_ok_and(|base| crate::dwc3_platform::dma_fits(base, bytes, false))
}

pub fn dwc3_dma_fits(bar: usize, dma: usize, bytes: usize) -> bool {
    use crate::dwc3_platform::{self, Registers};
    let (Ok(map), Ok(base)) = (Mapping::new(bar), mind::mem::dma_physical(dma)) else { return false };
    UsbRegisters(map).read(0x10).filter(|&v| v != u32::MAX).is_some_and(|hcc| dwc3_platform::dma_fits(base, bytes, hcc & 1 != 0))
}

/// Test only (100004-KRN-0464): the first two empty VirtIO nodes of QEMU's `virt`, which no driver is lent; the first is kept.
#[cfg(feature = "node-keep-test")]
pub fn keep_a_node() -> [usize; 2] {
    let table = platform::cap(PLATFORM_NODES, 0, 0).ok().and_then(map_object);
    let mut found = [usize::MAX; 2];
    if let Some((_, records)) = table.as_ref().and_then(|t| mind::nodes::read(t.1.as_slice())) {
        for (at, (index, _)) in records.enumerate().filter(|(_, n)| n.compatible() == b"virtio,mmio").take(2).enumerate() { found[at] = index; }
    }
    mind::println!("[INIT] NODE TEST: NODES {} AND {}, BEFORE: {:x?} {:x?}, KEPT {:?}, PAST THE LAST {:?}", found[0], found[1], platform::node_update(found[0], 0, 0, 0),
                   platform::node_update(found[1], 0, 0, 0), platform::cap(PLATFORM_NODE, found[0], 0).map(|slot| crate::cap_info(slot).0), platform::cap(PLATFORM_NODE, usize::MAX, 0).map(|_| ()));
    found
}
#[cfg(feature = "node-keep-test")]
pub fn kept_node_test(nodes: [usize; 2]) {
    mind::println!("[INIT] NODE TEST: AFTER: {:x?} {:x?}", platform::node_update(nodes[0], 0, 0, 0), platform::node_update(nodes[1], 0, 0, 0));
}
