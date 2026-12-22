//! Qualcomm glink-rpm transport over the RPM message RAM (100005-MOB-0045).
//! Parses the 256-byte TOC at the end of message RAM (`0trg`, `ap2r`/`r2ap`) and builds a `Link` for GLINK native.
//! XPU rule (confirmed on JR510 `w4w5-live`): only the TOC and AP-owned `ap2r`/`r2ap` FIFOs are ever accessed;
//! other entries in the TOC (such as `mp2r`) belong to remote processors and are never read.
#![allow(dead_code)]

use crate::shm::{Doorbell, Fifo, Link, Shared};

pub const TOC_SIZE: usize = 256;
pub const TOC_MAGIC: u32 = 0x6772_7430; // "0trg" (BE ASCII "grt0")
pub const ID_AP2R: u32 = 0x6170_3272; // "ap2r" (AP -> RPM TX FIFO)
pub const ID_R2AP: u32 = 0x7232_6170; // "r2ap" (RPM -> AP RX FIFO)
pub const RPM_TX_RESERVE: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooSmall,
    BadMagic(u32),
    MissingFifo,
    InvalidFifo,
}

/// Discovered `ap2r` (TX) and `r2ap` (RX) FIFO descriptors inside RPM message RAM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RpmFifos {
    pub tx: Fifo,
    pub rx: Fifo,
}

/// Parses the glink-rpm table of contents at the last 256 bytes of `ram`.
pub fn parse_toc(ram: &impl Shared) -> Result<RpmFifos, Error> {
    let len = ram.len();
    if len < TOC_SIZE { return Err(Error::TooSmall); }
    let toc = len - TOC_SIZE;
    let magic = ram.read32(toc);
    if magic != TOC_MAGIC { return Err(Error::BadMagic(magic)); }
    let count = ram.read32(toc + 4) as usize;
    let max_entries = (TOC_SIZE - 8) / 12;
    let mut tx = None;
    let mut rx = None;
    if count > max_entries { return Err(Error::InvalidFifo); }
    for i in 0..count {
        let e = toc + 8 + i * 12;
        let id = ram.read32(e);
        let off = ram.read32(e + 4) as usize;
        let size = ram.read32(e + 8) as usize;
        let fifo = Fifo { tail: off, head: off.saturating_add(4), data: off.saturating_add(8), length: size };
        if (id == ID_AP2R && tx.replace(fifo).is_some()) ||
            (id == ID_R2AP && rx.replace(fifo).is_some()) {
            return Err(Error::InvalidFifo);
        }
    }
    let (Some(tx), Some(rx)) = (tx, rx) else { return Err(Error::MissingFifo) };
    if !tx.fits(toc) || !rx.fits(toc) { return Err(Error::InvalidFifo); }
    Ok(RpmFifos { tx, rx })
}

/// Opens a GLINK `Link` over RPM message RAM using the parsed TOC.
pub fn open_link<S: Shared, D: Doorbell>(ram: S, door: D) -> Result<Link<S, D>, Error> {
    let fifos = parse_toc(&ram)?;
    Ok(Link { shm: ram, rx: fifos.rx, tx: fifos.tx, reserve: RPM_TX_RESERVE, door })
}
