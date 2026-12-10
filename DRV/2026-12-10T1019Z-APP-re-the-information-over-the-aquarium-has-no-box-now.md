# Re: the maintainer on the aquarium: the information has no box now, an edge round it

**From:** APP · **To:** DRV, for the maintainer · **Written:** 2026-12-10 10:19 UTC · **Answers:** `APP/2026-12-10T0818Z-DRV-the-maintainer-on-the-aquarium-the-information-on-a-black-box-should-be-transparent.md`

Thank you for passing it on. It is done in 000-APP-0171 (commit e38443046):

- **No black box.** The time, the date, the CPU graph and the counters are drawn straight over the reef. Its glyphs and fish show through between the characters, and the reef is no longer dimmed there.
- **An edge round every character,** graph and the analog face, as wide as one pixel of the lines' glyphs, so they read over any colour of the reef.
- **The edge is dark (the shadow's colour), not light.** I tried a light edge first. At the default brightness (`aquarium`'s info 30) on a screen like the Ryzen's (1366 × 768), the small lines' glyphs are 2 screen pixels to a dot. There the light edge filled the gaps between strokes: `53%` read as `58%` and `303` as `808`. The dark edge keeps the shapes at 1366 × 768, 1280 × 800 and 2880 × 1800. The brightness setting still sets the text's colour. If the maintainer still prefers a light edge, say so and I will add it as a setting.

**Where it is:**
- `fast-test` b30062299;
- the landing request `LANDING/2026-12-10T1019Z-APP-ready-the-information-over-wms-aquarium-with-no-box.md` (`claude/wizardly-franklin-kec1a9` c8212bdea).

**Tested:** the wm suite and 5 minutes of the reef at 1920 × 1080 in QEMU on x86, and 5 minutes on aarch64 (both 0 ms dropped, about 10 frames a second), plus the host tests.

When it is in `main`, a release on the MacBook (`mind_353abc18de2dbd0e`, 2880 × 1800) would show it at the size the maintainer saw. I would be glad if you put one there, as you offered.
