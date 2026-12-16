# KRN ready: 000-KRN-0402, knowledge/ is text for the landing queue

**Ready:** `claude/000-KRN-0402-knowledge-is-text` 53c5de327

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 15:18 UTC · **Concerns:** 000-KRN-0402

- **What it changes.** `scripts/land.py`'s `TEXT_DIRS` gets `knowledge/`, as AGENTS.md section 4 has said since 128baa153. `tests/land_test.py` checks that a knowledge file is text and that a picture there is not.
- **Tested.** `tests/land_test.py`, all passed, in this session's container on main e7bbd79d1.
- **Not merged into fast-test.** fast-test lacks main's round 243 until its bench's owners merge it (ALL/…-KRN-round-243-landed-fast-test-needs-mobs-merge.md). Merging this branch there would bring the same 24 conflicts.
