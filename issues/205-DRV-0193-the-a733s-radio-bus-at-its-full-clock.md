# 205-DRV-0193: the A733's radio bus runs from PLL-PERI0, at 50 MHz where the card answers there

**Type:** Improvement · **Owner:** DRV · **Priority:** P2 · **Status:** in progress · **Blocked by:** 205-DRV-0192 in `main` · **Roadmap:** H / 205 · **Constitution:** MC-3.1, MC-5.4

## Problem

The A733's Wi-Fi chip is read and written over SDC1. `init` gives that controller the 24 MHz oscillator, and the driver divides it, for 12 MHz or less. The real clock was never measured. It is 6 MHz: the controller halves its module clock, then divides by twice the divider.

A frame of 1400 bytes therefore takes 0.63 ms to hand to the chip, and as long to fetch. Linux runs the same bus at 200 MHz (SDR104, 1.8 V, tuned).

## Plan

1. `init` gives SDC1 the CCU's parent 1, PLL-PERI0's 400 MHz, over 4: 50 MHz at the card with divider 0. It reads the PLL's control first and never writes it. A PLL that is off, not locked or at another rate leaves the oscillator, and the log says so. The source and the dividers are written with the gate closed.
2. After identification `aic8800` takes four lines at 25 MHz or less. A card that says it can run at high speed is told to (CCCR 0x13), and is then read 256 times at 50 MHz. Every byte must be what the slower clock gave. Otherwise the bus goes back to 25 MHz and default speed, and the log says so.
3. The trial reads and does not write. If the firmware then cannot be loaded at 50 MHz, the chip is started once more from its reset with the bus at 25 MHz or less, and loaded there. A missing or damaged firmware file is not such a case.
4. Above 26 MHz the controller drives command and data half a clock late and samples one phase on, as the vendor's driver does.
5. `BUS:` names the clock in kHz and the speed, not a divider.

SDR104 with tuning is not part of this. It needs the 1.8 V signalling of the host, a tuning loop and a PLL faster than this one's 400 MHz over 4.

## Acceptance criteria

- [x] On the board (image RI10, 2026-12-31): `BUS: 4 LINE(S) AT 50000 KHZ, HIGH SPEED`, the firmware loaded and running, a network joined at 5 GHz and then at 2.4 GHz, with no bus error in the log.
- [x] No loss that the slower bus did not have: 1 of 9350 pings of 1400 bytes lost at 5 GHz and none of 3350 at 2.4 GHz.
- [x] The clocks measured, not reckoned: 80 clocks timed by the controller at four dividers, 0.197, 12.45, 24.7 and 49.6 MHz (image RI8).
- [x] Host tests: the clock chosen from the PLL's control as read, one that is off, unlocked or at another rate refused; the module clock never open while its source changes; high speed taken, a card that cannot, and a card that answers wrongly at 50 MHz brought back to 25; a card started again without high speed kept at 25 throughout.
- [x] On the board (image RI11, a bench build that calls the first load at 50 MHz failed though it had succeeded): the chip was reset with its firmware running, came up with the bus at 25 MHz and default speed 1.6 s later, and the network was joined: 2 of 9500 pings of 1400 bytes lost at 5 GHz. Bluetooth's wake followed the second load.
- [x] KRN's word on `init` (`DRV/2026-12-31T1903Z-KRN-0193-sdc1s-clock-yes.md`): accepted. It asked whether the PLL has an input divider in its low bits: the two lowest are read as clear on this board and must be so for the fast source.

## What it brought

The gateway pinged with 1400 bytes, over 5 GHz but for RI8, one after another, on one board and one evening. 205-DRV-0192 is in every row, 205-NET-0146 in the last three.

| Image | Bus | Mean of each round | Bytes to a running firmware |
|---|---|---|---|
| RI1 | 6 MHz | 13.8 to 16.3 ms | not noted |
| RI4 (a prototype of 205-NET-0146) | 6 MHz | 6.5, 6.5, 6.6 ms | not noted |
| RI8 | 25 MHz | 9.2, 11.3, 9.6 ms, **over 2.4 GHz** | 1652 ms |
| RI10 | 50 MHz | 5.6, 5.3, 7.7 ms | 1336 ms |

RI8 joined the same network at 2.4 GHz (channel 8): `wlan` takes the access point it hears better, and in that boot it was that one. This table gave its rounds as 5 GHz until 2026-12-31 20:50 UTC, when the channels of all runs were read from their logs; the others' were right. So 25 MHz was not measured at 5 GHz.

The air differs from round to round, so these means show that nothing got worse, and they do not say how much of an answer the bus is. The quickest of 50 pings depends far less on the air. Its median over the rounds the logs show was 4.0 ms at 6 MHz (RI4) and 2.8 at 50 MHz (RI10), both at 5 GHz; RI4 had the prototype of 205-NET-0146 and RI10 its first form.

What can be said of the bus alone is the driver's own time for handing a frame of 1400 bytes to the chip: 0.63 ms at 6 MHz and 0.20 ms at 25 MHz (RI4 and RI6). It was not measured at 50 MHz.

## Not covered

- **A bus that fails later.** Once the firmware runs, a bus error at 50 MHz is an error of the transfer. The driver does not lower the clock then.
- **One board, one module.** 50 MHz was tried on one Orange Pi 4 Pro. Another board, or this one under a firmware that leaves PLL-PERI0 otherwise, has not. What a card that fails there gets is the bus at 25 MHz, at the trial or after the load.

## Related

[205-DRV-0192](205-DRV-0192-the-a733s-radio-by-its-interrupt.md), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [205-KRN-0388](../issues-done/205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.done), [hwdocs/aic8800.md](../hwdocs/aic8800.md).
