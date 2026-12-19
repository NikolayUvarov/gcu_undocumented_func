//! The H616's HDMI transmitter (100004-DRV-0122): a Synopsys DesignWare HDMI TX controller (Linux reports v2.12a on
//! the H616), its DDC master, and Synopsys's HDMI 2.0 TX PHY behind Allwinner's glue. Register offsets and the order of
//! the controller's set-up are Linux's `dw-hdmi.c`/`.h` and U-Boot's `dw_hdmi.c`; the glue's two writes are Linux's
//! `sun50i_hdmi_phy_init_h6`; the PHY's settings for the H616 are Jernej Skrabec's `sun50i_h616_*` tables
//! (`sun8i_hdmi_phy.c` on his `sun4i-drm-refactor` branch). Signalling is DVI: no infoframes, no audio.
#![allow(dead_code)] // the layout in full: the host tests use what the driver does not
use crate::soc::{Block, Soc};
use crate::timing::Timing;

// Identity.
pub const DESIGN_ID: usize = 0x0000;
pub const REVISION_ID: usize = 0x0001;
pub const PRODUCT_ID0: usize = 0x0002;
pub const PRODUCT_ID1: usize = 0x0003;
pub const CONFIG0_ID: usize = 0x0004;
pub const CONFIG2_ID: usize = 0x0006; // the PHY's type: 0xF3 for the HDMI 2.0 TX PHY
// Interrupt status (each bit cleared by writing it) and mutes.
pub const IH_PHY_STAT0: usize = 0x0104;
pub const IH_I2CM_STAT0: usize = 0x0105;
pub const IH_I2CMPHY_STAT0: usize = 0x0108;
pub const IH_MUTE_PHY_STAT0: usize = 0x0184;
pub const IH_MUTE_I2CM_STAT0: usize = 0x0185;
pub const IH_MUTE_I2CMPHY_STAT0: usize = 0x0188;
pub const IH_MUTE: usize = 0x01FF;
pub const I2C_ERROR: u8 = 0x1;
pub const I2C_DONE: u8 = 0x2;
pub const MUTE_ALL: u8 = 0x3;
// The video sampler.
pub const TX_INVID0: usize = 0x0200;
pub const TX_INSTUFFING: usize = 0x0201;
pub const TX_GYDATA0: usize = 0x0202; // to TX_BCBDATA1 at 0x0207
pub const INVID0_RGB888: u8 = 0x01;
pub const INSTUFFING_ALL: u8 = 0x07;
// The video packetizer.
pub const VP_PR_CD: usize = 0x0801;
pub const VP_STUFF: usize = 0x0802;
pub const VP_REMAP: usize = 0x0803;
pub const VP_CONF: usize = 0x0804;
pub const PR_CD_24BPP: u8 = 4 << 4;
// The frame composer.
pub const FC_INVIDCONF: usize = 0x1000;
pub const FC_INHACTV0: usize = 0x1001;
pub const FC_INHACTV1: usize = 0x1002;
pub const FC_INHBLANK0: usize = 0x1003;
pub const FC_INHBLANK1: usize = 0x1004;
pub const FC_INVACTV0: usize = 0x1005;
pub const FC_INVACTV1: usize = 0x1006;
pub const FC_INVBLANK: usize = 0x1007;
pub const FC_HSYNCINDELAY0: usize = 0x1008;
pub const FC_HSYNCINDELAY1: usize = 0x1009;
pub const FC_HSYNCINWIDTH0: usize = 0x100A;
pub const FC_HSYNCINWIDTH1: usize = 0x100B;
pub const FC_VSYNCINDELAY: usize = 0x100C;
pub const FC_VSYNCINWIDTH: usize = 0x100D;
pub const FC_CTRLDUR: usize = 0x1011;
pub const FC_EXCTRLDUR: usize = 0x1012;
pub const FC_EXCTRLSPAC: usize = 0x1013;
pub const FC_CH0PREAM: usize = 0x1014;
pub const FC_CH1PREAM: usize = 0x1015;
pub const FC_CH2PREAM: usize = 0x1016;
pub const INVIDCONF_VSYNC_HIGH: u8 = 0x40;
pub const INVIDCONF_HSYNC_HIGH: u8 = 0x20;
pub const INVIDCONF_DE_HIGH: u8 = 0x10;
pub const INVIDCONF_HDMI_MODE: u8 = 0x08; // clear: DVI
// The PHY interface.
pub const PHY_CONF0: usize = 0x3000;
pub const PHY_TST0: usize = 0x3001;
pub const PHY_STAT0: usize = 0x3004;
pub const PHY_MASK0: usize = 0x3006;
pub const PHY_POL0: usize = 0x3007;
pub const PHY_I2CM_SLAVE: usize = 0x3020;
pub const PHY_I2CM_ADDRESS: usize = 0x3021;
pub const PHY_I2CM_DATAO_1: usize = 0x3022;
pub const PHY_I2CM_DATAO_0: usize = 0x3023;
pub const PHY_I2CM_OPERATION: usize = 0x3026;
pub const PHY_I2CM_INT: usize = 0x3027;
pub const PHY_I2CM_CTLINT: usize = 0x3028;
pub const CONF0_TXPWRON: u8 = 0x08;
pub const CONF0_PDDQ: u8 = 0x10;
pub const CONF0_SVSRET: u8 = 0x20;
pub const CONF0_SELDATAENPOL: u8 = 0x02;
pub const CONF0_SELDIPIF: u8 = 0x01;
pub const TST0_TSTCLR: u8 = 0x20;
pub const STAT0_TX_PHY_LOCK: u8 = 0x01;
pub const STAT0_HPD: u8 = 0x02;
pub const PHY_I2C_WRITE: u8 = 0x10;
/// The PHY's address on the controller's internal I2C: the HDMI 2.0 TX PHY's (`HDMI_PHY_I2CM_SLAVE_ADDR_PHY_GEN2`).
pub const PHY_I2C_ADDRESS: u8 = 0x69;
// The main controller.
pub const MC_CLKDIS: usize = 0x4001;
pub const MC_SWRSTZ: usize = 0x4002;
pub const MC_FLOWCTRL: usize = 0x4004;
pub const MC_PHYRSTZ: usize = 0x4005;
pub const MC_HEACPHY_RST: usize = 0x4007;
pub const CLKDIS_PIXEL: u8 = 0x01;
pub const CLKDIS_TMDS: u8 = 0x02;
pub const SWRSTZ_TMDS: u8 = 0x02;
pub const CSC_CFG: usize = 0x4100;
// The DDC master.
pub const I2CM_SLAVE: usize = 0x7E00;
pub const I2CM_ADDRESS: usize = 0x7E01;
pub const I2CM_DATAI: usize = 0x7E03;
pub const I2CM_OPERATION: usize = 0x7E04;
pub const I2CM_INT: usize = 0x7E05;
pub const I2CM_CTLINT: usize = 0x7E06;
pub const I2CM_DIV: usize = 0x7E07;
pub const I2CM_SEGADDR: usize = 0x7E08;
pub const I2CM_SOFTRSTZ: usize = 0x7E09;
pub const I2CM_SEGPTR: usize = 0x7E0A;
pub const I2CM_SS_SCL_HCNT_1: usize = 0x7E0B;
pub const I2CM_SS_SCL_HCNT_0: usize = 0x7E0C;
pub const I2CM_SS_SCL_LCNT_1: usize = 0x7E0D;
pub const I2CM_SS_SCL_LCNT_0: usize = 0x7E0E;
pub const I2CM_READ: u8 = 0x01;
pub const DDC_EDID: u8 = 0x50;
pub const DDC_SEGMENT: u8 = 0x30;
/// Standard mode from the 24 MHz `hdmi-slow` clock: SCL 9 µs high and 10.6 µs low, about 50 kHz (U-Boot's sunxi values).
pub const SCL_HIGH: u8 = 0xD8;
pub const SCL_LOW: u8 = 0xFE;

// The PHY glue (Block::Phy).
pub const GLUE_REXT_CTRL: usize = 0x04;
pub const REXT_EN: u32 = 1 << 31;
pub const REXT_HIGH: u32 = 0x80C0_0000;

// The HDMI 2.0 TX PHY's own registers, over the controller's PHY I2C.
pub const PHY_CKCALCTRL: u8 = 0x05;
pub const PHY_CPCE_CTRL: u8 = 0x06;
pub const PHY_CKSYMTXCTRL: u8 = 0x09;
pub const PHY_VLEVCTRL: u8 = 0x0E;
pub const PHY_CURRCTRL: u8 = 0x10;
pub const PHY_PLLPHBYCTRL: u8 = 0x13;
pub const PHY_GMPCTRL: u8 = 0x15;
pub const PHY_MSM_CTRL: u8 = 0x17;
pub const PHY_TXTERM: u8 = 0x19;
pub const CKCALCTRL_OVERRIDE: u16 = 0x8000;
pub const MSM_CKO_SEL_FB_CLK: u16 = 3 << 1;

/// The PHY's settings for pixel clocks up to `max_khz` at 8 bits a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhySetting { pub max_khz: u32, pub cpce: u16, pub gmp: u16, pub curr: u16, pub symbol: u16, pub term: u16, pub vlev: u16 }
/// The H616's, up to 148.5 MHz as phase 1 drove them, then to 297 MHz (a 2560x1440 monitor's 241.5 MHz) from Linux
/// v6.12's sun50i_h6 tables in sun8i_hdmi_phy.c (100004-DRV-0148).
pub const H616_PHY: [PhySetting; 4] = [
    PhySetting { max_khz: 27_000, cpce: 0x00B3, gmp: 0x0003, curr: 0x0012, symbol: 0x8009, term: 0x0007, vlev: 0x02B0 },
    PhySetting { max_khz: 74_250, cpce: 0x0072, gmp: 0x0003, curr: 0x0013, symbol: 0x8019, term: 0x0004, vlev: 0x0290 },
    PhySetting { max_khz: 148_500, cpce: 0x0051, gmp: 0x0003, curr: 0x0019, symbol: 0x8019, term: 0x0004, vlev: 0x0290 },
    PhySetting { max_khz: 297_000, cpce: 0x0040, gmp: 0x0003, curr: 0x0019, symbol: 0x8039, term: 0x0005, vlev: 0x01AB },
];
/// The setting for a pixel clock: the first whose bound it is within, as Linux matches them.
pub fn phy_setting(pixel_khz: u32) -> Option<PhySetting> { H616_PHY.into_iter().find(|s| pixel_khz <= s.max_khz) }

/// How long a DDC or PHY I2C transfer may take, a PHY lock and a PHY power-down: Linux's bounds.
pub const I2C_US: u64 = 10_000;
pub const LOCK_US: u64 = 5_000;
/// The PHY is set twice, as the PHY's documentation asks (Linux's `dw_hdmi_phy_init`).
pub const PHY_PASSES: u32 = 2;

/// What the controller says of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity { pub design: u8, pub revision: u8, pub product: [u8; 2], pub phy: u8 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The controller's identity reads as zero: its bus clock is gated or its reset held (the CCU, init's to open).
    Unclocked,
    /// A DDC read the monitor did not answer (offset in the EDID), or one that never ended.
    DdcNak(u16),
    DdcTimeout(u16),
    /// The PHY's I2C did not answer a write to its register, or never ended.
    PhyI2c(u8),
    /// A pixel clock the PHY has no setting for.
    PhyClock(u32),
    /// The PHY's PLL did not lock within LOCK_US after either pass.
    NoLock,
}

pub fn identity<S: Soc>(soc: &mut S) -> Result<Identity, Fault> {
    let id = Identity { design: soc.read8(DESIGN_ID), revision: soc.read8(REVISION_ID),
                        product: [soc.read8(PRODUCT_ID0), soc.read8(PRODUCT_ID1)], phy: soc.read8(CONFIG2_ID) };
    if id.design == 0 && id.revision == 0 { return Err(Fault::Unclocked); }
    Ok(id)
}

/// The glue's high half as the H6's and H616's Linux driver leaves it: 0x80C0, the resistor calibration (REXT_EN) on.
pub fn glue<S: Soc>(soc: &mut S) {
    soc.modify32(Block::Phy, GLUE_REXT_CTRL, 0xFFFF_0000, REXT_HIGH);
}

/// Every interrupt muted (the driver polls the status registers), the DDC master reset and set to standard mode, the
/// HPD's status cleared.
pub fn init<S: Soc>(soc: &mut S) {
    soc.write8(IH_MUTE, MUTE_ALL);
    soc.write8(PHY_MASK0, 0xFF);
    soc.write8(PHY_I2CM_INT, 0x08);
    soc.write8(PHY_I2CM_CTLINT, 0x88);
    soc.write8(I2CM_SOFTRSTZ, 0);
    soc.write8(I2CM_DIV, 0);
    soc.write8(I2CM_SS_SCL_HCNT_1, 0);
    soc.write8(I2CM_SS_SCL_HCNT_0, SCL_HIGH);
    soc.write8(I2CM_SS_SCL_LCNT_1, 0);
    soc.write8(I2CM_SS_SCL_LCNT_0, SCL_LOW);
    soc.write8(I2CM_INT, 0x08);
    soc.write8(I2CM_CTLINT, 0x88);
    soc.write8(IH_I2CM_STAT0, I2C_ERROR | I2C_DONE);
    soc.write8(IH_MUTE_I2CM_STAT0, MUTE_ALL);
    soc.write8(PHY_POL0, STAT0_HPD);
    soc.write8(IH_PHY_STAT0, 0xFF);
}

/// Whether a monitor holds the hot-plug line high.
pub fn hpd<S: Soc>(soc: &mut S) -> bool { soc.read8(PHY_STAT0) & STAT0_HPD != 0 }

// Polls an interrupt status register until `done` or an error bit shows, clearing what it saw.
fn wait_i2c<S: Soc>(soc: &mut S, stat: usize) -> Option<u8> {
    let start = soc.now_us();
    loop {
        let bits = soc.read8(stat) & (I2C_ERROR | I2C_DONE);
        if bits != 0 { soc.write8(stat, bits); return Some(bits); }
        if soc.now_us().wrapping_sub(start) > I2C_US { return None; }
        soc.delay_us(10);
    }
}

/// `out.len()` bytes of the EDID from `offset` (segment 0: the base block and the first extension), a byte a read.
pub fn ddc_read<S: Soc>(soc: &mut S, offset: u8, out: &mut [u8]) -> Result<(), Fault> {
    soc.write8(I2CM_SLAVE, DDC_EDID);
    soc.write8(I2CM_SEGADDR, DDC_SEGMENT);
    soc.write8(I2CM_SEGPTR, 0);
    for (i, byte) in out.iter_mut().enumerate() {
        let at = offset as u16 + i as u16;
        soc.write8(I2CM_ADDRESS, at as u8);
        soc.write8(I2CM_OPERATION, I2CM_READ);
        match wait_i2c(soc, IH_I2CM_STAT0) {
            Some(I2C_DONE) => *byte = soc.read8(I2CM_DATAI),
            Some(_) => { soc.write8(I2CM_SOFTRSTZ, 0); return Err(Fault::DdcNak(at)); }
            None => { soc.write8(I2CM_SOFTRSTZ, 0); return Err(Fault::DdcTimeout(at)); }
        }
    }
    Ok(())
}

/// The frame composer told the timing it receives from the TCON, DVI signalling.
pub fn composer<S: Soc>(soc: &mut S, t: &Timing) {
    let mut conf = INVIDCONF_DE_HIGH;
    if t.v_sync_positive { conf |= INVIDCONF_VSYNC_HIGH; }
    if t.h_sync_positive { conf |= INVIDCONF_HSYNC_HIGH; }
    soc.write8(FC_INVIDCONF, conf);
    let pair = |soc: &mut S, low: usize, value: u32| { soc.write8(low + 1, (value >> 8) as u8); soc.write8(low, value as u8); };
    pair(soc, FC_INHACTV0, t.h_active as u32);
    pair(soc, FC_INVACTV0, t.v_active as u32);
    pair(soc, FC_INHBLANK0, t.h_blank());
    soc.write8(FC_INVBLANK, t.v_blank() as u8);
    pair(soc, FC_HSYNCINDELAY0, t.h_front as u32);
    soc.write8(FC_VSYNCINDELAY, t.v_front as u8);
    pair(soc, FC_HSYNCINWIDTH0, t.h_sync as u32);
    soc.write8(FC_VSYNCINWIDTH, t.v_sync as u8);
}

fn phy_write<S: Soc>(soc: &mut S, register: u8, value: u16) -> Result<(), Fault> {
    soc.write8(IH_I2CMPHY_STAT0, 0xFF);
    soc.write8(PHY_I2CM_ADDRESS, register);
    soc.write8(PHY_I2CM_DATAO_1, (value >> 8) as u8);
    soc.write8(PHY_I2CM_DATAO_0, value as u8);
    soc.write8(PHY_I2CM_OPERATION, PHY_I2C_WRITE);
    match wait_i2c(soc, IH_I2CMPHY_STAT0) { Some(I2C_DONE) => Ok(()), _ => Err(Fault::PhyI2c(register)) }
}

// Polls PHY_STAT0 until its lock bit is `locked`, for at most LOCK_US: the time it took, or None.
fn wait_lock<S: Soc>(soc: &mut S, locked: bool) -> Option<u64> {
    let start = soc.now_us();
    loop {
        let elapsed = soc.now_us().wrapping_sub(start);
        if (soc.read8(PHY_STAT0) & STAT0_TX_PHY_LOCK != 0) == locked { return Some(elapsed); }
        if elapsed > LOCK_US { return None; }
        soc.delay_us(100);
    }
}

/// The PHY's transmitter off and the PHY powered down.
pub fn phy_off<S: Soc>(soc: &mut S) {
    soc.modify8(PHY_CONF0, CONF0_TXPWRON, 0);
    let _ = wait_lock(soc, false);
    soc.modify8(PHY_CONF0, CONF0_PDDQ, CONF0_PDDQ);
}

/// The PHY set for `pixel_khz` and powered, twice (Linux's `hdmi_phy_configure` with the Synopsys 3D TX PHY's
/// sequence): out of its low-power state (SVSRET, which the HDMI 2.0 TX PHY has), reset, set, powered; the time its PLL
/// took to lock on the last pass.
pub fn phy<S: Soc>(soc: &mut S, pixel_khz: u32) -> Result<u64, Fault> {
    let s = phy_setting(pixel_khz).ok_or(Fault::PhyClock(pixel_khz))?;
    let mut locked = None;
    for _ in 0..PHY_PASSES {
        soc.modify8(PHY_CONF0, CONF0_SELDATAENPOL | CONF0_SELDIPIF, CONF0_SELDATAENPOL);
        phy_off(soc);
        soc.modify8(PHY_CONF0, CONF0_SVSRET, CONF0_SVSRET);
        soc.write8(MC_PHYRSTZ, 1);
        soc.write8(MC_PHYRSTZ, 0);
        soc.write8(MC_HEACPHY_RST, 1);
        soc.modify8(PHY_TST0, TST0_TSTCLR, TST0_TSTCLR);
        soc.write8(PHY_I2CM_SLAVE, PHY_I2C_ADDRESS);
        soc.modify8(PHY_TST0, TST0_TSTCLR, 0);
        phy_write(soc, PHY_CPCE_CTRL, s.cpce)?;
        phy_write(soc, PHY_GMPCTRL, s.gmp)?;
        phy_write(soc, PHY_CURRCTRL, s.curr)?;
        phy_write(soc, PHY_PLLPHBYCTRL, 0)?;
        phy_write(soc, PHY_MSM_CTRL, MSM_CKO_SEL_FB_CLK)?;
        phy_write(soc, PHY_TXTERM, s.term)?;
        phy_write(soc, PHY_CKSYMTXCTRL, s.symbol)?;
        phy_write(soc, PHY_VLEVCTRL, s.vlev)?;
        phy_write(soc, PHY_CKCALCTRL, CKCALCTRL_OVERRIDE)?;
        soc.modify8(PHY_CONF0, CONF0_TXPWRON, CONF0_TXPWRON);
        soc.modify8(PHY_CONF0, CONF0_PDDQ, 0);
        locked = wait_lock(soc, true);
        if locked.is_none() { phy_off(soc); return Err(Fault::NoLock); }
    }
    locked.ok_or(Fault::NoLock)
}

/// The pixel and TMDS clocks into the controller, RGB 8 bits a colour through it untouched (no colour conversion, no
/// pixel repetition), then the TMDS overflow cleared: Linux's `dw_hdmi_setup` after the PHY, for DVI. The clearing is a
/// TMDS software reset and one write of a frame composer register, as `dw_hdmi_clear_overflow` does on every version but
/// v1.30a (four there).
pub fn video<S: Soc>(soc: &mut S) {
    soc.write8(FC_CTRLDUR, 12);
    soc.write8(FC_EXCTRLDUR, 32);
    soc.write8(FC_EXCTRLSPAC, 1);
    soc.write8(FC_CH0PREAM, 0x0B);
    soc.write8(FC_CH1PREAM, 0x16);
    soc.write8(FC_CH2PREAM, 0x21);
    let mut clkdis = 0x7F & !CLKDIS_PIXEL;
    soc.write8(MC_CLKDIS, clkdis);
    clkdis &= !CLKDIS_TMDS;
    soc.write8(MC_CLKDIS, clkdis);
    soc.write8(MC_FLOWCTRL, 0);
    // The packetizer in bypass: 24 bits a pixel, no repetition, its stuffing modes.
    soc.write8(VP_PR_CD, PR_CD_24BPP);
    soc.modify8(VP_STUFF, 0x01, 0x01);
    soc.modify8(VP_CONF, 0x14, 0x04);
    soc.modify8(VP_STUFF, 0x20, 0x20);
    soc.write8(VP_REMAP, 0);
    soc.modify8(VP_CONF, 0x68, 0x40);
    soc.modify8(VP_STUFF, 0x06, 0x06);
    soc.modify8(VP_CONF, 0x03, 0x03);
    soc.write8(CSC_CFG, 0);
    // The sampler: RGB 4:4:4 8-bit, blanking filled with zeros.
    soc.write8(TX_INVID0, INVID0_RGB888);
    soc.write8(TX_INSTUFFING, INSTUFFING_ALL);
    for at in TX_GYDATA0..TX_GYDATA0 + 6 { soc.write8(at, 0); }
    soc.write8(MC_SWRSTZ, !SWRSTZ_TMDS);
    let conf = soc.read8(FC_INVIDCONF);
    soc.write8(FC_INVIDCONF, conf);
}
