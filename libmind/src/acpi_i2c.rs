//! An I2C device and its controller in the ACPI tables, as no AML interpreter runs (100006-KRN-0417, for DRV's
//! 100006-DRV-0159): the device whose `_HID` names it (as `Name (_HID, "…")` or a string a `_HID` method returns), the
//! I2cSerialBus descriptor in its resource templates (ACPI 6.5, 6.4.3.8.2.1: speed, 7-bit address, the controller's
//! path), the HID descriptor register its `_DSM` returns for HID over I2C (UUID 3cdff6f7-4267-4555-ad05-b30a3d8938de,
//! function 1), the controller's `_ADR` and its FMCN/SSCN counts. Only constants are taken: a value the firmware fills
//! at run time (from NVS, or written into the template by `_INI`) is none. Bounded byte scans of one definition block's
//! AML (the table without its 36-byte header); a malformed or truncated block finds nothing. No `mind` here:
//! tests/acpi_i2c_host.rs.
#![allow(dead_code)]

/// HID over I2C's `_DSM` UUID, as `ToUUID` lays it out in a buffer.
pub const HID_I2C_UUID: [u8; 16] = [0xF7, 0xF6, 0xDF, 0x3C, 0x67, 0x42, 0x55, 0x45, 0xAD, 0x05, 0xB3, 0x0A, 0x3D, 0x89, 0x38, 0xDE];

/// What the tables say of an I2C device: its bus speed and 7-bit address where they are constants, the last segment of
/// its controller's path, and the HID descriptor register where its `_DSM` returns a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device { pub speed: Option<u32>, pub address: Option<u16>, pub controller: [u8; 4], pub hid_register: Option<u16> }

const EXT: u8 = 0x5B;
const DEVICE: u8 = 0x82;
const SCOPE: u8 = 0x10;
const METHOD: u8 = 0x14;
const NAME: u8 = 0x08;
const RETURN: u8 = 0xA4;
const PACKAGE: u8 = 0x12;
/// How far after the `_DSM` UUID its function 1's `Return` may be.
const DSM_SPAN: usize = 512;

// AML's PkgLength at `at` (ACPI 6.5, 20.2.4): the length it encodes (from its own first byte) and the bytes it takes.
fn package_length(aml: &[u8], at: usize) -> Option<(usize, usize)> {
    let lead = *aml.get(at)?;
    let extra = (lead >> 6) as usize;
    if extra == 0 { return Some(((lead & 0x3F) as usize, 1)); }
    let mut length = (lead & 0x0F) as usize;
    for i in 0..extra { length |= (*aml.get(at + 1 + i)? as usize) << (4 + 8 * i); }
    Some((length, 1 + extra))
}

fn name_seg(aml: &[u8], at: usize) -> Option<[u8; 4]> {
    let seg: [u8; 4] = aml.get(at..at + 4)?.try_into().ok()?;
    let valid = |b: u8, first: bool| b == b'_' || b.is_ascii_uppercase() || (!first && b.is_ascii_digit());
    (valid(seg[0], true) && seg[1..].iter().all(|&b| valid(b, false))).then_some(seg)
}

// A NameString at `at`: its last segment and the bytes it takes; None for the null name or a malformed one.
fn name_string(aml: &[u8], at: usize) -> Option<([u8; 4], usize)> {
    let mut i = at;
    if aml.get(i) == Some(&b'\\') { i += 1 } else { while aml.get(i) == Some(&b'^') { i += 1 } }
    let count = match *aml.get(i)? {
        0x2E => { i += 1; 2 }
        0x2F => { i += 2; *aml.get(i - 1)? as usize }
        _ => 1,
    };
    if count == 0 || count > 32 { return None; }
    let mut last = None;
    for _ in 0..count { last = Some(name_seg(aml, i)?); i += 4; }
    Some((last?, i - at))
}

/// A named object with a PkgLength (Device, Scope, Method) at `at`: its name's last segment, where its body starts
/// (after the name, and a method's flags) and where it ends; None if `at` holds none or it runs past the block.
fn object(aml: &[u8], at: usize) -> Option<(u8, [u8; 4], usize, usize)> {
    let (kind, length_at) = match (*aml.get(at)?, aml.get(at + 1).copied()) {
        (EXT, Some(DEVICE)) => (DEVICE, at + 2),
        (SCOPE, _) => (SCOPE, at + 1),
        (METHOD, _) => (METHOD, at + 1),
        _ => return None,
    };
    let (length, taken) = package_length(aml, length_at)?;
    let end = length_at + length;
    if length < taken || end > aml.len() { return None; }
    let (name, name_len) = name_string(aml, length_at + taken)?;
    let start = length_at + taken + name_len + (kind == METHOD) as usize;
    (start <= end).then_some((kind, name, start, end))
}

// Every object of `kind` in the block, innermost last as they nest: (name, body start, end).
fn objects(aml: &[u8], kind: u8) -> impl Iterator<Item = ([u8; 4], usize, usize)> + '_ {
    (0..aml.len()).filter_map(move |at| object(aml, at).filter(|o| o.0 == kind).map(|o| (o.1, o.2, o.3)))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> { haystack.windows(needle.len()).position(|w| w == needle) }

// An integer constant at `at` (Zero, One, Ones, a byte, word or dword): its value and the bytes it takes.
fn constant(aml: &[u8], at: usize) -> Option<(u64, usize)> {
    Some(match *aml.get(at)? {
        0x00 => (0, 1),
        0x01 => (1, 1),
        0xFF => (u64::MAX, 1),
        0x0A => (*aml.get(at + 1)? as u64, 2),
        0x0B => (u16::from_le_bytes(aml.get(at + 1..at + 3)?.try_into().ok()?) as u64, 3),
        0x0C => (u32::from_le_bytes(aml.get(at + 1..at + 5)?.try_into().ok()?) as u64, 5),
        0x0E => (u64::from_le_bytes(aml.get(at + 1..at + 9)?.try_into().ok()?), 9),
        _ => return None,
    })
}

/// The first I2cSerialBus descriptor in `body`: speed, address, and its resource source's last segment.
fn i2c_serial_bus(body: &[u8]) -> Option<(u32, u16, [u8; 4])> {
    (0..body.len()).filter(|&at| body[at] == 0x8E).find_map(|at| {
        let d = body.get(at..)?;
        let length = u16::from_le_bytes([*d.get(1)?, *d.get(2)?]) as usize;
        if *d.get(5)? != 1 || length < 15 || d.len() < 3 + length { return None; } // serial bus type 1: I2C
        let data_length = u16::from_le_bytes([d[10], d[11]]) as usize;
        if data_length < 6 || 12 + data_length > 3 + length { return None; }
        let speed = u32::from_le_bytes(d[12..16].try_into().ok()?);
        let address = u16::from_le_bytes([d[16], d[17]]);
        // The resource source: a path, NUL-terminated, before the descriptor's end.
        let source = &d[12 + data_length..3 + length];
        let source = &source[..source.iter().position(|&b| b == 0)?];
        if source.len() < 4 || !source.iter().all(|&b| b == b'\\' || b == b'.' || b == b'^' || b == b'_' || b.is_ascii_uppercase() || b.is_ascii_digit()) { return None; }
        let last: [u8; 4] = source[source.len() - 4..].try_into().ok()?;
        name_seg(&last, 0)?;
        // Intel's templates name "NULL" for a method to fill at run time: no controller.
        if &last == b"NULL" { return None; }
        Some((speed, address, last))
    })
}

// The constant `_DSM` returns for HID over I2C's function 1 (the HID descriptor register): after the UUID, the first
// `If (Arg2 == One)` (LEqual Arg2 One) and the `Return` that follows it.
fn hid_register(body: &[u8]) -> Option<u16> {
    let at = find(body, &HID_I2C_UUID)? + HID_I2C_UUID.len();
    let near = &body[at..body.len().min(at + DSM_SPAN)];
    let test = find(near, &[0x93, 0x6A, 0x01])? + 3;
    let ret = near[test..].iter().position(|&b| b == RETURN)? + test;
    constant(near, ret + 1).and_then(|(v, _)| u16::try_from(v).ok())
}

/// The I2C device whose `_HID` is `hid` (its string in the device's own body: a `Name` or a method's `Return`), with
/// what its body holds as constants; the innermost such device when they nest.
pub fn device(aml: &[u8], hid: &[u8]) -> Option<Device> {
    if hid.is_empty() || hid.len() > 16 { return None; }
    let mut string = [0u8; 18];
    string[0] = 0x0D;
    string[1..1 + hid.len()].copy_from_slice(hid);
    let string = &string[..hid.len() + 2]; // the prefix, the ID and its NUL
    let (_, start, end) = objects(aml, DEVICE).filter(|&(_, s, e)| find(&aml[s..e], string).is_some()).min_by_key(|&(_, s, e)| e - s)?;
    let body = &aml[start..end];
    let (speed, address, controller) = i2c_serial_bus(body)?;
    Some(Device { speed: (speed != 0).then_some(speed), address: (address != 0 && address < 0x80).then_some(address), controller, hid_register: hid_register(body) })
}

/// The `_ADR` of the device named `name` (its last segment), where a `Name` gives it as a constant.
pub fn address(aml: &[u8], name: [u8; 4]) -> Option<u32> {
    objects(aml, DEVICE).filter(|o| o.0 == name).find_map(|(_, start, end)| {
        let body = &aml[start..end];
        let at = find(body, &[NAME, b'_', b'A', b'D', b'R'])? + 5;
        constant(body, at).and_then(|(v, _)| u32::try_from(v).ok())
    })
}

/// The controller `name`'s counts from its method `method` (FMCN for 400 kHz, SSCN for 100 kHz), in its Device or a
/// Scope of the same name: HCNT, LCNT and SDA hold, where the method returns a package of three constants.
pub fn counts(aml: &[u8], name: [u8; 4], method: [u8; 4]) -> Option<(u16, u16, u16)> {
    objects(aml, METHOD).filter(|o| o.0 == method).find_map(|(_, start, end)| {
        // Its owner: the innermost Device or Scope around it.
        let owner = (0..start).filter_map(|at| object(aml, at)).filter(|o| (o.0 == DEVICE || o.0 == SCOPE) && o.2 <= start && o.3 >= end).min_by_key(|o| o.3 - o.2)?;
        if owner.1 != name { return None; }
        let body = &aml[start..end];
        let ret = body.iter().position(|&b| b == RETURN)?;
        if *body.get(ret + 1)? != PACKAGE { return None; }
        let (_, taken) = package_length(body, ret + 2)?;
        let mut at = ret + 2 + taken;
        if *body.get(at)? != 3 { return None; }
        at += 1;
        let mut values = [0u16; 3];
        for v in &mut values { let (value, size) = constant(body, at)?; *v = u16::try_from(value).ok()?; at += size; }
        Some((values[0], values[1], values[2]))
    })
}

/// A PCI function in the kernel's hardware report (`PLATFORM_REPORT`'s text, its "PCI functions" lines
/// `  NN BB:DD.F VVVV:DDDD …`): its index and its ID as vendor | device << 16.
pub fn report_function(report: &str, bus: u8, device: u8, function: u8) -> Option<(usize, u32)> {
    let mut wanted = [0u8; 7];
    let hex = |n: u8| b"0123456789ABCDEF"[n as usize & 15];
    wanted.copy_from_slice(&[hex(bus >> 4), hex(bus), b':', hex(device >> 4), hex(device), b'.', b'0' + (function & 7)]);
    report.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let index = words.next()?.parse::<usize>().ok()?;
        if words.next()?.as_bytes() != wanted { return None; }
        let (vendor, id) = words.next()?.split_once(':')?;
        Some((index, u32::from_str_radix(vendor, 16).ok()? | u32::from_str_radix(id, 16).ok()? << 16))
    })
}
