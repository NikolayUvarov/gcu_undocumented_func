# 000-KRN-0381 — The compositor compares a held task's screen a wide word at a time

**Type:** `compositor` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (in `main` since 2026-12-16; the reef suite's time before and after, and the A733's run left) · **Blocked by:** — · **Main task:** — (for 000-APP-0188) · **Constitution:** MC-5.5, MC-12.1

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

- [x] A host test: the word-wise comparison finds the same changed pixels as the pixel-wise one on random frames, at the edges and at odd widths.
- [ ] The QEMU suites unchanged; the reef suite's `LONGEST HOLD` recorded before and after on the same host.
- [ ] On the A733 at 3440 × 1440, the compositor's minute line and `wm`'s waits recorded with the build ID (MOB's run, MC-12.1).

## Progress (KRN, 2026-12-13)

- **`compositor/src/compare.rs`:** `copy_row` compares a row a u64 (two pixels) at a time, and steps four pixels while both words match. It writes the shadow and marks columns only where pixels differ.
  - It is the same rule as before: the task's pixels are read volatile, and the span is `[width, 0]` when nothing changed.
  - `screen` and the shadow share their alignment, so one pixel is taken alone at an odd start.
- **`compositor/src/main.rs`:** the held copy calls it for each row.
- **`tests/compositor_compare_host.rs`:** 4000 random rows match the pixel-wise copy's span and shadow, widths 0 to 69, both starts, valid and not.
- **The compositor** builds for x86_64 and aarch64. `x86: scheduling, isolation, heap` passed in the kernel session's container in 172 s: `the compositor copies whole frames: 404 screens, frames 13 to 208`.
- **A first timing** in the kernel session's container (x86_64, an unchanged 3440x1440 frame): 2.22 ms a frame pixel-wise, 1.84 ms word-wise. That host is bound by its memory's bandwidth, about 40 MB read a frame. The A733's 37 to 40 ms hold is far from that bound, which is where fewer steps should show. Only MOB's run shows it (MC-12.1).

## Related

- 000-APP-0188: where the aquarium's frame time goes.
- 000-KRN-0186: the task held while its screen is compared.

## Progress (2026-12-16, KRN)

- In main since round 243 (91e1d56e1; gate r243f on candidate 70e9be57ac32, every group of `scripts/ci_local.sh --list` green on acc1, acc2, x32 and x32-2, no rerun).
- **Criterion 2, partly.** The QEMU suites are unchanged in that gate. The reef suite's `LONGEST HOLD` was not recorded before and after on one host, so that part stays open.
- **Criterion 3.** MOB's A733 run is still to come.
