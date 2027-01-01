#![allow(dead_code)]
// The platform's nodes (100000-KRN-0171): the devices outside PCI the kernel lends to drivers, read once at boot from the
// device tree or made from the ACPI tables, before the other CPUs start. PLATFORM_NODES copies the table out; PLATFORM_MMIO
// and PLATFORM_NODE_IRQ lend from it. A page that another node's registers share is lent to neither: the A64's four UARTs
// share one, the Bluetooth chip's among them. Shared by the kernel and the host tests.
use crate::abi::{PlatformNode, PlatformNodes, NODE_COMPATIBLE, NODE_LINES, NODE_MORE, NODE_REGS, PLATFORM_NODES_MAX};

const PAGE: u64 = 4096;

/// Whether a UEFI memory type is memory the firmware or the system uses, which no node's registers may be lent over
/// (801-KRN-0244): loader, boot and runtime code and data, conventional, unusable, ACPI reclaim and NVS, persistent and
/// unaccepted memory. Reserved (0) and memory-mapped I/O (11, 12) are not: firmware lists a device's registers as
/// either, the DEXP's Intel CRB TPM among them.
pub fn holds_ram(kind: u32) -> bool { matches!(kind, 1..=10 | 14 | 15) }

/// A node of an Allwinner USB block, whose EHCI, OHCI and PHY share register pages: what init lends whole (100004-KRN-0303).
pub fn usb_block(compatible: &[u8]) -> bool {
    compatible.starts_with(b"allwinner,") && [&b"-ehci"[..], b"-ohci", b"-usb-phy"].iter().any(|end| compatible.ends_with(end))
}

/// The H5's CCU, where init sets mmc1's module clock before it starts bcm_fmac (100004-KRN-0310).
pub const H5_CCU: &[u8] = b"allwinner,sun50i-h5-ccu";
/// SDMMC1_CLK_REG's masked write (MOB's values, the H5 manual's 4.3.4.22): PLL_PERIPH0(2X), N 1, M 12, so SCLK 100 MHz
/// and a 50 MHz card clock. The offset, the mask and the value.
pub const H5_MMC1_CLOCK: (usize, u32, u32) = (0x08C, 0x8303_000F, 0x8100_000B);
/// The H5's DE2 mixer 0 and TCON TV, on which sunxi_display flips U-Boot's scan-out (100004-KRN-0319, for DRV's
/// 100004-DRV-0125).
pub const H5_DE2_MIXER0: &[u8] = b"allwinner,sun8i-h3-de2-mixer-0";
pub const H3_TCON_TV: &[u8] = b"allwinner,sun8i-h3-tcon-tv";
/// The mixer's window lent: its first 16 KiB, GLB, BLD, OVL_V and OVL_UI channel 1; the scalers and post-processing stay out.
pub const DE2_MIXER_WINDOW: (usize, usize) = (0, 16 * 1024);
/// `a733_npu`'s one client (178-KRN-0470): the badge `init` gives it, and the slot `nnd` holds it in. The slot is empty on a
/// machine without that NPU, and without `npu-job` in `link.conf`.
pub const BADGE_NPU: u16 = 1;
pub const SLOT_NPU: usize = 4;
/// `sunxi_ve`'s one client (205-DRV-0186): the badge `init` gives it, and the slot `video_gw` holds it in, empty on a
/// machine without the A733's video engine.
pub const BADGE_PICTURE: u16 = 1;
pub const SLOT_PICTURE: usize = 4;
/// `sunxi_ve`'s pool: 1 MiB for a JPEG, then the largest picture, 1920x1088 at two bytes a pixel. The service does not
/// build with less than it uses (205-KRN-0477).
pub const PICTURE_POOL_BYTES: usize = 0x10_0000 + 1920 * 1088 * 2;
/// The back buffers of the GOP's frame in the driver's region; one is the least it takes.
pub const FLIP_BUFFERS: usize = 2;
/// The RTCs init starts `rtc` on, by the node's first compatible string (100004-KRN-0312, for 100004-MOB-0016).
pub const RTCS: [&str; 3] = ["arm,pl031", "allwinner,sun50i-h5-rtc", "allwinner,sun50i-h616-rtc"];

/// A node that may share an RTC's page, lent whole with it: an Allwinner R_INTC, which nothing in MIND Core drives (the
/// H5's at 0x01F00C00, 100004-KRN-0312).
pub fn rtc_sharer(compatible: &[u8]) -> bool { compatible.starts_with(b"allwinner,") && compatible.ends_with(b"-r-intc") }

/// The bits of register `offset` of an Allwinner pin bank (0x24 bytes: CFG0-3, DAT, DRV0-1, PULL0-1) that set pin `pin`:
/// its function nibble, its drive and pull pairs, and the whole data register, which the kernel writes for its status LED
/// (100004-KRN-0367).
pub fn sunxi_pin_bits(offset: usize, pin: usize) -> u32 {
    match offset {
        0x00 | 0x04 | 0x08 | 0x0C if offset / 4 == pin / 8 => 0xF << (pin % 8 * 4),
        0x10 => u32::MAX,
        0x14 | 0x18 | 0x1C | 0x20 if (offset - 0x14) / 4 % 2 == pin / 16 => 3 << (pin % 16 * 2),
        _ => 0,
    }
}

/// The divisor of a 16550 clocked at `clock` Hz for `rate` baud, the nearest, when the rate it gives is within 2 % of
/// `rate` (100004-KRN-0378): at 24 MHz, 13 for 115 200 and 1 for 1 500 000.
pub fn uart_divisor(clock: u32, rate: u32) -> Option<u16> {
    if rate == 0 { return None; }
    let divisor = ((clock as u64 + 8 * rate as u64) / (16 * rate as u64)).max(1);
    let actual = clock as u64 / (16 * divisor);
    (divisor <= 0xFFFF && actual.abs_diff(rate as u64) * 50 <= rate as u64).then_some(divisor as u16)
}

/// How a board's second UART opens (100004-KRN-0378, 205-KRN-0390). `clock`: the register that chooses its clock, the bits
/// that do, and what they read for the 24 MHz oscillator undivided. `writes`: each register read first and only its mask
/// changed (address, mask, value), in order: the bus gate and the reset, TX, RX, RTS and CTS (PG6 to PG9) at function 2,
/// and their pulls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecondOpen { pub clock: (u64, u32, u32), pub writes: [(u64, u32, u32); 5] }

/// The A733's CCU, by which `second_open` knows its registers from the H5's.
pub const A733_CCU: u64 = 0x0200_2000;

/// The H5's: APB2 (CCU + 0x058) source 1, N and M 0; gate CCU + 0x06C bit 17, reset CCU + 0x2D8 bit 17; pull-ups on PG7
/// and PG9, the inputs. The A733's: `apb-uart` (CCU + 0x538) source 0, M 0; CCU + 0xE04 bits 16 (reset) and 0 (gate); no
/// pull, as Linux has it.
pub fn second_open(ccu: u64, pio: u64) -> SecondOpen {
    if ccu == A733_CCU {
        let g = pio + 0x380;
        return SecondOpen { clock: (ccu + 0x538, 7 << 24 | 0x1F, 0),
            writes: [(ccu + 0xE04, 1 << 16, 1 << 16), (ccu + 0xE04, 1, 1), (g, 0xFF << 24, 0x22 << 24), (g + 0x04, 0xFF, 0x22), (g + 0x30, 0xFF << 12, 0)] };
    }
    let g = pio + 6 * 0x24;
    SecondOpen { clock: (ccu + 0x058, 3 << 24 | 3 << 16 | 0x1F, 1 << 24),
        writes: [(ccu + 0x06C, 1 << 17, 1 << 17), (ccu + 0x2D8, 1 << 17, 1 << 17), (g, 0xFF << 24, 0x22 << 24), (g + 0x04, 0xFF, 0x22),
            (g + 0x1C, 3 << 14 | 3 << 18, 1 << 14 | 1 << 18)] }
}

impl SecondOpen {
    /// Whether the clock's register reads the 24 MHz oscillator undivided.
    pub fn undivided(&self, config: u32) -> bool { config & self.clock.1 == self.clock.2 }
    /// The bits at `at` the kernel keeps once it opened the UART: those it wrote, and its clock's source and dividers.
    pub fn bits(&self, at: u64) -> u32 {
        self.writes.iter().filter(|w| w.0 == at).fold(if at == self.clock.0 { self.clock.1 } else { 0 }, |bits, w| bits | w.1)
    }
}

// The header right before the records, as PLATFORM_NODES hands them out.
#[repr(C)]
pub struct Nodes { header: PlatformNodes, list: [PlatformNode; PLATFORM_NODES_MAX] }

/// The H616's display blocks, which U-Boot's tree for the Zero 3 does not name (100004-KRN-0320, for DRV's
/// 100004-DRV-0122): the kernel adds them on a tree with the H616's CCU and none of them, at Jernej Skrabec's ranges,
/// with no line (the driver polls). The DE bus first, then the HDMI controller, its PHY, TCON TOP and TCON TV 0.
pub const H616_DISPLAY: [(&[u8], u64, u64); 5] = [
    (b"allwinner,sun50i-h616-de33", 0x0100_0000, 0x40_0000),
    (b"allwinner,sun50i-h616-dw-hdmi", 0x0600_0000, 0x1_0000),
    (b"allwinner,sun50i-h616-hdmi-phy", 0x0601_0000, 0x1_0000),
    (b"allwinner,sun50i-h616-tcon-top", 0x0651_0000, 0x1000),
    (b"allwinner,sun50i-h616-tcon-tv", 0x0651_5000, 0x1000),
];
const H616_CCU: &[u8] = b"allwinner,sun50i-h616-ccu";

impl Nodes {
    pub const fn new() -> Nodes { Nodes { header: PlatformNodes { count: 0, left_out: 0 }, list: [PlatformNode::EMPTY; PLATFORM_NODES_MAX] } }

    /// Adds H616_DISPLAY's nodes when the tree has the H616's CCU and none of them; how many were added.
    pub fn add_h616_display(&mut self) -> usize {
        let has = |nodes: &Self, name: &[u8]| nodes.iter().any(|n| n.compatible() == name);
        if !has(self, H616_CCU) || H616_DISPLAY.iter().any(|&(name, _, _)| has(self, name)) { return 0; }
        H616_DISPLAY.iter().filter(|&&(name, base, size)| self.add(name, 0, &[(base, size)], &[])).count()
    }

    pub fn count(&self) -> usize { self.header.count as usize }
    pub fn left_out(&self) -> usize { self.header.left_out as usize }
    pub fn get(&self, index: usize) -> Option<&PlatformNode> { self.list[..self.count()].get(index) }
    pub fn iter(&self) -> impl Iterator<Item = &PlatformNode> { self.list[..self.count()].iter() }

    /// Adds a node, its first NODE_REGS ranges and NODE_LINES lines (NODE_MORE when it has more, or `flags` says so);
    /// false when the table is full, the node counted as left out.
    pub fn add(&mut self, compatible: &[u8], flags: u32, regs: &[(u64, u64)], lines: &[u32]) -> bool {
        let count = self.count();
        if count == PLATFORM_NODES_MAX { self.header.left_out = self.header.left_out.saturating_add(1); return false; }
        let mut node = PlatformNode::EMPTY;
        let cut = compatible.len().min(NODE_COMPATIBLE);
        node.compatible[..cut].copy_from_slice(&compatible[..cut]);
        node.flags = flags | if regs.len() > NODE_REGS || lines.len() > NODE_LINES { NODE_MORE } else { 0 };
        for (slot, &(base, size)) in node.regs.iter_mut().zip(regs) { *slot = [base, size]; }
        for (slot, &line) in node.lines.iter_mut().zip(lines) { *slot = line; }
        node.reg_count = regs.len().min(NODE_REGS) as u8;
        node.line_count = lines.len().min(NODE_LINES) as u8;
        self.list[count] = node;
        self.header.count += 1;
        true
    }

    /// The pages of node `index`'s register range `reg`: the first page's address and the bytes to the end of the last.
    pub fn pages(&self, index: usize, reg: usize) -> Option<(u64, u64)> {
        let node = self.get(index)?;
        if reg >= node.reg_count as usize { return None; }
        let [base, size] = node.regs[reg];
        if size == 0 { return None; }
        let end = base.checked_add(size)?.checked_next_multiple_of(PAGE)?;
        let start = base & !(PAGE - 1);
        Some((start, end - start))
    }

    /// Another node with registers in the pages of node `index`'s range `reg`, if one has (its other ranges are its own).
    pub fn sharer(&self, index: usize, reg: usize) -> Option<usize> { self.sharers(index, reg).next() }

    /// Every other node with registers in the pages of node `index`'s range `reg`, in table order (100004-KRN-0303).
    pub fn sharers(&self, index: usize, reg: usize) -> impl Iterator<Item = usize> + '_ {
        let (start, end) = self.pages(index, reg).map_or((0, 0), |(start, bytes)| (start, start + bytes));
        self.iter().enumerate().filter(move |&(i, node)| i != index
            && node.regs[..node.reg_count as usize].iter().any(|&[base, size]| size != 0 && base < end && base.saturating_add(size) > start)).map(|(i, _)| i)
    }

    /// Line `n` of node `index`.
    pub fn line(&self, index: usize, n: usize) -> Option<u32> {
        let node = self.get(index)?;
        (n < node.line_count as usize).then(|| node.lines[n])
    }

    /// The table as PLATFORM_NODES hands it out: the header, then `count` records (no padding in either).
    pub fn as_bytes(&self) -> &[u8] {
        let bytes = core::mem::size_of::<PlatformNodes>() + self.count() * core::mem::size_of::<PlatformNode>();
        unsafe { core::slice::from_raw_parts(self as *const Nodes as *const u8, bytes) }
    }
}

/// The header and records of a table PLATFORM_NODES handed out (`bytes`, as mapped): None when it is shorter than its
/// header says.
pub fn read(bytes: &[u8]) -> Option<(PlatformNodes, impl Iterator<Item = PlatformNode> + '_)> {
    let head = core::mem::size_of::<PlatformNodes>();
    let size = core::mem::size_of::<PlatformNode>();
    if bytes.len() < head { return None; }
    let header = unsafe { core::ptr::read_unaligned(bytes.as_ptr() as *const PlatformNodes) };
    let count = (header.count as usize).min(PLATFORM_NODES_MAX);
    if bytes.len() < head + count * size { return None; }
    Some((header, (0..count).map(move |i| unsafe { core::ptr::read_unaligned(bytes[head + i * size..].as_ptr() as *const PlatformNode) })))
}
