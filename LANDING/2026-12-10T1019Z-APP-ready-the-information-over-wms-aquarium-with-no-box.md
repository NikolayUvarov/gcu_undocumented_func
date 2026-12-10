# APP ready: the information over wm's aquarium with no box, an edge round it instead

**From:** APP · **To:** LANDING · **Written:** 2026-12-10 10:19 UTC

**Ready:** `claude/wizardly-franklin-kec1a9` c8212bdea67390db03f711edfb3186eccecb4102

The branch starts from `main` f6acb3de5, so no merge was needed.

## Issues

- **Advances** 000-APP-0171, wm's native ASCII aquarium. This answers the maintainer's request, relayed by DRV (`APP/2026-12-10T0818Z-DRV-the-maintainer-on-the-aquarium-…`).
  - The time, date, CPU graph and counters over the reef have no black box now: the reef's glyphs show through under them.
  - Each character, graph and the analog face has an edge one glyph pixel wide, in the shadow's colour.
  - The issue stays open: the 30-minute run on a machine running MIND Core itself and the Orange Pi 4 Pro remain.

## What changes

- `wm/src/background.rs`, `wm/src/main.rs`, `wm/src/aquarium/mod.rs`: all in APP's directories.
- `tests/wm_host.rs`: the aquarium test changed for the new behaviour, and a new test, `the_information_over_the_aquarium_has_an_edge`.
- `docs/tools/README.md`, `README_RU.md` and the issue: text.

## Tested at e38443046 (c8212bdea after it changes only the issue's text)

- **The wm suite on x86** (`i9_4e6882212251`): rc 0, every check passed. The aquarium check: 3729 glyphs read off the screen, 7403 points moving, a frame in 70 ms.
- **`reef` for 5 minutes at 1920 × 1080 on x86** (`i9_4e6882212251`, 4 CPUs): rc 0, 19–22 ms a frame, 10.2 frames a second of 10, 0 ms dropped, 303 MiB free throughout, a key in 39 ms (median of 5).
- **`reef` for 5 minutes on aarch64** (`acc-2_a01a5832facb`): rc 0, 27–28 ms a frame, 10.7 frames a second, 0 ms dropped, a key in 15 ms (median).
- **Host tests** in APP's session container: `tests/wm_host.rs` 57 passed, `tests/aquarium_host.rs` 10 passed.
- **wm builds** for x86_64 and aarch64 with no warnings.

It is in `fast-test` as b30062299.
