// What init opens before it starts sun8i_emac (100004-KRN-0305, for DRV's 100004-DRV-0120): the EMAC node's properties
// from the device tree, and the H616's clock, reset, pin and system-controller writes of DRV's list, each a masked write
// the kernel makes (NODE_UPDATE). Free of init, for the host tests (tests/nodes_host.rs).

use crate::fdt;

/// The EMACs sun8i_emac drives, by the node's first compatible string.
pub const EMAC: [&str; 2] = ["allwinner,sun50i-h616-emac0", "allwinner,sun50i-a64-emac"];
/// The H616's nodes the writes go to, by their compatible strings.
pub const H616_CCU: &[u8] = b"allwinner,sun50i-h616-ccu";
pub const H616_PINS: &[u8] = b"allwinner,sun50i-h616-pinctrl";
pub const H616_SYSCON: &[u8] = b"allwinner,sun50i-h616-system-control";

/// What the tree says of the EMAC node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emac<'a> { pub phy: Option<u32>, pub mode: &'a [u8], pub tx_ps: u32, pub rx_ps: u32, pub mac: Option<[u8; 6]> }

/// The enabled EMAC node whose first range starts at `base`: its PHY's MDIO address (the reg of the node `phy-handle`
/// names), `phy-mode`, the delays and `local-mac-address`.
pub fn read<'a>(tree: &fdt::Tree<'a>, base: u64) -> Option<Emac<'a>> {
    let node = tree.find(|n| n.enabled() && n.compatible(&EMAC) && n.first_reg().map(|r| r.0) == Some(base))?;
    let phy = node.u32("phy-handle").and_then(|h| tree.by_phandle(h)).and_then(|p| p.u32("reg"));
    let mac = node.prop("local-mac-address").and_then(|v| <[u8; 6]>::try_from(v).ok());
    Some(Emac { phy, mode: node.string("phy-mode").unwrap_or(b""), tx_ps: node.u32("allwinner,tx-delay-ps").unwrap_or(0),
                rx_ps: node.u32("allwinner,rx-delay-ps").unwrap_or(0), mac })
}

/// EMAC_EPHY_CLK_REG0's low half for an RGMII mode: the delays in steps of 100 ps (TX 0-700, RX 0-3100), RGMII selected
/// and its transmit clock; None for another mode or delays the register cannot hold.
pub fn syscon_bits(mode: &[u8], tx_ps: u32, rx_ps: u32) -> Option<u32> {
    let fits = mode.starts_with(b"rgmii") && tx_ps % 100 == 0 && tx_ps <= 700 && rx_ps % 100 == 0 && rx_ps <= 3100;
    fits.then(|| (tx_ps / 100) << 10 | (rx_ps / 100) << 5 | 1 << 2 | 2)
}

/// Which node a write goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Ccu, Pins, Syscon }

// Port I's registers in the pin controller (bank 8 of 0x24 bytes): its configuration, drive and pull words.
const PI: usize = 8 * 0x24;
// Every pin of PI0-PI16 but PI6, which stays as it is: two bits each in the drive and pull words.
const NOT_PI6: u32 = !(3 << 12);

/// The H616 EMAC0's writes in DRV's order (block, byte offset, mask, value), before the syscon's: the bus gate and the
/// reset deasserted, the 25 MHz the tree routes to PI16, function 2 on PI0-5 and PI7-16 at drive level 3 without pulls.
pub const H616_EMAC0: [(Block, usize, u32, u32); 9] = [
    (Block::Ccu, 0x97C, 1 | 1 << 16, 1 | 1 << 16),
    (Block::Ccu, 0x970, 3 << 30, 3 << 30),
    (Block::Pins, PI, !(0xF << 24), 0x2222_2222),
    (Block::Pins, PI + 0x04, !0, 0x2222_2222),
    (Block::Pins, PI + 0x08, 0xF, 2),
    (Block::Pins, PI + 0x14, NOT_PI6, !0),
    (Block::Pins, PI + 0x18, 3, 3),
    (Block::Pins, PI + 0x1C, NOT_PI6, 0),
    (Block::Pins, PI + 0x20, 3, 0),
];
/// The syscon's EMAC clock register and the bits syscon_bits gives.
pub const SYSCON_EMAC: (Block, usize, u32) = (Block::Syscon, 0x30, 0xFFFF);
/// The EMAC's reset asserted, before its region is cleared or reused: a node has no PCI quiesce.
pub const H616_EMAC0_STOP: (Block, usize, u32, u32) = (Block::Ccu, 0x97C, 1 << 16, 0);
