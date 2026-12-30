# 178-DRV-0155 — the A733's NPU job builder: Mesa's NN v8 encoding for a 1x1 convolution

**Type:** driver (the service's job generation) · **Owner:** `DRV` (the A733's Claude session) · **Priority:** P1 · **Status:** in work (2026-12-30) · **Blocked by:** — for the host part; [178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md) for the board · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-5.1, MC-12.1, MC-12.2, MC-12.3

## Problem

The vendor's NBG 0x00020000 has no loader MIND may carry ([178-MOB-0024](178-MOB-0024-a733-npu-native-path.md#path-decision-2026-12-16)), so the service builds its own jobs.

Mesa's etnaviv ML code is MIT-licensed and gives the NN v8 descriptor (`etnaviv_ml_nn.c`) and the coefficient encoding (`etnaviv_ml_nn_v8.c`). It is pinned at Mesa main `5ebfd870b9c3fd5b1abe573ad9e7e99df1d08346`.

- **This core is in Mesa's tables but untested.** Mesa's hwdb has its row (`vip9000nano-di+`, customer 0x1000003b), but nobody has run Mesa on it.
- **The same format runs elsewhere.** The format is shown on the T527's VIP9000 core.
- **This core differs.** It has no TP engine, and it has features the T527's lacks.

## Plan

1. **Port the subset for one operation.** That operation is a 1x1 convolution with bias, per-tensor 8-bit quantization, and planar (NCHW) tensors, so no TP transpose is needed. Attribute the port in THIRD_PARTY.md under MIT.
2. **The description the service accepts.** It is checked before anything is built: operation, shapes, scales and zero points, weights, buffer handles and sizes. Anything else is refused with the reason, and the client chooses the CPU.
3. **Host tests:**
   - the encoded descriptor and coefficient bytes equal Mesa's for the same inputs, computed with Mesa's code on the host and stored as vectors;
   - an integer reference of the quantized convolution;
   - refusals for shapes, types and sizes out of range.
4. **The first job's predeclared check** ([178-MOB-0024](178-MOB-0024-a733-npu-native-path.md)):
   - the affine transform of 1024 points as a 3x32x32 planar tensor;
   - the tolerance derived before the run (178-MOB-0024): within one output step (0.0235) of the exact integer simulation, and within 0.039 of float64, where the simulated 8-bit error is 0.0147;
   - a float64 reference, all outputs finite;
   - graph, input and output hashes frozen.

   This test is not the FP16 criterion, which stays open.

## Acceptance criteria

- [ ] The host tests above pass. The aarch64 build passes.
- [x] On the board (MC-12.1), through 178-DRV-0154: the first job's outputs are within the predeclared tolerance, timed against the CPU on the same input. A CPU fallback cannot pass it. Met on 2026-12-16 by the fifth run, for that board, configuration and job only. The job ran with the descriptor the builder now writes (y strides 1024): 0.00000 against the simulation, 0.01601 against float64, 1020 µs on the NPU against 1986 µs on the CPU (soft float). The outputs are bytes the NPU wrote over the 0xff sentinel; the service has no CPU path.
- [x] Unknowns are recorded as found: the NN descriptor on this core, and the absence of TP ([hwdocs/vip9000nanodi.md](../hwdocs/vip9000nanodi.md)). Pooling stays unsettled there.

## Related

[178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md), [178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md), [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md).

## Progress, 2026-12-16: the builder, byte for byte against Mesa on the host

`a733_npu/src/job.rs` ports what one 1x1 convolution needs from Mesa main `5ebfd870` (MIT; THIRD_PARTY.md):

- the v8 tiling (32x4 tiles, one superblock on this core's 8 NN cores);
- the Huffman coefficient stream in Mesa's non-ZRL mode: header, one stream per core, and biases carrying the zero-point correction;
- the 34-word NN descriptor, with the float post-multiplier this core has (`NN_FLOAT_POST_MULT`) and full kernel and image caching;
- the commands Mesa's `init_npu`, `emit_operation_nn` and `close_batch` emit, followed by vipcore's tail: semaphore, stall, flush, event 4, end;
- the job laid out in a 20 KiB pool. Each part is on its own 4 KiB: commands, descriptor, coefficients, input, output. The pool must be below 4 GiB.

**Golden vectors.** `tools/npu_mesa_golden/golden.sh` fetches Mesa's own files at that commit, checks their SHA-256, compiles Mesa's encoder and `create_nn_config` with stand-ins, and prints their bytes for the first job's inputs. `tests/a733_npu_job_host.rs` (7 tests) checks the following:

- the coefficients (268 bytes) and the descriptor (136 bytes) equal Mesa's byte for byte;
- the tiling equals Mesa's;
- the command words are exact;
- the pool layout is as described, and out-of-range sizes and addresses are refused;
- the arithmetic Mesa's encoding implies matches the integer simulation and stays within the predeclared bound. That arithmetic is: the bias word with its correction, inputs taken as x − 128, the scale read back from the descriptor, and C rounding.

**The first job's data.** The quantization is exactly that of the 12-10 ranges, so the same constants Mesa's harness took:

- input scale 0.0063952 with zero point 177;
- weight scale 0.0054476 with zero point 53;
- output scale 0.0235026 with zero point 29.

The points are the first 1024 of a 3-D Halton sequence over the input range whose transformed coordinates stay inside the output range. They are deterministic and need no file.

**Result on the model.** The model matches the simulation exactly, and its error against float64 is 0.0160. This is within one output step (0.0235) and within 0.039, the bounds declared before any run. It is a host model of Mesa's encoding, not the hardware (MC-12.2). This core has no TP engine and has features Mesa has never run on, so whether it decodes the same is a question for the board.

The FP16 criterion (≤ 0.01) remains open.

## On the board, 2026-12-16: the job ran; its outputs fail the 8-bit bounds

See [178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md#on-the-board-2026-12-16-the-first-job-ran-natively-its-outputs-fail-the-8-bit-bounds) for the configuration and the log.

The NPU took this builder's descriptor and coefficients and reached the job's event in at most 2.4 ms. Its outputs do not match the integer simulation: the largest error, 5.99, is 255 steps, and channel 0 is off by up to 10 steps. Which part of the encoding this core reads differently is not yet known. The host golden tests still hold; they compare with Mesa, not with this hardware.

## The y strides, 2026-12-16: whole planes on this core

The fourth and fifth board runs ([178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md#fifth-boot-2026-12-16-1332-utc-with-whole-planes-in-the-y-strides-the-affine-job-meets-its-bounds)) showed this core reading the descriptor's `in_image_y_stride` and `out_image_y_stride` differently from Mesa.

- **What the core does with them:** it takes them as the distance between channels in bytes. Mesa writes rows per plane.
- **Why the earlier runs failed:** with Mesa's 32 for a 32×32 image, each channel started one row after the one before.
- **What passed:** with 1024 (one uint8 plane) in both, the affine job met its bounds on the board, byte for byte against the integer simulation.

**The builder's change:**

- `Core::y_strides_in_bytes` is true for `A733`.
- With it, the builder writes width × height into both y strides. Nothing else changes.
- The x strides stay Mesa's, as the row pitch in bytes.

**Host tests:**

- `tests/a733_npu_job_host.rs` (8):
  - still matches Mesa's golden bytes, with the flag off;
  - checks that the A733's descriptor differs only in words 8 and 16, which carry 1024 (4096 for 64×64).
- `tests/a733_npu_first_host.rs` (7):
  - its default model core reads the y strides as bytes, and passes the builder's first job, the probes and the three whole-plane configurations;
  - a core reading them as Mesa does fails the builder's job.

**Status:**

- The aarch64 build of this change has not run. The board's passing build (b5ec88d7c) patched the same two fields after the build step.
- Criterion 2 below is met for this board, configuration and job only. The FP16 target stays open in 178-MOB-0024.

## More shapes, 2026-12-16: k × k kernels, stride 2, padding, relu, several jobs per submit

**The builder now ports the rest of Mesa's v8 path it needs:**

- k × k kernels (1 to 7), with their tiling, coefficient stream and descriptor;
- "same" padding as Mesa offsets it (3 × 3 and 5 × 5);
- the relu bit;
- Mesa's stride-2 lowering (`strided_to_normal`: a stride-1 job on four times the channels). This core has no TP unit, so the CPU reshuffles the input (`reshuffle2`).
- several NN jobs in one submit (Mesa's batch).

**Host tests (`tests/a733_npu_job_host.rs`, 10):**

- They match Mesa's own encoder byte for byte (weights as ordered, tiling, coefficients, descriptor) on five shapes:
  - 3 × 3 valid 3→16;
  - 3 × 3 same 16→16 relu;
  - 1 × 1 3→16;
  - 1 × 1 16→16;
  - 3 × 3 stride 2 same 3→16.
- The vectors are in `tests/data/a733_npu_mesa_golden.txt`, produced by `tools/npu_mesa_golden` from Mesa 5ebfd870, fetched and hash-checked. Nothing of Mesa is kept.
- A further test checks that the reshuffled input times the lowered weights equals the direct strided convolution.

**On the board:** the sixth boot ran seven shapes within one step of the CPU's integer simulation ([178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md#sixth-boot-2026-12-16-1400-utc-the-builders-own-job-and-seven-shapes)). That is evidence for that board and configuration only.

**Not covered:**

- depthwise convolution, pooling, addition, fully connected layers;
- per-channel quantization;
- kernels with padding other than 3 and 5;
- tensors past the 64 KiB bench pool;
- precision beyond 8 bits (178-MOB-0024).

## Depthwise and per-channel, 2026-12-16

**What the builder now ports from Mesa:**

- Mesa's v8 depthwise encoding:
  - one kernel per channel, `weights[(oc * k + ky) * k + kx]`;
  - blocks of at least nine weights, padded with the zero point;
  - the cores' channel order: from the last core's first, every eighth.
- Mesa's per-channel requantisation (`calc_quantization`, `requantize_weights`, `requantize_bias`). This core has no per-channel scales, so the weights go to one scale over all channels, lossy, as Mesa does.

**Host tests:**

- Three more golden shapes match Mesa's own encoder byte for byte, in weights, coefficients, descriptor, requantised scale, zero point and biases:
  - depthwise 3×3 "same" on 16 channels;
  - depthwise 3×3 valid on 12 channels;
  - per-channel 3×3 "same" 3→8.
- `tests/a733_npu_job_host.rs` passes 10/10.

**On the board:** the seventh run ([178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md#seventh-boot-2026-12-16-1434-utc-rounding-found-depthwise-and-per-channel-jobs-the-int16-and-pooling-probes-the-client)) gave exact outputs under rounding to even, for that board and configuration only.

**Still not built:**

- **Element-wise addition** (Mesa's `etna_ml_lower_add_v8`) and **fully connected layers** (Mesa's `etna_ml_lower_fully_connected`): Mesa covers both; they are the next ports.
- **Pooling:** Mesa uses only its first-pixel form; the board's probe of the field settled nothing.
- **Tiling of tensors larger than the bench pool's 8 KiB regions:** not built. Spatial bands with a halo, one job each, would need no larger pool. A larger pool is init's, in 178-KRN-0341's part.

## Layers of real size, 2026-12-30

Until now every job had at most 48×48 points and 16 channels. A layer of a network is larger: 64×64 points with 32 or 64 channels is common. The builder already took such sizes; nobody had compared them with Mesa or run them.

**Against Mesa's encoder.** `tools/npu_mesa_golden/golden.sh DIR large` runs Mesa's own code (5ebfd870, fetched and hash-checked) over six layers of 64×64 and prints lengths and FNV-1a hashes of its weights order, coefficients and descriptor (`tests/data/a733_npu_mesa_large.txt`). `tests/a733_npu_job_host.rs` compares ours: equal for all six. Their coefficient streams go up to 19776 bytes.

**The check** (`a733_npu/src/large.rs`, part of the service's board check): the six layers, and a depthwise layer followed by a 1×1 one in a single submit, as a MobileNet has them. Each job runs five times; before the last run the outputs are filled with 0xff. Every output is compared with the CPU's integer simulation, and nothing may be written past them. It needs a pool of 1 MiB and the page tables (0x10d000). `init` grants 0x1d000, so in `main` the check says that the pool is too small and runs none of them. The core reads all before the outputs and can write only the outputs and their guard.

**Host tests** (`tests/a733_npu_large_host.rs`, 4): the seven jobs exact on the model core; a core one step off, or one that reads Mesa's strides as rows, fails all seven; today's pool runs none and says so; a job that never ends is reset and the six after it pass.

**On the board** (Orange Pi 4 Pro, image AD, bench 58dd9aabb = this branch with bench-only lines, `init`'s pool among them; a warm reboot from Ubuntu, the firmware's clocks, 15:52–15:55 UTC; rings `518ed5b9…` and `3ba93710…`): **7 of 7 exact in each of four checks**, after a first start, a restart when idle, one in the middle of a check and a kill in the middle of a check. That is 1753344 outputs compared a check, none different and none at 0 or 255.

| Job, 64×64 points | Multiplications | Submit to event: least, most of 20 | Multiplications a ns |
|---|---|---|---|
| 3×3 same, 32→64, relu | 75497472 | 480, 490 µs | 157 |
| 1×1, 64→64 | 16777216 | 290, 371 µs | 58 |
| depthwise 3×3 same, 64 | 2359296 | 377, 392 µs | 6 |
| 3×3 stride 2 same, 16→64 (its input reshuffled by the CPU, not timed) | 9437184 | 145, 163 µs | 65 |
| 5×5 same, 16→32 | 52428800 | 344, 922 µs | 152 |
| 3×3 valid, 3→64 | 6642432 | 271, 312 µs | 24 |
| depthwise 3×3, then 1×1, 64→64 | 19136512 | 647, 666 µs | 30 |

- The rate is the layer's multiplications over the least time, those over the padding among them, and those the stride-2 layer needs, not the larger job it becomes.
- **The time follows the bytes more than the arithmetic,** as far as these seven show: three of them write 246–262 KB in 271–378 µs with 2 to 17 million multiplications, and 75 million take 480. That the memory's path is the limit is a guess; the core's counters were not read.
- The CPU's figures in the log (345–2997 ms) are the check's own scalar simulation, built to be plain. They are no measure of what the CPU could do with such a layer.
- This is evidence for that board, build and those jobs (MC-12.1). It is no measurement of a model: no network ran.

**Left:** pooling (Mesa has its first-pixel form only); a client's way to layers of this size, since `idl/npu.wit` 1.0 carries tensors of at most 8 KiB in messages: [178-DRV-0172](178-DRV-0172-npu-wit-tensors-in-lent-memory.md).
