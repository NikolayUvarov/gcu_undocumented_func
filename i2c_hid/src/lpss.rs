//! An Intel LPSS (Serial IO) function's private registers after its DesignWare I2C block (100006-DRV-0159): the block
//! at BAR0 + 0, the private registers at BAR0 + 0x200. The function's reset is let go (0 then the function's two bits
//! and the DMA's) before the block is touched, as Linux's intel-lpss does; the capabilities word names the function's
//! kind (I2C 0, UART 1, SPI 2) and whether it has its own DMA. Only register facts are taken from Linux's
//! drivers/mfd/intel-lpss.c (v6.12, GPL-2.0). No `mind` here: tests/i2c_hid_host.rs.
#![allow(dead_code)]

pub const PRIV: usize = 0x200;
pub const RESETS: usize = PRIV + 0x04;
pub const RESETS_FUNC: u32 = 0x3;
pub const RESETS_IDMA: u32 = 1 << 2;
pub const ACTIVE_LTR: usize = PRIV + 0x10;
pub const IDLE_LTR: usize = PRIV + 0x14;
pub const CAPS: usize = PRIV + 0xFC;
pub const CAPS_NO_IDMA: u32 = 1 << 8;
/// The registers the driver touches: the block's and the private ones up to the capabilities word.
pub const SPAN: usize = CAPS + 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { I2c, Uart, Spi, Other(u8) }

/// The capabilities word: the function's kind and whether it has its own DMA.
pub fn kind(caps: u32) -> (Kind, bool) {
    let kind = match (caps >> 4) & 0xF { 0 => Kind::I2c, 1 => Kind::Uart, 2 => Kind::Spi, n => Kind::Other(n as u8) };
    (kind, caps & CAPS_NO_IDMA == 0)
}

/// What the function's registers read before anything is written: all ones when it does not decode (not in D0, or its
/// memory decoding off), else the resets word as the firmware left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found { NotDecoding, Reset(u32) }

pub trait Regs { fn read(&mut self, offset: usize) -> u32; fn write(&mut self, offset: usize, value: u32); }

/// The function out of reset: its resets word read, written 0, then the function's and the DMA's bits.
pub fn start(regs: &mut impl Regs) -> Found {
    let caps = regs.read(CAPS);
    let resets = regs.read(RESETS);
    if caps == u32::MAX && resets == u32::MAX { return Found::NotDecoding; }
    regs.write(RESETS, 0);
    regs.write(RESETS, RESETS_FUNC | RESETS_IDMA);
    Found::Reset(resets)
}
