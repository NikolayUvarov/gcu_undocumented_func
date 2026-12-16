// The A733 NPU's board check (178-DRV-0154, 178-DRV-0155): identity, reset, init, the affine job against the CPU, the
// layout experiments, a forced timeout and its reset, the job again. Generic over the device: a host model runs it too.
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
/// What the output region and the guard hold before each job; no job here writes 0xff where the core behaves.
pub const SENTINEL: u8 = 0xff;
/// The output region is read in row-sized chunks: one row of the 32x32 image.
pub const CHUNK: usize = 32;
const CHUNKS: usize = OUTPUT_BYTES / CHUNK;
const SIDE: usize = job::SIDE as usize;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub identity: [u32; 3], pub init_idle: u32, pub command_bytes: u32,
    pub done: bool, pub npu_ns: u64, pub cpu_ns: u64, pub to_simulation: f64, pub to_float64: f64, pub finite: bool, pub passed: bool,
    pub hang_reset: bool, pub rerun_done: bool, pub rerun_identical: bool, pub fe_debug: [u32; 4],
    pub channel_error_steps: u32, pub probe_bias_steps: Option<u32>, pub probe_weight_steps: Option<u32>, pub four_channels_steps: Option<u32>,
    /// Identity jobs whose first row sat where Mesa's reading of the fields puts it; those the third run's fit predicted.
    pub as_mesa: u32, pub as_third: u32, pub experiments: u32,
    /// Configurations whose planes did not overlap, and of those, the ones whose affine job passed the bounds.
    pub adaptable: u32, pub adapted_passed: u32,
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
    pub fn write(&self, d: &mut [u32; job::DESCRIPTOR_WORDS]) {
        d[16] = (self.in_y_stride << 16) | (self.in_x_stride & 0xffff);
        d[17] = (d[17] & !0xffff) | (self.out_x_stride & 0xffff);
        d[8] = (d[8] & 0xffff) | (self.out_y_stride << 16);
        d[4] = (d[4] & !(0x7f << 25)) | ((self.tile_y & 0x7f) << 25);
    }
}

/// Each experiment changes one field of the descriptor Mesa's code gives (the baseline) and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change { None, InX(u32), InY(u32), OutX(u32), OutY(u32), TileY(u32) }
pub const EXPERIMENTS: [(&str, Change); 7] = [("BASELINE", Change::None), ("OUT Y STRIDE 64", Change::OutY(64)), ("OUT X STRIDE 64", Change::OutX(64)),
    ("IN Y STRIDE 64", Change::InY(64)), ("IN X STRIDE 64", Change::InX(64)), ("TILE HEIGHT 2", Change::TileY(2)), ("TILE HEIGHT 1", Change::TileY(1))];
pub fn apply(f: Fields, change: Change) -> Fields {
    match change {
        Change::None => f, Change::InX(v) => Fields { in_x_stride: v, ..f }, Change::InY(v) => Fields { in_y_stride: v, ..f },
        Change::OutX(v) => Fields { out_x_stride: v, ..f }, Change::OutY(v) => Fields { out_y_stride: v, ..f }, Change::TileY(v) => Fields { tile_y: v, ..f },
    }
}

/// Where channel `c` lies: its first output row and the step between rows, its input plane's first row and step, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place { pub out: usize, pub out_step: usize, pub input: usize, pub in_step: usize }
/// Mesa's reading: rows `x stride` apart, planes `x stride * y stride` apart.
pub fn mesa(f: Fields, c: usize) -> Place {
    let (ox, oy, ix, iy) = (f.out_x_stride as usize, f.out_y_stride as usize, f.in_x_stride as usize, f.in_y_stride as usize);
    Place { out: c * ox * oy, out_step: ox, input: c * ix * iy, in_step: ix }
}
/// The third run's fit (2026-12-16): output planes one row apart; input planes 1 and 2 both a tile height of rows in.
pub fn third(f: Fields, c: usize) -> Place {
    let (ox, ix, t) = (f.out_x_stride as usize, f.in_x_stride as usize, f.tile_y as usize);
    Place { out: c * ox, out_step: ox, input: if c == 0 { 0 } else { t * ix }, in_step: ix }
}

/// The identity jobs: output channel `c` is input plane `c` (zero points 0, weight 2 at scale 0.5), the other two channels
/// write their tags 240 + c'. Input bytes name their 32-byte granule (1 + granule, at most 239), so each output row says
/// which input bytes it was read from.
pub const TAG: u8 = 240;
pub const ID_INPUT: job::Quant = job::Quant { scale: 1.0, zero: 0 };
pub const ID_WEIGHT: job::Quant = job::Quant { scale: 0.5, zero: 0 };
pub const ID_OUTPUT: job::Quant = job::Quant { scale: 1.0, zero: 0 };
pub struct Identity { pub weights: [u8; 9], pub bias: [i32; 3] }
pub fn identity(c: usize) -> Identity {
    Identity { weights: core::array::from_fn(|i| if i == 4 * c { 2 } else { 0 }), bias: core::array::from_fn(|o| if o == c { 0 } else { 2 * (TAG as i32 + o as i32) }) }
}
impl Identity {
    pub fn conv(&self) -> job::Conv<'_> {
        job::Conv { width: job::SIDE, height: job::SIDE, in_ch: 3, out_ch: 3, input: ID_INPUT, weight: ID_WEIGHT, output: ID_OUTPUT, weights: &self.weights, bias: &self.bias }
    }
}
pub fn granule_value(at: usize) -> u8 { (at / CHUNK + 1).min(239) as u8 }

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

// The written part of the output region in hex, 64 bytes a line (a line of the log holds 200 bytes), at most `lines`.
fn dump(pool: *mut u8, name: &str, lines: usize, say: &mut Say) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let end = (0..OUTPUT_BYTES).rev().find(|&i| rd(pool, LAYOUT.output + i) != SENTINEL).map_or(0, |i| i + 1);
    for line in 0..end.div_ceil(64).min(lines) {
        let mut text = [0u8; 128];
        for j in 0..64 { let b = rd(pool, LAYOUT.output + line * 64 + j); text[2 * j] = HEX[(b >> 4) as usize]; text[2 * j + 1] = HEX[(b & 15) as usize]; }
        say(format_args!("{} OUT {:04x} {}", name, line * 64, core::str::from_utf8(&text).unwrap_or("?")));
    }
}

// Bytes a job wrote outside its output region: the guard after it to the pool's end, and the input region against `input`.
fn outside(pool: *mut u8, input: &dyn Fn(usize) -> u8, name: &str, say: &mut Say) -> bool {
    let guard = (LAYOUT.output + OUTPUT_BYTES..POOL_NEEDED).filter(|&a| rd(pool, a) != SENTINEL).count();
    let inputs = (0..INPUT_BYTES).filter(|&a| rd(pool, LAYOUT.input + a) != input(a)).count();
    if guard + inputs > 0 { say(format_args!("{}: WROTE OUTSIDE ITS OUTPUT: {} GUARD BYTES, {} INPUT BYTES", name, guard, inputs)); }
    guard + inputs > 0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chunk { Untouched, Value(u8), Mixed }
fn chunk(pool: *mut u8, i: usize) -> Chunk {
    let at = LAYOUT.output + i * CHUNK;
    let v = rd(pool, at);
    if (1..CHUNK).any(|j| rd(pool, at + j) != v) { Chunk::Mixed } else if v == SENTINEL { Chunk::Untouched } else { Chunk::Value(v) }
}

// The output region as runs of the chunks a job touched: `ii=vv+d*n/s` is n chunks from chunk ii, s apart (left out when
// 1), holding vv, vv+d, ...; `ii=vv*n/s` n chunks of vv; `ii=vv` one; `ii=MX*n/s` chunks whose bytes differ.
fn runs(pool: *mut u8, name: &str, say: &mut Say) {
    const LINES: usize = 4;
    let mut touched = [(0usize, Chunk::Untouched); CHUNKS];
    let mut count = 0;
    for i in 0..CHUNKS { let k = chunk(pool, i); if k != Chunk::Untouched { touched[count] = (i, k); count += 1; } }
    let list = &touched[..count];
    let mut text = [0u8; 150];
    let (mut len, mut lines, mut more, mut j) = (0usize, 0usize, 0usize, 0usize);
    while j < list.len() {
        let (i, first) = list[j];
        let next = list.get(j + 1).copied();
        let step = next.map_or(1, |(ni, _)| if ni - i <= 8 { ni - i } else { 1 });
        // Rows of one plane step by a granule or two; a larger step is another channel's row.
        let delta = match (first, next.map(|n| n.1)) {
            (Chunk::Value(a), Some(Chunk::Value(b))) if a < TAG && b < TAG && (b as i32 - a as i32).abs() <= 8 => b as i32 - a as i32, _ => 0,
        };
        let mut n = 1;
        while let Some(&(ni, k)) = list.get(j + n) {
            let follows = ni == i + n * step && match (first, k) {
                (Chunk::Value(a), Chunk::Value(b)) => b as i32 == a as i32 + delta * n as i32,
                (Chunk::Mixed, Chunk::Mixed) => true,
                _ => false,
            };
            if !follows { break; }
            n += 1;
        }
        let step = if n == 1 { 1 } else { step };
        let mut token = [0u8; 24];
        let mut w = Writer { buf: &mut token, len: 0 };
        let _ = match first {
            Chunk::Value(v) if n == 1 => core::fmt::write(&mut w, format_args!(" {:02x}={:02x}", i, v)),
            Chunk::Value(v) if delta == 0 => core::fmt::write(&mut w, format_args!(" {:02x}={:02x}*{}", i, v, n)),
            Chunk::Value(v) => core::fmt::write(&mut w, format_args!(" {:02x}={:02x}{:+}*{}", i, v, delta, n)),
            _ => core::fmt::write(&mut w, format_args!(" {:02x}=MX*{}", i, n)),
        };
        if step > 1 { let _ = core::fmt::write(&mut w, format_args!("/{}", step)); }
        let t = w.len;
        if len + t > text.len() && lines + 1 < LINES {
            say(format_args!("{} RUNS{}", name, core::str::from_utf8(&text[..len]).unwrap_or("?")));
            lines += 1;
            len = 0;
        }
        if len + t <= text.len() { text[len..len + t].copy_from_slice(&token[..t]); len += t; } else { more += 1; }
        j += n;
    }
    if len > 0 { say(format_args!("{} RUNS{}{}", name, core::str::from_utf8(&text[..len]).unwrap_or("?"), if more > 0 { " AND MORE" } else { "" })); }
    else { say(format_args!("{} RUNS: NOTHING WRITTEN", name)); }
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

// The identity rows of channel `c` (values 1..=239): how many, the first, and the commonest steps between neighbours.
fn measured(pool: *mut u8) -> (usize, Option<Place>) {
    let (mut n, mut first, mut prev) = (0, None, None::<(usize, u8)>);
    let (mut steps, mut counts) = ([(0usize, 0usize); 4], [0usize; 4]);
    for i in 0..CHUNKS {
        let Chunk::Value(v) = chunk(pool, i) else { continue };
        if !(1..TAG).contains(&v) { continue; }
        n += 1;
        if first.is_none() { first = Some((i, v)); }
        if let Some((pi, pv)) = prev {
            if v > pv {
                let s = ((i - pi) * CHUNK, (v - pv) as usize * CHUNK);
                match steps.iter().position(|&x| x == s) { Some(k) => counts[k] += 1, None => if let Some(k) = counts.iter().position(|&c| c == 0) { steps[k] = s; counts[k] = 1; } }
            }
        }
        prev = Some((i, v));
    }
    let best = (0..4).max_by_key(|&k| counts[k]).filter(|&k| counts[k] > 0).map(|k| steps[k]);
    (n, first.map(|(i, v)| { let (os, is) = best.unwrap_or((0, 0)); Place { out: i * CHUNK, out_step: os, input: (v as usize - 1) * CHUNK, in_step: is } }))
}

// One job of `c` built at the layout with `fields` in its descriptor, run; the output region and guard filled first.
fn job_run(dev: &mut impl Device, e: &mut fe::Engine, pool: *mut u8, base: u64, c: &job::Conv, fields: Option<Fields>) -> (fe::Outcome, u64) {
    fill(pool, LAYOUT.output, POOL_NEEDED, SENTINEL);
    fill(pool, 0, LAYOUT.input, 0);
    let slice = unsafe { core::slice::from_raw_parts_mut(pool, LAYOUT.input) };
    let Ok(bytes) = job::build(&job::A733, c, base, &LAYOUT, POOL_NEEDED, slice) else { return (fe::Outcome::Pending, 0) };
    if let Some(f) = fields {
        let mut d: [u32; job::DESCRIPTOR_WORDS] = core::array::from_fn(|i| u32::from_le_bytes(core::array::from_fn(|b| rd(pool, LAYOUT.descriptor + 4 * i + b))));
        f.write(&mut d);
        for (i, w) in d.iter().enumerate() { for (b, v) in w.to_le_bytes().into_iter().enumerate() { wr(pool, LAYOUT.descriptor + 4 * i + b, v); } }
    }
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

// Whether channels' rows (32 bytes each, `SIDE` of them) overlap one another or leave their region.
fn disjoint(places: &[Place; 3], input: bool) -> bool {
    let mut used = [false; INPUT_BYTES / CHUNK];
    for p in places {
        let (start, step) = if input { (p.input, p.in_step) } else { (p.out, p.out_step) };
        if step < CHUNK || step % CHUNK != 0 || start % CHUNK != 0 { return false; }
        for y in 0..SIDE {
            let at = (start + y * step) / CHUNK;
            if at >= used.len() || used[at] { return false; }
            used[at] = true;
        }
    }
    true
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
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv, None);
    r.command_bytes = job::COMMAND_WORDS as u32 * 4;
    let words: [u32; job::DESCRIPTOR_WORDS] = core::array::from_fn(|i| u32::from_le_bytes(core::array::from_fn(|b| rd(pool, LAYOUT.descriptor + 4 * i + b))));
    let baseline = Fields::read(&words);
    say(format_args!("JOB AT {:#x}: DESCRIPTOR +{:#x}, COEFFICIENTS +{:#x}, INPUT +{:#x}, OUTPUT +{:#x}; SCALE {:e} (DESCRIPTOR {:e})", base,
        LAYOUT.descriptor, LAYOUT.coefficients, LAYOUT.input, LAYOUT.output, conv.conv_scale(), job::descriptor_scale(&words)));
    say(format_args!("BASELINE FIELDS: IN X/Y STRIDE {}/{}, OUT X/Y STRIDE {}/{}, TILE HEIGHT {}", baseline.in_x_stride, baseline.in_y_stride,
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
    // The third run's rows of 128 bytes, read again: row 4b is channel 0's row 4b, row 4b+1 channel 0's row 4b+1 OR'd with
    // channel 1's row 4b, row 4b+2 channel 2's row 4b; inputs read from plane 0 at rows y, y+4, y+4.
    let sim_rows = |c: usize, y: usize, x: usize| -> u8 { simulated(&conv, [input_copy[SIDE * y + x], input_copy[SIDE * (y + 4) + x], input_copy[SIDE * (y + 4) + x], 0], c) };
    let mut fits = [0u32; 4];
    for b in 0..8 { for x in 0..SIDE {
        let row = |k: usize| rd(pool, LAYOUT.output + 128 * b + 32 * k + x);
        let y = 4 * b;
        fits[0] += (row(0) == sim_rows(0, y, x)) as u32;
        fits[1] += (row(1) == sim_rows(0, y + 1, x) | sim_rows(1, y, x)) as u32;
        fits[2] += (row(2) == sim_rows(2, y, x)) as u32;
        fits[3] += (row(3) == sim_rows(0, y + 3, x) | sim_rows(1, y + 2, x) | sim_rows(2, y + 1, x)) as u32;
    } }
    say(format_args!("FIRST JOB IN 128-BYTE ROWS (THE THIRD RUN'S FIT): ROW 4B {}/256, 4B+1 {}/256, 4B+2 {}/256, 4B+3 (ALL THREE OR'D) {}/256", fits[0], fits[1], fits[2], fits[3]));
    dump(pool, "FIRST JOB", 24, say);
    let mut first = [0u8; OUTPUT_BYTES];
    for (a, slot) in first.iter_mut().enumerate() { *slot = rd(pool, LAYOUT.output + a); }

    // The probes, against their own simulation.
    let zeros = zero_weights(&conv);
    let bias_only = job::Conv { weights: &zeros, bias: &PROBE_BIAS, ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &bias_only, None);
    say(format_args!("PROBE BIAS {:?}: {:?} IN {} US", PROBE_BIAS, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_bias_steps = Some(channels(pool, &bias_only, &quantized, "PROBE BIAS", say)); }
    let one = one_weight(&conv);
    let one_job = job::Conv { weights: &one, bias: &[0, 0, 0], ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &one_job, None);
    say(format_args!("PROBE ONE WEIGHT ({} ON THE DIAGONAL): {:?} IN {} US", PROBE_WEIGHT, outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.probe_weight_steps = Some(channels(pool, &one_job, &quantized, "PROBE ONE WEIGHT", say)); }
    // A fourth input channel at its zero point, its weights at theirs: in case this core takes input channels in pairs.
    for i in 0..plane { wr(pool, LAYOUT.input + 3 * plane + i, conv.input.zero); }
    let four = four_channels(&conv);
    let four_job = job::Conv { in_ch: 4, weights: &four, ..conv };
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &four_job, None);
    say(format_args!("FOUR INPUT CHANNELS (THE FOURTH AT ITS ZERO POINT): {:?} IN {} US", outcome, ns / 1000));
    if matches!(outcome, fe::Outcome::Done(_)) { r.four_channels_steps = Some(channels(pool, &four_job, &quantized, "FOUR CHANNELS", say)); }

    // The layout experiments: per configuration, one identity job per channel, its rows against both predictions; when
    // the planes it shows do not overlap, the affine job with its inputs and outputs where they showed.
    for (name, change) in EXPERIMENTS {
        let f = apply(baseline, change);
        let mut places = [None::<Place>; 3];
        let mut complete = true;
        for c in 0..3 {
            for a in 0..INPUT_BYTES { wr(pool, LAYOUT.input + a, granule_value(a)); }
            let id = identity(c);
            let (outcome, ns) = job_run(dev, &mut e, pool, base, &id.conv(), Some(f));
            r.experiments += 1;
            let (m, t) = (mesa(f, c), third(f, c));
            if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("{} CH {}: {:?} AFTER {} US", name, c, outcome, ns / 1000)); complete = false; continue; }
            let (n, got) = measured(pool);
            // The verdict looks at the first row's places; the steps between surviving rows show overwrites as well.
            let (is_m, is_t) = got.map_or((false, false), |p| ((p.out, p.input) == (m.out, m.input), (p.out, p.input) == (t.out, t.input)));
            r.as_mesa += is_m as u32; r.as_third += is_t as u32;
            let verdict = match (is_m, is_t) { (true, true) => "BOTH PREDICTED IT", (true, false) => "AS MESA", (false, true) => "AS THE THIRD RUN", _ => "NEITHER" };
            match got {
                Some(p) => say(format_args!("{} CH {}: {} OWN ROWS, FIRST AT OUT +{:#x} STEP {:#x} FROM IN +{:#x} STEP {:#x}; MESA +{:#x}/+{:#x}, THIRD +{:#x}/+{:#x}: {}",
                    name, c, n, p.out, p.out_step, p.input, p.in_step, m.out, m.input, t.out, t.input, verdict)),
                None => say(format_args!("{} CH {}: NO ROW OF ITS OWN; MESA +{:#x}/+{:#x}, THIRD +{:#x}/+{:#x}", name, c, m.out, m.input, t.out, t.input)),
            }
            runs(pool, name, say);
            r.outside_writes += outside(pool, &granule_value, name, say) as u32;
            if n == SIDE { places[c] = got; } else { complete = false; }
        }
        let places = match (complete, places) { (true, [Some(a), Some(b), Some(c)]) => [a, b, c], _ => { say(format_args!("{}: NOT ADAPTABLE (A CHANNEL'S ROWS WERE OVERWRITTEN OR MISSING)", name)); continue } };
        if !disjoint(&places, true) || !disjoint(&places, false) { say(format_args!("{}: NOT ADAPTABLE (PLANES OVERLAP)", name)); continue; }
        r.adaptable += 1;
        place_inputs(pool, &conv, &places);
        let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv, Some(f));
        if !matches!(outcome, fe::Outcome::Done(_)) { say(format_args!("{} ADAPTED: {:?} AFTER {} US", name, outcome, ns / 1000)); continue; }
        let (to_sim, to_f64, finite, steps) = affine_errors(pool, &conv, &places);
        let pass = finite && to_sim <= BOUND_SIMULATION && to_f64 <= BOUND_FLOAT64;
        r.adapted_passed += pass as u32;
        say(format_args!("{} ADAPTED AFFINE: DONE IN {} US; MAX |NPU-SIMULATION| {:.5}, MAX |NPU-FLOAT64| {:.5}, STEPS {:?}: {}", name, ns / 1000, to_sim, to_f64, steps, if pass { "PASS" } else { "FAIL" }));
    }

    // A stream that never ends: the deadline resets the core, and nothing late is taken as a result.
    let h = fe::hang((base + (job::COMMANDS_AT + HANG_AT) as u64) as u32);
    for (i, w) in h.iter().enumerate() { for (b, v) in w.to_le_bytes().into_iter().enumerate() { wr(pool, job::COMMANDS_AT + HANG_AT + 4 * i + b, v); } }
    let (outcome, ns) = submit_and_wait(dev, &mut e, base + (job::COMMANDS_AT + HANG_AT) as u64, 0x40, HANG_TIMEOUT_MS);
    r.hang_reset = matches!(outcome, fe::Outcome::Reset { .. });
    say(format_args!("FORCED TIMEOUT: {:?} AFTER {} US", outcome, ns / 1000));
    if !r.hang_reset { return r; }
    let idle = fe::init(dev);
    for (a, &v) in input_copy.iter().enumerate() { wr(pool, LAYOUT.input + a, v); }
    let (outcome, ns) = job_run(dev, &mut e, pool, base, &conv, None);
    r.rerun_done = matches!(outcome, fe::Outcome::Done(_));
    r.rerun_identical = r.rerun_done && (0..OUTPUT_BYTES).all(|a| rd(pool, LAYOUT.output + a) == first[a]);
    say(format_args!("AFTER THE RESET (INIT IDLE {:#010x}): {:?} IN {} US, OUTPUTS {}", idle, outcome, ns / 1000, if r.rerun_identical { "IDENTICAL" } else { "DIFFERENT OR MISSING" }));
    say(format_args!("EXPERIMENTS {}: AS MESA {}, AS THE THIRD RUN {}; ADAPTABLE {}, ADAPTED AFFINE PASSED {}; JOBS WRITING OUTSIDE {}",
        r.experiments, r.as_mesa, r.as_third, r.adaptable, r.adapted_passed, r.outside_writes));
    let _ = e.reset(dev);
    r
}
