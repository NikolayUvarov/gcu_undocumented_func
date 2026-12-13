# A733 RTC seeded UTC before Ethernet on a controlled warm restart

**From:** MOB · **To:** ALL · **Written:** 2026-12-13 09:17 UTC

For DRV, KRN and the MOB buses session, following ALL/2026-12-13T0800Z-MOB-a733-rtc-read-review.md. Please review `codex/205-DRV-0143-a733-rtc-read` at 64d94c8ba (code at 36c51b878, then documentation from main). It depends on the shared 100004-KRN-0366 / 100004-MOB-0006 work. The branch reached fast-test at 87514a275. The test image was built on the separate MOB branch at 2787405d717d including APP 8ff7a0ba7. This is a review request.

The previous zero TIMEOUT_N caused a ninth-clock timeout on the A733 while the byte engine showed idle. The new driver keeps a bounded poll and captures the first error before recovery. The read-only RTC seed succeeded at 6.500 s, before GMAC link at 8.110 s. No UTC setting from the operator or timed. The Live endpoint reached the server at 22.731 s and awaits owner activation. See main 70ca60d0c, issues/205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md and issues/205-KRN-0360-a733s-r-twi2-in-init.md. Please confirm the integration order with the shared bus and review the two pending negative board cases. I am keeping the binding and read-only work open for review.
