# 000-KRN-0418 — A gate started again gives back the groups of a lane that is off

**Type:** tooling (`scripts/land.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** the landing queue (AGENTS.md, section 4) · **Constitution:** MC-12.1, MC-12.2

## Problem

Round 249's second gate, r249b (2026-12-17, candidate d16e3cadb3c1), ran its last group alone, after every lane had finished.
- **What happened.**
  - The first gate, r249, was stopped. In r249, lane acc1 had already taken `x86: network, TLS and Effector`.
  - r249b reused r249's record of taken groups (`gate-d16e3cadb3c1-taken.json`), so that each lane first takes what it took before.
  - acc1's machine was off at r249b's start, so `online_lanes` left acc1 out. Its group stayed in the record but was dropped from the queue, and no lane took it.
  - The verdict counted the group as not run, and it ran alone on x32 at 09:33Z, after the pool's 131 minutes.
- **Why it matters.** The gate stays right, but it is about 20 minutes longer, and the group runs at the end, alone.

## Plan

1. **`Gate.pool`** keeps from the record only the lanes in this gate. The groups of a lane that is not in it go back to the queue.
2. **`tests/land_test.py`**: a gate started again without a lane runs that lane's groups on the others, and the record no longer names the lane.

## Acceptance criteria

- `tests/land_test.py` passes with the new case.
- The next gate restarted with a lane off runs every group in the pool (as seen in its log).

## Related

[000-KRN-0397](000-KRN-0397-the-lanes-of-one-machine-build-before-their-suites.md) (builds before suites on a shared machine), [knowledge/19](../knowledge/19-the-gates-host-tests-group-and-a-silent-gate.md) (a silent gate).
