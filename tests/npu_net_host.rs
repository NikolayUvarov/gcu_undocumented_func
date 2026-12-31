//! A trained network through the A733's NPU service (178-DRV-0183): tflite-micro's person detection model converted
//! (tests/npu_stub/src/{tflite,net}.rs, the client's own files), described, loaded and run on the model core, every
//! layer's output against the CPU's integer arithmetic; that arithmetic's result against TFLite's reference kernels
//! (tests/data/person_detect/README.md); what the converter refuses.
#![allow(dead_code)]
extern crate alloc;
mod fe { include!("../a733_npu/src/fe.rs"); }
mod mmu { include!("../a733_npu/src/mmu.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
mod large { include!("../a733_npu/src/large.rs"); }
mod serve { include!("../a733_npu/src/serve.rs"); }
#[path = "../usb_host/src/words.rs"]
mod words;
#[path = "npu_stub/src/net.rs"]
mod net;
#[path = "npu_stub/src/tflite.rs"]
mod tflite;
use net::{Factor, Net};
use std::collections::HashMap;
use tflite::Model;

include!("a733_npu_model.rs");

const FILE: &[u8] = include_bytes!("data/person_detect/person_detect.tflite");
const BASE: u64 = 0x40f8_0000;

fn network(reuse: bool) -> Net { Net::convert(&Model::read(FILE).unwrap(), reuse).unwrap() }

// The bounds between the CPU's arithmetic and TFLite's kernels, declared in the issue before the board ran the network.
const MOST: i32 = 25;
const MEAN: f64 = 4.0;

#[test]
fn the_converter_reads_the_network() {
    let net = network(false);
    for (n, l) in net.layers.iter().enumerate() {
        println!("{n:2} {}x{}x{} > {}x{}x{} K{} S{}{} WEIGHT SCALE {:e}", l.width, l.height, l.in_ch, l.out_width(), l.out_height(), l.out_ch, l.kernel, l.stride, if l.depthwise { " DEPTHWISE" } else { "" }, l.weight.scale);
        assert!(l.relu && l.pad == (l.kernel == 3) && l.weights.iter().any(|w| w.unsigned_abs() == 32767));
    }
    let count = |f: fn(&net::Layer) -> bool| net.layers.iter().filter(|l| f(l)).count();
    // The first layer, 1 channel to 8, is an ordinary convolution for the core.
    assert_eq!((net.layers.len(), count(|l| l.depthwise), count(|l| l.kernel == 1), count(|l| l.stride == 2)), (27, 13, 13, 5));
    assert_eq!((net.layers[0].in_bytes(), net.layers[26].out_bytes(), net.layers.iter().map(|l| l.out_ch).max()), (96 * 96, 3 * 3 * 256, Some(256)));
    assert_eq!((net.layers.iter().map(|l| l.multiplications()).sum::<u64>(), net.parameters().len()), (7_157_376, 425_856));
    // Every tensor kept, or in turn at the arena's ends: the largest two that follow one another.
    assert_eq!((net.arena, network(true).arena), (240_768, 48 * 48 * 24));
}

#[test]
fn the_factors_arithmetic_is_the_cores() {
    let mut v = 1u32;
    for _ in 0..200_000 {
        v = v.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (scale, sum) = (f32::from_bits((v % 126) << 23 | v >> 9), (v.rotate_left(13) ^ 0x5a5a) as i32 >> (v % 31));
        if scale >= f32::MIN_POSITIVE { assert_eq!(Factor::new(scale).apply(sum) as i64, job::requantize_sum(sum as i64, scale), "{sum} * {scale:e}"); }
    }
    for (sum, want) in [(1, 0), (3, 2), (5, 2), (-1, 0), (-3, -2), (-5, -2), (i32::MIN, -1 << 30)] { assert_eq!(Factor::new(0.5).apply(sum), want); }
}

// The network described, loaded and run through the service on the model core: its arena after the run, and the net.
fn served(net: &Net, picture: &[u8]) -> Vec<u8> {
    let mut memory = vec![0xa5a5_a5a5_a5a5_a5a5u64; large::POOL_BYTES / 8];
    let pool = memory.as_mut_ptr().cast::<u8>();
    let mut e = Exec::new(pool, BASE);
    e.size = large::POOL_BYTES as u64;
    let mut weights = vec![0u8; serve::MAX_WEIGHTS].into_boxed_slice();
    let mut s = serve::Service::new(&mut e, pool, BASE, Some(1), (&mut *weights).try_into().unwrap());
    let layers: Vec<serve::Layer> = net.layers.iter().map(|l| serve::Layer { width: l.width, height: l.height, in_ch: l.in_ch, out_ch: l.out_ch, kernel: l.kernel, stride: l.stride, pad: l.pad, relu: l.relu, depthwise: l.depthwise, wide: true,
        input_at: l.input_at, output_at: l.output_at, quant: [l.input, l.weight, l.output] }).collect();
    assert_eq!(s.describe(1, &mut e, &layers), Ok(serve::Sizes { parameters: 425_856, input: 9216, output: 2304 }));
    s.load(1, &mut e, pool, BASE, &net.parameters()).unwrap();
    let run = s.submit(1, &mut e, pool, BASE, picture).unwrap();
    s.wait(1, &mut e, run, 100).unwrap();
    let mut arena = vec![0u8; net.arena as usize];
    let read = s.read(1, pool, run, 0, &mut arena).unwrap();
    assert!(read + 64 > arena.len(), "{read}");
    assert_eq!(e.starts, 1);
    arena
}

#[test]
fn every_layer_on_the_model_core_is_the_cpus() {
    let net = network(false);
    let picture = net::picture(0);
    let arena = served(&net, &picture);
    let (mut equal, mut distinct) = (0, 0);
    let last = net.run(&picture, |l, want| {
        let layer = &net.layers[l];
        let got = &arena[layer.output_at as usize..][..want.len()];
        let wrong = got.iter().zip(want).filter(|(a, b)| a != b).count();
        assert_eq!(wrong, 0, "layer {l}: of {}", want.len());
        equal += want.len();
        distinct += want.iter().filter(|&&v| v != 0 && v != 255).count();
    });
    assert_eq!(equal, net.layers.iter().map(|l| l.out_bytes() as usize).sum::<usize>());
    // Values at the clamps say little of the arithmetic.
    println!("{equal} bytes equal, {distinct} of them within the limits");
    assert!(distinct * 4 > equal);
    // The tensors in turn at the arena's two ends: the same output.
    let small = network(true);
    let arena = served(&small, &picture);
    assert!(arena[small.layers[26].output_at as usize..][..last.len()] == last);
}

#[test]
fn the_pictures_answers_are_tflites_within_the_bounds() {
    let net = network(true);
    let (mut sum, mut most) = (0, 0);
    for n in 0..net::PICTURES {
        let (got, want) = (net.tail.run(&net.run(&net::picture(n), |_, _| {})), net::PICTURE_LOGITS[n]);
        println!("PICTURE {n}: {:?} (TFLITE {want:?}), SCORES {:?}", got.0, got.1);
        assert_eq!(got.0[1] > got.0[0], want[1] > want[0], "picture {n}'s class");
        for (a, b) in got.0.iter().zip(want) { let d = (*a as i32 - b as i32).abs(); sum += d; most = most.max(d); }
    }
    println!("MEAN {} STEPS, MOST {most}", sum as f64 / 16.0);
    assert!(most <= MOST && sum as f64 / 16.0 <= MEAN);
}

// The bound's own measurement, for a machine that has the pictures: `NPU_NET_IMAGES` names raw pictures, 9216 bytes each,
// `NPU_NET_LOGITS` what logits.py wrote for them; the first 100, which corrections of the biases were tried on, are left out.
#[test]
#[ignore]
fn many_pictures_against_tflite() {
    let (images, logits) = (std::fs::read(std::env::var("NPU_NET_IMAGES").unwrap()).unwrap(), std::fs::read(std::env::var("NPU_NET_LOGITS").unwrap()).unwrap());
    let net = network(true);
    let (mut same, mut sum, mut most, mut count, mut softmax) = (0, 0, 0, 0, 0);
    for (picture, want) in images.chunks_exact(9216).zip(logits.chunks_exact(4)).skip(100) {
        let (got, scores) = net.tail.run(&net.run(picture, |_, _| {}));
        let want: Vec<i32> = want.iter().map(|&v| v as i8 as i32).collect();
        same += ((got[1] > got[0]) == (want[1] > want[0])) as u32;
        for (a, b) in got.iter().zip(&want) { let d = (*a as i32 - b).abs(); sum += d; most = most.max(d); }
        for (a, b) in scores.iter().zip(&want[2..]) { softmax = softmax.max((*a as i32 - b).abs()); }
        count += 1;
    }
    println!("{count} PICTURES: THE SAME CLASS {same}, MEAN {:.2} STEPS, MOST {most}; THE SOFTMAX'S MOST {softmax}", sum as f64 / (2 * count) as f64);
    assert!(count == 202 && same >= 196 && most <= MOST && sum as f64 / (2 * count) as f64 <= MEAN);
}

#[test]
fn files_the_converter_cannot_take_are_refused() {
    // A file cut anywhere, or with bytes changed, is refused or converted, never a panic.
    for cut in (0..FILE.len()).step_by(997) { if let Some(m) = Model::read(&FILE[..cut]) { let _ = Net::convert(&m, true); } }
    let mut v = 7u32;
    let mut taken = 0;
    for _ in 0..1000 {
        let mut file = FILE.to_vec();
        for _ in 0..6 {
            v = v.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // Half of the changes near the end, where this file keeps its tables.
            let at = (v >> 8) as usize % FILE.len();
            let at = if v & 1 == 0 { at } else { FILE.len() - 1 - at % 40_000 };
            file[at] = (v >> 24) as u8;
        }
        // What is converted runs, on the CPU here.
        if let Some(net) = Model::read(&file).and_then(|m| Net::convert(&m, true).ok()) { taken += 1; if net.layers[0].in_bytes() == 9216 { net.tail.run(&net.run(&net::picture(0), |_, _| {})); } }
    }
    println!("{taken} OF 1000 CHANGED FILES CONVERTED");
    assert!(Model::read(b"").is_none() && Model::read(&[0; 64]).is_none());
    let refused = |change: &dyn Fn(&mut Model)| { let mut m = Model::read(FILE).unwrap(); change(&mut m); Net::convert(&m, true).err().map(|r| (r.op, r.why)) };
    assert_eq!(refused(&|_| {}), None);
    assert_eq!(refused(&|m| m.ops[2].activation = 2), Some((2, "THE ACTIVATION")));
    // A limit of 6 inside the tensor's range, which the core cannot clamp at.
    assert_eq!(refused(&|m| { let t = m.ops[3].output; m.tensors[t].scales[0] = 0.05; }), Some((3, "THE ACTIVATION")));
    assert_eq!(refused(&|m| m.ops[4].stride = (3, 3)), Some((4, "THE OUTPUT'S SHAPE")));
    assert_eq!(refused(&|m| m.ops[5].stride = (2, 1)), Some((5, "THE WEIGHTS' SHAPE")));
    assert_eq!(refused(&|m| { let t = m.ops[6].inputs[1]; m.tensors[t].zeros[0] = 1; }), Some((6, "THE WEIGHTS OR BIASES")));
    assert_eq!(refused(&|m| { let t = m.ops[7].inputs[1]; m.tensors[t].scales[1] = f32::NAN; }), Some((7, "THE WEIGHTS OR BIASES")));
    assert_eq!(refused(&|m| m.ops.swap(8, 10)), Some((8, "NOT ONE LAYER AFTER ANOTHER")));
    assert_eq!(refused(&|m| { m.ops.pop(); }), Some((27, "NOT A POOLING, A LAYER, A RESHAPE AND A SOFTMAX AT THE END")));
    assert_eq!(refused(&|m| m.ops[27].filter = (2, 2)), Some((27, "THE POOLING")));
    // Weights so far apart from their biases that a sum would pass 32 bits.
    assert_eq!(refused(&|m| { let t = m.ops[1].inputs[2]; m.tensors[t].data = &[0x7f; 32]; }), Some((1, "A SUM PAST 32 BITS")));
    // Numbers whose products would pass the integers that hold them.
    assert_eq!(refused(&|m| { let t = m.ops[1].inputs[1]; m.tensors[t].scales[0] = f32::MAX; }), Some((1, "A SCALE OF 1 OR MORE")));
    assert_eq!(refused(&|m| { let t = m.ops[2].inputs[1]; m.tensors[t].shape = vec![16, 1 << 17, 1 << 17, 8]; }), Some((2, "THE WEIGHTS' SHAPE")));
    assert_eq!(refused(&|m| { let t = m.ops[0].output; m.tensors[t].shape = vec![1, 8192, 8192, 8192]; }), Some((0, "NOT AN INT8 IMAGE")));
}

#[test]
#[ignore]
fn pictures_to_a_file() {
    std::fs::write(std::env::var("NPU_NET_OUT").unwrap(), (0..net::PICTURES).flat_map(net::picture).collect::<Vec<u8>>()).unwrap();
}
