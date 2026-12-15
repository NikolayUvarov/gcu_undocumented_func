//! What init passes pmic_keys: the arbiter's compatible string, then `slave=`, `pon=` and `vol-up=` (a GPIO's number, or
//! `none`), each the POCO C40's when absent or out of range, and `backlight=` (1 to 2047: the level a short Power press
//! lights the screen at, when init lent the DSI host; absent: a tap only selects in the menu). No `mind` here: tests/pmic_keys_host.rs.

pub const COMPATIBLE: &str = "qcom,spmi-pmic-arb";

/// What init says: the compatible string, the PMIC's slave, its PON block and volume up's GPIO.
#[derive(Debug, PartialEq, Eq)]
pub struct Args<'a> { pub compatible: &'a str, pub slave: u8, pub pon: u16, pub vol_up: Option<u8>, pub backlight: Option<u16> }

fn number(text: &str) -> Option<u32> {
    match text.strip_prefix("0x") { Some(hex) => u32::from_str_radix(hex, 16).ok(), None => text.parse().ok() }
}

pub fn args(text: &str) -> Args<'_> {
    let mut args = Args { compatible: "", slave: 0, pon: 0x800, vol_up: Some(5), backlight: None };
    for word in text.split_whitespace() {
        if let Some(v) = word.strip_prefix("slave=") { if let Some(n) = number(v).filter(|&n| n < 16) { args.slave = n as u8; } }
        else if let Some(v) = word.strip_prefix("pon=") { if let Some(n) = number(v).filter(|&n| n <= 0xFF00 && n & 0xFF == 0) { args.pon = n as u16; } }
        else if let Some(v) = word.strip_prefix("vol-up=") { args.vol_up = if v == "none" { None } else { number(v).filter(|&n| (1..=0x40).contains(&n)).map(|n| n as u8).or(args.vol_up) }; }
        else if let Some(v) = word.strip_prefix("backlight=") { args.backlight = number(v).filter(|&n| (1..=0x7FF).contains(&n)).map(|n| n as u16); }
        else if word.contains(',') { args.compatible = word; }
    }
    args
}

