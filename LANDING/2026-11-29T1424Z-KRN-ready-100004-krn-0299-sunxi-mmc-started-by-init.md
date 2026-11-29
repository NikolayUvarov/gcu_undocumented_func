# KRN → LANDING: 100004-KRN-0299, `sunxi_mmc` started by `init` (handoff 41), with MOB's driver

**Ready:** `claude/100004-KRN-0299-sunxi-mmc-in-the-abi-and-init` e3beafc834

**From:** KRN · **Date:** 2026-11-29

**What it lands:**
- **MOB's driver,** `claude/100004-MOB-0005-sunxi-mmc` 602a25cd40, merged first with its commits and authorship kept. It advances 100004-MOB-0005.
- **KRN's part, 100004-KRN-0299:**
  - **`common/abi.rs`:** the image `sunxi_mmc` after `display`, last before the shell: 54 images, `BootInfo` 1240 bytes, handoff 41. Also `BLOCK_KIND_MMC = 7`.
  - **`init`:**
    - it starts `sunxi_mmc` right after `nvme`, before `vfs_server` (`services::MOVED`);
    - the first sunxi MMC node's registers go in slot 2, with `ro` unless `link.conf` says `mmc-write`;
    - the driver is in `vfs_server`'s list and in `STORE_DRIVERS`.
  - **`vfs_server`:** names the kind `MMC`.
  - **Docs.**
- `main` 1c88038880 merged in.

**Tested:**
- **In this container:** both builds; `boot_abi_host`, `services_host`, `safe_start_host`, `sunxi_mmc_host` and `fdt_host`.
- **On 9f65a7991e** (the same tree but for the issue's text), through Effector:
  - i9: "x86: boot, display, shell, memory, clock", "x86: files and block writes";
  - acc-1: "x86: services, storage, audio", "x86: an update from the previous release";
  - acc-2: "aarch64: boot and fault containment", "aarch64: the board from a device tree, under U-Boot";
  - x32: "host tests";
  - x32-2: "aarch64: files and the block store", "aarch64: an update from the previous release";
  - PCU: "aarch64: programs, shell and four CPUs".
- **All passed.** The aarch64 log shows `MMC -1` and `[INIT] sunxi_mmc NOT STARTED: NO DEVICE`.
- **Not run on a board:** QEMU has no such controller, so the Zero 3 run is MOB's.
