//! The A733 NPU service's board check (first.rs) on a model core that runs the jobs its commands name (178-DRV-0154).
#![allow(dead_code)]
mod fe { include!("../a733_npu/src/fe.rs"); }
mod mmu { include!("../a733_npu/src/mmu.rs"); }
mod job { include!("../a733_npu/src/job.rs"); }
mod first { include!("../a733_npu/src/first.rs"); }
use std::collections::HashMap;

include!("a733_npu_model.rs");

fn run(setup: impl FnOnce(&mut Exec)) -> (first::Report, Vec<String>, Exec) {
    let mut pool = vec![0xa5u8; first::POOL_BYTES];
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
    assert_eq!((r.shapes, r.shapes_passed, r.shapes_exact, r.outside_writes), (13, 13, 13, 0), "{r:?}");
    assert!(has(&lines, "3X3 VALID 3>16: DONE IN"), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("3X3 VALID 3>16") && l.contains("EXACT 3136/3136, MAX ERROR 0 STEPS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("3X3 STRIDE 2 SAME 3>16") && l.contains("EXACT 4096/4096") && l.ends_with(": PASS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("TWO LAYERS") && l.contains("EXACT 8192/8192") && l.ends_with(": PASS")), "{lines:?}");
    assert!(has(&lines, "SHAPES 13 OF 13 WITHIN ONE STEP, 13 EXACT; JOBS WRITING OUTSIDE 0"), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("ADDITION 16X16X4: DONE") && l.contains("EXACT 1024/1024") && l.ends_with(": PASS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("DEPTHWISE 3X3 SAME 16") && l.ends_with(": PASS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("PER-CHANNEL 3X3 SAME 3>8") && l.ends_with(": PASS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("3X3 VALID 3>16 ROUNDING: ") && l.contains("HALF-EVEN 3136,")), "{lines:?}");
    assert!(has(&lines, "3X3 VALID 3>16 ROUNDING FIELD 0: DONE IN"), "{lines:?}");
    assert_eq!(lines.iter().filter(|l| l.starts_with("INT16 ")).count(), 5);
    // The fifteenth run's probes on a core that reads ACUITY's form of 16-bit weights.
    assert!(lines.iter().any(|l| l.starts_with("INT16 8-BIT STREAM, KERNEL 4: Done") && l.contains("AS WRITTEN 256 256 OF 256")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("INT16 16-BIT WEIGHTS 258 AND -3: Done") && l.ends_with("AS WRITTEN 256 256 OF 256; WORDS 302 315 -59 -59")), "{lines:?}");
    assert_eq!(r.w16, Some(0));
    assert!(r.int16_affine8.unwrap() <= first::INT16_BOUND && r.int16_affine16.unwrap() <= 0.001, "{r:?}");
    assert!(lines.iter().any(|l| l.starts_with("INT16 AFFINE, 8-BIT WEIGHTS: ") && l.contains("EXACT 3072/3072, MAX 0 STEPS, STRAY 0") && l.ends_with("PASS (BOUND 0.01)")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("INT16 AFFINE, 16-BIT WEIGHTS: ") && l.contains("EXACT 3072/3072, MAX 0 STEPS, STRAY 0") && l.ends_with("PASS (BOUND 0.01)")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("FULLY CONNECTED 256>16: DONE") && l.contains("EXACT 16/16") && l.ends_with(": PASS")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("BANDS 48X48X16") && l.contains("EXACT 36864/36864") && l.ends_with(": PASS")), "{lines:?}");
    assert!(has(&lines, "PROBE BIAS CH 1: GOT [59, 59"), "{lines:?}");
    assert_eq!(e.starts, 1 + 3 + 10 + 3 + 1 + 1 + 6 + 3 + 4 + 4 + 3 + 1 + 1);
    // The core ran behind its page tables, flushed at each init: the start, after each refused job and after the timeout.
    assert!(has(&lines, "RESET AND INIT, PAGE TABLES ON (DESCRIPTOR 0x400111, CONTROL 0x21): IDLE 0x7fffffff"), "{lines:?}");
    assert_eq!((r.confined, e.flushes), (3, 5), "{lines:?}");
    assert!(has(&lines, "OUTPUT IN THE TABLES (+0x15000): Reset"), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("STATUS 0x2 (EXPECTED 2) AT 0x40015000; THE REST UNTOUCHED: STOPPED")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("OUTPUT OVER A PAGE ONLY READ") && l.contains("STATUS 0x3 (EXPECTED 3) AT 0x40003000; THE REST UNTOUCHED: STOPPED")), "{lines:?}");
    assert!(lines[0].starts_with("IDENTITY MODEL 0x9000"));
    assert!(lines[1].starts_with("AT START: CLOCK 0x00070100, IDLE 0x7fffffff"));
    assert!(lines.iter().any(|l| l.contains("FORCED TIMEOUT: Reset")));
    assert!(lines.len() < 80, "{} lines", lines.len());
}

#[test]
fn a_core_that_reads_kernels_transposed_is_told_apart() {
    let (r, lines, _) = run(|e| e.transpose_kernel = true);
    // 1x1 jobs pass; each 3x3 one fails, and matches the transposed simulation instead.
    assert_eq!((r.shapes, r.shapes_passed), (13, 3), "{r:?}");
    assert!(lines.iter().any(|l| l.starts_with("3X3 VALID 3>16") && l.contains("KERNEL TRANSPOSED 3136/3136") && l.ends_with(": FAIL")), "{lines:?}");
    assert!(has(&lines, "3X3 VALID 3>16 OUTPUTS: GOT"), "{lines:?}");
}

#[test]
fn a_core_that_reads_the_y_strides_as_mesa_does_fails_the_builders_jobs() {
    let (r, lines, _) = run(|e| e.kind = Kind::Mesa);
    // Rows per plane: whole-plane y strides put channel 2 64 KiB away, past the pages the core reaches: it is stopped.
    assert!(!r.done && !r.passed, "{r:?}");
    assert!(has(&lines, "ACCESS REFUSED BY THE PAGE TABLES: STATUS 0x"), "{lines:?}");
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
fn a_core_that_does_not_take_the_page_tables_gets_no_job() {
    let (r, lines, e) = run(|e| e.open = true);
    assert!(!r.done && e.starts == 0, "{r:?}");
    assert!(has(&lines, "INIT: PAGE TABLES NOT TAKEN"), "{lines:?}");
}

#[test]
fn a_small_pool_gets_no_job() {
    let mut pool = vec![0u8; first::POOL_NEEDED];
    let mut e = Exec::new(pool.as_mut_ptr(), 0x4000_0000);
    let mut lines = Vec::new();
    let r = first::run(&mut e, pool.as_mut_ptr(), pool.len(), 0x4000_0000, |a| lines.push(a.to_string()));
    assert!(!r.done && e.starts == 0 && lines.iter().any(|l| l.contains("TOO SMALL")));
}

#[test]
fn a_core_that_hangs_on_every_16_bit_stream_runs_only_the_8_bit_affine() {
    let (r, lines, _) = run(|e| e.known = known(false));
    assert_eq!(r.w16, None);
    assert!(lines.iter().filter(|l| l.starts_with("INT16 16-BIT WEIGHTS 258 AND -3") && l.contains(": Reset")).count() == 2, "{lines:?}");
    assert!(r.int16_affine8.is_some() && r.int16_affine16.is_none(), "{r:?}");
    assert!(has(&lines, "INT16 AFFINE, 16-BIT WEIGHTS: NOT RUN, NO 16-BIT STREAM CAME BACK AS WRITTEN"), "{lines:?}");
    // Every job after a hang still runs: the shapes and the forced timeout's rerun.
    assert!(r.hang_reset && r.rerun_identical && r.shapes_exact == 13, "{r:?}");
}

#[test]
fn the_board_check_passes_with_the_pool_anywhere_in_a_section() {
    // The model joins an entry's place to its table's address, as a core may: a table off a multiple of its size fails here.
    for base in [0x4080_0000u64, 0x40f8_3000, 0x40ff_9000] {
        let mut pool = vec![0xa5u8; first::POOL_BYTES];
        let mut e = Exec::new(pool.as_mut_ptr(), base);
        let r = first::run(&mut e, pool.as_mut_ptr(), pool.len(), base, |_| {});
        assert!(r.passed && r.shapes_exact == 13 && r.confined == 3 && r.rerun_identical, "{base:#x} {r:?}");
    }
}
