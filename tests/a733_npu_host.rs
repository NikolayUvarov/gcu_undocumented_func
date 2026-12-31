//! The A733 NPU's tuple, init's power, reset and clock steps on a register model, and its identity check (178-KRN-0341).
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/nodes.rs"] mod nodes;
#[path = "../common/a733_mmc.rs"] mod a733_mmc;
#[path = "../common/dwc3_platform.rs"] mod dwc3_platform;
#[path = "../common/a733_npu.rs"] mod npu;
use npu::{Block, Fault, Write};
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

// The board's shape: the NPU under soc, the PCK-600 at the root with its domains' controller, both CCUs under soc.
struct Tree { root: &'static str, npu: [u32; 4], line: u32, clocks: Vec<u32>, resets: Vec<u32>, domain: [u32; 2], pck: u32, ppu: u32, names: &'static str }
impl Default for Tree {
    fn default() -> Self {
        Tree { root: "arm,sun60iw2p1", npu: [0, 0x03600000, 0, 0x1000], line: 0x41, clocks: vec![0x12, 0x86, 0x12, 0x27, 0x12, 0x87, 0x12, 0x51, 0x12, 0x45],
            resets: vec![0x12, 0x1f, 0x12, 0x1e, 0x12, 0x1d], domain: [0x13, 4], pck: 0x07060000, ppu: 0x13,
            names: "clk_npu\0clk_parent\0clk_bus\0clk_mbus_gate\0clk_ahb_gate" }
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
    w.begin("npu").text("compatible", "allwinner,npu").cells("reg", &t.npu).cells("interrupts", &[0, t.line, 4])
        .cells("power-domains", &t.domain).text("clock-names", t.names).cells("clocks", &t.clocks)
        .text("reset-names", "npu_rst\0npu_axi_rst\0npu_ahb_rst").cells("resets", &t.resets).end();
    w.end();
    w.begin("pck-600").text("compatible", "allwinner,sun60iw2-pck\0syscon\0simple-mfd").cells("reg", &[0, t.pck, 0, 0xb000]);
    w.begin("power-controller").text("compatible", "allwinner,sun60iw2-pck-600").cells("clocks", &[0x24, t.ppu]).cells("phandle", &[0x13])
        .cells("#power-domain-cells", &[1]).end().end();
    w.end();
    w.finish()
}
fn find(t: &Tree) -> Result<Option<npu::Binding>, &'static str> {
    let bytes = blob(t);
    let tree = fdt::Tree::open(&bytes).unwrap();
    let mut records = nodes::Nodes::new();
    fdt::devices(&tree, |d| { records.add(d.compatible, if d.more { abi::NODE_MORE } else { 0 }, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    npu::find(&tree, records.as_bytes())
}

#[test]
fn only_the_boards_exact_tuple_binds() {
    assert_eq!(find(&Tree::default()), Ok(Some(npu::Binding { npu: 2, ccu: 0, r_ccu: 1, pck: 3 })));
    assert_eq!(find(&Tree { root: "other,board", ..Tree::default() }), Ok(None));
    let mut clocks = Tree::default().clocks; clocks[3] = 0x28;
    let mut resets = Tree::default().resets; resets[4] = 0x24;
    for (t, why) in [
        (Tree { npu: [0, 0x03601000, 0, 0x1000], ..Tree::default() }, "NPU RANGE OR LINE"),
        (Tree { line: 0x42, ..Tree::default() }, "NPU RANGE OR LINE"),
        (Tree { clocks, ..Tree::default() }, "NPU CLOCKS"),
        (Tree { names: "clk_npu\0clk_parent\0clk_bus\0clk_mbus_gate", ..Tree::default() }, "NPU CLOCKS"),
        (Tree { resets, ..Tree::default() }, "NPU RESETS"),
        (Tree { domain: [0x13, 3], ..Tree::default() }, "NPU POWER DOMAIN"),
        (Tree { domain: [0x12, 4], ..Tree::default() }, "PCK-600 TUPLE"),
        (Tree { pck: 0x07070000, ..Tree::default() }, "PCK-600 TUPLE"),
        (Tree { ppu: 0x14, ..Tree::default() }, "PCK-600 TUPLE"),
    ] { assert_eq!(find(&t), Err(why)); }
}

// Registers by block and offset; the domain's status follows its policy after `delay` reads, or never when `stuck`.
struct Model { regs: HashMap<(u8, usize), u32>, log: Vec<Write>, delay: usize, polls: usize, stuck: bool, fail_at: Option<usize> }
impl Model {
    fn new() -> Self {
        let regs = [((Block::Ccu as u8, 0xa0), 0xff12_6310u32), ((Block::Ccu as u8, 0x5c0), 0xb101_03f1), ((Block::Ccu as u8, 0x5e0), 0xf005_4803),
            ((Block::Ccu as u8, 0xb00), 0x0000_0000), ((Block::Ccu as u8, 0xb04), 0x0008_0000), ((Block::RCcu as u8, 0x1ac), 0x0000_0001)].into_iter().collect();
        Model { regs, log: vec![], delay: 2, polls: 0, stuck: false, fail_at: None }
    }
    fn io(&mut self, s: Write) -> Result<u32, &'static str> {
        if self.fail_at == Some(self.log.len()) { self.log.push(s); return Err("io"); }
        self.log.push(s);
        if s.block == Block::Pck && s.offset == npu::PWSR {
            self.polls += 1;
            let policy = self.regs.get(&(Block::Pck as u8, npu::PWPR)).copied().unwrap_or(0) & 0xf;
            if !self.stuck && self.polls > self.delay { self.regs.insert((Block::Pck as u8, npu::PWSR), policy); }
        }
        let r = self.regs.entry((s.block as u8, s.offset)).or_insert(0);
        *r = *r & !s.mask | s.value & s.mask;
        Ok(*r)
    }
    fn writes(&self) -> Vec<Write> { self.log.iter().copied().filter(|s| s.mask != 0).collect() }
}

#[test]
fn power_on_writes_the_vendors_order_and_power_off_undoes_it() {
    let mut m = Model::new();
    let mut waits = 0;
    let model = std::cell::RefCell::new(&mut m);
    assert_eq!(npu::power_on(|s| model.borrow_mut().io(s), || waits += 1), Ok(npu::Restore { r_ppu_off: false }));
    let mut expected = vec![npu::PPU_GATE];
    expected.extend(npu::DELAYS);
    expected.push(Write { block: Block::Pck, offset: npu::PWPR, mask: 0xf, value: 8 });
    expected.extend(npu::CLOCK_ON);
    assert_eq!(m.writes(), expected);
    assert_eq!(waits, 2);
    assert_eq!(m.regs[&(Block::Ccu as u8, 0xb00)], 0x8300_0003);
    assert_eq!(m.regs[&(Block::Ccu as u8, 0xb04)], 0x000f_0001);
    // The reads before any write: PLL-PERI0, the two gates init never writes, and the R_PPU gate as found.
    assert_eq!(m.log[..4].iter().map(|s| (s.offset, s.mask)).collect::<Vec<_>>(), [(0xa0, 0), (0x5c0, 0), (0x5e0, 0), (0x1ac, 0)]);
    m.log.clear(); m.polls = 0;
    assert_eq!(npu::power_off(|s| m.io(s), || {}, npu::Restore::default()), Ok(()));
    assert_eq!(m.regs[&(Block::RCcu as u8, 0x1ac)], 1, "found on, left on");
    assert_eq!(m.regs[&(Block::Ccu as u8, 0xb00)], 0x0300_0003);
    assert_eq!(m.regs[&(Block::Ccu as u8, 0xb04)], 0x0008_0000);
    assert_eq!(m.regs[&(Block::Pck as u8, npu::PWSR)] & 0xf, 0);
}

#[test]
fn nothing_is_written_without_a_running_pll_or_the_kept_gates() {
    for (offset, value) in [(0xa0, 0x7f12_6310u32), (0x5c0, 0xb101_03b1), (0x5e0, 0xf001_4803)] {
        let mut m = Model::new();
        m.regs.insert((Block::Ccu as u8, offset), value);
        assert!(matches!(npu::power_on(|s| m.io(s), || {}), Err(Fault::Refused(_, Block::Ccu, o, v)) if o == offset && v == value));
        assert!(m.writes().is_empty());
    }
}

#[test]
fn a_domain_that_never_comes_on_is_turned_off_and_no_clock_starts() {
    let mut m = Model::new();
    m.stuck = true;
    let mut waits = 0;
    let model = std::cell::RefCell::new(&mut m);
    assert!(matches!(npu::power_on(|s| model.borrow_mut().io(s), || waits += 1), Err(Fault::Refused("DOMAIN NOT ON", Block::Pck, _, _))));
    assert_eq!(waits, npu::POLLS); // the status never left off, so turning it off again waits for nothing
    assert!(m.writes().iter().all(|s| !npu::CLOCK_ON.contains(s)));
    assert_eq!(m.regs[&(Block::Pck as u8, npu::PWPR)] & 0xf, 0);
}

#[test]
fn every_failed_step_after_power_up_stops_the_clocks_and_the_domain() {
    let total = 4 + 1 + npu::DELAYS.len() + 1 + 3 + npu::CLOCK_ON.len();
    for at in 0..total {
        let mut m = Model::new();
        m.fail_at = Some(at);
        assert!(npu::power_on(|s| m.io(s), || {}).is_err(), "step {at}");
        let failed = m.log[at];
        let powered = m.log[..at].iter().any(|s| s.offset == npu::PWPR && s.mask != 0);
        let after = &m.log[at + 1..];
        if powered {
            assert_eq!(after.iter().filter(|s| s.mask != 0).copied().collect::<Vec<_>>()[..3],
                [npu::CLOCK_OFF[0], npu::CLOCK_OFF[1], Write { block: Block::Pck, offset: npu::PWPR, mask: 0xf, value: 0 }], "step {at} {failed:?}");
        } else {
            assert!(after.is_empty() || after.iter().all(|s| s.block != Block::Ccu || s.mask == 0 || npu::CLOCK_OFF.contains(s)), "step {at}");
        }
    }
}

#[test]
fn identity_is_the_boards_npu_and_never_reads_the_acknowledge() {
    let board: HashMap<usize, u32> = [(0x20, 0x9000), (0x24, 0x9202), (0x30, 0x1000003b), (0xa8, 0x05090009), (0xe8, 0x08000000)].into_iter().collect();
    let mut seen = vec![];
    let (words, ok) = npu::identity(|o| { seen.push(o); board[&o] });
    assert!(ok);
    assert_eq!(words, [0x9000, 0x9202, 0x1000003b, 0x05090009, 0x08000000]);
    assert!(!seen.contains(&0x10) && npu::LOGGED.iter().all(|&(o, _)| o != 0x10));
    let (_, ok) = npu::identity(|o| if o == 0x24 { 0x9003 } else { board[&o] });
    assert!(!ok);
    let (_, ok) = npu::identity(|_| 0);
    assert!(!ok);
}

#[test]
fn an_r_ppu_gate_found_off_is_off_again_after_the_stop_and_after_a_failure() {
    let mut m = Model::new();
    m.regs.insert((Block::RCcu as u8, 0x1ac), 0);
    let restore = npu::power_on(|s| m.io(s), || {}).unwrap();
    assert_eq!(restore, npu::Restore { r_ppu_off: true });
    assert_eq!(m.regs[&(Block::RCcu as u8, 0x1ac)], 1);
    m.polls = 0;
    assert_eq!(npu::power_off(|s| m.io(s), || {}, restore), Ok(()));
    assert_eq!(m.regs[&(Block::RCcu as u8, 0x1ac)], 0);
    let last = *m.log.last().unwrap();
    assert_eq!((last.block, last.offset, last.mask, last.value), (Block::RCcu, 0x1ac, 1, 0), "only after the domain is off");
    for at in [5, 10, 12, 15] { // a delay, the policy, a status read, a clock step
        let mut m = Model::new();
        m.regs.insert((Block::RCcu as u8, 0x1ac), 0);
        m.fail_at = Some(at);
        assert!(npu::power_on(|s| m.io(s), || {}).is_err());
        assert_eq!(m.regs[&(Block::RCcu as u8, 0x1ac)], 0, "failure at {at}");
    }
}

#[test]
fn the_pck_and_the_r_ccu_are_init_s_alone() {
    let b = find(&Tree::default()).unwrap().unwrap();
    assert_eq!(npu::kept_by_init(&b), [b.pck, b.r_ccu]);
    assert!(!npu::kept_by_init(&b).contains(&b.npu) && !npu::kept_by_init(&b).contains(&b.ccu));
}

// The NPU's own page: a job runs and the core works until a clean isolated reset; `stuck` never comes back, `clean` counts
// the resets needed before the core is idle.
struct Core { regs: HashMap<usize, u32>, log: Vec<(usize, u32)>, busy: bool, clean: usize, resets: usize, waits: usize, refuse: Option<usize> }
impl Core {
    fn new() -> Core { Core { regs: [(0x20, 0x9000), (0x24, 0x9202), (0x00, 0x0007_0900), (0x14, !0), (0x10, 1 << 4)].into_iter().collect(), log: vec![], busy: true, clean: 1, resets: 0, waits: 0, refuse: None } }
}
impl dwc3_platform::Registers for Core {
    fn read(&mut self, offset: usize) -> Option<u32> {
        Some(match offset {
            0x004 => if self.busy { 0x7fff_fffe } else { 0x7fff_ffff },
            0x010 => self.regs.insert(0x10, 0).unwrap_or(0),
            0x000 => self.regs[&0] | if self.busy { 0 } else { 0x3_0000 },
            _ => self.regs.get(&offset).copied().unwrap_or(0),
        })
    }
    fn write(&mut self, offset: usize, value: u32) -> bool {
        if self.refuse == Some(self.log.len()) { return false; }
        self.log.push((offset, value));
        if offset == 0x3a8 && value == 1 && self.regs[&0] & 0x8_0000 != 0 { self.resets += 1; self.busy = self.resets < self.clean; }
        self.regs.insert(offset, value);
        true
    }
    fn wait(&mut self) { self.waits += 1; }
}

#[test]
fn a_running_core_is_stopped_through_its_page_alone() {
    let mut core = Core::new();
    assert!(npu::halt(&mut core));
    assert!(!core.busy);
    assert_eq!(core.resets, 2, "two clean passes");
    assert_eq!(core.regs[&0x14], 0, "no interrupt left on");
    assert_eq!(core.regs[&0x10], 0, "the ended instance's event is taken");
    assert_eq!(core.regs[&0x3a8], 0, "the reset is released");
    assert_eq!(core.regs[&0], 0x0007_0900, "not left isolated");
    // A core that needs more tries, within the ten.
    let mut core = Core { clean: 9, ..Core::new() };
    assert!(npu::halt(&mut core));
    assert_eq!(core.resets, 10);
}

#[test]
fn a_core_that_does_not_stop_or_is_not_this_npu_is_refused() {
    let mut core = Core { clean: usize::MAX, ..Core::new() };
    assert!(!npu::halt(&mut core));
    assert_eq!(core.resets, 10);
    let mut core = Core { clean: 10, ..Core::new() }; // one clean pass only
    assert!(!npu::halt(&mut core));
    for (offset, value) in [(0x20, 0), (0x24, 0x9003)] {
        let mut core = Core::new();
        core.regs.insert(offset, value);
        assert!(!npu::halt(&mut core));
        assert!(core.log.is_empty(), "nothing is written to another device");
    }
    let mut core = Core::new();
    core.regs.insert(0x388, 1); // the MMU still on: the reset did not take
    assert!(!npu::halt(&mut core));
    for at in 0..21 {
        let mut core = Core { refuse: Some(at), ..Core::new() };
        assert!(!npu::halt(&mut core), "a write refused at {at}");
    }
}
