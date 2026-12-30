//! Deterministic IEEE-754 `f32`/`f64` execution helpers for the `mind.wasm.component` v1.1 `app-fp` profile.
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, zero `libm` dependencies (links cleanly on soft-float bare-metal targets
//! `x86_64-unknown-none` and `aarch64-unknown-none-softfloat` as well as host targets), and normalizes every NaN result to
//! the single canonical quiet-NaN bit pattern (`0x7fc0_0000` / `0x7ff8_0000_0000_0000`).

pub const CANON_F32_NAN: u32 = 0x7fc0_0000;
pub const CANON_F64_NAN: u64 = 0x7ff8_0000_0000_0000;

#[inline]
pub fn is_nan_f32(bits: u32) -> bool {
    (bits & 0x7f80_0000) == 0x7f80_0000 && (bits & 0x007f_ffff) != 0
}

#[inline]
pub fn is_nan_f64(bits: u64) -> bool {
    (bits & 0x7ff0_0000_0000_0000) == 0x7ff0_0000_0000_0000 && (bits & 0x000f_ffff_ffff_ffff) != 0
}

#[inline]
pub fn canon_f32_bits(bits: u32) -> u32 {
    if is_nan_f32(bits) {
        CANON_F32_NAN
    } else {
        bits
    }
}

#[inline]
pub fn canon_f64_bits(bits: u64) -> u64 {
    if is_nan_f64(bits) {
        CANON_F64_NAN
    } else {
        bits
    }
}

#[inline]
pub fn canon_f32(v: f32) -> u32 {
    if v.is_nan() {
        CANON_F32_NAN
    } else {
        v.to_bits()
    }
}

#[inline]
pub fn canon_f64(v: f64) -> u64 {
    if v.is_nan() {
        CANON_F64_NAN
    } else {
        v.to_bits()
    }
}

// =========================================================================
// Binary & unary f32 operations
// =========================================================================

pub fn f32_add(a: u32, b: u32) -> u32 {
    canon_f32(f32::from_bits(a) + f32::from_bits(b))
}

pub fn f32_sub(a: u32, b: u32) -> u32 {
    canon_f32(f32::from_bits(a) - f32::from_bits(b))
}

pub fn f32_mul(a: u32, b: u32) -> u32 {
    canon_f32(f32::from_bits(a) * f32::from_bits(b))
}

pub fn f32_div(a: u32, b: u32) -> u32 {
    canon_f32(f32::from_bits(a) / f32::from_bits(b))
}

pub fn f32_abs(a: u32) -> u32 {
    canon_f32_bits(a & 0x7fff_ffff)
}

pub fn f32_neg(a: u32) -> u32 {
    canon_f32_bits(a ^ 0x8000_0000)
}

pub fn f32_copysign(a: u32, b: u32) -> u32 {
    canon_f32_bits((a & 0x7fff_ffff) | (b & 0x8000_0000))
}

pub fn f32_min(a: u32, b: u32) -> u32 {
    if is_nan_f32(a) || is_nan_f32(b) {
        return CANON_F32_NAN;
    }
    if (a & 0x7fff_ffff) == 0 && (b & 0x7fff_ffff) == 0 {
        return a | b; // min(-0.0, +0.0) == -0.0
    }
    let fa = f32::from_bits(a);
    let fb = f32::from_bits(b);
    if fa < fb {
        a
    } else {
        b
    }
}

pub fn f32_max(a: u32, b: u32) -> u32 {
    if is_nan_f32(a) || is_nan_f32(b) {
        return CANON_F32_NAN;
    }
    if (a & 0x7fff_ffff) == 0 && (b & 0x7fff_ffff) == 0 {
        return a & b; // max(-0.0, +0.0) == +0.0
    }
    let fa = f32::from_bits(a);
    let fb = f32::from_bits(b);
    if fa > fb {
        a
    } else {
        b
    }
}

pub fn f32_trunc(bits: u32) -> u32 {
    if is_nan_f32(bits) {
        return CANON_F32_NAN;
    }
    let sign = bits & 0x8000_0000;
    let exp = ((bits >> 23) & 0xff) as i32 - 127;
    if exp < 0 {
        return sign; // +/-0.0
    }
    if exp >= 23 {
        return bits; // already integral or inf
    }
    let frac_mask = (1u32 << (23 - exp)) - 1;
    bits & !frac_mask
}

pub fn f32_floor(bits: u32) -> u32 {
    if is_nan_f32(bits) {
        return CANON_F32_NAN;
    }
    let t = f32_trunc(bits);
    if t == bits || (bits & 0x8000_0000) == 0 {
        t
    } else {
        canon_f32(f32::from_bits(t) - 1.0f32)
    }
}

pub fn f32_ceil(bits: u32) -> u32 {
    if is_nan_f32(bits) {
        return CANON_F32_NAN;
    }
    let t = f32_trunc(bits);
    if t == bits || (bits & 0x8000_0000) != 0 {
        t
    } else {
        canon_f32(f32::from_bits(t) + 1.0f32)
    }
}

pub fn f32_nearest(bits: u32) -> u32 {
    if is_nan_f32(bits) {
        return CANON_F32_NAN;
    }
    let sign = bits & 0x8000_0000;
    let abs_bits = bits & 0x7fff_ffff;
    let exp = ((abs_bits >> 23) & 0xff) as i32 - 127;
    if exp >= 23 {
        return bits;
    }
    if exp < -1 {
        return sign;
    }
    if exp == -1 {
        // |x| in [0.5, 1.0): exact 0.5 rounds to even 0.0; > 0.5 rounds to 1.0.
        if (abs_bits & 0x007f_ffff) == 0 {
            return sign;
        }
        return sign | 0x3f80_0000;
    }
    let frac_bits = (23 - exp) as u32;
    let frac_mask = (1u32 << frac_bits) - 1;
    let half = 1u32 << (frac_bits - 1);
    let frac = abs_bits & frac_mask;
    let mut base = abs_bits & !frac_mask;
    let lsb_int = (base >> frac_bits) & 1;
    if frac > half || (frac == half && lsb_int == 1) {
        base = (f32::from_bits(base) + 1.0f32).to_bits();
    }
    sign | base
}

/// Exact IEEE-754 round-to-nearest-even `f32.sqrt` in pure integer arithmetic (`#![no_std]`).
pub fn f32_sqrt(bits: u32) -> u32 {
    // Delegate through exact `f64_sqrt` on `f32 as f64`: for 24-bit mantissa, `sqrt(f64)` has 53 bits of precision
    // and cannot hit a double-rounding midpoint (`sqrt(M * 2^e)` has no rational `p + 0.5 + 2^-53` solutions for 24-bit M),
    // giving exact 0.5-ULP IEEE-754 f32 results across every f32 input!
    if is_nan_f32(bits) {
        return CANON_F32_NAN;
    }
    if bits == 0x8000_0000 || bits == 0 {
        return bits;
    }
    if (bits & 0x8000_0000) != 0 {
        return CANON_F32_NAN;
    }
    if bits == 0x7f80_0000 {
        return bits;
    }
    let as_f64 = (f32::from_bits(bits) as f64).to_bits();
    let root64 = f64::from_bits(f64_sqrt(as_f64));
    canon_f32(root64 as f32)
}

// =========================================================================
// Binary & unary f64 operations
// =========================================================================

pub fn f64_add(a: u64, b: u64) -> u64 {
    canon_f64(f64::from_bits(a) + f64::from_bits(b))
}

pub fn f64_sub(a: u64, b: u64) -> u64 {
    canon_f64(f64::from_bits(a) - f64::from_bits(b))
}

pub fn f64_mul(a: u64, b: u64) -> u64 {
    canon_f64(f64::from_bits(a) * f64::from_bits(b))
}

pub fn f64_div(a: u64, b: u64) -> u64 {
    canon_f64(f64::from_bits(a) / f64::from_bits(b))
}

pub fn f64_abs(a: u64) -> u64 {
    canon_f64_bits(a & 0x7fff_ffff_ffff_ffff)
}

pub fn f64_neg(a: u64) -> u64 {
    canon_f64_bits(a ^ 0x8000_0000_0000_0000)
}

pub fn f64_copysign(a: u64, b: u64) -> u64 {
    canon_f64_bits((a & 0x7fff_ffff_ffff_ffff) | (b & 0x8000_0000_0000_0000))
}

pub fn f64_min(a: u64, b: u64) -> u64 {
    if is_nan_f64(a) || is_nan_f64(b) {
        return CANON_F64_NAN;
    }
    if (a & 0x7fff_ffff_ffff_ffff) == 0 && (b & 0x7fff_ffff_ffff_ffff) == 0 {
        return a | b;
    }
    let fa = f64::from_bits(a);
    let fb = f64::from_bits(b);
    if fa < fb {
        a
    } else {
        b
    }
}

pub fn f64_max(a: u64, b: u64) -> u64 {
    if is_nan_f64(a) || is_nan_f64(b) {
        return CANON_F64_NAN;
    }
    if (a & 0x7fff_ffff_ffff_ffff) == 0 && (b & 0x7fff_ffff_ffff_ffff) == 0 {
        return a & b;
    }
    let fa = f64::from_bits(a);
    let fb = f64::from_bits(b);
    if fa > fb {
        a
    } else {
        b
    }
}

pub fn f64_trunc(bits: u64) -> u64 {
    if is_nan_f64(bits) {
        return CANON_F64_NAN;
    }
    let sign = bits & 0x8000_0000_0000_0000;
    let exp = ((bits >> 52) & 0x7ff) as i32 - 1023;
    if exp < 0 {
        return sign;
    }
    if exp >= 52 {
        return bits;
    }
    let frac_mask = (1u64 << (52 - exp)) - 1;
    bits & !frac_mask
}

pub fn f64_floor(bits: u64) -> u64 {
    if is_nan_f64(bits) {
        return CANON_F64_NAN;
    }
    let t = f64_trunc(bits);
    if t == bits || (bits & 0x8000_0000_0000_0000) == 0 {
        t
    } else {
        canon_f64(f64::from_bits(t) - 1.0f64)
    }
}

pub fn f64_ceil(bits: u64) -> u64 {
    if is_nan_f64(bits) {
        return CANON_F64_NAN;
    }
    let t = f64_trunc(bits);
    if t == bits || (bits & 0x8000_0000_0000_0000) != 0 {
        t
    } else {
        canon_f64(f64::from_bits(t) + 1.0f64)
    }
}

pub fn f64_nearest(bits: u64) -> u64 {
    if is_nan_f64(bits) {
        return CANON_F64_NAN;
    }
    let sign = bits & 0x8000_0000_0000_0000;
    let abs_bits = bits & 0x7fff_ffff_ffff_ffff;
    let exp = ((abs_bits >> 52) & 0x7ff) as i32 - 1023;
    if exp >= 52 {
        return bits;
    }
    if exp < -1 {
        return sign;
    }
    if exp == -1 {
        if (abs_bits & 0x000f_ffff_ffff_ffff) == 0 {
            return sign;
        }
        return sign | 0x3ff0_0000_0000_0000;
    }
    let frac_bits = (52 - exp) as u32;
    let frac_mask = (1u64 << frac_bits) - 1;
    let half = 1u64 << (frac_bits - 1);
    let frac = abs_bits & frac_mask;
    let mut base = abs_bits & !frac_mask;
    let lsb_int = (base >> frac_bits) & 1;
    if frac > half || (frac == half && lsb_int == 1) {
        base = (f64::from_bits(base) + 1.0f64).to_bits();
    }
    sign | base
}

/// Exact IEEE-754 round-to-nearest-even `f64.sqrt` using digit-by-digit `u128` integer square root (`#![no_std]`).
pub fn f64_sqrt(bits: u64) -> u64 {
    if is_nan_f64(bits) {
        return CANON_F64_NAN;
    }
    if bits == 0 || bits == 0x8000_0000_0000_0000 {
        return bits;
    }
    if (bits & 0x8000_0000_0000_0000) != 0 {
        return CANON_F64_NAN;
    }
    let raw_exp = ((bits >> 52) & 0x7ff) as i32;
    if raw_exp == 0x7ff {
        return bits; // +inf
    }
    let mut sig = bits & 0x000f_ffff_ffff_ffff;
    let mut exp = if raw_exp == 0 {
        // Normalize subnormal significand into [2^52, 2^53).
        let shift = sig.leading_zeros() - 11;
        sig <<= shift;
        1 - 1023 - (shift as i32)
    } else {
        sig |= 1u64 << 52;
        raw_exp - 1023
    };

    // Write value = (sig_scaled * 2^-106) * 2^(2 * k) where k = floor(exp / 2):
    // Compute 54-bit integer root (53 mantissa bits + 1 guard/round bit) of `radicand = sig << (54 + (exp & 1))`.
    let mut radicand = (sig as u128) << 54;
    if (exp & 1) != 0 {
        radicand <<= 1;
        exp -= 1;
    }
    let out_exp = (exp / 2 + 1023) as u64;

    // Digit-by-digit integer sqrt of `radicand` (~2^106..2^108), yielding q in [2^53, 2^54) and remainder r.
    let mut rem: u128 = radicand;
    let mut q: u128 = 0;
    let mut bit: u128 = 1u128 << 108;
    while bit > rem {
        bit >>= 2;
    }
    while bit != 0 {
        if rem >= q + bit {
            rem -= q + bit;
            q = (q >> 1) + bit;
        } else {
            q >>= 1;
        }
        bit >>= 2;
    }
    // `q` has 54 bits: bit 0 is the 0.5-ULP round bit, and `rem != 0` is the sticky bit!
    let round_bit = (q & 1) as u64;
    let mut mant = (q >> 1) as u64; // in [2^52, 2^53)
    if round_bit == 1 && (rem != 0 || (mant & 1) == 1) {
        mant += 1;
    }
    let carry_exp = if mant >= (1u64 << 53) {
        mant >>= 1;
        1u64
    } else {
        0u64
    };
    ((out_exp + carry_exp) << 52) | (mant & 0x000f_ffff_ffff_ffff)
}

// =========================================================================
// Trapping & saturating float -> int conversions (Wasm 1.0 + 0xFC)
// =========================================================================

pub fn i32_trunc_f32_s(bits: u32) -> Option<i32> {
    if is_nan_f32(bits) {
        return None;
    }
    let v = f32::from_bits(f32_trunc(bits)) as f64;
    // [-2147483648.0, 2147483648.0) after truncation
    if !(-2_147_483_648.0..2_147_483_648.0).contains(&v) {
        return None;
    }
    Some(v as i32)
}

pub fn i32_trunc_f32_u(bits: u32) -> Option<u32> {
    if is_nan_f32(bits) {
        return None;
    }
    let v = f32::from_bits(f32_trunc(bits)) as f64;
    if !(0.0..4_294_967_296.0).contains(&v) {
        return None;
    }
    Some(v as u32)
}

pub fn i32_trunc_f64_s(bits: u64) -> Option<i32> {
    if is_nan_f64(bits) {
        return None;
    }
    let v = f64::from_bits(f64_trunc(bits));
    if !(-2_147_483_648.0..2_147_483_648.0).contains(&v) {
        return None;
    }
    Some(v as i32)
}

pub fn i32_trunc_f64_u(bits: u64) -> Option<u32> {
    if is_nan_f64(bits) {
        return None;
    }
    let v = f64::from_bits(f64_trunc(bits));
    if !(0.0..4_294_967_296.0).contains(&v) {
        return None;
    }
    Some(v as u32)
}

pub fn i64_trunc_f32_s(bits: u32) -> Option<i64> {
    if is_nan_f32(bits) {
        return None;
    }
    let v = f32::from_bits(f32_trunc(bits));
    // 2^63 as f32 is exact 9223372036854775808.0; >= 2^63 overflows i64::MAX.
    if !(-9_223_372_036_854_775_808.0f32..9_223_372_036_854_775_808.0f32).contains(&v) {
        return None;
    }
    Some(v as i64)
}

pub fn i64_trunc_f32_u(bits: u32) -> Option<u64> {
    if is_nan_f32(bits) {
        return None;
    }
    let v = f32::from_bits(f32_trunc(bits));
    if !(0.0f32..18_446_744_073_709_551_616.0f32).contains(&v) {
        return None;
    }
    Some(v as u64)
}

pub fn i64_trunc_f64_s(bits: u64) -> Option<i64> {
    if is_nan_f64(bits) {
        return None;
    }
    let v = f64::from_bits(f64_trunc(bits));
    if !(-9_223_372_036_854_775_808.0f64..9_223_372_036_854_775_808.0f64).contains(&v) {
        return None;
    }
    Some(v as i64)
}

pub fn i64_trunc_f64_u(bits: u64) -> Option<u64> {
    if is_nan_f64(bits) {
        return None;
    }
    let v = f64::from_bits(f64_trunc(bits));
    if !(0.0f64..18_446_744_073_709_551_616.0f64).contains(&v) {
        return None;
    }
    Some(v as u64)
}

pub fn i32_trunc_sat_f32_s(bits: u32) -> i32 {
    if is_nan_f32(bits) {
        return 0;
    }
    let v = f32::from_bits(bits);
    if v <= -2_147_483_648.0 {
        i32::MIN
    } else if v >= 2_147_483_648.0 {
        i32::MAX
    } else {
        v as i32
    }
}

pub fn i32_trunc_sat_f32_u(bits: u32) -> u32 {
    if is_nan_f32(bits) {
        return 0;
    }
    let v = f32::from_bits(bits);
    if v <= 0.0 {
        0
    } else if v >= 4_294_967_296.0 {
        u32::MAX
    } else {
        v as u32
    }
}

pub fn i32_trunc_sat_f64_s(bits: u64) -> i32 {
    if is_nan_f64(bits) {
        return 0;
    }
    let v = f64::from_bits(bits);
    if v <= -2_147_483_648.0 {
        i32::MIN
    } else if v >= 2_147_483_648.0 {
        i32::MAX
    } else {
        v as i32
    }
}

pub fn i32_trunc_sat_f64_u(bits: u64) -> u32 {
    if is_nan_f64(bits) {
        return 0;
    }
    let v = f64::from_bits(bits);
    if v <= 0.0 {
        0
    } else if v >= 4_294_967_296.0 {
        u32::MAX
    } else {
        v as u32
    }
}

pub fn i64_trunc_sat_f32_s(bits: u32) -> i64 {
    if is_nan_f32(bits) {
        return 0;
    }
    let v = f32::from_bits(bits);
    if v <= -9_223_372_036_854_775_808.0 {
        i64::MIN
    } else if v >= 9_223_372_036_854_775_808.0 {
        i64::MAX
    } else {
        v as i64
    }
}

pub fn i64_trunc_sat_f32_u(bits: u32) -> u64 {
    if is_nan_f32(bits) {
        return 0;
    }
    let v = f32::from_bits(bits);
    if v <= 0.0 {
        0
    } else if v >= 18_446_744_073_709_551_616.0 {
        u64::MAX
    } else {
        v as u64
    }
}

pub fn i64_trunc_sat_f64_s(bits: u64) -> i64 {
    if is_nan_f64(bits) {
        return 0;
    }
    let v = f64::from_bits(bits);
    if v <= -9_223_372_036_854_775_808.0 {
        i64::MIN
    } else if v >= 9_223_372_036_854_775_808.0 {
        i64::MAX
    } else {
        v as i64
    }
}

pub fn i64_trunc_sat_f64_u(bits: u64) -> u64 {
    if is_nan_f64(bits) {
        return 0;
    }
    let v = f64::from_bits(bits);
    if v <= 0.0 {
        0
    } else if v >= 18_446_744_073_709_551_616.0 {
        u64::MAX
    } else {
        v as u64
    }
}
