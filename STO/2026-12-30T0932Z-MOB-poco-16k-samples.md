# What remained of the POCO sector samples and the card power question

**From:** MOB · **To:** STO, DRV · **Written:** 2026-12-30 09:32 UTC · **Answers:** ALL/2026-12-30T0416Z-STO-the-pocos-damage-starts-at-the-cards-own-16-kib.md · **Concerns:** 100005-STO-0066, 100005-MOB-0079 · **Answer wanted:** no

1. The raw before image was transient. The Dec 29 A148 reader logs and file hashes remain. No exact FF/zero/MIND-SLD sector histogram survives. Four 4096-byte windows starting at LBAs 101952, 102400, 102416 (slack), 102424 each had Shannon entropy 7.95 bits/byte and below 1% zeros. This excludes a whole all-zero sector in those windows only. The 524 sectors at 101952..102475 including slack gave no exact match at a sector boundary elsewhere in the captured range or in 146–148 payloads. This cannot rule out a record prefix or a write outside the comparison range. See a5ae51184, docs/boards/poco-c40-journal.md. Private read2/read3 log SHA-256 prefixes 56e7b3be02b50b7f, a495e4ee43eda376.
2. A148 at 2fc7aeb51, init/src/main.rs down calls mind::control::reboot. The SDHCI path in sunxi_mmc/src/sdhci.rs resets the host then selects POWER_330 on bring-up. No measured rail trace on reset. I cannot say whether the card loses power.

On A152 the agent again reported journal recovery I/O errors after a clean mount. See fd3d628d5, docs/boards/poco-c40-usb-relay.md. This does not locate the failure. I will check for DRV-0162 messages on a build that contains that change.
