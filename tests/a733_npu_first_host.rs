//! The A733 NPU service's board check (first.rs) on a model core that runs the jobs its commands name (178-DRV-0154).
#![allow(dead_code)]
mod fe { include!("../a733_npu/src/fe.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
use std::collections::HashMap;

// How the model reads the descriptor's y strides: as the fourth and fifth board runs (2026-12-16) showed this core doing
// (the distance between channels in bytes; the default), or as Mesa's code means them (rows per plane). Bytes outside
// the pool are neither read (0) nor written.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Mesa, Bytes }

// The jobs the board check builds, so the model knows the weights of the coefficient stream it finds.
fn conv_stream(c: &job::Conv) -> Vec<u8> {
    let mut buf = vec![0u8; job::coefficient_room(&job::A733, c)];
    let n = job::coefficients(&job::A733, c, &mut buf).unwrap();
    buf.truncate(n);
    buf
}
fn known() -> Vec<(Vec<u8>, Vec<u8>)> {
    let a = job::affine();
    let c = a.conv();
    let mut list = vec![(conv_stream(&c), c.weights.to_vec())];
    let zeros = first::zero_weights(&c);
    list.push((conv_stream(&job::Conv { weights: &zeros, bias: &first::PROBE_BIAS, ..c }), zeros.to_vec()));
    let one = first::one_weight(&c);
    list.push((conv_stream(&job::Conv { weights: &one, bias: &[0, 0, 0], ..c }), one.to_vec()));
    let four = first::four_channels(&c);
    list.push((conv_stream(&job::Conv { in_ch: 4, weights: &four, ..c }), four.to_vec()));
    let layers: Vec<(first::Shape, usize)> = first::SHAPES.iter().map(|s| (*s, 0)).chain(first::TWO_LAYERS.iter().enumerate().map(|(l, s)| (*s, l))).collect();
    for (s, l) in layers {
        let n = (s.in_ch * s.out_ch * s.kernel * s.kernel) as usize;
        let w: Vec<u8> = (0..n).map(|i| first::shape_weight(i, i / (n / s.out_ch as usize))).collect();
        let b: Vec<i32> = (0..s.out_ch as usize).map(first::shape_bias).collect();
        let q = first::shape_quant(l);
        let user = job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1,
            input: q[0], weight: q[1], output: q[2], weights: &w, bias: &b };
        let mut lowered = vec![0u8; 4 * n];
        let c = if s.stride == 2 { job::lower_stride2(&user, &mut lowered).unwrap() } else { user };
        list.push((conv_stream(&c), c.weights.to_vec()));
    }
    list
}

// A core that, when started, reads its commands from the pool: a WAIT first means a stream that never ends; otherwise
// it runs each NN job the commands name, in order, with the arithmetic Mesa's encoding implies, then raises event 4.
struct Exec { regs: HashMap<usize, u32>, pool: *mut u8, base: u64, clock: u64, pending: u32, left: Option<u32>, kind: Kind, known: Vec<(Vec<u8>, Vec<u8>)>,
    transpose_kernel: bool, identity: [u32; 3], skew: i32, never: bool, stuck_reset: bool, starts: u32, resets: u32 }
impl Exec {
    fn new(pool: *mut u8, base: u64) -> Self {
        Exec { regs: HashMap::new(), pool, base, clock: 0, pending: 0, left: None, kind: Kind::Bytes, known: known(), transpose_kernel: false,
            identity: [0x9000, 0x9202, 0x1000_003b], skew: 0, never: false, stuck_reset: false, starts: 0, resets: 0 }
    }
    fn inside(&self, address: u64) -> bool { address >= self.base && address < self.base + first::POOL_NEEDED as u64 }
    fn byte(&self, address: u64) -> u8 { if self.inside(address) { unsafe { *self.pool.add((address - self.base) as usize) } } else { 0 } }
    fn put(&self, address: u64, v: u8) { if self.inside(address) { unsafe { *self.pool.add((address - self.base) as usize) = v; } } }
    fn word(&self, address: u64) -> u32 { u32::from_le_bytes(std::array::from_fn(|b| self.byte(address + b as u64))) }
    fn start(&mut self) {
        self.starts += 1;
        let at = self.regs[&fe::CMD_ADDRESS] as u64;
        if self.word(at) >> 27 == 7 || self.never { return; } // WAIT: never ends
        let descriptors: Vec<u64> = (0..job::command_words(job::MAX_OPS) as u64 / 2).map(|i| (self.word(at + 8 * i), self.word(at + 8 * i + 4)))
            .filter(|&(h, _)| h == 0x0801_0428).map(|(_, v)| v as u64).collect();
        for descriptor in descriptors { self.run_job(descriptor); }
        self.left = Some(2);
    }
    fn run_job(&mut self, descriptor: u64) {
        let d: [u32; job::DESCRIPTOR_WORDS] = std::array::from_fn(|i| self.word(descriptor + 4 * i as u64));
        let (coef, input, output) = (((d[5] & 0x3ff_ffff) as u64) << 6, d[6] as u64, d[7] as u64);
        // The model cannot decode the stream: it finds the job whose stream it is.
        let (s, weights) = self.known.iter().find(|(s, _)| s.iter().enumerate().all(|(i, &b)| self.byte(coef + i as u64) == b)).expect("a job the model knows").clone();
        let field = |w: usize, shift: u32, width: u32| ((d[w] >> shift) & ((1u32 << width) - 1)) as i64;
        let (k, nz, out_ch) = (field(0, 2, 4), field(0, 6, 14), field(4, 0, 14));
        let (w, h, ow, oh) = (field(1, 6, 13), field(1, 19, 13), field(3, 6, 13), field(3, 19, 13));
        let pad = if field(4, 16, 1) == 1 { 8 - field(2, 0, 3) } else { 0 };
        let (relu, border) = (field(2, 24, 1) == 1, field(15, 2, 16));
        let bias: Vec<i64> = (0..out_ch).map(|oc| self.word(coef + s.len() as u64 - 4 * out_ch as u64 + 4 * oc as u64) as i32 as i64).collect();
        let (wz, oz) = (field(22, 0, 8), field(22, 8, 8) + self.skew as i64);
        let scale = job::descriptor_scale(&d);
        let f = first::Fields::read(&d);
        let (ix, iy, ox, oy) = (f.in_x_stride as u64, f.in_y_stride as u64, f.out_x_stride as u64, f.out_y_stride as u64);
        let in_at = |x: u64, y: u64, z: u64| match self.kind { Kind::Mesa => input + x + ix * y + ix * iy * z, Kind::Bytes => input + x + ix * y + iy * z };
        let out_at = |x: u64, y: u64, c: u64| match self.kind { Kind::Mesa => output + x + ox * y + ox * oy * c, Kind::Bytes => output + x + ox * y + oy * c };
        for oc in 0..out_ch { for y in 0..oh { for x in 0..ow {
            let mut acc = bias[oc as usize];
            for z in 0..nz { for ky in 0..k { for kx in 0..k {
                let (sy, sx) = (y + ky - pad, x + kx - pad);
                let v = if sy >= 0 && sx >= 0 && sy < h && sx < w { self.byte(in_at(sx as u64, sy as u64, z as u64)) as i64 } else { border };
                let (a, b) = if self.transpose_kernel { (kx, ky) } else { (ky, kx) };
                acc += (weights[(((oc * nz + z) * k + a) * k + b) as usize] as i64 - wz) * (v - 128);
            } } }
            let mut q = job::libm_round(acc as f64 * scale) + oz as f64;
            if relu { q = q.max(oz as f64); }
            self.put(out_at(x as u64, y as u64, oc as u64), q.clamp(0.0, 255.0) as u8);
        } } }
    }
}

impl fe::Registers for Exec {
    fn read(&mut self, offset: usize) -> u32 {
        match offset {
            0x20 => self.identity[0], 0x24 => self.identity[1], 0x30 => self.identity[2],
            fe::IRQ_ACK => {
                if let Some(n) = self.left { if n == 0 { self.left = None; self.pending |= 1 << fe::EVENT_ID; } else { self.left = Some(n - 1); } }
                std::mem::take(&mut self.pending)
            }
            fe::IDLE => if self.stuck_reset { 0x7fff_fffe } else { fe::IDLE_ALL },
            fe::CLOCK => self.regs.get(&fe::CLOCK).copied().unwrap_or(first::START_CLOCK) | if self.stuck_reset { 0 } else { 0x3_0000 },
            o => self.regs.get(&o).copied().unwrap_or(0),
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.regs.insert(offset, value);
        if offset == fe::CMD_CONTROL && value & 0x1_0000 != 0 { self.start(); }
        if offset == fe::SOFT_RESET && value == 0 && !self.stuck_reset { self.resets += 1; self.left = None; self.pending = 0; }
    }
    fn delay_us(&mut self, us: u32) { self.clock += us as u64 * 1000; }
}
impl first::Device for Exec {
    fn now_ns(&mut self) -> u64 { self.clock += 1000; self.clock }
    fn wait_event(&mut self, ms: u32) { self.clock += ms as u64 * 1_000_000; }
    fn acknowledge(&mut self) {}
}

fn run(setup: impl FnOnce(&mut Exec)) -> (first::Report, Vec<String>, Exec) {
    let mut pool = vec![0xa5u8; first::POOL_NEEDED];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    setup(&mut e);
    let mut lines = Vec::new();
    let r = first::run(&mut e, pool.as_mut_ptr(), pool.len(), 0x4000_0000, |a| lines.push(a.to_string()));
    // Each line fits one logd record (200 bytes) with the service's prefix.
    for l in &lines { assert!(l.len() + "[A733_NPU] ".len() <= 200, "too long for logd: {l}"); }
    (r, lines, e)
}
fn has(lines: &[String], start: &str) -> bool { lines.iter().any(|l| l.starts_with(start)) }

#[test]
fn the_board_check_passes_on_a_core_whose_y_strides_are_bytes() {
    let (r, lines, e) = run(|_| {});
    for l in &lines { println!("{l}"); }
    assert_eq!(r.identity, [0x9000, 0x9202, 0x1000_003b]);
    assert_eq!(r.init_idle, fe::IDLE_ALL);
    // The builder's own descriptor (whole planes in the y strides) gives the first job and its probes exactly.
    assert!(r.done && r.finite && r.passed, "{r:?}");
    assert!(r.to_simulation <= first::BOUND_SIMULATION && r.to_float64 <= first::BOUND_FLOAT64);
    assert!(r.hang_reset && r.rerun_done && r.rerun_identical, "{r:?}");
    assert_eq!((r.channel_error_steps, r.probe_bias_steps, r.probe_weight_steps, r.four_channels_steps), (0, Some(0), Some(0), Some(0)));
    assert!(has(&lines, "BUILDER'S FIELDS: IN X/Y STRIDE 32/1024, OUT X/Y STRIDE 32/1024, TILE HEIGHT 4"), "{lines:?}");
    // Every shape, the two layers in one submit among them, equals the CPU's simulation.
    assert_eq!((r.shapes, r.shapes_passed, r.outside_writes), (7, 7, 0), "{r:?}");
    assert!(has(&lines, "3X3 VALID 3>16: DONE IN"), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("3X3 VALID 3>16") && l.contains("EXACT 3136/3136, MAX ERROR 0 STEPS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("3X3 STRIDE 2 SAME 3>16") && l.contains("EXACT 4096/4096") && l.ends_with(": PASS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("TWO LAYERS") && l.contains("EXACT 8192/8192") && l.ends_with(": PASS")), "{lines:?}");
    assert!(has(&lines, "SHAPES 7 OF 7 WITHIN ONE STEP; JOBS WRITING OUTSIDE 0"), "{lines:?}");
    assert!(has(&lines, "PROBE BIAS CH 1: GOT [59, 59"), "{lines:?}");
    assert_eq!(e.starts, 1 + 3 + 7 + 1 + 1);
    assert!(lines[0].starts_with("IDENTITY MODEL 0x9000"));
    assert!(lines[1].starts_with("AT START: CLOCK 0x00070100, IDLE 0x7fffffff"));
    assert!(lines.iter().any(|l| l.contains("FORCED TIMEOUT: Reset")));
    assert!(lines.len() < 60, "{} lines", lines.len());
}

#[test]
fn a_core_that_reads_kernels_transposed_is_told_apart() {
    let (r, lines, _) = run(|e| e.transpose_kernel = true);
    // 1x1 jobs pass; each 3x3 one fails, and matches the transposed simulation instead.
    assert_eq!((r.shapes, r.shapes_passed), (7, 2), "{r:?}");
    assert!(lines.iter().any(|l| l.starts_with("3X3 VALID 3>16") && l.contains("KERNEL TRANSPOSED 3136/3136") && l.ends_with(": FAIL")), "{lines:?}");
    assert!(has(&lines, "3X3 VALID 3>16 OUTPUTS: GOT"), "{lines:?}");
}

#[test]
fn a_core_that_reads_the_y_strides_as_mesa_does_fails_the_builders_jobs() {
    let (r, _, _) = run(|e| e.kind = Kind::Mesa);
    // Rows per plane: whole-plane y strides put channels 1 and 2 32 KiB and 64 KiB away, past the output region.
    assert!(r.done && !r.passed, "{r:?}");
    assert_eq!(r.shapes_passed, 0, "{r:?}");
}

#[test]
fn another_npu_gets_no_job() {
    let (r, lines, e) = run(|e| e.identity[1] = 0x9003);
    assert!(!r.done && e.starts == 0 && e.resets == 0);
    assert!(lines.iter().any(|l| l.contains("NOT THIS BOARD'S NPU")));
}

#[test]
fn a_job_that_never_ends_is_reported_with_the_front_ends_state() {
    let (r, lines, e) = run(|e| e.never = true);
    assert!(!r.done && !r.passed && e.starts == 1);
    assert!(lines.iter().any(|l| l.starts_with("FIRST JOB: Reset") && l.contains("FE STATE")), "{lines:?}");
}

#[test]
fn wrong_outputs_fail_the_bounds() {
    let (r, lines, _) = run(|e| e.skew = 3);
    assert!(r.done && !r.passed);
    assert_eq!((r.channel_error_steps, r.probe_bias_steps, r.probe_weight_steps, r.four_channels_steps), (3, Some(3), Some(3), Some(3)));
    assert!(r.to_simulation > first::BOUND_SIMULATION);
    assert_eq!(r.shapes_passed, 0);
    assert!(lines.iter().any(|l| l.contains(": FAIL")));
}

#[test]
fn a_core_that_does_not_reset_gets_no_job() {
    let (r, lines, e) = run(|e| e.stuck_reset = true);
    assert!(!r.done && e.starts == 0);
    assert!(lines.iter().any(|l| l.contains("RESET DID NOT COMPLETE")));
}

#[test]
fn a_small_pool_gets_no_job() {
    let mut pool = vec![0u8; 0x5000];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    let mut lines = Vec::new();
    let r = first::run(&mut e, pool.as_mut_ptr(), pool.len(), 0x4000_0000, |a| lines.push(a.to_string()));
    assert!(!r.done && e.starts == 0 && lines.iter().any(|l| l.contains("TOO SMALL")));
}
