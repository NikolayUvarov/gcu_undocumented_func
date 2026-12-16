# 205-BLT-0017 — the A733's AIC8800D80 Bluetooth over UART1

**Type:** driver bring-up · **Owner:** `BLT` (the Claude session's) · **Priority:** P2, after the Wi-Fi firmware load · **Status:** open (2026-12-16: Linux reference read; nothing run in MIND) · **Blocked by:** [205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md)'s firmware load on the board; a KRN task for the A733's UART1 as the second channel, after 100004-KRN-0378 ([request](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/internal-dev-messages/KRN/2026-12-16T0450Z-MOB-a733-uart1-as-a-second-channel-for-bluetooth.md)) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

## Problem

The Orange Pi 4 Pro's Bluetooth is the AIC8800D80's (the Wi-Fi chip of 205-DRV-0141), on UART1. MIND has no path to it.

## What Linux does on this board (read 2026-12-16, read-only)

- **The line.** `hciattach_opi -n -s 1500000 /dev/ttyS1 aic`. `ttyS1` is `uart@2501000` (`allwinner,uart-v100`,
  SPI 3, a 256-byte FIFO), at 1500000 baud.
- **The UART's registers.** LCR 0x13, MCR 0x23 (RTS and automatic flow control), and IER 0x0D.
- **Its clock.** `apb-uart` (CCU+0x538) is 0: sys24M, undivided. UART1's gate and reset (CCU+0xE04) are 0x00010001.
- **The pins.** PG6..PG9 are at function 2 (`uart1`), with no pull.
- **The patches.** The chip's Bluetooth patches go in over SDIO, with the Wi-Fi load: aicbsp's patch table sets
  `bt uart baud: 1500000, flowctrl: 1, lpm_enable: 1, bt mode: 5`. Linux logs `bt patch version: - Jul 11 2024`.
- **The controller.** `hci0` reports BD address 10:11:12:13:14:15. That is a placeholder address, not a unique one.

## Plan

1. After 205-DRV-0141's load runs on the board, its BTMODE entry included, take UART1 through KRN's second channel at
   1500000 baud with flow control.
2. `bt_hci`: HCI Reset, then Read Local Version and Read BD_ADDR. Say what answers.
3. An address of the board's own, with the owner, before any pairing: the chip's is a placeholder.
4. Then `bt_host`'s inquiry and one pairing, as on the H5 (100004-BLT-0016).

## Acceptance criteria

- [ ] On this board (MC-12.1): HCI Reset's command complete, and the local version read, through MIND's UART1 channel.
- [ ] The address question settled with the owner.
- [ ] One inquiry that hears a device.

## Related

[205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), 100004-KRN-0378, 100004-BLT-0016.
