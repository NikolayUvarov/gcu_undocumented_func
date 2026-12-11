//! usb_host's start of a board's DWC3 as an xHCI host (usb_host/src/dwc3.rs; 205-DRV-0136) against a model of the
//! core's global registers written from their descriptions in Linux v7.0's drivers/usb/dwc3/core.h: GCTL's direction
//! and GSTS's current mode, DCTL's core soft reset that clears itself after a while, the PHY words, GUCTL1, and the
//! xHCI's capabilities at 0 for a host-only core's ports. The model notes the rules the driver breaks (a soft reset or a mode
//! change with a PHY's suspend enabled, run/stop left on in the reset, a write to the xHCI's registers or to a read-only
//! word) and the tests require none. The model is ours, not a DWC3: the Orange Pi 4 Pro's run is the evidence (MC-12.1).
#![allow(dead_code)]
#[path = "../usb_host/src/dwc3.rs"]
mod dwc3;
use dwc3::*;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
enum Event { Read(usize), Write(usize, u32), Said(String), XhciStarted }

// Past this the model takes a wait for one without end.
const MODEL_END_US: u64 = 10_000_000;

struct Model {
    words: RefCell<HashMap<usize, u32>>,
    len: usize,
    now: Cell<u64>,
    events: RefCell<Vec<Event>>,
    reset_us: Option<u64>,   // how long DCTL's soft reset takes; None: it never ends
    reset_at: Cell<Option<u64>>,
    shows_mode: bool,        // whether GSTS's current mode follows GCTL's direction
    broken: RefCell<Vec<String>>,
}

impl Model {
    // A dual-role DWC_usb3 3.30a as a firmware leaves it with GCTL's direction `prtcap`: its PHYs' suspend enabled,
    // UX_EXIT_PX set, run/stop on.
    fn left(prtcap: u32) -> Self {
        let mut words = HashMap::new();
        words.insert(GSNPSID, 0x5533_330A);
        words.insert(GCTL, 0x30C0_0004 | prtcap << 12);
        words.insert(GSTS, 0x7E80_0000);
        words.insert(gusb2phycfg(0), 0x0000_2540);
        words.insert(gusb3pipectl(0), 0x090E_0002);
        words.insert(GHWPARAMS0, 0x2020_400A);
        words.insert(GHWPARAMS1, 0x0160_C93B);
        words.insert(GHWPARAMS3, 0x1042_0085);
        words.insert(DCTL, if prtcap == PRTCAP_HOST { 0 } else { RUN_STOP | 0x0C << 5 });
        words.insert(0, 0x0100_0020); // CAPLENGTH and HCIVERSION
        Model { words: RefCell::new(words), len: 0x10_0000, now: Cell::new(0), events: RefCell::new(Vec::new()), reset_us: Some(300), reset_at: Cell::new(None), shows_mode: true, broken: RefCell::new(Vec::new()) }
    }
    fn set(&self, offset: usize, value: u32) { self.words.borrow_mut().insert(offset, value); }
    fn word(&self, offset: usize) -> u32 { *self.words.borrow().get(&offset).unwrap_or(&0) }
    fn prtcap(&self) -> u32 { (self.word(GCTL) & PRTCAP_MASK) >> 12 }
    fn suspended(&self) -> bool { self.word(gusb2phycfg(0)) & U2_SUSPHY != 0 || self.word(gusb3pipectl(0)) & U3_SUSPHY != 0 }
    fn events(&self) -> Vec<Event> { self.events.borrow().clone() }
    fn lines(&self) -> Vec<String> { self.events().into_iter().filter_map(|e| if let Event::Said(l) = e { Some(l) } else { None }).collect() }
    fn said(&self, text: &str) -> bool { self.lines().iter().any(|l| l.contains(text)) }
    fn writes(&self) -> Vec<(usize, u32)> { self.events().into_iter().filter_map(|e| if let Event::Write(o, v) = e { Some((o, v)) } else { None }).collect() }
    fn position(&self, wanted: impl Fn(&Event) -> bool) -> Option<usize> { self.events().iter().position(wanted) }
    fn broke(&self, rule: &str) { self.broken.borrow_mut().push(rule.to_string()); }
    // The xHCI's start as start_xhci makes it: noted, with the core's direction then.
    fn start_xhci(&self) -> Option<u32> { self.events.borrow_mut().push(Event::XhciStarted); Some(self.prtcap()) }
    fn run(&self, dwc3: bool) -> Option<u32> { self.run_as(dwc3.then_some(Node { dwc3: true, usb2_only: false })) }
    fn run_as(&self, node: Option<Node>) -> Option<u32> { before_xhci(node, self, |m| m.start_xhci()) }
}

impl Registers for &Model {
    fn len(&self) -> usize { self.len }
    fn read32(&self, offset: usize) -> u32 {
        assert!(offset + 4 <= self.len, "a read past the window at {:#X}", offset);
        self.events.borrow_mut().push(Event::Read(offset));
        match offset {
            DCTL => {
                if let (Some(at), Some(takes)) = (self.reset_at.get(), self.reset_us) {
                    if self.now.get() >= at + takes { self.set(DCTL, self.word(DCTL) & !CSFTRST); self.reset_at.set(None); }
                }
                self.word(DCTL)
            }
            GSTS if self.shows_mode => self.word(GSTS) & !3 | if self.prtcap() == PRTCAP_HOST { CURMOD_HOST } else { 0 },
            _ => self.word(offset),
        }
    }
    fn write32(&self, offset: usize, value: u32) {
        assert!(offset + 4 <= self.len, "a write past the window at {:#X}", offset);
        self.events.borrow_mut().push(Event::Write(offset, value));
        if offset < 0xC100 { self.broke("a write to the xHCI's registers"); }
        if matches!(offset, GSNPSID | GHWPARAMS0 | GHWPARAMS1 | GHWPARAMS3 | VER_NUMBER) { self.broke("a write to a read-only word"); }
        match offset {
            DCTL if value & CSFTRST != 0 => {
                if value & RUN_STOP != 0 { self.broke("a soft reset with run/stop on"); }
                // A suspended PHY stops the clock the reset ends on.
                if self.suspended() { self.broke("a soft reset with a PHY suspended"); } else { self.reset_at.set(Some(self.now.get())); }
            }
            GCTL if (value & PRTCAP_MASK) >> 12 != self.prtcap() && self.suspended() => self.broke("the direction changed with a PHY suspended"),
            _ => {}
        }
        self.set(offset, value);
    }
    fn now_us(&self) -> u64 { self.now.get() }
    fn pause_us(&self, us: u64) {
        self.now.set(self.now.get() + us);
        assert!(self.now.get() < MODEL_END_US, "a wait without end");
    }
    fn say(&self, line: std::fmt::Arguments) { let line = line.to_string(); println!("{}", line); self.events.borrow_mut().push(Event::Said(line)); }
}

// No rule broken, and every line within logd's 200-byte record, so a board's log keeps it whole.
fn no_rule_broken(m: &Model) {
    assert!(m.broken.borrow().is_empty(), "rules broken: {:?}", m.broken.borrow());
    for line in m.lines() { assert!(line.len() < 200, "{} bytes: {}", line.len(), line); }
}

#[test]
fn nothing_without_the_word() {
    // Only init's word for the node itself: the parent's compatible, or a longer word, is not it.
    assert_eq!(node("snps,dwc3 allwinner,sunxi-plat-dwc3"), Node { dwc3: true, usb2_only: false });
    assert_eq!(node(" allwinner,sunxi-plat-dwc3\tsnps,dwc3\n maximum-speed=high-speed"), Node { dwc3: true, usb2_only: true });
    assert!(node("snps,dwc3 maximum-speed=full-speed").usb2_only);
    for args in ["snps,dwc3 maximum-speed=super-speed", "snps,dwc3 maximum-speed=high", "snps,dwc3 xmaximum-speed=high-speed"] { assert!(!node(args).usb2_only, "{:?}", args); }
    for args in ["", "allwinner,sunxi-plat-dwc3", "snps,dwc31", "xsnps,dwc3", "snps,dwc3-foo", "snps,dwc3,", "maximum-speed=high-speed"] { assert!(!node(args).dwc3, "{:?}", args); }
    // A PCI xHCI (no word): the xHCI started as before, nothing in the window read or written first.
    for prtcap in [PRTCAP_HOST, PRTCAP_DEVICE] {
        let m = Model::left(prtcap);
        let words = m.words.borrow().clone();
        assert_eq!(m.run(false), Some(prtcap));
        assert_eq!(m.events(), vec![Event::XhciStarted]);
        assert_eq!(*m.words.borrow(), words);
    }
}

#[test]
fn host_mode_before_the_xhci() {
    for prtcap in [PRTCAP_DEVICE, PRTCAP_OTG, PRTCAP_HOST] {
        let m = Model::left(prtcap);
        assert_eq!(m.run(true), Some(PRTCAP_HOST), "the xHCI started on a core not in host mode");
        no_rule_broken(&m);
        // What the firmware left is said before the first write; host mode is said before the xHCI starts.
        let left = m.position(|e| matches!(e, Event::Said(l) if l.starts_with("[USB] DWC3: AS THE FIRMWARE LEFT IT: GSNPSID 5533330A"))).expect("no line of what the firmware left");
        assert!(left < m.position(|e| matches!(e, Event::Write(..))).unwrap());
        assert!(m.said(&format!("GCTL {:08X} ({} MODE)", 0x30C0_0004 | prtcap << 12, ["NO", "HOST", "DEVICE", "OTG"][prtcap as usize])));
        assert!(m.said("[USB] DWC3: GUSB2PHYCFG(0) 00002540, GUSB3PIPECTL(0) 090E0002, GHWPARAMS0 2020400A, 1 0160C93B, 3 10420085; AT ITS FULL SPEED"));
        let host = m.position(|e| matches!(e, Event::Said(l) if l.starts_with("[USB] DWC3: HOST MODE: GCTL 30C01004"))).expect("no host mode line");
        assert!(host < m.position(|e| *e == Event::XhciStarted).unwrap());
        assert!(m.said("GSTS SHOWS HOST"));
    }
}

#[test]
fn a_core_left_in_device_mode_is_reset_first() {
    for prtcap in [PRTCAP_DEVICE, PRTCAP_OTG] {
        let m = Model::left(prtcap);
        assert!(m.run(true).is_some());
        no_rule_broken(&m);
        let reset = m.position(|e| matches!(e, Event::Write(DCTL, v) if v & CSFTRST != 0)).expect("no soft reset");
        let host = m.position(|e| matches!(e, Event::Write(GCTL, v) if (v & PRTCAP_MASK) >> 12 == PRTCAP_HOST)).unwrap();
        assert!(reset < host, "host mode set before the soft reset");
        // Run/stop and the link state request off in the reset; the xHCI started after it ended.
        assert_eq!(m.writes().iter().find(|w| w.0 == DCTL).unwrap().1, CSFTRST);
        assert_eq!(m.word(DCTL) & CSFTRST, 0);
        assert!(m.said("CORE SOFT RESET DONE IN 300 US"));
    }
    // A core the firmware left a host: no soft reset, the xHCI's own reset does the rest.
    let m = Model::left(PRTCAP_HOST);
    assert!(m.run(true).is_some());
    assert!(m.writes().iter().all(|w| w.0 != DCTL));
    assert!(m.said("NO CORE SOFT RESET, THE FIRMWARE LEFT IT A HOST"));
}

#[test]
fn a_wait_that_never_ends_gives_up_with_a_line() {
    // The soft reset never ends: the xHCI is not started, nothing more is written, and the wait is bounded.
    let m = Model { reset_us: None, ..Model::left(PRTCAP_DEVICE) };
    assert_eq!(m.run(true), None);
    assert!(!m.events().contains(&Event::XhciStarted));
    assert!(m.said(&format!("[USB] DWC3: THE CORE SOFT RESET DID NOT END IN {} MS", RESET_LIMIT_US / 1_000)));
    no_rule_broken(&m);
    let reset = m.position(|e| matches!(e, Event::Write(DCTL, _))).unwrap();
    assert!(m.events()[reset + 1..].iter().all(|e| !matches!(e, Event::Write(..))));
    assert!(m.now.get() >= RESET_LIMIT_US && m.now.get() < RESET_LIMIT_US + 2_000, "waited {} us", m.now.get());
    // GSTS that never shows host: said, bounded, and the xHCI started all the same, as Linux does not wait for it.
    let m = Model { shows_mode: false, ..Model::left(PRTCAP_DEVICE) };
    assert_eq!(m.run(true), Some(PRTCAP_HOST));
    assert!(m.said(&format!("GSTS DOES NOT SHOW HOST AFTER {} US", MODE_LIMIT_US)));
    no_rule_broken(&m);
    assert!(m.now.get() < 300 + MODE_LIMIT_US + 2_000);
}

#[test]
fn cores_it_cannot_start_are_not_written() {
    // No ID (its clock or reset off), a device-only core, a window without the globals.
    let off = Model::left(PRTCAP_DEVICE);
    off.set(GSNPSID, 0);
    let device_only = Model::left(PRTCAP_DEVICE);
    device_only.set(GHWPARAMS0, 0x2020_4008);
    let small = Model { len: 0x8000, ..Model::left(PRTCAP_DEVICE) };
    for (m, line) in [(&off, "NO DWC3 ID IN GSNPSID"), (&device_only, "A DEVICE-ONLY CORE"), (&small, "THE WINDOW IS 0x8000 BYTES")] {
        assert_eq!(m.run(true), None);
        assert!(m.writes().is_empty() && !m.events().contains(&Event::XhciStarted));
        assert!(m.said(line), "{:?}", m.lines());
        no_rule_broken(m);
    }
    assert!(small.events().iter().all(|e| matches!(e, Event::Said(_))));
}

#[test]
fn phy_words_and_global_control_as_linux() {
    // UX_EXIT_PX and the suspend enables cleared, the rest kept; GCTL's scale-down and scrambling off, clock gating on.
    let m = Model::left(PRTCAP_DEVICE);
    m.set(GCTL, m.word(GCTL) | 0x30 | DISSCRAMBLE | DSBLCLKGTNG);
    assert!(m.run(true).is_some());
    no_rule_broken(&m);
    assert_eq!(m.word(gusb3pipectl(0)), 0x010C_0002);
    assert_eq!(m.word(gusb2phycfg(0)), 0x0000_2500);
    assert_eq!(m.word(GCTL), 0x30C0_1004);
    assert!(m.writes().iter().all(|w| w.0 != GUCTL3));
    // DWC_usb3 before 1.90a: U2RSTECN.
    let m = Model::left(PRTCAP_DEVICE);
    m.set(GSNPSID, 0x5533_185A);
    m.run(true);
    assert_eq!(m.word(GCTL) & U2RSTECN, U2RSTECN);
    // DWC_usb3 2.10a to 2.50a with clock gating: gating off and SOF/ITP synchronised.
    let m = Model::left(PRTCAP_DEVICE);
    m.set(GSNPSID, 0x5533_230A);
    m.run(true);
    assert_eq!(m.word(GCTL) & (DSBLCLKGTNG | SOFITPSYNC | U2RSTECN), DSBLCLKGTNG | SOFITPSYNC);
    // DWC_usb31 1.80a: the USB 2.0 internal retry off, and 50 ms after the reset.
    let m = Model::left(PRTCAP_DEVICE);
    m.set(GSNPSID, 0x3331_0000);
    m.set(VER_NUMBER, 0x3138_302A);
    m.run(true);
    no_rule_broken(&m);
    assert_eq!(m.word(GUCTL3) & USB20_RETRY_DISABLE, USB20_RETRY_DISABLE);
    assert!(m.now.get() >= 50_000);
    // DWC_usb31 2.00a: clock gating off; no retry change.
    let m = Model::left(PRTCAP_DEVICE);
    m.set(GSNPSID, 0x3331_0000);
    m.set(VER_NUMBER, 0x3230_302A);
    m.run(true);
    assert_eq!(m.word(GCTL) & DSBLCLKGTNG, DSBLCLKGTNG);
    assert!(m.writes().iter().all(|w| w.0 != GUCTL3));
}

#[test]
fn a_host_only_core_sets_each_port_the_xhci_lists() {
    // HCCPARAMS1's xECP at 0x8000: legacy support, then two USB 2 ports and one USB 3 port.
    let m = Model::left(PRTCAP_HOST);
    m.set(GHWPARAMS0, 0x2020_4009);
    m.set(0x10, 0x2000 << 16);
    m.set(0x8000, 0x0000_0401);
    m.set(0x8010, 0x0200_0402);
    m.set(0x8018, 0x0000_0201);
    m.set(0x8020, 0x0300_0002);
    m.set(0x8028, 0x0000_0103);
    for port in 0..2 { m.set(gusb2phycfg(port), 0x0000_2540); }
    for port in 0..2 { m.set(gusb3pipectl(port), 0x090E_0002); }
    assert!(m.run(true).is_some());
    assert_eq!((m.word(gusb2phycfg(0)), m.word(gusb2phycfg(1))), (0x2500, 0x2500));
    assert_eq!((m.word(gusb3pipectl(0)), m.word(gusb3pipectl(1))), (0x010C_0002, 0x090E_0002));
    assert!(m.said("2 USB 2 AND 1 USB 3 PHY WORDS SET"));
    no_rule_broken(&m);
}

#[test]
fn a_node_held_to_usb_2_runs_the_usb_3_logic_on_the_usb_2_clock() {
    // DWC_usb3 2.90a on: GUCTL1's stand-in set before host mode with the word, cleared without it, as Linux's core_init.
    for (usb2_only, left, wanted) in [(true, 0, FORCE_20_CLK_FOR_30_CLK), (false, FORCE_20_CLK_FOR_30_CLK, 0)] {
        for prtcap in [PRTCAP_DEVICE, PRTCAP_HOST] {
            let m = Model::left(prtcap);
            m.set(GUCTL1, 0x0004_8000 | left);
            assert!(m.run_as(Some(Node { dwc3: true, usb2_only })).is_some());
            no_rule_broken(&m);
            assert_eq!(m.word(GUCTL1), 0x0004_8000 | wanted);
            let stand_in = m.position(|e| matches!(e, Event::Write(GUCTL1, _))).unwrap();
            // dwc3_set_prtcap's write is GCTL's last.
            let host = m.events().iter().rposition(|e| matches!(e, Event::Write(GCTL, _))).unwrap();
            assert!(stand_in < host);
            assert!(m.said(if usb2_only { "HELD TO USB 2.0 BY ITS NODE" } else { "AT ITS FULL SPEED" }));
        }
    }
    // Before 2.90a, and on DWC_usb31, Linux leaves GUCTL1's bit alone.
    for (id, version) in [(0x5533_280A, 0), (0x3331_0000, 0x3139_302A)] {
        let m = Model::left(PRTCAP_DEVICE);
        m.set(GSNPSID, id);
        m.set(VER_NUMBER, version);
        assert!(m.run_as(Some(Node { dwc3: true, usb2_only: true })).is_some());
        assert!(m.writes().iter().all(|w| w.0 != GUCTL1));
    }
}
