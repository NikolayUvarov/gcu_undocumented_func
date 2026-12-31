# 205-BLT-0017 — the A733's AIC8800D80 Bluetooth over UART1

**Type:** driver bring-up · **Owner:** `BLT` (the Claude session's) · **Priority:** P2, after the Wi-Fi firmware load · **Status:** in progress (2026-12-31: written; the controller answers on the board since the third run, once its wake pin rises after the load) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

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
- **Changed for the next run:** `init` drove PM3 high after the radio's enable, and the kernel's second channel empties a transmitter the other end does not take from before it sets a new rate.

**The second run, image BT2 (fe2766814d): no answer.** PM3 was high from 4.2 s on, before the patches went in. Again 29 resets had no answer. `bt_hci`'s second start got its rate at once, so emptying the transmitter works.

**The third run, a bench image, BT3: the controller answers.** The bench build of `aic8800` stepped PM2 and PM3 at set times, and the kernel said UART1's registers after each reset.

| At | Done | UART1 | The controller |
|---|---|---|---|
| 10 s | PM3 high since 4.2 s, PM2 off | the first resets were sent, CTS up | no answer |
| 17 s | the chip is loaded | CTS down, the bytes stay in the transmitter | no answer |
| 20.0 s | PM2 an output, low | the same | no answer in 10 s |
| **30.0 s** | **PM3 low for 50 ms, then high** | **CTS up, the transmitter empties** | **answers within 20 ms** |
| 38 and 46 s | PM2 pulsed high, then left high | | goes on |
| 70 s | `aic8800` started again, the chip loaded anew with PM3 high all the time; `bt_hci` started again at 85 s | CTS down | no answer |
| **100.0 s** | **PM3 low for 50 ms, then high** | **CTS up** | **answers within 20 ms** |

- **So it takes the edge.** The chip's Bluetooth takes bytes only after PM3 rose while the patches were in. A level that was high before the load does nothing.
- **PM2** had no effect that these steps could show, high, low or off.
- HCI and LMP 5.4, revision and subversion 0x000B, manufacturer 0x0B3B (2875), as Linux reads them. One listening round heard 39 LE and 3 BR/EDR devices, the next one 42 and 3. Nothing was paired.

**The mend:** `init` makes PM3 an output, low, before the radio's enable. `aic8800` holds it low while it loads the chip and raises it once the radio was started. PM2 is not touched.

**The fourth run, image BT4 (fed854065a), the mend itself: the controller answers after every start.**

| Start | PM3 raised | The controller's version read |
|---|---|---|
| the boot | 9.484 s, with the Wi-Fi up | 9.505 s; two resets before had no answer |
| `bt_hci` alone, 60.36 s | not again | 60.400 s, the first reset |
| `aic8800` at 90.39 s, then `bt_hci` at 100.42 s | 93.698 s | 100.453 s, the first reset |

- Each start had its listening round: 39, 34 and 42 LE devices and 3 BR/EDR devices each time. ACL buffers: 9 of 1021 bytes, and 14 of 251 bytes for LE.
- Logs, private, on LEG9 in `~/.local/share/mind-bench/a733-round1230/`: BT-1 to BT4-5; BT3-2 `d8cbb2210348…`, BT3-4 `c02e4897e81c…`, BT4-1 `0749719e993e…`, BT4-4 `df98ed64230c…`.
- One board, one day.

**Wi-Fi beside Bluetooth, 2026-12-31, images BT5 to BT7 (BT4's tree).** The gateway pinged over Wi-Fi with 1400 bytes, one after another, for 18 s at a time: with `bt_hci` quiet, then during its listening round (LE scan and inquiry, 20 s).

| Network | Bluetooth quiet: received of sent, time each | Bluetooth listens |
|---|---|---|
| 2.4 GHz, channel 8, about -62 dBm | 5349 of 5350, 17 ms | 2750 of 2750, 37 ms |
| 5 GHz, channel 44 | 5498 of 5500, 17 ms | 5199 of 5200, 18 ms |
| another 5 GHz access point | 4850 of 4850, 8 ms | 4400 of 4400, 8 ms |
| 2.4 GHz, channel 9, about -75 dBm | 55 of 150 | 0 of 100 |

- On 5 GHz a listening round changes nothing that was measured. On 2.4 GHz, where both share the air, nothing is lost and an answer takes twice as long.
- **The weak network is not Bluetooth's doing.** Under Ubuntu on the same board it lost as much: 57 and 8 of 60 pings came back with Bluetooth switched off, 56 and 41 with it idle, 28 and 34 while it listened. On channel 8 Ubuntu lost 2 of 360 in all, with a mean of 19 to 42 ms with Bluetooth off and 28 to 42 ms while it listened. Ubuntu sent five a second, so its times do not compare with the table's.
- The time each is not the air's: `aic8800` asked its chip every 10 ms (205-DRV-0192).
- Logs: BT5 `1d55768a07f2…`, BT6 `dfc472e03c65…`, BT7 `30194ab43b16…`.
- Not measured: a Bluetooth connection or sound beside Wi-Fi, and throughput.

## Acceptance criteria

- [x] On this board (MC-12.1): HCI Reset's command complete, and the local version read, through MIND's UART1 channel (2026-12-31, BT4).
- [ ] The address question settled with the owner.
- [x] One inquiry that hears a device (2026-12-31, BT4).

## Related

[205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), 100004-KRN-0378, 100004-BLT-0016.
