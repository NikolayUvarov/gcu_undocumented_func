//! Qualcomm SMEM v12 partition table, item lookup/allocation and TCSR hardware mutex (100005-MOB-0045).
//! Layouts follow public Qualcomm SMEM v12 documentation and Linux's `drivers/soc/qcom/smem.c` (layouts only).
//! Verified against real POCO C40 (JR510) boot output (`mind_wcn smem` in `pil4.out`).
//! No `mind` here: usable from host tests and `#![no_std]` ring-3 services.
#![allow(dead_code)]

use crate::shm::{align8, Shared};

pub const SMEM_VERSION_OFF: usize = 64 + 7 * 4;
pub const SMEM_INITIALIZED_OFF: usize = 192;
pub const SMEM_FREE_OFFSET_OFF: usize = 196;
pub const SMEM_AVAILABLE_OFF: usize = 200;

pub const PTABLE_TAIL_SIZE: usize = 0x1000;
pub const PTABLE_MAGIC: u32 = 0x434F_5424; // "$TOC"
pub const PART_MAGIC: u32 = 0x5452_5024; // "$PRT"
pub const ITEM_CANARY: u16 = 0xA5A5;

pub const PTABLE_HEADER_SIZE: usize = 32;
pub const PTABLE_ENTRY_SIZE: usize = 48;
pub const PART_HEADER_SIZE: usize = 32;
pub const ITEM_HEADER_SIZE: usize = 16;

pub const HOST_APPS: u16 = 0;
pub const HOST_MODEM: u16 = 1;
pub const HOST_ADSP: u16 = 2;
pub const HOST_GLOBAL: u16 = 0xFFFE;
pub const HOST_INVALID: u16 = 0xFFFF;

pub const ITEM_SOCINFO: u16 = 137;
pub const ITEM_SMP2P_APPS_TO_MODEM: u16 = 428;
pub const ITEM_SMP2P_MODEM_TO_APPS: u16 = 435;
pub const ITEM_GLINK_NATIVE_DESC: u16 = 478;
pub const ITEM_GLINK_NATIVE_FIFO0: u16 = 479;
pub const ITEM_GLINK_NATIVE_FIFO1: u16 = 480;

pub const MAX_PARTITIONS: usize = 16;

/// Hardware spinlock protecting concurrent SMEM allocations across processors.
pub trait HwLock {
    fn try_lock(&mut self) -> bool;
    fn unlock(&mut self);
}

/// Qualcomm TCSR hardware mutex (e.g. JR510 `0x24D10000 + lock * 4`, AP writes `proc_id` = 1 and reads it back).
pub struct TcsrMutex<S: Shared> {
    pub regs: S,
    pub offset: usize,
    pub proc_id: u32,
}

impl<S: Shared> TcsrMutex<S> {
    pub fn new(regs: S, offset: usize, proc_id: u32) -> Self { Self { regs, offset, proc_id } }
}

impl<S: Shared> HwLock for TcsrMutex<S> {
    fn try_lock(&mut self) -> bool {
        if self.offset + 4 > self.regs.len() || self.proc_id == 0 { return false; }
        self.regs.write32(self.offset, self.proc_id);
        self.regs.read32(self.offset) == self.proc_id
    }
    fn unlock(&mut self) {
        if self.offset + 4 <= self.regs.len() { self.regs.write32(self.offset, 0); }
    }
}

/// One SMEM v12 partition from the `$TOC` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partition {
    pub offset: usize,
    pub size: usize,
    pub flags: u32,
    pub host0: u16,
    pub host1: u16,
    pub cacheline: u32,
}

impl Partition {
    /// Whether this partition connects `a` and `b` (in either host order).
    pub fn matches(&self, a: u16, b: u16) -> bool {
        (self.host0 == a && self.host1 == b) || (self.host0 == b && self.host1 == a)
    }
}

/// A located SMEM item inside the shared window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemSlice {
    pub item: u16,
    /// Byte offset of the item's payload within the SMEM window.
    pub offset: usize,
    /// Unpadded logical size (`padded_size - padding_data`).
    pub size: usize,
    /// Padded size stored in the header (multiple of 8).
    pub padded_size: usize,
}

/// Parsed SoC identity from global item 137 (`socinfo`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SocInfo {
    pub format: u32,
    pub id: u32,
    pub version: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooSmall,
    NotInitialized,
    BadVersion(u16),
    BadTocMagic(u32),
    NoPartition,
    BadPartitionMagic(u32),
    CorruptItem(usize),
    NoSpace,
    LockBusy,
    InvalidSize,
}

/// SMEM v12 view over a shared memory window.
pub struct Smem<S: Shared> {
    pub shm: S,
    pub version: u16,
    pub toc_version: u32,
    partitions: [Option<Partition>; MAX_PARTITIONS],
    count: usize,
}

impl<S: Shared> Smem<S> {
    /// Parses the SMEM v12 header and `$TOC` partition table without writing anything.
    pub fn open(shm: S) -> Result<Self, Error> {
        let len = shm.len();
        if len < PTABLE_TAIL_SIZE * 2 { return Err(Error::TooSmall); }
        let version = (shm.read32(SMEM_VERSION_OFF) >> 16) as u16;
        if version != 12 { return Err(Error::BadVersion(version)); }
        if shm.read32(SMEM_INITIALIZED_OFF) == 0 { return Err(Error::NotInitialized); }

        let toc = len - PTABLE_TAIL_SIZE;
        let magic = shm.read32(toc);
        if magic != PTABLE_MAGIC { return Err(Error::BadTocMagic(magic)); }
        let toc_version = shm.read32(toc + 4);
        let raw_count = shm.read32(toc + 8) as usize;
        let count = raw_count.min(MAX_PARTITIONS);

        let mut partitions = [None; MAX_PARTITIONS];
        for i in 0..count {
            let e = toc + PTABLE_HEADER_SIZE + i * PTABLE_ENTRY_SIZE;
            if e + PTABLE_ENTRY_SIZE > len { break; }
            let offset = shm.read32(e) as usize;
            let size = shm.read32(e + 4) as usize;
            let flags = shm.read32(e + 8);
            let hosts = shm.read32(e + 12);
            let cacheline = shm.read32(e + 16);
            if offset < len && size <= len - offset {
                partitions[i] = Some(Partition {
                    offset,
                    size,
                    flags,
                    host0: (hosts & 0xFFFF) as u16,
                    host1: (hosts >> 16) as u16,
                    cacheline,
                });
            }
        }
        Ok(Self { shm, version, toc_version, partitions, count })
    }

    pub fn partitions(&self) -> impl Iterator<Item = Partition> + '_ {
        self.partitions[..self.count].iter().flatten().copied()
    }

    /// Finds the partition connecting `(host0, host1)`.
    pub fn find_partition(&self, host0: u16, host1: u16) -> Option<Partition> {
        self.partitions().find(|p| p.matches(host0, host1))
    }

    /// Scans the uncached area of `part` for `item_id`.
    pub fn get_in_partition(&self, part: Partition, item_id: u16) -> Result<Option<ItemSlice>, Error> {
        if part.size < PART_HEADER_SIZE || part.offset % 8 != 0 ||
            part.offset.checked_add(part.size).is_none_or(|end| end > self.shm.len()) {
            return Err(Error::NoPartition);
        }
        let magic = self.shm.read32(part.offset);
        if magic != PART_MAGIC { return Err(Error::BadPartitionMagic(magic)); }
        let free_uncached = self.shm.read32(part.offset + 12) as usize;
        if free_uncached < PART_HEADER_SIZE || free_uncached > part.size || free_uncached % 8 != 0 {
            return Err(Error::CorruptItem(free_uncached));
        }
        let limit = free_uncached;
        let mut cursor = PART_HEADER_SIZE;
        while cursor + ITEM_HEADER_SIZE <= limit {
            let base = part.offset + cursor;
            let w0 = self.shm.read32(base);
            let canary = (w0 & 0xFFFF) as u16;
            if canary != ITEM_CANARY { return Err(Error::CorruptItem(cursor)); }
            let item = (w0 >> 16) as u16;
            let padded_size = self.shm.read32(base + 4) as usize;
            let pad = self.shm.read32(base + 8);
            let padding_data = (pad & 0xFFFF) as usize;
            let padding_hdr = (pad >> 16) as usize;
            let payload_off = cursor.checked_add(ITEM_HEADER_SIZE).and_then(|v| v.checked_add(padding_hdr)).ok_or(Error::CorruptItem(cursor))?;
            let next = payload_off.checked_add(padded_size).ok_or(Error::CorruptItem(cursor))?;
            if next > limit || payload_off % 8 != 0 || padded_size % 8 != 0 || padding_data > padded_size {
                return Err(Error::CorruptItem(cursor));
            }
            if item == item_id {
                let logical = padded_size.saturating_sub(padding_data);
                return Ok(Some(ItemSlice {
                    item,
                    offset: part.offset + payload_off,
                    size: logical,
                    padded_size,
                }));
            }
            cursor = next;
        }
        if cursor != limit { return Err(Error::CorruptItem(cursor)); }
        Ok(None)
    }

    /// Looks up `item_id` in the `(host0, host1)` partition, falling back to the global partition (`0xFFFE-0xFFFE`).
    pub fn get(&self, host0: u16, host1: u16, item_id: u16) -> Result<Option<ItemSlice>, Error> {
        if let Some(part) = self.find_partition(host0, host1) {
            if let Some(found) = self.get_in_partition(part, item_id)? { return Ok(Some(found)); }
        }
        if host0 != HOST_GLOBAL || host1 != HOST_GLOBAL {
            if let Some(global) = self.find_partition(HOST_GLOBAL, HOST_GLOBAL) {
                return self.get_in_partition(global, item_id);
            }
        }
        Ok(None)
    }

    /// Finds an existing item in `(host0, host1)` or allocates it in the partition's uncached area under `lock`.
    /// Existing items are returned as-is (the modem or bootloader may have created them first).
    pub fn alloc<L: HwLock>(
        &mut self,
        lock: &mut L,
        host0: u16,
        host1: u16,
        item_id: u16,
        size: usize,
        spin_limit: usize,
    ) -> Result<ItemSlice, Error> {
        if size == 0 { return Err(Error::InvalidSize); }
        let part = self.find_partition(host0, host1).ok_or(Error::NoPartition)?;
        if part.size < PART_HEADER_SIZE { return Err(Error::NoPartition); }

        let mut locked = false;
        for _ in 0..spin_limit.max(1) {
            if lock.try_lock() { locked = true; break; }
        }
        if !locked { return Err(Error::LockBusy); }

        let result = self.alloc_locked(part, item_id, size);
        lock.unlock();
        result
    }

    pub(crate) fn alloc_locked(&mut self, part: Partition, item_id: u16, size: usize) -> Result<ItemSlice, Error> {
        if let Some(existing) = self.get_in_partition(part, item_id)? {
            return Ok(existing);
        }
        let free_uncached = self.shm.read32(part.offset + 12) as usize;
        let free_cached_raw = self.shm.read32(part.offset + 16) as usize;
        let ceiling = if free_cached_raw == 0 || free_cached_raw > part.size { part.size } else { free_cached_raw };
        let padded = align8(size);
        let padding_data = padded - size;
        let total = ITEM_HEADER_SIZE.checked_add(padded).ok_or(Error::NoSpace)?;
        let new_free = free_uncached.checked_add(total).ok_or(Error::NoSpace)?;
        if free_uncached < PART_HEADER_SIZE || new_free > ceiling { return Err(Error::NoSpace); }

        let hdr = part.offset + free_uncached;
        let payload = hdr + ITEM_HEADER_SIZE;
        // Zero payload and write header before advancing offset_free_uncached so peers never see partial items.
        self.shm.zero(payload, padded);
        self.shm.write32(hdr, (ITEM_CANARY as u32) | ((item_id as u32) << 16));
        self.shm.write32(hdr + 4, padded as u32);
        self.shm.write32(hdr + 8, padding_data as u32); // padding_hdr = 0
        self.shm.write32(hdr + 12, 0);
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        self.shm.write32(part.offset + 12, new_free as u32);

        Ok(ItemSlice { item: item_id, offset: payload, size, padded_size: padded })
    }

    /// Reads SoC identity from item 137 in the global partition, if present.
    pub fn socinfo(&self) -> Option<SocInfo> {
        let item = self.get(HOST_GLOBAL, HOST_GLOBAL, ITEM_SOCINFO).ok()??;
        if item.padded_size < 12 { return None; }
        Some(SocInfo {
            format: self.shm.read32(item.offset),
            id: self.shm.read32(item.offset + 4),
            version: self.shm.read32(item.offset + 8),
        })
    }
}
