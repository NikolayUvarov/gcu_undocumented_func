//! Memory the AP shares with a remote processor (the RPM's message RAM, SMEM), reached only by aligned 32-bit words:
//! the RPM's RAM takes nothing narrower, and SMEM is mapped as device memory. Bytes are read and written inside their
//! word (a write reads the word first), so a byte is only written where the AP owns the whole word. FIFOs are a tail
//! word, a head word and a ring of data, as Qualcomm's glink-rpm and glink-smem transports keep them (100005-MOB-0045).
//! No `mind` here: tests/qcom_glink_host.rs.
#![allow(dead_code)]

/// A window of shared memory, by offset.
pub trait Shared {
    fn len(&self) -> usize;
    fn read32(&self, at: usize) -> u32;
    fn write32(&mut self, at: usize, value: u32);
    fn read8(&self, at: usize) -> u8 { (self.read32(at & !3) >> ((at & 3) * 8)) as u8 }
    fn write8(&mut self, at: usize, value: u8) {
        let shift = (at & 3) * 8;
        let word = self.read32(at & !3) & !(0xFF << shift) | (value as u32) << shift;
        self.write32(at & !3, word);
    }
    fn read16(&self, at: usize) -> u16 { self.read8(at) as u16 | (self.read8(at + 1) as u16) << 8 }
    fn write16(&mut self, at: usize, value: u16) { self.write8(at, value as u8); self.write8(at + 1, (value >> 8) as u8); }
    fn read64(&self, at: usize) -> u64 { self.read32(at) as u64 | (self.read32(at + 4) as u64) << 32 }
    fn write64(&mut self, at: usize, value: u64) { self.write32(at, value as u32); self.write32(at + 4, (value >> 32) as u32); }
    /// Zeroes `len` bytes starting at `at`, by words where aligned.
    fn zero(&mut self, at: usize, len: usize) {
        let mut i = 0;
        while i < len {
            if (at + i) & 3 == 0 && len - i >= 4 { self.write32(at + i, 0); i += 4; }
            else { self.write8(at + i, 0); i += 1; }
        }
    }
    /// Copies `out.len()` bytes from `at`, by words where both are aligned.
    fn read_bytes(&self, at: usize, out: &mut [u8]) {
        let mut i = 0;
        while i < out.len() {
            if (at + i) & 3 == 0 && out.len() - i >= 4 {
                out[i..i + 4].copy_from_slice(&self.read32(at + i).to_le_bytes());
                i += 4;
            } else { out[i] = self.read8(at + i); i += 1; }
        }
    }
    /// Copies `data` to `at`, by words where aligned.
    fn write_bytes(&mut self, at: usize, data: &[u8]) {
        let mut i = 0;
        while i < data.len() {
            if (at + i) & 3 == 0 && data.len() - i >= 4 {
                self.write32(at + i, u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]));
                i += 4;
            } else { self.write8(at + i, data[i]); i += 1; }
        }
    }
}

/// The doorbell that tells the remote processor to look: one bit of the APCS IPC register.
pub trait Doorbell { fn ring(&mut self); }

// The modem and RPM observe device memory outside the CPU's inner shareable domain.
fn io_barrier() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dmb osh", options(nostack, preserves_flags)) }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}

/// A FIFO in shared memory: the offsets of its tail and head words, of its data, and the data's length. The reader
/// moves the tail, the writer the head; head == tail is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fifo { pub tail: usize, pub head: usize, pub data: usize, pub length: usize }

impl Fifo {
    /// Whether its words and data lie inside a window of `len` bytes, word-aligned, and its length is whole words of 8.
    pub fn fits(&self, len: usize) -> bool {
        self.length >= 16 && self.length % 8 == 0 && [self.tail, self.head, self.data].iter().all(|&a| a % 4 == 0)
            && self.tail + 4 <= len && self.head + 4 <= len && self.data.checked_add(self.length).map_or(false, |e| e <= len)
    }
    fn position(&self, word: usize, s: &impl Shared) -> Option<usize> { let v = s.read32(word) as usize; (v < self.length).then_some(v) }
    /// Bytes waiting to be read; None when the remote left a head or tail past the end.
    pub fn rx_avail(&self, s: &impl Shared) -> Option<usize> {
        let (head, tail) = (self.position(self.head, s)?, self.position(self.tail, s)?);
        io_barrier();
        Some(if head >= tail { head - tail } else { self.length - tail + head })
    }
    /// Copies the bytes from `offset` past the tail into `out`, across the ring's end.
    pub fn peek(&self, s: &impl Shared, offset: usize, out: &mut [u8]) {
        let Some(tail) = self.position(self.tail, s) else { return };
        let start = (tail + offset) % self.length;
        let first = out.len().min(self.length - start);
        s.read_bytes(self.data + start, &mut out[..first]);
        if first < out.len() { s.read_bytes(self.data, &mut out[first..]); }
    }
    pub fn advance(&self, s: &mut impl Shared, count: usize) {
        let tail = s.read32(self.tail) as usize % self.length;
        io_barrier();
        s.write32(self.tail, ((tail + count) % self.length) as u32);
    }
    /// Room to write, less `reserve` bytes kept free so that a full ring is never mistaken for an empty one.
    pub fn tx_avail(&self, s: &impl Shared, reserve: usize) -> usize {
        let (Some(head), Some(tail)) = (self.position(self.head, s), self.position(self.tail, s)) else { return 0 };
        io_barrier();
        let room = if tail <= head { self.length - head + tail } else { tail - head };
        room.saturating_sub(reserve)
    }
    /// Writes `message` (already padded to 8 bytes) at the head and moves the head past it.
    pub fn write(&self, s: &mut impl Shared, message: &[u8]) {
        self.write_frame(s, message, &[]);
    }
    // The peer may poll during a write, before the doorbell. Publish the entire command once.
    fn write_frame(&self, s: &mut impl Shared, header: &[u8], payload: &[u8]) {
        let mut head = s.read32(self.head) as usize % self.length;
        let padding = [0u8; 8];
        for part in [header, payload, &padding[..align8(payload.len()) - payload.len()]] {
            if part.is_empty() { continue; }
            let first = part.len().min(self.length - head);
            s.write_bytes(self.data + head, &part[..first]);
            if first < part.len() { s.write_bytes(self.data, &part[first..]); }
            head = (head + part.len()) % self.length;
        }
        io_barrier();
        s.write32(self.head, head as u32);
    }
}

/// Rounds up to a multiple of 4.
pub const fn align4(n: usize) -> usize { (n + 3) & !3 }

/// Rounds up to a multiple of 8.
pub const fn align8(n: usize) -> usize { (n + 7) & !7 }

/// A pair of FIFOs in one window and the doorbell: what GLINK's native layer reads and writes.
pub struct Link<S: Shared, D: Doorbell> { pub shm: S, pub rx: Fifo, pub tx: Fifo, pub reserve: usize, pub door: D }

/// What GLINK's native layer needs of a transport.
pub trait Pipe {
    fn rx_avail(&self) -> usize;
    fn rx_peek(&self, offset: usize, out: &mut [u8]);
    fn rx_advance(&mut self, count: usize);
    fn tx_avail(&self) -> usize;
    fn tx_write(&mut self, message: &[u8]);
    fn tx_data(&mut self, header: &[u8; 16], payload: &[u8]);
    fn kick(&mut self);
}

impl<S: Shared, D: Doorbell> Pipe for Link<S, D> {
    fn rx_avail(&self) -> usize { self.rx.rx_avail(&self.shm).unwrap_or(0) }
    fn rx_peek(&self, offset: usize, out: &mut [u8]) { self.rx.peek(&self.shm, offset, out) }
    fn rx_advance(&mut self, count: usize) { self.rx.advance(&mut self.shm, count) }
    fn tx_avail(&self) -> usize { self.tx.tx_avail(&self.shm, self.reserve) }
    fn tx_write(&mut self, message: &[u8]) { self.tx.write(&mut self.shm, message) }
    fn tx_data(&mut self, header: &[u8; 16], payload: &[u8]) {
        self.tx.write_frame(&mut self.shm, header, payload);
    }
    fn kick(&mut self) { io_barrier(); self.door.ring() }
}
