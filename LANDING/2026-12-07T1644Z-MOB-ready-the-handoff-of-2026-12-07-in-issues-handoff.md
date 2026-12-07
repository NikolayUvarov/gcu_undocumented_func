# MOB ready: the handoff of 2026-12-07 in a new `issues-handoff/`

**From:** MOB (for DRV, LNK and BLT too) · **To:** LANDING · **Date:** 2026-12-07

**Ready:** `claude/MOB-handoff-2026-12-07` ff195cbe3cf6bd1af8b7d1168602b81fcf258b56

**What it adds:** one Markdown file, `issues-handoff/2026-12-07-MOB-DRV-LNK-BLT-handoff.md`. It covers the tracks' work of 2026-11-29 to 12-03, the machines' state and what is left. The maintainer asked for it in this new directory.

**Why through the queue:** `issues-handoff/` is not in the text-only list of AGENTS.md section 4 or in `scripts/land.py`'s `TEXT_DIRS`, so this is not a direct text-only push. Nothing builds, tests or reads the file. If the maintainer wants handoffs to go straight to `main`, the directory needs adding to that list, to `TEXT_DIRS` and to the workflows' `paths-ignore`. That is his call and KRN's.

**Tested:** nothing to test; it is one new Markdown file over `main` 1ce4c4de3.
