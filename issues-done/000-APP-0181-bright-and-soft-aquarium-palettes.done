# 000-APP-0181 — Bright and soft aquarium palettes, bright by default

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** in progress (2026-12-12): written, with host tests and the QEMU wm suite on x86-64 · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Bright and soft aquarium palettes", 2026-12-12; `APP/2026-12-12T1723Z-MOB-bright-and-soft-aquarium-palettes.md` on `internal-dev-messages`) · **Roadmap:** track G; H / 205 · **Constitution:** MC-5.1, MC-12.1, MC-12.3

## Problem

The maintainer compared the MacBook Pro running `71de696925e6` with the Orange Pi 4 Pro running `efc9e9103398` and wants both looks on every machine, the MacBook's by default. The difference is the light pass: [000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md) raised a beam's gains from 0.42 and 0.30 to 0.57 and 0.38 and added sunlight rgb(18, 34, 44) to the water, which washes the deeper blue water between the fish. The reference measurements are in [docs/boards/orangepi4pro-a733-bringup.md](../docs/boards/orangepi4pro-a733-bringup.md#aquarium-palette-references--2026-12-12).

## Plan

1. **`aquarium-palette = bright | soft` in `data/wm.conf`,** `bright` when the key is missing on every machine; a wrong value is refused by name and the default kept.
   - `bright`: the gains 0.42 (glyphs) and 0.30 (water), no sunlight added.
   - `soft`: the gains 0.57 and 0.38 and the sunlight rgb(18, 34, 44).
2. **A Palette row on the Background page,** next to Water and Sand.
3. **Applied at the next frame:** the scene, its seed, clock, camera, fish, brightness and the water and sand switches stay as they were. The beams' motion, fading and occlusion, and a beam's light over black water, stay in both.

## Acceptance criteria

- Host tests: a missing, valid and wrong key; saved and read again; switched back and forth in a paused scene with nothing else changed.
- The upper water's light measured as MOB's reference describes (Showcase, seed 2026, density 3, speed 5, brightness 90, steps 0 to 590) on the 180×56 and 430×90 grids: `bright` gives `#0C263F` and `#0C253E`, `soft` gives `#173B5B` and `#153857`.
- The QEMU wm suite passes on x86-64, and the reef suite on x86-64 and aarch64.
- The build and settings sent to MOB for its HDMI check; that check is MOB's.

## Progress

**2026-12-12, in `wm/src/aquarium/`, `wm/src/background.rs` and `wm/src/settings.rs` (e451237cb):**

- `aquarium-palette = bright | soft`, `bright` when the key is missing and when a value is refused by name; the Background page's Palette row. `bright` lights what is behind a beam by 0.42 and 0.30 and adds no sunlight over coloured water; on black water it adds the light the water's colour would have shown there, so a beam still shows. `soft` is 0.57 and 0.38 with the sunlight rgb(18, 34, 44) on all the water. The choice changes only the colours, at the next frame.
- Host tests: the upper water measured as MOB's references describe gives them exactly, `bright` `#0C263F` and `#0C253E`, `soft` `#173B5B` and `#153857` (180×56 and 430×90); the key read, written and refused; the row cycled; a paused scene switched back and forth with its glyphs and state kept; a beam's light on black water in both.
- QEMU on x86-64 at e451237cb, on the maintainer's i9 through Effector: the wm suite passed (1102 s), its check comparing the two palettes on a paused scene among them.
- The reef suites on x86-64 and aarch64 run with 000-APP-0180's commit, which holds this one; the build and settings for MOB follow them.

## Related

- [000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md): the brighter light that became `soft`.
- [000-APP-0175](../issues-done/000-APP-0175-water-and-sand-colours-on-or-off-in-the-aquarium.done): the water and sand switches.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
