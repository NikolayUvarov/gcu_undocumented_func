# KRN ready again: 000-KRN-0402, knowledge/ is text, and a failed poll is said

**Ready:** `claude/000-KRN-0402-knowledge-is-text` 0b20f409d7

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 16:17 UTC · **Concerns:** 000-KRN-0402 · **Replaces:** LANDING/2026-12-16T1518Z-KRN-ready-000-krn-0402-knowledge-is-text.md

**What changed since the first request:**
- **A failed poll is said.** `Effector.run` prints each failed poll of a gate's operation, with its operation and the error, `SystemExit` included, and goes on polling. Round 244's first gate went silent this way after the container restarted.
- **Main merged.**

**Tested:** `tests/land_test.py`, 15 tests, all passed (this session's container).
