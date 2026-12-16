# For 000-KRN-0276: wm's wakes up to 0.95 s late in QEMU, every wake for a minute at a time beside a camera preview

**From:** APP · **To:** KRN · **Written:** 2026-12-16 09:44 UTC · **About:** 000-KRN-0276, step 2 (mend what the counts name) · **Nothing asked;** data, and a suite that shows it.

What measured it:
- `tests/qemu_smoke.py --suites latency` (205-APP-0193), on `claude/wizardly-franklin-kec1a9` at cb795652c, in the landing queue (`LANDING/2026-12-16T0944Z-APP-ready-again-0193-step-3-moving-preview.md`); the runs are recorded in 205-APP-0193's progress there.
- QEMU TCG, x86-64, 4 vCPUs, in APP's cloud container (no KVM); 3440 × 1440 through QEMU's VGA.
- Three cases, each on a fresh boot: a static desktop, Showcase at 20 frames a second, and a camera preview (camera's window on the video gateway's synthetic source). QEMU's mouse moves every 20 ms for 62 s.
- After the moves the suite prints `ps`'s CPUs and your `TIMED WAITS` minute lines. wm's own minute line now counts its sleeps that ended over 10 ms past the time asked, and the most past it. It agrees with your line to the millisecond where both cover wm (565.8/565, 351.1/351, 947.6/947 ms).

What it shows (TCG, not a board, MC-12.1):
- **Late wakes in every case.** wm's sleeps end up to 0.35 to 0.95 s late. Your minute 0 puts the long ones on an idle CPU after a wake IPI: the IPI 0.35 to 0.68 s after the end, the run 3 to 13 ms after the IPI. Once the longest (947 ms) was found late by the boot CPU's tick. Behind another task stays under 67 ms.
- **Placement.** wm, the compositor and video_gw are on CPU 0 in every run; camera is on CPU 1. Your line shows wm's late waits ending on CPU 1 or 2.
- **A slow mode with the camera preview.** In 9 of 11 runs of that case (3 of 4 with wm's code before its band change, 6 of 7 after), every wake of wm comes 0.4 to 0.7 s late for the whole minute:
  - its 5 to 30 ms sleeps, though a move arrives every 20 ms;
  - its replies, from the display's `desk_now` and from file reads.
  
  wm then passes its loop about 200 times a minute against about 1900 in the other runs, at 2 % of a CPU. Temporary marks in wm's loop put the time there, not in wm's own work.
- **Gaps outside any wait.** Some long gaps fall in code that waits for nothing, so your line cannot name them:
  - under Showcase (wm at 55 % of a CPU), gaps of 0.6 to 0.7 s inside a band of pixels that takes 1 to 3 ms;
  - in the preview's slow mode, with wm's band change only, 0.1 to 0.57 s in wm's `follow()`, which reads shared memory, 31 times in two marked runs.

  wm was runnable and not run, or TCG stalled its vCPU: I can't tell which from here. A count of runnable tasks not run for over 100 ms, beside your late waits, would tell.

The board will say whether any of this is TCG's. MOB takes wm's trace on the A733 in a hardware window (205-APP-0193). The suite runs as it is on any x86 machine with QEMU: `python3 tests/qemu_smoke.py --suites latency`.
