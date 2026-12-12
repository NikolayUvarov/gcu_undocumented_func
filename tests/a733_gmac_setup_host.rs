//! The A733 MAC is granted only on the complete qualified platform tuple.
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/a733_mmc.rs"] mod a733_mmc;
#[path = "../common/a733_gmac.rs"] mod gmac;
#[path = "../common/dwc3_platform.rs"] mod dwc3_platform;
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

fn blob(root: &str, compat: &str, syscfg: u32, mode: &str, address: Option<&[u8]>) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible",root).cells("#address-cells",&[2]).cells("#size-cells",&[2]).cells("interrupt-parent",&[1]);
    w.begin("gic").text("compatible","arm,gic-v3").prop("interrupt-controller",&[]).cells("#interrupt-cells",&[3]).cells("phandle",&[1])
        .cells("reg",&[0,0x03400000,0,0x10000,0,0x03460000,0,0x100000]).end();
    w.begin("soc").cells("#address-cells",&[2]).cells("#size-cells",&[2]).prop("ranges",&[]);
    w.begin("ccu").text("compatible","allwinner,sun60iw2-ccu").cells("reg",&[0,0x02002000,0,0x2000]).end();
    w.begin("pins").text("compatible","allwinner,sun60iw2-pinctrl").cells("reg",&[0,0x02000000,0,0x600]);
    let irqs:Vec<u32>=(0..10).flat_map(|i|[0,69+2*i,4]).collect();w.cells("interrupts",&irqs).end();
    w.begin("ethernet").text("compatible",compat).cells("reg",&[0,0x04500000,0,0x8000,0,syscfg,0,0x1000])
        .cells("interrupts",&[0,172,4,0,178,4,0,173,4,0,174,4]).text("phy-mode",mode)
        .cells("phy-handle",&[3]).cells("tx-delay",&[12]).cells("rx-delay",&[10])
        .prop("aw,rgmii-clk-ext",&[]).prop("aw,soc-phy-clk-en",&[]);
    if let Some(a)=address {w.prop("local-mac-address",a);}
    w.begin("mdio").cells("#address-cells",&[1]).cells("#size-cells",&[0]);
    w.begin("phy").text("compatible","ethernet-phy-ieee802.3-c22").cells("reg",&[1]).cells("phandle",&[3]);
    w.end().end().end().end().end();w.finish()
}
fn find(bytes:&[u8])->Result<Option<gmac::Binding>,&'static str>{
    let tree=fdt::Tree::open(bytes).unwrap();let mut records=nodes::Nodes::new();
    fdt::devices(&tree,|d|{records.add(d.compatible,if d.more{abi::NODE_MORE}else{0},&d.regs[..d.reg_count],&d.lines[..d.line_count]);});
    gmac::find(&tree,records.as_bytes())
}
const ROOT:&str="arm,sun60iw2p1";
const COMPAT:&str="allwinner,sunxi-gmac-210\0snps,dwmac-5.20";
#[test]
fn complete_tuple_and_unique_unicast_address_are_required(){
    let mac=[2,7,6,5,4,3];
    let good=blob(ROOT,COMPAT,0x04508000,"rgmii",Some(&mac));
    assert_eq!(find(&good),Ok(Some(gmac::Binding{mac:2,ccu:0,pins:1,address:Some(mac)})));
    assert!(find(&blob(ROOT,COMPAT,0x04508000,"rgmii",None)).unwrap().unwrap().address.is_none());
    assert_eq!(find(&blob("other,board",COMPAT,0x04508000,"rgmii",None)),Ok(None));
    for bytes in [blob(ROOT,"allwinner,sunxi-gmac-210\0other,mac",0x04508000,"rgmii",None),
        blob(ROOT,COMPAT,0x04509000,"rgmii",None),blob(ROOT,COMPAT,0x04508000,"rmii",None),
        blob(ROOT,COMPAT,0x04508000,"rgmii",Some(&[0;6])),blob(ROOT,COMPAT,0x04508000,"rgmii",Some(&[3;6])),
        blob(ROOT,COMPAT,0x04508000,"rgmii",Some(&[2;5]))] {assert!(find(&bytes).is_err());}
    for (from,to,size) in [(0x02002000u32,0x02003000u32,0x2000u32),(0x02000000,0x02001000,0x600),(0x04500000,0x04510000,0x8000)]{
        let mut bytes=good.clone();let reg:Vec<u8>=[0,from,0,size].into_iter().flat_map(u32::to_be_bytes).collect();
        let at=bytes.windows(reg.len()).position(|v|v==reg).unwrap()+4;
        bytes[at..at+4].copy_from_slice(&to.to_be_bytes());assert!(find(&bytes).is_err(),"changed range {from:x}");
    }
}
#[test]
fn start_preserves_other_gates_and_stop_asserts_both_resets(){
    assert_eq!((gmac::STOP.offset,gmac::STOP.mask,gmac::STOP.value),(0x141c,0x30000,0));
    let before=0xa5030001u32;let after=before&!gmac::STOP.mask|gmac::STOP.value;
    assert_eq!(after,0xa5000001);
    let mbus=gmac::START.iter().find(|w|w.offset==0x5e4).unwrap();
    assert_eq!((0x5&!mbus.mask)|(mbus.value&mbus.mask),0x40b07);
    assert_eq!(mbus.verify,0x800);
    let pin_writes:Vec<_>=gmac::START.iter().filter(|w|w.block==gmac::Block::Pins).map(|w|(w.offset,w.mask,w.value)).collect();
    assert_eq!(pin_writes,[(0x400,!0,0x55555555),(0x404,!0,0x55555555),(0x420,0x33333333,0x11111111),(0x424,0x33333333,0x11111111),(0x430,!0,0x55555555)]);
    assert_eq!(gmac::START.last().map(|w|(w.offset,w.mask,w.value)),Some((0x141c,0x30001,0x30001)));
    assert_eq!(gmac::SYSCFG,[(0,0x3ffff,0x11145),(0x80,0xf8,0)]);
}

#[test]
fn restart_uses_only_the_retained_mac_and_bounds_a_stuck_reset(){
    struct Registers{version:u32,reset:u32,stuck:bool,waits:usize,writes:Vec<(usize,u32)>}
    impl dwc3_platform::Registers for Registers{
        fn read(&mut self,at:usize)->Option<u32>{match at{0x110=>Some(self.version),0x120=>Some(0x01024146),0x1000=>Some(self.reset),_=>None}}
        fn write(&mut self,at:usize,value:u32)->bool{self.writes.push((at,value));if at==0x1000{self.reset=if self.stuck{1}else{0};}true}
        fn wait(&mut self){self.waits+=1;}
    }
    let mut r=Registers{version:0x2053,reset:0,stuck:false,waits:0,writes:vec![]};
    assert!(gmac::halt(&mut r));assert_eq!(r.waits,0);
    assert_eq!(r.writes,[(0x1134,0),(0xb4,0),(0x1104,0),(0x1108,0),(0,0),(0x1000,1)]);
    r.stuck=true;r.writes.clear();assert!(!gmac::halt(&mut r));assert_eq!(r.waits,100);
    r.version=0xffffffff;r.writes.clear();assert!(!gmac::halt(&mut r));assert!(r.writes.is_empty());
}

#[test]
fn each_failed_bootstrap_step_reasserts_reset_before_returning() {
    use gmac::{setup, START, STOP};
    for failure in 0..=START.len() + 2 {
        let mut writes = Vec::new();
        let mut settles = 0;
        let mut page = false;
        let result = setup(|w| {
            writes.push(w);
            if failure <= START.len() && writes.len() - 1 == failure { Err("write") } else { Ok(()) }
        }, || settles += 1, || {
            page = true;
            if failure == START.len() + 1 { Err("page") } else { Ok(()) }
        });
        assert_eq!(writes[0], STOP);
        assert_eq!(page, failure > START.len());
        let count = failure.min(START.len());
        assert_eq!(&writes[1..1 + count], &START[..count]);
        if failure == 0 {
            assert_eq!((result, writes.len(), settles), (Err("write"), 1, 0));
        } else if failure <= START.len() + 1 {
            assert_eq!(result, Err(if page { "page" } else { "write" }));
            assert_eq!(&writes[1 + count..], &[STOP]);
            assert_eq!(settles, if page { 3 } else { 2 });
        } else {
            assert_eq!((result, writes.len(), settles), (Ok(()), START.len() + 1, 2));
        }
    }
}

#[test]
fn a_failed_rollback_is_reported() {
    let mut calls = 0;
    let r = gmac::setup(|w| {
        calls += 1;
        if calls == 1 { Ok(()) } else if w == gmac::STOP { Err("reset") } else { Err("start") }
    }, || {}, || panic!("syscfg after failed start"));
    assert_eq!(r, Err("reset"));
    assert_eq!(calls, 3);
}
