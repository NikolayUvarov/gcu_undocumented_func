# 15 — Fish that keep clear of one another in `wm`'s aquarium: bodies as segments, steering by the nearest points, a check after the step

**Revision:** 2026-12-16, branch `claude/wizardly-franklin-kec1a9`. **Track:** `APP`. **Why:** the maintainer saw fish pass through one another in `wm`'s aquarium on the Orange Pi 4 Pro. Task [000-APP-0191](../issues/000-APP-0191-fish-keep-clear-of-one-another.md) changed how they swim. This file keeps the method, what it measured, what it did not fix, and the plan's assumption that turned out wrong. The code is `wm/src/aquarium/apart.rs`, `fish.rs` and `world.rs`.

**Scope.** The figures are from the host (this track's cloud container, x86-64, `rustc -O`) and from QEMU under TCG. They are not the board's (MC-12.1). How it looks on the board is MOB's and the maintainer's to judge.

## 1. Why centres alone were not enough

The fish steered apart by their centres only. Two long bodies whose centres are far enough apart can still cross, above all in a dense school, head on, and with the moray's long, bending body.

MOB's Ubuntu reference (`APP/2026-12-13T2111Z-MOB-a733-spacing-reference.md` on `internal-dev-messages`; MOB's code and run, not this track's) checked the predicted positions after the steering step. In a school of 32 with the intelligence off, the steps with centres closer than 0.42 scene units went from 2336 of 3000 to none.

## 2. The method

- **A body, not a point** (`Fish::body`):
  - most fish are a segment from the snout (or the unicornfish's horn) to the tail's tip, each end drawn in by the radius;
  - the moray is five points along its bend;
  - the radius is the kind's tallest half-height plus a little for the fins, by its length.
- **Steering before the step** (`steer_apart`): a fish turns away from the nearest points of the bodies within 0.4 units beyond a gap of 0.05, harder the nearer. A body ahead slows it, never below 0.3 of its wish. The wish is added to the rules' way or the model's, so it holds with the intelligence on.
- **Head on:** two fish meeting head on each turn to their own side, chosen by their identities, so they neither spin nor freeze.
- **The check after the step** (`push_apart`): a contact left over is pushed apart in at most two passes. Each pass moves a fish at most 0.04 units and keeps it between 0.15 above the sand and 0.9, the water's top.
- **Placing** (`clear_place`): a fish joining the reef where another body is goes to the first clear place of 18 around it, chosen by its identity, or is left out. The random draws are unchanged, so a seed gives the same reef but for those moves, and the run stays deterministic for a seed.

## 3. An assumption that was wrong

The plan said to find neighbours "through the scene's existing grid". The scene has no such grid. Each pair is rejected first by the distance between their middles, compared in squares with no square root. With at most 32 fish that is at most 496 pairs a step, and the cost stays small (section 4).

## 4. What it measured

On the host, 3000 steps (150 s of the scene), 9 runs:

| | Before | After |
|---|---|---|
| Contacts (pairs × steps), each run | 3104 to 7813 | none |
| Least gap between bodies | −0.45 to −0.375 | 0.004 to 0.011 |
| Centres under 0.42 (pairs × steps) | 5261 to 17348 | 832 to 3275 |
| A step, mean of the 9 runs | 46.9 µs | 54.7 µs |
| A step, most | 51.4 µs | 60.4 µs |

- **What is checked:** six host tests in `tests/aquarium_host.rs` check every step for no overlap, and for the turn and the move within their bounds:
  - every motion at the most fish;
  - the intelligence on;
  - a school all aiming at its leader's place;
  - every fish hungry at once;
  - head on;
  - the same steps for the same seed.

  With the keep-clear taken out, the first five fail. The bite tests pass unchanged.
- **Not removed (a negative result):** centres still come under 0.42 where small fish swim side by side, clear of each other. MOB's centre measure and this body measure count different things; a centre count is not a contact count for long or small fish.
- **QEMU** (TCG, x86-64, 4 CPUs, this container, at 7ffd0dc40): the wm suite passed (22 checks). The reef suite passed: 30 minutes of travel at 1920 × 1080, at most 22 fish, the scene's memory 323 KiB throughout.
- **Not explained.** That reef run drew 6.6 frames a second against 7.2 in the run before the change, in the same container. The change costs about 8 µs a step on the host, far less than the gap, so the container's load is the likelier cause. That is not shown.
