//! The boards' thermal sensors init binds (100004-KRN-0371): Zero 3 (H616) and H5, each bound only on its exact tuple in
//! the board's own tree (tests/data/fdt, Linux v6.12's), an enabled GPADC or LRADC on the Zero 3's page refused, the
//! masked writes the list's (none where bits are already set), and the `sid=` argument from pure reads of the calibration
//! words alone. Trees, not the boards (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/sunxi_ths_nodes.rs"] mod ths;
#[path = "fdt_edit.rs"] mod fdt_edit;

use fdt_edit::{cells, edit, text, Edit};
use std::collections::HashMap;

const ZERO3: &[u8] = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");
const H5: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");
const Z3_THS: &str = "thermal-sensor@5070400";
const H5_THS: &str = "thermal-sensor@1c25000";

fn table(tree: &fdt::Tree) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    fdt::devices(tree, |d| { t.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    t
}

fn bind(blob: &[u8]) -> Result<Option<(ths::Binding, nodes::Nodes)>, &'static str> {
    let tree = fdt::Tree::open(blob).unwrap();
    let t = table(&tree);
    Ok(ths::find(&tree, t.as_bytes())?.map(|b| (b, t)))
}

#[test]
fn both_boards_trees_bind_their_thermal_sensor() {
    let (b, t) = bind(ZERO3).unwrap().unwrap();
    assert_eq!(t.get(b.ths).unwrap().compatible(), b"allwinner,sun50i-h616-ths");
    assert_eq!(t.get(b.ccu).unwrap().compatible(), b"allwinner,sun50i-h616-ccu");
    assert_eq!(t.get(b.syscon.unwrap()).unwrap().compatible(), b"allwinner,sun50i-h616-system-control");
    assert_eq!(t.get(b.sid).unwrap().compatible(), b"allwinner,sun50i-h616-sid");
    assert_eq!(b.offset(), 0x400);

    let (b, t) = bind(H5).unwrap().unwrap();
    assert_eq!(t.get(b.ths).unwrap().compatible(), b"allwinner,sun50i-h5-ths");
    assert_eq!(t.get(b.ccu).unwrap().compatible(), b"allwinner,sun50i-h5-ccu");
    assert_eq!(b.syscon, None);
    assert_eq!(t.get(b.sid).unwrap().compatible(), b"allwinner,sun50i-h5-sid");
    assert_eq!(b.offset(), 0);
}

#[test]
fn an_enabled_gpadc_or_lradc_or_neighbour_on_the_page_is_refused() {
    // KRN-0371 review condition 1: GPADC (0x05070000) and LRADC (0x05070800) share the Zero 3's THS page.
    let gpadc_on = edit(ZERO3, &[Edit::Set("adc@5070000", "status", text("okay"))]);
    assert_eq!(bind(&gpadc_on).err(), Some("ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"));
    let lradc_on = edit(ZERO3, &[Edit::Set("lradc@5070800", "status", text("okay"))]);
    assert_eq!(bind(&lradc_on).err(), Some("ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"));
    let h5_neighbour = edit(H5, &[Edit::Child("soc", "neighbour@1c25800", vec![("compatible", text("vendor,x")), ("reg", cells(&[0x1c25800, 0x100]))])]);
    assert_eq!(bind(&h5_neighbour).err(), Some("ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"));
}

#[test]
fn each_field_that_differs_is_refused_with_its_reason() {
    let cases: Vec<(&[u8], Vec<Edit>, &str)> = vec![
        (ZERO3, vec![Edit::Set(Z3_THS, "status", text("disabled"))], "THE THERMAL SENSOR IS NOT ENABLED IN THE TREE"),
        (ZERO3, vec![Edit::Set(Z3_THS, "reg", cells(&[0x5071400, 0x400]))], "NO SINGLE NODE OF THE THERMAL SENSOR AT ITS ADDRESS"),
        (ZERO3, vec![Edit::Set(Z3_THS, "clocks", cells(&[0x2, 0x55]))], "THE THERMAL SENSOR'S CLOCKS ARE NOT THE PROFILE'S"),
        (ZERO3, vec![Edit::Set(Z3_THS, "resets", cells(&[0x2, 0x22]))], "THE THERMAL SENSOR'S RESET IS NOT THE PROFILE'S"),
        (ZERO3, vec![Edit::Drop(Z3_THS, "allwinner,sram")], "THE THERMAL SENSOR'S SYSTEM CONTROLLER IS NOT NAMED"),
        (ZERO3, vec![Edit::Drop(Z3_THS, "nvmem-cells")], "THE THERMAL SENSOR'S CALIBRATION CELL IS NOT NAMED"),
        (ZERO3, vec![Edit::Set("thermal-sensor-calibration@14", "reg", cells(&[0x18, 8]))], "THE CALIBRATION CELL'S RANGE IS NOT THE PROFILE'S"),
        (H5, vec![Edit::Set(H5_THS, "status", text("disabled"))], "THE THERMAL SENSOR IS NOT ENABLED IN THE TREE"),
        (H5, vec![Edit::Set(H5_THS, "clocks", cells(&[0x3, 0x37]))], "THE THERMAL SENSOR'S CLOCKS ARE NOT THE PROFILE'S"),
        (H5, vec![Edit::Set("thermal-sensor-calibration@34", "reg", cells(&[0x34, 8]))], "THE CALIBRATION CELL'S RANGE IS NOT THE PROFILE'S"),
    ];
    for (dtb, edits, why) in cases { assert_eq!(bind(&edit(dtb, &edits)).err(), Some(why), "{why}"); }
}

#[test]
fn the_masked_writes_are_the_lists_and_leave_other_bits_untouched() {
    // Zero 3: CCU +0x9FC (mask 0x0001_0001 -> 0x0001_0001) and syscon +0x000 bit 16 cleared (bit 0 VE kept).
    let (b, _) = bind(ZERO3).unwrap().unwrap();
    let sc = b.syscon.unwrap();
    let mut regs: HashMap<(usize, usize), u32> = HashMap::from([((b.ccu, 0x9FC), 0x0000_0000), ((sc, 0x000), 0x0001_0001)]);
    let mut calls = vec![];
    let r = ths::open(&b, |node, off, mask, val| {
        calls.push((node, off, mask, val));
        let x = regs.entry((node, off)).or_insert(0);
        *x = *x & !mask | val & mask;
        Ok::<u32, ()>(*x)
    }, |_, _, _, _, _| {});
    assert_eq!(r, Ok(Ok(2)));
    assert_eq!(regs[&(b.ccu, 0x9FC)], 0x0001_0001);
    assert_eq!(regs[&(sc, 0x000)], 0x0000_0001, "bit 16 cleared; bit 0 (VE SRAM) untouched");
    // Running again writes nothing (all reads with mask 0).
    calls.clear();
    let r = ths::open(&b, |node, off, mask, val| {
        calls.push((node, off, mask, val));
        Ok::<u32, ()>(regs[&(node, off)])
    }, |_, _, _, _, _| {});
    assert_eq!((r, calls.iter().all(|c| c.2 == 0)), (Ok(Ok(0)), true));

    // H5: CCU +0x068 bit 8, +0x074 THS_CLK_REG (gate on, OSC24M, /1), +0x2D0 bit 8.
    let (b, _) = bind(H5).unwrap().unwrap();
    let mut regs: HashMap<(usize, usize), u32> = HashMap::from([((b.ccu, 0x068), 0xFFFF_FEFF), ((b.ccu, 0x074), 0x0100_0003), ((b.ccu, 0x2D0), 0x0000_0000)]);
    let r = ths::open(&b, |node, off, mask, val| {
        let x = regs.entry((node, off)).or_insert(0);
        *x = *x & !mask | val & mask;
        Ok::<u32, ()>(*x)
    }, |_, _, _, _, _| {});
    assert_eq!(r, Ok(Ok(3)));
    assert_eq!((regs[&(b.ccu, 0x068)], regs[&(b.ccu, 0x074)], regs[&(b.ccu, 0x2D0)]), (0xFFFF_FFFF, 0x8000_0000, 0x0000_0100));
}

#[test]
fn the_sid_argument_is_from_pure_reads_of_the_calibration_words_alone() {
    // Zero 3: two words at +0x214 and +0x218, mask 0 only, formatted as 16 hex digits in memory order.
    let (b, _) = bind(ZERO3).unwrap().unwrap();
    let mut seen = vec![];
    let sid = ths::read_sid(&b, |node, off, mask, val| {
        seen.push((node, off, mask, val));
        Ok::<u32, ()>(match off { 0x214 => 0x07A0_012C, 0x218 => 0x07B0_07A8, _ => panic!("unexpected SID read {off:#x}") })
    }).unwrap();
    assert_eq!(seen, vec![(b.sid, 0x214, 0, 0), (b.sid, 0x218, 0, 0)]);
    let mut args = String::new();
    b.args(Some(&sid), &mut args).unwrap();
    assert_eq!(args, "allwinner,sun50i-h616-ths offset=0x400 sid=2c01a007a807b007");
    let mut no_sid = String::new();
    b.args(None, &mut no_sid).unwrap();
    assert_eq!(no_sid, "allwinner,sun50i-h616-ths offset=0x400");

    // H5: one word at +0x234, mask 0 only, formatted as 8 hex digits in memory order.
    let (b, _) = bind(H5).unwrap().unwrap();
    seen.clear();
    let sid = ths::read_sid(&b, |node, off, mask, val| {
        seen.push((node, off, mask, val));
        Ok::<u32, ()>(match off { 0x234 => 0x0810_07F0, _ => panic!("unexpected SID read {off:#x}") })
    }).unwrap();
    assert_eq!(seen, vec![(b.sid, 0x234, 0, 0)]);
    let mut args = String::new();
    b.args(Some(&sid), &mut args).unwrap();
    assert_eq!(args, "allwinner,sun50i-h5-ths offset=0x0 sid=f0071008");
}
