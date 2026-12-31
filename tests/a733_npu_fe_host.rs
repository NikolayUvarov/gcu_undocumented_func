//! The A733 NPU's front end on a register model: one job, its event, deadline, fault, cancel, reset and quarantine (178-DRV-0154).
#[path = "../a733_npu/src/fe.rs"] mod fe;
#[allow(dead_code)]
#[path = "../a733_npu/src/mmu.rs"] mod mmu;
use fe::{Engine, Outcome, Refused, State};
use std::collections::HashMap;

// A core that raises a started job's event (or `fault`) at the `run`th acknowledge read after the start, never when
// `hang`; `late` delivers an event after a reset finished, at the first read past the reset's own.
#[derive(Default)]
struct Vip { regs: HashMap<usize, u32>, writes: Vec<(usize, u32)>, pending: u32, left: Option<u32>, late_in: Option<u32>,
    run: u32, hang: bool, fault: u32, stuck_reset: bool, late: bool, resets: u32 }
impl fe::Registers for Vip {
    fn read(&mut self, offset: usize) -> u32 {
        match offset {
            fe::IRQ_ACK => {
                if let Some(n) = self.left { if n == 0 { self.left = None; self.pending |= if self.fault != 0 { self.fault } else { 1 << fe::EVENT_ID }; } else { self.left = Some(n - 1); } }
                if let Some(n) = self.late_in { if n == 0 { self.late_in = None; self.pending |= 1 << fe::EVENT_ID; } else { self.late_in = Some(n - 1); } }
                std::mem::take(&mut self.pending)
            }
            fe::IDLE => if self.stuck_reset { 0x7fff_fffe } else { fe::IDLE_ALL },
            fe::CLOCK => self.regs.get(&fe::CLOCK).copied().unwrap_or(0) | if self.stuck_reset { 0 } else { 0x3_0000 },
            o => self.regs.get(&o).copied().unwrap_or(0),
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.writes.push((offset, value));
        self.regs.insert(offset, value);
        if offset == fe::CMD_CONTROL && value & 0x1_0000 != 0 && !self.hang && self.regs[&fe::CMD_ADDRESS] != TABLES.flush { self.left = Some(self.run); }
        if offset == fe::SOFT_RESET && value == 0 && !self.stuck_reset {
            self.resets += 1; self.left = None; self.pending = 0;
            self.regs.remove(&fe::MMU_CONTROL);
            if std::mem::take(&mut self.late) { self.late_in = Some(1); }
        }
    }
    fn delay_us(&mut self, _: u32) {}
}
fn vip(run: u32) -> Vip { Vip { run, ..Vip::default() } }
const TABLES: mmu::Tables = mmu::Tables { descriptor: 0x0500_0111, flush: 0x5001_0000 };
// A core behind its page tables and the engine that put it there, the writes so far forgotten.
fn ready(run: u32) -> (Vip, Engine) {
    let (mut v, mut e) = (vip(run), Engine::new(TABLES));
    assert_eq!(e.init(&mut v), Ok(fe::IDLE_ALL));
    v.writes.clear();
    (v, e)
}

#[test]
fn commands_are_vipcores_encodings() {
    assert_eq!(fe::end(), [0x1000_0000, 0]);
    assert_eq!(fe::wait(1600), [0x3800_0640, 0]);
    assert_eq!(fe::link(0x1000, 0x1234_5000), [0x4000_0200, 0x1234_5000]);
    assert_eq!(fe::event(4), [0x0801_0e01, 0x44]);
    assert_eq!(fe::TAIL, [0x0801_0e02, 0x3000_0701, 0x4800_0000, 0x3000_0701, 0x0801_0e03, 0xc23, 0x0801_0e01, 0x44, 0x1000_0000, 0]);
}

#[test]
fn a_job_starts_at_its_address_and_ends_at_its_event() {
    let (mut v, mut e) = ready(2);
    assert_eq!(e.submit(&mut v, 0x4000_0000, 0x40, 0, 100), Ok(1));
    assert_eq!(&v.writes[v.writes.len() - 3..], &[(fe::IRQ_ENABLE, !0), (fe::CMD_ADDRESS, 0x4000_0000), (fe::CMD_CONTROL, 0x0001_0008)]);
    assert_eq!(e.submit(&mut v, 0x4000_1000, 0x40, 0, 100), Err(Refused::Busy));
    assert_eq!(e.check(&mut v, 1), Outcome::Pending);
    assert_eq!(e.check(&mut v, 2), Outcome::Pending);
    assert_eq!(e.check(&mut v, 3), Outcome::Done(1));
    assert_eq!(e.state, State::Idle);
    assert_eq!(e.submit(&mut v, 0x4000_1000, 0x40, 3, 100), Ok(2));
}

#[test]
fn addresses_and_lengths_the_front_end_cannot_take_are_refused() {
    let (mut v, mut e) = ready(0);
    for (address, bytes, why) in [(0, 0x40, Refused::Address), (0x4000_0004, 0x40, Refused::Address), (0xffff_ffc0, 0x80, Refused::Address),
        (0x1_0000_0000, 0x40, Refused::Address), (0x4000_0000, 32, Refused::Length), (0x4000_0000, 0x44, Refused::Length),
        (0x4000_0000, fe::PREFETCH_MAX + 8, Refused::Length)] {
        assert_eq!(e.submit(&mut v, address, bytes, 0, 100), Err(why), "{address:#x} {bytes:#x}");
    }
    assert!(v.writes.is_empty());
    assert_eq!(e.submit(&mut v, 0xffff_ffc0, 0x40, 0, 100), Ok(1));
}

#[test]
fn a_missed_deadline_resets_the_core_and_the_next_job_runs() {
    let (mut v, mut e) = ready(0);
    v.hang = true;
    let g = e.submit(&mut v, 0x4000_0000, 0x40, 0, 100).unwrap();
    assert_eq!(e.check(&mut v, 99), Outcome::Pending);
    assert_eq!(e.check(&mut v, 100), Outcome::Reset { generation: g, faults: 0 });
    assert_eq!(v.resets, 2);
    v.hang = false;
    e.init(&mut v).unwrap();
    let next = e.submit(&mut v, 0x4000_0000, 0x40, 101, 100).unwrap();
    assert!(next > g + 1);
    assert_eq!(e.check(&mut v, 102), Outcome::Done(next));
}

#[test]
fn a_late_event_after_a_reset_is_no_jobs_result() {
    let (mut v, mut e) = ready(0);
    v.hang = true;
    let g = e.submit(&mut v, 0x4000_0000, 0x40, 0, 10).unwrap();
    v.late = true;
    assert_eq!(e.check(&mut v, 10), Outcome::Reset { generation: g, faults: 0 });
    assert_eq!(e.check(&mut v, 11), Outcome::Stale(1 << fe::EVENT_ID));
    v.hang = false;
    e.init(&mut v).unwrap();
    let next = e.submit(&mut v, 0x4000_0000, 0x40, 12, 10).unwrap();
    assert_eq!(e.check(&mut v, 12), Outcome::Done(next));
}

#[test]
fn a_fault_or_a_cancel_resets_before_any_result() {
    let (mut v, mut e) = ready(0);
    v.fault = fe::MMU_FAULT;
    v.regs.insert(fe::MMU_STATUS, 2); v.regs.insert(fe::MMU_ADDRESS, 0x5000_2040);
    let g = e.submit(&mut v, 0x4000_0000, 0x40, 0, 100).unwrap();
    assert_eq!(e.check(&mut v, 1), Outcome::Reset { generation: g, faults: fe::MMU_FAULT });
    assert_eq!(e.refused, Some((2, 0x5000_2040)), "why and where, read before the reset");
    e.init(&mut v).unwrap();
    v.fault = 0; v.hang = true;
    let g = e.submit(&mut v, 0x4000_0000, 0x40, 2, 100).unwrap();
    assert_eq!(e.cancel(&mut v), Outcome::Reset { generation: g, faults: 0 });
    assert_eq!(e.state, State::Idle);
}

#[test]
fn a_core_that_does_not_come_back_is_quarantined_for_good() {
    let (mut v, mut e) = ready(0);
    v.hang = true; v.stuck_reset = true;
    e.submit(&mut v, 0x4000_0000, 0x40, 0, 5).unwrap();
    assert_eq!(e.check(&mut v, 5), Outcome::Quarantined("RESET DID NOT COMPLETE"));
    assert_eq!(v.writes.iter().filter(|w| **w == (fe::SOFT_RESET, 1)).count(), 10);
    assert_eq!(e.submit(&mut v, 0x4000_0000, 0x40, 6, 5), Err(Refused::Quarantined("RESET DID NOT COMPLETE")));
    assert_eq!(e.check(&mut v, 7), Outcome::Quarantined("RESET DID NOT COMPLETE"));
}

#[test]
fn the_reset_is_vipcores_sequence() {
    let (mut v, mut e) = ready(0);
    assert_eq!(e.reset(&mut v), Ok(()));
    let pass = [(0x104, 0), (0x10c, 0x015a_0881), (0x10c, 0x015a_0880), (0, 0x0007_0b00), (0, 0x0007_0900), (0, 0x000f_0900),
        (fe::SOFT_RESET, 1), (fe::SOFT_RESET, 0), (0, 0x0007_0900)];
    let mut want = vec![(0, 0x0007_0900)];
    want.extend(pass); want.extend(pass);
    want.extend([(0x55c, 0x00ff_ffff), (0x90, 0)]);
    assert_eq!(v.writes, want);
}

#[test]
fn init_is_vipcores_with_the_page_tables() {
    let (mut v, mut e) = (vip(0), Engine::new(TABLES));
    v.regs.insert(0x10c, 0x015a_0880); v.regs.insert(0x090, 0x0000_0001); v.regs.insert(0x414, 0x0000_0041);
    assert_eq!(e.init(&mut v), Ok(fe::IDLE_ALL));
    assert_eq!(v.writes, [(0, 0x0007_0900), (0, 0x0007_0100), (fe::SOFT_RESET, 2), (0x3c, !0), (0x3c, 0), (0x100, 0x0014_0021),
        (0x3b4, TABLES.descriptor), (0x388, 0x21), (0x104, 0), (0x10c, 0x015a_0880), (0x90, 0x41), (0x414, 0x40), (fe::IRQ_ENABLE, !0),
        (fe::CMD_ADDRESS, TABLES.flush), (fe::CMD_CONTROL, 0x0001_0004)]);
}

#[test]
fn no_job_starts_unless_the_page_tables_are_on() {
    let (mut v, mut e) = (vip(0), Engine::new(TABLES));
    assert_eq!(e.submit(&mut v, 0x4000_0000, 0x40, 0, 100), Err(Refused::Unconfined));
    assert!(v.writes.is_empty());
    e.init(&mut v).unwrap();
    assert_eq!(e.submit(&mut v, 0x4000_0000, 0x40, 0, 100), Ok(1));
    assert_eq!(e.check(&mut v, 0), Outcome::Done(1));
    // A reset turns them off: the next job waits for init.
    e.reset(&mut v).unwrap();
    assert_eq!(e.submit(&mut v, 0x4000_0000, 0x40, 1, 100), Err(Refused::Unconfined));
    // A core that does not go idle after its flush, or does not take the tables, is not initialised.
    v.stuck_reset = true;
    assert_eq!(e.init(&mut v), Err("NOT IDLE AFTER INIT"));
}

#[test]
fn the_hang_never_reaches_an_event() {
    assert_eq!(fe::hang(0x4000_0800), [0x3800_0640, 0, 0x4000_0002, 0x4000_0800]);
}
