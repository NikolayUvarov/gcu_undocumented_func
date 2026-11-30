# 100004-KRN-0306 — `init` starts `bcm_fmac` for the H5's Wi-Fi on MMC1

**Type:** `init`, handoff · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-11-30: in `main` since round 193, handoff 42; on `fast-test` afb3a8e54 the chip answers and bring-up stops at its first CMD53, which is MOB's; `ver` from a card built on `main` left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0015 · **Constitution:** MC-3.1, MC-3.7, MC-12.3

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

   **Made as the second rule alone (2026-11-29).** The child sits on no bus the CPU reaches: `mmc@1c10000` has no `ranges`, and its `reg` is the SDIO function's number. So `fdt::devices` lists no record for it, and the table has no link from a node to its parent. Naming it would take an ABI change (a flag on the parent's record). The second `-h5-mmc` holds on the boards there are:
   - on the Zero Plus2 it is mmc1;
   - the H618's mmc1 is disabled in its tree;
   - the A64's controllers are `-a64-mmc`.

   If an H5 board with a second SD slot comes, the flag is the way.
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

- [x] `init` starts `bcm_fmac` for the H5's MMC1 with its registers and a firmware reader, after `vfs_server`, and for no node elsewhere.
- [x] Host tests above pass; QEMU on both architectures shows `NOT STARTED: NO DEVICE` and the suites pass.
- [ ] On the Zero Plus2, `bcm_fmac`'s lines show the chip's `ver` (MOB's run). Not claimed until seen.

## Progress

2026-11-29, on `claude/100004-KRN-0306-bcm-fmac-on-mmc1`, with MOB's `claude/100004-MOB-0015-h5-wifi` 344b51f14 merged in (it lands first, in round 192):

- **`common/abi.rs`:** `bcm_fmac` and `bcm_fmac.elf` after `sunxi_mmc`, last before the shell. That makes 55 images and a `BootInfo` of 1256 bytes. Handoff 42 is one above ABI 41.
- **`init/src/hardware.rs`:** `Nodes.sdio` is the second node named `allwinner,sun50i-h5-mmc` (`SDIO_WIFI`). The `PLATFORM NODES` line ends `SDIO i`.
- **`init/src/main.rs`:**
  - the spawn arm: slot 2 is the node's registers by `PLATFORM_MMIO`, `SLOT_VFS` is `vfs_server`'s reader, and the argument is the compatible string;
  - a HOLDS row;
  - `SAFE_LEFT_OUT` has it, as a radio's driver.
- **`init/src/services.rs`:** configurable, as `bcm_wifi` is. Its place puts it after `vfs_server`, so it needs no `MOVED` row.
- **Tests:**
  - `boot_abi_host`: the handoff, the images, the size and the place;
  - `services_host::bcm_fmac_starts_after_vfs_server_and_can_be_turned_off`;
  - `nodes_host::the_h5s_second_mmc_node_is_the_wifi_modules_sdio_alone`;
  - `qemu_smoke.py`'s normal suite: not started, with `NO DEVICE`, on both architectures.
- **Docs:** README, `docs/api` (handoff 42), `docs/profile/bootstrap.md`, `docs/profile/aarch64/tcb.md`, and the Zero Plus2's profile.
- **Passed locally:** the three host tests above, and `init` built for both architectures.

**Tested on the machines (2026-11-30)** on c5f85265d7, this chain's head 4118fdcd5d merged with 100004-KRN-0308, on `main` 8bb81e5c29, gate tag `check-c5f85265-k193`. Fifteen groups passed:
- i9: x86 keys, shell, tools; x86 network, TLS and Effector;
- acc1: x86 boot, display, shell, memory, clock; x86 services, storage, audio; x86 an update from the previous release;
- acc2: aarch64 programs, shell and four CPUs; aarch64 boot and fault containment; aarch64 an update from the previous release;
- x32: aarch64 the board from a device tree, under U-Boot; x86 USB image; x86 the updater and an update through the link;
- x32-2: host tests; aarch64 network, TLS and Effector; aarch64 an update through the link.

The normal suite's `[INIT] bcm_fmac NOT STARTED: NO DEVICE` held on both architectures. The H5's run is MOB's.

**Landed** in round 193: `main` 14962a5638, gate 64 of 64 groups (r193), every suite that boots among them.

**On the Zero Plus2, from `fast-test` afb3a8e54** (MOB, `KRN/2026-11-30T0510Z-MOB-the-boards-on-fast-test-afb3a8e54-0307-0279-0305-0306-seen.md`). That card is not built on `main`, so it is not evidence for criterion 3:
- `bcm_fmac` started on the `allwinner,sun50i-h5-mmc` node and read the firmware (419 798 bytes) and the NVRAM from `data/firmware/`;
- the SDIO card answered (MANFID `0x02d0:0xa9a6`, 4 data lines), and the chip is a 43430 revision 1 with 5 cores;
- bring-up stopped at the cores: the first CMD53 write's data phase never ends. That is MOB's, and MOB is working on it.

So the grant this task makes works on the board: the registers, the firmware's reader and the compatible.

## Related

MOB's 100004-MOB-0015; [100004-KRN-0299](../issues-done/100004-KRN-0299-sunxi-mmc-a-boot-image-the-sd-slots-node-and-block-kind-mmc.done) (`sunxi_mmc` and `services::MOVED`); [100004-KRN-0305](100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md) (the masked write, for the power pin later).
