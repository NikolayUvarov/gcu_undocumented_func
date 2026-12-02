//! The H5's display engine 2.0, RT-mixer 0 (100004-DRV-0125), as U-Boot leaves it: its UI channel 1's layer 0 scans the
//! GOP's framebuffer, XRGB8888. The driver reads that state and changes one thing, the layer's address, through the
//! mixer's double buffer. Layout from Allwinner's "DE2.0 Spec" v1.0 (2018): the H5's RT-mixer 0 at 0x01100000 (table
//! 3-3), the mixer's map (5.10.4), GLB (5.10.6: not double-buffered) and OVL_UI (5.10.8: double-buffered); Linux's
//! `sun8i_mixer.h` and `sun8i_ui_layer.h` agree, and U-Boot's `sunxi_de2.c` sets the layer this way. Offsets are from
//! the mixer's window (0x01100000).
#![allow(dead_code)] // the layout in full: the host tests use what the driver does not
use crate::soc::{Block, Soc};

/// GLB, the mixer's global registers.
pub const GLB_CTL: usize = 0x000;
pub const GLB_CTL_EN: u32 = 1;
pub const GLB_STS: usize = 0x004;
/// DOUBLE_BUFFER_RDY: writing 1 asks the mixer to load its double-buffered registers at the next frame; the bit clears
/// itself once they are loaded ("self-cleared ... after update", 5.10.6.3).
pub const GLB_DBUFFER: usize = 0x008;
pub const DBUFFER_RDY: u32 = 1;
/// The mixer's output size, each field the size less one (height 28:16, width 12:0).
pub const GLB_SIZE: usize = 0x00C;

/// OVL_UI of channel 1, the first UI channel (OVL_V is channel 0 at 0x2000).
pub const UI1: usize = 0x3000;
/// Layer 0's registers (layer n at 0x20 × n).
pub const UI_ATTR: usize = UI1;
pub const UI_MBSIZE: usize = UI1 + 0x04;
pub const UI_COOR: usize = UI1 + 0x08;
pub const UI_PITCH: usize = UI1 + 0x0C;
pub const UI_TOP_LADD: usize = UI1 + 0x10;
pub const UI_BOT_LADD: usize = UI1 + 0x14;
/// The four layers' address bits 39:32, a byte each (layer 0 in 7:0).
pub const UI_TOP_HADD: usize = UI1 + 0x80;
pub const UI_SIZE: usize = UI1 + 0x88;
pub const ATTR_EN: u32 = 1;
/// The layer's pixel format, bits 12:8.
pub const ATTR_FBFMT_SHIFT: u32 = 8;
pub const ATTR_FBFMT_MASK: u32 = 0x1F << ATTR_FBFMT_SHIFT;
/// XRGB8888: blue first in memory, as the GOP's BGR (the spec's and Linux's format 4).
pub const FBFMT_XRGB8888: u32 = 4;
/// Bit 23: separate top and bottom field addresses, for interlaced output only.
pub const ATTR_TOP_BOTTOM: u32 = 1 << 23;

/// A size register's value: each field the size less one.
pub const fn size(width: u32, height: u32) -> u32 { (height - 1) << 16 | (width - 1) }

/// UI channel 1's layer 0 as the mixer holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer { pub attr: u32, pub size: u32, pub pitch: u32, pub address: u64 }

/// Whether the mixer runs, and its output size register.
pub fn mixer<S: Soc>(soc: &mut S) -> (bool, u32) {
    (soc.read32(Block::De2Mixer, GLB_CTL) & GLB_CTL_EN != 0, soc.read32(Block::De2Mixer, GLB_SIZE))
}

/// The layer: its attributes, size, pitch and the 40-bit address of its top field.
pub fn layer<S: Soc>(soc: &mut S) -> Layer {
    let high = (soc.read32(Block::De2Mixer, UI_TOP_HADD) & 0xFF) as u64;
    Layer { attr: soc.read32(Block::De2Mixer, UI_ATTR), size: soc.read32(Block::De2Mixer, UI_MBSIZE),
            pitch: soc.read32(Block::De2Mixer, UI_PITCH), address: high << 32 | soc.read32(Block::De2Mixer, UI_TOP_LADD) as u64 }
}

/// Whether a load asked for has not happened yet.
pub fn pending<S: Soc>(soc: &mut S) -> bool { soc.read32(Block::De2Mixer, GLB_DBUFFER) & DBUFFER_RDY != 0 }

/// The layer pointed at `address` (below 4 GiB, so the high byte stays 0) from the next frame: the address into its
/// double-buffered register, then the load asked for.
pub fn point<S: Soc>(soc: &mut S, address: u32) {
    soc.write32(Block::De2Mixer, UI_TOP_LADD, address);
    soc.write32(Block::De2Mixer, GLB_DBUFFER, DBUFFER_RDY);
}
