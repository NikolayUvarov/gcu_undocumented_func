// Host cases of display's AUX channel (213-DRV-0127): DPCD reads and writes and the EDID over I2C-over-AUX on a model of
// DCN 2.1's AUX engine (its arbiter, enable and reset, indexed buffer, request on GO, reply and status bits) with a
// DisplayPort sink on its line; DEFER, NACK, a sink that does not answer, the HPD gone and the DMCU holding the engine; the
// engine given back as step 1 found it after every session; and nothing written outside the line's registers. Then
// phase 1's use of it (usbc.rs): step 1's batch 15 read only, the start's read of a USB-C sink (the firmware's screen or
// one no one drives), and the follower's plug after boot awaited in the alternate mode and read the same way.
#![allow(dead_code)]
#[path = "../display/src/timing.rs"] mod timing;
#[path = "../display/src/edid.rs"] mod edid;
#[path = "../display/src/dcn.rs"] mod dcn;
#[path = "../display/src/batches.rs"] mod batches;
#[path = "../display/src/atom.rs"] mod atom;
#[path = "../display/src/light.rs"] mod light;
#[path = "../display/src/picture.rs"] mod picture;
#[path = "../display/src/aux.rs"] mod aux;
#[path = "../display/src/hpd.rs"] mod hpd;
#[path = "../display/src/ddc.rs"] mod ddc;
#[path = "../display/src/setting.rs"] mod setting;
#[path = "../display/src/dp.rs"] mod dp;
#[path = "../display/src/usbc.rs"] mod usbc;

use aux::{Failure, Line, AUX2, AUX3};
use batches::{Bus, Out, Store};
use dcn::{field::*, Reg, R};
use light::{Clock, Poke, Writable};
use std::collections::HashMap;

fn reg(r: R, i: u8) -> u32 { r.at(i).unwrap().offset() }

// --- a sink on the line ---

/// What the sink answers: its DPCD, its EDID at I2C 0x50, and how it misbehaves.
struct Sink {
    dpcd: Vec<u8>,
    edid: Vec<u8>,
    i2c_offset: usize,
    /// DEFER this many requests first.
    defers: u32,
    /// NACK native requests at these addresses.
    nack: Vec<u32>,
    /// No reply at all (the receiver times out), for this many requests (u32::MAX: never).
    silent: u32,
    /// An invalid reply for this many requests.
    invalid: u32,
    /// The HPD drops during a request.
    unplugged: bool,
}
impl Default for Sink {
    fn default() -> Sink { Sink { dpcd: vec![0; 0x2300], edid: edid_bytes(), i2c_offset: 0, defers: 0, nack: vec![], silent: 0, invalid: 0, unplugged: false } }
}

/// A two-block EDID with good checksums (synthetic: not a monitor's).
fn edid_bytes() -> Vec<u8> {
    let mut b = vec![0u8; 256];
    b[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
    for (i, x) in b.iter_mut().enumerate().take(126).skip(8) { *x = (i * 7) as u8; }
    b[126] = 1;
    b[128] = 0x02;
    for (i, x) in b.iter_mut().enumerate().take(255).skip(129) { *x = (i * 3) as u8; }
    for blk in 0..2 { let s = b[blk * 128..blk * 128 + 127].iter().fold(0u8, |s, x| s.wrapping_add(*x)); b[blk * 128 + 127] = 0u8.wrapping_sub(s); }
    b
}

#[derive(Clone, Debug, PartialEq)]
struct Request { command: u8, address: u32, length: usize, data: Vec<u8> }

// --- the engine ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ev { Write(u32, u32), Read(u32) }

struct Engine {
    regs: HashMap<u32, u32>,
    clock: u64,
    ev: Vec<Ev>,
    line: Line,
    buf: [u8; 32],
    index: usize,
    sink: Sink,
    requests: Vec<Request>,
    /// The DMCU holds the arbiter; the engine never grants software.
    dmcu: bool,
    deny: bool,
    /// The pads' bits at each GO: AUX_PADn_MODE, DDC_PADn_I2CMODE.
    pads_at_go: Vec<(u32, u32)>,
    /// The platform enters the alternate mode at this time (DPALT_DISABLE reads 1 before it); None: in it already.
    alt_at: Option<u64>,
}

impl Engine {
    fn new(line: Line) -> Engine {
        let mut e = Engine { regs: HashMap::new(), clock: 0, ev: vec![], line, buf: [0; 32], index: 0, sink: Sink::default(), requests: vec![],
                             dmcu: false, deny: false, pads_at_go: vec![], alt_at: None };
        // As step 1 might find a line the firmware never used: the engine off, its pads in I2C mode (batch 12 read
        // DC_GPIO_AUX_CTRL_5 0001F2AA), HPD select 0; the HPD sensing a sink.
        for n in 0..5 { e.regs.insert(reg(R::HpdIntStatus, n), 0); }
        e.regs.insert(reg(R::HpdIntStatus, line.hpd), 0b10);
        e.regs.insert(reg(R::DcGpioAuxCtrl5, 0), 0x0001_F2AA);
        e.regs.insert(reg(R::DcGpioDdc3Mask, 0), 0x0000_0000);
        e.regs.insert(reg(R::DcGpioDdc4Mask, 0), 0x0000_0000);
        for i in 0..5 {
            for r in [R::AuxControl, R::AuxSwControl, R::AuxArbControl, R::AuxInterruptControl, R::AuxSwStatus, R::AuxSwData] { e.regs.insert(reg(r, i), 0); }
        }
        e
    }
    /// The engine as the firmware leaves a line it trained: on, watching the line's HPD, the pad in AUX mode.
    fn as_used(mut self) -> Engine {
        let e = self.line.engine;
        self.regs.insert(reg(R::AuxControl, e), AUX_EN.put(1) | AUX_HPD_SEL.put(self.line.hpd as u32));
        self.regs.insert(reg(self.line.pads, 0), AUX_PAD_MODE.put(1));
        self
    }
    /// Step 1's USB-C batch as it would read this state.
    fn store(&self) -> Store {
        let mut s = Store::default();
        for n in 0..5 { s.set(R::HpdIntStatus, n, self.regs[&reg(R::HpdIntStatus, n)]); }
        for i in 0..5 { for r in [R::AuxControl, R::AuxSwControl, R::AuxArbControl, R::AuxSwStatus] { s.set(r, i, self.regs[&reg(r, i)]); } }
        for (r, i) in [(R::DcGpioDdc3Mask, 0), (R::DcGpioDdc4Mask, 0), (R::DcGpioAuxCtrl5, 0)] { s.set(r, i, self.regs[&reg(r, i)]); }
        s
    }
    fn aux(&self, r: R) -> u32 { reg(r, self.line.engine) }
    fn written(&self) -> Vec<u32> { self.ev.iter().filter_map(|e| if let Ev::Write(o, _) = e { Some(*o) } else { None }).collect() }

    // The request in the buffer, answered by the sink: the reply bytes, or the status bits of a failure.
    fn serve(&mut self, bytes: usize) -> Result<Vec<u8>, u32> {
        let b = &self.buf;
        let command = b[0] & 0xF0;
        let address = ((b[0] & 0xF) as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        let write = command & 0xB0 == aux::NATIVE_WRITE || command & 0xB0 == aux::I2C_WRITE;
        let length = if bytes > 3 { b[3] as usize + 1 } else { 0 };
        let data = if write { b[4..4 + length].to_vec() } else { vec![] };
        self.requests.push(Request { command, address, length, data: data.clone() });
        if self.sink.unplugged { return Err(AUX_SW_HPD_DISCON); }
        if self.sink.silent > 0 { self.sink.silent -= 1; return Err(AUX_SW_RX_TIMEOUT); }
        if self.sink.invalid > 0 { self.sink.invalid -= 1; return Err(1 << 20); }
        if self.sink.defers > 0 { self.sink.defers -= 1; return Ok(vec![if command & 0x80 != 0 { 0x20 } else { 0x80 }]); }
        match command & 0xB0 {
            aux::NATIVE_READ | aux::NATIVE_WRITE if self.sink.nack.contains(&address) => Ok(vec![0x10]),
            aux::NATIVE_READ => { let mut r = vec![0]; r.extend_from_slice(&self.sink.dpcd[address as usize..address as usize + length]); Ok(r) }
            aux::NATIVE_WRITE => { self.sink.dpcd[address as usize..address as usize + length].copy_from_slice(&data); Ok(vec![0]) }
            _ if address != aux::EDID_ADDRESS => Ok(vec![0x40]),
            aux::I2C_WRITE => { if let Some(o) = data.first() { self.sink.i2c_offset = *o as usize; } Ok(vec![0]) }
            _ => {
                let mut r = vec![0];
                for _ in 0..length { r.push(self.sink.edid[self.sink.i2c_offset % 256]); self.sink.i2c_offset += 1; }
                Ok(r)
            }
        }
    }
}

impl Bus for Engine {
    fn read(&mut self, x: Reg) -> Option<u32> {
        let o = x.offset();
        self.ev.push(Ev::Read(o));
        if o == self.aux(R::AuxSwData) {
            let v = AUX_SW_DATA.put(self.buf[self.index % 32] as u32);
            self.index += 1;
            return Some(v);
        }
        if o == reg(R::RdpcsPhyCntl6, self.line.phy) {
            let out = self.alt_at.is_some_and(|t| self.clock < t);
            return Some(RDPCS_PHY_DPALT_DISABLE.put(out as u32) | RDPCS_PHY_DPALT_DP4.put(1) | RDPCS_PHY_DP_REF_CLK_EN.put(!out as u32));
        }
        // Registers the model does not keep read 0, as an idle block's.
        let v = *self.regs.get(&o).unwrap_or(&0);
        if o == self.aux(R::AuxArbControl) && self.dmcu { return Some((v & !AUX_REG_RW_CNTL_STATUS.mask()) | AUX_REG_RW_CNTL_STATUS.put(2)); }
        Some(v)
    }
}
impl Poke for Engine {
    fn write(&mut self, w: Writable, v: u32) {
        let o = w.reg().offset();
        self.ev.push(Ev::Write(o, v));
        if o == self.aux(R::AuxSwData) {
            if AUX_SW_AUTOINCREMENT_DISABLE.get(v) == 1 { self.index = AUX_SW_INDEX.get(v) as usize; }
            if AUX_SW_DATA_RW.get(v) == 0 { self.buf[self.index % 32] = AUX_SW_DATA.get(v) as u8; self.index += 1; }
            return;
        }
        if o == self.aux(R::AuxControl) {
            // The reset's done bit follows the reset.
            let v = (v & !AUX_RESET_DONE.mask()) | AUX_RESET_DONE.put(AUX_RESET.get(v));
            self.regs.insert(o, v);
            return;
        }
        if o == self.aux(R::AuxArbControl) {
            let status = if self.dmcu { 2 } else if AUX_SW_DONE_USING_AUX_REG.get(v) == 1 { 0 } else if AUX_SW_USE_AUX_REG_REQ.get(v) == 1 && !self.deny { 1 } else { 0 };
            self.regs.insert(o, (v & !(AUX_REG_RW_CNTL_STATUS.mask() | AUX_SW_DONE_USING_AUX_REG.mask())) | AUX_REG_RW_CNTL_STATUS.put(status));
            return;
        }
        if o == self.aux(R::AuxInterruptControl) && AUX_SW_DONE_ACK.get(v) == 1 {
            let s = self.regs[&self.aux(R::AuxSwStatus)];
            self.regs.insert(self.aux(R::AuxSwStatus), s & !AUX_SW_DONE.mask());
            self.regs.insert(o, v & !AUX_SW_DONE_ACK.mask());
            return;
        }
        if o == self.aux(R::AuxSwControl) && AUX_SW_GO.get(v) == 1 {
            self.regs.insert(o, v & !AUX_SW_GO.mask());
            let pads = (AUX_PAD_MODE.get(self.regs[&reg(self.line.pads, 0)]), self.line.i2cmode.get(self.regs[&reg(R::DcGpioAuxCtrl5, 0)]));
            self.pads_at_go.push(pads);
            let bytes = AUX_SW_WR_BYTES.get(v) as usize;
            let status = match self.serve(bytes) {
                Ok(reply) => { self.buf[..reply.len()].copy_from_slice(&reply); AUX_SW_DONE.put(1) | AUX_SW_REPLY_BYTE_COUNT.put(reply.len() as u32) }
                Err(bits) => AUX_SW_DONE.put(1) | bits,
            };
            self.regs.insert(self.aux(R::AuxSwStatus), status);
            return;
        }
        self.regs.insert(o, v);
    }
}
impl Clock for Engine {
    fn now_us(&mut self) -> u64 { self.clock += 1; self.clock }
    fn delay_us(&mut self, us: u32) { self.clock += us as u64; }
}

struct Lines(Vec<String>);
impl Out for Lines {
    fn line(&mut self, a: std::fmt::Arguments) { self.0.push(a.to_string()); }
    fn pause(&mut self, _ms: u32) {}
}

fn caps_read(e: &mut Engine) -> (Result<[u8; 16], Failure>, aux::Session) {
    let store = e.store();
    let mut out = Lines(vec![]);
    aux::session(e.line, &store, e, &mut out, |a| { let mut b = [0u8; 16]; a.dpcd_read(0, &mut b)?; Ok(b) })
}

/// Every register the line's session restores reads as step 1 found it, and the engine is no longer held.
fn as_found(e: &Engine, store: &Store) {
    for (r, i) in e.line.restored() { assert_eq!(e.regs[&reg(r, i)], store.get(r, i).unwrap(), "{} not as found", r.name()); }
    assert_eq!(AUX_REG_RW_CNTL_STATUS.get(e.regs[&e.aux(R::AuxArbControl)]), 0, "the engine still held");
}

// --- cases ---

#[test]
fn the_dpcd_read_sixteen_bytes_a_request_as_display_core_writes_the_header() {
    let mut e = Engine::new(AUX3);
    for (i, b) in e.sink.dpcd.iter_mut().enumerate().take(0x20) { *b = 0xA0 + i as u8; }
    let store = e.store();
    let mut out = Lines(vec![]);
    let (r, s) = aux::session(AUX3, &store, &mut e, &mut out, |a| { let mut b = [0u8; 20]; a.dpcd_read(0x5, &mut b)?; Ok(b) });
    let b = r.unwrap();
    assert_eq!(b.to_vec(), (0..20).map(|i| 0xA5 + i as u8).collect::<Vec<_>>());
    assert_eq!(e.requests, vec![Request { command: 0x90, address: 5, length: 16, data: vec![] }, Request { command: 0x90, address: 0x15, length: 4, data: vec![] }]);
    assert_eq!((s.requests, s.defers, s.retries), (2, 0, 0));
    // The first request's header bytes in order, the first an index write (Display Core's REG_UPDATE_4), then GO.
    let data: Vec<u32> = e.ev.iter().filter_map(|x| match x { Ev::Write(o, v) if *o == reg(R::AuxSwData, 3) => Some(*v), _ => None }).take(4).collect();
    assert_eq!(data, vec![AUX_SW_AUTOINCREMENT_DISABLE.put(1) | AUX_SW_DATA.put(0x90), AUX_SW_DATA.put(0), AUX_SW_DATA.put(5), AUX_SW_DATA.put(15)]);
    as_found(&e, &store);
}

#[test]
fn a_dpcd_write_carries_its_data_and_reaches_the_sink() {
    let mut e = Engine::new(AUX3).as_used();
    let store = e.store();
    let mut out = Lines(vec![]);
    let (r, _) = aux::session(AUX3, &store, &mut e, &mut out, |a| a.dpcd_write(0x600, &[1]));
    r.unwrap();
    assert_eq!(e.sink.dpcd[0x600], 1);
    assert_eq!(e.requests, vec![Request { command: 0x80, address: 0x600, length: 1, data: vec![1] }]);
    // Four header bytes and one of data: AUX_SW_WR_BYTES 5 at GO.
    let go = e.ev.iter().find_map(|x| match x { Ev::Write(o, v) if *o == reg(R::AuxSwControl, 3) && AUX_SW_GO.get(*v) == 1 => Some(*v), _ => None }).unwrap();
    assert_eq!(AUX_SW_WR_BYTES.get(go), 5);
    as_found(&e, &store);
}

#[test]
fn the_edid_over_i2c_over_aux_offset_then_sixteen_byte_reads_then_the_stop() {
    let mut e = Engine::new(AUX3);
    let store = e.store();
    let mut out = Lines(vec![]);
    let (r, s) = aux::session(AUX3, &store, &mut e, &mut out, |a| { let mut b = [0u8; 256]; let n = a.edid(&mut b)?; Ok((n, b)) });
    let (n, b) = r.unwrap();
    assert_eq!(n, 2);
    assert_eq!(b.to_vec(), edid_bytes());
    // Per block: the offset written with MOT, eight reads of 16 with MOT, a read of nothing without it.
    let mut want = vec![];
    for blk in 0..2u8 {
        want.push(Request { command: 0x40, address: 0x50, length: 1, data: vec![blk * 128] });
        for _ in 0..8 { want.push(Request { command: 0x50, address: 0x50, length: 16, data: vec![] }); }
        want.push(Request { command: 0x10, address: 0x50, length: 0, data: vec![] });
    }
    assert_eq!(e.requests, want);
    assert_eq!(s.requests, 20);
    as_found(&e, &store);
}

#[test]
fn a_bad_edid_checksum_or_header_is_refused_and_the_engine_given_back() {
    for (at, want) in [(5usize, Failure::Checksum { block: 0 }), (200, Failure::Checksum { block: 1 }), (0, Failure::Header)] {
        let mut e = Engine::new(AUX3);
        if at == 0 { e.sink.edid[0] = 1; e.sink.edid[127] = e.sink.edid[127].wrapping_sub(1); } else { e.sink.edid[at] ^= 0x55; }
        let store = e.store();
        let mut out = Lines(vec![]);
        let (r, _) = aux::session(AUX3, &store, &mut e, &mut out, |a| { let mut b = [0u8; 256]; a.edid(&mut b) });
        assert_eq!(r, Err(want));
        as_found(&e, &store);
    }
}

#[test]
fn a_defer_is_tried_again_after_a_wait_and_too_many_end_it() {
    let mut e = Engine::new(AUX3);
    e.sink.defers = 3;
    let (r, s) = caps_read(&mut e);
    assert!(r.is_ok());
    assert_eq!((s.requests, s.defers), (4, 3));
    let mut e = Engine::new(AUX3);
    e.sink.defers = aux::MAX_DEFERS + 1;
    let store = e.store();
    let (r, s) = caps_read(&mut e);
    assert_eq!(r, Err(Failure::Deferred { address: 0 }));
    assert_eq!(s.requests, aux::MAX_DEFERS + 1);
    as_found(&e, &store);
}

#[test]
fn a_nack_ends_the_session_at_once() {
    let mut e = Engine::new(AUX3);
    e.sink.nack = vec![0];
    let store = e.store();
    let (r, s) = caps_read(&mut e);
    assert_eq!(r, Err(Failure::Nack { address: 0, code: 1 }));
    assert_eq!(s.requests, 1);
    as_found(&e, &store);
}

#[test]
fn a_sink_that_does_not_answer_is_tried_three_times_more_then_given_up() {
    let mut e = Engine::new(AUX3);
    e.sink.silent = u32::MAX;
    let store = e.store();
    let (r, s) = caps_read(&mut e);
    assert!(matches!(r, Err(Failure::Timeout { .. })), "{:?}", r);
    assert_eq!(s.requests, aux::MAX_TIMEOUTS + 1);
    as_found(&e, &store);
    // Two silences, then an answer: read.
    let mut e = Engine::new(AUX3);
    e.sink.silent = 2;
    assert!(caps_read(&mut e).0.is_ok());
    // An invalid reply is tried twice more.
    let mut e = Engine::new(AUX3);
    e.sink.invalid = u32::MAX;
    let (r, s) = caps_read(&mut e);
    assert!(matches!(r, Err(Failure::Invalid { .. })), "{:?}", r);
    assert_eq!(s.requests, aux::MAX_INVALID + 1);
}

#[test]
fn the_hpd_gone_ends_it_without_a_retry() {
    let mut e = Engine::new(AUX3);
    e.sink.unplugged = true;
    let store = e.store();
    let (r, s) = caps_read(&mut e);
    assert!(matches!(r, Err(Failure::HpdGone { .. })), "{:?}", r);
    assert_eq!(s.requests, 1);
    as_found(&e, &store);
}

#[test]
fn the_dmcu_holding_the_engine_or_a_refused_grant_writes_nothing_of_the_transfer() {
    let mut e = Engine::new(AUX3);
    e.dmcu = true;
    let (r, s) = caps_read(&mut e);
    assert!(matches!(r, Err(Failure::Held { .. })), "{:?}", r);
    assert!(e.written().is_empty(), "{:X?}", e.written());
    assert_eq!(s.requests, 0);
    // Not granted: asked, given back, everything put back; no request sent.
    let mut e = Engine::new(AUX3);
    e.deny = true;
    let store = e.store();
    let (r, s) = caps_read(&mut e);
    assert_eq!(r, Err(Failure::NotGranted { status: 0 }));
    assert_eq!(s.requests, 0);
    as_found(&e, &store);
}

#[test]
fn nothing_is_written_with_step_1_unread_or_no_sink_on_the_hpd() {
    let mut e = Engine::new(AUX3);
    let mut out = Lines(vec![]);
    let (r, _) = aux::session(AUX3, &Store::default(), &mut e, &mut out, |a| a.dpcd_write(0x600, &[1]));
    assert_eq!(r, Err(Failure::NotRead));
    e.regs.insert(reg(R::HpdIntStatus, 3), 0);
    let store = e.store();
    let (r, _) = aux::session(AUX3, &store, &mut e, &mut out, |a| a.dpcd_write(0x600, &[1]));
    assert_eq!(r, Err(Failure::NoSink));
    assert!(e.written().is_empty());
}

#[test]
fn the_engine_is_enabled_with_a_reset_watches_the_lines_hpd_and_its_pads_are_in_aux_mode_while_it_runs() {
    let mut e = Engine::new(AUX3);
    let store = e.store();
    assert!(caps_read(&mut e).0.is_ok());
    // At GO: the pad in AUX mode, out of I2C mode.
    assert_eq!(e.pads_at_go, vec![(1, 0)]);
    // AUX_CONTROL written with the enable and the reset, then the reset let go; HPD 4 selected.
    let control: Vec<u32> = e.ev.iter().filter_map(|x| match x { Ev::Write(o, v) if *o == reg(R::AuxControl, 3) => Some(*v), _ => None }).collect();
    assert_eq!(AUX_EN.get(control[0]) + AUX_RESET.get(control[0]), 2);
    assert_eq!(AUX_RESET.get(control[1]), 0);
    assert_eq!(AUX_HPD_SEL.get(control[2]), 3);
    as_found(&e, &store);
    // An engine the firmware left on and watching HPD 4, its pad in AUX mode: none of that is written.
    let mut e = Engine::new(AUX3).as_used();
    let store = e.store();
    assert!(caps_read(&mut e).0.is_ok());
    for o in [reg(R::AuxControl, 3), reg(R::DcGpioDdc4Mask, 0)] { assert!(!e.written().contains(&o), "{:05X} written", o); }
    as_found(&e, &store);
}

#[test]
fn only_the_lines_engine_and_pads_are_written_and_dp_1_never_touches_dp_2s() {
    for line in [AUX3, AUX2] {
        let mut e = Engine::new(line);
        let store = e.store();
        let mut out = Lines(vec![]);
        let (r, _) = aux::session(line, &store, &mut e, &mut out, |a| { let mut b = [0u8; 256]; a.edid(&mut b)?; a.dpcd_write(0x600, &[1]) });
        r.unwrap();
        let allowed: Vec<u32> = line.writes().iter().map(|&(r, i)| reg(r, i)).collect();
        for o in e.written() { assert!(allowed.contains(&o), "{} wrote {:05X}", line.name, o); }
        let other = if line == AUX3 { AUX2 } else { AUX3 };
        for (r, i) in other.writes() { if r != R::DcGpioAuxCtrl5 { assert!(!e.written().contains(&reg(r, i)), "{} wrote {}'s {}", line.name, other.name, r.name()); } }
        as_found(&e, &store);
    }
    // The guard refuses another engine's register outright.
    assert!(light::writable_at(&AUX3.writes(), R::AuxSwData.at(2).unwrap()).is_err());
    assert!(light::writable_at(&AUX3.writes(), R::AuxSwData.at(3).unwrap()).is_ok());
}

#[test]
fn the_registers_are_the_headers() {
    // dcn_2_1_0_offset.h (Linux v7.0): segment 2 dwords.
    let seg2 = |d: u32| (0x34C0 + d) * 4;
    assert_eq!(reg(R::AuxControl, 0), seg2(0x1F50));
    assert_eq!(reg(R::AuxControl, 3), seg2(0x1FA4));
    assert_eq!(reg(R::AuxControl, 2), seg2(0x1F88));
    assert_eq!(reg(R::AuxSwData, 3), seg2(0x1FAA));
    assert_eq!(reg(R::AuxDphyRxControl1, 0), seg2(0x1F5B));
    assert_eq!(reg(R::DcGpioDdc4Mask, 0), seg2(0x28DC));
    assert_eq!(reg(R::DcGpioDdc3Mask, 0), seg2(0x28D8));
    assert_eq!(reg(R::HpdIntStatus, 3), seg2(0x1F2C));
    assert_eq!(reg(R::DpLinkCntl, 4), seg2(0x2508));
    assert_eq!(reg(R::DpMsaTimingParam4, 0), seg2(0x214F));
    assert_eq!(reg(R::RdpcsPhyCntl6, 4), seg2(0x2CA6));
    assert_eq!(reg(R::RdpcsPhyCntl6, 3), seg2(0x2BCE));
    assert_eq!(reg(R::DpDtoPhase, 1), (0xC0 + 0x85) * 4);
    assert_eq!(reg(R::DpDtoModulo, 0), (0xC0 + 0x82) * 4);
}

// --- phase 1's use of it (usbc.rs) ---

impl light::Canvas for Engine {
    fn row(&mut self, _y: usize, _pitch: usize, _pixels: &[u32]) -> bool { false }
    fn sample(&mut self, _x: usize, _y: usize, _pitch: usize) -> Option<u32> { None }
}
impl light::Screens for Engine {
    fn offer(&mut self, _w: u16, _h: u16, _p: u32) -> Result<(), light::ScreenRefused> { Err(light::ScreenRefused::Unavailable) }
    fn gone(&mut self) -> Result<(), light::ScreenRefused> { Err(light::ScreenRefused::Unavailable) }
}

/// A sink with DPCD 1.2's capabilities (HBR2, four lanes, enhanced framing, TPS3, down-spread) and a 2560x1600 EDID.
fn dp_sink(e: &mut Engine) {
    e.sink.dpcd[..4].copy_from_slice(&[0x12, 0x14, 0xC4, 0x01]);
    // The EDID's first detailed timing, preferred: 268.5 MHz, 2560 + 160 (48, 32), 1600 + 46 (3, 10), +h -v.
    let d = [0xE2u8, 0x68, 0x00, 0xA0, 0xA0, 0x40, 0x2E, 0x60, 0x30, 0x20, 0x3A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1A];
    e.sink.edid[0x36..0x36 + 18].copy_from_slice(&d);
    e.sink.edid[18] = 1;
    e.sink.edid[19] = 4;
    let sum = e.sink.edid[..127].iter().fold(0u8, |s, x| s.wrapping_add(*x));
    e.sink.edid[127] = 0u8.wrapping_sub(sum);
}
fn usbc_store(e: &mut Engine) -> Store {
    let mut s = Store::default();
    let mut out = Lines(vec![]);
    batches::read_usbc(e, &mut out, &mut s);
    s
}
fn release() -> setting::Plan { setting::plan(setting::Setting::Light, setting::Bringup::RELEASE) }
/// Phase 1's release (213-DRV-0127): sinks read and followed, none lit.
fn dpcd() -> setting::Plan { setting::plan(setting::Setting::Light, setting::Bringup { usb_c: setting::UsbC::Dpcd, ..setting::Bringup::RELEASE }) }

#[test]
fn the_usb_c_lines_agree_across_batch_15_aux_and_dp() {
    for (i, (name, hpd, engine, phy)) in batches::USBC_LINES.iter().copied().enumerate() {
        let l = aux::LINES[i];
        assert_eq!((name, hpd, engine, phy), (l.output, l.hpd, l.engine, l.phy));
        assert_eq!((dp::OUTPUTS[i].hpd, dp::OUTPUTS[i].phy), (hpd, phy));
        assert_eq!(dp::line_of(&dp::OUTPUTS[i]), Some(l));
        assert_eq!(dp::name(&dp::OUTPUTS[i]), name);
    }
}

#[test]
fn batch_15_reads_only_and_reads_a_lines_dig_dp_block_and_phy_only_with_a_sink_the_phy_last() {
    let mut e = Engine::new(AUX3);
    let mut out = Lines(vec![]);
    let mut s = Store::default();
    let r = batches::read_usbc(&mut e, &mut out, &mut s);
    assert!(e.written().is_empty());
    let read: Vec<u32> = e.ev.iter().filter_map(|x| if let Ev::Read(o) = x { Some(*o) } else { None }).collect();
    assert_eq!(read.len(), r.registers_read);
    // Never the AUX buffer (a read moves its index); DP-2's DIG E, DP E and PHY E read, its PHY last; DP-1's none of them.
    for i in 0..5 { assert!(!read.contains(&reg(R::AuxSwData, i))); }
    assert_eq!(*read.last().unwrap(), reg(R::RdpcsPhyCntl6, 4));
    for (r, i) in [(R::DigBeCntl, 4), (R::DpLinkCntl, 4), (R::DpMsaTimingParam4, 4), (R::DpDtoModulo, 3)] { assert!(read.contains(&reg(r, i)), "{} {}", r.name(), i); }
    for (r, i) in [(R::DigBeCntl, 3), (R::DpLinkCntl, 3), (R::RdpcsPhyCntl6, 3)] { assert!(!read.contains(&reg(r, i)), "{} {} read without a sink", r.name(), i); }
    assert!(out.0.iter().any(|l| l == "B15 DP-1: HPD 3 SENSES NO SINK: ITS DIG, DP BLOCK AND PHY NOT READ"), "{:#?}", out.0);
    assert!(out.0.iter().any(|l| l.starts_with("B15 DP-2 PHY E'S ALTERNATE MODE: DISPLAYPORT 1, FOUR LANES 1, ACK 0, REF CLK 1")), "{:#?}", out.0);
    assert!(s.get(R::AuxArbControl, 3).is_some() && s.get(R::RdpcsPhyCntl6, 4).is_some());
    // Within display's 180 bytes a line (the log keeps 200 a record, with its prefix).
    for l in &out.0 { assert!(l.len() <= 180, "{} bytes: {}", l.len(), l); }
    // No sink on either line: nothing of either PHY read.
    let mut e = Engine::new(AUX3);
    e.regs.insert(reg(R::HpdIntStatus, 3), 0);
    batches::read_usbc(&mut e, &mut Lines(vec![]), &mut Store::default());
    assert!(!e.ev.iter().any(|x| matches!(x, Ev::Read(o) if *o == reg(R::RdpcsPhyCntl6, 4) || *o == reg(R::RdpcsPhyCntl6, 3))));
}

#[test]
fn at_start_the_firmwares_usb_c_screen_is_read_over_aux_and_nothing_of_its_pipe_written() {
    let mut e = Engine::new(AUX3).as_used();
    dp_sink(&mut e);
    e.sink.dpcd[0x100..0x102].copy_from_slice(&[0x14, 0x84]);
    e.sink.dpcd[0x202..0x205].copy_from_slice(&[0x77, 0x77, 0x01]);
    let store = usbc_store(&mut e);
    e.ev.clear();
    let (mut say, mut out) = (Lines(vec![]), Lines(vec![]));
    usbc::at_start(&dpcd(), &store, Some(&mut e), Some(4), &mut say, &mut out);
    let allowed: Vec<u32> = AUX3.writes().iter().map(|&(r, i)| reg(r, i)).collect();
    for o in e.written() { assert!(allowed.contains(&o), "{:05X} written", o); }
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: THE FIRMWARE'S OWN SCREEN (PHY E DRIVES IT): LEFT AS IT IS")), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: THE LINK AS SET: HBR2 x 4 LANES (0x100 14, 0x101 84); LANES 0-3 7777")), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: DPCD 1.2: AT MOST HBR2 x 4 LANES; ENHANCED FRAMING 1, TPS3 1, TPS4 0")), "{:#?}", say.0);
    assert!(out.0.iter().any(|l| l.contains("D PREFERRED: 2560x1600") ), "{:#?}", out.0);
    // The firmware's screen gets no link chosen; the engine is as batch 15 found it.
    assert!(!say.0.iter().any(|l| l.contains("WOULD GO OVER")));
    for l in say.0.iter().chain(&out.0) { assert!(l.len() <= 180, "{} bytes: {}", l.len(), l); }
    for (r, i) in AUX3.restored() { assert_eq!(e.regs[&reg(r, i)], store.get(r, i).unwrap()); }
}

#[test]
fn at_start_a_sink_no_one_drives_is_read_and_its_link_chosen_not_lit() {
    let mut e = Engine::new(AUX3);
    dp_sink(&mut e);
    let store = usbc_store(&mut e);
    let (mut say, mut out) = (Lines(vec![]), Lines(vec![]));
    usbc::at_start(&dpcd(), &store, Some(&mut e), Some(0), &mut say, &mut out);
    assert!(say.0.iter().any(|l| l == "DP-2: A SINK NO ONE DRIVES: READ OVER AUX3; NOT LIT IN THIS BUILD"), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: ITS MODE 2560x1600 AT 268500 KHZ WOULD GO OVER HBR x 4 LANES")), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-1: HPD 3 SENSES NO SINK")));
    for l in &say.0 { assert!(l.len() <= 180 && !l.starts_with("DP-2: DP-2"), "{} bytes: {}", l.len(), l); }
    // Under the read setting batch 15 is all: no AUX transfer.
    let mut e = Engine::new(AUX3);
    let store = usbc_store(&mut e);
    e.ev.clear();
    let read = setting::plan(setting::Setting::Read, setting::Bringup::RELEASE);
    usbc::at_start(&read, &store, Some(&mut e), None, &mut Lines(vec![]), &mut Lines(vec![]));
    assert!(e.written().is_empty() && e.requests.is_empty());
}

#[test]
fn a_plug_after_boot_is_counted_once_settled_awaited_in_the_alternate_mode_and_read() {
    let mut e = Engine::new(AUX3);
    dp_sink(&mut e);
    e.regs.insert(reg(R::HpdIntStatus, 3), 0);
    e.regs.insert(reg(R::HpdControl, 3), DC_HPD_EN.put(1));
    let mut say = Lines(vec![]);
    let mut f = usbc::Follow::new(&dpcd(), &mut e, Some(0), [None; 2], &mut say).unwrap();
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: HPD 4 FOLLOWED EVERY 50 MS")), "{:#?}", say.0);
    // The monitor in: the HPD up; the platform enters the alternate mode 30 ms later.
    e.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let (mut say, mut out) = (Lines(vec![]), Lines(vec![]));
    let mut polls = 0;
    while f.plugs == 0 && polls < 40 {
        if polls == 9 { e.alt_at = Some(e.clock + 30_000); }
        f.poll(&mut e, None, &mut say, &mut out);
        e.clock += 50_000;
        polls += 1;
    }
    assert_eq!(f.plugs, 1);
    assert!((10..=13).contains(&polls), "counted after {} polls", polls);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: THE ALTERNATE MODE AFTER ") && l.contains("DISPLAYPORT, FOUR LANES 1")), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: ITS MODE 2560x1600 AT 268500 KHZ WOULD GO OVER HBR x 4 LANES")), "{:#?}", say.0);
    let allowed: Vec<u32> = AUX3.writes().iter().map(|&(r, i)| reg(r, i)).collect();
    for o in e.written() { assert!(allowed.contains(&o), "{:05X} written", o); }
    // A blip shorter than the settling is not counted; the unplug is, and named.
    e.regs.insert(reg(R::HpdIntStatus, 3), 0);
    f.poll(&mut e, None, &mut say, &mut out);
    e.clock += 50_000;
    e.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    for _ in 0..20 { f.poll(&mut e, None, &mut say, &mut out); e.clock += 50_000; }
    assert_eq!((f.plugs, f.unplugs), (1, 0));
    e.regs.insert(reg(R::HpdIntStatus, 3), 0);
    for _ in 0..20 { f.poll(&mut e, None, &mut say, &mut out); e.clock += 50_000; }
    assert_eq!(f.unplugs, 1);
    assert!(say.0.iter().any(|l| l == "DP-2: UNPLUGGED (HPD 4); NOTHING OF IT WAS LIT"), "{:#?}", say.0);
}

#[test]
fn a_replug_of_the_firmwares_usb_c_screen_runs_nothing_and_a_plug_that_never_enters_the_mode_is_not_read() {
    let mut e = Engine::new(AUX3).as_used();
    dp_sink(&mut e);
    e.regs.insert(reg(R::HpdControl, 3), DC_HPD_EN.put(1));
    let mut f = usbc::Follow::new(&dpcd(), &mut e, Some(4), [None; 2], &mut Lines(vec![])).unwrap();
    let (mut say, mut out) = (Lines(vec![]), Lines(vec![]));
    e.regs.insert(reg(R::HpdIntStatus, 3), 0);
    for _ in 0..20 { f.poll(&mut e, None, &mut say, &mut out); e.clock += 50_000; }
    e.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    for _ in 0..20 { f.poll(&mut e, None, &mut say, &mut out); e.clock += 50_000; }
    assert_eq!((f.plugs, f.unplugs), (1, 1));
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: UNPLUGGED (HPD 4): THE FIRMWARE'S OWN SCREEN; NOTHING RUN")), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: PLUGGED (HPD 4): THE FIRMWARE'S OWN SCREEN; NOTHING RUN, ITS LINK NOT TRAINED AGAIN")), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: THE LINK AS SET:")), "its link's status not read: {:#?}", say.0);
    assert!(!say.0.iter().any(|l| l.contains("WOULD GO OVER")));
    // A sink whose platform never gives DisplayPort the lanes: the wait ends at 200 ms and no AUX transfer is made.
    let mut e = Engine::new(AUX3);
    e.regs.insert(reg(R::HpdIntStatus, 3), 0);
    e.regs.insert(reg(R::HpdControl, 3), DC_HPD_EN.put(1));
    e.alt_at = Some(u64::MAX);
    let mut f = usbc::Follow::new(&dpcd(), &mut e, None, [None; 2], &mut Lines(vec![])).unwrap();
    e.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let mut say = Lines(vec![]);
    for _ in 0..20 { f.poll(&mut e, None, &mut say, &mut Lines(vec![])); e.clock += 50_000; }
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: NOT IN THE ALTERNATE MODE AFTER ")), "{:#?}", say.0);
    assert!(e.requests.is_empty() && e.written().is_empty());
}
