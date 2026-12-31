// A733 radio wiring, and the setup init makes for it as Linux leaves it; never the rails (205-DRV-0141).
use crate::{a733_mmc, fdt::{Node, Tree}, nodes};

pub const BASE: u64 = 0x0402_1000;
/// The card clock at divider 0: the 24 MHz oscillator with M and N of 1.
pub const CARD_HZ: u64 = 24_000_000;
/// SMHC1's module clock and its bus gate and reset in the CCU; PG's mux, drive and pull; PM's mux and data in R_PIO.
pub const CLOCK: usize = 0xD10;
/// MSI-lite1, SDC1's bus bridge (the tree's `mmc_msi_lite`): its gate (bit 0) and its AHB and MBUS resets (bits 16, 17).
pub const MSI_LITE1: usize = 0x59C;
pub const GATE: usize = 0xD1C;
pub const PG_MUX: usize = 0x380;
pub const PG_DRIVE: usize = 0x3A0;
pub const PG_PULL: usize = 0x3B0;
pub use crate::a733_rails::{PM_DATA, PM_MUX, REG_ON_HIGH_MS, REG_ON_LOW_MS, R_PIO_SLOT, WLAN_REG_ON};
/// PM3: the radio's Bluetooth half sleeps while it is low (the patch table's `lpm`), and takes no byte.
pub const BT_WAKE: u32 = 1 << 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Ccu, Pins, RPins }
/// One masked write, read back under `mask`, then a pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write { pub block: Block, pub offset: usize, pub mask: u32, pub value: u32, pub settle_ms: usize }
const fn w(block: Block, offset: usize, mask: u32, value: u32, settle_ms: usize) -> Write { Write { block, offset, mask, value, settle_ms } }
/// Linux's state for the radio (read on this board, 2026-12-16): MSI-lite1 open (0x00030001), SMHC1 on, PG0..5 function 2 with pull-ups, PG0 at
/// drive 1; then PM1 output, low 50 ms and high 100 ms before CMD5; then PM3, Bluetooth's wake, high and an output (Linux's
/// state while it answers; the firmware leaves the pin off, 205-BLT-0017). PG6..9 (UART1) and the other PM pins are kept.
pub const SETUP: [Write; 12] = [
    w(Block::Ccu, MSI_LITE1, 0x0003_0001, 0x0003_0001, 1),
    w(Block::Ccu, CLOCK, !0, 0, 0),
    w(Block::Ccu, GATE, 0x0001_0001, 0x0001_0001, 1),
    w(Block::Ccu, CLOCK, !0, 0x8000_0000, 1),
    w(Block::Pins, PG_MUX, 0x00FF_FFFF, 0x0022_2222, 0),
    w(Block::Pins, PG_DRIVE, 0x00FF_FFFF, 0x0000_0001, 0),
    w(Block::Pins, PG_PULL, 0xFFF, 0x555, 0),
    w(Block::RPins, PM_MUX, 0xF0, 0x10, 0),
    w(Block::RPins, PM_DATA, WLAN_REG_ON, 0, REG_ON_LOW_MS),
    w(Block::RPins, PM_DATA, WLAN_REG_ON, WLAN_REG_ON, REG_ON_HIGH_MS),
    w(Block::RPins, PM_DATA, BT_WAKE, BT_WAKE, 0),
    w(Block::RPins, PM_MUX, 0xF000, 0x1000, 0),
];
const VOLTS: [u32; 2] = [1_800_000; 2];
const RAILS: &[u8] = b"axp8191-bldo5\0axp8191-cldo1\0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding { pub sdc1: usize, pub ccu: usize, pub pins: usize, pub r_pio: usize }

fn only<'a>(n: &Node<'a>, key: &str) -> Option<&'a [u8]> {
    let mut all = n.props().filter(|(name, _)| *name == key.as_bytes());
    let value = all.next()?.1;
    all.next().is_none().then_some(value)
}
fn cells(n: &Node, key: &str, expected: &[u32]) -> bool {
    only(n, key).is_some_and(|raw| raw.len() == expected.len() * 4
        && raw.chunks_exact(4).zip(expected).all(|(b, v)| b == v.to_be_bytes()))
}
fn reference(n: &Node) -> Option<u32> {
    let h = u32::from_be_bytes(only(n, "phandle")?.try_into().ok()?);
    (!matches!(h, 0 | u32::MAX)).then_some(h)
}

pub fn find(tree: &Tree, table: &[u8]) -> Option<Binding> {
    let root = tree.at_path(b"/")?;
    let soc = tree.at_path(b"/soc@3000000")?;
    let radio = tree.at_path(b"/soc@3000000/sdmmc@4021000")?;
    let ccu = tree.at_path(b"/soc@3000000/ccu@2002000")?;
    let osc = tree.at_path(b"/sys24M_clk")?;
    let pio = tree.at_path(b"/soc@3000000/pinctrl@2000000")?;
    let data = tree.at_path(b"/soc@3000000/pinctrl@2000000/sdc1@0")?;
    let clk = tree.at_path(b"/soc@3000000/pinctrl@2000000/sdc1@2")?;
    let r_pio = tree.at_path(b"/soc@3000000/pinctrl@7025000")?;
    let rf = tree.at_path(b"/soc@3000000/rfkill")?;
    let wlan = tree.at_path(b"/soc@3000000/rfkill/wlan")?;
    let bt = tree.at_path(b"/soc@3000000/rfkill/bt")?;
    let (clock, oscillator, remote) = (reference(&ccu)?, reference(&osc)?, reference(&r_pio)?);
    let phandles = [clock, oscillator, remote, reference(&data)?, reference(&clk)?];
    let mut counts = [0; 5];
    let mut hosts = 0;
    let mut conflict = false;
    if !tree.walk(|node| {
        if let Some(ph) = node.u32("phandle").or_else(|| node.u32("linux,phandle")) {
            for (i, &id) in phandles.iter().enumerate() { counts[i] += usize::from(ph == id); }
        }
        if node.is_child_of(&soc) && node.name() == radio.name() { hosts += 1; }
        else if let Some(mut regs) = node.reg() {
            conflict |= regs.any(|(a, n)| n != 0 && a < BASE + 4096 && a.saturating_add(n) > BASE);
        }
        !conflict
    }) || conflict || hosts != 1 || counts != [1; 5] { return None; }
    for n in [&root, &soc, &radio, &ccu, &osc, &pio, &data, &clk, &r_pio, &rf, &wlan, &bt] {
        if n.has("status") && only(n, "status")? != b"okay\0" { return None; }
    }
    if only(&root, "compatible")? != b"xunlong,orangepi-4-pro\0arm,sun60iw2p1\0"
        || only(&soc, "compatible")? != b"simple-bus\0" || !only(&soc, "ranges")?.is_empty()
        || only(&radio, "status")? != b"okay\0" || only(&radio, "device_type")? != b"sdc1\0"
        || only(&radio, "compatible")? != b"allwinner,sunxi-mmc-v5p3x\0"
        || !cells(&radio, "reg", &[0, BASE as u32, 0, 4096]) || !cells(&radio, "interrupts", &[0, 162, 4])
        || !cells(&radio, "bus-width", &[4]) || radio.has("no-sdio")
        || ["no-sd", "no-mmc", "cap-sdio-irq", "sunxi-dis-signal-vol-sw"].iter().any(|k| only(&radio, k) != Some(&[][..]))
        || !cells(&ccu, "reg", &[0, 0x02002000, 0, 0x2000]) || !cells(&osc, "clock-frequency", &[24_000_000])
        || only(&osc, "compatible")? != b"fixed-clock\0" || !cells(&osc, "#clock-cells", &[0])
        || !cells(&ccu, "#clock-cells", &[1]) || !cells(&ccu, "#reset-cells", &[1])
        || !cells(&radio, "clocks", &[oscillator, clock, 0x11, clock, 0x12, clock, 0x91, clock, 0x92, clock, 0x40, clock, 0x4d, clock, 0x3a])
        || !cells(&radio, "resets", &[clock, 0x24]) || !cells(&radio, "pinctrl-0", &phandles[3..])
        || only(&data, "function")? != b"sdc1\0" || only(&clk, "function")? != b"sdc1\0"
        || only(&data, "pins")? != b"PG1\0PG2\0PG3\0PG4\0PG5\0" || only(&clk, "pins")? != b"PG0\0"
        || !cells(&pio, "reg", &[0, 0x02000000, 0, 0x600]) || !cells(&r_pio, "reg", &[0, 0x07025000, 0, 0x410])
        || !cells(&r_pio, "#gpio-cells", &[3]) || !r_pio.has("gpio-controller")
        || only(&rf, "compatible")? != b"allwinner,sunxi-rfkill\0" || only(&wlan, "compatible")? != b"allwinner,sunxi-wlan\0"
        || !cells(&wlan, "wlan_busnum", &[1]) || !cells(&wlan, "wlan_hostwake", &[remote, 1, 0, 0])
        || !cells(&wlan, "wlan_regon", &[remote, 1, 1, 0]) || only(&bt, "compatible")? != b"allwinner,sunxi-bt\0"
        || !cells(&bt, "bt_rst_n", &[remote, 1, 2, 1]) || only(&wlan, "wlan_power")? != RAILS
        || only(&bt, "bt_power")? != RAILS || !cells(&wlan, "wlan_power_vol", &VOLTS) || !cells(&bt, "bt_power_vol", &VOLTS) {
        return None;
    }
    let node = |compatible, base, len| a733_mmc::node(tree, table, compatible, base, len);
    let sdc1 = node(a733_mmc::COMPATIBLE, BASE, 4096)?;
    let record = nodes::read(table)?.1.nth(sdc1)?;
    if record.line_count != 1 || record.lines[0] != 162 { return None; }
    Some(Binding {
        sdc1, ccu: node("allwinner,sun60iw2-ccu", 0x02002000, 0x2000)?,
        pins: node("allwinner,sun60iw2-pinctrl", 0x02000000, 0x600)?,
        r_pio: node("allwinner,sun60iw2-r-pinctrl", 0x07025000, 0x410)?,
    })
}
