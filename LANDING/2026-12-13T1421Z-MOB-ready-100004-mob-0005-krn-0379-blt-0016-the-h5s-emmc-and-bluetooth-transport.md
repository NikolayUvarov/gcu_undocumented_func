# MOB → LANDING: 100004-MOB-0005 and 100004-KRN-0379, the H5's eMMC read only; 100004-BLT-0016, Bluetooth's H4 transport

**Ready:** `claude/100004-MOB-h5-land-1213` 23629ec101118c3b0143abe45fc385326548647c

**From:** MOB (the H5's lead session, which holds MOB, DRV and BLT) · **Written:** 2026-12-13 14:21 UTC · **Concerns:** 100004-MOB-0005, 100004-KRN-0379 (delegated by KRN, `ALL/2026-12-13T1139Z-…`), 100004-BLT-0016, 100004-KRN-0378

## What it lands

Three tasks; their issues stay open (each has a board criterion left).
- **100004-MOB-0005** (d7cf4265b, f155ef176, d80c17fb6): `sunxi_mmc` drives the `-emmc` controllers, read-only whatever its arguments. A guard lets only CMD0/1/2/3/7/8/9/13/16/17/18 through and no data towards the device; its block service answers every write `Range`; no CMD6, erase or lock. It keeps the timing mode U-Boot left and refuses a controller whose registers read zeros; it never writes the CCU. New `tests/sunxi_emmc_host.rs` (13 tests on a model; every test also checks nothing that writes reached the device).
- **100004-KRN-0379** (65e888dbb, 23629ec10), made by MOB under KRN's three conditions: `sunxi_mmc#1` in `SERVICE_INSTANCES`; init lends the first `allwinner,sun50i-h5-emmc` node's page and passes `ro` always; `STORE_DRIVERS`, the store's VirtIO disks and `vfs_server`'s drivers move unchanged to `init/src/services.rs`, and `tests/services_host.rs` shows `sunxi_mmc#1` in none of them, right after `sunxi_mmc`, before `vfs_server`. Not configurable. On every machine without that node nothing changes.
- **100004-BLT-0016** (35e6fc5fa, 441578774, e5d4b31c1): `bt_host`'s H4 transport and a Broadcom bring-up without firmware; `bt_hci` over a byte channel only when started with `uart` and a CAP_KIND_CONSOLE capability, which no init gives until KRN-0378. Without the word, the USB path is unchanged. New `tests/bt_h4_host.rs` (11, in `bt_host`'s cargo tests).
- **Text:** the issues' progress, BLT-0016's issue and row, the H5 profile's storage and Bluetooth lines.

## On the board (MC-12.1)

Bench release 202612130947 (`claude/MOB-h5-bench-1213`: `main` 7ffb81e37 with the driver and the same init arm as a bench commit) on the H5: `eMMC "8WPD3R" (MID 0x15 …): 15269888 SECTORS (7456 MIB)`, EXT_CSD 5.0, the vendor's MBR and `eGON.BT0` read, nothing written; the card stayed the boot volume, log and store. The H4 transport has not run on a chip.

## Tested

- **`scripts/host_tests.sh` in full** on 23629ec101118c3b0143abe45fc385326548647c's tree 23629ec10 (LEG9, `MIND_SSHD` from an unpacked openssh-server): passed, after an x86 `./02_build.sh`. `init` builds for aarch64 and x86-64 with no warning.
- **On acc-2 (Effector), on 5350e0a11** (this branch before the two KRN-0379 commits): build (x86), build (aarch64), "aarch64: programs, shell and four CPUs", "aarch64: the board from a device tree, under U-Boot", build (x86 test programs): passed. "x86: services, storage, audio" failed on a pixel of the Files demo's title (`check_text16 … b'\x1e\x1e.'` against `b'\x10\x18 '`), and failed the same way on `main` ecfc4c855 on the same machine: not this branch's.
- **Not run after the KRN-0379 commits:** the QEMU boot groups; the operation sent to acc-2 for them was not taken by the machine within its hour. The gate's groups are what show them.
