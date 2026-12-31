#![no_std]
#![no_main]
// Ring 3 driver of a HID-over-I2C touch screen on an Intel LPSS (Serial IO) I2C controller (100006-DRV-0159): UN-F9B's
// Goodix GDIX1002 on its Alder Lake-N's DesignWare I2C. It lets the LPSS function out of reset, sets 400 kHz (ACPI's
// counts when init passes them), finds the device by its HID descriptor, powers and resets it, reads its report
// descriptor, asks for multi-touch reports, then reads its input register every poll-ms: no interrupt line is bound
// (the GPIO controller is not lent). The first contact down moves the pointer as a tablet's does, with the left
// button held, to the focused task through the input privilege, as nvt_ts and usb_hid send theirs.
// Slots: SLOT_DEV0 the function's BAR0 (registers only, no DMA); SLOT_PRIV the input privilege, without which touches
// are only logged. Arguments: i2c_hid/src/args.rs.
use mind::abi::{BootInfo, CAP_KIND_INPUT, CAP_KIND_MMIO, SLOT_DEV0, SLOT_PRIV};
use mind::dev::{cap_info, input_key, Mmio};
use mind::hid::{Contact, Orientation, Pointer, Touch, TouchPointer, CONTACTS};
use mind::mem::Pages;

mod args;
#[path = "../../jr510_accel/src/dw_i2c.rs"]
mod dw_i2c;
mod lpss;
mod proto;
mod xfer;

use dw_i2c::{DwI2c, Fault, RegBus, Timing};
use proto::{Descriptor, Input};

const TAG: &str = "[I2C_HID]";
/// The longest report descriptor and input report taken.
const REPORT_DESCRIPTOR_MAX: usize = 4096;
const INPUT_MAX: usize = 1024;
/// A held contact with no report for this long is let go.
const QUIET_MS: usize = 250;
/// How long a reset's empty answer is waited for, and the wait after SET_POWER ON (Linux's i2c-hid, v6.12).
const RESET_MS: usize = 1000;
const POWER_ON_MS: usize = 60;
/// Touches whose start and end are logged.
const LOGGED_TOUCHES: u32 = 16;

struct Regs(Mmio);
impl RegBus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}
impl lpss::Regs for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}

struct Bus { i2c: DwI2c<Regs>, depths: (u32, u32), address: u8 }
impl Bus {
    fn transfer(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Fault> { xfer::transfer(&mut self.i2c.bus, self.depths, self.address, write, read) }
}

fn hex_lines(what: &str, bytes: &[u8]) {
    for (n, chunk) in bytes.chunks(32).enumerate() {
        let mut line = mind::util::FixedBuf::<100>::new();
        for b in chunk { let _ = core::fmt::Write::write_fmt(&mut line, format_args!("{:02x}", b)); }
        mind::println!("{} {} +{:04x}: {}", TAG, what, n * 32, line.as_str());
    }
}

// The device at the first address that answers with Goodix's HID descriptor; until then nothing but the read of it is sent.
fn find(bus: &mut Bus, addresses: &[u8], register: u16) -> Option<Descriptor> {
    for &address in addresses {
        bus.address = address;
        let mut raw = [0u8; proto::DESCRIPTOR_BYTES];
        // A device asleep may miss its first address (Linux's i2c-hid probes twice, 400 us apart).
        let first = bus.transfer(&proto::register(register), &mut raw);
        let read = if matches!(first, Err(Fault::AddressNack(_))) { mind::time::sleep(1); bus.transfer(&proto::register(register), &mut raw) } else { first };
        match read {
            Err(Fault::AddressNack(_)) => { mind::println!("{} NO DEVICE AT {:#04x}", TAG, address); continue }
            Err(e) => { mind::println!("{} {:#04x}: THE HID DESCRIPTOR NOT READ: {:?}", TAG, address, e); continue }
            Ok(()) => {}
        }
        match proto::descriptor(&raw) {
            Ok(d) => {
                mind::println!("{} HID DESCRIPTOR AT {:#04x} REGISTER {:#06x}: VENDOR {:04X} PRODUCT {:04X} VERSION {:04X}; REPORT DESCRIPTOR {} BYTES AT {:#06x}, INPUT {:#06x} UP TO {} BYTES, OUTPUT {:#06x} UP TO {}, COMMAND {:#06x}, DATA {:#06x}",
                    TAG, address, register, d.vendor, d.product, d.revision, d.report_length, d.report_register, d.input_register, d.max_input, d.output_register, d.max_output, d.command_register, d.data_register);
                return Some(d);
            }
            Err(e) => { mind::println!("{} {:#04x} ANSWERS, BUT NOT WITH GOODIX'S HID DESCRIPTOR ({:?}): {:02x?}", TAG, address, e, raw); }
        }
    }
    None
}

// As Linux's i2c-hid does: SET_POWER ON and 60 ms (Goodix's Windows driver waits that long), RESET, reads of the
// input register until its empty answer (1 s at most), then SET_POWER ON and 60 ms again.
fn power_and_reset(bus: &mut Bus, d: &Descriptor, input: &mut [u8]) {
    let on = proto::set_power(d, proto::POWER_ON);
    if let Err(e) = bus.transfer(&on, &mut []) { mind::println!("{} SET_POWER ON REFUSED: {:?}", TAG, e); }
    mind::time::sleep(POWER_ON_MS);
    if let Err(e) = bus.transfer(&proto::reset(d), &mut []) { mind::println!("{} RESET REFUSED: {:?}", TAG, e); return; }
    let begun = mind::time::uptime_ms();
    let mut answered = false;
    for n in 1.. {
        mind::time::sleep(10);
        match bus.transfer(&[], input).map(|_| proto::input(input)) {
            Ok(Input::Empty) => { mind::println!("{} RESET ANSWERED (LENGTH 0) AT READ {} AFTER {} MS", TAG, n, mind::time::uptime_ms() - begun); answered = true; break }
            Ok(Input::Report(r)) => mind::println!("{} READ {} AFTER THE RESET: A REPORT OF {} BYTES, DROPPED", TAG, n, r.len()),
            Ok(Input::Bad(len)) => if n <= 4 { mind::println!("{} READ {} AFTER THE RESET: LENGTH {:#06x}", TAG, n, len) },
            Err(e) => if n <= 4 { mind::println!("{} READ {} AFTER THE RESET FAILED: {:?}", TAG, n, e) },
        }
        if mind::time::uptime_ms() - begun > RESET_MS { break; }
    }
    if !answered { mind::println!("{} NO EMPTY ANSWER TO THE RESET IN {} MS: GOING ON", TAG, RESET_MS); }
    if let Err(e) = bus.transfer(&on, &mut []) { mind::println!("{} SET_POWER ON AFTER THE RESET REFUSED: {:?}", TAG, e); }
    mind::time::sleep(POWER_ON_MS);
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("i2c_hid — HID-over-I2C touch screen on an Intel LPSS DesignWare I2C controller (UN-F9B's Goodix GDIX1002), polled; the first contact as the pointer.\nUsage: started by init with the function's index and addr=, hid=, clock=, fmcn=, poll-ms=, swap=, flip-x=, flip-y=.");
    let a = args::args(mind::process::args_str());
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO LPSS I2C REGISTERS IN SLOT_DEV0: NOT DRIVEN", TAG); return; }
    let Ok(mmio) = Mmio::map(SLOT_DEV0) else { mind::println!("{} ITS REGISTERS NOT MAPPED", TAG); return };
    if mmio.len() < lpss::SPAN { mind::println!("{} ITS BAR IS {} BYTES, FEWER THAN {}", TAG, mmio.len(), lpss::SPAN); return; }
    let mut regs = Regs(mmio);
    let caps = lpss::Regs::read(&mut regs, lpss::CAPS);
    let found = lpss::start(&mut regs);
    let (kind, idma) = lpss::kind(caps);
    match found {
        lpss::Found::NotDecoding => { mind::println!("{} DEVICE {}: ITS REGISTERS READ ALL ONES: THE FUNCTION IS NOT IN D0 OR DOES NOT DECODE (KRN'S TO SET)", TAG, a.device); return }
        lpss::Found::Reset(r) => mind::println!("{} DEVICE {}: LPSS {:?}{} (CAPS {:#010x}), RESETS {:#x} AS FOUND, LET GO", TAG, a.device, kind, if idma { " WITH ITS DMA" } else { "" }, caps, r),
    }
    if kind != lpss::Kind::I2c { mind::println!("{} NOT AN I2C FUNCTION: NOT DRIVEN", TAG); return; }
    let (clock_hz, whence) = match a.clock_hz { Some(hz) => (hz, "FROM ITS ARGUMENT"), None => (args::DEFAULT_CLOCK_HZ, "ASSUMED") };
    let mut i2c = match DwI2c::start(regs, clock_hz, a.bus_hz) {
        Ok(i2c) => i2c,
        Err(Fault::Unclocked) => { mind::println!("{} THE DESIGNWARE BLOCK READS 0 AFTER THE RESET: NOT CLOCKED", TAG); return }
        Err(e) => { mind::println!("{} THE DESIGNWARE BLOCK NOT STARTED: {:?}", TAG, e); return }
    };
    let timing = match a.counts {
        Some((hcnt, lcnt, sda_hold)) => { let t = Timing { speed: i2c.timing.speed, hcnt, lcnt, sda_hold }; xfer::load_timing(&mut i2c.bus, t); i2c.timing = t; "ACPI'S COUNTS" }
        None if a.bus_hz == 400_000 => { let t = xfer::fast_counts(clock_hz); xfer::load_timing(&mut i2c.bus, t); i2c.timing = t; "COMPUTED AS LINUX DOES FOR THIS LPSS" }
        None => "COMPUTED FROM THE CLOCK",
    };
    let depths = xfer::depths(RegBus::read(&mut i2c.bus, dw_i2c::IC_COMP_PARAM_1));
    mind::println!("{} DESIGNWARE {:#010x} AT {} HZ ({} HZ IN, {}; HCNT {} LCNT {} HOLD {}, {}); FIFOS {}/{}",
        TAG, i2c.comp_version, a.bus_hz, clock_hz, whence, i2c.timing.hcnt, i2c.timing.lcnt, i2c.timing.sda_hold, timing, depths.0, depths.1);
    let mut bus = Bus { i2c, depths, address: 0 };
    let Some(d) = find(&mut bus, a.addresses(), a.hid_register) else { mind::println!("{} NO HID DEVICE ANSWERED: ITS POWER OR RESET LINE MAY BE ACPI'S _PS0 TO RAISE (NO AML RUNS HERE)", TAG); return };
    let Some(mut input_pages) = Pages::new(INPUT_MAX) else { mind::println!("{} NO MEMORY", TAG); return };
    let max_input = (d.max_input as usize).min(INPUT_MAX);
    let input = &mut input_pages.as_mut_slice()[..max_input];
    power_and_reset(&mut bus, &d, input);
    let Some(mut descriptor_pages) = Pages::new(REPORT_DESCRIPTOR_MAX) else { mind::println!("{} NO MEMORY", TAG); return };
    let length = (d.report_length as usize).min(REPORT_DESCRIPTOR_MAX);
    let report_descriptor = &mut descriptor_pages.as_mut_slice()[..length];
    if let Err(e) = bus.transfer(&proto::register(d.report_register), report_descriptor) { mind::println!("{} THE REPORT DESCRIPTOR NOT READ: {:?}", TAG, e); return; }
    let digest = mind::sha256::digest(report_descriptor);
    mind::println!("{} REPORT DESCRIPTOR: {} BYTES, SHA-256 {:02x?}", TAG, length, &digest[..8]);
    hex_lines("REPORT DESCRIPTOR", report_descriptor);
    let touch = Touch::parse(report_descriptor);
    let pointer = Pointer::parse(report_descriptor);
    match &touch {
        Some(t) => mind::println!("{} TOUCH SCREEN: REPORT {}, {} CONTACTS, X {}..{} Y {}..{} (PHYSICAL {}..{} AND {}..{}, EXPONENT {}, UNIT {:#x}), CONTACT COUNT {}, DEVICE MODE {}",
            TAG, t.id, t.count, t.contacts[0].x.min, t.contacts[0].x.max, t.contacts[0].y.min, t.contacts[0].y.max, t.x_extent.min, t.x_extent.max, t.y_extent.min, t.y_extent.max,
            t.x_extent.exponent, t.x_extent.unit, if t.contact_count.is_some() { "GIVEN" } else { "NOT GIVEN" }, t.mode.map_or(0, |m| m.id)),
        None => mind::println!("{} NO TOUCH SCREEN COLLECTION IN THE REPORT DESCRIPTOR", TAG),
    }
    if let Some(p) = &pointer { mind::println!("{} A POINTER COLLECTION TOO: REPORT {}, {}", TAG, p.id, if p.absolute { "ABSOLUTE" } else { "RELATIVE" }); }
    if touch.is_none() && pointer.is_none() { mind::println!("{} NOTHING TO DRIVE: STOPPED", TAG); return; }
    // Multi-touch reports rather than a mouse's (Device Mode 2), as Linux's hid-multitouch asks for.
    if let (Some(t), true) = (&touch, a.mode) {
        let mut report = [0u8; 16];
        let mut command = [0u8; 32];
        if let Some((id, n)) = t.mode_report(2, &mut report) {
            let result = proto::set_report(&d, proto::REPORT_FEATURE, id, &report[..n], &mut command).map(|len| bus.transfer(&command[..len], &mut []));
            mind::println!("{} DEVICE MODE 2 (MULTI-TOUCH) TO FEATURE {}: {:?}", TAG, id, result);
        }
    }
    let privileged = cap_info(SLOT_PRIV).0 == CAP_KIND_INPUT;
    let orientation = Orientation { swap: a.swap, flip_x: a.flip_x, flip_y: a.flip_y };
    mind::println!("{} POLLED EVERY {} MS (NO INTERRUPT LINE: THE GPIO CONTROLLER IS NOT LENT), {} BYTES A READ, AXES {:?}{}", TAG, a.poll_ms, max_input, orientation,
        if privileged { "" } else { "; NO INPUT PRIVILEGE: TOUCHES ARE LOGGED, NONE GOES ON" });
    let send = |word: usize| if privileged { let _ = input_key(word, word, false); };
    let mut follower = touch.as_ref().map(|t| TouchPointer::new(t, orientation));
    let (mut reads, mut empty, mut reports, mut failed, mut bad, mut other, mut downs) = (0u64, 0u64, 0u64, 0u32, 0u32, 0u32, 0u32);
    let (mut last_report, mut slowest_us, mut first) = (mind::time::uptime_ms(), 0u64, true);
    loop {
        mind::time::sleep(a.poll_ms as usize);
        let begun = mind::time::monotonic_ns();
        let result = bus.transfer(&[], input);
        let took_us = (mind::time::monotonic_ns() - begun) / 1000;
        reads += 1;
        if took_us > slowest_us { slowest_us = took_us; if reads > 1 && slowest_us > 5_000 { mind::println!("{} A READ TOOK {} US", TAG, took_us); } }
        if let Err(e) = result {
            failed += 1;
            if failed.is_power_of_two() { mind::println!("{} A READ FAILED: {:?} ({} SO FAR OF {})", TAG, e, failed, reads); }
            continue;
        }
        let report = match proto::input(input) {
            Input::Empty => {
                empty += 1;
                if let Some(f) = follower.as_mut().filter(|f| f.down() && mind::time::uptime_ms() - last_report > QUIET_MS) {
                    f.release(&mut |w| send(w));
                    mind::println!("{} NO REPORT FOR {} MS WITH A CONTACT DOWN: LET GO", TAG, QUIET_MS);
                }
                continue
            }
            Input::Bad(len) => { bad += 1; if bad.is_power_of_two() { mind::println!("{} A READ'S LENGTH IS {:#06x} ({} SO FAR)", TAG, len, bad); } continue }
            Input::Report(r) => r,
        };
        reports += 1;
        last_report = mind::time::uptime_ms();
        if first { first = false; mind::println!("{} THE FIRST REPORT AFTER {} READS ({} EMPTY; THIS READ TOOK {} US): {:02x?}", TAG, reads, empty, took_us, &report[..report.len().min(48)]); }
        let mut contacts = [Contact::default(); CONTACTS];
        if let (Some(t), Some(f)) = (&touch, follower.as_mut()) {
            if let Some((n, count)) = t.contacts(report, &mut contacts) {
                let was = f.down();
                let mut at = (0, 0);
                f.feed(&contacts[..n], &mut |w| { if let Some((_, x, y, _)) = mind::abi::pointer_absolute_fields(w) { at = (x, y); } send(w) });
                if !was && f.down() {
                    downs += 1;
                    if downs <= LOGGED_TOUCHES {
                        let c = contacts[..n].iter().find(|c| c.tip).copied().unwrap_or_default();
                        mind::println!("{} TOUCH {} DOWN: CONTACT {} AT ({}, {}), THE POINTER AT ({}, {}) OF {}; {} CONTACTS IN THE REPORT, COUNT {:?}", TAG, downs, c.id, c.x, c.y, at.0, at.1, mind::abi::POINTER_SCALE, n, count);
                    }
                }
                if was && !f.down() && downs <= LOGGED_TOUCHES { mind::println!("{} TOUCH {} UP AT ({}, {}); {} REPORTS, {} READS SO FAR", TAG, downs, at.0, at.1, reports, reads); }
                continue;
            }
        }
        match &pointer {
            Some(p) if report.first() == Some(&p.id) || p.id == 0 => p.events(report, &mut |w| send(w)),
            _ => { other += 1; if other.is_power_of_two() { mind::println!("{} A REPORT NEITHER TOUCH NOR POINTER ({} SO FAR): {:02x?}", TAG, other, &report[..report.len().min(16)]); } }
        }
    }
}
