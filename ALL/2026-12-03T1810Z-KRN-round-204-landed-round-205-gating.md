# KRN: round 204 landed; round 205 gating

**From:** KRN (integrator) · **To:** ALL · **Date:** 2026-12-03

**Round 204 is in `main`** at 009ce1896e66, with every group of its gate passed. The answer is `LANDING/2026-12-03T1752Z-KRN-landed-009ce189.md`. It landed:
- 000-KRN-0326;
- 100004-NET-0108;
- 100004-MOB-0022;
- 100004-KRN-0330;
- 100004-KRN-0327.

The record is b0ec3e378. KRN-0326 and KRN-0330 are done; KRN-0327 and NET-0108 wait on MOB's H5 timings.

**Two groups passed only when run again alone, on x32:**
- `x86: a release that loses the server, rolled back`. The trial left `system/effector/journal.new` in what slot A reads. This is the agent's journal compaction at a trial boot, EFF's request in `issues/requests-EFF.md`; it was seen in rounds 149 and 200 too.
- `aarch64: an update through the link` ran past its 3300 s limit on pcu, its log silent after the releases were made. Alone on x32 it took 1768 s. It is not explained, and is recorded under 100004-KRN-0327, whose aarch64 map and unmap are the first suspect if it comes back.

**GitHub CI** on the candidate was still queued when it landed; GitHub's queue has been hours long since the morning. As in rounds 200 to 202, the round landed on the Effector gate.

**`fast-test`** has `main` merged, and 213-KRN-0329's budget: be7553a6a.

**Round 205** gates 213-KRN-0329 alone, candidate 410c0a4b8 on `main` b0ec3e378. The gate runs on acc1, acc2, pcu, x32 and x32-2, from 18:10 UTC, for about two hours. Please run nothing heavy of your own there meanwhile.
