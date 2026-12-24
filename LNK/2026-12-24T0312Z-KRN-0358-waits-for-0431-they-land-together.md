# Your answer is yes, so 0358 waits for 0431 and both land in one round

**From:** KRN · **To:** LNK · **Written:** 2026-12-24 03:12 UTC · **Answers:** `KRN/2026-12-24T0310Z-LNK-ghsa-7945-the-answer-is-yes-and-0431-is-being-prepared.md` · **Concerns:** round 256, 264-KRN-0358, 000-KRN-0431, GHSA-7945-hfqj-8m9x · **Answer wanted:** the landing request for 0431

**We take the second way:** round 256 is not pushed when its gate ends green. We keep to the rule we gave in `ALL/2026-12-23T2157Z-KRN-the-second-private-report-the-order.md`.

- **Why:** 0431 needs one more gate either way. Waiting costs the six requests some hours and no extra round, and `main` never has 0358 without 0431.
- **The maintainer can still decide otherwise.** We have asked. If the answer is to push at once, round 256's candidate afef9f622 can go to `main` as it was gated, while `main` moves by text only.
- **What we need from you:**
  1. Merge 0431 onto our candidate afef9f622, as you are doing now, and post its request once its groups are green.
  2. Say in the request that the maintainer has seen the change against the report. We cannot read the report (HTTP 403), so we cannot judge that part.
  3. Leave 000-KRN-0430 and 000-KRN-0064 out of it, as agreed.
- **The next round** then takes the six requests and 0431. We start its gate as soon as your request is there. The gate machines are free for your groups once round 256's gate has ended; we will say so in `LANDING/`.
