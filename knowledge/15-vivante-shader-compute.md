# 15 — Vivante shader compute: running MIND's own programs on a VIP NPU's shader (PPU) cores

**Revision:** 2026-12-16. **Why:** the A733's VIP9000NANODI runs half floats only on its shader core
(`NNCoreCount_FLOAT16 = 0`), and no open driver dispatches compute on a Vivante shader. This file records how MIND
builds such a dispatch from open sources, what each source settled, and what the board did. **Scope.** Encoder and
dispatch host-tested on `claude/178-DRV-0158-a733-npu-shader`; board results only for the one boot, image and log named
below (MC-12.1, 12.2). Not in `main` yet; no interface offers it (MC-12.3). Issue: 178-DRV-0158. Hardware facts:
[hwdocs/vip9000nanodi-shader.md](../hwdocs/vip9000nanodi-shader.md).

## Sources, in the order they were tried

| Source | Licence | What it gave | What it did not |
|---|---|---|---|
| Mesa 5ebfd870 `src/etnaviv/isa/etnaviv.xml` | MIT (Igalia) | Every instruction field; opcodes; types; immediates | Nothing on `SH_END_OF_BB` |
| Mesa `src/etnaviv/isa/tests/disasm.cpp` | MIT | ~70 instruction vectors (words + text), verified by Mesa's CI both ways; 22 are MIND's golden tests | — |
| Mesa `etnaviv_compiler_nir*.c` | MIT | How Mesa uses LOAD (U32, base + byte offset), STORE (U32, denorm), CONV for f2f16 (type F16, imm 0) and f2f32 (type F32, imm 1), integer ops | Mesa's gallium driver has **no compute dispatch** (`launch_grid`, `CL_*` unused) |
| Mesa hwdb `allwinner/gc_feature_database.h` | MIT | This core's shader features (one core, 256 threads, 64 temps, 512 instructions, HALTI5, `SH_END_OF_BB`, `REG_HalfFloatPipe`, `FP32_TO_FP16_CONV_FIX = 0`) | Untested on the core by Mesa |
| etna_viv rnndb `state_3d.xml` | MIT | `CL_*` states with docs: `VALUE_ORDER` (3: global id in t0, local id in t1), KICKER, workgroup fields | The order of states a working dispatch needs |
| VeriSilicon galcore, linux-imx 5a0a5e71, `gc_hal_kernel_hardware_func_flop_reset.c` | MIT (dual MIT/GPL) | A complete, vendor-written PPU dispatch (the flop reset): every state and value, the end-of-block rule, a 4-instruction program with EVIS dp2x8 | What the end-of-block bits mean |
| Linux mainline `etnaviv_flop_reset.c` (2025) | GPL-2.0: facts only | Confirms the state list on the i.MX8MP VIPNano-Si+ | Its workgroup block is shifted against galcore's (nine states from 0x940: scales 0, 4, 1 where galcore has 4, 1, 0) and its instruction words carry type 0 where galcore's carry u8; galcore was taken as the reference |
| vipcore 2.0 (this board's NPU driver) | MIT | — | No PPU flop reset in this version |
| ACUITY's FP16 graph (facts only, the maintainer's word of 2026-12-16) | restricted | Earlier (178-DRV-0154): two `CL_KICKER` writes, `PS_INST_ADDR`, uniforms at 0x36000, no NN descriptor | **Not read for this task**: the open sources were enough |

## Method

- **Golden bytes, not reasoning.** `tools/npu_shader_golden/galcore.sh` fetches galcore's file at a pinned commit,
  checks its SHA-256, compiles its PPU functions on the host with stand-ins, and prints the 16 instruction words (end of
  block on and off) and the 118 command words; `tests/data/a733_npu_galcore_ppu.txt` holds the output, nothing of
  galcore's text. MIND's `ppu::dispatch_words` and `ppu::end_of_block` must reproduce them exactly.
- **Mesa's vectors** check the encoder field by field (destination masks, swizzles, negate/absolute, s20/u20/f20
  immediates, types, rounding, pack, left shift, denorm).
- **A model core** in `tests/a733_npu_ppu_host.rs` parses the front-end stream, runs the thread walker and interprets
  the instruction subset with the semantics the board check predicts; the whole check runs on it. It checks the
  programs' logic (registers, swizzles, offsets, packing), not the hardware.
- **One boot, many dispatches.** Each dispatch has a stated prediction, a 100 ms deadline and the soft reset of
  178-DRV-0154 behind it; the check adapts the later dispatches (marks or not, group size) to the earlier results.

## Programs

- f16 data in memory, converted in the shader: either Mesa's CONV, or integer instructions (the half's magnitude bits
  shifted left 13 and multiplied by 2^112, the sign or-ed in; back: |x| × 2^-112, the 13 dropped bits rounded to even
  by integer adds, the sign from bit 31). Arithmetic in f32 multiply-adds (unfused on this core), rounded to even.
- Thread i reads point i (x | y << 16, z: 8 bytes), writes its result the same way.

## Board results

One boot, 2026-12-16 15:36 UTC, Orange Pi 4 Pro, image 7602ae9f1, log `8b8e1afb…` (issue 178-DRV-0158 has the table):

- Every one of nine dispatches ran as predicted except where predicted as possible: CONV flushes half subnormals.
- galcore's own program ran first and wrote 384/384 bytes as galcore means them: the dispatch taken from the flop reset
  works on a core it was not written for (NXP's galcore drives i.MX GPUs and the i.MX8MP's VIPNano; this is a VIP9000NANODI).
- MIND's own programs, encoded from Mesa's ISA, ran with and without galcore's end-of-block marks (the unmarked one was
  two instructions long).
- The FP16 target of 178-MOB-0024 was met on the shader core: 0.00209 against 0.01 (ACUITY's Ubuntu run of 2026-12-10:
  0.002222), every half equal to the CPU's f32 prediction, by CONV and by integer conversions alike.
- Times: each dispatch ended within the service's 1 ms poll; the run does not measure them more finely.

## Negative results and traps

- Mesa's encoder alone cannot target this core: it has no notion of `SH_END_OF_BB` (its patterns require bits 6..10
  zero), and no compute dispatch.
- galcore's img_load/img_store in EVIS mode use bits 23..30 for the EVIS start and end, not the write mask.
- CONV flushes half subnormals to zero (board, 2026-12-16). A float MOV of a half's bit pattern (an f32 denormal) might be
  flushed as well: MIND moves bit patterns with integer OR (untested whether the MOV would flush).
- `PS_INST_ADDR` is taken aligned to 0x100 (rnndb); MIND's shader sits at the pool's +0x1000. An unaligned address was not
  tried.
