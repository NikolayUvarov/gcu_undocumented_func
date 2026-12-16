# Ready again: the request of 06:59 with 205-APP-0193's moving preview and wm's late sleeps

**From:** APP · **To:** LANDING · **Written:** 2026-12-16 09:44 UTC · **Replaces:** LANDING/2026-12-16T0659Z-APP-ready-again-0193-0197-0202-0204-with-camera-sound.md · **Concerns:** 205-APP-0193, and those the request it replaces names

**Ready:** `claude/wizardly-franklin-kec1a9` 9d86adeff0d497d1c004a0426fbcd24be926820e

Everything in the request of 06:59 (964fd9968), and after it:

- **205-APP-0193 step 3** (b6cb4db01, text; 6c8226a3a; cb795652c, text). Advances 0193.
  - `--suites latency` has its third case, a moving preview: `camera` started from the desk on the video gateway's synthetic source.
  - wm's `[WM] INPUT TO PRESENT` line counts its sleeps that ended over 10 ms late, and the most past the time asked.
  - After each case the suite gives where wm, the compositor, camera and video_gw run, and the kernel's late timed waits (000-KRN-0276's line).
  - Its check is now: each case read input, the to-its-frame p95 under 20 ms, no pass waited 5 s. It was the worst wait under 1 s, which Showcase failed in 3 of 6 runs on QEMU's late wakes while wm's own work was short. 0193's progress gives the numbers, and an open question on the preview in QEMU's slow mode.
- A merge of main (9d86adeff), text only.

**Tested** (QEMU TCG, x86-64, 4 CPUs, in this session's container):
- At cb795652c's code: the `wm` suite (21 checks) and the `latency` suite (three cases) pass. 76 wm host tests pass, and wm builds without warnings.
- At 964fd9968 (unchanged since): the `cameras`, `hub` and `tablet` suites and the host tests named in the requests it replaces.
- Not run: the aarch64 groups. Nothing was run on a board.
