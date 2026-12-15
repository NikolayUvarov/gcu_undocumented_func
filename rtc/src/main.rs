#![no_std]
#![no_main]
// LEGACY: the CMOS RTC on ISA ports (docs/legacy.md); the PL031 of aarch64 `virt` is the other clock (issue 202), the
// Allwinner boards' own RTC the third, when init names its node's compatible string, and with no device a clock held in
// memory (100004-MOB-0016).
// Ring 3 RTC driver: answers CALL with the time since midnight and the date (UTC), and sets them for the client with the
// setting badge; it keeps the time zone the clocks show the time in, which the same client sets (idl/rtc.wit 1.3).
mod a733;
mod cmos;
#[allow(dead_code)] // The board grant is read only. The host model exercises writes.
mod hym8563;
mod hym_client;
mod memory;
mod sunxi;
mod civil { pub use mind::rtc::{civil_from_days, days_from_civil}; }
use cmos::{decode_time, encode_date, encode_time};
use mind::abi::{BootInfo, CAP_KIND_MMIO, CAP_KIND_PORTS, SLOT_DEV0};
use mind::dev::{cap_info, Mmio, Ports};
use mind::idl::{rtc, wire};
use mind::ipc::Endpoint;

const SECONDS: u8 = 0x00; const MINUTES: u8 = 0x02; const HOURS: u8 = 0x04; const DAY: u8 = 0x07; const MONTH: u8 = 0x08; const YEAR: u8 = 0x09;
const STATUS_A: u8 = 0x0A; const STATUS_B: u8 = 0x0B; const UPDATE_IN_PROGRESS: u8 = 0x80; const SET: u8 = 0x80;
const WEEKDAY: u8 = 0x06;
// Where a caller's lent page comes, for the calls that carry a record (rtc.wit 1.3's zone).
const RECEIVED: usize = 9;

// The update window (UIP, up to about 2 ms once a second) can cover several quick tries: after QUICK of them the
// reads wait a tick, so a later try lands after the update.
const ATTEMPTS: usize = 8; const QUICK: usize = 4;
fn settle(attempt: usize) { if attempt >= QUICK { mind::time::sleep(10); } }

fn read_time(cmos: Ports) -> Option<usize> {
    let read = |reg: u8| -> u8 { cmos.out8(0x70, reg); cmos.in8(0x71) };
    for attempt in 0..ATTEMPTS {
        settle(attempt);
        if read(STATUS_A) & UPDATE_IN_PROGRESS != 0 { continue; }
        let first = [read(SECONDS), read(MINUTES), read(HOURS), read(STATUS_B)];
        if read(STATUS_A) & UPDATE_IN_PROGRESS != 0 { continue; }
        let second = [read(SECONDS), read(MINUTES), read(HOURS), read(STATUS_B)];
        if read(STATUS_A) & UPDATE_IN_PROGRESS == 0 && first == second {
            return decode_time(second);
        }
    }
    None
}

// Days since 2000-01-01 from the CMOS date registers (two-digit year: 2000-2099).
fn read_date(cmos: Ports) -> Option<u32> {
    let read = |reg: u8| -> u8 { cmos.out8(0x70, reg); cmos.in8(0x71) };
    for attempt in 0..ATTEMPTS {
        settle(attempt);
        if read(STATUS_A) & UPDATE_IN_PROGRESS != 0 { continue; }
        let first = [read(DAY), read(MONTH), read(YEAR), read(STATUS_B)];
        if read(STATUS_A) & UPDATE_IN_PROGRESS != 0 { continue; }
        let second = [read(DAY), read(MONTH), read(YEAR), read(STATUS_B)];
        if read(STATUS_A) & UPDATE_IN_PROGRESS == 0 && first == second {
            let [day, month, year, mode] = second;
            let decode = |value: u8| -> Option<u32> { if mode & 0x04 != 0 { Some(value as u32) } else if value & 0x0F <= 9 && value >> 4 <= 9 { Some(((value >> 4) * 10 + (value & 0x0F)) as u32) } else { None } };
            return mind::rtc::days_from_civil(2000 + decode(year)?, decode(month)?, decode(day)?);
        }
    }
    None
}

// The Allwinner RTC's registers; a write waits for its access bit 5 ms at a time.
struct Sunxi<'a>(&'a Mmio);
impl sunxi::Registers for Sunxi<'_> {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
    fn pause(&mut self) { mind::time::sleep(5); }
    fn now_ms(&mut self) -> u64 { mind::time::monotonic_ns() / 1_000_000 }
}

// The device in SLOT_DEV0: CMOS ports, the PL031's registers (RTCDR: seconds since 1970, UTC), an Allwinner RTC's, no
// device (a clock in memory), or one it does not drive (every reading none).
enum Clock { Cmos(Ports), Pl031(Mmio), Sunxi(Mmio, sunxi::Kind), Memory(memory::Memory), Hym(a733::Seed), Absent }
const DAYS_1970_TO_2000: u32 = 10957;
impl Clock {
    fn time(&self) -> Option<usize> {
        match self {
            Self::Cmos(cmos) => read_time(*cmos),
            Self::Pl031(rtc) => Some(rtc.read32(0) as usize % 86400),
            Self::Sunxi(rtc, kind) => sunxi::read(*kind, &mut Sunxi(rtc)).map(|(_, seconds)| seconds as usize),
            Self::Hym(seed) => seed.clock.read(mind::time::monotonic_ns()).map(|(_, seconds)| seconds as usize),
            Self::Memory(clock) => clock.read(mind::time::monotonic_ns()).map(|(_, seconds)| seconds as usize),
            Self::Absent => None,
        }
    }
    fn date(&self) -> Option<u32> {
        match self {
            Self::Cmos(cmos) => read_date(*cmos),
            Self::Pl031(rtc) => (rtc.read32(0) / 86400).checked_sub(DAYS_1970_TO_2000),
            Self::Sunxi(rtc, kind) => sunxi::read(*kind, &mut Sunxi(rtc)).map(|(days, _)| days),
            Self::Hym(seed) => seed.clock.read(mind::time::monotonic_ns()).map(|(days, _)| days),
            Self::Memory(clock) => clock.read(mind::time::monotonic_ns()).map(|(days, _)| days),
            Self::Absent => None,
        }
    }
    // The clock set to `date` (days since 2000-01-01) and `seconds` since midnight (211-KRN-0051).
    fn set(&mut self, date: u32, seconds: u32) -> Result<(), rtc::Error> {
        let civil = mind::rtc::civil_from_days(date);
        match self {
            // Its own check: the counters read the time within 3 s of it, so a set at a day's end is not refused.
            Self::Sunxi(rtc, kind) => return sunxi::set(*kind, &mut Sunxi(rtc), date, seconds).map_err(|why| {
                mind::println!("[RTC] NOT SET: {}", why.text());
                if why == sunxi::Refused::Range { rtc::Error::Invalid } else { rtc::Error::Unavailable }
            }),
            Self::Hym(seed) => return if seed.set(date, seconds, mind::time::monotonic_ns()) { Ok(()) } else { Err(rtc::Error::Invalid) },
            Self::Memory(clock) => return if clock.set(date, seconds, mind::time::monotonic_ns()) { Ok(()) } else { Err(rtc::Error::Invalid) },
            Self::Absent => return Err(rtc::Error::Unavailable),
            Self::Cmos(cmos) => {
                let read = |reg: u8| -> u8 { cmos.out8(0x70, reg); cmos.in8(0x71) };
                let write = |reg: u8, value: u8| { cmos.out8(0x70, reg); cmos.out8(0x71, value) };
                let mode = read(STATUS_B) & !SET;
                let (Some(time), Some(day)) = (encode_time(mode, seconds), encode_date(mode, date, civil)) else { return Err(rtc::Error::Invalid) };
                // SET holds the clock still while its registers change.
                write(STATUS_B, mode | SET);
                for (reg, value) in [(SECONDS, time[0]), (MINUTES, time[1]), (HOURS, time[2]), (WEEKDAY, day[0]), (DAY, day[1]), (MONTH, day[2]), (YEAR, day[3])] { write(reg, value); }
                write(STATUS_B, mode);
            }
            Self::Pl031(rtc) => {
                if seconds >= 86_400 { return Err(rtc::Error::Invalid); }
                let since_1970 = (date as u64 + DAYS_1970_TO_2000 as u64) * 86_400 + seconds as u64;
                rtc.write32(8, u32::try_from(since_1970).map_err(|_| rtc::Error::Invalid)?); // RTCLR
            }
        }
        if self.date() == Some(date) { Ok(()) } else { Err(rtc::Error::Unavailable) }
    }
}

// The Allwinner RTC's most accurate 32 kHz source selected (100004-MOB-0021), then whether it holds a time, said once.
fn announce(name: &str, kind: sunxi::Kind, registers: &Mmio) {
    let choice = sunxi::select(kind, &mut Sunxi(registers));
    mind::println!("[RTC] {}: {}", name, choice);
    if let Some(text) = choice.time.text() { mind::println!("[RTC] {}", text); }
    mind::println!("[RTC] WITHOUT A BATTERY THE TIME IS LOST AT POWER-OFF, KEPT ACROSS A RESTART");
    match sunxi::read(kind, &mut Sunxi(registers)) {
        Some((days, seconds)) => {
            let (year, month, day) = mind::rtc::civil_from_days(days);
            mind::println!("[RTC] IT HOLDS {:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC, SET SINCE ITS POWER CAME", year, month, day, seconds / 3600, seconds / 60 % 60, seconds % 60);
        }
        None => mind::println!("[RTC] IT HOLDS NO TIME SET SINCE ITS POWER CAME: EVERY READING NONE UNTIL TIMED OR DATE SET SETS IT"),
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    // UTC until the shell sets it from data/clock.conf (000-APP-0099).
    let mut zone = rtc::Offset { west: false, minutes: 0 };
    // A node's compatible string among the arguments names an Allwinner RTC; none, the PL031 (100004-MOB-0016).
    let compatible = mind::process::args_str().split_whitespace().find(|word| word.contains(','));
    let mut clock = match (cap_info(SLOT_DEV0).0, compatible) {
        (CAP_KIND_MMIO, None | Some("arm,pl031")) => Mmio::map(SLOT_DEV0).map(Clock::Pl031).unwrap_or(Clock::Cmos(Ports(SLOT_DEV0))),
        (CAP_KIND_MMIO, Some(name)) => match (sunxi::Kind::of(name), Mmio::map(SLOT_DEV0)) {
            (Some(kind), Ok(registers)) => { announce(name, kind, &registers); Clock::Sunxi(registers, kind) }
            (Some(_), Err(_)) => { mind::println!("[RTC] {}: ITS REGISTERS NOT MAPPED; EVERY READING NONE", name); Clock::Absent }
            (None, _) => { mind::println!("[RTC] {} IS NOT A CLOCK IT DRIVES; EVERY READING NONE", name); Clock::Absent }
        },
        (CAP_KIND_PORTS, _) => Clock::Cmos(Ports(SLOT_DEV0)),
        (mind::abi::CAP_KIND_ENDPOINT, Some("haoyu,hym8563")) => {
            mind::println!("[RTC] HYM8563 READ-ONLY SEED, SETS STAY IN MEMORY");
            Clock::Hym(a733::Seed::new())
        }
        _ => {
            let mut clock = memory::Memory::new();
            let args = mind::process::args_str();
            let pmic = args.strip_prefix("pmic-utc=");
            let stamp = pmic.or_else(|| args.strip_prefix("bench-utc=")).and_then(|v| v.parse::<u32>().ok())
                .filter(|s| (1_767_225_600..4_102_444_800).contains(s));
            if let Some(utc) = stamp {
                // The RTC's day zero is 2000-01-01 UTC.
                if clock.set(utc / 86_400 - 10_957, utc % 86_400, mind::time::monotonic_ns()) {
                    if pmic.is_some() {
                        mind::println!("[RTC] VOLATILE CLOCK FROM JR510 PMIC AT SD BOOT");
                    } else {
                        mind::println!("[RTC] VOLATILE CLOCK FROM TRUSTED JR510 USB SESSION");
                    }
                }
            } else {
                mind::println!("[RTC] NO CLOCK DEVICE: A CLOCK IN MEMORY, NONE UNTIL TIMED OR DATE SET SETS IT, LOST AT A RESTART");
            }
            Clock::Memory(clock)
        }
    };
    loop {
        // Requests are checked against idl/rtc.wit before they are served (MC-2.4).
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED) else { continue };
        let _ = match rtc::decode(&request, RECEIVED) {
            Ok((rtc::Request::Now, call)) => {
                if let Clock::Hym(seed) = &mut clock { hym_client::refresh(seed); }
                rtc::reply_now(call, clock.time().map(|seconds| seconds as u32))
            }
            Ok((rtc::Request::Date, call)) => {
                if let Clock::Hym(seed) = &mut clock { hym_client::refresh(seed); }
                rtc::reply_date(call, clock.date())
            }
            Ok((rtc::Request::Set { date, seconds }, call)) => {
                let result = if request.badge & mind::rtc::BADGE_SET == 0 { Err(rtc::Error::Rights) } else { clock.set(date, seconds) };
                if result.is_ok() { mind::println!("[RTC] SET BY PID {}", request.sender); }
                rtc::reply_set(call, result)
            }
            Ok((rtc::Request::Zone, call)) => rtc::reply_zone(call, &zone),
            Ok((rtc::Request::SetZone { zone: asked }, call)) => {
                let result = if request.badge & mind::rtc::BADGE_SET == 0 { Err(rtc::Error::Rights) }
                    else if mind::rtc::Zone::from_offset(&asked).is_none() { Err(rtc::Error::Invalid) } else { Ok(()) };
                if result.is_ok() {
                    zone = asked;
                    mind::println!("[RTC] ZONE {} SET BY PID {}", mind::rtc::Zone::from_offset(&zone).unwrap_or_default(), request.sender);
                }
                rtc::reply_set_zone(call, result)
            }
            Err(reason) if request.is_call => wire::reject(reason),
            Err(_) => Ok(()),
        };
    }
}
