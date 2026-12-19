//! The Zero 3's thermal sensor init binds (100004-KRN-0371): bound only on its exact tuple in the board's own tree
//! (tests/data/fdt, Linux v6.12's), the H5's tree left unbound while sunxi_ths does not drive the H5, an enabled GPADC or
//! LRADC on the Zero 3's page refused, the masked writes the list's (none where bits are already set), and the `sid=`
//! argument from pure reads of the calibration words alone. Trees, not the boards (MC-12.1).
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
fn zero3_binds_its_thermal_sensor_and_h5_is_unbound() {
    let (b, t) = bind(ZERO3).unwrap().unwrap();
    assert_eq!(t.get(b.ths).unwrap().compatible(), b"allwinner,sun50i-h616-ths");
    assert_eq!(t.get(b.ccu).unwrap().compatible(), b"allwinner,sun50i-h616-ccu");
    assert_eq!(t.get(b.syscon.unwrap()).unwrap().compatible(), b"allwinner,sun50i-h616-system-control");
    assert_eq!(t.get(b.sid).unwrap().compatible(), b"allwinner,sun50i-h616-sid");
    assert_eq!(b.offset(), 0x400);

    // KRN condition (ALL/0b33a9706): no H5 binding while sunxi_ths cannot drive the H5.
    assert!(bind(H5).unwrap().is_none());
}

#[test]
fn an_enabled_gpadc_or_lradc_or_neighbour_on_the_page_is_refused() {
    // KRN-0371 review condition 1: GPADC (0x05070000) and LRADC (0x05070800) share the Zero 3's THS page.
    let gpadc_on = edit(ZERO3, &[Edit::Set("adc@5070000", "status", text("okay"))]);
    assert_eq!(bind(&gpadc_on).err(), Some("ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"));
    let lradc_on = edit(ZERO3, &[Edit::Set("lradc@5070800", "status", text("okay"))]);
    assert_eq!(bind(&lradc_on).err(), Some("ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"));
    let z3_neighbour = edit(ZERO3, &[Edit::Child("soc", "neighbour@5070c00", vec![("compatible", text("vendor,x")), ("reg", cells(&[0x5070c00, 0x100]))])]);
    assert_eq!(bind(&z3_neighbour).err(), Some("ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"));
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
}

// The A733 (205-DRV-0153): a synthetic tree shaped as the Orange Pi 4 Pro's vendor tree names its THS, CCU and SID, built
// on the Zero 3's (no captured board tree enters the repository); the real board's tree was checked on LEG9 and bound.
const A733_THS: &str = "ths@2522000";
const A733_CCU: u32 = 0x7012;

fn strings(list: &[&str]) -> Vec<u8> { list.iter().flat_map(|s| text(s)).collect() }

fn a733_ths_props() -> Vec<(&'static str, Vec<u8>)> {
    vec![("compatible", text("allwinner,sun60iw2p1-ths")), ("reg", cells(&[0x2522000, 0x500])), ("clocks", cells(&[A733_CCU, 0xBC, A733_CCU, 0xBA])),
        ("clock-names", strings(&["bus", "gpadc"])), ("resets", cells(&[A733_CCU, 0x44])), ("#thermal-sensor-cells", cells(&[1]))]
}

fn a733(ths_props: Vec<(&'static str, Vec<u8>)>, sid_at: u32, more: Vec<Edit>) -> Vec<u8> {
    let mut edits = vec![
        Edit::Set("", "compatible", strings(&["xunlong,orangepi-4-pro", "arm,sun60iw2p1"])),
        Edit::Child("soc", "ccu@2002000", vec![("compatible", text("allwinner,sun60iw2-ccu")), ("reg", cells(&[0x2002000, 0x2000])), ("phandle", cells(&[A733_CCU]))]),
        Edit::Child("soc", "sid@3006000", vec![("compatible", text("allwinner,sunxi-sid")), ("reg", cells(&[sid_at, 0x1000]))]),
        Edit::Child("soc", A733_THS, ths_props),
    ];
    edits.extend(more);
    edit(ZERO3, &edits)
}

#[test]
fn the_a733s_thermal_sensor_binds_on_its_tuple() {
    let (b, t) = bind(&a733(a733_ths_props(), 0x3006000, vec![])).unwrap().unwrap();
    assert_eq!(t.get(b.ths).unwrap().compatible(), b"allwinner,sun60iw2p1-ths");
    assert_eq!(t.get(b.ccu).unwrap().compatible(), b"allwinner,sun60iw2-ccu");
    assert_eq!(t.get(b.sid).unwrap().compatible(), b"allwinner,sunxi-sid");
    assert_eq!((b.syscon, b.offset()), (None, 0));
}

#[test]
fn the_a733s_fields_that_differ_are_refused() {
    let with = |name: &'static str, value: Vec<u8>| a733_ths_props().into_iter().map(|(n, v)| if n == name { (n, value.clone()) } else { (n, v) }).collect::<Vec<_>>();
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (a733(a733_ths_props().into_iter().chain([("status", text("disabled"))]).collect(), 0x3006000, vec![]), "THE THERMAL SENSOR IS NOT ENABLED IN THE TREE"),
        (a733(with("clocks", cells(&[A733_CCU, 0xBC, A733_CCU, 0xBB])), 0x3006000, vec![]), "THE THERMAL SENSOR'S CLOCKS ARE NOT THE PROFILE'S"),
        (a733(with("resets", cells(&[A733_CCU, 0x43])), 0x3006000, vec![]), "THE THERMAL SENSOR'S RESET IS NOT THE PROFILE'S"),
        (a733(a733_ths_props(), 0x3007000, vec![]), "NO SINGLE SID AT THE PROFILE'S ADDRESS"),
        (a733(a733_ths_props(), 0x3006000, vec![Edit::Child("soc", "gpadc@2522800", vec![("compatible", text("vendor,x")), ("reg", cells(&[0x2522800, 0x100]))])]), "ANOTHER NODE SHARES THE THERMAL SENSOR'S PAGE"),
    ];
    for (dtb, why) in cases { assert_eq!(bind(&dtb).err(), Some(why), "{why}"); }
}

#[test]
fn the_a733s_masked_writes_open_its_gates_and_leave_other_bits() {
    let (b, _) = bind(&a733(a733_ths_props(), 0x3006000, vec![])).unwrap().unwrap();
    let mut regs: HashMap<(usize, usize), u32> = HashMap::from([((b.ccu, 0xFE4), 0x0000_0000), ((b.ccu, 0xFC0), 0x4300_001F)]);
    let r = ths::open(&b, |node, off, mask, val| {
        let x = regs.entry((node, off)).or_insert(0);
        *x = *x & !mask | val & mask;
        Ok::<u32, ()>(*x)
    }, |_, _, _, _, _| {});
    assert_eq!(r, Ok(Ok(2)));
    assert_eq!(regs[&(b.ccu, 0xFE4)], 0x0001_0001, "THS0 bus gate on, reset deasserted");
    assert_eq!(regs[&(b.ccu, 0xFC0)], 0xC000_0000, "GPADC0_24M gate on, sys24M, /1; bit 30 kept");
    // Linux's state needs no write.
    let mut writes = 0;
    let r = ths::open(&b, |node, off, mask, _| { if mask != 0 { writes += 1; } Ok::<u32, ()>(regs[&(node, off)]) }, |_, _, _, _, _| {});
    assert_eq!((r, writes), (Ok(Ok(0)), 0));
}

#[test]
fn the_a733s_sid_argument_is_three_words_read_with_mask_0() {
    let (b, _) = bind(&a733(a733_ths_props(), 0x3006000, vec![])).unwrap().unwrap();
    let mut seen = vec![];
    let sid = ths::read_sid(&b, |node, off, mask, val| {
        seen.push((node, off, mask, val));
        Ok::<u32, ()>(match off { 0x244 => 0x5A95_B0FE, 0x248 => 0x7965_95F9, 0x24C => 0x0000_0495, _ => panic!("unexpected SID read {off:#x}") })
    }).unwrap();
    assert_eq!(seen, vec![(b.sid, 0x244, 0, 0), (b.sid, 0x248, 0, 0), (b.sid, 0x24C, 0, 0)]);
    let mut args = String::new();
    b.args(Some(&sid), &mut args).unwrap();
    assert_eq!(args, "allwinner,sun60iw2p1-ths offset=0x0 sid=feb0955af995657995040000");
}

#[test]
fn the_sids_node_is_kept_by_init_and_never_minted_for_sunxi_ths() {
    // KRN review condition 1 (ALL/0b33a9706): the SID's node is kept by init and never minted for sunxi_ths on any profile.
    let a733_dtb = a733(a733_ths_props(), 0x3006000, vec![]);
    for blob in [ZERO3, a733_dtb.as_slice()] {
        let (b, _) = bind(blob).unwrap().unwrap();
        assert_eq!(ths::kept_by_init(&b), [b.sid]);
        assert!(!ths::kept_by_init(&b).contains(&b.ths));
        let mut mmio_nodes = vec![];
        ths::grant_to(
            &b,
            |g| match g {
                ths::Grant::Mmio(node) => {
                    if ths::kept_by_init(&b).contains(&node) || node == b.sid || node == b.ccu || Some(node) == b.syscon {
                        return Err("SID, CCU or syscon node minted");
                    }
                    mmio_nodes.push(node);
                    Ok(node)
                }
                ths::Grant::RebootClient => Ok(usize::MAX),
            },
            |_, _, _| {},
        ).unwrap();
        assert_eq!(mmio_nodes, vec![b.ths]);
        assert!(!mmio_nodes.contains(&b.sid));
    }
}

#[test]
fn the_restart_only_lifecycle_client_is_minted_only_for_the_a733_profile() {
    // KRN review condition 2 (ALL/0b33a9706): the BADGE_REBOOT lifecycle client is minted only for the A733's profile.
    assert!(!ths::ZERO3.reboot_on_critical);
    assert!(ths::A733.reboot_on_critical);
    assert_eq!(ths::PROFILES.iter().filter(|p| p.reboot_on_critical).map(|p| p.compatible).collect::<Vec<_>>(), vec!["allwinner,sun60iw2p1-ths"]);

    let run = |blob: &[u8]| {
        let (b, _) = bind(blob).unwrap().unwrap();
        let (mut reboots, mut slots) = (0usize, vec![]);
        ths::grant_to(
            &b,
            |g| match g {
                ths::Grant::Mmio(node) => Ok::<usize, ()>(100 + node),
                ths::Grant::RebootClient => { reboots += 1; Ok(999) }
            },
            |slot, cap, client| slots.push((slot, cap, client)),
        ).unwrap();
        (b, reboots, slots)
    };

    let (z3, z3_reboots, z3_slots) = run(ZERO3);
    assert_eq!(z3_reboots, 0, "Zero 3 never gets a lifecycle client");
    assert_eq!(z3_slots, vec![(abi::SLOT_DEV0, 100 + z3.ths, false)]);

    let a733_dtb = a733(a733_ths_props(), 0x3006000, vec![]);
    let (a7, a7_reboots, a7_slots) = run(&a733_dtb);
    assert_eq!(a7_reboots, 1, "A733 gets one BADGE_REBOOT lifecycle client");
    assert_eq!(a7_slots, vec![(abi::SLOT_DEV0, 100 + a7.ths, false), (abi::SLOT_LIFECYCLE, 999, true)]);
}
