# 205-APP-0193 — The pointer ahead of the background: where an input's time goes in `wm`, and moves drawn while the background is drawn

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — (off the board first: the Orange Pi 4 Pro is reserved for the Linux demonstration; a hardware window through MOB) · **Asked by:** the maintainer, through MOB (`requests-APP.md`, "A733 pointer responsiveness and recorder windows", 2026-12-14, first two points; `ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md` on `internal-dev-messages`) · **Roadmap:** G, H / 205 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The operator reported a severe pointer lag in the Live desktop on the A733: revision `8d633f634`, 3440 × 1440, Showcase at 20 frames a second, while the input itself worked.

`wm` reads input, draws the background and paints the pointer in one loop (`wm/src/main.rs`). A move that arrives while a background frame is drawn waits for that frame to end. Moves alone already take a short path, the pointer alone (215-PRT-0018), and `[WM] FRAMES AFTER INPUT` counts both paths. What no line shows yet:

- how long an input waited before `wm` read it;
- how long until its pixels reached the screen.

So a delayed report from the receiver, an old input queue, a busy compositor and a long background frame cannot be told apart. [000-APP-0188](000-APP-0188-where-the-aquariums-frame-time-goes.md) measured the background's own phases. This task is the input's outcome, kept apart from the frame rate: a faster animation alone does not show a lower input latency.

## Plan

1. **A bounded input-to-present trace in `wm`.** For each input, four stamps:
   - when it was read, and the time since the loop's previous read (the longest it can have waited in `wm`);
   - when its frame began;
   - when that frame's pixels were handed to the compositor;
   - whether a background frame was being drawn when it came.

   Each minute, `[WM] INPUT TO PRESENT` gives p50, p95 and the worst of each stage, the events read in one pass (bursts) and any loss the input path reports. No key and no camera content is logged.
2. **The time before `wm` reads.** An input event carries no time of its own today. If the trace shows the time before `wm` matters, a stamp in the event is an ABI change, so it is asked of KRN (`requests-KRN.md`). A delay in the USB receiver's reports goes to DRV with the trace.
3. **Off the board, at the same size.** QEMU and the host, at 430 × 90 cells (3440 × 1440 in the 8 × 16 font), each case labelled as what it is:
   - a static desktop;
   - Showcase at 20 frames a second;
   - a moving preview (the camera's window with its synthetic source).

   Each is measured before and after the fix, with the CPU `wm` takes. The monitor's mode and the artwork stay as the user set them.
4. **The fix: moves drawn between bands of the background.** The background frame is drawn in bands of rows. Between bands, `wm` reads input and repaints the pointer alone for a move, so a move waits for one band, not one frame. A click, a key or the wheel is taken at once too, and the rest of the desk is laid out again at the frame's end, as today. The aquarium's kept cells (0188) stay valid across bands.
5. **Nothing lost in a burst.** A drag, clicks, the wheel and key releases all come through bursts: the loop reads until the queue is empty, and a release is never merged away.

## Acceptance criteria

- `[WM] INPUT TO PRESENT` in the log, its stages as above, and a host test of its percentiles and bounds.
- Host tests of the band schedule:
  - a move during a long frame is drawn within one band;
  - keys, clicks, the wheel and releases in a burst all reach the desk in order.
- QEMU numbers, before and after, for the three cases: p50/p95 and the worst visible delay, losses and CPU, labelled as QEMU's on the named host.
- The wm and reef suites pass on x86-64 and aarch64.
- The A733's numbers are MOB's to take in a hardware window agreed with the operator. They are recorded apart from QEMU's and the host's (MC-12.1). Display ownership questions go to [205-DRV-0142](205-DRV-0142-the-a733s-native-display.md) with the trace.

## Progress

- **2026-12-16, step 1: the trace.** [`wm/src/latency.rs`](../wm/src/latency.rs), wired into `wm/src/main.rs`'s loop. For each pass of the loop that read input:
  - **waiting at most:** the time `wm` was awake since it last found no input. An input ends `wm`'s sleep at once (`SYSCALL_WAIT`, the kernel's `route_key`), so the sleep is not counted. This is a bound, not the input's own wait: an event carries no time of its own;
  - **to its frame:** from the read to the start of the composition, the background's simulation and scene included when that frame was due;
  - **its frame:** from the start of the composition until its pixels are on `wm`'s screen or handed to the compositor (`show_desk`);
  - **in all:** the three together.

  Each minute, and at the end of a reef run, `[WM] INPUT TO PRESENT` gives each stage's p50, p95 and worst in ms; the passes, their events and the most in one pass; and the total for the passes with a background frame in them or in the pass before. At most 1024 times are kept per stage, thinned evenly; the worst and the counts are exact. No key and no content is kept. The input path reports no losses today, so the line has none to give.
  - Host test: `an_inputs_time_to_its_frame_a_minute_at_a_time` in `tests/wm_host.rs` (percentiles, the bound on samples, the wait's bound, the line).
  - `wm` builds for x86-64 and aarch64 without warnings.
  - **The catalogue without a file read each: done (2026-12-25).** KRN's [000-KRN-0433](../issues-done/000-KRN-0433-the-programs-request-words-in-the-loaders-list.done) puts the request words into the loader's list, and `wm` takes them from there: one list of 85 programs instead of 85 reads. It asks again every half a second while the loader has not read all, and reads a program's file itself only when six lists bring nothing new. Until `CATALOGUE_QUIET_MS` (2026-12-16) a read could fall between two inputs; now there is one list, after input has been quiet for that long. In QEMU (TCG, x86-64, 4 vCPUs, this session's container), in the suites `tablet` and `wm`, the menu's programs were known 55 to 145 ms after `wm`'s start in 24 starts; before, 3.5 to 7.7 s. Not measured: the slow mode, and a `wm` that starts with the system, before the loader has read all.
  - Not yet: the QEMU numbers (step 3), the fix (step 4).
- **2026-12-16, step 3's suite.** `tests/qemu_smoke.py --suites latency`: the loader asked for `--latency-mode` (3440x1440 by default) through QEMU's VGA, two cases (a static desktop, Showcase at 20 frames a second with `wm reef`), a mouse move of 8 pixels every 20 ms for `--latency-seconds` (62), wm's line and its CPU time from `stat`. The moving preview is not in it yet.
- **2026-12-16, step 4: the fix, in code.** [`wm/src/bands.rs`](../wm/src/bands.rs) and `wm/src/main.rs`:
  - a move read with nothing else is drawn at once, before the rest of the pass and the background's frame;
  - between the scene and its pixels, and between bands of rows of the pixels (16 bands at most, two rows at least), wm reads the input that came and draws a move at once. The pointer is taken off only while a band under it is drawn, so the aquarium's kept cells stay right;
  - what was read between bands is kept, in order, and the next pass takes it before any new input; while any is kept, wm does not sleep;
  - the trace counts a batch drawn between bands at its drawing, and a batch that moved nothing at the next pass's frame.
  - Host test: `the_background_in_bands_and_the_pointer_between_them` (bands, a move during a 60 ms frame drawn within one 4 ms band, a burst of keys, buttons, a release and the wheel kept in order, the bound on what is kept).
  - `wm` builds for x86-64 and aarch64 without warnings; the wm host tests pass (72).
  - Not yet: QEMU before and after, the wm and reef suites on both architectures.
- **2026-12-16, step 3's numbers, before and after step 4.** QEMU (TCG, x86-64, 4 vCPUs, in this session's container), `--suites latency` at 3440 × 1440 through QEMU's VGA, a move of 8 pixels every 20 ms for 62 s in each case, 3100 moves. "Before" is the same tree (0770ef2d9's code) with step 4's commit 55054b974 reverted in a scratch worktree; "after" is the branch as it is. Times in ms as p50/p95/worst, from `[WM] INPUT TO PRESENT`:

  | Case | | Waiting at most | To its frame | Its frame | In all | wm's CPU |
  |---|---|---|---|---|---|---|
  | Static desktop | before | 0.1/1.1/44.9 | 0.2/1.0/45.0 | 0.2/0.6/2.8 | 0.7/2.1/59.0 | 3 % |
  | | after | 0.1/1.1/71.9 | 0.1/0.5/3.0 | 0.2/0.5/5.8 | 0.7/1.6/72.5 | 3 % |
  | Showcase at 20 frames a second | before | 105.6/224.2/558.5 | 44.7/110.2/351.9 | 48.2/136.1/522.5 | 217.9/422.0/937.7 | 48 % |
  | | after | 4.1/87.4/957.8 | 0.0/0.0/77.4 | 0.0/0.3/25.8 | 4.2/88.0/957.9 | 56 % |

  - Under Showcase a move now waits for a band, not a frame: the median from 218 to 4 ms, the 95th percentile from 422 to 88 ms. wm passes the loop three times as often (1494 passes against 468) and takes 8 points more of a CPU.
  - The worst stays near a second in both, all of it before wm reads the move. Under TCG that is likely a band or a whole pass the emulator stalls in, not something a board shows; the trace on the board will tell (MC-12.1).
  - The static desktop is the same within the noise of one run each.
  - QEMU's numbers, not the A733's: TCG emulates the CPU, so the costs of drawing are far from the board's.
  - Not yet: the moving preview (the camera's window) as a third case; the board through MOB; the wm and reef suites on aarch64.
  - The wm suite passes on x86-64 with step 4 (QEMU TCG, this container, 2026-12-16, at 0770ef2d9: 21 checks).
- **2026-12-16, step 3's third case: the moving preview, and wm's late sleeps.** In 6c8226a3a:
  - `--suites latency` has the moving preview. `camera` is started from the desk (Alt+R) on its synthetic source (`disk/video/synthetic`, 320 × 240 at 10 frames a second); the moves begin once its window is up.
  - wm counts its late sleeps: a sleep that ended more than 10 ms past the time asked, and the most past it. The line ends `; N SLEEPS ENDED OVER 10 MS LATE, AT MOST X MS` (`Latency::slept`; host test in `an_inputs_time_to_its_frame_a_minute_at_a_time`, 76 wm host tests pass).
  - After each case the suite gives where wm, the compositor, camera and video_gw run (`ps`), and the kernel's late timed waits by minute (`dmesg -s kernel`, the line of [000-KRN-0276](000-KRN-0276-late-ends-of-timed-waits-counted.md)).
  - The check. Each case read input, the to-its-frame p95 is under 20 ms, and no pass waited 5 s. Before, it was the worst wait under 1 s. Showcase failed that in 3 of 6 runs (1038 to 1698 ms) while wm's own work in those passes was short. QEMU's late wakes reach 0.7 s, so the worst says little about wm there. The to-its-frame p95 is what step 4 changed: 112 ms before, 0.0 after.

  QEMU (TCG, x86-64, 4 vCPUs, this session's container), 3440 × 1440, a move of 8 pixels every 20 ms for 62 s, 3100 moves. "Before" is 55054b974 reverted in the working tree, one run; "after" is 6c8226a3a. The before code has no count of late sleeps. Times in ms as p50/p95/worst:

  | Case | | Waiting at most | To its frame | Its frame | In all | Passes | wm's CPU | Sleeps ended late |
  |---|---|---|---|---|---|---|---|---|
  | Static desktop | before | 0.1/1.0/65.8 | 0.2/1.1/65.4 | 0.2/0.6/4.1 | 0.8/2.3/66.9 | 1932 | 4 % | — |
  | | after | 0.1/1.1/61.5 | 0.1/0.5/3.2 | 0.2/0.5/3.8 | 0.7/1.7/62.1 | 1845 | 3 % | 519, at most 565.8 |
  | Showcase at 20 frames a second | before | 66.9/209.9/636.5 | 36.9/112.2/235.8 | 27.1/115.4/585.6 | 152.3/424.5/805.0 | 550 | 50 % | — |
  | | after | 5.6/91.5/1091.7 | 0.0/0.0/34.2 | 0.0/0.3/25.7 | 5.8/91.5/1091.8 | 1398 | 53 % | 56, at most 351.1 |
  | A moving preview | before | 0.1/4.8/118.8 | 0.1/0.7/695.4 | 0.2/4.2/6.9 | 0.8/5.8/700.6 | 1995 | 7 % | — |
  | | after | 4.8/379.5/527.0 | 0.3/1.4/760.6 | 0.1/0.6/4.5 | 5.4/380.7/765.8 | 188 | 2 % | 95, at most 947.6 |

  - **The late wakes are the kernel's.** wm's late sleeps agree with the kernel's line to the millisecond: 565, 351 and 947 ms at most. The kernel puts most of them "on an idle CPU after a wake IPI", the IPI up to 0.7 s after the time was up. The 947 ms was found late by the boot CPU's tick. The compositor, video_gw and wm all run on CPU 0. These figures went to KRN for 000-KRN-0276.
  - **The preview has two modes in QEMU, with either build.** In the fast mode wm passes the loop about 2000 times a minute. In the slow mode it passes about 190 to 280 times: nearly every wake of wm comes 0.3 to 0.7 s late, from a sleep, an input, a reply to `desk_now` or a read of the programs' catalogue. Over 11 runs of the case the slow mode came 3 times in 4 before and 6 times in 7 after. The table's "before" row is a fast run, so its preview row does not compare with the "after" row.
  - **Slow runs compared** (the case alone, in ms as p50/p95/worst):

    | Build | Waiting at most | In all | Passes | Sleeps ended late |
    |---|---|---|---|---|
    | before, 3 runs | 4.2–5.3 / 17.3–50.9 / 71.5–792.6 | 7.7–9.5 / 49.0–61.2 / 731.9–1443.2 | 186–279 | 95–152, at most 588.6–724.1 |
    | after, 6 runs | 4.2–5.3 / 319.1–389.1 / 491.7–738.0 | 4.6–5.9 / 321.4–411.2 / 693.7–929.0 | 185–244 | 95–118, at most 641.3–947.6 (3 runs with the count) |

    The worst values are no worse after step 4, but the 95th percentile is. Temporary marks in wm's loop, never committed, timed the parts of each long pass (over 300 ms; over 400 ms in the first marked run after). The blocks of 100 ms or more:
    - before (one marked run, 144 long passes): 134 in the sleep, 18 in the read of input and of the catalogue;
    - after (two marked runs, 219 long passes): 165 in the sleep, 35 in the read of input and of the catalogue, 18 in `follow()`, 13 around the reads of the battery and MIND Hub's requests, and 1 at `desk_now`.

    A pass's waiting counts the time awake since the last empty read. A block in `follow()` or the reads after it falls into the next pass's waiting, and that is where the after build's 95th percentile comes from. `follow()` reads shared memory and calls nothing that waits for long. Step 4 did not change it or the reads after it. A block of 300 to 570 ms there means wm was not run for that long. Why that happens after step 4 and not before is not known yet. One untested guess: the move drawn at once wakes the compositor on wm's own CPU 0.
  - **What the measure misses in the slow mode.** The waiting leaves the sleep out because an input ends wm's sleep at once. A wake that comes 0.5 s late leaves out an input's 0.5 s with it, in either build. The count of late sleeps now shows how often that happened.
  - **wm's own slow part.** While the programs' catalogue loads, its reads (two files a pass) take 0.15 to 0.8 s a pass in the slow mode, and the catalogue takes 14 to 28 s. They run only in passes without input. That is still a pass the next input waits behind. It is noted here; a read that does not hold up input is for later.
  - Not yet:
    - why wm is not run in `follow()` after step 4 in the slow mode;
    - the board, through MOB;
    - the wm and reef suites on aarch64;

## Related

- [knowledge/14](../knowledge/14-wm-frame-and-input-timing.md): what this task learned, in the knowledge base.
- [000-APP-0188](000-APP-0188-where-the-aquariums-frame-time-goes.md): the background's frame time.
- [205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done): the second half of the same request.
- MOB's "A733 pointer latency and RTC retention" in [requests-MOB.md](requests-MOB.md#a733-pointer-latency-and-rtc-retention-2026-12-14): the board's side.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
