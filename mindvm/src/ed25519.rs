//! First-party `#![no_std]`, `#![forbid(unsafe_code)]` FIPS 180-4 SHA-512 and RFC 8032 Ed25519 signing/verification
//! for `.mapp` v1 Section 0x04 provenance (`105000-MVM-0002`).

const K512: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
    0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
    0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
    0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
    0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
    0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
    0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

const H512_INIT: [u64; 8] = [
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];

#[derive(Clone)]
pub struct Sha512 {
    state: [u64; 8],
    block: [u8; 128],
    filled: usize,
    total_bytes: u128,
}

impl Default for Sha512 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha512 {
    pub const fn new() -> Self {
        Self {
            state: H512_INIT,
            block: [0u8; 128],
            filled: 0,
            total_bytes: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(data.len() as u128);
        if self.filled > 0 {
            let take = data.len().min(128 - self.filled);
            self.block[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled < 128 {
                return;
            }
            compress512(&mut self.state, &self.block);
            self.filled = 0;
        }
        while data.len() >= 128 {
            let chunk: &[u8; 128] = data[..128].try_into().unwrap();
            compress512(&mut self.state, chunk);
            data = &data[128..];
        }
        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.filled = data.len();
        }
    }

    pub fn finish(mut self) -> [u8; 64] {
        let bit_len = self.total_bytes.wrapping_mul(8);
        let mut pad = [0u8; 144];
        pad[0] = 0x80;
        let zeros = (128 + 112 - 1 - self.filled) % 128;
        pad[1 + zeros..1 + zeros + 16].copy_from_slice(&bit_len.to_be_bytes());
        self.update(&pad[..1 + zeros + 16]);
        let mut out = [0u8; 64];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 8..i * 8 + 8].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

pub fn sha512(data: &[u8]) -> [u8; 64] {
    let mut h = Sha512::new();
    h.update(data);
    h.finish()
}

fn compress512(state: &mut [u64; 8], block: &[u8; 128]) {
    let mut w = [0u64; 80];
    for i in 0..16 {
        w[i] = u64::from_be_bytes(block[i * 8..i * 8 + 8].try_into().unwrap());
    }
    for i in 16..80 {
        let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
        let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..80 {
        let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K512[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *s = s.wrapping_add(v);
    }
}

// =========================================================================
// GF(2^255 - 19) in radix 2^51 ([u64; 5])
// =========================================================================

const MASK51: u64 = (1u64 << 51) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fe([u64; 5]);

impl Fe {
    const ZERO: Self = Self([0, 0, 0, 0, 0]);
    const ONE: Self = Self([1, 0, 0, 0, 0]);

    fn carry(mut t: [u64; 5]) -> Self {
        for _ in 0..2 {
            let c0 = t[0] >> 51;
            t[0] &= MASK51;
            t[1] += c0;
            let c1 = t[1] >> 51;
            t[1] &= MASK51;
            t[2] += c1;
            let c2 = t[2] >> 51;
            t[2] &= MASK51;
            t[3] += c2;
            let c3 = t[3] >> 51;
            t[3] &= MASK51;
            t[4] += c3;
            let c4 = t[4] >> 51;
            t[4] &= MASK51;
            t[0] += c4 * 19;
        }
        Self(t)
    }

    fn add(self, rhs: Self) -> Self {
        Self::carry([
            self.0[0] + rhs.0[0],
            self.0[1] + rhs.0[1],
            self.0[2] + rhs.0[2],
            self.0[3] + rhs.0[3],
            self.0[4] + rhs.0[4],
        ])
    }

    fn sub(self, rhs: Self) -> Self {
        // Add 4*p before subtracting so every limb remains positive.
        const FOUR_P: [u64; 5] = [
            0x001f_ffff_ffff_ffb4,
            0x001f_ffff_ffff_fffc,
            0x001f_ffff_ffff_fffc,
            0x001f_ffff_ffff_fffc,
            0x001f_ffff_ffff_fffc,
        ];
        Self::carry([
            self.0[0] + FOUR_P[0] - rhs.0[0],
            self.0[1] + FOUR_P[1] - rhs.0[1],
            self.0[2] + FOUR_P[2] - rhs.0[2],
            self.0[3] + FOUR_P[3] - rhs.0[3],
            self.0[4] + FOUR_P[4] - rhs.0[4],
        ])
    }

    fn neg(self) -> Self {
        Self::ZERO.sub(self)
    }

    fn mul(self, rhs: Self) -> Self {
        let a = self.0.map(|x| x as u128);
        let b = rhs.0.map(|x| x as u128);
        let b1_19 = b[1] * 19;
        let b2_19 = b[2] * 19;
        let b3_19 = b[3] * 19;
        let b4_19 = b[4] * 19;

        let mut c0 = a[0] * b[0] + a[1] * b4_19 + a[2] * b3_19 + a[3] * b2_19 + a[4] * b1_19;
        let mut c1 = a[0] * b[1] + a[1] * b[0] + a[2] * b4_19 + a[3] * b3_19 + a[4] * b2_19;
        let mut c2 = a[0] * b[2] + a[1] * b[1] + a[2] * b[0] + a[3] * b4_19 + a[4] * b3_19;
        let mut c3 = a[0] * b[3] + a[1] * b[2] + a[2] * b[1] + a[3] * b[0] + a[4] * b4_19;
        let mut c4 = a[0] * b[4] + a[1] * b[3] + a[2] * b[2] + a[3] * b[1] + a[4] * b[0];

        c1 += c0 >> 51;
        c0 &= MASK51 as u128;
        c2 += c1 >> 51;
        c1 &= MASK51 as u128;
        c3 += c2 >> 51;
        c2 &= MASK51 as u128;
        c4 += c3 >> 51;
        c3 &= MASK51 as u128;
        c0 += (c4 >> 51) * 19;
        c4 &= MASK51 as u128;

        Self::carry([c0 as u64, c1 as u64, c2 as u64, c3 as u64, c4 as u64])
    }

    fn sqr(self) -> Self {
        self.mul(self)
    }

    fn pow_u255_bits(self, exp_limbs_le: [u64; 4]) -> Self {
        let mut res = Self::ONE;
        let mut base = self;
        for word in exp_limbs_le {
            for bit in 0..64 {
                if ((word >> bit) & 1) == 1 {
                    res = res.mul(base);
                }
                base = base.sqr();
            }
        }
        res
    }

    fn inv(self) -> Self {
        // p - 2 = 2^255 - 21
        const P_MINUS_2: [u64; 4] = [
            0xffff_ffff_ffff_ffeb,
            0xffff_ffff_ffff_ffff,
            0xffff_ffff_ffff_ffff,
            0x7fff_ffff_ffff_ffff,
        ];
        self.pow_u255_bits(P_MINUS_2)
    }

    fn pow_p_minus_5_div_8(self) -> Self {
        // (p - 5) / 8 = 2^252 - 3
        const EXP: [u64; 4] = [
            0xffff_ffff_ffff_fffd,
            0xffff_ffff_ffff_ffff,
            0xffff_ffff_ffff_ffff,
            0x0fff_ffff_ffff_ffff,
        ];
        self.pow_u255_bits(EXP)
    }

    fn sqrt_m1() -> Self {
        // 2^((p - 1) / 4) mod p, where (p - 1) / 4 = 2^253 - 5
        const EXP: [u64; 4] = [
            0xffff_ffff_ffff_fffb,
            0xffff_ffff_ffff_ffff,
            0xffff_ffff_ffff_ffff,
            0x1fff_ffff_ffff_ffff,
        ];
        Self([2, 0, 0, 0, 0]).pow_u255_bits(EXP)
    }

    fn to_bytes(self) -> [u8; 32] {
        let mut l = Self::carry(self.0).0;
        // Canonical reduction: q = 1 iff value >= 2^255 - 19.
        let mut q = (l[0] + 19) >> 51;
        q = (l[1] + q) >> 51;
        q = (l[2] + q) >> 51;
        q = (l[3] + q) >> 51;
        q = (l[4] + q) >> 51;

        l[0] += 19 * q;
        let c0 = l[0] >> 51;
        l[0] &= MASK51;
        l[1] += c0;
        let c1 = l[1] >> 51;
        l[1] &= MASK51;
        l[2] += c1;
        let c2 = l[2] >> 51;
        l[2] &= MASK51;
        l[3] += c2;
        let c3 = l[3] >> 51;
        l[3] &= MASK51;
        l[4] = (l[4] + c3) & MASK51;

        // Pack 5 * 51 = 255 bits into 32 little-endian bytes.
        let mut out = [0u8; 32];
        let mut acc: u128 = 0;
        let mut bits = 0u32;
        let mut out_idx = 0usize;
        for limb in l {
            acc |= (limb as u128) << bits;
            bits += 51;
            while bits >= 8 && out_idx < 32 {
                out[out_idx] = (acc & 0xff) as u8;
                acc >>= 8;
                bits -= 8;
                out_idx += 1;
            }
        }
        if out_idx < 32 {
            out[out_idx] = (acc & 0x7f) as u8;
        }
        out
    }

    fn from_bytes_canonical(bytes: &[u8; 32]) -> Option<(Self, u8)> {
        let sign = bytes[31] >> 7;
        let mut clean = *bytes;
        clean[31] &= 0x7f;

        let read_u64 = |off: usize| -> u64 {
            let mut b = [0u8; 8];
            let end = (off + 8).min(32);
            b[..end - off].copy_from_slice(&clean[off..end]);
            u64::from_le_bytes(b)
        };
        let l0 = read_u64(0) & MASK51;
        let l1 = (read_u64(6) >> 3) & MASK51;
        let l2 = (read_u64(12) >> 6) & MASK51;
        let l3 = (read_u64(19) >> 1) & MASK51;
        let l4 = (read_u64(25) >> 4) & MASK51;
        let fe = Self([l0, l1, l2, l3, l4]);
        if fe.to_bytes() != clean {
            return None;
        }
        Some((fe, sign))
    }
}

fn curve_d() -> Fe {
    // d = -121665 / 121666 mod p
    let num = Fe([121_665, 0, 0, 0, 0]).neg();
    let den = Fe([121_666, 0, 0, 0, 0]).inv();
    num.mul(den)
}

#[derive(Clone, Copy)]
struct ExtPoint {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

impl ExtPoint {
    const IDENTITY: Self = Self {
        x: Fe::ZERO,
        y: Fe::ONE,
        z: Fe::ONE,
        t: Fe::ZERO,
    };

    fn add(self, rhs: Self, two_d: Fe) -> Self {
        let a = self.y.sub(self.x).mul(rhs.y.sub(rhs.x));
        let b = self.y.add(self.x).mul(rhs.y.add(rhs.x));
        let c = self.t.mul(two_d).mul(rhs.t);
        let d = self.z.add(self.z).mul(rhs.z);
        let e = b.sub(a);
        let f = d.sub(c);
        let g = d.add(c);
        let h = b.add(a);
        Self {
            x: e.mul(f),
            y: g.mul(h),
            z: f.mul(g),
            t: e.mul(h),
        }
    }

    fn neg(self) -> Self {
        Self {
            x: self.x.neg(),
            y: self.y,
            z: self.z,
            t: self.t.neg(),
        }
    }

    fn scalar_mul(self, scalar_le: &[u8; 32], two_d: Fe) -> Self {
        let mut acc = Self::IDENTITY;
        let mut addend = self;
        for &byte in scalar_le {
            for bit in 0..8 {
                if ((byte >> bit) & 1) == 1 {
                    acc = acc.add(addend, two_d);
                }
                addend = addend.add(addend, two_d);
            }
        }
        acc
    }

    fn encode(self) -> [u8; 32] {
        let z_inv = self.z.inv();
        let x = self.x.mul(z_inv).to_bytes();
        let mut y = self.y.mul(z_inv).to_bytes();
        y[31] |= (x[0] & 1) << 7;
        y
    }

    fn equals(self, rhs: Self) -> bool {
        // X1 * Z2 == X2 * Z1 && Y1 * Z2 == Y2 * Z1
        let lx = self.x.mul(rhs.z).to_bytes();
        let rx = rhs.x.mul(self.z).to_bytes();
        let ly = self.y.mul(rhs.z).to_bytes();
        let ry = rhs.y.mul(self.z).to_bytes();
        lx == rx && ly == ry
    }
}

fn decompress_point(bytes: &[u8; 32], d: Fe) -> Option<ExtPoint> {
    let (y, x_sign) = Fe::from_bytes_canonical(bytes)?;
    let y2 = y.sqr();
    let u = y2.sub(Fe::ONE);
    let v = d.mul(y2).add(Fe::ONE);
    let v3 = v.sqr().mul(v);
    let v7 = v3.sqr().mul(v);
    let mut x = u.mul(v3).mul(u.mul(v7).pow_p_minus_5_div_8());

    let vx2 = v.mul(x.sqr());
    if vx2.to_bytes() == u.to_bytes() {
        // Exact root found.
    } else if vx2.to_bytes() == u.neg().to_bytes() {
        x = x.mul(Fe::sqrt_m1());
    } else {
        return None;
    }

    let x_bytes = x.to_bytes();
    if x_bytes == [0u8; 32] && x_sign == 1 {
        return None;
    }
    if (x_bytes[0] & 1) != x_sign {
        x = x.neg();
    }
    Some(ExtPoint {
        x,
        y,
        z: Fe::ONE,
        t: x.mul(y),
    })
}

fn base_point(d: Fe) -> ExtPoint {
    // y_B = 4 * 5^(-1) mod p, positive x (bit 255 = 0).
    let y = Fe([4, 0, 0, 0, 0]).mul(Fe([5, 0, 0, 0, 0]).inv());
    let yb = y.to_bytes();
    decompress_point(&yb, d).expect("Ed25519 base point is on curve")
}

// =========================================================================
// Scalar arithmetic mod L = 2^252 + 27742317777372353535851937790883648493
// =========================================================================

const ORDER_L: [u64; 5] = [
    0x5812_631a_5cf5_d3ed,
    0x14de_f9de_a2f7_9cd6,
    0x0000_0000_0000_0000,
    0x1000_0000_0000_0000,
    0x0000_0000_0000_0000,
];

fn ge_256(a: &[u64; 5], b: &[u64; 5]) -> bool {
    for i in (0..5).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

fn sub_256(a: &mut [u64; 5], b: &[u64; 5]) {
    let mut borrow = 0u64;
    for i in 0..5 {
        let (d1, b1) = a[i].overflowing_sub(b[i]);
        let (d2, b2) = d1.overflowing_sub(borrow);
        a[i] = d2;
        borrow = (b1 as u64) + (b2 as u64);
    }
}

fn is_canonical_scalar(s: &[u8; 32]) -> bool {
    let mut words = [0u64; 5];
    for i in 0..4 {
        words[i] = u64::from_le_bytes(s[i * 8..i * 8 + 8].try_into().unwrap());
    }
    !ge_256(&words, &ORDER_L)
}

fn reduce_mod_l(wide_le: &[u8]) -> [u8; 32] {
    let mut rem = [0u64; 5];
    for &byte in wide_le.iter().rev() {
        for bit in (0..8).rev() {
            // rem = (rem << 1) | bit
            let mut carry = ((byte >> bit) & 1) as u64;
            for w in &mut rem {
                let next_carry = *w >> 63;
                *w = (*w << 1) | carry;
                carry = next_carry;
            }
            if ge_256(&rem, &ORDER_L) {
                sub_256(&mut rem, &ORDER_L);
            }
        }
    }
    let mut out = [0u8; 32];
    for i in 0..4 {
        out[i * 8..i * 8 + 8].copy_from_slice(&rem[i].to_le_bytes());
    }
    out
}

fn mul_add_mod_l(a: &[u8; 32], b: &[u8; 32], c: &[u8; 32]) -> [u8; 32] {
    let mut prod = [0u8; 64];
    for i in 0..32 {
        let mut carry = 0u16;
        for j in 0..32 {
            let v = (prod[i + j] as u16) + (a[i] as u16) * (b[j] as u16) + carry;
            prod[i + j] = (v & 0xff) as u8;
            carry = v >> 8;
        }
        prod[i + 32] = (carry & 0xff) as u8;
    }
    let mut carry = 0u16;
    for i in 0..32 {
        let v = (prod[i] as u16) + (c[i] as u16) + carry;
        prod[i] = (v & 0xff) as u8;
        carry = v >> 8;
    }
    for b_out in &mut prod[32..64] {
        let v = (*b_out as u16) + carry;
        *b_out = (v & 0xff) as u8;
        carry = v >> 8;
    }
    reduce_mod_l(&prod)
}

/// Derives the 32-byte RFC 8032 Ed25519 public key from a 32-byte secret seed.
pub fn ed25519_pubkey_from_seed(seed: &[u8; 32]) -> [u8; 32] {
    let h = sha512(seed);
    let mut a = [0u8; 32];
    a.copy_from_slice(&h[0..32]);
    a[0] &= 248;
    a[31] &= 127;
    a[31] |= 64;

    let d = curve_d();
    let two_d = d.add(d);
    let b = base_point(d);
    b.scalar_mul(&a, two_d).encode()
}

/// Produces a deterministic 64-byte RFC 8032 Ed25519 signature over `msg`.
pub fn ed25519_sign(seed: &[u8; 32], msg: &[u8]) -> [u8; 64] {
    let h = sha512(seed);
    let mut a = [0u8; 32];
    a.copy_from_slice(&h[0..32]);
    a[0] &= 248;
    a[31] &= 127;
    a[31] |= 64;

    let d = curve_d();
    let two_d = d.add(d);
    let b = base_point(d);
    let pubkey = b.scalar_mul(&a, two_d).encode();

    let mut r_hash = Sha512::new();
    r_hash.update(&h[32..64]);
    r_hash.update(msg);
    let r_scalar = reduce_mod_l(&r_hash.finish());
    let r_bytes = b.scalar_mul(&r_scalar, two_d).encode();

    let mut k_hash = Sha512::new();
    k_hash.update(&r_bytes);
    k_hash.update(&pubkey);
    k_hash.update(msg);
    let k_scalar = reduce_mod_l(&k_hash.finish());

    let s_scalar = mul_add_mod_l(&k_scalar, &a, &r_scalar);
    let mut sig = [0u8; 64];
    sig[0..32].copy_from_slice(&r_bytes);
    sig[32..64].copy_from_slice(&s_scalar);
    sig
}

/// Strictly verifies a 64-byte RFC 8032 Ed25519 signature against `pubkey` and `msg`.
/// Enforces canonical `S < L`, canonical point encoding, and `[8](S*B - R - k*A) == O`.
pub fn ed25519_verify(pubkey: &[u8; 32], msg: &[u8], sig: &[u8; 64]) -> bool {
    let r_bytes: [u8; 32] = sig[0..32].try_into().unwrap();
    let s_bytes: [u8; 32] = sig[32..64].try_into().unwrap();
    if !is_canonical_scalar(&s_bytes) {
        return false;
    }

    let d = curve_d();
    let two_d = d.add(d);
    let Some(a_pt) = decompress_point(pubkey, d) else {
        return false;
    };
    let Some(r_pt) = decompress_point(&r_bytes, d) else {
        return false;
    };

    let mut k_hash = Sha512::new();
    k_hash.update(&r_bytes);
    k_hash.update(pubkey);
    k_hash.update(msg);
    let k_scalar = reduce_mod_l(&k_hash.finish());

    let b = base_point(d);
    let sb = b.scalar_mul(&s_bytes, two_d);
    let ka = a_pt.scalar_mul(&k_scalar, two_d);
    let diff = sb.add(r_pt.neg(), two_d).add(ka.neg(), two_d);

    // Cofactor-checked verification `[8](S*B - R - k*A) == O` per RFC 8032 §5.1.7.
    let d2 = diff.add(diff, two_d);
    let d4 = d2.add(d2, two_d);
    let d8 = d4.add(d4, two_d);
    d8.equals(ExtPoint::IDENTITY)
}
