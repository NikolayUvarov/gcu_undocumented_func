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

## Progress, 2026-12-16: init's power, resets and clocks, and the identity read

MOB/DRV made this under the delegation of `MOB/2026-12-09T1801Z-KRN-PRT-…` and asked KRN to confirm it (`KRN/2026-12-16T0422Z-MOB-a733-npu-power-clocks-resets-and-identity-in-init.md`). The branch is `claude/178-KRN-0341-a733-npu-identity`.

**The binding.** `common/a733_npu.rs` binds the exact tuple: `allwinner,npu` at 0x03600000/0x1000 with SPI 65, the CCU's five clocks and three resets by index, PCK-600 domain 4, and its R_CCU clock.

**init's steps,** each a masked NODE_UPDATE with its readback checked:

1. R_CCU +0x1ac bit 0 (R_PPU gate).
2. The PPU's delays at PCK +0x4170, +0x4174, +0x4c00, +0x4c04 and +0x4c10.
3. Policy at PCK +0x4000 to 0x8, then status at +0x4008 polled up to 10 times 1 ms.
4. CCU +0xb04: bits 18, 17 and 16, in that order (resets AHB, AXI and core released).
5. CCU +0xb00: mux 3 (pll-peri0-480m), M 3, gate off.
6. CCU +0xb04 bit 0 (bus gate).
7. CCU +0xb00 bit 31 (module gate).

Before any write, PLL-PERI0 (+0xa0) must show enable, lock and outputs. The NPU's AHB (+0x5c0 bit 6) and MBUS (+0x5e0 bit 18) gates must already be on: they are keyed and init does not write them. A failed step undoes everything: clocks off, resets held, domain off.

**The identity read.** Through the page, held for that moment, init reads model, revision, customer, product and ECO, compares them with the Linux reference in 178-MOB-0024, logs them, and then stops the NPU. It runs only with `npu-identity` in `link.conf`.

**Evidence so far.** Host tests on a register model, and the binding checked offline against the board's two private trees. No board run yet.

**What the grants will be** (plan item 2, unchanged): the 0x1000 page as device memory, SPI 65 as the node's line, and a bounded pool for the ring, the MMU tables, descriptors and tensors.
