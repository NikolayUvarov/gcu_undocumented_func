// The kernel's random generator (100000-KRN-0279): seeded once at boot from the loader's seed, then 32 bytes a call of
// SYSCALL_RANDOM, for tasks on a CPU without RDRAND or RNDR (libmind takes the instruction where there is one).
use core::sync::atomic::{AtomicBool, Ordering};

use crate::abi::BootInfo;
use crate::chacha20::Generator;

static LOCK: crate::spinlock::SpinLock = crate::spinlock::SpinLock::new();
static mut GENERATOR: Generator = Generator::empty();
static SEEDED: AtomicBool = AtomicBool::new(false);

/// Takes the loader's seed and wipes it, before any task runs, and says where it came from.
pub unsafe fn seed(info: *mut BootInfo) {
    let source = core::ptr::read_volatile(core::ptr::addr_of!((*info).random_source));
    let mut seed = core::ptr::read_volatile(core::ptr::addr_of!((*info).random_seed));
    core::ptr::write_volatile(core::ptr::addr_of_mut!((*info).random_seed), [0; 32]);
    let _ = crate::seed::describe(source, &mut crate::PanicSerial);
    if source == 0 { return; }
    *core::ptr::addr_of_mut!(GENERATOR) = Generator::new(&seed);
    for byte in seed.iter_mut() { core::ptr::write_volatile(byte, 0); }
    SEEDED.store(true, Ordering::Release);
}

/// Whether SYSCALL_RANDOM answers.
pub fn seeded() -> bool { SEEDED.load(Ordering::Acquire) }

/// 32 bytes as the four words of the call's message; None while there is no seed.
pub fn words() -> Option<[usize; 4]> {
    if !seeded() { return None; }
    let bytes = crate::interrupts::without(|| { LOCK.lock(); let b = unsafe { (*core::ptr::addr_of_mut!(GENERATOR)).next(crate::cpu::cycles()) }; LOCK.unlock(); b });
    Some(core::array::from_fn(|i| u64::from_le_bytes(bytes[8 * i..8 * i + 8].try_into().unwrap()) as usize))
}
