// The kernel's own lines, the last 32 KiB of them (174-KRN-0038): COM1 and the screen lose them on a machine without a
// serial port once a task draws, so the hardware report carries them.
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const SIZE: usize = 32 * 1024;
static mut RING: [u8; SIZE] = [0; SIZE];
static WRITTEN: AtomicUsize = AtomicUsize::new(0); // bytes ever kept
static BUSY: AtomicBool = AtomicBool::new(false);

/// Keeps `text`; never waits long, as a panic may print from inside a print.
pub fn keep(text: &str) {
    if !(0..10_000).any(|_| BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok() || { core::hint::spin_loop(); false }) { return; }
    let mut at = WRITTEN.load(Ordering::Relaxed);
    for byte in text.bytes() { unsafe { (*core::ptr::addr_of_mut!(RING))[at % SIZE] = byte; } at += 1; }
    WRITTEN.store(at, Ordering::Relaxed);
    lasting_write(text.as_bytes());
    BUSY.store(false, Ordering::Release);
}

// The lasting log (100005-MOB-0031): the same lines and every task's log, in RAM the device tree reserves for it
// (`/reserved-memory`, compatible "mind,log") and a warm reset keeps, so that the next boot's firmware can hand it on
// (U-Boot on the POCO C40, over USB). Its format, MIND-LOG 1, little-endian: "MIND-LOG", version 1, the header's 64
// bytes, the ring's size, the bytes ever written, that count XOR the magic, the source ("kernel"), flags (1: closed
// before a restart); then the ring, byte i of all written at ring[i % size]. Written through the kernel's own map.
const LASTING_MAGIC: [u8; 8] = *b"MIND-LOG";
const LASTING_HEADER: usize = 64;
const LASTING_CLOSED: u32 = 1;
static LASTING_RANGE: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)]; // from the tree
static LASTING_AT: AtomicUsize = AtomicUsize::new(0); // the range once started; 0: none
static LASTING_WRITTEN: AtomicUsize = AtomicUsize::new(0);

/// The range the device tree reserves for the lasting log; used from `start_lasting` on.
pub fn lasting_range(start: usize, size: usize) {
    if size <= LASTING_HEADER + 4096 || start % 64 != 0 { return; }
    LASTING_RANGE[0].store(start, Ordering::Relaxed);
    LASTING_RANGE[1].store(size, Ordering::Relaxed);
}

/// Whether a lasting log is kept.
pub fn lasting() -> bool { LASTING_AT.load(Ordering::Relaxed) != 0 }

// The header: the counts each time, the rest when nothing is written yet; the magic last.
fn lasting_header(at: usize, written: usize, flags: u32) {
    let size = LASTING_RANGE[1].load(Ordering::Relaxed) - LASTING_HEADER;
    unsafe {
        core::ptr::write_volatile((at + 24) as *mut u64, written as u64);
        core::ptr::write_volatile((at + 32) as *mut u64, written as u64 ^ u64::from_le_bytes(LASTING_MAGIC));
        core::ptr::write_volatile((at + 56) as *mut u32, flags);
        if written == 0 {
            core::ptr::write_volatile((at + 8) as *mut u32, 1);
            core::ptr::write_volatile((at + 12) as *mut u32, LASTING_HEADER as u32);
            core::ptr::write_volatile((at + 16) as *mut u64, size as u64);
            for (i, byte) in b"kernel\0\0\0\0\0\0\0\0\0\0".iter().enumerate() { core::ptr::write_volatile((at + 40 + i) as *mut u8, *byte); }
            core::ptr::write_volatile((at + 60) as *mut u32, 0);
            for (i, byte) in LASTING_MAGIC.iter().enumerate() { core::ptr::write_volatile((at + i) as *mut u8, *byte); }
        }
    }
    clean(at, LASTING_HEADER);
}

// Into the lasting log, with BUSY held.
fn lasting_write(bytes: &[u8]) {
    let at = LASTING_AT.load(Ordering::Relaxed);
    if at == 0 || bytes.is_empty() { return; }
    let size = LASTING_RANGE[1].load(Ordering::Relaxed) - LASTING_HEADER;
    let mut written = LASTING_WRITTEN.load(Ordering::Relaxed);
    for &byte in bytes {
        let place = at + LASTING_HEADER + written % size;
        unsafe { core::ptr::write_volatile(place as *mut u8, byte); }
        written += 1;
        if written % 64 == 0 { clean(place, 1); }
    }
    clean(at + LASTING_HEADER + (written - 1) % size, 1);
    LASTING_WRITTEN.store(written, Ordering::Relaxed);
    lasting_header(at, written, 0);
}

/// Starts the lasting log once the kernel's own map is up: a new header, then the lines kept so far.
pub fn start_lasting() {
    let start = LASTING_RANGE[0].load(Ordering::Relaxed);
    if start == 0 || lasting() { return; }
    while BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { core::hint::spin_loop(); }
    // Not valid until the header is whole: the magic is written last.
    unsafe { core::ptr::write_volatile(start as *mut u64, 0); }
    lasting_header(start, 0, 0);
    LASTING_AT.store(start, Ordering::Relaxed);
    let written = WRITTEN.load(Ordering::Relaxed);
    let ring = unsafe { &*core::ptr::addr_of!(RING) };
    if written > SIZE { lasting_write(&ring[written % SIZE..]); lasting_write(&ring[..written % SIZE]); } else { lasting_write(&ring[..written]); }
    BUSY.store(false, Ordering::Release);
}

/// A task's log bytes, into the lasting log alone (the ring above is the kernel's own lines).
pub fn keep_lasting(bytes: &[u8]) {
    if !lasting() { return; }
    if !(0..10_000).any(|_| BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok() || { core::hint::spin_loop(); false }) { return; }
    lasting_write(bytes);
    BUSY.store(false, Ordering::Release);
}

/// Marks the lasting log closed, just before a restart or a power off.
pub fn close_lasting() {
    let at = LASTING_AT.load(Ordering::Relaxed);
    if at == 0 { return; }
    if !(0..10_000).any(|_| BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok() || { core::hint::spin_loop(); false }) { return; }
    lasting_header(at, LASTING_WRITTEN.load(Ordering::Relaxed), LASTING_CLOSED);
    BUSY.store(false, Ordering::Release);
}

// Writes the lines out of the data cache, for a range the kernel maps as normal memory (device memory has none).
fn clean(start: usize, len: usize) {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let mut line = start & !63;
        while line < start + len { core::arch::asm!("dc cvac, {}", in(reg) line, options(nostack)); line += 64; }
        core::arch::asm!("dsb sy", options(nostack));
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = (start, len);
}

/// Writes into the ring alone: for a note that would cut into a line typed on the console (000-KRN-0186's hold).
pub struct Kept;
impl core::fmt::Write for Kept {
    fn write_str(&mut self, text: &str) -> core::fmt::Result { keep(text); Ok(()) }
}

/// The kept lines, oldest first, and whether older ones were dropped.
pub fn copy(out: &mut alloc::vec::Vec<u8>) -> bool {
    while BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { core::hint::spin_loop(); }
    let written = WRITTEN.load(Ordering::Relaxed);
    let ring = unsafe { &*core::ptr::addr_of!(RING) };
    let start = written.saturating_sub(SIZE);
    for at in start..written { out.push(ring[at % SIZE]); }
    BUSY.store(false, Ordering::Release);
    start > 0
}
