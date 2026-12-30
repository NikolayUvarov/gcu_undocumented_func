//! A733 R_TWI2 device tree and platform table must agree (205-KRN-0360).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../common/nodes.rs"]
mod nodes;
#[path = "../common/a733_twi.rs"]
mod twi;
use twi as a733_twi;
#[path = "../init/src/r_pio.rs"]
mod r_pio;
#[path = "../init/src/services.rs"]
mod services;
#[path = "../libmind/src/memconf.rs"]
mod memconf;

#[derive(Default)]
struct Writer {
    structure: Vec<u8>,
    strings: Vec<u8>,
    reservations: Vec<(u64, u64)>,
}
impl Writer {
    fn word(&mut self, w: u32) {
        self.structure.extend_from_slice(&w.to_be_bytes());
    }
    fn pad(&mut self) {
        while self.structure.len() % 4 != 0 {
            self.structure.push(0);
        }
    }
    fn begin(&mut self, name: &str) -> &mut Self {
        self.word(1);
        self.structure.extend_from_slice(name.as_bytes());
        self.structure.push(0);
        self.pad();
        self
    }
    fn end(&mut self) -> &mut Self {
        self.word(2);
        self
    }
    fn prop(&mut self, name: &str, value: &[u8]) -> &mut Self {
        let offset = self.strings.len() as u32;
        self.strings.extend_from_slice(name.as_bytes());
        self.strings.push(0);
        self.word(3);
        self.word(value.len() as u32);
        self.word(offset);
        self.structure.extend_from_slice(value);
        self.pad();
        self
    }
    fn cells(&mut self, name: &str, cells: &[u32]) -> &mut Self {
        let v: Vec<u8> = cells.iter().flat_map(|c| c.to_be_bytes()).collect();
        self.prop(name, &v)
    }
    fn text(&mut self, name: &str, text: &str) -> &mut Self {
        let mut v = text.as_bytes().to_vec();
        v.push(0);
        self.prop(name, &v)
    }
    fn finish(&mut self) -> Vec<u8> {
        self.word(9);
        let rsv_at = 40usize;
        let mut rsv: Vec<u8> = self
            .reservations
            .iter()
            .flat_map(|&(a, s)| a.to_be_bytes().into_iter().chain(s.to_be_bytes()))
            .collect();
        rsv.extend_from_slice(&[0; 16]);
        let struct_at = rsv_at + rsv.len();
        let strings_at = struct_at + self.structure.len();
        let total = strings_at + self.strings.len();
        let mut blob = Vec::new();
        for w in [
            0xd00d_feed,
            total as u32,
            struct_at as u32,
            strings_at as u32,
            rsv_at as u32,
            17,
            16,
            0,
            self.strings.len() as u32,
            self.structure.len() as u32,
        ] {
            blob.extend_from_slice(&u32::to_be_bytes(w));
        }
        blob.extend_from_slice(&rsv);
        blob.extend_from_slice(&self.structure);
        blob.extend_from_slice(&self.strings);
        blob
    }
}

const BOARD: &str = "xunlong,orangepi-4-pro\0arm,sun60iw2p1";
const BUS: &str = "allwinner,sunxi-twi-v101";

fn fixture(fault: &str) -> Vec<u8> {
    let mut w = Writer::default();
    let choose = |name: &str, yes, no| if fault == name { yes } else { no };
    w.begin("")
        .text(
            "compatible",
            if fault == "root" { "arm,sun60iw2p1" } else { BOARD },
        )
        .cells("#address-cells", &[2])
        .cells("#size-cells", &[2]);
    w.begin("nmi")
        .text("compatible", "allwinner,sun8i-nmi")
        .cells("reg", &[0, 0x7010320, 0, 12])
        .end();
    w.begin("soc@3000000")
        .cells("#address-cells", &[2])
        .cells("#size-cells", &[2])
        .prop("ranges", &[]);
    if fault == "parent" {
        w.text("status", "disabled");
    }
    w.begin("r_ccu@7010000")
        .text("compatible", "allwinner,sun60iw2-r-ccu")
        .cells("reg", &[0, 0x7010000, 0, 0x340])
        .cells("phandle", &[1])
        .cells("#clock-cells", &[1])
        .cells("#reset-cells", &[1])
        .end();
    w.begin("pinctrl@7025000")
        .text("compatible", "allwinner,sun60iw2-r-pinctrl")
        .cells("reg", &[0, 0x7025000, 0, 0x410]);
    w.begin("pins")
        .text(
            "pins",
            if fault == "pin" {
                "PL10\0PL12"
            } else {
                "PL10\0PL11"
            },
        )
        .cells("phandle", &[2])
        .text("function", "s_twi2")
        .cells("drive-strength", &[10])
        .prop("bias-pull-up", &[])
        .end()
        .end();
    w.begin("sibling")
        .text("compatible", BUS)
        .cells("reg", &[0, 0x7084000, 0, 0x400]);
    if fault == "duplicate" {
        w.cells("phandle", &[1]);
    }
    w.end();
    if fault == "bad-handle" {
        w.begin("dup").cells("phandle", &[2]).end();
    }
    if fault != "missing" {
        w.begin("twi@7085000")
            .text("compatible", if fault == "compat" { "vendor,other" } else { BUS });
        if fault != "absent-status" {
            w.text("status", if fault == "disabled" { "disabled" } else { "okay" });
        }
        w.cells(
            "reg",
            &[
                0,
                choose("base", 0x7086000, 0x7085000),
                0,
                choose("size", 0x800, 0x400),
            ],
        )
        .cells("#address-cells", &[1])
        .cells("#size-cells", &[0])
        .cells("clocks", &[1, choose("clock", 15, 16)])
        .cells("resets", &[1, choose("reset", 7, 6)])
        .cells("pinctrl-0", &[2])
        .cells("clock-frequency", &[400000]);
        if fault != "no-mode" { w.cells("twi_drv_used", &[choose("mode", 0, 1)]); }
        w.begin("rtc@51")
            .text("compatible", "haoyu,hym8563")
            .text("status", "okay")
            .cells("reg", &[choose("address", 0x52, 0x51)])
            .end();
        if fault == "ambiguous" {
            w.begin("other").cells("reg", &[0x51]).end();
        }
        w.end();
    }
    if fault == "overlap" || fault == "unused" || fault == "no-compatible" {
        w.begin("neighbour").cells("reg", &[0, 0x7085ffc, 0, 4]);
        if fault != "no-compatible" {
            w.text("compatible", "example,device");
        }
        if fault == "unused" {
            w.text("status", "disabled");
        }
        w.end();
    }
    w.end().end();
    w.finish()
}

fn table(tree: &fdt::Tree) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    fdt::devices(tree, |d| {
        t.add(
            d.compatible,
            if d.more { abi::NODE_MORE } else { 0 },
            &d.regs[..d.reg_count],
            &d.lines[..d.line_count],
        );
    });
    t
}
fn check(data: &[u8]) -> Result<Option<twi::Binding>, &'static str> {
    let tree = fdt::Tree::open(data).unwrap();
    twi::find(&tree, table(&tree).as_bytes())
}

#[test]
fn only_the_r_bus_with_the_rtc_is_selected() {
    for fault in ["", "unused"] {
        let picked = check(&fixture(fault)).unwrap().unwrap();
        assert_eq!((picked.bus, picked.ccu, picked.pins), (4, 1, 2));
    }
    assert_eq!(check(&fixture("root")), Ok(None));
}
#[test]
fn no_grant_on_a_partial_or_ambiguous_description() {
    for fault in [
        "missing",
        "disabled",
        "parent",
        "absent-status",
        "compat",
        "base",
        "size",
        "duplicate",
        "clock",
        "reset",
        "bad-handle",
        "mode",
        "no-mode",
        "pin",
        "address",
        "ambiguous",
        "overlap",
        "no-compatible",
    ] {
        assert!(check(&fixture(fault)).is_err(), "{fault}");
    }
}
#[test]
fn an_overlap_in_only_the_kernel_table_also_blocks_the_grant() {
    let data = fixture("");
    let tree = fdt::Tree::open(&data).unwrap();
    let mut records = table(&tree);
    records.add(b"other", 0, &[(0x7084ffc, 8)], &[]);
    assert!(twi::find(&tree, records.as_bytes()).is_err());
    assert!(twi::find(&tree, &records.as_bytes()[..5]).is_err());
}

#[test]
fn running_board_needs_no_write_and_a_different_bus_clock_is_refused() {
    let b = check(&fixture("")).unwrap().unwrap();
    let mut args = String::new();
    b.args(&mut args).unwrap();
    assert_eq!(args, "allwinner,sunxi-twi-v101 reg=0x7085000");
    for (clock, expected) in [(0x4000000, Ok(())), (0, Err(0x10)), (0x4000001, Err(0x10))] {
        let result = b.open(|node, reg, mask, value| {
            assert_eq!((mask, value), (0, 0));
            Ok::<_, ()>(match (node, reg) {
                (n, 0x10) if n == b.ccu => clock,
                (n, 0x19c) if n == b.ccu => 0x50005,
                (n, 4) if n == b.pins => 0xff33ff,
                (n, 0x18) if n == b.pins => 0x110011,
                (n, 0x24) if n == b.pins => 0x500005,
                _ => panic!("wrong node or offset"),
            })
        });
        assert_eq!(result, Ok(expected));
    }
}

#[test]
fn only_the_two_pins_and_controller_are_changed_and_readback_is_required() {
    let b = check(&fixture("")).unwrap().unwrap();
    let list = [(b.pins, 0x18, 0xff00, 0), (b.pins, 0x24, 0xf00000, 0x500000),
                (b.pins, 4, 0xff00, 0x3300), (b.ccu, 0x19c, 0x40000, 0x40000), (b.ccu, 0x19c, 4, 4)];
    for fail in 0..=list.len() {
        let mut writes = Vec::new();
        let result = b.open(|node, reg, mask, value| {
            if mask == 0 { return Ok::<_, ()>(match reg { 0x10 => 0x4000000, 0x18 => 0xffff, _ => 0 }); }
            writes.push((node, reg, mask, value));
            Ok(if writes.len() == fail + 1 { !value } else { value })
        });
        assert_eq!(writes, list[..(fail + 1).min(list.len())]);
        assert_eq!(result, Ok(if fail == list.len() { Ok(()) } else { Err(list[fail].1) }));
    }
    assert_eq!(b.open(|_, _, _, _| Err("unavailable")), Err("unavailable"));
}

// 205-KRN-0389: S_TWI0 opened as R_TWI2 is: APBS1 checked first, then PL0/PL1 and the controller's gate and reset, each
// read first and written only where it differs, and every write read back.
#[test]
fn the_pmic_bus_changes_only_pl0_pl1_and_its_own_gate_and_reset() {
    let b = twi::Binding { bus: 30, ccu: 11, pins: 15 };
    let list = [(15, 0x14, 0xff, 0), (15, 0x24, 0xf, 5), (15, 0, 0xff, 0x22), (11, 0x19c, 0x10000, 0x10000), (11, 0x19c, 1, 1)];
    for fail in 0..=list.len() {
        let mut writes = Vec::new();
        let result = b.open_pmic(|node, reg, mask, value| {
            if mask == 0 { return Ok::<_, ()>(match reg { 0x10 => 0x4000000, 0x14 => 0xff, _ => 0 }); }
            writes.push((node, reg, mask, value));
            Ok(if writes.len() == fail + 1 { !value } else { value })
        });
        assert_eq!(writes, list[..(fail + 1).min(list.len())]);
        assert_eq!(result, Ok(if fail == list.len() { Ok(()) } else { Err(list[fail].1) }));
    }
    // Linux's PL pins as read on the board (2026-12-16) with the gate and reset open need no write; another APBS1 is refused first.
    let linux = |_: usize, reg: usize, mask: u32, _: u32| -> Result<u32, ()> {
        assert_eq!(mask, 0);
        Ok(match reg { 0x10 => 0x4000000, 0x14 => 0x1111_1100, 0x24 => 0x0050_0005, 0 => 0xffff_1f22, 0x19c => 0x0005_0005, _ => 0 })
    };
    assert_eq!(b.open_pmic(linux), Ok(Ok(())));
    assert_eq!(b.open_pmic(|_, reg, mask, _| { assert_eq!((reg, mask), (0x10, 0)); Ok::<_, ()>(0x0300_0000) }), Ok(Err(0x10)));
}

// The A733's units on R_PIO's page in init's real start order, over the kernel's rule: a lent page takes no NODE_UPDATE,
// not even a read. `before_loan` is what init does with the clock chip's bus when it lends the page to aic8800.
fn start_in_order(before_loan: bool) -> (Vec<&'static str>, Option<Result<Result<(), usize>, &'static str>>) {
    const N: usize = abi::BOOT_IMAGES + abi::SERVICE_INSTANCES.len();
    let rtc_bus = check(&fixture("")).unwrap().unwrap();
    let pmic_bus = twi::Binding { bus: 30, ..rtc_bus };
    let lent = std::cell::Cell::new(false);
    let registers = std::cell::RefCell::new(std::collections::HashMap::from([((rtc_bus.ccu, 0x10), 0x0400_0000u32)]));
    let update = |node: usize, reg: usize, mask: u32, value: u32| {
        if node == rtc_bus.pins && lent.get() { return Err("rights"); }
        let mut registers = registers.borrow_mut();
        let word = registers.entry((node, reg)).or_insert(0);
        *word = *word & !mask | value & mask;
        Ok(*word)
    };
    let (mut page, mut order, mut rtc) = (r_pio::RPio::new(), Vec::new(), None);
    for unit in services::Order::<N>::of(&abi::BOOT_SERVICES, &abi::SERVICE_INSTANCES).units() {
        let name = if unit < abi::BOOT_IMAGES { abi::BOOT_SERVICES[unit] } else { abi::SERVICE_INSTANCES[unit - abi::BOOT_IMAGES] };
        match name {
            "sunxi_i2c#1" => assert_eq!(pmic_bus.open_pmic(update), Ok(Ok(()))),
            "aic8800" => page.lend(before_loan.then_some(&rtc_bus), update, || { lent.set(true); Ok(()) }).unwrap(),
            "sunxi_i2c" => rtc = Some(page.open_rtc_bus(&rtc_bus, update)),
            _ => continue,
        }
        order.push(name);
    }
    (order, rtc)
}

#[test]
fn the_clock_chips_bus_opens_though_aic8800_holds_its_pins_page_first() {
    // The order of 205-KRN-0400 alone: the board's `A733 R_TWI2 SETUP FAILED (Rights)` of 2026-12-19.
    assert_eq!(start_in_order(false), (vec!["sunxi_i2c#1", "aic8800", "sunxi_i2c"], Some(Err("rights"))));
    assert_eq!(start_in_order(true), (vec!["sunxi_i2c#1", "aic8800", "sunxi_i2c"], Some(Ok(Ok(())))));
}

#[test]
fn a_clock_chips_bus_that_does_not_open_never_stops_the_loan() {
    let b = check(&fixture("")).unwrap().unwrap();
    let mut page = r_pio::RPio::new();
    // Another APBS1 clock: refused at its check, the page lent all the same, and the bus's service hears the same answer.
    assert_eq!(page.lend(Some(&b), |_, _, _, _| Ok::<_, &str>(0), || Ok("page")), Ok("page"));
    assert_eq!(page.open_rtc_bus(&b, |_, _, _, _| panic!("opened twice")), Ok(Err(0x10)));
    // A loan the kernel refuses is said as it is; without the bus nothing is written.
    assert_eq!(r_pio::RPio::new().lend(None, |_, _, _, _| panic!("written"), || Err::<(), _>("busy")), Err("busy"));
}
