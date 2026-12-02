//! What init opens for the display before it starts sunxi_display (100004-DRV-0122's request to KRN): the H616 CCU's
//! video PLL, the clocks, gates and resets of the DE, TCON TOP, TCON TV 0, the HDMI and its HDCP part, and the
//! system controller's SRAM C handed to the DE, each a masked write the kernel makes for init (NODE_UPDATE, as
//! 100004-KRN-0305 does for the EMAC). The driver writes none of these: the CCU's and the syscon's pages are not lent.
//! From Linux's `ccu-sun50i-h616.c` (offsets, fields, parents) and `sunxi_sram.c` (SRAM C's bit); the rates are the
//! driver's choice: 148.5 MHz for 1920x1080 at 60 Hz, and the DE at the 600 MHz Linux sets for its mixer.
#![allow(dead_code)] // the request's table: the host tests check it, KRN copies it

/// The node a write goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Node { Ccu, Syscon }

/// A masked write: the bits of `mask` set to `value`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write { pub node: Node, pub offset: usize, pub mask: u32, pub value: u32 }
const fn ccu(offset: usize, mask: u32, value: u32) -> Write { Write { node: Node::Ccu, offset, mask, value } }

pub const PLL_VIDEO0: usize = 0x040;
pub const PLL_ENABLE: u32 = 1 << 31;
pub const PLL_LOCK_ENABLE: u32 = 1 << 29;
pub const PLL_LOCK: u32 = 1 << 28;
pub const PLL_OUTPUT_ENABLE: u32 = 1 << 27;
pub const DE_CLK: usize = 0x600;
pub const DE_BGR: usize = 0x60C;
pub const HDMI_CLK: usize = 0xB00;
pub const HDMI_SLOW_CLK: usize = 0xB04;
pub const HDMI_CEC_CLK: usize = 0xB10;
pub const HDMI_BGR: usize = 0xB1C;
pub const TCON_TOP_BGR: usize = 0xB5C;
pub const TCON_TV0_CLK: usize = 0xB80;
pub const TCON_TV_BGR: usize = 0xB9C;
pub const HDCP_CLK: usize = 0xC40;
pub const HDCP_BGR: usize = 0xC4C;
/// The system controller's SRAM C control: bit 24 clear maps SRAM C to the DE, set to the CPU (`sun50i_a64_sram_c`).
pub const SRAM_CTRL1: usize = 0x04;
pub const SRAM_C_TO_CPU: u32 = 1 << 24;

const GATE: u32 = 1 << 31;
const BUS_GATE: u32 = 1;
const RESET: u32 = 1 << 16;

/// PLL_VIDEO0 at N = 99 and M = 2: 24 MHz x 99 / 2 = 1188 MHz, its 1x output a quarter of it, 297 MHz.
pub const PLL_VIDEO0_NM: u32 = 98 << 8 | 1 << 1;

/// The writes in order. SRAM C goes to the DE first, as Linux's DE bus claims it before the DE's blocks start. The
/// PLL's factors go in before it is enabled, and init waits for PLL_LOCK before the rest (WAIT_LOCK_AFTER). Every
/// block's module clock is set before its bus gate and reset open.
pub const OPEN: [Write; 14] = [
    Write { node: Node::Syscon, offset: SRAM_CTRL1, mask: SRAM_C_TO_CPU, value: 0 },
    ccu(PLL_VIDEO0, 0xFF << 8 | 0x3, PLL_VIDEO0_NM),
    ccu(PLL_VIDEO0, PLL_ENABLE | PLL_LOCK_ENABLE | PLL_OUTPUT_ENABLE, PLL_ENABLE | PLL_LOCK_ENABLE | PLL_OUTPUT_ENABLE),
    // DE: pll-periph0-2x (1.2 GHz) / 2 = 600 MHz.
    ccu(DE_CLK, GATE | 1 << 24 | 0xF, GATE | 1 << 24 | 1),
    ccu(DE_BGR, RESET | BUS_GATE, RESET | BUS_GATE),
    ccu(TCON_TOP_BGR, RESET | BUS_GATE, RESET | BUS_GATE),
    // TCON TV 0: pll-video0 (297 MHz) / 2 / 1 = 148.5 MHz.
    ccu(TCON_TV0_CLK, GATE | 0x7 << 24 | 0x3 << 8 | 0xF, GATE | 1),
    ccu(TCON_TV_BGR, RESET | BUS_GATE, RESET | BUS_GATE),
    // HDMI: the TMDS clock pll-video0 / 2 = 148.5 MHz, the 24 MHz DDC clock, CEC from the 32 kHz oscillator.
    ccu(HDMI_CLK, GATE | 0x3 << 24 | 0xF, GATE | 1),
    ccu(HDMI_SLOW_CLK, GATE, GATE),
    ccu(HDMI_CEC_CLK, GATE | 1 << 30 | 0x3 << 24, GATE | 1 << 30),
    // HDCP, which the H6's and H616's HDMI nodes list: pll-periph0 (600 MHz) / 2 = 300 MHz.
    ccu(HDCP_CLK, GATE | 0x3 << 24 | 0xF, GATE | 1),
    ccu(HDCP_BGR, RESET | BUS_GATE, RESET | BUS_GATE),
    // The HDMI's bus gate, and both its resets (the controller's and the PHY's, which Linux's trees name either way).
    ccu(HDMI_BGR, RESET | 1 << 17 | BUS_GATE, RESET | 1 << 17 | BUS_GATE),
];
/// init waits for PLL_VIDEO0's lock bit after this many writes of OPEN.
pub const WAIT_LOCK_AFTER: usize = 3;

/// Before the region is cleared or reused, and before a restart: the resets asserted, the DE's first (the only block
/// that reads memory).
pub const STOP: [Write; 3] = [
    ccu(DE_BGR, RESET, 0),
    ccu(TCON_TV_BGR, RESET, 0),
    ccu(HDMI_BGR, RESET | 1 << 17, 0),
];

/// The pixel clock OPEN makes, in kHz: what init passes as `clock=`.
pub const PIXEL_KHZ: u32 = 148_500;

/// PLL_VIDEO0's rate in kHz for a register value, its 4x output (24 MHz x N / M) and its 1x one (a quarter).
pub fn pll_video_khz(reg: u32) -> (u32, u32) {
    let n = ((reg >> 8) & 0xFF) + 1;
    let m = ((reg >> 1) & 1) + 1;
    let four = 24_000 * n / m;
    (four, four / 4)
}

/// A TCON TV clock's rate in kHz: parent pll-video0 1x, 4x, pll-video1 1x or 4x by bits 26:24, divided by M (3:0) + 1
/// and 2^P (9:8). Video PLL 1 is not opened here, so its parents give None.
pub fn tcon_tv_khz(reg: u32, video0: (u32, u32)) -> Option<u32> {
    let parent = match (reg >> 24) & 7 { 0 => video0.1, 1 => video0.0, _ => return None };
    Some(parent / ((reg & 0xF) + 1) / (1 << ((reg >> 8) & 3)))
}

/// The HDMI TMDS clock's rate in kHz: pll-video0 1x or 4x by bits 25:24 (pll-video2's are not opened), divided by M + 1.
pub fn hdmi_khz(reg: u32, video0: (u32, u32)) -> Option<u32> {
    let parent = match (reg >> 24) & 3 { 0 => video0.1, 1 => video0.0, _ => return None };
    Some(parent / ((reg & 0xF) + 1))
}
