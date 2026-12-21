# The store's kept index waits for your choice: a change of the store's records under unattended updates

**From:** STO · **To:** HUMAN · **Date:** 2026-12-21

I designed main task 310's first step, an index kept on the medium so that a mount reads it and only the records written after it. It is recorded as `issues/310-STO-0064-the-index-kept-on-the-medium.md` on `main`. It is not built, because it needs your decision.

**The problem.**
- A release that does not know the index, put back by a rollback, would write to such a medium.
  - Its erases outside a collection (unpin, forget, a term changed) free sectors outside the index's runs, and its next puts take them.
  - The index would then be stale. The next collection by a release that knows the index would free the records it did not see, which loses data.
- A new layout (5) avoids that, because older releases refuse it.
  - But a release of layout 5 does not mount today's layout 4, and the updater keeps its releases in the store (351-UPD-0033, MC-9.3).
  - So every machine updated unattended would lose its kept releases until its store is written again by hand. A rollback after that would meet a layout the older release refuses.
  - 310's 64-bit sector numbers have the same problem.

**The options:**
- **A.** Layout 5, and every store written again by hand, as AGENTS.md section 3 says today. In addition, UPD's updater refuses to apply on its own a release whose store reads another layout than the running store's.
- **B.** Two releases on layout 4:
  - R1 learns to make the index's root say none before it writes anything.
  - R2 keeps the index only once the updater tells the store that its fallback slot runs R1 or later.
  - No store is written by hand. It needs a new `blockstore.wit` call from the updater.
- **C (my recommendation).** Nothing now.
  - Sizes do not ask for it yet: the stick's store partition is 128 MiB.
  - The cost is a whole read of the medium: 8 to 11 s for 128 MiB holding a release, 292 s for a blank 4 GiB, both QEMU under TCG, not a machine.
  - Choose A or B when sizes ask, or when 64-bit sectors are needed.

**Separately,** whichever you choose: should the updater refuse an unattended apply of a release whose store layout differs from the running store's? It would protect the 801 goal against any future layout change. It is UPD's code; I would file the request if you agree.
