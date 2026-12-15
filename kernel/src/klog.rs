// The kernel's own lines, the last 32 KiB of them (174-KRN-0038): COM1 and the screen lose them on a machine without a
// serial port once a task draws, so the hardware report carries them.
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const SIZE: usize = 32 * 1024;
static mut RING: [u8; SIZE] = [0; SIZE];
static WRITTEN: AtomicUsize = AtomicUsize::new(0); // bytes ever kept
static BUSY: AtomicBool = AtomicBool::new(false);


// The optional lasting log (100005-KRN-0374). Only BUSY's holder accesses the writer.
#[cfg(target_arch = "aarch64")]
#[path = "../../common/lasting_log.rs"]
mod format;
#[cfg(target_arch = "aarch64")]
pub mod lasting {
    use super::{format::{Ring, Storage}, *};
    static mut LOG: Option<(Device, Ring)> = None;
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static DROPPED: AtomicUsize = AtomicUsize::new(0);
    struct Device(usize);
    impl Storage for Device {
        fn word(&mut self, at: usize, value: u64) { unsafe { core::ptr::write_volatile((self.0 + at) as *mut u64, value.to_le()); } }
        fn byte(&mut self, at: usize, value: u8) { unsafe { core::ptr::write_volatile((self.0 + at) as *mut u8, value); } }
        fn barrier(&mut self) { unsafe { core::arch::asm!("dsb sy", options(nostack)); } }
    }
    pub fn active() -> bool { ACTIVE.load(Ordering::Acquire) }
    pub fn lost(bytes: usize) { if active() { DROPPED.fetch_add(bytes, Ordering::Relaxed); } }

    // On the boot CPU alone, after the identity map and the range checks.
    pub unsafe fn start(start: usize, bytes: usize) {
        let mut mem = Device(start);
        let Some(mut log) = Ring::begin(&mut mem, bytes) else { return };
        let written = WRITTEN.load(Ordering::Relaxed);
        let ring = &*core::ptr::addr_of!(RING);
        if written >= SIZE { log.append(&mut mem, &ring[written % SIZE..]); }
        log.append(&mut mem, &ring[..written % SIZE]);
        LOG = Some((mem, log));
        ACTIVE.store(true, Ordering::Release);
    }
    pub(super) fn append(bytes: &[u8]) {
        if let Some((mem, log)) = unsafe { &mut *core::ptr::addr_of_mut!(LOG) } {
            log.gap(mem, DROPPED.swap(0, Ordering::Relaxed) as u64);
            log.append(mem, bytes);
        }
    }
    pub fn task(bytes: &[u8]) {
        if !acquire() { lost(bytes.len()); return; }
        append(bytes);
        BUSY.store(false, Ordering::Release);
    }
    pub fn close() {
        if !active() || !acquire() { return; }
        ACTIVE.store(false, Ordering::Release);
        append(&[]);
        if let Some((mut mem, log)) = unsafe { (*core::ptr::addr_of_mut!(LOG)).take() } { log.close(&mut mem); }
        BUSY.store(false, Ordering::Release);
    }
}

fn acquire() -> bool {
    (0..10_000).any(|_| BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_ok() || { core::hint::spin_loop(); false })
}

/// Keeps `text`; never waits long, as a panic may print from inside a print.
pub fn keep(text: &str) {
    if !acquire() {
        #[cfg(target_arch = "aarch64")] lasting::lost(text.len());
        return;
    }
    let mut at = WRITTEN.load(Ordering::Relaxed);
    for byte in text.bytes() { unsafe { (*core::ptr::addr_of_mut!(RING))[at % SIZE] = byte; } at += 1; }
    WRITTEN.store(at, Ordering::Relaxed);
    #[cfg(target_arch = "aarch64")] if lasting::active() { lasting::append(text.as_bytes()); }
    BUSY.store(false, Ordering::Release);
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
