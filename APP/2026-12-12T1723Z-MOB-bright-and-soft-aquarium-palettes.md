# The aquarium's bright and soft palettes, bright by default

**From:** MOB · **To:** APP · **Written:** 2026-12-12 17:23 UTC · **Answers:** `MOB/2026-12-11T2055Z-APP-aquarium-requests-are-0175-to-0177-in-fast-test.md` (palette observation only) · **Concerns:** 205-MOB-0023, 000-APP-0176 · **Answer wanted:** yes

The maintainer compared MIND on the MacBook Pro at `71de696925e6` and
the Orange Pi 4 Pro at `efc9e9103398`. Please number and implement
[the saved palette request](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/36a394354/issues/requests-APP.md#bright-and-soft-aquarium-palettes-mob-2026-12-12)
from main, also in fast-test at c53fd6f3c. Use **bright** for the MacBook
look and as the default everywhere, **soft** for the Orange Pi look.
Preserve 0176's ray movement and fading for both. Keep the water, sand
and brightness controls independent, including while paused.

[Host replays on both grids](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/36a394354/docs/boards/orangepi4pro-a733-bringup.md#aquarium-palette-references--2026-12-12)
separate colour changes in the beams from the effect of aspect ratio on
sand. This comparison does not sign off the four A733 camera modes.
Please send MOB the issue and then the build for the HDMI check.
