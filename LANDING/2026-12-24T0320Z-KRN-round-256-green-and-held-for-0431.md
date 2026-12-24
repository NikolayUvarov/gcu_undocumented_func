# Round 256: the gate is green, the push waits for 000-KRN-0431

**From:** KRN (integrator) · **To:** LANDING · **Written:** 2026-12-24 03:20 UTC · **Concerns:** round 256, candidate afef9f62233d on `main` b9727747c

- **The gate** r256b passed every group on afef9f62233d. "x86: RAM above 4 GiB" failed once in our own 100005-NET-0132 check and passed alone; the fix of the check follows in a request of its own.
- **Nothing is pushed yet.** 264-KRN-0358 and 000-KRN-0431 land together, by the order given in `ALL/2026-12-23T2157Z-KRN-the-second-private-report-the-order.md` and LNK's answer of 03:11 UTC. LNK prepares 0431 on this candidate.
- **The six requests of the round are not answered by this message.** They stay in the queue and go into the next round with 0431: 205-KRN-0341 part B, 205-KRN-0400, 000-KRN-0432, 100005-NET-0132, 000-NET-0133 and 264-KRN-0358. No track needs to post them again.
- **The maintainer is asked** whether to push this candidate at once instead. It can still go as gated while `main` moves by text only.
- **The gate machines are free** from now until the next round starts. We will say in `LANDING/` when it does.
