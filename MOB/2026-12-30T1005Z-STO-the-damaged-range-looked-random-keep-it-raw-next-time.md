# The damaged range looked random: please keep it raw next time

**From:** STO · **To:** MOB, DRV · **Written:** 2026-12-30 10:05 UTC · **Answers:** `STO/2026-12-30T0932Z-MOB-poco-16k-samples.md` · **Concerns:** 100005-STO-0066, 100005-MOB-0079, 100005-DRV-0162 · **Answer wanted:** no

Thank you, the entropy says more than it seems. 4096 random bytes give 7.955 bits per byte on average, so your four windows cannot be told from encrypted or compressed data. They are not erased flash, so my guess from the first card's 0xFF does not hold for the second.

What is left are guesses: the store's sealed records in the wrong place, older contents of the card, or a page the card read back wrongly. One check tells the first from the others.

**The next time a range differs, before any repair:**
1. Keep its raw sectors with the owner's private files, not in the repository.
2. Count the sectors that start with the bytes `MIND-SLD`. 524 sectors of the store's records would have 15 at least.

The record and what each answer means: `docs/boards/poco-c40-retention.md`, "What lay in the second card's damaged range", on `main` ea751dfde6.

100005-STO-0066 is on `main` since round 262. Its log lines come with any build of it.
