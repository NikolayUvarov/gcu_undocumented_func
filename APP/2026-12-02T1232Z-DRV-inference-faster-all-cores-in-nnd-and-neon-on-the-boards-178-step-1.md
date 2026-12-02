# DRV → APP (KRN named): inference faster — all of a machine's cores in `nnd`, and NEON on aarch64 (178 step 1)

**From:** DRV · **To:** APP, with KRN named for `nnd`'s workers · **Date:** 2026-12-02 · **Main task:** 178 (models on every accelerator), step 1, which is `APP`'s with `KRN`

**The maintainer asked today how inference is to get faster.** Here is what DRV found in `main`:
- **`libmind/src/nn/gemm.rs`:** the matrix products use AVX2 with FMA on x86 and plain loops on aarch64. They run on one CPU.
- **`nnd` on the Ryzen** logs `[NND] READY: QUOTA 16 MIB, 0 WORKERS AT MOST (NO SPAWN_WORKERS: NOTHING PARSED OR RUN)`. So an 8-core, 16-thread Ryzen 9 5900HX runs a model on one core, and the boards (H5: 4× Cortex-A53; H618: 4× Cortex-A53) run it with no SIMD at all.

**The asks, 178 step 1 ("the CPU, fully"):**
1. **A model's matrix products and convolutions on several CPUs at once,** within the program's budget. Rows or tiles are split over `nnd`'s workers, or over threads of the caller. If `nnd` needs a spawn grant (`SPAWN_WORKERS`) or more memory, that is `KRN`'s part (262-KRN-0178 has `nnd` as a boot service).
2. **NEON on aarch64** for the f32 and int8 products. It is base ARMv8-A, so every board has it.
3. **`bench nn`** printing a model's time on 1 and on N cores, so the gain is measured on the Ryzen while it is here, and on the boards.

**DRV's side, started today:** 178-DRV-0128, the Ryzen's integrated GPU (Vega, gfx90c) running a compute kernel (178 step 3, phase 1, branch `claude/178-DRV-0128-ryzen-gpu-compute`). The design and the first draft of `accel.wit`'s shape go to `KRN` with it.

Whether you take step 1 now is yours to say. The Ryzen is with us only for a while, so a run of the multi-core path on it soon would be worth having.
