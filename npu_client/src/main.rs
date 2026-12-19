#![no_std]
#![no_main]
// A test client of idl/npu.wit 1.0, the draft under review (178-DRV-0154; bench only): it loads the affine job of
// 2026-12-10 into a733_npu through the interface, runs it on the quantized points, reads the output and checks it
// against the integer simulation and float64, then tries two errors. init lends it the service's endpoint in SLOT_DEV0.
use mind::abi::{BootInfo, SLOT_DEV0};
use mind::idl::codec::List;
use mind::idl::npu;
use mind::ipc::Endpoint;
#[allow(dead_code)]
#[path = "../../a733_npu/src/fe.rs"]
mod fe;
#[allow(dead_code)]
#[path = "../../a733_npu/src/job.rs"]
mod job;

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let ep = Endpoint(SLOT_DEV0);
    let result = check(ep);
    mind::println!("[NPU_CLIENT] {}", result.unwrap_or("NO ANSWER FROM THE SERVICE"));
    loop { let _ = mind::time::sleep(60_000); }
}

fn check(ep: Endpoint) -> Option<&'static str> {
    let a = job::affine();
    let c = a.conv();
    let q = |q: job::Quant| npu::Quant { scale: q.scale.to_bits(), zero: q.zero };
    let layer = npu::Layer { width: job::SIDE, height: job::SIDE, in_channels: 3, out_channels: 3, kernel: 1, stride: 1, pad: false, relu: false,
        input: q(c.input), weight: q(c.weight), output: q(c.output) };
    let mut params = [0u8; 9 + 12];
    params[..9].copy_from_slice(&a.weights);
    for (o, b) in a.bias.iter().enumerate() { params[9 + 4 * o..13 + 4 * o].copy_from_slice(&b.to_le_bytes()); }
    // The seventh board run's first call failed when the service began to serve: each call's error is logged.
    // The eighth run's first call, queued from 6 s while the service ran its check, failed with Peer: wait until the
    // check is surely over, then try up to five times a second apart, logging each error.
    let _ = mind::time::sleep(8000);
    let mut status = None;
    for attempt in 1..=5 {
        match npu::status(ep) { Ok(s) => { status = Some(s); break } Err(e) => { mind::println!("[NPU_CLIENT] STATUS CALL {}: {:?}", attempt, e); let _ = mind::time::sleep(1000); } }
    }
    let status = status?;
    mind::println!("[NPU_CLIENT] STATUS: MODEL {:#x} CUSTOMER {:#x}, LOADED {}, RUNS {}, RESETS {}, QUARANTINED {}, DEADLINE {} MS", status.model, status.customer, status.loaded, status.runs, status.resets, status.quarantined, status.deadline_ms);
    let loaded = npu::load(ep, &npu::Job { layers: List::from_slice(&[layer])?, parameters: List::from_slice(&params)? }).ok()?;
    mind::println!("[NPU_CLIENT] LOAD: {:?}", loaded);
    if loaded.is_err() { return Some("LOAD REFUSED: FAIL"); }
    // The quantized points, planar: the input the first job reads.
    let plane = job::POINTS;
    let mut input = [0u8; 3 * job::POINTS];
    for (i, p) in job::points().enumerate() { for k in 0..3 { input[k * plane + i] = job::quantize(p[k], c.input); } }
    let run = match npu::submit(ep, &input).ok()? { Ok(r) => r, Err(e) => { mind::println!("[NPU_CLIENT] SUBMIT: {:?}", e); return Some("SUBMIT REFUSED: FAIL") } };
    let done = npu::wait(ep, run, 100).ok()?;
    mind::println!("[NPU_CLIENT] RUN {}: {:?}", run, done);
    let Ok(r) = done else { return Some("RUN NOT DONE: FAIL") };
    let out = match npu::read(ep, run, 0).ok()? { Ok(o) => o, Err(e) => { mind::println!("[NPU_CLIENT] READ: {:?}", e); return Some("READ REFUSED: FAIL") } };
    let out = out.as_slice();
    let (mut exact, mut to_f64) = (0usize, 0.0f64);
    for (i, p) in job::points().enumerate() {
        let f = job::reference(p);
        for k in 0..3 {
            let x: [i64; 3] = core::array::from_fn(|j| input[j * plane + i] as i64 - c.input.zero as i64);
            let acc: i64 = (0..3).map(|j| x[j] * (c.weights[3 * k + j] as i64 - c.weight.zero as i64)).sum::<i64>() + c.bias[k] as i64;
            let sim = (job::round_half_even(acc as f64 * c.conv_scale() as f64) + c.output.zero as f64).clamp(0.0, 255.0) as u8;
            let got = out.get(k * plane + i).copied().unwrap_or(0);
            exact += (got == sim) as usize;
            to_f64 = to_f64.max((job::dequantize(got, c.output) - f[k]).abs());
        }
    }
    let pass = out.len() == 3 * plane && exact == 3 * plane && to_f64 <= 0.039;
    mind::println!("[NPU_CLIENT] THROUGH mind:npu 1.0: {} US, READ {} BYTES; EXACT {}/{}, MAX |NPU-FLOAT64| {:.5}", r.micros, out.len(), exact, 3 * plane, to_f64);
    // Two errors: a run that does not exist, an input of the wrong size.
    let missing = npu::wait(ep, run.wrapping_add(7), 10).ok()?;
    let short = npu::submit(ep, &input[..10]).ok()?;
    mind::println!("[NPU_CLIENT] ERRORS: WAIT ON ANOTHER RUN {:?}, A SHORT INPUT {:?}", missing, short);
    let errors = missing == Err(npu::Error::NotFound) && short == Err(npu::Error::Malformed);
    Some(if pass && errors { "TEST COMPLETE: PASS" } else { "TEST INCOMPLETE: FAIL" })
}
