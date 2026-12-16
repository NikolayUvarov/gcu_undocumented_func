# 178-DRV-0154 — the A733's NPU service: front end, page-descriptor MMU, one job, timeout and reset

**Type:** driver (a new ring-3 service) · **Owner:** `DRV` (the A733's Claude session) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md) (init's power, clocks, grants and pool); a board window · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-1.5, MC-5.1, MC-6.1, MC-12.1, MC-12.3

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

- [ ] The model tests above pass. The aarch64 build passes.
- [ ] On the board (MC-12.1): a job completes by interrupt, a forced timeout resets the core, and the next job completes. No late result is accepted.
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
