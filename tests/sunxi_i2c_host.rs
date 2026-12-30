//! sunxi_i2c (100004-MOB-0006) against a model of the Allwinner TWI as the H3 and H6 manuals and Linux's i2c-mv64xxx.c
//! describe `allwinner,sun6i-a31-i2c`: every step ends with IFLG and a status, the flag is cleared by writing 1, START,
//! a repeated START, the address, the bytes and STOP. Devices hang on the model's bus. Then the badges init gives the
//! clients (100004-KRN-0366): a `read` badge allows two shapes only, and a refused request touches no register. The
//! model is written from the manuals and Linux, not from a board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/sunxi_i2c_clients.rs"]
mod sunxi_i2c_clients;
#[path = "../sunxi_i2c/src/serve.rs"]
mod serve;
#[path = "../sunxi_i2c/src/twi.rs"]
mod twi;

use serve::Error;
use std::collections::HashMap;
use sunxi_i2c_clients as clients;
use twi::{Fault, Twi};

// The registers and bits as the manuals give them, apart from the driver's constants so that a wrong one shows.
const DATA: usize = 0x08;
const CNTR: usize = 0x0C;
const STAT: usize = 0x10;
const CCR: usize = 0x14;
const SRST: usize = 0x18;
const LCR: usize = 0x20;
const AAK: u32 = 0x04;
const IFLG: u32 = 0x08;
const STP: u32 = 0x10;
const STA: u32 = 0x20;
const BUS_EN: u32 = 0x40;

#[derive(Clone, Debug, PartialEq)]
enum Ev { Start, Restart, Addr(u8, bool), Wrote(u8), Read(u8, bool), Stop, Reset }

#[derive(Clone, Copy, PartialEq)]
enum Phase { Idle, Started, Writing, Reading }

/// A device: its registers behind a pointer that the first byte written sets, as an AXP's and most sensors' are.
struct Device { regs: [u8; 256], pointer: u8, nack_data_after: Option<usize>, written: usize }
impl Device {
    fn new(fill: &[(u8, u8)]) -> Self { let mut regs = [0u8; 256]; for &(r, v) in fill { regs[r as usize] = v; } Device { regs, pointer: 0, nack_data_after: None, written: 0 } }
}

struct Model {
    cntr: u32,
    stat: u32,
    data: u32,
    ccr: u32,
    phase: Phase,
    to: Option<u8>,
    first: bool,
    devices: HashMap<u8, Device>,
    events: Vec<Ev>,
    /// Register writes and reads, in order: any access counts.
    touched: usize,
    /// The step that never ends (its IFLG never rises): the n-th step from now.
    hang_at: Option<usize>,
    steps: usize,
    lose_arbitration: bool,
    clock: u64,
    /// The base of the TWI within the page lent.
    at: usize,
}

impl Model {
    fn new(at: usize) -> Self {
        let axp = Device::new(&[(0x03, 0x4B), (0x10, 0x1F), (0x13, 0x2A), (0x14, 0x3C), (0x15, 0x3C), (0x16, 0x0D), (0x17, 0x1C)]);
        let mut devices = HashMap::new();
        devices.insert(0x36, axp);
        Model { cntr: 0, stat: 0xF8, data: 0, ccr: 0, phase: Phase::Idle, to: None, first: true, devices, events: vec![], touched: 0, hang_at: None, steps: 0, lose_arbitration: false, clock: 0, at }
    }

    fn flag(&mut self, stat: u32) {
        self.steps += 1;
        self.stat = stat;
        if self.hang_at == Some(self.steps) { return; }
        self.cntr |= IFLG;
    }

    fn act(&mut self, v: u32) {
        if v & STP != 0 {
            if self.phase != Phase::Idle { self.events.push(Ev::Stop); }
            self.phase = Phase::Idle; self.to = None; self.first = true;
            self.cntr = v & !(STP | IFLG | STA); self.stat = 0xF8;
            return;
        }
        self.cntr = v & !IFLG;
        if v & STA != 0 {
            if self.lose_arbitration { self.flag(0x38); return; }
            let again = self.phase != Phase::Idle;
            self.events.push(if again { Ev::Restart } else { Ev::Start });
            self.phase = Phase::Started;
            self.cntr &= !STA;
            self.flag(if again { 0x10 } else { 0x08 });
            return;
        }
        match self.phase {
            Phase::Idle => {}
            Phase::Started => {
                let address = (self.data >> 1) as u8;
                let read = self.data & 1 == 1;
                self.events.push(Ev::Addr(address, read));
                let present = self.devices.contains_key(&address);
                self.to = present.then_some(address);
                self.first = true;
                self.phase = if read { Phase::Reading } else { Phase::Writing };
                self.flag(match (present, read) { (true, false) => 0x18, (false, false) => 0x20, (true, true) => 0x40, (false, true) => 0x48 });
            }
            Phase::Writing => {
                let byte = self.data as u8;
                self.events.push(Ev::Wrote(byte));
                let Some(d) = self.to.and_then(|a| self.devices.get_mut(&a)) else { self.flag(0x30); return };
                if d.nack_data_after.is_some_and(|n| d.written >= n) { self.flag(0x30); return; }
                if self.first { d.pointer = byte; } else { d.regs[d.pointer as usize] = byte; d.pointer = d.pointer.wrapping_add(1); }
                d.written += 1;
                self.first = false;
                self.flag(0x28);
            }
            Phase::Reading => {
                let ack = v & AAK != 0;
                let Some(d) = self.to.and_then(|a| self.devices.get_mut(&a)) else { self.flag(0x58); return };
                let byte = d.regs[d.pointer as usize];
                d.pointer = d.pointer.wrapping_add(1);
                self.data = byte as u32;
                self.events.push(Ev::Read(byte, ack));
                self.flag(if ack { 0x50 } else { 0x58 });
            }
        }
    }

    fn device(&self, address: u8) -> &Device { &self.devices[&address] }
}

impl twi::Regs for Model {
    fn read(&mut self, offset: usize) -> u32 {
        self.touched += 1;
        match offset.checked_sub(self.at) {
            Some(DATA) => self.data,
            Some(CNTR) => self.cntr,
            Some(STAT) => self.stat,
            Some(CCR) => self.ccr,
            Some(SRST) => 0,
            Some(LCR) => 0x30,
            _ => 0,
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.touched += 1;
        match offset.checked_sub(self.at) {
            Some(DATA) => self.data = value & 0xFF,
            Some(CCR) => self.ccr = value & 0x7F,
            Some(SRST) if value & 1 != 0 => { self.events.push(Ev::Reset); self.cntr = 0; self.stat = 0xF8; self.phase = Phase::Idle; self.hang_at = None; self.steps = 0; }
            // The flag holds the controller until it is cleared by a 1; a write without it changes only the enable.
            Some(CNTR) => { if self.cntr & IFLG != 0 && value & IFLG == 0 { self.cntr = (self.cntr & IFLG) | (value & !IFLG); } else { self.act(value); } }
            _ => {}
        }
    }
    fn now_ns(&mut self) -> u64 { self.clock += 1_000; self.clock }
}

const AT: usize = 0x400;
const BUS: u64 = clients::H616_R_I2C;

fn bus() -> Twi<Model> { Twi::new(Model::new(AT), AT, 100_000) }
fn idle(t: &Twi<Model>) { assert_eq!((t.regs.stat, t.regs.cntr & (IFLG | STA | STP), t.regs.cntr & BUS_EN), (0xF8, 0, BUS_EN), "not idle"); }

#[test]
fn reset_sets_100_khz_and_enables_the_bus() {
    let t = bus();
    assert_eq!(t.regs.ccr, 11 << 3 | 1, "24 MHz / (2^1 * 12 * 10)");
    assert_eq!(t.hz, 100_000);
    assert_eq!(t.regs.events, vec![Ev::Reset]);
    idle(&t);
    let (m, n) = twi::divider(400_000);
    assert_eq!(twi::rate(m, n), 400_000);
    assert!(twi::rate(twi::divider(30_000).0, twi::divider(30_000).1) <= 30_000);
}

#[test]
fn a_register_read_writes_its_selector_then_reads_after_a_repeated_start() {
    let mut t = bus();
    let mut id = [0u8; 1];
    t.transfer(0x36, &[0x03], &mut id).unwrap();
    assert_eq!(id, [0x4B]);
    assert_eq!(t.regs.events[1..], [Ev::Start, Ev::Addr(0x36, false), Ev::Wrote(0x03), Ev::Restart, Ev::Addr(0x36, true), Ev::Read(0x4B, false), Ev::Stop]);
    idle(&t);
}

#[test]
fn a_longer_read_acknowledges_all_but_the_last_byte() {
    let mut t = bus();
    let mut rails = [0u8; 8];
    t.transfer(0x36, &[0x10], &mut rails).unwrap();
    assert_eq!(rails, [0x1F, 0, 0, 0x2A, 0x3C, 0x3C, 0x0D, 0x1C]);
    let acks: Vec<bool> = t.regs.events.iter().filter_map(|e| if let Ev::Read(_, a) = e { Some(*a) } else { None }).collect();
    assert_eq!(acks, [true, true, true, true, true, true, true, false]);
    idle(&t);
}

#[test]
fn a_write_and_a_read_alone() {
    let mut t = bus();
    t.transfer(0x36, &[0x20, 0xAA, 0x55], &mut []).unwrap();
    assert_eq!(t.regs.device(0x36).regs[0x20..0x22], [0xAA, 0x55]);
    assert!(!t.regs.events.contains(&Ev::Restart));
    let mut b = [0u8; 2];
    t.transfer(0x36, &[], &mut b).unwrap();
    assert_eq!(b, [0, 0], "the pointer went on past 0x21");
    assert_eq!(t.regs.events[t.regs.events.len() - 5..], [Ev::Start, Ev::Addr(0x36, true), Ev::Read(0, true), Ev::Read(0, false), Ev::Stop][..]);
    idle(&t);
}

#[test]
fn no_device_is_an_address_nack_and_a_stop() {
    let mut t = bus();
    assert_eq!(t.transfer(0x68, &[0x75], &mut [0u8; 1]), Err(Fault::AddressNack));
    assert_eq!(t.regs.events[1..], [Ev::Start, Ev::Addr(0x68, false), Ev::Stop]);
    idle(&t);
}

#[test]
fn a_refused_byte_is_a_data_nack() {
    let mut t = bus();
    t.regs.devices.get_mut(&0x36).unwrap().nack_data_after = Some(1);
    assert_eq!(t.transfer(0x36, &[0x13, 0x00], &mut []), Err(Fault::DataNack));
    assert_eq!(*t.regs.events.last().unwrap(), Ev::Stop);
    assert_eq!(t.regs.device(0x36).regs[0x13], 0x2A, "nothing written");
    idle(&t);
}

#[test]
fn a_step_that_never_ends_times_out_and_leaves_the_controller_reset_and_idle() {
    let mut t = bus();
    t.regs.hang_at = Some(2);
    t.regs.steps = 0;
    assert_eq!(t.transfer(0x36, &[0x03], &mut [0u8; 1]), Err(Fault::Timeout));
    assert_eq!(t.regs.events.iter().filter(|e| **e == Ev::Reset).count(), 2, "reset at start and after the timeout");
    assert_eq!(t.regs.ccr, 11 << 3 | 1);
    idle(&t);
    let mut id = [0u8; 1];
    t.transfer(0x36, &[0x03], &mut id).unwrap();
    assert_eq!(id, [0x4B], "the bus works again");
}

#[test]
fn a_lost_arbitration_is_said() {
    let mut t = bus();
    t.regs.lose_arbitration = true;
    assert_eq!(t.transfer(0x36, &[0x03], &mut [0u8; 1]), Err(Fault::Arbitration));
    t.regs.lose_arbitration = false;
    idle(&t);
}

#[test]
fn the_scan_probes_as_i2cdetects_default() {
    let mut t = bus();
    t.regs.devices.insert(0x50, Device::new(&[]));
    let mut found = [0u8; 112];
    let (count, fault) = serve::scan(&mut t, &mut found);
    assert_eq!((&found[..count], fault), (&[0x36u8, 0x50][..], None));
    for address in 0x08..=0x77u8 {
        let reads = t.regs.events.iter().any(|e| *e == Ev::Addr(address, true));
        let writes = t.regs.events.iter().any(|e| *e == Ev::Addr(address, false));
        let expected = (0x30..=0x37).contains(&address) || (0x50..=0x5F).contains(&address);
        assert_eq!((reads, writes), (expected, !expected), "{:#04x}", address);
    }
    assert!(!t.regs.events.iter().any(|e| matches!(e, Ev::Wrote(_))), "a probe writes no byte");
    assert_eq!(t.regs.events.iter().filter(|e| **e == Ev::Stop).count(), 112);
    idle(&t);
}

#[test]
fn an_empty_bus_answers_nothing() {
    let mut t = bus();
    t.regs.devices.clear();
    let mut found = [0u8; 112];
    assert_eq!(serve::scan(&mut t, &mut found), (0, None));
}

// 100004-KRN-0366, condition 2: a `read` badge allows a read alone, or one register byte then a read.
#[test]
fn a_read_badge_allows_two_shapes_only() {
    let b = clients::BADGE_AXP313A;
    assert!(clients::allows(b, BUS, 0x36, 0, 1));
    assert!(clients::allows(b, BUS, 0x36, 1, 9));
    assert!(!clients::allows(b, BUS, 0x36, 1, 0), "a write alone");
    assert!(!clients::allows(b, BUS, 0x36, 2, 0), "a longer write");
    assert!(!clients::allows(b, BUS, 0x36, 2, 1), "a longer write then a read");
    assert!(!clients::allows(b, BUS, 0x36, 0, 0), "an empty probe");
    assert!(!clients::allows(b, BUS, 0x37, 1, 1), "another address");
    assert!(!clients::allows(b, clients::H5_TWI0, 0x36, 1, 1), "another bus");
    for badge in [0u16, 2, 3, u16::MAX] { assert!(!clients::allows(badge, BUS, 0x36, 1, 1), "badge {}", badge); }
}

#[test]
fn a_refused_transfer_touches_no_register() {
    let mut t = bus();
    let b = clients::BADGE_AXP313A;
    let mut out = [0u8; twi::MAX];
    let cases: [(u16, u64, u8, &[u8], usize, Error); 8] = [
        (b, BUS, 0x36, &[0x13], 0, Error::Denied),
        (b, BUS, 0x36, &[0x13, 0x2A], 0, Error::Denied),
        (b, BUS, 0x36, &[0x13, 0x2A], 1, Error::Denied),
        (b, BUS, 0x36, &[], 0, Error::Denied),
        (b, BUS, 0x34, &[0x03], 1, Error::Denied),
        (b, clients::H5_TWI0, 0x36, &[0x03], 1, Error::Denied),
        (0, BUS, 0x36, &[0x03], 1, Error::Denied),
        (b, BUS, 0x80, &[0x03], 1, Error::Invalid),
    ];
    for (badge, on, address, write, read, error) in cases {
        let before = t.regs.touched;
        assert_eq!(serve::transfer(&mut t, on, badge, address, write, read, &mut out), Err(error), "{:?}", (badge, on, address, write, read));
        assert_eq!(t.regs.touched, before, "a register touched for {:?}", (badge, address, write, read));
    }
    assert_eq!(serve::transfer(&mut t, BUS, b, 0x36, &[0x03], twi::MAX + 1, &mut out), Err(Error::Invalid));
    assert_eq!(t.regs.device(0x36).regs[0x13], 0x2A);
}

#[test]
fn an_allowed_transfer_is_served() {
    let mut t = bus();
    let mut out = [0u8; twi::MAX];
    assert_eq!(serve::transfer(&mut t, BUS, clients::BADGE_AXP313A, 0x36, &[0x03], 1, &mut out), Ok(1));
    assert_eq!(out[0], 0x4B);
    assert_eq!(serve::transfer(&mut t, BUS, clients::BADGE_AXP313A, 0x36, &[0x13], 5, &mut out), Ok(5));
    assert_eq!(out[..5], [0x2A, 0x3C, 0x3C, 0x0D, 0x1C]);
    t.regs.devices.clear();
    assert_eq!(serve::transfer(&mut t, BUS, clients::BADGE_AXP313A, 0x36, &[0x03], 1, &mut out), Err(Error::AddressNack));
    idle(&t);
}

#[path = "../gy521/src/chip.rs"]
mod gy521;

#[test]
fn gy521_is_confined_to_its_bus_address_and_registers() {
    let mut t = bus();
    let mut out = [0; twi::MAX];
    let b = clients::BADGE_GY521;
    let h5 = clients::H5_TWI0;
    let a = clients::GY521_ADDRESS;
    t.regs.devices.insert(a, Device::new(&[(0x75, 0x68), (0x6b, 0x40)]));
    let before = t.regs.touched;
    for (base, address, write, read) in [
        (BUS, a, &[0x75][..], 1), (h5, 0x69, &[0x75], 1), (h5, a, &[], 0), (h5, a, &[], 1),
        (h5, a, &[0x75], 2), (h5, a, &[0x3b], 13), (h5, a, &[0x3b], 15),
        (h5, a, &[0x6b, 0x80], 0), (h5, a, &[0x6b, 0], 1), (h5, a, &[0x6c, 0], 0),
    ] {
        assert_eq!(serve::transfer(&mut t, base, b, address, write, read, &mut out), Err(serve::Error::Denied));
    }
    assert_eq!(before, t.regs.touched);
    for (write, n) in [(&[0x75][..], 1), (&[0x6b], 1), (&[0x6b, 0], 0), (&[0x3b], 14), (&[0x6b, 64], 0)] {
        assert_eq!(serve::transfer(&mut t, h5, b, a, write, n, &mut out), Ok(n));
    }
    assert_eq!(t.regs.device(a).regs[0x6b], 0x40);
}

#[derive(Default)]
struct Sensor {
    id: u8, power: u8, writes: Vec<u8>, frames: usize, fault: Option<u8>, pauses: Vec<usize>,
}

impl gy521::Bus for Sensor {
    type Error = u8;
    fn transfer(&mut self, cmd: &[u8], out: &mut [u8]) -> Result<(), u8> {
        assert!(clients::gy521(cmd, out.len()));
        match cmd {
            [0x75] => out[0] = self.id,
            [0x6b] => out[0] = self.power,
            [0x6b, value] => {
                self.writes.push(*value);
                self.power = *value;
                if self.fault == Some(*value) { return Err(*value); }
            }
            [0x3b] => {
                assert_eq!(self.power, 0);
                if self.fault == Some(0x3b) { return Err(0x3b); }
                self.frames += 1;
                out.copy_from_slice(&[0x80, 0, 0xff, 0xff, 0, self.frames as u8, 0x12, 0x34, 0, 1, 0x7f, 0xff, 0xfe, 0xff]);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    fn pause(&mut self, ms: usize) { self.pauses.push(ms); }
}

#[test]
fn a_wrong_identity_or_an_unexpected_configuration_gets_no_write() {
    let mut s = Sensor::default();
    assert_eq!(gy521::measure(&mut s, |_| panic!()), Err(gy521::Error::Identity(0)));
    s.id = 0x68;
    s.power = 0x41;
    assert_eq!(gy521::measure(&mut s, |_| panic!()), Err(gy521::Error::Power(0x41)));
    assert!(s.writes.is_empty());
}

#[test]
fn signed_samples_share_a_burst_skip_temperature_and_keep_power_state() {
    for power in [0, 0x40] {
        let mut s = Sensor { id: 0x68, power, ..Sensor::default() };
        let mut frames = Vec::new();
        gy521::measure(&mut s, |v| frames.push(v)).unwrap();
        assert_eq!(frames.len(), 16);
        assert_eq!(frames[0].acceleration, [-32768, -1, 1]);
        assert_eq!(frames[15].acceleration[2], 16);
        assert_eq!(frames[0].gyro, [1, 32767, -257]);
        assert_eq!(s.power, power);
        assert_eq!(s.pauses.iter().filter(|&&v| v == 250).count(), 15);
        if power == 0 { assert!(s.writes.is_empty()); }
        else { assert_eq!(s.writes, [0, 64]); assert_eq!(s.pauses[0], 150); }
    }
}

#[test]
fn restore_is_attempted_even_after_a_failed_wake_or_burst() {
    for fault in [0, 0x3b, 0x40] {
        let mut s = Sensor { id: 0x68, power: 0x40, fault: Some(fault), ..Sensor::default() };
        let expected = if fault == 64 { gy521::Error::Restore(fault) } else { gy521::Error::Bus(fault) };
        assert_eq!(gy521::measure(&mut s, |_| {}), Err(expected));
        assert_eq!(s.writes, [0, 64]);
    }
}
