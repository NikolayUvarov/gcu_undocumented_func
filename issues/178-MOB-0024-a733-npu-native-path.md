# 178-MOB-0024 — A733 NPU: native execution path and reproducible baseline

**Type:** accelerator feasibility and board integration · **Owner:** MOB / Codex, with DRV, KRN and NRL · **Priority:** P1 · **Status:** in progress (2026-12-10: own graphs compiled and CPU/NPU comparison measured on Ubuntu; native path unimplemented) · **Blocked by:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [178-DRV-0139 boundary](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md#proposed-split-for-review-2026-12-13), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md), [NRL graphs](requests-NRL.md#a733-compiled-graphs-2026-12-09) · **Roadmap:** A, G, H / [178](178-models-on-every-accelerator.md), steps 0 and 6 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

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
- [ ] Driver, kernel grants and runtime integration have agreed owners and numbered implementation tasks.
- [ ] A MIND service executes a known graph and matches CPU reference outputs within stated tolerances; timings are for the same graph/input on CPU and NPU.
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
