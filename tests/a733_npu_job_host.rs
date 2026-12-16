//! The A733 NPU's first job (178-DRV-0155): Mesa's own encoder and descriptor as golden bytes, the command words, and
//! the arithmetic Mesa's encoding implies, checked against the integer simulation and float64 (178-MOB-0024).
#![allow(dead_code)]
#[path = "../a733_npu/src/fe.rs"] mod fe;
#[path = "../a733_npu/src/job.rs"] mod job;
use job::{Conv, Quant, A733};

// Made by tools/npu_mesa_golden/golden.sh from Mesa 5ebfd870's etnaviv_ml_nn_v8.c and create_nn_config, for these inputs.
const GOLDEN_COEFFICIENTS: &str = "100000000000000000000000000000000000000067152034000000004a000000440000004900000000000000000000000000000000000000000000000000000033758b6dafedd9909000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b37b63abb66043420200000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000730b63d361476c484800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f3f8ffffd7aeffff28320200";
const GOLDEN_DESCRIPTOR: &str = "c60010a000080001000000ac080800010340800880000001003000400040004005102000000000000000000000080000000a00000000000000080000c402003b200020002000009400000000ffffff0300000000ffffff03351d10020000000000000000000000000000000000000000ffffff030000807f000080ff000000000000000000000000";
const WEIGHTS: [u8; 9] = [190, 39, 84, 53, 255, 70, 0, 17, 134];
const BIAS: [i32; 3] = [5741, -10046, 143520];
// The pool of the golden files: each part on its own 4 KiB.
const L: job::Layout = job::Layout { descriptor: 0x1000, coefficients: 0x2000, input: 0x3000, output: 0x4000 };
const POOL: usize = 0x5000;
// The same core as Mesa reads the y strides (rows per plane): the golden bytes are Mesa's own.
const MESA_A733: job::Core = job::Core { y_strides_in_bytes: false, ..A733 };
fn golden_conv() -> Conv<'static> {
    Conv { width: 32, height: 32, in_ch: 3, out_ch: 3, weights: &WEIGHTS, bias: &BIAS,
        input: Quant { scale: f32::from_bits(0x3bd18ead), zero: 177 }, weight: Quant { scale: f32::from_bits(0x3bb281c0), zero: 53 },
        output: Quant { scale: f32::from_bits(0x3cc08893), zero: 29 } }
}
fn hex(s: &str) -> Vec<u8> { (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect() }

#[test]
fn the_affine_jobs_quantization_is_the_golden_one() {
    let (a, g) = (job::affine(), golden_conv());
    let c = a.conv();
    println!("{:?} {:?} {:?} {:?} {:?}", c.input, c.weight, c.output, c.weights, c.bias);
    assert_eq!((c.input, c.weight, c.output, c.weights, c.bias), (g.input, g.weight, g.output, g.weights, g.bias));
}

#[test]
fn tiling_is_mesas_for_this_core() {
    assert_eq!(job::tiling(&A733, &golden_conv()), (32, 4, 1));
}

#[test]
fn coefficients_are_mesas_bytes() {
    let c = golden_conv();
    let mut out = vec![0u8; job::coefficient_room(&A733, &c)];
    assert_eq!(out.len(), 512);
    let cache = job::coefficients(&A733, &c, &mut out).unwrap();
    assert_eq!(cache, 268);
    assert_eq!(out[..cache], hex(GOLDEN_COEFFICIENTS)[..]);
}

#[test]
fn the_descriptor_is_mesas_bytes() {
    let c = golden_conv();
    let at = job::Addresses { descriptor: 0x4000_1000, coefficients: 0x4000_2000, input: 0x4000_3000, output: 0x4000_4000 };
    let words = job::descriptor(&MESA_A733, &c, &at, 268).unwrap();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(bytes, hex(GOLDEN_DESCRIPTOR));
    assert_eq!(job::descriptor_scale(&words), c.conv_scale() as f64);
}

// The A733's descriptor is Mesa's but for the y strides: a whole 32x32 uint8 plane (1024 bytes) where Mesa has 32 rows,
// as the fifth board run (2026-12-16) needed for the outputs to meet their bounds (178-DRV-0154).
#[test]
fn the_a733s_descriptor_carries_whole_planes_in_its_y_strides() {
    let c = golden_conv();
    let at = job::Addresses { descriptor: 0x4000_1000, coefficients: 0x4000_2000, input: 0x4000_3000, output: 0x4000_4000 };
    let mesa = job::descriptor(&MESA_A733, &c, &at, 268).unwrap();
    let ours = job::descriptor(&A733, &c, &at, 268).unwrap();
    for i in 0..job::DESCRIPTOR_WORDS { if i != 8 && i != 16 { assert_eq!(ours[i], mesa[i], "word {i}"); } }
    assert_eq!((mesa[8] >> 16, mesa[16] >> 16), (32, 32));
    assert_eq!((ours[8] >> 16, ours[16] >> 16), (1024, 1024));
    assert_eq!((ours[8] & 0xffff, ours[16] & 0xffff), (mesa[8] & 0xffff, mesa[16] & 0xffff));
    let wide = Conv { width: 64, height: 64, ..c };
    let w = job::descriptor(&A733, &wide, &at, 268).unwrap();
    assert_eq!((w[8] >> 16, w[16] >> 16), (4096, 4096));
}

#[test]
fn the_command_stream_is_mesas_states_then_vipcores_tail() {
    let cmd = job::commands(0x4000_1000);
    assert_eq!(cmd, [0x0801_028a, 0x11, 0x0801_0e13, 2, 0x0801_0e4f, 0, 0x0801_0e50, 0, 0x0801_0e4c, 0x10, 0x0801_0428, 0x4000_1000,
        0x0801_0429, 0, 0x0801_0e03, 0xc23, 0x0801_0e03, 0xc23,
        0x0801_0e02, 0x3000_0701, 0x4800_0000, 0x3000_0701, 0x0801_0e03, 0xc23, 0x0801_0e01, 0x44, 0x1000_0000, 0]);
    assert_eq!(cmd.len() % 2, 0);
}

#[test]
fn a_build_lays_the_job_out_in_its_pool_and_refuses_what_does_not_fit() {
    let c = golden_conv();
    let mut pool = vec![0u8; POOL];
    let bytes = job::build(&MESA_A733, &c, 0x4000_0000, &L, POOL, &mut pool).unwrap();
    assert_eq!(bytes as usize, job::COMMAND_WORDS * 4);
    assert_eq!(pool[L.coefficients..L.coefficients + 268], hex(GOLDEN_COEFFICIENTS)[..]);
    assert_eq!(pool[L.descriptor..L.descriptor + 136], hex(GOLDEN_DESCRIPTOR)[..]);
    assert_eq!(job::build(&A733, &c, 0x4000_0800, &L, POOL, &mut pool), Err(job::Refused::Address));
    assert_eq!(job::build(&A733, &c, 0xffff_c000, &L, POOL, &mut pool), Err(job::Refused::Address));
    assert_eq!(job::build(&A733, &c, 0x4000_0000, &L, POOL, &mut pool[..0x2000]), Err(job::Refused::Address));
    let crossed = job::Layout { descriptor: 0x40, ..L };
    assert_eq!(job::build(&A733, &c, 0x4000_0000, &crossed, POOL, &mut pool), Err(job::Refused::Address));
    let big = Conv { width: 64, height: 64, ..c };
    assert_eq!(job::build(&A733, &big, 0x4000_0000, &L, POOL, &mut pool), Err(job::Refused::Room));
    assert_eq!(job::build(&A733, &c, 0x4000_0000, &L, 0x4800, &mut pool), Err(job::Refused::Room));
    let short = Conv { weights: &WEIGHTS[..8], ..c };
    assert_eq!(short.check(), Err(job::Refused::Weights));
    let wide = Conv { in_ch: 65, ..c };
    assert_eq!(wide.check(), Err(job::Refused::Shape));
}

// The arithmetic Mesa's encoding implies: the bias word carries the zero-point correction for inputs taken as x - 128,
// weights as w - coefficient zero point, the sum scaled by the descriptor's scale, rounded, the output zero point added.
fn model(c: &Conv, d: &[u32; job::DESCRIPTOR_WORDS], coef: &[u8], cache: usize, input: &[u8]) -> Vec<u8> {
    let plane = (c.width * c.height) as usize;
    let scale = job::descriptor_scale(d);
    let (wz, oz) = ((d[22] & 0xff) as i64, ((d[22] >> 8) & 0xff) as i64);
    let bias_at = cache - 4 * c.out_ch as usize;
    let mut out = vec![0u8; plane * c.out_ch as usize];
    for oc in 0..c.out_ch as usize {
        let word = i32::from_le_bytes(coef[bias_at + 4 * oc..bias_at + 4 * oc + 4].try_into().unwrap()) as i64;
        for p in 0..plane {
            let acc = (0..c.in_ch as usize).fold(word, |a, ic| a + (c.weights[oc * c.in_ch as usize + ic] as i64 - wz) * (input[ic * plane + p] as i64 - 128));
            out[oc * plane + p] = (job::libm_round(acc as f64 * scale) + oz as f64).clamp(0.0, 255.0) as u8;
        }
    }
    out
}

#[test]
fn the_first_jobs_arithmetic_meets_the_simulation_and_the_predeclared_bound() {
    let points: Vec<[f64; 3]> = job::points().collect();
    assert_eq!(points.len(), job::POINTS);
    let a = job::affine();
    let c = a.conv();
    let mut pool = vec![0u8; POOL];
    job::build(&A733, &c, 0x4000_0000, &L, POOL, &mut pool).unwrap();
    let plane = job::POINTS;
    let mut input = vec![0u8; 3 * plane];
    for (i, p) in points.iter().enumerate() { for k in 0..3 { input[k * plane + i] = job::quantize(p[k], c.input); } }
    let d: [u32; job::DESCRIPTOR_WORDS] = core::array::from_fn(|i| u32::from_le_bytes(pool[L.descriptor + 4 * i..L.descriptor + 4 * i + 4].try_into().unwrap()));
    let cache = job::coefficients(&A733, &c, &mut vec![0u8; job::coefficient_room(&A733, &c)]).unwrap();
    let out = model(&c, &d, &pool[L.coefficients..L.input], cache, &input);
    let step = c.output.scale as f64;
    let (mut to_sim, mut to_f64): (f64, f64) = (0.0, 0.0);
    for (i, p) in points.iter().enumerate() {
        let f = job::reference(*p);
        for r in 0..3 {
            // the integer simulation of 2026-12-16: exact sums, float64 scale, C rounding
            let acc: i64 = (0..3).map(|k| (input[k * plane + i] as i64 - c.input.zero as i64) * (c.weights[3 * r + k] as i64 - c.weight.zero as i64)).sum::<i64>() + c.bias[r] as i64;
            let sim = job::dequantize((job::libm_round(acc as f64 * c.input.scale as f64 * c.weight.scale as f64 / step) + c.output.zero as f64).clamp(0.0, 255.0) as u8, c.output);
            let got = job::dequantize(out[r * plane + i], c.output);
            assert!(got.is_finite());
            to_sim = to_sim.max((got - sim).abs()); to_f64 = to_f64.max((got - f[r]).abs());
        }
    }
    println!("output step {step:.5}, model vs simulation {to_sim:.5}, model vs float64 {to_f64:.5}");
    assert!(to_sim <= 0.0235 && to_sim <= step + 1e-9, "one output step of the simulation");
    assert!(to_f64 <= 0.039, "the predeclared 8-bit bound");
}
