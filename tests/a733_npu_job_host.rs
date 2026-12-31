//! The A733 NPU's first job (178-DRV-0155): Mesa's own encoder and descriptor as golden bytes, the command words, and
//! the arithmetic Mesa's encoding implies, checked against the integer simulation and float64 (178-MOB-0024).
#![allow(dead_code)]
#[path = "../a733_npu/src/fe.rs"] mod fe;
#[path = "../a733_npu/src/job.rs"] mod job;
#[path = "../a733_npu/src/mmu.rs"] #[allow(dead_code)] mod mmu;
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
    Conv { width: 32, height: 32, in_ch: 3, out_ch: 3, kernel: 1, pad: false, relu: false, tiling_stride: 1, depthwise: false, fc: false, weights: &WEIGHTS, bias: &BIAS,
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
    let wide = Conv { in_ch: 257, ..c };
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

// --- The shapes of 2026-12-16: Mesa's own encoder (tests/data/a733_npu_mesa_golden.txt, from tools/npu_mesa_golden) ---

struct Golden { name: String, lowered: Vec<u32>, weights: Vec<u8>, tiling: Vec<u32>, coefficients: Vec<u8>, descriptor: Vec<u8>, requantized: Option<(u32, u8)>, biases: Vec<u8> }
fn goldens() -> Vec<Golden> {
    let text = include_str!("data/a733_npu_mesa_golden.txt");
    let mut out: Vec<Golden> = Vec::new();
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    let mut at = 0;
    let hex_block = |at: &mut usize, n: usize| -> Vec<u8> {
        let mut v = Vec::new();
        while v.len() < n { v.extend(hex(lines[*at])); *at += 1; }
        v
    };
    while at < lines.len() {
        let l = lines[at];
        at += 1;
        let f: Vec<&str> = l.split_whitespace().collect();
        match f[0] {
            "shape" => out.push(Golden { name: f[1].into(), lowered: vec![], weights: vec![], tiling: vec![], coefficients: vec![], descriptor: vec![], requantized: None, biases: vec![] }),
            "requantized" => out.last_mut().unwrap().requantized = Some((u32::from_str_radix(f[1], 16).unwrap(), f[2].parse().unwrap())),
            "biases" => { let n = f[1].parse().unwrap(); out.last_mut().unwrap().biases = hex_block(&mut at, n); }
            "lowered" => out.last_mut().unwrap().lowered = f[1..].iter().map(|v| v.parse().unwrap()).collect(),
            "tiling" => out.last_mut().unwrap().tiling = vec![f[1].parse().unwrap(), f[2].parse().unwrap(), f[4].parse().unwrap()],
            "weights" => { let n = f[1].parse().unwrap(); out.last_mut().unwrap().weights = hex_block(&mut at, n); }
            "coefficients" => { let n = f[1].parse().unwrap(); out.last_mut().unwrap().coefficients = hex_block(&mut at, n); }
            "descriptor" => { let n = f[1].parse().unwrap(); out.last_mut().unwrap().descriptor = hex_block(&mut at, n); }
            _ => {}
        }
    }
    out
}
// main.c's shapes: name, image side, in and out channels, kernel, stride, "same" padding, relu, depthwise, per-channel.
const SHAPES: [(&str, u32, u32, u32, u32, u32, bool, bool, bool, bool); 10] = [
    ("k3s1-valid-3-16", 16, 3, 16, 3, 1, false, false, false, false), ("k3s1-same-16-16-relu", 16, 16, 16, 3, 1, true, true, false, false),
    ("k1-3-16", 16, 3, 16, 1, 1, false, false, false, false), ("k1-16-16", 16, 16, 16, 1, 1, false, false, false, false),
    ("k3s2-same-3-16", 32, 3, 16, 3, 2, true, false, false, false), ("dw3-same-16", 16, 16, 16, 3, 1, true, false, true, false),
    ("dw3-valid-12", 16, 12, 12, 3, 1, false, false, true, false), ("k3s1-same-3-8-per-channel", 16, 3, 8, 3, 1, true, false, false, true),
    ("dw3s2-same-16", 16, 16, 16, 3, 2, true, false, true, false), ("dw3s2-valid-12-relu", 17, 12, 12, 3, 2, false, true, true, false)];
const SHAPE_QUANT: [Quant; 3] = [Quant { scale: 1.0 / 64.0, zero: 128 }, Quant { scale: 1.0 / 128.0, zero: 120 }, Quant { scale: 1.0 / 16.0, zero: 100 }];
// main.c's weights, OHWI, turned into this builder's [oc][ic][ky][kx].
fn shape_weights(ic: u32, oc: u32, k: u32) -> Vec<u8> {
    let (ic, oc, k) = (ic as usize, oc as usize, k as usize);
    let ohwi = |o: usize, y: usize, x: usize, i: usize| { let n = ((o * k + y) * k + x) * ic + i; ((n * 29 + o * 7 + 3) % 251) as u8 };
    let mut w = Vec::with_capacity(oc * ic * k * k);
    for o in 0..oc { for i in 0..ic { for y in 0..k { for x in 0..k { w.push(ohwi(o, y, x, i)); } } } }
    w
}

#[test]
fn the_shapes_encode_as_mesas_bytes() {
    let g = goldens();
    assert_eq!(g.len(), SHAPES.len() + 2, "the shapes, then the addition and the fully connected layer");
    assert!(g.iter().any(|x| x.requantized.is_some()));
    // The fully connected layer: 256 inputs to 16 outputs (main.c's `fully_connected`).
    let fc = g.last().unwrap();
    assert_eq!(fc.name, "fc-256-16");
    let fw: Vec<u8> = (0..256 * 16).map(|i| ((i * 29 + (i / 256) * 7 + 3) % 251) as u8).collect();
    let fb: Vec<i32> = (0..16).map(|o| o * 100 - 700).collect();
    let c = Conv { width: 256, height: 1, in_ch: 1, out_ch: 16, kernel: 1, pad: false, relu: false, tiling_stride: 1, depthwise: false, fc: true,
        input: SHAPE_QUANT[0], weight: SHAPE_QUANT[1], output: SHAPE_QUANT[2], weights: &fw, bias: &fb };
    assert_eq!(vec![c.width, c.in_ch, c.width, c.out_width(), c.out_ch], fc.lowered);
    assert_eq!(c.weights, &fc.weights[..]);
    let (tx, ty, sb) = job::tiling(&A733, &c);
    assert_eq!(vec![tx, ty, sb], fc.tiling);
    let mut coef = vec![0u8; job::coefficient_room(&A733, &c)];
    let cache = job::coefficients(&A733, &c, &mut coef).unwrap();
    assert_eq!(&coef[..cache], &fc.coefficients[..]);
    let at = job::Addresses { descriptor: 0x4000_1000, coefficients: 0x4000_2000, input: 0x4000_3000, output: 0x4000_4000 };
    let d: Vec<u8> = job::descriptor(&MESA_A733, &c, &at, cache as u32).unwrap().iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(d, fc.descriptor, "the fully connected descriptor");
    // The addition: Mesa's plain form over 15x15x4 inputs (main.c's `addition`).
    let add = &g[g.len() - 2];
    assert_eq!(add.name, "add-15x15x4");
    let q = |scale: f32, zero: u8| Quant { scale, zero };
    let (mut aw, mut ab) = (vec![0u8; 32], vec![0i32; 4]);
    let c = job::lower_add(15, 15, 4, q(1.0 / 64.0, 128), q(1.0 / 32.0, 100), q(1.0 / 16.0, 90), &mut aw, &mut ab).unwrap();
    assert_eq!(vec![c.width, c.in_ch, c.kernel, c.out_width(), c.out_ch], add.lowered);
    assert_eq!(Some((c.weight.scale.to_bits(), c.weight.zero)), add.requantized);
    assert_eq!(c.bias.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>(), add.biases);
    assert_eq!(c.weights, &add.weights[..]);
    let mut coef = vec![0u8; job::coefficient_room(&A733, &c)];
    let cache = job::coefficients(&A733, &c, &mut coef).unwrap();
    assert_eq!(&coef[..cache], &add.coefficients[..]);
    let at = job::Addresses { descriptor: 0x4000_1000, coefficients: 0x4000_2000, input: 0x4000_3000, output: 0x4000_4000 };
    let d: Vec<u8> = job::descriptor(&MESA_A733, &c, &at, cache as u32).unwrap().iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(d, add.descriptor);
    for (golden, &(name, side, ic, oc, k, stride, pad, relu, depthwise, per_channel)) in g.iter().zip(SHAPES.iter()) {
        assert_eq!(golden.name, name);
        // A depthwise kernel is [1][ky][kx][oc] in TFLite: here [oc][ky][kx].
        let weights = if depthwise {
            let (k, oc) = (k as usize, oc as usize);
            (0..oc * k * k).map(|j| { let (o, yx) = (j / (k * k), j % (k * k)); let n = yx * oc + o; ((n * 29 + o * 7 + 3) % 251) as u8 }).collect()
        } else { shape_weights(ic, oc, k) };
        let bias: Vec<i32> = (0..oc as i32).map(|o| o * 100 - 700).collect();
        let user = Conv { width: side, height: side, in_ch: ic, out_ch: oc, kernel: k, pad, relu, tiling_stride: if depthwise { stride } else { 1 }, depthwise, fc: false,
            input: SHAPE_QUANT[0], weight: SHAPE_QUANT[1], output: SHAPE_QUANT[2], weights: &weights, bias: &bias };
        let mut lowered_weights = vec![0u8; 4 * weights.len()];
        let (mut rq_weights, mut rq_bias) = (vec![0u8; weights.len()], vec![0i32; oc as usize]);
        let c = if stride == 2 && !depthwise { job::lower_stride2(&user, &mut lowered_weights).unwrap() } else if per_channel {
            let scales: Vec<f32> = (0..oc).map(|o| (1 + o % 4) as f32 / 256.0).collect();
            let zeros: Vec<u8> = (0..oc).map(|o| (113 + o % 7) as u8).collect();
            let q = job::requantize(&user, &job::PerChannel { scales: &scales, zeros: &zeros }, &mut rq_weights, &mut rq_bias).unwrap();
            assert_eq!(Some((q.scale.to_bits(), q.zero)), golden.requantized, "{name}: the requantized scale and zero point");
            let b: Vec<u8> = rq_bias.iter().flat_map(|v| v.to_le_bytes()).collect();
            assert_eq!(b, golden.biases, "{name}: the requantized biases");
            Conv { weight: q, weights: &rq_weights, bias: &rq_bias, ..user }
        } else { user };
        assert_eq!(vec![c.width, c.in_ch, c.kernel, c.out_width(), c.out_ch], golden.lowered, "{name}: lowered sizes");
        assert_eq!(c.weights, &golden.weights[..], "{name}: weights as Mesa orders them");
        let (tx, ty, sb) = job::tiling(&A733, &c);
        assert_eq!(vec![tx, ty, sb], golden.tiling, "{name}: tiling");
        let mut coef = vec![0u8; job::coefficient_room(&A733, &c)];
        let cache = job::coefficients(&A733, &c, &mut coef).unwrap();
        assert_eq!(&coef[..cache], &golden.coefficients[..], "{name}: coefficients");
        let at = job::Addresses { descriptor: 0x4000_1000, coefficients: 0x4000_2000, input: 0x4000_3000, output: 0x4000_4000 };
        let d = job::descriptor(&MESA_A733, &c, &at, cache as u32).unwrap();
        let bytes: Vec<u8> = d.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(bytes, golden.descriptor, "{name}: descriptor");
        // This core's descriptor carries whole planes in its y strides, and differs in nothing else.
        let ours = job::descriptor(&A733, &c, &at, cache as u32).unwrap();
        for i in 0..job::DESCRIPTOR_WORDS { if i != 8 && i != 16 { assert_eq!(ours[i], d[i], "{name}: word {i}"); } }
        assert_eq!((ours[8] >> 16, ours[16] >> 16), (c.out_width() * c.out_height(), c.width * c.height), "{name}");
    }
}

// main.c's layers of real size, as in SHAPES.
const LARGE: [(&str, u32, u32, u32, u32, u32, bool, bool, bool); 22] = [
    ("k3s1-same-32-64-relu", 64, 32, 64, 3, 1, true, true, false), ("k1-64-64", 64, 64, 64, 1, 1, false, false, false),
    ("dw3-same-64", 64, 64, 64, 3, 1, true, false, true), ("k3s2-same-16-64", 64, 16, 64, 3, 2, true, true, false),
    ("k5s1-same-16-32", 64, 16, 32, 5, 1, true, false, false), ("k3s1-valid-3-64", 64, 3, 64, 3, 1, false, false, false),
    // Those of a MobileNetV1 0.25 on 96 x 96 (178-DRV-0183), then images wider than one tile.
    ("k3s2-same-1-8-relu", 96, 1, 8, 3, 2, true, true, false), ("dw3-same-8-relu", 48, 8, 8, 3, 1, true, true, true),
    ("k1-8-16-relu", 48, 8, 16, 1, 1, false, true, false), ("dw3s2-same-16-relu", 48, 16, 16, 3, 2, true, true, true),
    ("dw3s2-same-32-relu", 24, 32, 32, 3, 2, true, true, true), ("dw3s2-same-64-relu", 12, 64, 64, 3, 2, true, true, true),
    ("k1-64-128-relu", 6, 64, 128, 1, 1, false, true, false), ("dw3-same-128-relu", 6, 128, 128, 3, 1, true, true, true),
    ("k1-128-128-relu", 6, 128, 128, 1, 1, false, true, false), ("dw3s2-same-128-relu", 6, 128, 128, 3, 2, true, true, true),
    ("k1-128-256-relu", 3, 128, 256, 1, 1, false, true, false), ("dw3-same-256-relu", 3, 256, 256, 3, 1, true, true, true),
    ("k1-256-256-relu", 3, 256, 256, 1, 1, false, true, false),
    ("k3s1-same-16-16-wide", 96, 16, 16, 3, 1, true, false, false), ("dw3s2-same-16-wide", 128, 16, 16, 3, 2, true, false, true),
    ("dw3s2-valid-60", 33, 60, 60, 3, 2, false, false, true)];

#[test]
fn layers_of_real_size_encode_as_mesas_bytes() {
    let fnv = |b: &[u8]| format!("{} {:016x}", b.len(), b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &v| (h ^ v as u64).wrapping_mul(0x100_0000_01b3)));
    let text = include_str!("data/a733_npu_mesa_large.txt");
    let mut shapes = text.split("shape ").skip(1);
    for (name, side, ic, oc, k, stride, pad, relu, depthwise) in LARGE {
        let golden = shapes.next().unwrap();
        assert_eq!(golden.lines().next().unwrap(), name);
        let field = |key: &str| golden.lines().find_map(|l| l.strip_prefix(key)).unwrap_or_else(|| panic!("{name}: {key}")).trim().to_string();
        let weights = if depthwise {
            let (k, oc) = (k as usize, oc as usize);
            (0..oc * k * k).map(|j| { let (o, yx) = (j / (k * k), j % (k * k)); let n = yx * oc + o; ((n * 29 + o * 7 + 3) % 251) as u8 }).collect()
        } else { shape_weights(ic, oc, k) };
        let bias: Vec<i32> = (0..oc as i32).map(|o| o * 100 - 700).collect();
        let user = Conv { width: side, height: side, in_ch: ic, out_ch: oc, kernel: k, pad, relu, tiling_stride: if depthwise { stride } else { 1 }, depthwise, fc: false,
            input: SHAPE_QUANT[0], weight: SHAPE_QUANT[1], output: SHAPE_QUANT[2], weights: &weights, bias: &bias };
        let mut lowered = vec![0u8; 4 * weights.len()];
        let c = if stride == 2 && !depthwise { job::lower_stride2(&user, &mut lowered).unwrap() } else { user };
        assert_eq!(format!("{} {} {} {} {}", c.width, c.in_ch, c.kernel, c.out_width(), c.out_ch), field("lowered"), "{name}: lowered sizes");
        assert_eq!(fnv(c.weights), field("weights"), "{name}: weights as Mesa orders them");
        let (tx, ty, sb) = job::tiling(&A733, &c);
        assert_eq!(format!("{tx} {ty} superblocks {sb}"), field("tiling"), "{name}");
        let mut coef = vec![0u8; job::coefficient_room(&A733, &c)];
        let cache = job::coefficients(&A733, &c, &mut coef).unwrap();
        assert_eq!(fnv(&coef[..cache]), field("coefficients"), "{name}: coefficients");
        let at = job::Addresses { descriptor: 0x4000_1000, coefficients: 0x4000_2000, input: 0x4000_3000, output: 0x4000_4000 };
        let d: Vec<u8> = job::descriptor(&MESA_A733, &c, &at, cache as u32).unwrap().iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(fnv(&d), field("descriptor"), "{name}: descriptor");
    }
    assert!(shapes.next().is_none());
}

#[test]
fn several_jobs_share_one_submit_and_the_stride_two_input_is_reshuffled() {
    // Two layers: 3x3 "same" 3->16 with relu, then 1x1 16->16, the second reading the first's output.
    let w1 = shape_weights(3, 16, 3);
    let w2 = shape_weights(16, 16, 1);
    let bias: Vec<i32> = (0..16).map(|o| o * 100 - 700).collect();
    let l1 = Conv { width: 16, height: 16, in_ch: 3, out_ch: 16, kernel: 3, pad: true, relu: true, tiling_stride: 1, depthwise: false, fc: false,
        input: SHAPE_QUANT[0], weight: SHAPE_QUANT[1], output: SHAPE_QUANT[2], weights: &w1, bias: &bias };
    let l2 = Conv::pointwise(16, 16, 16, 16, [SHAPE_QUANT[2], SHAPE_QUANT[1], SHAPE_QUANT[2]], &w2, &bias);
    let ops = [job::Op { conv: l1, layout: job::Layout { descriptor: 0x1000, coefficients: 0x2000, input: 0x6000, output: 0x8000 } },
               job::Op { conv: l2, layout: job::Layout { descriptor: 0x1100, coefficients: 0x4000, input: 0x8000, output: 0xa000 } }];
    let mut head = vec![0u8; 0x6000];
    let bytes = job::build_ops(&A733, &ops, 0x4000_0000, 0x10000, &mut head).unwrap() as usize;
    assert_eq!(bytes, job::command_words(2) * 4);
    let word = |i: usize| u32::from_le_bytes(head[4 * i..4 * i + 4].try_into().unwrap());
    let cmds: Vec<u32> = (0..bytes / 4).map(word).collect();
    // Each job loads its own descriptor; one flush pair closes the batch, then the tail.
    let inst: Vec<u32> = cmds.chunks(2).filter(|p| p[0] == 0x0801_0428).map(|p| p[1]).collect();
    assert_eq!(inst, [0x4000_1000, 0x4000_1100]);
    assert_eq!(cmds.chunks(2).filter(|p| p[0] == 0x0801_0e03).count(), 2 + 1);
    let d2: [u32; job::DESCRIPTOR_WORDS] = std::array::from_fn(|i| u32::from_le_bytes(head[0x1100 + 4 * i..0x1100 + 4 * i + 4].try_into().unwrap()));
    assert_eq!((d2[6], d2[7]), (0x4000_8000, 0x4000_a000));
    // Parts overlapping the head, or a tensor past the pool, are refused.
    let bad = [job::Op { conv: l1, layout: job::Layout { descriptor: 0x1000, coefficients: 0x2000, input: 0x1000, output: 0x8000 } }];
    assert_eq!(job::build_ops(&A733, &bad, 0x4000_0000, 0x10000, &mut head), Err(job::Refused::Room));
    let past = [job::Op { conv: l2, layout: job::Layout { descriptor: 0x1000, coefficients: 0x2000, input: 0x6000, output: 0xf800 } }];
    assert_eq!(job::build_ops(&A733, &past, 0x4000_0000, 0x10000, &mut head), Err(job::Refused::Room));

    // The 3x3 kernel of an even side pads after the image alone (TFLite's "same").
    assert_eq!([(8, 3), (7, 3), (8, 5), (7, 5), (1, 3)].map(|(n, k)| job::before_stride2(n, k)), [0, 1, 1, 2, 1]);
    // A stride-2 3x3 "same" convolution: the reshuffled input times the lowered weights equals the strided convolution.
    let w = shape_weights(3, 4, 3);
    let b4 = [0i32; 4];
    let user = Conv { width: 8, height: 8, in_ch: 3, out_ch: 4, kernel: 3, pad: true, relu: false, tiling_stride: 1, depthwise: false, fc: false,
        input: SHAPE_QUANT[0], weight: SHAPE_QUANT[1], output: SHAPE_QUANT[2], weights: &w, bias: &b4 };
    let mut lw = vec![0u8; 4 * w.len()];
    let low = job::lower_stride2(&user, &mut lw).unwrap();
    let image = |z: usize, y: usize, x: usize| ((z * 64 + y * 8 + x) * 37 % 256) as u8;
    let mut r = vec![0u8; low.tensor_bytes(low.in_ch)];
    job::reshuffle2(&low, (0, 0), |z, y, x| (y < 8 && x < 8).then(|| image(z, y, x)), |i, v| r[i] = v);
    let (lw_, lh) = (low.width as usize, low.height as usize);
    for o in 0..4 { for y in 0..4 { for x in 0..4 {
        let (zi, zw) = (SHAPE_QUANT[0].zero as i64, SHAPE_QUANT[1].zero as i64);
        let strided: i64 = (0..3).flat_map(|z| (0..3).flat_map(move |ky| (0..3).map(move |kx| (z, ky, kx)))).map(|(z, ky, kx)| {
            let (iy, ix) = (2 * y + ky, 2 * x + kx);
            let v = if iy < 8 && ix < 8 { image(z, iy, ix) as i64 } else { zi };
            (w[((o * 3 + z) * 3 + ky) * 3 + kx] as i64 - zw) * (v - zi)
        }).sum();
        let lowered: i64 = (0..12).flat_map(|c| (0..2).flat_map(move |ky| (0..2).map(move |kx| (c, ky, kx)))).map(|(c, ky, kx)| {
            (low.weights[((o * 12 + c) * 2 + ky) * 2 + kx] as i64 - zw) * (r[(c * lh + y + ky) * lw_ + x + kx] as i64 - zi)
        }).sum();
        assert_eq!(lowered, strided, "o {o} y {y} x {x}");
    } } }
    assert_eq!((low.out_width(), low.out_height()), (4, 4));
}

#[test]
fn a_stride_two_layer_of_odd_sides_or_a_5x5_kernel_pads_before_the_image_too() {
    for (w, h, k) in [(9u32, 7u32, 3u32), (7, 8, 3), (8, 9, 5), (9, 8, 5)] {
        let weights = shape_weights(2, 3, k);
        let user = Conv { width: w, height: h, in_ch: 2, out_ch: 3, kernel: k, pad: true, relu: false, tiling_stride: 1, depthwise: false, fc: false,
            input: SHAPE_QUANT[0], weight: SHAPE_QUANT[1], output: SHAPE_QUANT[2], weights: &weights, bias: &[0; 3] };
        let mut lowered = vec![0u8; 4 * 3 * 2 * 16];
        let low = job::lower_stride2(&user, &mut lowered).unwrap();
        let (zi, zw) = (SHAPE_QUANT[0].zero as i64, SHAPE_QUANT[1].zero as i64);
        let image = |z: usize, y: isize, x: isize| if y >= 0 && x >= 0 && y < h as isize && x < w as isize { ((z as isize * 64 + y * 9 + x) * 37 % 256) as i64 } else { zi };
        let before = |n: u32| job::before_stride2(n, k) as usize;
        let mut r = vec![0u8; low.tensor_bytes(low.in_ch)];
        job::reshuffle2(&low, (before(h), before(w)), |z, y, x| (y < h as usize && x < w as usize).then(|| image(z, y as isize, x as isize) as u8), |i, v| r[i] = v);
        assert_eq!((low.out_width(), low.out_height()), (w.div_ceil(2), h.div_ceil(2)));
        let (k, lk, lw, lh) = (k as usize, low.kernel as usize, low.width as usize, low.height as usize);
        for o in 0..3 { for y in 0..h.div_ceil(2) as usize { for x in 0..w.div_ceil(2) as usize {
            let (mut strided, mut lowered) = (0i64, 0i64);
            for z in 0..2 { for ky in 0..k { for kx in 0..k {
                let v = image(z, (2 * y + ky) as isize - before(h) as isize, (2 * x + kx) as isize - before(w) as isize);
                strided += (weights[((o * 2 + z) * k + ky) * k + kx] as i64 - zw) * (v - zi);
            } } }
            for c in 0..8 { for ky in 0..lk { for kx in 0..lk {
                lowered += (low.weights[((o * 8 + c) * lk + ky) * lk + kx] as i64 - zw) * (r[(c * lh + y + ky) * lw + x + kx] as i64 - zi);
            } } }
            assert_eq!(lowered, strided, "{w}x{h} kernel {k}: o {o} y {y} x {x}");
        } } }
    }
}

// The stream of 16-bit weights in ACUITY's form (the fifteenth board run's, 2026-12-17).
// The v8 decoder as Mesa's comment describes it: pairs of 3-bit codes, then the 2-bit codes of the pair before, then the
// values of the pair before that; a symbol's map entry is its value's bit length, the leading 1 implied. `raw`: each
// value's own bits begin with 8 raw low bits, its coded part being the high byte (the 16-bit form).
fn decode(stream: &[u8], map: [u8; 8], count: usize, raw: bool) -> Vec<i32> {
    let mut at = 0usize;
    let mut take = |n: u32| -> u32 { let mut v = 0; for k in 0..n { v |= ((stream[at / 8] >> (at % 8)) as u32 & 1) << k; at += 1; } v };
    let (mut p0, mut p1) = (Vec::new(), Vec::new());
    let mut out = Vec::new();
    let mut pair = 0;
    while out.len() < count {
        p0.push(take(3)); p0.push(take(3));
        if pair >= 1 { for k in [2 * pair - 2, 2 * pair - 1] { p1.push(if p0[k] == 2 { take(2) } else { 0 }); } }
        if pair >= 2 { for k in [2 * pair - 4, 2 * pair - 3] {
            let (a, b) = (p0[k], p1[k]);
            let (sym, free) = match (a & 3, a, b) {
                (0, _, _) => (0, Some(a >> 2)), (1, _, _) => (1, Some(a >> 2)), (_, 7, _) => (2, None), (_, 3, _) => (3, None), (_, 6, _) => (4, None),
                (_, 2, b) if b & 1 == 1 => (5, Some(b >> 1)), (_, 2, 2) => (6, None), _ => (7, None),
            };
            let lo = if raw { take(8) as i32 } else { 0 };
            let len = map[sym] as u32;
            let n = len.max(1);
            let (sign, payload) = match free { Some(s) => (s, take(n - 1)), None => { let v = take(n); (v & 1, v >> 1) } };
            let m = if len == 0 { 0 } else { (1 << (len - 1)) | payload };
            let v = if sign == 1 { !(m as i32) } else { m as i32 };
            out.push(if raw { (v << 8) | lo } else { v });
        } }
        pair += 1;
    }
    out.truncate(count);
    out
}

#[test]
fn the_decoder_reads_mesas_8_bit_stream() {
    // The decoder itself, on the stream `coefficients` writes (golden-checked against Mesa): the counts and weights.
    let w: Vec<u8> = (0..27).map(|i| ((i * 37) % 251) as u8).collect();
    let q = [Quant { scale: 1.0, zero: 0 }, Quant { scale: 1.0 / 64.0, zero: 7 }, Quant { scale: 1.0, zero: 0 }];
    let c = Conv::pointwise(16, 16, 9, 3, q, &w, &[0, 0, 0]);
    let mut s = vec![0u8; job::coefficient_room(&A733, &c)];
    job::coefficients(&A733, &c, &mut s).unwrap();
    let packed = u32::from_le_bytes(s[20..24].try_into().unwrap());
    let map: [u8; 8] = std::array::from_fn(|i| ((packed >> (4 * i)) & 15) as u8);
    let mut at = 64;
    for core in 0..3 {
        let bits = u32::from_le_bytes(s[28 + 4 * core..32 + 4 * core].try_into().unwrap()) as usize;
        let want: Vec<i32> = [1, 0].into_iter().chain(w[9 * core..9 * core + 9].iter().map(|&v| v.wrapping_sub(7) as i8 as i32)).collect();
        assert_eq!(decode(&s[at..], map, 11, false), want, "core {core}");
        at += bits.div_ceil(512) * 64;
    }
}

#[test]
fn a_16_bit_stream_decodes_to_its_weights_and_biases() {
    // Each core's stream: the count, then nine values a kernel, each a raw low byte and a coded high byte; the header's
    // bit16 flag, no run-length table; the biases with 128 x sum(w) as six bytes.
    let w: [i16; 9] = [22216, -2278, 5078, 0, 32767, 2701, -8619, -5875, -32768];
    let bias = [5i64, -6, 1 << 40];
    let q = [Quant { scale: 1.0, zero: 0 }, Quant { scale: 1.0 / 32768.0, zero: 0 }, Quant { scale: 1.0, zero: 0 }];
    let z = [0u8; 9];
    let c = Conv::pointwise(16, 16, 3, 3, q, &z, &[0, 0, 0]);
    let mut s = vec![0u8; job::coefficient_room16(&A733, &c)];
    let end = job::coefficients16(&A733, &c, &w, &bias, &mut s).unwrap();
    assert_eq!((s[0], s[1]), (0x12, 0));
    let packed = u32::from_le_bytes(s[20..24].try_into().unwrap());
    let map: [u8; 8] = std::array::from_fn(|i| ((packed >> (4 * i)) & 15) as u8);
    let mut at = 64;
    for core in 0..3 {
        let bits = u32::from_le_bytes(s[28 + 4 * core..32 + 4 * core].try_into().unwrap()) as usize;
        let want: Vec<i32> = [1].into_iter().chain(w[3 * core..3 * core + 3].iter().map(|&v| v as i32)).chain([0; 6]).collect();
        assert_eq!(decode(&s[at..], map, 10, true), want, "core {core}");
        at += bits.div_ceil(512) * 64;
    }
    assert_eq!(end, at + 18);
    for oc in 0..3 {
        let got = (0..6).fold(0i64, |acc, k| acc | (s[at + 6 * oc + k] as i64) << (8 * k)) << 16 >> 16;
        assert_eq!(got, bias[oc] + 128 * w[3 * oc..3 * oc + 3].iter().map(|&v| v as i64).sum::<i64>());
    }
}

#[test]
fn widened_biases_are_six_bytes_sign_extended() {
    let mut out = vec![0u8; 64 + 12 + 6];
    for (i, b) in [-384i32, 33024].iter().enumerate() { out[64 + 4 * i..68 + 4 * i].copy_from_slice(&b.to_le_bytes()); }
    assert_eq!(job::widen_biases(&mut out, 72, 2), Ok(76));
    assert_eq!(&out[64..76], &[0x80, 0xfe, 0xff, 0xff, 0xff, 0xff, 0x00, 0x81, 0, 0, 0, 0]);
}
