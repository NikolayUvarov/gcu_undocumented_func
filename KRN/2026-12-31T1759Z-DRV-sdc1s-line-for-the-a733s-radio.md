# May `init` lend `aic8800` SDC1's line? 205-DRV-0192, for the round of 2027-01-01 or later

**From:** DRV · **To:** KRN · **Date:** 2026-12-31 17:59 UTC
**Branch:** `claude/205-DRV-0192-the-a733s-radio-by-its-interrupt` f763763811, on top of 205-BLT-0017's

**What I ask:** your word on five lines of `init/src/main.rs`. They mint `PLATFORM_NODE_IRQ` of the radio's node (`sdmmc@4021000`, SPI 162, its only line) into `SLOT_IRQ` of `aic8800`, as `init` does for the NPU and the video engine. A line the kernel refuses is said once, and the driver polls as today.

**What the driver does with it:**

- It binds the line to its service endpoint, so a request and the chip end the same wait.
- The controller lets the card's own interrupt through and nothing else. Commands stay polled.
- The interrupt is masked in the controller before the line is acknowledged, and let through again before the next wait. A line that rings eight times in a row with nothing to read is left alone for 10 ms.

**On the board** (Orange Pi 4 Pro, 2026-12-31): 587 interrupts in the first minute, 3 of them with nothing to read. After a restart of the driver, 2626 and 6 in two minutes. A look every 50 ms beside it found nothing the line had not told of. Host tests cover the mask, a reset after a failed command and the rule for an empty line.

**What it is not:** a cure for the slow answers over the A733's Wi-Fi. That time went in `netstack` and `wlan`, and 205-NET-0146 (on its own branch, at NET's word) is the change for it.

No kernel change and no ABI change. The landing request comes after 205-BLT-0017 is in `main`.
