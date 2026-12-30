// The A733's CPU clocks read at boot (205-DRV-0153, init's part asked of KRN): the CPU PLL block's registers, mask 0, nothing written.
#![allow(dead_code)]
use crate::{abi::PlatformNode, fdt, nodes};

/// The Orange Pi 4 Pro's root compatible strings, exactly.
pub const BOARD: [&str; 2] = ["xunlong,orangepi-4-pro", "arm,sun60iw2p1"];
/// The CPU PLL block: first compatible string and only range, as the board's tree gives them.
pub const CPUPLL: (&str, u64, u64) = ("allwinner,sun60iw2-cpupll", 0x0887_0000, 0x3034);
/// The board's crystal in kHz: Linux 5.15.147-sun60iw2 runs the CPU PLLs from its 26 MHz dcxo.
pub const DCXO_KHZ: u32 = 26_000;
/// The registers read (vendor ccu-sun60iw2-cpupll.c): each cluster's PLL and its CPU clock (mux 26:24, P 17:16).
pub const CLUSTERS: [(&str, usize, usize); 3] = [("LITTLE", 0x1000, 0x101C), ("BIG", 0x2000, 0x201C), ("DSU", 0x3000, 0x301C)];
pub const PLL_BACK: usize = 0x0000;

/// Why the CPU PLL block was not bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { Board, CpuPll }

fn only_range(record: &PlatformNode) -> Option<(u64, u64)> { (record.reg_count == 1).then(|| (record.regs[0][0], record.regs[0][1])) }

fn strings_are(value: Option<&[u8]>, list: &[&str]) -> bool {
    let Some(value) = value.and_then(|v| v.strip_suffix(&[0])) else { return false };
    value.split(|&b| b == 0).eq(list.iter().map(|s| s.as_bytes()))
}

/// The CPU PLL block's record in the kernel's table, on the Orange Pi 4 Pro's exact root only.
pub fn find(tree: &fdt::Tree, table: &[u8]) -> Result<usize, Refusal> {
    if !tree.at_path(b"/").is_some_and(|r| strings_are(r.prop("compatible"), &BOARD)) { return Err(Refusal::Board); }
    let (name, base, size) = CPUPLL;
    let (_, records) = nodes::read(table).ok_or(Refusal::CpuPll)?;
    let mut found = records.enumerate().filter(|(_, r)| r.compatible() == name.as_bytes() && only_range(r) == Some((base, size)));
    match (found.next(), found.next()) { (Some((i, _)), None) => Ok(i), _ => Err(Refusal::CpuPll) }
}

/// A cluster PLL's N (bits 15:8, no offset) and whether it is enabled (31) and locked (28).
pub fn pll(reg: u32) -> (u32, bool, bool) { ((reg >> 8) & 0xFF, reg & 1 << 31 != 0, reg & 1 << 28 != 0) }

/// The back-up PLL's rate: N (15:8) over M + 1 (3:0).
pub fn back_khz(reg: u32) -> u32 { DCXO_KHZ * ((reg >> 8) & 0xFF) / ((reg & 0xF) + 1) }

/// A cluster's source name from its CPU clock register (bits 26:24).
pub fn source(cpu: u32) -> &'static str {
    match (cpu >> 24) & 7 { 0..=2 => "DCXO", 3 => "ITS PLL", 4 => "PLL_PERI0_2X", 5 => "PLL_CPU_BACK", _ => "RESERVED" }
}

/// A cluster's clock in kHz when its source's rate is known here: the crystal, its PLL over 2^P, or the back-up PLL.
pub fn cluster_khz(pll_reg: u32, cpu: u32, back: u32) -> Option<u32> {
    match (cpu >> 24) & 7 {
        0..=2 => Some(DCXO_KHZ),
        3 => Some((DCXO_KHZ * pll(pll_reg).0) >> ((cpu >> 16) & 3)),
        5 => Some(back_khz(back)),
        _ => None,
    }
}

/// The boot log's line from the seven values read: each cluster's clock, then the raw registers.
pub fn line(out: &mut impl core::fmt::Write, regs: [(u32, u32); 3], back: u32) -> core::fmt::Result {
    out.write_str("THE A733'S CPU CLOCKS AS THE FIRMWARE LEFT THEM:")?;
    for (i, &(name, _, _)) in CLUSTERS.iter().enumerate() {
        let (p, c) = regs[i];
        let (n, on, locked) = pll(p);
        match cluster_khz(p, c, back) {
            Some(khz) => write!(out, " {} {}.{:03} MHZ FROM {}", name, khz / 1000, khz % 1000, source(c))?,
            None => write!(out, " {} FROM {}, RATE NOT KNOWN HERE", name, source(c))?,
        }
        write!(out, " (PLL N {} {} {});", n, if on { "ON" } else { "OFF" }, if locked { "LOCKED" } else { "NOT LOCKED" })?;
    }
    write!(out, " 26 MHZ CRYSTAL; REGISTERS {:#010X}/{:#010X} {:#010X}/{:#010X} {:#010X}/{:#010X} BACK {:#010X}: READ ONLY, NOTHING WRITTEN",
        regs[0].0, regs[0].1, regs[1].0, regs[1].1, regs[2].0, regs[2].1, back)
}
