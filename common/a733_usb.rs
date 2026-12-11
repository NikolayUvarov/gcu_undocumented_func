// The A733's EHCI/OHCI pages, after the firmware's checked clock/PHY handoff (205-KRN-0343).
use crate::{abi::{PlatformNode, NODE_MORE}, dwc3_platform::Registers, fdt, nodes};

pub const HOSTS: [(&[u8], &[u8], u64); 2] = [
    (b"allwinner,sunxi-ehci0", b"allwinner,sunxi-ohci0", 0x04101000),
    (b"allwinner,sunxi-ehci1", b"allwinner,sunxi-ohci1", 0x04200000),
];

fn matches(node: &PlatformNode, name: &[u8], base: u64) -> bool {
    node.compatible() == name && node.flags & NODE_MORE == 0 && node.reg_count == 3
        && node.regs[..3] == [[base, 0xFFF], [0, 0x100], [0x04100000, 0x1000]]
}

/// The vendor binding is generic: qualify the board, exact ranges, companion and every page sharer.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> [Option<usize>; 2] {
    let mut found = [None; 2];
    if !tree.at_path(b"/").is_some_and(|r| r.compatible(&["arm,sun60iw2p1"])) { return found; }
    let Some((_, records)) = nodes::read(table) else { return found };
    for (index, record) in records.enumerate() {
        for (port, &(ehci, ohci, base)) in HOSTS.iter().enumerate() {
            if !matches(&record, ehci, base) { continue; }
            let enabled = tree.find(|n| n.prop("compatible").is_some_and(|v| v.split(|&b| b == 0).next() == Some(ehci))
                && (0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|p| p.enabled()))
                && n.reg().is_some_and(|r| r.eq([(base, 0xFFF), (0, 0x100), (0x04100000, 0x1000)]))).is_some();
            if !enabled { continue; }
            let mut companion = false;
            let shared = nodes::read(table).is_some_and(|(_, all)| all.enumerate().filter(|(i, n)| *i != index && n.regs[..n.reg_count as usize].iter()
                .any(|&[at, len]| len != 0 && at < base + 0x1000 && at.checked_add(len).is_none_or(|end| end > base)))
                .all(|(_, n)| { let own = matches(&n, ohci, base + 0x400); companion |= own; own }));
            if shared && companion { found[port] = Some(index); }
        }
    }
    found
}

/// Stop both controllers before their retained DMA can be cleared or granted to another instance.
pub fn halt(io: &mut impl Registers) -> bool {
    if io.read(0) != Some(0x01000010) || io.read(0x400) != Some(0x10) { return false; }
    let Some(command) = io.read(0x10).filter(|&v| v != u32::MAX) else { return false };
    // Quiesce schedules while RS still runs; a halted controller need not advance their status.
    if !io.write(0x18, 0) || !io.write(0x10, command & !0x70) { return false; }
    let mut idle = false;
    for _ in 0..20 {
        match io.read(0x14) {
            Some(v) if v != u32::MAX && (v & 0x1000 != 0 || v & 0xC000 == 0) => { idle = true; break; }
            None | Some(u32::MAX) => return false,
            _ => io.wait(),
        }
    }
    if !idle || !io.write(0x10, command & !0x71) { return false; }
    let mut stopped = false;
    for _ in 0..20 {
        match io.read(0x14) {
            Some(v) if v != u32::MAX && v & 0x1000 != 0 => { stopped = true; break; }
            None | Some(u32::MAX) => return false,
            _ => io.wait(),
        }
    }
    // OHCI software reset ends in USB Suspend (OpenHCI 1.0a, 6.2.3), with all lists disabled.
    if !stopped || !io.write(0x414, u32::MAX) || !io.write(0x404, 0) || !io.write(0x408, 1) { return false; }
    for _ in 0..20 {
        match io.read(0x408) {
            Some(v) if v != u32::MAX && v & 1 == 0 => return io.read(0x404).is_some_and(|c| c & 0x1FC == 0xC0),
            None | Some(u32::MAX) => return false,
            _ => io.wait(),
        }
    }
    false
}
