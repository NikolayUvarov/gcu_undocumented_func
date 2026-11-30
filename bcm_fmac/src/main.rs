#![no_std]
#![no_main]
// Ring 3 driver of a Broadcom FullMAC Wi-Fi chip on the Allwinner SD/MMC controller's SDIO slot (100004-MOB-0015): the
// Orange Pi Zero Plus 2's AP6212, a BCM43430A1 on the H5's mmc1. Its registers in SLOT_DEV0 (the node init lends; its
// line is past the kernel's, so every status is polled); its firmware and NVRAM from data/firmware/brcm/ (SLOT_VFS, as
// scripts/firmware/bcm43430.py fetches them), each checked by its size and SHA-256. Phase 1: the chip brought up, its
// firmware's version and MAC address read and said. Phase 2a: the CLM blob loaded, the country said, the events a scan
// and a join need asked for, the radio up, one scan at start whose networks are said; then its frames polled and its
// events said as they come. It serves no interface and joins nothing yet (the issue says why). Argument: the node's
// compatible string. Holds its registers and the firmware's files only.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_MMIO, SLOT_DEV0, SLOT_VFS};
use mind::dev::{cap_info, Mmio};
use mind::mem::Pages;

#[allow(dead_code)]
#[path = "../../sunxi_mmc/src/host.rs"]
mod host;
#[allow(dead_code)]
#[path = "../../sunxi_mmc/src/sdio.rs"]
mod sdio;
#[allow(dead_code)]
mod chip;
#[allow(dead_code)]
mod event;
#[allow(dead_code)]
mod nvram;
#[allow(dead_code)]
mod scan;
#[allow(dead_code)]
mod sdpcm;

use chip::{Error, Stage};
use scan::{Mac, Ssid};

const TAG: &str = "[BCM_FMAC]";

/// A file the driver reads whole: its path, its size, its SHA-256 (as scripts/firmware/bcm43430.py pins it).
struct Pinned { path: &'static str, bytes: usize, sha256: [u8; 32] }

/// The BCM43430A1's firmware, linux-firmware's cypress/cyfmac43430-sdio.bin (7.45.98.118).
const FIRMWARE: Pinned = Pinned { path: "data/firmware/brcm/brcmfmac43430-sdio.bin", bytes: 419_798, sha256: [
    0x93, 0xf3, 0xc4, 0x0c, 0x94, 0x34, 0x0c, 0x29, 0xa4, 0x07, 0x14, 0xcb, 0x04, 0xe3, 0xe8, 0x99,
    0x74, 0x87, 0x0f, 0xca, 0xe4, 0x2a, 0x84, 0x4b, 0x8a, 0x45, 0x44, 0x75, 0x01, 0x59, 0xf4, 0x0d,
] };
/// The AP6212 module's NVRAM, linux-firmware's brcm/brcmfmac43430-sdio.AP6212.txt.
const NVRAM: Pinned = Pinned { path: "data/firmware/brcm/brcmfmac43430-sdio.AP6212.txt", bytes: 875, sha256: [
    0xfd, 0xef, 0x06, 0x03, 0x34, 0x5d, 0xd0, 0x23, 0xad, 0x28, 0xc0, 0xef, 0xf2, 0xd5, 0x16, 0x79,
    0x15, 0xc6, 0x17, 0xbe, 0xe2, 0xd6, 0x94, 0x4d, 0xa9, 0xa6, 0xda, 0x1c, 0x4a, 0xc8, 0x7c, 0xa5,
] };
/// The BCM43430A1's CLM blob (its channels and powers by country), linux-firmware's cypress/cyfmac43430-sdio.clm_blob.
const CLM: Pinned = Pinned { path: "data/firmware/brcm/brcmfmac43430-sdio.clm_blob", bytes: 4_733, sha256: [
    0x33, 0x76, 0xb9, 0xc9, 0xb3, 0x2d, 0x16, 0xbf, 0x76, 0x2e, 0x21, 0xc7, 0xfa, 0xfb, 0x66, 0x53,
    0x65, 0x07, 0x0a, 0xe2, 0x40, 0xd0, 0x92, 0x49, 0x8d, 0x0d, 0x19, 0x87, 0xc2, 0x20, 0x22, 0xaa,
] };
/// The packed NVRAM's room.
const NVRAM_MAX: usize = 4096;

// The fields are read through Debug, in the log.
#[allow(dead_code)]
#[derive(Debug)]
enum FileError { Grant, Open(mind::fs::Error), Size(usize), Memory, Read(mind::sys::Error), Short, Hash }

/// `file` read whole within 5 s and checked by its size and SHA-256.
fn load(file: &Pinned) -> Result<Pages, FileError> {
    if cap_info(SLOT_VFS).0 != CAP_KIND_ENDPOINT { return Err(FileError::Grant); }
    mind::idl::wire::with_timeout(2_000, || {
        let mut handle = mind::fs::File::open(file.path).map_err(FileError::Open)?;
        if handle.size() != file.bytes { return Err(FileError::Size(handle.size())); }
        let mut bytes = Pages::new(file.bytes).ok_or(FileError::Memory)?;
        let deadline = mind::deadline::Deadline::after(mind::time::monotonic_ns() / 1_000_000, 5_000);
        for chunk in bytes.as_mut_slice()[..file.bytes].chunks_mut(mind::fs::CHUNK) {
            let count = deadline.call(|| handle.read(chunk).map_err(Into::into)).map_err(FileError::Read)?;
            if count != chunk.len() { return Err(FileError::Short); }
        }
        if mind::sha256::digest(&bytes.as_slice()[..file.bytes]) != file.sha256 { return Err(FileError::Hash); }
        Ok(bytes)
    })
}

struct Regs(Mmio);
impl host::Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}

struct System;
impl host::Clock for System {
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&mut self) { mind::time::sleep(1); }
}

fn say(args: core::fmt::Arguments) { mind::println!("{} {}", TAG, args); }

// The bytes before the first NUL or line end, as text.
fn text(bytes: &[u8]) -> &str {
    let end = bytes.iter().position(|&b| b == 0 || b == b'\n').unwrap_or(bytes.len());
    core::str::from_utf8(&bytes[..end]).unwrap_or("?")
}

// An error, with the firmware's code named where it gave one.
struct Why(Error);
impl core::fmt::Display for Why {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 { Error::Status(code) => write!(f, "THE FIRMWARE'S ERROR {} ({})", code, sdpcm::error_name(code)), error => write!(f, "{:?}", error) }
    }
}

// A network's SSID, or that it hides it.
struct Name<'a>(&'a scan::Bss);
impl core::fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        if self.0.hidden() { write!(f, "(HIDDEN, {} BYTES)", self.0.ssid_length) } else { write!(f, "{}", Ssid(self.0.ssid())) }
    }
}

// Bytes as one run of hex pairs.
struct Hex<'a>(&'a [u8]);
impl core::fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { for b in self.0 { write!(f, "{:02x}", b)?; } Ok(()) }
}

// Channels as numbers, a space between.
struct Channels<'a>(&'a [u8]);
impl core::fmt::Display for Channels<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for (k, channel) in self.0.iter().enumerate() { write!(f, "{}{}", if k == 0 { "" } else { " " }, channel)?; }
        Ok(())
    }
}

// The events a mask's bits name, a space between.
struct Names<'a>(&'a [u8]);
impl core::fmt::Display for Names<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        for (k, kind) in event::kinds(self.0).enumerate() { write!(f, "{}{}", if k == 0 { "" } else { " " }, event::name(kind))?; }
        Ok(())
    }
}

// A multi-line text from the firmware on one line: its lines joined by "; ", what follows a NUL left out.
struct Joined<'a>(&'a [u8]);
impl core::fmt::Display for Joined<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let end = self.0.iter().position(|&b| b == 0).unwrap_or(self.0.len());
        let mut first = true;
        for line in self.0[..end].split(|&b| b == b'\n').map(|l| core::str::from_utf8(l).unwrap_or("?").trim()).filter(|l| !l.is_empty()) {
            if !first { f.write_str("; ")?; }
            f.write_str(line)?;
            first = false;
        }
        Ok(())
    }
}

// The firmware's country (`country`): its abbreviation, revision and code.
fn say_country<B: host::Bus, C: host::Clock>(chip: &mut chip::Chip<B, C>, when: &str) {
    let mut country = [0u8; 12];
    match chip.get_variable("country", &mut country) {
        Ok(_) => say(format_args!("COUNTRY (\"country\") {}: {:?}, REVISION {}, CODE {:?}; NOT SET BY THE DRIVER", when, text(&country[..4]), u32::from_le_bytes([country[4], country[5], country[6], country[7]]) as i32, text(&country[8..12]))),
        Err(error) => say(format_args!("\"country\" {} FAILED: {}", when, Why(error))),
    }
}

// Phase 2a after bring-up: the CLM, the country, the events, the radio up, one scan; each step said, a failure too.
fn phase_2a<B: host::Bus, C: host::Clock>(chip: &mut chip::Chip<B, C>, clm: Option<Pages>) {
    // The firmware's own country, as the NVRAM (ccode=ALL) and the CLM leave it: none set while testing.
    say_country(chip, "BEFORE THE CLM");
    match clm {
        Some(blob) => match chip.load_clm(&blob.as_slice()[..CLM.bytes]) {
            Ok(done) => say(format_args!("CLM: {} BYTES IN {} CHUNKS (\"clmload\"), STATUS (\"clmload_status\") {}{}", CLM.bytes, done.chunks, done.status, if done.status == 0 { ": TAKEN" } else { ": NOT TAKEN" })),
            Err((chunk, error)) => say(format_args!("CLM NOT LOADED: CHUNK {} OF {}: {}", chunk + 1, CLM.bytes.div_ceil(sdpcm::CLM_CHUNK), Why(error))),
        },
        None => say(format_args!("NO CLM BLOB: THE FIRMWARE HAS NONE BUILT IN (noclminc), SO ITS CHANNELS MAY BE FEW")),
    }
    let mut version = [0u8; 256];
    match chip.get_variable("clmver", &mut version) {
        Ok(length) => say(format_args!("CLM'S VERSION (\"clmver\"): {}", Joined(&version[..length]))),
        Err(error) => say(format_args!("\"clmver\" FAILED: {}", Why(error))),
    }
    say_country(chip, "AFTER THE CLM");
    match chip.chanspec_encoding() {
        Ok(kind) => say(format_args!("CHANSPECS (WLC_GET_VERSION): {}", match kind { scan::IO_D11N => "D11N (1)", scan::IO_D11AC => "D11AC (2)", _ => "UNKNOWN, READ AS D11N" })),
        Err(error) => say(format_args!("WLC_GET_VERSION FAILED: {}; CHANSPECS READ AS D11N", Why(error))),
    }
    match chip.set_events(&event::WANTED) {
        Ok(mask) => {
            say(format_args!("EVENTS (\"event_msgs\"): THE FIRMWARE'S {}, ASKED {}, READ BACK {}", Hex(&mask.before), Hex(&mask.asked), if mask.after == mask.asked { "THE SAME" } else { "OTHERWISE" }));
            if mask.after != mask.asked { say(format_args!("EVENTS READ BACK: {}", Hex(&mask.after))); }
            say(format_args!("EVENTS ASKED FOR: {}", Names(&mask.after)));
        }
        Err(error) => say(format_args!("\"event_msgs\" FAILED: {}", Why(error))),
    }
    match chip.radio_up() {
        Ok(()) => say(format_args!("RADIO UP (WLC_UP)")),
        Err(error) => say(format_args!("WLC_UP FAILED: {}", Why(error))),
    }
    let mut channels = [0u8; chip::CHANNELS];
    match chip.valid_channels(&mut channels) {
        Ok(count) => say(format_args!("CHANNELS ALLOWED NOW (WLC_GET_VALID_CHANNELS): {} OF THEM: {}", count, Channels(&channels[..count]))),
        Err(error) => say(format_args!("WLC_GET_VALID_CHANNELS FAILED: {}", Why(error))),
    }
    say(format_args!("SCAN (\"escan\", ACTIVE, EVERY CHANNEL THE FIRMWARE ALLOWS): ONCE AT START, WITHIN {} S; NOTHING JOINED (100004-MOB-0015 PHASE 2A)", chip::SCAN_NS / 1_000_000_000));
    let end = match chip.scan(false, chip::SCAN_NS) {
        Ok(end) => end,
        Err(error) => { say(format_args!("SCAN NOT STARTED: {}", Why(error))); return; }
    };
    let scan = chip.scan;
    for (k, bss) in scan.table.all().iter().enumerate() {
        say(format_args!("NETWORK {}: CHANNEL {} ({} MHZ, {} GHZ, CHANSPEC {:#06x}), RSSI {} DBM, {}, {}, {}", k + 1, bss.channel, bss.width, if bss.band == 2 { "2.4" } else if bss.band == 5 { "5" } else { "?" }, bss.chanspec, bss.rssi, Mac(bss.bssid), bss.security, Name(bss)));
    }
    say(format_args!("SCAN: {} NETWORKS IN {} MS; {} RESULTS, {} REPEATS, {} PAST THE TABLE, {} OF ANOTHER SCAN, {} UNREAD; {}{}", scan.table.all().len(), end.ns / 1_000_000,
        scan.results, scan.table.repeats, scan.table.beyond, scan.other, scan.bad,
        match end.stopped { None => "ENDED: ", Some(Ok(())) => "NOT ENDED IN TIME, STOPPED; LAST STATUS: ", Some(Err(_)) => "NOT ENDED IN TIME, NOT STOPPED; LAST STATUS: " },
        match end.status { Some(status) => event::status_name(status), None => "NONE" }));
    if let Some(bad) = scan.last_bad { say(format_args!("A RESULT NOT READ: {:?}", bad)); }
    if let Some(Err(error)) = end.stopped { say(format_args!("THE SCAN'S STOP (WLC_SCAN): {}", Why(error))); }
}

// The events the firmware sent since the last call, each said.
fn say_events<B: host::Bus, C: host::Clock>(chip: &mut chip::Chip<B, C>) {
    while let Some(e) = chip.events.pop() {
        say(format_args!("EVENT {} ({}): STATUS {} ({}), REASON {}, AUTH {}, FLAGS {:#06x}, ADDRESS {}, INTERFACE {} (INDEX {}, BSSCFG {}), {} BYTES OF DATA",
            e.kind, event::name(e.kind), e.status, event::status_name(e.status), e.reason, e.auth, e.flags, Mac(e.address), e.interface, e.index, e.bsscfg, e.length));
    }
    if chip.events.lost > 0 { say(format_args!("{} EVENTS NOT KEPT: THE LOG'S QUEUE WAS FULL", chip.events.lost)); chip.events.lost = 0; }
}

// Why bring-up stopped, in words where the error alone says little.
fn explain(stage: Stage, error: Error, nvram: &[u8]) {
    say(format_args!("BRING-UP STOPPED AT {}: {:?}", stage.name(), error));
    match error {
        Error::Card(sdio::Failure::Fault(sdio::Step::Probe, fault)) if fault.no_answer() =>
            say(format_args!("NO SDIO CARD ANSWERED CMD5: THE MODULE IS NOT POWERED (WL_REG_ON, PA9 ON THIS BOARD), ITS CLOCK OR PINS NOT SET, OR THE SLOT IS EMPTY")),
        Error::NotStarted(last) if last == nvram::token(nvram.len() - 4) =>
            say(format_args!("RAM'S LAST WORD IS STILL THE NVRAM'S LENGTH WORD {:#010x}: THE FIRMWARE NEVER RAN OR NEVER TOOK THE NVRAM", last)),
        Error::NotStarted(last) => say(format_args!("RAM'S LAST WORD IS {:#010x}, NOT THE NVRAM'S LENGTH WORD: THE FIRMWARE RAN BUT DID NOT SET FUNCTION 2 READY", last)),
        _ => {}
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("bcm_fmac — driver of a Broadcom FullMAC Wi-Fi chip on an Allwinner SD/MMC controller's SDIO slot (the Orange Pi\nZero Plus2's BCM43430A1), its firmware from data/firmware/brcm/.\nUsage: started by init with the controller's compatible string.");
    let args = mind::process::args_str();
    let compatible = args.split_whitespace().find(|word| word.contains(',')).unwrap_or("");
    if compatible.is_empty() || host::controller(compatible) != Some(host::Controller::Sd) {
        say(format_args!("{:?} IS NOT AN SD/SDIO CONTROLLER THIS DRIVER KNOWS: NOT DRIVEN", compatible));
        return;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { say(format_args!("NO REGISTERS IN SLOT_DEV0: NOT DRIVEN")); return; }
    let Ok(registers) = Mmio::map(SLOT_DEV0) else { say(format_args!("ITS REGISTERS NOT MAPPED: NOT DRIVEN")); return };
    if registers.len() < host::SPAN { say(format_args!("ITS REGISTERS ARE {} BYTES: THE FIFO AT 0x200 IS PAST THEM", registers.len())); return; }
    let (firmware, text_file) = match (load(&FIRMWARE), load(&NVRAM)) {
        (Ok(firmware), Ok(text_file)) => (firmware, text_file),
        (firmware, text_file) => {
            if let Err(error) = firmware { say(format_args!("FIRMWARE {} UNAVAILABLE OR REJECTED: {:?}", FIRMWARE.path, error)); }
            if let Err(error) = text_file { say(format_args!("NVRAM {} UNAVAILABLE OR REJECTED: {:?}", NVRAM.path, error)); }
            say(format_args!("NOT DRIVEN: scripts/firmware/bcm43430.py FETCHES THEM, scripts/proprietary.sh PUTS THEM ON THE DISK OR OVER THE LINK"));
            return;
        }
    };
    let mut packed = [0u8; NVRAM_MAX];
    let nvram = match nvram::pack(&text_file.as_slice()[..NVRAM.bytes], &mut packed) {
        Ok(length) => &packed[..length],
        Err(error) => { say(format_args!("NVRAM {} NOT TAKEN: {:?}", NVRAM.path, error)); return; }
    };
    let clm = match load(&CLM) {
        Ok(blob) => Some(blob),
        Err(error) => { say(format_args!("CLM BLOB {} UNAVAILABLE OR REJECTED: {:?}; GOING ON WITHOUT IT", CLM.path, error)); None }
    };
    let firmware = &firmware.as_slice()[..FIRMWARE.bytes];
    let host = host::Host::new(Regs(registers), System, true);
    let kept = host.kept();
    say(format_args!("{}: KEPT FROM U-BOOT: CLKCR {:#010x}, WIDTH {}, NTSR {:#010x}, SAMP_DL {:#010x}; FIRMWARE {} BYTES, NVRAM {} VARIABLES ({} BYTES PACKED)",
        compatible, kept.clkcr, kept.width, kept.ntsr, kept.samp_dl, firmware.len(), nvram.split(|&b| b == 0).filter(|e| !e.is_empty()).count(), nvram.len()));
    let start = mind::time::monotonic_ns();
    let mut log = |args: core::fmt::Arguments| say(args);
    let mut chip = match chip::up(host, firmware, nvram, &mut log) {
        Ok(chip) => chip,
        Err((stage, error)) => { explain(stage, error, nvram); return; }
    };
    say(format_args!("UP IN {} MS", (mind::time::monotonic_ns() - start) / 1_000_000));
    let mut version = [0u8; 256];
    match chip.get_variable("ver", &mut version) {
        Ok(length) => say(format_args!("FIRMWARE'S VERSION (\"ver\"): {}", text(&version[..length]).trim())),
        Err(error) => say(format_args!("\"ver\" FAILED: {:?}", error)),
    }
    let mut mac = [0u8; 6];
    match chip.get_variable("cur_etheraddr", &mut mac) {
        Ok(6) => {
            let own = nvram::value(nvram, "macaddr").is_some_and(|value| value.len() == 17 && value.split(|&b| b == b':').zip(mac).all(|(pair, byte)| core::str::from_utf8(pair).ok().and_then(|p| u8::from_str_radix(p, 16).ok()) == Some(byte)));
            say(format_args!("MAC ADDRESS (\"cur_etheraddr\"): {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}{}", mac[0], mac[1], mac[2], mac[3], mac[4], mac[5],
                if own { ", THE NVRAM'S macaddr: THE SAME ON EVERY BOARD WITH THIS FILE" } else { "" }));
        }
        Ok(length) => say(format_args!("\"cur_etheraddr\" ANSWERED {} BYTES, NOT 6", length)),
        Err(error) => say(format_args!("\"cur_etheraddr\" FAILED: {:?}", error)),
    }
    say_events(&mut chip);
    phase_2a(&mut chip, clm);
    say_events(&mut chip);
    let counts = chip.counts;
    say(format_args!("CONTROL CHANNEL: {} FRAMES ({} ON THE EVENT CHANNEL, {} EMPTY, {} NO EVENT; {} DATA, {} STALE, {} DROPPED, {} BAD, {} SEQUENCE GAPS), MAILBOX {:#010x}",
        counts.frames, counts.events, counts.empty, counts.not_events, counts.data, counts.stale, counts.dropped, counts.bad, counts.gaps, chip.mailbox.unwrap_or(0)));
    if let Some((first, length)) = chip.not_event { say(format_args!("THE FIRST FRAME ON THE EVENT CHANNEL THAT WAS NO EVENT: {} BYTES, FROM {}", length, Hex(&first[..length.min(chip::NOT_EVENT_BYTES)]))); }
    say(format_args!("NOTHING SERVED, NOTHING JOINED YET (100004-MOB-0015 PHASE 2A): FRAMES POLLED EVERY SECOND, EVENTS SAID AS THEY COME"));
    loop {
        let _ = mind::time::sleep(1_000);
        if let Err(error) = chip.poll() { say(format_args!("POLL FAILED: {:?}; NO MORE POLLS", error)); break; }
        say_events(&mut chip);
    }
    loop { let _ = mind::time::sleep(60_000); }
}
