# 178-DRV-0154 — the A733's NPU service: front end, page-descriptor MMU, one job, timeout and reset

**Type:** driver (a new ring-3 service) · **Owner:** `DRV` (the A733's Claude session) · **Priority:** P1 · **Status:** in progress (2026-12-30: every criterion met on the branch, the NPU behind its own page tables shown on the board; the whole aarch64 build and the suites are left) · **Blocked by:** — · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-1.5, MC-5.1, MC-6.1, MC-12.1, MC-12.3

## Problem

[178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md)'s boundary needs a device service for the A733's VIP9000NANODI: model 0x9000, revision 0x9202, customer 0x1000003b, at 0x03600000 on SPI 65. No open driver has run this core. [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md#path-decision-2026-12-16) chose VeriSilicon's vipcore v2 kernel sources as the reference, under their MIT licence. That is linux-orangepi `3de7a14a`, `bsp/drivers/npu/aw_nna_vip/vip2`, where 65 of 67 files are dual MIT/GPL.

## Plan

1. **Port what one job needs, cited file by file.** Each part is named in THIRD_PARTY.md with its MIT notice:
   - the initial hardware states (`vip_drv_hardware.c`);
   - the page-descriptor MMU (`memory/vip_drv_mmu.c`, `mmu_pd_mode=1` for this core);
   - the front end's WAIT/LINK/END ring and its interrupt acknowledge;
   - job cancellation and reset (`job_cancel=1`).

   The Allwinner platform files are GPL-2.0: their register facts only.
2. **One job at a time.** A second submission is refused as busy. Each job has a monotonic deadline and a generation. On a timeout or fault the service stops admission, resets the core and waits a second deadline for idle. A completion of an older generation is discarded. If DMA cannot be shown stopped, the pool is quarantined and the device reported unavailable.
3. **Memory.** Everything the device reads or writes is in the pool init grants: the ring, the MMU tables, descriptors, coefficients and tensors. Every range is checked to be representable, including its end above 4 GiB. Caches are cleaned before submission and invalidated after completion on cached mappings.
4. **A register model first.** In `tests/`: the ring, the MMU tables for a mapped range, a completion, a timeout followed by a reset, a late completion ignored, and a stuck reset quarantining the pool.
5. **Then the board.** After 178-KRN-0341's grants: the idle and identity checks, an empty job (the ring's END), then 178-DRV-0155's first job.

## Acceptance criteria

- [ ] The model tests above pass (2026-12-30: all of plan item 4's, the MMU tables among them). The aarch64 build passes (`a733_npu` and `init` so far).
- [x] On the board (MC-12.1): a job completes by interrupt, a forced timeout resets the core, and the next job completes. No late result is accepted (the board's runs of 2026-12-30, below; a late event is refused in the model test, and none came on the board).
- [ ] Nothing is claimed for another board or configuration.

## Related

[178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md), [178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md), [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md).

## Progress, 2026-12-16: the front end on a register model

`a733_npu/src/fe.rs` holds what vipcore v2 does for one job, used under its MIT licence:

- the commands (WAIT, LINK, EVENT, END);
- the start: command address +0x654, control +0x3a4 with the prefetch in 8-byte units;
- completion by event 4 at the acknowledge register +0x10, which a read clears;
- the fault bits (AXI, MMU, cancel, error);
- the soft reset: clock control and isolation at +0x000, +0x3a8 pulsed, two clean passes within ten tries, then idle 0x7fffffff.

Around them it keeps one job at a time with a generation and a deadline. A fault, a missed deadline or a cancel resets the core. An event after a reset is reported stale. A reset that does not complete quarantines the core.

`tests/a733_npu_fe_host.rs` covers this with 8 tests on a model core. Plan item 4's ring, timeout, reset, late completion and stuck-reset cases are covered. The MMU tables and the pool are not yet. No crate, binary, grant or board run yet.

## Progress, 2026-12-16: the service and its board check, on a model

The crate `a733_npu` builds for aarch64 and x86-64. It is not yet a boot image: adding one changes the handoff, which is KRN's.

**Grants it expects:**

- `SLOT_DEV0`: the NPU's page;
- `SLOT_IRQ`: SPI 65, bound to its endpoint and acknowledged after the acknowledge register is read; polled if absent;
- `SLOT_MEM`: the pool. Init has already powered, reset and clocked the NPU.

**What `test` runs** (`a733_npu/src/first.rs`):

1. Reads the identity.
2. Checks the start state seen on the board on 2026-12-16: clock 0x00070100 and idle 0x7fffffff.
3. Applies vipcore's reset and its init without the MMU (`fe::init`), and requires idle 0x7fffffff afterwards.
4. Builds the first job (178-DRV-0155) into the pool and times the CPU's float64 transform of the same quantized input.
5. Submits the job, waits for event 4, and compares the outputs with the integer simulation and with float64 against the predeclared bounds.
6. Runs a WAIT/LINK stream that never ends, so the 20 ms deadline must reset the core.
7. Re-initializes and runs the job again; its outputs must equal the first run's.

On a failure it logs the front end's debug words (+0x660, +0x664, +0x668, +0x66c).

**Host tests:**

- `tests/a733_npu_first_host.rs` (5) runs the whole check on a model core. The model reads the commands from the pool and computes the job the descriptor names, with the arithmetic Mesa's encoding implies. It covers a pass, another NPU, a job that never ends, wrong outputs and a reset that never completes.
- `tests/a733_npu_fe_host.rs` (10) now also covers vipcore's init and the hang stream.

Neither the encoding nor the arithmetic has been shown on the hardware yet.

## Bench image for the first board run, 2026-12-16 (built, not run)

- **Branch:** `claude/205-MOB-0023-a733-npu-bench-1216` (de68d0af5). It is the shared window branch, plus this branch, plus init's part for KRN's review (image `a733_npu`, handoff 53 on the bench only).
- **Build:** `scripts/build_aarch64.sh` passed.
- **Package:** the window's configuration with `npu-job` and no `--trial`. ISO SHA-256 `b58d859027cfd8e7ad1df2fdcf9287b2be6c1b039e16f2a69d00bfc0a5611d68`.
- **Not run:** no QEMU and no board run yet. The recipe and the run's needs are with the bench files on LEG9 (`~/.local/share/mind-bench/a733-npu-bench/`).

## On the board, 2026-12-16: the first job ran natively; its outputs fail the 8-bit bounds

This run was made under the maintainer's word to MOB of 2026-12-16.

**Configuration:**

- MIND on the Orange Pi 4 Pro (A733), after a warm reboot from Ubuntu (SPI → NVMe, one-shot through UOVNEXT.BIN), with the firmware's clocks;
- a Live image from `claude/205-MOB-0023-a733-npu-bench-1216`, slot A, not a trial;
- logs taken over the effector485 cable.

Two boots, under the board lock from 11:20 to 11:43 UTC:

1. **Boot 1, 11:25 UTC.** Image de68d0af5, seeded ISO SHA-256 `74576d93…`, cable log `ec76963e…`.
   - Init powered, reset and clocked the NPU, and every readback matched.
   - Then the service was refused with `NO DEVICE`. This kernel lends node lines SPI 0..15 only (`MSI_FIRST` 16, `platform::node_line`), and the NPU is SPI 65.
   - The failed path left the NPU powered.
   - The evidence called for one change (823e40e05): the line is optional and the service polls, and a failed grant stops the NPU.
2. **Boot 2, 11:41 UTC.** Image 823e40e05, packaged ISO `d1afe9dd…`, seeded `cee5cf18…`, manifest `3683a8ac642dda27`, cable log SHA-256 `a1a8851817db210fb7fb8be780ecba7560740f39259ef6d7a1ec89ebf5290d95`.

```
5.385 init: [INIT] a733_npu: SPI 65 NOT LENT (NotFound): THE KERNEL LENDS NODE LINES SPI 0..15 ONLY; THE SERVICE POLLS
5.404 a733_npu: [A733_NPU] vip9000nanodi pid=0x1000003b test PAGE 0x1000 BYTES, POOL 0xf13c0000 (20480 BYTES), POLLED: NO LINE
5.412 a733_npu: [A733_NPU] IDENTITY MODEL 0x9000 REVISION 0x9202 CUSTOMER 0x1000003b
5.419 a733_npu: [A733_NPU] AT START: CLOCK 0x00070100, IDLE 0x7fffffff
5.423 a733_npu: [A733_NPU] RESET AND INIT (MMU OFF): IDLE 0x7fffffff
5.459 a733_npu: [A733_NPU] JOB AT 0xf13c0000: 112 COMMAND BYTES, DESCRIPTOR 0xf13c1000, COEFFICIENTS 0xf13c2000, INPUT 0xf13c3000, OUTPUT 0xf13c4000; SCALE 1.4823183e-3 (DESCRIPTOR 1.482318271882832e-3)
5.481 a733_npu: [A733_NPU] FIRST JOB: DONE IN 2409 US (SUBMIT TO EVENT); CPU FLOAT64 1931 US (CHECKSUM 4727.779); MAX |NPU-SIMULATION| 5.99317, MAX |NPU-FLOAT64| 5.99981: FAIL (BOUNDS 0.0235, 0.039)
5.482 a733_npu: [A733_NPU] FIRST OUTPUTS [15, 36, 44, 5, 42, 24, 30, 6]
5.503 a733_npu: [A733_NPU] FORCED TIMEOUT: Reset { generation: 3, faults: 0 } AFTER 21097 US
5.509 a733_npu: [A733_NPU] AFTER THE RESET (INIT IDLE 0x7fffffff): Done(5) IN 3933 US, OUTPUTS IDENTICAL
5.509 a733_npu: [A733_NPU] TEST INCOMPLETE: FIRST JOB FAIL, TIMEOUT RESET true, AFTER THE RESET true
```

**What this shows, on this board and build only (MC-12.1):**

- **The job ran.** MIND's own commands, descriptor and coefficients ran on the NPU with its MMU off and physical addresses below 4 GiB. The job reached its event.
- **Timing.** The event came 2.4 ms after the submit, 3.9 ms on the second run. Both are polled in 1 ms sleeps, so they are upper bounds. The CPU's soft-float float64 transform of the same input took 1.9 ms.
- **Recovery.** A command stream that never ends was reset by the 20 ms deadline, with no fault bits. After init, the job ran again with identical outputs.
- **The outputs are wrong.**
  - Channel 0's first eight bytes are 15, 36, 44, 5, 42, 24, 30, 6. The integer simulation expects 11, 26, 45, 3, 39, 26, 26, 3.
  - The largest error, 5.99317, is exactly 255 output steps: an output at the opposite end of the 8-bit range. Channel 2 (expected near 222–251) is the likely place.
- **Not explained.** None of the offline hypotheses reproduces the eight bytes:
  - permuted input planes, int8 input, a transposed weight matrix, a spatial transpose, a missing zero-point correction.
  - A least-squares fit on them gives weights near (0.766, 0.155, −0.011) against the true (0.746, −0.076, 0.170), with residuals up to 2.7 steps.
- **The cause is open.** It may be this core's NN decoding (no TP engine, newer features) or the large bias of channel 2. The next step is a diagnostic run that dumps all three channels and adds two probe jobs (bias only; one weight per channel). That needs its own agreed boot.

**After the boots.** The original MIND image (d2d58401… plus its tail 30e14955…) was restored and verified, together with the GPT, the EFI files, UOVNEXT.BIN (512 zero bytes) and the demo services. The lock was released at 11:43:31 UTC.

The 8-bit test fails. The FP16 target (≤ 0.01) stays open.

## Third boot, 2026-12-16 12:11 UTC: the probes, and the layout this core uses

**Under:** the maintainer's word to MOB of 2026-12-16, with the coordinator's agreement to this one boot.

**Configuration:** the same as before (warm reboot, the firmware's clocks, not a trial), plus:

- bench 6c9382209, which adds 73d8f266a's per-channel dumps, the bias and one-weight probes, and the four-channel candidate;
- seeded ISO `42e2b541…`, manifest `b52bff49b91d8513`;
- cable logs `b3529748…` and `9203635c…`.

**Lock and restore:** lock from 12:04 to 12:14 UTC. The original image was restored and verified afterwards.

**What ran:**

- Identity, the start state, the reset and init were as in boot 2.
- The first job ended in at most 2.7 ms, the same bytes as boot 2.
- The bias probe ended in at most 1.3 ms, the one-weight probe in at most 1.0 ms.
- The service then stopped logging after the one-weight probe's channel 0. It reported no fault and no exit, so the four-channel job, the forced timeout and the rerun have no record in this boot.
- logd keeps 200-byte records, so each dump line kept about 85 of its 128 bytes.
- I returned the board over the cable rather than wait, as the outputs lay outside the planes the descriptor names.

**What the numbers show, for this board and build only:**

- **The outputs are not planar.**
  - Every written byte lies in the first 1088 bytes of the output page, in 128-byte rows.
  - Each row holds channel 0 in bytes 0–31 and channel 1 in bytes 32–63; channel 2 starts at byte 64.
  - Nothing was written past 0x440 of the 3072 bytes the planar layout expects.
- **Saturation is correct, with no wrap.** The bias probe (−25000, 20000, 160000) gave 0, 59 and 255, as the simulation does.
- **The inputs are read in the same 128-byte rows.**
  - Channel 0 of the first job (256 of 256 outputs) and channel 2 (168 of 168) are reproduced exactly by one reading of the input: input channel 0 at 128·y + x, and input channels 1 and 2 both at 128·y + 128 + x.
  - No other plane offsets tried fit.
  - Channel 1 (17 of 256) is not explained by any input offset, bias word or kernel swap tried.
  - The one-weight probe's channel 0 matched the simulation for its first 8 outputs (x alone).
- **Conclusion.** Mesa's v8 descriptor, as ported, does not describe this core's tensor layout: its row and channel strides differ from the planar NCHW that Mesa uses on the T527 and i.MX 8M Plus. Which descriptor fields set them on this core is not known.

**Next.** A fourth boot needs the coordinator's agreement. It would be worth it only with:

- dump lines short enough for logd, paced so the service is not held up by the console;
- outputs decoded in the observed 128-byte rows;
- descriptor experiments that change one stride field at a time.

The 8-bit test fails, and FP16 stays open.

## Before the fourth boot, 2026-12-16: the silence explained, the sources read, the experiments built

**Why the third boot's service went silent: logd's rate limit, not a fault.**

- logd keeps at most 64 records a second from one sender (`RATE` in `logd/src/ring.rs`). It says how many it refused only in front of that sender's next record.
- The third boot's log holds exactly 64 records from `a733_npu`. The service wrote the rest within the same second and then went quiet. So the refused count never appeared, and the service had not stopped.
- The service now waits 25 ms after each record. Each line now fits a 200-byte record with its prefix, which the host test checks. Dumps are 64 bytes a line.

**The third boot's rows, read again offline (this board, this build only):**

- The 128-byte "rows" are four 32-byte image rows.
  - Output channel c's row y lies at 32·(y + c), so the output planes are one row apart.
  - The 1088 written bytes are 34 such rows.
- Channel 1's group is the bitwise OR of channel 0's row 4b+1 and channel 1's row 4b: 256 of 256 outputs.
- The 64 bytes past row 31 (0x400–0x43f) are still not explained.

**Which source settled the layout fields: none so far.** The two steps were taken in this order.

1. **Fully open sources.** None of these names a layout field other than those of the ported v8 descriptor:
   - Mesa main after 5ebfd870 (the etnaviv ML files);
   - the etnaviv kernel driver;
   - the hwdb row for customer 0x1000003b;
   - the i.MX 8M Plus and Amlogic paths, which use the same descriptor.
2. **The graph ACUITY compiled for our own model.**
   - **Permission.** The maintainer's word of 2026-12-16: «это не совсем обратная разработка, так что я не вижу большой проблемы. Но сначала посмотри в совсем открытых источниках».
   - **What was read.** Facts only, from the 1024-point graph of 2026-12-10 (ACUITY 6.30.22, `--dtype float`, FP16 graph I/O). Register names come from Mesa's `state_3d.xml.h`.
   - **What its command stream does:**
     - writes `CL_KICKER` (0x00920) with 0xbadabeeb twice;
     - writes `PS_INST_ADDR` (0x01028);
     - loads shader uniforms at `SH_HALTI5_UNIFORMS` (0x36000 on).
   - **What it never writes:** `PS_NN_INST_ADDR` (0x010a0) or `PS_TP_INST_ADDR` (0x010b8).
   - **So:** ACUITY ran this FP16 graph as two shader dispatches, not as an NN job. The graph holds no NN descriptor, and this step settles no field.
   - Nothing from the graph, ACUITY or its output is in the repository. The job builder stays Mesa's port.

**The fourth boot measures the fields instead** (bench only; 178-DRV-0155 for the builder).

- **The pool** grows to 64 KiB:
  - commands;
  - descriptor at +0x1000;
  - coefficients at +0x2000;
  - an 8 KiB input region at +0x4000;
  - an 8 KiB output region at +0x6000;
  - a guard to the end.
  
  Before each job the output region and the guard are filled with 0xff. Bytes written into the guard or the input are reported.
- **The first job** runs as before. Its rows are scored against the third boot's fit, and its written bytes are dumped.
- **The probes** run as before: bias, one weight, four channels.
- **Seven configurations**, each changing one field of Mesa's descriptor: the baseline, out y stride 64, out x stride 64, in y stride 64, in x stride 64, tile height 2, tile height 1.
- **Three identity jobs per configuration**, one per channel:
  - Channel c passes input plane c through unchanged. The other two channels write the tags 240 + c'.
  - Every input byte names its 32-byte granule, so each output row shows where it was written and where it was read from.
  - Each job is logged against two predictions: Mesa's reading of the fields, and the third boot's fit.
- **The affine job, adapted.** Where a configuration shows three whole planes that do not overlap, the affine job runs with that configuration. Its inputs are placed where the planes were read, its outputs are taken where they were written, and the result is checked against the bounds.
- **Then** the forced timeout, the reset and the rerun.

**Host tests.**

- `tests/a733_npu_first_host.rs` has 7 tests. The model core reads the fields either as Mesa does or as the third boot showed. The first reading passes every check and every adapted job. The second is recognised, and nothing is adapted.
- `tests/a733_npu_job_host.rs` (7) still matches Mesa's golden bytes.

## Fourth boot, 2026-12-16 13:16 UTC: the layout experiments

**Under:** the maintainer's word to MOB of 2026-12-16, with the coordinator's agreement to this one boot.

**Configuration:**

- MIND on the Orange Pi 4 Pro (A733), warm reboot from Ubuntu, the firmware's clocks, not a trial, `npu-job`;
- bench c1eb81baa (this branch's c172a3b38 plus a 64 KiB pool);
- seeded ISO `14e9910f…`, manifest `2cfc8b298e2f218b` (test key), `a733_npu.elf` `d646fdb6…`;
- cable log `cable-log-4.txt`, SHA-256 `88558a18e837fcc332885852bd8ab1227d275f486ed04c259fb43170fc7a9f04`.

**Lock and restore:**

- The lock was held from 13:14:09 to 13:18:49 UTC.
- After the run, the original p3 image (head `d2d58401…` and tail `30e14955…`), the GPT, the EFI files and the clear UOVNEXT.BIN were verified, and the demo services were active.

**The service ran to the end.**

- All 101 records reached the log, with nothing refused, in 3.4 s (5.99–9.41 s).
- Every one of the 34 jobs ended or was reset by its deadline.
- No job wrote into the guard or the input.
- The forced timeout reset the core, and the rerun gave identical outputs.

**The first job and the probes repeat the third boot, at a new pool address:**

- The first job's outputs are the same bytes as before. It failed the bounds again, and now finished in 1.0 ms.
- The third boot's fit holds:

  | Rows | Fit | Matched |
  |---|---|---|
  | 4b | channel 0 | 256/256 |
  | 4b+1 | channel 0 OR channel 1 | 256/256 |
  | 4b+2 | channel 2 | 256/256 |
  | 4b+3 | all three OR'd | 48/256 |

**What the identity jobs show, for this board and build only:**

- **Output, the row pitch is `out_image_x_stride`:** with 64, channel 1's 32 rows lay 64 bytes apart, every one intact.
- **Output, the distance between channels is `out_image_y_stride` in bytes, not in rows:**
  - 32 gives 32 bytes (baseline);
  - 64 gives 64 bytes (out y stride 64);
  - with out x stride 64 it stays 32 bytes, so it does not depend on the row pitch.
  - Mesa's reading (rows per plane, so 1024 and 2048 bytes) predicted none of these.
- **Input, the row pitch is `in_image_x_stride`:** with 64, the rows were read 64 bytes apart.
- **Input, the distance between channels:**
  - with tile height 1: plane 1 at +32 and plane 2 at +64, which is `in_image_y_stride` in bytes;
  - with in x stride 64: plane 2 at +64, again `in_image_y_stride` in bytes;
  - with the baseline (tile height 4, x stride 32), where plane k would start on plane 0's row k: planes 1 and 2 were both read at +128 (shown intact with out x stride 64).
- **The third boot's 64 unexplained bytes:** they are channel 2's rows 30 and 31. Those rows read the input 768 bytes below where the rest of the plane predicts.
- **Two configurations hung:** in y stride 64, and tile height 2. All six of their jobs ran out the 100 ms deadline. Each was reset, and the next job ran.
- **Overlap.** In every configuration that ran, the channels overlapped, so no affine job could be adapted (0 of 7). Where channels overlap inside a tile, the bytes are OR'd. A later tile overwrites them.

**What this means.** On this core, the two "y stride" fields of Mesa's v8 descriptor carry the distance between channels in bytes. The x strides are the row pitches.

- With Mesa's values (both 32 for a 32×32 image), each channel starts one row after the one before. That explains the first three boots' failures.
- **Untested hypothesis:** with in and out y strides of 1024 (one plane of a 32×32 uint8 tensor), the planes would not overlap, and the affine job would meet its bounds.
- It needs a fifth boot, which needs agreement. The 8-bit test fails until then, and FP16 stays open.

## Fifth boot, 2026-12-16 13:32 UTC: with whole planes in the y strides, the affine job meets its bounds

**Under:** the maintainer's word to MOB of 2026-12-16, with the coordinator's agreement to this one boot.

**Configuration:**

- MIND on the Orange Pi 4 Pro (A733), warm reboot from Ubuntu, the firmware's clocks, not a trial, `npu-job`;
- bench b5ec88d7c (this branch's 711f79616 and the 64 KiB pool);
- seeded ISO `b2c083f1…`, manifest `277ffe611186043e` (test key), `a733_npu.elf` `2d613247…`;
- the NPU polled (SPI 65 is not lent);
- cable log `cable-log-5.txt`, SHA-256 `02a3d62cdc5344b28c3f492b82ef71750618925f49c7b675b2bbf23ca1fd6d58`.

**Lock and restore:**

- The lock was held from 13:31:29 to 13:35:17 UTC.
- After the run, the original p3 image (head `d2d58401…` and tail `30e14955…`), the GPT and the EFI files were verified, UOVNEXT.BIN was clear, and the demo services were active.

**The run:**

- 75 records reached the log, with nothing refused, in 2.3 s.
- All 28 jobs ended, and none ran out its deadline.
- No job wrote outside its output region.
- The forced timeout reset the core, and the rerun gave identical outputs.

**Mesa's y strides (32) gave the same bytes as boots 2–4.**

- The first job (the builder of that build still wrote 32) failed again.
- The probes repeat boot 4.

**The identity jobs:**

| Configuration | What the board showed | Matches the bytes reading |
|---|---|---|
| Y strides 1024 | All three channels intact, at out and in +0, +0x400, +0x800, rows 32 bytes apart | yes |
| Y 1024, tile height 1 | All three channels intact, at out and in +0, +0x400, +0x800, rows 32 bytes apart | yes |
| Y strides 2048 | All three channels intact, at +0, +0x800, +0x1000 | yes |
| Out y stride 1024 alone | Outputs whole planes; channels 1 and 2 read the input in a scrambled row order | no |
| In y stride 1024 alone | Input plane 2 read at +0x800; outputs overlapping one row apart | yes for ch 2 |

**The affine job, adapted to the three whole-plane configurations.** It ran on the same quantized input as the CPU's float64 transform in this boot (1986 µs, soft float).

| Configuration | Done in (submit to event) | Max error against the simulation | Max error against float64 | Max step error per channel | Result |
|---|---|---|---|---|---|
| Y strides 1024 | 1020 µs | 0.00000 | 0.01601 | 0, 0, 0 | PASS |
| Y 1024, tile height 1 | 1015 µs | 0.00000 | 0.01601 | 0, 0, 0 | PASS |
| Y strides 2048 | 1058 µs | 0.00000 | 0.01601 | 0, 0, 0 | PASS |

The bounds were 0.0235 and 0.039, declared in 178-MOB-0024 before any run. The outputs equal the integer simulation byte for byte.

**What this is evidence of, and what it is not:**

- It is evidence for this board, this configuration (MIND bench b5ec88d7c, warm reboot, the firmware's clocks, polled, the MMU off, the descriptor with y strides of whole planes) and this one job (the fixed 3×3 affine on 1024 points as a 1×1 uint8 convolution).
- It is a test, not a proof (MC-12.2). It says nothing of another board, configuration, shape or operator (MC-12.1).
- The FP16 target stays open.

**Since this run, the builder emits these y strides itself** (178-DRV-0155). The descriptor that passed above is the one the builder now writes for this layout: words 8 and 16 carry 1024 and nothing else changes, which a host test checks.

- The builder's own first job has not run on the board since the change.
- The board check keeps Mesa's strides as its control.

## Sixth boot, 2026-12-16 14:00 UTC: the builder's own job, and seven shapes

**Under:** the maintainer's word to MOB of 2026-12-16 and the coordinator's round of 2026-12-16 (one boot after the builder's default and the shapes were built).

**Configuration:**

- MIND on the Orange Pi 4 Pro (A733), warm reboot from Ubuntu, the firmware's clocks, not a trial, `npu-job`;
- the NPU polled, the MMU off;
- bench 5595bd1d7 (this branch's 881c555cd);
- seeded ISO `9f792cbf…`, manifest `7086ca53796dcdaf` (test key), `a733_npu.elf` `6d04f367…`;
- cable log `cable-log-6.txt`, SHA-256 `853d4e5aef2194c32e064bb425f5add0ff62641a78dcb0d7f1ba8f663d335448`.

**Lock and restore:**

- The lock was held from 13:59:57 to 14:03:24 UTC.
- After the run, the GPT and the EFI files were unchanged, UOVNEXT.BIN was clear and the demo services were active. The restore script's earlier checks of the original image passed, as the script stops at the first failure.

**The run:**

- 33 records reached the log, ending "TEST COMPLETE: FIRST JOB PASS, SHAPES 7/7, TIMEOUT RESET true, AFTER THE RESET true".
- The forced timeout reset the core, and the rerun gave identical outputs.

**The builder's own first job** ran with no patching: the descriptor the builder writes, y strides 1024. It equalled the integer simulation byte for byte, and its worst error against float64 was 0.01601, inside the bounds 0.0235 and 0.039. NPU 1150 µs, CPU float64 1950 µs (soft float).

**The probes:**

- Bias alone: 0, 59 and 255, as the simulation gives.
- The one-weight and four-channel probes ran.

**The shapes, each against the CPU's integer simulation** (bound declared beforehand: every output within one step):

| Shape | NPU (submit to event) | CPU simulation | Exact | Max error | Matches with the kernel transposed |
|---|---|---|---|---|---|
| 3×3 valid, 3→16, 16×16 | 1018 µs | 10.9 ms | 3132/3136 | 1 step | 538/3136 |
| 3×3 same, 16→16, relu | 1016 µs | 45.2 ms | 4093/4096 | 1 step | 1220 |
| 3×3 same, 16→16 | 1027 µs | 45.2 ms | 4092/4096 | 1 step | 316 |
| 1×1, 3→16 | 1016 µs | 4.7 ms | 4088/4096 | 1 step | (same kernel) |
| 1×1, 16→16 | 1020 µs | 7.9 ms | 4086/4096 | 1 step | (same kernel) |
| 3×3 stride 2 same, 3→16, 32×32 in (lowered to 2×2 on 12 channels; the CPU reshuffled the input) | 1015 µs | 13.9 ms | 4088/4096 | 1 step | 1300 |
| Two layers in one submit: 3×3 same 3→16 relu, then 1×1 16→16 | 1068 µs | 21.8 ms | 8174/8192 (both layers) | 1 step | — |

- No job wrote outside its output.
- The kernel's orientation is [ky][kx] as the builder writes it: the transposed simulation matches few outputs.
- The outputs off by one step are rounding differences at the requantisation; their cause was not examined.

**What this is evidence of, and what it is not:**

- It is evidence for this board, this configuration and these seven jobs only (MC-12.1).
- It is a test against our own simulation, not a proof (MC-12.2).
- The CPU times are MIND's soft-float simulation, not an optimised CPU path.

**The interface draft (after this boot, not on the board yet).**

- **What it is:** `idl/npu.wit` 1.0 (`mind:npu@1.0.0`), with its generated bindings and the service serving it (`serve.rs`, ecb33edea).
  - It loads a job of one or two layers, submits, waits, reads, and gives the status.
  - Its errors include the reset of a run past its deadline, and a fault.
- **Tests:** host tests on the model core (`tests/a733_npu_serve_host.rs`, 5), and the IDL fuzz test receives it.
- **Review asked:** of KRN and APP on 2026-12-16 14:09 UTC (`internal-dev-messages`, `KRN/` and `APP/` `2026-12-16T1409Z-MOB-npu-wit-1-0-draft-for-review.md`).
- **Not landed** without their word. No client receives the endpoint.

## Seventh boot, 2026-12-16 14:34 UTC: rounding found, depthwise and per-channel jobs, the int16 and pooling probes, the client

**Under:** the maintainer's word to MOB of 2026-12-16 and the coordinator's round of 2026-12-16 (int16 probing agreed, within the bits Mesa names).

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot from Ubuntu, the firmware's clocks, not a trial, `npu-job`, the NPU polled, its MMU off;
- bench 1d99ef000 (this branch's 94348a56c, handoff 54 with `npu_client`);
- seeded ISO `014be009…`, `a733_npu.elf` `7ded4c8e…`;
- cable log `cable-log-7.txt`, SHA-256 `fe92267266b02d1618ff39e266e80e1e3593506664a19fffc8655705d7554809`.

**Lock and restore:**

- The lock was held from 14:33:23 to 14:37:10 UTC.
- After the run, the original p3 image (`d2d58401…` and `30e14955…`), the GPT and the EFI files were verified, UOVNEXT.BIN was clear, and the demo services were active.

**The service's check ended "TEST COMPLETE: FIRST JOB PASS, SHAPES 10/10"**, with no job writing outside its output. The forced timeout reset the core, and the rerun gave identical outputs.

**The off-by-one outputs are the hardware's rounding of a half step: to even.**

- With Mesa's rounding field (1), every output of the nine single-layer shapes equals a simulation that rounds a half step to even. For example: 3136/3136, 4096/4096 (twice), 2352/2352.
- Rounding away from zero, as the simulation did, matched 3132 to 4093 of each.
- The two layers gave 8190/8192 against a simulation whose first layer still rounded away from zero, which fed the second; it is not run since the simulation changed.
- With the field set to 0, the first shape matched rounding away from zero at all 3136 outputs.
- With 2 or 3, about half the outputs moved by one step.
- **The simulation now rounds to even, as the core does with Mesa's field** (`job::round_half_even`, the host model too). The fix is from this run's data; a run with it has not been made yet.
- The affine job's scale is no power of two, so it has no halfway values; it stays byte-exact under either rounding.

**Depthwise and per-channel jobs (178-DRV-0155) on the board:**

- Depthwise 3×3 "same" on 16 channels: 4096/4096 exact under rounding to even.
- Depthwise 3×3 valid on 12 channels: 2352/2352 exact under rounding to even.
- Per-channel 3×3 "same" 3→8, requantized as Mesa does: 2048/2048 exact under every rounding.
- Each took 1015–1018 µs from submit to event.

**The int16 probe** (data type fields 1 and 3–7, input and output set together; strides as built, then doubled):

| Type | Outcome |
|---|---|
| 1 and 7 | Ran past the deadline, reset |
| 5 | Ended and wrote nothing |
| 3 | Wrote each input plus 32768 (300 became 33068) |
| 4 | Wrote int16 values. With byte strides doubled, channel 0's 256 values came out exactly as put in; channel 1's did not (256 of 512 the same) |
| 6 | Wrote 256 bytes, 128 of 512 values the same |

- **So, on this board:** type 4 behaves as int16 in and int16 out for one channel. Type 3 looks unsigned 16-bit with a 32768 offset.
- **Not yet known:** why channel 1 differs, the 16-bit weight and bias encoding, and 16-bit precision. These need further one-field probes.

**The pooling probe** (pooling field 1 and 2, size bit 0 and 1):

- With 1 the job ended and wrote 380–442 bytes that match neither 2×2 maximum nor average, packed or at the input's pitch.
- With 2 it ran past the deadline.
- Nothing is settled.

**The client of `npu.wit` failed.**

- `npu_client` started at 6.0 s.
- Its first call (`status`) returned an error at 9.229 s, the moment the service finished its check and began to serve.
- The cause is not known: a refused request or a failed reply would both end that way.
- The service now logs each refused request and failed reply, and the client logs each error. The next run would say which.

**Scope:** evidence for this board and configuration only (MC-12.1); tests against our own simulation (MC-12.2).

## Eighth boot, 2026-12-16 15:02 UTC: every shape exact; addition; int16 channel 1; the client's error named

**Under:** the coordinator's round of 2026-12-16, after the maintainer's scope («ожидается поддержка всех возможных вариантов…»).

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off;
- bench 4099c24e6 (this branch's 1df238e92 and 043563b53, the client given badge 1);
- seeded ISO `9925bbbe…`;
- cable log `cable-log-8.txt`, SHA-256 `2cd7538f2c5c7cbf5f190f2321dd1882b7190b1fe99846a5e1315302c9b2ec5f`.

**Lock and restore:**

- The lock was held from 15:01:07 to 15:04:45 UTC.
- After the run, the original p3 image, the GPT and the EFI files were verified, UOVNEXT.BIN was clear, and the demo services were active.

**What it showed** (for this board and configuration only):

- **Every shape byte-exact** against the simulation that rounds to even: 11 of 11, "SHAPES 11 OF 11 WITHIN ONE STEP, 11 EXACT".
  - The two layers in one submit: 8192/8192.
  - The new element-wise addition (Mesa's plain form, 16×16×4 + 16×16×4): 1024/1024, and within one step of a + b requantized.
  - The affine job: byte-exact, 0.01601 against float64.
- **int16, type 4** (the strides are in bytes):
  - Channel 0 came back exact, 256/256, in every variant.
  - Channel 1 was read where its y stride put it (an input y stride of 256 read it 256 bytes in). It came back as its input minus 128 (5000 → 4872), so the 8-bit zero-point correction (128 − zero point, folded into the bias) seems to reach it. This is a guess, to be probed.
  - Kernel type 4 as well: channel 0 no longer exact.
- **Pooling:** Mesa's own first-pixel value (3) hung with this job. Field 1 matched neither maximum nor average, with either output size. As agreed, pooling waits.
- **The `npu.wit` client:**
  - The service logged "SERVING mind:npu 1.0 TO BADGE Some(1): READY" at 8.466 s. The client's pending `status` call failed one millisecond later with the error `Peer`.
  - No refused request and no failed reply was logged, so the call failed before the service decoded it.
  - **Guess, to be checked:** the buffer call's memory capability could not be received into the service's slot 9, or the service's capability quota is spent. The service's `recv` errors are not yet logged.

**Still open:**

- the int16 bias and weight encoding;
- pooling;
- the client's `Peer` error;
- fully connected layers: they need the builder's non-square kernel, Mesa's factorisation into at most 15 × 15;
- tiling in spatial bands.

## Ninth boot, 2026-12-16 15:23 UTC: fully connected and bands exact; int16's bias; the client reaches the service

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off;
- bench 82fd5034b (this branch's b1bd7aaf1);
- seeded ISO `e8de5048…`;
- cable log `cable-log-9.txt`, SHA-256 `a2afa3324f996f8a263bfba1a5e9f4dd974dd4c58ea87e0235165472a49feb5b`.

**Lock and restore:**

- The lock was held from 15:22:10 to 15:25:59 UTC.
- After the run, the original p3 image, the GPT and the EFI files were verified, UOVNEXT.BIN was clear, and the demo services were active.

**Results** (for this board and configuration only):

- **13 of 13 shapes byte-exact.**
  - The new fully connected layer (256 → 16, Mesa's 8 × 8 × 4 view): 16/16.
  - The bands (a 48 × 48 × 16 3×3 "same" convolution as six jobs of 8 rows over CPU-padded input with a one-row halo): 36864/36864, each job at most 1034 µs.
  - The addition: 1024/1024.
  - The two layers: 8192/8192.
- **int16 (type 4), the zero-point guess tested directly:**
  - Channel 0's bias word moves channel 0 by half its value: 256 (as built) gave exact, 0 gave input − 128. So in int16 mode too, the core subtracts 128 from each input and the bias word carries the correction.
  - Channel 1's bias word (4 bytes after channel 0's) moved nothing: 256, 512 and 0 all gave input − 128.
  - **Guess, to be probed next:** the int16 mode reads its biases wider than 32 bits per channel, so channel 1's lies further on.
- **The `npu.wit` client:**
  - It waited 8 s, then called. The service logged "FIRST REQUEST: PID 38 BADGE 1 CALL true CAPABILITY true" at 14.015 s, with no refusal and no failed reply. Yet each of the client's five calls ended with `Peer` within a millisecond.
  - So the request is received and decoded, and the reply does not reach the caller.
  - **Next:** log every decode and reply result, and look at the buffer reply path (`wire::reply_buffer`) and the kernel's check that the caller still awaits the reply.

## Tenth boot, 2026-12-16 15:43 UTC: int16 bias placement; the service stops at its first request

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off;
- bench f170a0683;
- seeded ISO `5c76f729…`;
- cable log `cable-log-10.txt`, SHA-256 `56626dff7e13f035e4f0433e922ff51aeb7e7b36a53ec0272c7507a9626c2fe7`.

**Lock and restore:**

- The lock was held from 15:42:27 to 15:46:25 UTC.
- After the run, the original p3 image, the GPT and the EFI files were verified, UOVNEXT.BIN was clear, and the demo services were active.

**Results** (for this board and configuration only):

- **The shapes:** 13 of 13 exact again ("TEST COMPLETE").
- **int16, data type 4:**
  - Channel 1's bias is read at +8 from channel 0's word: 256 there drove channel 1 to 32767 (saturated). It is scaled far more than channel 0's (256 at +0 moves channel 0 by 128).
  - The words at +4 and +12 moved nothing.
  - Kernel type 4 with the 8-bit weights drove channel 0 to 32767 and left channel 1 as before.
  - The 16-bit weight and bias layout is still open.
- **The client.**
  - This run logged each request only after its reply. No request line appeared, and no receive failure.
  - Each of the client's five calls ended with `Peer`, the first at 14.017 s.
  - The shader agent's boot (log `a733-npu-shader/cable-log-1.txt`, SHA-256 `8b8e1afb…`) logged "FIRST REQUEST … CAPABILITY true" at 14.002 s and then the same failure.
  - **So the service stops while decoding or answering its first request.** From the kernel's code, `Peer` then follows: `fail_reply` for a caller blocked on a task that ended, and a send to an endpoint nobody reads. No fault line reached the log.
  - **Guess, not yet tested:** a stack overflow. Serving holds on the stack a decoded request (a 12 KiB job), its private copy, the service's own state of about 13 KiB and an 8 KiB output buffer, against the default stack of 64 KiB.
  - The service now asks for 256 KiB (`-zstack-size`, its own `.cargo/config.toml`); not yet built.
  - This is our service's own fault, not the kernel's or `wire`'s, so nothing goes to KRN.

## Eleventh boot, 2026-12-16 16:04 UTC: the client works through npu.wit; int16 bias and kernel probes

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off;
- bench 667b74941 (this branch's a256 KiB stack through the linker script's PT_GNU_STACK);
- seeded ISO `15799c64…`;
- cable log `cable-log-11.txt`, SHA-256 `464e996090ad1e7b7e7f60083c8f43b6258123435684b86e6369bbd8a5dbf6d6`.

**Lock and restore:**

- The lock was held from 16:03:51 to 16:07:55 UTC.
- After the run, the original p3 image, the GPT and the EFI files were verified, UOVNEXT.BIN was clear, and the demo services were active.

**Results** (for this board and configuration only):

- **The stack was the cause.**
  - `-zstack-size` had given the service no PT_GNU_STACK at all (`readelf`), so the first image of this round was not booted.
  - With the linker script's 256 KiB `.stack`, the client completed through `mind:npu 1.0`: status; load of the affine job; submit; wait (528 µs); read of 3072 bytes, exact 3072/3072 against the integer simulation and 0.01601 from float64; then `not-found` for another run and `malformed` for a short input.
  - The client's line: "TEST COMPLETE: PASS".
  - Each request was answered `Ok`.
- **The shapes:** 13 of 13 exact again.
- **int16, channel 1's bias** (data type 4): 1, 16 and 128 written at +8 all drove channel 1 to 32767.
  - So the word at +8 is not channel 1's bias in units: even 1 there is huge.
  - **Guess:** channel 1's bias field begins two bytes earlier (byte 6) and is wider than 32 bits, so +8 lands at its bit 16 or above. (Corrected 2026-12-16: the twelfth boot confirmed byte 6; the width is still a guess.)
- **int16, kernel type 4:**
  - Channel 1 came back as (input − 128) × w × 0.5: w 1 → 2436 for 5000, w 2 → 4872, w 0 → 0. So with kernel type 4 channel 1 reads the 8-bit weight as it is, and still without its bias.
  - Channel 0 saturated at 32767 for every w.

## Twelfth boot, 2026-12-16 18:10 UTC: channel 1's int16 bias is at byte 6

**Under:** the coordinator's round of 2026-12-16 (the twelfth boot agreed; the last full build before the WSL disk is compacted), and its word after the power cycle (one more boot of the same image).

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off;
- bench cf0a89826 (this branch's abf3a6b07 probes);
- seeded ISO `75911f7c…`;
- log: MIND's ring, taken with Effector's `collect_logs` from `mind_977ec0c936dff058`, not over the cable (see below). `ring-12b.txt`, SHA-256 `90b316abfe86274f3049d55fcfa9527218c650e8e230bf01b690829a25d93961`.

**The first attempt (17:04 UTC) lost its log.**

- The board did boot MIND at about 17:05. Its Effector agent was online until 18:04:07.
- The effector485 cable on COM17 received nothing from 17:02 on: 1 byte through an Ubuntu cold start and two MIND boots, while its sent count kept rising.
- I read the silent cable, the Ubuntu agent's last state `shutting_down`, a ping that answered and refused TCP ports as a stuck Ubuntu shutdown. That was wrong: the answers came from MIND's network. I did not ask the MIND agent.
- The coordinator asked the maintainer for a power cycle (about 18:04). Ubuntu came back at 18:04:58, so that boot's ring was lost.
- The image was restored and verified at 18:08, and the lock was released at 18:08:36.

**The run (lock 18:09:09 to 18:15:34 UTC):**

- The image was staged again and read back, and the one-shot was armed.
- MIND's agent was online at 18:11:03, and the ring was collected at 18:11:32.
- With the cable dead, the board was returned with the MIND agent's `exec reboot` (18:13:36). Ubuntu was back at 18:15:10.
- After the run, the original p3 image, its tail, the GPT and the EFI files were verified. UOVNEXT.BIN was clear, and the four demo services were active.
- **The clock after the cold start:** Ubuntu came up 3593 s behind, and chrony stepped it at 18:04:50. After the restore, `hwclock` read 18:15:24.81 against the system's 18:15:24.49 UTC.

**Results** (for this board and configuration only):

- **Unchanged:**
  - first job PASS (0.01601 from float64);
  - 13 of 13 shapes exact;
  - the forced timeout reset and the job after it identical;
  - the client "TEST COMPLETE: PASS" through `mind:npu 1.0` (518 µs, 3072/3072).
- **int16 (data type 4), the bias words.** The probe used a diagonal weight of 2 at scale 0.5, so an output equals its input when the bias corrects the core's −128. The inputs were channel 0 300 + 13i and channel 1 5000 + 7i. The words are counted from channel 0's bias word:

  | Words at +0, +4 (kernel type) | Channel 0 | Channel 1 |
  |---|---|---|
  | 256, 256 (as built; type 0) | 256/256 exact | input − 128, 256/256 |
  | 256, 256 << 16 (256 at byte 6; type 0) | exact | **256/256 exact** |
  | 256, 512 << 16 (512 at byte 6; type 0) | exact | input + 128 (5128), as predicted |
  | 256, 256 << 16 (type 4) | exact | exact |

- **What this settles:** channel 1's bias begins at byte 6, six bytes after channel 0's. It moves its channel by half its value, as channel 0's does.
  - The earlier readings fit this. "+4 moved nothing" (boot 9): the word at +4 held 256 in bytes 4–5, below channel 1's field. "1 at +8 saturates" (boot 11): byte 8 is bit 16 of channel 1's field.
- **Kernel type 4:**
  - Bytes 4–5 held 256 in boot 11 and saturated channel 0; with 0 there (boot 12), channel 0 came back exact.
  - **Guess, not tested:** each channel's bias is 48 bits, and kernel type 4 reads all of them while type 0 reads the low 32.
- **Not done:** the coefficient stream's encoding of 16-bit weight values (above 255, or signed) was not built or run. Every type-4 job so far carried the 8-bit stream, whose weights the core read as they are.

**Scope:** evidence for this board and configuration only (MC-12.1); tests against our own simulation (MC-12.2).

## Thirteenth boot, 2026-12-17 08:54 UTC: the bit16 flag hangs the core; the int16 affine passes with 8-bit weights

**Under:** the coordinator's round of 2026-12-17 (real int16 on the NN cores, 16-bit weights; one build, one boot).

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off;
- bench 966931acc (this branch's 6a0dd8a3c);
- seeded ISO `88fd5e17…`;
- log: MIND's ring through Effector's `collect_logs` (`ring-13.txt`, SHA-256 `695d9c2b288fc0d9046baddffe5838e87c4596cd083b5ca02ff0ff63e2fa7bca`).
- The effector485 cable still received nothing (0 bytes, `hello` unanswered), so the board was returned with the MIND agent's `exec reboot`.

**Lock and restore:**

- The lock was held from 08:53:03 to 08:58:23 UTC.
- After the run, the original p3 image, its tail, the GPT and the EFI files were verified. UOVNEXT.BIN was clear, and the four demo services were active.
- `hwclock` read 11:58:13.83+03:00 against the system's 08:58:13.50 UTC. Ubuntu now shows local time as +03:00.

**Offline first (before the build).**

- Mesa's v8 header names a `bit16` flag (byte 0, bit 1) beside `fp16`. Mesa never sets it.
- Mesa's coder works on bytes: a fixed 8-entry code book, and a symbol-to-bit-length map packed as 4 bits per entry.
- So the probes kept the byte coder and asked how a 16-bit weight's two bytes are laid out. The candidates were low byte first, high byte first, and each block's nine low bytes before its nine high bytes ("planes").
- They used a weight above 255 and a negative one: channel 0's kernel (258, 0), channel 1's (0, −3), weight scale 1/256, int16 inputs 300 + 13i and 5000 + 7i.
- The predicted first words of each channel at i = 0 and 1, given the core subtracts 128 from each input and the biases carry 128 × Σw:

  | Stream as written | read low first | read high first | read as planes | each byte an 8-bit weight |
  |---|---|---|---|---|
  | low first | 302 315 −59 −59 | 474 500 −9765 −9779 | 149 150 −2 −2 | 149 150 −2 −2 |
  | high first | 474 500 −9765 −9779 | 302 315 −59 −59 | 168 168 −2 −2 | 168 168 −2 −2 |
  | planes | 130 130 −518 −556 | 473 499 168 181 | 302 315 −59 −59 | 130 130 −59 −59 |

- One probe per field change: the order; the biases' upper 16 bits cleared (a 48-bit field predicts channel 1 at 32767, a 32-bit field predicts −59); the flag cleared; kernel type 0.

**Results** (for this board and configuration only):

- **Unchanged:** first job PASS (0.01601 from float64), 13 of 13 shapes exact, the forced reset and the job after it identical, the client PASS.
- **Six-byte biases written by the builder** (`job::widen_biases`) on the 8-bit stream with kernel type 4: both channels exact (256/256).
- **Every job with the `bit16` flag set hung** until the 100 ms deadline reset the core:
  - in all three byte orders;
  - with the biases' upper bits cleared;
  - with kernel type 0 instead of 4.
  - Channel 0 held two words of no reading (low first: −3271, 15761; high first: −21287, 16756; planes: 9873, 9887; kernel 0: 129, 129). Channel 1 was not written.
  - So with the flag set, the stream is not "two bytes per weight through the 8-bit coder" in any of these orders. The flag changes the stream's format itself.
- **With the flag cleared** (the low-first bytes, kernel type 4), the job ended.
  - Channel 0 read the bytes as 8-bit weights: 149, 150 = weights (2, 1), all 256 outputs.
  - Channel 1 matched no reading (−12406, 6402). Not understood.
- **So the 48-bit bias guess was not tested:** the probe that would test it hung with the rest.
- **The int16 affine with 8-bit weights passed** — int16 activations and outputs on the NN cores:
  - 178-MOB-0024's transform on its 1024 points, as four 16×16 jobs of three channels;
  - int16 symmetric over the 12-10 ranges; the first job's 8-bit weights; six-byte biases; data types 4 and kernel type 0;
  - 3072/3072 equal to the CPU's simulation, 0 bytes outside the outputs;
  - **0.00250 from float64** against the declared bound of 0.01 (the 8-bit job: 0.01601); 1016 µs per job.
- The 16-bit affine was not run: no order came back as written.

**Next (not run; a second boot needs the coordinator's word):**
- Guess: with the flag set, each weight is one variable-length value of up to 16 bits, with the map's 4-bit entries naming lengths past 8, rather than two byte symbols.
- One field to test it: the 8-bit stream (one symbol per weight, all weights under 128) with the flag set.
  - Predicted under the guess: exact, as with the flag clear.
  - Predicted under "the flag doubles the symbols": a hang.
- If that holds, a weight above 127 coded as one value with a length of 9–15 bits comes next.

**Scope:** evidence for this board and configuration only (MC-12.1); tests against our own simulation (MC-12.2).

## Fourteenth boot, 2026-12-17 09:15 UTC: the bit16 flag hangs over the 8-bit stream too

**Under:** the coordinator's round of 2026-12-17. The single-field test was approved: the `bit16` flag set over the ordinary 8-bit stream. The one-value weight above 127 went in the same build.

**Configuration:**

- Orange Pi 4 Pro (A733), warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off;
- bench 9e14a1992 (this branch's 5bad9d39b);
- seeded ISO `8c273cde…`;
- log: MIND's ring through Effector's `collect_logs` (`ring-14.txt`, SHA-256 `409d530c3e6795b13e577536edb734a03f49fde26038e9518bcc98fe8d1a86cd`).
- The effector485 cable is no longer on the board (its CH340 is gone from the board's USB, per the coordinator), so the board was returned with the MIND agent's `exec reboot`.

**Lock and restore:**

- The lock was held from 09:14:05 to 09:17:27 UTC.
- After the run, the original p3 image, its tail, the GPT and the EFI files were verified. UOVNEXT.BIN was clear, and the four demo services were active.
- `hwclock` read 12:17:18.15+03:00 against the system's 09:17:18.51 UTC.

**Predictions** (from the thirteenth boot's guess, one value per weight):

- The flag over the 8-bit stream (all weights under 128): exact under the guess; a hang if the flag means some other format.
- One value a weight with 2 on the diagonal: exact if the kernel count is one value, a hang if it is two bytes.
- 258 and −3: 302 315 −59 −59 with whichever count form the core reads.

**Results** (for this board and configuration only):

- **Unchanged:**
  - first job PASS (0.01601);
  - 13 of 13 shapes exact;
  - the forced reset and the job after it identical;
  - the client PASS;
  - the 8-bit stream with six-byte biases and kernel type 4 exact;
  - the int16 affine with 8-bit weights again 3072/3072 and 0.00250 from float64.
- **The flag over the ordinary 8-bit stream hung,** with kernel type 4 and with 0. Channel 0's first words were 32767 and channel 1 was not written. So the guess fails: with the flag set, the core does not read one value of the byte coder's kind per weight.
- **Every one-value stream hung as well:**
  - 2 on the diagonal, count as one value: 32767 32767;
  - 258 and −3, count as two bytes: 1720, 6481;
  - 258 and −3, count as one value: 301, 314.
  - In that last job, channel 0's first two words were within one step of the intended 302, 315. They equal 300 × 257/256 and 313 × 257/256 rounded. That is two words, not evidence.
- **The 16-bit affine was not run.**

**What is left for 16-bit weights.** Every stream with the flag hung, including the 8-bit stream unchanged.
- So the flag changes more than how values are coded. Candidates: the code book, the pipelining, the block or flush layout, or header fields that only the flag reads (`precode`, the run-length table, `avg_bias`).
- No open source we read describes that format. Finding it by probes alone would take many boots.
- So int16 on the NN cores stands at int16 activations with 8-bit weights, which works: 0.00250 from float64 against the 0.01 bound.

**Scope:** evidence for this board and configuration only (MC-12.1); tests against our own simulation (MC-12.2).

## ACUITY's int16 compile and the fifteenth boot, 2026-12-17: 16-bit weights work

**Permission and provenance.**

- The maintainer's word, 2026-12-16, for reading facts from ACUITY's output. The maintainer's word, 2026-12-17 («Да»), for a new int16 compile.
- **What was compiled.** ACUITY 6.30.22 with Vivante IDE 5.11.0, from Allwinner's `ubuntu-npu_v2.0.10.2` image (MD5 `170bb054…`, as in 178-MOB-0024).
  - It ran unpacked on LEG9's D: drive, in a user namespace without real root.
  - It compiled MIND's own models only: the 1024-point affine (178-MOB-0024's matrix and bias, as a 1×1 convolution on 4×256 points), a 3×3 convolution, and one-channel 1×1 probes with chosen weights.
  - Settings: `quantize --quantizer dynamic_fixed_point --qtype int16`, then `export ovxlib --dtype quantized --optimize VIP9000NANODI_PID0X1000003B --pack-nbg-unify`.
  - For comparison, the affine was also compiled at `asymmetric_affine` uint8.
- **What was read:** the network binaries, for facts only.
  - The format is version 0x00020000, newer than TIM-VX's MIT parser (up to 0x00010014). Its fixed part and NN operation data were located from that parser's declarations.
  - Nothing from ACUITY, its output or the SDK is in the repository. The private outputs stay on LEG9's D: drive (`MindCoreItems/acuity-20261217`).

**Facts read** (each from these compiles; for VIP9000NANODI_PID0X1000003B):

1. **The int16 graph runs on the NN cores.** It holds an NN descriptor and a coefficient stream; no shader.
2. **Descriptor, int16 against uint8** (same model):
   - data types 4 for kernel, input and output (uint8: 0, with zero points);
   - strides in bytes, doubled: in and out x 512, y 2048, the plane's bytes — as boots 4–5 found;
   - zero points and the border 0;
   - the scale a power of two from the fixed points (2^−16: 28 accumulator fraction bits, 12 output);
   - tile width 80 (uint8: 32);
   - word 28 is 0 (uint8: 0x80000000).
   - Set in both: word 0 bit 30, word 18 bit 28, word 19 0x0fffffff, word 27 0x15000. The builder writes none of these and its jobs work.
3. **Biases:** six bytes each after the streams, equal to round(b × 2^(fl_in + fl_w)) + 128 × Σw. All three of the affine's matched (55448372, −91455768, 1342078592). The quantize table calls them i64.
4. **The stream header:**
   - byte 0 is 0x12 (version 1, `bit16`);
   - a run-length size of 4 or 0, and a table;
   - Mesa's symbol map;
   - `avg_bias` 0;
   - per-core sizes in bits, each core's stream 64-byte aligned.
5. **Without run-length coding (size 0)**, each value — the kernel count, then the weights in Mesa's order and blocks of nine — is:
   - its low byte as 8 raw bits;
   - then its high byte (v >> 8) coded exactly as Mesa's byte coder codes a byte (leading 1 implied, sign the free bit or the value's last bit).
   - MIND's encoder reproduced one such ACUITY stream bit for bit (128 bits; weights 32767 and eight −1).
6. **With run-length coding** (size 4, ACUITY's choice for most streams):
   - The values differ: a high byte of 127 is a raw byte, and zero high bytes take the length-1 symbol.
   - MIND does not write this form; partly modelled, not needed.
7. **The −128:** as MIND found on the board, the core subtracts 128 from int16 inputs, and the biases carry 128 × Σw.

**The encoder:** `job::coefficients16` writes the form of fact 5, with run-length size 0. The one-value-a-weight encoder is gone. Host tests:
- a decoder written from Mesa's description reads Mesa's 8-bit stream and the 16-bit stream back, weights and biases;
- the model core reads the 16-bit form, or hangs on it.

**Fifteenth boot** (Orange Pi 4 Pro, warm reboot, the firmware's clocks, not a trial, `npu-job`, polled, MMU off):

- bench f7672a79e (this branch's 702afde38);
- seeded ISO `cfd9d359…`;
- ring through Effector, `ring-15.txt` SHA-256 `459ebab5696a858947109f0b6f8e59f652c4516c667c6c014f25b78d4ac78f50`;
- returned with the MIND agent's `exec reboot`.
- **Lock and restore:**
  - the lock was held 14:55:05–14:58:54 UTC;
  - the original p3, its tail, the GPT and the EFI files were verified, UOVNEXT was clear, and the four services were active;
  - `hwclock` read 17:58:49.47+03:00 against 14:58:49.50 UTC.

**Results** (for this board and configuration only; tests against our own simulation, MC-12.2):

- **16-bit weights 258 and −3** (scale 1/256, int16 data, kernel type 4): both channels exact, 256/256, words 302 315 −59 −59 as predicted.
  - Exact with the builder's descriptor and with ACUITY's extra bits alike, so those bits are not needed.
- **The int16 affine with 16-bit weights:**
  - int16 activations and weights, symmetric (weights at 1.0998/32767), 48-bit biases;
  - four 16×16 jobs of three channels;
  - **3072/3072 equal to the integer simulation, 0 bytes outside the outputs, and 0.00010 from float64** against the declared bound of 0.01;
  - slowest job 1513 µs.
  - That is about 25 times closer than with 8-bit weights (0.00250), and 160 times closer than the all-8-bit job (0.01601).
- **Unchanged:** the 8-bit-weight int16 affine (0.00250), 13 of 13 shapes exact, the forced reset, the client PASS.
- **One oddity:** the first job took 7428 µs from submit to event this time (1.0–1.5 ms before); its outputs were exact.

## Seventeenth boot, 2026-12-19 17:40 UTC: the line, SPI 65, instead of the poll

**Configuration:**
- bench `claude/205-MOB-0023-a733-npu-bench-1219` 110382b03, which merges:
  - 178-KRN-0341 part B at 997d6b738 (init lends SPI 65, and the service's quota holds one endpoint);
  - this branch at 8f69102f0;
  - bench-only lines.
- seeded ISO `dfe226f2…`;
- ring through Effector, SHA-256 `3048c6d785963017f4608bdfffc33b53d7b3b619436e041b6a5b97b92e1b9c3e`;
- returned with the MIND agent's `exec reboot`; p3 restored and verified; lock held 17:38:16–17:42:16 UTC.

**Results** (for this board and configuration only):
- `LINE BOUND`: the service binds SPI 65 to an endpoint of its own and waits on it, in the board check and while serving.
- **Submit to event, the builder's first job 20 times each way:**

  | Wait | Least | Median | Most |
  |---|---|---|---|
  | On the line | 41 µs | 186 µs | 2535 µs |
  | Polled (1 ms sleep) | 1013 µs | 1014 µs | 2439 µs |

- The same jobs' times through the check fell from about 1 ms to tens or hundreds of µs (the 16-bit probe 38 µs; the client's run through `npu.wit` 511 µs).
- The 100 ms deadline reset is kept: the forced hang was reset at 21 ms of its 20 ms deadline, and the job after it was identical.
- **Unchanged:**
  - first job PASS (0.01601);
  - 13 of 13 shapes exact;
  - 16-bit weights 258/−3 exact;
  - int16 affine 0.00250 (8-bit weights) and 0.00010 (16-bit) from float64;
  - client PASS.
- **Boot 16** (17:32 UTC, ring `d833fb30…`) had the same results, polled: the service could not create the endpoint for its line (no endpoint in its quota), and fell back to the poll as designed.

## On the board, 2026-12-30: `main`'s service, its jobs by interrupt and its restarts

The service as it is in `main` since 13f6ae31f, on two images of the day (U: `main` 87ea347ca with the bench's lines; V: the same with 178-KRN-0341's restart). Their rings' hashes and the restarts are in [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md).

- **Five whole checks** (one on U, four on V: the first start, two after restarts and one after a kill), each `FIRST JOB PASS, SHAPES 13/13, TIMEOUT RESET true, AFTER THE RESET true`, all 13 shapes exact, no job writing outside its output.
- **By interrupt:** submit to event with the line, 20 jobs each: least 20–21 µs, median 21–46 µs, most 43–145 µs. Polled at 1 ms: median 1015–1054 µs.
- **The timeout:** a stream that never ends was reset after 20.8 ms, and the job after it gave identical outputs.
- **int16 affine:** 3072 of 3072 exact against the simulation; at most 0.00250 (8-bit weights) and 0.00010 (16-bit) from float64, the bound 0.01.

## The NPU behind its own page tables, 2026-12-30

Plan item 4's last case, and more than a model: the service now runs every job with the core's MMU on.

**What it does** (`a733_npu/src/mmu.rs`, `fe.rs`):
- The service writes the core's page tables into its pool, past the job's 64 KiB: a directory of 256 sections of 16 MiB, then tables of 4096 pages of 4 KiB. `init`'s pool for `a733_npu` grows from 64 to 116 KiB for them (0x1d000; 0x1a000 in the board run below, before the tables were put on multiples of their size).
- A page the core may reach is at its physical address. The first 16 KiB (commands, descriptors, coefficients) are only read; the next 48 KiB (inputs, outputs, the guard) are written too; the page with the flush stream is only read. **Every other entry is absent and marked a fault, the tables' own pages among them.**
- The core's `init` writes the directory's page into the page descriptor register (+0x3b4), turns the MMU on (+0x388 = 0x21), runs vipcore's flush of the translations and requires the core idle. A soft reset turns the MMU off, so `init` follows each.
- **No job starts with the MMU off:** the submit reads +0x388 and refuses (`Unconfined`). A core that does not take the tables, or tables that cannot describe the pool, leave the service `unavailable`.
- A fault keeps its status (+0x384) and address (+0x380), read before the reset.

**Sources:** vipcore's `memory/vip_drv_mmu.c` (SHA-256 `4f6cd970…`), `vip_drv_mmu.h` (`970d1cc4…`), `vip_drv_hardware.c` (`c02d81df…`) and `vip_drv_debug.c` (`825db748…`) at linux-orangepi 3de7a14a, taken under MIT. Linux's etnaviv (v6.12, GPL-2.0) was read, not copied, for one fact that vipcore leaves open: an absent directory entry is written 2 (a fault), where vipcore leaves 0.

**Model tests:**
- `tests/a733_npu_mmu_host.rs` (4 tests) walks every entry of the directory and of each table: what is reached is the pages given, at their own addresses and with their rights, and nothing else, for the board's pool and for pools whose job part or tables cross a section. Pools off a page, above 4 GiB, or that would give the core the tables are refused with nothing written.
- The model core (`tests/a733_npu_model.rs`) translates every byte it reads or writes by those tables, so the board check and the client's jobs run through them there too.
- `tests/a733_npu_fe_host.rs`: `init`'s exact register sequence, no submit with the MMU off, the fault's status and address.

**The tables' place, corrected on 2026-12-30 after that run.** A table takes 16 KiB and first lay on any 4 KiB page. vipcore asks its allocator for `vipdMEMORY_ALIGN_SIZE` only, and nothing we have says whether the core adds an entry's place to the table's address or joins the bits. The board's pool at 0xef300000 cannot tell: its entries lie in the first 8 KiB of their table, where both give the same address. A pool in the upper half of a 16 MiB section would have given a core that joins the bits the wrong entry. The tables now lie on multiples of 16 KiB. The model core joins the bits, and `tests/a733_npu_first_host.rs` runs the whole check with the pool at three such places. 178-DRV-0155's layers of real size found it on the host.

**On the board** (Orange Pi 4 Pro, image AC, bench fc7b06fc9 = this branch at 0f24e9bca with bench-only lines; a warm reboot from Ubuntu, the firmware's clocks, 15:10–15:13 UTC; rings `76df2e48…` and `7eead57d…`):
- **Four whole checks** (the first start, a restart when idle, a restart in the middle of a check, a kill in the middle of a check), each `TEST COMPLETE: FIRST JOB PASS, SHAPES 13/13, CONFINED 3/3, TIMEOUT RESET true, AFTER THE RESET true`. The shapes, addition, fully connected, bands and int16 jobs gave the same exact results as with the MMU off.
- **Three jobs aimed past the core's pages, each stopped by the MMU** in all four checks, with an interrupt, 316–355 µs from the submit to the end of the reset, and nothing changed outside the job's own output region:

  | The job | Status | Address |
  |---|---|---|
  | Output in the page tables (+0x12000) | 2, no page | 0xef312000 |
  | Output over a page only read (+0x3000) | 3, a write violation | 0xef303000 |
  | Input in the page tables (+0x12000) | 2, no page | 0xef312000 |

- **Its cost:** submit to event with the line, 20 jobs each: median 29–30 µs, least 29 µs; without the MMU (images U and V of the same day) median 21–46 µs, least 20–21 µs. About 8 µs a job of this size.
- The pool, the capabilities and the free memory were the same after each restart. The board was back in Ubuntu and restored (p3, GPT and EFI files as before) at 15:14 UTC.

**Again with the tables on multiples of 16 KiB** (image AD, bench 58dd9aabb = this branch at 9693721f2, 178-DRV-0155's layers of real size and bench-only lines; 15:52–15:55 UTC; rings `518ed5b9…` and `3ba93710…`): the same four whole checks, each `TEST COMPLETE` as above, `CONFINED 3/3` among them. The jobs aimed at the tables went to 0xef315000 (status 2), the one over a page only read to 0xef303000 (status 3), each stopped in 310–323 µs. In one check the first job took 223 µs, in the others 41–55 µs. The pool was at 0xef300000 again, so the run says nothing about a pool in the upper half of a section. Restored at 15:56 UTC as before.

**What it does not give.** `a733_npu` holds the core's registers and writes the tables, so it could turn the MMU off or give the core any page: the service stays in the TCB for memory. The tables bound what the core does with a job that is wrong, not what the service may do. Nothing is claimed for another board, or for an attack through the NPU.
