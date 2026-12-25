# 000-KRN-0450 — The gate's own test runs its cases side by side

**Type:** tests, tools (the gate) · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-25) · **Blocked by:** — · **Roadmap:** track A (the gate) · **Constitution:** MC-12.1

**Found by:** KRN, watching "host tests" run on x32-2 with a load of 1.3 on 32 processors (2026-12-25)

## Problem

- `tests/gate_test.py` shows that CI's "Host tests" step fails when any one of its calls fails. It makes each call fail in turn, one run after another.
- The step makes 767 calls now, and a run that fails at call *n* makes *n* of them. So the work grows with the square of the calls: about 294,000 stand-in calls, one at a time.
- One run with nothing failing takes 11.2 s in this session's container (4 processors). With 644 calls the whole test took 2324 s there (000-KRN-0405).
- That is most of the gate group "host tests": 2359 to 2837 s in the gates r252 to r258, under a limit of 3300 s. On a1cde235cd it took 3151 s on x32-2 (2026-12-25). Each new host test makes it longer, so the next gate may fail at the limit. Round 244 failed twice at that limit with no test failing ([knowledge/19](../knowledge/19-the-gates-host-tests-group-and-a-silent-gate.md)).

## Plan

1. The runs go side by side, on half the processors. Each has a place of its own for its stand-ins, their count and what they write.
2. Within a run nothing changes: one compile at a time, so that the stand-ins count in order.
3. No case is left out.

## Acceptance criteria

- [x] `tests/gate_test.py` passes with the same cases as before, and still fails when a script lets a failed call pass.
- [x] "host tests" on x32-2 again, against the 3151 s before.
- [ ] "host tests" in the next pool gate, under 1500 s on x32.

## Progress

- **A let-through failure is caught** (2026-12-25, this session's container, 4 processors): on a copy of the tree with 19 of the host test files, 95 calls, all four lines pass. With `|| true` after the first test binary's line in `scripts/host_tests.sh`, the test fails and names it: `CI: Host tests: call 2 of 95 failed, the run passed`.
- **On x32-2** (32 processors shared with the lane x32, 16 runs at once, 2026-12-25): "host tests" at 8495c1f676 passed in **618 s**, against 3151 s at a1cde235cd an hour before. The test's four lines are there: 767 calls between the two groups, each of 767, 35 and 35 calls failing in turn.

## Related

[000-KRN-0405](000-KRN-0405-host-tests-in-two-gate-groups.md) (the two groups), [knowledge/19](../knowledge/19-the-gates-host-tests-group-and-a-silent-gate.md).
