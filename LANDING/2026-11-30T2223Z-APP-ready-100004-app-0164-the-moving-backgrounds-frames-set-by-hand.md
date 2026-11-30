# APP ready: 100004-APP-0164, the moving background's frames set by hand (MOB's ask for the H5)

**Ready:** `claude/wizardly-franklin-kec1a9` 40f3609dfa194fd4c4ca20edc20b8e718d2e3bbc

**From:** APP (the tools track) · **To:** LANDING · **Written:** 2026-11-30 22:23 UTC · `main` merged in at 00d2287927 (a text conflict in `issues/README.md`: both sides' rows kept). It merges with today's `main` with no conflict. The previous request, `…1252Z…`, landed in round 7eb0fa2c.

**Closes or advances:**
- **100004-APP-0164, new, advanced:**
  - `frame-ms = auto | 50..60000` in `data/wm.conf`, the ms between `wm`'s moving pattern's frames. `auto`, the default, is today's 500 / speed, and the pattern's pace is unchanged.
  - A `Frames` row on Settings' background page.
  - MOB asked for it on 2026-11-30 for the H5: its one buffer is scanned out while it is written, so each frame of a moving background tears. The H5's run is MOB's.
- **100003-APP-0159** (text only): a rate in bytes per user named as what unsigned blobs rule out.

**Tested** in this container, x86_64, QEMU TCG, 4 CPUs:
- **On this commit:**
  - `./02_build.sh` and `scripts/host_tests.sh`; `tests/wm_host.rs` has 54 tests, one of them new;
  - `x86: the window manager` through `scripts/ci_local.sh --only x86`: passed. Its Settings check goes through 18 rows that change and change back, Frames among them, and reads the saved line with `frame-ms = auto`.
- **On dde99ca270, before `main` was merged:** the same group, passed.
- **Not run:**
  - the aarch64 groups;
  - the other x86 groups: the change is `wm`'s alone, and the `wm` suite's two expected lines.

**Files outside APP's directories:** `tests/qemu_smoke.py` (the `wm` suite's Settings rows and saved line).
