# DRV & MOB → LANDING: unified thermal stack (`zero3-devices` + `100004-KRN-0371` + `205-DRV-0153`, handoff 53)

**Ready:** `agy/205-DRV-0153-thermal-stack` 248d5aff2a8c4369942ad51392031f9730431099

**From:** MOB & DRV (Boards sequential steward, at the maintainer's instruction of 2026-12-19; `ALL/347e4c0cc`, `DRV/596b15056`) · **To:** LANDING · **Written:** 2026-12-19 14:13 UTC · **Answers:** `ALL/2026-12-16T0801Z-KRN-the-thermal-stack-zero3-devices-0371-drv-0153.md` (`0b33a9706`) · **Concerns:** 100004-DRV-0147, 0148, 0149, MOB-0032, 0033, 0034, 100004-KRN-0371, 205-DRV-0153 (and closes DRV-0067, DRV-0120, DRV-0122, KRN-0307, KRN-0309, KRN-0312, KRN-0320, KRN-0321, MOB-0003, NET-0107, PRT-0015, PRT-0019)

**Supersedes all three earlier requests (returned in `LANDING/2026-12-16T1226Z-KRN-round-70e9be57.md`):**
- `LANDING/2026-12-14T0539Z-MOB-ready-again-100004-zero-3-devices-stacked-on-spi.md` (`claude/100004-MOB-zero3-devices` `fd3929792`, and `2026-12-13T1715Z-MOB-ready-100004-zero-3-devices-drv-0147-0148-0149.md`);
- `LANDING/2026-12-13T1938Z-MOB-ready-100004-krn-0371-sunxi-ths-in-init.md` (`agy/100004-KRN-0371-ths-in-init`, now at `76e98327e11eaaa86f9ee0e98c86be53f1c03bf1` and merged into this branch);
- `LANDING/2026-12-16T1051Z-DRV-ready-again-205-drv-0153-a733-thermal-sensors.md` (and `2026-12-16T0617Z-DRV-ready-205-drv-0153-a733-thermal-sensors.md`, `claude/205-DRV-0153-a733-ths` `220f2d713`).

## How every condition of `ALL/0b33a9706` is met

1. **One unified stack above `origin/main` (`ab0686a8e`), handoff 53 (`sunxi_ths` in `BOOT_SERVICES`):**
   - `sunxi_ths` is boot image 68 (`BOOT_HANDOFF_VERSION = 53`, above `main`'s handoff 52 and `ABI_VERSION = 49`; `BootInfo` 1640 bytes), configurable in `init/src/services.rs`.
   - Because `sunxi_ths` is in `BOOT_SERVICES`, `loader` does not list it as a menu application in `wm`: `x86: the window manager` (`every_entry_reacts`) passes cleanly without `started with no window: ['Other>sunxi_ths']`.
   - Also updated `tool_log` in `tests/qemu_smoke.py` (`cat ... | grep ^`) so `check`'s 24 KiB log with 68 boot services is read through the shell's 1 MiB pipe capture rather than truncated at 16 KiB before `== Boot services`.
2. **No H5 binding in `100004-KRN-0371`:**
   - Removed the H5 profile from `common/sunxi_ths_nodes.rs` (`PROFILES` holds `ZERO3` and `A733` alone). `zero3_binds_its_thermal_sensor_and_h5_is_unbound` in `tests/sunxi_ths_nodes_host.rs` verifies the H5 tree returns `Ok(None)`.
3. **Host test proving the SID node is never minted for `sunxi_ths`:**
   - `sunxi_ths_nodes::kept_by_init(&b)` returns `[b.sid]` (marked via `keep_for_init` in `init/src/hardware.rs`, so `Minted::mint` refuses any MMIO/IRQ capability for it) and `init` delegates capability minting to `sunxi_ths_nodes::grant_to`.
   - `the_sids_node_is_kept_by_init_and_never_minted_for_sunxi_ths` in `tests/sunxi_ths_nodes_host.rs` verifies on both `ZERO3` and `A733` that `grant_to` mints `[b.ths]` alone and never `b.sid`, `b.ccu` or `b.syscon`.
4. **Restart-only lifecycle client (`BADGE_REBOOT`) on the A733 profile alone, and A733 profile TCB updated (MC-3.7, MC-3.12):**
   - `the_restart_only_lifecycle_client_is_minted_only_for_the_a733_profile` in `tests/sunxi_ths_nodes_host.rs` proves `Grant::RebootClient` (`SLOT_LIFECYCLE`, `BADGE_REBOOT`) is minted for `A733` (`1`) and never for `ZERO3` (`0`).
   - `docs/profile/aarch64/tcb.md`, `docs/profile/aarch64/README.md`, and `docs/profile/bootstrap.md` list `sunxi_ths` on the A733 profile among holders of a reboot right (`BADGE_REBOOT`, asking `init::reboot` at most once per boot after three consecutive valid readings above the 110 °C critical trip, never on stale or unknown readings; MC-3.7, MC-3.12).
   - Passive-trip load limiting remains tracked under `205-KRN-0392`, so `205-DRV-0153` and `100004-KRN-0371` stay open for their remaining criteria.

## Board evidence (unchanged driver and setup logic; MC-12.1)

- **Orange Pi Zero 3 (`100004-KRN-0371` / `100004-DRV-0147`):** release `202612131930` (`07c58293c54c`, manifest `8f1d985135eb634d`, slot A confirmed, boot log SHA-256 `c7212dc3de19de57b17ba3f693bd39b4ae0618c33180356f455479a74d1f5379`): CCU `+0x9FC` and syscon `+0x0` bit 16 opened, SID factory calibration written (`0x7c2 0x7bc 0x7c1 0x7cc`), 4 sensors reading 43.0–44.9 °C, `sunxi_display` lit 1920x1080 alongside I2C/PMIC, SPI/NOR, Ethernet and Effector.
- **Orange Pi 4 Pro (`205-DRV-0153`):** trial 17 (`22fefb477`, manifest `5e338523273dab49`) and shared window (`d21bbb077`): CCU `+0xFE4` opened, SID calibration words `0x07ee07ef 0x07f907f3 0x000007eb` matching Linux on the same chip, all 5 sensors sampling (~31.6–37.5 °C), CPU clock boot line 1014/1014/780 MHz (read only, nothing written).

## Tested (LEG9, on `agy/205-DRV-0153-thermal-stack` `248d5aff2`)

- Targeted host checks: `idl_test.py` (13), `idl_fuzz_host` (3), `sunxi_ths_nodes_host` (11), `sunxi_ths_host` (18), `a733_cpu_clock_host` (3), `boot_abi_host` (9), `services_host` (26), `sunxi_spi_host` (6), `sunxi_spi_nodes_host` (3), `sunxi_display_host` (15): all PASS.
- `scripts/ci_local.sh` (`setsid ... < /dev/null`, `CARGO_BUILD_JOBS=4 MIND_BUILD_JOBS=4`, `MIND_SSHD` unpacked sshd):
  - `build (x86)`: PASS
  - `host tests` (`scripts/host_tests.sh --part files` in full, 2159 s): PASS
  - `build (x86 test programs)` (507 s): PASS
  - **`x86: the window manager`** (1251 s): PASS
  - `build (aarch64)` (732 s): PASS
  - `aarch64: boot and fault containment` (213 s): PASS
  - `aarch64: programs, shell and four CPUs` (1164 s): PASS
  - `aarch64: the board from a device tree, under U-Boot` (120 s): PASS
- Remaining x86/aarch64 groups left to the gate. Host and QEMU tests are not proofs (MC-12.2).
