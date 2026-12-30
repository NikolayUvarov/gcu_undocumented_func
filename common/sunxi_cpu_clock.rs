// The Zero 3's CPU clock read at boot (100004-KRN-0372, made by MOB under KRN's number): PLL_CPUX, the CPUs' source and the
// SID's speed grade, each a read with mask 0 that writes nothing (100004-KRN-0367); one line, on the board's exact tuple.
#![allow(dead_code)]
use crate::{abi::PlatformNode, fdt, nodes};

/// The root's compatible strings (Linux v6.12, sun50i-h618-orangepi-zero3.dts).
pub const BOARD: [&str; 2] = ["xunlong,orangepi-zero3", "allwinner,sun50i-h618"];
/// The CCU and the SID: first compatible string and first range, as the tree gives them.
pub const CCU: (&str, u64, u64) = ("allwinner,sun50i-h616-ccu", 0x0300_1000, 0x1000);
pub const SID: (&str, u64, u64) = ("allwinner,sun50i-h616-sid", 0x0300_6000, 0x1000);
/// The three registers read, and no other.
pub const PLL_CPUX_CTRL: usize = 0x000;
pub const CPU_AXI_CFG: usize = 0x500;
/// The SID's `cpu-speed-grade@0`: the efuse values start at +0x200 (Linux's sunxi_sid, the A64's layout); two bytes.
pub const SPEED_GRADE: usize = 0x200;
/// The two bytes kept of the word read there; the rest is the chip's ID and is neither kept nor logged.
pub const SPEED_GRADE_MASK: u32 = 0xFFFF;

/// The table's CCU and SID records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Binding { pub ccu: usize, pub sid: usize }

/// Why the Zero 3's tuple was not bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The root is not the Zero 3's: nothing is read and nothing is said.
    Board,
    /// The CCU is not in the table with its range.
    Ccu,
    /// The SID is not in the table with its range.
    Sid,
}

fn first_range(record: &PlatformNode) -> Option<(u64, u64)> { (record.reg_count > 0).then(|| (record.regs[0][0], record.regs[0][1])) }

// Whether a property of NUL-ended strings is exactly `list`.
fn strings_are(value: Option<&[u8]>, list: &[&str]) -> bool {
    let Some(value) = value.and_then(|v| v.strip_suffix(&[0])) else { return false };
    value.split(|&b| b == 0).eq(list.iter().map(|s| s.as_bytes()))
}

/// The CCU and the SID in the kernel's table, on the Zero 3's root only.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<Binding, Refusal> {
    if !tree.at_path(b"/").is_some_and(|r| strings_are(r.prop("compatible"), &BOARD)) { return Err(Refusal::Board); }
    let at = |(compatible, base, size): (&str, u64, u64)| nodes::read(table).and_then(|(_, records)| {
        records.enumerate().find(|(_, r)| r.compatible() == compatible.as_bytes() && first_range(r) == Some((base, size))).map(|(i, _)| i)
    });
    Ok(Binding { ccu: at(CCU).ok_or(Refusal::Ccu)?, sid: at(SID).ok_or(Refusal::Sid)? })
}

/// The CPUs' source, CPU_AXI_CFG bits 26:24, by Linux v6.12's ccu-sun50i-h616.c (`cpux_parents`).
pub fn source(axi: u32) -> &'static str {
    match (axi >> 24) & 7 { 0 => "OSC24M", 1 => "OSC32K", 2 => "IOSC", 3 => "PLL_CPUX", 4 => "PLL_PERI0", _ => "RESERVED" }
}

/// PLL_CPUX's rate in kHz: 24 MHz x (N + 1) / 2^P, N bits 15:8, P bits 17:16 (100004-KRN-0372's plan).
pub fn pll_cpux_khz(pll: u32) -> u32 { 24_000 * (((pll >> 8) & 0xFF) + 1) >> ((pll >> 16) & 3) }

/// Whether PLL_CPUX is enabled (bit 31) and locked (bit 28).
pub fn pll_on(pll: u32) -> (bool, bool) { (pll & (1 << 31) != 0, pll & (1 << 28) != 0) }

/// The CPUs' clock in kHz from the source, when it is one of known rate.
pub fn cpu_khz(pll: u32, axi: u32) -> Option<u32> {
    match (axi >> 24) & 7 { 0 => Some(24_000), 3 => Some(pll_cpux_khz(pll)), _ => None }
}

/// The boot log's line, from the three values read.
pub fn line(out: &mut impl core::fmt::Write, pll: u32, axi: u32, grade_word: u32) -> core::fmt::Result {
    let (on, locked) = pll_on(pll);
    let (n, p) = (((pll >> 8) & 0xFF) + 1, 1u32 << ((pll >> 16) & 3));
    match cpu_khz(pll, axi) {
        Some(khz) => write!(out, "THE CPUS' CLOCK: {}.{:03} MHZ FROM {}", khz / 1000, khz % 1000, source(axi))?,
        None => write!(out, "THE CPUS' CLOCK: FROM {} ({}), RATE NOT KNOWN HERE", source(axi), (axi >> 24) & 7)?,
    }
    write!(out, "; PLL_CPUX 24 MHZ X {} / {} = {} KHZ, {}, {}; SPEED GRADE {:#06X}; PLL_CPUX_CTRL {:#010X}, CPU_AXI_CFG {:#010X}: READ ONLY, NOTHING WRITTEN",
        n, p, pll_cpux_khz(pll), if on { "ON" } else { "OFF" }, if locked { "LOCKED" } else { "NOT LOCKED" }, grade_word & SPEED_GRADE_MASK, pll, axi)
}
