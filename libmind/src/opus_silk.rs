//! Opus's SILK layer decoded in integers (RFC 6716 section 4.2), after the reference decoder's `silk/` sources
//! (`dec_API.c`, `decode_*.c`, `NLSF*.c`, `PLC.c`, `CNG.c`, `stereo_*.c`, the resampler) with RFC 8251's changes.
//! Output at 48 kHz only.
//! A port of code of RFC 6716's Appendix A: Copyright 1994-2011 IETF Trust, Xiph.Org, Skype Limited, Octasic, Jean-Marc
//! Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo; BSD-3-Clause,
//! LICENSES/BSD-3-Clause-opus.txt.

use super::range::Range;
use super::tables as t;

#[path = "opus_silk_enc.rs"]
pub mod enc;

const MAX_LPC_ORDER: usize = 16;
const MAX_FRAME_LENGTH: usize = 320;
const MAX_SUB_FRAME_LENGTH: usize = 80;
const LTP_ORDER: usize = 5;
const TYPE_NO_VOICE_ACTIVITY: i32 = 0;
const TYPE_VOICED: i32 = 2;
const CODE_INDEPENDENTLY: i32 = 0;
const CODE_INDEPENDENTLY_NO_LTP_SCALING: i32 = 1;
const CODE_CONDITIONALLY: i32 = 2;
/// silk_Decode's lost flags.
pub const DECODE_NORMAL: i32 = 0;
pub const PACKET_LOST: i32 = 1;
pub const DECODE_LBRR: i32 = 2;
const QUANT_LEVEL_ADJUST_Q10: i32 = 80;
const N_LEVELS_QGAIN: i32 = 64;
const MAX_DELTA_GAIN_QUANT: i32 = 36;
const MIN_DELTA_GAIN_QUANT: i32 = -4;
const INV_SCALE_Q16: i32 = 1907825;
const GAIN_OFFSET: i32 = 2090;
const BWE_AFTER_LOSS_Q16: i32 = 63570;
const CNG_BUF_MASK_MAX: i32 = 255;
const CNG_GAIN_SMTH_Q16: i32 = 4634;
const CNG_NLSF_SMTH_Q16: i32 = 16348;
const STEREO_INTERP_LEN_MS: i32 = 8;
const RAND_BUF_MASK: i32 = 127;
const RAND_BUF_SIZE: usize = 128;
const PLC_BWE_COEF_Q16: i32 = 64881;
const V_PITCH_GAIN_START_MIN_Q14: i32 = 11469;
const V_PITCH_GAIN_START_MAX_Q14: i32 = 15565;
const MAX_PITCH_LAG_MS: i32 = 18;
const LOG2_INV_LPC_GAIN_HIGH_THRES: u32 = 3;
const LOG2_INV_LPC_GAIN_LOW_THRES: u32 = 8;
const PITCH_DRIFT_FAC_Q16: i32 = 655;
const HARM_ATT_Q15: [i32; 2] = [32440, 31130];
const PLC_RAND_ATTENUATE_V_Q15: [i32; 2] = [31130, 26214];
const PLC_RAND_ATTENUATE_UV_Q15: [i32; 2] = [32440, 29491];
const QUANTIZATION_OFFSETS_Q10: [[i32; 2]; 2] = [[100, 240], [32, 100]];

// ---- Fixed-point primitives (macros.h, SigProc_FIX.h, Inlines.h) ----

#[inline] fn smulwb(a: i32, b: i32) -> i32 { ((a >> 16) * (b as i16 as i32)).wrapping_add(((a & 0xFFFF) * (b as i16 as i32)) >> 16) }
#[inline] fn smlawb(a: i32, b: i32, c: i32) -> i32 { a.wrapping_add(smulwb(b, c)) }
#[inline] fn smulbb(a: i32, b: i32) -> i32 { (a as i16 as i32) * (b as i16 as i32) }
#[inline] fn smlabb(a: i32, b: i32, c: i32) -> i32 { a.wrapping_add(smulbb(b, c)) }
#[inline] fn rshift_round(a: i32, s: u32) -> i32 { if s == 1 { (a >> 1).wrapping_add(a & 1) } else { ((a >> (s - 1)).wrapping_add(1)) >> 1 } }
#[inline] fn rshift_round64(a: i64, s: u32) -> i64 { if s == 1 { (a >> 1) + (a & 1) } else { ((a >> (s - 1)) + 1) >> 1 } }
#[inline] fn smulww(a: i32, b: i32) -> i32 { smulwb(a, b).wrapping_add(a.wrapping_mul(rshift_round(b, 16))) }
#[inline] fn smlaww(a: i32, b: i32, c: i32) -> i32 { smlawb(a, b, c).wrapping_add(b.wrapping_mul(rshift_round(c, 16))) }
#[inline] fn smmul(a: i32, b: i32) -> i32 { ((a as i64 * b as i64) >> 32) as i32 }
#[inline] fn sat16(a: i32) -> i32 { a.clamp(-32768, 32767) }
#[inline] fn add_sat16(a: i32, b: i32) -> i16 { sat16(a.wrapping_add(b)) as i16 }
#[inline] fn clz32(x: i32) -> i32 { if x == 0 { 32 } else { x.leading_zeros() as i32 } }
#[inline] fn shl(a: i32, s: i32) -> i32 { a.wrapping_shl(s as u32) }
#[inline] fn silk_rand(seed: i32) -> i32 { 907633515i32.wrapping_add(seed.wrapping_mul(196314165)) }
#[inline] fn lshift_sat32(a: i32, s: i32) -> i32 { a.clamp(i32::MIN >> s, i32::MAX >> s) << s }
#[inline] fn limit(a: i32, l1: i32, l2: i32) -> i32 {
    if l1 > l2 { if a > l1 { l1 } else if a < l2 { l2 } else { a } } else if a > l2 { l2 } else if a < l1 { l1 } else { a }
}
#[inline] fn div(a: i32, b: i32) -> i32 { if b == 0 { 0 } else { a.wrapping_div(b) } }

fn ror32(a: i32, rot: i32) -> i32 {
    let x = a as u32;
    if rot == 0 { a } else if rot < 0 { let m = (-rot) as u32; ((x << m) | (x >> (32 - m))) as i32 } else { x.rotate_right(rot as u32) as i32 }
}

fn sqrt_approx(x: i32) -> i32 {
    if x <= 0 { return 0; }
    let lz = clz32(x);
    let frac_q7 = ror32(x, 24 - lz) & 0x7f;
    let mut y = if lz & 1 != 0 { 32768 } else { 46214 };
    y >>= lz >> 1;
    smlawb(y, y, smulbb(213, frac_q7))
}

fn div32_varq(a32: i32, b32: i32, qres: i32) -> i32 {
    let a_headrm = clz32(a32.wrapping_abs()) - 1;
    let a32_nrm = shl(a32, a_headrm);
    let b_headrm = clz32(b32.wrapping_abs()) - 1;
    let b32_nrm = shl(b32, b_headrm);
    let b32_inv = div(i32::MAX >> 2, b32_nrm >> 16);
    let mut result = smulwb(a32_nrm, b32_inv);
    let a32_nrm = a32_nrm.wrapping_sub(shl(smmul(b32_nrm, result), 3));
    result = smlawb(result, a32_nrm, b32_inv);
    let lshift = 29 + a_headrm - b_headrm - qres;
    if lshift < 0 { lshift_sat32(result, -lshift) } else if lshift < 32 { result >> lshift } else { 0 }
}

fn inverse32_varq(b32: i32, qres: i32) -> i32 {
    let b_headrm = clz32(b32.wrapping_abs()) - 1;
    let b32_nrm = shl(b32, b_headrm);
    let b32_inv = div(i32::MAX >> 2, b32_nrm >> 16);
    let mut result = shl(b32_inv, 16);
    let err_q32 = shl((1 << 29) - smulwb(b32_nrm, b32_inv), 3);
    result = smlaww(result, err_q32, b32_inv);
    let lshift = 61 - b_headrm - qres;
    if lshift <= 0 { lshift_sat32(result, -lshift) } else if lshift < 32 { result >> lshift } else { 0 }
}

fn log2lin(in_log_q7: i32) -> i32 {
    if in_log_q7 < 0 { return 0; }
    if in_log_q7 >= 3968 { return i32::MAX; }
    let out = 1i32 << (in_log_q7 >> 7);
    let frac_q7 = in_log_q7 & 0x7F;
    let p = smlawb(frac_q7, smulbb(frac_q7, 128 - frac_q7), -174);
    if in_log_q7 < 2048 { out.wrapping_add(out.wrapping_mul(p) >> 7) } else { out.wrapping_add((out >> 7).wrapping_mul(p)) }
}

fn sum_sqr_shift(x: &[i16]) -> (i32, i32) {
    let len = x.len() as isize - 1;
    let mut nrg = 0i32;
    let mut shft = 0i32;
    let mut i = 0isize;
    while i < len {
        nrg = smlabb(nrg, x[i as usize] as i32, x[i as usize] as i32);
        nrg = smlabb(nrg, x[i as usize + 1] as i32, x[i as usize + 1] as i32);
        i += 2;
        if nrg < 0 {
            nrg = ((nrg as u32) >> 2) as i32;
            shft = 2;
            break;
        }
    }
    while i < len {
        let mut tmp = smulbb(x[i as usize] as i32, x[i as usize] as i32);
        tmp = smlabb(tmp, x[i as usize + 1] as i32, x[i as usize + 1] as i32);
        nrg = nrg.wrapping_add(((tmp as u32) >> shft) as i32);
        if nrg < 0 {
            nrg = ((nrg as u32) >> 2) as i32;
            shft += 2;
        }
        i += 2;
    }
    if i == len {
        let tmp = smulbb(x[i as usize] as i32, x[i as usize] as i32);
        nrg = nrg.wrapping_add(((tmp as u32) >> shft) as i32);
    }
    if nrg as u32 & 0xC000_0000 != 0 {
        nrg = ((nrg as u32) >> 2) as i32;
        shft += 2;
    }
    (nrg, shft)
}

fn bwexpander(ar: &mut [i16], mut chirp_q16: i32) {
    let d = ar.len();
    let chirp_minus_one_q16 = chirp_q16 - 65536;
    for v in ar.iter_mut().take(d - 1) {
        *v = rshift_round(chirp_q16.wrapping_mul(*v as i32), 16) as i16;
        chirp_q16 += rshift_round(chirp_q16.wrapping_mul(chirp_minus_one_q16), 16);
    }
    ar[d - 1] = rshift_round(chirp_q16.wrapping_mul(ar[d - 1] as i32), 16) as i16;
}

fn bwexpander_32(ar: &mut [i32], mut chirp_q16: i32) {
    let d = ar.len();
    let chirp_minus_one_q16 = chirp_q16 - 65536;
    for v in ar.iter_mut().take(d - 1) {
        *v = smulww(chirp_q16, *v);
        chirp_q16 += rshift_round(chirp_q16.wrapping_mul(chirp_minus_one_q16), 16);
    }
    ar[d - 1] = smulww(chirp_q16, ar[d - 1]);
}

fn lpc_analysis_filter(out: &mut [i16], inp: &[i16], b: &[i16], len: usize, d: usize) {
    for ix in d..len {
        let mut acc = smulbb(inp[ix - 1] as i32, b[0] as i32);
        for j in 1..d { acc = smlabb(acc, inp[ix - 1 - j] as i32, b[j] as i32); }
        let acc = shl(inp[ix] as i32, 12).wrapping_sub(acc);
        out[ix] = sat16(rshift_round(acc, 12)) as i16;
    }
    for v in out.iter_mut().take(d) { *v = 0; }
}

/// The inverse of the prediction gain in Q30, or 0 for an unstable filter (LPC_inv_pred_gain.c with RFC 8251 section 6).
fn lpc_inverse_pred_gain(a_q12: &[i16]) -> i32 {
    const QA: u32 = 24;
    const A_LIMIT: i32 = 16773022;
    let order = a_q12.len();
    let mut a = [[0i32; MAX_LPC_ORDER]; 2];
    let mut dc_resp = 0i32;
    for k in 0..order {
        dc_resp += a_q12[k] as i32;
        a[order & 1][k] = (a_q12[k] as i32) << (QA - 12);
    }
    if dc_resp >= 4096 { return 0; }
    let mut cur = order & 1;
    let mut inv_gain_q30 = 1i32 << 30;
    for k in (1..order).rev() {
        let ak = a[cur][k];
        if ak > A_LIMIT || ak < -A_LIMIT { return 0; }
        let rc_q31 = -(ak << (31 - QA));
        let rc_mult1_q30 = (1i32 << 30) - smmul(rc_q31, rc_q31);
        let mult2q = 32 - clz32(rc_mult1_q30.wrapping_abs());
        let rc_mult2 = inverse32_varq(rc_mult1_q30, mult2q + 30);
        inv_gain_q30 = smmul(inv_gain_q30, rc_mult1_q30) << 2;
        let old = cur;
        let new = k & 1;
        for n in 0..k {
            let m = rshift_round64(a[old][k - n - 1] as i64 * rc_q31 as i64, 31) as i32;
            let tmp_qa = a[old][n].saturating_sub(m);
            let tmp64 = rshift_round64(tmp_qa as i64 * rc_mult2 as i64, mult2q as u32);
            if tmp64 > i32::MAX as i64 || tmp64 < i32::MIN as i64 { return 0; }
            a[new][n] = tmp64 as i32;
        }
        cur = new;
    }
    let a0 = a[cur][0];
    if a0 > A_LIMIT || a0 < -A_LIMIT { return 0; }
    let rc_q31 = -(a0 << (31 - QA));
    let rc_mult1_q30 = (1i32 << 30) - smmul(rc_q31, rc_q31);
    smmul(inv_gain_q30, rc_mult1_q30) << 2
}

// ---- NLSF (NLSF_decode.c, NLSF_stabilize.c, NLSF2A.c) ----

struct NlsfCb {
    order: usize,
    quant_step_q16: i32,
    cb1_q8: &'static [u8],
    cb1_icdf: &'static [u8],
    pred_q8: &'static [u8],
    ec_sel: &'static [u8],
    ec_icdf: &'static [u8],
    delta_min_q15: &'static [i16],
}

const NLSF_VECTORS: usize = 32;
static CB_NB_MB: NlsfCb = NlsfCb {
    order: 10, quant_step_q16: 11796, cb1_q8: &t::SILK_NLSF_CB1_NB_MB_Q8, cb1_icdf: &t::SILK_NLSF_CB1_ICDF_NB_MB,
    pred_q8: &t::SILK_NLSF_PRED_NB_MB_Q8, ec_sel: &t::SILK_NLSF_CB2_SELECT_NB_MB, ec_icdf: &t::SILK_NLSF_CB2_ICDF_NB_MB,
    delta_min_q15: &t::SILK_NLSF_DELTA_MIN_NB_MB_Q15,
};
static CB_WB: NlsfCb = NlsfCb {
    order: 16, quant_step_q16: 9830, cb1_q8: &t::SILK_NLSF_CB1_WB_Q8, cb1_icdf: &t::SILK_NLSF_CB1_ICDF_WB,
    pred_q8: &t::SILK_NLSF_PRED_WB_Q8, ec_sel: &t::SILK_NLSF_CB2_SELECT_WB, ec_icdf: &t::SILK_NLSF_CB2_ICDF_WB,
    delta_min_q15: &t::SILK_NLSF_DELTA_MIN_WB_Q15,
};

fn nlsf_unpack(ec_ix: &mut [i16], pred_q8: &mut [u8], cb: &NlsfCb, cb1_index: usize) {
    let sel = &cb.ec_sel[cb1_index * cb.order / 2..];
    for (k, i) in (0..cb.order).step_by(2).enumerate() {
        let entry = sel[k];
        ec_ix[i] = (((entry >> 1) & 7) as i16) * 9;
        pred_q8[i] = cb.pred_q8[i + (entry & 1) as usize * (cb.order - 1)];
        ec_ix[i + 1] = (((entry >> 5) & 7) as i16) * 9;
        pred_q8[i + 1] = cb.pred_q8[i + ((entry >> 4) & 1) as usize * (cb.order - 1) + 1];
    }
}

fn nlsf_stabilize(nlsf: &mut [i16], delta_min: &[i16]) {
    let l = nlsf.len();
    for _ in 0..20 {
        let mut min_diff = nlsf[0] as i32 - delta_min[0] as i32;
        let mut ii = 0;
        for i in 1..l {
            let diff = nlsf[i] as i32 - (nlsf[i - 1] as i32 + delta_min[i] as i32);
            if diff < min_diff { min_diff = diff; ii = i; }
        }
        let diff = (1 << 15) - (nlsf[l - 1] as i32 + delta_min[l] as i32);
        if diff < min_diff { min_diff = diff; ii = l; }
        if min_diff >= 0 { return; }
        if ii == 0 {
            nlsf[0] = delta_min[0];
        } else if ii == l {
            nlsf[l - 1] = ((1 << 15) - delta_min[l] as i32) as i16;
        } else {
            let mut min_center = 0i32;
            for k in 0..ii { min_center += delta_min[k] as i32; }
            min_center += (delta_min[ii] >> 1) as i32;
            let mut max_center = 1i32 << 15;
            for k in (ii + 1..=l).rev() { max_center -= delta_min[k] as i32; }
            max_center -= (delta_min[ii] >> 1) as i32;
            let center = limit(rshift_round(nlsf[ii - 1] as i32 + nlsf[ii] as i32, 1), min_center, max_center) as i16;
            nlsf[ii - 1] = (center as i32 - (delta_min[ii] >> 1) as i32) as i16;
            nlsf[ii] = (nlsf[ii - 1] as i32 + delta_min[ii] as i32) as i16;
        }
    }
    // The fall back: sort and push apart (with RFC 8251 section 7).
    for i in 1..l {
        let v = nlsf[i];
        let mut j = i;
        while j > 0 && v < nlsf[j - 1] { nlsf[j] = nlsf[j - 1]; j -= 1; }
        nlsf[j] = v;
    }
    nlsf[0] = nlsf[0].max(delta_min[0]);
    for i in 1..l { nlsf[i] = (nlsf[i] as i32).max(add_sat16(nlsf[i - 1] as i32, delta_min[i] as i32) as i32) as i16; }
    nlsf[l - 1] = (nlsf[l - 1] as i32).min((1 << 15) - delta_min[l] as i32) as i16;
    for i in (0..l - 1).rev() { nlsf[i] = (nlsf[i] as i32).min(nlsf[i + 1] as i32 - delta_min[i + 1] as i32) as i16; }
}

fn nlsf_decode(nlsf_q15: &mut [i16], indices: &[i8], cb: &NlsfCb) {
    let order = cb.order;
    let cb1 = &cb.cb1_q8[indices[0] as usize * order..];
    for i in 0..order { nlsf_q15[i] = (cb1[i] as i16) << 7; }
    let mut ec_ix = [0i16; MAX_LPC_ORDER];
    let mut pred_q8 = [0u8; MAX_LPC_ORDER];
    nlsf_unpack(&mut ec_ix, &mut pred_q8, cb, indices[0] as usize);
    let mut res_q10 = [0i16; MAX_LPC_ORDER];
    let mut out_q10 = 0i32;
    for i in (0..order).rev() {
        let pred = smulbb(out_q10, pred_q8[i] as i32) >> 8;
        out_q10 = (indices[1 + i] as i32) << 10;
        if out_q10 > 0 { out_q10 = (out_q10 - 102) as i16 as i32; } else if out_q10 < 0 { out_q10 = (out_q10 + 102) as i16 as i32; }
        out_q10 = smlawb(pred, out_q10, cb.quant_step_q16);
        res_q10[i] = out_q10 as i16;
    }
    // Laroia weights from the first stage vector.
    let mut w = [0i16; MAX_LPC_ORDER];
    {
        let x = &nlsf_q15[..order];
        let inv = |d: i32| div(1 << 17, d.max(1));
        let mut tmp2 = inv(x[1] as i32 - x[0] as i32);
        w[0] = (inv(x[0] as i32) + tmp2).min(32767) as i16;
        let mut k = 1;
        while k < order - 1 {
            let tmp1 = inv(x[k + 1] as i32 - x[k] as i32);
            w[k] = (tmp1 + tmp2).min(32767) as i16;
            tmp2 = inv(x[k + 2] as i32 - x[k + 1] as i32);
            w[k + 1] = (tmp1 + tmp2).min(32767) as i16;
            k += 2;
        }
        let tmp1 = inv((1 << 15) - x[order - 1] as i32);
        w[order - 1] = (tmp1 + tmp2).min(32767) as i16;
    }
    for i in 0..order {
        let w_q9 = sqrt_approx((w[i] as i32) << 16);
        let v = (nlsf_q15[i] as i32).wrapping_add(div((res_q10[i] as i32) << 14, w_q9));
        nlsf_q15[i] = v.clamp(0, 32767) as i16;
    }
    nlsf_stabilize(&mut nlsf_q15[..order], cb.delta_min_q15);
}

fn nlsf2a_find_poly(out: &mut [i32], c: &[i32], dd: usize) {
    out[0] = 1 << 16;
    out[1] = -c[0];
    for k in 1..dd {
        let ftmp = c[2 * k];
        out[k + 1] = shl(out[k - 1], 1).wrapping_sub(rshift_round64(ftmp as i64 * out[k] as i64, 16) as i32);
        for n in (2..=k).rev() {
            out[n] = out[n].wrapping_add(out[n - 2].wrapping_sub(rshift_round64(ftmp as i64 * out[n - 1] as i64, 16) as i32));
        }
        out[1] = out[1].wrapping_sub(ftmp);
    }
}

fn nlsf2a(a_q12: &mut [i16], nlsf: &[i16], d: usize) {
    const ORDERING16: [usize; 16] = [0, 15, 8, 7, 4, 11, 12, 3, 2, 13, 10, 5, 6, 9, 14, 1];
    const ORDERING10: [usize; 10] = [0, 9, 6, 3, 4, 5, 8, 1, 2, 7];
    let ordering: &[usize] = if d == 16 { &ORDERING16 } else { &ORDERING10 };
    let mut cos_lsf = [0i32; MAX_LPC_ORDER];
    for k in 0..d {
        let n = (nlsf[k] as i32).max(0);
        let f_int = (n >> 8).min(127);
        let f_frac = n - (f_int << 8);
        let cos_val = t::SILK_LSF_COS_TAB_FIX_Q12[f_int as usize] as i32;
        let delta = t::SILK_LSF_COS_TAB_FIX_Q12[f_int as usize + 1] as i32 - cos_val;
        cos_lsf[ordering[k]] = rshift_round((cos_val << 8) + delta * f_frac, 4);
    }
    let dd = d >> 1;
    let mut p = [0i32; MAX_LPC_ORDER / 2 + 1];
    let mut q = [0i32; MAX_LPC_ORDER / 2 + 1];
    nlsf2a_find_poly(&mut p, &cos_lsf, dd);
    nlsf2a_find_poly(&mut q, &cos_lsf[1..], dd);
    let mut a32 = [0i32; MAX_LPC_ORDER];
    for k in 0..dd {
        let ptmp = p[k + 1].wrapping_add(p[k]);
        let qtmp = q[k + 1].wrapping_sub(q[k]);
        a32[k] = qtmp.wrapping_neg().wrapping_sub(ptmp);
        a32[d - k - 1] = qtmp.wrapping_sub(ptmp);
    }
    let mut i = 0;
    while i < 10 {
        let mut maxabs = 0i32;
        let mut idx = 0;
        for k in 0..d {
            let a = a32[k].wrapping_abs();
            if a > maxabs { maxabs = a; idx = k; }
        }
        maxabs = rshift_round(maxabs, 5);
        if maxabs > 32767 {
            maxabs = maxabs.min(163838);
            let sc_q16 = 65470 - div((maxabs - 32767) << 14, maxabs.wrapping_mul(idx as i32 + 1) >> 2);
            bwexpander_32(&mut a32[..d], sc_q16);
        } else {
            break;
        }
        i += 1;
    }
    if i == 10 {
        for k in 0..d {
            a_q12[k] = sat16(rshift_round(a32[k], 5)) as i16;
            a32[k] = (a_q12[k] as i32) << 5;
        }
    } else {
        for k in 0..d { a_q12[k] = rshift_round(a32[k], 5) as i16; }
    }
    for i in 0..16 {
        if lpc_inverse_pred_gain(&a_q12[..d]) < 107374 {
            bwexpander_32(&mut a32[..d], 65536 - (2 << i));
            for k in 0..d { a_q12[k] = rshift_round(a32[k], 5) as i16; }
        } else {
            break;
        }
    }
}

// ---- The resampler from 8, 12 or 16 kHz to 48 kHz (resampler.c, resampler_private_IIR_FIR.c, up2_HQ.c) ----

#[derive(Clone, Copy)]
struct Resampler {
    iir: [i32; 6],
    fir: [i16; 8],
    delay: [i16; 48],
    batch: usize,
    inv_ratio_q16: i32,
    fs_in_khz: usize,
    input_delay: usize,
}

impl Resampler {
    fn new(fs_in_hz: i32) -> Self {
        let fs_out_hz = 48000;
        let input_delay = match fs_in_hz { 8000 => 0, 12000 => 4, _ => 7 };
        let mut inv = (((fs_in_hz << 15) / fs_out_hz) << 2) as i32;
        while smulww(inv, fs_out_hz) < fs_in_hz << 1 { inv += 1; }
        Resampler { fs_in_khz: (fs_in_hz / 1000) as usize, batch: (fs_in_hz / 1000) as usize * 10, inv_ratio_q16: inv, input_delay, ..Self::default() }
    }

    fn default() -> Self { Resampler { iir: [0; 6], fir: [0; 8], delay: [0; 48], batch: 0, inv_ratio_q16: 0, fs_in_khz: 0, input_delay: 0 } }

    fn up2_hq(s: &mut [i32; 6], out: &mut [i16], inp: &[i16]) {
        let h0 = &t::SILK_RESAMPLER_UP2_HQ_0;
        let h1 = &t::SILK_RESAMPLER_UP2_HQ_1;
        for k in 0..inp.len() {
            let in32 = (inp[k] as i32) << 10;
            let stage = |s: &mut [i32; 6], i: usize, x: i32, c: i32, third: bool| -> i32 {
                let y = x.wrapping_sub(s[i]);
                let xx = if third { smlawb(y, y, c) } else { smulwb(y, c) };
                let o = s[i].wrapping_add(xx);
                s[i] = x.wrapping_add(xx);
                o
            };
            let o1 = stage(s, 0, in32, h0[0] as i32, false);
            let o2 = stage(s, 1, o1, h0[1] as i32, false);
            let o3 = stage(s, 2, o2, h0[2] as i32, true);
            out[2 * k] = sat16(rshift_round(o3, 10)) as i16;
            let o1 = stage(s, 3, in32, h1[0] as i32, false);
            let o2 = stage(s, 4, o1, h1[1] as i32, false);
            let o3 = stage(s, 5, o2, h1[2] as i32, true);
            out[2 * k + 1] = sat16(rshift_round(o3, 10)) as i16;
        }
    }

    fn iir_fir(&mut self, out: &mut [i16], mut inp: &[i16]) -> usize {
        let fir = &t::SILK_RESAMPLER_FRAC_FIR_12;
        let mut buf = [0i16; 2 * 480 + 8];
        buf[..8].copy_from_slice(&self.fir);
        let mut o = 0;
        let mut n_in;
        loop {
            n_in = inp.len().min(self.batch);
            Self::up2_hq(&mut self.iir, &mut buf[8..8 + 2 * n_in], &inp[..n_in]);
            let max_index_q16 = (n_in as i32) << 17;
            let mut index_q16 = 0i32;
            while index_q16 < max_index_q16 {
                let ti = smulwb(index_q16 & 0xFFFF, 12) as usize;
                let b = &buf[(index_q16 >> 16) as usize..];
                let f = |r: usize, c: usize| fir[r * 4 + c] as i32;
                let mut res = smulbb(b[0] as i32, f(ti, 0));
                res = smlabb(res, b[1] as i32, f(ti, 1));
                res = smlabb(res, b[2] as i32, f(ti, 2));
                res = smlabb(res, b[3] as i32, f(ti, 3));
                res = smlabb(res, b[4] as i32, f(11 - ti, 3));
                res = smlabb(res, b[5] as i32, f(11 - ti, 2));
                res = smlabb(res, b[6] as i32, f(11 - ti, 1));
                res = smlabb(res, b[7] as i32, f(11 - ti, 0));
                out[o] = sat16(rshift_round(res, 15)) as i16;
                o += 1;
                index_q16 += self.inv_ratio_q16;
            }
            inp = &inp[n_in..];
            if inp.is_empty() { break; }
            buf.copy_within(n_in << 1..(n_in << 1) + 8, 0);
        }
        self.fir.copy_from_slice(&buf[n_in << 1..(n_in << 1) + 8]);
        o
    }

    /// Resamples inp to out at 48 kHz; inp holds at least one millisecond.
    fn run(&mut self, out: &mut [i16], inp: &[i16]) {
        let n = self.fs_in_khz - self.input_delay;
        let d = self.input_delay;
        self.delay[d..d + n].copy_from_slice(&inp[..n]);
        let delay = self.delay;
        self.iir_fir(out, &delay[..self.fs_in_khz]);
        let len = inp.len();
        self.iir_fir(&mut out[48..], &inp[n..n + len - self.fs_in_khz]);
        self.delay[..d].copy_from_slice(&inp[len - d..]);
    }
}

// ---- One channel's decoder (silk_decoder_state and its functions) ----

#[derive(Clone, Copy, Default)]
struct Indices {
    gains: [i8; 4],
    ltp: [i8; 4],
    nlsf: [i8; MAX_LPC_ORDER + 1],
    lag_index: i16,
    contour: i8,
    signal_type: i8,
    quant_offset_type: i8,
    nlsf_interp_q2: i8,
    per_index: i8,
    ltp_scale_index: i8,
    seed: i8,
}

#[derive(Clone, Copy, Default)]
struct Ctrl {
    pitch_l: [i32; 4],
    gains_q16: [i32; 4],
    pred_coef_q12: [[i16; MAX_LPC_ORDER]; 2],
    ltp_coef_q14: [i16; LTP_ORDER * 4],
    ltp_scale_q14: i32,
}

#[derive(Clone, Copy)]
struct Plc {
    pitch_l_q8: i32,
    ltp_coef_q14: [i16; LTP_ORDER],
    prev_lpc_q12: [i16; MAX_LPC_ORDER],
    last_frame_lost: bool,
    rand_seed: i32,
    rand_scale_q14: i16,
    conc_energy: i32,
    conc_energy_shift: i32,
    prev_ltp_scale_q14: i32,
    prev_gain_q16: [i32; 2],
    fs_khz: i32,
    nb_subfr: usize,
    subfr_length: usize,
}

#[derive(Clone, Copy)]
struct Cng {
    exc_buf_q14: [i32; MAX_FRAME_LENGTH],
    smth_nlsf_q15: [i16; MAX_LPC_ORDER],
    synth_state: [i32; MAX_LPC_ORDER],
    smth_gain_q16: i32,
    rand_seed: i32,
    fs_khz: i32,
}

#[derive(Clone, Copy)]
struct Channel {
    prev_gain_q16: i32,
    exc_q14: [i32; MAX_FRAME_LENGTH],
    slpc_q14_buf: [i32; MAX_LPC_ORDER],
    out_buf: [i16; MAX_FRAME_LENGTH + 2 * MAX_SUB_FRAME_LENGTH],
    lag_prev: i32,
    last_gain_index: i32,
    fs_khz: i32,
    fs_api_hz: i32,
    nb_subfr: usize,
    frame_length: usize,
    subfr_length: usize,
    ltp_mem_length: usize,
    lpc_order: usize,
    prev_nlsf_q15: [i16; MAX_LPC_ORDER],
    first_frame_after_reset: bool,
    pitch_lag_low_bits_icdf: &'static [u8],
    pitch_contour_icdf: &'static [u8],
    n_frames_decoded: usize,
    n_frames_per_packet: usize,
    ec_prev_signal_type: i32,
    ec_prev_lag_index: i16,
    vad_flags: [bool; 3],
    lbrr_flag: bool,
    lbrr_flags: [bool; 3],
    resampler: Resampler,
    wideband: bool,
    indices: Indices,
    cng: Cng,
    loss_cnt: i32,
    prev_signal_type: i32,
    plc: Plc,
}

impl Channel {
    fn new() -> Self {
        let mut c = Channel {
            prev_gain_q16: 65536, exc_q14: [0; MAX_FRAME_LENGTH], slpc_q14_buf: [0; MAX_LPC_ORDER],
            out_buf: [0; MAX_FRAME_LENGTH + 2 * MAX_SUB_FRAME_LENGTH], lag_prev: 0, last_gain_index: 0, fs_khz: 0, fs_api_hz: 0,
            nb_subfr: 0, frame_length: 0, subfr_length: 0, ltp_mem_length: 0, lpc_order: 0, prev_nlsf_q15: [0; MAX_LPC_ORDER],
            first_frame_after_reset: true, pitch_lag_low_bits_icdf: &t::SILK_UNIFORM8_ICDF, pitch_contour_icdf: &t::SILK_PITCH_CONTOUR_ICDF,
            n_frames_decoded: 0, n_frames_per_packet: 0, ec_prev_signal_type: 0, ec_prev_lag_index: 0, vad_flags: [false; 3],
            lbrr_flag: false, lbrr_flags: [false; 3], resampler: Resampler::default(), wideband: false, indices: Indices::default(),
            cng: Cng { exc_buf_q14: [0; MAX_FRAME_LENGTH], smth_nlsf_q15: [0; MAX_LPC_ORDER], synth_state: [0; MAX_LPC_ORDER], smth_gain_q16: 0, rand_seed: 0, fs_khz: 0 },
            loss_cnt: 0, prev_signal_type: 0,
            plc: Plc {
                pitch_l_q8: 0, ltp_coef_q14: [0; LTP_ORDER], prev_lpc_q12: [0; MAX_LPC_ORDER], last_frame_lost: false, rand_seed: 0,
                rand_scale_q14: 0, conc_energy: 0, conc_energy_shift: 0, prev_ltp_scale_q14: 0, prev_gain_q16: [0; 2], fs_khz: 0, nb_subfr: 0, subfr_length: 0,
            },
        };
        c.cng_reset();
        c.plc_reset();
        c
    }

    fn cb(&self) -> &'static NlsfCb { if self.wideband { &CB_WB } else { &CB_NB_MB } }

    fn set_fs(&mut self, fs_khz: i32, fs_api_hz: i32) {
        self.subfr_length = 5 * fs_khz as usize;
        let frame_length = self.nb_subfr * self.subfr_length;
        if self.fs_khz != fs_khz || self.fs_api_hz != fs_api_hz {
            self.resampler = Resampler::new(fs_khz * 1000);
            self.fs_api_hz = fs_api_hz;
        }
        if self.fs_khz != fs_khz || frame_length != self.frame_length {
            self.pitch_contour_icdf = match (fs_khz == 8, self.nb_subfr == 4) {
                (true, true) => &t::SILK_PITCH_CONTOUR_NB_ICDF,
                (true, false) => &t::SILK_PITCH_CONTOUR_10_MS_NB_ICDF,
                (false, true) => &t::SILK_PITCH_CONTOUR_ICDF,
                (false, false) => &t::SILK_PITCH_CONTOUR_10_MS_ICDF,
            };
            if self.fs_khz != fs_khz {
                self.ltp_mem_length = 20 * fs_khz as usize;
                self.wideband = fs_khz == 16;
                self.lpc_order = if self.wideband { 16 } else { 10 };
                self.pitch_lag_low_bits_icdf = match fs_khz { 16 => &t::SILK_UNIFORM8_ICDF, 12 => &t::SILK_UNIFORM6_ICDF, _ => &t::SILK_UNIFORM4_ICDF };
                self.first_frame_after_reset = true;
                self.lag_prev = 100;
                self.last_gain_index = 10;
                self.prev_signal_type = TYPE_NO_VOICE_ACTIVITY;
                self.out_buf = [0; MAX_FRAME_LENGTH + 2 * MAX_SUB_FRAME_LENGTH];
                self.slpc_q14_buf = [0; MAX_LPC_ORDER];
            }
            self.fs_khz = fs_khz;
            self.frame_length = frame_length;
        }
    }

    fn decode_indices(&mut self, dec: &mut Range, frame_index: usize, decode_lbrr: bool, cond_coding: i32) {
        let ix = if decode_lbrr || self.vad_flags[frame_index] {
            dec.icdf(&t::SILK_TYPE_OFFSET_VAD_ICDF, 8) as i32 + 2
        } else {
            dec.icdf(&t::SILK_TYPE_OFFSET_NO_VAD_ICDF, 8) as i32
        };
        let ind = &mut self.indices;
        ind.signal_type = (ix >> 1) as i8;
        ind.quant_offset_type = (ix & 1) as i8;
        if cond_coding == CODE_CONDITIONALLY {
            ind.gains[0] = dec.icdf(&t::SILK_DELTA_GAIN_ICDF, 8) as i8;
        } else {
            let st = ind.signal_type as usize;
            ind.gains[0] = ((dec.icdf(&t::SILK_GAIN_ICDF[st * 8..st * 8 + 8], 8) as i32) << 3) as i8;
            ind.gains[0] = ind.gains[0].wrapping_add(dec.icdf(&t::SILK_UNIFORM8_ICDF, 8) as i8);
        }
        for i in 1..self.nb_subfr { ind.gains[i] = dec.icdf(&t::SILK_DELTA_GAIN_ICDF, 8) as i8; }
        let cb = if self.wideband { &CB_WB } else { &CB_NB_MB };
        let st = (ind.signal_type >> 1) as usize;
        ind.nlsf[0] = dec.icdf(&cb.cb1_icdf[st * NLSF_VECTORS..(st + 1) * NLSF_VECTORS], 8) as i8;
        let mut ec_ix = [0i16; MAX_LPC_ORDER];
        let mut pred_q8 = [0u8; MAX_LPC_ORDER];
        nlsf_unpack(&mut ec_ix, &mut pred_q8, cb, ind.nlsf[0] as usize);
        for i in 0..cb.order {
            let mut ix = dec.icdf(&cb.ec_icdf[ec_ix[i] as usize..], 8) as i32;
            if ix == 0 {
                ix -= dec.icdf(&t::SILK_NLSF_EXT_ICDF, 8) as i32;
            } else if ix == 8 {
                ix += dec.icdf(&t::SILK_NLSF_EXT_ICDF, 8) as i32;
            }
            ind.nlsf[i + 1] = (ix - 4) as i8;
        }
        ind.nlsf_interp_q2 = if self.nb_subfr == 4 { dec.icdf(&t::SILK_NLSF_INTERPOLATION_FACTOR_ICDF, 8) as i8 } else { 4 };
        if ind.signal_type as i32 == TYPE_VOICED {
            let mut absolute = true;
            if cond_coding == CODE_CONDITIONALLY && self.ec_prev_signal_type == TYPE_VOICED {
                let delta = dec.icdf(&t::SILK_PITCH_DELTA_ICDF, 8) as i32;
                if delta > 0 {
                    ind.lag_index = (self.ec_prev_lag_index as i32 + delta - 9) as i16;
                    absolute = false;
                }
            }
            if absolute {
                ind.lag_index = (dec.icdf(&t::SILK_PITCH_LAG_ICDF, 8) as i32 * (self.fs_khz >> 1)) as i16;
                ind.lag_index += dec.icdf(self.pitch_lag_low_bits_icdf, 8) as i16;
            }
            self.ec_prev_lag_index = ind.lag_index;
            ind.contour = dec.icdf(self.pitch_contour_icdf, 8) as i8;
            ind.per_index = dec.icdf(&t::SILK_LTP_PER_INDEX_ICDF, 8) as i8;
            let tab: &[u8] = match ind.per_index { 0 => &t::SILK_LTP_GAIN_ICDF_0, 1 => &t::SILK_LTP_GAIN_ICDF_1, _ => &t::SILK_LTP_GAIN_ICDF_2 };
            for k in 0..self.nb_subfr { ind.ltp[k] = dec.icdf(tab, 8) as i8; }
            ind.ltp_scale_index = if cond_coding == CODE_INDEPENDENTLY { dec.icdf(&t::SILK_LTPSCALE_ICDF, 8) as i8 } else { 0 };
        }
        self.ec_prev_signal_type = ind.signal_type as i32;
        ind.seed = dec.icdf(&t::SILK_UNIFORM4_ICDF, 8) as i8;
    }

    fn decode_parameters(&mut self, ctrl: &mut Ctrl, cond_coding: i32) {
        // silk_gains_dequant
        for k in 0..self.nb_subfr {
            let ind = self.indices.gains[k] as i32;
            if k == 0 && cond_coding != CODE_CONDITIONALLY {
                self.last_gain_index = ind.max(self.last_gain_index - 16);
            } else {
                let ind_tmp = ind + MIN_DELTA_GAIN_QUANT;
                let threshold = 2 * MAX_DELTA_GAIN_QUANT - N_LEVELS_QGAIN + self.last_gain_index;
                if ind_tmp > threshold {
                    self.last_gain_index += (ind_tmp << 1) - threshold;
                } else {
                    self.last_gain_index += ind_tmp;
                }
            }
            self.last_gain_index = self.last_gain_index.clamp(0, N_LEVELS_QGAIN - 1);
            ctrl.gains_q16[k] = log2lin((smulwb(INV_SCALE_Q16, self.last_gain_index) + GAIN_OFFSET).min(3967));
        }
        let order = self.lpc_order;
        let mut nlsf = [0i16; MAX_LPC_ORDER];
        let mut nlsf0 = [0i16; MAX_LPC_ORDER];
        nlsf_decode(&mut nlsf, &self.indices.nlsf, self.cb());
        nlsf2a(&mut ctrl.pred_coef_q12[1], &nlsf, order);
        if self.first_frame_after_reset { self.indices.nlsf_interp_q2 = 4; }
        if self.indices.nlsf_interp_q2 < 4 {
            for i in 0..order {
                nlsf0[i] = (self.prev_nlsf_q15[i] as i32
                    + ((self.indices.nlsf_interp_q2 as i32 * (nlsf[i] as i32 - self.prev_nlsf_q15[i] as i32)) >> 2)) as i16;
            }
            nlsf2a(&mut ctrl.pred_coef_q12[0], &nlsf0, order);
        } else {
            ctrl.pred_coef_q12[0] = ctrl.pred_coef_q12[1];
        }
        self.prev_nlsf_q15[..order].copy_from_slice(&nlsf[..order]);
        if self.loss_cnt != 0 {
            bwexpander(&mut ctrl.pred_coef_q12[0][..order], BWE_AFTER_LOSS_Q16);
            bwexpander(&mut ctrl.pred_coef_q12[1][..order], BWE_AFTER_LOSS_Q16);
        }
        if self.indices.signal_type as i32 == TYPE_VOICED {
            // silk_decode_pitch
            let (cb, size): (&[i8], usize) = match (self.fs_khz == 8, self.nb_subfr == 4) {
                (true, true) => (&t::SILK_CB_LAGS_STAGE2, 11),
                (true, false) => (&t::SILK_CB_LAGS_STAGE2_10_MS, 3),
                (false, true) => (&t::SILK_CB_LAGS_STAGE3, 34),
                (false, false) => (&t::SILK_CB_LAGS_STAGE3_10_MS, 12),
            };
            let min_lag = 2 * self.fs_khz;
            let max_lag = 18 * self.fs_khz;
            let lag = min_lag + self.indices.lag_index as i32;
            let contour = (self.indices.contour as usize).min(size - 1);
            for k in 0..self.nb_subfr {
                ctrl.pitch_l[k] = limit(lag + cb[k * size + contour] as i32, min_lag, max_lag);
            }
            let vq: &[i8] = match self.indices.per_index { 0 => &t::SILK_LTP_GAIN_VQ_0, 1 => &t::SILK_LTP_GAIN_VQ_1, _ => &t::SILK_LTP_GAIN_VQ_2 };
            for k in 0..self.nb_subfr {
                let ix = self.indices.ltp[k] as usize;
                for i in 0..LTP_ORDER { ctrl.ltp_coef_q14[k * LTP_ORDER + i] = ((vq[ix * LTP_ORDER + i] as i32) << 7) as i16; }
            }
            ctrl.ltp_scale_q14 = t::SILK_LTP_SCALES_TABLE_Q14[self.indices.ltp_scale_index as usize] as i32;
        } else {
            ctrl.pitch_l = [0; 4];
            ctrl.ltp_coef_q14 = [0; LTP_ORDER * 4];
            self.indices.per_index = 0;
            ctrl.ltp_scale_q14 = 0;
        }
    }

    fn decode_core(&mut self, ctrl: &mut Ctrl, xq: &mut [i16], pulses: &[i32]) {
        let mut slpc = [0i32; MAX_SUB_FRAME_LENGTH + MAX_LPC_ORDER];
        let mut sltp = [0i16; MAX_FRAME_LENGTH];
        let mut sltp_q15 = [0i32; 2 * MAX_FRAME_LENGTH + 8];
        let mut res_q14 = [0i32; MAX_SUB_FRAME_LENGTH];
        let offset_q10 = QUANTIZATION_OFFSETS_Q10[(self.indices.signal_type >> 1) as usize][self.indices.quant_offset_type as usize];
        let nlsf_interpolation = self.indices.nlsf_interp_q2 < 4;
        let mut rand_seed = self.indices.seed as i32;
        for i in 0..self.frame_length {
            rand_seed = silk_rand(rand_seed);
            let mut e = pulses[i] << 14;
            if e > 0 { e -= QUANT_LEVEL_ADJUST_Q10 << 4; } else if e < 0 { e += QUANT_LEVEL_ADJUST_Q10 << 4; }
            e += offset_q10 << 4;
            if rand_seed < 0 { e = -e; }
            self.exc_q14[i] = e;
            rand_seed = rand_seed.wrapping_add(pulses[i]);
        }
        slpc[..MAX_LPC_ORDER].copy_from_slice(&self.slpc_q14_buf);
        let mut sltp_buf_idx = self.ltp_mem_length;
        let order = self.lpc_order;
        let sub = self.subfr_length;
        let mut lag = 0usize;
        for k in 0..self.nb_subfr {
            let a_q12 = ctrl.pred_coef_q12[k >> 1];
            let mut signal_type = self.indices.signal_type as i32;
            let gain_q10 = ctrl.gains_q16[k] >> 6;
            let mut inv_gain_q31 = inverse32_varq(ctrl.gains_q16[k], 47);
            let gain_adj_q16 = if ctrl.gains_q16[k] != self.prev_gain_q16 {
                let g = div32_varq(self.prev_gain_q16, ctrl.gains_q16[k], 16);
                for v in slpc.iter_mut().take(MAX_LPC_ORDER) { *v = smulww(g, *v); }
                g
            } else { 1 << 16 };
            self.prev_gain_q16 = ctrl.gains_q16[k];
            if self.loss_cnt != 0 && self.prev_signal_type == TYPE_VOICED && self.indices.signal_type as i32 != TYPE_VOICED && k < 2 {
                for v in ctrl.ltp_coef_q14[k * LTP_ORDER..(k + 1) * LTP_ORDER].iter_mut() { *v = 0; }
                ctrl.ltp_coef_q14[k * LTP_ORDER + LTP_ORDER / 2] = 4096;
                signal_type = TYPE_VOICED;
                ctrl.pitch_l[k] = self.lag_prev;
            }
            let b_q14: [i16; LTP_ORDER] = ctrl.ltp_coef_q14[k * LTP_ORDER..(k + 1) * LTP_ORDER].try_into().unwrap();
            if signal_type == TYPE_VOICED {
                lag = (ctrl.pitch_l[k].max(0) as usize).min(self.ltp_mem_length - order - LTP_ORDER / 2 - 1);
                if k == 0 || (k == 2 && nlsf_interpolation) {
                    let start_idx = self.ltp_mem_length - lag - order - LTP_ORDER / 2;
                    if k == 2 {
                        let lm = self.ltp_mem_length;
                        self.out_buf[lm..lm + 2 * sub].copy_from_slice(&xq[..2 * sub]);
                    }
                    let len = self.ltp_mem_length - start_idx;
                    lpc_analysis_filter(&mut sltp[start_idx..], &self.out_buf[start_idx + k * sub..], &a_q12, len, order);
                    if k == 0 { inv_gain_q31 = smulwb(inv_gain_q31, ctrl.ltp_scale_q14) << 2; }
                    for i in 0..lag + LTP_ORDER / 2 {
                        sltp_q15[sltp_buf_idx - i - 1] = smulwb(inv_gain_q31, sltp[self.ltp_mem_length - i - 1] as i32);
                    }
                } else if gain_adj_q16 != 1 << 16 {
                    for i in 0..lag + LTP_ORDER / 2 {
                        sltp_q15[sltp_buf_idx - i - 1] = smulww(gain_adj_q16, sltp_q15[sltp_buf_idx - i - 1]);
                    }
                }
            }
            let exc = &self.exc_q14[k * sub..(k + 1) * sub];
            if signal_type == TYPE_VOICED {
                let mut p = sltp_buf_idx - lag + LTP_ORDER / 2;
                for i in 0..sub {
                    let mut pred = 2i32;
                    pred = smlawb(pred, sltp_q15[p], b_q14[0] as i32);
                    pred = smlawb(pred, sltp_q15[p - 1], b_q14[1] as i32);
                    pred = smlawb(pred, sltp_q15[p - 2], b_q14[2] as i32);
                    pred = smlawb(pred, sltp_q15[p - 3], b_q14[3] as i32);
                    pred = smlawb(pred, sltp_q15[p - 4], b_q14[4] as i32);
                    p += 1;
                    res_q14[i] = exc[i].wrapping_add(shl(pred, 1));
                    sltp_q15[sltp_buf_idx] = shl(res_q14[i], 1);
                    sltp_buf_idx += 1;
                }
            } else {
                res_q14[..sub].copy_from_slice(exc);
            }
            for i in 0..sub {
                let mut pred = (order >> 1) as i32;
                for j in 0..order { pred = smlawb(pred, slpc[MAX_LPC_ORDER + i - j - 1], a_q12[j] as i32); }
                slpc[MAX_LPC_ORDER + i] = res_q14[i].wrapping_add(shl(pred, 4));
                xq[k * sub + i] = sat16(rshift_round(smulww(slpc[MAX_LPC_ORDER + i], gain_q10), 8)) as i16;
            }
            slpc.copy_within(sub..sub + MAX_LPC_ORDER, 0);
        }
        self.slpc_q14_buf.copy_from_slice(&slpc[..MAX_LPC_ORDER]);
    }
}

// ---- Concealment and comfort noise (PLC.c, CNG.c) ----

impl Channel {
    fn plc_reset(&mut self) {
        self.plc.pitch_l_q8 = (self.frame_length as i32) << 7;
        self.plc.prev_gain_q16 = [65536, 65536];
        self.plc.subfr_length = 20;
        self.plc.nb_subfr = 2;
    }

    fn plc(&mut self, ctrl: &mut Ctrl, frame: &mut [i16], lost: bool) {
        if self.fs_khz != self.plc.fs_khz {
            self.plc_reset();
            self.plc.fs_khz = self.fs_khz;
        }
        if lost {
            self.plc_conceal(ctrl, frame);
            self.loss_cnt += 1;
        } else {
            self.plc_update(ctrl);
        }
    }

    fn plc_update(&mut self, ctrl: &Ctrl) {
        let nb = self.nb_subfr;
        self.prev_signal_type = self.indices.signal_type as i32;
        let mut ltp_gain_q14 = 0i32;
        let plc = &mut self.plc;
        if self.indices.signal_type as i32 == TYPE_VOICED {
            let mut j = 0;
            while (j * self.subfr_length) < ctrl.pitch_l[nb - 1].max(0) as usize {
                if j == nb { break; }
                let mut tmp = 0i32;
                for i in 0..LTP_ORDER { tmp += ctrl.ltp_coef_q14[(nb - 1 - j) * LTP_ORDER + i] as i32; }
                if tmp > ltp_gain_q14 {
                    ltp_gain_q14 = tmp;
                    plc.ltp_coef_q14.copy_from_slice(&ctrl.ltp_coef_q14[(nb - 1 - j) * LTP_ORDER..(nb - j) * LTP_ORDER]);
                    plc.pitch_l_q8 = ctrl.pitch_l[nb - 1 - j] << 8;
                }
                j += 1;
            }
            plc.ltp_coef_q14 = [0; LTP_ORDER];
            plc.ltp_coef_q14[LTP_ORDER / 2] = ltp_gain_q14 as i16;
            if ltp_gain_q14 < V_PITCH_GAIN_START_MIN_Q14 {
                let scale_q10 = div(V_PITCH_GAIN_START_MIN_Q14 << 10, ltp_gain_q14.max(1));
                for v in plc.ltp_coef_q14.iter_mut() { *v = (smulbb(*v as i32, scale_q10) >> 10) as i16; }
            } else if ltp_gain_q14 > V_PITCH_GAIN_START_MAX_Q14 {
                let scale_q14 = div(V_PITCH_GAIN_START_MAX_Q14 << 14, ltp_gain_q14.max(1));
                for v in plc.ltp_coef_q14.iter_mut() { *v = (smulbb(*v as i32, scale_q14) >> 14) as i16; }
            }
        } else {
            plc.pitch_l_q8 = smulbb(self.fs_khz, 18) << 8;
            plc.ltp_coef_q14 = [0; LTP_ORDER];
        }
        let order = self.lpc_order;
        plc.prev_lpc_q12[..order].copy_from_slice(&ctrl.pred_coef_q12[1][..order]);
        plc.prev_ltp_scale_q14 = ctrl.ltp_scale_q14;
        plc.prev_gain_q16 = [ctrl.gains_q16[nb - 2], ctrl.gains_q16[nb - 1]];
        plc.subfr_length = self.subfr_length;
        plc.nb_subfr = nb;
    }

    fn plc_conceal(&mut self, ctrl: &mut Ctrl, frame: &mut [i16]) {
        let order = self.lpc_order;
        let mut exc_buf = [0i16; 2 * MAX_SUB_FRAME_LENGTH];
        let mut sltp = [0i16; MAX_FRAME_LENGTH];
        let mut sltp_q14 = [0i32; 2 * MAX_FRAME_LENGTH + 8];
        let prev_gain_q10 = [self.plc.prev_gain_q16[0] >> 6, self.plc.prev_gain_q16[1] >> 6];
        if self.first_frame_after_reset { self.plc.prev_lpc_q12 = [0; MAX_LPC_ORDER]; }
        let psub = self.plc.subfr_length;
        let pnb = self.plc.nb_subfr;
        for k in 0..2 {
            for i in 0..psub {
                exc_buf[k * psub + i] = sat16(smulww(self.exc_q14[i + (k + pnb - 2) * psub], prev_gain_q10[k]) >> 8) as i16;
            }
        }
        let (energy1, shift1) = sum_sqr_shift(&exc_buf[..psub]);
        let (energy2, shift2) = sum_sqr_shift(&exc_buf[psub..2 * psub]);
        let rand_off = if (energy1 >> shift2) < (energy2 >> shift1) {
            ((pnb as isize - 1) * psub as isize - RAND_BUF_SIZE as isize).max(0) as usize
        } else {
            (pnb as isize * psub as isize - RAND_BUF_SIZE as isize).max(0) as usize
        };
        let mut b_q14 = self.plc.ltp_coef_q14;
        let mut rand_scale_q14 = self.plc.rand_scale_q14 as i32;
        let att = (self.loss_cnt.min(1)) as usize;
        let harm_gain_q15 = HARM_ATT_Q15[att];
        let mut rand_gain_q15 = if self.prev_signal_type == TYPE_VOICED { PLC_RAND_ATTENUATE_V_Q15[att] } else { PLC_RAND_ATTENUATE_UV_Q15[att] };
        bwexpander(&mut self.plc.prev_lpc_q12[..order], PLC_BWE_COEF_Q16);
        let a_q12 = self.plc.prev_lpc_q12;
        if self.loss_cnt == 0 {
            rand_scale_q14 = 1 << 14;
            if self.prev_signal_type == TYPE_VOICED {
                for v in b_q14.iter() { rand_scale_q14 -= *v as i32; }
                rand_scale_q14 = (rand_scale_q14 as i16).max(3277) as i32;
                rand_scale_q14 = (smulbb(rand_scale_q14, self.plc.prev_ltp_scale_q14) >> 14) as i16 as i32;
            } else {
                let inv_gain_q30 = lpc_inverse_pred_gain(&self.plc.prev_lpc_q12[..order]);
                let mut down = ((1i32 << 30) >> LOG2_INV_LPC_GAIN_HIGH_THRES).min(inv_gain_q30);
                down = ((1i32 << 30) >> LOG2_INV_LPC_GAIN_LOW_THRES).max(down);
                down <<= LOG2_INV_LPC_GAIN_HIGH_THRES;
                rand_gain_q15 = smulwb(down, rand_gain_q15) >> 14;
            }
        }
        let mut rand_seed = self.plc.rand_seed;
        let mut lag = rshift_round(self.plc.pitch_l_q8, 8).clamp(0, (self.ltp_mem_length - order - LTP_ORDER / 2 - 1) as i32) as usize;
        let mut sltp_buf_idx = self.ltp_mem_length;
        let idx = self.ltp_mem_length - lag - order - LTP_ORDER / 2;
        lpc_analysis_filter(&mut sltp[idx..], &self.out_buf[idx..], &a_q12, self.ltp_mem_length - idx, order);
        let inv_gain_q30 = inverse32_varq(self.plc.prev_gain_q16[1], 46).min(i32::MAX >> 1);
        for i in idx + order..self.ltp_mem_length { sltp_q14[i] = smulwb(inv_gain_q30, sltp[i] as i32); }
        for _ in 0..self.nb_subfr {
            let mut p = sltp_buf_idx + LTP_ORDER / 2 - lag;
            for _ in 0..self.subfr_length {
                let mut pred = 2i32;
                for (j, b) in b_q14.iter().enumerate() { pred = smlawb(pred, sltp_q14[p - j], *b as i32); }
                p += 1;
                rand_seed = silk_rand(rand_seed);
                let ri = ((rand_seed >> 25) & RAND_BUF_MASK) as usize;
                sltp_q14[sltp_buf_idx] = shl(smlawb(pred, self.exc_q14[rand_off + ri], rand_scale_q14), 2);
                sltp_buf_idx += 1;
            }
            for b in b_q14.iter_mut() { *b = (smulbb(harm_gain_q15, *b as i32) >> 15) as i16; }
            rand_scale_q14 = (smulbb(rand_scale_q14, rand_gain_q15) >> 15) as i16 as i32;
            self.plc.pitch_l_q8 = smlawb(self.plc.pitch_l_q8, self.plc.pitch_l_q8, PITCH_DRIFT_FAC_Q16);
            self.plc.pitch_l_q8 = self.plc.pitch_l_q8.min(smulbb(MAX_PITCH_LAG_MS, self.fs_khz) << 8);
            lag = (rshift_round(self.plc.pitch_l_q8, 8).max(0) as usize).min(self.ltp_mem_length - order - LTP_ORDER / 2 - 1);
        }
        let base = self.ltp_mem_length - MAX_LPC_ORDER;
        sltp_q14[base..base + MAX_LPC_ORDER].copy_from_slice(&self.slpc_q14_buf);
        for i in 0..self.frame_length {
            let mut pred = (order >> 1) as i32;
            for j in 0..order { pred = smlawb(pred, sltp_q14[base + MAX_LPC_ORDER + i - j - 1], a_q12[j] as i32); }
            let k = base + MAX_LPC_ORDER + i;
            sltp_q14[k] = sltp_q14[k].wrapping_add(shl(pred, 4));
            frame[i] = sat16(rshift_round(smulww(sltp_q14[k], prev_gain_q10[1]), 8)) as i16;
        }
        self.slpc_q14_buf.copy_from_slice(&sltp_q14[base + self.frame_length..base + self.frame_length + MAX_LPC_ORDER]);
        self.plc.rand_seed = rand_seed;
        self.plc.rand_scale_q14 = rand_scale_q14 as i16;
        self.plc.ltp_coef_q14 = b_q14;
        ctrl.pitch_l = [lag as i32; 4];
    }

    fn plc_glue_frames(&mut self, frame: &mut [i16]) {
        let length = frame.len();
        if self.loss_cnt != 0 {
            let (e, s) = sum_sqr_shift(frame);
            self.plc.conc_energy = e;
            self.plc.conc_energy_shift = s;
            self.plc.last_frame_lost = true;
            return;
        }
        if self.plc.last_frame_lost {
            let (mut energy, energy_shift) = sum_sqr_shift(frame);
            let plc = &mut self.plc;
            if energy_shift > plc.conc_energy_shift {
                plc.conc_energy >>= energy_shift - plc.conc_energy_shift;
            } else if energy_shift < plc.conc_energy_shift {
                energy >>= plc.conc_energy_shift - energy_shift;
            }
            if energy > plc.conc_energy {
                let lz = clz32(plc.conc_energy) - 1;
                plc.conc_energy = shl(plc.conc_energy, lz);
                energy >>= (24 - lz).max(0);
                let frac_q24 = div(plc.conc_energy, energy.max(1));
                let mut gain_q16 = sqrt_approx(frac_q24) << 4;
                let slope_q16 = div((1 << 16) - gain_q16, length as i32) << 2;
                for v in frame.iter_mut() {
                    *v = smulwb(gain_q16, *v as i32) as i16;
                    gain_q16 += slope_q16;
                    if gain_q16 > 1 << 16 { break; }
                }
            }
        }
        self.plc.last_frame_lost = false;
    }

    fn cng_reset(&mut self) {
        let step = div(32767, self.lpc_order as i32 + 1);
        let mut acc = 0;
        for i in 0..self.lpc_order {
            acc += step;
            self.cng.smth_nlsf_q15[i] = acc as i16;
        }
        self.cng.smth_gain_q16 = 0;
        self.cng.rand_seed = 3176576;
    }

    fn cng(&mut self, ctrl: &Ctrl, frame: &mut [i16]) {
        let length = frame.len();
        let order = self.lpc_order;
        if self.fs_khz != self.cng.fs_khz {
            self.cng_reset();
            self.cng.fs_khz = self.fs_khz;
        }
        if self.loss_cnt == 0 && self.prev_signal_type == TYPE_NO_VOICE_ACTIVITY {
            for i in 0..order {
                let d = self.prev_nlsf_q15[i] as i32 - self.cng.smth_nlsf_q15[i] as i32;
                self.cng.smth_nlsf_q15[i] = (self.cng.smth_nlsf_q15[i] as i32 + smulwb(d, CNG_NLSF_SMTH_Q16)) as i16;
            }
            let mut max_gain_q16 = 0;
            let mut subfr = 0;
            for i in 0..self.nb_subfr {
                if ctrl.gains_q16[i] > max_gain_q16 { max_gain_q16 = ctrl.gains_q16[i]; subfr = i; }
            }
            let sub = self.subfr_length;
            self.cng.exc_buf_q14.copy_within(0..(self.nb_subfr - 1) * sub, sub);
            self.cng.exc_buf_q14[..sub].copy_from_slice(&self.exc_q14[subfr * sub..(subfr + 1) * sub]);
            for i in 0..self.nb_subfr {
                self.cng.smth_gain_q16 = self.cng.smth_gain_q16.wrapping_add(smulwb(ctrl.gains_q16[i].wrapping_sub(self.cng.smth_gain_q16), CNG_GAIN_SMTH_Q16));
            }
        }
        if self.loss_cnt != 0 {
            let mut sig = [0i32; MAX_FRAME_LENGTH + MAX_LPC_ORDER];
            let mut exc_mask = CNG_BUF_MASK_MAX;
            while exc_mask > length as i32 { exc_mask >>= 1; }
            let mut seed = self.cng.rand_seed;
            for i in 0..length {
                seed = silk_rand(seed);
                let idx = ((seed >> 24) & exc_mask) as usize;
                sig[MAX_LPC_ORDER + i] = sat16(smulww(self.cng.exc_buf_q14[idx], self.cng.smth_gain_q16 >> 4)) as i16 as i32;
            }
            self.cng.rand_seed = seed;
            let mut a_q12 = [0i16; MAX_LPC_ORDER];
            let nlsf = self.cng.smth_nlsf_q15;
            nlsf2a(&mut a_q12, &nlsf, order);
            sig[..MAX_LPC_ORDER].copy_from_slice(&self.cng.synth_state);
            for i in 0..length {
                let mut sum_q6 = (order >> 1) as i32;
                for j in 0..order { sum_q6 = smlawb(sum_q6, sig[MAX_LPC_ORDER + i - j - 1], a_q12[j] as i32); }
                sig[MAX_LPC_ORDER + i] = sig[MAX_LPC_ORDER + i].wrapping_add(shl(sum_q6, 4));
                frame[i] = add_sat16(frame[i] as i32, rshift_round(sum_q6, 6));
            }
            self.cng.synth_state.copy_from_slice(&sig[length..length + MAX_LPC_ORDER]);
        } else {
            for v in self.cng.synth_state.iter_mut().take(order) { *v = 0; }
        }
    }
}

// ---- Frames and the decoder of one or two channels (decode_frame.c, decode_pulses.c, dec_API.c) ----

fn decode_pulses(dec: &mut Range, pulses: &mut [i32; MAX_FRAME_LENGTH + 16], signal_type: i32, quant_offset_type: i32, frame_length: usize) {
    let rate_level = dec.icdf(&t::SILK_RATE_LEVELS_ICDF[(signal_type >> 1) as usize * 9..][..9], 8);
    let mut iter = frame_length >> 4;
    if iter * 16 < frame_length { iter += 1; }
    let mut sum_pulses = [0i32; MAX_FRAME_LENGTH / 16 + 1];
    let mut n_lshifts = [0i32; MAX_FRAME_LENGTH / 16 + 1];
    let row = |r: usize| &t::SILK_PULSES_PER_BLOCK_ICDF[r * 18..(r + 1) * 18];
    for i in 0..iter {
        sum_pulses[i] = dec.icdf(row(rate_level), 8) as i32;
        while sum_pulses[i] == 17 {
            n_lshifts[i] += 1;
            let skip = (n_lshifts[i] == 10) as usize;
            sum_pulses[i] = dec.icdf(&row(9)[skip..], 8) as i32;
            if n_lshifts[i] > 10 { break; }
        }
    }
    for i in 0..iter {
        let block = &mut pulses[i * 16..i * 16 + 16];
        if sum_pulses[i] > 0 { shell_decoder(block, dec, sum_pulses[i]); } else { block.iter_mut().for_each(|v| *v = 0); }
    }
    for i in 0..iter {
        if n_lshifts[i] > 0 {
            let nls = n_lshifts[i];
            for k in 0..16 {
                let mut abs_q = pulses[i * 16 + k];
                for _ in 0..nls { abs_q = (abs_q << 1) + dec.icdf(&t::SILK_LSB_ICDF, 8) as i32; }
                pulses[i * 16 + k] = abs_q;
            }
            sum_pulses[i] |= nls << 5;
        }
    }
    // silk_decode_signs
    let icdf_off = 7 * (quant_offset_type + (signal_type << 1)) as usize;
    let blocks = (frame_length + 8) >> 4;
    for i in 0..blocks {
        let p = sum_pulses[i];
        if p > 0 {
            let icdf = [t::SILK_SIGN_ICDF[icdf_off + (p & 0x1F).min(6) as usize], 0];
            for j in 0..16 {
                let q = &mut pulses[i * 16 + j];
                if *q > 0 { *q *= ((dec.icdf(&icdf, 8) as i32) << 1) - 1; }
            }
        }
    }
}

fn shell_decoder(out: &mut [i32], dec: &mut Range, pulses4: i32) {
    let split = |dec: &mut Range, p: i32, table: &[u8]| -> (i32, i32) {
        if p > 0 {
            let c = dec.icdf(&table[t::SILK_SHELL_CODE_TABLE_OFFSETS[p as usize] as usize..], 8) as i32;
            (c, p - c)
        } else { (0, 0) }
    };
    let (t0, t1, t2, t3) = (&t::SILK_SHELL_CODE_TABLE0[..], &t::SILK_SHELL_CODE_TABLE1[..], &t::SILK_SHELL_CODE_TABLE2[..], &t::SILK_SHELL_CODE_TABLE3[..]);
    let mut p3 = [0i32; 2];
    let mut p2 = [0i32; 4];
    let mut p1 = [0i32; 8];
    (p3[0], p3[1]) = split(dec, pulses4, t3);
    (p2[0], p2[1]) = split(dec, p3[0], t2);
    (p1[0], p1[1]) = split(dec, p2[0], t1);
    (out[0], out[1]) = split(dec, p1[0], t0);
    (out[2], out[3]) = split(dec, p1[1], t0);
    (p1[2], p1[3]) = split(dec, p2[1], t1);
    (out[4], out[5]) = split(dec, p1[2], t0);
    (out[6], out[7]) = split(dec, p1[3], t0);
    (p2[2], p2[3]) = split(dec, p3[1], t2);
    (p1[4], p1[5]) = split(dec, p2[2], t1);
    (out[8], out[9]) = split(dec, p1[4], t0);
    (out[10], out[11]) = split(dec, p1[5], t0);
    (p1[6], p1[7]) = split(dec, p2[3], t1);
    (out[12], out[13]) = split(dec, p1[6], t0);
    (out[14], out[15]) = split(dec, p1[7], t0);
}

impl Channel {
    fn decode_frame(&mut self, dec: &mut Range, out: &mut [i16], lost_flag: i32, cond_coding: i32) -> usize {
        let mut ctrl = Ctrl::default();
        let mut l = self.frame_length;
        if lost_flag == DECODE_NORMAL || (lost_flag == DECODE_LBRR && self.lbrr_flags[self.n_frames_decoded.min(2)]) {
            let mut pulses = [0i32; MAX_FRAME_LENGTH + 16];
            self.decode_indices(dec, self.n_frames_decoded.min(2), lost_flag != DECODE_NORMAL, cond_coding);
            decode_pulses(dec, &mut pulses, self.indices.signal_type as i32, self.indices.quant_offset_type as i32, self.frame_length);
            self.decode_parameters(&mut ctrl, cond_coding);
            l = self.frame_length;
            self.decode_core(&mut ctrl, &mut out[..l], &pulses);
            self.plc(&mut ctrl, &mut out[..l], false);
            self.loss_cnt = 0;
            self.prev_signal_type = self.indices.signal_type as i32;
            self.first_frame_after_reset = false;
        } else {
            self.plc(&mut ctrl, &mut out[..l], true);
        }
        let mv_len = self.ltp_mem_length - self.frame_length;
        self.out_buf.copy_within(self.frame_length..self.frame_length + mv_len, 0);
        self.out_buf[mv_len..mv_len + self.frame_length].copy_from_slice(&out[..self.frame_length]);
        self.plc_glue_frames(&mut out[..l]);
        self.cng(&ctrl, &mut out[..l]);
        self.lag_prev = ctrl.pitch_l[self.nb_subfr - 1];
        l
    }
}

/// What the Opus layer tells SILK about a packet (silk_DecControlStruct).
#[derive(Clone, Copy, Default)]
pub struct Control {
    pub n_channels_api: usize,
    pub n_channels_internal: usize,
    pub internal_sample_rate: i32,
    pub payload_size_ms: i32,
    /// The pitch lag of the last voiced frame at 48 kHz, or 0.
    pub prev_pitch_lag: i32,
}

/// A SILK decoder of one or two channels, at 48 kHz.
pub struct Silk {
    ch: [Channel; 2],
    pred_prev_q13: [i16; 2],
    s_mid: [i16; 2],
    s_side: [i16; 2],
    n_channels_api: usize,
    n_channels_internal: usize,
    prev_decode_only_middle: bool,
}

fn stereo_decode_pred(dec: &mut Range, pred_q13: &mut [i32; 2]) {
    let n = dec.icdf(&t::SILK_STEREO_PRED_JOINT_ICDF, 8) as i32;
    let mut ix = [[0i32; 3]; 2];
    ix[0][2] = n / 5;
    ix[1][2] = n - 5 * ix[0][2];
    for row in ix.iter_mut() {
        row[0] = dec.icdf(&t::SILK_UNIFORM3_ICDF, 8) as i32;
        row[1] = dec.icdf(&t::SILK_UNIFORM5_ICDF, 8) as i32;
    }
    for n in 0..2 {
        ix[n][0] += 3 * ix[n][2];
        let q = &t::SILK_STEREO_PRED_QUANT_Q13;
        let i0 = (ix[n][0] as usize).min(q.len() - 2);
        let low_q13 = q[i0] as i32;
        let step_q13 = smulwb(q[i0 + 1] as i32 - low_q13, 6554);
        pred_q13[n] = smlabb(low_q13, step_q13, 2 * ix[n][1] + 1);
    }
    pred_q13[0] -= pred_q13[1];
}

impl Default for Silk {
    fn default() -> Self { Self::new() }
}

impl Silk {
    pub fn new() -> Self {
        Silk { ch: [Channel::new(), Channel::new()], pred_prev_q13: [0; 2], s_mid: [0; 2], s_side: [0; 2], n_channels_api: 0, n_channels_internal: 0, prev_decode_only_middle: false }
    }

    /// silk_InitDecoder with RFC 8251 section 3: the stereo state is cleared too.
    pub fn reset(&mut self) {
        self.ch = [Channel::new(), Channel::new()];
        self.pred_prev_q13 = [0; 2];
        self.s_mid = [0; 2];
        self.s_side = [0; 2];
        self.prev_decode_only_middle = false;
    }

    #[cfg(test)]
    pub fn heard(&self, part: usize) -> &[i16] { &self.ch[part].out_buf[..self.ch[part].ltp_mem_length] }

    fn ms_to_lr(&mut self, x1: &mut [i16], x2: &mut [i16], pred_q13: &[i32; 2], fs_khz: i32, frame_length: usize) {
        x1[..2].copy_from_slice(&self.s_mid);
        x2[..2].copy_from_slice(&self.s_side);
        self.s_mid.copy_from_slice(&x1[frame_length..frame_length + 2]);
        self.s_side.copy_from_slice(&x2[frame_length..frame_length + 2]);
        let mut pred0 = self.pred_prev_q13[0] as i32;
        let mut pred1 = self.pred_prev_q13[1] as i32;
        let interp = (STEREO_INTERP_LEN_MS * fs_khz) as usize;
        let denom_q16 = (1 << 16) / (STEREO_INTERP_LEN_MS * fs_khz);
        let delta0 = rshift_round(smulbb(pred_q13[0] - self.pred_prev_q13[0] as i32, denom_q16), 16);
        let delta1 = rshift_round(smulbb(pred_q13[1] - self.pred_prev_q13[1] as i32, denom_q16), 16);
        for n in 0..frame_length {
            if n < interp {
                pred0 += delta0;
                pred1 += delta1;
            } else if n == interp {
                pred0 = pred_q13[0];
                pred1 = pred_q13[1];
            }
            let mut sum = shl((x1[n] as i32 + x1[n + 2] as i32).wrapping_add((x1[n + 1] as i32) << 1), 9);
            sum = smlawb((x2[n + 1] as i32) << 8, sum, pred0);
            sum = smlawb(sum, (x1[n + 1] as i32) << 11, pred1);
            x2[n + 1] = sat16(rshift_round(sum, 8)) as i16;
        }
        self.pred_prev_q13 = [pred_q13[0] as i16, pred_q13[1] as i16];
        for n in 0..frame_length {
            let sum = x1[n + 1] as i32 + x2[n + 1] as i32;
            let diff = x1[n + 1] as i32 - x2[n + 1] as i32;
            x1[n + 1] = sat16(sum) as i16;
            x2[n + 1] = sat16(diff) as i16;
        }
    }

    /// Decodes one SILK frame of a packet into `out` (interleaved at 48 kHz) and returns the samples a channel (silk_Decode).
    pub fn decode(&mut self, ctl: &mut Control, lost_flag: i32, new_packet: bool, dec: &mut Range, out: &mut [i16]) -> Result<usize, ()> {
        let nci = ctl.n_channels_internal;
        let nca = ctl.n_channels_api;
        let mut decode_only_middle = false;
        let mut ms_pred_q13 = [0i32; 2];
        let mut tmp1 = [[0i16; MAX_FRAME_LENGTH + 2]; 2];
        let mut tmp2 = [0i16; 960];
        if new_packet { for n in 0..nci { self.ch[n].n_frames_decoded = 0; } }
        if nci > self.n_channels_internal { self.ch[1] = Channel::new(); }
        let stereo_to_mono = nci == 1 && self.n_channels_internal == 2 && ctl.internal_sample_rate == 1000 * self.ch[0].fs_khz;
        if self.ch[0].n_frames_decoded == 0 {
            for n in 0..nci {
                let (frames, subfr) = match ctl.payload_size_ms { 0 | 10 => (1, 2), 20 => (1, 4), 40 => (2, 4), 60 => (3, 4), _ => return Err(()) };
                self.ch[n].n_frames_per_packet = frames;
                self.ch[n].nb_subfr = subfr;
                let fs_khz_dec = (ctl.internal_sample_rate >> 10) + 1;
                if fs_khz_dec != 8 && fs_khz_dec != 12 && fs_khz_dec != 16 { return Err(()); }
                self.ch[n].set_fs(fs_khz_dec, 48000);
            }
        }
        if nca == 2 && nci == 2 && (self.n_channels_api == 1 || self.n_channels_internal == 1) {
            self.pred_prev_q13 = [0; 2];
            self.s_side = [0; 2];
            self.ch[1].resampler = self.ch[0].resampler;
        }
        self.n_channels_api = nca;
        self.n_channels_internal = nci;
        if lost_flag != PACKET_LOST && self.ch[0].n_frames_decoded == 0 {
            for n in 0..nci {
                for i in 0..self.ch[n].n_frames_per_packet { self.ch[n].vad_flags[i] = dec.bit_logp(1); }
                self.ch[n].lbrr_flag = dec.bit_logp(1);
            }
            for n in 0..nci {
                self.ch[n].lbrr_flags = [false; 3];
                if self.ch[n].lbrr_flag {
                    let fpp = self.ch[n].n_frames_per_packet;
                    if fpp == 1 {
                        self.ch[n].lbrr_flags[0] = true;
                    } else {
                        let tab: &[u8] = if fpp == 2 { &t::SILK_LBRR_FLAGS_2_ICDF } else { &t::SILK_LBRR_FLAGS_3_ICDF };
                        let sym = dec.icdf(tab, 8) + 1;
                        for i in 0..fpp { self.ch[n].lbrr_flags[i] = (sym >> i) & 1 != 0; }
                    }
                }
            }
            if lost_flag == DECODE_NORMAL {
                // Skip the redundant (LBRR) frames.
                for i in 0..self.ch[0].n_frames_per_packet {
                    for n in 0..nci {
                        if self.ch[n].lbrr_flags[i] {
                            let mut pulses = [0i32; MAX_FRAME_LENGTH + 16];
                            if nci == 2 && n == 0 {
                                stereo_decode_pred(dec, &mut ms_pred_q13);
                                if !self.ch[1].lbrr_flags[i] { decode_only_middle = dec.icdf(&t::SILK_STEREO_ONLY_CODE_MID_ICDF, 8) != 0; }
                            }
                            let cond = if i > 0 && self.ch[n].lbrr_flags[i - 1] { CODE_CONDITIONALLY } else { CODE_INDEPENDENTLY };
                            self.ch[n].decode_indices(dec, i, true, cond);
                            let c = &self.ch[n];
                            decode_pulses(dec, &mut pulses, c.indices.signal_type as i32, c.indices.quant_offset_type as i32, c.frame_length);
                        }
                    }
                }
            }
        }
        let fd = self.ch[0].n_frames_decoded.min(2);
        if nci == 2 {
            if lost_flag == DECODE_NORMAL || (lost_flag == DECODE_LBRR && self.ch[0].lbrr_flags[fd]) {
                stereo_decode_pred(dec, &mut ms_pred_q13);
                if (lost_flag == DECODE_NORMAL && !self.ch[1].vad_flags[fd]) || (lost_flag == DECODE_LBRR && !self.ch[1].lbrr_flags[fd]) {
                    decode_only_middle = dec.icdf(&t::SILK_STEREO_ONLY_CODE_MID_ICDF, 8) != 0;
                } else {
                    decode_only_middle = false;
                }
            } else {
                ms_pred_q13 = [self.pred_prev_q13[0] as i32, self.pred_prev_q13[1] as i32];
            }
        }
        if nci == 2 && !decode_only_middle && self.prev_decode_only_middle {
            let c = &mut self.ch[1];
            c.out_buf = [0; MAX_FRAME_LENGTH + 2 * MAX_SUB_FRAME_LENGTH];
            c.slpc_q14_buf = [0; MAX_LPC_ORDER];
            c.lag_prev = 100;
            c.last_gain_index = 10;
            c.prev_signal_type = TYPE_NO_VOICE_ACTIVITY;
            c.first_frame_after_reset = true;
        }
        let has_side = if lost_flag == DECODE_NORMAL {
            !decode_only_middle
        } else {
            !self.prev_decode_only_middle || (nci == 2 && lost_flag == DECODE_LBRR && self.ch[1].lbrr_flags[self.ch[1].n_frames_decoded.min(2)])
        };
        let mut n_out_dec = 0usize;
        for n in 0..nci {
            if n == 0 || has_side {
                let frame_index = self.ch[0].n_frames_decoded as isize - n as isize;
                let cond = if frame_index <= 0 {
                    CODE_INDEPENDENTLY
                } else if lost_flag == DECODE_LBRR {
                    if self.ch[n].lbrr_flags[(frame_index - 1) as usize] { CODE_CONDITIONALLY } else { CODE_INDEPENDENTLY }
                } else if n > 0 && self.prev_decode_only_middle {
                    CODE_INDEPENDENTLY_NO_LTP_SCALING
                } else {
                    CODE_CONDITIONALLY
                };
                n_out_dec = self.ch[n].decode_frame(dec, &mut tmp1[n][2..], lost_flag, cond);
            } else {
                for v in tmp1[n][2..2 + n_out_dec].iter_mut() { *v = 0; }
            }
            self.ch[n].n_frames_decoded += 1;
        }
        if nca == 2 && nci == 2 {
            let (a, b) = tmp1.split_at_mut(1);
            let fs = self.ch[0].fs_khz;
            self.ms_to_lr(&mut a[0], &mut b[0], &ms_pred_q13, fs, n_out_dec);
        } else {
            tmp1[0][..2].copy_from_slice(&self.s_mid);
            self.s_mid.copy_from_slice(&tmp1[0][n_out_dec..n_out_dec + 2]);
        }
        let n_out = n_out_dec * 48 / self.ch[0].fs_khz as usize;
        for n in 0..nca.min(nci) {
            self.ch[n].resampler.run(&mut tmp2, &tmp1[n][1..1 + n_out_dec]);
            for i in 0..n_out { out[n + nca * i] = tmp2[i]; }
        }
        if nca == 2 && nci == 1 {
            if stereo_to_mono {
                self.ch[1].resampler.run(&mut tmp2, &tmp1[0][1..1 + n_out_dec]);
                for i in 0..n_out { out[1 + 2 * i] = tmp2[i]; }
            } else {
                for i in 0..n_out { out[1 + 2 * i] = out[2 * i]; }
            }
        }
        ctl.prev_pitch_lag = if self.ch[0].prev_signal_type == TYPE_VOICED {
            self.ch[0].lag_prev * [6, 4, 3][((self.ch[0].fs_khz - 8) >> 2) as usize]
        } else { 0 };
        if lost_flag == PACKET_LOST {
            for n in 0..self.n_channels_internal { self.ch[n].last_gain_index = 10; }
        } else {
            self.prev_decode_only_middle = decode_only_middle;
        }
        Ok(n_out)
    }
}
