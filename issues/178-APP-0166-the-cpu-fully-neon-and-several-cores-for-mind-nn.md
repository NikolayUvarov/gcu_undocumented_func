# 178-APP-0166 — The CPU, fully: NEON on aarch64 and several cores for `mind::nn`, measured by `bench nn`

**Type:** tools (`libmind/src/nn`, `nnd`, `bench`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (taken 2026-12-09) · **Blocked by:** — · **Main task:** [178](178-models-on-every-accelerator.md), step 1 · **Roadmap:** track G · **Constitution:** MC-5.1, MC-12.1, MC-12.3

**Asked by:** DRV, 2026-12-02, for the maintainer («как ускорить вывод»), `APP/2026-12-02T1232Z-DRV-inference-faster-all-cores-in-nnd-and-neon-on-the-boards-178-step-1.md` on `internal-dev-messages`. Step 1 of [178](178-models-on-every-accelerator.md) is `APP`'s, with `KRN`.

## Problem

- **One core.** `libmind/src/nn/gemm.rs` runs a model's matrix products on one CPU. The Ryzen 9 5900HX has 8 cores and 16 threads.
- **Plain loops on aarch64.** On x86 the products use AVX2 with FMA. On aarch64 they are plain loops, while every board (the H5, the H618) has NEON, which is base ARMv8-A.
- **No workers on the Ryzen.** `nnd` logs `[NND] READY: QUOTA 16 MIB, 0 WORKERS AT MOST (NO SPAWN_WORKERS: NOTHING PARSED OR RUN)` there, so it runs no model at all.
  - This is the machine's setting, not a fault: without a line `nnd <MiB>` in `data/memory.conf`, `init` gives `nnd` the default quota and no right to workers (262-KRN-0178).
  - A line such as `nnd 2048` gives both at the next start.

## Plan

1. **NEON** for the f32 and int8 products on aarch64 (`core::arch::aarch64`), beside the AVX2 path.
   - The same results as the plain loops: exactly for int8; for f32, within the tolerance the x86 path keeps.
   - The plain loops stay for a CPU with neither, and for the tests' reference.
2. **Several cores.** A product's rows (or tiles) split over the workers of one job, each writing its own rows of the output.
   - The split's arithmetic first, host-tested.
   - Then `nnd`'s job protocol, within the job's quota (MC-5.1).
   - What the kernel must give (`SPAWN_WORKERS`, shared memory between workers) goes to `KRN` as a request.
3. **`dictate --bench`** (in place of `bench nn`, as `bench` is `KRN`'s): products and a model's time on 1 core and on N, and with and without SIMD, so the gain is measured on each machine (MC-12.1).

## Acceptance criteria

- **Host tests:**
  - the NEON products against the plain loops on random shapes, int8 exactly and f32 within tolerance (run where an aarch64 host or QEMU's user mode is at hand);
  - the row split for 1 to 16 workers, every row once, the same output as one worker.
- **QEMU,** x86 and aarch64: the `nncheck` suite as before, and `dictate --bench`'s lines.
- **On the Ryzen and a board:** `dictate --bench` on 1 and N cores, with SIMD, the configuration named.
- **Docs:** `docs/voice` (section 7), `dictate --bench` in its help.

## Progress (2026-12-09): how NEON can reach a program

- **The kernel is ready.** It saves V0–V31, FPCR and FPSR for every task and lets EL0 use them (250-KRN-0056, in `main` since 2026-10-10).
- **The compiler is not, on our target.** Programs are built for `aarch64-unknown-none-softfloat`. There `#[target_feature(enable = "neon")]` is refused: `enabling the neon target feature on the current target is unsound due to ABI issues` (lint `aarch64_softfloat_neon`, deny by default, rust-lang/rust#134375, to become a hard error). Tried in this container with the pinned toolchain.
- **Two ways, to choose with KRN:**
  1. **Inline assembly** with `.arch_extension simd`, as `tests/busy_app.rs` writes its V registers. Nothing changes in the build. The kernels for f32 (`fmla` by element, a 4 × 16 block) and int8 (`smlal` into i32, as the A53 has no `sdot`) are written by hand.
  2. **`nnd` and the voice engines built for `aarch64-unknown-none`**, hard-float, where NEON is on and the intrinsics and the compiler's own vectorizing work. That adds a target to `rust-toolchain.toml` and a line to `scripts/build_aarch64.sh` for those crates: `KRN`'s files. 250-KRN-0056 names this "the tools track's step".
- **Next:** asking KRN which. The second serves every engine at once; the first can start alone.

## Progress (2026-12-09): the split, host-tested (plan, step 2)

- **`gemm::split(m, n, parts, align)`** (`libmind/src/nn/gemm.rs`) cuts an m x n output for at most `parts` workers:
  - first into blocks of whole rows, whose counts differ by one at most;
  - when there are fewer rows than workers (a decoder's step has one), each block's columns as well, in runs of `align` (16 for B in panels; also the AVX2 kernel's width).
- **`gemm::f32_part` and `gemm::i8_part`** compute one part: what a worker will run. For that, the i8 kernels (AVX2 and plain) take C's row stride.
- **`tests/nn_host.rs`, `products_split_over_workers_equal_one_worker`.** For 1 to 16 workers, nine shapes (one row, no k, no rows, 160 columns), align 1 and 16, with and without SIMD:
  - every element of C lies in exactly one part;
  - the parts give the whole product to the bit: f32, i8 in rows and i8 in panels.
- **The tests' SIMD switch.** It is one for the process. The three tests that turn it now hold a lock, as the tests run in parallel: the new test failed once without it.
- **The product's functions are public now** (`Shape`, `Layout`, `f32`, `i8` and the parts), for `bench nn` and the workers' layer.
- **Next, step 2's layer.**
  - The program's workers would hold the model file in a shared memory object, read once (262-KRN-0162), and a shared scratch for A and C.
  - Its own CPU would take one part. Large products only: below a size, one IPC round trip per worker costs more than it saves (`kbench workers` gives the figure).
  - It needs the program's line in `data/memory.conf` (`SPAWN_WORKERS`, 262-KRN-0163); nothing new from `KRN`.

## Progress (2026-12-09): the workers' layer (plan, step 2)

- **`gemm`'s hook.** `gemm::f32` and `gemm::i8` check the shapes, then offer each product to what `gemm::set_workers` set; without it, or when it declines, the product runs on this CPU as before.
- **`mind::nn_pool`** (`libmind/src/nn_pool.rs`):
  - `start(workers, mib)` starts workers of the program, each holding only a memory object it shares with the program (`mib` MiB) and two endpoints: one to take parts, one to answer. `Error::Rights` when the owner did not name the program in `data/memory.conf`.
  - A product of 4 M multiply-adds or more (`MIN_WORK`) that fits the object is copied in: A, B and C dense, B in panels as it is. It is split (`gemm::split`, runs of 16 columns). This CPU computes the first part; each other part goes to a worker, which computes it in place and answers. C is copied back.
  - The workers round as the program does: the header carries its SIMD switch.
  - A worker that ends (its exit notice comes to the answers' endpoint) or does not answer in 30 s ends the pool. Its part is computed here, the result is still whole, and later products run on one CPU.
  - `offer(Some(false))` keeps products on this CPU, to time one CPU against all.
- **`dictate`** starts the pool after the model is checked: `cpu_count - 1` workers, 16 MiB. Its first line says `WORKERS N`.
- **`dictate --bench`** times, with and without SIMD (AVX2 where there is one), each the best of three:
  - an f32 product of 256 cubed and an i8 one with B in panels, on one CPU and on all, comparing the values' checksums;
  - the model on the WAV, comparing the texts.
- **Host test** `products_through_the_workers_hook_equal_this_cpus`: with a hook that computes every product in five parts, MatMul, MatMulInteger and the toy transducer's whole chain give the same values and text.
- **QEMU check** in `dictate_check` (the `tools` suite, x86 and aarch64, 4 CPUs):
  - without a line, `WORKERS 0` and the bench says one CPU;
  - with `dictate 320` in `data/memory.conf`, 3 workers; every bench line says the same values or text, and the toy's text is the host's.
- **`speak`** starts the pool too (32 MiB), after its voice is ready, and says `WORKERS N`. Its QEMU check stops at `--ids`, before the voice, so its products over the workers are measured only on a machine with the voice.
- **The `tools` suite passed** on 1cb60c9c5 (2026-12-09, through Effector, Ubuntu 22.04, QEMU 8.2.2 (qemu.org), TCG, 4 CPUs; QEMU's emulation, not a machine's, MC-12.1). In both, 3 workers, and every bench line the same values or text. The times are the best of three, on one CPU and then on four; the emulated CPU has no AVX2:

  | | f32 256³ | i8 256³ in panels |
  |---|---|---|
  | x86, `acc-2` | 223 → 58 ms | 87 → 23 ms |
  | aarch64, `acc-1` | 1268 → 327 ms | 17 → 5 ms |

  Two earlier runs on `x32` (92d1d78cf) passed the same check (x86 526 → 140 ms) but failed later: the `data/` the check made came before `docs/` in `fm`'s root (fixed in 1cb60c9c5), then the machine's disk was full.
- **Not yet:** the `tts` service. `init` starts it and reads its line for the quota alone, so it has no `SPAWN_WORKERS`: asked of KRN in [requests-KRN.md](requests-KRN.md) (2026-12-09); the model file shared with the workers instead of B copied each product (262-KRN-0162's object), which would let a decoder's one-row products gain too.

## Progress (2026-12-10): NEON through inline assembly (plan, step 1)

KRN has not answered the question of 2026-12-09 (`KRN/2026-12-09T0507Z-APP-…` on `internal-dev-messages`). The first way, inline assembly, needs nothing of KRN's and serves `mind::nn` at once, so it is taken now; a hard-float target for the engines stays open as the question asked.

- **`libmind/src/nn/gemm.rs`, `mod neon`** (aarch64, where the target has no `neon` feature):
  - f32: blocks of 4 rows × 16 columns and 4 × 4, `fmla` by element into 16 accumulators, B copied into a panel 256 rows deep as on x86; the last columns (fewer than 4) through a panel and a block padded with zeros, so that every element is `c + a0 b0 + a1 b1 + …` in k's order with one rounding a step, wherever its column falls. A worker's part therefore gives the whole product's bits.
  - int8, both layouts: B's rows widened (`sxtl`) and less zb, `smlal`/`smlal2` by element into i32; panels parted by `ld2`. Exact. In rows, the last columns (fewer than 16) by plain integer loops.
  - Rows past a multiple of 4 read row i's A again and write a spare block. Loads and stores name their elements (`ld1 .4s`, `.8h`, `.16b`), so each needs only its element's alignment.
  - The blocks use v0–v7 and v16–v31 only. The compiler, on this soft-float target, uses no V register: the built `dictate`'s disassembly shows V registers in these four functions alone.
  - `simd(Some(false))` turns NEON off as it does AVX2; `simd_name()` gives `AVX2`, `NEON` or `NONE`, which `dictate` and `speak` print.
- **`dictate --bench`** first checks the SIMD products against the plain loops on this CPU: m of 1, 3, 4, 5, 7 and 9, k of 1, 2, 7, 16, 33 and 70, n of 1, 3, 4, 5, 16, 17, 31 and 48, strides wider than the rows; i8 in rows and in panels to the bit, f32 within 1e-5 of each element's size (the sum of |a b| and |c|), and the columns past n untouched. Its line: `BENCH: NEON AGAINST THE PLAIN LOOPS: N PRODUCTS, I8 THE SAME, F32 WITHIN 1E-5 OF EACH ELEMENT'S SIZE (WORST …)`.
- **The QEMU check** (`dictate_check`, the `tools` suite) takes `NEON` beside `AVX2` and needs that line wherever SIMD is on.
- **Host:** `tests/nn_host.rs` passes (17), its x86 paths unchanged, `simd_name` checked. The NEON code cannot run on this x86 host; its evidence is the `tools` suite on aarch64, recorded below once run.
- **The `tools` suite passed on aarch64** at `8d3e848c5` (i9 through Effector: QEMU 8.2.2 for aarch64, TCG on x86-64, 4 CPUs). `dictate` says `SIMD NEON`, and the toy's text is the host's.
  - **Against the plain loops:** 612 products, i8 the same to the bit, f32 at most 1.9e-7 of an element's size off.
  - **On one CPU and on four** every line gave the same values or text. The products' times are the best of three, in ms; the model's are one run each, as `dictate --bench` timed it once until the fix below:

    | | f32 256³ | i8 256³ in panels | the model on 331 ms of speech |
    |---|---|---|---|
    | NEON | 166 → 48 | 33 → 11 | 88 → 70 |
    | no SIMD | 1,765 → 502 | 30 → 10 | 74 → 69 |

  - **What these say.** On this target the plain f32 loops go through soft-float routines, and NEON's multiply-adds take f32 products ten times faster in QEMU. QEMU emulates each NEON instruction through helpers, while it translates integer loops well, so i8 shows no gain here; the toy model's products are too small for either. A processor's own figures come from a board (MC-12.1).
- **The model timed once, found on x86** (the `tools` suite at `3aae78f9f`, i9, QEMU 8.2.2, 4 CPUs, no AVX2 in QEMU's CPU, so no SIMD; 17 checks passed): it gave 93 ms on one CPU and 7 ms on four, as the first run paid alone for what the model sets up once. `dictate --bench` now times the model three times like the products and keeps the best, as this issue's plan said; the suite's line names it `MODEL`.
- **Again at `e2bfe9305`** (i9, QEMU 8.2.2, 4 CPUs): the `tools` suite passed on x86-64 and on aarch64, 17 checks each. The model's times, now the best of three, on one CPU and on four:
  - x86-64, no SIMD: 7.9 and 7.7 ms;
  - aarch64, NEON: 69.9 and 69.0 ms; no SIMD: 67.5 and 66.7 ms. This model's products are too small for the workers or for NEON to help.

  The products' times and the check against the plain loops were as at `8d3e848c5`: NEON f32 174 → 48 ms against 1,870 → 518 ms; 612 products, f32 at most 1.9e-7 off.
- **Still to do:** `dictate --bench` on a board running MIND Core and on the Ryzen (the acceptance criterion), by hand, as the Effector agent there runs only `health`; the hard-float target, if KRN chooses it, for the compiler's own vectorizing.
- **Docs:** `docs/voice/README.md` and `README_RU.md`, section 7.

## Related

[178](178-models-on-every-accelerator.md); [262](262-model-runtime-on-the-machines-full-hardware.md) (`nnd`); 262-KRN-0178 (`nnd` as a boot service); DRV's 178-DRV-0128 (the Ryzen's GPU, step 3).
