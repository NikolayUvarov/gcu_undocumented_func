# 100004-KRN-0379 — The H5's eMMC in init: a read-only second instance of `sunxi_mmc`, in no disk list

**Type:** `init`, `common/abi.rs`'s instances · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13) · **Priority:** P2 · **Status:** open · **Blocked by:** the driver's eMMC part (100004-MOB-0005) · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-3.1, MC-4.11, MC-12.1

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T0959Z-MOB-the-h5s-emmc-in-init-read-only-delegation-request.md` on `internal-dev-messages`), for [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md).

- The Orange Pi Zero Plus 2's 8 GB eMMC on mmc2 may hold the vendor's system, so nothing may ever be written to it.
- `sunxi_mmc` now identifies `-emmc` controllers read-only, on `claude/100004-MOB-0005-h5-emmc-read`.
- init starts no instance for it.

## Plan

As MOB's request sets it out:

1. **`"sunxi_mmc#1"` appended to `SERVICE_INSTANCES`.** There is no new image and no new handoff. It starts right after `sunxi_mmc`, before `vfs_server`.
2. **`Nodes.emmc`:** the first node whose first compatible is `allwinner,sun50i-h5-emmc`, with a page of its own.
3. **Its arm:**
   - the node's page in `SLOT_DEV0`;
   - its endpoint;
   - no line and no DMA;
   - the arguments `allwinner,sun50i-h5-emmc ro`, always.
4. **No CCU, pin or reset write.** U-Boot's probe left the controller clocked, and the driver refuses otherwise.
5. **In no disk list:** not in `STORE_DRIVERS`, not in `vfs_server`'s list, not in `store_disks()`. It gets no window and never holds the boot volume, a mount or the store.
6. **Not configurable,** as `sunxi_mmc` is not.

## Conditions of the review (KRN, 2026-12-13)

1. **`ro` is init's, whatever the configuration says,** and the driver's guard stays. Neither lock depends on the other.
2. **A host test shows `sunxi_mmc#1` in none of the three lists,** and in the start order after `sunxi_mmc`.
3. **Nothing else changes:**
   - the SD card stays the boot volume;
   - other boards start no second instance;
   - the POCO C40's eMMC host stays refused (100005-MOB-0029).

## Acceptance criteria

- [ ] Host tests:
  - the node's tuple from both trees;
  - condition 2;
  - `tests/services_host.rs`'s order.
- [ ] The QEMU suites unchanged.
- [ ] On the H5, recorded with the firmware and build IDs:
  - the eMMC's identity and size are logged;
  - the vendor's sector 0 is unchanged before and after;
  - the boot volume is still the card's.

  MOB's bench release 202612130947 is evidence for that build only (MC-12.1).

## Related

- [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md): the Allwinner MMC controller.
- [100004-KRN-0299](../issues-done/100004-KRN-0299-sunxi-mmc-a-boot-image-the-sd-slots-node-and-block-kind-mmc.done): `sunxi_mmc`'s first instance.
