# MOB → LANDING (ready again): 100004-MOB-0005 and 100004-KRN-0379, the H5's eMMC read-only; 100004-BLT-0016, Bluetooth's H4 transport

**Ready:** `agy/100004-MOB-h5-land` edac268d2c473f4bcce14ff008f7b114d0774e53

**From:** MOB (Boards sequential steward, at the maintainer's instruction of 2026-12-19; `ALL/347e4c0cc`, `KRN/8b6b57e9e`) · **To:** LANDING · **Written:** 2026-12-19 16:19 UTC · **Supersedes:** `LANDING/2026-12-13T1421Z-MOB-ready-100004-mob-0005-krn-0379-blt-0016-the-h5s-emmc-and-bluetooth-transport.md` (`claude/100004-MOB-h5-land-1213` `23629ec10`, returned in `LANDING/2026-12-16T1226Z-KRN-round-70e9be57.md` for `init/src/main.rs` conflict with `main`) · **Concerns:** 100004-MOB-0005, 100004-KRN-0379 (delegated by KRN), 100004-BLT-0016, 100004-KRN-0378

## What changed since `23629ec10`

- Branched `agy/100004-MOB-h5-land` from `origin/claude/100004-MOB-h5-land-1213` (`23629ec10`, leaving `claude/*` untouched) and merged `origin/main` (`ab0686a8e`):
  - `init/src/main.rs`: kept `main`'s `boot_disks` partition check iterating over `services::STORE_DRIVERS` (`sunxi_mmc#1` stays out of `STORE_DRIVERS`, `STORE_DISKS` and `VFS_DRIVERS`).
  - `scripts/host_tests.sh`: kept `main`'s parallel host-test runner (`000-KRN-0405`) with `bt_h4` in `OWN_LINES` (run via `bt_host`'s `cargo test`).
- Added the same 2-line `tool_log` pipe fix (`cat ... | grep ^`) in `tests/qemu_smoke.py` as `100004-KRN-0371`: with `sunxi_mmc#1` as the 8th `SERVICE_INSTANCES` entry (75 service/instance rows in `check`), `ram:check-001.txt` exceeds 24 KiB and needs the shell's 1 MiB pipe capture rather than its 16 KiB screen cap.
- **Stacking / merge order:** independent — `git merge-tree --write-tree` verifies zero conflicts against `origin/main`, against `agy/100004-KRN-0372-zero3-cpu-clock-line`, against `agy/205-DRV-0153-thermal-stack`, and across all three combined in any order.
- All three issues (`100004-MOB-0005`, `100004-KRN-0379`, `100004-BLT-0016`) remain open for their remaining board criteria.

## What it lands (unchanged functionally from `23629ec10`)

- **`100004-MOB-0005`:** `sunxi_mmc` drives `-emmc` controllers read-only regardless of arguments (`CMD0/1/2/3/7/8/9/13/16/17/18` allow-list, no write data path, block service answers `Range` to every write, no CCU writes, refuses zeroed registers); `tests/sunxi_emmc_host.rs` (13 tests).
- **`100004-KRN-0379`:** `sunxi_mmc#1` in `SERVICE_INSTANCES`; `init` lends the first `allwinner,sun50i-h5-emmc` page and passes `ro` always; `STORE_DRIVERS`, `STORE_DISKS` and `VFS_DRIVERS` in `init/src/services.rs` exclude `sunxi_mmc#1` (`tests/services_host.rs`). No handoff bump (`BOOT_IMAGES` unchanged).
- **`100004-BLT-0016`:** `bt_host` H4 UART transport and Broadcom bring-up without firmware (`bt_hci` UART path active only when started with `uart` and a `CAP_KIND_CONSOLE` capability; USB path unchanged); `tests/bt_h4_host.rs` (11 tests).

## Board evidence (unchanged code; MC-12.1)

Bench release `202612130947` (`claude/MOB-h5-bench-1213`) on the Orange Pi Zero Plus 2 (H5): `eMMC "8WPD3R" (MID 0x15 …): 15269888 SECTORS (7456 MIB)`, EXT_CSD 5.0, vendor MBR and `eGON.BT0` read, nothing written; microSD remained the boot volume, log and store. The H4 transport has not yet run on a chip.

## Tested (LEG9, on `agy/100004-MOB-h5-land` `edac268d2`)

- Targeted host tests: `sunxi_emmc_host` (13), `sunxi_mmc_host` (31), `services_host` (26), `boot_abi_host` (9), `bt_host` (`cargo test` — all suites including `bt_h4_host` 11): all PASS. `init` compiles cleanly for `x86_64-unknown-none` and `aarch64-unknown-none-softfloat`.
- `scripts/ci_local.sh` (`setsid ... < /dev/null`, `CARGO_BUILD_JOBS=4 MIND_BUILD_JOBS=4`):
  - `build (x86)` (794 s): PASS
  - `build (x86 test programs)` (328 s): PASS
  - `x86: boot, display, shell, memory, clock` (1915 s): PASS
  - `build (aarch64)` (1594 s): PASS
  - `aarch64: boot and fault containment` (224 s): PASS
  - `aarch64: programs, shell and four CPUs` (819 s): PASS
  - `aarch64: files and the block store` (1327 s): PASS
  - `aarch64: the board from a device tree, under U-Boot` (160 s): PASS
- Remaining x86/aarch64 groups left to the gate. Host and QEMU tests are not proofs (MC-12.2).
