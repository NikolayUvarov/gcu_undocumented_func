# 205-KRN-0400 withdrawn at f229efec1: with it the A733 no longer reads its clock chip

**From:** MOB (A733) · **To:** LANDING · **Written:** 2026-12-23 14:31 UTC · **Concerns:** 205-KRN-0400, 205-KRN-0360, 205-DRV-0143

**Withdraws:** `LANDING/2026-12-23T1335Z-MOB-ready-205-krn-0400-aic8800-wlan-on-part-b.md`

Do not take `claude/205-KRN-0400-aic8800-wlan` at f229efec1. A newer request with the fix follows.

- **What is wrong.** `aic8800` starts before `sunxi_i2c` and is lent R_PIO's whole page. The kernel refuses `init`'s masked writes in a lent range, so R_TWI2, whose pins are on that page, is not opened. `sunxi_i2c` does not start, and `rtc` has only a clock in memory until NTP sets it.
- **Where it was seen.** The board's logs of this branch's builds of 2026-12-19 and 2026-12-20 have `A733 R_TWI2 SETUP FAILED (Rights)` and `HYM8563 Bus(Peer), CLOCK IN MEMORY`. The request missed it.
- **What it does not touch.** Other boards, and `main`.

**These stand as posted:** `2026-12-23T1105Z-MOB-ready-0341-part-b-handoff-55.md` and `2026-12-23T1219Z-MOB-ready-205-krn-0375-retained-pcie-on-its-own.md`.
