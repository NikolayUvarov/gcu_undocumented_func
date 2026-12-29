//! nvt_ts (100005-DRV-0145) against models: the JLQ JR510's SPI controller (a Synopsys SSI as spi-jlq.c drives it) that
//! shifts a byte only while its select GPIO is low; the AP's GPIO block with its write-enable masks; and a Novatek
//! NT36xxx chip as Xiaomi's frost driver talks to it: a page command, writes with the offset's top bit, reads after a
//! dummy byte, its trim ID, a boot loader reset, the CRC banks and BOOT_RDY of a chip with CRC in hardware, the
//! checksums a chip without it computes, its reset state and information. A firmware file is synthesized here in the
//! frost driver's layout (the phone's own file is proprietary and is never in the repository); when
//! proprietary/firmware/novatek/ holds it, its header is parsed too. Then the reports, the pointer and init's arguments.
//! Written from the frost kernel's sources, not from the phone (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../nvt_ts/src/args.rs"]
mod args;
#[path = "../nvt_ts/src/fw.rs"]
mod fw;
#[path = "../nvt_ts/src/nvt.rs"]
mod nvt;
#[path = "../nvt_ts/src/report.rs"]
mod report;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../nvt_ts/src/ssi.rs"]
mod ssi;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// ---- The controller, the GPIO block and the chip -----------------------------------------------------------------

mod hw {
    // spi-jlq.h and pinctrl-jlq.h, apart from the driver's constants.
    pub const CTRL0: usize = 0x00;
    pub const EN: usize = 0x08;
    pub const SE: usize = 0x10;
    pub const BAUD: usize = 0x14;
    pub const STS: usize = 0x28;
    pub const DATA: usize = 0x60;
    pub const TFNF: u32 = 1 << 1;
    pub const RFNE: u32 = 1 << 3;
    pub const GPIO_DR: usize = 0x00;
    pub const GPIO_DDR: usize = 0x40;
    pub const GPIO_EXT: usize = 0x80;
}

#[derive(Default)]
struct Chip {
    mem: HashMap<u32, u8>,
    page: u32,
    // The bytes of the transfer under way.
    frame: Vec<u8>,
    // Every transfer, whole.
    log: Vec<Vec<u8>>,
    hw_crc: u8,
    booted: u32,
    bootloader_resets: u32,
    // What the firmware writes into SRAM, to check against the file at boot.
    expect: Vec<(u32, Vec<u8>)>,
    event_buf: u32,
    // A boot fails this many times before one succeeds.
    fail_boots: u32,
}

impl Chip {
    fn get(&self, a: u32) -> u8 { *self.mem.get(&a).unwrap_or(&0) }
    // The byte the chip answers at position k of the frame, the frame's earlier bytes known.
    fn answer(&self, k: usize) -> u8 {
        let f = &self.frame;
        if f.is_empty() || f[0] == 0xFF || f[0] & 0x80 != 0 || k < 2 { return 0; }
        self.get(self.page + (f[0] & 0x7F) as u32 + (k - 2) as u32)
    }
    fn end(&mut self) {
        let f = std::mem::take(&mut self.frame);
        if f.is_empty() { return; }
        self.log.push(f.clone());
        if f[0] == 0xFF { assert_eq!(f.len(), 3, "a page command is three bytes"); self.page = (f[1] as u32) << 15 | (f[2] as u32) << 7; return; }
        if f[0] & 0x80 == 0 { return; }
        let base = self.page + (f[0] & 0x7F) as u32;
        for (i, &b) in f[1..].iter().enumerate() { self.mem.insert(base + i as u32, b); }
        self.wrote(base, &f[1..]);
    }
    fn wrote(&mut self, at: u32, data: &[u8]) {
        match (at, data) {
            (0x3F0FE, [0x69]) => { self.bootloader_resets += 1; self.mem.insert(self.event_buf | 0x60, 0); }
            (a, [1]) if a == boot_rdy(self.hw_crc) => self.boot(),
            _ => {}
        }
    }
    fn boot(&mut self) {
        if self.fail_boots > 0 { self.fail_boots -= 1; return; }
        // Every partition's bytes where the file puts them.
        for (sram, bytes) in self.expect.clone() {
            for (i, b) in bytes.iter().enumerate() { assert_eq!(self.get(sram + i as u32), *b, "SRAM {:#x}", sram + i as u32); }
        }
        if self.hw_crc != 0 {
            assert_eq!(self.get(0x3F30E) & 0x80, 0x80, "the boot loader's CRC is on");
            assert_eq!(self.get(self.event_buf | 0x50), 0xAE, "the firmware's CRC is asked");
        }
        self.booted += 1;
        let e = self.event_buf;
        self.mem.insert(e | 0x60, 0xA0);
        let info = [0x16, 0xE9, 18, 32, 0x02, 0xD0, 0x06, 0x72, 0, 0, 0, 0, 0, 0x01];
        for (i, b) in info.iter().enumerate() { self.mem.insert(e + 0x78 + i as u32, *b); }
        self.mem.insert(e + 0x78 + 34, 0x25);
        self.mem.insert(e + 0x78 + 35, 0x8A);
    }
}

fn boot_rdy(hw_crc: u8) -> u32 { if hw_crc != 0 { 0x3F10D } else { 0x1F141 } }

#[derive(Default)]
struct Board { ssi: HashMap<usize, u32>, rx: Vec<u8>, dr: [u32; 8], ddr: [u32; 8], ext: [u32; 4], chip: Chip, clocked: bool, stall: bool, selects: u32 }

impl Board {
    fn cs_low(&self, cs: u8) -> bool { self.ddr[cs as usize / 16] & 1 << (cs % 16) != 0 && self.dr[cs as usize / 16] & 1 << (cs % 16) == 0 }
}

#[derive(Clone)]
struct Shared(Rc<RefCell<Board>>);

impl ssi::Bus for Shared {
    fn ssi_read(&mut self, offset: usize) -> u32 {
        let b = self.0.borrow();
        if !b.clocked { return 0; }
        match offset {
            hw::STS => if b.stall { 0 } else { hw::TFNF | if b.rx.is_empty() { 0 } else { hw::RFNE } },
            hw::DATA => unreachable!("read through ssi_read_data"),
            o => *b.ssi.get(&o).unwrap_or(&0),
        }
    }
    fn ssi_write(&mut self, offset: usize, value: u32) {
        let mut b = self.0.borrow_mut();
        if !b.clocked { return; }
        if offset == hw::DATA {
            assert_eq!(b.ssi.get(&hw::EN), Some(&1), "the controller is enabled while it shifts");
            assert!(b.cs_low(65), "the select is low while a byte shifts");
            let k = b.chip.frame.len();
            let answer = b.chip.answer(k);
            b.chip.frame.push(value as u8);
            b.rx.push(answer);
            return;
        }
        b.ssi.insert(offset, value);
    }
    fn gpio_read(&mut self, offset: usize) -> u32 {
        let b = self.0.borrow();
        match offset { o if o < 0x40 => b.dr[o / 4], o if o < 0x80 => b.ddr[(o - 0x40) / 4], o => b.ext[(o - 0x80) / 4] }
    }
    fn gpio_write(&mut self, offset: usize, value: u32) {
        let mut b = self.0.borrow_mut();
        let (mask, bits) = (value >> 16, value & 0xFFFF);
        let was_low = b.cs_low(65);
        let reg = if offset < 0x40 { &mut b.dr[offset / 4] } else if offset < 0x80 { &mut b.ddr[(offset - 0x40) / 4] } else { panic!("the input port written") };
        *reg = *reg & !mask | bits & mask;
        let low = b.cs_low(65);
        if was_low && !low { b.chip.end(); }
        if !was_low && low { b.selects += 1; }
    }
}

// The controller's DATA register read: the next byte received.
impl Shared { fn pop(&self) -> u32 { self.0.borrow_mut().rx.remove(0) as u32 } }

// The driver reads DATA through ssi_read; the model answers it from the receive FIFO.
struct Bus(Shared);
impl ssi::Bus for Bus {
    fn ssi_read(&mut self, offset: usize) -> u32 { if offset == hw::DATA && self.0 .0.borrow().clocked { self.0.pop() } else { self.0.ssi_read(offset) } }
    fn ssi_write(&mut self, offset: usize, value: u32) { self.0.ssi_write(offset, value) }
    fn gpio_read(&mut self, offset: usize) -> u32 { self.0.gpio_read(offset) }
    fn gpio_write(&mut self, offset: usize, value: u32) { self.0.gpio_write(offset, value) }
}

struct Port(ssi::Ssi<Bus>);
impl nvt::Spi for Port {
    type Fault = ssi::Fault;
    fn transfer(&mut self, tx: &[u8], rx: &mut [u8]) -> Result<(), ssi::Fault> { self.0.transfer(tx, rx) }
}
#[derive(Default)]
struct Clock(Rc<RefCell<u64>>);
impl nvt::Clock for Clock { fn sleep_ms(&mut self, ms: u32) { *self.0.borrow_mut() += ms as u64; } }

fn board(trim: [u8; 6], hw_crc: u8, event_buf: u32) -> Shared {
    let mut b = Board { clocked: true, ..Default::default() };
    for (i, v) in trim.iter().enumerate() { b.chip.mem.insert(0x3F004 + i as u32, *v); }
    b.chip.hw_crc = hw_crc;
    b.chip.event_buf = event_buf;
    // GPIO 65 starts an input, low; the panel's interrupt line (GPIO 9) high.
    b.ext[0] = 1 << 9;
    Shared(Rc::new(RefCell::new(b)))
}

fn nvt_on(shared: &Shared) -> (nvt::Nvt<Port, Clock>, Rc<RefCell<u64>>) {
    let ssi = ssi::Ssi::start(Bus(shared.clone()), 80_000_000, 10_000_000, 65).expect("the controller starts");
    let clock = Clock::default();
    let time = clock.0.clone();
    (nvt::Nvt::new(Port(ssi), clock, 0x3F0FE, 0x3F310), time)
}

// ---- A firmware file in the frost driver's layout ---------------------------------------------------------------

struct Synth { bytes: Vec<u8>, parts: Vec<(u32, u32, u32)> }

// ILM, DLM, three info sections (the last the header), two overlays; the end flag "NVT" ends the third sector.
fn synth(hw_crc: bool) -> Synth {
    let mut d = vec![0u8; 4 * 4096];
    for (i, b) in d.iter_mut().enumerate() { *b = (i * 7 + i / 251) as u8; }
    let put = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let end = 0x60u32; // the header: 0x30 + three info sections
    // ILM: bin, SRAM, size; DLM likewise.
    let (ilm, dlm) = ((0x100u32, 0x0000u32, 0x7FFu32), (0x1000u32, 0x2_7A00u32, 0x1FFu32));
    put(&mut d, 0, ilm.0); put(&mut d, 4, ilm.1); put(&mut d, 8, ilm.2);
    put(&mut d, 12, dlm.0); put(&mut d, 16, dlm.1); put(&mut d, 20, dlm.2);
    d[0x20] = 0; // no cascaded header
    d[0x28] = 0x10 | 2; // two overlays
    let infos = [(0x2_B800u32, 0x7Fu32, 0x1400u32), (0, 0, 0), (0x2_4C70, 0x5F, 0x0)];
    for (i, (sram, size, bin)) in infos.iter().enumerate() { let p = 0x30 + 0x10 * i; put(&mut d, p, *sram); put(&mut d, p + 4, *size); put(&mut d, p + 8, *bin); }
    assert_eq!(0x30 + 0x10 * infos.len() as u32, end);
    // The ILM's bin is the header's end.
    put(&mut d, 0, end);
    let ilm = (end, ilm.1, ilm.2);
    let overlays = [(0xDB40u32, 0x17Fu32, 0x1800u32), (0x2_6440, 0x7D, 0x1A00)];
    for (i, (sram, size, bin)) in overlays.iter().enumerate() { let p = dlm.0 as usize + 0x10 * i; put(&mut d, p, *sram); put(&mut d, p + 4, *size); put(&mut d, p + 8, *bin); }
    d[3 * 4096 - 3..3 * 4096].copy_from_slice(b"NVT");
    d[2 * 4096] = 0x16;
    d[2 * 4096 + 1] = 0xE9;
    let mut parts = vec![ilm, dlm];
    parts.extend(infos.iter().map(|&(s, z, b)| (b, s, z)));
    parts.extend(overlays.iter().map(|&(s, z, b)| (b, s, z)));
    // The CRCs in the header (ILM's and DLM's at 0x18) and each section's (at +12).
    if hw_crc {
        put(&mut d, 0x18, 0x1CB7_815F); put(&mut d, 0x1C, 0xF605_4BF5);
        for i in 0..infos.len() { put(&mut d, 0x30 + 0x10 * i + 12, 0xA000_0000 + i as u32); }
        for i in 0..overlays.len() { put(&mut d, dlm.0 as usize + 0x10 * i + 12, 0xB000_0000 + i as u32); }
    }
    Synth { bytes: d, parts: parts.into_iter().map(|(b, s, z)| (b, s, z)).collect() }
}

fn expect_sram(chip: &mut Chip, s: &Synth) {
    for &(bin, sram, size) in &s.parts {
        if size == 0 { continue; }
        chip.expect.push((sram, s.bytes[bin as usize..(bin + size + 1) as usize].to_vec()));
    }
}

// ---- Tests -------------------------------------------------------------------------------------------------------

#[test]
fn the_controllers_constants_are_spi_jlqs() {
    assert_eq!((ssi::CTRL0, ssi::EN, ssi::SE, ssi::BAUD, ssi::STS, ssi::DATA), (hw::CTRL0, hw::EN, hw::SE, hw::BAUD, hw::STS, hw::DATA));
    assert_eq!((ssi::STS_TFNF, ssi::STS_RFNE), (hw::TFNF, hw::RFNE));
    assert_eq!((ssi::gpio_dr(65), ssi::gpio_ddr(65), ssi::gpio_ext(65)), (hw::GPIO_DR + 16, hw::GPIO_DDR + 16, hw::GPIO_EXT + 8));
    assert_eq!((ssi::gpio_dr(9), ssi::gpio_ddr(9), ssi::gpio_ext(9)), (0, 0x40, 0x80));
}

#[test]
fn the_divider_is_even_and_in_range() {
    // 80 MHz to the tree's 10 MHz: 8; 9 rounds up to 10; too fast or too slow is refused.
    assert_eq!(ssi::divider(80_000_000, 10_000_000), Some(8));
    assert_eq!(ssi::divider(90_000_000, 10_000_000), Some(10));
    assert_eq!(ssi::divider(80_000_000, 6_000_000), Some(14));
    assert_eq!(ssi::divider(10_000_000, 10_000_000), None);
    assert_eq!(ssi::divider(800_000_000, 1_000), None);
    assert_eq!(ssi::divider(80_000_000, 0), None);
}

#[test]
fn the_controller_starts_with_its_select_high() {
    let shared = board([0; 6], 1, 0x21C00);
    let s = ssi::Ssi::start(Bus(shared.clone()), 80_000_000, 10_000_000, 65).unwrap();
    assert_eq!(s.divider, 8);
    let b = shared.0.borrow();
    assert_eq!((b.ssi[&hw::BAUD], b.ssi[&hw::SE], b.ssi[&hw::CTRL0], b.ssi[&hw::EN]), (8, 1, 7, 0));
    // GPIO 65 is bit 1 of the fifth word: an output, high; nothing else of the block changed.
    assert_eq!((b.ddr[4], b.dr[4]), (2, 2));
    assert!(b.ddr.iter().enumerate().all(|(i, &w)| i == 4 || w == 0));
    // An unclocked controller reads zero.
    let dead = board([0; 6], 1, 0x21C00);
    dead.0.borrow_mut().clocked = false;
    assert_eq!(ssi::Ssi::start(Bus(dead), 80_000_000, 10_000_000, 65).err(), Some(ssi::Fault::Unclocked));
    assert_eq!(ssi::Ssi::start(Bus(board([0; 6], 1, 0)), 10_000_000, 10_000_000, 65).err(), Some(ssi::Fault::Rate(10_000_000, 10_000_000)));
}

#[test]
fn a_transfer_holds_the_select_low_and_a_stall_says_where() {
    let shared = board([0; 6], 1, 0x21C00);
    let mut s = ssi::Ssi::start(Bus(shared.clone()), 80_000_000, 10_000_000, 65).unwrap();
    let mut rx = [0u8; 3];
    s.transfer(&[0xFF, 0x07, 0xE0], &mut rx).unwrap();
    {
        let b = shared.0.borrow();
        assert_eq!(b.selects, 1);
        assert_eq!(b.chip.log, vec![vec![0xFF, 0x07, 0xE0]]);
        assert_eq!(b.chip.page, 0x3F000);
        assert!(!b.cs_low(65));
        assert_eq!(b.ssi[&hw::EN], 0);
    }
    assert!(s.line(9));
    // The interrupt's GPIO made an input: its direction bit alone cleared.
    shared.0.borrow_mut().ddr[0] = 0xFFFF;
    s.input(9);
    assert_eq!(shared.0.borrow().ddr[0], 0xFDFF);
    shared.0.borrow_mut().stall = true;
    assert_eq!(s.transfer(&[1, 2], &mut []), Err(ssi::Fault::Stalled(0)));
    assert!(!shared.0.borrow().cs_low(65), "a stalled transfer lets the select go");
}

#[test]
fn reads_and_writes_go_through_the_page() {
    let shared = board([0; 6], 1, 0x21C00);
    let (mut n, _) = nvt_on(&shared);
    n.write(0x21C50, &[0xAE, 0x01]).unwrap();
    {
        let b = shared.0.borrow();
        // The page command carries address bits 22:15 and 14:7; the write, the offset with its top bit.
        assert_eq!(b.chip.log[..2], [vec![0xFF, 0x04, 0x38], vec![0xD0, 0xAE, 0x01]]);
        assert_eq!((b.chip.get(0x21C50), b.chip.get(0x21C51)), (0xAE, 0x01));
    }
    shared.0.borrow_mut().chip.mem.insert(0x21C78, 0x5A);
    let mut out = [0u8; 2];
    n.read(0x21C78, &mut out).unwrap();
    assert_eq!(out, [0x5A, 0]);
    // A read is the offset without its top bit, a dummy byte, then the data.
    assert_eq!(shared.0.borrow().chip.log.last().unwrap(), &vec![0x78, 0, 0, 0]);
}

#[test]
fn the_trim_ids_name_the_chips_in_the_drivers_order() {
    // NT36525B's family as frost's driver finds it: 0x0B or 0x0C, then 25 65 03, is the NT36672A's map.
    assert_eq!(nvt::chip(&[0x0B, 0x12, 0x34, 0x25, 0x65, 0x03]).unwrap().name, "NT36672A");
    assert_eq!(nvt::chip(&[0x0C, 0, 0, 0x25, 0x65, 0x03]).unwrap().name, "NT36672A");
    // Any other first byte with 25 65 03 is the NT36525's (no CRC in hardware).
    assert_eq!(nvt::chip(&[0x01, 0, 0, 0x25, 0x65, 0x03]).unwrap().name, "NT36525");
    assert_eq!(nvt::chip(&[0x0D, 0, 0, 0x72, 0x66, 0x03]).unwrap().name, "NT36675");
    assert_eq!(nvt::chip(&[0x55, 0x00, 0x99, 0, 0, 0]).unwrap().name, "NT36772");
    assert!(nvt::chip(&[0; 6]).is_none());
    assert!(nvt::chip(&[0xFF; 6]).is_none());
    assert_eq!((nvt::NT36672A.hw_crc, nvt::NT36675.hw_crc, nvt::NT36525.hw_crc), (1, 2, 0));
    assert_eq!((nvt::NT36672A.event_buf, nvt::NT36672A.boot_rdy, nvt::NT36672A.bld_crc_en), (0x21C00, 0x3F10D, 0x3F30E));
}

#[test]
fn the_chip_is_identified_after_a_boot_loader_reset() {
    let shared = board([0x0B, 0xAA, 0xBB, 0x25, 0x65, 0x03], 1, 0x21C00);
    let (mut n, _) = nvt_on(&shared);
    n.eng_reset().unwrap();
    let (map, id) = n.identify().unwrap();
    assert_eq!((map.name, id), ("NT36672A", [0x0B, 0xAA, 0xBB, 0x25, 0x65, 0x03]));
    let b = shared.0.borrow();
    assert_eq!(b.chip.get(nvt::ENG_RST_ADDR), 0x5A);
    assert_eq!(b.chip.bootloader_resets, 1);
    // SPI_RD_FAST is turned off after the reset.
    assert!(b.chip.log.contains(&vec![0x80 | (0x3F310 & 0x7F) as u8, 0x00]));
    drop(b);
    let silent = board([0; 6], 1, 0x21C00);
    let (mut n, time) = nvt_on(&silent);
    assert_eq!(n.identify().err(), Some(nvt::Fault::Unknown([0; 6])));
    assert_eq!(silent.0.borrow().chip.bootloader_resets, 10);
    assert!(*time.borrow() >= 100);
}

#[test]
fn a_firmware_file_is_read_as_the_frost_driver_reads_it() {
    let s = synth(true);
    let image = fw::Image::parse(&s.bytes, 1).unwrap();
    assert_eq!((image.write_size, image.version, image.cascade, image.count), (3 * 4096, 0x16, false, 7));
    let kinds: Vec<fw::Kind> = image.parts().iter().map(|p| p.kind).collect();
    assert_eq!(kinds, vec![fw::Kind::Ilm, fw::Kind::Dlm, fw::Kind::Info(0), fw::Kind::Info(1), fw::Kind::Header, fw::Kind::Overlay(0), fw::Kind::Overlay(1)]);
    for (part, &(bin, sram, size)) in image.parts().iter().zip(&s.parts) { assert_eq!((part.bin, part.sram, part.size), (bin, sram, size)); }
    assert_eq!((image.parts()[0].crc, image.parts()[1].crc, image.parts()[2].crc, image.parts()[6].crc), (0x1CB7_815F, 0xF605_4BF5, 0xA000_0000, 0xB000_0001));
    // Without CRC in hardware each checksum is computed over size + 1 bytes and the size.
    let image = fw::Image::parse(&s.bytes, 0).unwrap();
    let p = image.parts()[0];
    let sum = s.bytes[p.bin as usize..=(p.bin + p.size) as usize].iter().fold(0u32, |a, &b| a.wrapping_add(b as u32)).wrapping_add(p.size);
    assert_eq!(p.crc, (!sum).wrapping_add(1));
    assert_eq!(image.payload(&p).len(), p.size as usize + 1);
}

#[test]
fn a_broken_firmware_file_is_refused() {
    let s = synth(true);
    let mut no_flag = s.bytes.clone();
    no_flag[3 * 4096 - 3..3 * 4096].copy_from_slice(b"XXX");
    assert_eq!(fw::Image::parse(&no_flag, 1).err(), Some(fw::BinError::NoEndFlag));
    let mut version = s.bytes.clone();
    version[2 * 4096 + 1] = 0;
    assert_eq!(fw::Image::parse(&version, 1).err(), Some(fw::BinError::Version(0x16, 0)));
    let mut range = s.bytes.clone();
    range[8..12].copy_from_slice(&0x10_0000u32.to_le_bytes());
    assert!(matches!(fw::Image::parse(&range, 1).err(), Some(fw::BinError::Range(0, _))));
    let mut many = s.bytes.clone();
    many[0..4].copy_from_slice(&0x1000u32.to_le_bytes());
    assert!(matches!(fw::Image::parse(&many, 1).err(), Some(fw::BinError::TooMany(_))));
    // "MOD" ends a file too.
    let mut module = s.bytes.clone();
    module[3 * 4096 - 3..3 * 4096].copy_from_slice(b"MOD");
    assert!(fw::Image::parse(&module, 1).is_ok());
}

#[test]
fn the_phones_firmware_file_when_it_is_here() {
    // Proprietary (AGENTS.md, section 3): scripts/proprietary.sh fetch puts it here; without it this test checks nothing.
    // scripts/host_tests.sh runs the tests from the repository's root.
    let Ok(bytes) = std::fs::read("proprietary/firmware/novatek/novatek_ts_fw_lv.bin") else { return };
    assert_eq!(bytes.len(), args::FIRMWARE_LV.bytes);
    assert_eq!(sha256::digest(&bytes), args::FIRMWARE_LV.sha256);
    let image = fw::Image::parse(&bytes, 1).unwrap();
    // 13 info sections (the header the last), two of them with a size, and four overlays (read from the file, 2026-12-12).
    assert_eq!((image.version, image.count, image.write_size, image.cascade), (0x16, 19, 0x1B000, false));
    assert_eq!(image.parts()[14].kind, fw::Kind::Header);
}

#[test]
fn the_firmware_is_written_and_started_with_crc_in_hardware() {
    let s = synth(true);
    let shared = board([0x0B, 0, 0, 0x25, 0x65, 0x03], 1, 0x21C00);
    expect_sram(&mut shared.0.borrow_mut().chip, &s);
    let (mut n, _) = nvt_on(&shared);
    let (map, _) = n.identify().unwrap();
    let image = fw::Image::parse(&s.bytes, map.hw_crc).unwrap();
    n.download(map, &image).unwrap();
    let info = n.info(map).unwrap();
    assert_eq!(info, nvt::Info { version: 0x16, x_num: 18, y_num: 32, x_max: 720, y_max: 1650, buttons: 0, kind: 1, pid: 0x8A25 });
    let b = shared.0.borrow();
    assert_eq!(b.chip.booted, 1);
    // The ILM's bank: its SRAM address (3 bytes), its length (2 bytes on this chip) and its golden CRC.
    let ilm = image.parts()[0];
    assert_eq!([b.chip.get(0x3F128), b.chip.get(0x3F129), b.chip.get(0x3F12A)], [ilm.sram as u8, (ilm.sram >> 8) as u8, (ilm.sram >> 16) as u8]);
    assert_eq!([b.chip.get(0x3F118), b.chip.get(0x3F119), b.chip.get(0x3F11A)], [ilm.size as u8, (ilm.size >> 8) as u8, 0]);
    assert_eq!(u32::from_le_bytes([b.chip.get(0x3F100), b.chip.get(0x3F101), b.chip.get(0x3F102), b.chip.get(0x3F103)]), ilm.crc);
    let dlm = image.parts()[1];
    assert_eq!(u32::from_le_bytes([b.chip.get(0x3F104), b.chip.get(0x3F105), b.chip.get(0x3F106), b.chip.get(0x3F107)]), dlm.crc);
}

#[test]
fn a_boot_that_does_not_come_is_tried_three_times() {
    let s = synth(true);
    let shared = board([0x0B, 0, 0, 0x25, 0x65, 0x03], 1, 0x21C00);
    shared.0.borrow_mut().chip.fail_boots = 2;
    let (mut n, _) = nvt_on(&shared);
    let (map, _) = n.identify().unwrap();
    let image = fw::Image::parse(&s.bytes, map.hw_crc).unwrap();
    n.download(map, &image).unwrap();
    assert_eq!(shared.0.borrow().chip.booted, 1);
    let shared = board([0x0B, 0, 0, 0x25, 0x65, 0x03], 1, 0x21C00);
    shared.0.borrow_mut().chip.fail_boots = 3;
    let (mut n, _) = nvt_on(&shared);
    assert_eq!(n.download(map, &image).err(), Some(nvt::Fault::ResetState(0)));
}

#[test]
fn without_crc_in_hardware_the_checksums_are_read_back() {
    let s = synth(false);
    let shared = board([0x01, 0, 0, 0x25, 0x65, 0x03], 0, 0x11A00);
    expect_sram(&mut shared.0.borrow_mut().chip, &s);
    let (mut n, _) = nvt_on(&shared);
    let (map, _) = n.identify().unwrap();
    assert_eq!(map.name, "NT36525");
    let image = fw::Image::parse(&s.bytes, 0).unwrap();
    // The chip's checksums at R_ILM_CHECKSUM, four bytes a partition; the third partition's wrong.
    {
        let mut b = shared.0.borrow_mut();
        for (i, p) in image.parts().iter().enumerate() {
            let crc = if i == 2 { p.crc ^ 1 } else { p.crc };
            for (k, byte) in crc.to_le_bytes().iter().enumerate() { b.chip.mem.insert(0x1BF00 + 4 * i as u32 + k as u32, *byte); }
        }
    }
    assert_eq!(n.download(map, &image).err(), Some(nvt::Fault::Checksum(2, image.parts()[2].crc, image.parts()[2].crc ^ 1)));
    {
        let mut b = shared.0.borrow_mut();
        for (k, byte) in image.parts()[2].crc.to_le_bytes().iter().enumerate() { b.chip.mem.insert(0x1BF00 + 8 + k as u32, *byte); }
    }
    n.download(map, &image).unwrap();
    let b = shared.0.borrow();
    // BOOT_RDY set then cleared, POR_CD 0xA0.
    assert_eq!((b.chip.get(0x1F141), b.chip.get(0x1F61C)), (0, 0xA0));
}

fn report_with(slots: &[(u8, u8, u16, u16, u8, u8)]) -> [u8; report::BYTES] {
    let mut r = [0u8; report::BYTES];
    for &(slot, state_id, x, y, w, p) in slots {
        let at = 6 * slot as usize;
        r[at] = state_id;
        r[at + 1] = (x >> 4) as u8;
        r[at + 2] = (y >> 4) as u8;
        r[at + 3] = ((x & 0xF) << 4 | (y & 0xF)) as u8;
        r[at + 4] = w;
        r[at + 5] = p;
    }
    r[report::BYTES - 1] = report::checksum(&r);
    r
}

#[test]
fn a_report_gives_its_fingers() {
    // ID 1 entering at (719, 1649), ID 3 moving at (100, 200), ID 2 leaving (state 3): two fingers.
    let r = report_with(&[(0, 1 << 3 | 1, 719, 1649, 9, 40), (1, 3 << 3 | 2, 100, 200, 0, 0), (2, 2 << 3 | 3, 5, 5, 1, 1)]);
    let report::Report::Fingers(f, n) = report::parse(&r, 720, 1650) else { panic!() };
    assert_eq!(n, 2);
    assert_eq!(f[0], report::Finger { id: 1, x: 719, y: 1649, width: 9, pressure: 40 });
    // A zero width or pressure reads as one.
    assert_eq!(f[1], report::Finger { id: 3, x: 100, y: 200, width: 1, pressure: 1 });
    // The first two slots' pressure takes its high byte from 62 and 63, up to 1000.
    let mut r = report_with(&[(0, 1 << 3 | 1, 10, 10, 1, 0xF4)]);
    r[62] = 0x01;
    r[64] = report::checksum(&r);
    let report::Report::Fingers(f, _) = report::parse(&r, 720, 1650) else { panic!() };
    assert_eq!(f[0].pressure, 500);
    r[62] = 0x10;
    r[64] = report::checksum(&r);
    let report::Report::Fingers(f, _) = report::parse(&r, 720, 1650) else { panic!() };
    assert_eq!(f[0].pressure, 1000);
    // Past the panel's points, or an ID of 0 or above 10: dropped.
    let r = report_with(&[(0, 1 << 3 | 1, 721, 10, 1, 1), (1, 0 << 3 | 1, 10, 10, 1, 1), (2, 11 << 3 | 1, 10, 10, 1, 1)]);
    assert_eq!(report::parse(&r, 720, 1650), report::Report::Fingers([report::Finger::default(); 10], 0));
}

#[test]
fn broken_and_special_reports() {
    let mut r = report_with(&[(0, 1 << 3 | 1, 10, 10, 1, 1)]);
    r[64] ^= 0x55;
    assert!(matches!(report::parse(&r, 720, 1650), report::Report::Checksum(_, _)));
    let mut r = [0u8; report::BYTES];
    r[..6].fill(0x77);
    assert_eq!(report::parse(&r, 720, 1650), report::Report::Handshake);
    r[..6].copy_from_slice(&[0xFD, 0xFE, 0xFD, 0xFD, 0xFE, 0xFE]);
    assert_eq!(report::parse(&r, 720, 1650), report::Report::Watchdog);
    // An empty buffer (all zeros) is a report of no finger.
    assert_eq!(report::parse(&[0; report::BYTES], 720, 1650), report::Report::Fingers([report::Finger::default(); 10], 0));
}

fn finger(id: u8, x: u16, y: u16) -> report::Finger { report::Finger { id, x, y, width: 1, pressure: 1 } }

#[test]
fn the_pointer_follows_the_first_finger_and_lets_go() {
    let mut p = report::Pointer::new(720, 1650, abi::POINTER_SCALE);
    let mut moves = vec![];
    let feed = |p: &mut report::Pointer, f: &[report::Finger]| { let mut out = vec![]; p.feed(f, &mut |m| out.push(m)); out };
    // The corners map to the screen's.
    moves.extend(feed(&mut p, &[finger(2, 0, 0)]));
    moves.extend(feed(&mut p, &[finger(2, 0, 0)])); // unchanged: nothing
    moves.extend(feed(&mut p, &[finger(2, 719, 1649), finger(1, 5, 5)])); // the followed finger moves; another comes
    moves.extend(feed(&mut p, &[finger(1, 5, 5)])); // the followed finger is lifted
    moves.extend(feed(&mut p, &[finger(1, 360, 825)])); // the other is followed now
    moves.extend(feed(&mut p, &[]));
    assert_eq!(moves, vec![
        report::Move { x: 0, y: 0, pressed: true },
        report::Move { x: 4095, y: 4095, pressed: true },
        report::Move { x: 4095, y: 4095, pressed: false },
        report::Move { x: 2050, y: 2048, pressed: true },
        report::Move { x: 2050, y: 2048, pressed: false },
    ]);
    assert!(!p.down());
    // The first of several fingers down together is the lowest ID.
    let out = feed(&mut p, &[finger(4, 100, 100), finger(3, 700, 1600)]);
    assert_eq!(out, vec![report::Move { x: 3986, y: 3973, pressed: true }]);
}

#[test]
fn a_move_is_a_tablets_absolute_event() {
    let word = abi::pointer_absolute(abi::POINTER_LEFT, 4095, 0, 0);
    assert_eq!(abi::pointer_absolute_fields(word), Some((abi::POINTER_LEFT, 4095, 0, 0)));
    assert_eq!(abi::event_key(word), abi::KEY_POINTER);
    let up = abi::pointer_absolute(0, 2050, 2048, 0);
    assert_eq!(abi::pointer_absolute_fields(up), Some((0, 2050, 2048, 0)));
}

#[test]
fn inits_arguments() {
    let a = args::args("novatek,NVT-ts-spi");
    assert_eq!(a, args::Args { compatible: args::COMPATIBLE, clock_hz: None, spi_hz: 10_000_000, cs: 65, irq: 9, width: 720, height: 1650, swrst: 0x3F0FE, rd_fast: 0x3F310, lv: true });
    let a = args::args("novatek,NVT-ts-spi clock=50000000 spi-hz=6000000 cs=3 irq=0x20 width=1080 height=2400 swrst=0x1F0FE rd-fast=0 firmware=std");
    assert_eq!((a.clock_hz, a.spi_hz, a.cs, a.irq, a.width, a.height, a.swrst, a.rd_fast, a.lv), (Some(50_000_000), 6_000_000, 3, 32, 1080, 2400, 0x1F0FE, 0, false));
    let a = args::args("novatek,NVT-ts-spi clock=12 spi-hz=99000000 cs=200 swrst=0 width=1");
    assert_eq!((a.clock_hz, a.spi_hz, a.cs, a.swrst, a.width), (None, 10_000_000, 65, 0x3F0FE, 720));
}

#[test]
fn the_pinned_firmware_is_the_one_frosts_driver_asks_for() {
    let hex = |d: &[u8; 32]| d.iter().map(|b| format!("{:02x}", b)).collect::<String>();
    // SHA-256 of system/etc/firmware/novatek_ts_fw_lv.bin and novatek_ts_fw.bin in MIUI V13.0.17.0.RGFRUXM's vendor_boot.
    assert_eq!(hex(&args::FIRMWARE_LV.sha256), "7eee0b71d8733fc84d1ae7a4385b401711e09337410c688af21b07de1375b08e");
    assert_eq!(hex(&args::FIRMWARE_STD.sha256), "6bca0caa5a345f783672a05367549a4d4c5df1ec1eadd7fbfb12202d64f47159");
    assert_eq!((args::FIRMWARE_LV.name, args::FIRMWARE_LV.bytes), ("novatek_ts_fw_lv.bin", 118_784));
}

#[test]
fn frost_panel_observation_is_bounded_masked_and_read_only() {
    let shared = board([0; 6], 1, 0x21C00);
    let mut s = ssi::Ssi::start(Bus(shared.clone()), 80_000_000, 10_000_000, 65).unwrap();
    let mut step = 0;
    {
        let mut b = shared.0.borrow_mut();
        b.ddr[1] = 0xffff;
        b.ddr[4] = 0xffef;
        b.dr[1] = 0xf7ff;
        b.dr[4] = 0xffdf;
        b.ext[0] = 1 << 27;
        b.ext[2] = 1 << 4;
    }
    let snapshot = || {
        let b = shared.0.borrow();
        (b.ddr, b.dr, b.ext, b.ssi.clone())
    };
    let before = snapshot();
    assert_eq!(s.panel_lines(2200, &mut step), Some([5, 2, 3]));
    assert_eq!(s.panel_lines(7999, &mut step), None);
    assert_eq!(s.panel_lines(8000, &mut step), Some([5, 2, 3]));
    assert_eq!(s.panel_lines(33000, &mut step), Some([5, 2, 3]));
    assert_eq!(s.panel_lines(33001, &mut step), None);
    assert_eq!(s.panel_lines(45000, &mut step), Some([5, 2, 3]));
    assert_eq!(s.panel_lines(usize::MAX, &mut step), None);
    assert_eq!(snapshot(), before);
}

#[path = "../nvt_ts/src/usb_id.rs"]
mod usb_id;

#[test]
fn usb_id_is_optional_and_requires_the_paired_panel_and_full_mapping() {
    use usb_id::Observer;
    for (selected, lv, cs, irq, span) in [
        (None, true, 65, 9, 4096), (Some("gpio61x"), true, 65, 9, 4096),
        (Some("gpio61"), false, 65, 9, 4096), (Some("gpio61"), true, 61, 9, 4096),
        (Some("gpio61"), true, 65, 61, 4096), (Some("gpio61"), true, 65, 9, 0x87),
    ] {
        assert!(Observer::start(selected, lv, cs, irq, span, 0).is_none());
    }
}

#[test]
fn usb_id_observes_only_stable_input_transitions_without_driving_the_port() {
    use usb_id::{Observer, Signal::*};
    let mut o = Observer::start(Some("gpio61"), true, 65, 9, 0x88, 500).unwrap();
    let hw = board([0; 6], 0, 0);
    let (mut nvt, _) = nvt_on(&hw);
    let bus = &mut nvt.spi.0.bus;
    let before = { let b = hw.0.borrow(); (b.dr, b.ddr, b.selects) };
    hw.0.borrow_mut().ext[1] = 1 << 29;
    assert_eq!(o.sample(500, bus), None);
    assert_eq!(o.poll(599, |_| panic!("early read")), None);
    assert_eq!(o.sample(600, bus), None);
    assert_eq!(o.sample(700, bus), Some(High));
    hw.0.borrow_mut().ext[1] = 1 << 28;
    assert_eq!(o.sample(800, bus), None);
    hw.0.borrow_mut().ext[1] = 1 << 29;
    for t in [900, 1000, 1100] { assert_eq!(o.sample(t, bus), None); }
    hw.0.borrow_mut().ext[1] = 1 << 30;
    for t in [1200, 1300, 1600, 1700] { assert_eq!(o.sample(t, bus), None); }
    assert_eq!(o.sample(1800, bus), Some(Low));
    let b = hw.0.borrow();
    assert_eq!((b.dr, b.ddr, b.selects), before);
}

#[test]
fn usb_id_direction_invalid_reads_and_bounds() {
    use usb_id::{Observer, Signal::*};
    let mut o = Observer::start(Some("gpio61"), true, 65, 9, 4096, 0).unwrap();
    for (n, expected) in [Output, Unstable, Low, Unstable].into_iter().enumerate() {
        for i in 0..3 {
            let mut accesses = Vec::new();
            let s = o.poll(300*n+100*i, |offset| {
                accesses.push(offset);
                match (n, accesses.len()) {
                    (0, 1 | 3) | (1, 3) => 1 << 13, (3, 2) => u32::MAX, _ => 0,
                }
            });
            assert_eq!(accesses, [0x4c, 0x84, 0x4c]);
            assert_eq!(s, (i == 2).then_some(expected));
        }
    }
    assert_eq!(o.poll(1_200_000, |_| panic!("outside window")), None);
    let mut o = Observer::start(Some("gpio61"), true, 65, 9, 4096, 0).unwrap();
    for i in 0..96 {
        assert_eq!(o.poll(100*i, |at| if at == 0x84 && i/3%2 == 1 { 1<<29 } else { 0 }).is_some(), i%3 == 2);
    }
    assert_eq!(o.poll(9600, |_| panic!("report cap reached")), None);
}

#[test]
fn gpio61_reports_a_quiet_input_and_counts_raw_samples_without_polling_twice() {
    use usb_id::{Observer, Signal, Summary};
    let mut o = Observer::start(Some("gpio61"), true, 65, 9, 4096, 100).unwrap();
    for i in 0..300 {
        let t = 100 + i * 100;
        assert_eq!(o.poll(t, |r| if r == 0x84 { 1 << 29 } else { 0 }), (i == 2).then_some(Signal::High));
        assert_eq!(o.summary(t), None);
        assert_eq!(o.poll(t + 99, |_| panic!("duplicate read")), None);
    }
    assert_eq!(o.summary(30_100), Some(Summary { elapsed_ms: 30_000, high: 300, ..Summary::default() }));
    for (i, value) in [0, 1 << 13, u32::MAX].into_iter().enumerate() {
        assert_eq!(o.poll(30_200 + i * 100, |_| value), None);
    }
    assert_eq!(o.summary(60_100), Some(Summary { elapsed_ms: 30_000, low: 1, output: 1, unstable: 1,
        gaps: 1, ..Summary::default() }));
    assert_eq!(o.summary(60_100), None);
}

#[test]
fn gpio61_reports_the_end_once_for_either_limit_even_without_a_transition() {
    use usb_id::{Observer, Summary};
    let mut o = Observer::start(Some("gpio61"), true, 65, 9, 4096, 0).unwrap();
    assert_eq!(o.summary(1_200_000), Some(Summary { elapsed_ms: 1_200_000, finished: true, ..Summary::default() }));
    assert_eq!(o.summary(1_300_000), None);
    assert_eq!(o.poll(1_300_000, |_| panic!("expired")), None);
    let mut o = Observer::start(Some("gpio61"), true, 65, 9, 4096, 0).unwrap();
    for i in 0..96 {
        o.poll(100 * i, |at| if at == 0x84 && i / 3 % 2 == 1 { 1 << 29 } else { 0 });
    }
    assert_eq!(o.summary(9500), Some(Summary { elapsed_ms: 9500, finished: true, low: 48, high: 48, ..Summary::default() }));
    assert_eq!(o.summary(1_200_000), None);
    assert_eq!(o.poll(9600, |_| panic!("past cap")), None);
}

#[test]
fn gpio61_does_not_hide_a_stall_at_the_time_limit() {
    use usb_id::{Observer, Summary};
    let mut o = Observer::start(Some("gpio61"), true, 65, 9, 4096, 0).unwrap();
    for t in [0, 100, 200] { o.poll(t, |_| 0); }
    assert_eq!(o.poll(1_200_000, |_| panic!("expired")), None);
    assert_eq!(o.summary(1_200_000), Some(Summary { elapsed_ms: 1_200_000,
        finished: true, low: 3, gaps: 1, ..Summary::default() }));
    assert_eq!(o.summary(1_200_001), None);
}

#[test]
fn gpio61_distinguishes_a_missed_period_from_a_normal_final_tick() {
    use usb_id::Observer;
    for (last, gaps) in [(1_199_900, 1), (1_199_800, 2)] {
        let mut o = Observer::start(Some("gpio61"), true, 65, 9, 4096, 0).unwrap();
        o.poll(last, |_| 0);
        assert_eq!(o.summary(1_200_000).unwrap().gaps, gaps);
    }
}
