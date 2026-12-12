//! `#![no_std]`, `#![forbid(unsafe_code)]` big-integer arithmetic, Pollard-rho `pq` factorization, Miller-Rabin
//! safe-prime & MTProto 2.0 DH parameter verification, and 2FA SRP-6a password proof computation (`253-COM-0015`).

use super::crypto::{pbkdf2_hmac_sha512_64, sha256, sha256_multi};
use super::tl_generated::TlInputCheckPasswordSrp;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// Little-endian base-`2^32` arbitrary-precision unsigned integer (`#![forbid(unsafe_code)]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigUint {
    limbs: Vec<u32>, // normalized: no trailing zero limbs
}

impl BigUint {
    pub fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    pub fn one() -> Self {
        Self { limbs: vec![1] }
    }

    pub fn from_u32(v: u32) -> Self {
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

    pub fn is_odd(&self) -> bool {
        self.limbs.first().is_some_and(|l| (l & 1) == 1)
    }

    pub fn from_be_bytes(bytes: &[u8]) -> Self {
        let first_nz = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
        let trimmed = &bytes[first_nz..];
        if trimmed.is_empty() {
            return Self::zero();
        }
        let n_limbs = (trimmed.len() + 3) / 4;
        let mut limbs = Vec::with_capacity(n_limbs);
        let mut end = trimmed.len();
        while end > 0 {
            let start = end.saturating_sub(4);
            let mut word = 0u32;
            for &b in &trimmed[start..end] {
                word = (word << 8) | (b as u32);
            }
            limbs.push(word);
            end = start;
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    pub fn to_be_bytes(&self) -> Vec<u8> {
        if self.is_zero() {
            return vec![0];
        }
        let mut out = Vec::with_capacity(self.limbs.len() * 4);
        for (idx, &limb) in self.limbs.iter().rev().enumerate() {
            let b = limb.to_be_bytes();
            if idx == 0 {
                let first = b.iter().position(|&x| x != 0).unwrap_or(3);
                out.extend_from_slice(&b[first..]);
            } else {
                out.extend_from_slice(&b);
            }
        }
        out
    }

    /// Left-pads with zero bytes to `width` bytes (returns `None` if `self` requires more than `width` bytes).
    pub fn to_be_padded(&self, width: usize) -> Option<Vec<u8>> {
        if self.is_zero() {
            return Some(vec![0u8; width]);
        }
        let raw = self.to_be_bytes();
        if raw.len() > width {
            return None;
        }
        let mut out = vec![0u8; width];
        out[width - raw.len()..].copy_from_slice(&raw);
        Some(out)
    }

    pub fn bit_len(&self) -> usize {
        let Some(&top) = self.limbs.last() else {
            return 0;
        };
        (self.limbs.len() - 1) * 32 + (32 - top.leading_zeros() as usize)
    }

    pub fn test_bit(&self, bit: usize) -> bool {
        let limb_idx = bit / 32;
        let bit_idx = bit % 32;
        self.limbs
            .get(limb_idx)
            .is_some_and(|&w| ((w >> bit_idx) & 1) != 0)
    }

    pub fn shl_bits(bit_pos: usize) -> Self {
        let limb_idx = bit_pos / 32;
        let bit_idx = bit_pos % 32;
        let mut limbs = vec![0u32; limb_idx + 1];
        limbs[limb_idx] = 1u32 << bit_idx;
        Self { limbs }
    }

    pub fn cmp_val(&self, other: &Self) -> Ordering {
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
        let mut carry = 0u64;
        for i in 0..max_len {
            let a = self.limbs.get(i).copied().unwrap_or(0) as u64;
            let b = other.limbs.get(i).copied().unwrap_or(0) as u64;
            let sum = a + b + carry;
            limbs.push(sum as u32);
            carry = sum >> 32;
        }
        if carry > 0 {
            limbs.push(carry as u32);
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    /// Computes `self - other` assuming `self >= other`.
    pub fn sub(&self, other: &Self) -> Option<Self> {
        if self.cmp_val(other) == Ordering::Less {
            return None;
        }
        let mut limbs = Vec::with_capacity(self.limbs.len());
        let mut borrow = 0i64;
        for i in 0..self.limbs.len() {
            let a = self.limbs[i] as i64;
            let b = other.limbs.get(i).copied().unwrap_or(0) as i64;
            let diff = a - b - borrow;
            if diff < 0 {
                limbs.push((diff + (1i64 << 32)) as u32);
                borrow = 1;
            } else {
                limbs.push(diff as u32);
                borrow = 0;
            }
        }
        let mut out = Self { limbs };
        out.normalize();
        Some(out)
    }

    pub fn shr1(&self) -> Self {
        if self.is_zero() {
            return Self::zero();
        }
        let mut limbs = vec![0u32; self.limbs.len()];
        let mut carry = 0u32;
        for i in (0..self.limbs.len()).rev() {
            let cur = self.limbs[i];
            limbs[i] = (cur >> 1) | (carry << 31);
            carry = cur & 1;
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    pub fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut limbs = vec![0u32; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let prod = (a as u64) * (b as u64) + (limbs[i + j] as u64) + carry;
                limbs[i + j] = prod as u32;
                carry = prod >> 32;
            }
            limbs[i + other.limbs.len()] = limbs[i + other.limbs.len()].wrapping_add(carry as u32);
        }
        let mut out = Self { limbs };
        out.normalize();
        out
    }

    pub fn mod_small(&self, m: u32) -> u32 {
        let mut rem = 0u64;
        for &limb in self.limbs.iter().rev() {
            rem = ((rem << 32) | (limb as u64)) % (m as u64);
        }
        rem as u32
    }

    /// Computes `self mod m` (`m > 0`) via Knuth Algorithm D / normalized word division.
    pub fn rem(&self, m: &Self) -> Self {
        assert!(!m.is_zero());
        if self.cmp_val(m) == Ordering::Less {
            return self.clone();
        }
        if m.limbs.len() == 1 {
            return Self::from_u32(self.mod_small(m.limbs[0]));
        }
        knuth_rem(&self.limbs, &m.limbs)
    }

    pub fn mod_mul(&self, other: &Self, m: &Self) -> Self {
        self.mul(other).rem(m)
    }

    /// Binary / 4-bit windowed modular exponentiation `self^exp mod m`.
    pub fn mod_pow(&self, exp: &Self, m: &Self) -> Self {
        if m.limbs.len() == 1 && m.limbs[0] == 1 {
            return Self::zero();
        }
        if exp.is_zero() {
            return Self::one();
        }
        let base = self.rem(m);
        if base.is_zero() {
            return Self::zero();
        }
        // 4-bit window precomputation: table[k] = base^k mod m for k in 0..16.
        let mut table = Vec::with_capacity(16);
        table.push(Self::one());
        table.push(base.clone());
        for k in 2..16 {
            let next = table[k - 1].mod_mul(&base, m);
            table.push(next);
        }

        let bits = exp.bit_len();
        let top_nibbles = (bits + 3) / 4;
        let mut acc = Self::one();
        for nib_idx in (0..top_nibbles).rev() {
            if nib_idx + 1 < top_nibbles {
                for _ in 0..4 {
                    acc = acc.mod_mul(&acc, m);
                }
            }
            let b0 = nib_idx * 4;
            let mut w = 0usize;
            for k in 0..4 {
                if exp.test_bit(b0 + k) {
                    w |= 1 << k;
                }
            }
            if w != 0 {
                acc = acc.mod_mul(&table[w], m);
            }
        }
        acc
    }
}

fn shl_slice(words: &[u32], shift: u32) -> Vec<u32> {
    if shift == 0 {
        let mut v = words.to_vec();
        v.push(0);
        return v;
    }
    let mut out = Vec::with_capacity(words.len() + 1);
    let mut carry = 0u32;
    for &w in words {
        out.push((w << shift) | carry);
        carry = w >> (32 - shift);
    }
    out.push(carry);
    out
}

fn shr_slice(words: &[u32], shift: u32) -> BigUint {
    if shift == 0 {
        let mut b = BigUint { limbs: words.to_vec() };
        b.normalize();
        return b;
    }
    let mut limbs = vec![0u32; words.len()];
    let mut carry = 0u32;
    for i in (0..words.len()).rev() {
        let cur = words[i];
        limbs[i] = (cur >> shift) | carry;
        carry = cur << (32 - shift);
    }
    let mut out = BigUint { limbs };
    out.normalize();
    out
}

/// Knuth TAOCP Vol. 2 §4.3.1 Algorithm D remainder `u mod v_in` (`v_in.len() >= 2`, `u.len() >= v_in.len()`).
fn knuth_rem(u_in: &[u32], v_in: &[u32]) -> BigUint {
    let n = v_in.len();
    let m = u_in.len() - n;
    let shift = v_in[n - 1].leading_zeros();
    let mut u = shl_slice(u_in, shift);
    let v_shifted = shl_slice(v_in, shift);
    let v = &v_shifted[..n];
    let vn1 = v[n - 1] as u64;
    let vn2 = v[n - 2] as u64;

    for j in (0..=m).rev() {
        let u_hi = u[j + n] as u64;
        let u_lo = u[j + n - 1] as u64;
        let u_third = u[j + n - 2] as u64;
        let num = (u_hi << 32) | u_lo;
        let mut qhat = num / vn1;
        let mut rhat = num % vn1;
        if qhat >= (1u64 << 32) {
            qhat = (1u64 << 32) - 1;
            rhat = num - qhat * vn1;
        }
        while rhat < (1u64 << 32) && qhat * vn2 > ((rhat << 32) | u_third) {
            qhat -= 1;
            rhat += vn1;
        }

        // Subtract qhat * v from u[j..=j+n].
        let mut borrow = 0i128;
        for i in 0..n {
            let prod = (qhat as i128) * (v[i] as i128);
            let sub = (u[j + i] as i128) - (prod & 0xffff_ffff) - borrow;
            u[j + i] = (sub as i64 as u64 & 0xffff_ffff) as u32;
            borrow = (prod >> 32) - (sub >> 32);
        }
        let sub_top = (u[j + n] as i128) - borrow;
        u[j + n] = (sub_top as i64 as u64 & 0xffff_ffff) as u32;

        if sub_top < 0 {
            let mut carry = 0u64;
            for i in 0..n {
                let sum = (u[j + i] as u64) + (v[i] as u64) + carry;
                u[j + i] = sum as u32;
                carry = sum >> 32;
            }
            u[j + n] = u[j + n].wrapping_add(carry as u32);
        }
    }

    shr_slice(&u[..n], shift)
}

// ============================================================================
// Pollard-Rho 64-bit `pq` Factorization (`req_pq_multi`)
// ============================================================================

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

fn mul_mod_u64(a: u64, b: u64, m: u64) -> u64 {
    ((a as u128 * b as u128) % (m as u128)) as u64
}

/// Factorizes a composite 64-bit integer `pq` into `(p, q)` with `1 < p <= q` and `p * q == pq` via Brent-Pollard rho.
pub fn factorize_pq_u64(pq: u64) -> Option<(u32, u32)> {
    if pq < 4 {
        return None;
    }
    if pq % 2 == 0 {
        let other = pq / 2;
        let (a, b) = if 2 <= other { (2, other) } else { (other, 2) };
        return Some((u32::try_from(a).ok()?, u32::try_from(b).ok()?));
    }
    for c in 1u64..64 {
        let mut y = 2u64;
        let mut r = 1u64;
        let mut q_acc = 1u64;
        let mut g = 1u64;
        let mut x = 2u64;
        let mut ys = 2u64;
        let m = 128u64;

        while g == 1 {
            x = y;
            for _ in 0..r {
                y = (mul_mod_u64(y, y, pq) + c) % pq;
            }
            let mut k = 0u64;
            while k < r && g == 1 {
                ys = y;
                let step = m.min(r - k);
                for _ in 0..step {
                    y = (mul_mod_u64(y, y, pq) + c) % pq;
                    let diff = x.abs_diff(y);
                    q_acc = mul_mod_u64(q_acc, diff.max(1), pq);
                }
                g = gcd_u64(q_acc, pq);
                k += m;
            }
            r = r.saturating_mul(2);
            if r > (1 << 22) {
                break;
            }
        }
        if g == pq {
            loop {
                ys = (mul_mod_u64(ys, ys, pq) + c) % pq;
                g = gcd_u64(x.abs_diff(ys), pq);
                if g > 1 {
                    break;
                }
            }
        }
        if g > 1 && g < pq && pq % g == 0 {
            let other = pq / g;
            let (lo, hi) = if g <= other { (g, other) } else { (other, g) };
            return Some((u32::try_from(lo).ok()?, u32::try_from(hi).ok()?));
        }
    }
    None
}

pub fn parse_pq_bytes(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || bytes.len() > 8 {
        return None;
    }
    let mut v = 0u64;
    for &b in bytes {
        v = (v << 8) | (b as u64);
    }
    Some(v)
}

// ============================================================================
// Miller-Rabin Safe-Prime & Mandatory MTProto 2.0 DH Client Checks
// ============================================================================

const SMALL_PRIMES: [u32; 32] = [
    3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59,
    61, 67, 71, 73, 79, 83, 89, 97, 101, 103, 107, 109, 113, 127, 131, 137,
];

const MR_WITNESSES: [u32; 16] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53];

/// Probabilistic Miller-Rabin primality check with small-prime trial division and 16 independent bases (`< 4^{-16}`).
pub fn is_probable_prime(n: &BigUint) -> bool {
    if n.bit_len() < 2 || !n.is_odd() {
        return n.limbs == [2];
    }
    for &sp in &SMALL_PRIMES {
        if n.limbs.len() == 1 && n.limbs[0] == sp {
            return true;
        }
        if n.mod_small(sp) == 0 {
            return false;
        }
    }
    let one = BigUint::one();
    let n_minus_1 = n.sub(&one).expect("n >= 3");
    let mut d = n_minus_1.clone();
    let mut r = 0usize;
    while !d.is_odd() {
        d = d.shr1();
        r += 1;
    }

    'witness: for &a_u32 in &MR_WITNESSES {
        let a = BigUint::from_u32(a_u32);
        if a.cmp_val(&n_minus_1) != Ordering::Less {
            continue;
        }
        let mut x = a.mod_pow(&d, n);
        if x == one || x == n_minus_1 {
            continue 'witness;
        }
        for _ in 1..r {
            x = x.mod_mul(&x, n);
            if x == n_minus_1 {
                continue 'witness;
            }
        }
        return false;
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DhCheckError {
    WrongPrimeBitLength(usize),
    InvalidGenerator(i32),
    GeneratorResidueMismatch { g: i32, residue: u32 },
    NotPrime,
    NotSafePrime,
    ShareOutOfSafetyRange,
}

/// Checks `g in {2..=7}` and the required quadratic-residue condition on `p` per MTProto 2.0 client rules.
pub fn check_generator_subgroup(p: &BigUint, g: i32) -> Result<(), DhCheckError> {
    match g {
        2 => {
            let r = p.mod_small(8);
            if r != 7 {
                return Err(DhCheckError::GeneratorResidueMismatch { g, residue: r });
            }
        }
        3 => {
            let r = p.mod_small(3);
            if r != 2 {
                return Err(DhCheckError::GeneratorResidueMismatch { g, residue: r });
            }
        }
        4 => {}
        5 => {
            let r = p.mod_small(5);
            if r != 1 && r != 4 {
                return Err(DhCheckError::GeneratorResidueMismatch { g, residue: r });
            }
        }
        6 => {
            let r = p.mod_small(24);
            if r != 19 && r != 23 {
                return Err(DhCheckError::GeneratorResidueMismatch { g, residue: r });
            }
        }
        7 => {
            let r = p.mod_small(7);
            if r != 3 && r != 5 && r != 6 {
                return Err(DhCheckError::GeneratorResidueMismatch { g, residue: r });
            }
        }
        other => return Err(DhCheckError::InvalidGenerator(other)),
    }
    Ok(())
}

/// Verifies `2^{2048-64} < share < p - 2^{2048-64}` (`1 < g_a, g_b < p - 1` with 64-bit safety margin at both ends).
pub fn check_dh_share_range(p: &BigUint, share: &BigUint) -> Result<(), DhCheckError> {
    if p.bit_len() != 2048 {
        return Err(DhCheckError::WrongPrimeBitLength(p.bit_len()));
    }
    let margin = BigUint::shl_bits(2048 - 64);
    let Some(upper) = p.sub(&margin) else {
        return Err(DhCheckError::ShareOutOfSafetyRange);
    };
    if share.cmp_val(&margin) != Ordering::Greater || share.cmp_val(&upper) != Ordering::Less {
        return Err(DhCheckError::ShareOutOfSafetyRange);
    }
    Ok(())
}

/// Executes EVERY mandatory MTProto 2.0 client check on `(p, g, g_a)` (`issues/253-telegram-and-whatsapp-text-client.md` §2).
pub fn validate_server_dh_params(p: &BigUint, g: i32, g_a: &BigUint) -> Result<(), DhCheckError> {
    if p.bit_len() != 2048 {
        return Err(DhCheckError::WrongPrimeBitLength(p.bit_len()));
    }
    check_generator_subgroup(p, g)?;
    check_dh_share_range(p, g_a)?;
    if !is_probable_prime(p) {
        return Err(DhCheckError::NotPrime);
    }
    let half = p.sub(&BigUint::one()).expect("2048-bit prime").shr1();
    if !is_probable_prime(&half) {
        return Err(DhCheckError::NotSafePrime);
    }
    Ok(())
}

// ============================================================================
// Telegram 2FA Cloud Password SRP-6a (`auth.checkPassword`)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SrpError {
    InvalidSalt,
    Dh(DhCheckError),
    ZeroScramblingParameter,
    PaddingOverflow,
}

/// Computes Telegram's 2FA SRP-6a proof (`TlInputCheckPasswordSrp`) for `password` using `iterations` (100,000 in Telegram's KDF).
#[allow(clippy::too_many_arguments)]
pub fn compute_srp_password_check(
    srp_id: i64,
    password: &[u8],
    salt1: &[u8],
    salt2: &[u8],
    g: i32,
    p_bytes: &[u8],
    srp_b_bytes: &[u8],
    a_random_256: &[u8; 256],
    iterations: u32,
) -> Result<TlInputCheckPasswordSrp, SrpError> {
    if salt1.len() < 8 || salt2.len() < 8 {
        return Err(SrpError::InvalidSalt);
    }
    let p = BigUint::from_be_bytes(p_bytes);
    let b_pub = BigUint::from_be_bytes(srp_b_bytes);
    validate_server_dh_params(&p, g, &b_pub).map_err(SrpError::Dh)?;

    let p_pad = p.to_be_padded(256).ok_or(SrpError::PaddingOverflow)?;
    let g_big = BigUint::from_u32(g as u32);
    let g_pad = g_big.to_be_padded(256).ok_or(SrpError::PaddingOverflow)?;
    let b_pad = b_pub.to_be_padded(256).ok_or(SrpError::PaddingOverflow)?;

    // SH(data, salt) = SHA256(salt || data || salt)
    let inner_pw = sha256_multi(&[salt1, password, salt1]);
    let ph1 = sha256_multi(&[salt2, &inner_pw, salt2]);
    let pbkdf = pbkdf2_hmac_sha512_64(&ph1, salt1, iterations);
    let ph2 = sha256_multi(&[salt2, &pbkdf, salt2]);

    let x = BigUint::from_be_bytes(&ph2);
    let v = g_big.mod_pow(&x, &p);

    let k_hash = sha256_multi(&[&p_pad, &g_pad]);
    let k = BigUint::from_be_bytes(&k_hash);

    let mut a_sec = BigUint::from_be_bytes(a_random_256);
    if a_sec.is_zero() {
        a_sec = BigUint::from_u32(65537);
    }
    let a_pub = g_big.mod_pow(&a_sec, &p);
    check_dh_share_range(&p, &a_pub).map_err(SrpError::Dh)?;
    let a_pad = a_pub.to_be_padded(256).ok_or(SrpError::PaddingOverflow)?;

    let u_hash = sha256_multi(&[&a_pad, &b_pad]);
    let u = BigUint::from_be_bytes(&u_hash);
    if u.is_zero() {
        return Err(SrpError::ZeroScramblingParameter);
    }

    // base = (B - k * v) mod p
    let kv = k.mod_mul(&v, &p);
    let base = b_pub.add(&p).sub(&kv).expect("B + p >= kv").rem(&p);
    // exp = a + u * x
    let exp = a_sec.add(&u.mul(&x));
    let s_shared = base.mod_pow(&exp, &p);
    let s_pad = s_shared.to_be_padded(256).ok_or(SrpError::PaddingOverflow)?;
    let k_shared = sha256(&s_pad);

    let hp = sha256(&p_pad);
    let hg = sha256(&g_pad);
    let mut h_xor = [0u8; 32];
    for i in 0..32 {
        h_xor[i] = hp[i] ^ hg[i];
    }
    let hs1 = sha256(salt1);
    let hs2 = sha256(salt2);
    let m1 = sha256_multi(&[&h_xor, &hs1, &hs2, &a_pad, &b_pad, &k_shared]);

    Ok(TlInputCheckPasswordSrp {
        srp_id,
        a: a_pad,
        m1: m1.to_vec(),
    })
}
