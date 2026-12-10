# 000-APP-0173 — The aquarium's food, a unicornfish and a moray, and light shafts in the world

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-10) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer asks for more in [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)'s reef, specified in [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md#additional-scene-requirements-2026-12-10):

- shrimp-like food that hungry fish see, swim to and eat, as in ASCII Lab's demo;
- a unicornfish, with its horn on the forehead, and a long moray that swims with a wave along its body;
- light shafts placed in the world.

`wm`'s shafts today are drawn on the screen: they lean and sway, but stand still when the camera turns. That is the defect the maintainer saw in the Ubuntu first person.

## Plan

1. **Food:**
   - a bounded pool of shrimp, each drifting near the floor, made deterministically from the seed and its segment, and made again after a bounded time;
   - a fish's hunger rises with time; a hungry fish that sees one within its range turns to it, and eats it when its mouth reaches it;
   - an item is eaten once: the first mouth to reach it in a step takes it, and the fish's hunger falls;
   - the same food in every camera mode.
2. **Two designs:**
   - the unicornfish: a tall, flat body with a horn ahead of its eyes;
   - the moray: a long body in many segments, a wave travelling down it as it swims, its head raised.

   They differ in geometry and motion, not only in colour, within the population's caps and with stable identities.
3. **The shafts in the world:**
   - beams standing at places in the reef, made from the seed, leaning as sunlight does and swaying;
   - drawn through the same view as the reef, so they move and turn with the camera;
   - lit by depth: whatever is behind a beam is brightened, nothing in front of it;
   - clipped at the near plane, with no streak and no overflow.

   This point is done first, under [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), whose turning view needs it.
4. **Checks:**
   - host tests: one item eaten once by one fish; the food's pool and geometry bounded and finite; the three silhouettes' shapes apart; a beam's projection moving when the camera moves and turns;
   - a native run's timings and a visual check on a named target.

## Acceptance criteria

- A bounded food pool, seen and approached by hungry fish; an item eaten at the mouth's contact, once, hunger lowered; deterministic respawn; the same food in every camera mode.
- The unicornfish and the moray recognisable by shape and motion, with stable identities and within the existing limits.
- Light shafts placed in the world and projected through the current camera, with its perspective, clipping and depth; tests that move and turn the camera, through first person and Showcase too. No screen-fixed overlay in their place.
- Host tests of unique eating, bounded finite geometry, the silhouettes and the camera-dependent beams; native timings and a visual check. Ubuntu evidence alone does not close the task.

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
