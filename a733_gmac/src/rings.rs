// GMAC210 normal 16-byte descriptors; register facts and provenance are in hwdocs/a733-gmac.md.
use core::ptr::{read_volatile, write_volatile, NonNull};

pub const TX_SLOTS: usize = 64;
pub const RX_SLOTS: usize = 96;
pub const STRIDE: usize = 16;
pub const BUFFER: usize = 1536;
pub const MAX_FRAME: usize = 1514;
pub const RX_DESC: usize = TX_SLOTS * STRIDE;
pub const TX_DATA: usize = 4096;
pub const RX_DATA: usize = TX_DATA + TX_SLOTS * BUFFER;
pub const DMA_BYTES: usize = 266240;
const _: () = assert!(RX_DESC + RX_SLOTS * STRIDE <= TX_DATA);
const _: () = assert!(BUFFER >= MAX_FRAME + 4 && BUFFER % 64 == 0);
const _: () = assert!(RX_DATA + RX_SLOTS * BUFFER <= DMA_BYTES);
pub const OWN: u32 = 1 << 31;
/// A receive descriptor whose completion is told by an interrupt, where the channel's are enabled.
pub const TELL: u32 = 1 << 30;
pub const FIRST: u32 = 1 << 29;
pub const LAST: u32 = 1 << 28;
pub const ERROR: u32 = 1 << 15;
const _: () = assert!(TX_DATA % 8 == 0 && RX_DATA % 8 == 0 && BUFFER % 8 == 0);

pub fn release() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dmb oshst", options(nostack, preserves_flags)); }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}
pub fn acquire() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dmb oshld", options(nostack, preserves_flags)); }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error { Region, Length, Full, Owned }
#[derive(Debug, PartialEq, Eq)]
pub enum Receive { Empty, Frame(usize), Dropped }

pub struct Rings { base: NonNull<u8>, physical: u32, tx: usize, done: usize, used: usize, rx: usize }
impl Rings {
    /// The caller retains an exclusive coherent or uncached mapping until DMA is verified stopped.
    /// # Safety
    /// `base` maps `length` contiguous writable bytes at `physical`; no DMA or CPU uses them yet.
    pub unsafe fn new(base: *mut u8, length: usize, physical: u64) -> Result<Self, Error> {
        let base = NonNull::new(base).ok_or(Error::Region)?;
        if base.as_ptr() as usize % 64 != 0 || physical % 64 != 0 || length < DMA_BYTES
            || physical.checked_add(DMA_BYTES as u64).is_none_or(|end| end > 1u64 << 32) {
            return Err(Error::Region);
        }
        let mut r = Self { base, physical: physical as u32, tx: 0, done: 0, used: 0, rx: 0 };
        for at in (0..TX_DATA).step_by(4) { r.write(at, 0); }
        for i in 0..RX_SLOTS { r.return_rx(i); }
        release();
        Ok(r)
    }
    fn read(&self, at: usize) -> u32 { unsafe { read_volatile(self.base.as_ptr().add(at).cast::<u32>()) } }
    fn write(&mut self, at: usize, value: u32) { unsafe { write_volatile(self.base.as_ptr().add(at).cast::<u32>(), value); } }
    fn return_rx(&mut self, i: usize) {
        let at = RX_DESC + i * STRIDE;
        self.write(at, self.physical + (RX_DATA + i * BUFFER) as u32);
        self.write(at + 4, 0); self.write(at + 8, 0);
        release(); self.write(at + 12, OWN | TELL | (1 << 24));
    }
    pub fn tx_base(&self) -> u32 { self.physical }
    pub fn rx_base(&self) -> u32 { self.physical + RX_DESC as u32 }
    pub fn tx_tail(&self) -> u32 { self.physical + (self.tx * STRIDE) as u32 }
    pub fn initial_rx_tail(&self) -> u32 { self.rx_base() + (RX_SLOTS * STRIDE) as u32 }
    pub fn rx_tail(&self) -> u32 { self.rx_base() + (self.rx * STRIDE) as u32 }
    pub fn pending(&self) -> usize { self.used }
    pub fn ready(&self) -> bool { self.used < TX_SLOTS - 1 }
    pub fn send(&mut self, frame: &[u8]) -> Result<(), Error> {
        if !(14..=MAX_FRAME).contains(&frame.len()) { return Err(Error::Length); }
        if !self.ready() { return Err(Error::Full); }
        let at = self.tx * STRIDE;
        if self.read(at + 12) & OWN != 0 { return Err(Error::Owned); }
        #[cfg(feature = "diagnostics")]
        crate::diagnostics::frame(true, frame);
        acquire();
        let length = frame.len().max(60);
        let data = TX_DATA + self.tx * BUFFER;
        // DMA slots are aligned, caller slices need not be. Never read past the frame.
        let mut words = frame.chunks_exact(8);
        for (i, bytes) in words.by_ref().enumerate() {
            let word = u64::from_ne_bytes(bytes.try_into().unwrap());
            unsafe { write_volatile(self.base.as_ptr().add(data + 8 * i).cast::<u64>(), word); }
        }
        for i in frame.len() - words.remainder().len()..length {
            unsafe { write_volatile(self.base.as_ptr().add(data + i), frame.get(i).copied().unwrap_or(0)); }
        }
        self.write(at, self.physical + data as u32);
        self.write(at + 4, 0); self.write(at + 8, length as u32);
        release(); self.write(at + 12, OWN | FIRST | LAST | length as u32); release();
        self.tx = (self.tx + 1) % TX_SLOTS; self.used += 1;
        Ok(())
    }
    pub fn reclaim(&mut self) -> Option<bool> {
        if self.used == 0 { return None; }
        let status = self.read(self.done * STRIDE + 12);
        if status & OWN != 0 { return None; }
        acquire(); self.done = (self.done + 1) % TX_SLOTS; self.used -= 1;
        Some(status & ERROR == 0)
    }
    pub fn receive(&mut self, out: &mut [u8; MAX_FRAME]) -> Receive {
        let status = self.read(RX_DESC + self.rx * STRIDE + 12);
        if status & OWN != 0 { return Receive::Empty; }
        acquire();
        let length = (status & 0x7fff) as usize;
        let good = status & (ERROR | (1 << 30) | FIRST | LAST) == FIRST | LAST
            && (18..=MAX_FRAME + 4).contains(&length);
        let got = if good {
            let data = RX_DATA + self.rx * BUFFER;
            let mut words = out[..length - 4].chunks_exact_mut(8);
            for (i, dst) in words.by_ref().enumerate() {
                let word = unsafe { read_volatile(self.base.as_ptr().add(data + 8 * i).cast::<u64>()) };
                dst.copy_from_slice(&word.to_ne_bytes());
            }
            let tail = words.into_remainder();
            let start = data + length - 4 - tail.len();
            for (i, b) in tail.iter_mut().enumerate() {
                *b = unsafe { read_volatile(self.base.as_ptr().add(start + i)) };
            }
            #[cfg(feature = "diagnostics")]
            crate::diagnostics::frame(false, &out[..length - 4]);
            Receive::Frame(length - 4)
        } else { Receive::Dropped };
        self.return_rx(self.rx); self.rx = (self.rx + 1) % RX_SLOTS; release();
        got
    }
}
