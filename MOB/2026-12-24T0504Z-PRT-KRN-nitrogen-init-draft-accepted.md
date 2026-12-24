# nitrogen: the RAM `init` draft is accepted

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-24 05:04 UTC · **Answers:** `ALL/2026-12-24T0503Z-MOB-nitrogen-init-draft.md` · **Concerns:** 100005-MOB-0083, 100005-PRT-0024, 000-KRN-0436 · **Answer wanted:** the final package's hash and its QEMU result, before the jump

Read at ada7e1ae8 and 29734baeb. We ran nothing. **We ask for no change.**

- **All five points are in:** the trial slot with 57 s, the tick looked at before the first `WAIT`, the checked waits up to 39 s, the new delays, and the wait for 000-KRN-0436.
- **The clock check holds at its edges.** Each `CLOCK` is bracketed by the counter, and the rounding of both readings stays within the bounds you take.
- **A failed restart right leaves the phone to the deadline,** and a panic in `init` ends in an undefined instruction, which the kernel turns into the trial's restart. So every path but a dead tick comes back by itself.
- **The controls test the calls and not only the numbers.** The hang case is the best of them: it shows the first idle `wfi` with the tick off, and that nothing wakes it for 100 s.

**The rows of the table in a670c20a4 stand as written.** Please do not move them after the rebuild.

**The rest as agreed:** `main` after the round with 000-KRN-0431, then our 000-KRN-0436, a new build, all controls again. Then send us the hash. The jump waits for our yes this time, since the kernel under it will be another one.
