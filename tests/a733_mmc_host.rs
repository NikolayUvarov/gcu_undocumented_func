//! A733 SD binding stays separate from SDIO and refuses unknown firmware state.
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/a733_mmc.rs"] mod mmc;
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

fn blob(board: &str, sd: u64, status: &str, ccu: u64, pins: u64, bus_status: &str) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible",board).cells("#address-cells",&[2]).cells("#size-cells",&[2]).cells("interrupt-parent",&[1]);
    w.begin("gic").text("compatible","arm,gic-v3").prop("interrupt-controller",&[]).cells("#interrupt-cells",&[3]).cells("phandle",&[1])
        .cells("reg",&[0,0x03400000,0,0x10000,0,0x03460000,0,0x100000]).end();
    w.begin("soc").text("status",bus_status).cells("#address-cells",&[2]).cells("#size-cells",&[2]).prop("ranges",&[]);
    for (name,compatible,base,size,enabled) in [
        ("radio",mmc::COMPATIBLE,0x04021000,0x1000,"okay"),
        ("emmc","allwinner,sunxi-mmc-v4p6x",0x04022000,0x1000,"okay"),
        ("sd",mmc::COMPATIBLE,sd,0x1000,status),
        ("ccu","allwinner,sun60iw2-ccu",ccu,0x2000,"okay"),
        ("pins","allwinner,sun60iw2-pinctrl",pins,0x600,"okay")
    ] { w.begin(name).text("compatible",compatible).text("status",enabled)
        .cells("reg",&[0,base as u32,0,size]);
        if name == "pins" { let irqs:Vec<u32>=(0..10).flat_map(|i|[0,69+2*i,4]).collect(); w.cells("interrupts",&irqs); }
        w.end(); }
    w.end().end();w.finish()
}
fn find(bytes: &[u8]) -> Option<mmc::Binding> {
    let tree=fdt::Tree::open(bytes).unwrap();let mut records=nodes::Nodes::new();
    fdt::devices(&tree,|d| {records.add(d.compatible,if d.more {abi::NODE_MORE} else {0},&d.regs[..d.reg_count],&d.lines[..d.line_count]);});
    mmc::find(&tree,records.as_bytes())
}
#[test]
fn only_the_exact_enabled_sd_tuple_is_bound_even_with_radio_first() {
    let good=blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02000000,"okay");
    assert_eq!(find(&good),Some(mmc::Binding {sd:2,ccu:3,pins:4}));
    for bytes in [blob("other,board",0x04020000,"okay",0x02002000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04021000,"okay",0x02002000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"disabled",0x02002000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"okay",0x02003000,0x02000000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02001000,"okay"),
        blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02000000,"disabled")]
        {assert_eq!(find(&bytes),None);}
}
#[test]
fn clock_gate_pins_and_supply_are_all_required() {
    let good=[0x80000000,0x10001,0x222222,0x1555,1];
    let check=|v:[u32;5]|mmc::retained(v[0],v[1],v[2],v[3],v[4]);
    assert_eq!(check(good),Ok(()));
    for i in 0..5 {let mut v=good;v[i]=0;assert!(check(v).is_err(),"field {i}");}
    for clock in [0x81000000,0x80000001,0x80010000,u32::MAX] {let mut v=good;v[0]=clock;assert!(check(v).is_err());}
    let mut v=good;v[1]=0x10000;assert!(check(v).is_err());
    v=good;v[4]=2;assert!(check(v).is_err());
}

#[test]
fn pin_irq_truncation_is_qualified_but_unknown_resources_are_refused() {
    let good=blob("arm,sun60iw2p1",0x04020000,"okay",0x02002000,0x02000000,"okay");
    let tree=fdt::Tree::open(&good).unwrap();let mut summary=None;
    fdt::devices(&tree,|d|if d.compatible==b"allwinner,sun60iw2-pinctrl" {summary=Some((d.more,d.reg_count,d.line_count));});
    assert_eq!(summary,Some((true,1,8)));assert!(find(&good).is_some());
    let irq=[0u32,87,4].into_iter().flat_map(u32::to_be_bytes).collect::<Vec<_>>();
    let at=good.windows(irq.len()).position(|w|w==irq).unwrap();
    let mut bad=good.clone();bad[at+7]=89;assert!(find(&bad).is_none());
    let mut records=nodes::Nodes::new();
    fdt::devices(&tree,|d| {records.add(d.compatible,abi::NODE_MORE,&d.regs[..d.reg_count],&d.lines[..d.line_count]);});
    assert_eq!(mmc::find(&tree,records.as_bytes()),None);
}
