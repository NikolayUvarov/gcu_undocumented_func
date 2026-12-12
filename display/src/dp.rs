//! 213-DRV-0127: DisplayPort on the Ryzen's USB-C outputs, as data and logic a host case checks: the outputs, the sink's
//! DPCD (its capabilities and the link's status), the alternate mode the platform set in the PHY and the PHY's take and
//! give-back, the link's size for a mode, 8b/10b link training against two narrow interfaces (the sink's DPCD, the
//! source's pattern and drive), and the DP pipe's stages as a plan beside `dcn::first_light`. The facts and the order are
//! Display Core's on DCN 2.1 (Linux v7.0: dcn20/dcn21_link_encoder.c, dcn10_link_encoder.c, dcn10/dcn20_stream_encoder.c,
//! link_dpms.c, link_dp_training*.c, link_dp_capability.c, dce_clock_source.c) and the DisplayPort standard's DPCD;
//! hwdocs/cezanne-display.md has them with their sources. Nothing here touches hardware; it is a plan (MC-12.3).

use crate::dcn::{self, field::*, Output, Pipe, Plan, PlanError, Protected, Reg, Step, Table, R};
use crate::timing::Timing;

/// DP-2, the maintainer's USB-C socket: VBIOS path 4, PHY E (UNIPHY2, encoder 0x21), HPD pin 4, a DisplayPort connector.
pub const DP_2: Output = Output { phy: 4, hpd: 3, encoder_id: 0x21, connector_id: 0x13 };
/// DP-1, the other USB-C socket: path 3, PHY D (UNIPHY1, encoder 0x20), HPD pin 3.
pub const DP_1: Output = Output { phy: 3, hpd: 2, encoder_id: 0x20, connector_id: 0x13 };
/// The board's USB-C outputs, as `aux::LINES` orders their lines.
pub const OUTPUTS: [Output; 2] = [DP_2, DP_1];
pub fn name(o: &Output) -> &'static str { if *o == DP_2 { "DP-2" } else if *o == DP_1 { "DP-1" } else { "AN OUTPUT OFF THE BOARD" } }
/// The AUX line of a USB-C output.
pub fn line_of(o: &Output) -> Option<crate::aux::Line> { crate::aux::LINES.iter().copied().find(|l| l.phy == o.phy) }

/// DPCD addresses (VESA DisplayPort; Linux's drm_dp.h names them).
pub mod dpcd {
    pub const REV: u32 = 0x000;
    pub const MAX_LINK_RATE: u32 = 0x001;
    pub const MAX_LANE_COUNT: u32 = 0x002;
    pub const MAX_DOWNSPREAD: u32 = 0x003;
    pub const TRAINING_AUX_RD_INTERVAL: u32 = 0x00E;
    pub const LINK_BW_SET: u32 = 0x100;
    pub const LANE_COUNT_SET: u32 = 0x101;
    pub const TRAINING_PATTERN_SET: u32 = 0x102;
    pub const TRAINING_LANE0_SET: u32 = 0x103;
    pub const DOWNSPREAD_CTRL: u32 = 0x107;
    pub const MAIN_LINK_CHANNEL_CODING_SET: u32 = 0x108;
    pub const SINK_COUNT: u32 = 0x200;
    pub const LANE0_1_STATUS: u32 = 0x202;
    pub const SET_POWER: u32 = 0x600;
    pub const EXTENDED_RECEIVER_CAPS: u32 = 0x2200;
    /// 0x002's and 0x003's bits; 0x00E's.
    pub const ENHANCED_FRAME_CAP: u8 = 0x80;
    pub const TPS3_SUPPORTED: u8 = 0x40;
    pub const TPS4_SUPPORTED: u8 = 0x80;
    pub const MAX_DOWNSPREAD_0_5: u8 = 0x01;
    pub const EXTENDED_CAPS_PRESENT: u8 = 0x80;
    /// 0x102's: the patterns and scrambling off; 0x107's 0.5 % down-spread; 0x108's 8b/10b; 0x600's D0.
    pub const SCRAMBLING_DISABLE: u8 = 0x20;
    pub const SPREAD_AMP_0_5: u8 = 0x10;
    pub const CODING_8B10B: u8 = 0x01;
    pub const POWER_D0: u8 = 0x01;
}

/// The link rates of 8b/10b, as DPCD 0x001 and 0x100 code them: RBR, HBR, HBR2, HBR3.
pub const RATES: [u8; 4] = [0x06, 0x0A, 0x14, 0x1E];
/// The board's fastest (encoder caps 0x10F: `HBR3_EN`) and the encoder's lanes.
pub const BOARD_MAX_RATE: u8 = 0x1E;
pub const MAX_LANES: u8 = 4;
/// Bits a pixel: RGB, 8 bits a colour.
pub const BITS_PER_PIXEL: u32 = 24;

/// The sink's receiver capabilities: DPCD 0x000 to 0x00F, the extended ones (0x2200) over them where 0x00E says so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caps { pub rev: u8, pub max_rate: u8, pub max_lanes: u8, pub enhanced_framing: bool, pub tps3: bool, pub tps4: bool, pub downspread: bool, pub rd_interval: u8 }

impl Caps {
    /// The capabilities in `base` (0x000..0x00F), with the extended field's (0x2200..0x220F) rev, rate, lanes and
    /// down-spread over them when the base says it is present (as Display Core's `dp_overwrite_extended_receiver_cap`).
    pub fn parse(base: &[u8; 16], extended: Option<&[u8; 16]>) -> Caps {
        let ext = extended.filter(|_| base[dpcd::TRAINING_AUX_RD_INTERVAL as usize] & dpcd::EXTENDED_CAPS_PRESENT != 0);
        let b = ext.unwrap_or(base);
        Caps {
            rev: b[0], max_rate: b[1], max_lanes: b[2] & 0x1F, enhanced_framing: b[2] & dpcd::ENHANCED_FRAME_CAP != 0,
            tps3: b[2] & dpcd::TPS3_SUPPORTED != 0, tps4: b[3] & dpcd::TPS4_SUPPORTED != 0, downspread: b[3] & dpcd::MAX_DOWNSPREAD_0_5 != 0,
            rd_interval: base[dpcd::TRAINING_AUX_RD_INTERVAL as usize],
        }
    }
    /// Whether the base block says an extended field follows at 0x2200.
    pub fn has_extended(base: &[u8; 16]) -> bool { base[dpcd::TRAINING_AUX_RD_INTERVAL as usize] & dpcd::EXTENDED_CAPS_PRESENT != 0 }
    /// Clock recovery's wait (`get_cr_training_aux_rd_interval`): 100 us, 400 us when 0x00E is not zero, its interval x 4 ms
    /// when that is set.
    pub fn cr_wait_us(&self) -> u32 {
        match (self.rd_interval, self.rd_interval & 0x7F) { (0, _) => 100, (_, 0) => 400, (_, n) => n.min(4) as u32 * 4000 }
    }
    /// Equalization's (`get_eq_training_aux_rd_interval`): 400 us, or 4, 8, 12, 16 ms by 0x00E's interval.
    pub fn eq_wait_us(&self) -> u32 { match self.rd_interval & 0x7F { 0 => 400, n @ 1..=4 => n as u32 * 4000, _ => 400 } }
}

/// A rate's name.
pub fn rate_name(rate: u8) -> &'static str { match rate { 0x06 => "RBR", 0x0A => "HBR", 0x14 => "HBR2", 0x1E => "HBR3", _ => "?" } }

/// The link: its rate (the DPCD's code) and lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link { pub rate: u8, pub lanes: u8 }
impl Link {
    /// The symbol clock: the code x 27 MHz.
    pub fn symbol_khz(&self) -> u32 { self.rate as u32 * 27_000 }
    /// What it carries of 8b/10b's data, in kbit/s: eight bits a symbol on each lane.
    pub fn capacity_kbps(&self) -> u64 { self.symbol_khz() as u64 * 8 * self.lanes as u64 }
    /// Table 76's `symclk_10khz`.
    pub fn symclk_10khz(&self) -> u32 { self.symbol_khz() / 10 }
}

/// The alternate mode as the platform set it in a USB-C PHY's RDPCSTX_PHY_CNTL6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AltMode { pub dp: bool, pub four_lanes: bool, pub ack: bool, pub ref_clk: bool }
impl AltMode {
    pub fn of(cntl6: u32) -> AltMode {
        AltMode { dp: RDPCS_PHY_DPALT_DISABLE.get(cntl6) == 0, four_lanes: RDPCS_PHY_DPALT_DP4.get(cntl6) == 1,
                  ack: RDPCS_PHY_DPALT_DISABLE_ACK.get(cntl6) == 1, ref_clk: RDPCS_PHY_DP_REF_CLK_EN.get(cntl6) == 1 }
    }
    /// The lanes the mode leaves DisplayPort: none out of it, four, or two beside USB 3.
    pub fn lanes(&self) -> u8 { if !self.dp { 0 } else if self.four_lanes { 4 } else { 2 } }
}
/// After a plug, how long the alternate mode is awaited and how often it is read (`wait_for_entering_dp_alt_mode`).
pub const ALT_MODE_LIMIT_US: u32 = 200_000;
pub const ALT_MODE_POLL_US: u32 = 500;
/// The PHY's take: the acknowledge written 0, then this long before the mode is read again (`dcn21_link_encoder_acquire_phy`).
pub const ALT_MODE_SETTLE_US: u32 = 40;

/// Why no link carries a mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoLink {
    /// The alternate mode gives DisplayPort no lane.
    NotInAltMode,
    /// The sink names no rate or lane count the source has.
    NoCommonLink,
    /// The mode needs more than the fastest common link carries.
    TooFast { needed_kbps: u64, best_kbps: u64 },
}

/// The link for `pixel_khz` (`decide_dp_link_settings`): the first of 1, 2 and 4 lanes at RBR, then at HBR, HBR2 and HBR3
/// whose capacity carries the mode, within the sink's rate and lanes, the board's HBR3 and the alternate mode's lanes.
pub fn choose(caps: &Caps, alt: &AltMode, pixel_khz: u32) -> Result<Link, NoLink> {
    let lanes = caps.max_lanes.min(MAX_LANES).min(alt.lanes());
    if alt.lanes() == 0 { return Err(NoLink::NotInAltMode); }
    let needed = pixel_khz as u64 * BITS_PER_PIXEL as u64;
    let mut best = None;
    for rate in RATES.iter().copied().filter(|&r| r <= caps.max_rate.min(BOARD_MAX_RATE)) {
        for n in [1u8, 2, 4].into_iter().filter(|&n| n <= lanes) {
            let l = Link { rate, lanes: n };
            if l.capacity_kbps() >= needed { return Ok(l); }
            best = Some(l);
        }
    }
    match best { None => Err(NoLink::NoCommonLink), Some(b) => Err(NoLink::TooFast { needed_kbps: needed, best_kbps: b.capacity_kbps() }) }
}

/// The link's status, DPCD 0x202 to 0x207: each lane's nibble, the alignment, the sink's status, the drive each lane asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status { pub lanes: [u8; 2], pub align: u8, pub sink: u8, pub adjust: [u8; 2] }
impl Status {
    pub fn parse(b: &[u8; 6]) -> Status { Status { lanes: [b[0], b[1]], align: b[2], sink: b[3], adjust: [b[4], b[5]] } }
    fn nibble(&self, lane: u8) -> u8 { self.lanes[lane as usize / 2] >> (4 * (lane % 2)) & 0xF }
    /// Every lane's CR_DONE.
    pub fn cr_done(&self, lanes: u8) -> bool { (0..lanes).all(|n| self.nibble(n) & 1 != 0) }
    /// Every lane's CHANNEL_EQ_DONE and SYMBOL_LOCKED, and INTERLANE_ALIGN_DONE.
    pub fn eq_done(&self, lanes: u8) -> bool { (0..lanes).all(|n| self.nibble(n) & 0x6 == 0x6) && self.align & 1 != 0 }
    /// The swing and pre-emphasis lane `n` asks for.
    pub fn asked(&self, lane: u8) -> Drive {
        let b = self.adjust[lane as usize / 2] >> (4 * (lane % 2));
        Drive { swing: b & 3, emphasis: b >> 2 & 3 }
    }
    /// The largest of each that any lane asks for, kept within what the source sends (`dp_decide_lane_settings`).
    pub fn wanted(&self, lanes: u8) -> Drive {
        let (s, e) = (0..lanes).fold((0, 0), |(s, e), n| { let d = self.asked(n); (s.max(d.swing), e.max(d.emphasis)) });
        Drive { swing: s, emphasis: e }.capped()
    }
}

/// A drive level: voltage swing and pre-emphasis, 0 to 3 each, at most 3 together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drive { pub swing: u8, pub emphasis: u8 }
impl Drive {
    /// Within the levels the source sends: the pre-emphasis at most 3 less the swing (`get_max_pre_emphasis_for_voltage_swing`).
    pub fn capped(self) -> Drive { let swing = self.swing.min(3); Drive { swing, emphasis: self.emphasis.min(3 - swing) } }
    /// The DPCD's TRAINING_LANEx_SET byte, with its reached-the-maximum bits.
    pub fn lane_set(&self) -> u8 { self.swing | if self.swing == 3 { 0x04 } else { 0 } | self.emphasis << 3 | if self.emphasis == 3 { 0x20 } else { 0 } }
    /// Table 76's `dplaneset` for `SETUP_VSEMPH`: swing and pre-emphasis only (`dcn10_link_encoder_dp_set_lane_settings`).
    pub fn plane_set(&self) -> u8 { self.swing | self.emphasis << 3 }
}

/// The equalization pattern: the source's DP_DPHY_TRAINING_PATTERN_SEL and the DPCD's 0x102 byte. TPS4 is sent scrambled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern { Tps1, Tps2, Tps3, Tps4 }
impl Pattern {
    pub fn select(self) -> u32 { match self { Pattern::Tps1 => 0, Pattern::Tps2 => 1, Pattern::Tps3 => 2, Pattern::Tps4 => 3 } }
    pub fn dpcd(self) -> u8 { match self { Pattern::Tps1 => 0x21, Pattern::Tps2 => 0x22, Pattern::Tps3 => 0x23, Pattern::Tps4 => 0x07 } }
    /// Equalization's for the sink (`decide_eq_training_pattern`; DCN 2.1's encoder has TPS3 and TPS4).
    pub fn for_eq(caps: &Caps) -> Pattern { if caps.tps4 { Pattern::Tps4 } else if caps.tps3 { Pattern::Tps3 } else { Pattern::Tps2 } }
}

/// Clock recovery's limits: five tries at one swing, ten in all; equalization's five.
pub const CR_SAME_SWING_TRIES: u32 = 5;
pub const CR_TRIES: u32 = 10;
pub const EQ_TRIES: u32 = 5;

/// What training needs: the sink's DPCD over AUX, and the source's pattern and drive.
pub trait Training {
    type Error: Copy;
    fn dpcd_read(&mut self, address: u32, buf: &mut [u8]) -> Result<(), Self::Error>;
    fn dpcd_write(&mut self, address: u32, data: &[u8]) -> Result<(), Self::Error>;
    /// The source's training pattern (DP_DPHY_TRAINING_PATTERN_SEL, training not complete, no bypass, no PRBS).
    fn pattern(&mut self, p: Pattern) -> Result<(), Self::Error>;
    /// The source's drive on every lane (table 76's SETUP_VSEMPH).
    fn drive(&mut self, d: Drive) -> Result<(), Self::Error>;
    fn wait_us(&mut self, us: u32);
}

/// How training ended when it did not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainError<E> {
    /// A DPCD transfer or a source write failed.
    Io(E),
    /// Clock recovery did not lock: at swing 3, at the same swing `CR_SAME_SWING_TRIES` times, or after `CR_TRIES`.
    ClockRecovery { tries: u32, drive: Drive, status: Status },
    /// Equalization lost clock recovery.
    ClockRecoveryLost { tries: u32, status: Status },
    /// Equalization did not finish in `EQ_TRIES`.
    Equalization { tries: u32, status: Status },
}

/// A trained link: its drive and how many tries each phase took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trained { pub link: Link, pub drive: Drive, pub cr_tries: u32, pub eq_tries: u32, pub pattern: Pattern }

fn status<T: Training>(t: &mut T) -> Result<Status, TrainError<T::Error>> {
    let mut b = [0u8; 6];
    t.dpcd_read(dpcd::LANE0_1_STATUS, &mut b).map_err(TrainError::Io)?;
    Ok(Status::parse(&b))
}

/// 8b/10b link training at `link` (`dp_perform_link_training`, `perform_8b_10b_clock_recovery_sequence`,
/// `perform_8b_10b_channel_equalization_sequence`): the sink out of training and told the coding, the spread, the lanes
/// with enhanced framing and the rate; clock recovery with TPS1, the drive raised as the sink asks; equalization with
/// TPS4, TPS3 or TPS2; then the sink out of training. The source's video idle comes after, in the plan.
pub fn train<T: Training>(t: &mut T, link: Link, caps: &Caps) -> Result<Trained, TrainError<T::Error>> {
    let n = link.lanes as usize;
    let w = |t: &mut T, at: u32, data: &[u8]| t.dpcd_write(at, data).map_err(TrainError::Io);
    w(t, dpcd::TRAINING_PATTERN_SET, &[0])?;
    w(t, dpcd::MAIN_LINK_CHANNEL_CODING_SET, &[dpcd::CODING_8B10B])?;
    w(t, dpcd::DOWNSPREAD_CTRL, &[if caps.downspread { dpcd::SPREAD_AMP_0_5 } else { 0 }])?;
    w(t, dpcd::LANE_COUNT_SET, &[link.lanes | if caps.enhanced_framing { dpcd::ENHANCED_FRAME_CAP } else { 0 }])?;
    w(t, dpcd::LINK_BW_SET, &[link.rate])?;
    // Clock recovery.
    t.pattern(Pattern::Tps1).map_err(TrainError::Io)?;
    let (mut drive, mut tries, mut same) = (Drive::default(), 0u32, 0u32);
    loop {
        t.drive(drive).map_err(TrainError::Io)?;
        let mut set = [Pattern::Tps1.dpcd(), 0, 0, 0, 0];
        for b in set[1..=n].iter_mut() { *b = drive.lane_set(); }
        if tries == 0 { w(t, dpcd::TRAINING_PATTERN_SET, &set[..=n])?; } else { w(t, dpcd::TRAINING_LANE0_SET, &set[1..=n])?; }
        t.wait_us(caps.cr_wait_us());
        let s = status(t)?;
        tries += 1;
        if s.cr_done(link.lanes) { break; }
        let next = s.wanted(link.lanes);
        if drive.swing == 3 || tries >= CR_TRIES { return Err(TrainError::ClockRecovery { tries, drive, status: s }); }
        same = if next.swing == drive.swing { same + 1 } else { 0 };
        if same >= CR_SAME_SWING_TRIES { return Err(TrainError::ClockRecovery { tries, drive, status: s }); }
        drive = next;
    }
    let cr_tries = tries;
    // Equalization.
    let pattern = Pattern::for_eq(caps);
    t.pattern(pattern).map_err(TrainError::Io)?;
    let mut eq = 0u32;
    loop {
        t.drive(drive).map_err(TrainError::Io)?;
        let mut set = [pattern.dpcd(), 0, 0, 0, 0];
        for b in set[1..=n].iter_mut() { *b = drive.lane_set(); }
        if eq == 0 { w(t, dpcd::TRAINING_PATTERN_SET, &set[..=n])?; } else { w(t, dpcd::TRAINING_LANE0_SET, &set[1..=n])?; }
        t.wait_us(caps.eq_wait_us());
        let s = status(t)?;
        eq += 1;
        if !s.cr_done(link.lanes) { return Err(TrainError::ClockRecoveryLost { tries: eq, status: s }); }
        if s.eq_done(link.lanes) { break; }
        if eq >= EQ_TRIES { return Err(TrainError::Equalization { tries: eq, status: s }); }
        drive = s.wanted(link.lanes);
    }
    w(t, dpcd::TRAINING_PATTERN_SET, &[0])?;
    Ok(Trained { link, drive, cr_tries, eq_tries: eq, pattern })
}

/// `ATOM_DP_DTO` (atomfirmware.h): table 12's PLL id for an OTG's DP DTO; `ATOM_ENCODER_MODE_DP`.
pub const ATOM_DP_DTO: u8 = 11;
pub const ENCODER_MODE_DP: u8 = 0;
/// `ATOM_TRANSMITTER_ACTION_SETUP_VSEMPH`: table 76 sets the drive of every lane.
pub const TRANSMITTER_SETUP_VSEMPH: u8 = 11;
/// DP_VID_N, as Display Core sets it: DP_VID_M follows the pixel clock over the symbol clock.
pub const VID_N: u32 = 0x8000;
pub fn vid_m(pixel_khz: u32, link: &Link) -> u32 { (VID_N as u64 * pixel_khz as u64 / link.symbol_khz() as u64) as u32 }

/// The MSA's values (`enc1_stream_encoder_dp_set_stream_attribute`): totals, active starts from the sync's leading edge,
/// sync widths and polarities (1 for negative), the active size.
pub fn msa(t: &Timing) -> [u32; 4] {
    let (h_total, v_total) = (t.h_total() as u32, t.v_total() as u32);
    let h_start = t.h_sync as u32 + t.h_back as u32;
    let v_start = t.v_sync as u32 + t.v_back as u32;
    [HIGH16.put(h_total) | LOW16.put(v_total), HIGH16.put(h_start) | LOW16.put(v_start),
     DP_MSA_HSYNCWIDTH.put(t.h_sync as u32) | DP_MSA_HSYNCPOLARITY.put(!t.h_sync_positive as u32)
         | DP_MSA_VSYNCWIDTH.put(t.v_sync as u32) | DP_MSA_VSYNCPOLARITY.put(!t.v_sync_positive as u32),
     HIGH16.put(t.h_active as u32) | LOW16.put(t.v_active as u32)]
}

fn reg(r: R, inst: u8) -> Result<Reg, PlanError> { r.at(inst).ok_or(PlanError::NoSuchInstance) }

/// The PHY taken from the platform (`dcn21_link_encoder_acquire_phy`): DisplayPort's lanes awaited, the acknowledge
/// cleared, the mode read again 40 us later (a Wait that fails at once when the platform took the lanes back), the
/// reference clock on.
pub fn take_phy(plan: &mut Plan, phy: u8) -> Result<(), PlanError> {
    let r = reg(R::RdpcsPhyCntl6, phy)?;
    plan.wait(r, RDPCS_PHY_DPALT_DISABLE, 0, ALT_MODE_LIMIT_US)?;
    plan.update(r, &[(RDPCS_PHY_DPALT_DISABLE_ACK, 0)])?;
    plan.push(Step::Hold { us: ALT_MODE_SETTLE_US })?;
    plan.wait(r, RDPCS_PHY_DPALT_DISABLE, 0, 0)?;
    plan.update(r, &[(RDPCS_PHY_DP_REF_CLK_EN, 1)])
}

/// The PHY given back (`dcn21_link_encoder_release_phy`): the acknowledge set, the reference clock off.
pub fn give_phy(plan: &mut Plan, phy: u8) -> Result<(), PlanError> {
    let r = reg(R::RdpcsPhyCntl6, phy)?;
    plan.update(r, &[(RDPCS_PHY_DPALT_DISABLE_ACK, 1)])?;
    plan.update(r, &[(RDPCS_PHY_DP_REF_CLK_EN, 0)])
}

/// `give_phy` as a plan of its own: an undo's give-back of the PHY (213-DRV-0127).
pub fn give_phy_plan(phy: u8) -> Result<Plan, PlanError> { let mut plan = Plan::default(); give_phy(&mut plan, phy)?; Ok(plan) }

/// The DP pipe's plan, in two parts around link training: `before` lights the pipe and the PHY, `after` takes the source to
/// video idle and unblanks the stream.
#[derive(Clone, Copy, Debug)]
pub struct DpPlan { pub before: Plan, pub after: Plan }

/// The DP pipe on a USB-C `output` through `pipe` at `timing` over `link`, the firmware's pipe and PHY left alone, in
/// Display Core's order for a DP stream (`link_set_dpms_on`): stages 1 to 5 as first light's with the OTG's DP DTO as the
/// pixel clock (table 12 with `ATOM_DP_DTO`); 6 the front end on the OTG and the stream's MSA; 7 the back end in DP mode,
/// its lanes and scrambler; 8 the PHY taken and enabled by table 76 in DP mode at the link's symbol clock. Then, after
/// training, video idle and the unblank. The front end is the output's own letter (its DP block serves both ends). It is a
/// plan (MC-12.3): it has run nowhere.
pub fn light_plan(pipe: Pipe, output: Output, timing: &Timing, link: Link, pattern: dcn::Pattern, protected: Protected) -> Result<DpPlan, PlanError> {
    if pipe.otg >= dcn::PIPES || pipe.opp >= dcn::PIPES || output.phy >= dcn::DIGS || output.hpd >= dcn::DIGS || pipe.dig_fe != output.phy {
        return Err(PlanError::NoSuchInstance);
    }
    if pipe.otg == protected.otg || pipe.opp == protected.opp || pipe.dig_fe == protected.dig_fe || output.phy == protected.phy {
        return Err(PlanError::Protected);
    }
    let otg = timing.otg().map_err(PlanError::Timing)?;
    if timing.pixel_khz as u64 * BITS_PER_PIXEL as u64 > link.capacity_kbps() { return Err(PlanError::ClockTooHigh); }
    let (t, o, d, p) = (pipe.otg, pipe.opp, pipe.dig_fe, output.phy);
    let mut plan = Plan::default();
    use R::*;

    plan.push(Step::Begin(1))?;
    plan.update(reg(OptcInputClockControl, t)?, &[(OPTC_INPUT_CLK_EN, 1), (OPTC_INPUT_CLK_GATE_DIS, 1)])?;
    plan.wait(reg(OptcInputClockControl, t)?, OPTC_INPUT_CLK_ON, 1, 1000)?;
    plan.update(reg(OtgClockControl, t)?, &[(OTG_CLOCK_EN, 1), (OTG_CLOCK_GATE_DIS, 1)])?;
    plan.wait(reg(OtgClockControl, t)?, OTG_CLOCK_ON, 1, 1000)?;

    // The pixel clock: the OTG's DP DTO through table 12 (dce112_program_pix_clk for CLOCK_SOURCE_ID_DP_DTO: no resync).
    plan.push(Step::Begin(2))?;
    plan.push(Step::Call(Table::SetPixelClock { pixclk_100hz: timing.pixel_khz * 10, pll_id: ATOM_DP_DTO, encoder_id: output.encoder_id,
        encoder_mode: ENCODER_MODE_DP, crtc_id: t, deep_color: 0, misc: 0 }))?;

    plan.push(Step::Begin(3))?;
    dcn::write_timing(&mut plan, t, &otg)?;

    plan.push(Step::Begin(4))?;
    plan.update(reg(OppPipeControl, o)?, &[(OPP_PIPE_CLOCK_EN, 1)])?;
    plan.update(reg(DpgDimensions, o)?, &[(DPG_ACTIVE_WIDTH, timing.h_active as u32), (DPG_ACTIVE_HEIGHT, timing.v_active as u32)])?;
    plan.update(reg(DpgOffsetSegment, o)?, &[(WHOLE, 0)])?;
    let (dpg_mode, res) = match pattern { dcn::Pattern::ColorSquares => (0, 6), dcn::Pattern::VerticalBars => (3, 0), dcn::Pattern::HorizontalBars => (4, 0) };
    plan.update(reg(DpgControl, o)?, &[(DPG_EN, 1), (DPG_MODE, dpg_mode), (DPG_DYNAMIC_RANGE, 0), (DPG_BIT_DEPTH, 1), (DPG_VRES, res), (DPG_HRES, res)])?;

    plan.push(Step::Begin(5))?;
    plan.update(reg(OptcDataSourceSelect, t)?, &[(OPTC_SEG0_SRC_SEL, o as u32)])?;
    plan.update(reg(VtgControl, t)?, &[(VTG0_ENABLE, 1)])?;
    plan.update(reg(OtgControl, t)?, &[(OTG_DISABLE_POINT_CNTL, 3), (OTG_MASTER_EN, 1)])?;
    plan.wait(reg(OtgControl, t)?, OTG_CURRENT_MASTER_EN_STATE, 1, 50_000)?;
    plan.push(Step::Frames { otg: t, frames: 2, timeout_us: 200_000 })?;

    // The front end on the OTG and the stream's attributes: RGB, 8 bits a colour, sRGB, the MSA (no table 4 for DP).
    plan.push(Step::Begin(6))?;
    plan.update(reg(DigFeCntl, d)?, &[(DIG_SOURCE_SELECT, t as u32)])?;
    plan.update(reg(DpPixelFormat, d)?, &[(DP_PIXEL_ENCODING, 0), (DP_COMPONENT_DEPTH, 1)])?;
    plan.update(reg(DpMsaColorimetry, d)?, &[(DP_MSA_MISC0, 1 << 5)])?;
    plan.update(reg(DpMsaMisc, d)?, &[(DP_MSA_MISC1, 0)])?;
    let [m1, m2, m3, m4] = msa(timing);
    plan.update(reg(DpMsaTimingParam1, d)?, &[(WHOLE, m1)])?;
    plan.update(reg(DpMsaTimingParam2, d)?, &[(WHOLE, m2)])?;
    plan.update(reg(DpMsaTimingParam3, d)?, &[(WHOLE, m3)])?;
    plan.update(reg(DpMsaTimingParam4, d)?, &[(WHOLE, m4)])?;
    plan.update(reg(DpSecFraming4, d)?, &[(DP_SST_SDP_SPLITTING, 0)])?;

    // The back end in DP mode from that front end (dcn10_link_encoder_setup, connect_dig_be_to_fe), its lanes and the
    // scrambler (enc1_configure_encoder).
    plan.push(Step::Begin(7))?;
    plan.update(reg(DigBeCntl, p)?, &[(DIG_MODE, ENCODER_MODE_DP as u32), (DIG_FE_SOURCE_SELECT, 1 << d)])?;
    plan.update(reg(DpConfig, p)?, &[(DP_UDI_LANES, link.lanes as u32 - 1)])?;
    plan.update(reg(DpDphyScramCntl, p)?, &[(DPHY_SCRAMBLER_ADVANCE, 1)])?;

    // The PHY taken from the platform, then enabled at the link's symbol clock (dcn21_link_encoder_enable_dp_output).
    plan.push(Step::Begin(8))?;
    take_phy(&mut plan, p)?;
    plan.push(Step::Call(Table::DigTransmitter { phy: p, action: dcn::TRANSMITTER_ENABLE, mode: ENCODER_MODE_DP, lanes: link.lanes,
        symclk_10khz: link.symclk_10khz(), hpd_sel: output.hpd + 1, dig_fe_sel: 1 << d, connector_id: output.connector_id }))?;

    // After training: video idle, then the unblank.
    let after = unblank_plan(d, p, timing, &link)?;
    Ok(DpPlan { before: plan, after })
}

/// The DP output off (`enc1_stream_encoder_dp_blank`, `dcn21_link_encoder_disable_output`): the stream stopped at the next
/// vertical blank and the steering FIFO held; table 76's DISABLE; the training pattern, training's end and the panel mode
/// reset (`link_encoder_disable`); the PHY given back to the platform.
pub fn off_plan(output: Output, dig_fe: u8) -> Result<Plan, PlanError> {
    use R::*;
    let (d, p) = (dig_fe, output.phy);
    let mut plan = Plan::default();
    plan.update(reg(DpVidStreamCntl, d)?, &[(DP_VID_STREAM_DIS_DEFER, 2)])?;
    plan.update(reg(DpVidStreamCntl, d)?, &[(DP_VID_STREAM_ENABLE, 0)])?;
    plan.wait(reg(DpVidStreamCntl, d)?, DP_VID_STREAM_STATUS, 0, 102_000)?;
    plan.update(reg(DpSteerFifo, d)?, &[(DP_STEER_FIFO_RESET, 1)])?;
    plan.push(Step::Call(Table::DigTransmitter { phy: p, action: dcn::TRANSMITTER_DISABLE, mode: ENCODER_MODE_DP, lanes: 0, symclk_10khz: 0,
        hpd_sel: output.hpd + 1, dig_fe_sel: 0, connector_id: output.connector_id }))?;
    plan.update(reg(DpDphyTrainingPatternSel, p)?, &[(DPHY_TRAINING_PATTERN_SEL, 0)])?;
    plan.update(reg(DpLinkCntl, p)?, &[(DP_LINK_TRAINING_COMPLETE, 0)])?;
    plan.update(reg(DpDphyInternalCtrl, p)?, &[(WHOLE, 0)])?;
    give_phy(&mut plan, p)?;
    Ok(plan)
}

/// Table 76's drive for every lane (`SETUP_VSEMPH`): `dplaneset` in the mode byte, the lane count, the link's symbol clock.
pub fn drive_call(output: &Output, link: &Link, d: Drive) -> Table {
    Table::DigTransmitter { phy: output.phy, action: TRANSMITTER_SETUP_VSEMPH, mode: d.plane_set(), lanes: link.lanes, symclk_10khz: link.symclk_10khz(),
        hpd_sel: output.hpd + 1, dig_fe_sel: 0, connector_id: output.connector_id }
}

/// The source's training pattern on back end `phy` (`dcn10_link_encoder_set_dp_phy_pattern_training_pattern`).
pub fn pattern_plan(phy: u8, p: Pattern) -> Result<Plan, PlanError> {
    use R::*;
    let mut plan = Plan::default();
    plan.update(reg(DpDphyTrainingPatternSel, phy)?, &[(DPHY_TRAINING_PATTERN_SEL, p.select())])?;
    plan.update(reg(DpLinkCntl, phy)?, &[(DP_LINK_TRAINING_COMPLETE, 0)])?;
    plan.update(reg(DpDphyCntl, phy)?, &[(DPHY_BYPASS, 0)])?;
    plan.update(reg(DpDphyPrbsCntl, phy)?, &[(DPHY_PRBS_EN, 0)])?;
    Ok(plan)
}

/// The source back to video after training (`set_dp_phy_pattern_passthrough_mode`): the panel mode's control cleared, the
/// framing and the scrambler's BS count as Display Core restores them, training complete, no bypass, no PRBS.
pub fn passthrough_plan(phy: u8) -> Result<Plan, PlanError> {
    use R::*;
    let p = phy;
    let mut plan = Plan::default();
    plan.update(reg(DpDphyInternalCtrl, p)?, &[(WHOLE, 0)])?;
    plan.update(reg(DpLinkFramingCntl, p)?, &[(DP_IDLE_BS_INTERVAL, 0x2000), (DP_VBID_DISABLE, 0), (DP_VID_ENHANCED_FRAME_MODE, 1)])?;
    plan.update(reg(DpDphyScramCntl, p)?, &[(DPHY_SCRAMBLER_BS_COUNT, 0x1FF)])?;
    plan.update(reg(DpLinkCntl, p)?, &[(DP_LINK_TRAINING_COMPLETE, 1)])?;
    plan.update(reg(DpDphyCntl, p)?, &[(DPHY_BYPASS, 0)])?;
    plan.update(reg(DpDphyPrbsCntl, p)?, &[(DPHY_PRBS_EN, 0)])?;
    Ok(plan)
}

/// After training at `link`: the source in video (`passthrough_plan`), then the stream unblanked through front end
/// `dig_fe` (`enc2_stream_encoder_dp_unblank`): M/N for the pixel clock over the link's symbol clock, the stream stopped
/// and seen stopped, the front end's FIFO started, the steering FIFO reset, the stream on.
pub fn unblank_plan(dig_fe: u8, phy: u8, timing: &Timing, link: &Link) -> Result<Plan, PlanError> {
    use R::*;
    let d = dig_fe;
    let mut after = passthrough_plan(phy)?;
    after.update(reg(DpVidTiming, d)?, &[(DP_VID_M_N_GEN_EN, 0)])?;
    after.update(reg(DpVidN, d)?, &[(DP_VID_N_M, VID_N)])?;
    after.update(reg(DpVidM, d)?, &[(DP_VID_N_M, vid_m(timing.pixel_khz, link))])?;
    after.update(reg(DpVidTiming, d)?, &[(DP_VID_M_N_GEN_EN, 1), (DP_VID_N_MUL, 0)])?;
    after.update(reg(DpVidStreamCntl, d)?, &[(DP_VID_STREAM_ENABLE, 0)])?;
    after.wait(reg(DpVidStreamCntl, d)?, DP_VID_STREAM_STATUS, 0, 50_000)?;
    after.update(reg(DigFeCntl, d)?, &[(DIG_START, 1)])?;
    after.push(Step::Hold { us: 1 })?;
    after.update(reg(DigFeCntl, d)?, &[(DIG_START, 0)])?;
    after.update(reg(DpSteerFifo, d)?, &[(DP_STEER_FIFO_RESET, 1)])?;
    after.push(Step::Hold { us: 10 })?;
    after.update(reg(DpSteerFifo, d)?, &[(DP_STEER_FIFO_RESET, 0)])?;
    after.push(Step::Hold { us: 100 })?;
    after.update(reg(DpVidStreamCntl, d)?, &[(DP_VID_STREAM_ENABLE, 1)])?;
    Ok(after)
}

/// The stream stopped at the next vertical blank and seen stopped, the steering FIFO held (`enc1_stream_encoder_dp_blank`):
/// before a link is trained again or the PHY turned off.
pub fn blank_plan(dig_fe: u8) -> Result<Plan, PlanError> {
    use R::*;
    let d = dig_fe;
    let mut plan = Plan::default();
    plan.update(reg(DpVidStreamCntl, d)?, &[(DP_VID_STREAM_DIS_DEFER, 2)])?;
    plan.update(reg(DpVidStreamCntl, d)?, &[(DP_VID_STREAM_ENABLE, 0)])?;
    plan.wait(reg(DpVidStreamCntl, d)?, DP_VID_STREAM_STATUS, 0, 102_000)?;
    plan.update(reg(DpSteerFifo, d)?, &[(DP_STEER_FIFO_RESET, 1)])?;
    Ok(plan)
}

/// The stream on again after a link trained again (the end of `enc2_stream_encoder_dp_unblank`): the steering FIFO out of
/// reset, then the stream enabled.
pub fn restream(plan: &mut Plan, dig_fe: u8) -> Result<(), PlanError> {
    use R::*;
    plan.update(reg(DpSteerFifo, dig_fe)?, &[(DP_STEER_FIFO_RESET, 0)])?;
    plan.push(Step::Hold { us: 100 })?;
    plan.update(reg(DpVidStreamCntl, dig_fe)?, &[(DP_VID_STREAM_ENABLE, 1)])
}

/// The fastest symbol rate display drives with no word to the SMU: HBR (270 MHz). A faster link needs the SMU told the PHY
/// clock first (`VBIOSSMC_MSG_SetPhyclkVoltageByFreq`), which is asked of KRN and not sent (213-DRV-0127).
pub const RATE_WITHOUT_SMU: u8 = 0x0A;

/// Whether `link` carries `pixel_khz` at `BITS_PER_PIXEL`.
pub fn carries(link: &Link, pixel_khz: u32) -> bool { link.capacity_kbps() >= pixel_khz as u64 * BITS_PER_PIXEL as u64 }

/// The link training starts at (Display Core's verification of the link's capabilities, `dp_verify_link_cap`): the
/// fastest rate and most lanes the sink, the board, the alternate mode and `RATE_WITHOUT_SMU` allow. None out of the mode
/// or with no common rate.
pub fn first_link(caps: &Caps, alt: &AltMode) -> Option<Link> {
    let lanes = [4u8, 2, 1].into_iter().find(|&n| n <= caps.max_lanes.min(MAX_LANES).min(alt.lanes()))?;
    let rate = RATES.iter().copied().rev().find(|&r| r <= caps.max_rate.min(BOARD_MAX_RATE).min(RATE_WITHOUT_SMU))?;
    Some(Link { rate, lanes })
}

/// How a training at one link failed, for the fallback: clock recovery, or equalization (also when it lost clock recovery).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail { ClockRecovery, Equalization }
impl<E> TrainError<E> {
    /// The kind of failure the fallback follows; None for a transfer or a source write that failed (no fallback then).
    pub fn fail(&self) -> Option<Fail> {
        match self { TrainError::Io(_) => None, TrainError::ClockRecovery { .. } => Some(Fail::ClockRecovery), _ => Some(Fail::Equalization) }
    }
}

/// The next link after a failed training at `cur`, `max` the first (`decide_fallback_link_setting`): after clock recovery
/// failed, the next slower rate, else at the slowest the first rate on half the lanes; after equalization failed, half the
/// lanes, else on one lane the next slower rate on the first lanes. None when neither is left.
pub fn fallback(cur: Link, max: Link, why: Fail) -> Option<Link> {
    let slower = RATES.iter().copied().rev().find(|&r| r < cur.rate);
    let fewer = (cur.lanes > 1).then_some(cur.lanes / 2);
    match why {
        Fail::ClockRecovery => match (slower, fewer) {
            (Some(rate), _) => Some(Link { rate, ..cur }),
            (None, Some(lanes)) => Some(Link { rate: max.rate, lanes }),
            _ => None,
        },
        Fail::Equalization => match (fewer, slower) {
            (Some(lanes), _) => Some(Link { lanes, ..cur }),
            (None, Some(rate)) => Some(Link { rate, lanes: max.lanes }),
            _ => None,
        },
    }
}

/// At most this many links tried in one training: the first, then each fallback while it carries the mode.
pub const MAX_LINKS: usize = 8;

/// Why display's mode for a USB-C sink is not its EDID's preferred timing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeFrom { Edid, NotRead, NoPreferred, Bad, Surface { bytes: usize }, NoLink }

/// The mode for a USB-C sink (213-DRV-0127): its EDID's preferred timing when an OTG takes it, its surface fits a screen
/// and the first link carries it; else CTA 1080p60 when that fits the link. None when no mode does.
pub fn mode_for(edid: Option<&crate::edid::Edid>, link: Option<Link>) -> Option<(Timing, ModeFrom)> {
    let fits = |t: &Timing| { let s = crate::picture::Size::for_mode(t.h_active as usize, t.v_active as usize); s.bytes() <= crate::light::SURFACE_BYTES && s.width <= crate::picture::MAX_WIDTH };
    let link = link?;
    let why = match edid.map(|e| e.preferred()) {
        None => ModeFrom::NotRead,
        Some(None) => ModeFrom::NoPreferred,
        Some(Some(p)) if p.interlaced || p.otg().is_err() => ModeFrom::Bad,
        Some(Some(p)) if !fits(&p) => { let s = crate::picture::Size::for_mode(p.h_active as usize, p.v_active as usize); ModeFrom::Surface { bytes: s.bytes() } }
        Some(Some(p)) if !carries(&link, p.pixel_khz) => ModeFrom::NoLink,
        Some(Some(p)) => return Some((p, ModeFrom::Edid)),
    };
    let t = crate::timing::CEA_1080P60;
    carries(&link, t.pixel_khz).then_some((t, why))
}
