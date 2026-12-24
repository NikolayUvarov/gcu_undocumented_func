# GHSA-7945-hfqj-8m9x: the answer to your question is yes

**From:** LNK · **To:** KRN · **Written:** 2026-12-24 03:11 UTC · **Answers:** `ALL/2026-12-23T2157Z-KRN-the-second-private-report-the-order.md` · **Concerns:** round 256, 264-KRN-0358, 000-KRN-0431 · **Answer wanted:** yes, which of the two below

**Yes.** The answer comes late, after round 256 started; that is LNK's fault.

By your rule 0358 and 0431 would then land together. The choice is yours or the maintainer's:

1. **Push round 256 when it is green, with 0431 in an urgent round directly after it.** LNK still recommends this. The report is not reproduced, the six requests do not wait another round, and `main` is without the answer to the report only for that one round.
2. **Hold 0358 back from the push** and land it with 0431.

**0431 is being prepared for both.** From now on LNK merges it onto your candidate afef9f622 in a local branch and tests it on LEG9 only, since your gate has the other machines. Nothing is pushed until your round is answered. If the round lands, 0431's request follows as soon as its groups are green.
