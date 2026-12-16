// The A733's HDMI output re-timed by MIND (205-DRV-0142): the DesignWare HDMI 2.0 TX's frame composer, the top PHY's
// PLL, the Synopsys PHY over the controller's PHY I2C master, TCON TV and the DE 3.5.2's sizes, for one CEA timing, in
// the order the pinned firmware's SunxiHdmiDxe lights 1080p60 (edk2-a733 408c9cb0, BSD-2-Clause-Patent). The PLL rows
// are facts of the vendor's GPL tree, read and not copied (orangepi-xunlong/linux-orangepi 3de7a14a, lowlevel_hdmi20's
// phy_top.c: the 26 MHz DCXO table; phy_snps.c: sun60i's 8-bit MPLL and drive rows); the TCON fields those of its
// tcon_tv_reg.c. What the firmware set once (power domains, clocks, resets, the resistor calibration, TCON TOP1's
// routing) stays as it is. The DE keeps scanning the boot screen at its pitch: a smaller mode shows its top left.
// No `mind`: sunxi_display runs the steps (main.rs), tests/a733_hdmi_host.rs checks them.

/// The top PHY's registers inside the HDMI node's page (the controller at 0, the PHY 0xE0000 above it).
pub const TOP_PHY: usize = 0xE_0000;

/// A CEA timing: the pixel clock in kHz, the lines' active, front porch, sync and back porch (pixels, lines), the VIC.
/// Both syncs positive, progressive, as CEA's 720p60 and 1080p60.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing { pub khz: u32, pub width: u32, pub hfront: u32, pub hsync: u32, pub hback: u32, pub height: u32, pub vfront: u32, pub vsync: u32, pub vback: u32, pub vic: u8 }

impl Timing {
    pub fn htotal(&self) -> u32 { self.width + self.hfront + self.hsync + self.hback }
    pub fn vtotal(&self) -> u32 { self.height + self.vfront + self.vsync + self.vback }
}

pub const CEA_1080P60: Timing = Timing { khz: 148_500, width: 1920, hfront: 88, hsync: 44, hback: 148, height: 1080, vfront: 4, vsync: 5, vback: 36, vic: 16 };
pub const CEA_720P60: Timing = Timing { khz: 74_250, width: 1280, hfront: 110, hsync: 40, hback: 220, height: 720, vfront: 5, vsync: 5, vback: 20, vic: 4 };

/// A mode by its name as init passes it (`mode=1280x720`).
pub fn timing(name: &str) -> Option<Timing> {
    match name { "1920x1080" => Some(CEA_1080P60), "1280x720" => Some(CEA_720P60), _ => None }
}

/// The top PHY's PLL from the 26 MHz DCXO for a pixel clock: its factors (n, p0 in register 0x20's fields), and
/// registers 0x28, 0x2C, 0x30 (phy_top.c's sun60i_phypll_26m rows 74250 and 148500: 0xE81F5A00, 0xE80F5A00).
pub fn top_pll(khz: u32) -> Option<(u32, u32, u32, u32)> {
    match khz {
        74_250 => Some(((0x1F << 16) | (0x5A << 8), 0x0003_5000, 0x8000_0000, 0x3000_0000)),
        148_500 => Some(((0x0F << 16) | (0x5A << 8), 0x0003_5000, 0x8000_0000, 0x3000_0000)),
        _ => None,
    }
}

/// The Synopsys PHY's writes for a pixel clock at 8 bits a colour: MPLL registers 0x06, 0x10, 0x11 (phy_snps.c's
/// sun60i_mpll_rep0 rows), then the drive registers 0x19, 0x0E, 0x09 (sun60i_drive's row up to 165 MHz).
pub fn phy_writes(khz: u32) -> Option<[(u8, u16); 6]> {
    let (a, b, c) = match khz { 74_250 => (0x0002, 0x1142, 0x0214), 148_500 => (0x0001, 0x2080, 0x020A), _ => return None };
    if khz > 165_000 { return None; }
    Some([(0x06, a), (0x10, b), (0x11, c), (0x19, 0x0007), (0x0E, 0x8160), (0x09, 0x8188)])
}

// The DesignWare controller's byte registers (dw_hdmi's names).
pub const FC_INVIDCONF: usize = 0x1000;
pub const IH_I2CMPHY_STAT0: usize = 0x0108;
pub const PHY_CONF0: usize = 0x3000;
pub const PHY_STAT0: usize = 0x3004;
pub const PHY_I2CM_SLAVE: usize = 0x3020;
pub const PHY_I2CM_ADDRESS: usize = 0x3021;
pub const PHY_I2CM_DATAO_1: usize = 0x3022;
pub const PHY_I2CM_DATAO_0: usize = 0x3023;
pub const PHY_I2CM_OPERATION: usize = 0x3026;
pub const JTAG_PHY_CONFIG: usize = 0x3034;
pub const MC_CLKDIS: usize = 0x4001;
pub const MC_SWRSTZREQ: usize = 0x4002;
pub const MC_FLOWCTRL: usize = 0x4004;
pub const MC_PHYRSTZ: usize = 0x4005;
const PDDQ: u8 = 1 << 4;
const TXPWRON: u8 = 1 << 3;
const SVSRET: u8 = 1 << 5;
const SELDATAENPOL_ENHPDRXSENSE: u8 = (1 << 2) | (1 << 1);
const PHY_SLAVE: u8 = 0x69;

// TCON TV's words (tcon_tv_reg.h): the control (source, start delay, enable), basic 1 (VT*2 on sun60i), 2 (output
// size), 3 (HT, HBP with the sync), 4 (VT*2, VBP with the sync), 5 (the syncs), the fill window.
pub const TCON_CTL: usize = 0x90;
pub const TCON_BASIC1: usize = 0x98;
pub const TCON_BASIC2: usize = 0x9C;
pub const TCON_BASIC3: usize = 0xA0;
pub const TCON_BASIC4: usize = 0xA4;
pub const TCON_BASIC5: usize = 0xA8;
pub const TCON_FILL_START: usize = 0x304;
pub const TCON_FILL_END: usize = 0x308;
pub const TCON_ENABLE: u32 = 1 << 31;

// The DE 3.5.2's sizes the firmware sets (DE top's output, VCH0 layer 0 and its channel, the blender's pipe 0 and
// output), and DE top's word that makes them take effect.
pub const DE_SIZES: [usize; 5] = [0x8108, 0x10_1004, 0x10_10E8, 0x28_1008, 0x28_108C];
pub const DE_COMMIT: usize = 0x810C;

/// Which block a step is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { Dw, TopPhy, Tcon, De }

/// One step. A failed wait ends the sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A controller byte written.
    Write8(usize, u8),
    /// A controller byte's `mask` bits set or cleared.
    Mask8(usize, u8, bool),
    /// A controller byte written back as read (the frame composer takes its new timing: dw_fc_iteration_process).
    Touch8(usize),
    Write32(Block, usize, u32),
    /// A word's `clear` bits cleared and `set` bits set.
    Update32(Block, usize, u32, u32),
    /// The top PHY's PLL lock (its +0x40 bit 0), 200 polls 100 µs apart.
    WaitPllLock,
    /// One Synopsys PHY register over the controller's PHY I2C master (slave 0x69).
    PhyI2c(u8, u16),
    /// The TMDS PHY's lock (PHY_STAT0 bit 0), 500 polls 5 µs apart.
    WaitTmdsLock,
    Pause(u32),
}

pub const STEPS_MAX: usize = 96;

/// The steps for `t`, in order; None for a timing without PLL and PHY rows here.
pub fn steps(t: &Timing) -> Option<([Step; STEPS_MAX], usize)> {
    let (factors, ldo, pattern0, pattern1) = top_pll(t.khz)?;
    let phy = phy_writes(t.khz)?;
    let mut out = [Step::Pause(0); STEPS_MAX];
    let mut n = 0;
    let mut push = |s: Step| { out[n] = s; n += 1; };
    let vt = t.vtotal();
    // 1. The timing generator stopped, the PHY in standby.
    push(Step::Update32(Block::Tcon, TCON_CTL, TCON_ENABLE, 0));
    push(Step::Mask8(MC_PHYRSTZ, 1, true));
    push(Step::Mask8(PHY_CONF0, PDDQ, true));
    push(Step::Mask8(PHY_CONF0, TXPWRON, false));
    // 2. The video path: sampler, packetizer, the frame composer's timing and AVI infoframe (VIC), packet schedule.
    for (offset, value) in frame_composer(t) { push(Step::Write8(offset, value)); }
    push(Step::Write8(MC_FLOWCTRL, 0x00));
    push(Step::Write8(MC_CLKDIS, 0x40));
    push(Step::Mask8(MC_SWRSTZREQ, 0x02, false));
    // 3. The top PHY's PLL: output gate and lock check off, its factors, enabled, locked, the gate on.
    push(Step::Update32(Block::TopPhy, 0x00, 0, 0x17));
    push(Step::Update32(Block::TopPhy, 0x20, (1 << 27) | (1 << 29), 0));
    push(Step::Update32(Block::TopPhy, 0x24, 1 << 8, 0));
    push(Step::Update32(Block::TopPhy, 0x20, 0x7F_FFE2, factors));
    push(Step::Write32(Block::TopPhy, 0x28, ldo));
    push(Step::Write32(Block::TopPhy, 0x2C, pattern0));
    push(Step::Write32(Block::TopPhy, 0x30, pattern1));
    push(Step::Update32(Block::TopPhy, 0x20, 0, (1 << 31) | (1 << 30)));
    push(Step::Update32(Block::TopPhy, 0x24, 0, 1 << 7));
    push(Step::Pause(1000));
    push(Step::Update32(Block::TopPhy, 0x20, 0, 1 << 29));
    push(Step::WaitPllLock);
    push(Step::Pause(20));
    push(Step::Update32(Block::TopPhy, 0x20, 0, 1 << 27));
    // 4. The Synopsys PHY: reset, its MPLL and drive over I2C, powered, locked.
    push(Step::Mask8(MC_PHYRSTZ, 1, true));
    push(Step::Mask8(PHY_CONF0, PDDQ, true));
    push(Step::Mask8(PHY_CONF0, TXPWRON, false));
    push(Step::Mask8(PHY_CONF0, SVSRET, false));
    push(Step::Pause(5));
    push(Step::Mask8(PHY_CONF0, SVSRET, true));
    push(Step::Mask8(MC_PHYRSTZ, 1, false));
    push(Step::Write8(JTAG_PHY_CONFIG, 0x10));
    push(Step::Write8(PHY_I2CM_SLAVE, PHY_SLAVE));
    for (address, data) in phy { push(Step::PhyI2c(address, data)); }
    push(Step::Mask8(PHY_CONF0, SELDATAENPOL_ENHPDRXSENSE, true));
    push(Step::Mask8(PHY_CONF0, PDDQ, false));
    push(Step::Mask8(PHY_CONF0, TXPWRON, true));
    push(Step::WaitTmdsLock);
    push(Step::Pause(50_000));
    // 5. TCON TV's timing, its start delay, enabled with the DE as its source.
    for (offset, value) in tcon(t) { push(Step::Write32(Block::Tcon, offset, value)); }
    let delay = (vt - t.height - 5).min(31);
    push(Step::Write32(Block::Tcon, TCON_CTL, TCON_ENABLE | delay << 4));
    // 6. The DE's sizes, taken; the frame composer takes its timing.
    let size = (t.height - 1) << 16 | (t.width - 1);
    for offset in DE_SIZES { push(Step::Write32(Block::De, offset, size)); }
    push(Step::Write32(Block::De, DE_COMMIT, 1));
    push(Step::Touch8(FC_INVIDCONF));
    Some((out, n))
}

/// The frame composer's and the video path's bytes for `t`: the firmware's live 1080p list, its timing bytes computed.
pub fn frame_composer(t: &Timing) -> [(usize, u8); 31] {
    let (hblank, vblank) = (t.htotal() - t.width, t.vtotal() - t.height);
    let lo = |v: u32| v as u8;
    let hi = |v: u32| (v >> 8) as u8;
    [
        (0x0200, 0x01), (0x0201, 0x07), (0x0802, 0x07), (0x0804, 0x47),
        // INVIDCONF: HDMI, both syncs and DE active high, progressive.
        (0x1000, 0x78),
        (0x1001, lo(t.width)), (0x1002, hi(t.width)), (0x1003, lo(hblank)), (0x1004, hi(hblank)),
        (0x1005, lo(t.height)), (0x1006, hi(t.height)), (0x1007, vblank as u8),
        (0x1008, lo(t.hfront)), (0x100A, lo(t.hsync)), (0x100C, t.vfront as u8), (0x100D, t.vsync as u8),
        (0x1011, 0x0C), (0x1012, 0x20), (0x1013, 0x01), (0x1014, 0x0B), (0x1015, 0x16), (0x1016, 0x21),
        // AVI infoframe: RGB, ITU-R 709, 16:9 as the picture, the VIC; the packet schedule.
        (0x1018, 0x01), (0x1019, 0x4C), (0x101A, 0xA8), (0x101B, 0x08), (0x101C, t.vic),
        (0x1025, 0x10), (0x1029, 0x03), (0x102A, 0x1B), (0x1030, 0x0C),
    ]
}

/// TCON TV's timing words for `t` (tcon_tv_cfg on sun60i: VT counted twice; the fill window after the last line).
pub fn tcon(t: &Timing) -> [(usize, u32); 7] {
    let (ht, vt) = (t.htotal(), t.vtotal());
    [
        (TCON_BASIC1, vt * 2),
        (TCON_BASIC2, (t.width - 1) << 16 | (t.height - 1)),
        (TCON_BASIC3, (ht - 1) << 16 | (t.hsync + t.hback - 1)),
        (TCON_BASIC4, (vt * 2) << 16 | (t.vsync + t.vback - 1)),
        (TCON_BASIC5, (t.hsync - 1) << 16 | (t.vsync - 1)),
        (TCON_FILL_START, (vt + 1) << 12),
        (TCON_FILL_END, vt << 12),
    ]
}

/// The timing TCON TV runs now, from its words: width, height, HT, VT; None when it is off.
pub fn running(ctl: u32, basic2: u32, basic3: u32, basic4: u32) -> Option<(u32, u32, u32, u32)> {
    if ctl & TCON_ENABLE == 0 { return None; }
    Some(((basic2 >> 16 & 0xFFF) + 1, (basic2 & 0xFFF) + 1, (basic3 >> 16 & 0x1FFF) + 1, (basic4 >> 16 & 0x1FFF) / 2))
}
