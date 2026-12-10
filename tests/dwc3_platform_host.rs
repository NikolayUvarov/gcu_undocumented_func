//! A733 USB binding and retained DMA stop tests (205-KRN-0343).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/dwc3_platform.rs"] mod usb;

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


fn tree(parent: &str, parent_status: &str, status: &str, mode: &str, base: u64, bytes: u64) -> Vec<u8> {
    tree_with_speed(parent, parent_status, status, mode, base, bytes, None)
}
fn tree_with_speed(parent: &str, parent_status: &str, status: &str, mode: &str, base: u64, bytes: u64, speed: Option<&str>) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").cells("#address-cells", &[2]).cells("#size-cells", &[2]);
    w.begin("usb-wrapper").text("compatible", parent).text("status", parent_status)
        .cells("#address-cells", &[2]).cells("#size-cells", &[2]).prop("ranges", &[]);
    w.begin("usb@6a00000").text("compatible", "snps,dwc3").text("status", status).text("dr_mode", mode)
        .cells("reg", &[(base >> 32) as u32, base as u32, (bytes >> 32) as u32, bytes as u32]);
    if let Some(speed) = speed { w.text("maximum-speed", speed); }
    w.end();
    w.end().end(); w.finish()
}
fn table(blob: &[u8]) -> nodes::Nodes {
    let mut t = nodes::Nodes::new();
    fdt::devices(&fdt::Tree::open(blob).unwrap(), |d| { t.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    t
}
fn discover(blob: &[u8]) -> Option<usb::Host> { usb::find(&fdt::Tree::open(blob).unwrap(), table(blob).as_bytes()) }
#[test]
fn binds_only_the_named_enabled_host_wrapper_and_full_range() {
    let good = tree("allwinner,sunxi-plat-dwc3", "okay", "okay", "host", 0x06a00000, 0x100000);
    assert_eq!(discover(&good), Some(usb::Host { index: 0, base: 0x06a00000, bytes: 0x100000, maximum_speed: None }));
    for (parent, ps, status, mode) in [
        ("other,dwc3", "okay", "okay", "host"),
        ("allwinner,sunxi-plat-dwc3", "disabled", "okay", "host"),
        ("allwinner,sunxi-plat-dwc3", "okay", "disabled", "host"),
        ("allwinner,sunxi-plat-dwc3", "okay", "okay", "peripheral"),
        ("allwinner,sunxi-plat-dwc3", "okay", "okay", "otg"),
    ] { assert_eq!(discover(&tree(parent, ps, status, mode, 0x06a00000, 0x100000)), None); }
    let mut changed = nodes::Nodes::new();
    changed.add(b"snps,dwc3", 0, &[(0x06a00000, 0x20000)], &[]);
    assert_eq!(usb::find(&fdt::Tree::open(&good).unwrap(), changed.as_bytes()), None);
}
#[test]
fn carries_the_nodes_speed_without_inventing_a_usb2_limit() {
    for speed in [None, Some("full-speed"), Some("high-speed"), Some("super-speed"), Some("super-speed-plus"), Some("unknown")] {
        let blob = tree_with_speed("allwinner,sunxi-plat-dwc3", "okay", "okay", "host", 0x06a00000, 0x100000, speed);
        let expected = speed.filter(|s| *s != "unknown");
        assert_eq!(discover(&blob).unwrap().maximum_speed, expected);
    }
}
#[test]
fn refuses_short_unaligned_overflowed_and_excessive_ranges() {
    for (base, bytes) in [(0, 0x100000), (0x06a00001, 0x100000), (0x06a00000, 0xC000),
        (0x06a00000, 0xD001), (0x06a00000, 0x200000), (u64::MAX & !0xFFF, 0x100000)] {
        assert_eq!(discover(&tree("allwinner,sunxi-plat-dwc3", "okay", "okay", "host", base, bytes)), None);
    }
}
#[derive(Default)]
struct Model { words: std::collections::BTreeMap<usize, u32>, writes: Vec<(usize,u32)>, waits: usize, halts_after: Option<usize> }
impl Model {
    fn host() -> Self {
        Self { words: [(usb::GSNPSID, 0x3331310a), (usb::GCTL, 0x30c11004), (0, 0x01100040), (0x40, 0x800d), (0x44, 0)].into(), halts_after: Some(2), ..Default::default() }
    }
}
impl usb::Registers for Model {
    fn read(&mut self, at: usize) -> Option<u32> {
        if at == 0x44 && self.halts_after.is_some_and(|n| self.waits >= n) { return Some(1); }
        self.words.get(&at).copied()
    }
    fn write(&mut self, at: usize, value: u32) -> bool { self.writes.push((at,value)); self.words.insert(at,value); true }
    fn wait(&mut self) { self.waits += 1; }
}
#[test]
fn halt_disables_running_and_interrupts_before_dma_can_be_cleared() {
    let mut m = Model::host();
    assert!(usb::halt(&mut m));
    assert_eq!(m.writes, [(0x40,0x8000)]);
    assert_eq!(m.waits,2);
}
#[test]
fn halt_timeout_and_inaccessible_controller_do_not_authorize_dma_reuse() {
    let mut m = Model::host(); m.halts_after = None;
    assert!(!usb::halt(&mut m)); assert_eq!(m.waits,20);
    for (at,value) in [(usb::GSNPSID,0), (usb::GSNPSID,u32::MAX), (usb::GCTL,0x2000), (0,0), (0,0x41)] {
        let mut m = Model::host(); m.words.insert(at,value);
        assert!(!usb::halt(&mut m)); assert!(m.writes.is_empty());
    }
    let mut m = Model::host(); m.words.insert(0x44,u32::MAX); m.halts_after = None;
    assert!(!usb::halt(&mut m)); assert_eq!(m.waits,0);
    let mut m = Model::host(); m.words.insert(0x44,1 | 1 << 11); m.halts_after = None;
    assert!(!usb::halt(&mut m)); assert_eq!(m.waits,20);
}
#[test]
fn dma_address_width_applies_to_the_entire_allocation() {
    assert!(usb::dma_fits(0xFFFF0000,0x10000,false));
    assert!(!usb::dma_fits(0xFFFF0000,0x20000,false));
    assert!(usb::dma_fits(0x100000000,0x80000,true));
    assert!(!usb::dma_fits(usize::MAX-8,16,true));
    assert!(!usb::dma_fits(0,0x80000,true));
}
