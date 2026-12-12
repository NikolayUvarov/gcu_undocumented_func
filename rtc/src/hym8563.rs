// HYM8563 calendar transactions for the A733 (205-DRV-0143), in rtc.wit 1.3 UTC units.
use crate::civil::{civil_from_days, days_from_civil};

pub const ADDRESS: u8 = 0x51;
const STOP: u8 = 1 << 5;
const TEST: u8 = (1 << 7) | (1 << 3);
const VL: u8 = 1 << 7;
const CENTURY: u8 = 1 << 7;
const LAST_DAY: u32 = 36_524; // 2099-12-31
const DAY: u32 = 86_400;
const READS: usize = 3;

// The adapter has a deadline and authority for this address only. Counts exclude the address byte.
pub trait Bus {
    type Error;
    fn write(&mut self, address: u8, bytes: &[u8]) -> Result<usize, Self::Error>;
    // One register selector, repeated START, then the requested bytes. Return the read count.
    fn write_read(&mut self, address: u8, selector: u8, bytes: &mut [u8]) -> Result<usize, Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Bus(E), ShortTransfer, Stopped, TestMode, LowVoltage, InvalidCalendar, Unstable, Range, Verify,
}

fn decimal(b: u8) -> Option<u32> {
    let (high, low) = (b >> 4, b & 15);
    (high <= 9 && low <= 9).then_some((high * 10 + low) as u32)
}

fn bcd(n: u32) -> u8 { ((n / 10) << 4 | (n % 10)) as u8 }

fn decode([s, m, h, d, weekday, month, y]: [u8; 7]) -> Option<(u32, u32)> {
    if weekday > 6 || month & CENTURY != 0 { return None; }
    let days = days_from_civil(2000 + decimal(y)?, decimal(month)?, decimal(d)?)?;
    let (s, m, h) = (decimal(s)?, decimal(m)?, decimal(h)?);
    (s < 60 && m < 60 && h < 24).then_some((days, h * 3600 + m * 60 + s))
}

// Read 00h through 08h in order. Ignore status 2 and undefined bits, including between snapshots.
fn sample<B: Bus>(bus: &mut B, stopped: bool) -> Result<[u8; 7], Error<B::Error>> {
    let mut bytes = [0; 9];
    let n = bus.write_read(ADDRESS, 0, &mut bytes).map_err(Error::Bus)?;
    if n != bytes.len() { return Err(Error::ShortTransfer); }
    let [control, _, s, m, h, d, weekday, month, y] = bytes;
    if control & TEST != 0 { return Err(Error::TestMode); }
    if (control & STOP != 0) != stopped { return Err(if stopped { Error::Verify } else { Error::Stopped }); }
    if s & VL != 0 { return Err(Error::LowVoltage); }
    Ok([s, m & 0x7f, h & 0x3f, d & 0x3f, weekday & 7, month & 0x9f, y])
}

// Even if one transfer straddles midnight, no mixed calendar may win by itself.
pub fn read<B: Bus>(bus: &mut B) -> Result<(u32, u32), Error<B::Error>> {
    let mut previous = sample(bus, false)?;
    for _ in 1..READS {
        let next = sample(bus, false)?;
        if next == previous { return decode(next).ok_or(Error::InvalidCalendar); }
        previous = next;
    }
    Err(Error::Unstable)
}

fn write<B: Bus>(bus: &mut B, bytes: &[u8]) -> Result<(), Error<B::Error>> {
    let n = bus.write(ADDRESS, bytes).map_err(Error::Bus)?;
    if n != bytes.len() { return Err(Error::ShortTransfer); }
    Ok(())
}

// Only a caller with BADGE_SET may reach this sequence. A partial calendar stays stopped until a fresh set.
pub fn set<B: Bus>(bus: &mut B, days: u32, seconds: u32) -> Result<(), Error<B::Error>> {
    if days > LAST_DAY || seconds >= DAY { return Err(Error::Range); }
    let (year, month, day) = civil_from_days(days);
    let weekday = ((days + 6) % 7) as u8; // Saturday at the epoch, Sunday zero
    let fields = [bcd(seconds % 60), bcd(seconds / 60 % 60), bcd(seconds / 3600),
                  bcd(day), weekday, bcd(month), bcd(year - 2000)];
    write(bus, &[0, STOP])?;
    let mut control = [0];
    if bus.write_read(ADDRESS, 0, &mut control).map_err(Error::Bus)? != 1 { return Err(Error::ShortTransfer); }
    if control[0] != STOP { return Err(Error::Verify); }
    let mut data = [2; 8];
    data[1..].copy_from_slice(&fields);
    write(bus, &data)?;
    if sample(bus, true)? != fields { return Err(Error::Verify); }
    write(bus, &[0, 0])?;
    let (date, time) = read(bus)?;
    // Allow the next tick across a day boundary, never an earlier instant.
    let expected = days * DAY + seconds;
    let actual = date * DAY + time;
    if !(expected..=expected + 1).contains(&actual) { return Err(Error::Verify); }
    Ok(())
}
