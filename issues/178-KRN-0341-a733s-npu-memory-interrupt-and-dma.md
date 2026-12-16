# 178-KRN-0341 — A733's NPU: its registers, its interrupt and its DMA, granted safely

**Type:** platform resources, DMA · **Owner:** `KRN`, with `DRV` (the driver's boundary) and MOB / Codex (the board) · **Priority:** P2 · **Status:** open (2026-12-09) · **Blocked by:** [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md); DRV's NPU boundary (`issues/requests-DRV.md`) · **Roadmap:** A and G / [178](178-models-on-every-accelerator.md) · **Constitution:** MC-1.5, MC-5.1, MC-12.3, MC-12.4

## Problem

MOB's request of 2026-12-09, for [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md).

- **The device.** The NPU's registers are at 0x03600000 (0x1000), its interrupt is SPI 65, and it has its own resets, clocks and power domain.
- **Its DMA is not isolated.** The SoC's `allwinner,iommu-v20` is not shown to isolate it: the NPU's node has no `iommus`. Linux allocates the NPU's pool above 4 GiB.
- **The consequence.** A driver given the device can make it read or write any memory, unless the kernel bounds what it reaches.

## Plan

1. **Decide the DMA contract with DRV,** and state it in `docs/profile` either way:
   - (a) the IOMMU isolates the NPU, shown on the board: its driver joins the TCB as the IOMMU's;
   - (b) no isolation, so the NPU is a bus master the TCB trusts.

   With (b), the driver's grant is a bounded pool the kernel owns, and the grant says so.
2. **The grants.** The registers as device memory, SPI 65 as a capability, and the pool, all through the existing grant path. A new grant kind is a versioned ABI change, a KRN task of its own.
3. **Cache ownership and cleanup.** Who cleans or invalidates the pool around a job, and what is freed when the driver ends.
4. **SD and GMAC** use the same path; their grants are listed here when MOB's board tasks need them.

## Acceptance criteria

- [ ] The DMA contract is decided and written in `docs/profile`, with the TCB it adds; no isolation is claimed without a test on the board.
- [ ] The NPU's driver receives only its registers, its interrupt and its pool; a test shows a grant outside them refused.
- [ ] The pool is reclaimed when the driver ends (a test on the board).

## Progress

**2026-12-16, MOB's board runs** (`KRN/2026-12-16T1108Z-MOB-…` and `KRN/2026-12-16T1145Z-MOB-…`):

- **Part A**, init's power-on list with `npu-identity` (b36eef0a4), on the window image d21bbb077, 10:37–10:49 UTC:
  - every masked write read back as listed;
  - the identity read was model 0x9000, revision 0x9202, customer 0x1000003b, product 0x05090009, the same as Linux's;
  - init then stopped the NPU.
  - The record, with the cable log's SHA-256, is on `claude/178-DRV-0154-a733-npu-first-job` (a55242c9d).
- **Part B**, init's grants to `a733_npu` with `npu-job`, on the bench branch at 1b82ded1d, de68d0af5 and 823e40e05.
  - **Reviewed by KRN and accepted in shape. Delegated to MOB**, as 205-KRN-0352 was; MOB makes it and lands it with the service.
  - **Its DMA contract is (b) of the plan:** a bounded pool of 20 KiB below 4 GiB that the kernel owns. The NPU runs with its MMU off, so the addresses in its command stream are physical, and `a733_npu` can make the NPU reach any memory. With `npu-job`, `a733_npu` is therefore in the TCB for memory, and `docs/profile` says so in the same commit; no isolation is claimed.
  - **SPI 65 cannot be lent yet:** a node's line above SPI 15 is [205-KRN-0398](205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.md). Until then the service polls, and init lends no line.
- **The first job** ran on the board, polled, at 11:41 UTC on 823e40e05:
  - it reached its event within 2.4 ms;
  - a command stream that does not end was reset at its 20 ms deadline;
  - its outputs fail the 8-bit bounds (178-DRV-0154).

## Related

- [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md).
- [550-KRN-0070](../issues-done/550-KRN-0070-bus-mastering-off-until-a-driver-has-the-device.done): bus mastering off until a driver has the device (x86's PCI).
