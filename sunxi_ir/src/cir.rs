//! The Allwinner CIR receiver of the A31 family, the H5's R_CIR-RX (H5 manual v1.0, 9.4): its setup (the sample clock,
//! the noise and idle thresholds, the receiver's polarity) and its RX FIFO of run-length samples, drained into levels.
//! Its bus clock, reset, module clock and pin are not in its registers: init opens them (`H5_OPEN`, the request in
//! 100004-DRV-0124). No `mind` here, so the host tests drive it against a model (tests/sunxi_ir_host.rs).
#![allow(dead_code)] // the hardware's full layout: init's request and the host tests use what the driver does not

/// The CIR's registers, by offset into its page.
pub trait Bus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    /// One byte popped from CIR_RXFIFO (a byte access, as the FIFO is a byte wide).
    fn pop(&mut self) -> u8;
}

pub const CTL: usize = 0x00;
pub const RXCTL: usize = 0x10;
pub const RXFIFO: usize = 0x20;
pub const RXINT: usize = 0x2C;
pub const RXSTA: usize = 0x30;
pub const CONFIG: usize = 0x34;
/// The bytes of the page the driver reaches: the CIR's registers alone, none of its page's other blocks.
pub const SPAN: usize = CONFIG + 4;

// CIR_CTL: CIR mode (bits 5:4 = 11), the receiver's enable, the global enable (off flushes the FIFO).
pub const GEN: u32 = 1 << 0;
pub const RXEN: u32 = 1 << 1;
pub const CIR_MODE: u32 = 3 << 4;
// CIR_RXCTL: the receiver's input inverted (its reset value), so a burst of the carrier reads as 1.
pub const RPPI: u32 = 1 << 2;
// CIR_RXSTA: overrun, packet end and FIFO available, each cleared by writing it; busy; the bytes in the FIFO.
pub const ROI: u32 = 1 << 0;
pub const RPE: u32 = 1 << 1;
pub const RA: u32 = 1 << 4;
pub const BUSY: u32 = 1 << 7;
pub const STATUS_FLAGS: u32 = ROI | RPE | RA;
pub const fn rac(status: u32) -> usize { (status >> 8 & 0x7F) as usize }
/// The FIFO's depth.
pub const FIFO: usize = 64;
// CIR_CONFIG's reset value; CIR_RXCTL's.
pub const CONFIG_RESET: u32 = 0x0000_1828;
pub const RXCTL_RESET: u32 = RPPI;
// A FIFO byte: bit 7 the level (1: a burst), bits 6:0 its length in samples less one; a longer level takes more bytes.
pub const LEVEL: u8 = 0x80;
pub const RUN_MAX: u32 = 128;

/// CIR_CONFIG: the sample clock select (SCS2 in bit 24, SCS in bits 1:0), the noise threshold NTHR (bits 7:2, in samples),
/// the idle threshold ITHR (bits 15:8, in 128 samples less one); the active threshold ATHR and ATHC left 0.
pub const fn config(scs: u32, nthr: u32, ithr: u32) -> u32 { (scs >> 2 & 1) << 24 | (ithr & 0xFF) << 8 | (nthr & 0x3F) << 2 | (scs & 3) }

/// A pulse of this many samples or fewer is noise the receiver drops (Linux's sunxi-cir writes the same).
pub const NOISE_SAMPLES: u32 = 1;
/// A level held this long ends a packet: past the longest level inside a frame (NEC's 9 ms leader), well before a
/// held key's next frame, so the gaps between them do not fill the FIFO.
pub const IDLE_US: u64 = 20_000;
/// The sample periods taken: fine enough for RC-6's 444 µs half-bit, coarse enough that a long level takes few bytes.
pub const MIN_SAMPLE_NS: u64 = 7_500;
pub const MAX_SAMPLE_NS: u64 = 30_000;
/// The module clock assumed when init names none: 24 MHz / 3, Linux's rate for this block.
pub const DEFAULT_CLOCK_HZ: u32 = 8_000_000;

/// The sample clock the driver chose from the module clock, and the thresholds in its samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing { pub clock_hz: u32, pub scs: u32, pub divider: u32, pub ithr: u32 }

impl Timing {
    /// The first of ir_clk/64, /128, /256, /512 whose period is MIN_SAMPLE_NS or longer; None when none is under
    /// MAX_SAMPLE_NS (the 32 kHz oscillator: 2 ms a sample).
    pub fn for_clock(clock_hz: u32) -> Option<Timing> {
        if clock_hz == 0 { return None; }
        let (scs, divider) = [(0u32, 64u32), (1, 128), (2, 256), (3, 512)].into_iter().find(|&(_, d)| d as u64 * 1_000_000_000 / clock_hz as u64 >= MIN_SAMPLE_NS)?;
        let sample_ns = divider as u64 * 1_000_000_000 / clock_hz as u64;
        if sample_ns > MAX_SAMPLE_NS { return None; }
        // (ITHR + 1) * 128 samples at least IDLE_US.
        let per_step = 128 * divider as u64;
        let steps = (IDLE_US * clock_hz as u64).div_ceil(per_step * 1_000_000);
        Some(Timing { clock_hz, scs, divider, ithr: (steps.max(1) - 1).min(255) as u32 })
    }
    /// CIR_CONFIG's value.
    pub fn config(&self) -> u32 { config(self.scs, NOISE_SAMPLES, self.ithr) }
    /// `samples` in µs.
    pub fn micros(&self, samples: u64) -> u32 { (samples * self.divider as u64 * 1_000_000 / self.clock_hz as u64).min(u32::MAX as u64) as u32 }
    /// The sample period in ns.
    pub fn sample_ns(&self) -> u64 { self.divider as u64 * 1_000_000_000 / self.clock_hz as u64 }
    /// How long a level must last for the receiver to call the packet ended, in µs.
    pub fn idle_us(&self) -> u32 { self.micros((self.ithr as u64 + 1) * 128) }
}

/// The R_PRCM's IR module clock register (+0x54) as init wrote it: its rate, or None when gated or of an unknown source.
/// Bits 25:24 the source (0 the 32 kHz oscillator, 1 the 24 MHz one), 17:16 P (divide by 2^P), 3:0 M (divide by M + 1),
/// 31 the gate (Linux's ccu-sun8i-r.c; the H5 manual does not describe the R_PRCM).
pub fn module_clock_hz(register: u32) -> Option<u32> {
    if register & 1 << 31 == 0 { return None; }
    let parent = match register >> 24 & 3 { 0 => 32_768, 1 => 24_000_000, _ => return None };
    Some(parent / ((register & 0xF) + 1) >> (register >> 16 & 3))
}

/// Why the receiver did not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// CIR_CONFIG read back as zero: the block's bus clock is gated or its reset held.
    Unclocked,
    /// CIR_CONFIG read back as another value than written.
    Readback { wrote: u32, read: u32 },
}

/// What the FIFO gave: a level's run in samples, or the place where an overrun lost bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run { Level { mark: bool, samples: u32 }, Lost }

/// What one drain of the FIFO found besides its bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drained { pub bytes: usize, pub overrun: bool, pub packet_end: bool, pub busy: bool }

pub struct Cir<B: Bus> { pub bus: B, pub timing: Timing }

impl<B: Bus> Cir<B> {
    /// Stops the receiver (which flushes its FIFO), sets its sample clock, thresholds and polarity, clears its flags
    /// with no interrupt enabled (it is polled), then starts it in CIR mode.
    pub fn start(mut bus: B, timing: Timing) -> Result<Self, Fault> {
        bus.write(CTL, 0);
        bus.write(CTL, CIR_MODE);
        let wrote = timing.config();
        bus.write(CONFIG, wrote);
        let read = bus.read(CONFIG);
        if read != wrote { return Err(if read == 0 { Fault::Unclocked } else { Fault::Readback { wrote, read } }); }
        bus.write(RXCTL, RPPI);
        bus.write(RXINT, 0);
        bus.write(RXSTA, STATUS_FLAGS);
        bus.write(CTL, CIR_MODE | RXEN | GEN);
        Ok(Cir { bus, timing })
    }

    /// Every byte in the FIFO, oldest first, to `each`, and where an overrun lost bytes; then the flags it saw cleared.
    pub fn drain(&mut self, each: &mut impl FnMut(Run)) -> Drained {
        let mut drained = Drained::default();
        let mut seen = 0;
        // A few rounds: bytes that arrive while it reads are taken too, but a stuck count cannot hold it.
        for round in 0..4 {
            let status = self.bus.read(RXSTA);
            seen |= status & STATUS_FLAGS;
            drained.busy = status & BUSY != 0;
            // A full FIFO keeps its oldest bytes: an overrun seen first is after them, one seen later before these.
            let lost = status & ROI != 0 && !drained.overrun;
            if lost && round > 0 { each(Run::Lost); drained.overrun = true; }
            let count = rac(status).min(FIFO);
            for _ in 0..count {
                let byte = self.bus.pop();
                each(Run::Level { mark: byte & LEVEL != 0, samples: (byte & !LEVEL) as u32 + 1 });
            }
            if lost && round == 0 { each(Run::Lost); drained.overrun = true; }
            drained.bytes += count;
            if count == 0 { break; }
        }
        if seen != 0 { self.bus.write(RXSTA, seen); }
        drained.packet_end = seen & RPE != 0;
        drained
    }

    /// The receiver stopped; its FIFO flushed.
    pub fn stop(&mut self) { self.bus.write(CTL, 0); }
}

/// Which node one of init's writes goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block { RCcu, RPins }

/// The H5's nodes those writes go to, by their compatible strings (sunxi-h3-h5.dtsi).
pub const H5_R_CCU: &[u8] = b"allwinner,sun8i-h3-r-ccu";
pub const H5_R_PINS: &[u8] = b"allwinner,sun8i-h3-r-pinctrl";
/// The CIR nodes this driver serves, by the first compatible string: the H5's tree names its CIR only by the A31's.
pub const CIR: [&str; 4] = ["allwinner,sun6i-a31-ir", "allwinner,sun50i-a64-ir", "allwinner,sun50i-h6-ir", "allwinner,sun50i-h616-ir"];

/// What init writes before it lends the CIR's page, in this order (block, byte offset in the node's range 0, mask,
/// value): the CIR's APB0 reset deasserted and its bus clock (R_PRCM +0xB0 and +0x28, bit 1 each); its module clock from
/// the 24 MHz oscillator divided by 3, 8 MHz, set while gated, then ungated (+0x54); PL11 as S_CIR_RX (PL_CFG1 bits
/// 14:12 = 2) with its pull-up (PL_PULL0 bits 23:22 = 1), so a header with no receiver plugged in reads idle.
pub const H5_OPEN: [(Block, usize, u32, u32); 6] = [
    (Block::RCcu, 0xB0, 1 << 1, 1 << 1),
    (Block::RCcu, 0x28, 1 << 1, 1 << 1),
    (Block::RCcu, 0x54, 3 << 24 | 3 << 16 | 0xF, 1 << 24 | 2),
    (Block::RCcu, 0x54, 1 << 31, 1 << 31),
    (Block::RPins, 0x04, 7 << 12, 2 << 12),
    (Block::RPins, 0x1C, 3 << 22, 1 << 22),
];
/// The register init reads back for the driver's `clock=` argument: the IR module clock.
pub const H5_IR_CLOCK: (Block, usize) = (Block::RCcu, 0x54);
/// What init writes to stop the block for good (none is needed before a restart: the driver stops and flushes it first).
pub const H5_CLOSE: [(Block, usize, u32, u32); 3] = [(Block::RCcu, 0x54, 1 << 31, 0), (Block::RCcu, 0x28, 1 << 1, 0), (Block::RCcu, 0xB0, 1 << 1, 0)];
