//! The display blocks as the driver reaches them: the H616's five register windows init lends (100004-DRV-0122), and
//! the H5's two for the page flip on U-Boot's mode (100004-DRV-0125), each named by a `Block`, and a clock. No `mind` here, so the host tests drive the driver against a model of the blocks
//! (tests/sunxi_display_host.rs).

/// A window init lends, by its first byte's physical address on the H616.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    /// The display engine 3.3: its clock block, mixer 0's top and blender, and the shared planes (0x01000000, 4 MiB).
    De,
    /// The DesignWare HDMI TX controller (0x06000000, 64 KiB): byte registers, `reg-io-width = <1>`.
    Hdmi,
    /// Allwinner's glue around the HDMI PHY (0x06010000, 64 KiB).
    Phy,
    /// TCON TOP (0x06510000, 4 KiB): which mixer feeds which TCON, which TCON feeds the HDMI, and their clock gates.
    TconTop,
    /// TCON TV 0 (0x06515000, 4 KiB): the timing generator of the HDMI output.
    TconTv,
    /// The H5's display engine 2.0, RT-mixer 0 (0x01100000): its global registers and UI channel 1's layers.
    De2Mixer,
    /// The H5's TCON TV, the tree's `tcon0` (0x01C0C000, 4 KiB): only read, for the line it scans.
    H5Tcon,
}

impl Block {
    /// The window's physical address and the bytes the driver needs of it.
    pub const fn window(self) -> (u64, usize) {
        match self {
            Block::De => (0x0100_0000, 0x2A_0000),
            Block::Hdmi => (0x0600_0000, 0x1_0000),
            Block::Phy => (0x0601_0000, 0x40),
            Block::TconTop => (0x0651_0000, 0x24),
            Block::TconTv => (0x0651_5000, 0x100),
            Block::De2Mixer => (0x0110_0000, 0x3090),
            Block::H5Tcon => (0x01C0_C000, 0x100),
        }
    }
}

/// Register access and time. The HDMI controller's registers are bytes, the others 32-bit words.
pub trait Soc {
    fn read32(&mut self, block: Block, offset: usize) -> u32;
    fn write32(&mut self, block: Block, offset: usize, value: u32);
    /// A byte register of the HDMI controller.
    fn read8(&mut self, offset: usize) -> u8;
    fn write8(&mut self, offset: usize, value: u8);
    fn now_us(&mut self) -> u64;
    fn delay_us(&mut self, us: u32);

    /// Bits `mask` of a word register set to `value`'s.
    fn modify32(&mut self, block: Block, offset: usize, mask: u32, value: u32) {
        let old = self.read32(block, offset);
        self.write32(block, offset, (old & !mask) | (value & mask));
    }
    /// Bits `mask` of an HDMI controller byte set to `value`'s.
    fn modify8(&mut self, offset: usize, mask: u8, value: u8) {
        let old = self.read8(offset);
        self.write8(offset, (old & !mask) | (value & mask));
    }
}
