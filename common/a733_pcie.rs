// Retained v300 outbound windows on the Orange Pi 4 Pro (205-PRT-0023).
use crate::fdt::{Node, Tree};

const CFG: u32 = 0x2000_0000;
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

/// An exact board binding, with no grant or physical address mapping.
#[derive(Debug)]
pub struct Host(());

pub fn bind(tree: &Tree) -> Option<Host> {
    let root = tree.at_path(b"/")?;
    let soc = tree.at_path(b"/soc@3000000")?;
    let rc = tree.at_path(b"/soc@3000000/pcie@6000000")?;
    let mut matches = 0;
    if !tree.walk(|n| {
        if n.compatible(&["allwinner,sunxi-pcie-v300-rc"]) { matches += 1; }
        true
    }) || matches != 1 { return None; }
    let simple = |n: &Node| cells(n, "#address-cells", &[2]) && cells(n, "#size-cells", &[2])
        && unique(n, &["#address-cells", "#size-cells", "compatible"])
        && n.props().filter(|(k, _)| *k == b"status").all(|(_, v)| v == b"okay\0");
    if !simple(&root) || !simple(&soc) || root.prop("compatible")? != b"xunlong,orangepi-4-pro\0arm,sun60iw2p1\0"
        || soc.prop("compatible")? != b"simple-bus\0" || !unique(&soc, &["ranges"]) || !soc.prop("ranges")?.is_empty()
        || !unique(&rc, &["compatible", "status", "device_type", "reg-names", "reg", "ranges", "#address-cells",
            "#size-cells", "num-lanes", "max-link-speed", "bus-range", "linux,pci-domain", "busno"])
        || rc.prop("compatible")? != b"allwinner,sunxi-pcie-v300-rc\0" || rc.prop("status")? != b"okay\0"
        || rc.prop("device_type")? != b"pci\0" || rc.prop("reg-names")? != b"dbi\0"
        || !cells(&rc, "reg", &[0, 0x0600_0000, 0, 0x0048_0000]) || !cells(&rc, "ranges", &RANGES)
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
}

/// Reads are relative to DBI or the first page of the single CFG0 window. No enumeration by ECAM arithmetic.
pub trait Read {
    fn dbi(&mut self, offset: u32) -> Option<u32>;
    fn cfg0(&mut self, offset: u32) -> Option<u32>;
}

fn window(io: &mut impl Read, index: u32, expected: [u32; 7]) -> Option<()> {
    for (i, v) in expected.iter().enumerate() {
        if io.dbi(0x30_0000 + 0x200 * index + 4 * i as u32)? != *v { return None; }
    }
    Some(())
}

fn link(io: &mut impl Read) -> Option<()> {
    let status = io.dbi(0x40_0e0c)?;
    (status != u32::MAX && status & 3 == 3).then_some(())
}

impl Host {
    /// Observe the exact DXE handoff without changing link training, address translation or endpoint state.
    pub fn retained(&self, io: &mut impl Read) -> Option<Controller> {
        link(io)?;
        if io.dbi(0)? != 0xabcd_1f6d || io.dbi(0x18)? & 0xff_ffff != 0xff_0100 { return None; }
        window(io, 0, [4, 1 << 31, CFG, 0, 0x20ff_ffff, 0x0100_0000, 0])?;
        window(io, 1, [0, 1 << 31, MEM, 0, 0x27ff_ffff, MEM, 0])?;
        link(io)?;
        let id = io.cfg0(0)?;
        if id != 0x5765_10ec || io.cfg0(8)? >> 8 != 0x01_0802 { return None; }
        let bar = io.cfg0(0x10)?;
        if bar != 0x2210_0004 || io.cfg0(0x14)? != 0 { return None; }
        let command = io.cfg0(4)?;
        if command == u32::MAX || command & 6 != 6 { return None; }
        link(io)?;
        Some(Controller { id, bar: bar & !15 })
    }
}
