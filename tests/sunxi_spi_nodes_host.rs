//! The Zero 3's SPI bus init binds (100004-MOB-0035): SPI0 with its NOR flash, only on its exact tuple in the board's
//! own tree (tests/data/fdt, Linux v6.12's), every field that differs refused with its reason, a shared page refused, and
//! the masked writes the list's, none made where the bits are already set. A tree, not the board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/sunxi_spi_nodes.rs"] mod spi;
#[path = "fdt_edit.rs"] mod fdt_edit;

use fdt_edit::{cells, edit, text, Edit};
use std::collections::HashMap;

const ZERO3: &[u8] = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");
const H5: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");
const SPI0: &str = "spi@5010000";

fn table(tree: &fdt::Tree) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    fdt::devices(tree, |d| { t.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    t
}

fn bind(blob: &[u8]) -> Result<Option<(String, [Vec<u8>; 3])>, &'static str> {
    let tree = fdt::Tree::open(blob).unwrap();
    let t = table(&tree);
    Ok(spi::find(&tree, t.as_bytes())?.map(|b| {
        let mut args = String::new();
        b.args(&mut args).unwrap();
        let name = |i: usize| t.get(i).unwrap().compatible().to_vec();
        (args, [name(b.bus), name(b.ccu), name(b.pins)])
    }))
}

#[test]
fn the_zero_3s_tree_binds_spi0_with_its_flash() {
    let (args, names) = bind(ZERO3).unwrap().unwrap();
    assert_eq!(args, "allwinner,sun50i-h616-spi reg=0x5010000");
    assert_eq!(names, [b"allwinner,sun50i-h616-spi".to_vec(), b"allwinner,sun50i-h616-ccu".to_vec(), b"allwinner,sun50i-h616-pinctrl".to_vec()]);
    assert_eq!(bind(H5).map(|b| b.is_some()), Ok(false), "no SPI profile for the H5 yet");
}

#[test]
fn each_field_that_differs_is_refused_with_its_reason() {
    let cases: Vec<(Vec<Edit>, &str)> = vec![
        (vec![Edit::Set(SPI0, "status", text("disabled"))], "THE BUS IS NOT OKAY IN THE TREE"),
        (vec![Edit::Set(SPI0, "reg", cells(&[0x5011000, 0x1000]))], "NO SINGLE NODE OF THE BUS'S COMPATIBLE AT ITS ADDRESS"),
        (vec![Edit::Set(SPI0, "clocks", cells(&[0x2, 0x4f, 0x2, 0x4e]))], "THE BUS'S CLOCKS ARE NOT THE PROFILE'S"),
        (vec![Edit::Set(SPI0, "clocks", cells(&[0x2, 0x4f]))], "THE BUS'S CLOCKS ARE NOT THE PROFILE'S"),
        (vec![Edit::Set(SPI0, "resets", cells(&[0x2, 0x1d]))], "THE BUS'S RESET IS NOT THE PROFILE'S"),
        (vec![Edit::Set(SPI0, "pinctrl-0", cells(&[0x15]))], "THE BUS'S PIN GROUPS ARE NOT THE PROFILE'S"),
        (vec![Edit::Set("spi0-cs0-pin", "pins", text("PC5"))], "THE BUS'S PINS ARE NOT THE PROFILE'S"),
        (vec![Edit::Set("flash@0", "reg", cells(&[1]))], "THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"),
        (vec![Edit::Set("flash@0", "compatible", text("vendor,display"))], "THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"),
        (vec![Edit::Child(SPI0, "display@1", vec![("compatible", text("sitronix,st7789v")), ("reg", cells(&[1]))])], "THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"),
        (vec![Edit::Child("soc", "neighbour@0", vec![("compatible", text("vendor,neighbour")), ("reg", cells(&[0x5010800, 0x100]))])], "ANOTHER NODE SHARES THE BUS'S PAGE"),
    ];
    for (edits, why) in cases { assert_eq!(bind(&edit(ZERO3, &edits)).err(), Some(why), "{why}"); }
}

#[test]
fn the_masked_writes_are_the_lists_and_none_where_the_bits_are_set() {
    let tree_blob = ZERO3;
    let tree = fdt::Tree::open(tree_blob).unwrap();
    let t = table(&tree);
    let b = spi::find(&tree, t.as_bytes()).unwrap().unwrap();
    // As U-Boot's SPL leaves SPI0 after it loads: gated, its module clock off; PC0-PC4 as eMMC's or inputs.
    let mut regs: HashMap<(usize, usize), u32> = HashMap::from([((b.ccu, 0x96C), 0x0001_0000), ((b.ccu, 0x940), 0x0100_0002), ((b.pins, 0x48), 0x7777_7777)]);
    let mut calls = vec![];
    let r = spi::open(&b, |node, offset, mask, value| { calls.push((node, offset, mask, value)); let x = regs.entry((node, offset)).or_insert(0); *x = *x & !mask | value & mask; Ok::<u32, ()>(*x) });
    assert_eq!(r, Ok(Ok(3)));
    assert_eq!((regs[&(b.ccu, 0x96C)], regs[&(b.ccu, 0x940)], regs[&(b.pins, 0x48)]), (0x0001_0001, 0x8000_0000, 0x7774_4474));
    assert_eq!(calls.iter().filter(|c| c.2 == 0).count(), 3, "each read first");
    calls.clear();
    let r = spi::open(&b, |node, offset, mask, value| { calls.push((node, offset, mask, value)); let x = regs.entry((node, offset)).or_insert(0); *x = *x & !mask | value & mask; Ok::<u32, ()>(*x) });
    assert_eq!((r, calls.iter().all(|c| c.2 == 0)), (Ok(Ok(0)), true));
}
