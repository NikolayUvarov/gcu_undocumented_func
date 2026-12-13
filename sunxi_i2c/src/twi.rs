//! The Allwinner TWI as Linux's i2c-mv64xxx.c drives `allwinner,sun6i-a31-i2c` (100004-MOB-0006): a byte-wise master
//! whose every step ends with the flag IFLG and a status code, cleared on this variant by writing 1 to it. Polled, each
//! step under a deadline; the bus is idle again after every transfer. The H5's TWI0, the H616's R_I2C and their kin
//! share the layout. No `mind` here: tests/sunxi_i2c_host.rs runs it against a model.
#![allow(dead_code)]

/// The controller's registers, from the start of what was lent, and a clock for the deadlines.
pub trait Regs {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    /// A monotonic clock in nanoseconds.
    fn now_ns(&mut self) -> u64;
}

pub const ADDR: usize = 0x00;
pub const XADDR: usize = 0x04;
pub const DATA: usize = 0x08;
pub const CNTR: usize = 0x0C;
pub const STAT: usize = 0x10;
pub const CCR: usize = 0x14;
pub const SRST: usize = 0x18;
pub const EFR: usize = 0x1C;
pub const LCR: usize = 0x20;
/// The bytes of the controller's range the driver touches.
pub const SPAN: usize = LCR + 4;

pub const A_ACK: u32 = 1 << 2;
pub const IFLG: u32 = 1 << 3;
pub const M_STP: u32 = 1 << 4;
pub const M_STA: u32 = 1 << 5;
pub const BUS_EN: u32 = 1 << 6;
/// LCR's read-only line states.
pub const LCR_SDA: u32 = 1 << 4;
pub const LCR_SCL: u32 = 1 << 5;

// Status codes (the H3 and H6 manuals' TWI_STAT; Linux's MV64XXX_I2C_STATUS_*).
pub const ST_START: u32 = 0x08;
pub const ST_RESTART: u32 = 0x10;
pub const ST_ADDR_W_ACK: u32 = 0x18;
pub const ST_ADDR_W_NACK: u32 = 0x20;
pub const ST_DATA_W_ACK: u32 = 0x28;
pub const ST_DATA_W_NACK: u32 = 0x30;
pub const ST_LOST: u32 = 0x38;
pub const ST_ADDR_R_ACK: u32 = 0x40;
pub const ST_ADDR_R_NACK: u32 = 0x48;
pub const ST_DATA_R_ACK: u32 = 0x50;
pub const ST_DATA_R_NACK: u32 = 0x58;
pub const ST_IDLE: u32 = 0xF8;

/// The TWI's input clock on these SoCs: APB2 (H5) or R_APB2 (H616) from the 24 MHz oscillator, as U-Boot leaves it.
pub const INPUT_HZ: u32 = 24_000_000;
/// Each step's deadline: a byte at 100 kHz takes 90 us; a device may stretch the clock.
pub const STEP_NS: u64 = 10_000_000;
/// The longest transfer one request may ask, each way (i2c.wit's `bytes<32>`).
pub const MAX: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No device acknowledged the address.
    AddressNack,
    /// The device refused a byte written.
    DataNack,
    /// Another master took the bus.
    Arbitration,
    /// A step did not end within STEP_NS.
    Timeout,
    /// A status the protocol does not allow at that step: (status).
    Bus(u32),
}

/// CCR's M and N for `hz`: the manuals' F = INPUT_HZ / (2^N * (M + 1) * 10), the fastest not above `hz`.
pub fn divider(hz: u32) -> (u32, u32) {
    let hz = hz.max(1);
    for n in 0..8u32 {
        for m in 0..16u32 {
            if rate(m, n) <= hz { return (m, n); }
        }
    }
    (15, 7)
}

/// The rate that M and N give.
pub fn rate(m: u32, n: u32) -> u32 { INPUT_HZ / ((1 << n) * (m + 1) * 10) }

pub struct Twi<R: Regs> {
    pub regs: R,
    /// Where the controller's registers start in what was lent (the node's address within its page).
    pub at: usize,
    pub hz: u32,
}

impl<R: Regs> Twi<R> {
    /// Resets the controller and sets its clock: the bus enabled and idle.
    pub fn new(regs: R, at: usize, hz: u32) -> Self {
        let mut twi = Twi { regs, at, hz };
        twi.reset();
        twi
    }

    fn rd(&mut self, offset: usize) -> u32 { let at = self.at; self.regs.read(at + offset) }
    fn wr(&mut self, offset: usize, value: u32) { let at = self.at; self.regs.write(at + offset, value) }

    /// A soft reset, the clock set for `hz`, the bus enabled with no flag pending.
    pub fn reset(&mut self) {
        self.wr(SRST, 1);
        let deadline = self.regs.now_ns() + STEP_NS;
        while self.rd(SRST) & 1 != 0 && self.regs.now_ns() < deadline {}
        let (m, n) = divider(self.hz);
        self.wr(CCR, m << 3 | n);
        self.wr(EFR, 0);
        self.wr(CNTR, BUS_EN);
        self.hz = rate(m, n);
    }

    /// The line states LCR reads: (SDA high, SCL high).
    pub fn lines(&mut self) -> (bool, bool) { let l = self.rd(LCR); (l & LCR_SDA != 0, l & LCR_SCL != 0) }

    /// The status the controller shows now.
    pub fn status(&mut self) -> u32 { self.rd(STAT) & 0xFF }

    // Waits for IFLG; the status then.
    fn step(&mut self) -> Result<u32, Fault> {
        let deadline = self.regs.now_ns() + STEP_NS;
        loop {
            if self.rd(CNTR) & IFLG != 0 { return Ok(self.status()); }
            if self.regs.now_ns() >= deadline { return Err(Fault::Timeout); }
        }
    }

    // A START (or a repeated START, which also clears the pending flag), then the address byte with `read`.
    fn address(&mut self, address: u8, read: bool, again: bool) -> Result<(), Fault> {
        self.wr(CNTR, BUS_EN | M_STA | IFLG);
        match self.step()? {
            ST_START => {}
            ST_RESTART if again => {}
            ST_LOST => return Err(Fault::Arbitration),
            other => return Err(Fault::Bus(other)),
        }
        self.wr(DATA, (address as u32) << 1 | read as u32);
        self.wr(CNTR, BUS_EN | IFLG);
        match self.step()? {
            ST_ADDR_W_ACK if !read => Ok(()),
            ST_ADDR_R_ACK if read => Ok(()),
            ST_ADDR_W_NACK | ST_ADDR_R_NACK => Err(Fault::AddressNack),
            ST_LOST => Err(Fault::Arbitration),
            other => Err(Fault::Bus(other)),
        }
    }

    // A STOP, and the controller back to idle.
    fn stop(&mut self) -> Result<(), Fault> {
        self.wr(CNTR, BUS_EN | M_STP | IFLG);
        let deadline = self.regs.now_ns() + STEP_NS;
        loop {
            if self.rd(CNTR) & M_STP == 0 && self.status() == ST_IDLE { return Ok(()); }
            if self.regs.now_ns() >= deadline { return Err(Fault::Timeout); }
        }
    }

    fn run(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        let mut started = false;
        if !write.is_empty() || read.is_empty() {
            self.address(address, false, false)?;
            started = true;
            for &byte in write {
                self.wr(DATA, byte as u32);
                self.wr(CNTR, BUS_EN | IFLG);
                match self.step()? {
                    ST_DATA_W_ACK => {}
                    ST_DATA_W_NACK => return Err(Fault::DataNack),
                    ST_LOST => return Err(Fault::Arbitration),
                    other => return Err(Fault::Bus(other)),
                }
            }
        }
        if !read.is_empty() {
            self.address(address, true, started)?;
            let last = read.len() - 1;
            for (i, byte) in read.iter_mut().enumerate() {
                self.wr(CNTR, BUS_EN | IFLG | if i < last { A_ACK } else { 0 });
                match self.step()? {
                    ST_DATA_R_ACK if i < last => {}
                    ST_DATA_R_NACK if i == last => {}
                    ST_LOST => return Err(Fault::Arbitration),
                    other => return Err(Fault::Bus(other)),
                }
                *byte = self.rd(DATA) as u8;
            }
        }
        Ok(())
    }

    /// One transaction: START, `write`, then a repeated START and `read` when it is not empty, then STOP. Both empty is
    /// a probe (the address written alone). The bus is idle after it: on a timeout, a status out of turn or a STOP
    /// that does not end, the controller is reset.
    pub fn transfer(&mut self, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
        let result = self.run(address, write, read);
        let stopped = self.stop();
        if matches!(result, Err(Fault::Timeout | Fault::Bus(_))) || stopped.is_err() { self.reset(); }
        result.and(stopped)
    }

    /// Whether a device answers at `address`, as i2cdetect's default asks: a byte read at 0x30-0x37 and 0x50-0x5F
    /// (where a quick write could change an EEPROM's or a write-protect chip's state), the address written alone
    /// elsewhere.
    pub fn probe(&mut self, address: u8) -> Result<bool, Fault> {
        let mut one = [0u8; 1];
        let read: &mut [u8] = if reads_to_probe(address) { &mut one } else { &mut [] };
        match self.transfer(address, &[], read) {
            Ok(()) => Ok(true),
            Err(Fault::AddressNack) => Ok(false),
            Err(e) => Err(e),
        }
    }
}

/// The addresses i2cdetect's default probes with a byte read rather than a quick write.
pub fn reads_to_probe(address: u8) -> bool { (0x30..=0x37).contains(&address) || (0x50..=0x5F).contains(&address) }
