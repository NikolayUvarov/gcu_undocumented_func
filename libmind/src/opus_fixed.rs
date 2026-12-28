//! The fixed-point arithmetic of Opus's reference decoder (RFC 6716, `celt/fixed_generic.h`, `celt/mathops.c`), with its
//! C casts kept: a 16-bit operand is truncated to 16 bits as the reference's macros do, and sums wrap as its integers do.
//! A port of code of RFC 6716's Appendix A: Copyright 1994-2011 IETF Trust, Xiph.Org, Skype Limited, Octasic, Jean-Marc
//! Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo; BSD-3-Clause,
//! LICENSES/BSD-3-Clause-opus.txt.
#![allow(dead_code)]

#[inline] pub fn ilog(x: u32) -> i32 { 32 - x.leading_zeros() as i32 }
/// The base-2 logarithm, rounded down, of x > 0.
#[inline] pub fn celt_ilog2(x: i32) -> i32 { ilog(x as u32) - 1 }
#[inline] pub fn celt_zlog2(x: i32) -> i32 { if x <= 0 { 0 } else { celt_ilog2(x) } }

#[inline] pub fn ex16(x: i32) -> i32 { x as i16 as i32 }
#[inline] pub fn mult16_16(a: i32, b: i32) -> i32 { ex16(a).wrapping_mul(ex16(b)) }
#[inline] pub fn mult16_16su(a: i32, b: i32) -> i32 { ex16(a).wrapping_mul(b as u16 as i32) }
#[inline] pub fn mult16_16_16(a: i32, b: i32) -> i32 { ex16(a).wrapping_mul(ex16(b)) }
#[inline] pub fn mult16_32_q16(a: i32, b: i32) -> i32 { mult16_16(a, b >> 16).wrapping_add(mult16_16su(a, b & 0xffff) >> 16) }
#[inline] pub fn mult16_32_q15(a: i32, b: i32) -> i32 { shl32(mult16_16(a, b >> 16), 1).wrapping_add(mult16_16su(a, b & 0xffff) >> 15) }
#[inline] pub fn mult32_32_q31(a: i32, b: i32) -> i32 {
    shl32(mult16_16(a >> 16, b >> 16), 1).wrapping_add(mult16_16su(a >> 16, b & 0xffff) >> 15).wrapping_add(mult16_16su(b >> 16, a & 0xffff) >> 15)
}
#[inline] pub fn mac16_16(c: i32, a: i32, b: i32) -> i32 { c.wrapping_add(mult16_16(a, b)) }
#[inline] pub fn mac16_32_q15(c: i32, a: i32, b: i32) -> i32 { c.wrapping_add(mult16_16(a, b >> 15).wrapping_add(mult16_16(a, b & 0x7fff) >> 15)) }
#[inline] pub fn mult16_16_q11_32(a: i32, b: i32) -> i32 { mult16_16(a, b) >> 11 }
#[inline] pub fn mult16_16_q13(a: i32, b: i32) -> i32 { mult16_16(a, b) >> 13 }
#[inline] pub fn mult16_16_q14(a: i32, b: i32) -> i32 { mult16_16(a, b) >> 14 }
#[inline] pub fn mult16_16_q15(a: i32, b: i32) -> i32 { mult16_16(a, b) >> 15 }
#[inline] pub fn mult16_16_p13(a: i32, b: i32) -> i32 { 4096i32.wrapping_add(mult16_16(a, b)) >> 13 }
#[inline] pub fn mult16_16_p14(a: i32, b: i32) -> i32 { 8192i32.wrapping_add(mult16_16(a, b)) >> 14 }
#[inline] pub fn mult16_16_p15(a: i32, b: i32) -> i32 { 16384i32.wrapping_add(mult16_16(a, b)) >> 15 }
#[inline] pub fn shl16(a: i32, s: u32) -> i32 { ((a as u16) << s) as i16 as i32 }
#[inline] pub fn shl32(a: i32, s: u32) -> i32 { ((a as u32) << s) as i32 }
#[inline] pub fn pshr32(a: i32, s: u32) -> i32 { a.wrapping_add((1 << s) >> 1) >> s }
#[inline] pub fn vshr32(a: i32, s: i32) -> i32 { if s > 0 { a >> s } else { shl32(a, (-s) as u32) } }
#[inline] pub fn round16(x: i32, a: u32) -> i32 { ex16(pshr32(x, a)) }
#[inline] pub fn add16(a: i32, b: i32) -> i32 { ex16(ex16(a) + ex16(b)) }
#[inline] pub fn sub16(a: i32, b: i32) -> i32 { ex16(a) - ex16(b) }
#[inline] pub fn add32(a: i32, b: i32) -> i32 { a.wrapping_add(b) }
#[inline] pub fn sub32(a: i32, b: i32) -> i32 { a.wrapping_sub(b) }
#[inline] pub fn saturate(x: i32, a: i32) -> i32 { if x > a { a } else if x < -a { -a } else { x } }
#[inline] pub fn div32_16(a: i32, b: i32) -> i32 { ex16(a / ex16(b)) }
#[inline] pub fn div32(a: i32, b: i32) -> i32 { a.wrapping_div(b) }

/// log2(x) in Q10 (DB_SHIFT) for x > 0.
pub fn celt_log2(x: i32) -> i32 {
    const C: [i32; 5] = [-6801 + (1 << 3), 15746, -5217, 2545, -1401];
    if x == 0 { return -32767; }
    let i = celt_ilog2(x);
    let n = ex16(vshr32(x, i - 15) - 32768 - 16384);
    let frac = add16(C[0], mult16_16_q15(n, add16(C[1], mult16_16_q15(n, add16(C[2], mult16_16_q15(n, add16(C[3], mult16_16_q15(n, C[4]))))))));
    ex16(shl16(i - 13, 10) + (frac >> 4))
}

/// 2^x for x in Q10, in Q16.
pub fn celt_exp2(x: i32) -> i32 {
    let x = ex16(x);
    let integer = x >> 10;
    if integer > 14 { return 0x7f000000; }
    if integer < -15 { return 0; }
    let frac = shl16(x - shl16(integer, 10), 4);
    let frac = add16(16383, mult16_16_q15(frac, add16(22804, mult16_16_q15(frac, add16(14819, mult16_16_q15(10204, frac))))));
    vshr32(frac, -integer - 2)
}

/// 1/x for x in Q15 (> 0), in Q16.
pub fn celt_rcp(x: i32) -> i32 {
    let i = celt_ilog2(x);
    let n = ex16(vshr32(x, i - 15) - 32768);
    let mut r = add16(30840, mult16_16_q15(-15420, n));
    r = ex16(sub16(r, mult16_16_q15(r, add16(mult16_16_q15(r, n), add16(r, -32768)))));
    r = ex16(sub16(r, add16(1, mult16_16_q15(r, add16(mult16_16_q15(r, n), add16(r, -32768))))));
    vshr32(r, i - 16)
}

pub fn celt_div(a: i32, b: i32) -> i32 { mult32_32_q31(a, celt_rcp(b)) }

/// a/b in Q29 for 0 < a <= b.
pub fn frac_div32(a: i32, b: i32) -> i32 {
    let shift = celt_ilog2(b) - 29;
    let a = vshr32(a, shift);
    let b = vshr32(b, shift);
    let rcp = round16(celt_rcp(round16(b, 16)), 3);
    let mut result = shl32(mult16_32_q15(rcp, a), 2);
    let rem = a.wrapping_sub(mult32_32_q31(result, b));
    result = result.wrapping_add(shl32(mult16_32_q15(rcp, rem), 2));
    result
}

/// 1/sqrt(x) for x in [0.25, 1) in Q16, in Q14.
pub fn celt_rsqrt_norm(x: i32) -> i32 {
    let n = ex16(x - 32768);
    let r = add16(23557, mult16_16_q15(n, add16(-13490, mult16_16_q15(n, 6713))));
    let r2 = ex16(mult16_16_q15(r, r));
    let y = shl16(sub16(add16(mult16_16_q15(r2, n), r2), 16384), 1);
    add16(r, mult16_16_q15(r, mult16_16_q15(y, sub16(mult16_16_q15(y, 12288), 16384))))
}

/// sqrt(x): Q(2k) in, Q(k) out.
pub fn celt_sqrt(x: i32) -> i32 {
    const C: [i32; 5] = [23175, 11561, -3011, 1699, -664];
    if x == 0 { return 0; }
    let k = (celt_ilog2(x) >> 1) - 7;
    let x = vshr32(x, 2 * k);
    let n = ex16(x - 32768);
    let rt = add16(C[0], mult16_16_q15(n, add16(C[1], mult16_16_q15(n, add16(C[2], mult16_16_q15(n, add16(C[3], mult16_16_q15(n, C[4]))))))));
    vshr32(rt, 7 - k)
}

fn cos_pi_2(x: i32) -> i32 {
    let x2 = mult16_16_p15(x, x);
    add16(1, (32766).min(add32(sub16(32767, x2), mult16_16_p15(x2, add32(-7651, mult16_16_p15(x2, add32(8277, mult16_16_p15(-626, x2))))))))
}

/// cos(pi/2 x) for x in Q16 (a period of 4 in Q16), in Q15.
pub fn celt_cos_norm(x: i32) -> i32 {
    let mut x = x & 0x0001ffff;
    if x > 1 << 16 { x = (1 << 17) - x; }
    if x & 0x00007fff != 0 {
        if x < 1 << 15 { cos_pi_2(ex16(x)) } else { -cos_pi_2(ex16(65536 - x)) }
    } else if x & 0x0000ffff != 0 { 0 } else if x & 0x0001ffff != 0 { -32767 } else { 32767 }
}

pub fn celt_maxabs16(x: &[i16]) -> i32 { x.iter().fold(0i32, |m, &v| m.max((v as i32).abs())) }

/// The reference's linear congruential generator.
#[inline] pub fn lcg_rand(seed: u32) -> u32 { 1664525u32.wrapping_mul(seed).wrapping_add(1013904223) }
