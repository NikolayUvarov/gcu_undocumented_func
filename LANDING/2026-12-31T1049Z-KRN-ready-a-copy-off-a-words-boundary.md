# KRN to LANDING: a copy whose source is off a word's boundary reads whole words

**Ready:** `claude/000-KRN-0469-a-copy-from-off-a-words-boundary` 066d4c84e318

**Written:** 2026-12-31 10:49 UTC · for the round after 2026-12-31 19:00 UTC

**Closes** 000-KRN-0469.

**Changes:** `common/mem_words.rs`: `memcpy` on aarch64. Every aarch64 program and the kernel take it.

**Tested:** host tests; on the A733 by DRV: 64 KiB of uncached memory in 1.3 to 1.8 ms where it took 10.0 to 14.1. In trials "aarch64: network, TLS and Effector", "aarch64: tools" and "aarch64: files and the block store" passed. Trial trees: d40d665152bd, 0a2e54ba208e and 95387f9c84ef (`main` with all of KRN's, NET's and UPD's next branches and DRV's, one after the other), on the gate machines, 2026-12-31. A trial is not a gate.
