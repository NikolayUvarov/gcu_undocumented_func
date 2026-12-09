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

## Related

- [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md).
- [550-KRN-0070](../issues-done/550-KRN-0070-bus-mastering-off-until-a-driver-has-the-device.done): bus mastering off until a driver has the device (x86's PCI).
