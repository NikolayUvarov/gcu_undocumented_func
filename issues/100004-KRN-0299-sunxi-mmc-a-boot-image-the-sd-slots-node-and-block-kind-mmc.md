# 100004-KRN-0299 — `sunxi_mmc`: a boot image, the SD slot's node granted, and `BLOCK_KIND_MMC`

**Type:** ABI, `init`, `vfs_server` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-11-29: in `fast-test`; the groups passed; landing in round 189) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md) · **Constitution:** MC-3.12, MC-12.1, MC-12.3, MC-12.4

## Problem

On 2026-11-29 the Orange Pi Zero 3 booted, and its log said:

> `[VFS] THE BOOT VOLUME (MBR DISK BE1AFDFA, PARTITION 1 AT LBA 8192) IS ON NO BLOCK DEVICE: NONE MOUNTED`

No running driver serves the Allwinner MMC controller. MOB wrote that driver, `sunxi_mmc`, on `claude/100004-MOB-0005-sunxi-mmc` (602a25cd40). It is tested on the host only. Starting it is the ABI's and `init`'s work, so MOB asked KRN for this part (`KRN/2026-11-29T1110Z-MOB-for-100004-mob-0005-sunxi-mmc-…` on `internal-dev-messages`).

## Plan

1. **`common/abi.rs`:**
   - `sunxi_mmc` / `sunxi_mmc.elf` goes after `display`, last before the shell, which makes 54 images.
     - At the end, no index the Effector gateway's lists hold moves (`effector` stays below 48).
   - Handoff 41, one above ABI 40, with its line in the handoffs' history.
   - `BLOCK_KIND_MMC = 7`.
2. **The start order:** `init/src/services.rs`'s `LATE` becomes `MOVED`, as an image may now start earlier than its place too.
   - `("sunxi_mmc", "nvme")` makes it start right after `nvme` and `nvme#1`, before `vfs_server`.
   - It is not configurable, as no driver started before `vfs_server` is.
3. **`init/src/hardware.rs`:** `Nodes.mmc` records the first node whose compatible is `allwinner,sun50i-h616-mmc`, `-h5-mmc` or `-a64-mmc`, with that string.
   - Only the first is kept: that is mmc0, the SD slot. On the H5 the second `-h5-mmc` is the Wi-Fi's SDIO.
   - It is shown as `MMC i` on the `[INIT] PLATFORM NODES` line.
4. **`init/src/main.rs`:**
   - **The spawn arm:** the node's registers go in `SLOT_DEV0` (`PLATFORM_MMIO`), the server endpoint in `SLOT_SERVICE`, and the compatible string in the arguments.
   - **`ro`** is passed unless `link.conf` has the word `mmc-write`. This keeps the first boots read-only, as MOB proposed: no board has read its card through this driver yet.
   - **A `HOLDS` row.**
   - **The driver lists:** it is added to `vfs_server`'s (after `nvme`), so `vfs_windows` reads the card's MBR, and to `STORE_DRIVERS`.
   - **Without the node** (x86 and QEMU among them): `sunxi_mmc NOT STARTED: NO DEVICE`.
5. **`vfs_server`:** kind 7 is named `MMC` in `device_name` and in the installer's bus names. The installer reports it as `Bus::Other`, as `install.wit` has no such bus and is not changed here.
6. **Tests:**
   - `boot_abi_host`: handoff 41, 54 images, `BootInfo` 1240 bytes, the image's place.
   - `services_host`: the start after `nvme#1` and before `vfs_server`.
   - `qemu_smoke.py`'s normal suite: not started, on both architectures.
7. **Docs:** README's table, `docs/profile/bootstrap.md`, `docs/profile/aarch64/tcb.md`, both boards' profiles, `docs/boards/allwinner-first-boot.md`, `docs/api/README.md`.

This branch merges MOB's, so the image set is whole: the bootloader reads every file `BOOT_FILES` names.

## Acceptance criteria

- [x] Both architectures build; `boot_abi_host` and `services_host` pass (this container, 2026-11-29; and "host tests" on x32, 2640 s).
- [x] **QEMU, x86 and aarch64:** the normal suite passes, with `[INIT] sunxi_mmc NOT STARTED: NO DEVICE` (2026-11-29, 9f65a7991e: "x86: boot, display, shell, memory, clock" on i9, "aarch64: boot and fault containment" on acc-2, whose log shows `PLATFORM NODES: 2; … TPM -1, MMC -1`).
- [ ] **The groups the handoff touches pass on the maintainer's machines,** and the change reaches `main` through the landing queue.
  - Passed on 2026-11-29 (9f65a7991e, `main` 1c88038880 merged), through Effector:
    - i9: "x86: files and block writes";
    - acc-1: "x86: services, storage, audio" and "x86: an update from the previous release";
    - acc-2: "aarch64: the board from a device tree, under U-Boot";
    - x32-2: "aarch64: files and the block store" and "aarch64: an update from the previous release";
    - PCU: "aarch64: programs, shell and four CPUs".
  - Landing: round 189.
- [ ] **On the Orange Pi Zero 3,** MOB's run (a card built from this branch with `--link-dev`; MOB's part):
  - the boot log shows `MMC` on the `PLATFORM NODES` line;
  - `sunxi_mmc` starts and names the card;
  - `vfs_server` mounts the boot volume read-only.

**Not done here:**
- the card written: the word `mmc-write`, then MOB's run, then the default turned;
- the H5's eMMC, the second controller, DMA and the line's interrupt.

## Related

- [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md): the driver.
- [100000-KRN-0171](../issues-done/100000-KRN-0171-platform-devices-from-the-device-tree.done): platform nodes.
- [213-KRN-0270](../issues-done/213-KRN-0270-the-radeons-registers-for-display.done): the last image added (handoff 38).
