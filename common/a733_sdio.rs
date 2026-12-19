// A733 radio wiring only. This binding never changes clocks, rails, pins or card state (205-DRV-0141).
use crate::{a733_mmc, fdt::{Node, Tree}, nodes};

pub const BASE: u64 = 0x0402_1000;
const VOLTS: [u32; 2] = [1_800_000; 2];
const RAILS: &[u8] = b"axp8191-bldo5\0axp8191-cldo1\0";

#[derive(Debug, PartialEq, Eq)]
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
