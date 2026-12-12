// Exact A733 GMAC210 binding and qualified masked setup, shared with host models (205-KRN-0352).
use crate::{a733_mmc, abi::NODE_MORE, fdt, nodes};
pub const PROFILE: &str = "a733-gmac210";
pub const DMA_BYTES: usize = 266240;
pub const COMPATIBLE: &str = "allwinner,sunxi-gmac-210";
pub const RANGES: [[u64; 2]; 2] = [[0x04500000, 0x8000], [0x04508000, 0x1000]];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding { pub mac: usize, pub ccu: usize, pub pins: usize, pub address: Option<[u8; 6]> }

pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Option<Binding>, &'static str> {
    if !tree.at_path(b"/").is_some_and(|n| n.compatible(&["arm,sun60iw2p1"])) { return Ok(None); }
    let (_, records) = nodes::read(table).ok_or("NODE TABLE")?;
    let mut matches = records.enumerate().filter(|(_, n)| n.compatible() == COMPATIBLE.as_bytes());
    let Some((mac, record)) = matches.next() else { return Ok(None); };
    if matches.next().is_some() || record.flags & NODE_MORE != 0 || record.reg_count != 2 || record.regs[..2] != RANGES
        || record.line_count != 4 || record.lines[..4] != [172, 178, 173, 174] { return Err("MAC RANGES OR INTERRUPTS"); }
    let mut count = 0;
    let mut chosen = None;
    tree.walk(|n| {
        if n.compatible(&[COMPATIBLE]) && (0..=n.depth()).all(|d| n.ancestor(d).is_some_and(|p| p.enabled())) {
            count += 1; chosen = Some(*n);
        }
        true
    });
    if count != 1 { return Err("MAC NODE COUNT"); }
    let n = chosen.ok_or("MAC NODE")?;
    if !n.compatible(&["snps,dwmac-5.20"]) { return Err("MAC COMPATIBLE"); }
    if !n.parent().is_some_and(|p| p.cells() == (2, 2)) || !n.prop("reg").is_some_and(|p|
        p.len() == 32 && p.chunks_exact(8).zip(RANGES.into_iter().flatten()).all(|(v, want)| v == want.to_be_bytes())) {
        return Err("MAC TREE RANGES");
    }
    let phy = n.u32("phy-handle").and_then(|h| tree.by_phandle(h));
    if !phy.is_some_and(|p| p.enabled() && p.u32("reg") == Some(1) && p.compatible(&["ethernet-phy-ieee802.3-c22"]))
        || n.string("phy-mode") != Some(b"rgmii") || n.u32("tx-delay") != Some(12) || n.u32("rx-delay") != Some(10)
        || n.prop("aw,rgmii-clk-ext").is_none() || n.prop("aw,soc-phy-clk-en").is_none() {
        return Err("PHY OR RGMII PROFILE");
    }
    let address = match n.prop("local-mac-address") {
        None => None,
        Some(bytes) => {
            let a: [u8; 6] = bytes.try_into().map_err(|_| "MAC ADDRESS LENGTH")?;
            if a[0] & 1 != 0 || a == [0; 6] { return Err("MAC ADDRESS"); }
            Some(a)
        }
    };
    Ok(Some(Binding { mac, address,
        ccu: a733_mmc::node(tree, table, "allwinner,sun60iw2-ccu", 0x02002000, 0x2000).ok_or("CCU TUPLE")?,
        pins: a733_mmc::node(tree, table, "allwinner,sun60iw2-pinctrl", 0x02000000, 0x600).ok_or("PIN TUPLE")?,
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Ccu, Pins }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write { pub block: Block, pub offset: usize, pub mask: u32, pub value: u32, pub verify: u32 }
const fn write(block: Block, offset: usize, mask: u32, value: u32) -> Write { Write { block, offset, mask, value, verify: mask } }
pub const STOP: Write = write(Block::Ccu, 0x141c, 0x30000, 0);
pub const START: [Write; 9] = [
    write(Block::Pins, 0x400, !0, 0x55555555),
    write(Block::Pins, 0x404, !0, 0x55555555),
    write(Block::Pins, 0x420, 0x33333333, 0x11111111),
    write(Block::Pins, 0x424, 0x33333333, 0x11111111),
    write(Block::Pins, 0x430, !0, 0x55555555),
    write(Block::Ccu, 0x1410, 0x8000001f, 0x80000005),
    write(Block::Ccu, 0x1400, 0x8700001f, 0x80000000),
    Write { block: Block::Ccu, offset: 0x5e4, mask: 0x40302 | 0x800, value: 0x40302 | 0x800, verify: 0x800 },
    write(Block::Ccu, 0x141c, 0x30001, 0x30001),
];
pub const SYSCFG: [(usize, u32, u32); 2] = [(0, 0x3ffff, 0x11145), (0x80, 0xf8, 0)];

// Keep the MAC in reset if a clock, pin or wrapper write fails after the initial STOP.
pub fn setup<E>(mut write: impl FnMut(Write) -> Result<(), E>, mut settle: impl FnMut(), syscfg: impl FnOnce() -> Result<(), E>) -> Result<(), E> {
    write(STOP)?;
    settle();
    let result = START.into_iter().try_for_each(&mut write).and_then(|()| {
        settle();
        syscfg()
    });
    if result.is_err() {
        write(STOP)?;
        settle();
    }
    result
}

// After bootstrap init no longer holds Platform; only the retained MAC grant may stop its DMA.
pub fn halt(regs: &mut impl crate::dwc3_platform::Registers) -> bool {
    if regs.read(0x110) != Some(0x2053) || regs.read(0x120) != Some(0x01024146) { return false; }
    for (offset, value) in [(0x1134, 0), (0xb4, 0), (0x1104, 0), (0x1108, 0), (0, 0), (0x1000, 1)] {
        if !regs.write(offset, value) { return false; }
    }
    for _ in 0..100 {
        if regs.read(0x1000).is_some_and(|v| v & 1 == 0) {
            #[cfg(target_arch = "aarch64")]
            unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)); }
            #[cfg(not(target_arch = "aarch64"))]
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
            return true;
        }
        regs.wait();
    }
    false
}
