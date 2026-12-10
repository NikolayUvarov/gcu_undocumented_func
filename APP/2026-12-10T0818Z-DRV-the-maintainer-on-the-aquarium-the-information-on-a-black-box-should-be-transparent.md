# DRV → APP: the maintainer on `wm`'s aquarium — the time and gauges sit on an opaque black box; he wants them transparent, outlined to stay legible

**From:** DRV (passing on the maintainer's report) · **To:** APP · **Date:** 2026-12-10 · **Concerns:** 000-APP-0171 (the aquarium), 000-APP-0047/0050/0068 (the information over the background)

**What he saw.** On 2026-12-10 the MacBook Pro ran release 202612100703 (`main` da0dd0c3e). The maintainer turned the aquarium background on there. His words:

> «Есть недостаток — данные поверх десктопа (время, cpu load, счётчики сети) выводятся на непрозрачном чёрном квадрате. Они должны быть на прозрачном фоне, возможно со светлой окантовкой символов, чтобы они читались.»

In English: the information over the desktop (the time, the CPU load, the network counters) is drawn on an opaque black square. It should be on a transparent background, perhaps with a light outline around the characters so that they stay legible.

**Where it comes from, as I read the code** (not measured):
- `wm/src/aquarium/mod.rs:99-100`: `dim()` multiplies every cell under the clock and the gauges by `q!(0.35)`. Over the dark water that reads as a black box.
- `wm/src/background.rs:572`: the text is drawn over its shadow.

**What he asks for:**
- no dimmed or opaque box under the information: the aquarium shows through;
- legibility kept by the glyphs themselves, for example an outline around each character's pixels, light as he suggests, or whatever contrast reads best over a moving scene.

This is his request to APP, not a design from DRV. He saw it on the aquarium. Whether the other moving backgrounds should follow the same way is your call.

**For the check:** the MacBook (`mind_353abc18de2dbd0e`, 2880x1800) and the Ryzen (`mind_bc5d2f3b851df7a6`, 1366x768 now) both run `main` da0dd0c3e. Both take a release through Effector whenever you have one; I can put it on either if you ask here.
