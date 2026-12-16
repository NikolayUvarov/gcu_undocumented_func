// The A733 NPU's board check (178-DRV-0154, 178-DRV-0155): identity, reset, init, the affine job against the CPU, the
// probes, the shapes (k x k, stride 2, padding, relu, two jobs in one submit) against the CPU, a forced timeout and its
// reset, the job again. Generic over the device: a host model runs it too.
use crate::{fe, job};

pub trait Device: fe::Registers {
    fn now_ns(&mut self) -> u64;
    /// Waits up to `ms` for the NPU's interrupt (or just that long when polled).
    fn wait_event(&mut self, ms: u32);
    /// After the acknowledge register was read: the line may fire again.
    fn acknowledge(&mut self);
}

pub const IDENTITY: [(usize, u32); 3] = [(0x20, 0x9000), (0x24, 0x9202), (0x30, 0x1000_003b)];
/// What init's power-up left on the board (2026-12-16, warm reboot from Ubuntu, the firmware's clocks): clock control
/// 0x00070100 and every module idle. The service checks both before its reset, and the idle word after its init.
pub const START_CLOCK: u32 = 0x0007_0100;
pub const START_IDLE: u32 = fe::IDLE_ALL;
pub const JOB_TIMEOUT_MS: u64 = 100;
pub const HANG_TIMEOUT_MS: u64 = 20;
pub const HANG_AT: usize = 0x800; // in the commands' page, past the job's commands
/// The bounds 178-MOB-0024 declared before any run: one output step of the integer simulation, and float64.
pub const BOUND_SIMULATION: f64 = 0.0235;
pub const BOUND_FLOAT64: f64 = 0.039;

/// The pool: commands, descriptor, coefficients, an input region, an output region, then a guard to the pool's end.
pub const LAYOUT: job::Layout = job::Layout { descriptor: 0x1000, coefficients: 0x2000, input: 0x4000, output: 0x6000 };
pub const INPUT_BYTES: usize = 0x2000;
pub const OUTPUT_BYTES: usize = 0x2000;
pub const POOL_NEEDED: usize = 0x10000;
/// What the output regions and the guard hold before each job.
pub const SENTINEL: u8 = 0xff;
const SIDE: usize = job::SIDE as usize;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub identity: [u32; 3], pub init_idle: u32, pub command_bytes: u32,
    pub done: bool, pub npu_ns: u64, pub cpu_ns: u64, pub to_simulation: f64, pub to_float64: f64, pub finite: bool, pub passed: bool,
    pub hang_reset: bool, pub rerun_done: bool, pub rerun_identical: bool, pub fe_debug: [u32; 4],
    pub channel_error_steps: u32, pub probe_bias_steps: Option<u32>, pub probe_weight_steps: Option<u32>, pub four_channels_steps: Option<u32>,
    /// The shapes run, and those whose every output was within one step of the CPU's integer simulation.
    pub shapes: u32, pub shapes_passed: u32,
    /// Jobs that wrote outside their output region (the guard to the pool's end, or the input).
    pub outside_writes: u32,
}

fn rd(pool: *mut u8, at: usize) -> u8 { unsafe { core::ptr::read_volatile(pool.add(at)) } }
fn wr(pool: *mut u8, at: usize, v: u8) { unsafe { core::ptr::write_volatile(pool.add(at), v) } }
fn fill(pool: *mut u8, from: usize, to: usize, v: u8) { for at in from..to { wr(pool, at, v); } }

// One job from submit to its outcome: the deadline counts from the submit.
fn submit_and_wait(dev: &mut impl Device, e: &mut fe::Engine, address: u64, bytes: u32, timeout_ms: u64) -> (fe::Outcome, u64) {
    let start = dev.now_ns();
    if e.submit(dev, address, bytes, 0, timeout_ms).is_err() { return (fe::Outcome::Pending, 0); }
    loop {
        let elapsed = (dev.now_ns() - start) / 1_000_000;
        let outcome = e.check(dev, elapsed);
        dev.acknowledge();
        if outcome != fe::Outcome::Pending { return (outcome, dev.now_ns() - start); }
        dev.wait_event(1);
    }
}

/// The descriptor's layout fields the experiments change, one at a time (Mesa's etna_nn_params names).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields { pub in_x_stride: u32, pub in_y_stride: u32, pub out_x_stride: u32, pub out_y_stride: u32, pub tile_y: u32 }
impl Fields {
    pub fn read(d: &[u32; job::DESCRIPTOR_WORDS]) -> Fields {
        Fields { in_x_stride: d[16] & 0xffff, in_y_stride: d[16] >> 16, out_x_stride: d[17] & 0xffff, out_y_stride: d[8] >> 16, tile_y: (d[4] >> 25) & 0x7f }
    }
}

/// Where channel `c` lies: its first output row and the step between rows, its input plane's first row and step, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place { pub out: usize, pub out_step: usize, pub input: usize, pub in_step: usize }

/// The shapes (178-DRV-0155): each one convolution, or two in one submit, against the CPU's integer simulation. Their
/// weights lie within 7 of the zero point and their inputs over the whole range, so the outputs spread rather than
/// saturate. A stride-2 shape runs as the stride-1 job Mesa lowers it to, its input reshuffled by the CPU (no TP unit).
#[derive(Clone, Copy, Debug)]
pub struct Shape { pub name: &'static str, pub side: u32, pub in_ch: u32, pub out_ch: u32, pub kernel: u32, pub stride: u32, pub pad: bool, pub relu: bool }
const fn shape(name: &'static str, side: u32, in_ch: u32, out_ch: u32, kernel: u32, stride: u32, pad: bool, relu: bool) -> Shape {
    Shape { name, side, in_ch, out_ch, kernel, stride, pad, relu }
}
pub const SHAPES: [Shape; 6] = [shape("3X3 VALID 3>16", 16, 3, 16, 3, 1, false, false), shape("3X3 SAME 16>16 RELU", 16, 16, 16, 3, 1, true, true),
    shape("3X3 SAME 16>16", 16, 16, 16, 3, 1, true, false), shape("1X1 3>16", 16, 3, 16, 1, 1, false, false),
    shape("1X1 16>16", 16, 16, 16, 1, 1, false, false), shape("3X3 STRIDE 2 SAME 3>16", 32, 3, 16, 3, 2, true, false)];
/// Two layers in one submit: the second reads the first's output.
pub const TWO_LAYERS: [Shape; 2] = [shape("TWO LAYERS: 3X3 SAME 3>16 RELU", 16, 3, 16, 3, 1, true, true), shape("THEN 1X1 16>16", 16, 16, 16, 1, 1, false, false)];
pub const SHAPE_QUANT: [job::Quant; 3] = [job::Quant { scale: 1.0 / 64.0, zero: 128 }, job::Quant { scale: 1.0 / 128.0, zero: 120 }, job::Quant { scale: 1.0 / 16.0, zero: 100 }];
/// Weight `n` of the shape's [oc][ic][ky][kx] (output channel `o`), its bias and its input byte `n` (planar).
pub fn shape_weight(n: usize, o: usize) -> u8 { (113 + (n * 29 + o * 7 + 3) % 15) as u8 }
pub fn shape_bias(o: usize) -> i32 { o as i32 * 100 - 700 }
pub fn shape_input(n: usize) -> u8 { ((n * 37 + 11) % 256) as u8 }
/// A layer's quantization: its input is the layer before's output.
pub fn shape_quant(layer: usize) -> [job::Quant; 3] { if layer == 0 { SHAPE_QUANT } else { [SHAPE_QUANT[2], SHAPE_QUANT[1], SHAPE_QUANT[2]] } }
/// Where a shape's parts lie: two descriptors and two coefficient regions in the head, the input, the first output (the
/// second job's input) and the second output, then the guard to the pool's end.
pub const SHAPE_HEAD: usize = 0x6000;
pub const SHAPE_DESCRIPTORS: [usize; 2] = [0x1000, 0x1100];
pub const SHAPE_COEFFICIENTS: [usize; 2] = [0x2000, 0x4000];
pub const SHAPE_INPUT: usize = 0x6000;
pub const SHAPE_OUTPUTS: [usize; 2] = [0x8000, 0xa000];
const MAX_WEIGHTS: usize = 16 * 16 * 9;
const MAX_TENSOR: usize = 16 * 16 * 16;

// The integer simulation of shape `s` at output (o, y, x): "same" pads by k/2 around for stride 1, after the image for
// stride 2 (as TFLite); outside the image reads the input zero point. `transposed` swaps the kernel's x and y.
fn shape_sim(s: &Shape, q: [job::Quant; 3], w: &[u8], input: &dyn Fn(usize, usize, usize) -> u8, o: usize, y: usize, x: usize, transposed: bool) -> u8 {
    let (k, ic, side) = (s.kernel as usize, s.in_ch as usize, s.side as usize);
    let before = if s.pad && s.stride == 1 { k / 2 } else { 0 };
    let (zi, zw) = (q[0].zero as i64, q[1].zero as i64);
    let mut acc = shape_bias(o) as i64;
    for z in 0..ic { for ky in 0..k { for kx in 0..k {
        let (iy, ix) = ((y * s.stride as usize + ky) as isize - before as isize, (x * s.stride as usize + kx) as isize - before as isize);
        let v = if iy >= 0 && ix >= 0 && (iy as usize) < side && (ix as usize) < side { input(z, iy as usize, ix as usize) as i64 } else { zi };
        let (a, b) = if transposed { (kx, ky) } else { (ky, kx) };
        acc += (w[((o * ic + z) * k + a) * k + b] as i64 - zw) * (v - zi);
    } } }
    let scale = (q[0].scale * q[1].scale / q[2].scale) as f64;
    let mut out = job::libm_round(acc as f64 * scale) + q[2].zero as f64;
    if s.relu { out = out.max(q[2].zero as f64); }
    out.clamp(0.0, 255.0) as u8
}
fn shape_out_side(s: &Shape) -> usize {
    let (side, k) = (s.side as usize, s.kernel as usize);
    if s.stride == 2 { if s.pad { side.div_ceil(2) } else { (side - k) / 2 + 1 } } else if s.pad { side } else { side + 1 - k }
}

// Layer `l` of a shape as the job runs it: a stride-2 layer lowered (its weights into `lowered`), else as given.
fn shape_conv<'a>(s: &Shape, l: usize, w: &'a [u8], bias: &'a [i32], lowered: &'a mut [u8]) -> Result<job::Conv<'a>, job::Refused> {
    let q = shape_quant(l);
    let n = (s.in_ch * s.out_ch * s.kernel * s.kernel) as usize;
    let user = job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1,
        input: q[0], weight: q[1], output: q[2], weights: &w[..n], bias: &bias[..s.out_ch as usize] };
    if s.stride == 2 { job::lower_stride2(&user, lowered) } else { Ok(user) }
}

// Layer `l`'s outputs against the simulation of `input`; the simulation kept in `keep` for the next layer. Returns exact
// outputs, outputs, the largest error in steps, outputs equal to the kernel-transposed simulation, and the first 8.
fn shape_check(pool: *mut u8, s: &Shape, l: usize, w: &[u8], input: &dyn Fn(usize, usize, usize) -> u8, mut keep: Option<&mut [u8]>) -> (usize, usize, u32, usize, [u8; 8], [u8; 8]) {
    let side = shape_out_side(s);
    let q = shape_quant(l);
    let (mut exact, mut total, mut worst, mut transposed, mut got8, mut sim8) = (0, 0, 0u32, 0, [0u8; 8], [0u8; 8]);
    for o in 0..s.out_ch as usize { for y in 0..side { for x in 0..side {
        let i = (o * side + y) * side + x;
        let want = shape_sim(s, q, w, input, o, y, x, false);
        if let Some(k) = keep.as_deref_mut() { k[i] = want; }
        let got = rd(pool, SHAPE_OUTPUTS[l] + i);
        let d = (got as i32 - want as i32).unsigned_abs();
        total += 1; exact += (d == 0) as usize; worst = worst.max(d);
        transposed += if s.kernel > 1 { (got == shape_sim(s, q, w, input, o, y, x, true)) as usize } else { (d == 0) as usize };
        if i < 8 { got8[i] = got; sim8[i] = want; }
    } } }
    (exact, total, worst, transposed, got8, sim8)
}

// One shape (one or two layers) built, run and checked: every output against the simulation, and the kernel transposed.
fn shape_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, layers: &[Shape], r: &mut Report, say: &mut Say) {
    let mut weights = [[0u8; MAX_WEIGHTS]; 2];
    let (mut lowered0, mut lowered1) = ([0u8; MAX_WEIGHTS], [0u8; MAX_WEIGHTS]);
    let mut bias = [[0i32; 16]; 2];
    let first = layers[0];
    let two = layers.len() == 2;
    for (l, s) in layers.iter().enumerate() {
        let n = (s.in_ch * s.out_ch * s.kernel * s.kernel) as usize;
        for i in 0..n { weights[l][i] = shape_weight(i, i / (n / s.out_ch as usize)); }
        for o in 0..s.out_ch as usize { bias[l][o] = shape_bias(o); }
    }
    fill(pool, 0, SHAPE_HEAD, 0);
    fill(pool, SHAPE_OUTPUTS[0], POOL_NEEDED, SENTINEL);
    let image = |z: usize, y: usize, x: usize| shape_input((z * first.side as usize + y) * first.side as usize + x);
    let conv0 = match shape_conv(&first, 0, &weights[0], &bias[0], &mut lowered0) { Ok(c) => c, Err(why) => { say(format_args!("{}: NOT LOWERED: {:?}", first.name, why)); return } };
    if first.stride == 2 {
        let side = first.side as usize;
        job::reshuffle2(&conv0, |z, y, x| (y < side && x < side).then(|| image(z, y, x)), |i, v| wr(pool, SHAPE_INPUT + i, v));
    } else {
        for i in 0..(first.side * first.side * first.in_ch) as usize { wr(pool, SHAPE_INPUT + i, shape_input(i)); }
    }
    let op0 = job::Op { conv: conv0, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[0], coefficients: SHAPE_COEFFICIENTS[0], input: SHAPE_INPUT, output: SHAPE_OUTPUTS[0] } };
    let built = if two {
        let conv1 = match shape_conv(&layers[1], 1, &weights[1], &bias[1], &mut lowered1) { Ok(c) => c, Err(why) => { say(format_args!("{}: NOT LOWERED: {:?}", layers[1].name, why)); return } };
        let op1 = job::Op { conv: conv1, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[1], coefficients: SHAPE_COEFFICIENTS[1], input: SHAPE_OUTPUTS[0], output: SHAPE_OUTPUTS[1] } };
        job::build_ops(&job::A733, &[op0, op1], base, POOL_NEEDED, unsafe { core::slice::from_raw_parts_mut(pool, SHAPE_HEAD) })
    } else {
        job::build_ops(&job::A733, &[op0], base, POOL_NEEDED, unsafe { core::slice::from_raw_parts_mut(pool, SHAPE_HEAD) })
    };
    let bytes = match built { Ok(b) => b, Err(why) => { say(format_args!("{}: NOT BUILT: {:?}", first.name, why)); return } };
    r.shapes += 1;
    let (outcome, ns) = submit_and_wait(dev, e, base, bytes, JOB_TIMEOUT_MS);
    if matches!(outcome, fe::Outcome::Reset { .. }) { fe::init(dev); }
    if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("{}: {:?} AFTER {} US", first.name, outcome, ns / 1000)); return; }
    // The CPU's simulation, layer by layer: the first layer's simulated outputs feed the second's.
    let start = dev.now_ns();
    let mut mid = [0u8; MAX_TENSOR];
    let a = shape_check(pool, &first, 0, &weights[0], &image, if two { Some(&mut mid[..]) } else { None });
    let (exact, total, worst, transposed, got8, sim8) = if two {
        let s1 = layers[1];
        let side = s1.side as usize;
        let input = |z: usize, y: usize, x: usize| mid[(z * side + y) * side + x];
        let b = shape_check(pool, &s1, 1, &weights[1], &input, None);
        (a.0 + b.0, a.1 + b.1, a.2.max(b.2), a.3 + b.3, b.4, b.5)
    } else { a };
    let cpu_ns = dev.now_ns() - start;
    // Nothing past each output, up to the next region or the pool's end.
    let end = |l: usize, s: &Shape| { let side = shape_out_side(s); SHAPE_OUTPUTS[l] + side * side * s.out_ch as usize };
    let mut stray = (end(0, &first)..SHAPE_OUTPUTS[1]).filter(|&a| rd(pool, a) != SENTINEL).count();
    let from = if two { end(1, &layers[1]) } else { SHAPE_OUTPUTS[1] };
    stray += (from..POOL_NEEDED).filter(|&a| rd(pool, a) != SENTINEL).count();
    r.outside_writes += (stray > 0) as u32;
    let pass = worst <= 1 && stray == 0;
    r.shapes_passed += pass as u32;
    say(format_args!("{}: DONE IN {} US, CPU {} US; EXACT {}/{}, MAX ERROR {} STEPS, KERNEL TRANSPOSED {}/{}, STRAY {}: {}",
        first.name, ns / 1000, cpu_ns / 1000, exact, total, worst, transposed, total, stray, if pass { "PASS" } else { "FAIL" }));
    if !pass { say(format_args!("{} OUTPUTS: GOT {:?} SIM {:?}", first.name, got8, sim8)); }
}

/// The probes: the bias alone (weights at their zero point), one weight per channel, four input channels.
// Biases that drive channel 0 below 0 and channel 2 above 255: saturation shows as 0 and 255, a wrap as 248 and 10.
pub const PROBE_BIAS: [i32; 3] = [-25000, 20000, 160000];
// The strongest 8-bit weight on the diagonal (255, 202 above its zero point): about 0.3 output steps per input step.
pub const PROBE_WEIGHT: u8 = 202;
pub fn zero_weights(c: &job::Conv) -> [u8; 9] { [c.weight.zero; 9] }
pub fn one_weight(c: &job::Conv) -> [u8; 9] { core::array::from_fn(|i| if i / 3 == i % 3 { c.weight.zero + PROBE_WEIGHT } else { c.weight.zero }) }
pub fn four_channels(c: &job::Conv) -> [u8; 12] { core::array::from_fn(|i| if i % 4 == 3 { c.weight.zero } else { c.weights[3 * (i / 4) + i % 4] }) }

// What the integer simulation gives for input bytes `x` on output channel `c`.
fn simulated(c: &job::Conv, x: [u8; 4], channel: usize) -> u8 {
    let n = c.in_ch as usize;
    let acc: i64 = (0..n).map(|k| (x[k] as i64 - c.input.zero as i64) * (c.weights[n * channel + k] as i64 - c.weight.zero as i64)).sum::<i64>() + c.bias[channel] as i64;
    (job::libm_round(acc as f64 * c.input.scale as f64 * c.weight.scale as f64 / c.output.scale as f64) + c.output.zero as f64).clamp(0.0, 255.0) as u8
}

type Say<'a> = dyn FnMut(core::fmt::Arguments) + 'a;

// Each channel's outputs (planar, at the layout's output) against the simulation: first bytes, errors, counts at 0 and 255.
fn channels(pool: *mut u8, c: &job::Conv, input: &dyn Fn(usize) -> [u8; 4], name: &str, say: &mut Say) -> u32 {
    let plane = job::POINTS;
    let mut worst = 0;
    for ch in 0..c.out_ch as usize {
        let (mut max, mut sum, mut zeros, mut full) = (0i32, 0i64, 0, 0);
        let (mut got8, mut sim8) = ([0u8; 8], [0u8; 8]);
        for i in 0..plane {
            let (g, e) = (rd(pool, LAYOUT.output + ch * plane + i), simulated(c, input(i), ch));
            if i < 8 { got8[i] = g; sim8[i] = e; }
            let d = g as i32 - e as i32;
            max = max.max(d.abs()); sum += d as i64; zeros += (g == 0) as u32; full += (g == 255) as u32;
        }
        worst = worst.max(max as u32);
        say(format_args!("{} CH {}: GOT {:?} SIM {:?}; MAX ERROR {} STEPS, MEAN {:.2}, AT 0: {}, AT 255: {}", name, ch, got8, sim8, max, sum as f64 / plane as f64, zeros, full));
    }
    worst
}

// Bytes a job wrote outside its output region: the guard after it to the pool's end, and the input region against `input`.
fn outside(pool: *mut u8, input: &dyn Fn(usize) -> u8, name: &str, say: &mut Say) -> bool {
    let guard = (LAYOUT.output + OUTPUT_BYTES..POOL_NEEDED).filter(|&a| rd(pool, a) != SENTINEL).count();
    let inputs = (0..INPUT_BYTES).filter(|&a| rd(pool, LAYOUT.input + a) != input(a)).count();
    if guard + inputs > 0 { say(format_args!("{}: WROTE OUTSIDE ITS OUTPUT: {} GUARD BYTES, {} INPUT BYTES", name, guard, inputs)); }
    guard + inputs > 0
}

// One job of `c` built at the layout, run; the output region and guard filled first.
fn job_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, c: &job::Conv) -> (fe::Outcome, u64) {
    fill(pool, LAYOUT.output, POOL_NEEDED, SENTINEL);
    fill(pool, 0, LAYOUT.input, 0);
    let slice = unsafe { core::slice::from_raw_parts_mut(pool, LAYOUT.input) };
    let Ok(bytes) = job::build(&job::A733, c, base, &LAYOUT, POOL_NEEDED, slice) else { return (fe::Outcome::Pending, 0) };
    let (outcome, ns) = submit_and_wait(dev, e, base, bytes, JOB_TIMEOUT_MS);
    // A job the deadline reset leaves the core as its reset does: init again before the next.
    if matches!(outcome, fe::Outcome::Reset { .. }) { fe::init(dev); }
    (outcome, ns)
}

// The affine job's errors against the simulation and float64, its inputs and outputs where `places` put each channel.
fn affine_errors(pool: *mut u8, conv: &job::Conv, places: &[Place; 3]) -> (f64, f64, bool, [u32; 3]) {
    let (mut to_sim, mut to_f64, mut finite, mut steps) = (0.0f64, 0.0f64, true, [0u32; 3]);
    for (i, p) in job::points().enumerate() {
        let (y, x) = (i / SIDE, i % SIDE);
        let q: [u8; 4] = core::array::from_fn(|k| if k < 3 { rd(pool, LAYOUT.input + places[k].input + y * places[k].in_step + x) } else { 0 });
        let f = job::reference(p);
        for c in 0..3 {
            let got = rd(pool, LAYOUT.output + places[c].out + y * places[c].out_step + x);
            let sim = simulated(conv, q, c);
            steps[c] = steps[c].max((got as i32 - sim as i32).unsigned_abs());
            let g = job::dequantize(got, conv.output);
            finite &= g.is_finite();
            to_sim = to_sim.max((g - job::dequantize(sim, conv.output)).abs());
            to_f64 = to_f64.max((g - f[c]).abs());
        }
    }
    (to_sim, to_f64, finite, steps)
}

// The affine job's quantized inputs at `places`, the rest of the input region at the input zero point.
fn place_inputs(pool: *mut u8, conv: &job::Conv, places: &[Place; 3]) {
    fill(pool, LAYOUT.input, LAYOUT.input + INPUT_BYTES, conv.input.zero);
    for (i, p) in job::points().enumerate() {
        let (y, x) = (i / SIDE, i % SIDE);
        for k in 0..3 { wr(pool, LAYOUT.input + places[k].input + y * places[k].in_step + x, job::quantize(p[k], conv.input)); }
    }
}

/// The whole board check, logged through `say`; the pool (device address `base`, at least POOL_NEEDED) is the job's.
pub fn run(dev: &mut impl Device, pool: *mut u8, len: usize, base: u64, mut say_fn: impl FnMut(core::fmt::Arguments)) -> Report {
    let say: &mut Say = &mut say_fn;
    let mut r = Report::default();
    for (slot, (offset, _)) in r.identity.iter_mut().zip(IDENTITY) { *slot = dev.read(offset); }
    say(format_args!("IDENTITY MODEL {:#x} REVISION {:#x} CUSTOMER {:#x}", r.identity[0], r.identity[1], r.identity[2]));
    if r.identity.iter().zip(IDENTITY).any(|(&v, (_, want))| v != want) { say(format_args!("NOT THIS BOARD'S NPU: NO JOB")); return r; }
    if len < POOL_NEEDED { say(format_args!("POOL OF {} BYTES IS TOO SMALL ({} NEEDED)", len, POOL_NEEDED)); return r; }
    let (clock, idle) = (dev.read(fe::CLOCK), dev.read(fe::IDLE));
    say(format_args!("AT START: CLOCK {:#010x}{}, IDLE {:#010x}{}", clock, if clock == START_CLOCK { "" } else { " (NOT INIT'S 0x00070100)" },
        idle, if idle == START_IDLE { "" } else { " (BUSY: THE RESET DECIDES)" }));
    let mut e = fe::Engine::new();
    if let Err(why) = e.reset(dev) { say(format_args!("RESET: {}", why)); return r; }
    r.init_idle = fe::init(dev);
    say(format_args!("RESET AND INIT (MMU OFF): IDLE {:#010x}", r.init_idle));
    if r.init_idle != START_IDLE { say(format_args!("NOT IDLE AFTER INIT: NO JOB")); return r; }

    // The first job as Mesa's code lays it out: planes 1024 bytes apart in the input and output regions.
    let affine = job::affine();
    let conv = affine.conv();
    let plane = job::POINTS;
    let planar: [Place; 3] = core::array::from_fn(|c| Place { out: c * plane, out_step: SIDE, input: c * plane, in_step: SIDE });
    place_inputs(pool, &conv, &planar);
    let mut input_copy = [0u8; INPUT_BYTES];
    for (a, slot) in input_copy.iter_mut().enumerate() { *slot = rd(pool, LAYOUT.input + a); }
    let start = dev.now_ns();
    let mut checksum = 0.0;
    for i in 0..plane {
        let x: [f64; 3] = core::array::from_fn(|k| job::dequantize(rd(pool, LAYOUT.input + k * plane + i), conv.input));
        let f = job::reference(x);
        checksum += f[0] + f[1] + f[2];
    }
    r.cpu_ns = dev.now_ns() - start;
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv);
    r.command_bytes = job::COMMAND_WORDS as u32 * 4;
    let words: [u32; job::DESCRIPTOR_WORDS] = core::array::from_fn(|i| u32::from_le_bytes(core::array::from_fn(|b| rd(pool, LAYOUT.descriptor + 4 * i + b))));
    let baseline = Fields::read(&words);
    say(format_args!("JOB AT {:#x}: DESCRIPTOR +{:#x}, COEFFICIENTS +{:#x}, INPUT +{:#x}, OUTPUT +{:#x}; SCALE {:e} (DESCRIPTOR {:e})", base,
        LAYOUT.descriptor, LAYOUT.coefficients, LAYOUT.input, LAYOUT.output, conv.conv_scale(), job::descriptor_scale(&words)));
    say(format_args!("BUILDER'S FIELDS: IN X/Y STRIDE {}/{}, OUT X/Y STRIDE {}/{}, TILE HEIGHT {}", baseline.in_x_stride, baseline.in_y_stride,
        baseline.out_x_stride, baseline.out_y_stride, baseline.tile_y));
    r.done = matches!(outcome, fe::Outcome::Done(_));
    r.npu_ns = ns;
    for (slot, offset) in r.fe_debug.iter_mut().zip([0x660, 0x664, 0x668, 0x66c]) { *slot = dev.read(offset); }
    if !r.done {
        say(format_args!("FIRST JOB: {:?} AFTER {} US; FE STATE {:#x} ADDRESS {:#x} DATA {:#x} {:#x}", outcome, ns / 1000, r.fe_debug[0], r.fe_debug[1], r.fe_debug[2], r.fe_debug[3]));
        return r;
    }
    let (to_sim, to_f64, finite, _) = affine_errors(pool, &conv, &planar);
    r.to_simulation = to_sim; r.to_float64 = to_f64; r.finite = finite;
    r.passed = finite && to_sim <= BOUND_SIMULATION && to_f64 <= BOUND_FLOAT64;
    say(format_args!("FIRST JOB: DONE IN {} US (SUBMIT TO EVENT); CPU FLOAT64 {} US (CHECKSUM {:.3}); MAX |NPU-SIMULATION| {:.5}, MAX |NPU-FLOAT64| {:.5}: {} (BOUNDS {}, {})",
        ns / 1000, r.cpu_ns / 1000, checksum, to_sim, to_f64, if r.passed { "PASS" } else { "FAIL" }, BOUND_SIMULATION, BOUND_FLOAT64));
    let quantized = |i: usize| -> [u8; 4] { core::array::from_fn(|k| if k < 3 { input_copy[k * plane + i] } else { conv.input.zero }) };
    r.channel_error_steps = channels(pool, &conv, &quantized, "FIRST JOB", say);
    r.outside_writes += outside(pool, &|a| input_copy[a], "FIRST JOB", say) as u32;
    let mut first = [0u8; OUTPUT_BYTES];
    for (a, slot) in first.iter_mut().enumerate() { *slot = rd(pool, LAYOUT.output + a); }

    // The probes, against their own simulation.
    let zeros = zero_weights(&conv);
    let bias_only = job::Conv { weights: &zeros, bias: &PROBE_BIAS, ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &bias_only);
    say(format_args!("PROBE BIAS {:?}: {:?} IN {} US", PROBE_BIAS, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_bias_steps = Some(channels(pool, &bias_only, &quantized, "PROBE BIAS", say)); }
    let one = one_weight(&conv);
    let one_job = job::Conv { weights: &one, bias: &[0, 0, 0], ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &one_job);
    say(format_args!("PROBE ONE WEIGHT ({} ON THE DIAGONAL): {:?} IN {} US", PROBE_WEIGHT, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_weight_steps = Some(channels(pool, &one_job, &quantized, "PROBE ONE WEIGHT", say)); }
    // A fourth input channel at its zero point, its weights at theirs: in case this core takes input channels in pairs.
    for i in 0..plane { wr(pool, LAYOUT.input + 3 * plane + i, conv.input.zero); }
    let four = four_channels(&conv);
    let four_job = job::Conv { in_ch: 4, weights: &four, ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &four_job);
    say(format_args!("FOUR INPUT CHANNELS (THE FOURTH AT ITS ZERO POINT): {:?} IN {} US", outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.four_channels_steps = Some(channels(pool, &four_job, &quantized, "FOUR CHANNELS", say)); }

    // The shapes, each against the CPU's integer simulation.
    for s in SHAPES { shape_run(dev, &mut e, pool, base, &[s], &mut r, say); }
    shape_run(dev, &mut e, pool, base, &TWO_LAYERS, &mut r, say);

    // A stream that never ends: the deadline resets the core, and nothing late is taken as a result.
    let h = fe::hang((base + (job::COMMANDS_AT + HANG_AT) as u64) as u32);
    for (i, w) in h.iter().enumerate() { for (b, v) in w.to_le_bytes().into_iter().enumerate() { wr(pool, job::COMMANDS_AT + HANG_AT + 4 * i + b, v); } }
    let (outcome, ns) = submit_and_wait(dev, &mut e, base + (job::COMMANDS_AT + HANG_AT) as u64, 0x40, HANG_TIMEOUT_MS);
    r.hang_reset = matches!(outcome, fe::Outcome::Reset { .. });
    say(format_args!("FORCED TIMEOUT: {:?} AFTER {} US", outcome, ns / 1000));
    if !r.hang_reset { return r; }
    let idle = fe::init(dev);
    for (a, &v) in input_copy.iter().enumerate() { wr(pool, LAYOUT.input + a, v); }
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv);
    r.rerun_done = matches!(outcome, fe::Outcome::Done(_));
    r.rerun_identical = r.rerun_done && (0..OUTPUT_BYTES).all(|a| rd(pool, LAYOUT.output + a) == first[a]);
    say(format_args!("AFTER THE RESET (INIT IDLE {:#010x}): {:?} IN {} US, OUTPUTS {}", idle, outcome, ns / 1000, if r.rerun_identical { "IDENTICAL" } else { "DIFFERENT OR MISSING" }));
    say(format_args!("SHAPES {} OF {} WITHIN ONE STEP; JOBS WRITING OUTSIDE {}", r.shapes_passed, r.shapes, r.outside_writes));
    let _ = e.reset(dev);
    r
}
