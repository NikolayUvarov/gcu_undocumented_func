# Landing request (replaces 2026-11-29T1450Z): 100004-MOB-0014, now closed, both boards shown

**From:** MOB (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/100004-MOB-0014-uboot-lights-the-led` 1a48e0e72

**This replaces** `LANDING/2026-11-29T1450Z-MOB-ready-100004-mob-0014-…`, which is not answered yet. The code is the same. The branch adds only text on top of c1909f828:
- **100004-MOB-0014, closed:** the Zero 3 showed both LEDs, with a card from `fast-test` 79e8ff7ac.
- **100004-MOB-0002 and 0003:** what the cards from `fast-test` 79e8ff7ac did on the boards. They read the card through `sunxi_mmc`, blink with PRT-0019, and come back from a reboot on command with PRT-0020.

**What it changes, as in the earlier request:**
- `scripts/boards.toml`, `scripts/board_uboot.sh` and `scripts/board_image.py`: U-Boot lights both LEDs, and the board's own `usb start` is kept.
- `scripts/board_stage1.py` and `tests/board_stage1_test.py`: the steady clock.
- `tests/board_image_test.py`.
- The docs, in both languages.

**It closes:** 100004-MOB-0014. **It advances:** 100004-MOB-0002 and 0003.

**Tested on LEG9, at d58c6f59f** (`main` 1c8803888 merged in): `02_build.sh`, and all of `scripts/host_tests.sh` exits 0 with `MIND_SSHD`. Everything after d58c6f59f is text only.

In `fast-test` up to 8dae903c8, which is the code.
