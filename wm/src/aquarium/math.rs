//! Fixed-point arithmetic for the aquarium (000-APP-0171): Q16.16 in `i32`, with tables the compiler fills. wm is built
//! for soft-float targets, where floating point is slow, and integers give the same scene on x86-64 and aarch64.

/// A number in Q16.16: `ONE` is 1.0.
pub type F = i32;
pub const ONE: F = 1 << 16;
pub const HALF: F = ONE / 2;

/// `v` in Q16.16, rounded; for constants only (`q!`), so the compiler does the floating point.
pub const fn fixed(v: f64) -> F { if v >= 0.0 { (v * 65536.0 + 0.5) as F } else { (v * 65536.0 - 0.5) as F } }

/// A Q16.16 constant, computed when compiling.
macro_rules! q { ($v:expr) => { const { $crate::aquarium::math::fixed($v) } }; }
pub(crate) use q;

#[inline]
pub fn mul(a: F, b: F) -> F { ((a as i64 * b as i64) >> 16) as F }

/// `a / b`, saturated; a division by zero gives the largest number of `a`'s sign.
#[inline]
pub fn div(a: F, b: F) -> F {
    if b == 0 { return if a >= 0 { F::MAX } else { F::MIN }; }
    (((a as i64) << 16) / b as i64).clamp(F::MIN as i64, F::MAX as i64) as F
}

pub fn clamp01(v: F) -> F { v.clamp(0, ONE) }

/// The angle (turns, 0 to 1) of something turning `freq` times a second at `t` seconds: whole turns dropped, so a
/// clock that wrapped gives the same angle.
pub fn spin(freq: F, t: F) -> F { mul(freq, t) & 0xFFFF }

/// `a` + (`b` − `a`) × `t`.
pub fn lerp(a: F, b: F, t: F) -> F { a + mul(b - a, t) }

/// 3t² − 2t³ of `t` clamped to 0..1.
pub fn smooth(t: F) -> F { let t = clamp01(t); mul(mul(t, t), 3 * ONE - 2 * t) }

/// The square root of a non-negative number (0 for a negative one).
pub fn sqrt(v: F) -> F { if v <= 0 { 0 } else { (((v as u64) << 16).isqrt()) as F } }

/// The square root of a non-negative Q32.32 product (`mul` without the shift): Q16.16.
pub fn sqrt64(v: i64) -> F { if v <= 0 { 0 } else { (v as u64).isqrt().min(F::MAX as u64) as F } }

const PI: f64 = 3.141592653589793;
const TAU: f64 = 2.0 * PI;

const fn sin_series(x: f64) -> f64 {
    let mut x = x;
    while x > PI { x -= TAU; }
    while x < -PI { x += TAU; }
    let (x2, mut term, mut sum, mut n) = (x * x, x, x, 1);
    while n < 16 { term = -term * x2 / ((2 * n) as f64 * (2 * n + 1) as f64); sum += term; n += 1; }
    sum
}

const fn sqrt_newton(v: f64) -> f64 {
    if v <= 0.0 { return 0.0; }
    let (mut r, mut i) = (if v > 1.0 { v } else { 1.0 }, 0);
    while i < 64 { r = 0.5 * (r + v / r); i += 1; }
    r
}

const fn atan_series(x: f64) -> f64 {
    // atan(x) = 2 atan(x / (1 + √(1 + x²))), twice, then the series
    let y = x / (1.0 + sqrt_newton(1.0 + x * x));
    let z = y / (1.0 + sqrt_newton(1.0 + y * y));
    let (z2, mut term, mut sum, mut n) = (z * z, z, z, 1);
    while n < 40 { term = -term * z2; sum += term / (2 * n + 1) as f64; n += 1; }
    4.0 * sum
}

const fn exp_series(x: f64) -> f64 {
    let (mut term, mut sum, mut n) = (1.0, 1.0, 1);
    while n < 60 { term = term * x / n as f64; sum += term; n += 1; }
    sum
}

// sin over one turn in 1024 steps, one more to interpolate the last.
const SINE: [F; 1025] = {
    let mut t = [0; 1025];
    let mut i = 0;
    while i <= 1024 { t[i] = fixed(sin_series(i as f64 * TAU / 1024.0)); i += 1; }
    t
};

// atan(i / 256) in turns.
const ATAN: [F; 257] = {
    let mut t = [0; 257];
    let mut i = 0;
    while i <= 256 { t[i] = fixed(atan_series(i as f64 / 256.0) / TAU); i += 1; }
    t
};

// e^(−8i / 256).
const EXP: [F; 257] = {
    let mut t = [0; 257];
    let mut i = 0;
    while i <= 256 { t[i] = fixed(1.0 / exp_series(8.0 * i as f64 / 256.0)); i += 1; }
    t
};

/// The sine of an angle in turns (`ONE` is a whole turn).
pub fn sin(turns: F) -> F {
    let a = turns as u32 & 0xFFFF;
    let (i, frac) = ((a >> 6) as usize, (a & 63) as F);
    SINE[i] + (((SINE[i + 1] - SINE[i]) * frac) >> 6)
}

pub fn cos(turns: F) -> F { sin(turns.wrapping_add(ONE / 4)) }

/// The angle of (x, y) in turns, −½ to ½.
pub fn atan2(y: F, x: F) -> F {
    if x == 0 && y == 0 { return 0; }
    let (ax, ay) = (x.unsigned_abs() as u64, y.unsigned_abs() as u64);
    let (small, big, steep) = if ay <= ax { (ay, ax, false) } else { (ax, ay, true) };
    let r = (small << 16) / big; // 0..=65536
    let (i, frac) = ((r >> 8) as usize, (r & 255) as F);
    let mut a = if i >= 256 { ATAN[256] } else { ATAN[i] + (((ATAN[i + 1] - ATAN[i]) * frac) >> 8) };
    if steep { a = ONE / 4 - a; }
    if x < 0 { a = ONE / 2 - a; }
    if y < 0 { -a } else { a }
}

/// The shortest way from angle `from` to `to`, in turns: −½ to ½.
pub fn turn_to(from: F, to: F) -> F { ((to.wrapping_sub(from)) << 16) >> 16 }

/// e^−x for x ≥ 0 (1 for a negative x, 0 from 8 on).
pub fn exp_neg(x: F) -> F {
    if x <= 0 { return ONE; }
    if x >= 8 * ONE { return 0; }
    let (i, frac) = ((x >> 11) as usize, x & 2047);
    EXP[i] + (((EXP[i + 1] - EXP[i]) * frac) >> 11)
}

/// A point or a direction in the reef, in units (a clownfish is about half a unit long).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct V3 { pub x: F, pub y: F, pub z: F }

impl V3 {
    pub const fn new(x: F, y: F, z: F) -> Self { Self { x, y, z } }
    pub fn add(self, o: V3) -> V3 { V3::new(self.x + o.x, self.y + o.y, self.z + o.z) }
    pub fn sub(self, o: V3) -> V3 { V3::new(self.x - o.x, self.y - o.y, self.z - o.z) }
    pub fn scale(self, k: F) -> V3 { V3::new(mul(self.x, k), mul(self.y, k), mul(self.z, k)) }
    pub fn with_y(self, y: F) -> V3 { V3::new(self.x, y, self.z) }
    pub fn dot(self, o: V3) -> F { ((self.x as i64 * o.x as i64 + self.y as i64 * o.y as i64 + self.z as i64 * o.z as i64) >> 16) as F }
    pub fn len(self) -> F { sqrt64(self.x as i64 * self.x as i64 + self.y as i64 * self.y as i64 + self.z as i64 * self.z as i64) }
    /// The direction of the vector, length one (zero for zero).
    pub fn unit(self) -> V3 {
        let l = self.len();
        if l == 0 { V3::default() } else { V3::new(div(self.x, l), div(self.y, l), div(self.z, l)) }
    }
}

/// SplitMix64: the scene's dice, the same on every target.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self { Self(seed) }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// 0 ≤ u < 1.
    pub fn unit(&mut self) -> F { (self.next() >> 48) as F }
    pub fn range(&mut self, lo: F, hi: F) -> F { lo + mul(self.unit(), hi - lo) }
    /// 0 ≤ n < `n`.
    pub fn below(&mut self, n: u32) -> u32 { (((self.next() >> 32) * n as u64) >> 32) as u32 }
}

/// A number made from two others, for things that must come out the same wherever they are made.
pub fn hash(a: u64, b: u64) -> u64 { Rng::new(a ^ b.wrapping_mul(0xD6E8_FEB8_6659_FD93)).next() }

/// `hash` as 0 ≤ u < 1.
pub fn hash01(a: u64, b: u64) -> F { (hash(a, b) >> 48) as F }

/// 0xRRGGBB of three channels 0..255.
pub const fn rgb(r: u32, g: u32, b: u32) -> u32 { r << 16 | g << 8 | b }

/// A colour times `k` (Q16), each channel clamped to 255.
pub fn shade(c: u32, k: F) -> u32 {
    let ch = |v: u32| ((v as i64 * k.max(0) as i64) >> 16).min(255) as u32;
    rgb(ch(c >> 16 & 255), ch(c >> 8 & 255), ch(c & 255))
}

/// From colour `a` to `b` by `t` (Q16, 0..1).
pub fn mix(a: u32, b: u32, t: F) -> u32 {
    let t = clamp01(t) as i64;
    let ch = |s: u32| { let (x, y) = ((a >> s & 255) as i64, (b >> s & 255) as i64); ((x + (((y - x) * t) >> 16)).clamp(0, 255)) as u32 };
    rgb(ch(16), ch(8), ch(0))
}

/// Two colours added, each channel clamped to 255.
pub fn add(a: u32, b: u32) -> u32 {
    let ch = |s: u32| ((a >> s & 255) + (b >> s & 255)).min(255);
    rgb(ch(16), ch(8), ch(0))
}
