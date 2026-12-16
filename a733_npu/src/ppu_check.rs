// The A733 NPU's shader-core check (178-DRV-0158): identity, reset and init as the NN check does them, then dispatches on
// the shader (PPU) cores, each against a prediction stated before the run: galcore's own flop-reset program, a store of
// the thread index (with and without galcore's end-of-block marks, and in groups of 16), an f32 multiply-add, the half and
// single conversions, and the fixed affine transform of 1024 points with FP16 inputs and outputs (hardware conversions,
// then integer ones) against float64 and 178-MOB-0024's bound of 0.01. Generic over the device: a host model runs it too.
use crate::{fe, first, job, ppu};
use ppu::{and, f16_bits, f16_to_f32, f16_value, f20, f32_to_f16, iadd, load, lshift, mad, mov, mul, or, rshift, s20, store, t, u, u20, Inst, XXXX, XYYY, XYZZ, YYYY, ZZZZ};

pub const COMMANDS_AT: usize = 0x0000;
pub const SHADER_AT: usize = 0x1000;
pub const INPUT_AT: usize = 0x2000;
pub const OUTPUT_AT: usize = 0x4000;
pub const REGION: usize = 0x2000;
pub const POOL_NEEDED: usize = 0x10000;
pub const SENTINEL: u8 = 0xff;
pub const TIMEOUT_MS: u64 = 100;
/// 178-MOB-0024's FP16 target: every output within 0.01 of float64.
pub const BOUND_FLOAT64: f64 = 0.01;
const COMMAND_ROOM: usize = (SHADER_AT - COMMANDS_AT) / 4;
const MAX_PROGRAM: usize = 32;

/// galcore's flop-reset program for a core with SH_END_OF_BB and one shader core (its _ProgramPPUInstruction):
/// img_load.u8 r1, c0, r0.xy; img_load.u8 r2, c0, r0.xy; dp2x8 r1, r1, r2, c2; img_store.u8 c1, r0.xy, r1.
/// Words from tools/npu_shader_golden/galcore.sh (galcore is MIT; see THIRD_PARTY.md).
pub const GALCORE_PPU: [[u32; 4]; 4] = [[0x7801_1779, 0x3920_0804, 0xc0a9_0050, 0x0000_0000], [0x7802_1779, 0x3920_0804, 0xc0a9_0050, 0x0000_0000],
    [0xb801_7145, 0x3920_18fc, 0xc1c9_0140, 0x4039_0028], [0x7800_07ba, 0x3920_1804, 0xc0a9_0050, 0x0039_0018]];
/// The dp2x8's 512-bit uniform (c2..c5) galcore loads: each output the sum of its two inputs' pixels.
pub const GALCORE_EVIS: [u32; 16] = [0x5555_5555, 0, 0x0123_4567, 0x89ab_cdef, 0x5555_5555, 0x0123_4567, 0x89ab_cdef, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub const GALCORE_SIDE: (u32, u32) = (64, 6);

/// The f16 patterns the conversion probe turns into f32, and the f32 values it turns into f16.
pub const HALVES: [u16; 16] = [0x0000, 0x8000, 0x3c00, 0xbc00, 0x3555, 0xc100, 0x7bff, 0x0400, 0x03ff, 0x0001, 0x7c00, 0x4248, 0x2e66, 0x5640, 0x1400, 0xd2d0];
pub const SINGLES: [f32; 16] = [0.0, -0.0, 1.0, -1.0, 1.0 / 3.0, -2.5, 65504.0, 65520.0, 6.103_515_6e-5, 3.0e-5, 1.000_488_3, 1.001_464_8, 3.141_592_7, 0.1, 100.0, 1.0e-8];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Affine { pub done: bool, pub finite: bool, pub max_float64: f64, pub exact: u32, pub npu_ns: u64, pub cpu_ns: u64, pub passed: bool }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub identity: [u32; 3], pub init_idle: u32,
    pub galcore: Option<bool>, pub index: Option<bool>, pub index_unmarked: Option<bool>, pub index_groups: Option<bool>,
    /// What the later dispatches used: galcore's end-of-block marks, and the group size.
    pub marks: bool, pub local: u32,
    pub fma: Option<bool>, pub to_single: Option<u32>, pub to_half: Option<u32>,
    pub affine_hw: Affine, pub affine_sw: Affine,
    /// Dispatches that wrote outside their output region (into the input or the guard).
    pub outside: u32, pub resets: u32, pub quarantined: bool,
}
impl Report {
    pub fn complete(&self) -> bool { self.galcore.is_some() && self.index.is_some() && (self.affine_hw.passed || self.affine_sw.passed) && !self.quarantined }
}

type Say<'a> = dyn FnMut(core::fmt::Arguments) + 'a;

fn rd(pool: *mut u8, at: usize) -> u8 { unsafe { core::ptr::read_volatile(pool.add(at)) } }
fn wr(pool: *mut u8, at: usize, v: u8) { unsafe { core::ptr::write_volatile(pool.add(at), v) } }
fn rd32(pool: *mut u8, at: usize) -> u32 { u32::from_le_bytes(core::array::from_fn(|b| rd(pool, at + b))) }
fn wr32(pool: *mut u8, at: usize, v: u32) { for (b, x) in v.to_le_bytes().into_iter().enumerate() { wr(pool, at + b, x); } }
fn fill(pool: *mut u8, from: usize, to: usize, v: u8) { for at in from..to { wr(pool, at, v); } }

/// A shader being written: its words, with or without galcore's end-of-block marks.
struct Prog { w: [[u32; 4]; MAX_PROGRAM], n: usize, marks: bool }
impl Prog {
    fn new(marks: bool) -> Prog { Prog { w: [[0; 4]; MAX_PROGRAM], n: 0, marks } }
    fn with(marks: bool, list: &[Inst]) -> Prog { let mut p = Prog::new(marks); for i in list { p.w[p.n] = ppu::word(i, marks); p.n += 1; } p }
    fn words(&self) -> &[[u32; 4]] { &self.w[..self.n] }
}

struct Bench<'a, D: first::Device> { dev: &'a mut D, e: fe::Engine, pool: *mut u8, base: u64, resets: u32 }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ran { outcome: fe::Outcome, ns: u64, idle: u32, fe: [u32; 4] }
impl Ran { fn done(&self) -> bool { matches!(self.outcome, fe::Outcome::Done(_)) } }

impl<D: first::Device> Bench<'_, D> {
    /// The program and its commands into the pool, started, and polled to its outcome; the idle word after it.
    fn dispatch(&mut self, prog: &[[u32; 4]], temps: u32, uniforms: &[(u32, &[u32])], groups: [u32; 2], local: [u32; 2], scale: [u32; 3]) -> Result<Ran, ppu::Refused> {
        for (i, w) in prog.iter().enumerate() { for (k, &v) in w.iter().enumerate() { wr32(self.pool, SHADER_AT + 16 * i + 4 * k, v); } }
        let d = ppu::Dispatch { shader: (self.base + SHADER_AT as u64) as u32, instructions: prog.len() as u32, temps, uniforms, groups, local, scale };
        let mut words = [0u32; COMMAND_ROOM];
        let n = ppu::commands(&d, &mut words)?;
        for (i, &v) in words[..n].iter().enumerate() { wr32(self.pool, COMMANDS_AT + 4 * i, v); }
        let start = self.dev.now_ns();
        if self.e.submit(self.dev, self.base + COMMANDS_AT as u64, n as u32 * 4, 0, TIMEOUT_MS).is_err() { return Err(ppu::Refused::Room); }
        let outcome = loop {
            let elapsed = (self.dev.now_ns() - start) / 1_000_000;
            let o = self.e.check(self.dev, elapsed);
            self.dev.acknowledge();
            if o != fe::Outcome::Pending { break o; }
            self.dev.wait_event(1);
        };
        let ns = self.dev.now_ns() - start;
        if matches!(outcome, fe::Outcome::Reset { .. }) { self.resets += 1; }
        let fe = [0x660, 0x664, 0x668, 0x66c].map(|o| self.dev.read(o));
        Ok(Ran { outcome, ns, idle: self.dev.read(fe::IDLE), fe })
    }
    fn address(&self, at: usize) -> u32 { (self.base + at as u64) as u32 }
}

/// Bytes outside the output region the dispatch changed: the guard after it to the pool's end (sentinel), the input
/// (against its copy) is the caller's.
fn guard_writes(pool: *mut u8, len: usize) -> usize { (OUTPUT_AT + REGION..len).filter(|&a| rd(pool, a) != SENTINEL).count() }

fn outcome_line(say: &mut Say, what: &str, r: &Result<Ran, ppu::Refused>) {
    match r {
        Ok(r) if r.done() => {}
        Ok(r) => say(format_args!("{}: {:?} AFTER {} US; IDLE {:#010x}; FE STATE {:#x} ADDRESS {:#x} DATA {:#x} {:#x}", what, r.outcome, r.ns / 1000, r.idle, r.fe[0], r.fe[1], r.fe[2], r.fe[3])),
        Err(e) => say(format_args!("{}: NOT BUILT ({:?})", what, e)),
    }
}

pub fn run(dev: &mut impl first::Device, pool: *mut u8, len: usize, base: u64, mut say_fn: impl FnMut(core::fmt::Arguments)) -> Report {
    let say: &mut Say = &mut say_fn;
    let mut r = Report::default();
    for (slot, (offset, _)) in r.identity.iter_mut().zip(first::IDENTITY) { *slot = dev.read(offset); }
    say(format_args!("SHADER CHECK: IDENTITY MODEL {:#x} REVISION {:#x} CUSTOMER {:#x}", r.identity[0], r.identity[1], r.identity[2]));
    if r.identity.iter().zip(first::IDENTITY).any(|(&v, (_, want))| v != want) { say(format_args!("NOT THIS BOARD'S NPU: NO DISPATCH")); return r; }
    if len < POOL_NEEDED { say(format_args!("POOL OF {} BYTES IS TOO SMALL ({} NEEDED)", len, POOL_NEEDED)); return r; }
    let mut b = Bench { dev, e: fe::Engine::new(), pool, base, resets: 0 };
    if let Err(why) = b.e.reset(b.dev) { say(format_args!("RESET: {}", why)); return r; }
    r.init_idle = fe::init(b.dev);
    say(format_args!("RESET AND INIT (MMU OFF): IDLE {:#010x}; POOL {:#x}: COMMANDS +{:#x}, SHADER +{:#x}, INPUT +{:#x}, OUTPUT +{:#x}", r.init_idle, base, COMMANDS_AT, SHADER_AT, INPUT_AT, OUTPUT_AT));
    if r.init_idle != first::START_IDLE { say(format_args!("NOT IDLE AFTER INIT: NO DISPATCH")); return r; }

    r.galcore = galcore(&mut b, len, say);
    r.index = index(&mut b, len, true, 1, "INDEX (GALCORE'S MARKS)", say);
    r.index_unmarked = index(&mut b, len, false, 1, "INDEX (NO MARKS, MESA'S WORDS)", say);
    r.index_groups = index(&mut b, len, true, 16, "INDEX (MARKS, GROUPS OF 16)", say);
    let stuck = |b: &Bench<_>| matches!(b.e.state, fe::State::Quarantined(_));
    // galcore's marks unless only Mesa's words stored the index; groups of 16 if they did.
    r.marks = !(r.index != Some(true) && r.index_unmarked == Some(true));
    r.local = if r.index_groups == Some(true) { 16 } else { 1 };
    if stuck(&b) || (r.index != Some(true) && r.index_unmarked != Some(true)) {
        say(format_args!("NO STORE OF THE THREAD INDEX AS PREDICTED: THE REST NOT RUN"));
    } else {
        say(format_args!("THE REST WITH {} AND GROUPS OF {}", if r.marks { "GALCORE'S MARKS" } else { "MESA'S WORDS" }, r.local));
        r.fma = fma(&mut b, len, r.marks, r.local, say);
        r.to_single = conversion(&mut b, r.marks, false, say);
        r.to_half = conversion(&mut b, r.marks, true, say);
        r.affine_hw = affine(&mut b, len, r.marks, r.local, true, &mut r.outside, say);
        r.affine_sw = affine(&mut b, len, r.marks, r.local, false, &mut r.outside, say);
    }
    r.resets = b.resets;
    r.quarantined = stuck(&b);
    r
}

/// galcore's flop-reset program as galcore programs it: a 64x6 image of ones, each output pixel the sum of two loads.
fn galcore<D: first::Device>(b: &mut Bench<D>, len: usize, say: &mut Say) -> Option<bool> {
    let (w, h) = GALCORE_SIDE;
    let bytes = (w * h) as usize;
    fill(b.pool, INPUT_AT, INPUT_AT + bytes, 1);
    fill(b.pool, OUTPUT_AT, len, SENTINEL);
    let (input, output) = (b.address(INPUT_AT), b.address(OUTPUT_AT));
    let image_in = [input, w, h << 16 | w, ppu::IMAGE_U8];
    let image_out = [output, w, h << 16 | w, ppu::IMAGE_U8];
    let ran = b.dispatch(&GALCORE_PPU, 3, &[(0, &image_in), (4, &image_out), (8, &GALCORE_EVIS)], [w.div_ceil(4), h], [1, 1], [4, 1, 0]);
    outcome_line(say, "GALCORE PPU", &ran);
    let ran = ran.ok().filter(|r| r.done())?;
    let twos = (0..bytes).filter(|&i| rd(b.pool, OUTPUT_AT + i) == 2).count();
    let untouched = (0..bytes).filter(|&i| rd(b.pool, OUTPUT_AT + i) == SENTINEL).count();
    let past = (bytes..REGION).filter(|&i| rd(b.pool, OUTPUT_AT + i) != SENTINEL).count() + guard_writes(b.pool, len);
    let input_changed = (0..bytes).filter(|&i| rd(b.pool, INPUT_AT + i) != 1).count();
    let first: [u8; 16] = core::array::from_fn(|i| rd(b.pool, OUTPUT_AT + i));
    say(format_args!("GALCORE PPU (FLOP RESET'S PROGRAM): DONE IN {} US, IDLE {:#010x}; {}/{} BYTES 2 (PREDICTED ALL), {} UNTOUCHED, {} PAST THE IMAGE, {} INPUT BYTES CHANGED; FIRST {:02x?}",
        ran.ns / 1000, ran.idle, twos, bytes, untouched, past, input_changed, first));
    Some(twos == bytes && past == 0 && input_changed == 0)
}

const THREADS: u32 = 256;

/// Each thread stores its global id at out[id] (lshift, store): out[i] == i for 256 threads, nothing past them.
fn index<D: first::Device>(b: &mut Bench<D>, len: usize, marks: bool, local: u32, what: &str, say: &mut Say) -> Option<bool> {
    fill(b.pool, OUTPUT_AT, len, SENTINEL);
    let p = Prog::with(marks, &[lshift(1, ppu::X, t(0, XXXX), s20(2)), store(ppu::X, u(0, XXXX), t(1, XXXX), t(0, XXXX))]);
    let out = [b.address(OUTPUT_AT), 0, 0, 0];
    let ran = b.dispatch(p.words(), 2, &[(0, &out)], [THREADS / local, 1], [local, 1], [1, 1, 0]);
    outcome_line(say, what, &ran);
    let ran = ran.ok().filter(|r| r.done())?;
    let n = THREADS as usize;
    let good = (0..n).filter(|&i| rd32(b.pool, OUTPUT_AT + 4 * i) == i as u32).count();
    let past = (4 * n..REGION).filter(|&a| rd(b.pool, OUTPUT_AT + a) != SENTINEL).count() + guard_writes(b.pool, len);
    let first: [u32; 6] = core::array::from_fn(|i| rd32(b.pool, OUTPUT_AT + 4 * i));
    let last = rd32(b.pool, OUTPUT_AT + 4 * (n - 1));
    say(format_args!("{}: DONE IN {} US, IDLE {:#010x}; {}/{} WORDS AS PREDICTED (OUT[I] = I), {} BYTES PAST THEM; FIRST {:x?}, LAST {:#x}",
        what, ran.ns / 1000, ran.idle, good, n, past, first, last));
    Some(good == n && past == 0)
}

/// out[i] = in[i] * 0.5 + 3.0 in f32 (load, mad, store): exact.
fn fma<D: first::Device>(b: &mut Bench<D>, len: usize, marks: bool, local: u32, say: &mut Say) -> Option<bool> {
    let n = THREADS as usize;
    for i in 0..n { wr32(b.pool, INPUT_AT + 4 * i, (i as f32).to_bits()); }
    fill(b.pool, OUTPUT_AT, len, SENTINEL);
    let p = Prog::with(marks, &[lshift(1, ppu::X, t(0, XXXX), s20(2)), load(2, ppu::X, u(0, YYYY), t(1, XXXX)),
        mad(2, ppu::X, t(2, XXXX), u(1, XXXX), u(1, YYYY)), store(ppu::X, u(0, XXXX), t(1, XXXX), t(2, XXXX))]);
    let (io, k) = ([b.address(OUTPUT_AT), b.address(INPUT_AT), 0, 0], [0.5f32.to_bits(), 3.0f32.to_bits(), 0, 0]);
    let ran = b.dispatch(p.words(), 3, &[(0, &io), (4, &k)], [THREADS / local, 1], [local, 1], [1, 1, 0]);
    outcome_line(say, "F32 MULTIPLY-ADD", &ran);
    let ran = ran.ok().filter(|r| r.done())?;
    let good = (0..n).filter(|&i| rd32(b.pool, OUTPUT_AT + 4 * i) == (i as f32 * 0.5 + 3.0).to_bits()).count();
    let first: [u32; 4] = core::array::from_fn(|i| rd32(b.pool, OUTPUT_AT + 4 * i));
    say(format_args!("F32 MULTIPLY-ADD (OUT = IN * 0.5 + 3): DONE IN {} US; {}/{} AS PREDICTED; FIRST {:x?}", ran.ns / 1000, good, n, first));
    Some(good == n)
}

/// Mesa's CONV on sixteen values: f16 bits (low half) to f32 bits, or f32 to f16 bits (the low half compared; the
/// word's high half is reported as found). Returns how many came as predicted (round to nearest even, subnormals kept).
fn conversion<D: first::Device>(b: &mut Bench<D>, marks: bool, to_half: bool, say: &mut Say) -> Option<u32> {
    let what = if to_half { "CONV F32>F16" } else { "CONV F16>F32" };
    for i in 0..16 { wr32(b.pool, INPUT_AT + 4 * i, if to_half { SINGLES[i].to_bits() } else { HALVES[i] as u32 }); }
    fill(b.pool, OUTPUT_AT, OUTPUT_AT + REGION, SENTINEL);
    let c = if to_half { f32_to_f16(3, ppu::X, t(2, XXXX)) } else { f16_to_f32(3, ppu::X, t(2, XXXX)) };
    let p = Prog::with(marks, &[lshift(1, ppu::X, t(0, XXXX), s20(2)), load(2, ppu::X, u(0, YYYY), t(1, XXXX)), c, store(ppu::X, u(0, XXXX), t(1, XXXX), t(3, XXXX))]);
    let io = [b.address(OUTPUT_AT), b.address(INPUT_AT), 0, 0];
    let ran = b.dispatch(p.words(), 4, &[(0, &io)], [16, 1], [1, 1], [1, 1, 0]);
    outcome_line(say, what, &ran);
    let ran = ran.ok().filter(|r| r.done())?;
    let got: [u32; 16] = core::array::from_fn(|i| rd32(b.pool, OUTPUT_AT + 4 * i));
    let want = |i: usize| if to_half { f16_bits(SINGLES[i]) as u32 } else { f16_value(HALVES[i]).to_bits() };
    let good = (0..16).filter(|&i| if to_half { got[i] & 0xffff == want(i) } else { got[i] == want(i) }).count() as u32;
    let predicted: [u32; 16] = core::array::from_fn(want);
    say(format_args!("{}: DONE IN {} US; {}/16 AS PREDICTED; GOT {:x?}", what, ran.ns / 1000, good, got));
    say(format_args!("{}: PREDICTED {:x?}", what, predicted));
    Some(good)
}

/// The fixed affine transform of 178-MOB-0024 (job::MATRIX, job::BIAS) on job::points(), FP16 in and out: each point's
/// x, y, z halves in 8 bytes (x | y << 16, z), f32 multiply-adds in the shader (bias, then x, y and z times the matrix's
/// columns, rounded to nearest even each step). `hw`: Mesa's CONV for the conversions; otherwise integer ones (the half's
/// bits shifted into a single and scaled by 2^112; back by 2^-112 and rounding the 13 dropped bits to even).
fn affine<D: first::Device>(b: &mut Bench<D>, len: usize, marks: bool, local: u32, hw: bool, outside: &mut u32, say: &mut Say) -> Affine {
    let what = if hw { "AFFINE FP16 (CONV)" } else { "AFFINE FP16 (INTEGER CONVERSIONS)" };
    let mut a = Affine::default();
    let n = job::POINTS;
    for (i, p) in job::points().enumerate() {
        let h = p.map(|v| f16_bits(v as f32) as u32);
        wr32(b.pool, INPUT_AT + 8 * i, h[0] | h[1] << 16);
        wr32(b.pool, INPUT_AT + 8 * i + 4, h[2]);
    }
    let input_copy: [u32; 2 * job::POINTS] = core::array::from_fn(|k| rd32(b.pool, INPUT_AT + 4 * k));
    fill(b.pool, OUTPUT_AT, len, SENTINEL);
    // The CPU's prediction, f32 as the shader computes, timed.
    let start = b.dev.now_ns();
    let mut predicted = [[0u16; 3]; job::POINTS];
    for (i, slot) in predicted.iter_mut().enumerate() {
        let x: [f32; 3] = [f16_value(input_copy[2 * i] as u16), f16_value((input_copy[2 * i] >> 16) as u16), f16_value(input_copy[2 * i + 1] as u16)];
        *slot = core::array::from_fn(|r| {
            let mut acc = job::BIAS[r] as f32;
            for (c, &xc) in x.iter().enumerate() { acc = xc * job::MATRIX[r][c] as f32 + acc; }
            f16_bits(acc)
        });
    }
    a.cpu_ns = b.dev.now_ns() - start;
    let column = |c: usize| [job::MATRIX[0][c] as f32, job::MATRIX[1][c] as f32, job::MATRIX[2][c] as f32, 0.0].map(f32::to_bits);
    let io = [b.address(OUTPUT_AT), b.address(INPUT_AT), 0, 0];
    let bias = [job::BIAS[0] as f32, job::BIAS[1] as f32, job::BIAS[2] as f32, 0.0].map(f32::to_bits);
    let (c0, c1, c2) = (column(0), column(1), column(2));
    let xyz = ppu::X | ppu::Y | ppu::Z;
    let head = [lshift(1, ppu::X, t(0, XXXX), s20(3)), load(2, ppu::X | ppu::Y, u(0, YYYY), t(1, XXXX)),
        and(3, ppu::X | ppu::Z, t(2, ppu::swz(0, 0, 1, 1)), u20(0xffff)), rshift(3, ppu::Y, t(2, XXXX), u20(16))];
    let math = [mov(5, xyz, u(2, XYZZ)), mad(5, xyz, t(4, XXXX), u(3, XYZZ), t(5, XYZZ)), mad(5, xyz, t(4, YYYY), u(4, XYZZ), t(5, XYZZ)),
        mad(5, xyz, t(4, ZZZZ), u(5, XYZZ), t(5, XYZZ))];
    let tail = [lshift(6, ppu::Y, t(6, YYYY), s20(16)), or(7, ppu::X, t(6, XXXX), t(6, YYYY)), or(7, ppu::Y, t(6, ZZZZ), u20(0)),
        store(ppu::X | ppu::Y, u(0, XXXX), t(1, XXXX), t(7, XYYY))];
    let mut p = Prog::new(marks);
    let push = |p: &mut Prog, list: &[Inst]| for i in list { p.w[p.n] = ppu::word(i, marks); p.n += 1; };
    push(&mut p, &head);
    if hw {
        push(&mut p, &[f16_to_f32(4, xyz, t(3, XYZZ))]);
    } else {
        push(&mut p, &[and(8, xyz, t(3, XYZZ), u20(0x7fff)), lshift(8, xyz, t(8, XYZZ), s20(13)), mul(8, xyz, t(8, XYZZ), f20(f32::from_bits(0x7780_0000))),
            and(9, xyz, t(3, XYZZ), u20(0x8000)), lshift(9, xyz, t(9, XYZZ), s20(16)), or(4, xyz, t(8, XYZZ), t(9, XYZZ))]);
    }
    push(&mut p, &math);
    if hw {
        push(&mut p, &[f32_to_f16(6, xyz, t(5, XYZZ)), and(6, xyz, t(6, XYZZ), u20(0xffff))]);
    } else {
        push(&mut p, &[mul(10, xyz, t(5, XYZZ).abs(), f20(f32::from_bits(0x0780_0000))), rshift(11, xyz, t(10, XYZZ), u20(13)), and(11, xyz, t(11, XYZZ), u20(1)),
            iadd(10, xyz, t(10, XYZZ), t(11, XYZZ)), iadd(10, xyz, t(10, XYZZ), u20(0xfff)), rshift(10, xyz, t(10, XYZZ), u20(13)),
            rshift(11, xyz, t(5, XYZZ), u20(16)), and(11, xyz, t(11, XYZZ), u20(0x8000)), or(6, xyz, t(10, XYZZ), t(11, XYZZ))]);
    }
    push(&mut p, &tail);
    let temps = if hw { 8 } else { 12 };
    let ran = b.dispatch(p.words(), temps, &[(0, &io), (8, &bias), (12, &c0), (16, &c1), (20, &c2)], [n as u32 / local, 1], [local, 1], [1, 1, 0]);
    outcome_line(say, what, &ran);
    let Some(ran) = ran.ok().filter(|r| r.done()) else { return a };
    a.done = true;
    a.npu_ns = ran.ns;
    a.finite = true;
    for (i, p) in job::points().enumerate() {
        let (w0, w1) = (rd32(b.pool, OUTPUT_AT + 8 * i), rd32(b.pool, OUTPUT_AT + 8 * i + 4));
        let got = [w0 as u16, (w0 >> 16) as u16, w1 as u16];
        let reference = job::reference(p);
        for r in 0..3 {
            let v = f16_value(got[r]) as f64;
            if !v.is_finite() { a.finite = false; continue; }
            let e = (v - reference[r]).abs();
            if e > a.max_float64 { a.max_float64 = e; }
            if got[r] == predicted[i][r] { a.exact += 1; }
        }
    }
    let input_changed = (0..2 * n).filter(|&k| rd32(b.pool, INPUT_AT + 4 * k) != input_copy[k]).count();
    let past = (8 * n..REGION).filter(|&o| rd(b.pool, OUTPUT_AT + o) != SENTINEL).count() + guard_writes(b.pool, len);
    if input_changed + past > 0 { *outside += 1; }
    a.passed = a.finite && a.max_float64 <= BOUND_FLOAT64;
    let first: [u32; 4] = core::array::from_fn(|k| rd32(b.pool, OUTPUT_AT + 4 * k));
    say(format_args!("{}: {} INSTRUCTIONS, DONE IN {} US (SUBMIT TO EVENT, POLLED); CPU F32 {} US; MAX |NPU-FLOAT64| {:.5}: {} (BOUND {}); {}/{} HALVES EQUAL THE CPU'S F32 PREDICTION",
        what, p.n, a.npu_ns / 1000, a.cpu_ns / 1000, a.max_float64, if a.passed { "PASS" } else { "FAIL" }, BOUND_FLOAT64, a.exact, 3 * n));
    say(format_args!("{}: FIRST WORDS {:x?} (PREDICTED {:x?}); {} INPUT WORDS CHANGED, {} BYTES PAST THE OUTPUT{}", what, first,
        [predicted[0][0] as u32 | (predicted[0][1] as u32) << 16, predicted[0][2] as u32, predicted[1][0] as u32 | (predicted[1][1] as u32) << 16, predicted[1][2] as u32],
        input_changed, past, if a.finite { "" } else { "; NOT ALL FINITE" }));
    a
}
