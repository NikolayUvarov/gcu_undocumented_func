//! The NPU service's client jobs (serve.rs, idl/npu.wit 2.0) on the model core (178-DRV-0154, 178-DRV-0172): describe,
//! load, submit, wait, read; layers of real size against the CPU's integer simulation; the errors, a run reset at its
//! deadline and a client that went without waiting among them; and which pages the core reaches for a job. The IPC and
//! the lent memory around it are main.rs's, not run here.
#![allow(dead_code)]
mod fe { include!("../a733_npu/src/fe.rs"); }
mod mmu { include!("../a733_npu/src/mmu.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
mod large { include!("../a733_npu/src/large.rs"); }
mod serve { include!("../a733_npu/src/serve.rs"); }
#[path = "../usb_host/src/words.rs"]
mod words;
use std::collections::HashMap;

include!("a733_npu_model.rs");
use first::{depthwise, shape, Shape};
use serve::Error;

const BASE: u64 = 0x40f8_0000; // the pool over a 16 MiB boundary
const SAME: Shape = shape("3X3 SAME 32>64 RELU", 64, 32, 64, 3, 1, true, true);
const MOBILE: [Shape; 2] = [depthwise("DEPTHWISE 3X3", 64, 64, 3, true), shape("THEN 1X1", 64, 64, 64, 1, 1, false, true)];
const FOUR: [Shape; 4] = [shape("3X3 STRIDE 2", 32, 3, 16, 3, 2, true, true), depthwise("DEPTHWISE 3X3", 16, 16, 3, true), shape("1X1", 16, 16, 32, 1, 1, false, true), shape("3X3 VALID", 16, 32, 8, 3, 1, false, false)];

// A job as a client describes it: layers and parameters (weights, then biases as LE words, layer after layer).
fn client(layers: &[Shape]) -> (Vec<serve::Layer>, Vec<u8>) {
    let (mut out, mut weights, mut biases) = (Vec::new(), Vec::new(), Vec::new());
    for (l, s) in layers.iter().enumerate() {
        out.push(serve::Layer { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, stride: s.stride, pad: s.pad, relu: s.relu, depthwise: s.depthwise, quant: first::shape_quant(l) });
        let n = (s.out_ch * if s.depthwise { 1 } else { s.in_ch } * s.kernel * s.kernel) as usize;
        weights.extend((0..n).map(|i| first::shape_weight(i, i / (n / s.out_ch as usize))));
        for o in 0..s.out_ch as usize { biases.extend(first::shape_bias(o).to_le_bytes()); }
    }
    weights.extend(biases);
    (out, weights)
}
fn image(s: &Shape) -> Vec<u8> { (0..(s.side * s.side * s.in_ch) as usize).map(first::shape_input).collect() }

// The job's output by the integer simulation, layer after layer.
fn simulated(layers: &[Shape]) -> Vec<u8> {
    let mut tensor = image(&layers[0]);
    for (l, s) in layers.iter().enumerate() {
        let (side, n) = (s.side as usize, (s.out_ch * if s.depthwise { 1 } else { s.in_ch } * s.kernel * s.kernel) as usize);
        let w: Vec<u8> = (0..n).map(|i| first::shape_weight(i, i / (n / s.out_ch as usize))).collect();
        let b: Vec<i32> = (0..s.out_ch as usize).map(first::shape_bias).collect();
        let q = first::shape_quant(l);
        let c = job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1, depthwise: s.depthwise, fc: false,
            input: q[0], weight: q[1], output: q[2], weights: &w, bias: &b };
        let out = first::shape_out_side(s);
        let next = (0..s.out_ch as usize * out * out).map(|i| first::conv_sim(&c, s.stride as usize, &|z, y, x| tensor[(z * side + y) * side + x], i / (out * out), i / out % out, i % out, false, first::Rounding::HalfEven)).collect();
        tensor = next;
    }
    tensor
}

// The service on the model core with a pool of its size, on a word, serving badge 1.
struct Bench { _memory: Vec<u64>, pool: *mut u8, base: u64, e: Exec, s: serve::Service<'static> }
fn bench_at(base: u64, jobs: &[&[Shape]], setup: impl FnOnce(&mut Exec)) -> Bench {
    let mut memory = vec![0xa5a5_a5a5_a5a5_a5a5u64; large::POOL_BYTES / 8];
    let pool = memory.as_mut_ptr().cast::<u8>();
    let mut e = Exec::new(pool, base);
    // The bench's own first: a short probe's stream begins as a long one's may.
    e.known.splice(0..0, known_shapes(jobs));
    e.size = large::POOL_BYTES as u64;
    setup(&mut e);
    let s = service(&mut e, pool, base, Some(1));
    Bench { _memory: memory, pool, base, e, s }
}
fn service(e: &mut Exec, pool: *mut u8, base: u64, client: Option<u64>) -> serve::Service<'static> {
    let buffers = serve::Buffers { parameters: Box::leak(vec![0u8; serve::MAX_PARAMETERS].into_boxed_slice()).try_into().unwrap(), lowered: Box::leak(vec![0u8; serve::LOWERED].into_boxed_slice()) };
    serve::Service::new(e, pool, base, client, buffers)
}
fn bench(jobs: &[&[Shape]]) -> Bench { bench_at(BASE, jobs, |_| {}) }
impl Bench {
    fn describe(&mut self, layers: &[serve::Layer]) -> Result<serve::Sizes, Error> { self.s.describe(1, &mut self.e, layers) }
    fn load(&mut self, parameters: &[u8]) -> Result<(), Error> { self.s.load(1, &mut self.e, self.pool, self.base, parameters) }
    fn submit(&mut self, input: &[u8]) -> Result<u32, Error> { self.s.submit(1, &mut self.e, self.pool, self.base, input) }
    fn wait(&mut self, run: u32, ms: u32) -> Result<serve::Run, Error> { self.s.wait(1, &mut self.e, run, ms) }
    fn read(&self, run: u32, offset: usize, out: &mut [u8]) -> Result<usize, Error> { self.s.read(1, self.pool, run, offset, out) }
    // The whole job, its output.
    fn run(&mut self, layers: &[Shape]) -> Vec<u8> {
        let (described, parameters) = client(layers);
        let sizes = self.describe(&described).unwrap();
        assert_eq!((sizes.parameters as usize, sizes.input as usize), (parameters.len(), image(&layers[0]).len()));
        self.load(&parameters).unwrap();
        let run = self.submit(&image(&layers[0])).unwrap();
        assert_eq!(self.wait(run, 100).unwrap().bytes, sizes.output);
        let mut out = vec![0u8; sizes.output as usize];
        assert_eq!(self.read(run, 0, &mut out), Ok(out.len()));
        out
    }
}

// The output is copied by loads of 32 bytes on their boundary, and by narrower ones before and after (178-DRV-0173).
#[test]
fn an_output_is_read_from_any_offset_and_no_further_than_asked() {
    let mut b = bench(&[&FOUR]);
    let want = b.run(&FOUR);
    assert_eq!(want, simulated(&FOUR));
    let run = b.submit(&image(&FOUR[0])).unwrap();
    b.wait(run, 100).unwrap();
    let mut out = vec![0u8; want.len() + 64];
    for offset in (0..70).chain(1000..1070).chain(want.len() - 70..want.len()) {
        for asked in [1, 31, 32, 33, 63, 64, 65, 1023, 1024, 1025, want.len()] {
            out.fill(0xA5);
            let n = asked.min(want.len() - offset);
            assert_eq!(b.read(run, offset, &mut out[..asked]), Ok(n), "{asked} bytes from {offset}");
            assert!(out[..n] == want[offset..offset + n] && out[n..].iter().all(|&v| v == 0xA5), "{asked} bytes from {offset}");
        }
    }
}

#[test]
fn a_client_describes_loads_runs_waits_and_reads_two_layers() {
    let mut b = bench(&[]);
    assert!(b.s.ready());
    assert_eq!(b.s.status(), ([0x9000, 0x9202, 0x1000_003b], false));
    let (layers, params) = client(&first::TWO_LAYERS);
    let input = image(&first::TWO_LAYERS[0]);
    assert_eq!(b.load(&params), Err(Error::NotFound), "nothing described");
    assert_eq!(b.describe(&layers), Ok(serve::Sizes { parameters: params.len() as u32, input: 768, output: 4096 }));
    assert_eq!(b.submit(&input), Err(Error::NotFound), "described, not loaded");
    b.load(&params).unwrap();
    assert!(b.s.status().1);
    let run = b.submit(&input).unwrap();
    assert_eq!(b.submit(&input), Err(Error::Busy));
    let r = b.wait(run, 100).unwrap();
    assert_eq!(r.bytes, 16 * 16 * 16);
    assert_eq!(b.wait(run, 100), Ok(r), "a finished run answers again");
    let mut out = vec![0u8; 8192];
    assert_eq!(b.read(run, 0, &mut out), Ok(4096));
    assert_eq!(out[..4096], simulated(&first::TWO_LAYERS));
    assert_eq!(out[4096..], [0u8; 4096], "nothing past the output");
    assert_eq!(b.read(run, 4000, &mut out), Ok(96));
    assert_eq!(b.read(run + 1, 0, &mut out), Err(Error::NotFound));
    assert_eq!((b.s.runs, b.s.resets), (1, 0));
}

#[test]
fn layers_of_real_size_are_exact() {
    let mut b = bench(&[&[SAME], &MOBILE]);
    for job in [&[SAME][..], &MOBILE] {
        let (got, want) = (b.run(job), simulated(job));
        assert_eq!(got.len(), 64 * 64 * 64);
        assert!(got == want, "{}: {} of {} differ", job[0].name, got.iter().zip(&want).filter(|(a, b)| a != b).count(), want.len());
    }
}

#[test]
fn four_layers_from_a_stride_two_one_are_exact_and_one_after_another() {
    let mut b = bench(&[&FOUR]);
    let got = b.run(&FOUR);
    assert_eq!(got.len(), 14 * 14 * 8);
    assert!(got == simulated(&FOUR));
    // Another job after it, and it again: nothing of the one stays for the other.
    assert!(b.run(&first::TWO_LAYERS) == simulated(&first::TWO_LAYERS));
    assert!(b.run(&FOUR) == simulated(&FOUR));
    assert_eq!((b.s.runs, b.e.starts), (3, 3));
}

#[test]
fn a_loaded_job_runs_again_and_does_not_follow_the_clients_memory() {
    let mut b = bench(&[&[SAME]]);
    let (layers, mut params) = client(&[SAME]);
    b.describe(&layers).unwrap();
    b.load(&params).unwrap();
    params.fill(0);
    let mut input = image(&SAME);
    for _ in 0..2 {
        let run = b.submit(&input).unwrap();
        b.wait(run, 100).unwrap();
        let mut out = vec![0u8; 64 * 64 * 64];
        b.read(run, 0, &mut out).unwrap();
        assert!(out == simulated(&[SAME]));
    }
    // An input changed after the submit is not the one that ran.
    let run = b.submit(&input).unwrap();
    input.fill(0);
    b.wait(run, 100).unwrap();
    let mut out = vec![0u8; 100];
    b.read(run, 1000, &mut out).unwrap();
    assert!(out[..] == simulated(&[SAME])[1000..1100]);
}

#[test]
fn the_core_reaches_the_loaded_jobs_pages_alone() {
    let mut b = bench(&[]);
    let all = |b: &Bench, write| (0..large::POOL_BYTES).step_by(mmu::PAGE).filter(|&at| { let r = b.e.translate(BASE + at as u64, write).is_some(); b.e.refused.set(None); r }).count();
    // Before a job: the page of the stream that flushes the translations.
    assert_eq!((all(&b, false), all(&b, true)), (1, 0));
    let (layers, params) = client(&first::TWO_LAYERS);
    b.describe(&layers).unwrap();
    b.load(&params).unwrap();
    // Commands, descriptors, two layers' coefficients (4 pages: 0x2000 to 0x6000 at most), the input; one page an output.
    let (read, written) = (all(&b, false), all(&b, true));
    assert_eq!(written, 2);
    assert!((6..=10).contains(&read), "{read}");
    assert!(b.e.translate(BASE, true).is_none(), "the commands are not the core's to write");
    b.e.refused.set(None);
    // Another job's pages: not the first one's too.
    let (layers, params) = client(&first::SHAPES[..1]);
    b.describe(&layers).unwrap();
    b.load(&params).unwrap();
    assert_eq!(all(&b, true), 1);
}

#[test]
fn a_run_past_its_deadline_is_reset_and_gives_no_output() {
    let mut b = bench(&[]);
    let (layers, params) = client(&first::TWO_LAYERS);
    let input = image(&first::TWO_LAYERS[0]);
    b.describe(&layers).unwrap();
    b.load(&params).unwrap();
    b.e.never = true;
    let run = b.submit(&input).unwrap();
    assert_eq!(b.wait(run, 10), Err(Error::Pending), "a short wait leaves the run going");
    assert_eq!(b.wait(run, 100), Err(Error::Reset));
    assert_eq!(b.s.resets, 1);
    assert_eq!(b.read(run, 0, &mut [0u8; 16]), Err(Error::NotFound));
    // The core takes the next run of the job still loaded.
    b.e.never = false;
    let run = b.submit(&input).unwrap();
    assert!(b.wait(run, 100).is_ok());
}

#[test]
fn a_client_that_went_without_waiting_leaves_the_service_to_the_next() {
    let mut b = bench(&[]);
    let (layers, params) = client(&first::TWO_LAYERS);
    let input = image(&first::TWO_LAYERS[0]);
    // A run that ends: the next client's first call finds it over.
    b.describe(&layers).unwrap();
    b.load(&params).unwrap();
    b.submit(&input).unwrap();
    assert_eq!(b.describe(&layers), Err(Error::Busy), "still running");
    let mut tries = 0;
    while b.describe(&layers) == Err(Error::Busy) { tries += 1; assert!(tries < 5); }
    // One that never ends: busy until its deadline, then the core is reset and the call served.
    b.load(&params).unwrap();
    b.e.never = true;
    b.submit(&input).unwrap();
    b.e.clock += 50_000_000;
    assert_eq!(b.describe(&layers), Err(Error::Busy));
    b.e.clock += 60_000_000;
    b.e.never = false;
    assert!(b.describe(&layers).is_ok());
    assert_eq!(b.s.resets, 1);
    assert!(b.run(&first::TWO_LAYERS) == simulated(&first::TWO_LAYERS));
}

#[test]
fn what_the_interface_does_not_allow_is_malformed() {
    let mut b = bench(&[]);
    let (layers, params) = client(&first::TWO_LAYERS);
    let one = layers[0];
    let q = |scale, zero| job::Quant { scale, zero };
    let cases: Vec<(&str, Vec<serve::Layer>)> = vec![
        ("no layer", vec![]), ("five layers", vec![layers[1]; 5]),
        ("no width", vec![serve::Layer { width: 0, ..one }]), ("65 points", vec![serve::Layer { height: 65, ..one }]),
        ("65 channels", vec![serve::Layer { out_ch: 65, ..one }]), ("every number at its most", vec![serve::Layer { width: u32::MAX, height: u32::MAX, in_ch: u32::MAX, out_ch: u32::MAX, kernel: u32::MAX, stride: u32::MAX, ..one }]),
        ("a kernel of 8", vec![serve::Layer { kernel: 8, pad: false, ..one }]), ("a kernel over the image", vec![serve::Layer { width: 2, height: 2, pad: false, ..one }]),
        ("a padded kernel of 7", vec![serve::Layer { kernel: 7, ..one }]), ("a kernel of 1 on one channel", vec![serve::Layer { kernel: 1, pad: false, in_ch: 1, ..one }]),
        ("a stride of 3", vec![serve::Layer { stride: 3, ..one }]), ("stride 2 of 17 channels", vec![serve::Layer { stride: 2, in_ch: 17, ..one }]),
        ("depthwise, 3 to 16", vec![serve::Layer { depthwise: true, ..one }]), ("depthwise at stride 2", vec![serve::Layer { depthwise: true, in_ch: 16, stride: 2, ..one }]),
        ("stride 2 after the first layer", vec![one, serve::Layer { stride: 2, ..layers[1] }]),
        ("channels that do not chain", vec![one, serve::Layer { in_ch: 8, ..layers[1] }]), ("sides that do not chain", vec![one, serve::Layer { width: 8, ..layers[1] }]),
        ("quantizations that do not chain", vec![one, serve::Layer { quant: [q(0.5, 3), one.quant[1], one.quant[2]], ..layers[1] }]),
        ("no number for a scale", vec![serve::Layer { quant: [q(f32::NAN, 0), one.quant[1], one.quant[2]], ..one }]), ("a scale of 0", vec![serve::Layer { quant: [one.quant[0], q(0.0, 0), one.quant[2]], ..one }]),
        ("a negative scale", vec![serve::Layer { quant: [q(-1.0, 0), q(-1.0, 0), one.quant[2]], ..one }]), ("a convolution scale of 1", vec![serve::Layer { quant: [q(1.0, 0), q(1.0, 0), q(1.0, 0)], ..one }]),
    ];
    for (what, case) in &cases {
        b.describe(&layers).unwrap();
        b.load(&params).unwrap();
        assert_eq!(b.describe(case), Err(Error::Malformed), "{what}");
        // A refused description leaves no job.
        assert_eq!((b.s.status().1, b.load(&params), b.submit(&[0u8; 768])), (false, Err(Error::NotFound), Err(Error::NotFound)), "{what}");
    }
    b.describe(&layers).unwrap();
    assert_eq!(b.load(&params[..params.len() - 1]), Err(Error::Malformed), "parameters short");
    assert_eq!(b.load(&[&params[..], &[0]].concat()), Err(Error::Malformed), "parameters long");
    b.load(&params).unwrap();
    assert_eq!(b.submit(&[0u8; 767]), Err(Error::Malformed), "an input short");
    assert_eq!(b.submit(&[0u8; 769]), Err(Error::Malformed), "an input long");
    let run = b.submit(&[0u8; 768]).unwrap();
    b.wait(run, 100).unwrap();
    assert_eq!(b.read(run, 4096, &mut [0u8; 16]), Err(Error::Malformed), "an offset at the end");
    assert_eq!(b.read(run, usize::MAX, &mut [0u8; 16]), Err(Error::Malformed), "an offset past it");
}

#[test]
fn jobs_past_the_buffers_and_the_pool_are_too_large() {
    let mut b = bench(&[]);
    let (weights, _) = client(&[shape("", 64, 64, 64, 7, 1, false, false)]);
    assert_eq!(b.describe(&weights), Err(Error::TooLarge), "200704 bytes of weights");
    let point = shape("", 64, 64, 64, 1, 1, false, false);
    let (three, _) = client(&[point; 3]);
    let (four, _) = client(&[point; 4]);
    assert_eq!(b.describe(&three), Err(Error::TooLarge), "four tensors of 256 KiB and the coefficients");
    assert_eq!(b.describe(&four), Err(Error::TooLarge));
    assert_eq!(b.describe(&three[..2]).map(|s| s.output), Ok(0x4_0000));
}

#[test]
fn a_pool_the_tables_cannot_describe_and_another_npu_are_unavailable() {
    let (layers, params) = client(&first::TWO_LAYERS);
    let high = 0x1_0000_0000 - large::POOL_NEEDED as u64; // the tables would lie above 4 GiB
    for mut b in [bench_at(high, &[], |_| {}), bench_at(BASE, &[], |e| e.identity[1] = 0x9003)] {
        assert!(!b.s.ready());
        assert_eq!((b.describe(&layers), b.load(&params), b.submit(&[0u8; 768])), (Err(Error::Unavailable), Err(Error::Unavailable), Err(Error::Unavailable)));
        assert_eq!((b.e.starts, b.e.flushes), (0, 0));
    }
}

#[test]
fn a_core_that_does_not_come_back_is_quarantined() {
    let mut b = bench(&[]);
    let (layers, params) = client(&first::TWO_LAYERS);
    b.describe(&layers).unwrap();
    b.load(&params).unwrap();
    b.e.never = true;
    let run = b.submit(&image(&first::TWO_LAYERS[0])).unwrap();
    b.e.stuck_reset = true;
    assert_eq!(b.wait(run, 110), Err(Error::Quarantined));
    b.e.stuck_reset = false;
    assert!(b.s.quarantined());
    assert_eq!((b.describe(&layers), b.load(&params)), (Err(Error::Quarantined), Err(Error::Quarantined)));
}

#[test]
fn only_the_served_badge_is_answered() {
    let mut b = bench(&[]);
    let (layers, params) = client(&first::TWO_LAYERS);
    let input = image(&first::TWO_LAYERS[0]);
    assert_eq!(b.s.describe(2, &mut b.e, &layers), Err(Error::Denied));
    b.describe(&layers).unwrap();
    assert_eq!(b.s.load(2, &mut b.e, b.pool, BASE, &params), Err(Error::Denied));
    b.load(&params).unwrap();
    assert_eq!(b.s.submit(2, &mut b.e, b.pool, BASE, &input), Err(Error::Denied));
    let run = b.submit(&input).unwrap();
    assert_eq!(b.s.wait(2, &mut b.e, run, 100), Err(Error::Denied));
    b.wait(run, 100).unwrap();
    assert_eq!(b.s.read(2, b.pool, run, 0, &mut [0u8; 16]), Err(Error::Denied));
    // A service with no client refuses everything.
    let mut none = service(&mut b.e, b.pool, BASE, None);
    assert_eq!(none.describe(1, &mut b.e, &layers), Err(Error::Denied));
    assert_eq!(none.load(1, &mut b.e, b.pool, BASE, &params), Err(Error::Denied));
}
