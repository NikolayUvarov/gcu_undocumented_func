// What init writes before it starts audio_gw on the H5's internal codec (100004-KRN-0316, for DRV's 100004-DRV-0123):
// the CCU's audio PLL, the codec's and the DMA engine's clocks and resets, and the analog part through AC_PR_CFG, each
// a masked write the kernel makes (NODE_UPDATE). init's copy of audio_gw/src/sunxi_codec.rs's `init` tables, which
// tests/sunxi_setup_host.rs keeps equal to the driver's. Free of init, for the host tests.
#![allow(dead_code)]

/// The nodes, by their compatible strings (sunxi-h3-h5.dtsi).
pub const CODEC: &[u8] = b"allwinner,sun8i-h3-codec";
pub const ANALOG_NODE: &[u8] = b"allwinner,sun8i-h3-codec-analog";
pub const DMA: &[u8] = b"allwinner,sun8i-h3-dma";

// The CCU's registers (H5 manual 4.3.4), by offset in its node.
pub const PLL_AUDIO_CTRL: usize = 0x008;
pub const BUS_GATING0: usize = 0x060;
pub const BUS_GATING2: usize = 0x068;
pub const AC_DIG_CLK: usize = 0x140;
pub const BUS_RESET0: usize = 0x2C0;
pub const BUS_RESET3: usize = 0x2D0;
pub const PLL_ENABLE: u32 = 1 << 31;
pub const PLL_LOCK: u32 = 1 << 28;
const PLL_FIELDS: u32 = 1 << 24 | 0xF << 16 | 0x7F << 8 | 0x1F;
/// PLL_AUDIO at N = 86, P = 4, M = 21: 24.5714 MHz for 48 kHz (the driver's PLL_48K).
pub const PLL_48K: u32 = 3 << 16 | (86 - 1) << 8 | 20;

/// The audio PLL stopped and set, then started (offset, mask, value); init then reads it until PLL_LOCK.
pub const PLL: [(usize, u32, u32); 2] = [(PLL_AUDIO_CTRL, PLL_ENABLE | PLL_FIELDS, PLL_48K), (PLL_AUDIO_CTRL, PLL_ENABLE, PLL_ENABLE)];
/// How often init reads the PLL for its lock, 1 ms apart.
pub const LOCK_READS: usize = 10;
/// After the lock: the codec's module clock, its reset and bus clock; then the DMA engine's reset and bus clock.
pub const OPEN: [(usize, u32, u32); 5] = [
    (AC_DIG_CLK, 1 << 31, 1 << 31),
    (BUS_RESET3, 1, 1),
    (BUS_GATING2, 1, 1),
    (BUS_RESET0, 1 << 6, 1 << 6),
    (BUS_GATING0, 1 << 6, 1 << 6),
];
/// Before a restart: the DMA engine's reset, whose channels run in a circle until stopped, then the codec's.
pub const CLOSE: [(usize, u32, u32); 2] = [(BUS_RESET0, 1 << 6, 0), (BUS_RESET3, 1, 0)];

/// The analog part's registers (address, value): the line-out from both DACs, MIC1 with its bias into both ADCs.
pub const ANALOG: [(u8, u8); 10] = [(0x01, 0x02), (0x02, 0x02), (0x03, 0xF0), (0x09, 0xF8), (0x0A, 0x4C), (0x07, 0x84), (0x0B, 0x4C), (0x0C, 0x40), (0x0D, 0x40), (0x0F, 0xC3)];
pub const AC_PR_RESET: u32 = 1 << 28;
pub const AC_PR_WRITE: u32 = 1 << 24;
/// One analog register through AC_PR_CFG as three masked writes (mask, value): address and data with the write bit
/// clear, then the bit set, then clear. The last read back holds the register in bits 7:0.
pub fn analog_steps(address: u8, value: u8) -> [(u32, u32); 3] {
    let fields = AC_PR_RESET | AC_PR_WRITE | 0x1F << 16 | 0xFF << 8;
    [(fields, AC_PR_RESET | (address as u32 & 0x1F) << 16 | (value as u32) << 8), (AC_PR_WRITE, AC_PR_WRITE), (AC_PR_WRITE, 0)]
}
/// Where the codec's registers start in its page (the node's 0x01C22C00).
pub const IN_PAGE: usize = 0xC00;
