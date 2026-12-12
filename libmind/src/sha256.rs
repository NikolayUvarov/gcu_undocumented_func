//! SHA-256 (FIPS 180-4) for content identifiers (issue 300-STO-0001): no heap, no dependencies, so the host tests build
//! it as it is. On x86 with the SHA extensions it uses them (310-STO-0058), else the portable rounds below.

pub const DIGEST: usize = 32;
const BLOCK: usize = 64;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];
const H0: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];

/// A hash in progress: `update` with the data in any pieces, then `finish`.
#[derive(Clone)]
pub struct Sha256 { state: [u32; 8], block: [u8; BLOCK], filled: usize, length: u64, portable: bool }

impl Sha256 {
    pub const fn new() -> Self { Self { state: H0, block: [0; BLOCK], filled: 0, length: 0, portable: false } }

    pub fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.filled > 0 {
            let take = data.len().min(BLOCK - self.filled);
            self.block[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take; data = &data[take..];
            if self.filled < BLOCK { return; }
            let block = self.block;
            self.blocks(&block);
            self.filled = 0;
        }
        let whole = data.len() / BLOCK * BLOCK;
        if whole > 0 { self.blocks(&data[..whole]); }
        data = &data[whole..];
        self.block[..data.len()].copy_from_slice(data);
        self.filled = data.len();
    }

    pub fn finish(mut self) -> [u8; DIGEST] {
        let bits = self.length.wrapping_mul(8);
        let mut pad = [0u8; BLOCK + 8];
        pad[0] = 0x80;
        // The padding ends the message at 56 bytes into a block, then the length in bits, big-endian.
        let zeros = (BLOCK + 56 - 1 - self.filled) % BLOCK;
        pad[1 + zeros..1 + zeros + 8].copy_from_slice(&bits.to_be_bytes());
        let length = self.length;
        self.update(&pad[..1 + zeros + 8]);
        self.length = length;
        let mut out = [0u8; DIGEST];
        for (i, word) in self.state.iter().enumerate() { out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes()); }
        out
    }
}

impl Default for Sha256 { fn default() -> Self { Self::new() } }

impl Sha256 {
    // Hashes the whole blocks of `data`: by the instructions where the processor has them, unless `portable`.
    fn blocks(&mut self, data: &[u8]) {
        if !self.portable && ni::available() { return ni::blocks(&mut self.state, data); }
        for block in data.chunks_exact(BLOCK) { compress(&mut self.state, block.try_into().unwrap()); }
    }
}

/// The digest of `data` in one call.
pub fn digest(data: &[u8]) -> [u8; DIGEST] {
    let mut hash = Sha256::new();
    hash.update(data);
    hash.finish()
}

/// The digest of `data` by the portable rounds alone, whatever the processor has: what the tests compare the
/// instructions with.
pub fn portable_digest(data: &[u8]) -> [u8; DIGEST] {
    let mut hash = Sha256 { portable: true, ..Sha256::new() };
    hash.update(data);
    hash.finish()
}

/// Whether this processor's instructions hash (x86's SHA extensions, with SSSE3 and SSE4.1), for messages and tests.
pub fn instructions() -> bool { ni::available() }

fn compress(state: &mut [u32; 8], block: &[u8; BLOCK]) {
    let mut w = [0u32; 64];
    for i in 0..16 { w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap()); }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) { *s = s.wrapping_add(v); }
}

// x86's SHA extensions (310-STO-0058), as Linux's arch/x86/crypto/sha256_ni_asm.S uses them: two rounds an instruction.
// Its rounds are adapted from that file, Copyright(c) 2015 Intel Corporation, BSD-3-Clause (THIRD_PARTY.md).
// On the platform's soft-float target the compiler never uses an XMM register, so the asm names its own without
// declaring them; the kernel saves them with every task's state (xsave or fxsave). On a host they are declared.
#[cfg(target_arch = "x86_64")]
mod ni {
    use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

    // 0 not asked yet, 1 absent, 2 present.
    static PRESENT: AtomicU8 = AtomicU8::new(0);

    /// Whether CPUID lists SHA (leaf 7, EBX bit 29), SSSE3 and SSE4.1 (leaf 1, ECX bits 9 and 19).
    pub fn available() -> bool {
        match PRESENT.load(Relaxed) {
            0 => {
                let leaf = core::arch::x86_64::__cpuid(0).eax;
                let one = core::arch::x86_64::__cpuid(1).ecx;
                let has = leaf >= 7 && core::arch::x86_64::__cpuid_count(7, 0).ebx & 1 << 29 != 0 && one & (1 << 9 | 1 << 19) == 1 << 9 | 1 << 19;
                PRESENT.store(if has { 2 } else { 1 }, Relaxed);
                has
            }
            known => known == 2,
        }
    }

    #[repr(align(16))]
    struct Aligned<T>(T);
    static K: Aligned<[u32; 64]> = Aligned(super::K);
    // Each 32-bit word's bytes reversed: the message is big-endian.
    static FLIP: [u8; 16] = [3, 2, 1, 0, 7, 6, 5, 4, 11, 10, 9, 8, 15, 14, 13, 12];

    // The instructions, the template once, with or without the XMM registers declared.
    macro_rules! rounds {
        ($state:expr, $data:expr, $end:expr; $($clobbers:tt)*) => { core::arch::asm!(
            "movdqu ({state}), %xmm1",
            "movdqu 16({state}), %xmm2",
            "movdqu ({flip}), %xmm8",
            "movdqa %xmm1, %xmm7",
            "punpcklqdq %xmm2, %xmm1",
            "punpckhqdq %xmm7, %xmm2",
            "pshufd $0x1B, %xmm1, %xmm1",
            "pshufd $0xB1, %xmm2, %xmm2",
            "2:",
            "movdqa %xmm1, %xmm9",
            "movdqa %xmm2, %xmm10",
            "movdqu 0({data}), %xmm3",
            "pshufb %xmm8, %xmm3",
            "movdqa -128({k}), %xmm0",
            "paddd %xmm3, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "movdqu 16({data}), %xmm4",
            "pshufb %xmm8, %xmm4",
            "movdqa -112({k}), %xmm0",
            "paddd %xmm4, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm4, %xmm3",
            "movdqu 32({data}), %xmm5",
            "pshufb %xmm8, %xmm5",
            "movdqa -96({k}), %xmm0",
            "paddd %xmm5, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm5, %xmm4",
            "movdqu 48({data}), %xmm6",
            "pshufb %xmm8, %xmm6",
            "movdqa -80({k}), %xmm0",
            "paddd %xmm6, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm6, %xmm7",
            "palignr $4, %xmm5, %xmm7",
            "paddd %xmm7, %xmm3",
            "sha256msg2 %xmm6, %xmm3",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm6, %xmm5",
            "movdqa -64({k}), %xmm0",
            "paddd %xmm3, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm3, %xmm7",
            "palignr $4, %xmm6, %xmm7",
            "paddd %xmm7, %xmm4",
            "sha256msg2 %xmm3, %xmm4",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm3, %xmm6",
            "movdqa -48({k}), %xmm0",
            "paddd %xmm4, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm4, %xmm7",
            "palignr $4, %xmm3, %xmm7",
            "paddd %xmm7, %xmm5",
            "sha256msg2 %xmm4, %xmm5",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm4, %xmm3",
            "movdqa -32({k}), %xmm0",
            "paddd %xmm5, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm5, %xmm7",
            "palignr $4, %xmm4, %xmm7",
            "paddd %xmm7, %xmm6",
            "sha256msg2 %xmm5, %xmm6",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm5, %xmm4",
            "movdqa -16({k}), %xmm0",
            "paddd %xmm6, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm6, %xmm7",
            "palignr $4, %xmm5, %xmm7",
            "paddd %xmm7, %xmm3",
            "sha256msg2 %xmm6, %xmm3",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm6, %xmm5",
            "movdqa 0({k}), %xmm0",
            "paddd %xmm3, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm3, %xmm7",
            "palignr $4, %xmm6, %xmm7",
            "paddd %xmm7, %xmm4",
            "sha256msg2 %xmm3, %xmm4",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm3, %xmm6",
            "movdqa 16({k}), %xmm0",
            "paddd %xmm4, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm4, %xmm7",
            "palignr $4, %xmm3, %xmm7",
            "paddd %xmm7, %xmm5",
            "sha256msg2 %xmm4, %xmm5",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm4, %xmm3",
            "movdqa 32({k}), %xmm0",
            "paddd %xmm5, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm5, %xmm7",
            "palignr $4, %xmm4, %xmm7",
            "paddd %xmm7, %xmm6",
            "sha256msg2 %xmm5, %xmm6",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm5, %xmm4",
            "movdqa 48({k}), %xmm0",
            "paddd %xmm6, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm6, %xmm7",
            "palignr $4, %xmm5, %xmm7",
            "paddd %xmm7, %xmm3",
            "sha256msg2 %xmm6, %xmm3",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm6, %xmm5",
            "movdqa 64({k}), %xmm0",
            "paddd %xmm3, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm3, %xmm7",
            "palignr $4, %xmm6, %xmm7",
            "paddd %xmm7, %xmm4",
            "sha256msg2 %xmm3, %xmm4",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "sha256msg1 %xmm3, %xmm6",
            "movdqa 80({k}), %xmm0",
            "paddd %xmm4, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm4, %xmm7",
            "palignr $4, %xmm3, %xmm7",
            "paddd %xmm7, %xmm5",
            "sha256msg2 %xmm4, %xmm5",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "movdqa 96({k}), %xmm0",
            "paddd %xmm5, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "movdqa %xmm5, %xmm7",
            "palignr $4, %xmm4, %xmm7",
            "paddd %xmm7, %xmm6",
            "sha256msg2 %xmm5, %xmm6",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "movdqa 112({k}), %xmm0",
            "paddd %xmm6, %xmm0",
            "sha256rnds2 %xmm1, %xmm2",
            "punpckhqdq %xmm0, %xmm0",
            "sha256rnds2 %xmm2, %xmm1",
            "paddd %xmm9, %xmm1",
            "paddd %xmm10, %xmm2",
            "add $64, {data}",
            "cmp {end}, {data}",
            "jne 2b",
            "movdqa %xmm1, %xmm7",
            "punpcklqdq %xmm2, %xmm1",
            "punpckhqdq %xmm7, %xmm2",
            "pshufd $0xB1, %xmm1, %xmm1",
            "pshufd $0x1B, %xmm2, %xmm2",
            "movdqu %xmm2, ({state})",
            "movdqu %xmm1, 16({state})",
            state = in(reg) $state, data = inout(reg) $data => _, end = in(reg) $end,
            k = in(reg) K.0.as_ptr().add(32), flip = in(reg) FLIP.as_ptr(), $($clobbers)* options(att_syntax, nostack)) };
    }

    /// Hashes `data`, whole blocks and at least one, into `state`; only where `available`.
    #[inline(never)]
    pub fn blocks(state: &mut [u32; 8], data: &[u8]) {
        debug_assert!(available() && !data.is_empty() && data.len() % super::BLOCK == 0);
        let (at, end) = (data.as_ptr(), data.as_ptr().wrapping_add(data.len()));
        #[cfg(target_feature = "sse2")]
        unsafe { rounds!(state.as_mut_ptr(), at, end; out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _, out("xmm4") _, out("xmm5") _, out("xmm6") _,
                         out("xmm7") _, out("xmm8") _, out("xmm9") _, out("xmm10") _,) }
        #[cfg(not(target_feature = "sse2"))]
        unsafe { rounds!(state.as_mut_ptr(), at, end;) }
    }
}

// Elsewhere the portable rounds alone.
#[cfg(not(target_arch = "x86_64"))]
mod ni {
    pub fn available() -> bool { false }
    pub fn blocks(_: &mut [u32; 8], _: &[u8]) { unreachable!() }
}
