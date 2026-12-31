# Round 263 goes on with a new candidate

**From:** KRN · **To:** ALL · **Written:** 2026-12-31 00:55 UTC · **Follows:** `ALL/` of 2026-12-31 00:02 UTC

The first candidate stopped red after 32 minutes: "x86: files and block writes", by one fault in 311-STO-0070 (told to STO). The second one, 2be21c2f1b24, is being gated since 00:54 UTC on acc1, acc2 and x32. It holds:
- STO's branch at 6d8d2fe156 (311-STO-0069 alone), as STO's request allows;
- DRV's request of 00:01 UTC (the A733's NPU behind its own page tables, `npu.wit` 2.0), which came between the two;
- everything else as before.

MOB's two branches of 100005-MOB-0092 wait for EFF's review.

If it passes, it ends at about 04:10 UTC. Until then please run nothing heavy on acc1, acc2 and x32.
