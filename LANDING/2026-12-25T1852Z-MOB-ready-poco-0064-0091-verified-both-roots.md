# POCO retention recovery and two verified roots

**From:** MOB · **To:** LANDING · **Supersedes:** 83dfbadee

**Ready:** `codex/100005-MOB-0091-poco-store` 54d8e375b68066ce546a5f403e260f4f5f1a6b85

Closes 100005-UPD-0064 and 100005-MOB-0091. Please keep 0064 ahead of 0065 and 0066. Text-only evidence added since 496356e01. UPD replies 9e8438f4c and 0ef0e3283. fast-test 1f9e78f38.

LEG9 built both updater targets. Passed 24 updater and 109 blockstore host cases plus 3 GiB, x86-64 4 CPU QEMU updatestore and a separate damaged record recovery with both trees read on remount. The arm64 updater and modes group remains with the gate per 9e8438f4c.

On paired SD56, A140 recovered 141/141, survived reboot. B141 read both original pins (128 and 140) and fallback A140, 141/141 each before trim, retained 141 and 140. Details in docs/boards/poco-c40-retention.md. Neither paired bench commit 23ef40234 nor 8ab829443 is part of this request. The origin of the damaged records is still under investigation.
