// A733's platform xHCI binding and DMA stop, shared by init and host tests (205-KRN-0343).
use crate::{abi::NODE_MORE, fdt, nodes};

pub const ARGUMENTS: &str = "snps,dwc3 allwinner,sunxi-plat-dwc3";
pub const GCTL: usize = 0xC110;
pub const GSNPSID: usize = 0xC120;
const LIMIT: u64 = 0x10_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Host { pub index: usize, pub base: u64, pub bytes: u64, pub maximum_speed: Option<&'static str> }

/// The full node range must match the tree, an enabled host-only child of the named wrapper.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Option<Host> {
    let (_, records) = nodes::read(table)?;
    for (index, record) in records.enumerate() {
        if record.compatible() != b"snps,dwc3" || record.reg_count != 1 || record.flags & NODE_MORE != 0 { continue; }
        let [base, bytes] = record.regs[0];
        if base == 0 || base & 0xFFF != 0 || bytes < 0xD000 || bytes > LIMIT || bytes & 0xFFF != 0 || base.checked_add(bytes).is_none() { continue; }
        let valid = tree.find(|n| {
            n.compatible(&["snps,dwc3"]) && n.string("dr_mode") == Some(b"host")
                && n.parent().is_some_and(|p| p.compatible(&["allwinner,sunxi-plat-dwc3"]))
                && (1..=n.depth()).all(|d| n.ancestor(d).is_some_and(|p| p.enabled()))
                && n.reg().is_some_and(|mut r| r.next() == Some((base, bytes)) && r.next().is_none())
        });
        if let Some(node) = valid {
            let maximum_speed = match node.string("maximum-speed") {
                Some(b"low-speed") => Some("low-speed"),
                Some(b"full-speed") => Some("full-speed"),
                Some(b"high-speed") => Some("high-speed"),
                Some(b"super-speed") => Some("super-speed"),
                Some(b"super-speed-plus") => Some("super-speed-plus"),
                _ => None,
            };
            return Some(Host { index, base, bytes, maximum_speed });
        }
    }
    None
}

pub trait Registers {
    fn read(&mut self, offset: usize) -> Option<u32>;
    fn write(&mut self, offset: usize, value: u32) -> bool;
    fn wait(&mut self);
}

/// Refuse a gated, unidentified or non-host core before reading xHCI's operational registers.
pub fn operational(io: &mut impl Registers) -> Option<usize> {
    let id = io.read(GSNPSID)? >> 16;
    if !matches!(id, 0x5533 | 0x3331) || (io.read(GCTL)? >> 12) & 3 != 1 { return None; }
    let cap = io.read(0)?;
    let length = (cap & 0xFF) as usize;
    (cap != u32::MAX && (0x20..=0xFC).contains(&length) && length % 4 == 0).then_some(length)
}

/// Stop transfers before init clears a retained DMA region; a timeout leaves it untouched.
pub fn halt(io: &mut impl Registers) -> bool {
    let Some(op) = operational(io) else { return false };
    let Some(command) = io.read(op).filter(|&v| v != u32::MAX) else { return false };
    if !io.write(op, command & !(1 | 1 << 2 | 1 << 3)) { return false; }
    for _ in 0..20 {
        match io.read(op + 4) {
            Some(status) if status != u32::MAX && status & (1 | 1 << 11) == 1 => return true,
            None | Some(u32::MAX) => return false,
            _ => io.wait(),
        }
    }
    false
}

/// The complete allocation fits the controller's address width, without wrapping.
pub fn dma_fits(base: usize, bytes: usize, ac64: bool) -> bool {
    base != 0 && bytes != 0 && base.checked_add(bytes).is_some_and(|end| ac64 || end as u64 <= 1u64 << 32)
}
