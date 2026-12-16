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

## Related

- [000-APP-0188](000-APP-0188-where-the-aquariums-frame-time-goes.md): the background's frame time.
- [205-APP-0194](205-APP-0194-a-pixel-window-for-the-recorder.md): the second half of the same request.
- MOB's "A733 pointer latency and RTC retention" in [requests-MOB.md](requests-MOB.md#a733-pointer-latency-and-rtc-retention-2026-12-14): the board's side.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
