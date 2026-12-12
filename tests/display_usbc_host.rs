// Host cases of display's USB-C lighting (213-DRV-0127, phase 2) on one model of DCN 2.1's blocks, its AUX engine, a USB-C
// PHY's alternate mode and a DisplayPort sink that trains as its settings say: a sink plugged in after boot lit in all
// sixteen stages on a free pipe, its link trained over AUX and its picture offered; the fallback to a slower rate after
// clock recovery fails and to fewer lanes after equalization fails, and a link no fallback carries refused and undone;
// an unplug that lets the screen go first, stops the stream, turns the PHY off, gives it back and puts every register back,
// and a replug that lights it again; the pipe chosen beside display's lit runs; the follower's events; and the firmware's
// own USB-C link trained again after a replug, touching only its DP blocks and its PHY. Models, not proofs (MC-12.2).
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

use aux::AUX3;
use batches::{Bus, Out, Store};
use dcn::{field::*, Pipe, Reg, R};
use dp::{Link, DP_2};
use light::{Canvas, Choice, Clock, Failure, Firmware, Light, LinkFail, Outcome, Poke, Refusal, Refused, ScreenRefused, Screens, Writable};
use std::collections::HashMap;
use std::fmt;

fn reg(r: R, i: u8) -> u32 { r.at(i).unwrap().offset() }

// --- the model ---

/// The sink: its DPCD and EDID, and how its training goes: clock recovery locks at `need_swing` or more and at a rate of
/// `cr_max_rate` or less, asking for `need_swing` until then; equalization ends on `eq_max_lanes` lanes or fewer.
struct Sink { dpcd: Vec<u8>, edid: Vec<u8>, i2c: usize, need_swing: u8, cr_max_rate: u8, eq_max_lanes: u8, trainings: u32 }

#[derive(Clone, Debug, PartialEq)]
enum Ev { Write(u32, u32), Offer(u16, u16, u32), Gone, Dpcd(u32, Vec<u8>) }

struct M {
    regs: HashMap<u32, u32>, clock: u64, ev: Vec<Ev>, frame_us: u64,
    // The AUX engine's buffer and index (DP_AUX3).
    buf: [u8; 32], index: usize, sink: Sink,
    // The platform has given DisplayPort the PHY's lanes.
    alt: bool,
    surface: Vec<u32>,
    // PHY statuses a VBIOS table polls: bits that read as set, and acknowledges that read as their request (one lower).
    set: Vec<(u32, u32)>, ack: Vec<(u32, u32)>,
}

/// The firmware's pipe as on the Ryzen with no USB-C monitor at power-on: OTG0, OPP0, HUBP0, front end and PHY A.
const FW: Firmware = Firmware { otg: 0, opp: 0, dig_fe: 0, phy: 0, hubps: [true, false, false, false] };
/// DP-2's run: OTG1 and OPP1, front end and back end E.
const CHOICE: Choice = Choice { pipe: Pipe { otg: 1, opp: 1, dig_fe: 4 }, output: DP_2, attached: [false; 4] };
const P2560: timing::Timing = timing::Timing { pixel_khz: 268_500, h_active: 2560, h_front: 48, h_sync: 32, h_back: 80, v_active: 1600, v_front: 3, v_sync: 10,
    v_back: 33, h_sync_positive: true, v_sync_positive: false, interlaced: false };
const P720: timing::Timing = timing::Timing { pixel_khz: 74_250, h_active: 1280, h_front: 110, h_sync: 40, h_back: 220, v_active: 720, v_front: 5, v_sync: 5,
    v_back: 20, h_sync_positive: true, v_sync_positive: true, interlaced: false };

/// The LG's DPCD as phase 1 read it: 1.2, HBR2 x 4, enhanced framing, TPS3, down-spread.
fn lg_dpcd() -> Vec<u8> { let mut d = vec![0u8; 0x2300]; d[..4].copy_from_slice(&[0x12, 0x14, 0xC4, 0x01]); d }
/// A one-block EDID whose preferred timing is the LG's 2560x1600 (synthetic around that timing).
fn lg_edid() -> Vec<u8> {
    let mut b = vec![0u8; 256];
    b[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
    b[18] = 1; b[19] = 4;
    b[0x36..0x36 + 18].copy_from_slice(&[0xE2, 0x68, 0x00, 0xA0, 0xA0, 0x40, 0x2E, 0x60, 0x30, 0x20, 0x3A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1A]);
    let s = b[..127].iter().fold(0u8, |s, x| s.wrapping_add(*x));
    b[127] = 0u8.wrapping_sub(s);
    b
}

impl M {
    fn new() -> M {
        let mut m = M { regs: HashMap::new(), clock: 0, ev: vec![], frame_us: 16_675, buf: [0; 32], index: 0,
                        sink: Sink { dpcd: lg_dpcd(), edid: lg_edid(), i2c: 0, need_swing: 1, cr_max_rate: 0x1E, eq_max_lanes: 4, trainings: 0 }, alt: true, surface: vec![],
                        set: vec![], ack: vec![] };
        // The firmware's pipe: a value in each of its registers, so that a change shows; its OTG running.
        let l = Light::new_dp(FW, CHOICE, P2560, dl(Link { rate: 0x0A, lanes: 4 })).unwrap();
        let mut n = 0;
        for r in dcn::ALL { for i in 0..r.instances() { let o = reg(r, i); if l.guard().check(Reg::new(o).unwrap()) == Err(Refused::Firmware(o)) { m.regs.insert(o, 0x1000 + n); n += 1; } } }
        m.regs.insert(reg(R::OtgControl, 0), 0x0001_0001);
        // DP-2's HPD senses the sink; its AUX engine off, its pads in I2C mode, as batch 15 read them on the Ryzen.
        m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
        m.regs.insert(reg(R::HpdControl, 3), DC_HPD_EN.put(1));
        m.regs.insert(reg(R::DcGpioAuxCtrl5, 0), 0x0001_F2AA);
        m.regs.insert(reg(R::AuxControl, 3), 0x0104_0000);
        // PHY E given back to the platform: the acknowledge set, its reference clock off.
        m.regs.insert(reg(R::RdpcsPhyCntl6, 4), RDPCS_PHY_DPALT_DISABLE_ACK.put(1));
        m
    }
    fn aux(r: R) -> u32 { reg(r, AUX3.engine) }
    fn writes(&self) -> Vec<(u32, u32)> { self.ev.iter().filter_map(|x| if let Ev::Write(o, v) = x { Some((*o, *v)) } else { None }).collect() }
    fn dpcd_writes(&self) -> Vec<(u32, Vec<u8>)> { self.ev.iter().filter_map(|x| if let Ev::Dpcd(a, d) = x { Some((*a, d.clone())) } else { None }).collect() }
    fn g(&self, r: R, i: u8) -> u32 { self.regs.get(&reg(r, i)).copied().unwrap_or(0) }

    // The sink's training state after a write of its training registers.
    fn train(&mut self) {
        let s = &mut self.sink;
        let d = &mut s.dpcd;
        let (rate, lanes, pattern) = (d[0x100], d[0x101] & 0x1F, d[0x102] & 0x0F);
        if pattern == 0 { return; }
        let swing = (0..lanes as usize).map(|n| d[0x103 + n] & 3).min().unwrap_or(0);
        let cr = rate <= s.cr_max_rate && swing >= s.need_swing;
        let eq = cr && pattern != 1 && lanes <= s.eq_max_lanes;
        let nib = cr as u8 | if eq { 6 } else { 0 };
        let lane = |n: u8| if n < lanes { nib } else { 0 };
        d[0x202] = lane(0) | lane(1) << 4;
        d[0x203] = lane(2) | lane(3) << 4;
        d[0x204] = eq as u8;
        let ask = s.need_swing | s.need_swing << 4;
        d[0x206] = ask;
        d[0x207] = ask;
    }

    fn serve(&mut self, bytes: usize) -> Vec<u8> {
        let b = self.buf;
        let command = b[0] & 0xF0;
        let address = ((b[0] & 0xF) as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        let length = if bytes > 3 { b[3] as usize + 1 } else { 0 };
        match command & 0xB0 {
            aux::NATIVE_READ => { let mut r = vec![0]; r.extend_from_slice(&self.sink.dpcd[address as usize..address as usize + length]); r }
            aux::NATIVE_WRITE => {
                let data = b[4..4 + length].to_vec();
                self.sink.dpcd[address as usize..address as usize + length].copy_from_slice(&data);
                self.ev.push(Ev::Dpcd(address, data));
                if address == 0x102 { self.sink.trainings += 1; }
                if (0x102..0x107).contains(&address) { self.train(); }
                vec![0]
            }
            aux::I2C_WRITE => { if length > 0 { self.sink.i2c = b[4] as usize; } vec![0] }
            _ => { let mut r = vec![0]; for _ in 0..length { r.push(self.sink.edid[self.sink.i2c % 256]); self.sink.i2c += 1; } r }
        }
    }
}

impl Bus for M {
    fn read(&mut self, r: Reg) -> Option<u32> {
        self.clock += 10;
        let o = r.offset();
        if (0..4).any(|t| reg(R::OtgStatusFrameCount, t) == o) { return Some((self.clock / self.frame_us) as u32); }
        if o == M::aux(R::AuxSwData) { let v = AUX_SW_DATA.put(self.buf[self.index % 32] as u32); self.index += 1; return Some(v); }
        let mut v = *self.regs.get(&o).unwrap_or(&0);
        for &(at, bits) in &self.set { if at == o { v |= bits; } }
        for &(at, ack) in &self.ack { if at == o { v = (v & !ack) | ((v & (ack >> 1)) << 1); } }
        if o == reg(R::RdpcsPhyCntl6, 4) {
            let kept = RDPCS_PHY_DPALT_DISABLE_ACK.mask() | RDPCS_PHY_DP_REF_CLK_EN.mask();
            return Some(v & kept | RDPCS_PHY_DPALT_DISABLE.put(!self.alt as u32) | RDPCS_PHY_DPALT_DP4.put(1));
        }
        // The stream's status follows its enable.
        if (0..5).any(|d| reg(R::DpVidStreamCntl, d) == o) { return Some(v & !DP_VID_STREAM_STATUS.mask() | DP_VID_STREAM_STATUS.put(DP_VID_STREAM_ENABLE.get(v))); }
        Some(v)
    }
}
impl Poke for M {
    fn write(&mut self, w: Writable, v: u32) {
        let o = w.reg().offset();
        self.ev.push(Ev::Write(o, v));
        if o == M::aux(R::AuxSwData) {
            if AUX_SW_AUTOINCREMENT_DISABLE.get(v) == 1 { self.index = AUX_SW_INDEX.get(v) as usize; }
            if AUX_SW_DATA_RW.get(v) == 0 { self.buf[self.index % 32] = AUX_SW_DATA.get(v) as u8; self.index += 1; }
            return;
        }
        // The alternate mode's own bits are the platform's: only the acknowledge and the reference clock are kept.
        if o == reg(R::RdpcsPhyCntl6, 4) { self.regs.insert(o, v & (RDPCS_PHY_DPALT_DISABLE_ACK.mask() | RDPCS_PHY_DP_REF_CLK_EN.mask())); return; }
        if o == M::aux(R::AuxControl) { self.regs.insert(o, (v & !AUX_RESET_DONE.mask()) | AUX_RESET_DONE.put(AUX_RESET.get(v))); return; }
        if o == M::aux(R::AuxArbControl) {
            let status = if AUX_SW_DONE_USING_AUX_REG.get(v) == 1 { 0 } else if AUX_SW_USE_AUX_REG_REQ.get(v) == 1 { 1 } else { 0 };
            self.regs.insert(o, (v & !(AUX_REG_RW_CNTL_STATUS.mask() | AUX_SW_DONE_USING_AUX_REG.mask())) | AUX_REG_RW_CNTL_STATUS.put(status));
            return;
        }
        if o == M::aux(R::AuxInterruptControl) && AUX_SW_DONE_ACK.get(v) == 1 {
            let s = self.regs.get(&M::aux(R::AuxSwStatus)).copied().unwrap_or(0);
            self.regs.insert(M::aux(R::AuxSwStatus), s & !AUX_SW_DONE.mask());
            return;
        }
        if o == M::aux(R::AuxSwControl) && AUX_SW_GO.get(v) == 1 {
            let reply = self.serve(AUX_SW_WR_BYTES.get(v) as usize);
            self.buf[..reply.len()].copy_from_slice(&reply);
            self.regs.insert(M::aux(R::AuxSwStatus), AUX_SW_DONE.put(1) | AUX_SW_REPLY_BYTE_COUNT.put(reply.len() as u32));
            return;
        }
        // The stream's status is the hardware's: never kept.
        if (0..5).any(|d| reg(R::DpVidStreamCntl, d) == o) { self.regs.insert(o, v & !DP_VID_STREAM_STATUS.mask()); return; }
        // The status bits that follow their requests: clocks on, the generator running.
        let v = if (0..4).any(|t| reg(R::OptcInputClockControl, t) == o) { (v & !4) | ((v >> 1) & 1) << 2 }
            else if (0..4).any(|t| reg(R::OtgClockControl, t) == o) { (v & !0x100) | (v & 1) << 8 }
            else if (0..4).any(|t| reg(R::OtgControl, t) == o) { (v & !0x1_0000) | (v & 1) << 16 } else { v };
        self.regs.insert(o, v);
    }
}
impl Clock for M {
    fn now_us(&mut self) -> u64 { self.clock }
    fn delay_us(&mut self, us: u32) { self.clock += us as u64; }
}
impl Screens for M {
    fn offer(&mut self, w: u16, h: u16, pitch: u32) -> Result<(), ScreenRefused> { self.ev.push(Ev::Offer(w, h, pitch)); Ok(()) }
    fn gone(&mut self) -> Result<(), ScreenRefused> { self.ev.push(Ev::Gone); Ok(()) }
}
impl Canvas for M {
    fn row(&mut self, y: usize, pitch: usize, pixels: &[u32]) -> bool {
        if (y + 1) * pitch * 4 > light::SURFACE_BYTES { return false; }
        if self.surface.is_empty() { self.surface = vec![0; light::SURFACE_BYTES / 4]; }
        self.surface[y * pitch..][..pixels.len()].copy_from_slice(pixels);
        true
    }
    fn sample(&mut self, x: usize, y: usize, pitch: usize) -> Option<u32> { self.surface.get(y * pitch + x).copied() }
}

struct Log(Vec<String>);
impl Out for Log {
    fn line(&mut self, a: fmt::Arguments) { self.0.push(a.to_string()); }
    fn pause(&mut self, _: u32) {}
}

// --- synthetic VBIOS tables: 12 sets OTG1's DTO phase, 76 writes PHY E's RDPCSTX_PHY_CNTL0 ---

fn image(tables: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut b = vec![0u8; 0x400];
    b[0] = 0x55; b[1] = 0xAA;
    b[0x48..0x4A].copy_from_slice(&0x100u16.to_le_bytes());
    b[0x104..0x108].copy_from_slice(b"ATOM");
    b[0x11E..0x120].copy_from_slice(&0x200u16.to_le_bytes());
    b[0x120..0x122].copy_from_slice(&0x300u16.to_le_bytes());
    b[0x200..0x202].copy_from_slice(&(4u16 + 2 * 81).to_le_bytes());
    b[0x300..0x302].copy_from_slice(&(4u16 + 2 * 34).to_le_bytes());
    for (index, code) in tables {
        let at = b.len();
        b.extend_from_slice(&((6 + code.len()) as u16).to_le_bytes());
        b.extend_from_slice(&[1, 1, 0, 0]);
        b.extend_from_slice(code);
        let e = 0x204 + 2 * *index as usize;
        b[e..e + 2].copy_from_slice(&(at as u16).to_le_bytes());
    }
    b
}
fn mov(byte: u32, v: u32) -> Vec<u8> { let mut c = vec![1, 5]; c.extend_from_slice(&((byte / 4) as u16).to_le_bytes()); c.extend_from_slice(&v.to_le_bytes()); c }
const PHY_E_CNTL0: u32 = (0x34C0 + 0x2940 + 4 * 0xD8) * 4;
fn tables() -> Vec<u8> { image(&[(12, [mov(reg(R::DpDtoPhase, 1), 0x1234), vec![91]].concat()), (76, [mov(PHY_E_CNTL0, 0x0020_0001), vec![91]].concat())]) }
/// The ACPI VFCT table around an image for 1002:1638, as init grants it.
fn vfct(image: &[u8]) -> Vec<u8> {
    let mut t = vec![0u8; 0x40 + 28];
    t[..4].copy_from_slice(b"VFCT");
    t[52..56].copy_from_slice(&0x40u32.to_le_bytes());
    t[0x40 + 12..0x40 + 14].copy_from_slice(&0x1002u16.to_le_bytes());
    t[0x40 + 14..0x40 + 16].copy_from_slice(&0x1638u16.to_le_bytes());
    t[0x40 + 24..0x40 + 28].copy_from_slice(&(image.len() as u32).to_le_bytes());
    t.extend_from_slice(image);
    let len = t.len() as u32;
    t[4..8].copy_from_slice(&len.to_le_bytes());
    t
}

// --- a DP run ---

fn caps() -> dp::Caps { dp::Caps::parse(&lg_dpcd()[..16].try_into().unwrap(), None) }
const FOUR: dp::AltMode = dp::AltMode { dp: true, four_lanes: true, ack: false, ref_clk: true };
fn dl(link: Link) -> light::DpLink { light::DpLink { line: AUX3, caps: caps(), alt: FOUR, link } }
fn reference() -> light::Reference {
    let mut copies = [0u32; light::COPIED.len()];
    for (i, c) in copies.iter_mut().enumerate() { *c = 0x00C0_0000 | i as u32; }
    copies[light::COPIED.len() - 1] = 0x00FF_0002;
    light::Reference { pipe: 0, otg: 0, h_total: 1791, v_total: 797, h_blank_end: 112, v_blank_end: 30, width: 1366, ref_to_pix: 0x14E5E, per_htotal: 0x1E641,
        refcyc_h_blank_end: 0x35, dlg_v_blank_end: 0x13, line_delivery: 0, req_delivery: 0, pitch_field: 1408, line_delivery_pre: 0, req_delivery_pre: 0,
        fb_base: 0xF4_0000_0000, mpcc_top: 1, mpcc_opp: 1, mux: 1, firmware_mux: 0, firmware_bot: 0, refclk_cntl: 0, timer_cntl: 0x1001, vready: 0, copies,
        sync: [0xD, 0x0140_02A8, 0x12C], debug_db: 0, qos_level: 8 }
}
fn dp_light(timing: timing::Timing) -> Light {
    let link = dp::first_link(&caps(), &FOUR).unwrap();
    Light::new_dp(FW, CHOICE, timing, dl(link)).unwrap().with_reference(Some(reference())).with_build("TESTBUILD").with_watch(light::SHORT_WATCH_FRAMES)
}
struct Lit<'a> { l: Light, interp: atom::Interpreter<'a>, journal: Box<light::Journal> }
fn light_up<'a>(l: Light, img: &'a [u8], m: &mut M) -> (Outcome, Lit<'a>, Vec<String>, light::Times) {
    let mut lit = Lit { l, interp: atom::Interpreter::new(atom::Image::new(img).unwrap()), journal: Box::new(light::Journal::default()) };
    let mut log = Log(vec![]);
    let (o, t) = light::run_timed(&lit.l, m, &mut lit.interp, &mut lit.journal, 16, false, &mut log);
    (o, lit, log.0, t)
}
fn has(log: &[String], x: &str) -> bool { log.iter().any(|l| l.contains(x)) }

/// Every register as before, but `except` and the AUX engine's own (given back by its session, checked there).
fn as_before(m: &M, before: &HashMap<u32, u32>, except: &[u32]) {
    let aux: Vec<u32> = AUX3.writes().iter().map(|&(r, i)| reg(r, i)).chain([reg(R::AuxSwStatus, 3)]).collect();
    for (o, v) in &m.regs {
        if except.contains(o) || aux.contains(o) { continue; }
        assert_eq!(before.get(o).copied().unwrap_or(0), *v, "{:05X} not put back", o);
    }
}

// --- cases ---

#[test]
fn the_first_link_and_the_fallbacks_follow_display_cores_rules() {
    // The LG: HBR2 x 4, but HBR at most with no word to the SMU: HBR x 4, the link the GOP trained.
    assert_eq!(dp::first_link(&caps(), &FOUR), Some(Link { rate: 0x0A, lanes: 4 }));
    // Two lanes beside USB 3; a sink of one lane at RBR; no alternate mode.
    assert_eq!(dp::first_link(&caps(), &dp::AltMode { four_lanes: false, ..FOUR }), Some(Link { rate: 0x0A, lanes: 2 }));
    let rbr1 = dp::Caps { max_rate: 0x06, max_lanes: 1, ..caps() };
    assert_eq!(dp::first_link(&rbr1, &FOUR), Some(Link { rate: 0x06, lanes: 1 }));
    assert_eq!(dp::first_link(&caps(), &dp::AltMode { dp: false, ..FOUR }), None);
    // Clock recovery: the next slower rate; at RBR the first rate on half the lanes; at RBR x 1 none.
    let (hbr4, max) = (Link { rate: 0x0A, lanes: 4 }, Link { rate: 0x0A, lanes: 4 });
    assert_eq!(dp::fallback(hbr4, max, dp::Fail::ClockRecovery), Some(Link { rate: 0x06, lanes: 4 }));
    assert_eq!(dp::fallback(Link { rate: 0x06, lanes: 4 }, max, dp::Fail::ClockRecovery), Some(Link { rate: 0x0A, lanes: 2 }));
    assert_eq!(dp::fallback(Link { rate: 0x06, lanes: 1 }, max, dp::Fail::ClockRecovery), None);
    // Equalization: half the lanes; on one lane the next slower rate on the first lanes; at RBR x 1 none.
    assert_eq!(dp::fallback(hbr4, max, dp::Fail::Equalization), Some(Link { rate: 0x0A, lanes: 2 }));
    assert_eq!(dp::fallback(Link { rate: 0x0A, lanes: 1 }, max, dp::Fail::Equalization), Some(Link { rate: 0x06, lanes: 4 }));
    assert_eq!(dp::fallback(Link { rate: 0x06, lanes: 1 }, max, dp::Fail::Equalization), None);
    // The mode: the EDID's preferred timing when the link carries it, else 1080p60, else none.
    let e = edid::Edid::parse(&lg_edid()).unwrap();
    assert_eq!(dp::mode_for(Some(&e), Some(hbr4)).map(|(t, w)| (t.h_active, w)), Some((2560, dp::ModeFrom::Edid)));
    assert_eq!(dp::mode_for(Some(&e), Some(Link { rate: 0x0A, lanes: 2 })).map(|(t, w)| (t.h_active, w)), Some((1920, dp::ModeFrom::NoLink)));
    assert_eq!(dp::mode_for(None, Some(hbr4)).map(|(t, w)| (t.h_active, w)), Some((1920, dp::ModeFrom::NotRead)));
    assert_eq!(dp::mode_for(Some(&e), Some(Link { rate: 0x06, lanes: 1 })), None);
}

#[test]
fn a_usb_c_monitor_plugged_after_boot_is_lit_in_sixteen_stages_its_link_trained_and_its_picture_offered() {
    let img = tables();
    let mut m = M::new();
    let l = dp_light(P2560);
    let (outcome, lit, log, times) = light_up(l, &img, &mut m);
    assert_eq!(outcome, Outcome::Stopped { done: 16 }, "{:#?}", &log[log.len().saturating_sub(20)..]);
    // Trained at HBR x 4: clock recovery after the sink asked for swing 1, equalization with TPS3 (the LG has no TPS4).
    let t = times.trained.unwrap();
    assert_eq!((t.link, t.drive.swing, t.cr_tries, t.pattern), (Link { rate: 0x0A, lanes: 4 }, 1, 2, dp::Pattern::Tps3));
    assert!(has(&log, "S8 TRAINED AT HBR x 4: CLOCK RECOVERY IN 2 TRIES, EQUALIZATION IN 1 WITH TPS3; SWING 1 PRE-EMPHASIS 0"), "{:#?}", log);
    // The sink told in Display Core's order: D0, out of training, 8b/10b, spread, lanes, rate, then TPS1 with the drive.
    let w = m.dpcd_writes();
    let order: Vec<u32> = w.iter().map(|(a, _)| *a).take(7).collect();
    assert_eq!(order, vec![0x600, 0x102, 0x108, 0x107, 0x101, 0x100, 0x102]);
    assert_eq!(w[4].1, vec![0x84]);
    assert_eq!(w[5].1, vec![0x0A]);
    assert_eq!(w.last().unwrap(), &(0x102, vec![0]));
    // The source: PHY E taken from the platform, its stream on with M/N for 268.5 MHz over 270 MHz, training complete.
    assert_eq!(RDPCS_PHY_DPALT_DISABLE_ACK.get(m.g(R::RdpcsPhyCntl6, 4)), 0);
    assert_eq!(RDPCS_PHY_DP_REF_CLK_EN.get(m.g(R::RdpcsPhyCntl6, 4)), 1);
    assert_eq!(DP_VID_STREAM_ENABLE.get(m.g(R::DpVidStreamCntl, 4)), 1);
    assert_eq!(DP_LINK_TRAINING_COMPLETE.get(m.g(R::DpLinkCntl, 4)), 1);
    assert_eq!(DP_VID_N_M.get(m.g(R::DpVidM, 4)), dp::vid_m(268_500, &Link { rate: 0x0A, lanes: 4 }));
    assert_eq!(DP_UDI_LANES.get(m.g(R::DpConfig, 4)), 3);
    // The picture drawn and offered as the second screen; the watch clean.
    assert!(m.ev.contains(&Ev::Offer(2560, 1600, 10_240)));
    assert!(has(&log, "S10 ITS TEXT: MIND CORE / DISPLAY / DP-2 2560X1600 / BUILD TESTBUILD"), "{:#?}", log.iter().filter(|x| x.starts_with("S10")).collect::<Vec<_>>());
    assert!(has(&log, "MODE 2560x1600 AT 268.5 MHZ IN DISPLAYPORT SIGNALLING"));
    // Nothing of the firmware's pipe written; every write the run's own, the AUX engine's, or step 4's from stage 11.
    let auxw: Vec<u32> = AUX3.writes().iter().map(|&(r, i)| reg(r, i)).collect();
    for (o, _) in m.writes() {
        if auxw.contains(&o) { continue; }
        assert!(lit.l.guard().check_at(Reg::new(o).unwrap(), 16).is_ok(), "{} written off the route", light::Name(Reg::new(o).unwrap()));
    }
    // Training's pattern and drive journal each register once (its first value is what an undo puts back).
    assert_eq!(lit.journal.entries(PHY_E_CNTL0), 1);
    assert_eq!(lit.journal.entries(reg(R::DpDphyTrainingPatternSel, 4)), 1);
    assert!(lit.journal.len() < 400, "{} writes journaled", lit.journal.len());
    // The DP run's own lines within display's 180 bytes a line.
    for l in log.iter().filter(|l| l.starts_with("S8 ") || l.starts_with("S0 ")) { assert!(l.len() <= 180, "{} bytes: {}", l.len(), l); }
    assert!(has(&log, ", TRAINED HBR x4 (LINK 1, CR 2 EQ 1)"));
}

#[test]
fn clock_recovery_that_fails_at_hbr_falls_back_to_rbr_and_equalization_that_fails_on_four_lanes_to_two() {
    let img = tables();
    // 1080p60 needs 3564 Mbit/s: HBR x 4 fails clock recovery, RBR x 4 (5184) carries it and trains.
    let mut m = M::new();
    m.sink.cr_max_rate = 0x06;
    let (outcome, _lit, log, times) = light_up(dp_light(timing::CEA_1080P60), &img, &mut m);
    assert_eq!(outcome, Outcome::Stopped { done: 16 }, "{:#?}", &log[log.len().saturating_sub(20)..]);
    assert_eq!(times.trained.unwrap().link, Link { rate: 0x06, lanes: 4 });
    assert!(has(&log, "S8 NOT TRAINED AT HBR x 4: CLOCK RECOVERY DID NOT LOCK"), "{:#?}", log);
    assert!(has(&log, "FALLING BACK TO RBR x 4"));
    assert!(has(&log, "S8 THE PHY OFF, THEN ON AGAIN AT RBR x 4"));
    assert_eq!(m.sink.dpcd[0x100], 0x06);
    // 0x102 written: out of training and TPS1 at HBR; out of training, TPS1, TPS3 and the end at RBR.
    assert_eq!(m.sink.trainings, 2 + 4);
    // 720p60 needs 1782: HBR x 4 fails equalization, HBR x 2 (4320) carries it; the back end set to two lanes.
    let mut m = M::new();
    m.sink.eq_max_lanes = 2;
    let (outcome, _lit, log, times) = light_up(dp_light(P720), &img, &mut m);
    assert_eq!(outcome, Outcome::Stopped { done: 16 }, "{:#?}", &log[log.len().saturating_sub(20)..]);
    assert_eq!(times.trained.unwrap().link, Link { rate: 0x0A, lanes: 2 });
    assert!(has(&log, "S8 NOT TRAINED AT HBR x 4: EQUALIZATION DID NOT END IN 5 TRIES"), "{:#?}", log);
    assert_eq!(DP_UDI_LANES.get(m.g(R::DpConfig, 4)), 1);
    assert_eq!(m.sink.dpcd[0x101] & 0x1F, 2);
    assert_eq!(DP_VID_N_M.get(m.g(R::DpVidM, 4)), dp::vid_m(74_250, &Link { rate: 0x0A, lanes: 2 }));
}

#[test]
fn a_link_no_fallback_carries_fails_stage_8_and_everything_is_put_back_the_phy_given_back() {
    let img = tables();
    // 2560x1600 needs 6444 Mbit/s: HBR x 4 fails equalization, HBR x 2 (4320) cannot carry it.
    let mut m = M::new();
    m.sink.eq_max_lanes = 2;
    let before = m.regs.clone();
    let (outcome, _lit, log, _) = light_up(dp_light(P2560), &img, &mut m);
    match outcome {
        Outcome::Failed { stage: 8, why: Failure::Link { rate: 0x0A, lanes: 4, why: LinkFail::Equalization { tries: 5, .. } } } => {}
        o => panic!("{:?} {:#?}", o, &log[log.len().saturating_sub(20)..]),
    }
    assert!(has(&log, "NO SLOWER LINK CARRIES THE MODE"));
    // No offer; the stream stopped before the PHY went off; the PHY given back by its two bits; all else as before.
    assert!(!m.ev.iter().any(|x| matches!(x, Ev::Offer(..))));
    assert!(has(&log, "U8 PHY E GIVEN BACK TO THE PLATFORM: DPALT_DISABLE_ACK 1, ITS REFERENCE CLOCK OFF"), "{:#?}", log);
    let c6 = m.g(R::RdpcsPhyCntl6, 4);
    assert_eq!((RDPCS_PHY_DPALT_DISABLE_ACK.get(c6), RDPCS_PHY_DP_REF_CLK_EN.get(c6)), (1, 0));
    as_before(&m, &before, &[reg(R::OtgVerticalInterrupt2Position, 1)]);
}

#[test]
fn an_unplug_lets_the_screen_go_first_stops_the_stream_turns_the_phy_off_and_puts_every_register_back_and_a_replug_lights_it_again() {
    let img = tables();
    let mut m = M::new();
    let before = m.regs.clone();
    let (outcome, mut lit, _, _) = light_up(dp_light(P2560), &img, &mut m);
    assert_eq!(outcome, Outcome::Stopped { done: 16 });
    let first: Vec<Ev> = m.ev.iter().filter(|x| matches!(x, Ev::Offer(..))).cloned().collect();
    let from = m.ev.len();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    m.alt = false;
    let phy = reg(R::RdpcsPhyCntl6, 4);
    let mut log = Log(vec![]);
    let same = light::take_back(&lit.l, &mut m, &mut lit.interp, &mut lit.journal, 16, &mut log);
    assert!(same, "{:#?}", log.0);
    let after: Vec<Ev> = m.ev[from..].iter().filter(|x| matches!(x, Ev::Write(..) | Ev::Gone)).cloned().collect();
    assert_eq!(after.first(), Some(&Ev::Gone), "screen_gone first");
    // The stream stopped (enable 0) before table 76 turned the PHY off (its write of PHY E's CNTL0).
    let stop = after.iter().position(|x| matches!(x, Ev::Write(o, v) if *o == reg(R::DpVidStreamCntl, 4) && DP_VID_STREAM_ENABLE.get(*v) == 0)).unwrap();
    let off = after.iter().position(|x| matches!(x, Ev::Write(o, _) if *o == PHY_E_CNTL0)).unwrap();
    assert!(stop < off);
    assert!(log.0.iter().any(|x| x == "U8 PHY E GIVEN BACK TO THE PLATFORM: DPALT_DISABLE_ACK 1, ITS REFERENCE CLOCK OFF"));
    // The platform's bits of the PHY's alternate mode never written back stale: each write keeps them as read.
    for x in &after { if let Ev::Write(o, v) = x { if *o == phy { assert_eq!(RDPCS_PHY_DPALT_DISABLE.get(*v), 1, "{:08X}", v); } } }
    // No AUX transfer to a sink that has gone.
    assert!(!m.ev[from..].iter().any(|x| matches!(x, Ev::Dpcd(..))));
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    as_before(&m, &before, &[reg(R::HpdIntStatus, 3)]);
    assert!(lit.journal.is_empty());
    // Plugged in again: lit again, the same offer.
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    m.alt = true;
    let mut log = Log(vec![]);
    let (outcome, _) = light::run_timed(&lit.l, &mut m, &mut lit.interp, &mut lit.journal, 16, false, &mut log);
    assert_eq!(outcome, Outcome::Stopped { done: 16 }, "{:#?}", &log.0[log.0.len().saturating_sub(10)..]);
    let again: Vec<Ev> = m.ev.iter().filter(|x| matches!(x, Ev::Offer(..))).cloned().collect();
    assert_eq!(again, [first.clone(), first].concat());
}

#[test]
fn a_platform_that_never_gives_displayport_the_lanes_fails_stage_8_by_its_limit_and_is_undone() {
    let img = tables();
    let mut m = M::new();
    m.alt = false;
    let before = m.regs.clone();
    let start = m.clock;
    let (outcome, _lit, log, _) = light_up(dp_light(P2560), &img, &mut m);
    assert!(matches!(outcome, Outcome::Failed { stage: 8, why: Failure::Timeout(o) } if o == reg(R::RdpcsPhyCntl6, 4)), "{:?}", outcome);
    assert!(m.clock - start < 5_000_000, "bounded");
    assert!(!has(&log, "TRAINING AT"));
    as_before(&m, &before, &[reg(R::OtgVerticalInterrupt2Position, 1), reg(R::RdpcsPhyCntl6, 4)]);
}

// --- the pipe beside display's lit runs ---

/// Step 1's values with the GOP on HDMI-A-2 (OTG0, OPP0, front end and PHY B) and DP-2's HPD sensing, as on the Ryzen now.
fn found() -> Store {
    let mut s = Store::default();
    for n in 0..5u8 { s.set(R::HpdIntStatus, n, if n == 1 || n == 3 { 0b10 } else { 0 }); s.set(R::HpdControl, n, 1 << 28); }
    for t in 0..4u8 { s.set(R::OtgControl, t, if t == 0 { 0x0001_0001 } else { 0 }); s.set(R::OptcDataSourceSelect, t, 0); s.set(R::OtgVerticalInterrupt2Position, t, 0); }
    for d in 0..8u8 { s.set(R::DomainPgStatus, d, 0); }
    for n in 0..4u8 { s.set(R::HubpCntl, n, if n == 0 { 0x000F_0002 } else { 0x000F_000B | (n as u32) << 4 }); }
    for d in 0..5u8 { s.set(R::DigFeCntl, d, if d == 1 { 1 << 24 } else { 7 }); }
    for p in batches::BOARD_PHYS { s.set(R::DigBeCntl, p, if p == 1 { (1 << 1) << 8 } else { 0 }); s.set(R::DigBeEnCntl, p, if p == 1 { 0x101 } else { 0 }); }
    s.set(R::DmcubCntl, 0, 1 << 17);
    s.set_batches(10);
    s
}

#[test]
fn the_dp_run_takes_the_lowest_free_pipe_and_its_own_front_end_beside_every_lit_run() {
    // No run of display's lit: OTG1, front end E.
    let (f, c) = light::assess_dp(&found(), DP_2, None, &[]).unwrap();
    assert_eq!((f.otg, f.phy, c.pipe, c.output), (0, 1, Pipe { otg: 1, opp: 1, dig_fe: 4 }, DP_2));
    // HDMI-A-1 lit on OTG1 (marked, its back end A on): OTG2.
    let mut s = found();
    s.set(R::OtgControl, 1, 0x0001_0001); s.set(R::OptcDataSourceSelect, 1, 1 << 8); s.set(R::OtgVerticalInterrupt2Position, 1, light::RESTART_MARK);
    s.set(R::DigBeEnCntl, 0, 0x101); s.set(R::DigFeCntl, 0, 1 << 24);
    let hdmi = Choice { pipe: Pipe { otg: 1, opp: 1, dig_fe: 0 }, output: light::HDMI_A_1, attached: [false; 4] };
    let (_, c) = light::assess_dp(&s, DP_2, Some(f), &[hdmi]).unwrap();
    assert_eq!(c.pipe, Pipe { otg: 2, opp: 2, dig_fe: 4 });
    // That run unknown to the follower: refused, nothing taken.
    assert_eq!(light::assess_dp(&s, DP_2, Some(f), &[]).err(), Some(Refusal::RunningOtgs(2)));
    // A pipe running that display did not light: refused.
    let mut t = s.clone();
    t.set(R::OtgControl, 3, 0x0001_0001);
    assert_eq!(light::assess_dp(&t, DP_2, Some(f), &[hdmi]).err(), Some(Refusal::OtherRunning(3)));
    // Front end E busy: refused (a DP stream needs its own letter's DP block).
    let mut t = found();
    t.set(R::DigFeCntl, 4, 1 << 24);
    assert_eq!(light::assess_dp(&t, DP_2, None, &[]).err(), Some(Refusal::NoFreeFrontEnd));
    // The firmware's own USB-C screen: never a run of display's.
    let mut t = found();
    t.set(R::DigBeEnCntl, 1, 0); t.set(R::DigBeEnCntl, 4, 0x101); t.set(R::DigBeCntl, 4, (1 << 4) << 8);
    assert_eq!(light::assess_dp(&t, DP_2, None, &[]).err(), Some(Refusal::HdmiDriven(DP_2)));
    // The guard of a DP run beside HDMI-A-1's refuses that run's blocks.
    let l = Light::new_dp(FW, Choice { pipe: Pipe { otg: 2, opp: 2, dig_fe: 4 }, ..CHOICE }, P2560, dl(Link { rate: 0x0A, lanes: 4 })).unwrap().beside(&hdmi).unwrap();
    let o = reg(R::OtgControl, 1);
    assert_eq!(l.guard().check(Reg::new(o).unwrap()), Err(Refused::Lit(o)));
    let o = reg(R::DpVidStreamCntl, 4);
    assert!(l.guard().check(Reg::new(o).unwrap()).is_ok());
}

// --- the follower's events and the firmware's own link ---

fn light_plan() -> setting::Plan { setting::plan(setting::Setting::Light, setting::Bringup::RELEASE) }
fn poll(f: &mut usbc::Follow, m: &mut M, img: Option<&[u8]>, say: &mut Log, ms: u64) -> Vec<usbc::Event> {
    let mut ev = vec![];
    let end = m.clock + ms * 1000;
    while m.clock < end { ev.extend(f.poll(m, img, say, &mut Log(vec![])).into_iter().flatten()); m.clock += 50_000; }
    ev
}

#[test]
fn a_plug_of_a_sink_no_one_drives_is_handed_to_the_follower_with_its_edid_and_its_unplug_too() {
    let mut m = M::new();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    let mut say = Log(vec![]);
    let mut f = usbc::Follow::new(&light_plan(), &mut m, Some(0), [None; 2], &mut say).unwrap();
    assert!(poll(&mut f, &mut m, None, &mut say, 200).is_empty());
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let ev = poll(&mut f, &mut m, None, &mut say, 1000);
    match ev.as_slice() {
        [usbc::Event::Plugged { line, alt, edid: Some(e), sink }] => {
            assert_eq!((*line, alt.lanes(), e.preferred().map(|t| t.h_active), sink.caps().max_rate), (AUX3, 4, Some(2560), 0x14));
        }
        x => panic!("{:?} {:#?}", x.len(), say.0),
    }
    assert!(!say.0.iter().any(|l| l.contains("NOT LIT IN THIS BUILD") || l.contains("WOULD GO OVER")));
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    let ev = poll(&mut f, &mut m, None, &mut say, 1000);
    assert!(matches!(ev.as_slice(), [usbc::Event::Unplugged { line }] if *line == AUX3));
    assert!(say.0.iter().any(|l| l == "DP-2: UNPLUGGED (HPD 4); ITS DP RUN TAKEN BACK IF ONE IS LIT"), "{:#?}", say.0);
    // A sink in at start that no one drives: handed over at the first poll.
    let mut m = M::new();
    let mut f = usbc::Follow::new(&light_plan(), &mut m, Some(0), [None; 2], &mut Log(vec![])).unwrap();
    let mut say = Log(vec![]);
    let ev = poll(&mut f, &mut m, None, &mut say, 50);
    assert!(matches!(ev.as_slice(), [usbc::Event::Plugged { .. }]), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l == "DP-2: A SINK IN AT START, NO ONE DRIVES IT: TAKEN AS A PLUG"));
    // Under phase 1's setting nothing is handed over.
    let dpcd = setting::plan(setting::Setting::Light, setting::Bringup { usb_c: setting::UsbC::Dpcd, ..setting::Bringup::RELEASE });
    let mut m = M::new();
    let mut f = usbc::Follow::new(&dpcd, &mut m, Some(0), [None; 2], &mut Log(vec![])).unwrap();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    let mut say = Log(vec![]);
    let mut ev = poll(&mut f, &mut m, None, &mut say, 1000);
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    ev.extend(poll(&mut f, &mut m, None, &mut say, 1000));
    assert!(ev.is_empty());
}

/// The firmware driving DP-2 from front end E on PHY E, its link trained at HBR x 4 at start (the USB-C monitor at power-on).
fn firmware_dp2(m: &mut M) {
    m.regs.insert(reg(R::DigBeCntl, 4), DIG_FE_SOURCE_SELECT.put(1 << 4));
    m.regs.insert(reg(R::DpLinkCntl, 4), DP_LINK_TRAINING_COMPLETE.put(1));
    m.regs.insert(reg(R::DpVidStreamCntl, 4), DP_VID_STREAM_ENABLE.put(1));
    m.regs.insert(reg(R::RdpcsPhyCntl6, 4), RDPCS_PHY_DP_REF_CLK_EN.put(1));
    m.regs.insert(reg(R::AuxControl, 3), AUX_EN.put(1) | AUX_HPD_SEL.put(3));
}

#[test]
fn the_firmwares_own_usb_c_screen_replugged_has_its_link_trained_again_touching_only_its_dp_blocks_and_its_phy() {
    let table = vfct(&tables());
    let mut m = M::new();
    firmware_dp2(&mut m);
    let links = [Some(Link { rate: 0x0A, lanes: 4 }), None];
    let mut f = usbc::Follow::new(&light_plan(), &mut m, Some(4), links, &mut Log(vec![])).unwrap();
    let mut say = Log(vec![]);
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    assert!(poll(&mut f, &mut m, Some(&table), &mut say, 1000).is_empty());
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: UNPLUGGED (HPD 4): THE FIRMWARE'S OWN SCREEN; ITS PIPE LEFT AS IT IS, ITS LINK TRAINED AGAIN AT ITS NEXT PLUG")), "{:#?}", say.0);
    let from = m.ev.len();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    assert!(poll(&mut f, &mut m, Some(&table), &mut say, 1000).is_empty());
    assert_eq!((f.relinks, f.relink_failures), (1, 0), "{:#?}", say.0);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: ITS LINK TRAINED AGAIN AT HBR x 4 IN ") && l.ends_with("THE STREAM ON AGAIN FROM DIG E")), "{:#?}", say.0);
    // The sink in D0, trained at the link the firmware had; the stream on again; training complete.
    assert_eq!(m.dpcd_writes().iter().filter(|(a, _)| *a >= 0x100).map(|(a, _)| *a).next(), Some(0x600));
    assert_eq!((m.sink.dpcd[0x100], m.sink.dpcd[0x101]), (0x0A, 0x84));
    assert_eq!(DP_VID_STREAM_ENABLE.get(m.g(R::DpVidStreamCntl, 4)), 1);
    assert_eq!(DP_LINK_TRAINING_COMPLETE.get(m.g(R::DpLinkCntl, 4)), 1);
    // Only the DP blocks of E, PHY E's own block, and the AUX engine written: nothing of OTG0, its OPP, HUBP or DIG.
    let g = light::Guard::relink(4, 4);
    let auxw: Vec<u32> = AUX3.writes().iter().map(|&(r, i)| reg(r, i)).collect();
    let written: Vec<u32> = m.ev[from..].iter().filter_map(|x| if let Ev::Write(o, _) = x { Some(*o) } else { None }).collect();
    assert!(!written.is_empty());
    for o in written { assert!(auxw.contains(&o) || g.check(Reg::new(o).unwrap()).is_ok(), "{:05X} written", o); }
    for r in [reg(R::OtgControl, 0), reg(R::DigFeCntl, 4), reg(R::DigBeCntl, 4), reg(R::HubpCntl, 0)] { assert!(g.check(Reg::new(r).unwrap()).is_err()); }
    // A sink that never locks: every register put back as it was found, the screen dark, said.
    let mut m = M::new();
    firmware_dp2(&mut m);
    m.sink.cr_max_rate = 0x06;
    let mut f = usbc::Follow::new(&light_plan(), &mut m, Some(4), links, &mut Log(vec![])).unwrap();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    poll(&mut f, &mut m, Some(&table), &mut Log(vec![]), 1000);
    let before = m.regs.clone();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let mut say = Log(vec![]);
    poll(&mut f, &mut m, Some(&table), &mut say, 1000);
    assert_eq!((f.relinks, f.relink_failures), (0, 1));
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: ITS LINK NOT TRAINED AGAIN (") && l.contains("CLOCK RECOVERY DID NOT LOCK")), "{:#?}", say.0);
    as_before(&m, &before, &[reg(R::HpdIntStatus, 3), PHY_E_CNTL0]);
    // No link known from start, or no VBIOS: named, nothing written.
    let mut m = M::new();
    firmware_dp2(&mut m);
    let mut f = usbc::Follow::new(&light_plan(), &mut m, Some(4), [None; 2], &mut Log(vec![])).unwrap();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    poll(&mut f, &mut m, Some(&table), &mut Log(vec![]), 1000);
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let mut say = Log(vec![]);
    poll(&mut f, &mut m, Some(&table), &mut say, 1000);
    assert!(say.0.iter().any(|l| l == "DP-2: ITS LINK NOT TRAINED AGAIN: THE LINK IT HAD AT START WAS NOT READ"), "{:#?}", say.0);
    let mut f = usbc::Follow::new(&light_plan(), &mut m, Some(4), links, &mut Log(vec![])).unwrap();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    poll(&mut f, &mut m, None, &mut Log(vec![]), 1000);
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let mut say = Log(vec![]);
    poll(&mut f, &mut m, None, &mut say, 1000);
    assert!(say.0.iter().any(|l| l.starts_with("DP-2: ITS LINK NOT TRAINED AGAIN: NO VBIOS IMAGE")), "{:#?}", say.0);
}

#[test]
fn at_start_the_firmwares_link_is_kept_for_a_training_again() {
    let mut m = M::new();
    firmware_dp2(&mut m);
    m.sink.dpcd[0x100..0x102].copy_from_slice(&[0x0A, 0x84]);
    let mut s = Store::default();
    batches::read_usbc(&mut m, &mut Log(vec![]), &mut s);
    let links = usbc::at_start(&light_plan(), &s, Some(&mut m), Some(4), &mut Log(vec![]), &mut Log(vec![]));
    assert_eq!(links, [Some(Link { rate: 0x0A, lanes: 4 }), None]);
    // A sink no one drives at start: its link not kept, and it is said to be lit once followed.
    let mut m = M::new();
    let mut s = Store::default();
    batches::read_usbc(&mut m, &mut Log(vec![]), &mut s);
    let mut say = Log(vec![]);
    let links = usbc::at_start(&light_plan(), &s, Some(&mut m), Some(0), &mut say, &mut Log(vec![]));
    assert_eq!(links, [None, None]);
    assert!(say.0.iter().any(|l| l == "DP-2: A SINK NO ONE DRIVES: READ OVER AUX3; LIT ONCE ITS PLUG IS FOLLOWED"), "{:#?}", say.0);
}

// The model as an ATOM machine with no guard: the GOP's own table 12 run on it before display starts.
impl atom::Machine for M {
    fn read(&mut self, r: Reg) -> Option<u32> { Bus::read(self, r) }
    fn write(&mut self, r: Reg, v: u32) -> bool { self.regs.insert(r.offset(), v); true }
    fn delay_us(&mut self, us: u32) { self.clock += us as u64; }
    fn now_us(&mut self) -> u64 { self.clock }
}

#[test]
fn the_ryzens_own_tables_light_dp_2_in_sixteen_stages_and_take_it_back_on_phy_e_and_otg_1s_path_only() {
    let skip = |why: String| eprintln!("the_ryzens_own_tables_light_dp_2... SKIPPED: {}", why);
    let Ok(path) = std::env::var("MIND_AMD_VBIOS") else { skip("MIND_AMD_VBIOS is not set (the Ryzen's VBIOS image, not in the repository)".into()); return };
    let Ok(bytes) = std::fs::read(&path) else { skip(format!("MIND_AMD_VBIOS names {}, which cannot be read", path)); return };
    let rdpcs4 = |dword: u32| (0x34C0 + dword + 0xD8 * 4) * 4;
    let model = |fuse0: Option<u32>| {
        let mut m = M::new();
        // PHY E's statuses the tables poll (as display_dp_host.rs answers them).
        m.set.push((rdpcs4(0x2940), 1 << 28));
        m.ack.push((rdpcs4(0x2943), 0x2020_2020));
        m.set.push((rdpcs4(0x294C), 1 << 7));
        m.ack.push((rdpcs4(0x2928), 1 << 2));
        m.ack.push((rdpcs4(0x2931), 1 << 10));
        if let Some(v) = fuse0 { m.regs.insert(light::TABLE12_SETS_FOR_EVERY_PHY, v); }
        m
    };
    // PHY A's FUSE0 as the GOP's own table 12 leaves it (it sets it for every PHY, 213-DRV-0112): untouched by the DP run then;
    // the value read from the refusal of a first run on a cold PHY A, which stops there (table 76 in DP mode sets it too).
    let mut m = model(None);
    let (outcome, _, log, _) = light_up(dp_light(P2560), &bytes, &mut m);
    assert!(matches!(outcome, Outcome::Failed { stage: 2 | 8, .. }), "{:?}", outcome);
    let refused = log.iter().find(|l| l.contains("REFUSED PHY A'S RDPCSTX_PHY_FUSE0")).unwrap();
    let fuse0 = u32::from_str_radix(refused.rsplit(' ').next().unwrap(), 16).unwrap();
    let mut m = model(Some(fuse0));
    let before = m.regs.clone();
    m.ev.clear();
    let (outcome, mut lit, log, times) = light_up(dp_light(P2560), &bytes, &mut m);
    assert_eq!(outcome, Outcome::Stopped { done: 16 }, "{:#?}", &log[log.len().saturating_sub(30)..]);
    assert_eq!(times.trained.unwrap().link, Link { rate: 0x0A, lanes: 4 });
    let auxw: Vec<u32> = AUX3.writes().iter().map(|&(r, i)| reg(r, i)).collect();
    for (o, _) in m.writes() {
        if auxw.contains(&o) { continue; }
        assert!(lit.l.guard().check_at(Reg::new(o).unwrap(), 16).is_ok(), "{} written off the route", light::Name(Reg::new(o).unwrap()));
    }
    assert!(lit.journal.len() < light::JOURNAL / 2, "{} writes journaled", lit.journal.len());
    // Taken back: every register as before but the PHY's control register bus (the undo leaves it), the PHY's acknowledge.
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    let mut out = Log(vec![]);
    assert!(light::take_back(&lit.l, &mut m, &mut lit.interp, &mut lit.journal, 16, &mut out), "{:#?}", out.0);
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let bus = [rdpcs4(0x2934), rdpcs4(0x2935)];
    let mut except = bus.to_vec();
    except.push(reg(R::RdpcsPhyCntl6, 4));
    // What table 76's DISABLE leaves that no stage wrote (the PHY's own sequence): named, not put back.
    let left: Vec<u32> = m.regs.iter().filter(|(o, v)| before.get(o).copied().unwrap_or(0) != **v && !except.contains(o) && !auxw.contains(o) && **o != reg(R::AuxSwStatus, 3)).map(|(o, _)| *o).collect();
    for o in &left { eprintln!("left by table 76's DISABLE: {} = {:08X} (was {:08X})", light::Name(Reg::new(*o).unwrap()), m.regs[o], before.get(o).copied().unwrap_or(0)); }
    for o in &left { assert!(lit.l.guard().check(Reg::new(*o).unwrap()).is_ok(), "{:05X} off the route", o); }
}

#[test]
fn the_ryzens_own_table_76_trains_the_firmwares_link_again_within_its_dp_blocks_and_its_phy() {
    let Ok(path) = std::env::var("MIND_AMD_VBIOS") else { eprintln!("the_ryzens_own_table_76_trains... SKIPPED: MIND_AMD_VBIOS is not set"); return };
    let Ok(bytes) = std::fs::read(&path) else { eprintln!("the_ryzens_own_table_76_trains... SKIPPED: {} cannot be read", path); return };
    let table = vfct(&bytes);
    let mut m = M::new();
    firmware_dp2(&mut m);
    let rdpcs4 = |dword: u32| (0x34C0 + dword + 0xD8 * 4) * 4;
    m.set.push((rdpcs4(0x2940), 1 << 28));
    m.ack.push((rdpcs4(0x2943), 0x2020_2020));
    m.set.push((rdpcs4(0x294C), 1 << 7));
    let links = [Some(Link { rate: 0x0A, lanes: 4 }), None];
    let mut f = usbc::Follow::new(&light_plan(), &mut m, Some(4), links, &mut Log(vec![])).unwrap();
    m.regs.insert(reg(R::HpdIntStatus, 3), 0);
    poll(&mut f, &mut m, Some(&table), &mut Log(vec![]), 1000);
    m.regs.insert(reg(R::HpdIntStatus, 3), 0b10);
    let mut say = Log(vec![]);
    poll(&mut f, &mut m, Some(&table), &mut say, 1000);
    assert_eq!((f.relinks, f.relink_failures), (1, 0), "{:#?}", say.0);
}
