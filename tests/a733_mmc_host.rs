//! A733 SD binding stays separate from SDIO and refuses unknown firmware state.
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/a733_mmc.rs"] mod mmc;
#[derive(Default)]
struct Writer { structure: Vec<u8>, strings: Vec<u8>, reservations: Vec<(u64, u64)> }
impl Writer {
    fn word(&mut self, w: u32) { self.structure.extend_from_slice(&w.to_be_bytes()); }
    fn pad(&mut self) { while self.structure.len() % 4 != 0 { self.structure.push(0); } }
    fn begin(&mut self, name: &str) -> &mut Self { self.word(1); self.structure.extend_from_slice(name.as_bytes()); self.structure.push(0); self.pad(); self }
    fn end(&mut self) -> &mut Self { self.word(2); self }
    fn prop(&mut self, name: &str, value: &[u8]) -> &mut Self {
        let offset = self.strings.len() as u32;
        self.strings.extend_from_slice(name.as_bytes());
        self.strings.push(0);
        self.word(3); self.word(value.len() as u32); self.word(offset);
        self.structure.extend_from_slice(value); self.pad(); self
    }
    fn cells(&mut self, name: &str, cells: &[u32]) -> &mut Self { let v: Vec<u8> = cells.iter().flat_map(|c| c.to_be_bytes()).collect(); self.prop(name, &v) }
    fn text(&mut self, name: &str, text: &str) -> &mut Self { let mut v = text.as_bytes().to_vec(); v.push(0); self.prop(name, &v) }
    fn finish(&mut self) -> Vec<u8> {
        self.word(9);
        let rsv_at = 40usize;
        let mut rsv: Vec<u8> = self.reservations.iter().flat_map(|&(a, s)| a.to_be_bytes().into_iter().chain(s.to_be_bytes())).collect();
        rsv.extend_from_slice(&[0; 16]);
        let struct_at = rsv_at + rsv.len();
        let strings_at = struct_at + self.structure.len();
        let total = strings_at + self.strings.len();
        let mut blob = Vec::new();
        for w in [0xd00d_feed, total as u32, struct_at as u32, strings_at as u32, rsv_at as u32, 17, 16, 0, self.strings.len() as u32, self.structure.len() as u32] { blob.extend_from_slice(&u32::to_be_bytes(w)); }
        blob.extend_from_slice(&rsv);
        blob.extend_from_slice(&self.structure);
        blob.extend_from_slice(&self.strings);
        blob
    }
}

fn blob(board: &str, sd: u64, status: &str, ccu: u64, pins: u64, bus_status: &str) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible",board).cells("#address-cells",&[2]).cells("#size-cells",&[2]).cells("interrupt-parent",&[1]);
    w.begin("gic").text("compatible","arm,gic-v3").prop("interrupt-controller",&[]).cells("#interrupt-cells",&[3]).cells("phandle",&[1])
        .cells("reg",&[0,0x03400000,0,0x10000,0,0x03460000,0,0x100000]).end();
    w.begin("soc").text("status",bus_status).cells("#address-cells",&[2]).cells("#size-cells",&[2]).prop("ranges",&[]);
    for (name,compatible,base,size,enabled) in [
        ("radio",mmc::COMPATIBLE,0x04021000,0x1000,"okay"),
        ("emmc","allwinner,sunxi-mmc-v4p6x",0x04022000,0x1000,"okay"),
        ("sd",mmc::COMPATIBLE,sd,0x1000,status),
        ("ccu","allwinner,sun60iw2-ccu",ccu,0x2000,"okay"),
        ("pins","allwinner,sun60iw2-pinctrl",pins,0x600,"okay")
    ] { w.begin(name).text("compatible",compatible).text("status",enabled)
        .cells("reg",&[0,base as u32,0,size]);
        if name == "pins" { let irqs:Vec<u32>=(0..10).flat_map(|i|[0,69+2*i,4]).collect(); w.cells("interrupts",&irqs); }
        w.end(); }
    w.end().end();w.finish()
}
fn find(bytes: &[u8]) -> Option<mmc::Binding> {
    let tree=fdt::Tree::open(bytes).unwrap();let mut records=nodes::Nodes::new();
    fdt::devices(&tree,|d| {records.add(d.compatible,if d.more {abi::NODE_MORE} else {0},&d.regs[..d.reg_count],&d.lines[..d.line_count]);});
    mmc::find(&tree,records.as_bytes())
}
#[test]
fn only_the_exact_enabled_sd_tuple_is_bound_even_with_radio_first() {
    let good=blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02000000,"okay");
    assert_eq!(find(&good),Some(mmc::Binding {sd:2,ccu:3,pins:4}));
    for bytes in [blob("other,board",0x04020000,"okay",0x02002000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04021000,"okay",0x02002000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"disabled",0x02002000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"okay",0x02003000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02001000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02000000,"disabled")]
        {assert_eq!(find(&bytes),None);}
}
#[test]
fn clock_gate_pins_and_supply_are_all_required() {
    let good=[0x80000000,0x10001,0x222222,0x1555,1];
    let check=|v:[u32;5]|mmc::retained(v[0],v[1],v[2],v[3],v[4]);
    assert_eq!(check(good),Ok(()));
    for i in 0..5 {let mut v=good;v[i]=0;assert!(check(v).is_err(),"field {i}");}
    for clock in [0x81000000,0x80000001,0x80010000,u32::MAX] {let mut v=good;v[0]=clock;assert!(check(v).is_err());}
    let mut v=good;v[1]=0x10000;assert!(check(v).is_err());
    v=good;v[4]=2;assert!(check(v).is_err());
}

#[test]
fn pin_irq_truncation_is_qualified_but_unknown_resources_are_refused() {
    let good=blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02000000,"okay");
    let tree=fdt::Tree::open(&good).unwrap();let mut summary=None;
    fdt::devices(&tree,|d|if d.compatible==b"allwinner,sun60iw2-pinctrl" {summary=Some((d.more,d.reg_count,d.line_count));});
    assert_eq!(summary,Some((true,1,8)));assert!(find(&good).is_some());
    let irq=[0u32,87,4].into_iter().flat_map(u32::to_be_bytes).collect::<Vec<_>>();
    let at=good.windows(irq.len()).position(|w|w==irq).unwrap();
    let mut bad=good.clone();bad[at+7]=89;assert!(find(&bad).is_none());
    let mut records=nodes::Nodes::new();
    fdt::devices(&tree,|d| {records.add(d.compatible,abi::NODE_MORE,&d.regs[..d.reg_count],&d.lines[..d.line_count]);});
    assert_eq!(mmc::find(&tree,records.as_bytes()),None);
}

#[path = "../common/a733_rails.rs"] mod a733_rails;
#[path = "../common/a733_sdio.rs"] mod radio;
use mmc as a733_mmc;

fn radio_blob(fault: &str) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", "xunlong,orangepi-4-pro\0arm,sun60iw2p1")
        .cells("#address-cells", &[2]).cells("#size-cells", &[2]).cells("interrupt-parent", &[1]);
    w.begin("gic").text("compatible", "arm,gic-v3").prop("interrupt-controller", &[])
        .cells("#interrupt-cells", &[3]).cells("phandle", &[1])
        .cells("reg", &[0,0x03400000,0,0x10000,0,0x03460000,0,0x100000]).end();
    w.begin("sys24M_clk").text("compatible", "fixed-clock").cells("clock-frequency", &[24_000_000])
        .cells("#clock-cells", &[0]).cells("phandle", &[2]).end();
    w.begin("soc@3000000").text("compatible", "simple-bus").prop("ranges", &[]).cells("#address-cells", &[2]).cells("#size-cells", &[2]);
    w.begin("sdmmc@4020000").text("compatible", mmc::COMPATIBLE).cells("reg", &[0,0x04020000,0,4096]).end();
    w.begin("sdmmc@4021000").text("compatible", mmc::COMPATIBLE).text("device_type", "sdc1")
        .text("status", if fault == "disabled" { "disabled" } else { "okay" })
        .cells("reg", &[0,if fault == "sd" { 0x04020000 } else { 0x04021000 },0,4096])
        .cells("interrupts", &[0,if fault == "irq" { 161 } else { 162 },4])
        .cells("bus-width", &[4]).prop("no-sd", &[]).prop("no-mmc", &[]).prop("cap-sdio-irq", &[])
        .prop("sunxi-dis-signal-vol-sw", &[]).cells("resets", &[3,0x24])
        .cells("clocks", &[2,3,0x11,3,0x12,3,0x91,3,0x92,3,0x40,3,0x4d,3,0x3a])
        .cells("pinctrl-0", &[5,6]);
    if fault == "no-sdio" { w.prop("no-sdio", &[]); }
    if fault == "duplicate" { w.cells("bus-width", &[4]); }
    w.end();
    if fault == "alias" { w.begin("other").cells("reg", &[0, 0x04021fff, 0, 1]).end(); }
    w.begin("ccu@2002000").text("compatible", "allwinner,sun60iw2-ccu").cells("phandle", &[3])
        .cells("#clock-cells", &[1]).cells("#reset-cells", &[1]).cells("reg", &[0,0x02002000,0,0x2000]).end();
    w.begin("pinctrl@2000000").text("compatible", "allwinner,sun60iw2-pinctrl").cells("reg", &[0,0x02000000,0,0x600])
        .begin("sdc1@0").text("function", "sdc1").cells("phandle", &[5]).text("pins", "PG1\0PG2\0PG3\0PG4\0PG5").end()
        .begin("sdc1@2").text("function", "sdc1").cells("phandle", &[6]).text("pins", if fault == "pins" { "PF0" } else { "PG0" }).end().end();
    w.begin("pinctrl@7025000").text("compatible", "allwinner,sun60iw2-r-pinctrl").cells("phandle", &[4])
        .prop("gpio-controller", &[]).cells("#gpio-cells", &[3]).cells("reg", &[0,0x07025000,0,0x410]).end();
    w.begin("rfkill").text("compatible", "allwinner,sunxi-rfkill")
        .begin("wlan").text("compatible", "allwinner,sunxi-wlan").cells("wlan_busnum", &[1])
        .cells("wlan_hostwake", &[4,1,0,0]).cells("wlan_regon", &[if fault == "gpio" { 3 } else { 4 },1,1,0])
        .text("wlan_power", "axp8191-bldo5\0axp8191-cldo1").cells("wlan_power_vol", &[1_800_000,1_800_000]).end()
        .begin("bt").text("compatible", "allwinner,sunxi-bt").cells("bt_rst_n", &[4,1,if fault == "bt" { 1 } else { 2 },1])
        .text("bt_power", "axp8191-bldo5\0axp8191-cldo1").cells("bt_power_vol", &[1_800_000,if fault == "rail" { 3_300_000 } else { 1_800_000 }])
        .end().end().end().end().finish()
}
fn radio_binding(blob: &[u8]) -> Option<radio::Binding> {
    let tree = fdt::Tree::open(blob)?;
    let mut table = nodes::Nodes::new();
    fdt::devices(&tree, |d| {
        table.add(d.compatible, if d.more {abi::NODE_MORE} else {0}, &d.regs[..d.reg_count], &d.lines[..d.line_count]);
    });
    radio::find(&tree, table.as_bytes())
}

#[test]
fn sdc1_has_its_own_irq_pins_and_shared_radio_supplies() {
    let good = radio_blob("");
    let binding = radio_binding(&good).unwrap();
    assert_ne!(binding.sdc1, find(&good).unwrap().sd);
    for fault in ["disabled", "sd", "irq", "no-sdio", "duplicate", "alias", "pins", "gpio", "bt", "rail"] {
        assert_eq!(radio_binding(&radio_blob(fault)), None, "{fault}");
    }
}

// 205-DRV-0141: init's SDC1 setup touches PG0..PG5, PM1 and PM3 alone, opens the gate before the clock and holds the radio
// in reset before releasing it; Bluetooth's wake is low before that, its level set before the pin drives (205-BLT-0017).
#[test]
fn radio_setup_keeps_uart1_and_other_pins_and_bluetooths_wake_low() {
    use radio::{Block, CLOCK, GATE, MSI_LITE1, PG_MUX, PG_DRIVE, PG_PULL, PM_MUX, PM_DATA};
    for source in [radio::OSCILLATOR, radio::PERIPHERALS] {
    #[allow(non_snake_case)] let SETUP = radio::setup(source);
    for w in SETUP {
        assert_eq!(w.value & !w.mask, 0);
        match (w.block, w.offset) {
            (Block::Pins, PG_MUX) | (Block::Pins, PG_DRIVE) => assert_eq!(w.mask & 0xFF00_0000, 0, "PG6, PG7 are UART1's"),
            (Block::Pins, PG_PULL) => assert_eq!(w.mask, 0xFFF),
            (Block::RPins, PM_MUX) => assert!(matches!((w.mask, w.value), (0xF0, 0x10) | (0xF000, 0x1000)), "PM1 and PM3, outputs"),
            (Block::RPins, PM_DATA) => assert!(w.mask == 1 << 1 || (w.mask, w.value) == (1 << 3, 0), "PM1, and PM3 never high"),
            (Block::Ccu, CLOCK) | (Block::Ccu, GATE) => {}
            (Block::Ccu, MSI_LITE1) => assert_eq!((w.mask, w.value), (0x3_0001, 0x3_0001), "opened, never closed"),
            other => panic!("unexpected write {:?}", other),
        }
    }
    let at = |b: Block, o: usize, v: u32| SETUP.iter().position(|w| w.block == b && w.offset == o && w.value == v).unwrap();
    assert!(at(Block::Ccu, MSI_LITE1, 0x3_0001) < at(Block::Ccu, CLOCK, 0), "the bridge before the controller");
    assert!(at(Block::Ccu, CLOCK, 0) < at(Block::Ccu, GATE, 0x0001_0001));
    assert!(at(Block::Ccu, GATE, 0x0001_0001) < at(Block::Ccu, CLOCK, source.select));
    // The source and its dividers are chosen with the gate closed.
    assert_eq!(SETUP[at(Block::Ccu, CLOCK, source.select) - 1].value, source.select & 0x7FFF_FFFF);
    let wake = SETUP.iter().position(|w| w.offset == PM_DATA && w.mask == 1 << 3).unwrap();
    let (low, high) = (SETUP.iter().position(|w| w.offset == PM_DATA && w.mask == 1 << 1).unwrap(), at(Block::RPins, PM_DATA, 1 << 1));
    assert!(wake + 1 == at(Block::RPins, PM_MUX, 0x1000) && wake + 1 < low, "low before it drives, and before the enable");
    assert!(at(Block::RPins, PM_MUX, 0x10) < low && low + 1 == high && high == SETUP.len() - 1);
    assert!(SETUP[low].settle_ms >= 10 && SETUP[high].settle_ms >= 50);
    }
}

// 205-DRV-0193: PLL-PERI0 as the Orange Pi 4 Pro's firmware leaves it (read under MIND, 2026-12-31) feeds the radio's bus; one off, not
// locked, not let out or at another rate does not, nor does PLL-PERI1's value there.
#[test]
fn the_radios_clock_comes_from_a_running_1200_mhz_pll_alone() {
    assert_eq!(radio::clock(0xFF12_6310), radio::PERIPHERALS);
    for off in [0x4112_6310u32, 0, 0x7F12_6310, 0xEF12_6310, 0xF112_6310, 0xFF12_6210, 0xFF22_6310, 0xFF12_6311, 0xFF12_6312, !0] { assert_eq!(radio::clock(off), radio::OSCILLATOR, "{off:#x}"); }
    assert_eq!((radio::PERIPHERALS.select, radio::PERIPHERALS.card_hz), (0x8100_0003, 400_000_000 / 4 / 2));
}
