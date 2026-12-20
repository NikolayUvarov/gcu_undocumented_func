//! sunxi_display (100004-DRV-0122) against a model of the H616's display blocks written from the sources the issue
//! names (Linux's sun4i DRM and DesignWare HDMI drivers, Jernej Skrabec's DE33 and H616 work, U-Boot's dw_hdmi): a DDC
//! master that reads a monitor's EDID a byte at a time, a PHY behind the controller's I2C whose PLL locks only when it
//! was reset, then set to the H616's 148.5 MHz values and powered out of its low-power state (SVSRET), and the DE, TCON
//! and glue as plain registers whose
//! writes are logged in order. Also init's CCU and syscon writes (the request to KRN) applied to a model CCU, the mode
//! chosen for several monitors, and the Zero 3's tree. The model says what the sources say, not what the board does
//! (MC-12.1, MC-12.2): the board's run is phase 2.
#![allow(dead_code)]
#[path = "../sunxi_display/src/ccu.rs"]
mod ccu;
#[path = "../sunxi_display/src/de33.rs"]
mod de33;
#[path = "../display/src/edid.rs"]
mod edid;
#[path = "../sunxi_display/src/hdmi.rs"]
mod hdmi;
#[path = "../sunxi_display/src/mode.rs"]
mod mode;
#[path = "../sunxi_display/src/pipeline.rs"]
mod pipeline;
#[path = "../sunxi_display/src/soc.rs"]
mod soc;
#[path = "../sunxi_display/src/tcon.rs"]
mod tcon;
#[path = "../display/src/timing.rs"]
mod timing;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../common/nodes.rs"]
mod nodes;

use hdmi::Fault;
use pipeline::Scanout;
use soc::{Block, Soc};
use std::collections::HashMap;
use timing::{Timing, CEA_1080P60};

// The registers as the sources give them, apart from the driver's constants so that a wrong one shows.
mod hw {
    // DesignWare HDMI TX (byte offsets).
    pub const DESIGN_ID: usize = 0x0000;
    pub const REVISION_ID: usize = 0x0001;
    pub const IH_I2CM_STAT0: usize = 0x0105;
    pub const IH_I2CMPHY_STAT0: usize = 0x0108;
    pub const IH_MUTE: usize = 0x01FF;
    pub const TX_INVID0: usize = 0x0200;
    pub const TX_INSTUFFING: usize = 0x0201;
    pub const VP_PR_CD: usize = 0x0801;
    pub const VP_STUFF: usize = 0x0802;
    pub const VP_REMAP: usize = 0x0803;
    pub const VP_CONF: usize = 0x0804;
    pub const FC_INVIDCONF: usize = 0x1000;
    pub const FC_INHACTV0: usize = 0x1001;
    pub const FC_INHACTV1: usize = 0x1002;
    pub const FC_INHBLANK0: usize = 0x1003;
    pub const FC_INHBLANK1: usize = 0x1004;
    pub const FC_INVACTV0: usize = 0x1005;
    pub const FC_INVACTV1: usize = 0x1006;
    pub const FC_INVBLANK: usize = 0x1007;
    pub const FC_HSYNCINDELAY0: usize = 0x1008;
    pub const FC_HSYNCINWIDTH0: usize = 0x100A;
    pub const FC_VSYNCINDELAY: usize = 0x100C;
    pub const FC_VSYNCINWIDTH: usize = 0x100D;
    pub const FC_CTRLDUR: usize = 0x1011;
    pub const PHY_CONF0: usize = 0x3000;
    pub const PHY_STAT0: usize = 0x3004;
    pub const PHY_I2CM_SLAVE: usize = 0x3020;
    pub const PHY_I2CM_ADDRESS: usize = 0x3021;
    pub const PHY_I2CM_DATAO_1: usize = 0x3022;
    pub const PHY_I2CM_DATAO_0: usize = 0x3023;
    pub const PHY_I2CM_OPERATION: usize = 0x3026;
    pub const MC_CLKDIS: usize = 0x4001;
    pub const MC_SWRSTZ: usize = 0x4002;
    pub const MC_FLOWCTRL: usize = 0x4004;
    pub const MC_PHYRSTZ: usize = 0x4005;
    pub const I2CM_SLAVE: usize = 0x7E00;
    pub const I2CM_ADDRESS: usize = 0x7E01;
    pub const I2CM_DATAI: usize = 0x7E03;
    pub const I2CM_OPERATION: usize = 0x7E04;
    pub const I2CM_DIV: usize = 0x7E07;
    pub const I2CM_SEGPTR: usize = 0x7E0A;
    pub const I2CM_SS_SCL_HCNT_0: usize = 0x7E0C;
    pub const I2CM_SS_SCL_LCNT_0: usize = 0x7E0E;
    pub const TXPWRON: u8 = 0x08;
    pub const PDDQ: u8 = 0x10;
    pub const SVSRET: u8 = 0x20; // the HDMI 2.0 TX PHY out of its low-power state (Linux's `has_svsret`)
    // The HDMI 2.0 TX PHY's registers and the H616's values at 148.5 MHz, 8 bits a colour (Jernej Skrabec's tables),
    // with Linux's fixed ones (PLLPHBYCTRL 0, MSM_CTRL's feedback clock, the clock termination override).
    pub const PHY_148: [(u8, u16); 9] = [(0x06, 0x0051), (0x15, 0x0003), (0x10, 0x0019), (0x13, 0x0000), (0x17, 0x0006),
                                         (0x19, 0x0004), (0x09, 0x8019), (0x0E, 0x0290), (0x05, 0x8000)];
    // And to 297 MHz, Linux v6.12's sun50i_h6 rows (100004-DRV-0148).
    pub const PHY_297: [(u8, u16); 9] = [(0x06, 0x0040), (0x15, 0x0003), (0x10, 0x0019), (0x13, 0x0000), (0x17, 0x0006),
                                         (0x19, 0x0005), (0x09, 0x8039), (0x0E, 0x01AB), (0x05, 0x8000)];
    // DE33 (offsets from 0x01000000).
    pub const DE_CLK_RESET: usize = 0x8000;
    pub const DE_CLK_MOD: usize = 0x8004;
    pub const DE_CLK_BUS: usize = 0x8008;
    pub const DE_PORT02CHN: usize = 0x8028;
    pub const TOP_CTL: usize = 0x8100;
    pub const TOP_SIZE: usize = 0x8108;
    pub const BLD: usize = 0x28_1000;
    pub const UI0: usize = 0x1C_1000; // planes 0x100000 + 0x1000 + channel 6 x 0x20000
    pub const UI0_SCALER: usize = 0x1C_4000; // planes 0x100000 + 0x4000 + channel 6 x 0x20000: its VSU_CTRL
    // TCON TOP and TCON TV.
    pub const TOP_PORT_SEL: usize = 0x1C;
    pub const TOP_GATE_SRC: usize = 0x20;
    pub const TV_GCTL: usize = 0x00;
    pub const TV_PAD_SEL: u32 = 1 << 1;
    pub const TV0_IO_POL: usize = 0x88;
    pub const TV1_CTL: usize = 0x90;
    pub const TV_BASIC0: usize = 0x94;
    // The glue.
    pub const GLUE_REXT: usize = 0x04;
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event { W32(Block, usize, u32), W8(usize, u8), Phy(u8, u16), Ddc(u16) }

// The monitor at the end of the cable.
#[derive(Clone)]
struct Monitor { edid: Vec<u8>, nak_from: Option<usize> }

struct Model {
    words: HashMap<(Block, usize), u32>,
    bytes: Vec<u8>,
    phy: HashMap<u8, u16>,
    log: Vec<Event>,
    now: u64,
    monitor: Option<Monitor>,
    ddc_stuck: bool,
    phy_deaf: bool,
    /// The PHY's PLL locks this long after it is powered set right; None: never.
    lock_after_us: Option<u64>,
    powered_at: Option<u64>,
}

impl Model {
    fn new(monitor: Option<Monitor>) -> Model {
        let mut bytes = vec![0u8; 0x1_0000];
        bytes[hw::DESIGN_ID] = 0x21;
        bytes[hw::REVISION_ID] = 0x2A;
        bytes[0x0006] = 0xF3;
        bytes[hw::PHY_CONF0] = hw::PDDQ; // the PHY comes up powered down
        // UI channel 0's scaler left on, as earlier software may leave it.
        let words = HashMap::from([((Block::De, hw::UI0_SCALER), 0x11)]);
        Model { words, bytes, phy: HashMap::new(), log: Vec::new(), now: 0, monitor, ddc_stuck: false,
                phy_deaf: false, lock_after_us: Some(1_200), powered_at: None }
    }
    fn word(&self, block: Block, offset: usize) -> u32 { *self.words.get(&(block, offset)).unwrap_or(&0) }
    fn byte(&self, offset: usize) -> u8 { self.bytes[offset] }
    // The PHY locks when powered out of its low-power state, set to the H616's 148.5 MHz (or 297 MHz) values since its
    // last reset, after lock_after_us.
    fn locked(&self) -> bool {
        let set = [&hw::PHY_148, &hw::PHY_297].iter().any(|row| row.iter().all(|(r, v)| self.phy.get(r) == Some(v)));
        match (self.powered_at, self.lock_after_us) { (Some(at), Some(after)) => set && self.now >= at + after, _ => false }
    }
    // The index of the first logged event that matches.
    fn first(&self, test: impl Fn(&Event) -> bool) -> usize { self.log.iter().position(|e| test(e)).expect("an event that never happened") }
    fn last(&self, test: impl Fn(&Event) -> bool) -> usize { self.log.iter().rposition(|e| test(e)).expect("an event that never happened") }
    fn wrote8(&self, offset: usize) -> bool { self.log.iter().any(|e| matches!(e, Event::W8(o, _) if *o == offset)) }
}

impl Soc for Model {
    fn read32(&mut self, block: Block, offset: usize) -> u32 { self.word(block, offset) }
    fn write32(&mut self, block: Block, offset: usize, value: u32) {
        assert!(offset + 4 <= block.window().1, "{:?} +{:#x} lies past the window the driver asks for", block, offset);
        self.log.push(Event::W32(block, offset, value));
        self.words.insert((block, offset), value);
    }
    fn read8(&mut self, offset: usize) -> u8 {
        self.now += 1;
        match offset {
            hw::PHY_STAT0 => (self.monitor.is_some() as u8) << 1 | self.locked() as u8,
            _ => self.bytes[offset],
        }
    }
    fn write8(&mut self, offset: usize, value: u8) {
        self.log.push(Event::W8(offset, value));
        match offset {
            // Status bits are cleared by writing them.
            hw::IH_I2CM_STAT0 | hw::IH_I2CMPHY_STAT0 => self.bytes[offset] &= !value,
            // On the Zero 3 the DDC master's transfer never ends until TCON TV 0 selects the HDMI pad (the board's run
            // of 2026-12-02: timed out without it; ended in 829 us with it, 100004-DRV-0122).
            hw::I2CM_OPERATION if !self.ddc_stuck && self.word(Block::TconTv, hw::TV_GCTL) & hw::TV_PAD_SEL != 0 => {
                let at = self.bytes[hw::I2CM_SEGPTR] as usize * 256 + self.bytes[hw::I2CM_ADDRESS] as usize;
                let answer = self.monitor.as_ref().filter(|m| self.bytes[hw::I2CM_SLAVE] == 0x50 && value == 1 && m.nak_from.map_or(true, |n| at < n))
                    .map(|m| *m.edid.get(at).unwrap_or(&0xFF));
                self.log.push(Event::Ddc(at as u16));
                match answer { Some(byte) => { self.bytes[hw::I2CM_DATAI] = byte; self.bytes[hw::IH_I2CM_STAT0] |= 0x2; } None => self.bytes[hw::IH_I2CM_STAT0] |= 0x1 }
            }
            hw::PHY_I2CM_OPERATION if value == 0x10 => {
                if self.bytes[hw::PHY_I2CM_SLAVE] == 0x69 && !self.phy_deaf {
                    let data = (self.bytes[hw::PHY_I2CM_DATAO_1] as u16) << 8 | self.bytes[hw::PHY_I2CM_DATAO_0] as u16;
                    let register = self.bytes[hw::PHY_I2CM_ADDRESS];
                    self.phy.insert(register, data);
                    self.log.push(Event::Phy(register, data));
                    self.bytes[hw::IH_I2CMPHY_STAT0] |= 0x2;
                } else {
                    self.bytes[hw::IH_I2CMPHY_STAT0] |= 0x1;
                }
            }
            // The HDMI 2.0 TX PHY's reset is active high: it forgets its settings.
            hw::MC_PHYRSTZ => { if value & 1 != 0 { self.phy.clear(); } self.bytes[offset] = value; }
            hw::PHY_CONF0 => {
                self.bytes[offset] = value;
                let on = value & hw::TXPWRON != 0 && value & hw::PDDQ == 0 && value & hw::SVSRET != 0;
                if on && self.powered_at.is_none() { self.powered_at = Some(self.now); }
                if !on { self.powered_at = None; }
            }
            _ => self.bytes[offset] = value,
        }
    }
    fn now_us(&mut self) -> u64 { self.now += 1; self.now }
    fn delay_us(&mut self, us: u32) { self.now += us as u64; }
}

// --- EDIDs ---

const CEA_1080P50: Timing = Timing { pixel_khz: 148_500, h_active: 1920, h_front: 528, h_sync: 44, h_back: 148,
    v_active: 1080, v_front: 4, v_sync: 5, v_back: 36, h_sync_positive: true, v_sync_positive: true, interlaced: false };
const UHD_60: Timing = Timing { pixel_khz: 594_000, h_active: 3840, h_front: 176, h_sync: 88, h_back: 296,
    v_active: 2160, v_front: 8, v_sync: 10, v_back: 72, h_sync_positive: true, v_sync_positive: true, interlaced: false };
// VESA DMT 1280x1024 at 60 Hz: 108 MHz.
const SXGA_60: Timing = Timing { pixel_khz: 108_000, h_active: 1280, h_front: 48, h_sync: 112, h_back: 248,
    v_active: 1024, v_front: 1, v_sync: 3, v_back: 38, h_sync_positive: true, v_sync_positive: true, interlaced: false };
// CVT-RB's 2560x1440 at 59.951 Hz, 241.5 MHz: the Lenovo P24h-10's preferred timing (100004-DRV-0148).
const QHD_60: Timing = Timing { pixel_khz: 241_500, h_active: 2560, h_front: 48, h_sync: 32, h_back: 80,
    v_active: 1440, v_front: 3, v_sync: 5, v_back: 33, h_sync_positive: true, v_sync_positive: false, interlaced: false };
// CVT's 1920x1080 at 59.94 Hz, 148.352 MHz (the NTSC rate).
const FHD_5994: Timing = Timing { pixel_khz: 148_350, ..CEA_1080P60 };

fn dtd(t: &Timing) -> [u8; 18] {
    let mut d = [0u8; 18];
    d[0..2].copy_from_slice(&((t.pixel_khz / 10) as u16).to_le_bytes());
    let (hb, vb) = (t.h_blank() as u16, t.v_blank() as u16);
    d[2] = t.h_active as u8; d[3] = hb as u8; d[4] = ((t.h_active >> 8) as u8) << 4 | (hb >> 8) as u8;
    d[5] = t.v_active as u8; d[6] = vb as u8; d[7] = ((t.v_active >> 8) as u8) << 4 | (vb >> 8) as u8;
    d[8] = t.h_front as u8; d[9] = t.h_sync as u8;
    d[10] = ((t.v_front & 0xF) as u8) << 4 | (t.v_sync & 0xF) as u8;
    d[11] = ((t.h_front >> 8) as u8) << 6 | ((t.h_sync >> 8) as u8) << 4 | ((t.v_front >> 4) as u8) << 2 | (t.v_sync >> 4) as u8;
    d[17] = 0x18 | (t.v_sync_positive as u8) << 2 | (t.h_sync_positive as u8) << 1;
    d
}

fn seal(block: &mut [u8]) { let sum = block[..127].iter().fold(0u8, |s, b| s.wrapping_add(*b)); block[127] = 0u8.wrapping_sub(sum); }

// A monitor named `name` whose detailed timings are `timings` (the first preferred) and, with `vics`, a CTA extension
// listing them.
fn edid(name: &[u8], timings: &[Timing], vics: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; if vics.is_empty() { 128 } else { 256 }];
    b[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
    let id: u16 = ((b'M' - b'A' + 1) as u16) << 10 | ((b'N' - b'A' + 1) as u16) << 5 | (b'D' - b'A' + 1) as u16;
    b[8..10].copy_from_slice(&id.to_be_bytes());
    b[10..12].copy_from_slice(&0x1234u16.to_le_bytes());
    b[17] = 34; b[18] = 1; b[19] = 3; b[20] = 0x80;
    let mut slot = 54;
    for t in timings.iter().take(3) { b[slot..slot + 18].copy_from_slice(&dtd(t)); slot += 18; }
    let mut name_d = [0u8; 18];
    name_d[3] = 0xFC;
    name_d[5..5 + name.len()].copy_from_slice(name);
    b[slot..slot + 18].copy_from_slice(&name_d);
    if !vics.is_empty() {
        b[126] = 1;
        let e = &mut b[128..];
        e[0] = 0x02; e[1] = 3;
        e[4] = 0x40 | vics.len() as u8;
        e[5..5 + vics.len()].copy_from_slice(vics);
        e[2] = (5 + vics.len()) as u8;
        seal(e);
    }
    seal(&mut b[..128]);
    b
}

fn fhd_monitor() -> Monitor { Monitor { edid: edid(b"FHD\n", &[CEA_1080P60], &[16, 4, 31]), nak_from: None } }

const SCANOUT: Scanout = Scanout { address: 0x7E00_0000, pitch: 7680 };
const FHD_LIMITS: mode::Limits = mode::Limits { clock_khz: 148_500, screen: Some((1920, 1080)), region_bytes: 8 << 20 };

// The model after start and light at 1080p60.
fn lit() -> (Model, pipeline::Lit) {
    let mut m = Model::new(Some(fhd_monitor()));
    pipeline::start(&mut m).expect("the controller found");
    let lit = pipeline::light(&mut m, &CEA_1080P60, 148_500, SCANOUT).expect("lit");
    (m, lit)
}

// --- start ---

#[test]
fn an_unclocked_controller_is_refused_before_any_write() {
    let mut m = Model::new(None);
    m.bytes[hw::DESIGN_ID] = 0;
    m.bytes[hw::REVISION_ID] = 0;
    assert_eq!(pipeline::start(&mut m), Err(Fault::Unclocked));
    assert!(m.log.is_empty(), "nothing written to a block whose clock is shut: {:?}", m.log);
}

#[test]
fn start_reads_the_identity_sets_the_glue_and_the_ddc_master() {
    let mut m = Model::new(None);
    let id = pipeline::start(&mut m).unwrap();
    assert_eq!((id.design, id.revision, id.phy), (0x21, 0x2A, 0xF3), "v2.12a with the HDMI 2.0 TX PHY");
    assert_eq!(m.word(Block::Phy, hw::GLUE_REXT), 0x80C0_0000, "the resistor calibration on, the high half Linux's H6 value");
    assert_eq!(m.byte(hw::IH_MUTE), 0x03, "every interrupt muted: the driver polls");
    assert_eq!((m.byte(hw::I2CM_DIV), m.byte(hw::I2CM_SS_SCL_HCNT_0), m.byte(hw::I2CM_SS_SCL_LCNT_0)), (0, 0xD8, 0xFE), "standard mode, about 50 kHz from 24 MHz");
    assert_eq!(m.word(Block::TconTv, hw::TV_GCTL), hw::TV_PAD_SEL, "TCON TV 0 stopped with the HDMI pad selected, as Linux's TCON bind leaves it");
}

#[test]
fn hot_plug_follows_the_cable() {
    let mut m = Model::new(None);
    assert!(!hdmi::hpd(&mut m));
    m.monitor = Some(fhd_monitor());
    assert!(hdmi::hpd(&mut m));
}

// --- EDID over DDC ---

#[test]
fn the_edid_is_read_over_ddc_a_byte_at_a_time() {
    let monitor = fhd_monitor();
    let mut m = Model::new(Some(monitor.clone()));
    pipeline::start(&mut m).unwrap();
    let mut buf = [0u8; pipeline::EDID_BYTES];
    assert_eq!(pipeline::read_edid(&mut m, &mut buf), Ok(256));
    assert_eq!(&buf[..], &monitor.edid[..], "the base block and the CTA extension, byte for byte");
    let reads: Vec<u16> = m.log.iter().filter_map(|e| if let Event::Ddc(at) = e { Some(*at) } else { None }).collect();
    assert_eq!(reads, (0..256).collect::<Vec<u16>>(), "each byte once, in order, at slave 0x50 segment 0");
    let pad = m.first(|e| matches!(e, Event::W32(Block::TconTv, 0, v) if v & hw::TV_PAD_SEL != 0));
    assert!(pad < m.first(|e| matches!(e, Event::Ddc(_))), "the HDMI pad selected before the DDC is used");
    let e = pipeline::parse(&buf[..256]).unwrap();
    assert_eq!((e.name(), e.vic_count, e.preferred()), (&b"FHD"[..], 3, Some(CEA_1080P60)));
}

#[test]
fn a_base_block_alone_is_read_alone() {
    let monitor = Monitor { edid: edid(b"OLD\n", &[SXGA_60], &[]), nak_from: None };
    let mut m = Model::new(Some(monitor.clone()));
    pipeline::start(&mut m).unwrap();
    let mut buf = [0xAAu8; pipeline::EDID_BYTES];
    assert_eq!(pipeline::read_edid(&mut m, &mut buf), Ok(128));
    assert_eq!(&buf[..128], &monitor.edid[..]);
    assert_eq!(m.log.iter().filter(|e| matches!(e, Event::Ddc(_))).count(), 128, "no extension announced, none read");
}

#[test]
fn ddc_faults_name_the_byte_after_three_tries() {
    // No monitor answers: three tries of byte 0.
    let mut m = Model::new(None);
    pipeline::start(&mut m).unwrap();
    let mut buf = [0u8; pipeline::EDID_BYTES];
    assert_eq!(pipeline::read_edid(&mut m, &mut buf), Err(Fault::DdcNak(0)));
    assert_eq!(m.log.iter().filter(|e| matches!(e, Event::Ddc(0))).count(), 3);
    // A bus that never finishes a transfer.
    let mut m = Model::new(Some(fhd_monitor()));
    pipeline::start(&mut m).unwrap();
    m.ddc_stuck = true;
    let before = m.now;
    assert_eq!(pipeline::read_edid(&mut m, &mut buf), Err(Fault::DdcTimeout(0)));
    let spent = m.now - before;
    assert!(spent >= 3 * hdmi::I2C_US && spent <= 3 * (hdmi::I2C_US + 1_000), "three bounded waits: {} us", spent);
    // An extension that stops answering half-way: the base block is kept, the extension dropped.
    let mut m = Model::new(Some(Monitor { nak_from: Some(200), ..fhd_monitor() }));
    pipeline::start(&mut m).unwrap();
    assert_eq!(pipeline::read_edid(&mut m, &mut buf), Ok(128));
    assert!(buf[128..].iter().all(|&b| b == 0), "the broken extension is not handed to the parser");
    assert!(pipeline::parse(&buf[..128]).is_ok());
}

// --- the mode ---

fn choose(monitor: Option<&[u8]>, limits: &mode::Limits) -> Option<(Timing, mode::Why)> {
    let parsed = monitor.map(|b| edid::Edid::parse(b).expect("a valid EDID"));
    mode::choose(parsed.as_ref(), limits)
}

#[test]
fn modes_at_the_clock_init_made() {
    use mode::Why::*;
    // 1080p60 listed: chosen, even when the monitor prefers 4K.
    assert_eq!(choose(Some(&edid(b"FHD\n", &[CEA_1080P60], &[16])), &FHD_LIMITS), Some((CEA_1080P60, Cea1080p60)));
    assert_eq!(choose(Some(&edid(b"4K\n", &[UHD_60], &[97, 16])), &FHD_LIMITS), Some((CEA_1080P60, Cea1080p60)));
    // A 50 Hz television: its preferred 1080p50 at the same 148.5 MHz.
    assert_eq!(choose(Some(&edid(b"TV50\n", &[CEA_1080P50], &[31])), &FHD_LIMITS), Some((CEA_1080P50, Preferred)));
    // 59.94 Hz within the clock's slack.
    assert_eq!(choose(Some(&edid(b"NTSC\n", &[FHD_5994], &[])), &FHD_LIMITS), Some((FHD_5994, Preferred)));
    // A 1280x1024 monitor at 108 MHz: nothing at 148.5 MHz; at 108 MHz with no screen size fixed, its own mode.
    let sxga = edid(b"SXGA\n", &[SXGA_60], &[]);
    assert_eq!(choose(Some(&sxga), &FHD_LIMITS), None);
    assert_eq!(choose(Some(&sxga), &mode::Limits { clock_khz: 108_000, screen: None, region_bytes: 8 << 20 }), Some((SXGA_60, Preferred)));
    // The region too small for it.
    assert_eq!(choose(Some(&sxga), &mode::Limits { clock_khz: 108_000, screen: None, region_bytes: 1 << 20 }), None);
    // Only 1080p50 among others in a 1080p screen: the largest listed at the clock.
    assert_eq!(choose(Some(&edid(b"MIX\n", &[SXGA_60], &[4, 31])), &FHD_LIMITS), Some((CEA_1080P50, Listed)));
    // No EDID: 1080p60 assumed, unless the screen is another size or the clock another.
    assert_eq!(choose(None, &FHD_LIMITS), Some((CEA_1080P60, Assumed)));
    assert_eq!(choose(None, &mode::Limits { screen: Some((1280, 720)), ..FHD_LIMITS }), None);
    assert_eq!(choose(None, &mode::Limits { region_bytes: 8_294_399, ..FHD_LIMITS }), None, "a first screen larger than its region");
    assert_eq!(choose(None, &mode::Limits { clock_khz: 74_250, ..FHD_LIMITS }), None);
    // A 2560x1440 monitor (100004-DRV-0148): at 148.5 MHz in a 1080p screen its listed 1080p60; at the 241.5 MHz init
    // would make, in a 2560x1440 screen of 16 MiB, its own mode; in the 8 MiB region, nothing.
    let qhd = edid(b"P24h-10\n", &[QHD_60], &[16]);
    assert_eq!(choose(Some(&qhd), &FHD_LIMITS), Some((CEA_1080P60, Cea1080p60)));
    let qhd_limits = mode::Limits { clock_khz: 241_500, screen: Some((2560, 1440)), region_bytes: 16 << 20 };
    assert_eq!(choose(Some(&qhd), &qhd_limits), Some((QHD_60, Preferred)));
    assert_eq!(choose(Some(&qhd), &mode::Limits { region_bytes: 8 << 20, ..qhd_limits }), None);
    // Above the PHY's settings: nothing, whatever the monitor lists.
    assert_eq!(choose(Some(&edid(b"4K\n", &[UHD_60], &[])), &mode::Limits { clock_khz: 594_000, screen: None, region_bytes: 64 << 20 }), None);
}

// --- what init opens (the request to KRN) ---

#[test]
fn init_s_writes_make_148_5_mhz_and_open_every_block() {
    // A CCU and syscon at their reset values: everything 0 but SRAM C, mapped to the CPU (bit 24) among other bits.
    let mut regs: HashMap<(ccu::Node, usize), u32> = HashMap::new();
    regs.insert((ccu::Node::Syscon, ccu::SRAM_CTRL1), 0x0100_0010);
    let mut enabled_at = None;
    for (i, w) in ccu::OPEN.iter().enumerate() {
        assert_eq!(w.value & !w.mask, 0, "write {} sets bits outside its mask", i);
        let r = regs.entry((w.node, w.offset)).or_insert(0);
        if w.offset == ccu::PLL_VIDEO0 && w.node == ccu::Node::Ccu && w.value & ccu::PLL_ENABLE != 0 {
            assert_eq!(*r >> 8 & 0xFF, 98, "the PLL's factors are in before it is enabled");
            enabled_at = Some(i);
        }
        *r = (*r & !w.mask) | w.value;
    }
    assert_eq!(enabled_at.map(|i| i + 1), Some(ccu::WAIT_LOCK_AFTER), "init waits for the lock right after the enable");
    let ccu_reg = |offset| *regs.get(&(ccu::Node::Ccu, offset)).unwrap_or(&0);
    let video0 = ccu::pll_video_khz(ccu_reg(ccu::PLL_VIDEO0));
    assert_eq!(video0, (1_188_000, 297_000));
    assert_eq!(ccu::tcon_tv_khz(ccu_reg(ccu::TCON_TV0_CLK), video0), Some(148_500));
    assert_eq!(ccu::hdmi_khz(ccu_reg(ccu::HDMI_CLK), video0), Some(148_500));
    assert_eq!(ccu::PIXEL_KHZ, 148_500, "the clock= init passes is the one it made");
    // The DE from pll-periph0-2x (1.2 GHz) over 2: Linux's 600 MHz for the DE33 mixer.
    assert_eq!(ccu_reg(ccu::DE_CLK) >> 24 & 1, 1);
    assert_eq!(1_200_000 / ((ccu_reg(ccu::DE_CLK) & 0xF) + 1), 600_000);
    for (gate, what) in [(ccu::DE_CLK, "DE"), (ccu::TCON_TV0_CLK, "TCON TV 0"), (ccu::HDMI_CLK, "TMDS"), (ccu::HDMI_SLOW_CLK, "DDC"), (ccu::HDCP_CLK, "HDCP")] {
        assert_ne!(ccu_reg(gate) & 1 << 31, 0, "the {} clock's gate is open", what);
    }
    for (bgr, bits) in [(ccu::DE_BGR, 0x1_0001), (ccu::TCON_TOP_BGR, 0x1_0001), (ccu::TCON_TV_BGR, 0x1_0001), (ccu::HDMI_BGR, 0x3_0001), (ccu::HDCP_BGR, 0x1_0001)] {
        assert_eq!(ccu_reg(bgr) & bits, bits, "bus gate and reset of CCU +{:#x}", bgr);
    }
    // Each block's module clock before its bus gate and reset.
    let at = |offset| ccu::OPEN.iter().position(|w| w.node == ccu::Node::Ccu && w.offset == offset).unwrap();
    for (clock, bgr) in [(ccu::DE_CLK, ccu::DE_BGR), (ccu::TCON_TV0_CLK, ccu::TCON_TV_BGR), (ccu::HDMI_CLK, ccu::HDMI_BGR), (ccu::HDCP_CLK, ccu::HDCP_BGR)] {
        assert!(at(clock) < at(bgr), "CCU +{:#x} before +{:#x}", clock, bgr);
    }
    assert!(at(ccu::PLL_VIDEO0) < at(ccu::TCON_TV0_CLK) && at(ccu::PLL_VIDEO0) < at(ccu::HDMI_CLK), "the PLL before its children");
    assert_eq!(regs[&(ccu::Node::Syscon, ccu::SRAM_CTRL1)], 0x0000_0010, "SRAM C to the DE, the other bits kept");
    assert_eq!(ccu::OPEN[0].node, ccu::Node::Syscon, "SRAM C first, as Linux's DE bus claims it");
    // STOP asserts the DE's reset first, and the TCON's and the HDMI's.
    for w in ccu::STOP { let r = regs.get_mut(&(w.node, w.offset)).unwrap(); *r = (*r & !w.mask) | w.value; }
    let ccu_reg = |offset| *regs.get(&(ccu::Node::Ccu, offset)).unwrap_or(&0);
    assert_eq!((ccu_reg(ccu::DE_BGR) >> 16 & 1, ccu_reg(ccu::TCON_TV_BGR) >> 16 & 1, ccu_reg(ccu::HDMI_BGR) >> 16 & 3), (0, 0, 0));
    assert_eq!(ccu::STOP[0].offset, ccu::DE_BGR, "the block that reads memory stops first");
}

// --- light ---

#[test]
fn light_programs_the_de_the_tcons_and_the_hdmi_for_1080p60() {
    let (m, lit) = lit();
    assert!(lit.lock_us >= 1_200 && lit.lock_us <= hdmi::LOCK_US, "the lock waited for: {} us", lit.lock_us);
    // DE33: mixer 0 out of reset and clocked, UI channel 0 on port 0's slot 1.
    for reg in [hw::DE_CLK_RESET, hw::DE_CLK_MOD, hw::DE_CLK_BUS] { assert_eq!(m.word(Block::De, reg) & 1, 1, "DE clock block +{:#x}", reg); }
    assert_eq!(m.word(Block::De, hw::DE_PORT02CHN), 0xA980);
    assert_eq!((m.word(Block::De, hw::TOP_CTL), m.word(Block::De, hw::TOP_SIZE)), (1, 0x0437_077F));
    assert_eq!(m.word(Block::De, hw::BLD + 0x8C), 0x0437_077F, "the blender's output size");
    assert_eq!(m.word(Block::De, hw::BLD + 0x80), 1, "pipe 0 from slot 1");
    assert_eq!(m.word(Block::De, hw::BLD), 0x101, "pipe 0 on, its fill colour on");
    assert_eq!(m.word(Block::De, hw::BLD + 0x88), 0xFF00_0000, "black behind");
    assert_eq!((m.word(Block::De, hw::UI0), m.word(Block::De, hw::UI0 + 0x4)), (0xFF00_0403, 0x0437_077F), "XRGB8888 at the layer's full alpha, enabled");
    assert_eq!((m.word(Block::De, hw::UI0 + 0xC), m.word(Block::De, hw::UI0 + 0x10), m.word(Block::De, hw::UI0 + 0x80)), (7680, 0x7E00_0000, 0));
    assert_eq!(m.word(Block::De, hw::UI0_SCALER), 0, "the plane unscaled: its scaler off");
    // TCON TOP: mixer 0 to TCON TV 0, TCON TV 0 to the HDMI, its gate open.
    assert_eq!((m.word(Block::TconTop, hw::TOP_PORT_SEL), m.word(Block::TconTop, hw::TOP_GATE_SRC)), (2, 0x1010_0000));
    // TCON TV 0: CTA 1080p60 as Allwinner's channel 1 counts it.
    let basic: Vec<u32> = (0..6).map(|i| m.word(Block::TconTv, hw::TV_BASIC0 + 4 * i)).collect();
    assert_eq!(basic, [0x077F_0437, 0x077F_0437, 0x077F_0437, 0x0897_00BF, 0x08CA_0028, 0x002B_0004]);
    assert_eq!(m.word(Block::TconTv, hw::TV1_CTL), 1 << 31 | 30 << 4, "running, clock delay 30, fed by the DE");
    assert_eq!(m.word(Block::TconTv, hw::TV_GCTL), 1 << 31 | 1 << 1 | 1, "on, the HDMI pad, the outputs channel 1's");
    assert_eq!(m.word(Block::TconTv, hw::TV0_IO_POL), 0x0300_0000, "both syncs positive, in channel 0's register on the H616");
    // HDMI: the composer told 1080p60 in DVI, the PHY set, the path on.
    let fc = |o| m.byte(o);
    assert_eq!(fc(hw::FC_INVIDCONF), 0x70, "syncs high, DE high, DVI");
    assert_eq!((fc(hw::FC_INHACTV1), fc(hw::FC_INHACTV0), fc(hw::FC_INHBLANK1), fc(hw::FC_INHBLANK0)), (0x07, 0x80, 0x01, 0x18));
    assert_eq!((fc(hw::FC_INVACTV1), fc(hw::FC_INVACTV0), fc(hw::FC_INVBLANK)), (0x04, 0x38, 45));
    assert_eq!((fc(hw::FC_HSYNCINDELAY0), fc(hw::FC_HSYNCINWIDTH0), fc(hw::FC_VSYNCINDELAY), fc(hw::FC_VSYNCINWIDTH)), (88, 44, 4, 5));
    for (register, value) in hw::PHY_148 { assert_eq!(m.phy.get(&register), Some(&value), "PHY register {:#04x}", register); }
    assert_eq!(m.byte(hw::PHY_CONF0) & (hw::TXPWRON | hw::PDDQ | hw::SVSRET), hw::TXPWRON | hw::SVSRET, "the transmitter powered, out of its low-power state");
    assert_eq!((m.byte(hw::MC_CLKDIS), m.byte(hw::MC_FLOWCTRL)), (0x7C, 0), "pixel and TMDS clocks in, no colour conversion");
    assert_eq!((m.byte(hw::VP_PR_CD), m.byte(hw::VP_CONF) & 0x7F, m.byte(hw::VP_STUFF) & 0x27, m.byte(hw::VP_REMAP)), (0x40, 0x47, 0x27, 0), "the packetizer bypassed");
    assert_eq!((m.byte(hw::TX_INVID0), m.byte(hw::TX_INSTUFFING)), (0x01, 0x07), "RGB 8 bits a colour in");
    assert_eq!(m.byte(hw::MC_SWRSTZ), 0xFD, "the TMDS overflow cleared");
    let reset = m.last(|e| matches!(e, Event::W8(hw::MC_SWRSTZ, _)));
    assert_eq!(m.log[reset..].iter().filter(|e| matches!(e, Event::W8(hw::FC_INVIDCONF, 0x70))).count(), 1, "then one frame composer write, as Linux does past v1.30a");
}

#[test]
fn light_s_order_is_the_scan_out_first_then_the_tcon_then_the_hdmi() {
    let (m, _) = lit();
    let w32 = |b: Block, o: usize| move |e: &Event| matches!(e, Event::W32(bb, oo, _) if *bb == b && *oo == o);
    let any32 = |b: Block| move |e: &Event| matches!(e, Event::W32(bb, _, _) if *bb == b);
    let w8 = |o: usize| move |e: &Event| matches!(e, Event::W8(oo, _) if *oo == o);
    let de_clock = m.last(|e| matches!(e, Event::W32(Block::De, o, _) if *o < hw::TOP_CTL));
    let de_else = m.first(|e| matches!(e, Event::W32(Block::De, o, _) if *o >= hw::TOP_CTL));
    assert!(de_clock < de_else, "the mixer's clock, reset and planes before any of its registers");
    let plane_on = m.last(w32(Block::De, hw::BLD));
    let top = m.first(any32(Block::TconTop));
    assert!(m.last(any32(Block::De)) < top && plane_on < top, "the scan-out ready before the TCON is routed to it");
    let tv_enable = m.first(|e| matches!(e, Event::W32(Block::TconTv, 0, v) if v & 1 << 31 != 0));
    assert!(m.last(any32(Block::TconTop)) < tv_enable, "TCON TOP's routes before TCON TV 0 runs");
    assert!(m.last(|e| matches!(e, Event::W32(Block::TconTv, o, _) if (hw::TV_BASIC0..hw::TV_BASIC0 + 24).contains(o))) < tv_enable, "the timing before the start");
    let composer = m.first(w8(hw::FC_INVIDCONF));
    let phy_reset = m.last(|e| matches!(e, Event::W8(hw::MC_PHYRSTZ, 1)));
    let first_setting = m.first(|e| matches!(e, Event::Phy(..)));
    let last_setting = m.last(|e| matches!(e, Event::Phy(..)));
    let power_on = m.last(|e| matches!(e, Event::W8(hw::PHY_CONF0, v) if v & hw::TXPWRON != 0));
    let video = m.first(w8(hw::MC_CLKDIS));
    assert!(tv_enable < composer && composer < phy_reset, "the TCON running and the composer told before the PHY");
    assert!(m.first(|e| matches!(e, Event::W8(hw::MC_PHYRSTZ, 1))) < first_setting && phy_reset < last_setting, "each pass sets the PHY after its reset");
    assert!(last_setting < power_on && power_on < video, "the PHY set, powered and locked before the video path");
    assert_eq!(m.log.iter().filter(|e| matches!(e, Event::W8(hw::MC_PHYRSTZ, 1))).count(), 2, "the PHY set twice, as its documentation asks");
    let svsret = m.first(|e| matches!(e, Event::W8(hw::PHY_CONF0, v) if v & hw::SVSRET != 0));
    assert!(svsret < m.first(|e| matches!(e, Event::W8(hw::MC_PHYRSTZ, 1))), "out of the low-power state before the first reset, as Linux's hdmi_phy_configure");
}

#[test]
fn light_waits_for_the_phy_lock_and_stops_without_it() {
    // A slow lock: waited for.
    let mut m = Model::new(Some(fhd_monitor()));
    m.lock_after_us = Some(4_000);
    pipeline::start(&mut m).unwrap();
    let lit = pipeline::light(&mut m, &CEA_1080P60, 148_500, SCANOUT).expect("lit after a slow lock");
    assert!(lit.lock_us >= 4_000, "{} us", lit.lock_us);
    // Never: NoLock, the PHY powered down, the TCON stopped, the video path never opened.
    let mut m = Model::new(Some(fhd_monitor()));
    m.lock_after_us = None;
    pipeline::start(&mut m).unwrap();
    assert_eq!(pipeline::light(&mut m, &CEA_1080P60, 148_500, SCANOUT), Err(Fault::NoLock));
    assert_eq!(m.byte(hw::PHY_CONF0) & (hw::TXPWRON | hw::PDDQ), hw::PDDQ);
    assert_eq!(m.word(Block::TconTv, hw::TV_GCTL) & 1 << 31, 0);
    assert_eq!(m.word(Block::TconTv, hw::TV1_CTL) & 1 << 31, 0);
    assert!(!m.wrote8(hw::MC_CLKDIS), "no video path without a lock");
    assert!(m.now <= 2 * hdmi::LOCK_US + 10_000, "the wait is bounded: {} us", m.now);
    // A PHY that does not answer its I2C: the register named.
    let mut m = Model::new(Some(fhd_monitor()));
    m.phy_deaf = true;
    pipeline::start(&mut m).unwrap();
    assert_eq!(pipeline::light(&mut m, &CEA_1080P60, 148_500, SCANOUT), Err(Fault::PhyI2c(0x06)));
    // A clock the PHY has no setting for: nothing written.
    let mut m = Model::new(Some(fhd_monitor()));
    pipeline::start(&mut m).unwrap();
    let before = m.log.len();
    assert_eq!(pipeline::light(&mut m, &CEA_1080P60, 594_000, SCANOUT), Err(Fault::PhyClock(594_000)));
    assert_eq!(m.log.len(), before);
}

#[test]
fn dark_powers_the_phy_down_and_stops_the_tcon_and_the_plane() {
    let (mut m, _) = lit();
    m.monitor = None;
    pipeline::dark(&mut m);
    assert_eq!(m.byte(hw::PHY_CONF0) & (hw::TXPWRON | hw::PDDQ), hw::PDDQ);
    assert_eq!((m.word(Block::TconTv, hw::TV_GCTL) >> 31, m.word(Block::TconTv, hw::TV1_CTL) >> 31), (0, 0));
    assert_eq!((m.word(Block::De, hw::UI0), m.word(Block::De, hw::BLD)), (0, 1), "the plane off, pipe 0 black");
    // Plugged in again: lit again from the same state.
    m.monitor = Some(fhd_monitor());
    assert!(pipeline::light(&mut m, &CEA_1080P60, 148_500, SCANOUT).is_ok());
    assert_eq!(m.word(Block::TconTv, hw::TV1_CTL) >> 31, 1);
}

#[test]
fn the_phy_s_settings_go_to_297_mhz_for_a_2560x1440_monitor() {
    // Linux v6.12's sun50i_h6 rows for 148.5 to 297 MHz (100004-DRV-0148); 148.5 MHz keeps phase 1's row.
    let qhd = hdmi::phy_setting(241_500).expect("a setting for 241.5 MHz");
    assert_eq!((qhd.max_khz, qhd.cpce, qhd.gmp, qhd.curr, qhd.symbol, qhd.term, qhd.vlev), (297_000, 0x0040, 0x0003, 0x0019, 0x8039, 0x0005, 0x01AB));
    assert_eq!(hdmi::phy_setting(148_500).unwrap().max_khz, 148_500);
    assert_eq!(hdmi::phy_setting(297_001), None);
    let mut m = Model::new(Some(fhd_monitor()));
    pipeline::start(&mut m).unwrap();
    let lit = pipeline::light(&mut m, &QHD_60, 241_500, SCANOUT);
    assert!(lit.is_ok(), "2560x1440 lights at 241.5 MHz: {:?}", lit);
}

#[test]
fn tcon_channel_1_values_for_1080p50_and_720p60() {
    // 1080p50: the longer line; 720p60 (VIC 4): 1650 x 750.
    let c = tcon::channel1(&CEA_1080P50);
    assert_eq!((c.basic[3], c.basic[4], c.clk_delay), ((2640 - 1) << 16 | (44 + 148 - 1), 2250 << 16 | (5 + 36 - 1), 30));
    let c = tcon::channel1(&timing::cta(4).unwrap());
    assert_eq!(c.basic[0], 1279 << 16 | 719);
    assert_eq!((c.basic[3], c.basic[4], c.basic[5], c.clk_delay), (1649 << 16 | (40 + 220 - 1), 1500 << 16 | (5 + 20 - 1), 39 << 16 | 4, 28));
    assert_eq!(c.polarity, 0x0300_0000);
}

// --- the tree (the request's ground) ---

#[test]
fn the_zero_3s_tree_has_no_display_node_and_nothing_in_the_five_windows() {
    // U-Boot v2026.10's tree for the Zero 3, as on the card (tests/data/fdt): no display engine, TCON, HDMI or PHY, so
    // init cannot find them by compatible; and no node, nor RAM, in the windows the driver needs, so lending them
    // shares a page with nothing.
    let blob = &include_bytes!("data/fdt/orangepi-zero3-h618.dtb")[..];
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut list = nodes::Nodes::new();
    fdt::devices(&tree, |d| { list.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    assert!(list.count() >= 20, "{} nodes", list.count());
    let display = ["display", "mixer", "tcon", "hdmi", "de2", "de3", "de33"];
    for node in list.iter() {
        let name = std::str::from_utf8(node.compatible()).unwrap();
        assert!(!display.iter().any(|d| name.contains(d)), "{} is a display node: the request's first point changes", name);
        for &[base, size] in &node.regs[..node.reg_count as usize] {
            for (block, span) in WINDOWS {
                let at = block.window().0;
                assert!(base + size <= at || base >= at + span, "{} at {:#x} lies in {:?}'s window", name, base, block);
            }
        }
    }
    // Each window holds what the driver reaches in it, and all lie below the H616's RAM at 0x40000000.
    for (block, span) in WINDOWS { assert!(block.window().1 <= span as usize && block.window().0 + span <= 0x4000_0000); }
}

// The windows init lends: their sizes as the request gives them (the nodes' `reg` in Jernej Skrabec's H616 tree).
const WINDOWS: [(Block, u64); 5] = [(Block::De, 0x40_0000), (Block::Hdmi, 0x1_0000), (Block::Phy, 0x1_0000), (Block::TconTop, 0x1000), (Block::TconTv, 0x1000)];
