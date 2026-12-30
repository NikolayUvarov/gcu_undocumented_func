//! The A733's CPU clocks read at boot (205-DRV-0153): the CPU PLL block bound on the Orange Pi 4 Pro's exact root, and the
//! line from the registers Linux 5.15.147-sun60iw2 left on the board on 2026-12-16 (1794, 2002 and 780 MHz by its
//! clk_summary). Registers, not the board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/a733_cpu_clock.rs"] mod clock;
#[path = "fdt_edit.rs"] mod fdt_edit;

use fdt_edit::{cells, edit, text, Edit};

const ZERO3: &[u8] = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");

fn strings(list: &[&str]) -> Vec<u8> { list.iter().flat_map(|s| text(s)).collect() }

fn find(blob: &[u8]) -> Result<usize, clock::Refusal> {
    let tree = fdt::Tree::open(blob).unwrap();
    let mut t = nodes::Nodes::new();
    fdt::devices(&tree, |d| { t.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    clock::find(&tree, t.as_bytes())
}

fn a733(reg: &[u32]) -> Vec<u8> {
    edit(ZERO3, &[
        Edit::Set("", "compatible", strings(&["xunlong,orangepi-4-pro", "arm,sun60iw2p1"])),
        Edit::Child("soc", "cpupll_ccu@8870000", vec![("compatible", text("allwinner,sun60iw2-cpupll")), ("reg", cells(reg))]),
    ])
}

#[test]
fn the_block_is_found_on_the_boards_root_only() {
    assert!(find(&a733(&[0x8870000, 0x3034])).is_ok());
    assert_eq!(find(ZERO3), Err(clock::Refusal::Board));
    assert_eq!(find(&a733(&[0x8870000, 0x3000])), Err(clock::Refusal::CpuPll), "another range");
    let other_root = edit(&a733(&[0x8870000, 0x3034]), &[Edit::Set("", "compatible", strings(&["arm,sun60iw2p1"]))]);
    assert_eq!(find(&other_root), Err(clock::Refusal::Board));
}

#[test]
fn the_line_from_linuxs_registers_on_the_board() {
    let regs = [(0xF880_4500, 0x0300_0000), (0xF880_4D00, 0x0300_0000), (0xF880_1E00, 0x0300_0105)];
    assert_eq!(clock::cluster_khz(regs[0].0, regs[0].1, 0), Some(1_794_000));
    assert_eq!(clock::cluster_khz(regs[1].0, regs[1].1, 0), Some(2_002_000));
    assert_eq!(clock::cluster_khz(regs[2].0, regs[2].1, 0), Some(780_000));
    assert_eq!(clock::back_khz(0xF810_4A00), 1_924_000);
    let mut line = String::new();
    clock::line(&mut line, regs, 0xF810_4A00).unwrap();
    assert!(line.starts_with("THE A733'S CPU CLOCKS AS THE FIRMWARE LEFT THEM: LITTLE 1794.000 MHZ FROM ITS PLL (PLL N 69 ON LOCKED); BIG 2002.000 MHZ FROM ITS PLL (PLL N 77 ON LOCKED); DSU 780.000 MHZ FROM ITS PLL (PLL N 30 ON LOCKED);"), "{line}");
    assert!(line.ends_with("BACK 0xF8104A00: READ ONLY, NOTHING WRITTEN"), "{line}");
}

#[test]
fn other_sources_and_dividers() {
    assert_eq!(clock::cluster_khz(0xF880_4500, 0x0000_0000, 0), Some(26_000), "the crystal");
    assert_eq!(clock::cluster_khz(0xF880_4500, 0x0301_0000, 0), Some(897_000), "P = 1 halves the PLL");
    assert_eq!(clock::cluster_khz(0xF880_4500, 0x0500_0000, 0xF810_4A01), Some(962_000), "the back-up PLL over M + 1");
    assert_eq!(clock::cluster_khz(0xF880_4500, 0x0400_0000, 0), None, "PLL_PERI0_2X: rate not known here");
    let mut line = String::new();
    clock::line(&mut line, [(0x0000_4500, 0x0400_0000); 3], 0).unwrap();
    assert!(line.contains("LITTLE FROM PLL_PERI0_2X, RATE NOT KNOWN HERE (PLL N 69 OFF NOT LOCKED);"), "{line}");
}
