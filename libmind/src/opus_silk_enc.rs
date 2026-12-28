//! Opus's speech layer, SILK, written (269-APP-0273): sound of one channel at 16 kHz into frames of 20 ms (RFC 6716
//! section 4.2). The analysis is our own, after the reference encoder's plan and its constants: what is voiced and how
//! long its period is, the prediction from the period before (LTP) and from the samples before (LPC), how the noise is
//! shaped under the sound, and how coarse the steps are. How the indices, the pulses, the gains and the spectrum are
//! coded, and the loop that chooses the pulses, are ported from RFC 6716's Appendix A: Copyright 1994-2011 IETF Trust,
//! Xiph.Org, Skype Limited, Octasic, Jean-Marc Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding,
//! Erik de Castro Lopo; BSD-3-Clause, LICENSES/BSD-3-Clause-opus.txt.
//! The loop predicts from what the decoder will have, computed by the decoder's own arithmetic to the bit.
use super::super::range::Writer;
use super::*;

pub const FRAME: usize = 320;
const SUB: usize = 80;
const ORDER: usize = 16;
/// The past a frame is predicted from, and what is to be known of the sound after it.
const PAST: usize = 320;
pub const AHEAD: usize = 80;
/// Lags of a voice's period, in samples: 18 ms down to 2.
const LAGS: (usize, usize) = (32, 287);
/// Paths kept while pulses are chosen, and the samples until a choice is final.
const PATHS: usize = 4;
const DELAY: usize = 32;
const BEAM: usize = 4;
const SURVIVORS: usize = 12;
/// The least part of a frame's energy its prediction may leave, and a packet's first: what a decoder that begins there has
/// wrong rings on for less long.
const LEFT: f64 = 1e-4;
const LEFT_FIRST: f64 = 1e-3;
/// How many dB less the sound is worth where nobody speaks.
const QUIET: f64 = 10.0;

// ---- Mathematics `core` does not have ----

fn sqrt(v: f64) -> f64 {
    if v <= 0.0 { return 0.0; }
    let mut y = f64::from_bits((v.to_bits() >> 1) + (1023 << 51));
    for _ in 0..4 { y = 0.5 * (y + v / y); }
    y
}

pub fn log2(v: f64) -> f64 {
    let bits = v.max(1e-300).to_bits();
    let (mut power, mut m) = ((bits >> 52) as i32 - 1023, f64::from_bits(bits & ((1 << 52) - 1) | 1023 << 52));
    if m > 1.4142 { m *= 0.5; power += 1; }
    let t = (m - 1.0) / (m + 1.0);
    let s = t * t;
    power as f64 + 2.885390081777927 * t * (1.0 + s * (1.0 / 3.0 + s * (0.2 + s * (1.0 / 7.0 + s / 9.0))))
}

fn exp2(v: f64) -> f64 {
    let v = v.clamp(-500.0, 500.0);
    let whole = v as i32 - (v < 0.0) as i32;
    let x = (v - whole as f64) * 0.6931471805599453;
    let part = 1.0 + x * (1.0 + x / 2.0 * (1.0 + x / 3.0 * (1.0 + x / 4.0 * (1.0 + x / 5.0 * (1.0 + x / 6.0 * (1.0 + x / 7.0 * (1.0 + x / 8.0)))))));
    part * f64::from_bits(((whole + 1023) as u64) << 52)
}

fn sigmoid(v: f64) -> f64 { 1.0 / (1.0 + exp2(-1.4426950408889634 * v)) }

// 128 log2 of a whole number, as SILK takes it.
fn lin2log(v: i32) -> i32 {
    let lz = clz32(v);
    let frac_q7 = ror32(v, 24 - lz) & 0x7f;
    ((31 - lz) << 7) + smlawb(frac_q7, frac_q7 * (128 - frac_q7), 179)
}

// What a symbol of an inverse cumulative table costs, in 1/32 bits.
fn cost_q5(icdf: &[u8], symbol: usize) -> i32 {
    let above = if symbol == 0 { 256 } else { icdf[symbol - 1] as i32 };
    (1024 - lin2log((above - icdf[symbol] as i32).max(1))) >> 2
}

// ---- Analysis ----

// The predictor of a signal by its autocorrelation, and the energy it leaves.
fn levinson(r: &[f64; ORDER + 1]) -> ([f64; ORDER], f64) {
    let (mut a, mut left) = ([0.0; ORDER], r[0]);
    for m in 0..ORDER {
        let mut k = r[m + 1];
        for j in 0..m { k -= a[j] * r[m - j]; }
        if left <= 0.0 { break; }
        k = (k / left).clamp(-0.9999, 0.9999);
        let old = a;
        for j in 0..m { a[j] = old[j] - k * old[m - 1 - j]; }
        a[m] = k;
        left *= 1.0 - k * k;
    }
    (a, left)
}

// The autocorrelation of sound under a window that rises over `slope.len()` samples and falls over as many.
fn correlate(x: &[i16], slope: &[i32]) -> [f64; ORDER + 1] {
    let (mut held, n, edge) = ([0i32; 384], x.len(), slope.len());
    for (at, (to, &v)) in held.iter_mut().zip(x).enumerate() {
        let from_edge = at.min(n - 1 - at);
        *to = if from_edge < edge { v as i32 * slope[from_edge] >> 15 } else { v as i32 };
    }
    let held = &held[..n];
    core::array::from_fn(|lag| held[lag..].iter().zip(held).map(|(&a, &b)| (a * b) as i64).sum::<i64>() as f64)
}

fn expand(a: &mut [f64; ORDER], by: f64) {
    let mut f = 1.0;
    for v in a.iter_mut() { f *= by; *v *= f; }
}

// A subframe's products x[n-i] x[n-j], summed over it; `at`: its first sample.
type Products = [[f64; ORDER + 1]; ORDER + 1];
fn products(x: &[i32], at: usize) -> Products {
    let mut out = [[0.0; ORDER + 1]; ORDER + 1];
    for lag in 0..=ORDER {
        let mut sum: i64 = (at..at + SUB).map(|n| x[n] as i64 * x[n - lag] as i64).sum();
        for i in 0..=ORDER - lag {
            (out[i][i + lag], out[i + lag][i]) = (sum as f64, sum as f64);
            if i + lag == ORDER { break; }
            let (enters, leaves) = (at - 1 - i, at + SUB - 1 - i);
            sum += x[enters] as i64 * x[enters - lag] as i64 - x[leaves] as i64 * x[leaves - lag] as i64;
        }
    }
    out
}

// The energy a predictor leaves of what the products are of.
fn left_by(p: &Products, a: &[f64; ORDER]) -> f64 {
    let whole: [f64; ORDER + 1] = core::array::from_fn(|i| if i == 0 { 1.0 } else { -a[i - 1] });
    let mut sum = 0.0;
    for i in 0..=ORDER {
        let mut row = 0.5 * p[i][i] * whole[i];
        for j in i + 1..=ORDER { row += p[i][j] * whole[j]; }
        sum += 2.0 * row * whole[i];
    }
    sum.max(0.0)
}

// Burg's predictor from the products (the covariance lattice), stable by its making, whose gain is at most 1 / `floor`.
fn burg(p: &Products, floor: f64) -> [f64; ORDER] {
    let mut w = [0.0; ORDER + 1];
    w[0] = 1.0;
    let (mut gain, ridge) = (1.0, p[0][0] * 1e-5 + 1.0);
    for m in 0..ORDER {
        let (mut ahead, mut behind, mut cross) = (ridge, ridge, 0.0);
        for i in 0..=m {
            let (mut f, mut b, mut c) = (0.0, 0.0, 0.0);
            for j in 0..=m {
                f += w[j] * p[i][j];
                b += w[j] * p[m + 1 - i][m + 1 - j];
                c += w[j] * p[i][m + 1 - j];
            }
            ahead += w[i] * f;
            behind += w[i] * b;
            cross += w[i] * c;
        }
        let mut k = (-2.0 * cross / (ahead + behind)).clamp(-0.9999, 0.9999);
        let last = gain * (1.0 - k * k) <= floor;
        if last { let most = sqrt((1.0 - floor / gain).max(0.0)); k = if k < 0.0 { -most } else { most }; }
        gain *= 1.0 - k * k;
        let old = w;
        for i in 1..=m + 1 { w[i] = old[i] + k * old[m + 1 - i]; }
        if last { break; }
    }
    core::array::from_fn(|i| -w[i + 1])
}

// ---- The spectrum: line spectral frequencies ----

// Where the predictor's two halves are zero on the unit circle, in steps of pi / 32768, by the table `nlsf2a` goes back by.
fn to_nlsf(a: &[f64; ORDER]) -> [i16; ORDER] {
    let mut a = *a;
    'again: for round in 0..24 {
        const HALF: usize = ORDER / 2;
        let mut halves = [[0.0f64; HALF + 1]; 2];
        for (side, p) in halves.iter_mut().enumerate() {
            let sign = if side == 0 { -1.0 } else { 1.0 };
            p[HALF] = 1.0;
            for k in 0..HALF { p[k] = -a[HALF - 1 - k] + sign * a[HALF + k]; }
            for k in (1..=HALF).rev() { p[k - 1] += sign * p[k]; }
            // From sums of cosines to a polynomial of 2 cos.
            for k in 2..=HALF {
                for n in (k + 1..=HALF).rev() { p[n - 2] -= p[n]; }
                p[k - 2] -= 2.0 * p[k];
            }
        }
        let value = |side: usize, at: i32| {
            let (k, part) = ((at >> 8) as usize, (at & 255) as f64 / 256.0);
            let (x0, x1) = (t::SILK_LSF_COS_TAB_FIX_Q12[k] as f64, t::SILK_LSF_COS_TAB_FIX_Q12[(k + 1).min(128)] as f64);
            let x = (x0 + (x1 - x0) * part) / 4096.0;
            halves[side].iter().rev().fold(0.0, |sum, &c| sum * x + c)
        };
        let (mut out, mut from) = ([0i16; ORDER], 0i32);
        for (i, to) in out.iter_mut().enumerate() {
            // Both halves begin above zero, and their zeros take turns.
            let past = |at: i32| (value(i & 1, at) < 0.0) == (i & 2 == 0);
            let mut low = from;
            let mut high = (from | 255) + 1;
            while !past(high) {
                if high >= 1 << 15 { expand(&mut a, 1.0 - (10 + round) as f64 * 5e-4); continue 'again; }
                (low, high) = (high, high + 256);
            }
            while high - low > 1 { let middle = (low + high) / 2; if past(middle) { high = middle; } else { low = middle; } }
            (*to, from) = (high.min(32767) as i16, high.min(32767));
        }
        return out;
    }
    core::array::from_fn(|i| ((i + 1) * 32768 / (ORDER + 1)) as i16)
}

// How much an error in each of the frequencies is heard: those close to one another make a peak.
fn weights(nlsf: &[i16; ORDER]) -> [i32; ORDER] {
    let near = |low: i32, high: i32| (1 << 17) / (high - low).max(1);
    core::array::from_fn(|i| {
        let below = near(if i == 0 { 0 } else { nlsf[i - 1] as i32 }, nlsf[i] as i32);
        let above = near(nlsf[i] as i32, if i == ORDER - 1 { 1 << 15 } else { nlsf[i + 1] as i32 });
        (below + above).min(32767)
    })
}

// The indices of a spectrum, and the spectrum the decoder makes of them (NLSF_encode.c, NLSF_del_dec_quant.c).
fn code_nlsf(nlsf: &mut [i16; ORDER], w: &[i32; ORDER], mu_q20: i64, voiced: bool) -> [i8; ORDER + 1] {
    let cb = &CB_WB;
    nlsf_stabilize(nlsf, cb.delta_min_q15);
    let mut order: [(i64, usize); NLSF_VECTORS] = core::array::from_fn(|v| {
        ((0..ORDER).map(|i| { let d = nlsf[i] as i64 - ((cb.cb1_q8[v * ORDER + i] as i64) << 7); d * d }).sum(), v)
    });
    order.sort_unstable();
    let first_icdf = &cb.cb1_icdf[voiced as usize * NLSF_VECTORS..][..NLSF_VECTORS];
    let step = |index: i32| match index { 0 => 0, i if i > 0 => (i << 10) - 102, i => (i << 10) + 102 };
    let mut best = (i64::MAX, [0i8; ORDER + 1]);
    for &(_, first) in order.iter().take(SURVIVORS) {
        let base: [i16; ORDER] = core::array::from_fn(|i| (cb.cb1_q8[first * ORDER + i] as i16) << 7);
        let own = weights(&base);
        let (mut ec_ix, mut pred_q8) = ([0i16; ORDER], [0u8; ORDER]);
        nlsf_unpack(&mut ec_ix, &mut pred_q8, cb, first);
        // A few paths from the last frequency to the first, as each is predicted from the one above it.
        let start = cost_q5(first_icdf, first) as i64 * mu_q20;
        let mut paths = [(start, 0i32, [0i8; ORDER + 1]); BEAM];
        let mut count = 1;
        for i in (0..ORDER).rev() {
            let x_q10 = (nlsf[i] as i32 - base[i] as i32) * sqrt_approx(own[i] << 16) >> 14;
            let w_q5 = ((w[i] << 5) / own[i]) as i64;
            let rates = &cb.ec_icdf[ec_ix[i] as usize..][..9];
            let mut next = [(i64::MAX, 0i32, [0i8; ORDER + 1]); 2 * BEAM];
            for (p, &(cost, above, ref indices)) in paths[..count].iter().enumerate() {
                let pred = above * pred_q8[i] as i32 >> 8;
                let low = (((x_q10 - pred) as i64 * 65536 / cb.quant_step_q16 as i64) >> 10).clamp(-10, 9) as i32;
                for (side, index) in [low, low + 1].into_iter().enumerate() {
                    let out = smlawb(pred, step(index), cb.quant_step_q16);
                    let rate = if index.abs() >= 4 { cost_q5(rates, if index < 0 { 0 } else { 8 }) + cost_q5(&t::SILK_NLSF_EXT_ICDF, index.unsigned_abs() as usize - 4) } else { cost_q5(rates, (index + 4) as usize) };
                    let miss = (x_q10 - out) as i64;
                    let mut indices = *indices;
                    indices[i + 1] = index as i8;
                    next[2 * p + side] = (cost + miss * miss * w_q5 + rate as i64 * mu_q20, out, indices);
                }
            }
            next.sort_unstable_by_key(|path| path.0);
            count = (2 * count).min(BEAM);
            paths.copy_from_slice(&next[..BEAM]);
        }
        if paths[0].0 < best.0 { best = (paths[0].0, paths[0].2); best.1[0] = first as i8; }
    }
    nlsf_decode(nlsf, &best.1, cb);
    best.1
}

// ---- The noise-shaping loop (NSQ_del_dec.c) ----

/// One path of choices: what the decoder would have by it, the error so far, and the choices not final yet.
#[derive(Clone, Copy)]
struct Path {
    lpc: [i32; ORDER + SUB], error: [i32; ORDER + SUB],
    tilted: i32, seed: i32, first_seed: i32, cost: i64,
    seeds: [i32; DELAY], q_q10: [i32; DELAY], x_q14: [i32; DELAY], pred_q15: [i32; DELAY], shape: [i32; DELAY],
}

/// What a frame's loop goes by.
struct Shaping {
    ar_q13: [[i32; ORDER]; 4], harmonic_q14: [i32; 4], tilt_q14: [i32; 4], low_ma_q14: [i32; 4], low_ar_q14: [i32; 4],
    lambda_q10: i32,
}

/// The decoder's state as the encoder follows it, and the noise made so far.
#[derive(Clone)]
struct Loop {
    out: [i16; PAST + FRAME], shape: [i32; PAST + FRAME],
    lpc: [i32; ORDER], error: [i32; ORDER], tilted: i32, gain_q16: i32,
}

impl Loop {
    fn new() -> Self { Loop { out: [0; PAST + FRAME], shape: [0; PAST + FRAME], lpc: [0; ORDER], error: [0; ORDER], tilted: 0, gain_q16: 65536 } }

    // The best path's last choices are final: its pulses, its sound and its noise.
    fn settle(&mut self, path: &Path, head: usize, from: usize, count: usize, gains: &[i32; DELAY], pulses: &mut [i32]) {
        for i in 0..count {
            let slot = (head + count - 1 - i) % DELAY;
            pulses[from + i] = rshift_round(path.q_q10[slot], 10);
            self.out[PAST + from + i] = sat16(rshift_round(smulww(path.x_q14[slot], gains[slot]), 8)) as i16;
            self.shape[PAST + from + i] = path.shape[slot];
        }
    }

    // Chooses the frame's pulses; `x`: its sound. The seed of the dither is one of them.
    fn run(&mut self, x: &[i16], ix: &mut Indices, ctrl: &Ctrl, shaping: &Shaping, pulses: &mut [i32]) {
        let voiced = ix.signal_type as i32 == TYPE_VOICED;
        let offset_q10 = QUANTIZATION_OFFSETS_Q10[voiced as usize][ix.quant_offset_type as usize];
        let interpolated = ix.nlsf_interp_q2 < 4;
        let start = Path { lpc: [0; ORDER + SUB], error: [0; ORDER + SUB], tilted: self.tilted, seed: 0, first_seed: 0, cost: 0, seeds: [0; DELAY], q_q10: [0; DELAY], x_q14: [0; DELAY], pred_q15: [0; DELAY], shape: [0; DELAY] };
        let mut paths = [start; PATHS];
        for (k, path) in paths.iter_mut().enumerate() {
            (path.seed, path.first_seed) = (k as i32, k as i32);
            path.lpc[..ORDER].copy_from_slice(&self.lpc);
            path.error[..ORDER].copy_from_slice(&self.error);
            path.shape[0] = self.shape[PAST - 1];
        }
        let delay = if voiced { ctrl.pitch_l.iter().fold(DELAY, |d, &lag| d.min(lag as usize - LTP_ORDER / 2 - 1)) } else { DELAY };
        let (mut head, mut gains) = (0usize, [0i32; DELAY]);
        let (mut white, mut ltp_q15) = ([0i16; PAST], [0i32; PAST + FRAME]);
        // The samples of this frame since the prediction from the past was made anew.
        let mut since = 0;
        let mut ltp_at = PAST;
        for k in 0..4 {
            let (a_q12, gain_q16) = (&ctrl.pred_coef_q12[k >> 1], ctrl.gains_q16[k]);
            let (gain_q10, lag) = (gain_q16 >> 6, ctrl.pitch_l[k] as usize);
            let mut inv_q31 = inverse32_varq(gain_q16, 47);
            let x_q14: [i32; SUB] = core::array::from_fn(|i| (x[k * SUB + i] as i64 * inv_q31 as i64 >> 17) as i32);
            let adjust = if gain_q16 != self.gain_q16 { div32_varq(self.gain_q16, gain_q16, 16) } else { 1 << 16 };
            self.gain_q16 = gain_q16;
            let anew = voiced && (k == 0 || k == 2 && interpolated);
            if anew {
                if k == 2 {
                    let best = best_of(&paths);
                    for (p, path) in paths.iter_mut().enumerate() { if p != best { path.cost += 1 << 27; } }
                    let path = paths[best];
                    self.settle(&path, head, k * SUB - delay, delay, &gains, pulses);
                    since = 0;
                }
                let from = PAST - lag - ORDER - LTP_ORDER / 2;
                lpc_analysis_filter(&mut white[from..], &self.out[from + k * SUB..], a_q12, PAST - from, ORDER);
                if k == 0 { inv_q31 = smulwb(inv_q31, ctrl.ltp_scale_q14) << 2; }
                ltp_at = PAST;
                for i in 1..=lag + LTP_ORDER / 2 { ltp_q15[ltp_at - i] = smulwb(inv_q31, white[PAST - i] as i32); }
            }
            if adjust != 1 << 16 {
                let scale = |v: &mut i32| *v = smulww(adjust, *v);
                self.shape[k * SUB..k * SUB + PAST].iter_mut().for_each(scale);
                if voiced && !anew { ltp_q15[ltp_at - lag - LTP_ORDER / 2..ltp_at - delay].iter_mut().for_each(scale); }
                for path in paths.iter_mut() {
                    scale(&mut path.tilted);
                    path.lpc[..ORDER].iter_mut().chain(&mut path.error[..ORDER]).chain(&mut path.pred_q15).chain(&mut path.shape).for_each(scale);
                }
            }
            let ar = &shaping.ar_q13[k];
            let (harmonic, tilt, low_ma, low_ar) = (shaping.harmonic_q14[k], shaping.tilt_q14[k], shaping.low_ma_q14[k], shaping.low_ar_q14[k]);
            let b_q14 = &ctrl.ltp_coef_q14[k * LTP_ORDER..][..LTP_ORDER];
            for i in 0..SUB {
                let at = k * SUB + i;
                let (mut ltp_q14, mut wanted) = (0, x_q14[i]);
                if voiced {
                    let from = ltp_at - lag + LTP_ORDER / 2;
                    let mut pred = 2i32;
                    for (j, &b) in b_q14.iter().enumerate() { pred = smlawb(pred, ltp_q15[from - j], b as i32); }
                    ltp_q14 = shl(pred, 1);
                    let s = &self.shape[PAST + at - lag - 1..];
                    let noise = smlawb(smulwb(s[0].wrapping_add(s[2]), harmonic >> 2), s[1], harmonic >> 1);
                    wanted = wanted.wrapping_add(shl(noise, 2)).wrapping_sub(ltp_q14);
                }
                // The two best choices of each path: (its cost, level, excitation, sound, tilted error, shaped error).
                let mut two = [[(0i64, 0i32, 0i32, 0i32, 0i32, 0i32); 2]; PATHS];
                for (path, choices) in paths.iter_mut().zip(&mut two) {
                    path.seed = silk_rand(path.seed);
                    let (mut pred, mut noise) = (ORDER as i32 / 2, ORDER as i32 / 2);
                    let (past, wrong) = (&path.lpc[i..i + ORDER], &path.error[i..i + ORDER]);
                    for j in 0..ORDER {
                        pred = smlawb(pred, past[ORDER - 1 - j], a_q12[j] as i32);
                        noise = smlawb(noise, wrong[ORDER - 1 - j], ar[j]);
                    }
                    let lpc_q14 = shl(pred, 4);
                    let ar_q14 = shl(smlawb(shl(noise, 1), path.tilted, tilt), 2);
                    let low_q14 = shl(smlawb(smulwb(path.shape[head], low_ma), path.tilted, low_ar), 2);
                    let mut r_q10 = rshift_round(wanted.wrapping_sub(lpc_q14).wrapping_add(ar_q14).wrapping_add(low_q14), 4);
                    if path.seed < 0 { r_q10 = r_q10.wrapping_neg(); }
                    let r_q10 = r_q10.clamp(-(31 << 10), 30 << 10);
                    let whole = (r_q10 - offset_q10) >> 10;
                    let level = |q: i32| offset_q10 + match q { 0 => 0, q if q > 0 => (q << 10) - QUANT_LEVEL_ADJUST_Q10, q => (q << 10) + QUANT_LEVEL_ADJUST_Q10 };
                    for (choice, q) in choices.iter_mut().zip([whole, whole + 1]) {
                        let q_q10 = level(q);
                        let miss = r_q10 - q_q10;
                        let excitation = if path.seed < 0 { -(q_q10 << 4) } else { q_q10 << 4 };
                        let excited = excitation.wrapping_add(ltp_q14);
                        let sound = excited.wrapping_add(lpc_q14);
                        let tilted = sound.wrapping_sub(x_q14[i]).wrapping_sub(ar_q14);
                        *choice = (path.cost + (miss as i64 * miss as i64 + q_q10.abs() as i64 * shaping.lambda_q10 as i64 >> 10), q_q10, excited, sound, tilted, tilted.wrapping_sub(low_q14));
                    }
                    if choices[1].0 < choices[0].0 { choices.swap(0, 1); }
                }
                head = (head + DELAY - 1) % DELAY;
                let old = (head + delay) % DELAY;
                let best = (1..PATHS).fold(0, |best, p| if two[p][0].0 < two[best][0].0 { p } else { best });
                // Paths that differ from the best one in what is final now are over.
                let seed = paths[best].seeds[old];
                for (path, choices) in paths.iter().zip(&mut two) { if path.seeds[old] != seed { choices.iter_mut().for_each(|c| c.0 += 1 << 27); } }
                let worst = (1..PATHS).fold(0, |worst, p| if two[p][0].0 > two[worst][0].0 { p } else { worst });
                let second = (1..PATHS).fold(0, |best, p| if two[p][1].0 < two[best][1].0 { p } else { best });
                let final_ = paths[best];
                if two[second][1].0 < two[worst][0].0 {
                    if worst != second { paths[worst] = paths[second]; }
                    two[worst][0] = two[second][1];
                }
                if since >= delay {
                    pulses[at - delay] = rshift_round(final_.q_q10[old], 10);
                    self.out[PAST + at - delay] = sat16(rshift_round(smulww(final_.x_q14[old], gains[old]), 8)) as i16;
                    self.shape[PAST + at - delay] = final_.shape[old];
                    ltp_q15[ltp_at - delay] = final_.pred_q15[old];
                }
                since += 1;
                ltp_at += 1;
                for (path, choices) in paths.iter_mut().zip(&two) {
                    let (cost, q_q10, excited, sound, tilted, shape) = choices[0];
                    path.lpc[ORDER + i] = sound;
                    path.error[ORDER + i] = sound.wrapping_sub(x_q14[i]);
                    path.tilted = tilted;
                    path.seed = path.seed.wrapping_add(rshift_round(q_q10, 10));
                    path.cost = cost;
                    (path.x_q14[head], path.q_q10[head], path.pred_q15[head], path.shape[head], path.seeds[head]) = (sound, q_q10, shl(excited, 1), shape, path.seed);
                }
                gains[head] = gain_q10;
            }
            for path in paths.iter_mut() {
                path.lpc.copy_within(SUB.., 0);
                path.error.copy_within(SUB.., 0);
            }
        }
        let path = paths[best_of(&paths)];
        self.settle(&path, head, FRAME - delay, delay, &gains, pulses);
        ix.seed = path.first_seed as i8;
        self.lpc.copy_from_slice(&path.lpc[..ORDER]);
        self.error.copy_from_slice(&path.error[..ORDER]);
        self.tilted = path.tilted;
        self.out.copy_within(FRAME.., 0);
        self.shape.copy_within(FRAME.., 0);
    }
}

fn best_of(paths: &[Path; PATHS]) -> usize { (1..PATHS).fold(0, |best, p| if paths[p].cost < paths[best].cost { p } else { best }) }

// ---- A channel ----

/// One channel's encoder: what it has heard, what the decoder has, and what the next frame's indices are told from.
#[derive(Clone)]
pub struct Voice {
    x: [i16; PAST + FRAME + AHEAD],
    follow: Loop,
    gain_index: i32, nlsf: [i16; ORDER], fresh: bool, was: i32, lag_index: i32,
    // The noise under the speech, in 1/128 of an octave of energy; the shaping carried from subframe to subframe.
    floor: i32, harmonic: f64, tilt: f64,
    // Frames were left out since the last.
    resting: bool,
    short: [i32; 32], long: [i32; 96],
}

impl Default for Voice { fn default() -> Self { Self::new() } }

impl Voice {
    pub fn new() -> Self {
        // A quarter of a sine wave, as a window's edge.
        let sine = |at: usize, n: usize| { let x = (at as f64 + 0.5) / n as f64; (32768.0 * x * (1.5707963 - x * x * (0.6459641 - x * x * (0.0796926 - x * x * 0.0046818)))) as i32 };
        Voice {
            x: [0; PAST + FRAME + AHEAD], follow: Loop::new(), gain_index: 10, nlsf: [0; ORDER], fresh: true, was: TYPE_NO_VOICE_ACTIVITY, lag_index: 0,
            floor: i32::MAX, harmonic: 0.0, tilt: 0.0, resting: false, short: core::array::from_fn(|i| sine(i, 32)), long: core::array::from_fn(|i| sine(i, 96)),
        }
    }

    /// A frame is left out.
    pub fn rest(&mut self) { self.resting = true; }
    pub fn rested(&self) -> bool { self.resting }

    // As the decoder's channel begins again after frames without it (dec_API.c): what it predicts from is gone.
    fn restart(&mut self) {
        let gain_q16 = self.follow.gain_q16;
        self.follow = Loop { gain_q16, ..Loop::new() };
        (self.gain_index, self.fresh, self.was, self.resting) = (10, true, TYPE_NO_VOICE_ACTIVITY, false);
    }

    /// The sound of the next frame and `AHEAD` samples after it.
    pub fn hear(&mut self, sound: &[i16]) {
        self.x.copy_within(FRAME..FRAME + PAST, 0);
        self.x[PAST..].copy_from_slice(sound);
    }

    /// How surely there is a voice in `sound`, 0 to 1: by how far it is above the quietest heard lately.
    pub fn activity(&mut self, sound: &[i16]) -> f64 {
        let energy = sound.iter().map(|&s| s as i64 * s as i64).sum::<i64>() / sound.len() as i64;
        let level = lin2log(energy.clamp(1, i32::MAX as i64) as i32);
        self.floor = if self.floor == i32::MAX { level.min(lin2log(900)) } else if level < self.floor { self.floor - (self.floor - level + 1) / 2 } else { self.floor + 1 };
        if energy < 4 { return 0.0; }
        // 3 dB is 128; nothing up to 4 dB above the floor, all from 16 dB.
        ((level - self.floor - 170) as f64 / 512.0).clamp(0.0, 1.0)
    }

    // The period: a lag and its contour over the four subframes, and how alike the sound is one period on, 0 to 1.
    fn period(&self, white: &[i32]) -> (usize, usize, f64) {
        // At 8 kHz every lag is tried; at 16 kHz those around the best few.
        let half: [i32; (PAST + FRAME) / 2] = core::array::from_fn(|i| (white[2 * i] + white[2 * i + 1]) / 2);
        let energy = |x: &[i32]| x.iter().map(|&v| v as i64 * v as i64).sum::<i64>();
        let now = &half[PAST / 2..];
        let whole = energy(now) as f64 + 1.0;
        let mut under = energy(&half[PAST / 2 - LAGS.0 / 2 + 1..][..FRAME / 2]);
        let mut found = [(0.0f64, 0usize); 4];
        let (mut before, mut last) = (0.0, 0.0);
        for lag in LAGS.0 / 2..=LAGS.1 / 2 + 1 {
            let from = PAST / 2 - lag;
            under += half[from] as i64 * half[from] as i64 - half[from + FRAME / 2] as i64 * half[from + FRAME / 2] as i64;
            let cross: i64 = now.iter().zip(&half[from..]).map(|(&a, &b)| a as i64 * b as i64).sum();
            // A longer lag is worth less: twice a period is a period too.
            let score = if cross <= 0 { 0.0 } else { cross as f64 / sqrt(whole * (under as f64 + 1.0)) - 0.04 * log2(lag as f64 / 16.0) };
            if last > before && last >= score && last > found[3].0 {
                found[3] = (last, lag - 1);
                found.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            }
            (before, last) = (last, score);
        }
        let contours = |k: usize, c: usize| t::SILK_CB_LAGS_STAGE3[k * 34 + c] as i32;
        let whole: f64 = energy(&white[PAST..PAST + FRAME]) as f64 + 1.0;
        let mut best = (LAGS.0, 0, 0.0, -1.0);
        for &(score, lag) in found.iter().take_while(|&&(score, _)| score > 0.0 && score > found[0].0 * 0.7) {
            const REACH: i32 = 16;
            // The products and the energies of each subframe with each lag near.
            let mut near = [[(0.0f64, 0.0f64); 2 * REACH as usize + 1]; 4];
            for (k, row) in near.iter_mut().enumerate() {
                let now = &white[PAST + k * SUB..][..SUB];
                for (at, to) in row.iter_mut().enumerate() {
                    let lag = (2 * lag as i32 + at as i32 - REACH).clamp(LAGS.0 as i32, 288) as usize;
                    let past = &white[PAST + k * SUB - lag..][..SUB];
                    *to = (now.iter().zip(past).map(|(&a, &b)| a as i64 * b as i64).sum::<i64>() as f64, energy(past) as f64);
                }
            }
            for shift in -3..=3 {
                let lag = 2 * lag as i32 + shift;
                if lag < LAGS.0 as i32 || lag > LAGS.1 as i32 { continue; }
                for c in 0..34 {
                    let (cross, under) = (0..4).fold((0.0, 1.0), |sum, k| {
                        let (cross, under) = near[k][(shift + contours(k, c) + REACH) as usize];
                        (sum.0 + cross, sum.1 + under)
                    });
                    if cross <= 0.0 { continue; }
                    let alike = cross / sqrt(whole * under);
                    // The rarer contours cost more; the lags of one voice stay near one another.
                    let worth = alike - 0.0015 * c as f64 - 0.02 * log2(lag as f64 / 32.0);
                    if worth > best.3 { best = (lag as usize, c, alike, worth); }
                }
            }
            let _ = score;
        }
        (best.0, best.1, best.2.min(1.0))
    }

    /// Chooses everything a frame is coded by, and follows the decoder through it. `snr`: how far, in dB, the noise is
    /// to be below the sound; `active`: whether there is a voice, and how surely; `cond`: what the frame before is good for.
    pub fn choose(&mut self, snr: f64, active: bool, activity: f64, cond: i32) -> Coded {
        if self.resting { self.restart(); }
        let x = &self.x;
        let mut ix = Indices { nlsf_interp_q2: 4, signal_type: active as i8, ..Default::default() };
        let mut ctrl = Ctrl { ltp_scale_q14: t::SILK_LTP_SCALES_TABLE_Q14[0] as i32, ..Default::default() };

        // The sound without its spectrum, to find the period in.
        let mut r = correlate(&x[PAST + FRAME + 32 - 384..PAST + FRAME + 32], &self.short);
        r[0] += r[0] * 1e-3 + 1.0;
        let (mut a, left) = levinson(&r);
        let gain = r[0] / left.max(1.0);
        expand(&mut a, 0.99);
        let a_q12: [i64; ORDER] = core::array::from_fn(|i| (a[i] * 4096.0) as i64);
        let mut white = [0i32; PAST + FRAME];
        for (n, to) in white.iter_mut().enumerate().skip(ORDER) {
            let pred: i64 = a_q12.iter().enumerate().map(|(j, &a)| a * x[n - 1 - j] as i64).sum();
            *to = (x[n] as i64 - (pred >> 12)).clamp(-32768, 32767) as i32;
        }
        let mut alike = 0.0;
        if active && !self.fresh {
            let (lag, contour, found) = self.period(&white);
            if found > 0.46 - 0.1 * activity - 0.12 * (self.was == TYPE_VOICED) as i32 as f64 {
                (ix.signal_type, ix.lag_index, ix.contour, alike) = (TYPE_VOICED as i8, (lag - LAGS.0) as i16, contour as i8, found);
                for (k, to) in ctrl.pitch_l.iter_mut().enumerate() { *to = (lag as i32 + t::SILK_CB_LAGS_STAGE3[k * 34 + contour] as i32).clamp(32, 288); }
            }
        }
        let voiced = ix.signal_type as i32 == TYPE_VOICED;

        // How the noise is shaped, and how large it may be: by the sound's own spectrum in each subframe.
        let quality = sigmoid(0.25 * (snr - 20.0));
        let mut target = snr - QUIET * quality * (1.0 - activity) * (1.0 - activity);
        if voiced {
            target += 2.0 * alike;
        } else {
            // Sound in bursts wants fewer, larger pulses.
            let mut bursts = 0.0;
            let mut before = 0.0;
            for (k, part) in white[PAST..].chunks_exact(32).enumerate() {
                let level = log2(32.0 + part.iter().map(|&v| v as i64 * v as i64).sum::<i64>() as f64);
                if k > 0 { bursts += (level - before).abs(); }
                before = level;
            }
            let sparse = sigmoid(0.4 * (bursts - 5.0));
            ix.quant_offset_type = (sparse <= 0.75) as i8;
            target += 2.0 * (sparse - 0.5);
        }
        let strength = 1e-3 * gain;
        let widen = 0.95 / (1.0 + strength * strength) + 0.01 * (1.0 - 0.75 * quality);
        let mut shaping = Shaping { ar_q13: [[0; ORDER]; 4], harmonic_q14: [0; 4], tilt_q14: [0; 4], low_ma_q14: [0; 4], low_ar_q14: [0; 4], lambda_q10: 0 };
        let mut gains = [0.0f64; 4];
        for k in 0..4 {
            let mut r = correlate(&x[PAST + k * SUB - AHEAD..][..SUB + 2 * AHEAD], &self.long);
            r[0] += r[0] * 5e-5 + 1.0;
            let (mut a, left) = levinson(&r);
            gains[k] = sqrt(left) * exp2(-0.16 * target) + 1.248;
            // The coefficients go into the loop with 13 bits after the point, 16 in all.
            let mut by = widen;
            loop {
                let mut wide = a;
                expand(&mut wide, by);
                if wide.iter().all(|v| v.abs() < 3.99) { a = wide; break; }
                by *= 0.98;
            }
            shaping.ar_q13[k] = core::array::from_fn(|i| (a[i] * 8192.0) as i32);
            let (low, more) = if voiced { (0.2 / 16.0 + 3.0 / ctrl.pitch_l[k] as f64, 4.0 * activity) } else { (1.3 / 16.0, 2.4 * activity) };
            shaping.low_ma_q14[k] = ((low - 1.0) * 16384.0) as i32;
            shaping.low_ar_q14[k] = ((1.0 - low - low * more) * 16384.0) as i32;
            let (harmonic, tilt) = if voiced { ((0.3 + 0.2 * quality) * sqrt(alike), -0.25 - 0.2625 * activity) } else { (0.0, -0.25) };
            self.harmonic += 0.4 * (harmonic - self.harmonic);
            self.tilt += 0.4 * (tilt - self.tilt);
            (shaping.harmonic_q14[k], shaping.tilt_q14[k]) = ((self.harmonic * 16384.0) as i32, (self.tilt * 16384.0) as i32);
        }

        // The prediction from one period before, and the sound without it.
        let mut without = [[0i32; ORDER + SUB]; 4];
        let mut ltp_gain = 0.0;
        if voiced { ltp_gain = code_ltp(&white, &gains, &mut ix, &mut ctrl); }
        // The more a packet leans on the sound before it, the less its first frame may: a decoder that begins here, or
        // after a packet that was lost, soon has the same sound.
        if voiced && cond == CODE_INDEPENDENTLY {
            ix.ltp_scale_index = (0.3 * ltp_gain).clamp(0.0, 2.0) as i8;
            ctrl.ltp_scale_q14 = t::SILK_LTP_SCALES_TABLE_Q14[ix.ltp_scale_index as usize] as i32;
        }
        for (k, to) in without.iter_mut().enumerate() {
            let b = &ctrl.ltp_coef_q14[k * LTP_ORDER..][..LTP_ORDER];
            for (i, to) in to.iter_mut().enumerate() {
                let n = PAST + k * SUB + i - ORDER;
                let pred: i32 = if voiced {
                    let from = n + LTP_ORDER / 2 - ctrl.pitch_l[k] as usize;
                    (0..LTP_ORDER).map(|j| b[j] as i32 * x[from.saturating_sub(j)] as i32 >> 2).sum()
                } else { 0 };
                *to = x[n] as i32 - (pred >> 12);
            }
        }

        // The prediction from the samples before, its first half between the last frame's and this one's where that is better.
        let parts: [Products; 4] = core::array::from_fn(|k| products(&without[k], ORDER));
        let sum = |from: usize| {
            let mut out = [[0.0; ORDER + 1]; ORDER + 1];
            for (part, gain) in parts.iter().zip(&gains).skip(from) {
                let w = 1.0 / (gain * gain);
                for (to, row) in out.iter_mut().flatten().zip(part.iter().flatten()) { *to += w * row; }
            }
            out
        };
        let least = if cond == CODE_INDEPENDENTLY { LEFT_FIRST } else { LEFT };
        let most = if self.fresh { 1e-2 } else { exp2(ltp_gain / 3.0) * least / (0.25 + 0.75 * quality) };
        let whole = sum(0);
        let a = burg(&whole, most);
        let mut nlsf = to_nlsf(&a);
        if !self.fresh {
            let second = sum(2);
            let late = burg(&second, most);
            let mut first = whole;
            for (to, v) in first.iter_mut().flatten().zip(second.iter().flatten()) { *to -= v; }
            let (late_nlsf, mut least) = (to_nlsf(&late), left_by(&whole, &a) - left_by(&second, &late));
            for part in (0..4).rev() {
                let between = blend(&self.nlsf, &late_nlsf, part);
                let mut a_q12 = [0i16; ORDER];
                nlsf2a(&mut a_q12, &between, ORDER);
                let left = left_by(&first, &core::array::from_fn(|i| a_q12[i] as f64 / 4096.0));
                if left < least { (least, ix.nlsf_interp_q2, nlsf) = (left, part as i8, late_nlsf); }
            }
        }
        let mut w = weights(&nlsf);
        if ix.nlsf_interp_q2 < 4 {
            let early = weights(&blend(&self.nlsf, &nlsf, ix.nlsf_interp_q2 as i32));
            let part = ix.nlsf_interp_q2 as i32;
            for (w, early) in w.iter_mut().zip(early) { *w = (*w / 2 + early * part * part / 32).max(1); }
        }
        let mu_q20 = ((0.003 - 0.001 * activity) * 1048576.0) as i64;
        ix.nlsf = code_nlsf(&mut nlsf, &w, mu_q20, voiced);
        nlsf2a(&mut ctrl.pred_coef_q12[1], &nlsf, ORDER);
        ctrl.pred_coef_q12[0] = ctrl.pred_coef_q12[1];
        if ix.nlsf_interp_q2 < 4 { nlsf2a(&mut ctrl.pred_coef_q12[0], &blend(&self.nlsf, &nlsf, ix.nlsf_interp_q2 as i32), ORDER); }
        self.nlsf = nlsf;

        // The steps: larger where the prediction leaves more than the pulses can say.
        let share = exp2(0.33 * (21.0 - snr)) / SUB as f64;
        let ease = if voiced { 1.0 - 0.5 * sigmoid(0.25 * (ltp_gain - 12.0)) } else { 1.0 };
        for k in 0..4 {
            let left = left_by(&parts[k], &core::array::from_fn(|i| ctrl.pred_coef_q12[k >> 1][i] as f64 / 4096.0));
            let gain = gains[k] * ease;
            ctrl.gains_q16[k] = (sqrt(gain * gain + left * share).min(32767.0) * 65536.0) as i32;
        }
        self.code_gains(&mut ix, &mut ctrl, cond);
        if voiced { ix.quant_offset_type = (ltp_gain <= 1.0) as i8; }
        let offset = QUANTIZATION_OFFSETS_Q10[voiced as usize][ix.quant_offset_type as usize] as f64 / 1024.0;
        let lambda = 1.2 - 0.05 * PATHS as f64 - 0.2 * activity - 0.1 - 0.2 * quality + 0.8 * offset;
        shaping.lambda_q10 = (lambda * 1024.0) as i32;

        let mut pulses = [0i32; FRAME];
        self.follow.run(&self.x[PAST..PAST + FRAME], &mut ix, &ctrl, &shaping, &mut pulses);
        let delta = (cond == CODE_CONDITIONALLY && self.was == TYPE_VOICED).then_some(self.lag_index);
        self.was = ix.signal_type as i32;
        if voiced { self.lag_index = ix.lag_index as i32; }
        self.fresh = false;
        Coded { ix, pulses, cond, delta }
    }

    // The gains' indices, and the gains the decoder makes of them (gain_quant.c).
    fn code_gains(&mut self, ix: &mut Indices, ctrl: &mut Ctrl, cond: i32) {
        const SCALE_Q16: i32 = 65536 * (N_LEVELS_QGAIN - 1) / ((88 - 2) * 128 / 6);
        for k in 0..4 {
            let last = self.gain_index;
            let mut index = smulwb(SCALE_Q16, lin2log(ctrl.gains_q16[k]) - GAIN_OFFSET);
            // Towards the last one, so that it does not go to and fro.
            if index < last { index += 1; }
            index = index.clamp(0, N_LEVELS_QGAIN - 1);
            if k == 0 && cond != CODE_CONDITIONALLY {
                index = index.clamp((last + MIN_DELTA_GAIN_QUANT).max(0), N_LEVELS_QGAIN - 1);
                (self.gain_index, ix.gains[0]) = (index, index as i8);
            } else {
                let double = 2 * MAX_DELTA_GAIN_QUANT - N_LEVELS_QGAIN + last;
                let mut delta = index - last;
                if delta > double { delta = double + ((delta - double + 1) >> 1); }
                delta = delta.clamp(MIN_DELTA_GAIN_QUANT, MAX_DELTA_GAIN_QUANT);
                self.gain_index = (last + if delta > double { 2 * delta - double } else { delta }).clamp(0, N_LEVELS_QGAIN - 1);
                ix.gains[k] = (delta - MIN_DELTA_GAIN_QUANT) as i8;
            }
            ctrl.gains_q16[k] = log2lin((smulwb(INV_SCALE_Q16, self.gain_index) + GAIN_OFFSET).min(3967));
        }
    }

    /// The sound the decoder will have of the last frame, at 16 kHz.
    #[cfg(test)]
    pub fn decoded(&self) -> &[i16] { &self.follow.out[..PAST] }
}

fn blend(from: &[i16; ORDER], to: &[i16; ORDER], part: i32) -> [i16; ORDER] {
    core::array::from_fn(|i| (from[i] as i32 + (part * (to[i] as i32 - from[i] as i32) >> 2)) as i16)
}

// The five taps of each subframe's prediction from its period, from the book whose entries save the most bits for what
// they cost; what they gain, in dB.
fn code_ltp(white: &[i32], gains: &[f64; 4], ix: &mut Indices, ctrl: &mut Ctrl) -> f64 {
    let books: [(&[i8], &[u8]); 3] = [(&t::SILK_LTP_GAIN_VQ_0, &t::SILK_LTP_GAIN_ICDF_0), (&t::SILK_LTP_GAIN_VQ_1, &t::SILK_LTP_GAIN_ICDF_1), (&t::SILK_LTP_GAIN_VQ_2, &t::SILK_LTP_GAIN_ICDF_2)];
    // Of each subframe: its energy, its products with the past, the past's own.
    let mut sums = [(0i64, [0i64; LTP_ORDER], [[0i64; LTP_ORDER]; LTP_ORDER]); 4];
    for (k, (own, cross, past)) in sums.iter_mut().enumerate() {
        let at = PAST + k * SUB;
        let now = &white[at..at + SUB];
        let tap = |j: usize| { let from = at - ctrl.pitch_l[k] as usize + LTP_ORDER / 2 - j; &white[from..(from + SUB).min(white.len())] };
        let dot = |a: &[i32], b: &[i32]| a.iter().zip(b).map(|(&a, &b)| a as i64 * b as i64).sum::<i64>();
        *own = dot(now, now);
        for i in 0..LTP_ORDER {
            cross[i] = dot(now, tap(i));
            for j in i..LTP_ORDER { past[i][j] = dot(tap(i), tap(j)); past[j][i] = past[i][j]; }
        }
    }
    let left = |k: usize, b: &[i8]| {
        let (own, cross, past) = &sums[k];
        let mut sum = *own * 16384;
        for i in 0..LTP_ORDER {
            let row: i64 = (0..LTP_ORDER).map(|j| past[i][j] * b[j] as i64).sum();
            sum += b[i] as i64 * (row - 256 * cross[i]);
        }
        (sum as f64 / 16384.0).max(0.0)
    };
    let mut best = (f64::MAX, 0, [0i8; 4], 0.0);
    for (book, (vectors, icdf)) in books.iter().enumerate() {
        let (mut bits, mut picks, mut kept) = (cost_q5(&t::SILK_LTP_PER_INDEX_ICDF, book) as f64 / 32.0, [0i8; 4], 0.0);
        for k in 0..4 {
            // The steps' own noise bounds what is saved.
            let noise = gains[k] * gains[k] * SUB as f64 * 0.05 + 1.0;
            let mut pick = (f64::MAX, 0, 0.0);
            for (v, b) in vectors.chunks_exact(LTP_ORDER).enumerate() {
                let left = left(k, b) + noise;
                let cost = 0.5 * SUB as f64 * log2(left) + cost_q5(icdf, v) as f64 / 32.0;
                if cost < pick.0 { pick = (cost, v, left); }
            }
            bits += pick.0;
            picks[k] = pick.1 as i8;
            kept += log2((sums[k].0 as f64 + noise) / pick.2) / 4.0;
        }
        if bits < best.0 { best = (bits, book, picks, kept); }
    }
    (ix.per_index, ix.ltp) = (best.1 as i8, best.2);
    for k in 0..4 {
        let b = &books[best.1].0[best.2[k] as usize * LTP_ORDER..][..LTP_ORDER];
        for (to, &b) in ctrl.ltp_coef_q14[k * LTP_ORDER..].iter_mut().zip(b) { *to = (b as i16) << 7; }
    }
    3.0103 * best.3
}

// ---- What is written (encode_indices.c, encode_pulses.c, shell_coder.c, code_signs.c) ----

/// A frame chosen: its indices and its pulses.
pub struct Coded { ix: Indices, pulses: [i32; FRAME], cond: i32, delta: Option<i32> }

impl Coded {
    pub fn write(&self, enc: &mut Writer) {
        let ix = &self.ix;
        let kind = (2 * ix.signal_type + ix.quant_offset_type) as usize;
        if kind >= 2 { enc.icdf(kind - 2, &t::SILK_TYPE_OFFSET_VAD_ICDF); } else { enc.icdf(kind, &t::SILK_TYPE_OFFSET_NO_VAD_ICDF); }
        if self.cond == CODE_CONDITIONALLY {
            enc.icdf(ix.gains[0] as usize, &t::SILK_DELTA_GAIN_ICDF);
        } else {
            enc.icdf(ix.gains[0] as usize >> 3, &t::SILK_GAIN_ICDF[ix.signal_type as usize * 8..][..8]);
            enc.icdf(ix.gains[0] as usize & 7, &t::SILK_UNIFORM8_ICDF);
        }
        for &gain in &ix.gains[1..] { enc.icdf(gain as usize, &t::SILK_DELTA_GAIN_ICDF); }
        let voiced = ix.signal_type as i32 == TYPE_VOICED;
        let cb = &CB_WB;
        enc.icdf(ix.nlsf[0] as usize, &cb.cb1_icdf[voiced as usize * NLSF_VECTORS..][..NLSF_VECTORS]);
        let (mut ec_ix, mut pred_q8) = ([0i16; ORDER], [0u8; ORDER]);
        nlsf_unpack(&mut ec_ix, &mut pred_q8, cb, ix.nlsf[0] as usize);
        for (&index, &at) in ix.nlsf[1..].iter().zip(&ec_ix) {
            enc.icdf((index.clamp(-4, 4) + 4) as usize, &cb.ec_icdf[at as usize..][..9]);
            if index.abs() >= 4 { enc.icdf(index.unsigned_abs() as usize - 4, &t::SILK_NLSF_EXT_ICDF); }
        }
        enc.icdf(ix.nlsf_interp_q2 as usize, &t::SILK_NLSF_INTERPOLATION_FACTOR_ICDF);
        if voiced {
            let near = self.delta.map(|last| ix.lag_index as i32 - last).filter(|delta| (-8..=11).contains(delta));
            if self.delta.is_some() { enc.icdf(near.map_or(0, |delta| delta + 9) as usize, &t::SILK_PITCH_DELTA_ICDF); }
            if near.is_none() {
                enc.icdf(ix.lag_index as usize / 8, &t::SILK_PITCH_LAG_ICDF);
                enc.icdf(ix.lag_index as usize % 8, &t::SILK_UNIFORM8_ICDF);
            }
            enc.icdf(ix.contour as usize, &t::SILK_PITCH_CONTOUR_ICDF);
            enc.icdf(ix.per_index as usize, &t::SILK_LTP_PER_INDEX_ICDF);
            let book: &[u8] = match ix.per_index { 0 => &t::SILK_LTP_GAIN_ICDF_0, 1 => &t::SILK_LTP_GAIN_ICDF_1, _ => &t::SILK_LTP_GAIN_ICDF_2 };
            for &vector in &ix.ltp { enc.icdf(vector as usize, book); }
            if self.cond == CODE_INDEPENDENTLY { enc.icdf(ix.ltp_scale_index as usize, &t::SILK_LTPSCALE_ICDF); }
        }
        enc.icdf(ix.seed as usize, &t::SILK_UNIFORM4_ICDF);
        self.write_pulses(enc, voiced);
    }

    fn write_pulses(&self, enc: &mut Writer, voiced: bool) {
        const BLOCKS: usize = FRAME / 16;
        let row = |r: usize| &t::SILK_PULSES_PER_BLOCK_ICDF[r * 18..][..18];
        let mut sizes = [0i32; FRAME];
        for (to, &q) in sizes.iter_mut().zip(&self.pulses) { *to = q.abs(); }
        // A block of more pulses than can be said has its lowest bits said apart.
        let mut sums = [(0usize, 0u32); BLOCKS];
        for ((sum, shifts), block) in sums.iter_mut().zip(sizes.chunks_exact_mut(16)) {
            while !fits(block) { block.iter_mut().for_each(|v| *v >>= 1); *shifts += 1; }
            *sum = block.iter().sum::<i32>() as usize;
        }
        let level = (0..9).min_by_key(|&r| {
            cost_q5(&t::SILK_RATE_LEVELS_ICDF[voiced as usize * 9..][..9], r) + sums.iter().map(|&(sum, shifts)| cost_q5(row(r), if shifts > 0 { 17 } else { sum })).sum::<i32>()
        }).unwrap_or(0);
        enc.icdf(level, &t::SILK_RATE_LEVELS_ICDF[voiced as usize * 9..][..9]);
        for &(sum, shifts) in &sums {
            if shifts == 0 { enc.icdf(sum, row(level)); continue; }
            enc.icdf(17, row(level));
            for _ in 1..shifts { enc.icdf(17, row(9)); }
            enc.icdf(sum, row(9));
        }
        for (block, &(sum, _)) in sizes.chunks_exact(16).zip(&sums) { if sum > 0 { split(enc, block); } }
        for (block, &(_, shifts)) in self.pulses.chunks_exact(16).zip(&sums) {
            if shifts == 0 { continue; }
            for &q in block { for bit in (0..shifts).rev() { enc.icdf(q.unsigned_abs() as usize >> bit & 1, &t::SILK_LSB_ICDF); } }
        }
        let signs = 7 * (self.ix.quant_offset_type as usize + 2 * self.ix.signal_type as usize);
        for (block, &(sum, shifts)) in self.pulses.chunks_exact(16).zip(&sums) {
            if sum == 0 && shifts == 0 { continue; }
            // The decoder takes the sum's low five bits, so not the shifts.
            let icdf = [t::SILK_SIGN_ICDF[signs + sum.min(6)], 0];
            for &q in block { if q != 0 { enc.icdf((q > 0) as usize, &icdf); } }
        }
    }
}

// Whether every part of a block has as many pulses as can be said of it.
fn fits(block: &[i32]) -> bool {
    [(2, 8), (4, 10), (8, 12), (16, 16)].iter().all(|&(size, most)| block.chunks_exact(size).all(|part| part.iter().sum::<i32>() <= most))
}

// How a block's pulses are shared by its halves, down to single samples.
fn split(enc: &mut Writer, block: &[i32]) {
    let table: &[u8] = match block.len() { 16 => &t::SILK_SHELL_CODE_TABLE3, 8 => &t::SILK_SHELL_CODE_TABLE2, 4 => &t::SILK_SHELL_CODE_TABLE1, _ => &t::SILK_SHELL_CODE_TABLE0 };
    let sum: i32 = block.iter().sum();
    if sum == 0 { return; }
    let (left, right) = block.split_at(block.len() / 2);
    enc.icdf(left.iter().sum::<i32>() as usize, &table[t::SILK_SHELL_CODE_TABLE_OFFSETS[sum as usize] as usize..][..sum as usize + 1]);
    if left.len() > 1 { split(enc, left); split(enc, right); }
}

// ---- Two channels as their middle and their difference (stereo_LR_to_MS.c, stereo_quant_pred.c) ----

/// How much of the middle the difference is told from: of its low part and of its high one, as indices and as the decoder
/// has them.
#[derive(Clone, Copy, Default)]
pub struct Lean { index: [[usize; 2]; 2], pub q13: [i32; 2] }

impl Lean {
    /// The nearest the decoder can be told of `low` and `high`.
    pub fn near(low: f64, high: f64) -> Self {
        let mut lean = Lean::default();
        for (n, wanted) in [low, high].into_iter().enumerate() {
            let mut least = i32::MAX;
            for i in 0..15 {
                let base = t::SILK_STEREO_PRED_QUANT_Q13[i] as i32;
                let step = smulwb(t::SILK_STEREO_PRED_QUANT_Q13[i + 1] as i32 - base, 6554);
                for j in 0..5 {
                    let level = smlabb(base, step, 2 * j as i32 + 1);
                    let miss = (level - (wanted.clamp(-2.0, 2.0) * 8192.0) as i32).abs();
                    if miss < least { (least, lean.index[n], lean.q13[n]) = (miss, [i, j], level); }
                }
            }
        }
        lean.q13[0] -= lean.q13[1];
        lean
    }

    pub fn write(&self, enc: &mut Writer) {
        enc.icdf(5 * (self.index[0][0] / 3) + self.index[1][0] / 3, &t::SILK_STEREO_PRED_JOINT_ICDF);
        for index in &self.index {
            enc.icdf(index[0] % 3, &t::SILK_UNIFORM3_ICDF);
            enc.icdf(index[1], &t::SILK_UNIFORM5_ICDF);
        }
    }
}

/// Whether the difference is left out of a frame.
pub fn write_middle_only(enc: &mut Writer, only: bool) { enc.icdf(only as usize, &t::SILK_STEREO_ONLY_CODE_MID_ICDF); }

pub const INDEPENDENTLY: i32 = CODE_INDEPENDENTLY;
pub const AFTER_NONE: i32 = CODE_INDEPENDENTLY_NO_LTP_SCALING;
pub const CONDITIONALLY: i32 = CODE_CONDITIONALLY;
