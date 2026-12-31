#![no_std]
#![no_main]
//! Test-only program (178-DRV-0172, 178-DRV-0183): the first client of the A733's NPU service (idl/npu.wit 3.0), run on
//! the board in `nnd`'s place (`data/link/nnd.elf`), as init lends the client to `nnd` alone (178-KRN-0470). It describes
//! jobs of one to four layers, lends their weights, inputs and outputs, and compares each output with the CPU's integer
//! simulation; then a whole trained network (net.rs: tflite-micro's person detection model), every layer's output against
//! the CPU's, its answers against TFLite's, and both times. It tries what the service must refuse; it looks at the service
//! every five seconds, and once that has started anew it runs the first job again. It ends each part with the hardware
//! tests' marker line. Never packaged into the normal OS.
//! With the feature `pictures`, built where `NPU_NET_IMAGES` and `NPU_NET_LOGITS` name such files, it asks the network about
//! those pictures too (raw 96 x 96 grey, and what tests/data/person_detect/logits.py wrote for them).
extern crate alloc;
use alloc::vec::Vec;
use mind::abi::*;
use mind::idl::npu::{self, Error, Layer, Quant, Sizes};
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
mod net;
mod tflite;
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
static MODEL: &[u8] = include_bytes!("../../data/person_detect/person_detect.tflite");
#[cfg(feature = "pictures")]
static IMAGES: (&[u8], &[u8]) = (include_bytes!(env!("NPU_NET_IMAGES")), include_bytes!(env!("NPU_NET_LOGITS")));
#[cfg(not(feature = "pictures"))]
static IMAGES: (&[u8], &[u8]) = (&[], &[]);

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
fn quant(q: job::Quant) -> Quant { Quant { scale: q.scale.to_bits(), zero: q.zero } }
// A job as the interface takes it: its layers, each on the output of the one before, their tensors one after another, and
// its parameters (each layer's weights, whole words of them here, then its biases).
fn describe(layers: &[Shape]) -> (Vec<Layer>, Vec<u8>) {
    let (mut out, mut parameters, mut at) = (Vec::new(), Vec::new(), 0);
    for (l, s) in layers.iter().enumerate() {
        let [input, weight, output] = first::shape_quant(s, l).map(quant);
        let next = (at + s.side * s.side * s.in_ch).next_multiple_of(64);
        out.push(Layer { width: s.side, height: s.side, in_channels: s.in_ch, out_channels: s.out_ch, kernel: s.kernel, stride: s.stride, pad: s.pad, relu: s.relu, depthwise: s.depthwise, wide: false, input_at: at, output_at: next, input, weight, output });
        at = next;
        parameters.extend(weights(s));
        for o in 0..s.out_ch as usize { parameters.extend(first::shape_layer_bias(s, o).to_le_bytes()); }
    }
    (out, parameters)
}
fn image(s: &Shape) -> Vec<u8> { (0..(s.side * s.side * s.in_ch) as usize).map(first::shape_input).collect() }
// The job's output by the integer simulation, on the CPU.
fn simulated(layers: &[Shape]) -> Vec<u8> {
    let mut tensor = image(&layers[0]);
    for (l, s) in layers.iter().enumerate() {
        let (w, b) = (weights(s), (0..s.out_ch as usize).map(first::shape_bias).collect::<Vec<i32>>());
        let (q, side, out) = (first::shape_quant(s, l), s.side as usize, first::shape_out_side(s));
        let c = job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, stride: s.stride, depthwise: s.depthwise, fc: false,
            input: q[0], weight: q[1], output: q[2], weights: job::Weights::Bits8(&w), bias: &b };
        tensor = (0..s.out_ch as usize * out * out).map(|i| first::conv_sim(&c, &|z, y, x| tensor[(z * side + y) * side + x], i / (out * out), i / out % out, i % out, false, first::Rounding::HalfEven)).collect();
    }
    tensor
}

// The times of one run's calls, microseconds.
#[derive(Clone, Copy)]
struct Times { submit: u64, core: u32, wait: u64, read: u64, whole: u64 }

// A job described and loaded, its input and room for what is read of its arena.
struct Job { sizes: Sizes, input: Pages, output: Pages, from: u32, bytes: u32, described_us: u64, loaded_us: u64 }
impl Job {
    // `from` and `bytes`: the part of the arena each run reads.
    fn new(name: &str, layers: &[Layer], parameters: &[u8], input: &[u8], from: u32, bytes: u32) -> Result<Job, &'static str> {
        let start = mind::time::monotonic_ns();
        let sizes = match npu::describe(NPU, layers) { Ok(Ok(s)) => s, other => { say!("{}: DESCRIBE {:?}", name, other); return Err("DESCRIBE") } };
        let described_us = us(start);
        if (sizes.parameters as usize, sizes.input as usize) != (parameters.len(), input.len()) { say!("{}: {:?}, NOT {} AND {}", name, sizes, parameters.len(), input.len()); return Err("SIZES"); }
        let (Some(weights), Some(input), Some(output)) = (pages(parameters), pages(input), Pages::new(bytes as usize)) else { return Err("NO MEMORY") };
        let start = mind::time::monotonic_ns();
        match lend(&weights, false, |cap| npu::load(NPU, sizes.parameters, cap)) { Ok(Ok(())) => {} other => { say!("{}: LOAD {:?}", name, other); return Err("LOAD") } }
        Ok(Job { sizes, input, output, from, bytes, described_us, loaded_us: us(start) })
    }
    fn run(&mut self, name: &str) -> Result<Times, &'static str> {
        self.output.as_mut_slice().fill(0);
        let whole = mind::time::monotonic_ns();
        let run = match lend(&self.input, false, |cap| npu::submit(NPU, self.sizes.input, cap)) { Ok(Ok(r)) => r, other => { say!("{}: SUBMIT {:?}", name, other); return Err("SUBMIT") } };
        let (submit, start) = (us(whole), mind::time::monotonic_ns());
        let core = match npu::wait(NPU, run, WAIT_MS) { Ok(Ok(us)) => us, other => { say!("{}: WAIT {:?}", name, other); return Err("WAIT") } };
        let (wait, start) = (us(start), mind::time::monotonic_ns());
        match lend(&self.output, true, |cap| npu::read(NPU, run, self.from, self.bytes, cap)) { Ok(Ok(n)) if n == self.bytes => {} other => { say!("{}: READ {:?}", name, other); return Err("READ") } }
        Ok(Times { submit, core, wait, read: us(start), whole: us(whole) })
    }
    // The fastest of RUNS runs.
    fn fastest(&mut self, name: &str) -> Result<Times, &'static str> {
        let mut best = self.run(name)?;
        for _ in 1..RUNS { let t = self.run(name)?; if t.whole < best.whole { best = t; } }
        say!("{}: DESCRIBE {} US, LOAD OF {} BYTES {} US", name, self.described_us, self.sizes.parameters, self.loaded_us);
        say!("{}: THE FASTEST OF {} RUNS {} US: SUBMIT OF {} BYTES {}, WAIT {} (THE CORE {}), READ OF {} BYTES {}", name, RUNS, best.whole, self.sizes.input, best.submit, best.wait, best.core, self.bytes, best.read);
        Ok(best)
    }
}
fn equal(got: &[u8], want: &[u8]) -> usize { got.iter().zip(want).filter(|(a, b)| a == b).count() }

// One job through the interface; whether every output of the last run is the simulation's.
fn run(layers: &[Shape]) -> Result<bool, &'static str> {
    let name = layers[0].name;
    let (described, parameters) = describe(layers);
    let want = simulated(layers);
    let mut job = Job::new(name, &described, &parameters, &image(&layers[0]), described[layers.len() - 1].output_at, want.len() as u32)?;
    job.fastest(name)?;
    let exact = equal(&job.output.as_slice()[..want.len()], &want);
    let passed = exact == want.len() && want.len() == job.sizes.output as usize;
    say!("{}: EXACT {}/{}: {}", name, exact, want.len(), if passed { "PASS" } else { "FAIL" });
    Ok(passed)
}

fn network_layers(net: &net::Net) -> Vec<Layer> {
    net.layers.iter().map(|l| Layer { width: l.width, height: l.height, in_channels: l.in_ch, out_channels: l.out_ch, kernel: l.kernel, stride: l.stride, pad: l.pad, relu: l.relu, depthwise: l.depthwise, wide: true,
        input_at: l.input_at, output_at: l.output_at, input: quant(l.input), weight: quant(l.weight), output: quant(l.output) }).collect()
}
fn converted(reuse: bool) -> Result<net::Net, &'static str> {
    net::Net::convert(&tflite::Model::read(MODEL).ok_or("NOT A MODEL")?, reuse).map_err(|r| { say!("THE MODEL'S OPERATOR {}: {}", r.op, r.why); "NOT CONVERTED" })
}

// The trained network: every layer against the CPU's, its answers against TFLite's, each layer alone, then its times.
fn network() -> Result<bool, &'static str> {
    const NAME: &str = "PERSON DETECTION";
    let start = mind::time::monotonic_ns();
    let net = converted(false)?;
    say!("{}: {} LAYERS CONVERTED IN {} US, {} K MULTIPLICATIONS, AN ARENA OF {} BYTES", NAME, net.layers.len(), us(start), net.layers.iter().map(|l| l.multiplications()).sum::<u64>() / 1000, net.arena);
    let (parameters, last) = (net.parameters(), net.layers.len() - 1);
    // Every tensor kept: the arena read whole, each layer's part of it compared.
    let mut passed = true;
    let end = net.layers[last].output_at + net.layers[last].out_bytes();
    let mut kept = Job::new(NAME, &network_layers(&net), &parameters, &net::picture(0), 0, end)?;
    for n in 0..net::PICTURES {
        let picture = net::picture(n);
        kept.input.as_mut_slice()[..picture.len()].copy_from_slice(&picture);
        kept.run(NAME)?;
        let arena = kept.output.as_slice();
        let (mut exact, mut bytes, mut layers) = (0, 0, 0);
        let made = net.run(&picture, |l, want| {
            let e = equal(&arena[net.layers[l].output_at as usize..][..want.len()], want);
            if e == want.len() { layers += 1; } else if layers == l { say!("PICTURE {}, LAYER {}: EXACT {}/{}", n, l, e, want.len()); }
            (exact, bytes) = (exact + e, bytes + want.len());
        });
        let (logits, scores) = net.tail.run(&arena[net.layers[last].output_at as usize..][..made.len()]);
        let want = net::PICTURE_LOGITS[n];
        let right = layers == net.layers.len() && (logits[1] > logits[0]) == (want[1] > want[0]);
        passed &= right;
        say!("PICTURE {}: LAYERS EXACT {}/{}, BYTES {}/{}; ANSWER {:?}, TFLITE'S {:?}, SCORES {:?}: {}", n, layers, net.layers.len(), exact, bytes, logits, want, scores, if right { "PASS" } else { "FAIL" });
    }
    kept.fastest("THE NETWORK, EVERY TENSOR KEPT")?;
    // Each layer as a job of its own, on what the layer before gave.
    let (described, mut from, mut sums, mut to) = (network_layers(&net), net::picture(0), Vec::new(), Vec::new());
    let (mut core_us, mut cpu_us) = (0, 0);
    for (l, layer) in net.layers.iter().enumerate() {
        let one = Layer { input_at: 0, output_at: layer.in_bytes().next_multiple_of(64), ..described[l] };
        let mut parameters = Vec::new();
        layer.parameters(&mut parameters);
        let mut job = Job::new("ONE LAYER", &[one], &parameters, &from, one.output_at, layer.out_bytes())?;
        let mut best = job.run("ONE LAYER")?.core;
        for _ in 1..RUNS { best = best.min(job.run("ONE LAYER")?.core); }
        let start = mind::time::monotonic_ns();
        layer.run(&from, &mut sums, &mut to);
        let cpu = us(start);
        let exact = equal(&job.output.as_slice()[..to.len()], &to);
        passed &= exact == to.len();
        (core_us, cpu_us) = (core_us + best as u64, cpu_us + cpu);
        say!("LAYER {}: {}X{}X{} > {} {}X{} STRIDE {}{}: THE CORE {} US, THE CPU {}; EXACT {}/{}", l, layer.width, layer.height, layer.in_ch, layer.out_ch, layer.kernel, layer.kernel, layer.stride, if layer.depthwise { " DEPTHWISE" } else { "" }, best, cpu, exact, to.len());
        core::mem::swap(&mut from, &mut to);
    }
    say!("THE LAYERS ONE BY ONE: THE CORE {} US, THE CPU {}", core_us, cpu_us);
    // The tensors in turn at the arena's two ends, as a client that only wants the answer runs it.
    let small = converted(true)?;
    let picture = net::picture(0);
    let out = &small.layers[last];
    let mut job = Job::new(NAME, &network_layers(&small), &parameters, &picture, out.output_at, out.out_bytes())?;
    let times = job.fastest("THE NETWORK, TENSORS IN TURN")?;
    let mut cpu = u64::MAX;
    let mut made = Vec::new();
    for _ in 0..RUNS { let start = mind::time::monotonic_ns(); made = small.run(&picture, |_, _| {}); cpu = cpu.min(us(start)); }
    let start = mind::time::monotonic_ns();
    let (logits, _) = small.tail.run(&job.output.as_slice()[..made.len()]);
    let tail = us(start);
    let same = equal(&job.output.as_slice()[..made.len()], &made) == made.len();
    passed &= same;
    say!("THE NETWORK, AN ARENA OF {} BYTES: ANSWER {:?}, OUTPUT {}", small.arena, logits, if same { "EXACT" } else { "WRONG" });
    say!("THE NETWORK: THE NPU {} US WITH ITS COPIES ({} THE CORE), THE CPU {} US; THE LAST LAYERS ON THE CPU {} US", times.whole, times.core, cpu, tail);
    // The pictures of a bench build: the class and the distance from TFLite's answer, and the output against the CPU's.
    let (mut count, mut exact, mut agree, mut sum, mut most) = (0, 0, 0, 0, 0);
    for (picture, want) in IMAGES.0.chunks_exact(96 * 96).zip(IMAGES.1.chunks_exact(4)) {
        job.input.as_mut_slice()[..picture.len()].copy_from_slice(picture);
        job.run(NAME)?;
        let output = &job.output.as_slice()[..made.len()];
        exact += (equal(output, &small.run(picture, |_, _| {})) == made.len()) as u32;
        let (logits, _) = small.tail.run(output);
        agree += ((logits[1] > logits[0]) == (want[1] as i8 > want[0] as i8)) as u32;
        for (a, b) in logits.iter().zip(want) { let d = (*a as i32 - *b as i8 as i32).abs(); sum += d; most = most.max(d); }
        count += 1;
    }
    if count > 0 {
        passed &= exact == count;
        say!("{} PICTURES: OUTPUT EXACT {}, TFLITE'S CLASS {}, MEAN DIFFERENCE {} HUNDREDTHS OF A STEP, MOST {}", count, exact, agree, sum as u32 * 50 / count, most);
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
    let described_as = |change: &dyn Fn(&mut Layer)| { let mut d = described.clone(); change(&mut d[1]); npu::describe(NPU, &d).map(|r| r.map(|s| s.output)) };
    expect("AN OUTPUT OVER ITS OWN INPUT", described_as(&|l| l.output_at = l.input_at), Error::Malformed);
    expect("A TENSOR OFF A LINE", described_as(&|l| l.output_at += 32), Error::Malformed);
    expect("A STRIDE OF 3", described_as(&|l| l.stride = 3), Error::Malformed);
    expect("A TENSOR PAST THE POOL", described_as(&|l| l.output_at = 1 << 20), Error::TooLarge);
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
    let end = described[3].output_at + 14 * 14 * 8;
    expect("AN OFFSET AT THE END", read(true, run, end, 1000), Error::Malformed);
    expect("ANOTHER RUN'S OUTPUT", read(true, run + 1, 0, 1000), Error::NotFound);
    tried += 1;
    let rest = read(true, run, end - 100, 1000);
    if matches!(rest, Ok(Ok(100))) { right += 1; } else { say!("THE ARENA'S LAST 100 BYTES: {:?}", rest); }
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
    let network = match network() { Ok(p) => p, Err(e) => { say!("THE NETWORK: {}", e); false } };
    let (right, tried) = refusals();
    // A run nobody waits for: the next job is served all the same.
    let (described, parameters) = describe(SAME);
    let left = npu::describe(NPU, &described).is_ok() && pages(&parameters).zip(pages(&image(&SAME[0]))).is_some_and(|(w, i)|
        matches!(lend(&w, false, |cap| npu::load(NPU, parameters.len() as u32, cap)), Ok(Ok(()))) && matches!(lend(&i, false, |cap| npu::submit(NPU, 64 * 64 * 32, cap)), Ok(Ok(_))));
    let _ = mind::time::sleep(20);
    let after = left && matches!(run(FOUR), Ok(true));
    say!("TEST {}: JOBS {}/{}, THE NETWORK {}, REFUSED AS WRITTEN {}/{}, AFTER A RUN NOBODY WAITED FOR {}", if passed == JOBS.len() && network && right == tried && after { "COMPLETE" } else { "INCOMPLETE" }, passed, JOBS.len(), if network { "PASS" } else { "FAIL" }, right, tried, if after { "PASS" } else { "FAIL" });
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
