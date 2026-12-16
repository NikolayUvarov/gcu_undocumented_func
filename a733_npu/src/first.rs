// The A733 NPU's first job on the board (178-DRV-0154, 178-DRV-0155): identity, reset, init, the affine job against the
// CPU, a forced timeout and its reset, the job again. Generic over the device, so a host model runs it the same way.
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub identity: [u32; 3], pub init_idle: u32, pub command_bytes: u32,
    pub done: bool, pub npu_ns: u64, pub cpu_ns: u64, pub to_simulation: f64, pub to_float64: f64, pub finite: bool, pub passed: bool,
    pub hang_reset: bool, pub rerun_done: bool, pub rerun_identical: bool, pub fe_debug: [u32; 4],
    pub channel_error_steps: u32, pub probe_bias_steps: Option<u32>, pub probe_weight_steps: Option<u32>, pub four_channels_steps: Option<u32>,
}

fn rd(pool: *mut u8, at: usize) -> u8 { unsafe { core::ptr::read_volatile(pool.add(at)) } }
fn wr(pool: *mut u8, at: usize, v: u8) { unsafe { core::ptr::write_volatile(pool.add(at), v) } }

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

/// The probes after the first job: its bias alone (weights at their zero point), then one weight per channel.
// Biases that drive channel 0 below 0 and channel 2 above 255: saturation shows as 0 and 255, a wrap as 248 and 10.
pub const PROBE_BIAS: [i32; 3] = [-25000, 20000, 160000];
// The strongest 8-bit weight on the diagonal (255, 202 above its zero point): about 0.3 output steps per input step.
pub const PROBE_WEIGHT: u8 = 202;

// What the integer simulation gives for input bytes `x` (one per plane) on output channel `c`.
fn simulated(c: &job::Conv, x: [u8; 4], channel: usize) -> u8 {
    let n = c.in_ch as usize;
    let acc: i64 = (0..n).map(|k| (x[k] as i64 - c.input.zero as i64) * (c.weights[n * channel + k] as i64 - c.weight.zero as i64)).sum::<i64>() + c.bias[channel] as i64;
    (job::libm_round(acc as f64 * c.input.scale as f64 * c.weight.scale as f64 / c.output.scale as f64) + c.output.zero as f64).clamp(0.0, 255.0) as u8
}

// Each channel's outputs against the simulation: first bytes, the largest and mean error in steps, the counts at 0 and 255.
fn channels(pool: *mut u8, c: &job::Conv, input: impl Fn(usize) -> [u8; 4], name: &str, say: &mut impl FnMut(core::fmt::Arguments)) -> u32 {
    let plane = job::POINTS;
    let mut worst = 0;
    for ch in 0..3 {
        let (mut max, mut sum, mut zeros, mut full) = (0i32, 0i64, 0, 0);
        let (mut got8, mut sim8) = ([0u8; 8], [0u8; 8]);
        for i in 0..plane {
            let (g, e) = (rd(pool, job::OUTPUT_AT + ch * plane + i), simulated(c, input(i), ch));
            if i < 8 { got8[i] = g; sim8[i] = e; }
            let d = g as i32 - e as i32;
            max = max.max(d.abs()); sum += d as i64; zeros += (g == 0) as u32; full += (g == 255) as u32;
        }
        worst = worst.max(max as u32);
        say(format_args!("{} CHANNEL {}: GOT {:?} SIMULATION {:?}; MAX ERROR {} STEPS, MEAN {:.2}, AT 0: {}, AT 255: {}", name, ch, got8, sim8, max, sum as f64 / plane as f64, zeros, full));
    }
    worst
}

// Every output byte in hex, 128 a line, for the offline analysis of a board run.
fn dump(pool: *mut u8, name: &str, say: &mut impl FnMut(core::fmt::Arguments)) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for line in 0..(3 * job::POINTS / 128) {
        let mut text = [0u8; 256];
        for j in 0..128 { let b = rd(pool, job::OUTPUT_AT + line * 128 + j); text[2 * j] = HEX[(b >> 4) as usize]; text[2 * j + 1] = HEX[(b & 15) as usize]; }
        say(format_args!("{} OUT {:04x} {}", name, line * 128, core::str::from_utf8(&text).unwrap_or("?")));
    }
}

// One job built into the pool and run; the outputs zeroed before.
fn job_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, c: &job::Conv) -> (fe::Outcome, u64) {
    for at in job::OUTPUT_AT..job::POOL_BYTES { wr(pool, at, 0); }
    let slice = unsafe { core::slice::from_raw_parts_mut(pool, job::INPUT_AT) };
    for b in slice.iter_mut() { *b = 0; }
    match job::build_parts(&job::A733, c, base, slice) {
        Ok(bytes) => submit_and_wait(dev, e, base + job::COMMANDS_AT as u64, bytes, JOB_TIMEOUT_MS),
        Err(_) => (fe::Outcome::Pending, 0),
    }
}

/// The whole board check, logged through `say`; the pool (device address `base`, at least job::POOL_BYTES) is the job's.
pub fn run(dev: &mut impl Device, pool: *mut u8, len: usize, base: u64, mut say: impl FnMut(core::fmt::Arguments)) -> Report {
    let mut r = Report::default();
    for (slot, (offset, _)) in r.identity.iter_mut().zip(IDENTITY) { *slot = dev.read(offset); }
    say(format_args!("IDENTITY MODEL {:#x} REVISION {:#x} CUSTOMER {:#x}", r.identity[0], r.identity[1], r.identity[2]));
    if r.identity.iter().zip(IDENTITY).any(|(&v, (_, want))| v != want) { say(format_args!("NOT THIS BOARD'S NPU: NO JOB")); return r; }
    if len < job::POOL_BYTES { say(format_args!("POOL OF {} BYTES IS TOO SMALL", len)); return r; }
    let (clock, idle) = (dev.read(fe::CLOCK), dev.read(fe::IDLE));
    say(format_args!("AT START: CLOCK {:#010x}{}, IDLE {:#010x}{}", clock, if clock == START_CLOCK { "" } else { " (NOT INIT'S 0x00070100)" },
        idle, if idle == START_IDLE { "" } else { " (BUSY: THE RESET DECIDES)" }));
    let mut e = fe::Engine::new();
    if let Err(why) = e.reset(dev) { say(format_args!("RESET: {}", why)); return r; }
    r.init_idle = fe::init(dev);
    say(format_args!("RESET AND INIT (MMU OFF): IDLE {:#010x}", r.init_idle));
    if r.init_idle != START_IDLE { say(format_args!("NOT IDLE AFTER INIT: NO JOB")); return r; }

    let affine = job::affine();
    let conv = affine.conv();
    let points = || job::points();
    for at in 0..job::POOL_BYTES { wr(pool, at, 0); }
    // The pool is uncached memory only this service maps; the device reads it after the submit's barrier.
    let slice = unsafe { core::slice::from_raw_parts_mut(pool, job::POOL_BYTES) };
    r.command_bytes = match job::build(&job::A733, &conv, base, slice) {
        Ok(bytes) => bytes,
        Err(why) => { say(format_args!("JOB NOT BUILT: {:?}", why)); return r; }
    };
    let plane = job::POINTS;
    let inputs = |i: usize, p: [f64; 3]| -> [u8; 3] { let _ = i; core::array::from_fn(|k| job::quantize(p[k], conv.input)) };
    for (i, p) in points().enumerate() { for (k, q) in inputs(i, p).into_iter().enumerate() { wr(pool, job::INPUT_AT + k * plane + i, q); } }
    let words: [u32; job::DESCRIPTOR_WORDS] = core::array::from_fn(|i| u32::from_le_bytes(core::array::from_fn(|b| rd(pool, job::DESCRIPTOR_AT + 4 * i + b))));
    say(format_args!("JOB AT {:#x}: {} COMMAND BYTES, DESCRIPTOR {:#x}, COEFFICIENTS {:#x}, INPUT {:#x}, OUTPUT {:#x}; SCALE {:e} (DESCRIPTOR {:e})", base, r.command_bytes,
        base + job::DESCRIPTOR_AT as u64, base + job::COEFFICIENTS_AT as u64, base + job::INPUT_AT as u64, base + job::OUTPUT_AT as u64, conv.conv_scale(), job::descriptor_scale(&words)));

    // The CPU's float64 transform of the same quantized input the NPU reads, timed.
    let start = dev.now_ns();
    let mut checksum = 0.0;
    for i in 0..plane {
        let x: [f64; 3] = core::array::from_fn(|k| job::dequantize(rd(pool, job::INPUT_AT + k * plane + i), conv.input));
        let f = job::reference(x);
        checksum += f[0] + f[1] + f[2];
    }
    r.cpu_ns = dev.now_ns() - start;

    let (outcome, ns) = submit_and_wait(dev, &mut e, base + job::COMMANDS_AT as u64, r.command_bytes, JOB_TIMEOUT_MS);
    r.done = matches!(outcome, fe::Outcome::Done(_));
    r.npu_ns = ns;
    for (slot, offset) in r.fe_debug.iter_mut().zip([0x660, 0x664, 0x668, 0x66c]) { *slot = dev.read(offset); }
    if !r.done {
        say(format_args!("FIRST JOB: {:?} AFTER {} US; FE STATE {:#x} ADDRESS {:#x} DATA {:#x} {:#x}", outcome, ns / 1000, r.fe_debug[0], r.fe_debug[1], r.fe_debug[2], r.fe_debug[3]));
        return r;
    }
    let (mut to_sim, mut to_f64, mut finite) = (0.0f64, 0.0f64, true);
    let mut first = [0u8; job::POINTS * 3];
    for (i, p) in points().enumerate() {
        let f = job::reference(p);
        for c in 0..3 {
            let q = rd(pool, job::OUTPUT_AT + c * plane + i);
            first[c * plane + i] = q;
            let got = job::dequantize(q, conv.output);
            let x = inputs(i, p);
            let acc: i64 = (0..3).map(|k| (x[k] as i64 - conv.input.zero as i64) * (conv.weights[3 * c + k] as i64 - conv.weight.zero as i64)).sum::<i64>() + conv.bias[c] as i64;
            let step = conv.output.scale as f64;
            let sim = job::dequantize((job::libm_round(acc as f64 * conv.input.scale as f64 * conv.weight.scale as f64 / step) + conv.output.zero as f64).clamp(0.0, 255.0) as u8, conv.output);
            finite &= got.is_finite();
            to_sim = to_sim.max((got - sim).abs());
            to_f64 = to_f64.max((got - f[c]).abs());
        }
    }
    r.to_simulation = to_sim; r.to_float64 = to_f64; r.finite = finite;
    r.passed = finite && to_sim <= BOUND_SIMULATION && to_f64 <= BOUND_FLOAT64;
    say(format_args!("FIRST JOB: DONE IN {} US (SUBMIT TO EVENT); CPU FLOAT64 {} US (CHECKSUM {:.3}); MAX |NPU-SIMULATION| {:.5}, MAX |NPU-FLOAT64| {:.5}: {} (BOUNDS {}, {})",
        ns / 1000, r.cpu_ns / 1000, checksum, to_sim, to_f64, if r.passed { "PASS" } else { "FAIL" }, BOUND_SIMULATION, BOUND_FLOAT64));
    say(format_args!("FIRST OUTPUTS {:?}", &first[..8]));
    let zp = conv.input.zero;
    let quantized = |i: usize| -> [u8; 4] { core::array::from_fn(|k| if k < 3 { rd(pool, job::INPUT_AT + k * plane + i) } else { zp }) };
    r.channel_error_steps = channels(pool, &conv, quantized, "FIRST JOB", &mut say);
    dump(pool, "FIRST JOB", &mut say);
    // The probes: the bias alone, then one weight per channel, each against its own simulation.
    let zero_weights = [conv.weight.zero; 9];
    let bias_only = job::Conv { weights: &zero_weights, bias: &PROBE_BIAS, ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &bias_only);
    say(format_args!("PROBE BIAS {:?}: {:?} IN {} US", PROBE_BIAS, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_bias_steps = Some(channels(pool, &bias_only, quantized, "PROBE BIAS", &mut say)); dump(pool, "PROBE BIAS", &mut say); }
    let one: [u8; 9] = core::array::from_fn(|i| if i / 3 == i % 3 { conv.weight.zero + PROBE_WEIGHT } else { conv.weight.zero });
    let one_weight = job::Conv { weights: &one, bias: &[0, 0, 0], ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &one_weight);
    say(format_args!("PROBE ONE WEIGHT ({} ON THE DIAGONAL): {:?} IN {} US", PROBE_WEIGHT, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_weight_steps = Some(channels(pool, &one_weight, quantized, "PROBE ONE WEIGHT", &mut say)); dump(pool, "PROBE ONE WEIGHT", &mut say); }
    // The candidate fix: the same job with a fourth input channel at its zero point, its weights at theirs, in case this
    // core takes its input channels in pairs (the 2026-12-16 run read channels 1 and 2 both 128 bytes in).
    for i in 0..plane { wr(pool, job::INPUT_AT + 3 * plane + i, zp); }
    let four: [u8; 12] = core::array::from_fn(|i| if i % 4 == 3 { conv.weight.zero } else { conv.weights[3 * (i / 4) + i % 4] });
    let four_channels = job::Conv { in_ch: 4, weights: &four, ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &four_channels);
    say(format_args!("FOUR INPUT CHANNELS (THE FOURTH AT ITS ZERO POINT): {:?} IN {} US", outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.four_channels_steps = Some(channels(pool, &four_channels, quantized, "FOUR CHANNELS", &mut say)); dump(pool, "FOUR CHANNELS", &mut say); }

    // A stream that never ends: the deadline resets the core, and nothing late is taken as a result.
    let h = fe::hang((base + (job::COMMANDS_AT + HANG_AT) as u64) as u32);
    for (i, w) in h.iter().enumerate() { for (b, v) in w.to_le_bytes().into_iter().enumerate() { wr(pool, job::COMMANDS_AT + HANG_AT + 4 * i + b, v); } }
    let (outcome, ns) = submit_and_wait(dev, &mut e, base + (job::COMMANDS_AT + HANG_AT) as u64, 0x40, HANG_TIMEOUT_MS);
    r.hang_reset = matches!(outcome, fe::Outcome::Reset { .. });
    say(format_args!("FORCED TIMEOUT: {:?} AFTER {} US", outcome, ns / 1000));
    if !r.hang_reset { return r; }
    let idle = fe::init(dev);
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv);
    r.rerun_done = matches!(outcome, fe::Outcome::Done(_));
    r.rerun_identical = r.rerun_done && (0..plane * 3).all(|i| rd(pool, job::OUTPUT_AT + i) == first[i]);
    say(format_args!("AFTER THE RESET (INIT IDLE {:#010x}): {:?} IN {} US, OUTPUTS {}", idle, outcome, ns / 1000, if r.rerun_identical { "IDENTICAL" } else { "DIFFERENT OR MISSING" }));
    let _ = e.reset(dev);
    r
}
