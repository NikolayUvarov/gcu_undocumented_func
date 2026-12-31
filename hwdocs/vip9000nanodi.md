# VeriSilicon VIP9000NANODI (the A733's NPU): the NN cores as MIND drives them

What MIND has found about the Allwinner A733's NPU: its identity, its power and reset, its front end, and how its NN
cores read Mesa's etnaviv v8 NN descriptor. The shader cores are in [vip9000nanodi-shader.md](vip9000nanodi-shader.md)
(another agent's). Method and provenance: [knowledge/09-npu-vivante-nn-jobs.md](../knowledge/09-npu-vivante-nn-jobs.md).
Records: issues 178-KRN-0341, 178-DRV-0154, 178-DRV-0155, 178-MOB-0024.

**Scope of every fact below** unless it says otherwise:

- Orange Pi 4 Pro (Allwinner A733), MIND booted by a warm reboot from Ubuntu with the firmware's clocks;
- the NPU polled (SPI 65 is not lent by the kernel in these builds), its MMU off (on since 2026-12-30, with the same results: below), physical addresses below 4 GiB;
- bench images of `claude/205-MOB-0023-a733-npu-bench-1216`, logs taken over the effector485 cable, 2026-12-16 (boots 12–15: MIND's ring through Effector's `collect_logs`; the cable received nothing, and since 2026-12-17 it is off the board).

These are observations on one board, not proofs (MC-12.1, 12.2).

## Identity

| Register | Value | Source |
|---|---|---|
| +0x20 model | 0x00009000 | identity read, window image d21bbb077, cable log SHA-256 `fa93a47c…` (178-KRN-0341); the same values under Linux |
| +0x24 revision | 0x00009202 | same |
| +0x28 date, +0x2c time | 0x20230518, 0x18222200 | same |
| +0x30 customer | 0x1000003b | same |
| +0xa8 product | 0x05090009 | same |
| +0xe8 ECO | 0x08000000 | same |

- +0x10 is the read-to-clear interrupt acknowledge: never read it for identity.
- After init's power-up: clock control +0x0 = 0x00070100; idle +0x4 = 0x7fffffff.

## Power, clocks and resets (as init's checked list does them, `common/a733_npu.rs`)

- **PCK-600 domain 4 at 0x07064000:**
  - policy +0x4000;
  - status +0x4008 (0x8 when on);
  - delays +0x4170/4174/4c00/4c04/4c10 = 0x1f1f1f/0x1f1f/0x08080808/0x808/0x8.
- **R_CCU +0x1ac:** the R_PPU gate.
- **CCU +0xb04:** resets in bits 18, 17 and 16 (AHB, AXI, core), then bus gate bit 0.
- **CCU +0xb00:** mux [26:24] = 3 (pll-peri0 480 MHz), M = 3 (120 MHz), gate bit 31.
- **PLL_PERI0** is CCU +0xa0 (0xff126310 seen).
- Every step read back as written, in the window run (log `fa93a47c…`) and the bench runs.

## Front end, reset, deadline

- **Command buffer:**
  - written at +0x654;
  - started by +0x3a4 = 0x10000 | (bytes >> 3);
  - ended with vipcore's tail: semaphore, stall, flush 0xc23, event 4, END.
- **Completion:** the event bit appears in the acknowledge register. Jobs ended 1.0–2.7 ms after the submit (polled).
- **A stream that never ends** (a WAIT loop) is reset by the deadline: 20 ms forced, 100 ms for jobs. Soft reset +0x3a8 is retried until two clean passes. The next job after `init` gives the same bytes every time (boots 2–7).
- **The hangs seen**, all recovered by the deadline reset, none needing a power cycle:
  - y stride 64 on the input;
  - tile height 2 (boot 4);
  - data type fields 1 and 7;
  - pooling field 2 (boot 7).

- **The interrupt, SPI 65** (2026-12-19, boot 17, ring `3048c6d7…`; 178-KRN-0341 part B, 205-KRN-0398): lent through the A733's wakeupgen bridge, it fires at the job's end event. Waiting on it, submit to event for the first job was least 41 µs, median 186 µs and most 2535 µs (20 jobs). Polling every 1 ms gave least 1013 µs and median 1014 µs.

## Its MMU (2026-12-30, image AC, rings `76df2e48…` and `7eead57d…`; 178-DRV-0154)

Formats from vipcore (`memory/vip_drv_mmu.c`, `vip_drv_hardware.c`, `vip_drv_debug.c` at linux-orangepi 3de7a14a, MIT), each used on the board as written here; the hwdb row has `mmu_pd_mode` 1 and 32-bit device addresses.

- **Directory:** 256 words in a 4 KiB-aligned page, one for each 16 MiB: the table's physical address, bit 0 present, bits 2–3 the page size (0: 4 KiB; vipcore also has 64 KiB, 1 MiB and 16 MiB, not tried).
- **Table:** 4096 words (16 KiB) of 4 KiB pages: the page's physical address, bits 4–11 its bits 32–39 (not tried), bit 2 writable, bit 1 a fault when refused, bit 0 present. An absent entry is 2 in both.
- **A table's place:** 4096 words, put on a multiple of 16 KiB. Whether the core adds an entry's place to the table's address or joins the bits is not known: the run of 2026-12-30 had its tables on a 4 KiB page, with entries where both give one address. vipcore aligns its tables to `vipdMEMORY_ALIGN_SIZE` only.
- **On:** +0x3b4 = (directory >> 12) << 4 | 1, then +0x388 = 0x21. Read back: 0x21. A soft reset turns it off.
- **Flush of the translations,** run once after each switch on: 0x08010061 0xffffff7f, 0x08010e02 0x30000701, 0x48000000 0x30000701, END. It raises no event; the core is idle after it.
- **All device addresses go through it:** the command stream, descriptors, coefficients, inputs and outputs. The on-chip SRAM offsets in a descriptor do not: no page was mapped for them, and the jobs that use them ran.
- **No read past what a job names was seen:** the pages before the pool and after the job's part were absent, and none of the check's jobs faulted. vipcore puts a dummy page on each side of a mapping; these jobs did not need one.
- **A refused access** raises bit 30 of the acknowledge register; +0x384 says why, four bits a unit (1 no table, 2 no page, 3 a write to a page only read; vipcore's names), +0x380 where. Seen: 2 for a read and for a write of an absent page, 3 for a write to a read-only page, each with the first address of the region the job named. Nothing was written. The soft reset takes the core out of it.
- **Cost:** about 8 µs a job (median 29–30 µs from submit to event in four runs, against 21–22 µs in four of the five runs without it and 46 µs in one).

## Layers of 64×64 (2026-12-30, image AD, rings `518ed5b9…` and `3ba93710…`; 178-DRV-0155)

Seven jobs of up to 64 channels a side and up to 75 million multiplications, uint8, planar, as Mesa's encoder lays them out (one superblock, tiles of up to 64×4), each exact at every output in four checks of five runs. The firmware's clocks, the pool uncached for the CPU, nothing else using the NPU.

| Job | Bytes in, out | Submit to event, least |
|---|---|---|
| 3×3 same, 32→64, relu | 131072, 262144 | 480 µs |
| 1×1, 64→64 | 262144, 262144 | 290 µs |
| depthwise 3×3 same, 64 | 262144, 262144 | 377 µs |
| 3×3 stride 2 as Mesa lowers it: 2×2 valid, 64→64 on 33×33 | 69696, 65536 | 145 µs |
| 5×5 same, 16→32 | 65536, 131072 | 344 µs |
| 3×3 valid, 3→64 | 12288, 246016 | 271 µs |
| depthwise 3×3 then 1×1, 64→64, one submit | 262144, 262144 and again | 647 µs |

- The most was 157 multiplications a nanosecond (the first job). The hwdb row's 8 cores of 64 MADs make 512 a clock at most; the NPU's clock was not read in this run.
- Two jobs in one submit took 20 µs less than the two alone.
- A coefficient stream of 19776 bytes was read whole.

**Asked for by another program (image AG, rings `e0169d92…` and `f3b7a64b…`; 178-DRV-0172).** `tests/npu_stub` in `nnd`'s place, through `npu.wit` 2.0, the fastest of five runs, every output exact, and the first job again after `svc restart a733_npu`:

| Job | Input, `submit` | `wait` (the core) | Output, `read` | Call to answer |
|---|---|---|---|---|
| 3×3 same, 32→64, relu | 128 KiB, 0.25 ms | 0.58 ms (0.49) | 256 KiB, 5.39 ms | 6.22 ms |
| depthwise 3×3 then 1×1, 64→64 | 256 KiB, 0.24 ms | 0.70 ms (0.65) | 256 KiB, 5.31 ms | 6.26 ms |
| four layers from 32×32×3 at stride 2 | 3 KiB, 0.23 ms | 0.17 ms (0.11) | 1568 bytes, 0.17 ms | 0.57 ms |

- `load` took 3.4 ms for 18688 bytes of weights and biases and 1.2 to 1.4 ms for 3680 and 5184: once for a job.
- Writing the pool costs next to nothing; reading it, by words of 8 bytes, is most of a run: 1.3 ms for 64 KiB, as elsewhere on this board ([a733-usb.md](a733-usb.md)).
- Read by pairs of vector registers (178-DRV-0173, image AH, ring `b6605f3f…`), the same outputs took 1.94, 1.82 and 0.15 ms, and the three calls 2.85, 2.76 and 0.56 ms.

## A trained network, and what it asked of the core (2026-12-31, images AN and AO, rings `01a02a33…`, `309cad5b…`, `c8ce40a9…`; 178-DRV-0183)

tflite-micro's person detection model (MobileNetV1 0.25, 96×96×1, int8) as **one submit of 27 layers** with 16-bit weights, through `npu.wit` 3.0 from `tests/npu_stub`. The firmware's clocks, the NPU behind its MMU, the line bound.

- **Exact:** every byte of all 27 layers for 8 drawn pictures (231552 bytes each), and the last layer's 2304 bytes for 202 photographs, equal to the CPU's integer arithmetic (one float scale a layer, halves to even).
- **Time:** 1.10 ms from submit to the core's event, 1.38 ms with the 9 KiB in and the 2 KiB out; the same arithmetic in scalar Rust on one of the board's CPUs, 111 ms. That CPU code has no vector instructions, so it says little of what the CPU could do at best. `load` of 425856 bytes of parameters: 38 to 39 ms, once.
- **Small layers cost their start, not their arithmetic:** each layer alone took 56 to 66 µs, whether it multiplies 10 or 590 thousand times, and only the last (256→256, 2 bytes a weight, 128 KiB of them) 117. The 27 in one submit took 41 µs each on average, 1.62 ms in sum one by one. What of it is the core's fetch of descriptor and weights and what its flush after each layer was not measured.

What was asked in single-layer jobs first (AN, each against the CPU, 16×16 images unless named):

| Asked | Answer |
|---|---|
| Stride 2 by the core itself (word 20, bit 30, as Mesa's merge request 47528 has it for depthwise jobs; the output sizes in word 3 doubled, strides and tiles by the real output) | Exact: depthwise from 6×6×128 to 96×96×16, valid and "same", 3×3 and 5×5, odd sides; **ordinary convolutions as well** (3→16, and 96×96×1→8 in 63 µs). No pooling, no reshuffled input |
| Images over 64 points a side | Exact to 128×128 (depthwise ×8 in 368 µs, 1×1 4→8 in 134), several tiles across |
| 256 channels a side | Exact (1×1 on 3×3, 8-bit weights: 240 µs in that run) |
| **uint8 tensors with 16-bit weights** (data types 0, kernel type 4, the 16-bit stream, the weights' zero point 0) | Exact: 1×1, 3×3, depthwise 3×3 in the channel order of the 8-bit stream, sums up to 2^31. The biases must be 48-bit: 32-bit ones gave wrong outputs in every channel. The bits only ACUITY sets change nothing |
| int16 tensors with 16-bit 3×3 and depthwise weights | Exact |
| A scale for each channel (word 18, bit 26, `per_channel_post_mul` in Mesa's descriptor) | **Hangs** until the deadline, with the scales left out and in five places: after the biases, on the next 64 bytes, before the biases, and beside each bias in either order. No public source says where they go |

- **The caches in the descriptor must not overlap.** Two probes with longer 16-bit streams moved the kernels' end (word 12) and left the image tiles' start (words 13 and 14) where it was: channels 10 to 15 were wrong from the second tile on, where the last kernels and biases had been overwritten. With both computed from the stream's length the same shape is exact (AO).
- **The core takes a layer's output over an older tensor's place:** the network ran the same with its tensors in turn at the two ends of 54 KiB as with 235 KiB for all of them.

## The NN descriptor as this core reads it (Mesa's `etna_nn_params`, 34 words)

| Field | What this core does | Evidence |
|---|---|---|
| `in_image_y_stride`, `out_image_y_stride` | The **distance between channels in bytes**, not rows per plane as Mesa writes: 32 gave planes 32 bytes apart, 64 gave 64, 1024 gave whole 32×32 planes | boots 4 and 5, logs `88558a18…`, `02a3d62c…` |
| `in_image_x_stride`, `out_image_x_stride` | The row pitch in bytes (64 gave rows 64 bytes apart) | boot 4 |
| Mesa's values (y = 32 for a 32×32 image) | Each channel starts one row after the one before. Channels overlap inside a tile with their bytes OR'd, and the next tile overwrites them | boots 2–4 |
| Rounding (word 4, bits 14–15) | 1 (Mesa's) rounds a half step **to even**: every output of nine shapes; 0 rounds away from zero (3136/3136); 2 and 3 moved about half the outputs by one step | boot 7, log `fe922672…` |
| Data types (word 1, bits 0–5; word 15, bits 19–21; 3 bits each) | Mesa writes 0 (int8) and names 2 (uint8). In = out = 1 or 7: hung. 5: ended, wrote nothing. 3: each value plus 32768 (boot 7). 4: int16 in and out, strides in bytes (an input y stride of 256 read channel 1 256 bytes in). The core subtracts 128 from each input, and each channel's bias carries the correction, moving its output by half its value at weight scale 0.5 (boot 9, log `a2afa332…`). **The bias words (corrected 2026-12-16 after boot 12, log `90b316ab…`):** channel 0's bias stays at the word where the builder's 8-bit stream puts it (+0), and channel 1's starts 6 bytes on, at byte 6, not at +4. 256 at byte 6 made channel 1 exact (256/256), and 512 there gave input + 128, as predicted. The earlier readings fit this. "+4 moved nothing" (boot 9): 256 at +4 lies in bytes 4–5, below channel 1's field. "+8 saturates even at 1" (boots 10 and 11): byte 8 is bit 16 of channel 1's field. +12 moved nothing (boot 10). Kernel type 4: with 256 in bytes 4–5, channel 0 saturated for every weight (boot 11). With 0 there and the biases at bytes 0 and 6, both channels came back exact (boot 12). Channel 1 reads the 8-bit weight as it is ((input − 128) × w / 2 without a bias, boot 11). Kernel type 4 reads each bias as 48 bits (corrected 2026-12-17): ACUITY writes six bytes from an i64 table, and boot 15's 16-bit affine needed biases past 2^31 (up to about 4.3 × 10^9) and came back exact. That type 0 reads only the low 32 is still a guess. **16-bit weights (corrected 2026-12-17, boot 15, log `459ebab5…`):** the stream's header sets `bit16` (byte 0 bit 1), and each value — the kernel count, then the weights in Mesa's order and blocks of nine — is its low byte as 8 raw bits followed by its high byte coded as Mesa's byte coder codes a byte. Use run-length size 0. The form was read from ACUITY 6.30.22's int16 compiles of MIND's own models: facts only, under the maintainer's word of 2026-12-16 and 2026-12-17. Kernel type 4 with that stream: weights 258 and −3 exact, and the int16 affine exact against its simulation, 0.00010 from float64. Boots 13–14 hung on every other form tried: two bytes a weight in three orders, one value a weight, and the flag over the 8-bit stream. | boots 7–15, logs `fe922672…`, `2cd7538f…`, `a2afa332…`, `56626dff…`, `464e9960…`, `90b316ab…`, `695d9c2b…`, `409d530c…`, `459ebab5…` |
| Pooling (word 0, bits 27–28) and size bit 29 | Field 1 wrote 98–442 bytes matching neither 2×2 maximum nor average, with the output sizes before or after pooling. Field 2 hung. Mesa's first pixel (3) with this job hung as well. Not settled, and not needed: the core's own stride of 2 is bit 30 of word 20 (above) | boots 7 and 8 |
| Depthwise bit (word 22 bit 17), relu (word 2 bit 24), "same" offsets | As Mesa encodes them: exact outputs (3×3 depthwise, relu, 3×3 same) | boots 6 and 7 |

- **No TP unit:** the hwdb row has `tp_core_count` 0. Mesa's stride-2 lowering would need its input reshuffled by the CPU; since 2026-12-31 the builder uses the core's own stride instead.
- **The core rounds to even, so the job builder keeps Mesa's field 1** and the CPU's simulation rounds to even.

## What ACUITY's int16 descriptor and stream showed (2026-12-17, facts only)

Read from ACUITY 6.30.22's compiles of MIND's own models for VIP9000NANODI_PID0X1000003B, under the maintainer's word of 2026-12-16 (facts) and 2026-12-17 (a new int16 compile). Nothing of ACUITY is in the repository.

- **int16 against uint8, the same model:**
  - data types 4 (uint8: 0, with zero points);
  - strides doubled, in bytes (y is the plane's bytes);
  - zero points and the border 0;
  - the scale a power of two;
  - tile width 80 (32);
  - word 28 is 0 (0x80000000).
- **Set in both, never by the builder** (its jobs work without them): word 0 bit 30, word 18 bit 28, word 19 0x0fffffff, word 27 0x15000.
- **Biases:** six bytes each, round(b × 2^(fl_in + fl_w)) + 128 × Σw.
- **Streams:** run-length size 0 gives the form above; ACUITY mostly writes size 4 (zero-run coding), which MIND does not use.

## The hwdb row (Mesa's `gc_feature_database.h`, VeriSilicon's hwdb, MIT; customer 0x1000003b)

| Field | Value |
|---|---|
| NN cores | 8 |
| MADs per core | 64 |
| Input buffer depth | 9 |
| Accumulator buffer depth | 32 |
| On-chip SRAM | 0x80000 |
| ZRL bits | 8 |
| TP cores | 0 |
| `NNCoreCount_INT8` | 8 |
| `NNCoreCount_INT16` | 8 |
| `NNCoreCount_FLOAT16` | 0 |
| `NNCoreCount_BFLOAT` | 0 |
| `NN_INT16_ALU` | 1 |
| `NN_FP16_ALU` | 1 |
| `NNFP16_XYDP_X/Y`, `NNFP16_ZDP` | 1 |
| `NN_FLOAT_POST_MULT` | yes |

- Compared with the T527's row, the A733 adds `NN_CMD_SUPPORT_SLICE`, `NN_TRANSPOSE_PHASE2`, `NN_SUPPORT_CONV1x1_AND_NATIVE_CONV_STRIDE2`, `IMGRD_ROW_NUMBER_FIX`, `NN_2ND_IMAGE_DATA_TYPE` and `MMU_PAGE_DESCRIPTOR`.
- Reading, not a test: 16-bit integer convolutions are in the NN cores, half-float convolutions are not.

## What has run byte-exact on this board (all under rounding to even)

- **Affine job:** the 3×3 affine on 1024 points (1×1, 3→3), against the integer simulation, and within 0.01601 of float64. 1.0–1.15 ms from submit to event (boots 5–7).
- **3×3 shapes:**
  - valid 3→16;
  - same 16→16, with and without relu;
  - stride 2 same 3→16 (lowered to 2×2 on 12 channels; since 2026-12-31 by the core's own stride);
  - depthwise 3×3 same (16 channels) and valid (12 channels).
- **1×1 shapes:** 3→16 and 16→16.
- **16-bit weights over uint8 tensors** (AO): 3×3 same 3→16, depthwise 3×3 same 16, 5×5 stride 2 same 3→12 with relu (an odd count of values in a stream), 96×96 3×3 stride 2 1→8, 96×96 depthwise stride 2 16, 12×12 1×1 128→128; and the network above.
- **Per-channel** 3×3 same 3→8, requantized as Mesa does.
- **Two layers in one submit:** 8192/8192 (boot 8).
- **Element-wise addition** (Mesa's plain form, 16×16×4 + 16×16×4): 1024/1024 against its simulation, and within one step of a + b requantized (boot 8, log `2cd7538f…`; again in boot 9).
- **Fully connected,** 256 → 16 (Mesa's view: 8 × 8 × 4): 16/16 (boot 9, log `a2afa332…`).
- **int16 activations with 8-bit weights** (data types 4, kernel type 0, six-byte biases): 178-MOB-0024's affine on its 1024 points as four 16×16 jobs, int16 symmetric over the 12-10 ranges. 3072/3072 against the integer simulation, and within **0.00250 of float64** (bound 0.01). About 1.0 ms a job (boot 13, log `695d9c2b…`; again in boot 14).
- **int16 activations with 16-bit weights** (data types 4, kernel type 4, the 16-bit stream, 48-bit biases): the same affine in the same four jobs, symmetric int16 weights. 3072/3072 against the integer simulation, and within **0.00010 of float64** (bound 0.01). 1.0–1.5 ms a job (boot 15, log `459ebab5…`).
- **Tiling in bands:** a 3×3 "same" 16→16 convolution of a 48×48 image, past the pool's regions, as six jobs of 8 rows over CPU-padded input with a one-row halo: 36864/36864 (boot 9).
