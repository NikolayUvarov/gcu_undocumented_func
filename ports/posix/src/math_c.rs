//! Pure safe Rust IEEE-754 `<math.h>` implementation (650-DEV-0002 Phase A).
//! Zero C code, zero external dependencies; host-tested in `tests/posix_host.rs`.

use core::f64::consts::{FRAC_PI_2, LN_10, LN_2, PI};
use core::ffi::{c_int, c_long, c_longlong};

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn fabs(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & !(1u64 << 63))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn fabsf(x: f32) -> f32 {
    f32::from_bits(x.to_bits() & !(1u32 << 31))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn copysign(x: f64, y: f64) -> f64 {
    f64::from_bits((x.to_bits() & !(1u64 << 63)) | (y.to_bits() & (1u64 << 63)))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn copysignf(x: f32, y: f32) -> f32 {
    f32::from_bits((x.to_bits() & !(1u32 << 31)) | (y.to_bits() & (1u32 << 31)))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn trunc(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1023;
    if exp < 0 {
        return copysign(0.0, x);
    }
    if exp >= 52 {
        return x;
    }
    let mask = !((1u64 << (52 - exp)) - 1);
    f64::from_bits(bits & mask)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn truncf(x: f32) -> f32 {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000;
    let raw_exp = ((bits >> 23) & 0xFF) as i32;
    if raw_exp == 0xFF {
        return x;
    }
    let exp = raw_exp - 127;
    if exp < 0 {
        return f32::from_bits(sign);
    }
    if exp >= 23 {
        return x;
    }
    let frac_mask = (1u32 << (23 - exp)) - 1;
    f32::from_bits(bits & !frac_mask)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn floor(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    let t = trunc(x);
    if x < t { t - 1.0 } else { t }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn floorf(x: f32) -> f32 {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000;
    let raw_exp = ((bits >> 23) & 0xFF) as i32;
    if raw_exp == 0xFF || (bits & 0x7FFF_FFFF) == 0 {
        return x;
    }
    let exp = raw_exp - 127;
    if exp < 0 {
        return if sign != 0 { f32::from_bits(0xBF80_0000) } else { f32::from_bits(0) };
    }
    if exp >= 23 {
        return x;
    }
    let lsb = 1u32 << (23 - exp);
    let frac_mask = lsb - 1;
    let mut u = bits & !frac_mask;
    if sign != 0 && (bits & frac_mask) != 0 {
        u = u.wrapping_add(lsb);
    }
    f32::from_bits(u)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn ceil(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    let t = trunc(x);
    if x > t { t + 1.0 } else { t }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn ceilf(x: f32) -> f32 {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000;
    let raw_exp = ((bits >> 23) & 0xFF) as i32;
    if raw_exp == 0xFF || (bits & 0x7FFF_FFFF) == 0 {
        return x;
    }
    let exp = raw_exp - 127;
    if exp < 0 {
        return if sign == 0 { f32::from_bits(0x3F80_0000) } else { f32::from_bits(0x8000_0000) };
    }
    if exp >= 23 {
        return x;
    }
    let lsb = 1u32 << (23 - exp);
    let frac_mask = lsb - 1;
    let mut u = bits & !frac_mask;
    if sign == 0 && (bits & frac_mask) != 0 {
        u = u.wrapping_add(lsb);
    }
    f32::from_bits(u)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn round(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    let t = trunc(x);
    let rem = x - t;
    if rem >= 0.5 {
        t + 1.0
    } else if rem <= -0.5 {
        t - 1.0
    } else {
        t
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn fmod(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() || x.is_infinite() || y == 0.0 {
        return f64::NAN;
    }
    if y.is_infinite() {
        return x;
    }
    x - trunc(x / y) * y
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn ldexp(mut x: f64, mut exp: c_int) -> f64 {
    if x == 0.0 || x.is_nan() || x.is_infinite() || exp == 0 {
        return x;
    }
    while exp > 1023 {
        x *= f64::from_bits(0x7FE0_0000_0000_0000); // 2^1023
        exp -= 1023;
        if x.is_infinite() {
            return x;
        }
    }
    while exp < -1022 {
        x *= f64::from_bits(0x0010_0000_0000_0000); // 2^-1022
        exp += 1022;
        if x == 0.0 {
            return x;
        }
    }
    let scale = f64::from_bits(((exp + 1023) as u64) << 52);
    x * scale
}

pub fn frexp_pure(mut x: f64) -> (f64, c_int) {
    let bits = x.to_bits();
    let raw_exp = ((bits >> 52) & 0x7FF) as i32;
    if raw_exp == 0x7FF || fabs(x) == 0.0 {
        return (x, 0);
    }
    let mut bias_adj = 0i32;
    if raw_exp == 0 {
        x *= f64::from_bits((1023 + 64) << 52);
        bias_adj = -64;
    }
    let b = x.to_bits();
    let e = ((b >> 52) & 0x7FF) as i32 - 1022 + bias_adj;
    let mant = f64::from_bits((b & 0x800F_FFFF_FFFF_FFFF) | (1022u64 << 52));
    (mant, e)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn frexp(x: f64, exp_out: Option<&mut c_int>) -> f64 {
    let (m, e) = frexp_pure(x);
    if let Some(slot) = exp_out {
        *slot = e;
    }
    m
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn sqrt(x: f64) -> f64 {
    if x < 0.0 || x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 || x.is_infinite() {
        return x;
    }
    let (m, e) = frexp_pure(x);
    let mut g = ldexp(0.41731 + 0.59016 * m, e / 2);
    if e & 1 != 0 {
        g *= core::f64::consts::SQRT_2;
    }
    // Six Newton-Raphson iterations give full 53-bit IEEE-754 precision.
    for _ in 0..6 {
        g = 0.5 * (g + x / g);
    }
    g
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn sqrtf(x: f32) -> f32 {
    sqrt(f64::from(x)) as f32
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn hypot(x: f64, y: f64) -> f64 {
    let ax = fabs(x);
    let ay = fabs(y);
    let hi = if ax > ay { ax } else { ay };
    let lo = if ax > ay { ay } else { ax };
    if hi == 0.0 {
        return 0.0;
    }
    let r = lo / hi;
    hi * sqrt(1.0 + r * r)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -745.133_219_101_941 {
        return 0.0;
    }
    let k = round(x / LN_2) as i32;
    let r = x - f64::from(k) * LN_2;
    // Taylor series on |r| <= ln(2)/2 (~0.3466) to 14 terms reaches < 1 ULP.
    let mut term = 1.0f64;
    let mut sum = 1.0f64;
    for i in 1..=14 {
        term *= r / f64::from(i);
        sum += term;
    }
    ldexp(sum, k)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn log(x: f64) -> f64 {
    if x < 0.0 || x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return f64::INFINITY;
    }
    let (mut m, mut e) = frexp_pure(x);
    if m < core::f64::consts::FRAC_1_SQRT_2 {
        m *= 2.0;
        e -= 1;
    }
    // Now m in [sqrt(1/2), sqrt(2)], so |z| = |(m - 1)/(m + 1)| <= 0.1716.
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    let mut pow_z = z;
    let mut sum = z;
    for k in 1..=11 {
        pow_z *= z2;
        sum += pow_z / f64::from(2 * k + 1);
    }
    f64::from(e) * LN_2 + 2.0 * sum
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn log2(x: f64) -> f64 {
    log(x) / LN_2
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn log10(x: f64) -> f64 {
    log(x) / LN_10
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn pow(base: f64, exponent: f64) -> f64 {
    if exponent == 0.0 {
        return 1.0;
    }
    if base.is_nan() || exponent.is_nan() {
        return f64::NAN;
    }
    if base == 1.0 {
        return 1.0;
    }
    if base == 0.0 {
        return if exponent > 0.0 { 0.0 } else { f64::INFINITY };
    }
    if base < 0.0 {
        let ei = trunc(exponent);
        if ei != exponent {
            return f64::NAN;
        }
        let mag = exp(exponent * log(-base));
        return if (ei as i64) & 1 != 0 { -mag } else { mag };
    }
    exp(exponent * log(base))
}

fn reduce_angle(x: f64) -> (f64, i32) {
    let q = round(x / FRAC_PI_2);
    let r = x - q * FRAC_PI_2;
    let quad = (q as i64).rem_euclid(4) as i32;
    (r, quad)
}

fn sin_small(r: f64) -> f64 {
    let r2 = r * r;
    let mut term = r;
    let mut sum = r;
    for k in 1..=8 {
        term *= -r2 / f64::from((2 * k) * (2 * k + 1));
        sum += term;
    }
    sum
}

fn cos_small(r: f64) -> f64 {
    let r2 = r * r;
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..=8 {
        term *= -r2 / f64::from((2 * k - 1) * (2 * k));
        sum += term;
    }
    sum
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn sin(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return f64::NAN;
    }
    let (r, quad) = reduce_angle(x);
    match quad {
        0 => sin_small(r),
        1 => cos_small(r),
        2 => -sin_small(r),
        _ => -cos_small(r),
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn cos(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return f64::NAN;
    }
    let (r, quad) = reduce_angle(x);
    match quad {
        0 => cos_small(r),
        1 => -sin_small(r),
        2 => -cos_small(r),
        _ => sin_small(r),
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn tan(x: f64) -> f64 {
    sin(x) / cos(x)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x.is_infinite() {
        return copysign(FRAC_PI_2, x);
    }
    let neg = x < 0.0;
    let mut a = fabs(x);
    let inv = a > 1.0;
    if inv {
        a = 1.0 / a;
    }
    // Half-angle reduction so |a| <= tan(pi/12) ~ 0.2679.
    let shifted = a > 0.267_949_192_431_122_7;
    if shifted {
        let sqrt3 = 1.732_050_807_568_877_2;
        a = (a * sqrt3 - 1.0) / (sqrt3 + a);
    }
    let a2 = a * a;
    let mut pow_a = a;
    let mut sum = a;
    for k in 1..=11 {
        pow_a *= -a2;
        sum += pow_a / f64::from(2 * k + 1);
    }
    if shifted {
        sum += PI / 6.0;
    }
    if inv {
        sum = FRAC_PI_2 - sum;
    }
    if neg { -sum } else { sum }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn atan2(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if x > 0.0 {
        atan(y / x)
    } else if x < 0.0 && y >= 0.0 {
        atan(y / x) + PI
    } else if x < 0.0 && y < 0.0 {
        atan(y / x) - PI
    } else if x == 0.0 && y > 0.0 {
        FRAC_PI_2
    } else if x == 0.0 && y < 0.0 {
        -FRAC_PI_2
    } else {
        copysign(0.0, y)
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn roundf(x: f32) -> f32 {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000;
    let raw_exp = ((bits >> 23) & 0xFF) as i32;
    if raw_exp == 0xFF || (bits & 0x7FFF_FFFF) == 0 {
        return x;
    }
    let exp = raw_exp - 127;
    if exp < -1 {
        return f32::from_bits(sign);
    }
    if exp == -1 {
        return f32::from_bits(sign | 0x3F80_0000);
    }
    if exp >= 23 {
        return x;
    }
    let half = 1u32 << (22 - exp);
    let frac_mask = (1u32 << (23 - exp)) - 1;
    f32::from_bits(bits.wrapping_add(half) & !frac_mask)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn rint(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let t = trunc(x);
    let diff = fabs(x - t);
    if diff > 0.5 {
        t + copysign(1.0, x)
    } else if diff < 0.5 {
        t
    } else {
        let even_check = trunc(t * 0.5) * 2.0;
        if fabs(t - even_check) < 0.25 { t } else { t + copysign(1.0, x) }
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn rintf(x: f32) -> f32 {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000;
    let raw_exp = ((bits >> 23) & 0xFF) as i32;
    if raw_exp == 0xFF || (bits & 0x7FFF_FFFF) == 0 {
        return x;
    }
    let exp = raw_exp - 127;
    if exp < -1 {
        return f32::from_bits(sign);
    }
    if exp == -1 {
        return if (bits & 0x007F_FFFF) == 0 {
            f32::from_bits(sign)
        } else {
            f32::from_bits(sign | 0x3F80_0000)
        };
    }
    if exp >= 23 {
        return x;
    }
    let lsb = 1u32 << (23 - exp);
    let half = lsb >> 1;
    let frac_mask = lsb - 1;
    let frac = bits & frac_mask;
    let mut u = bits & !frac_mask;
    let is_odd = if exp == 0 { true } else { (u & lsb) != 0 };
    if frac > half || (frac == half && is_odd) {
        u = u.wrapping_add(lsb);
    }
    f32::from_bits(u)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn nearbyint(x: f64) -> f64 {
    rint(x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn nearbyintf(x: f32) -> f32 {
    rintf(x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fmodf(x: f32, y: f32) -> f32 {
    fmod(f64::from(x), f64::from(y)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn ldexpf(x: f32, exp_val: c_int) -> f32 {
    ldexp(f64::from(x), exp_val) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn scalbn(x: f64, n: c_int) -> f64 {
    ldexp(x, n)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn scalbnf(x: f32, n: c_int) -> f32 {
    ldexpf(x, n)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn frexpf(x: f32, exp_out: Option<&mut c_int>) -> f32 {
    frexp(f64::from(x), exp_out) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fma(x: f64, y: f64, z: f64) -> f64 {
    x * y + z
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fmaf(x: f32, y: f32, z: f32) -> f32 {
    (f64::from(x) * f64::from(y) + f64::from(z)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn hypotf(x: f32, y: f32) -> f32 {
    hypot(f64::from(x), f64::from(y)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn cbrt(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let ax = fabs(x);
    let mut y = exp(log(ax) / 3.0);
    for _ in 0..3 {
        y = (2.0 * y + ax / (y * y)) / 3.0;
    }
    copysign(y, x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn cbrtf(x: f32) -> f32 {
    cbrt(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn expf(x: f32) -> f32 {
    exp(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn exp2(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    exp(x * LN_2)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn exp2f(x: f32) -> f32 {
    exp2(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn expm1(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if fabs(x) < 1e-5 {
        let x2 = x * x;
        let x3 = x2 * x;
        x + 0.5 * x2 + (x3 / 6.0) + (x2 * x2 / 24.0)
    } else {
        exp(x) - 1.0
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn expm1f(x: f32) -> f32 {
    expm1(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn logf(x: f32) -> f32 {
    log(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn log2f(x: f32) -> f32 {
    log2(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn log10f(x: f32) -> f32 {
    log10(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn log1p(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x < -1.0 {
        return f64::NAN;
    }
    if x == -1.0 {
        return f64::NEG_INFINITY;
    }
    if fabs(x) < 1e-4 {
        let x2 = x * x;
        let x3 = x2 * x;
        x - 0.5 * x2 + (x3 / 3.0) - (x2 * x2 * 0.25)
    } else {
        log(1.0 + x)
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn log1pf(x: f32) -> f32 {
    log1p(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn powf(x: f32, y: f32) -> f32 {
    pow(f64::from(x), f64::from(y)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn sinf(x: f32) -> f32 {
    sin(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn cosf(x: f32) -> f32 {
    cos(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn tanf(x: f32) -> f32 {
    tan(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn atanf(x: f32) -> f32 {
    atan(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn atan2f(y: f32, x: f32) -> f32 {
    atan2(f64::from(y), f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn asin(x: f64) -> f64 {
    if x.is_nan() || fabs(x) > 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        return FRAC_PI_2;
    }
    if x == -1.0 {
        return -FRAC_PI_2;
    }
    atan2(x, sqrt(1.0 - x * x))
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn asinf(x: f32) -> f32 {
    asin(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn acos(x: f64) -> f64 {
    if x.is_nan() || fabs(x) > 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    if x == -1.0 {
        return PI;
    }
    atan2(sqrt(1.0 - x * x), x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn acosf(x: f32) -> f32 {
    acos(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn sinh(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    if fabs(x) < 1e-4 {
        x + (x * x * x) / 6.0
    } else if fabs(x) < 22.0 {
        let ex = expm1(fabs(x));
        let mag = 0.5 * (ex + ex / (ex + 1.0));
        copysign(mag, x)
    } else {
        copysign(0.5 * exp(fabs(x)), x)
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn sinhf(x: f32) -> f32 {
    sinh(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn cosh(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    let ax = fabs(x);
    if ax < 22.0 {
        let e = exp(ax);
        0.5 * (e + 1.0 / e)
    } else {
        0.5 * exp(ax)
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn coshf(x: f32) -> f32 {
    cosh(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn tanh(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    let ax = fabs(x);
    if ax > 22.0 {
        return copysign(1.0, x);
    }
    let e2 = expm1(2.0 * ax);
    copysign(e2 / (e2 + 2.0), x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn tanhf(x: f32) -> f32 {
    tanh(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn asinh(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    let ax = fabs(x);
    let mag = if ax < 1e-4 {
        ax
    } else if ax > 1e10 {
        log(ax) + LN_2
    } else {
        log1p(ax + (ax * ax) / (1.0 + sqrt(1.0 + ax * ax)))
    };
    copysign(mag, x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn asinhf(x: f32) -> f32 {
    asinh(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn acosh(x: f64) -> f64 {
    if x.is_nan() || x < 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    if x > 1e10 {
        log(x) + LN_2
    } else {
        log(x + sqrt((x - 1.0) * (x + 1.0)))
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn acoshf(x: f32) -> f32 {
    acosh(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn atanh(x: f64) -> f64 {
    if x.is_nan() || fabs(x) > 1.0 {
        return f64::NAN;
    }
    if fabs(x) == 1.0 {
        return copysign(f64::INFINITY, x);
    }
    let ax = fabs(x);
    copysign(0.5 * log1p((2.0 * ax) / (1.0 - ax)), x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn atanhf(x: f32) -> f32 {
    atanh(f64::from(x)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub unsafe extern "C" fn sincos(x: f64, sin_out: *mut f64, cos_out: *mut f64) {
    if !sin_out.is_null() {
        *sin_out = sin(x);
    }
    if !cos_out.is_null() {
        *cos_out = cos(x);
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub unsafe extern "C" fn sincosf(x: f32, sin_out: *mut f32, cos_out: *mut f32) {
    if !sin_out.is_null() {
        *sin_out = sinf(x);
    }
    if !cos_out.is_null() {
        *cos_out = cosf(x);
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fmin(x: f64, y: f64) -> f64 {
    if x.is_nan() { y } else if y.is_nan() { x } else if x < y { x } else { y }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fminf(x: f32, y: f32) -> f32 {
    fmin(f64::from(x), f64::from(y)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fmax(x: f64, y: f64) -> f64 {
    if x.is_nan() { y } else if y.is_nan() { x } else if x > y { x } else { y }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fmaxf(x: f32, y: f32) -> f32 {
    fmax(f64::from(x), f64::from(y)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn lround(x: f64) -> c_long {
    round(x) as c_long
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn lroundf(x: f32) -> c_long {
    round(f64::from(x)) as c_long
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn llround(x: f64) -> c_longlong {
    round(x) as c_longlong
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn llroundf(x: f32) -> c_longlong {
    round(f64::from(x)) as c_longlong
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn lrint(x: f64) -> c_long {
    rint(x) as c_long
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn lrintf(x: f32) -> c_long {
    rint(f64::from(x)) as c_long
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn llrint(x: f64) -> c_longlong {
    rint(x) as c_longlong
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn llrintf(x: f32) -> c_longlong {
    rint(f64::from(x)) as c_longlong
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub unsafe extern "C" fn modf(x: f64, iptr: *mut f64) -> f64 {
    if x.is_nan() {
        if !iptr.is_null() {
            *iptr = x;
        }
        return x;
    }
    if x.is_infinite() {
        if !iptr.is_null() {
            *iptr = x;
        }
        return copysign(0.0, x);
    }
    let i = trunc(x);
    if !iptr.is_null() {
        *iptr = i;
    }
    copysign(x - i, x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub unsafe extern "C" fn modff(x: f32, iptr: *mut f32) -> f32 {
    if x.is_nan() {
        if !iptr.is_null() {
            *iptr = x;
        }
        return x;
    }
    if x.is_infinite() {
        if !iptr.is_null() {
            *iptr = x;
        }
        return copysignf(0.0, x);
    }
    let i = truncf(x);
    if !iptr.is_null() {
        *iptr = i;
    }
    copysignf(x - i, x)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fdim(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        f64::NAN
    } else if x > y {
        x - y
    } else {
        0.0
    }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn fdimf(x: f32, y: f32) -> f32 {
    fdim(f64::from(x), f64::from(y)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn remainder(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() || x.is_infinite() || y == 0.0 {
        return f64::NAN;
    }
    if y.is_infinite() {
        return x;
    }
    let ay = fabs(y);
    let two_ay = 2.0 * ay;
    let r = if two_ay.is_finite() { fmod(x, two_ay) } else { x };
    let res = r - rint(r / y) * y;
    if res == 0.0 { copysign(0.0, x) } else { res }
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn remainderf(x: f32, y: f32) -> f32 {
    remainder(f64::from(x), f64::from(y)) as f32
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn nextafter(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    if x == y {
        return y;
    }
    if x == 0.0 {
        return copysign(f64::from_bits(1), y);
    }
    let ux = x.to_bits();
    let next_bits = if (x > 0.0) == (y > x) { ux + 1 } else { ux - 1 };
    f64::from_bits(next_bits)
}

#[cfg_attr(any(target_os = "none", target_os = "mind"), no_mangle)]
pub extern "C" fn nextafterf(x: f32, y: f32) -> f32 {
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    if x == y {
        return y;
    }
    if x == 0.0 {
        return copysignf(f32::from_bits(1), y);
    }
    let ux = x.to_bits();
    let next_bits = if (x > 0.0) == (y > x) { ux + 1 } else { ux - 1 };
    f32::from_bits(next_bits)
}
