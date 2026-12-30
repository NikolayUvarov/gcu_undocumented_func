# 000-KRN-0455 — A gate started again reads the operations it ran, and a lane without its tree gives its groups back

**Type:** tooling (`scripts/land.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** waits for the round of 2026-12-27 · **Blocked by:** — · **Roadmap:** the landing queue (AGENTS.md, section 4) · **Constitution:** MC-12.1, MC-12.2

**Found in:** round 261's second gate, `r261b` (2026-12-26, candidate 57ff620b6262)

## Problem

The integrator's container was restarted three times during the round, and with it the gate's driver. A driver started again under the same tag sends each operation again with its own `idempotency_key`, and Effector is expected to answer with the result it holds.

1. **Effector refused the repeats.** At 09:01 UTC it answered every one with HTTP 500, `failed to queue operation`, on all five lanes: the first repeat was an operation finished at 05:51. New operations were taken as usual, and `GET /api/v1/operations` still listed the old ones with their keys, commands and results. At 04:13 and 07:44 the repeats had worked, but for PCU's at 07:44. Why Effector refuses them is not known.
2. **A lane that has no tree keeps its groups.** PCU's 17 groups had passed. At 07:44 its tree was refused, its groups stayed in the record of taken groups (`taken`), so no other lane took them, and after the pool they began to run again on x32, one at a time.

Round 261 was finished by a wrapper that read the 74 operations by their IDs and sent none. Each has this gate's key and command, and their results are the gate's.

## Plan

1. `Effector.run` looks for the operation on that machine, by the same `idempotency_key` and the same command, before it sends one and again when the sending is refused. One that is there is followed by its ID, and the log says so. Without it the refusal stands.
2. `Gate.pool_lane_work`: a lane that gets no tree gives the groups in its record back to the queue, as a lane that is off does since [000-KRN-0418](000-KRN-0418-a-gate-started-again-gives-back-an-off-lanes-groups.md). No lane leaves the pool while such a lane still waits for its tree.
3. `docs/effector.md`, rule 6, says what to do when a repeat is refused.

## Acceptance criteria

- [x] `tests/land_test.py`: a refused repeat is read by its ID; an operation with the same key and another command is not taken for it; a refusal without such an operation stays an error.
- [x] `tests/land_test.py`: the groups of a lane without its tree run on the other lanes in the pool. With `land.py` of before, the test stops at the refused repeat.
- [x] A gate started again after its repeats are refused ends without running a finished group again: `r261b` started once more with this `land.py` (2026-12-26, 09:12 UTC) followed its 74 operations, sent none, and gave the same 69 results in 2.5 minutes.

## Related

[000-KRN-0418](000-KRN-0418-a-gate-started-again-gives-back-an-off-lanes-groups.md), [knowledge/19](../knowledge/19-the-gates-host-tests-group-and-a-silent-gate.md) (a silent gate), [knowledge/25](../knowledge/25-a-gate-started-again-with-a-lane-off.md).
