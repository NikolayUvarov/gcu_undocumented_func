//! bcm_fmac (100004-MOB-0015) against a model of a BCM43430 behind the Allwinner controller's SDIO (tests/sdio_model.rs):
//! the backplane through function 1, the cores from an enumeration ROM, the ARM held while the firmware and the NVRAM go
//! into RAM and are read back, the clocks, function 2 once the "firmware" runs; then SDPCM and BCDC on function 2: the
//! firmware's version and MAC address, events and stale answers passed over, the window of credit, a bad header, a long
//! frame, a halt. The firmware here is made-up bytes, the NVRAM a made-up text, and the chip is the model written from
//! the same public knowledge as the driver: none of it says anything of the AP6212 on a board (MC-12.1).
//! Phase 2a: the CLM blob in chunks and its status, the event mask, events parsed and kept, frames past one block padded
//! to whole blocks.
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/host.rs"]
mod host;
#[path = "../sunxi_mmc/src/sdio.rs"]
mod sdio;
#[path = "../bcm_fmac/src/chip.rs"]
mod chip;
#[path = "../bcm_fmac/src/event.rs"]
mod event;
#[path = "../bcm_fmac/src/nvram.rs"]
mod nvram;
#[path = "../bcm_fmac/src/sdpcm.rs"]
mod sdpcm;
#[path = "sdio_model.rs"]
mod model;

use chip::{Error, Stage};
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
}

/// The firmware's own event mask before the host sets one: IF alone.
const DEFAULT_MASK: [u8; 16] = [0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// An event's payload as the firmware sends it: a BDC header (`words` words of signals after it), an Ethernet frame of
/// Broadcom's type, its vendor header, the event message (big-endian), then `data`.
fn event_payload(kind: u32, status: u32, reason: u32, address: [u8; 6], data: &[u8], words: u8) -> Vec<u8> {
    let mut p = vec![0x20, 0, 0, words];
    p.extend(std::iter::repeat(0xAB).take(4 * words as usize));
    p.extend_from_slice(&MAC); p.extend_from_slice(&MAC); p.extend_from_slice(&0x886Cu16.to_be_bytes());
    p.extend_from_slice(&0x8001u16.to_be_bytes()); p.extend_from_slice(&((48 + data.len()) as u16).to_be_bytes());
    p.push(0); p.extend_from_slice(&[0x00, 0x10, 0x18]); p.extend_from_slice(&1u16.to_be_bytes());
    p.extend_from_slice(&2u16.to_be_bytes()); p.extend_from_slice(&1u16.to_be_bytes());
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
}

impl Dongle {
    fn new(firmware: &[u8], nvram: &[u8], faults: Faults) -> Self {
        let mut dongle = Dongle { chip_id: CHIP_ID, erom: erom(&CORES), ram: vec![0xEE; RAM], firmware: firmware.to_vec(), nvram: nvram.to_vec(), faults, mask: DEFAULT_MASK, ..Dongle::default() };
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
        frame[9] = window;
        frame.extend_from_slice(payload);
        assert_eq!(frame.len(), length);
        self.sequence = self.sequence.wrapping_add(1);
        if self.faults.bad_header_once { self.faults.bad_header_once = false; frame[2] ^= 0x01; }
        self.to_host.push_back(frame);
        self.int_status |= 1 << 6;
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
    fn received(&mut self, frame: Vec<u8>) {
        let header = sdpcm::parse(&frame).expect("a host frame's header").expect("not empty");
        self.host_sequences.push(header.sequence);
        let window = if self.faults.no_credit { header.sequence.wrapping_add(1) } else { header.sequence.wrapping_add(8) };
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
        match (request.cmd, name.as_str()) {
            (sdpcm::GET_VAR, "ver") => { let n = VERSION.len().min(answer.len()); answer[..n].copy_from_slice(&VERSION[..n]) }
            (sdpcm::GET_VAR, "cur_etheraddr") => answer[..6].copy_from_slice(&MAC),
            (sdpcm::GET_VAR, "long") => { for (k, b) in answer.iter_mut().enumerate() { *b = k as u8; } }
            (sdpcm::SET_VAR, "clmload") => code = self.clm_chunk(&value),
            (sdpcm::GET_VAR, "clmload_status") => answer[..4].copy_from_slice(&((!(self.clm_done && self.clm == self.clm_expected)) as u32).to_le_bytes()),
            (sdpcm::GET_VAR, "event_msgs") => answer[..16].copy_from_slice(&self.mask),
            (sdpcm::SET_VAR, "event_msgs") => { assert_eq!(value.len(), 16, "the mask's 16 bytes"); self.mask.copy_from_slice(&value); }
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

// ----- Phase 2a: the CLM, the events.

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

#[test]
fn a_frame_past_one_block_is_padded_to_whole_blocks() {
    assert_eq!(sdpcm::padded(1448, 512), 1536);
    assert_eq!((sdpcm::padded(1024, 512), sdpcm::padded(510, 512), sdpcm::padded(513, 512)), (1024, 512, 1024));
}
