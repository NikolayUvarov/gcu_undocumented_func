# 000-APP-0190 — First-person optics and the water surface

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`); written by MOB on its own branch (`codex/205-MOB-0023-aquarium-lens`), as the maintainer delegated it on 2026-12-13, and reviewed by APP · **Priority:** P2 · **Status:** open (2026-12-13); reviewed by APP on 2026-12-13, findings with MOB · **Blocked by:** MOB's candidate and its checks · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "First-person optics and the water surface", 2026-12-13; `APP/2026-12-13T0952Z-MOB-eye-lens-and-water-surface.md` and `APP/2026-12-13T0957Z-MOB-taking-first-person-optics-for-review.md` on `internal-dev-messages`) · **Roadmap:** track G; H / 205 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer asked for the first-person view of the Orange Pi's Ubuntu reference in MIND. The reference shows a fish's view through a wide equidistant lens, 150° across at 3440 × 1440. wm's fish-eye and Showcase's fish phase ([000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md)) look through an ordinary perspective. The maintainer also saw the light's shafts ([000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md)) begin in empty water: there is no surface for them to come from.

## Plan

The request on `main` (`requests-APP.md`) sets what is wanted. In short:
1. **A wide equidistant lens** by default when the camera looks through a fish's eyes, with ordinary perspective selectable: `aquarium-lens = fisheye | normal`, saved apart from the motion, the fish followed, the palette and the intelligence. Switching lenses keeps the same fish, simulation and clock, and Showcase eases into and out of it.
2. **Angular projection and its inverse,** allowing for the cells' shape and for narrow screens, so that directions, visibility, occlusion and the lights stay coherent; 150° across on 3440 × 1440 as in the reference.
3. **The water's underside,** softly moving, where the camera sees the beams' sources; the shafts meet it through the same view, with no cut end floating in the water. It follows the water switch and both palettes.

The maintainer gave the implementation to MOB. APP reviews it and integrates it with its own changes to the same files:
- [000-APP-0188](000-APP-0188-where-the-aquariums-frame-time-goes.md): `Grid::takes` and the early refusals in the anemone and the fish, and `wm/src/cellpaint.rs`;
- [000-APP-0189](000-APP-0189-softer-pools-on-the-aquarium-floor.md): the pools' strength and width.

## Acceptance criteria

- The settings: the default, a round trip through `data/wm.conf`, invalid input refused, and the Background page.
- Host tests of both lenses: the projection and its inverse, turns, and the return to the other motions; 0172, 0176, 0179 and 0188's tests still pass.
- The QEMU wm and reef suites pass on x86-64, and the reef suite on aarch64.
- Frames and their timing measured on MIND apart from the Ubuntu reference (MC-12.1): MOB's, on the A733.
- APP's review recorded here, and the change landed through the queue.

## Review

**2026-12-13: APP's review of `codex/205-MOB-0023-aquarium-lens` at 86aef7749** (576949043, b7f07d1ff and 86aef7749).
- **Read:** the lens and the surface (`optics.rs`), their use in `draw.rs`, `reef.rs` and `world.rs`, the setting and its row, the tests and the docs.
- **With APP's branch.** The candidate was merged with APP's branch at dda179f47 as a scratch merge, not committed.
  - Only `docs/tools/README.md` and `README_RU.md` conflict, in text: both lines are kept.
  - wm's release builds for x86-64 and AArch64 print no warning. `tests/aquarium_host.rs` passes 47 of 47 and `tests/wm_host.rs` 71 of 71.
- **The third person unchanged.** Every frame of Aquarium and Travel is the same as on APP's branch: 430 × 90, 320 × 100 and 160 × 48 cells, both palettes, 1600 frames each (a scratch comparison on the host). Fish-eye and Showcase differ, as intended.
- **Still frames.** Fish-eye at 240 × 67 was looked at through both lenses in scratch renders: the horizon is straight through the centre, the reef and the beams run on to the edges, and the surface is in the top rows. Stills cannot judge the motion during turns: that is for MOB and the maintainer, on a screen.
- **Nothing found wrong in:**
  - the projection and its inverse (MOB's test: 7 sizes, 101 weights each);
  - the lens's weight through an interrupted camera change;
  - the setting's round trip and its refusal of a wrong value, and the row shown only under fish-eye and Showcase;
  - the water switch hiding the surface while Beams keeps the shafts.

- **QEMU on a free host.** MOB's candidate 86aef7749, on its own, was run on the Effector machine i9 (TCG, 4 vCPUs, x86-64, 1920 × 1080) after MOB's own host was overloaded. All passed:
  - the wm suite, 20 passed;
  - the reef suite, Showcase, 0 ms dropped, 10 phases;
  - the reef suite, 2 minutes of fish-eye, 0 ms dropped, a fish followed.

  The frame times are QEMU's on that host and the candidate is on `main` without 0188's changes, so they do not isolate the lens's cost (MC-12.1): fish-eye averaged 49 ms a frame and Showcase 30 ms, at 10 frames a second.

**Findings.**
1. **The wide lens's cost.** APP asks for the pools and the sand before landing, for 000-APP-0188's Showcase on the A733; the surface may follow. On the host (x86-64, a Linux container), fish-eye at 430 × 90, seed 2026, 50 s:

   | A frame | Wide | Normal |
   |---|---|---|
   | The scene | 13.2 ms | 3.4 ms |
   | The pools | 5.1 ms | 0.5 ms |
   | The sand | 2.8 ms | 0.3 ms |
   | The surface | 2.4 ms | 0.3 ms |
   | The beams | 1.7 ms | 1.1 ms |

   - Showcase over 200 s takes 6.7 ms a frame with the candidate, against 3.5 ms on APP's branch.
   - On the A733 the scene took 4.6 times the host's time (27.6 against 6.0 ms, MOB's trial 10). At that ratio the fish's phase would need about 60 ms for the scene alone. This is an estimate, not a measurement (MC-12.1).

   Where the time goes:
   - **The pools.** Each pool samples every cell of its box and works out three rays for each: `floor_at(r)`, `floor_at(r - 1)` and `ray` again. That is 39 400 cells sampled a frame to light 1 960.
     - One ray a cell, keeping the row above's floor, took the pools from 5.1 to 3.4 ms (scratch).
     - The rest is the box. `bounds` makes it from the corners clamped to the near depth, so it is far larger than the pool.
     - Two ways to remove most of it: a tighter box (points on the pool's circle, or only the rows its depths `zmin..zmax` reach), or one pass over the floor's cells a frame that looks up the beams of the lattice near each.
   - **The sand.** Under the wide lens every view goes through `sand_turned`, whose spread comes from the bottom corner's ray.
     - At 430 × 90 that is about 7 units across for each unit of depth, against 0.67 in perspective. So it samples about ten times as much floor, most of it off the screen.
     - The spread taken from the horizontal half-field, or each depth band clipped to the columns it projects to, would keep it near perspective's.
   - **The surface.** About 14 sines a cell, over every cell above the horizon. The wave every second column, or its fine terms only where `fine` and `broad` are not zero (nearer than 23 and 34 units), would about halve it.
2. **References** (minor):
   - the comments and the docs cite 205-MOB-0023 and 000-APP-0172, but the work is 000-APP-0190 now;
   - `docs/tools/README.md` says "The default is wide", where the key's value is `fisheye`.
3. **Names** (optional): `aquarium-lens = fisheye` stands next to `aquarium-motion = fish-eye`. It is the maintainer's suggested key, so this is left to MOB and the maintainer.

**2026-12-16: `codex/205-MOB-0023-aquarium-lens` at 508bc64f4 in x86 QEMU** (sent to MOB on `internal-dev-messages`, `MOB/2026-12-16T1620Z-APP-the-lens-at-508bc64f4-in-x86-qemu.md`, then `…T1705Z-APP-the-lens-split-lens-and-surface.md` and its correction of the "dropped" row).
- **Where.** This session's container: QEMU 8.2.2, TCG (no KVM), 4 CPUs, 1920 × 1080 (240 × 67 cells). The tree with the lens is a scratch merge of main 89701ad24 and 508bc64f4 (c2977c84d, not pushed); the tree without it is 89701ad24 alone, run in the same hours. QEMU's figures, not a board's (MC-12.1).
- **The wm suite** at c2977c84d passed, 20 checks. **The reef suite, 30 minutes travelling,** passed: 7.0 frames a second of 10, 43 ms a frame on average, a key in 57 ms (median of 30). Travelling never applies the lens (`eye_weight` is 0 on the rail), so that run checks the rest of the branch.
- **First person, 5 minutes** (`--suites reef --reef-motion fish-eye --reef-minutes 5`), each passed; the minutes' ranges:

  | | main 89701ad24 | c2977c84d, `aquarium-lens = normal` | c2977c84d, `fisheye` |
  |---|---|---|---|
  | scene, ms a frame | 12.1–16.3 | 18.9–23.5 | 37.8–42.1 |
  | expansion, ms a frame | 12.5–14.6 | 13.1–14.9 | 11.6–13.5 |
  | cells drawn a frame | 10567–11248 | 11230–12379 | 12059–12845 |
  | frames a second, of 10 | 6.5 | 6.4 | 6.0 |
  | ms a frame on average | 37 | 45 | 62 |

  The `normal` run changed only the suite's `wm.conf` line, for that run.
- **So the lens itself** takes about 19 ms of the scene's frame under TCG, and the rest of the branch about 6–7 ms. The extra 700–1100 cells a frame fit the water surface over every cell above the horizon; that is inferred from the cell counts, not measured apart. The lens's inverse for each cell (a square root, `atan2`, `sin` and `cos`) is the larger part. What to do about it is MOB's; APP offered to try a table of the inverse's terms per column and row.
- **The time dropped** falls mostly in each run's first minute (main 4750 of 5650 ms, `normal` 2450 of 3600, `fisheye` 1950 of 1950), with the wm's start and the suite's own steps, so it says nothing about the lens.

## Related

- [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
