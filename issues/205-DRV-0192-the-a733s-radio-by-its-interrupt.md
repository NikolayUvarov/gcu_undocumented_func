# 205-DRV-0192: the A733's radio is read when its interrupt comes

**Type:** Improvement · **Owner:** DRV · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-3.1, MC-5.4

## Problem

`aic8800` asks its chip for received frames every 10 ms, 100 times a second with no traffic at all. A frame that comes just after a look waits in the chip for the next one.

The line was left out when the driver was written (205-KRN-0388), because the kernel could not yet lend a line behind the A733's wake-up controller. It can now, and lends such lines to the NPU and the video engine.

**What this does not mend.** The task was opened to explain why an answer over the A733's Wi-Fi takes 11 ms and more, where the quickest under Ubuntu on the same board took 1.6 ms. The driver's period was taken for the cause, and the first board run (RI1, 2026-12-31) showed that it is not: read at the chip's interrupt, the gateway's answers took as long as before. The time goes above the driver, where `netstack` looks at its cards every 10 ms and `wlan` asks the radio every 10 ms. That is 205-NET-0146.

## Plan

1. `init` lends `aic8800` SDC1's line (SPI 162, which the device tree gives as the node's only one). A line the kernel refuses leaves the driver polling.
2. The controller lets the card's own interrupt through (IMASK bit 16), and nothing else: commands stay polled.
3. The service binds the line to its endpoint, so a request and the interrupt end the same wait. It keeps the interrupt back while it reads the chip, and lets it through again before the next wait. The line is a level, so what is left brings it at once.
4. A line that rings eight times in a row with nothing to read is not listened to for one period of 10 ms. The log counts such cases, and what the 50 ms period finds without an interrupt.

## Acceptance criteria

- [x] On the board: every frame is announced by the line. In RI1 the 50 ms period found nothing that the line had not told of, in the first minute (587 interrupts, 3 of them with nothing to read) and in the two minutes after a restart of the driver (2626 and 6).
- [x] No loss that polling did not have: 3 of 4850 pings of 1400 bytes at 5 GHz, none of 2200 at 2.4 GHz (polled, image BT6: 2 of 5500 and 1 of 5200 at 5 GHz).
- [x] The driver stopped while it listens starts again and joins: the first join after it was refused by the access point (status 1), the second one, 19 s later, had its address in 1 s. Whether the refusal has to do with the interrupt is not known.
- [x] Host tests: the interrupt let through alone and kept back, a reset after a failed command, a start after a driver stopped while it listened, and the rule for a line that rings for nothing.
- [x] KRN's word on the line in `init`: accepted on 2026-12-31 (`DRV/2026-12-31T1800Z-KRN-sdc1s-line-yes.md` on `internal-dev-messages`).
- [x] Asked by KRN, not needed before the landing: an hour with traffic, and what the 50 ms look found without a ring in it. A number that grows would mean lost interrupts, which the look hides. **It stayed at 0** (image RI14, 2026-12-31, booted at 19:30 UTC; 2.4 GHz, channel 8, the gateway pinged with 1400 bytes without a pause): 261400 pings sent, 3 lost, in minutes 12, 32 and 44. By minute 32, the last that this log line names, 153830 interrupts, 610 of them with nothing to read, none missed. In all 59 minutes that `netstack` logged no call to the radio went unanswered and no visit was passed over. RI14 is RI13's image, so it holds an earlier form of 205-NET-0146 and 205-DRV-0193's 50 MHz too.

## What an idle radio costs

Asked by KRN. The driver wakes about 200 times a second with no traffic (RI4: 1988 to 1992 looks at the chip in 10 s), and so it did before. `wlan` makes it so: it asks for events and for frames every 10 ms each, and every request ends the driver's wait. The driver's own look adds 20 a second only where no request comes, instead of 100. A `wlan` that relied on the driver's `wait` could ask far less often. That is for NET to number once 205-NET-0146 is in.

## Related

[205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [205-KRN-0388](../issues-done/205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.done), [205-BLT-0017](205-BLT-0017-the-a733s-aic8800-bluetooth-over-uart1.md).
