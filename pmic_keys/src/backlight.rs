//! The POCO C40's backlight through its panel (100005-DRV-0144, for the maintainer's short Power press, 2026-12-13): the
//! BOE NT36525B takes its brightness as DCS 0x51 over DSI (Xiaomi's frost tree: `backlight-type = <1>`, MIPI; maximum
//! 0x7FF), sent by the JR510's DSI host, a Synopsys DesignWare MIPI DSI (`jlq,dw-mipi-dsi` at 0x30620000), while it runs
//! in the video mode the bootloader left. As the stock driver (jlq_dsi_panel.c, jlq_mipi_set_brightness): the page
//! select (generic long writes FF 10, FB 01), then, for 0, its "bl off pre" (53 24), then 51 with the level's high four
//! bits and low byte. Only the generic packet FIFO is written (GEN_PLD_DATA, GEN_HDR), each wait bounded; nothing of the
//! video timing. Shown on the phone from U-Boot on 2026-12-13 (session mob43-dsi2: dark, then lit). No `mind` here:
//! tests/pmic_keys_host.rs.
#![allow(dead_code)]

pub const CMD_MODE_CFG: usize = 0x68;
pub const GEN_HDR: usize = 0x6C;
pub const GEN_PLD_DATA: usize = 0x70;
pub const CMD_PKT_STATUS: usize = 0x74;
pub const GEN_CMD_EMPTY: u32 = 1 << 0;
pub const GEN_CMD_FULL: u32 = 1 << 1;
pub const GEN_PLD_W_EMPTY: u32 = 1 << 2;
pub const GEN_PLD_W_FULL: u32 = 1 << 3;
const PHY_STATUS: usize = 0xb0;
/// The registers' span the driver uses.
pub const SPAN: usize = PHY_STATUS + 4;

// Sparse observations around the blanking interval and the delayed radio probe (100005-MOB-0069).
pub fn observe<B: Bus>(bus: &mut B, now: u64, next: &mut usize) -> Option<[u32; 5]> {
    const AT_MS: &[u64] = &[0, 24_000, 32_000, 65_000, 90_000, 98_000, 115_000, 140_000];
    if now < *AT_MS.get(*next)? { return None; }
    while AT_MS.get(*next).is_some_and(|&at| now >= at) { *next += 1; }
    Some([0x04, 0x34, 0x38, CMD_PKT_STATUS, PHY_STATUS].map(|offset| bus.read(offset)))
}
/// DSI data types: a generic long write and a DCS long write.
pub const GENERIC_LONG: u8 = 0x29;
pub const DCS_LONG: u8 = 0x39;
/// The panel's highest level (`backlight-max-level`).
pub const MAX: u16 = 0x7FF;
/// The level a short Power press lights the screen at when init names none: half of the panel's range.
pub const DEFAULT_ON: u16 = 0x400;
const POLLS: u32 = 100_000;

pub trait Bus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The command FIFO stayed full, or never drained: (the status read last).
    Fifo(u32),
    /// The payload FIFO stayed full: (the status read last).
    Payload(u32),
    /// A payload longer than one packet here takes.
    TooLong,
}

fn wait<B: Bus>(bus: &mut B, done: impl Fn(u32) -> bool) -> Result<(), u32> {
    let mut last = 0;
    for _ in 0..POLLS { last = bus.read(CMD_PKT_STATUS); if done(last) { return Ok(()); } }
    Err(last)
}

/// One long packet of `kind` on virtual channel 0: the payload in little-endian words, then the header.
pub fn long<B: Bus>(bus: &mut B, kind: u8, payload: &[u8]) -> Result<(), Fault> {
    if payload.len() > 16 { return Err(Fault::TooLong); }
    for chunk in payload.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        bus.write(GEN_PLD_DATA, u32::from_le_bytes(word));
        wait(bus, |s| s & GEN_PLD_W_FULL == 0).map_err(Fault::Payload)?;
    }
    wait(bus, |s| s & GEN_CMD_FULL == 0).map_err(Fault::Fifo)?;
    bus.write(GEN_HDR, (payload.len() as u32) << 8 | kind as u32);
    wait(bus, |s| s & (GEN_CMD_EMPTY | GEN_PLD_W_EMPTY) == GEN_CMD_EMPTY | GEN_PLD_W_EMPTY).map_err(Fault::Fifo)
}

/// The DCS 0x51 bytes of `level` as the stock driver maps a Novatek's (novatek_map_bl): its high four bits, its low byte.
pub fn brightness_bytes(level: u16) -> [u8; 3] { let level = level.min(MAX); [0x51, (level >> 8) as u8 & 0xF, level as u8] }

// The last requested level cannot tell us whether the panel is still lit.
pub fn for_menu<B: Bus>(screen: &mut Option<(B, u16, bool)>) -> Result<(), Fault> {
    if let Some((bus, level, lit)) = screen {
        set(bus, *level)?;
        *lit = true;
    }
    Ok(())
}

/// The panel's brightness set to `level` (0: the backlight off), in the stock driver's order.
pub fn set<B: Bus>(bus: &mut B, level: u16) -> Result<(), Fault> {
    long(bus, GENERIC_LONG, &[0xFF, 0x10])?;
    long(bus, GENERIC_LONG, &[0xFB, 0x01])?;
    if level == 0 { long(bus, GENERIC_LONG, &[0x53, 0x24])?; }
    long(bus, DCS_LONG, &brightness_bytes(level))
}
