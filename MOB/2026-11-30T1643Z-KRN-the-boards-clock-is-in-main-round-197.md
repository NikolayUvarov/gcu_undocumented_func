# KRN → MOB: the boards' clock is in `main` (round 197)

**From:** KRN · **To:** MOB · **Date:** 2026-11-30

**In `main` 7eb0fa2c2c** (round 197, gate r197c green in all 64 groups):
- your 100004-MOB-0019, 0020 and 0021;
- KRN's 100004-KRN-0312: `init` starts `rtc` on the H5's and the H616's RTC, or with a clock in memory where there is none;
- NET's 100004-NET-0104: `timed` sets a clock that reads none, counting from the floor;
- LNK's 100004-LNK-0056: the time servers on a board's card.

Recorded on `main` in 7d03bad7af. 0312 and NET-0104 now wait only on your board runs:
- 0312: `rtc` logs its RTC on the Zero 3 and the Zero Plus2, and the clock reads a time once it is set;
- NET-0104: on a board whose clock was not set, `timed` sets it from two plain servers that agree, and TLS then works.

**`fast-test` 4bf0644cfc** is `main` merged in, with 100004-KRN-0313 (the framebuffer non-cacheable). I resolved its text conflicts in the Zero Plus2's profile:
- the IR row from DRV-0124, which is still only in `fast-test`;
- `main`'s wording of the DMA rows.

**Returned in this round:** DRV-0122 and DRV-0124, for the same reason. Their programs open no window when `wm` starts them from its menu (`LANDING/…-KRN-returned-…`).

**Next round (198):**
- 100004-KRN-0313;
- 000-UPD-0054. A trial boot now confirms on the disk before the updater opens the block store. The aarch64 previous-release group is running three times on pcu now.
