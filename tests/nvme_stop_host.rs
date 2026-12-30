//! The loader's stop of an NVMe controller the firmware left enabled (205-PRT-0023), against a model of CAP, CC and CSTS:
//! a normal shutdown, then CC.EN cleared, each bounded by CAP.TO; nothing written to an idle, unreadable or fatal one.
//! A model, not the A733's SSD (MC-12.1).
#![allow(dead_code)]
#[path = "../bootloader/src/nvme_stop.rs"]
mod nvme_stop;

use nvme_stop::{stop, Outcome, Regs, STEP_US};

// `shutdown_after` / `ready_after`: pauses until SHST completes / RDY drops (None: never); `keep_shst`: SHST survives EN = 0.
struct Model { cap: u32, cc: u32, csts: u32, shutdown_after: Option<u32>, ready_after: Option<u32>, keep_shst: bool,
               pending: Option<(u32, u32)>, writes: Vec<(u32, u32)>, paused_us: u64, fail_at: Option<u32> }

impl Model {
    fn enabled(to: u32) -> Self {
        Model { cap: to << 24 | 0x0103FF, cc: 0x46_0001, csts: 1, shutdown_after: Some(3), ready_after: Some(5), keep_shst: false,
                pending: None, writes: vec![], paused_us: 0, fail_at: None }
    }
}

impl Regs for Model {
    fn read(&mut self, offset: u32) -> Option<u32> {
        if self.fail_at == Some(offset) { return None; }
        Some(match offset { 0 => self.cap, 0x14 => self.cc, 0x1C => self.csts, _ => 0 })
    }
    fn write(&mut self, offset: u32, value: u32) -> Option<()> {
        self.writes.push((offset, value));
        assert_eq!(offset, 0x14, "only CC is written");
        let was = self.cc;
        self.cc = value;
        if value & 0xC000 == 0x4000 && was & 0xC000 == 0 { self.pending = self.shutdown_after.map(|n| (1, n)); }
        if value & 1 == 0 && was & 1 == 1 { self.pending = self.ready_after.map(|n| (2, n)); }
        Some(())
    }
    fn pause(&mut self, us: u32) {
        self.paused_us += us as u64;
        if let Some((what, left)) = self.pending {
            if left > 1 { self.pending = Some((what, left - 1)); return; }
            self.pending = None;
            if what == 1 { self.csts = self.csts & !0xC | 0x8; } else { self.csts &= !1; if !self.keep_shst { self.csts &= !0xC; } }
        }
    }
}

#[test]
fn an_enabled_controller_is_shut_down_then_disabled() {
    let mut m = Model::enabled(0xFF);
    let outcome = stop(&mut m);
    assert_eq!(m.writes, vec![(0x14, 0x46_4001), (0x14, 0x46_0000)], "SHN normal with EN kept, then EN and SHN both cleared");
    assert!(matches!(outcome, Outcome::Stopped { shutdown_confirmed: true, cc: 0x46_0000, csts: 0, .. }), "{outcome:?}");
}

#[test]
fn a_shutdown_state_kept_after_the_disable_is_reported_as_left() {
    let mut m = Model::enabled(0xFF);
    m.keep_shst = true;
    assert!(matches!(stop(&mut m), Outcome::Stopped { csts: 0x8, .. }), "RDY 0 with SHST complete still ends the stop");
}

#[test]
fn an_idle_unreadable_or_fatal_controller_is_not_written() {
    let mut m = Model::enabled(0xFF);
    (m.cc, m.csts) = (0x46_0000, 0);
    assert_eq!(stop(&mut m), Outcome::Idle { cc: 0x46_0000, csts: 0 });
    let mut m = Model::enabled(0xFF);
    m.csts = 0x3; // RDY and CFS
    assert_eq!(stop(&mut m), Outcome::Refused { cc: 0x46_0001, csts: 0x3 });
    let mut m = Model::enabled(0xFF);
    m.csts = u32::MAX;
    assert!(matches!(stop(&mut m), Outcome::Refused { .. }));
    let mut m = Model::enabled(0xFF);
    m.fail_at = Some(0x14);
    assert!(matches!(stop(&mut m), Outcome::Failed { .. }));
}

#[test]
fn each_wait_is_bounded_by_cap_to() {
    // TO = 2: 1 s at most for each step; a shutdown that never completes still leads to the disable.
    let mut m = Model::enabled(2);
    m.shutdown_after = None;
    let outcome = stop(&mut m);
    assert!(matches!(outcome, Outcome::Stopped { shutdown_confirmed: false, shutdown_ms: 1000, .. }), "{outcome:?}");
    assert_eq!(m.writes.len(), 2);
    // A controller that never drops RDY is reported, after at most another CAP.TO.
    let mut m = Model::enabled(2);
    m.ready_after = None;
    assert!(matches!(stop(&mut m), Outcome::StillReady { cc: 0x46_0000, csts: 0x9 }));
    assert!(m.paused_us <= 2 * 1_000_000 + 2 * STEP_US as u64, "{} us", m.paused_us);
    // TO = 0 is taken as one unit, never as no wait at all.
    let mut m = Model::enabled(0);
    m.ready_after = None;
    assert!(matches!(stop(&mut m), Outcome::StillReady { .. }));
    assert!(m.paused_us >= 500_000, "the disable waited one unit of 500 ms");
}

#[test]
fn a_failed_csts_read_during_a_wait_stops_the_sequence() {
    struct Flaky(Model, u32);
    impl Regs for Flaky {
        fn read(&mut self, offset: u32) -> Option<u32> { if offset == 0x1C { self.1 += 1; if self.1 > 2 { return None; } } self.0.read(offset) }
        fn write(&mut self, offset: u32, value: u32) -> Option<()> { self.0.write(offset, value) }
        fn pause(&mut self, us: u32) { self.0.pause(us) }
    }
    let mut f = Flaky(Model::enabled(0xFF), 0);
    assert_eq!(stop(&mut f), Outcome::Failed { at: 0x1C });
    assert_eq!(f.0.writes.len(), 1, "no disable written after a failed read");
}
