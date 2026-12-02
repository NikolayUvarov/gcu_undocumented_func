//! TCON TOP and TCON TV 0 of the H616 (100004-DRV-0122): TCON TOP routes mixer 0 to TCON TV 0 and TCON TV 0 to the
//! HDMI, and gates TCON TV 0's clock; TCON TV 0's channel 1 makes the HDMI's timing. From Linux's
//! `sun8i_tcon_top.c`/`.h` and `sun4i_tcon.c`/`.h`, with Jernej Skrabec's H616 TV quirks (polarities in channel 0's
//! register, the HDMI pad select) from his `sun4i-drm-refactor` branch.
#![allow(dead_code)] // the layout in full: the host tests use what the driver does not
use crate::soc::{Block, Soc};
use crate::timing::Timing;

// TCON TOP.
pub const TOP_PORT_SEL: usize = 0x1C;
pub const PORT_DE0_MASK: u32 = 0x3;
pub const PORT_DE1_MASK: u32 = 0x3 << 4;
pub const TOP_GATE_SRC: usize = 0x20;
pub const HDMI_SRC_MASK: u32 = 0x3 << 28;
pub const TV0_GATE: u32 = 1 << 20;
pub const TV1_GATE: u32 = 1 << 24;
/// TCONs as TCON TOP numbers them: LCD 0, LCD 1, TV 0, TV 1.
pub const TCON_TV0: u32 = 2;
/// TCON TOP's HDMI source field: the TV TCON's number minus one.
pub const HDMI_FROM_TV0: u32 = (TCON_TV0 - 1) << 28;

// TCON TV 0.
pub const GCTL: usize = 0x00;
pub const GCTL_ENABLE: u32 = 1 << 31;
pub const GCTL_PAD_SEL: u32 = 1 << 1;
pub const GCTL_IOMAP_TCON1: u32 = 1;
pub const GINT0: usize = 0x04;
pub const GINT1: usize = 0x08;
pub const TCON0_IO_POL: usize = 0x88;
pub const TCON0_IO_TRI: usize = 0x8C;
pub const IO_POL_HSYNC_POSITIVE: u32 = 1 << 25;
pub const IO_POL_VSYNC_POSITIVE: u32 = 1 << 24;
pub const TCON1_CTL: usize = 0x90;
pub const TCON1_ENABLE: u32 = 1 << 31;
pub const TCON1_INTERLACE: u32 = 1 << 20;
pub const TCON1_CLK_DELAY_MASK: u32 = 0x1F << 4;
pub const TCON1_SRC_MASK: u32 = 0x3;
pub const BASIC0: usize = 0x94;
pub const BASIC1: usize = 0x98;
pub const BASIC2: usize = 0x9C;
pub const BASIC3: usize = 0xA0;
pub const BASIC4: usize = 0xA4;
pub const BASIC5: usize = 0xA8;
pub const TCON1_IO_POL: usize = 0xF0;
pub const TCON1_IO_TRI: usize = 0xF4;
/// Bits 11:0 of the debug register: the line channel 1 scans now, blank lines included (the H616 manual's TV_DEBUG_REG;
/// the H5's manual leaves 0xFC out, and its bits move the same way on the H5, 100004-MOB-0018).
pub const DEBUG: usize = 0xFC;
pub const DEBUG_LINE_MASK: u32 = 0xFFF;

/// TCON TV 0's channel-1 values for a progressive timing, as the registers take them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel1 { pub basic: [u32; 6], pub clk_delay: u32, pub polarity: u32 }

/// The values of `t`: the input, scaled and output sizes all the active area; horizontal and vertical totals with the
/// back porch counted from the sync's start (sync plus back porch, Allwinner's "backporch"), the vertical total doubled
/// for a progressive frame; the syncs' widths; the clock delay of the lines of vertical blank but two, at most 30.
pub fn channel1(t: &Timing) -> Channel1 {
    let wh = |w: u16, h: u16| ((w as u32 - 1) & 0xFFF) << 16 | ((h as u32 - 1) & 0xFFF);
    let h_bp = t.h_sync as u32 + t.h_back as u32;
    let v_bp = t.v_sync as u32 + t.v_back as u32;
    let mut polarity = 0;
    if t.h_sync_positive { polarity |= IO_POL_HSYNC_POSITIVE; }
    if t.v_sync_positive { polarity |= IO_POL_VSYNC_POSITIVE; }
    Channel1 {
        basic: [
            wh(t.h_active, t.v_active),
            wh(t.h_active, t.v_active),
            wh(t.h_active, t.v_active),
            ((t.h_total() - 1) & 0x1FFF) << 16 | ((h_bp - 1) & 0xFFF),
            ((t.v_total() * 2) & 0x1FFF) << 16 | ((v_bp - 1) & 0xFFF),
            ((t.h_sync as u32 - 1) & 0x3FF) << 16 | ((t.v_sync as u32 - 1) & 0x3FF),
        ],
        clk_delay: (t.v_blank() - 2).min(30),
        polarity,
    }
}

/// TCON TOP: mixer 0 to TCON TV 0, TCON TV 0 to the HDMI, TCON TV 0's clock gate open (Linux clears both registers
/// first: the H6's come up with bits set).
pub fn route<S: Soc>(soc: &mut S) {
    soc.write32(Block::TconTop, TOP_PORT_SEL, 0);
    soc.write32(Block::TconTop, TOP_GATE_SRC, 0);
    soc.modify32(Block::TconTop, TOP_PORT_SEL, PORT_DE0_MASK, TCON_TV0);
    soc.modify32(Block::TconTop, TOP_GATE_SRC, HDMI_SRC_MASK | TV0_GATE, HDMI_FROM_TV0 | TV0_GATE);
}

/// TCON TV 0 stopped, its interrupts off and its pins tristated (the HDMI is reached inside the SoC), then the HDMI
/// pad selected: at the start, before the EDID is read, as Linux's TCON does at its bind (`sun4i_tcon_init_regs`, then
/// Jernej Skrabec's `hdmi_pad` quirk: "h616 has to enable pad for HDMI").
pub fn init<S: Soc>(soc: &mut S) {
    soc.write32(Block::TconTv, GCTL, 0);
    soc.write32(Block::TconTv, GINT0, 0);
    soc.write32(Block::TconTv, GINT1, 0);
    soc.write32(Block::TconTv, TCON0_IO_TRI, !0);
    soc.write32(Block::TconTv, TCON1_IO_TRI, !0);
    soc.modify32(Block::TconTv, GCTL, GCTL_PAD_SEL, GCTL_PAD_SEL);
}

/// TCON TV 0 stopped, the HDMI pad kept, then `t`'s timing on channel 1, which drives the outputs.
pub fn set<S: Soc>(soc: &mut S, t: &Timing) {
    soc.modify32(Block::TconTv, GCTL, GCTL_ENABLE, 0);
    let c = channel1(t);
    soc.modify32(Block::TconTv, TCON1_CTL, TCON1_CLK_DELAY_MASK | TCON1_INTERLACE | TCON1_SRC_MASK, c.clk_delay << 4);
    for (i, value) in c.basic.iter().enumerate() { soc.write32(Block::TconTv, BASIC0 + 4 * i, *value); }
    soc.write32(Block::TconTv, TCON0_IO_POL, c.polarity);
    soc.modify32(Block::TconTv, GCTL, GCTL_IOMAP_TCON1, GCTL_IOMAP_TCON1);
}

/// TCON TV 0 and its channel 1 running.
pub fn enable<S: Soc>(soc: &mut S) {
    soc.modify32(Block::TconTv, GCTL, GCTL_ENABLE, GCTL_ENABLE);
    soc.modify32(Block::TconTv, TCON1_CTL, TCON1_ENABLE, TCON1_ENABLE);
}

/// Channel 1 and the TCON stopped.
pub fn disable<S: Soc>(soc: &mut S) {
    soc.modify32(Block::TconTv, TCON1_CTL, TCON1_ENABLE, 0);
    soc.modify32(Block::TconTv, GCTL, GCTL_ENABLE, 0);
}
