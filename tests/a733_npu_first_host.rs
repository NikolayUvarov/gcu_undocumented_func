//! The A733 NPU service's board check (first.rs) on a model core that runs the job its commands name (178-DRV-0154).
#![allow(dead_code)]
mod fe { include!("../a733_npu/src/fe.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
use std::collections::HashMap;

// How the model reads the descriptor's layout fields: as the fourth and fifth board runs (2026-12-16) showed this core
// doing (y strides are the distance between channels in bytes; the default), or as Mesa's code means them (rows per
// plane). It writes tile by tile in channel order; bytes outside the pool are neither read (0) nor written.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Mesa, Bytes }

// The jobs the board check builds, so the model knows the weights of the coefficient stream it finds.
struct Known { weights: Vec<u8>, bias: Vec<i32>, in_ch: u32, quant: [job::Quant; 3] }
fn known() -> Vec<Known> {
    let a = job::affine();
    let c = a.conv();
    let q = [c.input, c.weight, c.output];
    let mut list = vec![
        Known { weights: c.weights.to_vec(), bias: c.bias.to_vec(), in_ch: 3, quant: q },
        Known { weights: first::zero_weights(&c).to_vec(), bias: first::PROBE_BIAS.to_vec(), in_ch: 3, quant: q },
        Known { weights: first::one_weight(&c).to_vec(), bias: vec![0, 0, 0], in_ch: 3, quant: q },
        Known { weights: first::four_channels(&c).to_vec(), bias: c.bias.to_vec(), in_ch: 4, quant: q },
    ];
    for ch in 0..3 { let id = first::identity(ch); list.push(Known { weights: id.weights.to_vec(), bias: id.bias.to_vec(), in_ch: 3, quant: [first::ID_INPUT, first::ID_WEIGHT, first::ID_OUTPUT] }); }
    list
}
fn stream(k: &Known) -> Vec<u8> {
    let c = job::Conv { width: job::SIDE, height: job::SIDE, in_ch: k.in_ch, out_ch: 3, input: k.quant[0], weight: k.quant[1], output: k.quant[2], weights: &k.weights, bias: &k.bias };
    let mut buf = vec![0u8; job::coefficient_room(&job::A733, &c)];
    let n = job::coefficients(&job::A733, &c, &mut buf).unwrap();
    buf.truncate(n);
    buf
}

// A core that, when started, reads its commands from the pool: a WAIT first means a stream that never ends; otherwise
// it runs the NN job the descriptor names with the arithmetic Mesa's encoding implies, then raises event 4.
struct Exec { regs: HashMap<usize, u32>, pool: *mut u8, base: u64, clock: u64, pending: u32, left: Option<u32>, kind: Kind, known: Vec<(Vec<u8>, Vec<u8>, u32)>,
    identity: [u32; 3], skew: i32, never: bool, stuck_reset: bool, starts: u32, resets: u32 }
impl Exec {
    fn new(pool: *mut u8, base: u64) -> Self {
        let known = known().iter().map(|k| (stream(k), k.weights.clone(), k.in_ch)).collect();
        Exec { regs: HashMap::new(), pool, base, clock: 0, pending: 0, left: None, kind: Kind::Bytes, known, identity: [0x9000, 0x9202, 0x1000_003b], skew: 0, never: false, stuck_reset: false, starts: 0, resets: 0 }
    }
    fn byte(&self, address: u64) -> u8 { if address < self.base || address >= self.base + first::POOL_NEEDED as u64 { 0 } else { unsafe { *self.pool.add((address - self.base) as usize) } } }
    fn put(&self, address: u64, v: u8) { if address >= self.base && address < self.base + first::POOL_NEEDED as u64 { unsafe { *self.pool.add((address - self.base) as usize) = v; } } }
    fn word(&self, address: u64) -> u32 { u32::from_le_bytes(std::array::from_fn(|b| self.byte(address + b as u64))) }
    fn start(&mut self) {
        self.starts += 1;
        let at = self.regs[&fe::CMD_ADDRESS] as u64;
        if self.word(at) >> 27 == 7 || self.never { return; } // WAIT: never ends
        let descriptor = (0..16).map(|i| (self.word(at + 8 * i), self.word(at + 8 * i + 4))).find(|&(h, _)| h == 0x0801_0428).unwrap().1 as u64;
        let d: [u32; job::DESCRIPTOR_WORDS] = std::array::from_fn(|i| self.word(descriptor + 4 * i as u64));
        let (coef, input, output) = (((d[5] & 0x3ff_ffff) as u64) << 6, d[6] as u64, d[7] as u64);
        // The model cannot decode the stream: it finds the job whose stream it is.
        let (s, weights, nz) = self.known.iter().find(|(s, _, _)| s.iter().enumerate().all(|(i, &b)| self.byte(coef + i as u64) == b)).expect("a job the model knows").clone();
        assert_eq!(nz, (d[0] >> 6) & 0x3fff);
        let out_ch = (d[4] & 0x3fff) as u64;
        let bias: Vec<i64> = (0..out_ch).map(|oc| self.word(coef + s.len() as u64 - 4 * out_ch + 4 * oc) as i32 as i64).collect();
        let (wz, oz) = ((d[22] & 0xff) as i64, ((d[22] >> 8) & 0xff) as i64 + self.skew as i64);
        let scale = job::descriptor_scale(&d);
        let f = first::Fields::read(&d);
        let (w, h) = (((d[1] >> 6) & 0x1fff) as u64, ((d[1] >> 19) & 0x1fff) as u64);
        let (ix, iy, ox, oy, tile) = (f.in_x_stride as u64, f.in_y_stride as u64, f.out_x_stride as u64, f.out_y_stride as u64, f.tile_y as u64);
        let in_at = |x: u64, y: u64, k: u64| match self.kind { Kind::Mesa => input + x + ix * y + ix * iy * k, Kind::Bytes => input + x + ix * y + iy * k };
        let out_at = |x: u64, y: u64, c: u64| match self.kind { Kind::Mesa => output + x + ox * y + ox * oy * c, Kind::Bytes => output + x + ox * y + oy * c };
        for t in 0..h.div_ceil(tile) {
            for oc in 0..out_ch {
                for y in t * tile..((t + 1) * tile).min(h) {
                    for x in 0..w {
                        let acc = (0..nz as u64).fold(bias[oc as usize], |a, k| a + (weights[(nz as u64 * oc + k) as usize] as i64 - wz) * (self.byte(in_at(x, y, k)) as i64 - 128));
                        self.put(out_at(x, y, oc), (job::libm_round(acc as f64 * scale) + oz as f64).clamp(0.0, 255.0) as u8);
                    }
                }
            }
        }
        self.left = Some(2);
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
    // Mesa's y strides overlap the channels one row apart; whole planes (with tile height 4 or 1, or two planes) do not.
    assert_eq!((r.experiments, r.adaptable, r.adapted_passed, r.outside_writes), (18, 3, 3, 0), "{r:?}");
    assert!(has(&lines, "MESA'S Y STRIDES: NOT ADAPTABLE"), "{lines:?}");
    for name in ["Y STRIDES 1024", "Y 1024, TILE HEIGHT 1", "Y STRIDES 2048"] {
        assert!(lines.iter().any(|l| l.starts_with(&format!("{name} ADAPTED AFFINE")) && l.ends_with(": PASS")), "{name}: {lines:?}");
    }
    assert!(has(&lines, "Y STRIDES 1024 CH 2: 32 OWN ROWS, FIRST AT OUT +0x800 STEP 0x20 FROM IN +0x800 STEP 0x20; MESA +0x10000/+0x10000, BYTES +0x800/+0x800: AS BYTES"), "{lines:?}");
    assert!(has(&lines, "Y STRIDES 1024 RUNS 00=f0*32 20=f1*32 40=41+1*32"), "{lines:?}");
    // One y stride alone leaves the other side's channels overlapping.
    assert!(has(&lines, "OUT Y STRIDE 1024: NOT ADAPTABLE (PLANES OVERLAP)"), "{lines:?}");
    assert!(has(&lines, "IN Y STRIDE 1024: NOT ADAPTABLE"), "{lines:?}");
    assert!(has(&lines, "PROBE BIAS CH 0: GOT [0, 0"), "{lines:?}");
    assert!(has(&lines, "PROBE BIAS CH 1: GOT [59, 59"), "{lines:?}");
    assert!(has(&lines, "PROBE BIAS CH 2: GOT [255, 255"), "{lines:?}");
    assert_eq!(e.starts, 1 + 3 + 18 + 3 + 1 + 1);
    assert!(lines[0].starts_with("IDENTITY MODEL 0x9000"));
    assert!(lines[1].starts_with("AT START: CLOCK 0x00070100, IDLE 0x7fffffff"));
    assert!(lines.iter().any(|l| l.contains("FORCED TIMEOUT: Reset")));
    assert!(lines.len() < 120, "{} lines", lines.len());
}

#[test]
fn a_core_that_reads_the_y_strides_as_mesa_does_fails_the_builders_job() {
    let (r, lines, _) = run(|e| e.kind = Kind::Mesa);
    for l in &lines { println!("{l}"); }
    // Rows per plane: whole-plane y strides put channels 1 and 2 32 KiB and 64 KiB away, past the output region.
    assert!(r.done && !r.passed, "{r:?}");
    assert_eq!((r.adaptable, r.adapted_passed), (1, 1), "{r:?}");
    assert!(lines.iter().any(|l| l.starts_with("MESA'S Y STRIDES ADAPTED AFFINE") && l.ends_with(": PASS")), "{lines:?}");
    assert!(has(&lines, "MESA'S Y STRIDES CH 1: 32 OWN ROWS, FIRST AT OUT +0x400 STEP 0x20 FROM IN +0x400 STEP 0x20; MESA +0x400/+0x400, BYTES +0x20/+0x20: AS MESA"), "{lines:?}");
    assert!(r.outside_writes > 0);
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
    assert_eq!(r.adapted_passed, 0);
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
