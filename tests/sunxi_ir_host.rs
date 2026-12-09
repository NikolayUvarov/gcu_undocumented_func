//! sunxi_ir (100004-DRV-0124) against a model of the Allwinner CIR receiver (H5 manual v1.0, 9.4) that samples a line
//! at its sample clock, drops pulses of its noise threshold, ends a packet after its idle threshold and run-length codes
//! the levels into a 64-byte FIFO that overruns: the receiver's start, NEC (with its extended and 32-bit forms and its
//! repeat code), RC-5 and RC-6 frames from synthetic pulse trains, timing within and beyond a remote's tolerance, a FIFO
//! overrun, packet ends with and without the trailing space, a held key's repeats, the keys a code names (the protocols'
//! own command sets, data/input/ir.conf) and their event words through the shared PS/2 decoder, volume up, volume down and
//! mute as ABI 44's key codes (100004-KRN-0322), and a code's address and command for the log. Also the H5's tree: the
//! CIR's node, disabled, the page it shares with R_PIO, and init's clock, reset and pin writes. The model is written from
//! the manual and the protocols, not from the hardware: it says nothing of a board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../sunxi_ir/src/cir.rs"]
mod cir;
#[path = "../sunxi_ir/src/decode.rs"]
mod decode;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../sunxi_ir/src/keymap.rs"]
mod keymap;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../common/nodes.rs"]
mod nodes;
#[path = "../sunxi_ir/src/receiver.rs"]
mod receiver;

use cir::{Block, Cir, Fault, Timing};
use decode::{Code, Decoded, Frame, Level, Protocol};
use keymap::{Act, Key, Keymap, Out, Presses, Said};
use receiver::{Event, Receiver};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

// The CIR as the H5 manual's 9.4 gives it, apart from the driver's constants so that a wrong one shows.
mod hw {
    pub const CTL: usize = 0x00;
    pub const RXCTL: usize = 0x10;
    pub const RXFIFO: usize = 0x20;
    pub const RXINT: usize = 0x2C;
    pub const RXSTA: usize = 0x30;
    pub const CONFIG: usize = 0x34;
    pub const GEN: u32 = 1 << 0;
    pub const RXEN: u32 = 1 << 1;
    pub const MODE_CIR: u32 = 0b11 << 4;
    pub const RPPI: u32 = 1 << 2;
    pub const ROI: u32 = 1 << 0;
    pub const RPE: u32 = 1 << 1;
    pub const RA: u32 = 1 << 4;
    pub const BUSY: u32 = 1 << 7;
    pub const CONFIG_RESET: u32 = 0x0000_1828;
    pub const RXCTL_RESET: u32 = 0x0000_0004;
    pub const FIFO: usize = 64;
    /// The registers of the CIR's 1 KiB in its page; R_TWI, R_UART and R_PIO follow at 0x400, 0x800 and 0xC00.
    pub const CIR_BYTES: usize = 0x400;
}

// The line's levels in µs: a burst of the carrier (true) or none.
type Wave = Vec<(bool, u32)>;

// How the model ends a packet: whether the level that ended it was put in the FIFO (in 128-sample bytes as it went), and
// whether it raises RPE; and an idle threshold of its own in place of ITHR's, for a reading of the manual other than ours.
#[derive(Clone, Copy)]
struct Ending { trailing: bool, rpe: bool, idle_samples: Option<u32> }
const RECORDED: Ending = Ending { trailing: true, rpe: true, idle_samples: None };

struct Model {
    clocked: bool,
    ctl: u32, rxctl: u32, rxint: u32, config: u32, flags: u32,
    fifo: VecDeque<u8>,
    clock_hz: u64,
    // The line: (a burst?, from, to) in ps, after which it is idle.
    wave: Vec<(bool, u64, u64)>, cursor: usize,
    now_ps: u64, next_sample_ps: u64,
    // The sampler: receiving, its level, the samples of it not yet in the FIFO and in all, a new level's samples so far.
    active: bool, level: bool, unsent: u32, total: u32, pending: u32,
    ending: Ending,
    idle_at_ps: Vec<u64>,
    accessed: Vec<usize>,
    writes: Vec<(usize, u32)>,
}

impl Model {
    fn new(clock_hz: u64) -> Model {
        Model { clocked: true, ctl: 0, rxctl: hw::RXCTL_RESET, rxint: 0, config: hw::CONFIG_RESET, flags: 0, fifo: VecDeque::new(), clock_hz,
                wave: Vec::new(), cursor: 0, now_ps: 0, next_sample_ps: 0, active: false, level: false, unsent: 0, total: 0, pending: 0,
                ending: RECORDED, idle_at_ps: Vec::new(), accessed: Vec::new(), writes: Vec::new() }
    }

    fn receiving(&self) -> bool { self.clocked && self.ctl & (hw::GEN | hw::RXEN) == hw::GEN | hw::RXEN && self.ctl & hw::MODE_CIR == hw::MODE_CIR }

    fn sample_ps(&self) -> u64 {
        let divider = match (self.config >> 24 & 1, self.config & 3) { (0, 0) => 64, (0, 1) => 128, (0, 2) => 256, (0, 3) => 512, _ => 1 };
        divider * 1_000_000_000_000 / self.clock_hz
    }

    // The levels after what was played, from now at the earliest.
    fn play(&mut self, levels: &[(bool, u32)]) {
        let mut at = self.wave.last().map_or(self.now_ps, |w| w.2).max(self.now_ps);
        for &(mark, us) in levels { let end = at + us as u64 * 1_000_000; self.wave.push((mark, at, end)); at = end; }
    }
    fn idle(&mut self, us: u32) { self.play(&[(false, us)]); }

    fn mark_at(&mut self, t: u64) -> bool {
        while self.cursor < self.wave.len() && self.wave[self.cursor].2 <= t { self.cursor += 1; }
        self.wave.get(self.cursor).is_some_and(|w| w.1 <= t && w.0)
    }

    fn push(&mut self, byte: u8) {
        if self.fifo.len() == hw::FIFO { self.flags |= hw::ROI; return; }
        self.fifo.push_back(byte);
        if self.fifo.len() > (self.rxint >> 8 & 0x3F) as usize { self.flags |= hw::RA; }
    }

    // The level's samples not yet sent: as bytes of 128 at most, the level in bit 7, the length less one below.
    fn send(&mut self, all: bool) {
        while self.unsent >= 128 && (all || self.ending.trailing) { self.push((self.level as u8) << 7 | 127); self.unsent -= 128; }
        if all && self.unsent > 0 { self.push((self.level as u8) << 7 | (self.unsent - 1) as u8); self.unsent = 0; }
    }

    fn sample(&mut self, mark: bool) {
        // The receiver's input is the module's output, low during a burst; RPPI inverts it.
        let value = if self.rxctl & hw::RPPI != 0 { mark } else { !mark };
        let (nthr, ithr) = (self.config >> 2 & 0x3F, self.config >> 8 & 0xFF);
        if !self.active {
            if value { self.active = true; self.level = true; self.unsent = 1; self.total = 1; self.pending = 0; }
            return;
        }
        if value != self.level {
            self.pending += 1;
            // A pulse of NTHR samples or fewer is noise; a longer one starts a level.
            if self.pending > nthr { self.send(true); self.level = value; self.unsent = self.pending; self.total = self.pending; self.pending = 0; }
        } else {
            self.unsent += self.pending + 1; self.total += self.pending + 1; self.pending = 0;
            if self.ending.trailing { self.send(false); }
        }
        if self.total >= self.ending.idle_samples.unwrap_or((ithr + 1) * 128) {
            if self.ending.trailing { self.send(false); }
            self.active = false; self.unsent = 0; self.pending = 0;
            if self.ending.rpe { self.flags |= hw::RPE; }
            self.idle_at_ps.push(self.next_sample_ps);
        }
    }

    fn advance_ps(&mut self, ps: u64) {
        let end = self.now_ps + ps;
        while self.next_sample_ps <= end {
            let t = self.next_sample_ps;
            if self.receiving() { let mark = self.mark_at(t); self.sample(mark); }
            self.next_sample_ps += self.sample_ps();
        }
        self.now_ps = end;
    }

    fn read(&mut self, offset: usize) -> u32 {
        self.accessed.push(offset);
        if !self.clocked { return 0; }
        match offset {
            hw::CTL => self.ctl, hw::RXCTL => self.rxctl, hw::RXINT => self.rxint, hw::CONFIG => self.config,
            hw::RXSTA => (self.fifo.len() as u32) << 8 | if self.active { hw::BUSY } else { 0 } | self.flags,
            _ => 0,
        }
    }

    fn write(&mut self, offset: usize, value: u32) {
        self.accessed.push(offset);
        self.writes.push((offset, value));
        if !self.clocked { return; }
        match offset {
            hw::CTL => {
                self.ctl = value & 0x133;
                // A disable on GEN flushes the FIFO.
                if value & hw::GEN == 0 { self.fifo.clear(); self.active = false; }
            }
            hw::RXCTL => self.rxctl = value & hw::RPPI,
            hw::RXINT => self.rxint = value & 0x3F33,
            hw::RXSTA => self.flags &= !(value & (hw::ROI | hw::RPE | hw::RA)),
            hw::CONFIG => self.config = value & 0x01FF_FFFF,
            _ => {}
        }
    }

    fn pop(&mut self) -> u8 {
        self.accessed.push(hw::RXFIFO);
        if !self.clocked { return 0; }
        self.fifo.pop_front().unwrap_or(0)
    }
}

struct Probe(Rc<RefCell<Model>>);
impl cir::Bus for Probe {
    fn read(&mut self, offset: usize) -> u32 { self.0.borrow_mut().read(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.borrow_mut().write(offset, value) }
    fn pop(&mut self) -> u8 { self.0.borrow_mut().pop() }
}

// What a poll handed on, each frame decoded.
#[derive(Clone, Debug, PartialEq)]
enum Got { Decoded(Decoded), Undecoded(Vec<Level>), TooLong(usize), Overrun }

struct Rig { model: Rc<RefCell<Model>>, rx: Receiver<Probe>, now_ms: u64 }

impl Rig {
    fn new(model: Model, timing: Timing) -> Rig {
        let model = Rc::new(RefCell::new(model));
        let cir = Cir::start(Probe(model.clone()), timing).expect("started");
        Rig { model, rx: Receiver::new(cir), now_ms: 0 }
    }
    fn at(clock_hz: u32) -> Rig { Rig::new(Model::new(clock_hz as u64), Timing::for_clock(clock_hz).unwrap()) }
    fn play(&self, wave: &[(bool, u32)]) { self.model.borrow_mut().play(wave); }
    fn idle(&self, us: u32) { self.model.borrow_mut().idle(us); }
    // `ms` of time, a poll each `every` ms.
    fn run(&mut self, ms: u64, every: u64) -> Vec<Got> {
        let mut got = Vec::new();
        let end = self.now_ms + ms;
        while self.now_ms < end {
            self.now_ms += every;
            self.model.borrow_mut().advance_ps(every * 1_000_000_000);
            self.rx.poll(self.now_ms, &mut |event| got.push(match event {
                Event::Frame(Frame::Levels(levels)) => decode::decode(levels).map_or_else(|| Got::Undecoded(levels.to_vec()), Got::Decoded),
                Event::Frame(Frame::TooLong(n)) => Got::TooLong(n),
                Event::Overrun => Got::Overrun,
            }));
        }
        got
    }
}

fn code(protocol: Protocol, scancode: u32, toggle: Option<bool>) -> Got { Got::Decoded(Decoded::Code(Code { protocol, scancode, toggle })) }

// Synthetic pulse trains, from the protocols' timing.
fn nec_bytes(bytes: [u8; 4], scale: f64) -> Wave {
    let s = |us: f64| (us * scale).round() as u32;
    let bits = u32::from_le_bytes(bytes);
    let mut wave = vec![(true, s(9000.0)), (false, s(4500.0))];
    for i in 0..32 { wave.push((true, s(562.5))); wave.push((false, s(if bits >> i & 1 == 1 { 1687.5 } else { 562.5 }))); }
    wave.push((true, s(562.5)));
    wave
}
fn nec(address: u8, command: u8) -> Wave { nec_bytes([address, !address, command, !command], 1.0) }
fn nec_repeat() -> Wave { vec![(true, 9000), (false, 2250), (true, 563)] }

// Halves joined where a level goes on, and the idle line before the first burst dropped.
fn joined(halves: &[(bool, u32)]) -> Wave {
    let mut wave: Wave = Vec::new();
    for &(mark, us) in halves.iter().skip_while(|h| !h.0) {
        match wave.last_mut() { Some(last) if last.0 == mark => last.1 += us, _ => wave.push((mark, us)) }
    }
    wave
}
fn rc5(field: bool, toggle: bool, address: u32, command: u32) -> Wave {
    let bits = 1 << 13 | (field as u32) << 12 | (toggle as u32) << 11 | (address & 0x1F) << 6 | command & 0x3F;
    let halves: Wave = (0..14).rev().flat_map(|b| if bits >> b & 1 == 1 { [(false, 889), (true, 889)] } else { [(true, 889), (false, 889)] }).collect();
    joined(&halves)
}
fn rc6(mode: u32, trailer: bool, data: u64, bits: u32) -> Wave {
    let mut halves = vec![(true, 2666), (false, 889), (true, 444), (false, 444)];
    for b in (0..3).rev() { let one = mode >> b & 1 == 1; halves.push((one, 444)); halves.push((!one, 444)); }
    halves.push((trailer, 889)); halves.push((!trailer, 889));
    for b in (0..bits).rev() { let one = data >> b & 1 == 1; halves.push((one, 444)); halves.push((!one, 444)); }
    joined(&halves)
}
// A frame's levels as the assembler hands them on: without the trailing space.
fn levels(wave: &[(bool, u32)]) -> Vec<Level> {
    let mut levels: Vec<Level> = wave.iter().map(|&(mark, us)| Level { mark, us }).collect();
    while levels.last().is_some_and(|l| !l.mark) { levels.pop(); }
    levels
}
// As a receiver gives it: bursts `us` longer, spaces as much shorter.
fn distorted(wave: &[(bool, u32)], us: u32) -> Wave { wave.iter().map(|&(m, d)| (m, if m { d + us } else { d - us })).collect() }
fn scaled(wave: &[(bool, u32)], scale: f64) -> Wave { wave.iter().map(|&(m, us)| (m, (us as f64 * scale).round() as u32)).collect() }

#[test]
fn nec_frames_decode_as_nec_extended_nec_and_nec32() {
    let decoded = |bytes| decode::decode(&levels(&nec_bytes(bytes, 1.0)));
    let code = |protocol, scancode| Some(Decoded::Code(Code { protocol, scancode, toggle: None }));
    assert_eq!(decoded([0x00, 0xFF, 0x18, 0xE7]), code(Protocol::Nec, 0x0018));
    assert_eq!(decoded([0x86, 0x79, 0x0A, 0xF5]), code(Protocol::Nec, 0x860A));
    // A 16-bit address, its low byte sent first; the command still with its inverse.
    assert_eq!(decoded([0x34, 0x12, 0x18, 0xE7]), code(Protocol::NecX, 0x34_1218));
    // No inverse of the command: all 32 bits.
    assert_eq!(decoded([0x34, 0x12, 0x18, 0x18]), code(Protocol::Nec32, 0x1234_1818));
    assert_eq!(decode::decode(&levels(&nec_repeat())), Some(Decoded::Repeat));
}

#[test]
fn nec_timing_within_a_remote_s_tolerance_decodes_and_beyond_it_is_refused() {
    let frame = nec(0x00, 0x18);
    for scale in [0.85, 0.9, 1.1, 1.15] { assert_eq!(decode::nec(&levels(&scaled(&frame, scale))), decode::nec(&levels(&frame)), "scale {}", scale); }
    for scale in [0.6, 1.5] { assert_eq!(decode::nec(&levels(&scaled(&frame, scale))), None, "scale {}", scale); }
    assert_eq!(decode::nec(&levels(&distorted(&frame, 120))), decode::nec(&levels(&frame)));
    // A space between a 0's and a 1's.
    let mut odd = frame.clone(); odd[5].1 = 1100;
    assert_eq!(decode::nec(&levels(&odd)), None);
    // A burst too long for a bit.
    let mut long = frame.clone(); long[10].1 = 1200;
    assert_eq!(decode::nec(&levels(&long)), None);
    // 31 bits; no closing burst.
    let short: Wave = frame[..frame.len() - 3].iter().copied().chain([(true, 563)]).collect();
    assert_eq!(decode::nec(&levels(&short)), None);
    assert_eq!(decode::nec(&levels(&frame[..frame.len() - 1])), None);
    let mut tail = frame.clone(); tail.last_mut().unwrap().1 = 3000;
    assert_eq!(decode::nec(&levels(&tail)), None);
    // A leader of 6 ms; a repeat's space after a frame's leader.
    let mut leader = frame.clone(); leader[0].1 = 6000;
    assert_eq!(decode::nec(&levels(&leader)), None);
    assert_eq!(decode::nec(&levels(&[(true, 9000), (false, 3200), (true, 563)])), None);
}

#[test]
fn rc5_frames_decode_with_their_field_toggle_address_and_command() {
    let rc5_code = |scancode, toggle| Some(Decoded::Code(Code { protocol: Protocol::Rc5, scancode, toggle: Some(toggle) }));
    // Volume up of system 0; the same with the toggle flipped.
    assert_eq!(decode::decode(&levels(&rc5(true, false, 0, 16))), rc5_code(0x0010, false));
    assert_eq!(decode::decode(&levels(&rc5(true, true, 0, 16))), rc5_code(0x0010, true));
    // The field bit 0: commands 64-127 (cursor up is 80).
    assert_eq!(decode::decode(&levels(&rc5(false, false, 0, 80 - 64))), rc5_code(0x0050, false));
    // A last bit of 0 ends with a space, which the gap takes; of 1, with a burst.
    assert_eq!(decode::decode(&levels(&rc5(true, true, 0x1F, 0x3E))), rc5_code(0x1F3E, true));
    assert_eq!(decode::decode(&levels(&rc5(true, true, 0x15, 0x2B))), rc5_code(0x152B, true));
    for scale in [0.8, 1.2] { assert_eq!(decode::rc5(&levels(&scaled(&rc5(true, false, 5, 33), scale))), rc5_code(0x0521, false), "scale {}", scale); }
    assert_eq!(decode::rc5(&levels(&distorted(&rc5(true, false, 5, 33), 120))), rc5_code(0x0521, false));
    assert_eq!(decode::rc5(&levels(&scaled(&rc5(true, false, 5, 33), 1.5))), None);
    // A level of three half-bits is no Manchester code; one of one and a half, neither one nor two.
    let mut bad = rc5(true, false, 5, 33); bad[2].1 = 3 * 889;
    assert_eq!(decode::rc5(&levels(&bad)), None);
    let frame = rc5(true, false, 5, 33);
    let at = frame.iter().position(|l| l.1 == 889).unwrap();
    let mut between = frame.clone(); between[at].1 = 1333;
    assert_eq!(decode::rc5(&levels(&between)), None);
}

#[test]
fn rc6_mode_0_and_6a_decode_and_an_mce_code_loses_its_toggle() {
    let rc6_code = |protocol, scancode, toggle| Some(Decoded::Code(Code { protocol, scancode, toggle }));
    assert_eq!(decode::decode(&levels(&rc6(0, false, 0x000C, 16))), rc6_code(Protocol::Rc6, 0x000C, Some(false)));
    assert_eq!(decode::decode(&levels(&rc6(0, true, 0x2A81, 16))), rc6_code(Protocol::Rc6, 0x2A81, Some(true)));
    // An MCE remote's Up, with bit 15 its toggle.
    assert_eq!(decode::decode(&levels(&rc6(6, false, 0x800F_841E, 32))), rc6_code(Protocol::Rc6Mce, 0x800F_041E, Some(true)));
    assert_eq!(decode::decode(&levels(&rc6(6, false, 0x800F_0422, 32))), rc6_code(Protocol::Rc6Mce, 0x800F_0422, Some(false)));
    assert_eq!(decode::decode(&levels(&rc6(6, false, 0x1234_5678, 32))), rc6_code(Protocol::Rc6A32, 0x1234_5678, None));
    assert_eq!(decode::decode(&levels(&rc6(6, false, 0xA_BCDE, 20))), rc6_code(Protocol::Rc6A20, 0xA_BCDE, None));
    assert_eq!(decode::decode(&levels(&rc6(6, false, 0xAB_CDEF, 24))), rc6_code(Protocol::Rc6A24, 0xAB_CDEF, None));
    for scale in [0.85, 1.15] { assert_eq!(decode::rc6(&levels(&scaled(&rc6(0, false, 0x000C, 16), scale))), rc6_code(Protocol::Rc6, 0x000C, Some(false)), "scale {}", scale); }
    assert_eq!(decode::rc6(&levels(&distorted(&rc6(6, false, 0x800F_0422, 32), 120))), rc6_code(Protocol::Rc6Mce, 0x800F_0422, Some(false)));
    // No leader; mode 0 with 20 bits; mode 3.
    assert_eq!(decode::rc6(&levels(&rc6(0, false, 0x000C, 16)[2..])), None);
    assert_eq!(decode::rc6(&levels(&rc6(0, false, 0xA_BCDE, 20))), None);
    assert_eq!(decode::rc6(&levels(&rc6(3, false, 0x000C, 16))), None);
}

#[test]
fn a_frame_of_another_protocol_is_handed_on_whole() {
    // Sony's SIRC: a 2.4 ms leader, 12 bits as bursts of 0.6 or 1.2 ms, each followed by 0.6 ms.
    let mut sirc = vec![(true, 2400), (false, 600)];
    for b in 0..12 { sirc.push((true, if 0x095 >> b & 1 == 1 { 1200 } else { 600 })); sirc.push((false, 600)); }
    let mut rig = Rig::at(8_000_000);
    rig.play(&sirc);
    let got = rig.run(100, 10);
    let [Got::Undecoded(levels)] = &got[..] else { panic!("{:?}", got) };
    assert_eq!(levels.len(), 25);
    assert!(levels[0].mark && levels[0].us.abs_diff(2400) <= 16, "{:?}", levels[0]);
}

#[test]
fn the_receiver_starts_stopped_first_then_in_cir_mode_inverted_with_its_thresholds() {
    let mut model = Model::new(8_000_000);
    // What another driver or the firmware may have left: the input not inverted, the receiver running.
    model.rxctl = 0; model.ctl = hw::MODE_CIR | hw::RXEN | hw::GEN; model.fifo.extend([0x85, 0x10]); model.flags = hw::ROI | hw::RPE; model.rxint = 0x3F13;
    let model = Rc::new(RefCell::new(model));
    let timing = Timing::for_clock(8_000_000).unwrap();
    Cir::start(Probe(model.clone()), timing).unwrap();
    let m = model.borrow();
    // Stopped first, which flushes what the FIFO held; started last.
    assert_eq!(m.writes.first(), Some(&(hw::CTL, 0)));
    assert_eq!(m.writes.last(), Some(&(hw::CTL, hw::MODE_CIR | hw::RXEN | hw::GEN)));
    assert!(m.fifo.is_empty());
    assert_eq!(m.rxctl, hw::RPPI);
    assert_eq!(m.rxint, 0, "polled: no interrupt enabled");
    assert_eq!(m.flags, 0);
    // ir_clk/64 (SCS 0): 125 kHz, 8 µs a sample; noise of one sample dropped; idle after (19 + 1) * 128 samples, 20.48 ms.
    assert_eq!(m.config & 3, 0); assert_eq!(m.config >> 24 & 1, 0);
    assert_eq!(m.config >> 2 & 0x3F, 1);
    assert_eq!(m.config >> 8 & 0xFF, 19);
    assert_eq!(m.config >> 16 & 0xFF, 0, "the active threshold left at one sample");
    assert_eq!((timing.sample_ns(), timing.idle_us()), (8_000, 20_480));
}

#[test]
fn the_module_clock_sets_the_sample_clock() {
    let t = |hz| Timing::for_clock(hz).map(|t| (t.scs, t.divider, t.sample_ns(), t.ithr));
    assert_eq!(t(8_000_000), Some((0, 64, 8_000, 19)));
    assert_eq!(t(12_000_000), Some((1, 128, 10_666, 14)));
    assert_eq!(t(24_000_000), Some((2, 256, 10_666, 14)));
    // The 32 kHz oscillator: 2 ms a sample, too coarse for a remote.
    assert_eq!(t(32_768), None);
    assert_eq!(t(0), None);
    // The R_PRCM's IR clock register: source in bits 25:24, P in 17:16, M in 3:0, the gate in bit 31.
    assert_eq!(cir::module_clock_hz(0x8100_0002), Some(8_000_000));
    assert_eq!(cir::module_clock_hz(0x8100_0000), Some(24_000_000));
    assert_eq!(cir::module_clock_hz(0x8101_0002), Some(4_000_000));
    assert_eq!(cir::module_clock_hz(0x8000_0000), Some(32_768));
    assert_eq!(cir::module_clock_hz(0x0100_0002), None, "gated");
    assert_eq!(cir::module_clock_hz(0x8200_0002), None, "a source the H5 does not name");
}

#[test]
fn an_unclocked_block_is_said_as_such() {
    let mut model = Model::new(8_000_000);
    model.clocked = false;
    assert_eq!(Cir::start(Probe(Rc::new(RefCell::new(model))), Timing::for_clock(8_000_000).unwrap()).err(), Some(Fault::Unclocked));
}

#[test]
fn nec_through_the_receiver_at_8_and_24_mhz() {
    for hz in [8_000_000, 24_000_000] {
        let mut rig = Rig::at(hz);
        rig.idle(5_000);
        rig.play(&nec(0x00, 0x18));
        rig.idle(60_000);
        rig.play(&nec_bytes([0x34, 0x12, 0x45, 0xBA], 1.1));
        assert_eq!(rig.run(250, 10), vec![code(Protocol::Nec, 0x0018, None), code(Protocol::NecX, 0x34_1245, None)], "{} Hz", hz);
    }
}

#[test]
fn a_held_nec_key_s_repeat_codes_come_through_the_receiver() {
    let mut rig = Rig::at(8_000_000);
    rig.play(&nec(0x00, 0x18));
    rig.idle(108_000 - 67_500);
    for _ in 0..5 { rig.play(&nec_repeat()); rig.idle(108_000 - 11_813); }
    let got = rig.run(700, 10);
    assert_eq!(got[0], code(Protocol::Nec, 0x0018, None));
    assert_eq!(got[1..].to_vec(), vec![Got::Decoded(Decoded::Repeat); 5]);
}

#[test]
fn rc5_and_rc6_through_the_receiver() {
    let mut rig = Rig::at(24_000_000);
    rig.play(&rc5(false, true, 0, 80 - 64));
    rig.idle(90_000);
    rig.play(&rc5(true, false, 0, 16));
    rig.idle(90_000);
    rig.play(&rc6(6, false, 0x800F_841E, 32));
    rig.idle(90_000);
    rig.play(&rc6(0, true, 0x000C, 16));
    assert_eq!(rig.run(450, 10), vec![code(Protocol::Rc5, 0x0050, Some(true)), code(Protocol::Rc5, 0x0010, Some(false)),
        code(Protocol::Rc6Mce, 0x800F_041E, Some(true)), code(Protocol::Rc6, 0x000C, Some(true))]);
}

#[test]
fn a_glitch_as_short_as_the_noise_threshold_is_dropped() {
    let mut rig = Rig::at(8_000_000);
    // An 8 µs burst (one sample) in the middle of a 1's 1687 µs space.
    let mut frame = nec(0x00, 0x18);
    let at = 3 + 2 * 3; // bit 3's space
    let space = frame[at].1;
    frame.splice(at..at + 1, [(false, space / 2), (true, 8), (false, space - space / 2 - 8)]);
    rig.play(&frame);
    assert_eq!(rig.run(150, 10), vec![code(Protocol::Nec, 0x0018, None)]);
}

#[test]
fn the_receiver_ends_a_packet_20_ms_after_a_frame() {
    let mut rig = Rig::at(8_000_000);
    rig.play(&nec(0x00, 0x18));
    let end_ps = rig.model.borrow().wave.last().unwrap().2;
    rig.run(150, 10);
    let m = rig.model.borrow();
    let [idle] = m.idle_at_ps[..] else { panic!("{:?}", m.idle_at_ps) };
    let after_us = (idle - end_ps) / 1_000_000;
    // Not within the 9 ms leader, nor as late as the reset value's 25.6 ms.
    assert!((19_000..=22_000).contains(&after_us), "{} us", after_us);
}

#[test]
fn a_fifo_overrun_loses_its_frame_is_said_once_and_the_next_frame_decodes() {
    let mut rig = Rig::at(8_000_000);
    rig.play(&nec(0x00, 0x18));
    rig.idle(100_000);
    rig.play(&nec(0x00, 0x19));
    // Polled late: the first frame's 95 bytes overrun the 64-byte FIFO.
    let first = rig.run(100, 100);
    assert_eq!(first, vec![Got::Overrun]);
    assert_eq!(rig.model.borrow().flags & hw::ROI, 0, "the overrun's flag cleared");
    let rest = rig.run(200, 10);
    assert_eq!(rest, vec![code(Protocol::Nec, 0x0019, None)]);
    // Seen while the frame is still on the air: what comes of it after the loss is dropped too, not handed on.
    let mut rig = Rig::at(8_000_000);
    rig.play(&nec(0x00, 0x18));
    rig.idle(100_000);
    rig.play(&nec(0x00, 0x19));
    let mut got = rig.run(55, 55);
    got.extend(rig.run(250, 10));
    assert_eq!(got, vec![Got::Overrun, code(Protocol::Nec, 0x0019, None)]);
}

#[test]
fn a_gap_ends_a_frame_without_the_receiver_s_word() {
    // No RPE, and a held key's repeat 40 ms after its frame, before 40 ms of silence: the 7 ms gap alone parts them.
    let mut model = Model::new(8_000_000);
    model.ending = Ending { trailing: true, rpe: false, idle_samples: None };
    let mut rig = Rig::new(model, Timing::for_clock(8_000_000).unwrap());
    rig.play(&nec(0x00, 0x18));
    rig.idle(108_000 - 67_500);
    rig.play(&nec_repeat());
    assert_eq!(rig.run(250, 10), vec![code(Protocol::Nec, 0x0018, None), Got::Decoded(Decoded::Repeat)]);
}

#[test]
fn a_packet_end_seen_once_the_next_frame_began_does_not_cut_it() {
    // RC-5 frames 114 ms apart, polled at 40 ms and then at 120: the first frame's RPE is read with the second begun.
    let mut rig = Rig::at(8_000_000);
    rig.play(&rc5(true, false, 0, 16));
    rig.idle(114_000 - 24_892);
    rig.play(&rc5(true, false, 0, 16));
    let mut got = rig.run(40, 40);
    got.extend(rig.run(80, 80));
    got.extend(rig.run(100, 10));
    assert_eq!(got, vec![code(Protocol::Rc5, 0x0010, Some(false)), code(Protocol::Rc5, 0x0010, Some(false))]);
}

#[test]
fn a_packet_end_without_its_trailing_space_ends_the_frame() {
    // A receiver that puts no level in the FIFO until it ends, and none of the one that ended the packet, which it calls
    // ended 3 ms in: frames 25 ms apart are two only through RPE.
    let mut model = Model::new(8_000_000);
    model.ending = Ending { trailing: false, rpe: true, idle_samples: Some(375) };
    let mut rig = Rig::new(model, Timing::for_clock(8_000_000).unwrap());
    rig.play(&rc5(true, false, 0, 16));
    rig.idle(25_000);
    rig.play(&rc5(true, true, 0, 17));
    assert_eq!(rig.run(150, 10), vec![code(Protocol::Rc5, 0x0010, Some(false)), code(Protocol::Rc5, 0x0011, Some(true))]);
}

#[test]
fn silence_ends_a_frame_when_the_receiver_says_nothing() {
    // As above, with no RPE: the frame ends once the receiver is idle and silent for 40 ms.
    let mut model = Model::new(8_000_000);
    model.ending = Ending { trailing: false, rpe: false, idle_samples: Some(375) };
    let mut rig = Rig::new(model, Timing::for_clock(8_000_000).unwrap());
    rig.play(&rc5(true, false, 0, 16));
    rig.idle(80_000);
    rig.play(&rc5(true, true, 0, 17));
    assert_eq!(rig.run(200, 10), vec![code(Protocol::Rc5, 0x0010, Some(false)), code(Protocol::Rc5, 0x0011, Some(true))]);
}

#[test]
fn a_frame_longer_than_any_protocol_s_is_dropped_as_such() {
    let mut rig = Rig::at(8_000_000);
    let wave: Wave = (0..150).flat_map(|_| [(true, 300), (false, 300)]).collect();
    rig.play(&wave);
    assert_eq!(rig.run(200, 10), vec![Got::TooLong(299)]);
}

#[test]
fn the_driver_touches_only_the_cir_s_registers() {
    let mut rig = Rig::at(8_000_000);
    rig.play(&nec(0x00, 0x18));
    rig.run(200, 10);
    let m = rig.model.borrow();
    assert!(m.accessed.iter().all(|&offset| offset < cir::SPAN && cir::SPAN <= hw::CIR_BYTES), "{:?}", m.accessed.iter().max());
    // Each FIFO byte read once; nothing left.
    assert!(m.fifo.is_empty());
}

#[test]
fn a_held_key_repeats_after_half_a_second_and_a_new_press_is_a_press() {
    let nec_code = Code { protocol: Protocol::Nec, scancode: 0x0018, toggle: None };
    let mut presses = Presses::new();
    assert_eq!(presses.code(nec_code, 0), Act::Press);
    // NEC's repeat codes each 108 ms: held, then due once 500 ms passed.
    let acts: Vec<Act> = (1..=6).map(|n| presses.repeat(n * 108).unwrap().1).collect();
    assert_eq!(acts, [Act::Held, Act::Held, Act::Held, Act::Held, Act::Repeat, Act::Repeat]);
    // A repeat code long after: no key held; the frame again: a new press.
    assert_eq!(presses.repeat(1_000), None);
    assert_eq!(presses.code(nec_code, 1_100), Act::Press);
    // A remote that sends its whole frame again each 108 ms while held.
    for t in [1_208, 1_316, 1_424, 1_532] { assert_eq!(presses.code(nec_code, t), Act::Held, "at {} ms", t); }
    assert_eq!(presses.code(nec_code, 1_640), Act::Repeat);
    // The same frame after a pause longer than a held key's: a new press.
    assert_eq!(presses.code(nec_code, 2_000), Act::Press);
    // RC-5: the same toggle within 200 ms is held; a flipped toggle a new press at once.
    let rc5_code = |toggle| Code { protocol: Protocol::Rc5, scancode: 0x0010, toggle: Some(toggle) };
    assert_eq!(presses.code(rc5_code(false), 3_000), Act::Press);
    assert_eq!(presses.code(rc5_code(false), 3_114), Act::Held);
    assert_eq!(presses.code(rc5_code(true), 3_228), Act::Press);
    // A repeat code does not repeat an RC-5 key.
    assert_eq!(presses.repeat(3_300), None);
}

#[test]
fn the_protocols_own_command_sets_and_the_owner_s_file_name_keys() {
    let key = |map: &Keymap, protocol, scancode| map.key(Code { protocol, scancode, toggle: None });
    let mut map = Keymap::new();
    // RC-5's TV commands and the MCE remotes' codes; NEC has no common set.
    assert_eq!(key(&map, Protocol::Rc5, 0x0050), Some(Key::Up));
    assert_eq!(key(&map, Protocol::Rc5, 0x0057), Some(Key::Enter));
    assert_eq!(key(&map, Protocol::Rc5, 0x0007), Some(Key::Digit(7)));
    assert_eq!(key(&map, Protocol::Rc5, 0x0110), None, "system 1");
    assert_eq!(key(&map, Protocol::Rc6Mce, 0x800F_0423), Some(Key::Esc));
    assert_eq!(key(&map, Protocol::Rc6Mce, 0x800F_0409), Some(Key::Digit(9)));
    assert_eq!(key(&map, Protocol::Rc6Mce, 0x800F_0410), Some(Key::VolumeUp));
    assert_eq!(key(&map, Protocol::Nec, 0x0018), None);
    let read = map.read(b"# the bench remote\r\nnec 0x0018 up\nnec 0x0019 ok # the middle key\n\nrc5 0x0050 down\nnec 0x10000 up\nnec 0x001a sideways\nrc6-mce 0x800f841e up\nnecx 0x341245 7\nnec 26 f11\n");
    assert_eq!(read, keymap::Read { keys: 5, bad: 3, first_bad: 6, over: 0 });
    assert_eq!(key(&map, Protocol::Nec, 0x0018), Some(Key::Up));
    assert_eq!(key(&map, Protocol::Nec, 0x0019), Some(Key::Enter));
    assert_eq!(key(&map, Protocol::NecX, 0x34_1245), Some(Key::Digit(7)));
    assert_eq!(key(&map, Protocol::Nec, 0x001A), Some(Key::F(11)));
    assert_eq!(key(&map, Protocol::Rc5, 0x0050), Some(Key::Down), "the file first");
    // Read again: the file's lines replace the last ones.
    assert_eq!(map.read(b"nec 0x0019 back\n").keys, 1);
    assert_eq!((key(&map, Protocol::Nec, 0x0018), key(&map, Protocol::Nec, 0x0019)), (None, Some(Key::Esc)));
    let many: String = (0..100).map(|n| format!("nec {} up\n", n)).collect();
    assert_eq!(map.read(many.as_bytes()), keymap::Read { keys: keymap::ENTRIES, bad: 0, first_bad: 0, over: 100 - keymap::ENTRIES });
    // A code with no key is said once, until the file changes.
    let mut said = Said::new();
    assert!(said.first(Protocol::Nec, 0x0018));
    assert!(!said.first(Protocol::Nec, 0x0018));
    assert!(said.first(Protocol::NecX, 0x0018));
    said.clear();
    assert!(said.first(Protocol::Nec, 0x0018));
}

#[test]
fn keys_reach_the_input_path_as_a_keyboard_s() {
    use abi::*;
    let word = |key: Key| {
        let (extended, make) = key.scancode()?;
        let mut decoder = keys::Ps2::new();
        if extended { assert_eq!(decoder.feed(0xE0), None); }
        let event = decoder.feed(make);
        if extended { assert_eq!(decoder.feed(0xE0), None); }
        assert_eq!(decoder.feed(make | 0x80), None, "a release goes on as nothing");
        match event { Some(keys::Event::Key(word)) => Some((event_key(word), char::from_u32(event_char(word)).unwrap_or('?'))), _ => None }
    };
    assert_eq!(word(Key::Up), Some((KEY_UP, '\0')));
    assert_eq!(word(Key::Down), Some((KEY_DOWN, '\0')));
    assert_eq!(word(Key::Left), Some((KEY_LEFT, '\0')));
    assert_eq!(word(Key::Right), Some((KEY_RIGHT, '\0')));
    assert_eq!(word(Key::Enter), Some((KEY_ENTER, '\n')));
    assert_eq!(word(Key::Esc), Some((KEY_ESC, '\x1b')));
    assert_eq!(word(Key::Backspace), Some((KEY_BACKSPACE, '\x08')));
    assert_eq!(word(Key::Tab), Some((KEY_TAB, '\t')));
    assert_eq!(word(Key::Space), Some((KEY_CHAR, ' ')));
    assert_eq!(word(Key::Home), Some((KEY_HOME, '\0')));
    assert_eq!(word(Key::PageDown), Some((KEY_PAGE_DOWN, '\0')));
    assert_eq!(word(Key::Delete), Some((KEY_DELETE, '\0')));
    for d in 0..10u8 { assert_eq!(word(Key::Digit(d)), Some((KEY_CHAR, (b'0' + d) as char)), "digit {}", d); }
    for n in 1..=12u8 { assert_eq!(word(Key::F(n)), Some((KEY_F1 + n as u16 - 1, '\0')), "F{}", n); }
    // Volume and mute: no scan code in the shared decoder, a key code of their own (ABI 44), sent as a press with no
    // legacy byte that a program reads as any key.
    for (key, want) in [(Key::VolumeUp, KEY_VOLUME_UP), (Key::VolumeDown, KEY_VOLUME_DOWN), (Key::Mute, KEY_MUTE)] {
        assert_eq!((key.scancode(), key.code()), (None, Some(want)), "{:?}", key);
        let word = keymap::press(want, 0);
        assert_eq!((event_key(word), event_pressed(word), event_byte(word), event_char(word), event_mods(word)), (want, true, 0, 0, 0), "{:?}", key);
        assert_eq!(keys::Key::from_event(word), Some(keys::Key(word)), "{:?}", key);
        assert_eq!(event_mods(keymap::press(want, MOD_SHIFT)), MOD_SHIFT);
    }
    // Every other key goes through the decoder: no key code of its own.
    for key in [Key::Up, Key::Enter, Key::Esc, Key::Digit(0), Key::F(12), Key::Space] { assert_eq!(key.code(), None, "{:?}", key); }
    for (name, key) in [("ok", Key::Enter), ("back", Key::Esc), ("0", Key::Digit(0)), ("f12", Key::F(12)), ("volumeup", Key::VolumeUp)] { assert_eq!(Key::by_name(name), Some(key)); }
    for name in ["f0", "f13", "10", "Up", ""] { assert_eq!(Key::by_name(name), None, "{:?}", name); }
}

const ZERO_PLUS2: &[u8] = include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb");

// The table the kernel builds from a tree (devicetree.rs does the same).
fn table(blob: &[u8]) -> nodes::Nodes {
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut table = nodes::Nodes::new();
    fdt::devices(&tree, |d| { table.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    table
}
fn index(table: &nodes::Nodes, compatible: &[u8]) -> Option<usize> { table.iter().position(|n| n.compatible() == compatible) }

#[test]
fn the_h5_tree_has_its_cir_disabled_in_a_page_with_r_pio() {
    let tree = fdt::Tree::open(ZERO_PLUS2).unwrap();
    let ir = tree.find(|n| n.compatible(&cir::CIR)).expect("the CIR's node");
    assert_eq!(ir.name(), b"ir@1f02000");
    assert_eq!(ir.first_reg(), Some((0x01F0_2000, 0x400)));
    assert!(!ir.enabled(), "this board's tree leaves it disabled: its receiver is on the expansion board");
    // Its pin group under R_PIO: PL11 as s_cir_rx, no bias.
    let pin = tree.find(|n| n.name() == b"r-ir-rx-pin").unwrap();
    assert_eq!((pin.string("pins"), pin.string("function")), (Some(&b"PL11"[..]), Some(&b"s_cir_rx"[..])));
    assert!(!pin.has("bias-pull-up") && !pin.has("bias-pull-down"));
    // Disabled, so the kernel's table has no CIR to lend.
    assert_eq!(index(&table(ZERO_PLUS2), b"allwinner,sun6i-a31-ir"), None);
    // As the card's tree must say it: enabled; then R_PIO alone shares its page (R_TWI and R_UART are disabled).
    let status = ir.prop("status").unwrap();
    let at = status.as_ptr() as usize - ZERO_PLUS2.as_ptr() as usize;
    let mut enabled = ZERO_PLUS2.to_vec();
    enabled[at..at + status.len()].fill(0);
    enabled[at..at + 4].copy_from_slice(b"okay");
    let table = table(&enabled);
    let cir_node = index(&table, b"allwinner,sun6i-a31-ir").expect("listed once enabled");
    assert_eq!(table.line(cir_node, 0), Some(37));
    assert_eq!(table.pages(cir_node, 0), Some((0x01F0_2000, 0x1000)));
    let sharers: Vec<&[u8]> = table.sharers(cir_node, 0).map(|i| table.get(i).unwrap().compatible()).collect();
    assert_eq!(sharers, [cir::H5_R_PINS]);
    // The kernel drives nothing in that page: the status LED is PA17 (the main PIO), the watchdog the A31's at 0x01C20CA0.
    let led = fdt::status_led(&tree).expect("a status LED");
    assert!(!(0x01F0_2000..0x01F0_3000).contains(&led.port), "{:#x}", led.port);
    assert_eq!(fdt::board(&tree).watchdog, Some(fdt::Watchdog { base: 0x01C2_0CA0, kind: fdt::WatchdogKind::A31 }));
    // The R_PRCM's page holds the analog codec's control register too.
    let r_ccu = index(&table, cir::H5_R_CCU).expect("the R_PRCM's node");
    assert_eq!(table.get(r_ccu).unwrap().regs[0], [0x01F0_1400, 0x100]);
    let r_ccu_sharers: Vec<&[u8]> = table.sharers(r_ccu, 0).map(|i| table.get(i).unwrap().compatible()).collect();
    assert_eq!(r_ccu_sharers, [&b"allwinner,sun8i-h3-codec-analog"[..]]);
    let r_pio = index(&table, cir::H5_R_PINS).unwrap();
    assert_eq!(table.get(r_pio).unwrap().regs[0], [0x01F0_2C00, 0x400]);
}

#[test]
fn init_s_writes_open_the_cir_s_clocks_and_reset_and_put_pl11_on_it() {
    let table = table(ZERO_PLUS2);
    let range = |block| { let i = index(&table, match block { Block::RCcu => cir::H5_R_CCU, Block::RPins => cir::H5_R_PINS }).unwrap(); table.get(i).unwrap().regs[0] };
    // The registers as the manual gives their reset values (PL_CFG1, PL_PULL0); the R_PRCM's, which it does not, as zero.
    let mut registers: Vec<(Block, usize, u32)> = vec![(Block::RCcu, 0x28, 0), (Block::RCcu, 0x54, 0), (Block::RCcu, 0xB0, 0), (Block::RPins, 0x04, 0x0000_7777), (Block::RPins, 0x1C, 0x0000_0005)];
    let mut order = Vec::new();
    for (block, offset, mask, value) in cir::H5_OPEN {
        let [_, size] = range(block);
        assert!(offset % 4 == 0 && (offset as u64) + 4 <= size, "{:?} +{:#x} in its node's range 0", block, offset);
        let register = registers.iter_mut().find(|r| r.0 == block && r.1 == offset).expect("a register the test knows");
        register.2 = register.2 & !mask | value & mask;
        order.push((block, offset));
    }
    let value = |block, offset| registers.iter().find(|r| r.0 == block && r.1 == offset).unwrap().2;
    // The reset deasserted, then the bus clock, then the module clock set, then ungated.
    assert_eq!(order[..4], [(Block::RCcu, 0xB0), (Block::RCcu, 0x28), (Block::RCcu, 0x54), (Block::RCcu, 0x54)]);
    assert_eq!(value(Block::RCcu, 0xB0) & 0b10, 0b10);
    assert_eq!(value(Block::RCcu, 0x28) & 0b10, 0b10);
    assert_eq!(value(Block::RCcu, 0x54), 0x8100_0002);
    assert_eq!(cir::module_clock_hz(value(cir::H5_IR_CLOCK.0, cir::H5_IR_CLOCK.1)), Some(8_000_000));
    // PL11 S_CIR_RX (function 2), PL8-10 still disabled; its pull-up, PL0 and PL1's kept.
    assert_eq!(value(Block::RPins, 0x04), 0x0000_2777);
    assert_eq!(value(Block::RPins, 0x1C), 0x0040_0005);
    // The close undoes the clocks and reset, last the reset.
    assert_eq!(cir::H5_CLOSE.last().map(|w| (w.1, w.3)), Some((0xB0, 0)));
}

#[test]
fn the_driver_takes_the_cir_nodes_of_the_a31_family() {
    for (blob, first) in [(&include_bytes!("data/fdt/pinephone-1.2.dtb")[..], "allwinner,sun50i-a64-ir"), (&include_bytes!("data/fdt/orangepi-zero3-h618.dtb")[..], "allwinner,sun50i-h616-ir")] {
        let tree = fdt::Tree::open(blob).unwrap();
        let node = tree.find(|n| n.compatible(&[first])).expect(first);
        assert!(node.compatible(&["allwinner,sun6i-a31-ir"]), "{} is of the A31's family", first);
        assert!(cir::CIR.contains(&first));
    }
}

// The driver's path from a frame to the input path at `now`: what keymap::out sends, the volume keys' words made.
fn outs(map: &Keymap, presses: &mut Presses, got: &[(u64, Got)]) -> Vec<(u64, Out)> {
    got.iter().filter_map(|(at, g)| if let Got::Decoded(d) = g { map.out(presses, *d, *at).map(|o| (*at, o)) } else { None }).collect()
}

#[test]
fn a_remote_s_volume_keys_taught_in_ir_conf_go_on_as_their_own_key_codes() {
    use abi::*;
    // The owner's lines for a NEC remote of address 0x04 (the codes its NO KEY lines named).
    let mut map = Keymap::new();
    assert_eq!(map.read(b"nec 0x0418 volumeup\nnec 0x0419 volumedown\nnec 0x041a mute\nnec 0x0410 up\n").keys, 4);
    let mut rig = Rig::at(8_000_000);
    // Volume up held for some 800 ms: the frame, then a repeat code each 108 ms.
    rig.play(&nec(0x04, 0x18));
    rig.idle(108_000 - 67_500);
    for _ in 0..7 { rig.play(&nec_repeat()); rig.idle(108_000 - 11_813); }
    rig.idle(200_000);
    for command in [0x19, 0x1a, 0x10, 0x55] { rig.play(&nec(0x04, command)); rig.idle(250_000); }
    let mut got = Vec::new();
    for _ in 0..250 { let polled = rig.run(10, 10); got.extend(polled.into_iter().map(|g| (rig.now_ms, g))); }
    let mut presses = Presses::new();
    let outs = outs(&map, &mut presses, &got);
    let kinds: Vec<Out> = outs.iter().map(|o| o.1).collect();
    // The press, its repeats once held 500 ms (two of the seven repeat codes), the other keys, and the unknown code.
    assert_eq!(kinds, vec![Out::Code(KEY_VOLUME_UP), Out::Code(KEY_VOLUME_UP), Out::Code(KEY_VOLUME_UP), Out::Code(KEY_VOLUME_DOWN), Out::Code(KEY_MUTE),
                           Out::Scan { extended: true, make: 0x48 }, Out::Unmapped(Code { protocol: Protocol::Nec, scancode: 0x0455, toggle: None })]);
    assert!(outs[1].0 - outs[0].0 >= keymap::REPEAT_DELAY_MS, "{:?}", outs);
    // The unknown code's address and command, as its log line names them.
    assert_eq!(Protocol::Nec.parts(0x0455), (0x04, 0x55));
    // Without the file, the same frames send no volume key: NEC has no common command set.
    let mut presses = Presses::new();
    assert!(self::outs(&Keymap::new(), &mut presses, &got).iter().all(|o| matches!(o.1, Out::Unmapped(_))));
}

#[test]
fn the_protocols_own_volume_codes_go_on_as_key_codes() {
    use abi::*;
    let map = Keymap::new();
    let out = |protocol, scancode, toggle| map.out(&mut Presses::new(), Decoded::Code(Code { protocol, scancode, toggle }), 0);
    // RC-5's TV commands 16, 17 and 13; the MCE remotes' 0x10, 0x11 and 0x0E.
    assert_eq!(out(Protocol::Rc5, 0x0010, Some(false)), Some(Out::Code(KEY_VOLUME_UP)));
    assert_eq!(out(Protocol::Rc5, 0x0011, Some(false)), Some(Out::Code(KEY_VOLUME_DOWN)));
    assert_eq!(out(Protocol::Rc5, 0x000D, Some(false)), Some(Out::Code(KEY_MUTE)));
    assert_eq!(out(Protocol::Rc6Mce, 0x800F_0410, Some(true)), Some(Out::Code(KEY_VOLUME_UP)));
    assert_eq!(out(Protocol::Rc6Mce, 0x800F_0411, Some(true)), Some(Out::Code(KEY_VOLUME_DOWN)));
    assert_eq!(out(Protocol::Rc6Mce, 0x800F_040E, Some(true)), Some(Out::Code(KEY_MUTE)));
    // Through the receiver: RC-5 volume up, the key held (same toggle), then pressed again (toggle flipped).
    let mut rig = Rig::at(24_000_000);
    for toggle in [false, false, false, false, false, false, true] { rig.play(&rc5(true, toggle, 0, 16)); rig.idle(114_000 - 24_900); }
    let mut got = Vec::new();
    for _ in 0..100 { let polled = rig.run(10, 10); got.extend(polled.into_iter().map(|g| (rig.now_ms, g))); }
    let outs = outs(&map, &mut Presses::new(), &got);
    assert_eq!(outs.first().map(|o| o.1), Some(Out::Code(KEY_VOLUME_UP)));
    assert_eq!(outs.last().map(|o| o.1), Some(Out::Code(KEY_VOLUME_UP)));
    // Pressed, repeated once held 500 ms, pressed again: the toggle flipped.
    assert_eq!(outs.len(), 3, "{:?}", outs);
}

#[test]
fn a_code_s_address_and_command_for_the_log() {
    assert_eq!(Protocol::Nec.parts(0x0418), (0x04, 0x18));
    assert_eq!(Protocol::NecX.parts(0x34_1245), (0x3412, 0x45));
    assert_eq!(Protocol::Nec32.parts(0x1234_5678), (0x1234, 0x5678));
    assert_eq!(Protocol::Rc5.parts(0x0110), (0x01, 0x10));
    assert_eq!(Protocol::Rc6.parts(0x0A0C), (0x0A, 0x0C));
    assert_eq!(Protocol::Rc6Mce.parts(0x800F_0410), (0x80_0F04, 0x10));
    // A decoded frame's scancode split back into what the remote sent.
    let Some(Decoded::Code(c)) = decode::decode(&levels(&nec(0x04, 0x55))) else { panic!("NEC") };
    assert_eq!(c.protocol.parts(c.scancode), (0x04, 0x55));
    let Some(Decoded::Code(c)) = decode::decode(&levels(&nec_bytes([0x34, 0x12, 0x45, 0xBA], 1.0))) else { panic!("NEC extended") };
    assert_eq!(c.protocol.parts(c.scancode), (0x3412, 0x45));
}
