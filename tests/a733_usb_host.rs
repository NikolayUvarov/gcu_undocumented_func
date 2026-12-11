//! A733 USB2 binding and stopping both DMA engines (205-KRN-0343).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/dwc3_platform.rs"] mod dwc3_platform;
#[path = "../common/a733_usb.rs"] mod usb;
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

fn fixture(board: &str, status: &str, base: u64, extra: bool) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", board).cells("#address-cells", &[2]).cells("#size-cells", &[2]);
    for (name, at) in [("allwinner,sunxi-ehci1", base), ("allwinner,sunxi-ohci1", base+0x400)] {
        w.begin(name).text("compatible", name).text("status", status)
            .cells("reg", &[(at>>32) as u32,at as u32,0,0xFFF,0,0,0,0x100,0,0x04100000,0,0x1000]).end();
    }
    if extra { w.begin("unrelated").text("compatible", "other,device").cells("reg", &[0,base as u32+0x800,0,0x100]).end(); }
    w.end(); w.finish()
}
fn discover(blob: &[u8]) -> [Option<usize>;2] {
    let tree=fdt::Tree::open(blob).unwrap(); let mut table=nodes::Nodes::new();
    fdt::devices(&tree, |d| { table.add(d.compatible, if d.more {abi::NODE_MORE} else {0}, &d.regs[..d.reg_count], &[]); });
    usb::find(&tree,table.as_bytes())
}
#[test]
fn exact_a733_pair_is_found_and_unrelated_pages_are_not_lent() {
    assert_eq!(discover(&fixture("arm,sun60iw2p1","okay",0x04200000,false)), [None,Some(0)]);
    for b in [fixture("other,board","okay",0x04200000,false),fixture("arm,sun60iw2p1","disabled",0x04200000,false),
        fixture("arm,sun60iw2p1","okay",0x04300000,false),fixture("arm,sun60iw2p1","okay",0x04200000,true)] {
        assert_eq!(discover(&b), [None,None]);
    }
}
#[test]
fn truncated_ranges_and_missing_companion_refuse_binding() {
    let blob=fixture("arm,sun60iw2p1","okay",0x04200000,false);let tree=fdt::Tree::open(&blob).unwrap();
    for (flags,bytes,companion) in [(abi::NODE_MORE,0xFFF,true),(0,0x400,true),(0,0xFFF,false)] {
        let mut t=nodes::Nodes::new();
        t.add(b"allwinner,sunxi-ehci1",flags,&[(0x04200000,bytes),(0,0x100),(0x04100000,0x1000)],&[]);
        if companion {t.add(b"allwinner,sunxi-ohci1",0,&[(0x04200400,0xFFF),(0,0x100),(0x04100000,0x1000)],&[]);}
        assert_eq!(usb::find(&tree,t.as_bytes()),[None,None]);
    }
}
struct Model { words: std::collections::BTreeMap<usize,u32>, writes:Vec<(usize,u32)>, waits:usize, ehci:bool, ohci:bool }
impl Model {fn new()->Self {Self {words:[(0,0x01000010),(0x10,0x10071),(0x14,0xC000),(0x400,0x10),(0x404,0xBC),(0x408,1)].into(),writes:Vec::new(),waits:0,ehci:true,ohci:true}}}
impl dwc3_platform::Registers for Model {
    fn read(&mut self, at:usize)->Option<u32> {
        if at==0x14 && self.ehci && self.waits>=2 {return Some(if self.words[&0x10] & 1 != 0 { 0 } else { 0x1000 });}
        if at==0x408 && self.ohci && self.waits>=4 {self.words.insert(0x404,0xC0);return Some(0);}
        self.words.get(&at).copied()
    }
    fn write(&mut self,at:usize,value:u32)->bool {self.words.insert(at,value);self.writes.push((at,value));true}
    fn wait(&mut self) {self.waits+=1;}
}
#[test]
fn halts_ehci_schedules_and_resets_ohci_before_dma_reuse() {
    let mut m=Model::new();assert!(usb::halt(&mut m));
    assert_eq!(m.writes,[(0x18,0),(0x10,0x10001),(0x10,0x10000),(0x414,u32::MAX),(0x404,0),(0x408,1)]);
    assert_eq!(m.waits,4);
}
#[test]
fn either_dma_timeout_or_unreadable_register_refuses_reuse() {
    let mut m=Model::new();m.ehci=false;assert!(!usb::halt(&mut m));assert_eq!(m.waits,20);assert_eq!(m.writes.len(),2);
    let mut m=Model::new();m.ehci=false;m.words.insert(0x14,0);assert!(!usb::halt(&mut m));assert_eq!(m.waits,20);assert_eq!(m.writes.len(),3);
    let mut m=Model::new();m.ohci=false;assert!(!usb::halt(&mut m));assert_eq!(m.waits,22);
    for at in [0,0x10,0x400] {let mut m=Model::new();m.words.insert(at,u32::MAX);assert!(!usb::halt(&mut m));assert!(m.writes.is_empty());}
    let mut m=Model::new();m.ehci=false;m.words.insert(0x14,u32::MAX);assert!(!usb::halt(&mut m));assert_eq!(m.waits,0);
}

#[test]
fn a_halted_controller_with_latched_schedule_status_is_stopped() {
    let mut m=Model::new();m.ehci=false;m.words.insert(0x10,0x10000);m.words.insert(0x14,0xD000);
    assert!(usb::halt(&mut m));
    assert!(!m.writes.iter().any(|&(at,v)| at==0x10 && v & 1 != 0));
}
