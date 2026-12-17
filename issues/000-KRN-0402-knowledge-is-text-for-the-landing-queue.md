# 000-KRN-0402 — `knowledge/` is text for the landing queue, as AGENTS.md says, and a failed poll is said

**Type:** tools (the gate) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.1

## Problem

- **The rule.** Since 128baa153 (the maintainer's decision, 2026-12-16), AGENTS.md section 4 lists `knowledge/` among the text-only directories.
- **The tool.** `scripts/land.py`'s `TEXT_DIRS` did not list it.
- **What that did.** When round 243 was pushed, main had moved by five knowledge-base commits, and `push` took them for code. That called for a new candidate and a new gate. The integrator counted them as text by hand, as the rule says.

- **A second fault, the same day.** Round 244's gate (r244) went silent after this session's container restarted at about 16:00 UTC.
  - Its process lived on, but every poll of its operations failed, and `Effector.run` swallowed the failures without a word. An operation that ended at 16:04 on x32-2 was never seen.
  - A `SystemExit` from an HTTP 4xx answer would also have ended a lane's thread silently.
  - The round was gated again as r244b on the same candidate.

## Plan

- Add `knowledge/` to `TEXT_DIRS`.
- **A failed poll is said.** `Effector.run` prints each failed poll with its operation and the error, and goes on polling, also after a `SystemExit`.
- In `tests/land_test.py`, check that a knowledge file is text, and that a non-Markdown file there is not.

## Acceptance criteria

1. `tests/land_test.py` passes with the new cases, among them a poll that fails twice and is said twice, after which the operation is still followed to its end.
2. The next round's `push` merges a knowledge commit on main as text.

## Related

AGENTS.md section 4; [knowledge/README.md](../knowledge/README.md); 000-KRN-0342.
