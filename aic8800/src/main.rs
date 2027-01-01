#![no_std]
#![no_main]
// Ring 3 driver of the Orange Pi 4 Pro's AIC8800D80 Wi-Fi on the A733's SDC1 (205-DRV-0141), its first stages: the card
// selected on one line at identification speed and both functions identified (CMD5, CMD52, CIS); then four lines,
// the firmware from data/firmware/aic8800d80/ (scripts/firmware/aic8800d80.py fetches it; never in the image) loaded
// and started as aicbsp does; then the radio started. With a wlanfm endpoint in SLOT_SERVICE it serves idl/wlanfm.wit
// 1.1 to `wlan` (serve.rs, radio.rs: the WPA2 exchange on the host); without one, one passive scan per band whose
// networks are said, sending no frame (every channel listen-only). SLOT_DEV0: SDC1's page; SLOT_VFS: a read-only scope of
// data/firmware/aic8800d80 (205-KRN-0388). Arguments from init: the compatible string, `hz=` the card clock at
// divider 0, `rails=pmic` (it reads BLDO5 and CLDO1 itself through SLOT_DEV1, a client of sunxi_i2c#1, before any
// command: 205-KRN-0389), `pins=sdc1`, `wlan=ready`, `reset=own`. SDC1's line (SPI 162) in SLOT_IRQ for the chip's own interrupt; commands are polled (205-DRV-0192).
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_IRQ, CAP_KIND_MMIO, SLOT_DEV0, SLOT_IRQ, SLOT_SERVICE, SLOT_VFS};
use mind::ipc::Endpoint;
use mind::dev::{cap_info, Irq, Mmio};
use mind::mem::Pages;

#[allow(dead_code)]
#[path = "../../sunxi_mmc/src/host.rs"]
mod host;
#[allow(dead_code)]
#[path = "../../sunxi_mmc/src/sdio.rs"]
mod sdio;
#[allow(dead_code)]
#[path = "../../common/a733_rails.rs"]
mod a733_rails;
#[allow(dead_code)]
mod bus;
#[allow(dead_code)]
mod data;
#[allow(dead_code)]
mod discover;
#[allow(dead_code)]
mod fw;
#[allow(dead_code)]
mod identify;
mod line;
#[allow(dead_code)]
mod msg;
mod queue;
#[allow(dead_code)]
mod radio;
mod reorder;
#[allow(dead_code)]
mod scan;
mod serve;

use discover::{Rails, Setup};

const TAG: &str = "[AIC8800]";
// The firmware's directory, which init lends as the scope's root (205-KRN-0388): files are named from it.
const DIR: &str = "data/firmware/aic8800d80/";
const SCAN_NS: u64 = 20_000_000_000;
// How long the firmware is given after its start before the first request, and how many of its records are said.
const FIRMWARE_WAIT_NS: u64 = 500_000_000;
const RECORDS_SAID: u32 = 16;

/// The files the load may read: name, size, SHA-256, as scripts/firmware/aic8800d80.py pins them.
struct Pinned { name: &'static str, bytes: usize, sha256: &'static str }
const FILES: [Pinned; 5] = [
    Pinned { name: "fw_adid_8800d80_u02.bin", bytes: 1_708, sha256: "a526cbd02fcdc495f049f3ad6b5933cb08cd984b16790c716a060d582fee1a56" },
    Pinned { name: "fw_patch_8800d80_u02.bin", bytes: 24_744, sha256: "4ad4eede4d347c45ed61b23508e7843dc884f0e411bf957f95410001d0cfc4d0" },
    Pinned { name: "fw_patch_table_8800d80_u02.bin", bytes: 23_288, sha256: "5ff184105fdc4c4679e026418f4da293efec8df02a3a3ca22cee723c17df4a60" },
    Pinned { name: "fmacfw_8800d80_u02.bin", bytes: 341_212, sha256: "55b5a20865aca7cd2edaae1733a36da45d2b0b29060bc243d8e9ec212e139f6c" },
    Pinned { name: "fmacfw_8800d80_h_u02.bin", bytes: 341_260, sha256: "ae8d548df96c132c445f888b91eab5ef03c19991b8bdef4fc12ebfcbf9f953e7" },
];

pub(crate) fn say(args: core::fmt::Arguments) { mind::println!("{} {}", TAG, args); }

struct Regs(Mmio);
impl host::Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}
struct System;
impl host::Clock for System {
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&mut self) { let _ = mind::time::sleep(1); }
}

fn hex32(text: &str) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    if text.len() != 64 { return None; }
    for (k, byte) in out.iter_mut().enumerate() { *byte = u8::from_str_radix(text.get(2 * k..2 * k + 2)?, 16).ok()?; }
    Some(out)
}

#[allow(dead_code)]
#[derive(Debug)]
enum FileError { Grant, Open(mind::fs::Error), Size(usize), Memory, Read(mind::sys::Error), Short, Hash }

/// One pinned file read whole and checked by its size and SHA-256.
fn load(file: &Pinned) -> Result<Pages, FileError> {
    if cap_info(SLOT_VFS).0 != CAP_KIND_ENDPOINT { return Err(FileError::Grant); }
    mind::idl::wire::with_timeout(2_000, || {
        let handle = mind::fs::File::open(file.name).map_err(FileError::Open)?;
        if handle.size() != file.bytes { return Err(FileError::Size(handle.size())); }
        let mut bytes = Pages::new(file.bytes).ok_or(FileError::Memory)?;
        let mut at = 0;
        for chunk in bytes.as_mut_slice()[..file.bytes].chunks_mut(mind::fs::CHUNK) {
            let count = handle.read_at(at, chunk).map_err(FileError::Open)?;
            if count != chunk.len() { return Err(FileError::Short); }
            at += count;
        }
        if Some(mind::sha256::digest(&bytes.as_slice()[..file.bytes])) != hex32(file.sha256) { return Err(FileError::Hash); }
        Ok(bytes)
    })
}

/// The firmware files for fw::load, each read and checked on first use.
struct Store { held: [Option<Pages>; FILES.len()], said: [bool; FILES.len()] }
impl Store {
    // The load names files as Linux keeps them (aic8800d80/<file>); the scope's root is that directory already.
    fn index(name: &str) -> Option<usize> { let base = name.rsplit('/').next().unwrap_or(name); FILES.iter().position(|f| f.name == base) }
    fn get(&mut self, name: &str) -> Option<&[u8]> {
        let Some(k) = Self::index(name) else { say(format_args!("{}: NOT A FILE THIS DRIVER PINS", name)); return None };
        if self.held[k].is_none() && !self.said[k] {
            match load(&FILES[k]) {
                Ok(pages) => { say(format_args!("{}{}: {} BYTES, SHA-256 AS PINNED", DIR, name, FILES[k].bytes)); self.held[k] = Some(pages); }
                Err(e) => { say(format_args!("{}{}: NOT TAKEN ({:?})", DIR, name, e)); self.said[k] = true; }
            }
        }
        self.held[k].as_ref().map(|p| &p.as_slice()[..FILES[k].bytes])
    }
}
impl fw::Files for Store {
    fn size(&mut self, name: &str) -> Option<usize> { self.get(name).map(|b| b.len()) }
    fn read(&mut self, name: &str, offset: usize, out: &mut [u8]) -> bool {
        match self.get(name) { Some(b) if offset + out.len() <= b.len() => { out.copy_from_slice(&b[offset..offset + out.len()]); true } _ => false }
    }
}

// Bytes as text for the log, anything not printable as '.'.
struct Text<'a>(&'a [u8]);
impl core::fmt::Display for Text<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for &b in self.0 { core::fmt::Write::write_char(f, if (0x20..0x7f).contains(&b) { b as char } else { '.' })?; }
        Ok(())
    }
}
struct Mac([u8; 6]);
impl core::fmt::Display for Mac {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let m = self.0;
        write!(f, "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5])
    }
}

// A register as read: its value, a failed read ("--"), or one not read (".."), as 0x04's read is the receive's.
#[derive(Clone, Copy)]
enum Byte { Read(u8), Failed, Skipped }
impl core::fmt::Display for Byte {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self { Byte::Read(b) => write!(f, "{:02x}", b), Byte::Failed => f.write_str("--"), Byte::Skipped => f.write_str("..") }
    }
}

// The CCCR (I/O enable and ready, interrupt enable and pending), both functions' block sizes, and functions 1 and 2's
// registers 0x00..=0x0A, said as read; the receive status 0x04 only when `status`.
fn say_registers<S: bus::Sdio>(sdio: &mut S, when: &str, status: bool) {
    let mut r = |function: u8, address: u32| sdio.read_byte(function, address).map_or(Byte::Failed, Byte::Read);
    let cccr = [r(0, 0x02), r(0, 0x03), r(0, 0x04), r(0, 0x05), r(0, 0x111), r(0, 0x110), r(0, 0x211), r(0, 0x210)];
    say(format_args!("REGISTERS {}: CCCR IOE {} IOR {} IEN {} INT {}; BLOCK F1 {}{} F2 {}{}", when, cccr[0], cccr[1], cccr[2], cccr[3], cccr[4], cccr[5], cccr[6], cccr[7]));
    for function in [bus::WLAN, 2] {
        let mut v = [Byte::Skipped; 11];
        for (address, slot) in v.iter_mut().enumerate() {
            if address as u32 != bus::MISC_INT_STATUS || status { *slot = r(function, address as u32); }
        }
        say(format_args!("REGISTERS {} F{}: {} {} {} {} {} {} {} {} {} {} {} (0x00..0x0A)", when, function, v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8], v[9], v[10]));
    }
}

// The firmware's first records after its start, said (at most RECORDS_SAID), for FIRMWARE_WAIT_NS before any request.
fn wait_for_firmware<S: bus::Sdio>(ctl: &mut msg::Control<S>) {
    let start = mind::time::monotonic_ns();
    let (mut records, mut said) = (0u32, 0u32);
    while mind::time::monotonic_ns() - start < FIRMWARE_WAIT_NS {
        let polled = ctl.poll(&mut |record| {
            records += 1;
            if said >= RECORDS_SAID { return; }
            said += 1;
            match record {
                bus::Record::Print(text) => say(format_args!("FIRMWARE: {}", Text(&text[..text.len().min(120)]))),
                bus::Record::Message(bytes) => match msg::message(bytes) {
                    Ok(m) => say(format_args!("FIRMWARE MESSAGE {} ({:#06x}), {} BYTES", msg::name(m.id), m.id, m.param.len())),
                    Err(e) => say(format_args!("FIRMWARE MESSAGE UNREAD: {:?}", e)),
                },
                bus::Record::Data(b) => say(format_args!("FIRMWARE DATA RECORD, {} BYTES", b.len())),
                bus::Record::DataConfirm(b) => say(format_args!("FIRMWARE DATA CONFIRM, {} BYTES", b.len())),
                bus::Record::Other(kind, b) => say(format_args!("FIRMWARE RECORD OF TYPE {:#04x}, {} BYTES", kind, b.len())),
            }
        });
        match polled {
            Ok(true) => {}
            Ok(false) => { let _ = mind::time::sleep(5); }
            Err(e) => { say(format_args!("FIRMWARE WAIT: READ FAILED: {:?}", e)); break; }
        }
    }
    say(format_args!("FIRMWARE WAIT: {} RECORDS IN {} MS", records, (mind::time::monotonic_ns() - start) / 1_000_000));
}

fn word<'a>(args: &'a str, key: &str) -> Option<&'a str> {
    args.split_whitespace().find_map(|w| w.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
}

// BLDO5 and CLDO1 read by the driver itself through its client of sunxi_i2c#1 (SLOT_DEV1), before any command to the
// card (205-KRN-0389): the three registers, each one byte.
fn read_rails() -> Result<Rails, &'static str> {
    if cap_info(a733_rails::PMIC_SLOT).0 != CAP_KIND_ENDPOINT { return Err("NO PMIC CLIENT IN ITS SLOT"); }
    let mut bytes = [0u8; 3];
    for (k, &register) in a733_rails::REGISTERS.iter().enumerate() {
        let mut got = None;
        // Three tries, 10 ms apart; each failure is said with what the bus or the call answered.
        for attempt in 0..3 {
            let mut out = [0u8; 1];
            match mind::idl::i2c::transfer(Endpoint(a733_rails::PMIC_SLOT), a733_rails::AXP8191, &[register], 1, &mut out) {
                Ok(Ok(1)) => { got = Some(out[0]); break; }
                other => say(format_args!("AXP8191 +{:#04x} TRY {}: {:?}", register, attempt + 1, other)),
            }
            let _ = mind::time::sleep(10);
        }
        bytes[k] = got.ok_or("AN AXP8191 RAIL REGISTER NOT READ")?;
    }
    let (bldo5_uv, cldo1_uv) = a733_rails::read(bytes[0], bytes[1], bytes[2]);
    say(format_args!("RAILS READ: AXP8191 0x21 {:#04x}, BLDO5 {} UV, CLDO1 {} UV", bytes[0], bldo5_uv, cldo1_uv));
    Ok(Rails::Read { bldo5_uv, cldo1_uv })
}

// R_PIO's page with PM1 and PM3 outputs, as init made them.
fn pins() -> Result<Mmio, &'static str> {
    if cap_info(a733_rails::R_PIO_SLOT).0 != CAP_KIND_MMIO { return Err("NO R_PIO PAGE"); }
    let pins = Mmio::map(a733_rails::R_PIO_SLOT).map_err(|_| "R_PIO NOT MAPPED")?;
    if pins.len() < a733_rails::PM_DATA + 4 { return Err("R_PIO PAGE SHORT"); }
    if pins.read32(a733_rails::PM_MUX) & 0xF0F0 != 0x1010 { return Err("PM1 AND PM3 ARE NOT OUTPUTS"); }
    Ok(pins)
}

// PM1 alone in R_PIO's PM data register (bank M at +0x30: data at +0x40), read, cleared, set, with Bluetooth's wake low from
// the start; the other PM bits kept.
fn pulse_reg_on() -> Result<u32, &'static str> {
    let pins = pins()?;
    let data = pins.read32(a733_rails::PM_DATA);
    pins.write32(a733_rails::PM_DATA, data & !(a733_rails::WLAN_REG_ON | a733_rails::BT_WAKE));
    let _ = mind::time::sleep(a733_rails::REG_ON_LOW_MS);
    let low = pins.read32(a733_rails::PM_DATA);
    pins.write32(a733_rails::PM_DATA, low | a733_rails::WLAN_REG_ON);
    let _ = mind::time::sleep(a733_rails::REG_ON_HIGH_MS);
    Ok(pins.read32(a733_rails::PM_DATA))
}

// PM3 high: with the patches in, this edge wakes the chip's Bluetooth, which bt_hci asks over UART1 (205-BLT-0017).
fn wake_bluetooth() -> Result<u32, &'static str> {
    let pins = pins()?;
    pins.write32(a733_rails::PM_DATA, pins.read32(a733_rails::PM_DATA) | a733_rails::BT_WAKE);
    Ok(pins.read32(a733_rails::PM_DATA))
}

fn setup(args: &str, length: usize) -> Result<Setup, &'static str> {
    // Since 205-KRN-0389 the rails are read, never taken on trust: `rails=pmic` alone is accepted.
    let rails = match word(args, "rails") {
        Some(r) if r.starts_with("pmic") => match read_rails() {
            Ok(rails) => rails,
            // init read the same three registers before it drove the pins (205-KRN-0389): its values are taken, said so.
            Err(why) => {
                let mut v = r.split(',').skip(1).map(|x| x.parse::<u32>().ok());
                match (v.next().flatten(), v.next().flatten()) {
                    (Some(bldo5_uv), Some(cldo1_uv)) => { say(format_args!("{}: INIT'S READ TAKEN, BLDO5 {} UV, CLDO1 {} UV", why, bldo5_uv, cldo1_uv)); Rails::Read { bldo5_uv, cldo1_uv } }
                    _ => return Err(why),
                }
            }
        },
        Some(_) => return Err("RAILS NOT READ BY MIND (rails=pmic EXPECTED)"),
        None => return Err("NO rails= ARGUMENT"),
    };
    let hz = word(args, "hz").and_then(|v| v.parse::<u64>().ok()).ok_or("NO hz= ARGUMENT")?;
    Ok(Setup {
        base: 0x0402_1000, length, rails,
        pg0_to_pg5_sdc1: word(args, "pins") == Some("sdc1"),
        wlan_ready: word(args, "wlan") == Some("ready"),
        exclusive_reset: word(args, "reset") == Some("own"),
        card_base_hz: hz,
    })
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("aic8800 — driver of the Orange Pi 4 Pro's AIC8800D80 Wi-Fi on the A733's SDC1: identification, firmware load,\none passive scan (205-DRV-0141).\nUsage: started by init.");
    run(mind::process::args_str());
    // It stays, whatever happened: a service that ends would count against a trial boot's health.
    loop { let _ = mind::time::sleep(60_000); }
}

/// The chip from its reset to a bus at its working clock, `limit` at most, everything found said; None: it said why not.
fn select(port: &mut host::Host<Regs, System>, clocks: sdio::Clocks, base_hz: u64, limit: u64) -> Option<discover::Speed> {
    // WLAN_REG_ON low, then high, at each start: a card left selected by an earlier start answers CMD5 again.
    match pulse_reg_on() {
        Ok(data) => say(format_args!("WLAN_REG_ON PULSED: LOW {} MS, HIGH {} MS (PM DATA {:#04x})", a733_rails::REG_ON_LOW_MS, a733_rails::REG_ON_HIGH_MS, data)),
        Err(why) => say(format_args!("WLAN_REG_ON NOT PULSED: {}; GOING ON WITH INIT'S PULSE AT BOOT", why)),
    }
    let start = mind::time::monotonic_ns();
    // Selection, then each function's identity said whatever it is (the first board run refused an identity unseen).
    // Five tries 300 ms apart: a card left selected by an earlier start may take longer to come back after its reset.
    let mut selected = None;
    for attempt in 1..=5 {
        match sdio::init(port, clocks, false) {
            Ok(card) => { selected = Some(card); break; }
            Err(e) => { say(format_args!("SELECTION TRY {} FAILED: {:?}", attempt, e)); let _ = mind::time::sleep(300); }
        }
    }
    let Some(card) = selected else { return None };
    say(format_args!("CARD: RCA {:#06x}, OCR {:#010x}, {} FUNCTIONS, MEMORY {}, CCCR/SDIO {:#04x}, CAPABILITY {:#04x}, MANFID {:04x}:{:04x}",
        card.rca, card.ocr, card.functions, card.memory, card.revision, card.capability, card.vendor, card.device));
    for f in 1..=card.functions.min(7) {
        let class = sdio::read_byte(port, 0, sdio::fbr(f)).map(|b| b & 15);
        say(format_args!("FUNCTION {}: CLASS {:?}, CIS MANFID {:x?}", f, class, identify::identity(port, f)));
    }
    let d80 = match identify::probe(port, &card) {
        Ok(d80) => d80,
        Err(e) if card.vendor == 0xc8a1 => { say(format_args!("NOT THE D80 PAIR SEEN ON LINUX ({:?}); AN AICSEMI CARD: GOING ON, FUNCTION 1 TAKEN AS THE WI-FI'S", e)); identify::D80 { wlan: 1, bsp: 2 } }
        Err(e) => { say(format_args!("IDENTIFICATION FAILED: {:?}", e)); return None; }
    };
    say(format_args!("CARD: RCA {:#06x}, OCR {:#010x}, {} FUNCTIONS, MEMORY {}, CCCR/SDIO {:#04x}, CAPABILITY {:#04x}, MANFID {:04x}:{:04x}, BLOCK {}, SPEED {:#04x}",
        card.rca, card.ocr, card.functions, card.memory, card.revision, card.capability, card.vendor, card.device, card.block_max, card.speed));
    say(format_args!("FUNCTIONS: {} IS C8A1:0082 (WI-FI), {} IS C8A1:0182 (BSP), CLASS 07; IN {} MS", d80.wlan, d80.bsp, (mind::time::monotonic_ns() - start) / 1_000_000));
    match discover::raise(port, &card, base_hz, limit) {
        Ok(speed) => { say(format_args!("BUS: {} LINE(S) AT {} KHZ, {} SPEED{}", if speed.four { 4 } else { 1 }, speed.hz / 1000, if speed.high { "HIGH" } else { "DEFAULT" },
            if speed.fell_back { "; THE CARD DID NOT ANSWER ALIKE AT HIGH SPEED" } else { "" })); Some(speed) }
        Err(e) => { say(format_args!("BUS WIDTH OR CLOCK NOT SET ({:?}): NO FIRMWARE LOAD", e)); None }
    }
}

fn run(args: &str) {
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { say(format_args!("NO REGISTERS IN SLOT_DEV0: NOT DRIVEN")); return; }
    let Ok(registers) = Mmio::map(SLOT_DEV0) else { say(format_args!("SDC1'S PAGE NOT MAPPED: NOT DRIVEN")); return };
    if registers.len() < host::SPAN { say(format_args!("SDC1'S PAGE IS {} BYTES: SHORT", registers.len())); return; }
    let setup = match setup(args, registers.len()) { Ok(s) => s, Err(why) => { say(format_args!("{}: NOT DRIVEN", why)); return } };
    let clocks = match setup.clocks() { Ok(c) => c, Err(e) => { say(format_args!("SETUP REFUSED ({:?}) FOR {:?}", e, args)); return } };
    let mut regs = Regs(registers);
    let version = match discover::found(&mut regs) {
        Ok(found) => {
            if let Some(words) = found.stopped { say(format_args!("THE DRIVER BEFORE THIS ONE WAS STOPPED IN A TRANSFER ({:x?}: GCTRL, IMASK|IDIE, DMAC, CMD, STATUS): SDC1 AND THE CHIP ARE RESET", words)); }
            found.version
        }
        Err(discover::Error::Controller(v)) => { say(format_args!("SDC1 REVISION {:#010x}, NOT {:#010x} OR {:#010x}: NOT TOUCHED", v, discover::VERSIONS[0], discover::VERSIONS[1])); return; }
        Err(e) => { say(format_args!("SDC1 NOT IDLE ({:x?}: GCTRL, IMASK|IDIE, DMAC, CMD, STATUS): NOT TOUCHED", e)); return; }
    };
    let mut port = host::Host::new(regs, System, true);
    let kept = port.kept();
    say(format_args!("SDC1 FOUND: REVISION {:#010x}, CLKCR {:#010x}, WIDTH {}, NTSR {:#010x}; IDENTIFICATION DIVIDER {} FROM {} HZ", version, kept.clkcr, kept.width, kept.ntsr, clocks.ident, setup.card_base_hz));
    let mut files = Store { held: [None, None, None, None, None], said: [false; FILES.len()] };
    let mut table = [0u8; 24 * 1024];
    let mut log = |step: fw::Step<'_>| match step {
        fw::Step::Print(text) => say(format_args!("FIRMWARE: {}", Text(&text[..text.len().min(120)]))),
        fw::Step::Uploaded(name, address, bytes) => say(format_args!("UPLOADED {} AT {:#x}: {} BYTES", name, address, bytes)),
        other => say(format_args!("LOAD: {:?}", other)),
    };
    // The bus was tried by reads alone when it was raised: a chip that does not take its firmware at high speed is started
    // again, from its reset, and gets it at 25 MHz (205-DRV-0193).
    let mut limit = sdio::HIGH_HZ;
    // The longest read of the chip, and the frames received until the station takes them (205-DRV-0197).
    let (Some(mut read), Some(mut frames), Some(mut early)) = (Pages::new(msg::RX_MAX), Pages::new(radio::FRAMES_BYTES), Pages::new(reorder::BYTES)) else { say(format_args!("NO MEMORY FOR THE RECEIVED FRAMES")); return };
    let mut ctl = loop {
        let Some(speed) = select(&mut port, clocks, setup.card_base_hz, limit) else { return };
        let start = mind::time::monotonic_ns();
        let mut ctl = msg::Control::new(port, read.as_mut_slice());
        let again = match bus::init(&mut ctl.sdio) {
            Err(e) => { say(format_args!("FUNCTION 1 SET-UP FAILED: {:?}", e)); true }
            Ok(_) => match fw::load(&mut ctl, &mut files, &fw::Options::DEFAULT, &mut table, &mut log) {
                Ok(booted) => {
                    say(format_args!("FIRMWARE RUNNING: {:?}, IMAGE VERSION {:#010x}, BOOT STATUS {:#x}, IN {} MS", booted.chip, booted.version, booted.boot_status, (mind::time::monotonic_ns() - start) / 1_000_000));
                    break ctl;
                }
                Err(e) => {
                    say(format_args!("FIRMWARE LOAD FAILED: {:?}; MESSAGES SENT {}, READS {}, STRAY {}", e, ctl.counts.sent, ctl.counts.reads, ctl.counts.stray));
                    !matches!(e, fw::LoadError::Missing(_) | fw::LoadError::Table(_))
                }
            }
        };
        if !(again && speed.high) { return; }
        say(format_args!("THE CHIP IS STARTED AGAIN, ITS BUS AT 25 MHZ OR LESS"));
        limit = sdio::DATA_HZ;
        port = ctl.sdio;
        port.phases(false);
    };
    // Every channel listen-only: no probe request leaves the radio in this build.
    let mut two = [msg::Channel { freq: 0, band: 0, flags: 0, tx_power: 0 }; 13];
    let mut five = [msg::Channel { freq: 0, band: 0, flags: 0, tx_power: 0 }; 25];
    let n2 = fw::channels(&fw::CHANNELS_2G4, 20, &mut two);
    let n5 = fw::channels(&fw::CHANNELS_5G, 20, &mut five);
    for c in two.iter_mut().chain(five.iter_mut()) { c.flags |= msg::CHAN_NO_IR; }
    let config = fw::RadioConfig { tx_power: msg::TxPower::DEFAULT, xtal: None, me: msg::MeConfig::WIDE, two: &two[..n2], five: &five[..n5], mac: None, coex: true };
    let mut stray = 0;
    // Linux's first request comes well after the start, once its probe set function 1 up again: wait, then that set-up,
    // with the registers said at each step (205-DRV-0141, the second bench boot's timeout).
    say_registers(&mut ctl.sdio, "AFTER THE START", false);
    wait_for_firmware(&mut ctl);
    say_registers(&mut ctl.sdio, "AFTER THE WAIT", false);
    let mut look = |ctl: &mut msg::Control<_>, stage: fw::Stage| match stage {
        fw::Stage::Enabled => say_registers(&mut ctl.sdio, "ENABLED AGAIN", false),
        fw::Stage::Woken(sleep) => say(format_args!("WAKE WORD GIVEN: SLEEP REGISTER {:#04x} 5 MS LATER, {}", sleep, if sleep & bus::AWAKE != 0 { "AWAKE" } else { "NOT AWAKE" })),
        fw::Stage::Ready(taken) => {
            match taken {
                Some(n) => say(format_args!("WAKE WORD TAKEN AFTER {} POLLS OF INTR_TO_DEVICE", n)),
                None => say(format_args!("WAKE WORD NOT TAKEN: INTR_TO_DEVICE BIT 0 STILL SET AFTER {} POLLS", bus::TAKE_POLLS)),
            }
            say_registers(&mut ctl.sdio, "BEFORE THE FIRST REQUEST", false);
        }
        fw::Stage::First(confirmed) => {
            say(format_args!("FIRST REQUEST (MM_SET_STACK_START_REQ) {}", if confirmed { "CONFIRMED" } else { "NOT CONFIRMED" }));
            say_registers(&mut ctl.sdio, "AFTER THE FIRST REQUEST", !confirmed);
        }
    };
    let started = fw::start_observed(&mut ctl, &config, &mut stray, &mut look);
    // Whether the Wi-Fi started or not: the Bluetooth half runs from the patches.
    match wake_bluetooth() {
        Ok(data) => say(format_args!("BLUETOOTH'S WAKE RAISED (PM DATA {:#04x})", data)),
        Err(why) => say(format_args!("BLUETOOTH'S WAKE NOT RAISED: {}", why)),
    }
    let radio = match started {
        Ok(r) => r,
        Err(e) => { say(format_args!("RADIO START FAILED: {:?}; STRAY {}", e, stray)); return; }
    };
    say(format_args!("RADIO: FIRMWARE {}, MAC {}, 5 GHZ {}, LMAC {:#010x}, VIF {}, AWAKE {}, STRAY {}", Text(&radio.version[..radio.version_len]), Mac(radio.mac), radio.five_ghz, radio.lmac.lmac, radio.vif, radio.awake, stray));
    if cap_info(SLOT_SERVICE).0 == CAP_KIND_ENDPOINT {
        // Every channel stays listen-only until the station sets its country's limits.
        let mut channels = [0u8; fw::CHANNELS_2G4.len() + fw::CHANNELS_5G.len()];
        let n = fw::CHANNELS_2G4.len();
        channels[..n].copy_from_slice(&fw::CHANNELS_2G4);
        let m = if radio.five_ghz { channels[n..].copy_from_slice(&fw::CHANNELS_5G); channels.len() } else { n };
        // The chip's interrupt ends the same wait as a request (205-DRV-0192); without the line the chip is asked every 10 ms.
        let irq = (cap_info(SLOT_IRQ).0 == CAP_KIND_IRQ).then_some(Irq(SLOT_IRQ)).filter(|line| match line.bind(Endpoint::SERVICE) {
            Ok(()) => true,
            Err(e) => { say(format_args!("THE CHIP'S LINE NOT BOUND ({:?})", e)); false }
        });
        say(format_args!("THE CHIP IS READ {}", if irq.is_some() { "WHEN ITS INTERRUPT COMES" } else { "EVERY 10 MS: NO LINE" }));
        serve::run(radio::Radio::new(ctl, (frames.as_mut_slice(), early.as_mut_slice()), radio.vif, radio.mac, radio.five_ghz, &channels[..m], random, say), irq);
    }
    for (band, list) in [("2.4 GHZ", &two[..n2]), ("5 GHZ", &five[..n5])] {
        if band == "5 GHZ" && !radio.five_ghz { continue; }
        passive(&mut ctl, radio.vif, band, list);
    }
    say(format_args!("DONE: NOTHING JOINED, NO FRAME SENT; MESSAGES {}, READS {}, RECORDS {}, BAD {}", ctl.counts.sent, ctl.counts.reads, ctl.counts.records, ctl.counts.bad));
}

// A fresh value for a handshake's SNonce from the CPU's generator; false when it has none.
fn random(out: &mut [u8; 32]) -> bool { mind::random::fill(out) }

// One passive scan of `channels`, each network said once: SCANU_START_CFM_ADDTIONAL accepts the request, and
// SCANU_START_CFM ends the scan (aic8800_fdrv: rwnx_send_scanu_req and rwnx_rx_scanu_start_cfm).
fn passive<S: bus::Sdio>(ctl: &mut msg::Control<S>, vif: u8, band: &str, channels: &[msg::Channel]) {
    let param = match scan::start(vif, channels, &[], false) { Ok(p) => p, Err(e) => { say(format_args!("{} SCAN NOT BUILT: {:?}", band, e)); return } };
    if let Err(e) = ctl.post(msg::SCANU_START_REQ, &param) { say(format_args!("{} SCAN NOT SENT: {:?}", band, e)); return; }
    let start = mind::time::monotonic_ns();
    let (mut heard, mut bad, mut ended, mut surveys) = (0u32, 0u32, None, 0u32);
    let mut seen = [[0u8; 6]; 64];
    while ended.is_none() && mind::time::monotonic_ns() - start < SCAN_NS {
        let polled = ctl.poll(&mut |record| {
            let bus::Record::Message(bytes) = record else { return };
            let Ok(m) = msg::message(bytes) else { bad += 1; return };
            match m.id {
                msg::SCANU_RESULT_IND => match scan::result(m.param) {
                    Ok(h) => {
                        let k = heard as usize;
                        if seen[..k.min(64)].contains(&h.bssid) { return; }
                        if k < 64 { seen[k] = h.bssid; }
                        heard += 1;
                        say(format_args!("{} NET {}: CH {}, {} DBM, {}{}{}, SSID {} BYTES \"{}\"", band, heard, h.channel, h.rssi,
                            if h.privacy() { "PRIVACY" } else { "OPEN" }, if h.rsn.is_empty() { "" } else { " RSN" }, if h.wpa.is_empty() { "" } else { " WPA" }, h.ssid.len(), Text(h.ssid)));
                    }
                    Err(_) => bad += 1,
                },
                msg::SCANU_START_CFM => ended = Some(scan::done(m.param)),
                msg::SCANU_START_CFM_ADDTIONAL => say(format_args!("{} SCAN ACCEPTED: {:02x?}", band, &m.param[..m.param.len().min(8)])),
                msg::MM_CHANNEL_SURVEY_IND => surveys += 1,
                id => say(format_args!("{} SCAN: MESSAGE {} ({:#06x})", band, msg::name(id), id)),
            }
        });
        match polled {
            Ok(true) => {}
            Ok(false) => { let _ = mind::time::sleep(5); }
            Err(e) => { say(format_args!("{} SCAN READ FAILED: {:?}", band, e)); return; }
        }
    }
    say(format_args!("{} SCAN: {} NETWORKS, {} UNREAD, {} CHANNEL SURVEYS, END {:?}, IN {} MS", band, heard, bad, surveys, ended, (mind::time::monotonic_ns() - start) / 1_000_000));
}
