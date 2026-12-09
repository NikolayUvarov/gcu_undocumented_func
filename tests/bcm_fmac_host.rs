//! bcm_fmac (100004-MOB-0015) against a model of a BCM43430 behind the Allwinner controller's SDIO (tests/sdio_model.rs):
//! the backplane through function 1, the cores from an enumeration ROM, the ARM held while the firmware and the NVRAM go
//! into RAM and are read back, the clocks, function 2 once the "firmware" runs; then SDPCM and BCDC on function 2: the
//! firmware's version and MAC address, events and stale answers passed over, the window of credit, a bad header, a long
//! frame, a halt. The firmware here is made-up bytes, the NVRAM a made-up text, and the chip is the model written from
//! the same public knowledge as the driver: none of it says anything of the AP6212 on a board (MC-12.1).
//! Phase 2a: the CLM blob in chunks and its status, the event mask, events parsed and kept, frames past one block padded
//! to whole blocks, the radio up, an escan's results (made-up networks, built here from the published bss_info layout
//! and IEEE 802.11's elements) into a table, a scan stopped at its deadline.
//! Phase 2b: the radio that serves idl/wlanfm.wit 1.0 (radio.rs), call by call: its start, a scan of given channels and
//! its results, joins (open, WPA2-PSK with a CCMP or a TKIP group, the PMK for the firmware's supplicant) and what the
//! firmware says of them, each link-down's cause, the link's end, a leave, Ethernet frames both ways, the country. The model's firmware answers as the published
//! descriptions say; nothing here is the AP6212's own behaviour, and no network is joined anywhere.
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/host.rs"]
mod host;
#[path = "../sunxi_mmc/src/sdio.rs"]
mod sdio;
#[path = "../bcm_fmac/src/chip.rs"]
mod chip;
#[path = "../bcm_fmac/src/event.rs"]
mod event;
#[path = "../bcm_fmac/src/scan.rs"]
mod scan;
#[path = "../bcm_fmac/src/nvram.rs"]
mod nvram;
#[path = "../bcm_fmac/src/join.rs"]
mod join;
#[path = "../bcm_fmac/src/radio.rs"]
mod radio;
#[path = "../bcm_fmac/src/sdpcm.rs"]
mod sdpcm;
#[path = "sdio_model.rs"]
mod model;

use chip::{Error, Stage};
use host::Clock as _;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

const RAM: usize = 512 * 1024;
const EROM_AT: u32 = 0x1810_9000;
const CHIP_ID: u32 = 1 << 28 | 7 << 24 | 2 << 20 | 1 << 16 | 0xA9A6;
const VERSION: &[u8] = b"wl0: Jan  1 2026 00:00:00 version 7.45.98.0 (model) FWID 01-00000000\n";
const MAC: [u8; 6] = [0x02, 0x11, 0x22, 0x33, 0x44, 0x55];
const NVRAM_TEXT: &[u8] = b"# a made-up board\r\nboardtype=0x0726\r\n\r\n  macaddr=02:11:22:33:44:55  # its own\nxtalfreq=26000\nccode=ALL\n";

// The cores: ID, revision, registers, wrapper, whether it has master ports.
const CORES: [(u16, u8, u32, u32, bool); 6] = [
    (0x800, 49, 0x1800_0000, 0x1810_0000, false),
    (0x812, 43, 0x1800_1000, 0x1810_1000, true),
    (0x829, 21, 0x1800_2000, 0x1810_2000, true),
    (0x82A, 7, 0x1800_3000, 0x1810_3000, true),
    (0x80E, 23, 0x1800_4000, 0x1810_4000, false),
    (0x827, 30, 0x1801_2000, 0x1811_2000, false),
];

/// An enumeration ROM for `cores`, with what a real one may hold around them: an invalid word, a component without
/// regions, a second region given by a size descriptor, a 64-bit address, a bridge, a slave wrapper before a master's.
fn erom(cores: &[(u16, u8, u32, u32, bool)]) -> Vec<u32> {
    let mut words = vec![0x0000_0000];
    let component = |id: u16, revision: u8, master: bool| [0x4BF0_0001 | (id as u32) << 8, (revision as u32) << 24 | if master { 1 << 14 | 1 << 4 } else { 1 << 19 } | 1 << 9 | 1];
    words.extend(component(0x135, 0, false)); // no regions, not kept
    for &(id, revision, base, wrapper, master) in cores {
        words.extend(component(id, revision, master));
        if master { words.push(0x0000_0103); }
        words.push(base | 0x5);
        if id == 0x800 { words.extend([0x1E00_0000 | 1 << 8 | 3 << 4 | 0x5, 0x0100_0000]); } // port 1, sized by a descriptor
        if id == 0x812 {
            words.extend([0x0000_0000 | 0xD, 0x0000_0001]); // a 64-bit region at 0x1_0000_0000, its upper word
            words.push(0x1810_F000 | 2 << 6 | 0x5); // a slave wrapper the master core does not take
            words.push(0x1900_0000 | 1 << 6 | 0x5); // a bridge
        }
        words.push(wrapper | if master { 3 } else { 2 } << 6 | 0x5);
    }
    words.push(0x0000_000F);
    words
}

#[derive(Default, Clone)]
struct Faults {
    no_alp: bool,
    no_ht: bool,
    /// CLOCK_CSR keeps nothing written: no backplane behind function 1.
    deaf: bool,
    never_boots: bool,
    /// A RAM byte that keeps its old value.
    stuck_ram: Option<usize>,
    /// Before each answer, an event and the answer of an older request.
    event_and_stale_first: bool,
    /// The answers' window gives no further sequence number.
    no_credit: bool,
    /// The next answer's hardware header is broken.
    bad_header_once: bool,
    /// After the answers, a frame longer than the driver's buffer.
    long_event: bool,
    halt: bool,
    /// The CLM chunk of this index refused (BADARG).
    clm_refuse: Option<usize>,
    /// A scan whose last event never comes (until it is stopped).
    scan_never_ends: bool,
    /// A firmware without its supplicant: `sup_wpa` unsupported.
    no_supplicant: bool,
    /// A firmware without `join`: joined by WLC_SET_SSID.
    no_join_iovar: bool,
    /// `country` refused when set.
    country_refused: bool,
}

/// What the model's firmware does after a join is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    /// Authenticated, associated, the link up, SET_SSID's success; and PSK_SUP keyed where its supplicant is on.
    Joins,
    /// As Joins, but the supplicant's handshake fails: PSK_SUP's status TIMEOUT with this reason.
    HandshakeFails(u32),
    /// The network not found: SET_SSID's status NO_NETWORKS.
    NotFound,
    /// Authentication refused with this 802.11 status, then SET_SSID's FAIL.
    AuthRefused(u32),
    /// Nothing at all.
    Silent,
}

impl Default for Plan { fn default() -> Self { Plan::Joins } }

/// A join as the model's firmware got it: `join`'s value or WLC_SET_SSID's, and its security then.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked { value: Vec<u8>, by_ssid: bool, auth: u32, wsec: u32, wpa_auth: u32, sup_wpa: u32, infra: u32, pmk: Option<Vec<u8>> }

/// The firmware's own event mask before the host sets one: IF alone.
const DEFAULT_MASK: [u8; 16] = [0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// The channels the model's firmware allows.
const CHANNELS: [u8; 11] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// A made-up network the model's firmware finds: its bss_info's fields and its elements after the SSID's.
#[derive(Clone)]
struct Net { bssid: [u8; 6], ssid: Vec<u8>, chanspec: u16, ctl_ch: u8, rssi: i16, capability: u16, elements: Vec<u8> }

// An element: its ID, its length, its body.
fn element(id: u8, body: &[u8]) -> Vec<u8> { let mut e = vec![id, body.len() as u8]; e.extend_from_slice(body); e }

// The body of an RSN (or, after its OUI and type, a WPA) element: version 1, a group cipher, pairwise ciphers, AKMs.
fn suites(oui: [u8; 3], group: u8, pairwise: &[u8], akms: &[u8]) -> Vec<u8> {
    let mut b = 1u16.to_le_bytes().to_vec();
    b.extend_from_slice(&oui); b.push(group);
    b.extend_from_slice(&(pairwise.len() as u16).to_le_bytes());
    for &c in pairwise { b.extend_from_slice(&oui); b.push(c); }
    b.extend_from_slice(&(akms.len() as u16).to_le_bytes());
    for &a in akms { b.extend_from_slice(&oui); b.push(a); }
    b
}
fn rsn(pairwise: &[u8], akms: &[u8]) -> Vec<u8> { let mut b = suites([0x00, 0x0F, 0xAC], 4, pairwise, akms); b.extend_from_slice(&[0, 0]); element(48, &b) }
fn wpa(pairwise: &[u8], akms: &[u8]) -> Vec<u8> { let mut b = vec![0x00, 0x50, 0xF2, 1]; b.extend(suites([0x00, 0x50, 0xF2], 2, pairwise, akms)); element(221, &b) }

// A bss_info, version 109: its 128 fixed bytes as the published layout places them, then its elements (SSID first).
fn bss_info(net: &Net) -> Vec<u8> {
    let mut elements = element(0, &net.ssid);
    elements.extend(element(1, &[0x82, 0x84, 0x8B, 0x96]));
    elements.extend(net.elements.iter().copied());
    let mut b = vec![0u8; 128];
    b[0..4].copy_from_slice(&109u32.to_le_bytes());
    b[4..8].copy_from_slice(&((128 + elements.len()) as u32).to_le_bytes());
    b[8..14].copy_from_slice(&net.bssid);
    b[14..16].copy_from_slice(&100u16.to_le_bytes());
    b[16..18].copy_from_slice(&net.capability.to_le_bytes());
    b[18] = net.ssid.len() as u8;
    b[19..19 + net.ssid.len()].copy_from_slice(&net.ssid);
    b[52..56].copy_from_slice(&4u32.to_le_bytes());
    b[72..74].copy_from_slice(&net.chanspec.to_le_bytes());
    b[76] = 1;
    b[78..80].copy_from_slice(&net.rssi.to_le_bytes());
    b[80] = -92i8 as u8;
    b[81] = (net.ctl_ch != 0) as u8;
    b[88] = net.ctl_ch;
    b[116..118].copy_from_slice(&128u16.to_le_bytes());
    b[120..124].copy_from_slice(&(elements.len() as u32).to_le_bytes());
    b.extend(elements);
    b
}

// An escan result's data: its buffer's length, a version, the sync id, one BSS (or none).
fn escan_data(sync: u16, info: Option<&[u8]>) -> Vec<u8> {
    let bss = info.unwrap_or(&[]);
    let mut d = ((12 + bss.len()) as u32).to_le_bytes().to_vec();
    d.extend_from_slice(&109u32.to_le_bytes());
    d.extend_from_slice(&sync.to_le_bytes());
    d.extend_from_slice(&(info.is_some() as u16).to_le_bytes());
    d.extend_from_slice(bss);
    d
}

/// An event's payload as the firmware sends it: a BDC header (`words` words of signals after it), an Ethernet frame of
/// Broadcom's type, its vendor header, the event message (big-endian), then `data`.
fn event_payload(kind: u32, status: u32, reason: u32, address: [u8; 6], data: &[u8], words: u8) -> Vec<u8> {
    event_flagged(kind, status, reason, 1, address, data, words)
}

// The same with the message's flags (LINK's bit 0: the link up).
fn event_flagged(kind: u32, status: u32, reason: u32, flags: u16, address: [u8; 6], data: &[u8], words: u8) -> Vec<u8> {
    let mut p = vec![0x20, 0, 0, words];
    p.extend(std::iter::repeat(0xAB).take(4 * words as usize));
    p.extend_from_slice(&MAC); p.extend_from_slice(&MAC); p.extend_from_slice(&0x886Cu16.to_be_bytes());
    p.extend_from_slice(&0x8001u16.to_be_bytes()); p.extend_from_slice(&((48 + data.len()) as u16).to_be_bytes());
    p.push(0); p.extend_from_slice(&[0x00, 0x10, 0x18]); p.extend_from_slice(&1u16.to_be_bytes());
    p.extend_from_slice(&2u16.to_be_bytes()); p.extend_from_slice(&flags.to_be_bytes());
    for word in [kind, status, reason, 0, data.len() as u32] { p.extend_from_slice(&word.to_be_bytes()); }
    p.extend_from_slice(&address);
    let mut name = [0u8; 16]; name[..5].copy_from_slice(b"wlan0"); p.extend_from_slice(&name);
    p.extend_from_slice(&[0, 0]);
    p.extend_from_slice(data);
    p
}

#[derive(Default)]
struct Core { id: u16, base: u32, wrapper: u32, ioctl: u32, in_reset: bool, ioctls: Vec<u32>, resets: u32 }

#[derive(Default)]
struct Dongle {
    window: [u8; 3],
    csr: u8,
    csr_writes: Vec<u8>,
    alp_in: Option<u32>,
    ht_in: Option<u32>,
    pull_up: Option<u8>,
    watermark: Option<u8>,
    frame_control: Vec<u8>,
    chip_id: u32,
    caps_ext: u32,
    pmu_control: [u32; 2],
    erom: Vec<u32>,
    cores: Vec<Core>,
    bank_index: u32,
    pda: Vec<(u32, u32)>,
    ram: Vec<u8>,
    ram_written_running: bool,
    int_status: u32,
    host_mask: u32,
    to_chip_mailbox: Vec<u32>,
    mailbox_data: u32,
    to_host_mailbox: u32,
    firmware: Vec<u8>,
    nvram: Vec<u8>,
    running: bool,
    boot_in: Option<u32>,
    booted: bool,
    to_host: VecDeque<Vec<u8>>,
    reading: Option<(Vec<u8>, usize)>,
    from_host: Vec<u8>,
    host_frames: Vec<Vec<u8>>,
    host_sequences: Vec<u8>,
    sequence: u8,
    faults: Faults,
    unknown: Vec<u32>,
    reads_during_boot: u32,
    /// Each frame's bytes as they came over function 2, padding included.
    frame_bytes: Vec<usize>,
    clm: Vec<u8>,
    clm_flags: Vec<u16>,
    clm_lengths: Vec<u32>,
    clm_requests: usize,
    clm_done: bool,
    clm_expected: Vec<u8>,
    mask: [u8; 16],
    radio_up: bool,
    io_type: u32,
    networks: Vec<Net>,
    /// Escan results sent as they are after the networks' (another scan's, or none).
    extra_results: Vec<Vec<u8>>,
    /// Each scan started: its sync id and type; each stop.
    scans: Vec<(u16, u8)>,
    stops: u32,
    stop_bytes: Vec<u8>,
    /// Each scan's chanspecs (none: every channel).
    scan_chanspecs: Vec<Vec<u16>>,
    // Phase 2b: the variables a join sets, the joins and leaves asked, the country, the data frames.
    vars: std::collections::BTreeMap<String, u32>,
    infra: u32,
    pmk: Option<Vec<u8>>,
    joins: Vec<Asked>,
    plan: Plan,
    disassocs: Vec<Vec<u8>>,
    associated: Option<[u8; 6]>,
    country: [u8; 12],
    countries: Vec<Vec<u8>>,
    /// Each data frame from the host: its payload after the SDPCM headers, and its bytes over function 2.
    host_data: Vec<Vec<u8>>,
    /// The flow bits in the frames the model sends.
    flow: u8,
    /// A data frame from the host gets no window back (no frame after it).
    data_no_window: bool,
}

impl Dongle {
    fn new(firmware: &[u8], nvram: &[u8], faults: Faults) -> Self {
        let mut dongle = Dongle { chip_id: CHIP_ID, erom: erom(&CORES), ram: vec![0xEE; RAM], firmware: firmware.to_vec(), nvram: nvram.to_vec(), faults, mask: DEFAULT_MASK, io_type: 2, country: country_value(b"US"), ..Dongle::default() };
        dongle.reset();
        dongle
    }
    // The backplane's reset: every core out of reset with its clock, the ARM in its ROM; the firmware not running.
    fn reset(&mut self) {
        self.cores = CORES.iter().map(|&(id, _, base, wrapper, _)| Core { id, base, wrapper, ioctl: 1, ..Core::default() }).collect();
        self.running = false; self.booted = false; self.boot_in = None; self.csr = 0; self.int_status = 0;
        self.reading = None; self.from_host.clear(); self.to_host.clear(); self.sequence = 0;
    }
    fn core(&mut self, id: u16) -> &mut Core { self.cores.iter_mut().find(|c| c.id == id).unwrap() }
    fn base(&self) -> u32 { (self.window[0] as u32) << 8 | (self.window[1] as u32) << 16 | (self.window[2] as u32) << 24 }

    fn read32(&mut self, address: u32) -> u32 {
        let a = address as usize;
        if a + 4 <= RAM { return u32::from_le_bytes(self.ram[a..a + 4].try_into().unwrap()); }
        if (EROM_AT..EROM_AT + 4 * self.erom.len() as u32).contains(&address) { return self.erom[((address - EROM_AT) / 4) as usize]; }
        match address {
            0x1800_0000 => return self.chip_id,
            0x1800_00AC => return self.caps_ext,
            0x1800_00FC => return EROM_AT,
            0x1800_0600 => return self.pmu_control[0],
            0x1801_2600 => return self.pmu_control[1],
            0x1800_4000 => return 4 << 4, // four banks
            0x1800_4040 => return if self.bank_index < 4 { 0x0F } else { 0 }, // 128 KiB each
            0x1800_2020 => return self.int_status,
            0x1800_2024 => return self.host_mask,
            0x1800_204C => return self.to_host_mailbox,
            _ => {}
        }
        for core in &self.cores {
            if address == core.wrapper + 0x408 { return core.ioctl; }
            if address == core.wrapper + 0x800 { return core.in_reset as u32; }
        }
        self.unknown.push(address);
        0
    }
    fn write32(&mut self, address: u32, value: u32) {
        let a = address as usize;
        if a + 4 <= RAM {
            if self.running { self.ram_written_running = true; }
            let mut bytes = value.to_le_bytes();
            if let Some(stuck) = self.faults.stuck_ram { if (a..a + 4).contains(&stuck) { bytes[stuck - a] = self.ram[stuck]; } }
            self.ram[a..a + 4].copy_from_slice(&bytes);
            return;
        }
        match address {
            0x1800_0600 => return self.pmu_control[0] = value,
            0x1801_2600 => return self.pmu_control[1] = value,
            0x1800_4010 => return self.bank_index = value,
            0x1800_4044 => return self.pda.push((self.bank_index, value)),
            0x1800_2020 => return self.int_status &= !value,
            0x1800_2024 => return self.host_mask = value,
            0x1800_2040 => return self.to_chip_mailbox.push(value),
            0x1800_2048 => return self.mailbox_data = value,
            _ => {}
        }
        let mut released = false;
        for core in &mut self.cores {
            if address == core.wrapper + 0x408 { core.ioctl = value; core.ioctls.push(value); return; }
            if address == core.wrapper + 0x800 {
                let before = core.in_reset;
                core.in_reset = value & 1 != 0;
                if before && !core.in_reset { core.resets += 1; released = core.id == 0x82A; }
                if released { break; }
                return;
            }
        }
        if released { self.start(); return; }
        self.unknown.push(address);
    }
    // The ARM out of reset: it runs what RAM holds; the model's firmware boots if that is the image and the NVRAM.
    fn start(&mut self) {
        self.running = true;
        let image = &self.ram[..self.firmware.len()] == &self.firmware[..];
        let place = RAM - self.nvram.len();
        let nvram = &self.ram[place..] == &self.nvram[..];
        let token = u32::from_le_bytes(self.ram[RAM - 4..].try_into().unwrap());
        let words = token & 0xFFFF;
        if image && nvram && token >> 16 == !words & 0xFFFF && !self.faults.never_boots { self.boot_in = Some(5); }
    }
    fn csr_read(&mut self) -> u8 {
        if let Some(n) = self.alp_in { if n == 0 { self.csr |= 0x40; self.alp_in = None; } else { self.alp_in = Some(n - 1); } }
        if let Some(n) = self.ht_in { if n == 0 { self.csr |= 0x80; self.ht_in = None; } else { self.ht_in = Some(n - 1); } }
        self.csr
    }
    fn csr_write(&mut self, value: u8) {
        self.csr_writes.push(value);
        if self.faults.deaf { return; }
        self.csr = value & 0x3F | self.csr & 0xC0;
        if value & 0x08 != 0 && !self.faults.no_alp && self.csr & 0x40 == 0 { self.alp_in = Some(3); }
        if value & 0x10 != 0 && !self.faults.no_ht && self.csr & 0x80 == 0 { self.ht_in = Some(3); }
    }
    // Function 2 ready once the firmware booted and the host told its protocol's version; the mailbox says so.
    fn f2_ready(&mut self) -> bool {
        if let Some(n) = self.boot_in { if n == 0 { self.booted = true; self.boot_in = None; } else { self.boot_in = Some(n - 1); } }
        if !self.booted || self.mailbox_data != sdpcm::VERSION << 16 { return false; }
        if self.to_host_mailbox == 0 {
            self.to_host_mailbox = if self.faults.halt { 0x10 } else { 0x02 | 4 << 16 };
            self.int_status |= 1 << 7;
        }
        true
    }
    // A frame from the dongle: its headers (the window as given), then `payload`.
    fn send(&mut self, channel: u8, payload: &[u8], window: u8) {
        let mut frame = vec![0u8; sdpcm::HEADER];
        let length = sdpcm::header(&mut frame, channel, self.sequence, payload.len());
        frame[8] = self.flow;
        frame[9] = window;
        frame.extend_from_slice(payload);
        assert_eq!(frame.len(), length);
        self.sequence = self.sequence.wrapping_add(1);
        if self.faults.bad_header_once { self.faults.bad_header_once = false; frame[2] ^= 0x01; }
        self.to_host.push_back(frame);
        self.int_status |= 1 << 6;
    }
    // An event the firmware sends where its mask asks for it.
    fn event(&mut self, kind: u32, status: u32, data: &[u8], window: u8) {
        if self.mask[kind as usize / 8] & 1 << (kind % 8) == 0 { return; }
        let payload = event_payload(kind, status, 0, [0; 6], data, 0);
        self.send(sdpcm::CHANNEL_EVENT, &payload, window);
    }
    // An event of a link: its reason, flags and address.
    fn link_event(&mut self, kind: u32, status: u32, reason: u32, flags: u16, address: [u8; 6], window: u8) {
        if self.mask[kind as usize / 8] & 1 << (kind % 8) == 0 { return; }
        let payload = event_flagged(kind, status, reason, flags, address, &[], 0);
        self.send(sdpcm::CHANNEL_EVENT, &payload, window);
    }
    // An Ethernet frame to the host on the data channel, behind a BDC header of `interface`.
    fn data(&mut self, frame: &[u8], interface: u8, window: u8) {
        let mut payload = vec![0x20, 0, interface, 0];
        payload.extend_from_slice(frame);
        self.send(sdpcm::CHANNEL_DATA, &payload, window);
    }
    // After a join asked (`value`, `join`'s or WLC_SET_SSID's): the events its plan says.
    fn joined(&mut self, value: &[u8], by_ssid: bool, window: u8) {
        let at = if by_ssid { 36 } else { 56 };
        let mut bssid: [u8; 6] = value[at..at + 6].try_into().unwrap();
        if bssid == [0xFF; 6] { bssid = AP; }
        let sup = self.vars.get("sup_wpa").copied().unwrap_or(0) == 1;
        match self.plan {
            Plan::Joins | Plan::HandshakeFails(_) => {
                self.link_event(event::AUTH, 0, 0, 0, bssid, window);
                self.link_event(event::ASSOC, 0, 0, 0, bssid, window);
                self.link_event(event::LINK, 0, 0, 1, bssid, window);
                self.link_event(event::SET_SSID, 0, 0, 0, bssid, window);
                self.associated = Some(bssid);
                match self.plan {
                    Plan::HandshakeFails(reason) if sup => self.link_event(event::PSK_SUP, 7, reason, 0, bssid, window),
                    _ if sup => self.link_event(event::PSK_SUP, 6, 0, 0, bssid, window),
                    _ => {}
                }
            }
            Plan::NotFound => self.link_event(event::SET_SSID, 3, 0, 0, [0; 6], window),
            Plan::AuthRefused(status) => {
                self.link_event(event::AUTH, 1, status, 0, bssid, window);
                self.link_event(event::SET_SSID, 1, 0, 0, bssid, window);
            }
            Plan::Silent => {}
        }
    }
    // A CLM chunk (`clmload`'s value): its header checked, its bytes kept; an error code, or 0.
    fn clm_chunk(&mut self, value: &[u8]) -> i32 {
        let k = self.clm_requests;
        self.clm_requests += 1;
        if self.faults.clm_refuse == Some(k) { return -2; }
        let (flags, kind) = (u16::from_le_bytes([value[0], value[1]]), u16::from_le_bytes([value[2], value[3]]));
        let length = u32::from_le_bytes(value[4..8].try_into().unwrap());
        assert_eq!((flags >> 12, kind, u32::from_le_bytes(value[8..12].try_into().unwrap())), (1, 2, 0), "handler version 1, a CLM, no CRC");
        assert_eq!(length as usize, value.len() - 12, "the chunk's length is what follows its header");
        assert!(length <= 1400, "chunks of 1400 bytes at most");
        if flags & 2 != 0 { self.clm.clear(); self.clm_done = false; }
        assert!(!self.clm_done, "no chunk after the last");
        self.clm.extend_from_slice(&value[12..]);
        self.clm_flags.push(flags);
        self.clm_lengths.push(length);
        if flags & 4 != 0 { self.clm_done = true; }
        0
    }
    // An escan's value checked, its results then sent (where the mask asks for them), then its end.
    fn escan(&mut self, value: &[u8], window: u8) {
        let count = u32::from_le_bytes(value[68..72].try_into().unwrap()) as usize;
        assert_eq!(value.len(), 72 + 2 * count, "the parameters and the chanspecs the count says, no SSIDs");
        assert_eq!((u32::from_le_bytes(value[0..4].try_into().unwrap()), u16::from_le_bytes([value[4], value[5]])), (1, 1), "version 1, start");
        let sync = u16::from_le_bytes([value[6], value[7]]);
        assert!(value[8..44].iter().all(|&b| b == 0) && value[44..50] == [0xFF; 6] && value[50] == 2, "any SSID, any BSSID, any BSS type");
        for at in [52, 56, 60, 64] { assert_eq!(i32::from_le_bytes(value[at..at + 4].try_into().unwrap()), -1, "the firmware's own probes and times"); }
        let chanspecs: Vec<u16> = (0..count).map(|k| u16::from_le_bytes([value[72 + 2 * k], value[73 + 2 * k]])).collect();
        self.scans.push((sync, value[51]));
        self.scan_chanspecs.push(chanspecs.clone());
        // Only the networks on the channels asked (their control channel's 20 MHz chanspec, D11AC), or all.
        let on = |net: &Net| chanspecs.is_empty() || chanspecs.contains(&(0x1000 | scan::channel(net.chanspec, 2).0 as u16)) || net.ctl_ch != 0 && chanspecs.contains(&(0x1000 | net.ctl_ch as u16));
        for net in self.networks.clone().iter().filter(|n| on(n)) { self.event(event::ESCAN_RESULT, event::PARTIAL, &escan_data(sync, Some(&bss_info(net))), window); }
        for data in self.extra_results.clone() { self.event(event::ESCAN_RESULT, event::PARTIAL, &data, window); }
        if !self.faults.scan_never_ends { self.event(event::ESCAN_RESULT, event::SUCCESS, &escan_data(sync, None), window); }
    }
    fn received(&mut self, frame: Vec<u8>) {
        let header = sdpcm::parse(&frame).expect("a host frame's header").expect("not empty");
        self.host_sequences.push(header.sequence);
        let window = if self.faults.no_credit { header.sequence.wrapping_add(1) } else { header.sequence.wrapping_add(8) };
        if header.channel == sdpcm::CHANNEL_DATA {
            self.host_data.push(frame[header.offset as usize..header.length as usize].to_vec());
            // The firmware's window given back in a frame of no payload, as it sends them.
            if !self.data_no_window { self.send(sdpcm::CHANNEL_EVENT, &[], window); }
            self.host_frames.push(frame);
            return;
        }
        assert_eq!(header.channel, sdpcm::CHANNEL_CONTROL);
        let body = &frame[header.offset as usize..header.length as usize];
        let request = sdpcm::answer(body).expect("a BCDC header");
        let data = &body[sdpcm::DCMD_HEADER..];
        assert_eq!(data.len(), request.length as usize, "the buffer is the request's length");
        let variable = request.cmd == sdpcm::GET_VAR || request.cmd == sdpcm::SET_VAR;
        let name_end = if variable { data.iter().position(|&b| b == 0).unwrap() } else { 0 };
        let name = std::str::from_utf8(&data[..name_end]).unwrap().to_string();
        let value = if variable { data[name_end + 1..].to_vec() } else { data.to_vec() };
        let mut answer = vec![0u8; request.length as usize];
        let mut flags = request.flags;
        let mut code = 0i32;
        // What the request starts once it is answered: a scan, or a scan's stop; a join; a leave.
        let (mut scan, mut stop) = (None, false);
        let (mut join, mut leave) = (None, false);
        let int = |v: &[u8]| u32::from_le_bytes(v[..4].try_into().unwrap());
        match (request.cmd, name.as_str()) {
            (sdpcm::GET_VAR, "ver") => { let n = VERSION.len().min(answer.len()); answer[..n].copy_from_slice(&VERSION[..n]) }
            (sdpcm::GET_VAR, "cur_etheraddr") => answer[..6].copy_from_slice(&MAC),
            (sdpcm::GET_VAR, "long") => { for (k, b) in answer.iter_mut().enumerate() { *b = k as u8; } }
            (sdpcm::SET_VAR, "clmload") => code = self.clm_chunk(&value),
            (sdpcm::GET_VAR, "clmload_status") => answer[..4].copy_from_slice(&((!(self.clm_done && self.clm == self.clm_expected)) as u32).to_le_bytes()),
            (sdpcm::GET_VAR, "event_msgs") => answer[..16].copy_from_slice(&self.mask),
            (sdpcm::SET_VAR, "event_msgs") => { assert_eq!(value.len(), 16, "the mask's 16 bytes"); self.mask.copy_from_slice(&value); }
            (sdpcm::GET_VERSION, _) => answer[..4].copy_from_slice(&self.io_type.to_le_bytes()),
            (sdpcm::UP, _) => self.radio_up = true,
            (sdpcm::GET_VALID_CHANNELS, _) => {
                assert!(u32::from_le_bytes(value[..4].try_into().unwrap()) as usize >= CHANNELS.len(), "room for the list");
                // The CLM's US: 1 to 11; any other country here: 1 to 13.
                let channels: Vec<u8> = if self.country[..2] == *b"US" { CHANNELS.to_vec() } else { (1..=13).collect() };
                answer[..4].copy_from_slice(&(channels.len() as u32).to_le_bytes());
                for (k, &c) in channels.iter().enumerate() { answer[4 + 4 * k..8 + 4 * k].copy_from_slice(&(c as u32).to_le_bytes()); }
            }
            (sdpcm::SET_VAR, "escan") if self.radio_up => scan = Some(value.clone()),
            (sdpcm::SET_VAR, "escan") => code = -4,
            (sdpcm::SCAN, _) => { self.stops += 1; self.stop_bytes = value.clone(); stop = true; }
            (sdpcm::GET_VAR, "sup_wpa") if self.faults.no_supplicant => code = -23,
            (sdpcm::SET_VAR, "sup_wpa") if self.faults.no_supplicant => code = -23,
            // The firmware's glomming to the host is on (7) until set, as the board's firmware answered.
            (sdpcm::GET_VAR, "bus:txglom") => answer[..4].copy_from_slice(&self.vars.get("bus:txglom").copied().unwrap_or(7).to_le_bytes()),
            (sdpcm::GET_VAR, "sup_wpa" | "wsec" | "wpa_auth" | "auth" | "roam_off") => answer[..4].copy_from_slice(&self.vars.get(name.as_str()).copied().unwrap_or(0).to_le_bytes()),
            (sdpcm::SET_VAR, "sup_wpa" | "wsec" | "wpa_auth" | "auth" | "roam_off" | "bus:txglom") => { assert_eq!(value.len(), 4); self.vars.insert(name.clone(), int(&value)); }
            (sdpcm::SET_INFRA, _) => self.infra = int(&value),
            (sdpcm::GET_INFRA, _) => answer[..4].copy_from_slice(&self.infra.to_le_bytes()),
            (sdpcm::SET_WSEC_PMK, _) => { assert_eq!(value.len(), 68, "key_len, flags, 64 bytes of key"); self.pmk = Some(value.clone()); }
            (sdpcm::SET_VAR, "join") if self.faults.no_join_iovar => code = -23,
            (sdpcm::SET_VAR, "join") => join = Some((value.clone(), false)),
            (sdpcm::SET_SSID, _) => join = Some((value.clone(), true)),
            (sdpcm::DISASSOC, _) => { assert_eq!(value.len(), 12); self.disassocs.push(value.clone()); leave = true; }
            (sdpcm::GET_VAR, "country") => answer[..12].copy_from_slice(&self.country),
            (sdpcm::SET_VAR, "country") if self.faults.country_refused => code = -2,
            (sdpcm::SET_VAR, "country") => { assert_eq!(value.len(), 12); self.country.copy_from_slice(&value); self.countries.push(value.clone()); }
            _ => code = -23,
        }
        if code != 0 { flags |= sdpcm::DCMD_ERROR; }
        let status = code as u32;
        let mut payload = Vec::new();
        for word in [request.cmd, request.length, flags, status] { payload.extend_from_slice(&word.to_le_bytes()); }
        payload.extend_from_slice(&answer);
        if self.faults.event_and_stale_first {
            self.send(sdpcm::CHANNEL_EVENT, &[0u8; 40], window);
            let mut stale = payload.clone();
            stale[10..12].copy_from_slice(&(request.id().wrapping_sub(1)).to_le_bytes());
            self.send(sdpcm::CHANNEL_CONTROL, &stale, window);
        }
        self.send(sdpcm::CHANNEL_CONTROL, &payload, window);
        // The events a request caused come after its answer.
        if let Some(value) = scan { self.escan(&value, window); }
        if stop { let sync = self.scans.last().map_or(0, |s| s.0); self.event(event::ESCAN_RESULT, event::ABORT, &escan_data(sync, None), window); }
        if let Some((value, by_ssid)) = join {
            let v = |name: &str| self.vars.get(name).copied().unwrap_or(0);
            self.joins.push(Asked { value: value.clone(), by_ssid, auth: v("auth"), wsec: v("wsec"), wpa_auth: v("wpa_auth"), sup_wpa: v("sup_wpa"), infra: self.infra, pmk: self.pmk.clone() });
            self.joined(&value, by_ssid, window);
        }
        if leave {
            if let Some(bssid) = self.associated.take() {
                self.link_event(event::DISASSOC, 0, 0, 0, bssid, window);
                self.link_event(event::LINK, 0, 2, 0, bssid, window);
            }
        }
        if self.faults.long_event { self.send(sdpcm::CHANNEL_EVENT, &vec![0x5A; 3000], window); }
        self.host_frames.push(frame);
    }
}

struct F1(Rc<RefCell<Dongle>>);
impl model::Function for F1 {
    fn read(&mut self, address: u32) -> u8 {
        let mut d = self.0.borrow_mut();
        match address {
            0x1000A..=0x1000C => d.window[(address - 0x1000A) as usize],
            0x1000E => d.csr_read(),
            0x1000F => d.pull_up.unwrap_or(0x0F),
            _ => 0,
        }
    }
    fn write(&mut self, address: u32, value: u8) {
        let mut d = self.0.borrow_mut();
        match address {
            0x1000A..=0x1000C => d.window[(address - 0x1000A) as usize] = value,
            0x1000E => d.csr_write(value),
            0x1000F => d.pull_up = Some(value),
            0x10008 => d.watermark = Some(value),
            0x1000D => d.frame_control.push(value),
            _ => {}
        }
    }
    fn read_bytes(&mut self, address: u32, incrementing: bool, out: &mut [u8]) {
        assert!(address & 0x8000 != 0 && incrementing && out.len() % 4 == 0, "32-bit backplane reads");
        let mut d = self.0.borrow_mut();
        let base = d.base() | (address & 0x7FFF);
        for (k, word) in out.chunks_mut(4).enumerate() { word.copy_from_slice(&d.read32(base + 4 * k as u32).to_le_bytes()); }
    }
    fn write_bytes(&mut self, address: u32, incrementing: bool, data: &[u8]) {
        assert!(address & 0x8000 != 0 && incrementing && data.len() % 4 == 0, "32-bit backplane writes");
        let mut d = self.0.borrow_mut();
        let base = d.base() | (address & 0x7FFF);
        assert!(((address & 0x7FFF) as usize) + data.len() <= 0x8000, "a transfer within its window");
        for (k, word) in data.chunks(4).enumerate() { d.write32(base + 4 * k as u32, u32::from_le_bytes(word.try_into().unwrap())); }
    }
    fn reset(&mut self) { self.0.borrow_mut().reset(); }
}

struct F2(Rc<RefCell<Dongle>>);
impl model::Function for F2 {
    fn read(&mut self, _: u32) -> u8 { 0 }
    fn write(&mut self, _: u32, _: u8) {}
    fn read_bytes(&mut self, address: u32, _: bool, out: &mut [u8]) {
        assert!((chip::F2_ADDRESS..0x1_0000).contains(&address), "function 2 in the chip common's window, its address moving on as Linux's too");
        let mut d = self.0.borrow_mut();
        out.fill(0);
        if d.reading.is_none() { let Some(frame) = d.to_host.pop_front() else { return }; d.reading = Some((frame, 0)); }
        let (frame, at) = d.reading.as_mut().unwrap();
        let take = out.len().min(frame.len().saturating_sub(*at));
        out[..take].copy_from_slice(&frame[*at..*at + take]);
        *at += out.len();
        if *at >= frame.len() { d.reading = None; }
    }
    fn write_bytes(&mut self, address: u32, _: bool, data: &[u8]) {
        assert!((chip::F2_ADDRESS..0x1_0000).contains(&address), "function 2 in the chip common's window, its address moving on as Linux's too");
        let mut d = self.0.borrow_mut();
        d.from_host.extend_from_slice(data);
        let length = u16::from_le_bytes([d.from_host[0], d.from_host[1]]) as usize;
        // A frame past one block comes as whole blocks, as Linux's brcmfmac sends it; a shorter one padded to a word.
        let sent = if length > 512 { length.next_multiple_of(512) } else { length.next_multiple_of(4) };
        if d.from_host.len() >= sent {
            assert_eq!(d.from_host.len(), sent, "a frame padded to whole blocks or to a word, nothing after it");
            let frame: Vec<u8> = d.from_host.drain(..).collect();
            d.frame_bytes.push(sent);
            d.received(frame[..length].to_vec());
        }
    }
    fn ready(&mut self) -> bool { self.0.borrow_mut().f2_ready() }
    fn abort(&mut self) { let mut d = self.0.borrow_mut(); d.reading = None; d.from_host.clear(); }
    fn reset(&mut self) {}
}

/// Made-up firmware: 70 000 bytes over three windows, not a whole number of words.
fn firmware() -> Vec<u8> { (0..70_002u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect() }

fn packed() -> Vec<u8> { let mut out = [0u8; 512]; let n = nvram::pack(NVRAM_TEXT, &mut out).unwrap(); out[..n].to_vec() }

struct Bench { dongle: Rc<RefCell<Dongle>>, host: Option<model::TestHost>, firmware: Vec<u8>, nvram: Vec<u8>, log: Vec<String> }

fn bench(faults: Faults) -> Bench { bench_on(faults, model::Faults::default(), 0) }

// On a controller and card of `controller`'s faults, the card deaf to `deaf` CMD5s after each RES.
fn bench_on(faults: Faults, controller: model::Faults, deaf: u32) -> Bench {
    let (firmware, nvram) = (firmware(), packed());
    let dongle = Rc::new(RefCell::new(Dongle::new(&firmware, &nvram, faults)));
    let mut card = model::Card::new(0x02D0, 0xA9A6, vec![Box::new(F1(dongle.clone())), Box::new(F2(dongle.clone()))]);
    card.deaf_after_reset = deaf;
    Bench { dongle, host: Some(model::host(card, controller)), firmware, nvram, log: Vec::new() }
}

type TestChip = chip::Chip<model::Model, model::TestClock>;

impl Bench {
    fn up(&mut self) -> Result<TestChip, (Stage, Error)> {
        let host = self.host.take().unwrap();
        let log = &mut self.log;
        chip::up(host, &self.firmware, &self.nvram, &mut |args: std::fmt::Arguments| log.push(args.to_string()))
    }
}

#[test]
fn the_chip_comes_up_and_answers_its_version_and_mac() {
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().expect("the chip up");
    {
        let d = bench.dongle.borrow();
        // The firmware at RAM's start and the NVRAM at its end, written while the ARM was held; then it ran.
        assert_eq!(&d.ram[..d.firmware.len()], &d.firmware[..]);
        assert_eq!(&d.ram[RAM - d.nvram.len()..], &d.nvram[..]);
        assert!(!d.ram_written_running && d.running && d.booted);
        // The clocks: ALP asked with the chip's own requests off, then forced; HT asked, forced for function 2, then as it was.
        let csr = d.csr_writes.clone();
        assert_eq!(csr[..3], [0x28, 0x21, 0x10]);
        assert_eq!(csr[3] & 0x02, 0x02);
        assert_eq!(csr[4], csr[3] & !0x02);
        assert_eq!((d.pull_up, d.watermark), (Some(0), Some(8)));
        // The ARM held then let run once; the 802.11 core reset with its PHY clocked; bank 3 not remapped.
        let arm = d.cores.iter().find(|c| c.id == 0x82A).unwrap();
        assert_eq!((arm.resets, arm.ioctls.clone()), (1, vec![0x03, 0x03, 0x03, 0x01]));
        let d11 = d.cores.iter().find(|c| c.id == 0x812).unwrap();
        assert_eq!(d11.ioctls, [0x0F, 0x07, 0x05]);
        assert!(d.pda.contains(&(3, 0)));
        // The protocol's version told before function 2; the host's interrupts; the PMU reloads with a backplane reset.
        assert_eq!((d.mailbox_data, d.host_mask), (4 << 16, chip::INT_HOST));
        assert_eq!(d.pmu_control[0], chip::PMU_RELOAD);
        assert!(d.unknown.is_empty(), "registers the model does not have: {:x?}", d.unknown);
    }
    assert_eq!(chip.ram, RAM as u32);
    assert_eq!(chip.needed.arm.wrapper, 0x1810_3000);
    let model = &chip.host.bus;
    assert_eq!((model.card.block_size(1), model.card.block_size(2)), (64, 512));
    assert_eq!(model.card.cccr[0x02], 0x06);
    assert_eq!(model.card.cccr[0xF1], chip::WLAN_RESET);
    assert!(model.card.four() && model.hz() == 12_000_000);
    assert!(bench.log.iter().any(|l| l == "CHIP 43430 (0xa9a6) REVISION 1, PACKAGE 2, 7 CORES, INTERCONNECT 1 (ID 0x1721a9a6)"), "{:#?}", bench.log);
    assert!(bench.log.iter().any(|l| l == "RAM: 524288 BYTES (SOCRAM REVISION 23, INFO 0x00000040)"));
    assert_eq!(bench.log.last().unwrap(), "FUNCTION 2 READY: THE FIRMWARE RUNS");

    let mut version = [0u8; 256];
    let length = chip.get_variable("ver", &mut version).expect("ver");
    assert_eq!(&version[..VERSION.len()], VERSION);
    assert_eq!(length, 256);
    let mut mac = [0u8; 6];
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6));
    assert_eq!(mac, MAC);
    // The mailbox read and acknowledged; two control frames, sequences 0 and 1, ids 1 and 2.
    assert_eq!(chip.mailbox, Some(0x02 | 4 << 16));
    let d = bench.dongle.borrow();
    assert_eq!(d.to_chip_mailbox, [chip::MAILBOX_ACK]);
    assert_eq!(d.host_sequences, [0, 1]);
    let ids: Vec<u16> = d.host_frames.iter().map(|f| sdpcm::answer(&f[12..]).unwrap().id()).collect();
    assert_eq!(ids, [1, 2]);
    assert_eq!(d.host_frames[1].len(), 12 + 16 + 14 + 6);
    assert_eq!(chip.counts, chip::Counts { frames: 2, ..chip::Counts::default() });
}

#[test]
fn the_chip_comes_up_again_after_the_driver_restarts() {
    let mut bench = bench(Faults::default());
    let chip = bench.up().expect("the first time");
    // A new driver: the card's I/O reset, which resets the backplane too, and everything again.
    bench.host = Some(chip.host);
    let mut chip = bench.up().expect("the second time");
    let mut mac = [0u8; 6];
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6));
    assert_eq!(bench.dongle.borrow().cores.iter().find(|c| c.id == 0x82A).unwrap().resets, 1, "the new backplane's ARM let run once");
}

#[test]
fn the_chip_comes_up_on_mmc1_as_the_board_has_it() {
    // The Orange Pi Zero Plus 2 (100004-MOB-0015): a 200 kHz card clock undivided, a FIFO reset that ends late, the card
    // silent to the first CMD5 after RES; brought up from power-on, then again after a restart (whose RES the card takes).
    let controller = model::Faults { base_hz: Some(model::MMC1_HZ), fifo_lag: 16, ..model::Faults::default() };
    let mut bench = bench_on(Faults::default(), controller, 1);
    let chip = bench.up().expect("the chip up");
    bench.host = Some(chip.host);
    let mut chip = bench.up().expect("up again");
    let model = &chip.host.bus;
    assert!(model.card.four() && model.hz() == model::MMC1_HZ, "data undivided, at {} Hz", model.hz());
    assert!(model.fifo_dropped > 0);
    let probes: Vec<u32> = model.seen.windows(2).filter(|w| w[0].index == 0 && w[1].index == 5).map(|w| w[0].flags & host::INIT_SEQUENCE).collect();
    assert!(probes.len() == 2 && probes.iter().all(|&f| f != 0), "each set-up's CMD0 sends the 80 clocks first");
    let line = "CARD CLOCK 200000 HZ UNDIVIDED (TIMED), DIVIDERS 0 TO IDENTIFY, 0 AFTER";
    assert_eq!(bench.log.iter().filter(|l| l.starts_with("SDIO CARD: MANFID 0x02d0:0xa9a6") && l.ends_with(line)).count(), 2, "{:#?}", bench.log);
    {
        let d = bench.dongle.borrow();
        assert_eq!(&d.ram[..d.firmware.len()], &d.firmware[..]);
        assert!(d.running && d.booted);
    }
    let mut mac = [0u8; 6];
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6));
    assert_eq!(mac, MAC);
}

#[test]
fn the_enumeration_rom_is_read_as_its_descriptors_say() {
    let words = erom(&CORES);
    let mut at = 0;
    let cores = chip::scan(|| { let w = words[at]; at += 1; Ok(w) }).unwrap();
    let found: Vec<(u16, u8, u32, u32)> = cores.all().iter().map(|c| (c.id, c.revision, c.base, c.wrapper)).collect();
    let expected: Vec<(u16, u8, u32, u32)> = CORES.iter().map(|&(id, rev, base, wrapper, _)| (id, rev, base, wrapper)).collect();
    assert_eq!(found, expected, "the component without regions left out, the master's wrapper taken, the others skipped");
    assert_eq!(at, words.len(), "read to its end-of-table");
    // A ROM that never ends is read EROM_WORDS words at most.
    let mut reads = 0;
    let cores = chip::scan(|| { reads += 1; Ok(0x0000_0000) }).unwrap();
    assert_eq!((cores.all().len(), reads), (0, chip::EROM_WORDS));
}

#[test]
fn the_ram_size_from_the_socram() {
    let banks = |sizes: Vec<u32>| move |index: u32| Ok(sizes[index as usize]);
    assert_eq!(chip::socram_size(23, 4 << 4, banks(vec![0x0F; 4])), Ok(512 * 1024));
    assert_eq!(chip::socram_size(23, 0x11 << 4, banks(vec![0x0F; 17])), Ok(17 * 128 * 1024), "revision 23 and later: a fifth bit of banks");
    assert_eq!(chip::socram_size(10, 0x13 << 4, banks(vec![0x07; 3])), Ok(3 * 64 * 1024), "before 23: four bits");
    assert_eq!(chip::socram_size(5, 3 << 4 | 3, banks(vec![])), Ok(3 * 128 * 1024), "old revisions: banks of one size");
    assert_eq!(chip::socram_size(5, 2 << 20 | 3 << 4 | 3, banks(vec![])), Ok(2 * 128 * 1024 + 32 * 1024), "and a smaller last one");
    assert_eq!(chip::socram_size(3, 0x40, banks(vec![])), Err(Error::RamSize(3, 0x40)));
    assert_eq!(chip::socram_size(23, 0, banks(vec![])), Err(Error::RamSize(23, 0)));
}

#[test]
fn the_nvram_is_packed_as_the_firmware_reads_it() {
    let packed = packed();
    let body = b"boardtype=0x0726\0macaddr=02:11:22:33:44:55\0xtalfreq=26000\0ccode=ALL\0\0";
    assert_eq!(&packed[..body.len()], body);
    let padded = body.len().next_multiple_of(4);
    assert!(packed[body.len()..padded].iter().all(|&b| b == 0));
    let words = (padded / 4) as u32;
    assert_eq!(u32::from_le_bytes(packed[padded..].try_into().unwrap()), !words << 16 | words);
    assert_eq!(nvram::token(padded), !words << 16 | words);
    assert_eq!(nvram::value(&packed, "macaddr"), Some(&b"02:11:22:33:44:55"[..]));
    assert_eq!(nvram::value(&packed, "mac"), None);
    let mut out = [0u8; 64];
    assert_eq!(nvram::pack(b"a=1\nnot a variable\n", &mut out), Err(nvram::Error::Line(2)));
    assert_eq!(nvram::pack(b"=1\n", &mut out), Err(nvram::Error::Line(1)));
    assert_eq!(nvram::pack(b"a b=1\n", &mut out), Err(nvram::Error::Line(1)));
    assert_eq!(nvram::pack("k=\u{e9}\n".as_bytes(), &mut out), Err(nvram::Error::Line(1)));
    assert!(matches!(nvram::pack(&b"key=value\n".repeat(10), &mut out), Err(nvram::Error::TooLong(_))));
    // An empty text is two zero words: a NUL padded, and a length of one word.
    assert_eq!(nvram::pack(b"# nothing\n", &mut out), Ok(8));
    assert_eq!(out[..8], [0, 0, 0, 0, 1, 0, 0xFE, 0xFF]);
}

#[test]
fn the_sdpcm_headers() {
    let mut frame = [0u8; 40];
    let length = sdpcm::header(&mut frame, sdpcm::CHANNEL_CONTROL, 7, 20);
    assert_eq!((length, &frame[..12]), (32, &[32, 0, 0xDF, 0xFF, 7, 0, 0, 12, 0, 0, 0, 0][..]));
    let header = sdpcm::parse(&frame).unwrap().unwrap();
    assert_eq!(header, sdpcm::Header { length: 32, sequence: 7, channel: 0, next: 0, offset: 12, flow: 0, window: 0 });
    assert_eq!(sdpcm::parse(&[0u8; 12]), Ok(None));
    let mut bad = frame;
    bad[2] ^= 1;
    assert_eq!(sdpcm::parse(&bad), Err(sdpcm::Bad::Checksum(32, 0xFFDE)));
    let mut short = [0u8; 12];
    short[..4].copy_from_slice(&[8, 0, 0xF7, 0xFF]);
    assert_eq!(sdpcm::parse(&short), Err(sdpcm::Bad::Short(8)));
    let mut offset = frame;
    offset[7] = 40;
    assert_eq!(sdpcm::parse(&offset), Err(sdpcm::Bad::Offset(40, 32)));
    // The window: a sequence number the host may send, counting up and wrapping.
    assert!(sdpcm::credit(0, 1) && sdpcm::credit(255, 3) && sdpcm::credit(10, 17));
    assert!(!sdpcm::credit(5, 5) && !sdpcm::credit(10, 9) && !sdpcm::credit(0, 200));
}

#[test]
fn the_bcdc_requests() {
    let mut out = [0xAAu8; 64];
    let mut query = [0u8; 16];
    let n = sdpcm::variable(&mut query, "ver", &[]);
    assert_eq!(&query[..n], b"ver\0");
    let length = sdpcm::dcmd(&mut out, sdpcm::GET_VAR, false, 0, 0x1234, &query[..n], 10);
    assert_eq!(length, 26);
    assert_eq!(&out[..16], &[6, 1, 0, 0, 10, 0, 0, 0, 0, 0, 0x34, 0x12, 0, 0, 0, 0]);
    assert_eq!(&out[16..26], b"ver\0\0\0\0\0\0\0");
    sdpcm::dcmd(&mut out, sdpcm::SET_VAR, true, 1, 2, &[], 0);
    let answer = sdpcm::answer(&out).unwrap();
    assert_eq!((answer.cmd, answer.length, answer.id(), answer.failed(), answer.flags & 0xF000), (263, 0, 2, false, 0x1000));
    assert_eq!(sdpcm::answer(&out[..15]), None);
}

#[test]
fn a_chip_that_is_not_the_43430a1_is_refused() {
    for id in [CHIP_ID & !0xF_0000, CHIP_ID & !0xFFFF | 43455, CHIP_ID & !(0xF << 28)] {
        let mut bench = bench(Faults::default());
        bench.dongle.borrow_mut().chip_id = id;
        assert_eq!(bench.up().err(), Some((Stage::ChipId, Error::Chip(id))));
        assert!(bench.dongle.borrow().ram.iter().all(|&b| b == 0xEE), "nothing written to RAM");
    }
}

#[test]
fn no_alp_clock_fails_at_its_deadline() {
    let mut bench = bench(Faults { no_alp: true, ..Faults::default() });
    match bench.up() {
        Err((Stage::Alp, Error::Clock(csr))) => assert_eq!(csr, 0x28),
        other => panic!("{:?}", other.err()),
    }
}

#[test]
fn a_backplane_that_keeps_nothing_written_is_found_at_once() {
    let mut bench = bench(Faults { deaf: true, ..Faults::default() });
    assert_eq!(bench.up().err(), Some((Stage::Alp, Error::ClockCsr(0x28, 0))));
}

#[test]
fn a_missing_core_is_named() {
    let mut bench = bench(Faults::default());
    bench.dongle.borrow_mut().erom = erom(&CORES[..4]);
    assert_eq!(bench.up().err(), Some((Stage::Erom, Error::MissingCore(0x80E))));
}

#[test]
fn an_always_on_bus_has_its_pmu_as_a_core() {
    let mut bench = bench(Faults::default());
    bench.dongle.borrow_mut().caps_ext = chip::AOB;
    bench.up().unwrap();
    assert_eq!(bench.dongle.borrow().pmu_control, [0, chip::PMU_RELOAD]);
}

#[test]
fn a_firmware_too_big_for_the_ram_is_not_sent() {
    let mut bench = bench(Faults::default());
    bench.firmware = vec![0; RAM];
    assert_eq!(bench.up().err(), Some((Stage::RamSize, Error::TooBig(RAM + bench.nvram.len(), RAM as u32))));
    assert!(bench.dongle.borrow().ram.iter().all(|&b| b == 0xEE));
}

#[test]
fn a_ram_byte_that_did_not_take_is_found_by_the_read_back() {
    let mut bench = bench(Faults { stuck_ram: Some(40_003), ..Faults::default() });
    assert_eq!(bench.up().err(), Some((Stage::Firmware, Error::Mismatch(40_003))));
    assert!(!bench.dongle.borrow().running, "the ARM stays held");
}

#[test]
fn firmware_that_does_not_run_fails_at_function_2() {
    let mut bench = bench(Faults { never_boots: true, ..Faults::default() });
    let token = nvram::token(bench.nvram.len() - 4);
    let error = bench.up().err();
    assert_eq!(error, Some((Stage::Function2, Error::NotStarted(token))), "RAM's last word still the NVRAM's");
}

#[test]
fn no_ht_clock_fails_at_its_deadline() {
    let mut bench = bench(Faults { no_ht: true, ..Faults::default() });
    assert!(matches!(bench.up().err(), Some((Stage::Ht, Error::Clock(csr))) if csr & chip::HT_AVAILABLE == 0));
}

#[test]
fn events_and_stale_answers_are_passed_over() {
    let mut bench = bench(Faults { event_and_stale_first: true, ..Faults::default() });
    let mut chip = bench.up().unwrap();
    let mut mac = [0u8; 6];
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6));
    assert_eq!(mac, MAC);
    assert_eq!((chip.counts.events, chip.counts.stale, chip.counts.frames), (1, 1, 3));
}

#[test]
fn the_firmwares_error_is_its_status() {
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().unwrap();
    assert_eq!(chip.get_variable("nothing", &mut [0u8; 4]), Err(Error::Status(-23)));
}

#[test]
fn no_credit_waits_and_fails_then_credit_given_lets_the_next_go() {
    let mut bench = bench(Faults { no_credit: true, ..Faults::default() });
    let mut chip = bench.up().unwrap();
    let mut mac = [0u8; 6];
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6), "the first: the window the host starts with");
    let start = chip.host.clock.now;
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Err(Error::NoCredit));
    assert!(chip.host.clock.now - start >= chip::ANSWER_NS);
    assert_eq!(bench.dongle.borrow().host_frames.len(), 1, "nothing sent past the window");
    // An event that opens the window.
    { let mut d = bench.dongle.borrow_mut(); d.faults.no_credit = false; d.send(sdpcm::CHANNEL_EVENT, &[0; 8], 9); }
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6));
}

#[test]
fn a_bad_header_aborts_function_2_and_the_next_request_goes() {
    let mut bench = bench(Faults { bad_header_once: true, ..Faults::default() });
    let mut chip = bench.up().unwrap();
    let mut mac = [0u8; 6];
    assert!(matches!(chip.get_variable("cur_etheraddr", &mut mac), Err(Error::Frame(sdpcm::Bad::Checksum(..)))));
    assert!(chip.host.bus.card.aborts.contains(&2));
    assert_eq!(bench.dongle.borrow().frame_control, [chip::READ_TERMINATE]);
    assert_eq!(chip.counts.bad, 1);
    // The lost answer carried the window: the host waits for the firmware's next frame, an event here.
    bench.dongle.borrow_mut().send(sdpcm::CHANNEL_EVENT, &[0; 8], 9);
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6));
    assert_eq!(chip.counts.gaps, 1, "the dropped frame's sequence number missed");
}

#[test]
fn a_long_answer_is_read_in_blocks_and_a_frame_past_the_buffer_drained() {
    let mut bench = bench(Faults { long_event: true, ..Faults::default() });
    let mut chip = bench.up().unwrap();
    let mut long = vec![0u8; 1200];
    assert_eq!(chip.get_variable("long", &mut long), Ok(1200));
    // The answer's buffer is the request's: its name and 1200 bytes, counting from 0.
    assert!(long.iter().enumerate().all(|(k, &b)| b == k as u8));
    let reads: Vec<u32> = chip.host.bus.seen.iter().filter(|s| s.index == 53 && s.arg >> 28 & 7 == 2 && s.arg >> 31 == 0).map(|s| s.arg).collect();
    assert!(reads.iter().any(|a| a >> 27 & 1 == 1), "a block-mode read of function 2");
    // The 3000-byte event after it is drained and dropped; the next request still goes.
    let mut mac = [0u8; 6];
    assert_eq!(chip.get_variable("cur_etheraddr", &mut mac), Ok(6));
    assert!(chip.counts.dropped >= 1);
    assert_eq!(chip.counts.bad, 0);
}

#[test]
fn a_firmware_halt_in_its_mailbox_is_an_error() {
    let mut bench = bench(Faults { halt: true, ..Faults::default() });
    let mut chip = bench.up().unwrap();
    assert_eq!(chip.get_variable("ver", &mut [0u8; 16]), Err(Error::Halted(0x10)));
}

#[test]
fn the_f2_address_and_the_window_bytes() {
    assert_eq!(chip::F2_ADDRESS, 0x8000);
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().unwrap();
    chip.read32(0x1810_3408).unwrap();
    assert_eq!(bench.dongle.borrow().window, [0x00, 0x10, 0x18]);
    chip.read32(0x0000_8004).unwrap();
    assert_eq!(bench.dongle.borrow().window, [0x80, 0x00, 0x00]);
}

// ----- Phase 2a: the CLM, the events, the scan.

/// A made-up CLM blob of `n` bytes.
fn clm_blob(n: usize) -> Vec<u8> { (0..n).map(|i| (i * 7 + 3) as u8).collect() }

#[test]
fn the_clm_blob_goes_in_chunks_and_its_status_says_it_was_taken() {
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().unwrap();
    let blob = clm_blob(4733);
    bench.dongle.borrow_mut().clm_expected = blob.clone();
    assert_eq!(chip.load_clm(&blob), Ok(chip::Clm { chunks: 4, status: 0 }));
    {
        let d = bench.dongle.borrow();
        assert_eq!(d.clm, blob);
        assert_eq!(d.clm_flags, [0x1002, 0x1000, 0x1000, 0x1004], "the first chunk BEGIN, the last END, handler version 1");
        assert_eq!(d.clm_lengths, [1400, 1400, 1400, 533]);
        // A chunk's frame: 12 + 16 + "clmload\0" + 12 + 1400 = 1448 bytes, sent as three whole blocks.
        assert_eq!(d.frame_bytes.iter().filter(|&&n| n == 1536).count(), 3, "{:?}", d.frame_bytes);
        assert!(d.frame_bytes.iter().all(|&n| n <= 512 || n % 512 == 0));
    }
    // One chunk, both flags; one byte over a chunk, two.
    for (bytes, flags, lengths) in [(1400, vec![0x1006], vec![1400]), (1401, vec![0x1002, 0x1004], vec![1400, 1])] {
        let blob = clm_blob(bytes);
        { let mut d = bench.dongle.borrow_mut(); d.clm_expected = blob.clone(); d.clm_flags.clear(); d.clm_lengths.clear(); }
        assert_eq!(chip.load_clm(&blob), Ok(chip::Clm { chunks: flags.len(), status: 0 }));
        let d = bench.dongle.borrow();
        assert_eq!((d.clm_flags.clone(), d.clm_lengths.clone()), (flags, lengths));
    }
    assert_eq!(chip.load_clm(&[]), Err((0, Error::Empty)));
}

#[test]
fn a_clm_the_firmware_refuses_or_does_not_take_says_so() {
    let mut bench = bench(Faults { clm_refuse: Some(1), ..Faults::default() });
    let mut chip = bench.up().unwrap();
    let blob = clm_blob(4733);
    bench.dongle.borrow_mut().clm_expected = blob.clone();
    assert_eq!(chip.load_clm(&blob), Err((1, Error::Status(-2))), "the second chunk refused");
    assert_eq!(bench.dongle.borrow().clm_requests, 2, "no chunk after the refused one");
    // A blob the firmware does not take: its status not 0.
    bench.dongle.borrow_mut().faults.clm_refuse = None;
    assert_eq!(chip.load_clm(&clm_blob(100)), Ok(chip::Clm { chunks: 1, status: 1 }));
}

#[test]
fn the_event_mask_asks_for_what_a_scan_and_a_join_need() {
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().unwrap();
    let mask = chip.set_events(&event::WANTED).unwrap();
    assert_eq!(mask.before, DEFAULT_MASK);
    assert_eq!(mask.after, mask.asked);
    assert_eq!(bench.dongle.borrow().mask, mask.asked);
    // ESCAN_RESULT is bit 5 of byte 8, LINK bit 0 of byte 2, IF bit 6 of byte 6, SET_SSID bit 0 of byte 0.
    assert_eq!((mask.asked[8], mask.asked[2] & 1, mask.asked[6] & 0x40, mask.asked[0] & 1), (0x20, 1, 0x40, 1));
    let mut wanted = event::WANTED.to_vec();
    wanted.sort();
    assert_eq!(event::kinds(&mask.asked).collect::<Vec<_>>(), wanted);
    assert_eq!(event::mask(&[127, 128, 300]), { let mut m = [0u8; 16]; m[15] = 0x80; m }, "past 127, no bit");
}

#[test]
fn events_are_read_and_kept_for_the_log() {
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().unwrap();
    let mut other = event_payload(event::LINK, 0, 0, [0; 6], &[], 0);
    other[4 + 19] = 0x01;
    let mut long = event_payload(event::LINK, 0, 0, [0; 6], &[0; 4], 0);
    long.truncate(long.len() - 1);
    {
        let mut d = bench.dongle.borrow_mut();
        // LINK with two words of signals after its BDC header; DEAUTH_IND on the data channel; a data frame; an event
        // of another OUI; one whose data's length is past its frame; a frame without a payload (the window alone).
        d.send(sdpcm::CHANNEL_EVENT, &event_payload(event::LINK, 0, 0, [2, 4, 6, 8, 10, 12], &[1, 2, 3], 2), 9);
        d.send(sdpcm::CHANNEL_DATA, &event_payload(event::DEAUTH_IND, 0, 3, [1; 6], &[], 0), 9);
        let mut data = vec![0x20, 0, 0, 0];
        data.extend_from_slice(&[0xFF; 12]); data.extend_from_slice(&0x0800u16.to_be_bytes()); data.extend_from_slice(&[0x45; 20]);
        d.send(sdpcm::CHANNEL_DATA, &data, 9);
        d.send(sdpcm::CHANNEL_EVENT, &other, 9);
        d.send(sdpcm::CHANNEL_EVENT, &long, 9);
        d.send(sdpcm::CHANNEL_EVENT, &[], 9);
    }
    while chip.poll().unwrap() {}
    let link = chip.events.pop().expect("LINK");
    assert_eq!((link.kind, link.status, link.reason, link.flags, link.version, link.address, link.length), (event::LINK, 0, 0, 1, 2, [2, 4, 6, 8, 10, 12], 3));
    assert_eq!(link.data, 4 + 8 + 72, "its data after the signals and the 72 bytes of headers");
    let deauth = chip.events.pop().expect("DEAUTH_IND, from the data channel");
    assert_eq!((deauth.kind, deauth.reason, deauth.address), (event::DEAUTH_IND, 3, [1; 6]));
    assert_eq!(chip.events.pop(), None);
    let c = chip.counts;
    assert_eq!((c.events, c.data, c.empty, c.not_events), (4, 2, 1, 2), "{:?}", c);
    assert_eq!(event::parse(&long[..]), Err(event::Bad::Length(4)));
    assert_eq!(event::parse(&[0x10, 0, 0, 0]), Err(event::Bad::Bdc(0x10)));
    assert_eq!(chip.not_event.map(|(first, n)| (first[..4].to_vec(), n)), Some((other[..4].to_vec(), other.len())), "the first kept for the log");
    // Past the queue's room, events are counted, not kept.
    { let mut d = bench.dongle.borrow_mut(); for _ in 0..chip::EVENTS + 4 { d.send(sdpcm::CHANNEL_EVENT, &event_payload(event::ROAM, 0, 0, [0; 6], &[], 0), 9); } }
    while chip.poll().unwrap() {}
    assert_eq!(chip.events.lost, 4);
    assert_eq!(std::iter::from_fn(|| chip.events.pop()).count(), chip::EVENTS);
}

// The networks the model's firmware finds; one seen twice, stronger the second time.
fn networks() -> Vec<Net> {
    let net = |n: u8, ssid: &[u8], chanspec: u16, ctl_ch: u8, rssi: i16, capability: u16, elements: Vec<u8>| Net { bssid: [0x02, 0, 0, 0, 0, n], ssid: ssid.to_vec(), chanspec, ctl_ch, rssi, capability, elements };
    let mut mixed = wpa(&[2], &[2]);
    mixed.extend(rsn(&[4], &[2, 8]));
    vec![
        net(1, b"open", 0x1001, 0, -70, 0x0001, vec![]),
        net(2, b"wep", 0x1006, 6, -60, 0x0011, vec![]),
        net(3, b"psk", 0x100B, 11, -55, 0x0011, rsn(&[4], &[2])),
        net(4, b"sae", 0x1803, 0, -80, 0x0011, rsn(&[4], &[8])),
        net(5, b"mixed", 0x100B, 13, -65, 0x0011, mixed),
        net(6, b"", 0x1004, 4, -75, 0x0011, rsn(&[4], &[1])),
        net(3, b"psk", 0x100B, 11, -40, 0x0011, rsn(&[4], &[2])),
    ]
}

// A chip up with the events asked for, its chanspecs' encoding read and its radio up.
fn ready(bench: &mut Bench) -> TestChip {
    let mut chip = bench.up().unwrap();
    chip.set_events(&event::WANTED).unwrap();
    assert_eq!(chip.chanspec_encoding(), Ok(scan::IO_D11AC));
    chip.radio_up().unwrap();
    chip
}

#[test]
fn a_scan_collects_each_network_once_strongest_first() {
    let mut bench = bench(Faults::default());
    let mut chip = ready(&mut bench);
    {
        let mut d = bench.dongle.borrow_mut();
        d.networks = networks();
        let mut wrong = bss_info(&d.networks[0]);
        wrong[4] ^= 1; // its length not the buffer's
        d.extra_results = vec![escan_data(77, Some(&bss_info(&d.networks[0]))), escan_data(1, Some(&wrong))];
    }
    let end = chip.scan(false, chip::SCAN_NS).unwrap();
    assert_eq!((end.status, end.stopped), (Some(event::SUCCESS), None));
    assert_eq!(bench.dongle.borrow().scans, [(1, scan::ACTIVE)]);
    let s = chip.scan;
    assert!(!s.running);
    assert_eq!((s.results, s.table.repeats, s.other, s.bad, s.table.beyond), (7, 1, 1, 1, 0));
    assert_eq!(s.last_bad, Some(scan::Bad::Length(bss_info(&networks()[0]).len() as u32 ^ 1)));
    let seen: Vec<(u8, &[u8], u8, u16, i16, String)> = s.table.all().iter().map(|b| (b.bssid[5], b.ssid(), b.channel, b.width, b.rssi, b.security.to_string())).collect();
    assert_eq!(seen, vec![
        (3, &b"psk"[..], 11, 20, -40, "WPA2 PSK CCMP".to_string()),
        (2, &b"wep"[..], 6, 20, -60, "WEP".to_string()),
        (5, &b"mixed"[..], 13, 20, -65, "WPA/WPA2 PSK+SAE TKIP+CCMP".to_string()),
        (1, &b"open"[..], 1, 20, -70, "OPEN".to_string()),
        (6, &b""[..], 4, 20, -75, "WPA2 802.1X CCMP".to_string()),
        (4, &b"sae"[..], 1, 40, -80, "WPA3 SAE CCMP".to_string()),
    ], "the 40 MHz one's control channel from its chanspec; bss_info's own where it gives one");
    assert!(s.table.all()[4].hidden() && s.table.all().iter().all(|b| b.band == 2 && b.noise == -92));
    // A second scan: another sync id, a table of its own.
    bench.dongle.borrow_mut().extra_results.clear();
    chip.scan(true, chip::SCAN_NS).unwrap();
    assert_eq!(bench.dongle.borrow().scans[1], (2, scan::PASSIVE));
    assert_eq!((chip.scan.results, chip.scan.table.all().len()), (7, 6));
}

#[test]
fn a_scan_of_more_results_than_one_read_takes_all_of_them() {
    let mut bench = bench(Faults::default());
    let mut chip = ready(&mut bench);
    bench.dongle.borrow_mut().networks = (0..scan::TABLE as u8 + 2).map(|n| Net { bssid: [0x02, 1, 0, 0, 0, n], ssid: vec![b'n', n], chanspec: 0x1001, ctl_ch: 1, rssi: -30 - n as i16, capability: 1, elements: vec![] }).collect();
    let end = chip.scan(false, chip::SCAN_NS).unwrap();
    assert_eq!((end.status, end.stopped), (Some(event::SUCCESS), None), "the frames past one read's FRAMES_MAX read on the next poll");
    assert!(end.ns < chip::SCAN_NS);
    assert_eq!((chip.scan.results, chip.scan.table.all().len(), chip.scan.table.beyond), (scan::TABLE as u32 + 2, scan::TABLE, 2));
    assert!(chip.scan.table.all().windows(2).all(|w| w[0].rssi >= w[1].rssi));
}

#[test]
fn a_scan_that_does_not_end_in_time_is_stopped() {
    let mut bench = bench(Faults { scan_never_ends: true, ..Faults::default() });
    let mut chip = ready(&mut bench);
    bench.dongle.borrow_mut().networks = networks()[..2].to_vec();
    let start = chip.host.clock.now;
    let end = chip.scan(false, chip::SCAN_NS).unwrap();
    assert!(chip.host.clock.now - start >= chip::SCAN_NS && end.ns >= chip::SCAN_NS);
    assert_eq!((end.status, end.stopped), (Some(event::ABORT), Some(Ok(()))));
    let d = bench.dongle.borrow();
    assert_eq!(d.stops, 1);
    assert_eq!(d.stop_bytes, scan::abort());
    assert_eq!(chip.scan.table.all().len(), 2, "the results before it kept");
}

#[test]
fn a_scan_needs_the_radio_up_and_its_events_asked_for() {
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().unwrap();
    chip.set_events(&event::WANTED).unwrap();
    assert_eq!(chip.scan(false, chip::SCAN_NS).err(), Some(Error::Status(-4)), "NOTUP");
    assert!(!chip.scan.running);
    // Without ESCAN_RESULT in the mask the firmware sends no result: the scan ends at its deadline, stopped.
    let mut unmasked = bench_on(Faults::default(), model::Faults::default(), 0);
    let mut chip = unmasked.up().unwrap();
    chip.radio_up().unwrap();
    unmasked.dongle.borrow_mut().networks = networks();
    let end = chip.scan(false, 1_000_000_000).unwrap();
    assert_eq!((end.status, end.stopped, chip.scan.results), (None, Some(Ok(())), 0));
}

#[test]
fn the_valid_channels_are_read() {
    let mut bench = bench(Faults::default());
    let mut chip = bench.up().unwrap();
    let mut channels = [0u8; chip::CHANNELS];
    assert_eq!(chip.valid_channels(&mut channels), Ok(CHANNELS.len()));
    assert_eq!(channels[..CHANNELS.len()], CHANNELS);
}

#[test]
fn the_escan_parameters_and_the_stop_as_laid_out() {
    let p = scan::params(0x1234, false);
    let mut expected = vec![1, 0, 0, 0, 1, 0, 0x34, 0x12];
    expected.extend([0u8; 36]); // no SSID
    expected.extend([0xFF; 6]);
    expected.extend([2, 0]);
    for _ in 0..4 { expected.extend([0xFF; 4]); }
    expected.extend([0; 4]);
    assert_eq!(p.to_vec(), expected);
    assert_eq!(scan::params(1, true)[51], 1, "passive");
    let a = scan::abort();
    let mut expected = vec![0u8; 36];
    expected.extend([0xFF; 6]);
    expected.extend([2, 0, 1, 0, 0, 0]);
    for _ in 0..3 { expected.extend([0xFF; 4]); }
    expected.extend([1, 0, 0, 0, 0xFF, 0xFF, 0, 0]);
    assert_eq!(a.to_vec(), expected);
}

#[test]
fn a_networks_security_from_its_elements() {
    let sec = |capability: u16, elements: Vec<u8>| scan::security(capability, &elements).to_string();
    assert_eq!(sec(0x0001, vec![]), "OPEN");
    assert_eq!(sec(0x0011, vec![]), "WEP");
    assert_eq!(sec(0x0011, rsn(&[4], &[2])), "WPA2 PSK CCMP");
    assert_eq!(sec(0x0011, rsn(&[4], &[2, 4])), "WPA2 PSK+FT CCMP");
    assert_eq!(sec(0x0011, rsn(&[4], &[2, 8])), "WPA2/WPA3 PSK+SAE CCMP");
    assert_eq!(sec(0x0011, rsn(&[4], &[8])), "WPA3 SAE CCMP");
    assert_eq!(sec(0x0011, rsn(&[4], &[18])), "OWE OWE CCMP");
    assert_eq!(sec(0x0011, rsn(&[2, 4], &[1])), "WPA2 802.1X TKIP+CCMP");
    assert_eq!(sec(0x0011, wpa(&[2], &[2])), "WPA PSK TKIP");
    assert_eq!(sec(0x0011, rsn(&[8], &[0x99])), "WPA2 OTHER AKM GCMP");
    // A list its count says is longer than the element is cut; an element past the rest, too.
    let mut cut = rsn(&[4], &[2]);
    cut[2 + 12] = 3; // its AKM count
    assert_eq!(sec(0x0011, cut), "WPA2 CCMP (AN ELEMENT CUT SHORT)");
    let mut past = rsn(&[4], &[2]);
    past[1] += 4;
    assert_eq!(sec(0x0011, past), "WEP (AN ELEMENT CUT SHORT)");
    // A vendor element that is not WPA's.
    assert_eq!(sec(0x0001, element(221, &[0x00, 0x50, 0xF2, 4, 1, 2])), "OPEN");
}

#[test]
fn a_chanspec_gives_the_control_channel() {
    // D11AC: 2.4 GHz 20 MHz; 40 MHz with the control channel below and above; 5 GHz 80 MHz, the lowest.
    assert_eq!(scan::channel(0x1006, scan::IO_D11AC), (6, 20, 2));
    assert_eq!(scan::channel(0x1803, scan::IO_D11AC), (1, 40, 2));
    assert_eq!(scan::channel(0x1909, scan::IO_D11AC), (11, 40, 2));
    assert_eq!(scan::channel(0xE02A, scan::IO_D11AC), (36, 80, 5));
    assert_eq!(scan::channel(0xE32A, scan::IO_D11AC), (48, 80, 5));
    // D11N: 2.4 GHz 20 MHz; 40 MHz below; 5 GHz 40 MHz above.
    assert_eq!(scan::channel(0x2B06, scan::IO_D11N), (6, 20, 2));
    assert_eq!(scan::channel(0x2D03, scan::IO_D11N), (1, 40, 2));
    assert_eq!(scan::channel(0x1E26, scan::IO_D11N), (40, 40, 5));
}

#[test]
fn escan_results_that_are_none_are_refused() {
    let info = bss_info(&networks()[2]);
    let good = escan_data(5, Some(&info));
    assert!(matches!(scan::result(&good, 2), Ok((5, Some(b))) if b.ssid() == b"psk" && b.channel == 11));
    assert_eq!(scan::result(&escan_data(5, None), 2), Ok((5, None)));
    assert_eq!(scan::result(&good[..11], 2), Err(scan::Bad::Short(11)));
    let mut buffer = good.clone(); buffer[0..4].copy_from_slice(&(good.len() as u32 + 1).to_le_bytes());
    assert_eq!(scan::result(&buffer, 2), Err(scan::Bad::Buffer(good.len() as u32 + 1)));
    let mut count = good.clone(); count[10] = 2;
    assert_eq!(scan::result(&count, 2), Err(scan::Bad::Count(2)));
    let mut version = good.clone(); version[12] = 108;
    assert_eq!(scan::result(&version, 2), Err(scan::Bad::Version(108)));
    let mut elements = good.clone(); elements[12 + 120] += 1;
    assert!(matches!(scan::result(&elements, 2), Err(scan::Bad::Elements(128, _))));
    let mut offset = good.clone(); offset[12 + 116] = 100;
    assert!(matches!(scan::result(&offset, 2), Err(scan::Bad::Elements(100, _))));
}

#[test]
fn an_ssid_and_an_address_as_text() {
    assert_eq!(scan::Ssid(b"a \"b\" \\c\x01\xff").to_string(), "\"a \\\"b\\\" \\\\c\\x01\\xff\"");
    assert_eq!(scan::Mac([0xb0, 0xf1, 0xec, 0x60, 0x6e, 0xa0]).to_string(), "b0:f1:ec:60:6e:a0");
    assert_eq!(sdpcm::padded(1448, 512), 1536);
    assert_eq!((sdpcm::padded(1024, 512), sdpcm::padded(510, 512), sdpcm::padded(513, 512)), (1024, 512, 1024));
}

// ----- Phase 2b, the chip: the join's values, a key not kept, the elements a network sends.

/// The access point the model's firmware joins where the station names none.
const AP: [u8; 6] = [0x02, 0xAA, 0, 0, 0, 0x09];
/// A made-up PMK: no network's.
const PMK: [u8; 32] = [0x5A; 32];

/// `country`'s 12 bytes for `code`: abbreviation, revision 0, code.
fn country_value(code: &[u8; 2]) -> [u8; 12] { let mut v = [0u8; 12]; v[..2].copy_from_slice(code); v[8..10].copy_from_slice(code); v }

#[test]
fn the_joins_values_as_laid_out() {
    let p = join::join_params(b"net", [1, 2, 3, 4, 5, 6], 0x1006, false);
    let mut expected = vec![3, 0, 0, 0, b'n', b'e', b't'];
    expected.extend([0u8; 29]);
    expected.extend([0xFF, 0, 0, 0]); // the firmware's scan type
    expected.extend(16u32.to_le_bytes()); // probes
    expected.extend(320u32.to_le_bytes());
    expected.extend(400u32.to_le_bytes());
    expected.extend((-1i32).to_le_bytes()); // home time
    expected.extend([1, 2, 3, 4, 5, 6, 0, 0, 1, 0, 0, 0, 0x06, 0x10]);
    assert_eq!(p.to_vec(), expected);
    assert_eq!(join::join_params(b"net", [0; 6], 1, true)[36], 1, "passive");
    let s = join::ssid_params(b"net", [1, 2, 3, 4, 5, 6], 0x2B01);
    assert_eq!(s.len(), 52);
    assert_eq!(&s[36..], &[1, 2, 3, 4, 5, 6, 0, 0, 1, 0, 0, 0, 0x01, 0x2B, 0, 0]);
    let pmk: [u8; 32] = core::array::from_fn(|k| k as u8 * 8);
    let hex = join::pmk_hex(&pmk);
    assert_eq!((&hex[..4], &hex[4..10], &hex[66..68]), (&[64, 0, 1, 0][..], &b"000810"[..], &b"f8"[..]));
    let raw = join::pmk_raw(&pmk);
    assert_eq!((&raw[..4], &raw[4..36], &raw[36..]), (&[32, 0, 0, 0][..], &pmk[..], &[0u8; 32][..]));
    assert_eq!(join::disassoc(3, [1, 2, 3, 4, 5, 6]), [3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 0, 0]);
    assert_eq!(join::country(*b"DE"), country_value(b"DE"));
    assert_eq!((join::chanspec(6, scan::IO_D11AC), join::chanspec(6, scan::IO_D11N)), (0x1006, 0x2B06));
    assert_eq!(scan::channel(join::chanspec(13, scan::IO_D11N), scan::IO_D11N), (13, 20, 2));
    let mut key = [7u8; 8];
    join::wipe(&mut key);
    assert_eq!(key, [0; 8]);
    // An escan of given chanspecs: their count, then each.
    let mut value = [0u8; scan::PARAMS + 2 * scan::CHANNELS_MAX];
    let n = scan::params_on(9, false, &[0x1001, 0x100B], &mut value);
    assert_eq!((n, &value[68..76]), (76, &[2, 0, 0, 0, 0x01, 0x10, 0x0B, 0x10][..]));
    assert_eq!(value[..68], scan::params(9, false)[..68]);
}

#[test]
fn an_element_is_kept_whole_up_to_its_257_bytes() {
    let mut long = vec![48u8, 255];
    long.extend((0..255).map(|k| k as u8));
    let mut elements = element(0, b"x");
    elements.extend(long.iter().copied());
    elements.extend(wpa(&[2], &[2]));
    elements.extend(rsn(&[4], &[2]));
    let (rsn_kept, wpa_kept) = scan::rsn_and_wpa(&elements);
    assert_eq!((rsn_kept.as_slice(), rsn_kept.whole, rsn_kept.cut()), (&long[..], 257, false), "the first RSN element whole, its ID and length too");
    assert_eq!(wpa_kept.as_slice(), &wpa(&[2], &[2])[..]);
    let (none, _) = scan::rsn_and_wpa(&[48, 10, 1]);
    assert_eq!((none.whole, none.as_slice().len()), (0, 0), "an element past the rest is none");
}

#[test]
fn a_key_sent_is_not_kept_and_a_frame_of_no_ethernet_size_is_not_sent() {
    let mut bench = bench(Faults::default());
    let mut chip = ready(&mut bench);
    chip.command(sdpcm::SET_WSEC_PMK, &join::pmk_hex(&PMK)).unwrap();
    assert_eq!(bench.dongle.borrow().pmk.as_deref(), Some(&join::pmk_hex(&PMK)[..]));
    assert!(chip.tx_buffer().iter().all(|&b| b == 0), "the transmit buffer wiped after its write");
    assert_eq!(chip.send_frame(&[0; 13]), Err(Error::FrameSize(13)));
    assert_eq!(chip.send_frame(&[0; chip::FRAME_MAX + 1]), Err(Error::FrameSize(chip::FRAME_MAX + 1)));
    assert!(bench.dongle.borrow().host_data.is_empty());
}

// ----- Phase 2b: the radio idl/wlanfm.wit is served from (radio.rs).

type TestRadio = radio::Radio<model::Model, model::TestClock>;

// A radio started over a chip up, its events asked for and its radio up.
fn started(bench: &mut Bench) -> (TestRadio, radio::Start) {
    let chip = ready(bench);
    radio::Radio::start(chip, MAC)
}

// Polls until `done`, a sleep of the clock (10 ms) between polls as the service's receive timeout makes, 30 s at most.
fn poll_until(radio: &mut TestRadio, mut done: impl FnMut(&mut TestRadio) -> bool) -> bool {
    for _ in 0..3000 { radio.poll().unwrap(); if done(radio) { return true; } radio.chip.host.clock.sleep(); }
    false
}

fn events(radio: &mut TestRadio) -> Vec<radio::Happening> { std::iter::from_fn(|| radio.event().ok()).collect() }

fn up(bssid: [u8; 6], channel: u8) -> radio::Happening { radio::Happening { happened: radio::Happened::LinkUp, bssid, channel, cause: radio::Cause::None, reason: 0 } }
fn down(bssid: [u8; 6], channel: u8, cause: radio::Cause, reason: u16) -> radio::Happening { radio::Happening { happened: radio::Happened::LinkDown, bssid, channel, cause, reason } }
// The station's own leave: cause left, 802.11's reason 3 sent.
fn left(bssid: [u8; 6], channel: u8) -> radio::Happening { down(bssid, channel, radio::Cause::Left, 3) }
const SCAN_DONE: radio::Happening = radio::Happening { happened: radio::Happened::ScanDone, bssid: [0; 6], channel: 0, cause: radio::Cause::None, reason: 0 };

// A radio joined to the open network at AP on channel 6.
fn joined_open(bench: &mut Bench) -> TestRadio {
    let (mut radio, _) = started(bench);
    radio.join(b"open", AP, 6, radio::Security::Open, &[]).unwrap();
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [up(AP, 6)]);
    radio
}

#[test]
fn the_radio_starts_with_its_supplicant_infrastructure_mode_and_roaming_off() {
    let mut bench = bench(Faults::default());
    let (radio, start) = started(&mut bench);
    assert_eq!((start.supplicant, start.infra, start.roam_off, start.channels), (Ok(0), Ok(1), Ok(1), Ok(11)));
    assert_eq!((start.glom, bench.dongle.borrow().vars.get("bus:txglom").copied()), (Ok(0), Some(0)), "the firmware's glomming to the host off (100004-MOB-0022)");
    assert_eq!(start.country, Some(country_value(b"US")));
    assert!(radio.supplicant);
    let d = bench.dongle.borrow();
    assert_eq!((d.infra, d.vars.get("roam_off").copied()), (1, Some(1)), "a station of an infrastructure network; the firmware's own roaming off");
    assert!(d.countries.is_empty(), "no country set at start");
    let info = radio.info();
    assert_eq!((info.mac, info.bands, info.channel), (MAC, radio::BAND_2GHZ, 0));
    assert_eq!(info.channels.as_slice(), CHANNELS, "the firmware's channels, no limits yet");
    assert_eq!(info.supported.as_slice(), (1..=13).collect::<Vec<u8>>(), "the chip's own");
    // A firmware without its supplicant: a WPA2-PSK join is unsupported, an open one goes.
    let mut bench = bench_on(Faults { no_supplicant: true, ..Faults::default() }, model::Faults::default(), 0);
    let (mut radio, start) = started(&mut bench);
    assert_eq!((start.supplicant, radio.supplicant), (Err(Error::Status(-23)), false));
    assert_eq!(radio.join(b"psk", AP, 6, radio::Security::Wpa2Psk, &PMK), Err(radio::Refusal::Unsupported));
    assert!(bench.dongle.borrow().joins.is_empty());
    assert_eq!(radio.join(b"open", AP, 6, radio::Security::Open, &[]), Ok(()));
    assert_eq!(bench.dongle.borrow().joins[0].sup_wpa, 0);
}

#[test]
fn a_scan_of_given_channels_ends_in_scan_done_and_its_results_are_read_in_pages() {
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    bench.dongle.borrow_mut().networks = networks();
    assert_eq!(radio.scan(&[1, 6]), Ok(()));
    assert_eq!(radio.scan(&[]), Err(radio::Refusal::Busy), "one scan at a time");
    assert_eq!(radio.results(0).err(), Some(radio::Refusal::Busy), "no results while it runs");
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    assert_eq!(events(&mut radio), [SCAN_DONE]);
    {
        let d = bench.dongle.borrow();
        assert_eq!(d.scan_chanspecs.last().unwrap(), &[0x1001, 0x1006], "20 MHz chanspecs of the channels asked, D11AC");
        assert_eq!(d.scans.last().unwrap().1, scan::ACTIVE);
    }
    let seen: Vec<(u8, u8, bool)> = radio.results(0).unwrap().iter().map(|b| (b.bssid[5], b.channel, b.privacy())).collect();
    assert_eq!(seen, [(2, 6, true), (1, 1, false), (4, 1, true)], "only channels 1 and 6, strongest first; Privacy set but on the open one");
    // The elements as sent, the signal as minus dBm.
    let sae = radio.results(0).unwrap()[2];
    assert_eq!(sae.rsn.as_slice(), &rsn(&[4], &[8])[..]);
    assert!(sae.wpa.as_slice().is_empty() && !sae.rsn.cut());
    assert_eq!((radio::signal(sae.rssi), radio::signal(0), radio::signal(-300), radio::signal(5)), (80, 0, 255, 0));
    // Every channel: 21 networks, in pages of 16.
    bench.dongle.borrow_mut().networks = (0..21u8).map(|n| Net { bssid: [0x02, 1, 0, 0, 0, n], ssid: vec![b'n', n], chanspec: 0x1001, ctl_ch: 1, rssi: -30 - n as i16, capability: 1, elements: vec![] }).collect();
    radio.scan(&[]).unwrap();
    assert_eq!(bench.dongle.borrow().scan_chanspecs.last().unwrap(), &CHANNELS.iter().map(|&c| 0x1000 | c as u16).collect::<Vec<u16>>(), "every channel the radio may use");
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    assert_eq!((radio.results(0).unwrap().len(), radio.results(16).unwrap().len(), radio.results(21).unwrap().len(), radio.results(500).unwrap().len()), (16, 5, 0, 0));
    assert_eq!(radio.results(16).unwrap()[0].bssid[5], 16);
    // Channels the radio may not use now, or one twice.
    assert_eq!(radio.scan(&[12]), Err(radio::Refusal::Invalid));
    assert_eq!(radio.scan(&[3, 3]), Err(radio::Refusal::Invalid));
    assert_eq!(bench.dongle.borrow().scans.len(), 2, "nothing started for them");
}

#[test]
fn a_scan_that_never_ends_is_stopped_and_still_says_scan_done() {
    let mut bench = bench(Faults { scan_never_ends: true, ..Faults::default() });
    let (mut radio, _) = started(&mut bench);
    radio.scan(&[]).unwrap();
    assert!(poll_until(&mut radio, |r| r.waiting().0), "scan-done within its deadline and the stop's");
    assert_eq!(events(&mut radio), [SCAN_DONE]);
    assert_eq!(bench.dongle.borrow().stops, 1);
    assert!(radio.chip.host.clock.now >= chip::SCAN_NS);
    // Its stop's event lost too: scan-done ABORT_NS after the stop.
    bench.dongle.borrow_mut().mask[8] &= !0x20;
    radio.scan(&[]).unwrap();
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    assert_eq!(events(&mut radio), [SCAN_DONE]);
    assert_eq!(bench.dongle.borrow().stops, 2);
}

#[test]
fn an_open_join_is_told_to_the_firmware_and_its_link_comes_up() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let asked = bench.dongle.borrow().joins[0].clone();
    assert_eq!((asked.by_ssid, asked.auth, asked.wsec, asked.wpa_auth, asked.sup_wpa, asked.infra, asked.pmk), (false, 0, 0, 0, 0, 1, None));
    assert_eq!(asked.value, join::join_params(b"open", AP, 0x1006, false).to_vec());
    assert_eq!(radio.link, radio::Link::Up { bssid: AP, channel: 6 });
    assert_eq!(radio.info().channel, 6);
    // Joined while up: the old link left first, its link-down before the new link-up.
    radio.join(b"open", [0; 6], 1, radio::Security::Open, &[]).unwrap();
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [left(AP, 6), up(AP, 1)], "no BSSID: any of the SSID, the firmware's in its event");
    let d = bench.dongle.borrow();
    assert_eq!(d.disassocs.len(), 1);
    assert_eq!(d.joins[1].value[56..62], [0xFF; 6], "the broadcast BSSID to the firmware");
}

#[test]
fn a_wpa2_join_gives_the_pmk_to_the_firmwares_supplicant_and_waits_for_its_keys() {
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    // The keys come last: the link waits for them.
    bench.dongle.borrow_mut().plan = Plan::Silent;
    radio.join(b"psk", AP, 11, radio::Security::Wpa2Psk, &PMK).unwrap();
    let asked = bench.dongle.borrow().joins[0].clone();
    assert_eq!((asked.auth, asked.wsec, asked.wpa_auth, asked.sup_wpa, asked.infra), (0, join::WSEC_AES, join::WPA2_AUTH_PSK, 1, 1));
    let pmk = asked.pmk.expect("the PMK before the join");
    assert_eq!((u16::from_le_bytes([pmk[0], pmk[1]]), u16::from_le_bytes([pmk[2], pmk[3]])), (64, join::PASSPHRASE), "64 hex digits, flagged as a passphrase");
    assert_eq!(&pmk[4..68], "5a".repeat(32).as_bytes());
    // Up once the firmware said all three, whatever their order: associated (SET_SSID), keyed (PSK_SUP), the link (LINK).
    {
        let mut d = bench.dongle.borrow_mut();
        d.link_event(event::SET_SSID, 0, 0, 0, AP, 40);
        d.link_event(event::PSK_SUP, radio::SUP_KEYED, 0, 0, AP, 40);
    }
    radio.poll().unwrap();
    assert!(events(&mut radio).is_empty() && matches!(radio.link, radio::Link::Joining(j) if j.associated && j.keyed && !j.linked), "no LINK yet: not up");
    bench.dongle.borrow_mut().link_event(event::LINK, 0, 0, 1, AP, 40);
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [up(AP, 11)]);
    let mut bench3 = bench_on(Faults::default(), model::Faults::default(), 0);
    let (mut radio3, _) = started(&mut bench3);
    bench3.dongle.borrow_mut().plan = Plan::Silent;
    radio3.join(b"psk", AP, 11, radio::Security::Wpa2Psk, &PMK).unwrap();
    { let mut d = bench3.dongle.borrow_mut(); d.link_event(event::LINK, 0, 0, 1, AP, 40); d.link_event(event::SET_SSID, 0, 0, 0, AP, 40); }
    radio3.poll().unwrap();
    assert!(events(&mut radio3).is_empty(), "associated with the link, no keys: not up");
    // The PMK not kept in the transmit buffer once sent.
    assert!(!radio.chip.tx_buffer().windows(8).any(|w| w == b"5a5a5a5a"));
    // An open join after it: the firmware's security and supplicant off again, auth open (the model's firmware set to
    // shared key before).
    bench.dongle.borrow_mut().vars.insert("auth".into(), 1);
    bench.dongle.borrow_mut().plan = Plan::Joins;
    radio.join(b"open", AP, 6, radio::Security::Open, &[]).unwrap();
    let asked = bench.dongle.borrow().joins[1].clone();
    assert_eq!((asked.auth, asked.wsec, asked.wpa_auth, asked.sup_wpa), (0, 0, 0, 0));
    // The model's plan in one go, too.
    let mut bench2 = bench_on(Faults::default(), model::Faults::default(), 0);
    let (mut radio, _) = started(&mut bench2);
    radio.join(b"psk", AP, 11, radio::Security::Wpa2Psk, &PMK).unwrap();
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [up(AP, 11)]);
}

#[test]
fn a_wpa2_join_with_a_tkip_group_asks_for_aes_and_tkip() {
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    radio.join(b"mixed", AP, 11, radio::Security::Wpa2PskTkipGroup, &PMK).unwrap();
    let asked = bench.dongle.borrow().joins[0].clone();
    assert_eq!((asked.auth, asked.wsec, asked.wpa_auth, asked.sup_wpa), (0, join::WSEC_AES | join::WSEC_TKIP, join::WPA2_AUTH_PSK, 1), "wsec 6, WPA2-PSK, the supplicant on");
    assert!(asked.pmk.is_some(), "the PMK before the join");
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [up(AP, 11)], "up once keyed, as WPA2-PSK");
    // Its PMK exactly 32 bytes, and not without the firmware's supplicant.
    let (mut radio, _) = started(&mut bench_on(Faults::default(), model::Faults::default(), 0));
    assert_eq!(radio.join(b"mixed", AP, 11, radio::Security::Wpa2PskTkipGroup, &PMK[..31]), Err(radio::Refusal::Invalid));
    let mut none = bench_on(Faults { no_supplicant: true, ..Faults::default() }, model::Faults::default(), 0);
    let (mut radio, _) = started(&mut none);
    assert_eq!(radio.join(b"mixed", AP, 11, radio::Security::Wpa2PskTkipGroup, &PMK), Err(radio::Refusal::Unsupported));
    assert!(none.dongle.borrow().joins.is_empty());
}

#[test]
fn a_join_that_fails_is_one_link_down_with_its_cause_and_reason() {
    use radio::Cause;
    for (plan, security, cause, reason) in [(Plan::NotFound, radio::Security::Open, Cause::NotFound, 0), (Plan::AuthRefused(17), radio::Security::Open, Cause::Refused, 17),
                                            (Plan::HandshakeFails(15), radio::Security::Wpa2Psk, Cause::Handshake, 15)] {
        let mut bench = bench(Faults::default());
        let (mut radio, _) = started(&mut bench);
        bench.dongle.borrow_mut().plan = plan;
        radio.join(b"net", AP, 6, security, &PMK).unwrap();
        radio.poll().unwrap();
        assert_eq!(events(&mut radio), [down(AP, 6, cause, reason)], "{:?}", plan);
        assert_eq!(radio.link, radio::Link::Idle);
        // What the firmware says after it is no second link-down.
        bench.dongle.borrow_mut().link_event(event::LINK, 0, 1, 0, AP, 30);
        radio.poll().unwrap();
        assert!(events(&mut radio).is_empty());
    }
    // Nothing from the firmware: left at JOIN_NS.
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    bench.dongle.borrow_mut().plan = Plan::Silent;
    let start = radio.chip.host.clock.now;
    radio.join(b"net", AP, 6, radio::Security::Open, &[]).unwrap();
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    assert_eq!(events(&mut radio), [down(AP, 6, Cause::Timeout, 0)]);
    assert!(radio.chip.host.clock.now - start >= radio::JOIN_NS);
    assert_eq!(bench.dongle.borrow().disassocs.len(), 1, "the join left");
    // An authentication with no answer (TIMEOUT), then SET_SSID's FAIL: no such BSS answered.
    let mut bench = bench_on(Faults::default(), model::Faults::default(), 0);
    let (mut radio, _) = started(&mut bench);
    bench.dongle.borrow_mut().plan = Plan::Silent;
    radio.join(b"net", AP, 6, radio::Security::Open, &[]).unwrap();
    { let mut d = bench.dongle.borrow_mut(); d.link_event(event::AUTH, 2, 0, 0, AP, 20); d.link_event(event::SET_SSID, 1, 0, 0, AP, 20); }
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [down(AP, 6, Cause::NotFound, 0)]);
    // An association refused (status 17), then the firmware's own deauthentication: refused, its status.
    radio.join(b"net", AP, 6, radio::Security::Open, &[]).unwrap();
    { let mut d = bench.dongle.borrow_mut(); d.link_event(event::ASSOC, 1, 17, 0, AP, 20); d.link_event(event::DEAUTH, 0, 1, 0, AP, 20); }
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [down(AP, 6, Cause::Refused, 17)]);
}

#[test]
fn a_join_refused_before_the_firmware() {
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    let r = |radio: &mut TestRadio, ssid: &[u8], bssid: [u8; 6], channel: u8, pmk: &[u8]| radio.join(ssid, bssid, channel, radio::Security::Wpa2Psk, pmk);
    assert_eq!(r(&mut radio, b"", AP, 6, &PMK), Err(radio::Refusal::Invalid), "no SSID");
    assert_eq!(r(&mut radio, &[b'x'; 33], AP, 6, &PMK), Err(radio::Refusal::Invalid), "33 bytes");
    assert_eq!(r(&mut radio, b"net", [0x01, 0, 0, 0, 0, 1], 6, &PMK), Err(radio::Refusal::Invalid), "a group address");
    assert_eq!(r(&mut radio, b"net", AP, 12, &PMK), Err(radio::Refusal::Invalid), "a channel the radio may not use now");
    assert_eq!(r(&mut radio, b"net", AP, 6, &PMK[..31]), Err(radio::Refusal::Invalid), "a PMK of 31 bytes");
    assert!(bench.dongle.borrow().joins.is_empty() && bench.dongle.borrow().pmk.is_none());
    radio.scan(&[]).unwrap();
    assert_eq!(r(&mut radio, b"net", AP, 6, &PMK), Err(radio::Refusal::Busy), "while a scan runs");
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    bench.dongle.borrow_mut().plan = Plan::Silent;
    assert_eq!(r(&mut radio, b"net", AP, 6, &PMK), Ok(()));
    assert_eq!(r(&mut radio, b"net", AP, 6, &PMK), Err(radio::Refusal::Busy), "while a join is under way");
    assert_eq!(radio.scan(&[]), Err(radio::Refusal::Busy), "no scan while a join is under way");
}

#[test]
fn a_firmware_without_join_is_joined_by_ssid() {
    let mut bench = bench(Faults { no_join_iovar: true, ..Faults::default() });
    let (mut radio, _) = started(&mut bench);
    radio.join(b"open", AP, 3, radio::Security::Open, &[]).unwrap();
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [up(AP, 3)]);
    let asked = bench.dongle.borrow().joins[0].clone();
    assert!(asked.by_ssid);
    assert_eq!(asked.value, join::ssid_params(b"open", AP, 0x1003).to_vec());
}

#[test]
fn a_link_lost_or_left_is_one_link_down() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    // The access point's deauthentication (reason 7), then the firmware's LINK down: one link-down, reason 7.
    {
        let mut d = bench.dongle.borrow_mut();
        d.link_event(event::DEAUTH_IND, 0, 7, 0, AP, 30);
        d.link_event(event::LINK, 0, 2, 0, AP, 30);
    }
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [down(AP, 6, radio::Cause::Deauthenticated, 7)]);
    assert_eq!(radio.info().channel, 0);
    // A LINK down alone ends a link too: beacons lost.
    let mut radio = joined_open(&mut bench_on(Faults::default(), model::Faults::default(), 0));
    radio.chip.events.push(event::Event { kind: event::LINK, reason: 1, ..event::Event::default() });
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [down(AP, 6, radio::Cause::Lost, 1)]);
    // The access point's disassociation (reason 8).
    let mut radio = joined_open(&mut bench_on(Faults::default(), model::Faults::default(), 0));
    radio.chip.events.push(event::Event { kind: event::DISASSOC_IND, reason: 8, ..event::Event::default() });
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [down(AP, 6, radio::Cause::Disassociated, 8)]);
    // Left by the station: WLC_DISASSOC with reason 3 and the BSSID; a link-down at once, the firmware's own end of the
    // link (DISASSOC, LINK down) taken without a second.
    let mut bench = bench_on(Faults::default(), model::Faults::default(), 0);
    let mut radio = joined_open(&mut bench);
    assert_eq!(radio.leave(), Ok(()));
    assert_eq!(events(&mut radio), [left(AP, 6)]);
    assert_eq!(bench.dongle.borrow().disassocs[0], join::disassoc(3, AP).to_vec());
    radio.poll().unwrap();
    assert!(events(&mut radio).is_empty());
    assert!(radio.said.pop().is_some(), "the firmware's events still said in the log");
    // Nothing joined: nothing done, no event.
    assert_eq!(radio.leave(), Ok(()));
    assert!(events(&mut radio).is_empty() && bench.dongle.borrow().disassocs.len() == 1);
}

#[test]
fn frames_go_out_behind_a_bdc_header_only_over_a_link() {
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    let frame: Vec<u8> = (0..1514u32).map(|k| k as u8).collect();
    assert_eq!(radio.send(&frame), Err(radio::Refusal::Invalid), "no link");
    radio.join(b"open", AP, 6, radio::Security::Open, &[]).unwrap();
    radio.poll().unwrap();
    assert_eq!(radio.send(&frame[..13]), Err(radio::Refusal::Invalid), "shorter than an Ethernet header");
    let mut long = frame.clone(); long.push(0);
    assert_eq!(radio.send(&long), Err(radio::Refusal::Invalid), "past 1514 bytes");
    assert_eq!(radio.send(&frame), Ok(()));
    assert_eq!(radio.send(&frame[..60]), Ok(()));
    {
        let d = bench.dongle.borrow();
        let mut expected = vec![0x20, 0, 0, 0];
        expected.extend_from_slice(&frame);
        assert_eq!(d.host_data, [expected, [&[0x20, 0, 0, 0][..], &frame[..60]].concat()], "the BDC header, version 2, priority 0, interface 0");
        assert_eq!(d.frame_bytes[d.frame_bytes.len() - 2..], [1536, 76], "12 + 4 + 1514 sent as three blocks; a short one to a word");
    }
    assert_eq!(radio.chip.counts.sent, 2);
    // Flow bits set by the firmware: busy, nothing sent.
    bench.dongle.borrow_mut().flow = 1;
    bench.dongle.borrow_mut().send(sdpcm::CHANNEL_EVENT, &[], 40);
    radio.poll().unwrap();
    assert_eq!(radio.send(&frame[..60]), Err(radio::Refusal::Busy));
    bench.dongle.borrow_mut().flow = 0;
    bench.dongle.borrow_mut().send(sdpcm::CHANNEL_EVENT, &[], 40);
    assert_eq!(radio.send(&frame[..60]), Ok(()), "the poll before it found the flow open again");
    // No window: busy once the firmware's last window is spent.
    bench.dongle.borrow_mut().data_no_window = true;
    let mut sent = 0;
    while radio.send(&frame[..60]).is_ok() { sent += 1; assert!(sent < 100); }
    assert_eq!(radio.send(&frame[..60]), Err(radio::Refusal::Busy));
    assert_eq!(bench.dongle.borrow().host_data.len(), 3 + sent);
}

#[test]
fn frames_received_wait_for_the_station_in_order() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let mut out = [0u8; chip::FRAME_MAX];
    assert_eq!(radio.receive(&mut out), Err(radio::Refusal::Empty));
    assert_eq!(radio.waiting(), (false, 0));
    let frame = |n: u8, length: usize| -> Vec<u8> { let mut f = vec![n; length]; if length >= 14 { f[12..14].copy_from_slice(&0x0800u16.to_be_bytes()); } f };
    {
        let mut d = bench.dongle.borrow_mut();
        d.data(&frame(1, 1514), 0, 40);
        d.data(&frame(2, 60), 0, 40);
        d.data(&frame(3, 60), 1, 40); // another interface's
        d.data(&frame(4, 10), 0, 40); // no Ethernet frame
        d.data(&frame(5, 1515), 0, 40); // past an Ethernet frame
    }
    radio.poll().unwrap();
    assert_eq!(radio.waiting(), (true, 2));
    assert_eq!(radio.receive(&mut out), Ok(1514));
    assert_eq!(&out[..1514], &frame(1, 1514)[..]);
    assert_eq!(radio.receive(&mut out), Ok(60));
    assert_eq!(out[0], 2);
    assert_eq!(radio.receive(&mut out), Err(radio::Refusal::Empty));
    assert_eq!((radio.chip.counts.received, radio.chip.counts.rx_odd), (2, 3));
    // More than the queue holds: the rest wait in the chip for the next poll, in order, none dropped (100004-MOB-0022).
    { let mut d = bench.dongle.borrow_mut(); for n in 0..chip::RX_FRAMES as u8 + 3 { d.data(&frame(10 + n, 60), 0, 40); } }
    radio.poll().unwrap();
    assert_eq!((radio.waiting().1 as usize, radio.chip.counts.rx_full, radio.chip.pending()), (chip::RX_FRAMES, 0, true));
    radio.poll().unwrap();
    assert_eq!(radio.waiting().1 as usize, chip::RX_FRAMES, "a poll with the queue full reads nothing");
    for n in 0..chip::RX_FRAMES as u8 { assert_eq!(radio.receive(&mut out), Ok(60)); assert_eq!(out[0], 10 + n); }
    radio.poll().unwrap();
    assert_eq!((radio.waiting().1, radio.chip.pending()), (3, false));
    for n in 0..3 { assert_eq!(radio.receive(&mut out), Ok(60)); assert_eq!(out[0], 10 + chip::RX_FRAMES as u8 + n); }
    assert_eq!(radio.chip.counts.rx_full, 0);
    // Once the link is down, its frames are dropped; frames with no link up are not kept.
    bench.dongle.borrow_mut().link_event(event::DEAUTH_IND, 0, 7, 0, AP, 40);
    radio.poll().unwrap();
    assert_eq!(radio.waiting(), (true, 0), "the link-down waits, no frame");
    bench.dongle.borrow_mut().data(&frame(9, 60), 0, 40);
    radio.poll().unwrap();
    assert_eq!((radio.waiting().1, radio.idle_frames), (0, 1));
}

#[test]
fn the_stations_country_goes_to_the_firmware_and_its_limits_are_kept() {
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    let limits: Vec<radio::Limit> = (1..=13).map(|c| radio::Limit { channel: c, eirp: 20, listen: c >= 12 }).collect();
    // 00 with 12 and 13 listen-only (wlan's, seen on the board): the firmware keeps its own US, so the station's 13 channels
    // are scanned on the 11 it takes, actively; 12 and 13 alone are none it takes (100004-NET-0103 asks its own channels).
    let info = radio.set_country(b"00", &limits).unwrap();
    assert_eq!(info.channels.as_slice(), CHANNELS);
    assert_eq!(radio.scan(&(1..=13).collect::<Vec<u8>>()), Ok(()));
    assert_eq!((bench.dongle.borrow().scan_chanspecs.last().unwrap().len(), bench.dongle.borrow().scans.last().unwrap().1), (11, scan::ACTIVE), "1 to 11, active");
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    assert_eq!(radio.scan(&[12, 13]), Err(radio::Refusal::Invalid), "none the firmware takes");
    assert_eq!(radio.scan(&[14]), Err(radio::Refusal::Invalid), "not the chip's");
    assert!(bench.dongle.borrow().countries.is_empty(), "00 set no firmware country");
    events(&mut radio);
    let info = radio.set_country(b"DE", &limits).unwrap();
    assert_eq!(bench.dongle.borrow().countries, [country_value(b"DE").to_vec()], "abbreviation DE, revision 0, code DE");
    assert_eq!(info.channels.as_slice(), (1..=13).collect::<Vec<u8>>(), "the firmware's channels under DE");
    // A listen-only channel: scanned passively, joined without probes.
    radio.scan(&[1, 12]).unwrap();
    assert_eq!(bench.dongle.borrow().scans.last().unwrap().1, scan::PASSIVE);
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    radio.scan(&[1, 11]).unwrap();
    assert_eq!(bench.dongle.borrow().scans.last().unwrap().1, scan::ACTIVE);
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    events(&mut radio);
    radio.join(b"open", AP, 13, radio::Security::Open, &[]).unwrap();
    assert_eq!(bench.dongle.borrow().joins[0].value[36], join::SCAN_PASSIVE);
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [up(AP, 13)]);
    // Limits that leave out the link's channel: the link left.
    let fewer: Vec<radio::Limit> = (1..=11).map(|c| radio::Limit { channel: c, eirp: 20, listen: false }).collect();
    let info = radio.set_country(b"DE", &fewer).unwrap();
    assert_eq!(info.channels.as_slice(), CHANNELS);
    assert_eq!(events(&mut radio), [left(AP, 13)]);
    // 00: no firmware code; the firmware's own (US) again, as the station set another.
    let info = radio.set_country(b"00", &limits).unwrap();
    assert_eq!(bench.dongle.borrow().countries.last().unwrap(), &country_value(b"US").to_vec());
    assert_eq!(info.channels.as_slice(), CHANNELS, "US's channels under the world's limits");
    assert_eq!(radio.set_country(b"00", &limits).map(|_| ()), Ok(()));
    assert_eq!(bench.dongle.borrow().countries.len(), 3, "00 again: nothing to restore");
    // Codes and limits refused before the firmware.
    for code in [&b"de"[..], b"D", b"DEU", b"0A"] { assert_eq!(radio.set_country(code, &limits).err(), Some(radio::Refusal::Invalid), "{:?}", code); }
    let twice = [radio::Limit { channel: 1, eirp: 20, listen: false }; 2];
    assert_eq!(radio.set_country(b"FR", &twice).err(), Some(radio::Refusal::Invalid));
    assert_eq!(radio.set_country(b"FR", &[radio::Limit { channel: 14, eirp: 20, listen: false }]).err(), Some(radio::Refusal::Invalid));
    assert_eq!(bench.dongle.borrow().countries.len(), 3);
}

#[test]
fn a_country_the_firmware_refuses_leaves_the_link_and_sends_nothing() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    bench.dongle.borrow_mut().faults.country_refused = true;
    let limits = [radio::Limit { channel: 1, eirp: 20, listen: false }];
    assert_eq!(radio.set_country(b"XX", &limits).err(), Some(radio::Refusal::Failed));
    assert_eq!(events(&mut radio), [left(AP, 6)]);
    assert!(radio.refused && radio.info().channels.as_slice().is_empty());
    assert_eq!(radio.join(b"open", AP, 6, radio::Security::Open, &[]), Err(radio::Refusal::Failed));
    // It still listens: a scan of the firmware's channels, passive.
    radio.scan(&[]).unwrap();
    assert_eq!(bench.dongle.borrow().scans.last().unwrap().1, scan::PASSIVE);
    assert!(poll_until(&mut radio, |r| r.waiting().0));
    // A code it takes: the radio sends again.
    bench.dongle.borrow_mut().faults.country_refused = false;
    assert!(radio.set_country(b"DE", &limits).is_ok());
    assert!(!radio.refused && radio.info().channels.as_slice() == [1]);
}

#[test]
fn events_past_the_stations_queue_are_counted() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    for _ in 0..radio::EVENTS + 2 {
        radio.chip.events.push(event::Event { kind: event::DEAUTH_IND, ..event::Event::default() });
        radio.poll().unwrap();
        radio.link = radio::Link::Up { bssid: AP, channel: 6 };
    }
    assert_eq!((events(&mut radio).len(), radio.lost), (radio::EVENTS, 2));
    assert_eq!(radio.event(), Err(radio::Refusal::Empty));
}

#[test]
fn a_join_right_after_a_leave_is_not_ended_by_the_old_links_last_events() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let start = radio.chip.host.clock.now;
    radio.leave().unwrap();
    assert!(radio.chip.host.clock.now - start < radio::LEAVE_NS / 2, "the firmware's end of the link came: no longer waited");
    bench.dongle.borrow_mut().plan = Plan::Silent;
    radio.join(b"open", AP, 6, radio::Security::Open, &[]).unwrap();
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [left(AP, 6)], "the leave's link-down alone");
    assert!(matches!(radio.link, radio::Link::Joining(_)), "the new join still under way");
}

#[test]
fn a_roam_the_firmware_makes_anyway_is_a_new_link_up() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let other = [0x02, 0xBB, 0, 0, 0, 1];
    bench.dongle.borrow_mut().link_event(event::ROAM, 0, 0, 0, other, 30);
    bench.dongle.borrow_mut().link_event(event::ROAM, 1, 0, 0, [0x02, 0xCC, 0, 0, 0, 1], 30);
    radio.poll().unwrap();
    assert_eq!(events(&mut radio), [up(other, 6)], "a failed roam is nothing");
    assert_eq!(radio.link, radio::Link::Up { bssid: other, channel: 6 });
}


// ----- 100004-MOB-0022: the data path's meter and the stack's frame ring.

fn ethernet(n: u8, length: usize, source: [u8; 6]) -> Vec<u8> {
    let mut f = vec![n; length];
    f[6..12].copy_from_slice(&source);
    f[12..14].copy_from_slice(&0x0800u16.to_be_bytes());
    f
}

/// A ring as the stack's: received frames queued for it up to `room`, frames it queued to send (a length, 0: a slot that
/// is no frame).
#[derive(Default)]
struct TestRing { room: usize, received: VecDeque<Vec<u8>>, to_send: VecDeque<Vec<u8>> }
impl radio::Ring for TestRing {
    fn deliver(&mut self, frame: &[u8]) -> bool { if self.received.len() == self.room { return false; } self.received.push_back(frame.to_vec()); true }
    fn take(&mut self, out: &mut [u8; chip::FRAME_MAX]) -> Option<usize> {
        let frame = self.to_send.pop_front()?;
        out[..frame.len()].copy_from_slice(&frame);
        Some(frame.len())
    }
}

#[test]
fn the_meter_counts_the_polls_the_frames_read_and_sent_with_their_time() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let before = radio.chip.meter;
    radio.poll().unwrap();
    let after = radio.chip.meter;
    assert_eq!((after.polls - before.polls, after.reads - before.reads, after.empty - before.empty), (1, 0, 0), "no frame: the status read alone");
    assert!(after.status_ns > before.status_ns && after.poll_ns - before.poll_ns >= after.status_ns - before.status_ns);
    { let mut d = bench.dongle.borrow_mut(); for n in 0..3 { d.data(&ethernet(n, 1514, AP), 0, 40); } }
    radio.poll().unwrap();
    let m = radio.chip.meter;
    assert_eq!((m.polls - after.polls, m.reads - after.reads, m.empty - after.empty), (1, 3, 1), "three frames, then a read that found none");
    assert!(m.read_max > 0 && m.read_ns - after.read_ns >= m.read_max && m.read_ns - after.read_ns <= 3 * m.read_max);
    assert_eq!(radio.send(&ethernet(1, 60, MAC)), Ok(()));
    assert_eq!(radio.chip.meter.sends - m.sends, 1);
    assert!(radio.chip.meter.send_ns > m.send_ns && radio.chip.meter.send_max > 0);
}

#[test]
fn sampling_the_meter_resets_interval_peaks_but_not_cumulative_work_or_poll_history() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    radio.chip.take_meter();
    radio.chip.host.clock.now += 2_000_000_000;
    bench.dongle.borrow_mut().data(&ethernet(3, 1514, AP), 0, 40);
    radio.poll().unwrap();
    radio.send(&ethernet(4, 1514, MAC)).unwrap();
    let before = radio.chip.meter;
    assert!(before.poll_gap_max >= 2_000_000_000 && before.read_max > 0 && before.send_max > 0);
    assert_eq!(radio.chip.take_meter(), before);
    let baseline = radio.chip.meter;
    assert_eq!(baseline, chip::Meter { poll_max: 0, status_max: 0, read_max: 0, send_max: 0, poll_gap_max: 0, ..before });
    assert_eq!(radio.chip.frames.len(), 1, "sampling leaves queued data in place");
    radio.poll().unwrap();
    let next = radio.chip.take_meter();
    assert!(next.poll_gap_max > 0 && next.poll_gap_max < 2_000_000_000, "a past two-second scheduling gap is not this interval's gap");
    assert_eq!(next.send_max, 0, "no send in the second interval");
    assert!(next.read_max < before.read_max, "only the shorter credit frame was read in this interval");
    assert!(next.poll_max < before.poll_max, "the previous long-frame poll does not leak into the next interval");
    assert_eq!(next.send_ns, before.send_ns);
    assert_eq!(next.sends, before.sends);
    assert!(next.poll_ns > before.poll_ns && next.polls == before.polls + 1);
}

#[test]
fn queue_pause_and_send_refusal_counters_distinguish_backpressure_without_dropping_data() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let before = radio.chip.counts;
    { let mut d = bench.dongle.borrow_mut(); for n in 0..chip::RX_FRAMES + 1 { d.data(&ethernet(n as u8, 60, AP), 0, 40); } }
    radio.poll().unwrap();
    assert_eq!(radio.chip.counts.rx_paused, before.rx_paused + 1);
    radio.poll().unwrap();
    assert_eq!(radio.chip.counts.rx_paused, before.rx_paused + 2);
    assert_eq!(radio.chip.counts.rx_full, before.rx_full, "a pause is not a discarded frame");
    assert_eq!(radio.chip.counts.received, before.received + chip::RX_FRAMES as u32);
    let mut frame = [0; chip::FRAME_MAX];
    for n in 0..chip::RX_FRAMES { assert_eq!(radio.receive(&mut frame), Ok(60)); assert_eq!(frame[0], n as u8); }
    radio.poll().unwrap();
    assert_eq!(radio.receive(&mut frame), Ok(60));
    assert_eq!(frame[0], chip::RX_FRAMES as u8, "the frame behind the full queue is read later");
    assert_eq!(radio.chip.counts.rx_paused, before.rx_paused + 2);
    bench.dongle.borrow_mut().flow = 1;
    bench.dongle.borrow_mut().send(sdpcm::CHANNEL_EVENT, &[], 40);
    radio.poll().unwrap();
    assert_eq!(radio.send(&ethernet(2, 60, MAC)), Err(radio::Refusal::Busy));
    assert_eq!(radio.chip.counts.tx_flow, before.tx_flow + 1);
    assert_eq!(radio.chip.counts.tx_no_credit, before.tx_no_credit);
    bench.dongle.borrow_mut().flow = 0;
    bench.dongle.borrow_mut().data_no_window = true;
    bench.dongle.borrow_mut().send(sdpcm::CHANNEL_EVENT, &[], radio.chip.tx_sequence);
    radio.poll().unwrap();
    assert_eq!(radio.send(&ethernet(3, 60, MAC)), Err(radio::Refusal::Busy));
    assert_eq!(radio.chip.counts.tx_no_credit, before.tx_no_credit + 1);
    assert_eq!(radio.chip.counts.tx_flow, before.tx_flow + 1);
}

#[test]
fn a_failed_poll_is_counted_and_its_return_starts_the_next_gap() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    radio.chip.take_meter();
    let before = radio.chip.meter;
    bench.dongle.borrow_mut().faults.bad_header_once = true;
    bench.dongle.borrow_mut().data(&ethernet(2, 60, AP), 0, 40);
    assert!(radio.poll().is_err());
    assert_eq!(radio.chip.meter.poll_errors, before.poll_errors + 1);
    assert_eq!(radio.chip.meter.polls, before.polls + 1);
    assert!(radio.chip.take_meter().poll_max > 0);
    radio.chip.host.clock.now += 3_000_000_000;
    radio.poll().unwrap();
    assert!(radio.chip.take_meter().poll_gap_max >= 3_000_000_000);
    assert_eq!(radio.chip.meter.poll_errors, before.poll_errors + 1);
}

/// A producer that replaces each taken slot; its finite limit lets an unbounded implementation fail without hanging.
struct RefilledRing { left: usize, taken: usize, invalid: bool, received: Vec<Vec<u8>> }
impl radio::Ring for RefilledRing {
    fn take(&mut self, out: &mut [u8; chip::FRAME_MAX]) -> Option<usize> {
        if self.left == 0 { return None; }
        self.left -= 1;
        out[..60].copy_from_slice(&ethernet(self.taken as u8, 60, MAC));
        self.taken += 1;
        Some(if self.invalid { usize::MAX } else { 60 })
    }
    fn deliver(&mut self, frame: &[u8]) -> bool { self.received.push(frame.to_vec()); true }
}

#[test]
fn a_refilled_transmit_ring_yields_to_receiving_with_work_left_for_the_next_pass() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    radio.serve_ring(true);
    let mut ring = RefilledRing { left: 128, taken: 0, invalid: false, received: Vec::new() };
    let incoming = ethernet(77, 100, AP);
    bench.dongle.borrow_mut().data(&incoming, 0, 40);
    radio.poll().unwrap();
    let first = radio.pump(&mut ring).unwrap();
    assert_eq!(first, radio::Moved { sent: 32, delivered: 1, ..radio::Moved::default() });
    assert_eq!((ring.taken, ring.left), (32, 96));
    assert_eq!(ring.received, [incoming]);
    let second = radio.pump(&mut ring).unwrap();
    assert_eq!(second.sent, 32);
    assert_eq!(ring.left, 64, "a producer still ready cannot monopolize either pass");
    let sent: Vec<u8> = bench.dongle.borrow().host_data.iter().map(|f| f[4]).collect();
    assert_eq!(sent, (0..64).collect::<Vec<u8>>(), "a yield does not drop or reorder the next slot");
}

#[test]
fn an_invalid_continuously_refilled_ring_has_the_same_work_bound_and_does_not_starve_rx() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    radio.serve_ring(true);
    let mut ring = RefilledRing { left: 128, taken: 0, invalid: true, received: Vec::new() };
    let incoming = ethernet(55, 60, AP);
    bench.dongle.borrow_mut().data(&incoming, 0, 40);
    radio.poll().unwrap();
    assert_eq!(radio.pump(&mut ring).unwrap(), radio::Moved { dropped: 32, delivered: 1, ..radio::Moved::default() });
    assert_eq!(ring.left, 96);
    assert_eq!(ring.received, [incoming]);
    assert!(bench.dongle.borrow().host_data.is_empty());
}

#[test]
fn frames_go_through_the_stacks_ring_with_no_call_each() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let mut ring = TestRing { room: 32, ..TestRing::default() };
    radio.serve_ring(true);
    { let mut d = bench.dongle.borrow_mut(); for n in 1..=3 { d.data(&ethernet(n, 100 * n as usize, AP), 0, 40); } }
    radio.poll().unwrap();
    let mut out = [0u8; chip::FRAME_MAX];
    assert_eq!(radio.waiting(), (false, 0), "frames for the ring wake no wait");
    assert_eq!(radio.receive(&mut out), Err(radio::Refusal::Empty), "nor go by receive");
    // Out: the stack's frames, from the radio's own address, behind a BDC header; the rest dropped.
    ring.to_send.extend([ethernet(7, 60, MAC), ethernet(8, 60, AP), ethernet(9, 1514, MAC), vec![0; 13], vec![]]);
    let moved = radio.pump(&mut ring).unwrap();
    assert_eq!(moved, radio::Moved { delivered: 3, sent: 2, dropped: 3, held: false });
    assert_eq!(ring.received, [ethernet(1, 100, AP), ethernet(2, 200, AP), ethernet(3, 300, AP)]);
    let d = bench.dongle.borrow();
    assert_eq!(d.host_data, [[&[0x20, 0, 0, 0][..], &ethernet(7, 60, MAC)].concat(), [&[0x20, 0, 0, 0][..], &ethernet(9, 1514, MAC)].concat()]);
    drop(d);
    // Served no more: frames by receive again.
    radio.serve_ring(false);
    bench.dongle.borrow_mut().data(&ethernet(4, 60, AP), 0, 40);
    radio.poll().unwrap();
    assert_eq!(radio.waiting(), (true, 1));
    assert_eq!(radio.receive(&mut out), Ok(60));
    assert_eq!(out[0], 4);
}

#[test]
fn a_full_ring_leaves_the_frames_in_the_chip_and_none_is_lost() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let mut ring = TestRing { room: 5, ..TestRing::default() };
    radio.serve_ring(true);
    let count = 3 * chip::RX_FRAMES + 2;
    { let mut d = bench.dongle.borrow_mut(); for n in 0..count { d.data(&ethernet(n as u8, 60, AP), 0, 40); } }
    radio.poll().unwrap();
    let mut got = Vec::new();
    for _ in 0..20 {
        let moved = radio.pump(&mut ring).unwrap();
        assert!(moved.delivered as usize <= 5);
        got.extend(ring.received.drain(..).map(|f| f[0]));
        if got.len() == count { break; }
    }
    assert_eq!(got, (0..count as u8).collect::<Vec<u8>>(), "every frame, in order");
    assert_eq!((radio.chip.counts.rx_full, radio.chip.counts.received as usize), (0, count));
    // With room enough, one pass polls the chip again while frames wait there.
    ring.room = 64;
    { let mut d = bench.dongle.borrow_mut(); for n in 0..2 * chip::RX_FRAMES { d.data(&ethernet(n as u8, 60, AP), 0, 40); } }
    radio.poll().unwrap();
    assert_eq!(radio.pump(&mut ring).unwrap().delivered as usize, 2 * chip::RX_FRAMES);
}

#[test]
fn a_frame_the_firmware_gives_no_window_for_is_held_for_the_next_pass() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    let mut ring = TestRing { room: 32, ..TestRing::default() };
    radio.serve_ring(true);
    bench.dongle.borrow_mut().data_no_window = true;
    ring.to_send.extend((0..12).map(|n| ethernet(n, 60, MAC)));
    let first = radio.pump(&mut ring).unwrap();
    assert!(first.held && first.sent < 12 && first.dropped == 0);
    let sent = bench.dongle.borrow().host_data.len();
    assert_eq!(sent as u32, first.sent);
    assert_eq!(radio.pump(&mut ring).unwrap(), radio::Moved { held: true, ..radio::Moved::default() }, "still no window: held again, nothing lost");
    // The window again: the held frame first, then the rest, in order.
    bench.dongle.borrow_mut().data_no_window = false;
    bench.dongle.borrow_mut().send(sdpcm::CHANNEL_EVENT, &[], radio.chip.tx_sequence.wrapping_add(8));
    radio.poll().unwrap();
    let second = radio.pump(&mut ring).unwrap();
    assert_eq!((first.sent + second.sent, second.held), (12, false));
    let order: Vec<u8> = bench.dongle.borrow().host_data.iter().map(|f| f[4]).collect();
    assert_eq!(order, (0..12).collect::<Vec<u8>>());
}

#[test]
fn the_rings_frames_to_send_are_dropped_with_no_link() {
    let mut bench = bench(Faults::default());
    let (mut radio, _) = started(&mut bench);
    let mut ring = TestRing { room: 32, ..TestRing::default() };
    radio.serve_ring(true);
    ring.to_send.extend([ethernet(1, 60, MAC), ethernet(2, 60, MAC)]);
    assert_eq!(radio.pump(&mut ring).unwrap(), radio::Moved { dropped: 2, ..radio::Moved::default() });
    assert!(bench.dongle.borrow().host_data.is_empty());
    // A frame held back for the window is dropped with the ring it came from.
    let mut bench = self::bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    bench.dongle.borrow_mut().data_no_window = true;
    radio.serve_ring(true);
    ring.to_send.extend((0..12).map(|n| ethernet(n, 60, MAC)));
    let first = radio.pump(&mut ring).unwrap();
    assert!(first.held);
    radio.serve_ring(false);
    radio.serve_ring(true);
    bench.dongle.borrow_mut().data_no_window = false;
    bench.dongle.borrow_mut().send(sdpcm::CHANNEL_EVENT, &[], radio.chip.tx_sequence.wrapping_add(8));
    radio.poll().unwrap();
    let second = radio.pump(&mut ring).unwrap();
    assert_eq!(first.sent + second.sent, 11, "the held frame went with its ring");
    let order: Vec<u8> = bench.dongle.borrow().host_data.iter().map(|f| f[4]).collect();
    assert_eq!(order, (0..12).filter(|&n| n != first.sent as u8).collect::<Vec<u8>>());
}

#[test]
fn an_empty_event_or_receive_is_known_before_the_call_is_decoded() {
    let mut bench = bench(Faults::default());
    let mut radio = joined_open(&mut bench);
    assert!(radio.nothing_for(true) && radio.nothing_for(false));
    bench.dongle.borrow_mut().data(&ethernet(1, 60, AP), 0, 40);
    radio.poll().unwrap();
    assert!(radio.nothing_for(true) && !radio.nothing_for(false), "a frame for receive");
    radio.serve_ring(true);
    assert!(radio.nothing_for(false), "frames for the ring go by no receive");
    radio.serve_ring(false);
    bench.dongle.borrow_mut().link_event(event::DEAUTH_IND, 0, 7, 0, AP, 40);
    radio.poll().unwrap();
    assert!(!radio.nothing_for(true) && radio.nothing_for(false), "the link-down waits; its frames were dropped");
    assert_eq!(radio.event().map(|e| e.happened), Ok(radio::Happened::LinkDown));
    assert!(radio.nothing_for(true));
}

#[test]
fn the_calls_answered_unmapped_are_wlanfms_event_and_receive() {
    // main.rs answers calls 6 and 8 empty before decoding them: the 6th and 8th functions of the interface.
    let wit = std::fs::read_to_string("idl/wlanfm.wit").unwrap();
    let functions: Vec<&str> = wit.lines().map(str::trim).filter(|l| !l.starts_with("///") && l.contains(": func(")).map(|l| l.split(':').next().unwrap()).collect();
    assert_eq!(functions.iter().position(|&f| f == "event").map(|k| k + 1), Some(6));
    assert_eq!(functions.iter().position(|&f| f == "receive").map(|k| k + 1), Some(8));
    let main = std::fs::read_to_string("bcm_fmac/src/main.rs").unwrap();
    assert!(main.contains("const EVENT: usize = 6;") && main.contains("const RECEIVE: usize = 8;"));
}
