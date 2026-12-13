# 000-KRN-0381 — The compositor compares a held task's screen a wide word at a time

**Type:** `compositor` · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Main task:** — (for 000-APP-0188) · **Constitution:** MC-5.5, MC-12.1

## Problem

APP's request of 2026-12-13 in `requests-KRN.md`, for 000-APP-0188, from MOB's measurement on the A733. At 3440 × 1440 and 20 frames a second asked, `wm` in front:

- the longest hold of the task was 37 to 40 ms a frame, 40 % of a frame;
- the reef suite in QEMU shows the same on a loaded host.

On a dirty frame the compositor compares each of the screen's pixels with its shadow while the task is held (000-KRN-0186). That is 4.95 million volatile reads and as many shadow reads, whatever the task changed.

## Plan

APP's first option: **a faster comparison.**
- Rows are compared a wide word at a time: u64, and NEON or SSE where the build has it.
- Per-pixel work is done only in the words that differ.
- The hold then follows the memory's bandwidth.

The other two options are not taken now:
- a hint of the rows changed needs an interface;
- a screen of two buffers changes what a task draws into.

Either may follow if the hold stays long.

## Acceptance criteria

- [ ] A host test: the word-wise comparison finds the same changed pixels as the pixel-wise one on random frames, at the edges and at odd widths.
- [ ] The QEMU suites unchanged; the reef suite's `LONGEST HOLD` recorded before and after on the same host.
- [ ] On the A733 at 3440 × 1440, the compositor's minute line and `wm`'s waits recorded with the build ID (MOB's run, MC-12.1).

## Related

- 000-APP-0188: where the aquarium's frame time goes.
- 000-KRN-0186: the task held while its screen is compared.
