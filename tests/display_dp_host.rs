// Host cases of display's DisplayPort (213-DRV-0127): the DPCD's capabilities and the link's status, the alternate mode in
// RDPCSTX_PHY_CNTL6, the link's size for a mode, 8b/10b training against a model of a sink that asks for more drive, the
// DP pipe's plan and its off plan in Display Core's order and within the chosen pipe's and PHY's blocks; and, when
// MIND_AMD_VBIOS names the Ryzen's image (the vendor's, not in the repository), its tables 12 (the DP DTO) and 76 (DP
// enable, drive, disable) on PHY E run on a register model, each write listed and checked to stay on PHY E's path.
#![allow(dead_code)]
#[path = "../display/src/timing.rs"] mod timing;
#[path = "../display/src/edid.rs"] mod edid;
#[path = "../display/src/dcn.rs"] mod dcn;
#[path = "../display/src/batches.rs"] mod batches;
#[path = "../display/src/atom.rs"] mod atom;
#[path = "../display/src/light.rs"] mod light;
#[path = "../display/src/picture.rs"] mod picture;
#[path = "../display/src/aux.rs"] mod aux;
#[path = "../display/src/dp.rs"] mod dp;

use dcn::{field::*, Pattern as Squares, Pipe, PlanError, Protected, Reg, Step, Table, R};
use dp::{dpcd, AltMode, Caps, Drive, Link, NoLink, Pattern, Status, TrainError, Trained, Training, DP_1, DP_2};
use std::collections::HashMap;
use timing::Timing;

fn reg(r: R, i: u8) -> Reg { r.at(i).unwrap() }

/// The maintainer's USB-C monitor's preferred timing, as hwdocs/cezanne-display.md gives it: 2560x1600 at 59.97 Hz.
const P2560: Timing = Timing { pixel_khz: 268_500, h_active: 2560, h_front: 48, h_sync: 32, h_back: 80, v_active: 1600, v_front: 3, v_sync: 10,
                               v_back: 33, h_sync_positive: true, v_sync_positive: false, interlaced: false };
/// The firmware's pipe on HDMI-A-1 (no USB-C monitor at power-on): OTG0, OPP0, DIG A, PHY A.
const FW_HDMI: Protected = Protected { otg: 0, opp: 0, dig_fe: 0, phy: 0 };
/// The firmware's pipe on DP-2 (the USB-C monitor at power-on): OTG0, OPP0, DIG E, PHY E.
const FW_DP2: Protected = Protected { otg: 0, opp: 0, dig_fe: 4, phy: 4 };

fn caps(rate: u8, lanes: u8) -> Caps { Caps { rev: 0x12, max_rate: rate, max_lanes: lanes, enhanced_framing: true, tps3: true, tps4: true, downspread: true, rd_interval: 0 } }
const FOUR: AltMode = AltMode { dp: true, four_lanes: true, ack: false, ref_clk: true };
const TWO: AltMode = AltMode { dp: true, four_lanes: false, ack: false, ref_clk: true };

// --- the DPCD ---

#[test]
fn the_receiver_capabilities_and_the_extended_field_over_them() {
    let mut base = [0u8; 16];
    base[..4].copy_from_slice(&[0x12, 0x14, 0x84, 0x01]);
    let c = Caps::parse(&base, None);
    assert_eq!(c, Caps { rev: 0x12, max_rate: 0x14, max_lanes: 4, enhanced_framing: true, tps3: false, tps4: false, downspread: true, rd_interval: 0 });
    assert_eq!((c.cr_wait_us(), c.eq_wait_us()), (100, 400));
    // 0x00E's bit 7: the extended field's rev, rate and lanes over the base's; its interval stays the base's.
    base[0xE] = 0x82;
    let mut ext = [0u8; 16];
    ext[..4].copy_from_slice(&[0x14, 0x1E, 0xC4, 0x81]);
    assert!(Caps::has_extended(&base));
    let c = Caps::parse(&base, Some(&ext));
    assert_eq!((c.rev, c.max_rate, c.max_lanes, c.tps3, c.tps4, c.rd_interval), (0x14, 0x1E, 4, true, true, 0x82));
    assert_eq!((c.cr_wait_us(), c.eq_wait_us()), (8000, 8000));
    // Without bit 7 the extended block is not taken.
    base[0xE] = 0;
    assert_eq!(Caps::parse(&base, Some(&ext)).max_rate, 0x14);
    // Bit 7 alone: clock recovery waits 400 us.
    base[0xE] = 0x80;
    assert_eq!(Caps::parse(&base, None).cr_wait_us(), 400);
}

#[test]
fn the_links_status_per_lane() {
    // Lanes 0 and 1 locked, lane 2 clock only, lane 3 nothing; aligned; lane 2 asks for swing 2, pre-emphasis 1.
    let s = Status::parse(&[0x77, 0x01, 0x01, 0x00, 0x00, 0x06]);
    assert!(s.cr_done(2) && s.eq_done(2));
    assert!(s.cr_done(3) && !s.eq_done(3));
    assert!(!s.cr_done(4));
    assert_eq!(s.asked(2), Drive { swing: 2, emphasis: 1 });
    assert_eq!(s.wanted(4), Drive { swing: 2, emphasis: 1 });
    // Not aligned: equalization not done.
    assert!(!Status::parse(&[0x77, 0x77, 0x00, 0, 0, 0]).eq_done(4));
    // What a sink asks is kept to the source's levels: swing 3 leaves no pre-emphasis, swing 1 at most 2.
    assert_eq!(Status::parse(&[0, 0, 0, 0, 0x0F, 0]).wanted(1), Drive { swing: 3, emphasis: 0 });
    assert_eq!(Status::parse(&[0, 0, 0, 0, 0x0D, 0]).wanted(1), Drive { swing: 1, emphasis: 2 });
    assert_eq!(Drive { swing: 3, emphasis: 0 }.lane_set(), 0x07);
    assert_eq!(Drive { swing: 0, emphasis: 3 }.lane_set(), 0x38);
    assert_eq!(Drive { swing: 2, emphasis: 1 }.plane_set(), 0x0A);
}

#[test]
fn the_alternate_mode_as_the_platform_set_it() {
    assert_eq!(AltMode::of(RDPCS_PHY_DPALT_DP4.put(1) | RDPCS_PHY_DP_REF_CLK_EN.put(1)), FOUR);
    assert_eq!(AltMode::of(RDPCS_PHY_DP_REF_CLK_EN.put(1)).lanes(), 2);
    let off = AltMode::of(RDPCS_PHY_DPALT_DISABLE.put(1) | RDPCS_PHY_DPALT_DP4.put(1) | RDPCS_PHY_DPALT_DISABLE_ACK.put(1));
    assert!(!off.dp && off.ack);
    assert_eq!(off.lanes(), 0);
}

#[test]
fn the_link_is_the_first_that_carries_the_mode_lanes_before_rate() {
    // 2560x1600 at 268.5 MHz needs 6.444 Gbit/s: four lanes of HBR (8.64), not two (4.32) nor four of RBR (5.184).
    assert_eq!(dp::choose(&caps(0x14, 4), &FOUR, 268_500), Ok(Link { rate: 0x0A, lanes: 4 }));
    // Two lanes beside USB 3: HBR2.
    assert_eq!(dp::choose(&caps(0x14, 4), &TWO, 268_500), Ok(Link { rate: 0x14, lanes: 2 }));
    // A sink with one lane at most: HBR3 carries it (6.48).
    assert_eq!(dp::choose(&caps(0x1E, 1), &FOUR, 268_500), Ok(Link { rate: 0x1E, lanes: 1 }));
    // 1080p60 on four lanes of RBR.
    assert_eq!(dp::choose(&caps(0x14, 4), &FOUR, 148_500), Ok(Link { rate: 0x06, lanes: 4 }));
    // Nothing carries it: two lanes of HBR at most.
    assert_eq!(dp::choose(&caps(0x0A, 4), &TWO, 268_500), Err(NoLink::TooFast { needed_kbps: 6_444_000, best_kbps: 4_320_000 }));
    assert_eq!(dp::choose(&caps(0x14, 4), &AltMode { dp: false, four_lanes: true, ack: true, ref_clk: false }, 148_500), Err(NoLink::NotInAltMode));
    assert_eq!(dp::choose(&caps(0x05, 4), &FOUR, 148_500), Err(NoLink::NoCommonLink));
    // A sink that claims more than HBR3 is held to the board's HBR3.
    assert_eq!(dp::choose(&caps(0x30, 1), &FOUR, 268_500), Ok(Link { rate: 0x1E, lanes: 1 }));
    let l = Link { rate: 0x14, lanes: 2 };
    assert_eq!((l.symbol_khz(), l.symclk_10khz(), l.capacity_kbps()), (540_000, 54_000, 8_640_000));
}

// --- training against a sink ---

#[derive(Clone, Debug, PartialEq)]
enum Ev { Write(u32, Vec<u8>), Read(u32), Pattern(Pattern), Drive(Drive), Wait(u32) }

/// A sink that locks clock recovery once the source's drive reaches `cr` and equalizes once it reaches `eq`, asking for
/// those meanwhile; or one stuck asking for `stuck` and never locking; or one that loses clock recovery in equalization.
struct Sim { dpcd: Vec<u8>, lanes: u8, cr: Drive, eq: Drive, source: (Option<Pattern>, Drive), ev: Vec<Ev>, stuck: Option<Drive>, never_eq: bool, lose_cr: bool, fail_at: Option<u32> }
impl Sim {
    fn new(lanes: u8, cr: Drive, eq: Drive) -> Sim { Sim { dpcd: vec![0; 0x300], lanes, cr, eq, source: (None, Drive::default()), ev: vec![], stuck: None, never_eq: false, lose_cr: false, fail_at: None } }
    fn writes(&self) -> Vec<(u32, Vec<u8>)> { self.ev.iter().filter_map(|e| if let Ev::Write(a, d) = e { Some((*a, d.clone())) } else { None }).collect() }
}
fn reaches(d: Drive, need: Drive) -> bool { d.swing >= need.swing && d.emphasis >= need.emphasis }
impl Training for Sim {
    type Error = u32;
    fn dpcd_read(&mut self, address: u32, buf: &mut [u8]) -> Result<(), u32> {
        self.ev.push(Ev::Read(address));
        assert_eq!((address, buf.len()), (dpcd::LANE0_1_STATUS, 6));
        // The sink trains on what the source sends and what 0x102 says it sends.
        let (pattern, drive) = self.source;
        let tps = self.dpcd[0x102] & 0xF;
        let (mut nib, mut ask, mut align) = (0u8, drive, 0u8);
        match (pattern, tps) {
            (Some(Pattern::Tps1), 1) => { if self.stuck.is_none() && reaches(drive, self.cr) { nib = 1 } else { ask = self.stuck.unwrap_or(self.cr) } }
            (Some(p), t) if p != Pattern::Tps1 && t == p.dpcd() & 0xF => {
                nib = if self.lose_cr { 0 } else { 1 };
                if !self.never_eq && reaches(drive, self.eq) { nib |= 6; align = 1; } else { ask = self.eq; }
            }
            _ => panic!("the sink read in a pattern it was not told: source {:?}, 0x102 {:02X}", pattern, self.dpcd[0x102]),
        }
        let lanes = |n: u8| if n < self.lanes { nib } else { 0 };
        let adj = (ask.swing | ask.emphasis << 2) & 0xF;
        buf.copy_from_slice(&[lanes(0) | lanes(1) << 4, lanes(2) | lanes(3) << 4, align, 0, adj | adj << 4, adj | adj << 4]);
        Ok(())
    }
    fn dpcd_write(&mut self, address: u32, data: &[u8]) -> Result<(), u32> {
        if self.fail_at == Some(address) { return Err(address); }
        self.ev.push(Ev::Write(address, data.to_vec()));
        self.dpcd[address as usize..address as usize + data.len()].copy_from_slice(data);
        Ok(())
    }
    fn pattern(&mut self, p: Pattern) -> Result<(), u32> { self.ev.push(Ev::Pattern(p)); self.source.0 = Some(p); Ok(()) }
    fn drive(&mut self, d: Drive) -> Result<(), u32> { self.ev.push(Ev::Drive(d)); self.source.1 = d; Ok(()) }
    fn wait_us(&mut self, us: u32) { self.ev.push(Ev::Wait(us)); }
}
const D00: Drive = Drive { swing: 0, emphasis: 0 };

#[test]
fn a_link_trained_in_display_cores_order_the_drive_raised_as_the_sink_asks() {
    let link = Link { rate: 0x0A, lanes: 4 };
    let mut s = Sim::new(4, Drive { swing: 2, emphasis: 0 }, Drive { swing: 2, emphasis: 1 });
    let t = dp::train(&mut s, link, &caps(0x14, 4)).unwrap();
    assert_eq!(t, Trained { link, drive: Drive { swing: 2, emphasis: 1 }, cr_tries: 2, eq_tries: 2, pattern: Pattern::Tps4 });
    let (d20, d21) = (Drive { swing: 2, emphasis: 0 }, Drive { swing: 2, emphasis: 1 });
    let want = vec![
        Ev::Write(0x102, vec![0]), Ev::Write(0x108, vec![1]), Ev::Write(0x107, vec![0x10]), Ev::Write(0x101, vec![0x84]), Ev::Write(0x100, vec![0x0A]),
        Ev::Pattern(Pattern::Tps1), Ev::Drive(D00), Ev::Write(0x102, vec![0x21, 0, 0, 0, 0]), Ev::Wait(100), Ev::Read(0x202),
        Ev::Drive(d20), Ev::Write(0x103, vec![2, 2, 2, 2]), Ev::Wait(100), Ev::Read(0x202),
        Ev::Pattern(Pattern::Tps4), Ev::Drive(d20), Ev::Write(0x102, vec![0x07, 2, 2, 2, 2]), Ev::Wait(400), Ev::Read(0x202),
        Ev::Drive(d21), Ev::Write(0x103, vec![0x0A, 0x0A, 0x0A, 0x0A]), Ev::Wait(400), Ev::Read(0x202),
        Ev::Write(0x102, vec![0]),
    ];
    assert_eq!(s.ev, want);
}

#[test]
fn equalizations_pattern_by_the_sink_and_two_lanes_write_two_bytes() {
    let link = Link { rate: 0x14, lanes: 2 };
    let mut c = caps(0x14, 4);
    c.tps4 = false;
    let mut s = Sim::new(2, D00, D00);
    assert_eq!(dp::train(&mut s, link, &c).unwrap().pattern, Pattern::Tps3);
    assert!(s.writes().contains(&(0x102, vec![0x23, 0, 0])));
    assert!(s.writes().contains(&(0x101, vec![0x82])));
    c.tps3 = false;
    c.enhanced_framing = false;
    c.downspread = false;
    let mut s = Sim::new(2, D00, D00);
    assert_eq!(dp::train(&mut s, link, &c).unwrap().pattern, Pattern::Tps2);
    assert!(s.writes().contains(&(0x102, vec![0x22, 0, 0])));
    assert!(s.writes().contains(&(0x101, vec![0x02])) && s.writes().contains(&(0x107, vec![0])));
}

#[test]
fn clock_recovery_fails_at_swing_3_or_after_five_tries_at_one_swing() {
    let link = Link { rate: 0x0A, lanes: 4 };
    // The sink needs swing 3 with pre-emphasis 1, which the source never sends together.
    let mut s = Sim::new(4, Drive { swing: 3, emphasis: 1 }, D00);
    match dp::train(&mut s, link, &caps(0x14, 4)) {
        Err(TrainError::ClockRecovery { drive, tries, .. }) => { assert_eq!(drive.swing, 3); assert_eq!(tries, 2); }
        r => panic!("{:?}", r),
    }
    // A sink stuck asking for swing 1: five tries at it end clock recovery.
    let mut s = Sim::new(4, D00, D00);
    s.stuck = Some(Drive { swing: 1, emphasis: 0 });
    match dp::train(&mut s, link, &caps(0x14, 4)) {
        Err(TrainError::ClockRecovery { tries, drive, .. }) => { assert_eq!(drive.swing, 1); assert_eq!(tries, 1 + dp::CR_SAME_SWING_TRIES); }
        r => panic!("{:?}", r),
    }
    assert!(!s.ev.contains(&Ev::Pattern(Pattern::Tps4)), "equalization begun after a failed clock recovery");
}

#[test]
fn equalization_fails_after_five_tries_or_when_clock_recovery_is_lost() {
    let link = Link { rate: 0x0A, lanes: 4 };
    let mut s = Sim::new(4, D00, D00);
    s.never_eq = true;
    assert!(matches!(dp::train(&mut s, link, &caps(0x14, 4)), Err(TrainError::Equalization { tries: dp::EQ_TRIES, .. })));
    assert_ne!(s.writes().last(), Some(&(0x102, vec![0])), "the end of training written after a failure");
    let mut s = Sim::new(4, D00, D00);
    s.lose_cr = true;
    assert!(matches!(dp::train(&mut s, link, &caps(0x14, 4)), Err(TrainError::ClockRecoveryLost { tries: 1, .. })));
    // A DPCD write that fails ends it with that failure.
    let mut s = Sim::new(4, D00, D00);
    s.fail_at = Some(0x100);
    assert_eq!(dp::train(&mut s, link, &caps(0x14, 4)), Err(TrainError::Io(0x100)));
}

#[test]
fn the_waits_follow_the_sinks_interval() {
    let mut c = caps(0x14, 4);
    c.rd_interval = 0x03;
    let mut s = Sim::new(4, D00, D00);
    dp::train(&mut s, Link { rate: 0x0A, lanes: 4 }, &c).unwrap();
    let waits: Vec<u32> = s.ev.iter().filter_map(|e| if let Ev::Wait(u) = e { Some(*u) } else { None }).collect();
    assert_eq!(waits, vec![12_000, 12_000]);
}

// --- the plans ---

fn stage_of(plan: &dcn::Plan, want: &Step) -> Option<u8> {
    let mut stage = 0;
    for s in plan.steps() { if let Step::Begin(n) = s { stage = n; } else if s == *want { return Some(stage); } }
    None
}
fn updates(plan: &dcn::Plan) -> Vec<(Reg, u32, u32)> { plan.steps().filter_map(|s| if let Step::Update { reg, mask, value } = s { Some((reg, mask, value)) } else { None }).collect() }

#[test]
fn the_dp_plan_in_display_cores_order() {
    let link = Link { rate: 0x0A, lanes: 4 };
    let pipe = Pipe { otg: 2, opp: 2, dig_fe: 4 };
    let p = dp::light_plan(pipe, DP_2, &P2560, link, Squares::ColorSquares, FW_HDMI).unwrap();
    let stages: Vec<u8> = p.before.steps().filter_map(|s| if let Step::Begin(n) = s { Some(n) } else { None }).collect();
    assert_eq!(stages, (1..=8).collect::<Vec<_>>());
    // Stage 2: the DP DTO through table 12; no PHY PLL, no resync.
    let dto = Step::Call(Table::SetPixelClock { pixclk_100hz: 2_685_000, pll_id: 11, encoder_id: 0x21, encoder_mode: 0, crtc_id: 2, deep_color: 0, misc: 0 });
    assert_eq!(stage_of(&p.before, &dto), Some(2));
    assert!(!p.before.written().any(|r| (0..5).any(|i| R::PhypllPixclkResyncCntl.at(i) == Some(r))));
    // Stage 8: the PHY taken, then table 76 in DP mode at HBR's symbol clock on four lanes, HPD 4, DIG E, a DP connector.
    let enable = Step::Call(Table::DigTransmitter { phy: 4, action: 1, mode: 0, lanes: 4, symclk_10khz: 27_000, hpd_sel: 4, dig_fe_sel: 0x10, connector_id: 0x13 });
    assert_eq!(stage_of(&p.before, &enable), Some(8));
    let steps: Vec<Step> = p.before.steps().collect();
    let at = |s: &Step| steps.iter().position(|x| x == s).unwrap();
    let cntl6 = reg(R::RdpcsPhyCntl6, 4);
    let take = [Step::Wait { reg: cntl6, mask: RDPCS_PHY_DPALT_DISABLE.mask(), value: 0, timeout_us: dp::ALT_MODE_LIMIT_US },
                Step::Update { reg: cntl6, mask: RDPCS_PHY_DPALT_DISABLE_ACK.mask(), value: 0 }, Step::Hold { us: 40 },
                Step::Wait { reg: cntl6, mask: RDPCS_PHY_DPALT_DISABLE.mask(), value: 0, timeout_us: 0 },
                Step::Update { reg: cntl6, mask: RDPCS_PHY_DP_REF_CLK_EN.mask(), value: RDPCS_PHY_DP_REF_CLK_EN.put(1) }];
    let first = at(&take[0]);
    assert_eq!(&steps[first..first + 5], &take[..]);
    assert!(first + 5 == at(&enable));
    // The back end in DP mode from DIG E, four lanes, before the PHY; the MSA of the mode in stage 6.
    let u = updates(&p.before);
    assert!(u.contains(&(reg(R::DigBeCntl, 4), DIG_MODE.mask() | DIG_FE_SOURCE_SELECT.mask(), DIG_FE_SOURCE_SELECT.put(0x10))));
    assert!(u.contains(&(reg(R::DpConfig, 4), DP_UDI_LANES.mask(), 3)));
    let msa: Vec<u32> = [R::DpMsaTimingParam1, R::DpMsaTimingParam2, R::DpMsaTimingParam3, R::DpMsaTimingParam4].iter()
        .map(|r| u.iter().find(|(x, _, _)| *x == reg(*r, 4)).unwrap().2).collect();
    assert_eq!(msa, vec![2720 << 16 | 1646, 112 << 16 | 43, 32 << 16 | 1 << 15 | 10, 2560 << 16 | 1600]);
    assert!(u.contains(&(reg(R::DpMsaColorimetry, 4), DP_MSA_MISC0.mask(), 0x20 << 24)));
    // After training: training complete before the stream, M/N from the clocks, the FIFO pulsed, the stream on last.
    let a: Vec<Step> = p.after.steps().collect();
    let pos = |r: R, i: u8, v: u32| a.iter().position(|s| matches!(s, Step::Update { reg, value, .. } if *reg == self::reg(r, i) && *value == v)).unwrap();
    assert_eq!(dp::vid_m(268_500, &link), (0x8000u64 * 268_500 / 270_000) as u32);
    let (complete, m, start, on) = (pos(R::DpLinkCntl, 4, DP_LINK_TRAINING_COMPLETE.put(1)), pos(R::DpVidM, 4, dp::vid_m(268_500, &link)),
        pos(R::DigFeCntl, 4, DIG_START.put(1)), pos(R::DpVidStreamCntl, 4, DP_VID_STREAM_ENABLE.put(1)));
    assert!(complete < m && m < start && start < on && on == a.len() - 1, "{} {} {} {}", complete, m, start, on);
}

#[test]
fn the_dp_plan_refuses_the_firmwares_pipe_another_front_end_and_a_link_too_slow() {
    let link = Link { rate: 0x0A, lanes: 4 };
    let pipe = Pipe { otg: 2, opp: 2, dig_fe: 4 };
    // The firmware on DP-2 itself: its PHY is the firmware's.
    assert_eq!(dp::light_plan(pipe, DP_2, &P2560, link, Squares::ColorSquares, FW_DP2).err(), Some(PlanError::Protected));
    assert_eq!(dp::light_plan(Pipe { otg: 0, opp: 2, dig_fe: 4 }, DP_2, &P2560, link, Squares::ColorSquares, FW_HDMI).err(), Some(PlanError::Protected));
    // DP-1 beside the firmware on DP-2 is allowed, on its own DIG D.
    assert!(dp::light_plan(Pipe { otg: 2, opp: 2, dig_fe: 3 }, DP_1, &P2560, link, Squares::ColorSquares, FW_DP2).is_ok());
    assert_eq!(dp::light_plan(Pipe { otg: 2, opp: 2, dig_fe: 3 }, DP_2, &P2560, link, Squares::ColorSquares, FW_HDMI).err(), Some(PlanError::NoSuchInstance));
    assert_eq!(dp::light_plan(pipe, DP_2, &P2560, Link { rate: 0x06, lanes: 4 }, Squares::ColorSquares, FW_HDMI).err(), Some(PlanError::ClockTooHigh));
}

/// The registers a DP plan on `pipe` and `output` may write: its OTG's, ODM's and VTG's, its OPP's and pattern generator's,
/// the DIG and DP blocks of its letter, and its PHY's alternate-mode register.
fn allowed(pipe: Pipe, phy: u8, r: Reg) -> bool {
    let seg2 = |d: u32| (0x34C0 + d) * 4;
    let o = r.offset();
    let t = pipe.otg as u32;
    let in_range = |first: u32, n: u32| (seg2(first)..seg2(first + n)).contains(&o);
    in_range(0x1B2A + 0x80 * t, 0x80) || in_range(0x1ACA + 0x10 * t, 0x10) || o == seg2(0x528 + t)
        || o == seg2(0x188C + 0x5A * pipe.opp as u32) || in_range(0x1854 + 0x5A * pipe.opp as u32, 7)
        || in_range(0x2068 + 0x100 * phy as u32, 0x100) || o == seg2(0x2946 + 0xD8 * phy as u32)
}

#[test]
fn the_dp_plans_write_only_their_pipe_and_phy_and_never_the_firmwares() {
    let link = Link { rate: 0x14, lanes: 2 };
    for (pipe, output, fw) in [(Pipe { otg: 2, opp: 2, dig_fe: 4 }, DP_2, FW_HDMI), (Pipe { otg: 1, opp: 1, dig_fe: 3 }, DP_1, FW_DP2), (Pipe { otg: 3, opp: 3, dig_fe: 4 }, DP_2, FW_HDMI)] {
        let p = dp::light_plan(pipe, output, &P2560, link, Squares::ColorSquares, fw).unwrap();
        let off = dp::off_plan(output, pipe.dig_fe).unwrap();
        let tp = dp::pattern_plan(output.phy, Pattern::Tps2).unwrap();
        for r in p.before.written().chain(p.after.written()).chain(off.written()).chain(tp.written()) {
            assert!(allowed(pipe, output.phy, r), "{:05X} off DP pipe {:?}", r.offset(), pipe);
            assert!(!fw.registers().any(|x| x == r), "{:05X}: the firmware's", r.offset());
        }
        for s in p.before.steps().chain(p.after.steps()).chain(off.steps()) {
            if let Step::Wait { reg, .. } = s { assert!(allowed(pipe, output.phy, reg), "a wait on {:05X}", reg.offset()); }
        }
    }
}

#[test]
fn the_off_plan_stops_the_stream_then_the_phy_then_gives_the_phy_back() {
    let off = dp::off_plan(DP_2, 4).unwrap();
    let s: Vec<Step> = off.steps().collect();
    let cntl = reg(R::DpVidStreamCntl, 4);
    assert_eq!(s[0], Step::Update { reg: cntl, mask: DP_VID_STREAM_DIS_DEFER.mask(), value: DP_VID_STREAM_DIS_DEFER.put(2) });
    assert_eq!(s[1], Step::Update { reg: cntl, mask: DP_VID_STREAM_ENABLE.mask(), value: 0 });
    assert!(matches!(s[2], Step::Wait { reg, .. } if reg == cntl));
    let disable = s.iter().position(|x| matches!(x, Step::Call(Table::DigTransmitter { action: 0, phy: 4, hpd_sel: 4, .. }))).unwrap();
    let cntl6 = reg(R::RdpcsPhyCntl6, 4);
    let ack = s.iter().position(|x| *x == Step::Update { reg: cntl6, mask: RDPCS_PHY_DPALT_DISABLE_ACK.mask(), value: RDPCS_PHY_DPALT_DISABLE_ACK.put(1) }).unwrap();
    let clk = s.iter().position(|x| *x == Step::Update { reg: cntl6, mask: RDPCS_PHY_DP_REF_CLK_EN.mask(), value: 0 }).unwrap();
    assert!(3 <= disable && disable < ack && ack < clk && clk == s.len() - 1);
    // The source's drive goes to table 76 as one call for every lane.
    assert_eq!(dp::drive_call(&DP_2, &Link { rate: 0x14, lanes: 2 }, Drive { swing: 1, emphasis: 2 }),
               Table::DigTransmitter { phy: 4, action: 11, mode: 0x11, lanes: 2, symclk_10khz: 54_000, hpd_sel: 4, dig_fe_sel: 0, connector_id: 0x13 });
}

// --- the Ryzen's tables in DP mode ---

#[derive(Default)]
struct Model { regs: HashMap<u32, u32>, writes: Vec<(u32, u32, u32)>, reads: usize, set: Vec<(u32, u32)>, ack: Vec<(u32, u32)> }
impl atom::Machine for Model {
    fn read(&mut self, reg: Reg) -> Option<u32> {
        self.reads += 1;
        let mut v = *self.regs.get(&reg.offset()).unwrap_or(&0);
        for &(o, bits) in &self.set { if o == reg.offset() { v |= bits; } }
        for &(o, ack) in &self.ack { if o == reg.offset() { v = (v & !ack) | ((v & (ack >> 1)) << 1); } }
        Some(v)
    }
    fn write(&mut self, reg: Reg, value: u32) -> bool {
        let old = self.regs.insert(reg.offset(), value).unwrap_or(0);
        self.writes.push((reg.offset(), value, old));
        true
    }
}

#[test]
fn the_ryzens_tables_12_and_76_in_dp_mode_on_phy_e() {
    let skip = |why: String| { use std::io::Write; let _ = writeln!(std::io::stderr(), "the_ryzens_tables_12_and_76_in_dp_mode_on_phy_e SKIPPED: {}", why); };
    let Ok(path) = std::env::var("MIND_AMD_VBIOS") else { skip("MIND_AMD_VBIOS is not set (the Ryzen's VBIOS image, not in the repository)".into()); return };
    let Ok(bytes) = std::fs::read(&path) else { skip(format!("MIND_AMD_VBIOS names {}, which cannot be read", path)); return };
    assert!(bytes.len() == 55296 && bytes.windows(15).any(|w| w == b"113-CEZANNE-021"), "not the Ryzen's image");
    let image = atom::Image::new(&bytes).unwrap();
    let link = Link { rate: 0x0A, lanes: 4 };
    let pipe = Pipe { otg: 2, opp: 2, dig_fe: 4 };
    let p = dp::light_plan(pipe, DP_2, &P2560, link, Squares::ColorSquares, FW_HDMI).unwrap();
    let calls: Vec<Table> = p.before.steps().filter_map(|s| if let Step::Call(t) = s { Some(t) } else { None })
        .chain([dp::drive_call(&DP_2, &link, Drive { swing: 1, emphasis: 1 })])
        .chain(dp::off_plan(DP_2, 4).unwrap().steps().filter_map(|s| if let Step::Call(t) = s { Some(t) } else { None })).collect();
    assert_eq!(calls.len(), 4);
    let mut interp = atom::Interpreter::new(image);
    let mut m = Model::default();
    // PHY E's statuses the tables poll, as the first-light case answers PHY A's (RDPCSTX4: segment 2, 0x2940 + 0xD8 x 4).
    let rdpcs4 = |dword: u32| (0x34C0 + dword + 0xD8 * 4) * 4;
    m.set.push((rdpcs4(0x2940), 1 << 28));
    m.ack.push((rdpcs4(0x2943), 0x2020_2020));
    m.set.push((rdpcs4(0x294C), 1 << 7));
    m.ack.push((rdpcs4(0x2928), 1 << 2));
    m.ack.push((rdpcs4(0x2931), 1 << 10));
    // DP-2 in the alternate mode, four lanes: as the platform leaves PHY E with the monitor in.
    m.regs.insert(rdpcs4(0x2946), RDPCS_PHY_DPALT_DP4.put(1) | RDPCS_PHY_DP_REF_CLK_EN.put(1));
    let seg = |s: u32, d: u32| ([0x12u32, 0xC0, 0x34C0][s as usize] + d) * 4;
    let name = |o: u32| dcn::ALL.iter().flat_map(|&r| (0..r.instances()).map(move |i| (r, i))).find(|&(r, i)| r.at(i).map(|x| x.offset()) == Some(o))
        .map(|(r, i)| format!("{}{}_{}", r.block(), i, r.name())).unwrap_or_else(|| { let d = o / 4; if d >= 0x34C0 { format!("seg 2 {:#06x}", d - 0x34C0) } else { format!("seg 1 {:#06x}", d - 0xC0) } });
    for t in &calls {
        let (params, n) = t.parameters();
        let first = m.writes.len();
        let r = interp.run(t.index(), &params[..n], &mut m);
        println!("== table {} {:?}: {:?}", t.index(), t, r.as_ref().map(|o| (o.steps, o.calls, o.delay_us)));
        for (o, v, old) in &m.writes[first..] { println!("  WRITE {:05X} {:<36} = {:08X} (was {:08X})", o, name(*o), v, old); }
        assert!(r.is_ok(), "table {} did not end: {:?}", t.index(), r);
    }
    // Every write on DP-2's path: PHY E's DPCSTX4/RDPCSTX4, DIG E and DP E, UNIPHYE, SYMCLKE, PHYPLLE, OTG 2's pixel rate and
    // DP DTO; or table 12's one write to PHY A's RDPCSTX0_RDPCSTX_PHY_FUSE0, which it makes for every PHY (213-DRV-0112).
    let path = [(2, 0x2928 + 0xD8 * 4, 0xD8), (2, 0x2468, 0x100), (2, 0x2875, 2), (1, 0xA4, 1), (1, 0x4C, 1), (1, 0x88, 4)];
    for (o, _, _) in &m.writes {
        let on_path = path.iter().any(|&(s, first, n)| (seg(s, first)..seg(s, first + n)).contains(o));
        assert!(on_path || *o == light::TABLE12_SETS_FOR_EVERY_PHY, "a write off DP-2's path: {:05X} {}", o, name(*o));
        assert!(!FW_HDMI.registers().any(|r| r.offset() == *o), "the firmware's {:05X}", o);
    }
}
