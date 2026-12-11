# 000-APP-0173 — The aquarium's food, a unicornfish and a moray, and light shafts in the world

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-10): written, with host tests; the QEMU wm suite and the reef suite's timings with the food passed on x86-64; passed on aarch64 QEMU too; a visual check on a named target to come · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-12.1, MC-12.3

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

## Progress (2026-12-10): written, with host tests

In `wm/src/aquarium/`:

- **Food** (`food.rs`, `world.rs`):
  - none to two shrimp-like morsels in a segment, at most 24 in the window, each placed from (seed, segment, its number, the times it was eaten) alone, so a segment made again has the same food and the reef's other draws are unchanged;
  - a morsel drifts in a slow loop about its place near the floor, bobbing; it is drawn as `<)))@~`, its feelers and legs when it is near, a `~` when it is far, through the same view as the reef in every camera mode;
  - a fish's hunger rises from none to full in a minute (`Fish::hunger`). Above half, a fish that sees a morsel within 4 units of its mouth, not behind it, stares at it for 0.55 s (it glides and whips its head round, ASCII Lab's pause), then swims to it; a resident only near its anemone, a school's followers after their leader;
  - the first mouth (0.45 of a length ahead of the fish's middle) to come within 0.12 units and a tenth of its length takes it: the morsel is gone, its crumbs fly apart for 0.7 s, the fish's hunger falls by 0.6. A fish whose morsel went, or that has not caught it in 10 s, goes on with its own aims;
  - 30 s later it is back somewhere else in its segment, from the same numbers and its count of meals;
  - wm logs `[WM] AQUARIUM FOOD: 13 MORSELS HERE, 2 EATEN` once a minute after the scene's state; the `reef` suite checks the pool within 24 and that fish eat within five minutes.
- **Two designs** (`fish.rs`): a shape now carries its wave along the body (amplitude and lag), the body lengths a stroke carries it, its pectoral fins, a horn, a raised head, the plane of its wave and whether its fins are one ribbon.
  - The **unicornfish**: an oval, flat olive-grey body with a steep forehead, blue plates at the tail's root, a lunate tail, and a bony horn from the forehead forward and up past its snout.
  - The **moray**: 1.2 to 1.7 units long and thin, mottled green over yellow, a low fin along its back and belly that meets at the tail, no pectoral fins, a dark gape; nearly one and a half waves run along its body, in a plane leaning 36° from the level so the side view shows them, and it swims low and slow, its head raised.
  - Of the fish that pass: schools 40 %, flat reef fish 22 %, clownfish 16 %, unicornfish 12 %, morays 10 %, within the existing caps; the identities and numbers as before. wm's log names them `UNICORN` and `MORAY`.
- **The shafts in the world** were done under [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md).

Host tests (`tests/aquarium_host.rs`, 22 passed, with the earlier ones):

- `a_morsel_is_eaten_once_by_one_fish_and_comes_back_where_the_seed_puts_it`: two hungry fish after one morsel, their mouths at it in the same step; one eats, its hunger falls, the other's does not, neither goes on after it; it is gone 600 steps, eaten once, and back within its segment, as a second world of the same seed and steps puts it;
- `food_is_eaten_and_drawn_in_every_motion_within_its_pool`: five minutes of each of the four motions, density 4, seed 0x5A: 36, 36, 20 and 14 morsels eaten; food drawn in 36, 55, 112 and 88 of 120 frames; at most 14 morsels; every check passing every second, the memory unchanged;
- `the_unicornfish_and_the_moray_differ_from_the_others_in_shape_and_swimming`: alone in a side view, the moray's length is more than five times its height and twice any other's ratio (clownfish 1.9, chromis 2.0, tang 1.2, unicornfish 1.75); the unicornfish's horn lies ahead of its snout and above it, the tang has nothing ahead; at every phase of the beat the moray's body bends both ways at least twice, the others' at most once at three quarters of the phases or more; the same effort carries a moray less than half as far as a clownfish of the same length;
- `beams_stand_in_the_world_as_the_camera_moves_and_turns`: a camera a unit to the right moves the beams left, a turn of 0.03 to the left moves them 18 to 28 columns right (120 × tan 10.8° is 23), a half turn shows others, a depth nearer than every beam keeps every colour, and 400 steps walking and turning through the beams show no streak;
- `beams_follow_the_camera_through_first_person_and_showcase`: whenever the camera turned or moved between two frames, the beams' cells changed (39 turns and 50 moves in first person, 15 and 52 in Showcase);
- `ten_thousand_segments_within_every_cap` and `travel_meets_every_design_and_passes_fish` now meet all five designs; the eight-hour run checks the food's pool and bounds.

`tests/wm_host.rs`: 60 passed.

**QEMU x86-64** (on i9 through Effector: QEMU 8.2.2, 4 CPUs):

- **The reef suite**, 5 minutes at 1920 × 1080, `travel`, seed 2026, the pool within 24 checked each minute. It passed twice:

  | Commit | The model | Eaten | Frames a second | Frame, avg | Key to the state line (median / most) | Memory | Dropped |
  |---|---|---|---|---|---|---|---|
  | `a6697bdd5` | off | 26 | 9.8 | 26 ms | 19 / 71 ms | 318 KiB | 0 ms |
  | `ce20b4d83` | on | 18 | 10.0 | 26 ms | 31 / 58 ms | 340 KiB | 0 ms |

  Both had at most 22 fish and 303 MiB free. At `24b625140`, another suite of MOB's loaded the machine: the reef passed, 25 eaten, but at 5.4 frames a second with 26,400 ms dropped.
- **The wm suite** passed at `ce20b4d83`, its 20 checks: the reef of seed 7 on 160 × 50 cells in 184 KiB, 3,713 glyphs read off the screen and 5,021 points moving; fish-eye and Showcase through the beams in the world (000-APP-0172).
- **A look by eye on x86-64 QEMU** (`a845edad0`). Frames of the reef suite (1920 × 1080, `travel`), the aquarium of seed 7 (1280 × 800), fish-eye and Showcase were looked at:
  - the beams stand in the world as lighter columns of water. They lean and thin towards the surface, and the camera moves and turns through them;
  - at these distances the food and the two new designs cannot be told apart from the other fish.
- **QEMU aarch64** (on i9 through Effector: QEMU 8.2.2 for aarch64, TCG on x86-64, 4 CPUs; AAVMF's ramfb at 800 × 600, 100 × 37 cells). The wm suite's checks assume x86's 1280 × 800, so on aarch64 the reef suite carries the aquarium, with `--reef-motion` (`4cbfc5ced`) for the modes beside travel. Each ran 3 minutes from seed 2026 at 10 frames a second and passed:

  | Run | Commit | Model | Frame avg / most, ms | Frames a second | Fish at most | Eaten | Decisions | µs a step avg / most | Scene | Key to wm's line |
  |---|---|---|---|---|---|---|---|---|---|---|
  | travel | `3689cb08a` | on | 21 / 49 | 10.6 | 22 | 8 | 10,018 (15 put off) | 257 / 6,385 | 134 KiB | — |
  | fish-eye | `4cbfc5ced` | on | 20 / 47 | 10.6 | 12 | 6 | 5,962 (4 put off) | 160 / 4,926 | 134 KiB | 17 ms |
  | Showcase | `4cbfc5ced` | off | 20 / 48 | 10.6 | 17 | 4 | — | — | 113 KiB | 17 ms |
  | travel | `4cbfc5ced` | off | 20 / 64 | 10.6 | 22 | 12 | — | — | 113 KiB | 13 ms |

  Every run: 0 ms dropped, the scene's memory the same throughout, 367 MiB free from the first minute to the end. The key's time is the median of 3. The times are QEMU's emulation of an ARM CPU on an x86-64 host, not an ARM machine's (MC-12.1).
  - the food stayed within its pool of 24 (8 to 13 morsels here) and was eaten in every motion: 12 morsels in travel, 6 in fish-eye, 4 in Showcase.
- **A closer look in this container** (2026-12-10): a host program printed each fish design and a morsel as the renderer draws them. Up close the unicornfish shows its horn ahead of the forehead, the moray is long with its wave, and the morsel shows its antennae. At 800 × 600 or 1280 × 800 and the reef's distances they stay a few cells wide.
- **Not done yet:** a closer look on a named target, on a machine running MIND Core (`wm` started there by hand).

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
