# 178-DRV-0139 — the A733's VIPLite NPU as an accelerator behind 178's interface

**Type:** driver (a new NPU service) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P1 (feasibility first) · **Status:** in progress (2026-12-13, service boundary proposed for review) · **Blocked by:** [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md), [NRL agreement](requests-NRL.md#a733-compiled-graphs-2026-12-09), NBG 2.0 loader · **Main task:** [178](178-models-on-every-accelerator.md) step 3 · **Roadmap:** A, G, H · **Constitution:** MC-1.5, MC-5.1, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request "A733 NPU driver boundary" (2026-12-09 and 12-10, `issues/requests-DRV.md`), for [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md). The Orange Pi 4 Pro's VIPLite NPU (MMIO 0x03600000, SPI 65 through wakeupgen, its own power, clock and reset) ran three vendor graph jobs under Ubuntu. The installed runtime depends on Linux ioctls and pthreads. The vendor's compiler emits NBG format 0x00020000, which the public MIT TIM-VX parser 1.1.2 refuses. So no portable runtime can be assumed from the Linux run.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- **The boundary first,** written into this issue before code: which part is the device driver (a ring-3 service with the NPU's range, a bounded command queue, reset and cancellation, and the clock and power steps init does) and which is the runtime (graph loading, NBG 2.0).
- **The interface** is 178's common accelerator interface: the `accel.wit` draft of 178-DRV-0128 (`KRN/2026-12-02T1424Z-DRV-…`), versioned by KRN. The NPU does not get an interface of its own.
- **A documented NBG 2.0 loader,** or compiler output this hardware takes, with its source and licence recorded. Never bypass the format check.
- Grants and init's side with KRN; golden graphs with NRL.

## Proposed split for review, 2026-12-13

This is a design for the first board trial. No device grants, IDL or
native NPU claims follow from the Ubuntu results.

1. **KRN and init.** Match the exact board and enabled NPU tuple. Keep power,
   reset and clock controls with init. Lend the service only device memory
   at 0x03600000 for 0x1000 bytes, completion via SPI 65 after routing is
   established, and a bounded private DMA pool. Require an explicit cache
   policy and checked device addresses for every page, including the end of
   each range above 4 GiB. Reject unrepresentable ranges without truncation.
   Until isolation is demonstrated, treat the bus master and service as
   trusted. A bounded allocation alone does not constrain the device.
2. **DRV service.** One authorized runtime, one submitted job, no waiting
   list in the first implementation. Refuse a second job as busy. Accept
   only device-specific objects validated by a reviewed loader. Recheck
   each buffer handle, offset, length, direction, alignment and budget.
   Generate references into the service pool. Reject raw addresses and
   unvalidated command streams. Clean input and command ranges before
   submission, invalidate outputs after completion on cached mappings.
   Order uncached accesses as the device requires. No Linux ioctl interface.
3. **Recovery.** Use a monotonic deadline and a generation per submission.
   On cancellation, client exit, timeout or fault, stop admission and
   request quiescence or reset with a second deadline. Invalidate outstanding
   handles and discard stale completions. Only reuse or release pages after
   confirmed DMA stop and cleanup. Otherwise quarantine the pool, leave the
   device unavailable and report the reason. Exercise each failure on a
   model before the board run.
4. **NRL runtime.** Validate target, format, tensor shapes and sizes, layout,
   precision, quantization, operators and hashes before any submission.
   Use task 178's shared accelerator contract when KRN versions it.
   The [draft](178-DRV-0128-the-ryzens-gpu-runs-a-compute-kernel.md) assumes client-local addressing.
   Without isolation, do not advertise multiple independent device clients.
   Select CPU explicitly for unsupported cases, and record the backend,
   preparation, copies, execution and end-to-end time separately.
5. **First comparison.** Use the fixed affine transform from
   [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), 1024 points with
   FP16 graph I/O, float64 CPU reference, all values finite and maximum
   absolute error at most 0.01. Freeze graph, input and output hashes.
   A CPU fallback cannot pass a hardware test. Then repeat after a forced
   timeout and reset, with no late result accepted.

**Loader dependency.** The [pinned public TIM-VX parser](https://github.com/VeriSilicon/TIM-VX/tree/702715d714277376d7ff466b7b72833ff57564c1/include/tim/utils/nbg_parser)
accepts through 0x00010014. The tested ACUITY output for
`VIP9000NANODI_PID0X1000003B` declares 0x00020000. All three graphs
were refused. A documented, licensable decoder plus device runtime, or a
verified alternative compiler target and compatible runtime, is required.
The public parser alone cannot submit work. Keep vendor artifacts private.

## Acceptance criteria

- [ ] The boundary and the loader's source written here, agreed with KRN and NRL.
- [ ] On the board (MC-12.1): a graph runs natively through the interface, and its output matches NRL's golden output. Cancellation and reset are shown, and the queue is bounded.
- [ ] No support is claimed before both.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
