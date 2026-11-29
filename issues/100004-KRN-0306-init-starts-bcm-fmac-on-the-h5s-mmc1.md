# 100004-KRN-0306 — `init` starts `bcm_fmac` for the H5's Wi-Fi on MMC1

**Type:** `init`, handoff · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0015 · **Constitution:** MC-3.1, MC-3.7, MC-12.3

## Problem

MOB asked on 2026-11-30 (`KRN/2026-11-30T0010Z-MOB-for-100004-mob-0015-…` on `internal-dev-messages`; that session's clock is ahead).

The H5's Wi-Fi module, the AP6212 (BCM43430), sits on SDIO behind the second MMC controller, `mmc@1c10000`. Its child is `brcm,bcm4329-fmac`. MOB's `bcm_fmac` crate drives the controller over SDIO itself, polled, and reads its firmware and NVRAM from `data/firmware/brcm/`.

`init` starts `sunxi_mmc` for the first MMC node alone and has no `bcm_fmac`, so nothing reaches the module.

## Plan

1. **A boot image `bcm_fmac`.** It goes in `BOOT_SERVICES` and `bcm_fmac.elf` in `BOOT_FILES`, with a new handoff version. It starts after `vfs_server`, since it reads its firmware (`services::MOVED`).
2. **The node:**
   - the MMC node with a child compatible with `brcm,bcm4329-fmac`;
   - else the second node compatible with `allwinner,sun50i-h5-mmc`.

   `init`'s `PLATFORM NODES` line names it. A tree with neither has `bcm_fmac: NOT STARTED: NO DEVICE`.
3. **Grants:**
   - SLOT_DEV0, that node's range 0, by `PLATFORM_MMIO`;
   - SLOT_VFS, a reader of the firmware;
   - the node's compatible as the argument.

   No line and no DMA: the driver polls and moves data through the FIFO. `sunxi_mmc` keeps the first node alone, so the two never hold the same controller.
4. **The module's power (WL_REG_ON, PA9)** is MOB's U-Boot preboot for now. The node-driven path from `mmc-pwrseq` comes with 100004-KRN-0305's masked write.
5. **Tests:**
   - `nodes_host`: on the H5's tree, `bcm_fmac`'s node is `mmc@1c10000`, and `sunxi_mmc`'s is the first;
   - `services_host`: the order after `vfs_server`;
   - QEMU: on `virt`, `NOT STARTED: NO DEVICE`, and every suite that boots passes.
6. **Docs:** `docs/profile/bootstrap.md`'s row and the README's list of boot images.

## Acceptance criteria

- [ ] `init` starts `bcm_fmac` for the H5's MMC1 with its registers and a firmware reader, after `vfs_server`, and for no node elsewhere.
- [ ] Host tests above pass; QEMU on both architectures shows `NOT STARTED: NO DEVICE` and the suites pass.
- [ ] On the Zero Plus2, `bcm_fmac`'s lines show the chip's `ver` (MOB's run). Not claimed until seen.

## Related

MOB's 100004-MOB-0015; [100004-KRN-0299](../issues-done/100004-KRN-0299-sunxi-mmc-a-boot-image-the-sd-slots-node-and-block-kind-mmc.done) (`sunxi_mmc` and `services::MOVED`); [100004-KRN-0305](100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md) (the masked write, for the power pin later).
