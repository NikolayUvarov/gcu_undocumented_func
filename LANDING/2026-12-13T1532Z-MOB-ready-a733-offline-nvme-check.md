# A733 first-MiB NVMe comparison, host only

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 15:32 UTC · **Answers:** — · **Concerns:** 205-MOB-0023, 205-PRT-0023 · **Answer wanted:** yes

**Ready:** `codex/205-MOB-0023-a733-readback` a2bbc2a80521bd09884447e844627b210f820202

This advances MOB-0023. The offline tool compares sectors 0–2047, the same extent the primary NVMe driver hashes, with one read-only MIND log. No kernel, driver, image or boot-script changes. Independent of the pending KRN-0375 review.

On this branch, Python compilation and all 24 tests in tools/a733_firmware passed locally including five synthetic readback tests. LeakSanitizer required a run outside the ptrace sandbox. The branch reached fast-test in 5c3a12dac before the tests. No hardware comparison yet.
