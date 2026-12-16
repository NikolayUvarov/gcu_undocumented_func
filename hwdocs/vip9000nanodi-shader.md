# VeriSilicon VIP9000NANODI (the A733's NPU): the shader (PPU) cores as MIND drives them

What MIND has found about the shader cores of the Allwinner A733's NPU: what its hardware database says, how a compute
dispatch is programmed, how instructions are encoded, and what the board did with MIND's dispatches. The NN cores, the
identity, the power-up and the front end are in [vip9000nanodi.md](vip9000nanodi.md) (the NN agent's). Method and
provenance: [knowledge/15-vivante-shader-compute.md](../knowledge/15-vivante-shader-compute.md). Record: issue
178-DRV-0158.

**Scope of the board facts below** unless a line says otherwise: Orange Pi 4 Pro (Allwinner A733), MIND booted by a warm
reboot from Ubuntu with the firmware's clocks; the NPU powered, reset and clocked by init's list (178-KRN-0341), polled
(SPI 65 not lent), its MMU off, physical addresses below 4 GiB, the pool uncached; bench image of
`claude/178-DRV-0158-a733-npu-shader-bench`; log over the effector485 cable. Observations on one board, not proofs
(MC-12.1, 12.2).

## What the hardware database row says (no board run needed)

Mesa 5ebfd870, `src/etnaviv/hwdb/allwinner/gc_feature_database.h` (MIT), row `vip9000nano-di+` (model 0x9000, revision
0x9202, product 0x5090009, ECO 0x8000000, customer 0x1000003b). VeriSilicon's database, never checked on this core by
Mesa; MIND has not read these values from the hardware (the feature registers read 0 on this generation).

| Field | Value | Meaning for MIND |
|---|---|---|
| NumShaderCores | 1 | galcore's thread allocation divides by 4 × this |
| ThreadCount | 0x100 | 256 threads |
| TempRegisters | 0x40 | 64 temporaries per thread (`PS_TEMP_REGISTER_CONTROL` ≤ 64) |
| InstructionCount, InstructionMemorySize | 0x200, 0x200 | 512 instructions |
| NumberOfConstants | 0x140 | 320 vec4 uniforms (0x36000 on, `SH_HALTI5_UNIFORMS`) |
| REG_Halti0 … REG_Halti5 | 1 | HALTI5 states (uniforms at 0x36000, `PS_NEWRANGE_*`, `PS_ICACHE_COUNT`) |
| REG_InstructionCache, SH_ICACHE_PREFETCH | 1, 1 | instructions fetched from memory at `PS_INST_ADDR` |
| REG_ThreadWalkerInPS, COMPUTE_ONLY | 1, 1 | compute through the thread walker (`CL_*` states) |
| SH_END_OF_BB | 1 | instructions carry end-of-block marks (galcore's rule below); Mesa does not support this |
| SH_NO_ONECONST_LIMIT | 1 | an instruction may read two different uniforms |
| REG_HalfFloatPipe | 1 | a half-float pipe |
| ALU_FP16_INSTRUCTIONS | 0 | — |
| FP32_TO_FP16_CONV_FIX | 0 | a fix this core lacks: f32→f16 conversion may differ (unverified) |
| SH_FP32_FMA_SUPPORT | 0 | multiply-adds are not fused |
| REG_Evis, EVIS_VX2 | 1, 1 | VeriSilicon's vision instructions (dp2x8 …) |
| NNCoreCount_FLOAT16 | 0 | half floats do not run on the NN cores |

## The compute dispatch (VeriSilicon galcore's PPU flop reset, MIT)

linux-imx 5a0a5e71, `drivers/mxc/gpu-viv/hal/kernel/arch/gc_hal_kernel_hardware_func_flop_reset.c`,
`_ProgramPPUCommand`; register names from Mesa's `state_3d.xml.h`. In order, with the values galcore uses
(`a733_npu/src/ppu.rs`, `dispatch_words`, reproduces its 118 words; host test):

| State | Value |
|---|---|
| `GL_API_MODE` 0x384c | 2 (OpenCL) |
| semaphore and stall, FE ← PE | 0x701 |
| `SH_HALTI5_UNIFORMS` 0x36000 on | the uniforms, each LOAD_STATE block padded to 8 bytes with 0xffffffff |
| `CL_CONFIG` 0x0900 | 0x02000002, rewritten to 0x03000002 below (2 dimensions; value order 3: global id in t0, local id in t1) |
| `VS_ICACHE_INVALIDATE` 0x08b0 | 0x1f |
| `PS_VARYING_NUM_COMPONENTS(0)` 0x1080, `PS_SAMPLER_BASE` 0x1058, `PS_UNIFORM_BASE` 0x1024, `PS_NEWRANGE_LOW` 0x087c | 0 |
| `PS_TEMP_REGISTER_CONTROL` 0x100c | temporaries used |
| `PS_NEWRANGE_HIGH` 0x1090 | instructions |
| `PS_INST_ADDR` 0x1028 | the shader's address (rnndb: aligned to 0x100) |
| `SH_CONFIG` 0x15600 | 2 (round to nearest even) |
| `VS_ICACHE_CONTROL` 0x0868 | 1 |
| `PS_ICACHE_COUNT` 0x1094 | instructions − 1 |
| `PS_INPUT_COUNT` 0x1008 | 0x1f01 |
| 0x08a0, 0x0aa8, 0x381c, 0x1030, 0x3888, 0x1048 | 0 |
| `VS_OUTPUT_COUNT` 0x0804 | 1 |
| `CL_UNK00924` 0x0924 | 0 |
| `CL_THREAD_ALLOCATION` 0x091c | ⌈group threads / (4 × shader cores)⌉ |
| `CL_GLOBAL_WORK_OFFSET_X/Y/Z` 0x092c, 0x0934, 0x093c | 0 |
| `CL_GLOBAL_SCALE_X/Y/Z` 0x0958, 0x095c, 0x0960 | the global id's step per thread (galcore: 4, 1, 0) |
| `CL_WORKGROUP_COUNT_X…SIZE_Z` 0x0940, six states | groups x − 1, groups y − 1, 0xffffffff, size x − 1, size y − 1, 0x3ff |
| `CL_KICKER` 0x0920 | 0xbadabeeb |
| `GL_FLUSH_CACHE` 0x380c | 0xc20, then a semaphore and stall, then 0xc23, 0xc23, `TS_FLUSH_CACHE` 0x1650 = 1, 0xc23 |

MIND appends its usual tail (178-DRV-0154: semaphore 0x30000701 and stall, flush, event 4, end).

## Instructions

128 bits, the fields of Mesa's `src/etnaviv/isa/etnaviv.xml` (MIT): opcode bits 0..5 and bit 80; condition 6..10;
saturate 11; destination use 12, register 16..22, write mask 23..26; rounding 32..33; pack 34 (inverted); left shift
35..37; denorm 42; type bit 53 and bits 94..95; sources at 43, 70 and 99 (use, 9-bit register, swizzle, negate,
absolute, addressing mode, register group; group 7 an immediate of 20 bits, its kind in the addressing mode). 22 of
Mesa's own disassembler vectors are host tests of MIND's encoder.

**End-of-block marks** (`SH_END_OF_BB = 1`): galcore's `gckPPU_IsEndOfBB` (MIT) sets, on every instruction it emits for
such a core, bit 35 for moves, selects, compares and sets (opcodes 0x09, 0x0a, 0x0b, 0x0f, 0x10, 0x31, 0x56), nothing
for branches, calls, returns and texkill, and bits 6..10 = (opcode & 0x1f) | 4 for the rest. That the low bits come from
the opcode looks like an artefact of galcore's code; MIND copies the rule as is. A two-instruction program also ran without
them (board results); longer programs have only been run with them.

## Board results (first run, 2026-12-16 15:36 UTC)

Image `claude/178-DRV-0158-a733-npu-shader-bench` 7602ae9f1 (`a733_npu.elf` `08c95c11…`), seeded ISO `e491cd7b…`; cable log
SHA-256 `8b8e1afb37d0e6fd4b6538c9bb9fe98bcc3ade56499febed9a7ecfea306d9826`; pool at physical 0xf13c0000. Details and
the predictions stated before the run: issue 178-DRV-0158.

| Fact | Evidence |
|---|---|
| The dispatch above (galcore's states and values, OpenCL mode, MMU off, physical addresses) runs shaders on this core | galcore's own program: 384/384 output bytes as predicted; eight further dispatches done, none timed out |
| The global id is in t0.x as an integer with `CL_CONFIG` 0x03000002 and global scale 1 | the index program stored out[i] = i for 256 threads |
| Groups of 16 threads with `CL_THREAD_ALLOCATION` 4 work | the same 256/256 |
| A program without galcore's end-of-block marks also ran (two instructions: LSHIFT, STORE) | 256/256; longer programs were run with the marks only |
| Mesa's LOAD/STORE (U32, base + byte offset, two-word masks) and f32 MAD (unfused, nearest even) behave as Mesa uses them | the multiply-add 256/256 exact; the affine 3072/3072 halves equal to the CPU's f32 arithmetic |
| Mesa's CONV f16→f32 (F32, imm 1) and f32→f16 (F16, imm 0) convert exactly, rounding to nearest even, but **flush half subnormals to zero** both ways; the high half of the result word is 0 | 14/16 and 15/16: only 0x03ff, 0x0001 and 3.0e-5 (0x01f7) came back 0 |
| FP16 in, FP16 out, f32 inside: the fixed affine transform of 1024 points within 0.00209 of float64 (178-MOB-0024's bound 0.01) | both the CONV program (15 instructions) and the integer-conversion one (27) |
| A dispatch of 256 or 1024 threads ends within one 1 ms poll of the service | every dispatch reported 1.01–1.35 ms (one 3.4 ms); finer times not measured |

Not shown: the dispatch's own time; the interrupt (SPI 65 not lent); the MMU; arithmetic in half precision (the f16 ALU
types, EVIS); programs with branches; more than one shader core (this core has one).
