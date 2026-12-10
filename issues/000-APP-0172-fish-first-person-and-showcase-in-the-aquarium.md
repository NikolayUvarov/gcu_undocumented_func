# 000-APP-0172 — The aquarium's fish first person and Showcase, two camera modes of `wm`'s background

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-10) · **Blocked by:** — (the Orange Pi 4 Pro check alone waits for that board's bring-up, as [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)'s does) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10; `APP/2026-12-10T1837Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-5.6, MC-12.1, MC-12.3

## Problem

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)'s aquarium has two camera modes, `aquarium` (at the first anemone) and `travel` (from one anemone to the next). Its view looks along +z alone: the projection, the rays cast into rocks, the sand, the plankton and the light shafts all assume it. The maintainer asks for two more modes, specified in [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md#fish-first-person-and-showcase-requested-2026-12-10):

- **Fish first person:** the camera at a chosen live fish's eyes, along its heading and pitch, its own body hidden.
- **Showcase:** an anemone in third person → forward travel in third person → a fish's first person → third person again at an anemone, repeated in one live world.

Neither is claimed for MIND Core yet. The Ubuntu reference (`ascii-aquarium/`, `FishView` in `src/journey_path.py`) has the first person; Showcase is new.

## Plan

1. **A view that turns.** `View` gets a yaw and a pitch, in turns as the fish's are; points go into the camera's coordinates before the projection, and the rays back out of them. The view along +z (yaw ¼, pitch 0) projects as today. What assumes +z is made general:
   - a rock's box from its corners in the camera's coordinates;
   - the sand from the floor's area the view can see, a convex polygon of the near, far, side, top and bottom planes, at the same lattice and levels of detail as now;
   - the water's colour and the floor's line by each row's ray, so a pitch moves the horizon;
   - the plankton about the camera, whatever its heading.
2. **The light shafts in the world** ([000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md)'s fourth point, needed here first): beams standing at places in the reef, projected through the same view, behind nearer things and in front of farther ones.
3. **A window both ways.** The 12 segments stay about the camera, so a fish that turns back still swims through made reef. A segment made again does not make its fish twice: a fish whose identity lives is not born again.
4. **The camera's pose:** a position and a yaw and pitch, which each mode gives and Showcase blends. Its place is counted absolutely along the reef, so rebasing moves nothing on the screen.
5. **First person (`aquarium-motion = fish-eye`):**
   - the eye a little ahead of the fish's centre, along its heading; that fish alone not drawn;
   - the fish by its number (`aquarium-follow = auto | N`, the number wm logs when it follows one), kept through segments and rebasing;
   - a number no live fish has is refused by name, the scene going on; with `auto`, or when the fish followed leaves the reef, the live fish nearest the camera, the lowest number first, logged;
   - the fish followed is never retired, and wanders on along the reef (the reference's varied routes), so the view moves through it;
   - with no fish, the camera stays a travelling one until one comes.
6. **Showcase (`aquarium-motion = showcase`):** phases on the simulation's clock, `aquarium-showcase-anemone`, `-travel`, `-fish` and `-blend` in seconds, bounded and calm by default (proposed 30, 45, 40 and 5). Position and heading blend smoothly at each handoff, the yaw along the shorter way. No reseed, no fish made or retired for a handoff. Pause stops the clock; a covered background and its catch-up of at most eight steps do not run through phases.
7. **Settings:** the new values in `data/wm.conf`, validated and written as the others; the Settings page's Background rows; any explicit mode left to and from Showcase.
8. **Checks:**
   - host tests: the view along +z as before; a turned view that sees what was behind; yaw wrapping and a reversal continuous; the near plane clipping a rock and a beam; every Showcase handoff continuous, fish identities and count unchanged across it; equal steps at different frame rates the same digest; pause; 10 000 segments both ways;
   - a QEMU `wm` check on x86-64 of both modes' settings, their logs and a moving picture, then aarch64;
   - the docs.

## Acceptance criteria

The specification's criteria for these modes:

- Both modes selectable in `wm`'s settings and `data/wm.conf`, saved and restored, invalid values refused by name with the scene going on.
- First person follows the chosen fish's real pose and hides only that fish. It survives yaw wrapping, reversing, the pool's changes and rebasing, and draws what was behind the old view once the fish turns.
- Showcase completes repeated cycles in one world. Tests cover every handoff, frame-rate variation, pause and resume and a covered background: the camera's pose continuous, the fish's identities stable, none made or lost at a handoff.
- Host and configuration tests, and a native `wm` run on x86-64, for both modes; a visual check on a named target. Ubuntu results are not evidence here.

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md) (the aquarium), [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md) (food, new fish, light in the world), [000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md) (intelligence as its own setting), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
