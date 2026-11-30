// The kernel's random generator (100000-KRN-0279): ChaCha20's block function (RFC 8439) and a generator that rekeys
// itself from each block it makes, so a key read after a call tells nothing of the bytes given before. Free of the
// kernel, for the host tests (tests/random_host.rs).

const SIGMA: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

#[inline(always)]
fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(7);
}

/// One ChaCha20 block of `key`, `counter` and `nonce`, as the words RFC 8439 serializes little-endian.
pub fn block(key: &[u32; 8], counter: u32, nonce: &[u32; 3]) -> [u32; 16] {
    let mut input = [0u32; 16];
    input[..4].copy_from_slice(&SIGMA);
    input[4..12].copy_from_slice(key);
    input[12] = counter;
    input[13..].copy_from_slice(nonce);
    let mut s = input;
    for _ in 0..10 {
        quarter(&mut s, 0, 4, 8, 12); quarter(&mut s, 1, 5, 9, 13); quarter(&mut s, 2, 6, 10, 14); quarter(&mut s, 3, 7, 11, 15);
        quarter(&mut s, 0, 5, 10, 15); quarter(&mut s, 1, 6, 11, 12); quarter(&mut s, 2, 7, 8, 13); quarter(&mut s, 3, 4, 9, 14);
    }
    for (word, start) in s.iter_mut().zip(input) { *word = word.wrapping_add(start); }
    s
}

/// 32 bytes as ChaCha20's eight key words.
pub fn key_words(bytes: &[u8; 32]) -> [u32; 8] {
    core::array::from_fn(|i| u32::from_le_bytes([bytes[4 * i], bytes[4 * i + 1], bytes[4 * i + 2], bytes[4 * i + 3]]))
}

/// Fast key erasure: each call makes one block, keeps its first half as the next key and gives the second.
pub struct Generator { key: [u32; 8], calls: u64 }

impl Generator {
    pub const fn empty() -> Self { Self { key: [0; 8], calls: 0 } }
    pub fn new(seed: &[u8; 32]) -> Self { Self { key: key_words(seed), calls: 0 } }
    /// Folds 32 more bytes into the key, as a second source's (they cannot make a good key worse).
    pub fn mix(&mut self, more: &[u8; 32]) {
        let more = key_words(more);
        for (k, m) in self.key.iter_mut().zip(more) { *k ^= m; }
        let _ = self.next(0);
    }
    /// 32 bytes; `stir` (the counter's value) goes into the nonce with the call's number.
    pub fn next(&mut self, stir: u64) -> [u8; 32] {
        let out = block(&self.key, 0, &[self.calls as u32, (self.calls >> 32) as u32, stir as u32 ^ (stir >> 32) as u32]);
        self.calls = self.calls.wrapping_add(1);
        self.key.copy_from_slice(&out[..8]);
        let mut bytes = [0u8; 32];
        for (chunk, word) in bytes.chunks_exact_mut(4).zip(&out[8..]) { chunk.copy_from_slice(&word.to_le_bytes()); }
        bytes
    }
    pub fn calls(&self) -> u64 { self.calls }
}
