//! Qualcomm GLINK over SMEM transport (100005-MOB-0045).
//! Allocates or adopts the SMEM descriptor (item 478, 32 bytes) and the two 16 KiB FIFOs (items 479 TX, 480 RX)
//! in the Apps-Modem partition, matching JR510 hardware (`pil4.out` partition `0000-0001`).
#![allow(dead_code)]

use crate::shm::{Doorbell, Fifo, Link, Shared};
use crate::smem::{self, HwLock, Smem, HOST_APPS, ITEM_GLINK_NATIVE_DESC, ITEM_GLINK_NATIVE_FIFO0, ITEM_GLINK_NATIVE_FIFO1};

pub const DESC_SIZE: usize = 32;
pub const DEFAULT_FIFO_SIZE: usize = 0x4000; // 16 KiB, matching pil4.out 480(0x4000)
pub const SMEM_TX_RESERVE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Smem(smem::Error),
    DescTooSmall,
    FifoTooSmall,
}

impl From<smem::Error> for Error {
    fn from(e: smem::Error) -> Self { Self::Smem(e) }
}

/// Discovered/allocated GLINK SMEM FIFO descriptors (offsets inside the SMEM window).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SmemFifos {
    pub desc_offset: usize,
    pub tx: Fifo,
    pub rx: Fifo,
}

/// Allocates or adopts items 478 (descriptor), 479 (FIFO_0, AP -> remote) and 480 (FIFO_1, remote -> AP)
/// for edge `(HOST_APPS, remote_pid)`.
pub fn setup_fifos<S: Shared, L: HwLock>(
    smem: &mut Smem<S>,
    lock: &mut L,
    remote_pid: u16,
    fifo_size: usize,
    spin_limit: usize,
) -> Result<SmemFifos, Error> {
    let desc = smem.alloc(lock, HOST_APPS, remote_pid, ITEM_GLINK_NATIVE_DESC, DESC_SIZE, spin_limit)?;
    if desc.padded_size < 16 { return Err(Error::DescTooSmall); }
    let tx_item = smem.alloc(lock, HOST_APPS, remote_pid, ITEM_GLINK_NATIVE_FIFO0, fifo_size, spin_limit)?;
    let rx_item = smem.alloc(lock, HOST_APPS, remote_pid, ITEM_GLINK_NATIVE_FIFO1, fifo_size, spin_limit)?;
    if tx_item.padded_size < 16 || rx_item.padded_size < 16 { return Err(Error::FifoTooSmall); }

    let tx = Fifo {
        tail: desc.offset,
        head: desc.offset + 4,
        data: tx_item.offset,
        length: tx_item.padded_size,
    };
    let rx = Fifo {
        tail: desc.offset + 8,
        head: desc.offset + 12,
        data: rx_item.offset,
        length: rx_item.padded_size,
    };
    if !tx.fits(smem.shm.len()) || !rx.fits(smem.shm.len()) { return Err(Error::FifoTooSmall); }
    Ok(SmemFifos { desc_offset: desc.offset, tx, rx })
}

/// Wraps an SMEM window, its GLINK FIFOs and an APCS doorbell into a GLINK `Link`.
pub fn open_link<S: Shared, D: Doorbell>(shm: S, fifos: SmemFifos, door: D) -> Link<S, D> {
    Link { shm, rx: fifos.rx, tx: fifos.tx, reserve: SMEM_TX_RESERVE, door }
}
