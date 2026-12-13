//! The boards' I2C buses init binds (100004-KRN-0366): the Zero 3's R_I2C and the H5's TWI0, each only on its exact
//! tuple in the boards' own trees (tests/data/fdt, Linux v6.12's), every field that differs refused with its reason, a
//! shared page refused, and the masked writes the list's, none made where the bits are already set. Trees, not boards
//! (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/sunxi_twi_nodes.rs"] mod twi;

use std::collections::HashMap;

const ZERO3: &[u8] = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");
const H5: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");
const PINEPHONE: &[u8] = include_bytes!("data/fdt/pinephone-1.2.dtb");

fn be(d: &[u8], at: usize) -> u32 { u32::from_be_bytes(d[at..at + 4].try_into().unwrap()) }
fn pad(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0); } }

/// A change to a tree: a property of the named node set or dropped, or a child added under the named node.
enum Edit { Set(&'static str, &'static str, Vec<u8>), Drop(&'static str, &'static str), Child(&'static str, &'static str, Vec<(&'static str, Vec<u8>)>) }
fn text(s: &str) -> Vec<u8> { let mut v = s.as_bytes().to_vec(); v.push(0); v }
fn cells(c: &[u32]) -> Vec<u8> { c.iter().flat_map(|x| x.to_be_bytes()).collect() }

/// The tree written again with `edits` applied (nodes named by their unit name).
fn edit(blob: &[u8], edits: &[Edit]) -> Vec<u8> {
    let (off_struct, off_strings, off_rsv) = (be(blob, 8) as usize, be(blob, 12) as usize, be(blob, 16) as usize);
    let mut strings = blob[off_strings..off_strings + be(blob, 32) as usize].to_vec();
    let mut index: HashMap<String, u32> = HashMap::new();
    let mut name_at = |strings: &mut Vec<u8>, name: &str| -> u32 {
        let mut at = 0;
        while at < strings.len() { let end = at + strings[at..].iter().position(|&b| b == 0).unwrap(); if &strings[at..end] == name.as_bytes() { return at as u32; } at = end + 1; }
        let at = strings.len() as u32; strings.extend_from_slice(name.as_bytes()); strings.push(0); index.insert(name.into(), at); at
    };
    let mut out = Vec::new();
    let mut stack: Vec<String> = vec![];
    let mut p = off_struct;
    let prop = |out: &mut Vec<u8>, at: u32, v: &[u8]| { out.extend(3u32.to_be_bytes()); out.extend((v.len() as u32).to_be_bytes()); out.extend(at.to_be_bytes()); out.extend_from_slice(v); pad(out); };
    loop {
        let t = be(blob, p); p += 4;
        match t {
            1 => {
                let end = p + blob[p..].iter().position(|&b| b == 0).unwrap();
                let name = String::from_utf8(blob[p..end].to_vec()).unwrap();
                out.extend(1u32.to_be_bytes()); out.extend_from_slice(&blob[p..=end]); pad(&mut out);
                p = (end + 4) & !3;
                stack.push(name);
            }
            2 => {
                let here = stack.pop().unwrap();
                for e in edits {
                    if let Edit::Child(parent, child, props) = e {
                        if *parent == here {
                            out.extend(1u32.to_be_bytes()); out.extend_from_slice(child.as_bytes()); out.push(0); pad(&mut out);
                            for (n, v) in props { let at = name_at(&mut strings, n); prop(&mut out, at, v); }
                            out.extend(2u32.to_be_bytes());
                        }
                    }
                }
                // A property set on a node that lacked it is added at its end.
                for e in edits {
                    if let Edit::Set(node, n, v) = e {
                        if *node == here && !node_has(blob, off_struct, off_strings, node, n) { let at = name_at(&mut strings, n); prop(&mut out, at, v); }
                    }
                }
                out.extend(2u32.to_be_bytes());
            }
            3 => {
                let (len, at) = (be(blob, p) as usize, be(blob, p + 4));
                let value = &blob[p + 8..p + 8 + len];
                p = (p + 8 + len + 3) & !3;
                let end = off_strings + at as usize;
                let name = std::str::from_utf8(&blob[end..end + blob[end..].iter().position(|&b| b == 0).unwrap()]).unwrap();
                let here = stack.last().map(String::as_str).unwrap_or("");
                let mut v = Some(value.to_vec());
                for e in edits {
                    match e { Edit::Set(node, n, nv) if *node == here && *n == name => v = Some(nv.clone()), Edit::Drop(node, n) if *node == here && *n == name => v = None, _ => {} }
                }
                if let Some(v) = v { prop(&mut out, at, &v); }
            }
            4 => {}
            9 => { out.extend(9u32.to_be_bytes()); break; }
            _ => panic!("token {t}"),
        }
    }
    let rsv = &blob[off_rsv..off_struct];
    let struct_at = 40 + rsv.len();
    let strings_at = struct_at + out.len();
    let total = strings_at + strings.len();
    let mut b = Vec::new();
    for w in [0xd00d_feed, total as u32, struct_at as u32, strings_at as u32, 40, 17, 16, 0, strings.len() as u32, out.len() as u32] { b.extend(w.to_be_bytes()); }
    b.extend_from_slice(rsv); b.extend(out); b.extend(strings);
    b
}

fn node_has(blob: &[u8], off_struct: usize, off_strings: usize, node: &str, name: &str) -> bool {
    let tree = fdt::Tree::open(blob).unwrap();
    let _ = (off_struct, off_strings);
    tree.find(|n| n.name() == node.as_bytes()).is_some_and(|n| n.has(name))
}

fn table(tree: &fdt::Tree) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    fdt::devices(tree, |d| { t.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    t
}

fn bind(blob: &[u8]) -> Result<Option<(twi::Board, String, [Vec<u8>; 3])>, &'static str> {
    let tree = fdt::Tree::open(blob).unwrap();
    let t = table(&tree);
    let b = twi::find(&tree, t.as_bytes())?;
    Ok(b.map(|b| {
        let mut args = String::new();
        b.args(&mut args).unwrap();
        let name = |i: usize| t.get(i).unwrap().compatible().to_vec();
        (b.profile.board, args, [name(b.bus), name(b.ccu), name(b.pins)])
    }))
}

const R_I2C: &str = "i2c@7081400";
const TWI0: &str = "i2c@1c2ac00";

fn h5_okay() -> Vec<u8> { edit(H5, &[Edit::Set(TWI0, "status", text("okay"))]) }

#[test]
fn the_zero_3s_tree_binds_r_i2c_with_its_pmic() {
    let (board, args, names) = bind(ZERO3).unwrap().unwrap();
    assert_eq!(board, twi::Board::Zero3);
    assert_eq!(args, "allwinner,sun50i-h616-i2c reg=0x7081400");
    assert_eq!(names, [b"allwinner,sun50i-h616-i2c".to_vec(), b"allwinner,sun50i-h616-r-ccu".to_vec(), b"allwinner,sun50i-h616-r-pinctrl".to_vec()]);
    // The rewriter changes nothing by itself.
    assert!(bind(&edit(ZERO3, &[])).unwrap().is_some());
}

#[test]
fn the_h5s_tree_as_linux_ships_it_is_refused_until_u_boot_enables_twi0() {
    assert_eq!(bind(H5).err(), Some("TWI0 IS NOT OKAY IN THE TREE (U-BOOT'S tree-enable LACKS i2c0)"));
    let (board, args, names) = bind(&h5_okay()).unwrap().unwrap();
    assert_eq!(board, twi::Board::H5);
    assert_eq!(args, "allwinner,sun6i-a31-i2c reg=0x1c2ac00 scan");
    assert_eq!(names, [b"allwinner,sun6i-a31-i2c".to_vec(), b"allwinner,sun50i-h5-ccu".to_vec(), b"allwinner,sun50i-h5-pinctrl".to_vec()]);
}

#[test]
fn other_boards_bind_nothing() {
    assert_eq!(bind(PINEPHONE).map(|b| b.is_some()), Ok(false));
    assert_eq!(bind(include_bytes!("data/fdt/virt-gicv3.dtb")).map(|b| b.is_some()), Ok(false));
}

#[test]
fn each_field_that_differs_is_refused_with_its_reason() {
    let cases: Vec<(&[u8], Vec<Edit>, &str)> = vec![
        (ZERO3, vec![Edit::Set(R_I2C, "status", text("disabled"))], "THE BUS IS NOT OKAY IN THE TREE"),
        (ZERO3, vec![Edit::Set(R_I2C, "status", text("ok"))], "THE BUS IS NOT OKAY IN THE TREE"),
        (ZERO3, vec![Edit::Set(R_I2C, "reg", cells(&[0x7081800, 0x400]))], "NO SINGLE NODE OF THE BUS'S COMPATIBLE AT ITS ADDRESS"),
        (ZERO3, vec![Edit::Set(R_I2C, "compatible", text("allwinner,sun6i-a31-i2c"))], "NO SINGLE NODE OF THE BUS'S COMPATIBLE AT ITS ADDRESS"),
        (ZERO3, vec![Edit::Set(R_I2C, "reg", cells(&[0x7081400, 0x400, 0x7090000, 0x400]))], "THE BUS HAS MORE THAN ONE RANGE"),
        (ZERO3, vec![Edit::Set(R_I2C, "clocks", cells(&[0x1e, 9]))], "THE BUS'S CLOCK IS NOT THE PROFILE'S"),
        (ZERO3, vec![Edit::Set(R_I2C, "resets", cells(&[0x1e, 5]))], "THE BUS'S RESET IS NOT THE PROFILE'S"),
        (ZERO3, vec![Edit::Set(R_I2C, "clocks", cells(&[0x2, 8])), Edit::Set(R_I2C, "resets", cells(&[0x2, 4]))], "THE BUS'S CLOCK CONTROLLER IS NOT THE PROFILE'S"),
        (ZERO3, vec![Edit::Set(R_I2C, "pinctrl-0", cells(&[0x22]))], "THE BUS'S PINS ARE NOT THE PROFILE'S"),
        (ZERO3, vec![Edit::Set("r-i2c-pins", "function", text("s_rsb"))], "THE BUS'S PINS ARE NOT THE PROFILE'S"),
        (ZERO3, vec![Edit::Drop(R_I2C, "pinctrl-0")], "THE BUS'S PIN GROUP IS NOT IN THE TREE"),
        (ZERO3, vec![Edit::Set("pmic@36", "reg", cells(&[0x37]))], "THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"),
        (ZERO3, vec![Edit::Set("pmic@36", "compatible", text("x-powers,axp305"))], "THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"),
        (ZERO3, vec![Edit::Child(R_I2C, "eeprom@50", vec![("compatible", text("atmel,24c02")), ("reg", cells(&[0x50]))])], "THE BUS DOES NOT HOLD THE PROFILE'S ONE CHIP"),
        (H5, vec![Edit::Set(TWI0, "status", text("okay")), Edit::Child(TWI0, "imu@68", vec![("compatible", text("invensense,mpu6050")), ("reg", cells(&[0x68]))])], "THE HEADER'S BUS NAMES A CHIP"),
        (H5, vec![Edit::Set(TWI0, "status", text("okay")), Edit::Set(TWI0, "pinctrl-0", cells(&[0x1d]))], "THE BUS'S PINS ARE NOT THE PROFILE'S"),
        (H5, vec![Edit::Set(TWI0, "status", text("okay")), Edit::Set(TWI0, "clocks", cells(&[0x3, 0x3c]))], "THE BUS'S CLOCK IS NOT THE PROFILE'S"),
    ];
    for (blob, edits, why) in cases { assert_eq!(bind(&edit(blob, &edits)).err(), Some(why), "{why}"); }
}

#[test]
fn a_node_sharing_the_page_is_refused() {
    for (blob, at) in [(ZERO3, 0x7081000u32), (ZERO3, 0x7081800), (H5, 0x1c2a000)] {
        let base = if blob == ZERO3 { vec![] } else { vec![Edit::Set(TWI0, "status", text("okay"))] };
        let mut edits = base;
        edits.push(Edit::Child("soc", "neighbour@0", vec![("compatible", text("vendor,neighbour")), ("reg", cells(&[at, 0x100]))]));
        assert_eq!(bind(&edit(blob, &edits)).err(), Some("ANOTHER NODE SHARES THE BUS'S PAGE"), "{at:#x}");
    }
    // A disabled neighbour, or one on the next page, is no sharer.
    let disabled = edit(ZERO3, &[Edit::Child("soc", "neighbour@0", vec![("compatible", text("vendor,neighbour")), ("reg", cells(&[0x7081000, 0x100])), ("status", text("disabled"))])]);
    assert!(bind(&disabled).unwrap().is_some());
    let next = edit(ZERO3, &[Edit::Child("soc", "neighbour@0", vec![("compatible", text("vendor,neighbour")), ("reg", cells(&[0x7082000, 0x100]))])]);
    assert!(bind(&next).unwrap().is_some());
}

// Registers by (node, offset); each update a call: (node, offset, mask, value).
fn run(b: &twi::Binding, regs: &mut HashMap<(usize, usize), u32>, stuck: Option<usize>) -> (Result<Result<usize, usize>, ()>, Vec<(usize, usize, u32, u32)>) {
    let mut calls = vec![];
    let r = twi::open(b, |node, offset, mask, value| {
        calls.push((node, offset, mask, value));
        let r = regs.entry((node, offset)).or_insert(0);
        if Some(offset) != stuck { *r = *r & !mask | value & mask; }
        Ok::<u32, ()>(*r)
    });
    (r, calls)
}

fn binding(blob: &[u8]) -> twi::Binding {
    let tree = fdt::Tree::open(blob).unwrap();
    let t = table(&tree);
    twi::find(&tree, t.as_bytes()).unwrap().unwrap()
}

#[test]
fn the_masked_writes_are_the_lists_and_none_where_the_bits_are_set() {
    // The H5: U-Boot leaves TWI0 closed, so each of the four is read, then written.
    let b = binding(&h5_okay());
    let mut regs = HashMap::new();
    let (r, calls) = run(&b, &mut regs, None);
    assert_eq!(r, Ok(Ok(4)));
    let writes: Vec<_> = calls.iter().filter(|c| c.2 != 0).map(|&(n, o, m, v)| (n == b.ccu, o, m, v)).collect();
    assert_eq!(writes, [(true, 0x06C, 1, 1), (true, 0x2D8, 1, 1), (false, 0x04, 0x77000, 0x22000), (false, 0x1C, 0x03C0_0000, 0x0140_0000)]);
    assert_eq!(calls.iter().filter(|c| c.2 == 0).count(), 4, "each read first");
    // Again: all set, nothing written.
    let (r, calls) = run(&b, &mut regs, None);
    assert_eq!((r, calls.iter().all(|c| c.2 == 0)), (Ok(Ok(0)), true));
    // The Zero 3 as U-Boot's SPL leaves it after the PMIC (gate, reset and PL0/PL1 set): read, nothing written; other
    // bits of those registers are kept.
    let b = binding(ZERO3);
    let mut regs = HashMap::from([((b.ccu, 0x19C), 0x0001_0001), ((b.pins, 0x00), 0x7777_7733)]);
    let (r, calls) = run(&b, &mut regs, None);
    assert_eq!((r, calls.len()), (Ok(Ok(0)), 2));
    // Its pins left as inputs: that write alone, keeping PL2-PL7's bits.
    regs.insert((b.pins, 0x00), 0x7777_7700);
    let (r, _) = run(&b, &mut regs, None);
    assert_eq!((r, regs[&(b.pins, 0x00)]), (Ok(Ok(1)), 0x7777_7733));
    // A write that does not take is said by its offset.
    regs.insert((b.ccu, 0x19C), 0);
    assert_eq!(run(&b, &mut regs, Some(0x19C)).0, Ok(Err(0x19C)));
}
