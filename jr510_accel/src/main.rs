#![no_std]
#![no_main]
// Ring-3 accelerometer and screen-orientation driver for the POCO C40 (Xiaomi frost, JLQ JR510, 100005-MOB-0046).
// Drives Synopsys DesignWare I2C5 at 0x34100000 directly from the AP (path B, zero proprietary blobs, single 4 KiB
// MMIO page in SLOT_DEV0, MC-3.1). Auto-detects Silan SC7A20 (0x18, WHO_AM_I 0x11) or MiraMEMS DA215S (0x27, CHIP_ID
// 0x13), polls faster while the desktop asks for tilt, and classifies screen orientation with flat hold, hysteresis, debounce, and lock switch.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_MMIO, SLOT_DEV0, SLOT_DISPLAY};
use mind::idl::{display, wire};
use mind::ipc::Endpoint;
use mind::dev::{cap_info, Mmio};

mod args;
mod chip;
mod dw_i2c;
mod orient;

use chip::Accel;
use dw_i2c::{DwI2c, RegBus};
use orient::{Classifier, Config, Orientation};

const TAG: &str = "[JR510_ACCEL]";

struct MmioBus(Mmio);

impl RegBus for MmioBus {
    fn read(&mut self, offset: usize) -> u32 {
        self.0.read32(offset)
    }

    fn write(&mut self, offset: usize, value: u32) {
        self.0.write32(offset, value)
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("jr510_accel — POCO C40 accelerometer (SC7A20 / DA215S) over DesignWare I2C5 and orientation classifier.\nUsage: started by init with snps,designware-i2c clock=<Hz> bus-hz=400000 poll-ms=100 mount=<9 ints> lock=off.");
    let a = args::parse(mind::process::args_str());
    if a.compatible != args::COMPATIBLE {
        mind::println!(
            "{} {} IS NO CONTROLLER THIS DRIVER SERVES: NOT DRIVEN",
            TAG,
            if a.compatible.is_empty() { "NO COMPATIBLE STRING" } else { a.compatible }
        );
        return;
    }
    if cap_info(SLOT_DISPLAY).0 != CAP_KIND_ENDPOINT {
        mind::println!("{} NO ORIENTATION CLIENT", TAG);
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO {
        mind::println!("{} NO I2C5 MMIO CAPABILITY IN SLOT_DEV0", TAG);
        return;
    }
    let Ok(mmio) = Mmio::map(SLOT_DEV0) else {
        mind::println!("{} I2C5 REGISTERS NOT MAPPED", TAG);
        return;
    };
    if mmio.len() != 4096 {
        mind::println!("{} EXPECTED ONE I2C5 PAGE, GOT {} BYTES", TAG, mmio.len());
        return;
    }

    let (clock_hz, whence) = match a.clock_hz {
        Some(hz) => (hz, "FROM ARGUMENT"),
        None => (args::DEFAULT_CLOCK_HZ, "ASSUMED DEFAULT"),
    };
    let i2c = match DwI2c::start(MmioBus(mmio), clock_hz, a.bus_hz) {
        Ok(i2c) => i2c,
        Err(dw_i2c::Fault::Unclocked) => {
            mind::println!("{} DW I2C5 READS ZERO: CLOCKS ARE GATED", TAG);
            return;
        }
        Err(e) => {
            mind::println!("{} DW I2C5 START FAILED: {:?}", TAG, e);
            return;
        }
    };
    mind::println!(
        "{} DW I2C5 VER {:#010x} AT {} HZ ({} HZ IN, {}; HCNT {} LCNT {} HOLD {})",
        TAG,
        i2c.comp_version,
        a.bus_hz,
        clock_hz,
        whence,
        i2c.timing.hcnt,
        i2c.timing.lcnt,
        i2c.timing.sda_hold
    );

    let mut accel = match Accel::probe_and_init(i2c, a.mount) {
        Ok(dev) => dev,
        Err(e) => {
            mind::println!("{} NO ACCELEROMETER DETECTED ON I2C5: {:?}", TAG, e);
            return;
        }
    };
    accel.mount = a.mount_for(accel.kind);
    mind::println!(
        "{} DETECTED {} AT {:#04x} (ID {:#04x}); POLLED EVERY {} MS (LOCK {})",
        TAG,
        accel.kind.name(),
        accel.kind.address(),
        accel.chip_id,
        a.poll_ms,
        if a.locked { "ON" } else { "OFF" }
    );

    if accel.kind != chip::ChipKind::Sc7a20 {
        mind::println!("{} UNCALIBRATED MOUNT, NO ROTATION", TAG);
        return;
    }
    let mut cfg = Config::DEFAULT;
    cfg.settle_samples = a.settle;
    cfg.allow_portrait_180 = a.allow_180;
    let mut classifier = Classifier::new(Orientation::Portrait0, a.locked, cfg);
    let mut reports = orient::Reports::default();
    let mut delivered = None;
    let mut failures = 0u32;
    let mut first_logged = false;
    let mut errors = 0u32;

    let mut fast = false;
    let mut due = mind::time::uptime_ms() + a.poll_ms as usize;
    let mut classify_at = 0;
    let mut stats = (0usize, 0usize);
    let mut fast_until = 0;
    loop {
        let now = mind::time::uptime_ms();
        if due > now { mind::time::sleep(due - now); }
        let now = mind::time::uptime_ms();
        if fast && now >= fast_until && accel.streaming(false).is_ok() { fast = false; }
        let period = if fast { 20 } else { a.poll_ms as usize };
        due = if due + period > now { due + period } else { now + period };
        match accel.fresh() {
            Ok(true) => {}
            Ok(false) => { if now >= classify_at { classifier.missed_sample(); } continue; }
            Err(_) => { classifier.missed_sample(); continue; }
        }
        let sample = match accel.read_sample() {
            Ok(s) => s,
            Err(e) => {
                classifier.missed_sample();
                errors = errors.saturating_add(1);
                if errors.is_power_of_two() {
                    mind::println!("{} SAMPLE READ FAILED: {:?} ({} SO FAR)", TAG, e, errors);
                }
                continue;
            }
        };
        if !first_logged {
            first_logged = true;
            mind::println!(
                "{} FIRST SAMPLE (MG): X={} Y={} Z={} (ORIENTATION {})",
                TAG,
                sample.x_mg,
                sample.y_mg,
                sample.z_mg,
                classifier.current().name()
            );
        }
        let at = mind::time::uptime_ms();
        let [x, y, z] = orient::axes(sample);
        let streaming = matches!(wire::with_timeout(40, || display::measured(Endpoint(SLOT_DISPLAY), x, y, z, at as u64)), Ok(Ok(true)));
        if streaming {
            if !fast { stats = (at, 0); }
            stats.1 += 1;
            if at - stats.0 >= 5000 {
                mind::println!("{} TILT {} FRESH REPORTS IN {} MS", TAG, stats.1 - 1, at - stats.0);
                stats = (at, 1);
            }
            fast_until = at + 1000;
        }
        if fast != streaming && accel.streaming(streaming).is_ok() {
            fast = streaming;
            due = at + if fast { 20 } else { a.poll_ms as usize };
        }
        // Changing the tilt sampling rate must not shorten the turn debounce.
        if at < classify_at { continue; }
        classify_at = at + a.poll_ms as usize;
        let Some(next) = reports.next(&mut classifier, sample, mind::time::uptime_ms()) else { continue; };
        // USB on the observer's right means a clockwise pixel turn into the portrait scan.
        let turn = match next {
            Orientation::Portrait0 => display::Orientation::Up,
            Orientation::Landscape90 => display::Orientation::Right,
            Orientation::Portrait180 => display::Orientation::Down,
            Orientation::Landscape270 => display::Orientation::Left,
        };
        let result = wire::with_timeout(100, || display::sensed(Endpoint(SLOT_DISPLAY), turn));
        let ok = matches!(result, Ok(Ok(())));
        reports.sent(next, mind::time::uptime_ms(), ok);
        if !ok {
            failures = failures.saturating_add(1);
            if failures.is_power_of_two() {
                mind::println!("{} ORIENTATION REFUSED: {:?} ({} SO FAR)", TAG, result, failures);
            }
        } else if delivered != Some(next) {
            delivered = Some(next);
            mind::println!("{} SENSED {} ({} DEG)", TAG, next.name(), next.degrees());
        }
    }
}
