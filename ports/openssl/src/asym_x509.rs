#![forbid(unsafe_code)]
//! Pure safe `#![no_std]` public-key cryptography (`X25519`, `Ed25519`, `NIST P-256` ECDSA/ECDH,
//! `RSA-2048/4096` PKCS#1 v1.5 & RSA-PSS verification) and Base64/PEM + ASN.1 DER X.509v3
//! certificate chain verifier for `ports/openssl/` (`650-DEV-0015`).

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

use super::hash_mac::{
    ct_eq, digest_oneshot, hmac_oneshot, sha512_oneshot, DigestAlg, Sha512State,
};

// OpenSSL `X509_V_*` verification status constants
pub const X509_V_OK: i32 = 0;
pub const X509_V_ERR_CERT_SIGNATURE_FAILURE: i32 = 7;
pub const X509_V_ERR_CERT_NOT_YET_VALID: i32 = 9;
pub const X509_V_ERR_CERT_HAS_EXPIRED: i32 = 10;
pub const X509_V_ERR_DEPTH_ZERO_SELF_SIGNED_CERT: i32 = 18;
pub const X509_V_ERR_SELF_SIGNED_CERT_IN_CHAIN: i32 = 19;
pub const X509_V_ERR_UNABLE_TO_GET_ISSUER_CERT_LOCALLY: i32 = 20;
pub const X509_V_ERR_INVALID_CA: i32 = 24;
pub const X509_V_ERR_CERT_UNTRUSTED: i32 = 27;
pub const X509_V_ERR_HOSTNAME_MISMATCH: i32 = 62;
pub const X509_V_ERR_IP_ADDRESS_MISMATCH: i32 = 64;

// ============================================================================
// Arbitrary-Precision Unsigned Integer (`BigUint`, little-endian `u64` limbs)
// ============================================================================

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BigUint {
    limbs: Vec<u64>, // normalized: no trailing zero limbs
}

impl BigUint {
    pub fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    pub fn one() -> Self {
        Self { limbs: vec![1] }
    }

    pub fn from_u64(v: u64) -> Self {
        if v == 0 {
            Self::zero()
        } else {
            Self { limbs: vec![v] }
        }
    }

    fn normalize(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    pub fn bit_len(&self) -> usize {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() - 1) * 64 + (64 - top.leading_zeros() as usize),
        }
    }

    pub fn bit(&self, idx: usize) -> bool {
        let w = idx / 64;
        let b = idx % 64;
        self.limbs.get(w).is_some_and(|&limb| ((limb >> b) & 1) != 0)
    }

    pub fn set_bit(&mut self, idx: usize) {
        let w = idx / 64;
        let b = idx % 64;
        if self.limbs.len() <= w {
            self.limbs.resize(w + 1, 0);
        }
        self.limbs[w] |= 1u64 << b;
    }

    pub fn from_be_bytes(bytes: &[u8]) -> Self {
        let first_nz = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
        let slice = &bytes[first_nz..];
        if slice.is_empty() {
            return Self::zero();
        }
        let n_limbs = (slice.len() + 7) / 8;
        let mut limbs = Vec::with_capacity(n_limbs);
        let mut end = slice.len();
        while end > 0 {
            let start = end.saturating_sub(8);
            let mut buf = [0u8; 8];
            let chunk = &slice[start..end];
            buf[8 - chunk.len()..].copy_from_slice(chunk);
            limbs.push(u64::from_be_bytes(buf));
            end = start;
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    pub fn from_le_bytes(bytes: &[u8]) -> Self {
        let n_limbs = (bytes.len() + 7) / 8;
        let mut limbs = Vec::with_capacity(n_limbs);
        let mut off = 0usize;
        while off < bytes.len() {
            let end = (off + 8).min(bytes.len());
            let mut buf = [0u8; 8];
            buf[..end - off].copy_from_slice(&bytes[off..end]);
            limbs.push(u64::from_le_bytes(buf));
            off = end;
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    pub fn to_be_bytes_padded(&self, len: usize) -> Vec<u8> {
        let mut out = vec![0u8; len];
        for i in 0..len {
            let byte_idx_le = i;
            let limb_idx = byte_idx_le / 8;
            let shift = (byte_idx_le % 8) * 8;
            let b = self
                .limbs
                .get(limb_idx)
                .map_or(0u8, |&w| ((w >> shift) & 0xFF) as u8);
            out[len - 1 - i] = b;
        }
        out
    }

    pub fn to_le_bytes_padded(&self, len: usize) -> Vec<u8> {
        let mut out = vec![0u8; len];
        for (i, slot) in out.iter_mut().enumerate() {
            let limb_idx = i / 8;
            let shift = (i % 8) * 8;
            *slot = self
                .limbs
                .get(limb_idx)
                .map_or(0u8, |&w| ((w >> shift) & 0xFF) as u8);
        }
        out
    }

    pub fn cmp(&self, other: &Self) -> Ordering {
        match self.limbs.len().cmp(&other.limbs.len()) {
            Ordering::Equal => {
                for i in (0..self.limbs.len()).rev() {
                    match self.limbs[i].cmp(&other.limbs[i]) {
                        Ordering::Equal => continue,
                        ord => return ord,
                    }
                }
                Ordering::Equal
            }
            ord => ord,
        }
    }

    pub fn add(&self, other: &Self) -> Self {
        let max_len = self.limbs.len().max(other.limbs.len());
        let mut limbs = Vec::with_capacity(max_len + 1);
        let mut carry = 0u128;
        for i in 0..max_len {
            let a = *self.limbs.get(i).unwrap_or(&0) as u128;
            let b = *other.limbs.get(i).unwrap_or(&0) as u128;
            let s = a + b + carry;
            limbs.push(s as u64);
            carry = s >> 64;
        }
        if carry != 0 {
            limbs.push(carry as u64);
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    /// Assumes `self >= other`.
    pub fn sub(&self, other: &Self) -> Self {
        let mut limbs = Vec::with_capacity(self.limbs.len());
        let mut borrow = 0i128;
        for i in 0..self.limbs.len() {
            let a = self.limbs[i] as i128;
            let b = *other.limbs.get(i).unwrap_or(&0) as i128;
            let d = a - b - borrow;
            if d < 0 {
                limbs.push((d + (1i128 << 64)) as u64);
                borrow = 1;
            } else {
                limbs.push(d as u64);
                borrow = 0;
            }
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    pub fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut limbs = vec![0u64; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u128;
            for (j, &b) in other.limbs.iter().enumerate() {
                let prod = (a as u128) * (b as u128) + (limbs[i + j] as u128) + carry;
                limbs[i + j] = prod as u64;
                carry = prod >> 64;
            }
            limbs[i + other.limbs.len()] = carry as u64;
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    pub fn shl1(&mut self) {
        let mut carry = 0u64;
        for w in &mut self.limbs {
            let next_carry = *w >> 63;
            *w = (*w << 1) | carry;
            carry = next_carry;
        }
        if carry != 0 {
            self.limbs.push(carry);
        }
    }

    pub fn rem_mod(&self, modulus: &Self) -> Self {
        if modulus.is_zero() {
            return Self::zero();
        }
        if self.cmp(modulus) == Ordering::Less {
            return self.clone();
        }
        let mut rem = Self::zero();
        for bit_idx in (0..self.bit_len()).rev() {
            rem.shl1();
            if self.bit(bit_idx) {
                if rem.limbs.is_empty() {
                    rem.limbs.push(1);
                } else {
                    rem.limbs[0] |= 1;
                }
            }
            if rem.cmp(modulus) != Ordering::Less {
                rem = rem.sub(modulus);
            }
        }
        rem
    }

    pub fn mod_add(&self, other: &Self, m: &Self) -> Self {
        let s = self.add(other);
        if s.cmp(m) != Ordering::Less {
            s.rem_mod(m)
        } else {
            s
        }
    }

    pub fn mod_sub(&self, other: &Self, m: &Self) -> Self {
        let a = if self.cmp(m) != Ordering::Less {
            self.rem_mod(m)
        } else {
            self.clone()
        };
        let b = if other.cmp(m) != Ordering::Less {
            other.rem_mod(m)
        } else {
            other.clone()
        };
        if a.cmp(&b) != Ordering::Less {
            a.sub(&b)
        } else {
            m.sub(&b.sub(&a))
        }
    }

    pub fn mod_mul(&self, other: &Self, m: &Self) -> Self {
        self.mul(other).rem_mod(m)
    }

    pub fn mod_pow(&self, exp: &Self, m: &Self) -> Self {
        if m.is_zero() {
            return Self::zero();
        }
        let mut result = Self::one().rem_mod(m);
        let mut base = self.rem_mod(m);
        let bits = exp.bit_len();
        for i in 0..bits {
            if exp.bit(i) {
                result = result.mod_mul(&base, m);
            }
            if i + 1 < bits {
                base = base.mod_mul(&base, m);
            }
        }
        result
    }

    /// Modular inverse `a^(p - 2) mod p` for prime `p > 2`.
    pub fn mod_inv_prime(&self, p: &Self) -> Option<Self> {
        let a = self.rem_mod(p);
        if a.is_zero() {
            return None;
        }
        let exp = p.sub(&Self::from_u64(2));
        Some(a.mod_pow(&exp, p))
    }
}

// ============================================================================
// GF(2^255 - 19) Field Element for X25519 (RFC 7748) & Ed25519 (RFC 8032)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Fe25519([i64; 10]); // Radix 2^25.5 (26/25 alternating bits)

impl Fe25519 {
    const ZERO: Self = Self([0; 10]);
    const ONE: Self = Self([1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

    fn from_bytes(s: &[u8; 32]) -> Self {
        let load3 = |o: usize| -> i64 {
            (s[o] as i64) | ((s[o + 1] as i64) << 8) | ((s[o + 2] as i64) << 16)
        };
        let load4 = |o: usize| -> i64 {
            (s[o] as i64)
                | ((s[o + 1] as i64) << 8)
                | ((s[o + 2] as i64) << 16)
                | ((s[o + 3] as i64) << 24)
        };
        let mut h0 = load4(0);
        let mut h1 = load3(4) << 6;
        let mut h2 = load3(7) << 5;
        let mut h3 = load3(10) << 3;
        let mut h4 = load3(13) << 2;
        let mut h5 = load4(16);
        let mut h6 = load3(20) << 7;
        let mut h7 = load3(23) << 5;
        let mut h8 = load3(26) << 4;
        let mut h9 = (load3(29) & 0x7F_FFFF) << 2;

        let carry9 = (h9 + (1 << 24)) >> 25;
        h0 += carry9 * 19;
        h9 -= carry9 << 25;
        let carry1 = (h1 + (1 << 24)) >> 25;
        h2 += carry1;
        h1 -= carry1 << 25;
        let carry3 = (h3 + (1 << 24)) >> 25;
        h4 += carry3;
        h3 -= carry3 << 25;
        let carry5 = (h5 + (1 << 24)) >> 25;
        h6 += carry5;
        h5 -= carry5 << 25;
        let carry7 = (h7 + (1 << 24)) >> 25;
        h8 += carry7;
        h7 -= carry7 << 25;

        let carry0 = (h0 + (1 << 25)) >> 26;
        h1 += carry0;
        h0 -= carry0 << 26;
        let carry2 = (h2 + (1 << 25)) >> 26;
        h3 += carry2;
        h2 -= carry2 << 26;
        let carry4 = (h4 + (1 << 25)) >> 26;
        h5 += carry4;
        h4 -= carry4 << 26;
        let carry6 = (h6 + (1 << 25)) >> 26;
        h7 += carry6;
        h6 -= carry6 << 26;
        let carry8 = (h8 + (1 << 25)) >> 26;
        h9 += carry8;
        h8 -= carry8 << 26;

        Self([h0, h1, h2, h3, h4, h5, h6, h7, h8, h9])
    }

    fn to_bytes(self) -> [u8; 32] {
        let mut h = self.0;
        // First normalize signed limbs into non-negative canonical range `[0, 2^w_i)`.
        for _ in 0..2 {
            let c0 = h[0] >> 26; h[1] += c0; h[0] -= c0 << 26;
            let c1 = h[1] >> 25; h[2] += c1; h[1] -= c1 << 25;
            let c2 = h[2] >> 26; h[3] += c2; h[2] -= c2 << 26;
            let c3 = h[3] >> 25; h[4] += c3; h[3] -= c3 << 25;
            let c4 = h[4] >> 26; h[5] += c4; h[4] -= c4 << 26;
            let c5 = h[5] >> 25; h[6] += c5; h[5] -= c5 << 25;
            let c6 = h[6] >> 26; h[7] += c6; h[6] -= c6 << 26;
            let c7 = h[7] >> 25; h[8] += c7; h[7] -= c7 << 25;
            let c8 = h[8] >> 26; h[9] += c8; h[8] -= c8 << 26;
            let c9 = h[9] >> 25; h[0] += c9 * 19; h[9] -= c9 << 25;
        }

        let mut q = (h[0] + 19) >> 26;
        q = (h[1] + q) >> 25;
        q = (h[2] + q) >> 26;
        q = (h[3] + q) >> 25;
        q = (h[4] + q) >> 26;
        q = (h[5] + q) >> 25;
        q = (h[6] + q) >> 26;
        q = (h[7] + q) >> 25;
        q = (h[8] + q) >> 26;
        q = (h[9] + q) >> 25;

        h[0] += 19 * q;
        let c0 = h[0] >> 26;
        h[1] += c0;
        h[0] -= c0 << 26;
        let c1 = h[1] >> 25;
        h[2] += c1;
        h[1] -= c1 << 25;
        let c2 = h[2] >> 26;
        h[3] += c2;
        h[2] -= c2 << 26;
        let c3 = h[3] >> 25;
        h[4] += c3;
        h[3] -= c3 << 25;
        let c4 = h[4] >> 26;
        h[5] += c4;
        h[4] -= c4 << 26;
        let c5 = h[5] >> 25;
        h[6] += c5;
        h[5] -= c5 << 25;
        let c6 = h[6] >> 26;
        h[7] += c6;
        h[6] -= c6 << 26;
        let c7 = h[7] >> 25;
        h[8] += c7;
        h[7] -= c7 << 25;
        let c8 = h[8] >> 26;
        h[9] += c8;
        h[8] -= c8 << 26;
        let c9 = h[9] >> 25;
        h[9] -= c9 << 25;

        let mut s = [0u8; 32];
        s[0] = h[0] as u8;
        s[1] = (h[0] >> 8) as u8;
        s[2] = (h[0] >> 16) as u8;
        s[3] = ((h[0] >> 24) | (h[1] << 2)) as u8;
        s[4] = (h[1] >> 6) as u8;
        s[5] = (h[1] >> 14) as u8;
        s[6] = ((h[1] >> 22) | (h[2] << 3)) as u8;
        s[7] = (h[2] >> 5) as u8;
        s[8] = (h[2] >> 13) as u8;
        s[9] = ((h[2] >> 21) | (h[3] << 5)) as u8;
        s[10] = (h[3] >> 3) as u8;
        s[11] = (h[3] >> 11) as u8;
        s[12] = ((h[3] >> 19) | (h[4] << 6)) as u8;
        s[13] = (h[4] >> 2) as u8;
        s[14] = (h[4] >> 10) as u8;
        s[15] = (h[4] >> 18) as u8;
        s[16] = h[5] as u8;
        s[17] = (h[5] >> 8) as u8;
        s[18] = (h[5] >> 16) as u8;
        s[19] = ((h[5] >> 24) | (h[6] << 1)) as u8;
        s[20] = (h[6] >> 7) as u8;
        s[21] = (h[6] >> 15) as u8;
        s[22] = ((h[6] >> 23) | (h[7] << 3)) as u8;
        s[23] = (h[7] >> 5) as u8;
        s[24] = (h[7] >> 13) as u8;
        s[25] = ((h[7] >> 21) | (h[8] << 4)) as u8;
        s[26] = (h[8] >> 4) as u8;
        s[27] = (h[8] >> 12) as u8;
        s[28] = ((h[8] >> 20) | (h[9] << 6)) as u8;
        s[29] = (h[9] >> 2) as u8;
        s[30] = (h[9] >> 10) as u8;
        s[31] = (h[9] >> 18) as u8;
        s
    }

    fn add(self, rhs: Self) -> Self {
        let mut o = [0i64; 10];
        for i in 0..10 {
            o[i] = self.0[i] + rhs.0[i];
        }
        Self(o)
    }

    fn sub(self, rhs: Self) -> Self {
        let mut o = [0i64; 10];
        for i in 0..10 {
            o[i] = self.0[i] - rhs.0[i];
        }
        Self(o)
    }

    fn neg(self) -> Self {
        Self::ZERO.sub(self)
    }

    fn mul(self, rhs: Self) -> Self {
        let f = self.0;
        let g = rhs.0;
        let g1_19 = 19 * g[1] as i128;
        let g2_19 = 19 * g[2] as i128;
        let g3_19 = 19 * g[3] as i128;
        let g4_19 = 19 * g[4] as i128;
        let g5_19 = 19 * g[5] as i128;
        let g6_19 = 19 * g[6] as i128;
        let g7_19 = 19 * g[7] as i128;
        let g8_19 = 19 * g[8] as i128;
        let g9_19 = 19 * g[9] as i128;

        let f0 = f[0] as i128;
        let f1 = f[1] as i128;
        let f2 = f[2] as i128;
        let f3 = f[3] as i128;
        let f4 = f[4] as i128;
        let f5 = f[5] as i128;
        let f6 = f[6] as i128;
        let f7 = f[7] as i128;
        let f8 = f[8] as i128;
        let f9 = f[9] as i128;

        let f1_2 = 2 * f1;
        let f3_2 = 2 * f3;
        let f5_2 = 2 * f5;
        let f7_2 = 2 * f7;
        let f9_2 = 2 * f9;

        let mut h0 = f0 * g[0] as i128
            + f1_2 * g9_19
            + f2 * g8_19
            + f3_2 * g7_19
            + f4 * g6_19
            + f5_2 * g5_19
            + f6 * g4_19
            + f7_2 * g3_19
            + f8 * g2_19
            + f9_2 * g1_19;
        let mut h1 = f0 * g[1] as i128
            + f1 * g[0] as i128
            + f2 * g9_19
            + f3 * g8_19
            + f4 * g7_19
            + f5 * g6_19
            + f6 * g5_19
            + f7 * g4_19
            + f8 * g3_19
            + f9 * g2_19;
        let mut h2 = f0 * g[2] as i128
            + f1_2 * g[1] as i128
            + f2 * g[0] as i128
            + f3_2 * g9_19
            + f4 * g8_19
            + f5_2 * g7_19
            + f6 * g6_19
            + f7_2 * g5_19
            + f8 * g4_19
            + f9_2 * g3_19;
        let mut h3 = f0 * g[3] as i128
            + f1 * g[2] as i128
            + f2 * g[1] as i128
            + f3 * g[0] as i128
            + f4 * g9_19
            + f5 * g8_19
            + f6 * g7_19
            + f7 * g6_19
            + f8 * g5_19
            + f9 * g4_19;
        let mut h4 = f0 * g[4] as i128
            + f1_2 * g[3] as i128
            + f2 * g[2] as i128
            + f3_2 * g[1] as i128
            + f4 * g[0] as i128
            + f5_2 * g9_19
            + f6 * g8_19
            + f7_2 * g7_19
            + f8 * g6_19
            + f9_2 * g5_19;
        let mut h5 = f0 * g[5] as i128
            + f1 * g[4] as i128
            + f2 * g[3] as i128
            + f3 * g[2] as i128
            + f4 * g[1] as i128
            + f5 * g[0] as i128
            + f6 * g9_19
            + f7 * g8_19
            + f8 * g7_19
            + f9 * g6_19;
        let mut h6 = f0 * g[6] as i128
            + f1_2 * g[5] as i128
            + f2 * g[4] as i128
            + f3_2 * g[3] as i128
            + f4 * g[2] as i128
            + f5_2 * g[1] as i128
            + f6 * g[0] as i128
            + f7_2 * g9_19
            + f8 * g8_19
            + f9_2 * g7_19;
        let mut h7 = f0 * g[7] as i128
            + f1 * g[6] as i128
            + f2 * g[5] as i128
            + f3 * g[4] as i128
            + f4 * g[3] as i128
            + f5 * g[2] as i128
            + f6 * g[1] as i128
            + f7 * g[0] as i128
            + f8 * g9_19
            + f9 * g8_19;
        let mut h8 = f0 * g[8] as i128
            + f1_2 * g[7] as i128
            + f2 * g[6] as i128
            + f3_2 * g[5] as i128
            + f4 * g[4] as i128
            + f5_2 * g[3] as i128
            + f6 * g[2] as i128
            + f7_2 * g[1] as i128
            + f8 * g[0] as i128
            + f9_2 * g9_19;
        let mut h9 = f0 * g[9] as i128
            + f1 * g[8] as i128
            + f2 * g[7] as i128
            + f3 * g[6] as i128
            + f4 * g[5] as i128
            + f5 * g[4] as i128
            + f6 * g[3] as i128
            + f7 * g[2] as i128
            + f8 * g[1] as i128
            + f9 * g[0] as i128;

        let mut c: i128;
        c = (h0 + (1 << 25)) >> 26;
        h1 += c;
        h0 -= c << 26;
        c = (h4 + (1 << 25)) >> 26;
        h5 += c;
        h4 -= c << 26;
        c = (h1 + (1 << 24)) >> 25;
        h2 += c;
        h1 -= c << 25;
        c = (h5 + (1 << 24)) >> 25;
        h6 += c;
        h5 -= c << 25;
        c = (h2 + (1 << 25)) >> 26;
        h3 += c;
        h2 -= c << 26;
        c = (h6 + (1 << 25)) >> 26;
        h7 += c;
        h6 -= c << 26;
        c = (h3 + (1 << 24)) >> 25;
        h4 += c;
        h3 -= c << 25;
        c = (h7 + (1 << 24)) >> 25;
        h8 += c;
        h7 -= c << 25;
        c = (h4 + (1 << 25)) >> 26;
        h5 += c;
        h4 -= c << 26;
        c = (h8 + (1 << 25)) >> 26;
        h9 += c;
        h8 -= c << 26;
        c = (h9 + (1 << 24)) >> 25;
        h0 += c * 19;
        h9 -= c << 25;
        c = (h0 + (1 << 25)) >> 26;
        h1 += c;
        h0 -= c << 26;

        Self([
            h0 as i64, h1 as i64, h2 as i64, h3 as i64, h4 as i64, h5 as i64, h6 as i64, h7 as i64,
            h8 as i64, h9 as i64,
        ])
    }

    fn sq(self) -> Self {
        self.mul(self)
    }

    /// `z^(p - 2) mod p` (`p = 2^255 - 19`).
    fn invert(self) -> Self {
        let mut t0 = self.sq();
        let mut t1 = t0.sq().sq();
        t1 = self.mul(t1);
        t0 = t0.mul(t1);
        let mut t2 = t0.sq();
        t1 = t1.mul(t2);
        t2 = t1.sq();
        for _ in 1..5 {
            t2 = t2.sq();
        }
        t1 = t2.mul(t1);
        t2 = t1.sq();
        for _ in 1..10 {
            t2 = t2.sq();
        }
        t2 = t2.mul(t1);
        let mut t3 = t2.sq();
        for _ in 1..20 {
            t3 = t3.sq();
        }
        t2 = t3.mul(t2);
        t2 = t2.sq();
        for _ in 1..10 {
            t2 = t2.sq();
        }
        t1 = t2.mul(t1);
        t2 = t1.sq();
        for _ in 1..50 {
            t2 = t2.sq();
        }
        t2 = t2.mul(t1);
        t3 = t2.sq();
        for _ in 1..100 {
            t3 = t3.sq();
        }
        t2 = t3.mul(t2);
        t2 = t2.sq();
        for _ in 1..50 {
            t2 = t2.sq();
        }
        t1 = t2.mul(t1);
        t1 = t1.sq();
        for _ in 1..5 {
            t1 = t1.sq();
        }
        t1.mul(t0)
    }

    /// `z^((p - 5) / 8)` for Ed25519 point decompression (`p = 5 mod 8`).
    fn pow22523(self) -> Self {
        let mut t0 = self.sq();
        let mut t1 = t0.sq().sq();
        t1 = self.mul(t1);
        t0 = t0.mul(t1);
        t0 = t0.sq();
        t0 = t1.mul(t0);
        t1 = t0.sq();
        for _ in 1..5 {
            t1 = t1.sq();
        }
        t0 = t1.mul(t0);
        t1 = t0.sq();
        for _ in 1..10 {
            t1 = t1.sq();
        }
        t1 = t1.mul(t0);
        let mut t2 = t1.sq();
        for _ in 1..20 {
            t2 = t2.sq();
        }
        t1 = t2.mul(t1);
        t1 = t1.sq();
        for _ in 1..10 {
            t1 = t1.sq();
        }
        t0 = t1.mul(t0);
        t1 = t0.sq();
        for _ in 1..50 {
            t1 = t1.sq();
        }
        t1 = t1.mul(t0);
        t2 = t1.sq();
        for _ in 1..100 {
            t2 = t2.sq();
        }
        t1 = t2.mul(t1);
        t1 = t1.sq();
        for _ in 1..50 {
            t1 = t1.sq();
        }
        t0 = t1.mul(t0);
        t0 = t0.sq();
        t0 = t0.sq();
        self.mul(t0)
    }

    fn cswap(a: &mut Self, b: &mut Self, swap: i64) {
        let mask = -swap;
        for i in 0..10 {
            let t = mask & (a.0[i] ^ b.0[i]);
            a.0[i] ^= t;
            b.0[i] ^= t;
        }
    }
}

/// RFC 7748 X25519 scalar multiplication (`u_bytes` point, `scalar` private key).
pub fn x25519_scalarmult(scalar: &[u8; 32], u_bytes: &[u8; 32]) -> [u8; 32] {
    let mut e = *scalar;
    e[0] &= 248;
    e[31] &= 127;
    e[31] |= 64;

    let mut u_masked = *u_bytes;
    u_masked[31] &= 127;
    let x1 = Fe25519::from_bytes(&u_masked);
    let mut x2 = Fe25519::ONE;
    let mut z2 = Fe25519::ZERO;
    let mut x3 = x1;
    let mut z3 = Fe25519::ONE;
    let a24 = Fe25519([121_665, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut swap = 0i64;

    for pos in (0..255).rev() {
        let b = ((e[pos / 8] >> (pos & 7)) & 1) as i64;
        swap ^= b;
        Fe25519::cswap(&mut x2, &mut x3, swap);
        Fe25519::cswap(&mut z2, &mut z3, swap);
        swap = b;

        let a = x2.add(z2);
        let aa = a.sq();
        let bb = x2.sub(z2).sq();
        let e_fe = aa.sub(bb);
        let c = x3.add(z3);
        let d = x3.sub(z3);
        let da = d.mul(a);
        let cb = c.mul(x2.sub(z2));
        x3 = da.add(cb).sq();
        z3 = x1.mul(da.sub(cb).sq());
        x2 = aa.mul(bb);
        z2 = e_fe.mul(aa.add(a24.mul(e_fe)));
    }
    Fe25519::cswap(&mut x2, &mut x3, swap);
    Fe25519::cswap(&mut z2, &mut z3, swap);
    x2.mul(z2.invert()).to_bytes()
}

pub fn x25519_public_from_private(priv_key: &[u8; 32]) -> [u8; 32] {
    let mut base = [0u8; 32];
    base[0] = 9;
    x25519_scalarmult(priv_key, &base)
}

// ============================================================================
// RFC 8032 Ed25519 Sign & Verify
// ============================================================================

#[derive(Clone, Copy)]
struct EdPoint {
    x: Fe25519,
    y: Fe25519,
    z: Fe25519,
    t: Fe25519,
}

fn ed25519_d() -> Fe25519 {
    // d = -121665 / 121666 mod (2^255 - 19)
    const D_BYTES: [u8; 32] = [
        0xa3, 0x78, 0x59, 0x13, 0xca, 0x4d, 0xeb, 0x75, 0xab, 0xd8, 0x41, 0x41, 0x4d, 0x0a, 0x70,
        0x00, 0x98, 0xe8, 0x79, 0x77, 0x79, 0x40, 0xc7, 0x8c, 0x73, 0xfe, 0x6f, 0x2b, 0xee, 0x6c,
        0x03, 0x52,
    ];
    Fe25519::from_bytes(&D_BYTES)
}

fn ed25519_sqrtm1() -> Fe25519 {
    // 2^((p - 1) / 4) mod p
    const SQRTM1_BYTES: [u8; 32] = [
        0xb0, 0xa0, 0x0e, 0x4a, 0x27, 0x1b, 0xee, 0xc4, 0x78, 0xe4, 0x2f, 0xad, 0x06, 0x18, 0x43,
        0x2f, 0xa7, 0xd7, 0xfb, 0x3d, 0x99, 0x00, 0x4d, 0x2b, 0x0b, 0xdf, 0xc1, 0x4f, 0x80, 0x24,
        0x83, 0x2b,
    ];
    Fe25519::from_bytes(&SQRTM1_BYTES)
}

impl EdPoint {
    const IDENTITY: Self = Self {
        x: Fe25519::ZERO,
        y: Fe25519::ONE,
        z: Fe25519::ONE,
        t: Fe25519::ZERO,
    };

    fn basepoint() -> Self {
        // y = 4/5 mod p, x positive
        let mut y_bytes = [0u8; 32];
        // 4 * inv(5) mod p = 0x5866666666666666666666666666666666666666666666666666666666666666 (LE: 0x66..0x58)
        y_bytes[0] = 0x58;
        for b in &mut y_bytes[1..32] {
            *b = 0x66;
        }
        Self::decompress(&y_bytes).expect("Ed25519 basepoint")
    }

    fn add(self, q: Self) -> Self {
        let d2 = ed25519_d().add(ed25519_d());
        let a = self.y.sub(self.x).mul(q.y.sub(q.x));
        let b = self.y.add(self.x).mul(q.y.add(q.x));
        let c = self.t.mul(d2).mul(q.t);
        let dd = self.z.add(self.z).mul(q.z);
        let e = b.sub(a);
        let f = dd.sub(c);
        let g = dd.add(c);
        let h = b.add(a);
        Self {
            x: e.mul(f),
            y: g.mul(h),
            z: f.mul(g),
            t: e.mul(h),
        }
    }

    fn double(self) -> Self {
        self.add(self)
    }

    fn scalar_mul(self, scalar_bits: &BigUint) -> Self {
        let mut acc = Self::IDENTITY;
        let mut cur = self;
        let n = scalar_bits.bit_len();
        for i in 0..n {
            if scalar_bits.bit(i) {
                acc = acc.add(cur);
            }
            if i + 1 < n {
                cur = cur.double();
            }
        }
        acc
    }

    fn compress(self) -> [u8; 32] {
        let zi = self.z.invert();
        let x = self.x.mul(zi).to_bytes();
        let mut y = self.y.mul(zi).to_bytes();
        y[31] |= (x[0] & 1) << 7;
        y
    }

    fn decompress(bytes: &[u8; 32]) -> Option<Self> {
        let sign = (bytes[31] >> 7) & 1;
        let mut y_clean = *bytes;
        y_clean[31] &= 0x7F;
        // Reject non-canonical y >= p (`2^255 - 19`)
        let p_bytes: [u8; 32] = [
            0xed, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xff, 0x7f,
        ];
        if BigUint::from_le_bytes(&y_clean).cmp(&BigUint::from_le_bytes(&p_bytes))
            != Ordering::Less
        {
            return None;
        }
        let y = Fe25519::from_bytes(&y_clean);
        let y2 = y.sq();
        let u = y2.sub(Fe25519::ONE);
        let v = y2.mul(ed25519_d()).add(Fe25519::ONE);
        let v3 = v.sq().mul(v);
        let v7 = v3.sq().mul(v);
        let mut x = u.mul(v3).mul(u.mul(v7).pow22523());

        let vxx = v.mul(x.sq());
        if vxx.sub(u).to_bytes() != [0u8; 32] {
            if vxx.add(u).to_bytes() == [0u8; 32] {
                x = x.mul(ed25519_sqrtm1());
            } else {
                return None;
            }
        }
        let xb = x.to_bytes();
        if xb == [0u8; 32] && sign == 1 {
            return None;
        }
        if (xb[0] & 1) != sign {
            x = x.neg();
        }
        Some(Self {
            x,
            y,
            z: Fe25519::ONE,
            t: x.mul(y),
        })
    }
}

fn ed25519_order_l() -> BigUint {
    const L_LE: [u8; 32] = [
        0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde,
        0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x10,
    ];
    BigUint::from_le_bytes(&L_LE)
}

pub fn ed25519_public_from_seed(seed: &[u8; 32]) -> [u8; 32] {
    let h = sha512_oneshot(seed);
    let mut a = [0u8; 32];
    a.copy_from_slice(&h[..32]);
    a[0] &= 248;
    a[31] &= 127;
    a[31] |= 64;
    let s_big = BigUint::from_le_bytes(&a);
    EdPoint::basepoint().scalar_mul(&s_big).compress()
}

pub fn ed25519_sign(seed: &[u8; 32], msg: &[u8]) -> [u8; 64] {
    let h = sha512_oneshot(seed);
    let mut a = [0u8; 32];
    a.copy_from_slice(&h[..32]);
    a[0] &= 248;
    a[31] &= 127;
    a[31] |= 64;
    let s_big = BigUint::from_le_bytes(&a);
    let pub_key = EdPoint::basepoint().scalar_mul(&s_big).compress();

    let l = ed25519_order_l();
    let mut r_hash = Sha512State::new_512();
    r_hash.update(&h[32..64]);
    r_hash.update(msg);
    let r = BigUint::from_le_bytes(&r_hash.finalize_64()).rem_mod(&l);
    let big_r = EdPoint::basepoint().scalar_mul(&r).compress();

    let mut k_hash = Sha512State::new_512();
    k_hash.update(&big_r);
    k_hash.update(&pub_key);
    k_hash.update(msg);
    let k = BigUint::from_le_bytes(&k_hash.finalize_64()).rem_mod(&l);

    let s_out = r.mod_add(&k.mod_mul(&s_big.rem_mod(&l), &l), &l);
    let s_bytes = s_out.to_le_bytes_padded(32);

    let mut sig = [0u8; 64];
    sig[..32].copy_from_slice(&big_r);
    sig[32..64].copy_from_slice(&s_bytes);
    sig
}

pub fn ed25519_verify(pub_key: &[u8; 32], msg: &[u8], sig: &[u8]) -> bool {
    if sig.len() != 64 {
        return false;
    }
    let mut r_bytes = [0u8; 32];
    r_bytes.copy_from_slice(&sig[..32]);
    let s_big = BigUint::from_le_bytes(&sig[32..64]);
    let l = ed25519_order_l();
    if s_big.cmp(&l) != Ordering::Less {
        return false;
    }
    let Some(a_pt) = EdPoint::decompress(pub_key) else {
        return false;
    };
    let Some(r_pt) = EdPoint::decompress(&r_bytes) else {
        return false;
    };

    let mut k_hash = Sha512State::new_512();
    k_hash.update(&r_bytes);
    k_hash.update(pub_key);
    k_hash.update(msg);
    let k = BigUint::from_le_bytes(&k_hash.finalize_64()).rem_mod(&l);

    let lhs = EdPoint::basepoint().scalar_mul(&s_big).compress();
    let rhs = r_pt.add(a_pt.scalar_mul(&k)).compress();
    ct_eq(&lhs, &rhs)
}

// ============================================================================
// NIST P-256 (`secp256r1`, FIPS 186-4) ECDH & ECDSA
// ============================================================================

fn p256_p() -> BigUint {
    const P_BE: [u8; 32] = [
        0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff,
    ];
    BigUint::from_be_bytes(&P_BE)
}

fn p256_n() -> BigUint {
    const N_BE: [u8; 32] = [
        0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63,
        0x25, 0x51,
    ];
    BigUint::from_be_bytes(&N_BE)
}

fn p256_b() -> BigUint {
    const B_BE: [u8; 32] = [
        0x5a, 0xc6, 0x35, 0xd8, 0xaa, 0x3a, 0x93, 0xe7, 0xb3, 0xeb, 0xbd, 0x55, 0x76, 0x98, 0x86,
        0xbc, 0x65, 0x1d, 0x06, 0xb0, 0xcc, 0x53, 0xb0, 0xf6, 0x3b, 0xce, 0x3c, 0x3e, 0x27, 0xd2,
        0x60, 0x4b,
    ];
    BigUint::from_be_bytes(&B_BE)
}

#[derive(Clone)]
struct P256Jac {
    x: BigUint,
    y: BigUint,
    z: BigUint, // z == 0 represents point at infinity
}

impl P256Jac {
    fn infinity() -> Self {
        Self {
            x: BigUint::one(),
            y: BigUint::one(),
            z: BigUint::zero(),
        }
    }

    fn basepoint() -> Self {
        const GX: [u8; 32] = [
            0x6b, 0x17, 0xd1, 0xf2, 0xe1, 0x2c, 0x42, 0x47, 0xf8, 0xbc, 0xe6, 0xe5, 0x63, 0xa4,
            0x40, 0xf2, 0x77, 0x03, 0x7d, 0x81, 0x2d, 0xeb, 0x33, 0xa0, 0xf4, 0xa1, 0x39, 0x45,
            0xd8, 0x98, 0xc2, 0x96,
        ];
        const GY: [u8; 32] = [
            0x4f, 0xe3, 0x42, 0xe2, 0xfe, 0x1a, 0x7f, 0x9b, 0x8e, 0xe7, 0xeb, 0x4a, 0x7c, 0x0f,
            0x9e, 0x16, 0x2b, 0xce, 0x33, 0x57, 0x6b, 0x31, 0x5e, 0xce, 0xcb, 0xb6, 0x40, 0x68,
            0x37, 0xbf, 0x51, 0xf5,
        ];
        Self {
            x: BigUint::from_be_bytes(&GX),
            y: BigUint::from_be_bytes(&GY),
            z: BigUint::one(),
        }
    }

    fn from_affine_checked(x: &BigUint, y: &BigUint, p: &BigUint) -> Option<Self> {
        if x.cmp(p) != Ordering::Less || y.cmp(p) != Ordering::Less {
            return None;
        }
        // Check y^2 == x^3 - 3x + b (mod p)
        let y2 = y.mod_mul(y, p);
        let x2 = x.mod_mul(x, p);
        let x3 = x2.mod_mul(x, p);
        let three_x = x.mod_add(x, p).mod_add(x, p);
        let rhs = x3.mod_sub(&three_x, p).mod_add(&p256_b(), p);
        if y2 != rhs {
            return None;
        }
        Some(Self {
            x: x.clone(),
            y: y.clone(),
            z: BigUint::one(),
        })
    }

    fn double(&self, p: &BigUint) -> Self {
        if self.z.is_zero() || self.y.is_zero() {
            return Self::infinity();
        }
        // `a = -3`: `M = 3 * (X - Z^2) * (X + Z^2)`
        let z2 = self.z.mod_mul(&self.z, p);
        let xm = self.x.mod_sub(&z2, p);
        let xp = self.x.mod_add(&z2, p);
        let t = xm.mod_mul(&xp, p);
        let m = t.mod_add(&t, p).mod_add(&t, p);

        let y2 = self.y.mod_mul(&self.y, p);
        let xy2 = self.x.mod_mul(&y2, p);
        let s = xy2.mod_add(&xy2, p);
        let s = s.mod_add(&s, p); // 4 * X * Y^2

        let x3 = m.mod_mul(&m, p).mod_sub(&s.mod_add(&s, p), p);
        let y4 = y2.mod_mul(&y2, p);
        let two_y4 = y4.mod_add(&y4, p);
        let four_y4 = two_y4.mod_add(&two_y4, p);
        let eight_y4 = four_y4.mod_add(&four_y4, p);
        let y3 = m.mod_mul(&s.mod_sub(&x3, p), p).mod_sub(&eight_y4, p);
        let yz = self.y.mod_mul(&self.z, p);
        let z3 = yz.mod_add(&yz, p);
        Self {
            x: x3,
            y: y3,
            z: z3,
        }
    }

    fn add(&self, other: &Self, p: &BigUint) -> Self {
        if self.z.is_zero() {
            return other.clone();
        }
        if other.z.is_zero() {
            return self.clone();
        }
        let z1z1 = self.z.mod_mul(&self.z, p);
        let z2z2 = other.z.mod_mul(&other.z, p);
        let u1 = self.x.mod_mul(&z2z2, p);
        let u2 = other.x.mod_mul(&z1z1, p);
        let s1 = self.y.mod_mul(&other.z, p).mod_mul(&z2z2, p);
        let s2 = other.y.mod_mul(&self.z, p).mod_mul(&z1z1, p);
        if u1 == u2 {
            if s1 == s2 {
                return self.double(p);
            } else {
                return Self::infinity();
            }
        }
        let h = u2.mod_sub(&u1, p);
        let r = s2.mod_sub(&s1, p);
        let hh = h.mod_mul(&h, p);
        let hhh = h.mod_mul(&hh, p);
        let v = u1.mod_mul(&hh, p);
        let x3 = r
            .mod_mul(&r, p)
            .mod_sub(&hhh, p)
            .mod_sub(&v.mod_add(&v, p), p);
        let y3 = r
            .mod_mul(&v.mod_sub(&x3, p), p)
            .mod_sub(&s1.mod_mul(&hhh, p), p);
        let z3 = h.mod_mul(&self.z, p).mod_mul(&other.z, p);
        Self {
            x: x3,
            y: y3,
            z: z3,
        }
    }

    fn scalar_mul(&self, k: &BigUint, p: &BigUint) -> Self {
        let mut acc = Self::infinity();
        let mut cur = self.clone();
        let bits = k.bit_len();
        for i in 0..bits {
            if k.bit(i) {
                acc = acc.add(&cur, p);
            }
            if i + 1 < bits {
                cur = cur.double(p);
            }
        }
        acc
    }

    fn to_affine(&self, p: &BigUint) -> Option<(BigUint, BigUint)> {
        if self.z.is_zero() {
            return None;
        }
        let zi = self.z.mod_inv_prime(p)?;
        let zi2 = zi.mod_mul(&zi, p);
        let zi3 = zi2.mod_mul(&zi, p);
        Some((self.x.mod_mul(&zi2, p), self.y.mod_mul(&zi3, p)))
    }
}

pub fn p256_public_from_private(priv_be: &[u8; 32]) -> Option<[u8; 65]> {
    let p = p256_p();
    let n = p256_n();
    let d = BigUint::from_be_bytes(priv_be);
    if d.is_zero() || d.cmp(&n) != Ordering::Less {
        return None;
    }
    let (x, y) = P256Jac::basepoint().scalar_mul(&d, &p).to_affine(&p)?;
    let mut out = [0u8; 65];
    out[0] = 0x04;
    out[1..33].copy_from_slice(&x.to_be_bytes_padded(32));
    out[33..65].copy_from_slice(&y.to_be_bytes_padded(32));
    Some(out)
}

pub fn p256_ecdh(priv_be: &[u8; 32], peer_sec1: &[u8]) -> Option<[u8; 32]> {
    if peer_sec1.len() != 65 || peer_sec1[0] != 0x04 {
        return None;
    }
    let p = p256_p();
    let n = p256_n();
    let d = BigUint::from_be_bytes(priv_be);
    if d.is_zero() || d.cmp(&n) != Ordering::Less {
        return None;
    }
    let px = BigUint::from_be_bytes(&peer_sec1[1..33]);
    let py = BigUint::from_be_bytes(&peer_sec1[33..65]);
    let peer = P256Jac::from_affine_checked(&px, &py, &p)?;
    let (sx, _sy) = peer.scalar_mul(&d, &p).to_affine(&p)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&sx.to_be_bytes_padded(32));
    Some(out)
}

fn parse_ecdsa_rs(sig: &[u8]) -> Option<(BigUint, BigUint)> {
    if sig.len() == 64 && sig[0] != 0x30 {
        return Some((
            BigUint::from_be_bytes(&sig[..32]),
            BigUint::from_be_bytes(&sig[32..64]),
        ));
    }
    let (tag, body, _, rest) = der_read_tlv(sig)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (t1, r_bytes, _, after_r) = der_read_tlv(body)?;
    let (t2, s_bytes, _, after_s) = der_read_tlv(after_r)?;
    if t1 != 0x02 || t2 != 0x02 || !after_s.is_empty() || r_bytes.is_empty() || s_bytes.is_empty() {
        return None;
    }
    if (r_bytes[0] & 0x80) != 0 || (s_bytes[0] & 0x80) != 0 {
        return None;
    }
    Some((
        BigUint::from_be_bytes(r_bytes),
        BigUint::from_be_bytes(s_bytes),
    ))
}

fn encode_der_integer_positive(val: &BigUint) -> Vec<u8> {
    let raw = val.to_be_bytes_padded(((val.bit_len() + 7) / 8).max(1));
    let mut body = Vec::with_capacity(raw.len() + 1);
    if (raw[0] & 0x80) != 0 {
        body.push(0x00);
    }
    body.extend_from_slice(&raw);
    let mut out = Vec::with_capacity(2 + body.len());
    out.push(0x02);
    out.push(body.len() as u8);
    out.extend_from_slice(&body);
    out
}

pub fn p256_ecdsa_sign_der(priv_be: &[u8; 32], digest: &[u8]) -> Option<Vec<u8>> {
    let p = p256_p();
    let n = p256_n();
    let d = BigUint::from_be_bytes(priv_be);
    if d.is_zero() || d.cmp(&n) != Ordering::Less {
        return None;
    }
    let z_slice = if digest.len() > 32 {
        &digest[..32]
    } else {
        digest
    };
    let z = BigUint::from_be_bytes(z_slice).rem_mod(&n);

    // Deterministic RFC 6979-style HMAC-DRBG nonce stream over `(priv_be || z)`
    let mut v = [0x01u8; 32];
    let mut k_mac = [0x00u8; 32];
    let z_be = z.to_be_bytes_padded(32);
    let mut seed0 = Vec::with_capacity(97);
    seed0.extend_from_slice(&v);
    seed0.push(0x00);
    seed0.extend_from_slice(priv_be);
    seed0.extend_from_slice(&z_be);
    let next_k = hmac_oneshot(DigestAlg::Sha256, &k_mac, &seed0);
    k_mac.copy_from_slice(&next_k);
    let next_v = hmac_oneshot(DigestAlg::Sha256, &k_mac, &v);
    v.copy_from_slice(&next_v);
    seed0[..32].copy_from_slice(&v);
    seed0[32] = 0x01;
    let next_k = hmac_oneshot(DigestAlg::Sha256, &k_mac, &seed0);
    k_mac.copy_from_slice(&next_k);
    let next_v = hmac_oneshot(DigestAlg::Sha256, &k_mac, &v);
    v.copy_from_slice(&next_v);

    for _ in 0..32 {
        let cand_v = hmac_oneshot(DigestAlg::Sha256, &k_mac, &v);
        v.copy_from_slice(&cand_v);
        let k = BigUint::from_be_bytes(&v);
        if k.is_zero() || k.cmp(&n) != Ordering::Less {
            let mut upd = Vec::with_capacity(33);
            upd.extend_from_slice(&v);
            upd.push(0x00);
            let next_k = hmac_oneshot(DigestAlg::Sha256, &k_mac, &upd);
            k_mac.copy_from_slice(&next_k);
            let next_v = hmac_oneshot(DigestAlg::Sha256, &k_mac, &v);
            v.copy_from_slice(&next_v);
            continue;
        }
        let Some((rx, _ry)) = P256Jac::basepoint().scalar_mul(&k, &p).to_affine(&p) else {
            continue;
        };
        let r = rx.rem_mod(&n);
        if r.is_zero() {
            continue;
        }
        let k_inv = k.mod_inv_prime(&n)?;
        let s = k_inv.mod_mul(&z.mod_add(&r.mod_mul(&d, &n), &n), &n);
        if s.is_zero() {
            continue;
        }
        let r_der = encode_der_integer_positive(&r);
        let s_der = encode_der_integer_positive(&s);
        let seq_len = r_der.len() + s_der.len();
        let mut out = Vec::with_capacity(2 + seq_len);
        out.push(0x30);
        out.push(seq_len as u8);
        out.extend_from_slice(&r_der);
        out.extend_from_slice(&s_der);
        return Some(out);
    }
    None
}

pub fn p256_ecdsa_verify(pub_sec1: &[u8], digest: &[u8], sig: &[u8]) -> bool {
    if pub_sec1.len() != 65 || pub_sec1[0] != 0x04 {
        return false;
    }
    let p = p256_p();
    let n = p256_n();
    let qx = BigUint::from_be_bytes(&pub_sec1[1..33]);
    let qy = BigUint::from_be_bytes(&pub_sec1[33..65]);
    let Some(q_pt) = P256Jac::from_affine_checked(&qx, &qy, &p) else {
        return false;
    };
    let Some((r, s)) = parse_ecdsa_rs(sig) else {
        return false;
    };
    if r.is_zero() || s.is_zero() || r.cmp(&n) != Ordering::Less || s.cmp(&n) != Ordering::Less {
        return false;
    }
    let z_slice = if digest.len() > 32 {
        &digest[..32]
    } else {
        digest
    };
    let z = BigUint::from_be_bytes(z_slice).rem_mod(&n);
    let Some(w) = s.mod_inv_prime(&n) else {
        return false;
    };
    let u1 = z.mod_mul(&w, &n);
    let u2 = r.mod_mul(&w, &n);
    let pt = P256Jac::basepoint()
        .scalar_mul(&u1, &p)
        .add(&q_pt.scalar_mul(&u2, &p), &p);
    let Some((vx, _vy)) = pt.to_affine(&p) else {
        return false;
    };
    vx.rem_mod(&n) == r
}

// ============================================================================
// RSA PKCS#1 v1.5 & RSA-PSS Verification (RFC 8017)
// ============================================================================

fn pkcs1_digest_info_prefix(alg: DigestAlg) -> &'static [u8] {
    match alg {
        DigestAlg::Sha1 => &[
            0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04,
            0x14,
        ],
        DigestAlg::Sha256 => &[
            0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x01, 0x05, 0x00, 0x04, 0x20,
        ],
        DigestAlg::Sha384 => &[
            0x30, 0x41, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x02, 0x05, 0x00, 0x04, 0x30,
        ],
        DigestAlg::Sha512 => &[
            0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x03, 0x05, 0x00, 0x04, 0x40,
        ],
    }
}

pub fn rsa_verify_pkcs1_v15(
    n: &BigUint,
    e: &BigUint,
    alg: DigestAlg,
    digest: &[u8],
    sig: &[u8],
) -> bool {
    let k = (n.bit_len() + 7) / 8;
    if k < 64 || k > 1024 || sig.len() != k || digest.len() != alg.output_len() {
        return false;
    }
    let s = BigUint::from_be_bytes(sig);
    if s.cmp(n) != Ordering::Less {
        return false;
    }
    let em = s.mod_pow(e, n).to_be_bytes_padded(k);
    let prefix = pkcs1_digest_info_prefix(alg);
    let t_len = prefix.len() + digest.len();
    if k < t_len + 11 {
        return false;
    }
    let ps_len = k - t_len - 3;
    let mut expected = Vec::with_capacity(k);
    expected.push(0x00);
    expected.push(0x01);
    expected.resize(2 + ps_len, 0xFF);
    expected.push(0x00);
    expected.extend_from_slice(prefix);
    expected.extend_from_slice(digest);
    ct_eq(&em, &expected)
}

fn mgf1(alg: DigestAlg, seed: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut counter = 0u32;
    while out.len() < len {
        let mut inp = Vec::with_capacity(seed.len() + 4);
        inp.extend_from_slice(seed);
        inp.extend_from_slice(&counter.to_be_bytes());
        let h = digest_oneshot(alg, &inp);
        let take = (len - out.len()).min(h.len());
        out.extend_from_slice(&h[..take]);
        counter = counter.wrapping_add(1);
    }
    out
}

pub fn rsa_verify_pss(
    n: &BigUint,
    e: &BigUint,
    alg: DigestAlg,
    digest: &[u8],
    sig: &[u8],
) -> bool {
    let mod_bits = n.bit_len();
    let k = (mod_bits + 7) / 8;
    let h_len = alg.output_len();
    if mod_bits < 512 || k > 1024 || sig.len() != k || digest.len() != h_len {
        return false;
    }
    let s = BigUint::from_be_bytes(sig);
    if s.cmp(n) != Ordering::Less {
        return false;
    }
    let em_full = s.mod_pow(e, n).to_be_bytes_padded(k);
    let em_bits = mod_bits - 1;
    let em_len = (em_bits + 7) / 8;
    if em_len < h_len + 2 || em_len > k {
        return false;
    }
    if em_len < k && em_full[0] != 0 {
        return false;
    }
    let em = &em_full[k - em_len..];
    if em[em_len - 1] != 0xbc {
        return false;
    }
    let top_zero_bits = 8 * em_len - em_bits;
    if top_zero_bits > 0 && (em[0] >> (8 - top_zero_bits)) != 0 {
        return false;
    }
    let db_len = em_len - h_len - 1;
    let masked_db = &em[..db_len];
    let h = &em[db_len..db_len + h_len];
    let db_mask = mgf1(alg, h, db_len);
    let mut db = vec![0u8; db_len];
    for i in 0..db_len {
        db[i] = masked_db[i] ^ db_mask[i];
    }
    if top_zero_bits > 0 {
        db[0] &= 0xFF >> top_zero_bits;
    }
    let Some(one_pos) = db.iter().position(|&b| b != 0) else {
        return false;
    };
    if db[one_pos] != 0x01 {
        return false;
    }
    let salt = &db[one_pos + 1..];
    let mut m_prime = Vec::with_capacity(8 + h_len + salt.len());
    m_prime.extend_from_slice(&[0u8; 8]);
    m_prime.extend_from_slice(digest);
    m_prime.extend_from_slice(salt);
    let h_prime = digest_oneshot(alg, &m_prime);
    ct_eq(h, &h_prime)
}

// ============================================================================
// Base64 / PEM & ASN.1 DER X.509v3 Parser + Chain Verifier
// ============================================================================

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub fn base64_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
    let mut quad = [0u8; 4];
    let mut qlen = 0usize;
    let mut pad = 0usize;
    for &b in input {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            quad[qlen] = 0;
            qlen += 1;
            pad += 1;
        } else if pad > 0 {
            return None;
        } else {
            quad[qlen] = b64_val(b)?;
            qlen += 1;
        }
        if qlen == 4 {
            let v = ((quad[0] as u32) << 18)
                | ((quad[1] as u32) << 12)
                | ((quad[2] as u32) << 6)
                | (quad[3] as u32);
            out.push(((v >> 16) & 0xFF) as u8);
            if pad < 2 {
                out.push(((v >> 8) & 0xFF) as u8);
            }
            if pad == 0 {
                out.push((v & 0xFF) as u8);
            }
            qlen = 0;
            pad = 0;
        }
    }
    if qlen != 0 {
        return None;
    }
    Some(out)
}

pub fn pem_decode_blocks(pem: &[u8]) -> Vec<(String, Vec<u8>)> {
    let text = core::str::from_utf8(pem).unwrap_or("");
    let mut blocks = Vec::new();
    let mut current_label: Option<String> = None;
    let mut b64_buf = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("-----BEGIN ") {
            if let Some(label) = rest.strip_suffix("-----") {
                current_label = Some(label.to_string());
                b64_buf.clear();
            }
        } else if let Some(rest) = trimmed.strip_prefix("-----END ") {
            if let (Some(end_lbl), Some(start_lbl)) =
                (rest.strip_suffix("-----"), current_label.take())
            {
                if end_lbl == start_lbl {
                    if let Some(der) = base64_decode(&b64_buf) {
                        blocks.push((start_lbl, der));
                    }
                }
                b64_buf.clear();
            }
        } else if current_label.is_some() {
            b64_buf.extend_from_slice(trimmed.as_bytes());
        }
    }
    blocks
}

/// Read one ASN.1 DER TLV element: returns `(tag, value_bytes, full_tlv_bytes, remaining_bytes)`.
pub fn der_read_tlv(data: &[u8]) -> Option<(u8, &[u8], &[u8], &[u8])> {
    if data.len() < 2 {
        return None;
    }
    let tag = data[0];
    let len_b = data[1];
    let (hdr_len, val_len) = if (len_b & 0x80) == 0 {
        (2usize, len_b as usize)
    } else {
        let count = (len_b & 0x7F) as usize;
        if count == 0 || count > 4 || data.len() < 2 + count {
            return None;
        }
        let mut acc = 0usize;
        for &b in &data[2..2 + count] {
            acc = (acc << 8) | (b as usize);
        }
        (2 + count, acc)
    };
    let end = hdr_len.checked_add(val_len)?;
    if end > data.len() {
        return None;
    }
    Some((tag, &data[hdr_len..end], &data[..end], &data[end..]))
}

// Well-known ASN.1 OID value bytes (without 0x06 tag / length)
const OID_RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const OID_SHA1_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x05];
const OID_RSASSA_PSS: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0a];
const OID_SHA256_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
const OID_SHA384_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0c];
const OID_SHA512_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0d];

const OID_EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const OID_PRIME256V1: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const OID_ECDSA_WITH_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const OID_ECDSA_WITH_SHA384: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03];

const OID_X25519: &[u8] = &[0x2b, 0x65, 0x6e];
const OID_ED25519: &[u8] = &[0x2b, 0x65, 0x70];

const OID_COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];
const OID_EXT_BASIC_CONSTRAINTS: &[u8] = &[0x55, 0x1d, 0x13];
const OID_EXT_SUBJECT_ALT_NAME: &[u8] = &[0x55, 0x1d, 0x11];

#[derive(Clone, Debug)]
pub enum PublicKeyData {
    Rsa { n: BigUint, e: BigUint },
    P256([u8; 65]),
    Ed25519([u8; 32]),
    X25519([u8; 32]),
}

#[derive(Clone, Debug)]
pub enum PrivateKeyData {
    Ed25519Seed([u8; 32]),
    X25519([u8; 32]),
    P256([u8; 32]),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum X509SigAlg {
    RsaPkcs1(DigestAlg),
    RsaPss(DigestAlg),
    EcdsaP256(DigestAlg),
    Ed25519,
}

#[derive(Clone, Debug)]
pub struct ParsedX509 {
    pub raw_der: Vec<u8>,
    pub tbs_raw: Vec<u8>,
    pub sig_alg: X509SigAlg,
    pub sig_bytes: Vec<u8>,
    pub issuer_raw: Vec<u8>,
    pub issuer_cn: String,
    pub subject_raw: Vec<u8>,
    pub subject_cn: String,
    pub not_before: i64,
    pub not_after: i64,
    pub spki_raw: Vec<u8>,
    pub pub_key: PublicKeyData,
    pub dns_sans: Vec<String>,
    pub ip_sans: Vec<Vec<u8>>,
    pub is_ca: Option<bool>,
}

pub fn parse_spki(spki_full: &[u8]) -> Option<PublicKeyData> {
    let (tag, body, _, _) = der_read_tlv(spki_full)?;
    if tag != 0x30 {
        return None;
    }
    let (alg_tag, alg_body, _, after_alg) = der_read_tlv(body)?;
    let (bs_tag, bs_body, _, _) = der_read_tlv(after_alg)?;
    if alg_tag != 0x30 || bs_tag != 0x03 || bs_body.is_empty() || bs_body[0] != 0 {
        return None;
    }
    let key_bits = &bs_body[1..];
    let (oid_tag, oid, _, oid_params) = der_read_tlv(alg_body)?;
    if oid_tag != 0x06 {
        return None;
    }
    if oid == OID_RSA_ENCRYPTION {
        let (seq_tag, seq_body, _, _) = der_read_tlv(key_bits)?;
        if seq_tag != 0x30 {
            return None;
        }
        let (t1, n_b, _, rem1) = der_read_tlv(seq_body)?;
        let (t2, e_b, _, _) = der_read_tlv(rem1)?;
        if t1 != 0x02 || t2 != 0x02 {
            return None;
        }
        Some(PublicKeyData::Rsa {
            n: BigUint::from_be_bytes(n_b),
            e: BigUint::from_be_bytes(e_b),
        })
    } else if oid == OID_EC_PUBLIC_KEY {
        let (p_tag, p_oid, _, _) = der_read_tlv(oid_params)?;
        if p_tag != 0x06 || p_oid != OID_PRIME256V1 || key_bits.len() != 65 || key_bits[0] != 0x04 {
            return None;
        }
        let mut pt = [0u8; 65];
        pt.copy_from_slice(key_bits);
        Some(PublicKeyData::P256(pt))
    } else if oid == OID_ED25519 {
        if key_bits.len() != 32 {
            return None;
        }
        let mut pk = [0u8; 32];
        pk.copy_from_slice(key_bits);
        Some(PublicKeyData::Ed25519(pk))
    } else if oid == OID_X25519 {
        if key_bits.len() != 32 {
            return None;
        }
        let mut pk = [0u8; 32];
        pk.copy_from_slice(key_bits);
        Some(PublicKeyData::X25519(pk))
    } else {
        None
    }
}

pub fn parse_pkcs8_private_key(der: &[u8]) -> Option<PrivateKeyData> {
    let (tag, body, _, _) = der_read_tlv(der)?;
    if tag != 0x30 {
        return None;
    }
    let (_vtag, _v, _, r1) = der_read_tlv(body)?;
    let (alg_tag, alg_body, _, r2) = der_read_tlv(r1)?;
    let (oct_tag, oct_body, _, _) = der_read_tlv(r2)?;
    if alg_tag != 0x30 || oct_tag != 0x04 {
        return None;
    }
    let (oid_tag, oid, _, _) = der_read_tlv(alg_body)?;
    if oid_tag != 0x06 {
        return None;
    }
    if oid == OID_ED25519 {
        let (inner_tag, inner, _, _) = der_read_tlv(oct_body)?;
        if inner_tag != 0x04 || inner.len() != 32 {
            return None;
        }
        let mut seed = [0u8; 32];
        seed.copy_from_slice(inner);
        Some(PrivateKeyData::Ed25519Seed(seed))
    } else if oid == OID_X25519 {
        let (inner_tag, inner, _, _) = der_read_tlv(oct_body)?;
        if inner_tag != 0x04 || inner.len() != 32 {
            return None;
        }
        let mut sk = [0u8; 32];
        sk.copy_from_slice(inner);
        Some(PrivateKeyData::X25519(sk))
    } else if oid == OID_EC_PUBLIC_KEY {
        // SEC1 ECPrivateKey ::= SEQUENCE { version INTEGER(1), privateKey OCTET STRING(32), ... }
        let (ec_tag, ec_body, _, _) = der_read_tlv(oct_body)?;
        if ec_tag != 0x30 {
            return None;
        }
        let (_, _, _, after_v) = der_read_tlv(ec_body)?;
        let (pk_tag, pk_bytes, _, _) = der_read_tlv(after_v)?;
        if pk_tag != 0x04 || pk_bytes.len() != 32 {
            return None;
        }
        let mut d = [0u8; 32];
        d.copy_from_slice(pk_bytes);
        Some(PrivateKeyData::P256(d))
    } else {
        None
    }
}

fn parse_sig_alg(alg_seq_body: &[u8]) -> Option<X509SigAlg> {
    let (tag, oid, _, params) = der_read_tlv(alg_seq_body)?;
    if tag != 0x06 {
        return None;
    }
    if oid == OID_SHA256_WITH_RSA {
        Some(X509SigAlg::RsaPkcs1(DigestAlg::Sha256))
    } else if oid == OID_SHA384_WITH_RSA {
        Some(X509SigAlg::RsaPkcs1(DigestAlg::Sha384))
    } else if oid == OID_SHA512_WITH_RSA {
        Some(X509SigAlg::RsaPkcs1(DigestAlg::Sha512))
    } else if oid == OID_SHA1_WITH_RSA {
        Some(X509SigAlg::RsaPkcs1(DigestAlg::Sha1))
    } else if oid == OID_RSASSA_PSS {
        // Default or explicit `[0] hashAlgorithm` inside RSASSA-PSS-params
        let mut hash = DigestAlg::Sha256;
        if let Some((0x30, mut pbody, _, _)) = der_read_tlv(params) {
            while let Some((ctag, cbody, _, rest)) = der_read_tlv(pbody) {
                pbody = rest;
                if ctag == 0xA0 {
                    if let Some((0x30, hseq, _, _)) = der_read_tlv(cbody) {
                        if let Some((0x06, hoid, _, _)) = der_read_tlv(hseq) {
                            if hoid.ends_with(&[0x04, 0x02, 0x02]) {
                                hash = DigestAlg::Sha384;
                            } else if hoid.ends_with(&[0x04, 0x02, 0x03]) {
                                hash = DigestAlg::Sha512;
                            }
                        }
                    }
                }
            }
        }
        Some(X509SigAlg::RsaPss(hash))
    } else if oid == OID_ECDSA_WITH_SHA256 {
        Some(X509SigAlg::EcdsaP256(DigestAlg::Sha256))
    } else if oid == OID_ECDSA_WITH_SHA384 {
        Some(X509SigAlg::EcdsaP256(DigestAlg::Sha384))
    } else if oid == OID_ED25519 {
        Some(X509SigAlg::Ed25519)
    } else {
        None
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = (year as i64) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + (day as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn parse_asn1_time(tag: u8, bytes: &[u8]) -> Option<i64> {
    let s = core::str::from_utf8(bytes).ok()?;
    if !s.ends_with('Z') {
        return None;
    }
    let digits = &s[..s.len() - 1];
    let (year, rest) = if tag == 0x17 {
        // UTCTime: YYMMDDHHMM[SS]Z
        if digits.len() < 10 {
            return None;
        }
        let yy: i32 = digits[..2].parse().ok()?;
        let y = if yy < 50 { 2000 + yy } else { 1900 + yy };
        (y, &digits[2..])
    } else if tag == 0x18 {
        // GeneralizedTime: YYYYMMDDHHMM[SS]Z
        if digits.len() < 12 {
            return None;
        }
        let y: i32 = digits[..4].parse().ok()?;
        (y, &digits[4..])
    } else {
        return None;
    };
    let month: u32 = rest.get(0..2)?.parse().ok()?;
    let day: u32 = rest.get(2..4)?.parse().ok()?;
    let hour: u32 = rest.get(4..6)?.parse().ok()?;
    let min: u32 = rest.get(6..8)?.parse().ok()?;
    let sec: u32 = if rest.len() >= 10 {
        rest.get(8..10)?.parse().ok()?
    } else {
        0
    };
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || min > 59
        || sec > 60
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + (hour as i64) * 3600 + (min as i64) * 60 + (sec as i64))
}

fn extract_dn_cn(mut dn_seq_body: &[u8]) -> String {
    while let Some((0x31, mut set_body, _, rest_dn)) = der_read_tlv(dn_seq_body) {
        dn_seq_body = rest_dn;
        while let Some((0x30, attr_body, _, rest_set)) = der_read_tlv(set_body) {
            set_body = rest_set;
            if let Some((0x06, oid, _, val_rem)) = der_read_tlv(attr_body) {
                if oid == OID_COMMON_NAME {
                    if let Some((_vtag, val_b, _, _)) = der_read_tlv(val_rem) {
                        if let Ok(s) = core::str::from_utf8(val_b) {
                            return s.to_string();
                        }
                    }
                }
            }
        }
    }
    String::new()
}

pub fn parse_x509_der(der: &[u8]) -> Option<ParsedX509> {
    let (c_tag, c_body, c_full, _) = der_read_tlv(der)?;
    if c_tag != 0x30 {
        return None;
    }
    let (tbs_tag, mut tbs, tbs_full, after_tbs) = der_read_tlv(c_body)?;
    if tbs_tag != 0x30 {
        return None;
    }
    let (alg_tag, alg_body, _, after_alg) = der_read_tlv(after_tbs)?;
    let (sig_tag, sig_bs, _, _) = der_read_tlv(after_alg)?;
    if alg_tag != 0x30 || sig_tag != 0x03 || sig_bs.is_empty() || sig_bs[0] != 0 {
        return None;
    }
    let sig_alg = parse_sig_alg(alg_body)?;
    let sig_bytes = sig_bs[1..].to_vec();

    // Optional `[0] EXPLICIT Version` (`0xA0`)
    if let Some((0xA0, _, _, rest)) = der_read_tlv(tbs) {
        tbs = rest;
    }
    // `serialNumber` (`0x02`), `signature` (`0x30`)
    let (_, _serial, _, rest) = der_read_tlv(tbs)?;
    let (inner_alg_tag, _, _, rest) = der_read_tlv(rest)?;
    if inner_alg_tag != 0x30 {
        return None;
    }
    // `issuer` (`0x30`)
    let (iss_tag, iss_body, iss_full, rest) = der_read_tlv(rest)?;
    if iss_tag != 0x30 {
        return None;
    }
    // `validity` (`0x30`)
    let (val_tag, val_body, _, rest) = der_read_tlv(rest)?;
    if val_tag != 0x30 {
        return None;
    }
    let (nb_tag, nb_bytes, _, val_rem) = der_read_tlv(val_body)?;
    let (na_tag, na_bytes, _, _) = der_read_tlv(val_rem)?;
    let not_before = parse_asn1_time(nb_tag, nb_bytes)?;
    let not_after = parse_asn1_time(na_tag, na_bytes)?;

    // `subject` (`0x30`)
    let (sub_tag, sub_body, sub_full, rest) = der_read_tlv(rest)?;
    if sub_tag != 0x30 {
        return None;
    }
    // `subjectPublicKeyInfo` (`0x30`)
    let (spki_tag, _, spki_full, mut tail) = der_read_tlv(rest)?;
    if spki_tag != 0x30 {
        return None;
    }
    let pub_key = parse_spki(spki_full)?;

    let mut dns_sans = Vec::new();
    let mut ip_sans = Vec::new();
    let mut is_ca = None;

    while let Some((ttag, tbody, _, rem)) = der_read_tlv(tail) {
        tail = rem;
        if ttag == 0xA3 {
            // `[3] EXPLICIT Extensions ::= SEQUENCE OF Extension`
            if let Some((0x30, mut exts_body, _, _)) = der_read_tlv(tbody) {
                while let Some((0x30, ext_body, _, exts_rem)) = der_read_tlv(exts_body) {
                    exts_body = exts_rem;
                    let Some((0x06, eoid, _, mut erem)) = der_read_tlv(ext_body) else {
                        continue;
                    };
                    if let Some((0x01, _crit, _, r2)) = der_read_tlv(erem) {
                        erem = r2;
                    }
                    let Some((0x04, eval, _, _)) = der_read_tlv(erem) else {
                        continue;
                    };
                    if eoid == OID_EXT_BASIC_CONSTRAINTS {
                        if let Some((0x30, bc_body, _, _)) = der_read_tlv(eval) {
                            if let Some((0x01, bool_b, _, _)) = der_read_tlv(bc_body) {
                                is_ca = Some(!bool_b.is_empty() && bool_b[0] != 0);
                            } else {
                                is_ca = Some(false);
                            }
                        }
                    } else if eoid == OID_EXT_SUBJECT_ALT_NAME {
                        if let Some((0x30, mut san_body, _, _)) = der_read_tlv(eval) {
                            while let Some((gn_tag, gn_val, _, san_rem)) = der_read_tlv(san_body) {
                                san_body = san_rem;
                                if gn_tag == 0x82 {
                                    // [2] IA5String dNSName
                                    if let Ok(s) = core::str::from_utf8(gn_val) {
                                        dns_sans.push(s.to_string());
                                    }
                                } else if gn_tag == 0x87 {
                                    // [7] OCTET STRING iPAddress
                                    ip_sans.push(gn_val.to_vec());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Some(ParsedX509 {
        raw_der: c_full.to_vec(),
        tbs_raw: tbs_full.to_vec(),
        sig_alg,
        sig_bytes,
        issuer_raw: iss_full.to_vec(),
        issuer_cn: extract_dn_cn(iss_body),
        subject_raw: sub_full.to_vec(),
        subject_cn: extract_dn_cn(sub_body),
        not_before,
        not_after,
        spki_raw: spki_full.to_vec(),
        pub_key,
        dns_sans,
        ip_sans,
        is_ca,
    })
}

pub fn verify_signature_with_pubkey(
    pub_key: &PublicKeyData,
    sig_alg: X509SigAlg,
    msg: &[u8],
    sig: &[u8],
) -> bool {
    match (pub_key, sig_alg) {
        (PublicKeyData::Rsa { n, e }, X509SigAlg::RsaPkcs1(alg)) => {
            let d = digest_oneshot(alg, msg);
            rsa_verify_pkcs1_v15(n, e, alg, &d, sig)
        }
        (PublicKeyData::Rsa { n, e }, X509SigAlg::RsaPss(alg)) => {
            let d = digest_oneshot(alg, msg);
            rsa_verify_pss(n, e, alg, &d, sig)
        }
        (PublicKeyData::P256(sec1), X509SigAlg::EcdsaP256(alg)) => {
            let d = digest_oneshot(alg, msg);
            p256_ecdsa_verify(sec1, &d, sig)
        }
        (PublicKeyData::Ed25519(pk), X509SigAlg::Ed25519) => ed25519_verify(pk, msg, sig),
        _ => false,
    }
}

pub fn parse_ipv4_literal(host: &str) -> Option<[u8; 4]> {
    let mut oct = [0u8; 4];
    let mut parts = host.split('.');
    for slot in &mut oct {
        *slot = parts.next()?.parse::<u8>().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(oct)
}

fn dns_pattern_matches(pattern: &str, host: &str) -> bool {
    let pat = pattern.trim_end_matches('.').to_ascii_lowercase();
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() || pat.is_empty() {
        return false;
    }
    if let Some(suffix) = pat.strip_prefix("*.") {
        if suffix.is_empty() || !suffix.contains('.') {
            return false;
        }
        if let Some(prefix) = h.strip_suffix(suffix) {
            if let Some(label) = prefix.strip_suffix('.') {
                return !label.is_empty() && !label.contains('.');
            }
        }
        false
    } else {
        pat == h
    }
}

pub fn verify_cert_hostname(leaf: &ParsedX509, host: &str) -> Result<(), i32> {
    if let Some(ipv4) = parse_ipv4_literal(host) {
        if leaf.ip_sans.iter().any(|ip| ip.as_slice() == ipv4) {
            return Ok(());
        }
        return Err(X509_V_ERR_IP_ADDRESS_MISMATCH);
    }
    if !leaf.dns_sans.is_empty() {
        if leaf.dns_sans.iter().any(|pat| dns_pattern_matches(pat, host)) {
            return Ok(());
        }
        return Err(X509_V_ERR_HOSTNAME_MISMATCH);
    }
    if !leaf.subject_cn.is_empty() && dns_pattern_matches(&leaf.subject_cn, host) {
        return Ok(());
    }
    Err(X509_V_ERR_HOSTNAME_MISMATCH)
}

pub fn verify_x509_chain(
    chain_ders: &[Vec<u8>],
    trusted_roots: &[ParsedX509],
    verify_host: Option<&str>,
    now_unix: Option<i64>,
) -> Result<(), i32> {
    if chain_ders.is_empty() {
        return Err(X509_V_ERR_CERT_UNTRUSTED);
    }
    let mut parsed_chain = Vec::with_capacity(chain_ders.len());
    for der in chain_ders {
        let Some(c) = parse_x509_der(der) else {
            return Err(X509_V_ERR_CERT_SIGNATURE_FAILURE);
        };
        if let Some(now) = now_unix {
            if now > 946_684_800 {
                if now < c.not_before {
                    return Err(X509_V_ERR_CERT_NOT_YET_VALID);
                }
                if now > c.not_after {
                    return Err(X509_V_ERR_CERT_HAS_EXPIRED);
                }
            }
        }
        parsed_chain.push(c);
    }

    if let Some(host) = verify_host {
        if !host.is_empty() {
            verify_cert_hostname(&parsed_chain[0], host)?;
        }
    }

    // Walk from leaf (`idx = 0`) up to a trusted root in `trusted_roots` (max depth 8).
    let mut cur = &parsed_chain[0];
    for depth in 0..8usize {
        // 1. Exact DER match with a trusted root?
        if trusted_roots.iter().any(|r| r.raw_der == cur.raw_der) {
            return Ok(());
        }
        // 2. Signed directly by a trusted root whose `subject_raw == cur.issuer_raw`?
        for root in trusted_roots {
            if root.subject_raw == cur.issuer_raw {
                if let Some(now) = now_unix {
                    if now > 946_684_800 && (now < root.not_before || now > root.not_after) {
                        continue;
                    }
                }
                if root.is_ca == Some(false) {
                    continue;
                }
                if verify_signature_with_pubkey(
                    &root.pub_key,
                    cur.sig_alg,
                    &cur.tbs_raw,
                    &cur.sig_bytes,
                ) {
                    return Ok(());
                }
            }
        }
        // 3. Look for intermediate in `parsed_chain` (`depth + 1` or matching subject)
        let next_opt = parsed_chain
            .get(depth + 1)
            .filter(|cand| cand.subject_raw == cur.issuer_raw)
            .or_else(|| {
                parsed_chain
                    .iter()
                    .find(|cand| cand.raw_der != cur.raw_der && cand.subject_raw == cur.issuer_raw)
            });
        let Some(issuer) = next_opt else {
            if cur.subject_raw == cur.issuer_raw {
                return Err(if depth == 0 {
                    X509_V_ERR_DEPTH_ZERO_SELF_SIGNED_CERT
                } else {
                    X509_V_ERR_SELF_SIGNED_CERT_IN_CHAIN
                });
            }
            return Err(X509_V_ERR_UNABLE_TO_GET_ISSUER_CERT_LOCALLY);
        };
        if issuer.is_ca != Some(true) {
            return Err(X509_V_ERR_INVALID_CA);
        }
        if !verify_signature_with_pubkey(
            &issuer.pub_key,
            cur.sig_alg,
            &cur.tbs_raw,
            &cur.sig_bytes,
        ) {
            return Err(X509_V_ERR_CERT_SIGNATURE_FAILURE);
        }
        cur = issuer;
    }

    Err(X509_V_ERR_CERT_UNTRUSTED)
}
