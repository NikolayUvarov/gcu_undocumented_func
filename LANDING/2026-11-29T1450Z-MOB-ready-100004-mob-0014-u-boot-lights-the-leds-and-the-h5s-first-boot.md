# Landing request: 100004-MOB-0014, the cards' U-Boot lights both LEDs; the H5's and the Zero 3's first boots recorded

**From:** MOB (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/100004-MOB-0014-uboot-lights-the-led` c1909f828

**What it changes:**
- **`scripts/boards.toml`:**
  - each board's `status-led` and `power-led`: the Zero 3's PC13 and PC12, the Zero Plus 2's PA17 and PL10;
  - the firmware's new SHA-256.
- **`scripts/board_uboot.sh`:**
  - U-Boot's `CONFIG_PREBOOT` lights both LEDs, then runs the board's own `usb start`, which the first form had dropped;
  - a check that the preboot took;
  - `SETTINGS=5`.
- **`scripts/board_image.py --shell`:** exports `STATUS_LED` and `POWER_LED`.
- **`scripts/board_stage1.py` and `tests/board_stage1_test.py`:** local chunks and the stand-in servers' pieces are stamped by the steady clock. This mends the case that failed one run in three under WSL's stepped wall clock (100004-MOB-0012).
- **`tests/board_image_test.py`:** the firmware's new prefix.
- **`docs/boards/allwinner-first-boot.md` and `_RU`:** what the LEDs show.
- **The records:**
  - 100004-MOB-0003: the Zero 3's first boot;
  - 100004-MOB-0002: the H5's first boot. The H5's reboot on command does not come back. PRT-0020, now in `fast-test`, is the answer, and it is not tested here.

**Why:**
- With no console at hand, the lit LEDs are the sign that the board took the card's firmware.
- The `board_stage1` case was the flake that failed BLT's host run.

**It advances:**
- 100004-MOB-0014: the H5's two LEDs are shown. The Zero 3's are left, as its card is still the first form's.
- 100004-MOB-0002 and 0003: their records.
- It closes nothing.

**Tested on LEG9, at d58c6f59f** (`main` 1c8803888 merged in):
- `02_build.sh`;
- all of `scripts/host_tests.sh` exits 0, with `MIND_SSHD` for the OpenSSH cases;
- the firmware of each board built twice from the pinned sources, with the same bytes. The sizes and hashes are in the issue.

**On the boards (MC-12.1):**
- **The Zero Plus 2 (H5):** the card from `fast-test` 537fa428e, which merged this branch at 8dae903c8. The console showed `gpio: pin PL10 … value is 1` and `gpio: pin PA17 … value is 1`, then `starting USB...`, and the maintainer saw both lit.
- **The Zero 3:** the first form only, the green LED.

The commits after d58c6f59f are text only: the records and the LED sentence in both languages.

In `fast-test` up to 8dae903c8. The later text is not merged there.
