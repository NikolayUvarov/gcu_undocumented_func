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
    Layout,
    AlreadyOwned,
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
    if desc.size < 16 { return Err(Error::DescTooSmall); }
    let tx_item = smem.alloc(lock, HOST_APPS, remote_pid, ITEM_GLINK_NATIVE_FIFO0, fifo_size, spin_limit)?;
    let rx_item = smem.alloc(lock, HOST_APPS, remote_pid, ITEM_GLINK_NATIVE_FIFO1, fifo_size, spin_limit)?;
    checked_fifos(smem.shm.len(), desc, tx_item, rx_item)
}

/// Only the modem owns 478, 480 and 435. A missing item means wait, an existing AP item means refuse.
pub fn claim_jr510<S: Shared, L: HwLock>(
    smem: &mut Smem<S>,
    lock: &mut L,
) -> Result<Option<(SmemFifos, usize, usize)>, Error> {
    if !lock.try_lock() { return Ok(None); }
    core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
    let result = claim_locked(smem);
    core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
    lock.unlock();
    result
}

fn claim_locked<S: Shared>(smem: &mut Smem<S>) -> Result<Option<(SmemFifos, usize, usize)>, Error> {
    use crate::smem::{HOST_MODEM, ITEM_HEADER_SIZE, ITEM_SMP2P_APPS_TO_MODEM, ITEM_SMP2P_MODEM_TO_APPS};
    use crate::smp2p::ITEM_SIZE;
    use crate::shm::align8;

    let part = smem.find_partition(HOST_APPS, HOST_MODEM).ok_or(smem::Error::NoPartition)?;
    if part.offset != 0x153000 || part.size != 0x7c000 || smem.shm.len() != 0x200000 ||
        smem.shm.read32(part.offset + 4) != 1 << 16 || smem.shm.read32(part.offset + 8) as usize != part.size {
        return Err(Error::Layout);
    }
    let get = |id| smem.get_in_partition(part, id);
    if get(ITEM_SMP2P_APPS_TO_MODEM)?.is_some() || get(ITEM_GLINK_NATIVE_FIFO0)?.is_some() {
        return Err(Error::AlreadyOwned);
    }
    let (Some(desc), Some(rx), Some(input)) = (
        get(ITEM_GLINK_NATIVE_DESC)?, get(ITEM_GLINK_NATIVE_FIFO1)?, get(ITEM_SMP2P_MODEM_TO_APPS)?,
    ) else { return Ok(None); };
    if desc.size != DESC_SIZE || desc.padded_size != DESC_SIZE ||
        rx.size != DEFAULT_FIFO_SIZE || rx.padded_size != DEFAULT_FIFO_SIZE ||
        input.size != ITEM_SIZE || input.padded_size != align8(ITEM_SIZE) {
        return Err(Error::Layout);
    }
    let version = smem.shm.read32(input.offset + 4);
    if version == 0 { return Ok(None); }
    core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
    let counts = smem.shm.read32(input.offset + 12);
    if version != 0x101 || smem.shm.read32(input.offset) != crate::smp2p::MAGIC ||
        smem.shm.read32(input.offset + 8) != 1 || counts & 0xffff != 16 || counts >> 16 > 16 {
        return Err(Error::Layout);
    }
    if (0..4).any(|i| smem.shm.read32(desc.offset + 4 * i) != 0) {
        return Err(Error::AlreadyOwned);
    }
    let free = smem.shm.read32(part.offset + 12) as usize;
    let ceiling = smem.shm.read32(part.offset + 16) as usize;
    let needed = 2 * ITEM_HEADER_SIZE + align8(ITEM_SIZE) + DEFAULT_FIFO_SIZE;
    if ceiling > part.size || ceiling.saturating_sub(free) < needed {
        return Err(smem::Error::NoSpace.into());
    }
    let out = smem.alloc_locked(part, ITEM_SMP2P_APPS_TO_MODEM, ITEM_SIZE)?;
    let tx = smem.alloc_locked(part, ITEM_GLINK_NATIVE_FIFO0, DEFAULT_FIFO_SIZE)?;
    let fifos = checked_fifos(smem.shm.len(), desc, tx, rx)?;
    Ok(Some((fifos, out.offset, input.offset)))
}

fn checked_fifos(
    len: usize, desc: smem::ItemSlice, tx_item: smem::ItemSlice, rx_item: smem::ItemSlice,
) -> Result<SmemFifos, Error> {
    if desc.size < 16 { return Err(Error::DescTooSmall); }
    if tx_item.size < 16 || rx_item.size < 16 { return Err(Error::FifoTooSmall); }

    let tx = Fifo {
        tail: desc.offset,
        head: desc.offset + 4,
        data: tx_item.offset,
        length: tx_item.size,
    };
    let rx = Fifo {
        tail: desc.offset + 8,
        head: desc.offset + 12,
        data: rx_item.offset,
        length: rx_item.size,
    };
    if !tx.fits(len) || !rx.fits(len) { return Err(Error::FifoTooSmall); }
    Ok(SmemFifos { desc_offset: desc.offset, tx, rx })
}

/// Wraps an SMEM window, its GLINK FIFOs and an APCS doorbell into a GLINK `Link`.
pub fn open_link<S: Shared, D: Doorbell>(shm: S, fifos: SmemFifos, door: D) -> Link<S, D> {
    Link { shm, rx: fifos.rx, tx: fifos.tx, reserve: SMEM_TX_RESERVE, door }
}
