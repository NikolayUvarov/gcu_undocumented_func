# 178-DRV-0158 — the A733 NPU's shader (PPU) cores: compute dispatch, FP16 first

**Type:** driver (the shader-core path of `a733_npu`) · **Owner:** `DRV` (the A733's Claude session, MOB track) · **Priority:** P1 · **Status:** open (2026-12-16): encoder, dispatch and board check built and tested on the host; the first board run waits · **Blocked by:** a board run (the board lock; one boot per stretch, a second one by agreement) · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.2, MC-12.3

## Problem

The A733's VIP9000NANODI (model 0x9000, revision 0x9202, customer 0x1000003b) runs 8-bit and 16-bit integer convolutions on its NN cores ([178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md), [178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md)). Its hardware database row says `NNCoreCount_FLOAT16 = 0`: half floats do not run on the NN cores. They run on its shader cores, the "PPU" (`REG_HalfFloatPipe = 1`, one shader core, 256 threads). [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md)'s FP16 target, the fixed 3×3 affine transform of 1024 points with FP16 inputs and outputs within 0.01 of float64, is therefore a shader-core task. MIND has never run anything on those cores.

## What the sources settle (2026-12-16)

Fully open sources first, as the rules ask. They settled everything this task needed so far; **nothing was read from ACUITY's output for this task**. The step-2 facts of 178-DRV-0154 (ACUITY's FP16 graph writes `CL_KICKER` twice, `PS_INST_ADDR` and uniforms at 0x36000) only confirmed the direction.

| Question | Source (licence) | Answer |
|---|---|---|
| Instruction encoding (128 bits: opcode, type, destination, three sources, immediates, rounding, pack, left shift, denorm) | Mesa 5ebfd870, `src/etnaviv/isa/etnaviv.xml` (MIT) and its 70-odd disassembler vectors in `isa/tests/disasm.cpp` | `a733_npu/src/ppu.rs` encodes them; 22 vectors, Mesa's own words, are host tests |
| The compute dispatch: which states, in which order, with which values | VeriSilicon galcore, linux-imx 5a0a5e71, `gc_hal_kernel_hardware_func_flop_reset.c` (dual MIT/GPL; MIT chosen): `_ProgramPPUCommand` | OpenCL API mode, uniforms at 0x36000, two `CL_CONFIG` writes, the instruction cache states, `PS_INST_ADDR`, the thread walker (scale, offset, group counts and sizes), `CL_KICKER` = 0xbadabeeb, the flushes. `ppu::dispatch_words` reproduces galcore's 118 words exactly for galcore's own parameters (host test) |
| What the first temporaries hold | etna_viv rnndb `state_3d.xml` (MIT), `CL_CONFIG.VALUE_ORDER` | Value order 3: the global id in t0, the local id in t1 |
| This core's shader features | Mesa's hwdb `allwinner/gc_feature_database.h` (MIT), row `vip9000nano-di+` | One shader core, 256 threads, 64 temporaries, 512 instructions, 320 uniforms, HALTI0-5, `SH_END_OF_BB = 1`, `SH_NO_ONECONST_LIMIT = 1`, `REG_HalfFloatPipe = 1`, `ALU_FP16_INSTRUCTIONS = 0`, `FP32_TO_FP16_CONV_FIX = 0`, `SH_FP32_FMA_SUPPORT = 0`, `COMPUTE_ONLY = 1`, EVIS with `EVIS_VX2 = 1` |
| `SH_END_OF_BB`: what an instruction needs on such a core | galcore's `gckPPU_IsEndOfBB` (MIT) | Moves, selects, compares and sets get bit 35; other non-branch instructions get bits 6..10 = (opcode & 0x1f) \| 4. Mesa has no support for the feature. The meaning of the bits beyond "a mark" is a guess |
| f32 ↔ f16 in the shader | Mesa's NIR backend (MIT): `f2f16` = CONV, type F16, immediate 0; `f2f32` = CONV, type F32, immediate 1 | Used as is; `FP32_TO_FP16_CONV_FIX = 0` warns that this core's f32→f16 conversion may differ, so the check also converts with integer instructions |
| Memory access | Mesa's NIR backend: `load_ubo` (LOAD, U32, base + byte offset), `store_global_offset` (STORE, U32, denorm) | Used as is, offsets computed by LSHIFT as Mesa's own code does |
| A known-good program for a PPU | galcore's flop reset (MIT): img_load, img_load, EVIS dp2x8, img_store on a 64×6 u8 image | Its 16 words for one shader core and `SH_END_OF_BB` are `GALCORE_PPU`; the check runs them first |

Negative results: Mesa's gallium etnaviv driver has no compute dispatch (no `launch_grid`, no `CL_*` use) at 5ebfd870; Mesa's Teflon runs NN and TP jobs only. The mainline Linux etnaviv driver gained a PPU flop reset in 2025 (`etnaviv_flop_reset.c`, GPL-2.0, facts only): its workgroup block writes nine states from `CL_WORKGROUP_COUNT_X` with the global scales shifted by one place against galcore's and its instruction words carry type 0 where galcore's carry u8, so galcore's own code was taken as the reference instead. vipcore 2.0 (this board's NPU driver) has no PPU flop reset.

## Plan

1. **Host side (done 2026-12-16).** `ppu.rs`: the encoder, galcore's end-of-block rule, the dispatch builder, f16 ↔ f32 on the CPU. `ppu_check.rs`: the board check. `tools/npu_shader_golden/galcore.sh`: galcore's words as golden data. `tests/a733_npu_ppu_host.rs`: Mesa's vectors, galcore's words and commands, the half floats (every pattern round trips; 300 random singles against a search), and the whole check on a model core that interprets the instruction subset as predicted.
2. **First board run** (`a733_npu` with the word `shader`): every dispatch logged against the predictions below.
3. From its result: the FP16 path the service will offer (an interface proposal through 178's contract, not a fact yet), then wider shapes (any 3×3 or N×K matrix, batches), then int8/int16 on the shader cores if the NN cores' paths leave gaps.

## Predictions for the first board run (stated 2026-12-16, before it)

In order; each one is reported with its outcome (done, reset, quarantined), its time and its first words. A dispatch that times out (100 ms) is reset and the next one runs.

1. **galcore's program** (64×6 image of ones): all 384 output bytes 2, nothing past the image, the input unchanged.
2. **Index, galcore's marks:** 256 threads, out[i] = i, nothing past them.
3. **Index, Mesa's words without marks:** no prediction (it shows whether the marks matter).
4. **Index, groups of 16** (thread allocation 4): as 2.
5. The rest uses the marks unless only 3 passed, and groups of 16 if 4 passed. **f32 multiply-add** out = in × 0.5 + 3: 256/256 exact.
6. **CONV f16→f32** on 16 patterns: 16/16 exact (two subnormals may come back as zero if the core flushes them).
7. **CONV f32→f16** on 16 values: the low half equals round-to-nearest-even at 16/16; the high half is reported as found. A difference would be the unfixed conversion of `FP32_TO_FP16_CONV_FIX = 0`.
8. **Affine FP16 with CONV** on job::points() (1024 points; x, y, z halves in 8 bytes; f32 multiply-adds rounded to even each step): max |NPU − float64| ≤ 0.0025, so within the bound 0.01; every half equal to the CPU's f32 prediction unless 7 showed a different conversion.
9. **Affine FP16 with integer conversions:** the same bound; equal to the prediction except where the core flushes f32 subnormals (outputs below 2^-14 in magnitude).

The test passes (`SHADER TEST COMPLETE`) when 1 and 2 hold, 8 or 9 meets the bound, and the core is not quarantined. It would be evidence for this board, this image and these dispatches only (MC-12.1, MC-12.2); it would not make the shader path a supported interface (MC-12.3).

## Acceptance criteria

- [x] Encoder and dispatch builder checked on the host against Mesa's and galcore's own words.
- [ ] A shader dispatched by MIND runs on the board's PPU and its output matches the prediction (2 above).
- [ ] The FP16 affine transform on the shader cores within 0.01 of float64 on the board, with the NPU and CPU times.
- [ ] The service offers the FP16 path through 178's accelerator contract (KRN and APP review).
- [ ] `hwdocs/vip9000nanodi-shader.md` and `knowledge/` hold what was learned, negative results included.

## Related

[178-MOB-0024](178-MOB-0024-a733-npu-native-path.md) (the FP16 target), [178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md) (the service, front end and reset this task reuses), [178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md) (the NN cores' jobs), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md) (init's grants), [hwdocs/vip9000nanodi-shader.md](../hwdocs/vip9000nanodi-shader.md), [knowledge/15-vivante-shader-compute.md](../knowledge/15-vivante-shader-compute.md).
