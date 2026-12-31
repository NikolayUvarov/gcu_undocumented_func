#![no_std]
#![no_main]
//! Test-only program (178-DRV-0172): the first client of the A733's NPU service (idl/npu.wit 2.0), run on the board in
//! `nnd`'s place (`data/link/nnd.elf`), as init lends the client to `nnd` alone (178-KRN-0470). It describes jobs of one
//! to four layers, lends their weights, inputs and outputs, and compares each output with the CPU's integer simulation;
//! it tries what the service must refuse of lent memory; and it says how long each call took beside the core's own time.
//! Then it looks at the service every five seconds, and once that has started anew it runs the first job again. It ends
//! each part with the hardware tests' marker line. Never packaged into the normal OS.
extern crate alloc;
use alloc::vec::Vec;
use mind::abi::*;
use mind::idl::npu::{self, Error, Layer, Quant, Run, Sizes};
use mind::ipc::{self, Endpoint};
use mind::nodes::SLOT_NPU;
use mind::mem::Pages;
#[path = "../../../a733_npu/src/fe.rs"]
#[allow(dead_code)]
mod fe;
#[path = "../../../a733_npu/src/first.rs"]
#[allow(dead_code)]
mod first;
#[path = "../../../a733_npu/src/job.rs"]
#[allow(dead_code)]
mod job;
#[path = "../../../a733_npu/src/mmu.rs"]
#[allow(dead_code)]
mod mmu;
use first::{depthwise, shape, Shape};

const NPU: Endpoint = Endpoint(SLOT_NPU);
const RECEIVED: usize = 9;
const RUNS: usize = 5;
const PACE_MS: usize = 25; // logd keeps 64 records a second from a sender
const WAIT_MS: u32 = 200;
const START_US: u64 = 20_000_000;

const SAME: &[Shape] = &[shape("3X3 SAME 32>64 RELU", 64, 32, 64, 3, 1, true, true)];
const MOBILE: &[Shape] = &[depthwise("DEPTHWISE 3X3 THEN 1X1 64>64", 64, 64, 3, true), shape("", 64, 64, 64, 1, 1, false, true)];
const FOUR: &[Shape] = &[shape("FOUR LAYERS FROM 32X32X3 AT STRIDE 2", 32, 3, 16, 3, 2, true, true), depthwise("", 16, 16, 3, true), shape("", 16, 16, 32, 1, 1, false, true), shape("", 16, 32, 8, 3, 1, false, false)];
const JOBS: [&[Shape]; 3] = [SAME, MOBILE, FOUR];

macro_rules! say { ($($a:tt)*) => {{ mind::println!("[NPU CLIENT] {}", format_args!($($a)*)); let _ = mind::time::sleep(PACE_MS); }} }

fn us(since: u64) -> u64 { (mind::time::monotonic_ns() - since) / 1000 }

// Lends `pages` for one call, read only or to be written (a writable capability is copied with CAP_GRANT only), and takes
// them back.
fn lend<T>(pages: &Pages, writable: bool, call: impl FnOnce(usize) -> mind::Result<T>) -> mind::Result<T> {
    let root = pages.share()?;
    let result = ipc::mint(root, if writable { CAP_READ | CAP_WRITE | CAP_GRANT } else { CAP_READ }, 0, 0).and_then(call);
    let _ = ipc::revoke(root);
    let _ = ipc::drop_cap(root);
    result
}
fn pages(bytes: &[u8]) -> Option<Pages> { let mut p = Pages::new(bytes.len())?; p.as_mut_slice()[..bytes.len()].copy_from_slice(bytes); Some(p) }

fn weights(s: &Shape) -> Vec<u8> {
    let n = (s.out_ch * if s.depthwise { 1 } else { s.in_ch } * s.kernel * s.kernel) as usize;
    (0..n).map(|i| first::shape_weight(i, i / (n / s.out_ch as usize))).collect()
}
// A job as the interface takes it: its layers and its parameters (weights, then biases).
fn describe(layers: &[Shape]) -> (Vec<Layer>, Vec<u8>) {
    let q = |q: job::Quant| Quant { scale: q.scale.to_bits(), zero: q.zero };
    let mut out = Vec::new();
    let mut parameters = Vec::new();
    for (l, s) in layers.iter().enumerate() {
        let [input, weight, output] = first::shape_quant(l).map(q);
        out.push(Layer { width: s.side, height: s.side, in_channels: s.in_ch, out_channels: s.out_ch, kernel: s.kernel, stride: s.stride, pad: s.pad, relu: s.relu, depthwise: s.depthwise, input, weight, output });
        parameters.extend(weights(s));
    }
    for s in layers { for o in 0..s.out_ch as usize { parameters.extend(first::shape_bias(o).to_le_bytes()); } }
    (out, parameters)
}
fn image(s: &Shape) -> Vec<u8> { (0..(s.side * s.side * s.in_ch) as usize).map(first::shape_input).collect() }
// The job's output by the integer simulation, on the CPU.
fn simulated(layers: &[Shape]) -> Vec<u8> {
    let mut tensor = image(&layers[0]);
    for (l, s) in layers.iter().enumerate() {
        let (w, b) = (weights(s), (0..s.out_ch as usize).map(first::shape_bias).collect::<Vec<i32>>());
        let (q, side, out) = (first::shape_quant(l), s.side as usize, first::shape_out_side(s));
        let c = job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1, depthwise: s.depthwise, fc: false,
            input: q[0], weight: q[1], output: q[2], weights: &w, bias: &b };
        tensor = (0..s.out_ch as usize * out * out).map(|i| first::conv_sim(&c, s.stride as usize, &|z, y, x| tensor[(z * side + y) * side + x], i / (out * out), i / out % out, i % out, false, first::Rounding::HalfEven)).collect();
    }
    tensor
}

// The times of one job's calls, microseconds: the fastest of its runs.
#[derive(Clone, Copy)]
struct Times { submit: u64, core: u32, wait: u64, read: u64, whole: u64 }

// One job through the interface, RUNS times; whether every output of the last run is the simulation's.
fn run(layers: &[Shape]) -> Result<bool, &'static str> {
    let name = layers[0].name;
    let (described, parameters) = describe(layers);
    let start = mind::time::monotonic_ns();
    let sizes: Sizes = match npu::describe(NPU, &described) { Ok(Ok(s)) => s, other => { say!("{}: DESCRIBE {:?}", name, other); return Err("DESCRIBE") } };
    let described_us = us(start);
    let input = image(&layers[0]);
    if (sizes.parameters as usize, sizes.input as usize) != (parameters.len(), input.len()) { say!("{}: {:?}, NOT {} AND {}", name, sizes, parameters.len(), input.len()); return Err("SIZES"); }
    let (Some(weights), Some(input), Some(mut output)) = (pages(&parameters), pages(&input), Pages::new(sizes.output as usize)) else { return Err("NO MEMORY") };
    let start = mind::time::monotonic_ns();
    match lend(&weights, false, |cap| npu::load(NPU, sizes.parameters, cap)) { Ok(Ok(())) => {} other => { say!("{}: LOAD {:?}", name, other); return Err("LOAD") } }
    let loaded_us = us(start);
    let mut best: Option<Times> = None;
    for _ in 0..RUNS {
        output.as_mut_slice().fill(0);
        let whole = mind::time::monotonic_ns();
        let run = match lend(&input, false, |cap| npu::submit(NPU, sizes.input, cap)) { Ok(Ok(r)) => r, other => { say!("{}: SUBMIT {:?}", name, other); return Err("SUBMIT") } };
        let (submit, start) = (us(whole), mind::time::monotonic_ns());
        let ended: Run = match npu::wait(NPU, run, WAIT_MS) { Ok(Ok(r)) => r, other => { say!("{}: WAIT {:?}", name, other); return Err("WAIT") } };
        let (wait, start) = (us(start), mind::time::monotonic_ns());
        match lend(&output, true, |cap| npu::read(NPU, run, 0, sizes.output, cap)) { Ok(Ok(n)) if n == sizes.output && n == ended.bytes => {} other => { say!("{}: READ {:?}", name, other); return Err("READ") } }
        let t = Times { submit, core: ended.micros, wait, read: us(start), whole: us(whole) };
        if best.is_none_or(|b| t.whole < b.whole) { best = Some(t); }
    }
    let want = simulated(layers);
    let exact = output.as_slice()[..want.len()].iter().zip(&want).filter(|(a, b)| a == b).count();
    let passed = exact == want.len() && want.len() == sizes.output as usize;
    say!("{}: EXACT {}/{}: {}", name, exact, want.len(), if passed { "PASS" } else { "FAIL" });
    if let Some(t) = best {
        say!("{}: DESCRIBE {} US, LOAD OF {} BYTES {} US; THE FASTEST OF {} RUNS {} US: SUBMIT OF {} BYTES {}, WAIT {} (THE CORE {}), READ OF {} BYTES {}", name, described_us, sizes.parameters, loaded_us, RUNS,
            t.whole, sizes.input, t.submit, t.wait, t.core, sizes.output, t.read);
    }
    Ok(passed)
}

// What the service must refuse of lent memory, by name; how many of how many it did.
fn refusals() -> (u32, u32) {
    let (mut right, mut tried) = (0, 0);
    let mut expect = |what: &str, got: mind::Result<Result<u32, Error>>, want: Error| {
        tried += 1;
        if matches!(got, Ok(Err(e)) if e == want) { right += 1; } else { say!("REFUSAL OF {}: {:?}, NOT {:?}", what, got, want); }
    };
    let (described, parameters) = describe(FOUR);
    let (Some(weights), Some(input), Some(page), Some(large)) = (pages(&parameters), pages(&image(&FOUR[0])), Pages::new(4096), Pages::new((1 << 20) + 4096)) else { return (0, 1) };
    let (p, i) = (parameters.len() as u32, 32 * 32 * 3);
    let load = |bytes, from: &Pages| lend(from, false, |cap| npu::load(NPU, bytes, cap)).map(|r| r.map(|()| 0));
    let submit = |bytes, from: &Pages| lend(from, false, |cap| npu::submit(NPU, bytes, cap));
    let mut unchained = described.clone();
    unchained[1].width = 8;
    expect("LAYERS THAT DO NOT CHAIN", npu::describe(NPU, &unchained).map(|r| r.map(|s| s.output)), Error::Malformed);
    expect("A LOAD BEFORE A DESCRIPTION", load(p, &weights), Error::NotFound);
    let _ = npu::describe(NPU, &described);
    expect("A SUBMIT BEFORE A LOAD", submit(i, &input), Error::NotFound);
    expect("PARAMETERS A BYTE SHORT", load(p - 1, &weights), Error::Malformed);
    expect("MORE THAN THE MEMORY LENT", load(p + 4096, &page), Error::Malformed);
    expect("NO BYTES", load(0, &weights), Error::Malformed);
    expect("MEMORY OVER 1 MIB", load(p, &large), Error::Malformed);
    let loaded = load(p, &weights);
    if !matches!(loaded, Ok(Ok(_))) { say!("LOAD FOR THE REFUSALS: {:?}", loaded); }
    expect("AN INPUT A BYTE LONG", submit(i + 1, &input), Error::Malformed);
    let run = match submit(i, &input) { Ok(Ok(r)) => r, other => { say!("SUBMIT FOR THE REFUSALS: {:?}", other); 0 } };
    let _ = npu::wait(NPU, run, WAIT_MS);
    let read = |writable, run, offset, capacity| lend(&page, writable, |cap| npu::read(NPU, run, offset, capacity, cap));
    expect("AN OUTPUT LENT TO READ ONLY", read(false, run, 0, 1000), Error::Malformed);
    expect("AN OFFSET AT THE END", read(true, run, 14 * 14 * 8, 1000), Error::Malformed);
    expect("ANOTHER RUN'S OUTPUT", read(true, run + 1, 0, 1000), Error::NotFound);
    tried += 1;
    let rest = read(true, run, 14 * 14 * 8 - 100, 1000);
    if matches!(rest, Ok(Ok(100))) { right += 1; } else { say!("THE OUTPUT'S LAST 100 BYTES: {:?}", rest); }
    (right, tried)
}

fn marker(what: &str) { let _ = mind::time::sleep(3000); mind::println!("*** NPU CLIENT {} Complete. Data collected ***", what); }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    // init may start this program before the service: until then the client's calls answer `Peer`.
    let start = mind::time::monotonic_ns();
    let mut status = npu::status(NPU);
    while status.is_err() && us(start) < START_US { let _ = mind::time::sleep(20); status = npu::status(NPU); }
    say!("THE SERVICE AFTER {} MS: {:?}", us(start) / 1000, status);
    let mut passed = 0;
    for job in JOBS { passed += matches!(run(job), Ok(true)) as usize; }
    let (right, tried) = refusals();
    // A run nobody waits for: the next job is served all the same.
    let (described, parameters) = describe(SAME);
    let left = npu::describe(NPU, &described).is_ok() && pages(&parameters).zip(pages(&image(&SAME[0]))).is_some_and(|(w, i)|
        matches!(lend(&w, false, |cap| npu::load(NPU, parameters.len() as u32, cap)), Ok(Ok(()))) && matches!(lend(&i, false, |cap| npu::submit(NPU, 64 * 64 * 32, cap)), Ok(Ok(_))));
    let _ = mind::time::sleep(20);
    let after = left && matches!(run(FOUR), Ok(true));
    say!("TEST {}: JOBS {}/{}, REFUSED AS WRITTEN {}/{}, AFTER A RUN NOBODY WAITED FOR {}", if passed == JOBS.len() && right == tried && after { "COMPLETE" } else { "INCOMPLETE" }, passed, JOBS.len(), right, tried, if after { "PASS" } else { "FAIL" });
    marker("TEST");
    // The service started anew counts its runs from none; the client's endpoint is the same.
    let mut runs = 0;
    loop {
        if let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED, 5000) { if request.is_call { let _ = mind::idl::wire::reject(mind::idl::wire::Reject::Invalid); } continue; }
        match npu::status(NPU) {
            Ok(s) if s.runs < runs => { let again = run(SAME); say!("THE SERVICE STARTED ANEW, THE FIRST JOB AGAIN: {:?}", again); marker("AFTER A RESTART"); runs = npu::status(NPU).map_or(0, |s| s.runs); }
            Ok(s) => runs = s.runs,
            Err(_) => {}
        }
    }
}
