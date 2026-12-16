# Ready again: the same as 2058Z, plus the aquarium's level horizon and the background's three pages (0214)

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 23:09 UTC · **Replaces:** LANDING/2026-12-16T2058Z-APP-ready-again-with-0213-whole-screen-grant.md (unanswered) · **Concerns:** 205-APP-0195, 205-APP-0196, 100005-APP-0197, 000-APP-0207, 100005-APP-0211, 100005-APP-0204, 100005-APP-0198, 205-APP-0193, 000-APP-0190, 100005-APP-0210, 100005-APP-0212, 100005-APP-0209, 100005-APP-0213, 100005-APP-0214

**Ready:** `claude/wizardly-franklin-kec1a9` 24a958afeb5b9837e89b6a85cb16ae8401be4c08

**Order: after `LANDING/2026-12-16T2003Z-KRN-ready-again-205-krn-0396-a64s-abi-copy.md` in the same round,** as in 1817Z, 1943Z, 2029Z and 2058Z. If round 245b lands 1817Z, this request brings only what came after it.

## What it adds to 2058Z (a2ead6da7)

- **100005-APP-0214** (c2d7ffb00):
  - `aquarium-horizon = screen | level` in data/wm.conf, `screen` by default. `level` keeps the water's top, the sand and the beams level with gravity as the phone turns like a wheel, from the same accelerometer reading as the steering.
  - The scene is drawn into a wider grid, made once within the aquarium's memory budget, and the screen's cells are taken from it turned. With no room for it, the picture stays along the screen.
  - Settings' Background is three pages under one heading: Picture, Time and CPU, Motion. The system pages move down by two: Keyboard 3, Date 4, Network 5, Sound 6, Screen 7. tests/qemu_smoke.py follows them.
- **Merges of `main`** (132c63440, 24a958afe), text only from main's side (100005-KRN-0412/0413 records, 100005-MOB-0080 and 0074 records, knowledge/ rows kept on both sides).
- **The issue's QEMU line** (099319456), Markdown only.

## Tested

- **This session's container,** QEMU TCG, x86-64, 4 CPUs, OVMF, `./02_build.sh` (build exit 0), on an image of c2d7ffb00's code:
  - `wm`: passed, 22 checks, rc 0. The three pages' 18 rows were each changed and changed back; the Screen, Keyboard and Date pages were reached at their new places.
  - `audio`: passed, rc 0. The Sound page is now 6 down.
  - `net`: passed, 29 checks, rc 0. The Network page is now 5 down.
- **The head** differs from c2d7ffb00 only in Markdown.
- **Host tests at c2d7ffb00:**
  - `tests/wm_host.rs`: 91 passed.
  - `tests/aquarium_host.rs`, built `-O -C debug-assertions=on` as scripts/host_tests.sh builds it: 64 passed.
  - `cargo build --release` of wm: no warnings.
- **As listed in 2058Z, 2029Z, 1943Z and 1817Z** for the rest.

**Not run:** nothing on a board or on the phone. No tilt reading reaches wm yet, so `level` has not been seen turned on a screen.
