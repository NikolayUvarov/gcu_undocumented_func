//! The EMAC's two descriptor lists in the DMA region init lends (H616 manual, 6.3.4 to 6.3.6): four words a descriptor
//! (status, control and size, buffer, next), each list a circle closed by its last `next`, one 2 KiB buffer a
//! descriptor and one frame a descriptor. Addresses are 32-bit, so the region must lie below 4 GiB. No `mind` here, so
//! the host tests drive it against a model of the EMAC's DMA (tests/sun8i_emac_host.rs).
#![allow(dead_code)] // the hardware's full layout: init's request and the host tests use what the driver does not
use core::ptr::{self, NonNull};

pub const TX_SLOTS: usize = 64;
pub const RX_SLOTS: usize = 128;
pub const DESCRIPTOR_BYTES: usize = 16;
pub const BUFFER_BYTES: usize = 2048;
/// The size a receive descriptor offers: BUF_SIZE is 11 bits, and a word multiple is kept.
pub const RX_BUFFER_SIZE: usize = 2044;
pub const TX_RING_OFFSET: usize = 0;
pub const RX_RING_OFFSET: usize = TX_SLOTS * DESCRIPTOR_BYTES;
pub const TX_BUFFERS_OFFSET: usize = 4096;
pub const RX_BUFFERS_OFFSET: usize = TX_BUFFERS_OFFSET + TX_SLOTS * BUFFER_BYTES;
/// The DMA region asked of init: 388 KiB.
pub const DMA_BYTES: usize = RX_BUFFERS_OFFSET + RX_SLOTS * BUFFER_BYTES;
pub const MIN_FRAME: usize = 14;
pub const MAX_FRAME: usize = 1514;
const WIRE_MIN: usize = 60; // the shortest frame on the wire without its FCS; shorter ones are padded here
const FCS_BYTES: usize = 4;

// The first word: the DMA owns the descriptor while OWN is set (both lists).
pub const OWN: u32 = 1 << 31;
// The second word of a transmit descriptor.
pub const TX_INT: u32 = 1 << 31;
pub const TX_LAST: u32 = 1 << 30;
pub const TX_FIRST: u32 = 1 << 29;
pub const TX_SIZE: u32 = 0x7FF;
/// Transmit status errors: header and payload checksums, length, carrier lost, the two collision aborts, deferral, underflow.
pub const TX_ERRORS: u32 = (1 << 16) | (1 << 14) | (1 << 12) | (1 << 10) | (1 << 9) | (1 << 8) | (1 << 2) | (1 << 1);
// The first word of a receive descriptor once the DMA gave it back.
pub const RX_DA_FAIL: u32 = 1 << 30;
pub const RX_LENGTH_SHIFT: u32 = 16;
pub const RX_LENGTH: u32 = 0x3FFF;
pub const RX_FIRST: u32 = 1 << 9;
pub const RX_LAST: u32 = 1 << 8;
/// Receive errors that drop a frame: DA and SA filters failed, buffer short, overflow, late collision, length, PHY error,
/// CRC. The header and payload checksum bits (7, 0) only say what CHECK_CRC found, which is off.
pub const RX_ERRORS: u32 = RX_DA_FAIL | (1 << 14) | (1 << 13) | (1 << 11) | (1 << 6) | (1 << 4) | (1 << 3) | (1 << 1);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegionError { Null, Alignment, TooSmall, AddressRange }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SendError { FrameLength, Full, DeviceOwned }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropReason { Hardware, Fragment, Length }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Received { Empty, Frame(usize), Dropped { reason: DropReason, status: u32 }, OutputTooSmall { needed: usize } }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Completion { pub slot: usize, pub status: u32 }

/// Orders the CPU's writes to DMA memory before what follows: a descriptor handed over, or the register that starts the DMA.
#[inline(always)]
pub fn dma_wmb() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dmb oshst", options(nostack, preserves_flags)) }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}

/// Orders a descriptor's status read before the reads of what the DMA wrote with it.
#[inline(always)]
pub fn dma_rmb() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dmb oshld", options(nostack, preserves_flags)) }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}

// The region is borrowed: dropping Rings neither stops the DMA nor frees the memory.
pub struct Rings { base: NonNull<u8>, physical: u32, tx_next: usize, tx_done: usize, tx_used: usize, rx_next: usize }

impl Rings {
    /// Lays out both lists in a region the EMAC's DMA does not use yet: every receive descriptor given to the DMA.
    /// # Safety
    /// `base` maps at least `bytes` writable bytes at the DMA address `physical`, uncached or coherent, used by nothing
    /// else but this object and the EMAC; the EMAC's DMA is stopped now and is stopped again before the region is reused.
    pub unsafe fn initialize(base: *mut u8, bytes: usize, physical: u64) -> Result<Self, RegionError> {
        let base = NonNull::new(base).ok_or(RegionError::Null)?;
        if base.as_ptr() as usize % BUFFER_BYTES != 0 || physical % BUFFER_BYTES as u64 != 0 { return Err(RegionError::Alignment); }
        if bytes < DMA_BYTES { return Err(RegionError::TooSmall); }
        if physical == 0 || physical.checked_add(DMA_BYTES as u64).is_none_or(|end| end > 1 << 32) || (base.as_ptr() as usize).checked_add(DMA_BYTES).is_none() {
            return Err(RegionError::AddressRange);
        }
        let mut rings = Self { base, physical: physical as u32, tx_next: 0, tx_done: 0, tx_used: 0, rx_next: 0 };
        ptr::write_bytes(base.as_ptr(), 0, DMA_BYTES);
        for slot in 0..TX_SLOTS {
            rings.write(TX_RING_OFFSET, slot, 2, rings.buffer(TX_BUFFERS_OFFSET, slot));
            rings.write(TX_RING_OFFSET, slot, 3, rings.next(TX_RING_OFFSET, slot, TX_SLOTS));
        }
        for slot in 0..RX_SLOTS {
            rings.write(RX_RING_OFFSET, slot, 3, rings.next(RX_RING_OFFSET, slot, RX_SLOTS));
            rings.rearm(slot);
        }
        Ok(rings)
    }

    /// The transmit list's first descriptor, for EMAC_TX_DMA_LIST.
    pub fn tx_list(&self) -> u32 { self.physical + TX_RING_OFFSET as u32 }
    /// The receive list's first descriptor, for EMAC_RX_DMA_LIST.
    pub fn rx_list(&self) -> u32 { self.physical + RX_RING_OFFSET as u32 }
    pub fn tx_pending(&self) -> usize { self.tx_used }
    /// Whether the next receive descriptor is one the DMA gave back.
    pub fn ready(&self) -> bool { self.read(RX_RING_OFFSET, self.rx_next, 0) & OWN == 0 }

    /// Puts one frame in the next transmit descriptor and hands it to the DMA; the caller then starts the TX DMA.
    pub fn send(&mut self, frame: &[u8]) -> Result<usize, SendError> {
        if !(MIN_FRAME..=MAX_FRAME).contains(&frame.len()) { return Err(SendError::FrameLength); }
        if self.tx_used == TX_SLOTS { return Err(SendError::Full); }
        let slot = self.tx_next;
        if self.read(TX_RING_OFFSET, slot, 0) & OWN != 0 { return Err(SendError::DeviceOwned); }
        let length = frame.len().max(WIRE_MIN);
        unsafe {
            let buffer = self.base.as_ptr().add(TX_BUFFERS_OFFSET + slot * BUFFER_BYTES);
            ptr::copy_nonoverlapping(frame.as_ptr(), buffer, frame.len());
            ptr::write_bytes(buffer.add(frame.len()), 0, length - frame.len());
        }
        self.write(TX_RING_OFFSET, slot, 2, self.buffer(TX_BUFFERS_OFFSET, slot));
        self.write(TX_RING_OFFSET, slot, 1, TX_INT | TX_LAST | TX_FIRST | length as u32);
        dma_wmb();
        self.write(TX_RING_OFFSET, slot, 0, OWN);
        dma_wmb();
        self.tx_next = (slot + 1) % TX_SLOTS;
        self.tx_used += 1;
        Ok(slot)
    }

    /// Takes back the oldest sent descriptor once the DMA cleared its OWN; its status says whether the frame left.
    pub fn reclaim(&mut self) -> Option<Completion> {
        if self.tx_used == 0 { return None; }
        let slot = self.tx_done;
        let status = self.read(TX_RING_OFFSET, slot, 0);
        if status & OWN != 0 { return None; }
        dma_rmb();
        self.write(TX_RING_OFFSET, slot, 1, 0);
        self.tx_done = (slot + 1) % TX_SLOTS;
        self.tx_used -= 1;
        Some(Completion { slot, status })
    }

    /// Looks at the next receive descriptor: a frame copied out without its FCS, a frame dropped, or nothing yet. The
    /// descriptor goes back to the DMA either way; the caller resumes a suspended RX DMA after.
    pub fn receive(&mut self, output: &mut [u8]) -> Received {
        let slot = self.rx_next;
        let status = self.read(RX_RING_OFFSET, slot, 0);
        if status & OWN != 0 { return Received::Empty; }
        dma_rmb();
        let wire = ((status >> RX_LENGTH_SHIFT) & RX_LENGTH) as usize;
        let drop = if status & RX_ERRORS != 0 { Some(DropReason::Hardware) }
            else if status & (RX_FIRST | RX_LAST) != (RX_FIRST | RX_LAST) { Some(DropReason::Fragment) }
            else if !(WIRE_MIN + FCS_BYTES..=MAX_FRAME + FCS_BYTES).contains(&wire) { Some(DropReason::Length) }
            else { None };
        let result = match drop {
            Some(reason) => Received::Dropped { reason, status },
            None => {
                let length = wire - FCS_BYTES;
                if output.len() < length { return Received::OutputTooSmall { needed: length }; }
                unsafe { ptr::copy_nonoverlapping(self.base.as_ptr().add(RX_BUFFERS_OFFSET + slot * BUFFER_BYTES), output.as_mut_ptr(), length); }
                Received::Frame(length)
            }
        };
        self.rearm(slot);
        self.rx_next = (slot + 1) % RX_SLOTS;
        result
    }

    fn rearm(&mut self, slot: usize) {
        self.write(RX_RING_OFFSET, slot, 2, self.buffer(RX_BUFFERS_OFFSET, slot));
        self.write(RX_RING_OFFSET, slot, 1, RX_BUFFER_SIZE as u32);
        dma_wmb();
        self.write(RX_RING_OFFSET, slot, 0, OWN);
        dma_wmb();
    }

    fn buffer(&self, buffers: usize, slot: usize) -> u32 { self.physical + (buffers + slot * BUFFER_BYTES) as u32 }
    fn next(&self, ring: usize, slot: usize, slots: usize) -> u32 { self.physical + (ring + (slot + 1) % slots * DESCRIPTOR_BYTES) as u32 }

    fn read(&self, ring: usize, slot: usize, word: usize) -> u32 { unsafe { u32::from_le(ptr::read_volatile(self.word(ring, slot, word))) } }
    fn write(&mut self, ring: usize, slot: usize, word: usize, value: u32) { unsafe { ptr::write_volatile(self.word(ring, slot, word), value.to_le()) } }
    fn word(&self, ring: usize, slot: usize, word: usize) -> *mut u32 { unsafe { self.base.as_ptr().add(ring + slot * DESCRIPTOR_BYTES + word * 4).cast() } }
}
