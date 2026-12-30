#![forbid(unsafe_code)]
//! Pure safe `#![no_std]` symmetric ciphers & AEADs (`AES-128/256` `CBC`, `CTR`, `GCM`, and
//! RFC 8439 `ChaCha20-Poly1305`) for `ports/openssl/` (`650-DEV-0015`).

use alloc::vec::Vec;
use super::hash_mac::ct_eq;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CipherAlg {
    Aes128Cbc,
    Aes256Cbc,
    Aes128Ctr,
    Aes256Ctr,
    Aes128Gcm,
    Aes256Gcm,
    ChaCha20Poly1305,
}

impl CipherAlg {
    pub const fn key_len(self) -> usize {
        match self {
            Self::Aes128Cbc | Self::Aes128Ctr | Self::Aes128Gcm => 16,
            Self::Aes256Cbc | Self::Aes256Ctr | Self::Aes256Gcm | Self::ChaCha20Poly1305 => 32,
        }
    }

    pub const fn default_iv_len(self) -> usize {
        match self {
            Self::Aes128Cbc | Self::Aes256Cbc | Self::Aes128Ctr | Self::Aes256Ctr => 16,
            Self::Aes128Gcm | Self::Aes256Gcm | Self::ChaCha20Poly1305 => 12,
        }
    }

    pub const fn block_size(self) -> usize {
        match self {
            Self::Aes128Cbc | Self::Aes256Cbc => 16,
            _ => 1,
        }
    }

    pub const fn is_aead(self) -> bool {
        matches!(
            self,
            Self::Aes128Gcm | Self::Aes256Gcm | Self::ChaCha20Poly1305
        )
    }
}

// ============================================================================
// AES-128 & AES-256 Block Cipher (FIPS 197)
// ============================================================================

const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

const INV_SBOX: [u8; 256] = [
    0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb,
    0x7c, 0xe3, 0x39, 0x82, 0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb,
    0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d, 0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e,
    0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49, 0x6d, 0x8b, 0xd1, 0x25,
    0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
    0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84,
    0x90, 0xd8, 0xab, 0x00, 0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06,
    0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02, 0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b,
    0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce, 0xf0, 0xb4, 0xe6, 0x73,
    0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
    0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b,
    0xfc, 0x56, 0x3e, 0x4b, 0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4,
    0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31, 0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f,
    0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f, 0x93, 0xc9, 0x9c, 0xef,
    0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
    0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
];

const RCON: [u8; 11] = [0x00, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];

#[inline]
fn xtime(x: u8) -> u8 {
    let hi = x >> 7;
    (x << 1) ^ (hi.wrapping_mul(0x1b))
}

#[inline]
fn gmul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    p
}

#[derive(Clone)]
pub struct AesKey {
    rounds: usize,
    rk: [[u8; 16]; 15],
}

impl AesKey {
    pub fn new_128(key: &[u8; 16]) -> Self {
        let mut w = [[0u8; 4]; 44];
        for i in 0..4 {
            w[i] = [key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]];
        }
        for i in 4..44 {
            let mut t = w[i - 1];
            if i % 4 == 0 {
                t = [
                    SBOX[t[1] as usize] ^ RCON[i / 4],
                    SBOX[t[2] as usize],
                    SBOX[t[3] as usize],
                    SBOX[t[0] as usize],
                ];
            }
            let prev = w[i - 4];
            w[i] = [prev[0] ^ t[0], prev[1] ^ t[1], prev[2] ^ t[2], prev[3] ^ t[3]];
        }
        let mut rk = [[0u8; 16]; 15];
        for r in 0..=10 {
            for c in 0..4 {
                rk[r][4 * c..4 * c + 4].copy_from_slice(&w[4 * r + c]);
            }
        }
        Self { rounds: 10, rk }
    }

    pub fn new_256(key: &[u8; 32]) -> Self {
        let mut w = [[0u8; 4]; 60];
        for i in 0..8 {
            w[i] = [key[4 * i], key[4 * i + 1], key[4 * i + 2], key[4 * i + 3]];
        }
        for i in 8..60 {
            let mut t = w[i - 1];
            if i % 8 == 0 {
                t = [
                    SBOX[t[1] as usize] ^ RCON[i / 8],
                    SBOX[t[2] as usize],
                    SBOX[t[3] as usize],
                    SBOX[t[0] as usize],
                ];
            } else if i % 8 == 4 {
                t = [
                    SBOX[t[0] as usize],
                    SBOX[t[1] as usize],
                    SBOX[t[2] as usize],
                    SBOX[t[3] as usize],
                ];
            }
            let prev = w[i - 8];
            w[i] = [prev[0] ^ t[0], prev[1] ^ t[1], prev[2] ^ t[2], prev[3] ^ t[3]];
        }
        let mut rk = [[0u8; 16]; 15];
        for r in 0..=14 {
            for c in 0..4 {
                rk[r][4 * c..4 * c + 4].copy_from_slice(&w[4 * r + c]);
            }
        }
        Self { rounds: 14, rk }
    }

    pub fn from_slice(key: &[u8]) -> Option<Self> {
        match key.len() {
            16 => {
                let mut k = [0u8; 16];
                k.copy_from_slice(key);
                Some(Self::new_128(&k))
            }
            32 => {
                let mut k = [0u8; 32];
                k.copy_from_slice(key);
                Some(Self::new_256(&k))
            }
            _ => None,
        }
    }

    pub fn encrypt_block(&self, input: &[u8; 16]) -> [u8; 16] {
        let mut s = *input;
        for i in 0..16 {
            s[i] ^= self.rk[0][i];
        }
        for r in 1..=self.rounds {
            // SubBytes + ShiftRows
            let t = [
                SBOX[s[0] as usize],
                SBOX[s[5] as usize],
                SBOX[s[10] as usize],
                SBOX[s[15] as usize],
                SBOX[s[4] as usize],
                SBOX[s[9] as usize],
                SBOX[s[14] as usize],
                SBOX[s[3] as usize],
                SBOX[s[8] as usize],
                SBOX[s[13] as usize],
                SBOX[s[2] as usize],
                SBOX[s[7] as usize],
                SBOX[s[12] as usize],
                SBOX[s[1] as usize],
                SBOX[s[6] as usize],
                SBOX[s[11] as usize],
            ];
            s = t;
            if r < self.rounds {
                // MixColumns
                for c in 0..4 {
                    let o = 4 * c;
                    let (a0, a1, a2, a3) = (s[o], s[o + 1], s[o + 2], s[o + 3]);
                    let all = a0 ^ a1 ^ a2 ^ a3;
                    s[o] = a0 ^ all ^ xtime(a0 ^ a1);
                    s[o + 1] = a1 ^ all ^ xtime(a1 ^ a2);
                    s[o + 2] = a2 ^ all ^ xtime(a2 ^ a3);
                    s[o + 3] = a3 ^ all ^ xtime(a3 ^ a0);
                }
            }
            for i in 0..16 {
                s[i] ^= self.rk[r][i];
            }
        }
        s
    }

    pub fn decrypt_block(&self, input: &[u8; 16]) -> [u8; 16] {
        let mut s = *input;
        for i in 0..16 {
            s[i] ^= self.rk[self.rounds][i];
        }
        for r in (0..self.rounds).rev() {
            // InvShiftRows + InvSubBytes
            let t = [
                INV_SBOX[s[0] as usize],
                INV_SBOX[s[13] as usize],
                INV_SBOX[s[10] as usize],
                INV_SBOX[s[7] as usize],
                INV_SBOX[s[4] as usize],
                INV_SBOX[s[1] as usize],
                INV_SBOX[s[14] as usize],
                INV_SBOX[s[11] as usize],
                INV_SBOX[s[8] as usize],
                INV_SBOX[s[5] as usize],
                INV_SBOX[s[2] as usize],
                INV_SBOX[s[15] as usize],
                INV_SBOX[s[12] as usize],
                INV_SBOX[s[9] as usize],
                INV_SBOX[s[6] as usize],
                INV_SBOX[s[3] as usize],
            ];
            s = t;
            for i in 0..16 {
                s[i] ^= self.rk[r][i];
            }
            if r > 0 {
                // InvMixColumns
                for c in 0..4 {
                    let o = 4 * c;
                    let (a0, a1, a2, a3) = (s[o], s[o + 1], s[o + 2], s[o + 3]);
                    s[o] = gmul(a0, 0x0e) ^ gmul(a1, 0x0b) ^ gmul(a2, 0x0d) ^ gmul(a3, 0x09);
                    s[o + 1] = gmul(a0, 0x09) ^ gmul(a1, 0x0e) ^ gmul(a2, 0x0b) ^ gmul(a3, 0x0d);
                    s[o + 2] = gmul(a0, 0x0d) ^ gmul(a1, 0x09) ^ gmul(a2, 0x0e) ^ gmul(a3, 0x0b);
                    s[o + 3] = gmul(a0, 0x0b) ^ gmul(a1, 0x0d) ^ gmul(a2, 0x09) ^ gmul(a3, 0x0e);
                }
            }
        }
        s
    }
}

// ============================================================================
// NIST SP 800-38D AES-GCM (`GF(2^128)` GHASH + GCTR)
// ============================================================================

/// Multiply `x` and `h` in `GF(2^128)` with GCM's bit-reflected polynomial `1 + x + x^2 + x^7 + x^128`.
fn ghash_mul(x: u128, h: u128) -> u128 {
    let mut z = 0u128;
    let mut v = h;
    for i in 0..128 {
        if ((x >> (127 - i)) & 1) != 0 {
            z ^= v;
        }
        let lsb = v & 1;
        v >>= 1;
        if lsb != 0 {
            v ^= 0xE100_0000_0000_0000_0000_0000_0000_0000u128;
        }
    }
    z
}

fn ghash_bytes(h: u128, mut acc: u128, data: &[u8]) -> u128 {
    let mut offset = 0usize;
    while offset + 16 <= data.len() {
        let mut blk = [0u8; 16];
        blk.copy_from_slice(&data[offset..offset + 16]);
        acc = ghash_mul(acc ^ u128::from_be_bytes(blk), h);
        offset += 16;
    }
    if offset < data.len() {
        let mut blk = [0u8; 16];
        blk[..data.len() - offset].copy_from_slice(&data[offset..]);
        acc = ghash_mul(acc ^ u128::from_be_bytes(blk), h);
    }
    acc
}

#[inline]
fn inc32(counter: &mut [u8; 16]) {
    let c = u32::from_be_bytes([counter[12], counter[13], counter[14], counter[15]]).wrapping_add(1);
    counter[12..16].copy_from_slice(&c.to_be_bytes());
}

fn gcm_j0(h: u128, iv: &[u8]) -> [u8; 16] {
    if iv.len() == 12 {
        let mut j0 = [0u8; 16];
        j0[..12].copy_from_slice(iv);
        j0[15] = 1;
        j0
    } else {
        let mut acc = ghash_bytes(h, 0, iv);
        let mut len_blk = [0u8; 16];
        len_blk[8..16].copy_from_slice(&((iv.len() as u64) * 8).to_be_bytes());
        acc = ghash_mul(acc ^ u128::from_be_bytes(len_blk), h);
        acc.to_be_bytes()
    }
}

pub fn aes_gcm_seal(aes: &AesKey, iv: &[u8], aad: &[u8], plaintext: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let h = u128::from_be_bytes(aes.encrypt_block(&[0u8; 16]));
    let j0 = gcm_j0(h, iv);
    let mut ctr = j0;
    let mut ct = Vec::with_capacity(plaintext.len());
    let mut off = 0usize;
    while off < plaintext.len() {
        inc32(&mut ctr);
        let ks = aes.encrypt_block(&ctr);
        let n = (plaintext.len() - off).min(16);
        for i in 0..n {
            ct.push(plaintext[off + i] ^ ks[i]);
        }
        off += n;
    }

    let mut acc = ghash_bytes(h, 0, aad);
    acc = ghash_bytes(h, acc, &ct);
    let mut len_blk = [0u8; 16];
    len_blk[..8].copy_from_slice(&((aad.len() as u64) * 8).to_be_bytes());
    len_blk[8..16].copy_from_slice(&((ct.len() as u64) * 8).to_be_bytes());
    acc = ghash_mul(acc ^ u128::from_be_bytes(len_blk), h);

    let s_j0 = u128::from_be_bytes(aes.encrypt_block(&j0));
    let tag = (acc ^ s_j0).to_be_bytes();
    (ct, tag)
}

pub fn aes_gcm_open(
    aes: &AesKey,
    iv: &[u8],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8],
) -> Option<Vec<u8>> {
    if tag.len() != 16 {
        return None;
    }
    let h = u128::from_be_bytes(aes.encrypt_block(&[0u8; 16]));
    let j0 = gcm_j0(h, iv);

    let mut acc = ghash_bytes(h, 0, aad);
    acc = ghash_bytes(h, acc, ciphertext);
    let mut len_blk = [0u8; 16];
    len_blk[..8].copy_from_slice(&((aad.len() as u64) * 8).to_be_bytes());
    len_blk[8..16].copy_from_slice(&((ciphertext.len() as u64) * 8).to_be_bytes());
    acc = ghash_mul(acc ^ u128::from_be_bytes(len_blk), h);
    let s_j0 = u128::from_be_bytes(aes.encrypt_block(&j0));
    let expected_tag = (acc ^ s_j0).to_be_bytes();
    if !ct_eq(&expected_tag, tag) {
        return None;
    }

    let mut ctr = j0;
    let mut pt = Vec::with_capacity(ciphertext.len());
    let mut off = 0usize;
    while off < ciphertext.len() {
        inc32(&mut ctr);
        let ks = aes.encrypt_block(&ctr);
        let n = (ciphertext.len() - off).min(16);
        for i in 0..n {
            pt.push(ciphertext[off + i] ^ ks[i]);
        }
        off += n;
    }
    Some(pt)
}

// ============================================================================
// RFC 8439 ChaCha20-Poly1305 AEAD
// ============================================================================

#[inline]
fn chacha_qr(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

pub fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut st = [0u32; 16];
    st[0] = 0x6170_7865;
    st[1] = 0x3320_646e;
    st[2] = 0x7962_2d32;
    st[3] = 0x6b20_6574;
    for i in 0..8 {
        let o = i * 4;
        st[4 + i] = u32::from_le_bytes([key[o], key[o + 1], key[o + 2], key[o + 3]]);
    }
    st[12] = counter;
    for i in 0..3 {
        let o = i * 4;
        st[13 + i] = u32::from_le_bytes([nonce[o], nonce[o + 1], nonce[o + 2], nonce[o + 3]]);
    }
    let init = st;
    for _ in 0..10 {
        chacha_qr(&mut st, 0, 4, 8, 12);
        chacha_qr(&mut st, 1, 5, 9, 13);
        chacha_qr(&mut st, 2, 6, 10, 14);
        chacha_qr(&mut st, 3, 7, 11, 15);
        chacha_qr(&mut st, 0, 5, 10, 15);
        chacha_qr(&mut st, 1, 6, 11, 12);
        chacha_qr(&mut st, 2, 7, 8, 13);
        chacha_qr(&mut st, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        let w = st[i].wrapping_add(init[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

fn chacha20_xor(key: &[u8; 32], start_counter: u32, nonce: &[u8; 12], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut ctr = start_counter;
    let mut off = 0usize;
    while off < data.len() {
        let ks = chacha20_block(key, ctr, nonce);
        let n = (data.len() - off).min(64);
        for i in 0..n {
            out.push(data[off + i] ^ ks[i]);
        }
        off += n;
        ctr = ctr.wrapping_add(1);
    }
    out
}

/// RFC 8439 §2.5 Poly1305 MAC over `GF(2^130 - 5)` using 26-bit limb radix `2^26`.
pub fn poly1305_mac(one_time_key: &[u8; 32], msg: &[u8]) -> [u8; 16] {
    let t0 = u32::from_le_bytes([one_time_key[0], one_time_key[1], one_time_key[2], one_time_key[3]]);
    let t1 = u32::from_le_bytes([one_time_key[4], one_time_key[5], one_time_key[6], one_time_key[7]]);
    let t2 = u32::from_le_bytes([one_time_key[8], one_time_key[9], one_time_key[10], one_time_key[11]]);
    let t3 = u32::from_le_bytes([one_time_key[12], one_time_key[13], one_time_key[14], one_time_key[15]]);

    let r0 = (t0 & 0x03ff_ffff) as u64;
    let r1 = (((t0 >> 26) | (t1 << 6)) & 0x03ff_ff03) as u64;
    let r2 = (((t1 >> 20) | (t2 << 12)) & 0x03ff_c0ff) as u64;
    let r3 = (((t2 >> 14) | (t3 << 18)) & 0x03f0_3fff) as u64;
    let r4 = ((t3 >> 8) & 0x000f_ffff) as u64;

    let s1 = r1 * 5;
    let s2 = r2 * 5;
    let s3 = r3 * 5;
    let s4 = r4 * 5;

    let (mut h0, mut h1, mut h2, mut h3, mut h4) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut off = 0usize;
    while off < msg.len() {
        let rem = msg.len() - off;
        let mut blk = [0u8; 17];
        let hibit = if rem >= 16 {
            blk[..16].copy_from_slice(&msg[off..off + 16]);
            off += 16;
            1u64 << 24
        } else {
            blk[..rem].copy_from_slice(&msg[off..]);
            blk[rem] = 1;
            off += rem;
            0u64
        };

        let w0 = u32::from_le_bytes([blk[0], blk[1], blk[2], blk[3]]);
        let w1 = u32::from_le_bytes([blk[4], blk[5], blk[6], blk[7]]);
        let w2 = u32::from_le_bytes([blk[8], blk[9], blk[10], blk[11]]);
        let w3 = u32::from_le_bytes([blk[12], blk[13], blk[14], blk[15]]);

        h0 += (w0 & 0x03ff_ffff) as u64;
        h1 += (((w0 >> 26) | (w1 << 6)) & 0x03ff_ffff) as u64;
        h2 += (((w1 >> 20) | (w2 << 12)) & 0x03ff_ffff) as u64;
        h3 += (((w2 >> 14) | (w3 << 18)) & 0x03ff_ffff) as u64;
        h4 += ((w3 >> 8) as u64) | hibit | ((blk[16] as u64) << 24);

        let d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1;
        let d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2;
        let d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3;
        let d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4;
        let d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0;

        let mut c = d0 >> 26;
        h0 = d0 & 0x03ff_ffff;
        let t = d1 + c;
        c = t >> 26;
        h1 = t & 0x03ff_ffff;
        let t = d2 + c;
        c = t >> 26;
        h2 = t & 0x03ff_ffff;
        let t = d3 + c;
        c = t >> 26;
        h3 = t & 0x03ff_ffff;
        let t = d4 + c;
        c = t >> 26;
        h4 = t & 0x03ff_ffff;
        h0 += c * 5;
        c = h0 >> 26;
        h0 &= 0x03ff_ffff;
        h1 += c;
    }

    // Final full reduction mod `2^130 - 5`
    let mut c = h1 >> 26;
    h1 &= 0x03ff_ffff;
    h2 += c;
    c = h2 >> 26;
    h2 &= 0x03ff_ffff;
    h3 += c;
    c = h3 >> 26;
    h3 &= 0x03ff_ffff;
    h4 += c;
    c = h4 >> 26;
    h4 &= 0x03ff_ffff;
    h0 += c * 5;
    c = h0 >> 26;
    h0 &= 0x03ff_ffff;
    h1 += c;

    let mut g0 = h0.wrapping_add(5);
    c = g0 >> 26;
    g0 &= 0x03ff_ffff;
    let mut g1 = h1.wrapping_add(c);
    c = g1 >> 26;
    g1 &= 0x03ff_ffff;
    let mut g2 = h2.wrapping_add(c);
    c = g2 >> 26;
    g2 &= 0x03ff_ffff;
    let mut g3 = h3.wrapping_add(c);
    c = g3 >> 26;
    g3 &= 0x03ff_ffff;
    let g4 = h4.wrapping_add(c).wrapping_sub(1 << 26);

    // `mask` is all-0 if `g4` underflowed (meaning `h < 2^130 - 5`), else all-1
    let mask = (g4 >> 63).wrapping_sub(1);
    let nmask = !mask;
    h0 = (h0 & nmask) | (g0 & mask);
    h1 = (h1 & nmask) | (g1 & mask);
    h2 = (h2 & nmask) | (g2 & mask);
    h3 = (h3 & nmask) | (g3 & mask);
    h4 = (h4 & nmask) | (g4 & mask);

    let f0 = ((h0 | (h1 << 26)) & 0xffff_ffff) as u128;
    let f1 = (((h1 >> 6) | (h2 << 20)) & 0xffff_ffff) as u128;
    let f2 = (((h2 >> 12) | (h3 << 14)) & 0xffff_ffff) as u128;
    let f3 = (((h3 >> 18) | (h4 << 8)) & 0xffff_ffff) as u128;

    let mut pad_bytes = [0u8; 16];
    pad_bytes.copy_from_slice(&one_time_key[16..32]);
    let pad = u128::from_le_bytes(pad_bytes);
    let acc = f0 | (f1 << 32) | (f2 << 64) | (f3 << 96);
    acc.wrapping_add(pad).to_le_bytes()
}

fn poly1305_aead_input(aad: &[u8], ct: &[u8]) -> Vec<u8> {
    let pad_aad = (16 - (aad.len() & 15)) & 15;
    let pad_ct = (16 - (ct.len() & 15)) & 15;
    let mut m = Vec::with_capacity(aad.len() + pad_aad + ct.len() + pad_ct + 16);
    m.extend_from_slice(aad);
    m.resize(m.len() + pad_aad, 0);
    m.extend_from_slice(ct);
    m.resize(m.len() + pad_ct, 0);
    m.extend_from_slice(&(aad.len() as u64).to_le_bytes());
    m.extend_from_slice(&(ct.len() as u64).to_le_bytes());
    m
}

pub fn chacha20_poly1305_seal(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    plaintext: &[u8],
) -> (Vec<u8>, [u8; 16]) {
    let otk_blk = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&otk_blk[..32]);
    let ct = chacha20_xor(key, 1, nonce, plaintext);
    let mac_in = poly1305_aead_input(aad, &ct);
    let tag = poly1305_mac(&otk, &mac_in);
    (ct, tag)
}

pub fn chacha20_poly1305_open(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8],
) -> Option<Vec<u8>> {
    if tag.len() != 16 {
        return None;
    }
    let otk_blk = chacha20_block(key, 0, nonce);
    let mut otk = [0u8; 32];
    otk.copy_from_slice(&otk_blk[..32]);
    let mac_in = poly1305_aead_input(aad, ciphertext);
    let expected = poly1305_mac(&otk, &mac_in);
    if !ct_eq(&expected, tag) {
        return None;
    }
    Some(chacha20_xor(key, 1, nonce, ciphertext))
}

// ============================================================================
// Stateful Streaming `EVP_CIPHER_CTX` Engine
// ============================================================================

pub struct EvpCipherEngine {
    pub alg: Option<CipherAlg>,
    pub encrypt: bool,
    pub padding: bool,
    pub iv_len: usize,
    key: Vec<u8>,
    iv: Vec<u8>,
    aad: Vec<u8>,
    buf: Vec<u8>,
    ctr_ks: [u8; 16],
    ctr_ks_pos: usize,
    cbc_chain: [u8; 16],
    pub tag: [u8; 16],
    pub has_tag: bool,
}

impl EvpCipherEngine {
    pub fn new() -> Self {
        Self {
            alg: None,
            encrypt: true,
            padding: true,
            iv_len: 12,
            key: Vec::new(),
            iv: Vec::new(),
            aad: Vec::new(),
            buf: Vec::new(),
            ctr_ks: [0u8; 16],
            ctr_ks_pos: 16,
            cbc_chain: [0u8; 16],
            tag: [0u8; 16],
            has_tag: false,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn init(
        &mut self,
        alg: Option<CipherAlg>,
        key: Option<&[u8]>,
        iv: Option<&[u8]>,
        encrypt: Option<bool>,
    ) -> bool {
        if let Some(a) = alg {
            if self.alg != Some(a) {
                self.alg = Some(a);
                self.iv_len = a.default_iv_len();
            }
        }
        if let Some(enc) = encrypt {
            self.encrypt = enc;
        }
        let Some(cur_alg) = self.alg else {
            return false;
        };
        if let Some(k) = key {
            if k.len() != cur_alg.key_len() {
                return false;
            }
            self.key = k.to_vec();
        }
        if let Some(v) = iv {
            let take = if cur_alg.is_aead() {
                self.iv_len
            } else {
                cur_alg.default_iv_len()
            };
            if v.len() < take {
                return false;
            }
            self.iv = v[..take].to_vec();
            if !cur_alg.is_aead() && take == 16 {
                self.cbc_chain.copy_from_slice(&v[..16]);
                self.ctr_ks_pos = 16;
            }
        }
        self.aad.clear();
        self.buf.clear();
        true
    }

    pub fn set_iv_len(&mut self, len: usize) -> bool {
        let Some(a) = self.alg else {
            return false;
        };
        if !a.is_aead() || len == 0 || len > 64 {
            return false;
        }
        if matches!(a, CipherAlg::ChaCha20Poly1305) && len != 12 {
            return false;
        }
        self.iv_len = len;
        true
    }

    pub fn add_aad(&mut self, data: &[u8]) -> bool {
        let Some(a) = self.alg else {
            return false;
        };
        if !a.is_aead() {
            return false;
        }
        self.aad.extend_from_slice(data);
        true
    }

    pub fn update(&mut self, input: &[u8]) -> Option<Vec<u8>> {
        let a = self.alg?;
        if self.key.len() != a.key_len() {
            return None;
        }
        match a {
            CipherAlg::Aes128Gcm | CipherAlg::Aes256Gcm | CipherAlg::ChaCha20Poly1305 => {
                // Buffer AEAD payload so `DecryptFinal_ex` never releases unauthenticated plaintext (MC-11.6)
                // and `EncryptUpdate` streams ciphertext cleanly for `EncryptFinal_ex` tag generation.
                if self.encrypt {
                    let prev_len = self.buf.len();
                    self.buf.extend_from_slice(input);
                    // Produce streaming keystream output for the newly appended slice
                    match a {
                        CipherAlg::Aes128Gcm | CipherAlg::Aes256Gcm => {
                            let aes = AesKey::from_slice(&self.key)?;
                            let h = u128::from_be_bytes(aes.encrypt_block(&[0u8; 16]));
                            let mut ctr = gcm_j0(h, &self.iv);
                            let skip_blocks = prev_len / 16;
                            for _ in 0..=skip_blocks {
                                inc32(&mut ctr);
                            }
                            let mut ks = aes.encrypt_block(&ctr);
                            let mut ks_idx = prev_len % 16;
                            let mut out = Vec::with_capacity(input.len());
                            for &b in input {
                                if ks_idx == 16 {
                                    inc32(&mut ctr);
                                    ks = aes.encrypt_block(&ctr);
                                    ks_idx = 0;
                                }
                                out.push(b ^ ks[ks_idx]);
                                ks_idx += 1;
                            }
                            Some(out)
                        }
                        CipherAlg::ChaCha20Poly1305 => {
                            if self.iv.len() != 12 {
                                return None;
                            }
                            let mut k32 = [0u8; 32];
                            k32.copy_from_slice(&self.key);
                            let mut n12 = [0u8; 12];
                            n12.copy_from_slice(&self.iv);
                            let mut blk_idx = 1u32 + (prev_len / 64) as u32;
                            let mut ks = chacha20_block(&k32, blk_idx, &n12);
                            let mut ks_idx = prev_len % 64;
                            let mut out = Vec::with_capacity(input.len());
                            for &b in input {
                                if ks_idx == 64 {
                                    blk_idx = blk_idx.wrapping_add(1);
                                    ks = chacha20_block(&k32, blk_idx, &n12);
                                    ks_idx = 0;
                                }
                                out.push(b ^ ks[ks_idx]);
                                ks_idx += 1;
                            }
                            Some(out)
                        }
                        _ => unreachable!(),
                    }
                } else {
                    self.buf.extend_from_slice(input);
                    Some(Vec::new())
                }
            }
            CipherAlg::Aes128Ctr | CipherAlg::Aes256Ctr => {
                if self.iv.len() < 16 {
                    return None;
                }
                let aes = AesKey::from_slice(&self.key)?;
                let mut out = Vec::with_capacity(input.len());
                for &b in input {
                    if self.ctr_ks_pos >= 16 {
                        self.ctr_ks = aes.encrypt_block(&self.cbc_chain);
                        // Full 128-bit big-endian counter increment in OpenSSL AES-CTR
                        let next = u128::from_be_bytes(self.cbc_chain).wrapping_add(1);
                        self.cbc_chain = next.to_be_bytes();
                        self.ctr_ks_pos = 0;
                    }
                    out.push(b ^ self.ctr_ks[self.ctr_ks_pos]);
                    self.ctr_ks_pos += 1;
                }
                Some(out)
            }
            CipherAlg::Aes128Cbc | CipherAlg::Aes256Cbc => {
                if self.iv.len() < 16 {
                    return None;
                }
                let aes = AesKey::from_slice(&self.key)?;
                self.buf.extend_from_slice(input);
                let mut out = Vec::new();
                if self.encrypt {
                    while self.buf.len() >= 16 {
                        let mut blk = [0u8; 16];
                        for i in 0..16 {
                            blk[i] = self.buf[i] ^ self.cbc_chain[i];
                        }
                        let enc = aes.encrypt_block(&blk);
                        self.cbc_chain = enc;
                        out.extend_from_slice(&enc);
                        self.buf.drain(..16);
                    }
                } else {
                    // When PKCS#7 padding is enabled on decrypt, keep at least 16 bytes for Final_ex
                    let hold = if self.padding { 16 } else { 0 };
                    while self.buf.len() > hold && (self.buf.len() - hold) >= 16 {
                        let mut blk = [0u8; 16];
                        blk.copy_from_slice(&self.buf[..16]);
                        let mut dec = aes.decrypt_block(&blk);
                        for i in 0..16 {
                            dec[i] ^= self.cbc_chain[i];
                        }
                        self.cbc_chain = blk;
                        out.extend_from_slice(&dec);
                        self.buf.drain(..16);
                    }
                    if !self.padding && self.buf.len() == 16 {
                        let mut blk = [0u8; 16];
                        blk.copy_from_slice(&self.buf[..16]);
                        let mut dec = aes.decrypt_block(&blk);
                        for i in 0..16 {
                            dec[i] ^= self.cbc_chain[i];
                        }
                        self.cbc_chain = blk;
                        out.extend_from_slice(&dec);
                        self.buf.clear();
                    }
                }
                Some(out)
            }
        }
    }

    pub fn finalize(&mut self) -> Option<Vec<u8>> {
        let a = self.alg?;
        match a {
            CipherAlg::Aes128Gcm | CipherAlg::Aes256Gcm => {
                let aes = AesKey::from_slice(&self.key)?;
                if self.encrypt {
                    let (_ct, tag) = aes_gcm_seal(&aes, &self.iv, &self.aad, &self.buf);
                    self.tag = tag;
                    self.has_tag = true;
                    self.buf.clear();
                    Some(Vec::new())
                } else {
                    if !self.has_tag {
                        return None;
                    }
                    let pt = aes_gcm_open(&aes, &self.iv, &self.aad, &self.buf, &self.tag)?;
                    self.buf.clear();
                    Some(pt)
                }
            }
            CipherAlg::ChaCha20Poly1305 => {
                if self.key.len() != 32 || self.iv.len() != 12 {
                    return None;
                }
                let mut k32 = [0u8; 32];
                k32.copy_from_slice(&self.key);
                let mut n12 = [0u8; 12];
                n12.copy_from_slice(&self.iv);
                if self.encrypt {
                    let (_ct, tag) = chacha20_poly1305_seal(&k32, &n12, &self.aad, &self.buf);
                    self.tag = tag;
                    self.has_tag = true;
                    self.buf.clear();
                    Some(Vec::new())
                } else {
                    if !self.has_tag {
                        return None;
                    }
                    let pt = chacha20_poly1305_open(&k32, &n12, &self.aad, &self.buf, &self.tag)?;
                    self.buf.clear();
                    Some(pt)
                }
            }
            CipherAlg::Aes128Ctr | CipherAlg::Aes256Ctr => Some(Vec::new()),
            CipherAlg::Aes128Cbc | CipherAlg::Aes256Cbc => {
                let aes = AesKey::from_slice(&self.key)?;
                if self.encrypt {
                    if !self.padding {
                        return if self.buf.is_empty() {
                            Some(Vec::new())
                        } else {
                            None
                        };
                    }
                    let pad = 16 - (self.buf.len() % 16);
                    let mut blk = [pad as u8; 16];
                    blk[..self.buf.len()].copy_from_slice(&self.buf);
                    self.buf.clear();
                    for i in 0..16 {
                        blk[i] ^= self.cbc_chain[i];
                    }
                    let enc = aes.encrypt_block(&blk);
                    self.cbc_chain = enc;
                    Some(enc.to_vec())
                } else {
                    if !self.padding {
                        return if self.buf.is_empty() {
                            Some(Vec::new())
                        } else {
                            None
                        };
                    }
                    if self.buf.len() != 16 {
                        return None;
                    }
                    let mut blk = [0u8; 16];
                    blk.copy_from_slice(&self.buf);
                    self.buf.clear();
                    let mut dec = aes.decrypt_block(&blk);
                    for i in 0..16 {
                        dec[i] ^= self.cbc_chain[i];
                    }
                    self.cbc_chain = blk;
                    let pad = dec[15] as usize;
                    if !(1..=16).contains(&pad) {
                        return None;
                    }
                    for &b in &dec[16 - pad..] {
                        if b as usize != pad {
                            return None;
                        }
                    }
                    Some(dec[..16 - pad].to_vec())
                }
            }
        }
    }
}
