//! Host tests of the platform's nodes (common/nodes.rs and fdt.rs's `devices`, 100000-KRN-0171): which nodes of QEMU
//! `virt`'s and the PinePhone's trees are devices to lend, their ranges and lines; that a page another node shares is
//! lent to neither (the A64's four UARTs, the H5's UART0 and UART1); that the H618's console page is UART0's alone in its
//! tree (100004-PRT-0013); and the table's bounds, as PLATFORM_NODES hands it out; the USB controllers the kernel stops (100004-KRN-0307); the boards' RTCs and their pages' sharers (100004-KRN-0312).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../common/nodes.rs"]
mod nodes;
#[path = "../common/emac_setup.rs"]
mod emac_setup;
#[path = "../common/usb_halt.rs"]
mod usb_halt;

use abi::{PlatformNode, NODE_CONSOLE, NODE_MORE, NODE_REGS, PLATFORM_NODES_MAX};
use nodes::Nodes;

const VIRT_V2: &[u8] = include_bytes!("data/fdt/virt-gicv2-uboot.dtb");
const VIRT_V3: &[u8] = include_bytes!("data/fdt/virt-gicv3.dtb");
const PINEPHONE: &[u8] = include_bytes!("data/fdt/pinephone-1.2.dtb");
const ZERO_PLUS2: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");
const ZERO3: &[u8] = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");

// The table the kernel builds from `blob` (devicetree.rs does the same).
fn table(blob: &[u8]) -> Nodes {
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut nodes = Nodes::new();
    fdt::devices(&tree, |d| { nodes.add(d.compatible, if d.console { NODE_CONSOLE } else { 0 } | if d.more { NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    nodes
}
fn named<'a>(nodes: &'a Nodes, compatible: &str) -> Vec<(usize, &'a PlatformNode)> {
    nodes.iter().enumerate().filter(|(_, n)| n.compatible() == compatible.as_bytes()).collect()
}

#[test]
fn virt_lists_its_devices_and_not_what_the_kernel_drives() {
    for blob in [VIRT_V2, VIRT_V3] {
        let nodes = table(blob);
        let uart = named(&nodes, "arm,pl011");
        assert_eq!(uart.len(), 1);
        let (index, pl011) = uart[0];
        assert_eq!((pl011.regs[0], pl011.reg_count, &pl011.lines[..pl011.line_count as usize]), ([0x0900_0000, 0x1000], 1, &[1u32][..]));
        assert_eq!(pl011.flags & NODE_CONSOLE, NODE_CONSOLE);
        assert_eq!(nodes.pages(index, 0), Some((0x0900_0000, 0x1000)));
        assert_eq!(nodes.sharer(index, 0), None);
        let rtc = named(&nodes, "arm,pl031");
        assert_eq!((rtc.len(), rtc[0].1.regs[0][0], rtc[0].1.lines[0]), (1, 0x0901_0000, 2));
        assert_eq!(named(&nodes, "arm,pl061").len(), 1);
        assert_eq!(named(&nodes, "virtio,mmio").len(), 32);
        // The GIC, its MSI frame or ITS, the PCI host, the memory and the CPUs are the kernel's: not listed.
        for kernels in ["arm,cortex-a15-gic", "arm,gic-v3", "arm,gic-v2m-frame", "arm,gic-v3-its", "pci-host-ecam-generic", "arm,cortex-a53", "arm,cortex-a57", "arm,armv8-timer", "arm,psci-1.0"] {
            assert!(named(&nodes, kernels).is_empty(), "{kernels} listed");
        }
        assert!(nodes.iter().all(|n| n.reg_count > 0 && !n.compatible().is_empty()));
        assert!(nodes.iter().filter(|n| n.flags & NODE_CONSOLE != 0).count() == 1);
        assert!(nodes.count() < PLATFORM_NODES_MAX && nodes.left_out() == 0);
    }
}

#[test]
fn the_pinephones_uarts_share_a_page_and_none_is_lent_by_it() {
    let nodes = table(PINEPHONE);
    let uarts = named(&nodes, "snps,dw-apb-uart");
    // UART0 (the console at 0x1c28000), UART1 (Bluetooth) and UART3 are enabled; UART2 and UART4 are not.
    let bases: Vec<u64> = uarts.iter().map(|(_, n)| n.regs[0][0]).collect();
    assert_eq!(bases, [0x01c2_8000, 0x01c2_8400, 0x01c2_8c00]);
    let (console, uart0) = uarts[0];
    assert_eq!(uart0.flags & NODE_CONSOLE, NODE_CONSOLE);
    assert_eq!(uart0.regs[0][1], 0x400);
    assert_eq!(nodes.pages(console, 0), Some((0x01c2_8000, 0x1000)));
    assert_eq!(nodes.sharer(console, 0), Some(uarts[1].0));
    assert_eq!(nodes.sharer(uarts[1].0, 0), Some(console));
    // Its line is SPI 0, to the GIC.
    assert_eq!(&uart0.lines[..uart0.line_count as usize], &[0]);
    // The GIC-400 and the memory are not listed; a disabled node is not.
    assert!(named(&nodes, "arm,gic-400").is_empty());
    assert!(nodes.iter().all(|n| n.regs[0][0] != 0x0300_0000 || n.compatible() != b"snps,dw-apb-uart"));
    assert!(nodes.count() > 20 && nodes.left_out() == 0, "{} nodes, {} left out", nodes.count(), nodes.left_out());
}

#[test]
fn the_allwinner_boards_consoles_and_the_uarts_beside_them() {
    // H5 (Orange Pi Zero Plus 2): UART1, the AP6212's Bluetooth, is enabled in UART0's page, so neither is lent by it.
    let nodes = table(ZERO_PLUS2);
    let uarts = named(&nodes, "snps,dw-apb-uart");
    let bases: Vec<u64> = uarts.iter().map(|(_, n)| n.regs[0][0]).collect();
    assert_eq!(bases, [0x01c2_8000, 0x01c2_8400]);
    let (console, uart0) = uarts[0];
    assert_eq!((uart0.flags & NODE_CONSOLE, &uart0.lines[..uart0.line_count as usize]), (NODE_CONSOLE, &[0u32][..]));
    assert_eq!(nodes.pages(console, 0), Some((0x01c2_8000, 0x1000)));
    assert_eq!(nodes.sharer(console, 0), Some(uarts[1].0));
    assert!(named(&nodes, "arm,gic-400").is_empty() && nodes.left_out() == 0);
    // H618 (Orange Pi Zero 3): UART1 to UART5 are disabled in its tree, so the console's page is UART0's alone. init
    // still asks for the kernel's channel there: it lends a console's node only when it is a PL011 (hardware.rs).
    let nodes = table(ZERO3);
    let uarts = named(&nodes, "snps,dw-apb-uart");
    assert_eq!(uarts.iter().map(|(_, n)| n.regs[0][0]).collect::<Vec<_>>(), [0x0500_0000]);
    let (console, uart0) = uarts[0];
    assert_eq!((uart0.flags & NODE_CONSOLE, &uart0.lines[..uart0.line_count as usize]), (NODE_CONSOLE, &[0u32][..]));
    assert_eq!((nodes.pages(console, 0), nodes.sharer(console, 0)), (Some((0x0500_0000, 0x1000)), None));
    assert!(named(&nodes, "arm,gic-400").is_empty() && nodes.left_out() == 0);
}

#[test]
fn each_boards_ehci_page_holds_its_usb_block_alone() {
    // 100004-KRN-0303: an enabled EHCI's page holds its OHCI's registers and the PHY's pmuN, nothing else, so init may
    // ask for it whole; the H5 and the H618 enable one EHCI, the PinePhone two.
    for (blob, ehci, pages) in [(ZERO_PLUS2, "allwinner,sun8i-h3-ehci", vec![0x01c1_a000]), (ZERO3, "allwinner,sun50i-h616-ehci", vec![0x0520_0000]),
                                (PINEPHONE, "allwinner,sun50i-a64-ehci", vec![0x01c1_a000, 0x01c1_b000])] {
        let nodes = table(blob);
        let found = named(&nodes, ehci);
        assert_eq!(found.iter().map(|&(i, _)| nodes.pages(i, 0).unwrap().0).collect::<Vec<_>>(), pages, "{ehci}");
        for (index, _) in found {
            let sharers: Vec<&[u8]> = nodes.sharers(index, 0).map(|i| nodes.get(i).unwrap().compatible()).collect();
            assert_eq!(sharers.len(), 2, "{ehci}: {:?}", sharers.iter().map(|c| String::from_utf8_lossy(c)).collect::<Vec<_>>());
            assert!(sharers.iter().all(|c| nodes::usb_block(c)) && sharers.iter().any(|c| c.ends_with(b"-ohci")) && sharers.iter().any(|c| c.ends_with(b"-usb-phy")));
        }
    }
    // A UART's page is no USB block's: the PinePhone's console shares it with UART1.
    let nodes = table(PINEPHONE);
    let (console, _) = named(&nodes, "snps,dw-apb-uart")[0];
    assert!(nodes.sharers(console, 0).count() > 0 && nodes.sharers(console, 0).all(|i| !nodes::usb_block(nodes.get(i).unwrap().compatible())));
    assert!(!nodes::usb_block(b"allwinner,sun50i-a64-mmc") && !nodes::usb_block(b"generic-ehci"));
}

#[test]
fn each_boards_rtc_and_what_shares_its_page() {
    // 100004-KRN-0312: init starts rtc on the node whose first compatible string is one of RTCS. The H5's RTC page holds
    // the R_INTC's registers too, nothing else, so init asks for it whole; the H618's is its own; virt has none in its tree.
    for (blob, rtc, page, sharer) in [(ZERO_PLUS2, "allwinner,sun50i-h5-rtc", 0x01f0_0000, Some("allwinner,sun8i-h3-r-intc")),
                                      (ZERO3, "allwinner,sun50i-h616-rtc", 0x0700_0000, None)] {
        let nodes = table(blob);
        let found = named(&nodes, rtc);
        assert_eq!(found.len(), 1, "{rtc}");
        assert!(nodes::RTCS.contains(&rtc));
        let index = found[0].0;
        assert_eq!(nodes.pages(index, 0).unwrap().0, page, "{rtc}");
        let sharers: Vec<String> = nodes.sharers(index, 0).map(|i| String::from_utf8_lossy(nodes.get(i).unwrap().compatible()).into_owned()).collect();
        assert_eq!(sharers, sharer.into_iter().map(String::from).collect::<Vec<_>>(), "{rtc}");
        assert!(nodes.sharers(index, 0).all(|i| nodes::rtc_sharer(nodes.get(i).unwrap().compatible())));
    }
    for blob in [VIRT_V2, VIRT_V3] { assert!(table(blob).iter().all(|n| !nodes::RTCS[1..].iter().any(|r| r.as_bytes() == n.compatible()))); }
    // An RTC's page is lent with nothing but an R_INTC: not a UART's, not the CCU's.
    assert!(nodes::rtc_sharer(b"allwinner,sun8i-h3-r-intc") && nodes::rtc_sharer(b"allwinner,sun50i-a64-r-intc"));
    assert!(!nodes::rtc_sharer(b"snps,dw-apb-uart") && !nodes::rtc_sharer(b"allwinner,sun50i-h5-ccu") && !nodes::rtc_sharer(b"allwinner,sun50i-h5-rtc"));
}

#[test]
fn the_table_keeps_its_bounds() {
    let mut nodes = Nodes::new();
    // A compatible string longer than a record keeps is cut, and the record says nothing more of it.
    let long = [b'x'; 60];
    assert!(nodes.add(&long, 0, &[(0x1000, 0x10)], &[]));
    assert_eq!(nodes.get(0).unwrap().compatible().len(), abi::NODE_COMPATIBLE);
    // More ranges and lines than a record keeps: the first ones, and NODE_MORE.
    let regs: Vec<(u64, u64)> = (0..6).map(|i| (0x10_0000 + i * 0x1000, 0x100)).collect();
    assert!(nodes.add(b"many", 0, &regs, &[1, 2, 3, 4, 5]));
    let many = nodes.get(1).unwrap();
    assert_eq!((many.reg_count as usize, many.line_count, many.flags & NODE_MORE), (NODE_REGS, 4, NODE_MORE));
    // An empty range has no pages; a range that wraps the address space has none either; past a node's ranges, none.
    assert!(nodes.add(b"empty", 0, &[(0x20_0000, 0)], &[]));
    assert_eq!(nodes.pages(2, 0), None);
    assert!(nodes.add(b"wraps", 0, &[(u64::MAX - 0x10, 0x100)], &[]));
    assert_eq!(nodes.pages(3, 0), None);
    assert_eq!(nodes.pages(1, NODE_REGS), None);
    assert_eq!(nodes.pages(99, 0), None);
    assert_eq!(nodes.line(1, 3), Some(4));
    assert_eq!(nodes.line(1, 4), None);
    // A range across a page boundary covers both pages.
    assert!(nodes.add(b"across", 0, &[(0x30_0ff0, 0x20)], &[]));
    assert_eq!(nodes.pages(4, 0), Some((0x30_0000, 0x2000)));
    // The table is full at PLATFORM_NODES_MAX; what does not fit is counted.
    while nodes.count() < PLATFORM_NODES_MAX { assert!(nodes.add(b"filler", 0, &[(0x4000_0000 + nodes.count() as u64 * 0x1000, 0x1000)], &[])); }
    assert!(!nodes.add(b"one more", 0, &[(0x9000_0000, 0x1000)], &[]));
    assert!(!nodes.add(b"and another", 0, &[(0x9000_1000, 0x1000)], &[]));
    assert_eq!((nodes.count(), nodes.left_out()), (PLATFORM_NODES_MAX, 2));
}

#[test]
fn the_table_reads_back_as_handed_out() {
    let nodes = table(VIRT_V2);
    let bytes = nodes.as_bytes();
    assert_eq!(bytes.len(), 8 + nodes.count() * core::mem::size_of::<PlatformNode>());
    assert_eq!(core::mem::size_of::<PlatformNode>(), 128);
    let (header, records) = nodes::read(bytes).expect("the table");
    let records: Vec<PlatformNode> = records.collect();
    assert_eq!((header.count as usize, records.len(), header.left_out), (nodes.count(), nodes.count(), 0));
    assert!(records.iter().zip(nodes.iter()).all(|(a, b)| a.compatible() == b.compatible() && a.regs == b.regs && a.lines == b.lines && a.flags == b.flags));
    // A table shorter than its header says is refused; so is one shorter than a header.
    assert!(nodes::read(&bytes[..bytes.len() - 1]).is_none());
    assert!(nodes::read(&bytes[..4]).is_none());
}

// 801-KRN-0244: memory a node's registers may not be lent over, by UEFI memory type. Firmware lists a device's
// registers as reserved or as memory-mapped I/O (the DEXP's CRB TPM as reserved), which are lent.
#[test]
fn registers_listed_as_reserved_or_io_are_not_ram() {
    for kind in [0, 11, 12, 13] { assert!(!nodes::holds_ram(kind), "kind {}", kind); }
    for kind in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 14, 15] { assert!(nodes::holds_ram(kind), "kind {}", kind); }
    assert!(!nodes::holds_ram(16) && !nodes::holds_ram(0x7000_0000), "an unknown or OEM type is not memory the system uses");
}

#[test]
fn the_h5s_second_mmc_node_is_the_wifi_modules_sdio_alone() {
    // 100004-KRN-0306: init gives bcm_fmac the second node named allwinner,sun50i-h5-mmc, as the Wi-Fi module's child is on
    // no bus the CPU reaches. On the Zero Plus2 that is mmc1, behind which the tree puts the AP6212; the H618's mmc1 is
    // disabled and the A64's are -a64-mmc, so neither board has such a node.
    let nodes = table(ZERO_PLUS2);
    let h5 = named(&nodes, "allwinner,sun50i-h5-mmc");
    assert_eq!(h5.iter().map(|(_, n)| n.regs[0]).collect::<Vec<_>>(), [[0x01C0_F000, 0x1000], [0x01C1_0000, 0x1000]]);
    for blob in [ZERO3, PINEPHONE, VIRT_V2, VIRT_V3] { assert!(named(&table(blob), "allwinner,sun50i-h5-mmc").is_empty()); }
    let tree = fdt::Tree::open(ZERO_PLUS2).unwrap();
    assert!(tree.find(|n| n.compatible(&["brcm,bcm4329-fmac"])).is_some());
}

#[test]
fn the_zero_3s_emac_and_what_init_writes_for_it() {
    // 100004-KRN-0305: init reads the EMAC node from the tree's copy by its first range, then writes the H616's clocks,
    // pins and clock register. On the Zero 3: the PHY at MDIO 1, rgmii-rxid, 700 ps of TX delay, no address in the tree;
    // the clock register's low half 0x1C06, so 0x00058000 at reset reads 0x00051C06 after, DRV's value.
    let tree = fdt::Tree::open(ZERO3).unwrap();
    let nodes = table(ZERO3);
    let (index, emac) = named(&nodes, "allwinner,sun50i-h616-emac0")[0];
    assert_eq!(emac.regs[0], [0x0502_0000, 0x1_0000]);
    let read = emac_setup::read(&tree, emac.regs[0][0]).unwrap();
    assert_eq!(read, emac_setup::Emac { phy: Some(1), mode: b"rgmii-rxid", tx_ps: 700, rx_ps: 0, mac: None });
    let bits = emac_setup::syscon_bits(read.mode, read.tx_ps, read.rx_ps).unwrap();
    assert_eq!((0x0005_8000 & !emac_setup::SYSCON_EMAC.2) | bits, 0x0005_1C06);
    assert_eq!(emac_setup::syscon_bits(b"rmii", 0, 0), None);
    assert_eq!(emac_setup::syscon_bits(b"rgmii", 800, 0), None);
    // The nodes the writes go to are the tree's, each one page of its own, none of them the EMAC's.
    for name in [emac_setup::H616_CCU, emac_setup::H616_PINS, emac_setup::H616_SYSCON] {
        let found = named(&nodes, core::str::from_utf8(name).unwrap());
        assert_eq!(found.len(), 1, "{:?}", core::str::from_utf8(name));
        assert_ne!(found[0].0, index);
    }
    // Port I's words: PI6 kept in the configuration, drive and pull words; the others function 2, level 3, no pull.
    let pins = emac_setup::H616_EMAC0.iter().filter(|w| w.0 == emac_setup::Block::Pins).collect::<Vec<_>>();
    assert_eq!(pins[0].1, 0x120);
    assert_eq!(pins[0].2 & 0xF << 24, 0);
    assert!(pins.iter().all(|w| w.1 >= 0x120 && w.1 < 0x120 + 0x24));
    // The other boards' trees hold no enabled EMAC of this kind.
    for blob in [ZERO_PLUS2, PINEPHONE, VIRT_V2, VIRT_V3] { assert!(named(&table(blob), "allwinner,sun50i-h616-emac0").is_empty()); }
}

// The USB controllers the kernel stops before the firmware's memory joins the pool (100004-KRN-0307).
fn usb_controllers(blob: &[u8]) -> Vec<(usb_halt::Kind, u64, u64)> {
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut found = Vec::new();
    usb_halt::controllers(&tree, |kind, base, size| found.push((kind, base, size)));
    found
}

#[test]
fn the_usb_controllers_the_kernel_stops_are_the_enabled_ehci_and_ohci_nodes() {
    use usb_halt::Kind::{Ehci, Ohci};
    assert!(usb_controllers(VIRT_V2).is_empty() && usb_controllers(VIRT_V3).is_empty());
    // The Zero 3's second pair, where DRV saw U-Boot's OHCI running (HcControl 0x8F); its first and last two are disabled.
    assert_eq!(usb_controllers(ZERO3), [(Ehci, 0x520_0000, 0x100), (Ohci, 0x520_0400, 0x100)]);
    assert_eq!(usb_controllers(ZERO_PLUS2), [(Ehci, 0x1c1_a000, 0x100), (Ohci, 0x1c1_a400, 0x100)]);
    assert_eq!(usb_controllers(PINEPHONE).len(), 4);
}

#[test]
fn what_the_kernel_writes_to_stop_them() {
    // OHCI: DRV's 0x8F (operational, periodic and isochronous lists on) goes to USBRESET with no list; a suspended one too.
    assert_eq!(usb_halt::ohci_stop(0x8F), Some(0x03));
    assert_eq!(usb_halt::ohci_stop(0xC3), Some(0x03));
    assert_eq!(usb_halt::ohci_stop(0x0603), None);
    // EHCI: Run/Stop and both schedules off, the threshold kept; a halted one is left alone.
    assert_eq!(usb_halt::ehci_stop(0x0008_0031), Some(0x0008_0000));
    assert_eq!(usb_halt::ehci_stop(0x0008_0000), None);
    assert_eq!(usb_halt::ehci_operational(0x0100_0010), 0x10);
}

#[test]
fn the_h5s_mmc1_clock_and_its_ccu() {
    // 100004-KRN-0310: SDMMC1_CLK_REG at CCU+0x08C, MOB's value within its mask: gated on, PLL_PERIPH0(2X) at 1.2 GHz,
    // N /1, M /12, so SCLK 100 MHz and the card's 50 MHz, the most the H5's mmc1 runs.
    let (offset, mask, value) = nodes::H5_MMC1_CLOCK;
    assert_eq!((offset, mask), (0x08C, 0x8303_000F));
    assert_eq!(value & !mask, 0);
    assert_ne!(value & 0x8000_0000, 0);
    assert_eq!((value >> 24) & 3, 1);
    let sclk = 1_200_000_000u32 / (1 << ((value >> 16) & 3)) / ((value & 0xF) + 1);
    assert_eq!((sclk, sclk / 2), (100_000_000, 50_000_000));
    // The H5's tree has its CCU at 0x01C20000, a page the kernel keeps; the H618's has its own, and virt's none.
    let h5 = table(ZERO_PLUS2);
    let ccu = named(&h5, "allwinner,sun50i-h5-ccu");
    assert_eq!(ccu.len(), 1);
    assert_eq!(h5.pages(ccu[0].0, 0).unwrap().0, 0x01c2_0000);
    assert!(named(&table(ZERO3), "allwinner,sun50i-h5-ccu").is_empty());
    for blob in [VIRT_V2, VIRT_V3] { assert!(named(&table(blob), "allwinner,sun50i-h5-ccu").is_empty()); }
}

#[test]
fn the_h5s_four_ehcis_with_the_expansion_board() {
    // 100004-KRN-0314, for MOB's 100004-MOB-0019: the board's tree has HCI0 to HCI3's EHCIs (HCI2 and HCI3 enabled by the
    // card's tree for the expansion board); init keeps up to four, as mind::usb::EHCI has four slot pairs.
    let h5 = table(ZERO_PLUS2);
    let ehcis = named(&h5, "allwinner,sun8i-h3-ehci");
    assert!(!ehcis.is_empty() && ehcis.len() <= 4, "{}", ehcis.len());
}

#[test]
fn the_h5s_mixer_and_tcon_for_the_flip_share_no_page() {
    // 100004-KRN-0319, for DRV's 100004-DRV-0125: mixer 0 at 0x01100000, of which the first 16 KiB are lent, and the
    // TCON TV's page at 0x01C0C000; no other node's registers in either, so each is lent as it is.
    let h5 = table(ZERO_PLUS2);
    let mixer = named(&h5, core::str::from_utf8(nodes::H5_DE2_MIXER0).unwrap());
    let tcon = named(&h5, core::str::from_utf8(nodes::H3_TCON_TV).unwrap());
    assert_eq!((mixer.len(), tcon.len()), (1, 1));
    let (base, bytes) = h5.pages(mixer[0].0, 0).unwrap();
    assert_eq!(base, 0x0110_0000);
    let (offset, length) = nodes::DE2_MIXER_WINDOW;
    assert!(offset % 4096 == 0 && length % 4096 == 0 && offset + length <= bytes as usize && length == 16 * 1024);
    assert_eq!(h5.pages(tcon[0].0, 0).unwrap(), (0x01c0_c000, 0x1000));
    assert_eq!((h5.sharer(mixer[0].0, 0), h5.sharer(tcon[0].0, 0)), (None, None));
    // Elsewhere neither is found, so sunxi_display is not started there.
    for blob in [VIRT_V2, VIRT_V3, ZERO3] { assert!(named(&table(blob), "allwinner,sun8i-h3-de2-mixer-0").is_empty()); }
    // Two buffers of the GOP's 2560x1440 frame: 7200 pages, past the arena's 8 MiB share, so from the frame pool.
    let frame = 2560usize * 1440 * 4;
    assert_eq!(nodes::FLIP_BUFFERS * frame.next_multiple_of(4096), 29_491_200);
}

#[test]
fn the_zero_3s_display_blocks_are_added_and_share_no_page() {
    // 100004-KRN-0320, for DRV's 100004-DRV-0122: U-Boot's Zero 3 tree names no display block, so the kernel adds the
    // H616's five at Jernej Skrabec's ranges; each window then holds nothing else, and no other tree gets them.
    let mut zero3 = table(ZERO3);
    let before = zero3.count();
    assert_eq!(zero3.add_h616_display(), 5);
    assert_eq!(zero3.count(), before + 5);
    for (k, &(name, base, size)) in nodes::H616_DISPLAY.iter().enumerate() {
        let index = before + k;
        assert_eq!(zero3.get(index).unwrap().compatible(), name);
        assert_eq!(zero3.pages(index, 0), Some((base, size)));
        assert_eq!(zero3.sharer(index, 0), None, "{}", core::str::from_utf8(name).unwrap());
    }
    // Added once: a table that has them gets none again.
    assert_eq!(zero3.add_h616_display(), 0);
    for blob in [ZERO_PLUS2, PINEPHONE, VIRT_V2, VIRT_V3] { assert_eq!(table(blob).add_h616_display(), 0); }
}

// The status LED's bank (100004-KRN-0367): only the LED's own bits and DAT are the kernel's; SPI0's and TWI0's pins are not.
#[test]
fn the_status_leds_bits_in_its_bank() {
    let owns = |offset: usize, pin: usize, mask: u32| mask & nodes::sunxi_pin_bits(offset, pin) != 0;
    // The Zero 3's PC13, port C at PIO +0x48: CFG1 bits 20-23, DAT, DRV0 and PULL0 bits 26-27.
    for (offset, mask) in [(0x04, 0xF << 20), (0x10, 1), (0x10, 1 << 13), (0x14, 3 << 26), (0x1C, 3 << 26)] { assert!(owns(offset, 13, mask), "{offset:#x} {mask:#x}"); }
    assert!(!owns(0x00, 13, 0x0007_7707), "SPI0's PC_CFG0");
    assert!(!owns(0x04, 13, !(0xF << 20)), "CFG1's other pins");
    assert!(!owns(0x14, 13, !(3 << 26)) && !owns(0x1C, 13, !(3 << 26)), "DRV0 and PULL0's other pins");
    for offset in [0x08, 0x0C, 0x18, 0x20] { assert!(!owns(offset, 13, u32::MAX), "{offset:#x}"); }
    // A read: a mask of 0 touches nothing.
    for offset in (0..0x24).step_by(4) { assert!(!owns(offset, 13, 0)); }
    // The H5's PA17: TWI0's PA11 and PA12 in CFG1 and PULL0 are not the LED's; DRV1 and PULL1 bits 2-3 are.
    assert!(!owns(0x04, 17, 0xFF << 12) && !owns(0x1C, 17, 0xF << 22));
    assert!(owns(0x08, 17, 0xF << 4) && owns(0x18, 17, 3 << 2) && owns(0x20, 17, 3 << 2));
    assert!(!owns(0x14, 17, u32::MAX) && !owns(0x1C, 17, u32::MAX), "pin 17's pairs are in DRV1 and PULL1");
}

#[test]
fn the_second_uarts_divisor_within_two_percent() {
    // 24 MHz: 115 200 is 13 (0.16 % fast), 1 500 000 is 1 exactly; 921 600 (750 000 or 1 500 000) and 3 000 000 are not.
    assert_eq!(nodes::uart_divisor(24_000_000, 115_200), Some(13));
    assert_eq!(nodes::uart_divisor(24_000_000, 1_500_000), Some(1));
    assert_eq!(nodes::uart_divisor(24_000_000, 9_600), Some(156));
    assert_eq!(nodes::uart_divisor(24_000_000, 921_600), None);
    assert_eq!(nodes::uart_divisor(24_000_000, 3_000_000), None);
    assert_eq!(nodes::uart_divisor(24_000_000, 0), None);
    assert_eq!(nodes::uart_divisor(24_000_000, 1), None, "past 16 bits");
    // Every divisor it gives is within 2 % of the rate asked.
    for rate in (300..4_000_000).step_by(997) {
        if let Some(d) = nodes::uart_divisor(24_000_000, rate) { let actual = 24_000_000 / (16 * d as u64); assert!(actual.abs_diff(rate as u64) * 50 <= rate as u64, "{rate} {d}"); }
    }
}

#[test]
fn the_h5s_uart1_opening_and_what_the_kernel_keeps() {
    use fdt::{H5_CCU, H5_PIO};
    let open = nodes::second_open(H5_CCU, H5_PIO);
    let writes = open.writes;
    // The bus gate and the reset, bit 17 of each; port G at PIO + 0xD8: PG6 and PG7 in CFG0's top byte, PG8 and PG9 in
    // CFG1's bottom byte, function 2; PULL0's pairs of PG7 and PG9 pulled up.
    assert_eq!(writes, [(0x01C2_006C, 1 << 17, 1 << 17), (0x01C2_02D8, 1 << 17, 1 << 17), (0x01C2_08D8, 0xFF00_0000, 0x2200_0000),
        (0x01C2_08DC, 0xFF, 0x22), (0x01C2_08F4, 0x000C_C000, 0x0004_4000)]);
    for (at, mask, value) in writes { assert_eq!(value & !mask, 0, "{at:#x}: no bit outside its mask"); assert!(at & 3 == 0 && at >> 12 == H5_CCU >> 12, "{at:#x}: in the CCU's and PIO's page"); }
    // What it keeps: those bits and APB2's source and dividers, nothing else of those registers or their neighbours.
    for (at, mask, _) in writes { assert_eq!(open.bits(at), mask); }
    assert_eq!(open.bits(H5_CCU + 0x058), 0x0303_001F);
    for at in [H5_CCU + 0x068, H5_CCU + 0x2D4, H5_PIO + 0xD8 + 0x10, H5_PIO + 0xD8 + 0x20, H5_PIO] { assert_eq!(open.bits(at), 0, "{at:#x}"); }
    // APB2 from the 24 MHz oscillator undivided only.
    assert!(open.undivided(0x0100_0000));
    assert!(open.undivided(0x0100_0000 | 1 << 31 | 0xFF << 5), "bits outside source, N and M do not count");
    for config in [0, 0x0200_0000, 0x0101_0000, 0x0100_0001, 0x0300_0000] { assert!(!open.undivided(config), "{config:#x}"); }
}

#[test]
fn the_a733s_uart1_opening_and_what_the_kernel_keeps() {
    use fdt::{A733_CCU, A733_PIO};
    assert_eq!(nodes::A733_CCU, A733_CCU);
    let open = nodes::second_open(A733_CCU, A733_PIO);
    // Reset (bit 16) then gate (bit 0) of CCU + 0xE04; PG6 to PG9 at function 2 in PIO + 0x380 and 0x384; no pull on them.
    assert_eq!(open.writes, [(0x0200_2E04, 1 << 16, 1 << 16), (0x0200_2E04, 1, 1), (0x0200_0380, 0xFF00_0000, 0x2200_0000), (0x0200_0384, 0xFF, 0x22),
        (0x0200_03B0, 0x000F_F000, 0)]);
    for (at, mask, value) in open.writes { assert_eq!(value & !mask, 0, "{at:#x}: no bit outside its mask"); assert_eq!(at & 3, 0); }
    // SDC1's bits of the same registers, PG0 to PG5 (205-KRN-0388), are not the UART's: init's writes for the radio pass.
    assert_eq!(open.bits(0x0200_0380) & 0x00FF_FFFF, 0);
    assert_eq!(open.bits(0x0200_03B0) & 0xFFF, 0);
    // Both bits of the one register are kept, and `apb-uart`'s source and divider; the neighbours are not.
    assert_eq!(open.bits(0x0200_2E04), 0x0001_0001);
    assert_eq!(open.bits(0x0200_2538), 0x0700_001F);
    for at in [0x0200_2E00, 0x0200_2E08, 0x0200_2534, 0x0200_253C, 0x0200_0390, 0x0200_0394, 0x0200_0398, 0x0200_03B4] { assert_eq!(open.bits(at), 0, "{at:#x}"); }
    // What the board's registers read under Linux (2026-12-31) is what these writes leave: applied to them, nothing changes.
    for (at, read) in [(0x0200_2E04, 0x0001_0001), (0x0200_0380, 0x2222_2222), (0x0200_0384, 0x0FFF_F022), (0x0200_03B0, 0x555u32)] {
        for (_, mask, value) in open.writes.iter().filter(|w| w.0 == at) { assert_eq!(read & !mask | value, read, "{at:#x}"); }
    }
    // `apb-uart` from the 24 MHz oscillator undivided only.
    assert!(open.undivided(0) && open.undivided(1 << 31), "bits outside source and M do not count");
    for config in [1, 0x1F, 1 << 24, 2 << 24, 4 << 24] { assert!(!open.undivided(config), "{config:#x}"); }
}
