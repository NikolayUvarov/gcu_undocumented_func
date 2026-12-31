//! Host tests of `i2c_hid` (100006-DRV-0159): the Intel LPSS function's reset, transfers of any length on a register
//! model of the DesignWare I2C block (FIFO depths, a bus slower than the CPU, a master that sends STOP when its FIFO
//! runs empty), HID over I2C (descriptor, commands, input reads) against a device model, a synthesised Windows touch
//! screen report descriptor read into contacts, and the contacts as the pointer on UN-F9B's portrait panel.
//! Models and synthesised bytes are not the machine's evidence (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/hid.rs"]
mod hid;
#[path = "../jr510_accel/src/dw_i2c.rs"]
mod dw_i2c;
#[path = "../i2c_hid/src/xfer.rs"]
mod xfer;
#[path = "../i2c_hid/src/proto.rs"]
mod proto;
#[path = "../i2c_hid/src/lpss.rs"]
mod lpss;
#[path = "../i2c_hid/src/args.rs"]
mod args;

use std::collections::{HashMap, VecDeque};

use abi::{pointer_absolute_fields, POINTER_LEFT, POINTER_SCALE};
use dw_i2c::*;
use hid::{Contact, Orientation, Touch, TouchPointer, CONTACTS};
use proto::{Descriptor, Input};

// ---- A HID-over-I2C device ------------------------------------------------------------------------------------------

const ADDRESS: u8 = 0x14;
const HID_REGISTER: u16 = 0x0001;
const REPORT_REGISTER: u16 = 0x0002;
const INPUT_REGISTER: u16 = 0x0003;
const COMMAND_REGISTER: u16 = 0x0005;
const DATA_REGISTER: u16 = 0x0006;
const MAX_INPUT: u16 = 64;

struct Device {
    address: u8,
    descriptor: [u8; 30],
    report_descriptor: Vec<u8>,
    inputs: VecDeque<Vec<u8>>,
    powered: Option<u8>,
    reset_pending: bool,
    resets: u32,
    features: Vec<(u8, Vec<u8>)>,
    written: Vec<u8>,
    source: Option<Vec<u8>>,
    cursor: usize,
}

impl Device {
    fn new(report_descriptor: Vec<u8>) -> Self {
        let mut d = [0u8; 30];
        let words = [30u16, 0x0100, report_descriptor.len() as u16, REPORT_REGISTER, INPUT_REGISTER, MAX_INPUT, 0x0004, 0, COMMAND_REGISTER, DATA_REGISTER, 0x27C6, 0x0111, 0x0100];
        for (n, w) in words.iter().enumerate() { d[2 * n..2 * n + 2].copy_from_slice(&w.to_le_bytes()); }
        Device { address: ADDRESS, descriptor: d, report_descriptor, inputs: VecDeque::new(), powered: None, reset_pending: false, resets: 0, features: Vec::new(), written: Vec::new(), source: None, cursor: 0 }
    }

    fn queue(&mut self, report: &[u8]) {
        let mut framed = ((report.len() + 2) as u16).to_le_bytes().to_vec();
        framed.extend_from_slice(report);
        self.inputs.push_back(framed);
    }

    fn start(&mut self) { self.written.clear(); self.source = None; self.cursor = 0; }
    fn write(&mut self, byte: u8) { self.written.push(byte); }

    fn read(&mut self) -> u8 {
        if self.source.is_none() {
            let w = &self.written;
            let register = |at: usize| u16::from_le_bytes([w[at], w[at + 1]]);
            let source = if w.is_empty() {
                if std::mem::take(&mut self.reset_pending) { vec![0, 0] } else { self.inputs.pop_front().unwrap_or_else(|| vec![0, 0]) }
            } else if register(0) == HID_REGISTER {
                self.descriptor.to_vec()
            } else if register(0) == REPORT_REGISTER {
                self.report_descriptor.clone()
            } else if register(0) == COMMAND_REGISTER && w.get(3) == Some(&proto::OPCODE_GET_REPORT) {
                let id = w[2] & 0x0F;
                let payload = self.features.iter().rev().find(|f| f.0 == id).map_or(vec![0, 0], |f| f.1.clone());
                let mut out = ((payload.len() + 3) as u16).to_le_bytes().to_vec();
                out.push(id);
                out.extend(payload);
                out
            } else {
                vec![0xFF; 4]
            };
            self.source = Some(source);
        }
        let byte = self.source.as_ref().unwrap().get(self.cursor).copied().unwrap_or(0);
        self.cursor += 1;
        byte
    }

    // A message that only wrote: a command.
    fn stop(&mut self) {
        if self.source.is_some() || self.written.len() < 4 { return; }
        let w = self.written.clone();
        if u16::from_le_bytes([w[0], w[1]]) != COMMAND_REGISTER { return; }
        match w[3] {
            proto::OPCODE_SET_POWER => self.powered = Some(w[2] & 3),
            proto::OPCODE_RESET => { self.reset_pending = true; self.resets += 1; self.inputs.clear(); }
            proto::OPCODE_SET_REPORT => {
                let id = w[2] & 0x0F;
                let length = u16::from_le_bytes([w[6], w[7]]) as usize;
                assert_eq!(u16::from_le_bytes([w[4], w[5]]), DATA_REGISTER, "SET_REPORT names the data register");
                assert_eq!(w[8], id, "the report's ID after its length");
                assert_eq!(length, w.len() - 6, "the length counts itself, the ID and the bytes");
                self.features.push((id, w[9..].to_vec()));
            }
            other => panic!("opcode {other:#x}"),
        }
    }
}

// ---- The DesignWare block and the LPSS private registers ------------------------------------------------------------

struct Model {
    regs: HashMap<usize, u32>,
    enabled: bool,
    tar: u8,
    tx: VecDeque<u32>,
    rx: VecDeque<u8>,
    depths: (usize, usize),
    /// Register reads per command the bus carries out: a bus slower than the CPU.
    ticks_per_command: u32,
    ticks: u32,
    /// IC_EMPTYFIFO_HOLD_MASTER_EN: without it the master sends STOP when its TX FIFO runs empty mid-message.
    hold_master: bool,
    in_message: bool,
    reading: bool,
    abort_source: u32,
    emptied_mid_message: u32,
    resets_written: Vec<u32>,
    device: Device,
    decoding: bool,
}

impl Model {
    fn new(device: Device) -> Self {
        Model { regs: HashMap::new(), enabled: false, tar: 0, tx: VecDeque::new(), rx: VecDeque::new(), depths: (64, 64), ticks_per_command: 4, ticks: 0,
            hold_master: false, in_message: false, reading: false, abort_source: 0, emptied_mid_message: 0, resets_written: Vec::new(), device, decoding: true }
    }

    fn end_message(&mut self) { if self.in_message { self.in_message = false; self.reading = false; self.device.stop(); } }

    fn step(&mut self) {
        let Some(command) = self.tx.pop_front() else { return };
        if self.abort_source != 0 { self.tx.clear(); return; }
        if !self.in_message {
            if self.tar != self.device.address { self.abort_source = ABRT_7B_ADDR_NOACK; self.tx.clear(); return; }
            self.in_message = true;
            self.reading = false;
            self.device.start();
        }
        if command & CMD_READ != 0 {
            assert!(self.rx.len() < self.depths.1, "RX FIFO overrun");
            if !self.reading && !self.device.written.is_empty() { assert!(command & CMD_RESTART != 0, "the first read after writes starts again"); }
            self.reading = true;
            let byte = self.device.read();
            self.rx.push_back(byte);
        } else {
            assert!(!self.reading, "a write after reads in one message");
            self.device.write(command as u8);
        }
        if command & CMD_STOP != 0 { self.end_message(); }
        else if self.tx.is_empty() {
            self.emptied_mid_message += 1;
            if !self.hold_master { self.end_message(); }
        }
    }

    fn tick(&mut self) {
        self.ticks += 1;
        if self.ticks % self.ticks_per_command == 0 { self.step(); }
    }
}

impl RegBus for Model {
    fn read(&mut self, offset: usize) -> u32 {
        if !self.decoding { return u32::MAX; }
        self.tick();
        match offset {
            IC_COMP_TYPE => DW_COMP_TYPE,
            IC_COMP_VERSION => 0x3230_312A,
            IC_COMP_PARAM_1 => ((self.depths.0 as u32 - 1) << 16) | ((self.depths.1 as u32 - 1) << 8) | 0xEE,
            IC_ENABLE_STATUS => self.enabled as u32,
            IC_TXFLR => self.tx.len() as u32,
            IC_RXFLR => self.rx.len() as u32,
            IC_DATA_CMD => self.rx.pop_front().expect("a read of an empty RX FIFO") as u32,
            IC_STATUS => {
                let busy = self.in_message || !self.tx.is_empty();
                (busy as u32) * (STS_ACTIVITY | STS_MST_ACTIVITY) | ((self.tx.len() < self.depths.0) as u32) * STS_TFNF
                    | (self.tx.is_empty() as u32) * STS_TFE | (!self.rx.is_empty() as u32) * STS_RFNE
            }
            IC_RAW_INTR_STAT => if self.abort_source != 0 { RAW_TX_ABRT } else { 0 },
            IC_TX_ABRT_SOURCE => self.abort_source,
            IC_CLR_TX_ABRT | IC_CLR_INTR => { if self.abort_source != 0 { self.abort_source = 0; self.in_message = false; self.reading = false; } 0 }
            lpss::CAPS => 0, // I2C, with its DMA
            _ => *self.regs.get(&offset).unwrap_or(&0),
        }
    }

    fn write(&mut self, offset: usize, value: u32) {
        match offset {
            IC_ENABLE => { self.enabled = value & 1 != 0; if !self.enabled { self.end_message(); } }
            IC_TAR => { assert!(!self.enabled, "IC_TAR written while enabled"); self.tar = value as u8; }
            IC_DATA_CMD => { assert!(self.enabled, "a command to a disabled block"); assert!(self.tx.len() < self.depths.0, "TX FIFO overrun"); self.tx.push_back(value); }
            lpss::RESETS => self.resets_written.push(value),
            _ => { self.regs.insert(offset, value); }
        }
    }
}

impl lpss::Regs for Model {
    fn read(&mut self, offset: usize) -> u32 { RegBus::read(self, offset) }
    fn write(&mut self, offset: usize, value: u32) { RegBus::write(self, offset, value) }
}

fn transfer(m: &mut Model, address: u8, write: &[u8], read: &mut [u8]) -> Result<(), Fault> {
    let depths = xfer::depths(RegBus::read(m, IC_COMP_PARAM_1));
    xfer::transfer(m, depths, address, write, read)
}

// ---- A Windows touch screen's report descriptor, synthesised ----------------------------------------------------------

fn item(out: &mut Vec<u8>, tag: u8, data: i64) {
    let bytes: Vec<u8> = if (0..=0xFF).contains(&data) || (-128..0).contains(&data) { vec![data as u8] }
        else if (-32768..=0xFFFF).contains(&data) { (data as i16 as u16).to_le_bytes().to_vec() } else { (data as i32 as u32).to_le_bytes().to_vec() };
    out.push(tag | [0, 1, 2, 0, 3][bytes.len()]);
    out.extend(bytes);
}
fn bare(out: &mut Vec<u8>, tag: u8) { out.push(tag); }

const USAGE_PAGE: u8 = 0x04; const LOGICAL_MIN: u8 = 0x14; const LOGICAL_MAX: u8 = 0x24; const PHYSICAL_MIN: u8 = 0x34; const PHYSICAL_MAX: u8 = 0x44;
const UNIT_EXPONENT: u8 = 0x54; const UNIT: u8 = 0x64; const REPORT_SIZE: u8 = 0x74; const REPORT_ID: u8 = 0x84; const REPORT_COUNT: u8 = 0x94;
const USAGE: u8 = 0x08; const USAGE_MIN: u8 = 0x18; const USAGE_MAX: u8 = 0x28;
const INPUT: u8 = 0x80; const FEATURE: u8 = 0xB0; const COLLECTION: u8 = 0xA0; const END: u8 = 0xC0;

const FINGERS: usize = 5;
const X_MAX: i64 = 799;
const Y_MAX: i64 = 1279;

/// Report 1: five contacts (tip, 7 bits padding, contact ID byte, X and Y 16 bits, in cm with exponent -2), the contact
/// count; feature 2 the most contacts; a Device Configuration collection with Device Mode in feature 3; a mouse in report 4.
fn touch_screen_descriptor() -> Vec<u8> {
    let mut d = Vec::new();
    item(&mut d, USAGE_PAGE, 0x0D); item(&mut d, USAGE, 0x04); item(&mut d, COLLECTION, 0x01);
    item(&mut d, REPORT_ID, 1);
    for _ in 0..FINGERS {
        item(&mut d, USAGE_PAGE, 0x0D); item(&mut d, USAGE, 0x22); item(&mut d, COLLECTION, 0x02);
        item(&mut d, LOGICAL_MIN, 0); item(&mut d, LOGICAL_MAX, 1); item(&mut d, REPORT_SIZE, 1); item(&mut d, REPORT_COUNT, 1);
        item(&mut d, USAGE, 0x42); item(&mut d, INPUT, 0x02);
        item(&mut d, REPORT_COUNT, 7); item(&mut d, INPUT, 0x03);
        item(&mut d, REPORT_SIZE, 8); item(&mut d, REPORT_COUNT, 1); item(&mut d, LOGICAL_MAX, 255); item(&mut d, USAGE, 0x51); item(&mut d, INPUT, 0x02);
        item(&mut d, USAGE_PAGE, 0x01); item(&mut d, REPORT_SIZE, 16); item(&mut d, UNIT_EXPONENT, 0x0E); item(&mut d, UNIT, 0x11);
        item(&mut d, LOGICAL_MAX, X_MAX); item(&mut d, PHYSICAL_MIN, 0); item(&mut d, PHYSICAL_MAX, 1077); item(&mut d, USAGE, 0x30); item(&mut d, INPUT, 0x02);
        item(&mut d, LOGICAL_MAX, Y_MAX); item(&mut d, PHYSICAL_MAX, 1723); item(&mut d, USAGE, 0x31); item(&mut d, INPUT, 0x02);
        bare(&mut d, END);
    }
    item(&mut d, USAGE_PAGE, 0x0D); item(&mut d, UNIT_EXPONENT, 0); item(&mut d, UNIT, 0); item(&mut d, PHYSICAL_MAX, 0);
    item(&mut d, REPORT_SIZE, 8); item(&mut d, LOGICAL_MAX, 127); item(&mut d, REPORT_COUNT, 1); item(&mut d, USAGE, 0x54); item(&mut d, INPUT, 0x02);
    item(&mut d, REPORT_ID, 2); item(&mut d, USAGE, 0x55); item(&mut d, LOGICAL_MAX, 10); item(&mut d, FEATURE, 0x02);
    bare(&mut d, END);
    item(&mut d, USAGE_PAGE, 0x0D); item(&mut d, USAGE, 0x0E); item(&mut d, COLLECTION, 0x01);
    item(&mut d, REPORT_ID, 3); item(&mut d, USAGE, 0x23); item(&mut d, COLLECTION, 0x02);
    item(&mut d, USAGE, 0x52); item(&mut d, USAGE, 0x53); item(&mut d, LOGICAL_MIN, 0); item(&mut d, LOGICAL_MAX, 10);
    item(&mut d, REPORT_SIZE, 8); item(&mut d, REPORT_COUNT, 2); item(&mut d, FEATURE, 0x02);
    bare(&mut d, END); bare(&mut d, END);
    item(&mut d, USAGE_PAGE, 0x01); item(&mut d, USAGE, 0x02); item(&mut d, COLLECTION, 0x01);
    item(&mut d, REPORT_ID, 4); item(&mut d, USAGE, 0x01); item(&mut d, COLLECTION, 0x00);
    item(&mut d, USAGE_PAGE, 0x09); item(&mut d, USAGE_MIN, 1); item(&mut d, USAGE_MAX, 2); item(&mut d, LOGICAL_MIN, 0); item(&mut d, LOGICAL_MAX, 1);
    item(&mut d, REPORT_SIZE, 1); item(&mut d, REPORT_COUNT, 2); item(&mut d, INPUT, 0x02); item(&mut d, REPORT_COUNT, 6); item(&mut d, INPUT, 0x03);
    item(&mut d, USAGE_PAGE, 0x01); item(&mut d, USAGE, 0x30); item(&mut d, USAGE, 0x31); item(&mut d, LOGICAL_MAX, 32767);
    item(&mut d, REPORT_SIZE, 16); item(&mut d, REPORT_COUNT, 2); item(&mut d, INPUT, 0x02);
    bare(&mut d, END); bare(&mut d, END);
    d
}

/// Report 1 with these contacts (tip, ID, X, Y), the rest zero, and the contact count.
fn touch_report(contacts: &[(bool, u8, u16, u16)], count: u8) -> Vec<u8> {
    let mut r = vec![1u8];
    for n in 0..FINGERS {
        let (tip, id, x, y) = contacts.get(n).copied().unwrap_or((false, 0, 0, 0));
        r.push(tip as u8); r.push(id); r.extend(x.to_le_bytes()); r.extend(y.to_le_bytes());
    }
    r.push(count);
    r
}

// ---- LPSS -------------------------------------------------------------------------------------------------------------

#[test]
fn lpss_reset_is_let_go_and_kind_read() {
    let mut m = Model::new(Device::new(vec![]));
    assert_eq!(lpss::start(&mut m), lpss::Found::Reset(0));
    assert_eq!(m.resets_written, [0, lpss::RESETS_FUNC | lpss::RESETS_IDMA], "held in reset, then the function's and the DMA's bits");
    assert_eq!(lpss::kind(0x0000_0000), (lpss::Kind::I2c, true));
    assert_eq!(lpss::kind(0x0000_0100), (lpss::Kind::I2c, false));
    assert_eq!(lpss::kind(0x0000_0010), (lpss::Kind::Uart, true));
    assert_eq!(lpss::kind(0x0000_0020), (lpss::Kind::Spi, true));
    let mut off = Model::new(Device::new(vec![]));
    off.decoding = false;
    assert_eq!(lpss::start(&mut off), lpss::Found::NotDecoding);
    assert!(off.resets_written.is_empty(), "nothing written to a function that does not decode");
}

// ---- Transfers --------------------------------------------------------------------------------------------------------

fn started(device: Device) -> Model {
    let m = Model::new(device);
    let i2c = DwI2c::start(m, 100_000_000, 400_000).expect("started");
    assert_eq!(i2c.timing.speed, Speed::Fast400k);
    i2c.bus
}

#[test]
fn depths_from_comp_param_1() {
    assert_eq!(xfer::depths(0x003F_3FEE), (64, 64));
    assert_eq!(xfer::depths(0x0007_0300), (8, 4));
    assert_eq!(xfer::depths(0), (8, 8));
    assert_eq!(xfer::depths(u32::MAX), (8, 8));
}

#[test]
fn a_long_read_in_one_message_without_the_fifo_running_empty() {
    let descriptor: Vec<u8> = (0..700u32).map(|n| (n * 7 + 3) as u8).collect();
    let mut m = started(Device::new(descriptor.clone()));
    let mut got = vec![0u8; 700];
    transfer(&mut m, ADDRESS, &proto::register(REPORT_REGISTER), &mut got).expect("read");
    assert_eq!(got, descriptor);
    assert_eq!(m.emptied_mid_message, 0, "the FIFO kept ahead of a bus four reads a byte slow");
    assert!(!m.enabled, "left disabled");
}

#[test]
fn one_command_at_a_time_lets_the_fifo_run_empty() {
    // jr510_accel's transfer waits for each byte before asking for the next: right where the block holds the bus with
    // an empty FIFO, a STOP in the middle of the message where it does not (the reason for xfer.rs).
    let descriptor: Vec<u8> = (0..30u8).collect();
    let mut m = started(Device::new(descriptor.clone()));
    m.hold_master = true;
    let mut dw = DwI2c { bus: m, comp_version: 0, timing: Timing { speed: Speed::Fast400k, hcnt: 79, lcnt: 162, sda_hold: 30 } };
    let mut got = vec![0u8; 30];
    dw.transfer(ADDRESS, &proto::register(REPORT_REGISTER), &mut got).expect("read");
    assert_eq!(got, descriptor);
    assert!(dw.bus.emptied_mid_message > 0);
}

#[test]
fn small_fifos_are_never_overrun() {
    let descriptor: Vec<u8> = (0..300u32).map(|n| n as u8 ^ 0x5A).collect();
    let mut m = started(Device::new(descriptor.clone()));
    m.depths = (2, 2);
    m.hold_master = true;
    let mut got = vec![0u8; 300];
    transfer(&mut m, ADDRESS, &proto::register(REPORT_REGISTER), &mut got).expect("read");
    assert_eq!(got, descriptor);
}

#[test]
fn a_missing_device_is_an_address_nack() {
    let mut m = started(Device::new(vec![]));
    let mut raw = [0u8; 30];
    assert!(matches!(transfer(&mut m, 0x5D, &proto::register(HID_REGISTER), &mut raw), Err(Fault::AddressNack(_))));
    assert!(!m.enabled);
    transfer(&mut m, ADDRESS, &proto::register(HID_REGISTER), &mut raw).expect("the bus works after the abort");
    assert_eq!(raw[0], 30);
}

#[test]
fn bad_addresses_and_empty_transfers() {
    let mut m = started(Device::new(vec![]));
    assert_eq!(transfer(&mut m, 0x80, &[1], &mut []), Err(Fault::BadAddress(0x80)));
    assert_eq!(transfer(&mut m, ADDRESS, &[], &mut []), Ok(()));
    assert!(m.tx.is_empty());
}

#[test]
fn fast_counts_as_linux_computes_them() {
    // 133 MHz (Alder Lake-N's LPSS in Linux's intel-lpss-pci): round(133 * 0.771) - 3, round(133 * 1.508) - 1, 42 ns up.
    assert_eq!(xfer::fast_counts(133_000_000), Timing { speed: Speed::Fast400k, hcnt: 100, lcnt: 200, sda_hold: 6 });
    assert_eq!(xfer::fast_counts(100_000_000), Timing { speed: Speed::Fast400k, hcnt: 74, lcnt: 150, sda_hold: 5 });
    // About 400 kHz or under at 133 MHz with the counts' fixed overheads (HCNT + 8, LCNT + 1).
    let t = xfer::fast_counts(133_000_000);
    assert!(133_000_000 / (t.hcnt as u32 + 8 + t.lcnt as u32 + 1) <= 434_000);
}

#[test]
fn acpi_counts_replace_computed_ones() {
    let mut m = started(Device::new(vec![]));
    xfer::load_timing(&mut m, Timing { speed: Speed::Fast400k, hcnt: 0xB4, lcnt: 0x12C, sda_hold: 0x1E });
    assert_eq!((m.regs[&IC_FS_SCL_HCNT], m.regs[&IC_FS_SCL_LCNT], m.regs[&IC_SDA_HOLD]), (0xB4, 0x12C, 0x1E));
}

// ---- HID over I2C -----------------------------------------------------------------------------------------------------

fn descriptor_bytes(words: [u16; 13]) -> [u8; 30] {
    let mut d = [0u8; 30];
    for (n, w) in words.iter().enumerate() { d[2 * n..2 * n + 2].copy_from_slice(&w.to_le_bytes()); }
    d
}

#[test]
fn the_hid_descriptor_is_read_and_checked() {
    let d = proto::descriptor(&descriptor_bytes([30, 0x0100, 600, 2, 3, 64, 4, 0, 5, 6, 0x27C6, 0x0111, 0x0100])).expect("valid");
    assert_eq!(proto::descriptor(&descriptor_bytes([30, 0x0100, 600, 2, 3, 64, 4, 0, 5, 6, 0x04F3, 0x0111, 0x0100])), Err(proto::DescriptorFault::Vendor(0x04F3)));
    assert_eq!((d.report_length, d.report_register, d.input_register, d.max_input, d.command_register, d.data_register, d.vendor, d.product), (600, 2, 3, 64, 5, 6, 0x27C6, 0x0111));
    assert_eq!(proto::descriptor(&descriptor_bytes([0xFFFF; 13])), Err(proto::DescriptorFault::Length(0xFFFF)));
    assert_eq!(proto::descriptor(&descriptor_bytes([30, 0x0101, 600, 2, 3, 64, 4, 0, 5, 6, 0, 0, 0])), Err(proto::DescriptorFault::Version(0x0101)));
    assert_eq!(proto::descriptor(&descriptor_bytes([30, 0x0100, 600, 2, 3, 2, 4, 0, 5, 6, 0, 0, 0])), Err(proto::DescriptorFault::Lengths(600, 2)));
}

fn spec_descriptor() -> Descriptor { proto::descriptor(&descriptor_bytes([30, 0x0100, 600, 2, 3, 64, 4, 0, 0x0005, 0x0006, 0x27C6, 0, 0])).unwrap() }

#[test]
fn commands_as_they_go_on_the_bus() {
    let d = spec_descriptor();
    assert_eq!(proto::set_power(&d, proto::POWER_ON), [0x05, 0x00, 0x00, 0x08]);
    assert_eq!(proto::set_power(&d, proto::POWER_SLEEP), [0x05, 0x00, 0x01, 0x08]);
    assert_eq!(proto::reset(&d), [0x05, 0x00, 0x00, 0x01]);
    let mut get = [0u8; 7];
    assert_eq!(proto::get_report(&d, proto::REPORT_FEATURE, 3, &mut get), 6);
    assert_eq!(&get[..6], &[0x05, 0x00, 0x33, 0x02, 0x06, 0x00]);
    assert_eq!(proto::get_report(&d, proto::REPORT_FEATURE, 0x20, &mut get), 7, "an ID from 15 takes a third byte");
    assert_eq!(get, [0x05, 0x00, 0x3F, 0x02, 0x20, 0x06, 0x00]);
    let mut set = [0u8; 32];
    let n = proto::set_report(&d, proto::REPORT_FEATURE, 3, &[0x02, 0x00], &mut set).unwrap();
    assert_eq!(&set[..n], &[0x05, 0x00, 0x33, 0x03, 0x06, 0x00, 0x05, 0x00, 0x03, 0x02, 0x00]);
    assert_eq!(proto::set_report(&d, proto::REPORT_FEATURE, 3, &[0; 40], &mut set), None);
}

#[test]
fn input_reads() {
    assert_eq!(proto::input(&[0, 0, 9, 9]), Input::Empty);
    assert_eq!(proto::input(&[5, 0, 1, 2, 3, 0, 0]), Input::Report(&[1, 2, 3]));
    assert_eq!(proto::input(&[0xFF, 0xFF, 0xFF]), Input::Bad(0xFFFF));
    assert_eq!(proto::input(&[9, 0, 1, 2]), Input::Bad(9));
    assert_eq!(proto::input(&[1, 0, 1]), Input::Bad(1));
    assert_eq!(proto::input(&[2, 0]), Input::Report(&[]));
}

// ---- The report descriptor ----------------------------------------------------------------------------------------------

#[test]
fn a_touch_screen_descriptor_gives_its_contacts_count_and_mode() {
    let t = Touch::parse(&touch_screen_descriptor()).expect("a touch screen");
    assert_eq!((t.id, t.count), (1, FINGERS));
    for (n, c) in t.contacts[..FINGERS].iter().enumerate() {
        let base = 48 * n as u16;
        assert_eq!(c.tip.map(|f| (f.offset, f.size)), Some((base, 1)), "contact {n}'s tip");
        assert_eq!(c.id.map(|f| (f.offset, f.size)), Some((base + 8, 8)));
        assert_eq!((c.x.offset, c.x.size, c.x.min, c.x.max), (base + 16, 16, 0, X_MAX as i32));
        assert_eq!((c.y.offset, c.y.size, c.y.min, c.y.max), (base + 32, 16, 0, Y_MAX as i32));
    }
    assert_eq!(t.contact_count.map(|f| (f.offset, f.size)), Some((240, 8)));
    assert_eq!(t.x_extent, hid::Extent { min: 0, max: 1077, exponent: -2, unit: 0x11 });
    assert_eq!(t.y_extent.max, 1723);
    assert_eq!(t.mode.map(|m| (m.id, m.field.offset, m.field.size, m.bytes)), Some((3, 0, 8, 2)));
    let mut report = [0xFFu8; 8];
    assert_eq!(t.mode_report(2, &mut report), Some((3, 2)));
    assert_eq!(&report[..2], &[2, 0], "Device Mode 2, the Device Identifier 0");
}

#[test]
fn the_mouse_collection_is_not_the_touch_screen() {
    let mut no_touch = Vec::new();
    item(&mut no_touch, USAGE_PAGE, 0x01); item(&mut no_touch, USAGE, 0x02); item(&mut no_touch, COLLECTION, 0x01);
    item(&mut no_touch, USAGE, 0x30); item(&mut no_touch, LOGICAL_MAX, 100); item(&mut no_touch, REPORT_SIZE, 8); item(&mut no_touch, REPORT_COUNT, 1); item(&mut no_touch, INPUT, 0x02);
    item(&mut no_touch, USAGE, 0x31); item(&mut no_touch, INPUT, 0x02); bare(&mut no_touch, END);
    assert!(Touch::parse(&no_touch).is_none());
    assert!(hid::Pointer::parse(&no_touch).is_some());
}

#[test]
fn a_cut_descriptor_ends_where_it_is_cut() {
    let d = touch_screen_descriptor();
    for cut in [1, 2, 10, 40] { assert!(Touch::parse(&d[..cut]).is_none(), "cut at {cut}"); }
    // Cut after the first finger and the collection's end: one contact, no count.
    let first_end = d.iter().position(|&b| b == END).unwrap();
    let mut one = d[..=first_end].to_vec();
    bare(&mut one, END);
    let t = Touch::parse(&one).expect("one contact");
    assert_eq!((t.count, t.contact_count, t.mode), (1, None, None));
}

#[test]
fn contacts_are_read_from_a_report() {
    let t = Touch::parse(&touch_screen_descriptor()).unwrap();
    let mut out = [Contact::default(); CONTACTS];
    let r = touch_report(&[(true, 3, 400, 640), (false, 4, 10, 20)], 2);
    let (n, count) = t.contacts(&r, &mut out).expect("report 1");
    assert_eq!((n, count), (FINGERS, Some(2)));
    assert_eq!(out[0], Contact { tip: true, id: 3, x: 400, y: 640 });
    assert_eq!(out[1], Contact { tip: false, id: 4, x: 10, y: 20 });
    assert!(t.contacts(&[4, 1, 0, 0, 0, 0], &mut out).is_none(), "the mouse's report 4 is not a touch report");
    assert_eq!(t.contacts(&r[..8], &mut out).map(|r| r.0), Some(1), "a short report gives the contacts it holds");
}

// ---- The pointer on the portrait panel -----------------------------------------------------------------------------------

fn events(p: &mut TouchPointer, t: &Touch, report: &[u8]) -> Vec<(u8, usize, usize)> {
    let mut out = [Contact::default(); CONTACTS];
    let (n, _) = t.contacts(report, &mut out).unwrap();
    let mut words = Vec::new();
    p.feed(&out[..n], &mut |w| words.push(w));
    words.into_iter().map(|w| { let (b, x, y, _) = pointer_absolute_fields(w).expect("absolute"); (b, x, y) }).collect()
}

#[test]
fn corners_of_the_portrait_panel() {
    let t = Touch::parse(&touch_screen_descriptor()).unwrap();
    let mut p = TouchPointer::new(&t, Orientation::default());
    let top = POINTER_SCALE - 1;
    let c = |x: i32, y: i32| Contact { tip: true, id: 0, x, y };
    assert_eq!(p.share(&c(0, 0)), (0, 0));
    assert_eq!(p.share(&c(X_MAX as i32, Y_MAX as i32)), (top, top));
    assert_eq!(p.share(&c(X_MAX as i32, 0)), (top, 0), "the top right corner of the 800x1280 screen");
    assert_eq!(p.share(&c(400, 640)), (400 * top / 799, 640 * top / 1279));
    assert_eq!(p.share(&c(-5, 5000)), (0, top), "clamped to the screen");
    p = TouchPointer::new(&t, Orientation { swap: true, flip_x: false, flip_y: false });
    assert_eq!(p.share(&c(X_MAX as i32, 0)), (0, top));
    p = TouchPointer::new(&t, Orientation { swap: false, flip_x: true, flip_y: true });
    assert_eq!(p.share(&c(0, 0)), (top, top));
}

#[test]
fn down_move_and_lift() {
    let t = Touch::parse(&touch_screen_descriptor()).unwrap();
    let mut p = TouchPointer::new(&t, Orientation::default());
    let share = |v: usize, max: usize| v * (POINTER_SCALE - 1) / max;
    assert_eq!(events(&mut p, &t, &touch_report(&[(true, 7, 100, 200)], 1)), [(POINTER_LEFT, share(100, 799), share(200, 1279))]);
    assert!(p.down());
    assert_eq!(events(&mut p, &t, &touch_report(&[(true, 7, 100, 200)], 1)), [], "not moved: nothing sent");
    // A second finger down first in the report: the pointer stays with the first.
    assert_eq!(events(&mut p, &t, &touch_report(&[(true, 9, 700, 1200), (true, 7, 110, 210)], 2)), [(POINTER_LEFT, share(110, 799), share(210, 1279))]);
    // A hybrid report's other part without contact 7: neither moved nor lifted.
    assert_eq!(events(&mut p, &t, &touch_report(&[(true, 9, 700, 1200)], 0)), []);
    assert!(p.down());
    assert_eq!(events(&mut p, &t, &touch_report(&[(false, 7, 110, 210)], 1)), [(0, share(110, 799), share(210, 1279))]);
    assert!(!p.down());
    // Finger 9 still down: it takes the pointer at the next report.
    assert_eq!(events(&mut p, &t, &touch_report(&[(true, 9, 700, 1200)], 1)), [(POINTER_LEFT, share(700, 799), share(1200, 1279))]);
    let mut words = Vec::new();
    p.release(&mut |w| words.push(w));
    assert_eq!(words.iter().map(|&w| pointer_absolute_fields(w).unwrap().0).collect::<Vec<_>>(), [0], "let go when the device went quiet");
    p.release(&mut |w| words.push(w));
    assert_eq!(words.len(), 1, "once");
}

// ---- The driver's sequence against the device -----------------------------------------------------------------------

#[test]
fn find_power_reset_descriptor_mode_and_a_touch() {
    let mut device = Device::new(touch_screen_descriptor());
    device.inputs.push_back(vec![9, 0, 1, 1, 1, 1, 1, 1, 1]); // left over from before the reset
    let mut m = started(device);
    // The first candidate is not there; the second answers with its HID descriptor.
    let mut raw = [0u8; 30];
    assert!(matches!(transfer(&mut m, 0x5D, &proto::register(HID_REGISTER), &mut raw), Err(Fault::AddressNack(_))));
    transfer(&mut m, ADDRESS, &proto::register(HID_REGISTER), &mut raw).unwrap();
    let d = proto::descriptor(&raw).expect("its descriptor");
    transfer(&mut m, ADDRESS, &proto::set_power(&d, proto::POWER_ON), &mut []).unwrap();
    assert_eq!(m.device.powered, Some(proto::POWER_ON));
    transfer(&mut m, ADDRESS, &proto::reset(&d), &mut []).unwrap();
    let mut input = vec![0u8; d.max_input as usize];
    transfer(&mut m, ADDRESS, &[], &mut input).unwrap();
    assert_eq!(proto::input(&input), Input::Empty, "the reset's answer");
    assert_eq!(m.device.resets, 1);
    let mut rd = vec![0u8; d.report_length as usize];
    transfer(&mut m, ADDRESS, &proto::register(d.report_register), &mut rd).unwrap();
    assert_eq!(rd, touch_screen_descriptor());
    let t = Touch::parse(&rd).unwrap();
    let (mut report, mut command) = ([0u8; 16], [0u8; 32]);
    let (id, n) = t.mode_report(2, &mut report).unwrap();
    let len = proto::set_report(&d, proto::REPORT_FEATURE, id, &report[..n], &mut command).unwrap();
    transfer(&mut m, ADDRESS, &command[..len], &mut []).unwrap();
    assert_eq!(m.device.features, [(3, vec![2, 0])]);
    // GET_REPORT reads it back: length, ID, bytes.
    let mut get = [0u8; 7];
    let w = proto::get_report(&d, proto::REPORT_FEATURE, 3, &mut get);
    let mut back = [0u8; 5];
    transfer(&mut m, ADDRESS, &get[..w], &mut back).unwrap();
    assert_eq!(back, [5, 0, 3, 2, 0]);
    // Polled: nothing, then a touch, then nothing.
    transfer(&mut m, ADDRESS, &[], &mut input).unwrap();
    assert_eq!(proto::input(&input), Input::Empty);
    m.device.queue(&touch_report(&[(true, 1, 799, 0)], 1));
    transfer(&mut m, ADDRESS, &[], &mut input).unwrap();
    let Input::Report(r) = proto::input(&input) else { panic!("a report") };
    let mut p = TouchPointer::new(&t, Orientation::default());
    let mut out = [Contact::default(); CONTACTS];
    let (n, _) = t.contacts(r, &mut out).unwrap();
    let mut words = Vec::new();
    p.feed(&out[..n], &mut |w| words.push(w));
    assert_eq!(pointer_absolute_fields(words[0]), Some((POINTER_LEFT, POINTER_SCALE - 1, 0, 0)), "the top right corner");
    assert_eq!(m.emptied_mid_message, 0);
}

// ---- Arguments ----------------------------------------------------------------------------------------------------------

#[test]
fn arguments_and_their_defaults() {
    let a = args::args("12");
    assert_eq!((a.device, a.addresses(), a.hid_register, a.clock_hz, a.bus_hz, a.counts, a.poll_ms, a.mode), ("12", &[0x14u8, 0x5D][..], 1, None, 400_000, None, 10, true));
    let a = args::args("3 addr=0x5d hid=0x20 clock=133000000 fmcn=0xB4,300,30 sscn=1,2,3 poll-ms=8 swap=on flip-x=1 flip-y=off mode=off");
    assert_eq!((a.addresses(), a.hid_register, a.clock_hz, a.counts, a.poll_ms, a.swap, a.flip_x, a.flip_y, a.mode), (&[0x5Du8][..], 0x20, Some(133_000_000), Some((0xB4, 300, 30)), 8, true, true, false, false));
    let a = args::args("3 hz=100000 fmcn=0xB4,300,30 sscn=400,470,30");
    assert_eq!((a.bus_hz, a.counts), (100_000, Some((400, 470, 30))), "the standard speed's counts");
    let a = args::args("3 addr=0x05,0x14,0x99 clock=5 hz=1000000 fmcn=1,2 poll-ms=0");
    assert_eq!((a.addresses(), a.clock_hz, a.bus_hz, a.counts, a.poll_ms), (&[0x14u8][..], None, 400_000, None, 10), "out of range: defaults");
}
