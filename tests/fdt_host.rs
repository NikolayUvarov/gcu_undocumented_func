//! Host tests of the device tree reader (common/fdt.rs, 100000-PRT-0009): QEMU `virt`'s trees (GICv2 as U-Boot hands
//! it to the loader, GICv3 as QEMU dumps it), the PinePhone's and the two Allwinner boards' (Linux v6.12, 100004-PRT-0013),
//! small trees made here for what those lack, and truncated, mutated and malformed blobs, which must yield nothing rather
//! than a panic.
#[path = "../common/fdt.rs"]
mod fdt;

use fdt::{board, console, cpus, h5_second_uart, reserved, Conduit, Led, SecondUart, Tree, Uart, UartKind, Watchdog, WatchdogKind};

// QEMU 8.2's `virt,acpi=off,gic-version=2,highmem=off` with four Cortex-A53 and 2 GiB, as U-Boot 2025.10 (Ubuntu's
// u-boot-qemu) hands it to the loader through the UEFI configuration table.
const VIRT_V2: &[u8] = include_bytes!("data/fdt/virt-gicv2-uboot.dtb");
// QEMU 8.2's `virt,gic-version=3,highmem=off`, `-cpu max -smp 4`, from `-machine dumpdtb`, compacted by dtc.
const VIRT_V3: &[u8] = include_bytes!("data/fdt/virt-gicv3.dtb");
// Linux v6.12's sun50i-a64-pinephone-1.2.dts, compiled without sun50i-a64-cpu-opp.dtsi (THIRD_PARTY.md).
const PINEPHONE: &[u8] = include_bytes!("data/fdt/pinephone-1.2.dtb");
// Linux v6.12's sun50i-h5-orangepi-zero-plus2.dts and sun50i-h618-orangepi-zero3.dts (THIRD_PARTY.md, 100004-PRT-0013).
const ZERO_PLUS2: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");
const ZERO3: &[u8] = include_bytes!("data/fdt/orangepi-zero3-h618.dtb");

fn mpidrs(tree: &Tree) -> (Vec<u64>, usize) { let mut all = Vec::new(); let (_, left) = cpus(tree, |m| all.push(m)); (all, left) }

#[test]
fn qemus_gicv2_tree_through_u_boot() {
    let tree = Tree::open(VIRT_V2).unwrap();
    assert_eq!((tree.version, tree.size), (17, VIRT_V2.len()));
    let b = board(&tree);
    let gic = b.gic.unwrap();
    assert_eq!((gic.version, gic.distributor, gic.cpu_interface, gic.v2m, gic.redistributor, gic.its), (2, 0x0800_0000, 0x0801_0000, 0x0802_0000, 0, 0));
    assert_eq!(b.timer, Some(27));
    assert_eq!(b.timer_erratum, None);
    assert_eq!(b.psci, Some(Conduit::Hvc));
    assert_eq!(b.console, Some(Uart { base: 0x0900_0000, kind: UartKind::Pl011, spi: Some(1), speed: None }));
    assert_eq!(b.rtc, Some((0x0901_0000, Some(2))));
    assert_eq!(b.ecam, Some((0x3F00_0000, 0, 15)));
    assert_eq!(b.framebuffer, None);
    assert_eq!(b.watchdog, None, "QEMU's virt has no watchdog (100004-PRT-0015)");
    assert_eq!(mpidrs(&tree), (vec![0, 1, 2, 3], 0));
    assert_eq!(tree.at_path(b"/memory@40000000").unwrap().first_reg(), Some((0x4000_0000, 0x8000_0000)));
    assert_eq!(tree.at_path(b"/chosen").unwrap().string("u-boot,version"), Some(&b"2025.10-0ubuntu0.24.04.4"[..]));
}

#[test]
fn the_status_led_of_each_board_on_the_bench() {
    // 100004-PRT-0019: the Zero 3's green LED by its `function`, PC13, its port at 0x24 bytes a port from the controller;
    // the Zero Plus2's red one by its older `label`, PA17; none on the PinePhone (indicators only) or QEMU's virt.
    let led = |blob| board(&Tree::open(blob).unwrap()).status_led;
    assert_eq!(led(ZERO3), Some(Led { port: 0x0300_B000 + 2 * 0x24, pin: 13 }));
    assert_eq!(led(ZERO_PLUS2), Some(Led { port: 0x01C2_0800, pin: 17 }));
    assert_eq!(led(PINEPHONE), None);
    assert_eq!(led(VIRT_V2), None);
    assert_eq!(led(VIRT_V3), None);
}

#[test]
fn dma_coherent_on_qemu_alone() {
    // 100004-KRN-0304: no node of the boards' trees is `dma-coherent`, so their DMA regions are mapped uncached; QEMU's
    // virt marks its PCI host so, through U-Boot as well.
    let coherent = |blob| board(&Tree::open(blob).unwrap()).dma_coherent;
    assert!(!coherent(ZERO3) && !coherent(ZERO_PLUS2) && !coherent(PINEPHONE));
    assert!(coherent(VIRT_V2) && coherent(VIRT_V3));
}

#[test]
fn qemus_gicv3_tree() {
    let tree = Tree::open(VIRT_V3).unwrap();
    let b = board(&tree);
    let gic = b.gic.unwrap();
    assert_eq!((gic.version, gic.distributor, gic.redistributor, gic.its, gic.cpu_interface, gic.v2m), (3, 0x0800_0000, 0x080A_0000, 0x0808_0000, 0, 0));
    assert_eq!((b.timer, b.psci), (Some(27), Some(Conduit::Hvc)));
    assert_eq!(b.console.map(|u| (u.base, u.kind, u.spi)), Some((0x0900_0000, UartKind::Pl011, Some(1))));
    assert_eq!(mpidrs(&tree).0.len(), 4);
}

#[test]
fn the_pinephones_tree() {
    let tree = Tree::open(PINEPHONE).unwrap();
    let b = board(&tree);
    let gic = b.gic.unwrap();
    assert_eq!((gic.version, gic.distributor, gic.cpu_interface, gic.v2m), (2, 0x01C8_1000, 0x01C8_2000, 0));
    assert_eq!(b.timer, Some(27));
    assert_eq!(b.timer_erratum, Some(fdt::Erratum::Sun50iA64), "the A64's counter erratum is named");
    assert_eq!(b.watchdog, Some(Watchdog { base: 0x01C2_0CA0, kind: WatchdogKind::A31 }), "the A64's watchdog, the A31's (100004-PRT-0015)");
    assert_eq!(b.psci, Some(Conduit::Smc));
    // UART0 through the alias serial0, a DesignWare 16550 with 32-bit registers, SPI 0, 115200 from stdout-path.
    assert_eq!(b.console, Some(Uart { base: 0x01C2_8000, kind: UartKind::Ns16550 { shift: 2, width: 4, designware: true }, spi: Some(0), speed: Some(115_200) }));
    assert_eq!(console(&tree), b.console);
    // No PL031, no PCI; the firmware's framebuffers are disabled until it fills one in.
    assert_eq!((b.rtc, b.ecam, b.framebuffer), (None, None, None));
    assert_eq!(mpidrs(&tree), (vec![0, 1, 2, 3], 0));
    let mut ranges = 0;
    reserved(&tree, |_, _| ranges += 1);
    assert_eq!(ranges, 0);
    assert_eq!(tree.resolve(b"serial0").unwrap().name(), b"serial@1c28000");
    assert_eq!(tree.at_path(b"/soc/serial@1c28000").unwrap().first_reg(), Some((0x01C2_8000, 0x400)));
    assert!(tree.at_path(b"/soc/serial").is_some(), "a part without a unit address matches");
}

// The status of the node at `path`: None without the node.
fn status<'a>(tree: &'a Tree, path: &[u8]) -> Option<&'a [u8]> { tree.at_path(path).map(|node| node.string("status").unwrap_or(b"okay")) }

#[test]
fn the_orange_pi_zero_plus2s_tree() {
    // Allwinner H5: the A64's addresses for the GIC-400 and UART0, four Cortex-A53, PSCI by SMC to TF-A.
    let tree = Tree::open(ZERO_PLUS2).unwrap();
    let b = board(&tree);
    let gic = b.gic.unwrap();
    assert_eq!((gic.version, gic.distributor, gic.cpu_interface, gic.v2m, gic.redistributor, gic.its), (2, 0x01C8_1000, 0x01C8_2000, 0, 0, 0));
    assert_eq!(b.timer, Some(27), "the virtual timer, PPI 11");
    assert_eq!(b.timer_erratum, None, "the A64's counter erratum is the A64's alone");
    assert_eq!(b.watchdog, Some(Watchdog { base: 0x01C2_0CA0, kind: WatchdogKind::A31 }), "the H5's watchdog, the A31's alone in its compatible (100004-PRT-0015)");
    assert_eq!(b.psci, Some(Conduit::Smc));
    // UART0 through serial0, a DesignWare 16550 with 32-bit registers 4 bytes apart, SPI 0, 115200 from stdout-path.
    assert_eq!(b.console, Some(Uart { base: 0x01C2_8000, kind: UartKind::Ns16550 { shift: 2, width: 4, designware: true }, spi: Some(0), speed: Some(115_200) }));
    assert_eq!(console(&tree), b.console);
    assert_eq!((b.rtc, b.ecam, b.framebuffer), (None, None, None));
    assert_eq!(mpidrs(&tree), (vec![0, 1, 2, 3], 0));
    // No memory node: U-Boot adds one at boot, and the loader takes memory from UEFI's map.
    assert!(tree.at_path(b"/memory").is_none());
    // UART1 (the AP6212's Bluetooth) is enabled in UART0's page: the console's page is not UART0's alone.
    assert_eq!(status(&tree, b"/soc/serial@1c28400"), Some(&b"okay"[..]));
    assert_eq!(status(&tree, b"/soc/serial@1c28800"), Some(&b"disabled"[..]));
    assert_eq!(status(&tree, b"/soc/serial@1c28c00"), Some(&b"disabled"[..]));
}

#[test]
fn the_orange_pi_zero3s_tree() {
    // Allwinner H618: the H6/H616 layout, the GIC-400 and UART0 elsewhere.
    let tree = Tree::open(ZERO3).unwrap();
    let b = board(&tree);
    let gic = b.gic.unwrap();
    assert_eq!((gic.version, gic.distributor, gic.cpu_interface, gic.v2m, gic.redistributor, gic.its), (2, 0x0302_1000, 0x0302_2000, 0, 0, 0));
    assert_eq!((b.timer, b.timer_erratum, b.psci), (Some(27), None, Some(Conduit::Smc)));
    assert_eq!(b.console, Some(Uart { base: 0x0500_0000, kind: UartKind::Ns16550 { shift: 2, width: 4, designware: true }, spi: Some(0), speed: Some(115_200) }));
    assert_eq!(console(&tree), b.console);
    assert_eq!((b.rtc, b.ecam, b.framebuffer), (None, None, None));
    // The H616's watchdog, named after its own compatible as the A31's (100004-PRT-0015).
    assert_eq!(b.watchdog, Some(Watchdog { base: 0x0300_90A0, kind: WatchdogKind::A31 }));
    assert_eq!(mpidrs(&tree), (vec![0, 1, 2, 3], 0));
    assert!(tree.at_path(b"/memory").is_none());
    // UART1 to UART5 share UART0's page, all disabled in this tree.
    for path in [&b"/soc/serial@5000400"[..], b"/soc/serial@5000800", b"/soc/serial@5000c00", b"/soc/serial@5001000", b"/soc/serial@5001400"] {
        assert_eq!(status(&tree, path), Some(&b"disabled"[..]), "{}", String::from_utf8_lossy(path));
    }
}

// A tree written here: the header, an empty reservation block unless given, the structure and the strings.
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

// A board behind a bus that moves its addresses, a 16550 with byte registers chosen by an alias with options, and what
// a disabled node or a CPU PSCI does not start leaves out.
fn translated_board() -> Vec<u8> {
    let mut w = Writer { reservations: vec![(0x4800_0000, 0x10_0000)], ..Default::default() };
    w.begin("").cells("#address-cells", &[2]).cells("#size-cells", &[2]).cells("interrupt-parent", &[1]);
    w.begin("chosen").text("stdout-path", "uart1:9600n8").end();
    w.begin("aliases").text("uart1", "/bus@f0000000/serial@200").end();
    w.begin("psci").text("compatible", "arm,psci-0.2").text("method", "smc").end();
    w.begin("cpus").cells("#address-cells", &[2]).cells("#size-cells", &[0]);
    w.begin("cpu@0").text("device_type", "cpu").cells("reg", &[0, 0x0]).text("enable-method", "psci").end();
    w.begin("cpu@100").text("device_type", "cpu").cells("reg", &[0, 0x100]).text("enable-method", "psci").end();
    w.begin("cpu@200").text("device_type", "cpu").cells("reg", &[0, 0x200]).text("enable-method", "spin-table").end();
    w.begin("cpu@300").text("device_type", "cpu").cells("reg", &[0, 0x300]).text("enable-method", "psci").text("status", "disabled").end();
    w.end();
    // A bus at 0xF000_0000 whose children count from 0 in one cell each.
    w.begin("bus@f0000000").cells("#address-cells", &[1]).cells("#size-cells", &[1]).cells("ranges", &[0, 0, 0xF000_0000, 0x10_0000]);
    w.begin("interrupt-controller@1000").text("compatible", "arm,gic-400").prop("interrupt-controller", &[]).cells("#interrupt-cells", &[3]).cells("phandle", &[1])
        .cells("reg", &[0x1000, 0x1000, 0x2000, 0x2000]).end();
    w.begin("serial@200").text("compatible", "ns16550a").cells("reg", &[0x200, 0x100]).cells("interrupts", &[0, 5, 4]).end();
    w.begin("rtc@300").text("compatible", "arm,pl031").cells("reg", &[0x300, 0x100]).text("status", "disabled").end();
    w.end();
    // A bus without `ranges`: its children's addresses do not reach the CPU.
    w.begin("hidden").cells("#address-cells", &[1]).cells("#size-cells", &[1]);
    w.begin("timer").text("compatible", "arm,armv8-timer").cells("reg", &[0x10, 0x10]).cells("interrupts", &[1, 13, 4, 1, 14, 4, 1, 11, 4, 1, 10, 4]).end();
    w.end();
    w.begin("reserved-memory").cells("#address-cells", &[2]).cells("#size-cells", &[2]).prop("ranges", &[]);
    w.begin("tfa@40000000").cells("reg", &[0, 0x4000_0000, 0, 0x2_0000]).prop("no-map", &[]).end();
    w.end();
    w.end();
    w.finish()
}

#[test]
fn addresses_through_ranges_aliases_and_options() {
    let blob = translated_board();
    let tree = Tree::open(&blob).unwrap();
    let b = board(&tree);
    let gic = b.gic.unwrap();
    assert_eq!((gic.distributor, gic.cpu_interface), (0xF000_1000, 0xF000_2000));
    assert_eq!(b.console, Some(Uart { base: 0xF000_0200, kind: UartKind::Ns16550 { shift: 0, width: 1, designware: false }, spi: Some(5), speed: Some(9600) }));
    assert_eq!(b.psci, Some(Conduit::Smc));
    assert_eq!(b.rtc, None, "a disabled node is not used");
    // The timer's interrupts are still read (they need no address), but its reg cannot be translated.
    assert_eq!(b.timer, Some(27));
    assert_eq!(tree.at_path(b"/hidden/timer").unwrap().first_reg(), None);
    // Two CPUs PSCI starts; the spin table's is left out, the disabled one not counted.
    assert_eq!(mpidrs(&tree), (vec![0, 0x100], 1));
    let mut all = Vec::new();
    reserved(&tree, |a, s| all.push((a, s)));
    assert_eq!(all, vec![(0x4800_0000, 0x10_0000), (0x4000_0000, 0x2_0000)]);
}

#[test]
fn a_console_this_reader_does_not_drive_is_none() {
    for (compatible, shift, width) in [("snps,dw-apb-uart", 4, 4), ("snps,dw-apb-uart", 2, 3), ("samsung,exynos4210-uart", 0, 4)] {
        let mut w = Writer::default();
        w.begin("").cells("#address-cells", &[1]).cells("#size-cells", &[1]);
        w.begin("chosen").text("stdout-path", "/serial@100").end();
        w.begin("serial@100").text("compatible", compatible).cells("reg", &[0x100, 0x100]).cells("reg-shift", &[shift]).cells("reg-io-width", &[width]).end();
        w.end();
        assert_eq!(console(&Tree::open(&w.finish()).unwrap()), None, "{compatible} {shift} {width}");
    }
    // An alias to a missing node, and a stdout-path naming no alias.
    let mut w = Writer::default();
    w.begin("").begin("chosen").text("stdout-path", "serial9").end().begin("aliases").text("serial9", "/nowhere").end().end();
    assert_eq!(console(&Tree::open(&w.finish()).unwrap()), None);
}

#[test]
fn what_an_untrusted_blob_cannot_make_it_accept() {
    // Wrong magic, an older version, a size beyond the blob, a block beyond the size.
    let mut bad = VIRT_V2.to_vec();
    bad[0] = 0;
    assert!(Tree::open(&bad).is_none());
    let mut bad = VIRT_V2.to_vec();
    bad[20..24].copy_from_slice(&16u32.to_be_bytes());
    assert!(Tree::open(&bad).is_none());
    assert!(Tree::open(&VIRT_V2[..VIRT_V2.len() - 1]).is_none());
    let mut bad = VIRT_V2.to_vec();
    bad[36..40].copy_from_slice(&0x10_0000u32.to_be_bytes());
    assert!(Tree::open(&bad).is_none());
    // Every truncation of a valid tree, with its size made to fit: no panic, and never more nodes than the whole.
    let whole = { let t = Tree::open(PINEPHONE).unwrap(); let mut n = 0; assert!(t.walk(|_| { n += 1; true })); n };
    for len in (0..PINEPHONE.len()).step_by(7) {
        let mut cut = PINEPHONE[..len].to_vec();
        if cut.len() >= 8 { let l = len as u32; cut[4..8].copy_from_slice(&l.to_be_bytes()); }
        if let Some(t) = Tree::open(&cut) {
            let mut n = 0;
            t.walk(|_| { n += 1; true });
            assert!(n <= whole);
            let _ = board(&t);
        }
    }
    // Mutated bytes in the structure and strings, by a fixed generator: no panic.
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    for _ in 0..1500 {
        let mut blob = PINEPHONE.to_vec();
        for _ in 0..4 {
            seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17;
            let at = 40 + (seed as usize) % (blob.len() - 40);
            blob[at] = (seed >> 32) as u8;
        }
        if let Some(t) = Tree::open(&blob) { let _ = board(&t); cpus(&t, |_| {}); reserved(&t, |_, _| {}); }
    }
}

#[test]
fn a_tree_too_deep_ends_the_walk_and_a_second_root_is_not_read() {
    let mut w = Writer::default();
    for i in 0..fdt::MAX_DEPTH + 1 { w.begin(&format!("n{i}")); }
    for _ in 0..fdt::MAX_DEPTH + 1 { w.end(); }
    let blob = w.finish();
    let tree = Tree::open(&blob).unwrap();
    let mut n = 0;
    assert!(!tree.walk(|_| { n += 1; true }));
    assert_eq!(n, fdt::MAX_DEPTH);
    // A second root is never reached: the walk ends with the first.
    let mut w = Writer::default();
    w.begin("").end().begin("second").end();
    let blob = w.finish();
    let mut names = Vec::new();
    assert!(Tree::open(&blob).unwrap().walk(|n| { names.push(n.name().to_vec()); true }));
    assert_eq!(names, vec![b"".to_vec()]);
    // A property outside any node.
    let mut w = Writer::default();
    w.prop("x", &[1]).begin("").end();
    assert!(!Tree::open(&w.finish()).unwrap().walk(|_| true));
}

// A synthetic vendor-shaped A733 tree; no captured board DTB enters the repository.
fn a733_tree(stdout: Option<&[u8]>, bridge_kind: &str, bridge_cells: u32, bridge_parent: u32, ppi: bool, uart_status: &str, uart_width: Option<u32>) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").cells("#address-cells", &[2]).cells("#size-cells", &[2]).cells("interrupt-parent", &[2]);
    w.begin("aliases").text("serial0", "/serial@2500000").end();
    w.begin("chosen");
    if let Some(path) = stdout { w.prop("stdout-path", path); }
    w.end();
    w.begin("interrupt-controller@3400000").text("compatible", "arm,gic-v3").prop("interrupt-controller", &[])
        .cells("phandle", &[1]).cells("#interrupt-cells", &[3]).cells("reg", &[0, 0x0340_0000, 0, 0x1_0000, 0, 0x0346_0000, 0, 0x10_0000]).end();
    w.begin("wakeupgen").text("compatible", bridge_kind).prop("interrupt-controller", &[]).cells("phandle", &[2])
        .cells("#interrupt-cells", &[bridge_cells]).cells("interrupt-parent", &[bridge_parent]).end();
    w.begin("timer").text("compatible", "arm,armv8-timer").cells("interrupt-parent", &[if ppi { 2 } else { 1 }])
        .cells("interrupts", &[1, 13, 4, 1, 14, 4, 1, 11, 4, 1, 10, 4]).end();
    w.begin("serial@2500000").text("compatible", "allwinner,uart-v100").text("status", uart_status)
        .cells("reg", &[0, 0x0250_0000, 0, 0x400]).cells("interrupts", &[u32::from(ppi), 2, 4]).cells("current-speed", &[115200]);
    if let Some(width) = uart_width { w.cells("reg-io-width", &[width]); }
    w.end();
    w.begin("watchdog@2005000").text("compatible", "allwinner,wdt-v103").cells("reg", &[0, 0x0200_5000, 0, 0x20]).end();
    w.begin("psci").text("compatible", "arm,psci-1.0").text("method", "smc").end();
    w.begin("cpus").cells("#address-cells", &[1]).cells("#size-cells", &[0]);
    for cpu in 0..8 { w.begin(&format!("cpu@{:x}", cpu << 8)).text("device_type", "cpu").text("enable-method", "psci").cells("reg", &[cpu << 8]).end(); }
    w.end();
    w.begin("memory@40000000").text("device_type", "memory").cells("reg", &[0, 0x4000_0000, 1, 0]).end();
    w.begin("reserved-memory").cells("#address-cells", &[2]).cells("#size-cells", &[2]).prop("ranges", &[])
        .begin("bl31@48000000").cells("reg", &[0, 0x4800_0000, 0, 0x0100_0000]).prop("no-map", &[]).end().end();
    w.end(); w.finish()
}

#[test]
fn a733_uart_alias_interrupts_watchdog_cpus_and_reserved_ram() {
    let blob = a733_tree(None, "allwinner,sunxi-wakeupgen", 3, 1, false, "okay", None);
    let tree = Tree::open(&blob).unwrap();
    let b = board(&tree);
    assert!(tree.stdout_uses_serial0());
    assert_eq!(b.console, Some(Uart { base: 0x0250_0000, kind: UartKind::Ns16550 { shift: 2, width: 4, designware: true }, spi: Some(2), speed: Some(115200) }));
    assert_eq!(b.watchdog, Some(Watchdog { base: 0x0200_5000, kind: WatchdogKind::V103 }));
    assert_eq!(b.timer, Some(27));
    assert_eq!(mpidrs(&tree), ((0..8).map(|c| c << 8).collect(), 0));
    let mut ranges = Vec::new(); reserved(&tree, |a, s| ranges.push((a, s)));
    assert_eq!(ranges, vec![(0x4800_0000, 0x0100_0000)]);
    assert_eq!(tree.at_path(b"/memory@40000000").unwrap().first_reg(), Some((0x4000_0000, 0x1_0000_0000)));
    let mut seen = false;
    fdt::devices(&tree, |d| if d.compatible == b"allwinner,uart-v100" { seen = true; assert!(d.console); assert_eq!(&d.lines[..d.line_count], &[2]); });
    assert!(seen);
}

#[test]
fn wakeupgen_refuses_ppis_unknown_controllers_wrong_cells_and_cycles() {
    for (kind, cells, parent, ppi) in [("allwinner,sunxi-wakeupgen", 3, 1, true), ("example,other", 3, 1, false),
        ("allwinner,sunxi-wakeupgen", 2, 1, false), ("allwinner,sunxi-wakeupgen", 3, 2, false), ("allwinner,sunxi-wakeupgen", 3, 99, false)] {
        let blob = a733_tree(None, kind, cells, parent, ppi, "okay", None);
        let tree = Tree::open(&blob).unwrap();
        assert_eq!(console(&tree).unwrap().spi, None);
        if ppi { assert_eq!(board(&tree).timer, None); }
        fdt::devices(&tree, |d| if d.compatible == b"allwinner,uart-v100" { assert_eq!(d.line_count, 0); });
    }
}

#[test]
fn a733_explicit_console_is_not_replaced_by_alias_and_bad_uart_is_refused() {
    for path in [b"missing\0".as_slice(), b"\0", b"serial0", b"/watchdog@2005000\0"] {
        let blob = a733_tree(Some(path), "allwinner,sunxi-wakeupgen", 3, 1, false, "okay", None);
        let tree = Tree::open(&blob).unwrap();
        assert!(!tree.stdout_uses_serial0());
        assert_eq!(console(&tree), None);
    }
    for (status, width) in [("disabled", None), ("okay", Some(1)), ("okay", Some(3))] {
        let blob = a733_tree(None, "allwinner,sunxi-wakeupgen", 3, 1, false, status, width);
        assert_eq!(console(&Tree::open(&blob).unwrap()), None);
    }
    let blob = a733_tree(Some(b"serial0:57600n8\0"), "allwinner,sunxi-wakeupgen", 3, 1, false, "okay", Some(4));
    assert_eq!(console(&Tree::open(&blob).unwrap()).unwrap().speed, Some(57600));
}

// A copy of `blob` with the bytes at `value`'s place in it (a property's value) changed by `change`.
fn patched(blob: &[u8], value: &[u8], change: impl FnOnce(&mut [u8])) -> Vec<u8> {
    let at = value.as_ptr() as usize - blob.as_ptr() as usize;
    let mut copy = blob.to_vec(); change(&mut copy[at..at + value.len()]); copy
}

#[test]
fn the_h5s_uart1_on_its_exact_tuple_alone() {
    // 100004-KRN-0378: the Zero Plus2's UART1, the AP6212A's Bluetooth, at 0x01C28400 on SPI 1.
    let tree = Tree::open(ZERO_PLUS2).unwrap();
    let uart1 = Some(SecondUart { base: 0x01C2_8400, spi: 1, ccu: 0x01C2_0000, pio: 0x01C2_0800 });
    assert_eq!(h5_second_uart(&tree), uart1);
    assert_eq!(board(&tree).second_uart, uart1);
    // The A64 has a UART1 at the same address, the H618 and QEMU none: no other board opens one.
    for blob in [PINEPHONE, ZERO3, VIRT_V2, VIRT_V3] { assert_eq!(h5_second_uart(&Tree::open(blob).unwrap()), None); }
    // The H5's tree with one part of the tuple changed is refused: UART1 disabled, on another SPI, another root, no CCU.
    let node = tree.at_path(b"/soc/serial@1c28400").unwrap();
    let root = tree.at_path(b"/").unwrap();
    let ccu = tree.find(|n| n.compatible(&["allwinner,sun50i-h5-ccu"])).unwrap();
    let variants = [
        patched(ZERO_PLUS2, node.prop("status").unwrap(), |v| v[..4].copy_from_slice(b"fail")),
        patched(ZERO_PLUS2, node.prop("interrupts").unwrap(), |v| v[7] = 2),
        patched(ZERO_PLUS2, node.prop("reg-io-width").unwrap(), |v| v[3] = 1),
        patched(ZERO_PLUS2, root.prop("compatible").unwrap(), |v| { let n = v.len(); v[n - 2] = b'6'; }),
        patched(ZERO_PLUS2, ccu.prop("compatible").unwrap(), |v| v[0] = b'x'),
    ];
    for (i, blob) in variants.iter().enumerate() {
        let tree = Tree::open(blob).unwrap();
        assert_eq!(h5_second_uart(&tree), None, "variant {i}");
        assert!(board(&tree).console.is_some(), "variant {i}: the console stays");
    }
}

// 100005-KRN-0374: the part of ramoops U-Boot sets aside for MIND, next to its own log.
fn log_tree(reg: &[u32], extra: impl FnOnce(&mut Writer), others: impl FnOnce(&mut Writer)) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").cells("#address-cells", &[2]).cells("#size-cells", &[2]);
    w.begin("memory@80000000").text("device_type", "memory").cells("reg", &[0, 0x80000000, 0, 0xc0000000]).end();
    w.begin("reserved-memory").cells("#address-cells", &[2]).cells("#size-cells", &[2]).prop("ranges", &[]);
    w.begin("mind-log@e0000000").text("compatible", "mind,log").cells("reg", reg);
    extra(&mut w);
    w.end().begin("uboot-log@e03c0000").cells("reg", &[0, 0xe03c0000, 0, 0x40000]).end().end();
    others(&mut w);
    w.end().finish()
}

fn no_map(w: &mut Writer) { w.prop("no-map", &[]); }
const LOG_REG: &[u32] = &[0, 0xe0000000, 0, 0x3c0000];

#[test]
fn lasting_log_requires_one_checked_reservation() {
    let check = |blob: &[u8]| fdt::log_range(&Tree::open(blob).unwrap(), 1 << 40, (0x100000, 0x180000), |_, _| Ok(()));
    for blob in [VIRT_V2, VIRT_V3, ZERO3, ZERO_PLUS2, PINEPHONE] { assert_eq!(check(blob), Ok(None)); }
    assert_eq!(check(&log_tree(LOG_REG, no_map, |_| {})), Ok(Some((0xe0000000, 0x3c0000))));
    assert_eq!(check(&log_tree(LOG_REG, |w| { w.text("status", "disabled"); }, |_| {})), Ok(None));
    assert_eq!(check(&log_tree(LOG_REG, |_| {}, |_| {})), Err("NEEDS NO-MAP"));
    assert_eq!(check(&log_tree(LOG_REG, |w| { w.prop("no-map", &[1]); }, |_| {})), Err("NEEDS NO-MAP"));
    assert_eq!(check(&log_tree(LOG_REG, |w| { no_map(w); w.prop("reusable", &[]); }, |_| {})), Err("NEEDS NO-MAP"));
    assert_eq!(check(&log_tree(LOG_REG, no_map, |w| {
        w.begin("reserved-memory").begin("other").text("compatible", "mind,log").end().end();
    })), Err("MULTIPLE LOG RANGES"));
    let single = |reg: &[u32]| check(&log_tree(reg, no_map, |_| {}));
    assert_eq!(single(&[0, 0x200000, 0, 65536]), Ok(Some((0x200000, 65536))));
    assert_eq!(single(&[0, 0x200000, 0, 16 << 20]), Ok(Some((0x200000, 16 << 20))));
    assert_eq!(single(&[0, 0x201000, 0]), Err("BAD LOG RANGE"));
    assert_eq!(single(&[LOG_REG, LOG_REG].concat()), Err("BAD LOG RANGE"));
    assert_eq!(single(&[0, 1, 0, 65536]), Err("UNALIGNED RANGE"));
    assert_eq!(single(&[0, 4096, 0, 65537]), Err("UNALIGNED RANGE"));
    assert_eq!(single(&[0, 4096, 0, 61440]), Err("BAD LOG SIZE"));
    assert_eq!(single(&[0, 4096, 0, (16 << 20) + 4096]), Err("BAD LOG SIZE"));
    assert_eq!(single(&[0, 0, 0, 65536]), Err("OUTSIDE MAP"));
    assert_eq!(single(&[255, 0xfffff000, 0, 65536]), Err("OUTSIDE MAP"));
    assert_eq!(single(&[u32::MAX, 0xfffff000, 0, 65536]), Err("OUTSIDE MAP"));
    assert_eq!(single(&[0, 0xff000, 0, 65536]), Err("KERNEL IMAGE"));
    assert_eq!(single(&[0, 0xe0000000, 0, 0x400000]), Err("REGISTER OR RESERVATION"));
    let gpio = log_tree(LOG_REG, no_map, |w| {
        w.begin("bus").cells("#address-cells", &[1]).cells("#size-cells", &[1])
            .cells("ranges", &[0, 0, 0xdffff000, 0x4000]).begin("gpio")
            .cells("reg", &[0, 0x10, 0xff8, 0x10]).end().end();
    });
    assert_eq!(check(&gpio), Err("REGISTER OR RESERVATION"));
}

#[test]
fn only_reserved_device_blocks_can_keep_the_log() {
    let test = |regs: &[(u32, u64, u64)]| fdt::log_range(
        &Tree::open(&log_tree(LOG_REG, no_map, |_| {})).unwrap(), 1 << 40, (1, 2),
        |s, e| fdt::log_memory(s, e, regs.iter().copied(), |k| (1..=10).contains(&k)));
    let reserved = (0, 0xe0000000, 1024);
    assert_eq!(test(&[reserved, (7, 0xe0400000, 1)]), Ok(Some((0xe0000000, 0x3c0000))));
    assert_eq!(test(&[]), Err("NOT RESERVED"));
    assert_eq!(test(&[(0, 0xe0000000, 959)]), Err("NOT RESERVED"));
    assert_eq!(test(&[reserved, (7, 0xe03bf000, 1)]), Err("NOT RESERVED"));
    assert_eq!(test(&[reserved, (11, 0xe0000000, 1)]), Err("NOT RESERVED"));
    assert_eq!(test(&[reserved, (7, 0xe03c0000, 1)]), Err("CACHEABLE BLOCK"));
    assert_eq!(test(&[reserved, (7, 0, u64::MAX)]), Err("BAD MEMORY MAP"));
}

#[path = "../init/src/nvme_policy.rs"]
mod nvme_policy;
#[allow(dead_code)]
#[path = "../nvme/src/guard.rs"]
mod nvme_guard;

#[test]
fn a733_first_nvme_stays_private_even_when_the_boot_word_allows_driver_writes() {
    use nvme_policy::Policy;
    use nvme_guard::{instance, mode, Mode};
    let mut w = Writer::default();
    let blob = w.begin("").text("compatible", "xunlong,orangepi-4-pro\0arm,sun60iw2p1").end().finish();
    let tree = Tree::open(&blob).unwrap();
    let check = |policy: Policy, writable: bool, lent: bool| {
        let mut args = String::new();
        policy.argument(0, &mut args).unwrap();
        assert_eq!(args, if writable { "" } else { "read-only" });
        assert_eq!(instance(&args), Some(0));
        assert_eq!(mode(&args), if writable { Mode::Writes } else { Mode::Word });
        assert_eq!(policy.may_lend("nvme"), lent);
        assert!(policy.may_lend("ramdisk#2") && policy.may_lend("sunxi_mmc"));
        args.clear();
        policy.argument(1, &mut args).unwrap();
        assert_eq!(args, "1");
        assert_eq!(mode(&args), Mode::Testing);
        assert!(!policy.may_lend("nvme#1"));
    };
    for words in [b"".as_slice(), b"mmc-write", b"NVME-WRITE", b"no-nvme-write", b"nvme-write=1",
        b"uart run dev nvme-write\0suffix", b"\xff nvme-write"] {
        check(Policy::from_tree(&tree, words), false, false);
    }
    check(Policy::from_tree(&tree, b"nvme-write"), true, false);
    check(Policy::from_tree(&tree, b"uart nvme-write run\0\0"), true, false);
    for other in [VIRT_V2, VIRT_V3, ZERO3, ZERO_PLUS2, PINEPHONE] {
        check(Policy::from_tree(&Tree::open(other).unwrap(), b""), true, true);
    }
    let child = Writer::default().begin("").text("compatible", "arm,sun60iw2p10")
        .begin("child").text("compatible", "arm,sun60iw2p1").end().end().finish();
    check(Policy::from_tree(&Tree::open(&child).unwrap(), b""), true, true);
    let broken = Writer::default().begin("").prop("compatible", b"arm,sun60iw2p1").end().finish();
    check(Policy::from_tree(&Tree::open(&broken).unwrap(), b"nvme-write"), false, false);
    check(Policy::default(), false, false);
}

#[path = "../common/a733_pcie.rs"]
mod a733_pcie;

fn pcie_tree(speed: u32, fault: &str) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", "xunlong,orangepi-4-pro\0arm,sun60iw2p1").cells("#address-cells", &[2]).cells("#size-cells", &[2])
        .begin("soc@3000000").text("compatible", "simple-bus").cells("#address-cells", &[2]).cells("#size-cells", &[2]).prop("ranges", &[]);
    if fault == "other" { w.begin("duplicate").text("compatible", "allwinner,sunxi-pcie-v300-rc").end(); }
    if fault == "parent" { w.text("status", "disabled"); }
    match fault {
        "ram" => { w.begin("memory@6500000").text("device_type", "memory").cells("reg", &[0, 0x6500000, 0, 0x1000]).end(); }
        "alias" => { w.begin("other").cells("reg", &[0, 0x8000000, 0, 0x1000, 0, 0x22101000, 0, 4]).end(); }
        "gate-alias" => { w.begin("other").cells("reg", &[0, 0x2003000, 0, 4]).end(); }
        "ecam" => { w.begin("pci").text("compatible", "pci-host-ecam-generic").end(); }
        "phandle" => { w.begin("other").cells("phandle", &[7]).end(); }
        "second-ccu" => { w.begin("ccu@2002000").end(); }
        "dbi" => { w.begin("other").cells("reg", &[0, 0x5ffffff, 0, 2]).end(); }
        "cfg-alias" => { w.begin("other").cells("reg", &[0, 0x20000000, 0, 4]).end(); }
        _ => {}
    }
    w.begin("ccu@2002000").text("compatible", "allwinner,sun60iw2-ccu").cells("reg", &[0, 0x02002000, 0, 0x2000])
        .cells("#clock-cells", &[1]).cells("#reset-cells", &[1]).cells("phandle", &[7]);
    if fault == "disabled" { w.text("status", "disabled"); }
    w.end();
    w.begin("pcie@6000000")
        .text("clock-names", "pclk_aux\0pclk_slv\0its").cells("clocks", &[7, 0xe3, if fault == "clock" { 8 } else { 7 }, 0xe4, 7, 0x32])
        .text("reset-names", "pclk_rst\0pwrup_rst\0its").cells("resets", &[7, 0x59, 7, if fault == "reset" { 0 } else { 0x5a }, 7, 0]).text("compatible", "allwinner,sunxi-pcie-v300-rc").text("device_type", "pci")
        .text("reg-names", "dbi").cells("reg", &[0, 0x0600_0000, 0, 0x0048_0000])
        .cells("#address-cells", &[3]).cells("#size-cells", &[2]).cells("num-lanes", &[1])
        .cells("max-link-speed", &[speed]).cells("bus-range", &[0, 255]).cells("busno", &[0]).cells("linux,pci-domain", &[0])
        .text("status", if fault == "status" { "disabled" } else { "okay" });
    let mut ranges = [0x800, 0, 0x2000_0000, 0, 0x2000_0000, 0, 0x0100_0000,
        0x8100_0000, 0, 0x2100_0000, 0, 0x2100_0000, 0, 0x0100_0000,
        0x8200_0000, 0, 0x2200_0000, 0, 0x2200_0000, 0, 0x0600_0000];
    match fault {
        "duplicate" => { w.cells("num-lanes", &[1]); }
        "coherent" => { w.prop("dma-coherent", &[]); }
        "cfg" => ranges[4] += 0x1000,
        "mem" => ranges[20] -= 0x1000,
        _ => {}
    }
    let n = if fault == "short" { 20 } else { 21 };
    w.cells("ranges", &ranges[..n]).end().end().end().finish()
}

#[test]
fn a733_pcie_accepts_only_the_named_board_and_windows() {
    let accepted = |b: &[u8]| a733_pcie::bind(&Tree::open(b).unwrap()).is_some();
    for speed in [1, 3] { assert!(accepted(&pcie_tree(speed, ""))); }
    for b in [VIRT_V2, VIRT_V3, PINEPHONE, ZERO3, ZERO_PLUS2] { assert!(!accepted(b)); }
    for fault in ["other", "parent", "status", "duplicate", "coherent", "cfg", "mem", "short",
        "clock", "reset", "disabled", "phandle", "second-ccu", "ecam", "ram", "alias", "gate-alias", "dbi", "cfg-alias"] {
        assert!(!accepted(&pcie_tree(1, fault)), "{fault}");
    }
    assert!(!accepted(&pcie_tree(2, "")));
}

#[derive(Default)]
struct Retained {
    reads: usize, cfg: usize, fail_at: usize, drop_at: usize, links: usize, linux: bool,
    gate: Option<(u32, u32)>, command: Option<u32>,
}
impl Retained {
    fn read(&mut self, value: u32) -> Option<u32> {
        self.reads += 1;
        assert!(self.reads <= 27);
        (self.reads != self.fail_at).then_some(value)
    }
}
impl a733_pcie::Read for Retained {
    fn ccu(&mut self, offset: u32) -> Option<u32> {
        assert_eq!(offset, [0x1380, 0x1384, 0x138c][self.reads]);
        let value = if offset == 0x138c { 3 << 16 } else { 1 << 31 };
        self.read(self.gate.filter(|(at, _)| *at == offset).map_or(value, |(_, word)| word))
    }
    fn dbi(&mut self, offset: u32) -> Option<u32> {
        let value = match offset {
            0 => 0xabcd_1f6d,
            0x18 => 0x00ff_0100,
            0x40_0e0c => { self.links += 1; if self.links == self.drop_at { 1 } else { 3 } }
            0x30_0000..=0x30_0018 => [4, 1 << 31, 0x2000_0000, 0, 0x20ff_ffff, 0x0100_0000, 0][((offset & 31) / 4) as usize],
            0x30_0200..=0x30_0218 => [0, 1 << 31, 0x2200_0000, 0, 0x27ff_ffff, 0x2200_0000, 0][((offset & 31) / 4) as usize],
            _ => panic!("DBI {offset:#x}"),
        };
        self.read(value)
    }
    fn cfg0(&mut self, offset: u32) -> Option<u32> {
        self.cfg += 1;
        self.read(match offset {
            0 => 0x5765_10ec, 4 => self.command.unwrap_or(0x106), 8 => 0x0108_0201, 0x14 => 0,
            0x10 => if self.linux { 0x2220_0004 } else { 0x2210_0004 },
            _ => panic!("CFG0 {offset:#x}"),
        })
    }
}

#[test]
fn a733_pcie_refuses_link_loss_missing_reads_and_a_different_bar() {
    let blob = pcie_tree(3, "");
    let host = a733_pcie::bind(&Tree::open(&blob).unwrap()).unwrap();
    let mut good = Retained::default();
    let nvme = host.retained(&mut good).unwrap();
    assert_eq!((good.reads, good.cfg, nvme.id, nvme.bar), (27, 5, 0x5765_10ec, 0x2210_0000));
    for fail_at in 1..=good.reads {
        let mut bus = Retained { fail_at, ..Default::default() };
        assert!(host.retained(&mut bus).is_none());
        assert_eq!(bus.reads, fail_at);
        if fail_at <= 21 { assert_eq!(bus.cfg, 0); }
    }
    for drop_at in 1..=3 {
        let mut bus = Retained { drop_at, ..Default::default() };
        assert!(host.retained(&mut bus).is_none());
        if drop_at < 3 { assert_eq!(bus.cfg, 0); }
    }
    assert!(host.retained(&mut Retained { linux: true, ..Default::default() }).is_none());
}

#[test]
fn a733_pcie_requires_both_bus_gates_and_resets_before_dbi() {
    let blob = pcie_tree(1, "");
    let host = a733_pcie::bind(&Tree::open(&blob).unwrap()).unwrap();
    for (i, offset) in [0x1380, 0x1384, 0x138c].into_iter().enumerate() {
        for value in [0, 1 << 16, 2 << 16, u32::MAX] {
            let mut bus = Retained { gate: Some((offset, value)), ..Default::default() };
            assert!(host.retained(&mut bus).is_none());
            assert_eq!((bus.reads, bus.links, bus.cfg), (i + 1, 0, 0));
        }
    }
    for command in [0, 2, 4, 7, u32::MAX] {
        assert!(host.retained(&mut Retained { command: Some(command), ..Default::default() }).is_none());
    }
}

#[test]
fn a733_pcie_disjoint_device_pages_and_normal_blocks() {
    use a733_pcie::{conflict, owns};
    assert!(!owns(0x0200_337c, 0x0200_3380));
    assert!(owns(0x0200_338c, 0x0200_3390));
    assert!(!owns(0x0200_3390, 0x0200_3394));
    assert!(!conflict(0x0200_2000, 4096, false));
    assert!(conflict(0x0200_2000, 4096, true));
    assert!(conflict(0x0648_0000, 4096, true));
    assert!(!conflict(0x0660_0000, 4096, true));
    assert!(conflict(0x27ff_ffff, 1, false));
    assert!(!conflict(0x2800_0000, 1, true));
    assert!(conflict(u64::MAX, 2, false));
    assert!(!conflict(0x4000_0000, 4 << 30, true));
}

#[derive(Default)]
struct Endpoint {
    state: u16, attempts: usize, fail: usize, active: bool, ready: bool,
    moved: bool, lost: bool, writes: Vec<u16>, ignore: bool,
    register: Option<(u32, u32)>, reads: Vec<u32>, observed: Option<(u32, u32)>,
}
impl Endpoint {
    fn step(&mut self) -> Option<()> {
        self.attempts += 1;
        (self.attempts != self.fail).then_some(())
    }
}
impl a733_pcie::Read for Endpoint {
    fn ccu(&mut self, _: u32) -> Option<u32> { panic!("unexpected CCU access") }
    fn dbi(&mut self, offset: u32) -> Option<u32> {
        self.step()?;
        assert_eq!(offset, 0x40_0e0c);
        Some(if self.lost { 0 } else { 3 })
    }
    fn cfg0(&mut self, offset: u32) -> Option<u32> {
        self.step()?;
        Some(match offset {
            0 => 0x5765_10ec,
            4 => 0xf900_0000 | self.state as u32,
            8 => 0x0108_0201,
            0x10 => if self.moved { 0x2220_0004 } else { 0x2210_0004 },
            0x14 => 0,
            _ => panic!("CFG0 {offset:#x}"),
        })
    }
}
impl a733_pcie::Endpoint for Endpoint {
    fn observed(&mut self, state: &a733_pcie::Status) { self.observed = Some((state.cc, state.csts)); }
    fn command(&mut self, word: u16) -> Option<()> {
        self.step()?;
        self.writes.push(word);
        if !self.ignore { self.state = word; }
        Some(())
    }
    fn nvme(&mut self, offset: u32) -> Option<u32> {
        self.step()?;
        assert_eq!(self.state, 0x502);
        self.reads.push(offset);
        if let Some((at, value)) = self.register { if at == offset { return Some(value); } }
        Some(match offset {
            0 => 0x0401_03ff, 8 => 0x10400, 0x14 => self.active as u32, 0x1c => self.ready as u32,
            _ => panic!("BAR {offset:#x}"),
        })
    }
}

#[test]
fn a733_pcie_reads_the_parked_firmware_status_before_refusing_a_live_controller() {
    let blob = pcie_tree(1, "");
    let host = a733_pcie::bind(&Tree::open(&blob).unwrap()).unwrap();
    let device = host.retained(&mut Retained::default()).unwrap();
    let new = || Endpoint { state: device.command, ..Default::default() };
    for ready in [true, false] {
        let mut active = Endpoint { register: Some((0x14, 0x460001)), ready, ..new() };
        assert!(device.park(&mut active).is_none());
        assert_eq!(active.observed, Some((0x460001, ready as u32)));
        assert_eq!(active.reads, [8, 0, 0x14, 0x1c]);
        assert_eq!(active.writes, [0x502]);
        assert!(a733_pcie::transition(&mut active, 0x506).is_none());
        assert_eq!(active.writes, [0x502]);
    }
    for (at, value) in [(8, 0), (8, u32::MAX), (0, 0), (0, u32::MAX), (0x14, u32::MAX), (0x1c, u32::MAX)] {
        let mut broken = Endpoint { register: Some((at, value)), ..new() };
        assert!(device.park(&mut broken).is_none());
        assert_eq!(broken.observed, None);
        assert_eq!(broken.reads.last(), Some(&at));
    }
    for register in [(0x1c, 2), (0x1c, 4), (0x1c, 0xc), (0x1c, 0x14), (0x14, 1 << 14), (0x14, 2 << 14)] {
        let mut busy = Endpoint { register: Some(register), ..new() };
        assert!(device.park(&mut busy).is_none(), "{register:x?}");
        assert!(busy.observed.is_some());
        assert_eq!(busy.writes, [0x502]);
    }
    // Condition 4 (KRN, 2026-12-16): a shutdown completed before the handover (SHST 2) and NSSRO or PP set are idle.
    for csts in [8, 0x10, 0x18, 0x20] {
        let mut stopped = Endpoint { register: Some((0x1c, csts)), ..new() };
        assert!(device.park(&mut stopped).is_some(), "CSTS {csts:#x}");
    }
}

// The firmware's admin queues read through the parked BAR, and where they lie (condition 1).
struct Queues([u32; 4]);
impl a733_pcie::Read for Queues {
    fn ccu(&mut self, _: u32) -> Option<u32> { panic!("CCU") }
    fn dbi(&mut self, _: u32) -> Option<u32> { panic!("DBI") }
    fn cfg0(&mut self, _: u32) -> Option<u32> { panic!("CFG0") }
}
impl a733_pcie::Endpoint for Queues {
    fn command(&mut self, _: u16) -> Option<()> { panic!("command") }
    fn nvme(&mut self, offset: u32) -> Option<u32> { Some(self.0[((offset - 0x28) / 4) as usize]) }
    fn observed(&mut self, _: &a733_pcie::Status) {}
}

#[test]
fn a733_pcie_keeps_the_grant_only_while_the_firmwares_queues_are_in_its_boot_services_memory() {
    use a733_pcie::{admin_queues, queues_kept};
    assert_eq!(admin_queues(&mut Queues([0xbd40_0000, 1, 0xbd40_1000, 0])), Some((0x1_bd40_0000, 0xbd40_1000)));
    assert_eq!(admin_queues(&mut Queues([u32::MAX, 0, 0, 0])), None, "an unreadable queue register refuses");
    // Boot-services data (4) below 0xc000_0000, conventional (7) above it, nothing past 0x2_0000_0000.
    let kind = |at: u64| (at < 0x2_0000_0000).then_some(if at < 0xc000_0000 { 4 } else { 7 });
    assert!(queues_kept(0xbd40_0000, 0xbd40_1000, kind));
    assert!(queues_kept(0, 0, kind), "never set up: no firmware queue");
    assert!(!queues_kept(0xbd40_0000, 0xc000_1000, kind), "a completion queue in conventional memory");
    assert!(!queues_kept(0x3_0000_0000, 0xbd40_1000, kind), "outside the map");
}

#[test]
fn a733_pcie_board_is_the_orange_pi_4_pros_root_alone_and_a_quiet_host_gives_memory_back() {
    use a733_pcie::{board, quiet};
    let blob = pcie_tree(1, "");
    assert!(board(&Tree::open(&blob).unwrap()));
    let other = blob.windows(22).position(|w| w == b"xunlong,orangepi-4-pro").map(|at| {
        let mut b = blob.clone(); b[at..at + 22].copy_from_slice(b"xunlong,orangepi-4-prx"); b }).unwrap();
    assert!(!board(&Tree::open(&other).unwrap()), "another sun60iw2p1 board");
    // quiet: an unclocked gate, a held reset or a link down is quiet; a fault is no answer; a live link is not quiet.
    assert_eq!(quiet(&mut Retained::default()), Some(false));
    for (offset, value) in [(0x1380, 0), (0x1384, 0), (0x138c, 1 << 16)] {
        let mut bus = Retained { gate: Some((offset, value)), ..Default::default() };
        assert_eq!(quiet(&mut bus), Some(true), "{offset:#x}");
        assert_eq!(bus.links, 0, "no DBI read behind a closed gate");
    }
    assert_eq!(quiet(&mut Retained { drop_at: 1, ..Default::default() }), Some(true));
    assert_eq!(quiet(&mut Retained { fail_at: 4, ..Default::default() }), None);
}

#[test]
fn a733_pcie_owns_only_command_and_refuses_active_firmware_queues() {
    use a733_pcie::{cfg_offset, transition};
    let blob = pcie_tree(1, "");
    let host = a733_pcie::bind(&Tree::open(&blob).unwrap()).unwrap();
    let device = host.retained(&mut Retained::default()).unwrap();
    for (bus, slot, function) in [(0, 0, 0), (1, 0, 1), (1, 1, 0), (2, 0, 0)] {
        assert_eq!(cfg_offset(bus, slot, function, 4), None);
    }
    assert_eq!(cfg_offset(1, 0, 0, 255), Some(252));
    let new = || Endpoint { state: device.command, ..Default::default() };
    let mut io = new();
    device.park(&mut io).unwrap();
    assert_eq!(io.writes, [0x502]);
    for fail in 1..=io.attempts {
        let mut broken = Endpoint { fail, ..new() };
        assert!(device.park(&mut broken).is_none());
        assert_eq!(broken.attempts, fail);
    }
    for mut bad in [Endpoint { ignore: true, ..new() }, Endpoint { active: true, ..new() },
                    Endpoint { ready: true, ..new() }, Endpoint { lost: true, ..new() }] {
        assert!(device.park(&mut bad).is_none());
        assert_eq!(bad.writes, [0x502]);
    }
    for word in [0x506, 0x500, 0x506] { transition(&mut io, word).unwrap(); }
    assert_eq!(io.writes, [0x502, 0x506, 0x500, 0x502, 0x506]);
    for word in [0x106, 0x504, 0x507, 0x10506, 0x406] {
        let mut bad = Endpoint { state: 0x502, ..new() };
        assert!(transition(&mut bad, word).is_none());
        assert!(bad.writes.is_empty());
    }
    for mut bad in [Endpoint { moved: true, ..new() }, Endpoint { active: true, ..new() },
                    Endpoint { ready: true, ..new() }, Endpoint { lost: true, ..new() }] {
        bad.state = 0x502;
        assert!(transition(&mut bad, 0x506).is_none());
        assert!(bad.writes.is_empty());
    }
    let mut enable = Endpoint { state: 0x500, ..new() };
    transition(&mut enable, 0x506).unwrap();
    for fail in 1..=enable.attempts {
        let mut broken = Endpoint { fail, state: 0x500, ..new() };
        assert!(transition(&mut broken, 0x506).is_none());
        assert_eq!(broken.attempts, fail);
        assert_eq!(broken.state & 4, 0);
    }
}
