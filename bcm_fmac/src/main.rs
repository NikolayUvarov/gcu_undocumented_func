#![no_std]
#![no_main]
// Ring 3 driver of a Broadcom FullMAC Wi-Fi chip on the Allwinner SD/MMC controller's SDIO slot (100004-MOB-0015): the
// Orange Pi Zero Plus 2's AP6212, a BCM43430A1 on the H5's mmc1. Its registers in SLOT_DEV0 (the node init lends; its
// line is past the kernel's, so every status is polled); its firmware and NVRAM from data/firmware/brcm/ (SLOT_VFS, as
// scripts/firmware/bcm43430.py fetches them), each checked by its size and SHA-256. Phase 1: the chip brought up, its
// firmware's version and MAC address read and said. Phase 2a: the CLM blob loaded, the country said, the events a scan
// and a join need asked for, the radio up, one scan at start whose networks are said. Phase 2b: the firmware's
// capabilities said, the radio (radio.rs) started, and idl/wlanfm.wit 1.0 (100004-NET-0103) served on SLOT_SERVICE where
// init lends it one (to the station `wlan` alone, MC-2.3); without it the frames are polled and the events said as they
// come. Nothing is joined but what the station asks. Since 100004-MOB-0022 (wlanfm.wit 1.1, MOB's draft for NET) the
// network stack's frame ring, passed on by the station, carries the Ethernet frames with no call each. Argument: the
// node's compatible string. Holds its registers and the firmware's files only.
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_MMIO, SLOT_DEV0, SLOT_SERVICE, SLOT_VFS};
use mind::dev::{cap_info, Mmio};
use mind::idl::codec::List;
use mind::idl::{wire, wlanfm};
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};
use mind::netring;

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
mod join;
#[allow(dead_code)]
mod nvram;
#[allow(dead_code)]
mod radio;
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
    let scan = &chip.scan;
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

// The firmware's events taken since the last call, each said.
fn say_events(events: &mut chip::Events) {
    while let Some(e) = events.pop() {
        say(format_args!("EVENT {} ({}): STATUS {} ({}), REASON {}, AUTH {}, FLAGS {:#06x}, ADDRESS {}, INTERFACE {} (INDEX {}, BSSCFG {}), {} BYTES OF DATA",
            e.kind, event::name(e.kind), e.status, event::status_name(e.status), e.reason, e.auth, e.flags, Mac(e.address), e.interface, e.index, e.bsscfg, e.length));
    }
    if events.lost > 0 { say(format_args!("{} EVENTS NOT KEPT: THE LOG'S QUEUE WAS FULL", events.lost)); events.lost = 0; }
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

// The firmware's capabilities (`cap`), a line per 140 characters (a log line keeps 200).
fn say_capabilities<B: host::Bus, C: host::Clock>(chip: &mut chip::Chip<B, C>) {
    let mut cap = [0u8; 600];
    let all = match chip.get_variable("cap", &mut cap) {
        Ok(length) => text(&cap[..length]).trim(),
        Err(error) => { say(format_args!("\"cap\" FAILED: {}", Why(error))); return; }
    };
    let mut at = 0;
    while at < all.len() {
        let mut end = (at + 140).min(all.len());
        while !all.is_char_boundary(end) { end -= 1; }
        say(format_args!("CAPABILITIES (\"cap\"){}: {}", if at == 0 { "" } else { ", ON" }, &all[at..end]));
        at = end;
    }
}

// What the radio's start found.
fn say_start<B: host::Bus, C: host::Clock>(start: &radio::Start, radio: &radio::Radio<B, C>) {
    match start.supplicant {
        Ok(value) => say(format_args!("THE FIRMWARE'S SUPPLICANT (\"sup_wpa\" READ {}): WPA2-PSK JOINS WITH THE STATION'S PMK", value)),
        Err(error) => say(format_args!("NO SUPPLICANT IN THE FIRMWARE (\"sup_wpa\": {}): WPA2-PSK JOINS ANSWERED UNSUPPORTED", Why(error))),
    }
    match start.infra { Ok(value) => say(format_args!("INFRASTRUCTURE MODE (WLC_SET_INFRA 1): READ BACK {}", value)), Err(error) => say(format_args!("WLC_SET_INFRA FAILED: {}", Why(error))) }
    match start.roam_off { Ok(value) => say(format_args!("THE FIRMWARE'S OWN ROAMING OFF (\"roam_off\" 1): READ BACK {}; WHICH BSS TO JOIN IS THE STATION'S", value)), Err(error) => say(format_args!("\"roam_off\" FAILED: {}", Why(error))) }
    match start.glom {
        Ok(value) => say(format_args!("THE FIRMWARE'S GLOMMING TO THE HOST OFF (\"bus:txglom\" 0): READ BACK {}; A SUPERFRAME WOULD BE DROPPED AS TOO LONG", value)),
        Err(error) => say(format_args!("\"bus:txglom\" 0 FAILED: {}; ITS SUPERFRAMES ARE DROPPED AS TOO LONG", Why(error))),
    }
    let info = radio.info();
    say(format_args!("RADIO READY: {} CHANNELS NOW ({}), COUNTRY {}; NONE SET UNTIL THE STATION SETS ONE", info.channels.as_slice().len(), Channels(info.channels.as_slice()),
        match &start.country { Some(c) => text(&c[..4]), None => "NOT READ" }));
}

/// The data path's line in the log: this often, while anything was asked or moved.
const SUMMARY_MS: u64 = 60_000;
/// Calls by kind, for that line: receive, send, event, wait, the rest.
const KINDS: usize = 5;

/// What the service did since its last line: calls by kind (count, ns, the most), timeouts of the wait for a call, sends
/// answered busy, the most frames the queue held, what the ring moved; the chip's meter and counts at the last line.
#[derive(Default)]
struct Summary { calls: [(u32, u64, u64); KINDS], idle: u32, busy: u32, queue: usize, ring: radio::Moved, meter: chip::Meter, counts: chip::Counts, since: u64 }

fn us(ns: u64, n: u32) -> u64 { if n == 0 { 0 } else { ns / n as u64 / 1000 } }

impl Summary {
    fn call(&mut self, kind: usize, ns: u64) { let c = &mut self.calls[kind]; c.0 += 1; c.1 += ns; c.2 = c.2.max(ns); }

    // The lines once SUMMARY_MS passed, if anything was asked or moved; then the counts start again.
    fn say<B: host::Bus, C: host::Clock>(&mut self, radio: &radio::Radio<B, C>, now: u64) {
        if now.saturating_sub(self.since) < SUMMARY_MS * 1_000_000 { return; }
        let (m, c) = (radio.chip.meter, radio.chip.counts);
        let seconds = now.saturating_sub(self.since) / 1_000_000_000;
        let calls: u32 = self.calls.iter().map(|c| c.0).sum();
        if calls > 0 || c.received != self.counts.received || c.sent != self.counts.sent {
            let polls = m.polls - self.meter.polls;
            let reads = m.reads - self.meter.reads;
            let sends = m.sends - self.meter.sends;
            let most = self.calls.iter().map(|c| c.2).max().unwrap_or(0);
            let [r, s, e, w, o] = self.calls;
            say(format_args!("DATA PATH, LAST {} S: {} CALLS (MOST {} US): RECEIVE {} AT {} US, SEND {} AT {} US, EVENT {} AT {} US, WAIT {} AT {} US, OTHER {}; {} IDLE WAITS",
                seconds, calls, most / 1000, r.0, us(r.1, r.0), s.0, us(s.1, s.0), e.0, us(e.1, e.0), w.0, us(w.1, w.0), o.0, self.idle));
            say(format_args!("THE CHIP, LAST {} S: {} POLLS AT {} US (MOST {} US), STATUS READ {} US (MOST {} US); {} FRAMES READ AT {} US (MOST {} US), {} READS FOUND NONE",
                seconds, polls, us(m.poll_ns - self.meter.poll_ns, polls), m.poll_max / 1000, us(m.status_ns - self.meter.status_ns, polls), m.status_max / 1000,
                reads, us(m.read_ns - self.meter.read_ns, reads), m.read_max / 1000, m.empty - self.meter.empty));
            say(format_args!("FRAMES, LAST {} S: {} IN, {} PAST THE QUEUE (MOST {} HELD), {} OUT AT {} US (MOST {} US), {} BUSY; {} SEQUENCE GAPS, {} DROPPED (TOO LONG, NO CHANNEL)",
                seconds, c.received - self.counts.received, c.rx_full - self.counts.rx_full, self.queue, sends, us(m.send_ns - self.meter.send_ns, sends), m.send_max / 1000, self.busy,
                c.gaps - self.counts.gaps, c.dropped - self.counts.dropped));
            if radio.ring || self.ring != radio::Moved::default() {
                say(format_args!("THE STACK'S RING, LAST {} S: {} FRAMES INTO IT, {} SENT FROM IT, {} DROPPED (NO LINK, ANOTHER SOURCE, NO FRAME'S SIZE)",
                    seconds, self.ring.delivered, self.ring.sent, self.ring.dropped));
            }
        }
        *self = Summary { meter: chip::Meter { poll_max: 0, status_max: 0, read_max: 0, send_max: 0, ..m }, counts: c, since: now, ..Summary::default() };
    }
}

/// A ring without a kick for this long is not served, and received frames go to `receive` again (net.wit 1.2's second).
const RING_IDLE_MS: u64 = 1000;

/// The stack's frame ring as passed on by the station: its mapping, the ring over it, the station's PID that passed it,
/// its last kick.
struct Shared { _mapping: Mapping, ring: netring::Ring, owner: u64, kicked: u64 }

// The ring for radio.rs: a slot that asks a checksum completed is no frame the radio sends (it offers none).
struct Lanes(netring::Ring);
impl radio::Ring for Lanes {
    fn deliver(&mut self, frame: &[u8]) -> bool { self.0.deliver(frame) }
    fn take(&mut self, out: &mut [u8; chip::FRAME_MAX]) -> Option<usize> {
        self.0.take_sent(out).map(|f| if f.start != 0 || f.offset != 0 { 0 } else { f.len })
    }
}

fn now_ms() -> u64 { mind::time::monotonic_ns() / 1_000_000 }

// One pass of the ring, its counts added to the summary's; a failure counted with the polls'.
fn pump<B: host::Bus, C: host::Clock>(radio: &mut radio::Radio<B, C>, shared: &Shared, summary: &mut Summary, failures: &mut u32) {
    match radio.pump(&mut Lanes(shared.ring)) {
        Ok(moved) => { summary.ring.delivered += moved.delivered; summary.ring.sent += moved.sent; summary.ring.dropped += moved.dropped; }
        Err(problem) => { *failures += 1; if failures.is_power_of_two() { say(format_args!("RING PASS FAILED ({} SO FAR): {:?}", failures, problem)); } }
    }
}

const RECEIVED_CAP: usize = 9;
/// wlanfm.wit's `event` and `receive`, its 6th and 8th functions: the numbers its calls carry (tests/bcm_fmac_host.rs
/// reads them from the .wit).
const EVENT: usize = 6;
const RECEIVE: usize = 8;
/// The receive timeout, which is also the polling period; the waits deferred at most.
const POLL_MS: u32 = 10;
const WAITERS: usize = 4;

// An address as the interface carries it: the low 48 bits, the first byte in bits 40-47.
fn mac64(m: &[u8; 6]) -> u64 { m.iter().fold(0, |v, &b| v << 8 | b as u64) }
fn mac6(v: u64) -> [u8; 6] { core::array::from_fn(|i| (v >> (40 - 8 * i)) as u8) }

fn error(refusal: radio::Refusal) -> wlanfm::Error {
    match refusal {
        radio::Refusal::NoDevice => wlanfm::Error::NoDevice, radio::Refusal::Busy => wlanfm::Error::Busy, radio::Refusal::Empty => wlanfm::Error::Empty,
        radio::Refusal::Invalid => wlanfm::Error::Invalid, radio::Refusal::Unsupported => wlanfm::Error::Unsupported, radio::Refusal::Failed => wlanfm::Error::Failed,
    }
}

fn info(info: &radio::Info) -> wlanfm::Info {
    let list = |c: &radio::Channels| List::from_slice(c.as_slice()).unwrap_or_default();
    wlanfm::Info { mac: mac64(&info.mac), bands: info.bands, channels: list(&info.channels), supported: list(&info.supported), channel: info.channel }
}

fn heard(bss: &scan::Bss) -> wlanfm::Heard {
    wlanfm::Heard {
        bssid: mac64(&bss.bssid), ssid: List::from_slice(bss.ssid()).unwrap_or_default(), channel: bss.channel, signal: radio::signal(bss.rssi),
        privacy: bss.privacy(),
        rsn: List::from_slice(bss.rsn.as_slice()).unwrap_or_default(), wpa: List::from_slice(bss.wpa.as_slice()).unwrap_or_default(),
    }
}

fn happening(h: &radio::Happening) -> wlanfm::Event {
    let happened = match h.happened { radio::Happened::ScanDone => wlanfm::Happened::ScanDone, radio::Happened::LinkUp => wlanfm::Happened::LinkUp, radio::Happened::LinkDown => wlanfm::Happened::LinkDown };
    let cause = match h.cause {
        radio::Cause::None => wlanfm::Cause::None, radio::Cause::Left => wlanfm::Cause::Left, radio::Cause::NotFound => wlanfm::Cause::NotFound,
        radio::Cause::Refused => wlanfm::Cause::Refused, radio::Cause::Handshake => wlanfm::Cause::Handshake,
        radio::Cause::Deauthenticated => wlanfm::Cause::Deauthenticated, radio::Cause::Disassociated => wlanfm::Cause::Disassociated,
        radio::Cause::Lost => wlanfm::Cause::Lost, radio::Cause::Timeout => wlanfm::Cause::Timeout,
    };
    wlanfm::Event { happened, bssid: mac64(&h.bssid), channel: h.channel, cause, reason: h.reason }
}

// idl/wlanfm.wit served on SLOT_SERVICE: the chip polled every POLL_MS, its events said, `wait` answered once an event
// or a frame waits. The PMK's copy a join request left in the scratch buffer is wiped after the join.
fn serve<B: host::Bus, C: host::Clock>(radio: &mut radio::Radio<B, C>) -> ! {
    say(format_args!("SERVING idl/wlanfm.wit {}.{}.{} ON SLOT_SERVICE: MAC {}", wlanfm::VERSION.0, wlanfm::VERSION.1, wlanfm::VERSION.2, Mac(radio.mac)));
    let mut scratch = [0u8; wlanfm::REQUEST_MAX];
    let mut frame = [0u8; chip::FRAME_MAX];
    let mut waiters: [Option<wire::Call>; WAITERS] = [const { None }; WAITERS];
    let mut failures = 0u32;
    let mut summary = Summary { since: mind::time::monotonic_ns(), ..Summary::default() };
    let mut shared: Option<Shared> = None;
    loop {
        summary.say(radio, mind::time::monotonic_ns());
        let received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, POLL_MS);
        let start = mind::time::monotonic_ns();
        if received.is_err() { summary.idle += 1; }
        if let Err(problem) = radio.poll() {
            failures += 1;
            if failures.is_power_of_two() { say(format_args!("POLL FAILED ({} SO FAR): {:?}", failures, problem)); }
        }
        // The ring: dropped once the station that passed it ended; not served a second after its last kick.
        if shared.as_ref().is_some_and(|s| !mind::process::alive(s.owner)) {
            shared = None; radio.serve_ring(false);
            say(format_args!("FRAME RING DROPPED: THE STATION THAT PASSED IT ENDED; FRAMES BY receive AGAIN"));
        }
        if let Some(s) = shared.as_ref() {
            if now_ms().saturating_sub(s.kicked) < RING_IDLE_MS { pump(radio, s, &mut summary, &mut failures); }
            else if radio.ring { radio.serve_ring(false); say(format_args!("FRAME RING: NO KICK FOR {} MS: FRAMES BY receive AGAIN UNTIL THE NEXT", RING_IDLE_MS)); }
        }
        say_events(&mut radio.said);
        if radio.lost > 0 { say(format_args!("{} EVENTS FOR THE STATION NOT KEPT: ITS QUEUE WAS FULL", radio.lost)); radio.lost = 0; }
        let (ready, frames) = radio.waiting();
        summary.queue = summary.queue.max(frames as usize);
        if ready { for call in waiters.iter_mut().filter_map(Option::take) { let _ = wlanfm::reply_wait(call, frames); } }
        let Ok(request) = received else { continue };
        // An `event` or a `receive` with nothing to give is answered `empty` before the client's buffer is mapped: on the
        // H5 the mapping and its end took about 170 of the 200 us of each such call, most of the calls (100004-MOB-0022).
        let method = request.data[0] & 0xFF;
        if (method == EVENT || method == RECEIVE) && request.is_call && request.irq.is_none() && request.data[0] >> 8 & 0xFF == wlanfm::VERSION.0 as usize
            && radio.nothing_for(method == EVENT) {
            let call = wire::Call::words(&request, RECEIVED_CAP);
            let _ = if method == EVENT { wlanfm::reply_event(call, Err(wlanfm::Error::Empty)) } else { wlanfm::reply_receive(call, Err(wlanfm::Error::Empty)) };
            summary.call(if method == EVENT { 2 } else { 0 }, mind::time::monotonic_ns().saturating_sub(start));
            continue;
        }
        let sender = request.sender;
        let (request, call) = match wlanfm::decode(&request, RECEIVED_CAP, &mut scratch) {
            Ok(decoded) => decoded,
            Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; }
        };
        let kind = match request { wlanfm::Request::Receive => 0, wlanfm::Request::Send { .. } => 1, wlanfm::Request::Event => 2, wlanfm::Request::Wait => 3, _ => 4 };
        let _ = match request {
            wlanfm::Request::Info => wlanfm::reply_info(call, Ok(&info(&radio.info()))),
            wlanfm::Request::Scan { channels } => {
                let started = radio.scan(channels.as_slice());
                if let Err(refusal) = started { say(format_args!("SCAN OF {} CHANNELS REFUSED: {:?}", channels.as_slice().len(), refusal)); }
                wlanfm::reply_scan(call, started.map_err(error))
            }
            wlanfm::Request::Results { from } => match radio.results(from) {
                Ok(list) => {
                    let mut out: List<wlanfm::Heard, 16> = List::default();
                    for bss in list { out.push(heard(bss)); }
                    wlanfm::reply_results(call, Ok(out.as_slice()))
                }
                Err(refusal) => wlanfm::reply_results(call, Err(error(refusal))),
            },
            wlanfm::Request::Join { ssid, bssid, channel, security, pmk } => {
                let security = match security {
                    wlanfm::Security::Open => radio::Security::Open, wlanfm::Security::Wpa2Psk => radio::Security::Wpa2Psk,
                    wlanfm::Security::Wpa2PskTkipGroup => radio::Security::Wpa2PskTkipGroup,
                };
                let joined = radio.join(ssid.as_slice(), mac6(bssid), channel, security, pmk);
                say(format_args!("JOIN {} AT {} ON CHANNEL {}, {}: {}", Ssid(ssid.as_slice()), Mac(mac6(bssid)), channel,
                    match security {
                        radio::Security::Open => "OPEN", radio::Security::Wpa2Psk => "WPA2-PSK BY THE FIRMWARE'S SUPPLICANT",
                        radio::Security::Wpa2PskTkipGroup => "WPA2-PSK, TKIP GROUP, BY THE FIRMWARE'S SUPPLICANT",
                    },
                    match joined { Ok(()) => "ASKED", Err(_) => "REFUSED" }));
                join::wipe(&mut scratch);
                wlanfm::reply_join(call, joined.map_err(error))
            }
            wlanfm::Request::Leave => wlanfm::reply_leave(call, radio.leave().map_err(error)),
            wlanfm::Request::Event => match radio.event() {
                Ok(h) => {
                    say(format_args!("TO THE STATION: {:?} {} ON CHANNEL {}, CAUSE {:?}, REASON {}", h.happened, Mac(h.bssid), h.channel, h.cause, h.reason));
                    wlanfm::reply_event(call, Ok(&happening(&h)))
                }
                Err(refusal) => wlanfm::reply_event(call, Err(error(refusal))),
            },
            wlanfm::Request::Send { frame } => {
                let sent = radio.send(frame);
                if sent == Err(radio::Refusal::Busy) { summary.busy += 1; }
                wlanfm::reply_send(call, sent.map_err(error))
            }
            wlanfm::Request::Receive => match radio.receive(&mut frame) {
                Ok(n) => wlanfm::reply_receive(call, Ok(&frame[..n])),
                Err(refusal) => wlanfm::reply_receive(call, Err(error(refusal))),
            },
            wlanfm::Request::Wait => {
                let (ready, frames) = radio.waiting();
                if ready { wlanfm::reply_wait(call, frames) } else {
                    let mut call = call;
                    match waiters.iter_mut().find(|w| w.is_none()) {
                        Some(slot) if call.defer().is_ok() => { *slot = Some(call); Ok(()) }
                        _ => wlanfm::reply_wait(call, 0),
                    }
                }
            }
            // The stack's ring, passed on by the station (wlanfm.wit 1.1): a new one replaces the old.
            wlanfm::Request::Attach { ring } => {
                let mapped = match Mapping::new(ring) {
                    Ok(mapping) if mapping.len() >= netring::BYTES && mapping.address() % 64 == 0 => {
                        let lanes = unsafe { netring::Ring::new(mapping.as_ptr::<u8>()) };
                        shared = Some(Shared { _mapping: mapping, ring: lanes, owner: sender, kicked: now_ms() });
                        radio.serve_ring(true);
                        say(format_args!("FRAME RING ATTACHED (PASSED ON BY PID {}): {} SLOTS EACH WAY; FRAMES NO LONGER A CALL EACH", sender, netring::SLOTS));
                        Ok(netring::SLOTS as u32)
                    }
                    Ok(mapping) => { say(format_args!("FRAME RING REFUSED: {} BYTES AT {:#x}, NOT A RING", mapping.len(), mapping.address())); Err(wlanfm::Error::Invalid) }
                    Err(problem) => { let _ = mind::ipc::drop_cap(ring); say(format_args!("FRAME RING NOT MAPPED: {:?}", problem)); Err(wlanfm::Error::Invalid) }
                };
                if let Some(s) = shared.as_ref() { pump(radio, s, &mut summary, &mut failures); }
                wlanfm::reply_attach(call, mapped)
            }
            wlanfm::Request::Kick => match shared.as_mut() {
                Some(s) => {
                    s.kicked = now_ms();
                    if !radio.ring { radio.serve_ring(true); say(format_args!("FRAME RING: KICKED AGAIN, SERVED")); }
                    let s = &*s;
                    pump(radio, s, &mut summary, &mut failures);
                    wlanfm::reply_kick(call, Ok(()))
                }
                None => wlanfm::reply_kick(call, Err(wlanfm::Error::Invalid)),
            },
            wlanfm::Request::SetCountry { code, limits } => {
                let mut list = [radio::Limit { channel: 0, eirp: 0, listen: false }; 64];
                for (k, l) in limits.as_slice().iter().enumerate() { list[k] = radio::Limit { channel: l.channel, eirp: l.eirp, listen: l.listen }; }
                let applied = radio.set_country(code.as_str().as_bytes(), &list[..limits.as_slice().len()]);
                match &applied {
                    Ok(now) => say(format_args!("COUNTRY {} FROM THE STATION: {} CHANNELS, {} TO LISTEN ON ONLY; CHANNELS NOW {}; EIRP NOT APPLIED (THE FIRMWARE'S CLM KEEPS THE POWER)",
                        code.as_str(), limits.as_slice().len(), limits.as_slice().iter().filter(|l| l.listen).count(), Channels(now.channels.as_slice()))),
                    Err(refusal) => say(format_args!("COUNTRY {} FROM THE STATION: {:?}{}", code.as_str(), refusal, if radio.refused { "; THE FIRMWARE REFUSED IT: NOTHING SENT UNTIL ONE IT TAKES IS SET" } else { "" })),
                }
                wlanfm::reply_set_country(call, applied.map(|now| info(&now)).as_ref().map_err(|&refusal| error(refusal)))
            }
        };
        summary.call(kind, mind::time::monotonic_ns().saturating_sub(start));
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
    say_events(&mut chip.events);
    phase_2a(&mut chip, clm);
    say_events(&mut chip.events);
    let counts = chip.counts;
    say(format_args!("CONTROL CHANNEL: {} FRAMES ({} ON THE EVENT CHANNEL, {} EMPTY, {} NO EVENT; {} DATA, {} STALE, {} DROPPED, {} BAD, {} SEQUENCE GAPS), MAILBOX {:#010x}",
        counts.frames, counts.events, counts.empty, counts.not_events, counts.data, counts.stale, counts.dropped, counts.bad, counts.gaps, chip.mailbox.unwrap_or(0)));
    if let Some((first, length)) = chip.not_event { say(format_args!("THE FIRST FRAME ON THE EVENT CHANNEL THAT WAS NO EVENT: {} BYTES, FROM {}", length, Hex(&first[..length.min(chip::NOT_EVENT_BYTES)]))); }
    say_capabilities(&mut chip);
    let (mut radio, start) = radio::Radio::start(chip, mac);
    say_start(&start, &radio);
    if cap_info(SLOT_SERVICE).0 == CAP_KIND_ENDPOINT { serve(&mut radio); }
    say(format_args!("NO SERVICE ENDPOINT IN SLOT_SERVICE (init lends none yet): idl/wlanfm.wit NOT SERVED; FRAMES POLLED EVERY SECOND, EVENTS SAID AS THEY COME"));
    loop {
        let _ = mind::time::sleep(1_000);
        if let Err(error) = radio.poll() { say(format_args!("POLL FAILED: {:?}; NO MORE POLLS", error)); break; }
        say_events(&mut radio.said);
    }
    loop { let _ = mind::time::sleep(60_000); }
}
