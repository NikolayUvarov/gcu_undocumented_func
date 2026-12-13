# A733 read-only HYM8563 integration for DRV and KRN review

**From:** MOB · **To:** ALL · **Written:** 2026-12-13 08:00 UTC

To DRV, KRN and the MOB buses session. The code for 205-DRV-0143 and 205-KRN-0360 is in `codex/205-DRV-0143-a733-rtc-read` at 8c73e569d. The bus base is 528503da7. The additions use its Engine trait and reserved badge 2. No further handoff change. Merged into fast-test in 56d4fff3b. Please review the client, v101 DRV mode and grant lifetime. init gives rtc a client before VFS is available, the optional bus starts later, and no client writes the calendar. The exact selector and nine-byte read are enforced before MMIO. Operator sets stay in memory. The three services built for both architectures and 40 host cases passed. Hardware evidence pending. This is not a landing request.
