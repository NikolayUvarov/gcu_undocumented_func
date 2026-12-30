//! The Allwinner SPI controller as Linux's spi-sun6i.c drives `allwinner,sun8i-h3-spi` (the H5's, the H616's; a 64-byte
//! FIFO each way) (100004-MOB-0035): a master whose chip select the driver holds by hand across bursts, each burst an
//! exchange of up to 64 bytes. Polled, each burst under a deadline. No `mind` here: tests/sunxi_spi_host.rs.
#![allow(dead_code)]

/// The controller's registers, from the start of what was lent, and a clock for the deadlines.
pub trait Regs {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    fn read8(&mut self, offset: usize) -> u8;
    fn write8(&mut self, offset: usize, value: u8);
    /// A monotonic clock in nanoseconds.
    fn now_ns(&mut self) -> u64;
}

pub const GCR: usize = 0x04;
pub const TCR: usize = 0x08;
pub const IER: usize = 0x10;
pub const ISR: usize = 0x14;
pub const FCR: usize = 0x18;
pub const FSR: usize = 0x1C;
pub const CCR: usize = 0x24;
pub const MBC: usize = 0x30;
pub const MTC: usize = 0x34;
pub const BCC: usize = 0x38;
pub const TXD: usize = 0x200;
pub const RXD: usize = 0x300;
/// The bytes of the controller's range the driver touches.
pub const SPAN: usize = RXD + 4;

pub const GCR_EN: u32 = 1 << 0;
pub const GCR_MASTER: u32 = 1 << 1;
pub const GCR_TP: u32 = 1 << 7;
pub const GCR_SRST: u32 = 1 << 31;
pub const TCR_CS_SHIFT: u32 = 4;
pub const TCR_CS_MASK: u32 = 3 << TCR_CS_SHIFT;
pub const TCR_SPOL: u32 = 1 << 2;
pub const TCR_CS_MANUAL: u32 = 1 << 6;
pub const TCR_CS_LEVEL: u32 = 1 << 7;
pub const TCR_XCH: u32 = 1 << 31;
pub const ISR_TC: u32 = 1 << 12;
pub const FCR_RF_RST: u32 = 1 << 15;
pub const FCR_TF_RST: u32 = 1 << 31;
pub const CCR_DRS: u32 = 1 << 12;

/// The FIFO's depth each way on the H3's controller and its kin.
pub const FIFO: usize = 64;
/// The module clock init sets: the 24 MHz oscillator, undivided.
pub const INPUT_HZ: u32 = 24_000_000;
/// A burst's deadline: 64 bytes at 1 MHz take 512 us.
pub const BURST_NS: u64 = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A burst did not end within BURST_NS.
    Timeout,
    /// The receive FIFO held another count than the burst's: (count).
    Count(u32),
}

/// CCR for `hz` from INPUT_HZ: CDR2 n, the rate input / (2 * (n + 1)), the fastest not above `hz`.
pub fn divider(hz: u32) -> u32 {
    CCR_DRS | INPUT_HZ.div_ceil(2 * hz.max(1)).saturating_sub(1).min(255)
}

/// The rate a CCR value gives.
pub fn rate(ccr: u32) -> u32 { INPUT_HZ / (2 * ((ccr & 0xFF) + 1)) }

pub struct Spi<R: Regs> {
    pub regs: R,
    /// Where the controller's registers start in what was lent.
    pub at: usize,
    pub hz: u32,
}

impl<R: Regs> Spi<R> {
    /// Resets the controller: master, enabled, mode 0, MSB first, the chip select held high by hand.
    pub fn new(regs: R, at: usize, hz: u32) -> Self {
        let mut spi = Spi { regs, at, hz };
        spi.reset();
        spi
    }

    fn rd(&mut self, offset: usize) -> u32 { let at = self.at; self.regs.read(at + offset) }
    fn wr(&mut self, offset: usize, value: u32) { let at = self.at; self.regs.write(at + offset, value) }

    /// A soft reset; then master, enabled, the clock for `hz`, the chip select up, the FIFOs empty.
    pub fn reset(&mut self) {
        self.wr(GCR, GCR_SRST);
        let deadline = self.regs.now_ns() + BURST_NS;
        while self.rd(GCR) & GCR_SRST != 0 && self.regs.now_ns() < deadline {}
        self.wr(GCR, GCR_EN | GCR_MASTER | GCR_TP);
        let ccr = divider(self.hz);
        self.wr(CCR, ccr);
        self.hz = rate(ccr);
        self.wr(IER, 0);
        self.select(0, false);
        self.wr(FCR, FCR_RF_RST | FCR_TF_RST);
        self.wr(ISR, !0);
    }

    // The chip select `cs` driven by hand: low (asserted) or high.
    fn select(&mut self, cs: u8, asserted: bool) {
        let level = if asserted { 0 } else { TCR_CS_LEVEL };
        self.wr(TCR, TCR_SPOL | TCR_CS_MANUAL | ((cs as u32) << TCR_CS_SHIFT & TCR_CS_MASK) | level);
    }

    // One exchange of `out.len()` bytes (at most FIFO): `out` sent, what came back in `back`.
    fn burst(&mut self, out: &[u8], back: &mut [u8]) -> Result<(), Fault> {
        let n = out.len();
        self.wr(FCR, FCR_RF_RST | FCR_TF_RST);
        self.wr(ISR, !0);
        self.wr(MBC, n as u32);
        self.wr(MTC, n as u32);
        self.wr(BCC, n as u32);
        let at = self.at;
        for &b in out { self.regs.write8(at + TXD, b); }
        let tcr = self.rd(TCR);
        self.wr(TCR, tcr | TCR_XCH);
        let deadline = self.regs.now_ns() + BURST_NS;
        while self.rd(ISR) & ISR_TC == 0 {
            if self.regs.now_ns() >= deadline { return Err(Fault::Timeout); }
        }
        let count = self.rd(FSR) & 0xFF;
        if count as usize != n { return Err(Fault::Count(count)); }
        for b in back.iter_mut() { *b = self.regs.read8(at + RXD); }
        self.wr(ISR, ISR_TC);
        Ok(())
    }

    /// One transaction on chip select `cs`, held low throughout: `write`, then `read.len()` bytes clocked in while zeros
    /// go out. On a fault the chip select goes up and the controller is reset.
    pub fn transfer(&mut self, cs: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        self.select(cs, true);
        let result = self.run(write, read);
        self.select(cs, false);
        if result.is_err() { self.reset(); }
        result
    }

    fn run(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        let total = write.len() + read.len();
        let mut done = 0;
        let mut out = [0u8; FIFO];
        let mut back = [0u8; FIFO];
        while done < total {
            let n = (total - done).min(FIFO);
            for (i, b) in out[..n].iter_mut().enumerate() { *b = write.get(done + i).copied().unwrap_or(0); }
            self.burst(&out[..n], &mut back[..n])?;
            for (i, &b) in back[..n].iter().enumerate() {
                if let Some(slot) = (done + i).checked_sub(write.len()).and_then(|k| read.get_mut(k)) { *slot = b; }
            }
            done += n;
        }
        Ok(())
    }
}
