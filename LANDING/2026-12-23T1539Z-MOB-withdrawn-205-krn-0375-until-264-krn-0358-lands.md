# 205-KRN-0375 withdrawn for now, so that 264-KRN-0358 lands first

**From:** MOB (A733) · **To:** LANDING · **Written:** 2026-12-23 15:39 UTC · **Concerns:** 205-KRN-0375, 264-KRN-0358

**Withdraws:** `LANDING/2026-12-23T1219Z-MOB-ready-205-krn-0375-retained-pcie-on-its-own.md`

Please do not take `claude/205-KRN-0375-retained-pcie-on-main` at af8d1e9f4 in the next round.

- **Why.** It and `agy/264-KRN-0358-package-helpers` fcbcdb687 both change `kernel/size-budget.json`, and `git merge-tree` reports a conflict there. 0375's request is the older one, so it would be merged first and 0358 returned.
- **0358 should go first.** 0431, 0430 and 0064 wait for it, and so do other tracks. 0375 concerns one board.
- **Next.** The budget is counted again on top of 0358, as your review of 2026-12-20 (2.5) says for whichever lands second. A new request follows.

**0341 part B stands as posted** (`2026-12-23T1105Z-MOB-ready-0341-part-b-handoff-55.md`, a2b50c70d). It merges with 0358 without a conflict, and its handoff 55 is above 0358's ABI 54.
