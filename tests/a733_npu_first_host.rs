//! The A733 NPU service's board check (first.rs) on a model core that runs the job its commands name (178-DRV-0154).
#![allow(dead_code)]
mod fe { include!("../a733_npu/src/fe.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
use std::collections::HashMap;

// A core that, when started, reads its commands from the pool: a WAIT first means a stream that never ends; otherwise
// it runs the NN job the descriptor names with the arithmetic Mesa's encoding implies, then raises event 4.
struct Exec { regs: HashMap<usize, u32>, pool: *mut u8, base: u64, clock: u64, pending: u32, left: Option<u32>,
    identity: [u32; 3], skew: i32, never: bool, stuck_reset: bool, starts: u32, resets: u32 }
impl Exec {
    fn new(pool: *mut u8, base: u64) -> Self {
        Exec { regs: HashMap::new(), pool, base, clock: 0, pending: 0, left: None, identity: [0x9000, 0x9202, 0x1000_003b], skew: 0, never: false, stuck_reset: false, starts: 0, resets: 0 }
    }
    fn byte(&self, address: u64) -> u8 { unsafe { *self.pool.add((address - self.base) as usize) } }
    fn word(&self, address: u64) -> u32 { u32::from_le_bytes(std::array::from_fn(|b| self.byte(address + b as u64))) }
    fn start(&mut self) {
        self.starts += 1;
        let at = self.regs[&fe::CMD_ADDRESS] as u64;
        if self.word(at) >> 27 == 7 || self.never { return; } // WAIT: never ends
        let descriptor = (0..16).map(|i| (self.word(at + 8 * i), self.word(at + 8 * i + 4))).find(|&(h, _)| h == 0x0801_0428).unwrap().1 as u64;
        let d: [u32; job::DESCRIPTOR_WORDS] = std::array::from_fn(|i| self.word(descriptor + 4 * i as u64));
        let conv_data = job::affine();
        let c = conv_data.conv();
        let (coef, input, output) = (((d[5] & 0x3ff_ffff) as u64) << 6, d[6] as u64, d[7] as u64);
        let cache = job::coefficients(&job::A733, &c, &mut vec![0u8; job::coefficient_room(&job::A733, &c)]).unwrap() as u64;
        // The model cannot decode the stream: it knows each job's weights by its bias words.
        let words: Vec<i32> = (0..3u64).map(|oc| self.word(coef + cache - 12 + 4 * oc) as i32).collect();
        let nz = ((d[0] >> 6) & 0x3fff) as u64;
        let weights: Vec<u8> = if words == [-25000, 20000, 160000] { vec![53; 9] }
            else if words.iter().all(|&w| w == -9898) { (0..9).map(|i| if i / 3 == i % 3 { 255 } else { 53 }).collect() }
            else if nz == 4 { (0..12).map(|i| if i % 4 == 3 { 53 } else { conv_data.weights[3 * (i / 4) + i % 4] }).collect() }
            else { conv_data.weights.to_vec() };
        let (wz, oz) = ((d[22] & 0xff) as i64, ((d[22] >> 8) & 0xff) as i64 + self.skew as i64);
        let scale = job::descriptor_scale(&d);
        let plane = ((d[1] >> 6) & 0x1fff) as u64 * ((d[1] >> 19) & 0x1fff) as u64;
        for oc in 0..3u64 {
            let bias = self.word(coef + cache - 12 + 4 * oc) as i32 as i64;
            for p in 0..plane {
                let acc = (0..nz).fold(bias, |a, ic| a + (weights[(nz * oc + ic) as usize] as i64 - wz) * (self.byte(input + ic * plane + p) as i64 - 128));
                let v = (job::libm_round(acc as f64 * scale) + oz as f64).clamp(0.0, 255.0) as u8;
                unsafe { *self.pool.add((output - self.base + oc * plane + p) as usize) = v; }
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
    let mut pool = vec![0xa5u8; job::POOL_BYTES + 0x1000];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    setup(&mut e);
    let mut lines = Vec::new();
    let r = first::run(&mut e, pool.as_mut_ptr(), pool.len(), 0x4000_0000, |a| lines.push(a.to_string()));
    (r, lines, e)
}

#[test]
fn the_board_check_passes_on_a_core_that_runs_the_job() {
    let (r, lines, e) = run(|_| {});
    for l in &lines { println!("{l}"); }
    assert_eq!(r.identity, [0x9000, 0x9202, 0x1000_003b]);
    assert_eq!(r.init_idle, fe::IDLE_ALL);
    assert!(r.done && r.finite && r.passed, "{r:?}");
    assert!(r.to_simulation <= first::BOUND_SIMULATION && r.to_float64 <= first::BOUND_FLOAT64);
    assert!(r.hang_reset && r.rerun_done && r.rerun_identical, "{r:?}");
    assert_eq!((r.channel_error_steps, r.probe_bias_steps, r.probe_weight_steps, r.four_channels_steps), (0, Some(0), Some(0), Some(0)));
    assert_eq!(e.starts, 6);
    assert!(lines.iter().any(|l| l.starts_with("PROBE BIAS CHANNEL 0: GOT [0, 0")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("PROBE BIAS CHANNEL 2: GOT [255, 255")), "{lines:?}");
    assert!(lines.iter().filter(|l| l.contains("CHANNEL") && l.contains("MAX ERROR 0 STEPS")).count() == 12);
    // Four dumps of 24 lines each, 128 output bytes a line, in hex.
    assert_eq!(lines.iter().filter(|l| l.contains(" OUT ")).count(), 4 * 24);
    assert!(lines.iter().any(|l| l.starts_with("FIRST JOB OUT 0000 0b1a2d03")), "{:?}", lines.iter().find(|l| l.contains("FIRST JOB OUT 0000")));
    assert!(lines[0].starts_with("IDENTITY MODEL 0x9000"));
    assert!(lines[1].starts_with("AT START: CLOCK 0x00070100, IDLE 0x7fffffff"));
    assert!(lines.iter().any(|l| l.contains("FORCED TIMEOUT: Reset")));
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
    assert!(lines.iter().any(|l| l.contains(": FAIL")));
}

#[test]
fn a_core_that_does_not_reset_gets_no_job() {
    let (r, lines, e) = run(|e| e.stuck_reset = true);
    assert!(!r.done && e.starts == 0);
    assert!(lines.iter().any(|l| l.contains("RESET DID NOT COMPLETE")));
}
