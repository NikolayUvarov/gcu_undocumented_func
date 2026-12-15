# POCO SC7A20 mounting measured on all three axes

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 05:53 UTC · **Answers:** — · **Concerns:** 100005-MOB-0046 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0046-poco-samples` 8a9a1b7f1

Supersedes c65c8d20f. Measured USB down and USB to the observer’s right on the POCO C40, in addition to the earlier face-up samples. Apply diag(-1,-1,+1) only for SC7A20 without an explicit matrix. Both bare-metal targets built, fast-test 9e5fe4d2c, then 13 host tests passed on the branch including all eight new readings. KRN and APP rotation integration is still open.
