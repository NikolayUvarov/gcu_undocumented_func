//! The POCO C40's nodes init may lend: the microSD host, the DWC2, the PMIC arbiter; the eMMC host refused (100005-MOB-0029).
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

fn reg(w: &mut Writer, base: u64, size: u64) { w.cells("reg", &[(base >> 32) as u32, base as u32, (size >> 32) as u32, size as u32]); }

// The tree as our U-Boot passes it, with `emmc` a node at the eMMC host's address and `sd` the microSD host's range.
fn fixture(board: &str, sd: (u64, u64), emmc: bool) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", board).cells("#address-cells", &[2]).cells("#size-cells", &[2]);
    w.begin("mmc@34456000").text("compatible", "jlq,sdhci-jlq"); reg(&mut w, sd.0, sd.1); w.end();
    w.begin("usb@30740000").text("compatible", "jlq,dwc2-usb"); reg(&mut w, 0x30740000, 0x40000); w.end();
    w.begin("spmi@21c40000").text("compatible", "qcom,spmi-pmic-arb"); reg(&mut w, 0x21c40000, 0x1100); w.end();
    if emmc { w.begin("mmc@34458000").text("compatible", "jlq,sdhci-jlq"); reg(&mut w, 0x34458000, 0x1000); w.end(); }
    w.end(); w.finish()
}

fn discover(blob: &[u8]) -> jr510::Nodes {
    let tree = fdt::Tree::open(blob).unwrap();
    let mut table = nodes::Nodes::new();
    fdt::devices(&tree, |d| { table.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &[]); });
    jr510::find(&tree, table.as_bytes())
}

#[test]
fn the_phones_nodes_are_found() {
    let n = discover(&fixture("xiaomi,frost\0jlq,jr510", (0x34456000, 0x1000), false));
    assert_eq!(n, jr510::Nodes { sd_host: Some(0), dwc2: Some(1), spmi: Some(2), emmc_refused: false });
}

#[test]
fn the_emmc_host_is_never_lent() {
    let n = discover(&fixture("xiaomi,frost", (0x34456000, 0x1000), true));
    assert_eq!(n.sd_host, Some(0));
    assert!(n.emmc_refused);
    // A tree that puts the "microSD host" over the eMMC host's page lends no SD host at all.
    let n = discover(&fixture("xiaomi,frost", (0x34458000, 0x1000), false));
    assert_eq!(n.sd_host, None);
    assert!(n.emmc_refused);
    let n = discover(&fixture("xiaomi,frost", (0x34456000, 0x3000), false));
    assert_eq!(n.sd_host, None);
    assert!(n.emmc_refused);
}

#[test]
fn another_board_or_range_is_not_taken() {
    assert_eq!(discover(&fixture("other,board", (0x34456000, 0x1000), false)), jr510::Nodes::default());
    assert_eq!(discover(&fixture("jlq,jr510", (0x34456000, 0x2000), false)).sd_host, None);
}
