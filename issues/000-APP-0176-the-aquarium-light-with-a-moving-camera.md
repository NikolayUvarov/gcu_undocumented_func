# 000-APP-0176 — The aquarium's light with a moving camera: continuous, brighter, and moving by itself

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** in progress (2026-12-11): written, with host tests that fail on the code before; the QEMU wm and reef suites pass on x86-64 and the reef in three motions on aarch64; in `main` since 2026-12-12 (707b0e9d5); MOB's check on the A733 to come · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Aquarium water/sand switches and travelling-camera light correction" and its two follow-ups, 2026-12-11; `APP/2026-12-11T0923Z`, `0933Z` and `0956Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1, MC-12.3

## Problem

On the Orange Pi 4 Pro's HDMI the maintainer finds the light shafts natural in fish-eye but not with the moving third-person camera (`travel`, and Showcase's journey). He also asks for brighter rays, and for the light to move by itself, even when the camera stands still: a source that drifts with the surface's waves, a beam whose angle and width change, a strength that varies gently and not in step. There must be no strobing, no randomness from frame to frame, and no phase reset when the world's window moves. The movement must follow the simulation's time, not the frame rate. The rays must still fade before near clipping and far segment replacement.

## Plan

1. **Diagnose** the travelling camera against fish-eye with the same world and time: translation, yaw and pitch, the near plane, and the window's moves.
2. **Correct the cause**, with a host regression that fails on the code before.
3. **Move the light** on the scene's clock: each beam's source drifts on the surface's waves more than its foot, so it leans this way and that; its width and strength change a little. Each beam is out of step with the others, and the phases come from its place in the world.
4. **Brighten it,** and keep it visible on dark water and on none ([000-APP-0175](../issues-done/000-APP-0175-water-and-sand-colours-on-or-off-in-the-aquarium.done)).

## Acceptance criteria

- Host tests:
  - the travelling camera's light changes by degrees, with no cell lit or put out at once, across the window's moves;
  - a beam moves by itself slowly, out of step with the others, the same whatever the window's origin;
  - the light and its dust move with the picture, not with the screen;
  - a camera that stands still sees the light move;
  - the existing tests of the beams in the world, their occlusion and the near plane still pass.
- The QEMU wm and reef suites pass on x86-64, and the reef suite in its three motions on aarch64.
- MOB's check on the A733 with a fixed camera, `travel`, fish-eye and Showcase.

## Progress (2026-12-11)

**The cause.** A probe drew the light alone on a grey screen, the same world and time, and measured each cell's change from one 50 ms step to the next. Three defects showed with the travelling camera, none of them in the camera's turns, the near plane or the window's moves:

1. **The far end.** A beam beyond the fog's far end (28 units) was not drawn, and one just inside it kept two fifths of its strength, since the fog takes only 0.6 of the light. So a beam came in at once there. The journey moves steadily towards new beams, so this happened all the time; in fish-eye the camera is slower and turns, and beams come in from the sides.
2. **The ends of a beam.** A row where a beam ends was drawn only while the row's middle was on the beam, at full strength. As the camera came nearer, the projected end crossed a row's middle and the whole row lit or went out at once.
3. **The dust.** Which cells showed dust was chosen by the screen's row, so the beams slid through a pattern fixed on the screen.

Before: a camera gliding along z changed a cell by 20 levels of 255 in a step, the brightest light being 70; the real journey by 23, the brightest 105, with cells lit or put out at once. After: 8 and 13 of 105, none at once. The beams' places come from their lattice in the world's absolute coordinates, and a window's move changes none of them; the test crosses ten windows.

**What changed** (`wm/src/aquarium/draw.rs`):
- a beam fades out over the last 8 units before the fog's far end;
- a row where a beam ends takes the share of the row the beam covers;
- the dust is points fixed on the beam in the world: three places a unit up and eight half widths across, one in seven of them showing, drawn where the beam is bright;
- `beam_at` gives each beam at a time: its source drifts on the surface's waves (0.55 and 0.2 units across, on waves of 14 s and 9 s, and 0.3 along, on 11 s), more than its foot (0.18), so it leans this way and that; its width is 0.45 ± 0.13 and its strength 0.8 ± 0.19, each on waves of their own. Each beam takes its phases from its place in the lattice, with a wave passing across it, so beams are out of step and a window's move resets none. The earlier strength pulse (0.65 ± 0.35, every 2.7 s) is gone;
- brighter: the glyphs behind a beam 0.57 brighter (from 0.42), the water 0.38 (from 0.3) and the sunlight rgb(18, 34, 44) added, so a beam shows on dark water and on none;
- the water behind a mote in front of a beam is lit, the mote not: a bright beam no longer showed dark squares around the motes.

**Host tests** (`tests/aquarium_host.rs`, 32 pass): `the_light_changes_by_degrees_as_the_camera_travels_and_the_window_moves`, `the_light_moves_by_itself_slowly_and_out_of_step_whatever_the_window` and `the_light_and_its_dust_move_with_the_picture_not_the_screen_and_are_brighter`. The first and the third fail on the code before (cells lit at once; dust on fixed rows; the brightest light 49 levels against more than 50); the second needs `beam_at`, which is new. In fish-eye and Showcase the camera turns up to 0.015 of a turn a step, moving everything on the screen by about 11 columns; there the step-by-step measure says nothing of the light, and the turning views are covered by the existing tests of the beams in the world.

**QEMU, on i9 (2026-12-11):**
- the wm suite on x86-64 passed at 7c0222a24 and 2bfca711c;
- the travelling reef on x86-64, 3 minutes at 1920×1080, passed at 7c0222a24 and 2bfca711c: 10 frames a second, 25 ms each, none dropped;
- the reef on aarch64 at 95c56542f, 3 minutes at 800×600 in each motion, passed: fish-eye with the model on, Showcase and travel, 10.6 frames a second, 21 ms each, none dropped.

What remains is MOB's check on the A733 (asked on `internal-dev-messages`, `MOB/2026-12-11T…-APP-aquarium-requests-are-0175-to-0177-in-fast-test.md`).

## Related

[000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md) (the beams in the world), [000-APP-0175](../issues-done/000-APP-0175-water-and-sand-colours-on-or-off-in-the-aquarium.done), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md). Follow-ups: [000-APP-0179](../issues-done/000-APP-0179-light-where-a-beam-reaches-the-sand.done) (the light on the sand) and [000-APP-0181](../issues-done/000-APP-0181-bright-and-soft-aquarium-palettes.done) (this light kept as the palette `soft`, the one before it as `bright`, the default).
