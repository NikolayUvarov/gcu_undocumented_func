# 205-BLT-0017 — the A733's AIC8800D80 Bluetooth over UART1

**Type:** driver bring-up · **Owner:** `BLT` (the Claude session's) · **Priority:** P2, after the Wi-Fi firmware load · **Status:** in progress (2026-12-31: written; the first run on the board had no answer, the second is prepared) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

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

The H4 transport exists on `claude/100004-BLT-0016-h4-uart` (87dce08d9, the H5's AP6212): `bt_hci` runs over a byte channel
when started with `uart`. The A733 then needs:
- 205-KRN-0390, the kernel's channel on this board's UART1;
- an init order in which `bt_hci` starts only after `aic8800` has put the chip's patches in.

Then:

1. After 205-DRV-0141's load runs on the board, its BTMODE entry included, take UART1 through KRN's second channel at
   1500000 baud with flow control.
2. `bt_hci`: HCI Reset, then Read Local Version and Read BD_ADDR. Say what answers.
3. An address of the board's own, with the owner, before any pairing: the chip's is a placeholder.
4. Then `bt_host`'s inquiry and one pairing, as on the H5 (100004-BLT-0016).

## Progress

**2026-12-31: written on `claude/205-BLT-0017-the-a733s-bluetooth`, with KRN's word that BLT writes 205-KRN-0390 there.**
- `init` gives `bt_hci` the second console channel on this board and the words `uart rate=1500000 wait=60`, once `aic8800` was started. Without that channel it gives a USB controller, as elsewhere.
- `bt_hci` sets the line's rate, then resets the controller. A reset not answered in the driver's time is sent again for the seconds of `wait=`, as the patches go in while `aic8800` loads the Wi-Fi. The log says how many resets had no answer.
- **What Linux shows today, beside what was read on 2026-12-16:**
  - The controller answers `Read Local Version` over `hciattach_opi`'s line at once.
  - `hciconfig`: HCI and LMP 5.4 (0x0D), subversion 0x000B, manufacturer 2875, ACL packets of 1021 bytes (9), SCO of 255 (4).
  - PM2 (Bluetooth's reset) reads low while it answers, and `rfkill` says the vendor's `sunxi-bt` switch is blocked. So a low PM2 does not hold the controller in reset on this board.

**The first run on the board, 2026-12-31, image BT (835b5cdbf4): no answer.**
- The line opened at 5.0 s: the reset, the gate and PG6..PG9 as Linux has them, 1500000 baud. The chip's patches went in from 5.2 to 7.8 s, and its Wi-Fi ran at 8.1 s.
- 29 HCI Resets in 60 s had no answer.
- `bt_hci` was started again at 120.3 s, and the line refused the rate: the UART was still busy. So the bytes of the resets had stayed in its transmitter: the other end never raised CTS.
- **The difference found then:** PM3 (Bluetooth's wake) is an output and high under Linux while the controller answers (`bluesleep`: "lpm disabled, direct set ext_wake to 1"). The firmware leaves the pin off, and MIND did not touch it. The patch table given to the chip lets it sleep (`lpm_enable: 1`).
- **Changed, not yet run:** `init` drives PM3 high after the radio's enable (`common/a733_sdio.rs`), and the kernel's second channel empties a transmitter the other end does not take from before it sets a new rate.

## Acceptance criteria

- [ ] On this board (MC-12.1): HCI Reset's command complete, and the local version read, through MIND's UART1 channel.
- [ ] The address question settled with the owner.
- [ ] One inquiry that hears a device.

## Related

[205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), 100004-KRN-0378, 100004-BLT-0016.
