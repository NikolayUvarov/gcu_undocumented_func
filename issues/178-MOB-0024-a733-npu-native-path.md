# 178-MOB-0024 — A733 NPU: native execution path and reproducible baseline

**Type:** accelerator feasibility and board integration · **Owner:** MOB / Codex, with DRV, KRN and NRL · **Priority:** P1 · **Status:** in progress (2026-12-09: three Ubuntu inferences, native path unimplemented) · **Blocked by:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [DRV boundary](requests-DRV.md#a733-npu-driver-boundary-2026-12-09), [KRN resources](requests-KRN.md#a733-platform-resources-2026-12-09), [NRL graphs](requests-NRL.md#a733-compiled-graphs-2026-12-09) · **Roadmap:** A, G, H / [178](178-models-on-every-accelerator.md), steps 0 and 6 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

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
- [ ] Compiler/graph/runtime versions and licensing/source dependencies resolved or a concrete blocking dependency documented; no restricted binaries committed or put in published images.
- [ ] Driver, kernel grants and runtime integration have agreed owners and numbered implementation tasks.
- [ ] A MIND service executes a known graph and matches CPU reference outputs within stated tolerances; timings are for the same graph/input on CPU and NPU.
- [ ] Device memory isolation, bounds, cache/address-width handling and cancellation/reset tested; failure logs identify CPU fallback and resource reclamation.
- [ ] Profile states supported operators/precisions, firmware/compiler TCB, tested board and remaining limitations. Ubuntu baseline alone cannot close this task.

## Related

[Audit and evidence](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md), [178](178-models-on-every-accelerator.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
