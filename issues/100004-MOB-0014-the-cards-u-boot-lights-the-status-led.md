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

- **`boards.toml`:** an entry may name its LEDs, `power-led` and `status-led`. The Zero 3's are `PC12` (red, power,
  `default-state = "on"` in Linux's tree) and `PC13` (green, status), from `sun50i-h616-orangepi-zero.dtsi`, both
  active high.
- **`board_uboot.sh`:** with them, U-Boot is built with `CONFIG_CMD_GPIO` and `CONFIG_USE_PREBOOT`, and
  `CONFIG_PREBOOT="gpio set PC12; gpio set PC13"`. So both LEDs light as soon as U-Boot proper runs, before its
  countdown. The build checks that the preboot took. `SETTINGS` goes to 4, so the cached firmware is built again.
- **A heartbeat** (the maintainer, 2026-11-29: «Можем добавить hearbeat?»): the green LED toggled each second by the
  kernel once it runs, so a still LED means a frozen machine. That is the kernel's, asked of KRN/PRT
  (`KRN/2026-11-29T…-MOB-the-orange-pi-zero-3s-first-boot-and-a-heartbeat-on-its-green-led.md` on
  `internal-dev-messages`).
- **The Zero Plus 2's** entry names no LED, and its firmware's bytes are unchanged (built again: the bytes known).
- **docs/boards/allwinner-first-boot.md** and its Russian version say what the LED means.

## Acceptance criteria

- [x] The Zero 3's firmware, built twice from the pinned sources, gives the same bytes: 820057 bytes, SHA-256
      `c8d8a44419939a3bfde4f2256d7543b3c33a2acb1ae7fb3f8b60f565f743971b`. Its `.config` has `CONFIG_PREBOOT="gpio set
      PC12; gpio set PC13"`. The Zero Plus 2's is the same as before.
- [x] `tests/board_image_test.py` (9) and `tests/build_and_write_args_test.py` (19) pass.
- [x] On the board (MC-12.1), the green LED alone (the first form, `c767ebc0…`, `gpio set PC13`): with the card
      written from `fast-test` 5bf3e32b1, the maintainer: «зеленый оконек загорелся» (the green light came on). The
      console showed `gpio: pin PC13 (gpio 77) value is 1` before the countdown.
- [ ] On the board: both LEDs with this form (`c8d8a444…`).

## Related

- [100004-MOB-0001](100004-MOB-0001-the-boards-sd-card.md) (the card; its hash of 2026-11-10 is the firmware before
  this), [100004-MOB-0011](100004-MOB-0011-the-boards-word-in-build-and-write.md), [100004-MOB-0003](100004-MOB-0003-the-first-boot-on-the-h618.md).
