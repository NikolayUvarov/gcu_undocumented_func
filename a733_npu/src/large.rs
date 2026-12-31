// Layers of real size on the A733's NPU (178-DRV-0155, 178-DRV-0183): up to 96 x 96 points, 128 channels and two layers in one
// submit, each output against the CPU's integer simulation, each job timed. A pool of POOL_BYTES is needed: init's grant
// is smaller, and then the board check says so and leaves these out. Generic over the device: a host model runs it too.
use crate::{fe, first, job, mmu};
use first::{depthwise, shape, wide, Shape, SENTINEL};

/// The pool: commands, two descriptors and two coefficient regions; the input; the first layer's output (the second's
/// input); the second's output and a guard; then the page tables.
const HEAD: usize = 0x1_0000;
const DESCRIPTORS: [usize; 2] = [0x1000, 0x1100];
const COEFFICIENTS: [usize; 2] = [0x2000, 0xc000];
const INPUT: usize = HEAD;
const OUTPUTS: [usize; 2] = [0x5_0000, 0x9_0000];
pub const POOL_NEEDED: usize = 0x10_0000;
pub const POOL_BYTES: usize = POOL_NEEDED + mmu::BYTES;
/// The core reads all before the outputs and writes only the outputs and their guard.
pub const REACH: [mmu::Reach; 2] = [mmu::Reach { from: 0, to: OUTPUTS[0], writable: false }, mmu::Reach { from: OUTPUTS[0], to: POOL_NEEDED, writable: true }];
/// The CPU's part: a layer's weights, and the second layer's.
pub const WEIGHTS: usize = 64 * 32 * 9;
pub const SCRATCH: usize = 2 * WEIGHTS;
const CHANNELS: usize = 128;
const TIMEOUT_MS: u64 = 1000;
const RUNS: usize = 5; // of each job; the outputs checked are the last one's

/// The layers tests/a733_npu_job_host.rs compares with Mesa's encoder, then one layer of a MobileNet as two jobs.
pub const LAYERS: [&[Shape]; 10] = [&[shape("64X64: 3X3 SAME 32>64 RELU", 64, 32, 64, 3, 1, true, true)], &[shape("64X64: 1X1 64>64", 64, 64, 64, 1, 1, false, false)],
    &[depthwise("64X64: DEPTHWISE 3X3 SAME 64", 64, 64, 3, true)], &[shape("64X64: 3X3 STRIDE 2 SAME 16>64", 64, 16, 64, 3, 2, true, false)],
    &[shape("64X64: 5X5 SAME 16>32", 64, 16, 32, 5, 1, true, false)], &[shape("64X64: 3X3 VALID 3>64", 64, 3, 64, 3, 1, false, false)],
    &[depthwise("64X64: DEPTHWISE 3X3 THEN 1X1 64>64", 64, 64, 3, true), shape("", 64, 64, 64, 1, 1, false, true)],
    // A network's own forms (178-DRV-0183).
    &[wide(shape("96X96: 3X3 STRIDE 2 SAME 1>8 RELU, 16-BIT WEIGHTS", 96, 1, 8, 3, 2, true, true))], &[Shape { stride: 2, ..wide(depthwise("96X96: DEPTHWISE 3X3 STRIDE 2 SAME 16, 16-BIT WEIGHTS", 96, 16, 3, true)) }],
    &[wide(shape("12X12: 1X1 128>128, 16-BIT WEIGHTS", 12, 128, 128, 1, 1, false, false))]];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    /// The jobs tried, and those whose every output was the simulation's with nothing written past them.
    pub jobs: u32, pub exact: u32,
    /// The multiplications of the exact jobs and their fastest runs' time.
    pub macs: u64, pub ns: u64,
}

fn rd(pool: *mut u8, at: usize) -> u8 { unsafe { core::ptr::read_volatile(pool.add(at)) } }
fn wr(pool: *mut u8, at: usize, v: u8) { unsafe { core::ptr::write_volatile(pool.add(at), v) } }
// Whole words: the pool is uncached. `from` and `to` are multiples of 8.
fn fill(pool: *mut u8, from: usize, to: usize, v: u8) { for at in (from..to).step_by(8) { unsafe { core::ptr::write_volatile(pool.add(at).cast::<u64>(), u64::from_ne_bytes([v; 8])) } } }
fn strays(pool: *mut u8, from: usize, to: usize) -> usize {
    let whole = from.next_multiple_of(8).min(to);
    (from..whole).filter(|&a| rd(pool, a) != SENTINEL).count()
        + (whole..to).step_by(8).map(|a| unsafe { core::ptr::read_volatile(pool.add(a).cast::<u64>()) }.to_ne_bytes().iter().filter(|&&b| b != SENTINEL).count()).sum::<usize>()
}

/// The multiplications a layer takes, those with the padding around the image among them.
pub fn macs(s: &Shape) -> u64 {
    let side = first::shape_out_side(s) as u64;
    side * side * (s.out_ch * if s.depthwise { 1 } else { s.in_ch } * s.kernel * s.kernel) as u64
}

// Layer `l` as the simulation reads it, its weights written into `weights`.
fn conv<'a>(s: &Shape, l: usize, weights: &'a mut [u8], bias: &'a mut [i32; CHANNELS]) -> job::Conv<'a> {
    let (o, n) = (s.out_ch as usize, (s.out_ch * if s.depthwise { 1 } else { s.in_ch } * s.kernel * s.kernel) as usize);
    let size = if s.wide { 2 } else { 1 };
    for (i, w) in weights[..size * n].chunks_exact_mut(size).enumerate() { w.copy_from_slice(&first::shape_weight_bytes(s, i, n / o).0[..size]); }
    for (i, b) in bias.iter_mut().enumerate() { *b = first::shape_layer_bias(s, i); }
    let q = first::shape_quant(s, l);
    job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, stride: s.stride, depthwise: s.depthwise, fc: false,
        input: q[0], weight: q[1], output: q[2], weights: if s.wide { job::Weights::Bits16(&weights[..2 * n]) } else { job::Weights::Bits8(&weights[..n]) }, bias: &bias[..o] }
}

#[derive(Clone, Copy, Debug, Default)]
struct Checked { exact: usize, total: usize, worst: u32, clamped: usize }
// The outputs at `out` against the simulation of `input`. A second layer (`from`: where the first one's outputs lie)
// is 1 x 1: each point's channels are read once.
fn check(pool: *mut u8, s: &Shape, c: &job::Conv, out: usize, input: &dyn Fn(usize, usize, usize) -> u8, from: Option<usize>, k: &mut Checked) {
    let (side, plane) = (first::shape_out_side(s), (s.side * s.side) as usize);
    for y in 0..side { for x in 0..side {
        let point: [u8; CHANNELS] = core::array::from_fn(|z| from.filter(|_| z < s.in_ch as usize).map_or(0, |at| rd(pool, at + z * plane + y * side + x)));
        for o in 0..s.out_ch as usize {
            let want = match from {
                Some(_) => first::conv_sim(c, &|z, _, _| point[z], o, y, x, false, first::Rounding::HalfEven),
                None => first::conv_sim(c, input, o, y, x, false, first::Rounding::HalfEven),
            };
            let d = (rd(pool, out + (o * side + y) * side + x) as i32 - want as i32).unsigned_abs();
            k.total += 1; k.exact += (d == 0) as usize; k.worst = k.worst.max(d); k.clamped += (want == 0 || want == 255) as usize;
        }
    } }
}

fn layers_run(dev: &mut impl first::Device, e: &mut fe::Engine, pool: *mut u8, base: u64, layers: &[Shape], scratch: &mut [u8], r: &mut Report, say: &mut first::Say) {
    let s = &layers[0];
    let (a, b) = scratch.split_at_mut(if layers.len() == 1 { SCRATCH } else { WEIGHTS });
    let mut bias = [[0i32; CHANNELS]; 2];
    let [b0, b1] = &mut bias;
    let c0 = conv(s, 0, a, b0);
    let image = |z: usize, y: usize, x: usize| first::shape_input((z * s.side as usize + y) * s.side as usize + x);
    r.jobs += 1;
    fill(pool, 0, HEAD, 0);
    fill(pool, OUTPUTS[0], POOL_NEEDED, SENTINEL);
    for i in 0..(s.side * s.side * s.in_ch) as usize { wr(pool, INPUT + i, first::shape_input(i)); }
    let c1 = layers.get(1).map(|s| conv(s, 1, b, b1));
    let layout = |l: usize| job::Layout { descriptor: DESCRIPTORS[l], coefficients: COEFFICIENTS[l], input: if l == 0 { INPUT } else { OUTPUTS[0] }, output: OUTPUTS[l] };
    let head = unsafe { core::slice::from_raw_parts_mut(pool, HEAD) };
    let built = match c1 {
        Some(c1) => job::build_ops(&job::A733, &[job::Op { conv: c0, layout: layout(0) }, job::Op { conv: c1, layout: layout(1) }], base, POOL_NEEDED, head),
        None => job::build_ops(&job::A733, &[job::Op { conv: c0, layout: layout(0) }], base, POOL_NEEDED, head),
    };
    let bytes = match built { Ok(b) => b, Err(why) => { say(format_args!("{}: NOT BUILT: {:?}", s.name, why)); return } };
    let (mut least, mut most) = (u64::MAX, 0);
    for run in 0..RUNS {
        if run + 1 == RUNS { fill(pool, OUTPUTS[0], POOL_NEEDED, SENTINEL); }
        let (outcome, ns) = first::submit_and_wait(dev, e, base, bytes, TIMEOUT_MS);
        if matches!(outcome, fe::Outcome::Reset { .. }) { let _ = e.init(dev); }
        if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("{}: {:?} AFTER {} US, RUN {}", s.name, outcome, ns / 1000, run + 1)); first::refusal(e, say); return; }
        (least, most) = (least.min(ns), most.max(ns));
    }
    let start = dev.now_ns();
    let mut k = Checked::default();
    check(pool, s, &c0, OUTPUTS[0], &image, None, &mut k);
    let end = |l: usize, s: &Shape| { let side = first::shape_out_side(s); OUTPUTS[l] + side * side * s.out_ch as usize };
    let mut stray = strays(pool, end(0, s), OUTPUTS[1]);
    let mut work = macs(s);
    match (layers.get(1), c1) {
        (Some(s1), Some(c1)) => {
            check(pool, s1, &c1, OUTPUTS[1], &image, Some(OUTPUTS[0]), &mut k);
            stray += strays(pool, end(1, s1), POOL_NEEDED);
            work += macs(s1);
        }
        _ => stray += strays(pool, OUTPUTS[1], POOL_NEEDED),
    }
    let checked = dev.now_ns() - start;
    let exact = k.exact == k.total && stray == 0;
    if exact { r.exact += 1; r.macs += work; r.ns += least; }
    let tenths = work * 10 / least.max(1); // multiplications a nanosecond
    say(format_args!("{}: DONE {} TIMES IN {} TO {} US; {} K MULTIPLICATIONS, {}.{} A NS", s.name, RUNS, least / 1000, most / 1000, work / 1000, tenths / 10, tenths % 10));
    say(format_args!("{}: EXACT {}/{}, MAX ERROR {} STEPS, {} AT A LIMIT, STRAY {}; THE CPU'S CHECK {} MS: {}", s.name, k.exact, k.total, k.worst, k.clamped, stray, checked / 1_000_000,
        if exact { "PASS" } else { "FAIL" }));
}

/// The layers, logged through `say`; the pool (device address `base`) is the job's, `scratch` the CPU's. The core is
/// reset before and after.
pub fn run(dev: &mut impl first::Device, pool: *mut u8, len: usize, base: u64, scratch: &mut [u8; SCRATCH], mut say_fn: impl FnMut(core::fmt::Arguments)) -> Report {
    let say: &mut first::Say = &mut say_fn;
    let mut r = Report::default();
    if len < POOL_BYTES { say(format_args!("LARGE LAYERS: NOT RUN, THE POOL HAS {} BYTES OF THE {} THEY NEED", len, POOL_BYTES)); return r; }
    let tables = match mmu::build(pool, base, POOL_NEEDED, &REACH) { Ok(t) => t, Err(why) => { say(format_args!("LARGE LAYERS: PAGE TABLES: {}", why)); return r } };
    let mut e = fe::Engine::new(tables);
    if let Err(why) = e.reset(dev).and_then(|()| e.init(dev).map(drop)) { say(format_args!("LARGE LAYERS: {}", why)); return r; }
    for layers in LAYERS { layers_run(dev, &mut e, pool, base, layers, scratch, &mut r, say); }
    let _ = e.reset(dev);
    let tenths = r.macs * 10 / r.ns.max(1);
    say(format_args!("LARGE LAYERS: {} OF {} EXACT; {} K MULTIPLICATIONS IN {} US, {}.{} A NS", r.exact, r.jobs, r.macs / 1000, r.ns / 1000, tenths / 10, tenths % 10));
    r
}
