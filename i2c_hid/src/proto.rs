//! HID over I2C (Microsoft's protocol specification 1.0, 2012), as a host speaks it (100006-DRV-0159): the HID
//! descriptor read at the register ACPI's _DSM names, the commands written to its command register (SET_POWER, RESET,
//! GET_REPORT, SET_REPORT), and an input report as a read of the input register gives it: its length (two bytes, little
//! endian, themselves included) and the report. Length 0 is the device's answer to a reset, or a read with nothing to
//! give. Only the protocol's facts are taken from the specification and from Linux's i2c-hid-core.c (v6.12, GPL-2.0).
//! No `mind` here: tests/i2c_hid_host.rs.
#![allow(dead_code)]

pub const DESCRIPTOR_BYTES: usize = 30;
pub const VERSION: u16 = 0x0100;

pub const OPCODE_RESET: u8 = 0x01;
pub const OPCODE_GET_REPORT: u8 = 0x02;
pub const OPCODE_SET_REPORT: u8 = 0x03;
pub const OPCODE_SET_POWER: u8 = 0x08;
pub const POWER_ON: u8 = 0;
pub const POWER_SLEEP: u8 = 1;
pub const REPORT_INPUT: u8 = 1;
pub const REPORT_OUTPUT: u8 = 2;
pub const REPORT_FEATURE: u8 = 3;

/// The HID descriptor (section 5.1.1): its registers and lengths, and the device's IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Descriptor {
    pub length: u16, pub version: u16, pub report_length: u16, pub report_register: u16, pub input_register: u16,
    pub max_input: u16, pub output_register: u16, pub max_output: u16, pub command_register: u16, pub data_register: u16,
    pub vendor: u16, pub product: u16, pub revision: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptorFault {
    /// wHIDDescLength is not 30.
    Length(u16),
    /// bcdVersion is not 1.00.
    Version(u16),
    /// The report descriptor's or an input report's length is under what any could be (report 1, input 3).
    Lengths(u16, u16),
    /// Another maker's device than Goodix: nothing more is sent to it.
    Vendor(u16),
}

/// Goodix's USB vendor ID, which its HID descriptor carries.
pub const GOODIX: u16 = 0x27C6;

/// The descriptor's 30 bytes read and checked.
pub fn descriptor(b: &[u8; DESCRIPTOR_BYTES]) -> Result<Descriptor, DescriptorFault> {
    let w = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
    let d = Descriptor { length: w(0), version: w(2), report_length: w(4), report_register: w(6), input_register: w(8), max_input: w(10),
        output_register: w(12), max_output: w(14), command_register: w(16), data_register: w(18), vendor: w(20), product: w(22), revision: w(24) };
    if d.length as usize != DESCRIPTOR_BYTES { return Err(DescriptorFault::Length(d.length)); }
    if d.version != VERSION { return Err(DescriptorFault::Version(d.version)); }
    if d.report_length < 1 || d.max_input < 3 { return Err(DescriptorFault::Lengths(d.report_length, d.max_input)); }
    if d.vendor != GOODIX { return Err(DescriptorFault::Vendor(d.vendor)); }
    Ok(d)
}

/// A register's two bytes as they go on the bus.
pub fn register(register: u16) -> [u8; 2] { register.to_le_bytes() }

// The command word (section 7.1): report ID in bits 3:0 (15 and a third byte for IDs from 15), report type in 5:4, opcode in 11:8.
fn command(out: &mut [u8], at: &mut usize, opcode: u8, kind: u8, id: u8) {
    if id < 0x0F { out[*at] = kind << 4 | id; out[*at + 1] = opcode; *at += 2; } else { out[*at] = kind << 4 | 0x0F; out[*at + 1] = opcode; out[*at + 2] = id; *at += 3; }
}

/// SET_POWER to the command register: ON (0) or SLEEP (1).
pub fn set_power(d: &Descriptor, state: u8) -> [u8; 4] { let r = register(d.command_register); [r[0], r[1], state & 3, OPCODE_SET_POWER] }

/// RESET to the command register; the device answers with an input report of length 0.
pub fn reset(d: &Descriptor) -> [u8; 4] { let r = register(d.command_register); [r[0], r[1], 0, OPCODE_RESET] }

/// GET_REPORT's write (command register, command, data register) into `out`; its length. The read that follows on a
/// repeated START gives the report's length, its ID when it has one, and its bytes.
pub fn get_report(d: &Descriptor, kind: u8, id: u8, out: &mut [u8; 7]) -> usize {
    out[..2].copy_from_slice(&register(d.command_register));
    let mut at = 2;
    command(out, &mut at, OPCODE_GET_REPORT, kind, id);
    out[at..at + 2].copy_from_slice(&register(d.data_register));
    at + 2
}

/// SET_REPORT's write into `out`: command register, command, data register, then the report's length (2, its ID's byte
/// when it has one, and its bytes), its ID and `payload`; its length, or None when `out` is too short.
pub fn set_report(d: &Descriptor, kind: u8, id: u8, payload: &[u8], out: &mut [u8]) -> Option<usize> {
    let needed = 7 + 2 + (id != 0) as usize + payload.len();
    if out.len() < needed || payload.len() > 0xFFF0 { return None; }
    out[..2].copy_from_slice(&register(d.command_register));
    let mut at = 2;
    command(out, &mut at, OPCODE_SET_REPORT, kind, id);
    out[at..at + 2].copy_from_slice(&register(d.data_register));
    at += 2;
    let length = 2 + (id != 0) as usize + payload.len();
    out[at..at + 2].copy_from_slice(&(length as u16).to_le_bytes());
    at += 2;
    if id != 0 { out[at] = id; at += 1; }
    out[at..at + payload.len()].copy_from_slice(payload);
    Some(at + payload.len())
}

/// What one read of the input register gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input<'a> {
    /// Length 0: a reset's answer, or nothing to give.
    Empty,
    /// A report (its ID first when the device numbers its reports).
    Report(&'a [u8]),
    /// A length the read cannot hold, under 2 but not 0, or all ones (a device that did not drive the bus).
    Bad(u16),
}

/// One read of the input register (`max_input` bytes).
pub fn input(read: &[u8]) -> Input<'_> {
    if read.len() < 2 { return Input::Bad(0); }
    let length = u16::from_le_bytes([read[0], read[1]]);
    match length {
        0 => Input::Empty,
        n if n == u16::MAX || n < 2 || n as usize > read.len() => Input::Bad(n),
        n => Input::Report(&read[2..n as usize]),
    }
}
