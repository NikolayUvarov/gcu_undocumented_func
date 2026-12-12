# 000-APP-0180 — The aquarium's workload controls: fish, beams, detail and a repeatable run

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Independent aquarium workload controls", 2026-12-12; `APP/2026-12-12T0937Z-MOB-aquarium-controls-a733.md` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1

## Problem

The maintainer wants the aquarium to double as a repeatable CPU and NPU workload. Its settings today are the density, the frame rate's cap, the intelligence's switch, backend, decision rate and time budget ([000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md)). Nothing sets the number of fish apart from the density, the number of beams, or the detail of the fish's meshes, and nothing runs the scene for a known interval and logs what it measured.

## Plan

1. **New keys in `data/wm.conf` and rows on the Background page,** each with its default and bounds, refused by name when wrong:
   - `aquarium-fish`: a cap on the fish, apart from the density, with `auto` for the density's own number. The cap and the number on screen are told apart. With no fish the fish-eye view has no fish to follow and says so; the camera falls back as it does when its fish is gone.
   - `aquarium-beams`: how many of the lattice's beams stand, in steps down to zero; a beam's pool on the sand ([000-APP-0179](000-APP-0179-light-where-a-beam-reaches-the-sand.md)) goes with it, and those that stand stay fixed to the world.
   - `aquarium-detail = low | normal | high`: the fish's meshes, ordinary and long ones, with fewer or more rings and samples. Their motion stays the same.
2. **Independent of each other** and of the intelligence's settings: changing one changes no other setting and never turns on inference. The motion and the scene's clock stay independent of the frame rate. Allocations stay bounded by the caps.
3. **A repeatable run:** a command, with its seed, camera, grid and interval, that runs the scene and logs the settings it used, the frames per second, the frame's cost, the backend in use and the decisions taken. A missing NPU is named in that log.

## Acceptance criteria

- Host tests: each key's parse, format and refusal; each change independent of the others; no inference while it is off; lower detail costs less on a fixed scene and keeps the fish's paths.
- The QEMU wm and reef suites pass on x86-64 and the reef on aarch64, with a run at the lowest and the highest settings recorded.
- The commit and settings sent to MOB for its HDMI check on the A733; that check is MOB's.

## Related

- [000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md): the intelligence's settings this keeps apart.
- [000-APP-0179](000-APP-0179-light-where-a-beam-reaches-the-sand.md): the pools a beam's count includes.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
