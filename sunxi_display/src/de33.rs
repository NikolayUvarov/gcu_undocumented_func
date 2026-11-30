//! The H616's display engine 3.3 (DE33), which has no public manual (100004-DRV-0122): mixer 0 blends one UI plane
//! over black and sends it to TCON TV 0. The layout is Linux's DE33 support (`sun8i_mixer.c`/`.h`,
//! `sun8i_ui_layer.h`, `ccu-sun8i-de2.c`) and Jernej Skrabec's DE33 series of 2026-05 (the clock block's gates and
//! resets, the planes' mapping registers); the window's addresses are those of that series' H616 tree. Offsets here are
//! from the DE window's start (0x01000000).
#![allow(dead_code)] // the layout in full: the host tests use what the driver does not
use crate::soc::{Block, Soc};

/// The DE's own clock block (`allwinner,sun50i-h616-de33-clk`, 0x01008000).
pub const CLK: usize = 0x8000;
/// Its resets (bit 0 mixer 0, bit 1 mixer 1, bit 4 write-back), module gates and bus gate, per Jernej's fix of the DE33
/// definitions; Linux before it read the three in another order, so the driver sets bit 0 of all three.
pub const CLK_RESET: usize = CLK;
pub const CLK_MOD_GATE: usize = CLK + 0x04;
pub const CLK_BUS_GATE: usize = CLK + 0x08;
/// Which mixer (core) each channel serves, and which channel each of a mixer's ports takes (the planes' mapping).
pub const CHN2CORE: usize = CLK + 0x24;
pub const PORT02CHN: usize = CLK + 0x28;
pub const PORT12CHN: usize = CLK + 0x2C;
/// Mixer 0: every channel on core 0; port 0's slots 0 to 3 take channel 0 (VI 0) and 8, 9, 10 (UI 0 to 2: a UI
/// channel's number plus 2). Linux's DE33 clock driver writes these two values at its probe.
pub const CHN2CORE_MIXER0: u32 = 0;
pub const PORT02CHN_MIXER0: u32 = 0x0000_A980;

/// Mixer 0's top registers (0x01008100).
pub const TOP: usize = 0x8100;
pub const GLOBAL_CTL: usize = TOP;
pub const GLOBAL_STATUS: usize = TOP + 0x04;
pub const GLOBAL_SIZE: usize = TOP + 0x08;
pub const GLOBAL_CLK: usize = TOP + 0x0C;
pub const GLOBAL_CTL_RT_EN: u32 = 1;

/// Mixer 0's blender: its display range (0x01280000) and the blender at 0x1000 in it.
pub const BLD: usize = 0x28_0000 + 0x1000;
pub const BLD_PIPE_CTL: usize = BLD;
pub const fn bld_fcolor(pipe: usize) -> usize { BLD + 0x04 + 0x10 * pipe }
pub const fn bld_insize(pipe: usize) -> usize { BLD + 0x08 + 0x10 * pipe }
pub const fn bld_coord(pipe: usize) -> usize { BLD + 0x0C + 0x10 * pipe }
pub const BLD_ROUTE: usize = BLD + 0x80;
pub const BLD_PREMULTIPLY: usize = BLD + 0x84;
pub const BLD_BKCOLOR: usize = BLD + 0x88;
pub const BLD_OUTSIZE: usize = BLD + 0x8C;
pub const fn bld_mode(pipe: usize) -> usize { BLD + 0x90 + 0x04 * pipe }
pub const BLD_OUTCTL: usize = BLD + 0xFC;
pub const PIPE_FILL_0: u32 = 1; // pipe 0's fill colour shows where no layer is
pub const fn pipe_enable(pipe: usize) -> u32 { 1 << (8 + pipe) }
pub const BLACK: u32 = 0xFF00_0000;
/// Linux's blend mode for every pipe (`SUN8I_MIXER_BLEND_MODE_DEF`, its meaning undocumented).
pub const BLEND_MODE_DEF: u32 = 0x0301_0301;
pub const OUTCTL_INTERLACED: u32 = 1 << 1;
/// Pipes mixer 0 has: its four ports.
pub const PIPES: usize = 4;

/// The planes (0x01100000): a channel every 0x20000 from 0x1000. UI channel 0 is channel 6.
pub const PLANES: usize = 0x10_0000;
pub const UI0: usize = 6;
pub const fn channel(n: usize) -> usize { PLANES + 0x1000 + 0x2_0000 * n }
/// A UI channel's overlay 0 and the channel's own registers.
pub const fn ui_attr(ch: usize) -> usize { ch }
pub const fn ui_size(ch: usize) -> usize { ch + 0x04 }
pub const fn ui_coord(ch: usize) -> usize { ch + 0x08 }
pub const fn ui_pitch(ch: usize) -> usize { ch + 0x0C }
pub const fn ui_top_laddr(ch: usize) -> usize { ch + 0x10 }
pub const fn ui_top_haddr(ch: usize) -> usize { ch + 0x80 }
pub const fn ui_ovl_size(ch: usize) -> usize { ch + 0x88 }
/// A channel's scaler (DE33: every channel has a VI-style one, at 0x4000 into the channel's 0x20000), its control first.
pub const fn scaler(n: usize) -> usize { PLANES + 0x4000 + 0x2_0000 * n }
pub const ATTR_EN: u32 = 1;
pub const ATTR_ALPHA_LAYER: u32 = 1 << 1; // the layer's alpha, not the pixels': the X byte of XRGB8888 is 0 here
pub const FMT_XRGB8888: u32 = 4;
pub const fn attr(format: u32) -> u32 { 0xFF << 24 | format << 8 | ATTR_ALPHA_LAYER | ATTR_EN }
/// The blender routes pipe 0 to port slot 1, which PORT02CHN_MIXER0 maps to UI channel 0.
pub const UI0_SLOT: u32 = 1;

/// Width and height as the DE's size registers take them: each minus one, height in the high half.
pub const fn size(width: u16, height: u16) -> u32 { (height as u32 - 1) << 16 | (width as u32 - 1) }

/// Mixer 0 out of reset, clocked, and its planes mapped (the DE's own clock and reset, gated by init in the CCU, are
/// already open).
pub fn open<S: Soc>(soc: &mut S) {
    soc.modify32(Block::De, CLK_RESET, 1, 1);
    soc.modify32(Block::De, CLK_MOD_GATE, 1, 1);
    soc.modify32(Block::De, CLK_BUS_GATE, 1, 1);
    soc.write32(Block::De, CHN2CORE, CHN2CORE_MIXER0);
    soc.write32(Block::De, PORT02CHN, PORT02CHN_MIXER0);
}

/// Mixer 0 running at `width`x`height`, black behind every pipe, no pipe on yet (Linux's `sun8i_mixer_init` and
/// `_mode_set`).
pub fn mixer<S: Soc>(soc: &mut S, width: u16, height: u16) {
    soc.write32(Block::De, GLOBAL_CTL, GLOBAL_CTL_RT_EN);
    soc.write32(Block::De, GLOBAL_CLK, 1);
    soc.write32(Block::De, BLD_BKCOLOR, BLACK);
    soc.write32(Block::De, BLD_PIPE_CTL, PIPE_FILL_0);
    soc.write32(Block::De, bld_fcolor(0), BLACK);
    for pipe in 0..PIPES { soc.write32(Block::De, bld_mode(pipe), BLEND_MODE_DEF); }
    soc.write32(Block::De, BLD_PREMULTIPLY, 0);
    soc.write32(Block::De, GLOBAL_SIZE, size(width, height));
    soc.write32(Block::De, BLD_OUTSIZE, size(width, height));
    soc.modify32(Block::De, BLD_OUTCTL, OUTCTL_INTERLACED, 0);
}

/// UI channel 0's overlay 0 scanning `width`x`height` XRGB8888 pixels, `pitch` bytes a row, from `address` (below
/// 4 GiB), unscaled, then blended alone on pipe 0 (Linux's `sun8i_ui_layer_update_*`, `sun8i_vi_scaler_enable` and
/// `sun8i_mixer_commit`).
pub fn layer<S: Soc>(soc: &mut S, width: u16, height: u16, pitch: u32, address: u32) {
    let ch = channel(UI0);
    soc.write32(Block::De, scaler(UI0), 0);
    soc.write32(Block::De, ui_size(ch), size(width, height));
    soc.write32(Block::De, ui_coord(ch), 0);
    soc.write32(Block::De, ui_ovl_size(ch), size(width, height));
    soc.write32(Block::De, ui_pitch(ch), pitch);
    soc.write32(Block::De, ui_top_haddr(ch), 0);
    soc.write32(Block::De, ui_top_laddr(ch), address);
    soc.write32(Block::De, ui_attr(ch), attr(FMT_XRGB8888));
    soc.write32(Block::De, bld_coord(0), 0);
    soc.write32(Block::De, bld_insize(0), size(width, height));
    soc.write32(Block::De, BLD_ROUTE, UI0_SLOT);
    soc.write32(Block::De, BLD_PIPE_CTL, pipe_enable(0) | PIPE_FILL_0);
}

/// The plane off: pipe 0 shows its black fill.
pub fn hide<S: Soc>(soc: &mut S) {
    soc.write32(Block::De, ui_attr(channel(UI0)), 0);
    soc.write32(Block::De, BLD_PIPE_CTL, PIPE_FILL_0);
}
