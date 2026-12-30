//! The Zero 3's CPU clock line (100004-KRN-0372): the CCU and the SID bound only on the board's root (the Zero 3's own tree,
//! tests/data/fdt, Linux v6.12's), none on the H5's; the line's arithmetic from register values. Values, not the board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/sunxi_cpu_clock.rs"] mod clock;

const ZERO3: &[u8] = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");
const H5: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");

fn table(tree: &fdt::Tree) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    fdt::devices(tree, |d| { t.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    t
}

fn bind(blob: &[u8]) -> (Result<clock::Binding, clock::Refusal>, nodes::Nodes) {
    let tree = fdt::Tree::open(blob).unwrap();
    let t = table(&tree);
    (clock::find(&tree, t.as_bytes()), t)
}

fn text(pll: u32, axi: u32, grade: u32) -> String { let mut s = String::new(); clock::line(&mut s, pll, axi, grade).unwrap(); s }

#[test]
fn the_zero_3s_tree_binds_its_ccu_and_sid() {
    let (b, t) = bind(ZERO3);
    let b = b.unwrap();
    assert_eq!(t.get(b.ccu).unwrap().compatible(), b"allwinner,sun50i-h616-ccu");
    assert_eq!(t.get(b.sid).unwrap().compatible(), b"allwinner,sun50i-h616-sid");
    assert_eq!(t.get(b.sid).unwrap().regs[0], [0x0300_6000, 0x1000]);
    assert_eq!(t.left_out(), 0, "the table holds every node of the Zero 3's tree");
}

#[test]
fn no_other_board_is_read() {
    assert_eq!(bind(H5).0, Err(clock::Refusal::Board));
}

#[test]
fn the_arithmetic_of_pll_cpux() {
    // N = 41 (0x29), P = 0: 24 x 42 = 1008 MHz, enabled and locked.
    let pll = 0x9000_2900;
    assert_eq!(clock::pll_cpux_khz(pll), 1_008_000);
    assert_eq!(clock::pll_on(pll), (true, true));
    // P = 2: divided by 4.
    assert_eq!(clock::pll_cpux_khz(0x8002_2900), 252_000);
    // N = 255: the largest factor.
    assert_eq!(clock::pll_cpux_khz(0x0000_FF00), 6_144_000);
    // M (bits 1:0) is not in the formula (Linux: for backdoor testing only).
    assert_eq!(clock::pll_cpux_khz(0x9000_2903), 1_008_000);
}

#[test]
fn the_cpus_source_decides_the_rate() {
    assert_eq!(clock::source(0x0300_0301), "PLL_CPUX");
    assert_eq!(clock::cpu_khz(0x9000_2900, 0x0300_0301), Some(1_008_000));
    assert_eq!(clock::cpu_khz(0x9000_2900, 0x0000_0000), Some(24_000), "OSC24M");
    assert_eq!(clock::cpu_khz(0x9000_2900, 0x0400_0000), None, "PLL_PERI0: its rate is not read");
    assert_eq!(clock::source(0x0700_0000), "RESERVED");
}

#[test]
fn the_line_says_what_was_read_and_only_two_bytes_of_the_sid() {
    let s = text(0x9000_2900, 0x0300_0301, 0xDEAD_2400);
    assert_eq!(s, "THE CPUS' CLOCK: 1008.000 MHZ FROM PLL_CPUX; PLL_CPUX 24 MHZ X 42 / 1 = 1008000 KHZ, ON, LOCKED; SPEED GRADE 0x2400; \
PLL_CPUX_CTRL 0x90002900, CPU_AXI_CFG 0x03000301: READ ONLY, NOTHING WRITTEN");
    assert!(!s.contains("DEAD"), "the chip ID's bytes beside the grade are never logged");
    let s = text(0x0000_2900, 0x0400_0000, 0);
    assert!(s.starts_with("THE CPUS' CLOCK: FROM PLL_PERI0 (4), RATE NOT KNOWN HERE; PLL_CPUX 24 MHZ X 42 / 1 = 1008000 KHZ, OFF, NOT LOCKED"), "{}", s);
}
