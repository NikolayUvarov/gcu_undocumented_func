# 000-APP-0175 — The aquarium's water and sand colours, each on or off

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-11) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Aquarium water/sand switches and travelling-camera light correction", 2026-12-11; `APP/2026-12-11T0923Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1, MC-12.3

## Problem

The aquarium ([000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)) paints every cell's background: the water's colour above the horizon, from shallow to deep, and the sand's below it, both fogged with the distance. The maintainer wants each of the two colours on or off on its own. With a colour off, its cells are black, and the fish, plants, sand glyphs, light and its controls stay as they are.

## Plan

1. **The settings:** `aquarium-water = on | off` and `aquarium-sand = on | off` in `data/wm.conf`, both `on` by default, read and written as the other `aquarium-*` settings are, and two rows of the Settings page's Background part, `Water` and `Sand`.
2. **The colours:** `View`'s row colours take the two choices. Water off: black where the water was. Sand off: the water's colour where the sand was, black when the water is off too. What fades into the fog fades into the row's colour, black where it is off.
3. **The light:** a beam still shows on black: it adds its own sunlight to the water as well as brightening it ([000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md)).
4. **Changing them** keeps the reef, the fish and the camera: only the colours change, at the next frame.

## Acceptance criteria

- Host tests: the four combinations give the colours above, black where a colour is off and the light visible there; with both on, a frame is the same as before the settings; fog fades into the row's colour; `data/wm.conf` and Settings read, write and refuse bad values as for the other settings.
- The QEMU wm suite passes on x86-64 with the settings in its configuration.
- The tools README (English and Russian) names the settings and the rows.

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) (the board check).
