// What each client of sunxi_spi may send, by its badge (100004-MOB-0035): one bus, one chip select, an access. init
// mints each client with one of these badges; the service refuses by the badge alone, never by what a request says, and
// no client chooses its chip select. No `mind` here: init, sunxi_spi and tests/sunxi_spi_host.rs include it.
#![allow(dead_code)]

/// What a client may send on its chip select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// A flash's reads alone: the first byte written one of FLASH_READS, at most FLASH_WRITE_MAX bytes written. No
    /// program, erase, write-enable or status-write command reaches the chip.
    FlashRead,
    /// Any transfer.
    Any,
}

/// The flash commands a FlashRead badge may send: JEDEC ID, SFDP, read status, read, fast read.
pub const FLASH_READS: [u8; 5] = [0x9F, 0x5A, 0x05, 0x03, 0x0B];
/// The command, three address bytes and one dummy byte.
pub const FLASH_WRITE_MAX: usize = 5;

/// Chip select `cs` of the bus whose controller is at `bus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant { pub bus: u64, pub cs: u8, pub access: Access }

/// The H616's SPI0 (the Zero 3's NOR flash on chip select 0).
pub const H616_SPI0: u64 = 0x0501_0000;

/// spi_nor (100004-MOB-0035): the Zero 3's NOR flash, reads only (the maintainer: never written or erased).
pub const BADGE_NOR: u16 = 1;

const NOR: Grant = Grant { bus: H616_SPI0, cs: 0, access: Access::FlashRead };

/// The grant of `badge`; none for any badge not listed here, 0 among them.
pub fn grant(badge: u16) -> Option<Grant> {
    match badge { BADGE_NOR => Some(NOR), _ => None }
}

/// Whether an access allows `write` sent first.
pub fn shape(access: Access, write: &[u8]) -> bool {
    match access { Access::Any => true, Access::FlashRead => write.len() <= FLASH_WRITE_MAX && write.first().is_some_and(|c| FLASH_READS.contains(c)) }
}

/// The chip select `badge` may use on the bus at `bus` for a transfer that sends `write` first; None if refused.
pub fn allows(badge: u16, bus: u64, write: &[u8]) -> Option<u8> {
    grant(badge).filter(|g| g.bus == bus && shape(g.access, write)).map(|g| g.cs)
}
