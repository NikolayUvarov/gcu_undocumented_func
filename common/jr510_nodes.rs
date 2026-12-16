// The POCO C40's (JLQ JR510) nodes init may lend, from the tree our U-Boot passes (100005-KRN-0361, made by MOB).
// A node is bound only on its exact tuple: the root's compatible, the node's compatible, its ranges and `status = "okay"`;
// any other node with one of these compatibles is refused with one line before any grant. The eMMC host, which holds the
// phone's own firmware, is never lent: a node any of whose ranges shares its page is refused on every board, whatever
// its compatible, and init neither lends nor writes it.
#![allow(dead_code)]
use crate::{abi::{PlatformNode, NODE_MORE, PLATFORM_NODES_MAX}, fdt, nodes};

/// The root's compatible strings (tools/jr510_uboot/files/arch/arm/dts/jr510-frost.dts).
pub const BOARD: [&str; 2] = ["xiaomi,frost", "jlq,jr510"];
/// The eMMC host's page: never lent.
pub const EMMC_HOST: u64 = 0x3445_8000;
const PAGE: u64 = 0x1000;

/// One of the board's nodes: its compatible strings and its ranges, exactly as the tree must give them.
pub struct Tuple { pub compatible: &'static [&'static str], pub ranges: &'static [(u64, u64)] }
/// The microSD host (sd0), a Synopsys DWC MSHC, one page.
pub const SD_HOST: Tuple = Tuple { compatible: &["jlq,sdhci-jlq"], ranges: &[(0x3445_6000, 0x1000)] };
/// The USB controller, a DWC2 (HS OTG).
pub const DWC2: Tuple = Tuple { compatible: &["jlq,dwc2-usb", "snps,dwc2"], ranges: &[(0x3074_0000, 0x4_0000)] };
/// The property our U-Boot adds to the DWC2's node when it has set the controller up for the host role (its clock on,
/// out of reset, the PHY's VBUS-valid override off): without it the node is not lent, as a read of a gated core may hang.
pub const DWC2_HOST_READY: &str = "mind,usb-host";
/// The property our U-Boot adds instead when it has set the controller up for the device role (its clock on, out of
/// reset, the PHY's VBUS-valid forced on): its value is the phone's serial number, which the device gives the PC
/// (100005-DRV-0152). init then lends the node to `usb_serial`, the link's line.
pub const DWC2_GADGET_READY: &str = "mind,usb-gadget";
/// The longest serial number kept from the mark: letters and digits only.
pub const SERIAL_MAX: usize = 32;
/// The PMIC arbiter (Qualcomm's SPMI v5): core, chnls, obsrvr, intr, cnfg. The kernel's table keeps the first four.
pub const SPMI: Tuple = Tuple { compatible: &["qcom,spmi-pmic-arb"], ranges: &[(0x21c4_0000, 0x1100), (0x21e0_0000, 0x200_0000), (0x23e0_0000, 0x10_0000), (0x23f0_0000, 0xa_0000), (0x21c0_a000, 0x2_6000)] };
/// The touch panel's SPI controller (ssi1, a Synopsys SSI), one page (100005-KRN-0361, for DRV's nvt_ts).
pub const SSI1: Tuple = Tuple { compatible: &["jlq,jlq-spi"], ranges: &[(0x3410_2000, 0x1000)] };
/// The AP's GPIO block, one page: the touch panel's select (GPIO 65) and interrupt (GPIO 9).
pub const GPIO: Tuple = Tuple { compatible: &["jlq,jr510-gpio"], ranges: &[(0x3450_D000, 0x1000)] };
/// The DSI host (a DesignWare MIPI DSI), one page: pmic_keys writes the panel's backlight through its packet FIFO.
pub const DSI: Tuple = Tuple { compatible: &["jlq,dw-mipi-dsi"], ranges: &[(0x3062_0000, 0x1000)] };
/// The accelerometer's AP bus after the loader has set its pins and clock (100005-MOB-0046).
pub const I2C5: Tuple = Tuple { compatible: &["jlq,jr510-i2c5"], ranges: &[(0x3410_0000, PAGE)] };
pub const I2C5_HZ: u32 = 66_666_667;
/// The tuples, in the order `find` numbers them.
pub const TUPLES: [&Tuple; 7] = [&SD_HOST, &DWC2, &SPMI, &SSI1, &GPIO, &DSI, &I2C5];
/// The tuples whose page is lent alone: no other node's range may share it.
const ALONE: [usize; 5] = [0, 3, 4, 5, 6];
/// The level a short Power press lights the panel at (of 0x7FF): half of its range.
pub const BACKLIGHT_ON: u16 = 0x400;
/// The touch panel on ssi1 (a child: an address on the SPI bus, not the CPU's, so not in the kernel's table).
pub const PANEL: &str = "novatek,NVT-ts-spi";
/// The arbiter's ranges by index, as init lends them.
pub const SPMI_CORE: usize = 0;
pub const SPMI_CHANNELS: usize = 1;
pub const SPMI_OBSERVER: usize = 2;
/// Execution environment 0's observer channels: 512 of 0x80 bytes at the start of `obsrvr`.
pub const SPMI_OBSERVER_EE0: (usize, usize) = (0, 0x1_0000);

/// Why a node was not bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A range shares the eMMC host's page: never lent, whatever the node.
    Emmc,
    /// The tree's root is not the POCO C40's.
    Board,
    /// Its compatible strings are not exactly the tuple's.
    Compatible,
    /// Its ranges are not exactly the tuple's.
    Ranges,
    /// Its status is not "okay".
    Status,
    /// Another node's range shares its page.
    Neighbour,
    /// A node of the same kind was bound before it.
    Second,
}

pub const REFUSALS_MAX: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Nodes {
    pub wcn: Option<[usize; 7]>,
    pub i2c5: Option<usize>,
    pub sd_host: Option<usize>,
    pub dwc2: Option<usize>,
    pub spmi: Option<usize>,
    /// Whether the DWC2's node bears DWC2_HOST_READY (100005-DRV-0151).
    pub dwc2_host_ready: bool,
    /// Whether it bears DWC2_GADGET_READY and not DWC2_HOST_READY (100005-DRV-0152), and the serial number the mark
    /// gives, when it is letters and digits of SERIAL_MAX at most (else none).
    pub dwc2_gadget_ready: bool,
    /// One trusted USB bench session's host UTC in seconds since 1970 (100005-MOB-0061).
    pub bench_utc: Option<u32>,
    /// The pinned microSD loader selected autonomous boot on this handset (100005-MOB-0063).
    sd_autoboot: bool,
    /// A calibrated sample from U-Boot at handoff, separate from the USB session clock.
    pub pmic_utc: Option<u32>,
    pub dwc2_serial: [u8; SERIAL_MAX],
    pub dwc2_serial_len: usize,
    pub ssi1: Option<usize>,
    pub gpio: Option<usize>,
    pub dsi: Option<usize>,
    /// ssi1's input clock in Hz, from its `clock-frequency`, when ssi1 is bound and has the panel as an enabled child: U-Boot
    /// writes both only after it opened ssi1's clocks and set its pins (`mind_touch`). None: nvt_ts is not started.
    pub touch_hz: Option<u32>,
    /// The nodes init never lends nor writes, by index (bit n: node n).
    pub never: u128,
    /// The nodes refused, with why, in the table's order; past REFUSALS_MAX only counted.
    pub refused: [Option<(usize, Refusal)>; REFUSALS_MAX],
    pub refused_count: usize,
}

impl Nodes {
    /// Only an actual A/B boot honours the handoff. Live diagnostics still return to stock fastboot.
    pub fn autonomous_slot(&self, slot: u8) -> bool {
        self.sd_autoboot && matches!(u32::from(slot), crate::abi::BOOT_SLOT_A | crate::abi::BOOT_SLOT_B)
    }

    /// The serial number U-Boot's device mark gave; empty when none.
    pub fn serial(&self) -> &str { core::str::from_utf8(&self.dwc2_serial[..self.dwc2_serial_len.min(SERIAL_MAX)]).unwrap_or("") }
    pub fn never_lent(&self, node: usize) -> bool { node < PLATFORM_NODES_MAX && self.never & (1u128 << node) != 0 }
    fn refuse(&mut self, node: usize, why: Refusal) {
        if let Some(free) = self.refused.iter_mut().find(|r| r.is_none()) { *free = Some((node, why)); }
        self.refused_count += 1;
    }
    fn bound(&mut self, kind: usize) -> &mut Option<usize> {
        match kind { 0 => &mut self.sd_host, 1 => &mut self.dwc2, 2 => &mut self.spmi, 3 => &mut self.ssi1, 4 => &mut self.gpio, 5 => &mut self.dsi, _ => &mut self.i2c5 }
    }
}

fn ranges(node: &PlatformNode) -> &[[u64; 2]] { &node.regs[..(node.reg_count as usize).min(node.regs.len())] }

// Whether `[at, at + len)`, widened to whole pages as a page is lent, meets the page at `page`.
fn meets(at: u64, len: u64, page: u64) -> bool {
    if len == 0 { return false; }
    let start = at & !(PAGE - 1);
    let end = at.checked_add(len).map_or(u64::MAX, |e| e.checked_add(PAGE - 1).map_or(u64::MAX, |e| e & !(PAGE - 1)));
    start < page + PAGE && end > page
}

/// Whether any of the node's ranges shares the eMMC host's page.
pub fn touches_emmc(node: &PlatformNode) -> bool { ranges(node).iter().any(|&[at, len]| meets(at, len, EMMC_HOST)) }

// The tree's node the table's record came from: enabled, the same first compatible, the same first range.
fn tree_node<'a>(tree: &fdt::Tree<'a>, record: &PlatformNode) -> Option<fdt::Node<'a>> {
    let first = ranges(record).first().map(|&[a, l]| (a, l))?;
    tree.find(|n| n.depth() > 0 && n.enabled() && n.prop("compatible").and_then(|v| v.split(|&b| b == 0).next()) == Some(record.compatible()) && n.first_reg() == Some(first))
}

// Whether a property of NUL-ended strings is exactly `list`.
fn strings_are(value: Option<&[u8]>, list: &[&str]) -> bool {
    let Some(value) = value.and_then(|v| v.strip_suffix(&[0])) else { return false };
    value.split(|&b| b == 0).eq(list.iter().map(|s| s.as_bytes()))
}

// The tuple's check of one record, against the tree's node it came from.
fn check(tree: &fdt::Tree, record: &PlatformNode, tuple: &Tuple) -> Result<(), Refusal> {
    let node = tree_node(tree, record).ok_or(Refusal::Ranges)?;
    if !strings_are(node.prop("compatible"), tuple.compatible) { return Err(Refusal::Compatible); }
    let kept = tuple.ranges.len().min(record.regs.len());
    let table_ok = record.reg_count as usize == kept && ranges(record).iter().zip(tuple.ranges).all(|(&[a, l], &(b, m))| a == b && l == m)
        && (record.flags & NODE_MORE != 0) == (tuple.ranges.len() > kept);
    if !table_ok || !node.reg().is_some_and(|r| r.eq(tuple.ranges.iter().copied())) { return Err(Refusal::Ranges); }
    if node.string("status") != Some(b"okay") { return Err(Refusal::Status); }
    Ok(())
}

// I2C5 must have a unique handoff from the loader and a complete platform table before lending the bus.
fn check_i2c5(tree: &fdt::Tree, record: &PlatformNode, omitted: bool) -> Result<(), Refusal> {
    let root = tree.at_path(b"/").ok_or(Refusal::Board)?;
    if root.cells() != (2, 2) || root.props().filter(|(name, _)| *name == b"compatible").count() != 1 {
        return Err(Refusal::Board);
    }
    if omitted || record.flags != 0 || record.line_count != 0 { return Err(Refusal::Ranges); }
    let node = tree_node(tree, record).ok_or(Refusal::Ranges)?;
    if node.depth() != 1 || node.name() != b"i2c@34100000" || node.prop("reg").map(|p| p.len()) != Some(16)
        || node.has("interrupts") || node.has("interrupts-extended") { return Err(Refusal::Ranges); }
    if node.prop("status") != Some(b"okay\0") || node.u32("clock-frequency") != Some(I2C5_HZ) { return Err(Refusal::Status); }
    for key in ["compatible", "reg", "status", "clock-frequency"] {
        if node.props().filter(|(name, _)| *name == key.as_bytes()).count() != 1 { return Err(Refusal::Second); }
    }
    let mut count = 0usize;
    let valid = tree.walk(|n| {
        if (n.depth() == 1 && n.name() == node.name()) || n.string("compatible") == Some(I2C5.compatible[0].as_bytes()) {
            count += 1;
        }
        true
    });
    if !valid || count != 1 { return Err(Refusal::Second); }
    Ok(())
}

/// The JR510's nodes in the kernel's table, the nodes never lent, and the refusals.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Nodes {
    let mut found = Nodes::default();
    let Some((header, records)) = nodes::read(table) else { return found };
    let board = tree.at_path(b"/").is_some_and(|r| strings_are(r.prop("compatible"), &BOARD));
    if board { found.wcn = passive_wcn(tree, table); }
    let all = || nodes::read(table).map(|(_, r)| r).into_iter().flatten().enumerate();
    for (index, record) in records.enumerate() {
        if touches_emmc(&record) {
            if index < PLATFORM_NODES_MAX { found.never |= 1u128 << index; }
            found.refuse(index, Refusal::Emmc);
            continue;
        }
        let Some(kind) = TUPLES.iter().position(|t| t.compatible[0].as_bytes() == record.compatible()) else { continue };
        let verdict = if !board { Err(Refusal::Board) } else { check(tree, &record, TUPLES[kind]) }
            .and_then(|()| {
                if kind == 6 { check_i2c5(tree, &record, header.left_out != 0)?; }
                // No other node may share an exclusively lent page.
                let page = record.regs[0][0];
                let shared = ALONE.contains(&kind) && all().any(|(i, n)| i != index && ranges(&n).iter().any(|&[a, l]| meets(a, l, page)));
                if shared { Err(Refusal::Neighbour) } else { Ok(()) }
            })
            .and_then(|()| if found.bound(kind).is_some() { Err(Refusal::Second) } else { Ok(()) });
        match verdict { Ok(()) => *found.bound(kind) = Some(index), Err(why) => found.refuse(index, why) }
        if kind == 1 && found.dwc2 == Some(index) {
            let node = tree_node(tree, &record);
            found.dwc2_host_ready = node.as_ref().is_some_and(|n| n.prop(DWC2_HOST_READY).is_some());
            let gadget = node.as_ref().and_then(|n| n.prop(DWC2_GADGET_READY));
            found.dwc2_gadget_ready = gadget.is_some() && !found.dwc2_host_ready;
            if found.dwc2_gadget_ready {
                found.bench_utc = node.as_ref().and_then(|n| n.prop("mind,bench-utc"))
                    .and_then(|v| v.try_into().ok()).map(u32::from_be_bytes)
                    .filter(|s| (1_767_225_600..4_102_444_800).contains(s));
            }
            // The serial number: a NUL-ended string of letters and digits, SERIAL_MAX at most.
            let serial = gadget.filter(|_| found.dwc2_gadget_ready).and_then(|v| v.strip_suffix(&[0]))
                .filter(|v| !v.is_empty() && v.len() <= SERIAL_MAX && v.iter().all(u8::is_ascii_alphanumeric));
            if let Some(serial) = serial { found.dwc2_serial[..serial.len()].copy_from_slice(serial); found.dwc2_serial_len = serial.len(); }
        }
    }
    if board && found.sd_host.is_some() && found.spmi.is_some() && found.bench_utc.is_none() {
        if let Some(chosen) = tree.at_path(b"/chosen") {
            found.sd_autoboot = chosen.prop("mind,sd-autoboot").is_some_and(|v| v.is_empty());
            if found.sd_autoboot {
                found.pmic_utc = chosen.prop("mind,pmic-utc").and_then(|v| v.try_into().ok()).map(u32::from_be_bytes)
                    .filter(|s| (1_767_225_600..4_102_444_800).contains(s));
            }
        }
    }
    found.touch_hz = found.ssi1.and_then(|index| touch_clock(tree, table, index));
    found
}

/// Stops the DWC2's DMA before its region is lent or reused: the core soft reset ends every channel's transfer
/// (100005-DRV-0151). False when it does not read as a DWC2, with nothing written, or when the reset does not end
/// within 20 waits. `read` and `write` reach the node's range; `wait` lets a millisecond pass.
pub fn halt_dwc2(mut read: impl FnMut(usize) -> Option<u32>, mut write: impl FnMut(usize, u32) -> bool, mut wait: impl FnMut()) -> bool {
    const GRSTCTL: usize = 0x10; const GSNPSID: usize = 0x40; const CSFTRST: u32 = 1; const CSFTRST_DONE: u32 = 1 << 29;
    let Some(id) = read(GSNPSID) else { return false };
    if !matches!(id & 0xFFFF_F000, 0x4F54_2000 | 0x4F54_3000 | 0x4F54_4000) || !write(GRSTCTL, CSFTRST) { return false; }
    for _ in 0..20 {
        let Some(r) = read(GRSTCTL) else { return false };
        // From 4.20a the reset's end is CSFTRST_DONE, cleared by writing it; before, CSFTRST clears itself.
        if id & 0xFFFF >= 0x420A { if r & CSFTRST_DONE != 0 { return write(GRSTCTL, (r & !CSFTRST) | CSFTRST_DONE); } } else if r & CSFTRST == 0 { return true; }
        wait();
    }
    false
}

// ssi1's `clock-frequency` (1 to 800 MHz) when its tree node has the panel as an enabled child.
fn touch_clock(tree: &fdt::Tree, table: &[u8], index: usize) -> Option<u32> {
    let record = nodes::read(table)?.1.nth(index)?;
    let node = tree_node(tree, &record)?;
    let panel = tree.find(|n| n.is_child_of(&node) && n.enabled() && strings_are(n.prop("compatible"), &[PANEL]));
    panel.and(node.u32("clock-frequency")).filter(|hz| (1_000_000..=800_000_000).contains(hz))
}

// Private input, with Live or slot policy enforced by init. The last range is private input consumed by init (100005-KRN-0383).
pub const WCN: [(&str, u64, u64); 7] = [
    ("qcom,rpm-msg-ram", 0x245f0000, 0x7000),
    ("qcom,smem", 0x88300000, 0x200000),
    ("syscon", 0x24d10000, 0x1000),
    ("jlq,jr510-apcs-global", 0x3450e000, 0x1000),
    ("mind,jr510-wlan-msa", 0x88700000, 0x200000),
    ("qcom,icnss", 0x2c800000, 0x800000),
    ("mind,jr510-wcn-input-v1", 0xb8000000, 0xa00000),
];
pub const MODEM_OK: &str = "mind,modem-authenticated-v1";

fn passive_wcn(tree: &fdt::Tree, table: &[u8]) -> Option<[usize; 7]> {
    let (header, records) = nodes::read(table)?;
    if header.left_out != 0 || tree.at_path(b"/")?.cells() != (2, 2) { return None; }
    let mut matched = [usize::MAX; 7];
    for (index, record) in records.enumerate() {
        for (i, &(compatible, base, len)) in WCN.iter().enumerate() {
            let named = record.compatible() == compatible.as_bytes();
            let overlaps = ranges(&record).iter().any(|&[at, size]| at < base + len && at.saturating_add(size) > base);
            if !named && !overlaps { continue; }
            if matched[i] != usize::MAX || !named || record.flags != 0 || record.reg_count != 1 ||
                record.regs[0] != [base, len] || record.line_count != 0 { return None; }
            let node = tree_node(tree, &record)?;
            if node.depth() != 1 || node.prop("status") != Some(b"okay\0") ||
                !strings_are(node.prop("compatible"), &[compatible]) ||
                node.prop("reg")?.len() != 16 || node.first_reg() != Some((base, len)) ||
                node.has("interrupts") || node.has("interrupts-extended") { return None; }
            for key in ["compatible", "reg", "status", MODEM_OK] {
                let count = node.props().filter(|(name, _)| *name == key.as_bytes()).count();
                if count != usize::from(key != MODEM_OK || i == 5) { return None; }
            }
            if i == 5 && node.prop(MODEM_OK) != Some(&[][..]) { return None; }
            matched[i] = index;
        }
    }
    (!matched.contains(&usize::MAX)).then_some(matched)
}
