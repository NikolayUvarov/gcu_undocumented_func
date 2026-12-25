// Retained v300 outbound windows on the Orange Pi 4 Pro (205-PRT-0023).
use super::fdt::{self, Node, Tree};

pub const CCU: u32 = 0x0200_2000;
pub const DBI: u32 = 0x0600_0000;
pub const BAR: u32 = 0x2210_0000;
pub const ID: u32 = 0x5765_10ec;
pub const CLASS: u32 = 0x01_0802;

pub const CFG: u32 = 0x2000_0000;
const MEM: u32 = 0x2200_0000;
const RANGES: [u32; 21] = [
    0x800, 0, CFG, 0, CFG, 0, 0x0100_0000,
    0x8100_0000, 0, 0x2100_0000, 0, 0x2100_0000, 0, 0x0100_0000,
    0x8200_0000, 0, MEM, 0, MEM, 0, 0x0600_0000,
];

fn cells(n: &Node, name: &str, words: &[u32]) -> bool {
    let Some(raw) = n.prop(name) else { return false };
    raw.len() == 4 * words.len() && raw.chunks_exact(4).zip(words).all(|(b, v)| b == v.to_be_bytes())
}

fn unique(n: &Node, names: &[&str]) -> bool {
    names.iter().all(|name| n.props().filter(|(k, _)| *k == name.as_bytes()).count() == 1)
}

/// Reserve PCIe registers, not the other CCU clocks, against platform grants and masked writes.
pub fn owns(start: u64, end: u64) -> bool {
    let overlaps = |a, b| start < b && end > a;
    overlaps(0x0200_3380, 0x0200_3390) || overlaps(DBI as u64, 0x0648_0000) || overlaps(CFG as u64, 0x2800_0000)
}

// A single RAM page turns the whole 2 MiB identity block into Normal memory.
pub fn conflict(start: u64, size: u64, ram: bool) -> bool {
    if size == 0 { return false; }
    let Some(end) = start.checked_add(size) else { return true };
    let mask = if ram { 0x1f_ffff } else { 0xfff };
    owns(start & !mask, ((end - 1) | mask).saturating_add(1))
}

/// The Orange Pi 4 Pro's root exactly (KRN's review condition 2, 2026-12-16): no other sun60iw2p1 board takes this path.
pub fn board(tree: &Tree) -> bool {
    tree.at_path(b"/").and_then(|r| r.prop("compatible")) == Some(b"xunlong,orangepi-4-pro\0arm,sun60iw2p1\0".as_slice())
}

fn clocks(rc: &Node, ccu: &Node, ph: u32) -> bool {
    !matches!(ph, 0 | u32::MAX) && unique(ccu, &["compatible", "reg", "phandle", "#clock-cells", "#reset-cells"])
        && ccu.prop("compatible") == Some(b"allwinner,sun60iw2-ccu\0") && ccu.props().filter(|(k, _)| *k == b"status").all(|(_, v)| v == b"okay\0")
        && cells(ccu, "reg", &[0, CCU, 0, 0x2000]) && ccu.u32("#clock-cells") == Some(1) && ccu.u32("#reset-cells") == Some(1)
        && unique(rc, &["clock-names", "clocks", "reset-names", "resets"])
        && rc.prop("clock-names") == Some(b"pclk_aux\0pclk_slv\0its\0") && cells(rc, "clocks", &[ph, 0xe3, ph, 0xe4, ph, 0x32])
        && rc.prop("reset-names") == Some(b"pclk_rst\0pwrup_rst\0its\0") && cells(rc, "resets", &[ph, 0x59, ph, 0x5a, ph, 0])
}

/// An exact board binding, with no grant or physical address mapping.
#[derive(Debug)]
pub struct Host(());

pub fn bind(tree: &Tree) -> Option<Host> {
    let root = tree.at_path(b"/")?;
    let soc = tree.at_path(b"/soc@3000000")?;
    let rc = tree.at_path(b"/soc@3000000/pcie@6000000")?;
    let ccu = tree.at_path(b"/soc@3000000/ccu@2002000")?;
    let ph = ccu.u32("phandle")?;
    if !board(tree) || !clocks(&rc, &ccu, ph) { return None; }
    let mut count = [0usize; 3];
    let mut bad = false;
    fdt::reserved(tree, |a, len| bad |= conflict(a, len, false));
    if !tree.walk(|n| {
        let host = n.is_child_of(&soc) && n.name() == rc.name();
        let clock = n.is_child_of(&soc) && n.name() == ccu.name();
        count[0] += usize::from(n.is_child_of(&root) && n.name() == soc.name());
        count[1] += usize::from(host);
        count[2] += usize::from(clock);
        bad |= n.compatible(&["pci-host-ecam-generic"]) || n.has("dma-coherent")
            || (!host && n.compatible(&["allwinner,sunxi-pcie-v300-rc"]))
            || (!clock && (n.compatible(&["allwinner,sun60iw2-ccu"]) || n.u32("phandle") == Some(ph) || n.u32("linux,phandle") == Some(ph)));
        if !host && !clock {
            let ram = n.string("device_type") == Some(b"memory") || n.name().starts_with(b"memory@");
            if let Some(mut regs) = n.reg() {
                bad |= !unique(n, &["reg"]) || regs.any(|(a, len)| conflict(a, len, ram));
            }
        }
        !bad
    }) || bad || count != [1; 3] { return None; }
    let simple = |n: &Node| cells(n, "#address-cells", &[2]) && cells(n, "#size-cells", &[2])
        && unique(n, &["#address-cells", "#size-cells", "compatible"])
        && n.props().filter(|(k, _)| *k == b"status").all(|(_, v)| v == b"okay\0");
    if !simple(&root) || !simple(&soc) || root.prop("compatible")? != b"xunlong,orangepi-4-pro\0arm,sun60iw2p1\0"
        || soc.prop("compatible")? != b"simple-bus\0" || !unique(&soc, &["ranges"]) || !soc.prop("ranges")?.is_empty()
        || !unique(&rc, &["compatible", "status", "device_type", "reg-names", "reg", "ranges", "#address-cells",
            "#size-cells", "num-lanes", "max-link-speed", "bus-range", "linux,pci-domain", "busno"])
        || rc.prop("compatible")? != b"allwinner,sunxi-pcie-v300-rc\0" || rc.prop("status")? != b"okay\0"
        || rc.prop("device_type")? != b"pci\0" || rc.prop("reg-names")? != b"dbi\0"
        || !cells(&rc, "reg", &[0, DBI, 0, 0x0048_0000]) || !cells(&rc, "ranges", &RANGES)
        || !cells(&rc, "#address-cells", &[3]) || !cells(&rc, "#size-cells", &[2])
        || !cells(&rc, "bus-range", &[0, 255]) || !cells(&rc, "linux,pci-domain", &[0]) || !cells(&rc, "busno", &[0])
        || !cells(&rc, "num-lanes", &[1]) || !matches!(rc.u32("max-link-speed"), Some(1 | 3))
        || [&root, &soc, &rc].iter().any(|n| n.prop("dma-coherent").is_some() || n.prop("dma-ranges").is_some()) {
        return None;
    }
    Some(Host(()))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Controller {
    pub id: u32,
    pub bar: u32,
    pub command: u16,
}

/// Reads are relative to the CCU, DBI or the first page of the single CFG0 window. No enumeration by ECAM arithmetic.
pub trait Read {
    fn ccu(&mut self, offset: u32) -> Option<u32>;
    fn dbi(&mut self, offset: u32) -> Option<u32>;
    fn cfg0(&mut self, offset: u32) -> Option<u32>;
}

fn window(io: &mut impl Read, index: u32, expected: [u32; 7]) -> Option<()> {
    for (i, v) in expected.iter().enumerate() {
        if io.dbi(0x30_0000 + 0x200 * index + 4 * i as u32)? != *v { return None; }
    }
    Some(())
}

pub fn link(io: &mut impl Read) -> Option<()> {
    let status = io.dbi(0x40_0e0c)?;
    (status != u32::MAX && status & 3 == 3).then_some(())
}

/// Whether nothing behind the host can master: its bus gates or resets closed, or the link down (condition 2).
/// Some(true) only on reads that answered; a fault is None, which keeps the firmware's memory.
pub fn quiet(io: &mut impl Read) -> Option<bool> {
    for (offset, mask) in [(0x1380, 1 << 31), (0x1384, 1 << 31), (0x138c, 3 << 16)] {
        let value = io.ccu(offset)?;
        if value != u32::MAX && value & mask != mask { return Some(true); }
    }
    let status = io.dbi(0x40_0e0c)?;
    Some(status != u32::MAX && status & 3 != 3)
}

impl Host {
    /// Observe the exact DXE handoff without changing link training, address translation or endpoint state.
    pub fn retained(&self, io: &mut impl Read) -> Option<Controller> {
        for (offset, mask) in [(0x1380, 1 << 31), (0x1384, 1 << 31), (0x138c, 3 << 16)] {
            let value = io.ccu(offset)?;
            if value == u32::MAX || value & mask != mask { return None; }
        }
        link(io)?;
        if io.dbi(0)? != 0xabcd_1f6d || io.dbi(0x18)? & 0xff_ffff != 0xff_0100 { return None; }
        window(io, 0, [4, 1 << 31, CFG, 0, 0x20ff_ffff, 0x0100_0000, 0])?;
        window(io, 1, [0, 1 << 31, MEM, 0, 0x27ff_ffff, MEM, 0])?;
        link(io)?;
        let id = io.cfg0(0)?;
        if id != ID || io.cfg0(8)? >> 8 != CLASS { return None; }
        let bar = io.cfg0(0x10)?;
        if bar != BAR | 4 || io.cfg0(0x14)? != 0 { return None; }
        let command = io.cfg0(4)?;
        if command == u32::MAX || command & 7 != 6 { return None; }
        link(io)?;
        Some(Controller { id, bar: bar & !15, command: command as u16 })
    }
}

/// Only the low half of the endpoint's PCI Command dword may change.
pub trait Endpoint: Read {
    fn command(&mut self, word: u16) -> Option<()>;
    fn nvme(&mut self, offset: u32) -> Option<u32>;
    fn observed(&mut self, state: &Status);
}

#[derive(Debug, PartialEq, Eq)]
pub struct Status { pub version: u32, pub cap_low: u32, pub cc: u32, pub csts: u32 }
impl Status {
    /// Disabled and not shutting down: CC.EN and CC.SHN clear, CSTS.RDY and CFS clear, SHST none or complete; NSSRO and
    /// PP are not states of the queues and are masked (KRN's review condition 4, 2026-12-16).
    pub fn idle(&self) -> bool { self.cc & 0xc001 == 0 && self.csts & 0x3 == 0 && matches!(self.csts >> 2 & 3, 0 | 2) }
}

/// The firmware's admin queues, ASQ and ACQ (64-bit each at +0x28 and +0x30), read through the parked BAR.
pub fn admin_queues(io: &mut impl Endpoint) -> Option<(u64, u64)> {
    let mut word = |at| io.nvme(at).filter(|v| *v != u32::MAX);
    let asq = word(0x28)? as u64 | (word(0x2c)? as u64) << 32;
    let acq = word(0x30)? as u64 | (word(0x34)? as u64) << 32;
    Some((asq, acq))
}

/// Whether both queues lie in the firmware's boot-services memory (types 3 and 4), which the pool takes only after the
/// park, or were never set (0); a queue in memory of another type may already be in the pool: the grant is refused (condition 1).
pub fn queues_kept(asq: u64, acq: u64, kind_at: impl Fn(u64) -> Option<u32>) -> bool {
    [asq, acq].into_iter().all(|at| at == 0 || matches!(kind_at(at), Some(3 | 4)))
}

fn status(io: &mut impl Endpoint) -> Option<Status> {
    let version = io.nvme(8)?;
    if matches!(version, 0 | u32::MAX) { return None; }
    let cap_low = io.nvme(0)?;
    if matches!(cap_low, 0 | u32::MAX) { return None; }
    let cc = io.nvme(0x14)?;
    if cc == u32::MAX { return None; }
    let csts = io.nvme(0x1c)?;
    if csts == u32::MAX { return None; }
    link(io)?;
    Some(Status { version, cap_low, cc, csts })
}

impl Controller {
    /// Stop mastering and INTx before the allocator can reclaim the firmware's queues.
    pub fn park(&self, io: &mut impl Endpoint) -> Option<()> {
        let word = self.command & !4 | 1 << 10;
        io.command(word)?;
        if io.cfg0(4)? as u16 != word { return None; }
        link(io)?;
        let state = status(io)?;
        io.observed(&state);
        state.idle().then_some(())
    }
}

pub fn cfg_offset(bus: u8, device: u8, function: u8, offset: u8) -> Option<u32> {
    ((bus, device, function) == (1, 0, 0)).then_some((offset & !3) as u32)
}

/// Command transitions from pci_control.rs only. Confirm the address again before enabling DMA.
pub fn transition(io: &mut impl Endpoint, value: u32) -> Option<()> {
    if value > u16::MAX as u32 || !matches!(value & 7, 0 | 2 | 6) { return None; }
    link(io)?;
    let current = io.cfg0(4)?;
    if current == u32::MAX || (current ^ value) & 0xfff8 != 0 || value & (1 << 10) == 0 { return None; }
    if value & 6 != 0 {
        if io.cfg0(0)? != ID || io.cfg0(8)? >> 8 != CLASS || io.cfg0(0x10)? != BAR | 4 || io.cfg0(0x14)? != 0 { return None; }
        if value & 4 != 0 && current & 4 == 0 {
            if current & 2 == 0 {
                let registers = (value as u16) & !4;
                io.command(registers)?;
                if io.cfg0(4)? as u16 != registers { return None; }
            }
            if !status(io)?.idle() { return None; }
        }
    }
    io.command(value as u16)
}
