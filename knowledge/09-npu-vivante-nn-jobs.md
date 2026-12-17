# Building jobs for Vivante NN cores from Mesa's etnaviv encoder (the A733's VIP9000NANODI)

How MIND builds NN jobs for the A733's NPU without the vendor's driver or compiler, how the result is tested, where each fact came from, and what failed on the way. The hardware facts themselves are in [`hwdocs/vip9000nanodi.md`](../hwdocs/vip9000nanodi.md), on the NPU service's branch until it lands.

**Records:** 178-MOB-0024, 178-DRV-0154, 178-DRV-0155, 178-KRN-0341.
**Revision:** 2026-12-16.

## The method

- **The builder is a port of Mesa's etnaviv ML code (MIT, commit 5ebfd870):**
  - `etnaviv_ml_nn_v8.c`: tiling, the Huffman coefficient stream, depthwise order;
  - `etnaviv_ml_nn.c`: `create_nn_config`, transposes, stride-2 lowering (`strided_to_normal`), per-channel requantisation, `etna_ml_lower_add_v8`;
  - `etnaviv_ml.c`: init states, one `PS_NN_INST_ADDR` per job, the batch's flushes.
  
  The front end's tail (semaphore, stall, flush, event, END) and the reset sequence come from vipcore 2.0 (MIT). See `a733_npu/src/job.rs` and `fe.rs`, and `THIRD_PARTY.md`.
- **Golden bytes, not reimplementation by reading.**
  - `tools/npu_mesa_golden/golden.sh` fetches the three Mesa files at the pinned commit and checks their SHA-256.
  - It compiles their encoder with a small stub of Mesa's types and prints Mesa's own bytes for chosen shapes: weights as ordered, tiling, coefficient stream, descriptor, requantised scales and biases.
  - `tests/a733_npu_job_host.rs` compares the port with them byte for byte. Nine shapes and one addition were covered by 2026-12-16.
  - Nothing of Mesa is kept in the repository beyond the port and its licence.
  - Fully connected and addition are covered too.
  - The stub compiles on x86: Mesa's conversions of a negative double to `uint8_t` are undefined in C. The port follows the intended value for weights (wrap), and aarch64's saturation where the golden shows it (the addition's zero point).
- **A model core for the service's logic.** The host tests run the board check and the service against a model that executes the descriptor it finds (`tests/a733_npu_model.rs`). The model is told this core's readings (below), so it stays a model, not evidence.
- **On the board, one field per job.**
  - Unknown fields were found by changing one descriptor field per job and logging each result against its predictions.
  - The safety net was a 64 KiB pool filled with a sentinel before each job and checked afterwards, and the deadline reset.
  - Identity jobs (weight 2 at scale 0.5, zero points 0) whose input bytes name their 32-byte granule showed where each row was read from and written to.

## What differs on this core from Mesa's model (boots 4–7, Orange Pi 4 Pro, 2026-12-16)

- **The y strides.** The descriptor's y strides are the byte distance between channels, not rows per plane. The builder writes whole planes (`Core::y_strides_in_bytes`). With Mesa's values every channel lands one row after the one before.
- **Rounding.** A half step rounds to even with Mesa's rounding field. The CPU simulation must round the same way to be byte-exact.
- **No TP unit,** so stride 2 needs its input reshuffled on the CPU.
- **int16:** data type value 4 behaves as int16 in and out, with strides in bytes. The core subtracts 128 from each input, and each channel's bias carries the correction at half its value (boot 9). Corrected 2026-12-16 after boot 12: **channel 1's bias starts at byte 6**, six bytes after channel 0's, not at +4 or +8. 256 there made channel 1 exact, and 512 gave input + 128. The earlier readings were the edges of that field: 256 at +4 sat below it, and 1 at +8 was its bit 16, which saturated it. With kernel type 4 and both biases placed, both channels came back exact. That bytes 4–5 are the upper bits of a 48-bit bias for type 4 is a guess. How the coefficient stream encodes 16-bit weight values is still open. Boot 13 (2026-12-17): with the header's `bit16` flag set, every job hung, with the weights' two bytes low first, high first or as planes. So the flag changes the stream's format beyond the byte order. Boot 14: the flag over the unchanged 8-bit stream hung too, and so did streams of one byte-coder value a weight; the flag's format is unknown, and no open source we read gives it. **int16 activations with 8-bit weights work:** the affine came back exact against its simulation and 0.00250 from float64 (bound 0.01). Half-float convolutions are not in the NN cores per the hwdb.

## Provenance: where the layout facts came from

1. **Fully open sources first:** Mesa up to main, the etnaviv kernel driver, the hwdb row, the i.MX 8M Plus and Amlogic paths. None names the stride semantics.
2. **ACUITY's graph for our own model, facts only,** under the maintainer's word of 2026-12-16 («это не совсем обратная разработка… Но сначала посмотри в совсем открытых источниках»).
   - The 1024-point graph (ACUITY 6.30.22, `--dtype float`) writes `CL_KICKER` (0x00920) twice, `PS_INST_ADDR` and shader uniforms (0x36000 on). It writes no `PS_NN_INST_ADDR` or `PS_TP_INST_ADDR`.
   - So ACUITY ran our FP16 graph on the shader cores. It holds no NN descriptor and settled nothing.
   - Nothing from ACUITY is in the repository.
3. **The board experiments** settled the strides and the rounding.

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
- **16-bit weights as two bytes each through the 8-bit coder** (boot 13, 2026-12-17). With the header's `bit16` flag set, every byte order hung the core until the deadline, with kernel type 4 or 0. Clearing the flag gave 8-bit readings of the same bytes. Do not repeat the three orders. Boot 14: one value a weight (lengths up to 15, the kernel count as one value or two bytes) hung as well, and so did the flag over the plain 8-bit stream. The next step needs the format, not another guess at the coding.
- **Mesa's own pooling value (first pixel, 3) hung** with a 1×1 job on this core (boot 8).
