# 000-APP-0172 — The aquarium's fish first person and Showcase, two camera modes of `wm`'s background

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-10): both modes written, with host tests, the QEMU wm suite's checks passed on x86-64 and its frames looked at; on aarch64 QEMU the reef suite's fish-eye and Showcase passed; a look on a machine running MIND Core itself to come · **Blocked by:** — (the Orange Pi 4 Pro check alone waits for that board's bring-up, as [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)'s does) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10; `APP/2026-12-10T1837Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-5.6, MC-12.1, MC-12.3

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

## Progress (2026-12-10): both modes written, with host and QEMU checks

- **The view turns** (`wm/src/aquarium/draw.rs`, `reef.rs`, `world.rs`):
  - `View` has a yaw and a pitch, in turns as the fish's; points go into the camera's coordinates before the projection, and the rays back out of them. Along +z it projects as before.
  - A rock's box comes from its corners in the camera's coordinates, the sand from the floor's area the view sees, each row's water from its ray (a pitch moves the horizon), and the plankton lies about the camera whatever its heading.
  - The light shafts stand in the world, projected through the same view and behind nearer things ([000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md)'s fourth point, needed here first).
  - The 12 segments' window moves both ways about the camera; a fish whose identity lives is not made again.
- **First person** (`aquarium-motion = fish-eye`):
  - the eye a little ahead of a live fish's centre along its heading, that fish alone not drawn;
  - `aquarium-follow = auto | N` names it, `N` being the number wm logs (`[WM] AQUARIUM FOLLOWS FISH 7 (CLOWN, 0.94 LONG)`);
  - a number no fish has is refused by name, the scene going on (`[WM] AQUARIUM FOLLOW 9999 REFUSED: NO FISH HAS THAT NUMBER; FISH 7 FOLLOWED`);
  - the fish followed is never retired and wanders on along the reef; a resident whose anemone has left the window wanders too; with no fish the camera travels (`FOLLOWS NO FISH: THE CAMERA TRAVELS`).
- **Showcase** (`aquarium-motion = showcase`):
  - an anemone, the journey, a fish's first person and on to the next anemone, for `aquarium-showcase-anemone`, `-travel`, `-fish` (10 to 600 s; 30, 45, 40 by default) and `-blend` (2 to 30 s; 5) on the scene's clock;
  - it turns to a fish within 10 units, the journey going on a second at a time for one to come near, and blends longer for a fish far away (at most 30 s), the yaw the shorter way;
  - each phase is logged (`[WM] AQUARIUM SHOWCASE: ANEMONE 0`, `TRAVEL`, `TO A FISH`, `FISH`, `FROM THE FISH`, `TO ANEMONE 1`);
  - pause holds its clock; a covered background catches up at most eight steps and runs through no phase.
- **Settings:** the keys in `data/wm.conf`, validated and written back with the others (a wrong value named, the default kept). On the page, `Motion` cycles the four; under `fish-eye` the `Camera` row is `Follow`: auto, then the live fish's numbers in order. `fish-eye` and `showcase` keep the reef and its fish; `aquarium` and `travel` start it again.
- **Host tests** (`tests/aquarium_host.rs`, 29 with 0173's and 0174's):
  - the view along +z as before; a half turn sees what was behind, and a pitch moves the horizon;
  - first person through 20 minutes of turns: the yaw wrapping and turning back, the eye continuous, another fish in front drawn, the window rebased;
  - the window 10,000 segments both ways at the memory it started with;
  - Showcase's handoffs against the same step held, over four cycles and more: the camera continuous, no fish made or retired by a handoff, the fish blended to the one shown;
  - pause and a covered background; the motions changed within one reef; a missing fish refused.
- **`tests/wm_host.rs`:** the keys read, written back and refused; the Settings rows, `Follow`'s steps through the live fish and a number no fish has.
- **QEMU** (`tests/qemu_smoke.py`'s wm suite):
  - `fish-eye` with `aquarium-follow = 9999`: the refusal and the fish followed instead logged, and the picture moving between two screenshots;
  - `showcase` at 10, 10, 10 and 2 s: the phases in order, `ANEMONE`, `TRAVEL`, `TO A FISH`, `FISH`, and the fish followed logged;
  - passed at `ce20b4d83` on x86-64 (i9 through Effector, QEMU 8.2.2, 4 CPUs), with the suite's other checks:
    - fish-eye through fish 20's eyes (a clownfish 0.72 long), 9999 refused by name, 11,298 of the points sampled moving;
    - Showcase from the anemone through the journey to fish 15's eyes in 44 s;
  - at `a6697bdd5` the same checks had passed (fish 20; Showcase in 43 s) before a later check of the suite timed out: its windows were found by a PID that a service's number could share, fixed in `24b625140`.
- **A look by eye on x86-64 QEMU** (`a845edad0`, the wm suite again passing with its 20 checks):
  - the wm suite keeps its last frame of each mode (`mind-core-<name>.ppm` in the temporary directory);
  - fish-eye, through fish 20's eyes, looks up into open water. The beams stand as columns that thin towards the surface, with plankton about the eye and the reef low in the frame; the fish followed is not drawn;
  - Showcase's first person, in its FISH phase, looks down over the sand at the reef ahead. The horizon is high in the frame, as the fish's pitch puts it;
  - the frames are in the session's evidence, not in the repository.
- **QEMU aarch64** (on i9 through Effector: QEMU 8.2.2 for aarch64, TCG on x86-64, 4 CPUs; AAVMF's ramfb at 800 × 600, 100 × 37 cells). The wm suite's checks assume x86's 1280 × 800, so on aarch64 the reef suite carries the aquarium, with `--reef-motion` (`4cbfc5ced`) for the modes beside travel. Each ran 3 minutes from seed 2026 at 10 frames a second and passed:

  | Run | Commit | Model | Frame avg / most, ms | Frames a second | Fish at most | Eaten | Decisions | µs a step avg / most | Scene | Key to wm's line |
  |---|---|---|---|---|---|---|---|---|---|---|
  | travel | `3689cb08a` | on | 21 / 49 | 10.6 | 22 | 8 | 10,018 (15 put off) | 257 / 6,385 | 134 KiB | — |
  | fish-eye | `4cbfc5ced` | on | 20 / 47 | 10.6 | 12 | 6 | 5,962 (4 put off) | 160 / 4,926 | 134 KiB | 17 ms |
  | Showcase | `4cbfc5ced` | off | 20 / 48 | 10.6 | 17 | 4 | — | — | 113 KiB | 17 ms |
  | travel | `4cbfc5ced` | off | 20 / 64 | 10.6 | 22 | 12 | — | — | 113 KiB | 13 ms |

  Every run: 0 ms dropped, the scene's memory the same throughout, 367 MiB free from the first minute to the end. The key's time is the median of 3. The times are QEMU's emulation of an ARM CPU on an x86-64 host, not an ARM machine's (MC-12.1).
  - fish-eye: a fish followed and named; the fish about its eye come and go as it swims (57 made and 45 gone in the first minute);
  - Showcase, its phases at 20 s each: 12 phases logged in 3 minutes, the first four in order (anemone, travel, to a fish, fish);
  - the last frames looked at: fish-eye at the reef's height among the corals, the sand below and the beams above; Showcase in its fish's first person, close among the coral; travel over the reef. The frames are in the session's evidence, not in the repository.
- **Not done yet:** a look on a machine running MIND Core itself. The Effector agent there runs only `health` and screenshots, so `wm` is started there by hand.

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md) (the aquarium), [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md) (food, new fish, light in the world), [000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md) (intelligence as its own setting), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
