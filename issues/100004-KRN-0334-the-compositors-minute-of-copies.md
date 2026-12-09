# 100004-KRN-0334 — The compositor names a minute of its copies, so that a torn source can be told from a torn scan-out

**Type:** `compositor` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-09: made on its branch) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0125 · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

DRV's request of 2026-12-07 (`requests-KRN.md`, "H5 compositor snapshot diagnostics after the physical tearing check failed"; `KRN/2026-12-07T1906Z-DRV-…`):

- The maintainer still sees tearing when moving windows on the H5 at 2560x1440. Meanwhile 34304 flips logged no miss.
- DRV times the TCON's line at each flip on its side. What it cannot see is whether the frame the compositor drew was already partial.

**How a frame is taken** (000-KRN-0086, 0186):
- `COMPOSITOR_PULL` with `COMPOSITOR_FRAME` answers `Busy` while the task in front draws. The kernel holds that task at its next sleep or wait, and the compositor copies it whole into its shadow. With a flipping driver it then draws the damage into a buffer the driver neither scans nor holds (100004-KRN-0323).
- A task that has not waited for `FORCE_MS` (250 ms) is copied as it runs, so possibly mid-frame.
- A hold not released ends after `HOLD_NS` (1 s). The kernel logs it: `MIND CORE KERNEL: PID n HELD FOR THE COMPOSITOR'S COPY 1000 MS, LET GO`.
- The compositor's own watch says each second's frames and longest copy, but only for 10 s after a screen comes in front, and 24 lines in all.

## Plan

1. **Once a minute while frames came, one line:** `[COMPOSITOR] A MINUTE OF COPIES, PID p IN FRONT: n FRAMES, w WHOLE (THE TASK HELD), f FORCED WHILE IT RAN, b BUSY ANSWERS, LONGEST COPY c MS, LONGEST HOLD h MS, k CHANGES IN FRONT`.
   - No pixels.
   - No line per frame.
   - Bounded by time: at most one a minute.
2. **No kernel change.** The hold's end is already in the kernel's log, and `dmesg` shows it.
3. **What tells the two apart** (DRV's question 3), on the H5 while windows are moved:
   - **The source was torn:** the minute's line has `FORCED WHILE IT RAN` above 0, or the kernel's `LET GO` line comes in that minute. The compositor then copied a frame while its task drew it.
   - **The source was whole:** `FORCED` is 0 and there is no `LET GO`. Every copied frame was a whole frame of the task's screen, and the shadow held whole frames. A tear seen then comes after the shadow: the damage drawn into a back buffer, which buffer the driver scans and when (DRV's TCON lines at the flip's request and completion).
   - **Not a test:** the shell's `screenshot` and `record` copy the task's screen as it is when asked, neither the shadow nor what is scanned, so they cannot tell these apart.
   - Neither line proves the absence of tearing (MC-12.2). The monitor stays the acceptance.

## Acceptance criteria

- [ ] `compositor` builds for x86 and aarch64 with no warning.
- [ ] The QEMU display suites pass on both architectures (the landing gate). QEMU shows only that nothing else changed. The minute's line comes only after a minute of frames, and a run that shows it is named here when one does.
- [ ] On the H5 (DRV's run): minute lines taken while the tearing is seen, with the kernel's `LET GO` lines of the same time. Not claimed until seen.

## Progress

## Related

- 000-KRN-0086, 000-KRN-0186: the whole-frame copy and the hold.
- 100004-KRN-0323: the flipping driver's buffers.
- DRV's 100004-DRV-0125: the H5's tear-free screen.
