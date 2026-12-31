# 178-MOB-0024 — A733 NPU: native execution path and reproducible baseline

**Type:** accelerator feasibility and board integration · **Owner:** MOB / Codex, with DRV, KRN and NRL · **Priority:** P1 · **Status:** in progress (2026-12-16: path decided, the open stack without NBG; Linux identity reference read; native first contact built, board run waits for a hardware window) · **Blocked by:** a hardware window on the board (reserved for the Linux demonstration, `ALL/2026-12-14T2124Z-HUMAN-…`), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md), [178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done), [178-DRV-0155](../issues-done/178-DRV-0155-the-a733s-npu-job-builder.done), [NRL graphs](requests-NRL.md#a733-compiled-graphs-2026-12-09) · **Roadmap:** A, G, H / [178](178-models-on-every-accelerator.md), steps 0 and 6 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

## Problem

The board's VIPLite NPU executes the vendor graph under Ubuntu, but no MIND driver/runtime exists. The current sample has no golden outputs. Linux userspace libraries use ioctl/pthread APIs; the compiler, graph format, runtime source/license availability and DMA isolation have not been established. A 2.9 ms vendor graph run does not predict performance or correctness of MIND's models.

## Plan

1. Retain the successful Linux baseline, versions and model/input hashes; inspect the public vendor OS-port interface without importing proprietary binaries.
2. Identify a reproducible, legally usable compiler/runtime path and a small redistributable graph with CPU golden outputs and explicit numeric tolerances. Record unsupported operators and quantization rules; source availability is a decision criterion, not an assumed fact.
3. Agree the DRV service boundary, KRN device/DMA grants and NRL/APP compiled-graph contract. Only owners number their implementation tasks. Review the NPU MMU and any SoC IOMMU path before claiming isolation.
4. After the MIND platform works, implement through those tasks: clocks/reset/power, bounded device memory, 64-bit addresses, cache maintenance, job completion, timeout/reset/cancellation and CPU fallback. The adapter must not expose arbitrary Linux ioctls to applications.
5. Measure correctness, latency, resource use and failure recovery on the exact board configuration. Integrate with task 178's accelerator interface instead of inventing an unrelated public ABI.

## Acceptance criteria

- [x] Ubuntu NPU hardware execution captured: exit zero, three IRQ completions, per-run times and explicit absence of a golden check.
- [x] Compiler/graph/runtime versions and licensing/source dependencies resolved or a concrete blocking dependency documented; no restricted binaries committed or put in published images.
- [x] A path whose source MIND may carry chosen, with evidence (2026-12-16, below).
- [ ] Driver, kernel grants and runtime integration have agreed owners and numbered implementation tasks. DRV: 178-DRV-0154 and 0155. KRN: 178-KRN-0341, its delegation for init's part asked. NRL: open.
- [x] MIND powers, clocks and resets the NPU and reads its identity on the board, matching the Linux reference below. Seen 2026-12-16 after a warm reboot with the firmware's clocks ([178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md#on-the-board-2026-12-16-inits-steps-and-the-identity-read)).
- [x] A MIND service executes a known graph and matches CPU reference outputs within stated tolerances; timings are for the same graph/input on CPU and NPU. Met in the 8-bit form, on the Orange Pi 4 Pro only, on 2026-12-16 (fifth run, [178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done#fifth-boot-2026-12-16-1332-utc-with-whole-planes-in-the-y-strides-the-affine-job-meets-its-bounds)): the fixed affine job, within the predeclared bounds 0.0235 and 0.039, 1.02 ms on the NPU and 1.99 ms on the CPU (soft float). The FP16 target stays open.
- [ ] Device memory isolation, bounds, cache/address-width handling and cancellation/reset tested; failure logs identify CPU fallback and resource reclamation.
- [ ] Profile states supported operators/precisions, firmware/compiler TCB, tested board and remaining limitations. Ubuntu baseline alone cannot close this task.

## Related

[Audit and evidence](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md), [178](178-models-on-every-accelerator.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Ubuntu compiler and paired baseline — 2026-12-10

The maintainer's downloaded `docker_images_v2.0.x.zip` contains SDK
`ubuntu-npu_v2.0.10.2.tar.zip`; its MD5 matches the vendor sidecar
`170bb054e5fc78cb70d91dd6a2fc9397`, SHA-256
`c804d08e6499883b51b32443c7e470fbf03eb894e08946e7326fcca0c628f5f8`.
ACUITY 6.30.22 and Vivante IDE 5.11.0 compiled three own ONNX 1x1-convolution
graphs for `VIP9000NANODI_PID0X1000003B` using `--dtype float` (FP16 graph I/O).
Some SDK calls exited zero without a binary: the completed outputs were
checked for existence, hashed and tested on the board. The SDK/headers and
binaries stay outside this repository; redistribution rights remain unresolved.

On Ubuntu 1.0.6 / Linux 5.15.147-sun60iw2, VIPLite
2.0.3.2-AW-2024-08-30 executed the fixed 3x3 affine transform of fish mesh
coordinates. Every output was compared to a float64 CPU reference; the maximum
NPU absolute error was 0.002222, below the predeclared 0.01 threshold.
The helper refuses unsupported shapes/quantization and has no CPU fallback.

The paired run pinned CPU 6 (A76), one OpenBLAS thread, stopped the renderer,
and took 200 samples after 16 warm-ups with changing inputs and alternating
implementation order. Median milliseconds for 1024 / 8192 / 32768 points:

- Fused C: 0.0195 / 0.0698 / 0.1675.
- NumPy: 0.0330 / 0.2183 / 0.8195.
- NPU including packing, cache maintenance, submit/wait and unpacking:
  0.1753 / 1.1291 / 4.2487; submit/wait alone 0.1310 / 0.8707 / 3.0532.

Keep this aquarium transform on CPU. This is a fixed-weight geometry
microbenchmark, not a whole-frame speed result, changing-pose graph, NRL
model benchmark, or native MIND NPU implementation. Graph setup (3.5–3.6 ms)
is separate. Source, commands and raw evidence are in the sibling
`ascii-aquarium/tests/README-affine.md` and `ascii-aquarium/evidence/`;
private graph/input copies are in `D:/MindCoreItems/aquarium-npu-20261210/`.
The native acceptance criteria above remain open.

The downloaded ACUITY package's `LICENSE` identifies a binary-only package
and a Vivante EULA granting use subject to its terms; it is not an open-source
compiler licence. `cmdtools/LICENSE.txt` contains Apache-2.0 and several
component notices, which do not by themselves establish rights for every
runtime binary or generated artifact. A hashed inventory is saved with the
private benchmark evidence. Native runtime source/redistribution remains an
explicit dependency; the successful private Ubuntu run does not resolve it.

### Concrete native-runtime format gap

VeriSilicon's public TIM-VX at
`702715d714277376d7ff466b7b72833ff57564c1` publishes MIT-licensed
[NBG format declarations and parser](https://github.com/VeriSilicon/TIM-VX/tree/702715d714277376d7ff466b7b72833ff57564c1/include/tim/utils/nbg_parser).
Its parser 1.1.2 accepts format through `0x00010014`. A temporary host build
of that unmodified parser refused all three of our hardware-tested graphs:
these declare format `0x00020000`, and init returned -1 with the format-update
diagnostic. No version byte was patched and no vendor binary was reverse
engineered. Private result: `public-nbg-parser-result.json` beside the graphs.

The public TIM-VX `src/tim/lite/{execution,handle}.cc` still calls external
`vip_*` functions, so its wrapper alone does not replace VIPLite. The vendor
kernel's `vip2/` OS-port and hardware sources are publicly listed; the installed
module declares Dual MIT/GPL, module version 1.13.0, and kernel log version
2.0.3.0-AW-2024-05-29. The tested userspace runtime identifies itself as
2.0.3.2-AW-2024-08-30. These are distinct version records.

Before native execution, DRV/NRL need a documented NBG 2.0 loader/runtime path
or a compiler output format the available open runtime can consume for the
same A733 target. An old parser's version check must not be bypassed. This is
a concrete dependency, separate from MIND boot and DMA/interrupt support.

## Path decision, 2026-12-16

**Decision: the open stack, with no NBG.** Two parts:

- **The device side** comes from VeriSilicon's own vipcore v2 kernel sources, used under their MIT licence. That covers hardware states, the page-descriptor MMU, the front end's WAIT/LINK ring, completion, cancellation and reset.
- **The jobs** come from Mesa's MIT etnaviv ML code, ported for the operations we need. That covers the NN v8 descriptors and the coefficient encoding.

The vendor's NBG runtime is not used on MIND. Owners: DRV for [178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done) (the service) and [178-DRV-0155](../issues-done/178-DRV-0155-the-a733s-npu-job-builder.done) (the job builder), KRN for init's part ([178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md)).

| Candidate | Source we may carry | Evidence | Size | Risk | Decision |
|---|---|---|---|---|---|
| (a) VIPLite: kernel part | Yes. 65 of the 67 C files in `vip2/` carry VeriSilicon's dual MIT/GPL notice (MIT chosen). The two Allwinner platform files are GPL-2.0: register facts only. | [linux-orangepi `3de7a14a`](https://github.com/orangepi-xunlong/linux-orangepi/tree/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/npu/aw_nna_vip/vip2); `modinfo`: Dual MIT/GPL | About 10k lines of C (hardware, MMU, tasks, power). The MIND subset for one core and one job: about 2k lines of Rust | Medium. This core uses the page-descriptor MMU (`mmu_pd_mode=1` in its database row), which no open driver has exercised | **Taken**, for 178-DRV-0154 |
| (a) VIPLite: user part (NBG) | No | `libNBGlinker.so`, `libVIPhal.so`: Linux ELF objects that call `ioctl` and pthreads, so MIND cannot load them at all. The published VIPLite headers (`vip_lite.h`, `nbg_fmt_v2.h`) are marked confidential. ACUITY's EULA restricts reverse engineering. TIM-VX's MIT parser stops at 0x00010014 ([`702715d`](https://github.com/VeriSilicon/TIM-VX/blob/702715d714277376d7ff466b7b72833ff57564c1/include/tim/utils/nbg_parser/nbg_parser_impl.h), still main's head). NXP's and Amlogic's forks stop there too. | — | Not viable: no carriable source and no runtime MIND can execute | **Rejected.** Kept only as the private Linux baseline |
| (b) Mesa etnaviv ML (Teflon) | Yes, MIT (`SPDX-License-Identifier: MIT`) | Mesa main [`5ebfd870`](https://gitlab.freedesktop.org/mesa/mesa/-/blob/5ebfd870b9c3fd5b1abe573ad9e7e99df1d08346/src/etnaviv/hwdb/allwinner/gc_feature_database.h) has this core's row (`vip9000nano-di+`: model 0x9000, rev 0x9202, product 0x5090009, ECO 0x8000000, customer 0x1000003b). That row came from VeriSilicon's database and has never been tested on this core. The NN v8 format runs MobileNetV1 bit-exact on the T527's VIP9000 (BayLibre, Mesa !45078, !46507) | `etnaviv_ml.c` (1142 lines), `_nn.c` (1347), `_nn_v8.c` (814): 3.3k lines of C. The subset for a 1x1 convolution: about 1.2k lines of Rust | High-medium. See below | **Taken**, for 178-DRV-0155 |
| (c) Command streams from public documents, or a documented NBG loader | — | VeriSilicon publishes no front-end, NN or TP manual. No public loader takes 0x00020000. | — | — | **Collapses into (b).** Mesa's MIT, reverse-engineered formats are the only public description |

**What is not yet established for (b):**

- **No TP engine.** The A733's core has no TP engine (`tp_core_count` 0). Mesa uses TP jobs for NHWC/NCHW transposes, padding and reshuffles. The first job avoids them by keeping its tensors planar.
- **Possible descriptor differences.** This core has features the T527's lacks: `NN_CMD_SUPPORT_SLICE`, `MMU_PAGE_DESCRIPTOR` and a stream processor. Whether its NN descriptor differs from Mesa's v8 is not known.
- **No FP16.** Mesa programs only 8-bit tensors: its NN descriptor knows UINT8 (2) and INT8 (0). The hardware advertises `NN_FP16_ALU` and `NN_FLOAT32_IO`, but no open source encodes them.

**What changes in the first comparison.** The predeclared FP16 criterion stays as it is: 1024 points, FP16 I/O, float64 reference, error ≤ 0.01. The open path cannot meet it until FP16 is programmable. The first open job is therefore a separate, labelled test: the same affine transform as a 1x1 convolution over a planar 3x32x32 tensor, quantized to 8 bits per tensor. Passing it does not pass the FP16 criterion.

**Its tolerance, derived before any run** on 2026-12-16 from the private 1024-point input of 2026-12-10. The input's SHA-256 is `points.npy` in `D:/MindCoreItems/aquarium-npu-20261210/1024/`.

| Tensor | Step | Range |
|---|---|---|
| Input | 0.00640 | −1.1315 to 0.4992 |
| Weights | 0.00545 | — |
| Output | 0.02350 | 0 to 5.3185, as Mesa's ranges always include 0 |

- **Simulated error.** Exact integer arithmetic with these steps and the bias as int32 gives a maximum absolute error of 0.0147 against the float64 reference. So 8 bits cannot meet 0.01 on this data.
- **Three output tensors** (one per coordinate) give 0.0041, 0.0046 and 0.0126. They would not meet it either.
- **The 8-bit test passes when:**
  - every output is within one output step of that integer simulation;
  - every output is within 0.039 of float64 (0.0147 plus one step);
  - all outputs are finite. The Ubuntu ACUITY/VIPLite run remains the private Linux reference for timings.

### Linux identity reference, 2026-12-16

Read on the board in Ubuntu 1.0.6 (Linux 5.15.147-sun60iw2, boot `3c75d732`, NVMe root, no microSD). vipcore had probed with `power-domains` off in its own power management, so its clocks and resets stayed on. `pd_npu` reported on. The reads were read-only through `/dev/mem`, and register 0x10, the read-to-clear interrupt acknowledge, was not read.

| Register | Value |
|---|---|
| Model +0x20 | 0x00009000 |
| Revision +0x24 | 0x00009202 |
| Date +0x28 | 0x20230518 |
| Time +0x2c | 0x18222200 |
| Customer (the vendor's "PID") +0x30 | 0x1000003b |
| Product +0xa8 | 0x05090009 |
| ECO +0xe8 | 0x08000000 |
| Clock control +0x00 | 0x00040100 |
| Feature words +0x1c, +0x34, +0x74, +0x84, +0x88, +0x94, +0xa0, +0xdc, +0xe0 | 0 (this generation describes itself through the database row) |

vipcore's `debugfs/viplite/vip_info` agrees: `pid=0x1000003b, date=0x20230518, ver1=0x9000, ver2=0x9202`. The clock and power state was:

- **PCK-600 domain 4:** policy and status 0x8 (on). Its delays were 0x1f1f1f, 0x1f1f, 0x08080808, 0x808 and 0x8.
- **CCU:**
  - PLL_NPU 0xf9105300 (1008 MHz), NPU clock 0x80000000, NPU bus and resets 0x000f0001;
  - AHB gates 0xb10103f1 (bit 6 set) and MBUS gates 0xf0054803 (bit 18 set);
  - PLL-PERI0 at +0xa0: 0xff126310 (2400 MHz, 480 MHz output). The GIC clock runs from that output (+0x560 = 0x83000000).
- **R_CCU:** the R_PPU gate +0x1ac = 1.

The values match Mesa's and vipcore's database rows for this core. They are this board's Linux values only (MC-12.1). MIND's own read is the open criterion above.

### Native first contact: built, not yet run on the board

`claude/178-KRN-0341-a733-npu-identity` (b36eef0a4). init binds the exact tuple and, only with `npu-identity` in `link.conf`, does the following:

1. powers domain 4;
2. releases the AHB, AXI and core resets;
3. clocks the NPU at 120 MHz from pll-peri0-480m (below the lowest operating point, since nothing sets its supply yet);
4. reads the five identity words through its page;
5. stops it again.

The steps are listed in `common/a733_npu.rs` and tested on a register model in `tests/a733_npu_host.rs`. The binding was also checked offline against the board's private Linux tree and its ESP tree (`BOARD.DTB` 360316301b5a…), and binds both.

The board run waits for two things: a hardware window, since the board is reserved for the Linux demonstration, and the operator's cardless one-shot selector (`UOVNEXT.BIN` on the ESP). The SD wrapper of trials 11–15 is no longer on the board. This is an observation, not a measured result.

### First native job, 2026-12-16: it ran, its outputs fail

[178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done#on-the-board-2026-12-16-the-first-job-ran-natively-its-outputs-fail-the-8-bit-bounds) has the details. In short:

- MIND submitted its own NN job on the A733's NPU after a warm reboot with the firmware's clocks (seeded image `cee5cf18…`, bench 823e40e05).
- The job reached its event within 2.4 ms. The CPU's soft-float transform of the same input took 1.9 ms.
- A forced timeout was reset, and the job ran again with identical outputs.
- The outputs fail the predeclared 8-bit bounds: the maximum error against the simulation is 5.99, against 0.0235. The cause is open.

The acceptance criterion "a MIND service executes a known graph and matches CPU reference outputs" stays unmet.

A third, agreed boot (12:11 UTC, bench 6c9382209) showed, for this board and build only, that this core reads and writes the job's tensors in 128-byte rows, with channel 0 at bytes 0–31 and channel 1 at bytes 32–63 of each row, not in planes. Its saturation matches the simulation (0 and 255). Mesa's v8 descriptor does not describe that layout on this core. Details: [178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done#third-boot-2026-12-16-1211-utc-the-probes-and-the-layout-this-core-uses).

**A fourth, agreed boot (13:16 UTC, bench c1eb81baa)** changed one descriptor field per job. It showed, for this board and build only:

- The two "y stride" fields carry the distance between channels in bytes, and the x strides are the row pitches.
- With Mesa's values (32 and 32 for a 32×32 image), each channel starts one row after the previous one, and the channels overwrite one another.

**Untested:** y strides equal to one plane (1024 bytes) should give separate planes. That needs a fifth boot.

**Sources:**

- The fully open sources did not settle this.
- Nor did the ACUITY graph of our model, read for facts only under the maintainer's word of 2026-12-16: it runs on the shader cores and has no NN descriptor.

Details: [178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done#fourth-boot-2026-12-16-1316-utc-the-layout-experiments).

**The fifth, agreed boot (13:32 UTC, bench b5ec88d7c)** set both y strides to one plane (1024 bytes). The affine job's outputs then equalled the integer simulation byte for byte. Against float64 they were within 0.01601, inside the predeclared bounds 0.0235 and 0.039. This held with tile height 4 or 1, and with 2048. The job took 1.02 ms on the NPU (submit to event, polled) and 1.99 ms for the CPU's soft-float transform of the same input.

This is evidence for this board, configuration and job only (MC-12.1, 12.2). The job builder now writes these strides (178-DRV-0155).

**Still open:**

- the FP16 target;
- completion by interrupt, as SPI 65 is not lent (178-KRN-0341);
- isolation through the NPU's MMU;
- the profile entry.

### Precision beyond 8 bits, 2026-12-16: what open sources say, and a plan (no board run)

**What the open sources say** (Mesa 5ebfd870 and main, its hwdb `gc_feature_database.h`, vipcore 2.0 MIT, the etnaviv kernel driver):

- **Mesa's NN descriptor.**
  - Its kernel, input and output data types are 3-bit fields.
  - Mesa writes only INT8 (0) and notes UINT8 (2).
  - It has no 16-bit or floating-point NN encoding, and no coefficient stream for 16-bit weights.
  - vipcore and the etnaviv kernel driver encode no NN job at all.
- **The hwdb row for customer 0x1000003b:**

  | Field | Value |
  |---|---|
  | `NNCoreCount_INT8` | 8 |
  | `NNCoreCount_INT16` | 8 |
  | `NNCoreCount_FLOAT16` | 0 |
  | `NNCoreCount_BFLOAT` | 0 |
  | `NN_INT16_ALU` | 1 |
  | `NN_FP16_ALU` | 1 |
  | `NNFP16_XYDP_X`, `NNFP16_XYDP_Y`, `NNFP16_ZDP` | 1 |

- **My reading, not a test:**
  - The NN cores have 16-bit integer convolution paths.
  - Half-float convolution on the NN cores is not listed; the FP16 features are of an ALU and its dot products, not of the NN cores.
  - This fits the step-2 fact that ACUITY ran our FP16 graph of 2026-12-10 on the shader cores (178-DRV-0154).
- **So no open source names how to ask this core for int16 or FP16 convolutions.**

**What ≤ 0.01 would take, by arithmetic on the job of 2026-12-10:**

- The outputs span 5.99, so one 8-bit output step is 0.0235. Rounding the output alone can then reach 0.0118. One 8-bit job cannot meet 0.01.
- **With 16-bit activations:**
  - the input and output steps fall below 1e-4;
  - 8-bit per-tensor weights add at most 3 × 0.0027 × 1.13 ≈ 0.0092, worst case;
  - 16-bit weights would make that negligible.
- **With only the 8-bit fields known today:**
  - one job per output channel (per-channel weight steps, at most 0.0022);
  - output windows (several jobs with shifted biases and a 0.004 output step);
  - this still leaves a worst case near 0.013: weights 0.0075, the 8-bit input 0.0038, rounding 0.002.
  - Splitting each input into high and low bytes (twice the jobs) would cut the input term. Measuring is the only way to know where the bound falls.

**Plan, in order (each step to be agreed):**

1. **8-bit, with known fields only.** The windowed, per-channel affine job on the board, its worst error against float64 reported. It needs no new encoding, only more jobs per run. It may come close to 0.01 but cannot be promised.
2. **FP16 on the shader cores.**
   - An open-source study first: Mesa's etnaviv compute path (the `CL_*` states, `PS_INST_ADDR`, uniforms at `SH_HALTI5_UNIFORMS`, all in Mesa's headers) and its NIR compiler for the Vivante ISA.
   - From that, a sized plan for a single FP16 kernel of the affine transform.
   - This is the path that matches the target as written (FP16 inputs and outputs).
3. **int16 on the NN cores.**
   - The type field's values for int16 and the 16-bit weight stream would have to be found by experiments on the board, as the strides were.
   - Unlike the strides, these values are not named in any open source. This step therefore needs the coordinator's and the maintainer's word before it starts.

The FP16 target stays open; nothing above has been run.

**int16 on the NN cores, a first probe (seventh run, 2026-12-16):**

- I set the data type fields, which Mesa names but uses only at 0 and 2, to each other value in turn.
- With 4, and the strides doubled to bytes, one channel of a 1×1 identity came back as exact int16 values.
- The second channel, the 16-bit weight and bias encoding, and the precision are still open.
- This is one probe on one board (178-DRV-0154). The ≤ 0.01 FP16 target stays open.
- FP16 on the shader cores waits for the maintainer's word.

**FP16, 2026-12-16:** the target (FP16 I/O, at most 0.01 against float64) was met on the NPU's shader cores by 178-DRV-0158 (the shader agent's track). The affine job came out within 0.00209 of float64. That is evidence for that board and its configuration only; the record is in 178-DRV-0158. The NN cores have no half-float convolutions (the hwdb row).
