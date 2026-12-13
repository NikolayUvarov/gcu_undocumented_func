# 000-APP-0190 — First-person optics and the water surface

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`); written by MOB on its own branch (`codex/205-MOB-0023-aquarium-lens`), as the maintainer delegated it on 2026-12-13, and reviewed by APP · **Priority:** P2 · **Status:** open (2026-12-13) · **Blocked by:** MOB's candidate and its checks · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "First-person optics and the water surface", 2026-12-13; `APP/2026-12-13T0952Z-MOB-eye-lens-and-water-surface.md` and `APP/2026-12-13T0957Z-MOB-taking-first-person-optics-for-review.md` on `internal-dev-messages`) · **Roadmap:** track G; H / 205 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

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

## Related

- [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
