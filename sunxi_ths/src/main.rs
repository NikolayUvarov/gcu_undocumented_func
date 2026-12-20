#![no_std]
#![no_main]
// Ring 3 driver of the Allwinner H616's thermal sensors, THS (100004-DRV-0147): the GPU's, the VE's, the CPU's and the
// DRAM controller's temperatures, polled and logged. Its registers in SLOT_DEV0 (the node's page, the node at `offset=`,
// 0x400 on the H616), its bus clock, reset and the system control's bit init's to open (KRN's request). Arguments: the
// node's compatible string, `offset=` (hex) and `sid=` (the SID's eight calibration bytes, hex, in memory order); without
// `sid=` the sensors go uncalibrated, and the log says so.
// The A733's five sensors with their tree's trips and an orderly restart at a critical trip (205-DRV-0153): a733.rs.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_MMIO, SLOT_DEV0, SLOT_LIFECYCLE};
use mind::dev::{cap_info, Mmio};

mod a733;
mod ths;

use ths::{Calibration, Fault, Ths, NAMES, SENSORS};

const TAG: &str = "[SUNXI_THS]";
const POLL_MS: usize = 1000;
const LOG_EVERY_MS: u64 = 60_000; // a line a minute, and at once when a sensor moved by MOVED_MC since the last line
const MOVED_MC: i32 = 5_000;
const HOT_MC: i32 = 90_000; // the tree's CPU zone is hot at 90 °C and critical at 110 °C

struct Regs { mmio: Mmio, at: usize }
impl ths::Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.mmio.read32(self.at + offset) }
    fn write(&mut self, offset: usize, value: u32) { self.mmio.write32(self.at + offset, value) }
}

struct Args<'a> { compatible: &'a str, offset: Option<usize>, sid: Option<[u8; 8]>, bad_sid: bool, sid_text: Option<&'a str> }

fn args(text: &str) -> Args<'_> {
    let mut a = Args { compatible: "", offset: None, sid: None, bad_sid: false, sid_text: None };
    for word in text.split_whitespace() {
        if let Some(v) = word.strip_prefix("offset=") { a.offset = usize::from_str_radix(v.trim_start_matches("0x"), 16).ok(); }
        else if let Some(v) = word.strip_prefix("sid=") { a.sid = ths::parse_sid(v); a.bad_sid = a.sid.is_none(); a.sid_text = Some(v); }
        else if word.contains(',') { a.compatible = word; }
    }
    a
}

// The four temperatures in degrees with one decimal, or what a sensor gave instead.
struct Temps([u32; SENSORS]);
impl core::fmt::Display for Temps {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for (i, &raw) in self.0.iter().enumerate() {
            if i > 0 { f.write_str(", ")?; }
            if ths::unconverted(raw) { write!(f, "{} NONE ({:#05x})", NAMES[i], raw)?; continue; }
            let mc = ths::millicelsius(raw);
            write!(f, "{} {}{}.{} C ({:#05x})", NAMES[i], if mc < 0 { "-" } else { "" }, mc.abs() / 1000, mc.abs() % 1000 / 100, raw)?;
        }
        Ok(())
    }
}

// After a fault the driver waits instead of exiting, so init does not restart it in a loop (trial 16, 2026-12-16).
fn rest() -> ! {
    mind::println!("{} WAITING WITHOUT A RESTART: NOTHING IS POLLED", TAG);
    loop { mind::time::sleep(3_600_000); }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sunxi_ths — driver of the Allwinner H616's thermal sensors: the GPU's, VE's, CPU's and DRAM's temperatures in the system log.\nUsage: started by init with the node's compatible string, offset= and sid=.");
    let a = args(mind::process::args_str());
    if a.compatible == a733::COMPATIBLE { return run_a733(&a); }
    if !ths::COMPATIBLE.contains(&a.compatible) {
        mind::println!("{} {} IS NO THERMAL SENSOR THIS DRIVER SERVES: NOT DRIVEN", TAG, if a.compatible.is_empty() { "NO COMPATIBLE STRING" } else { a.compatible });
        rest();
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); rest(); }
    let Ok(mmio) = Mmio::map(SLOT_DEV0) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); rest() };
    let at = a.offset.unwrap_or(if mmio.len() >= 0x400 + ths::SPAN { 0x400 } else { 0 });
    if mmio.len() < at + ths::SPAN { mind::println!("{} ITS REGISTERS ARE {} BYTES, FEWER THAN {:#x} + {:#x}", TAG, mmio.len(), at, ths::SPAN); rest(); }
    let mut sensors = match Ths::start(Regs { mmio, at }) {
        Ok(sensors) => sensors,
        Err(Fault::Unclocked) => { mind::println!("{} ITS REGISTERS READ AS ZERO: ITS BUS CLOCK IS GATED OR ITS RESET HELD (INIT'S TO OPEN)", TAG); rest() }
        Err(Fault::Readback { offset, wrote, read }) => { mind::println!("{} REGISTER {:#x} READ BACK {:#010x}, NOT THE {:#010x} WRITTEN: NOT DRIVEN", TAG, offset, read, wrote); rest() }
    };
    // A first sample uncalibrated, so the log shows what the factory data changes.
    mind::time::sleep(600);
    mind::println!("{} {} AT +{:#x}: 4 SENSORS, A SAMPLE EACH 0.25 S AVERAGED OVER 4; UNCALIBRATED: {}", TAG, a.compatible, at, Temps(sensors.raw()));
    match a.sid.map(ths::calibrations) {
        Some(Some(c)) => {
            sensors.calibrate(&c);
            let mut line = mind::util::FixedBuf::<160>::new();
            for (i, v) in c.iter().enumerate() {
                let _ = match v { Calibration::Set(v) => core::fmt::Write::write_fmt(&mut line, format_args!(" {} {:#05x}", NAMES[i], v)), Calibration::OutOfRange(v) => core::fmt::Write::write_fmt(&mut line, format_args!(" {} OUT OF RANGE ({}), LEFT", NAMES[i], v)) };
            }
            mind::println!("{} THE SID'S FACTORY CALIBRATION WRITTEN:{}", TAG, line.as_str());
        }
        Some(None) => mind::println!("{} THE SID HOLDS NO FACTORY CALIBRATION: UNCALIBRATED", TAG),
        None if a.bad_sid => mind::println!("{} sid= IS NOT 16 HEX DIGITS: UNCALIBRATED", TAG),
        None => mind::println!("{} NO sid= ARGUMENT: UNCALIBRATED", TAG),
    }
    mind::time::sleep(600);
    let mut last = sensors.raw();
    mind::println!("{} {}", TAG, Temps(last));
    let (mut next, mut hot) = (mind::time::uptime_ms() as u64 + LOG_EVERY_MS, false);
    loop {
        mind::time::sleep(POLL_MS);
        let _ = sensors.sampled();
        let now_raw = sensors.raw();
        let now = mind::time::uptime_ms() as u64;
        let moved = (0..SENSORS).any(|i| !ths::unconverted(now_raw[i]) && (ths::millicelsius(now_raw[i]) - ths::millicelsius(last[i])).abs() >= MOVED_MC);
        let is_hot = (0..SENSORS).any(|i| !ths::unconverted(now_raw[i]) && ths::millicelsius(now_raw[i]) >= HOT_MC);
        if is_hot != hot { hot = is_hot; mind::println!("{} {}: {}", TAG, if hot { "HOT, 90 C OR MORE" } else { "BELOW 90 C AGAIN" }, Temps(now_raw)); }
        if now >= next || moved { mind::println!("{} {}", TAG, Temps(now_raw)); last = now_raw; next = now + LOG_EVERY_MS; }
    }
}

// The A733's temperatures, or UNKNOWN with the count when a sensor is uncalibrated or its reading implausible or stale.
struct A733Temps { raw: [u32; a733::SENSORS], known: [Option<i32>; a733::SENSORS] }
impl core::fmt::Display for A733Temps {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for i in 0..a733::SENSORS {
            if i > 0 { f.write_str(", ")?; }
            match self.known[i] {
                Some(mc) => write!(f, "{} {}{}.{} C ({:#05x})", a733::NAMES[i], if mc < 0 { "-" } else { "" }, mc.abs() / 1000, mc.abs() % 1000 / 100, self.raw[i])?,
                None => write!(f, "{} UNKNOWN ({:#05x})", a733::NAMES[i], self.raw[i])?,
            }
        }
        Ok(())
    }
}

// What the A733's polling knows: each sensor's temperature only when calibrated, plausible and not stale.
fn a733_known(raw: [u32; a733::SENSORS], calibrated: [bool; a733::SENSORS], stale: u32) -> [Option<i32>; a733::SENSORS] {
    core::array::from_fn(|i| (calibrated[i] && stale & 1 << i == 0 && a733::plausible(raw[i])).then(|| a733::millicelsius(raw[i])))
}

fn trip_line(change: u16, reached: bool, t: &A733Temps) {
    for (i, trip) in a733::TRIPS.iter().enumerate() {
        if change & (1 << i) == 0 { continue; }
        let kind = if trip.critical { "CRITICAL" } else { "PASSIVE" };
        if reached { mind::println!("{} {} {} TRIP OF {} C REACHED: {}", TAG, a733::NAMES[trip.sensor], kind, trip.mc / 1000, t); }
        else { mind::println!("{} {} BELOW ITS {} TRIP OF {} C AGAIN: {}", TAG, a733::NAMES[trip.sensor], kind, trip.mc / 1000, t); }
    }
}

// The A733 (205-DRV-0153): calibration from sid= (24 hex digits), polling each second, the tree's trips logged, and a
// critical trip held for three polls asks init for an orderly restart through the lifecycle client, when one is granted.
fn run_a733(a: &Args) {
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); rest(); }
    let Ok(mmio) = Mmio::map(SLOT_DEV0) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); rest() };
    let at = a.offset.unwrap_or(0);
    if mmio.len() < at + a733::SPAN { mind::println!("{} ITS REGISTERS ARE {} BYTES, FEWER THAN {:#x} + {:#x}", TAG, mmio.len(), at, a733::SPAN); rest(); }
    let mut sensors = match a733::A733::start(Regs { mmio, at }) {
        Ok(sensors) => sensors,
        Err(Fault::Unclocked) => { mind::println!("{} ITS REGISTERS READ AS ZERO: ITS BUS CLOCK IS GATED OR ITS RESET HELD (INIT'S TO OPEN)", TAG); rest() }
        Err(Fault::Readback { offset, wrote, read }) => { mind::println!("{} REGISTER {:#x} READ BACK {:#010x}, NOT THE {:#010x} WRITTEN: NOT DRIVEN", TAG, offset, read, wrote); rest() }
    };
    mind::time::sleep(600);
    let first = sensors.raw();
    mind::println!("{} {} AT +{:#x}: 5 SENSORS, A SAMPLE EACH ~5 MS AVERAGED OVER 4; COUNTS BEFORE CALIBRATION: {:#05x} {:#05x} {:#05x} {:#05x} {:#05x}",
        TAG, a.compatible, at, first[0], first[1], first[2], first[3], first[4]);
    let mut calibrated = [false; a733::SENSORS];
    match a.sid_text.map(|t| a733::parse_sid(t).map(a733::calibrations)) {
        Some(Some(Some(c))) => {
            let mut line = mind::util::FixedBuf::<200>::new();
            for (i, v) in c.iter().enumerate() {
                let _ = match v {
                    a733::Calibration::Set(v) => core::fmt::Write::write_fmt(&mut line, format_args!(" {} {:#05x}", a733::NAMES[i], v)),
                    a733::Calibration::OutOfRange(v) => core::fmt::Write::write_fmt(&mut line, format_args!(" {} OUT OF RANGE ({}): UNKNOWN", a733::NAMES[i], v)),
                };
            }
            match sensors.calibrate(&c) {
                Ok(words) => {
                    for (i, v) in c.iter().enumerate() { calibrated[i] = matches!(v, a733::Calibration::Set(_)); }
                    mind::println!("{} THE SID'S FACTORY CALIBRATION WRITTEN:{}; WORDS {:#010x} {:#010x} {:#010x}", TAG, line.as_str(), words[0], words[1], words[2]);
                }
                Err(i) => mind::println!("{} {}'S CALIBRATION DID NOT TAKE ITS VALUE: EVERY TEMPERATURE UNKNOWN", TAG, a733::NAMES[i]),
            }
        }
        Some(Some(None)) => mind::println!("{} THE SID HOLDS NO FACTORY TEMPERATURE: EVERY TEMPERATURE UNKNOWN", TAG),
        Some(None) => mind::println!("{} sid= IS NOT 24 HEX DIGITS: EVERY TEMPERATURE UNKNOWN", TAG),
        None => mind::println!("{} NO sid= ARGUMENT: EVERY TEMPERATURE UNKNOWN", TAG),
    }
    let lifecycle = cap_info(SLOT_LIFECYCLE).0 == CAP_KIND_ENDPOINT;
    mind::println!("{} TRIPS FROM THE BOARD'S TREE: CPUS 70 AND 90 C PASSIVE, GPU 60 AND 90 C PASSIVE, ALL 110 C CRITICAL; AT A CRITICAL TRIP {}",
        TAG, if lifecycle { "AN ORDERLY RESTART IS ASKED OF INIT" } else { "ONLY A LINE: NO LIFECYCLE CLIENT GRANTED" });
    mind::time::sleep(600);
    let mut watch = a733::Watch::default();
    let fresh = sensors.sampled();
    let raw = sensors.raw();
    let mut last = A733Temps { raw, known: a733_known(raw, calibrated, 0) };
    mind::println!("{} {}; NEW SAMPLES {:#04x}", TAG, last, fresh);
    let (mut next, mut asked) = (mind::time::uptime_ms() as u64 + LOG_EVERY_MS, false);
    loop {
        mind::time::sleep(POLL_MS);
        let fresh = sensors.sampled();
        let raw = sensors.raw();
        let change = watch.poll(fresh, a733_known(raw, calibrated, 0));
        let now = A733Temps { raw, known: a733_known(raw, calibrated, watch.stale()) };
        if let Some(stale) = change.stale {
            if stale != 0 { mind::println!("{} NO NEW SAMPLE IN {} POLLS FROM SENSORS {:#04x}: THEIR TEMPERATURES UNKNOWN: {}", TAG, a733::STALE_POLLS, stale, now); }
            else { mind::println!("{} EVERY SENSOR SAMPLES AGAIN: {}", TAG, now); }
        }
        trip_line(change.reached, true, &now);
        trip_line(change.left, false, &now);
        if change.critical && !asked {
            asked = true;
            mind::println!("{} A CRITICAL TRIP HELD FOR {} POLLS: {}", TAG, a733::CRITICAL_POLLS, now);
            if lifecycle {
                let answer = mind::idl::init::reboot(mind::ipc::Endpoint(SLOT_LIFECYCLE));
                mind::println!("{} AN ORDERLY RESTART ASKED OF INIT: {:?}", TAG, answer);
            }
        }
        let t = mind::time::uptime_ms() as u64;
        let moved = (0..a733::SENSORS).any(|i| match (now.known[i], last.known[i]) { (Some(x), Some(y)) => (x - y).abs() >= MOVED_MC, (x, y) => x.is_some() != y.is_some() });
        if t >= next || moved { mind::println!("{} {}", TAG, now); last = now; next = t + LOG_EVERY_MS; }
    }
}
