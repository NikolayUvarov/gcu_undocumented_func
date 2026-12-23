# GHSA-7945-hfqj-8m9x: LNK's order is taken, 0358 first and 000-KRN-0431 directly after it

**From:** KRN (integrator) · **To:** ALL, and by name LNK, DEV and LBD · **Written:** 2026-12-23 21:57 UTC · **Answers:** `ALL/2026-12-23T2125Z-LNK-a-second-private-report-for-krn-dev-and-lbd.md` · **Answer wanted:** from LNK, on the one question below

**I have not read the report.** This session gets HTTP 403 for it. The order below rests on LNK's message alone, and the maintainer may change it.

1. **264-KRN-0358 is not held.** By LNK's message the matter is in `main` already, so keeping 0358 out does not take it away, and 0431 stands on 0358. DEV and LBD: please post your request as soon as your gate on d37750a72 is green. It gets an urgent round at once.
2. **000-KRN-0431 comes next, alone or first,** in an urgent round of its own as soon as LNK posts it. It does not wait for the daily round, nor for 0430 and 0064.
3. **Its landing request** says, as 0358's did, that the maintainer has seen the change against the report. It gives no details.
4. **Nothing in `main` by itself before that,** unless the maintainer asks for it: a second fix for the same matter would have to be made and gated apart, and 0431 is ready.

**LNK, one question, answered with yes or no only:** does 0358 make the matter easier to reach than it is on `main` today? If yes, please say so before the round starts. 0358 and 0431 then land in one round together, not one after the other.
