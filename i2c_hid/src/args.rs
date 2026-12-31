//! What init passes i2c_hid (100006-DRV-0159): the LPSS function's PCI index, then `addr=` (the device's 7-bit address,
//! or several to try in order, comma-separated), `hid=` (its HID descriptor register, from ACPI's _DSM), `clock=` (the
//! controller's input clock in Hz), `fmcn=` or `sscn=` (ACPI's SCL high and low counts and SDA hold, which win over
//! counts computed from the clock), `hz=` (100000 or 400000), `poll-ms=`, `swap=`, `flip-x=` and `flip-y=` (how the
//! panel's axes lie on the screen) and `mode=` (whether the Device Mode feature is set to multi-touch). Each is UN-F9B's
//! when absent or out of range: the Goodix GDIX1002's two strap addresses, register 1, 133 MHz (assumed), 400 kHz.
//! No `mind` here: tests/i2c_hid_host.rs.
#![allow(dead_code)]

pub const ADDRESSES: usize = 4;
/// The LPSS I2C input clock Linux's intel-lpss-pci gives Alder Lake-N's functions 54E8-54EB (`bxt_i2c_info`, v6.12):
/// an assumption until a table or a measurement says otherwise.
pub const DEFAULT_CLOCK_HZ: u32 = 133_000_000;
pub const DEFAULT_POLL_MS: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Args<'a> {
    pub device: &'a str,
    pub addresses: [u8; ADDRESSES],
    pub address_count: usize,
    pub hid_register: u16,
    /// None: not given; the driver assumes DEFAULT_CLOCK_HZ and says so.
    pub clock_hz: Option<u32>,
    pub bus_hz: u32,
    /// (HCNT, LCNT, SDA hold) from the firmware's tables for the bus's speed.
    pub counts: Option<(u16, u16, u16)>,
    pub poll_ms: u32,
    pub swap: bool,
    pub flip_x: bool,
    pub flip_y: bool,
    pub mode: bool,
}

fn number(text: &str) -> Option<u32> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) { Some(hex) => u32::from_str_radix(hex, 16).ok(), None => text.parse().ok() }
}

fn flag(text: &str) -> Option<bool> { match text { "1" | "on" | "yes" | "true" => Some(true), "0" | "off" | "no" | "false" => Some(false), _ => None } }

pub fn args(text: &str) -> Args<'_> {
    let mut a = Args { device: "", addresses: [0x14, 0x5D, 0, 0], address_count: 2, hid_register: 0x0001, clock_hz: None, bus_hz: 400_000,
        counts: None, poll_ms: DEFAULT_POLL_MS, swap: false, flip_x: false, flip_y: false, mode: true };
    let (mut fmcn, mut sscn) = (None, None);
    for word in text.split_whitespace() {
        let Some((key, value)) = word.split_once('=') else { if a.device.is_empty() { a.device = word; } continue };
        let n = number(value);
        match key {
            "addr" => {
                let mut list = [0u8; ADDRESSES];
                let mut count = 0;
                for part in value.split(',') { if let Some(v) = number(part).filter(|&v| (0x08..0x78).contains(&v)) { if count < ADDRESSES { list[count] = v as u8; count += 1; } } }
                if count > 0 { a.addresses = list; a.address_count = count; }
            }
            "hid" => if let Some(v) = n.filter(|&v| v <= 0xFFFF) { a.hid_register = v as u16 },
            "clock" => a.clock_hz = n.filter(|&v| (1_000_000..=1_000_000_000).contains(&v)).or(a.clock_hz),
            "hz" => if let Some(v) = n.filter(|&v| v == 100_000 || v == 400_000) { a.bus_hz = v },
            "fmcn" => fmcn = counts(value),
            "sscn" => sscn = counts(value),
            "poll-ms" => if let Some(v) = n.filter(|&v| (2..=1000).contains(&v)) { a.poll_ms = v },
            "swap" => if let Some(v) = flag(value) { a.swap = v },
            "flip-x" => if let Some(v) = flag(value) { a.flip_x = v },
            "flip-y" => if let Some(v) = flag(value) { a.flip_y = v },
            "mode" => if let Some(v) = flag(value) { a.mode = v },
            _ => {}
        }
    }
    a.counts = if a.bus_hz == 400_000 { fmcn } else { sscn };
    a
}

// Three counts, comma-separated: HCNT and LCNT 6 to 65535, the hold under 65536.
fn counts(text: &str) -> Option<(u16, u16, u16)> {
    let mut it = text.split(',').map(number);
    let (Some(Some(h)), Some(Some(l)), Some(Some(hold)), None) = (it.next(), it.next(), it.next(), it.next()) else { return None };
    (h >= 6 && l >= 8 && h <= 0xFFFF && l <= 0xFFFF && hold <= 0xFFFF).then_some((h as u16, l as u16, hold as u16))
}

impl Args<'_> {
    pub fn addresses(&self) -> &[u8] { &self.addresses[..self.address_count] }
}
