// The A733's thermal sensors (205-DRV-0153): setup, conversion and calibration of the vendor's 5.15 sunxi_thermal.c for sun60iw2p1, read not copied.
use super::ths::{Bus, Fault};

pub const COMPATIBLE: &str = "allwinner,sun60iw2p1-ths";
pub const SENSORS: usize = 5;
// In the order the board tree's thermal zones name the sensors.
pub const NAMES: [&str; SENSORS] = ["CPU-BIG", "DDR", "NPU", "CPU-LITTLE", "GPU"];
pub const SPAN: usize = 0x100; // the registers used, from the node's start (the node is 0x500 long)

pub const CTRL0: usize = 0x00;
pub const ENABLE: usize = 0x04;
pub const PERIOD: usize = 0x08;
pub const DATA_STATUS: usize = 0x20; // a bit a sensor, set by each new sample, cleared by writing it (read 0x1F under Linux)
pub const FILTER: usize = 0x30;
pub const CALIB: usize = 0xA0; // two sensors a word, 12 bits each at 0 and 16
pub const DATA: usize = 0xC0; // one word a sensor, 12 bits

// As Linux sets it: 20 us acquisition at 24 MHz, ADC 48 cycles, average of 4, a sample each ~5 ms.
pub const CTRL0_VALUE: u32 = 479 << 16 | 47;
pub const FILTER_VALUE: u32 = 1 << 2 | 1;
pub const PERIOD_VALUE: u32 = 28 << 12;
pub const ENABLE_VALUE: u32 = (1 << SENSORS) - 1;
// Linux's order; the status is cleared there and is not read back (on the board it read 0 after the write, 2026-12-16).
pub const SETUP: [(usize, u32); 5] = [(CTRL0, CTRL0_VALUE), (FILTER, FILTER_VALUE), (PERIOD, PERIOD_VALUE), (DATA_STATUS, ENABLE_VALUE), (ENABLE, ENABLE_VALUE)];

/// The SID's calibration bytes: words +0x244, +0x248 and +0x24C (efuse values start at +0x200).
pub const SID_BYTES: usize = 12;

const BREAK: i32 = 1769; // counts above it use the first line, the rest the second
const LINES: [(i32, i32); 2] = [(-2822, -62), (-2835, -59)]; // (offset in counts, m°C a count)
const CALIB_DEFAULT: i32 = 0x800;
const MASK: u32 = 0xFFF;
/// m°C outside this range is no temperature the chip can have: unknown, never acted on.
pub const PLAUSIBLE_MC: (i32, i32) = (-40_000, 150_000);

/// A count in m°C, as the vendor's sun60iw2_calc_temp converts it.
pub fn millicelsius(raw: u32) -> i32 {
    let raw = (raw & MASK) as i32;
    let (offset, scale) = if raw > BREAK { LINES[0] } else { LINES[1] };
    (raw + offset) * scale
}

/// A count that says no conversion was made: the reset value, or every bit set.
pub fn unconverted(raw: u32) -> bool { raw & MASK == 0 || raw & MASK == MASK }

/// A count that converts to a temperature the chip can have.
pub fn plausible(raw: u32) -> bool { !unconverted(raw) && (PLAUSIBLE_MC.0..=PLAUSIBLE_MC.1).contains(&millicelsius(raw)) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calibration {
    /// The 12-bit value written for the sensor.
    Set(u16),
    /// Out of the register's range: the sensor's temperature is unknown.
    OutOfRange(i32),
}

/// The five sensors' factory counts from the SID's three words, unpacked as sun60iw2_ths_calibrate does.
pub fn factory_counts(w: [u32; 3]) -> [u32; SENSORS] {
    [w[0] >> 12, w[0] >> 24 | w[1] << 8, w[1] >> 4, w[1] >> 16, w[1] >> 28 | w[2] << 4].map(|c| c & MASK)
}

/// Calibration values from the SID's twelve bytes; None when the factory temperature (word 0 bits 11:0, 0.1 °C) is 0.
pub fn calibrations(sid: [u8; SID_BYTES]) -> Option<[Calibration; SENSORS]> {
    let w: [u32; 3] = core::array::from_fn(|i| u32::from_le_bytes([sid[4 * i], sid[4 * i + 1], sid[4 * i + 2], sid[4 * i + 3]]));
    let factory = (w[0] & MASK) as i32;
    if factory == 0 { return None; }
    Some(factory_counts(w).map(|count| {
        // C's division toward zero by the first line's scale, as the vendor's driver divides.
        let value = CALIB_DEFAULT - (factory * 100 - millicelsius(count)) / LINES[0].1;
        if value & !(MASK as i32) != 0 { Calibration::OutOfRange(value) } else { Calibration::Set(value as u16) }
    }))
}

pub struct A733<B: Bus> { bus: B }

impl<B: Bus> A733<B> {
    /// Sets the sampling up as Linux does and enables the five sensors, each value read back.
    pub fn start(mut bus: B) -> Result<Self, Fault> {
        for (offset, value) in SETUP {
            bus.write(offset, value);
            if offset == DATA_STATUS { continue; }
            let read = bus.read(offset);
            if read != value {
                if read == 0 && SETUP.iter().all(|&(o, _)| o == DATA_STATUS || bus.read(o) == 0) { return Err(Fault::Unclocked); }
                return Err(Fault::Readback { offset, wrote: value, read });
            }
        }
        Ok(Self { bus })
    }

    /// Writes each in-range value into its half word, the other half kept; Ok(the three words read back) or Err(sensor not taken).
    pub fn calibrate(&mut self, calibrations: &[Calibration; SENSORS]) -> Result<[u32; 3], usize> {
        for (i, calibration) in calibrations.iter().enumerate() {
            let Calibration::Set(value) = *calibration else { continue };
            let (offset, shift) = (CALIB + i / 2 * 4, i % 2 * 16);
            let word = self.bus.read(offset) & !(MASK << shift) | (value as u32) << shift;
            self.bus.write(offset, word);
            if (self.bus.read(offset) >> shift) & MASK != value as u32 { return Err(i); }
        }
        Ok(core::array::from_fn(|i| self.bus.read(CALIB + 4 * i)))
    }

    /// The sensors' last counts.
    pub fn raw(&mut self) -> [u32; SENSORS] { core::array::from_fn(|i| self.bus.read(DATA + 4 * i) & MASK) }

    /// The sensors with a new sample since the last call: their status bits, cleared by writing them back.
    pub fn sampled(&mut self) -> u32 {
        let status = self.bus.read(DATA_STATUS) & ENABLE_VALUE;
        if status != 0 { self.bus.write(DATA_STATUS, status); }
        status
    }
}

/// A trip of the board's tree: the sensor, its m°C and whether it is critical.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trip { pub sensor: usize, pub mc: i32, pub critical: bool }

// The Orange Pi 4 Pro tree's zones (Linux 5.15.147-sun60iw2): CPUs 70/90 passive, GPU 60/90 passive, all critical at 110 °C.
pub const TRIPS: [Trip; 11] = [
    Trip { sensor: 0, mc: 70_000, critical: false }, Trip { sensor: 0, mc: 90_000, critical: false }, Trip { sensor: 0, mc: 110_000, critical: true },
    Trip { sensor: 1, mc: 110_000, critical: true },
    Trip { sensor: 2, mc: 110_000, critical: true },
    Trip { sensor: 3, mc: 70_000, critical: false }, Trip { sensor: 3, mc: 90_000, critical: false }, Trip { sensor: 3, mc: 110_000, critical: true },
    Trip { sensor: 4, mc: 60_000, critical: false }, Trip { sensor: 4, mc: 90_000, critical: false }, Trip { sensor: 4, mc: 110_000, critical: true },
];
/// A trip is left this far below it, so a degree or two of noise does not repeat its line.
pub const HYSTERESIS_MC: i32 = 3_000;
/// Polls in a row at or above a critical trip before a restart is asked.
pub const CRITICAL_POLLS: u32 = 3;
/// Polls in a row without a new sample of a sensor: its readings are stale.
pub const STALE_POLLS: u32 = 10;

/// What one poll changed: trips reached or left (bits by TRIPS index), a critical trip held long enough, the stale sensors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change { pub reached: u16, pub left: u16, pub critical: bool, pub stale: Option<u32> }

/// The trips' state across polls; an unknown or stale temperature neither reaches nor leaves a trip.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch { active: u16, critical_polls: u32, quiet: [u32; SENSORS], stale: u32 }

impl Watch {
    /// The sensors whose readings are stale, a bit each.
    pub fn stale(&self) -> u32 { self.stale }

    /// One poll's new-sample bits and temperatures in, what changed out.
    pub fn poll(&mut self, fresh: u32, mc: [Option<i32>; SENSORS]) -> Change {
        let mut change = Change::default();
        let mut stale = 0;
        for i in 0..SENSORS {
            self.quiet[i] = if fresh & 1 << i != 0 { 0 } else { self.quiet[i].saturating_add(1) };
            if self.quiet[i] >= STALE_POLLS { stale |= 1 << i; }
        }
        if stale != self.stale { self.stale = stale; change.stale = Some(stale); }
        let mut critical_now = false;
        for (i, trip) in TRIPS.iter().enumerate() {
            let bit = 1u16 << i;
            let Some(t) = mc[trip.sensor].filter(|_| self.stale & 1 << trip.sensor == 0) else { continue };
            if self.active & bit == 0 && t >= trip.mc { self.active |= bit; change.reached |= bit; }
            else if self.active & bit != 0 && t < trip.mc - HYSTERESIS_MC { self.active &= !bit; change.left |= bit; }
            if trip.critical && t >= trip.mc { critical_now = true; }
        }
        self.critical_polls = if critical_now { self.critical_polls + 1 } else { 0 };
        change.critical = self.critical_polls == CRITICAL_POLLS;
        change
    }
}

/// The SID's twelve calibration bytes from 24 hex digits, in memory order.
pub fn parse_sid(text: &str) -> Option<[u8; SID_BYTES]> {
    let text = text.trim_start_matches("0x");
    if text.len() != 2 * SID_BYTES { return None; }
    let mut bytes = [0u8; SID_BYTES];
    for (i, byte) in bytes.iter_mut().enumerate() { *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?; }
    Some(bytes)
}
