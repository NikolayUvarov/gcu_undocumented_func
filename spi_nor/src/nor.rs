//! A SPI NOR flash read through its bus, reads only (100004-MOB-0035): its JEDEC ID (0x9F), its SFDP header (0x5A), its
//! status (0x05) and its bytes (0x03 with three address bytes), as JESD216 and every 25-series datasheet give them. No
//! command here writes, erases or changes the chip. No `mind` here: tests/sunxi_spi_host.rs.
#![allow(dead_code)]

/// The flash's bus: one transaction, `write` then `read.len()` bytes.
pub trait Bus {
    type Error;
    fn transfer(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Self::Error>;
}

pub const JEDEC_ID: u8 = 0x9F;
pub const SFDP: u8 = 0x5A;
pub const READ_STATUS: u8 = 0x05;
pub const READ: u8 = 0x03;
/// The most one read asks of the bus (spi.wit's `bytes<4096>`).
pub const CHUNK: usize = 4096;

/// The manufacturer named by the JEDEC ID's first byte (JEP106, bank 1 and the Zbit's), where known.
pub fn maker(id: u8) -> Option<&'static str> {
    match id { 0xEF => Some("WINBOND"), 0xC8 => Some("GIGADEVICE"), 0xC2 => Some("MACRONIX"), 0x20 => Some("MICRON/XMC"), 0x5E => Some("ZBIT"), 0x0B => Some("XTX"), 0x85 => Some("PUYA"), 0x68 => Some("BOYA"), 0x1C => Some("EON"), 0x9D => Some("ISSI"), _ => None }
}

/// The capacity the JEDEC ID's third byte gives, 2^n bytes, for 16 <= n <= 31.
pub fn capacity(id: [u8; 3]) -> Option<u64> { (16..=31).contains(&id[2]).then(|| 1u64 << id[2]) }

pub fn jedec<B: Bus>(bus: &mut B) -> Result<[u8; 3], B::Error> {
    let mut id = [0u8; 3];
    bus.transfer(&[JEDEC_ID], &mut id)?;
    Ok(id)
}

/// The SFDP header's eight bytes: "SFDP", the minor and major revision, the number of parameter headers less one.
pub fn sfdp<B: Bus>(bus: &mut B) -> Result<[u8; 8], B::Error> {
    let mut h = [0u8; 8];
    bus.transfer(&[SFDP, 0, 0, 0, 0], &mut h)?;
    Ok(h)
}

pub fn status<B: Bus>(bus: &mut B) -> Result<u8, B::Error> {
    let mut s = [0u8; 1];
    bus.transfer(&[READ_STATUS], &mut s)?;
    Ok(s[0])
}

/// `out.len()` bytes from `address` (below 16 MiB: three address bytes), in reads of at most CHUNK.
pub fn read<B: Bus>(bus: &mut B, address: u32, out: &mut [u8]) -> Result<(), B::Error> {
    for (i, chunk) in out.chunks_mut(CHUNK).enumerate() {
        let a = address + (i * CHUNK) as u32;
        bus.transfer(&[READ, (a >> 16) as u8, (a >> 8) as u8, a as u8], chunk)?;
    }
    Ok(())
}
