# 100004-MOB-0017 — The H5's U-Boot powers the Wi-Fi module: WL_REG_ON (PA9) high at preboot

**Type:** firmware build (`scripts/board_uboot.sh`, `scripts/boards.toml`) · **Owner:** `MOB` · **Priority:** P1 · **Status:** open (2026-12-11: firmware change in `main` since ce6751a4d; radio answers observed; exact PA9 preboot-line record remains) · **Blocked by:** capture the named PA9 preboot line with its card/firmware identity · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-12.1, MC-12.3

## Status reconciliation — 2026-12-11

The firmware change landed in `ce6751a4d`. MOB-0015 already records
the responding SDIO module, and KRN's startup is in main. This removes
the claimed software prerequisite. The acceptance criterion also asks
for U-Boot's PA9 line on an identified card; a successful later Wi-Fi
session does not replace that pin/firmware record.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

The Orange Pi Zero Plus 2's Wi-Fi module, the AP6212 (BCM43430) on MMC1's SDIO, is held in reset until its WL_REG_ON line
goes high. MOB's driver `bcm_fmac` (100004-MOB-0015) and `init`'s start of it on MMC1 (100004-KRN-0306) need the module
powered before the driver's first command; with WL_REG_ON low, CMD5 gets no answer.

U-Boot's tree of the board at the pinned tag, `arch/arm/dts/sun50i-h5-orangepi-zero-plus2.dts`, names the line:

```
wifi_pwrseq: pwrseq {
	compatible = "mmc-pwrseq-simple";
	reset-gpios = <&pio 0 9 GPIO_ACTIVE_LOW>; /* PA9 */
	post-power-on-delay-ms = <200>;
};
```

So PA9 is WL_REG_ON: active-low reset, high to power the module, then 200 ms before the module answers. U-Boot itself does
not drive it (`CONFIG_PWRSEQ` is off, and its `mmc-pwrseq` driver knows `mmc-pwrseq-emmc` only), nor does MIND Core.

KRN agreed (`MOB/2026-11-29T2222Z-KRN-re-network-on-the-boards-…` on `internal-dev-messages`, point 4; 100004-KRN-0306,
plan step 4) that MOB's card U-Boot sets it at preboot for now; the kernel's own path from the `mmc-pwrseq` node comes with
100004-KRN-0305's masked write.

## Plan

- **`scripts/boards.toml`:** an entry's `[firmware]` may name `preboot-high`, the pins U-Boot sets high at preboot for a
  module's power or reset line, each with the tree node it comes from. The Zero Plus 2's is `["PA9"]`; the Zero 3 names
  none.
- **`scripts/board_image.py`:** refuses a `preboot-high` that is not a list of Allwinner pin names, and `--shell` exports
  it as `PREBOOT_HIGH`.
- **`scripts/board_uboot.sh`:** the preboot sets the power LED, the status LED, then those pins, then runs the board's own
  preboot (`usb start`): on the H5, `gpio set PL10; gpio set PA17; gpio set PA9; usb start`. Each pin is checked as an
  Allwinner pin, and the build checks the whole preboot took. `SETTINGS` goes to 6, so the cached firmware is built again.
- **The 200 ms:** the preboot runs before U-Boot's 2 s countdown, so the delay has passed before the loader, let alone the
  kernel, runs.
- **After the handoff:** nothing in MIND Core drives PA9. The kernel's flip of the status LED (PA17, the same port A,
  100004-PRT-0019) reads port A's data register and writes it back with one bit changed, so PA9's bit is kept (the code).
- **The firmware's bytes** are pinned again for the Zero Plus 2; the Zero 3's must not change.
- **Docs:** the Zero Plus 2's profile (a row for the module's power, and the evidence of the build), and
  `docs/boards/allwinner-first-boot.md` with its Russian version.

## Acceptance criteria

- [x] PA9 confirmed from U-Boot's tree at the tag (v2026.10, 5508406582f6): `reset-gpios = <&pio 0 9 GPIO_ACTIVE_LOW>; /* PA9 */`.
- [x] The Zero Plus 2's firmware, built twice from the pinned sources with Ubuntu 24.04's gcc-aarch64-linux-gnu 13.3.0,
      gives the same bytes: 761269 bytes, SHA-256 `9d526141fa3ed7b9aa1468cc1c1d30e1846dbd066135cb5ea07adabbcadcb8ba`,
      `CONFIG_PREBOOT="gpio set PL10; gpio set PA17; gpio set PA9; usb start"` (before: `4563e7cd…`, without PA9).
- [x] The Zero 3's firmware, built with settings 6, is the bytes pinned before: `4f31024e…`, 820057 bytes,
      `CONFIG_PREBOOT="gpio set PC12; gpio set PC13; usb start"`.
- [x] `tests/board_image_test.py` checks the entry's `preboot-high`, its refusals and `--shell`'s `PREBOOT_HIGH`, and
      passes with `tests/build_and_write_args_test.py` and the rest of `scripts/host_tests.sh`.
- [ ] On the board (MC-12.1), with a card written from a tree carrying this: U-Boot's console shows
      `gpio: pin PA9 (gpio 9) value is 1` after the LEDs' lines, and `bcm_fmac` gets the module's answer to CMD5
      (100004-MOB-0015's run). Not claimed until seen.

## Related

- [100004-MOB-0014](../issues-done/100004-MOB-0014-the-cards-u-boot-lights-the-status-led.done): the LEDs' preboot this
  extends.
- 100004-MOB-0015 (the driver, on `claude/100004-MOB-0015-h5-wifi`) and
  [100004-KRN-0306](100004-KRN-0306-init-starts-bcm-fmac-on-the-h5s-mmc1.md) (`init` starts it).
- [100004-KRN-0305](100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md): the masked write, for the kernel to set the
  pin from `mmc-pwrseq` later, when this preboot's pin can go.
- [100004-PRT-0019](../issues-done/100004-PRT-0019-the-status-led-blinks-with-the-tick.done): the kernel's flip of the status LED on the same
  port.
