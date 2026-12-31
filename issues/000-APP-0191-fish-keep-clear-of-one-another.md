# 000-APP-0191 — The aquarium's fish keep clear of one another

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Aquarium spacing during close passes", 2026-12-13; `APP/2026-12-13T2039Z-MOB-a733-fish-spacing-and-clip.md` and `APP/2026-12-13T2111Z-MOB-a733-spacing-reference.md` on `internal-dev-messages`) · **Roadmap:** track G; H / 205 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer saw fish pass through one another in `wm`'s aquarium on the Orange Pi 4 Pro ([205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md)). The fish steer apart by their centres only, so two bodies can still cross, above all in a dense school, head on near the tank's side, and the moray's long, bending body.

The drawing's part, the near plane of 0.015 for all projected geometry, is MOB's change in [000-APP-0190](000-APP-0190-first-person-optics-and-the-water-surface.md)'s branch, which APP reviews there. This task is the swimming.

## Plan

1. **A body, not a point.** Each fish is a few points along its spine in world coordinates (the moray's points its joints, [000-APP-0177](000-APP-0177-the-moray-turns-along-its-body.md)), each with a clearance by the kind's size.
2. **Steering by the nearest points.** Separation acts on the nearest pair of points of two neighbours, found through the scene's existing grid, so the cost stays bounded by the neighbours a fish already has.
3. **The predicted positions checked.** After the steering step, the next positions are checked, and a contact left over is corrected in at most two passes that include the tank's bounds. In MOB's Ubuntu reference this brought the steps below 0.42 scene units between centres, in a school of 32 with the intelligence off, from 2336 of 3000 to none.
4. **Head on.** Two fish meeting head on each turn to their own side, chosen by their ids, so they pass without spinning, freezing or a jump: the turn and the displacement in a step stay bounded.
5. **What stays.** Fish at different depths still pass in front of one another on the screen, because the clearance is in three dimensions. A fish reaching food may come as close to it as before: the clearance is between fish. The run stays deterministic for a seed.

## Acceptance criteria

- **Host tests** (`tests/aquarium_host.rs`), at the largest population, with the intelligence off and on, for several seeds:
  - the dense school;
  - the residents near an anemone;
  - several fish feeding at once;
  - head-on passes near the tank's side.

  In each, no two bodies closer than their clearance after a step, the turn and the displacement in a step within their bounds, and the same frames for the same seed.
- **The bites.** Contacts with food and misses stay as before, the last 400 ms before a bite included: the existing bite tests pass.
- **First person** at the largest population: the camera's fish keeps clear too.
- **Measurements, recorded apart from MOB's Ubuntu reference:**
  - the smallest distances and the close passes;
  - the simulation's time a frame on the host, before and after.
- **QEMU:** the wm and reef suites pass. The look on the board is MOB's and the maintainer's.

## Progress

**2026-12-16, on `claude/wizardly-franklin-kec1a9`:** every step of the plan, in `wm/src/aquarium/apart.rs`, `fish.rs` and `world.rs`.

- **The body** (`Fish::body`):
  - most fish are a line from the snout (or the unicornfish's horn) to the tail's tip, each end drawn in by the radius;
  - the moray is five points along its bend (000-APP-0177);
  - the radius is the kind's tallest half-height and a little for the fins, by its length.
- **Steering** (`steer_apart`, before the fish swim):
  - each fish turns away from the nearest points of the bodies within 0.4 units of it beyond a gap of 0.05, harder the nearer;
  - a body ahead slows it, never below 0.3 of its wish;
  - two meeting head on each turn to their own side, as their identities choose;
  - the wish is added to the rules' way or the model's (000-APP-0174), so the intelligence on keeps clear too.
- **The positions checked** (`push_apart`, after they swim): a contact left over is pushed apart in at most two passes. Each pass moves a fish at most 0.04 units, never lower than 0.15 above the sand or higher than 0.9, the water's top.
- **Placing** (`clear_place`): a fish joining the reef where another body is goes aside to the first clear place of 18 around it, by its identity, or is left out if none is clear. A follower's place in its school moves with it. The random draws are as before, so a seed makes the same reef as before but for those moves.
- **A change from the plan:**
  - the plan said to find neighbours through "the scene's existing grid", but the scene has none;
  - each pair of fish is rejected first by their middles' distance, in squares with no root, at most 496 pairs with the 32 fish at most;
  - the reef has no tank, so the head-on test meets 3 units aside of the camera's line.
- **Host tests** (`tests/aquarium_host.rs`), 6 new. Each step is checked for no overlap and for the turn and the move within bounds:
  1. every motion at the most fish, seeds 1, 7 and 733, 1500 steps each, the camera's fish in fish-eye among them;
  2. the intelligence on;
  3. a school of eight all aiming at the leader's own place;
  4. every fish hungry at once, still eating;
  5. head on, passing on opposite sides;
  6. the same steps for the same seed.

  All 57 pass, the bite tests among them. With the keep-clear taken out, the first five fail.
- **Measured on the host** (this session's container, `-O`, 3000 steps, 150 s of the scene; recorded apart from MOB's Ubuntu reference, MC-12.1):

  | | Before | After |
  |---|---|---|
  | contacts (pairs × steps), each run | 3104 to 7813 | none |
  | least gap between bodies | −0.45 to −0.375 | 0.004 to 0.011 |
  | centres under 0.42 (pairs × steps) | 5261 to 17348 | 832 to 3275 |
  | fish at most | 30 (fish-eye 22 to 25) | 30 (fish-eye 22 to 25) |
  | a step, mean of the 9 runs | 46.9 µs | 54.7 µs |
  | a step, most | 51.4 µs | 60.4 µs |

  The centres still come under 0.42 where small fish swim side by side, clear of each other.
- **QEMU, x86, this container (TCG, 4 CPUs):** the whole wm suite passed at 7ffd0dc40, 22 checks.
- **The reef suite, the same container, at 7ffd0dc40:** passed. It ran the aquarium travelling for 30 minutes at 1920 × 1080:
  - the scene's memory 323 KiB throughout, at most 22 fish, 35746 steps;
  - 6.6 frames a second of 10, 47 ms a frame on average, 20100 ms dropped;
  - a key to `wm`'s state line in 71 ms (median of 30).

  The run before this change, in the same container, drew 7.2 frames a second at 42 ms ([100005-APP-0206](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md)). The gap is far larger than the 8 µs a step this change costs on the host, so it is more likely the container's load than the change, but that is not shown. QEMU's figures, not a board's (MC-12.1).
- **Not done yet:** the look on the board, which is MOB's and the maintainer's.

## Related

- [knowledge/15](../knowledge/15-aquarium-fish-keep-clear.md): what this task learned, in the knowledge base.
- [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md) and [000-APP-0177](000-APP-0177-the-moray-turns-along-its-body.md).
- [000-APP-0190](000-APP-0190-first-person-optics-and-the-water-surface.md): the near plane.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
