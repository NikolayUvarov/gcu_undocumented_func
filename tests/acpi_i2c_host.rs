//! Host tests of `mind::acpi_i2c` (100006-KRN-0417): an I2C HID device, its controller's `_ADR` and FMCN found in
//! hand-made AML, as no AML interpreter runs; values the firmware fills at run time, a missing `_CRS`, a resource source
//! naming no controller and truncated or random blocks find nothing, without a panic. No machine's own tables here.
#![allow(dead_code)]

#[path = "../libmind/src/acpi_i2c.rs"]
mod acpi_i2c;

use acpi_i2c::*;

// ---- A small AML writer ---------------------------------------------------------------------------------------------

fn pkg(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let one = body.len() + 1;
    if one < 64 { out.push(one as u8); }
    else if body.len() + 2 < 4096 { let n = body.len() + 2; out.push(0x40 | (n & 0xF) as u8); out.push((n >> 4) as u8); }
    else { let n = body.len() + 3; out.push(0x80 | (n & 0xF) as u8); out.push((n >> 4) as u8); out.push((n >> 12) as u8); }
    out.extend_from_slice(body);
    out
}
fn cat(parts: &[&[u8]]) -> Vec<u8> { parts.concat() }
fn path(p: &str) -> Vec<u8> {
    let (root, rest) = match p.strip_prefix('\\') { Some(r) => (true, r), None => (false, p) };
    let segs: Vec<&str> = rest.split('.').collect();
    let mut out = Vec::new();
    if root { out.push(b'\\'); }
    match segs.len() { 1 => {}, 2 => out.push(0x2E), n => { out.push(0x2F); out.push(n as u8); } }
    for s in segs { out.extend_from_slice(format!("{s:_<4}").as_bytes()); }
    out
}
fn device(name: &str, body: &[u8]) -> Vec<u8> { cat(&[&[0x5B, 0x82], &pkg(&cat(&[&path(name), body]))]) }
fn scope(name: &str, body: &[u8]) -> Vec<u8> { cat(&[&[0x10], &pkg(&cat(&[&path(name), body]))]) }
fn method(name: &str, body: &[u8]) -> Vec<u8> { cat(&[&[0x14], &pkg(&cat(&[&path(name), &[0x00], body]))]) }
fn name(n: &str, value: &[u8]) -> Vec<u8> { cat(&[&[0x08], &path(n), value]) }
fn string(s: &str) -> Vec<u8> { cat(&[&[0x0D], s.as_bytes(), &[0]]) }
fn dword(v: u32) -> Vec<u8> { cat(&[&[0x0C], &v.to_le_bytes()]) }
fn word(v: u16) -> Vec<u8> { cat(&[&[0x0B], &v.to_le_bytes()]) }
fn buffer(bytes: &[u8]) -> Vec<u8> {
    let size = if bytes.len() < 256 { vec![0x0A, bytes.len() as u8] } else { cat(&[&[0x0B], &(bytes.len() as u16).to_le_bytes()]) };
    cat(&[&[0x11], &pkg(&cat(&[&size, bytes]))])
}
fn ret(value: &[u8]) -> Vec<u8> { cat(&[&[0xA4], value]) }

/// I2cSerialBusV2 (ACPI 6.5, 6.4.3.8.2.1) then the end tag.
fn i2c(address: u16, speed: u32, source: &str) -> Vec<u8> {
    let mut d = vec![0x8E, 0, 0, 0x02, 0x00, 0x01, 0x02, 0x00, 0x00, 0x01, 0x06, 0x00];
    d.extend_from_slice(&speed.to_le_bytes());
    d.extend_from_slice(&address.to_le_bytes());
    d.extend_from_slice(source.as_bytes());
    d.push(0);
    let length = (d.len() - 3) as u16;
    d[1..3].copy_from_slice(&length.to_le_bytes());
    d.extend_from_slice(&[0x79, 0x00]);
    d
}

/// `_DSM`: If (Arg0 == ToUUID (HID over I2C)) { If (Arg2 == Zero) { Return (Buffer { 3 }) } If (Arg2 == One) { Return (`register`) } }
fn dsm(register: &[u8]) -> Vec<u8> {
    let uuid = cat(&[&[0x93, 0x68], &buffer(&HID_I2C_UUID)]);
    let zero = cat(&[&[0xA0], &pkg(&cat(&[&[0x93, 0x6A, 0x00], &ret(&buffer(&[0x03]))]))]);
    let one = cat(&[&[0xA0], &pkg(&cat(&[&[0x93, 0x6A, 0x01], &ret(register)]))]);
    method("_DSM", &cat(&[&[0xA0], &pkg(&cat(&[&uuid, &zero, &one]))]))
}

fn touch(hid: &[u8], crs: &[u8], dsm_body: &[u8]) -> Vec<u8> {
    scope("\\_SB.PC00.I2C0", &device("TPL1", &cat(&[hid, &name("_CRS", &buffer(crs)), dsm_body])))
}

fn goodix() -> Vec<u8> { touch(&name("_HID", &string("GDIX1002")), &i2c(0x14, 400_000, "\\_SB.PC00.I2C0"), &dsm(&[0x01])) }

// ---- The device -------------------------------------------------------------------------------------------------------

#[test]
fn the_touch_screen_its_bus_address_and_register() {
    let found = acpi_i2c::device(&goodix(), b"GDIX1002").expect("found");
    assert_eq!(found, Device { speed: Some(400_000), address: Some(0x14), controller: *b"I2C0", hid_register: Some(1) });
    assert_eq!(acpi_i2c::device(&goodix(), b"GDIX1001"), None, "another ID");
}

#[test]
fn a_register_given_as_a_byte_or_a_word() {
    let aml = touch(&name("_HID", &string("GDIX1002")), &i2c(0x5D, 1_000_000, "\\_SB.PC00.I2C3"), &dsm(&[0x0A, 0x20]));
    assert_eq!(acpi_i2c::device(&aml, b"GDIX1002").unwrap(), Device { speed: Some(1_000_000), address: Some(0x5D), controller: *b"I2C3", hid_register: Some(0x20) });
    let aml = touch(&name("_HID", &string("GDIX1002")), &i2c(0x5D, 400_000, "\\_SB.PCI0.I2C1"), &dsm(&word(0x0100)));
    assert_eq!(acpi_i2c::device(&aml, b"GDIX1002").unwrap().hid_register, Some(0x0100));
}

#[test]
fn values_the_firmware_fills_at_run_time_are_none() {
    // Intel's reference ASL: _HID a method, the template's address 0 until _INI writes it, _DSM returning a name (NVS).
    let hid = method("_HID", &ret(&string("GDIX1002")));
    let aml = touch(&hid, &i2c(0, 0, "\\_SB.PC00.I2C0"), &dsm(b"HIDA"));
    assert_eq!(acpi_i2c::device(&aml, b"GDIX1002").unwrap(), Device { speed: None, address: None, controller: *b"I2C0", hid_register: None });
}

#[test]
fn no_crs_or_no_controller_finds_nothing() {
    let no_crs = scope("\\_SB.PC00.I2C0", &device("TPL1", &cat(&[&name("_HID", &string("GDIX1002")), &dsm(&[0x01])])));
    assert_eq!(acpi_i2c::device(&no_crs, b"GDIX1002"), None);
    for source in ["", "\\", "\\_SB.PC00.i2c0", "\\_SB.PC00.I2C0\u{7f}", "NULL"] {
        let aml = touch(&name("_HID", &string("GDIX1002")), &i2c(0x14, 400_000, source), &dsm(&[0x01]));
        assert_eq!(acpi_i2c::device(&aml, b"GDIX1002"), None, "source {source:?}");
    }
    // An SPI descriptor (type 2) is no I2C bus.
    let mut spi = i2c(0x14, 400_000, "\\_SB.PC00.SPI1");
    spi[5] = 2;
    assert_eq!(acpi_i2c::device(&touch(&name("_HID", &string("GDIX1002")), &spi, &[]), b"GDIX1002"), None);
}

#[test]
fn the_innermost_device_is_taken() {
    let inner = device("TPL1", &cat(&[&name("_HID", &string("GDIX1002")), &name("_CRS", &buffer(&i2c(0x14, 400_000, "\\_SB.PC00.I2C1")))]));
    let outer = device("I2C1", &cat(&[&name("_ADR", &dword(0x0015_0001)), &name("_CRS", &buffer(&i2c(0x2C, 100_000, "\\_SB.PC00.I2C9"))), &inner]));
    let found = acpi_i2c::device(&scope("\\_SB.PC00", &outer), b"GDIX1002").unwrap();
    assert_eq!((found.address, found.controller), (Some(0x14), *b"I2C1"));
}

#[test]
fn truncated_and_random_blocks_find_nothing_and_do_not_panic() {
    let aml = goodix();
    for cut in 0..aml.len() { let _ = acpi_i2c::device(&aml[..cut], b"GDIX1002"); let _ = acpi_i2c::address(&aml[..cut], *b"I2C0"); }
    assert_eq!(acpi_i2c::device(&aml[..aml.len() - 1], b"GDIX1002"), None, "the device's end past the block");
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    for _ in 0..300 {
        let mut bytes = vec![0u8; 600];
        for b in &mut bytes { state ^= state << 13; state ^= state >> 7; state ^= state << 17; *b = state as u8; }
        // Seeded with the pieces a scan looks for.
        bytes[100..102].copy_from_slice(&[0x5B, 0x82]);
        bytes[300] = 0x8E;
        let _ = acpi_i2c::device(&bytes, b"GDIX1002");
        let _ = acpi_i2c::address(&bytes, *b"I2C0");
        let _ = acpi_i2c::counts(&bytes, *b"I2C0", *b"FMCN");
    }
    assert_eq!(acpi_i2c::device(&[], b"GDIX1002"), None);
    assert_eq!(acpi_i2c::device(&aml, b""), None);
}

// ---- The controller -------------------------------------------------------------------------------------------------

fn controller(adr: &[u8], fmcn: &[u8]) -> Vec<u8> {
    scope("\\_SB.PC00", &cat(&[
        &device("I2C0", &cat(&[&name("_ADR", adr), &method("FMCN", fmcn)])),
        &device("I2C1", &cat(&[&name("_ADR", &dword(0x0015_0001)), &method("FMCN", &ret(&cat(&[&[0x12], &pkg(&cat(&[&[3], &word(1), &word(2), &[0x0A, 3]]))])))])),
    ]))
}

fn package3(a: u16, b: u16, c: u8) -> Vec<u8> { ret(&cat(&[&[0x12], &pkg(&cat(&[&[3], &word(a), &word(b), &[0x0A, c]]))])) }

#[test]
fn the_controllers_adr_and_counts() {
    let aml = controller(&dword(0x0015_0000), &package3(0x0064, 0x00C8, 0x1E));
    assert_eq!(acpi_i2c::address(&aml, *b"I2C0"), Some(0x0015_0000));
    assert_eq!(acpi_i2c::address(&aml, *b"I2C1"), Some(0x0015_0001));
    assert_eq!(acpi_i2c::address(&aml, *b"I2C3"), None);
    assert_eq!(acpi_i2c::counts(&aml, *b"I2C0", *b"FMCN"), Some((0x64, 0xC8, 0x1E)));
    assert_eq!(acpi_i2c::counts(&aml, *b"I2C1", *b"FMCN"), Some((1, 2, 3)), "each controller its own");
    assert_eq!(acpi_i2c::counts(&aml, *b"I2C0", *b"SSCN"), None);
}

#[test]
fn counts_in_a_scope_of_the_controllers_name() {
    let aml = scope("\\_SB.PC00.I2C0", &method("FMCN", &package3(0xB4, 0x12C, 0x30)));
    assert_eq!(acpi_i2c::counts(&aml, *b"I2C0", *b"FMCN"), Some((0xB4, 0x12C, 0x30)));
}

#[test]
fn counts_and_adr_the_firmware_computes_are_none() {
    // Return (PKG3 (FMH0, FML0, FMD0)): names, from NVS.
    let call = ret(&cat(&[b"PKG3", b"FMH0", b"FML0", b"FMD0"]));
    let aml = controller(b"SADR", &call);
    assert_eq!(acpi_i2c::counts(&aml, *b"I2C0", *b"FMCN"), None);
    assert_eq!(acpi_i2c::address(&aml, *b"I2C0"), None);
}

// ---- The kernel's report --------------------------------------------------------------------------------------------

#[test]
fn a_function_found_in_the_report_by_its_location() {
    let report = "MIND CORE HARDWARE REPORT\n\nPCI functions (3; index as DEVICE_FIND and `devices` give it)\n\n  00 00:00.0 8086:461C Intel host bridge\n     class 060000 revision 00\n\n  07 00:15.0 8086:54E8 Intel serial bus controller\n     class 0C8000 revision 00\n     BAR0 mem64 0x4017000000 size 0x1000\n\n  12 00:15.3 8086:54EB Intel serial bus controller\n";
    assert_eq!(acpi_i2c::report_function(report, 0, 0x15, 0), Some((7, 0x54E8_8086)));
    assert_eq!(acpi_i2c::report_function(report, 0, 0x15, 3), Some((12, 0x54EB_8086)));
    assert_eq!(acpi_i2c::report_function(report, 0, 0x15, 1), None);
    assert_eq!(acpi_i2c::report_function("", 0, 0, 0), None);
}
