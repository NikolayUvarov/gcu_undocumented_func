//! Random bytes from the processor (RDRAND or RNDR, usable in ring 3), else from the kernel's generator, which the
//! loader's seed started (SYSCALL_RANDOM, 100000-KRN-0279). Without either, callers get `None` and must fail closed
//! (issue 103).

/// The processor's random number instruction, for messages.
pub const SOURCE: &str = if cfg!(target_arch = "aarch64") { "RNDR" } else { "RDRAND" };
/// The kernel's generator, for messages: started by the loader's seed.
pub const SEED: &str = "SEED";

/// The source in use, one word for messages: the instruction, else SEED, else the instruction missing.
pub fn source() -> &'static str { if !instruction() && seeded() { SEED } else { SOURCE } }

/// Whether the processor has RDRAND (CPUID leaf 1, ECX bit 30) or RNDR.
fn instruction() -> bool { crate::arch::entropy_available() }

/// Whether the kernel's generator has a seed (BootInfo.cpu_features' FEATURE_SEEDED).
fn seeded() -> bool {
    let info = crate::sys::info_address() as *const crate::abi::BootInfo;
    unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*info).cpu_features)) & crate::abi::FEATURE_SEEDED != 0 }
}

/// Whether random bytes can be had: the instruction, or the kernel's generator.
pub fn available() -> bool { instruction() || seeded() }

// 32 bytes of the kernel's generator.
fn from_kernel() -> Option<[usize; 4]> {
    let raw = crate::sys::syscall(crate::abi::SYSCALL_RANDOM, 0, 0, [0; 4]);
    (raw.result == 32).then_some(raw.msg)
}

/// One 64-bit value; the instruction retried a few times as Intel recommends, refusing the all-zero and all-one values a
/// broken unit gives; else the kernel's generator.
pub fn u64() -> Option<u64> {
    if instruction() {
        for _ in 0..16 {
            if let Some(value) = crate::arch::entropy().filter(|&v| v != 0 && v != u64::MAX) { return Some(value); }
        }
        return None;
    }
    from_kernel().map(|words| words[0] as u64)
}

/// Fills `out` with random bytes; false (and `out` zeroed) when neither source gives them.
pub fn fill(out: &mut [u8]) -> bool {
    if instruction() {
        for chunk in out.chunks_mut(8) {
            let Some(value) = u64() else { out.fill(0); return false };
            chunk.copy_from_slice(&value.to_le_bytes()[..chunk.len()]);
        }
        return true;
    }
    for chunk in out.chunks_mut(32) {
        let Some(words) = from_kernel() else { out.fill(0); return false };
        let mut bytes = [0u8; 32];
        for (to, word) in bytes.chunks_exact_mut(8).zip(words) { to.copy_from_slice(&(word as u64).to_le_bytes()); }
        chunk.copy_from_slice(&bytes[..chunk.len()]);
    }
    true
}
