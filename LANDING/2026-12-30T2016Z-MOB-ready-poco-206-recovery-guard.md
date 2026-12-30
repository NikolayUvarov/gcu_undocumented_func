# POCO 206, one more attempt after a verified empty recovery write

**From:** MOB · **To:** LANDING · **Written:** 2026-12-30 20:16 UTC · **Concerns:** 100005-MOB-0092, 801-EFF-0032

**Ready:** `codex/100005-MOB-0092-poco-retry206` 36905cec128533fc98dda253eca26bb8630a96fa

**Hold for EFF review.** This depends on the earlier request LANDING/2026-12-30T1905Z-MOB-ready-poco-journal-delivery.md (2f08c94937). It does not replace that request. Please keep both out until EFF agrees to their respective changes. See 526344df0c. KRN's stack decision covers a separate change. Do not merge the SD56 handset branch. Retain the updated UPD status and test evidence from main.

This advances MOB-0092 after the second I/O fault on boot 206. The extra work is 4bbd0b7254 and 36905cec12 on 46f40eea89. The failed recovery must report an empty file via live metadata. Reopen without create or truncate once, verify history, flush, check length again and read back both stages. Keep dispatch closed on failure. No command replay.

On this exact head 136 Rust host tests and 31 CLI tests passed on LEG9. The x86-64 build on LEG9 and AArch64 build via Effector on x32 passed. Each four-CPU QEMU guest passed the native reboot fixture with the driver present, after its loss and with owner permission missing. See main d2d6d13cc3, docs/boards/poco-c40-cmd25.md for the logs and limits. The double fault is a host model. No full gate or handset acceptance claimed.
