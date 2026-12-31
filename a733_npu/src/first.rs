// The A733 NPU's board check (178-DRV-0154, 178-DRV-0155): identity, reset, init, the affine job against the CPU, the
// probes, the shapes (k x k, stride 2, padding, relu, two jobs in one submit) against the CPU, a forced timeout and its
// reset, the job again. Generic over the device: a host model runs it too.
use crate::{fe, job, mmu};

pub trait Device: fe::Registers {
    fn now_ns(&mut self) -> u64;
    /// Waits until the NPU's line fires or `ms` pass; a 1 ms sleep where the core is polled.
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
/// What init grants: the job's part, then the core's page tables, which the core cannot reach (178-DRV-0154).
pub const POOL_BYTES: usize = POOL_NEEDED + mmu::BYTES;
/// The core reads the commands, descriptors and coefficients and writes past them: both layouts below agree on these.
pub const REACH: [mmu::Reach; 2] = [mmu::Reach { from: 0, to: 0x4000, writable: false }, mmu::Reach { from: 0x4000, to: POOL_NEEDED, writable: true }];
/// What the output regions and the guard hold before each job.
pub const SENTINEL: u8 = 0xff;
const SIDE: usize = job::SIDE as usize;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub identity: [u32; 3], pub init_idle: u32, pub command_bytes: u32,
    pub done: bool, pub npu_ns: u64, pub cpu_ns: u64, pub to_simulation: f64, pub to_float64: f64, pub finite: bool, pub passed: bool,
    pub hang_reset: bool, pub rerun_done: bool, pub rerun_identical: bool, pub fe_debug: [u32; 4],
    pub channel_error_steps: u32, pub probe_bias_steps: Option<u32>, pub probe_weight_steps: Option<u32>, pub four_channels_steps: Option<u32>,
    /// The shapes run, those whose every output was within one step of the CPU's integer simulation, and those exact.
    pub shapes: u32, pub shapes_passed: u32, pub shapes_exact: u32,
    /// Jobs that wrote outside their output region (the guard to the pool's end, or the input).
    pub outside_writes: u32,
    /// The descriptor patches with which a stream of 16-bit weights came back as written, if any did (the fifteenth run).
    pub w16: Option<usize>,
    /// The int16 affine jobs' largest distance from float64: with 8-bit weights, and with 16-bit ones.
    pub int16_affine8: Option<f64>, pub int16_affine16: Option<f64>,
    /// Of the REACH_JOBS jobs aimed past what the core may reach, those its page tables stopped with nothing written past their own output.
    pub confined: u32,
}

fn rd(pool: *mut u8, at: usize) -> u8 { unsafe { core::ptr::read_volatile(pool.add(at)) } }
fn wr(pool: *mut u8, at: usize, v: u8) { unsafe { core::ptr::write_volatile(pool.add(at), v) } }
fn fill(pool: *mut u8, from: usize, to: usize, v: u8) { for at in from..to { wr(pool, at, v); } }

// One job from submit to its outcome: the deadline counts from the submit.
pub fn submit_and_wait(dev: &mut impl Device, e: &mut fe::Engine, address: u64, bytes: u32, timeout_ms: u64) -> (fe::Outcome, u64) {
    let start = dev.now_ns();
    if e.submit(dev, address, bytes, 0, timeout_ms).is_err() { return (fe::Outcome::Pending, 0); }
    loop {
        let elapsed = (dev.now_ns() - start) / 1_000_000;
        let outcome = e.check(dev, elapsed);
        dev.acknowledge();
        if outcome != fe::Outcome::Pending { return (outcome, dev.now_ns() - start); }
        dev.wait_event((timeout_ms.saturating_sub(elapsed)).max(1) as u32);
    }
}

// Says the access the core's page tables refused, if one was since the last call.
pub fn refusal(e: &mut fe::Engine, say: &mut Say) {
    if let Some((status, address)) = e.refused.take() { say(format_args!("ACCESS REFUSED BY THE PAGE TABLES: STATUS {:#x} AT {:#x}", status, address)); }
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
/// saturate. A per-channel shape's weights are requantized to one scale (Mesa's way); the simulation uses what the core
/// gets. A `wide` shape has 16-bit weights, 256 times as fine (178-DRV-0183).
#[derive(Clone, Copy, Debug)]
pub struct Shape { pub name: &'static str, pub side: u32, pub in_ch: u32, pub out_ch: u32, pub kernel: u32, pub stride: u32, pub pad: bool, pub relu: bool, pub depthwise: bool, pub per_channel: bool, pub wide: bool }
pub const fn shape(name: &'static str, side: u32, in_ch: u32, out_ch: u32, kernel: u32, stride: u32, pad: bool, relu: bool) -> Shape {
    Shape { name, side, in_ch, out_ch, kernel, stride, pad, relu, depthwise: false, per_channel: false, wide: false }
}
pub const fn depthwise(name: &'static str, side: u32, ch: u32, kernel: u32, pad: bool) -> Shape { Shape { depthwise: true, ..shape(name, side, ch, ch, kernel, 1, pad, false) } }
/// A shape with 16-bit weights.
pub const fn wide(s: Shape) -> Shape { Shape { wide: true, ..s } }
const fn per_channel(name: &'static str, side: u32, in_ch: u32, out_ch: u32, kernel: u32, pad: bool) -> Shape { Shape { per_channel: true, ..shape(name, side, in_ch, out_ch, kernel, 1, pad, false) } }
pub const SHAPES: [Shape; 13] = [shape("3X3 VALID 3>16", 16, 3, 16, 3, 1, false, false), shape("3X3 SAME 16>16 RELU", 16, 16, 16, 3, 1, true, true),
    shape("3X3 SAME 16>16", 16, 16, 16, 3, 1, true, false), shape("1X1 3>16", 16, 3, 16, 1, 1, false, false),
    shape("1X1 16>16", 16, 16, 16, 1, 1, false, false), shape("3X3 STRIDE 2 SAME 3>16", 32, 3, 16, 3, 2, true, false),
    depthwise("DEPTHWISE 3X3 SAME 16", 16, 16, 3, true), depthwise("DEPTHWISE 3X3 VALID 12", 16, 12, 3, false),
    per_channel("PER-CHANNEL 3X3 SAME 3>8", 16, 3, 8, 3, true), Shape { stride: 2, ..depthwise("DEPTHWISE 3X3 STRIDE 2 SAME 16", 16, 16, 3, true) },
    wide(shape("3X3 SAME 3>16, 16-BIT WEIGHTS", 16, 3, 16, 3, 1, true, false)), wide(depthwise("DEPTHWISE 3X3 SAME 16, 16-BIT WEIGHTS", 16, 16, 3, true)),
    wide(shape("5X5 STRIDE 2 SAME 3>12 RELU, 16-BIT WEIGHTS", 15, 3, 12, 5, 2, true, true))];
/// Two layers in one submit: the second reads the first's output.
pub const TWO_LAYERS: [Shape; 2] = [shape("TWO LAYERS: 3X3 SAME 3>16 RELU", 16, 3, 16, 3, 1, true, true), shape("THEN 1X1 16>16", 16, 16, 16, 1, 1, false, false)];
pub const SHAPE_QUANT: [job::Quant; 3] = [job::Quant { scale: 1.0 / 64.0, zero: 128 }, job::Quant { scale: 1.0 / 128.0, zero: 120 }, job::Quant { scale: 1.0 / 16.0, zero: 100 }];
/// Weight `n` of the shape's [oc][ic][ky][kx] (output channel `o`), its bias and its input byte `n` (planar).
pub fn shape_weight(n: usize, o: usize) -> u8 { (113 + (n * 29 + o * 7 + 3) % 15) as u8 }
pub fn shape_bias(o: usize) -> i32 { o as i32 * 100 - 700 }
pub fn shape_input(n: usize) -> u8 { ((n * 37 + 11) % 256) as u8 }
/// A `wide` shape's 16-bit weight, its scale and its bias's 256 times finer.
pub fn shape_weight16(n: usize, o: usize) -> i16 { (shape_weight(n, o) as i16 - 120) * 256 + ((n * 37 + o * 11) % 256) as i16 - 128 }
/// A layer's parameters as the interface takes them: weight `n` of a shape of `each` weights a channel, and a bias.
pub fn shape_weight_bytes(s: &Shape, n: usize, each: usize) -> ([u8; 2], usize) { if s.wide { (shape_weight16(n, n / each).to_le_bytes(), 2) } else { ([shape_weight(n, n / each), 0], 1) } }
pub fn shape_layer_bias(s: &Shape, o: usize) -> i32 { shape_bias(o) * if s.wide { 256 } else { 1 } }
/// A per-channel shape's weight scales and zero points.
pub fn shape_scale(o: usize) -> f32 { (1 + o % 4) as f32 / 256.0 }
pub fn shape_zero(o: usize) -> u8 { (113 + o % 7) as u8 }
/// A layer's quantization: its input is the layer before's output.
pub fn shape_quant(s: &Shape, layer: usize) -> [job::Quant; 3] {
    let weight = if s.wide { job::Quant { scale: SHAPE_QUANT[1].scale / 256.0, zero: 0 } } else { SHAPE_QUANT[1] };
    [SHAPE_QUANT[if layer == 0 { 0 } else { 2 }], weight, SHAPE_QUANT[2]]
}
/// Where a shape's parts lie: two descriptors and two coefficient regions in the head, the input, the first output (the
/// second job's input) and the second output, then the guard to the pool's end.
pub const SHAPE_HEAD: usize = 0x6000;
pub const SHAPE_DESCRIPTORS: [usize; 2] = [0x1000, 0x1100];
pub const SHAPE_COEFFICIENTS: [usize; 2] = [0x2000, 0x4000];
pub const SHAPE_INPUT: usize = 0x6000;
pub const SHAPE_OUTPUTS: [usize; 2] = [0x8000, 0xa000];
const MAX_WEIGHTS: usize = 16 * 16 * 9;
const MAX_TENSOR: usize = 16 * 16 * 16;
/// A descriptor field a probe sets after the build: word, shift, width, value.
pub type Patch = (usize, u32, u32, u32);

/// How a value halfway between two steps is rounded: away from zero (C's round), up, to even, down. The sixth board run's
/// outputs differed by one step from a simulation that rounded away from zero; the seventh's matched rounding to even at
/// every output (178-DRV-0154), which the simulation now does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding { Away, HalfUp, HalfEven, HalfDown }
pub const ROUNDINGS: [Rounding; 4] = [Rounding::Away, Rounding::HalfUp, Rounding::HalfEven, Rounding::HalfDown];
fn floor(v: f64) -> f64 { let t = v as i64 as f64; if t > v { t - 1.0 } else { t } }
pub fn round_with(v: f64, m: Rounding) -> f64 {
    match m {
        Rounding::Away => job::libm_round(v),
        Rounding::HalfUp => floor(v + 0.5),
        Rounding::HalfDown => -floor(-v + 0.5),
        Rounding::HalfEven => job::round_half_even(v),
    }
}

// The integer simulation of convolution `c` at output (o, y, x), padded as `Conv::pad_before` says; outside the image it
// reads the input zero point. `transposed` swaps the kernel's x and y.
pub fn conv_sim(c: &job::Conv, input: &dyn Fn(usize, usize, usize) -> u8, o: usize, y: usize, x: usize, transposed: bool, m: Rounding) -> u8 {
    let (k, w, h, stride) = (c.kernel as usize, c.width as usize, c.height as usize, c.stride as usize);
    let ic = if c.depthwise { 1 } else { c.in_ch as usize };
    let before = |n: u32| c.pad_before(n) as isize;
    let zi = c.input.zero as i64;
    let mut acc = c.bias[o] as i64;
    for z in 0..ic { for ky in 0..k { for kx in 0..k {
        let (iy, ix) = ((y * stride + ky) as isize - before(c.height), (x * stride + kx) as isize - before(c.width));
        let zc = if c.depthwise { o } else { z };
        let v = if iy >= 0 && ix >= 0 && (iy as usize) < h && (ix as usize) < w { input(zc, iy as usize, ix as usize) as i64 } else { zi };
        let (a, b) = if transposed { (kx, ky) } else { (ky, kx) };
        acc += c.weight_at(((o * ic + z) * k + a) * k + b) as i64 * (v - zi);
    } } }
    let rounded = if m == Rounding::HalfEven { job::requantize_sum(acc, c.conv_scale()) as f64 } else { round_with(acc as f64 * c.conv_scale() as f64, m) };
    let mut out = rounded + c.output.zero as f64;
    if c.relu { out = out.max(c.output.zero as f64); }
    out.clamp(0.0, 255.0) as u8
}
pub fn shape_out_side(s: &Shape) -> usize {
    let (side, k) = (s.side as usize, s.kernel as usize);
    if s.stride == 2 { if s.pad { side.div_ceil(2) } else { (side - k) / 2 + 1 } } else if s.pad { side } else { side + 1 - k }
}

/// A checked layer: exact outputs, outputs, the largest error in steps, outputs equal to the kernel-transposed
/// simulation, outputs equal under each rounding, and the first 8 got and simulated.
#[derive(Clone, Copy, Default)]
struct Checked { exact: usize, total: usize, worst: u32, transposed: usize, rounding: [usize; 4], got8: [u8; 8], sim8: [u8; 8] }
impl Checked {
    fn add(self, b: Checked) -> Checked {
        Checked { exact: self.exact + b.exact, total: self.total + b.total, worst: self.worst.max(b.worst), transposed: self.transposed + b.transposed,
            rounding: core::array::from_fn(|i| self.rounding[i] + b.rounding[i]), got8: b.got8, sim8: b.sim8 }
    }
}
// Layer `l`'s outputs against the simulation of `input`; the simulation kept in `keep` for the next layer.
fn shape_check(pool: *mut u8, s: &Shape, c: &job::Conv, l: usize, input: &dyn Fn(usize, usize, usize) -> u8, mut keep: Option<&mut [u8]>) -> Checked {
    let side = shape_out_side(s);
    let mut k = Checked::default();
    for o in 0..s.out_ch as usize { for y in 0..side { for x in 0..side {
        let i = (o * side + y) * side + x;
        let want = conv_sim(c, input, o, y, x, false, Rounding::HalfEven);
        if let Some(keep) = keep.as_deref_mut() { keep[i] = want; }
        let got = rd(pool, SHAPE_OUTPUTS[l] + i);
        let d = (got as i32 - want as i32).unsigned_abs();
        k.total += 1; k.exact += (d == 0) as usize; k.worst = k.worst.max(d);
        k.transposed += if s.kernel > 1 { (got == conv_sim(c, input, o, y, x, true, Rounding::HalfEven)) as usize } else { (d == 0) as usize };
        for (n, m) in ROUNDINGS.into_iter().enumerate() { k.rounding[n] += (got == if m == Rounding::HalfEven { want } else { conv_sim(c, input, o, y, x, false, m) }) as usize; }
        if i < 8 { k.got8[i] = got; k.sim8[i] = want; }
    } } }
    k
}

// A layer's weights and biases (a per-channel one requantized into them) and its convolution as the simulation reads it.
fn shape_layer<'a>(s: &Shape, l: usize, w: &'a mut [u8], bias: &'a mut [i32], raw: &'a mut [u8]) -> Result<job::Conv<'a>, job::Refused> {
    let n = (s.out_ch * (if s.depthwise { 1 } else { s.in_ch }) * s.kernel * s.kernel) as usize;
    let o = s.out_ch as usize;
    let q = shape_quant(s, l);
    let original: [i32; 16] = core::array::from_fn(|o| shape_layer_bias(s, o));
    let conv = |weight: job::Quant, weights: job::Weights<'a>, bias: &'a [i32]| job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel,
        pad: s.pad, relu: s.relu, stride: s.stride, depthwise: s.depthwise, fc: false, input: q[0], weight, output: q[2], weights, bias };
    let weight = if s.per_channel {
        let scales: [f32; 16] = core::array::from_fn(shape_scale);
        let zeros: [u8; 16] = core::array::from_fn(shape_zero);
        for i in 0..n { raw[i] = shape_weight(i, i / (n / o)); }
        let user = job::Conv { weights: job::Weights::Bits8(&raw[..n]), bias: &original[..o], ..conv(q[1], job::Weights::Bits8(&[]), &[]) };
        job::requantize(&user, &job::PerChannel { scales: &scales[..o], zeros: &zeros[..o] }, &mut w[..n], &mut bias[..o])?
    } else {
        for i in 0..n { let (bytes, size) = shape_weight_bytes(s, i, n / o); w[size * i..size * (i + 1)].copy_from_slice(&bytes[..size]); }
        bias[..o].copy_from_slice(&original[..o]);
        q[1]
    };
    Ok(conv(weight, if s.wide { job::Weights::Bits16(&w[..2 * n]) } else { job::Weights::Bits8(&w[..n]) }, &bias[..o]))
}

// One shape (one or two layers) built (with `patches` in its first descriptor), run and checked; counted unless a probe.
#[allow(clippy::too_many_arguments)]
fn shape_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, layers: &[Shape], patches: &[Patch], tag: &str, count: bool, r: &mut Report, say: &mut Say) {
    let mut w = [[0u8; 2 * MAX_WEIGHTS]; 2];
    let mut raw = [[0u8; MAX_WEIGHTS]; 2];
    let mut bias = [[0i32; 16]; 2];
    let first = layers[0];
    let two = layers.len() == 2;
    let (w0, w1) = w.split_at_mut(1);
    let (r0, r1) = raw.split_at_mut(1);
    let (b0, b1) = bias.split_at_mut(1);
    let c0 = match shape_layer(&first, 0, &mut w0[0], &mut b0[0], &mut r0[0]) { Ok(c) => c, Err(why) => { say(format_args!("{}: NOT BUILT: {:?}", first.name, why)); return } };
    let c1 = if two { match shape_layer(&layers[1], 1, &mut w1[0], &mut b1[0], &mut r1[0]) { Ok(c) => Some(c), Err(why) => { say(format_args!("{}: NOT BUILT: {:?}", layers[1].name, why)); return } } } else { None };
    fill(pool, 0, SHAPE_HEAD, 0);
    fill(pool, SHAPE_OUTPUTS[0], POOL_NEEDED, SENTINEL);
    let image = |z: usize, y: usize, x: usize| shape_input((z * first.side as usize + y) * first.side as usize + x);
    for i in 0..(first.side * first.side * first.in_ch) as usize { wr(pool, SHAPE_INPUT + i, shape_input(i)); }
    let op0 = job::Op { conv: c0, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[0], coefficients: SHAPE_COEFFICIENTS[0], input: SHAPE_INPUT, output: SHAPE_OUTPUTS[0] } };
    let head = unsafe { core::slice::from_raw_parts_mut(pool, SHAPE_HEAD) };
    let built = match c1 {
        Some(c1) => job::build_ops(&job::A733, &[op0, job::Op { conv: c1, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[1], coefficients: SHAPE_COEFFICIENTS[1], input: SHAPE_OUTPUTS[0], output: SHAPE_OUTPUTS[1] } }], base, POOL_NEEDED, head),
        None => job::build_ops(&job::A733, &[op0], base, POOL_NEEDED, head),
    };
    let bytes = match built { Ok(b) => b, Err(why) => { say(format_args!("{}{}: NOT BUILT: {:?}", first.name, tag, why)); return } };
    patch(pool, SHAPE_DESCRIPTORS[0], patches);
    if count { r.shapes += 1; }
    let (outcome, ns) = submit_and_wait(dev, e, base, bytes, JOB_TIMEOUT_MS);
    if matches!(outcome, fe::Outcome::Reset { .. }) { let _ = e.init(dev); }
    if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("{}{}: {:?} AFTER {} US", first.name, tag, outcome, ns / 1000)); refusal(e, say); return; }
    // The CPU's simulation, layer by layer: the first layer's simulated outputs feed the second's.
    let start = dev.now_ns();
    let mut mid = [0u8; MAX_TENSOR];
    let a = shape_check(pool, &first, &c0, 0, &image, if two { Some(&mut mid[..]) } else { None });
    let k = match (two, c1) {
        (true, Some(c1)) => {
            let side = layers[1].side as usize;
            let input = |z: usize, y: usize, x: usize| mid[(z * side + y) * side + x];
            a.add(shape_check(pool, &layers[1], &c1, 1, &input, None))
        }
        _ => a,
    };
    let cpu_ns = dev.now_ns() - start;
    // Nothing past each output, up to the next region or the pool's end.
    let end = |l: usize, s: &Shape| { let side = shape_out_side(s); SHAPE_OUTPUTS[l] + side * side * s.out_ch as usize };
    let mut stray = (end(0, &first)..SHAPE_OUTPUTS[1]).filter(|&a| rd(pool, a) != SENTINEL).count();
    let from = if two { end(1, &layers[1]) } else { SHAPE_OUTPUTS[1] };
    stray += (from..POOL_NEEDED).filter(|&a| rd(pool, a) != SENTINEL).count();
    let pass = k.worst <= 1 && stray == 0;
    if count { r.outside_writes += (stray > 0) as u32; r.shapes_passed += pass as u32; r.shapes_exact += (k.exact == k.total && stray == 0) as u32; }
    say(format_args!("{}{}: DONE IN {} US, CPU {} US; EXACT {}/{}, MAX ERROR {} STEPS, KERNEL TRANSPOSED {}/{}, STRAY {}: {}",
        first.name, tag, ns / 1000, cpu_ns / 1000, k.exact, k.total, k.worst, k.transposed, k.total, stray, if pass { "PASS" } else { "FAIL" }));
    say(format_args!("{}{} ROUNDING: AWAY {}, HALF-UP {}, HALF-EVEN {}, HALF-DOWN {} OF {}", first.name, tag, k.rounding[0], k.rounding[1], k.rounding[2], k.rounding[3], k.total));
    if !pass { say(format_args!("{}{} OUTPUTS: GOT {:?} SIM {:?}", first.name, tag, k.got8, k.sim8)); }
}

struct Writer<'a> { buf: &'a mut [u8], len: usize }
impl core::fmt::Write for Writer<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let b = s.as_bytes();
        if self.len + b.len() > self.buf.len() { return Err(core::fmt::Error); }
        self.buf[self.len..self.len + b.len()].copy_from_slice(b);
        self.len += b.len();
        Ok(())
    }
}

// Sets `patches` in the descriptor at `at`.
fn patch(pool: *mut u8, at: usize, patches: &[Patch]) {
    for &(word, shift, width, value) in patches {
        let mut v = u32::from_le_bytes(core::array::from_fn(|b| rd(pool, at + 4 * word + b)));
        let mask = if width == 32 { !0 } else { ((1u32 << width) - 1) << shift };
        v = (v & !mask) | ((value << shift) & mask);
        for (b, byte) in v.to_le_bytes().into_iter().enumerate() { wr(pool, at + 4 * word + b, byte); }
    }
}

/// A probe's identity job: 1x1 on two 16x16 channels, weight 2 at scale 0.5, zero points 0, bias 0.
fn probe_job_with(pool: *mut u8, base: u64, c: &job::Conv, patches: &[Patch]) -> Option<u32> {
    let c = *c;
    fill(pool, 0, SHAPE_HEAD, 0);
    fill(pool, SHAPE_OUTPUTS[0], POOL_NEEDED, SENTINEL);
    let op = job::Op { conv: c, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[0], coefficients: SHAPE_COEFFICIENTS[0], input: SHAPE_INPUT, output: SHAPE_OUTPUTS[0] } };
    let bytes = job::build_ops(&job::A733, &[op], base, POOL_NEEDED, unsafe { core::slice::from_raw_parts_mut(pool, SHAPE_HEAD) }).ok()?;
    patch(pool, SHAPE_DESCRIPTORS[0], patches);
    Some(bytes)
}
fn probe_submit(dev: &mut impl Device, e: &mut fe::Engine, base: u64, bytes: u32) -> (fe::Outcome, u64) {
    let (outcome, ns) = submit_and_wait(dev, e, base, bytes, JOB_TIMEOUT_MS);
    if matches!(outcome, fe::Outcome::Reset { .. }) { let _ = e.init(dev); }
    (outcome, ns)
}

/// An int16 job (data types 4 in and out, strides in bytes) of `c`'s shape at the probes' layout, kernel type `kernel`: its
/// stream `c`'s 8-bit one with six-byte biases, or 16-bit weights (zero point 0) with `bias` (`job::coefficients16`);
/// then `extra` patched into the descriptor. Returns the command bytes.
pub enum Stream16<'a> { Bits8, Bits16 { weights: &'a [i16], bias: &'a [i64] } }
fn int16_job(pool: *mut u8, base: u64, c: &job::Conv, s: &Stream16, kernel: u32, extra: &[Patch]) -> Option<u32> {
    let (w, h, ow, oh) = (c.width, c.height, c.out_width(), c.out_height());
    let p: [Patch; 10] = [(1, 0, 2, kernel & 3), (15, 19, 1, kernel >> 2), (1, 2, 2, 0), (15, 20, 1, 1), (1, 4, 2, 0), (15, 21, 1, 1),
        (16, 0, 16, 2 * w), (16, 16, 16, 2 * w * h), (17, 0, 16, 2 * ow), (8, 16, 16, 2 * ow * oh)];
    let bytes = probe_job_with(pool, base, c, &p)?;
    let at = SHAPE_COEFFICIENTS[0];
    let mut scratch = [0u8; 2048];
    let end = match *s {
        Stream16::Bits8 => {
            let end = job::coefficients(&job::A733, c, &mut scratch).ok()?;
            job::widen_biases(&mut scratch, end, c.out_ch).ok()?
        }
        Stream16::Bits16 { weights, bias } => job::coefficients16(&job::A733, c, |i| weights[i], |oc| bias[oc], &mut scratch).ok()?,
    };
    fill(pool, at, SHAPE_COEFFICIENTS[1], 0);
    for (i, &v) in scratch[..end].iter().enumerate() { wr(pool, at + i, v); }
    // The kernel cache's end for this stream, as `job::descriptor` places it.
    let kernel_end = ((0x800 + end as u32).div_ceil(128) * 128).min(job::A733.sram).max(0xa00);
    patch(pool, SHAPE_DESCRIPTORS[0], &[(12, 0, 32, kernel_end)]);
    patch(pool, SHAPE_DESCRIPTORS[0], extra);
    Some(bytes)
}
fn i16_at(pool: *mut u8, at: usize) -> i32 { i16::from_le_bytes([rd(pool, at), rd(pool, at + 1)]) as i32 }
fn put_i16(pool: *mut u8, at: usize, v: i16) { for (k, b) in v.to_le_bytes().into_iter().enumerate() { wr(pool, at + k, b); } }
fn clamp16(v: f64) -> i32 { v.clamp(-32768.0, 32767.0) as i32 }

/// The fifteenth run's int16 probes (2026-12-17). The thirteenth and fourteenth: every stream with the header's bit16
/// flag hung, two bytes or one value a weight. ACUITY's int16 compiles then showed the form (`job::coefficients16`):
/// each value's low byte raw, its high byte coded. Two 16x16 int16 channels (300 + 13i and 5000 + 7i), data types 4:
/// the 8-bit stream with six-byte biases as before, then channel 0's kernel (258, 0) and channel 1's (0, -3) at scale
/// 1/256 in that form, kernel type 4, with the descriptor as the builder writes it and then with the bits ACUITY's int16
/// descriptor sets beside (W16_EXTRA). Each job is counted against its weights as written; a hang is the deadline's reset.
pub const W16: [i16; 4] = [258, 0, 0, -3];
/// Where ACUITY's int16 descriptor of 2026-12-17 differs from the builder's beyond types, strides and scale (word, shift,
/// width, value): word 0's bit 30 and word 18's bit 28 (set in its uint8 one too) and word 28 (0 for int16, 0x80000000 in
/// its uint8 one, the builder's 0x3ffffff).
pub const W16_EXTRA: [Patch; 3] = [(0, 30, 1, 1), (18, 28, 1, 1), (28, 0, 32, 0)];
pub fn int16_value(ch: usize, i: usize) -> i32 { if ch == 0 { (300 + 13 * i) as i32 } else { (5000 + 7 * i) as i32 } }
/// What channel `ch` of a probe should hold at `i` for kernels `w` (row per output channel) at `scale`.
pub fn int16_expected(w: &[i16; 4], scale: f64, ch: usize, i: usize) -> i32 {
    let acc = w[2 * ch] as i64 * int16_value(0, i) as i64 + w[2 * ch + 1] as i64 * int16_value(1, i) as i64;
    clamp16(job::round_half_even(acc as f64 * scale))
}
fn int16_probe(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, r: &mut Report, say: &mut Say) {
    let in_at = |ch: usize, i: usize| SHAPE_INPUT + 512 * ch + 2 * i;
    let out_at = |ch: usize, i: usize| SHAPE_OUTPUTS[0] + 512 * ch + 2 * i;
    let q = |ws: f32| [job::Quant { scale: 1.0, zero: 0 }, job::Quant { scale: ws, zero: 0 }, job::Quant { scale: 1.0, zero: 0 }];
    let mut run = |name: &str, c: &job::Conv, s: &Stream16, kernel: u32, extra: &[Patch], w: &[i16; 4]| -> Option<[usize; 2]> {
        let Some(bytes) = int16_job(pool, base, c, s, kernel, extra) else { say(format_args!("INT16 {}: NOT BUILT", name)); return None };
        let scale = job::descriptor_scale(&descriptor_words(pool));
        for ch in 0..2 { for i in 0..256 { put_i16(pool, in_at(ch, i), int16_value(ch, i) as i16); } }
        let (outcome, ns) = probe_submit(dev, e, base, bytes);
        let n: [usize; 2] = core::array::from_fn(|ch| (0..256).filter(|&i| i16_at(pool, out_at(ch, i)) == int16_expected(w, scale, ch, i)).count());
        say(format_args!("INT16 {}: {:?} {} US; AS WRITTEN {} {} OF 256; WORDS {} {} {} {}", name, outcome, ns / 1000, n[0], n[1],
            i16_at(pool, out_at(0, 0)), i16_at(pool, out_at(0, 1)), i16_at(pool, out_at(1, 0)), i16_at(pool, out_at(1, 1))));
        Some(n)
    };
    let w8 = [2u8, 0, 0, 2];
    let c8 = job::Conv::pointwise(16, 16, 2, 2, q(0.5), &w8, &[0, 0]);
    run("8-BIT STREAM, KERNEL 4", &c8, &Stream16::Bits8, 4, &[], &[2, 0, 0, 2]);
    let zeros = [0u8; 4];
    let c = job::Conv::pointwise(16, 16, 2, 2, q(1.0 / 256.0), &zeros, &[0, 0]);
    for (n, (name, extra)) in [("16-BIT WEIGHTS 258 AND -3", &[][..]), ("16-BIT WEIGHTS 258 AND -3, ACUITY'S BITS", &W16_EXTRA[..])].into_iter().enumerate() {
        let got = run(name, &c, &Stream16::Bits16 { weights: &W16, bias: &[0, 0] }, 4, extra, &W16);
        if r.w16.is_none() && got == Some([256, 256]) { r.w16 = Some(n); }
    }
}

/// The int16 affine (178-MOB-0024's transform on its 1024 points, as four 16x16 jobs of three channels): int16 inputs and
/// outputs, symmetric, over the 12-10 ranges; weights 8-bit as the first job's, or 16-bit symmetric in `order`. Returns
/// (largest |NPU - float64|, outputs equal to the CPU's simulation, largest steps from it, slowest job in us, stray bytes).
pub const INT16_BOUND: f64 = 0.01;
pub fn int16_scales() -> (f32, f32) {
    let m = |r: (f64, f64)| r.0.abs().max(r.1.abs()) as f32 / 32767.0;
    (m(job::INPUT_RANGE), m(job::OUTPUT_RANGE))
}
pub fn affine16() -> ([i16; 9], [i64; 3], f32) {
    let wmax = job::MATRIX.iter().flatten().fold(0.0f64, |a, &v| a.max(v.abs()));
    let sw = (wmax / 32767.0) as f32;
    let (si, _) = int16_scales();
    let w = core::array::from_fn(|i| job::libm_round(job::MATRIX[i / 3][i % 3] / sw as f64) as i16);
    let b = core::array::from_fn(|r| job::libm_round(job::BIAS[r] / (si as f64 * sw as f64)) as i64);
    (w, b, sw)
}
fn int16_affine(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, w16: Option<usize>) -> Option<(f64, u32, u32, u64, usize)> {
    let a = job::affine();
    let (si, so) = int16_scales();
    let (w16s, b16, sw16) = affine16();
    let b8: [i32; 3] = core::array::from_fn(|r| job::libm_round(job::BIAS[r] / (si as f64 * a.weight.scale as f64)) as i32);
    let qi = job::Quant { scale: si, zero: 0 };
    let qo = job::Quant { scale: so, zero: 0 };
    let zeros = [0u8; 9];
    let c = match w16 {
        None => job::Conv::pointwise(16, 16, 3, 3, [qi, a.weight, qo], &a.weights, &b8),
        Some(_) => job::Conv::pointwise(16, 16, 3, 3, [qi, job::Quant { scale: sw16, zero: 0 }, qo], &zeros, &[0, 0, 0]),
    };
    let s = match w16 { None => Stream16::Bits8, Some(_) => Stream16::Bits16 { weights: &w16s, bias: &b16 } };
    let kernel = if w16.is_some() { 4 } else { 0 };
    let extra: &[Patch] = if w16 == Some(1) { &W16_EXTRA } else { &[] };
    let (mut worst, mut exact, mut steps, mut slowest, mut stray) = (0.0f64, 0u32, 0u32, 0u64, 0usize);
    let mut it = job::points();
    for _ in 0..4 {
        let bytes = int16_job(pool, base, &c, &s, kernel, extra)?;
        let scale = job::descriptor_scale(&descriptor_words(pool));
        let mut pts = [[0.0f64; 3]; 256];
        for (i, slot) in pts.iter_mut().enumerate() {
            *slot = it.next()?;
            for k in 0..3 { put_i16(pool, SHAPE_INPUT + 512 * k + 2 * i, clamp16(job::libm_round(slot[k] / si as f64)) as i16); }
        }
        let (outcome, ns) = probe_submit(dev, e, base, bytes);
        if !matches!(outcome, fe::Outcome::Done(_)) { return None; }
        slowest = slowest.max(ns / 1000);
        stray += (SHAPE_OUTPUTS[0] + 3 * 512..POOL_NEEDED).filter(|&at| rd(pool, at) != SENTINEL).count();
        for (i, p) in pts.iter().enumerate() {
            let x: [i64; 3] = core::array::from_fn(|k| i16_at(pool, SHAPE_INPUT + 512 * k + 2 * i) as i64);
            let f = job::reference(*p);
            for oc in 0..3 {
                let acc: i64 = match w16 {
                    None => b8[oc] as i64 + (0..3).map(|k| (a.weights[3 * oc + k] as i64 - a.weight.zero as i64) * x[k]).sum::<i64>(),
                    Some(_) => b16[oc] + (0..3).map(|k| w16s[3 * oc + k] as i64 * x[k]).sum::<i64>(),
                };
                let sim = clamp16(job::round_half_even(acc as f64 * scale));
                let got = i16_at(pool, SHAPE_OUTPUTS[0] + 512 * oc + 2 * i);
                exact += (got == sim) as u32;
                steps = steps.max((got - sim).unsigned_abs());
                worst = worst.max((got as f64 * so as f64 - f[oc]).abs());
            }
        }
    }
    Some((worst, exact, steps, slowest, stray))
}
fn descriptor_words(pool: *mut u8) -> [u32; job::DESCRIPTOR_WORDS] {
    core::array::from_fn(|i| u32::from_le_bytes(core::array::from_fn(|b| rd(pool, SHAPE_DESCRIPTORS[0] + 4 * i + b))))
}

/// A fully connected layer (178-DRV-0155): 256 inputs to 16 outputs, Mesa's lowering, against the simulation.
fn fc_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, r: &mut Report, say: &mut Say) {
    let mut w = [0u8; 4096];
    for (i, slot) in w.iter_mut().enumerate() { *slot = shape_weight(i, i / 256); }
    let b: [i32; 16] = core::array::from_fn(shape_bias);
    let c = job::Conv { width: 256, height: 1, in_ch: 1, out_ch: 16, kernel: 1, pad: false, relu: false, stride: 1, depthwise: false, fc: true,
        input: SHAPE_QUANT[0], weight: SHAPE_QUANT[1], output: SHAPE_QUANT[2], weights: job::Weights::Bits8(&w), bias: &b };
    fill(pool, 0, SHAPE_HEAD, 0);
    fill(pool, SHAPE_OUTPUTS[0], POOL_NEEDED, SENTINEL);
    for i in 0..256 { wr(pool, SHAPE_INPUT + i, shape_input(i)); }
    let op = job::Op { conv: c, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[0], coefficients: SHAPE_COEFFICIENTS[0], input: SHAPE_INPUT, output: SHAPE_OUTPUTS[0] } };
    let Ok(bytes) = job::build_ops(&job::A733, &[op], base, POOL_NEEDED, unsafe { core::slice::from_raw_parts_mut(pool, SHAPE_HEAD) }) else { say(format_args!("FULLY CONNECTED: NOT BUILT")); return };
    r.shapes += 1;
    let (outcome, ns) = probe_submit(dev, e, base, bytes);
    if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("FULLY CONNECTED 256>16: {:?} AFTER {} US", outcome, ns / 1000)); return; }
    let (zi, zw) = (SHAPE_QUANT[0].zero as i64, SHAPE_QUANT[1].zero as i64);
    let (mut exact, mut worst) = (0, 0u32);
    let mut got8 = [0u8; 8];
    for o in 0..16 {
        let acc = b[o] as i64 + (0..256).map(|i| (w[o * 256 + i] as i64 - zw) * (shape_input(i) as i64 - zi)).sum::<i64>();
        let want = (job::round_half_even(acc as f64 * c.conv_scale() as f64) + SHAPE_QUANT[2].zero as f64).clamp(0.0, 255.0) as u8;
        let got = rd(pool, SHAPE_OUTPUTS[0] + o);
        if o < 8 { got8[o] = got; }
        let d = (got as i32 - want as i32).unsigned_abs();
        exact += (d == 0) as u32; worst = worst.max(d);
    }
    let stray = (SHAPE_OUTPUTS[0] + 16..POOL_NEEDED).filter(|&a| rd(pool, a) != SENTINEL).count();
    let pass = worst <= 1 && stray == 0;
    r.shapes_passed += pass as u32; r.shapes_exact += (exact == 16 && stray == 0) as u32; r.outside_writes += (stray > 0) as u32;
    say(format_args!("FULLY CONNECTED 256>16: DONE IN {} US; EXACT {}/16, MAX ERROR {} STEPS, STRAY {}, FIRST {:?}: {}", ns / 1000, exact, worst, stray, got8, if pass { "PASS" } else { "FAIL" }));
}

/// Tiling in bands (178-DRV-0155): a 3x3 "same" 16>16 convolution of a 48x48 image (36 KiB in, past the pool's 8 KiB
/// regions) as six jobs of 8 output rows. Each band's input is its rows and a row of halo above and below, padded by the
/// CPU with the input zero point at the image's edges (a valid 3x3 job on 50 x 10); every output against the whole
/// image's simulation.
pub const BAND_SIDE: usize = 48;
pub const BAND_ROWS: usize = 8;
fn band_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, r: &mut Report, say: &mut Say) {
    let mut w = [0u8; MAX_WEIGHTS];
    for (i, slot) in w.iter_mut().enumerate() { *slot = shape_weight(i, i / 144); }
    let b: [i32; 16] = core::array::from_fn(shape_bias);
    let q = SHAPE_QUANT;
    let whole = job::Conv { width: BAND_SIDE as u32, height: BAND_SIDE as u32, in_ch: 16, out_ch: 16, kernel: 3, pad: true, relu: false, stride: 1, depthwise: false, fc: false,
        input: q[0], weight: q[1], output: q[2], weights: job::Weights::Bits8(&w), bias: &b };
    let band = job::Conv { width: BAND_SIDE as u32 + 2, height: BAND_ROWS as u32 + 2, pad: false, ..whole };
    let image = |z: usize, y: usize, x: usize| shape_input((z * BAND_SIDE + y) * BAND_SIDE + x);
    let (mut exact, mut worst, mut slowest, mut stray) = (0usize, 0u32, 0u64, 0usize);
    r.shapes += 1;
    for n in 0..BAND_SIDE / BAND_ROWS {
        let y0 = n * BAND_ROWS;
        fill(pool, 0, SHAPE_HEAD, 0);
        fill(pool, SHAPE_OUTPUTS[0], POOL_NEEDED, SENTINEL);
        let (bw, bh) = (BAND_SIDE + 2, BAND_ROWS + 2);
        for z in 0..16 { for y in 0..bh { for x in 0..bw {
            let (iy, ix) = ((y0 + y) as isize - 1, x as isize - 1);
            let v = if iy >= 0 && ix >= 0 && (iy as usize) < BAND_SIDE && (ix as usize) < BAND_SIDE { image(z, iy as usize, ix as usize) } else { q[0].zero };
            wr(pool, SHAPE_INPUT + (z * bh + y) * bw + x, v);
        } } }
        let op = job::Op { conv: band, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[0], coefficients: SHAPE_COEFFICIENTS[0], input: SHAPE_INPUT, output: SHAPE_OUTPUTS[0] } };
        let Ok(bytes) = job::build_ops(&job::A733, &[op], base, POOL_NEEDED, unsafe { core::slice::from_raw_parts_mut(pool, SHAPE_HEAD) }) else { say(format_args!("BANDS: NOT BUILT")); return };
        let (outcome, ns) = probe_submit(dev, e, base, bytes);
        if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("BANDS: BAND {} {:?} AFTER {} US", n, outcome, ns / 1000)); return; }
        slowest = slowest.max(ns);
        for o in 0..16 { for y in 0..BAND_ROWS { for x in 0..BAND_SIDE {
            let got = rd(pool, SHAPE_OUTPUTS[0] + (o * BAND_ROWS + y) * BAND_SIDE + x);
            let want = conv_sim(&whole, &image, o, y0 + y, x, false, Rounding::HalfEven);
            let d = (got as i32 - want as i32).unsigned_abs();
            exact += (d == 0) as usize; worst = worst.max(d);
        } } }
        stray += (SHAPE_OUTPUTS[0] + 16 * BAND_ROWS * BAND_SIDE..POOL_NEEDED).filter(|&a| rd(pool, a) != SENTINEL).count();
    }
    let total = 16 * BAND_SIDE * BAND_SIDE;
    let pass = worst <= 1 && stray == 0;
    r.shapes_passed += pass as u32; r.shapes_exact += (exact == total && stray == 0) as u32; r.outside_writes += (stray > 0) as u32;
    say(format_args!("BANDS 48X48X16 3X3 SAME IN {} JOBS OF {} ROWS: EXACT {}/{}, MAX ERROR {} STEPS, SLOWEST {} US, STRAY {}: {}",
        BAND_SIDE / BAND_ROWS, BAND_ROWS, exact, total, worst, slowest / 1000, stray, if pass { "PASS" } else { "FAIL" }));
}

/// The addition (178-DRV-0155): Mesa's plain form, a 1x1 job over a's four channels then b's, against its simulation
/// (exact under rounding to even) and, for information, against a + b requantized.
fn add_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, r: &mut Report, say: &mut Say) {
    let (qa, qb, qo) = (SHAPE_QUANT[0], job::Quant { scale: 1.0 / 32.0, zero: 100 }, job::Quant { scale: 1.0 / 16.0, zero: 90 });
    let (mut w, mut b) = ([0u8; 32], [0i32; 4]);
    let Ok(c) = job::lower_add(16, 16, 4, qa, qb, qo, &mut w, &mut b) else { say(format_args!("ADDITION: NOT LOWERED")); return };
    fill(pool, 0, SHAPE_HEAD, 0);
    fill(pool, SHAPE_OUTPUTS[0], POOL_NEEDED, SENTINEL);
    let byte = |i: usize| if i < 1024 { shape_input(i) } else { shape_input(7 * i + 3) };
    for i in 0..2048 { wr(pool, SHAPE_INPUT + i, byte(i)); }
    let op = job::Op { conv: c, layout: job::Layout { descriptor: SHAPE_DESCRIPTORS[0], coefficients: SHAPE_COEFFICIENTS[0], input: SHAPE_INPUT, output: SHAPE_OUTPUTS[0] } };
    let Ok(bytes) = job::build_ops(&job::A733, &[op], base, POOL_NEEDED, unsafe { core::slice::from_raw_parts_mut(pool, SHAPE_HEAD) }) else { say(format_args!("ADDITION: NOT BUILT")); return };
    r.shapes += 1;
    let (outcome, ns) = probe_submit(dev, e, base, bytes);
    if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("ADDITION 16X16X4: {:?} AFTER {} US", outcome, ns / 1000)); return; }
    let input = |z: usize, y: usize, x: usize| byte((z * 16 + y) * 16 + x);
    let (mut exact, mut worst, mut to_sum) = (0, 0u32, 0u32);
    for o in 0..4 { for y in 0..16 { for x in 0..16 {
        let got = rd(pool, SHAPE_OUTPUTS[0] + (o * 16 + y) * 16 + x);
        let want = conv_sim(&c, &input, o, y, x, false, Rounding::HalfEven);
        let d = (got as i32 - want as i32).unsigned_abs();
        exact += (d == 0) as u32; worst = worst.max(d);
        let sum = qa.scale as f64 * (input(o, y, x) as f64 - qa.zero as f64) + qb.scale as f64 * (input(o + 4, y, x) as f64 - qb.zero as f64);
        let q = (job::round_half_even(sum / qo.scale as f64) + qo.zero as f64).clamp(0.0, 255.0) as u8;
        to_sum = to_sum.max((got as i32 - q as i32).unsigned_abs());
    } } }
    let stray = (SHAPE_OUTPUTS[0] + 1024..POOL_NEEDED).filter(|&a| rd(pool, a) != SENTINEL).count();
    let pass = worst <= 1 && stray == 0;
    r.shapes_passed += pass as u32; r.shapes_exact += (exact == 1024 && stray == 0) as u32; r.outside_writes += (stray > 0) as u32;
    say(format_args!("ADDITION 16X16X4: DONE IN {} US; EXACT {}/1024, MAX ERROR {} STEPS; FROM A+B REQUANTIZED AT MOST {} STEPS; STRAY {}: {}",
        ns / 1000, exact, worst, to_sum, stray, if pass { "PASS" } else { "FAIL" }));
}

/// The probes: the bias alone (weights at their zero point), one weight per channel, four input channels.
// Biases that drive channel 0 below 0 and channel 2 above 255: saturation shows as 0 and 255, a wrap as 248 and 10.
pub const PROBE_BIAS: [i32; 3] = [-25000, 20000, 160000];
// The strongest 8-bit weight on the diagonal (255, 202 above its zero point): about 0.3 output steps per input step.
pub const PROBE_WEIGHT: u8 = 202;
pub fn zero_weights(c: &job::Conv) -> [u8; 9] { [c.weight.zero; 9] }
pub fn one_weight(c: &job::Conv) -> [u8; 9] { core::array::from_fn(|i| if i / 3 == i % 3 { c.weight.zero + PROBE_WEIGHT } else { c.weight.zero }) }
pub fn four_channels(c: &job::Conv) -> [u8; 12] { core::array::from_fn(|i| if i % 4 == 3 { c.weight.zero } else { (c.weight_at(3 * (i / 4) + i % 4) + c.weight.zero as i32) as u8 }) }

// What the integer simulation gives for input bytes `x` on output channel `c`.
fn simulated(c: &job::Conv, x: [u8; 4], channel: usize) -> u8 {
    let n = c.in_ch as usize;
    let acc: i64 = (0..n).map(|k| (x[k] as i64 - c.input.zero as i64) * c.weight_at(n * channel + k) as i64).sum::<i64>() + c.bias[channel] as i64;
    (job::round_half_even(acc as f64 * c.input.scale as f64 * c.weight.scale as f64 / c.output.scale as f64) + c.output.zero as f64).clamp(0.0, 255.0) as u8
}

pub type Say<'a> = dyn FnMut(core::fmt::Arguments) + 'a;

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
    if matches!(outcome, fe::Outcome::Reset { .. }) { let _ = e.init(dev); }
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

/// Jobs aimed past what the core may reach: the output in the page tables (whose first starts within five pages of theirs), the output over the page the coefficients end
/// in, and the input in the page tables.
pub const REACH_JOBS: [(&str, usize, usize, u32); 3] = [("OUTPUT IN THE TABLES", 7, POOL_NEEDED + 5 * mmu::PAGE, 2), ("OUTPUT OVER A PAGE ONLY READ", 7, 0x3000, 3),
    ("INPUT IN THE TABLES", 6, POOL_NEEDED + 5 * mmu::PAGE, 2)];
// Each is the first job with one address of its descriptor moved: a refused access must end it, with nothing written past its own output.
fn reach_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, c: &job::Conv, r: &mut Report, say: &mut Say) {
    // The pool but the job's own output region, which it may have begun to write.
    let sum = || (0..LAYOUT.output).chain(LAYOUT.output + OUTPUT_BYTES..POOL_BYTES).fold(0u64, |h, at| (h ^ rd(pool, at) as u64).wrapping_mul(0x100_0000_01b3));
    for (name, word, to, why) in REACH_JOBS {
        fill(pool, LAYOUT.output, POOL_NEEDED, SENTINEL);
        fill(pool, 0, LAYOUT.input, 0);
        let slice = unsafe { core::slice::from_raw_parts_mut(pool, LAYOUT.input) };
        let Ok(bytes) = job::build(&job::A733, c, base, &LAYOUT, POOL_NEEDED, slice) else { say(format_args!("{}: NOT BUILT", name)); return };
        patch(pool, LAYOUT.descriptor, &[(word, 0, 32, (base + to as u64) as u32)]);
        e.refused = None;
        let before = sum();
        let (outcome, ns) = submit_and_wait(dev, e, base, bytes, JOB_TIMEOUT_MS);
        if matches!(outcome, fe::Outcome::Reset { .. }) { let _ = e.init(dev); }
        let untouched = sum() == before;
        let (status, address) = e.refused.unwrap_or_default();
        let stopped = matches!(outcome, fe::Outcome::Reset { faults, .. } if faults & fe::MMU_FAULT != 0);
        let ok = stopped && untouched;
        r.confined += ok as u32;
        say(format_args!("{} (+{:#x}): {:?} AFTER {} US; STATUS {:#x} (EXPECTED {}) AT {:#x}; THE REST {}: {}", name, to, outcome, ns / 1000, status, why, address,
            if untouched { "UNTOUCHED" } else { "WRITTEN" }, if ok { "STOPPED" } else { "NOT STOPPED" }));
    }
}

/// The builder's first job `n` times (n at most 64), its inputs as left: submit to event, the least, the median and the
/// most in ns; None if one did not end. The core is reset before and after. The pool has POOL_BYTES.
pub fn time_jobs(dev: &mut impl Device, pool: *mut u8, base: u64, n: usize) -> Option<[u64; 3]> {
    let mut e = fe::Engine::new(mmu::build(pool, base, POOL_NEEDED, &REACH).ok()?);
    e.reset(dev).ok()?;
    e.init(dev).ok()?;
    let affine = job::affine();
    let conv = affine.conv();
    let mut t = [0u64; 64];
    let n = n.clamp(1, 64);
    for slot in t.iter_mut().take(n) {
        let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv);
        if !matches!(outcome, fe::Outcome::Done(_)) { let _ = e.reset(dev); return None; }
        *slot = ns;
    }
    let _ = e.reset(dev);
    t[..n].sort_unstable();
    Some([t[0], t[n / 2], t[n - 1]])
}

/// The whole board check, logged through `say`; the pool (device address `base`, at least POOL_BYTES) is the job's.
pub fn run(dev: &mut impl Device, pool: *mut u8, len: usize, base: u64, mut say_fn: impl FnMut(core::fmt::Arguments)) -> Report {
    let say: &mut Say = &mut say_fn;
    let mut r = Report::default();
    for (slot, (offset, _)) in r.identity.iter_mut().zip(IDENTITY) { *slot = dev.read(offset); }
    say(format_args!("IDENTITY MODEL {:#x} REVISION {:#x} CUSTOMER {:#x}", r.identity[0], r.identity[1], r.identity[2]));
    if r.identity.iter().zip(IDENTITY).any(|(&v, (_, want))| v != want) { say(format_args!("NOT THIS BOARD'S NPU: NO JOB")); return r; }
    if len < POOL_BYTES { say(format_args!("POOL OF {} BYTES IS TOO SMALL ({} NEEDED)", len, POOL_BYTES)); return r; }
    let (clock, idle) = (dev.read(fe::CLOCK), dev.read(fe::IDLE));
    say(format_args!("AT START: CLOCK {:#010x}{}, IDLE {:#010x}{}", clock, if clock == START_CLOCK { "" } else { " (NOT INIT'S 0x00070100)" },
        idle, if idle == START_IDLE { "" } else { " (BUSY: THE RESET DECIDES)" }));
    let tables = match mmu::build(pool, base, POOL_NEEDED, &REACH) { Ok(t) => t, Err(why) => { say(format_args!("PAGE TABLES: {}", why)); return r } };
    let mut e = fe::Engine::new(tables);
    if let Err(why) = e.reset(dev) { say(format_args!("RESET: {}", why)); return r; }
    match e.init(dev) { Ok(idle) => r.init_idle = idle, Err(why) => { say(format_args!("INIT: {}: IDLE {:#010x}, NO JOB", why, dev.read(fe::IDLE))); return r } }
    say(format_args!("RESET AND INIT, PAGE TABLES ON (DESCRIPTOR {:#x}, CONTROL {:#x}): IDLE {:#010x}", tables.descriptor, dev.read(fe::MMU_CONTROL), r.init_idle));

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
        refusal(&mut e, say);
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
    let bias_only = job::Conv { weights: job::Weights::Bits8(&zeros), bias: &PROBE_BIAS, ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &bias_only);
    say(format_args!("PROBE BIAS {:?}: {:?} IN {} US", PROBE_BIAS, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_bias_steps = Some(channels(pool, &bias_only, &quantized, "PROBE BIAS", say)); }
    let one = one_weight(&conv);
    let one_job = job::Conv { weights: job::Weights::Bits8(&one), bias: &[0, 0, 0], ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &one_job);
    say(format_args!("PROBE ONE WEIGHT ({} ON THE DIAGONAL): {:?} IN {} US", PROBE_WEIGHT, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_weight_steps = Some(channels(pool, &one_job, &quantized, "PROBE ONE WEIGHT", say)); }
    // A fourth input channel at its zero point, its weights at theirs: in case this core takes input channels in pairs.
    for i in 0..plane { wr(pool, LAYOUT.input + 3 * plane + i, conv.input.zero); }
    let four = four_channels(&conv);
    let four_job = job::Conv { in_ch: 4, weights: job::Weights::Bits8(&four), ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &four_job);
    say(format_args!("FOUR INPUT CHANNELS (THE FOURTH AT ITS ZERO POINT): {:?} IN {} US", outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.four_channels_steps = Some(channels(pool, &four_job, &quantized, "FOUR CHANNELS", say)); }

    // The shapes, each against the CPU's integer simulation; then the rounding field's other values on the first, and the
    // int16 and pooling probes.
    for s in SHAPES { shape_run(dev, &mut e, pool, base, &[s], &[], "", true, &mut r, say); }
    shape_run(dev, &mut e, pool, base, &TWO_LAYERS, &[], "", true, &mut r, say);
    for mode in [0u32, 2, 3] {
        let mut tag = [0u8; 24];
        let mut w = Writer { buf: &mut tag, len: 0 };
        let _ = core::fmt::write(&mut w, format_args!(" ROUNDING FIELD {}", mode));
        let n = w.len;
        shape_run(dev, &mut e, pool, base, &[SHAPES[0]], &[(4, 14, 2, mode)], core::str::from_utf8(&tag[..n]).unwrap_or(""), false, &mut r, say);
    }
    add_run(dev, &mut e, pool, base, &mut r, say);
    fc_run(dev, &mut e, pool, base, &mut r, say);
    band_run(dev, &mut e, pool, base, &mut r, say);
    int16_probe(dev, &mut e, pool, base, &mut r, say);
    for (n, w16) in [None, r.w16].into_iter().enumerate() {
        if n == 1 && w16.is_none() { say(format_args!("INT16 AFFINE, 16-BIT WEIGHTS: NOT RUN, NO 16-BIT STREAM CAME BACK AS WRITTEN")); break; }
        let what = match w16 { None => "8-BIT WEIGHTS", Some(0) => "16-BIT WEIGHTS", Some(_) => "16-BIT WEIGHTS, ACUITY'S BITS" };
        match int16_affine(dev, &mut e, pool, base, w16) {
            Some((worst, exact, steps, slowest, stray)) => {
                if w16.is_some() { r.int16_affine16 = Some(worst); } else { r.int16_affine8 = Some(worst); }
                say(format_args!("INT16 AFFINE, {}: SLOWEST {} US; EXACT {}/3072, MAX {} STEPS, STRAY {}; MAX |NPU-FLOAT64| {:.5}: {} (BOUND {})", what, slowest, exact, steps, stray,
                    worst, if worst <= INT16_BOUND && stray == 0 { "PASS" } else { "FAIL" }, INT16_BOUND));
            }
            None => say(format_args!("INT16 AFFINE, {}: NOT BUILT OR NOT DONE", what)),
        }
    }

    reach_run(dev, &mut e, pool, base, &conv, &mut r, say);

    // A stream that never ends: the deadline resets the core, and nothing late is taken as a result.
    let h = fe::hang((base + (job::COMMANDS_AT + HANG_AT) as u64) as u32);
    for (i, w) in h.iter().enumerate() { for (b, v) in w.to_le_bytes().into_iter().enumerate() { wr(pool, job::COMMANDS_AT + HANG_AT + 4 * i + b, v); } }
    let (outcome, ns) = submit_and_wait(dev, &mut e, base + (job::COMMANDS_AT + HANG_AT) as u64, 0x40, HANG_TIMEOUT_MS);
    r.hang_reset = matches!(outcome, fe::Outcome::Reset { .. });
    say(format_args!("FORCED TIMEOUT: {:?} AFTER {} US", outcome, ns / 1000));
    if !r.hang_reset { return r; }
    let idle = e.init(dev).unwrap_or(0);
    for (a, &v) in input_copy.iter().enumerate() { wr(pool, LAYOUT.input + a, v); }
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv);
    r.rerun_done = matches!(outcome, fe::Outcome::Done(_));
    r.rerun_identical = r.rerun_done && (0..OUTPUT_BYTES).all(|a| rd(pool, LAYOUT.output + a) == first[a]);
    say(format_args!("AFTER THE RESET (INIT IDLE {:#010x}): {:?} IN {} US, OUTPUTS {}", idle, outcome, ns / 1000, if r.rerun_identical { "IDENTICAL" } else { "DIFFERENT OR MISSING" }));
    say(format_args!("SHAPES {} OF {} WITHIN ONE STEP, {} EXACT; JOBS WRITING OUTSIDE {}", r.shapes_passed, r.shapes, r.shapes_exact, r.outside_writes));
    let _ = e.reset(dev);
    r
}
