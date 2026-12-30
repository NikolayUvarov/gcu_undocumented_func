//! The POCO C40's nodes init may lend (100005-KRN-0361): each bound only on its exact tuple (the root's compatible, the
//! node's compatible, its ranges, `status = "okay"`), anything else refused with its reason; the eMMC host's page never
//! lent, on any board and whatever names it. Synthetic trees, not the phone's (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/jr510_nodes.rs"] mod jr510;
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


/// A node of a synthetic tree: its name, compatible strings (NUL-separated), ranges and status (None: no property).
/// `clock`: its clock-frequency; `panel`: a child SPI device of that compatible and status (the touch panel).
#[derive(Clone)]
struct N { name: &'static str, compatible: &'static str, ranges: Vec<(u64, u64)>, status: Option<&'static str>, host_ready: bool, gadget: Option<&'static str>, clock: Option<u32>, extra: Option<&'static str>, panel: Option<(&'static str, &'static str)> }
fn n(name: &'static str, compatible: &'static str, ranges: &[(u64, u64)]) -> N { N { name, compatible, ranges: ranges.to_vec(), status: Some("okay"), host_ready: false, gadget: None, clock: None, extra: None, panel: None } }

const ROOT: &str = "xiaomi,frost\0jlq,jr510";
fn sd() -> N { n("mmc@34456000", "jlq,sdhci-jlq", &[(0x34456000, 0x1000)]) }
fn dwc2() -> N { n("usb@30740000", "jlq,dwc2-usb\0snps,dwc2", &[(0x30740000, 0x40000)]) }
fn spmi() -> N { n("spmi@21c40000", "qcom,spmi-pmic-arb", &[(0x21c40000, 0x1100), (0x21e00000, 0x2000000), (0x23e00000, 0x100000), (0x23f00000, 0xa0000), (0x21c0a000, 0x26000)]) }
// ssi1 as U-Boot's ft_board_setup leaves it after `mind_touch` held: okay, its input clock, the panel a child.
fn ssi1() -> N { N { clock: Some(80_000_000), panel: Some(("novatek,NVT-ts-spi", "okay")), ..n("spi@34102000", "jlq,jlq-spi", &[(0x34102000, 0x1000)]) } }
fn gpio() -> N { n("gpio@3450d000", "jlq,jr510-gpio", &[(0x3450d000, 0x1000)]) }
fn dsi() -> N { n("dsi@30620000", "jlq,dw-mipi-dsi", &[(0x30620000, 0x1000)]) }
fn uart() -> N { n("serial@3450f000", "snps,dw-apb-uart\0ns16550a", &[(0x3450f000, 0x1000)]) }

fn tree(root: &str, nodes: &[N]) -> Vec<u8> { with_chosen(root, nodes, None, None) }

fn with_chosen(root: &str, nodes: &[N], mark: Option<&[u8]>, utc: Option<&[u8]>) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", root).cells("#address-cells", &[2]).cells("#size-cells", &[2]);
    if mark.is_some() || utc.is_some() {
        w.begin("chosen");
        if let Some(m) = mark { w.prop("mind,sd-autoboot", m); }
        if let Some(t) = utc { w.prop("mind,pmic-utc", t); }
        w.end();
    }
    for node in nodes {
        w.begin(node.name).text("compatible", node.compatible);
        let cells: Vec<u32> = node.ranges.iter().flat_map(|&(a, s)| [(a >> 32) as u32, a as u32, (s >> 32) as u32, s as u32]).collect();
        w.cells("reg", &cells);
        if let Some(status) = node.status { w.text("status", status); }
        if node.host_ready {
            w.prop(if node.compatible == "qcom,icnss" { jr510::MODEM_OK } else { jr510::DWC2_HOST_READY }, &[]);
        }
        if let Some(serial) = node.gadget {
            w.text(jr510::DWC2_GADGET_READY, serial);
            w.cells("mind,bench-utc", &[1_797_344_000]);
        }
        if let Some(hz) = node.clock { w.cells("clock-frequency", &[hz]); }
        if let Some(property) = node.extra { w.cells(property, &[0]); }
        // An SPI child: chip select 0 on ssi1's bus, not the CPU's, so not in the table either.
        if let Some((compatible, status)) = node.panel {
            w.cells("#address-cells", &[1]).cells("#size-cells", &[0]);
            w.begin("touchscreen@0").text("compatible", compatible).cells("reg", &[0]).text("status", status).end();
        }
        // The arbiter's SPMI children: addresses on its bus, never the CPU's (no `ranges`), so not in the table.
        if node.compatible == "qcom,spmi-pmic-arb" {
            w.cells("#address-cells", &[2]).cells("#size-cells", &[0]);
            w.begin("pmic@0").text("compatible", "qcom,pm6125\0qcom,spmi-pmic").cells("reg", &[0, 0]).end();
        }
        w.end();
    }
    w.end(); w.finish()
}

#[test]
fn only_the_marked_frost_sd_slots_skip_fastboot() {
    let utc = 1_797_344_000u32.to_be_bytes();
    let valid = [sd(), spmi()];
    let n = discover(&with_chosen(ROOT, &valid, Some(&[]), Some(&utc)));
    for slot in 0..=u8::MAX {
        assert_eq!(n.autonomous_slot(slot), matches!(slot, 1 | 2));
    }
    assert_eq!(n.pmic_utc, Some(1_797_344_000));
    let mut usb = dwc2();
    usb.gadget = Some("test");
    for blob in [
        with_chosen(ROOT, &valid, None, Some(&utc)),
        with_chosen(ROOT, &valid, Some(&[0]), Some(&utc)),
        with_chosen("other,board", &valid, Some(&[]), Some(&utc)),
        with_chosen(ROOT, &[spmi()], Some(&[]), Some(&utc)),
        with_chosen(ROOT, &[sd()], Some(&[]), Some(&utc)),
        with_chosen(ROOT, &[sd(), spmi(), usb], Some(&[]), Some(&utc)),
    ] {
        let n = discover(&blob);
        assert!(!n.autonomous_slot(1));
        assert_eq!(n.pmic_utc, None);
    }
}

#[test]
fn absent_or_out_of_range_pmic_time_does_not_invent_utc() {
    for utc in [None, Some(&[1, 2, 3][..]), Some(&1_767_225_599u32.to_be_bytes()), Some(&4_102_444_800u32.to_be_bytes())] {
        let n = discover(&with_chosen(ROOT, &[sd(), spmi()], Some(&[]), utc));
        assert!(n.autonomous_slot(2));
        assert_eq!(n.pmic_utc, None);
    }
}

fn discover(blob: &[u8]) -> jr510::Nodes {
    let tree = fdt::Tree::open(blob).unwrap();
    let mut table = nodes::Nodes::new();
    fdt::devices(&tree, |d| { table.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &[]); });
    jr510::find(&tree, table.as_bytes())
}

fn refusals(n: &jr510::Nodes) -> Vec<(usize, jr510::Refusal)> { n.refused.iter().flatten().copied().collect() }
use jr510::Refusal::*;

#[test]
fn the_phones_tree_binds_its_three_nodes() {
    let n = discover(&tree(ROOT, &[uart(), spmi(), dwc2(), sd()]));
    assert_eq!((n.spmi, n.dwc2, n.sd_host), (Some(1), Some(2), Some(3)));
    assert_eq!((n.never, n.refused_count), (0, 0));
}

#[test]
fn the_emmc_host_is_never_lent_whatever_names_it() {
    // Its own compatible, another, one sharing its page, one reaching into it: each refused and never lent, on any root.
    for root in [ROOT, "other,board"] {
        for emmc in [n("mmc@34458000", "jlq,sdhci-jlq", &[(0x34458000, 0x1000)]), n("x@34458000", "vendor,anything", &[(0x34458000, 0x4)]),
                     n("y@34458800", "vendor,neighbour", &[(0x34458800, 0x100)]), n("z@34457000", "vendor,wide", &[(0x34457000, 0x1001)]),
                     n("w@10000", "vendor,second-range", &[(0x10000, 0x1000), (0x34458ffc, 4)])] {
            let found = discover(&tree(root, &[uart(), emmc, sd()]));
            assert!(found.never_lent(1), "{root}");
            assert!(!found.never_lent(0) && !found.never_lent(2));
            assert_eq!(refusals(&found)[0], (1, Emmc));
        }
    }
    // A "microSD host" over the eMMC host's page binds nothing.
    let found = discover(&tree(ROOT, &[n("mmc@34458000", "jlq,sdhci-jlq", &[(0x34458000, 0x1000)])]));
    assert_eq!((found.sd_host, refusals(&found)), (None, vec![(0, Emmc)]));
    // The page before and the page after are not the eMMC host's.
    let found = discover(&tree(ROOT, &[n("a@34457000", "vendor,a", &[(0x34457000, 0x1000)]), n("b@34459000", "vendor,b", &[(0x34459000, 0x1000)])]));
    assert_eq!((found.never, found.refused_count), (0, 0));
}

#[path = "../init/src/jr510_bt.rs"] mod bt;
#[path = "fdt_edit.rs"] mod bt_edit;

fn bt_tree() -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", ROOT).cells("#address-cells", &[2]).cells("#size-cells", &[2]).cells("interrupt-parent", &[1]);
    w.begin("gic").text("compatible", "arm,gic-v3").prop("interrupt-controller", &[]).cells("#interrupt-cells", &[3])
        .cells("phandle", &[1]).cells("reg", &[0,0x30800000,0,65536,0,0x30840000,0,0x100000]).end();
    w.begin("serial@3450f000").text("compatible", "ns16550a").cells("reg", &[0,0x3450f000,0,4096]).cells("interrupts", &[0,47,4]).end();
    w.begin("uart@30704000").text("compatible", "jlq,jlq-uart").text("status", "okay")
        .cells("reg", &[0,0x30704000,0,4096]).cells("interrupts", &[0,45,4]).cells("fifo_size", &[16])
        .prop("support_mctrl", &[]).prop("support_qcom_bt", &[]).prop("mind,bt-pio-ready", &[]).end();
    w.end(); w.finish()
}

fn bt_port(blob: &[u8]) -> Option<bt::Uart> {
    let tree = fdt::Tree::open(blob).unwrap();
    let mut table = nodes::Nodes::new();
    fdt::devices(&tree, |d| {
        table.add(d.compatible, if d.console { abi::NODE_CONSOLE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]);
    });
    bt::find(&tree, table.as_bytes())
}

#[test]
fn uart1_power_refusal_lends_nothing_and_consent_lends_only_the_page_and_spi() {
    let port = bt_port(&bt_tree()).unwrap();
    let mut calls = 0;
    assert_eq!(port.grants(|| { calls += 1; false }), None);
    assert_eq!(calls, 1);
    assert_eq!(port.grants(|| true).unwrap(), [
        (abi::SLOT_DEV0, abi::PLATFORM_MMIO, 1, 0),
        (abi::SLOT_IRQ, abi::PLATFORM_NODE_IRQ, 1, 0),
    ]);
}

#[test]
fn uart1_no_implicit_grant_from_a_vendor_tree_or_a_console() {
    use bt_edit::{cells, edit, text, Edit::*};
    let u = "uart@30704000";
    for change in [
        Set("", "compatible", text("other")), Set(u, "status", text("disabled")),
        Drop(u, "support_mctrl"), Drop(u, "support_qcom_bt"), Drop(u, "mind,bt-pio-ready"),
        Set(u, "rx_use_dma", vec![]), Set(u, "tx_use_dma", vec![]),
        Set(u, "reg", cells(&[0,0x30704000,0,4096,0,0x34510510,0,4])),
        Set(u, "interrupts", cells(&[0,115,4])), Set(u, "interrupts", cells(&[0,45,1])),
        Child("", "chosen", vec![("stdout-path", text("/uart@30704000"))]),
        Set("serial@3450f000", "reg", cells(&[0,0x30704ff0,0,4])),
        Set("serial@3450f000", "interrupts", cells(&[0,45,4])),
    ] { assert!(bt_port(&edit(&bt_tree(), &[change])).is_none()); }
}

#[test]
fn a_foreign_root_binds_nothing() {
    let found = discover(&tree("xiaomi,frost", &[spmi(), dwc2(), sd()]));
    assert_eq!((found.spmi, found.dwc2, found.sd_host), (None, None, None));
    assert_eq!(refusals(&found), vec![(0, Board), (1, Board), (2, Board)]);
    let found = discover(&tree("other,board", &[sd()]));
    assert_eq!(refusals(&found), vec![(0, Board)]);
}

#[test]
fn a_malformed_node_is_refused_with_its_reason() {
    let mut wide = sd(); wide.ranges = vec![(0x34456000, 0x2000)];
    let mut moved = dwc2(); moved.ranges = vec![(0x30750000, 0x40000)];
    let mut more = sd(); more.compatible = "jlq,sdhci-jlq\0snps,dwcmshc";
    let mut only = dwc2(); only.compatible = "jlq,dwc2-usb";
    let mut unsaid = spmi(); unsaid.status = None;
    let mut ok = sd(); ok.status = Some("ok");
    let mut four = spmi(); four.ranges.pop();
    let mut cnfg = spmi(); cnfg.ranges[4] = (0x21c0b000, 0x26000);
    for (node, why) in [(wide, Ranges), (moved, Ranges), (more, Compatible), (only, Compatible), (unsaid, Status), (ok, Status), (four, Ranges), (cnfg, Ranges)] {
        let found = discover(&tree(ROOT, &[node]));
        assert_eq!((found.sd_host, found.dwc2, found.spmi), (None, None, None));
        assert_eq!(refusals(&found), vec![(0, why)]);
    }
    // A disabled node is not in the table at all: nothing bound, nothing to refuse.
    let mut off = sd(); off.status = Some("disabled");
    let found = discover(&tree(ROOT, &[off]));
    assert_eq!((found.sd_host, found.refused_count), (None, 0));
}

#[test]
fn the_microsd_hosts_page_is_lent_alone() {
    let found = discover(&tree(ROOT, &[sd(), n("x@34456800", "vendor,neighbour", &[(0x34456800, 0x100)])]));
    assert_eq!((found.sd_host, refusals(&found)), (None, vec![(0, Neighbour)]));
    let found = discover(&tree(ROOT, &[sd(), n("x@34455000", "vendor,below", &[(0x34455000, 0x1000)])]));
    assert_eq!((found.sd_host, found.refused_count), (Some(0), 0));
}

#[test]
fn a_second_node_of_a_kind_is_refused() {
    let found = discover(&tree(ROOT, &[dwc2(), n("usb@30740001", "jlq,dwc2-usb\0snps,dwc2", &[(0x30740000, 0x40000)])]));
    assert_eq!(found.dwc2, Some(0));
    assert_eq!(refusals(&found), vec![(1, Second)]);
}

#[test]
fn the_arbiters_ranges_are_its_four_kept() {
    assert_eq!(jr510::SPMI.ranges[jr510::SPMI_OBSERVER], (0x23e00000, 0x100000));
    assert_eq!(jr510::SPMI_OBSERVER_EE0, (0, 512 * 0x80));
    let found = discover(&tree(ROOT, &[spmi()]));
    assert_eq!(found.spmi, Some(0));
}

#[test]
fn the_dwc2_is_lent_only_with_u_boots_mark_of_the_host_role() {
    // U-Boot marks every DWC2 okay; only one it set up for the host role bears `mind,usb-host` (100005-DRV-0151).
    let found = discover(&tree(ROOT, &[spmi(), dwc2(), sd()]));
    assert_eq!((found.dwc2, found.dwc2_host_ready), (Some(1), false));
    let mut ready = dwc2(); ready.host_ready = true;
    let found = discover(&tree(ROOT, &[spmi(), ready.clone(), sd()]));
    assert_eq!((found.dwc2, found.dwc2_host_ready, found.refused_count), (Some(1), true, 0));
    // The mark on another node, or on a DWC2 refused, readies nothing.
    let mut marked = sd(); marked.host_ready = true;
    assert!(!discover(&tree(ROOT, &[dwc2(), marked])).dwc2_host_ready);
    let mut moved = ready.clone(); moved.ranges = vec![(0x30750000, 0x40000)];
    assert_eq!(discover(&tree(ROOT, &[moved])).dwc2_host_ready, false);
    assert_eq!(discover(&tree("other,board", &[ready])).dwc2_host_ready, false);
}

#[test]
fn the_dwc2_is_lent_for_the_device_role_with_u_boots_other_mark_and_its_serial_number() {
    // `mind,usb-gadget` = the phone's serial number (100005-DRV-0152).
    let mut gadget = dwc2(); gadget.gadget = Some("431396a4");
    let found = discover(&tree(ROOT, &[spmi(), gadget.clone(), sd()]));
    assert_eq!((found.dwc2, found.dwc2_gadget_ready, found.dwc2_host_ready, found.serial()), (Some(1), true, false, "431396a4"));
    assert_eq!(found.bench_utc, Some(1_797_344_000));
    let mut bad = tree(ROOT, &[gadget.clone()]);
    let pos = bad.windows(4).position(|w| w == 1_797_344_000u32.to_be_bytes()).unwrap();
    bad[pos..pos + 4].fill(0);
    assert_eq!(discover(&bad).bench_utc, None);
    // Both marks: the host's wins and no device is lent.
    let mut both = gadget.clone(); both.host_ready = true;
    let found = discover(&tree(ROOT, &[both]));
    assert_eq!((found.dwc2_host_ready, found.dwc2_gadget_ready, found.serial()), (true, false, ""));
    assert_eq!(found.bench_utc, None);
    // A serial number that is not letters and digits, or too long, is not kept; the mark still readies the device.
    for bad in ["", "43/1396a4", "a b", "123456789012345678901234567890123"] {
        let mut odd = dwc2(); odd.gadget = Some(bad);
        let found = discover(&tree(ROOT, &[odd]));
        assert_eq!((found.dwc2_gadget_ready, found.serial()), (true, ""), "{:?}", bad);
    }
    // The mark on another node, or on another board, readies nothing.
    let mut marked = sd(); marked.gadget = Some("1");
    assert!(!discover(&tree(ROOT, &[dwc2(), marked])).dwc2_gadget_ready);
    assert!(!discover(&tree("other,board", &[gadget])).dwc2_gadget_ready);
}

// A DWC2's GSNPSID and GRSTCTL: the reset's end after `after` reads, CSFTRST cleared (before 4.20a) or CSFTRST_DONE set.
fn halted(id: u32, after: Option<usize>) -> (bool, Vec<(usize, u32)>) {
    use std::cell::RefCell;
    let (writes, reads, grstctl) = (RefCell::new(Vec::new()), RefCell::new(0usize), RefCell::new(0u32));
    let done = jr510::halt_dwc2(
        |at| Some(match at {
            0x40 => id,
            0x10 => { *reads.borrow_mut() += 1; if after.is_some_and(|a| *reads.borrow() > a) { let g = *grstctl.borrow(); if id & 0xFFFF >= 0x420A { g | 1 << 29 } else { g & !1 } } else { *grstctl.borrow() } }
            _ => 0,
        }),
        |at, v| { writes.borrow_mut().push((at, v)); if at == 0x10 { *grstctl.borrow_mut() = v & 1; } true },
        || {});
    (done, writes.into_inner())
}

#[test]
fn the_dwc2_is_halted_by_its_soft_reset_and_a_gated_one_never_written() {
    assert_eq!(halted(0x4F54_330A, Some(2)), (true, vec![(0x10, 1)]));
    assert_eq!(halted(0x4F54_430A, Some(1)), (true, vec![(0x10, 1), (0x10, 1 << 29)]), "4.20a: CSFTRST_DONE written back, CSFTRST cleared");
    assert_eq!(halted(0x4F54_330A, None), (false, vec![(0x10, 1)]), "a reset that never ends");
    for gated in [0, u32::MAX, 0x5533_330A] { assert_eq!(halted(gated, Some(0)), (false, vec![]), "{:08X}", gated); }
}

#[test]
fn wcn_requires_the_complete_unambiguous_authenticated_live_handoff() {
    let mut good = jr510::WCN.map(|(c, base, len)| n(c, c, &[(base, len)]));
    assert_eq!(discover(&tree(ROOT, &good)).wcn, None);
    good[5].host_ready = true;
    assert_eq!(discover(&tree(ROOT, &good)).wcn, Some([0, 1, 2, 3, 4, 5, 6]));
    assert_eq!(discover(&tree("other,board", &good)).wcn, None);
    let mut reversed = good.clone();
    reversed.reverse();
    assert_eq!(discover(&tree(ROOT, &reversed)).wcn, Some([6, 5, 4, 3, 2, 1, 0]));
    for i in 0..good.len() {
        let mut bad = good.clone();
        bad[i].ranges[0].1 += 4096;
        assert_eq!(discover(&tree(ROOT, &bad)).wcn, None);
        let mut bad = good.clone();
        bad[i].status = Some("disabled");
        assert_eq!(discover(&tree(ROOT, &bad)).wcn, None);
        let mut bad = good.to_vec();
        bad.push(good[i].clone());
        assert_eq!(discover(&tree(ROOT, &bad)).wcn, None);
        bad.pop();
        bad.push(n("other", "vendor,other", &[(good[i].ranges[0].0, 4096)]));
        assert_eq!(discover(&tree(ROOT, &bad)).wcn, None);
        bad.pop();
        bad.remove(i);
        assert_eq!(discover(&tree(ROOT, &bad)).wcn, None);
    }
}

#[test]
fn the_touch_panels_bus_binds_with_its_clock_and_panel() {
    // ssi1 and the GPIO block, each on its exact tuple; the panel child is not in the table.
    let blob = tree(ROOT, &[uart(), spmi(), ssi1(), gpio(), sd()]);
    let n = discover(&blob);
    assert_eq!((n.ssi1, n.gpio, n.sd_host, n.spmi), (Some(2), Some(3), Some(4), Some(1)));
    assert_eq!((n.touch_hz, n.refused_count), (Some(80_000_000), 0));
    let tree = fdt::Tree::open(&blob).unwrap();
    let mut listed = Vec::new();
    fdt::devices(&tree, |d| listed.push(d.compatible.to_vec()));
    assert!(!listed.iter().any(|c| c == b"novatek,NVT-ts-spi"));
}

#[test]
fn the_touch_panel_needs_u_boots_clock_and_an_enabled_panel() {
    // Without U-Boot's clock-frequency, with one out of range, without the panel, with it disabled or another device:
    // ssi1 is bound, but nvt_ts gets no clock and is not started.
    let mut unclocked = ssi1(); unclocked.clock = None;
    let mut slow = ssi1(); slow.clock = Some(999_999);
    let mut fast = ssi1(); fast.clock = Some(800_000_001);
    let mut bare = ssi1(); bare.panel = None;
    let mut off = ssi1(); off.panel = Some(("novatek,NVT-ts-spi", "disabled"));
    let mut other = ssi1(); other.panel = Some(("focaltech,fts", "okay"));
    for node in [unclocked, slow, fast, bare, off, other] {
        let found = discover(&tree(ROOT, &[node, gpio()]));
        assert_eq!((found.ssi1, found.gpio, found.touch_hz), (Some(0), Some(1), None));
    }
    // A disabled ssi1 (U-Boot's own tree, before `mind_touch`) is not in the table: nothing bound.
    let mut disabled = ssi1(); disabled.status = Some("disabled");
    let found = discover(&tree(ROOT, &[disabled, gpio()]));
    assert_eq!((found.ssi1, found.touch_hz, found.refused_count), (None, None, 0));
}

#[test]
fn the_touch_buses_pages_are_lent_alone_and_exact() {
    let found = discover(&tree(ROOT, &[ssi1(), n("x@34102800", "vendor,neighbour", &[(0x34102800, 0x100)])]));
    assert_eq!((found.ssi1, found.touch_hz, refusals(&found)), (None, None, vec![(0, Neighbour)]));
    let found = discover(&tree(ROOT, &[gpio(), n("x@3450d400", "vendor,neighbour", &[(0x3450d400, 0x100)])]));
    assert_eq!((found.gpio, refusals(&found)), (None, vec![(0, Neighbour)]));
    let mut wide = gpio(); wide.ranges = vec![(0x3450d000, 0x2000)];
    let mut foreign = ssi1(); foreign.compatible = "jlq,jlq-spi\0snps,dw-apb-ssi";
    for (node, why) in [(wide, Ranges), (foreign, Compatible)] {
        let found = discover(&tree(ROOT, &[node]));
        assert_eq!((found.ssi1, found.gpio, refusals(&found)), (None, None, vec![(0, why)]));
    }
    let found = discover(&tree("other,board", &[ssi1(), gpio()]));
    assert_eq!(refusals(&found), vec![(0, Board), (1, Board)]);
}

#[test]
fn the_dsi_host_is_bound_alone_for_the_backlight() {
    // 100005-MOB-0043: pmic_keys's backlight; the page lent alone, on its exact tuple.
    let found = discover(&tree(ROOT, &[spmi(), dsi()]));
    assert_eq!((found.spmi, found.dsi, found.refused_count), (Some(0), Some(1), 0));
    let found = discover(&tree(ROOT, &[dsi(), n("x@30620800", "vendor,neighbour", &[(0x30620800, 0x100)])]));
    assert_eq!((found.dsi, refusals(&found)), (None, vec![(0, Neighbour)]));
    let mut wide = dsi(); wide.ranges = vec![(0x30620000, 0x2000)];
    let found = discover(&tree(ROOT, &[wide]));
    assert_eq!((found.dsi, refusals(&found)), (None, vec![(0, Ranges)]));
    assert_eq!(jr510::BACKLIGHT_ON, 0x400);
}

#[test]
fn sd_touch_preserves_both_slots_and_pmic_time_without_a_dsi_grant() {
    let utc = 1_797_344_000u32.to_be_bytes();
    for panel in [true, false] {
        let mut spi = ssi1();
        if !panel { spi.panel = None; }
        let n = discover(&with_chosen(ROOT, &[sd(), spmi(), spi, gpio()], Some(&[]), Some(&utc)));
        assert!(n.autonomous_slot(1) && n.autonomous_slot(2));
        assert_eq!((n.pmic_utc, n.bench_utc), (Some(1_797_344_000), None));
        assert_eq!((n.ssi1, n.gpio, n.dsi), (Some(2), Some(3), None));
        assert_eq!(n.touch_hz, panel.then_some(80_000_000));
    }
}

#[test]
fn panel_and_station_require_independent_handoffs() {
    let mut radio = jr510::WCN.map(|(c, base, len)| n(c, c, &[(base, len)]));
    radio[5].host_ready = true;
    let mut all = vec![ssi1(), gpio(), sd(), spmi()];
    all.extend(radio);
    let found = discover(&tree(ROOT, &all));
    let wcn = Some([4, 5, 6, 7, 8, 9, 10]);
    assert_eq!((found.ssi1, found.gpio, found.touch_hz), (Some(0), Some(1), Some(80_000_000)));
    assert_eq!((found.wcn, found.refused_count), (wcn, 0));
    all[9].host_ready = false;
    let panel = discover(&tree(ROOT, &all));
    assert_eq!((panel.touch_hz, panel.wcn), (Some(80_000_000), None));
    all[9].host_ready = true;
    all[0].panel = None;
    let station = discover(&tree(ROOT, &all));
    assert_eq!((station.touch_hz, station.wcn), (None, wcn));
}

#[test]
fn i2c5_only_on_the_clocked_frost_bus_away_from_touch_and_other_devices() {
    let good = N { clock: Some(66_666_667), ..n("i2c@34100000", "jlq,jr510-i2c5", &[(0x34100000, 4096)]) };
    let found = discover(&tree(ROOT, &[ssi1(), gpio(), good.clone(), dsi()]));
    assert_eq!((found.i2c5, found.ssi1, found.gpio, found.dsi, found.refused_count),
               (Some(2), Some(0), Some(1), Some(3), 0));
    assert_eq!(discover(&tree("xiaomi,other", &[good.clone()])).i2c5, None);
    assert_eq!(discover(&tree(ROOT, &[ssi1(), gpio(), dsi()])).i2c5, None);
    for bad in [
        N { name: "i2c@34101000", ..good.clone() },
        N { compatible: "snps,designware-i2c", ..good.clone() },
        N { compatible: "jlq,jr510-i2c5\0snps,designware-i2c", ..good.clone() },
        N { clock: None, ..good.clone() },
        N { clock: Some(19_200_000), ..good.clone() },
        N { status: Some("disabled"), ..good.clone() },
        N { status: None, ..good.clone() },
        N { ranges: vec![(0x34100000, 8192)], ..good.clone() },
        N { ranges: vec![(0x34100000, 4096), (0x34101000, 4096)], ..good.clone() },
        N { ranges: vec![(0x34458000, 4096)], ..good.clone() },
        N { extra: Some("interrupts"), ..good.clone() },
        N { extra: Some("interrupts-extended"), ..good.clone() },
        N { extra: Some("clock-frequency"), ..good.clone() },
    ] {
        assert_eq!(discover(&tree(ROOT, &[bad])).i2c5, None);
    }
    for other in [good.clone(), n("alias", "vendor,other", &[(0x34100fff, 1)]),
                  n("other", "jlq,jr510-i2c5", &[(0x34101000, 4096)])] {
        assert_eq!(discover(&tree(ROOT, &[good.clone(), other])).i2c5, None);
    }
}

#[path = "../common/jr510_gauge.rs"] mod gauge;

fn gauge_tree(root: &str, count: usize, status: &str, speed: u32, line: u32) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", root).cells("#address-cells", &[2]).cells("#size-cells", &[2]).cells("interrupt-parent", &[1]);
    w.begin("interrupt-controller@30800000").text("compatible", "arm,gic-v3")
        .prop("interrupt-controller", &[]).cells("#interrupt-cells", &[3]).cells("phandle", &[1])
        .cells("reg", &[0,0x30800000,0,0x10000, 0,0x30840000,0,0x100000]).end();
    for _ in 0..count {
        w.begin("i2c@30706000").text("compatible", "jlq,jr510-i2c6").text("status", status).prop("mind,clock-ready", &[])
            .cells("reg", &[0,0x30706000,0,0x1000]).cells("interrupts", &[0,line,4]).cells("clock-frequency", &[speed]).end();
    }
    w.end(); w.finish()
}

fn gauge_table(tree: &fdt::Tree) -> nodes::Nodes {
    let mut table = nodes::Nodes::new();
    fdt::devices(tree, |d| {
        table.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]);
    });
    table
}

#[test]
fn gauge_detects_only_the_enrolled_bus_on_frost() {
    for (board, count, state, expected) in [
        (ROOT, 1, "okay", Some(0)), (ROOT, 0, "okay", None),
        (ROOT, 1, "disabled", None), ("jlq,jr510", 1, "okay", None),
    ] {
        let blob = gauge_tree(board, count, state, 100_000, 54);
        let t = fdt::Tree::open(&blob).unwrap();
        assert_eq!(gauge::discover(&t, gauge_table(&t).as_bytes()), Ok(expected));
    }
}

#[test]
fn gauge_rejects_ambiguous_or_inconsistent_handoffs() {
    for (count, status, speed, irq) in [(2,"okay",100_000,54), (1,"ok",100_000,54), (1,"okay",400_000,54), (1,"okay",100_000,36)] {
        let blob = gauge_tree(ROOT, count, status, speed, irq);
        let t = fdt::Tree::open(&blob).unwrap();
        assert!(gauge::discover(&t, gauge_table(&t).as_bytes()).is_err());
    }
    let blob = gauge_tree(ROOT, 1, "okay", 100_000, 54);
    let t = fdt::Tree::open(&blob).unwrap();
    for (addr, line, flags) in [(0x30706000,54,abi::NODE_MORE), (0x30706000,54,abi::NODE_CONSOLE),
                              (0x30706000,36,0), (0x34100000,54,0), (0x34458000,54,0)] {
        let mut table = nodes::Nodes::new();
        table.add(b"jlq,jr510-i2c6", flags, &[(addr,4096)], &[line]);
        assert!(gauge::discover(&t, table.as_bytes()).is_err());
    }
    assert!(gauge::discover(&t, &[]).is_err());
    assert!(gauge::discover(&t, nodes::Nodes::new().as_bytes()).is_err());
}

#[test]
fn gauge_rejects_a_shared_page_shared_irq_and_incomplete_platform_table() {
    let blob = gauge_tree(ROOT, 1, "okay", 100_000, 54);
    let t = fdt::Tree::open(&blob).unwrap();
    for (addr, irq) in [(0x30705fff, 53), (0x30706fff, 53), (0x30707000, 54)] {
        let mut table = gauge_table(&t);
        table.add(b"other", 0, &[(addr, 2)], &[irq]);
        assert!(gauge::discover(&t, table.as_bytes()).is_err());
    }
    let mut table = gauge_table(&t);
    for _ in 0..abi::PLATFORM_NODES_MAX { table.add(b"other", 0, &[(0x30707000, 4)], &[]); }
    assert!(gauge::discover(&t, table.as_bytes()).is_err());
}

#[test]
fn gauge_requires_the_loader_clock_witness() {
    let mut blob = gauge_tree(ROOT, 1, "okay", 100_000, 54);
    let start = blob.windows(16).position(|s| s == b"mind,clock-ready").unwrap();
    blob[start] = b'x';
    let t = fdt::Tree::open(&blob).unwrap();
    assert!(gauge::discover(&t, gauge_table(&t).as_bytes()).is_err());
}
