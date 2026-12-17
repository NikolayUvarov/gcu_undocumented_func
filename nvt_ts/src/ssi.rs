//! The JLQ JR510's SPI controller (`jlq,jlq-spi`, a Synopsys SSI as JLQ's spi-jlq.c drives it) with its chip select on a
//! GPIO of the AP's GPIO block (`jlq,jr510-gpio`), as Xiaomi's frost tree wires the touch panel: ssi1 at 0x34102000,
//! `cs-gpios = <&gpio 65 0>`, the panel's interrupt on GPIO 9. Mode 0, 8-bit frames, transmit and receive together, a
//! byte at a time by polling (spi-jlq.c's PIO path); the select is held low for a whole transfer. The GPIO block's
//! registers take a write-enable mask in their upper half, so a write changes only the pins it names. No `mind` here:
//! tests/nvt_ts_host.rs.
#![allow(dead_code)]

pub const CTRL0: usize = 0x00;
pub const CTRL1: usize = 0x04;
pub const EN: usize = 0x08;
pub const SE: usize = 0x10;
pub const BAUD: usize = 0x14;
pub const TXFTL: usize = 0x18;
pub const RXFTL: usize = 0x1C;
pub const STS: usize = 0x28;
pub const IE: usize = 0x2C;
pub const DMAC: usize = 0x4C;
pub const DATA: usize = 0x60;
/// The registers' span the driver uses.
pub const SPAN: usize = DATA + 4;
pub const STS_BUSY: u32 = 1 << 0;
pub const STS_TFNF: u32 = 1 << 1;
pub const STS_RFNE: u32 = 1 << 3;
/// CTRL0: 8-bit frames (DFS = bits - 1), transmit and receive (TMOD 0), Motorola SPI, mode 0.
pub const CTRL0_SPI_8BIT: u32 = 8 - 1;

/// The GPIO block's output, direction and input registers of GPIO n (pinctrl-jlq.h).
pub const fn gpio_dr(n: u8) -> usize { (n as usize / 16) * 4 }
pub const fn gpio_ddr(n: u8) -> usize { 0x40 + (n as usize / 16) * 4 }
pub const fn gpio_ext(n: u8) -> usize { 0x80 + (n as usize / 32) * 4 }
/// The GPIO block's span the driver may touch for GPIO n.
pub const fn gpio_span(n: u8) -> usize { gpio_ext(n) + 4 }

/// Status polls for one byte before a transfer is given up.
const POLLS: u32 = 200_000;

pub const PANEL_TIMES: [usize; 10] = [0, 8_000, 10_000, 16_000, 20_000, 24_000, 27_000, 30_000, 33_000, 45_000];

pub trait Bus {
    fn ssi_read(&mut self, offset: usize) -> u32;
    fn ssi_write(&mut self, offset: usize, value: u32);
    fn gpio_read(&mut self, offset: usize) -> u32;
    fn gpio_write(&mut self, offset: usize, value: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The clock divider for the asked rate is out of the controller's range: (input Hz, asked Hz).
    Rate(u32, u32),
    /// The registers read as zero: the bus clock is gated or the block is held in reset.
    Unclocked,
    /// A register read back other than written: (register, wrote, read).
    Readback(usize, u32, u32),
    /// The select GPIO does not read back as an output driven high.
    Select,
    /// A transfer stalled: the transmit FIFO never had room, or no byte came back, at byte n.
    Stalled(usize),
}

/// The divider for `speed_hz` from `input_hz`, even and at least 2, as spi-jlq.c computes it.
pub fn divider(input_hz: u32, speed_hz: u32) -> Option<u32> {
    if speed_hz == 0 { return None; }
    let div = input_hz / speed_hz;
    if !(2..=65534).contains(&div) { return None; }
    Some(div.div_ceil(2) * 2)
}

pub struct Ssi<B: Bus> { pub bus: B, pub cs: u8, pub divider: u32 }

impl<B: Bus> Ssi<B> {
    /// Configures the controller as spi-jlq.c's hw_init and config do, and the select as an output, high.
    pub fn start(mut bus: B, input_hz: u32, speed_hz: u32, cs: u8) -> Result<Self, Fault> {
        let divider = divider(input_hz, speed_hz).ok_or(Fault::Rate(input_hz, speed_hz))?;
        bus.ssi_write(IE, 0);
        bus.ssi_write(EN, 0);
        bus.ssi_write(CTRL0, CTRL0_SPI_8BIT);
        bus.ssi_write(CTRL1, 0);
        bus.ssi_write(TXFTL, 0);
        bus.ssi_write(RXFTL, 0);
        bus.ssi_write(DMAC, 0);
        bus.ssi_write(BAUD, divider);
        bus.ssi_write(SE, 1);
        for (register, wrote) in [(BAUD, divider), (CTRL0, CTRL0_SPI_8BIT)] {
            let read = bus.ssi_read(register);
            if read == 0 { return Err(Fault::Unclocked); }
            if read & 0xFFFF != wrote { return Err(Fault::Readback(register, wrote, read)); }
        }
        let mut ssi = Ssi { bus, cs, divider };
        ssi.select(false);
        let bit = 1u32 << (cs % 16);
        ssi.bus.gpio_write(gpio_ddr(cs), bit << 16 | bit);
        if ssi.bus.gpio_read(gpio_ddr(cs)) & bit == 0 || ssi.bus.gpio_read(gpio_dr(cs)) & bit == 0 { return Err(Fault::Select); }
        Ok(ssi)
    }

    /// The select, active low.
    fn select(&mut self, active: bool) {
        let bit = 1u32 << (self.cs % 16);
        self.bus.gpio_write(gpio_dr(self.cs), bit << 16 | if active { 0 } else { bit });
    }

    /// GPIO n made an input (its direction bit cleared, the others untouched).
    pub fn input(&mut self, n: u8) { let bit = 1u32 << (n % 16); self.bus.gpio_write(gpio_ddr(n), bit << 16); }

    /// GPIO n's level (an input's line, read through the block's external port).
    pub fn line(&mut self, n: u8) -> bool { self.bus.gpio_read(gpio_ext(n)) & 1 << (n % 32) != 0 }

    /// Frost LV panel only. Bits 0, 1 and 2 name ENP, ENN and RESET respectively.
    pub fn panel_lines(&mut self, now: usize, step: &mut usize) -> Option<[u8; 3]> {
        if now < *PANEL_TIMES.get(*step)? { return None; }
        *step = PANEL_TIMES.partition_point(|&t| t <= now);
        let mut words = [0; 3];
        for (i, n) in [27, 68, 69].into_iter().enumerate() {
            let bit = 1 << (n % 16);
            words[0] |= u8::from(self.bus.gpio_read(gpio_ddr(n)) & bit != 0) << i;
            words[1] |= u8::from(self.bus.gpio_read(gpio_dr(n)) & bit != 0) << i;
            words[2] |= u8::from(self.line(n)) << i;
        }
        Some(words)
    }

    /// Sends `tx` with the select held low; the bytes received at the same time fill `rx` as far as it goes.
    pub fn transfer(&mut self, tx: &[u8], rx: &mut [u8]) -> Result<(), Fault> {
        self.select(true);
        self.bus.ssi_write(EN, 1);
        let result = self.shift(tx, rx);
        self.bus.ssi_write(EN, 0);
        self.select(false);
        result
    }

    fn shift(&mut self, tx: &[u8], rx: &mut [u8]) -> Result<(), Fault> {
        for (i, &byte) in tx.iter().enumerate() {
            if !self.wait(STS_TFNF, true) { return Err(Fault::Stalled(i)); }
            self.bus.ssi_write(DATA, byte as u32);
            if !self.wait(STS_RFNE, true) { return Err(Fault::Stalled(i)); }
            let got = self.bus.ssi_read(DATA) as u8;
            if let Some(slot) = rx.get_mut(i) { *slot = got; }
        }
        if !self.wait(STS_BUSY, false) { return Err(Fault::Stalled(tx.len())); }
        Ok(())
    }

    fn wait(&mut self, bit: u32, set: bool) -> bool {
        (0..POLLS).any(|_| (self.bus.ssi_read(STS) & bit != 0) == set)
    }
}
