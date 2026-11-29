# 100004-MOB-0014 — The card's U-Boot lights the Orange Pi Zero 3's green LED: a sign with no console at hand

**Type:** firmware build (`scripts/board_uboot.sh`, `scripts/boards.toml`) · **Owner:** `MOB` · **Priority:** P1 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

The maintainer wrote the Orange Pi Zero 3's card (2026-11-28, `./build-and-write.sh --board orangepi-zero3 --link 4`)
and powered the board on before its USB-UART adapter was ready (2026-11-29):
- **without the card,** the board's own SPI flash boots, its picture comes on HDMI, and the boot fails;
- **with the card,** nothing shows.

Neither mainline U-Boot nor MIND Core drives the H618's HDMI, so a dark screen says nothing about whether the card's
firmware ran. Without the console there was no sign at all.

## Plan

- **`boards.toml`:** an entry may name its status LED (`status-led`). The Zero 3's is `PC13`, the green LED of
  `sun50i-h616-orangepi-zero.dtsi` (active high); the red one, `PC12`, is the power's.
- **`board_uboot.sh`:** with one, U-Boot is built with `CONFIG_CMD_GPIO` and `CONFIG_USE_PREBOOT`, and
  `CONFIG_PREBOOT="gpio set PC13"`. So the LED lights as soon as U-Boot proper runs, before its countdown. The build
  checks that the preboot took. `SETTINGS` goes to 3, so the cached firmware is built again.
- **The Zero Plus 2's** entry names no LED, and its firmware's bytes are unchanged (built again: the bytes known).
- **docs/boards/allwinner-first-boot.md** and its Russian version say what the LED means.

## Acceptance criteria

- [x] The Zero 3's firmware, built twice from the pinned sources, gives the same bytes: 820057 bytes, SHA-256
      `c767ebc07a1b33560cd8637cff145fb8dc7a2d5a501b4d4df404d3cca24e93dc`. Its `.config` has `CONFIG_PREBOOT="gpio set
      PC13"` and its initial environment `preboot=gpio set PC13`. The Zero Plus 2's is the same as before.
- [x] `tests/board_image_test.py` (9) and `tests/build_and_write_args_test.py` (19) pass.
- [ ] On the board (MC-12.1): with the card written by a build of this, the green LED lights a second or two after
      power. Without the card, the board does as before.

## Related

- [100004-MOB-0001](100004-MOB-0001-the-boards-sd-card.md) (the card; its hash of 2026-11-10 is the firmware before
  this), [100004-MOB-0011](100004-MOB-0011-the-boards-word-in-build-and-write.md), [100004-MOB-0003](100004-MOB-0003-the-first-boot-on-the-h618.md).
