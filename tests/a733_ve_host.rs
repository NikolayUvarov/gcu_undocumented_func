//! The A733 video engine's tuple, init's power, reset and clock steps on a register model whose gates read 0 while their
//! domains are off, and its stop through its page (205-DRV-0186).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/a733_mmc.rs"] mod a733_mmc;
#[path = "../common/dwc3_platform.rs"] mod dwc3_platform;
#[path = "../common/a733_npu.rs"] mod a733_npu;
#[path = "../common/a733_ve.rs"] mod ve;
use a733_npu::{Block, Fault, Restore, Write, PPU_GATE};
use std::collections::HashMap;

#[derive(Default)]
struct Writer { structure: Vec<u8>, strings: Vec<u8> }
impl Writer {
    fn word(&mut self, w: u32) { self.structure.extend_from_slice(&w.to_be_bytes()); }
    fn pad(&mut self) { while self.structure.len() % 4 != 0 { self.structure.push(0); } }
    fn begin(&mut self, name: &str) -> &mut Self { self.word(1); self.structure.extend_from_slice(name.as_bytes()); self.structure.push(0); self.pad(); self }
    fn end(&mut self) -> &mut Self { self.word(2); self }
    fn prop(&mut self, name: &str, value: &[u8]) -> &mut Self {
        let offset = self.strings.len() as u32;
        self.strings.extend_from_slice(name.as_bytes()); self.strings.push(0);
        self.word(3); self.word(value.len() as u32); self.word(offset);
        self.structure.extend_from_slice(value); self.pad(); self
    }
    fn cells(&mut self, name: &str, cells: &[u32]) -> &mut Self { let v: Vec<u8> = cells.iter().flat_map(|c| c.to_be_bytes()).collect(); self.prop(name, &v) }
    fn text(&mut self, name: &str, text: &str) -> &mut Self { let mut v = text.as_bytes().to_vec(); v.push(0); self.prop(name, &v) }
    fn finish(&mut self) -> Vec<u8> {
        self.word(9);
        let (rsv_at, rsv) = (40usize, [0u8; 16]);
        let struct_at = rsv_at + rsv.len();
        let strings_at = struct_at + self.structure.len();
        let total = strings_at + self.strings.len();
        let mut blob = Vec::new();
        for w in [0xd00d_feed, total as u32, struct_at as u32, strings_at as u32, rsv_at as u32, 17, 16, 0, self.strings.len() as u32, self.structure.len() as u32] { blob.extend_from_slice(&w.to_be_bytes()); }
        blob.extend_from_slice(&rsv); blob.extend_from_slice(&self.structure); blob.extend_from_slice(&self.strings);
        blob
    }
}

// The board's shape (its running tree, 2026-12-31): the decoder with the encoder's page in its range, the PCK-600, both CCUs.
struct Tree { root: &'static str, reg: Vec<u32>, line: u32, clocks: Vec<u32>, resets: Vec<u32>, domain: [u32; 2], pck: u32, ppu: u32, names: &'static str }
impl Default for Tree {
    fn default() -> Self {
        Tree { root: "arm,sun60iw2p1", reg: vec![0, 0x01c0e000, 0, 0x3000, 0, 0x03000000, 0, 0x10], line: 49, clocks: vec![0x12, 0x21, 0x12, 0x4b, 0x12, 0x53, 0x12, 0x58, 0x12, 0x81, 0x12, 0x80],
            resets: vec![0x12, 0x19], domain: [0x13, 2], pck: 0x07060000, ppu: 0x13, names: "pll_ve\0ahb_gate\0mbus_gate\0mbus_ve\0bus_ve\0ve" }
    }
}
fn blob(t: &Tree) -> Vec<u8> {
    let mut w = Writer::default();
    w.begin("").text("compatible", t.root).cells("#address-cells", &[2]).cells("#size-cells", &[2]).cells("interrupt-parent", &[1]);
    w.begin("gic").text("compatible", "arm,gic-v3").prop("interrupt-controller", &[]).cells("#interrupt-cells", &[3]).cells("phandle", &[1])
        .cells("reg", &[0, 0x03400000, 0, 0x10000, 0, 0x03460000, 0, 0x100000]).end();
    w.begin("soc").cells("#address-cells", &[2]).cells("#size-cells", &[2]).prop("ranges", &[]);
    w.begin("ccu").text("compatible", "allwinner,sun60iw2-ccu").cells("reg", &[0, 0x02002000, 0, 0x2000]).cells("phandle", &[0x12]).end();
    w.begin("r_ccu").text("compatible", "allwinner,sun60iw2-r-ccu").cells("reg", &[0, 0x07010000, 0, 0x340]).cells("phandle", &[0x24]).end();
    w.begin("ve").text("compatible", "allwinner,sunxi-cedar-ve").cells("reg", &t.reg).cells("interrupts", &[0, t.line, 4])
        .cells("power-domains", &t.domain).text("clock-names", t.names).cells("clocks", &t.clocks).text("reset-names", "reset_ve").cells("resets", &t.resets).end();
    w.begin("ve2").text("compatible", "allwinner,sunxi-cedar-ve2").cells("reg", &[0, 0x01c10000, 0, 0x1000, 0, 0x03000000, 0, 0x10]).cells("interrupts", &[0, 48, 4]).end();
    w.end();
    w.begin("pck-600").text("compatible", "allwinner,sun60iw2-pck\0syscon\0simple-mfd").cells("reg", &[0, t.pck, 0, 0xb000]);
    w.begin("power-controller").text("compatible", "allwinner,sun60iw2-pck-600").cells("clocks", &[0x24, t.ppu]).cells("phandle", &[0x13])
        .cells("#power-domain-cells", &[1]).end().end();
    w.end();
    w.finish()
}
fn find(t: &Tree) -> Result<Option<ve::Binding>, &'static str> {
    let bytes = blob(t);
    let tree = fdt::Tree::open(&bytes).unwrap();
    let mut records = nodes::Nodes::new();
    fdt::devices(&tree, |d| { records.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    let found = ve::find(&tree, records.as_bytes());
    // The encoder shares the range's last page, so the whole range is not the decoder's to lend.
    if let Ok(Some(b)) = found { assert_eq!(records.sharers(b.ve, 0).collect::<Vec<_>>(), [b.ve + 1]); }
    found
}

#[test]
fn only_the_boards_exact_tuple_binds() {
    let found = find(&Tree::default()).unwrap().unwrap();
    assert_eq!(found, ve::Binding { ve: 2, ccu: 0, r_ccu: 1, pck: 4 });
    assert_eq!(ve::kept_by_init(&found), [4, 1]);
    assert!(ve::PAGE.0 + ve::PAGE.1 <= 0x2000, "the encoder's page is not lent");
    assert_eq!(find(&Tree { root: "other,board", ..Tree::default() }), Ok(None));
    let changed = |at: usize, v: u32| { let mut c = Tree::default().clocks; c[at] = v; c };
    for (t, why) in [
        (Tree { reg: vec![0, 0x01c0e000, 0, 0x1000, 0, 0x03000000, 0, 0x10], ..Tree::default() }, "VE RANGES OR LINE"),
        (Tree { reg: vec![0, 0x01c0e000, 0, 0x3000], ..Tree::default() }, "VE RANGES OR LINE"),
        (Tree { line: 48, ..Tree::default() }, "VE RANGES OR LINE"),
        (Tree { clocks: changed(11, 0x7f), ..Tree::default() }, "VE CLOCKS"),
        (Tree { clocks: changed(2, 0x24), ..Tree::default() }, "VE CLOCKS"),
        (Tree { names: "pll_ve\0ahb_gate\0mbus_gate\0mbus_ve\0ve\0bus_ve", ..Tree::default() }, "VE CLOCKS"),
        (Tree { resets: vec![0x12, 0x1a], ..Tree::default() }, "VE RESET"),
        (Tree { domain: [0x13, 3], ..Tree::default() }, "VE POWER DOMAIN"),
        (Tree { domain: [0x12, 2], ..Tree::default() }, "PCK-600 TUPLE"),
        (Tree { pck: 0x07070000, ..Tree::default() }, "PCK-600 TUPLE"),
        (Tree { ppu: 0x14, ..Tree::default() }, "PCK-600 TUPLE"),
    ] { assert_eq!(find(&t), Err(why)); }
}

// Registers as they are written, and as they read: a gate whose domain is off reads 0, however it was written.
const OTHERS_OFF: [(usize, u32); 3] = [(0x5c0, 0xe), (0x5e0, 1 << 12 | 1 << 11), (0x5e4, 0x302)];
struct Model { written: HashMap<(u8, usize), u32>, log: Vec<Write>, delay: usize, polls: usize, stuck: bool, fail_at: Option<usize>, dead: Option<usize> }
impl Model {
    fn new() -> Self {
        // As the board had them with the decoder off; every gate behind a domain that is off stays open in what was written.
        let written = [((Block::Ccu, 0xa0), 0xff12_6310u32), ((Block::Ccu, 0x5c0), 0xb101_03ff), ((Block::Ccu, 0x5e0), 0xf105_5803), ((Block::Ccu, 0x5e4), 0x0004_0b07),
            ((Block::Ccu, 0xa88), 0x0100_0000), ((Block::Ccu, 0xa8c), 0), ((Block::RCcu, 0x1ac), 1)].into_iter().map(|((b, o), v)| ((b as u8, o), v)).collect();
        Model { written, log: vec![], delay: 2, polls: 0, stuck: false, fail_at: None, dead: None }
    }
    fn raw(&self, block: Block, offset: usize) -> u32 { self.written.get(&(block as u8, offset)).copied().unwrap_or(0) }
    fn reads(&self, block: Block, offset: usize) -> u32 {
        let on = self.raw(Block::Pck, ve::PWSR) & 0xf == 8 && self.raw(Block::Ccu, 0xa8c) >> 18 & 1 == 1;
        let own = ve::GATES.iter().find(|g| g.offset == offset && block == Block::Ccu && (!on || self.dead == Some(offset))).map_or(0, |g| g.bit);
        let others = OTHERS_OFF.iter().find(|o| o.0 == offset && block == Block::Ccu).map_or(0, |o| o.1);
        self.raw(block, offset) & !own & !others
    }
    fn io(&mut self, s: Write) -> Result<u32, &'static str> {
        if self.fail_at == Some(self.log.len()) { self.log.push(s); return Err("io"); }
        self.log.push(s);
        if s.block == Block::Pck && s.offset == ve::PWSR {
            self.polls += 1;
            let policy = self.raw(Block::Pck, ve::PWPR) & 0xf;
            if !self.stuck && self.polls > self.delay && self.raw(Block::RCcu, 0x1ac) & 1 == 1 { self.written.insert((Block::Pck as u8, ve::PWSR), policy); }
        }
        // The kernel's masked write: what is read, the mask's bits changed, written whole.
        if s.mask != 0 { let next = self.reads(s.block, s.offset) & !s.mask | s.value & s.mask; self.written.insert((s.block as u8, s.offset), next); }
        Ok(self.reads(s.block, s.offset))
    }
    fn writes(&self) -> Vec<Write> { self.log.iter().copied().filter(|s| s.mask != 0).collect() }
    // Every other domain's gate is still open in what was written, for when the domain comes on.
    fn others_open(&self) -> bool { OTHERS_OFF.iter().all(|&(o, bits)| self.raw(Block::Ccu, o) & bits == bits) }
}
fn policy(value: u32) -> Write { Write { block: Block::Pck, offset: ve::PWPR, mask: 0xf, value } }

#[test]
fn power_on_writes_the_vendors_order_and_power_off_undoes_it() {
    let mut m = Model::new();
    let mut waits = 0;
    let restore = { let model = std::cell::RefCell::new(&mut m); ve::power_on(|s| model.borrow_mut().io(s), || waits += 1).unwrap() };
    assert_eq!((restore, waits), (Restore { r_ppu_off: false }, 2));
    let mut expected = vec![PPU_GATE];
    expected.extend(ve::DELAYS); expected.extend([policy(8), ve::RESET]); expected.extend(ve::GATES.map(|g| g.set(true))); expected.extend(ve::CLOCK_ON);
    assert_eq!(m.writes(), expected);
    // As the board reads with the decoder on (hwdocs/a733-ve.md), but for the clock's parent.
    assert_eq!((m.reads(Block::Ccu, 0xa88), m.reads(Block::Ccu, 0xa8c)), (0x8300_0000, 0x0004_0004));
    assert_eq!([0x5c0, 0x5e0, 0x5e4].map(|o| m.reads(Block::Ccu, o)), [0xb101_03f1, 0xf105_4003, 0x0004_0805]);
    assert!(m.others_open());
    (m.polls, m.log) = (0, vec![]);
    assert_eq!(ve::power_off(|s| m.io(s), || {}, restore), Ok(()));
    assert_eq!((m.reads(Block::Ccu, 0xa88), m.reads(Block::Ccu, 0xa8c), m.reads(Block::Pck, ve::PWSR) & 0xf, m.raw(Block::RCcu, 0x1ac)), (0x0300_0000, 0, 0, 1));
    assert!(ve::GATES.iter().all(|g| m.raw(Block::Ccu, g.offset) & g.bit == 0) && m.others_open());
}

// The mistake the keys are for: a plain change of one bit closes the gates that read 0.
#[test]
fn a_plain_change_of_one_gate_would_close_the_other_domains() {
    for g in ve::GATES {
        let mut m = Model::new();
        m.io(Write { block: Block::Ccu, offset: g.offset, mask: g.bit, value: g.bit }).unwrap();
        assert!(!m.others_open(), "{g:?}");
        let mut m = Model::new();
        m.io(g.set(true)).unwrap(); assert!(m.others_open());
        m.io(g.set(false)).unwrap(); assert!(m.others_open() && m.raw(Block::Ccu, g.offset) & g.bit == 0);
        assert_eq!(g.key & g.bit, g.bit);
        assert!(OTHERS_OFF.iter().all(|&(o, bits)| o != g.offset || g.key & bits == bits));
    }
}

#[test]
fn a_domain_or_a_gate_that_stays_off_stops_what_was_started() {
    let mut m = Model::new();
    m.stuck = true;
    assert!(matches!(ve::power_on(|s| m.io(s), || {}), Err(Fault::Refused("DOMAIN NOT ON", Block::Pck, _, 0))));
    assert!(m.writes().iter().all(|s| !ve::CLOCK_ON.contains(s)) && m.raw(Block::Pck, ve::PWPR) & 0xf == 0);
    for g in ve::GATES {
        let mut m = Model::new();
        m.dead = Some(g.offset);
        assert!(matches!(ve::power_on(|s| m.io(s), || {}), Err(Fault::Refused("GATE", Block::Ccu, o, _)) if o == g.offset));
        assert!(m.others_open() && m.raw(Block::Pck, ve::PWPR) & 0xf == 0 && m.raw(Block::Ccu, 0xa88) >> 31 == 0);
    }
    let mut m = Model::new();
    m.written.insert((Block::Ccu as u8, 0xa0), 0x7f12_6310);
    assert!(matches!(ve::power_on(|s| m.io(s), || {}), Err(Fault::Refused("PLL-PERI0 NOT RUNNING", ..))));
    assert!(m.writes().is_empty());
}

#[test]
fn a_failed_step_leaves_the_engine_off_and_the_r_ppu_gate_as_found() {
    for found in [0, 1] {
        for at in 0.. {
            let mut m = Model::new();
            m.written.insert((Block::RCcu as u8, 0x1ac), found);
            m.fail_at = Some(at);
            if ve::power_on(|s| m.io(s), || {}).is_ok() { assert_eq!(at, 19, "every step failed once"); break; }
            assert!(m.others_open(), "step {at}");
            assert_eq!((m.raw(Block::Ccu, 0xa88) >> 31, m.raw(Block::Pck, ve::PWPR) & 0xf), (0, 0), "step {at}");
            assert_eq!(m.raw(Block::RCcu, 0x1ac), found, "step {at}");
        }
    }
    // Found off, off again after the stop, and only then.
    let mut m = Model::new();
    m.written.insert((Block::RCcu as u8, 0x1ac), 0);
    let restore = ve::power_on(|s| m.io(s), || {}).unwrap();
    assert_eq!(restore, Restore { r_ppu_off: true });
    // The NPU's stop may have closed it meanwhile; the domain changes only with it open.
    m.written.insert((Block::RCcu as u8, 0x1ac), 0); m.polls = 0;
    assert_eq!(ve::power_off(|s| m.io(s), || {}, restore), Ok(()));
    assert_eq!((m.raw(Block::RCcu, 0x1ac), *m.log.last().unwrap()), (0, Write { value: 0, ..PPU_GATE }));
}

// `ends`: after how many waits the picture in work ends; none: it is stuck.
struct Page { regs: HashMap<usize, u32>, ends: Option<usize>, refuse: Option<usize>, writes: usize, waits: usize, resets: usize, deaf: bool }
impl Page {
    fn selected(&self) -> bool { self.regs[&0] & 0xf == 0 }
    fn working(&self) -> bool { self.selected() && self.regs[&0x11c] & 7 == 0 }
}
impl dwc3_platform::Registers for Page {
    // Unselected, the engine's own registers read a pattern, as the A733's do; in reset they are not to be read at all.
    fn read(&mut self, offset: usize) -> Option<u32> {
        if offset >= 0x100 { assert_eq!(self.regs[&4] >> 16 & 1, 0, "read in reset"); if !self.selected() { return Some(0x5555_aaaa); } }
        Some(self.regs.get(&offset).copied().unwrap_or(0))
    }
    fn write(&mut self, offset: usize, value: u32) -> bool {
        if self.refuse == Some(self.writes) { return false; }
        self.writes += 1;
        if offset >= 0x100 && !self.selected() { return true; }
        if offset == 4 && value >> 16 & 1 == 1 { assert!(self.ends.is_none(), "a reset with a picture in work hangs the machine"); self.resets += 1; }
        let next = if offset == 0x11c { self.regs[&0x11c] & !value } else { value };
        if !(self.deaf && offset == 0) { self.regs.insert(offset, next); }
        true
    }
    fn wait(&mut self) {
        self.waits += 1;
        if self.ends == Some(self.waits) && self.working() { *self.regs.get_mut(&0x11c).unwrap() |= 1; }
        if self.ends.is_some_and(|at| at <= self.waits) { self.ends = None; }
    }
}
fn page(ends: Option<usize>) -> Page { Page { regs: [(0xe0, 0x00d3_3310), (0xe4, 0x00e2_1320), (0, 0xc013_0400), (4, 0x300), (0x114, 0x1fc), (0x11c, 0xc000)].into_iter().collect(), ends, refuse: None, writes: 0, waits: 0, resets: 0, deaf: false } }

#[test]
fn the_engine_is_stopped_through_the_page_alone_and_never_reset_under_a_picture() {
    // In work for a while, stuck, ended already, and with no engine selected, as the service leaves it between pictures.
    use ve::Picture::{Ended, Stuck};
    for (ends, status, select, waits, tells) in [(Some(18), 0, 0, 20, Some(Ended(18))), (Some(99), 0, 0, 101, Some(Ended(99))), (None, 0, 0, 102, Some(Stuck)), (None, 5, 0, 2, None), (None, 0, 7, 2, None)] {
        let set = |p: &mut Page| { *p.regs.get_mut(&0x11c).unwrap() |= status; *p.regs.get_mut(&0).unwrap() |= select; };
        let mut p = page(ends); set(&mut p);
        // What it found is told before the reset.
        let mut told = None;
        assert!(ve::halt(&mut p, |found| { assert!(told.is_none()); told = Some(found); }), "{ends:?} {status} {select}");
        assert_eq!(told, tells);
        assert_eq!((p.regs[&0], p.regs[&4], p.resets, p.waits), (0xc013_0407, 0x300, 1, waits));
        if select == 0 { assert_eq!((p.regs[&0x114], p.regs[&0x11c]), (0, 0xc000)); }
        for at in 0..p.writes { let mut p = page(ends); set(&mut p); p.refuse = Some(at); assert!(!ve::halt(&mut p, |_| ()), "write {at}"); }
        let mut p = page(ends); set(&mut p); p.deaf = true;
        assert_eq!(ve::halt(&mut p, |_| ()), select == 7, "a page that does not take its select");
    }
    let mut p = page(None); p.regs.insert(0xe4, 0); assert!(!ve::halt(&mut p, |_| ())); assert_eq!(p.writes, 0, "nothing is written to another engine");
}
