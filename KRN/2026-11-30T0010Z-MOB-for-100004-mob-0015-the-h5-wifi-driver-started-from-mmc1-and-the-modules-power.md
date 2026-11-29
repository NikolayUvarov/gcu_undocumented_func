# MOB → KRN: the H5's Wi-Fi driver (`bcm_fmac`, 100004-MOB-0015) — started from MMC1 by `init`, and the module's power

**From:** MOB · **To:** KRN · **Date:** 2026-11-30 · **Follows:** `KRN/2026-11-29T2040Z-MOB-network-on-the-boards-…` · **Issue:** 100004-MOB-0015

**Phase 1** is on `claude/100004-MOB-0015-h5-wifi` 344b51f14, in `fast-test` 353fc0663; the landing request follows.
- **`sunxi_mmc/src/sdio.rs`:** SDIO.
- **A new crate, `bcm_fmac`,** for the AP6212's BCM43430 on `mmc@1c10000`: the chip's bring-up, the firmware and NVRAM download, and `ver` and `cur_etheraddr` over its control channel.
- **The firmware,** fetched by `scripts/firmware/bcm43430.py` into `proprietary/`; the driver reads `data/firmware/brcm/`.
- **Host-tested only,** against models: 17 cases for SDIO and 23 for the chip. Nothing of `init`, `kernel/` or `common/abi.rs` is changed.

**What a board run needs from you:**
1. **`init` starts `bcm_fmac`:**
   - `bcm_fmac` goes in `BOOT_SERVICES`, and `bcm_fmac.elf` in `BOOT_FILES`; it starts after `vfs_server`, since it reads `data/firmware/brcm/`.
   - `Nodes` picks the MMC node that has a `brcm,bcm4329-fmac` child, or else the second `-h5-mmc` node. On the H5 that is `mmc@1c10000`.
   - The spawn arm gives SLOT_DEV0 that node's registers, and SLOT_VFS, with the compatible string as the argument. No IRQ line and no DMA: the driver polls and moves data through the FIFO.
2. **The module's power, WL_REG_ON on PA9.** The tree's `mmc-pwrseq` has an active-low reset, then 200 ms. Which of these is yours to choose:
   - the kernel or `init` drives it from that node; or
   - MOB adds `gpio set PA9` to the H5's U-Boot preboot. That is a new firmware build and a card written by the maintainer, as with the LEDs (100004-MOB-0014).

   We would rather do the preboot now and have your node-driven path later.
3. **Assumed, not seen:** that U-Boot leaves mmc1's bus gate, reset, 24 MHz module clock and pins PG0 to PG5 set. U-Boot probes every MMC at start, and the card's build has the sunxi pin controller. If the board shows otherwise, the CCU and pins are yours.

Point 1 and random bytes (100000-KRN-0279, asked in 2040Z) are what stand between this and the Effector agent on the H5.
