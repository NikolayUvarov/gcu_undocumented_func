# Building jobs for Vivante NN cores from Mesa's etnaviv encoder (the A733's VIP9000NANODI)

How MIND builds NN jobs for the A733's NPU without the vendor's driver or compiler, how the result is tested, where each fact came from, and what failed on the way. The hardware facts themselves are in [`hwdocs/vip9000nanodi.md`](../hwdocs/vip9000nanodi.md).

**Records:** 178-MOB-0024, 178-DRV-0154, 178-DRV-0155, 178-DRV-0183, 178-KRN-0341.
**Revision:** 2026-12-31.

## The method

- **The builder is a port of Mesa's etnaviv ML code (MIT, commit 5ebfd870):**
  - `etnaviv_ml_nn_v8.c`: tiling, the Huffman coefficient stream, depthwise order;
  - `etnaviv_ml_nn.c`: `create_nn_config`, transposes, per-channel requantisation, `etna_ml_lower_add_v8`;
  - the stride of 2 from Mesa's merge request 47528 (MIT, open on 2026-12-31, commit `69aed597`): `NN_NATIVE_STRIDE_TWO` cores step by 2 themselves. Mesa uses it for depthwise jobs, MIND for all; the lowering (`strided_to_normal`) it replaced here is gone;
  - `etnaviv_ml.c`: init states, one `PS_NN_INST_ADDR` per job, the batch's flushes.
  
  The front end's tail (semaphore, stall, flush, event, END) and the reset sequence come from vipcore 2.0 (MIT). See `a733_npu/src/job.rs` and `fe.rs`, and `THIRD_PARTY.md`.
- **Golden bytes, not reimplementation by reading.**
  - `tools/npu_mesa_golden/golden.sh` fetches the Mesa files at the pinned commits and checks their SHA-256.
  - It compiles their encoder with a small stub of Mesa's types and prints Mesa's own bytes for chosen shapes: weights as ordered, tiling, coefficient stream, descriptor, requantised scales and biases.
  - `tests/a733_npu_job_host.rs` compares the port with them byte for byte. Nine shapes and one addition were covered by 2026-12-16.
  - Nothing of Mesa is kept in the repository beyond the port and its licence.
  - Fully connected and addition are covered too.
  - The stub compiles on x86: Mesa's conversions of a negative double to `uint8_t` are undefined in C. The port follows the intended value for weights (wrap), and aarch64's saturation where the golden shows it (the addition's zero point).
- **A model core for the service's logic.** The host tests run the board check and the service against a model that executes the descriptor it finds (`tests/a733_npu_model.rs`). Since 2026-12-31 it decodes the weights and biases from the coefficient stream itself, which found a fault the golden bytes could not: Mesa has no 16-bit weights, and a 16-bit stream with an odd count of values was filled with a byte's code, without its 8 raw bits, so a reader of pairs ran past the stream. It is filled with a whole value now; the board reads it right. The model is told this core's readings (below), so it stays a model, not evidence.
- **On the board, one field per job.**
  - Unknown fields were found by changing one descriptor field per job and logging each result against its predictions.
  - The safety net was a 64 KiB pool filled with a sentinel before each job and checked afterwards, and the deadline reset.
  - Identity jobs (weight 2 at scale 0.5, zero points 0) whose input bytes name their 32-byte granule showed where each row was read from and written to.

## What differs on this core from Mesa's model (boots 4–7, Orange Pi 4 Pro, 2026-12-16)

- **The y strides.** The descriptor's y strides are the byte distance between channels, not rows per plane. The builder writes whole planes (`Core::y_strides_in_bytes`). With Mesa's values every channel lands one row after the one before.
- **Rounding.** A half step rounds to even with Mesa's rounding field. The CPU simulation must round the same way to be byte-exact.
- **No TP unit,** so Mesa's lowering of a stride of 2 would need its input reshuffled on the CPU. The core's own stride needs none.
- **int16:** data type value 4 behaves as int16 in and out, with strides in bytes. The core subtracts 128 from each input, and each channel's bias carries the correction. Channel 1's bias starts six bytes after channel 0's: biases are 48 bits with kernel type 4 (boots 12 and 15). **16-bit weights work** (corrected 2026-12-17, boot 15): the header's `bit16` flag, and each value as its low byte in 8 raw bits followed by its high byte coded as Mesa's byte coder codes a byte (`job::coefficients16`, the form read from ACUITY's int16 compile). The int16 affine came back exact against its simulation: 0.00010 from float64 with 16-bit weights, 0.00250 with 8-bit ones (bound 0.01). Half-float convolutions are not in the NN cores per the hwdb.

## A TFLite network with a weight scale for each channel (178-DRV-0183, 2026-12-31)

The core has one scale a layer: the bit for a scale a channel hangs it in every layout tried ([hwdocs](../hwdocs/vip9000nanodi.md)). TFLite's int8 networks have one for each output channel, apart by a factor of 2 to 14 within most layers of the person detection model and of 34 and 121 in its first two. Ways to one scale, measured against TFLite's reference kernels (LiteRT 2.5.1) on the last layer's two outputs, where 127 steps are 1.59:

| Way | Same class | Mean difference, steps | Most |
|---|---|---|---|
| Mesa's: 8-bit weights written anew at one scale (302 images) | 234 of 302 | 36.5 | 175 |
| each depthwise layer as two jobs or more, by the size of their scales, with each bias corrected by its channel's mean error (202 images) | 196 to 198 of 202 | 3.0 to 4.1 | |
| **16-bit weights at one scale, one job a layer** (202 images) | **200 of 202** | **1.4** | **7** |
| the file's own weights and scales with the core's rounding, which no job can have (302 images) | 301 of 302 | 1.3 | 7 |

- **So 16-bit weights over uint8 tensors:** the layer's largest weight becomes 32767. They cost twice the memory (426 KB here) and no time that was seen. What is left of the difference is the rounding: TFLite's kernels round differently from the core's float and half to even.
- **The converter** is `tests/npu_stub/src/{tflite,net}.rs`: a reader of the file with every offset checked, the layers, their tensors' places in the arena, the same arithmetic on the CPU. A chain of layers needs only the largest two tensors that follow one another: they lie in turn at the arena's two ends.
- **ReLU6** is no operation of the core. TFLite's converter gives such an output the scale 6/255, so the clamp at 255 is the limit; another scale is refused.
- **A file that LiteRT refuses:** the model as published names quantized dimension 3 for its biases, which have one dimension. The reference ran a copy naming dimension 0 (`tests/data/person_detect/logits.py`).

## Provenance: where the layout facts came from

1. **Fully open sources first:** Mesa up to main, the etnaviv kernel driver, the hwdb row, the i.MX 8M Plus and Amlogic paths. None names the stride semantics.
2. **ACUITY's graph for our own model, facts only,** under the maintainer's word of 2026-12-16 («это не совсем обратная разработка… Но сначала посмотри в совсем открытых источниках»).
   - The 1024-point graph (ACUITY 6.30.22, `--dtype float`) writes `CL_KICKER` (0x00920) twice, `PS_INST_ADDR` and shader uniforms (0x36000 on). It writes no `PS_NN_INST_ADDR` or `PS_TP_INST_ADDR`.
   - So ACUITY ran our FP16 graph on the shader cores. It holds no NN descriptor and settled nothing.
   - Nothing from ACUITY is in the repository.
3. **ACUITY's int16 compile of our own models, facts only,** under the maintainer's word of 2026-12-17 («Да») for a new compile.
   - Settings: `dynamic_fixed_point` int16 for VIP9000NANODI_PID0X1000003B; the SDK image unpacked and run in a user namespace without real root.
   - This time the graph ran on the NN cores. It gave the descriptor's int16 fields, the six-byte biases and the stream's form.
   - The method: one-channel 1×1 probes with chosen int16 weights. Their raw low bytes showed up in the streams, and a small model of the coding was fitted until it reproduced a stream bit for bit.
   - The binaries' format is 0x00020000, newer than TIM-VX's MIT parser; that parser's declarations still located the parts.
   - Its streams mostly use zero-run coding (run-length size 4). MIND writes the plain form (size 0), which ACUITY also emits and the board ran exact.
4. **The board experiments** settled the strides and the rounding.

## Negative results, so nobody repeats them

- **logd's rate limit looked like a crash.** logd keeps at most 64 records a second from one sender, and reports how many it refused only in front of that sender's next record. The third boot's service logged 64 records, then went quiet; it had not died. Pace the logging (25 ms a record) and keep each line under 200 bytes.
- **Mesa's y strides.** Boots 2–4 failed the 8-bit bounds by up to 255 steps: the planes overlapped one row apart, with bytes OR'd within a tile.
- **Fields that hang the core** until the deadline resets it:
  - an input y stride of 64;
  - tile height 2;
  - data types 1 and 7;
  - pooling field 2.
- **Pooling field 1** wrote bytes matching neither 2×2 maximum nor average. Still open.
- **A client's first call to the service failed** the moment the service began to serve.
  - Boot 7: an error, unnamed.
  - Boot 8: the error `Peer`.
  - Boot 9: the service received and decoded the call (badge, call, capability) and logged no failed reply, yet the caller's call ended with `Peer`.
  - Boot 10 (corrected 2026-12-16): no request was logged after its reply, so the service stops while decoding or answering its first request. From the kernel's code, `Peer` follows for a caller blocked on a task that ended. A stack overflow is the guess, not yet tested: the request, its copy and the service's state hold over 40 KiB of a 64 KiB stack.
  - Boot 11 (corrected 2026-12-16): **the cause was the stack.**
    - `-zstack-size` gives a program no PT_GNU_STACK; the linker script's `.stack` section does (262-KRN-0164).
    - With 256 KiB the service answered every call, and the client's affine job came back exact through `mind:npu 1.0`.
- **A silent cable is not a stuck board** (2026-12-16, the twelfth boot's first attempt).
  - The effector485 cable on COM17 received nothing. The Ubuntu agent's last state was `shutting_down`. The board answered ping, but every TCP port was refused.
  - That read as a hung Ubuntu shutdown. In fact MIND had booted, and its own network answered; its Effector agent was online for the whole hour.
  - A power cycle then lost that boot's ring.
  - Ask the MIND agent first (`collect_logs ring`), and look at the cable daemon's received-byte count.
- **16-bit weights as two bytes each through the 8-bit coder** (boot 13, 2026-12-17). With the header's `bit16` flag set, every byte order hung the core until the deadline, with kernel type 4 or 0. Clearing the flag gave 8-bit readings of the same bytes. Do not repeat the three orders. Boot 14: one value a weight (lengths up to 15, the kernel count as one value or two bytes) hung as well, and so did the flag over the plain 8-bit stream. Corrected 2026-12-17: the format came from ACUITY's int16 compile instead (a raw low byte and a coded high byte, run-length size 0). Read the format; don't guess the coding.
- **Mesa's own pooling value (first pixel, 3) hung** with a 1×1 job on this core (boot 8). Mesa's merge request 47528 reports the same hang on the T527's core and gives the way out: the native stride.
- **A scale for each channel** (`per_channel_post_mul`): six layouts of one 1×1 job, six hangs until the deadline (image AN, 2026-12-31). Do not guess further; a compile of a small per-channel model by the vendor's compiler, read for facts, would tell, and needs the maintainer's word.
- **A probe that patches one field of a cache's place** must patch its neighbour's: longer kernels ran over the image tiles and spoiled the last channels only (image AN).
