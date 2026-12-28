//! Opus's CELT layer decoded in integers (RFC 6716 section 4.3), after the fixed-point build of the reference decoder:
//! `celt/celt.c`, `bands.c`, `vq.c`, `cwrs.c`, `rate.c`, `quant_bands.c`, `laplace.c`, `mdct.c`, `kiss_fft.c`,
//! `pitch.c` and `celt_lpc.c`, with RFC 8251's changes (the energy cap and hybrid folding). Output at 48 kHz only.
//! A port of code of RFC 6716's Appendix A: Copyright 1994-2011 IETF Trust, Xiph.Org, Skype Limited, Octasic, Jean-Marc
//! Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo; BSD-3-Clause,
//! LICENSES/BSD-3-Clause-opus.txt.

use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use super::fixed::*;
use super::range::{Range, BITRES};
use super::tables as t;

const NB_EBANDS: usize = 21;
const OVERLAP: usize = 120;
const MAX_PERIOD: usize = 1024;
const DECODE_BUFFER_SIZE: usize = 2048;
const LPC_ORDER: usize = 24;
const SHORT_MDCT: usize = 120;
const MAX_LM: i32 = 3;
const PREEMPH: [i32; 4] = [27853, 0, 4096, 8192];
const SIG_SHIFT: u32 = 12;
const DB_SHIFT: u32 = 10;
const Q15ONE: i32 = 32767;
const NORM_SCALING: i32 = 16384;
const COMBFILTER_MINPERIOD: i32 = 15;
const SPREAD_NORMAL: i32 = 2;
const SPREAD_AGGRESSIVE: i32 = 3;
const MAX_FINE_BITS: i32 = 8;
const FINE_OFFSET: i32 = 21;
const QTHETA_OFFSET: i32 = 4;
const QTHETA_OFFSET_TWOPHASE: i32 = 16;
const LOG_MAX_PSEUDO: usize = 6;
const ALLOC_STEPS: i32 = 6;
const NB_ALLOC_VECTORS: i32 = 11;

const TRIM_ICDF: [u8; 11] = [126, 124, 119, 109, 87, 41, 19, 9, 4, 2, 0];
const SPREAD_ICDF: [u8; 4] = [25, 23, 2, 0];
const TAPSET_ICDF: [u8; 3] = [2, 1, 0];
const SMALL_ENERGY_ICDF: [u8; 3] = [2, 1, 0];
const PRED_COEF: [i32; 4] = [29440, 26112, 21248, 16384];
const BETA_COEF: [i32; 4] = [30147, 22282, 12124, 6554];
const BETA_INTRA: i32 = 4915;
const TF_SELECT_TABLE: [[i8; 8]; 4] = [
    [0, -1, 0, -1, 0, -1, 0, -1],
    [0, -1, 0, -2, 1, 0, 1, -1],
    [0, -2, 0, -3, 2, 0, 1, -1],
    [0, -2, 0, -3, 3, 0, 1, -1],
];
const ORDERY_TABLE: [usize; 30] = [1, 0, 3, 0, 2, 1, 7, 0, 4, 3, 6, 1, 5, 2, 15, 0, 8, 7, 12, 3, 11, 4, 14, 1, 9, 6, 13, 2, 10, 5];

#[inline] fn eb(i: usize) -> i32 { t::EBANDS[i] as i32 }

// ---- The inverse FFT and MDCT (kiss_fft.c, mdct.c) ----

#[derive(Clone, Copy, Default)]
struct Cpx { r: i32, i: i32 }

struct Fft { nfft: usize, shift: i32, factors: &'static [usize], bitrev: &'static [i16] }

static FFTS: [Fft; 4] = [
    Fft { nfft: 480, shift: -1, factors: &[4, 120, 4, 30, 2, 15, 3, 5, 5, 1], bitrev: &t::FFT_BITREV480 },
    Fft { nfft: 240, shift: 1, factors: &[4, 60, 4, 15, 3, 5, 5, 1], bitrev: &t::FFT_BITREV240 },
    Fft { nfft: 120, shift: 2, factors: &[4, 30, 2, 15, 3, 5, 5, 1], bitrev: &t::FFT_BITREV120 },
    Fft { nfft: 60, shift: 3, factors: &[4, 15, 3, 5, 5, 1], bitrev: &t::FFT_BITREV60 },
];

#[inline] fn tw(k: usize) -> Cpx { Cpx { r: t::FFT_TWIDDLES[2 * k] as i32, i: t::FFT_TWIDDLES[2 * k + 1] as i32 } }
#[inline] fn s_mul(a: i32, b: i32) -> i32 { mult16_32_q15(b, a) }
#[inline] fn cmulc(a: Cpx, b: Cpx) -> Cpx {
    Cpx { r: s_mul(a.r, b.r).wrapping_add(s_mul(a.i, b.i)), i: s_mul(a.i, b.r).wrapping_sub(s_mul(a.r, b.i)) }
}
#[inline] fn cadd(a: Cpx, b: Cpx) -> Cpx { Cpx { r: a.r.wrapping_add(b.r), i: a.i.wrapping_add(b.i) } }
#[inline] fn csub(a: Cpx, b: Cpx) -> Cpx { Cpx { r: a.r.wrapping_sub(b.r), i: a.i.wrapping_sub(b.i) } }

fn ki_bfly2(f: &mut [Cpx], fstride: usize, m: usize, n: usize, mm: usize) {
    for i in 0..n {
        let base = i * mm;
        for j in 0..m {
            let t1 = cmulc(f[base + j + m], tw(j * fstride));
            f[base + j + m] = csub(f[base + j], t1);
            f[base + j] = cadd(f[base + j], t1);
        }
    }
}

fn ki_bfly4(f: &mut [Cpx], fstride: usize, m: usize, n: usize, mm: usize) {
    for i in 0..n {
        let base = i * mm;
        for j in 0..m {
            let k = base + j;
            let s0 = cmulc(f[k + m], tw(j * fstride));
            let s1 = cmulc(f[k + 2 * m], tw(2 * j * fstride));
            let s2 = cmulc(f[k + 3 * m], tw(3 * j * fstride));
            let s5 = csub(f[k], s1);
            f[k] = cadd(f[k], s1);
            let s3 = cadd(s0, s2);
            let s4 = csub(s0, s2);
            f[k + 2 * m] = csub(f[k], s3);
            f[k] = cadd(f[k], s3);
            f[k + m] = Cpx { r: s5.r.wrapping_sub(s4.i), i: s5.i.wrapping_add(s4.r) };
            f[k + 3 * m] = Cpx { r: s5.r.wrapping_add(s4.i), i: s5.i.wrapping_sub(s4.r) };
        }
    }
}

fn ki_bfly3(f: &mut [Cpx], fstride: usize, m: usize, n: usize, mm: usize) {
    let epi3 = tw(fstride * m);
    for i in 0..n {
        let base = i * mm;
        for j in 0..m {
            let k = base + j;
            let s1 = cmulc(f[k + m], tw(j * fstride));
            let s2 = cmulc(f[k + 2 * m], tw(2 * j * fstride));
            let s3 = cadd(s1, s2);
            let mut s0 = csub(s1, s2);
            f[k + m] = Cpx { r: f[k].r.wrapping_sub(s3.r >> 1), i: f[k].i.wrapping_sub(s3.i >> 1) };
            s0 = Cpx { r: s_mul(s0.r, -epi3.i), i: s_mul(s0.i, -epi3.i) };
            f[k] = cadd(f[k], s3);
            f[k + 2 * m] = Cpx { r: f[k + m].r.wrapping_add(s0.i), i: f[k + m].i.wrapping_sub(s0.r) };
            f[k + m] = Cpx { r: f[k + m].r.wrapping_sub(s0.i), i: f[k + m].i.wrapping_add(s0.r) };
        }
    }
}

fn ki_bfly5(f: &mut [Cpx], fstride: usize, m: usize, n: usize, mm: usize) {
    let ya = tw(fstride * m);
    let yb = tw(fstride * 2 * m);
    for i in 0..n {
        let base = i * mm;
        for u in 0..m {
            let (k0, k1, k2, k3, k4) = (base + u, base + u + m, base + u + 2 * m, base + u + 3 * m, base + u + 4 * m);
            let s0 = f[k0];
            let s1 = cmulc(f[k1], tw(u * fstride));
            let s2 = cmulc(f[k2], tw(2 * u * fstride));
            let s3 = cmulc(f[k3], tw(3 * u * fstride));
            let s4 = cmulc(f[k4], tw(4 * u * fstride));
            let s7 = cadd(s1, s4);
            let s10 = csub(s1, s4);
            let s8 = cadd(s2, s3);
            let s9 = csub(s2, s3);
            f[k0] = Cpx { r: f[k0].r.wrapping_add(s7.r.wrapping_add(s8.r)), i: f[k0].i.wrapping_add(s7.i.wrapping_add(s8.i)) };
            let s5 = Cpx {
                r: s0.r.wrapping_add(s_mul(s7.r, ya.r)).wrapping_add(s_mul(s8.r, yb.r)),
                i: s0.i.wrapping_add(s_mul(s7.i, ya.r)).wrapping_add(s_mul(s8.i, yb.r)),
            };
            let s6 = Cpx {
                r: s_mul(s10.i, ya.i).wrapping_neg().wrapping_sub(s_mul(s9.i, yb.i)),
                i: s_mul(s10.r, ya.i).wrapping_add(s_mul(s9.r, yb.i)),
            };
            f[k1] = csub(s5, s6);
            f[k4] = cadd(s5, s6);
            let s11 = Cpx {
                r: s0.r.wrapping_add(s_mul(s7.r, yb.r)).wrapping_add(s_mul(s8.r, ya.r)),
                i: s0.i.wrapping_add(s_mul(s7.i, yb.r)).wrapping_add(s_mul(s8.i, ya.r)),
            };
            let s12 = Cpx {
                r: s_mul(s10.i, yb.i).wrapping_sub(s_mul(s9.i, ya.i)),
                i: s_mul(s10.r, yb.i).wrapping_neg().wrapping_add(s_mul(s9.r, ya.i)),
            };
            f[k2] = cadd(s11, s12);
            f[k3] = csub(s11, s12);
        }
    }
}

fn opus_ifft(st: &Fft, fin: &[Cpx], fout: &mut [Cpx]) {
    let shift = if st.shift > 0 { st.shift as usize } else { 0 };
    for i in 0..st.nfft { fout[st.bitrev[i] as usize] = fin[i]; }
    let mut fstride = [0usize; 9];
    fstride[0] = 1;
    let mut l = 0;
    loop {
        let p = st.factors[2 * l];
        let m = st.factors[2 * l + 1];
        fstride[l + 1] = fstride[l] * p;
        l += 1;
        if m == 1 { break; }
    }
    let mut m = st.factors[2 * l - 1];
    for i in (0..l).rev() {
        let m2 = if i != 0 { st.factors[2 * i - 1] } else { 1 };
        match st.factors[2 * i] {
            2 => ki_bfly2(fout, fstride[i] << shift, m, fstride[i], m2),
            4 => ki_bfly4(fout, fstride[i] << shift, m, fstride[i], m2),
            3 => ki_bfly3(fout, fstride[i] << shift, m, fstride[i], m2),
            _ => ki_bfly5(fout, fstride[i] << shift, m, fstride[i], m2),
        }
        m = m2;
    }
}

/// The inverse MDCT of `input` (every `stride`th value), overlapped into `out` from `base`: clt_mdct_backward.
fn mdct_backward(input: &[i32], stride: usize, out: &mut [i32], base: usize, shift: usize) {
    let n = 1920 >> shift;
    let n2 = n >> 1;
    let n4 = n >> 2;
    let trig = &t::MDCT_TWIDDLES;
    let sine = ex16((25736 + n2 as i32) / n as i32);
    let mut f2 = [Cpx::default(); 480];
    let mut f = [Cpx::default(); 480];
    for i in 0..n4 {
        let x1 = input[2 * i * stride];
        let x2 = input[stride * (n2 - 1) - 2 * i * stride];
        let ta = trig[i << shift] as i32;
        let tb = trig[(n4 - i) << shift] as i32;
        let yr = s_mul(x2, ta).wrapping_neg().wrapping_add(s_mul(x1, tb));
        let yi = s_mul(x2, tb).wrapping_neg().wrapping_sub(s_mul(x1, ta));
        f2[i] = Cpx { r: yr.wrapping_sub(s_mul(yi, sine)), i: yi.wrapping_add(s_mul(yr, sine)) };
    }
    opus_ifft(&FFTS[shift], &f2[..n4], &mut f[..n4]);
    for i in 0..n4 {
        let (re, im) = (f[i].r, f[i].i);
        let ta = trig[i << shift] as i32;
        let tb = trig[(n4 - i) << shift] as i32;
        let yr = s_mul(re, ta).wrapping_sub(s_mul(im, tb));
        let yi = s_mul(im, ta).wrapping_add(s_mul(re, tb));
        f[i] = Cpx { r: yr.wrapping_sub(s_mul(yi, sine)), i: yi.wrapping_add(s_mul(yr, sine)) };
    }
    // De-shuffle into a flat array of n2 values.
    let mut g = [0i32; 960];
    {
        let flat = |k: usize| if k & 1 == 0 { f[k >> 1].r } else { f[k >> 1].i };
        for i in 0..n4 {
            g[2 * i] = flat(2 * i).wrapping_neg();
            g[2 * i + 1] = flat(n2 - 1 - 2 * i);
        }
    }
    let o = base as isize - ((n2 as isize - OVERLAP as isize) >> 1);
    let at = |k: isize| (o + k) as usize;
    let w = &t::WINDOW;
    // Mirror on both sides for TDAC.
    {
        let mut fp1 = n4 as isize - 1;
        let mut xp1 = n2 as isize - 1;
        let mut yp1 = n4 as isize - (OVERLAP / 2) as isize;
        let (mut wp1, mut wp2) = (0usize, OVERLAP - 1);
        for _ in 0..n4 - OVERLAP / 2 { out[at(xp1)] = g[fp1 as usize]; xp1 -= 1; fp1 -= 1; }
        for _ in n4 - OVERLAP / 2..n4 {
            let x1 = g[fp1 as usize];
            fp1 -= 1;
            out[at(yp1)] = out[at(yp1)].wrapping_add(mult16_32_q15(w[wp1] as i32, x1).wrapping_neg());
            yp1 += 1;
            out[at(xp1)] = out[at(xp1)].wrapping_add(mult16_32_q15(w[wp2] as i32, x1));
            xp1 -= 1;
            wp1 += 1;
            wp2 = wp2.wrapping_sub(1);
        }
    }
    {
        let mut fp2 = n4;
        let mut xp2 = n2 as isize;
        let mut yp2 = n as isize - 1 - (n4 - OVERLAP / 2) as isize;
        let (mut wp1, mut wp2) = (0usize, OVERLAP - 1);
        for _ in 0..n4 - OVERLAP / 2 { out[at(xp2)] = g[fp2]; xp2 += 1; fp2 += 1; }
        for _ in n4 - OVERLAP / 2..n4 {
            let x2 = g[fp2];
            fp2 += 1;
            out[at(yp2)] = mult16_32_q15(w[wp1] as i32, x2);
            yp2 -= 1;
            out[at(xp2)] = mult16_32_q15(w[wp2] as i32, x2);
            xp2 += 1;
            wp1 += 1;
            wp2 = wp2.wrapping_sub(1);
        }
    }
}

// ---- Pulses (cwrs.c, vq.c) ----

fn isqrt32(mut val: u32) -> u32 {
    let mut g = 0u32;
    let mut bshift = (ilog(val) - 1) >> 1;
    let mut b = 1u32 << bshift;
    loop {
        let t1 = ((g << 1) + b) << bshift;
        if t1 <= val { g += b; val -= t1; }
        b >>= 1;
        bshift -= 1;
        if bshift < 0 { break; }
    }
    g
}

fn unext(u: &mut [u32], len: usize, mut ui0: u32) {
    let mut j = 1;
    loop {
        let ui1 = u[j].wrapping_add(u[j - 1]).wrapping_add(ui0);
        u[j - 1] = ui0;
        ui0 = ui1;
        j += 1;
        if j >= len { break; }
    }
    u[j - 1] = ui0;
}

fn uprev(u: &mut [u32], n: usize, mut ui0: u32) {
    let mut j = 1;
    loop {
        let ui1 = u[j].wrapping_sub(u[j - 1]).wrapping_sub(ui0);
        u[j - 1] = ui0;
        ui0 = ui1;
        j += 1;
        if j >= n { break; }
    }
    u[j - 1] = ui0;
}

/// V(n,k), leaving U(n, 0..k+1) in u.
fn ncwrs_urow(n: usize, k: usize, u: &mut [u32]) -> u32 {
    let len = k + 2;
    u[0] = 0;
    u[1] = 1;
    for kk in 2..len { u[kk] = ((kk as u32) << 1) - 1; }
    for _ in 2..n { unext(&mut u[1..], k + 1, 1); }
    u[k].wrapping_add(u[k + 1])
}

fn cwrsi(n: usize, mut k: usize, mut i: u32, y: &mut [i32], u: &mut [u32]) {
    for j in 0..n {
        let p = u[k + 1];
        let s = -((i >= p) as i32);
        i = i.wrapping_sub(p & s as u32);
        let yj = k as i32;
        let mut p = u[k];
        while p > i { k -= 1; p = u[k]; }
        i = i.wrapping_sub(p);
        let yj = yj - k as i32;
        y[j] = (yj + s) ^ s;
        uprev(u, k + 2, 0);
    }
}

fn decode_pulses(y: &mut [i32], n: usize, k: usize, dec: &mut Range) {
    let mut u = [0u32; 260];
    let v = ncwrs_urow(n, k, &mut u);
    let i = dec.uint(v);
    cwrsi(n, k, i, y, &mut u);
}

fn exp_rotation1(x: &mut [i16], len: usize, stride: usize, c: i32, s: i32) {
    if len <= stride { return; }
    for i in 0..len - stride {
        let x1 = x[i] as i32;
        let x2 = x[i + stride] as i32;
        x[i + stride] = ex16((mult16_16(c, x2).wrapping_add(mult16_16(s, x1))) >> 15) as i16;
        x[i] = ex16((mult16_16(c, x1).wrapping_sub(mult16_16(s, x2))) >> 15) as i16;
    }
    if len < 2 * stride + 1 { return; }
    for i in (0..=len - 2 * stride - 1).rev() {
        let x1 = x[i] as i32;
        let x2 = x[i + stride] as i32;
        x[i + stride] = ex16((mult16_16(c, x2).wrapping_add(mult16_16(s, x1))) >> 15) as i16;
        x[i] = ex16((mult16_16(c, x1).wrapping_sub(mult16_16(s, x2))) >> 15) as i16;
    }
}

fn exp_rotation(x: &mut [i16], mut len: usize, dir: i32, stride: usize, k: i32, spread: i32) {
    const SPREAD_FACTOR: [i32; 3] = [15, 10, 5];
    if 2 * k >= len as i32 || spread == 0 { return; }
    let factor = SPREAD_FACTOR[(spread - 1) as usize];
    let gain = celt_div(mult16_16(Q15ONE, len as i32), len as i32 + factor * k);
    let theta = ex16(mult16_16_q15(gain, gain)) >> 1;
    let c = celt_cos_norm(theta);
    let s = celt_cos_norm(sub16(Q15ONE, theta));
    let mut stride2 = 0usize;
    if len >= 8 * stride {
        stride2 = 1;
        while (stride2 * stride2 + stride2) * stride + (stride >> 2) < len { stride2 += 1; }
    }
    len /= stride;
    for i in 0..stride {
        let xs = &mut x[i * len..(i + 1) * len];
        if dir < 0 {
            if stride2 != 0 { exp_rotation1(xs, len, stride2, s, c); }
            exp_rotation1(xs, len, 1, c, s);
        } else {
            exp_rotation1(xs, len, 1, c, -s);
            if stride2 != 0 { exp_rotation1(xs, len, stride2, s, -c); }
        }
    }
}

fn alg_unquant(x: &mut [i16], n: usize, k: usize, spread: i32, b: usize, dec: &mut Range, gain: i32) -> u32 {
    let mut iy = [0i32; 176];
    decode_pulses(&mut iy, n, k, dec);
    let mut ryy = 0i32;
    for i in 0..n { ryy = mac16_16(ryy, iy[i], iy[i]); }
    let kk = celt_ilog2(ryy) >> 1;
    let tt = vshr32(ryy, 2 * (kk - 7));
    let g = mult16_16_p15(celt_rsqrt_norm(tt), gain);
    for i in 0..n { x[i] = ex16(pshr32(mult16_16(g, iy[i]), (kk + 1) as u32)) as i16; }
    exp_rotation(x, n, -1, b, k as i32, spread);
    if b <= 1 { return 1; }
    let n0 = n / b;
    let mut mask = 0u32;
    for i in 0..b {
        for j in 0..n0 { mask |= ((iy[i * n0 + j] != 0) as u32) << i; }
    }
    mask
}

pub(crate) fn renormalise_vector(x: &mut [i16], gain: i32) {
    let mut e = 1i32;
    for &v in x.iter() { e = mac16_16(e, v as i32, v as i32); }
    let k = celt_ilog2(e) >> 1;
    let tt = vshr32(e, 2 * (k - 7));
    let g = mult16_16_p15(celt_rsqrt_norm(tt), gain);
    for v in x.iter_mut() { *v = ex16(pshr32(mult16_16(g, *v as i32), (k + 1) as u32)) as i16; }
}

// ---- Bands (bands.c) ----

#[inline] fn frac_mul16(a: i32, b: i32) -> i32 { (16384 + ex16(a) * ex16(b)) >> 15 }

fn bitexact_cos(x: i32) -> i32 {
    let tmp = (4096 + x * x) >> 13;
    let x2 = ex16(tmp);
    let x2 = ex16((32767 - x2) + frac_mul16(x2, -7651 + frac_mul16(x2, 8277 + frac_mul16(-626, x2))));
    1 + x2
}

fn bitexact_log2tan(isin: i32, icos: i32) -> i32 {
    let lc = ilog(icos as u32);
    let ls = ilog(isin as u32);
    let icos = icos << (15 - lc);
    let isin = isin << (15 - ls);
    (ls - lc) * (1 << 11) + frac_mul16(isin, frac_mul16(isin, -2597) + 7932) - frac_mul16(icos, frac_mul16(icos, -2597) + 7932)
}

fn haar1(x: &mut [i16], n0: usize, stride: usize) {
    let n0 = n0 >> 1;
    for i in 0..stride {
        for j in 0..n0 {
            let t1 = mult16_16_q15(23170, x[stride * 2 * j + i] as i32);
            let t2 = mult16_16_q15(23170, x[stride * (2 * j + 1) + i] as i32);
            x[stride * 2 * j + i] = (t1 + t2) as i16;
            x[stride * (2 * j + 1) + i] = (t1 - t2) as i16;
        }
    }
}

fn deinterleave_hadamard(x: &mut [i16], n0: usize, stride: usize, hadamard: bool) {
    let n = n0 * stride;
    let mut tmp = [0i16; 176];
    if hadamard {
        let ordery = &ORDERY_TABLE[stride - 2..];
        for i in 0..stride { for j in 0..n0 { tmp[ordery[i] * n0 + j] = x[j * stride + i]; } }
    } else {
        for i in 0..stride { for j in 0..n0 { tmp[i * n0 + j] = x[j * stride + i]; } }
    }
    x[..n].copy_from_slice(&tmp[..n]);
}

fn interleave_hadamard(x: &mut [i16], n0: usize, stride: usize, hadamard: bool) {
    let n = n0 * stride;
    let mut tmp = [0i16; 176];
    if hadamard {
        let ordery = &ORDERY_TABLE[stride - 2..];
        for i in 0..stride { for j in 0..n0 { tmp[j * stride + i] = x[ordery[i] * n0 + j]; } }
    } else {
        for i in 0..stride { for j in 0..n0 { tmp[j * stride + i] = x[i * n0 + j]; } }
    }
    x[..n].copy_from_slice(&tmp[..n]);
}

fn compute_qn(n: i32, b: i32, offset: i32, pulse_cap: i32, stereo: bool) -> i32 {
    const EXP2_TABLE8: [i32; 8] = [16384, 17866, 19483, 21247, 23170, 25267, 27554, 30048];
    let mut n2 = 2 * n - 1;
    if stereo && n == 2 { n2 -= 1; }
    let mut qb = (b - pulse_cap - (4 << BITRES)).min((b + n2 * offset) / n2);
    qb = qb.min(8 << BITRES);
    if qb < (1 << BITRES >> 1) { 1 } else {
        let qn = EXP2_TABLE8[(qb & 7) as usize] >> (14 - (qb >> BITRES));
        (qn + 1) >> 1 << 1
    }
}

fn cache_of(lm: i32, band: usize) -> &'static [u8] {
    let idx = t::CACHE_INDEX[((lm + 1) as usize) * NB_EBANDS + band];
    &t::CACHE_BITS[idx.max(0) as usize..]
}

fn bits2pulses(band: usize, lm: i32, bits: i32) -> i32 {
    let cache = cache_of(lm, band);
    let (mut lo, mut hi) = (0i32, cache[0] as i32);
    let bits = bits - 1;
    for _ in 0..LOG_MAX_PSEUDO {
        let mid = (lo + hi + 1) >> 1;
        if cache[mid as usize] as i32 >= bits { hi = mid; } else { lo = mid; }
    }
    if bits - (if lo == 0 { -1 } else { cache[lo as usize] as i32 }) <= cache[hi as usize] as i32 - bits { lo } else { hi }
}

fn pulses2bits(band: usize, lm: i32, pulses: i32) -> i32 {
    if pulses == 0 { 0 } else { cache_of(lm, band)[pulses as usize] as i32 + 1 }
}

fn get_pulses(i: i32) -> i32 { if i < 8 { i } else { (8 + (i & 7)) << ((i >> 3) - 1) } }

fn stereo_merge(x: &mut [i16], y: &mut [i16], mid: i32, n: usize) {
    let (mut xp, mut side) = (0i32, 0i32);
    for j in 0..n {
        xp = mac16_16(xp, x[j] as i32, y[j] as i32);
        side = mac16_16(side, y[j] as i32, y[j] as i32);
    }
    xp = mult16_32_q15(mid, xp);
    let mid2 = mid >> 1;
    let el = mult16_16(mid2, mid2).wrapping_add(side).wrapping_sub(xp.wrapping_mul(2));
    let er = mult16_16(mid2, mid2).wrapping_add(side).wrapping_add(xp.wrapping_mul(2));
    if er < 161061 || el < 161061 {
        y[..n].copy_from_slice(&x[..n]);
        return;
    }
    let mut kl = celt_ilog2(el) >> 1;
    let mut kr = celt_ilog2(er) >> 1;
    let lgain = celt_rsqrt_norm(vshr32(el, (kl - 7) << 1));
    let rgain = celt_rsqrt_norm(vshr32(er, (kr - 7) << 1));
    if kl < 7 { kl = 7; }
    if kr < 7 { kr = 7; }
    for j in 0..n {
        let l = mult16_16_q15(mid, x[j] as i32);
        let r = y[j] as i32;
        x[j] = ex16(pshr32(mult16_16(lgain, sub16(l, r)), (kl + 1) as u32)) as i16;
        y[j] = ex16(pshr32(mult16_16(rgain, add16(l, r)), (kr + 1) as u32)) as i16;
    }
}

/// Where a band's folding source lies.
#[derive(Clone, Copy, PartialEq)]
enum Low { None, Norm(usize), Scratch(usize) }

struct Bands<'r, 'd> {
    ec: &'r mut Range<'d>,
    remaining_bits: i32,
    seed: u32,
    norm: Vec<i16>,
    scratch: [i16; 176],
    spread: i32,
    intensity: usize,
}

impl Bands<'_, '_> {
    fn low<'s>(&'s self, low: Low, n: usize) -> Option<&'s [i16]> {
        match low {
            Low::None => None,
            Low::Norm(o) => Some(&self.norm[o..o + n]),
            Low::Scratch(o) => Some(&self.scratch[o..o + n]),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn quant_band(&mut self, i: usize, x: &mut [i16], y: Option<&mut [i16]>, mut n: usize, mut b: i32, mut bb: usize, tf_change: i32,
                  mut lowband: Low, mut lm: i32, lowband_out: Option<usize>, level: i32, gain: i32, mut fill: u32) -> u32 {
        let n0 = n;
        let mut n_b = n;
        let b0_orig = bb;
        let mut time_divide = 0;
        let mut recombine = 0;
        let mut inv = false;
        let long_blocks = b0_orig == 1;
        let mut cm: u32 = 0;
        let stereo = y.is_some();
        let mut split = stereo;
        n_b /= bb;
        let mut n_b0 = n_b;
        let mut b0 = bb;
        let mut y = y;
        let mut tf_change = tf_change;

        if n == 1 {
            let sign_bit = |this: &mut Self, v: &mut i16, b: &mut i32| {
                let mut sign = 0;
                if this.remaining_bits >= 1 << BITRES {
                    sign = this.ec.bits(1);
                    this.remaining_bits -= 1 << BITRES;
                    *b -= 1 << BITRES;
                }
                *v = if sign != 0 { -NORM_SCALING as i16 } else { NORM_SCALING as i16 };
            };
            sign_bit(self, &mut x[0], &mut b);
            if let Some(y) = y.as_deref_mut() { sign_bit(self, &mut y[0], &mut b); }
            if let Some(o) = lowband_out { self.norm[o] = x[0] >> 4; }
            return 1;
        }

        if !stereo && level == 0 {
            if tf_change > 0 { recombine = tf_change; }
            if lowband != Low::None && (recombine != 0 || ((n_b & 1) == 0 && tf_change < 0) || b0 > 1) {
                let src: [i16; 176] = {
                    let mut tmp = [0i16; 176];
                    tmp[..n].copy_from_slice(self.low(lowband, n).unwrap());
                    tmp
                };
                self.scratch[..n].copy_from_slice(&src[..n]);
                lowband = Low::Scratch(0);
            }
            for k in 0..recombine {
                const BIT_INTERLEAVE: [u32; 16] = [0, 1, 1, 1, 2, 3, 3, 3, 2, 3, 3, 3, 2, 3, 3, 3];
                if let Low::Scratch(o) = lowband { haar1(&mut self.scratch[o..], n >> k, 1 << k); }
                fill = BIT_INTERLEAVE[(fill & 0xF) as usize] | BIT_INTERLEAVE[((fill >> 4) & 0xF) as usize] << 2;
            }
            bb >>= recombine;
            n_b <<= recombine;
            while (n_b & 1) == 0 && tf_change < 0 {
                if let Low::Scratch(o) = lowband { haar1(&mut self.scratch[o..], n_b, bb); }
                fill |= fill << bb;
                bb <<= 1;
                n_b >>= 1;
                time_divide += 1;
                tf_change += 1;
            }
            b0 = bb;
            n_b0 = n_b;
            if b0 > 1 {
                if let Low::Scratch(o) = lowband {
                    deinterleave_hadamard(&mut self.scratch[o..], n_b >> recombine, b0 << recombine, long_blocks);
                }
            }
        }

        let cache = cache_of(lm, i);
        let mono_split = !stereo && lm != -1 && b > cache[cache[0] as usize] as i32 + 12 && n > 2;
        if mono_split {
            n >>= 1;
            split = true;
            lm -= 1;
            if bb == 1 { fill = (fill & 1) | (fill << 1); }
            bb = (bb + 1) >> 1;
        }

        if split {
            let mut itheta = 0i32;
            let pulse_cap = t::LOGN[i] as i32 + lm * (1 << BITRES);
            let offset = (pulse_cap >> 1) - if stereo && n == 2 { QTHETA_OFFSET_TWOPHASE } else { QTHETA_OFFSET };
            let mut qn = compute_qn(n as i32, b, offset, pulse_cap, stereo);
            if stereo && i >= self.intensity { qn = 1; }
            let tell = self.ec.tell_frac() as i32;
            if qn != 1 {
                if stereo && n > 2 {
                    let p0 = 3;
                    let x0 = qn / 2;
                    let ft = p0 * (x0 + 1) + x0;
                    let fs = self.ec.decode(ft as u32) as i32;
                    let xv = if fs < (x0 + 1) * p0 { fs / p0 } else { x0 + 1 + (fs - (x0 + 1) * p0) };
                    let (fl, fh) = if xv <= x0 { (p0 * xv, p0 * (xv + 1)) } else { ((xv - 1 - x0) + (x0 + 1) * p0, (xv - x0) + (x0 + 1) * p0) };
                    self.ec.update(fl as u32, fh as u32, ft as u32);
                    itheta = xv;
                } else if b0 > 1 || stereo {
                    itheta = self.ec.uint((qn + 1) as u32) as i32;
                } else {
                    let ft = ((qn >> 1) + 1) * ((qn >> 1) + 1);
                    let fm = self.ec.decode(ft as u32) as i32;
                    let (fl, fs);
                    if fm < ((qn >> 1) * ((qn >> 1) + 1) >> 1) {
                        itheta = (isqrt32(8 * fm as u32 + 1) as i32 - 1) >> 1;
                        fs = itheta + 1;
                        fl = itheta * (itheta + 1) >> 1;
                    } else {
                        itheta = (2 * (qn + 1) - isqrt32(8 * (ft - fm - 1) as u32 + 1) as i32) >> 1;
                        fs = qn + 1 - itheta;
                        fl = ft - ((qn + 1 - itheta) * (qn + 2 - itheta) >> 1);
                    }
                    self.ec.update(fl as u32, (fl + fs) as u32, ft as u32);
                }
                itheta = itheta * 16384 / qn;
            } else if stereo {
                inv = if b > 2 << BITRES && self.remaining_bits > 2 << BITRES { self.ec.bit_logp(2) } else { false };
                itheta = 0;
            }
            let qalloc = self.ec.tell_frac() as i32 - tell;
            b -= qalloc;
            let orig_fill = fill;
            let (imid, iside, mut delta);
            if itheta == 0 {
                imid = 32767; iside = 0; fill &= (1 << bb) - 1; delta = -16384;
            } else if itheta == 16384 {
                imid = 0; iside = 32767; fill &= ((1 << bb) - 1) << bb; delta = 16384;
            } else {
                imid = bitexact_cos(itheta);
                iside = bitexact_cos(16384 - itheta);
                delta = frac_mul16(((n - 1) << 7) as i32, bitexact_log2tan(iside, imid));
            }
            let mid = imid;
            let side = iside;

            if n == 2 && stereo {
                let y = y.as_deref_mut().unwrap();
                let mut sbits = 0;
                if itheta != 0 && itheta != 16384 { sbits = 1 << BITRES; }
                let mbits = b - sbits;
                let c = itheta > 8192;
                self.remaining_bits -= qalloc + sbits;
                let mut sign = 0;
                if sbits != 0 { sign = self.ec.bits(1) as i32; }
                let sign = 1 - 2 * sign;
                {
                    let (x2, y2): (&mut [i16], &mut [i16]) = if c { (&mut *y, &mut *x) } else { (&mut *x, &mut *y) };
                    cm = self.quant_band(i, x2, None, n, mbits, bb, tf_change, lowband, lm, lowband_out, level, gain, orig_fill);
                    y2[0] = (-sign * x2[1] as i32) as i16;
                    y2[1] = (sign * x2[0] as i32) as i16;
                }
                x[0] = mult16_16_q15(mid, x[0] as i32) as i16;
                x[1] = mult16_16_q15(mid, x[1] as i32) as i16;
                y[0] = mult16_16_q15(side, y[0] as i32) as i16;
                y[1] = mult16_16_q15(side, y[1] as i32) as i16;
                let tmp = x[0] as i32;
                x[0] = sub16(tmp, y[0] as i32) as i16;
                y[0] = add16(tmp, y[0] as i32) as i16;
                let tmp = x[1] as i32;
                x[1] = sub16(tmp, y[1] as i32) as i16;
                y[1] = add16(tmp, y[1] as i32) as i16;
                if inv { for v in y.iter_mut().take(n) { *v = v.wrapping_neg(); } }
                return cm;
            }
            if b0 > 1 && !stereo && (itheta & 0x3fff) != 0 {
                if itheta > 8192 { delta -= delta >> (4 - lm); } else { delta = 0.min(delta + ((n as i32) << BITRES >> (5 - lm))); }
            }
            let mut mbits = 0.max(b.min((b - delta) / 2));
            let mut sbits = b - mbits;
            self.remaining_bits -= qalloc;
            let next_lowband2 = match lowband {
                Low::Norm(o) if !stereo => Low::Norm(o + n),
                Low::Scratch(o) if !stereo => Low::Scratch(o + n),
                _ => Low::None,
            };
            let next_lowband_out1 = if stereo { lowband_out } else { None };
            let next_level = if stereo { level } else { level + 1 };
            let shift_side = if stereo { 0 } else { b0 >> 1 };
            let mid_gain = if stereo { Q15ONE } else { mult16_16_p15(gain, mid) };
            let side_gain = mult16_16_p15(gain, side);
            {
                let (xm, ys): (&mut [i16], &mut [i16]) = if stereo { (&mut *x, y.as_deref_mut().unwrap()) } else { x.split_at_mut(n) };
                let mut rebalance = self.remaining_bits;
                if mbits >= sbits {
                    cm = self.quant_band(i, xm, None, n, mbits, bb, tf_change, lowband, lm, next_lowband_out1, next_level, mid_gain, fill);
                    rebalance = mbits - (rebalance - self.remaining_bits);
                    if rebalance > 3 << BITRES && itheta != 0 { sbits += rebalance - (3 << BITRES); }
                    cm |= self.quant_band(i, ys, None, n, sbits, bb, tf_change, next_lowband2, lm, None, next_level, side_gain, fill >> bb) << shift_side;
                } else {
                    cm = self.quant_band(i, ys, None, n, sbits, bb, tf_change, next_lowband2, lm, None, next_level, side_gain, fill >> bb) << shift_side;
                    rebalance = sbits - (rebalance - self.remaining_bits);
                    if rebalance > 3 << BITRES && itheta != 16384 { mbits += rebalance - (3 << BITRES); }
                    cm |= self.quant_band(i, xm, None, n, mbits, bb, tf_change, lowband, lm, next_lowband_out1, next_level, mid_gain, fill);
                }
                if stereo {
                    stereo_merge(xm, ys, mid, n);
                    if inv { for v in ys.iter_mut().take(n) { *v = v.wrapping_neg(); } }
                    return cm;
                }
            }
        } else {
            let mut q = bits2pulses(i, lm, b);
            let mut curr_bits = pulses2bits(i, lm, q);
            self.remaining_bits -= curr_bits;
            while self.remaining_bits < 0 && q > 0 {
                self.remaining_bits += curr_bits;
                q -= 1;
                curr_bits = pulses2bits(i, lm, q);
                self.remaining_bits -= curr_bits;
            }
            if q != 0 {
                let k = get_pulses(q);
                cm = alg_unquant(x, n, k as usize, self.spread, bb, self.ec, gain);
            } else {
                let cm_mask = ((1u64 << bb) - 1) as u32;
                fill &= cm_mask;
                if fill == 0 {
                    for v in x.iter_mut().take(n) { *v = 0; }
                } else {
                    match self.low(lowband, n) {
                        None => {
                            for v in x.iter_mut().take(n) {
                                self.seed = lcg_rand(self.seed);
                                *v = ((self.seed as i32) >> 20) as i16;
                            }
                            cm = cm_mask;
                        }
                        Some(_) => {
                            for j in 0..n {
                                self.seed = lcg_rand(self.seed);
                                let tmp: i32 = if self.seed & 0x8000 != 0 { 4 } else { -4 };
                                let l = self.low(lowband, n).unwrap()[j] as i32;
                                x[j] = (l + tmp) as i16;
                            }
                            cm = fill;
                        }
                    }
                    renormalise_vector(&mut x[..n], gain);
                }
            }
        }
        if level == 0 {
            return self.finish_mono(x, n0, n_b, n_b0, b0, recombine, time_divide, long_blocks, lowband_out, cm);
        }
        cm
    }

    /// Undoes a mono band's reorganisation and keeps it for folding (the end of quant_band at level 0).
    #[allow(clippy::too_many_arguments)]
    fn finish_mono(&mut self, x: &mut [i16], n0: usize, mut n_b: usize, n_b0: usize, b0: usize, recombine: i32, time_divide: i32,
                   long_blocks: bool, lowband_out: Option<usize>, mut cm: u32) -> u32 {
        if b0 > 1 { interleave_hadamard(x, n_b >> recombine, b0 << recombine, long_blocks); }
        n_b = n_b0;
        let mut bb = b0;
        for _ in 0..time_divide {
            bb >>= 1;
            n_b <<= 1;
            cm |= cm >> bb;
            haar1(x, n_b, bb);
        }
        for k in 0..recombine {
            const BIT_DEINTERLEAVE: [u32; 16] = [0x00, 0x03, 0x0C, 0x0F, 0x30, 0x33, 0x3C, 0x3F, 0xC0, 0xC3, 0xCC, 0xCF, 0xF0, 0xF3, 0xFC, 0xFF];
            cm = BIT_DEINTERLEAVE[(cm & 0xF) as usize];
            haar1(x, n0 >> k, 1 << k);
        }
        bb <<= recombine;
        if let Some(o) = lowband_out {
            let nn = celt_sqrt(shl32(n0 as i32, 22));
            for j in 0..n0 { self.norm[o + j] = mult16_16_q15(nn, x[j] as i32) as i16; }
        }
        cm & ((1u64 << bb) - 1) as u32
    }
}

#[allow(clippy::too_many_arguments)]
fn quant_all_bands(start: usize, end: usize, x_buf: &mut [i16], c: usize, collapse: &mut [u8], pulses: &[i32], short_blocks: bool,
                   spread: i32, mut dual_stereo: bool, intensity: usize, tf_res: &[i32], total_bits: i32, mut balance: i32,
                   ec: &mut Range, lm: i32, coded_bands: usize, seed: &mut u32) {
    let m = 1usize << lm;
    let bb = if short_blocks { m } else { 1 };
    let nn = m * SHORT_MDCT;
    let norm_len = m * eb(NB_EBANDS) as usize;
    let mut st = Bands { ec, remaining_bits: 0, seed: *seed, norm: vec![0i16; c * norm_len], scratch: [0; 176], spread, intensity };
    let norm2 = norm_len;
    let mut lowband_offset = 0usize;
    let mut update_lowband = true;
    let (xs, ys) = x_buf.split_at_mut(nn);
    for i in start..end {
        let lo = m * eb(i) as usize;
        let n = m * eb(i + 1) as usize - lo;
        let tell = st.ec.tell_frac() as i32;
        if i != start { balance -= tell; }
        st.remaining_bits = total_bits - tell - 1;
        let b = if i + 1 <= coded_bands {
            let curr_balance = balance / (3.min(coded_bands as i32 - i as i32));
            0.max(16383.min((st.remaining_bits + 1).min(pulses[i] + curr_balance)))
        } else { 0 };
        // RFC 8251 section 9: the second band may fold from a repeated first band.
        if (m as i32 * eb(i) - n as i32 >= m as i32 * eb(start) || i == start + 1) && (update_lowband || lowband_offset == 0) {
            lowband_offset = i;
        }
        if i == start + 1 {
            let n1 = m * (eb(start + 1) - eb(start)) as usize;
            let n2 = m * (eb(start + 2) - eb(start + 1)) as usize;
            let offset = m * eb(start) as usize;
            if n2 > n1 {
                st.norm.copy_within(offset + 2 * n1 - n2..offset + n1, offset + n1);
                if c == 2 { st.norm.copy_within(norm2 + offset + 2 * n1 - n2..norm2 + offset + n1, norm2 + offset + n1); }
            }
        }
        let tf_change = tf_res[i];
        let mut effective_lowband: isize = -1;
        let (mut x_cm, mut y_cm): (u32, u32);
        if lowband_offset != 0 && (spread != SPREAD_AGGRESSIVE || bb > 1 || tf_change < 0) {
            effective_lowband = (m as i32 * eb(start)).max(m as i32 * eb(lowband_offset) - n as i32) as isize;
            let mut fold_start = lowband_offset;
            loop { fold_start -= 1; if (m as i32 * eb(fold_start)) as isize <= effective_lowband { break; } }
            let mut fold_end = lowband_offset - 1;
            loop { fold_end += 1; if !(fold_end < i && ((m as i32 * eb(fold_end)) as isize) < effective_lowband + n as isize) { break; } }
            x_cm = 0;
            y_cm = 0;
            let mut fold_i = fold_start;
            loop {
                x_cm |= collapse[fold_i * c] as u32;
                y_cm |= collapse[fold_i * c + c - 1] as u32;
                fold_i += 1;
                if fold_i >= fold_end { break; }
            }
        } else {
            x_cm = (1 << bb) - 1;
            y_cm = x_cm;
        }
        if dual_stereo && i == intensity {
            dual_stereo = false;
            for j in m * eb(start) as usize..lo {
                st.norm[j] = ((st.norm[j] as i32 + st.norm[norm2 + j] as i32) >> 1) as i16;
            }
        }
        let low = |o: usize| if effective_lowband != -1 { Low::Norm(o + effective_lowband as usize) } else { Low::None };
        let xb = &mut xs[lo..lo + n];
        if dual_stereo {
            let yb = &mut ys[lo..lo + n];
            x_cm = st.quant_band(i, xb, None, n, b / 2, bb, tf_change, low(0), lm, Some(lo), 0, Q15ONE, x_cm);
            y_cm = st.quant_band(i, yb, None, n, b / 2, bb, tf_change, low(norm2), lm, Some(norm2 + lo), 0, Q15ONE, y_cm);
        } else {
            let yb = if c == 2 { Some(&mut ys[lo..lo + n]) } else { None };
            x_cm = st.quant_band(i, xb, yb, n, b, bb, tf_change, low(0), lm, Some(lo), 0, Q15ONE, x_cm | y_cm);
            y_cm = x_cm;
        }
        collapse[i * c] = x_cm as u8;
        collapse[i * c + c - 1] = y_cm as u8;
        balance += pulses[i] + tell;
        update_lowband = b > (n as i32) << BITRES;
    }
    *seed = st.seed;
}

// ---- Energy (quant_bands.c, laplace.c) ----

fn laplace_decode(dec: &mut Range, fs0: u32, decay: i32) -> i32 {
    let mut val = 0i32;
    let fm = dec.decode_bin(15);
    let mut fl = 0u32;
    let mut fs = fs0;
    if fm >= fs {
        val += 1;
        fl = fs;
        fs = (((32768 - 32 - fs) * (16384 - decay) as u32) >> 15) + 1;
        while fs > 1 && fm >= fl + 2 * fs {
            fs *= 2;
            fl += fs;
            fs = (((fs - 2) as i32 * decay) >> 15) as u32;
            fs += 1;
            val += 1;
        }
        if fs <= 1 {
            let di = (fm - fl) >> 1;
            val += di as i32;
            fl += 2 * di;
        }
        if fm < fl + fs { val = -val; } else { fl += fs; }
    }
    dec.update(fl, (fl + fs).min(32768), 32768);
    val
}

fn unquant_coarse_energy(start: usize, end: usize, old: &mut [i16; 42], intra: bool, dec: &mut Range, c: usize, lm: i32) {
    let model = &t::E_PROB_MODEL[(lm as usize * 2 + intra as usize) * 42..];
    let mut prev = [0i32; 2];
    let (coef, beta) = if intra { (0, BETA_INTRA) } else { (PRED_COEF[lm as usize], BETA_COEF[lm as usize]) };
    let budget = dec.storage() as i32 * 8;
    for i in start..end {
        for ch in 0..c {
            let tell = dec.tell();
            let qi = if budget - tell >= 15 {
                let pi = 2 * i.min(20);
                laplace_decode(dec, (model[pi] as u32) << 7, (model[pi + 1] as i32) << 6)
            } else if budget - tell >= 2 {
                let qi = dec.icdf(&SMALL_ENERGY_ICDF, 2) as i32;
                (qi >> 1) ^ -(qi & 1)
            } else if budget - tell >= 1 {
                -(dec.bit_logp(1) as i32)
            } else { -1 };
            let q = shl32(qi, DB_SHIFT);
            let k = i + ch * NB_EBANDS;
            old[k] = old[k].max(-(9 << DB_SHIFT));
            let mut tmp = pshr32(mult16_16(coef, old[k] as i32), 8).wrapping_add(prev[ch]).wrapping_add(shl32(q, 7));
            tmp = tmp.max(-(28 << (DB_SHIFT + 7)));
            old[k] = pshr32(tmp, 7) as i16;
            prev[ch] = prev[ch].wrapping_add(shl32(q, 7)).wrapping_sub(mult16_16(beta, pshr32(q, 8)));
        }
    }
}

fn unquant_fine_energy(start: usize, end: usize, old: &mut [i16; 42], fine: &[i32], dec: &mut Range, c: usize) {
    for i in start..end {
        if fine[i] <= 0 { continue; }
        for ch in 0..c {
            let q2 = dec.bits(fine[i] as u32) as i32;
            let offset = sub16((shl32(q2, DB_SHIFT) + 512) >> fine[i], 512);
            let k = i + ch * NB_EBANDS;
            old[k] = (old[k] as i32 + offset) as i16;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn unquant_energy_finalise(start: usize, end: usize, old: &mut [i16; 42], fine: &[i32], prio_of: &[i32], mut bits_left: i32, dec: &mut Range, c: usize) {
    for prio in 0..2 {
        let mut i = start;
        while i < end && bits_left >= c as i32 {
            if fine[i] >= MAX_FINE_BITS || prio_of[i] != prio { i += 1; continue; }
            for ch in 0..c {
                let q2 = dec.bits(1) as i32;
                let offset = ex16(shl16(q2, DB_SHIFT) - 512) >> (fine[i] + 1);
                let k = i + ch * NB_EBANDS;
                old[k] = (old[k] as i32 + offset) as i16;
                bits_left -= 1;
            }
            i += 1;
        }
    }
}

fn log2amp(start: usize, end: usize, band_e: &mut [i32; 42], old: &[i16; 42], c: usize) {
    for ch in 0..c {
        for i in 0..start { band_e[i + ch * NB_EBANDS] = 0; }
        for i in start..end {
            let lg = add16(old[i + ch * NB_EBANDS] as i32, shl16(t::E_MEANS[i] as i32, 6));
            band_e[i + ch * NB_EBANDS] = pshr32(celt_exp2(lg), 4);
        }
        for i in end..NB_EBANDS { band_e[i + ch * NB_EBANDS] = 0; }
    }
}

// ---- Allocation (rate.c) ----

#[allow(clippy::too_many_arguments)]
fn interp_bits2pulses(start: usize, end: usize, skip_start: usize, bits1: &[i32], bits2: &[i32], thresh: &[i32], cap: &[i32], mut total: i32,
                      balance_out: &mut i32, skip_rsv: i32, intensity: &mut usize, mut intensity_rsv: i32, dual_stereo: &mut bool,
                      mut dual_stereo_rsv: i32, bits: &mut [i32], ebits: &mut [i32], fine_priority: &mut [i32], c: i32, lm: i32,
                      ec: &mut Range) -> usize {
    let alloc_floor = c << BITRES;
    let stereo = (c > 1) as i32;
    let log_m = lm << BITRES;
    let (mut lo, mut hi) = (0i32, 1i32 << ALLOC_STEPS);
    for _ in 0..ALLOC_STEPS {
        let mid = (lo + hi) >> 1;
        let mut psum = 0i32;
        let mut done = false;
        for j in (start..end).rev() {
            let tmp = bits1[j] + (mid * bits2[j] >> ALLOC_STEPS);
            if tmp >= thresh[j] || done {
                done = true;
                psum += tmp.min(cap[j]);
            } else if tmp >= alloc_floor {
                psum += alloc_floor;
            }
        }
        if psum > total { hi = mid; } else { lo = mid; }
    }
    let mut psum = 0i32;
    let mut done = false;
    for j in (start..end).rev() {
        let mut tmp = bits1[j] + (lo * bits2[j] >> ALLOC_STEPS);
        if tmp < thresh[j] && !done {
            tmp = if tmp >= alloc_floor { alloc_floor } else { 0 };
        } else { done = true; }
        tmp = tmp.min(cap[j]);
        bits[j] = tmp;
        psum += tmp;
    }
    let mut coded_bands = end;
    loop {
        let j = coded_bands - 1;
        if j <= skip_start {
            total += skip_rsv;
            break;
        }
        let mut left = total - psum;
        let percoeff = left / (eb(coded_bands) - eb(start));
        left -= (eb(coded_bands) - eb(start)) * percoeff;
        let rem = (left - (eb(j) - eb(start))).max(0);
        let band_width = eb(coded_bands) - eb(j);
        let mut band_bits = bits[j] + percoeff * band_width + rem;
        if band_bits >= thresh[j].max(alloc_floor + (1 << BITRES)) {
            if ec.bit_logp(1) { break; }
            psum += 1 << BITRES;
            band_bits -= 1 << BITRES;
        }
        psum -= bits[j] + intensity_rsv;
        if intensity_rsv > 0 { intensity_rsv = t::LOG2_FRAC_TABLE[j - start] as i32; }
        psum += intensity_rsv;
        if band_bits >= alloc_floor {
            psum += alloc_floor;
            bits[j] = alloc_floor;
        } else {
            bits[j] = 0;
        }
        coded_bands -= 1;
    }
    if intensity_rsv > 0 {
        *intensity = start + ec.uint((coded_bands + 1 - start) as u32) as usize;
    } else {
        *intensity = 0;
    }
    if *intensity <= start {
        total += dual_stereo_rsv;
        dual_stereo_rsv = 0;
    }
    *dual_stereo = if dual_stereo_rsv > 0 { ec.bit_logp(1) } else { false };
    let mut left = total - psum;
    let percoeff = left / (eb(coded_bands) - eb(start));
    left -= (eb(coded_bands) - eb(start)) * percoeff;
    for j in start..coded_bands { bits[j] += percoeff * (eb(j + 1) - eb(j)); }
    for j in start..coded_bands {
        let tmp = left.min(eb(j + 1) - eb(j));
        bits[j] += tmp;
        left -= tmp;
    }
    let mut balance = 0i32;
    let mut j = start;
    while j < coded_bands {
        let n0 = eb(j + 1) - eb(j);
        let n = n0 << lm;
        bits[j] += balance;
        let mut excess;
        if n > 1 {
            excess = (bits[j] - cap[j]).max(0);
            bits[j] -= excess;
            let den = c * n + (if c == 2 && n > 2 && !*dual_stereo && j < *intensity { 1 } else { 0 });
            let nclogn = den * (t::LOGN[j] as i32 + log_m);
            let mut offset = (nclogn >> 1) - den * FINE_OFFSET;
            if n == 2 { offset += den << BITRES >> 2; }
            if bits[j] + offset < den * 2 << BITRES {
                offset += nclogn >> 2;
            } else if bits[j] + offset < den * 3 << BITRES {
                offset += nclogn >> 3;
            }
            ebits[j] = 0.max((bits[j] + offset + (den << (BITRES - 1))) / (den << BITRES));
            if c * ebits[j] > (bits[j] >> BITRES) { ebits[j] = bits[j] >> stereo >> BITRES; }
            ebits[j] = ebits[j].min(MAX_FINE_BITS);
            fine_priority[j] = (ebits[j] * (den << BITRES) >= bits[j] + offset) as i32;
            bits[j] -= c * ebits[j] << BITRES;
        } else {
            excess = 0.max(bits[j] - (c << BITRES));
            bits[j] -= excess;
            ebits[j] = 0;
            fine_priority[j] = 1;
        }
        if excess > 0 {
            let extra_fine = (excess >> (stereo + BITRES as i32)).min(MAX_FINE_BITS - ebits[j]);
            ebits[j] += extra_fine;
            let extra_bits = extra_fine * c << BITRES;
            fine_priority[j] = (extra_bits >= excess - balance) as i32;
            excess -= extra_bits;
        }
        balance = excess;
        j += 1;
    }
    *balance_out = balance;
    while j < end {
        ebits[j] = bits[j] >> stereo >> BITRES;
        bits[j] = 0;
        fine_priority[j] = (ebits[j] < 1) as i32;
        j += 1;
    }
    coded_bands
}

#[allow(clippy::too_many_arguments)]
fn compute_allocation(start: usize, end: usize, offsets: &[i32], cap: &[i32], alloc_trim: i32, intensity: &mut usize, dual_stereo: &mut bool,
                      total: i32, balance: &mut i32, pulses: &mut [i32], ebits: &mut [i32], fine_priority: &mut [i32], c: i32, lm: i32,
                      ec: &mut Range) -> usize {
    let mut total = total.max(0);
    let mut skip_start = start;
    let skip_rsv = if total >= 1 << BITRES { 1 << BITRES } else { 0 };
    total -= skip_rsv;
    let (mut intensity_rsv, mut dual_stereo_rsv) = (0, 0);
    if c == 2 {
        intensity_rsv = t::LOG2_FRAC_TABLE[end - start] as i32;
        if intensity_rsv > total {
            intensity_rsv = 0;
        } else {
            total -= intensity_rsv;
            dual_stereo_rsv = if total >= 1 << BITRES { 1 << BITRES } else { 0 };
            total -= dual_stereo_rsv;
        }
    }
    let mut bits1 = [0i32; NB_EBANDS];
    let mut bits2 = [0i32; NB_EBANDS];
    let mut thresh = [0i32; NB_EBANDS];
    let mut trim_offset = [0i32; NB_EBANDS];
    for j in start..end {
        let w = eb(j + 1) - eb(j);
        thresh[j] = (c << BITRES).max((3 * w << lm << BITRES) >> 4);
        trim_offset[j] = c * w * (alloc_trim - 5 - lm) * (end as i32 - j as i32 - 1) * (1 << (lm + BITRES as i32)) >> 6;
        if w << lm == 1 { trim_offset[j] -= c << BITRES; }
    }
    let alloc = |v: i32, j: usize| t::BAND_ALLOCATION[v as usize * NB_EBANDS + j] as i32;
    let (mut lo, mut hi) = (1i32, NB_ALLOC_VECTORS - 1);
    loop {
        let mut done = false;
        let mut psum = 0;
        let mid = (lo + hi) >> 1;
        for j in (start..end).rev() {
            let n = eb(j + 1) - eb(j);
            let mut bitsj = c * n * alloc(mid, j) << lm >> 2;
            if bitsj > 0 { bitsj = 0.max(bitsj + trim_offset[j]); }
            bitsj += offsets[j];
            if bitsj >= thresh[j] || done {
                done = true;
                psum += bitsj.min(cap[j]);
            } else if bitsj >= c << BITRES {
                psum += c << BITRES;
            }
        }
        if psum > total { hi = mid - 1; } else { lo = mid + 1; }
        if lo > hi { break; }
    }
    hi = lo;
    lo -= 1;
    for j in start..end {
        let n = eb(j + 1) - eb(j);
        let mut bits1j = c * n * alloc(lo, j) << lm >> 2;
        let mut bits2j = if hi >= NB_ALLOC_VECTORS { cap[j] } else { c * n * alloc(hi, j) << lm >> 2 };
        if bits1j > 0 { bits1j = 0.max(bits1j + trim_offset[j]); }
        if bits2j > 0 { bits2j = 0.max(bits2j + trim_offset[j]); }
        if lo > 0 { bits1j += offsets[j]; }
        bits2j += offsets[j];
        if offsets[j] > 0 { skip_start = j; }
        bits2j = 0.max(bits2j - bits1j);
        bits1[j] = bits1j;
        bits2[j] = bits2j;
    }
    interp_bits2pulses(start, end, skip_start, &bits1, &bits2, &thresh, cap, total, balance, skip_rsv, intensity, intensity_rsv,
                       dual_stereo, dual_stereo_rsv, pulses, ebits, fine_priority, c, lm, ec)
}

// ---- Synthesis helpers (celt.c, pitch.c, celt_lpc.c) ----

fn denormalise_bands(x: &[i16], freq: &mut [i32], band_e: &[i32; 42], end: usize, c: usize, m: usize) {
    let n = m * SHORT_MDCT;
    for ch in 0..c {
        let f = &mut freq[ch * n..(ch + 1) * n];
        let xs = &x[ch * n..];
        let mut k = 0usize;
        for i in 0..end {
            let g = band_e[i + ch * NB_EBANDS] >> 1;
            let band_end = m * eb(i + 1) as usize;
            let mut j = m * eb(i) as usize;
            while j < band_end {
                f[k] = shl32(mult16_32_q15(xs[k] as i32, g), 2);
                k += 1;
                j += 1;
            }
        }
        for v in f.iter_mut().skip(m * eb(end) as usize) { *v = 0; }
    }
}

#[allow(clippy::too_many_arguments)]
fn comb_filter(y: &[Cell<i32>], yo: usize, x: &[Cell<i32>], xo: usize, t0: i32, t1: i32, n: usize, g0: i32, g1: i32, tapset0: usize,
               tapset1: usize, window: bool, overlap: usize) {
    const GAINS: [[i32; 3]; 3] = [[10048, 7112, 4248], [15200, 8784, 0], [26208, 3280, 0]];
    // A period below the shortest comes only with a zero gain: the taps it would read past the history add nothing.
    let (t0, t1) = (t0.max(COMBFILTER_MINPERIOD), t1.max(COMBFILTER_MINPERIOD));
    let g00 = mult16_16_q15(g0, GAINS[tapset0][0]);
    let g01 = mult16_16_q15(g0, GAINS[tapset0][1]);
    let g02 = mult16_16_q15(g0, GAINS[tapset0][2]);
    let g10 = mult16_16_q15(g1, GAINS[tapset1][0]);
    let g11 = mult16_16_q15(g1, GAINS[tapset1][1]);
    let g12 = mult16_16_q15(g1, GAINS[tapset1][2]);
    let xv = |i: usize, d: i32| x[(xo as isize + i as isize - d as isize) as usize].get();
    let overlap = if window { overlap } else { 0 };
    for i in 0..overlap {
        let wi = t::WINDOW[i] as i32;
        let f = mult16_16_q15(wi, wi);
        let a = |g: i32| mult16_16_q15(Q15ONE - f, g);
        let b = |g: i32| mult16_16_q15(f, g);
        let v = xv(i, 0)
            .wrapping_add(mult16_32_q15(a(g00), xv(i, t0)))
            .wrapping_add(mult16_32_q15(a(g01), xv(i, t0 + 1)))
            .wrapping_add(mult16_32_q15(a(g01), xv(i, t0 - 1)))
            .wrapping_add(mult16_32_q15(a(g02), xv(i, t0 + 2)))
            .wrapping_add(mult16_32_q15(a(g02), xv(i, t0 - 2)))
            .wrapping_add(mult16_32_q15(b(g10), xv(i, t1)))
            .wrapping_add(mult16_32_q15(b(g11), xv(i, t1 + 1)))
            .wrapping_add(mult16_32_q15(b(g11), xv(i, t1 - 1)))
            .wrapping_add(mult16_32_q15(b(g12), xv(i, t1 + 2)))
            .wrapping_add(mult16_32_q15(b(g12), xv(i, t1 - 2)));
        y[yo + i].set(v);
    }
    for i in overlap..n {
        let v = xv(i, 0)
            .wrapping_add(mult16_32_q15(g10, xv(i, t1)))
            .wrapping_add(mult16_32_q15(g11, xv(i, t1 + 1)))
            .wrapping_add(mult16_32_q15(g11, xv(i, t1 - 1)))
            .wrapping_add(mult16_32_q15(g12, xv(i, t1 + 2)))
            .wrapping_add(mult16_32_q15(g12, xv(i, t1 - 2)));
        y[yo + i].set(v);
    }
}

fn celt_lpc(lpc_out: &mut [i16], ac: &[i32], p: usize) {
    let mut lpc = [0i32; LPC_ORDER];
    let mut error = ac[0];
    if ac[0] != 0 {
        for i in 0..p {
            let mut rr = 0i32;
            for j in 0..i { rr = rr.wrapping_add(mult32_32_q31(lpc[j], ac[i - j])); }
            rr = rr.wrapping_add(ac[i + 1] >> 3);
            let r = frac_div32(shl32(rr, 3), error).wrapping_neg();
            lpc[i] = r >> 3;
            for j in 0..(i + 1) >> 1 {
                let tmp1 = lpc[j];
                let tmp2 = lpc[i - 1 - j];
                lpc[j] = tmp1.wrapping_add(mult32_32_q31(r, tmp2));
                lpc[i - 1 - j] = tmp2.wrapping_add(mult32_32_q31(r, tmp1));
            }
            error = error.wrapping_sub(mult32_32_q31(mult32_32_q31(r, r), error));
            if error < ac[0] >> 10 { break; }
        }
    }
    for i in 0..p { lpc_out[i] = round16(lpc[i], 16) as i16; }
}

fn celt_fir(x: &mut [i16], num: &[i16], n: usize, ord: usize, mem: &mut [i16]) {
    for i in 0..n {
        let mut sum = shl32(x[i] as i32, SIG_SHIFT);
        for j in 0..ord { sum = sum.wrapping_add(mult16_16(num[j] as i32, mem[j] as i32)); }
        for j in (1..ord).rev() { mem[j] = mem[j - 1]; }
        mem[0] = x[i];
        x[i] = round16(sum, SIG_SHIFT) as i16;
    }
}

fn celt_iir(x: &mut [i32], den: &[i16], n: usize, ord: usize, mem: &mut [i16]) {
    for i in 0..n {
        let mut sum = x[i];
        for j in 0..ord { sum = sum.wrapping_sub(mult16_16(den[j] as i32, mem[j] as i32)); }
        for j in (1..ord).rev() { mem[j] = mem[j - 1]; }
        mem[0] = round16(sum, SIG_SHIFT) as i16;
        x[i] = sum;
    }
}

fn celt_autocorr(x: &[i16], ac: &mut [i32], window: bool, overlap: usize, lag: usize, n: usize) {
    let mut xx = vec![0i16; n];
    xx.copy_from_slice(&x[..n]);
    if window {
        for i in 0..overlap {
            xx[i] = mult16_16_q15(x[i] as i32, t::WINDOW[i] as i32) as i16;
            xx[n - i - 1] = mult16_16_q15(x[n - i - 1] as i32, t::WINDOW[i] as i32) as i16;
        }
    }
    let mut ac0 = 0i32;
    for &v in xx.iter() { ac0 = ac0.wrapping_add(mult16_16(v as i32, v as i32) >> 9); }
    ac0 = ac0.wrapping_add(1 + n as i32);
    let mut shift = celt_ilog2(ac0) - 30 + 10;
    shift = (shift + 1) / 2;
    for v in xx.iter_mut() { *v = vshr32(*v as i32, shift) as i16; }
    for l in (0..=lag).rev() {
        let mut d = 0i32;
        for i in l..n { d = d.wrapping_add((xx[i] as i32).wrapping_mul(xx[i - l] as i32)); }
        ac[l] = d;
    }
    ac[0] = ac[0].wrapping_add(10);
}

fn find_best_pitch(xcorr: &[i32], y: &[i16], len: usize, max_pitch: usize, best: &mut [usize; 2], yshift: u32, maxcorr: i32) {
    let mut syy = 1i32;
    let mut best_num = [-1i32; 2];
    let mut best_den = [0i32; 2];
    let xshift = celt_ilog2(maxcorr) - 14;
    *best = [0, 1];
    for j in 0..len { syy = mac16_16(syy, y[j] as i32, y[j] as i32); }
    for i in 0..max_pitch {
        if xcorr[i] > 0 {
            let xcorr16 = ex16(vshr32(xcorr[i], xshift));
            let num = ex16(mult16_16_q15(xcorr16, xcorr16));
            if mult16_32_q15(num, best_den[1]) > mult16_32_q15(best_num[1], syy) {
                if mult16_32_q15(num, best_den[0]) > mult16_32_q15(best_num[0], syy) {
                    best_num[1] = best_num[0];
                    best_den[1] = best_den[0];
                    best[1] = best[0];
                    best_num[0] = num;
                    best_den[0] = syy;
                    best[0] = i;
                } else {
                    best_num[1] = num;
                    best_den[1] = syy;
                    best[1] = i;
                }
            }
        }
        syy = syy.wrapping_add((mult16_16(y[i + len] as i32, y[i + len] as i32) >> yshift) - (mult16_16(y[i] as i32, y[i] as i32) >> yshift));
        syy = syy.max(1);
    }
}

fn pitch_downsample(x: &[&[i32]], x_lp: &mut [i16], len: usize) {
    let mut ac = [0i32; 5];
    let mut tmp = Q15ONE;
    let mut lpc = [0i16; 4];
    let mut mem = [0i16; 4];
    let half = |v: i32| v >> 1;
    for i in 1..len >> 1 {
        x_lp[i] = (half(half(x[0][2 * i - 1].wrapping_add(x[0][2 * i + 1])).wrapping_add(x[0][2 * i])) >> (SIG_SHIFT + 3)) as i16;
    }
    x_lp[0] = (half(half(x[0][1]).wrapping_add(x[0][0])) >> (SIG_SHIFT + 3)) as i16;
    if x.len() == 2 {
        for i in 1..len >> 1 {
            let v = half(half(x[1][2 * i - 1].wrapping_add(x[1][2 * i + 1])).wrapping_add(x[1][2 * i])) >> (SIG_SHIFT + 3);
            x_lp[i] = (x_lp[i] as i32 + v) as i16;
        }
        x_lp[0] = (x_lp[0] as i32 + (half(half(x[1][1]).wrapping_add(x[1][0])) >> (SIG_SHIFT + 3))) as i16;
    }
    celt_autocorr(x_lp, &mut ac, false, 0, 4, len >> 1);
    ac[0] = ac[0].wrapping_add(ac[0] >> 13);
    for i in 1..=4 { ac[i] = ac[i].wrapping_sub(mult16_32_q15(2 * (i * i) as i32, ac[i])); }
    celt_lpc(&mut lpc, &ac, 4);
    for l in lpc.iter_mut() {
        tmp = mult16_16_q15(29491, tmp);
        *l = mult16_16_q15(*l as i32, tmp) as i16;
    }
    celt_fir(x_lp, &lpc, len >> 1, 4, &mut mem);
    mem[0] = 0;
    lpc[0] = 3277;
    celt_fir(x_lp, &lpc, len >> 1, 1, &mut mem);
}

fn pitch_search(x_lp: &[i16], y: &[i16], len: usize, max_pitch: usize) -> i32 {
    let lag = len + max_pitch;
    let mut x_lp4 = vec![0i16; len >> 2];
    let mut y_lp4 = vec![0i16; lag >> 2];
    let mut xcorr = vec![0i32; max_pitch >> 1];
    let mut best = [0usize; 2];
    for j in 0..len >> 2 { x_lp4[j] = x_lp[2 * j]; }
    for j in 0..lag >> 2 { y_lp4[j] = y[2 * j]; }
    let mut shift = celt_ilog2(1.max(celt_maxabs16(&x_lp4).max(celt_maxabs16(&y_lp4)))) - 11;
    if shift > 0 {
        for v in x_lp4.iter_mut() { *v >>= shift; }
        for v in y_lp4.iter_mut() { *v >>= shift; }
        shift *= 2;
    } else {
        shift = 0;
    }
    let mut maxcorr = 1i32;
    for i in 0..max_pitch >> 2 {
        let mut sum = 0i32;
        for j in 0..len >> 2 { sum = mac16_16(sum, x_lp4[j] as i32, y_lp4[i + j] as i32); }
        xcorr[i] = sum.max(-1);
        maxcorr = maxcorr.max(sum);
    }
    find_best_pitch(&xcorr, &y_lp4, len >> 2, max_pitch >> 2, &mut best, 0, maxcorr);
    maxcorr = 1;
    for i in 0..max_pitch >> 1 {
        xcorr[i] = 0;
        if (i as i32 - 2 * best[0] as i32).abs() > 2 && (i as i32 - 2 * best[1] as i32).abs() > 2 { continue; }
        let mut sum = 0i32;
        for j in 0..len >> 1 { sum = sum.wrapping_add(mult16_16(x_lp[j] as i32, y[i + j] as i32) >> shift); }
        xcorr[i] = sum.max(-1);
        maxcorr = maxcorr.max(sum);
    }
    find_best_pitch(&xcorr, y, len >> 1, max_pitch >> 1, &mut best, shift as u32, maxcorr);
    let offset = if best[0] > 0 && best[0] < (max_pitch >> 1) - 1 {
        let a = xcorr[best[0] - 1];
        let b = xcorr[best[0]];
        let c = xcorr[best[0] + 1];
        if c.wrapping_sub(a) > mult16_32_q15(22938, b.wrapping_sub(a)) { 1 }
        else if a.wrapping_sub(c) > mult16_32_q15(22938, b.wrapping_sub(c)) { -1 }
        else { 0 }
    } else { 0 };
    2 * best[0] as i32 - offset
}

// ---- The decoder (celt.c) ----

/// A CELT decoder of one or two channels at 48 kHz.
pub struct Celt {
    channels: usize,
    /// The channels coded in the stream (CELT_SET_CHANNELS).
    pub stream_channels: usize,
    /// The first and the end band decoded (CELT_SET_START_BAND, CELT_SET_END_BAND).
    pub start: usize,
    pub end: usize,
    /// The final state of the range decoder (OPUS_GET_FINAL_RANGE).
    pub rng: u32,
    pub error: bool,
    last_pitch_index: i32,
    loss_count: i32,
    postfilter_period: i32,
    postfilter_period_old: i32,
    postfilter_gain: i32,
    postfilter_gain_old: i32,
    postfilter_tapset: usize,
    postfilter_tapset_old: usize,
    preemph_mem: [i32; 2],
    decode_mem: Vec<i32>,
    lpc: [[i16; LPC_ORDER]; 2],
    old_band_e: [i16; 42],
    old_log_e: [i16; 42],
    old_log_e2: [i16; 42],
    background_log_e: [i16; 42],
}

const CHANNEL_MEM: usize = DECODE_BUFFER_SIZE + OVERLAP;

impl Celt {
    pub fn new(channels: usize) -> Self {
        let mut c = Celt {
            channels, stream_channels: channels, start: 0, end: NB_EBANDS, rng: 0, error: false, last_pitch_index: 0, loss_count: 0,
            postfilter_period: 0, postfilter_period_old: 0, postfilter_gain: 0, postfilter_gain_old: 0, postfilter_tapset: 0,
            postfilter_tapset_old: 0, preemph_mem: [0; 2], decode_mem: vec![0; channels * CHANNEL_MEM], lpc: [[0; LPC_ORDER]; 2],
            old_band_e: [0; 42], old_log_e: [0; 42], old_log_e2: [0; 42], background_log_e: [0; 42],
        };
        c.reset();
        c
    }

    /// OPUS_RESET_STATE.
    pub fn reset(&mut self) {
        self.rng = 0;
        self.error = false;
        self.last_pitch_index = 0;
        self.loss_count = 0;
        self.postfilter_period = 0;
        self.postfilter_period_old = 0;
        self.postfilter_gain = 0;
        self.postfilter_gain_old = 0;
        self.postfilter_tapset = 0;
        self.postfilter_tapset_old = 0;
        self.preemph_mem = [0; 2];
        for v in self.decode_mem.iter_mut() { *v = 0; }
        self.lpc = [[0; LPC_ORDER]; 2];
        self.old_band_e = [0; 42];
        self.old_log_e = [-(28 << DB_SHIFT); 42];
        self.old_log_e2 = [-(28 << DB_SHIFT); 42];
        self.background_log_e = [0; 42];
    }

    fn compute_inv_mdcts(&mut self, short_blocks: usize, freq: &[i32], c_count: usize, lm: i32, n: usize) {
        let mut x = [0i32; 960 + OVERLAP];
        for c in 0..c_count {
            let (n2, b) = if short_blocks != 0 { (SHORT_MDCT, short_blocks) } else { (n, 1) };
            for v in x[..OVERLAP].iter_mut() { *v = 0; }
            for bi in 0..b {
                let shift = if short_blocks != 0 { MAX_LM } else { MAX_LM - lm } as usize;
                mdct_backward(&freq[bi + c * n2 * b..], b, &mut x, n2 * bi, shift);
            }
            let mem = &mut self.decode_mem[c * CHANNEL_MEM..(c + 1) * CHANNEL_MEM];
            let out = DECODE_BUFFER_SIZE - n;
            for j in 0..OVERLAP { mem[out + j] = x[j].wrapping_add(mem[DECODE_BUFFER_SIZE + j]); }
            for j in OVERLAP..n { mem[out + j] = x[j]; }
            for j in 0..OVERLAP { mem[DECODE_BUFFER_SIZE + j] = x[n + j]; }
        }
    }

    fn deemphasis(&mut self, pcm: &mut [i16], n: usize, c_count: usize) {
        for c in 0..c_count {
            let mem = &self.decode_mem[c * CHANNEL_MEM..];
            let mut m = self.preemph_mem[c];
            for j in 0..n {
                let x = mem[DECODE_BUFFER_SIZE - n + j];
                let tmp = x.wrapping_add(m);
                m = mult16_32_q15(PREEMPH[0], tmp).wrapping_sub(mult16_32_q15(PREEMPH[1], x));
                let tmp = shl32(mult16_32_q15(PREEMPH[3], tmp), 2);
                pcm[j * c_count + c] = pshr32(tmp, SIG_SHIFT).clamp(-32768, 32767) as i16;
            }
            self.preemph_mem[c] = m;
        }
    }

    /// Conceals a lost frame of n samples (celt_decode_lost).
    fn decode_lost(&mut self, pcm: &mut [i16], n: usize, lm: i32) {
        let c_count = self.channels;
        let len = n + OVERLAP;
        if self.loss_count >= 5 || self.start != 0 {
            let mut band_e = [0i32; 42];
            let eff_end = self.end.min(NB_EBANDS);
            if self.loss_count >= 5 {
                let bg = self.background_log_e;
                log2amp(self.start, self.end, &mut band_e, &bg, c_count);
            } else {
                let decay = if self.loss_count == 0 { 1536 } else { 512 };
                for c in 0..c_count {
                    for i in self.start..self.end { let k = c * NB_EBANDS + i; self.old_band_e[k] = (self.old_band_e[k] as i32 - decay) as i16; }
                }
                let old = self.old_band_e;
                log2amp(self.start, self.end, &mut band_e, &old, c_count);
            }
            let mut x = vec![0i16; c_count * n];
            let mut seed = self.rng;
            for c in 0..c_count {
                for i in self.start..NB_EBANDS {
                    let boffs = n * c + ((eb(i) as usize) << lm);
                    let blen = ((eb(i + 1) - eb(i)) as usize) << lm;
                    for j in 0..blen {
                        seed = lcg_rand(seed);
                        x[boffs + j] = ((seed as i32) >> 20) as i16;
                    }
                    renormalise_vector(&mut x[boffs..boffs + blen], Q15ONE);
                }
                for v in x[c * n + ((eb(self.end) as usize) << lm)..(c + 1) * n].iter_mut() { *v = 0; }
            }
            self.rng = seed;
            let mut freq = vec![0i32; c_count * n];
            denormalise_bands(&x, &mut freq, &band_e, NB_EBANDS, c_count, 1 << lm);
            for c in 0..c_count {
                for v in freq[c * n..c * n + ((eb(self.start) as usize) << lm)].iter_mut() { *v = 0; }
                for v in freq[c * n + ((eb(eff_end) as usize) << lm)..(c + 1) * n].iter_mut() { *v = 0; }
            }
            // As the reference has it, the history is not moved before the synthesis here.
            self.compute_inv_mdcts(0, &freq, c_count, lm, n);
        } else {
            let pitch_index;
            let mut fade = Q15ONE;
            if self.loss_count == 0 {
                let mut pitch_buf = vec![0i16; DECODE_BUFFER_SIZE >> 1];
                {
                    let chans: Vec<&[i32]> = (0..c_count).map(|c| &self.decode_mem[c * CHANNEL_MEM..c * CHANNEL_MEM + DECODE_BUFFER_SIZE]).collect();
                    pitch_downsample(&chans, &mut pitch_buf, DECODE_BUFFER_SIZE);
                }
                let p = pitch_search(&pitch_buf[720 >> 1..], &pitch_buf, DECODE_BUFFER_SIZE - 720, 720 - 100);
                pitch_index = 720 - p;
                self.last_pitch_index = pitch_index;
            } else {
                pitch_index = self.last_pitch_index;
                fade = 26214;
            }
            let pitch_index = pitch_index.clamp(1, MAX_PERIOD as i32) as usize;
            for c in 0..c_count {
                let base = c * CHANNEL_MEM + DECODE_BUFFER_SIZE - MAX_PERIOD;
                let mut e = vec![0i32; MAX_PERIOD + 2 * OVERLAP];
                let mut exc = [0i16; MAX_PERIOD];
                let mut ac = [0i32; LPC_ORDER + 1];
                let mut s1 = 0i32;
                let mut mem = [0i16; LPC_ORDER];
                let mut offset = MAX_PERIOD as isize - pitch_index as isize;
                for i in 0..MAX_PERIOD { exc[i] = round16(self.decode_mem[base + i], SIG_SHIFT) as i16; }
                if self.loss_count == 0 {
                    celt_autocorr(&exc, &mut ac, true, OVERLAP, LPC_ORDER, MAX_PERIOD);
                    ac[0] = ac[0].wrapping_add(ac[0] >> 13);
                    for i in 1..=LPC_ORDER { ac[i] = ac[i].wrapping_sub(mult16_32_q15(2 * (i * i) as i32, ac[i])); }
                    let mut lpc = [0i16; LPC_ORDER];
                    celt_lpc(&mut lpc, &ac, LPC_ORDER);
                    self.lpc[c] = lpc;
                }
                for i in 0..LPC_ORDER { mem[i] = round16(self.decode_mem[base + MAX_PERIOD - 1 - i], SIG_SHIFT) as i16; }
                let lpc = self.lpc[c];
                celt_fir(&mut exc, &lpc, MAX_PERIOD, LPC_ORDER, &mut mem);
                let mut decay;
                {
                    let (mut e1, mut e2) = (1i32, 1i32);
                    let period = if pitch_index <= MAX_PERIOD / 2 { pitch_index } else { MAX_PERIOD / 2 };
                    for i in 0..period {
                        let a = exc[MAX_PERIOD - period + i] as i32;
                        let b = exc[MAX_PERIOD - 2 * period + i] as i32;
                        e1 = e1.wrapping_add(mult16_16(a, a) >> 8);
                        e2 = e2.wrapping_add(mult16_16(b, b) >> 8);
                    }
                    if e1 > e2 { e1 = e2; }
                    decay = ex16(celt_sqrt(frac_div32(e1 >> 1, e2)));
                }
                for i in 0..len + OVERLAP {
                    // The offset itself may go below zero; offset + i does not.
                    if offset + i as isize >= MAX_PERIOD as isize {
                        offset -= pitch_index as isize;
                        decay = ex16(mult16_16_q15(decay, decay));
                    }
                    let k = (offset + i as isize) as usize;
                    e[i] = shl32(mult16_16_q15(decay, exc[k] as i32), SIG_SHIFT);
                    let tmp = round16(self.decode_mem[base + k], SIG_SHIFT);
                    s1 = s1.wrapping_add(mult16_16(tmp, tmp) >> 8);
                }
                for i in 0..LPC_ORDER { mem[i] = round16(self.decode_mem[base + MAX_PERIOD - 1 - i], SIG_SHIFT) as i16; }
                for v in e[..len + OVERLAP].iter_mut() { *v = mult16_32_q15(fade, *v); }
                celt_iir(&mut e, &lpc, len + OVERLAP, LPC_ORDER, &mut mem);
                {
                    let mut s2 = 0i32;
                    for &v in e[..len + OVERLAP].iter() {
                        let tmp = round16(v, SIG_SHIFT);
                        s2 = s2.wrapping_add(mult16_16(tmp, tmp) >> 8);
                    }
                    if s1 <= s2 >> 2 {
                        for v in e[..len + OVERLAP].iter_mut() { *v = 0; }
                    } else if s1 < s2 {
                        let ratio = celt_sqrt(frac_div32((s1 >> 1) + 1, s2 + 1));
                        for v in e[..len + OVERLAP].iter_mut() { *v = mult16_32_q15(ratio, *v); }
                    }
                }
                {
                    let cells = Cell::from_mut(&mut self.decode_mem[..]).as_slice_of_cells();
                    comb_filter(cells, base + MAX_PERIOD, cells, base + MAX_PERIOD, self.postfilter_period, self.postfilter_period, OVERLAP,
                                self.postfilter_gain, self.postfilter_gain, self.postfilter_tapset, self.postfilter_tapset, false, 0);
                }
                self.decode_mem.copy_within(base + n..base + MAX_PERIOD + OVERLAP, base);
                for i in 0..OVERLAP / 2 {
                    let w = &t::WINDOW;
                    let tmp = mult16_32_q15(w[i] as i32, e[n + OVERLAP - 1 - i]).wrapping_add(mult16_32_q15(w[OVERLAP - i - 1] as i32, e[n + i]));
                    self.decode_mem[base + MAX_PERIOD + i] = mult16_32_q15(w[OVERLAP - i - 1] as i32, tmp);
                    self.decode_mem[base + MAX_PERIOD + OVERLAP - i - 1] = mult16_32_q15(w[i] as i32, tmp);
                }
                for i in 0..n { self.decode_mem[base + MAX_PERIOD - n + i] = e[i]; }
                {
                    let ecells = Cell::from_mut(&mut e[..]).as_slice_of_cells();
                    let mcells = Cell::from_mut(&mut self.decode_mem[..]).as_slice_of_cells();
                    comb_filter(ecells, 0, mcells, base + MAX_PERIOD, self.postfilter_period, self.postfilter_period, OVERLAP,
                                -self.postfilter_gain, -self.postfilter_gain, self.postfilter_tapset, self.postfilter_tapset, false, 0);
                }
                for i in 0..OVERLAP { self.decode_mem[base + MAX_PERIOD + i] = e[i]; }
            }
        }
        self.deemphasis(pcm, n, c_count);
        self.loss_count += 1;
    }

    /// Decodes one frame of `frame_size` samples a channel into `pcm` (interleaved), from `data` or, with `dec`, from a
    /// range decoder that a SILK layer shares; `None` conceals a lost frame (celt_decode_with_ec).
    pub fn decode<'a>(&mut self, data: Option<&'a [u8]>, pcm: &mut [i16], frame_size: usize, dec: Option<&mut Range<'a>>) -> Result<usize, ()> {
        let cc = self.channels;
        let c_count = self.stream_channels;
        let mut lm = 0i32;
        while lm <= MAX_LM && (SHORT_MDCT << lm) != frame_size { lm += 1; }
        if lm > MAX_LM { return Err(()); }
        let m = 1usize << lm;
        let n = m * SHORT_MDCT;
        let len = data.map_or(0, |d| d.len());
        if len > 1275 { return Err(()); }
        let eff_end = self.end.min(NB_EBANDS);
        if data.is_none() || len <= 1 {
            self.decode_lost(pcm, n, lm);
            return Ok(frame_size);
        }
        let data = data.unwrap();
        let mut own;
        let dec: &mut Range = match dec {
            Some(d) => d,
            None => { own = Range::new(data); &mut own }
        };
        if c_count == 1 {
            for i in 0..NB_EBANDS { self.old_band_e[i] = self.old_band_e[i].max(self.old_band_e[NB_EBANDS + i]); }
        }
        let total_bits_whole = len as i32 * 8;
        let mut tell = dec.tell();
        let silence = if tell >= total_bits_whole { true } else if tell == 1 { dec.bit_logp(15) } else { false };
        if silence {
            tell = len as i32 * 8;
            dec.skip_to(tell);
        }
        let mut postfilter_gain = 0;
        let mut postfilter_pitch = 0;
        let mut postfilter_tapset = 0;
        if self.start == 0 && tell + 16 <= total_bits_whole {
            if dec.bit_logp(1) {
                let octave = dec.uint(6) as i32;
                postfilter_pitch = (16 << octave) + dec.bits((4 + octave) as u32) as i32 - 1;
                let qg = dec.bits(3) as i32;
                if dec.tell() + 2 <= total_bits_whole { postfilter_tapset = dec.icdf(&TAPSET_ICDF, 2); }
                postfilter_gain = 3072 * (qg + 1);
            }
            tell = dec.tell();
        }
        let is_transient = if lm > 0 && tell + 3 <= total_bits_whole {
            let v = dec.bit_logp(3);
            tell = dec.tell();
            v
        } else { false };
        let short_blocks = if is_transient { m } else { 0 };
        let intra_ener = if tell + 3 <= total_bits_whole { dec.bit_logp(3) } else { false };
        unquant_coarse_energy(self.start, self.end, &mut self.old_band_e, intra_ener, dec, c_count, lm);
        let mut tf_res = [0i32; NB_EBANDS];
        tf_decode(self.start, self.end, is_transient, &mut tf_res, lm, dec);
        tell = dec.tell();
        let spread = if tell + 4 <= total_bits_whole { dec.icdf(&SPREAD_ICDF, 5) as i32 } else { SPREAD_NORMAL };
        let mut cap = [0i32; NB_EBANDS];
        for i in 0..NB_EBANDS {
            let nn = (eb(i + 1) - eb(i)) << lm;
            cap[i] = (t::CACHE_CAPS[NB_EBANDS * (2 * lm as usize + c_count - 1) + i] as i32 + 64) * c_count as i32 * nn >> 2;
        }
        let mut offsets = [0i32; NB_EBANDS];
        let mut dynalloc_logp = 6;
        let mut total_bits = total_bits_whole << BITRES;
        let mut tellf = dec.tell_frac() as i32;
        for i in self.start..self.end {
            let width = (c_count as i32 * (eb(i + 1) - eb(i))) << lm;
            let quanta = (width << BITRES).min((6 << BITRES).max(width));
            let mut loop_logp = dynalloc_logp;
            let mut boost = 0;
            while tellf + (loop_logp << BITRES) < total_bits && boost < cap[i] {
                let flag = dec.bit_logp(loop_logp as u32);
                tellf = dec.tell_frac() as i32;
                if !flag { break; }
                boost += quanta;
                total_bits -= quanta;
                loop_logp = 1;
            }
            offsets[i] = boost;
            if boost > 0 { dynalloc_logp = 2.max(dynalloc_logp - 1); }
        }
        let alloc_trim = if tellf + (6 << BITRES) <= total_bits { dec.icdf(&TRIM_ICDF, 7) as i32 } else { 5 };
        let mut bits = ((len as i32 * 8) << BITRES) - dec.tell_frac() as i32 - 1;
        let anti_collapse_rsv = if is_transient && lm >= 2 && bits >= (lm + 2) << BITRES { 1 << BITRES } else { 0 };
        bits -= anti_collapse_rsv;
        let mut pulses = [0i32; NB_EBANDS];
        let mut fine_quant = [0i32; NB_EBANDS];
        let mut fine_priority = [0i32; NB_EBANDS];
        let mut intensity = 0usize;
        let mut dual_stereo = false;
        let mut balance = 0i32;
        let coded_bands = compute_allocation(self.start, self.end, &offsets, &cap, alloc_trim, &mut intensity, &mut dual_stereo, bits,
                                             &mut balance, &mut pulses, &mut fine_quant, &mut fine_priority, c_count as i32, lm, dec);
        unquant_fine_energy(self.start, self.end, &mut self.old_band_e, &fine_quant, dec, c_count);
        let mut x = vec![0i16; c_count * n];
        let mut collapse = [0u8; 2 * NB_EBANDS];
        let mut rng = self.rng;
        quant_all_bands(self.start, self.end, &mut x, c_count, &mut collapse, &pulses, short_blocks != 0, spread, dual_stereo, intensity,
                        &tf_res, len as i32 * (8 << BITRES) - anti_collapse_rsv, balance, dec, lm, coded_bands, &mut rng);
        self.rng = rng;
        let anti_collapse_on = anti_collapse_rsv > 0 && dec.bits(1) != 0;
        let left = len as i32 * 8 - dec.tell();
        unquant_energy_finalise(self.start, self.end, &mut self.old_band_e, &fine_quant, &fine_priority, left, dec, c_count);
        if anti_collapse_on {
            anti_collapse(&mut x, &collapse, lm, c_count, n, self.start, self.end, &self.old_band_e, &self.old_log_e, &self.old_log_e2, &pulses, self.rng);
        }
        let mut band_e = [0i32; 42];
        let old = self.old_band_e;
        log2amp(self.start, self.end, &mut band_e, &old, c_count);
        if silence {
            for i in 0..c_count * NB_EBANDS {
                band_e[i] = 0;
                self.old_band_e[i] = -(28 << DB_SHIFT);
            }
        }
        let mut freq = vec![0i32; cc.max(c_count) * n];
        denormalise_bands(&x, &mut freq, &band_e, eff_end, c_count, m);
        for c in 0..cc {
            let mem = &mut self.decode_mem[c * CHANNEL_MEM..(c + 1) * CHANNEL_MEM];
            mem.copy_within(n..DECODE_BUFFER_SIZE, 0);
        }
        for c in 0..c_count {
            for v in freq[c * n..c * n + m * eb(self.start) as usize].iter_mut() { *v = 0; }
            for v in freq[c * n + m * eb(eff_end) as usize..(c + 1) * n].iter_mut() { *v = 0; }
        }
        if cc == 2 && c_count == 1 { freq.copy_within(0..n, n); }
        if cc == 1 && c_count == 2 { for i in 0..n { freq[i] = freq[i].wrapping_add(freq[n + i]) >> 1; } }
        self.compute_inv_mdcts(short_blocks, &freq, cc, lm, n);
        for c in 0..cc {
            self.postfilter_period = self.postfilter_period.max(COMBFILTER_MINPERIOD);
            self.postfilter_period_old = self.postfilter_period_old.max(COMBFILTER_MINPERIOD);
            let base = c * CHANNEL_MEM + DECODE_BUFFER_SIZE - n;
            let cells = Cell::from_mut(&mut self.decode_mem[..]).as_slice_of_cells();
            comb_filter(cells, base, cells, base, self.postfilter_period_old, self.postfilter_period, SHORT_MDCT, self.postfilter_gain_old,
                        self.postfilter_gain, self.postfilter_tapset_old, self.postfilter_tapset, true, OVERLAP);
            if lm != 0 {
                comb_filter(cells, base + SHORT_MDCT, cells, base + SHORT_MDCT, self.postfilter_period, postfilter_pitch, n - SHORT_MDCT,
                            self.postfilter_gain, postfilter_gain, self.postfilter_tapset, postfilter_tapset, true, OVERLAP);
            }
        }
        self.postfilter_period_old = self.postfilter_period;
        self.postfilter_gain_old = self.postfilter_gain;
        self.postfilter_tapset_old = self.postfilter_tapset;
        self.postfilter_period = postfilter_pitch;
        self.postfilter_gain = postfilter_gain;
        self.postfilter_tapset = postfilter_tapset;
        if lm != 0 {
            self.postfilter_period_old = self.postfilter_period;
            self.postfilter_gain_old = self.postfilter_gain;
            self.postfilter_tapset_old = self.postfilter_tapset;
        }
        if c_count == 1 { for i in 0..NB_EBANDS { self.old_band_e[NB_EBANDS + i] = self.old_band_e[i]; } }
        if !is_transient {
            self.old_log_e2 = self.old_log_e;
            self.old_log_e = self.old_band_e;
            for i in 0..2 * NB_EBANDS {
                self.background_log_e[i] = (self.background_log_e[i] as i32 + m as i32 * 1).min(self.old_band_e[i] as i32) as i16;
            }
        } else {
            for i in 0..2 * NB_EBANDS { self.old_log_e[i] = self.old_log_e[i].min(self.old_band_e[i]); }
        }
        for c in 0..2 {
            for i in (0..self.start).chain(self.end..NB_EBANDS) {
                let k = c * NB_EBANDS + i;
                self.old_band_e[k] = 0;
                self.old_log_e[k] = -(28 << DB_SHIFT);
                self.old_log_e2[k] = -(28 << DB_SHIFT);
            }
        }
        self.rng = dec.rng;
        self.deemphasis(pcm, n, cc);
        self.loss_count = 0;
        if dec.tell() > 8 * len as i32 { return Err(()); }
        if dec.error { self.error = true; }
        Ok(frame_size)
    }
}

fn tf_decode(start: usize, end: usize, is_transient: bool, tf_res: &mut [i32], lm: i32, dec: &mut Range) {
    let mut budget = dec.storage() * 8;
    let mut tell = dec.tell() as u32;
    let mut logp = if is_transient { 2 } else { 4 };
    let tf_select_rsv = lm > 0 && tell + logp + 1 <= budget;
    budget -= tf_select_rsv as u32;
    let mut tf_changed = 0;
    let mut curr = 0;
    for i in start..end {
        if tell + logp <= budget {
            curr ^= dec.bit_logp(logp) as i32;
            tell = dec.tell() as u32;
            tf_changed |= curr;
        }
        tf_res[i] = curr;
        logp = if is_transient { 4 } else { 5 };
    }
    let tr = 4 * is_transient as usize;
    let mut tf_select = 0;
    if tf_select_rsv && TF_SELECT_TABLE[lm as usize][tr + tf_changed as usize] != TF_SELECT_TABLE[lm as usize][tr + 2 + tf_changed as usize] {
        tf_select = dec.bit_logp(1) as usize;
    }
    for i in start..end { tf_res[i] = TF_SELECT_TABLE[lm as usize][tr + 2 * tf_select + tf_res[i] as usize] as i32; }
}

#[allow(clippy::too_many_arguments)]
fn anti_collapse(x_: &mut [i16], collapse: &[u8], lm: i32, c_count: usize, size: usize, start: usize, end: usize, log_e: &[i16; 42],
                 prev1_log_e: &[i16; 42], prev2_log_e: &[i16; 42], pulses: &[i32], mut seed: u32) {
    for i in start..end {
        let n0 = (eb(i + 1) - eb(i)) as usize;
        let depth = (1 + pulses[i]) / (((eb(i + 1) - eb(i)) << lm) as i32);
        let thresh = ex16(mult16_32_q15(16384, (32767).min(celt_exp2(-shl16(depth, 10 - BITRES)) >> 1)));
        let tt = (n0 << lm) as i32;
        let shift = celt_ilog2(tt) >> 1;
        let sqrt_1 = celt_rsqrt_norm(shl32(tt, ((7 - shift) << 1) as u32));
        for c in 0..c_count {
            let mut prev1 = prev1_log_e[c * NB_EBANDS + i] as i32;
            let mut prev2 = prev2_log_e[c * NB_EBANDS + i] as i32;
            if c_count == 1 {
                prev1 = prev1.max(prev1_log_e[NB_EBANDS + i] as i32);
                prev2 = prev2.max(prev2_log_e[NB_EBANDS + i] as i32);
            }
            let mut ediff = log_e[c * NB_EBANDS + i] as i32 - prev1.min(prev2);
            ediff = ediff.max(0);
            let mut r = if ediff < 16384 { ex16(2 * (16383).min(celt_exp2(-ex16(ediff)) >> 1)) } else { 0 };
            if lm == 3 { r = ex16(mult16_16_q14(23170, (23169).min(r))); }
            r = thresh.min(r) >> 1;
            r = ex16(mult16_16_q15(sqrt_1, r) >> shift);
            let xb = c * size + ((eb(i) as usize) << lm);
            let mut renormalize = false;
            for k in 0..1usize << lm {
                if collapse[i * c_count + c] as u32 & (1 << k) == 0 {
                    for j in 0..n0 {
                        seed = lcg_rand(seed);
                        x_[xb + (j << lm) + k] = if seed & 0x8000 != 0 { r as i16 } else { (-r) as i16 };
                    }
                    renormalize = true;
                }
            }
            if renormalize { renormalise_vector(&mut x_[xb..xb + (n0 << lm)], Q15ONE); }
        }
    }
}
