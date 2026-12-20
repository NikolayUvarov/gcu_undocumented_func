// The Allwinner H616's thermal sensor controller, THS (100004-DRV-0147): four sensors (GPU, VE, CPU, DDR, the order the
// Zero 3's tree gives its thermal zones), sampled by the controller from the 24 MHz crystal and read by polling. The
// registers, the sampling setup and the conversion are those of Linux v6.12's sun8i_thermal.c for the H6 family with
// the H616's constants (offset 263655, scale 810: m°C = 263655 - raw * 81); the factory calibration is the SID's eight
// bytes at 0x214 (the tree's cell at 0x14 past the SID's 0x200), as that driver reads them. Not checked against a
// reference thermometer: a reading is the controller's, converted as Linux converts it.

pub const COMPATIBLE: [&str; 1] = ["allwinner,sun50i-h616-ths"];
pub const SENSORS: usize = 4;
pub const NAMES: [&str; SENSORS] = ["GPU", "VE", "CPU", "DDR"];
pub const SPAN: usize = 0x100; // the registers used, from the node's start

pub const CTRL0: usize = 0x00;
pub const ENABLE: usize = 0x04;
pub const PERIOD: usize = 0x08;
pub const DATA_STATUS: usize = 0x20;
pub const FILTER: usize = 0x30;
pub const CALIB: usize = 0xA0; // two sensors a word, 12 bits each at 0 and 16
pub const DATA: usize = 0xC0; // one word a sensor, 12 bits

// 20 us of acquisition at 24 MHz (479 + 1 cycles), the ADC's own 48; an average of 4; a sample each 0.25 s.
pub const CTRL0_VALUE: u32 = 479 << 16 | 47;
pub const FILTER_VALUE: u32 = 1 << 2 | 1;
pub const PERIOD_VALUE: u32 = 365 << 12;
pub const ENABLE_VALUE: u32 = (1 << SENSORS) - 1;

const OFFSET_MC: i32 = 263_655;
const SCALE: i32 = 810; // tenths of a m°C a count
const CALIB_DEFAULT: i32 = 0x800;
const MASK: u32 = 0xFFF;

pub trait Bus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

/// A count of the converter in m°C.
pub fn millicelsius(raw: u32) -> i32 { OFFSET_MC - (raw & MASK) as i32 * SCALE / 10 }

/// A count that says no conversion was made: the register's reset value, or every bit set.
pub fn unconverted(raw: u32) -> bool { raw & MASK == 0 || raw & MASK == MASK }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calibration {
    /// The 12-bit value written for the sensor.
    Set(u16),
    /// The factory value is out of the register's range: the sensor goes uncalibrated, as Linux leaves it.
    OutOfRange(i32),
}

/// The four sensors' calibration values from the SID's eight bytes, as Linux's sun50i_h6_ths_calibrate computes them:
/// the factory temperature in tenths of a degree, then each sensor's count at that temperature. None: no factory data.
pub fn calibrations(sid: [u8; 8]) -> Option<[Calibration; SENSORS]> {
    let c: [u32; 4] = core::array::from_fn(|i| u16::from_le_bytes([sid[2 * i], sid[2 * i + 1]]) as u32);
    if c[0] == 0 { return None; }
    let factory = (c[0] & MASK) as i32 * 100;
    Some(core::array::from_fn(|i| {
        let count = if i == 3 { c[1] >> 12 | (c[2] >> 12) << 4 | (c[3] >> 12) << 8 } else { c[i + 1] & MASK };
        let value = CALIB_DEFAULT - (millicelsius(count) - factory) * 10 / SCALE;
        if value & !(MASK as i32) != 0 { Calibration::OutOfRange(value) } else { Calibration::Set(value as u16) }
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Every register reads zero after the setup: its bus clock gated or its reset held (init's to open).
    Unclocked,
    /// A setup register read back other than written.
    Readback { offset: usize, wrote: u32, read: u32 },
}

pub struct Ths<B: Bus> { bus: B }

impl<B: Bus> Ths<B> {
    /// Sets the sampling up and enables the four sensors, each value read back.
    pub fn start(mut bus: B) -> Result<Self, Fault> {
        for (offset, value) in [(CTRL0, CTRL0_VALUE), (FILTER, FILTER_VALUE), (PERIOD, PERIOD_VALUE), (ENABLE, ENABLE_VALUE)] {
            bus.write(offset, value);
            let read = bus.read(offset);
            if read != value {
                if read == 0 && [CTRL0, FILTER, PERIOD, ENABLE].iter().all(|&o| bus.read(o) == 0) { return Err(Fault::Unclocked); }
                return Err(Fault::Readback { offset, wrote: value, read });
            }
        }
        Ok(Self { bus })
    }

    /// Writes each calibration value that is in range into its half of its word, the other half kept.
    pub fn calibrate(&mut self, calibrations: &[Calibration; SENSORS]) {
        for (i, calibration) in calibrations.iter().enumerate() {
            let Calibration::Set(value) = *calibration else { continue };
            let (offset, shift) = (CALIB + i / 2 * 4, i % 2 * 16);
            let word = self.bus.read(offset) & !(MASK << shift) | (value as u32) << shift;
            self.bus.write(offset, word);
        }
    }

    /// The sensors' last counts.
    pub fn raw(&mut self) -> [u32; SENSORS] { core::array::from_fn(|i| self.bus.read(DATA + 4 * i) & MASK) }

    /// Which sensors finished a sample since the last call (their status bits, cleared by writing them back).
    pub fn sampled(&mut self) -> u32 {
        let status = self.bus.read(DATA_STATUS) & ENABLE_VALUE;
        if status != 0 { self.bus.write(DATA_STATUS, status); }
        status
    }
}

/// The SID's eight calibration bytes from an argument of 16 hex digits, in memory order.
pub fn parse_sid(text: &str) -> Option<[u8; 8]> {
    let text = text.trim_start_matches("0x");
    if text.len() != 16 { return None; }
    let mut bytes = [0u8; 8];
    for (i, byte) in bytes.iter_mut().enumerate() { *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?; }
    Some(bytes)
}
