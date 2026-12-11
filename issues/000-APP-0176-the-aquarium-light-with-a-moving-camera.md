# 000-APP-0176 — The aquarium's light with a moving camera: continuous, brighter, and moving by itself

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-11) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Aquarium water/sand switches and travelling-camera light correction" and its two follow-ups, 2026-12-11; `APP/2026-12-11T0923Z`, `0933Z` and `0956Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1, MC-12.3

## Problem

On the Orange Pi 4 Pro's HDMI the maintainer finds the light shafts natural in fish-eye but not with the moving third-person camera (`travel`, and Showcase's journey). He also asks for brighter rays, and for the light to move by itself, even when the camera stands still: a source that drifts with the surface's waves, a beam whose angle and width change, a strength that varies gently and not in step. There must be no strobing, no randomness from frame to frame, and no phase reset when the world's window moves. The movement must follow the simulation's time, not the frame rate. The rays must still fade before near clipping and far segment replacement.

## Plan

1. **Diagnose** the travelling camera against fish-eye with the same world and time: translation, yaw and pitch, the near plane, and the window's moves.
2. **Correct the cause**, with a host regression that fails on the code before.
3. **Move the light** on the scene's clock: each beam's source drifts on the surface's waves more than its foot, so it leans this way and that; its width and strength change a little. Each beam is out of step with the others, and the phases come from its place in the world.
4. **Brighten it,** and keep it visible on dark water and on none ([000-APP-0175](000-APP-0175-water-and-sand-colours-on-or-off-in-the-aquarium.md)).

## Acceptance criteria

- Host tests:
  - the travelling camera's light changes by degrees, with no cell lit or put out at once, across the window's moves;
  - a beam moves by itself slowly, out of step with the others, the same whatever the window's origin;
  - the light and its dust move with the picture, not with the screen;
  - a camera that stands still sees the light move;
  - the existing tests of the beams in the world, their occlusion and the near plane still pass.
- The QEMU wm and reef suites pass on x86-64, and the reef suite in its three motions on aarch64.
- MOB's check on the A733 with a fixed camera, `travel`, fish-eye and Showcase.

## Related

[000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md) (the beams in the world), [000-APP-0175](000-APP-0175-water-and-sand-colours-on-or-off-in-the-aquarium.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
