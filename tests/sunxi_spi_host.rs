//! sunxi_spi and spi_nor (100004-MOB-0035) against a model of the Allwinner SPI controller as the H3 and H6 manuals and
//! Linux's spi-sun6i.c describe it (a 64-byte FIFO each way, bursts started by XCH, the chip select held by hand) with a
//! 25-series NOR flash on chip select 0. Then the badges init gives the clients: a flash-read badge sends no program,
//! erase or write-enable command, and a refused request touches no register. The model is written from the manuals,
//! Linux and the JEDEC standards, not from a board (MC-12.1).
#![allow(dead_code)]
#[path = "../common/sunxi_spi_clients.rs"]
mod sunxi_spi_clients;
#[path = "../sunxi_spi/src/serve.rs"]
mod serve;
#[path = "../sunxi_spi/src/spi.rs"]
mod spi;
#[path = "../spi_nor/src/nor.rs"]
mod nor;

use serve::Error;
use spi::{Fault, Spi};
use sunxi_spi_clients as clients;

// The registers and bits as the manuals give them, apart from the driver's constants.
const GCR: usize = 0x04;
const TCR: usize = 0x08;
const ISR: usize = 0x14;
const FCR: usize = 0x18;
const FSR: usize = 0x1C;
const CCR: usize = 0x24;
const MBC: usize = 0x30;
const MTC: usize = 0x34;
const BCC: usize = 0x38;
const TXD: usize = 0x200;
const RXD: usize = 0x300;

/// A 25-series NOR flash: commands decoded from the first byte after its chip select falls.
struct Flash { memory: Vec<u8>, id: [u8; 3], selected: bool, command: Vec<u8>, commands: Vec<Vec<u8>>, status: u8 }
impl Flash {
    fn new() -> Self {
        let mut memory = vec![0xFFu8; 16 << 20];
        for (i, b) in memory.iter_mut().take(32 * 1024).enumerate() { *b = (i * 7 + i / 256) as u8; }
        Flash { memory, id: [0x5E, 0x40, 0x18], selected: false, command: vec![], commands: vec![], status: 0 }
    }
    fn select(&mut self, low: bool) {
        if low && !self.selected { self.command.clear(); }
        if !low && self.selected { self.commands.push(std::mem::take(&mut self.command)); }
        self.selected = low;
    }
    // One byte in, one byte out, while selected.
    fn exchange(&mut self, byte: u8) -> u8 {
        if !self.selected { return 0xFF; }
        self.command.push(byte);
        let at = self.command.len() - 1;
        match self.command[0] {
            0x9F => self.id.get(at.wrapping_sub(1)).copied().unwrap_or(0),
            0x05 if at >= 1 => self.status,
            0x5A if at >= 5 => b"SFDP\x06\x01\x01\xFF".get(at - 5).copied().unwrap_or(0xFF),
            0x03 if at >= 4 => { let a = (self.command[1] as usize) << 16 | (self.command[2] as usize) << 8 | self.command[3] as usize; self.memory[(a + at - 4) % self.memory.len()] }
            _ => 0xFF,
        }
    }
}

struct Model {
    gcr: u32, tcr: u32, isr: u32, ccr: u32, mbc: u32, mtc: u32, bcc: u32,
    tx: Vec<u8>, rx: std::collections::VecDeque<u8>,
    flash: Flash,
    touched: usize,
    hang: bool,
    drop_one: bool,
    clock: u64,
    at: usize,
}
impl Model {
    fn new(at: usize) -> Self { Model { gcr: 0, tcr: 0, isr: 0, ccr: 0, mbc: 0, mtc: 0, bcc: 0, tx: vec![], rx: Default::default(), flash: Flash::new(), touched: 0, hang: false, drop_one: false, clock: 0, at } }
    // The chip select's line: low when driven by hand at level 0 on chip select 0.
    fn line(&mut self) { let low = self.tcr & (1 << 6) != 0 && (self.tcr >> 4) & 3 == 0 && self.tcr & (1 << 7) == 0; self.flash.select(low); }
}
impl spi::Regs for Model {
    fn read(&mut self, offset: usize) -> u32 {
        self.touched += 1;
        match offset - self.at { GCR => self.gcr, TCR => self.tcr, ISR => self.isr, CCR => self.ccr, FSR => (self.rx.len() as u32) | (self.tx.len() as u32) << 16, _ => 0 }
    }
    fn write(&mut self, offset: usize, v: u32) {
        self.touched += 1;
        match offset - self.at {
            GCR => self.gcr = v & !(1 << 31),
            TCR => {
                self.tcr = v & !(1 << 31);
                self.line();
                if v & (1 << 31) != 0 && !self.hang {
                    assert_eq!((self.mbc, self.mtc, self.bcc & 0xFF_FFFF), (self.tx.len() as u32, self.tx.len() as u32, self.tx.len() as u32), "the counts are the burst's");
                    assert!(self.tx.len() <= 64);
                    for b in std::mem::take(&mut self.tx) { let r = self.flash.exchange(b); self.rx.push_back(r); }
                    if self.drop_one { self.rx.pop_back(); }
                    self.isr |= 1 << 12;
                }
            }
            ISR => self.isr &= !v,
            FCR => { if v & (1 << 31) != 0 { self.tx.clear(); } if v & (1 << 15) != 0 { self.rx.clear(); } }
            CCR => self.ccr = v,
            MBC => self.mbc = v,
            MTC => self.mtc = v,
            BCC => self.bcc = v,
            _ => {}
        }
    }
    fn read8(&mut self, offset: usize) -> u8 { self.touched += 1; assert_eq!(offset - self.at, RXD); self.rx.pop_front().unwrap_or(0) }
    fn write8(&mut self, offset: usize, v: u8) { self.touched += 1; assert_eq!(offset - self.at, TXD); assert!(self.tx.len() < 64, "the FIFO overflows"); self.tx.push(v); }
    fn now_ns(&mut self) -> u64 { self.clock += 1_000; self.clock }
}

const BUS: u64 = clients::H616_SPI0;
fn bus() -> Spi<Model> { Spi::new(Model::new(0), 0, 1_000_000) }

struct Via<'a>(&'a mut Spi<Model>, u16);
impl nor::Bus for Via<'_> {
    type Error = Error;
    fn transfer(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Error> {
        let mut out = [0u8; serve::READ_MAX];
        let n = serve::transfer(self.0, BUS, self.1, write, read.len(), &mut out)?;
        read.copy_from_slice(&out[..n]);
        Ok(())
    }
}

#[test]
fn reset_makes_a_master_at_one_megahertz_with_its_chip_select_up() {
    let s = bus();
    assert_eq!(s.regs.gcr & 0x83, 0x83, "enabled, master, transmit pause");
    assert_eq!((s.regs.ccr, s.hz), (1 << 12 | 11, 1_000_000), "24 MHz / (2 * 12)");
    assert!(s.regs.tcr & (1 << 6) != 0 && s.regs.tcr & (1 << 7) != 0, "held high by hand");
    assert!(!s.regs.flash.selected);
    assert_eq!(spi::rate(spi::divider(400_000)), 400_000);
    assert_eq!(spi::rate(spi::divider(350_000)), 342_857);
    assert_eq!(spi::rate(spi::divider(12_000_000)), 12_000_000);
}

#[test]
fn the_flash_is_read_through_a_flash_read_badge() {
    let mut s = bus();
    let mut via = Via(&mut s, clients::BADGE_NOR);
    assert_eq!(nor::jedec(&mut via), Ok([0x5E, 0x40, 0x18]));
    assert_eq!(nor::maker(0x5E), Some("ZBIT"));
    assert_eq!(nor::capacity([0x5E, 0x40, 0x18]), Some(16 << 20));
    assert_eq!(&nor::sfdp(&mut via).unwrap()[..4], b"SFDP");
    assert_eq!(nor::status(&mut via), Ok(0));
    let mut first = vec![0u8; 16 * 1024];
    nor::read(&mut via, 0, &mut first).unwrap();
    assert_eq!(first[..], s.regs.flash.memory[..16 * 1024]);
    // Each transaction its own chip-select low; the reads in 4 KiB transactions of 64-byte bursts.
    let c = &s.regs.flash.commands;
    assert_eq!(c.len(), 3 + 4);
    assert_eq!((c[0].len(), c[3][..4].to_vec(), c[3].len(), c[6][..4].to_vec()), (4, vec![0x03, 0, 0, 0], 4 + 4096, vec![0x03, 0, 0x30, 0]));
    assert!(!s.regs.flash.selected);
}

#[test]
fn a_read_that_crosses_bursts_keeps_its_bytes_in_order() {
    let mut s = bus();
    let mut out = [0u8; serve::READ_MAX];
    for (address, len) in [(0x123usize, 1usize), (0x200, 60), (0x200, 61), (0x2FF, 200), (0x1000, 4096)] {
        let n = serve::transfer(&mut s, BUS, clients::BADGE_NOR, &[0x03, (address >> 16) as u8, (address >> 8) as u8, address as u8], len, &mut out).unwrap();
        assert_eq!(out[..n], s.regs.flash.memory[address..address + len], "{address:#x}+{len}");
    }
}

#[test]
fn a_flash_read_badge_sends_no_other_command() {
    let mut s = bus();
    let mut out = [0u8; serve::READ_MAX];
    // Write enable, page program, sector, block and chip erase, write status, write disable, reset, deep power down.
    for command in [0x06u8, 0x02, 0x20, 0x52, 0xD8, 0xC7, 0x60, 0x01, 0x04, 0x66, 0x99, 0xB9] {
        let before = s.regs.touched;
        assert_eq!(serve::transfer(&mut s, BUS, clients::BADGE_NOR, &[command, 0, 0, 0], 0, &mut out), Err(Error::Denied), "{command:#04x}");
        assert_eq!(s.regs.touched, before, "a register touched for {command:#04x}");
    }
    // A read command with more than its address and dummy byte; another badge; another bus.
    assert_eq!(serve::transfer(&mut s, BUS, clients::BADGE_NOR, &[0x03, 0, 0, 0, 0, 0], 1, &mut out), Err(Error::Denied));
    for badge in [0u16, 2, u16::MAX] { assert_eq!(serve::transfer(&mut s, BUS, badge, &[0x9F], 3, &mut out), Err(Error::Denied)); }
    assert_eq!(serve::transfer(&mut s, 0x01C6_8000, clients::BADGE_NOR, &[0x9F], 3, &mut out), Err(Error::Denied));
    assert_eq!(serve::transfer(&mut s, BUS, clients::BADGE_NOR, &[], 0, &mut out), Err(Error::Invalid));
    assert_eq!(serve::transfer(&mut s, BUS, clients::BADGE_NOR, &[0x03; 17], 0, &mut out), Err(Error::Invalid));
    assert!(s.regs.flash.commands.is_empty(), "nothing reached the chip");
    assert!(s.regs.flash.memory[..16].iter().zip(Flash::new().memory.iter()).all(|(a, b)| a == b));
}

#[test]
fn a_burst_that_never_ends_times_out_and_leaves_the_chip_deselected() {
    let mut s = bus();
    s.regs.hang = true;
    let mut out = [0u8; serve::READ_MAX];
    assert_eq!(serve::transfer(&mut s, BUS, clients::BADGE_NOR, &[0x9F], 3, &mut out), Err(Error::Timeout));
    assert!(!s.regs.flash.selected);
    s.regs.hang = false;
    s.regs.drop_one = true;
    assert_eq!(s.transfer(0, &[0x9F], &mut [0u8; 3]), Err(Fault::Count(3)));
    assert!(!s.regs.flash.selected);
    s.regs.drop_one = false;
    let mut id = [0u8; 3];
    s.transfer(0, &[0x9F], &mut id).unwrap();
    assert_eq!(id, [0x5E, 0x40, 0x18], "the bus works again");
}

#[test]
fn the_flash_read_shape() {
    use clients::{shape, Access::*};
    for c in clients::FLASH_READS { assert!(shape(FlashRead, &[c])); }
    assert!(shape(FlashRead, &[0x0B, 0, 0, 0, 0]) && !shape(FlashRead, &[0x0B, 0, 0, 0, 0, 0]));
    assert!(!shape(FlashRead, &[]));
    assert!(shape(Any, &[0x06]) && shape(Any, &[]));
}
