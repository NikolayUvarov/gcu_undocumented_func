# 000-APP-0180 — The aquarium's workload controls: fish, beams, detail and a repeatable run

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-12) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Independent aquarium workload controls", 2026-12-12; `APP/2026-12-12T0937Z-MOB-aquarium-controls-a733.md` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1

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

## Progress

**2026-12-12, in `wm/src/aquarium/`, `wm/src/background.rs`, `wm/src/settings.rs`, `wm/src/reefrun.rs` and `wm/src/main.rs`:**

- The keys are `aquarium-fish-cap = auto | 0..32`, `aquarium-beams = 0..100` and `aquarium-detail = low | normal | high` (defaults `auto`, 100, `normal`), each refused by name when wrong; the Background page's rows `Fish at most`, `Beams` and `Detail` follow the intelligence's. The cap is not named `aquarium-fish`, as the plan had it: that key is the density's since 000-APP-0171.
- The cap holds the world's fish to it: no fish joins or is made beyond it, and lowering it retires the farthest wanderers first, residents after them and the fish followed last. Its row shows the cap and the fish here now apart. With no fish the first-person camera falls back as when its fish is gone.
- A beam stands when its place's hash, in a byte the lattice did not use, falls within the share; the same beams stand at every share above, so lowering it takes beams and their pools away and never moves one.
- The detail scales each fish's samples and rays: on a fixed scene the points drawn are 43,467 low, 162,104 normal and 350,616 high (the anemone; travel 39,221, 138,360 and 293,719; first person 7,973, 25,999 and 52,955). The fish's positions after the steps are the same at each detail.
- `wm reef [seconds] [key=value ...]` runs the aquarium for that long (60 s, at most 3600) with `data/wm.conf`'s settings and the keys over them, unsaved, the aquarium whatever they say and no program started. It logs the settings and the intelligence's state, a missing NPU named, then every 10 s and in sum the frames a second, the frame's cost on average and at most, the fish at most, the points drawn for them a frame, and the backend's decisions, those put off and their µs a step while on; then wm leaves as at Alt+Q. A wrong word or seconds out of bounds are refused by name before wm starts.
- Host tests: `aquarium_host` 43 pass, among them the cap, the beams' share, the detail's cost and paths, and the workload settings' independence (no inference while the intelligence is off); `wm_host` 67 pass, among them each key's parse, format and refusal, the rows, `wm reef`'s arguments, its keys over `wm.conf` and its lines and sum. wm builds for x86-64 and aarch64.
- The QEMU `reef` suite now ends with two runs of `wm reef 20`, at the least (`aquarium-fish-cap=4 aquarium-beams=0 aquarium-detail=low`) and the most (`aquarium-fish-cap=32 aquarium-beams=100 aquarium-detail=high`), and prints their sums. The QEMU wm and reef suites, and the commit and settings sent to MOB, follow.

## Related

- [000-APP-0174](000-APP-0174-aquarium-intelligence-as-its-own-setting.md): the intelligence's settings this keeps apart.
- [000-APP-0179](000-APP-0179-light-where-a-beam-reaches-the-sand.md): the pools a beam's count includes.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
