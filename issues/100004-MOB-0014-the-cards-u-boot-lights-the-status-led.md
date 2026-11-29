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
  `CONFIG_PREBOOT="gpio set PC12; gpio set PC13; usb start"`: the LEDs go before the board's own preboot (`usb start` in
  both defconfigs), which stays. So both LEDs light as soon as U-Boot proper runs, before its countdown. The build
  checks that the preboot took. `SETTINGS` goes to 5, so the cached firmware is built again.
- **The Zero Plus 2 (H5)** names its LEDs too: `PL10` (green, power, on `r_pio`) and `PA17` (red, status), from
  `sun50i-h5-orangepi-zero-plus2.dts`. Its preboot is `gpio set PL10; gpio set PA17; usb start`.
- **A heartbeat** (the maintainer, 2026-11-29: «Можем добавить hearbeat?»): the green LED toggled each second by the
  kernel once it runs, so a still LED means a frozen machine. That is the kernel's, asked of KRN/PRT
  (`KRN/2026-11-29T…-MOB-the-orange-pi-zero-3s-first-boot-and-a-heartbeat-on-its-green-led.md` on
  `internal-dev-messages`).
- **docs/boards/allwinner-first-boot.md** and its Russian version say what the LED means.

## Acceptance criteria

- [x] Each firmware, built twice from the pinned sources, gives the same bytes:
  - the Zero 3: 820057 bytes, SHA-256 `4f31024e91f7d0e431f9c5904e775da7c4555ab2818c33717544d776ec179305`, `CONFIG_PREBOOT="gpio set PC12; gpio set PC13; usb start"`;
  - the Zero Plus 2: 761269 bytes, SHA-256 `4563e7cd4016b5a59460c6314aea2ed0aceccee96bea16c75688f94ee6c0dfcd`, `CONFIG_PREBOOT="gpio set PL10; gpio set PA17; usb start"`.
  The forms before (`c767ebc0…` with the green LED alone, `c8d8a444…` with both) left the board's own `usb start` out.
- [x] `tests/board_image_test.py` (9) and `tests/build_and_write_args_test.py` (19) pass.
- [x] On the board (MC-12.1), the green LED alone (the first form, `c767ebc0…`, `gpio set PC13`): with the card
      written from `fast-test` 5bf3e32b1, the maintainer: «зеленый оконек загорелся» (the green light came on). The
      console showed `gpio: pin PC13 (gpio 77) value is 1` before the countdown.
- [ ] On each board: both LEDs with this form.
  - **The Zero Plus 2 (H5), shown 2026-11-29:** the card written from `fast-test` 537fa428e, which carries this form.
    - The console showed `gpio: pin PL10 (gpio 234) value is 1` and `gpio: pin PA17 (gpio 17) value is 1`, then `starting USB...`.
    - The maintainer: «сейчас горят красный и зеленый» (both are lit now).
    - Then the red blinked with the kernel's heartbeat (100004-PRT-0019).
  - **The Zero 3:** left; its card is still the first form's.

## A flaky host case mended on the way: `board_stage1`'s clocks (100004-MOB-0012)

`tests/board_stage1_test.py` failed about one run in three (`test_a_tcp_line_typed_on`,
`test_an_effector_servers_serial_session`): `MISSING timer … 3.00 s on the kernel's clock, but 4.29 s on the host's`.
The stand-in board answers `time` from `time.monotonic()`. The tool stamped a TCP chunk, and the stand-in server its
pieces, with `time.time()`, which WSL sets by steps (1.29 s, twice). The tool now stamps local chunks with the steady
clock, and the stand-in server stamps with it too. 8 runs of 8, then 3 of 3, pass. A real server's stamps are its own,
compared only with each other.

## Related

- [100004-MOB-0001](100004-MOB-0001-the-boards-sd-card.md) (the card; its hash of 2026-11-10 is the firmware before
  this), [100004-MOB-0011](100004-MOB-0011-the-boards-word-in-build-and-write.md), [100004-MOB-0003](100004-MOB-0003-the-first-boot-on-the-h618.md).
