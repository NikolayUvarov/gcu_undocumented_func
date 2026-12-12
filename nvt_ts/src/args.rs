//! What init passes nvt_ts: the panel's compatible string, then `clock=` (the SPI controller's input clock in Hz, as init
//! set it), `spi-hz=`, `cs=` and `irq=` (GPIOs), `width=` and `height=` (the panel's resolution), `swrst=` and `rd-fast=`
//! (the chip's reset and fast-read registers) and `firmware=` (`lv` or `std`: which of the phone's two firmware files),
//! each the POCO C40's (Xiaomi's frost tree, dsi_panel_boe_nt36525b_lv.dts) when absent or out of range. No `mind` here:
//! tests/nvt_ts_host.rs.
#![allow(dead_code)]

pub const COMPATIBLE: &str = "novatek,NVT-ts-spi";

/// A firmware file the driver takes: its name under data/firmware/novatek/, its size and SHA-256, as
/// scripts/firmware/nt36525b.py pins it from MIUI's vendor_boot.
pub struct Pinned { pub name: &'static str, pub bytes: usize, pub sha256: [u8; 32] }

/// The BOE NT36525B panel's "lv" firmware (`novatek_ts_fw_lv.bin`, the one the frost kernel's novatek.ko asks for).
pub const FIRMWARE_LV: Pinned = Pinned { name: "novatek_ts_fw_lv.bin", bytes: 118_784, sha256: [
    0x7e, 0xee, 0x0b, 0x71, 0xd8, 0x73, 0x3f, 0xc8, 0x4d, 0x1a, 0xe7, 0xa4, 0x38, 0x5b, 0x40, 0x17,
    0x11, 0xe0, 0x93, 0x37, 0x41, 0x0c, 0x68, 0x8a, 0xf2, 0x1b, 0x07, 0xde, 0x13, 0x75, 0xb0, 0x8e,
] };
/// The other NT36525B firmware MIUI carries (`novatek_ts_fw.bin`).
pub const FIRMWARE_STD: Pinned = Pinned { name: "novatek_ts_fw.bin", bytes: 118_784, sha256: [
    0x6b, 0xca, 0x0c, 0xaa, 0x5a, 0x34, 0x5f, 0x78, 0x36, 0x72, 0xa0, 0x53, 0x67, 0x54, 0x9a, 0x4d,
    0x4c, 0x5d, 0xf1, 0xec, 0x1e, 0xad, 0xd7, 0xfb, 0xfb, 0x12, 0x20, 0x2d, 0x64, 0xf4, 0x71, 0x59,
] };
pub const FIRMWARE_DIR: &str = "data/firmware/novatek/";

#[derive(Debug, PartialEq, Eq)]
pub struct Args<'a> {
    pub compatible: &'a str,
    /// None: not given; the driver then assumes DEFAULT_CLOCK_HZ and says so.
    pub clock_hz: Option<u32>,
    pub spi_hz: u32,
    pub cs: u8,
    pub irq: u8,
    pub width: u16,
    pub height: u16,
    pub swrst: u32,
    pub rd_fast: u32,
    pub lv: bool,
}

/// ssi1's clock as the frost tree's divider gives it at its least: pll_comm's 800 MHz over 10.
pub const DEFAULT_CLOCK_HZ: u32 = 80_000_000;

fn number(text: &str) -> Option<u32> {
    match text.strip_prefix("0x") { Some(hex) => u32::from_str_radix(hex, 16).ok(), None => text.parse().ok() }
}

pub fn args(text: &str) -> Args<'_> {
    let mut a = Args { compatible: "", clock_hz: None, spi_hz: 10_000_000, cs: 65, irq: 9, width: 720, height: 1650, swrst: 0x3F0FE, rd_fast: 0x3F310, lv: true };
    for word in text.split_whitespace() {
        let Some((key, value)) = word.split_once('=') else { if word.contains(',') { a.compatible = word; } continue };
        let n = number(value);
        match key {
            "clock" => a.clock_hz = n.filter(|&n| n >= 1_000_000).or(a.clock_hz),
            "spi-hz" => if let Some(n) = n.filter(|&n| (100_000..=20_000_000).contains(&n)) { a.spi_hz = n },
            "cs" => if let Some(n) = n.filter(|&n| n < 128) { a.cs = n as u8 },
            "irq" => if let Some(n) = n.filter(|&n| n < 128) { a.irq = n as u8 },
            "width" => if let Some(n) = n.filter(|&n| (2..4096).contains(&n)) { a.width = n as u16 },
            "height" => if let Some(n) = n.filter(|&n| (2..4096).contains(&n)) { a.height = n as u16 },
            "swrst" => if let Some(n) = n.filter(|&n| n != 0 && n < 1 << 23) { a.swrst = n },
            "rd-fast" => if let Some(n) = n.filter(|&n| n < 1 << 23) { a.rd_fast = n },
            "firmware" => a.lv = value != "std",
            _ => {}
        }
    }
    a
}
