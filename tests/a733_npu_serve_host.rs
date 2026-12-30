//! The NPU service's client jobs (serve.rs, idl/npu.wit 1.0 draft) on the model core (178-DRV-0154): load, submit,
//! wait, read, and the errors, including a run reset at its deadline.
#![allow(dead_code)]
mod fe { include!("../a733_npu/src/fe.rs"); }
mod mmu { include!("../a733_npu/src/mmu.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
mod serve { include!("../a733_npu/src/serve.rs"); }
use std::collections::HashMap;

include!("a733_npu_model.rs");

// The board check's shapes as a client describes them: layers and parameters (weights, then biases as LE words).
fn client(layers: &[first::Shape]) -> (Vec<serve::Layer>, Vec<u8>) {
    let mut out = Vec::new();
    let mut weights = Vec::new();
    let mut biases = Vec::new();
    for (l, s) in layers.iter().enumerate() {
        out.push(serve::Layer { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, stride: s.stride, pad: s.pad, relu: s.relu, quant: first::shape_quant(l) });
        let n = (s.in_ch * s.out_ch * s.kernel * s.kernel) as usize;
        weights.extend((0..n).map(|i| first::shape_weight(i, i / (n / s.out_ch as usize))));
        for o in 0..s.out_ch as usize { biases.extend(first::shape_bias(o).to_le_bytes()); }
    }
    weights.extend(biases);
    (out, weights)
}
fn image(s: &first::Shape) -> Vec<u8> { (0..(s.side * s.side * s.in_ch) as usize).map(first::shape_input).collect() }

#[test]
fn a_client_loads_runs_waits_and_reads_two_layers() {
    let mut pool = vec![0u8; first::POOL_BYTES];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    let mut s = serve::Service::new(&mut e, pool.as_mut_ptr(), 0x4000_0000, Some(1));
    assert_eq!(s.status(), ([0x9000, 0x9202, 0x1000_003b], false));
    let (layers, params) = client(&first::TWO_LAYERS);
    assert_eq!(s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])), Err(serve::Error::NotFound));
    s.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params).unwrap();
    let run = s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])).unwrap();
    assert_eq!(s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])), Err(serve::Error::Busy));
    let r = s.wait(1, &mut e, run, 100).unwrap();
    assert_eq!(r.bytes, 16 * 16 * 16);
    assert_eq!(s.wait(1, &mut e, run, 100), Ok(r), "a finished run answers again");
    let mut out = vec![0u8; 8192];
    let n = s.read(1, pool.as_mut_ptr(), run, 0, &mut out).unwrap();
    assert_eq!(n, 4096);
    // The model ran the job the builder wrote; the first layer's output sits where the second read it.
    assert!(out[..n].iter().any(|&v| v != out[0]), "outputs vary");
    assert_eq!(&out[..n], &pool[first::SHAPE_OUTPUTS[1]..first::SHAPE_OUTPUTS[1] + n]);
    assert_eq!(s.read(1, pool.as_mut_ptr(), run, 4000, &mut out), Ok(96));
    assert_eq!(s.read(1, pool.as_mut_ptr(), run + 1, 0, &mut out), Err(serve::Error::NotFound));
    assert_eq!((s.runs, s.resets), (1, 0));
}

#[test]
fn a_stride_two_layer_is_reshuffled_by_the_service() {
    let mut pool = vec![0u8; first::POOL_BYTES];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    let mut s = serve::Service::new(&mut e, pool.as_mut_ptr(), 0x4000_0000, Some(1));
    let shape = first::SHAPES[5];
    assert_eq!(shape.stride, 2);
    let (layers, params) = client(&[shape]);
    s.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params).unwrap();
    let run = s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&shape)).unwrap();
    assert_eq!(s.wait(1, &mut e, run, 100).unwrap().bytes, 16 * 16 * 16);
}

#[test]
fn a_run_past_its_deadline_is_reset_and_gives_no_output() {
    let mut pool = vec![0u8; first::POOL_BYTES];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    let mut s = serve::Service::new(&mut e, pool.as_mut_ptr(), 0x4000_0000, Some(1));
    let (layers, params) = client(&first::TWO_LAYERS);
    s.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params).unwrap();
    e.never = true;
    let run = s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])).unwrap();
    assert_eq!(s.wait(1, &mut e, run, 10), Err(serve::Error::Pending), "a short wait leaves the run going");
    assert_eq!(s.wait(1, &mut e, run, 100), Err(serve::Error::Reset));
    assert_eq!(s.resets, 1);
    let mut out = vec![0u8; 16];
    assert_eq!(s.read(1, pool.as_mut_ptr(), run, 0, &mut out), Err(serve::Error::NotFound));
    // The core takes the next run.
    e.never = false;
    let run = s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])).unwrap();
    assert!(s.wait(1, &mut e, run, 100).is_ok());
}

#[test]
fn malformed_and_too_large_jobs_are_refused() {
    let mut pool = vec![0u8; first::POOL_BYTES];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    let mut s = serve::Service::new(&mut e, pool.as_mut_ptr(), 0x4000_0000, Some(1));
    let (layers, params) = client(&first::TWO_LAYERS);
    assert_eq!(s.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params[..params.len() - 1]), Err(serve::Error::Malformed), "parameters short");
    let mut unchained = layers.clone();
    unchained[1].in_ch = 8;
    assert_eq!(s.load(1, pool.as_mut_ptr(), 0x4000_0000, &unchained, &params), Err(serve::Error::Malformed), "layers that do not chain");
    let mut strided = layers.clone();
    strided[1].stride = 2;
    assert_eq!(s.load(1, pool.as_mut_ptr(), 0x4000_0000, &strided, &params), Err(serve::Error::Malformed), "stride 2 after the first layer");
    let big = [serve::Layer { width: 64, height: 64, ..layers[0] }];
    let n = (3 * 16 * 9 + 64) as usize;
    assert_eq!(s.load(1, pool.as_mut_ptr(), 0x4000_0000, &big, &params[..n]), Err(serve::Error::TooLarge), "a tensor past the pool");
    assert_eq!(s.status().1, false);
    // A refused load leaves no job: a submit finds none.
    assert_eq!(s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &[0u8; 768]), Err(serve::Error::NotFound));
    s.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params).unwrap();
    assert_eq!(s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &[0u8; 10]), Err(serve::Error::Malformed), "an input of the wrong size");
}

#[test]
fn a_pool_the_tables_cannot_describe_is_unavailable() {
    let mut pool = vec![0u8; first::POOL_BYTES];
    let base = 0x1_0000_0000 - first::POOL_NEEDED as u64; // the tables would lie above 4 GiB
    let mut e = Exec::new(pool.as_mut_ptr(), base);
    let mut s = serve::Service::new(&mut e, pool.as_mut_ptr(), base, Some(1));
    let (layers, params) = client(&first::TWO_LAYERS);
    s.load(1, pool.as_mut_ptr(), base, &layers, &params).unwrap();
    assert_eq!(s.submit(1, &mut e, pool.as_mut_ptr(), base, &image(&first::TWO_LAYERS[0])), Err(serve::Error::Unavailable));
    assert_eq!((e.starts, e.flushes), (0, 0));
}

#[test]
fn another_npu_is_unavailable() {
    let mut pool = vec![0u8; first::POOL_BYTES];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    e.identity[1] = 0x9003;
    let mut s = serve::Service::new(&mut e, pool.as_mut_ptr(), 0x4000_0000, Some(1));
    let (layers, params) = client(&first::TWO_LAYERS);
    s.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params).unwrap();
    assert_eq!(s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])), Err(serve::Error::Unavailable));
}

#[test]
fn only_the_served_badge_is_answered_and_runs_are_their_callers() {
    let mut pool = vec![0u8; first::POOL_BYTES];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    let mut s = serve::Service::new(&mut e, pool.as_mut_ptr(), 0x4000_0000, Some(1));
    let (layers, params) = client(&first::TWO_LAYERS);
    assert_eq!(s.load(2, pool.as_mut_ptr(), 0x4000_0000, &layers, &params), Err(serve::Error::Denied));
    s.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params).unwrap();
    assert_eq!(s.submit(2, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])), Err(serve::Error::Denied));
    let run = s.submit(1, &mut e, pool.as_mut_ptr(), 0x4000_0000, &image(&first::TWO_LAYERS[0])).unwrap();
    assert_eq!(s.wait(2, &mut e, run, 100), Err(serve::Error::Denied));
    let r = s.wait(1, &mut e, run, 100).unwrap();
    let mut out = vec![0u8; 8192];
    assert_eq!(s.read(2, pool.as_mut_ptr(), run, 0, &mut out), Err(serve::Error::Denied));
    assert_eq!(s.read(1, pool.as_mut_ptr(), run, r.bytes as usize, &mut out), Err(serve::Error::Malformed), "an offset at the end");
    // A service with no client refuses everything.
    let mut none = serve::Service::new(&mut e, pool.as_mut_ptr(), 0x4000_0000, None);
    assert_eq!(none.load(1, pool.as_mut_ptr(), 0x4000_0000, &layers, &params), Err(serve::Error::Denied));
    assert!(!s.quarantined());
}
