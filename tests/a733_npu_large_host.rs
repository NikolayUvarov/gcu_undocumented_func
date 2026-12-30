//! The A733 NPU service's layers of real size (large.rs) on the model core of the board check (178-DRV-0155).
#![allow(dead_code)]
mod fe { include!("../a733_npu/src/fe.rs"); }
mod mmu { include!("../a733_npu/src/mmu.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
mod large { include!("../a733_npu/src/large.rs"); }
use std::collections::HashMap;

include!("a733_npu_model.rs");

const BASE: u64 = 0x40f8_0000; // the pool over a 16 MiB boundary

// The streams and weights of the layers `run` builds, for the model to know them.
fn known_large() -> Vec<(Vec<u8>, Vec<i64>, Option<usize>)> {
    large::LAYERS.iter().flat_map(|layers| layers.iter().enumerate()).map(|(l, s)| {
        let n = (s.out_ch * if s.depthwise { 1 } else { s.in_ch } * s.kernel * s.kernel) as usize;
        let w: Vec<u8> = (0..n).map(|i| first::shape_weight(i, i / (n / s.out_ch as usize))).collect();
        let b: Vec<i32> = (0..s.out_ch as usize).map(first::shape_bias).collect();
        let q = first::shape_quant(l);
        let user = job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1, depthwise: s.depthwise, fc: false,
            input: q[0], weight: q[1], output: q[2], weights: &w, bias: &b };
        let mut lowered = vec![0u8; 4 * n];
        let c = if s.stride == 2 { job::lower_stride2(&user, &mut lowered).unwrap() } else { user };
        (conv_stream(&c), c.weights.iter().map(|&v| v as i64).collect(), None)
    }).collect()
}
fn run(len: usize, setup: impl FnOnce(&mut Exec)) -> (large::Report, Vec<String>, Exec) {
    let mut pool = vec![0xa5a5_a5a5_a5a5_a5a5u64; large::POOL_BYTES / 8]; // on a word, as whole words are written
    let pool = pool.as_mut_ptr().cast::<u8>();
    let mut e = Exec::new(pool, BASE);
    e.known = known_large();
    e.size = large::POOL_BYTES as u64;
    setup(&mut e);
    let mut lines = Vec::new();
    let mut scratch = Box::new([0u8; large::SCRATCH]);
    let r = large::run(&mut e, pool, len, BASE, &mut scratch, |a| lines.push(a.to_string()));
    for l in &lines { println!("{l}"); assert!(l.len() + "[A733_NPU] ".len() <= 200, "too long for logd: {l}"); }
    (r, lines, e)
}

#[test]
fn every_layer_is_exact_on_the_model_core() {
    let (r, lines, e) = run(large::POOL_BYTES, |_| {});
    assert_eq!((r.jobs, r.exact), (7, 7));
    // 3x3 32>64 alone is 75.5 million multiplications; the last job is two layers.
    let macs: Vec<u64> = large::LAYERS.iter().map(|l| l.iter().map(large::macs).sum()).collect();
    assert_eq!(macs, [75_497_472, 16_777_216, 2_359_296, 9_437_184, 52_428_800, 6_642_432, 19_136_512]);
    assert_eq!(r.macs, macs.iter().sum::<u64>());
    // Outputs at 0 or 255 say little of the arithmetic: they are few.
    for l in lines.iter().filter(|l| l.contains("AT A LIMIT")) {
        let number = |before: &str| l[..l.find(before).unwrap()].rsplit(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<usize>().unwrap();
        assert!(number(" AT A LIMIT") * 5 < number(", MAX ERROR"), "{l}");
        assert!(l.ends_with(": PASS"), "{l}");
    }
    assert_eq!(e.starts, 35); // each job five times
    assert!(e.refused.get().is_none());
}

#[test]
fn a_core_one_step_off_or_reading_strides_as_mesa_does_fails() {
    let (r, lines, _) = run(large::POOL_BYTES, |e| e.skew = 1);
    assert_eq!((r.jobs, r.exact, r.macs), (7, 0, 0));
    assert!(lines.iter().any(|l| l.contains("MAX ERROR 1 STEPS") && l.ends_with(": FAIL")));
    let (r, ..) = run(large::POOL_BYTES, |e| e.kind = Kind::Mesa);
    assert_eq!(r.exact, 0);
}

#[test]
fn a_pool_of_todays_size_runs_none_and_says_so() {
    let (r, lines, e) = run(first::POOL_BYTES, |_| {});
    assert_eq!((r, e.starts, e.regs.len()), (large::Report::default(), 0, 0));
    assert_eq!(lines, [format!("64X64 LAYERS: NOT RUN, THE POOL HAS {} BYTES OF THE {} THEY NEED", first::POOL_BYTES, large::POOL_BYTES)]);
}

#[test]
fn a_job_that_never_ends_is_reported_and_the_next_one_runs() {
    let (r, lines, e) = run(large::POOL_BYTES, |e| e.known.remove(0).0.clear()); // the first stream is one the core does not know
    assert_eq!((r.jobs, r.exact), (7, 6));
    assert!(lines[0].starts_with("64X64: 3X3 SAME 32>64 RELU: Reset"), "{}", lines[0]);
    assert!(e.resets >= 3);
}
