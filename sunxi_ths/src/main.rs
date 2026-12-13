#![no_std]
#![no_main]
// Ring 3 driver of the Allwinner H616's thermal sensors, THS (100004-DRV-0147): the GPU's, the VE's, the CPU's and the
// DRAM controller's temperatures, polled and logged. Its registers in SLOT_DEV0 (the node's page, the node at `offset=`,
// 0x400 on the H616), its bus clock, reset and the system control's bit init's to open (KRN's request). Arguments: the
// node's compatible string, `offset=` (hex) and `sid=` (the SID's eight calibration bytes, hex, in memory order); without
// `sid=` the sensors go uncalibrated, and the log says so.
use mind::abi::{BootInfo, CAP_KIND_MMIO, SLOT_DEV0};
use mind::dev::{cap_info, Mmio};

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

struct Args<'a> { compatible: &'a str, offset: Option<usize>, sid: Option<[u8; 8]>, bad_sid: bool }

fn args(text: &str) -> Args<'_> {
    let mut a = Args { compatible: "", offset: None, sid: None, bad_sid: false };
    for word in text.split_whitespace() {
        if let Some(v) = word.strip_prefix("offset=") { a.offset = usize::from_str_radix(v.trim_start_matches("0x"), 16).ok(); }
        else if let Some(v) = word.strip_prefix("sid=") { a.sid = ths::parse_sid(v); a.bad_sid = a.sid.is_none(); }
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

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("sunxi_ths — driver of the Allwinner H616's thermal sensors: the GPU's, VE's, CPU's and DRAM's temperatures in the system log.\nUsage: started by init with the node's compatible string, offset= and sid=.");
    let a = args(mind::process::args_str());
    if !ths::COMPATIBLE.contains(&a.compatible) {
        mind::println!("{} {} IS NO THERMAL SENSOR THIS DRIVER SERVES: NOT DRIVEN", TAG, if a.compatible.is_empty() { "NO COMPATIBLE STRING" } else { a.compatible });
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); return; }
    let Ok(mmio) = Mmio::map(SLOT_DEV0) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    let at = a.offset.unwrap_or(if mmio.len() >= 0x400 + ths::SPAN { 0x400 } else { 0 });
    if mmio.len() < at + ths::SPAN { mind::println!("{} ITS REGISTERS ARE {} BYTES, FEWER THAN {:#x} + {:#x}", TAG, mmio.len(), at, ths::SPAN); return; }
    let mut sensors = match Ths::start(Regs { mmio, at }) {
        Ok(sensors) => sensors,
        Err(Fault::Unclocked) => { mind::println!("{} ITS REGISTERS READ AS ZERO: ITS BUS CLOCK IS GATED OR ITS RESET HELD (INIT'S TO OPEN)", TAG); return }
        Err(Fault::Readback { offset, wrote, read }) => { mind::println!("{} REGISTER {:#x} READ BACK {:#010x}, NOT THE {:#010x} WRITTEN: NOT DRIVEN", TAG, offset, read, wrote); return }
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
