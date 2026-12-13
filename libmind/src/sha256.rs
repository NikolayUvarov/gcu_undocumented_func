//! SHA-256 (FIPS 180-4) for content identifiers (issue 300-STO-0001): no heap, no dependencies and no unsafe code, so
//! the host tests and other crates include this file by path as it is. Here the rounds are portable; libmind's
//! `sha256` (sha256_instructions.rs) adds the processor's SHA instructions (310-STO-0058, 310-STO-0059).

use core::marker::PhantomData;

pub const DIGEST: usize = 32;
pub(crate) const BLOCK: usize = 64;

pub(crate) const K: [u32; 64] = [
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

/// How whole blocks are hashed into the state.
pub trait Rounds { fn blocks(state: &mut [u32; 8], data: &[u8]); }

/// The portable rounds, whatever the processor has.
#[derive(Clone, Copy)]
pub struct Portable;

impl Rounds for Portable {
    fn blocks(state: &mut [u32; 8], data: &[u8]) {
        for block in data.chunks_exact(BLOCK) { compress(state, block.try_into().unwrap()); }
    }
}

/// A hash in progress: `update` with the data in any pieces, then `finish`.
#[derive(Clone)]
pub struct Hasher<R> { state: [u32; 8], block: [u8; BLOCK], filled: usize, length: u64, rounds: PhantomData<R> }

/// A hash by the portable rounds; libmind's `sha256::Sha256` uses the instructions where the processor has them.
pub type Sha256 = Hasher<Portable>;

impl<R: Rounds> Hasher<R> {
    pub const fn new() -> Self { Self { state: H0, block: [0; BLOCK], filled: 0, length: 0, rounds: PhantomData } }

    pub fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.filled > 0 {
            let take = data.len().min(BLOCK - self.filled);
            self.block[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take; data = &data[take..];
            if self.filled < BLOCK { return; }
            R::blocks(&mut self.state, &self.block);
            self.filled = 0;
        }
        let whole = data.len() / BLOCK * BLOCK;
        if whole > 0 { R::blocks(&mut self.state, &data[..whole]); }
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

impl<R: Rounds> Default for Hasher<R> { fn default() -> Self { Self::new() } }

/// The digest of `data` in one call, by the portable rounds.
pub fn digest(data: &[u8]) -> [u8; DIGEST] { digest_by::<Portable>(data) }

/// The digest of `data` in one call, by the rounds `R`.
pub fn digest_by<R: Rounds>(data: &[u8]) -> [u8; DIGEST] {
    let mut hash = Hasher::<R>::new();
    hash.update(data);
    hash.finish()
}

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
