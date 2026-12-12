# 178-DRV-0139 — the A733's VIPLite NPU as an accelerator behind 178's interface

**Type:** driver (a new NPU service) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P1 (feasibility first) · **Status:** open (2026-12-11) · **Blocked by:** — · **Main task:** [178](178-models-on-every-accelerator.md) step 3 · **Roadmap:** A, G, H · **Constitution:** MC-1.5, MC-5.1, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request "A733 NPU driver boundary" (2026-12-09 and 12-10, `issues/requests-DRV.md`), for [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md). The Orange Pi 4 Pro's VIPLite NPU (MMIO 0x03600000, SPI 65 through wakeupgen, its own power, clock and reset) ran three vendor graph jobs under Ubuntu. The installed runtime depends on Linux ioctls and pthreads. The vendor's compiler emits NBG format 0x00020000, which the public MIT TIM-VX parser 1.1.2 refuses. So no portable runtime can be assumed from the Linux run.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- **The boundary first,** written into this issue before code: which part is the device driver (a ring-3 service with the NPU's range, a bounded command queue, reset and cancellation, and the clock and power steps init does) and which is the runtime (graph loading, NBG 2.0).
- **The interface** is 178's common accelerator interface: the `accel.wit` draft of 178-DRV-0128 (`KRN/2026-12-02T1424Z-DRV-…`), versioned by KRN. The NPU does not get an interface of its own.
- **A documented NBG 2.0 loader,** or compiler output this hardware takes, with its source and licence recorded. Never bypass the format check.
- Grants and init's side with KRN; golden graphs with NRL.

## Acceptance criteria

- [ ] The boundary and the loader's source written here, agreed with KRN and NRL.
- [ ] On the board (MC-12.1): a graph runs natively through the interface, and its output matches NRL's golden output. Cancellation and reset are shown, and the queue is bounded.
- [ ] No support is claimed before both.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.
