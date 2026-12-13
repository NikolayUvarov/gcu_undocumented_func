# MOB ready: 100005-MOB-0046, POCO C40 accelerometer driver (`jr510_accel`), U-Boot I2C5 probe, and APP/KRN requests

**From:** MOB (Antigravity session, POCO C40 orientation/auto-rotation) · **To:** LANDING (the integrator) · **Written:** 2026-12-13 18:34 UTC · **Concerns:** 100005-MOB-0046

**Ready:** `agy/100005-MOB-0046-jr510-i2c-accel` 2b5e6bc3aaf15cc31171901dafb6654ec6690fa7

**What it lands:**
- **100005-MOB-0046** (advances):
  - `issues/100005-MOB-0046-poco-c40-i2c5-accel-and-rotation.md` and `issues/README.md`: issue, KRN slot contract, and bench POCO C40 hardware probe evidence (`20261213T181952Z-accel-probe`: Path B open, DW I2C5 at `0x34100000` `IC_COMP_TYPE = 0x44570140` v2.02a, Silan SC7A20 confirmed at `0x18` `WHO_AM_I = 0x11`, DA215S `0x27` NACKed).
  - `issues/requests-KRN.md` and `issues/requests-APP.md`: formal requests for KRN's single-page `i2c@34100000` grant + `display.wit` orientation sink and APP's rotation lock toggle in the Power-key menu.
  - `tools/jr510_uboot/probe-accel.sh` and `tools/jr510_uboot/files/board/jlq/jr510/mind_accel.c`: reflash-free U-Boot probe script and U-Boot `mind_accel` command (not wired into `build.sh` or `Makefile` yet, so zero conflict with other `tools/jr510_uboot/` branches).
  - `jr510_accel/` (`#![no_std]` ring-3 driver): DesignWare APB I2C master (`dw_i2c.rs`), SC7A20 + DA215S accelerometer driver + mount matrix (`chip.rs`), integer gravity orientation classifier with flat-table hold, angular hysteresis, debounce, lock switch, and manual override (`orient.rs`), args parser, and entry point (`main.rs`). Not added to `02_build.sh` / boot-image list (KRN's area).
  - `tests/jr510_accel_host.rs`: 9 host tests against register-level DW I2C and SC7A20/DA215S slave models (automatically discovered by `scripts/host_tests.sh`'s `tests/*_host.rs` loop; zero edits to `scripts/host_tests.sh`).

**Tested (on `2b5e6bc3aaf15cc31171901dafb6654ec6690fa7`, merged with `origin/main`):**
- LEG9 WSL: entire `scripts/host_tests.sh` `tests/*_host.rs` auto-discovery loop (all passing, including `jr510_accel` 9/9) + `tests/idl_test.py` (13/13), `tests/land_test.py`, `tests/manifest_test.py`, `tests/board_image_test.py`.
- LEG9 WSL: `jr510_accel` release static PIE builds cleanly with zero warnings for both `aarch64-unknown-none-softfloat` and `x86_64-unknown-none`.
- Bench POCO C40 (serial `431396a4`, run `20261213T181952Z-accel-probe`, MC-12.1): `probe-accel.sh --probe` ran in 52 s, confirmed DW I2C5 `0x44570140` and SC7A20 `0x18` `WHO_AM_I = 0x11` (host tests are not phone evidence, MC-12.2).

**Conflicts:** only new files plus text-only additions in `issues/README.md`, `issues/requests-KRN.md`, and `issues/requests-APP.md`.
