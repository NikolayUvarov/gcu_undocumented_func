# 000-KRN-0483 — The gate shares its groups out by each machine's measured pace

**Type:** the landing queue · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** none · **Roadmap:** A / 000 · **Constitution:** MC-12.1, MC-12.2

**Asked by:** the maintainer, 2026-12-31: whether three more computers make the gate faster, whether its longest group can be split, and whether the queue knows each machine's speed.

## Problem

A free lane takes the longest group left. Only PCU had a factor, set by hand: 1.5 times the estimate, and no group of more than 20 minutes there. dev-ubuntu26 takes about 1.26 times as long as acc-1, and three more machines come whose speed is not known. A slow one that takes a long group near the end holds the whole gate.

The builds' times in the script were old as well: 320 s for acc-1's x86 image, where the last records say 1280.

## Plan

1. `paces`: each machine's time beside the median of all, over the groups that it and another machine have passed in the gates' records. `PACE`, by hand, only where fewer than five groups tell it.
2. `pick`: a group that a lane would end later than the whole pool is left to a faster lane, if one is there to run it. The lane looks again each minute, so that a group whose faster lane is lost still runs.
3. The builds' times from the records too.
4. The two longest groups split, "x86: network, TLS and Effector" and "host tests". In simulation this makes no gate shorter: with 4 to 12 lanes the time depends on the work in all, about 9 hours. It makes the second run of a failed group shorter, which holds the whole pool: 38 minutes now for the network group.

## What the simulation gives

Minutes, with the median times of 2026-12's runs. dev-ubuntu26 at 1.26, all parts on each new machine:

| Lanes | The longest first | By pace |
|---|---|---|
| acc-1, acc-2, x32-128's two | 167 | 167 |
| and dev-ubuntu26 | 148 | 148 |
| and three more as fast as x32-128 | 128 | 100 |
| and three more at 1.5 | 134 | 112 |
| and three more at 3 | 193 | 134 |
| and three more at 1, 1.5 and 3 | 193 | 114 |

A simulation is a plan, not a measurement: the first gate with the new lanes tells what it is worth.

## Acceptance criteria

- [x] Host tests (`tests/land_test.py`): the pool's end, the paces and the builds from records, a slow lane that leaves a group to a faster one, and one that takes it after the faster one lost its build.
- [ ] A gate with a machine that is slower than the others: its lanes' minutes, and no lane long after the rest.
- [ ] The two long groups split, their suites timed alone, and the kept-off lists and the guide as the new names say.

## Related

[000-KRN-0439](000-KRN-0439-dev-ubuntu26-in-the-landing-gate.md), [000-KRN-0419](../issues-done/000-KRN-0419-the-gate-under-reservations-and-its-stop-at-a-confirmed-failure.done).
