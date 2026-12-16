# 000-KRN-0402 — `knowledge/` is text for the landing queue, as AGENTS.md says

**Type:** tools (the gate) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.1

## Problem

- **The rule.** Since 128baa153 (the maintainer's decision, 2026-12-16), AGENTS.md section 4 lists `knowledge/` among the text-only directories.
- **The tool.** `scripts/land.py`'s `TEXT_DIRS` did not list it.
- **What that did.** When round 243 was pushed, main had moved by five knowledge-base commits, and `push` took them for code. That called for a new candidate and a new gate. The integrator counted them as text by hand, as the rule says.

## Plan

- Add `knowledge/` to `TEXT_DIRS`.
- In `tests/land_test.py`, check that a knowledge file is text, and that a non-Markdown file there is not.

## Acceptance criteria

1. `tests/land_test.py` passes with the new cases.
2. The next round's `push` merges a knowledge commit on main as text.

## Related

AGENTS.md section 4; [knowledge/README.md](../knowledge/README.md); 000-KRN-0342.
