//! Pure safe Rust IEEE-754 `<math.h>` implementation (650-DEV-0002 Phase A).
//! Zero C code, zero external dependencies; host-tested in `tests/posix_host.rs`.

use core::f64::consts::{FRAC_PI_2, LN_10, LN_2, PI};
use core::ffi::c_int;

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

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn truncf(x: f32) -> f32 {
    trunc(f64::from(x)) as f32
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn floor(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    let t = trunc(x);
    if x < t { t - 1.0 } else { t }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn floorf(x: f32) -> f32 {
    floor(f64::from(x)) as f32
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn ceil(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return x;
    }
    let t = trunc(x);
    if x > t { t + 1.0 } else { t }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn ceilf(x: f32) -> f32 {
    ceil(f64::from(x)) as f32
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
